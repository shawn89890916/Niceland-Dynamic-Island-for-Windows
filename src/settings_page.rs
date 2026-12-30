fn tone(a: u32, b: u32, k: f32) -> u32 {
    let ch = |i: u32| {
        mix(
            ((a >> i) & 255) as f32,
            ((b >> i) & 255) as f32,
            k.clamp(0., 1.),
        )
        .round() as u32
    };
    ch(0) | (ch(8) << 8) | (ch(16) << 16)
}
impl Renderer {
    fn pref_card(&self, x: f32, y: f32, w: f32, h: f32, c: u32) {
        self.pill(x, y, w, h, 12., 0x2b2b30);
        self.pill(x + 1., y + 1., w - 2., h - 2., 11., c);
    }
    fn pref_toggle(&self, x: f32, y: f32, k: f32, press: bool) {
        self.pill(x, y - 12., 42., 24., 12., tone(0x424248, 0x30c655, k));
        let xx = x + 12. + 18. * k;
        let r = if press { 8.6 } else { 9.5 };
        self.dot(xx, y + 1., r + 0.5, tone(0x29292d, 0x269a45, k));
        self.dot(xx, y, r, 0xffffff);
    }
    pub fn settings_page(&mut self, v: &crate::settings::View) -> Result<()> {
        use crate::{
            Dock, distribution as dist,
            settings::{NAV, ROWS, card},
            tabs::{ITEMS, hidden},
        };
        let fg = 0xf5f5f7;
        let dim = 0xa2a2ac;
        let faint = 0x82828d;
        let panel = 0x1b1b20;
        let blue = 0x0877de;
        let small = (12, false);
        let normal = (13, false);
        let bold = (13, true);
        let hot = |i: usize| if v.down == i { 1.6 } else { v.glow[i] };
        let shade = |i: usize| tone(panel, 0x303035, hot(i) * 0.6);
        let key = (
            v.detail.map_or(v.page, |id| id + 10),
            v.filter || v.picker.is_some(),
        );
        unsafe {
            if self.page_key != Some(key) {
                if self.page_key.is_some() && v.progress < 1. {
                    if self.prior.is_none() {
                        self.prior = Some(self.dc.CreateBitmap(self.dims, None, 0, &self.props)?);
                    }
                    self.prior
                        .as_ref()
                        .unwrap()
                        .CopyFromBitmap(None, &self.ink, None)?;
                }
                self.page_key = Some(key);
            }
            self.dc.SetTarget(&self.ink);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&color(0x0d0d10, 1.)));
            self.pill(212., 40., 678., 610., 13., 0x27272d);
            self.pill(213., 41., 676., 608., 12., 0x121216);
            self.pill(16., 12., 16., 16., 5., 0x303357);
            self.pill(18., 17., 12., 6., 3., 0x06060a);
            self.dot(21., 20., 1., 0x8698ff);
            self.tool_text("Island Motion", 40., 20., 114., (12, true), dim)?;
            self.tool_text("·   设置", 135., 20., 82., small, faint)?;
            self.pill(768., 0., 46., 40., 0., tone(0x0d0d10, 0x29292e, hot(61)));
            self.pill(814., 0., 46., 40., 0., tone(0x0d0d10, 0xc42b1c, hot(60)));
            self.line((786., 20.), (796., 20.), 1., dim);
            for s in [-1., 1.] {
                self.line((832., 20. + s * 5.), (842., 20. - s * 5.), 1., fg);
            }
            self.tool_text("应用", 22., 59., 120., (11, true), faint)?;
            self.tool_text("灵动岛", 22., 169., 120., (11, true), faint)?;
            for (i, (_, y, _)) in NAV.iter().enumerate() {
                if v.glow[i] > 0.01 {
                    self.pill(
                        10.,
                        y - 18.,
                        192.,
                        36.,
                        9.,
                        tone(0x0d0d10, 0x1e1e23, hot(i)),
                    );
                }
            }
            let sy = v.selected.0;
            self.pill(10., sy - 18., 192., 36., 9., 0x343438);
            self.pill(11., sy - 17., 190., 34., 8., 0x262629);
            self.pill(10., sy - 8., 3., 16., 1.5, 0xaaaaff);
            for (i, (label, y, icon)) in NAV.iter().enumerate() {
                let c = if v.page == i { fg } else { dim };
                if i == 4 {
                    self.arc(30., *y, 6., 1., 1.2, c);
                    self.dot(30., y - 2.4, 0.8, c);
                    self.line((30., *y), (30., y + 3.), 1.3, c);
                } else {
                    self.symbol(*icon, 30., *y, c);
                }
                self.tool_text(label, 49., *y, 146., (13, v.page == i), c)?;
            }
            let unread = v.snap.history.unread();
            if unread > 0 {
                self.pill(159., NAV[7].1 - 10., 30., 20., 10., 0x40404c);
                self.label(
                    &unread.to_string(),
                    if unread < 10 { 171. } else { 167. },
                    LabelY::MidLeft(NAV[7].1),
                    28.,
                    (11, true),
                    fg,
                )?;
            }
            let t = v.progress;
            let k = 1. - (1. - t).powi(3);
            self.dc.PushLayer(
                &D2D1_LAYER_PARAMETERS1 {
                    contentBounds: rect(214., 42., 646., 578.),
                    maskTransform: matrix(1., 0., 0.),
                    opacity: k,
                    ..Default::default()
                },
                None,
            );
            self.dc.SetTransform(&matrix(1., 0., (1. - k) * 12.));
            self.tool_text(
                if let Some(id) = v.detail {
                    crate::options::name(id).0
                } else if v.picker.is_some() {
                    "选择顶栏组件"
                } else {
                    NAV[v.page].0
                },
                248.,
                86.,
                560.,
                (23, true),
                fg,
            )?;
            match v.page {
                7 => {
                    for (id, x, w, label, on) in [
                        (82, 636., 102., "全部已读", unread > 0),
                        (83, 748., 76., "清空", !v.snap.history.items.is_empty()),
                    ] {
                        self.pill(x, 70., w, 32., 10., shade(id));
                        self.label(
                            label,
                            x + 25.,
                            LabelY::MidLeft(86.),
                            w,
                            normal,
                            if on { fg } else { faint },
                        )?;
                    }
                    if v.snap.history.items.is_empty() {
                        self.label(
                            "暂无通知",
                            504.,
                            LabelY::MidLeft(331.),
                            400.,
                            (16, true),
                            fg,
                        )?;
                        self.label(
                            "仅保留本次运行期间的最近 50 条通知",
                            428.,
                            LabelY::MidLeft(360.),
                            420.,
                            normal,
                            dim,
                        )?;
                    }
                    self.dc.PushAxisAlignedClip(
                        &rect(245., 120., 592., 480.),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                    for (n, e) in v.snap.history.items.iter().enumerate() {
                        let y = 120. + 80. * n as f32 - v.offset.0;
                        if !(46. ..600.).contains(&y) {
                            continue;
                        }
                        self.pref_card(248., y, 576., 74., shade(128 + n));
                        if !e.read {
                            self.dot(264., y + 17., 3.5, 0x68adff);
                        }
                        let left = if self.app_logo(&e.card, 285., y + 16.) {
                            299.
                        } else {
                            277.
                        };
                        self.tool_text(
                            &e.card.source,
                            left,
                            y + 16.,
                            396.,
                            small,
                            if e.read { faint } else { dim },
                        )?;
                        self.label(&e.time, 808., LabelY::MidRight(y + 16.), 125., small, faint)?;
                        self.tool_text(
                            &e.card.title,
                            277.,
                            y + 36.,
                            450.,
                            bold,
                            if e.read { dim } else { fg },
                        )?;
                        self.tool_text(&e.card.body, 277., y + 56., 450., small, dim)?;
                        let muted = v.snap.history.muted.contains_key(e.card.key());
                        self.pill(
                            740.,
                            y + 32.,
                            68.,
                            28.,
                            14.,
                            tone(0x29292e, 0x50505a, hot(178 + n).min(1.)),
                        );
                        self.text(
                            if muted { "取消静音" } else { "静音" },
                            if muted { 750. } else { 762. },
                            y + 46.,
                            66.,
                            small,
                            if muted { 0x86bdff } else { dim },
                        )?;
                    }
                    let max = v.max_scroll();
                    if max > 0. {
                        let h = 480. * 480. / (max + 480.);
                        self.pill(
                            830.,
                            120. + v.offset.0 / max * (480. - h),
                            4.,
                            h,
                            2.,
                            0x515158,
                        );
                    }
                    self.dc.PopAxisAlignedClip();
                }
                6 => {
                    if let Some(id) = v.detail {
                        self.tool_text("‹  全部组件", 248., 130., 113., bold, 0x69b0ff)?;
                        self.mono_mark(crate::options::name(id).1, 800., 86., fg);
                        let rows = crate::options::rows(id, &v.snap);
                        let height = 62. * rows.len() as f32;
                        self.pref_card(248., 170., 576., height, panel);
                        for (j, (title, _, flag, value)) in rows.iter().enumerate() {
                            let y = 201. + 62. * j as f32;
                            self.pill(252., y - 27., 568., 54., 9., shade(110 + j));
                            self.tool_text(title, 269., y, 397., (14, true), fg)?;
                            if flag.is_some() {
                                self.pref_toggle(
                                    760.,
                                    y,
                                    v.detail_switches[j].0,
                                    v.down == 110 + j,
                                );
                            } else {
                                self.label(
                                    &format!("{value}   ›"),
                                    802.,
                                    LabelY::MidRight(y),
                                    166.,
                                    normal,
                                    dim,
                                )?;
                            }
                            if j + 1 < rows.len() {
                                self.line((270., y + 31.), (802., y + 31.), 1., 0x2c2c32);
                            }
                        }
                        let hint = match id {
                            16 => {
                                "仅读取本机会话统计和运行状态。播放音乐或计时时，优先显示原活动。"
                            }
                            5 => "关闭后清空岛内历史，系统剪贴板保持不变。",
                            2 => "新的专注时长从下一轮生效，当前运行中的计时不会中断。",
                            12..=15 => "从顶栏或更多组件打开后，会在岛内显示结果。",
                            17 => "通知读取权限可在 Windows 设置中管理。",
                            _ => "",
                        };
                        if !hint.is_empty() {
                            self.tool_text(hint, 248., height + 196., 576., small, dim)?;
                        }
                    } else {
                        let count = v.modules().count();
                        for col in 0..2 {
                            let x = 248. + 294. * col as f32;
                            self.pref_card(
                                x,
                                119.,
                                282.,
                                42. * ((count + 1 - col) / 2) as f32,
                                panel,
                            );
                        }
                        for (n, id) in v.modules().enumerate() {
                            let x = 248. + 294. * (n % 2) as f32;
                            let y = 140. + 42. * (n / 2) as f32;
                            let (name, icon) = crate::options::name(id);
                            self.pill(x + 3., y - 18., 276., 36., 8., shade(88 + id));
                            self.mono_mark(icon, x + 23., y, fg);
                            self.tool_text(name, x + 43., y, 140., bold, fg)?;
                            if id >= 17 || v.snap.order.contains(&id) || (12..16).contains(&id) {
                                let (tag, c) = if id >= 17 {
                                    ("自动", 0x323237)
                                } else if v.snap.order.contains(&id) {
                                    ("顶栏", blue)
                                } else {
                                    ("插件", 0x323237)
                                };
                                self.pill(x + 192., y - 11., 48., 22., 11., c);
                                self.tool_text(tag, x + 204., y, 36., small, fg)?;
                            }
                            self.tool_text("›", x + 258., y, 18., (15, false), dim)?;
                        }
                    }
                }
                0 | 1 => {
                    self.pref_card(248., 130., 576., 288., panel);
                    for j in 0..4 {
                        let i = v.page * 4 + j;
                        let y = 166. + 72. * j as f32;
                        self.pill(252., y - 33., 568., 66., 9., shade(i + 10));
                        self.tool_text(ROWS[i].0, 270., y - 10., 420., (14, true), fg)?;
                        self.tool_text(ROWS[i].1, 270., y + 12., 448., small, dim)?;
                        self.pref_toggle(760., y, v.switches[i].0, v.down == i + 10);
                        if j < 3 {
                            self.line((270., y + 36.), (802., y + 36.), 1., 0x2a2a30);
                        }
                    }
                    if v.page == 0 {
                        self.pref_card(248., 446., 576., 58., shade(20));
                        self.symbol(12, 278., 475., dim);
                        self.tool_text("显示与声音", 298., 475., 256., normal, fg)?;
                        self.label(
                            "显示器、位置和提示音    ›",
                            801.,
                            LabelY::MidRight(475.),
                            198.,
                            normal,
                            dim,
                        )?;
                    } else {
                        self.pref_card(248., 440., 576., 116., panel);
                        for j in 0..2 {
                            let y = 469. + 58. * j as f32;
                            self.pill(252., y - 26., 568., 52., 9., shade(18 + j));
                            self.tool_text(
                                ["组件切换方式", "喝水提醒"][j],
                                270.,
                                y,
                                248.,
                                normal,
                                fg,
                            )?;
                            let value = if j == 0 {
                                if v.snap.delay == 0 {
                                    "点击".into()
                                } else {
                                    format!("悬停 {} 毫秒", v.snap.delay)
                                }
                            } else if v.snap.water == 0 {
                                "关闭".into()
                            } else {
                                format!("每 {} 分钟", v.snap.water)
                            };
                            self.label(
                                &format!("{value}    ›"),
                                800.,
                                LabelY::MidRight(y),
                                208.,
                                normal,
                                dim,
                            )?;
                        }
                        self.line((270., 498.), (802., 498.), 1., 0x2a2a30);
                    }
                }
                5 => {
                    self.pref_card(248., 130., 576., 147., panel);
                    self.pill(252., 134., 568., 66., 9., shade(53));
                    self.tool_text("显示器", 270., 166., 196., bold, fg)?;
                    let label = if v.snap.count > 1 {
                        format!("显示器 {} / {}    ›", v.snap.screen, v.snap.count)
                    } else {
                        "当前显示器   ·   1 / 1".into()
                    };
                    self.label(&label, 802., LabelY::MidRight(166.), 330., normal, dim)?;
                    self.line((270., 203.), (802., 203.), 1., 0x2a2a30);
                    self.tool_text("灵动岛位置", 270., 239., 200., bold, fg)?;
                    self.pill(498., 222., 306., 34., 10., 0x27272c);
                    for (i, name) in ["自动居中", "贴近顶部", "工作区内"].iter().enumerate()
                    {
                        let x = 498. + 102. * i as f32;
                        let on = v.snap.dock == [Dock::Auto, Dock::Edge, Dock::Below][i];
                        self.pill(
                            x + 3.,
                            225.,
                            96.,
                            28.,
                            8.,
                            if on {
                                0x45454e
                            } else {
                                tone(0x27272c, 0x36363b, hot(54 + i))
                            },
                        );
                        self.tool_text(
                            name,
                            x + 25.,
                            239.,
                            72.,
                            (13, on),
                            if on { fg } else { dim },
                        )?;
                    }
                    self.pref_card(248., 300., 576., 216., panel);
                    for (j, (title, desc)) in [
                        ("紧凑样式", "收起时使用紧凑布局并显示隐私指示"),
                        ("到时提示音", "倒计时结束时播放提示音"),
                        ("CPU 副岛", "收起时显示 CPU 负载，计时活动优先"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let y = 336. + 72. * j as f32;
                        self.pill(252., y - 33., 568., 66., 9., shade(57 + j));
                        self.tool_text(title, 270., y - 10., 420., (14, true), fg)?;
                        self.tool_text(desc, 270., y + 12., 448., small, dim)?;
                        self.pref_toggle(760., y, v.knobs[j].0, v.down == 57 + j);
                        if j < 2 {
                            self.line((270., y + 36.), (802., y + 36.), 1., 0x2a2a30);
                        }
                    }
                }
                2 if v.picker.is_some() => {
                    let slot = v.picker.unwrap_or_default();
                    self.tool_text("‹  返回", 248., 130., 86., bold, 0x62adff)?;
                    self.tool_text(
                        &format!("第 {} 格   ·   选择已在顶栏的组件会交换位置", slot + 1),
                        341.,
                        130.,
                        476.,
                        normal,
                        dim,
                    )?;
                    for (n, id) in v.choices().enumerate() {
                        let x = 248. + 294. * (n % 2) as f32;
                        let y = 158. + 50. * (n / 2) as f32;
                        let active = v.snap.order[slot] == id;
                        self.pref_card(
                            x,
                            y,
                            282.,
                            44.,
                            if active { 0x18365b } else { shade(64 + id) },
                        );
                        self.symbol(ITEMS[id].1, x + 24., y + 22., fg);
                        self.tool_text(ITEMS[id].0, x + 46., y + 22., 155., bold, fg)?;
                        if let Some(j) = v.snap.order.iter().position(|&i| i == id) {
                            let s = if active {
                                "当前".to_string()
                            } else {
                                format!("第 {} 格", j + 1)
                            };
                            self.label(
                                &s,
                                x + 264.,
                                LabelY::MidRight(y + 22.),
                                72.,
                                small,
                                if active { 0x79baff } else { dim },
                            )?;
                        } else if id >= 12 {
                            self.label(
                                "插件",
                                x + 264.,
                                LabelY::MidRight(y + 22.),
                                72.,
                                small,
                                dim,
                            )?;
                        }
                    }
                }
                2 => {
                    self.pill(710., 69., 114., 33., 16., tone(0x28282f, 0x393940, hot(52)));
                    self.tool_text("恢复默认", 740., 85., 76., bold, fg)?;

                    self.tool_text(
                        "点击更换顶栏组件，拖动交换顺序。最后一格固定为更多组件。",
                        248.,
                        126.,
                        576.,
                        normal,
                        dim,
                    )?;
                    self.pref_card(248., 154., 576., 400., panel);
                    let mut slots: [usize; 8] = std::array::from_fn(|i| i);
                    if v.moving && (30..37).contains(&v.down) {
                        slots[v.down - 30..].rotate_left(1);
                    }
                    for j in slots {
                        let i = v.snap.order[j];
                        let y = 179. + 50. * v.rows[i].0;
                        let lifted = v.moving && v.down == 30 + j;
                        if lifted {
                            self.pill(251., y - 20., 570., 46., 10., 0x111115);
                        }
                        self.pill(
                            252.,
                            y - 22.,
                            568.,
                            44.,
                            8.,
                            if lifted { 0x393940 } else { shade(30 + j) },
                        );
                        if j < 7 {
                            for dx in [0., 4.] {
                                for dy in [-4., 0., 4.] {
                                    self.dot(278. + dx, y + dy, 0.85, faint);
                                }
                            }
                        }
                        self.symbol(ITEMS[i].1, 309., y, fg);
                        self.tool_text(ITEMS[i].0, 328., y, 280., bold, fg)?;
                        let hidden = !v.snap.flags[4] || hidden(v.snap.order, v.snap.no_timer, i);
                        self.pill(
                            704.,
                            y - 12.,
                            63.,
                            24.,
                            12.,
                            if j == 7 || hidden { 0x333339 } else { blue },
                        );
                        self.tool_text(
                            if j == 7 {
                                "固定"
                            } else if hidden {
                                "隐藏"
                            } else {
                                "更换"
                            },
                            724.,
                            y,
                            55.,
                            (12, true),
                            fg,
                        )?;
                        if j < 7 {
                            self.tool_text("›", 790., y, 14., (15, false), dim)?;
                        }
                    }
                }
                3 => {
                    self.pill(248., 122., 180., 34., 10., 0x202025);
                    self.pill(251. + 89. * v.segment.0, 125., 85., 28., 8., 0x3a3a41);
                    self.tool_text(
                        "发现",
                        282.,
                        139.,
                        54.,
                        bold,
                        if v.filter { dim } else { fg },
                    )?;
                    self.tool_text(
                        "已安装",
                        363.,
                        139.,
                        57.,
                        bold,
                        if v.filter { fg } else { dim },
                    )?;
                    self.label(
                        "本地签名目录",
                        823.,
                        LabelY::MidRight(139.),
                        198.,
                        small,
                        faint,
                    )?;
                    if v.cards().next().is_none() {
                        self.tool_text("还没有安装插件", 474., 311., 260., (15, true), dim)?;
                    }
                    for (n, i) in v.cards() {
                        let (x, y) = card(n);
                        let installed = v.installed[i];
                        let accent = [0x64b9ff, 0xffab53, 0x63dda5, 0xb59aff][i];
                        self.pref_card(x, y, 282., 156., panel);
                        self.pill(x + 18., y + 18., 38., 38., 10., tone(panel, accent, 0.19));
                        let (u, b) = (x + 37., y + 37.);
                        match i {
                            0 => {
                                self.arc(u, b, 10., 1., 1.5, accent);
                                self.line((u, b - 6.), (u, b), 1.6, accent);
                                self.line((u, b), (u + 4., b + 2.), 1.6, accent);
                            }
                            1 => {
                                self.arc(u, b, 9., 1., 3., 0x544535);
                                self.arc(u, b, 9., 0.74, 3., accent);
                            }
                            2 => {
                                self.line((u, b - 10.), (u, b), 2., accent);
                                for j in 0..32 {
                                    let at = |a: f32| {
                                        let (s, c) = (0.64 + a * 5. / 32.).sin_cos();
                                        (u + s * 9., b - c * 9.)
                                    };
                                    self.line(at(j as f32), at(j as f32 + 1.), 1.8, accent);
                                }
                            }
                            _ => {
                                self.pill(u - 10., b - 8., 20., 18., 4., accent);
                                self.pill(u - 8.5, b - 3., 17., 11.5, 2.6, 0x353144);
                                for dx in [-5., 5.] {
                                    self.line((u + dx, b - 10.), (u + dx, b - 6.), 2., accent);
                                }
                                self.dot(u, b + 2.5, 2., accent);
                            }
                        }
                        self.tool_text(dist::NAMES[i], x + 68., y + 27., 169., (14, true), fg)?;
                        self.tool_text("Island Motion", x + 68., y + 47., 159., small, dim)?;
                        self.label(
                            "1.0.0",
                            x + 262.,
                            LabelY::MidRight(y + 27.),
                            63.,
                            (11, false),
                            faint,
                        )?;
                        self.tool_text(
                            [
                                "同时查看东京、新加坡与本地时间",
                                "查看今年的进度与剩余天数",
                                "查看本次系统启动后的运行时间",
                                "查看当前周次与周一至周日的日期",
                            ][i],
                            x + 18.,
                            y + 80.,
                            252.,
                            normal,
                            dim,
                        )?;
                        if installed {
                            self.pill(
                                x + 16.,
                                y + 108.,
                                68.,
                                30.,
                                15.,
                                tone(0x303036, 0x45454a, hot(46 + i)),
                            );
                            self.tool_text("打开", x + 37., y + 123., 47., bold, fg)?;
                        } else {
                            self.tool_text(
                                if i == 2 {
                                    "读取运行时长"
                                } else {
                                    "读取系统时间"
                                },
                                x + 18.,
                                y + 123.,
                                130.,
                                small,
                                faint,
                            )?;
                        }
                        self.pill(
                            x + 192.,
                            y + 108.,
                            72.,
                            30.,
                            15.,
                            if installed {
                                tone(0x303036, 0x733c41, hot(42 + i))
                            } else {
                                tone(blue, 0x3898ff, hot(42 + i))
                            },
                        );
                        self.tool_text(
                            if installed { "卸载" } else { "安装" },
                            x + 215.,
                            y + 123.,
                            48.,
                            bold,
                            fg,
                        )?;
                    }
                    self.tool_text(
                        if v.running {
                            "正在启动…"
                        } else {
                            &v.message
                        },
                        248.,
                        539.,
                        565.,
                        normal,
                        dim,
                    )?;
                }
                _ => {
                    self.pref_card(248., 130., 576., 152., panel);
                    self.pill(270., 153., 52., 52., 14., 0x323457);
                    self.pill(276., 171., 40., 16., 8., 0x06060a);
                    self.dot(283., 179., 2., 0x91a2ff);
                    self.tool_text("Island Motion", 342., 169., 356., (19, true), fg)?;
                    self.tool_text(
                        &format!("Rust 预览版   ·   {}   ·   Windows x64", dist::VERSION),
                        342.,
                        194.,
                        408.,
                        normal,
                        dim,
                    )?;
                    self.line((270., 227.), (802., 227.), 1., 0x2a2a30);
                    self.tool_text(
                        if dist::remote() {
                            "HTTPS 签名更新"
                        } else {
                            "本地签名更新"
                        },
                        270.,
                        255.,
                        408.,
                        normal,
                        dim,
                    )?;
                    self.pill(692., 239., 110., 32., 16., tone(blue, 0x3795ed, hot(50)));
                    self.tool_text(
                        if v.snap.busy {
                            "检查中…"
                        } else {
                            "检查更新"
                        },
                        721.,
                        255.,
                        74.,
                        bold,
                        fg,
                    )?;
                    self.pref_card(248., 310., 576., 66., shade(11));
                    self.tool_text("自动更新", 270., 343., 208., bold, fg)?;
                    self.pref_toggle(760., 343., v.switches[1].0, v.down == 11);
                    self.tool_text(
                        "仅接受通过签名验证的新版。更新就绪后，下次启动时生效。",
                        248.,
                        399.,
                        576.,
                        normal,
                        dim,
                    )?;
                }
            }
            if v.page == 4 || (v.page != 3 && v.snap.status.contains("失败")) {
                self.tool_text(&v.snap.status, 248., 581., 570., normal, dim)?;
            }
            self.dc.SetTransform(&matrix(1., 0., 0.));
            self.dc.PopLayer();
            if t < 0.34
                && let Some(old) = &self.prior
            {
                let phase = t / 0.34;
                self.blur.SetInput(0, old, true);
                self.blur
                    .SetValue(0, D2D1_PROPERTY_TYPE_FLOAT, &(phase * 4.8).to_ne_bytes())?;
                self.opacity.SetValue(
                    0,
                    D2D1_PROPERTY_TYPE_FLOAT,
                    &(1. - phase).powi(2).to_ne_bytes(),
                )?;
                self.dc.PushAxisAlignedClip(
                    &rect(220., 50., 630., 562.),
                    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                );
                self.dc.SetTransform(&matrix(1., 0., -phase * 5.));
                self.dc.DrawImage(
                    &self.opacity.GetOutput()?,
                    None,
                    None,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    D2D1_COMPOSITE_MODE_SOURCE_OVER,
                );
                self.dc.SetTransform(&matrix(1., 0., 0.));
                self.dc.PopAxisAlignedClip();
            }
            self.dc.EndDraw(None, None)?;
            self.dc.SetTarget(&self.canvas);
            self.dc.BeginDraw();
            self.dc.DrawBitmap(
                &self.ink,
                None,
                1.,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
            self.dc.EndDraw(None, None)
        }
    }
}
