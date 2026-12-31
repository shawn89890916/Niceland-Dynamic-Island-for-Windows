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
        if let Some(p) = &d.tools.approval.current {
            if i != 1 {
                self.dot(170., 40., 3., 0xffa35b);
            } else {
                let y = crate::motion::spring(
                    6.,
                    0.,
                    0.,
                    30.,
                    0.82,
                    (d.time - d.tools.approval.since).max(0.),
                )
                .0;
                self.pill(22., 65. + y, 256., 75., 12., 0x19191d);
                self.tool_text(&p.tool, 33., 81. + y, 160., (13, true), 0xffb78b)?;
                self.label(
                    &format!("{}:{:02}", p.seconds() / 60, p.seconds() % 60),
                    266.,
                    LabelY::MidRight(81. + y),
                    54.,
                    small,
                    dim,
                )?;
                self.tool_text(&p.cwd, 33., 101. + y, 231., (10, false), dim)?;
                self.tool_text(&p.preview, 33., 122. + y, 231., small, fg)?;
                for (x, w, title, c) in [
                    (22., 80., "拒绝", 0xff7976),
                    (108., 84., "允许一次", 0x78e8ae),
                    (198., 80., "保存规则", 0xffc18f),
                ] {
                    let disabled = d.tools.approval.confirming || x > 195. && !p.always;
                    let hover = if disabled {
                        0.
                    } else {
                        d.tools.glow[if x < 100. {
                            1
                        } else if x < 195. {
                            2
                        } else {
                            3
                        }]
                        .0
                        .clamp(0., 1.)
                    };
                    self.pill(
                        x,
                        148. + y - hover,
                        w,
                        26.,
                        13.,
                        if disabled {
                            0x131316
                        } else {
                            tone(0x161619, c, 0.12 + 0.17 * hover)
                        },
                    );
                    self.tool_text(
                        title,
                        x + if x < 100. { 29. } else { 19. },
                        161. + y - hover,
                        54.,
                        bold,
                        if disabled { 0x696970 } else { c },
                    )?;
                }
                self.tool_text(
                    if d.tools.approval.confirming {
                        "等待核对完整请求"
                    } else {
                        "交回 Claude Code 处理"
                    },
                    95.,
                    192. + y,
                    137.,
                    small,
                    dim,
                )?;
                return Ok(());
            }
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
