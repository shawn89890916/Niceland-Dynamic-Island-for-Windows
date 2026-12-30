use std::{
    io::{BufRead, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc::*,
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct State {
    pub active: bool,
    pub running: bool,
    pub seconds: f64,
    pub lap: Option<f64>,
    pub total: u32,
}
pub const PRESETS: [(&str, &str); 6] = [
    ("10 秒 · 体验", "count:10"),
    ("1 分钟", "count:60"),
    ("3 分钟", "count:180"),
    ("5 分钟", "count:300"),
    ("15 分钟", "count:900"),
    ("25 分钟", "count:1500"),
];
pub fn custom(input: &str, now: chrono::NaiveTime) -> Option<u32> {
    use chrono::Timelike;
    let raw = input.trim();
    if let Some((h, m)) = raw.split_once(':') {
        if m.len() != 2 || h.len() > 2 {
            return None;
        }
        let end = chrono::NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)?;
        let delta =
            (end.num_seconds_from_midnight() + 86400 - now.num_seconds_from_midnight()) % 86400;
        return Some(if delta == 0 { 86400 } else { delta });
    }
    let minutes = raw.parse::<u32>().ok()?;
    (1..=1440).contains(&minutes).then(|| minutes * 60)
}
#[test]
fn custom_timer_editor_roundtrip() {
    let result = crate::editor::open(crate::motion::Mode::Timer, "125".to_string())
        .recv_timeout(Duration::from_secs(4))
        .unwrap();
    assert_eq!(result.as_deref(), Some("7500"));
    let mut state = State::default();
    state.step(0., "count:7500");
    state.step(0.5, "pause");
    assert_eq!(state.seconds, 7499.5);
    assert!(!state.running);
}
#[test]
fn deadline_across_midnight() {
    let now = chrono::NaiveTime::from_hms_opt(23, 58, 30).unwrap();
    for (input, expected) in [
        ("00:02", Some(210)),
        ("120", Some(7200)),
        ("24:01", None),
        ("0", None),
        ("1441", None),
        ("13:60", None),
    ] {
        assert_eq!(custom(input, now), expected);
    }
}
fn duration(cmd: &str) -> Option<u32> {
    cmd.strip_prefix("count:")?
        .parse::<u32>()
        .ok()
        .filter(|v| (1..=86400).contains(v))
}
impl State {
    pub fn expired(self) -> bool {
        self.active && self.total > 0 && self.seconds == 0.
    }

    fn step(&mut self, dt: f64, command: &str) {
        if self.running {
            if self.total == 0 {
                self.seconds += dt;
            } else {
                self.seconds = (self.seconds - dt).max(0.);
                self.running = self.seconds > 0.;
            }
        }
        if let Some(total) = duration(command) {
            *self = Self {
                active: true,
                running: true,
                total,
                seconds: f64::from(total),
                lap: None,
            };
            return;
        }
        match command {
            "pause" if self.expired() => {
                self.seconds = f64::from(self.total);
                self.running = true;
            }
            "lap" if self.total > 0 => *self = Self::default(),
            "start" => {
                *self = Self {
                    active: true,
                    running: true,
                    ..Self::default()
                }
            }
            "pause" if self.active => self.running = !self.running,
            "lap" if self.running => self.lap = Some(self.seconds),
            "lap" | "stop" => *self = Self::default(),
            _ => {}
        }
    }
}
pub fn process() {
    let mut state = State::default();
    let mut time = Instant::now();
    let mut out = std::io::stdout().lock();
    for (seq, line) in std::io::stdin()
        .lock()
        .lines()
        .map_while(Result::ok)
        .enumerate()
    {
        let Some(command) = line.strip_prefix(&format!("v2 {seq} ")) else {
            break;
        };
        let now = Instant::now();
        state.step((now - time).as_secs_f64(), command);
        time = now;
        if writeln!(
            out,
            "v2 {seq} {} {} {} {} {}",
            state.total,
            state.active as u8,
            state.running as u8,
            state.seconds,
            state.lap.unwrap_or(-1.)
        )
        .and_then(|_| out.flush())
        .is_err()
        {
            break;
        }
    }
}
fn decode(line: &str, seq: usize) -> Option<State> {
    let mut fields = line.split_whitespace();
    if fields.next()? != "v2" || fields.next()?.parse::<usize>().ok()? != seq {
        return None;
    }
    let total = fields.next()?.parse::<u32>().ok()?;
    let flag = |v: &str| match v {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    let active = flag(fields.next()?)?;
    let running = flag(fields.next()?)?;
    let seconds = fields.next()?.parse::<f64>().ok()?;
    let lap = fields.next()?.parse::<f64>().ok()?;
    if fields.next().is_some()
        || total > 86400
        || (!active && (running || total > 0 || seconds != 0.))
        || (total > 0 && (seconds > total as f64 || running && seconds == 0. || lap != -1.))
        || (lap != -1. && (lap < 0. || lap > seconds))
    {
        return None;
    }
    (seconds.is_finite() && seconds >= 0. && lap.is_finite()).then_some(State {
        total,
        active,
        running,
        seconds,
        lap: (lap >= 0.).then_some(lap),
    })
}
pub fn spawn(exe: std::path::PathBuf) -> (SyncSender<String>, Receiver<State>) {
    let (tx, rx) = sync_channel::<String>(16);
    let (update, states) = channel();
    thread::spawn(move || {
        while let Ok(mut command) = rx.recv() {
            if command != "start" && duration(&command).is_none() {
                continue;
            }
            let Ok(mut child) = Command::new(&exe)
                .arg("--timer-plugin")
                .creation_flags(0x08000000)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                let _ = update.send(State::default());
                continue;
            };
            let mut input = child.stdin.take().unwrap();
            let output = child.stdout.take().unwrap();
            let (send, reply) = sync_channel(1);
            thread::spawn(move || {
                let mut reader = std::io::BufReader::new(output);
                for seq in 0usize.. {
                    use std::io::Read;
                    let mut line = String::new();
                    if reader.by_ref().take(128).read_line(&mut line).is_err()
                        || !line.ends_with('\n')
                    {
                        break;
                    }
                    let Some(state) = decode(&line, seq) else {
                        break;
                    };
                    if send.send(state).is_err() {
                        break;
                    }
                }
            });
            let mut last = Instant::now();
            let mut state = State::default();
            let mut local = false;
            for seq in 0usize.. {
                #[cfg(test)]
                if command == "test-disconnect" {
                    let _ = child.kill();
                    let _ = child.wait();
                    command = "read".into();
                }
                // After a failed reply the pipe is discarded for this session.
                // One outstanding request per process keeps late replies isolated.
                let snapshot = if !local && writeln!(input, "v2 {seq} {command}").is_ok() {
                    reply.recv_timeout(Duration::from_millis(500)).ok()
                } else {
                    None
                };
                let now = Instant::now();
                if let Some(received) = snapshot {
                    state = received;
                } else {
                    if !local {
                        let _ = child.kill();
                        local = true;
                    }
                    state.step((now - last).as_secs_f64(), &command);
                }
                last = now;
                if !state.active || update.send(state).is_err() {
                    break;
                }
                let wait = if state.running && state.total > 0 {
                    Duration::from_secs_f64(state.seconds.clamp(0.015, 0.25))
                } else {
                    Duration::from_millis(250)
                };
                command = match rx.recv_timeout(wait) {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => "read".into(),
                    Err(_) => break,
                };
            }
            drop(input);
            let _ = child.kill();
            let _ = child.wait();
            let _ = update.send(State::default());
        }
    });
    (tx, states)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn countdown_pause_expire_repeat_clear() {
        let mut s = State::default();
        s.step(0., "count:60");
        s.step(10., "pause");
        s.step(3600., "read");
        assert_eq!(s.seconds, 50.);
        s.step(0., "pause");
        s.step(700., "read");
        assert!(s.expired() && !s.running);
        s.step(1., "pause");
        assert_eq!(s.seconds, 60.);
        assert!(s.running);
        s.step(0., "lap");
        assert_eq!(s, State::default());
    }
    #[test]
    fn timer_protocol() {
        let mut s = State::default();
        s.step(5., "start");
        s.step(2., "lap");
        s.step(1., "pause");
        s.step(9., "read");
        assert_eq!(s.seconds, 3.);
        assert_eq!(s.lap, Some(2.));
        s.step(0., "lap");
        assert!(!s.active);
        assert!(decode("v2 0 0 1 1 NaN -1", 0).is_none());
        assert!(decode("v2 0 0 1 1 0 -1", 1).is_none());
        assert!(decode("v2 0 5 1 1 6 -1", 0).is_none());
        assert!(decode("v2 0 5 1 1 4 -1", 0).is_some());
    }
}
#[cfg(test)]
#[test]
#[ignore = "requires release binary"]
fn plugin_roundtrip() {
    let (cmd, rx) = spawn(
        std::env::current_dir()
            .unwrap()
            .join("target/release/IslandMotion.exe"),
    );
    let read = || rx.recv_timeout(Duration::from_secs(4)).unwrap();
    cmd.send("start".into()).unwrap();
    assert!(read().running);
    std::thread::sleep(Duration::from_millis(34));
    cmd.send("lap".into()).unwrap();
    let lap = read().lap.unwrap();
    assert!(lap > 0.);
    cmd.send("pause".into()).unwrap();
    let t = read();
    assert!(!t.running);
    assert_eq!(read(), t);
    cmd.send("stop".into()).unwrap();
    assert_eq!(read(), State::default());
    cmd.send("count:1".into()).unwrap();
    assert_eq!(read().total, 1);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !read().expired() {
        assert!(Instant::now() < deadline);
    }
    cmd.send("count:300".into()).unwrap();
    assert_eq!(read().total, 300);
    cmd.send("test-disconnect".into()).unwrap();
    let restored = read();
    assert!(restored.running && restored.total == 300 && restored.seconds > 295.);
    cmd.send("pause".into()).unwrap();
    assert!(!read().running);
    cmd.send("lap".into()).unwrap();
    assert_eq!(read(), State::default());
}
