impl Renderer {
    fn app_logo(&mut self, card: &crate::notices::Card, x: f32, y: f32) -> bool {
        let Some(bytes) = card.logo.as_ref().filter(|b| b.len() == 64 * 64 * 4) else {
            return false;
        };
        unsafe {
            let icon =
                if let Some((_, bitmap)) = self.app_icons.iter().find(|(key, _)| key == bytes) {
                    bitmap.clone()
                } else {
                    let Ok(bitmap) = self.dc.CreateBitmap(
                        D2D_SIZE_U {
                            width: 64,
                            height: 64,
                        },
                        Some(bytes.as_ptr().cast()),
                        256,
                        &D2D1_BITMAP_PROPERTIES1 {
                            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                            dpiX: 96.,
                            dpiY: 96.,
                            ..self.props.clone()
                        },
                    ) else {
                        return false;
                    };
                    if self.app_icons.len() >= 50 {
                        self.app_icons.remove(0);
                    }
                    self.app_icons.push((bytes.clone(), bitmap.clone()));
                    bitmap
                };
            self.dc.DrawBitmap(
                &icon,
                Some(&rect(x - 8., y - 8., 16., 16.)),
                1.,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
        }
        true
    }
    fn mono_mark(&self, id: usize, x: f32, y: f32, c: u32) {
        match id {
            20 => {
                for (dx, dy, r) in [(-1., 1., 5.5), (4.5, -4., 2.)] {
                    let mut prev = None;
                    for n in 0..=32 {
                        let (s, b) = (std::f32::consts::TAU * n as f32 / 32.).sin_cos();
                        let p = (x + dx + s.powi(3) * r, y + dy + b.powi(3) * r);
                        if let Some(q) = prev {
                            self.line(q, p, 1.25, c);
                        }
                        prev = Some(p);
                    }
                }
            }
            21..=23 => unsafe {
                self.dc.DrawBitmap(
                    &self.marks[id - 21],
                    Some(&rect(x - 7., y - 7., 14., 14.)),
                    1.,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            },
            24 => {
                let pts = [
                    (-5., 2.),
                    (-4., -1.),
                    (-3.6, -3.5),
                    (-2., -5.),
                    (0., -5.5),
                    (2., -5.),
                    (3.6, -3.5),
                    (4., -1.),
                    (5., 2.),
                    (5., 3.),
                    (-5., 3.),
                    (-5., 2.),
                ];
                for pair in pts.windows(2) {
                    self.line(
                        (x + pair[0].0, y + pair[0].1),
                        (x + pair[1].0, y + pair[1].1),
                        1.3,
                        c,
                    );
                }
                self.line((x - 1., y + 5.3), (x + 1., y + 5.3), 1.5, c);
                self.dot(x, y - 6., 0.9, c);
            }
            25 => {
                let mut p = (x, y - 6.);
                for i in 1..=32 {
                    let (s, b) = (i as f32 * std::f32::consts::TAU / 32.).sin_cos();
                    let q = (x + s * (4.3 - 1.4 * b), y - b * 5.7);
                    self.line(p, q, 1.35, c);
                    p = q;
                }
                self.line((x - 2., y + 1.), (x - 1., y + 3.), 1., c);
            }
            26 => {
                for (j, n) in [2., 4., 6., 3.].iter().enumerate() {
                    let u = x - 5. + 3.3 * j as f32;
                    self.line((u, y - n), (u, y + n), 1.6, c);
                }
            }
            27 => {
                self.arc(x, y, 3., 1., 1.2, c);
                for i in 0..8 {
                    let (s, b) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    self.line(
                        (x + 4.8 * s, y + 4.8 * b),
                        (x + 6.5 * s, y + 6.5 * b),
                        1.3,
                        c,
                    );
                }
            }
            _ => self.symbol(id, x, y, c),
        }
    }
    fn agent_panel(&mut self, m: Mode, d: &Data) -> Result<()> {
        use crate::agents::NAMES;
        let a = &d.tools.agent;
        let compact = m == Mode::AgentLive;
        let i = if compact {
            a.hot().unwrap_or(a.shown)
        } else {
            a.shown
        };
        let s = &a.data[i];
        let fg = 0xf6f6f8;
        let dim = 0xa2a2ab;
        let tint = [0x93bdff, 0xffaa84, 0x98baff][i];
        let status = if !s.available {
            if i == 2 { "未运行" } else { "暂无记录" }
        } else if i == 2 {
            "运行中"
        } else if s.busy > 0 || a.now - s.recent < 120 {
            s.last
        } else {
            "空闲"
        };
        let small = (11, false);
        let bold = (11, true);
        let elapsed = a.now.saturating_sub(s.since);
        let clock = if s.since <= 0 || elapsed < 0 {
            "–:–".into()
        } else if elapsed >= 3600 {
            format!("{}h{:02}m", elapsed / 3600, elapsed % 3600 / 60)
        } else {
            format!("{:02}:{:02}", elapsed / 60, elapsed % 60)
        };
        if compact {
            self.mono_mark(21 + i, 76., 13.5, fg);
            self.tool_text(status, 89., 13.5, 42., bold, fg)?;
            self.label(&clock, 226., LabelY::MidRight(13.5), 54., (12, true), fg)?;
            if s.busy > 0 {
                let k = (d.time * 3.5).sin() * 0.5 + 0.5;
                self.dot(174., 13.5, 1.6 + k * 0.7, tone(0x77777a, fg, k));
            }
            return Ok(());
        }
        self.mono_mark(20, 31., 17., fg);
        self.tool_text("AI 助手", 45., 17., 78., (12, true), fg)?;
        self.symbol(12, 260., 17., dim);
        for (j, (x, w)) in [(21., 78.), (103., 78.), (185., 94.)]
            .into_iter()
            .enumerate()
        {
            self.pill(
                x,
                34.,
                w,
                23.,
                11.5,
                tone(
                    0x171719,
                    [0x93bdff, 0xffaa84, 0x98baff][j],
                    0.17 * if j == i {
                        1. - a.change.powi(2)
                    } else if j == a.previous {
                        a.change.powi(2)
                    } else {
                        0.
                    },
                ),
            );
            let c = if i == j { tint } else { dim };
            let x = x + [6., 4., 4.][j];
            self.mono_mark(21 + j, x + 13., 45.5, c);
            self.tool_text(NAMES[j], x + 24., 45.5, w - 26., (11, i == j), c)?;
        }
        let lift = if a.change > 0. {
            spring(6., 0., 0., 30., 0.8, (1. - a.change) / 4.6).0
        } else {
            0.
        };
        let y = 66. + lift;
        self.pill(21., y, 139., 108., 15., 0x19191b);
        self.pill(166., y, 113., 108., 15., 0x19191b);
        self.mono_mark(21 + i, 36., y + 17., tint);
        self.tool_text(NAMES[i], 49., y + 17., 105., (13, true), fg)?;
        let num = |n: u64| {
            if n >= 1_000_000 {
                format!("{:.1}M", n as f64 / 1e6)
            } else if n >= 1000 {
                format!("{:.1}k", n as f64 / 1000.)
            } else {
                n.to_string()
            }
        };
        if i == 2 {
            self.tool_text("本机进程", 33., y + 43., 104., small, dim)?;
            self.tool_text(
                &format!("{} 个", s.sessions),
                33.,
                y + 68.,
                115.,
                (19, true),
                fg,
            )?;
            self.tool_text("内存占用", 178., y + 17., 92., small, dim)?;
            self.tool_text(
                if s.memory == 0 {
                    "—".into()
                } else {
                    format!("{} MB", s.memory / 1048576)
                }
                .as_str(),
                178.,
                y + 45.,
                95.,
                (16, true),
                fg,
            )?;
            self.tool_text("未连接配额服务", 178., y + 75., 98., small, dim)?;
        } else {
            if s.limits.iter().any(Option::is_some) {
                for j in 0..2 {
                    let cy = y + 35. + 36. * j as f32;
                    self.tool_text(&s.window(j), 33., cy, 66., small, dim)?;
                    self.pill(33., cy + 8., 115., 4., 2., 0x39393e);
                    if let Some(p) = s.limits[j] {
                        let expired = s.reset[j].is_some_and(|t| t <= a.now);
                        let color = if expired {
                            dim
                        } else if p >= 90 {
                            0xff5f57
                        } else if p >= 75 {
                            0xffbd2e
                        } else {
                            tint
                        };
                        let label = if expired {
                            "—".into()
                        } else {
                            format!("{p}%")
                        };
                        self.label(&label, 148., LabelY::MidRight(cy), 60., bold, color)?;
                        if !expired {
                            let k = if a.change > 0. {
                                spring(0., 0., 1., 25., 0.88, (1. - a.change) / 4.6)
                                    .0
                                    .clamp(0., 1.)
                            } else {
                                1.
                            };
                            self.pill(33., cy + 8., 115. * k * p as f32 / 100., 4., 2., color);
                        }
                    }
                    self.tool_text(&s.reset_label(j, a.now), 33., cy + 21., 117., small, dim)?;
                }
            } else {
                self.tool_text(
                    if s.model.is_empty() {
                        "尚无模型信息"
                    } else {
                        &s.model
                    },
                    33.,
                    y + 45.,
                    114.,
                    bold,
                    fg,
                )?;
                self.tool_text("暂无配额数据", 33., y + 70., 115., small, dim)?;
            }
            self.tool_text("今日用量", 177., y + 16., 94., small, dim)?;
            self.tool_text(&num(s.total), 177., y + 41., 95., (22, true), fg)?;
            for (j, v) in [s.input, s.cached, s.output].into_iter().enumerate() {
                let cy = y + 59. + 17. * j as f32;
                self.tool_text(["输入", "缓存", "输出"][j], 178., cy, 44., small, dim)?;
                self.label(&num(v), 267., LabelY::MidRight(cy), 58., small, fg)?;
            }
        }
        self.dot(
            29.,
            193. + lift,
            3.,
            if s.busy > 0 || i == 2 && s.available {
                tint
            } else {
                dim
            },
        );
        self.tool_text(status, 40., 193. + lift, 68., bold, fg)?;
        if i < 2 {
            let label = if s.busy > 0 {
                format!("{} 个任务   ·   {}", s.busy, clock)
            } else {
                format!("近期会话   {}", s.sessions)
            };
            self.label(
                &label,
                270.,
                LabelY::MidRight(193. + lift),
                158.,
                small,
                dim,
            )?;
        }
        Ok(())
    }
}
