impl Renderer {
    fn tool_text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        font: (u32, bool),
        c: u32,
    ) -> Result<()> {
        self.label(s, x, LabelY::MidLeft(y), w, font, c)
    }
    fn preview_image(&self, pixels: &[u8], x: f32, y: f32, size: f32) -> Result<()> {
        if pixels.len() != 64 * 64 * 4 {
            return Ok(());
        }
        unsafe {
            let bmp = self.dc.CreateBitmap(
                D2D_SIZE_U {
                    width: 64,
                    height: 64,
                },
                Some(pixels.as_ptr().cast()),
                256,
                &D2D1_BITMAP_PROPERTIES1 {
                    bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                    dpiX: 96.,
                    dpiY: 96.,
                    ..self.props.clone()
                },
            )?;
            self.dc.DrawBitmap(
                &bmp,
                Some(&rect(x, y, size, size)),
                1.,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        Ok(())
    }
    fn tools_page(&mut self, m: Mode, d: &Data) -> Result<()> {
        let t = &d.tools;
        let dim = 0x99999f;
        let white = 0xf6f6f8;
        let sky = 0x64d2ff;
        let font = (11, false);
        let flash = !t.flash.is_empty();
        let glow = |i: usize| t.glow[i].0.clamp(0., 1.);
        let shade = |i: usize, base: u32| ((base + (glow(i) * 22.) as u32) * 0x010101) + 2;
        let elapsed = (d.time - t.enter).max(0.);
        let lift = if t.enter > 0. && elapsed < 0.36 && d.time > 0. {
            spring(5., 0., 0., 30., 0.78, elapsed).0
        } else {
            0.
        };
        match m {
            Mode::More => {
                self.tool_text("更多组件", 27., 17., 94., (12, true), white)?;
                self.symbol(28, 223., 17., white);
                self.symbol(12, 261., 17., white);
                for (i, id) in t.more_items().enumerate() {
                    let (label, icon, _) = crate::tabs::ITEMS[id];
                    let x = 23. + (i % 4) as f32 * 64.5;
                    let y = 33. + (i / 4) as f32 * 45. - 1.4 * glow(i);
                    self.pill(x, y, 60., 41., 12., shade(i, 22));
                    self.symbol(icon, x + 30., y + 15., white);
                    self.tool_text(
                        label,
                        x + 30.
                            - if id == 16 {
                                18.
                            } else {
                                label.chars().count() as f32 * 5.5
                            },
                        y + 30.,
                        55.,
                        font,
                        0xd7d7db,
                    )?;
                }
            }
            Mode::Everything | Mode::Obsidian => {
                let p = &t.library;
                let notes = m == Mode::Obsidian;
                let accent = if notes { 0xbca5ff } else { 0xffb45a };
                self.line((34., 12.), (29., 17.), 1.5, white);
                self.line((29., 17.), (34., 22.), 1.5, white);
                self.tool_text(
                    if notes {
                        if p.obs.vault.is_empty() {
                            "知识库"
                        } else {
                            &p.obs.vault
                        }
                    } else {
                        "Everything"
                    },
                    46.,
                    17.,
                    74.,
                    (11, true),
                    white,
                )?;
                if notes {
                    for (id, x) in [(10, 195.), (3, 228.), (19, 262.)] {
                        self.symbol(id, x, 17., accent);
                    }
                } else {
                    self.tool_text("刷新", 238., 17., 37., font, accent)?;
                }
                self.pill(22., 27., 133., 32., 16., 0x141416);
                self.symbol(14, 36., 43., dim);
                if !p.active() {
                    self.tool_text(
                        if !p.query.is_empty() {
                            &p.query
                        } else if notes {
                            "笔记或速记内容"
                        } else {
                            "搜索文件"
                        },
                        49.,
                        43.,
                        99.,
                        font,
                        dim,
                    )?;
                }
                if notes {
                    for (x, s) in [(160., "全文"), (221., "＋速记")] {
                        self.pill(x, 29., 57., 28., 14., 0x211c2e);
                        self.tool_text(
                            s,
                            x + if x < 200. { 17. } else { 11. },
                            43.,
                            44.,
                            font,
                            if x < 200. && p.query.trim().is_empty() {
                                dim
                            } else {
                                accent
                            },
                        )?;
                    }
                } else {
                    for (x, s, w) in [
                        (159., crate::library::TYPES[p.filter], 39.),
                        (201., crate::library::SORT[p.sort], 40.),
                        (244., if p.asc { "↑" } else { "↓" }, 33.),
                    ] {
                        self.pill(x, 29., w, 28., 14., 0x261d14);
                        self.tool_text(
                            s,
                            x + if w < 35. { 11. } else { 9. },
                            43.,
                            28.,
                            font,
                            accent,
                        )?;
                    }
                }
                let start = p.first;
                if !p.rows().is_empty() {
                    self.pill(
                        22.,
                        62. + 35. * p.marker.0.clamp(0., 3.) + lift,
                        256.,
                        34.,
                        10.,
                        if notes { 0x241e33 } else { 0x2d2217 },
                    );
                    if p.rows().len() > 4 {
                        let h = (136. * 4. / p.rows().len() as f32).max(10.);
                        self.pill(
                            281.,
                            63. + (136. - h) * start as f32 / (p.rows().len() - 4) as f32,
                            2.,
                            h,
                            1.,
                            0x515156,
                        );
                    }
                }
                let elapsed = p
                    .changed
                    .filter(|_| !p.reduced)
                    .map_or(1., |t| t.elapsed().as_secs_f32());
                for (j, row) in p.rows().iter().enumerate().skip(start).take(4) {
                    let n = (j - start) as f32;
                    let y = 62.
                        + 35. * n
                        + lift
                        + spring(4., 0., 0., 31., 0.82, (elapsed - n * 0.014).max(0.)).0;
                    if j != p.index && glow(n as usize) > 0.01 {
                        self.pill(22., y, 256., 34., 10., shade(n as usize, 0));
                    }
                    self.tool_text(
                        &row.title,
                        31.,
                        y + if !notes && t.prefs.hide_paths {
                            17.
                        } else {
                            10.
                        },
                        if notes && !t.prefs.hide_dates {
                            134.
                        } else {
                            207.
                        },
                        (11, true),
                        white,
                    )?;
                    if notes && !t.prefs.hide_dates {
                        self.tool_text(&row.time, 170., y + 10., 75., (9, false), dim)?;
                    }
                    if notes || !t.prefs.hide_paths {
                        let folder = row
                            .path
                            .rsplit_once(['/', '\\'])
                            .map_or("", |(folder, _)| folder);
                        self.tool_text(
                            if folder.is_empty() {
                                "根目录"
                            } else {
                                folder
                            },
                            31.,
                            y + 24.,
                            207.,
                            (9, false),
                            dim,
                        )?;
                    }
                    self.symbol(10, 260., y + 17., if j == p.index { accent } else { dim });
                }
                let status = if !notes {
                    p.status.as_str()
                } else if p.obs.busy {
                    "正在读取…"
                } else if !p.obs.status.is_empty() {
                    &p.obs.status
                } else if p.obs.notes.is_empty() {
                    "未找到笔记"
                } else {
                    "最近修改"
                };
                self.tool_text(
                    status,
                    33.,
                    211.,
                    if notes { 161. } else { 230. },
                    (10, false),
                    dim,
                )?;
                if notes {
                    self.label(
                        &format!("#{}  ›", crate::library::TAGS[p.tag]),
                        264.,
                        LabelY::MidRight(211.),
                        65.,
                        (10, true),
                        accent,
                    )?;
                }
            }
            Mode::Find | Mode::Monitor => {
                self.line((34., 12.), (29., 17.), 1.5, white);
                self.line((29., 17.), (34., 22.), 1.5, white);
                if m == Mode::Find {
                    self.tool_text("屏幕搜索", 43., 17., 83., (12, true), white)?;
                    self.pill(22., 27., 256., 32., 16., 0x141416);
                    self.symbol(14, 36., 43., dim);
                    if !t.search.active() {
                        self.tool_text("查找文字", 49., 43., 95., (12, false), dim)?;
                    }
                    let (count, hint) = t.search.labels();
                    if !count.is_empty() {
                        self.label(&count, 188., LabelY::MidRight(43.), 37., (10, false), dim)?;
                    }
                    for (x, sign) in [(200., -1.), (228., 1.)] {
                        self.line((x - 4., 43. - 2. * sign), (x, 43. + 2. * sign), 1.4, white);
                        self.line((x, 43. + 2. * sign), (x + 4., 43. - 2. * sign), 1.4, white);
                    }
                    self.arc(258., 43., 5., 0.87, 1.3, white);
                    self.line((254., 38.), (257., 38.), 1.3, white);
                    self.line((257., 38.), (256., 35.5), 1.3, white);
                    self.tool_text(hint, 33., 74., 236., font, dim)?;
                } else {
                    self.tool_text("系统监控", 43., 17., 83., (12, true), white)?;
                    self.label("最近 60 秒", 272., LabelY::MidRight(17.), 90., font, dim)?;
                    for (i, name) in ["CPU", "内存", "GPU", "网络"].iter().enumerate() {
                        let (v, detail, c, points) = t.graph.tile(i);
                        let x = 19. + 66.5 * i as f32;
                        self.pill(x, 31., 62., 99., 11., 0x18181b);
                        self.tool_text(name, x + 6., 46., 50., (11, true), dim)?;
                        self.tool_text(
                            &v,
                            x + 6.,
                            66.,
                            53.,
                            (if i == 3 { 11 } else { 17 }, true),
                            c,
                        )?;
                        if !detail.is_empty() {
                            self.tool_text(&detail, x + 5., 84., 54., (9, false), dim)?;
                        }
                        let u = if d.time > 0. {
                            smooth((d.time - t.graph.at) / 0.24)
                        } else {
                            1.
                        };
                        let mut prev = None;
                        for (j, &v) in points.iter().enumerate() {
                            if !v.is_finite() {
                                prev = None;
                                continue;
                            }
                            // Slide the history as the newest segment grows, keeping its endpoint anchored.
                            let shift = if points.len() > 1 { 1. - u } else { 0. };
                            let px = x + 6. + ((60 - points.len() + j) as f32 + shift) * 50. / 59.;
                            let y = 121. - v * 25.;
                            let (px, y) = if let Some((ax, ay)) = prev {
                                let tip = if j + 1 == points.len() {
                                    (mix(ax, px, u), mix(ay, y, u))
                                } else {
                                    (px, y)
                                };
                                unsafe {
                                    self.dc.DrawLine(
                                        point(tip.0, tip.1),
                                        point(tip.0, 121.),
                                        self.paint(c, 0.18),
                                        0.87,
                                        None,
                                    );
                                    self.dc.DrawLine(
                                        point(ax, ay),
                                        point(tip.0, tip.1),
                                        self.paint(c, 1.),
                                        1.05,
                                        None,
                                    );
                                }
                                tip
                            } else {
                                (px, y)
                            };
                            prev = Some((px, y));
                        }
                    }
                }
            }
            Mode::Preferences | Mode::Interaction => {
                let extra = m == Mode::Interaction;
                self.line((34., 12.), (29., 17.), 1.5, white);
                self.line((29., 17.), (34., 22.), 1.5, white);
                self.tool_text(
                    if extra { "交互与提醒" } else { "设置" },
                    43.,
                    17.,
                    64.,
                    (12, true),
                    white,
                )?;
                if flash {
                    self.tool_text(t.flash, 173., 17., 101., font, 0xff9f0a)?;
                } else {
                    self.label(
                        if extra {
                            "常用设置"
                        } else {
                            "交互与提醒  ›"
                        },
                        271.,
                        LabelY::MidRight(17.),
                        90.,
                        font,
                        0x9ecbff,
                    )?;
                }
                let names = if extra {
                    ["组件切换", "上沿工具栏", "查找时移动指针", "高负载提醒"]
                } else {
                    ["显示位置", "移出自动收起", "减少动态效果", "剪贴板历史"]
                };
                for (i, name) in names.iter().enumerate() {
                    let y = 45. + 29. * i as f32;
                    self.pill(23., y - 13., 254., 26., 8., shade(i, 22));
                    self.tool_text(name, 34., y, 136., font, white)?;
                    if i == 0 {
                        let value = if extra {
                            match t.delay {
                                250 => "悬停 250 ms",
                                500 => "悬停 500 ms",
                                _ => "点击",
                            }
                        } else {
                            &t.screen
                        };
                        self.label(value, 250., LabelY::MidRight(y), 112., font, dim)?;
                        self.line((258., y - 3.5), (262., y), 1.3, dim);
                        self.line((262., y), (258., y + 3.5), 1.3, dim);
                    } else {
                        let k = t.knobs[i - 1 + if extra { 3 } else { 0 }].0;
                        let c = k.clamp(0., 1.);
                        let rgb = ((60. - 12. * c) as u32) << 16
                            | ((60. + 149. * c) as u32) << 8
                            | (65. + 23. * c) as u32;
                        self.pill(238., y - 8., 28., 16., 8., rgb);
                        self.dot(246. + 12. * k, y, 6.3, white);
                    }
                }
            }
            Mode::Clipboard => {
                let title = if flash {
                    t.flash
                } else if !t.enabled {
                    "剪贴板"
                } else if t.clips.is_empty() {
                    "暂无记录"
                } else {
                    "点击以复制"
                };
                self.tool_text(
                    title,
                    26.,
                    18.,
                    103.,
                    font,
                    if flash { 0x30d158 } else { dim },
                )?;
                if !t.clips.is_empty() {
                    self.label(
                        &format!("{}/{}", t.scroll[0] + 1, t.clips.len()),
                        226.,
                        LabelY::MidRight(18.),
                        52.,
                        font,
                        dim,
                    )?;
                    self.tool_text("清空", 248., 18., 27., font, dim)?;
                }
                if !t.enabled {
                    self.symbol(9, CX, 48., 0xffd60a);
                    self.tool_text("仅在内存中保留新复制的内容", 78., 72., 174., font, dim)?;
                    self.pill(86., 91., 128., 29., 14.5, 0x28282b);
                    self.tool_text("开启剪贴板历史", 112., 105., 93., (11, true), white)?;
                } else if t.clips.is_empty() {
                    self.symbol(9, CX, 84., 0x737378);
                }
                for (i, c) in t.clips.iter().skip(t.scroll[0]).take(3).enumerate() {
                    let y = 52. + 38. * i as f32 + lift;
                    if glow(i) > 0.01 {
                        self.pill(23., y - 18., 254., 36., 10., shade(i, 1));
                    }
                    self.pill(29., y - 14., 28., 28., 8., 0x19191c);
                    if c.fmt == crate::clips::TEXT {
                        self.symbol(3, 43., y, 0xffd60a);
                    } else if !c.files.is_empty() {
                        self.symbol(10, 43., y, sky);
                    } else {
                        self.preview_image(&c.thumb, 31., y - 12., 24.)?;
                    }
                    self.tool_text(
                        &c.title,
                        66.,
                        y - 6.5,
                        150.,
                        (12, c.fmt != crate::clips::TEXT),
                        white,
                    )?;
                    let age = match c.copied.elapsed().as_secs() / 60 {
                        0 => "刚刚".to_owned(),
                        n @ 1..=59 => format!("{n} 分钟前"),
                        n @ 60..=1439 => format!("{} 小时前", n / 60),
                        n => format!("{} 天前", n / 1440),
                    };
                    self.tool_text(
                        &format!("{age}   ·   {}", c.detail),
                        66.,
                        y + 8.,
                        147.,
                        (10, false),
                        dim,
                    )?;
                    if c.fmt != crate::clips::TEXT {
                        self.symbol(10, 235., y, if glow(i) > 0.2 { sky } else { dim });
                    }
                    self.symbol(7, 263., y, dim);
                }
            }
            Mode::Shelf => {
                self.tool_text(
                    if flash {
                        t.flash
                    } else {
                        "拖出使用 · 双击打开"
                    },
                    25.,
                    18.,
                    106.,
                    font,
                    dim,
                )?;
                if !t.files.is_empty() {
                    self.tool_text("清空", 249., 18., 28., font, dim)?;
                }
                self.symbol(8, 224., 18., white);
                if t.files.is_empty() {
                    self.symbol(10, CX, 66., sky);
                    self.tool_text("拖入文件或点此添加", 101., 94., 150., font, dim)?;
                }
                for (i, file) in t.files.iter().skip(t.scroll[1]).take(4).enumerate() {
                    let x = 54.75 + i as f32 * 63.5;
                    let y = 82. - 2. * glow(i) + lift;
                    if glow(i) > 0.01 {
                        self.pill(x - 30., 44., 60., 85., 11., shade(i, 4));
                        self.dot(x + 20., 54., 7., 0x38383b);
                        self.symbol(7, x + 20., 54., white);
                    }
                    if t.prefs.thumbnails && !file.thumb.is_empty() {
                        self.preview_image(&file.thumb, x - 16., y - 16., 32.)?;
                    } else if file.folder {
                        for (ax, ay, bx, by) in [
                            (-15., 11., -15., -11.),
                            (-15., -11., -4., -11.),
                            (-4., -11., 0., -7.),
                            (0., -7., 15., -7.),
                            (15., -7., 15., 11.),
                            (15., 11., -15., 11.),
                            (-15., -4., 15., -4.),
                        ] {
                            self.line((x + ax, y + ay), (x + bx, y + by), 2., sky);
                        }
                    } else {
                        self.pill(x - 12., y - 16., 24., 32., 4., 0xdcdce2);
                        let ext = file
                            .path
                            .extension()
                            .and_then(|v| v.to_str())
                            .unwrap_or("file")
                            .chars()
                            .take(4)
                            .collect::<String>()
                            .to_ascii_uppercase();
                        self.pill(x - 11., y + 1., 22., 11., 2., 0x0a84ff);
                        self.tool_text(
                            &ext,
                            x - 2.35 * ext.len() as f32,
                            y + 6.5,
                            22.,
                            (8, true),
                            WHITE,
                        )?;
                    }
                    let width = file
                        .title
                        .chars()
                        .map(|c| if c.is_ascii() { 5.5 } else { 11. })
                        .sum::<f32>()
                        .min(56.);
                    self.tool_text(&file.title, x - width / 2., y + 31., 57., font, white)?;
                }
                if t.files.len() > 4 {
                    self.pill(107., 136., 86., 2., 1., 0x28282a);
                    self.pill(
                        107. + 86. * t.scroll[1] as f32 / t.files.len() as f32,
                        136.,
                        344. / t.files.len() as f32,
                        2.,
                        1.,
                        dim,
                    );
                }
            }
            _ => {}
        }
        Ok(())
    }
}
