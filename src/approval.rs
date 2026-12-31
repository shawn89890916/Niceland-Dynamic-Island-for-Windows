use crate::{App, Mode};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::PIPE_ACCESS_DUPLEX,
        System::{Pipes::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, PWSTR},
};
fn name(pid: u32) -> HSTRING {
    format!(r"\\.\pipe\Niceland.Approval.{pid}").into()
}
fn same_binary(pid: u32) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = vec![0; 32768];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        ok.is_ok()
            && std::env::current_exe().is_ok_and(|e| {
                e == std::path::Path::new(&String::from_utf16_lossy(&buf[..n as usize]))
            })
    }
}
const MAX: usize = 64000;
fn request(raw: &[u8]) -> Option<Value> {
    let v: Value = serde_json::from_slice(raw).ok()?;
    let tool = v["tool_name"].as_str()?;
    (raw.len() <= MAX
        && v["hook_event_name"] == "PermissionRequest"
        && v["session_id"].as_str().is_some_and(|s| !s.is_empty())
        && v["tool_input"].is_object()
        && !tool.is_empty()
        && !matches!(tool, "AskUserQuestion" | "ExitPlanMode"))
    .then_some(v)
}
fn response(v: &Value, choice: u8) -> Value {
    let decision = match choice {
        1 => json!({"behavior":"deny","message":"User denied this request in Niceland."}),
        2 => json!({"behavior":"allow"}),
        3 if v["permission_suggestions"]
            .as_array()
            .is_some_and(|s| !s.is_empty()) =>
        {
            json!({"behavior":"allow","updatedPermissions":v["permission_suggestions"]})
        }
        _ => return json!({}),
    };
    json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":decision}})
}
fn client(raw: &[u8]) -> Option<Value> {
    let mut pid = 0;
    unsafe {
        let h = FindWindowW(crate::CLASS, crate::TITLE).ok()?;
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    exchange(raw, pid)
}
fn exchange(raw: &[u8], pid: u32) -> Option<Value> {
    let v = request(raw)?;
    if !same_binary(pid) {
        return None;
    }
    let mut file = (0..12).find_map(|i| {
        if i != 0 {
            std::thread::sleep(Duration::from_millis(25));
        }
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(name(pid).to_string())
            .ok()
    })?;
    let mut remote = 0;
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut remote).ok()?;
    }
    if remote != pid {
        return None;
    }
    file.write_all(&(raw.len() as u32).to_le_bytes()).ok()?;
    file.write_all(raw).ok()?;
    let mut b = [0];
    file.read_exact(&mut b).ok()?;
    Some(response(&v, b[0]))
}
pub fn hook() {
    let mut bytes = Vec::new();
    let _ = std::io::stdin()
        .take(MAX as u64 + 1)
        .read_to_end(&mut bytes);
    let _ = writeln!(std::io::stdout(), "{}", client(&bytes).unwrap_or(json!({})));
}
pub fn hit(x: f32, y: f32) -> Option<usize> {
    if (181. ..203.).contains(&y) && (88. ..223.).contains(&x) {
        return Some(0);
    }
    if !(148. ..174.).contains(&y) {
        return None;
    }
    [(22., 102.), (108., 192.), (198., 278.)]
        .iter()
        .position(|&(l, r)| (l..r).contains(&x))
        .map(|v| v + 1)
}
pub struct Pending {
    pub tool: String,
    pub preview: String,
    pub cwd: String,
    pub always: bool,
    details: String,
    rules: String,
    tx: Sender<u8>,
    alive: Arc<AtomicBool>,
    started: Instant,
}
impl Pending {
    pub fn seconds(&self) -> u64 {
        540u64.saturating_sub(self.started.elapsed().as_secs())
    }
}
fn serve(mut f: File, tx: mpsc::SyncSender<Pending>) -> Option<()> {
    let handle = HANDLE(f.as_raw_handle());
    let mut pid = 0;
    unsafe {
        GetNamedPipeClientProcessId(handle, &mut pid).ok()?;
    }
    if !same_binary(pid) {
        return None;
    }
    let mut n = [0; 4];
    f.read_exact(&mut n).ok()?;
    let n = u32::from_le_bytes(n) as usize;
    if n > MAX {
        return None;
    }
    let mut raw = vec![0; n];
    f.read_exact(&mut raw).ok()?;
    let v = request(&raw)?;
    let (reply, rx) = mpsc::channel();
    let alive = Arc::new(AtomicBool::new(true));
    let started = Instant::now();
    let details=serde_json::to_string_pretty(&json!({"tool_name":v["tool_name"],"cwd":v["cwd"],"session_id":v["session_id"],"tool_input":v["tool_input"]})).ok()?;
    let rules = serde_json::to_string_pretty(&v["permission_suggestions"]).ok()?;
    if details.len() + rules.len() > 29000 {
        return None;
    }
    tx.try_send(Pending {
        tool: v["tool_name"].as_str()?.into(),
        preview: v["tool_input"].to_string(),
        cwd: v["cwd"].as_str().unwrap_or("").into(),
        always: v["permission_suggestions"]
            .as_array()
            .is_some_and(|s| !s.is_empty()),
        details,
        rules,
        tx: reply,
        alive: alive.clone(),
        started,
    })
    .ok()?;
    let answer = loop {
        if started.elapsed().as_secs() >= 540
            || unsafe { PeekNamedPipe(handle, None, 0, None, None, None) }.is_err()
        {
            break 0;
        }
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(code) => break code,
            Err(mpsc::RecvTimeoutError::Disconnected) => break 0,
            _ => (),
        }
    };
    alive.store(false, Ordering::Release);
    f.write_all(&[answer]).ok()?;
    let _ = f.sync_all();
    Some(())
}
pub fn start() -> Receiver<Pending> {
    let (tx, rx) = mpsc::sync_channel(6);
    std::thread::spawn(move || unsafe {
        loop {
            let h = CreateNamedPipeW(
                &name(std::process::id()),
                PIPE_ACCESS_DUPLEX,
                PIPE_REJECT_REMOTE_CLIENTS,
                8,
                256,
                65536,
                0,
                None,
            );
            if h.is_invalid() {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            let file = File::from_raw_handle(h.0);
            if let Err(e) = ConnectNamedPipe(h, None)
                && e.code() != ERROR_PIPE_CONNECTED.to_hresult()
            {
                continue;
            }
            let sender = tx.clone();
            std::thread::spawn(move || {
                serve(file, sender);
            });
        }
    });
    rx
}
#[derive(Default)]
pub struct Desk {
    pub current: Option<Pending>,
    pub since: f32,
    pub confirming: bool,
    confirm: Option<(u8, Receiver<Option<String>>)>,
    last: u64,
}
impl Desk {
    pub fn choose(&mut self, code: u8) {
        let Some(p) = &self.current else {
            return;
        };
        if p.started.elapsed() < Duration::from_millis(350)
            || self.confirming
            || !p.alive.load(Ordering::Acquire)
            || p.seconds() == 0
        {
            return;
        }
        if code < 2 {
            let _ = p.tx.send(code);
            self.current = None;
            return;
        }
        let mut text = p.details.clone();
        if code == 3 {
            if !p.always {
                return;
            }
            text.push_str("\n\nupdatedPermissions\n");
            text.push_str(&p.rules);
        }
        let text = text
            .chars()
            .flat_map(|c| match c {
                '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
                | '\u{200b}'..='\u{200f}'
                | '\u{feff}' => c.escape_unicode().to_string().chars().collect::<Vec<_>>(),
                _ => vec![c],
            })
            .collect::<String>();
        if text.encode_utf16().count() > 30000 {
            return;
        }
        self.confirming = true;
        self.confirm = Some((code, crate::editor::review(text, code == 3)));
    }
}
pub fn poll(rx: &Receiver<Pending>, a: &mut App) {
    let desk = &mut a.data.tools.approval;
    if let Some((code, rx)) = &desk.confirm
        && let Ok(value) = rx.try_recv()
    {
        if value.is_some()
            && let Some(p) = desk.current.take()
            && p.alive.load(Ordering::Acquire)
            && p.seconds() != 0
        {
            let _ = p.tx.send(*code);
        }
        desk.confirming = false;
        desk.confirm = None;
        a.dirty = true;
    }
    if let Some(p) = &desk.current {
        if !p.alive.load(Ordering::Acquire) || p.seconds() == 0 {
            desk.current = None;
            desk.confirm = None;
            desk.confirming = false;
            a.dirty = true;
        } else if desk.last != p.seconds() || a.data.time - desk.since < 0.4 {
            desk.last = p.seconds();
            a.dirty |= a.motion.target == Mode::Agents;
        }
    }
    while desk.current.is_none() {
        let Ok(p) = rx.try_recv() else {
            return;
        };
        if !p.alive.load(Ordering::Acquire) || p.seconds() == 0 {
            continue;
        }
        desk.since = if a.reduced { -2. } else { a.data.time };
        desk.current = Some(p);
        a.dirty = true;
        if a.motion.target == Mode::Agents {
            a.data.tools.agent.select(1);
        } else {
            a.notices.push(
                a.wall(),
                crate::notices::Card {
                    app_id: "local.agent.1".into(),
                    source: "Claude".into(),
                    title: "等待权限审批".into(),
                    body: "点击查看请求，未操作不会授权".into(),
                    count: 1,
                    ..Default::default()
                },
            );
        }
        break;
    }
}
#[test]
fn explicit_decision() {
    let input = json!({"hook_event_name":"PermissionRequest","tool_name":"Read","session_id":"demo","tool_input":{"file_path":"example.txt"}});
    assert!(request(input.to_string().as_bytes()).is_some());
    assert_eq!(response(&input, 0), json!({}));
    assert_eq!(response(&input, 3), json!({}));
    assert_eq!(
        response(&input, 1)["hookSpecificOutput"]["decision"]["behavior"],
        "deny"
    );
    assert_eq!(
        response(&input, 2)["hookSpecificOutput"]["decision"]["behavior"],
        "allow"
    );
}

#[cfg(test)]
pub fn demo() -> Pending {
    Pending {
        tool: "Read".into(),
        cwd: "D:/Studio/Niceland".into(),
        preview: r#"{"file_path":"src/main.rs"}"#.into(),
        always: true,
        details: String::new(),
        rules: String::new(),
        tx: mpsc::channel().0,
        alive: Arc::new(AtomicBool::new(true)),
        started: Instant::now(),
    }
}
#[test]
fn pipe_roundtrip() {
    let rx = start();
    let send = |id| {
        std::thread::spawn(move || {
            exchange(json!({"session_id":"demo","tool_name":"Read","tool_input":{"index":id},"hook_event_name":"PermissionRequest"}).to_string().as_bytes(),std::process::id())
        })
    };
    let one = send(1);
    let two = send(2);
    for _ in 0..2 {
        let ticket = rx
            .recv_timeout(Duration::from_secs(4))
            .expect("hook connected");
        ticket
            .tx
            .send(if ticket.preview.contains('1') { 1 } else { 0 })
            .unwrap();
    }
    assert_eq!(
        one.join().unwrap().unwrap()["hookSpecificOutput"]["decision"]["behavior"],
        "deny"
    );
    assert_eq!(two.join().unwrap().unwrap(), json!({}));
    let mut expired = demo();
    expired.started -= Duration::from_secs(541);
    assert_eq!(expired.seconds(), 0);
}

#[test]
fn cancel_never_grants() {
    let mut d = Desk {
        current: Some(demo()),
        ..Default::default()
    };
    d.current.as_mut().unwrap().started -= Duration::from_secs(1);
    assert_eq!(hit(105., 150.), None);
    d.choose(2);
    let (_, pending) = d.confirm.unwrap();
    assert!(
        pending
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .is_none()
    );
}
