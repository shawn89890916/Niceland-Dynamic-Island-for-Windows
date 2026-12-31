use crate::{motion::*, render::Data};
use Mode::*;
pub struct App {
    pub tabs_enabled: bool,
    pub hover_delay: f64,
    dwell: Option<f64>,
    reveal: crate::tabs::Reveal,
    pub notices: crate::notices::Queue,
    pub motion: Motion,
    pub data: Data,
    pub home: Mode,
    pub reel: Option<f64>,
    pub speed: f64,
    pub now: f64,
    pub(crate) step: f32,
    previous: f64,
    pub collapse_on_leave: bool,
    pub(crate) entered: bool,
    outside_since: Option<f64>,
    magnet: Magnet,
    pub drag: Option<(f32, f32)>,

    pub restore: Mode,
    flash_end: f64,

    pub reduced: bool,
    pub dirty: bool,
}
impl App {
    pub fn new() -> Self {
        Self {
            motion: Motion::new(Music),
            tabs_enabled: true,
            hover_delay: 0.,
            dwell: None,
            reveal: Default::default(),
            notices: Default::default(),
            home: Dual,
            reel: None,
            speed: 1.,
            now: 0.,
            step: 0.,
            previous: 0.,
            collapse_on_leave: true,
            entered: false,
            outside_since: None,
            magnet: Magnet::default(),
            drag: None,

            restore: Dual,
            flash_end: 0.,

            reduced: false,
            dirty: true,

            data: Data {
                plain: false,
                privacy: [false; 2],
                toolbar: 0.,
                hover: None,
                highlights: Default::default(),
                status: Default::default(),
                order: [0, 1, 2, 3, 4, 5, 6, 7],
                tools: Default::default(),
                daily: Default::default(),
                no_timer: false,
                bands: [0.; 7],
                card: Default::default(),
                press: Press::default(),
                old_progress: 0.,
                angle: 0.,
                play_mix: 1.,
                play_speed: 0.,
                playing: true,
                track: 0,
                previous_track: 0,
                switch_start: -2.,
                controls: [true; 3],
                same_cover: false,
                pos: 8.,
                duration: 262.,
                timer: 0.,
                countdown: 0,
                expired: false,
                running: true,
                lap: None,
                volume: 0.4,
                mix: Default::default(),
                light: 0.9,
                time: 0.,
            },
        }
    }
    pub fn set(&mut self, m: Mode) {
        if self.motion.target != m {
            self.data.mix.open = false;
            self.data.mix.drag = None;
            self.data.daily.popup = 0;
            self.data.tools.glow = Default::default();
            if matches!(self.motion.target, Idle | AgentLive | Music | Clock | Dual) {
                self.reveal = Default::default();
                self.data.toolbar = 0.;
                self.data.hover = None;
            }
            self.entered = false;
            self.outside_since = None;
        }
        if self.reduced {
            self.motion = Motion::new(m)
        } else {
            self.motion.go(m, self.now)
        }

        self.dirty = true;
    }
    pub fn manual(&mut self) {
        if self.reel.take().is_some() {
            self.home = match self.motion.target {
                Panel | Music | Light | Volume => Music,
                Clock | Timer => Clock,
                _ => Dual,
            };
            if self.motion.target.hud() {
                self.restore = Panel;
                self.flash_end = self.now + 1.1;
            }
        }
    }
    // A late desktop frame cannot be recovered. Bound the displacement of
    // the next spring sample without slowing the stopwatch or media clock.
    pub fn wall(&self) -> f64 {
        self.previous
    }
    pub fn advance_live(&mut self, wall: f64) {
        let elapsed = wall - self.previous;
        if (0.033..0.16).contains(&elapsed) && !self.motion.frame(self.now).done {
            self.motion.defer((elapsed - 0.025) * self.speed);
        }
        self.advance(wall);
    }
    pub fn advance(&mut self, wall: f64) {
        let dt = wall - self.previous;
        self.step = dt.clamp(0., 0.04) as f32;
        self.previous = wall;
        self.now += dt * self.speed;
        let d = &mut self.data;
        d.time = if self.reduced { 0. } else { self.now as f32 };
        if d.tools.prefs.spin && !self.reduced {
            d.angle = (d.angle + self.step * 20. * d.play_mix.clamp(0., 1.)) % 360.;
        } else {
            d.angle = 0.;
        }
        let goal = if d.playing { 1. } else { 0. };
        (d.play_mix, d.play_speed) = spring(
            d.play_mix,
            d.play_speed,
            goal,
            24.,
            0.76,
            dt.clamp(0., 1.) as f32 * self.speed as f32,
        );
        if self.reduced || ((d.play_mix - goal).abs() < 0.001 && d.play_speed.abs() < 0.025) {
            d.play_mix = goal;
            d.play_speed = 0.;
        }
        if d.running {
            if d.countdown > 0 {
                d.timer = (d.timer - dt).max(0.);
            } else {
                d.timer += dt;
            }
        }
        if d.playing {
            d.pos += dt as f32;
            if d.track >= 4 {
                d.pos = d.pos.min(d.duration);
            } else if d.pos >= d.duration {
                d.change_track(true);
            }
        }
        if self.reduced {
            d.switch_start = -2.;
        }
        if let Some(start) = self.reel {
            let t = self.now - start;
            // Script only the demonstration values, never system media or display settings.
            if (2.4..2.7).contains(&t) && t - dt * self.speed < 2.4 {
                d.change_track(true);
            }
            if (3.65..4.98).contains(&t) {
                let v = 0.42 * (1. - smooth((t as f32 - 4.08) / 0.46));
                self.dirty |= d.volume != v;
                d.volume = v;
            }
            if (6.1..7.40).contains(&t) {
                let v = 1. - 0.56 * smooth((t as f32 - 6.47) / 0.31)
                    + 0.56 * smooth((t as f32 - 6.9) / 0.28);
                self.dirty |= d.light != v;
                d.light = v;
            }
            if (17.45..18.8).contains(&t) && d.lap.is_none() {
                d.lap = Some(d.timer);
            }
            if (18.22..18.8).contains(&t) && d.running {
                d.running = false;
                self.dirty = true;
            }
            if (19.0..20.0).contains(&t) {
                d.running = true;
                d.lap = None;
            }
            let next = REEL
                .iter()
                .rev()
                .find(|(at, _)| t >= *at)
                .map_or(Idle, |v| v.1);
            if next != self.motion.target {
                self.set(next);
            }
            if t > 20. {
                self.reel = None;
                self.data.volume = 0.4;
                self.data.running = true;
                self.data.lap = None;
                self.home = Dual;
            }
        } else if self.motion.target != Notice
            && self.motion.target.hud()
            && self.now >= self.flash_end
        {
            self.set(self.restore);
        }
    }
    pub fn clear_notices(&mut self) {
        self.notices.items.clear();
        self.dismiss_notice();
        self.data.card = Default::default();
        self.dirty = true;
    }
    pub fn dismiss_notice(&mut self) {
        self.notices.leaving = None;
        if self.motion.target == Notice {
            self.set(self.restore);
        }
    }
    pub fn notice_tick(&mut self, held: bool) {
        let now = self.wall();
        self.notices.prune(now);
        if held || self.reel.is_some() || (self.motion.target.hud() && self.motion.target != Notice)
        {
            return;
        }
        let visible = self.motion.target == Notice;
        if visible {
            if self.notices.items.is_empty() {
                self.notices.leaving = None;
                if now >= self.notices.until {
                    self.dismiss_notice();
                }
                return;
            }
            let repeat = self.notices.items[0].1.key() == self.data.card.key();
            let min = if repeat { 0.95 } else { 2.45 };
            if now - self.notices.changed < min {
                return;
            }
            if !self.reduced && now - *self.notices.leaving.get_or_insert(now) < 0.084 {
                return;
            }
        }
        if let Some((_, mut card)) = self.notices.items.pop_front() {
            if !visible {
                self.restore = self.motion.target;
            } else if card.source == self.data.card.source {
                card.count += self.data.card.count;
            }
            self.data.card = card;
            self.notices.replacing = visible;
            self.notices.changed = now;
            self.notices.until = now
                + if self.data.card.app_id == "local.clip" {
                    1.45
                } else {
                    self.data.tools.prefs.timeout(&self.data.card.source)
                };
            self.notices.leaving = None;
            self.set(Notice);
        }
    }
    pub fn interactive(&mut self, x: f32, y: f32, down: bool) -> Frame {
        self.motion
            .resize_more(self.data.tools.height(), self.now, self.reduced);
        let mut f = self.motion.frame(self.now);
        if self.tabs_enabled
            && !self.data.daily.inline
            && self.reel.is_none()
            && matches!(
                self.motion.target,
                Panel
                    | Status
                    | Timer
                    | Focus
                    | Memo
                    | Prompt
                    | Clipboard
                    | Shelf
                    | More
                    | Agents
                    | Find
                    | Everything
                    | Obsidian
                    | Monitor
                    | Interaction
                    | Preferences
                    | Agenda
            )
        {
            self.reveal.tick(
                &mut f,
                self.previous,
                (x, y),
                down,
                self.reduced,
                &mut self.data.toolbar,
            );
            let hover = crate::tabs::hit(x, y, &self.data);
            if hover != self.data.hover {
                self.dwell = None;
                self.data.hover = hover;
                self.dirty = true;
            }
        } else {
            self.dwell = None;
            self.reveal = Default::default();
            if self.reduced || self.data.toolbar < 0.004 {
                self.data.toolbar = 0.;
            } else {
                self.data.toolbar *= (-30. * self.step).exp();
                f.g.h += 20. * self.data.toolbar;
                f.done = false;
            }
            self.data.hover = None;
        }
        for (slot, (level, speed)) in self.data.highlights.iter_mut().enumerate() {
            let active = crate::tabs::ITEMS[self.data.order[slot]].2 == Some(self.motion.target)
                || slot == 7
                    && !self.data.order[..7]
                        .iter()
                        .any(|&id| crate::tabs::ITEMS[id].2 == Some(self.motion.target))
                    && matches!(
                        self.motion.target,
                        Preferences | Agenda | Interaction | Monitor | Find | Everything | Obsidian
                    );
            let goal = if active {
                1.
            } else if self.data.hover == Some(slot) {
                0.62
            } else {
                0.
            };
            if self.reduced
                || self.data.toolbar < 0.01
                || ((*level - goal).abs() < 0.003 && speed.abs() < 0.06)
            {
                (*level, *speed) = (goal, 0.);
            } else {
                (*level, *speed) = spring(*level, *speed, goal, 39., 0.82, self.step);
                f.done = false;
            }
        }
        let page = matches!(
            self.motion.target,
            Clipboard
                | Shelf
                | Find
                | Everything
                | Obsidian
                | Monitor
                | Interaction
                | Preferences
                | More
                | Agents
        );
        if page
            && (self.data.tools.animate(
                self.motion.target,
                x,
                y - TOP - 20. * self.data.toolbar,
                self.step,
                self.reduced,
            ) || !self.reduced && self.wall() - (self.data.tools.enter as f64) < 0.4)
        {
            f.done = false;
        }
        if down || self.data.toolbar < 0.98 || self.hover_delay == 0. {
            self.dwell = None;
        } else if let Some(slot) = self.data.hover
            && self.previous - *self.dwell.get_or_insert(self.previous) >= self.hover_delay
            && let Some(to) = crate::tabs::ITEMS[self.data.order[slot]].2
            && self.motion.target != to
        {
            self.set(to);
            self.entered = true;
        }
        // Use wall time for pointer intent even during quarter-speed playback.
        if self.collapse_on_leave
            && !self.data.tools.search.active()
            && !self.data.tools.library.active()
            && !self.data.daily.inline
            && !(self.motion.target == Prompt && self.data.daily.rolling)
            && self.reel.is_none()
            && matches!(
                self.motion.target,
                Panel
                    | Timer
                    | Status
                    | Focus
                    | Memo
                    | Prompt
                    | Agenda
                    | Clipboard
                    | Shelf
                    | More
                    | Agents
                    | Find
                    | Everything
                    | Obsidian
                    | Monitor
                    | Interaction
                    | Preferences
            )
        {
            if f.g.contains(x, y)
                || self.motion.target.geo().contains(x, y)
                || crate::tabs::top_edge(f.g, x, y)
            {
                self.entered = true;
                self.outside_since = None;
            } else if down {
                self.outside_since = None;
            } else if self.entered
                && self.previous - *self.outside_since.get_or_insert(self.previous) >= 0.22
            {
                self.set(self.home);
                f = self.motion.frame(self.now);
                f.g.h += 20. * self.data.toolbar;
            }
        } else {
            self.outside_since = None;
        }
        if f.content == Notice
            && self.motion.target == Notice
            && !self.reduced
            && (self.notices.replacing || self.notices.leaving.is_some())
        {
            let strength = if let Some(start) = self.notices.leaving {
                smooth(((self.wall() - start) / 0.084) as f32)
            } else {
                1. - smooth(((self.wall() - self.notices.changed) / 0.16) as f32)
            };
            if strength > 0. {
                f.blur = f.blur.max(strength * 5.2);
                f.alpha *= 1. - strength;
                f.done = false;
            }
        }
        let allow =
            self.reel.is_none() && matches!(self.motion.target, Idle | Music | Dual | Clock);
        let t = &mut self.data.tools;
        let compact = t.graph.compact();
        let goal = u8::from(
            allow && t.show_load && compact.is_some() && matches!(self.motion.target, Idle | Music),
        ) as f32;
        let active = goal > 0. || t.bubble != (0., 0.);
        if active {
            for (axis, target, rate) in [
                (&mut t.bubble, goal, 31.),
                (&mut t.cpu, compact.unwrap_or_default().0, 11.),
            ] {
                if self.reduced || ((axis.0 - target).abs() < 0.002 && axis.1.abs() < 0.03) {
                    *axis = (target, 0.);
                } else {
                    *axis = spring(axis.0, axis.1, target, rate, 0.89, self.step);
                    f.done = false;
                }
            }
            let k = t.bubble.0.clamp(0., 1.) * (1. - smooth((f.g.h - 27.) / 16.));
            if k > f.g.s {
                f.g.s = k;
                let (radius, gap) = f.g.side();
                f.g.dx += 0.5 * (radius * 2. + gap).max(0.);
            }
        }
        self.magnet.apply(
            &mut f,
            self.now,
            allow.then_some((x, y)),
            self.drag,
            self.reduced,
        );
        self.data.press.apply(
            &mut f,
            self.previous,
            down && self.drag.is_none(),
            self.reduced,
        );
        if (self.data.time - self.data.switch_start < 0.45 || self.data.play_speed != 0.)
            && matches!(f.content, Panel | Music | Dual)
            && !self.reduced
        {
            f.done = false;
        }
        f
    }
    pub fn grab(&mut self, side: bool, x: f32, y: f32) {
        self.magnet.grab(side, x, y);
        if side && !self.reduced {
            self.data.press.begin(Hit::Droplet, self.previous);
            self.dirty = true;
        } else {
            if self.data.toolbar < 0.5 || y > TOP + 26. {
                self.press(x, y - self.data.toolbar * 20.);
            }
        }
    }
    pub fn press(&mut self, x: f32, y: f32) {
        if !self.reduced {
            self.data
                .press
                .begin(Hit::at(self.motion.target, x, y), self.previous);
            self.dirty = true;
        }
    }
    pub fn hud(&mut self, m: Mode, change: f32) {
        self.manual();
        if !self.motion.target.hud() {
            self.restore = self.motion.target;
        }
        let val = if m == Volume {
            &mut self.data.volume
        } else {
            &mut self.data.light
        };
        *val = (*val + change).clamp(0., 1.);
        self.flash_end = self.now + 1.45;
        self.set(m);
    }
    pub fn click(&mut self, x: f32, y: f32) {
        self.manual();
        self.dirty = true;
        let m = self.motion.target;
        let g = m.geo();
        let l = g.left();
        let hit = Hit::at(m, x, y);
        if m == Notice {
            self.dismiss_notice();
            return;
        }
        if m.hud() {
            if hit != Hit::Level {
                self.set(self.restore);
                return;
            }
            let level = ((x - l - 40.) / (g.w - 59.)).clamp(0., 1.);
            if m == Volume {
                self.data.volume = level
            } else {
                self.data.light = level
            }
            self.flash_end = self.now + 1.25;
        } else if matches!(hit, Hit::Pause | Hit::Lap) {
            if hit == Hit::Pause {
                self.data.running = !self.data.running;
            } else if self.data.running {
                self.data.lap = Some(self.data.timer);
            } else {
                self.data.timer = 0.;
                self.data.lap = None;
                self.home = Idle;

                self.set(Idle);
            }
        } else if matches!(hit, Hit::Previous | Hit::Play | Hit::Next) {
            if hit == Hit::Play {
                self.data.playing = !self.data.playing
            } else {
                self.data.change_track(hit == Hit::Next);
                if self.reduced {
                    self.data.switch_start = -2.;
                }
            }
        } else if hit == Hit::Seek {
            self.data.pos = ((x - l - (TRACK_INSET * PANEL_SCALE))
                / (g.w - (TRACK_INSET * PANEL_SCALE) * 2.))
                .clamp(0., 0.999)
                * self.data.duration;
        } else if matches!(
            m,
            Panel
                | Timer
                | Status
                | Focus
                | Memo
                | Prompt
                | Agenda
                | Clipboard
                | Shelf
                | More
                | Agents
                | Find
                | Everything
                | Obsidian
                | Monitor
                | Interaction
                | Preferences
        ) {
            self.set(self.home);
        } else {
            self.home = m;

            self.set(if m == Clock || (m == Dual && x > g.right()) {
                Timer
            } else {
                Panel
            });
            self.entered = true;
        }
    }
    pub fn command(&mut self, id: i32) {
        if id == 0 {
            return;
        }
        self.manual();

        self.dirty = true;
        match id {
            1 | 2 => {
                self.speed = if id == 1 { 1. } else { 0.25 };
                self.reel = Some(self.now);
                self.data.running = true;
                self.data.playing = true;
                self.data.lap = None;

                self.set(Idle);
            }
            3 => {
                self.speed = if self.speed == 1. { 0.25 } else { 1. };
            }
            4..=9 => {
                let m = [Idle, Music, Dual, Clock, Panel, Timer][(id - 4) as usize];

                self.home = match m {
                    Panel => Music,
                    Timer => Dual,
                    _ => m,
                };
                self.set(m);
            }
            10 => self.hud(Volume, 0.),
            11 => self.hud(Light, 0.),
            12 => {
                self.home = if self.home == Dual { Music } else { Dual };
                self.set(self.home);
            }
            18 => {
                self.collapse_on_leave = !self.collapse_on_leave;
                self.outside_since = None;
            }
            13 => {
                self.reduced = !self.reduced;
                self.data.switch_start = -2.;
                self.set(self.motion.target);
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod interruption {
    use super::*;
    use crate::notices::Card;
    #[test]
    fn notice_waits_for_release_and_restores() {
        for source in [Idle, Music, Dual, Clock, Panel, Timer, Status] {
            let mut a = App::new();
            a.motion = Motion::new(source);
            a.notices.push(0., Card::sample(false));
            a.notice_tick(true);
            assert_eq!(a.motion.target, source);
            a.advance(0.4);
            a.notice_tick(false);
            assert_eq!(a.motion.target, Notice);
            a.advance(1.);
            a.notices.push(1., Card::sample(true));
            a.notice_tick(false);
            assert_eq!(a.data.card.count, 1);
            a.advance(1.5);
            a.notice_tick(false);
            a.advance(1.6);
            a.notice_tick(false);
            assert_eq!(a.data.card.count, 2);
            a.advance(5.8);
            a.notice_tick(false);
            assert_eq!(a.motion.target, source);
        }
    }
    #[test]
    fn empty_background_collapses_without_transport() {
        for (mode, x, y) in [
            (Panel, 5., 108.),
            (Panel, 12., 77.),
            (Panel, 85., 108.),
            (Panel, 120., 132.),
            (Timer, 2., 23.),
            (Timer, 42., 6.),
            (Status, 136., 50.),
        ] {
            let mut a = App::new();
            a.motion = Motion::new(mode);
            let pos = a.data.pos;
            let track = a.data.track;
            a.click(mode.geo().left() + x * mode.zoom(), TOP + y * mode.zoom());
            assert_eq!(a.motion.target, a.home);
            assert_eq!(a.data.pos, pos);
            assert_eq!(a.data.track, track);
            assert!(a.data.playing);
        }
    }
    #[test]
    fn dwell_requires_still_pointer_and_no_hold() {
        let mut a = App::new();
        a.motion = Motion::new(Panel);
        a.hover_delay = 0.25;
        for n in 0..90 {
            a.advance(n as f64 / 60.);
            a.interactive(if n == 0 { CX - 70. } else { CX - 81. }, 20., n > 20);
        }
        assert_eq!(a.motion.target, Panel);
        for n in 90..115 {
            a.advance(n as f64 / 60.);
            a.interactive(CX - 81., 20., false);
        }
        assert_eq!(a.motion.target, Timer);
        a.advance(2.);
        a.click(CX, 20.);
        assert_eq!(a.motion.target, a.home);
    }
    #[test]
    fn shifted_buttons() {
        let mut a = App::new();
        a.motion = Motion::new(Panel);
        a.data.toolbar = 1.;
        a.grab(false, CX, TOP + 20. + PANEL_SCALE * 110.);
        assert_eq!(a.data.press.hit, Hit::Play);
        a.grab(false, CX - 42., TOP + 20. + PANEL_SCALE * 77.);
        assert_eq!(a.data.press.hit, Hit::Seek);
    }
    #[test]
    fn optional_monitor_drop_preserves_camera_and_yields_to_timer() {
        let mut a = App::new();
        a.motion = Motion::new(Idle);
        a.data.tools.graph.demo();
        a.data.tools.show_load = true;
        for i in 0..100 {
            a.advance(i as f64 / 120.);
            let g = a.interactive(290., 120., false).g;
            // The liquid neck exerts up to 0.7 DIP of pull before separation.
            for x in [CX - CAMERA_HALF, CX + CAMERA_HALF] {
                for y in [TOP + 4., TOP + 23.] {
                    assert!(g.contains(x, y));
                }
            }
            assert!((g.left() + g.w * 0.5 - CX).abs() < 1.0);
            if i == 99 {
                assert!((g.left() + g.w * 0.5 - CX).abs() < 0.2);
                assert!(g.side().0 > 12. && g.on_drop(g.bubble(), g.cy()));
            }
        }
        a.set(Dual);
        for i in 100..200 {
            a.advance(i as f64 / 120.);
            a.interactive(290., 120., false);
        }
        assert_eq!(a.data.tools.bubble.0, 0.);
    }
    #[test]
    fn only_horizontal_swipe_opens_toolbar() {
        for hz in [60, 120, 144] {
            let mut a = App::new();
            a.set(Panel);
            for n in 0..hz * 4 {
                a.advance(n as f64 / hz as f64);
                let y = if n < hz * 2 {
                    20.
                } else {
                    20. + 6. * (n as f32 * 0.2).sin()
                };
                a.interactive(CX + (n % 2) as f32, y, false);
                assert_eq!(a.data.toolbar, 0.);
            }
            for n in 0..hz {
                a.advance(4. + n as f64 / hz as f64);
                a.interactive(CX + n as f32 * 0.25, 20., false);
            }
            assert!(a.data.toolbar > 0.99);
            for n in 0..hz {
                a.advance(5. + n as f64 / hz as f64);
                a.interactive(CX, 90., false);
            }
            assert_eq!(a.data.toolbar, 0.);
        }
    }
    #[test]
    fn reveal_and_interrupt() {
        let mut a = App::new();
        a.motion = Motion::new(Panel);
        for i in 0..60 {
            a.advance(i as f64 / 60.);
            a.interactive(if i < 10 { 56. } else { 44. }, 20., false);
            if i < 9 {
                assert_eq!(a.data.toolbar, 0.);
            }
        }
        assert_eq!(a.data.hover, Some(0));
        assert_eq!(crate::tabs::hit(CX, 20., &a.data), None);
        a.notices.push(1., Card::sample(false));
        a.notice_tick(false);
        for i in 60..90 {
            a.advance(i as f64 / 60.);
            a.interactive(56., 20., false);
        }
        assert_eq!(a.data.toolbar, 0.);
        a.dismiss_notice();
        assert_eq!(a.motion.target, Panel);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leave_reenter_drag_and_return_to_source() {
        for (source, expanded) in [(Music, Panel), (Dual, Timer), (Clock, Timer)] {
            let mut a = App::new();
            a.set(source);
            a.click(
                if source == Dual {
                    source.geo().bubble()
                } else {
                    CX
                },
                20.,
            );
            for (wall, x, drag) in [
                (0., CX, false),
                (0.05, -1., false),
                (0.23, CX, false),
                (0.33, -1., true),
                (1., -1., true),
                (1.1, -1., false),
                (1.3, -1., false),
            ] {
                a.advance(wall);
                a.interactive(x, 20., drag);
                assert_eq!(a.motion.target, expanded);
            }
            a.advance(1.34);
            a.interactive(-1., 20., false);
            assert_eq!(a.motion.target, source);
            assert!(a.data.running && a.data.playing);
        }
    }
    #[test]
    fn menu_open_waits_for_entry_and_leave_is_optional() {
        let mut a = App::new();
        a.command(8);
        for t in [0., 2.] {
            a.advance(t);
            a.interactive(-1., 20., false);
        }
        assert_eq!(a.motion.target, Panel);
        a.interactive(CX, 20., false);
        a.command(18);
        for t in [3., 4.] {
            a.advance(t);
            a.interactive(-1., 20., false);
        }
        assert_eq!(a.motion.target, Panel);
        a.click(CX, 20.);
        assert_eq!(a.motion.target, Music);
    }
    #[test]
    fn music_only_keeps_playing_on_quick_leave() {
        let mut a = App::new();
        assert_eq!(a.motion.target, Music);
        a.click(CX, 20.);
        assert_eq!(a.motion.target, Panel);
        a.interactive(-10., 20., false);
        a.advance(0.24);
        a.interactive(-10., 20., false);
        assert_eq!(a.motion.target, Music);
        assert!(a.data.pos > 8.);
    }
    #[test]
    fn press_release_and_reversal() {
        let mut a = App::new();
        a.press(CX, 20.);
        a.advance(0.05);
        let pressed = a.interactive(CX, 20., true);
        assert!(pressed.g.w < Music.geo().w + 2.);
        a.click(CX, 20.);
        a.advance(0.14);
        let opening = a.interactive(CX, 20., false);
        a.click(CX, 20.);
        let closing = a.interactive(CX, 20., false);
        assert_eq!(opening.g.w, closing.g.w);
        assert_eq!(opening.alpha, closing.alpha);
        a.advance(1.);
        assert_eq!(a.motion.target, Music);
        a.command(8);
        a.press(CX, TOP + 108. * PANEL_SCALE);
        a.advance(1.05);
        a.interactive(CX, TOP + 108. * PANEL_SCALE, true);
        assert!(a.data.press.scale(Hit::Play) < 0.88);
        assert_eq!(a.data.press.scale(Hit::Next), 1.);
        a.command(13);
        a.interactive(CX, TOP + 108. * PANEL_SCALE, false);
        assert_eq!(a.data.press.scale(Hit::Play), 1.);
    }
    #[test]
    fn stalled_frame_does_not_skip_the_spring_or_delay_the_clock() {
        let mut a = App::new();
        a.command(8);
        a.advance_live(0.085);
        let g = a.motion.frame(a.now).g;
        assert!(g.w < 140. && g.w > 99.);
        assert!((a.data.timer - 0.085).abs() < 1e-6);
        assert!((a.data.pos - 8.085).abs() < 1e-4);
    }
    #[test]
    fn repeated_alerts() {
        let mut a = App::new();
        a.command(8);
        a.hud(Volume, 0.1);
        a.advance(1.);
        a.hud(Light, 0.1);
        a.advance(1.6);
        assert_eq!(a.motion.target, Light);
        a.advance(2.6);
        assert_eq!(a.motion.target, Panel);
    }
    #[test]
    fn click_only() {
        let mut a = App::new();
        a.command(6);
        let x = Dual.geo().bubble();
        for i in 0..360 {
            a.advance(i as f64 / 120.);
            a.interactive(x, 20., false);
        }
        assert_eq!(a.motion.target, Dual);
        a.click(x, 20.);
        assert_eq!(a.motion.target, Timer);
        a.advance(4.);
        a.click(CX, 20.);
        assert_eq!(a.motion.target, Dual);
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn clock_and_controls() {
        let mut a = App::new();
        a.command(9);
        a.advance(1.);
        a.click(CX - 44. * Timer.zoom(), TOP + 23. * Timer.zoom());
        assert_eq!(a.data.lap, Some(1.));
        a.click(CX - 75. * Timer.zoom(), TOP + 23. * Timer.zoom());
        a.advance(2.);
        assert_eq!(a.data.timer, 1.);
        a.click(CX - 44. * Timer.zoom(), TOP + 23. * Timer.zoom());
        assert_eq!(a.motion.target, Idle);
        assert_eq!(a.data.timer, 0.);
        a.command(8);
        a.click(CX, TOP + 108. * PANEL_SCALE);
        assert!(!a.data.playing);
        a.click(CX + 63. * PANEL_SCALE, TOP + 108. * PANEL_SCALE);
        assert_eq!(a.data.track, 1);
        a.click(CX, TOP + 77. * PANEL_SCALE);
        assert!((a.data.pos - 131.).abs() < 8.);
    }
    #[test]
    fn toolbar_handover_is_continuous_and_reduced_snaps() {
        let mut a = App::new();
        a.motion = Motion::new(Panel);
        for i in 0..60 {
            a.advance(i as f64 / 60.);
            a.interactive(if i == 0 { CX - 96. } else { CX - 106. }, 20., false);
        }
        a.advance(1.);
        a.interactive(CX - 81., 20., false);
        let level = a.data.highlights[1].0;
        assert!(level > 0. && level < 0.62);
        a.reduced = true;
        a.advance(1.02);
        a.interactive(CX - 56., 20., false);
        assert_eq!(a.data.highlights[1], (0., 0.));
        assert_eq!(a.data.highlights[2], (0.62, 0.));
    }
    #[test]
    fn rapid_skips_use_dominant_cover() {
        let mut a = App::new();
        let d = &mut a.data;
        d.track = 0;
        d.change_track(true);
        d.time += 0.060;
        d.change_track(true);
        assert_eq!(d.previous_track, 0);
        d.time += 0.120;
        d.change_track(false);
        assert_eq!(d.previous_track, 2);
    }
    #[test]
    fn cold_start_and_reduced_motion() {
        let mut a = App::new();
        a.command(1);
        for i in 0..=2500 {
            a.advance(i as f64 / 120.);
        }
        assert!(a.reel.is_none());
        assert_eq!(a.motion.target, Dual);
        a.command(13);
        a.command(9);
        assert!(a.motion.frame(a.now).done);
        a.command(12);
        assert_eq!(a.motion.target, Music);
    }
    #[test]
    fn timing_independent_of_refresh_rate() {
        for fps in [60, 120, 144] {
            let mut a = App::new();
            a.command(5);
            a.advance(1.);
            a.command(8);
            let mut peak = 0.0_f32;
            let mut settled = false;
            for i in 1..fps {
                a.advance(1. + i as f64 / fps as f64);
                let f = a.motion.frame(a.now);
                peak = peak.max(f.g.w);
                if f.done {
                    settled = true;
                    assert!((1.23..1.86).contains(&a.now));
                    break;
                }
                assert!(f.shared_art);
            }
            assert!(settled && (242.0..246.0).contains(&(peak / PANEL_SCALE)));
        }
    }
}
