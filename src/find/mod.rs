// Adapted for Island Motion M3.4 from windows-dynamic-island (GPL-3.0, see LICENSE).
//! Find on screen: what's typed in the island is looked for in everything on
//! the screen, pictures included (Windows' OCR). Every match is highlighted
//! like a browser's find in page, and Enter takes the mouse to the next one.
//!
//! The screen is read once when a search starts, with the island left out of
//! the picture; typing then only filters what was read.

pub(super) mod ocr;
mod overlay;
mod text;

use std::collections::BTreeMap;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

use self::ocr::Shot;
use self::overlay::{Group, Mark, Overlay};
use self::text::{Found, Line};

/// Mirrors `FindState` in `src/modules/find/store.ts`.
#[derive(Debug, Clone, PartialEq, Default)]

struct FindState {
    /// Reading the screen right now.
    scanning: bool,
    /// The screen was read, so the count means something.
    scanned: bool,
    count: usize,
    /// The current match (0-based).
    current: Option<usize>,
    /// `noOcr` (no OCR for the profile's languages) or `failed`.
    error: Option<&'static str>,
}

#[derive(Default)]
struct Session {
    /// Bumped when the search ends, so a reading still going on is dropped.
    generation: u64,
    scanning: bool,
    scanned: bool,
    error: Option<&'static str>,
    lines: Vec<Line>,
    /// Desktop rect of each monitor the lines refer to.
    monitors: Vec<RECT>,
    query: String,
    matches: Vec<Found>,
    current: usize,
    /// The mouse already went to `current`: the next Enter moves on.
    visited: bool,
    pending_step: Option<bool>,
}

impl Session {
    /// Ends the search: what was read is dropped.
    fn reset(&mut self) {
        *self = Session {
            generation: self.generation + 1,
            ..Default::default()
        };
    }

    fn rematch(&mut self) {
        self.matches = text::find(&self.lines, &self.query);
        self.current = 0;
        self.visited = false;
    }

    fn state(&self) -> FindState {
        FindState {
            scanning: self.scanning,
            scanned: self.scanned,
            count: self.matches.len(),
            current: (!self.matches.is_empty()).then_some(self.current),
            error: self.error,
        }
    }

    /// The marks, grouped by monitor.
    fn marks(&self) -> Vec<Group> {
        let mut groups: BTreeMap<usize, Vec<Mark>> = BTreeMap::new();
        for (i, found) in self.matches.iter().enumerate() {
            groups.entry(found.monitor).or_default().push(Mark {
                rect: found.rect,
                current: i == self.current,
            });
        }
        groups
            .into_iter()
            .filter_map(|(monitor, marks)| {
                Some(Group {
                    monitor,
                    rect: *self.monitors.get(monitor)?,
                    marks,
                })
            })
            .collect()
    }

    /// Moves to the next (or previous) match. The first Enter of a search
    /// goes to the match already marked as current.
    fn step(&mut self, forward: bool) -> Option<Found> {
        let n = self.matches.len();
        if n == 0 {
            return None;
        }
        if self.visited {
            self.current = if forward {
                (self.current + 1) % n
            } else {
                (self.current + n - 1) % n
            };
        } else if !forward {
            self.current = n - 1;
        }
        self.visited = true;
        self.matches.get(self.current).copied()
    }
}

