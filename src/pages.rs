impl Renderer {
    fn symbol(&self, id: usize, x: f32, y: f32, c: u32) {
        let path = |points: &[(f32, f32)]| {
            for p in points.windows(2) {
                self.line((x + p[0].0, y + p[0].1), (x + p[1].0, y + p[1].1), 1.3, c);
            }
        };
        match id {
            0 => {
                path(&[(-3., 3.6), (-3., -4.), (5., -5.5), (5., 2.)]);
                path(&[(-3., -2.2), (5., -3.7)]);
                for (a, b) in [(-4.4, 3.8), (3.6, 2.4)] {
                    self.pill(x + a - 2., y + b - 1.65, 4., 3.35, 1.6, c);
                }
            }
            1 => {
                self.arc(x, y + 1., 5., 1., 1.25, c);
                path(&[(-1.6, -6.), (1.6, -6.)]);
                path(&[(0., 1.), (2.1, -1.25)]);
                path(&[(3.6, -2.7), (4.8, -4.)]);
            }
            2 => {
                path(&[
                    (-0.1, -2.8),
                    (-2.8, -3.6),
                    (-4.9, -2.7),
                    (-6., -0.7),
                    (-5.8, 2.1),
                    (-4.6, 4.2),
                    (-2.6, 5.5),
                    (0., 5.2),
                    (2.6, 5.5),
                    (4.6, 4.2),
                    (5.8, 2.1),
                    (6., -0.7),
                    (4.9, -2.7),
                    (2.8, -3.6),
                    (-0.1, -2.8),
                ]);
                path(&[
                    (-3.1, -5.8),
                    (-1.2, -5.),
                    (0., -3.),
                    (1.5, -5.4),
                    (3.1, -6.),
                ]);
                path(&[(-2.8, -0.9), (-3.4, 0.5)]);
            }
            3 => {
                path(&[
                    (-4., -5.4),
                    (4.2, -5.4),
                    (5.4, -4.2),
                    (5.4, 1.5),
                    (1.4, 5.5),
                    (-4., 5.5),
                    (-5.3, 4.2),
                    (-5.3, -4.2),
                    (-4., -5.4),
                ]);
                path(&[(1.4, 5.5), (1.4, 1.5), (5.4, 1.5)]);
                path(&[(-2.5, -2.), (2.2, -2.)]);
                path(&[(-2.5, 0.45), (-0.8, 0.45)]);
            }
            4 => {
                path(&[
                    (-6., -2.4),
                    (-6., -4.),
                    (-4.8, -5.3),
                    (3.5, -5.3),
                    (4.6, -4.2),
                    (4.6, 3.),
                ]);
                path(&[
                    (-4.1, -5.),
                    (-4.1, 4.1),
                    (-3., 5.3),
                    (4.5, 5.3),
                    (6., 4.),
                    (6., 2.7),
                    (-1., 2.7),
                    (-1., 4.),
                    (-2.5, 5.3),
                ]);
                path(&[(-1.6, -2.5), (2., -2.5)]);
                path(&[(-1.6, 0.), (1., 0.)]);
            }
            5 => {
                path(&[
                    (-7., -2.),
                    (0., -5.5),
                    (7., -2.),
                    (0., 1.4),
                    (-7., -2.),
                    (-7., 3.),
                ]);
                path(&[(-4., 0.), (-4., 3.3), (0., 5.), (4., 3.3), (4., 0.)]);
            }
            6 => {
                path(&[
                    (-5., 3.),
                    (-4., 0.6),
                    (2.7, -5.5),
                    (5., -3.2),
                    (-1.4, 3.),
                    (-5., 4.),
                    (-5., 3.),
                ]);
                path(&[(1., 5.), (5., 5.)]);
            }
            7 => {
                path(&[(-3.4, -3.4), (3.4, 3.4)]);
                path(&[(3.4, -3.4), (-3.4, 3.4)]);
            }
            8 => {
                path(&[(-4., 0.), (4., 0.)]);
                path(&[(0., -4.), (0., 4.)]);
            }
            9 => {
                path(&[
                    (-2., -4.),
                    (-5., -4.),
                    (-5., 5.5),
                    (5., 5.5),
                    (5., -4.),
                    (2., -4.),
                ]);
                self.pill(x - 2.5, y - 6., 5., 3.6, 1.2, c);
                path(&[(-2.5, 0.), (2.5, 0.)]);
                path(&[(-2.5, 2.5), (1., 2.5)]);
            }
            10 => {
                path(&[
                    (-6., 4.5),
                    (-6., -4.5),
                    (-1.7, -4.5),
                    (0., -2.5),
                    (6., -2.5),
                    (6., 4.5),
                    (-6., 4.5),
                ]);
                path(&[(-6., -1.2), (6., -1.2)]);
            }
            11 => {
                for dx in [-5.2, 1.] {
                    for dy in [-5.2, 1.] {
                        self.pill(x + dx, y + dy, 4.2, 4.2, 1., c);
                    }
                }
            }
            12 => {
                self.arc(x, y, 4.3, 1., 1.5, c);
                self.arc(x, y, 1.6, 1., 1., c);
                for i in 0..8 {
                    let (a, b) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    self.line((x + 4. * a, y + 4. * b), (x + 6. * a, y + 6. * b), 1.65, c);
                }
            }
            13 => {
                path(&[
                    (-6., 0.),
                    (-3.5, 0.),
                    (-1.7, -5.),
                    (1.3, 5.),
                    (3., 0.),
                    (6., 0.),
                ]);
            }
            14 => {
                self.arc(x - 1., y - 1., 4.3, 1., 1.4, c);
                path(&[(2., 2.), (5.5, 5.5)]);
            }
            15 => {
                path(&[(-6., -3.5), (4., -3.5), (4., 3.5), (-6., 3.5), (-6., -3.5)]);
                path(&[(6., -1.), (6., 1.)]);
                self.pill(x - 4.5, y - 2., 5., 4., 0.8, c);
            }
            16 => {
                self.arc(x, y, 5.8, 1., 1.3, c);
                path(&[(0., -3.5), (0., 0.), (2.6, 1.6)]);
            }
            17 => {
                self.arc(x, y, 5.3, 0.78, 2., c);
                self.dot(x, y, 1.2, c);
            }
            18 => {
                path(&[(0., -6.), (0., 0.)]);
                for j in 0..24 {
                    let at = |n: f32| {
                        let (s, b) = (0.64 + n * 5. / 24.).sin_cos();
                        (x + s * 5.3, y - b * 5.3)
                    };
                    self.line(at(j as f32), at(j as f32 + 1.), 1.35, c);
                }
            }
            19 => {
                path(&[(-5.6, -4.), (5.6, -4.), (5.6, 5.), (-5.6, 5.), (-5.6, -4.)]);
                path(&[(-5., -1.), (5., -1.)]);
                for dx in [-3., 3.] {
                    self.line((x + dx, y - 6.), (x + dx, y - 3.), 1.4, c);
                }
                self.dot(x, y + 2., 1.1, c);
            }
            20..=27 => self.mono_mark(id, x, y, c),
            _ => {}
        }
    }
    fn daily_page(&mut self, m: Mode, data: &Data) -> Result<()> {
        let d = &data.daily;
        let left = m.layout().left() + 17.;
        let right = 2. * CX - left;
        let width = right - left;
        let dim = 0x9b9ba2;
        let light = 0xdddde2;
        match m {
            Mode::Focus => {
                let (tint, low) = if d.phase == 0 {
                    (0xff6b64, 0x281211)
                } else {
                    (0x75dfbc, 0x11251e)
                };
                self.symbol(2, left + 6., 17., tint);
                self.label(
                    "番茄钟",
                    left + 18.,
                    LabelY::MidLeft(17.),
                    68.,
                    (11, true),
                    dim,
                )?;
                for (i, h) in [4., 9., 6.].into_iter().enumerate() {
                    self.pill(
                        left + 58. + i as f32 * 3.5,
                        21. - h,
                        2.,
                        h,
                        1.,
                        if d.popup == 3 { tint } else { dim },
                    );
                }
                for dx in [-4., 0., 4.] {
                    self.dot(right - 8. + dx, 17., 1.1, light);
                }
                if d.popup == 3 {
                    let week = d.week();
                    let peak = week.iter().copied().max().unwrap_or(0).max(1) as f32;
                    self.text("近七天", left, 42., 70., (12, true), WHITE)?;
                    self.label(
                        &format!("共 {} 轮", week.iter().map(|&n| n as u64).sum::<u64>()),
                        right,
                        LabelY::MidRight(42.),
                        100.,
                        (11, true),
                        tint,
                    )?;
                    for (i, count) in week.into_iter().enumerate() {
                        let x = left + width * (i as f32 + 0.5) / 7.;
                        let h = 3. + 35. * count as f32 / peak;
                        self.pill(
                            x - 8.,
                            110. - h,
                            16.,
                            h,
                            (h / 2.).min(5.),
                            if count == 0 {
                                0x303034
                            } else if i == 6 {
                                tint
                            } else {
                                0xa64b45
                            },
                        );
                        self.label(
                            &count.to_string(),
                            x + 3.,
                            LabelY::MidRight(99. - h),
                            31.,
                            (10, true),
                            light,
                        )?;
                    }
                    self.text("六天前", left, 125., 54., (10, false), dim)?;
                    self.label("今天", right, LabelY::MidRight(125.), 36., (10, true), tint)?;
                    return Ok(());
                }
                let secs = d.left.ceil() as u32;
                let clock = format!("{:02}:{:02}", secs / 60, secs % 60);
                let size = if secs >= 6000 { 36 } else { 42 };
                let cw = if secs >= 6000 {
                    (size as f32) * 3.0
                } else {
                    (size as f32) * 2.43
                };
                self.label(
                    &clock,
                    CX - cw / 2.,
                    LabelY::MidLeft(54.),
                    156.,
                    (size, true),
                    WHITE,
                )?;
                self.pill(left, 84., width, 3., 1.5, 0x232325);
                let progress =
                    (1. - d.left as f32 / (60. * d.prefs.lengths[d.phase] as f32)).clamp(0., 1.);
                self.pill(left, 84., progress * width, 3., 1.5, tint);
                self.pill(left, 102., 70., 28., 14., low);
                self.label(
                    d.phase_name(),
                    left + if d.phase == 0 { 16. } else { 10. },
                    LabelY::MidLeft(116.),
                    42.,
                    (11, true),
                    tint,
                )?;
                self.line((left + 50., 115.), (left + 53., 118.), 1.15, tint);
                self.line((left + 53., 118.), (left + 56., 115.), 1.15, tint);
                self.pill(
                    right - 79.,
                    99.,
                    79.,
                    34.,
                    17.,
                    if d.running { 0x232325 } else { tint },
                );
                let ink = if d.running { WHITE } else { 0x180e0e };
                self.play(right - 55., 116., d.running, 0.8, ink)?;
                let label = if d.running {
                    "暂停"
                } else if d.left < d.prefs.lengths[d.phase] as f64 * 60. {
                    "继续"
                } else {
                    "开始"
                };
                self.label(
                    label,
                    right - 43.,
                    LabelY::MidLeft(116.),
                    40.,
                    (12, true),
                    ink,
                )?;
                if d.popup == 1 {
                    self.pill(right - 112., 26., 116., 108., 12., 0x232326);
                    for (i, name) in ["−1 分钟       +1 分钟", "重置", "跳过", "提示音"]
                        .iter()
                        .enumerate()
                    {
                        self.text(
                            name,
                            right - 103.,
                            40. + i as f32 * 25.,
                            99.,
                            (11, true),
                            WHITE,
                        )?;
                    }
                    self.dot(
                        right - 11.,
                        115.,
                        3.,
                        if d.prefs.sound { tint } else { dim },
                    );
                } else if d.popup == 2 {
                    self.pill(left - 2., 25., 94., 75., 12., 0x222225);
                    for (i, label) in ["专注", "短休息", "长休息"].iter().enumerate() {
                        self.text(
                            label,
                            left + 9.,
                            38. + 25. * i as f32,
                            62.,
                            (11, true),
                            if d.phase == i { tint } else { WHITE },
                        )?;
                        if d.phase == i {
                            self.dot(left + 78., 38. + 25. * i as f32, 2.5, tint);
                        }
                    }
                }
            }
            Mode::Memo => {
                self.label(
                    "灵动速记",
                    left,
                    LabelY::MidLeft(17.),
                    78.,
                    (12, true),
                    WHITE,
                )?;
                if !d.notes.is_empty() {
                    self.pill(right - 99., 7., 49., 21., 7., 0x19191b);
                    self.label(
                        if d.flash == "已导出" {
                            "已导出"
                        } else {
                            "导出"
                        },
                        right - 88.,
                        LabelY::MidLeft(17.5),
                        39.,
                        (10, true),
                        light,
                    )?;
                    self.pill(right - 44., 7., 44., 21., 7., 0x19191b);
                    self.label(
                        &format!("全部 {}", d.notes.len()),
                        right - 39.,
                        LabelY::MidLeft(17.5),
                        38.,
                        (10, true),
                        light,
                    )?;
                }
                self.pill(left, 35., width - 35., 27., 8., 0x141416);
                self.text(
                    if d.flash.is_empty() {
                        "记下一件事…"
                    } else {
                        &d.flash
                    },
                    left + 10.,
                    49.,
                    width - 54.,
                    (11, false),
                    dim,
                )?;
                self.pill(right - 29., 35., 29., 27., 8., 0xfbbf24);
                self.symbol(8, right - 14.5, 48.5, 0x1b1404);
                if d.notes.len() > 3 {
                    let h = 69. * 3. / d.notes.len() as f32;
                    self.pill(
                        right + 4.,
                        70. + (69. - h) * (d.offset as f32 / (d.notes.len() - 3) as f32).min(1.),
                        2.,
                        h.max(3.),
                        1.,
                        0x616167,
                    );
                }
                if d.notes.is_empty() {
                    self.label(
                        "暂无记录",
                        CX - 22.,
                        LabelY::MidLeft(101.),
                        90.,
                        (11, false),
                        dim,
                    )?;
                }
                for (i, line) in d.notes.iter().skip(d.offset).take(3).enumerate() {
                    let y = 79. + 25. * i as f32;
                    let done = line.starts_with("- [x] ");
                    let text = line
                        .strip_prefix("- [x] ")
                        .or_else(|| line.strip_prefix("- [ ] "))
                        .unwrap_or(line);
                    self.pill(left, y - 11., width, 22., 7., 0x101012);
                    self.pill(
                        left + 8.,
                        y - 5.,
                        10.,
                        10.,
                        2.5,
                        if done { 0xfbbf24 } else { 0x77777e },
                    );
                    if done {
                        self.line((left + 10., y), (left + 12., y + 2.), 1.3, 0);
                        self.line((left + 12., y + 2.), (left + 16., y - 2.), 1.3, 0);
                    } else {
                        self.pill(left + 9., y - 4., 8., 8., 1.8, 0x151518);
                    }
                    let (body, tag) = text
                        .rsplit_once(" #")
                        .filter(|(_, t)| !t.is_empty() && t.chars().count() < 7)
                        .map_or((text, None), |(b, t)| (b, Some(t)));
                    let tw = tag.map_or(0., |t| t.chars().count() as f32 * 10.5 + 19.);
                    let estimate = body
                        .chars()
                        .map(|c| if c.is_ascii() { 6. } else { 11.5 })
                        .sum::<f32>();
                    let available = width - 76. - tw;
                    let tx = left + 25.;
                    self.text(
                        body,
                        tx,
                        y,
                        available,
                        (11, false),
                        if done { 0x86868e } else { WHITE },
                    )?;
                    if done && data.tools.prefs.strike {
                        self.line((tx, y), (tx + estimate.min(available), y), 0.8, dim);
                    }
                    if let Some(tag) = tag {
                        let a = tx + estimate.min(available) + 5.;
                        self.pill(a, y - 7.5, tw, 15., 4., 0x11222d);
                        self.text(&format!("#{tag}"), a + 4., y, tw - 6., (10, true), 0x7dd3fc)?;
                    }
                    self.symbol(6, right - 34., y, dim);
                    self.symbol(7, right - 12., y, dim);
                }
            }
            Mode::Prompt => {
                let tint = 0xb3b5ff;
                self.symbol(4, left + 6., 17., tint);
                self.label(
                    "提词器",
                    left + 19.,
                    LabelY::MidLeft(17.),
                    82.,
                    (12, true),
                    light,
                )?;
                let len = d.script.len();
                self.label(
                    &format!("{} / {}", (d.position as usize + 1).min(len), len),
                    right,
                    LabelY::MidRight(17.),
                    62.,
                    (11, false),
                    dim,
                )?;
                if d.countdown > 0. {
                    self.label(
                        &format!("{}", d.countdown.ceil() as u32),
                        CX - 10.,
                        LabelY::MidLeft(61.),
                        60.,
                        (30, true),
                        tint,
                    )?;
                } else if len == 0 {
                    self.label(
                        "添加文稿",
                        CX - 25.,
                        LabelY::MidLeft(61.),
                        110.,
                        (13, true),
                        light,
                    )?;
                } else {
                    let p = d.position.min((len - 1) as f64) as f32;
                    let n = p.floor() as usize;
                    let phase = smooth((p.fract() - 0.82) / 0.18);
                    for (i, line) in d
                        .script
                        .iter()
                        .enumerate()
                        .take(n + 3)
                        .skip(n.saturating_sub(1))
                    {
                        let distance = i as f32 - n as f32 - phase;
                        if distance.abs() > 1.08 {
                            continue;
                        }
                        let main = 1. - smooth(distance.abs());
                        let tone = (mix(94., 250., main)
                            * (1. - smooth((distance.abs() - 1.) / 0.08)))
                            as u32;
                        self.text(
                            line,
                            left,
                            61. + distance * 22.,
                            width,
                            ((11. + 4. * main).round() as u32, main > 0.65),
                            tone * 0x010101,
                        )?;
                    }
                }
                self.pill(left, 95., width, 1.3, 0.6, 0x242427);
                self.pill(
                    left,
                    95.,
                    width
                        * ((d.position as f32 + 1.) / len.max(1) as f32).min(1.)
                        * if len > 0 { 1. } else { 0. },
                    1.3,
                    0.6,
                    tint,
                );
                for dir in [-1., 1.] {
                    for n in 1..=2 {
                        let x = CX + dir * (n as f32 * 37.);
                        self.line((x + dir * 2.6, 121.), (x - dir * 1.5, 116.9), 1.55, light);
                        self.line((x + dir * 2.6, 121.), (x - dir * 1.5, 125.1), 1.55, light);
                        if n == 2 {
                            self.line((x + dir * 5., 116.), (x + dir * 5., 126.), 1.45, dim);
                        }
                    }
                }
                self.dot(CX, 121., 17., tint);
                self.play(CX, 121., d.rolling, 0.91, 0x171727)?;
                self.label(
                    &format!("{:.2}×", d.prefs.pace as f32 / 4.),
                    right,
                    LabelY::MidRight(121.),
                    39.,
                    (10, true),
                    dim,
                )?;
                self.symbol(6, left + 6., 121., dim);
            }
            Mode::Agenda => {
                self.symbol(5, left + 7., 17., dim);
                self.label(
                    "课表助手",
                    left + 21.,
                    LabelY::MidLeft(17.),
                    70.,
                    (12, true),
                    dim,
                )?;
                self.pill(right - 40., 7., 40., 21., 7., 0x18181b);
                self.label(
                    "设置",
                    right - 31.,
                    LabelY::MidLeft(17.5),
                    29.,
                    (11, true),
                    light,
                )?;
                if !d.agenda.is_empty() {
                    let apex = if d.browse.is_some() { 15.5 } else { 19.5 };
                    for sign in [-1., 1.] {
                        self.line(
                            (left + 76. + sign * 3., 35. - apex),
                            (left + 76., apex),
                            1.3,
                            dim,
                        );
                    }
                }
                if let Some(first) = d.browse {
                    let accent = 0xa5b4fc;
                    for (j, c) in d.agenda.iter().skip(first).take(3).enumerate() {
                        let y = 48. + j as f32 * 30.;
                        let active = d.current().is_some_and(|(now, _, _)| std::ptr::eq(now, c));
                        if active {
                            self.pill(left, y - 13., width, 26., 8., 0x1d2031);
                        }
                        self.text(
                            &c.start,
                            left + 7.,
                            y,
                            42.,
                            (11, true),
                            if active { accent } else { dim },
                        )?;
                        self.text(&c.name, left + 54., y, width - 126., (12, true), WHITE)?;
                        self.label(
                            &c.room,
                            right - 6.,
                            LabelY::MidRight(y),
                            60.,
                            (10, false),
                            dim,
                        )?;
                    }
                    self.text("返回倒计时", left + 7., 132., 90., (10, true), accent)?;
                    self.label(
                        &format!(
                            "{} – {} / {}",
                            first + 1,
                            (first + 3).min(d.agenda.len()),
                            d.agenda.len()
                        ),
                        right - 6.,
                        LabelY::MidRight(132.),
                        87.,
                        (10, false),
                        dim,
                    )?;
                    return Ok(());
                }
                self.pill(left, 35., width, 58., 14., 0x202024);
                self.pill(left + 0.8, 35.8, width - 1.6, 56.4, 13.4, 0x111113);
                let tint = 0xa5b4fc;
                if let Some((c, sec, running)) = d.current() {
                    self.symbol(5, left + 19., 53., tint);
                    self.text(&c.name, left + 34., 53., width - 128., (14, true), WHITE)?;
                    self.text(
                        &format!("{} – {}   {}", c.start, c.end, c.room),
                        left + 12.,
                        75.,
                        width - 106.,
                        (11, false),
                        dim,
                    )?;
                    let clock = if sec >= 3600 {
                        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
                    } else {
                        format!("{:02}:{:02}", sec / 60, sec % 60)
                    };
                    self.label(
                        &clock,
                        right - 12.,
                        LabelY::MidRight(55.),
                        84.,
                        (17, true),
                        tint,
                    )?;
                    self.label(
                        if running { "距下课" } else { "距上课" },
                        right - 12.,
                        LabelY::MidRight(76.),
                        62.,
                        (10, false),
                        dim,
                    )?;
                } else {
                    self.text(
                        if d.agenda.is_empty() {
                            "今天没有课程"
                        } else {
                            "今天的课程已结束"
                        },
                        left + 15.,
                        64.,
                        width - 28.,
                        (13, true),
                        light,
                    )?;
                }
                if let Some(next) = d.following() {
                    self.text("接下来", left, 107., 95., (11, true), dim)?;
                    self.pill(left, 118., width, 23., 7., 0x101012);
                    self.text(&next.start, left + 10., 129., 44., (11, false), dim)?;
                    self.text(
                        &next.name,
                        left + 54.,
                        129.,
                        width - 128.,
                        (11, true),
                        light,
                    )?;
                    self.label(
                        &next.room,
                        right - 10.,
                        LabelY::MidRight(129.),
                        63.,
                        (11, false),
                        dim,
                    )?;
                } else {
                    self.text(
                        if d.prefs.course_on {
                            "课前 5 分钟提醒"
                        } else {
                            "课前提醒已关闭"
                        },
                        left + 4.,
                        116.,
                        177.,
                        (11, false),
                        dim,
                    )?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
