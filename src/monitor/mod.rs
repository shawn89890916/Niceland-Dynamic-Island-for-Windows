// Adapted for Island Motion M3.4 from windows-dynamic-island (GPL-3.0, see LICENSE).
mod pdh;
use self::pdh::{Counter, Query};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
const TICK: Duration = Duration::from_secs(1);
const HISTORY: usize = 60;
/// How long a maxed-out CPU or memory lasts before the alert.
const SUSTAINED: Duration = Duration::from_secs(30);
const CPU_HIGH: f64 = 90.0;
const CPU_RESET: f64 = 70.0;
const MEMORY_HIGH: f64 = 90.0;
const MEMORY_RESET: f64 = 80.0;
/// At most one alert of each kind this often.
const COOLDOWN: Duration = Duration::from_secs(15 * 60);
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Adapters that only carry traffic the physical ones already count.
const VIRTUAL_ADAPTERS: &[&str] = &[
    "virtual",
    "vethernet",
    "loopback",
    "isatap",
    "teredo",
    "pseudo",
    "miniport",
    "tap-",
    "wireguard",
    "vpn",
    "bluetooth",
    "kernel debug",
];
/// Not an app you could close.
const NOT_APPS: &[&str] = &["_total", "idle", "memory compression"];

#[derive(Debug, Clone, Copy, Default)]
struct Sample {
    /// Percent.
    cpu: Option<f32>,
    gpu: Option<f32>,
    /// Bytes used, total.
    memory: Option<(u64, u64)>,
    /// Bytes per second.
    down: Option<f64>,
    up: Option<f64>,
}

struct Sampler {
    query: Query,
    cpu: Option<Counter>,
    gpu: Option<Counter>,
    down: Option<Counter>,
    up: Option<Counter>,
}

impl Sampler {
    fn open() -> Option<Self> {
        let query = Query::open()?;
        // "Utility" is what Task Manager shows; older systems only have "Time".
        let cpu = query
            .add(r"\Processor Information(_Total)\% Processor Utility")
            .or_else(|| query.add(r"\Processor(_Total)\% Processor Time"));
        let gpu = query.add(r"\GPU Engine(*)\Utilization Percentage");
        let down = query.add(r"\Network Interface(*)\Bytes Received/sec");
        let up = query.add(r"\Network Interface(*)\Bytes Sent/sec");
        query.collect();
        Some(Sampler {
            query,
            cpu,
            gpu,
            down,
            up,
        })
    }

    fn sample(&self) -> Sample {
        self.query.collect();
        Sample {
            cpu: self
                .cpu
                .as_ref()
                .and_then(Counter::value)
                .map(|v| round(v.clamp(0.0, 100.0))),
            gpu: self
                .gpu
                .as_ref()
                .and_then(|c| gpu_usage(&c.values()))
                .map(round),
            memory: memory(),
            down: self.down.as_ref().map(|c| network_total(&c.values())),
            up: self.up.as_ref().map(|c| network_total(&c.values())),
        }
    }
}

fn round(v: f64) -> f32 {
    ((v * 10.0).round() / 10.0) as f32
}

fn memory() -> Option<(u64, u64)> {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some((
        status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
        status.ullTotalPhys,
    ))
}

/// Like Task Manager: each engine (3D, copy, video…) sums its processes'
/// share, and the GPU is as busy as its busiest engine.
fn gpu_usage(instances: &[(String, f64)]) -> Option<f64> {
    if instances.is_empty() {
        return None;
    }
    let mut engines: HashMap<&str, f64> = HashMap::new();
    for (name, value) in instances {
        // `pid_1234_luid_0x…_0x…_phys_0_eng_3_engtype_3D` → the engine part.
        let engine = name
            .split_once("_luid_")
            .map_or(name.as_str(), |(_, rest)| rest);
        *engines.entry(engine).or_default() += value;
    }
    Some(engines.into_values().fold(0.0, f64::max).min(100.0))
}

