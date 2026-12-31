use crate::motion::*;
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};
pub const W: f32 = 300.;
pub const H: f32 = 296.;
fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn color(n: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((n >> 16) & 255) as f32 / 255.,
        g: ((n >> 8) & 255) as f32 / 255.,
        b: (n & 255) as f32 / 255.,
        a,
    }
}
fn matrix(s: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: s,
        M22: s,
        M31: x,
        M32: y,
        ..Default::default()
    }
}
struct LinkRow {
    index: usize,
    source: String,
    x: f32,
    y: f32,
    w: f32,
    layout: IDWriteTextLayout,
    line: crate::inline::Line,
}
pub struct Renderer {
    links: Vec<LinkRow>,
    dc: ID2D1DeviceContext,
    fac: ID2D1Factory1,
    rim: ID2D1LinearGradientBrush,
    brush: ID2D1SolidColorBrush,
    dw: IDWriteFactory,
    harmony: bool,
    variable: bool,
    marks: Vec<ID2D1Bitmap1>,
    app_icons: Vec<(std::sync::Arc<[u8]>, ID2D1Bitmap1)>,
    fonts: HashMap<(u32, bool, bool), IDWriteTextFormat>,
    swap: IDXGISwapChain1,
    pub ready: HANDLE,
    _comp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    canvas: ID2D1Bitmap1,
    glyphs: Vec<ID2D1SvgDocument>,
    placeholder: Option<(ID2D1DeviceContext5, ID2D1SvgDocument)>,
    colors: [u32; 2],
    cover: ID2D1Bitmap1,
    live_art: [Option<ID2D1Bitmap1>; 2],
    metadata: [(String, String); 2],
    ink: ID2D1Bitmap1,
    prior: Option<ID2D1Bitmap1>,
    page_key: Option<(usize, bool)>,
    blur: ID2D1Effect,
    opacity: ID2D1Effect,
    dims: D2D_SIZE_U,
    props: D2D1_BITMAP_PROPERTIES1,
}
pub struct Data {
    pub plain: bool,
    pub privacy: [bool; 2],
    pub toolbar: f32,
    pub hover: Option<usize>,
    pub highlights: [(f32, f32); 8],
    pub status: crate::tabs::Reading,
    pub order: [usize; 8],
    pub tools: crate::tools::Tools,
    pub daily: crate::daily::Daily,
    pub no_timer: bool,
    pub bands: [f32; 7],
    pub card: crate::notices::Card,
    pub press: Press,
    pub old_progress: f32,
    pub play_mix: f32,
    pub angle: f32,
    pub play_speed: f32,
    pub playing: bool,
    pub track: usize,
    pub previous_track: usize,
    pub switch_start: f32,
    pub controls: [bool; 3],
    pub same_cover: bool,
    pub pos: f32,
    pub duration: f32,
    pub timer: f64,
    pub countdown: u32,
    pub expired: bool,
    pub running: bool,
    pub lap: Option<f64>,
    pub volume: f32,
    pub mix: crate::live::Mix,
    pub light: f32,
    pub time: f32,
}
fn artwork_phase(dt: f32) -> f32 {
    let x = (dt / 0.45).clamp(0., 1.);
    let mut t = x;
    for _ in 0..5 {
        let curve = t * (0.6 + t * (-0.3 + 0.7 * t));
        t = (t - (curve - x) / (0.6 - 0.6 * t + 2.1 * t * t)).clamp(0., 1.);
    }
    t * (2.7 + t * (-2.4 + 0.7 * t))
}
impl Data {
    pub fn progress(&self) -> f32 {
        let u = smooth((self.time - self.switch_start) / 0.20);
        mix(self.old_progress, self.pos / self.duration.max(1.), u).clamp(0., 1.)
    }
    pub fn dominant_track(&self) -> usize {
        if (0.0..0.0875).contains(&(self.time - self.switch_start)) {
            self.previous_track
        } else {
            self.track
        }
    }
    pub fn change_track(&mut self, forward: bool) {
        self.old_progress = self.progress();
        let next = (self.track + if forward { 1 } else { 2 }) % 3;
        self.previous_track = self.dominant_track();
        self.track = next;
        self.pos = 0.;
        self.same_cover = false;
        self.switch_start = self.time;
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        if !self.ready.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.ready);
            }
        }
    }
}
impl Renderer {
    fn apple_art(dc: &ID2D1DeviceContext) -> Option<(ID2D1DeviceContext5, ID2D1SvgDocument)> {
        use windows::{
            Management::Deployment::PackageManager, Win32::UI::Shell::SHCreateMemStream,
            core::HSTRING,
        };
        let dc = dc.cast::<ID2D1DeviceContext5>().ok()?;
        let apps = PackageManager::new()
            .ok()?
            .FindPackagesByUserSecurityIdPackageFamilyName(
                &HSTRING::new(),
                &HSTRING::from("AppleInc.AppleMusicWin_nzyj5cx40ttqa"),
            )
            .ok()?;
        let root = apps.into_iter().next()?.InstalledPath().ok()?;
        let path = std::path::PathBuf::from(root.to_string())
            .join(r"AMP.UI.Controls\Assets\default_artwork_music.svg");
        let bytes = std::fs::read(path).ok()?;
        unsafe {
            let stream = SHCreateMemStream(Some(&bytes))?;
            let svg = dc
                .CreateSvgDocument(
                    &stream,
                    D2D_SIZE_F {
                        width: 100.,
                        height: 100.,
                    },
                )
                .ok()?;
            Some((dc, svg))
        }
    }
    pub fn media(&mut self, index: usize, m: &crate::media::Media) {
        let short = |s: &str| {
            let mut width = 0;
            let mut text = String::new();
            for c in s.chars() {
                width += if c.is_ascii() { 7 } else { 12 };
                if width > 111 {
                    text.push('…');
                    break;
                }
                text.push(c);
            }
            text
        };
        self.metadata[index] = (
            if m.title.is_empty() {
                "暂无播放".into()
            } else {
                short(&m.title)
            },
            if m.artist.is_empty() {
                "系统媒体".into()
            } else {
                short(&m.artist)
            },
        );
        self.colors[index] = m
            .pixels
            .as_ref()
            .and_then(|p| {
                p.as_chunks::<4>()
                    .0
                    .iter()
                    .step_by(31)
                    .filter(|c| c[3] > 230)
                    .max_by_key(|c| {
                        let hi = c[..3].iter().max().unwrap();
                        let lo = c[..3].iter().min().unwrap();
                        u16::from(hi - lo) * 2 + u16::from(*hi)
                    })
            })
            .map_or(0xbcbcc4, |c| {
                tone(u32::from_be_bytes([0, c[2], c[1], c[0]]), 0xffffff, 0.26)
            });
        self.live_art[index] =
            m.pixels
                .as_ref()
                .filter(|p| p.len() == 65536)
                .and_then(|p| unsafe {
                    self.dc
                        .CreateBitmap(
                            D2D_SIZE_U {
                                width: 128,
                                height: 128,
                            },
                            Some(p.as_ptr().cast()),
                            512,
                            &D2D1_BITMAP_PROPERTIES1 {
                                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                                dpiX: 96.,
                                dpiY: 96.,
                                ..self.props.clone()
                            },
                        )
                        .ok()
                });
    }

