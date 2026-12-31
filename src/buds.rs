use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    Devices::Bluetooth::Advertisement::*, Foundation::TypedEventHandler,
    Storage::Streams::DataReader, core::Result,
};
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buds {
    pub cells: [Option<u8>; 3],
    pub charging: [bool; 3],
    brand: &'static str,
}
pub fn parse(bytes: &[u8]) -> Option<Buds> {
    if bytes.len() < 16
        || bytes[0] != 7
        || bytes[1] < 14
        || bytes[1] as usize + 2 > bytes.len()
        || bytes[4] != 32
    {
        return None;
    }
    let brand = match bytes[3] {
        2 | 15 | 19 | 25 | 27 | 14 | 20 | 36 => "airpods",
        11 | 18 | 17 => "beats",
        _ => return None,
    };
    let mut cells =
        [bytes[6] >> 4, bytes[6] & 15, bytes[7] & 15].map(|v| (v <= 10).then(|| v * 10));
    if cells.iter().all(Option::is_none) {
        return None;
    }
    let mut charging = [16, 32, 64].map(|b| bytes[7] & b != 0);
    if bytes[5] & 32 == 0 {
        cells.swap(0, 1);
        charging.swap(0, 1);
    }
    Some(Buds {
        cells,
        charging,
        brand,
    })
}
type Cache = Arc<Mutex<HashMap<u64, (Instant, Buds)>>>;
fn watch(cache: Cache) -> Result<BluetoothLEAdvertisementWatcher> {
    let scanner = BluetoothLEAdvertisementWatcher::new()?;
    scanner.SetScanningMode(BluetoothLEScanningMode::Passive)?;
    scanner.Received(&TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(move |_, args| {
        let Some(e) = args.as_ref() else {
            return Ok(());
        };
        if e.RawSignalStrengthInDBm()? < -78 {
            return Ok(());
        }
        let list = e.Advertisement()?.ManufacturerData()?;
        for i in 0..list.Size()? {
            let item = list.GetAt(i)?;
            if item.CompanyId()? != 76 {
                continue;
            }
            let buf = item.Data()?;
            if !(16..=255).contains(&buf.Length()?) {
                continue;
            }
            let mut data = vec![0; buf.Length()? as usize];
            DataReader::FromBuffer(&buf)?.ReadBytes(&mut data)?;
            if let Some(b) = parse(&data)
                && let Ok(mut m) = cache.lock()
            {
                m.retain(|_, v| v.0.elapsed() < Duration::from_secs(45));
                if m.len() < 128 {
                    m.insert(e.BluetoothAddress()?, (Instant::now(), b));
                }
            }
        }
        Ok(())
    }))?;
    scanner.Start()?;
    Ok(scanner)
}
pub fn start(mask: Arc<std::sync::atomic::AtomicU8>) -> Cache {
    let cache = Cache::default();
    let c = cache.clone();
    std::thread::spawn(move || {
        use windows::Win32::System::WinRT::*;
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        let mut scanner: Option<BluetoothLEAdvertisementWatcher> = None;
        loop {
            if mask.load(std::sync::atomic::Ordering::Relaxed) & 2 != 0 {
                if scanner.as_ref().is_none_or(|s| {
                    s.Status().ok() != Some(BluetoothLEAdvertisementWatcherStatus::Started)
                }) {
                    scanner = watch(c.clone()).ok();
                }
            } else if let Some(s) = scanner.take() {
                let _ = s.Stop();
                if let Ok(mut m) = c.lock() {
                    m.clear();
                }
            }
            std::thread::sleep(Duration::from_secs(if scanner.is_some() { 2 } else { 5 }));
        }
    });
    cache
}
pub fn matching(cache: &Cache, names: &[String]) -> Option<Buds> {
    let m = cache.try_lock().ok()?;
    let mut candidates = m.values().filter(|(time, b)| {
        time.elapsed().as_secs() < 45 && names.iter().filter(|n| n.contains(b.brand)).count() == 1
    });
    let result = candidates.next()?.1;
    candidates.next().is_none().then_some(result)
}
#[test]
fn orientation_and_ambiguity() {
    let mut raw = [7, 14, 0, 20, 32, 32, 0x89, 0x5f, 0, 0, 0, 0, 0, 0, 0, 0];
    let first = parse(&raw).unwrap();
    assert_eq!(first.cells, [Some(80), Some(90), None]);
    assert_eq!(first.charging, [true, false, true]);
    raw[5] = 0;
    let second = parse(&raw).unwrap();
    assert_eq!(second.cells, [Some(90), Some(80), None]);
    assert!(second.charging[1]);
    let c = Cache::default();
    let n = ["airpods pro".to_string()];
    c.lock().unwrap().insert(1, (Instant::now(), first));
    assert_eq!(matching(&c, &n), Some(first));
    c.lock().unwrap().insert(2, (Instant::now(), second));
    assert!(matching(&c, &n).is_none());
    assert!(parse(&raw[..12]).is_none());
    raw[6] = 255;
    assert!(parse(&raw).is_none());
}

#[test]
#[ignore]
fn local_passive_watcher() {
    use windows::Win32::System::WinRT::*;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
    }
    let w = watch(Cache::default()).unwrap();
    std::thread::sleep(Duration::from_millis(800));
    let state = w.Status().unwrap();
    let _ = w.Stop();
    drop(w);
    unsafe {
        RoUninitialize();
    }
    assert_eq!(state, BluetoothLEAdvertisementWatcherStatus::Started);
}
