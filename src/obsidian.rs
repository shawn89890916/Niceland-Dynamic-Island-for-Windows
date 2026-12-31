use chrono::{DateTime, Local};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::SystemTime,
};
use windows::{
    Win32::{
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, w},
};

pub enum Action {
    Refresh,
    Choose,
    NextVault,
    Search(String),
    Open(String),
    Vault,
    Daily,
    Capture(String, bool),
    Reveal(String),
    SearchApp(String),
}
#[derive(Debug)]
pub struct Note {
    pub title: String,
    pub path: String,
    pub time: String,
}
type Outcome<T> = Result<T, &'static str>;
struct Reply {
    root: PathBuf,
    notes: Option<Vec<Note>>,
    status: String,
}
#[derive(Default)]
pub struct Panel {
    pub vault: String,
    pub notes: Vec<Note>,
    pub busy: bool,
    pub status: String,
    root: PathBuf,
    worker: Option<Receiver<Outcome<Reply>>>,
    pending: Option<String>,
}
impl Panel {
    pub fn send(&mut self, action: Action) {
        if self.busy {
            if let Action::Search(q) = action {
                self.pending = Some(q);
            }
            return;
        }
        self.busy = true;
        self.status.clear();
        let root = self.root.clone();
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(execute(root, action));
        });
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.worker else {
            return false;
        };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("操作中断，请重试"),
            Ok(result) => result,
        };
        self.worker = None;
        self.busy = false;
        match result {
            Err(message) => self.status = message.into(),
            Ok(reply) => {
                self.root = reply.root;
                self.vault = self
                    .root
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if let Some(notes) = reply.notes {
                    self.notes = notes;
                }
                self.status = reply.status;
            }
        }
        if let Some(query) = self.pending.take() {
            self.send(Action::Search(query));
        }
        true
    }
}
fn json(p: &Path) -> Value {
    fs::read(p)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}
