use crate::*;
use image::{DynamicImage, ImageDecoder};
use std::{io::Cursor, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::Win32::{
    System::{DataExchange::*, Memory::*},
    UI::Shell::*,
};
pub const FILES: u32 = 15;
pub const TEXT: u32 = 13;
pub struct Clip {
    pub fmt: u32,
    pub data: Vec<u8>,
    pub title: String,
    pub detail: String,
    pub copied: std::time::Instant,
    pub files: Vec<PathBuf>,
    pub thumb: Vec<u8>,
}
fn decoder(data: &[u8], fmt: u32) -> Option<DynamicImage> {
    if matches!(fmt, 8 | 17) {
        let bmp =
            image::codecs::bmp::BmpDecoder::new_without_file_header(Cursor::new(data)).ok()?;
        if bmp.total_bytes() > 64 * 1024 * 1024 {
            return None;
        }
        DynamicImage::from_decoder(bmp).ok()
    } else {
        let reader = image::ImageReader::with_format(Cursor::new(data), image::ImageFormat::Png);
        let (w, h) = reader.into_dimensions().ok()?;
        if w as u64 * h as u64 > 16_777_216 {
            return None;
        }
        image::load_from_memory_with_format(data, image::ImageFormat::Png).ok()
    }
}
pub fn thumb(img: &DynamicImage) -> Vec<u8> {
    let mut buf = img
        .resize_to_fill(64, 64, image::imageops::FilterType::Triangle)
        .into_rgba8()
        .into_raw();
    for (i, pixel) in buf.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let dx = ((i % 64) as f32 - 31.5).abs() - 22.;
        let dy = ((i / 64) as f32 - 31.5).abs() - 22.;
        let k = (10.0 - dx.max(0.).hypot(dy.max(0.))).clamp(0., 1.);
        pixel[3] = (pixel[3] as f32 * k).round() as u8;
    }
    for px in buf.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        let alpha = px[3] as u16;
        for c in &mut px[..3] {
            *c = (*c as u16 * alpha / 255) as u8;
        }
    }
    buf
}
pub fn file_thumb(path: &std::path::Path) -> Option<Vec<u8>> {
    if !path.extension()?.eq_ignore_ascii_case("png") || path.metadata().ok()?.len() > 16_777_216 {
        return None;
    }
    Some(thumb(&decoder(&std::fs::read(path).ok()?, 0)?))
}
pub fn files(drop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        if count > 128 {
            return vec![];
        }
        (0..count)
            .filter_map(|i| {
                let n = DragQueryFileW(drop, i, None);
                if n == 0 || n > 32767 {
                    return None;
                }
                let mut data = vec![0; n as usize + 1];
                let len = DragQueryFileW(drop, i, Some(&mut data)) as usize;
                (len > 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&data[..len])))
            })
            .collect()
    }
}
struct Open;
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
fn raw(fmt: u32, max: usize) -> Option<Vec<u8>> {
    unsafe {
        let mem = HGLOBAL(GetClipboardData(fmt).ok()?.0);
        let n = GlobalSize(mem);
        if n == 0 || n > max {
            return None;
        }
        let p = GlobalLock(mem);
        if p.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec();
        let _ = GlobalUnlock(mem);
        Some(data)
    }
}
fn source_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        let path = PathBuf::from(std::ffi::OsString::from_wide(&path[..length as usize]));
        Some(path.file_stem()?.to_string_lossy().into_owned())
    }
}
pub fn read(seq: u32) -> Option<Clip> {
    unsafe {
        let _open = (0..6).find_map(|_| {
            if OpenClipboard(None).is_ok() {
                Some(Open)
            } else {
                std::thread::sleep(std::time::Duration::from_millis(12));
                None
            }
        })?;
        if GetClipboardSequenceNumber() != seq {
            return None;
        }
        let has = |fmt| fmt != 0 && IsClipboardFormatAvailable(fmt).is_ok();
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("Clipboard Viewer Ignore"),
            w!("CanIncludeInClipboardHistory"),
        ] {
            let flag = RegisterClipboardFormatW(name);
            if flag == 0 || has(flag) {
                return None;
            }
        }
        let fmt = [FILES, 8, 17, RegisterClipboardFormatW(w!("PNG")), TEXT]
            .into_iter()
            .find(|i| has(*i))?;
        let files = if fmt == FILES {
            files(HDROP(GetClipboardData(fmt).ok()?.0))
        } else {
            vec![]
        };
        let data = raw(
            fmt,
            if fmt == TEXT {
                1_048_576
            } else {
                32 * 1024 * 1024
            },
        )?;
        let mut pid = 0;
        if let Ok(owner) = GetClipboardOwner() {
            GetWindowThreadProcessId(owner, Some(&mut pid));
        }
        drop(_open);
        let mut clip = Clip::parse(fmt, data, files)?;
        if let Some(source) = source_name(pid) {
            clip.detail = format!("{source}   ·   {}", clip.detail);
        }
        Some(clip)
    }
}
impl Clip {
    pub fn parse(fmt: u32, data: Vec<u8>, files: Vec<PathBuf>) -> Option<Self> {
        let mut thumb_data = vec![];
        let (title, detail) = match fmt {
            TEXT => {
                let text = String::from_utf16_lossy(
                    &data
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| u16::from_le_bytes([b[0], b[1]]))
                        .take_while(|n| *n != 0)
                        .collect::<Vec<_>>(),
                );
                let preview = text
                    .trim()
                    .chars()
                    .take(100)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>();
                if preview.is_empty() {
                    return None;
                }
                (preview, format!("文本   ·   {} 字", text.chars().count()))
            }
            FILES => {
                let first = files.first()?.file_name()?.to_string_lossy().into_owned();
                (first, format!("{} 个文件", files.len()))
            }
            _ => {
                let img = decoder(&data, fmt)?;
                thumb_data = thumb(&img);
                ("图片".into(), format!("{} × {}", img.width(), img.height()))
            }
        };
        Some(Self {
            fmt,
            data,
            title,
            detail,
            copied: std::time::Instant::now(),
            files,
            thumb: thumb_data,
        })
    }
    pub fn keep(&self) -> Option<Vec<PathBuf>> {
        self.export(daily::root().join("Pictures"))
    }
    pub fn export(&self, folder: PathBuf) -> Option<Vec<PathBuf>> {
        if self.fmt == FILES {
            return Some(self.files.clone());
        }
        if self.fmt == TEXT {
            return None;
        }
        let img = decoder(&self.data, self.fmt)?;

        std::fs::create_dir_all(&folder).ok()?;
        let path = folder.join(format!(
            "剪贴板-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%f")
        ));
        let mut file = std::io::BufWriter::new(std::fs::File::create_new(&path).ok()?);
        if img.write_to(&mut file, image::ImageFormat::Png).is_err()
            || std::io::Write::flush(&mut file).is_err()
        {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return None;
        }

        Some(vec![path])
    }
    pub fn copy(&self, h: HWND) -> Result<()> {
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, self.data.len())?;
            let result = (|| {
                let dst = GlobalLock(mem);
                if dst.is_null() {
                    return Err(windows::core::Error::from_thread());
                }
                std::ptr::copy_nonoverlapping(self.data.as_ptr(), dst.cast(), self.data.len());
                let _ = GlobalUnlock(mem);
                OpenClipboard(Some(h))?;
                let _open = Open;
                EmptyClipboard()?;
                SetClipboardData(self.fmt, Some(HANDLE(mem.0)))?;
                Ok(())
            })();
            if result.is_err() {
                let _ = GlobalFree(Some(mem));
            }
            result
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_and_png() {
        let bytes = "第一行\n第二行\0隐藏"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let item = Clip::parse(TEXT, bytes, vec![]).unwrap();
        assert_eq!(item.title, "第一行 第二行");
        let mut buf = Cursor::new(vec![]);
        DynamicImage::new_rgb8(16, 12)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let image = Clip::parse(999, buf.into_inner(), vec![]).unwrap();
        assert_eq!(image.thumb.len(), 16384);
        let paths = image.keep().unwrap();
        assert!(paths[0].exists());
        assert!(Clip::parse(8, vec![0; 9], vec![]).is_none());
    }
}
