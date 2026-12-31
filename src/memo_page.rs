impl Renderer {
    fn memo_line(
        &mut self,
        (x, y, w): (f32, f32, f32),
        index: usize,
        source: &str,
        text: &str,
        data: &Data,
    ) -> Result<()> {
        let line = crate::inline::Line::parse(text);
        if line.text.is_empty() {
            return Ok(());
        }
        let done = source.starts_with("- [x] ");
        let font = self.format_for(
            text,
            if data.tools.prefs.large_notes { 14 } else { 11 },
            false,
        )?;
        unsafe {
            let layout = self.dw.CreateTextLayout(&line.text, &font, w, 22.)?;
            for (span, style) in &line.spans {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: span.start,
                    length: span.end - span.start,
                };
                if style.bold || style.tag {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
                }
                if style.italic {
                    layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
                }
                if style.strike || done && data.tools.prefs.strike {
                    layout.SetStrikethrough(true, range)?;
                }
                if style.code {
                    layout.SetFontFamilyName(w!("Consolas"), range)?;
                }
                if style.link.is_some() {
                    layout.SetUnderline(true, range)?;
                }
                if style.link.is_some() || style.tag || style.code {
                    let tint = if done {
                        0x83939e
                    } else if style.code {
                        0xffc774
                    } else if style.tag {
                        0x7dd3fc
                    } else {
                        0xffdb88
                    };
                    let brush = self.dc.CreateSolidColorBrush(&color(tint, 1.), None)?;
                    layout.SetDrawingEffect(&brush, range)?;
                }
            }
            let top = y - 11.;
            for (span, style) in &line.spans {
                if !style.tag && !style.code {
                    continue;
                }
                let mut metrics = [DWRITE_HIT_TEST_METRICS::default(); 8];
                let mut count = 0;
                if layout
                    .HitTestTextRange(
                        span.start,
                        span.end - span.start,
                        x,
                        top,
                        Some(&mut metrics),
                        &mut count,
                    )
                    .is_ok()
                {
                    for m in metrics
                        .iter()
                        .take(count as usize)
                        .filter(|m| !m.isTrimmed.as_bool())
                    {
                        let sx = (m.left - 1.5).max(x);
                        self.pill(
                            sx,
                            y - 8.,
                            (m.left + m.width + 1.5).min(x + w) - sx,
                            16.,
                            4.,
                            if style.tag { 0x122937 } else { 0x29282c },
                        );
                    }
                }
            }

            self.dc.DrawTextLayout(
                point(x, top),
                &layout,
                self.paint(if done { 0x86868e } else { WHITE }, 1.),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            if line.spans.iter().any(|v| v.1.link.is_some()) {
                self.links.push(LinkRow {
                    index,
                    source: source.into(),
                    x,
                    y: top,
                    w,
                    layout,
                    line,
                });
            }
        }
        Ok(())
    }
    pub fn memo_link(&self, data: &Data, x: f32, y: f32) -> Option<String> {
        for row in &self.links {
            if !(row.x..row.x + row.w).contains(&x)
                || !(row.y..row.y + 22.).contains(&y)
                || data.daily.notes.get(row.index) != Some(&row.source)
                || row.index != data.daily.offset + ((y - 67.) / 25.) as usize
            {
                continue;
            }
            let mut hit = DWRITE_HIT_TEST_METRICS::default();
            let (mut trail, mut inside) = Default::default();
            unsafe {
                row.layout
                    .HitTestPoint(x - row.x, y - row.y, &mut trail, &mut inside, &mut hit)
                    .ok()?;
            }
            if inside.as_bool() && !hit.isTrimmed.as_bool() {
                return row
                    .line
                    .spans
                    .iter()
                    .find(|s| s.0.contains(&hit.textPosition))
                    .and_then(|s| s.1.link.clone());
            }
        }
        None
    }
}
