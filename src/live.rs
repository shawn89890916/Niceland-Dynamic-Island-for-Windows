use crate::{
    app::App,
    media::{self, Action, Media},
    motion::*,
    render::Renderer,
    timer::{self, State},
};
use Mode::*;
use std::sync::mpsc::{Receiver, SyncSender};
#[derive(Default)]
struct Alert {
    pending: bool,
    until: Option<f64>,
    restore_panel: bool,
}
impl Alert {
    fn update(&mut self, old: State, new: State) {
        if !new.expired() {
            *self = Self::default();
        } else if !old.expired() {
            self.pending = true;
        }
    }
    fn show(&mut self, a: &mut App, has_media: bool) {
        if a.drag.is_some() || a.motion.target.hud() {
            return;
        }
        if self.pending {
            self.pending = false;
            self.restore_panel = a.motion.target == Panel;
            self.until = Some(a.wall() + 5.);
            a.set(Timer);
        } else if self.until.is_some_and(|until| a.wall() >= until) {
            self.until = None;
            if a.motion.target == Timer {
                a.set(if self.restore_panel && has_media {
                    Panel
                } else {
                    a.home
                });
            }
        }
    }
}
pub struct Live {
    pub enabled: bool,
    pub levels: crate::levels::Levels,
    commands: SyncSender<Action>,
    media: Receiver<Media>,
    timer: SyncSender<String>,
    states: Receiver<State>,
    latest: Media,
    pub watch: State,
    pub timer_enabled: bool,
    alert: Alert,
    slot: usize,

