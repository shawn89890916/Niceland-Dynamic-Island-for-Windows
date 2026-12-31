use crate::{daily, settings::Snapshot};
use serde::{Deserialize, Serialize};
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub agent_live: bool,
    pub agent_done: bool,
    pub hide_paths: bool,
    pub hide_dates: bool,
    pub wave: bool,
    pub auto_music: bool,
    pub spin: bool,
    pub limit_water: bool,
    pub water_hours: [u8; 2],
    pub snooze: u8,
    pub strike: bool,
    pub thumbnails: bool,
    pub network_first: bool,
    pub details: [bool; 4],
    pub seconds: [u8; 4],
    pub fine: [bool; 2],
    pub notice_secs: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            agent_live: true,
            agent_done: false,
            hide_paths: false,
            hide_dates: false,
            wave: true,
            auto_music: false,
            spin: false,
            limit_water: false,
            water_hours: [15, 39],
            snooze: 10,
            strike: true,
            thumbnails: true,
            network_first: false,
            details: [true; 4],
            seconds: [4; 4],
            fine: [false; 2],
            notice_secs: 2,
        }
    }
}
fn clock(h: u8) -> String {
    format!("{:02}:{:02}", h / 2, h % 2 * 30)
}
#[test]
fn overnight_hours() {
    let p = Options {
        limit_water: true,
        water_hours: [39, 15],
        ..Default::default()
    };
    assert!(p.water_allowed(39) && p.water_allowed(0) && !p.water_allowed(15));
    assert_eq!(clock(39), "19:30");
}
impl Options {
    pub fn water_allowed(&self, slot: u8) -> bool {
        let [start, end] = self.water_hours;
        !self.limit_water
            || if start < end {
                (start..end).contains(&slot)
            } else {
                slot >= start || slot < end
            }
    }
    pub fn load() -> Self {
        let mut p: Self = std::fs::read(daily::root().join("modules.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        p.water_hours = p.water_hours.map(|h| h % 48);
        p.snooze = p.snooze.clamp(1, 60);
        if !(1..=3).contains(&p.notice_secs) {
            p.notice_secs = 2;
        }
        for s in &mut p.seconds {
            *s = (*s).clamp(2, 10);
        }
        p
    }
    pub fn change(&mut self, k: usize) -> std::io::Result<()> {
        let mut next = self.clone();
        let cycle = |v: &mut u8| {
            *v = match *v {
                2 => 4,
                4 => 6,
                6 => 10,
                _ => 2,
            }
        };
        match k {
            58 => next.hide_paths ^= true,
            59 => next.hide_dates ^= true,
            50 => next.auto_music ^= true,
            51 => next.spin ^= true,
            52 => next.limit_water ^= true,
            56..=57 => {
                let slot = &mut next.water_hours[k - 56];
                *slot = (*slot + 47) % 48;
            }
            53..=54 => {
                let slot = &mut next.water_hours[k - 53];
                *slot = (*slot + 1) % 48;
            }
            55 => {
                next.snooze = match next.snooze {
                    5 => 10,
                    10 => 15,
                    15 => 30,
                    _ => 5,
                }
            }
            20 => next.wave ^= true,
            21 => next.strike ^= true,
            22 => next.thumbnails ^= true,
            23 => next.network_first ^= true,
            24 => next.agent_live ^= true,
            25 => next.agent_done ^= true,
            26..=29 => next.details[k - 26] ^= true,
            30..=33 => cycle(&mut next.seconds[k - 30]),
            34..=35 => next.fine[k - 34] ^= true,
            36 => next.notice_secs = next.notice_secs % 3 + 1,
            _ => return Ok(()),
        }
        daily::save("modules.json", &serde_json::to_string_pretty(&next)?)?;
        *self = next;
        Ok(())
    }
    pub fn timeout(&self, source: &str) -> f64 {
        crate::distribution::NAMES
            .iter()
            .position(|&n| n == source)
            .map(|i| self.seconds[i])
            .unwrap_or(self.notice_secs) as f64
    }
}
#[derive(Clone, Default, PartialEq)]
pub struct DailyState {
    pub flags: [bool; 5],
    pub length: u32,
    pub lead: u32,
    pub pace: u32,
}
pub fn name(id: usize) -> (&'static str, usize) {
    if id >= 21 {
        let (s, i, _) = crate::tabs::ITEMS[id - 4];
        (s, i)
    } else if id <= 16 {
        let (s, i, _) = crate::tabs::ITEMS[id];
        (s, i)
    } else {
        [
            ("系统通知", 24),
            ("喝水提醒", 25),
            ("音量", 26),
            ("亮度", 27),
        ][id - 17]
    }
}
pub fn rows(id: usize, s: &Snapshot) -> Vec<(&'static str, usize, Option<bool>, String)> {
    let o = &s.prefs;
    let d = &s.daily;
    let flag = |name, k, b| (name, k, Some(b), String::new());
    let choice = |name, k, val: String| (name, k, None, val);
    match id {
        0 => vec![
            flag("显示实时频谱", 20, o.wave),
            flag("开始播放或切歌时展开", 50, o.auto_music),
            flag("播放时旋转封面", 51, o.spin),
        ],
        1 => vec![flag("倒计时结束时播放提示音", 15, s.extra[1])],
        2 => vec![
            choice("专注时长", 45, format!("{} 分钟", d.length)),
            flag("自动开始休息", 40, d.flags[0]),
            flag("自动开始下一轮专注", 41, d.flags[1]),
            flag("提示音", 42, d.flags[2]),
            flag("阶段结束提醒", 43, d.flags[3]),
        ],
        3 => vec![flag("已完成事项加删除线", 21, o.strike)],
        4 => vec![
            choice("滚动速度", 46, format!("{:.2} ×", d.pace as f32 / 4.)),
            choice("开始前倒计时", 47, format!("{} 秒", d.lead)),
        ],
        5 => vec![flag("记录本次运行的剪贴板历史", 7, s.flags[7])],
        6 => vec![flag("显示文件缩略图", 22, o.thumbnails)],
        7 => vec![
            flag("顶部工具栏", 4, s.flags[4]),
            choice(
                "组件切换方式",
                8,
                if s.delay == 0 {
                    "点击".into()
                } else {
                    format!("悬停 {} 毫秒", s.delay)
                },
            ),
        ],
        8 => vec![flag("跳转到搜索结果时移动指针", 5, s.flags[5])],
        9 => vec![
            flag("持续高负载时提醒", 6, s.flags[6]),
            flag("收起时显示 CPU 副岛", 16, s.extra[2]),
        ],
        10 => vec![flag("启用课前提醒", 44, d.flags[4])],
        11 => vec![flag("优先显示网络状态", 23, o.network_first)],
        12..=15 => {
            let i = id - 12;
            vec![
                flag("显示详细信息", 26 + i, o.details[i]),
                choice("停留时间", 30 + i, format!("{} 秒", o.seconds[i])),
            ]
        }
        16 => vec![
            flag("空闲时在小岛显示正在执行的任务", 24, o.agent_live),
            flag("任务完成时弹出提醒", 25, o.agent_done),
        ],
        17 => vec![
            flag("隐藏系统通知内容", 48, s.masked),
            choice("通知停留时间", 36, format!("{} 秒", o.notice_secs)),
        ],
        18 => vec![
            choice(
                "提醒间隔",
                9,
                if s.water == 0 {
                    "关闭".into()
                } else {
                    format!("{} 分钟", s.water)
                },
            ),
            flag("仅在指定时段提醒", 52, o.limit_water),
            choice("开始时间", 53, clock(o.water_hours[0])),
            choice("结束时间", 54, clock(o.water_hours[1])),
            choice("稍后提醒", 55, format!("{} 分钟", o.snooze)),
        ],
        21 => vec![flag("隐藏文件路径", 58, o.hide_paths)],
        22 => vec![flag("隐藏修改时间", 59, o.hide_dates)],
        19 | 20 => vec![flag(
            "精细滚轮调节 · 每次 2%",
            34 + id - 19,
            o.fine[id - 19],
        )],
        _ => vec![],
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn module_settings_roundtrip() {
        std::fs::create_dir_all(daily::root()).unwrap();
        let mut o = Options::default();
        o.change(20).unwrap();
        o.change(30).unwrap();
        for k in 50..=55 {
            o.change(k).unwrap();
        }
        let saved = Options::load();
        assert!(saved.spin && saved.auto_music && saved.limit_water);
        assert_eq!(saved.water_hours, [16, 40]);
        assert_eq!(saved.snooze, 15);
        for k in 56..=57 {
            o.change(k).unwrap();
        }
        assert_eq!(Options::load().water_hours, [15, 39]);
        assert!(!saved.wave);
        assert_eq!(Options::load().seconds, [6, 4, 4, 4]);
        for id in 0..21 {
            assert!(!rows(id, &Snapshot::default()).is_empty())
        }
    }
}