use crate::{
    editor::{self, SearchEvent},
    screen,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
enum Response {
    Captured,
    Done(Result<Vec<Line>, &'static str>, Vec<RECT>),
}
#[derive(Default)]
pub struct Search {
    session: Session,
    input: Option<mpsc::Receiver<SearchEvent>>,
    worker: Option<mpsc::Receiver<Response>>,
    overlay: Option<Overlay>,
    cancel: Arc<AtomicBool>,
    due: Option<f64>,
    excluded: bool,
}
impl Search {
    pub fn active(&self) -> bool {
        self.input.is_some()
    }
    fn release(&mut self, h: HWND) {
        self.cancel.store(true, Ordering::Relaxed);
        self.worker = None;
        if self.excluded {
            screen::exclude_from_capture(h, false);
            self.excluded = false;
        }
        if let Some(o) = &self.overlay {
            o.hide()
        }
    }
    pub fn close(&mut self, h: HWND) {
        self.release(h);
        self.session.reset();
        self.due = None;
        if self.input.take().is_some() {
            editor::close_search();
        }
    }
    fn scan(&mut self, h: HWND) {
        if self.session.scanning {
            return;
        }
        self.release(h);
        self.session = Session {
            scanning: true,
            query: std::mem::take(&mut self.session.query),
            ..Default::default()
        };
        screen::exclude_from_capture(h, true);
        self.excluded = true;
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(90));
            let mut shots = vec![];
            for rect in screen::monitors() {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(image) = screen::area(rect) {
                    shots.push(Shot { rect, image });
                }
            }
            if tx.send(Response::Captured).is_err() {
                return;
            }
            let rects = shots.iter().map(|s| s.rect).collect();
            let lines = ocr::read(&shots, &cancel);
            let _ = tx.send(Response::Done(lines, rects));
        });
    }
    fn show(&mut self, h: HWND) {
        if self.overlay.is_none() && !self.session.matches.is_empty() {
            self.overlay = Overlay::start(Some(h.0 as isize));
        }
        if let Some(o) = &self.overlay {
            o.show(self.session.marks());
        }
    }
    fn step(&mut self, h: HWND, next: bool, moves: bool) {
        if self.session.scanning {
            self.session.pending_step = (!self.session.query.trim().is_empty()).then_some(next);
            return;
        }
        if self.due.take().is_some() {
            self.session.rematch();
        }
        let found = self.session.step(next);
        self.show(h);
        if moves && let Some(f) = found {
            let (x, y) = f.rect.center();
            unsafe {
                let _ = SetCursorPos(x.round() as i32, y.round() as i32);
            }
        }
    }
    pub fn click(&mut self, h: HWND, x: f32, y: f32, moves: bool) -> bool {
        if !(23. ..277.).contains(&x) || !(24. ..61.).contains(&y) {
            return false;
        }
        if x < 185. || x > 242. {
            if self.input.is_none() {
                self.input = Some(editor::search());
                self.scan(h);
            } else if x > 242. {
                self.scan(h);
            }
        } else {
            self.step(h, x > 214., moves);
        }
        true
    }
    pub fn poll(&mut self, h: HWND, now: f64, moves: bool) -> (bool, bool) {
        let mut changed = false;

        while let Some(rx) = &self.input {
            match rx.try_recv() {
                Ok(SearchEvent::Ready | SearchEvent::Enter) => changed = true,
                Ok(SearchEvent::Text(query)) => {
                    self.session.pending_step = None;
                    self.session.query = query;
                    self.due = Some(now + 0.08);
                    changed = true;
                }
                Ok(SearchEvent::Step(next)) => {
                    self.step(h, next, moves);
                    changed = true;
                }
                Ok(SearchEvent::Cancel) => {
                    self.close(h);
                    return (true, true);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.close(h);
                    return (true, false);
                }
                Err(_) => break,
            }
        }
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(Response::Captured) => {
                    screen::exclude_from_capture(h, false);
                    self.excluded = false;
                }
                Ok(Response::Done(result, rects)) => {
                    self.worker = None;
                    self.session.scanning = false;
                    self.session.monitors = rects;
                    match result {
                        Ok(lines) => {
                            self.session.scanned = true;
                            self.session.lines = lines;
                            self.due = Some(now);
                        }
                        Err(e) => self.session.error = Some(e),
                    }
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.release(h);
                    self.session.scanning = false;
                    self.session.error = Some("failed");
                    changed = true;
                }
                Err(_) => {}
            }
        }
        if self.due.is_some_and(|t| now >= t) {
            self.due = None;
            self.session.rematch();
            if self.session.scanned
                && let Some(next) = self.session.pending_step.take()
            {
                self.step(h, next, moves);
            } else {
                self.show(h);
            }
            changed = true;
        }
        (changed, false)
    }
    pub fn labels(&self) -> (String, &'static str) {
        let s = self.session.state();
        let hint = match s.error {
            Some("noOcr") => "请安装 Windows 语言包中的文字识别",
            Some(_) => "识别失败，点击右侧刷新重试",
            None if s.scanning => "正在识别屏幕文字…",
            None if !s.scanned => "点击输入框，在本机识别所有屏幕",
            None if self.session.query.is_empty() => "输入要查找的文字",
            None if s.count == 0 => "未找到匹配项",
            None => "回车下一处   ·   Shift + 回车上一处",
        };
        (
            s.current
                .map_or_else(String::new, |i| format!("{}/{}", i + 1, s.count)),
            hint,
        )
    }
}

