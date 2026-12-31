use super::*;
use crate::distribution as dist;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
pub const NAV: [(&str, f32, usize); 7] = [
    ("通用", 91., 12),
    ("交互与提醒", 129., 13),
    ("顶栏", 238., 11),
    ("插件商店", 276., 10),
    ("关于与更新", 587., 15),
    ("显示与声音", 314., 1),
    ("组件", 200., 12),
];
pub const ROWS: [(&str, &str); 8] = [
    ("开机自启", "登录 Windows 时启动灵动岛"),
    ("自动更新", "启动时及每 6 小时检查一次，下次启动时应用"),
    ("移出后收起", "鼠标离开灵动岛后自动收起"),
    ("减少动态效果", "减弱弹簧回弹和页面切换动效"),
    ("顶部工具栏", "展开后，在顶部横向移动鼠标显示"),
    ("查找时移动指针", "选中搜索结果时，将指针移到匹配位置"),
    ("高负载提醒", "系统负载持续偏高时提醒"),
    ("剪贴板历史", "仅在本次运行中保留记录"),
];
#[derive(Clone, Default, PartialEq)]
pub struct Snapshot {
    pub flags: [bool; 8],
    pub order: [usize; 8],
    pub delay: i32,
    pub status: String,
    pub busy: bool,
    pub water: u32,
    pub no_timer: bool,
    pub screen: usize,
    pub count: usize,
    pub dock: Dock,
    pub extra: [bool; 3],
    pub prefs: options::Options,
    pub daily: options::DailyState,
    pub masked: bool,
}
enum Cmd {
    Toggle(usize),
    Check,
    Done(String),
    Card(notices::Card),
    Replace(usize, usize),
    Installed([bool; 4]),
    Reset,
    Swap(usize, usize),
}
enum Event {
    Sync(Box<Snapshot>),
    Show(usize),
}
pub struct Hub {
    field: Option<(usize, Receiver<Option<String>>)>,
    tx: Sender<Cmd>,
    rx: Receiver<Cmd>,
    ui: Option<Sender<Event>>,
    last: Snapshot,
    next: Instant,
}
impl Hub {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut last = Snapshot::default();
        last.flags[0] = dist::startup(None).unwrap_or(false);
        last.flags[1] = dist::automatic();
        Self {
            tx,
            rx,
            ui: None,
            field: None,
            last,
            next: Instant::now() + Duration::from_secs(4),
        }
    }
    pub fn launch(&self, i: usize) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let card = dist::launch(i).unwrap_or_else(|_| notices::Card {
                source: dist::NAMES[i].into(),
                title: "启动失败".into(),
                body: "请在插件商店重新安装".into(),
                app_id: String::new(),
                logo: None,
                count: 1,
            });
            let _ = tx.send(Cmd::Card(card));
        });
    }
    pub fn poll(
        &mut self,
        h: HWND,
        a: &mut App,
        p: &mut plugins::Plugins,
        pos: &mut Placement,
        feed: &mut notices::Feed,
    ) {
        let prev = self.last.clone();
        if let Some((id, rx)) = &self.field
            && let Ok(value) = rx.try_recv()
        {
            if let Some(value) = value {
                let o = &mut a.data.tools.prefs;
                if o.save_field(*id, value).is_err() {
                    self.last.status = "保存失败，请检查设置目录".into();
                } else {
                    self.last.status.clear();
                }
            }
            self.field = None;
        }
        if let Some(i) = a.data.tools.launch.take() {
            self.launch(i);
        }
        if Instant::now() >= self.next {
            self.next = Instant::now() + Duration::from_secs(21600);
            if self.last.flags[1] {
                let _ = self.tx.send(Cmd::Check);
            }
        }
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                Cmd::Done(s) => {
                    self.last.status = s;
                    self.last.busy = false;
                }
                Cmd::Check if !self.last.busy => {
                    let tx = self.tx.clone();
                    self.last.busy = true;
                    self.last.status = "正在验证更新…".into();
                    std::thread::spawn(move || {
                        let _ = tx.send(Cmd::Done(dist::check_status()));
                    });
                }
                Cmd::Check => (),
                Cmd::Card(c) => {
                    a.manual();
                    a.set(a.home);
                    a.notices.push(a.wall(), c);
                }
                Cmd::Installed(_) | Cmd::Reset | Cmd::Replace(..) | Cmd::Swap(..) => {
                    let mut next = a.data.order;
                    match cmd {
                        Cmd::Installed(list) => {
                            a.data.tools.installed = list;
                            next = tabs::normalize(next, list);
                        }
                        Cmd::Replace(slot, id) if tabs::available(id, a.data.tools.installed) => {
                            tabs::replace(&mut next, slot, id)
                        }
                        Cmd::Swap(i, j) => next.swap(i, j),
                        Cmd::Reset => next = tabs::DEFAULT,
                        _ => (),
                    }
                    if next != a.data.order {
                        if tabs::save(next).is_ok() {
                            a.data.order = next;
                            self.last.status.clear();
                        } else {
                            if matches!(cmd, Cmd::Installed(_)) {
                                a.data.order = next;
                            }
                            self.last.status = "顶栏保存失败，请检查配置目录".into();
                            if let Some(tx) = &self.ui {
                                let _ = tx.send(Event::Sync(Box::new(self.last.clone())));
                            }
                        }
                    }
                    a.dirty = true;
                }
                Cmd::Toggle(i @ 74..=78) => {
                    if self.field.is_none() {
                        self.field = Some((
                            i,
                            editor::field(i, a.data.tools.prefs.fields[i - 74].clone()),
                        ));
                    }
                }
                Cmd::Toggle(i) => {
                    let d = &mut p.desktop;
                    let ok = match i {
                        20..=36 | 50..=70 | 79..=86 => a.data.tools.prefs.change(i).is_ok(),
                        40..=47 | 71..=73 => a.data.daily.change_module(i).is_ok(),
                        48 => {
                            feed.privacy();
                            a.clear_notices();
                            true
                        }
                        0 => dist::startup(Some(!self.last.flags[0]))
                            .map(|v| self.last.flags[0] = v)
                            .is_ok(),
                        1 => dist::auto(!self.last.flags[1])
                            .map(|_| {
                                self.last.flags[1] ^= true;
                                if self.last.flags[1] {
                                    self.next = Instant::now();
                                }
                            })
                            .is_ok(),
                        10 => pos
                            .choose((pos.index + 1) % pos.screens.len().max(1))
                            .is_ok(),
                        11..=13 => {
                            pos.reset([Dock::Auto, Dock::Edge, Dock::Below][i - 11]);
                            true
                        }
                        14 | 15 => p
                            .action(if i == 14 { 54 } else { 53 }, h, POINT::default(), a)
                            .is_ok(),
                        16 => {
                            d.show_load ^= true;
                            d.action(a, 96).is_ok()
                        }
                        4 => p.action(55, h, POINT::default(), a).is_ok(),
                        8 => p
                            .action(
                                match p.delay {
                                    0 => 57,
                                    250 => 58,
                                    _ => 56,
                                },
                                h,
                                POINT::default(),
                                a,
                            )
                            .is_ok(),
                        9 => d
                            .action(
                                a,
                                match d.minutes {
                                    0 => 91,
                                    30 => 92,
                                    45 => 93,
                                    60 => 94,
                                    _ => 90,
                                },
                            )
                            .is_ok(),
                        _ => {
                            match i {
                                2 => a.command(18),
                                3 => a.command(13),
                                5 => d.no_cursor ^= true,
                                6 => d.load_alerts ^= true,
                                7 => {
                                    a.data.tools.toggle();
                                    d.clipboard = a.data.tools.enabled;
                                }
                                _ => (),
                            }
                            d.action(a, 96).is_ok()
                        }
                    };
                    if !ok {
                        self.last.status = "未能保存，请检查权限或其他版本的自启项".into();
                    }
                }
            }
        }
        self.last.flags[2..].copy_from_slice(&[
            a.collapse_on_leave,
            a.reduced,
            p.tabs,
            !p.desktop.no_cursor,
            p.desktop.load_alerts,
            a.data.tools.enabled,
        ]);
        self.last.order = a.data.order;
        self.last.no_timer = a.data.no_timer;
        a.data.tools.no_timer = a.data.no_timer;
        self.last.water = p.desktop.minutes;
        self.last.prefs = a.data.tools.prefs.clone();
        self.last.masked = feed.masked;
        let d = &a.data.daily.prefs;
        self.last.daily = options::DailyState {
            flags: [d.auto_rest, d.auto_work, d.sound, d.remind, d.course_on],
            length: d.lengths[0],
            rests: [d.lengths[1], d.lengths[2], d.every],
            lead: d.lead,
            pace: d.pace,
        };
        self.last.screen = pos.index + 1;
        self.last.count = pos.screens.len();
        self.last.dock = pos.dock;
        self.last.extra = [p.compact, p.sound, p.desktop.show_load];
        self.last.delay = p.delay;
        let show = a.data.tools.window.take();
        if show.is_some() {
            self.last.flags[0] = dist::startup(None).unwrap_or(false);
        }
        if prev != self.last
            && let Some(tx) = &self.ui
        {
            let _ = tx.send(Event::Sync(Box::new(self.last.clone())));
        }
        if let Some(page) = show {
            if self
                .ui
                .as_ref()
                .is_some_and(|tx| tx.send(Event::Show(page)).is_ok())
            {
                return;
            }
            let (tx, rx) = mpsc::channel();
            self.ui = Some(tx);
            let cmd = self.tx.clone();
            let state = self.last.clone();
            std::thread::spawn(move || {
                if let Err(e) = window(page, state, cmd, rx, false) {
                    let _ = std::fs::write(daily::root().join("settings-error.txt"), e.to_string());
                }
            });
        }
    }
}
pub struct View {
    pub snap: Snapshot,
    pub page: usize,
    pub detail: Option<usize>,
    pub detail_switches: [(f32, f32); 10],
    pub selected: (f32, f32),
    pub segment: (f32, f32),
    pub rows: [(f32, f32); 19],
    pub picker: Option<usize>,
    pub knobs: [(f32, f32); 3],
    grab: f32,
    drag_y: f32,
    pub moving: bool,
    pub progress: f32,
    pub switches: [(f32, f32); 8],
    pub installed: [bool; 4],
    pub filter: bool,
    pub hover: usize,
    pub down: usize,
    pub glow: [f32; 228],
    pub message: String,
    pub running: bool,
}
impl View {
    fn new(page: usize, snap: Snapshot) -> Self {
        let detail = page.checked_sub(6).filter(|_| page > 6);
        let page = page.min(6);
        Self {
            detail,
            detail_switches: Default::default(),
            page,
            selected: (NAV[page].1, 0.),
            segment: (0., 0.),
            picker: None,
            knobs: snap.extra.map(|x| (x as u8 as f32, 0.)),
            rows: std::array::from_fn(|i| {
                (
                    snap.order.iter().position(|&id| id == i).unwrap_or(0) as f32,
                    0.,
                )
            }),
            grab: 0.,
            drag_y: 0.,
            moving: false,
            progress: 1.,
            switches: snap.flags.map(|b| (b as u8 as f32, 0.)),
            snap,
            installed: std::array::from_fn(dist::installed),
            filter: false,
            hover: 63,
            down: 63,
            glow: [0.; 228],
            message: String::new(),
            running: false,
        }
    }
    fn show(&mut self, page: usize) {
        let detail = page.checked_sub(6).filter(|_| page > 6);
        let page = page.min(6);
        if self.page != page || self.picker.is_some() || self.detail != detail {
            self.detail = detail;
            self.picker = None;
            self.progress = 0.;
            self.page = page;
            self.message.clear();
            self.hover = 63;
            self.down = 63;
            self.filter = false;
        }
    }
    pub fn modules(&self) -> impl Iterator<Item = usize> + '_ {
        [
            0, 16, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 7, 17, 18, 19, 20, 12, 13, 14, 15, 21, 22,
        ]
        .into_iter()
        .filter(|&i| !(12..16).contains(&i) || self.installed[i - 12])
    }
    pub fn choices(&self) -> impl Iterator<Item = usize> + '_ {
        (0..19).filter(|&i| {
            i != 7 && tabs::available(i, self.installed) && !(i == 1 && self.snap.no_timer)
        })
    }
    pub fn cards(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..4)
            .filter(|&i| !self.filter || self.installed[i])
            .enumerate()
    }
    fn hit(&self, x: f32, y: f32) -> usize {
        if y < 40. {
            return if x > 814. {
                60
            } else if x > 768. {
                61
            } else {
                63
            };
        }
        if (10. ..202.).contains(&x) {
            return NAV.iter().position(|n| (n.1 - y).abs() < 18.).unwrap_or(63);
        }
        if !(248. ..824.).contains(&x) {
            return 63;
        }
        match self.page {
            6 if self.detail.is_some() => {
                if (110. ..151.).contains(&y) && x < 367. {
                    return 85;
                }
                if (170. ..570.).contains(&y) {
                    let row =
                        ((y - 170.) / if self.detail == Some(2) { 40. } else { 54. }) as usize;
                    if row < options::rows(self.detail.unwrap_or_default(), &self.snap).len() {
                        return 116 + row;
                    }
                }
                63
            }
            6 if (119. ..575.).contains(&y) => self
                .modules()
                .nth(((y - 119.) / 38.) as usize * 2 + usize::from(x >= 536.))
                .map_or(63, |id| 88 + id),
            2 if self.picker.is_some() => {
                if (112. ..150.).contains(&y) && x < 345. {
                    return 51;
                }
                if (158. ..563.).contains(&y) {
                    let n = ((y - 158.) / 45.) as usize * 2 + usize::from(x >= 536.);
                    return self.choices().nth(n).map_or(63, |id| 64 + id);
                }
                63
            }
            2 if y > 65. && y < 104. && x >= 710. => 52,
            5 if self.snap.count > 1 && (130. ..203.).contains(&y) => 53,
            5 if (203. ..277.).contains(&y) && x >= 498. => {
                54 + (((x - 498.) / 102.) as usize).min(2)
            }
            5 if (300. ..516.).contains(&y) => 57 + ((y - 300.) / 72.) as usize,
            0 | 1 if (130. ..418.).contains(&y) => 10 + 4 * self.page + ((y - 130.) / 72.) as usize,
            0 if (446. ..504.).contains(&y) => 20,
            1 if (440. ..556.).contains(&y) => 18 + ((y - 440.) / 58.) as usize,
            2 if (154. ..554.).contains(&y) => 30 + ((y - 154.) / 50.) as usize,
            3 => {
                if (122. ..156.).contains(&y) && x < 428. {
                    return if x < 337. { 40 } else { 41 };
                }
                for (n, i) in self.cards() {
                    let (u, v) = card(n);
                    if (v + 105. ..v + 141.).contains(&y) {
                        if (u + 188. ..u + 264.).contains(&x) {
                            return 42 + i;
                        }
                        if self.installed[i] && (u + 12. ..u + 84.).contains(&x) {
                            return 46 + i;
                        }
                    }
                }
                63
            }
            4 if (230. ..282.).contains(&y) && x >= 692. => 50,
            4 if (310. ..376.).contains(&y) => 11,
            _ => 63,
        }
    }
    fn step(&mut self, dt: f32) {
        let reduce = self.snap.flags[3];
        let dt = if reduce { 1. } else { dt };
        self.progress = (self.progress + dt / 0.235).min(1.);
        let advance = |s: (f32, f32), goal: f32| {
            if reduce {
                (goal, 0.)
            } else {
                spring(s.0, s.1, goal, 32., 0.87, dt)
            }
        };
        self.selected = advance(self.selected, NAV[self.page].1);
        if let Some(id) = self.detail {
            for (j, (_, _, flag, _)) in options::rows(id, &self.snap).into_iter().enumerate() {
                let goal = flag.unwrap_or(false) as u8 as f32;
                self.detail_switches[j] = if self.progress < 0.17 {
                    (goal, 0.)
                } else {
                    advance(self.detail_switches[j], goal)
                };
            }
        }
        for (s, b) in self.knobs.iter_mut().zip(self.snap.extra) {
            *s = advance(*s, b as u8 as f32);
        }
        self.segment = advance(self.segment, self.filter as u8 as f32);
        for (slot, &id) in self.snap.order.iter().enumerate() {
            let drag = self.moving && (30..37).contains(&self.down);
            let goal = if drag && self.down == 30 + slot {
                self.drag_y
            } else if drag && self.hover == 30 + slot && slot < 7 {
                (self.down - 30) as f32
            } else {
                slot as f32
            };
            self.rows[id] = if drag && self.down == 30 + slot {
                (goal, 0.)
            } else {
                advance(self.rows[id], goal)
            };
        }
        for (s, &b) in self.switches.iter_mut().zip(&self.snap.flags) {
            *s = advance(*s, b as u8 as f32)
        }
        for (i, v) in self.glow.iter_mut().enumerate() {
            *v += ((self.hover == i) as u8 as f32 - *v) * (1. - (-23. * dt).exp());
        }
    }
    fn click(&mut self, id: usize, cmd: &Sender<Cmd>, done: &Sender<Option<notices::Card>>) {
        self.message.clear();
        let action = match id {
            0..=6 => {
                self.show(id);
                return;
            }
            85 => {
                self.show(6);
                return;
            }
            88..=110 => {
                self.detail = Some(id - 88);
                self.progress = 0.;
                return;
            }
            116..=125 => {
                let Some(detail) = self.detail else { return };
                let rows = options::rows(detail, &self.snap);
                let Some(row) = rows.get(id - 116) else {
                    return;
                };
                Cmd::Toggle(row.1)
            }
            10..=19 => Cmd::Toggle(id - 10),
            20 => {
                self.show(5);
                return;
            }
            30..=36 => {
                self.picker = Some(id - 30);
                self.progress = 0.;
                return;
            }
            37 => {
                return;
            }
            51 => {
                self.show(2);
                return;
            }
            52 => Cmd::Reset,
            53..=59 => Cmd::Toggle(id - 43),
            64..=82 => {
                let Some(slot) = self.picker else { return };
                let item = id - 64;
                if !self.snap.order.contains(&item) {
                    self.rows[item] = (slot as f32, 0.);
                }
                self.show(2);
                Cmd::Replace(slot, item)
            }

            40 | 41 => {
                if self.filter != (id == 41) {
                    self.filter = id == 41;
                    self.progress = 0.;
                }
                return;
            }
            42..=45 if !self.running => {
                let i = id - 42;
                let set = !self.installed[i];
                self.message = if dist::install(i, set).is_ok() {
                    format!("{} 已{}", dist::NAMES[i], if set { "安装" } else { "卸载" })
                } else {
                    "操作失败，请检查文件权限".into()
                };
                self.installed[i] = dist::installed(i);
                let _ = cmd.send(Cmd::Installed(self.installed));
                return;
            }
            46..=49 if !self.running => {
                let tx = done.clone();
                self.running = true;
                std::thread::spawn(move || {
                    let _ = tx.send(dist::launch(id - 46).ok());
                });
                return;
            }
            50 => Cmd::Check,
            _ => return,
        };
        let _ = cmd.send(action);
    }
}
pub fn card(n: usize) -> (f32, f32) {
    (248. + 294. * (n % 2) as f32, 174. + 168. * (n / 2) as f32)
}
const CLASS_NAME: PCWSTR = w!("IslandMotion.Settings");
unsafe extern "system" fn settings_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_CLOSE {
            let _ = DestroyWindow(h);
            return LRESULT(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}
pub fn capture() -> Result<()> {
    let (cmd, _) = mpsc::channel();
    let (_, rx) = mpsc::channel();
    window(
        0,
        Snapshot {
            flags: [false, false, true, false, true, true, false, false],
            order: [0, 1, 2, 3, 4, 5, 6, 7],
            screen: 1,
            count: 1,
            extra: [true, true, false],
            daily: options::DailyState {
                length: 25,
                rests: [5, 15, 4],
                flags: [true, false, true, true, true],
                ..Default::default()
            },
            ..Default::default()
        },
        cmd,
        rx,
        true,
    )
}
fn window(
    page: usize,
    snap: Snapshot,
    cmd: Sender<Cmd>,
    rx: Receiver<Event>,
    capture: bool,
) -> Result<()> {
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None)?;
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let wc = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS_NAME,
            lpfnWndProc: Some(settings_proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let mut work = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
        let (w, h) = (work.right - work.left, work.bottom - work.top);
        let scale = if capture {
            1.
        } else {
            (GetDpiForSystem() as f32 / 96.)
                .min(w as f32 / 880.)
                .min(h as f32 / 640.)
        };
        let (width, height) = ((860. * scale).round() as i32, (620. * scale).round() as i32);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            CLASS_NAME,
            w!("Island Motion · 设置"),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            work.left + (w - width) / 2,
            work.top + (h - height) / 2,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )?;
        let mut gfx = Renderer::sized(hwnd, scale, 860., 620.)?;
        let mut v = View::new(page, snap);
        if capture {
            v.installed = [true; 4];
            for i in 0..5 {
                v.show(i);
                v.step(1.);
                gfx.settings_page(&v)?;
                std::fs::write(format!("target/settings{i}.bgra"), gfx.capture()?)?;
            }
            v.show(6);
            v.step(1.);
            gfx.settings_page(&v)?;
            std::fs::write("target/modules.bgra", gfx.capture()?)?;
            {
                for (page, name) in [
                    (8, "focus49"),
                    (11, "clipboard49"),
                    (28, "obs49"),
                    (22, "agent49"),
                ] {
                    v.show(page);
                    v.step(1.);
                    gfx.settings_page(&v)?;
                    std::fs::write(format!("target/{name}.bgra"), gfx.capture()?)?;
                }
                let (page, name) = (24, "water");
                v.show(page);
                v.step(1.);
                gfx.settings_page(&v)?;
                std::fs::write(format!("target/{name}.bgra"), gfx.capture()?)?;
            }
            v.show(22);
            v.step(1.);
            gfx.settings_page(&v)?;
            std::fs::write("target/ai-options.bgra", gfx.capture()?)?;
            v.show(5);
            v.step(1.);
            gfx.settings_page(&v)?;
            std::fs::write("target/settings5.bgra", gfx.capture()?)?;
            v.show(2);
            v.picker = Some(0);
            v.step(1.);
            gfx.settings_page(&v)?;
            std::fs::write("target/settings6.bgra", gfx.capture()?)?;
            v.show(2);
            v.step(1.);
            gfx.settings_page(&v)?;
            v.show(3);
            for i in 0..18 {
                v.step(1. / 60.);
                gfx.settings_page(&v)?;
                std::fs::write(format!("target/slide{i:02}.bgra"), gfx.capture()?)?;
            }
            DestroyWindow(hwnd)?;
            return Ok(());
        }
        gfx.settings_page(&v)?;
        gfx.present(false)?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let (done, results) = mpsc::channel();
        let mut last = Instant::now();
        let mut active = last;
        while IsWindow(Some(hwnd)).as_bool() {
            while let Ok(event) = rx.try_recv() {
                match event {
                    Event::Sync(s) => v.snap = *s,
                    Event::Show(i) => {
                        v.show(i);
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
                active = Instant::now();
            }
            if let Ok(res) = results.try_recv() {
                v.running = false;
                if let Some(c) = res {
                    let _ = cmd.send(Cmd::Card(c));
                    let _ = ShowWindow(hwnd, SW_MINIMIZE);
                } else {
                    v.message = "插件校验或运行失败".into();
                }
                active = Instant::now();
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.hwnd == hwnd {
                    let (x, y) = client_point(msg.lParam, scale);
                    let id = v.hit(x, y);
                    match msg.message {
                        WM_MOUSEWHEEL if v.page == 6 && v.detail == Some(18) => {
                            let mut point = msg.pt;
                            if windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point)
                                .as_bool()
                            {
                                let row = v.hit(point.x as f32 / scale, point.y as f32 / scale);
                                if (118..=119).contains(&row) {
                                    let delta = (msg.wParam.0 >> 16) as i16;
                                    let key = if delta > 0 { 56 } else { 53 };
                                    let _ = cmd.send(Cmd::Toggle(key + row - 118));
                                    active = Instant::now();
                                }
                            }
                        }
                        WM_MOUSEMOVE => {
                            if (30..37).contains(&v.down) {
                                let origin = (v.down - 30) as f32;
                                let offset = (y - v.grab) / 50.;
                                v.moving |= offset.abs() > 0.08;
                                v.drag_y = (origin + offset).clamp(0., 6.);
                                active = Instant::now();
                            }
                            if id != v.hover {
                                v.hover = id;
                                active = Instant::now();
                            }
                        }
                        WM_LBUTTONDOWN => {
                            if y < 40. && x < 768. {
                                SendMessageW(
                                    hwnd,
                                    WM_NCLBUTTONDOWN,
                                    Some(WPARAM(HTCAPTION as usize)),
                                    Some(LPARAM(0)),
                                );
                            } else {
                                SetCapture(hwnd);
                                v.down = id;
                                v.grab = y;
                                v.moving = false;
                            }
                            active = Instant::now();
                        }
                        WM_LBUTTONUP => {
                            let old = std::mem::replace(&mut v.down, 63);
                            let moved = std::mem::take(&mut v.moving);
                            let _ = ReleaseCapture();
                            if (30..37).contains(&old) && (30..37).contains(&id) && old != id {
                                v.snap.order.swap(old - 30, id - 30);
                                let _ = cmd.send(Cmd::Swap(old - 30, id - 30));
                            } else if old == id && !moved {
                                match id {
                                    60 => {
                                        DestroyWindow(hwnd)?;
                                        return Ok(());
                                    }
                                    61 => {
                                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                                    }
                                    _ => v.click(id, &cmd, &done),
                                }
                            }
                            active = Instant::now();
                        }
                        WM_KEYDOWN if msg.wParam.0 == 27 && v.detail.is_some() => {
                            v.show(6);
                            active = Instant::now();
                        }
                        WM_KEYDOWN if msg.wParam.0 == 27 && v.picker.is_some() => {
                            v.show(2);
                            active = Instant::now();
                        }
                        WM_KEYDOWN if msg.wParam.0 == 27 => {
                            DestroyWindow(hwnd)?;
                            return Ok(());
                        }
                        WM_CAPTURECHANGED => {
                            v.down = 63;
                            v.moving = false;
                            active = Instant::now();
                        }
                        WM_PAINT | WM_SIZE => active = Instant::now(),
                        _ => (),
                    }
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !IsWindow(Some(hwnd)).as_bool() {
                break;
            }
            if active.elapsed().as_secs_f32() < 0.48 && !IsIconic(hwnd).as_bool() {
                let dt = last.elapsed().as_secs_f32();
                let dt = if dt > 0.08 { 1. / 120. } else { dt.min(0.034) };
                last = Instant::now();
                v.step(dt);
                gfx.settings_page(&v)?;
                gfx.present(false)?;
            } else {
                let _ = MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Needs a Windows DComp desktop"]
    fn launcher_grid_on_device() -> Result<()> {
        unsafe {
            OleInitialize(None)?;
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let name = w!("IslandMotion.LauncherTest");
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: name,
                lpfnWndProc: Some(settings_proc),
                ..Default::default()
            });
            let h = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                name,
                name,
                WS_POPUP,
                0,
                0,
                600,
                380,
                None,
                None,
                Some(instance),
                None,
            )?;
            let mut g = Renderer::new(h, 2.)?;
            let mut a = App::new();
            a.data.toolbar = 1.;
            g.render(Motion::new(Mode::Panel).frame(1.), &a.data)?;
            let pixels = g.capture()?;
            std::fs::write("target/toolbar46.bgra", &pixels)?;
            for (_, dx) in crate::tabs::layout(a.data.order, a.data.no_timer) {
                let x = ((CX + dx) * 2.) as usize;
                assert!(
                    (30..54).any(|y| (x - 12..x + 12).any(|i| pixels[(y * 600 + i) * 4] > 110)),
                    "missing toolbar icon at {dx}"
                );
            }
            a.data.toolbar = 0.;
            a.data.tools.installed = [true; 4];
            a.set(Mode::More);
            let mut p = plugins::Plugins::load(true);
            let mut pos = Placement::new(true);
            for count in [0, 4] {
                a.data.tools.installed = std::array::from_fn(|i| i < count);
                a.motion.resize_more(a.data.tools.height(), 0., true);
                g.render(a.motion.frame(1.), &a.data)?;
                std::fs::write(format!("target/grid{count}.bgra"), g.capture()?)?;
            }
            for i in 0..4 {
                assert!(tools::Tools::click(
                    &mut a,
                    h,
                    &mut pos,
                    &mut p,
                    53. + 64.5 * i as f32,
                    205.
                ));
                assert_eq!(a.data.tools.launch.take(), Some(i));
            }
            assert!(a.data.tools.wheel(Mode::More, false));
            assert_eq!(a.data.tools.more_items().count(), 18);
            for mode in [Mode::Everything, Mode::Obsidian] {
                let lib = &mut a.data.tools.library;
                lib.poll_fixture(mode);
                g.render(Motion::new(mode).frame(1.), &a.data)?;
                std::fs::write(format!("target/{mode:?}.bgra"), g.capture()?)?;
            }
            a.data.mix.open = true;
            a.data.mix.values = [Some(0.45), Some(0.72)];
            a.data.mix.start = -1.;
            g.render(Motion::new(Mode::Panel).frame(1.), &a.data)?;
            std::fs::write("target/mixer.bgra", g.capture()?)?;
            a.data.mix.open = false;
            a.data.tools.agent.select(1);
            a.data.tools.agent.change = 0.;
            a.data.tools.approval.current = Some(crate::approval::demo());
            a.data.tools.approval.since = -1.;
            a.data.daily.notes = vec![
                "- [ ] **设计** *交互* #灵感 #项目".into(),
                "🎧 [查看说明](https://example.org)  `cargo test`".into(),
                "- [x] 已完成 ~~旧方案~~".into(),
            ];
            a.data.tools.buds =
                crate::buds::parse(&[7, 14, 0, 20, 32, 32, 0x89, 0x46, 0, 0, 0, 0, 0, 0, 0, 0]);
            a.data.tools.buds_changed = -1.;
            for mode in [Mode::Memo, Mode::Agents, Mode::Status] {
                g.render(Motion::new(mode).frame(1.), &a.data)?;
                std::fs::write(format!("target/{mode:?}410.bgra"), g.capture()?)?;
                if mode == Mode::Memo {
                    assert!((40..225).any(|x| g.memo_link(&a.data, x as f32, 104.).is_some()));
                }
            }
            a.data.tools.approval.current = None;
            a.data.tools.agent = Default::default();
            a.data.card = notices::Card::sample(false);
            g.render(Motion::new(Mode::Notice).frame(1.), &a.data)?;
            std::fs::write("target/notice37.bgra", g.capture()?)?;
            a.data.tools.agent.now = chrono::Local::now().timestamp();
            a.data.tools.agent.data[0] = agents::Info {
                available: true,
                sessions: 3,
                busy: 1,
                since: a.data.tools.agent.now - 87,
                total: 85320,
                input: 79000,
                output: 6320,
                last: "处理中",
                limits: [Some(38), Some(22)],
                reset: [
                    Some(chrono::Local::now().timestamp() + 5400),
                    Some(chrono::Local::now().timestamp() + 345600),
                ],
                ..Default::default()
            };
            g.render(Motion::new(Mode::Agents).frame(1.), &a.data)?;
            std::fs::write("target/agent37.bgra", g.capture()?)?;
            a.data.track = 4;
            a.data.time = 5.;
            a.data.play_mix = 1.;
            a.data.bands = [0.3, 0.5, 0.8, 0.6, 0.72, 0.5, 0.3];
            g.render(Motion::new(Mode::Panel).frame(1.), &a.data)?;
            std::fs::write("target/apple44.bgra", g.capture()?)?;
            let mut music = App::new();
            music.data.track = 0;
            music.data.playing = false;
            music.data.play_mix = 1.;
            music.data.switch_start = -2.;
            let mut frames = std::fs::File::create("target/pause47.bgra")?;
            for i in 0..=15 {
                music.advance(i as f64 / 30.);
                g.render(Motion::new(Mode::Panel).frame(1.), &music.data)?;
                let pixels = g.capture()?;
                std::io::Write::write_all(&mut frames, &pixels)?;
            }
            assert!(music.data.play_mix.abs() < 0.01);
            drop(g);
            DestroyWindow(h)?;
        }
        Ok(())
    }
    #[test]
    fn ai_settings_open_directly() {
        let mut v = View::new(22, Snapshot::default());
        assert_eq!(v.page, 6);
        assert_eq!(v.detail, Some(16));
        v.show(6);
        assert_eq!(v.detail, None);
        v.show(22);
        assert_eq!(v.detail, Some(16));
    }
    #[test]
    fn modules_open_all_details() {
        let mut v = View::new(6, Snapshot::default());
        v.installed = [true; 4];
        let (tx, rx) = mpsc::channel();
        let (done, _) = mpsc::channel();
        let modules = v.modules().collect::<Vec<_>>();
        assert_eq!(modules.len(), 23);
        for (n, id) in modules.into_iter().enumerate() {
            let hit = v.hit(300. + 294. * (n % 2) as f32, 138. + 38. * (n / 2) as f32);
            v.click(hit, &tx, &done);
            assert_eq!(v.detail, Some(id));
            for (j, row) in options::rows(id, &v.snap).iter().enumerate() {
                v.click(
                    v.hit(
                        770.,
                        170. + (j as f32 + 0.5) * if id == 2 { 40. } else { 54. },
                    ),
                    &tx,
                    &done,
                );
                assert!(matches!(rx.try_recv(),Ok(Cmd::Toggle(k)) if k==row.1));
            }
            v.click(v.hit(270., 130.), &tx, &done);
            assert!(v.detail.is_none());
        }
    }
    #[test]
    fn choose_plugin_and_persist_selection() {
        let mut v = View::new(
            2,
            Snapshot {
                order: tabs::DEFAULT,
                ..Default::default()
            },
        );
        v.installed = [true; 4];
        let (tx, rx) = mpsc::channel();
        let (done, _) = mpsc::channel();
        v.click(v.hit(740., 179.), &tx, &done);
        assert_eq!(v.picker, Some(0));
        let id = v.hit(579., 427.);
        assert_eq!(id, 76);
        v.click(id, &tx, &done);
        assert!(v.picker.is_none());
        assert!(matches!(rx.try_recv(), Ok(Cmd::Replace(0, 12))));
        v.click(52, &tx, &done);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Reset)));
    }
    #[test]
    fn drag_preview_and_cancel() {
        let mut v = View::new(
            2,
            Snapshot {
                order: [0, 1, 2, 3, 4, 5, 6, 7],
                ..Default::default()
            },
        );
        v.down = 31;
        v.hover = 34;
        v.moving = true;
        v.drag_y = 4.1;
        v.step(0.5);
        assert_eq!(v.rows[1].0, 4.1);
        assert!((v.rows[4].0 - 1.).abs() < 0.01);
        assert_eq!(v.rows[7].0, 7.);
        v.moving = false;
        v.step(0.5);
        assert!((v.rows[1].0 - 1.).abs() < 0.01);
    }
    #[test]
    fn geometry() {
        let mut v = View::new(3, Snapshot::default());
        v.installed = [false, true, false, true];
        v.filter = true;
        assert_eq!(v.hit(451., 293.), 43);
        assert_eq!(v.hit(568., 293.), 49);
        assert_eq!(v.hit(480., 443.), 63);
        v.show(0);
        v.snap.flags[3] = true;
        v.step(0.001);
        assert_eq!(v.selected.0, 91.);
        assert_eq!(v.progress, 1.);
    }
}
