use crate::placement::settings;
use std::{
    collections::{HashSet, VecDeque},
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};
use windows::{
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{
            UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
        },
        NotificationKinds, UserNotification,
    },
    Win32::{System::WinRT::*, UI::Shell::*},
    core::Result,
};

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Card {
    pub app_id: String,
    pub logo: Option<std::sync::Arc<[u8]>>,
    pub source: String,
    pub title: String,
    pub body: String,
    pub count: u32,
}
impl Card {
    pub fn key(&self) -> &str {
        if self.app_id.is_empty() {
            &self.source
        } else {
            &self.app_id
        }
    }
    pub fn sample(second: bool) -> Self {
        Self {
            source: "提醒事项".into(),
            title: if second {
                "会议室已更新"
            } else {
                "设计评审 · 10 分钟后"
            }
            .into(),
            body: if second {
                "已移至三楼，别忘了带上电脑。"
            } else {
                "今天 14:30   ·   会议室 A"
            }
            .into(),
            app_id: String::new(),
            logo: None,
            count: 1,
        }
    }
}
fn clean(s: &str) -> String {
    s.split_whitespace()
        .take(80)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(180)
        .collect()
}
fn logo(n: &UserNotification) -> Result<std::sync::Arc<[u8]>> {
    use windows::{Foundation::Size, Graphics::Imaging::*};
    let icon = n.AppInfo()?.DisplayInfo()?.GetLogo(Size {
        Width: 64.,
        Height: 64.,
    })?;
    let stream = icon.OpenReadAsync()?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(64)?;
    transform.SetScaledHeight(64)?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )?
        .join()?
        .DetachPixelData()?;
    Ok(std::sync::Arc::from(&data[..]))
}
fn own_logo(n: &UserNotification) -> Option<std::sync::Arc<[u8]>> {
    let id = n.AppInfo().ok()?.AppUserModelId().ok()?.to_string();
    if !id.starts_with("IslandMotionRust_") {
        return None;
    }
    let mut pixels = image::load_from_memory(include_bytes!("marks/island.png"))
        .ok()?
        .resize_exact(64, 64, image::imageops::FilterType::Triangle)
        .to_rgba8();
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2);
        let alpha = u16::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
        }
    }
    Some(pixels.into_raw().into())
}
fn extract(n: &UserNotification) -> Option<Card> {
    let app = n
        .AppInfo()
        .and_then(|a| a.DisplayInfo()?.DisplayName())
        .map(|s| clean(&s.to_string()))
        .unwrap_or_default();
    let binding = n
        .Notification()
        .ok()?
        .Visual()
        .ok()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?)
        .ok()?;
    let elements = binding.GetTextElements().ok()?;
    let mut fields = (0..elements.Size().ok()?.min(5))
        .filter_map(|i| {
            elements
                .GetAt(i)
                .ok()?
                .Text()
                .ok()
                .map(|s| clean(&s.to_string()))
        })
        .filter(|s| !s.is_empty());
    let title = fields.next()?;
    Some(Card {
        source: if app.is_empty() { "通知".into() } else { app },
        title,
        body: fields.collect::<Vec<_>>().join(" · "),
        app_id: n
            .AppInfo()
            .and_then(|a| a.AppUserModelId())
            .map(|s| s.to_string())
            .unwrap_or_default(),
        logo: logo(n)
            .ok()
            .filter(|p| p.len() == 16384 && p.as_chunks::<4>().0.iter().any(|v| v[3] > 0))
            .or_else(|| own_logo(n)),
        count: 1,
    })
}
#[derive(Default)]
struct Snapshot {
    seen: HashSet<(u32, i64)>,
    primed: bool,
}
impl Snapshot {
    fn scan(&mut self, l: &Listener, show: bool) -> Result<Vec<Card>> {
        let list = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
        let mut now = HashSet::new();
        let mut fresh = Vec::new();
        for i in 0..list.Size()? {
            let n = list.GetAt(i)?;
            let key = (n.Id()?, n.CreationTime()?.UniversalTime);
            now.insert(key);
            if self.primed && show && !self.seen.contains(&key) {
                fresh.push((key.1, n));
            }
        }
        self.seen = now;
        self.primed = true;
        fresh.sort_by_key(|v| v.0);
        Ok(fresh
            .iter()
            .rev()
            .take(8)
            .rev()
            .filter_map(|(_, n)| extract(n))
            .collect())
    }
}
pub fn check() -> Result<()> {
    let l = Listener::Current()?;
    if l.GetAccessStatus()? != Access::Allowed {
        return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
    }
    Snapshot::default().scan(&l, false)?;
    Ok(())
}
pub enum Event {
    Ready(bool),
    New(Card),
    Clear,
}
#[derive(Clone, PartialEq)]
pub struct Entry {
    pub card: Card,
    pub time: String,
    pub received: std::time::Instant,
    pub read: bool,
    pub id: u64,
}
#[derive(Clone, Default, PartialEq)]
pub struct History {
    pub items: std::sync::Arc<VecDeque<Entry>>,
    pub muted: std::sync::Arc<std::collections::BTreeMap<String, String>>,
    seq: u64,
}
impl History {
    pub fn load() -> Self {
        let muted = std::fs::read(crate::daily::root().join("muted.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            muted: std::sync::Arc::new(muted),
            ..Default::default()
        }
    }
    pub fn recent(&self) -> bool {
        self.items
            .front()
            .is_some_and(|e| !e.read && e.received.elapsed() < Duration::from_secs(300))
    }
    pub fn toggle(
        &mut self,
        key: &str,
        name: &str,
        a: &mut crate::app::App,
    ) -> std::io::Result<()> {
        let mut next = (*self.muted).clone();
        let mute = next.remove(key).is_none();
        if mute {
            next.insert(key.into(), name.into());
        }
        crate::daily::save("muted.json", &serde_json::to_string(&next)?)?;
        self.muted = std::sync::Arc::new(next);
        if mute {
            for e in std::sync::Arc::make_mut(&mut self.items) {
                if e.card.key() == key {
                    e.read = true;
                }
            }
            a.notices.items.retain(|(_, c)| c.key() != key);
            if a.data.card.key() == key {
                a.dismiss_notice();
            }
        }
        Ok(())
    }
    pub fn push(&mut self, card: Card) {
        self.seq += 1;
        let items = std::sync::Arc::make_mut(&mut self.items);
        items.push_front(Entry {
            card,
            time: chrono::Local::now().format("%m/%d  %H:%M").to_string(),
            received: std::time::Instant::now(),
            read: false,
            id: self.seq,
        });
        items.truncate(50);
    }
    pub fn unread(&self) -> usize {
        self.items.iter().filter(|e| !e.read).count()
    }
    pub fn clear(&mut self) {
        self.items = Default::default();
    }
    pub fn mark(&mut self, id: Option<u64>) {
        for e in std::sync::Arc::make_mut(&mut self.items) {
            if id.is_none_or(|id| e.id == id) {
                e.read = true;
            }
        }
    }
}
pub struct Feed {
    pub history: History,
    pub events: Receiver<Event>,
    pub ready: bool,
    pub enabled: bool,
    pub masked: bool,
    switch: SyncSender<bool>,
}
impl Feed {
    pub fn start(test: bool) -> Self {
        let (tx, events) = mpsc::sync_channel(16);
        let (switch, control) = mpsc::sync_channel(8);
        let masked = settings().join("notice-private").exists();
        let enabled = !test && settings().join("notices-on").exists();
        if !test {
            std::thread::spawn(move || {
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                let mut on = enabled;
                let mut last = None;
                let mut snapshot = Snapshot::default();
                let mut previous_show = true;
                loop {
                    if on {
                        let show = unsafe { SHQueryUserNotificationState() }
                            .is_ok_and(|q| matches!(q, QUNS_ACCEPTS_NOTIFICATIONS | QUNS_APP));
                        if previous_show && !show {
                            let _ = tx.try_send(Event::Clear);
                        }
                        previous_show = show;
                        let res = Listener::Current().and_then(|l| {
                            if l.GetAccessStatus()? != Access::Allowed {
                                return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
                            }
                            snapshot.scan(&l, show)
                        });
                        if last != Some(res.is_ok()) {
                            last = Some(res.is_ok());
                            let _ = tx.send(Event::Ready(res.is_ok()));
                        }
                        if let Ok(batch) = res {
                            for card in batch {
                                let _ = tx.try_send(Event::New(card));
                            }
                        } else {
                            snapshot = Snapshot::default();
                        }
                    }
                    let delay = if on && last == Some(true) { 350 } else { 2200 };
                    match control.recv_timeout(Duration::from_millis(delay)) {
                        Ok(v) => {
                            on = v;
                            snapshot = Snapshot::default();
                            last = None;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(_) => {}
                    }
                }
            });
        }
        Self {
            history: if test {
                History::default()
            } else {
                History::load()
            },
            events,
            ready: false,
            enabled,
            masked,
            switch,
        }
    }
    pub fn set(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.history.clear();
        }
        self.ready = false;
        if enabled {
            let _ = std::fs::write(settings().join("notices-on"), b"1");
        } else {
            let _ = std::fs::remove_file(settings().join("notices-on"));
        }
        let _ = self.switch.try_send(enabled);
    }
    pub fn privacy(&mut self) {
        self.history.clear();
        self.masked = !self.masked;
        let path = settings().join("notice-private");
        if self.masked {
            let _ = std::fs::write(path, b"1");
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
}
#[derive(Default)]
pub struct Queue {
    pub items: VecDeque<(f64, Card)>,
    pub replacing: bool,
    pub until: f64,
    pub changed: f64,
    pub leaving: Option<f64>,
}
impl Queue {
    pub fn push(&mut self, now: f64, mut n: Card) {
        if let Some((stamp, card)) = self.items.back_mut()
            && card.key() == n.key()
            && now - *stamp < 2.
        {
            n.count += card.count;
            *card = n;
            *stamp = now;
            return;
        }
        if self.items.len() >= 5 {
            self.items.pop_front();
        }
        self.items.push_back((now, n));
    }
    pub fn prune(&mut self, now: f64) {
        self.items.retain(|(t, _)| now - *t < 16.);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_bounded_and_snapshot_safe() {
        let mut h = History::default();
        for _ in 0..55 {
            h.push(Card::sample(false));
        }
        assert_eq!(h.unread(), 50);
        let old = h.clone();
        h.mark(Some(old.items[0].id));
        assert_eq!(h.unread(), 49);
        assert_eq!(old.unread(), 50);
        h.mark(None);
        assert_eq!(h.unread(), 0);
        h.clear();
        h.push(Card::sample(true));
        h.mark(Some(old.items[0].id));
        assert_eq!(h.unread(), 1);
    }
    #[test]
    fn per_app_mute_and_expiry() {
        std::fs::create_dir_all(crate::daily::root()).unwrap();
        let mut h = History::default();
        let mut a = crate::app::App::new();
        let mut one = Card::sample(false);
        one.app_id = "a".into();
        let mut two = one.clone();
        two.app_id = "b".into();
        h.push(two.clone());
        h.push(one.clone());
        assert!(h.recent());
        a.notices.push(0., one);
        a.notices.push(3., two);
        h.toggle("a", "app", &mut a).unwrap();
        assert_eq!(a.notices.items.len(), 1);
        assert_eq!(h.unread(), 1);
        assert!(!h.recent());
        h.clear();
        assert!(History::load().muted.contains_key("a"));
        h.toggle("a", "app", &mut a).unwrap();
        assert!(History::load().muted.is_empty());
        h.push(Card::sample(true));
        std::sync::Arc::make_mut(&mut h.items)[0].received -= Duration::from_secs(300);
        assert!(!h.recent());
        assert_eq!(h.unread(), 1);
    }
    #[test]
    fn coalesce_and_expire() {
        let mut q = Queue::default();
        q.push(0., Card::sample(false));
        q.push(0.9, Card::sample(true));
        assert_eq!(q.items.len(), 1);
        assert_eq!(q.items[0].1.count, 2);
        q.prune(18.);
        assert!(q.items.is_empty());
    }
}
