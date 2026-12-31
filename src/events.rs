use crate::notices::Card;
use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver},
    time::Duration,
};
use windows::{
    Devices::Enumeration::{DeviceInformation as Device, DeviceInformationKind as Kind},
    Foundation::IPropertyValue,
    Win32::System::{Power::*, WinRT::*},
    core::{HSTRING, Interface, Result},
};
use windows_collections::IIterable;

fn power() -> Option<(bool, u8)> {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe {
        GetSystemPowerStatus(&mut p).ok()?;
    }
    (p.ACLineStatus <= 1 && p.BatteryLifePercent <= 100 && p.BatteryFlag & 128 == 0)
        .then_some((p.ACLineStatus == 1, p.BatteryLifePercent))
}
fn alert(source: &str, title: &str, body: String) -> Card {
    Card {
        source: source.into(),
        title: title.into(),
        body,
        count: 1,
        ..Default::default()
    }
}
fn power_change((ac, level): (bool, u8), (plugged, now): (bool, u8)) -> Option<Card> {
    let title = if ac != plugged {
        if plugged {
            "已接通电源"
        } else {
            "正在使用电池"
        }
    } else if !plugged && [5, 10, 20].iter().any(|&n| level > n && now <= n) {
        "电量偏低"
    } else {
        return None;
    };
    Some(alert("电源", title, format!("剩余电量 {now}%")))
}

