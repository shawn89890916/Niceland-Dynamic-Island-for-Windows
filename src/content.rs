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
        // Slots 0..4 are bundled demo media. Live sessions always use slots 4 and 5.
        if track < 4 || self.live_art[track - 4].is_some() {
            unsafe {
                self.dc.DrawBitmap(
                    if track < 4 {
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
        if let Some((dc, svg)) = &self.placeholder {
            unsafe {
                let mut old = Matrix3x2::default();
                dc.GetTransform(&mut old);
                dc.SetTransform(&(matrix(size / 100., x, y) * old));
                dc.DrawSvgDocument(svg);
                dc.SetTransform(&old);
            }
        }
    }
    fn wave(&self, x: f32, y: f32, d: &Data, strength: f32) {
        if !d.tools.prefs.wave || strength < 0.01 {
            return;
        }
        let tint = if d.track >= 4 {
            self.colors[d.track - 4]
        } else {
            0xbcbcc4
        };
        let b = d.bands;
        let levels = [
            b[0] * 0.65 + b[1] * 0.35,
            b[2],
            b[3],
            b[4],
            b[5] * 0.7 + b[6] * 0.3,
        ];
        for (i, level) in levels.into_iter().enumerate() {
            let amplitude = ((level - 0.08) / 0.82).clamp(0., 1.);
            let width = 1.85 * strength;
            let height = width
                + strength
                    * [6., 9., 11., 9., 6.][i]
                    * amplitude.powf(1.32)
                    * d.play_mix.clamp(0., 1.);
            self.pill(
                x + 8. + (i as f32 - 2.) * 3.23 - width / 2.,
                y - height / 2.,
                width,
                height,
                width / 2.,
                tint,
            );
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
        let k = 1.72 * d.press.scale(Hit::Play);
        // The outgoing symbol folds down before the incoming one grows.
        let on = d.play_mix >= 0.5;
        let t = (2. * d.play_mix - 1.).abs().min(1.16);
        let angle = if on == d.playing { -6. } else { 6. } * (1. - t);
        {
            unsafe {
                let mut old = Matrix3x2::default();
                self.dc.GetTransform(&mut old);
                self.dc.SetTransform(
                    &(Matrix3x2::rotation_around(angle, Vector2 { X: CX, Y: y }) * old),
                );
                self.dc.PushLayer(
                    &D2D1_LAYER_PARAMETERS1 {
                        contentBounds: rect(0., 0., W, H),
                        maskTransform: matrix(1., 0., 0.),
                        opacity: 0.38 + 0.62 * t.min(1.),
                        ..Default::default()
                    },
                    None,
                );
                let result = self.play(
                    CX,
                    y,
                    on,
                    k * (0.33 + 0.67 * t),
                    if d.controls[1] { WHITE } else { 0x56565e },
                );
                self.dc.PopLayer();
                self.dc.SetTransform(&old);
                result?;
            }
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
    fn song(&mut self, l: f32, track: usize) -> Result<()> {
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

        let dt = d.time - d.switch_start;
        let cover = |this: &Self, track, x, scale: f32| {
            let size = this.cover_size();
            let inset = (1. - scale * (0.80 + 0.20 * d.play_mix)) * size * 0.5;
            this.album(
                d,
                l + 15. + x + inset,
                COVER_Y + inset,
                size - 2. * inset,
                track,
            );
        };
        if (0.0..0.45).contains(&dt) && !f.shared_art && !d.same_cover {
            let fade = artwork_phase(dt);

            for (track, opacity, scale) in [
                (
                    d.previous_track,
                    if self
                        .live_art
                        .get(d.track.wrapping_sub(4))
                        .is_some_and(Option::is_none)
                    {
                        1. - fade
                    } else {
                        1.
                    },
                    1.,
                ),
                (d.track, fade, 1.25 - 0.25 * fade),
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
                unsafe {
                    self.dc.PushAxisAlignedClip(
                        &rect(l + 15., COVER_Y, self.cover_size(), self.cover_size()),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                }
                cover(self, track, 0., scale);
                unsafe {
                    self.dc.PopAxisAlignedClip();
                }
                unsafe {
                    self.dc.PopLayer();
                }
            }
        } else {
            if !f.shared_art {
                cover(self, d.track, 0., 1.);
            }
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
            Mode::Agents | Mode::AgentLive => self.agent_panel(m, d)?,
            Mode::Clipboard
            | Mode::Shelf
            | Mode::More
            | Mode::Find
            | Mode::Everything
            | Mode::Obsidian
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
                if let Some(b) = d.tools.buds {
                    for (i, name) in ["左", "右", "盒"].into_iter().enumerate() {
                        let x = l + 16. + 79. * i as f32;
                        let elapsed = (d.time - d.tools.buds_changed - i as f32 * 0.025).max(0.);
                        let y = 94. + crate::motion::spring(5., 0., 0., 28., 0.82, elapsed).0;
                        self.pill(x, y - 12., 75., 24., 12., 0x161719);
                        self.tool_text(name, x + 8., y, 14., (10, true), 0xa9a9b0)?;
                        let level = b.cells[i];
                        let tint = if level.is_some_and(|v| v <= 20) {
                            0xff695f
                        } else {
                            0x53de91
                        };
                        self.tool_text(
                            &level.map_or("—".into(), |v| format!("{v}%")),
                            x + 23.,
                            y,
                            36.,
                            (11, true),
                            if level.is_some() { tint } else { 0x8d8d92 },
                        )?;
                        if b.charging[i] && level.is_some() {
                            self.symbol(15, x + 64., y, tint);
                        }
                    }
                } else {
                    self.symbol(26, l + 26., 94., 0xa7a7ae);
                    let name = if !d.tools.prefs.activity[1] {
                        "蓝牙提醒已关闭"
                    } else if d.tools.audio_name.is_empty() {
                        "未检测到蓝牙音频设备"
                    } else {
                        &d.tools.audio_name
                    };
                    self.tool_text(name, l + 42., 94., 201., (11, false), 0xb0b0b8)?;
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
                    "电源" => 15,
                    "蓝牙音频" => 26,
                    "剪贴板" => 9,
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
                for sign in [-1., 1.] {
                    self.line((l + 213. + sign * 3., 51.), (l + 213., 54.), 1.35, 0xa1a1a6);
                }
                if !f.shared_art {
                    self.wave(l + 205., 35., d, 1.);
                    self.song(l, d.track)?;
                }
                if !f.shared_art
                    && (d.same_cover || !(0. ..0.45).contains(&(d.time - d.switch_start)))
                {
                    self.panel_header(f, d)?;
                }
                if d.mix.open {
                    for (i, name) in ["应用", "系统"].into_iter().enumerate() {
                        let value = d.mix.values[i];
                        let y = 78.
                            + i as f32 * 31.
                            + crate::motion::spring(
                                6.,
                                0.,
                                0.,
                                28.,
                                0.8,
                                (d.time - d.mix.start - 0.025 * i as f32).max(0.),
                            )
                            .0;
                        let c = if value.is_some() { WHITE } else { 0x727277 };
                        self.tool_text(name, l + 16., y, 29., (11, true), c)?;
                        let h = if d.mix.drag == Some(i) { 12. } else { 8. };
                        self.pill(l + 47., y - h / 2., 139., h, h / 2., 0x353539);
                        let v = value.unwrap_or(0.);
                        if v > 0. {
                            self.pill(l + 47., y - h / 2., (139. * v).max(h), h, h / 2., WHITE);
                        }
                        let text =
                            value.map_or_else(|| "—".into(), |f| format!("{:.0}%", f * 100.));
                        self.label(&text, r - 14., LabelY::MidRight(y), 33., (10, true), c)?;
                    }
                } else {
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
                                if d.controls[if sign < 0. { 0 } else { 2 }] {
                                    WHITE
                                } else {
                                    0x56565e
                                },
                            )?;
                        }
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
                        if s >= 6000 {
                            format!("{}h{:02}", s / 3600, s % 3600 / 60)
                        } else {
                            format!("{}:{:02}", s / 60, s % 60)
                        }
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
                    &if d.countdown > 0 && ticks >= 600000 {
                        format!(
                            "{:02}:{:02}:{:02}",
                            ticks / 360000,
                            ticks / 6000 % 60,
                            ticks / 100 % 60
                        )
                    } else {
                        format!(
                            "{:02}:{:02}.{:02}",
                            ticks / 6000 % 100,
                            ticks / 100 % 60,
                            ticks % 100
                        )
                    },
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
