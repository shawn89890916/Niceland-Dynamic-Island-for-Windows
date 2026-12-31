use std::{fs, io::BufWriter, path::Path};
use windows::{
    ApplicationModel::Package,
    Foundation::Uri,
    Management::Deployment::{PackageManager, RegisterPackageOptions},
    UI::Notifications::Management::{
        UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
    },
    core::HSTRING,
};
type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;
pub fn identified() -> bool {
    Package::Current()
        .and_then(|p| p.Id()?.Name())
        .is_ok_and(|n| n == "IslandMotionRust")
}
fn logo(dir: &Path, name: &str, size: u32) -> AnyResult<()> {
    let mut encoder = png::Encoder::new(
        BufWriter::new(fs::File::create(dir.join(name))?),
        size,
        size,
    );
    encoder.set_color(png::ColorType::Rgba);
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let a = (x as f32 + 0.5) / size as f32;
            let b = (y as f32 + 0.5) / size as f32;
            let c = if (a - 0.77).hypot(b - 0.50) < 0.115 {
                [252, 167, 45, 255]
            } else if (a - a.clamp(0.23, 0.47)).hypot(b - 0.50) < 0.135 {
                [249, 252, 255, 255]
            } else if (a - a.clamp(0.25, 0.75)).hypot(b - b.clamp(0.25, 0.75)) < 0.245 {
                [17, 23, 34, 255]
            } else {
                [0, 0, 0, 0]
            };
            pixels.extend(c);
        }
    }
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
fn uri(path: &Path, folder: bool) -> windows::core::Result<Uri> {
    let path = path
        .to_string_lossy()
        .replace('\\', "/")
        .replace('%', "%25")
        .replace('#', "%23")
        .replace(' ', "%20");
    Uri::CreateUri(&HSTRING::from(format!(
        "file:///{path}{}",
        if folder { "/" } else { "" }
    )))
}
pub fn register() -> AnyResult<()> {
    let exe = std::env::current_exe()?;
    if exe.file_name().and_then(|p| p.to_str()) != Some("IslandMotion.exe") {
        return Err("请保留程序原名 IslandMotion.exe".into());
    }
    let root = crate::placement::settings().join("identity-0410");
    fs::create_dir_all(&root)?;
    for (name, size) in [("Tile.png", 150), ("Icon.png", 44), ("Logo.png", 50)] {
        logo(&root, name, size)?;
    }
    let manifest = root.join("AppxManifest.xml");
    fs::write(&manifest, include_bytes!("AppxManifest.xml"))?;
    let options = RegisterPackageOptions::new()?;
    options.SetDeveloperMode(true)?;
    options.SetExternalLocationUri(&uri(exe.parent().unwrap(), true)?)?;
    let result = PackageManager::new()?
        .RegisterPackageByUriAsync(&uri(&manifest, false)?, &options)?
        .join()?;
    if result.ExtendedErrorCode()?.is_err() {
        return Err(result.ErrorText()?.to_string().into());
    }
    Ok(())
}
pub fn consent() -> AnyResult<String> {
    if !identified() {
        return Err("没有找到新版包身份".into());
    }
    let access = Listener::Current()?.RequestAccessAsync()?.join()?;
    if access == Access::Allowed {
        fs::write(crate::placement::settings().join("notices-on"), b"1")?;
        Ok("Allowed".into())
    } else if access == Access::Denied {
        Ok("Denied".into())
    } else {
        Ok("Unspecified".into())
    }
}
fn probe() -> AnyResult<String> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
    };
    let feed = crate::notices::Feed::start(false);
    use crate::notices::Event;
    let wait = std::time::Duration::from_secs(3);
    if !matches!(feed.events.recv_timeout(wait)?, Event::Ready(true)) {
        return Err("listener unavailable".into());
    }
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(r#"<toast><visual><binding template="ToastGeneric"><text>Island Motion M4</text><text>本机通知通道测试</text></binding></visual><audio silent="true"/></toast>"#))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    let tag = HSTRING::from("m25probe");
    toast.SetTag(&tag)?;
    toast.SetSuppressPopup(true)?;
    let notifier = ToastNotificationManager::CreateToastNotifier()?;
    notifier.Show(&toast)?;
    let deadline = std::time::Instant::now() + wait;
    let mut received = false;
    let mut icon = false;
    while let Ok(event) = feed
        .events
        .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
    {
        if let Event::New(card) = event
            && card.title == "Island Motion M4"
            && card.body == "本机通知通道测试"
        {
            received = true;
            icon = card.logo.is_some();
            break;
        }
    }
    ToastNotificationManager::History()?.Remove(&tag)?;
    Ok(format!(
        "Listener ready, test received {received}, app icon {icon}"
    ))
}
pub fn helper(arg: &str) {
    use windows::Win32::System::Com::*;
    let result = (|| -> AnyResult<String> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        match arg {
            "--register-notices" => {
                register()?;
                Ok("Registered".into())
            }
            "--notice-probe" => probe(),
            "--notice-status" => {
                if !identified() {
                    return Ok("Unregistered".into());
                }
                let status = Listener::Current()?.GetAccessStatus()?;
                if status == Access::Allowed {
                    crate::notices::check()?;
                }
                Ok(format!(
                    "Access {} enabled {}",
                    status.0,
                    crate::placement::settings().join("notices-on").exists()
                ))
            }
            _ => consent(),
        }
    })();
    let _ = fs::write(
        crate::placement::settings().join("access-result.txt"),
        result.unwrap_or_else(|e| format!("Error {e}")),
    );
}
