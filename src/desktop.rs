use crate::{app::App, daily, notices::Card};
use serde::{Deserialize, Serialize};
use windows::Win32::UI::Shell::*;

const WATER: &str = "喝水提醒";
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Desktop {
    pub minutes: u32,
    pub clipboard: bool,
    pub no_cursor: bool,
    pub load_alerts: bool,
    pub show_load: bool,
    pub find_key: usize,
    reduced: bool,
    keep_open: bool,
    #[serde(skip)]
    next: f64,
}
impl Desktop {
    pub fn load(a: &mut App) -> Self {
        let mut d: Self = std::fs::read(daily::root().join("desktop.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !matches!(d.minutes, 30 | 45 | 60 | 90) {
            d.minutes = 0;
        }
        a.reduced = d.reduced;
        a.collapse_on_leave = !d.keep_open;
        d.next = a.wall() + 60. * d.minutes as f64;
        d
    }
    pub fn action(&mut self, a: &mut App, id: i32) -> std::io::Result<()> {
        match id {
            90..=94 => {
                self.minutes = [0, 30, 45, 60, 90][(id - 90) as usize];
                self.next = a.wall() + 60. * self.minutes as f64;
            }
            95 if self.minutes > 0 => {
                self.next = a.wall() + 60. * f64::from(a.data.tools.prefs.snooze)
            }
            13 | 18 | 96 => {}
            _ => return Ok(()),
        }
        if (90..=95).contains(&id) {
            a.notices.items.retain(|(_, c)| c.source != WATER);
            if a.data.card.source == WATER {
                a.dismiss_notice();
            }
        }
        self.reduced = a.reduced;
        self.keep_open = !a.collapse_on_leave;
        daily::save("desktop.json", &serde_json::to_string_pretty(self)?)
    }
    pub fn tick(&mut self, a: &mut App) {
        self.check(a, || {
            unsafe { SHQueryUserNotificationState() }
                .is_ok_and(|q| matches!(q, QUNS_ACCEPTS_NOTIFICATIONS | QUNS_APP))
        });
    }
    fn check(&mut self, a: &mut App, allowed: impl FnOnce() -> bool) {
        let now = a.wall();
        if self.minutes == 0 || now < self.next {
            return;
        }
        use chrono::Timelike;
        let clock = chrono::Local::now();
        if !a
            .data
            .tools
            .prefs
            .water_allowed((clock.hour() * 2 + clock.minute() / 30) as u8)
        {
            self.next = now + f64::from(60 - clock.second());
            return;
        }
        if a.reel.is_some()
            || a.data.daily.inline
            || a.drag.is_some()
            || a.motion.target.hud()
            || !a.notices.items.is_empty()
            || !allowed()
        {
            self.next = now + 60.;
            return;
        }
        self.next = now + 60. * self.minutes as f64;
        a.notices.push(
            now,
            Card {
                source: WATER.into(),
                title: "喝口水吧".into(),
                body: "起身活动一下，放松肩颈".into(),
                app_id: String::new(),
                logo: None,
                count: 1,
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::Mode;
    #[test]
    fn reminder_resumes_once_and_restores_panel() {
        std::fs::create_dir_all(daily::root()).unwrap();
        let mut a = App::new();
        let mut d = Desktop::default();
        a.set(Mode::Panel);
        d.check(&mut a, || panic!());
        d.action(&mut a, 91).unwrap();
        a.advance(9000.);
        d.check(&mut a, || false);
        assert!(a.notices.items.is_empty());
        a.advance(9061.);
        d.check(&mut a, || true);
        d.check(&mut a, || true);
        assert_eq!(a.notices.items.len(), 1);
        a.notice_tick(false);
        assert_eq!(a.motion.target, Mode::Notice);
        d.action(&mut a, 95).unwrap();
        assert_eq!(a.motion.target, Mode::Panel);
        assert_eq!(d.next, 9661.);
        a.data.tools.prefs.snooze = 15;
        d.action(&mut a, 95).unwrap();
        assert_eq!(d.next, 9961.);
        a.reduced = true;
        a.collapse_on_leave = false;
        d.action(&mut a, 90).unwrap();
        let mut b = App::new();
        assert_eq!(Desktop::load(&mut b).minutes, 0);
        assert!(b.reduced && !b.collapse_on_leave);
    }
}
