use crate::{
    App,
    motion::Mode::{self, *},
    options::Options,
};
use chrono::{DateTime, Duration, Local};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::SystemTime,
};
use windows::Win32::{
    Foundation::CloseHandle,
    System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
};
pub const NAMES: [&str; 3] = ["Codex", "Claude", "Antigravity"];
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Info {
    pub busy: usize,
    pub sessions: usize,
    pub total: u64,
    pub input: u64,
    pub output: u64,
    pub limits: [Option<u8>; 2],
    pub cached: u64,
    pub reset: [Option<i64>; 2],
    pub minutes: [Option<u64>; 2],
    pub limit_stamp: [i64; 2],
    pub since: i64,
    pub recent: i64,
    pub last: &'static str,
    pub model: String,
    pub memory: u64,
    pub available: bool,
}
impl Info {
    pub fn window(&self, j: usize) -> String {
        match self.minutes[j].unwrap_or([300, 10080][j]) {
            10080 => "每周".into(),
            n if n > 0 && n % 1440 == 0 => format!("{} 天", n / 1440),
            n if n > 0 && n % 60 == 0 => format!("{} 小时", n / 60),
            n => format!("{n} 分钟"),
        }
    }
    pub fn reset_label(&self, j: usize, now: i64) -> String {
        let Some(t) = self.reset[j].and_then(|t| DateTime::from_timestamp(t, 0)) else {
            return "重置时间未知".into();
        };
        let left = t.timestamp() - now;
        if left <= 0 {
            return "重置已到 · 待更新".into();
        }
        let local = t.with_timezone(&Local);
        let label = if left >= 86400 {
            format!("{}天{}h", left / 86400, left % 86400 / 3600)
        } else if left >= 3600 {
            format!("{}h{}m", left / 3600, left % 3600 / 60)
        } else if left >= 60 {
            format!("{}分钟", left / 60)
        } else {
            format!("{left}秒")
        };
        let today = DateTime::from_timestamp(now, 0)
            .is_some_and(|n| n.with_timezone(&Local).date_naive() == local.date_naive());
        if today {
            format!("{} 重置 · {label}", local.format("%H:%M"))
        } else {
            format!("{} 重置", local.format("%m/%d %H:%M"))
        }
    }
}
#[derive(Default)]
struct Source {
    offset: u64,
    stamp: Option<SystemTime>,
    data: Info,
    day: i32,
    last_id: String,
    last_total: Option<u64>,
}
fn tokens(v: &serde_json::Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or(0)
}
impl Source {
    fn line(&mut self, bytes: &[u8], claude: bool, today: i32) {
        use chrono::Datelike;
        if !claude {
            #[derive(serde::Deserialize)]
            struct Kind<'a> {
                #[serde(rename = "type")]
                name: &'a str,
            }
            if !matches!(
                serde_json::from_slice::<Kind<'_>>(bytes),
                Ok(Kind {
                    name: "event_msg" | "turn_context"
                })
            ) {
                return;
            }
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else {
            return;
        };
        let Some(stamp) = v["timestamp"]
            .as_str()
            .and_then(|v| DateTime::parse_from_rfc3339(v).ok())
        else {
            return;
        };
        let time = stamp.timestamp();
        let d = &mut self.data;
        let payload = if claude { &v } else { &v["payload"] };
        let kind = payload["type"].as_str().unwrap_or("");
        if let Some(m) = payload["model"]
            .as_str()
            .or_else(|| v["message"]["model"].as_str())
        {
            d.model = m
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || ".-_".contains(*c))
                .take(32)
                .collect();
        }
        let start = stamp.with_timezone(&Local).date_naive().num_days_from_ce() == today;
        match kind {
            "task_started" | "user" => {
                if d.busy == 0 {
                    d.since = time;
                }
                d.busy = 1;
                d.last = "处理中";
            }
            "task_complete" | "turn_aborted" | "task_aborted" => {
                d.busy = 0;
                d.last = if kind == "task_complete" {
                    "已完成"
                } else {
                    "已停止"
                };
            }
            "exec_command_begin" => d.last = "执行命令",
            "patch_apply_begin" => d.last = "编辑文件",
            "token_count" => {
                let info = &payload["info"]["last_token_usage"];
                let total = payload["info"]["total_token_usage"]["total_tokens"].as_u64();
                if total.is_some() && total != self.last_total {
                    self.last_total = total;
                    if start {
                        let cached = tokens(info, "cached_input_tokens");
                        let write = tokens(info, "cache_write_input_tokens");
                        let input = tokens(info, "input_tokens").saturating_sub(cached);
                        let output = tokens(info, "output_tokens");
                        d.input += input;
                        d.cached += cached + write;
                        d.output += output;
                        d.total += input + cached + write + output;
                    }
                }
                let plan = &payload["rate_limits"];
                if plan["limit_id"].as_str().is_none_or(|id| id == "codex") {
                    for (i, k) in ["primary", "secondary"].iter().enumerate() {
                        let limit = &plan[k];
                        if let Some(n) = limit["used_percent"].as_f64()
                            && stamp.timestamp_millis() >= d.limit_stamp[i]
                        {
                            d.limits[i] = Some(n.clamp(0., 100.).round() as u8);
                            d.limit_stamp[i] = stamp.timestamp_millis();
                            d.minutes[i] = limit["window_minutes"].as_u64();
                            d.reset[i] = limit["resets_at"]
                                .as_i64()
                                .filter(|t| *t > 0)
                                .map(|t| if t > 10_000_000_000 { t / 1000 } else { t })
                                .or_else(|| {
                                    limit["resets_in_seconds"]
                                        .as_i64()
                                        .filter(|v| *v >= 0)
                                        .and_then(|v| time.checked_add(v))
                                });
                        }
                    }
                }
            }
            "assistant" => {
                let m = &v["message"];
                let usage = &m["usage"];
                let id = m["id"].as_str().unwrap_or("");
                if start && (id.is_empty() || id != self.last_id) {
                    self.last_id = id.to_owned();
                    d.input += tokens(usage, "input_tokens");
                    d.cached += tokens(usage, "cache_read_input_tokens")
                        + tokens(usage, "cache_creation_input_tokens");
                    d.output += tokens(usage, "output_tokens");
                    d.total = d.input + d.cached + d.output;
                }
                let tool = m["stop_reason"] == "tool_use"
                    || m["content"]
                        .as_array()
                        .is_some_and(|c| c.iter().any(|i| i["type"] == "tool_use"));
                d.busy = usize::from(tool);
                d.last = if tool { "调用工具" } else { "已完成" };
            }
            _ => {
                if d.busy == 0 {
                    return;
                }
            }
        }
        d.recent = time;
        d.available = true;
    }
    fn update(&mut self, path: &Path, claude: bool, today: i32) {
        let Ok(meta) = path.metadata() else { return };
        if self.day != today || meta.len() < self.offset {
            *self = Self {
                day: today,
                ..Default::default()
            };
        }
        let stamp = meta.modified().ok();
        if self.offset == meta.len() && stamp == self.stamp {
            return;
        }
        let Ok(mut f) = fs::File::open(path) else {
            return;
        };
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        let mut reader = BufReader::with_capacity(65536, f.take(32 * 1024 * 1024));
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let Ok(n) = reader.read_until(b'\n', &mut buf) else {
                break;
            };
            if n == 0 {
                break;
            }
            if buf.last() != Some(&b'\n') {
                if n >= 32 * 1024 * 1024 {
                    self.offset += n as u64;
                }
                break;
            }
            self.offset += n as u64;
            if n < 2 * 1024 * 1024 {
                self.line(&buf, claude, today);
            }
        }
        self.stamp = stamp;
    }
}
fn proc_status() -> Info {
    let mut d = Info::default();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return d;
        };
        let mut item = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(list, &mut item);
        while ok.is_ok() {
            let name = String::from_utf16_lossy(
                &item.szExeFile[..item.szExeFile.iter().position(|c| *c == 0).unwrap_or(260)],
            );
            if name.eq_ignore_ascii_case("Antigravity.exe") {
                d.available = true;
                d.sessions += 1;
                if let Ok(h) = OpenProcess(
                    PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                    false,
                    item.th32ProcessID,
                ) {
                    let mut m = PROCESS_MEMORY_COUNTERS::default();
                    if GetProcessMemoryInfo(h, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32)
                        .is_ok()
                    {
                        d.memory += m.WorkingSetSize as u64;
                    }
                    let _ = CloseHandle(h);
                }
            }
            ok = Process32NextW(list, &mut item);
        }
        let _ = CloseHandle(list);
    }
    d
}
fn paths(claude: bool) -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return vec![];
    };
    let now = Local::now();
    let dirs = if claude {
        let base = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".claude"));
        fs::read_dir(base.join("projects"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect::<Vec<_>>()
    } else {
        let base = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"))
            .join("sessions");
        (0..=1)
            .map(|i| base.join((now - Duration::days(i)).format("%Y/%m/%d").to_string()))
            .collect()
    };
    let mut paths = Vec::new();
    for dir in dirs {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|v| v != "jsonl") {
                continue;
            }
            if let Ok(t) = e.metadata().and_then(|m| m.modified())
                && t.elapsed().is_ok_and(|v| v.as_secs() < 90000)
            {
                paths.push((t, p));
            }
        }
    }
    paths.sort_by_key(|a| std::cmp::Reverse(a.0));
    paths.into_iter().take(64).map(|(_, p)| p).collect()
}
#[derive(Default)]
struct Watch {
    sources: HashMap<PathBuf, Source>,
    paths: Vec<PathBuf>,
}
impl Watch {
    fn scan(&mut self, claude: bool, refresh: bool) -> Info {
        use chrono::Datelike;
        if refresh {
            self.paths = paths(claude);
            self.sources.retain(|k, _| self.paths.contains(k));
        }
        let now = Local::now();
        let mut d = Info::default();
        for path in &self.paths {
            let s = self.sources.entry(path.clone()).or_default();
            s.update(path, claude, now.date_naive().num_days_from_ce());
            let r = &s.data;
            if !r.available {
                continue;
            }
            d.available = true;
            if r.total > 0 || r.recent > now.timestamp() - 3600 {
                d.sessions += 1;
            }
            d.total += r.total;
            d.input += r.input;
            d.cached += r.cached;
            d.output += r.output;
            let busy = r.busy > 0 && (0..600).contains(&(now.timestamp() - r.recent));
            if (busy && d.busy == 0) || (busy == (d.busy > 0) && r.recent > d.recent) {
                d.model.clone_from(&r.model);
                d.recent = r.recent;
                d.since = r.since;
                d.last = if !busy && r.busy != 0 {
                    "空闲"
                } else {
                    r.last
                };
            }
            if busy {
                d.busy += 1;
            }
            for i in 0..2 {
                if r.limit_stamp[i] > d.limit_stamp[i] {
                    d.limit_stamp[i] = r.limit_stamp[i];
                    d.reset[i] = r.reset[i];
                    d.minutes[i] = r.minutes[i];
                    d.limits[i] = r.limits[i]
                }
            }
        }
        d
    }
}
#[derive(Default)]
pub struct Panel {
    pub data: [Info; 3],
    pub selected: Option<usize>,
    pub change: f32,
    pub previous: usize,
    pub now: i64,
    pub shown: usize,
}
impl Panel {
    pub fn select(&mut self, id: usize) {
        if self.shown != id {
            self.previous = self.shown;
            self.change = 1.;
        }
        self.shown = id;
        self.selected = Some(id);
    }
    pub fn hot(&self) -> Option<usize> {
        (0..2)
            .filter(|&i| self.data[i].busy > 0)
            .max_by_key(|&i| self.data[i].recent)
    }
    pub fn home(&self, m: Mode, o: &Options) -> Mode {
        if m == Idle && o.agent_live && self.hot().is_some() {
            AgentLive
        } else {
            m
        }
    }
}
fn quota(
    before: &Info,
    after: &Info,
    start: i64,
    now: i64,
    prefs: &Options,
) -> Option<(String, String)> {
    if start <= 0 || start >= now {
        return None;
    }
    let mut alerts = Vec::new();
    for j in 0..2 {
        let limit = prefs.thresholds[j];
        if prefs.agent_reset
            && before.reset[j].is_some_and(|t| start < t && t <= now && now - t < 90)
        {
            alerts.push(format!("{}额度已到重置时间", before.window(j)));
        } else if limit != 0
            && let (Some(old), Some(new)) = (before.limits[j], after.limits[j])
            && old < limit
            && new >= limit
            && after.reset[j].is_none_or(|t| t > now)
        {
            alerts.push(format!("{}额度已用 {new}%", after.window(j)));
        }
    }
    if alerts.is_empty() {
        return None;
    }
    Some((
        alerts.remove(0),
        alerts
            .pop()
            .unwrap_or_else(|| "点击查看用量与重置时间".into()),
    ))
}
pub struct Feed {
    rx: Receiver<[Info; 3]>,
}
impl Feed {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let (mut codex, mut claude) = (Watch::default(), Watch::default());
            let mut proc = Info::default();
            for tick in 0u64.. {
                let refresh = tick % 4 == 0;
                if refresh {
                    proc = proc_status();
                }
                if tx
                    .send([
                        codex.scan(false, refresh),
                        claude.scan(true, refresh),
                        proc.clone(),
                    ])
                    .is_err()
                {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1250));
            }
        });
        Self { rx }
    }
    pub fn poll(&mut self, a: &mut App, live: bool) {
        let wall = a.wall();
        let panel = &mut a.data.tools.agent;
        panel.change = if a.reduced {
            0.
        } else {
            (panel.change - a.step * 4.6).max(0.)
        };
        if let Ok(data) = self.rx.try_recv() {
            let old = panel.hot();
            let finished = old.is_some_and(|i| data[i].busy == 0 && data[i].last == "已完成");
            let now = Local::now().timestamp();
            if live && a.motion.target != Agents {
                for (i, info) in data.iter().enumerate() {
                    if let Some((title, body)) =
                        quota(&panel.data[i], info, panel.now, now, &a.data.tools.prefs)
                    {
                        a.notices.push(
                            wall,
                            crate::notices::Card {
                                source: NAMES[i].into(),
                                app_id: format!("local.agent.{i}"),
                                title,
                                body,
                                count: 1,
                                ..Default::default()
                            },
                        );
                    }
                }
            }
            if live && finished && a.data.tools.prefs.agent_sound {
                crate::plugins::chime(&a.data.tools.prefs, 1);
            }
            panel.data = data;
            panel.now = now;
            if let Some(id) = panel.selected.or_else(|| panel.hot())
                && panel.shown != id
            {
                panel.previous = panel.shown;
                panel.shown = id;
                panel.change = 1.;
            }
            if finished && a.data.tools.prefs.agent_done && live && a.motion.target != Agents {
                let i = old.unwrap_or_default();
                a.notices.push(
                    a.wall(),
                    crate::notices::Card {
                        source: NAMES[i].into(),
                        title: "任务已完成".into(),
                        body: "打开 AI 助手查看用量与状态".into(),
                        app_id: format!("local.agent.{i}"),
                        logo: None,
                        count: 1,
                    },
                );
            }
            if matches!(a.motion.target, Agents | AgentLive) {
                a.dirty = true;
            }
        }
        if live && matches!(a.home, Idle | AgentLive) {
            let next = a.data.tools.agent.home(Idle, &a.data.tools.prefs);
            if next != a.home {
                a.home = next;
                if matches!(a.motion.target, Idle | AgentLive) {
                    a.set(next)
                } else if matches!(a.restore, Idle | AgentLive) {
                    a.restore = next;
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    #[test]
    fn claude_and_priority() {
        use chrono::Datelike;
        let mut s = Source::default();
        let t = Local::now();
        for v in [
            serde_json::json!({"type":"user","timestamp":t.to_rfc3339()}),
            serde_json::json!({"type":"assistant","timestamp":t.to_rfc3339(),"message":{"id":"abc","usage":{"input_tokens":20,"output_tokens":5},"stop_reason":"end_turn"}}),
        ] {
            s.line(
                &serde_json::to_vec(&v).unwrap(),
                true,
                t.date_naive().num_days_from_ce(),
            );
        }
        assert_eq!(s.data.total, 25);
        assert_eq!(s.data.busy, 0);
        let mut a = Panel::default();
        a.data[0].busy = 1;
        let prefs = Options::default();
        assert_eq!(a.home(Idle, &prefs), AgentLive);
        assert_eq!(a.home(Music, &prefs), Music);
        assert_eq!(a.home(Dual, &prefs), Dual);
    }
    #[test]
    fn plan_reset_and_cache() {
        use chrono::Datelike;
        let t = Local::now();
        let day = t.date_naive().num_days_from_ce();
        let mut src = Source::default();
        let event = |id: &str| {
            serde_json::to_vec(&serde_json::json!({"type":"event_msg","timestamp":t.to_rfc3339(),"payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":107},"last_token_usage":{"input_tokens":100,"cached_input_tokens":90,"output_tokens":7}},"rate_limits":{"limit_id":id,"primary":{"window_minutes":300,"used_percent":77,"resets_in_seconds":7200},"secondary":{"window_minutes":10080,"used_percent":21,"resets_at":(t.timestamp()+300000)*1000}}}})).unwrap()
        };
        src.line(&event("special"), false, day);
        assert_eq!(src.data.limits, [None, None]);
        src.line(&event("codex"), false, day);
        let d = &src.data;
        assert_eq!((d.total, d.cached, d.input, d.output), (107, 90, 10, 7));
        assert_eq!(
            d.reset,
            [Some(t.timestamp() + 7200), Some(t.timestamp() + 300000)]
        );
        assert_eq!(d.window(0), "5 小时");
        assert!(d.reset_label(1, t.timestamp()).contains("重置"));
        assert!(d.reset_label(0, t.timestamp() + 7201).contains("待更新"));
    }
    #[test]
    fn incremental() {
        let mut s = Source::default();
        let now = Local::now();
        let day = now.date_naive().num_days_from_ce();
        let line = |p: serde_json::Value| {
            format!(
                "{}\n",
                serde_json::json!({"timestamp":now.to_rfc3339(),"type":"event_msg","payload":p})
            )
        };
        let path = std::env::temp_dir().join(format!("agent-{}.jsonl", std::process::id()));
        let mut text = line(serde_json::json!({"type":"task_started"}));
        text += &line(
            serde_json::json!({"type":"token_count","info":{"total_token_usage":{"total_tokens":73},"last_token_usage":{"input_tokens":70,"output_tokens":3,"total_tokens":73}},"rate_limits":{"primary":{"used_percent":17}}}),
        );
        fs::write(&path, &text).unwrap();
        s.update(&path, false, day);
        assert_eq!(s.data.busy, 1);
        assert_eq!(s.data.total, 73);
        assert_eq!(s.data.limits[0], Some(17));
        text += &line(
            serde_json::json!({"type":"token_count","info":{"total_token_usage":{"total_tokens":73},"last_token_usage":{"total_tokens":73}}}),
        );
        text += &line(serde_json::json!({"type":"task_complete"}));
        fs::write(&path, text).unwrap();
        s.update(&path, false, day);
        assert_eq!(s.data.busy, 0);
        assert_eq!(s.data.total, 73);
        let _ = fs::remove_file(path);
    }
}

#[test]
fn quota_crosses_once() {
    let p = Options::default();
    let info = |n| Info {
        limits: [Some(n), None],
        reset: [Some(100), None],
        ..Default::default()
    };
    assert!(quota(&info(76), &info(81), 0, 12, &p).is_none());
    assert!(quota(&info(79), &info(80), 66, 68, &p).is_some());
    assert!(quota(&info(80), &info(81), 68, 69, &p).is_none());
    assert!(quota(&info(89), &info(89), 99, 100, &p).is_some());
    assert!(quota(&info(89), &info(89), 100, 102, &p).is_none());
}
