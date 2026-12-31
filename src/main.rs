#![windows_subsystem = "windows"]
mod agents;
mod app;
mod approval;
mod buds;
mod clips;
mod daily;
mod desktop;
mod distribution;
mod editor;
mod events;
mod find;
mod identity;
mod inline;
mod levels;
mod library;
mod liquid;
mod live;
mod media;
mod monitor;
mod motion;
mod notices;
mod obsidian;
mod options;
mod placement;
mod player;
mod plugins;
mod pointer;
mod screen;
mod settings;
mod spectrum;
mod tabs;
mod timer;
mod tools;
use placement::{Dock, Placement};
mod render;
use app::App;
use motion::*;
use render::{H, Renderer, W};
use std::time::Instant;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::Threading::*,
        System::{LibraryLoader::GetModuleHandleW, Ole::OleInitialize},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, Result, w},
};
const CLASS: PCWSTR = w!("IslandRust.MotionLab.Spring");
const TITLE: PCWSTR = w!("灵动岛 · Rust M4 预览");
static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            id if id != 0 && TASKBAR.get() == Some(&id) => {
                let _ = PostMessageW(Some(hwnd), WM_APP + 27, WPARAM(0), LPARAM(0));
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_SETCURSOR if lp.0 as u16 == HTCLIENT as u16 => {
                let mut p = POINT::default();
                let mut r = RECT::default();
                let scale = GetDpiForWindow(hwnd) as f32 / 96.;
                if GetCursorPos(&mut p).is_ok()
                    && GetWindowRect(hwnd, &mut r).is_ok()
                    && camera((p.x - r.left) as f32 / scale, (p.y - r.top) as f32 / scale)
                {
                    SetCursor(None);
                    return LRESULT(1);
                }
                pointer::restore();
                LRESULT(1)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_DPICHANGED => {
                let rc = *(lp.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
fn menu(
    hwnd: HWND,
    p: POINT,
    a: &App,
    pos: &Placement,
    services: &live::Live,
    feed: &notices::Feed,
    plugins: &plugins::Plugins,
) -> Result<i32> {
    unsafe {
        let menu = CreatePopupMenu()?;
        let system = services.enabled;
        services.music_menu(menu)?;
        let clock = CreatePopupMenu()?;
        let enabled = services.timer_enabled;
        let available = if enabled { MF_STRING } else { MF_GRAYED };
        let watch = services.watch;
        AppendMenuW(clock, available, 22, w!("启动 / 重新开始秒表"))?;
        AppendMenuW(clock, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(clock, available, 136, w!("自定义时长或结束时刻…"))?;
        for (index, (label, _)) in timer::PRESETS.iter().enumerate() {
            AppendMenuW(
                clock,
                available,
                30 + index,
                &HSTRING::from(format!("倒计时    {label}")),
            )?;
        }
        AppendMenuW(clock, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(
            clock,
            if watch.active { MF_STRING } else { MF_GRAYED },
            23,
            w!("结束当前计时"),
        )?;
        AppendMenuW(
            clock,
            if enabled { MF_CHECKED } else { MF_STRING }
                | if watch.active { MF_GRAYED } else { MF_STRING },
            24,
            w!("启用原生计时插件"),
        )?;
        AppendMenuW(menu, MF_POPUP, clock.0 as usize, w!("秒表与倒计时"))?;
        let msgs = CreatePopupMenu()?;
        let tick = |v| if v { MF_CHECKED } else { MF_STRING };
        AppendMenuW(
            msgs,
            tick(feed.enabled),
            40,
            &HSTRING::from(if feed.ready {
                "接收系统通知 · 已连接"
            } else if feed.enabled {
                "接收系统通知 · 等待授权或重连"
            } else {
                "接收系统通知"
            }),
        )?;
        let sources = feed.sources.list();
        if !sources.is_empty() {
            let apps = CreatePopupMenu()?;
            for (i, (key, name)) in sources.iter().enumerate() {
                AppendMenuW(
                    apps,
                    tick(feed.sources.muted.contains_key(key)),
                    5000 + i,
                    &HSTRING::from(name.replace('&', "&&")),
                )?;
            }
            AppendMenuW(msgs, MF_POPUP, apps.0 as usize, w!("按应用静音"))?;
        }
        AppendMenuW(msgs, tick(feed.masked), 41, w!("隐藏通知内容"))?;
        AppendMenuW(msgs, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(msgs, MF_STRING, 42, w!("预览通知"))?;
        AppendMenuW(msgs, MF_STRING, 43, w!("预览连续通知"))?;
        AppendMenuW(menu, MF_POPUP, msgs.0 as usize, w!("通知"))?;
        AppendMenuW(menu, MF_STRING, 100, w!("更多组件"))?;
        AppendMenuW(menu, MF_STRING, 134, w!("AI 助手"))?;
        let installed: Vec<_> = (0..4).filter(|&i| distribution::installed(i)).collect();
        if !installed.is_empty() {
            let menu_plugins = CreatePopupMenu()?;
            for i in installed {
                AppendMenuW(
                    menu_plugins,
                    MF_STRING,
                    130 + i,
                    &HSTRING::from(distribution::NAMES[i]),
                )?;
            }
            AppendMenuW(menu, MF_POPUP, menu_plugins.0 as usize, w!("已安装插件"))?;
        }
        AppendMenuW(menu, MF_STRING, 102, w!("插件商店"))?;
        AppendMenuW(menu, MF_STRING, 101, w!("设置"))?;
        AppendMenuW(menu, MF_STRING, 103, w!("岛内快捷设置"))?;
        plugins.menu(menu, clock, enabled, a.data.tools.prefs.snooze)?;
        a.data.daily.menu(menu)?;
        if watch.expired() {
            AppendMenuW(menu, MF_STRING, 25, w!("稍后提醒    ·    5 分钟"))?;
            AppendMenuW(menu, MF_STRING, 23, w!("关闭到时提醒"))?;
        } else if watch.active {
            AppendMenuW(menu, MF_STRING, 23, w!("结束当前计时"))?;
        }
        let demos = CreatePopupMenu()?;
        let layout = CreatePopupMenu()?;
        for (id, label) in [
            (21, "跟随系统媒体"),
            (0, ""),
            (1, "原速演示    ·    20 秒"),
            (2, "逐段慢放    ·    ¼ 速"),
            (3, "交互慢动作"),
            (0, ""),
            (4, "空闲"),
            (5, "音乐 · 演示"),
            (6, "音乐 + 秒表 · 演示"),
            (7, "秒表 · 演示"),
            (8, "展开音乐 · 演示"),
            (9, "展开秒表 · 演示"),
            (0, ""),
            (12, "分裂 / 融合    ·    中键"),
            (0, ""),
            (18, "移出自动收起"),
            (13, "减少动态效果"),
            (19, "拖动"),
            (20, "屏幕居中 · 自动对齐任务栏"),
            (14, "靠近屏幕顶边"),
            (15, "移到任务栏下方"),
            (16, "操作说明"),
            (17, "退出 M4 预览"),
        ] {
            let flags = if id == 0 {
                MF_SEPARATOR
            } else if (id == 21 && system)
                || (id == 3 && a.speed < 1.)
                || (id == 13 && a.reduced)
                || (id == 18 && a.collapse_on_leave)
                || (id == 19 && pos.moving)
                || (id == 20 && pos.dock == Dock::Auto)
                || (id == 14 && pos.dock == Dock::Edge)
                || (id == 15 && pos.dock == Dock::Below)
            {
                MF_CHECKED
            } else {
                MF_STRING
            };
            if id == 0 {
                continue;
            }
            if id == 1 {
                AppendMenuW(menu, MF_POPUP, demos.0 as usize, w!("动效演示"))?;
            }
            if id == 19 {
                AppendMenuW(menu, MF_POPUP, layout.0 as usize, w!("位置"))?;
            }
            let dest = match id {
                1..=9 | 12 => demos,
                14 | 15 | 20 => layout,
                _ => menu,
            };
            AppendMenuW(dest, flags, id, &HSTRING::from(label))?;
        }
        let _ = SetForegroundWindow(hwnd);
        let action = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            None,
            hwnd,
            None,
        )
        .0;
        DestroyMenu(menu)?;
        Ok(action)
    }
}
fn client_point(lp: LPARAM, scale: f32) -> (f32, f32) {
    (
        (lp.0 as i16) as f32 / scale,
        ((lp.0 >> 16) as i16) as f32 / scale,
    )
}
fn region(hwnd: HWND, g: Geo, s: f32, contact: Option<(i32, i32)>) {
    unsafe {
        let q = |x: f32| (x * s).round() as i32;
        let r = q(g.r * 2.) + 2;
        let body = CreateRoundRectRgn(
            q(g.left()) - 1,
            q(TOP) - 1,
            q(g.right()) + 2,
            q(TOP + g.h) + 2,
            r,
            r,
        );
        let (rad, _) = g.side();
        if rad > 0. {
            let add = |part: HRGN| {
                let _ = CombineRgn(Some(body), Some(body), Some(part), RGN_OR);
                let _ = DeleteObject(part.into());
            };
            let x = g.bubble();
            let y = g.drop_y();
            add(CreateEllipticRgn(
                q(x - rad) - 1,
                q(y - rad) - 1,
                q(x + rad) + 2,
                q(y + rad) + 2,
            ));
            if g.joined() {
                add(CreateRectRgn(
                    q(g.right() - g.r),
                    q(TOP.min(y - rad)) - 1,
                    q(x + 1.),
                    q((TOP + g.h).max(y + rad)) + 2,
                ));
            }
        }
        if let Some((x, y)) = contact {
            let tip = CreateRectRgn(x - 1, y - 1, x + 2, y + 2);
            let _ = CombineRgn(Some(body), Some(body), Some(tip), RGN_OR);
            let _ = DeleteObject(tip.into());
        }
        if SetWindowRgn(hwnd, Some(body), false) == 0 {
            let _ = DeleteObject(body.into());
        }
    }
}
fn help(hwnd: HWND) {
    unsafe {
        MessageBoxW(
            Some(hwnd),
            w!(
                "箭头触到小岛时隐藏，展开后只在中央摄像头处隐藏。点击主岛或秒表圆点展开，点击标题或中央空白处收起，也可将鼠标移出 0.22 秒自动收起。右键可关闭此选项。\n\n展开后在上沿横向移动鼠标，显示工具栏。最右侧四格图标打开更多组件和设置，点击黑色空白处收起。长按图标 0.4 秒，拖到另一个图标上交换位置。右键「通知」可隐藏内容和预览。\n\n点击播放、切歌、进度条或秒表按钮体验状态变化。中键分裂或融合，滚轮调系统音量，Shift + 滚轮调内屏亮度。\n\n默认拖动只拉伸。右键勾选「拖动」后可移动位置，再点关闭。选「位置 → 屏幕居中」复位，靠近双岛之间可观察液桥，右键可慢放、重播或退出。默认跟随系统媒体，右键「秒表与倒计时」可启动独立计时。到时后点橙色按钮重新开始，点灰色按钮结束，右键可推迟 5 分钟。中键和演示场景切换到模拟模式，右键「跟随系统媒体」恢复。演示模式不会改变系统音量和亮度。"
            ),
            TITLE,
            MB_OK | MB_TOPMOST,
        );
    }
}
// Independent flip can signal the queue faster than the actual display.
// A one-shot deadline caps work while keeping the thread responsive to input.
struct FrameClock {
    timer: HANDLE,
    period: f64,
    deadline: f64,
    pending: bool,
}
impl FrameClock {
    fn new() -> Self {
        unsafe {
            let timer = CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .unwrap_or_default();
            let mut result = Self {
                timer,
                period: 1. / 60.,
                deadline: 0.,
                pending: false,
            };
            result.refresh();
            result
        }
    }
    fn refresh(&mut self) {
        let mut info = DWM_TIMING_INFO {
            cbSize: size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        if unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut info) }.is_ok() {
            let ratio = info.rateRefresh;
            let hz = ratio.uiNumerator as f64 / ratio.uiDenominator as f64;
            if hz.is_finite() && hz >= 24. {
                self.period = 1. / hz.min(240.);
            }
        }
    }
    fn schedule(&mut self, wall: f64, clock: &Instant) -> bool {
        if self.timer.is_invalid() {
            return false;
        }
        if (self.deadline - wall).abs() > self.period * 0.48 {
            self.deadline = wall;
        }
        self.deadline += self.period;
        let delta = self.deadline - clock.elapsed().as_secs_f64();
        if delta <= 0. {
            return true;
        }
        let due = -(delta * 10_000_000.).round().max(1.) as i64;
        self.pending = unsafe { SetWaitableTimer(self.timer, &due, 0, None, None, false) }.is_ok();
        self.pending
    }
}
impl Drop for FrameClock {
    fn drop(&mut self) {
        if !self.timer.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.timer);
            }
        }
    }
}
fn bind_find(hwnd: HWND, old: usize, key: usize) -> Result<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if old == key {
        return Ok(());
    }
    unsafe {
        if key != 0 {
            let mods = match key {
                1 => MOD_CONTROL | MOD_ALT,
                2 => MOD_CONTROL | MOD_SHIFT,
                3 => MOD_ALT | MOD_SHIFT,
                _ => return Err(E_INVALIDARG.into()),
            };
            RegisterHotKey(
                Some(hwnd),
                200 + key as i32,
                mods | MOD_NOREPEAT,
                b'F' as u32,
            )?;
        }
        if old != 0 {
            let _ = UnregisterHotKey(Some(hwnd), 200 + old as i32);
        }
    }
    Ok(())
}
fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // This non-activating overlay has no text inputs. Avoid a hidden IME
        // window blocking presentation during power status broadcasts.
        let _ = windows::Win32::UI::Input::Ime::ImmDisableIME(GetCurrentThreadId());
        OleInitialize(None)?;
        let test = cfg!(test) || std::env::args().any(|a| a == "--capture");
        if !test && let Ok(old) = FindWindowW(CLASS, TITLE) {
            let id = match std::env::args().nth(1).as_deref() {
                Some("--settings") => 2,
                Some("--store") => 3,
                Some("--agents") => 4,
                Some("--more") => 5,
                _ => 1,
            };
            PostMessageW(Some(old), WM_APP, WPARAM(id), LPARAM(0))?;
            return Ok(());
        }
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let wc = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            TITLE,
            WS_POPUP,
            0,
            0,
            W as i32,
            H as i32,
            None,
            None,
            Some(instance),
            None,
        )?;
        #[cfg(test)]
        if test {
            test_native_cursor(hwnd)?;
        }
        let mut scale = if test {
            2.
        } else {
            GetDpiForWindow(hwnd) as f32 / 96.
        };
        let mut pos = Placement::new(test);
        pos.refresh(hwnd, scale, 0., true)?;
        let mut gfx = Renderer::new(hwnd, scale)?;
        let mut a = App::new();
        #[cfg(test)]
        if test {
            for dpi in [1., 1.25, 1.5, 1.75, 2.] {
                drop(gfx);
                gfx = Renderer::new(hwnd, dpi)?;
                check_panel_alignment(&mut gfx, dpi)?;
            }
            check_transitions(&mut gfx)?;
            a.command(1);
            return video(&mut gfx, &mut a);
        }
        if test {
            return capture(&mut gfx, &mut a);
        }
        // Compile the effect graph and resolve DirectWrite fallback while the
        // HWND is still hidden. The first interaction must not pay this cost.
        let mut warm = Motion::new(Mode::Music);
        warm.go(Mode::Panel, 0.);
        for time in [0.118, 0.38] {
            gfx.render(warm.frame(time), &a.data)?;
        }
        gfx.render(Motion::new(Mode::Timer).frame(0.), &a.data)?;
        let clock = Instant::now();
        let mut timer_input: Option<std::sync::mpsc::Receiver<Option<String>>> = None;
        let mut services = live::Live::new(&mut a, &mut gfx);
        let drag_test = std::env::args().any(|a| a == "--verify-drag");
        let trace = drag_test || std::env::args().any(|a| a == "--verify");
        if !trace {
            a.data.daily = daily::Daily::load();
        }
        let mut plugins = plugins::Plugins::load(trace);
        let mut hub = (!trace).then(settings::Hub::new);
        a.data.tools.window = match std::env::args().nth(1).as_deref() {
            Some("--settings") => Some(0),
            Some("--store") => Some(3),
            _ => None,
        };
        TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
        if !trace {
            plugins.desktop = desktop::Desktop::load(&mut a);
            if bind_find(hwnd, 0, plugins.desktop.find_key).is_err() {
                plugins.desktop.find_key = 0;
                a.notices.push(
                    a.wall(),
                    notices::Card {
                        source: "屏幕搜索".into(),
                        title: "快捷键已被占用".into(),
                        body: "右键原生插件可选择其他组合键".into(),
                        app_id: String::new(),
                        logo: None,
                        count: 1,
                    },
                );
            }
        }
        if !trace {
            a.data.tools.init(hwnd, plugins.desktop.clipboard);
        }
        let mut agent_feed = (!trace).then(agents::Feed::start);
        if !trace {
            a.data.tools.prefs = options::Options::load();
        }
        let mut monitor_feed = (!trace).then(monitor::Feed::start);
        let mut feed = notices::Feed::start(trace);
        let spectrum = spectrum::Spectrum::start();
        let (readings, monitor) = tabs::monitor();
        let events = events::start();
        let permissions = approval::start();
        if !trace {
            a.data.tools.installed = std::array::from_fn(distribution::installed);
        }
        if let Ok(bytes) = std::fs::read(placement::settings().join("tabs-m3")) {
            a.data.order = tabs::restore(&bytes, a.data.tools.installed);
        } else if std::fs::read(placement::settings().join("tabs"))
            .ok()
            .as_deref()
            == Some(&[1, 0])
        {
            a.data.order.swap(0, 1);
        }
        if !trace {
            match std::env::args().nth(1).as_deref() {
                Some("--agents") => a.set(Mode::Agents),
                Some("--more") => a.set(Mode::More),
                _ => (),
            }
        }
        let mut tab_press = None;
        if trace {
            services.command(&mut a, &mut gfx, if drag_test { 6 } else { 1 });
            if drag_test {
                a.grab(true, Mode::Dual.geo().bubble(), 20.);
            }
        }
        let mut samples = String::from(
            "wall_ms,mode,width,height,side,alpha,draw_us,present_us,dpi,done,region_us,input_us,tick_us,retries\n",
        );
        let mut region_key = None;
        let mut pace = FrameClock::new();

        let mut retries = 0_u32;
        let mut active_priority = false;

        let mut prev_geo = None;
        let mut live = Mode::Idle.geo();
        let mut arrow = pointer::Arrow::load();
        let mut previous_tip = None;
        let mut hidden = false;
        let mut first = true;
        let mut drag: Option<(f32, f32, bool, bool)> = None;
        let mut last_draw = -1.;
        let mut done = false;
        let mut pointer = POINT::default();
        let mut bounds = RECT::default();
        let mut msg = MSG::default();
        loop {
            // Keep one deadline per submitted frame, even when pointer
            // messages wake the loop continuously. Present is non-blocking.
            let wait_start = Instant::now();
            if pace.pending {
                let left = pace.deadline - clock.elapsed().as_secs_f64();
                if left > 0. {
                    WaitForSingleObject(pace.timer, (left * 1000.).ceil() as u32 + 1);
                }
                pace.pending = false;
            }
            let input_start = Instant::now();
            a.advance_live(clock.elapsed().as_secs_f64());
            if let Some(rx) = &timer_input {
                match rx.try_recv() {
                    Ok(val) => {
                        timer_input = None;
                        if let Some(n) = val.and_then(|s| s.parse().ok()) {
                            services.custom_timer(n, &mut a, &mut gfx);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => timer_input = None,
                    _ => {}
                }
            }
            services.poll(&mut a, &mut gfx);
            let target = a.motion.target;
            a.data.tools.library.open_after = a.data.tools.prefs.open_note;
            let port = a.data.tools.prefs.fields[0].parse().unwrap_or(8080);
            a.data.tools.library.set_port(port);
            a.data.daily.clear_done = a.data.tools.prefs.clear_done;
            a.dirty |= a.data.tools.library.poll(target);
            if let Some(feed) = &mut agent_feed {
                feed.poll(&mut a, services.enabled);
            }
            if let Some(hub) = &mut hub {
                hub.poll(hwnd, &mut a, &mut plugins, &mut pos, &mut feed);
            }
            plugins.update(hwnd, &mut a, &services);
            if !trace {
                daily::Daily::poll(&mut a);
                if let Some(m) = &mut monitor_feed {
                    m.poll(&mut a, plugins.desktop.load_alerts);
                }
                a.data.tools.options = [
                    plugins.tabs,
                    !plugins.desktop.no_cursor,
                    plugins.desktop.load_alerts,
                ];
                a.data.tools.delay = plugins.delay;
                a.data.tools.show_load = plugins.desktop.show_load && services.enabled;
                if a.motion.target == Mode::Find {
                    let now = a.wall();
                    let (dirty, exit) =
                        a.data
                            .tools
                            .search
                            .poll(hwnd, now, !plugins.desktop.no_cursor);
                    a.dirty |= dirty;
                    if exit {
                        a.set(a.home);
                    }
                } else if a.data.tools.search.active() {
                    a.data.tools.search.close(hwnd);
                }
                let now = a.wall();
                a.dirty |= a
                    .data
                    .tools
                    .poll(now, &pos, [a.collapse_on_leave, a.reduced]);
                if let Some(title) = a.data.tools.hint.take()
                    && matches!(
                        a.motion.target,
                        Mode::Idle | Mode::Clock | Mode::Music | Mode::Dual
                    )
                    && a.notices.items.is_empty()
                    && a.drag.is_none()
                {
                    a.notices.push(
                        now,
                        notices::Card {
                            app_id: "local.clip".into(),
                            source: "剪贴板".into(),
                            title: title.into(),
                            body: "点击查看剪贴板".into(),
                            count: 1,
                            ..Default::default()
                        },
                    );
                }
            }
            let dpi = GetDpiForWindow(hwnd) as f32 / 96.;
            if dpi > 0. && scale != dpi {
                scale = dpi;
                drop(gfx);
                gfx = Renderer::new(hwnd, scale)?;
                services.restore_art(&mut gfx);
                SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    (W * scale).round() as i32,
                    (H * scale).round() as i32,
                    SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
                )?;
                pos.refresh(hwnd, scale, clock.elapsed().as_secs_f64(), true)?;
                prev_geo = None;

                region_key = None;
                a.dirty = true;
            }
            GetCursorPos(&mut pointer)?;
            // Do not query Explorer or walk the desktop z-order on a captured frame.
            // HWND_TOPMOST stays in force. Recheck as soon as capture ends.
            if drag.is_none() && a.drag.is_none() {
                pos.refresh(hwnd, scale, clock.elapsed().as_secs_f64(), false)?;
            }
            GetWindowRect(hwnd, &mut bounds)?;
            let x = (pointer.x - bounds.left) as f32 / scale;
            let y = (pointer.y - bounds.top) as f32 / scale;
            // Avoid synchronous broadcast hooks during a pull. Drain posted
            // messages as soon as the grip is released or settles.
            let prioritize_input = a.drag.is_some() && !done;
            for _ in 0..64 {
                let flags = if prioritize_input {
                    PEEK_MESSAGE_REMOVE_TYPE(PM_REMOVE.0 | (QS_INPUT.0 << 16))
                } else {
                    PM_REMOVE
                };
                if !PeekMessageW(&mut msg, None, 0, 0, flags).as_bool() {
                    break;
                }
                if msg.message == WM_APP + 26 && msg.lParam.0 as u32 == WM_RBUTTONUP {
                    msg.message = WM_RBUTTONUP;
                }
                match msg.message {
                    v if v == WM_APP + 27 => plugins.reset_tray(),
                    WM_HOTKEY
                        if plugins.desktop.find_key != 0
                            && msg.wParam.0 == 200 + plugins.desktop.find_key =>
                    {
                        if !a.data.daily.inline {
                            a.manual();
                            a.set(Mode::Find);
                            a.data.tools.search.click(hwnd, 70., 45., false);
                        }
                    }
                    WM_DROPFILES => {
                        use windows::Win32::UI::Shell::*;
                        let drop = HDROP(msg.wParam.0 as *mut _);
                        let paths = clips::files(drop);
                        DragFinish(drop);
                        if !paths.is_empty() {
                            let now = a.wall();
                            a.data.tools.add(paths, now);
                            a.manual();
                            a.set(Mode::Shelf);
                        }
                    }
                    WM_DISPLAYCHANGE => {
                        pace.refresh();
                        pos.refresh(hwnd, scale, a.wall(), true)?;
                    }
                    WM_SETTINGCHANGE => {
                        arrow = pointer::Arrow::load();
                    }
                    WM_QUIT => return Ok(()),
                    v if v == WM_APP + 26 && msg.lParam.0 as u32 == WM_LBUTTONUP => {
                        plugins.action(62, hwnd, pointer, &mut a)?;
                    }
                    WM_APP if matches!(msg.wParam.0, 4 | 5) => {
                        a.manual();
                        a.set(if msg.wParam.0 == 4 {
                            Mode::Agents
                        } else {
                            Mode::More
                        });
                    }
                    WM_APP if msg.wParam.0 >= 2 => {
                        a.data.tools.window = Some(if msg.wParam.0 == 2 { 0 } else { 3 })
                    }
                    WM_APP => {
                        pos.refresh(hwnd, scale, a.now, true)?;
                        services.load(&mut a, &mut gfx);
                    }
                    WM_LBUTTONDOWN => {
                        let (px, py) = client_point(msg.lParam, scale);
                        let side = arrow.grabs_drop(live, px, py, scale);
                        SetCapture(hwnd);
                        if !pos.moving && services.mix_down(&mut a, px, py) {
                            if a.data.mix.drag.is_none() {
                                let _ = ReleaseCapture();
                            }
                            continue;
                        }
                        tab_press = if !a.tabs_enabled
                            || pos.moving
                            || !matches!(
                                a.motion.target,
                                Mode::Panel
                                    | Mode::Memo
                                    | Mode::Prompt
                                    | Mode::Focus
                                    | Mode::Timer
                                    | Mode::Clipboard
                                    | Mode::Shelf
                                    | Mode::Find
                                    | Mode::Everything
                                    | Mode::Obsidian
                                    | Mode::Monitor
                                    | Mode::Interaction
                                    | Mode::Preferences
                                    | Mode::More
                                    | Mode::Agents
                                    | Mode::Agenda
                                    | Mode::Status
                            ) {
                            None
                        } else {
                            tabs::hit(px, py, &a.data).map(|slot| (slot, a.wall()))
                        };
                        if pos.moving {
                            pos.start(
                                POINT {
                                    x: bounds.left + (px * scale).round() as i32,
                                    y: bounds.top + (py * scale).round() as i32,
                                },
                                bounds,
                            );
                        } else {
                            a.grab(side, px, py);
                        }
                        drag = Some((px, py, false, side));
                    }
                    WM_MOUSEMOVE | WM_LBUTTONUP if a.data.mix.drag.is_some() => {
                        let (x, _) = client_point(msg.lParam, scale);
                        services.mix_move(&mut a, x);
                        if msg.message == WM_LBUTTONUP {
                            services.mix_up(&mut a);
                            let _ = ReleaseCapture();
                        }
                    }
                    WM_MOUSEMOVE | WM_LBUTTONUP if drag.is_some() => {
                        let (px, py) = client_point(msg.lParam, scale);
                        let (sx, sy, moved, side) = drag.unwrap();
                        let pulled = moved || (px - sx).hypot(py - sy) > 3.;
                        if pulled
                            && !moved
                            && !pos.moving
                            && tab_press.is_none()
                            && matches!(a.motion.target, Mode::Shelf | Mode::Clipboard)
                            && msg.message == WM_MOUSEMOVE
                            && a.data.tools.drag(
                                a.motion.target,
                                hwnd,
                                sx,
                                sy - TOP - a.data.toolbar * 20.,
                            )
                        {
                            drag = None;
                            a.drag = None;
                            a.dirty = true;
                            continue;
                        }
                        if pulled && pos.moving {
                            pos.drag(hwnd, pointer, scale)?;
                        }
                        drag = Some((sx, sy, pulled, side));
                        if msg.message == WM_LBUTTONUP {
                            drag = None;
                            pos.finish();
                            let _ = ReleaseCapture();
                            if let Some((slot, start)) = tab_press.take() {
                                if let Some(end) = tabs::hit(px, py, &a.data) {
                                    if pulled && slot != 7 && end != 7 && a.wall() - start > 0.4 {
                                        a.data.order.swap(slot, end);
                                        if tabs::save(a.data.order).is_err() {
                                            a.data.order.swap(slot, end);
                                        }
                                        a.dirty = true;
                                    } else if !pulled && slot == end {
                                        let id = a.data.order[slot];
                                        tabs::activate(&mut a, id);
                                    }
                                }
                            } else if !pulled
                                && (live.contains(px, py)
                                    || a.motion.target.geo().contains(px, py)
                                    || camera(px, py)
                                    || (live.h <= 40. && arrow.touches(live, px, py, scale)))
                            {
                                if side
                                    && a.data.tools.bubble.0 > 0.5
                                    && matches!(a.motion.target, Mode::Idle | Mode::Music)
                                {
                                    a.set(Mode::Monitor);
                                } else if a.motion.target == Mode::Dual {
                                    services.click(
                                        &mut a,
                                        if side { Mode::Dual.geo().bubble() } else { CX },
                                        py,
                                    );
                                } else {
                                    let adjusted = py - a.data.toolbar.clamp(0., 1.) * 20.;
                                    if a.motion.target == Mode::Memo
                                        && let Some(url) =
                                            gfx.memo_link(&a.data, px, adjusted - TOP)
                                    {
                                        let _ = windows::Win32::UI::Shell::ShellExecuteW(
                                            Some(hwnd),
                                            w!("open"),
                                            &HSTRING::from(url),
                                            None,
                                            None,
                                            SW_SHOWNORMAL,
                                        );
                                    } else if tools::Tools::click(
                                        &mut a,
                                        hwnd,
                                        &mut pos,
                                        &mut plugins,
                                        px,
                                        adjusted - TOP,
                                    ) || a.data.daily.click(a.motion.target, px, adjusted)
                                    {
                                        a.dirty = true;
                                    } else {
                                        if !services.music_popup(hwnd, &mut a, px, adjusted) {
                                            services.click(&mut a, px, adjusted);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    WM_CAPTURECHANGED | WM_CANCELMODE => {
                        a.data.mix.drag = None;
                        if drag.take().is_some() {
                            pos.finish();
                            if GetCapture() == hwnd {
                                let _ = ReleaseCapture();
                            }
                            hidden = false;
                            pointer::set(false);
                        }
                    }
                    WM_MBUTTONUP => services.command(&mut a, &mut gfx, 12),
                    WM_MOUSEWHEEL => {
                        if msg.wParam.0 & 4 == 0
                            && a.data
                                .tools
                                .wheel(a.motion.target, ((msg.wParam.0 >> 16) as i16) < 0)
                        {
                            a.dirty = true;
                            continue;
                        }
                        if (msg.wParam.0 & 4) == 0
                            && a.data
                                .daily
                                .wheel(a.motion.target, ((msg.wParam.0 >> 16) as i16) < 0)
                        {
                            a.dirty = true;
                            continue;
                        }
                        let m = if (msg.wParam.0 & 4) != 0 {
                            Mode::Light
                        } else {
                            Mode::Volume
                        };
                        let delta = ((msg.wParam.0 >> 16) as i16) as f32 / 120.
                            * if a.data.tools.prefs.fine[usize::from(m == Mode::Light)] {
                                0.02
                            } else {
                                0.0625
                            };
                        if services.enabled {
                            services.levels.request(&mut a, m, delta, None)
                        } else {
                            a.hud(m, delta)
                        }
                    }
                    WM_RBUTTONUP => {
                        let _ = SetCursor(LoadCursorW(None, IDC_ARROW).ok());
                        if matches!(
                            a.motion.target,
                            Mode::Everything | Mode::Obsidian | Mode::Shelf
                        ) && msg.lParam.0 as u32 != WM_RBUTTONUP
                            && let Some(i) = tools::Tools::hit(
                                a.motion.target,
                                x,
                                y - TOP - a.data.toolbar * 20.,
                            )
                        {
                            let now = a.wall();
                            let t = &mut a.data.tools;
                            let path = if a.motion.target == Mode::Shelf {
                                t.files
                                    .get(i + t.scroll[1])
                                    .map(|f| f.path.to_string_lossy().into_owned())
                            } else {
                                t.library
                                    .rows()
                                    .get(t.library.first + i)
                                    .map(|r| r.path.clone())
                            };
                            if let Some(path) = path {
                                let actions = CreatePopupMenu()?;
                                AppendMenuW(
                                    actions,
                                    MF_STRING,
                                    1,
                                    if a.motion.target == Mode::Obsidian {
                                        w!("复制库内路径")
                                    } else {
                                        w!("复制完整路径")
                                    },
                                )?;
                                if a.motion.target == Mode::Shelf {
                                    AppendMenuW(actions, MF_STRING, 2, w!("在资源管理器中显示"))?;
                                }
                                let _ = SetForegroundWindow(hwnd);
                                let choice = TrackPopupMenu(
                                    actions,
                                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                                    pointer.x,
                                    pointer.y,
                                    None,
                                    hwnd,
                                    None,
                                )
                                .0;
                                DestroyMenu(actions)?;
                                if choice == 1 {
                                    let bytes = path
                                        .encode_utf16()
                                        .chain([0])
                                        .flat_map(u16::to_le_bytes)
                                        .collect();
                                    let ok = clips::Clip::parse(clips::TEXT, bytes, vec![])
                                        .is_some_and(|c| c.copy(hwnd).is_ok());
                                    let msg = if ok {
                                        "已复制路径"
                                    } else {
                                        "复制失败"
                                    };
                                    if a.motion.target == Mode::Obsidian {
                                        t.library.obs.status = msg.into();
                                    } else if a.motion.target == Mode::Everything {
                                        t.library.status = msg.into();
                                    } else {
                                        t.flash = msg;
                                        t.until = now + 1.3;
                                    }
                                } else if choice == 2 {
                                    let _ = library::reveal(std::path::Path::new(&path));
                                }
                                a.dirty = true;
                                continue;
                            }
                        }
                        if a.motion.target == Mode::Clipboard
                            && msg.lParam.0 as u32 != WM_RBUTTONUP
                            && let Some(i) = tools::Tools::hit(
                                Mode::Clipboard,
                                x,
                                y - TOP - a.data.toolbar * 20.,
                            )
                            && let Some(c) = a.data.tools.clips.get(a.data.tools.scroll[0] + i)
                            && c.fmt != clips::TEXT
                        {
                            let actions = CreatePopupMenu()?;
                            AppendMenuW(
                                actions,
                                MF_STRING,
                                1,
                                if c.files.is_empty() {
                                    w!("打开图片")
                                } else {
                                    w!("打开首个文件")
                                },
                            )?;
                            AppendMenuW(actions, MF_STRING, 2, w!("加入暂存架"))?;
                            let _ = SetForegroundWindow(hwnd);
                            let choice = TrackPopupMenu(
                                actions,
                                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                                pointer.x,
                                pointer.y,
                                None,
                                hwnd,
                                None,
                            )
                            .0;
                            DestroyMenu(actions)?;
                            if choice != 0 {
                                if let Some(paths) = c.keep() {
                                    if choice == 2 {
                                        let now = a.wall();
                                        a.data.tools.add(paths, now);
                                        a.set(Mode::Shelf);
                                    } else if let Some(path) = paths.first()
                                        && windows::Win32::UI::Shell::ShellExecuteW(
                                            None,
                                            w!("open"),
                                            &HSTRING::from(path.as_os_str()),
                                            None,
                                            None,
                                            SW_SHOWNORMAL,
                                        )
                                        .0 as isize
                                            <= 32
                                    {
                                        a.data.tools.flash = "无法打开文件";
                                    }
                                } else {
                                    a.data.tools.flash = "图片导出失败";
                                }
                                a.dirty = true;
                            }
                            continue;
                        }
                        let id = menu(hwnd, pointer, &a, &pos, &services, &feed, &plugins)?;
                        hidden = false;
                        pointer::set(false);
                        a.interactive(x, y, true);
                        a.advance(clock.elapsed().as_secs_f64());
                        match id {
                            110..=114 => {
                                if id == 114 {
                                    plugins.desktop.show_load ^= true;
                                } else {
                                    let key = (id - 110) as usize;
                                    if bind_find(hwnd, plugins.desktop.find_key, key).is_err() {
                                        let _ = MessageBoxW(
                                            Some(hwnd),
                                            w!("该组合键已被占用，保留原设置。"),
                                            TITLE,
                                            MB_OK | MB_ICONWARNING,
                                        );
                                        continue;
                                    }
                                    plugins.desktop.find_key = key;
                                }
                                if plugins.desktop.action(&mut a, 96).is_err() {
                                    let _ = MessageBoxW(
                                        Some(hwnd),
                                        w!("设置仅本次生效。"),
                                        TITLE,
                                        MB_OK | MB_ICONWARNING,
                                    );
                                }
                            }
                            5000.. => {
                                if let Some((key, name)) =
                                    feed.sources.list().iter().nth((id - 5000) as usize)
                                    && feed.sources.toggle(key, name, &mut a).is_err()
                                {
                                    let _ = MessageBoxW(
                                        Some(hwnd),
                                        w!("静音设置保存失败"),
                                        TITLE,
                                        MB_OK,
                                    );
                                }
                            }
                            136 => {
                                if timer_input.is_none() {
                                    timer_input = Some(editor::open(
                                        Mode::Timer,
                                        a.data.tools.prefs.minutes.to_string(),
                                    ));
                                }
                            }
                            134 => {
                                a.manual();
                                a.set(Mode::Agents);
                            }
                            130..=133 => {
                                if let Some(hub) = &hub {
                                    hub.launch((id - 130) as usize);
                                }
                            }
                            101 | 102 => {
                                a.data.tools.window = Some(if id == 101 { 0 } else { 3 });
                            }
                            100 | 103 => {
                                a.manual();
                                a.set(if id == 100 {
                                    Mode::More
                                } else {
                                    Mode::Preferences
                                });
                            }
                            40 | 41 => {
                                if id == 41 {
                                    feed.privacy();
                                } else if feed.enabled {
                                    feed.set(false);
                                } else {
                                    if identity::identified() {
                                        feed.set(true);
                                        let _ = std::process::Command::new(
                                            std::env::current_exe().unwrap(),
                                        )
                                        .arg("--ask-notices")
                                        .spawn();
                                    } else {
                                        let _ = MessageBoxW(
                                            Some(hwnd),
                                            w!("请先按体验说明注册新版的独立身份，然后重新启动。"),
                                            TITLE,
                                            MB_OK,
                                        );
                                    }
                                }
                                a.clear_notices();
                            }
                            42 | 43 => {
                                a.manual();
                                a.notices.push(a.wall(), notices::Card::sample(false));
                                a.notice_tick(false);
                                if id == 43 {
                                    a.notices.push(a.wall(), notices::Card::sample(true));
                                }
                            }
                            13 | 18 | 90..=95 => {
                                if id == 13 || id == 18 {
                                    a.command(id);
                                }
                                if !trace && plugins.desktop.action(&mut a, id).is_err() {
                                    MessageBoxW(
                                        Some(hwnd),
                                        w!("设置仅本次生效。请检查本地数据目录的写入权限。"),
                                        TITLE,
                                        MB_OK | MB_ICONWARNING,
                                    );
                                }
                            }
                            50..=62 => plugins.action(id, hwnd, pointer, &mut a)?,
                            70..=86 => {
                                if let Some(m) = a.data.daily.action(id, hwnd, pointer)? {
                                    a.manual();
                                    a.set(m);
                                }
                                a.dirty = true;
                            }
                            17 => return Ok(()),
                            16 => help(hwnd),
                            19 => {
                                pos.moving = !pos.moving;
                            }
                            id @ (14 | 15 | 20) => {
                                pos.reset(match id {
                                    14 => Dock::Edge,
                                    15 => Dock::Below,
                                    _ => Dock::Auto,
                                });
                                pos.refresh(hwnd, scale, clock.elapsed().as_secs_f64(), true)?;
                            }
                            24 => {
                                services.command(&mut a, &mut gfx, id);
                                if !services.timer_enabled {
                                    plugins.action(51, hwnd, pointer, &mut a)?;
                                    if a.motion.target == Mode::Timer {
                                        a.set(a.home);
                                    }
                                }
                            }
                            id => services.command(&mut a, &mut gfx, id),
                        }
                    }
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if drag.is_some() && GetCapture() != hwnd {
                pos.finish();
                drag = None;
            }
            if drag.is_none() {
                tab_press = None;
            }
            monitor.store(
                if trace {
                    0
                } else {
                    u8::from(plugins.compact) + 2 * u8::from(plugins.ring != 0)
                },
                std::sync::atomic::Ordering::Relaxed,
            );
            events.poll(&mut a, !trace && services.enabled);
            if !trace {
                approval::poll(&permissions, &mut a);
            }
            while let Ok((reading, privacy)) = readings.try_recv() {
                if a.data.privacy != privacy {
                    a.data.privacy = privacy;
                    a.dirty = true;
                }
                a.data.status = reading;
                a.dirty |= a.motion.target == Mode::Status;
            }
            a.drag = drag
                .filter(|v| v.2 && !pos.moving && tab_press.is_none())
                .map(|_| (x, y));
            if drag_test && (0.8..5.8).contains(&a.now) {
                let phase = (a.now as f32 - 0.8) * 6.;
                a.drag = Some((
                    Mode::Dual.geo().bubble() + 53. * phase.sin(),
                    20. + 26. * (phase * 1.3).sin(),
                ));
            }
            while let Ok(event) = feed.events.try_recv() {
                match event {
                    notices::Event::Ready(ok) => {
                        feed.ready = ok && feed.enabled;
                        if !ok {
                            a.clear_notices();
                        }
                    }
                    notices::Event::Clear => a.clear_notices(),
                    notices::Event::New(mut card) if feed.enabled && services.enabled => {
                        if !feed.sources.accept(&card) {
                            continue;
                        }
                        if feed.masked {
                            card.title = "收到新通知".into();
                            card.body = "内容已隐藏".into();
                        }
                        a.notices.push(a.wall(), card);
                    }
                    _ => {}
                }
            }
            a.notice_tick(
                drag.is_some()
                    || a.drag.is_some()
                    || services.alerting()
                    || a.data.daily.inline
                    || a.data.tools.search.active()
                    || a.data.tools.library.active(),
            );
            let audio_samples = spectrum.read(
                !trace
                    && a.data.playing
                    && !a.reduced
                    && matches!(a.motion.target, Mode::Panel | Mode::Music),
            );
            for (v, sample) in a.data.bands.iter_mut().zip(audio_samples) {
                let tau = if sample > *v { 0.038 } else { 0.115 };
                *v += (sample - *v) * (1. - (-a.step / tau).exp());
                if a.reduced || *v < 0.001 {
                    *v = 0.;
                }
            }
            let frame = a.interactive(x, y, drag.is_some() || a.drag.is_some());
            if a.data.tools.library.active() {
                editor::locate_search(bounds, scale, a.data.toolbar * 20.);
            } else if a.data.tools.search.active() {
                if a.motion.target == Mode::Find {
                    editor::locate_search(bounds, scale, a.data.toolbar * 20.);
                } else {
                    a.data.tools.search.close(hwnd);
                }
            }
            if a.data.daily.inline {
                if a.motion.target == Mode::Memo {
                    editor::locate_quick(bounds, scale, a.data.toolbar);
                } else {
                    editor::close_quick(false);
                }
            }
            if frame.done && frame.content != Mode::Notice && !a.data.card.source.is_empty() {
                a.data.card = Default::default();
            }
            let g = frame.g;
            let compact = matches!(
                a.motion.target,
                Mode::Idle | Mode::Music | Mode::Clock | Mode::Dual | Mode::AgentLive
            ) && g.h <= 40.;
            let contact = compact && arrow.touches(g, x, y, scale);
            let partial = if contact && !g.contains(x, y) && drag.is_none() {
                Some((pointer.x - bounds.left, pointer.y - bounds.top))
            } else {
                None
            };
            let hide = contact || camera(x, y);
            if hidden != hide {
                hidden = hide;
                pointer::set(hide);
            }
            let key = [g.w, g.h, g.r, g.s, g.dx, g.bend.x, g.bend.y, g.bend.radius]
                .map(|v| (v * scale * 16.).round() as i32);
            let changed = (a.drag.is_none() && region_key.is_none())
                || prev_geo != Some(key)
                || partial != previous_tip;
            let wall = clock.elapsed().as_secs_f64();
            let interval = match frame.content {
                Mode::AgentLive | Mode::Agents if !a.reduced => 0.033,
                Mode::Monitor if !a.reduced && a.data.time - a.data.tools.graph.at < 0.28 => 0.016,
                Mode::Prompt if a.data.daily.rolling => 0.016,
                Mode::Timer if a.data.running => 0.016,
                Mode::Music if a.data.playing && !a.reduced => 0.016,
                Mode::Panel if a.data.playing => 0.016,
                Mode::Clock | Mode::Dual if a.data.running => 0.1,
                _ => 1e6,
            };
            if active_priority == frame.done {
                active_priority = !frame.done;
                let _ = SetThreadPriority(
                    GetCurrentThread(),
                    if active_priority {
                        THREAD_PRIORITY_ABOVE_NORMAL
                    } else {
                        THREAD_PRIORITY_NORMAL
                    },
                );
            }
            if changed || !frame.done || !done || a.dirty || wall - last_draw >= interval {
                let region_start = Instant::now();
                let bounds_key = [
                    g.left(),
                    g.right(),
                    g.h,
                    2. * g.r,
                    g.bubble(),
                    g.side().0,
                    g.drop_y(),
                ]
                .map(|v| (v * scale).round() as i32);
                if a.drag.is_some() {
                    // Capture already owns pointer routing. Keep one clipping region
                    // throughout the gesture to avoid synchronous window changes.
                    if region_key.take().is_some() {
                        let full = CreateRectRgn(
                            0,
                            0,
                            (W * scale).round() as i32,
                            (H * scale).round() as i32,
                        );
                        if SetWindowRgn(hwnd, Some(full), false) == 0 {
                            let _ = DeleteObject(full.into());
                        }
                        previous_tip = None;
                    }
                } else if region_key != Some(bounds_key) || partial != previous_tip {
                    region(hwnd, g, scale, partial);
                    previous_tip = partial;
                    region_key = Some(bounds_key);
                }
                prev_geo = Some(key);
                live = g;
                let begin = Instant::now();
                gfx.render(frame, &a.data)?;
                let rendered = Instant::now();
                let paced = pace.schedule(wall, &clock);
                let submitted = gfx.present(paced)?;

                if !submitted {
                    retries += 1;
                    a.dirty = true;
                    continue;
                }

                if trace {
                    use std::fmt::Write;
                    let _ = writeln!(
                        samples,
                        "{:.3},{:?},{:.2},{:.2},{:.3},{:.3},{},{},{},{},{},{},{},{}",
                        wall * 1000.,
                        a.motion.target,
                        g.w,
                        g.h,
                        g.s,
                        frame.alpha,
                        (rendered - begin).as_micros(),
                        rendered.elapsed().as_micros(),
                        scale * 96.,
                        frame.done,
                        (begin - region_start).as_micros(),
                        (region_start - input_start).as_micros(),
                        (input_start - wait_start).as_micros(),
                        retries
                    );
                }
                if first {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    first = false
                }
                last_draw = wall;
                done = frame.done;
                a.dirty = false;
            }
            // The final dual island can be static. Finish even without another paint.
            if trace && wall > if drag_test { 6.5 } else { 20.3 } {
                std::fs::write(
                    if drag_test {
                        "drag-timing.csv"
                    } else {
                        "timing.csv"
                    },
                    samples,
                )
                .map_err(|_| windows::core::Error::from_thread())?;
                return Ok(());
            }
            let wait = if !frame.done || changed {
                0
            } else if (a.reel.is_some() && frame.content.hud())
                || (a.reel.is_none() && (x - CX).abs() < 146. && (-60.0..112.0).contains(&y))
            {
                8
            } else if interval < 0.04 {
                ((interval - (clock.elapsed().as_secs_f64() - last_draw)).max(0.) * 1000.).ceil()
                    as u32
            } else if a.reel.is_some() {
                12
            } else {
                32
            };
            if wait > 0 {
                MsgWaitForMultipleObjectsEx(
                    None,
                    wait,
                    if prioritize_input {
                        QS_INPUT
                    } else {
                        QS_ALLINPUT
                    },
                    MWMO_INPUTAVAILABLE,
                );
            }
        }
    }
}
#[cfg(test)]
fn test_native_cursor(hwnd: HWND) -> Result<()> {
    // Place only the hidden test window, never move the user's pointer.
    unsafe {
        let saved = GetCursor();
        let mut p = POINT::default();
        let mut observed = Vec::new();
        for x in [CX - 36., CX, CX + 36.] {
            GetCursorPos(&mut p)?;
            let s = GetDpiForWindow(hwnd) as f32 / 96.;
            SetWindowPos(
                hwnd,
                None,
                p.x - (x * s) as i32,
                p.y - (20. * s) as i32,
                0,
                0,
                SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
            SendMessageW(
                hwnd,
                WM_SETCURSOR,
                Some(WPARAM(hwnd.0 as usize)),
                Some(LPARAM(HTCLIENT as isize)),
            );
            let current = GetCursor();
            observed.push(current.is_invalid());
            if x != CX {
                assert_eq!(current, LoadCursorW(None, IDC_ARROW)?);
            }
        }
        SetCursor(Some(saved));
        assert_eq!(observed, [false, true, false]);
    }
    Ok(())
}
fn check_camera(pixels: &[u8]) {
    // Read back at 200% DPI. The entire 36×19 fixed camera rectangle must be opaque.
    for y in 20..58 {
        for x in 264..336 {
            let start = (y * 600 + x) * 4;
            assert_eq!(
                &pixels[start..start + 4],
                &[0, 0, 0, 255],
                "camera at {x} {y}"
            );
        }
    }
}
fn capture(gfx: &mut Renderer, a: &mut App) -> Result<()> {
    a.data.timer = 27.26;
    a.data.pos = 8.;
    a.data.volume = 1. / 16.;
    let mut bytes = Vec::with_capacity(600 * 592 * 4 * 252);
    for (from, to) in [
        (Mode::Idle, Mode::Dual),
        (Mode::Dual, Mode::Timer),
        (Mode::Panel, Mode::Volume),
        (Mode::Music, Mode::Panel),
        (Mode::Timer, Mode::Dual),
        (Mode::Light, Mode::Panel),
        (Mode::Clock, Mode::Timer),
        (Mode::Panel, Mode::Music),
        (Mode::Volume, Mode::Panel),
        (Mode::Panel, Mode::Light),
        (Mode::Clock, Mode::Dual),
        (Mode::Dual, Mode::Music),
    ] {
        a.data.track = match (from, to) {
            (Mode::Panel, Mode::Music) => 1,
            (Mode::Panel, Mode::Light) => 2,
            _ => 0,
        };
        a.data.pos = if a.data.track == 1 { 73. } else { 8. };
        let mut motion = Motion::new(from);
        motion.go(to, 0.);
        for i in 0..=20 {
            let f = motion.frame(i as f64 / 30.);
            gfx.render(f, &a.data)?;
            let pixels = gfx.capture()?;
            check_camera(&pixels);
            bytes.extend(pixels);
        }
    }
    use std::io::Write;
    let mut track_bytes = Vec::new();
    let mut music = App::new();
    music.motion = Motion::new(Mode::Panel);
    for i in 0..10 {
        music.advance(i as f64 / 30.);
        if i == 0 {
            music.click(CX + 62., TOP + 108.);
        }
        gfx.render(music.motion.frame(music.now), &music.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        track_bytes.extend(pixels);
    }
    std::fs::write("track.bgra", track_bytes).map_err(|_| windows::core::Error::from_thread())?;
    let mut interaction = std::io::BufWriter::new(
        std::fs::File::create("pointer.bgra").map_err(|_| windows::core::Error::from_thread())?,
    );
    let mut live = Mode::Dual.geo();
    let mut sim = App::new();
    sim.motion = Motion::new(Mode::Dual);
    let mut log = String::from("frame,x,y,held,left,right,bubble,cy,radius,height,joined\n");
    for i in 0..420 {
        let t = i as f64 / 60.;
        sim.advance(t);
        let mix_time = |start: i32, n: i32| smooth((i - start) as f32 / n as f32);
        let (x, y) = match i {
            0..=53 => (mix(246., 178., mix_time(5, 30)), 20.),
            54..=91 => (mix(178., 198., mix_time(54, 22)), 20.),
            92..=126 => (198. - 46. * mix_time(92, 24), 20. + 23. * mix_time(92, 24)),
            127..=158 => (
                mix(152., 115., mix_time(127, 23)),
                mix(43., 20., mix_time(127, 23)),
            ),
            159..=201 => (
                115. + 65. * mix_time(159, 31),
                20. + 72. * mix_time(159, 31),
            ),
            226..=249 => (115., 20.),
            250..=279 => (115., 20. - 14. * mix_time(250, 19)),
            280..=309 => (115. + 36. * mix_time(280, 22), 6. + 64. * mix_time(280, 22)),
            _ => (240., 106.),
        };
        if i == 330 {
            sim.set(Mode::Music);
        }
        if i == 376 {
            sim.set(Mode::Dual);
        }
        if i == 92 || i == 159 || i == 250 {
            sim.grab(live.on_drop(x, y), x, y);
        }
        let held = (92..=126).contains(&i) || (159..=201).contains(&i) || (250..=309).contains(&i);
        sim.drag = held.then_some((x, y));
        let f = sim.interactive(x, y, held);
        live = f.g;
        use std::fmt::Write as _;
        let _ = writeln!(
            log,
            "{i},{x},{y},{held},{},{},{},{},{},{},{}",
            live.left(),
            live.right(),
            live.bubble(),
            live.drop_y(),
            live.side().0,
            live.h,
            live.joined()
        );
        gfx.render(f, &sim.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        if (250..=309).contains(&i) {
            // The grabbed end and opposite end must stay level through reversals.
            let middle = live.left() + live.w * 0.5;
            let edges = |offset: f32| {
                let x = ((middle + offset) * 2.).round() as usize;
                let mut rows = (0..140).filter(|y| pixels[(y * 600 + x) * 4 + 3] > 127);
                (rows.next().unwrap(), rows.next_back().unwrap())
            };
            assert_eq!(edges(-18.), edges(0.), "left {i}");
            assert_eq!(edges(18.), edges(0.), "right {i}");
            if i == 277 {
                assert!(live.h < 27.);
            }
        }
        if i == 196 {
            // Off-centre diagonal pull must leave a level bottom across the main body.
            let bottom = |x: usize| {
                (0..140)
                    .rev()
                    .find(|y| pixels[(y * 600 + x) * 4 + 3] > 127)
                    .unwrap()
            };
            let xs = [-18., 0., 18.]
                .map(|offset| ((live.left() + live.w * 0.5 + offset) * 2.).round() as usize);
            let rows = xs.map(bottom);
            assert!(
                rows[0] > 73 && rows[0] == rows[1] && rows[1] == rows[2],
                "{rows:?}"
            );
        }
        interaction
            .write_all(&pixels[..600 * 4 * 140])
            .map_err(|_| windows::core::Error::from_thread())?;
    }
    let mut bench = std::io::BufWriter::new(std::fs::File::create("target/gestures.bgra").unwrap());
    let mut rehearsal = App::new();
    rehearsal.motion = Motion::new(Mode::Dual);
    rehearsal.collapse_on_leave = false;
    let mut trace = String::from("frame,held,x,y,main_width,main_height,bud_x,bud_y,joined\n");
    let b = Mode::Dual.geo().bubble();
    for i in 0..480 {
        rehearsal.advance(i as f64 / 60.);
        if i == 220 {
            rehearsal.set(Mode::Panel);
        }
        if i == 414 {
            rehearsal.set(Mode::Dual);
        }
        if i == 30 {
            rehearsal.grab(true, b, 20.);
        }
        if i == 280 {
            rehearsal.grab(false, CX, 86.);
        }
        let phase = (i as f32 - 30.) * std::f32::consts::TAU / 78.;
        let (x, y) = match i {
            30..=178 => (b + 51. * phase.sin(), 20. + 24. * (2. * phase).sin()),
            280..=369 => (CX, 86. + 230. * smooth((i as f32 - 280.) / 35.)),
            _ => (295., 170.),
        };
        let held = (30..=178).contains(&i) || (280..=369).contains(&i);
        rehearsal.drag = held.then_some((x, y));
        let f = rehearsal.interactive(x, y, held);
        let g = f.g;
        use std::fmt::Write as _;
        let _ = writeln!(
            trace,
            "{i},{held},{x},{y},{},{},{},{},{}",
            g.w,
            g.h,
            g.bubble(),
            g.drop_y(),
            g.joined()
        );
        gfx.render(f, &rehearsal.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        bench.write_all(&pixels).unwrap();
    }
    std::fs::write("target/gestures.csv", trace).unwrap();
    let mut demo = App::new();
    demo.collapse_on_leave = false;
    demo.home = Mode::Music;
    demo.motion = Motion::new(Mode::Panel);
    demo.data.track = 1;
    demo.data.pos = 73.;
    let day = &mut demo.data.daily;
    day.left = 1372.;
    day.prefs.done = 2;
    day.notes = vec![
        "- [ ] 校对演示文稿    #设计".into(),
        "- [x] 整理今天的笔记".into(),
        "周五去图书馆还书".into(),
    ];
    day.script = vec![
        "傍晚的光落在窗台。".into(),
        "风吹过树梢，带来夏天的气息。".into(),
        "城市慢慢亮起了灯。".into(),
        "我们沿着河岸往回走。".into(),
    ];
    day.agenda.push(crate::daily::Class {
        name: "视觉设计".into(),
        start: "14:00".into(),
        end: "14:50".into(),
        room: "工作室 A".into(),
    });
    day.agenda.push(crate::daily::Class {
        name: "交互原型".into(),
        start: "15:00".into(),
        end: "15:45".into(),
        room: "设计室 B".into(),
    });
    day.now = 13 * 3600 + 55 * 60;
    let mut reel = std::io::BufWriter::new(std::fs::File::create("target/m3.bgra").unwrap());
    for i in 0..720 {
        demo.advance(i as f64 / 60.);
        match i {
            30 | 82 => demo.click(CX, TOP + 108. * PANEL_SCALE),
            124 | 168 => demo.click(CX + 62. * PANEL_SCALE, TOP + 108. * PANEL_SCALE),
            182 => demo.click(CX - 62. * PANEL_SCALE, TOP + 108. * PANEL_SCALE),
            248 => {
                demo.set(Mode::Focus);
                demo.data.daily.running = true;
            }
            344 => demo.set(Mode::Memo),
            438 => demo.set(Mode::Prompt),
            562 => demo.set(Mode::Agenda),
            650 => demo.set(Mode::Panel),
            _ => {}
        }
        if (448..562).contains(&i) {
            demo.data.daily.rolling = true;
            demo.data.daily.position = 1. + (i - 448) as f64 / 90.;
        }
        if (248..344).contains(&i) {
            demo.data.daily.left -= 1. / 60.;
        }
        let x = match i {
            206..218 => 80. + (i - 206) as f32 * 3.,
            218..248 => 115.,
            248..274 => 120.,
            320..371 => 193.,
            410..459 => 235.,
            _ => 299.,
        };
        let f = demo.interactive(x, if x < 290. { 20. } else { 181. }, false);
        gfx.render(f, &demo.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        reel.write_all(&pixels).unwrap();
    }
    drop(reel);
    let mut reel = std::io::BufWriter::new(std::fs::File::create("target/m33.bgra").unwrap());
    demo.set(Mode::Panel);
    let t = &mut demo.data.tools;
    t.enabled = true;
    t.screen = "显示器 1 / 2".into();
    t.toggles = [true, false, true];
    let mut buf = std::io::Cursor::new(vec![]);
    let pic = image::RgbImage::from_fn(64, 64, |x, y| {
        let dark = if (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2) < 280 {
            0.65
        } else {
            1.
        };
        image::Rgb([
            ((255. - x as f32 * 1.7) * dark) as u8,
            (89. * dark) as u8,
            ((100. + y as f32 * 2.) * dark) as u8,
        ])
    });
    pic.write_to(&mut buf, image::ImageFormat::Png).unwrap();
    let image = clips::Clip::parse(999, buf.into_inner(), vec![]).unwrap();
    let text = clips::Clip::parse(
        13,
        "周五下午三点，设计评审"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
        vec![],
    )
    .unwrap();
    let files = clips::Clip::parse(15, vec![], vec!["report.pdf".into()]).unwrap();
    t.files = ["report.pdf", "图片", "cover.png"]
        .into_iter()
        .map(|s| tools::File {
            path: s.into(),
            title: s.into(),
            folder: s == "图片",
            thumb: if s.ends_with("png") {
                image.thumb.clone()
            } else {
                vec![]
            },
        })
        .collect();
    t.clips = vec![text, image, files];
    for i in 0..540 {
        demo.advance(12. + i as f64 / 60.);
        match i {
            78 => demo.set(Mode::More),
            160 => demo.set(Mode::Preferences),
            214 => demo.data.tools.toggles[1] = true,
            248 => demo.set(Mode::Clipboard),
            348 => demo.set(Mode::Shelf),
            447 => demo.set(Mode::More),
            500 => demo.set(Mode::Music),
            _ => {}
        }
        let (x, y) = match i {
            0..22 => (CX, 20.),
            22..48 => (CX + (i - 22) as f32 * 4., 20.),
            48..78 => (256., 20.),
            78..160 => (236., 120.),
            160..248 => (247., 107.),
            248..348 => (125., 98.),
            348..420 => (55., 86.),
            420..447 => (256., 20.),
            _ => (292., 180.),
        };
        let f = demo.interactive(x, y, false);
        gfx.render(f, &demo.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        reel.write_all(&pixels).unwrap();
    }
    drop(reel);
    let mut tools_reel = std::io::BufWriter::new(std::fs::File::create("target/m34.bgra").unwrap());
    demo.data.tools.graph.demo();
    demo.data.tools.options = [true, true, false];
    demo.data.tools.toggles = [true, false, false];
    demo.data.tools.screen = "显示器 1 / 1".into();
    for i in 0..540 {
        demo.advance(21. + i as f64 / 60.);
        match i {
            0 => demo.set(Mode::Panel),
            90 => demo.set(Mode::More),
            151 => demo.set(Mode::Monitor),
            240 => demo.set(Mode::Find),
            301 => demo.set(Mode::Preferences),
            370 => demo.set(Mode::Interaction),
            415 => demo.data.tools.options[2] = true,
            441 => demo.set(Mode::Monitor),
            446 => demo.set(Mode::Find),
            451 => demo.set(Mode::More),
            495 => {
                demo.data.tools.show_load = true;
                demo.set(Mode::Music);
            }
            _ => {}
        }
        let (x, y) = match i {
            0..48 => (CX, 20.),
            48..74 => (CX + 4. * (i - 48) as f32, 20.),
            74..90 => (256., 20.),
            90..151 => (119., 70.),
            151..240 => (100., 90.),
            370..430 => (245., 135.),
            _ => (CX, 78.),
        };
        let f = demo.interactive(x, y, false);
        gfx.render(f, &demo.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        tools_reel.write_all(&pixels).unwrap();
    }
    drop(tools_reel);
    let mut sim = App::new();
    sim.home = Mode::Dual;
    sim.motion = Motion::new(Mode::Dual);
    sim.collapse_on_leave = false;
    sim.data.track = 1;
    sim.data.pos = 73.;
    sim.data.status = tabs::Reading {
        battery: Some(82),
        online: Some(true),
    };
    let mut movie = std::io::BufWriter::new(std::fs::File::create("target/notices.bgra").unwrap());
    for i in 0..780 {
        sim.advance(i as f64 / 60.);
        match i {
            24 | 508 => sim.notices.push(sim.wall(), notices::Card::sample(false)),
            114 => sim.notices.push(sim.wall(), notices::Card::sample(true)),
            402 => sim.set(Mode::Panel),
            605 => sim.dismiss_notice(),
            684 => sim.set(Mode::Timer),
            733 => sim.set(Mode::Status),
            _ => {}
        }
        sim.notice_tick(false);
        let (x, y) = match i {
            445..508 => (56., 19.),
            640..684 => (228., 19.),
            684..780 => (228., 19.),
            _ => (299., 180.),
        };
        let f = sim.interactive(x, y, false);
        gfx.render(f, &sim.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        movie.write_all(&pixels).unwrap();
    }
    drop(movie);
    let mut watch = App::new();
    watch.collapse_on_leave = false;
    watch.motion = Motion::new(Mode::Music);
    watch.home = Mode::Dual;
    let mut demo = std::io::BufWriter::new(std::fs::File::create("target/countdown.bgra").unwrap());
    for i in 0..420 {
        watch.advance(i as f64 / 60.);
        if i == 30 {
            watch.data.timer = 4.;
            watch.data.countdown = 4;
            watch.set(Mode::Dual);
        }
        if i == 95 {
            watch.set(Mode::Timer);
        }
        if i == 185 {
            watch.set(Mode::Dual);
        }
        if i == 270 {
            watch.data.timer = 0.;
            watch.data.running = false;
            watch.data.expired = true;
            watch.set(Mode::Timer);
        }
        if i == 366 {
            watch.set(Mode::Music);
        }
        let f = watch.interactive(299., 180., false);
        gfx.render(f, &watch.data)?;
        let pixels = gfx.capture()?;
        check_camera(&pixels);
        demo.write_all(&pixels).unwrap();
    }
    std::fs::write("pointer.csv", log).map_err(|_| windows::core::Error::from_thread())?;
    std::fs::write("frames.bgra", bytes).map_err(|_| windows::core::Error::from_thread())?;
    Ok(())
}
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--claude-permission") => {
            approval::hook();
            return;
        }
        Some("--settings-capture") => {
            settings::capture().unwrap();
            return;
        }
        Some("--health-check") => {
            if distribution::health().is_err() {
                std::process::exit(1);
            }
            use std::io::Write;
            let _ = std::io::stdout().write_all(distribution::VERSION.as_bytes());
            return;
        }
        Some("--check-preview") => {
            use std::io::Write;
            let _ = std::io::stdout().write_all(distribution::check_status().as_bytes());
            return;
        }
        None | Some("--startup") if unsafe { FindWindowW(CLASS, TITLE) }.is_err() => {
            let _ = distribution::apply();
        }
        _ => (),
    }
    if let Some(arg) = std::env::args().nth(1)
        && matches!(
            arg.as_str(),
            "--register-notices" | "--ask-notices" | "--notice-status" | "--notice-probe"
        )
    {
        identity::helper(&arg);
        return;
    }
    if std::env::args().any(|v| v == "--timer-plugin") {
        timer::process();
        return;
    }
    if let Err(e) = run() {
        let msg = format!("Island Motion M4 预览 · {e:?}");
        if std::env::args().any(|a| a == "--capture") {
            let _ = std::fs::write("capture.err", msg);
        } else {
            unsafe {
                MessageBoxW(None, &HSTRING::from(msg), TITLE, MB_ICONERROR);
            }
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
#[test]
#[ignore = "Manual DirectComposition capture, requires a Windows desktop and FFmpeg"]
fn record_sample() {
    run().unwrap()
}

#[cfg(test)]
fn check_transitions(renderer: &mut Renderer) -> Result<()> {
    let mut a = App::new();
    // A shared album must be visible on every frame, including maximum blur.
    for (from, to) in [
        (Mode::Music, Mode::Panel),
        (Mode::Panel, Mode::Music),
        (Mode::Dual, Mode::Panel),
    ] {
        let mut motion = Motion::new(from);
        motion.go(to, 0.);
        for i in 0..=36 {
            let f = motion.frame(i as f64 / 120.);
            renderer.render(f, &a.data)?;
            let pixels = renderer.capture()?;
            check_camera(&pixels);
            let lit = |left: usize, right: usize, top: usize, bottom: usize| {
                (top..bottom)
                    .flat_map(|y| (left..right).map(move |x| (600 * y + x) * 4))
                    .filter(|&k| pixels[k + 2] > 95)
                    .count()
            };
            assert!(
                lit((f.g.left() * 2.) as usize, 263, 16, 140) > 50,
                "cover missing {from:?} at {i}"
            );
            if to == Mode::Panel && i == 18 {
                assert!(
                    lit(165, 435, 146, 278) > 100,
                    "controls missing halfway through"
                );
            }
        }
    }
    a.command(8);
    a.advance(1.);
    a.click(214., TOP + 108.);
    assert_eq!(a.motion.target, Mode::Music);
    a.command(8);
    a.advance(2.);
    a.click(CX + 62. * PANEL_SCALE, TOP + 108. * PANEL_SCALE);
    assert_eq!(a.data.track, 1);
    assert_eq!(a.motion.target, Mode::Panel);
    for i in 0..31 {
        a.advance(2. + i as f64 / 60.);
        let f = a.interactive(CX, 65., false);
        renderer.render(f, &a.data)?;
        let pixels = renderer.capture()?;
        check_camera(&pixels);
        assert!(
            (40..116).any(|y| (100..180).any(|x| pixels[(600 * y + x) * 4] > 85)),
            "switch {i}"
        );
    }
    Ok(())
}

#[cfg(test)]
fn check_panel_alignment(renderer: &mut Renderer, scale: f32) -> Result<()> {
    let mut data = App::new().data;
    let width = (300. * scale) as usize;
    for track in 0..3 {
        data.track = track;
        renderer.render(Motion::new(Mode::Panel).frame(0.), &data)?;
        let pixels = renderer.capture()?;
        let bottom = |left: f32, right: f32| {
            let rows = ((TOP + 39. * PANEL_SCALE) * scale) as usize
                ..((TOP + 62. * PANEL_SCALE) * scale) as usize;
            rows.rev()
                .find(|row| {
                    ((left * scale) as usize..(right * scale) as usize).any(|col| {
                        let i = (row * width + col) * 4;
                        pixels[i..i + 3].iter().any(|v| *v > 22)
                    })
                })
                .expect("visible cover and artist")
        };
        let art = bottom(35., 70.);
        let artist = bottom(90., 185.);
        println!("scale {scale} track {track} cover {art} artist {artist}");
        assert!(
            art == artist,
            "scale {scale} track {track}: {art} vs {artist}"
        );
    }
    Ok(())
}

#[cfg(test)]
fn video(renderer: &mut Renderer, app: &mut App) -> Result<()> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut encoder = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-s",
            "600x592",
            "-r",
            "60",
            "-i",
            "pipe:0",
            "-an",
            "-vf",
            "format=yuv420p",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "14",
            "-movflags",
            "+faststart",
            "target/M1-preview.mp4",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = encoder.stdin.take().unwrap();
    let bg: Vec<[u8; 3]> = (0..592)
        .flat_map(|y| {
            (0..600).map(move |x| {
                let u = x as f32 / 600.;
                let v = y as f32 / 592.;
                [
                    (236. - 32. * v) as u8,
                    (176. - 38. * u - 62. * v) as u8,
                    (82. + 45. * u - 38. * v) as u8,
                ]
            })
        })
        .collect();
    let captured = (|| -> Result<()> {
        for i in 0..1200 {
            app.advance(i as f64 / 60.);
            renderer.render(app.motion.frame(app.now), &app.data)?;
            let mut frame = renderer.capture()?;
            check_camera(&frame);
            for (pixel, base) in frame.as_chunks_mut::<4>().0.iter_mut().zip(&bg) {
                for j in 0..3 {
                    pixel[j] = pixel[j]
                        .saturating_add(((255 - pixel[3] as u16) * base[j] as u16 / 255) as u8);
                }
                pixel[3] = 255;
            }
            stream.write_all(&frame).unwrap();
        }
        Ok(())
    })();
    drop(stream);
    let status = encoder.wait().unwrap();
    captured?;
    assert!(status.success());
    Ok(())
}
