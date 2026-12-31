use std::{sync::mpsc::*, time::Duration};
use windows::{Graphics::Imaging::*, Media::Control::*, Win32::System::WinRT::*, core::Result};
type Manager = GlobalSystemMediaTransportControlsSessionManager;
type Session = GlobalSystemMediaTransportControlsSession;
type Properties = GlobalSystemMediaTransportControlsSessionMediaProperties;
#[path = "music_menu.rs"]
pub mod music_menu;
pub enum Action {
    Pin(String),
    Mixer(String, crate::player::Change),
    Focus,
    Toggle,
    Next,
    Prev,
    Seek(f32),
}
#[derive(Default, Clone)]
pub struct Media {
    pub sources: Vec<String>,
    pub pinned: String,
    pub mixer: Option<crate::player::Mixer>,
    pub controls: [bool; 3],
    pub source: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub duration: f32,
    pub position: f32,
    pub pixels: Option<Vec<u8>>,
}
fn art(p: &Properties) -> Result<Vec<u8>> {
    let stream = p.Thumbnail()?.OpenReadAsync()?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let t = BitmapTransform::new()?;
    let w = decoder.PixelWidth()?;
    let h = decoder.PixelHeight()?;
    let side = w.min(h);
    let size = 128;
    let sw = w.saturating_mul(size) / side.max(1);
    let sh = h.saturating_mul(size) / side.max(1);
    t.SetScaledWidth(sw)?;
    t.SetScaledHeight(sh)?;
    t.SetBounds(BitmapBounds {
        X: (sw - size) / 2,
        Y: (sh - size) / 2,
        Width: size,
        Height: size,
    })?;
    let mut data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )?
        .join()?
        .DetachPixelData()?
        .to_vec();
    if data.len() == 65536 {
        for (i, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let d = |v: usize| ((v as f32 - 63.5).abs() - 43.).max(0.);
            let alpha = (21. - d(i % 128).hypot(d(i / 128))).clamp(0., 1.);
            for c in px {
                *c = (*c as f32 * alpha) as u8;
            }
        }
    }
    Ok(data)
}
fn read(s: &Session, prev: &Media, retries: &mut u8) -> Result<Media> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let title = p.Title()?.to_string();
    let artist = p.Artist()?.to_string();
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()?
        == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let (duration, position) = s
        .GetTimelineProperties()
        .and_then(|t| {
            Ok((
                t.EndTime()?.Duration as f32 / 1e7,
                t.Position()?.Duration as f32 / 1e7,
            ))
        })
        .unwrap_or_default();
    let source = s.SourceAppUserModelId()?.to_string();
    if title != prev.title || artist != prev.artist || source != prev.source {
        *retries = 5;
    }
    let pixels = if *retries > 0 {
        *retries -= 1;
        let pixels = art(&p).ok();
        if pixels.is_some() {
            *retries = 0;
        }
        pixels
    } else {
        None
    };
    let controls = s.GetPlaybackInfo()?.Controls()?;
    Ok(Media {
        source,
        controls: [
            controls.IsPreviousEnabled()?,
            controls.IsPlayPauseToggleEnabled()?
                || if playing {
                    controls.IsPauseEnabled()?
                } else {
                    controls.IsPlayEnabled()?
                },
            controls.IsNextEnabled()?,
        ],
        title,
        artist,
        playing,
        duration: duration.max(0.),
        position: position.max(0.),
        pixels,
        ..Default::default()
    })
}
fn control(s: &Session, act: Action) -> Result<bool> {
    match act {
        Action::Pin(_) | Action::Mixer(..) => Ok(false),
        Action::Focus => {
            crate::player::focus(
                &s.SourceAppUserModelId()?.to_string(),
                &s.TryGetMediaPropertiesAsync()?.join()?.Title()?.to_string(),
            );
            Ok(true)
        }
        Action::Toggle => {
            let info = s.GetPlaybackInfo()?;
            if info.Controls()?.IsPlayPauseToggleEnabled()? {
                s.TryTogglePlayPauseAsync()?.join()
            } else if info.PlaybackStatus()?
                == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
            {
                s.TryPauseAsync()?.join()
            } else {
                s.TryPlayAsync()?.join()
            }
        }
        Action::Next => s.TrySkipNextAsync()?.join(),
        Action::Prev => s.TrySkipPreviousAsync()?.join(),
        Action::Seek(t) => s.TryChangePlaybackPositionAsync((t * 1e7) as i64)?.join(),
    }
}
pub fn spawn() -> (SyncSender<Action>, Receiver<Media>) {
    let (send, rx) = sync_channel(8);
    let (tx, updates) = channel();
    std::thread::spawn(move || {
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        let mut prev = Media::default();
        let mut retries = 0;
        let pin_path = crate::placement::settings().join("music-source.txt");
        let mut pinned = std::fs::read_to_string(&pin_path).unwrap_or_default();
        let mut sessions = Vec::<(String, Session)>::new();
        let mut scan = true;
        let mut mixer = None;
        loop {
            let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) else {
                prev = Media::default();
                if tx.send(Media::default()).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(4));
                continue;
            };
            let mut refresh = 0;
            for tick in 0..600 {
                let refresh_list = scan || tick % 10 == 0;
                scan = false;
                if refresh_list {
                    sessions.clear();
                    if let Ok(all) = manager.GetSessions() {
                        for i in 0..all.Size().unwrap_or(0) {
                            if let Ok(s) = all.GetAt(i)
                                && let Ok(id) = s.SourceAppUserModelId()
                                && !id.is_empty()
                            {
                                sessions.push((id.to_string(), s));
                            }
                        }
                    }
                }
                let system = manager.GetCurrentSession().ok();
                let system_id = system
                    .as_ref()
                    .and_then(|s| s.SourceAppUserModelId().ok())
                    .map(|id| id.to_string())
                    .unwrap_or_default();
                let current = if pinned.is_empty() || pinned == system_id {
                    system
                } else {
                    sessions
                        .iter()
                        .find(|(id, _)| *id == pinned)
                        .map(|(_, s)| s.clone())
                        .or(system)
                };
                let mut m = current.as_ref().and_then(|s|{
                    if refresh==0 && tick%2!=0 && !prev.title.is_empty()
                        && s.SourceAppUserModelId().is_ok_and(|id|id==prev.source.as_str())
                        && let Ok(status)=s.GetPlaybackInfo().and_then(|i|i.PlaybackStatus())
                        && prev.playing==(status==GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing){
                        return Some(prev.clone());
                    }
                    read(s,&prev,&mut retries).ok()
                }).unwrap_or_default();
                if refresh_list || prev.source != m.source {
                    mixer = crate::player::mix(&m.source, None).ok().flatten();
                }
                m.mixer = mixer;
                m.pinned = pinned.clone();
                m.sources = sessions.iter().map(|(id, _)| id.clone()).collect();
                if !m.source.is_empty() {
                    m.sources.push(m.source.clone());
                }
                m.sources.sort();
                m.sources.dedup();
                let pixels = m.pixels.take();
                prev = m.clone();
                m.pixels = pixels;
                if tx.send(m).is_err() {
                    return;
                }
                let delay = if refresh > 0 {
                    refresh -= 1;
                    32
                } else {
                    90
                };
                match rx.recv_timeout(Duration::from_millis(delay)) {
                    Ok(action) => {
                        refresh = 6;
                        match action {
                            Action::Pin(id) => {
                                if std::fs::write(&pin_path, &id).is_ok() {
                                    pinned = id;
                                }
                                scan = true;
                            }
                            Action::Mixer(id, change) => {
                                if id == prev.source {
                                    let _ = crate::player::mix(&id, Some(change));
                                }
                                scan = true;
                            }
                            act => {
                                if let Some(s) = current {
                                    let _ = control(&s, act);
                                }
                            }
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(_) => {}
                }
            }
        }
    });
    (send, updates)
}
