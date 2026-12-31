use crate::{daily, settings::Snapshot};
use serde::{Deserialize, Serialize};
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub agent_live: bool,
    pub agent_done: bool,
    pub agent_sound: bool,
    pub agent_reset: bool,
    pub thresholds: [u8; 2],
    pub hide_paths: bool,
    pub hide_dates: bool,
    pub clip_hint: bool,
    pub image_hint: bool,
    pub open_note: bool,
    pub large_notes: bool,
    pub clear_done: bool,
    pub minutes: u32,
    pub activity: [bool; 4],
    pub timer_hint: bool,
    pub tone: [usize; 2],
    pub gain: [u8; 2],
    pub imported: bool,
    pub fields: [String; 5],
    pub wave: bool,
    pub auto_music: bool,
    pub spin: bool,
    pub limit_water: bool,
    pub water_hours: [u8; 2],
    pub snooze: u8,
    pub strike: bool,
    pub thumbnails: bool,
    pub network_first: bool,
    pub details: [bool; 4],
    pub seconds: [u8; 4],
    pub fine: [bool; 2],
    pub notice_secs: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            agent_live: true,
            agent_done: false,
            agent_sound: false,
            agent_reset: true,
            thresholds: [80, 80],
            hide_paths: false,
            hide_dates: false,
            clip_hint: false,
            image_hint: false,
            open_note: false,
            large_notes: false,
            clear_done: false,
            minutes: 10,
            activity: [true; 4],
            timer_hint: true,
            tone: [0; 2],
            gain: [65; 2],
            imported: false,
            fields: [
                "8080".into(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            wave: true,
            auto_music: false,
            spin: false,
            limit_water: false,
            water_hours: [15, 39],
            snooze: 10,
            strike: true,
            thumbnails: true,
            network_first: false,
            details: [true; 4],
            seconds: [4; 4],
            fine: [false; 2],
            notice_secs: 2,
        }
    }
}
fn clock(h: u8) -> String {
    format!("{:02}:{:02}", h / 2, h % 2 * 30)
}
#[test]
fn overnight_hours() {
    let p = Options {
        limit_water: true,
        water_hours: [39, 15],
        ..Default::default()
    };
    assert!(p.water_allowed(39) && p.water_allowed(0) && !p.water_allowed(15));
    assert_eq!(clock(39), "19:30");
}
impl Options {
    pub fn water_allowed(&self, slot: u8) -> bool {
        let [start, end] = self.water_hours;
        !self.limit_water
            || if start < end {
                (start..end).contains(&slot)
            } else {
                slot >= start || slot < end
            }
    }
    pub fn load() -> Self {
        let mut p: Self = std::fs::read(daily::root().join("modules.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !p.imported {
            let app = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default());
            let old = |id| crate::obsidian::options(&app, id);
            let memo = old("com.island.quick-memo");
            p.large_notes = memo["fontSize"] == "large";
            p.clear_done = memo["autoClearDone"] == true;
            let obs = old("com.island.obsidian");
            p.open_note = obs["openAfterSave"] == true;
            let ev = old("com.island.everything");
            let port = &ev["httpPort"];
            let v = port
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| port.to_string());
            if valid_field(74, &v) {
                p.fields[0] = v;
            }
            for (i, key) in OBS_KEYS.iter().enumerate() {
                p.fields[i + 1] = obs[key].as_str().unwrap_or("").into();
            }
            for (i, id) in ["com.island.timer", "com.island.pomodoro"]
                .into_iter()
                .enumerate()
            {
                let val = old(id);
                p.gain[i] = val["volume"].as_u64().unwrap_or(65).min(100) as u8;
                p.tone[i] = match val["soundTone"].as_str() {
                    Some("soft") => 1,
                    Some("bright") => 2,
                    _ => 0,
                };
                if i == 0 {
                    p.minutes = val["defaultDurationMinutes"]
                        .as_u64()
                        .unwrap_or(10)
                        .clamp(1, 1440) as u32;
                    p.timer_hint = val["notificationEnabled"].as_bool().unwrap_or(true);
                }
            }
            p.imported = true;
        }
        p.gain = p.gain.map(|v| v.min(100));
        p.tone = p.tone.map(|v| v % 3);
        p.water_hours = p.water_hours.map(|h| h % 48);
        p.snooze = p.snooze.clamp(1, 60);
        if !(1..=3).contains(&p.notice_secs) {
            p.notice_secs = 2;
        }
        for s in &mut p.seconds {
            *s = (*s).clamp(2, 10);
        }
        p
    }
    pub fn save_field(&mut self, id: usize, value: String) -> std::io::Result<()> {
        if !valid_field(id, &value) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let mut next = self.clone();
        next.fields[id - 74] = value.trim().to_string();
        next.imported = true;
        daily::save("modules.json", &serde_json::to_string_pretty(&next)?)?;
        *self = next;
        Ok(())
    }
    pub fn change(&mut self, k: usize) -> std::io::Result<()> {
        let mut next = self.clone();
        let cycle = |v: &mut u8| {
            *v = match *v {
                2 => 4,
                4 => 6,
                6 => 10,
                _ => 2,
            }
        };
        match k {
            58 => next.hide_paths ^= true,
            59 => next.hide_dates ^= true,
            60 => next.clip_hint ^= true,
            61 => next.image_hint ^= true,
            62 => next.open_note ^= true,
            63 => next.large_notes ^= true,
            64 => next.clear_done ^= true,
            70 => {
                next.minutes = [1, 3, 5, 10, 15, 20, 25, 30, 45, 60, 90, 120]
                    .into_iter()
                    .find(|n| *n > next.minutes)
                    .unwrap_or(1)
            }
            79..=82 => next.activity[k - 79] ^= true,
            83 => next.agent_reset ^= true,
            84..=85 => {
                let v = &mut next.thresholds[k - 84];
                *v = match *v {
                    0 => 50,
                    50 => 70,
                    70 => 80,
                    80 => 90,
                    90 => 95,
                    95 => 100,
                    _ => 0,
                };
            }
            86 => next.agent_sound ^= true,
            65 => next.timer_hint ^= true,
            66..=67 => next.tone[k - 66] = (next.tone[k - 66] + 1) % 3,
            68..=69 => {
                let v = &mut next.gain[k - 68];
                *v = if *v == 100 { 0 } else { (*v + 10).min(100) };
            }
            50 => next.auto_music ^= true,
            51 => next.spin ^= true,
            52 => next.limit_water ^= true,
            56..=57 => {
                let slot = &mut next.water_hours[k - 56];
                *slot = (*slot + 47) % 48;
            }
            53..=54 => {
                let slot = &mut next.water_hours[k - 53];
                *slot = (*slot + 1) % 48;
            }
            55 => {
                next.snooze = match next.snooze {
                    5 => 10,
                    10 => 15,
                    15 => 30,
                    _ => 5,
                }
            }
            20 => next.wave ^= true,
            21 => next.strike ^= true,
            22 => next.thumbnails ^= true,
            23 => next.network_first ^= true,
            24 => next.agent_live ^= true,
            25 => next.agent_done ^= true,
            26..=29 => next.details[k - 26] ^= true,
            30..=33 => cycle(&mut next.seconds[k - 30]),
            34..=35 => next.fine[k - 34] ^= true,
            36 => next.notice_secs = next.notice_secs % 3 + 1,
            _ => return Ok(()),
        }
        daily::save("modules.json", &serde_json::to_string_pretty(&next)?)?;
        *self = next;
        Ok(())
    }
    pub fn timeout(&self, source: &str) -> f64 {
        crate::distribution::NAMES
            .iter()
            .position(|&n| n == source)
            .map(|i| self.seconds[i])
            .unwrap_or(self.notice_secs) as f64
    }
}
#[derive(Clone, Default, PartialEq)]
pub struct DailyState {
    pub flags: [bool; 5],
    pub length: u32,
    pub rests: [u32; 3],
    pub lead: u32,
    pub pace: u32,
}
pub const OBS_KEYS: [&str; 4] = [
    "dailyFolder",
    "dailyDateFormat",
    "captureFolder",
    "captureNameFormat",
];
pub const FIELD_NAMES: [&str; 5] = [
    "Everything 本机端口",
    "日记目录",
    "日记命名格式",
    "闪念速记目录",
    "闪念速记命名格式",
];
pub fn valid_field(id: usize, value: &str) -> bool {
    let s = value.trim();
    if id == 74 {
        return s.parse::<u16>().is_ok_and(|p| p > 0);
    }
    if !(75..=78).contains(&id) {
        return false;
    }
    if s.is_empty() {
        return true;
    }
    if s.contains(['<', '>', ':', '"', '|', '?', '*']) || s.chars().any(char::is_control) {
        return false;
    }
    if matches!(id, 76 | 78) {
        if s.contains(['\\', '/']) || s.starts_with('.') || s.ends_with('.') {
            return false;
        }
        let mut stem = s.to_owned();
        for k in ["YYYY", "MM", "DD", "HH", "mm", "ss"] {
            stem = stem.replace(k, "");
        }
        return id == 78 || !stem.chars().any(|c| c.is_ascii_alphabetic());
    }
    s.split(['\\', '/'])
        .all(|v| !v.is_empty() && !v.starts_with('.') && !v.ends_with([' ', '.']))
}
#[test]
fn fields_reject_bad_input() {
    for s in ["0", "-1", "65536", "1.2"] {
        assert!(!valid_field(74, s));
    }
    for s in ["../a", "C:/vault", "dir/.obsidian", "/absolute"] {
        assert!(!valid_field(75, s));
    }
    assert!(valid_field(77, "工作/灵感"));
    assert!(valid_field(76, "YYYY年MM月DD日"));
    assert!(valid_field(78, "速记-HHmmss"));
}
pub fn name(id: usize) -> (&'static str, usize) {
    if id >= 21 {
        let (s, i, _) = crate::tabs::ITEMS[id - 4];
        (s, i)
    } else if id <= 16 {
        let (s, i, _) = crate::tabs::ITEMS[id];
        (s, i)
    } else {
        [
            ("系统通知", 24),
            ("喝水提醒", 25),
            ("音量", 26),
            ("亮度", 27),
        ][id - 17]
    }
}
pub fn rows(id: usize, s: &Snapshot) -> Vec<(&'static str, usize, Option<bool>, String)> {
    let percent = |n: u8| {
        if n == 0 {
            "关闭".into()
        } else {
            format!("{n}%")
        }
    };
    let o = &s.prefs;
    let display = |i: usize| {
        if o.fields[i].is_empty() {
            "默认".into()
        } else {
            o.fields[i].clone()
        }
    };
    let d = &s.daily;
    let flag = |name, k, b| (name, k, Some(b), String::new());
    let choice = |name, k, val: String| (name, k, None, val);
    match id {
        0 => vec![
            flag("显示实时频谱", 20, o.wave),
            flag("开始播放或切歌时展开", 50, o.auto_music),
            flag("播放时旋转封面", 51, o.spin),
        ],
        1 => vec![
            choice("自定义倒计时默认值", 70, format!("{} 分钟", o.minutes)),
            flag("倒计时结束时播放提示音", 15, s.extra[1]),
            flag("到时展开倒计时", 65, o.timer_hint),
            choice("提示音色", 66, ["经典", "柔和", "清亮"][o.tone[0]].into()),
            choice("提示音量", 68, format!("{}%", o.gain[0])),
        ],
        2 => vec![
            choice("专注时长", 45, format!("{} 分钟", d.length)),
            choice("短休息", 71, format!("{} 分钟", d.rests[0])),
            choice("长休息", 72, format!("{} 分钟", d.rests[1])),
            choice("长休息间隔", 73, format!("每 {} 轮", d.rests[2])),
            flag("自动开始休息", 40, d.flags[0]),
            flag("自动开始下一轮专注", 41, d.flags[1]),
            flag("提示音", 42, d.flags[2]),
            flag("阶段结束提醒", 43, d.flags[3]),
            choice("提示音色", 67, ["经典", "柔和", "清亮"][o.tone[1]].into()),
            choice("提示音量", 69, format!("{}%", o.gain[1])),
        ],
        3 => vec![
            flag("已完成事项加删除线", 21, o.strike),
            flag("放大笔记正文", 63, o.large_notes),
            flag("勾选后移除已完成事项", 64, o.clear_done),
        ],
        4 => vec![
            choice("滚动速度", 46, format!("{:.2} ×", d.pace as f32 / 4.)),
            choice("开始前倒计时", 47, format!("{} 秒", d.lead)),
        ],
        5 => vec![
            flag("记录本次运行的剪贴板历史", 7, s.flags[7]),
            flag("复制文字或文件后短暂提示", 60, o.clip_hint),
            flag("截图或复制图片后短暂提示", 61, o.image_hint),
        ],
        6 => vec![flag("显示文件缩略图", 22, o.thumbnails)],
        7 => vec![
            flag("顶部工具栏", 4, s.flags[4]),
            choice(
                "组件切换方式",
                8,
                if s.delay == 0 {
                    "点击".into()
                } else {
                    format!("悬停 {} 毫秒", s.delay)
                },
            ),
        ],
        8 => vec![flag("跳转到搜索结果时移动指针", 5, s.flags[5])],
        9 => vec![
            flag("持续高负载时提醒", 6, s.flags[6]),
            flag("收起时显示 CPU 副岛", 16, s.extra[2]),
        ],
        10 => vec![flag("启用课前提醒", 44, d.flags[4])],
        11 => vec![
            flag("优先显示网络状态", 23, o.network_first),
            flag("电源与低电量提醒", 79, o.activity[0]),
            flag("蓝牙音频连接与低电量提醒", 80, o.activity[1]),
        ],
        12..=15 => {
            let i = id - 12;
            vec![
                flag("显示详细信息", 26 + i, o.details[i]),
                choice("停留时间", 30 + i, format!("{} 秒", o.seconds[i])),
            ]
        }
        16 => vec![
            flag("空闲时在小岛显示正在执行的任务", 24, o.agent_live),
            flag("任务完成时弹出提醒", 25, o.agent_done),
            flag("任务完成提示音", 86, o.agent_sound),
            flag("到达额度重置时间时提醒", 83, o.agent_reset),
            choice("短周期用量提醒", 84, percent(o.thresholds[0])),
            choice("每周用量提醒", 85, percent(o.thresholds[1])),
        ],
        17 => vec![
            flag("隐藏系统通知内容", 48, s.masked),
            choice("通知停留时间", 36, format!("{} 秒", o.notice_secs)),
        ],
        18 => vec![
            choice(
                "提醒间隔",
                9,
                if s.water == 0 {
                    "关闭".into()
                } else {
                    format!("{} 分钟", s.water)
                },
            ),
            flag("仅在指定时段提醒", 52, o.limit_water),
            choice("开始时间", 53, clock(o.water_hours[0])),
            choice("结束时间", 54, clock(o.water_hours[1])),
            choice("稍后提醒", 55, format!("{} 分钟", o.snooze)),
        ],
        21 => vec![
            choice(FIELD_NAMES[0], 74, o.fields[0].clone()),
            flag("隐藏文件路径", 58, o.hide_paths),
        ],
        22 => vec![
            choice(FIELD_NAMES[1], 75, display(1)),
            choice(FIELD_NAMES[2], 76, display(2)),
            choice(FIELD_NAMES[3], 77, display(3)),
            choice(FIELD_NAMES[4], 78, display(4)),
            flag("隐藏修改时间", 59, o.hide_dates),
            flag("保存速记后在 Obsidian 打开", 62, o.open_note),
        ],
        19 | 20 => vec![
            flag(
                "系统调节时显示灵动岛",
                81 + id - 19,
                o.activity[2 + id - 19],
            ),
            flag("精细滚轮调节 · 每次 2%", 34 + id - 19, o.fine[id - 19]),
        ],
        _ => vec![],
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn module_settings_roundtrip() {
        std::fs::create_dir_all(daily::root()).unwrap();
        let mut o = Options::default();
        o.change(20).unwrap();
        o.change(30).unwrap();
        for k in 50..=55 {
            o.change(k).unwrap();
        }
        let saved = Options::load();
        assert!(saved.spin && saved.auto_music && saved.limit_water);
        assert_eq!(saved.water_hours, [16, 40]);
        assert_eq!(saved.snooze, 15);
        for k in 56..=57 {
            o.change(k).unwrap();
        }
        assert_eq!(Options::load().water_hours, [15, 39]);
        assert!(!saved.wave);
        assert_eq!(Options::load().seconds, [6, 4, 4, 4]);
        o.imported = true;
        for k in 60..=69 {
            o.change(k).unwrap();
        }
        let v = Options::load();
        assert!(
            v.clip_hint
                && v.image_hint
                && v.large_notes
                && v.clear_done
                && v.open_note
                && !v.timer_hint
        );
        assert_eq!(v.gain, [75, 75]);
        assert_eq!(v.tone, [1, 1]);
        for id in 0..23 {
            assert!(!rows(id, &Snapshot::default()).is_empty())
        }
    }
}