fn network_total(instances: &[(String, f64)]) -> f64 {
    instances
        .iter()
        .filter(|(name, _)| {
            let name = name.to_lowercase();
            !VIRTUAL_ADAPTERS.iter().any(|v| name.contains(v))
        })
        .map(|(_, v)| v.max(0.0))
        .sum()
}

/// Instances grouped by app (`chrome`, `chrome#1`… are all Chrome): the
/// heaviest app, its total and its biggest instance (to find its exe).
fn heaviest(instances: &[(String, f64)]) -> Option<(String, f64, String)> {
    let mut apps: HashMap<String, (f64, &str, f64)> = HashMap::new();
    for (instance, value) in instances {
        let base = instance
            .split('#')
            .next()
            .unwrap_or(instance)
            .to_lowercase();
        if NOT_APPS.contains(&base.as_str()) {
            continue;
        }
        let app = apps.entry(base).or_insert((0.0, instance, f64::MIN));
        app.0 += value;
        if *value > app.2 {
            app.1 = instance;
            app.2 = *value;
        }
    }
    apps.into_iter()
        .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
        .map(|(name, (total, instance, _))| (name, total, instance.to_string()))
}

/// The app using the most CPU (percent of the whole machine) or memory (bytes).
fn top_app(memory: bool, cores: usize) -> Option<(String, f64)> {
    let query = Query::open()?;
    let counter = query.add(if memory {
        r"\Process(*)\Working Set - Private"
    } else {
        r"\Process(*)\% Processor Time"
    })?;
    // Rates need two samples.
    query.collect();
    std::thread::sleep(Duration::from_secs(1));
    query.collect();
    let (name, total, _) = heaviest(&counter.values())?;
    Some((
        name,
        if memory {
            total
        } else {
            total / cores.max(1) as f64
        },
    ))
}

/// Fires once a value has stayed high for `SUSTAINED`; again only after it
/// went back under the reset level and the cooldown passed.
#[derive(Default)]
struct Watch {
    high_since: Option<Instant>,
    fired: bool,
    last: Option<Instant>,
}

impl Watch {
    fn update(&mut self, value: f64, high: f64, reset: f64, now: Instant) -> bool {
        if value < reset {
            self.fired = false;
        }
        if value < high {
            self.high_since = None;
            return false;
        }
        let since = *self.high_since.get_or_insert(now);
        if self.fired
            || now.duration_since(since) < SUSTAINED
            || self.last.is_some_and(|t| now.duration_since(t) < COOLDOWN)
        {
            return false;
        }
        self.fired = true;
        self.last = Some(now);
        true
    }
}

