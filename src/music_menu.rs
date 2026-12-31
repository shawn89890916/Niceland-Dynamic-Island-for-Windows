use super::{Action, Media};
use crate::player::Change;
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, Result, w},
};
fn fill(menu: HMENU, m: &Media) -> Result<()> {
    unsafe {
        let row = |id: usize, name: String, checked: bool| {
            AppendMenuW(
                menu,
                MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                id,
                &HSTRING::from(name.replace('&', "&&")),
            )
        };
        row(4604, "音量滑杆".into(), false)?;
        row(4600, "跟随系统播放器".into(), m.pinned.is_empty())?;
        for (i, s) in m.sources.iter().take(190).enumerate() {
            row(
                4610 + i,
                s.split('!').next().unwrap_or(s).to_string(),
                *s == m.pinned,
            )?;
        }
        if let Some(v) = &m.mixer {
            AppendMenuW(menu, MF_SEPARATOR, 0, None)?;
            row(
                4601,
                format!("应用音量  {:.0}%    −5%", 100. * v.volume),
                false,
            )?;
            row(4602, "应用音量  +5%".into(), false)?;
            row(4603, "静音".into(), v.muted)?;
        }
        Ok(())
    }
}
pub fn append(menu: HMENU, m: &Media) -> Result<()> {
    unsafe {
        let sub = CreatePopupMenu()?;
        let r = fill(sub, m)
            .and_then(|_| AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("播放器与音量")));
        if r.is_err() {
            DestroyMenu(sub)?;
        }
        r
    }
}
pub fn popup(hwnd: HWND, m: &Media) -> Result<i32> {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p)?;
        let menu = CreatePopupMenu()?;
        let r = fill(menu, m).map(|_| {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                p.x,
                p.y,
                None,
                hwnd,
                None,
            )
            .0
        });
        DestroyMenu(menu)?;
        r
    }
}
pub fn action(m: &Media, id: i32) -> Option<Action> {
    match id {
        4600 => Some(Action::Pin(String::new())),
        4610..=4799 => Some(Action::Pin(m.sources.get((id - 4610) as usize)?.clone())),
        4601..=4603 => {
            let v = m.mixer.as_ref()?;
            Some(Action::Mixer(
                m.source.clone(),
                if id == 4603 {
                    Change::Mute(!v.muted)
                } else {
                    Change::Volume(v.volume + if id == 4601 { -0.05 } else { 0.05 })
                },
            ))
        }
        _ => None,
    }
}

#[test]
fn source_and_mute_target() {
    let m = Media {
        sources: vec!["alpha".into(), "beta".into()],
        source: "alpha".into(),
        mixer: Some(crate::player::Mixer {
            volume: 0.4,
            muted: false,
        }),
        ..Default::default()
    };
    assert!(matches!(action(&m,4611),Some(Action::Pin(s)) if s=="beta"));
    assert!(matches!(action(&m,4603),Some(Action::Mixer(s,Change::Mute(true))) if s=="alpha"));
    assert!(action(&m, 4612).is_none());
}