fn query(filter: &str, kind: Kind, keys: &[&str]) -> Result<Vec<Device>> {
    let fields =
        IIterable::<HSTRING>::from(keys.iter().map(|s| HSTRING::from(*s)).collect::<Vec<_>>());
    let found = Device::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(filter),
        &fields,
        kind,
    )?
    .join()?;
    (0..found.Size()?).map(|i| found.GetAt(i)).collect()
}
fn property(d: &Device, key: &str) -> Option<IPropertyValue> {
    d.Properties()
        .ok()?
        .Lookup(&HSTRING::from(key))
        .ok()?
        .cast()
        .ok()
}
fn charge(d: &Device) -> Option<u8> {
    let id = property(d, "System.Devices.Aep.ContainerId")?
        .GetGuid()
        .ok()?;
    let key = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
    query(
        &format!("System.Devices.ContainerId:=\"{{{id:?}}}\""),
        Kind::Device,
        &[key],
    )
    .ok()?
    .iter()
    .find_map(|node| property(node, key)?.GetUInt8().ok().filter(|v| *v <= 100))
}
type Headsets = BTreeMap<String, (String, Option<u8>)>;
fn connected(old: &Headsets, tick: u64) -> Result<Headsets> {
    let class = "System.Devices.Aep.Bluetooth.Cod.Major";
    let link = "System.Devices.Aep.IsConnected";
    let mut next = Headsets::new();
    let filter = r#"System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True AND System.Devices.Aep.ProtocolId:="{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}""#;
    for d in query(
        filter,
        Kind::AssociationEndpoint,
        &[class, link, "System.Devices.Aep.ContainerId"],
    )? {
        let id = d.Id()?.to_string();
        if property(&d, class).and_then(|v| v.GetUInt16().ok()) != Some(4) {
            continue;
        }
        let previous = old.get(&id).and_then(|v| v.1);
        match property(&d, link).and_then(|v| v.GetBoolean().ok()) {
            Some(true) => {
                let level = if !old.contains_key(&id)
                    || tick.is_multiple_of(40)
                    || (previous.is_none() && tick.is_multiple_of(5))
                {
                    charge(&d).or(previous)
                } else {
                    previous
                };
                next.insert(id, (d.Name()?.to_string(), level));
            }
            None => {
                if let Some(value) = old.get(&id) {
                    next.insert(id, value.clone());
                }
            }
            _ => (),
        }
    }
    Ok(next)
}
fn changes(old: &Headsets, next: &Headsets) -> Vec<Card> {
    let mut cards = vec![];
    for (id, (name, level)) in next {
        let title = match old.get(id) {
            None => "已连接",
            Some((_, Some(last)))
                if level.is_some_and(|v| [10, 20].iter().any(|n| last > n && v <= *n)) =>
            {
                "电量偏低"
            }
            _ => continue,
        };
        cards.push(alert(
            "蓝牙音频",
            name,
            level.map_or_else(|| title.into(), |n| format!("{title} · 电量 {n}%")),
        ));
    }
    for (id, (name, _)) in old {
        if !next.contains_key(id) {
            cards.push(alert("蓝牙音频", name, "已断开".into()));
        }
    }
    cards
}
pub struct Feed {
    cache: std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<u64, (std::time::Instant, crate::buds::Buds)>>,
    >,
    names: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    rx: Receiver<(usize, Card)>,
    enabled: std::sync::Arc<std::sync::atomic::AtomicU8>,
}
impl Feed {
    pub fn poll(&self, a: &mut crate::App, live: bool) {
        let now = a.wall();
        let flags = a.data.tools.prefs.activity;
        let mask = if live {
            u8::from(flags[0]) | u8::from(flags[1]) << 1
        } else {
            0
        };
        self.enabled
            .store(mask, std::sync::atomic::Ordering::Relaxed);
        if let Ok(names) = self.names.try_lock() {
            let buds = if mask & 2 != 0 {
                crate::buds::matching(&self.cache, &names)
            } else {
                None
            };
            let name = if mask & 2 != 0 {
                names.first().map_or("", String::as_str)
            } else {
                ""
            };
            let t = &mut a.data.tools;
            if let (Some(last),Some(current))=(t.buds,buds)&&let Some(side)=(0..3).find(|&j|matches!((last.cells[j],current.cells[j]),(Some(old),Some(new)) if !current.charging[j]&&[10,20].iter().any(|n|old>*n&&new<=*n))){
 let label=["左耳","右耳","充电盒"][side];
 let value=current.cells[side].unwrap_or_default();

 a.notices.push(now,alert("蓝牙音频",&format!("{label}电量偏低"),format!("剩余 {value}%")));
}
            if t.buds != buds || t.audio_name != name {
                t.audio_name = name.to_string();
                t.buds = buds;
                t.buds_changed = if a.reduced { -2. } else { a.data.time };
                a.dirty = true;
            }
            if a.motion.target == crate::Mode::Status && a.data.time - t.buds_changed < 0.5 {
                a.dirty = true;
            }
        }
        while let Ok((kind, card)) = self.rx.try_recv() {
            if mask & (1 << kind) != 0 {
                a.notices.push(a.wall(), card);
            }
        }
    }
}
pub fn start() -> Feed {
    use std::sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    };
    let (tx, rx) = mpsc::channel();
    let enabled = Arc::new(AtomicU8::new(0));
    let cache = crate::buds::start(enabled.clone());
    let names = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let outputs = names.clone();
    let power_mask = enabled.clone();
    let audio_mask = enabled.clone();
    let power_tx = tx.clone();
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            if power_mask.load(Ordering::Relaxed) & 1 == 0 {
                last = None;
            } else if let Some(p) = power()
                && let Some(prev) = last.replace(p)
                && let Some(card) = power_change(prev, p)
                && power_tx.send((0, card)).is_err()
            {
                return;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    std::thread::spawn(move || {
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        let mut known = Headsets::new();
        let mut baseline = false;
        for tick in 0..u64::MAX {
            if audio_mask.load(Ordering::Relaxed) & 2 == 0 {
                baseline = false;
                known.clear();
                if let Ok(mut n) = outputs.lock() {
                    n.clear();
                }
            } else if let Ok(next) = connected(&known, tick) {
                if let Ok(mut n) = outputs.lock() {
                    *n = next.values().map(|(name, _)| name.to_lowercase()).collect();
                }
                if baseline {
                    for card in changes(&known, &next) {
                        if tx.send((1, card)).is_err() {
                            return;
                        }
                    }
                }
                known = next;
                baseline = true;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
    Feed {
        rx,
        enabled,
        cache,
        names,
    }
}
#[test]
fn transitions_only() {
    assert!(power_change((true, 20), (false, 20)).is_some());
    assert!(power_change((false, 21), (false, 20)).is_some());
    assert!(power_change((false, 20), (false, 19)).is_none());
    let h = |level| Headsets::from([("id".into(), ("test".into(), Some(level)))]);
    assert!(changes(&h(45), &h(44)).is_empty());
    assert_eq!(changes(&h(21), &h(19)).len(), 1);
    assert_eq!(changes(&h(5), &Headsets::new()).len(), 1);
}
#[test]
#[ignore]
fn local_audio_scan() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
    }
    let _ = connected(&Headsets::new(), 0).unwrap();
    unsafe {
        RoUninitialize();
    }
}
