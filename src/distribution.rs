use crate::daily::{root, save};
use ring::{
    digest::{SHA256, digest},
    signature::{ED25519, UnparsedPublicKey},
};
use semver::Version;
use std::{
    fs,
    io::{self, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use winreg::{RegKey, enums::*};
type R<T> = Result<T, Box<dyn std::error::Error>>;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "IslandMotionRust";
const APP: &str = "IslandMotion.preview";
const PKG: &str = "IslandMotion.addons";
const BIN: &[u8] = include_bytes!("../catalog/package.exe");
const META: &[u8] = include_bytes!("../catalog/manifest.json");
const SIG: &[u8] = include_bytes!("../catalog/manifest.sig");
pub const IDS: [&str; 4] = ["clock", "year", "uptime", "week"];
pub const NAMES: [&str; 4] = ["世界时钟", "年度进度", "开机时长", "本周日历"];
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
fn registration(k: &RegKey, set: Option<bool>) -> R<bool> {
    let cmd = format!("\"{}\" --startup", std::env::current_exe()?.display());
    let value = match k.get_value::<String, _>(VALUE) {
        Ok(v) => Some(v),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    if value.as_ref().is_some_and(|s| s != &cmd) {
        return Err("自启项指向其他版本".into());
    }
    if let Some(enabled) = set {
        if enabled {
            k.set_value(VALUE, &cmd)?;
        } else if value.is_some() {
            k.delete_value(VALUE)?;
        }
        return registration(k, None);
    }
    Ok(value.is_some())
}
pub fn startup(set: Option<bool>) -> R<bool> {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let k = if set.is_some() {
        hk.create_subkey(RUN)?.0
    } else {
        hk.open_subkey(RUN)?
    };
    registration(&k, set)
}
#[derive(serde::Deserialize)]
struct Manifest {
    id: String,
    target: String,
    version: String,
    sha256: String,
    size: usize,
    protocol: u32,
    plugins: Option<Vec<String>>,
}
fn manifest(data: &[u8], sig: &[u8], id: &str) -> R<Manifest> {
    UnparsedPublicKey::new(&ED25519, include_bytes!("../catalog/preview.pub"))
        .verify(data, sig)
        .map_err(|_| "签名无效")?;
    let m: Manifest = serde_json::from_slice(data)?;
    if m.id != id
        || m.target != "windows-x86_64"
        || m.protocol != 1
        || m.size > 64 * 1024 * 1024
        || m.size == 0
    {
        return Err("版本或平台不兼容".into());
    }
    Version::parse(&m.version)?;
    Ok(m)
}
fn verify(m: &Manifest, b: &[u8]) -> R<()> {
    let h: String = digest(&SHA256, b)
        .as_ref()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect();
    if b.len() != m.size || h != m.sha256 {
        return Err("校验失败".into());
    }
    Ok(())
}
fn read(path: &Path, n: usize) -> R<Vec<u8>> {
    let mut v = vec![];
    fs::File::open(path)?
        .take(n as u64 + 1)
        .read_to_end(&mut v)?;
    if v.len() > n {
        return Err("文件过大".into());
    }
    Ok(v)
}
fn write(p: &Path, b: &[u8]) -> R<()> {
    fs::create_dir_all(p.parent().ok_or("路径无效")?)?;
    let stage = p.with_extension("part");
    fs::write(&stage, b)?;
    fs::rename(stage, p)?;
    Ok(())
}
fn plugin(i: usize) -> PathBuf {
    root().join("plugins").join(IDS[i]).join("1.0.0")
}
fn check_plugin(i: usize, b: &[u8]) -> R<()> {
    let m = manifest(META, SIG, PKG)?;
    if m.version != "1.0.0"
        || !m
            .plugins
            .as_ref()
            .is_some_and(|v| v.get(i).is_some_and(|id| id == IDS[i]))
    {
        return Err("组件不匹配".into());
    }
    verify(&m, b)
}
pub fn installed(i: usize) -> bool {
    let dir = plugin(i);
    if read(&dir.join("manifest.json"), META.len()).as_deref().ok() != Some(META)
        || read(&dir.join("manifest.sig"), SIG.len()).as_deref().ok() != Some(SIG)
    {
        return false;
    }
    read(&dir.join("provider.exe"), BIN.len())
        .and_then(|b| check_plugin(i, &b))
        .is_ok()
}
pub fn install(i: usize, enable: bool) -> R<()> {
    let dir = plugin(i);
    let file = dir.join("provider.exe");
    if enable {
        check_plugin(i, BIN)?;
        write(&dir.join("manifest.json"), META)?;
        write(&dir.join("manifest.sig"), SIG)?;
        write(&file, BIN)?;
        check_plugin(i, &read(&file, BIN.len())?)?;
    } else {
        fs::remove_file(file)?;
        for name in ["manifest.json", "manifest.sig"] {
            let _ = fs::remove_file(dir.join(name));
        }
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}
fn invoke(path: &Path, arg: &str) -> R<Vec<u8>> {
    let mut child = Command::new(path)
        .arg(arg)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let t = Instant::now();
    loop {
        if let Some(st) = child.try_wait()? {
            if !st.success() {
                return Err("进程异常".into());
            }
            break;
        }
        if t.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("超时".into());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let mut buf = Vec::new();
    child
        .stdout
        .take()
        .ok_or("无输出")?
        .take(4096)
        .read_to_end(&mut buf)?;
    Ok(buf)
}
pub fn launch(i: usize) -> R<crate::notices::Card> {
    if !installed(i) {
        return Err("请重新安装".into());
    }
    let data: serde_json::Value =
        serde_json::from_slice(&invoke(&plugin(i).join("provider.exe"), IDS[i])?)?;
    Ok(crate::notices::Card {
        source: NAMES[i].into(),
        title: data["title"].as_str().ok_or("标题无效")?.into(),
        body: data["body"].as_str().ok_or("内容无效")?.into(),
        app_id: String::new(),
        logo: None,
        count: 1,
    })
}
pub fn automatic() -> bool {
    root().join("automatic").is_file()
}
pub fn auto(on: bool) -> R<()> {
    if on {
        save("automatic", "1")?
    } else {
        fs::remove_file(root().join("automatic"))?
    }
    Ok(())
}
pub fn remote() -> bool {
    root().join("channel.txt").exists()
}
fn fetch(name: &str, max: usize) -> R<Vec<u8>> {
    if !remote() {
        return read(&root().with_file_name("PreviewFeed").join(name), max);
    }
    let base = fs::read_to_string(root().join("channel.txt"))?;
    let base = base.trim().trim_end_matches('/');
    if !base.starts_with("https://") || base.contains(['?', '#', '@']) {
        return Err("更新地址无效".into());
    }
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(45)))
        .build()
        .new_agent();
    Ok(agent
        .get(format!("{base}/{name}"))
        .call()?
        .body_mut()
        .with_config()
        .limit(max as u64)
        .read_to_vec()?)
}
fn staging() -> R<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(".island-update"))
}
fn healthy(path: &Path, m: &Manifest) -> R<()> {
    verify(m, &read(path, m.size)?)?;
    if invoke(path, "--health-check")? != m.version.as_bytes() {
        return Err("自检未通过".into());
    }
    Ok(())
}
fn check() -> R<String> {
    let meta = fetch("manifest.json", 8192)?;
    let sig = fetch("manifest.sig", 64)?;
    let m = manifest(&meta, &sig, APP)?;
    if Version::parse(&m.version)? <= Version::parse(VERSION)? {
        return Ok(format!("已是最新版本  ·  {VERSION}"));
    }
    let b = fetch("package.exe", m.size)?;
    verify(&m, &b)?;
    let dir = staging()?;
    let exe = dir.join("new.exe");
    write(&exe, &b)?;
    healthy(&exe, &m)?;
    write(&dir.join("manifest.sig"), &sig)?;
    write(&dir.join("manifest.json"), &meta)?;
    Ok(format!("{} 已就绪，退出后下次启动生效", m.version))
}
pub fn check_status() -> String {
    check().unwrap_or_else(|e| {
        if !remote()
            && !root()
                .with_file_name("PreviewFeed")
                .join("manifest.json")
                .exists()
        {
            "本地目录尚无更新包".into()
        } else {
            format!("检查失败 · {e}")
        }
    })
}
pub fn health() -> R<()> {
    check_plugin(0, BIN)?;
    let _: serde_json::Value = serde_json::from_slice(META)?;
    Ok(())
}
pub fn apply() -> R<()> {
    let dir = staging()?;
    let manifest_path = dir.join("manifest.json");
    if !manifest_path.exists() {
        return Ok(());
    }
    let m = manifest(
        &read(&manifest_path, 8192)?,
        &read(&dir.join("manifest.sig"), 64)?,
        APP,
    )?;
    if Version::parse(&m.version)? <= Version::parse(VERSION)? {
        return Ok(());
    }
    let exe = dir.join("new.exe");
    healthy(&exe, &m)?;
    let current = std::env::current_exe()?;
    let backup = current.with_extension("previous");
    fs::rename(&current, &backup)?;
    if let Err(e) = fs::rename(&exe, &current) {
        fs::rename(backup, current)?;
        return Err(e.into());
    }
    let result = Command::new(&current).arg("--updated").spawn();
    if let Err(e) = result {
        fs::rename(current.clone(), exe)?;
        fs::rename(backup, current)?;
        return Err(e.into());
    }
    let _ = fs::remove_file(manifest_path);
    std::process::exit(0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_catalog() {
        for i in 0..4 {
            install(i, true).unwrap();
            assert!(installed(i));
            assert!(!launch(i).unwrap().title.is_empty());
            fs::write(plugin(i).join("manifest.sig"), [0; 64]).unwrap();
            assert!(!installed(i));
            assert!(launch(i).is_err());
            install(i, false).unwrap();
            assert!(!installed(i));
        }
        let mut data = BIN.to_vec();
        data[100] ^= 1;
        assert!(check_plugin(0, &data).is_err());
        assert!(manifest(META, SIG, APP).is_err());
        assert!(manifest(META, &[0; 64], PKG).is_err());
    }
    #[test]
    fn startup_roundtrip() {
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        let name = format!("Software\\IslandMotionTest{}", std::process::id());
        let k = hk.create_subkey(&name).unwrap().0;
        assert!(registration(&k, Some(true)).unwrap());
        assert!(!registration(&k, Some(false)).unwrap());
        k.set_value(VALUE, &"other").unwrap();
        assert!(registration(&k, Some(false)).is_err());
        drop(k);
        hk.delete_subkey(name).unwrap();
    }
}
