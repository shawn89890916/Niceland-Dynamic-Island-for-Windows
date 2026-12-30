use super::*;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Dock {
    #[default]
    Auto,
    Edge,
    Below,
    Free(i32, i32),
}

pub fn settings() -> PathBuf {
    let dir = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| std::env::temp_dir().into_os_string()),
    )
    .join("IslandRust")
    .join("M2");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn snap(x: i32, b: RECT, scale: f32) -> i32 {
    let center = b.left + (b.right - b.left) / 2;
    if (x - center).abs() <= (10. * scale).round() as i32 {
        center
    } else {
        x
    }
}
fn origin(d: Dock, r: RECT, work: RECT, bar: Option<RECT>, s: f32) -> (i32, i32) {
    let x = (r.left + r.right) / 2;
    let top = bar.filter(|b| {
        b.left <= x
            && b.right >= x
            && b.top <= r.top + 2
            && b.bottom > r.top + 8
            && b.bottom - r.top < (r.bottom - r.top) / 3
            && b.right - b.left > (r.right - r.left) / 2
    });
    let (cx, cy) = match d {
        Dock::Auto => top
            .map(|b| ((b.left + b.right) / 2, (r.top + b.bottom) / 2))
            .unwrap_or((x, r.top + (19.5 * s).round() as i32)),
        Dock::Below => (x, work.top + (83.5 * s).round() as i32),
        Dock::Edge => (x, r.top + (19.5 * s).round() as i32),
        Dock::Free(a, b) => (a, b),
    };
    let q = |dip: f32| (dip * s).round() as i32;
    (cx - q(CX), cy - q(TOP + 13.5))
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub id: String,
    pub bounds: RECT,
    pub work: RECT,
    pub primary: bool,
}
pub fn displays() -> Vec<Screen> {
    unsafe extern "system" fn visit(
        h: HMONITOR,
        _: HDC,
        _: *mut RECT,
        p: LPARAM,
    ) -> windows::core::BOOL {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(h, &mut info.monitorInfo).as_bool() {
                let end = info
                    .szDevice
                    .iter()
                    .position(|x| *x == 0)
                    .unwrap_or(info.szDevice.len());
                let m = info.monitorInfo;
                (*(p.0 as *mut Vec<Screen>)).push(Screen {
                    id: String::from_utf16_lossy(&info.szDevice[..end]),
                    bounds: m.rcMonitor,
                    work: m.rcWork,
                    primary: m.dwFlags & 1 != 0,
                });
            }
            true.into()
        }
    }
    let mut list: Vec<Screen> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(visit),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    list.sort_by_key(|s| (!s.primary, s.bounds.left, s.bounds.top));
    list
}
fn selected(screens: &[Screen], id: &str) -> usize {
    screens.iter().position(|s| s.id == id).unwrap_or(0)
}
pub struct Placement {
    preferred: String,
    pub screens: Vec<Screen>,
    pub index: usize,
    pub dock: Dock,
    pub moving: bool,
    pub grip: Option<(POINT, RECT)>,
    next: f64,
    check_layout: f64,
    last: Option<(i32, i32)>,
}
impl Placement {
    pub fn new(test: bool) -> Self {
        let mut dock = Dock::Auto;
        if !test && let Ok(value) = std::fs::read_to_string(settings().join("position")) {
            let v = value.split_whitespace().collect::<Vec<_>>();
            dock = match v.as_slice() {
                ["edge"] => Dock::Edge,
                ["below"] => Dock::Below,
                [x, y] => match (x.parse(), y.parse()) {
                    (Ok(x), Ok(y))
                        if unsafe {
                            !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_invalid()
                        } =>
                    {
                        Dock::Free(x, y)
                    }
                    _ => Dock::Auto,
                },
                _ => Dock::Auto,
            };
        }
        Self {
            preferred: if test {
                String::new()
            } else {
                std::fs::read_to_string(settings().join("display")).unwrap_or_default()
            },
            screens: vec![],
            index: 0,
            dock,
            moving: false,
            grip: None,
            next: 0.,
            check_layout: 0.,
            last: None,
        }
    }
    pub fn save(&self) {
        let text = match self.dock {
            Dock::Free(x, y) => format!("{x} {y}"),
            Dock::Auto => "auto".into(),
            Dock::Below => "below".into(),
            Dock::Edge => "edge".into(),
        };
        let _ = std::fs::write(settings().join("position"), text);
    }
    pub fn reset(&mut self, dock: Dock) {
        self.dock = dock;
        self.grip = None;
        self.last = None;
        self.next = 0.;
        self.check_layout = 0.;
        self.moving = false;
        self.save();
    }
    pub fn choose(&mut self, index: usize) -> std::io::Result<()> {
        if let Some(screen) = self.screens.get(index) {
            std::fs::write(settings().join("display"), &screen.id)?;
            self.preferred = screen.id.clone();
            self.index = index;
            self.reset(if matches!(self.dock, Dock::Free(..)) {
                Dock::Auto
            } else {
                self.dock
            });
        }
        Ok(())
    }
    pub fn start(&mut self, p: POINT, rc: RECT) {
        self.grip = Some((p, rc));
    }
    pub fn drag(&mut self, hwnd: HWND, p: POINT, s: f32) -> Result<()> {
        if let Some((from, r)) = self.grip {
            let x = r.left + p.x - from.x;
            let y = r.top + p.y - from.y;
            let mut cx = x + (CX * s).round() as i32;
            let mut cy = y + ((TOP + 13.5) * s).round() as i32;
            unsafe {
                let mut m = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(
                    MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTONEAREST),
                    &mut m,
                )
                .as_bool()
                {
                    let b = m.rcMonitor;
                    let mx = ((149. * s) as i32).min((b.right - b.left) / 2);
                    cx = snap(cx.clamp(b.left + mx, b.right - mx), b, s);
                    cy = cy.clamp(
                        b.top + (13.5 * s) as i32,
                        (b.bottom - (169. * s) as i32).max(b.top + (13.5 * s) as i32),
                    );
                }
                let pos = (
                    cx - (CX * s).round() as i32,
                    cy - ((TOP + 13.5) * s).round() as i32,
                );
                if self.last != Some(pos) {
                    SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        pos.0,
                        pos.1,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOOWNERZORDER,
                    )?;
                    self.last = Some(pos);
                    self.dock = Dock::Free(cx, cy);
                }
            }
        }
        Ok(())
    }
    pub fn finish(&mut self) {
        if self.grip.take().is_some() {
            if let Dock::Free(x, y) = self.dock
                && let Some(s) = self.screens.iter().find(|s| {
                    x >= s.bounds.left
                        && x < s.bounds.right
                        && y >= s.bounds.top
                        && y < s.bounds.bottom
                })
            {
                self.preferred = s.id.clone();
                let _ = std::fs::write(settings().join("display"), &s.id);
            }
            self.save();
        }
    }
    pub fn refresh(&mut self, hwnd: HWND, s: f32, now: f64, force: bool) -> Result<()> {
        if self.grip.is_some() || (!force && now < self.next) {
            return Ok(());
        }
        self.next = now + 0.15;
        unsafe {
            if force || now >= self.check_layout {
                let bar = FindWindowW(w!("Shell_TrayWnd"), None).ok();
                let mut br = RECT::default();
                let bar_rect = bar
                    .filter(|w| GetWindowRect(*w, &mut br).is_ok())
                    .map(|_| br);
                self.check_layout = now + 0.65;
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).ok()?;
                if let Dock::Free(x, y) = self.dock
                    && MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_invalid()
                {
                    self.dock = Dock::Auto;
                }
                self.screens = displays();
                self.index = selected(&self.screens, &self.preferred);
                if let Some(screen) = self.screens.get(self.index) {
                    mi.rcMonitor = screen.bounds;
                    mi.rcWork = screen.work;
                }
                let mut secondary = None;
                if self.index != 0 {
                    let mut prev = None;
                    while let Ok(bar) =
                        FindWindowExW(None, prev, w!("Shell_SecondaryTrayWnd"), None)
                    {
                        let mut rc = RECT::default();
                        if GetWindowRect(bar, &mut rc).is_ok()
                            && rc.left >= mi.rcMonitor.left
                            && rc.right <= mi.rcMonitor.right
                            && rc.top == mi.rcMonitor.top
                        {
                            secondary = Some(rc);
                            break;
                        }
                        prev = Some(bar);
                    }
                }
                let pos = origin(
                    self.dock,
                    mi.rcMonitor,
                    mi.rcWork,
                    secondary.or(bar_rect),
                    s,
                );
                let mut actual = RECT::default();
                GetWindowRect(hwnd, &mut actual)?;
                if force || (actual.left, actual.top) != pos {
                    SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        pos.0,
                        pos.1,
                        (W * s).round() as i32,
                        (H * s).round() as i32,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    )?;
                }
                self.last = Some(pos);
            }
            // Reassert only when a visible overlapping topmost window has
            // actually moved above the island. Never activate or move that window.
            let mut z = hwnd;
            let mut rc = RECT::default();
            GetWindowRect(hwnd, &mut rc)?;
            for _ in 0..64 {
                let Ok(prev) = GetWindow(z, GW_HWNDPREV) else {
                    break;
                };
                if prev == hwnd {
                    break;
                }
                z = prev;
                if !IsWindowVisible(z).as_bool() || GetWindow(z, GW_OWNER).ok() == Some(hwnd) {
                    continue;
                }
                let mut other = RECT::default();
                if GetWindowRect(z, &mut other).is_err()
                    || other.left >= rc.right
                    || other.right <= rc.left
                    || other.top >= rc.bottom
                    || other.bottom <= rc.top
                {
                    continue;
                }
                let mut class = [0u16; 96];
                let n = GetClassNameW(z, &mut class);
                if n > 0 && String::from_utf16_lossy(&class[..n as usize]) == "#32768" {
                    continue;
                }
                SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                )?;
                break;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unplug_and_reconnect() {
        let screen = |id: &str| Screen {
            id: id.into(),
            bounds: RECT::default(),
            work: RECT::default(),
            primary: id == "one",
        };
        let list = [screen("one"), screen("two")];
        assert_eq!(selected(&list, "two"), 1);
        assert_eq!(selected(&list[..1], "two"), 0);
        assert_eq!(selected(&list, "two"), 1);
    }
    #[test]
    fn centered_on_left_display_and_snaps() {
        let r = RECT {
            left: -2560,
            right: 0,
            top: 0,
            bottom: 1600,
        };
        assert_eq!(snap(-1265, r, 2.), -1280);
        assert_eq!(snap(-1190, r, 2.), -1190);
        for s in [1., 1.25, 1.5, 1.75, 2.] {
            let (x, _) = origin(Dock::Auto, r, r, None, s);
            for m in [
                Mode::Idle,
                Mode::Dual,
                Mode::Panel,
                Mode::Timer,
                Mode::Music,
            ] {
                let g = m.geo();
                let right = if m == Mode::Dual {
                    g.bubble() + g.side().0
                } else {
                    g.right()
                };
                assert!((x as f32 + (g.left() + right) * 0.5 * s + 1280.).abs() <= 0.51);
            }
        }
    }
    #[test]
    fn top_taskbar_centers_visible_capsule_not_canvas() {
        let r = RECT {
            left: 0,
            top: 0,
            right: 2880,
            bottom: 1920,
        };
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let bar = RECT {
                bottom: (32. * scale) as i32,
                ..r
            };
            let (x, y) = origin(Dock::Auto, r, r, Some(bar), scale);
            assert_eq!(x + (CX * scale).round() as i32, 1440);
            assert_eq!(y + (19.5 * scale).round() as i32, bar.bottom / 2);
        }
        assert_eq!(
            origin(Dock::Auto, r, r, Some(RECT { top: 1856, ..r }), 2.),
            (1140, 0)
        );
        assert_eq!(origin(Dock::Free(1200, 80), r, r, None, 2.), (900, 41));
    }
}
