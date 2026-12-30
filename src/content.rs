enum LabelY {
    Center(f32),
    Bottom(f32),
    MidLeft(f32),
    MidRight(f32),
}
const COVER_Y: f32 = 12.;
const COVER_SIZE: f32 = 45.;
const WHITE: u32 = 0xffffff;
const AMBER: u32 = 0xff9f0a;
impl Renderer {
    fn cover_size(&self) -> f32 {
        let dpi = self.dims.width as f32 / W;
        let scale = crate::motion::PANEL_SCALE;
        (((TOP + (COVER_Y + COVER_SIZE) * scale) * dpi).round() / dpi - TOP) / scale - COVER_Y
    }
    fn album(&self, d: &Data, x: f32, y: f32, size: f32, track: usize) {
        if !d.tools.prefs.spin || d.angle == 0. {
            return self.art(x, y, size, track);
        }
        let center = Vector2 {
            X: x + size * 0.5,
            Y: y + size * 0.5,
        };
        unsafe {
            let mut old = Matrix3x2::default();
            self.dc.GetTransform(&mut old);
            self.dc
                .SetTransform(&(Matrix3x2::rotation_around(d.angle, center) * old));
            self.art(x + size * 0.09, y + size * 0.09, size * 0.82, track);
            self.dc.SetTransform(&old);
        }
    }
    fn art(&self, x: f32, y: f32, size: f32, track: usize) {
        if track == 0 || (track >= 4 && self.live_art[track - 4].is_some()) {
            unsafe {
                self.dc.DrawBitmap(
                    if track == 0 {
                        &self.cover
                    } else {
                        self.live_art[track - 4].as_ref().unwrap()
                    },
                    Some(&rect(x, y, size, size)),
                    1.,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            }
            return;
        }
        let (base, deep, high, mid) = [
            (0x321930, 0x100c24, 0xffc4ca, 0xe95890),
            (0x19324a, 0x061024, 0x9cefed, 0x4284ff),
            (0x472026, 0x1f0e18, 0xffe3ab, 0xf46a35),
        ][track % 3];
        self.pill(x, y, size, size, size * 0.18, base);
        // A folded ribbon drawn at the current artwork resolution.
        for i in 0..24 {
            let t = i as f32 / 23.;
            let phase = t * 4.6 + track as f32;
            let px = x + size * (0.5 + 0.19 * (phase * 1.3).sin());
            let py = y + size * (0.16 + t * 0.68);
            let dx = size * (0.085 + 0.115 * phase.cos().abs());
            let dy = size * 0.09 * (phase * 1.5).sin();
            self.line(
                (px - dx, py - dy),
                (px + dx, py + dy),
                size * 0.059,
                if i % 6 == 5 {
                    deep
                } else if i % 6 < 2 {
                    high
                } else {
                    mid
                },
            );
        }
    }
    fn wave(&self, x: f32, y: f32, d: &Data, strength: f32) {
        if !d.tools.prefs.wave {
            return;
        }
        let tint = [0xff779d, 0x92d7ff, 0xf8bb7b][d.track % 3];
        for i in 0..7 {
            let n = i as f32;
            let h = strength
                * if d.play_mix > 0. {
                    1.6 + (12. - (n - 3.).abs() * 1.55) * d.bands[i]
                } else {
                    1.6
                };
            self.pill(x + n * 2.42, y - h / 2., 1.54 * strength, h, 0.77, tint);
        }
    }
    fn triangle(&self, x: f32, y: f32, k: f32, c: u32) -> Result<()> {
        let vertices = [(-4., -6.), (6., 0.), (-4., 6.)];
        let mut outline = Vec::with_capacity(21);
        for i in 0..3 {
            let (cx, cy) = vertices[i];
            let (px, py) = vertices[(i + 2) % 3];
            let (nx, ny) = vertices[(i + 1) % 3];
            for j in 0..=6 {
                let t = j as f32 / 6.;
                let prev = 0.21 * (1. - t) * (1. - t);
                let next = 0.21 * t * t;
                outline.push(point(
                    x + k * (cx + (px - cx) * prev + (nx - cx) * next),
                    y + k.abs() * (cy + (py - cy) * prev + (ny - cy) * next),
                ));
            }
        }
        self.poly(&outline, c)
    }
    fn play(&self, x: f32, y: f32, on: bool, k: f32, c: u32) -> Result<()> {
        if on {
            for i in [-5., 1.] {
                self.pill(x + i * k, y - 7. * k, 4. * k, 14. * k, k * 1.28, c);
            }
        } else {
            self.triangle(x, y, k * 1.04, c)?;
        }
        Ok(())
    }
    fn transport(&self, y: f32, d: &Data) -> Result<()> {
        let t = d.play_mix.clamp(0., 1.);
        let k = 1.72
            * d.press.scale(Hit::Play)
            * (1. - 0.11 * (std::f32::consts::PI * t).sin() + 0.6 * (d.play_mix - t).abs());
        if t >= 0.999 || t <= 0.001 {
            return self.play(CX, y, t > 0.5, k, WHITE);
        }
        for (i, (left, right, high, low)) in [(-4.16, 0.35, 6.24, 3.54), (0.3, 6.24, 3.56, 0.)]
            .into_iter()
            .enumerate()
        {
            let a = mix(left, if i == 0 { -5. } else { 1. }, t);
            let b = mix(right, if i == 0 { -1. } else { 5. }, t);
            let h = mix(high, 7., t);
            let l = mix(low, 7., t);
            let pts = [(a, -h), (b, -l), (b, l), (a, h)];
            let mut path = Vec::with_capacity(24);
            for j in 0..4 {
                let (x, z) = pts[j];
                let (u, v) = pts[(j + 3) % 4];
                let (p, q) = pts[(j + 1) % 4];
                for n in 0..6 {
                    let f = n as f32 / 5.;
                    let s = 0.2 * (1. - f).powi(2);
                    let r = 0.2 * f * f;
                    path.push(point(
                        CX + k * (x + s * (u - x) + r * (p - x)),
                        y + k * (z + s * (v - z) + r * (q - z)),
                    ));
                }
            }
            self.poly(&path, WHITE)?;
        }
        Ok(())
    }
    fn clock_icon(&self, x: f32, y: f32, d: &Data) {
        if d.countdown > 0 {
            let remaining = (d.timer / d.countdown as f64).clamp(0., 1.) as f32;
            let radius = 7.3;
            self.dot(x, y, radius + 1., 0x503009);
            self.dot(x, y, radius - 1., 0);
            let at = |fraction: f32| {
                let (sn, cs) = (fraction * std::f32::consts::TAU).sin_cos();
                (x + radius * sn, y - radius * cs)
            };
            let arc = if d.expired { 1. } else { remaining };
            let steps = (arc * 48.).ceil() as usize;
            for i in 0..steps {
                self.line(
                    at(arc * i as f32 / steps as f32),
                    at(arc * (i + 1) as f32 / steps as f32),
                    1.9,
                    AMBER,
                );
            }
            if d.expired {
                self.line((x - 2.8, y), (x - 0.7, y + 2.), 1.4, AMBER);
                self.line((x - 0.7, y + 2.), (x + 3., y - 2.), 1.4, AMBER);
            } else if d.running {
                self.pill(x - 2.4, y - 2.4, 4.8, 4.8, 1., AMBER);
            } else {
                for offset in [-1.6, 1.6] {
                    self.pill(x + offset - 0.7, y - 2.6, 1.4, 5.2, 0.6, AMBER);
                }
            }
            return;
        }
        self.dot(x, y, 6.3, AMBER);
        self.dot(x, y, 4.8, 0x000000);
        self.line((x, y), (x + 1., y - 3.), 1.35, AMBER);
        self.pill(x - 1.6, y - 8., 3.2, 1.5, 0.7, AMBER);
        self.line((x + 4., y - 4.), (x + 5., y - 5.), 1.3, AMBER);
    }
    fn song(&mut self, l: f32, track: usize, shared: bool) -> Result<()> {
        let meta = if track >= 4 {
            Some(self.metadata[track - 4].clone())
        } else {
            None
        };
        let (title, artist) = if let Some((t, a)) = &meta {
            (t.as_str(), a.as_str())
        } else {
            [
                ("就是爱你", "陶喆"),
                ("Blue Current", "Aster"),
                ("余晖", "North Pier"),
            ][track % 3]
        };
        if !shared {
            self.art(l + 15., COVER_Y, self.cover_size(), track);
        }
        self.label(
            title,
            l + 67.,
            LabelY::Bottom(COVER_Y + self.cover_size() - 14.),
            123.,
            (12, true),
            WHITE,
        )?;
        self.label(
            artist,
            l + 67.,
            LabelY::Bottom(COVER_Y + self.cover_size()),
            123.,
            (11, true),
            0xababaf,
        )?;

        Ok(())
    }
    fn panel_header(&mut self, f: Frame, d: &Data) -> Result<()> {
        let l = Mode::Panel.layout().left();
        if !f.shared_art {
            self.wave(l + 205., 35., d, 1.);
        }
        let dt = d.time - d.switch_start;
        let cover = |this: &Self, track, x, scale: f32| {
            let size = this.cover_size();
            let inset = (1. - scale * (0.87 + 0.13 * d.play_mix)) * size * 0.5;
            this.album(
                d,
                l + 15. + x + inset,
                COVER_Y + inset,
                size - 2. * inset,
                track,
            );
        };
        if (0.0..0.4).contains(&dt) && !f.shared_art {
            let fade = smooth(dt / 0.175);
            let (travel, _) = spring(1., 0., 0., 29., 0.75, dt);
            for (track, opacity, x) in [
                (d.previous_track, 1. - fade, -13. * fade),
                (d.track, fade, 15. * travel),
            ] {
                if opacity < 0.002 {
                    continue;
                }
                unsafe {
                    self.dc.PushLayer(
                        &D2D1_LAYER_PARAMETERS1 {
                            contentBounds: rect(0., 0., W, H),
                            maskTransform: matrix(1., 0., 0.),
                            opacity,
                            ..Default::default()
                        },
                        None,
                    );
                }
                cover(self, track, d.direction * x, 1. - 0.19 * (x / 15.).abs());
                unsafe {
                    self.dc.PopLayer();
                }
            }
            // Separate text phases prevent overlapping glyphs at the halfway point.
            let (track, x, opacity) = if dt < 0.067 {
                (d.previous_track, -6. * fade, 1. - smooth(dt / 0.067))
            } else {
                (d.track, 7. * travel, smooth((dt - 0.067) / 0.115))
            };
            unsafe {
                self.dc.PushLayer(
                    &D2D1_LAYER_PARAMETERS1 {
                        contentBounds: rect(0., 0., W, H),
                        maskTransform: matrix(1., 0., 0.),
                        opacity,
                        ..Default::default()
                    },
                    None,
                );
            }
            let result = self.song(l + d.direction * x, track, true);
            unsafe {
                self.dc.PopLayer();
            }
            result?;
        } else {
            if !f.shared_art {
                cover(self, d.track, 0., 1.);
            }
            self.song(l, d.track, true)?;
        }
        Ok(())
    }
    fn arc(&self, x: f32, y: f32, r: f32, value: f32, width: f32, c: u32) {
        let at = |i: f32| {
            let (sn, cs) = (std::f32::consts::TAU * value * i / 52.).sin_cos();
            (x + r * sn, y - r * cs)
        };
        for i in 0..52 {
            self.line(at(i as f32), at((i + 1) as f32), width, c);
        }
    }
    fn toolbar(&mut self, d: &Data) -> Result<()> {
        let k = smooth((d.toolbar - 0.27) / 0.73);
        let y = TOP + 15. - (1. - k) * 4.5;
        unsafe {
            self.dc.PushLayer(
                &D2D1_LAYER_PARAMETERS1 {
                    contentBounds: rect(0., 0., W, H),
                    maskTransform: matrix(1., 0., 0.),
                    opacity: k,
                    ..Default::default()
                },
                None,
            );
        }
        for (slot, delta) in crate::tabs::layout(d.order, d.no_timer) {
            let i = d.order[slot];
            let k_bar = k;
            let k = d.highlights[slot].0.clamp(0., 1.);
            let x = CX + delta * (0.955 + 0.045 * k_bar);
            if k > 0.008 {
                let shade = (42. * k).round() as u32;
                self.dot(x, y, 8. + 2. * k, shade * 0x010101 + (3. * k) as u32);
            }
            let shade = (162. + 93. * (k * 1.5).min(1.)).round() as u32;
            self.symbol(
                crate::tabs::ITEMS[i].1,
                x,
                y,
                shade * 0x010101 + (7. * (1. - k * 1.5).max(0.)) as u32,
            );
        }
        unsafe {
            self.dc.PopLayer();
        }
        Ok(())
    }
    fn content(&mut self, f: Frame, d: &Data) -> Result<()> {
        let m = f.content;
        let g = m.layout();
        let l = g.left();
        let r = g.right();
        let y = g.h / 2.;
        match m {
            Mode::Idle | Mode::Dual | Mode::Music => {}
            Mode::Unread => {
                if let Some(e) = d.history.items.front() {
                    if !self.app_logo(&e.card, l + 16., y) {
                        self.mono_mark(24, l + 16., y, 0x88bcff);
                    }
                    let title = &e.card.title;
                    let font = self.format_for(title, 11, true)?;
                    let mut metrics = DWRITE_TEXT_METRICS::default();
                    unsafe {
                        self.dw
                            .CreateTextLayout(
                                &title.encode_utf16().collect::<Vec<_>>(),
                                &font,
                                4096.,
                                26.,
                            )?
                            .GetMetrics(&mut metrics)?;
                    }
                    let travel = (metrics.width - 68.).max(0.);
                    if travel < 1. || d.time == 0. {
                        self.tool_text(title, l + 29., y, 69., (11, true), 0xf5f5fa)?;
                    } else {
                        let run = travel / 24.;
                        let age = e.received.elapsed().as_secs_f32() % (run + 3.4);
                        let offset = ((age - 1.4) * 24.).clamp(0., travel)
                            * (1. - smooth((age - run - 2.8) / 0.6));
                        unsafe {
                            self.dc.PushAxisAlignedClip(
                                &rect(l + 29., 0., 69., 27.),
                                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            );
                        }
                        let result = self.tool_text(
                            title,
                            l + 29. - offset,
                            y,
                            metrics.width + 3.,
                            (11, true),
                            0xf5f5fa,
                        );
                        unsafe {
                            self.dc.PopAxisAlignedClip();
                        }
                        result?;
                    }
                    self.tool_text(&e.card.source, r - 95., y, 57., (11, false), 0xaaaab3)?;
                    let n = d.history.unread();
                    if n > 1 {
                        self.label(
                            &format!("+{}", n - 1),
                            r - 11.,
                            LabelY::MidRight(y),
                            27.,
                            (11, true),
                            0x69afff,
                        )?;
                    } else {
                        self.dot(r - 16., y, 3., 0x559fff);
                    }
                }
            }
            Mode::Agents | Mode::AgentLive => self.agent_panel(m, d)?,
            Mode::Clipboard
            | Mode::Shelf
            | Mode::More
            | Mode::Find
            | Mode::Monitor
            | Mode::Interaction
            | Mode::Preferences => self.tools_page(m, d)?,
            Mode::Focus | Mode::Memo | Mode::Prompt | Mode::Agenda => self.daily_page(m, d)?,
            Mode::Status => {
                let battery = d.status.battery;
                let online = d.status.online;
                for (i, (name, value, progress, tint)) in [
                    (
                        "电池",
                        battery
                            .map(|v| format!("{v}%"))
                            .unwrap_or_else(|| "无电池".into()),
                        battery.unwrap_or(0) as f32 / 100.,
                        0x51df91,
                    ),
                    (
                        "网络",
                        match online {
                            Some(true) => "已联网",
                            Some(false) => "离线",
                            None => "检测中",
                        }
                        .into(),
                        if online == Some(true) { 1. } else { 0. },
                        0x68baff,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = l
                        + 32.
                        + (if d.tools.prefs.network_first {
                            1 - i
                        } else {
                            i
                        }) as f32
                            * 126.;
                    self.arc(x, 51., 14., 1., 3.2, 0x303036);
                    if progress > 0. {
                        self.arc(x, 51., 14., progress, 3.2, tint);
                    }
                    self.dot(x, 51., 3., tint);
                    self.text(name, x + 24., 41., 66., (11, false), 0x9999a2)?;
                    self.text(&value, x + 24., 59., 67., (13, true), WHITE)?;
                }
            }
            Mode::Notice => {
                let card = &d.card;
                let x = l + 16.;
                let y = 16.;
                let icon = match card.source.as_str() {
                    "喝水提醒" => 25,
                    "系统监控" => 13,
                    "番茄钟" => 2,
                    "课表" => 19,
                    "闹钟" => 1,
                    "屏幕搜索" => 14,
                    "Codex" => 21,
                    "Claude" => 22,
                    "Antigravity" => 23,
                    source => crate::distribution::NAMES
                        .iter()
                        .position(|&n| source == n)
                        .map_or(24, |i| 16 + i),
                };
                if !self.app_logo(card, x + 7., y) {
                    self.mono_mark(icon, x + 7., y, 0xededf1);
                }
                self.text(&card.source, x + 20., y, 73., (11, true), 0xccccd1)?;
                let tag = if card.count > 1 {
                    format!("{} 条", card.count)
                } else {
                    "刚刚".into()
                };
                self.label(
                    &tag,
                    r - 16.,
                    LabelY::MidRight(y),
                    62.,
                    (10, false),
                    0x98989f,
                )?;
                let detailed = crate::distribution::NAMES
                    .iter()
                    .position(|&n| n == card.source)
                    .is_none_or(|i| d.tools.prefs.details[i]);
                self.text(
                    &card.title,
                    x,
                    if detailed { 41. } else { 50. },
                    g.w - 32.,
                    (13, true),
                    WHITE,
                )?;
                if detailed {
                    self.text(&card.body, x, 61., g.w - 32., (12, false), 0xbdbdc4)?;
                }
            }
            Mode::Panel => {
                if !f.shared_art && !(0. ..0.32).contains(&(d.time - d.switch_start)) {
                    self.panel_header(f, d)?;
                }
                let pos = d.pos as u32;
                let end = (d.duration as u32).max(pos);
                self.label(
                    &format!("{}:{:02}", pos / 60, pos % 60),
                    l + 15.,
                    LabelY::MidLeft(77.),
                    28.,
                    (10, true),
                    0xa3a3a8,
                )?;
                self.label(
                    &format!("-{}:{:02}", (end - pos) / 60, (end - pos) % 60),
                    r - 15.,
                    LabelY::MidRight(77.),
                    33.,
                    (10, true),
                    0xa3a3a8,
                )?;
                let track_h = 8. + 10. * (1. - d.press.scale(Hit::Seek));
                let top = 77. - track_h * 0.5;
                let w = g.w - TRACK_INSET * 2.;
                self.pill(l + TRACK_INSET, top, w, track_h, track_h * 0.5, 0x38383a);
                let progress = d.progress();
                if progress > 0. {
                    let fill = (w * progress).max(6.);
                    unsafe {
                        self.dc.PushAxisAlignedClip(
                            &rect(l + TRACK_INSET - 1., top - 1., fill + 1., track_h + 2.),
                            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        );
                        self.pill(l + TRACK_INSET, top, w, track_h, track_h * 0.5, 0xe5e5ea);
                        self.dc.PopAxisAlignedClip();
                    }
                }
                let controls = 108. + f.blur * 1.25;
                self.transport(controls, d)?;
                for sign in [-1., 1.] {
                    let k = d
                        .press
                        .scale(if sign < 0. { Hit::Previous } else { Hit::Next });
                    for offset in [-6., 6.] {
                        self.triangle(
                            CX + sign * (62. + offset * k),
                            controls,
                            sign * 1.36 * k,
                            WHITE,
                        )?;
                    }
                }
            }
            Mode::Clock => {
                self.clock_icon(l + 14., y + 0.5, d);
                let s = if d.countdown > 0 {
                    d.timer.ceil() as u32
                } else {
                    d.timer as u32
                };
                self.text(
                    &if d.expired {
                        "时间到".into()
                    } else {
                        format!("{}:{:02}", s / 60, s % 60)
                    },
                    r - 33. + f.blur * 1.6,
                    y,
                    33.,
                    (11, true),
                    AMBER,
                )?;
            }
            Mode::Timer => {
                let x = l + 24.;
                let k = d.press.scale(Hit::Pause);
                self.dot(x, y, 15. * k, 0x492b04);
                self.play(x, y, d.running, 0.93 * k, AMBER)?;
                let cx = x + 36.;
                self.dot(cx, y, 15. * d.press.scale(Hit::Lap), 0x38383a);
                if d.running && d.countdown == 0 {
                    let mut arc = Vec::with_capacity(98);
                    for radius in [7.55, 5.55] {
                        for i in 0..=48 {
                            let t = if radius > 6. { i } else { 48 - i };
                            let a = -0.77 + 5.4 * t as f32 / 48.;
                            arc.push(point(cx + radius * a.cos(), y + 1. + radius * a.sin()));
                        }
                    }
                    self.poly(&arc, WHITE)?;
                    self.dot(cx + 4.7, y - 3.56, 1., WHITE);
                    self.triangle(cx + 0.24, y - 5.55, 0.46, WHITE)?;
                } else {
                    for n in [-1., 1.] {
                        self.line((x + 31., y - 5. * n), (x + 41., y + 5. * n), 1.8, WHITE);
                    }
                }
                let ticks = (d.timer * 100.).round() as u64;
                if d.countdown > 0 {
                    self.text(
                        if d.expired {
                            "时间到"
                        } else if d.running {
                            "倒计时"
                        } else {
                            "已暂停"
                        },
                        r - 79. + f.blur * 1.85,
                        10.,
                        80.,
                        (10, true),
                        if d.expired { WHITE } else { AMBER },
                    )?;
                } else if let Some(lap) = d.lap {
                    self.text(
                        &format!("分段   {lap:.2}"),
                        r - 80. + f.blur * 1.85,
                        11.,
                        80.,
                        (10, false),
                        0xffb340,
                    )?;
                }
                self.text(
                    &format!(
                        "{:02}:{:02}.{:02}",
                        ticks / 6000 % 100,
                        ticks / 100 % 60,
                        ticks % 100
                    ),
                    r - 79. + f.blur * 1.85,
                    y + 4.,
                    82.,
                    (17, true),
                    AMBER,
                )?;
            }
            Mode::Volume | Mode::Light => {
                let x = l + 21.;
                let y = y + 1.;
                let level = if m == Mode::Volume { d.volume } else { d.light };
                if m == Mode::Volume {
                    self.pill(x - 9., y - 3.6, 6., 7.2, 1.2, WHITE);
                    self.poly(
                        &[
                            point(x - 5., y - 3.5),
                            point(x - 0.7, y - 7.3),
                            point(x + 0.4, y - 7.3),
                            point(x + 0.9, y - 6.6),
                            point(x + 0.9, y + 6.6),
                            point(x + 0.4, y + 7.3),
                            point(x - 0.7, y + 7.3),
                            point(x - 5., y + 3.5),
                        ],
                        WHITE,
                    )?;
                    if level < 0.01 {
                        self.line((x - 9., y - 9.), (x + 9., y + 9.), 1.8, WHITE);
                    } else {
                        for i in 0..(level * 3.).ceil() as i32 {
                            let radius = 6. + i as f32 * 3.;
                            for j in -5..5 {
                                let p = |j: i32| {
                                    let a = j as f32 * 0.121;
                                    (x - 1. + a.cos() * radius, y + a.sin() * radius)
                                };
                                self.line(p(j), p(j + 1), 1.8, WHITE);
                            }
                        }
                    }
                } else {
                    self.dot(x, y, 4.7, WHITE);
                    for i in 0..8 {
                        let a = i as f32 * std::f32::consts::FRAC_PI_4;
                        let p = |k: f32| (x + a.cos() * k, y + a.sin() * k);
                        self.line(p(7.), p(9.), 1.6, WHITE);
                    }
                }
                let pitch = (g.w - 59.) / 16.;
                for i in 0..16 {
                    let ink = if (i as f32) < (level * 16.).round() {
                        WHITE
                    } else {
                        0x48484a
                    };
                    let x = l + 40. + i as f32 * pitch;
                    let w = pitch - 0.7;
                    let a = if i == 0 { 1.5 } else { 0. };
                    let b = if i == 15 { 1.5 } else { 0. };
                    self.pill(x + a, y - 1.5, w - a - b, 3., 0.25, ink);
                    if a > 0. {
                        self.dot(x + a, y, a, ink);
                    }
                    if b > 0. {
                        self.dot(x + w - b, y, b, ink);
                    }
                }
            }
        }
        Ok(())
    }
}
