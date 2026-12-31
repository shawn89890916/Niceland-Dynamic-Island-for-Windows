use super::*;
use crate::placement::settings;
use chrono::{Local, TimeZone};
use std::fs;
use windows::Win32::UI::Shell::*;

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(data: *const u8, module: usize, flags: u32) -> i32;
}
fn bell(tone: usize, gain: u8) -> Vec<u8> {
    let mut wav = b"RIFF....WAVEfmt ".to_vec();
    for n in [16u32, 65537, 24000, 48000, 1048578] {
        wav.extend(n.to_le_bytes());
    }
    wav.extend(b"data");
    wav.extend(24000u32.to_le_bytes());
    wav[4..8].copy_from_slice(&24036u32.to_le_bytes());
    let (freq, decay, edge) = match tone {
        1 => (590., 8., 0.07),
        2 => (1120., 13., 0.28),
        _ => (820., 10., 0.17),
    };
    for i in 0..12000 {
        let t = i as f32 / 24000.;
        let phase = std::f32::consts::TAU * freq * t;
        let wave = phase.sin() + edge * (2.02 * phase).sin();
        let env = (t * 150.).min(1.) * (-t * decay).exp() * ((0.5 - t) * 40.).min(1.);
        wav.extend(((wave * env * gain.min(100) as f32 * 210.) as i16).to_le_bytes());
    }
    wav
}
pub fn chime(o: &crate::options::Options, index: usize) {
    let (tone, gain) = (o.tone[index], o.gain[index]);
    if gain > 0 {
        std::thread::spawn(move || {
            let pcm = bell(tone, gain);
            unsafe {
                PlaySoundW(pcm.as_ptr(), 0, 6);
            }
        });
    }
}
#[test]
fn bell_levels() {
    let soft = bell(1, 0);
    assert_eq!(soft.len(), 24044);
    assert!(soft[44..].iter().all(|s| *s == 0));
    assert_ne!(bell(2, 65), bell(0, 65));
}
fn next_alarm(now: chrono::DateTime<Local>, hour: u32, minute: u32) -> Option<i64> {
    (0..3).find_map(|days| {
        let t = (now.date_naive() + chrono::Days::new(days)).and_hms_opt(hour, minute, 0)?;
        let result = Local.from_local_datetime(&t);
        [result.earliest(), result.latest()]
            .into_iter()
            .flatten()
            .find(|x| *x > now)
            .map(|x| x.timestamp())
    })
}
fn fmt_alarm(t: i64) -> String {
    Local
        .timestamp_opt(t, 0)
        .single()
        .map(|d| d.format("%m/%d   %H:%M").to_string())
        .unwrap_or_default()
}
pub fn pick(hwnd: HWND, p: POINT, start: i32, n: i32, unit: &str) -> Result<Option<i32>> {
    unsafe {
        let menu = CreatePopupMenu()?;
        for i in 0..n {
            let flags = if i > 0 && i % 12 == 0 {
                MF_MENUBARBREAK
            } else {
                MF_STRING
            };
            AppendMenuW(
                menu,
                flags,
                (i + 1) as usize,
                &HSTRING::from(format!("{:02} {unit}", start + i)),
            )?;
        }
        let v = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            p.x,
            p.y,
            None,
            hwnd,
            None,
        )
        .0;
        DestroyMenu(menu)?;
        Ok((v > 0).then_some(start + v - 1))
    }
}
#[derive(Default)]
pub struct Plugins {
    pub desktop: desktop::Desktop,
    pub compact: bool,
    pub tabs: bool,
    pub delay: i32,
    pub ring: i32,
    pub sound: bool,
    alarm: Option<i64>,
    snooze_until: i64,
    check: f64,
    expired: bool,
    tray: Tray,
}
impl Plugins {
    pub fn load(test: bool) -> Self {
        let mut s = Self {
            compact: true,
            tabs: true,
            ring: 1,
            sound: true,
            ..Default::default()
        };
        if !test {
            let read = |file: &str| fs::read_to_string(settings().join(file)).unwrap_or_default();
            for item in read("features").split_whitespace() {
                match item {
                    "plain" => s.compact = false,
                    "no-tabs" => s.tabs = false,
                    "silent" => s.sound = false,
                    "fast" => s.delay = 250,
                    "slow" => s.delay = 500,
                    "tray" => s.ring = 2,
                    "no-ring" => s.ring = 0,
                    _ => {}
                }
            }
            s.alarm = read("alarm")
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|t| !fmt_alarm(*t).is_empty());
        }
        s
    }
    fn save(&self) -> std::io::Result<()> {
        let flags = [
            if self.compact { "" } else { "plain" },
            if self.tabs { "" } else { "no-tabs" },
            if self.sound { "" } else { "silent" },
            match self.delay {
                250 => "fast",
                500 => "slow",
                _ => "",
            },
            match self.ring {
                0 => "no-ring",
                2 => "tray",
                _ => "",
            },
        ];
        fs::write(settings().join("features"), flags.join(" "))
    }
    fn schedule(&mut self, t: Option<i64>) {
        self.alarm = t;
        self.snooze_until = 0;
        let _ = fs::write(
            settings().join("alarm"),
            t.map(|v| v.to_string()).unwrap_or_default(),
        );
    }
    pub fn menu(&self, menu: HMENU, clock: HMENU, enabled: bool, snooze: u8) -> Result<()> {
        unsafe {
            let submenu = |parent: HMENU, name: &str| -> Result<HMENU> {
                let m = CreatePopupMenu()?;
                AppendMenuW(parent, MF_POPUP, m.0 as usize, &HSTRING::from(name))?;
                Ok(m)
            };
            let item = |m: HMENU, id: usize, label: &str, on: bool| {
                AppendMenuW(
                    m,
                    if on { MF_CHECKED } else { MF_STRING },
                    id,
                    &HSTRING::from(label),
                )
            };
            AppendMenuW(clock, MF_SEPARATOR, 0, PCWSTR::null())?;
            if enabled {
                item(clock, 50, "新建闹钟…", false)?;
                if let Some(t) = self.alarm {
                    item(clock, 51, &format!("取消闹钟    {}", fmt_alarm(t)), false)?;
                }
                if self.snooze_until > Local::now().timestamp() {
                    item(clock, 52, "闹钟稍后提醒    5 分钟", false)?;
                }
                item(clock, 53, "到时提示音", self.sound)?;
            }
            let m = submenu(menu, "原生插件")?;
            item(m, 54, "Mac 紧凑样式与隐私指示", self.compact)?;
            let tab = submenu(m, "上沿切换")?;
            item(tab, 55, "启用单色图标栏", self.tabs)?;
            for (id, delay, label) in [
                (56, 0, "点击切换"),
                (57, 250, "悬停切换    250 ms"),
                (58, 500, "悬停切换    500 ms"),
            ] {
                item(tab, id, label, self.delay == delay)?;
            }
            let find = submenu(m, "屏幕搜索快捷键")?;
            for (i, label) in [
                "关闭",
                "Ctrl + Alt + F",
                "Ctrl + Shift + F",
                "Alt + Shift + F",
            ]
            .iter()
            .enumerate()
            {
                item(find, 110 + i, label, self.desktop.find_key == i)?;
            }
            item(m, 114, "收起时显示 CPU 副岛", self.desktop.show_load)?;
            let water = submenu(m, "喝水提醒")?;
            for (id, t) in [0, 30, 45, 60, 90].into_iter().enumerate() {
                let label = if t == 0 {
                    "关闭".to_string()
                } else {
                    format!("每 {t} 分钟")
                };
                item(water, 90 + id, &label, t == self.desktop.minutes)?;
            }
            if self.desktop.minutes > 0 {
                item(water, 95, &format!("{snooze} 分钟后提醒"), false)?;
            }
            let ring = submenu(m, "电量与网络状态环")?;
            for (id, label) in [(59, "关闭"), (60, "岛内查看"), (61, "任务栏通知区域")]
            {
                item(ring, id, label, self.ring == id as i32 - 59)?;
            }
            if self.ring != 0 {
                item(menu, 62, "查看电量与网络", false)?;
            }
            Ok(())
        }
    }
    pub fn action(&mut self, id: i32, hwnd: HWND, p: POINT, a: &mut App) -> Result<()> {
        match id {
            50 => {
                if let Some(h) = pick(hwnd, p, 0, 24, "时")?
                    && let Some(m) = pick(hwnd, p, 0, 60, "分")?
                {
                    self.schedule(next_alarm(Local::now(), h as u32, m as u32));
                    if let Some(t) = self.alarm {
                        a.notices.push(
                            a.wall(),
                            notices::Card {
                                source: "闹钟".into(),
                                title: fmt_alarm(t),
                                body: "已设置一次提醒".into(),
                                app_id: String::new(),
                                logo: None,
                                count: 1,
                            },
                        );
                    }
                }
            }
            51 => self.schedule(None),
            52 => {
                self.schedule(Some(Local::now().timestamp() + 300));
                if a.data.card.source == "闹钟" {
                    a.dismiss_notice();
                }
            }
            53 => self.sound = !self.sound,
            54 => self.compact = !self.compact,
            55 => self.tabs = !self.tabs,
            56..=58 => {
                self.tabs = true;
                self.delay = (id - 56) * 250;
            }
            59..=61 => {
                self.ring = id - 59;
                if self.ring == 0 && a.motion.target == Mode::Status {
                    a.set(a.home);
                }
            }
            62 => {
                a.manual();
                a.set(Mode::Status);
            }
            _ => {}
        }
        self.save()?;
        a.dirty = true;
        Ok(())
    }
    fn take_due(&mut self, now: i64) -> Option<i64> {
        self.alarm
            .filter(|t| *t <= now)
            .and_then(|_| self.alarm.take())
    }
    pub fn reset_tray(&mut self) {
        self.tray = Tray::default();
    }
    pub fn update(&mut self, hwnd: HWND, a: &mut App, live: &live::Live) {
        a.tabs_enabled = self.tabs && !live.alerting();
        a.data.no_timer = live.enabled && !live.timer_enabled;
        a.hover_delay = self.delay as f64 / 1000.;
        a.data.plain = !self.compact;
        let expired = live.watch.expired();
        if expired && !self.expired && self.sound {
            chime(&a.data.tools.prefs, 0);
        }
        self.expired = expired;
        if a.wall() < self.check {
            return;
        }
        self.check = a.wall() + 0.35;
        self.desktop.tick(a);
        self.tray
            .update(hwnd, (self.ring == 2).then_some(a.data.status));
        let now = Local::now().timestamp();
        if live.timer_enabled
            && let Some(t) = self.take_due(now)
        {
            self.schedule(None);
            if now - t <= 1800 {
                self.snooze_until = now + 300;
                if self.sound {
                    chime(&a.data.tools.prefs, 0);
                }
                a.manual();
                a.notices.items.push_front((
                    a.wall(),
                    notices::Card {
                        source: "闹钟".into(),
                        title: fmt_alarm(t),
                        body: "时间到了    ·    右键可推迟 5 分钟".into(),
                        app_id: String::new(),
                        logo: None,
                        count: 1,
                    },
                ));
            }
        }
    }
}
#[derive(Default)]
struct Tray {
    item: Option<NOTIFYICONDATAW>,
    reading: Option<tabs::Reading>,
}
impl Tray {
    fn update(&mut self, h: HWND, r: Option<tabs::Reading>) {
        if self.reading == r {
            return;
        }
        unsafe {
            let Some(data) = r else {
                self.remove();
                return;
            };
            let mut rgba = [0u8; 32 * 32 * 4];
            for y in 0..32 {
                for x in 0..32 {
                    let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
                    let radius = dx.hypot(dy);
                    let angle =
                        dx.atan2(-dy).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                    let px = if radius <= 6. {
                        if data.online == Some(true) {
                            [255, 182, 85, 255]
                        } else {
                            [70, 130, 255, 255]
                        }
                    } else if (10. ..=15.5).contains(&radius) {
                        if angle < data.battery.unwrap_or(0) as f32 / 100. {
                            [144, 221, 78, 255]
                        } else {
                            [111, 111, 111, 255]
                        }
                    } else {
                        [0; 4]
                    };
                    rgba[(y * 32 + x) * 4..(y * 32 + x + 1) * 4].copy_from_slice(&px);
                }
            }
            let Ok(icon) = CreateIcon(None, 32, 32, 1, 32, [0u8; 128].as_ptr(), rgba.as_ptr())
            else {
                return;
            };
            let mut item = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: h,
                uID: 26,
                uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
                uCallbackMessage: WM_APP + 26,
                hIcon: icon,
                ..Default::default()
            };
            let tip = format!(
                "{}   ·   {}",
                data.battery
                    .map(|n| format!("电量 {n}%"))
                    .unwrap_or_else(|| "无电池".into()),
                if data.online == Some(true) {
                    "已联网"
                } else {
                    "未联网"
                }
            );
            for (out, c) in item.szTip.iter_mut().zip(tip.encode_utf16()) {
                *out = c;
            }
            if Shell_NotifyIconW(
                if self.item.is_some() {
                    NIM_MODIFY
                } else {
                    NIM_ADD
                },
                &item,
            )
            .as_bool()
            {
                self.item = Some(item);
                self.reading = r;
            }
            let _ = DestroyIcon(icon);
        }
    }
    fn remove(&mut self) {
        if let Some(n) = self.item.take() {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &n);
            }
        }
        self.reading = None;
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alarm_rollover_and_no_replay() {
        let now = Local.with_ymd_and_hms(2026, 12, 29, 23, 59, 30).unwrap();
        let due = next_alarm(now, 0, 1).unwrap();
        assert_eq!(due - now.timestamp(), 90);
        let mut p = Plugins {
            alarm: Some(due),
            ..Default::default()
        };
        assert_eq!(p.take_due(due - 1), None);
        assert_eq!(p.take_due(due + 2), Some(due));
        assert_eq!(p.take_due(due + 3), None);
    }
}
