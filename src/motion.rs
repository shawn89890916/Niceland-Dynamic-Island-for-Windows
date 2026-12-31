pub use crate::liquid::{Bend, Magnet};
use Mode::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Idle,
    Music,
    Panel,
    Dual,
    Clock,
    Timer,
    Volume,
    Light,
    Notice,
    Status,
    Focus,
    Memo,
    Prompt,
    Agenda,
    Clipboard,
    Shelf,
    More,
    Agents,
    AgentLive,
    Preferences,
    Interaction,
    Find,
    Everything,
    Obsidian,
    Monitor,
}
pub const PANEL_SCALE: f32 = 1.20;
impl Mode {
    pub fn zoom(self) -> f32 {
        match self {
            Panel => PANEL_SCALE,
            Timer => 1.18,
            _ => 1.,
        }
    }
    pub fn geo(self) -> Geo {
        let mut g = self.layout();
        {
            let zoom = self.zoom();
            g.w *= zoom;
            g.h *= zoom;
            g.r *= zoom;
        }
        g
    }
    pub fn layout(self) -> Geo {
        let (w, h, r, s) = match self {
            Idle => (52., 27., 13.5, 0.),
            Music => (99., 27., 13.5, 0.),
            Dual => (82., 27., 13.5, 1.),
            Panel => (236., 135., 26., 0.),
            Clock => (106., 27., 13.5, 0.),
            Timer => (206., 46., 23., 0.),
            Focus => (278., 146., 26., 0.),
            Memo | Prompt | Agenda | Clipboard | Shelf | Preferences | Interaction => {
                (284., 152., 26., 0.)
            }
            More => (284., 191., 26., 0.),
            Agents => (284., 215., 26., 0.),
            AgentLive => (180., 27., 13.5, 0.),
            Everything | Obsidian => (284., 224., 26., 0.),
            Find => (284., 94., 26., 0.),
            Monitor => (284., 143., 26., 0.),
            Status => (266., 121., 26., 0.),
            Notice => (278., 82., 25., 0.),
            Volume | Light => (196., 50., 25., 0.),
        };
        Geo {
            w,
            h,
            r,
            s,
            ..Default::default()
        }
    }
    pub fn tool(self) -> bool {
        matches!(
            self,
            Focus
                | Memo
                | Prompt
                | Agenda
                | Clipboard
                | Shelf
                | More
                | Agents
                | Preferences
                | Interaction
                | Monitor
                | Find
                | Everything
                | Obsidian
        )
    }
    pub fn hud(self) -> bool {
        matches!(self, Volume | Light | Notice)
    }
}
pub const TRACK_INSET: f32 = 41.;
pub const CX: f32 = 150.;
pub const TOP: f32 = 6.;
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Geo {
    pub w: f32,
    pub h: f32,
    pub r: f32,
    pub s: f32,
    pub dx: f32,
    pub bend: Bend,
}
impl Geo {
    pub fn side(self) -> (f32, f32) {
        // The bud appears inside the right cap. The waist only pinches off near full radius.
        let rad = 13. * smooth(self.s / 0.86).sqrt();
        let gap = mix(-12., 9., self.s.powf(1.20));
        (rad + self.bend.radius, gap)
    }
    pub fn left(self) -> f32 {
        let (r, g) = self.side();
        CX + self.dx - (self.w + (2. * (r - self.bend.radius) + g).max(0.)) * 0.5
    }
    pub fn right(self) -> f32 {
        self.left() + self.w
    }
    pub fn cy(self) -> f32 {
        TOP + self.h / 2.
    }
    pub fn bubble(self) -> f32 {
        let (r, g) = self.side();
        self.right() + r - self.bend.radius + g + self.bend.x
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        let dx = (x - self.left() - self.w / 2.).abs() - self.w / 2. + self.r;
        let dy = (y - self.cy()).abs() - self.h * 0.5 + self.r;
        dx.max(0.).hypot(dy.max(0.)) <= self.r
            || self.on_drop(x, y)
            || self.bridge().is_some_and(|b| b.contains(x, y))
    }
}
// Exact solution of x'' + 2ζω x' + ω²(x−goal) = 0.
// State and velocity are sampled at the same instant, even on a reversal.
pub fn spring(x: f32, v: f32, goal: f32, omega: f32, zeta: f32, t: f32) -> (f32, f32) {
    if t <= 0. {
        return (x, v);
    }
    let b = omega * zeta;
    let d = omega * (1. - zeta * zeta).sqrt();
    let (sin, cos) = (d * t).sin_cos();
    let decay = (-b * t).exp();
    let delta = x - goal;
    (
        goal + decay * (delta * cos + (v + b * delta) * sin / d),
        decay * (v * cos - (b * v + omega * omega * delta) * sin / d),
    )
}
pub const CAMERA_HALF: f32 = 18.;
pub fn camera(x: f32, y: f32) -> bool {
    (x - CX).abs() <= CAMERA_HALF && (TOP + 4.0..=TOP + 23.).contains(&y)
}
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub g: Geo,
    pub content: Mode,
    pub alpha: f32,
    pub blur: f32,
    pub art_blur: f32,
    pub done: bool,
    pub shared_art: bool,
    pub cross: Option<(Mode, f32, f32)>,
}
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    more_h: f32,
    pub target: Mode,
    from: Frame,
    start: f64,
    old: Mode,
    velocity: Geo,
    pivot: f32,
}
fn axis(a: Geo, v: Geo, b: Geo, dt: f32, rate: f32, damp: f32, split_rate: f32) -> (Geo, Geo) {
    let (w, vw) = spring(a.w, v.w, b.w, rate, damp, dt);
    let (h, vh) = spring(
        a.h,
        v.h,
        b.h,
        rate * if b.h > 100. { 0.90 } else { 0.96 },
        if b.h > 100. {
            0.66
        } else {
            (damp + 0.04).min(0.94)
        },
        dt,
    );
    let (r, vr) = spring(a.r, v.r, b.r, rate * 1.1, 0.78, dt);
    let (s, vs) = spring(
        a.s,
        v.s,
        b.s,
        split_rate,
        if b.s > 0. { 0.69 } else { 0.83 },
        dt,
    );
    let s = s.clamp(0., 1.095);
    let w = w.clamp(50., 298.).max(50. + 31. * s);
    let h = h.clamp(26., 284.);
    let r = r.clamp(12., w.min(h) / 2.);
    (
        Geo {
            w,
            h,
            r,
            s,
            ..Default::default()
        },
        Geo {
            w: vw,
            h: vh,
            r: vr,
            s: vs,
            ..Default::default()
        },
    )
}
impl Motion {
    pub fn new(m: Mode) -> Self {
        Self {
            more_h: 191.,
            target: m,
            from: Frame {
                g: m.geo(),
                content: m,
                alpha: 1.,
                blur: 0.,
                art_blur: 0.,
                done: true,
                shared_art: false,
                cross: None,
            },
            start: -2.,
            old: m,
            velocity: Geo::default(),
            pivot: 0.,
        }
    }
    pub fn resize_more(&mut self, height: f32, now: f64, snap: bool) {
        if self.more_h == height {
            return;
        }
        if self.target == More {
            let current = self.frame(now);
            self.from = current;
            self.old = More;
            self.start = if snap { -2. } else { now };
            self.velocity = Geo::default();
            self.pivot = 0.;
        }
        self.more_h = height;
    }
    fn destination(&self) -> Geo {
        let mut g = self.target.geo();
        if self.target == More {
            g.h = self.more_h;
        }
        g
    }
    pub fn defer(&mut self, delay: f64) {
        self.start += delay;
    }
    pub fn go(&mut self, m: Mode, now: f64) {
        if self.target == m {
            return;
        }
        let f = self.frame(now);
        let v = if f.done {
            Geo::default()
        } else {
            self.state((now - self.start) as f32).1
        };
        let old = self.target;
        let pivot = match (old, m) {
            (a, b) if a.tool() || b.tool() => 0.,
            (Panel | Timer | Status, Panel | Timer | Status)
            | (Notice, _)
            | (_, Notice)
            | (Idle, _)
            | (_, Idle)
            | (Music, Panel | Dual)
            | (Panel, Music | Dual)
            | (Dual, Panel)
            | (Clock, Dual)
            | (Dual, Clock)
            | (Dual, Music)
            | (Clock, Timer)
            | (Timer, Clock)
            | (Volume, Light)
            | (Light, Volume) => 0.,
            (Dual, Timer) => 0.268,
            (Timer, Dual) => 0.262,
            (Dual, _) | (_, Dual) => 0.142,
            (Light, _) | (_, Light) => 0.14,
            _ => 0.166,
        };
        *self = Self {
            more_h: self.more_h,
            target: m,
            from: f,
            start: now,
            old,
            velocity: v,
            pivot,
        };
    }
    fn state(&self, dt: f32) -> (Geo, Geo) {
        let m = self.target;
        let mut a = self.from.g;
        let mut v = self.velocity;
        if self.pivot > 0. {
            let rate = match (self.old, m) {
                (Timer, _) => 22.6,
                (Dual, _) => 22.,
                (Panel, Volume) | (Volume, _) => 39.,
                _ => 30.,
            };
            // R09: the icon defocuses one source frame before the gap closes.
            let lead = if self.old == Dual && self.from.done {
                0.045
            } else {
                0.
            };
            (a, v) = axis(
                a,
                v,
                Idle.geo(),
                (dt.min(self.pivot) - lead).max(0.),
                rate,
                0.85,
                27.,
            );
            if dt <= self.pivot {
                return (a, v);
            }
        }
        let (rate, damp) = match (self.old, m) {
            (_, Notice) => (24.5, 0.75),
            (Notice, Panel) => (21., 0.73),
            (Notice, _) => (25., 0.81),
            (Dual, Timer) => (16.8, 0.73),
            (Clock, Timer) => (23.6, 0.69),
            (_, Volume) => (42., 0.78),
            (_, Light) => (30., 0.76),
            (Volume, Panel) | (Light, Panel) => (32., 0.73),
            (_, Panel) => (20.0, 0.67),
            (_, Dual) => (22., 0.74),
            (Panel, _) => (24., 0.82),
            _ => (24., 0.70),
        };
        axis(
            a,
            v,
            self.destination(),
            dt - self.pivot,
            rate,
            damp,
            if m == Dual {
                if self.old == Timer { 14.6 } else { 13.8 }
            } else if self.old == Dual && matches!(m, Music | Clock) {
                18.8
            } else {
                30.
            },
        )
    }
    pub fn frame(&self, now: f64) -> Frame {
        let dt = (now - self.start).max(0.) as f32;
        let m = self.target;
        let a = self.from;
        let (g, v) = self.state(dt);
        let t = dt - self.pivot;
        let end = self.destination();
        let done = t > 0.22
            && (end.w - g.w).abs() < 0.12
            && (end.h - g.h).abs() < 0.12
            && (end.s - g.s).abs() < 0.002
            && v.w.abs() + v.h.abs() < 3.
            && v.s.abs() < 0.08;
        if done || t > 0.86 {
            return Frame {
                g: end,
                alpha: 1.,
                blur: 0.,
                art_blur: 0.,
                done: true,
                content: m,
                shared_art: false,
                cross: None,
            };
        }
        if m == More && self.old == More {
            return Frame {
                g,
                done: false,
                alpha: 1.,
                blur: 0.,
                cross: None,
                ..a
            };
        }
        let direct = self.pivot == 0.;
        let shared =
            direct && matches!((a.content, m), (Music | Panel | Dual, Music | Panel | Dual));
        let out = if self.old == Timer && m == Dual {
            0.085
        } else if self.old == Notice {
            0.092
        } else if m == Notice {
            0.082
        } else if direct {
            if self.old == Panel { 0.117 } else { 0.043 }
        } else {
            (self.pivot * 0.72).min(0.118)
        };
        let entry = if m == Notice || self.old == Notice {
            out * 0.83
        } else if direct {
            out
        } else {
            self.pivot * 0.98
        };
        let focus = match (self.old, m) {
            (_, Notice) => 0.155,
            (Notice, _) => 0.152,
            (_, Volume) => 0.106,
            (Volume, Panel) | (Light, Panel) => 0.128,
            (_, Dual) => 0.108,
            (Dual, Timer) => 0.161,
            (_, Panel) => 0.167,
            (Clock, Timer) => 0.103,
            (_, Timer) => 0.165,
            _ => 0.14,
        };
        // Keep a readable layer under the dissolving page. Hand off to the
        // stronger layer so an interruption starts from the visible content.
        let page = |v: Mode| v.tool() || matches!(v, Panel | Timer | Status | AgentLive);
        let mut cross = None;
        let (content, alpha, blur) = if direct && page(a.content) && page(m) && a.content != m {
            let fade = smooth(dt / 0.156);
            let arrive = smooth((dt - 0.018) / 0.160);
            let left = mix(a.alpha, 1., smooth(dt / 0.08)) * (1. - fade);
            let right = arrive;
            let outgoing = (a.content, left, mix(a.blur, 5., fade));
            let incoming = (m, right, 5.2 * (1. - smooth(dt / 0.196)));
            let (front, back) = if right > left {
                (incoming, outgoing)
            } else {
                (outgoing, incoming)
            };
            let carry = a.cross.map(|(page, alpha, sigma)| {
                (
                    page,
                    alpha * (1. - smooth(dt / 0.064)),
                    mix(sigma, 5., smooth(dt / 0.064)),
                )
            });
            cross = carry
                .filter(|layer| layer.1 > back.1)
                .or(Some(back))
                .filter(|layer| layer.1 > 0.003);
            front
        } else if a.content == m && direct {
            cross = a
                .cross
                .map(|(page, alpha, sigma)| {
                    (
                        page,
                        alpha * (1. - smooth(dt / 0.09)),
                        mix(sigma, 5., smooth(dt / 0.09)),
                    )
                })
                .filter(|layer| layer.1 > 0.003);
            (
                m,
                mix(a.alpha, 1., smooth(dt / 0.12)),
                a.blur * (1. - smooth(dt / 0.14)),
            )
        } else if dt < entry {
            let p = smooth(dt / out);
            (a.content, a.alpha * (1. - p * p * p), mix(a.blur, 6.4, p))
        } else {
            let p = ((dt - entry) / focus).clamp(0., 1.);
            (m, smooth(p * 1.67), 6.4 * (1. - smooth(p)).powf(1.16))
        };
        Frame {
            g,
            content,
            alpha,
            blur,
            art_blur: if shared {
                2.65 * smooth(v.h.abs() / 820.)
            } else {
                0.
            },
            done: false,
            shared_art: shared,
            cross,
        }
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    #[default]
    Body,
    Droplet,
    Mute,
    Player,
    Previous,
    Play,
    Next,
    Pause,
    Lap,
    Seek,
    Level,
}
#[test]
fn player_hit_regions() {
    let k = Panel.zoom();
    assert_eq!(Hit::at(Panel, CX - 80. * k, TOP + 33. * k), Hit::Player);
    assert_eq!(Hit::at(Panel, CX, TOP + 18. * k), Hit::Body);
    assert_eq!(Hit::at(Panel, CX, TOP + 108. * k), Hit::Play);
    assert_eq!(
        Hit::at(Volume, Volume.layout().left() + 22., TOP + 26.),
        Hit::Mute
    );
}
impl Hit {
    pub fn at(mode: Mode, x: f32, y: f32) -> Self {
        let (x, y) = if matches!(mode, Panel | Timer) {
            (CX + (x - CX) / mode.zoom(), TOP + (y - TOP) / mode.zoom())
        } else {
            (x, y)
        };
        let local = x - mode.layout().left();
        match mode {
            Panel
                if (15. ..=190.).contains(&local)
                    && (TOP + 14. ..=TOP + 63.).contains(&y)
                    && ((x - CX).abs() > 26. || y > TOP + 28.) =>
            {
                Self::Player
            }
            Panel if (y - TOP - 108.).abs() <= 16. && (x - CX).abs() <= 17. => Self::Play,
            Panel
                if (15. ..=190.).contains(&local)
                    && (TOP + 14. ..=TOP + 63.).contains(&y)
                    && ((x - CX).abs() > 26. || y > TOP + 28.) =>
            {
                Self::Player
            }
            Panel if (y - TOP - 108.).abs() <= 14. && (x - CX + 62.).abs() <= 19. => Self::Previous,
            Panel
                if (15. ..=190.).contains(&local)
                    && (TOP + 14. ..=TOP + 63.).contains(&y)
                    && ((x - CX).abs() > 26. || y > TOP + 28.) =>
            {
                Self::Player
            }
            Panel if (y - TOP - 108.).abs() <= 14. && (x - CX - 62.).abs() <= 19. => Self::Next,
            Panel
                if (y - TOP - 77.).abs() <= 8.
                    && (TRACK_INSET..=mode.layout().w - TRACK_INSET).contains(&local) =>
            {
                Self::Seek
            }
            Timer if (local - 24.).hypot(y - TOP - 23.) <= 17. => Self::Pause,
            Timer if (local - 60.).hypot(y - TOP - 23.) <= 17. => Self::Lap,
            Volume if (local - 22.).hypot(y - TOP - 26.) <= 12. => Self::Mute,
            Volume | Light
                if (40. ..=mode.layout().w - 19.).contains(&local)
                    && (y - TOP - 26.).abs() <= 9. =>
            {
                Self::Level
            }
            _ => Self::Body,
        }
    }
}
#[derive(Default)]
pub struct Press {
    pub hit: Hit,
    amount: f32,
    speed: f32,
    last: f64,
    held: bool,
}
impl Press {
    pub fn begin(&mut self, hit: Hit, now: f64) {
        self.hit = hit;
        self.held = true;
        self.last = now;
        self.amount = 0.14;
        self.speed = 13.;
    }
    pub fn scale(&self, hit: Hit) -> f32 {
        if self.hit == hit {
            1. - 0.17 * self.amount
        } else {
            1.
        }
    }
    pub fn apply(&mut self, frame: &mut Frame, now: f64, down: bool, reduced: bool) {
        if reduced {
            *self = Self::default();
            return;
        }
        let dt = (now - self.last).clamp(0., 0.08) as f32;
        self.last = now;
        self.held &= down;
        let goal = if self.held { 1. } else { 0. };
        (self.amount, self.speed) = spring(
            self.amount,
            self.speed,
            goal,
            if self.held { 57. } else { 33. },
            if self.held { 0.86 } else { 0.55 },
            dt,
        );
        if (self.amount - goal).abs() < 0.002 && self.speed.abs() < 0.1 {
            self.amount = goal;
            self.speed = 0.;
        } else {
            frame.done = false;
        }
        if self.hit == Hit::Droplet {
            frame.g.bend.radius -= frame.g.side().0 * 0.08 * self.amount;
        }
        if self.hit == Hit::Body {
            let g = &mut frame.g;
            g.w = (g.w * (1. - 0.042 * self.amount)).max(49.);
            g.h = (g.h * (1. - 0.03 * self.amount)).clamp(26., 284.);
            g.r = g.r.min(g.h * 0.5);
        }
    }
}
pub const REEL: &[(f64, Mode)] = &[
    (0., Idle),
    (0.48, Music),
    (1.55, Panel),
    (3.65, Volume),
    (4.98, Panel),
    (6.1, Light),
    (7.40, Panel),
    (8.62, Music),
    (9.37, Idle),
    (9.94, Clock),
    (11.10, Dual),
    (12.90, Timer),
    (14.44, Dual),
    (16.10, Clock),
    (17.1, Timer),
    (18.8, Idle),
    (19.5, Dual),
];
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_field() {
        let mut magnet = Magnet::default();
        let mut f = Motion::new(Music).frame(0.);
        for i in 0..90 {
            f = Motion::new(Music).frame(0.);
            magnet.apply(&mut f, i as f64 / 120., Some((CX + 60., 20.)), None, false);
        }
        assert!(f.g.dx > 2. && f.g.dx < 4. && f.g.w > 103.);
        for i in 90..180 {
            f = Motion::new(Music).frame(0.);
            magnet.apply(&mut f, i as f64 / 120., None, None, false);
        }
        assert!(f.g.dx.abs() < 0.01);
        assert!(camera(CX, 20.) && !camera(CX + 22., 20.) && !camera(CX, 40.));
    }
    #[test]
    fn reference() {
        let mut a = Motion::new(Panel);
        a.go(Volume, 0.);
        assert!((a.frame(0.133).g.w - 52.).abs() < 2.1);
        assert!(a.frame(0.267).alpha > 0.95);
        let mut opening = Motion::new(Music);
        opening.go(Panel, 0.);
        assert!(opening.frame(0.045).blur > 5. && opening.frame(0.265).blur < 0.01);
        let mut b = Motion::new(Clock);
        b.go(Timer, 0.);
        assert!(b.frame(0.20).g.w > Timer.geo().w + 3.);
        for i in 0..220 {
            assert!(b.frame(i as f64 / 1000.).g.w >= 106.);
        }
    }
    #[test]
    fn one_pinch() {
        for (start, end) in [
            (Idle, Dual),
            (Dual, Timer),
            (Timer, Dual),
            (Dual, Idle),
            (Dual, Music),
            (Music, Dual),
            (Clock, Dual),
            (Dual, Clock),
        ] {
            let mut a = Motion::new(start);
            a.go(end, 0.);
            let mut prev = false;
            let mut edges = 0;
            for i in 0..500 {
                let g = a.frame(i as f64 / 1000.).g;
                if g.joined() != prev {
                    edges += 1;
                    prev = !prev;
                }
                assert!((g.left() + g.right().max(g.bubble() + g.side().0) - 2. * CX).abs() < 0.01);
            }
            assert_eq!(edges, 2);
        }
    }
    #[test]
    fn reference_frame_landmarks() {
        let at = |from, to, n: u32| {
            let mut action = Motion::new(from);
            action.go(to, 0.);
            action.frame(n as f64 / 30.)
        };
        assert!(at(Idle, Dual, 4).g.joined());
        assert!(!at(Idle, Dual, 5).g.joined());
        assert!(at(Dual, Timer, 3).g.joined());
        assert!(at(Dual, Timer, 8).g.w < 54.);
        assert!(at(Dual, Timer, 16).g.w > 206.);
        assert!(at(Timer, Dual, 7).g.w < 55.);
        assert!(at(Timer, Dual, 11).g.joined());
        assert!(!at(Timer, Dual, 13).g.joined());
        assert!(at(Clock, Timer, 4).blur < 0.5);
        assert!(at(Panel, Volume, 5).g.w < 55.);
        assert!(at(Panel, Volume, 8).g.w >= 195.);
    }
    #[test]
    fn launcher_resizes_without_jumping() {
        let mut m = Motion::new(More);
        m.resize_more(242., 1., false);
        assert_eq!(m.frame(1.).g.h, 191.);
        let half = m.frame(1.08);
        assert!(half.g.h > 191. && half.g.h < 250.);
        m.resize_more(191., 1.08, false);
        assert!((m.frame(1.08).g.h - half.g.h).abs() < 0.01);
        assert_eq!(m.frame(2.).g.h, 191.);
    }
    #[test]
    fn gap_is_clear() {
        let g = Dual.geo();
        assert!(!g.contains(g.right() + 4., g.cy()));
        assert!(g.contains(g.bubble(), g.cy()));
    }
    #[test]
    fn pages_keep_content_during_reversals() {
        let mut motion = Motion::new(Panel);
        for (i, page) in [
            More,
            Agents,
            AgentLive,
            Monitor,
            Find,
            Everything,
            Obsidian,
            Interaction,
            Preferences,
            Memo,
            Shelf,
            Panel,
        ]
        .into_iter()
        .enumerate()
        {
            let t = i as f64 * 0.083;
            let before = motion.frame(t);
            motion.go(page, t);
            assert_eq!(motion.frame(t).content, before.content);
            assert_eq!(motion.frame(t).cross, before.cross);
            for step in 0..=82 {
                let f = motion.frame(t + step as f64 / 1000.);
                let sum = f.alpha + f.cross.map_or(0., |v| v.1);
                assert!(sum > 0.32 && f.alpha.is_finite());
            }
        }
    }
    #[test]
    fn interruptions() {
        let mut a = Motion::new(Panel);
        for i in 0..1000 {
            let now = i as f64 * 0.047;
            let before = a.frame(now);
            a.go(REEL[i % REEL.len()].1, now);
            let after = a.frame(now);
            assert!(
                (before.g.w - after.g.w).abs() < 0.001
                    && (before.g.h - after.g.h).abs() < 0.001
                    && (before.alpha - after.alpha).abs() < 0.001
            );
            assert_eq!(before.content, after.content);
        }
    }
}
