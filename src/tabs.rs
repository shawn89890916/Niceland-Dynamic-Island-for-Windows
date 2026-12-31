use crate::motion::*;
use std::{sync::mpsc, time::Duration};
use windows::{
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
    System::Power::{BatteryStatus, PowerManager},
    Win32::System::WinRT::*,
};
#[derive(Default, Copy, Clone, PartialEq)]
pub struct Reading {
    pub battery: Option<i32>,
    pub online: Option<bool>,
}
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
fn active(device: &str) -> bool {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    fn scan(key: RegKey, nested: bool) -> bool {
        key.enum_keys().flatten().any(|name| {
            let Ok(child) = key.open_subkey(&name) else {
                return false;
            };
            if !nested && name == "NonPackaged" {
                return scan(child, true);
            }
            child
                .get_value::<u64, _>("LastUsedTimeStart")
                .is_ok_and(|v| v != 0)
                && child
                    .get_value::<u64, _>("LastUsedTimeStop")
                    .is_ok_and(|v| v == 0)
        })
    }
    let path = format!(
        r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{device}"
    );
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(path)
        .is_ok_and(|key| scan(key, false))
}
type Monitor = (mpsc::Receiver<(Reading, [bool; 2])>, Arc<AtomicU8>);
pub fn monitor() -> Monitor {
    let mask = Arc::new(AtomicU8::new(0));
    let enabled = mask.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        loop {
            let mode = enabled.load(Ordering::Relaxed);
            if mode == 0 {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            let privacy = if mode & 1 != 0 {
                [active("webcam"), active("microphone")]
            } else {
                [false; 2]
            };
            let reading = if mode & 2 != 0 {
                let battery = PowerManager::BatteryStatus()
                    .ok()
                    .filter(|v| *v != BatteryStatus::NotPresent)
                    .and_then(|_| PowerManager::RemainingChargePercent().ok())
                    .filter(|v| (0..=100).contains(v));
                let online = NetworkInformation::GetInternetConnectionProfile()
                    .map(|p| {
                        p.GetNetworkConnectivityLevel()
                            .ok()
                            .map(|v| v == NetworkConnectivityLevel::InternetAccess)
                    })
                    .unwrap_or(Some(false));
                Reading { battery, online }
            } else {
                Reading::default()
            };
            if tx.send((reading, privacy)).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
    (rx, mask)
}
pub const ITEMS: [(&str, usize, Option<Mode>); 19] = [
    ("音乐", 0, Some(Mode::Panel)),
    ("秒表", 1, Some(Mode::Timer)),
    ("专注", 2, Some(Mode::Focus)),
    ("速记", 3, Some(Mode::Memo)),
    ("提词器", 4, Some(Mode::Prompt)),
    ("剪贴板", 9, Some(Mode::Clipboard)),
    ("暂存架", 10, Some(Mode::Shelf)),
    ("更多组件", 11, Some(Mode::More)),
    ("屏幕搜索", 14, Some(Mode::Find)),
    ("系统监控", 13, Some(Mode::Monitor)),
    ("课表", 5, Some(Mode::Agenda)),
    ("系统状态", 15, Some(Mode::Status)),
    (crate::distribution::NAMES[0], 16, None),
    (crate::distribution::NAMES[1], 17, None),
    (crate::distribution::NAMES[2], 18, None),
    (crate::distribution::NAMES[3], 19, None),
    ("AI 助手", 20, Some(Mode::Agents)),
    ("文件搜索", 14, Some(Mode::Everything)),
    ("知识库", 3, Some(Mode::Obsidian)),
];
pub const DEFAULT: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
pub fn available(id: usize, installed: [bool; 4]) -> bool {
    (16..19).contains(&id) || id < 12 || (id < 16 && installed[id - 12])
}
pub fn normalize(mut order: [usize; 8], installed: [bool; 4]) -> [usize; 8] {
    order[7] = 7;
    for slot in 0..7 {
        let id = order[slot];
        if id == 7 || !available(id, installed) || order[..slot].contains(&id) {
            order[slot] = (0..7).find(|v| !order.contains(v)).unwrap();
        }
    }
    order
}
pub fn restore(data: &[u8], installed: [bool; 4]) -> [usize; 8] {
    let mut order = DEFAULT;
    if matches!(data.len(), 5 | 8) {
        for (dst, &src) in order.iter_mut().zip(data) {
            *dst = src as usize;
        }
    }
    normalize(order, installed)
}
pub fn save(order: [usize; 8]) -> std::io::Result<()> {
    let path = crate::placement::settings().join("tabs-m3");
    let stage = path.with_extension("tmp");
    std::fs::write(&stage, order.map(|i| i as u8))?;
    std::fs::rename(stage, path)
}
pub fn replace(order: &mut [usize; 8], slot: usize, id: usize) {
    if slot >= 7 || id == 7 || id >= ITEMS.len() {
        return;
    }
    if let Some(other) = order.iter().position(|v| *v == id) {
        order.swap(slot, other)
    } else {
        order[slot] = id;
    }
}
pub fn activate(a: &mut crate::App, id: usize) {
    if let Some(mode) = ITEMS[id].2 {
        a.set(mode)
    } else {
        a.data.tools.launch = Some(id - 12);
    }
}
pub fn hidden(order: [usize; 8], no_timer: bool, id: usize) -> bool {
    if !no_timer || !order.contains(&1) {
        return false;
    }
    let second = if order.contains(&4) {
        4
    } else {
        *order[..7].iter().rev().find(|&&v| v != 1).unwrap_or(&4)
    };
    id == 1 || id == second
}
pub const POS: [f32; 8] = [-106., -81., -56., -31., 31., 56., 81., 106.];
#[derive(Default)]
pub struct Reveal {
    anchor: Option<(f32, f32)>,
    away: Option<f64>,
    open: bool,
    last: f64,
    speed: f32,
}
pub fn top_edge(g: Geo, x: f32, y: f32) -> bool {
    g.w > 221. && (0. ..TOP + 6.).contains(&y) && (x - CX).abs() <= g.w / 2. - 12.
}
impl Reveal {
    pub fn tick(
        &mut self,
        frame: &mut Frame,
        now: f64,
        point: (f32, f32),
        hold: bool,
        reduced: bool,
        amount: &mut f32,
    ) {
        let (x, y) = point;
        let dt = (now - self.last).clamp(0., 0.06) as f32;
        self.last = now;
        let near = top_edge(frame.g, x, y)
            || frame.g.contains(x, y) && y < TOP + if self.open { 35. } else { 21. };
        if hold {
            self.anchor = None;
        } else if near && frame.g.w > 221. {
            self.away = None;
            // Expansion under a stationary pointer is not a gesture. Accumulate
            // slow horizontal motion, discarding vertical approaches and jitter.
            let (ax, ay) = *self.anchor.get_or_insert(point);
            let dx = (x - ax).abs();
            let dy = (y - ay).abs();
            if dx >= 4. && dx > dy * 1.3 {
                self.open = true;
                self.anchor = Some(point);
            } else if dy >= 3. && dy >= dx {
                self.anchor = Some(point);
            }
        } else {
            self.anchor = None;
            if now - *self.away.get_or_insert(now) > 0.23 {
                self.open = false;
            }
        }
        let goal = if self.open { 1. } else { 0. };
        (*amount, self.speed) = spring(
            *amount,
            self.speed,
            goal,
            if self.open { 27. } else { 32. },
            if self.open { 0.79 } else { 0.91 },
            dt,
        );
        if reduced || ((*amount - goal).abs() < 0.002 && self.speed.abs() < 0.03) {
            *amount = goal;
            self.speed = 0.;
        } else {
            frame.done = false;
        }
        frame.g.h += 20. * amount.clamp(0., 1.);
    }
}
pub fn layout(order: [usize; 8], no_timer: bool) -> impl Iterator<Item = (usize, f32)> {
    let offsets: &[f32] = if no_timer && order.contains(&1) {
        &[-96., -65., -34., 34., 65., 96.]
    } else {
        &POS
    };
    order
        .into_iter()
        .enumerate()
        .filter(move |(_, id)| !hidden(order, no_timer, *id))
        .map(|(slot, _)| slot)
        .zip(offsets.iter().copied())
}
pub fn hit(x: f32, y: f32, d: &crate::render::Data) -> Option<usize> {
    if d.toolbar <= 0.7 || (y - TOP - 15.).abs() > 10. {
        return None;
    }
    layout(d.order, d.no_timer)
        .find(|(_, p)| (x - CX - p).abs() < 12.5)
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_toolbar_and_missing_plugins() {
        let mut slots = DEFAULT;
        replace(&mut slots, 0, 12);
        replace(&mut slots, 6, 9);
        replace(&mut slots, 1, 2);
        assert_eq!(slots, [12, 2, 1, 3, 4, 5, 9, 7]);
        assert_eq!(restore(&slots.map(|v| v as u8), [true; 4]), slots);
        assert_eq!(normalize(slots, [false; 4]), [0, 2, 1, 3, 4, 5, 9, 7]);
        assert_eq!(restore(&[255; 8], [false; 4]), DEFAULT);
        replace(&mut slots, 4, 8);
        let reduced: Vec<_> = layout(slots, true).collect();
        assert_eq!(reduced.len(), 6);
        assert_eq!(reduced.last().unwrap().0, 7);
        replace(&mut slots, 2, 10);
        assert_eq!(layout(slots, true).count(), 8);
    }
    #[test]
    fn all_installed_components_and_launch() {
        let mut a = crate::App::new();
        for mask in 0..16 {
            let t = &mut a.data.tools;
            t.installed = std::array::from_fn(|id| mask & (1 << id) != 0);
            let all: Vec<_> = t.more_items().collect();
            assert_eq!(t.height(), if all.len() <= 16 { 218. } else { 263. });
            for id in 0..19 {
                assert_eq!(
                    all.iter().filter(|&&n| n == id).count(),
                    usize::from(id != 7 && available(id, t.installed))
                );
            }
        }
        activate(&mut a, 14);
        assert_eq!(a.data.tools.launch.take(), Some(2));
        activate(&mut a, 9);
        assert_eq!(a.motion.target, Mode::Monitor);
    }
    #[test]
    fn disabled_timer_cannot_receive_a_drop_after_reordering() {
        let mut d = crate::app::App::new().data;
        d.toolbar = 1.;
        d.no_timer = true;
        for hidden in 0..7 {
            d.order = [0, 1, 2, 3, 4, 5, 6, 7];
            d.order.swap(1, hidden);
            let slots: Vec<_> = layout(d.order, true).collect();
            assert_eq!(slots.len(), 6);
            assert_eq!(slots.last().unwrap().0, 7);
            for (slot, x) in slots {
                assert_ne!(slot, hidden);
                assert_eq!(hit(CX + x, TOP + 15., &d), Some(slot));
                assert!(x.abs() > CAMERA_HALF + 13.);
            }
            for x in -130..=130 {
                assert_ne!(hit(CX + x as f32, TOP + 15., &d), Some(hidden));
            }
        }
    }
    #[test]
    fn visible_slots_avoid_camera_and_match_hit_areas() {
        let mut d = crate::app::App::new().data;
        d.toolbar = 1.;
        for (i, x) in POS.iter().enumerate() {
            assert!(x.abs() - 12.5 > CAMERA_HALF);
            assert_eq!(hit(CX + x, TOP + 15., &d), Some(i));
            d.toolbar = 0.1;
            assert_eq!(hit(CX + x, TOP + 15., &d), None);
            d.toolbar = 1.;
            assert!(Mode::Timer.geo().contains(CX + x, TOP + 15.));
        }
        for x in -18..=18 {
            assert_eq!(hit(CX + x as f32, TOP + 15., &d), None);
        }
    }
}
