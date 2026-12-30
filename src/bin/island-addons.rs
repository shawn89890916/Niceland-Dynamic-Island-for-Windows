use chrono::{Datelike, Local, Timelike, Utc};
fn main() {
    let now = Local::now();
    let (title, body) = match std::env::args().nth(1).as_deref() {
        Some("clock") => {
            let utc = Utc::now();
            (
                format!(
                    "东京 {:02}:{:02}    新加坡 {:02}:{:02}",
                    (utc.hour() + 9) % 24,
                    utc.minute(),
                    (utc.hour() + 8) % 24,
                    utc.minute()
                ),
                format!(
                    "UTC {}    本地 {}",
                    utc.format("%H:%M"),
                    now.format("%H:%M")
                ),
            )
        }
        Some("year") => {
            let total = if now.date_naive().leap_year() {
                366
            } else {
                365
            };
            (
                format!(
                    "{} 年已过 {:.1}%",
                    now.year(),
                    100. * (now.ordinal0() as f64
                        + now.num_seconds_from_midnight() as f64 / 86400.)
                        / total as f64
                ),
                format!(
                    "今天是第 {} 天，明天起还剩 {} 天",
                    now.ordinal(),
                    total - now.ordinal()
                ),
            )
        }
        Some("uptime") => {
            let t = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 60000;
            (
                format!(
                    "已运行 {} 天 {} 小时 {} 分钟",
                    t / 1440,
                    t / 60 % 24,
                    t % 60
                ),
                "自上次系统启动以来".to_owned(),
            )
        }
        Some("week") => (
            format!(
                "第 {} 周 · 星期{}",
                now.iso_week().week(),
                ["一", "二", "三", "四", "五", "六", "日"]
                    [now.weekday().num_days_from_monday() as usize]
            ),
            format!(
                "{}  —  {}",
                (now - chrono::Duration::days(now.weekday().num_days_from_monday() as i64))
                    .format("%m 月 %d 日"),
                (now + chrono::Duration::days(6 - now.weekday().num_days_from_monday() as i64))
                    .format("%m 月 %d 日")
            ),
        ),
        _ => return,
    };
    println!("{}", serde_json::json!({"title":title,"body":body}));
}
