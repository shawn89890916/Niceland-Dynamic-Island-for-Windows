use crate::{
    app::App,
    motion::{CX, Mode, Mode::*, TOP},
    notices::Card,
};
use chrono::{Datelike, Local, NaiveDate, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, path::PathBuf, sync::mpsc::Receiver};
use windows::{
    Win32::UI::WindowsAndMessaging::*,
    core::{HSTRING, PCWSTR, Result},
};

pub fn root() -> PathBuf {
    #[cfg(not(test))]
    {
        crate::placement::settings().with_file_name("M3")
    }
    #[cfg(test)]
    {
        std::env::temp_dir().join(format!(
            "island-m3-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ))
    }
}
pub(crate) fn save(name: &str, text: &str) -> std::io::Result<()> {
    let path = root().join(name);
    let stage = path.with_extension("writing");
    fs::write(&stage, text)?;
    fs::rename(stage, path)
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Pref {
    pub lengths: [u32; 3],
    pub every: u32,
    pub auto_rest: bool,
    pub auto_work: bool,
    pub sound: bool,
    pub remind: bool,
    pub pace: u32,
    pub lead: u32,
    pub line: usize,
    pub done: u32,
    pub rounds: std::collections::BTreeMap<String, u32>,
    pub last: String,
    pub course_on: bool,
}
impl Default for Pref {
    fn default() -> Self {
        Self {
            lengths: [25, 5, 15],
            every: 4,
            auto_rest: true,
            auto_work: false,
            sound: true,
            remind: true,
            pace: 4,
            lead: 3,
            line: 0,
            done: 0,
            rounds: Default::default(),
            last: String::new(),
            course_on: true,
        }
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Class {
    pub name: String,
    pub start: String,
    pub end: String,
    #[serde(default)]
    pub room: String,
}
type Calendar = std::collections::BTreeMap<String, Vec<Class>>;
#[derive(Default, Serialize, Deserialize)]
pub struct Schedule {
    #[serde(default)]
    week: Calendar,
    #[serde(default)]
    overrides: Calendar,
}
fn stamp(v: &str) -> Option<i64> {
    NaiveTime::parse_from_str(v, "%H:%M")
        .ok()
        .map(|t| t.num_seconds_from_midnight() as i64)
}
impl Schedule {
    fn today(&self, d: NaiveDate) -> &[Class] {
        self.overrides
            .get(&d.to_string())
            .or_else(|| self.week.get(&d.weekday().number_from_monday().to_string()))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    fn normalise(&mut self) {
        for list in self.week.values_mut().chain(self.overrides.values_mut()) {
            list.sort_by_key(|v| stamp(&v.start));
        }
    }
    fn counts(&self) -> (usize, usize) {
        (self.week.values().map(Vec::len).sum(), self.overrides.len())
    }
    fn lines(&self) -> String {
        let mut s = String::new();
        for (key, classes) in self.week.iter().chain(&self.overrides) {
            if classes.is_empty() {
                s.push_str(&format!("{key} | -\n"));
            }
            for c in classes {
                s.push_str(&format!(
                    "{} | {} | {} | {} | {}\n",
                    key, c.start, c.end, c.name, c.room
                ));
            }
        }
        s
    }
    fn parse(text: &str) -> Option<Self> {
        let mut s = Self::default();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let fields = line.split('|').map(str::trim).collect::<Vec<_>>();
            let day = fields[0];
            let map = if (1..=7).contains(&day.parse::<u8>().unwrap_or(0)) {
                &mut s.week
            } else {
                NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
                &mut s.overrides
            };
            let list = map.entry(day.into()).or_default();
            if fields.len() == 2 && fields[1] == "-" {
                continue;
            }
            if !(4..=5).contains(&fields.len())
                || stamp(fields[1])? >= stamp(fields[2])?
                || fields[3].is_empty()
            {
                return None;
            }
            list.push(Class {
                name: fields[3].into(),
                room: fields.get(4).unwrap_or(&"").to_string(),
                start: fields[1].into(),
                end: fields[2].into(),
            });
        }
        s.normalise();
        Some(s)
    }
}
#[derive(Default)]
pub struct Daily {
    pub clear_done: bool,
    pub inline: bool,
    pub popup: u8,
    memo_target: Option<usize>,
    undo: Option<(usize, String)>,
    pub prefs: Pref,
    pub phase: usize,
    pub left: f64,
    pub running: bool,
    pub notes: Vec<String>,
    pub script: Vec<String>,
    sections: Vec<usize>,
    pub position: f64,
    pub rolling: bool,
    pub countdown: f64,
    pub agenda: Vec<Class>,
    pub browse: Option<usize>,
    pub now: i64,
    pub offset: usize,
    calendar: Schedule,
    last_tick: f64,
    next: f64,
    edit: Option<(Mode, Receiver<Option<String>>)>,
    pub flash: String,
    flash_end: f64,
    scroll_saved: usize,
}
fn old() -> (Pref, Schedule) {
    let mut p = Pref::default();
    let mut calendar = Schedule::default();
    let path = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("com.heyyczer.dynamicisland/settings.json");
    if let Ok(bytes) = fs::read(path)
        && let Ok(s) = serde_json::from_slice::<Value>(&bytes)
        && let Some(items) = s["plugins.installed"].as_array()
    {
        for item in items {
            let opt = &item["customSettings"];
            match item["manifest"]["id"].as_str().unwrap_or_default() {
                "com.island.schedule-assistant" => {
                    if let Ok(c) = serde_json::from_value(opt["schedule"].clone()) {
                        calendar = c;
                    }
                    p.course_on = item["enabled"].as_bool().unwrap_or(false);
                }
                "com.island.pomodoro" => {
                    for (i, k) in ["workDuration", "breakDuration", "longBreakDuration"]
                        .iter()
                        .enumerate()
                    {
                        if let Some(n) = opt[k].as_u64() {
                            p.lengths[i] = n.clamp(1, 180) as u32;
                        }
                    }
                    p.every = opt["longBreakEvery"].as_u64().unwrap_or(4).clamp(1, 20) as u32;
                    p.auto_rest = opt["autoStartBreak"].as_bool().unwrap_or(true);
                    p.sound = opt["soundEnabled"].as_bool().unwrap_or(true);
                    p.remind = opt["notificationEnabled"].as_bool().unwrap_or(true);
                }
                _ => {}
            }
        }
    }
    calendar.normalise();
    (p, calendar)
}
fn normal_memo(text: &str) -> String {
    let s = text.trim_start_matches('\u{feff}');
    if s.starts_with("# ")
        && let Some((_, body)) = s.split_once("\n\n")
        && body.lines().any(|s| s.starts_with("- ["))
    {
        return body.trim_end().to_string();
    }
    s.trim_end_matches('\n').to_string()
}
fn wrap(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for l in text.lines() {
        let mut buf = String::new();
        let mut width = 0;
        for c in l.trim().chars() {
            let n = if c.is_ascii() { 1 } else { 2 };
            if width + n > 29 {
                out.push(buf);
                buf = String::new();
                width = 0;
            }
            buf.push(c);
            width += n;
        }
        if !buf.is_empty() {
            out.push(buf);
        }
    }
    out
}
impl Daily {
    pub fn load() -> Self {
        let _ = fs::create_dir_all(root());
        let mut d = Self::default();
        let read = |n: &str| fs::read_to_string(root().join(n)).unwrap_or_default();
        if !root().join("prefs.json").exists() {
            if !cfg!(test) {
                (d.prefs, d.calendar) = old();
            }
            let (n, m) = d.calendar.counts();
            let _ = save(
                "migration.txt",
                &format!(
                    "课表每周 {n} 项，例外日期 {m} 天。仅提取课名、时间、教室，以及番茄钟时长、自动休息和提示选项。旧速记需 Markdown 导入，未读取 WebView 数据。"
                ),
            );
            let _ = save(
                "calendar.json",
                &serde_json::to_string_pretty(&d.calendar).unwrap(),
            );
            d.persist();
        } else {
            d.prefs = serde_json::from_str(&read("prefs.json")).unwrap_or_default();
            d.calendar = serde_json::from_str(&read("calendar.json")).unwrap_or_default();
        }
        d.prefs.every = d.prefs.every.clamp(1, 20);
        d.prefs.lengths = d.prefs.lengths.map(|v| v.clamp(1, 180));
        d.prefs.pace = d.prefs.pace.clamp(1, 12);
        d.notes = read("速记.md").lines().map(String::from).collect();
        d.set_script(&read("提词.txt"));
        d.position = d.prefs.line.min(d.script.len().saturating_sub(1)) as f64;
        d.scroll_saved = d.position as usize;
        d.reset();
        d
    }
    pub fn change_module(&mut self, k: usize) -> std::io::Result<()> {
        let mut p = self.prefs.clone();
        match k {
            40 => p.auto_rest ^= true,
            41 => p.auto_work ^= true,
            42 => p.sound ^= true,
            43 => p.remind ^= true,
            44 => p.course_on ^= true,
            45 => {
                p.lengths[0] = match p.lengths[0] {
                    25 => 30,
                    30 => 45,
                    45 => 50,
                    50 => 60,
                    60 => 15,
                    _ => 25,
                }
            }
            71 | 72 => {
                let v = &mut p.lengths[k - 70];
                *v = [1, 3, 5, 10, 15, 20, 25, 30, 45, 60]
                    .into_iter()
                    .find(|n| *n > *v)
                    .unwrap_or(1);
            }
            73 => p.every = p.every % 20 + 1,
            46 => p.pace = p.pace % 8 + 1,
            47 => p.lead = (p.lead + 1) % 11,
            _ => return Ok(()),
        }
        save("prefs.json", &serde_json::to_string_pretty(&p)?)?;
        self.prefs = p;
        if matches!((k, self.phase), (45, 0) | (71, 1) | (72, 2)) && !self.running {
            self.reset();
        }
        Ok(())
    }
    fn persist(&self) {
        let _ = save(
            "prefs.json",
            &serde_json::to_string_pretty(&self.prefs).unwrap(),
        );
    }
    fn reset(&mut self) {
        self.left = self.prefs.lengths[self.phase] as f64 * 60.;
        self.running = false;
    }
    fn finish(&mut self, completed: bool) {
        if self.phase == 0 {
            if completed {
                self.prefs.done = self.prefs.done.saturating_add(1);
                let count = self
                    .prefs
                    .rounds
                    .entry(Local::now().date_naive().to_string())
                    .or_default();
                *count = count.saturating_add(1);
            }
            self.phase = if self.prefs.done > 0 && self.prefs.done.is_multiple_of(self.prefs.every)
            {
                2
            } else {
                1
            };
        } else {
            self.phase = 0;
        }
        self.reset();
        self.running = completed
            && if self.phase == 0 {
                self.prefs.auto_work
            } else {
                self.prefs.auto_rest
            };
    }
    fn message(&mut self, s: &str) {
        self.flash = s.into();
        self.flash_end = self.last_tick + 2.5;
    }
    fn edit(&mut self, m: Mode) {
        if self.edit.is_some() {
            self.message("编辑窗口已打开");
            return;
        }
        let text = match m {
            Memo => match self.memo_target {
                Some(i) => self.notes.get(i).cloned().unwrap_or_default(),
                None => self.notes.join("\n"),
            },
            Agenda => self.calendar.lines(),
            _ => {
                self.rolling = false;
                fs::read_to_string(root().join("提词.txt")).unwrap_or_default()
            }
        };
        self.inline = m == Memo && self.memo_target.is_some();
        self.edit = Some((
            m,
            if self.inline {
                crate::editor::quick(text)
            } else {
                crate::editor::open(m, text)
            },
        ));
    }
    pub fn valid(m: Mode, t: &str) -> bool {
        m != Agenda || Schedule::parse(t).is_some()
    }
    fn apply(&mut self, m: Mode, text: String) -> bool {
        let keep_page = self.memo_target.is_some_and(|i| i < self.notes.len());
        let text = if m == Memo {
            let value = normal_memo(&text);
            if let Some(i) = self.memo_target.take() {
                if value.trim().is_empty() {
                    return true;
                }
                let mut rows = self.notes.clone();
                let at = if i < rows.len() {
                    rows.remove(i);
                    i
                } else {
                    0
                };
                rows.splice(at..at, value.lines().map(String::from));
                rows.join("\n")
            } else {
                value
            }
        } else {
            text
        };
        match m {
            Memo => {
                if save("速记.md", &text).is_err() {
                    return false;
                }
                self.notes = text.lines().map(String::from).collect();
                self.offset = if keep_page {
                    self.offset.min(self.notes.len().saturating_sub(3))
                } else {
                    0
                };
            }
            Agenda => {
                let Some(c) = Schedule::parse(&text) else {
                    return false;
                };
                if save("calendar.json", &serde_json::to_string_pretty(&c).unwrap()).is_err() {
                    return false;
                }
                self.calendar = c;
                self.next = 0.;
            }
            _ => {
                if save("提词.txt", &text).is_err() {
                    return false;
                }
                self.set_script(&text);
                self.position = 0.;
                self.countdown = 0.;
                self.rolling = false;
                self.prefs.line = 0;
                self.persist();
            }
        }
        true
    }
    pub fn menu(&self, parent: HMENU) -> Result<()> {
        unsafe {
            let menu = CreatePopupMenu()?;
            let item = |id, label: &str, on: bool| {
                AppendMenuW(
                    menu,
                    if on { MF_CHECKED } else { MF_STRING },
                    id,
                    &HSTRING::from(label),
                )
            };
            item(70, "番茄钟", false)?;
            item(71, "自动开始休息", self.prefs.auto_rest)?;
            item(72, "自动开始下一轮", self.prefs.auto_work)?;
            item(73, "阶段提示音", self.prefs.sound)?;
            item(74, "阶段提醒", self.prefs.remind)?;
            for (i, name) in ["专注", "短休", "长休"].iter().enumerate() {
                item(
                    80 + i,
                    &format!("{name}时长    {} 分钟…", self.prefs.lengths[i]),
                    false,
                )?;
            }
            item(83, &format!("每 {} 轮长休…", self.prefs.every), false)?;
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            item(75, "今日课表", false)?;
            item(76, "上课前 5 分钟提醒", self.prefs.course_on)?;
            item(77, "编辑课表与例外日…", false)?;
            item(78, "灵动速记", false)?;
            item(86, "批量编辑或导入 Markdown…", false)?;
            item(79, "提词器", false)?;
            item(84, &format!("提词准备    {} 秒…", self.prefs.lead), false)?;
            item(85, "打开数据与 Markdown 文件夹", false)?;
            AppendMenuW(
                parent,
                MF_POPUP,
                menu.0 as usize,
                windows::core::w!("专注与工具"),
            )?;
        }
        Ok(())
    }
    pub fn action(
        &mut self,
        id: i32,
        h: windows::Win32::Foundation::HWND,
        p: windows::Win32::Foundation::POINT,
    ) -> Result<Option<Mode>> {
        let mut mode = None;
        match id {
            70 => mode = Some(Focus),
            71 => self.prefs.auto_rest ^= true,
            72 => self.prefs.auto_work ^= true,
            73 => self.prefs.sound ^= true,
            74 => self.prefs.remind ^= true,
            75 => mode = Some(Agenda),
            76 => self.prefs.course_on ^= true,
            77 => {
                self.edit(Agenda);
                mode = Some(Agenda);
            }
            78 => mode = Some(Memo),
            86 => {
                if self.edit.is_none() {
                    self.memo_target = None;
                    self.edit(Memo);
                    mode = Some(Memo);
                }
            }
            79 => mode = Some(Prompt),
            80..=82 => {
                let i = (id - 80) as usize;
                if let Some(n) = crate::plugins::pick(h, p, 1, 60, "分")? {
                    self.prefs.lengths[i] = n as u32;
                    if self.phase == i {
                        self.reset();
                    }
                }
            }
            83 => {
                if let Some(n) = crate::plugins::pick(h, p, 1, 12, "轮")? {
                    self.prefs.every = n as u32;
                }
            }
            84 => {
                if let Some(n) = crate::plugins::pick(h, p, 0, 11, "秒")? {
                    self.prefs.lead = n as u32;
                }
            }
            85 => {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(root())
                    .spawn();
            }
            _ => {}
        }
        self.persist();
        Ok(mode)
    }
    pub fn week(&self) -> [u32; 7] {
        let today = Local::now().date_naive();
        std::array::from_fn(|i| {
            let day = today - chrono::Duration::days(6 - i as i64);
            self.prefs
                .rounds
                .get(&day.to_string())
                .copied()
                .unwrap_or_default()
        })
    }
    pub fn following(&self) -> Option<&Class> {
        let (first, _, _) = self.current()?;
        let i = self.agenda.iter().position(|v| std::ptr::eq(v, first))?;
        self.agenda.get(i + 1)
    }
    pub fn wheel(&mut self, m: Mode, next: bool) -> bool {
        match m {
            Memo => {
                if self.inline {
                    return true;
                }
                self.offset = if next {
                    (self.offset + 1).min(self.notes.len().saturating_sub(3))
                } else {
                    self.offset.saturating_sub(1)
                };
            }
            Agenda if !self.agenda.is_empty() => {
                self.browse = match self.browse {
                    None => Some(if next {
                        0
                    } else {
                        self.agenda.len().saturating_sub(3)
                    }),
                    Some(i) if next => Some((i + 1).min(self.agenda.len().saturating_sub(3))),
                    Some(i) => i.checked_sub(1),
                };
            }
            Prompt => self.seek(if next { 1 } else { -1 }),
            _ => return false,
        }
        true
    }
    fn set_script(&mut self, text: &str) {
        self.sections.clear();
        self.script.clear();
        for line in text.lines().filter(|v| !v.trim().is_empty()) {
            self.sections.push(self.script.len());
            self.script.extend(wrap(line));
        }
    }
    fn section(&mut self, next: bool) {
        let p = self.position as usize;
        let to = if next {
            self.sections
                .iter()
                .copied()
                .find(|i| *i > p)
                .unwrap_or(self.script.len().saturating_sub(1))
        } else {
            self.sections
                .iter()
                .copied()
                .rev()
                .find(|i| *i < p)
                .unwrap_or(0)
        };
        self.seek(to as i32 - p as i32);
    }
    fn seek(&mut self, delta: i32) {
        self.rolling = false;
        self.countdown = 0.;
        self.position = (self.position as i32 + delta)
            .clamp(0, self.script.len().saturating_sub(1) as i32) as f64;
    }
    pub fn click(&mut self, m: Mode, x: f32, y: f32) -> bool {
        let px = x;
        let x = x - CX;
        let y = y - TOP;
        match m {
            Focus => {
                if self.popup != 0 {
                    let menu = std::mem::take(&mut self.popup);
                    if menu == 1 && (169. ..=276.).contains(&px) && (26. ..=134.).contains(&y) {
                        match ((y - 27.).max(0.) / 25.) as usize {
                            0 => {
                                self.left = (self.left + if px < 219. { -60. } else { 60. })
                                    .clamp(60., 10800.)
                            }
                            1 => self.reset(),
                            2 => self.finish(false),
                            _ => self.prefs.sound ^= true,
                        }
                    } else if menu == 2 && (25. ..=123.).contains(&px) && (25. ..100.).contains(&y)
                    {
                        self.phase = ((y - 25.) / 25.) as usize;
                        self.reset();
                    }
                } else if (x - 114.).abs() < 14. && (y - 17.).abs() <= 12. {
                    self.popup = 1;
                } else if (x.abs() < 76. && (31. ..=78.).contains(&y))
                    || (x < -40. && (8. ..=28.).contains(&y))
                {
                    self.popup = 3;
                    return true;
                } else if (x + 87.).abs() < 36. && (y - 116.).abs() < 15. {
                    self.popup = 2;
                } else if (x - 82.).abs() < 40. && (y - 116.).abs() < 18. {
                    self.running ^= true;
                } else {
                    return false;
                }
                self.persist();
            }
            Memo => {
                if self.edit.is_some() {
                    if self.inline && (35. ..=62.).contains(&y) && x > 93. {
                        crate::editor::close_quick(true);
                    }
                    return true;
                }
                let before = self.notes.clone();
                let undo_before = self.undo.clone();
                let offset_before = self.offset;
                if (8. ..=28.).contains(&y) && !self.notes.is_empty() && x > 25. {
                    if x > 80. {
                        self.memo_target = None;
                        self.edit(Memo);
                    } else {
                        let name = format!(
                            "island-memos-{}.md",
                            Local::now().format("%Y%m%d-%H%M%S-%f")
                        );
                        if save(&name, &self.notes.join("\n")).is_ok() {
                            self.message("已导出");
                            let _ = std::process::Command::new("explorer.exe")
                                .arg(root())
                                .spawn();
                        } else {
                            self.message("导出失败");
                        }
                    }
                    return true;
                } else if (35. ..=62.).contains(&y) && x.abs() <= 125. {
                    if matches!(self.flash.as_str(), "点击撤销删除" | "点击撤销完成")
                        && x < 90.
                        && let Some((i, v)) = self.undo.take()
                    {
                        self.notes.insert(i.min(self.notes.len()), v);
                        self.message("已撤销");
                    } else {
                        self.memo_target = Some(usize::MAX);
                        self.edit(Memo);
                        return true;
                    }
                } else if (67. ..=141.).contains(&y) && x.abs() < 125. {
                    let n = self.offset + ((y - 67.) / 25.) as usize;
                    let Some(v) = self.notes.get_mut(n) else {
                        return false;
                    };
                    if x < -101. && self.clear_done && v.starts_with("- [ ] ") {
                        self.undo = Some((n, self.notes.remove(n)));
                        self.offset = self.offset.min(self.notes.len().saturating_sub(3));
                        self.message("点击撤销完成");
                    } else if x < -101. {
                        *v = if let Some(s) = v.strip_prefix("- [ ] ") {
                            format!("- [x] {s}")
                        } else if let Some(s) = v.strip_prefix("- [x] ") {
                            format!("- [ ] {s}")
                        } else {
                            format!("- [ ] {v}")
                        };
                    } else if x > 101. {
                        self.undo = Some((n, self.notes.remove(n)));
                        self.offset = self.offset.min(self.notes.len().saturating_sub(3));
                        self.message("点击撤销删除");
                    } else {
                        self.memo_target = Some(n);
                        self.edit(Memo);
                        return true;
                    }
                } else {
                    return false;
                }
                if save("速记.md", &self.notes.join("\n")).is_err() {
                    self.notes = before;
                    self.undo = undo_before;
                    self.offset = offset_before;
                    self.message("写入失败");
                }
            }
            Prompt => {
                if (y - 17.).abs() <= 11. && x < -43.
                    || self.script.is_empty() && (y - 61.).abs() < 21.
                {
                    self.edit(Prompt);
                    return true;
                }
                if (y - 95.).abs() < 7. && !self.script.is_empty() {
                    let half = CX - m.layout().left() - 17.;
                    if x.abs() <= half {
                        let target = (((x + half) / (2. * half) * self.script.len() as f32).round()
                            as i32
                            - 1)
                        .max(0);
                        self.seek(target - self.position as i32);
                        return true;
                    }
                }
                if (y - 121.).abs() > 18. {
                    return false;
                }
                if x.abs() < 18. {
                    if self.script.is_empty() {
                        self.edit(Prompt);
                    } else {
                        if self.position >= self.script.len() as f64 {
                            self.position = 0.;
                        }
                        self.rolling ^= true;
                        self.countdown = if self.rolling {
                            self.prefs.lead as f64
                        } else {
                            0.
                        };
                    }
                } else if x < -99. {
                    self.edit(Prompt);
                } else if x > 88. {
                    self.prefs.pace = self.prefs.pace % 8 + 1;
                    self.persist();
                } else if (x.abs() - 37.).abs() <= 15. {
                    self.seek(x.signum() as i32);
                } else if (x.abs() - 74.).abs() <= 15. {
                    self.section(x > 0.);
                } else {
                    return false;
                }
            }
            Agenda => {
                if x >= 82. && (y - 17.).abs() < 13. {
                    self.browse = None;
                    self.edit(Agenda);
                } else if self.browse.is_some() {
                    self.browse = None;
                } else if x < -35. && (y - 17.).abs() < 13. && !self.agenda.is_empty() {
                    self.browse = Some(0);
                } else if self.following().is_none() && (y - 116.).abs() < 13. && x < -18. {
                    self.prefs.course_on ^= true;
                    self.persist();
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }
    pub fn poll(a: &mut App) {
        let now = a.wall();
        let m = a.motion.target;
        let d = &mut a.data.daily;
        let dt = now - d.last_tick;
        d.last_tick = now;
        if let Some((mode, rx)) = &d.edit {
            let mode = *mode;
            if let Some(text) = match rx.try_recv() {
                Ok(text) => Some(text),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(None),
                Err(_) => None,
            } {
                d.inline = false;
                d.edit = None;
                if text.is_none() {
                    d.memo_target = None;
                }
                if let Some(s) = text {
                    if d.apply(mode, s) {
                        d.message("已保存");
                    } else {
                        d.message("保存失败");
                    }
                    a.set(mode);
                }
                a.dirty = true;
                return;
            }
        }
        if !d.flash.is_empty() && now >= d.flash_end {
            d.flash.clear();
            a.dirty = true;
        }
        if d.running {
            let prev = d.left.ceil();
            d.left = (d.left - dt).max(0.);
            a.dirty |= m == Focus && d.left.ceil() != prev;
            if d.left <= 0. {
                d.finish(true);
                d.persist();
                a.dirty = true;
                if d.prefs.sound {
                    crate::plugins::chime(&a.data.tools.prefs, 1);
                }
                if d.prefs.remind {
                    a.notices.push(
                        now,
                        Card {
                            source: "番茄钟".into(),
                            title: if d.phase == 0 {
                                "休息结束"
                            } else {
                                "本轮专注完成"
                            }
                            .into(),
                            body: format!(
                                "{}   ·   {} 分钟",
                                d.phase_name(),
                                d.prefs.lengths[d.phase]
                            ),
                            app_id: String::new(),
                            logo: None,
                            count: 1,
                        },
                    );
                }
            }
        }
        if d.rolling {
            if m != Prompt {
                d.rolling = false;
                d.countdown = 0.;
            } else if d.countdown > 0. {
                d.countdown = (d.countdown - dt).max(0.);
            } else {
                d.position += dt * d.prefs.pace as f64 / 12.;
                if d.position >= d.script.len() as f64 {
                    d.rolling = false;
                    d.position = d.script.len() as f64;
                }
            }
            a.dirty = true;
        }
        if d.position as usize != d.scroll_saved {
            d.scroll_saved = d.position as usize;
            d.prefs.line = d.scroll_saved;
            d.persist();
        }
        if now < d.next {
            return;
        }
        d.next = now + 0.5;
        let clock = Local::now();
        let day = clock.date_naive();
        d.now = clock.num_seconds_from_midnight() as i64;
        d.agenda = d.calendar.today(day).to_vec();
        if let Some(i) = d.browse {
            d.browse = (!d.agenda.is_empty() && m == Agenda)
                .then_some(i.min(d.agenda.len().saturating_sub(3)));
        }
        a.dirty |= m == Agenda;
        if d.prefs.course_on
            && let Some(c) = d
                .agenda
                .iter()
                .find(|c| stamp(&c.start).is_some_and(|t| (1..=300).contains(&(t - d.now))))
        {
            let key = format!("{day} {}", c.start);
            if key != d.prefs.last {
                d.prefs.last = key;
                d.persist();
                a.notices.push(
                    now,
                    Card {
                        source: "课表".into(),
                        title: c.name.clone(),
                        body: format!("{}    {}", c.start, c.room),
                        app_id: String::new(),
                        logo: None,
                        count: 1,
                    },
                );
            }
        }
    }
    pub fn phase_name(&self) -> &'static str {
        ["专注", "短休息", "长休息"][self.phase]
    }
    pub fn current(&self) -> Option<(&Class, i64, bool)> {
        self.agenda.iter().find_map(|c| {
            let start = stamp(&c.start)?;
            let end = stamp(&c.end)?;
            if self.now >= end {
                None
            } else if self.now >= start {
                Some((c, end - self.now, true))
            } else {
                Some((c, start - self.now, false))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weekly_and_override() {
        let s = Schedule::parse(
            "1 | 08:00 | 08:45 | 化学 | A\n2027-01-04 | -\n2027-01-05 | 09:15 | 10:00 | 英语 | B",
        )
        .unwrap();
        let d = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        assert!(s.today(d).is_empty());
        assert_eq!(s.today(d + chrono::Days::new(7)).len(), 1);
        let mut daily = Daily {
            agenda: s.today(d + chrono::Days::new(1)).to_vec(),
            now: 9 * 3600,
            ..Default::default()
        };
        assert_eq!(daily.current().unwrap().1, 900);
        daily.now += 900;
        assert!(daily.current().unwrap().2);
        daily.now += 2700;
        assert!(daily.current().is_none());
        assert!(Schedule::parse("2 | 09:00 | 06:30 | 课程").is_none());
        assert_eq!(Schedule::parse(&s.lines()).unwrap().counts(), (1, 2));
    }
    #[test]
    fn focus_cycle_pause_and_silence() {
        let mut a = App::new();
        let d = &mut a.data.daily;
        d.prefs.every = 2;
        d.prefs.sound = false;
        d.prefs.remind = false;
        d.left = 1.;
        d.running = true;
        a.advance(1.1);
        Daily::poll(&mut a);
        let d = &mut a.data.daily;
        assert!(d.running);
        assert_eq!(d.phase, 1);
        assert!(a.notices.items.is_empty());
        d.finish(true);
        assert!(!d.running);
        d.finish(true);
        assert_eq!(d.phase, 2);
        assert_eq!(d.left, 900.);
        d.running = false;
        a.advance(4.);
        Daily::poll(&mut a);
        assert_eq!(a.data.daily.left, 900.);
    }
    #[test]
    fn editing_lower_memo_preserves_viewport() {
        let mut d = Daily::load();
        assert!(d.apply(Memo, "一\n二\n三\n四\n五".into()));
        d.offset = 2;
        d.memo_target = Some(4);
        assert!(d.apply(Memo, "新内容".into()));
        assert_eq!(d.offset, 2);
        assert_eq!(d.notes[4], "新内容");
    }
    #[test]
    fn markdown_script_persistence() {
        let mut d = Daily::load();
        assert!(d.apply(Memo, "# 速记\n\n- [ ] 文稿 #练习\n- [x] 整理书桌\n".into()));
        assert!(d.click(Memo, CX - 110., TOP + 79.));
        assert!(d.apply(Prompt, "第一段\n第二段\n第三段".into()));
        d.prefs.line = 1;
        d.persist();
        let d = Daily::load();
        assert_eq!(d.position, 1.);
        assert!(!d.rolling);
        assert_eq!(d.notes[0], "- [x] 文稿 #练习");
        assert_eq!(d.script.len(), 3);
    }
    #[test]
    fn native_multiline_edit_roundtrip() {
        let initial = "- [ ] 复习物理 #学习\n- [x] 完成演示 🎤";
        let rx = crate::editor::open(Memo, initial.into());
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(4))
                .unwrap()
                .unwrap(),
            initial
        );
    }
    #[test]
    fn prompter_wont_collapse_or_restart_on_notice() {
        let mut a = App::new();
        a.motion = crate::motion::Motion::new(Prompt);
        a.data.daily.rolling = true;
        a.data.daily.script = vec!["一".into(), "二".into()];
        a.interactive(CX, 50., false);
        for n in 1..46 {
            a.advance(n as f64 / 60.);
            Daily::poll(&mut a);
            a.interactive(302., 200., false);
        }
        assert_eq!(a.motion.target, Prompt);
        a.set(Notice);
        Daily::poll(&mut a);
        assert!(!a.data.daily.rolling);
        a.set(Prompt);
        Daily::poll(&mut a);
        assert!(!a.data.daily.rolling);
    }
    #[test]
    fn original_controls_and_undo() {
        let mut d = Daily::load();
        d.click(Focus, CX + 82., TOP + 116.);
        assert!(d.running);
        d.click(Focus, CX + 114., TOP + 17.);
        assert_eq!(d.popup, 1);
        d.click(Focus, CX + 68., TOP + 65.);
        assert!(!d.running);
        d.click(Focus, CX - 87., TOP + 116.);
        d.click(Focus, CX - 90., TOP + 65.);
        assert_eq!(d.phase, 1);
        assert!(d.apply(Memo, "- [ ] 示例 #标签".into()));
        d.click(Memo, CX + 113., TOP + 79.);
        assert!(d.notes.is_empty());
        d.click(Memo, CX - 27., TOP + 49.);
        assert_eq!(d.notes[0], "- [ ] 示例 #标签");
        d.clear_done = true;
        d.click(Memo, CX - 112., TOP + 79.);
        assert!(d.notes.is_empty());
        d.click(Memo, CX - 27., TOP + 49.);
        assert_eq!(d.notes[0], "- [ ] 示例 #标签");
        d.set_script("很长很长的一段文字需要分成好几行显示在屏幕中。\n下一段");
        d.section(true);
        assert_eq!(d.position, 2.);
        d.section(false);
        assert_eq!(d.position, 0.);
    }
    #[test]
    fn interrupted_transport_and_skip() {
        let mut a = App::new();
        a.motion = crate::motion::Motion::new(Panel);
        a.data.playing = false;
        a.advance(0.04);
        let halfway = a.data.play_mix;
        assert!(halfway > 0. && halfway < 1.);
        a.data.playing = true;
        a.advance(0.041);
        assert!((a.data.play_mix - halfway).abs() < 0.03);
        a.advance(1.);
        assert_eq!(a.data.play_mix, 1.);
        let p = a.data.progress();
        a.data.change_track(true);
        assert_eq!(a.data.progress(), p);
        a.advance(1.09);
        let p = a.data.progress();
        a.data.change_track(false);
        assert_eq!(a.data.progress(), p);
    }
}

#[cfg(test)]
mod parity_tests {
    use super::*;
    #[test]
    fn only_completed_work_updates_stats() {
        let mut d = Daily::default();
        d.finish(false);
        d.finish(true);
        assert_eq!(d.week()[6], 0);
        d.finish(true);
        assert_eq!(d.week()[6], 1);
    }
    #[test]
    fn daily_browse_and_seek() {
        let mut d = Daily {
            agenda: vec![Class::default(); 5],
            ..Default::default()
        };
        for _ in 0..6 {
            assert!(d.wheel(Agenda, true));
        }
        assert_eq!(d.browse, Some(2));
        assert!(d.click(Agenda, CX, TOP + 54.));
        assert!(d.browse.is_none());
        d.set_script("1\n2\n3\n4");
        assert!(d.click(Prompt, CX, TOP + 95.));
        assert_eq!(d.position, 1.);
    }
}
