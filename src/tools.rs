use crate::motion::Mode::*;
use crate::*;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
};
use windows::Win32::{
    System::{Com::IDataObject, DataExchange::*, Ole::DROPEFFECT_COPY},
    UI::{Controls::Dialogs::*, Shell::*},
};
const GRID: [usize; 18] = [
    8, 9, 5, 6, 4, 10, 11, 16, 0, 1, 2, 3, 12, 13, 14, 15, 17, 18,
];
impl Tools {
    pub fn more_items(&self) -> impl Iterator<Item = usize> + '_ {
        GRID.into_iter()
            .filter(|&id| tabs::available(id, self.installed) && !(self.no_timer && id == 1))
    }
    pub fn height(&self) -> f32 {
        38. + self.more_items().count().div_ceil(4) as f32 * 45.
    }
    pub fn layout(&self, mode: Mode) -> Geo {
        let mut g = mode.layout();
        if mode == More {
            g.h = self.height();
        }
        g
    }
}
pub struct File {
    pub path: PathBuf,
    pub title: String,
    pub folder: bool,
    pub thumb: Vec<u8>,
}
type Preview = Receiver<(PathBuf, bool, Vec<u8>)>;
#[derive(Default)]
pub struct Tools {
    pub installed: [bool; 4],
    pub no_timer: bool,
    pub launch: Option<usize>,
    pub buds: Option<crate::buds::Buds>,
    pub buds_changed: f32,
    pub audio_name: String,
    pub library: crate::library::Panel,
    pub approval: crate::approval::Desk,
    pub agent: crate::agents::Panel,
    pub prefs: crate::options::Options,
    pub window: Option<usize>,
    pub files: Vec<File>,
    pub clips: Vec<clips::Clip>,
    pub enabled: bool,
    pub scroll: [usize; 2],
    pub hover: Option<usize>,
    pub glow: [(f32, f32); 18],
    pub graph: crate::monitor::Graph,
    pub show_load: bool,
    pub bubble: (f32, f32),
    pub cpu: (f32, f32),
    pub search: crate::find::Search,
    pub options: [bool; 3],
    pub delay: i32,
    pub toggles: [bool; 3],
    pub knobs: [(f32, f32); 6],
    pub screen: String,
    pub hint: Option<&'static str>,
    pub flash: &'static str,
    pub until: f64,
    last: Option<(usize, f64)>,
    seq: u32,
    pending: Option<Receiver<Option<clips::Clip>>>,
    previews: Vec<Preview>,
    pub enter: f32,
}
fn pick(h: HWND) -> Vec<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    unsafe {
        let mut buf = vec![0u16; 65536];
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: h,
            lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            lpstrTitle: w!("添加到暂存架"),
            Flags: OFN_ALLOWMULTISELECT | OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        if !GetOpenFileNameW(&mut dialog).as_bool() {
            return vec![];
        }
        let mut parts = buf
            .split(|u| *u == 0)
            .take_while(|v| !v.is_empty())
            .map(|v| PathBuf::from(OsString::from_wide(v)));
        let Some(root) = parts.next() else {
            return vec![];
        };
        let list: Vec<_> = parts.map(|name| root.join(name)).collect();
        if list.is_empty() { vec![root] } else { list }
    }
}
fn object(path: &Path) -> Result<IDataObject> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        item.BindToHandler(None, &BHID_DataObject)
    }
}
fn selection(paths: &[PathBuf]) -> Result<IDataObject> {
    if let [path] = paths {
        return object(path);
    }
    let mut ids = Vec::with_capacity(paths.len());
    unsafe {
        let result = (|| {
            for path in paths {
                let mut id = std::ptr::null_mut();
                SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut id, 0, None)?;
                ids.push(id.cast_const());
            }
            SHCreateShellItemArrayFromIDLists(&ids)?.BindToHandler(None, &BHID_DataObject)
        })();
        for id in ids {
            windows::Win32::System::Com::CoTaskMemFree(Some(id.cast()));
        }
        result
    }
}
fn choose_screen(h: HWND, pos: &mut Placement) -> Result<()> {
    unsafe {
        let menu = CreatePopupMenu()?;
        for (i, s) in pos.screens.iter().enumerate() {
            let r = s.bounds;
            let title = format!(
                "显示器 {}    {} × {}{}",
                i + 1,
                r.right - r.left,
                r.bottom - r.top,
                if s.primary { "    主屏幕" } else { "" }
            );
            AppendMenuW(
                menu,
                if pos.index == i {
                    MF_CHECKED
                } else {
                    MF_STRING
                },
                i + 1,
                &HSTRING::from(title),
            )?;
        }
        let mut p = POINT::default();
        GetCursorPos(&mut p)?;
        let _ = SetForegroundWindow(h);
        let i = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, None, h, None).0;
        DestroyMenu(menu)?;
        if i > 0 {
            pos.choose(i as usize - 1)
                .map_err(|_| windows::core::Error::from(E_FAIL))?;
        }
        Ok(())
    }
}
impl Tools {
    pub fn init(&mut self, h: HWND, enabled: bool) {
        unsafe { DragAcceptFiles(h, true) }
        self.enabled = enabled;
        self.seq = unsafe { GetClipboardSequenceNumber() };
        if let Ok(data) = std::fs::read(daily::root().join("shelf.json"))
            && let Ok(paths) = serde_json::from_slice::<Vec<PathBuf>>(&data)
        {
            self.insert(paths);
        }
    }
    fn insert(&mut self, paths: Vec<PathBuf>) {
        let mut work = vec![];
        for path in paths.into_iter().take(64) {
            if self.files.len() >= 64 {
                self.flash = "最多暂存 64 项";
                break;
            }
            if !path.is_absolute() || self.files.iter().any(|f| f.path == path) {
                continue;
            }
            let title = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            work.push(path.clone());
            self.files.push(File {
                path,
                title,
                folder: false,
                thumb: vec![],
            });
        }
        if !work.is_empty() {
            let (tx, rx) = mpsc::channel();
            self.previews.push(rx);
            std::thread::spawn(move || {
                for path in work {
                    let folder = path.is_dir();
                    let thumb = clips::file_thumb(&path).unwrap_or_default();
                    if tx.send((path, folder, thumb)).is_err() {
                        break;
                    }
                }
            });
        }
    }
    fn save(&mut self) {
        let list: Vec<_> = self.files.iter().map(|f| &f.path).collect();
        if serde_json::to_string(&list)
            .ok()
            .and_then(|s| daily::save("shelf.json", &s).ok())
            .is_none()
        {
            self.flash = "未能保存文件列表";
        }
        self.scroll[1] = self.scroll[1].min(self.files.len().saturating_sub(4));
        self.last = None;
    }
    pub fn add(&mut self, paths: Vec<PathBuf>, now: f64) {
        let old = self.files.len();
        if paths.is_empty() {
            return;
        }
        self.flash = "";
        self.insert(paths);
        if self.files.len() > old {
            self.scroll[1] = self.files.len().saturating_sub(4);
            self.enter = now as f32;
            self.save();
        } else if self.flash.is_empty() {
            self.flash = "已在暂存架中";
        }
        self.until = now + 1.5;
    }
    fn remember(&mut self, item: clips::Clip) {
        self.clips
            .retain(|c| c.fmt != item.fmt || c.data != item.data);
        self.clips.insert(0, item);
        let mut size = 0;
        let mut pics = 0;
        self.clips.truncate(20);
        self.clips.retain(|c| {
            let image = usize::from(!c.thumb.is_empty());
            if pics + image > 8 || size + c.data.len() > 64 * 1024 * 1024 {
                return false;
            }
            size += c.data.len();
            pics += image;
            true
        });
        self.scroll[0] = 0;
    }
    pub fn poll(&mut self, now: f64, pos: &Placement, flags: [bool; 2]) -> bool {
        let mut dirty = false;
        if !self.flash.is_empty() && now > self.until {
            self.flash = "";
            dirty = true;
        }
        let screen = format!("显示器 {} / {}", pos.index + 1, pos.screens.len().max(1));
        if screen != self.screen {
            self.screen = screen;
            dirty = true
        }
        self.toggles = [flags[0], flags[1], self.enabled];
        self.previews.retain(|rx| {
            loop {
                match rx.try_recv() {
                    Ok((path, folder, thumb)) => {
                        if let Some(f) = self.files.iter_mut().find(|f| f.path == path) {
                            f.folder = folder;
                            f.thumb = thumb;
                            dirty = true;
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => return false,
                    Err(_) => return true,
                }
            }
        });
        if self.enabled {
            if let Some(rx) = &self.pending {
                match rx.try_recv() {
                    Ok(value) => {
                        self.pending = None;
                        if let Some(item) = value {
                            self.hint = if !item.thumb.is_empty() {
                                self.prefs.image_hint.then_some("图片已复制")
                            } else if !item.files.is_empty() {
                                self.prefs.clip_hint.then_some("文件已复制")
                            } else {
                                self.prefs.clip_hint.then_some("文字已复制")
                            };
                            self.remember(item);
                            self.enter = now as f32;
                            dirty = true;
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                    Err(_) => {}
                }
            }
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq != self.seq && self.pending.is_none() {
                self.seq = seq;
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(clips::read(seq));
                });
            }
        }
        dirty
    }
    pub fn wheel(&mut self, m: Mode, down: bool) -> bool {
        let (i, max) = match m {
            Shelf => (1, self.files.len().saturating_sub(4)),
            Clipboard => (0, self.clips.len().saturating_sub(3)),
            Everything | Obsidian => {
                self.library.step(down);
                return true;
            }
            More | Agents => return true,
            Preferences | Find | Monitor | Interaction => return true,
            _ => return false,
        };
        self.scroll[i] = if down {
            (self.scroll[i] + 1).min(max)
        } else {
            self.scroll[i].saturating_sub(1)
        };
        self.last = None;
        true
    }
    pub fn hit(m: Mode, x: f32, y: f32) -> Option<usize> {
        if !(23. ..277.).contains(&x) {
            return None;
        }
        if m == Agents {
            return crate::approval::hit(x, y);
        }
        let col = |n| ((x - 23.) / (254. / n as f32)) as usize;
        match m {
            Everything | Obsidian if (62. ..202.).contains(&y) => Some(((y - 62.) / 35.) as usize),
            More if (33. ..258.).contains(&y) => {
                let dx = x - 23.;
                let dy = y - 33.;
                (dx % 64.5 < 60. && dy % 45. < 41.)
                    .then_some((dx / 64.5) as usize + 4 * (dy / 45.) as usize)
            }
            Interaction | Preferences if (31. ..147.).contains(&y) => {
                Some(((y - 31.) / 29.) as usize)
            }
            Shelf if (43. ..135.).contains(&y) => Some(col(4)),
            Clipboard if (33. ..147.).contains(&y) => Some(((y - 33.) / 38.) as usize),
            _ => None,
        }
    }
    pub fn animate(&mut self, m: Mode, x: f32, y: f32, dt: f32, snap: bool) -> bool {
        self.hover = Self::hit(m, x, y);
        let mut active = matches!(m, Everything | Obsidian) && self.library.animate(dt, snap);
        let mut tick = |state: &mut (f32, f32), goal: bool| {
            let target = u8::from(goal) as f32;
            if snap || ((state.0 - target).abs() < 0.003 && state.1.abs() < 0.05) {
                *state = (target, 0.);
            } else {
                *state = spring(state.0, state.1, target, 35., 0.79, dt);
                active = true;
            }
        };
        for (i, s) in self.glow.iter_mut().enumerate() {
            tick(s, self.hover == Some(i));
        }
        for (s, b) in self
            .knobs
            .iter_mut()
            .zip(self.toggles.into_iter().chain(self.options))
        {
            tick(s, b);
        }
        active
    }
    fn drag_paths(&self, mode: Mode, x: f32, y: f32) -> Option<(Vec<PathBuf>, bool)> {
        let i = Self::hit(mode, x, y)?;
        match mode {
            Shelf if (x - 54.75 - 63.5 * i as f32 - 20.).hypot(y - 54.) >= 10. => Some((
                vec![self.files.get(i + self.scroll[1])?.path.clone()],
                false,
            )),
            Clipboard if x < 222. => {
                let clip = self.clips.get(i + self.scroll[0])?;
                Some((clip.export(std::env::temp_dir())?, clip.fmt != clips::FILES))
            }
            _ => None,
        }
    }
    pub fn drag(&self, mode: Mode, h: HWND, x: f32, y: f32) -> bool {
        let Some((paths, temporary)) = self.drag_paths(mode, x, y) else {
            return false;
        };
        let started = if let Ok(data) = selection(&paths) {
            unsafe {
                let _ = ReleaseCapture();
                let _ = SHDoDragDrop(Some(h), &data, None, DROPEFFECT_COPY);
            }
            true
        } else {
            false
        };
        if temporary {
            let _ = std::fs::remove_file(&paths[0]);
        }
        started
    }
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        self.seq = unsafe { GetClipboardSequenceNumber() };
        self.clips.clear();
        self.pending = None;
        self.scroll[0] = 0;
    }
    pub fn click(
        a: &mut App,
        h: HWND,
        pos: &mut Placement,
        p: &mut plugins::Plugins,
        x: f32,
        y: f32,
    ) -> bool {
        let m = a.motion.target;
        let now = a.wall();
        let hit = Self::hit(m, x, y);
        let t = &mut a.data.tools;
        let head = (10. ..32.).contains(&y);
        let mut save = 0;
        t.until = now + 1.4;
        match m {
            AgentLive => a.set(Agents),
            Agents if (31. ..59.).contains(&y) && (20. ..280.).contains(&x) => {
                t.agent.select(if x < 102. {
                    0
                } else if x < 185. {
                    1
                } else {
                    2
                });
                a.dirty = true;
            }
            Agents
                if t.agent.shown == 1
                    && t.approval.current.is_some()
                    && (146. ..204.).contains(&y) =>
            {
                if let Some(code) = hit {
                    t.approval.choose(code as u8);
                    a.dirty = true;
                }
            }
            Agents if head && x > 239. => {
                t.window = Some(22);
                a.set(a.home);
            }
            More if head && x > 196. => {
                t.window = Some(if x > 245. { 0 } else { 3 });
                a.set(a.home);
            }
            More => {
                let id = hit.and_then(|i| t.more_items().nth(i));
                if let Some(id) = id {
                    tabs::activate(a, id)
                } else {
                    return false;
                }
            }
            Everything | Obsidian if head && x < 48. => a.set(More),
            Everything | Obsidian => t.library.click(x, y),
            Find if head && x < 69. => a.set(More),
            Find => return t.search.click(h, x, y, !p.desktop.no_cursor),
            Monitor if head && x < 70. => a.set(More),
            Monitor if y > 25. => return true,
            Preferences if head && x > 206. => a.set(Interaction),
            Interaction if head && (x < 69. || x > 200.) => a.set(Preferences),
            Interaction => match hit {
                Some(0) => {
                    let id = match p.delay {
                        0 => 57,
                        250 => 58,
                        _ => 56,
                    };
                    if p.action(id, h, POINT::default(), a).is_err() {
                        a.data.tools.flash = "未保存";
                    }
                }
                Some(1) => {
                    if p.action(55, h, POINT::default(), a).is_err() {
                        a.data.tools.flash = "未保存";
                    }
                }
                Some(2) => {
                    p.desktop.no_cursor ^= true;
                    save = 96;
                }
                Some(3) => {
                    p.desktop.load_alerts ^= true;
                    save = 96;
                }
                _ => return false,
            },
            Preferences if head && x < 65. => a.set(More),
            Preferences => match hit {
                Some(0) => {
                    if choose_screen(h, pos).is_err() {
                        t.flash = "无法切换显示器";
                    }
                }
                Some(i @ 1..=2) => {
                    save = if i == 1 { 18 } else { 13 };
                    a.command(save);
                }
                Some(3) => {
                    t.toggle();
                    save = 96;
                }
                _ => return false,
            },
            Shelf if head && (243. ..278.).contains(&x) => {
                t.files.clear();
                t.save();
            }
            Shelf if head && (208. ..240.).contains(&x) => {
                let paths = pick(h);
                t.add(paths, now);
            }
            Shelf => {
                let Some(i) = hit else { return false };
                let n = t.scroll[1] + i;
                if let Some(file) = t.files.get(n) {
                    if (x - 54.75 - 63.5 * i as f32 - 20.).hypot(y - 54.) < 10. {
                        t.files.remove(n);
                        t.save();
                    } else if t.last.is_some_and(|(k, ts)| {
                        k == n && now - ts < (unsafe { GetDoubleClickTime() } as f64 / 1000.)
                    }) {
                        t.last = None;
                        let path = HSTRING::from(file.path.as_os_str());
                        if unsafe {
                            ShellExecuteW(None, w!("open"), &path, None, None, SW_SHOWNORMAL)
                        }
                        .0 as isize
                            <= 32
                        {
                            t.flash = "无法打开文件";
                        }
                    } else {
                        t.last = Some((n, now));
                    }
                } else if t.files.is_empty() {
                    t.add(pick(h), now);
                } else {
                    return false;
                }
            }
            Clipboard if !t.enabled && (88. ..123.).contains(&y) && (83. ..217.).contains(&x) => {
                t.toggle();
                save = 96;
            }
            Clipboard if head && (241. ..278.).contains(&x) => {
                t.clips.clear();
                t.scroll[0] = 0;
                t.pending = None;
                t.seq = unsafe { GetClipboardSequenceNumber() };
            }
            Clipboard => {
                let Some(i) = hit else { return false };
                let n = i + t.scroll[0];
                let Some(c) = t.clips.get(n) else {
                    return false;
                };
                if x >= 251. {
                    t.clips.remove(n);
                    t.scroll[0] = t.scroll[0].min(t.clips.len().saturating_sub(3));
                } else if x >= 222. && c.fmt != clips::TEXT {
                    if let Some(paths) = c.keep() {
                        t.add(paths, now);
                        a.set(Shelf);
                    } else {
                        t.flash = "暂存失败";
                    }
                } else if c.copy(h).is_ok() {
                    t.seq = unsafe { GetClipboardSequenceNumber() };
                    t.flash = "已复制";
                } else {
                    t.flash = "剪贴板被占用";
                }
            }
            _ => return false,
        }
        if save != 0 {
            p.desktop.clipboard = a.data.tools.enabled;
            if p.desktop.action(a, save).is_err() {
                a.data.tools.flash = "设置保存失败";
            }
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_and_shelf_roundtrip() {
        let dir = daily::root();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("测试文件.txt");
        std::fs::write(&path, "sample").unwrap();
        let mut a = App::new();
        let mut p = plugins::Plugins::load(true);
        let mut pos = Placement::new(true);
        let mut click =
            |a: &mut App, x, y| Tools::click(a, HWND::default(), &mut pos, &mut p, x, y);
        a.set(More);
        assert!(click(&mut a, 260., 17.));
        assert_eq!(a.data.tools.window, Some(0));
        a.set(Preferences);
        assert!(click(&mut a, 241., 74.));
        let mut b = App::new();
        let d = desktop::Desktop::load(&mut b);
        assert!(!b.collapse_on_leave && !d.clipboard);
        assert!(click(&mut a, 240., 17.));
        assert_eq!(a.motion.target, Interaction);
        assert!(click(&mut a, 248., 101.));
        assert!(click(&mut a, 249., 133.));
        let loaded = desktop::Desktop::load(&mut b);
        assert!(loaded.no_cursor && loaded.load_alerts);
        for (x, expected) in [(55., Find), (115., Monitor)] {
            a.set(More);
            assert!(click(&mut a, x, 58.));
            assert_eq!(a.motion.target, expected);
            assert!(!a.data.tools.search.active());
            assert!(click(&mut a, 33., 17.));
            assert_eq!(a.motion.target, More);
        }
        a.set(Shelf);
        a.data.tools.add(vec![path.clone(), path.clone()], 0.);
        let read = || {
            serde_json::from_slice::<Vec<PathBuf>>(&std::fs::read(dir.join("shelf.json")).unwrap())
                .unwrap()
        };
        assert_eq!(read(), vec![path.clone()]);
        unsafe {
            OleInitialize(None).unwrap();
        }
        assert!(object(&path).is_ok());
        assert!(selection(&[path.clone(), dir.join("shelf.json")]).is_ok());
        assert!(a.data.tools.drag_paths(Shelf, 75., 54.).is_none());
        assert_eq!(
            a.data.tools.drag_paths(Shelf, 55., 77.),
            Some((vec![path.clone()], false))
        );
        unsafe {
            windows::Win32::System::Ole::OleUninitialize();
        }
        assert!(click(&mut a, 75., 54.));
        assert!(read().is_empty());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "sample");
    }
    #[test]
    fn image_limit_keeps_older_text() {
        let mut t = Tools::default();
        for i in 0..10u8 {
            let mut item = clips::Clip::parse(clips::TEXT, vec![65 + i, 0], vec![]).unwrap();
            if i > 0 {
                item.thumb = vec![1];
            }
            t.remember(item);
        }
        assert_eq!(t.clips.len(), 9);
        assert_eq!(t.clips.last().unwrap().title, "A");
    }
    #[test]
    fn history_bounded_and_cleared() {
        let mut t = Tools::default();
        for i in (0..32).chain([31]) {
            t.remember(
                clips::Clip::parse(
                    clips::TEXT,
                    format!("记录{i}")
                        .encode_utf16()
                        .flat_map(u16::to_le_bytes)
                        .collect(),
                    vec![],
                )
                .unwrap(),
            );
        }
        assert_eq!(t.clips.len(), 20);
        assert!(t.drag_paths(Clipboard, 55., 52.).is_none());
        let files = vec![PathBuf::from("a.png"), PathBuf::from("b.png")];
        t.clips[2] = clips::Clip::parse(clips::FILES, vec![], files.clone()).unwrap();
        assert!(t.drag_paths(Clipboard, 235., 128.).is_none());
        assert_eq!(t.drag_paths(Clipboard, 85., 128.), Some((files, false)));
        assert_eq!(t.clips[1].title, "记录30");
        for _ in 0..24 {
            assert!(t.wheel(Clipboard, true));
        }
        assert_eq!(t.scroll[0], 17);
        t.enabled = true;
        t.toggle();
        assert!(t.clips.is_empty() && !t.enabled);
    }
    #[test]
    fn actual_monitor_list_has_primary() {
        let screens = placement::displays();
        assert!(screens[0].primary && !screens[0].id.is_empty());
    }
}
