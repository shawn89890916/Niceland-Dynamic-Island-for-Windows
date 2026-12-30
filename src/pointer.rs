use super::*;
use std::cell::Cell;
thread_local! {static HIDDEN:Cell<bool>=const { Cell::new(false) };}
pub fn set(hidden: bool) {
    HIDDEN.set(hidden);
    unsafe {
        SetCursor(if hidden {
            None
        } else {
            LoadCursorW(None, IDC_ARROW).ok()
        });
    }
}
pub fn restore() {
    set(HIDDEN.get());
}
pub struct Arrow {
    samples: Vec<(i32, i32)>,
}
impl Arrow {
    pub fn load() -> Self {
        Self::read().unwrap_or_else(|_| Self {
            samples: vec![(0, 0)],
        })
    }
    // Read the system arrow over both black and white. This also covers
    // monochrome cursor masks, black edges and transparent padding.
    fn read() -> Result<Self> {
        unsafe {
            let arrow = HICON(LoadCursorW(None, IDC_ARROW)?.0);
            let mut info = ICONINFO::default();
            GetIconInfo(arrow, &mut info)?;
            let mut bitmap = BITMAP::default();
            GetObjectW(
                info.hbmMask.into(),
                size_of::<BITMAP>() as i32,
                Some((&mut bitmap as *mut BITMAP).cast()),
            );
            let w = bitmap.bmWidth.clamp(1, 256);
            let h =
                (bitmap.bmHeight / if info.hbmColor.is_invalid() { 2 } else { 1 }).clamp(1, 256);
            let _ = DeleteObject(info.hbmMask.into());
            if !info.hbmColor.is_invalid() {
                let _ = DeleteObject(info.hbmColor.into());
            }
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 2 * w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bmp.into());
            let len = (2 * w * h) as usize;
            for row in
                std::slice::from_raw_parts_mut(bits.cast::<u32>(), len).chunks_mut((2 * w) as usize)
            {
                row[..w as usize].fill(0);
                row[w as usize..].fill(0xffffff);
            }
            for x in [0, w] {
                let _ = DrawIconEx(dc, x, 0, arrow, w, h, 0, None, DI_NORMAL);
            }
            let _ = GdiFlush();
            let p = std::slice::from_raw_parts(bits.cast::<u32>(), len);
            let mut samples = vec![(0, 0)];
            for y in 0..h {
                for x in 0..w {
                    let i = (y * 2 * w + x) as usize;
                    if p[i] & 0xffffff != 0 || p[i + w as usize] & 0xffffff != 0xffffff {
                        samples.push((x - info.xHotspot as i32, y - info.yHotspot as i32));
                    }
                }
            }
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            Ok(Self { samples })
        }
    }
    pub fn grabs_drop(&self, g: Geo, x: f32, y: f32, scale: f32) -> bool {
        // Lock the same surface that hid the arrow, even if its tip is in the gap.
        if g.on_drop(x, y) {
            return true;
        }
        if g.side().0 < 1. || g.contains(x, y) {
            return false;
        }
        self.samples
            .iter()
            .any(|&(u, v)| g.on_drop(x + u as f32 / scale, y + v as f32 / scale))
    }
    pub fn touches(&self, g: Geo, x: f32, y: f32, scale: f32) -> bool {
        if g.contains(x, y) {
            return true;
        }
        if x < g.left() - 130.
            || x > g.bubble().max(g.right()) + 80.
            || y < -130.
            || y > TOP + g.h + 42.
        {
            return false;
        }
        self.samples
            .iter()
            .any(|&(u, v)| g.contains(x + u as f32 / scale, y + v as f32 / scale))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_contact() {
        let arrow = Arrow::read().unwrap();
        assert!(arrow.samples.len() > 5);
        let d = Mode::Dual.geo();
        assert!(arrow.grabs_drop(d, d.bubble(), TOP - 2., 2.));
        assert!(!arrow.grabs_drop(d, d.right() - 1., d.cy(), 1.));
        let g = Mode::Music.geo();
        assert!(arrow.touches(g, g.left() - 2., TOP, 1.));
        assert!(!arrow.touches(g, g.right() + 80., TOP, 1.));
    }
}
