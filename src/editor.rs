use super::*;
use std::sync::mpsc::{Receiver, channel};
pub fn open(mode: Mode, initial: String) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let result = unsafe { dialog(mode, &initial, None) };
        let _ = tx.send(result.unwrap_or_default());
    });
    rx
}
unsafe extern "system" fn editor_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_COMMAND if w.0 == 1 || w.0 == 2 => {
                let _ = PostMessageW(Some(h), WM_APP, w, l);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}
pub fn review(text: String, always: bool) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(
            unsafe { dialog(Mode::Agents, &text, Some(always as usize)) }.unwrap_or_default(),
        );
    });
    rx
}
pub fn field(id: usize, text: String) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(unsafe { dialog(Mode::Everything, &text, Some(id)) }.unwrap_or_default());
    });
    rx
}
unsafe fn dialog(mode: Mode, initial: &str, field: Option<usize>) -> Result<Option<String>> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let name = w!("IslandRust.NativeDocument");
        let class = WNDCLASSW {
            lpfnWndProc: Some(editor_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut _),
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        let review = mode == Mode::Agents;
        let timer = mode == Mode::Timer || field.is_some() && !review;
        let (title, hint) = match mode {
            Mode::Agents if field == Some(1) => (
                "Claude Code · 确认规则",
                "确认后将允许本次操作，并把下方 updatedPermissions 中的规则交给 Claude Code 保存。",
            ),
            Mode::Agents => (
                "Claude Code · 核对请求",
                "请核对工作目录、工具和完整参数。确认仅允许这一次操作。",
            ),
            Mode::Everything if field.is_some() => {
                let id = field.unwrap_or_default();
                (
                    crate::options::FIELD_NAMES[id - 74],
                    match id {
                        74 => "本机 HTTP 服务端口，范围 1–65535。请与 Everything 的设置保持一致。",
                        75 | 77 => "填写知识库内的相对目录，例如 工作/日记。留空使用默认目录。",
                        _ => "使用 YYYY、MM、DD、HH、mm、ss，不含 .md 后缀。留空使用默认格式。",
                    },
                )
            }
            Mode::Timer => (
                "自定义倒计时",
                "输入分钟数（1–1440）或结束时刻（如 18:30）。已过的时刻按次日计算。",
            ),
            Mode::Obsidian => (
                "Obsidian · 闪念速记",
                "保存到当前知识库，可输入多行 Markdown 和 #标签。",
            ),
            Mode::Memo => (
                "灵动速记",
                "每行一条，支持 #标签 和 - [ ] 待办。可直接粘贴 Markdown。",
            ),
            Mode::Agenda => (
                "编辑课表",
                "周几或日期 | 08:00 | 08:45 | 课名 | 教室     例外日停课用 2027-01-01 | -",
            ),
            _ => (
                "提词器",
                "粘贴或编辑文稿。保存后回到开头，点击开始才会播放。",
            ),
        };
        let s = GetDpiForSystem() as f32 / 96.;
        let q = |v: i32| (v as f32 * s) as i32;
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            name,
            &HSTRING::from(title),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            (GetSystemMetrics(SM_CXSCREEN) - q(570)) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - q(if timer { 190 } else { 402 })) / 2,
            q(570),
            q(if timer { 190 } else { 402 }),
            None,
            None,
            Some(instance),
            None,
        )?;
        let dark = 1i32;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            4,
        );
        let font = CreateFontW(
            -q(14),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Microsoft YaHei UI"),
        );
        let add = |class: PCWSTR,
                   text: &str,
                   style: WINDOW_STYLE,
                   id: usize,
                   x,
                   y,
                   width,
                   height|
         -> Result<HWND> {
            let child = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | style,
                q(x),
                q(y),
                q(width),
                q(height),
                Some(h),
                Some(HMENU(id as *mut _)),
                Some(instance),
                None,
            )?;
            SendMessageW(
                child,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
            Ok(child)
        };
        add(w!("STATIC"), hint, WINDOW_STYLE(0), 4, 18, 14, 518, 35)?;
        let edit = add(
            w!("EDIT"),
            &initial.replace('\n', "\r\n"),
            if timer {
                WS_TABSTOP | WS_BORDER
            } else {
                WS_TABSTOP
                    | WS_VSCROLL
                    | WS_BORDER
                    | WINDOW_STYLE((ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32)
            },
            3,
            18,
            52,
            516,
            if timer { 32 } else { 244 },
        )?;
        if review {
            SendMessageW(edit, 0x00CF, Some(WPARAM(1)), None);
        }
        SendMessageW(edit, 0x00c5, Some(WPARAM(500000)), None);
        add(
            w!("BUTTON"),
            "取消",
            WS_TABSTOP,
            2,
            354,
            if timer { 100 } else { 312 },
            84,
            32,
        )?;
        add(
            w!("BUTTON"),
            if review {
                if field == Some(1) {
                    "允许并保存"
                } else {
                    "允许一次"
                }
            } else if mode == Mode::Timer {
                "开始"
            } else {
                "保存"
            },
            WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
            1,
            450,
            if timer { 100 } else { 312 },
            84,
            32,
        )?;
        if cfg!(test) {
            PostMessageW(
                Some(h),
                WM_COMMAND,
                WPARAM(if review { 2 } else { 1 }),
                LPARAM(0),
            )?;
        } else {
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(edit));
            if timer {
                SendMessageW(edit, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        }
        let mut msg = MSG::default();
        let mut answer = None;
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_APP && msg.hwnd == h {
                if msg.wParam.0 == 1 {
                    let mut buffer = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
                    let n = GetWindowTextW(edit, &mut buffer) as usize;
                    let value = String::from_utf16_lossy(&buffer[..n]).replace("\r\n", "\n");
                    if review {
                        answer = Some(String::new());
                        let _ = DestroyWindow(h);
                        continue;
                    }
                    if let Some(id) = field {
                        if !crate::options::valid_field(id, &value) {
                            let _ =
                                MessageBoxW(Some(h), &HSTRING::from(hint), w!("请检查输入"), MB_OK);
                            continue;
                        }
                    } else if timer {
                        if let Some(seconds) =
                            crate::timer::custom(&value, chrono::Local::now().time())
                        {
                            answer = Some(seconds.to_string());
                            let _ = DestroyWindow(h);
                            continue;
                        }
                        if cfg!(test) {
                            let _ = DestroyWindow(h);
                            continue;
                        }
                        let _ = MessageBoxW(
                            Some(h),
                            w!("请输入 1 至 1440 的整数分钟，或 00:00 至 23:59 的结束时刻。"),
                            w!("检查倒计时"),
                            MB_OK,
                        );
                        continue;
                    }
                    if !daily::Daily::valid(mode, &value) {
                        let _ = MessageBoxW(
                            Some(h),
                            w!("请逐行检查日期和起止时间。周一到周日填 1 到 7，例外日填完整日期。"),
                            w!("课表格式"),
                            MB_OK,
                        );
                        continue;
                    }
                    answer = Some(value);
                }
                let _ = DestroyWindow(h);
                continue;
            }
            if !IsDialogMessageW(h, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let _ = DeleteObject(font.into());
        Ok(answer)
    }
}

const QUICK: PCWSTR = w!("IslandRust.MemoEntry");
pub fn quick(text: String) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(unsafe { quick_dialog(&text, None, false) }.unwrap_or_default());
    });
    rx
}
pub fn close_quick(save: bool) {
    unsafe {
        if let Ok(h) = FindWindowW(QUICK, None) {
            let _ = PostMessageW(Some(h), WM_APP, WPARAM(save as usize), LPARAM(0));
        }
    }
}
pub fn locate_quick(bounds: RECT, scale: f32, k: f32) {
    unsafe {
        if let Ok(h) = FindWindowW(QUICK, None) {
            let x = bounds.left + (31. * scale).round() as i32;
            let y = bounds.top + ((TOP + 39. + 20. * k) * scale).round() as i32;
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if r.left != x || r.top != y {
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
        }
    }
}
unsafe extern "system" fn quick_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CTLCOLOREDIT => {
                let dc = HDC(w.0 as *mut _);
                let bg = COLORREF(0x161414);
                let _ = SetBkColor(dc, bg);
                let _ = SetTextColor(dc, COLORREF(0xf5f5f7));
                let _ = SetDCBrushColor(dc, bg);
                LRESULT(GetStockObject(DC_BRUSH).0 as isize)
            }
            WM_ACTIVATE if w.0 & 65535 == 0 => {
                let _ = PostMessageW(Some(h), WM_APP, WPARAM(0), LPARAM(0));
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}
const SEARCH: PCWSTR = w!("IslandRust.ScreenFind");
pub enum SearchEvent {
    Ready,
    Text(String),
    Step(bool),
    Enter,
    Cancel,
}
pub fn search() -> Receiver<SearchEvent> {
    input(false)
}
pub fn input(library: bool) -> Receiver<SearchEvent> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = unsafe { quick_dialog("", Some(&tx), library) };
    });
    rx
}
pub fn close_search() {
    unsafe {
        if let Ok(h) = FindWindowW(SEARCH, None) {
            let _ = PostMessageW(Some(h), WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn locate_search(bounds: RECT, scale: f32, lift: f32) {
    unsafe {
        if let Ok(h) = FindWindowW(SEARCH, None) {
            let x = bounds.left + (48. * scale).round() as i32;
            let y = bounds.top + ((TOP + 33. + lift) * scale).round() as i32;
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_ok() && (x != r.left || y != r.top) {
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
        }
    }
}
unsafe fn quick_dialog(
    text: &str,
    events: Option<&std::sync::mpsc::Sender<SearchEvent>>,
    library: bool,
) -> Result<Option<String>> {
    unsafe {
        let inst = HINSTANCE(GetModuleHandleW(None)?.0);
        let searching = events.is_some();
        let name = if searching { SEARCH } else { QUICK };
        let width = if searching { 104. } else { 202. };
        let class = WNDCLASSW {
            lpfnWndProc: Some(quick_proc),
            hInstance: inst,
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        let owner = if cfg!(test) {
            None
        } else {
            Some(FindWindowW(CLASS, TITLE)?)
        };
        let scale = owner.map(|h| GetDpiForWindow(h) as f32 / 96.).unwrap_or(1.);
        let q = |v: f32| (v * scale).round() as i32;
        let mut rect = RECT::default();
        if let Some(parent) = owner {
            GetWindowRect(parent, &mut rect)?;
        }
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            name,
            if searching {
                w!("屏幕搜索")
            } else {
                w!("灵动速记")
            },
            WS_POPUP,
            rect.left + q(if searching { 48. } else { 31. }),
            rect.top + q(TOP + if searching { 33. } else { 39. }),
            q(width),
            q(19.),
            owner,
            None,
            Some(inst),
            None,
        )?;
        let input = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            &HSTRING::from(text),
            WS_VISIBLE | WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            q(width),
            q(19.),
            Some(h),
            None,
            Some(inst),
            None,
        )?;
        let font = CreateFontW(
            -q(12.),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Microsoft YaHei UI"),
        );
        SendMessageW(
            input,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
        SendMessageW(input, 0xb1, Some(WPARAM(usize::MAX)), Some(LPARAM(-1)));
        if let Some(tx) = events
            && tx.send(SearchEvent::Ready).is_err()
        {
            let _ = DestroyWindow(h);
            let _ = DeleteObject(font.into());
            return Ok(None);
        }
        if cfg!(test) && searching {
            for c in "查找".encode_utf16() {
                PostMessageW(Some(input), WM_CHAR, WPARAM(c as usize), LPARAM(0))?;
            }
            for key in [40, 38, 27] {
                PostMessageW(Some(input), WM_KEYDOWN, WPARAM(key), LPARAM(0))?;
            }
        } else if cfg!(test) {
            PostMessageW(Some(h), WM_APP, WPARAM(1), LPARAM(0))?;
        } else {
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(input));
        }
        let mut answer = None;
        let mut previous = String::new();
        if searching {
            crate::screen::exclude_from_capture(h, true);
            SendMessageW(input, 0xc5, Some(WPARAM(256)), None);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if let Some(tx) = events
                && msg.message == WM_KEYDOWN
                && matches!(msg.wParam.0, 13 | 27 | 38 | 40)
            {
                if msg.wParam.0 == 27 {
                    let _ = tx.send(SearchEvent::Cancel);
                    let _ = DestroyWindow(h);
                    break;
                }
                if library && msg.wParam.0 == 13 {
                    let _ = tx.send(SearchEvent::Enter);
                    continue;
                }
                let shift = windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0;
                let _ = tx.send(SearchEvent::Step(
                    !(msg.wParam.0 == 38 || msg.wParam.0 == 13 && shift),
                ));
                continue;
            }
            let key = msg.message == WM_KEYDOWN && matches!(msg.wParam.0, 13 | 27);
            if key || msg.message == WM_APP && msg.hwnd == h {
                if matches!(msg.wParam.0, 1 | 13) {
                    let mut buf = vec![0; GetWindowTextLengthW(input) as usize + 1];
                    let n = GetWindowTextW(input, &mut buf) as usize;
                    answer = Some(String::from_utf16_lossy(&buf[..n]));
                }
                let _ = DestroyWindow(h);
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if let Some(tx) = events {
                let mut buf = [0u16; 257];
                let n = GetWindowTextW(input, &mut buf) as usize;
                let value = String::from_utf16_lossy(&buf[..n]);
                if value != previous {
                    previous = value.clone();
                    if tx.send(SearchEvent::Text(value)).is_err() {
                        let _ = DestroyWindow(h);
                        break;
                    }
                }
            }
        }
        let _ = DeleteObject(font.into());
        Ok(answer)
    }
}
#[cfg(test)]
#[test]
fn search_input_native() {
    let rx = search();
    let mut text = String::new();
    let mut steps = vec![];
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap() {
            SearchEvent::Text(s) => text = s,
            SearchEvent::Step(v) => steps.push(v),
            SearchEvent::Cancel => break,
            SearchEvent::Ready | SearchEvent::Enter => {}
        }
    }
    assert_eq!(text, "查找");
    assert_eq!(steps, [true, false]);
}
#[test]
fn quick_note() {
    let s = "备忘录 #项目";
    let rx = quick(s.into());
    assert_eq!(
        rx.recv_timeout(std::time::Duration::from_secs(4))
            .unwrap()
            .unwrap(),
        s
    );
}