    auto_close: Option<f64>,
    position: f32,
}
impl Live {
    pub fn new(a: &mut App, g: &mut Renderer) -> Self {
        let (commands, media) = media::spawn();
        let (timer, states) = timer::spawn(std::env::current_exe().unwrap());
        let mut live = Self {
            enabled: true,
            levels: crate::levels::Levels::new(),
            commands,
            media,
            timer,
            states,
            latest: Media::default(),
            watch: State::default(),
            timer_enabled: !crate::placement::settings().join("timer-disabled").exists(),
            alert: Alert::default(),
            slot: 0,

            auto_close: None,
            position: 0.,
        };
        live.load(a, g);
        live
    }
    fn home(&self) -> Mode {
        match (
            self.latest.playing && !self.latest.title.is_empty(),
            self.watch.active,
        ) {
            (true, true) => Dual,
            (false, true) => Clock,
            (true, false) => Music,
            _ => Idle,
        }
    }
    fn sync_home(&self, a: &mut App, force: bool) {
        let home = a.data.tools.agent.home(self.home(), &a.data.tools.prefs);
        a.home = home;
        if a.motion.target.hud() {
            // A timer heartbeat must not close the expanded music view.
            a.restore = match a.restore {
                Panel if !self.latest.title.is_empty() => Panel,
                m if m.tool() => m,
                Status => Status,
                Timer if self.watch.active => Timer,
                _ => home,
            };
        }
        if force
            || (!a.motion.target.hud()
                && !a.motion.target.tool()
                && !matches!(a.motion.target, Panel | Status)
                && (a.motion.target != Timer || !self.watch.active))
        {
            a.set(home);
        }
    }
    fn watch(&self, a: &mut App) {
        a.data.running = self.watch.running;
        a.data.timer = self.watch.seconds;
        a.data.countdown = self.watch.total;
        a.data.expired = self.watch.expired();
        a.data.lap = self.watch.lap;
        a.dirty = true;
    }
    pub fn load(&mut self, a: &mut App, g: &mut Renderer) {
        self.enabled = true;
        a.reel = None;
        a.speed = 1.;
        self.restore_art(g);
        let d = &mut a.data;
        d.track = 4 + self.slot;
        d.previous_track = d.track;
        d.switch_start = -2.;
        d.pos = self.position;
        d.duration = self.latest.duration;
        d.controls = self.latest.controls;
        d.playing = self.latest.playing;
        self.watch(a);
        self.sync_home(a, true);
    }
    pub fn restore_art(&self, g: &mut Renderer) {
        g.media(self.slot, &self.latest);
    }
    pub fn custom_timer(&mut self, seconds: u32, a: &mut App, g: &mut Renderer) {
        if self.timer_enabled && (1..=86400).contains(&seconds) {
            if !self.enabled {
                self.load(a, g);
            }
            let _ = self.timer.try_send(format!("count:{seconds}"));
        }
    }
    pub fn command(&mut self, a: &mut App, g: &mut Renderer, id: i32) {
        if id == 4604 {
            self.toggle_mix(a);
            return;
        }
        if (4600..=4799).contains(&id) {
            self.music_action(id);
            return;
        }
        if self.enabled && matches!(id, 10 | 11) {
            self.levels
                .request(a, if id == 10 { Volume } else { Light }, 0., None);
            return;
        }
        if id == 24 {
            if !self.watch.active {
                let path = crate::placement::settings().join("timer-disabled");
                if self.timer_enabled {
                    if std::fs::write(path, b"disabled").is_ok() {
                        self.timer_enabled = false;
                    }
                } else if std::fs::remove_file(path).is_ok() {
                    self.timer_enabled = true;
                }
            }
            return;
        }
        if id == 25 || (30..36).contains(&id) {
            if self.timer_enabled {
                if !self.enabled {
                    self.load(a, g);
                }
                let command = if id == 25 {
                    "count:300"
                } else {
                    timer::PRESETS[(id - 30) as usize].1
                };
                let _ = self.timer.try_send(command.into());
            }
            return;
        }
        if (21..=23).contains(&id) {
            if id == 22 && !self.timer_enabled {
                return;
            }
            if !self.enabled || id == 21 {
                self.load(a, g);
            }
            if id != 21 {
                let _ = self
                    .timer
                    .try_send(if id == 22 { "start" } else { "stop" }.into());
            }
            return;
        }
        if self.enabled && matches!(id, 1 | 2 | 4..=9 | 12) {
            self.alert.until = None;
            self.enabled = false;
            let order = a.data.order;
            let status = a.data.status;
            let daily = std::mem::take(&mut a.data.daily);
            let tools = std::mem::take(&mut a.data.tools);
            a.data = App::new().data;
            a.data.daily = daily;
            a.data.tools = tools;
            a.data.order = order;
            a.data.status = status;
        }
        a.command(id)
    }
    pub fn poll(&mut self, a: &mut App, g: &mut Renderer) {
        self.levels.poll(a, self.enabled);
        if a.data.mix.open && a.data.mix.drag.is_none() {
            let values = [
                self.latest
                    .mixer
                    .map(|v| if v.muted { 0. } else { v.volume }),
                self.levels.current(),
            ];
            a.dirty |= a.data.mix.values != values || a.data.time - a.data.mix.start < 0.4;
            a.data.mix.values = values;
        }
        while let Ok(state) = self.states.try_recv() {
            if state == self.watch {
                continue;
            }
            let changed_task = state.active != self.watch.active || state.total != self.watch.total;
            self.alert.update(self.watch, state);
            if !a.data.tools.prefs.timer_hint {
                self.alert.pending = false;
            }
            self.watch = state;
            if self.enabled {
                if a.data.running != state.running
                    || changed_task
                    || a.data.lap != state.lap
                    || a.data.expired != state.expired()
                    || (a.data.timer - state.seconds).abs() > 0.05
                {
                    self.watch(a);
                }
                if changed_task {
                    self.sync_home(
                        a,
                        state.active && !matches!(a.motion.target, Timer | Notice),
                    );
                }
            }
        }
        while let Ok(mut m) = self.media.try_recv() {
            let changed = m.title != self.latest.title
                || m.artist != self.latest.artist
                || m.source != self.latest.source;
            let same_cover = changed && m.pixels.is_some() && m.pixels == self.latest.pixels;
            let old_home = self.home();
            let show = m.playing && !m.title.is_empty() && (changed || !self.latest.playing);
            let artwork = m.pixels.is_some();
            let now = a.wall();
            let source = a.data.dominant_track();
            if changed {
                // Reuse the fainter slot when another skip interrupts a dissolve.
                self.slot = if source == 4 { 1 } else { 0 };
            } else if !artwork {
                m.pixels = self.latest.pixels.take();
            }
            let seek = changed || m.position != self.latest.position || !m.playing;
            if seek {
                self.position = m.position.min(m.duration);
            }
            if self.latest.source != m.source {
                a.data.mix.drag = None;
            }
            self.latest = m;
            if !self.enabled {
                continue;
            }
            let d = &mut a.data;
            if changed || artwork {
                self.restore_art(g);
                a.dirty = true;
            }
            if changed {
                d.old_progress = d.progress();
                d.same_cover = same_cover;
                d.previous_track = source;
                d.track = 4 + self.slot;
                d.switch_start = if a.reduced { -2. } else { d.time };
            }
            if seek && (changed || !self.latest.playing || (self.position - d.pos).abs() > 1.4) {
                d.pos = self.position;
            }
            a.dirty |= d.controls != self.latest.controls
                || changed
                || d.playing != self.latest.playing
                || d.duration != self.latest.duration
                || seek && a.motion.target == Panel;
            d.controls = self.latest.controls;
            d.playing = self.latest.playing;
            d.duration = self.latest.duration;
            if self.home() != old_home || changed && self.latest.title.is_empty() {
                self.sync_home(a, false);
            }
            if show
                && a.data.tools.prefs.auto_music
                && a.motion.target == Music
                && a.drag.is_none()
                && a.reel.is_none()
            {
                a.set(Panel);
                self.auto_close = Some(now + 4.);
            }
        }
        if let Some(end) = self.auto_close {
            if a.entered || a.drag.is_some() || a.motion.target != Panel || a.reel.is_some() {
                self.auto_close = None;
            } else if a.wall() >= end {
                self.auto_close = None;
                a.set(a.home);
            }
        }
        if !self.enabled && self.alert.pending && a.drag.is_none() {
            self.load(a, g);
        }
        if self.enabled {
            if self.alert.pending && a.motion.target == Notice && a.drag.is_none() {
                a.dismiss_notice();
            }
            self.alert.show(a, !self.latest.title.is_empty());
        }
    }
    pub fn alerting(&self) -> bool {
        self.alert.pending || self.alert.until.is_some()
    }
    pub fn click(&mut self, a: &mut App, x: f32, y: f32) {
        if self.enabled {
            self.alert.until = None;
            let m = a.motion.target;
            if m == Notice {
                if let Some(i) = a
                    .data
                    .card
                    .app_id
                    .strip_prefix("local.agent.")
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|i| *i < crate::agents::NAMES.len())
                {
                    a.data.tools.agent.select(i);
                    a.set(Agents);
                    return;
                }
                if a.data.card.app_id == "local.clip" && a.data.tools.enabled {
                    a.set(Clipboard);
                    return;
                }
                a.dismiss_notice();
                return;
            }
            if Hit::at(m, x, y) == Hit::Level {
                let g = m.geo();
                self.levels
                    .request(a, m, 0., Some((x - g.left() - 40.) / (g.w - 59.)));
                return;
            }
            let act = match Hit::at(m, x, y) {
                Hit::Pause | Hit::Lap => {
                    if !self.watch.active {
                        if self.timer_enabled && Hit::at(m, x, y) == Hit::Pause {
                            let _ = self.timer.try_send("start".into());
                        }
                        return;
                    }
                    let _ = self.timer.try_send(
                        if Hit::at(m, x, y) == Hit::Pause {
                            "pause"
                        } else {
                            "lap"
                        }
                        .into(),
                    );
                    return;
                }
                Hit::Mute => {
                    self.levels.mute();
                    return;
                }
                Hit::Player => Action::Focus,
                Hit::Play if self.latest.controls[1] => Action::Toggle,
                Hit::Previous if self.latest.controls[0] => Action::Prev,
                Hit::Next if self.latest.controls[2] => Action::Next,
                Hit::Play | Hit::Next | Hit::Previous => return,
                Hit::Seek => {
                    let g = m.geo();
                    if a.data.duration <= 0. {
                        return;
                    }
                    let p = ((x - g.left() - (TRACK_INSET * PANEL_SCALE))
                        / (g.w - 2. * (TRACK_INSET * PANEL_SCALE)))
                        .clamp(0., 0.999)
                        * a.data.duration;
                    a.data.pos = p;
                    Action::Seek(p)
                }
                _ => {
                    a.click(x, y);
                    return;
                }
            };
            if !self.latest.title.is_empty() {
                let _ = self.commands.try_send(act);
            }
        } else {
            a.click(x, y)
        }
    }
}
#[derive(Default)]
pub struct Mix {
    pub open: bool,
    pub drag: Option<usize>,
    pub values: [Option<f32>; 2],
    pub start: f32,
}
impl Live {
    fn toggle_mix(&self, a: &mut App) {
        a.set(Panel);
        a.data.mix.open = !a.data.mix.open;
        a.data.mix.start = a.data.time;
        a.dirty = true;
    }
    pub fn mix_down(&mut self, a: &mut App, x: f32, y: f32) -> bool {
        if !a.data.mix.open || a.motion.target != Panel {
            return false;
        }
        let y = (y - TOP - a.data.toolbar * 20.) / PANEL_SCALE;
        if !(63. ..127.).contains(&y) {
            return false;
        }
        let i = usize::from(y >= 94.);
        if a.data.mix.values[i].is_some() {
            if x < CX - 74. * PANEL_SCALE {
                if i == 0 {
                    self.music_action(4603);
                } else {
                    self.levels.mute();
                }
            } else {
                a.data.mix.drag = Some(i);
                self.mix_move(a, x);
            }
        }
        true
    }
    pub fn mix_move(&self, a: &mut App, x: f32) {
        if let Some(i) = a.data.mix.drag {
            a.data.mix.values[i] = Some((((x - CX) / PANEL_SCALE + 71.) / 139.).clamp(0., 1.));
            a.dirty = true;
        }
    }
    pub fn mix_up(&mut self, a: &mut App) {
        if let Some(i) = a.data.mix.drag.take()
            && let Some(v) = a.data.mix.values[i]
        {
            if i == 0 {
                let _ = self.commands.try_send(Action::Mixer(
                    self.latest.source.clone(),
                    crate::player::Change::Volume(v),
                ));
            } else {
                self.levels.request(a, Volume, 0., Some(v));
            }
        }
    }
    pub fn music_menu(
        &self,
        menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    ) -> windows::core::Result<()> {
        if self.enabled {
            media::music_menu::append(menu, &self.latest)?;
        }
        Ok(())
    }
    fn music_action(&self, id: i32) {
        if let Some(act) = media::music_menu::action(&self.latest, id) {
            let _ = self.commands.try_send(act);
        }
    }
    pub fn music_popup(
        &self,
        hwnd: windows::Win32::Foundation::HWND,
        a: &mut App,
        x: f32,
        y: f32,
    ) -> bool {
        if !self.enabled
            || a.motion.target != Panel
            || (x - CX - 95. * PANEL_SCALE).abs() > 15. * PANEL_SCALE
            || (y - TOP - 43. * PANEL_SCALE).abs() > 20. * PANEL_SCALE
        {
            return false;
        }
        if a.data.mix.open {
            self.toggle_mix(a);
            return true;
        }
        if let Ok(id) = media::music_menu::popup(hwnd, &self.latest) {
            if id == 4604 {
                self.toggle_mix(a);
                return true;
            }
            self.music_action(id);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reminder_waits_for_volume_and_capture_then_restores_music_once() {
        let mut a = App::new();
        a.home = Dual;
        a.set(Panel);
        a.hud(Volume, 0.);
        let expired = State {
            active: true,
            total: 60,
            ..State::default()
        };
        let mut alert = Alert::default();
        alert.update(State::default(), expired);
        alert.show(&mut a, true);
        assert_eq!(a.motion.target, Volume);
        a.advance(1.6);
        a.drag = Some((120., 14.));
        alert.show(&mut a, true);
        assert_eq!(a.motion.target, Panel);
        a.drag = None;
        alert.show(&mut a, true);
        assert_eq!(a.motion.target, Timer);
        a.advance(6.7);
        alert.show(&mut a, true);
        assert_eq!(a.motion.target, Panel);
        alert.update(expired, expired);
        alert.show(&mut a, true);
        assert_eq!(a.motion.target, Panel);
    }
    #[test]
    fn stopped_media_is_not_restored() {
        let mut a = App::new();
        a.set(Panel);
        a.home = Clock;
        let mut alert = Alert {
            pending: true,
            ..Alert::default()
        };
        alert.show(&mut a, true);
        a.advance(5.2);
        alert.show(&mut a, false);
        assert_eq!(a.motion.target, Clock);
    }
}