pub fn options(app: &Path, id: &str) -> Value {
    let old = json(&app.join("com.heyyczer.dynamicisland/settings.json"));
    old["plugins.installed"]
        .as_array()
        .and_then(|plugins| plugins.iter().find(|i| i["manifest"]["id"] == id))
        .map(|i| i["customSettings"].clone())
        .unwrap_or_default()
}
fn valid(root: &Path) -> bool {
    root.is_absolute() && root.join(".obsidian").is_dir()
}
fn discover(app: &Path, legacy: &Value) -> Vec<PathBuf> {
    let meta = json(&app.join("obsidian/obsidian.json"));
    let mut found = Vec::new();
    if let Some(vaults) = meta["vaults"].as_object() {
        for item in vaults.values() {
            if let Some(path) = item["path"].as_str() {
                found.push((item["ts"].as_i64().unwrap_or(0), PathBuf::from(path)));
            }
        }
    }
    found.sort_by_key(|p| std::cmp::Reverse(p.0));
    let mut list = Vec::new();
    if let Some(p) = legacy["vaultPath"].as_str() {
        list.push(PathBuf::from(p));
    }
    if let Some(name) = legacy["vaultName"].as_str() {
        found.sort_by_key(|(_, p)| p.file_name().is_none_or(|s| s != name));
    }
    for (_, root) in found {
        if !list.contains(&root) {
            list.push(root);
        }
    }
    list.retain(|p| valid(p));
    list
}
fn choose() -> Outcome<PathBuf> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|_| "无法初始化文件夹选择器")?;
        let result = (|| -> windows::core::Result<PathBuf> {
            let dlg: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dlg.SetOptions(
                dlg.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
            )?;
            dlg.SetTitle(w!("选择含 .obsidian 的知识库根目录"))?;
            dlg.Show(None)?;
            let path = dlg.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let value = path.to_string();
            CoTaskMemFree(Some(path.0.cast()));
            Ok(PathBuf::from(value?))
        })();
        CoUninitialize();
        result.map_err(|_| "未选择知识库")
    }
}
pub fn encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
fn launch(uri: String) -> Outcome<()> {
    let ok = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(uri),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as isize
            > 32
    };
    if ok {
        Ok(())
    } else {
        Err("请确认已安装 Obsidian")
    }
}
fn open(path: &Path) -> Outcome<()> {
    launch(format!(
        "obsidian://open?path={}",
        encode(&path.to_string_lossy().replace('\\', "/"))
    ))
}
fn scan(root: &Path, query: &str) -> Outcome<Vec<Note>> {
    let q = query.trim().to_lowercase();
    let mut files = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) if dir == root => return Err("无法读取知识库"),
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.file_attributes() & 0x400 != 0
                || entry.file_name().to_string_lossy().starts_with('.')
            {
                continue;
            }
            let path = entry.path();
            if meta.is_dir() {
                dirs.push(path);
                continue;
            }
            if !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("md"))
            {
                continue;
            }
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let name = rel.to_string_lossy().replace('\\', "/");
            if !q.is_empty() && !name.to_lowercase().contains(&q) {
                continue;
            }
            files.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), name));
        }
    }
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    Ok(files
        .into_iter()
        .take(100)
        .map(|(date, path)| {
            let title = Path::new(&path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let time = DateTime::<Local>::from(date)
                .format("%m/%d %H:%M")
                .to_string();
            Note { title, path, time }
        })
        .collect())
}
// Validate every existing component before writing or opening a vault-relative path.
fn within(root: &Path, relative: &str) -> Outcome<PathBuf> {
    let mut p = root.to_owned();
    for part in relative.split(['/', '\\']) {
        if part.is_empty()
            || part.starts_with('.')
            || part.ends_with([' ', '.'])
            || part.contains(['<', '>', ':', '"', '|', '?', '*'])
            || part.chars().any(char::is_control)
        {
            return Err("无效的笔记路径");
        }
        p.push(part);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.file_attributes() & 0x400 != 0 => return Err("笔记路径包含链接"),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err("无法访问笔记路径"),
            _ => (),
        }
    }
    Ok(p)
}
fn target(root: &Path, legacy: &Value, daily: bool, now: DateTime<Local>) -> Outcome<PathBuf> {
    let prefs = if daily {
        json(&root.join(".obsidian/daily-notes.json"))
    } else {
        Value::Null
    };
    let field = |old: &str, key: &str, default: &str| {
        legacy[old]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| prefs[key].as_str().filter(|s| !s.trim().is_empty()))
            .unwrap_or(default)
            .to_owned()
    };
    let (folder, pattern) = if daily {
        (
            field("dailyFolder", "folder", ""),
            field("dailyDateFormat", "format", "YYYY-MM-DD"),
        )
    } else {
        (
            field("captureFolder", "folder", ""),
            field("captureNameFormat", "format", "YYYY-MM-DD"),
        )
    };
    let mut stem = pattern;
    for (token, fmt) in [
        ("YYYY", "%Y"),
        ("MM", "%m"),
        ("DD", "%d"),
        ("HH", "%H"),
        ("mm", "%M"),
        ("ss", "%S"),
    ] {
        stem = stem.replace(token, &now.format(fmt).to_string());
    }
    if daily && stem.chars().any(|c| c.is_ascii_alphabetic()) {
        return Err("日记格式仅支持 YYYY、MM 和 DD");
    }
    let rel = if folder.is_empty() {
        stem
    } else {
        format!("{}/{}", folder.trim_end_matches(['/', '\\']), stem)
    };
    within(root, &format!("{rel}.md"))
}
fn capture(path: &Path, text: &str, now: DateTime<Local>) -> Outcome<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        return Err("请先输入内容");
    }
    let folder = path.parent().ok_or("笔记路径无效")?;
    fs::create_dir_all(folder).map_err(|_| "无法创建速记目录")?;
    let stem = path.file_stem().ok_or("笔记路径无效")?.to_string_lossy();
    for n in 0..100 {
        let dest = match n {
            0 => path.to_owned(),
            1 => folder.join(format!("{stem} {}.md", now.format("%H-%M-%S"))),
            _ => folder.join(format!("{stem} {}-{n}.md", now.format("%H-%M-%S"))),
        };
        let mut file = match fs::File::create_new(&dest) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("无法新建速记"),
        };
        writeln!(file, "{text}")
            .and_then(|_| file.sync_all())
            .map_err(|_| "写入失败，请检查速记文件")?;
        return Ok(dest);
    }
    Err("同名速记过多，请稍后再试")
}

