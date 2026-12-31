#[derive(Default, Clone, Debug, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub tag: bool,
    pub strike: bool,
    pub link: Option<String>,
}
#[derive(Default)]
pub struct Line {
    pub text: Vec<u16>,
    pub spans: Vec<(std::ops::Range<u32>, Style)>,
}
fn url(v: &str) -> bool {
    v.split_once("://").is_some_and(|(scheme, rest)| {
        matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
            && !rest.is_empty()
            && !rest.starts_with(['/', ':', '?', '#'])
            && !rest
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"'))
    })
}
impl Line {
    fn push(&mut self, v: &str, s: &Style) {
        let start = self.text.len() as u32;
        self.text.extend(v.encode_utf16());
        let end = self.text.len() as u32;
        if start == end {
            return;
        }
        if let Some((range, style)) = self.spans.last_mut()
            && style == s
        {
            range.end = end;
        } else {
            self.spans.push((start..end, s.clone()));
        }
    }
    fn walk(&mut self, mut v: &str, s: Style, depth: u8) {
        if depth >= 10 {
            self.push(v, &s);
            return;
        }
        let mut boundary = true;
        'outer: while let Some(c) = v.chars().next() {
            if c == '\\'
                && let Some(next) = v[1..].chars().next()
                && next.is_ascii_punctuation()
            {
                self.push(&v[1..2], &s);
                v = &v[2..];
                boundary = false;
                continue;
            }
            if c == '['
                && let Some((label, tail)) = v[1..].split_once("](")
                && !label.contains(']')
            {
                let mut level = 0;
                for (n, k) in tail.char_indices() {
                    match k {
                        '(' => level += 1,
                        ')' if level == 0 => {
                            let mut a = s.clone();
                            if url(&tail[..n]) {
                                a.link = Some(tail[..n].to_string());
                            }
                            self.walk(label, a, depth + 1);
                            v = &tail[n + 1..];
                            boundary = false;
                            continue 'outer;
                        }
                        ')' => level -= 1,
                        _ => (),
                    }
                }
            }
            if c == '#' && boundary {
                let n = v[1..]
                    .find(|k: char| !k.is_alphanumeric() && !matches!(k, '_' | '-'))
                    .map_or(v.len(), |i| i + 1);
                if n > 1 {
                    self.push(
                        &v[..n],
                        &Style {
                            tag: true,
                            ..s.clone()
                        },
                    );
                    v = &v[n..];
                    boundary = false;
                    continue;
                }
            }
            for mark in ["\u{60}", "***", "**", "~~", "*"] {
                if let Some(rest) = v.strip_prefix(mark)
                    && let Some((mid, end)) = rest.split_once(mark)
                    && !mid.is_empty()
                {
                    let mut a = s.clone();
                    match mark {
                        "\u{60}" => a.code = true,
                        "~~" => a.strike = true,
                        "**" => a.bold = true,
                        "***" => {
                            a.bold = true;
                            a.italic = true;
                        }
                        _ => a.italic = true,
                    }
                    if a.code {
                        self.push(mid, &a);
                    } else {
                        self.walk(mid, a, depth + 1);
                    }
                    v = end;
                    boundary = false;
                    continue 'outer;
                }
            }
            let n = c.len_utf8();
            self.push(&v[..n], &s);
            v = &v[n..];
            boundary = c.is_whitespace();
        }
    }
    pub fn parse(v: &str) -> Self {
        let mut l = Self::default();
        l.walk(v, Style::default(), 0);
        l
    }
}
#[test]
fn unicode_runs() {
    let l = Line::parse(
        "🎧 **粗体** *斜体* \u{60}#原样\u{60} [说明](https://example.org/a(b)) #灵感 #工作",
    );
    assert_eq!(
        String::from_utf16_lossy(&l.text),
        "🎧 粗体 斜体 #原样 说明 #灵感 #工作"
    );
    assert_eq!(l.spans[1].0, 3..5);
    assert!(l.spans[1].1.bold);
    assert_eq!(l.spans.iter().filter(|v| v.1.tag).count(), 2);
    assert_eq!(
        l.spans.iter().find_map(|v| v.1.link.as_deref()),
        Some("https://example.org/a(b)")
    );
    assert!(Line::parse("[标签](file:///x)").spans[0].1.link.is_none());
}
