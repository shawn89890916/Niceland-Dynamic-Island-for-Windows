//! Pointer forces live in screen DIPs. Neither a hover nor a drag moves the HWND.
use crate::motion::{Frame, Geo, smooth, spring};

#[derive(Default, Clone, Copy, Debug)]
pub struct Bend {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

// Preserve unit slope through the free part of the travel, then ease into
// the available clearance without flattening an entire direction change.
fn soft_floor(value: f32, room: f32) -> f32 {
    let free = 0.42 * room;
    if value >= -free {
        return value;
    }
    let span = room - free;
    let distance = -value - free;
    -free - span * distance / distance.hypot(span)
}
#[derive(Default)]
struct Axis {
    x: f32,
    v: f32,
}
impl Axis {
    fn tick(&mut self, goal: f32, k: f32, drag: f32, dt: f32) {
        (self.x, self.v) = spring(self.x, self.v, goal, k, drag, dt);
        if self.v.abs() < 0.015 && (self.x - goal).abs() < 0.001 {
            self.x = goal;
            self.v = 0.;
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Grip {
    x: f32,
    y: f32,
    side: bool,
    start_x: f32,
    start_y: f32,
}
#[derive(Default)]
pub struct Magnet {
    x: Axis,
    hover: Axis,
    bud_x: Axis,
    bud_y: Axis,
    bud_size: Axis,
    pull: Axis,
    stretch_y: Axis,
    grip: Grip,
    held_shape: Option<[f32; 4]>,
    last: f64,
}
impl Magnet {
    pub fn grab(&mut self, side: bool, x: f32, y: f32) {
        self.grip = Grip {
            x,
            y,
            side,
            start_x: self.bud_x.x,
            start_y: self.bud_y.x,
        };
    }
    pub fn apply(
        &mut self,
        f: &mut Frame,
        now: f64,
        pointer: Option<(f32, f32)>,
        drag: Option<(f32, f32)>,
        reduced: bool,
    ) {
        let dt = (now - self.last).clamp(0., 0.075) as f32;
        self.last = now;
        if reduced {
            *self = Self::default();
            return;
        }
        let g = &mut f.g;
        let center = g.left() + g.w / 2.;
        let bx = g.bubble();
        let (r, _) = g.side();
        let dual = smooth(r / 12.);
        let (mut tx, mut hover, mut sx, mut sy, mut near) = if let Some((px, py)) = pointer {
            let dx = px - center;
            let dy = py - g.cy();
            let dist = ((dx.abs() - g.w / 2.).max(0.)).hypot((dy.abs() - g.h / 2.).max(0.));
            let bx_delta = px - bx;
            let radial = bx_delta.hypot(dy);
            let main = (1. - smooth(dist / 62.)) * (1. - dual * smooth(dist / 16.));
            let bud = dual * (1. - smooth((radial - r) / 30.));
            (
                3.45 * main * (dx / 34.).tanh(),
                main,
                5.2 * bud * (bx_delta / 12.).tanh() * (1. - smooth((radial - 20.) / 12.)),
                3.3 * bud * (dy / 14.).tanh(),
                bud,
            )
        } else {
            (0., 0., 0., 0., 0.)
        };
        // Start the return spring from the last displayed shape, including direct input.
        if drag.is_none()
            && let Some(displayed) = self.held_shape.take()
        {
            for (axis, x) in [
                &mut self.pull,
                &mut self.stretch_y,
                &mut self.bud_x,
                &mut self.bud_y,
            ]
            .into_iter()
            .zip(displayed)
            {
                axis.x = x;
                axis.v = (axis.v * 0.48).clamp(-105., 105.);
            }
        }
        let mut pull = 0.;
        let mut stretch_y = 0.;
        if let Some((x, y)) = drag {
            let dx = x - self.grip.x;
            let dy = y - self.grip.y;
            if self.grip.side {
                // Independent limits keep a horizontal pull from shifting the vertical reversal.
                // Only the grabbed surface responds to the cursor during capture.
                tx = 0.;
                hover = 0.;
                near = 0.6;
                sx = (30. * self.grip.start_x + 15. * dx) / dx.hypot(30.);
                sy = (26. * self.grip.start_y + 11.5 * dy) / dy.hypot(26.);
            } else {
                // Keep the hover expansion while captured. Losing it outside the
                // original outline would cancel part of a downward pull.
                if pointer.is_some() {
                    hover = 1.;
                }
                sx = 0.;
                sy = 0.;
                near = 0.;
                // A smooth asymptote leaves travel even near the limit.
                pull = if g.h > 100. {
                    7. * dx / dx.hypot(42.)
                } else {
                    14.5 * dx / dx.hypot(39.)
                };
                // At the taskbar there are often only 10 DIPs above the grip.
                stretch_y = if dy < 0. {
                    if g.h > 100. {
                        38. * dy / dy.hypot(65.)
                    } else {
                        7.4 * dy / dy.hypot(9.)
                    }
                } else {
                    7.6 * dy / dy.hypot(32.)
                };
                tx = 0.;
            }
        }
        // Couple the surfaces, not the event timeline. Surface tension fades to
        // zero before the resting gap, so a released pair can separate again.
        let held = drag.is_some();
        let side = held && self.grip.side;
        let count = (dt * 240.).ceil().max(1.) as usize;
        for _ in 0..count {
            let h = dt / count as f32;
            let gap = (bx + self.bud_x.x
                - (g.right() - g.r
                    + self.x.x
                    + (3.2 - 2. * dual) * self.hover.x
                    + self.pull.x.max(0.)))
            .hypot(self.bud_y.x)
                - g.r
                - r
                - self.bud_size.x;
            let attraction = dual * smooth((6.2 - gap) / 5.);
            self.x.tick(tx + 0.7 * attraction, 30., 0.68, h);
            self.hover.tick(hover, 28., 0.68, h);
            self.bud_x.tick(
                sx - 1.45 * attraction,
                if side { 108. } else { 27. },
                if side { 0.90 } else { 0.78 },
                h,
            );
            self.bud_y.tick(
                sy,
                if side { 108. } else { 27. },
                if side { 0.90 } else { 0.78 },
                h,
            );
            self.bud_size
                .tick(near * 1.15 + 0.7 * attraction, 31., 0.64, h);
            self.pull.tick(
                pull,
                if held { 108. } else { 22. },
                if held { 0.89 } else { 0.84 },
                h,
            );
            self.stretch_y.tick(
                stretch_y,
                if held { 108. } else { 18.5 },
                if held { 0.89 } else { 0.91 },
                h,
            );
        }
        let compact = 1. - smooth((g.h - 27.) / 18.);
        let pull = if drag.is_some() {
            0.52 * pull + 0.48 * self.pull.x
        } else {
            self.pull.x
        };
        let vertical = if drag.is_some() {
            0.52 * stretch_y + 0.48 * self.stretch_y.x
        } else {
            self.stretch_y.x
        };
        let bx_drag = if side {
            0.52 * sx + 0.48 * self.bud_x.x
        } else {
            self.bud_x.x
        };
        let by_drag = if side {
            0.52 * sy + 0.48 * self.bud_y.x
        } else {
            self.bud_y.x
        };
        self.held_shape = drag.map(|_| [pull, vertical, bx_drag, by_drag]);
        let stretch = (6.4 - 4.0 * dual) * self.hover.x * compact;
        let panel = g.h > 100.;
        let transverse = if panel {
            0.11 * vertical.abs()
        } else {
            -vertical.min(0.) * 0.42
        };
        g.w = (g.w + stretch + pull.abs() + transverse).min(298. - pull.abs());
        g.dx += self.x.x * compact + pull * 0.5;
        g.h = (g.h
            + vertical.max(0.)
            + (if panel { 1. } else { 0.54 }) * vertical.min(0.)
            + 2.35 * self.hover.x * compact
            - 0.095 * pull.abs())
        .clamp(26., 284.);
        g.r = if g.h < 31. || (g.h < 40. && vertical > 0.) {
            g.h * 0.5
        } else {
            g.r.min(g.h * 0.5)
        };
        let ceiling = (g.cy() - r - self.bud_size.x - 1.).max(0.1);
        let bud_offset = soft_floor(bx_drag, 11.8);
        g.bend = Bend {
            x: dual * (bud_offset - (g.bubble() - bx)),
            y: soft_floor(by_drag * dual, ceiling),
            radius: self.bud_size.x * dual,
        };
        if [
            self.pull.v,
            self.stretch_y.v,
            self.bud_x.v,
            self.bud_y.v,
            self.hover.v,
            self.x.v,
            self.bud_size.v,
        ]
        .iter()
        .any(|v| v.abs() > 0.1)
        {
            f.done = false;
        }
    }
}
impl Geo {
    pub fn drop_y(self) -> f32 {
        self.cy() + self.bend.y
    }
    pub fn on_drop(self, x: f32, y: f32) -> bool {
        (x - self.bubble()).hypot(y - self.drop_y()) < self.side().0
    }
    pub fn bridge(self) -> Option<Bridge> {
        let r = self.side().0;
        if r < 0.25 || self.h > 40. {
            return None;
        }
        let a = self.r;
        let x = self.right() - a;
        let y = self.cy();
        let dx = self.bubble() - x;
        let dy = self.drop_y() - y;
        let d = dx.hypot(dy);
        let gap = d - r - a;
        if gap >= 7.5 || d < 0.1 || d + r <= a {
            return None;
        }
        let k = (2. * (a + r) * 3.95 + 3.95 * 3.95) * smooth(r / 10.) * smooth((7.5 - gap) / 4.);
        Some(Bridge {
            x,
            y,
            d,
            cos: dx / d,
            sin: dy / d,
            a,
            b: r,
            k,
        })
    }
    pub fn joined(self) -> bool {
        self.bridge().is_some_and(|b| b.connected())
    }
}
/// The two squared circular profiles are blended in a local coordinate
/// system whose X axis follows the line between the cap and the droplet.
#[derive(Clone, Copy)]
pub struct Bridge {
    pub x: f32,
    pub y: f32,
    pub d: f32,
    pub cos: f32,
    pub sin: f32,
    a: f32,
    b: f32,
    k: f32,
}
impl Bridge {
    pub fn height2(self, u: f32) -> f32 {
        let a = self.a * self.a - u * u;
        let b = self.b * self.b - (u - self.d).powi(2);
        a.max(b) + (self.k - (a - b).abs()).max(0.).powi(2) / (4. * self.k.max(0.001))
    }
    pub fn connected(self) -> bool {
        if self.d <= self.a + self.b {
            return true;
        }
        let u = (self.d * self.d + self.a * self.a - self.b * self.b) / (2. * self.d);
        self.height2(u) > 0.
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        let dx = x - self.x;
        let dy = y - self.y;
        let u = dx * self.cos + dy * self.sin;
        (0.0..=self.d).contains(&u) && (dy * self.cos - dx * self.sin).powi(2) <= self.height2(u)
    }
    pub fn point(self, u: f32, v: f32) -> (f32, f32) {
        (
            self.x + u * self.cos - v * self.sin,
            self.y + u * self.sin + v * self.cos,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{CX, Mode, Motion, TOP, camera};
    fn sample(hz: usize, x: f32) -> Geo {
        let mut magnet = Magnet::default();
        let mut g = Mode::Dual.geo();
        for i in 0..=hz {
            let mut f = Motion::new(Mode::Dual).frame(0.);
            magnet.apply(&mut f, i as f64 / hz as f64, Some((x, 19.)), None, false);
            g = f.g;
        }
        g
    }
    #[test]
    fn attraction_depends_on_distance_and_is_independent() {
        let base = Mode::Dual.geo();
        let left = sample(120, 98.);
        let right = sample(120, 209.);
        assert!(left.left() < base.left() - 2.);
        assert!((left.bubble() - base.bubble()).abs() < 0.1);
        assert!(right.bubble() > base.bubble() + 3.);
        assert!((right.left() - base.left()).abs() < 0.1);
        for hz in [60, 90, 120, 144, 240] {
            let contact = sample(hz, 178.);
            assert!(contact.joined() && contact.contains(178., 19.));
            assert_eq!(contact.s, 1.);
            assert!(!sample(hz, 260.).joined());
            assert!(!sample(hz, CX).joined());
            assert!(!sample(hz, base.bubble()).joined());
        }
    }
    #[test]
    fn grip_elasticity_and_release() {
        for side in [true, false] {
            let mut m = Magnet::default();
            let base = Mode::Dual.geo();
            m.grab(side, if side { base.bubble() } else { 114. }, 20.);
            for i in 0..=240 {
                let mut f = Motion::new(Mode::Dual).frame(0.);
                let tug = if side { (142., 45.) } else { (184., 90.) };
                m.apply(
                    &mut f,
                    i as f64 / 120.,
                    None,
                    (i < 90).then_some(tug),
                    false,
                );
                let g = f.g;
                if i == 85 {
                    assert!(g.joined());
                    if side {
                        assert!(g.drop_y() > g.cy() + 5.);
                    } else {
                        assert!(g.h > base.h + 4. && (base.left() - g.left()).abs() < 2.);
                    }
                }
                for x in [CX - 18., CX, CX + 18.] {
                    assert!(camera(x, TOP + 12.) && g.contains(x, TOP + 12.));
                }
                if i == 240 {
                    assert!(
                        !g.joined()
                            && (g.bubble() - base.bubble()).abs() < 0.01
                            && (g.h - base.h).abs() < 0.01
                    );
                }
            }
        }
    }
    #[test]
    fn captured_pull_keeps_growing_past_hover_boundary() {
        let mut field = Magnet::default();
        field.grab(false, 115., 20.);
        let mut last = 0.;
        for i in 0..180 {
            let mut f = Motion::new(Mode::Dual).frame(0.);
            let p = (115., 20. + (i - 60).max(0) as f32);
            field.apply(
                &mut f,
                i as f64 / 120.,
                Some(p),
                (i >= 60).then_some(p),
                false,
            );
            if i > 60 {
                assert!(f.g.h >= last - 0.001);
                assert_eq!(f.g.r, f.g.h / 2.);
            }
            last = f.g.h;
        }
    }
    #[test]
    fn downward_stretch_is_global_and_follows_reversals() {
        let mut field = Magnet::default();
        let base = Mode::Music.geo();
        field.grab(false, CX, 20.);
        for i in 0..120 {
            let mut f = Motion::new(Mode::Music).frame(0.);
            let phase = i / 30;
            let dest = [(CX, 90.), (CX + 75., 20.), (CX, -40.), (CX - 75., 20.)][phase];
            field.apply(&mut f, i as f64 / 120., None, Some(dest), false);
            if i % 30 == 29 {
                match phase {
                    0 => {
                        assert!(f.g.h > base.h + 6. && f.g.h < base.h + 8.);

                        assert_eq!(f.g.r, f.g.h / 2.);
                    }
                    1 => assert!(f.g.dx > 5.),
                    2 => assert!(f.g.h < base.h && f.g.w > base.w && f.g.r == f.g.h / 2.),
                    _ => assert!(f.g.dx < -5.),
                }
            }
        }
    }
    #[test]
    fn side_horizontal_motion_does_not_shift_vertical_grip() {
        let g = Mode::Dual.geo();
        let mut field = Magnet::default();
        field.grab(true, g.bubble(), g.cy());
        let mut y = 0.;
        for i in 0..160 {
            let mut f = Motion::new(Mode::Dual).frame(0.);
            let x = g.bubble()
                + if i < 60 {
                    0.
                } else {
                    60. * (i as f32 / 14.).sin()
                };
            let p = (x, g.cy() + 20.);
            field.apply(&mut f, i as f64 / 120., Some(p), Some(p), false);
            if i == 59 {
                y = f.g.drop_y();
            }
            if i >= 60 {
                assert!((y - f.g.drop_y()).abs() < 0.02);
            }
        }
    }
    #[test]
    fn secondary_limits_remain_responsive() {
        for room in [4.1, 11.8] {
            let mut prev = 0.;
            for i in 1..=160 {
                let y = soft_floor(-(i as f32) * 0.1, room);
                assert!(y > -room && y < prev && prev - y < 0.101);
                prev = y;
            }
        }
    }
    #[test]
    fn grabbed_drop_tracks_reversals_without_dragging_main_body() {
        let base = Mode::Dual.geo();
        for hz in [60, 90, 120, 144, 240] {
            let mut m = Magnet::default();
            m.grab(true, base.bubble(), base.cy());
            let mut last = 0.;
            for i in 0..hz {
                let t = i as f64 / hz as f64;
                let (sn, cs) = (t as f32 * std::f32::consts::TAU * 3.).sin_cos();
                let p = (base.bubble() + sn * 48., base.cy() + cs * 17.);
                let mut f = Motion::new(Mode::Dual).frame(0.);
                m.apply(&mut f, t, Some(p), Some(p), false);
                assert!((f.g.left() - base.left()).abs() < 1.);
                assert!((f.g.bubble() - base.bubble()).abs() < 17.);
                if i > 0 {
                    assert!((f.g.bubble() - last).abs() * (hz as f32) < 550.);
                }
                last = f.g.bubble();
            }
        }
    }
    #[test]
    fn panel_recovery_matches_recorded_height() {
        let mut m = Magnet::default();
        let base = Mode::Panel.geo();
        m.grab(false, CX, 65.);
        let mut max = 0.;
        let sample = [
            433., 432., 430., 428., 426., 424., 422., 420., 419., 418., 417., 416., 416., 415.,
            414.,
        ];
        for i in 0..=74 {
            let mut f = Motion::new(Mode::Panel).frame(0.);
            m.apply(
                &mut f,
                i as f64 / 60.,
                None,
                (i <= 60).then_some((CX, 300.)),
                false,
            );
            if i == 60 {
                max = f.g.h - base.h;
                assert!((0.044..0.049).contains(&(max / base.h)));
            }
            if i >= 60 {
                let predicted = 414. + 19. * (f.g.h - base.h) / max;
                assert!((predicted - sample[i - 60]).abs() < 1.1);
            }
        }
    }
    #[test]
    fn reduced_motion_disables_both_fields() {
        let mut m = Magnet::default();
        let mut f = Motion::new(Mode::Dual).frame(0.);
        m.apply(&mut f, 1., Some((178., 19.)), Some((1., 200.)), true);
        assert!(!f.g.joined() && f.g.dx == 0. && f.g.h == Mode::Dual.geo().h);
    }
}