use crate::{app::App, motion::Mode, notices::Card};
use std::sync::mpsc;
#[derive(Default)]
pub struct Graph {
    samples: VecDeque<Sample>,
    pub at: f32,
    cores: usize,
}
fn rate(v: Option<f64>) -> String {
    let Some(mut v) = v else { return "—".into() };
    for unit in ["B/s", "K/s", "M/s", "G/s"] {
        if v < 1000. {
            return if v >= 10. || unit == "B/s" {
                format!("{v:.0}{unit}")
            } else {
                format!("{v:.1}{unit}")
            };
        }
        v /= 1024.;
    }
    "—".into()
}
impl Sample {
    fn value(&self, i: usize) -> Option<f32> {
        match i {
            0 => self.cpu,
            1 => self.memory.map(|(u, t)| 100. * u as f32 / t.max(1) as f32),
            2 => self.gpu,
            _ => self.down.map(|v| v as f32),
        }
    }
}
impl Graph {
    pub fn compact(&self) -> Option<(f32, f32)> {
        let s = self.samples.back()?;
        Some((s.cpu?, s.value(1).unwrap_or_default()))
    }
    pub fn demo(&mut self) {
        self.cores = 16;
        self.samples = (0..60)
            .map(|i| {
                let t = i as f32;
                let wave = (t * 0.27).sin().abs();
                Sample {
                    cpu: Some(14. + 31. * wave.powi(6) + 9. * (t * 1.7).cos()),
                    gpu: Some(6. + 24. * (t * 0.4).sin().powi(8)),
                    memory: Some((
                        ((10.2 + t * 0.012 + wave * 0.15) * GIB as f32) as u64,
                        16 << 30,
                    )),
                    down: Some(4100000. * (t as f64 * 0.16).sin().powi(6) + 190000.),
                    up: Some(381000.),
                }
            })
            .collect();
    }
    pub fn tile(&self, i: usize) -> (String, String, u32, Vec<f32>) {
        let s = self.samples.back().copied().unwrap_or_default();
        let value = s.value(i);
        let color = match value.unwrap_or(0.) {
            _ if i == 3 => 0x0a84ff,
            v if v >= 85. => 0xff453a,
            v if v >= 60. => 0xff9f0a,
            _ => 0x30d158,
        };
        let title = if i == 3 {
            format!("↓{}", rate(s.down))
        } else {
            value.map_or_else(|| "—".into(), |v| format!("{v:.0}%"))
        };
        let detail = match i {
            0 => format!("{} 线程", self.cores),
            1 => s
                .memory
                .map(|(u, t)| format!("{:.1}/{:.0} GB", u as f64 / GIB, t as f64 / GIB))
                .unwrap_or_default(),
            2 if value.is_none() => "暂无数据".into(),
            3 => format!("↑{}", rate(s.up)),
            _ => String::new(),
        };
        let max = if i == 3 {
            self.samples
                .iter()
                .filter_map(|s| s.value(i))
                .fold(1., f32::max)
        } else {
            100.
        };
        let points = self
            .samples
            .iter()
            .map(|s| s.value(i).map_or(f32::NAN, |v| (v / max).clamp(0., 1.)))
            .collect();
        (title, detail, color, points)
    }
}
pub struct Feed {
    rx: mpsc::Receiver<Sample>,
    notices: mpsc::Receiver<Card>,
    cpu: Watch,
    ram: Watch,
    tx: mpsc::Sender<Card>,
}
impl Feed {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::sync_channel(3);
        let (send, notices) = mpsc::channel();
        std::thread::spawn(move || {
            let sampler = Sampler::open();
            let _ = tx.try_send(Sample {
                memory: memory(),
                ..Default::default()
            });
            loop {
                std::thread::sleep(TICK);
                let sample = sampler.as_ref().map_or_else(
                    || Sample {
                        memory: memory(),
                        ..Default::default()
                    },
                    Sampler::sample,
                );
                if matches!(
                    tx.try_send(sample),
                    Err(mpsc::TrySendError::Disconnected(_))
                ) {
                    break;
                }
            }
        });
        Self {
            rx,
            tx: send,
            notices,
            cpu: Watch::default(),
            ram: Watch::default(),
        }
    }
    pub fn poll(&mut self, a: &mut App, alerts: bool) {
        while let Ok(s) = self.rx.try_recv() {
            let graph = &mut a.data.tools.graph;
            if graph.samples.len() >= HISTORY {
                graph.samples.pop_front();
            }
            graph.samples.push_back(s);
            graph.at = a.data.time;
            graph.cores = std::thread::available_parallelism().map_or(1, usize::from);
            a.dirty |= a.motion.target == Mode::Monitor || a.data.tools.show_load;
            for (i, w, h, r) in [
                (0, &mut self.cpu, CPU_HIGH, CPU_RESET),
                (1, &mut self.ram, MEMORY_HIGH, MEMORY_RESET),
            ] {
                let v = s.value(i).unwrap_or_default() as f64;
                if w.update(if alerts { v } else { 0. }, h, r, Instant::now()) {
                    let send = self.tx.clone();
                    let cores = graph.cores;
                    std::thread::spawn(move || {
                        let name = if i == 0 { "CPU" } else { "内存" };
                        let detail = top_app(i == 1, cores).map_or_else(
                            || "持续超过 30 秒".into(),
                            |(app, n)| {
                                if i == 0 {
                                    format!("{app}   {n:.0}%")
                                } else {
                                    format!("{app}   {:.1} GB", n / GIB)
                                }
                            },
                        );
                        let _ = send.send(Card {
                            source: "系统监控".into(),
                            title: format!("{name} 占用 {v:.0}%"),
                            body: detail,
                            app_id: String::new(),
                            logo: None,
                            count: 1,
                        });
                    });
                }
            }
        }
        while let Ok(card) = self.notices.try_recv() {
            if alerts {
                a.notices.push(a.wall(), card);
            }
        }
    }
}
#[test]
fn real_memory_and_counter() {
    let sampler = Sampler::open().unwrap();
    std::thread::sleep(TICK);
    let s = sampler.sample();
    assert!(s.memory.is_some_and(|(u, t)| t >= u && u > 0));
    assert!(s.cpu.is_some_and(|v| (0. ..=100.).contains(&v)));
    println!("real monitor sample {s:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(list: &[(&str, f64)]) -> Vec<(String, f64)> {
        list.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn gpu_is_its_busiest_engine() {
        let engines = named(&[
            ("pid_10_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 30.0),
            ("pid_22_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 25.0),
            ("pid_10_luid_0x0_0x1_phys_0_eng_3_engtype_VideoDecode", 40.0),
        ]);
        assert_eq!(gpu_usage(&engines), Some(55.0));
        assert_eq!(gpu_usage(&[]), None);
        assert_eq!(
            gpu_usage(&named(&[
                ("pid_1_luid_a_eng_0", 70.0),
                ("pid_2_luid_a_eng_0", 60.0)
            ])),
            Some(100.0)
        );
    }

    #[test]
    fn network_skips_virtual_adapters() {
        let adapters = named(&[
            ("Realtek PCIe GbE Family Controller", 1000.0),
            ("Intel[R] Wi-Fi 6 AX201 160MHz", 500.0),
            ("Hyper-V Virtual Ethernet Adapter", 9999.0),
            ("WAN Miniport [IP]", 9999.0),
        ]);
        assert_eq!(network_total(&adapters), 1500.0);
    }

    #[test]
    fn heaviest_groups_instances() {
        let processes = named(&[
            ("_Total", 400.0),
            ("Idle", 300.0),
            ("chrome", 20.0),
            ("chrome#1", 35.0),
            ("chrome#2", 10.0),
            ("code", 50.0),
        ]);
        assert_eq!(
            heaviest(&processes),
            Some(("chrome".to_string(), 65.0, "chrome#1".to_string()))
        );
        assert_eq!(heaviest(&named(&[("_Total", 1.0)])), None);
    }

    #[test]
    fn watch_needs_a_sustained_high() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut w = Watch::default();
        assert!(!w.update(95.0, 90.0, 70.0, at(0)));
        assert!(!w.update(95.0, 90.0, 70.0, at(29)));
        assert!(w.update(95.0, 90.0, 70.0, at(30)));
        // Still high: no repeat.
        assert!(!w.update(95.0, 90.0, 70.0, at(120)));
        // A dip under the high mark that doesn't reach the reset level restarts the clock only.
        assert!(!w.update(85.0, 90.0, 70.0, at(121)));
        // Reset, high again for long enough, but inside the cooldown.
        assert!(!w.update(50.0, 90.0, 70.0, at(200)));
        assert!(!w.update(95.0, 90.0, 70.0, at(201)));
        assert!(!w.update(95.0, 90.0, 70.0, at(240)));
        // After the cooldown.
        assert!(!w.update(50.0, 90.0, 70.0, at(1000)));
        assert!(!w.update(95.0, 90.0, 70.0, at(1001)));
        assert!(w.update(95.0, 90.0, 70.0, at(1031)));
    }

    #[test]
    fn a_brief_dip_restarts_the_clock() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut w = Watch::default();
        assert!(!w.update(95.0, 90.0, 70.0, at(0)));
        assert!(!w.update(80.0, 90.0, 70.0, at(20)));
        assert!(!w.update(95.0, 90.0, 70.0, at(21)));
        assert!(!w.update(95.0, 90.0, 70.0, at(40)));
        assert!(w.update(95.0, 90.0, 70.0, at(51)));
    }
}