fn execute(root: PathBuf, action: Action) -> Outcome<Reply> {
    use Action::*;
    let app = PathBuf::from(std::env::var_os("APPDATA").ok_or("无法定位配置")?);
    let mut legacy = options(&app, "com.island.obsidian");
    if !legacy.is_object() {
        legacy = serde_json::json!({});
    }
    let prefs = crate::options::Options::load();
    for (i, key) in crate::options::OBS_KEYS.iter().enumerate() {
        legacy[key] = Value::String(prefs.fields[i + 1].clone());
    }
    let saved = app.join("IslandRust-obsidian-vault.txt");
    let mut root = if valid(&root) {
        root
    } else {
        PathBuf::from(fs::read_to_string(&saved).unwrap_or_default())
    };
    if matches!(action, Choose) {
        root = choose()?;
    } else if !valid(&root) || matches!(action, NextVault) {
        let mut list = discover(&app, &legacy);
        if list.is_empty() {
            return Err("请选择知识库");
        }
        let idx = list
            .iter()
            .position(|p| p == &root)
            .map_or(0, |i| (i + 1) % list.len());
        root = list.remove(idx);
    }
    if !valid(&root) {
        return Err("请选择含 .obsidian 的目录");
    }
    let mut notes = None;
    let mut status = String::new();
    match action {
        Choose | NextVault | Refresh | Search(_) => {
            if matches!(action, Choose | NextVault) {
                fs::write(saved, root.to_string_lossy().as_bytes()).map_err(|_| "无法保存选择")?;
            }
            notes = Some(scan(&root, if let Search(q) = &action { q } else { "" })?);
        }
        Open(rel) => open(&within(&root, &rel)?)?,
        Reveal(rel) => crate::library::reveal(&within(&root, &rel)?)?,
        Vault => launch(format!(
            "obsidian://open?vault={}",
            encode(&root.to_string_lossy())
        ))?,
        SearchApp(q) => launch(format!(
            "obsidian://search?vault={}&query={}",
            encode(&root.to_string_lossy()),
            encode(&q)
        ))?,
        Daily => {
            let now = Local::now();
            let path = target(&root, &legacy, true, now)?;
            if !path.exists() {
                fs::create_dir_all(path.parent().unwrap())
                    .and_then(|_| fs::File::create_new(&path))
                    .map_err(|_| "无法创建日记")?;
            }
            open(&path)?;
            notes = Some(scan(&root, "")?);
        }
        Capture(text, after) => {
            let now = Local::now();
            let saved = capture(&target(&root, &legacy, false, now)?, &text, now)?;
            status = if after && open(&saved).is_err() {
                "已保存，打开失败"
            } else {
                "速记已保存"
            }
            .into();
            notes = Some(scan(&root, "")?);
        }
    }
    Ok(Reply {
        root,
        notes,
        status,
    })
}

#[test]
fn isolated_vault() {
    let root = std::env::temp_dir().join(format!(
        "niceland-notes-{}-{}",
        std::process::id(),
        Local::now().timestamp_micros()
    ));
    fs::create_dir(&root).unwrap();
    let now = Local::now();
    assert!(within(&root, "../bad.md").is_err());
    let path = target(
        &root,
        &serde_json::json!({"captureFolder":"Notes"}),
        false,
        now,
    )
    .unwrap();
    let one = capture(&path, "first", now).unwrap();
    let two = capture(&path, "second", now).unwrap();
    assert_ne!(one, two);
    assert_eq!(fs::read_to_string(&one).unwrap().trim(), "first");
    assert_eq!(scan(&root, "notes/").unwrap().len(), 2);
    fs::remove_file(one).unwrap();
    fs::remove_file(two).unwrap();
    fs::remove_dir(root.join("Notes")).unwrap();
    fs::remove_dir(root).unwrap();
}