    pub fn new(hwnd: HWND, scale: f32) -> Result<Self> {
        Self::sized(hwnd, scale, W, H)
    }
    pub fn sized(hwnd: HWND, scale: f32, width: f32, height: f32) -> Result<Self> {
        unsafe {
            let mut dev = None;
            let create = |kind, out: &mut Option<ID3D11Device>| {
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(out),
                    None,
                    None,
                )
            };
            create(D3D_DRIVER_TYPE_HARDWARE, &mut dev)
                .or_else(|_| create(D3D_DRIVER_TYPE_WARP, &mut dev))?;
            let dev = dev.unwrap();
            let dx: IDXGIDevice = dev.cast()?;
            dx.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dx.GetAdapter()?.GetParent()?;
            let dims = D2D_SIZE_U {
                width: (width * scale).round() as u32,
                height: (height * scale).round() as u32,
            };
            let format = DXGI_FORMAT_B8G8R8A8_UNORM;
            let create_swap = |flags| {
                factory.CreateSwapChainForComposition(
                    &dev,
                    &DXGI_SWAP_CHAIN_DESC1 {
                        Width: dims.width,
                        Height: dims.height,
                        Format: format,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                        BufferCount: 2,
                        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                        Flags: flags,
                        ..Default::default()
                    },
                    None,
                )
            };
            let swap = create_swap(DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32)
                .or_else(|_| create_swap(0))?;
            let comp: IDCompositionDevice = DCompositionCreateDevice(&dx)?;
            let target = comp.CreateTargetForHwnd(hwnd, true)?;
            let vis = comp.CreateVisual()?;
            vis.SetContent(&swap)?;
            target.SetRoot(&vis)?;
            comp.Commit()?;
            let fac: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc = fac
                .CreateDevice(&dx)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: scale * 96.,
                dpiY: scale * 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let surface: IDXGISurface = swap.GetBuffer(0)?;
            let canvas = dc.CreateBitmapFromDxgiSurface(
                &surface,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..props.clone()
                }),
            )?;
            let ink = dc.CreateBitmap(dims, None, 0, &props)?;
            // Reference cover from the supplied panel screenshot, premultiplied once.
            let mut pixels = include_bytes!("cover.bgra").to_vec();
            for (i, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = ((i % 128) as f32 - 63.5).abs() - 50.;
                let y = ((i / 128) as f32 - 76.5).abs() - 63.;
                let opacity = (14.5 - x.max(0.).hypot(y.max(0.))).clamp(0., 1.);
                for channel in px {
                    *channel = (*channel as f32 * opacity).round() as u8;
                }
            }
            let cover = dc.CreateBitmap(
                D2D_SIZE_U {
                    width: 128,
                    height: 154,
                },
                Some(pixels.as_ptr().cast()),
                512,
                &D2D1_BITMAP_PROPERTIES1 {
                    bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                    dpiX: 96.,
                    dpiY: 96.,
                    ..props.clone()
                },
            )?;
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            let opacity = dc.CreateEffect(&CLSID_D2D1Opacity)?;
            opacity.SetInput(0, &blur.GetOutput()?, true);
            dc.SetDpi(scale * 96., scale * 96.);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let rt: ID2D1RenderTarget = dc.cast()?;
            let stops = rt.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(0xffffff, 0.075),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.6,
                        color: color(0xffffff, 0.10),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(0xffffff, 0.17),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let rim = rt.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point(0., TOP),
                    endPoint: point(0., TOP + Mode::Panel.geo().h),
                },
                None,
                &stops,
            )?;
            let brush = dc.CreateSolidColorBrush(&color(0, 1.), None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut families = None;
            dw.GetSystemFontCollection(&mut families, false)?;
            let available = |name: windows::core::PCWSTR| {
                families.as_ref().is_some_and(|f| {
                    let mut index = 0;
                    let mut ok = Default::default();
                    f.FindFamilyName(name, &mut index, &mut ok).is_ok() && ok.as_bool()
                })
            };
            #[cfg(test)]
            std::fs::write(
                "target/font40.txt",
                format!(
                    "HarmonyOS Sans SC {} / Segoe UI Variable Text {}",
                    available(w!("HarmonyOS Sans SC")),
                    available(w!("Segoe UI Variable Text"))
                ),
            )
            .ok();
            let mut marks = Vec::with_capacity(3);
            for bytes in [
                include_bytes!("marks/OpenAI.Codex.png").as_slice(),
                include_bytes!("marks/Claude.png"),
                include_bytes!("marks/Antigravity.png"),
            ] {
                let mut rgba = image::load_from_memory(bytes)
                    .expect("embedded application mark")
                    .to_rgba8();
                for px in rgba.pixels_mut() {
                    px.0.swap(0, 2);
                    let a = px.0[3] as u16;
                    for v in &mut px.0[..3] {
                        *v = ((u16::from(*v) * a + 127) / 255) as u8;
                    }
                }
                marks.push(dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: rgba.width(),
                        height: rgba.height(),
                    },
                    Some(rgba.as_ptr().cast()),
                    4 * rgba.width(),
                    &D2D1_BITMAP_PROPERTIES1 {
                        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                        dpiX: 96.,
                        dpiY: 96.,
                        ..props.clone()
                    },
                )?);
            }
            let ready = if let Ok(queue) = swap.cast::<IDXGISwapChain2>() {
                if queue.SetMaximumFrameLatency(1).is_ok() {
                    queue.GetFrameLatencyWaitableObject()
                } else {
                    HANDLE::default()
                }
            } else {
                HANDLE::default()
            };
            Ok(Self {
                dc: dc.clone(),
                fac,
                rim,
                glyphs: Self::phosphor(&dc)?,
                placeholder: Self::apple_art(&dc),
                colors: [0xbcbcc4; 2],
                cover,
                live_art: Default::default(),
                metadata: Default::default(),
                brush,
                harmony: available(w!("HarmonyOS Sans SC")),
                variable: available(w!("Segoe UI Variable Text")),
                marks,
                links: Vec::new(),
                app_icons: Vec::new(),
                dw,
                fonts: HashMap::new(),
                swap,
                ready,
                _comp: comp,
                _target: target,
                _visual: vis,
                canvas,
                ink,
                prior: None,
                page_key: None,
                blur,
                opacity,
                dims,
                props,
            })
        }
    }
    fn paint(&self, c: u32, a: f32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&color(c, a));
        }
        &self.brush
    }
    fn pill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        if w <= 0. || h <= 0. {
            return;
        }
        let r = r.min(w / 2.).min(h / 2.);
        unsafe {
            self.dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(x, y, w, h),
                    radiusX: r,
                    radiusY: r,
                },
                self.paint(c, 1.),
            )
        }
    }
    fn dot(&self, x: f32, y: f32, r: f32, c: u32) {
        self.pill(x - r, y - r, 2. * r, 2. * r, r, c)
    }
    fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: u32) {
        unsafe {
            self.dc.DrawLine(
                point(a.0, a.1),
                point(b.0, b.1),
                self.paint(c, 1.),
                width,
                None,
            )
        }
        self.dot(a.0, a.1, width / 2., c);
        self.dot(b.0, b.1, width / 2., c);
    }
    fn poly(&self, ps: &[Vector2], c: u32) -> Result<()> {
        unsafe {
            let shape = self.fac.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.BeginFigure(ps[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&ps[1..]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            self.dc.FillGeometry(&shape, self.paint(c, 1.), None);
            Ok(())
        }
    }
    fn text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        width: f32,
        font: (u32, bool),
        c: u32,
    ) -> Result<()> {
        self.label(s, x, LabelY::Center(y), width, font, c)
    }
    fn format_for(&mut self, s: &str, size: u32, bold: bool) -> Result<IDWriteTextFormat> {
        unsafe {
            let cjk = s.chars().any(|c| c >= '\u{2e80}');
            let key = (size, bold, cjk);
            if let std::collections::hash_map::Entry::Vacant(e) = self.fonts.entry(key) {
                let font = self.dw.CreateTextFormat(
                    if cjk && self.harmony {
                        w!("HarmonyOS Sans SC")
                    } else if cjk {
                        w!("Microsoft YaHei UI")
                    } else if self.variable {
                        w!("Segoe UI Variable Text")
                    } else {
                        w!("Segoe UI")
                    },
                    None,
                    if bold && cjk && self.harmony {
                        DWRITE_FONT_WEIGHT_MEDIUM
                    } else if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    if size == 17 { 17.65 } else { size as f32 },
                    w!("zh-CN"),
                )?;
                font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                if matches!(size, 9..=15) {
                    let ellipsis = self.dw.CreateEllipsisTrimmingSign(&font)?;
                    font.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &ellipsis,
                    )?;
                }
                e.insert(font);
            }
            Ok(self.fonts[&key].clone())
        }
    }
    fn label(
        &mut self,
        s: &str,
        x: f32,
        y: LabelY,
        width: f32,
        (size, bold): (u32, bool),
        c: u32,
    ) -> Result<()> {
        unsafe {
            let font = &self.format_for(s, size, bold)?;
            let chars = s.encode_utf16().collect::<Vec<_>>();
            let y = match y {
                LabelY::Center(y) => y,
                LabelY::Bottom(_) | LabelY::MidLeft(_) | LabelY::MidRight(_) => {
                    let layout = self.dw.CreateTextLayout(&chars, font, width, 26.)?;
                    let ink = layout.GetOverhangMetrics()?;
                    let mid = (26. + ink.bottom - ink.top) * 0.5;
                    let origin = match y {
                        LabelY::Bottom(bottom) => point(x + ink.left, bottom - 26. - ink.bottom),
                        LabelY::MidLeft(mid_y) => point(x + ink.left, mid_y - mid),
                        LabelY::MidRight(mid_y) => point(x - width - ink.right, mid_y - mid),
                        LabelY::Center(_) => unreachable!(),
                    };
                    self.dc.DrawTextLayout(
                        origin,
                        &layout,
                        self.paint(c, 1.),
                        D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
                    );
                    return Ok(());
                }
            };
            self.dc.DrawText(
                &chars,
                font,
                &rect(x, y - 13., width, 26.),
                self.paint(c, 1.),
                D2D1_DRAW_TEXT_OPTIONS_NO_SNAP | D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            Ok(())
        }
    }
    fn shell(&self, g: Geo) -> Result<()> {
        let (rad, _) = g.side();
        self.pill(g.left(), TOP, g.w, g.h, g.r, 0x000000);
        if g.h > 55. {
            let edge = D2D1_ROUNDED_RECT {
                rect: rect(g.left() + 0.64, TOP + 0.64, g.w - 1.28, g.h - 1.28),
                radiusX: g.r - 0.64,
                radiusY: g.r - 0.64,
            };
            unsafe {
                self.rim.SetOpacity(smooth((g.h - 55.) / 77.));
                self.dc.DrawRoundedRectangle(&edge, &self.rim, 0.9, None);
            }
        }
        if rad > 0.05 {
            self.dot(g.bubble(), g.drop_y(), rad, 0);
        }
        if let Some(b) = g.bridge() {
            // Draw only the extra meniscus. Two disjoint lobes deform even
            // before the neck closes. No event or animation state selects it.
            let mut path = [point(0., 0.); 194];
            let mut n = 0;
            for i in 0..=96 {
                let u = b.d * i as f32 / 96.;
                let h = b.height2(u);
                if h > 0. {
                    let (x, y) = b.point(u, h.sqrt());
                    path[n] = point(x, y);
                    let (x, y) = b.point(u, -h.sqrt());
                    path[193 - n] = point(x, y);
                    n += 1;
                }
                if h <= 0. || i == 96 {
                    if n > 1 {
                        path.copy_within(194 - n..194, n);
                        self.poly(&path[..2 * n], 0)?;
                    }
                    n = 0;
                }
            }
        }
        Ok(())
    }
    fn composite(&self, g: Geo, sigma: f32, a: f32) -> Result<()> {
        unsafe {
            // Finish the offscreen draw before sampling it or reusing it for the next layer.
            self.dc.Flush(None, None)?;
            self.dc.SetTarget(&self.canvas);
            self.blur.SetInput(0, &self.ink, true);
            self.blur
                .SetValue(0, D2D1_PROPERTY_TYPE_FLOAT, &sigma.to_ne_bytes())?;
            self.opacity
                .SetValue(0, D2D1_PROPERTY_TYPE_FLOAT, &a.to_ne_bytes())?;
            self.dc.PushAxisAlignedClip(
                &rect(
                    g.left() + 1.,
                    TOP + 1.,
                    g.right().max(g.bubble() + g.side().0) - g.left() - 2.,
                    g.h - 2.,
                ),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            self.dc.DrawImage(
                &self.opacity.GetOutput()?,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            self.dc.PopAxisAlignedClip();
            self.dc.Flush(None, None)?;
        }
        Ok(())
    }
    pub fn render(&mut self, f: Frame, d: &Data) -> Result<()> {
        unsafe {
            let blank = color(0, 0.);
            let a = if f.content == Mode::Notice {
                f.alpha * smooth((f.g.h - 43.) / 28.)
            } else if f.content.hud() {
                f.alpha * smooth((f.g.h - 29.) / 13.)
            } else {
                f.alpha
            };
            let g = f.g;
            self.dc.SetTarget(&self.canvas);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&blank));
            self.shell(g)?;
            let lift = 20. * d.toolbar.clamp(0., 1.);
            let mut g = g;
            g.h -= lift;
            // Both compact assets travel with the live silhouette, including the
            // shrinking secondary circle. The cover has its own velocity-dependent Gaussian pass.
            if let Some((page, opacity, blur)) = f.cross {
                self.dc.SetTarget(&self.ink);
                self.dc.Clear(Some(&blank));
                let end = d.tools.layout(page);
                let k = (g.w / end.w)
                    .min(g.h / end.h)
                    .clamp(0.67, page.zoom() * 1.045);
                self.dc.SetTransform(&matrix(
                    k,
                    CX * (1. - k) + g.dx,
                    g.cy() - end.h * k * 0.5 + lift,
                ));
                self.content(
                    Frame {
                        content: page,
                        alpha: opacity,
                        blur,
                        cross: None,
                        ..f
                    },
                    d,
                )?;
                self.dc.SetTransform(&matrix(1., 0., 0.));
                self.composite(f.g, blur, opacity)?;
            }
            let compact = matches!(f.content, Mode::Music | Mode::Dual);
            let blurred = !compact && (f.blur > 0.01 || a < 0.999);
            if f.shared_art || compact {
                let soften = f.art_blur > 0.025;
                if soften {
                    self.dc.SetTarget(&self.ink);
                    self.dc.Clear(Some(&blank));
                }
                let u = if f.shared_art {
                    ((g.h - 27.) / (Mode::Panel.geo().h - 27.)).clamp(0., 1.)
                } else {
                    0.
                };
                let center = if f.shared_art { 13.5 } else { g.h / 2. };
                let reveal = if f.shared_art { 1. } else { smooth(a).sqrt() };
                let size = mix(17., self.cover_size() * crate::motion::PANEL_SCALE, u) * reveal;
                let inset = (17. - size).max(0.) * 0.5;
                if size > 0.2 && d.plain && compact && !f.shared_art {
                    self.dot(g.left() + 15., TOP + center, 3. * reveal, 0xeeeeee);
                } else if size > 0.2 {
                    let x = g.left() + mix(7., 15. * PANEL_SCALE, u) + inset;
                    let y = TOP + lift + mix(center - 8.5, COVER_Y * PANEL_SCALE, u) + inset;
                    let fade = if d.same_cover {
                        1.
                    } else {
                        artwork_phase(d.time - d.switch_start)
                    };
                    let base = size * (0.80 + 0.20 * d.play_mix);
                    if fade < 1. {
                        let old = base;
                        self.album(
                            d,
                            x + (size - old) / 2.,
                            y + (size - old) / 2.,
                            old,
                            d.previous_track,
                        );
                        self.dc.PushLayer(
                            &D2D1_LAYER_PARAMETERS1 {
                                contentBounds: rect(0., 0., W, H),
                                maskTransform: matrix(1., 0., 0.),
                                opacity: fade,
                                ..Default::default()
                            },
                            None,
                        );
                    }
                    let new_size = base * (1.25 - 0.25 * fade);
                    self.dc.PushAxisAlignedClip(
                        &rect(x, y, size, size),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                    self.album(
                        d,
                        x + (size - new_size) / 2.,
                        y + (size - new_size) / 2.,
                        new_size,
                        d.track,
                    );
                    self.dc.PopAxisAlignedClip();
                    if fade < 1. {
                        self.dc.PopLayer();
                    }
                }
                let icon = smooth((g.side().0 - 4.) / 8.) * reveal;
                if icon > 0.02 && d.tools.bubble.0 < 0.5 {
                    let x = g.bubble();
                    let y = g.drop_y() + 0.6;
                    self.dc
                        .SetTransform(&matrix(icon, x * (1. - icon), y * (1. - icon)));
                    self.clock_icon(x, y, d);
                    self.dc.SetTransform(&matrix(1., 0., 0.));
                }
                if (!d.plain || f.shared_art) && g.s < 0.32 && g.right() - CX > 38. {
                    self.wave(
                        g.right() - mix(24., 31. * crate::motion::PANEL_SCALE, u),
                        TOP + lift + mix(center, 35. * crate::motion::PANEL_SCALE, u),
                        d,
                        reveal * (1. - smooth(g.s / 0.32)) * smooth((g.right() - CX - 38.) / 9.),
                    );
                }
                if soften {
                    self.composite(g, f.art_blur, 1.)?;
                }
                // Anchor text to the moving cover. It resolves before the transport row.
                if f.content == Mode::Panel && a > 0.002 {
                    let k = (g.w / Mode::Panel.layout().w)
                        .min(g.h / 135.)
                        .clamp(0.67, f.content.zoom() * 1.045);
                    let dx =
                        g.left() + mix(7., 15. * crate::motion::PANEL_SCALE, u) + size + 7. * k
                            - (Mode::Panel.layout().left() + 67.) * k;
                    let dy = TOP
                        + lift
                        + mix(center - 8.5, COVER_Y * crate::motion::PANEL_SCALE, u)
                        + size
                        - (COVER_Y + self.cover_size()) * k;
                    let sigma = f.blur * 0.69;
                    if blurred {
                        self.dc.SetTarget(&self.ink);
                        self.dc.Clear(Some(&blank));
                    }
                    self.dc.SetTransform(&matrix(k, dx, dy));
                    self.song(Mode::Panel.layout().left(), d.track)?;
                    self.dc.SetTransform(&matrix(1., 0., 0.));
                    if blurred {
                        // Fade the title before the shrinking camera guard intersects its glyphs.
                        self.composite(g, sigma, a.sqrt() * smooth((g.h - 62.) / 35.))?;
                    }
                }
            }
            if blurred {
                self.dc.SetTarget(&self.ink);
                self.dc.Clear(Some(&blank));
            }
            let elapsed = d.time - d.switch_start;
            if f.content == Mode::Panel
                && !f.shared_art
                && !d.same_cover
                && (0. ..0.45).contains(&elapsed)
            {
                let end = Mode::Panel.layout();
                let k = (g.w / end.w)
                    .min(g.h / end.h)
                    .clamp(0.67, PANEL_SCALE * 1.045);
                self.dc.SetTarget(&self.ink);
                self.dc.Clear(Some(&blank));
                self.dc.SetTransform(&matrix(
                    k,
                    CX * (1. - k) + g.dx,
                    g.cy() - end.h * k / 2. + lift,
                ));
                self.panel_header(f, d)?;
                self.dc.SetTransform(&matrix(1., 0., 0.));
                let blur = 6. * (1. - artwork_phase(elapsed)) * smooth(elapsed / 0.045);
                self.composite(f.g, f.blur.max(blur), a)?;
                if blurred {
                    self.dc.SetTarget(&self.ink);
                    self.dc.Clear(Some(&blank));
                }
            }
            if !compact && f.content != Mode::Idle && a > 0.002 {
                let end = d.tools.layout(f.content);
                let scale = (g.w / end.w)
                    .min(g.h / end.h)
                    .clamp(0.67, f.content.zoom() * 1.045);
                let dy = if f.content == Mode::Panel {
                    (1. - a) * 3. + (26. - (g.h * 0.5 - 34. * scale)).clamp(0., 8.)
                } else if f.content == Mode::Notice {
                    (1. - a) * 3.5
                } else if f.content.hud() {
                    // Track stays under the camera even while the shell compresses.
                    (26. - g.h * 0.5 - scale).max(0.)
                } else {
                    0.
                };
                self.dc.SetTransform(&matrix(
                    scale,
                    CX * (1. - scale) + g.dx,
                    g.cy() - end.h * scale / 2. + dy + lift,
                ));
                self.content(f, d)?;
                self.dc.SetTransform(&matrix(1., 0., 0.));
            }
            if blurred {
                self.composite(f.g, f.blur, a)?;
            }
            if !d.plain
                && g.h < 32.
                && matches!(
                    f.content,
                    Mode::Idle | Mode::Music | Mode::Dual | Mode::Clock
                )
            {
                for (i, active) in d.privacy.iter().enumerate() {
                    if *active {
                        let x = if i == 0 { CX - 22. } else { CX + 22. };
                        let y = TOP + 13.5;
                        if g.contains(x, y) {
                            self.dot(x, y, 2.35, 0);
                            self.dot(x, y, 1.7, if i == 0 { 0x34c759 } else { 0xff9f0a });
                        }
                    }
                }
            }
            if d.tools.bubble.0 >= 0.5
                && g.side().0 > 5.
                && let Some((cpu, ram)) = d.tools.graph.compact()
            {
                let x = g.bubble();
                let y = g.drop_y();
                let k = smooth((g.side().0 - 5.) / 7.);
                self.dc.SetTransform(&matrix(k, x * (1. - k), y * (1. - k)));
                let tint = |v: f32| {
                    if v >= 85. {
                        0xff453a
                    } else if v >= 60. {
                        0xff9f0a
                    } else {
                        0x30d158
                    }
                };
                self.arc(x, y, 9.7, 1., 1.9, 0x272729);
                self.arc(
                    x,
                    y,
                    9.7,
                    d.tools.cpu.0.clamp(0., 100.) / 100.,
                    1.9,
                    tint(cpu),
                );
                let n = format!("{cpu:.0}");
                self.tool_text(&n, x - 2.3 * n.len() as f32, y, 17., (8, true), WHITE)?;
                self.dot(x + 7.3, y + 7.3, 3.6, 0);
                self.dot(x + 7.3, y + 7.3, 2.2, tint(ram));
                self.dc.SetTransform(&matrix(1., 0., 0.));
            }
            // Final opaque exclusion is after every effect, including blurred pixels.
            if d.toolbar > 0.015 && g.w > 220. {
                self.toolbar(d)?;
            }
            self.dc.FillRectangle(
                &rect(
                    CX - CAMERA_HALF - 0.6,
                    TOP + 3.4,
                    CAMERA_HALF * 2. + 1.2,
                    20.2,
                ),
                self.paint(0x000000, 1.),
            );
            self.dc.EndDraw(None, None)
        }
    }
    pub fn present(&self, paced: bool) -> Result<bool> {
        unsafe {
            // Never queue old poses behind a busy compositor. Retry from
            // current animation time on the next display tick instead.
            if !paced || self.ready.is_invalid() {
                self.swap.Present(1, DXGI_PRESENT(0)).ok()?;
                return Ok(true);
            }
            let hr = self.swap.Present(0, DXGI_PRESENT_DO_NOT_WAIT);
            if hr == DXGI_ERROR_WAS_STILL_DRAWING {
                return Ok(false);
            }
            hr.ok()?;
            Ok(true)
        }
    }
    pub fn capture(&self) -> Result<Vec<u8>> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..self.props.clone()
            };
            let read = self.dc.CreateBitmap(self.dims, None, 0, &props)?;
            read.CopyFromBitmap(None, &self.canvas, None)?;
            let map = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut bytes = Vec::new();
            for y in 0..self.dims.height {
                bytes.extend_from_slice(std::slice::from_raw_parts(
                    map.bits.add((y * map.pitch) as usize),
                    self.dims.width as usize * 4,
                ));
            }
            read.Unmap()?;
            Ok(bytes)
        }
    }
}
include!("content.rs");
include!("pages.rs");
include!("memo_page.rs");
include!("tools_page.rs");
include!("settings_page.rs");
include!("agent_page.rs");
