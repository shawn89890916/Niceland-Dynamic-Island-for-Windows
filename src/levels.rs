use crate::{app::App, motion::Mode};
use std::{sync::mpsc::*, time::Duration};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::{
            Com::*,
            Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
            Variant::VARIANT,
            Wmi::*,
        },
    },
    core::{BSTR, Error, PCWSTR, Result, w},
};

fn endpoint() -> Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)?
            .Activate(CLSCTX_ALL, None)
    }
}
fn volume(value: Option<f32>) -> Result<f32> {
    let device = endpoint()?;
    unsafe {
        if let Some(v) = value {
            device.SetMasterVolumeLevelScalar(v, std::ptr::null())?;
            if v > 0. && device.GetMute()?.as_bool() {
                device.SetMute(false, std::ptr::null())?;
            }
        }
        if device.GetMute()?.as_bool() {
            Ok(0.)
        } else {
            device.GetMasterVolumeLevelScalar()
        }
    }
}
fn connect() -> Result<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let empty = BSTR::new();
        let s = locator.ConnectServer(
            &BSTR::from("ROOT\\WMI"),
            &empty,
            &empty,
            &empty,
            0,
            &empty,
            None,
        )?;
        CoSetProxyBlanket(
            &s,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(s)
    }
}
fn get(s: &IWbemServices, query: &str, field: PCWSTR) -> Result<VARIANT> {
    unsafe {
        let rows = s.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(query),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut obj = [None];
        let mut count = 0;
        rows.Next(700, &mut obj, &mut count).ok()?;
        let mut val = VARIANT::default();
        obj[0]
            .as_ref()
            .ok_or(Error::from(E_FAIL))?
            .Get(field, 0, &mut val, None, None)?;
        Ok(val)
    }
}
fn brightness(s: &IWbemServices, value: Option<f32>) -> Result<f32> {
    if let Some(v) = value {
        unsafe {
            let path = BSTR::try_from(&get(
                s,
                "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE",
                w!("__RELPATH"),
            )?)?;
            let name = BSTR::from("WmiSetBrightness");
            let mut class = None;
            let mut input = None;

            s.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                Some(&mut class),
                None,
            )?;
            class.ok_or(Error::from(E_FAIL))?.GetMethod(
                w!("WmiSetBrightness"),
                0,
                &mut input,
                std::ptr::null_mut(),
            )?;
            let args = input.ok_or(Error::from(E_FAIL))?.SpawnInstance(0)?;
            args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            args.Put(
                w!("Brightness"),
                0,
                &VARIANT::from((v * 100.).round() as u8),
                0,
            )?;
            s.ExecMethod(
                &path,
                &name,
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &args,
                None,
                None,
            )?;
            // Some internal display drivers return no output object. Read the panel itself.
            std::thread::sleep(Duration::from_millis(45));
        }
    }
    let val = get(
        s,
        "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE",
        w!("CurrentBrightness"),
    )?;
    Ok(u16::try_from(&val)?.min(100) as f32 / 100.)
}
struct Channel {
    tx: Sender<(u64, Option<f32>)>,
    rx: Receiver<(u64, Option<f32>)>,
    sequence: u64,
    level: Option<f32>,
}
impl Channel {
    fn new(light: bool) -> Self {
        let (tx, requests) = channel::<(u64, Option<f32>)>();
        let (report, rx) = channel();
        std::thread::spawn(move || {
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                return;
            }
            let mut wmi = None;
            let mut seq = 0;
            let mut next = None;
            let mut last = None;
            loop {
                let result = if light {
                    if wmi.is_none() {
                        wmi = connect().ok();
                    }
                    wmi.as_ref().and_then(|s| brightness(s, next).ok())
                } else {
                    volume(next).ok()
                };
                if result.is_none() {
                    wmi = None;
                }
                if (next.is_some() || last != result) && report.send((seq, result)).is_err() {
                    return;
                }
                last = result;
                let delay = if result.is_none() {
                    3000
                } else if light {
                    250
                } else {
                    90
                };
                next = match requests.recv_timeout(Duration::from_millis(delay)) {
                    Ok(cmd) => {
                        let (id, v) = cmd;
                        seq = id;
                        if v.is_none()
                            && !light
                            && let Ok(device) = endpoint()
                        {
                            unsafe {
                                if let Ok(current) = device.GetMute() {
                                    let _ = device.SetMute(!current.as_bool(), std::ptr::null());
                                }
                            }
                        }
                        v
                    }
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(_) => break,
                };
            }
        });
        Self {
            tx,
            rx,
            sequence: 0,
            level: None,
        }
    }
}
pub struct Levels([Channel; 2]);
impl Levels {
    pub fn new() -> Self {
        Self([Channel::new(false), Channel::new(true)])
    }
    pub fn poll(&mut self, a: &mut App, enabled: bool) {
        for (c, m) in self.0.iter_mut().zip([Mode::Volume, Mode::Light]) {
            while let Ok((id, level)) = c.rx.try_recv() {
                if id != c.sequence {
                    continue;
                }
                let old = c.level;
                c.level = level;
                if enabled
                    && let Some(v) = level
                    && old.is_some()
                    && old != level
                    && a.data.tools.prefs.activity[if m == Mode::Volume { 2 } else { 3 }]
                    && !(a.data.mix.open && m == Mode::Volume)
                    && a.drag.is_none()
                {
                    show(a, m, v);
                }
            }
        }
    }
    pub fn current(&self) -> Option<f32> {
        self.0[0].level
    }
    pub fn mute(&mut self) {
        let c = &mut self.0[0];
        c.sequence += 1;
        let _ = c.tx.send((c.sequence, None));
    }
    pub fn request(&mut self, a: &mut App, m: Mode, change: f32, absolute: Option<f32>) {
        let c = &mut self.0[usize::from(m == Mode::Light)];
        let Some(base) = c.level else { return };
        let v = absolute.unwrap_or(base + change).clamp(0., 1.);
        if v != base {
            c.sequence += 1;
            c.level = Some(v);
            let _ = c.tx.send((c.sequence, Some(v)));
        }
        if !a.data.mix.open || m != Mode::Volume {
            show(a, m, v);
        }
    }
}
fn show(a: &mut App, m: Mode, v: f32) {
    if m == Mode::Light {
        a.data.light = v
    } else {
        a.data.volume = v
    }
    a.hud(m, 0.);
}
#[test]
#[ignore = "Hardware roundtrip on internal panel and multimedia endpoint"]
fn hardware() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let e = endpoint().unwrap();
    let (v, m) = unsafe {
        (
            e.GetMasterVolumeLevelScalar().unwrap(),
            e.GetMute().unwrap(),
        )
    };
    unsafe {
        e.SetMasterVolumeLevelScalar(v, std::ptr::null()).unwrap();
        assert_eq!(e.GetMute().unwrap(), m);
        assert!((e.GetMasterVolumeLevelScalar().unwrap() - v).abs() < 0.001);
    }
    let s = connect().unwrap();
    let l = brightness(&s, None).expect("read brightness");
    let probe = if std::env::var_os("ISLAND_TEST_BRIGHTNESS_STEP").is_none() {
        l
    } else if l >= 0.1 {
        l - 0.01
    } else {
        l + 0.01
    };
    let attempted = brightness(&s, Some(probe));
    std::thread::sleep(Duration::from_millis(140));
    let observed = brightness(&s, None).unwrap();
    if probe != l && (observed - probe).abs() < 0.005 {
        brightness(&s, Some(l)).expect("restore");
    }
    assert!(
        attempted.is_ok() && (observed - probe).abs() < 0.005,
        "observed {observed} requested {probe}"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(brightness(&s, None).unwrap(), l);
}
