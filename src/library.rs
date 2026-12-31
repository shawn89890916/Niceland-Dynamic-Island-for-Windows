use crate::{
    editor::{self, SearchEvent},
    motion::Mode,
    obsidian::{self, Action, Note},
};
use std::{
    io::{Read, Write},
    path::Path,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};
pub const TAGS: [&str; 5] = ["无标签", "灵感", "待办", "日记", "项目"];
pub const TYPES: [&str; 7] = ["全部", "文档", "图片", "影音", "压缩", "应用", "目录"];
pub const SORT: [&str; 4] = ["时间", "名称", "路径", "大小"];
type Response = Result<(Vec<Note>, usize), &'static str>;
pub fn reveal(path: &Path) -> Result<(), &'static str> {
    if !path.is_absolute() || !path.exists() {
        return Err("路径已失效");
    }
    std::process::Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|_| "无法定位文件")
}
fn everything(q: &str, filter: usize, sort: usize, asc: bool, port: u16) -> Response {
    let kind = [
        "",
        "ext:pdf;doc;docx;txt;md;xls;xlsx;ppt;pptx;rtf ",
        "ext:jpg;jpeg;png;gif;webp;bmp;heic;svg ",
        "ext:mp3;flac;wav;mp4;mov;mkv;avi;m4a ",
        "ext:zip;rar;7z;gz;tar ",
        "ext:exe;lnk;msi ",
        "folder:",
    ][filter];
    let order = ["date_modified", "name", "path", "size"][sort];
    let query = obsidian::encode(&format!("{kind}{q}"));
    let error = "请开启 Everything HTTP 服务";
    let timeout = Duration::from_secs(3);
    let mut socket = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), timeout)
        .map_err(|_| error)?;
    socket.set_read_timeout(Some(timeout)).map_err(|_| error)?;
    write!(socket,"GET /?json=1&count=100&path_column=1&sort={order}&ascending={}&search={query} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n",asc as u8).map_err(|_|error)?;
    let mut data = String::new();
    socket
        .take(2_000_000)
        .read_to_string(&mut data)
        .map_err(|_| error)?;
    let (header, body) = data.split_once("\r\n\r\n").ok_or(error)?;
    if !header.lines().next().is_some_and(|s| s.contains(" 200 ")) {
        return Err("请检查端口与访问权限");
    }
    let v: serde_json::Value = serde_json::from_str(body).map_err(|_| error)?;
    let rows = v["results"]
        .as_array()
        .ok_or(error)?
        .iter()
        .filter_map(|row| {
            let title = row["name"].as_str()?;
            let path = Path::new(row["path"].as_str()?).join(title);
            if !path.is_absolute() {
                return None;
            }
            Some(Note {
                title: title.to_owned(),
                path: path.to_string_lossy().into_owned(),
                time: String::new(),
            })
        })
        .collect();
    Ok((rows, v["totalResults"].as_u64().unwrap_or(0) as usize))
}
#[derive(Default)]
pub struct Panel {
    pub obs: obsidian::Panel,
    pub files: Vec<Note>,
    pub query: String,
    pub index: usize,
    pub first: usize,
    pub marker: (f32, f32),
    pub reduced: bool,
    pub filter: usize,
    pub sort: usize,
    pub asc: bool,
    pub status: String,
    mode: Option<Mode>,
    input: Option<Receiver<SearchEvent>>,
    due: Option<Instant>,
    worker: Option<Receiver<Response>>,
    pub changed: Option<Instant>,
    pub open_after: bool,
    pub tag: usize,
    draft: String,
    writing: Option<Receiver<Option<String>>>,
    pub port: u16,
}
impl Panel {
    #[cfg(test)]
    pub fn poll_fixture(&mut self, mode: Mode) {
        self.mode = Some(mode);
        self.obs.vault = "我的知识库".into();
        let notes = self.notes();
        let list = if notes {
            &mut self.obs.notes
        } else {
            &mut self.files
        };
        for title in [
            "动效设计与交互记录 · 第四阶段测试",
            "Niceland",
            "每周计划",
            "音乐播放器",
        ] {
            list.push(Note {
                title: title.into(),
                time: "12/28 09:30".into(),
                path: format!("Documents/Notes/{title}.md"),
            });
        }
    }
    pub fn active(&self) -> bool {
        self.input.is_some() || self.writing.is_some()
    }
    fn notes(&self) -> bool {
        self.mode == Some(Mode::Obsidian)
    }
    pub fn rows(&self) -> &[Note] {
        if self.notes() {
            &self.obs.notes
        } else {
            &self.files
        }
    }
    pub fn animate(&mut self, dt: f32, snap: bool) -> bool {
        self.reduced = snap;
        let n = self.rows().len();
        self.first = self
            .first
            .min(n.saturating_sub(4))
            .min(self.index)
            .max(self.index.saturating_sub(3));
        let goal = (self.index - self.first) as f32;
        let (x, v) = self.marker;
        if snap || ((goal - x).abs() < 0.002 && v.abs() < 0.04) {
            self.marker = (goal, 0.);
            return false;
        }
        self.marker = crate::motion::spring(x, v, goal, 37., 0.84, dt);
        true
    }
    pub fn set_port(&mut self, port: u16) {
        if self.port != port {
            self.port = port;
            if self.mode == Some(Mode::Everything) {
                self.schedule();
            }
        }
    }
    pub fn step(&mut self, down: bool) {
        self.index = if down {
            (self.index + 1).min(self.rows().len().saturating_sub(1))
        } else {
            self.index.saturating_sub(1)
        };
    }
    fn schedule(&mut self) {
        self.index = 0;
        self.worker = None;
        self.due = Some(Instant::now() + Duration::from_millis(145));
        self.status = "搜索中…".into();
    }
    fn close(&mut self) {
        if self.input.take().is_some() {
            editor::close_search();
        }
    }
    fn open(&mut self, i: usize, folder: bool) {
        if self.due.is_some() || self.worker.is_some() || self.obs.busy && self.notes() {
            return;
        }
        let Some(row) = self.rows().get(i) else {
            return;
        };
        let path = row.path.clone();
        self.close();
        if self.notes() {
            self.obs.send(if folder {
                Action::Reveal(path)
            } else {
                Action::Open(path)
            });
        } else if folder {
            if let Err(e) = reveal(Path::new(&path)) {
                self.status = e.into();
            }
        } else {
            use windows::{
                Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
                core::{HSTRING, w},
            };
            if !Path::new(&path).exists()
                || unsafe {
                    ShellExecuteW(
                        None,
                        w!("open"),
                        &HSTRING::from(path),
                        None,
                        None,
                        SW_SHOWNORMAL,
                    )
                    .0 as isize
                } <= 32
            {
                self.status = "无法打开文件".into();
            }
        }
    }
    pub fn click(&mut self, x: f32, y: f32) {
        if self.writing.is_some() {
            return;
        }
        if self.notes() && y >= 202. && x > 202. {
            self.tag = (self.tag + 1) % TAGS.len();
            return;
        }
        if y < 27. {
            if self.notes() {
                let a = if x < 115. {
                    Action::NextVault
                } else if x < 180. {
                    return;
                } else if x < 210. {
                    Action::Choose
                } else if x < 246. {
                    Action::Vault
                } else {
                    Action::Daily
                };
                self.close();
                self.query.clear();
                self.index = 0;
                self.due = None;
                self.obs.send(a);
            } else if x > 180. {
                self.schedule();
            }
        } else if y < 60. {
            if x < 157. {
                if !self.active() {
                    self.query.clear();
                    self.schedule();
                    self.input = Some(editor::input(true));
                }
            } else if self.notes() {
                if self.obs.busy {
                    return;
                }
                self.close();
                self.due = None;
                if x < 221. {
                    if !self.query.trim().is_empty() {
                        self.obs.send(Action::SearchApp(self.query.clone()));
                    }
                } else {
                    let mut body = if self.draft.is_empty() {
                        self.query.clone()
                    } else {
                        self.draft.clone()
                    };
                    if self.tag != 0 && self.draft.is_empty() {
                        body.push_str(&format!("\n\n#{}", TAGS[self.tag]));
                    }
                    self.writing = Some(editor::open(Mode::Obsidian, body));
                }
            } else {
                if x < 198. {
                    self.filter = (self.filter + 1) % 7;
                } else if x < 247. {
                    self.sort = (self.sort + 1) % 4;
                } else {
                    self.asc = !self.asc;
                }
                self.schedule();
            }
        } else if (62. ..202.).contains(&y) {
            let i = self.first + ((y - 62.) / 35.) as usize;
            self.open(i, x >= 244.);
        }
    }
    pub fn poll(&mut self, target: Mode) -> bool {
        let mode = matches!(target, Mode::Everything | Mode::Obsidian).then_some(target);
        let mut dirty = self.obs.poll();
        if let Some(rx) = &self.writing
            && let Ok(value) = rx.try_recv()
        {
            self.writing = None;
            dirty = true;
            if let Some(body) = value
                && !body.trim().is_empty()
            {
                self.draft = body;
                self.index = 0;
                self.obs
                    .send(Action::Capture(self.draft.clone(), self.open_after));
            }
        }
        if dirty && matches!(self.obs.status.as_str(), "速记已保存" | "已保存，打开失败")
        {
            self.draft.clear();
        }
        if dirty
            && self.notes()
            && matches!(self.obs.status.as_str(), "速记已保存" | "已保存，打开失败")
        {
            self.query.clear();
        }
        if dirty {
            self.index = self.index.min(self.rows().len().saturating_sub(1));
            self.changed = Some(Instant::now());
        }
        if self.mode != mode {
            self.close();
            self.mode = mode;
            self.query.clear();
            self.worker = None;
            self.due = None;
            self.index = 0;
            dirty = true;
            if self.notes() {
                if self.writing.is_none() {
                    self.obs.send(Action::Refresh);
                }
            } else if mode.is_some() {
                self.schedule();
            }
        }
        if mode.is_none() {
            return dirty;
        }
        while let Some(rx) = &self.input {
            let event = match rx.try_recv() {
                Ok(e) => e,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.input = None;
                    return true;
                }
            };
            dirty = true;
            match event {
                SearchEvent::Ready => (),
                SearchEvent::Text(s) => {
                    self.query = s;
                    self.schedule();
                }
                SearchEvent::Cancel => self.input = None,
                SearchEvent::Step(next) => self.step(next),
                SearchEvent::Enter => self.open(self.index, false),
            }
        }
        if self.due.is_some_and(|t| Instant::now() >= t) {
            self.due = None;
            dirty = true;
            if self.notes() {
                self.obs.send(Action::Search(self.query.clone()));
            } else {
                let (tx, rx) = channel();
                self.worker = Some(rx);
                let (q, f, s, a, p) = (
                    self.query.clone(),
                    self.filter,
                    self.sort,
                    self.asc,
                    self.port,
                );
                std::thread::spawn(move || {
                    let _ = tx.send(everything(&q, f, s, a, if p == 0 { 8080 } else { p }));
                });
            }
        }
        if let Some(rx) = &self.worker
            && let Ok(result) = rx.try_recv()
        {
            self.worker = None;
            self.changed = Some(Instant::now());
            dirty = true;
            self.index = 0;
            match result {
                Ok((rows, count)) => {
                    self.files = rows;
                    self.status = format!("{} / {count} 项", self.files.len());
                }
                Err(e) => {
                    self.files.clear();
                    self.status = e.into();
                }
            }
        }
        dirty
            || self
                .changed
                .is_some_and(|t| t.elapsed().as_secs_f32() < 0.32)
    }
}
#[test]
#[ignore]
fn local_index() {
    let (rows, _) = everything("IslandMotion.exe", 5, 0, false, 8080).unwrap();
    assert!(
        rows.iter()
            .any(|r| r.title == "IslandMotion.exe" && Path::new(&r.path).is_file())
    );
}

#[test]
fn scroll_reverses_without_jumping() {
    let mut p = Panel::default();
    p.poll_fixture(Mode::Everything);
    for i in 0..7 {
        p.files.push(Note {
            title: i.to_string(),
            path: String::new(),
            time: String::new(),
        });
    }
    for _ in 0..7 {
        p.step(true);
        p.animate(0.016, false);
    }
    assert_eq!(p.first, 4);
    let x = p.marker.0;
    p.step(false);
    p.animate(0.001, false);
    assert!((x - p.marker.0).abs() < 0.1);
    assert_eq!(p.first, 4);
    p.animate(0., true);
    assert_eq!(p.marker, (2., 0.));
}