#[test]
fn local_ocr_on_generated_bitmap() {
    use windows::{Win32::Graphics::Gdi::*, core::w};
    let image = screen::grab(900, 132, |dc| unsafe {
        let f = CreateFontW(
            -64,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, f.into());
        let _ = PatBlt(dc, 0, 0, 900, 132, WHITENESS);
        let ok = TextOutW(
            dc,
            30,
            25,
            &"Island Motion 2026".encode_utf16().collect::<Vec<_>>(),
        )
        .as_bool();
        SelectObject(dc, old);
        let _ = DeleteObject(f.into());
        ok
    })
    .unwrap();
    let shots = [Shot {
        image,
        rect: RECT {
            left: -960,
            top: 60,
            right: -60,
            bottom: 192,
        },
    }];
    let lines = ocr::read(&shots, &AtomicBool::new(false)).unwrap();
    let found = text::find(&lines, "2026");
    assert_eq!(found.len(), 1);
    assert!(found[0].rect.x < 0. && found[0].rect.y > 60.);
    assert!(matches!(
        ocr::read(&shots, &AtomicBool::new(true)),
        Err("cancelled")
    ));
}

#[cfg(test)]
mod tests {
    use super::text::{Rect, Word};
    use super::*;

    fn session(words: &[&str]) -> Session {
        let line = Line {
            monitor: 0,
            words: words
                .iter()
                .enumerate()
                .map(|(i, w)| Word {
                    text: w.to_string(),
                    rect: Rect {
                        x: i as f64 * 100.0,
                        y: 0.0,
                        w: 80.0,
                        h: 20.0,
                    },
                })
                .collect(),
        };
        let mut s = Session {
            lines: vec![line],
            query: "go".into(),
            ..Default::default()
        };
        s.rematch();
        s
    }

    #[test]
    fn enter_during_scan_is_cancelled_by_new_input() {
        let mut search = Search::default();
        search.session.scanning = true;
        search.session.query = "go".into();
        search.step(HWND::default(), false, false);
        assert_eq!(search.session.pending_step, Some(false));
        let (tx, rx) = mpsc::channel();
        search.input = Some(rx);
        tx.send(SearchEvent::Text("gone".into())).unwrap();
        search.poll(HWND::default(), 1., false);
        assert_eq!(search.session.pending_step, None);
    }
    #[test]
    fn the_first_enter_goes_to_the_first_match() {
        let mut s = session(&["go", "stop", "go", "go"]);
        assert_eq!(s.step(true).map(|f| f.rect.x), Some(0.0));
        assert_eq!(s.step(true).map(|f| f.rect.x), Some(200.0));
        assert_eq!(s.step(true).map(|f| f.rect.x), Some(300.0));
        // Wraps around.
        assert_eq!(s.step(true).map(|f| f.rect.x), Some(0.0));
        assert_eq!(s.step(false).map(|f| f.rect.x), Some(300.0));
    }

    #[test]
    fn shift_enter_first_goes_to_the_last_match() {
        let mut s = session(&["go", "go", "go"]);
        assert_eq!(s.step(false).map(|f| f.rect.x), Some(200.0));
    }

    #[test]
    fn typing_starts_over() {
        let mut s = session(&["go", "go"]);
        s.step(true);
        s.step(true);
        s.rematch();
        assert_eq!(s.current, 0);
        assert_eq!(s.step(true).map(|f| f.rect.x), Some(0.0));
    }

    #[test]
    fn nothing_to_step_through() {
        let mut s = session(&["stop"]);
        assert_eq!(s.step(true), None);
        assert_eq!(s.state().current, None);
    }

    #[test]
    fn ending_the_search_drops_what_was_read() {
        let mut s = session(&["go"]);
        s.scanned = true;
        let before = s.generation;
        s.reset();
        assert!(s.lines.is_empty() && s.matches.is_empty() && !s.scanned);
        assert_ne!(s.generation, before);
    }

    #[test]
    fn marks_are_grouped_by_monitor() {
        let mut s = session(&["go", "go"]);
        let other = Line {
            monitor: 1,
            ..s.lines[0].clone()
        };
        s.lines.push(other);
        s.monitors = vec![
            RECT {
                right: 1920,
                bottom: 1080,
                ..Default::default()
            };
            2
        ];
        s.rematch();
        let groups = s.marks();
        assert_eq!(
            groups
                .iter()
                .map(|g| (g.monitor, g.marks.len()))
                .collect::<Vec<_>>(),
            [(0, 2), (1, 2)]
        );
        assert!(groups[0].marks[0].current && !groups[1].marks[0].current);
    }
}
