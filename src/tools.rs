//! User-controlled local activities. Focus uses elapsed time, never frame count.
use crate::{model::*, options::*};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Power::*;

pub const BAT: usize = 8;
pub const FOCUS: usize = 9;
pub const FILES: usize = 10;
pub const TOOL_PAGES: [Page; 3] = [Page::Battery, Page::Focus, Page::Shelf];
pub const LABELS: [&str; 3] = ["Battery", "Focus", "Drop Shelf"];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub power: u8,
    pub low: u8,
    pub work: u8,
    pub rest: u8,
    pub automatic: bool,
    pub sound: bool,
    pub limit: u8,
    pub release: bool,
    pub alerts: bool,
    pub airpods: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            power: 1,
            low: 20,
            work: 25,
            rest: 5,
            automatic: false,
            sound: false,
            limit: 12,
            release: false,
            alerts: true,
            airpods: true,
        }
    }
}
impl Config {
    pub fn encode(self) -> String {
        format!(
            "tools={},{},{},{},{},{},{},{},{},{}\n",
            self.power,
            self.low,
            self.work,
            self.rest,
            self.automatic as u8,
            self.sound as u8,
            self.limit,
            self.release as u8,
            self.alerts as u8,
            self.airpods as u8
        )
    }
    pub fn read(&mut self, value: &str) {
        let Ok(v) = value
            .split(',')
            .map(str::parse::<u8>)
            .collect::<Result<Vec<_>, _>>()
        else {
            return;
        };
        if let [
            power,
            low,
            work,
            rest,
            auto,
            sound,
            limit,
            release,
            alerts,
            ref extra @ ..,
        ] = v[..]
        {
            self.airpods = extra.first().is_none_or(|&n| n != 0);
            self.power = power.min(2);
            self.low = low.clamp(5, 50);
            self.work = work.clamp(1, 120);
            self.rest = rest.clamp(1, 60);
            self.automatic = auto != 0;
            self.sound = sound != 0;
            self.limit = limit.min(48);
            self.release = release != 0;
            self.alerts = alerts != 0;
        }
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Power {
    pub percent: Option<u8>,
    pub ac: Option<bool>,
    pub charging: bool,
    pub remaining: Option<u32>,
    pub saver: bool,
}
impl Power {
    pub fn read() -> Self {
        let mut s = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
            return Self::default();
        }
        let battery = s.BatteryFlag != 255 && s.BatteryFlag & 128 == 0;
        Self {
            percent: (battery && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent),
            ac: (s.ACLineStatus <= 1).then_some(s.ACLineStatus == 1),
            charging: battery && s.BatteryFlag & 8 != 0,
            saver: s.SystemStatusFlag == 1,
            remaining: (battery && s.BatteryLifeTime != u32::MAX && s.ACLineStatus == 0)
                .then_some(s.BatteryLifeTime),
        }
    }
    pub fn label(self, low: u8) -> &'static str {
        if self.charging {
            "Charging"
        } else if self.percent == Some(100) && self.ac == Some(true) {
            "Fully charged"
        } else if self.ac == Some(true) {
            "Plugged in"
        } else if self.percent.is_some_and(|v| v <= low) {
            "Low battery"
        } else if self.percent.is_some() {
            "On battery"
        } else {
            "Power status"
        }
    }
    pub fn alert(self, b: Self, low: u8) -> bool {
        self.ac != b.ac
            || self.charging != b.charging
            || (self.percent != Some(100) && b.percent == Some(100))
            || (self.percent.is_some_and(|n| n > low)
                && b.percent.is_some_and(|n| n <= low)
                && b.ac != Some(true))
    }
    pub fn level(self) -> String {
        self.percent.map_or_else(
            || {
                if self.ac == Some(true) {
                    "AC".into()
                } else {
                    "—".into()
                }
            },
            |p| format!("{p}%"),
        )
    }
}
#[derive(Default)]
pub struct Timer {
    pub rest: bool,
    pub running: Option<Instant>,
    pub paused: Option<Duration>,
    pub total: u64,
    pub rounds: u32,
    pub finished: bool,
}
impl Timer {
    pub fn active(&self) -> bool {
        self.running.is_some() || self.paused.is_some() || self.finished
    }
    pub fn duration(&self, c: Config) -> Duration {
        Duration::from_secs(
            60 * if self.rest {
                c.rest as u64
            } else {
                c.work as u64
            },
        )
    }
    pub fn left(&self, c: Config, now: Instant) -> Duration {
        self.running
            .map(|d| d.saturating_duration_since(now))
            .or(self.paused)
            .unwrap_or_else(|| self.duration(c))
    }
    pub fn seconds(&self, c: Config, now: Instant) -> u64 {
        self.left(c, now).as_millis().div_ceil(1000) as u64
    }
    pub fn action(&mut self, n: u8, c: Config, now: Instant) {
        match n {
            0 => {
                let left = self.left(c, now);
                self.finished = false;
                if self.running.take().is_some() {
                    self.paused = Some(left)
                } else {
                    if self.total == 0 {
                        self.total = left.as_secs()
                    }
                    self.paused = None;
                    self.running = Some(now + left);
                }
            }
            1 => {
                *self = Self {
                    rounds: self.rounds,
                    ..Default::default()
                };
            }
            2 => {
                self.rest = !self.rest;
                self.paused = None;
                self.running = None;
                self.total = 0;
                self.finished = false;
            }
            3 => {
                let now_left = self.left(c, now);
                if now_left.as_secs() < 4 * 3600 {
                    self.total = self.total.max(now_left.as_secs()) + 300;
                    if let Some(t) = &mut self.running {
                        *t += Duration::from_secs(300)
                    } else {
                        self.paused = Some(now_left + Duration::from_secs(300))
                    }
                }
            }
            _ => {}
        }
    }
    pub fn tick(&mut self, c: Config, now: Instant) -> bool {
        let Some(end) = self.running else {
            return false;
        };
        if now < end {
            return false;
        }
        if !self.rest {
            self.rounds += 1
        }
        self.action(2, c, now);
        if c.automatic {
            self.action(0, c, now)
        } else {
            self.finished = true;
        }
        true
    }
    pub fn label(&self) -> &'static str {
        if self.finished {
            if self.rest {
                "Focus complete"
            } else {
                "Break over"
            }
        } else if self.paused.is_some() {
            "Paused"
        } else if self.rest {
            "Break"
        } else {
            "Focus"
        }
    }
}
pub fn clock(s: u64) -> String {
    format!("{:02}:{:02}", s / 60, s % 60)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Timer(u8),
    Section(usize),
    Setting(usize, i8),
    Open(usize),
    File(usize),
    Forget(usize),
    Browse(i8),
    BatteryPage(i8),
    SelectBattery(usize),
    Clear,
}
#[derive(Default)]
pub struct Activities {
    pub section: usize,
    pub timer: Timer,
    pub shelf: crate::drop_shelf::Shelf,
    pub power: Power,
    pub batteries: crate::batteries::Batteries,
    pub sample: Option<Instant>,
    pub second: Option<u64>,
    pub alert_until: Option<Instant>,
}
impl Model {
    pub fn tool_live(&self, id: usize) -> bool {
        let cfg = self.prefs.options.tools;
        match id {
            BAT => cfg.power != 0 && (self.tools.alert_until.is_some() || cfg.power == 2),
            FOCUS => self.tools.timer.active(),
            FILES => cfg.limit != 0 && !self.tools.shelf.files.is_empty(),
            _ => false,
        }
    }
    pub fn live_tools(&self) -> impl Iterator<Item = usize> + '_ {
        [BAT, FOCUS, FILES]
            .into_iter()
            .filter(|&id| self.prefs.options.visible[id - 3] && self.tool_live(id))
    }
    pub fn tool_settings(&mut self, row: usize, dir: i8) {
        let opts = &mut self.prefs.options;
        let cfg = &mut opts.tools;
        let adjust =
            |v: u8, lo: u8, hi: u8, by: i8| v.saturating_add_signed(dir * by).clamp(lo, hi);
        let id = BAT + self.tools.section;
        match (id, row) {
            (_, 0) => {
                let choices = [Mode::Off, Mode::Badge, Mode::Full];
                let i = choices
                    .iter()
                    .position(|v| *v == opts.layouts[id])
                    .unwrap_or(0);
                opts.layouts[id] = choices[(i as i8 + dir).rem_euclid(3) as usize];
            }
            (BAT, 1) => cfg.power = (cfg.power as i8 + dir).rem_euclid(3) as u8,
            (BAT, 2) => cfg.low = adjust(cfg.low, 5, 50, 5),
            (BAT, 3) => cfg.alerts = !cfg.alerts,
            (BAT, 4) => cfg.airpods = !cfg.airpods,
            (FOCUS, 1) => cfg.work = adjust(cfg.work, 1, 120, 1),
            (FOCUS, 2) => cfg.rest = adjust(cfg.rest, 1, 60, 1),
            (FOCUS, 3) => cfg.automatic = !cfg.automatic,
            (FOCUS, 4) => cfg.sound = !cfg.sound,
            (FILES, 1) => {
                let sizes = [0, 3, 6, 12, 24, 48];
                let i = sizes.iter().position(|&v| v == cfg.limit).unwrap_or(0);
                cfg.limit = sizes[(i as i8 + dir).rem_euclid(6) as usize];
            }
            (FILES, 2) => cfg.release = !cfg.release,
            _ => {}
        }
    }
}
#[test]
fn phases_and_pauses() {
    let now = Instant::now();
    let c = Config::default();
    let mut t = Timer::default();
    t.action(0, c, now);
    t.action(0, c, now + Duration::from_secs(20));
    assert_eq!(t.seconds(c, now + Duration::from_secs(50)), 1480);
    t.action(0, c, now + Duration::from_secs(50));
    assert!(!t.tick(c, now + Duration::from_secs(1529)));
    assert!(t.tick(c, now + Duration::from_secs(1530)));
    assert!(t.rest && t.finished);
    assert_eq!(t.rounds, 1);
    assert_eq!(t.seconds(c, now), 300);
    assert!(!t.tick(c, now + Duration::from_secs(1532)));
    t.action(0, c, now);
    assert!(t.tick(
        Config {
            automatic: true,
            ..c
        },
        now + Duration::from_secs(301)
    ));
    assert!(!t.rest && t.running.is_some());
}
#[test]
fn power_crossing_and_steady_state() {
    let mut p = Power {
        ac: Some(false),
        percent: Some(21),
        ..Default::default()
    };
    let q = Power {
        percent: Some(20),
        ..p
    };
    assert!(p.alert(q, 20));
    p = q;
    assert!(!p.alert(q, 20));
    assert!(!Power::default().alert(Default::default(), 20));
    assert!(p.alert(
        Power {
            charging: true,
            ac: Some(true),
            ..p
        },
        20
    ));
}
#[test]
#[ignore = "reads system power without changing it"]
fn live_power() {
    println!("Power status {:?}", Power::read());
}
#[test]
fn migrating_page_visibility_and_tool_choices() {
    let mut p = Options::default();
    p.load("page_visibility=10011");
    p.load("page_order=3,2,1,0,4");
    assert_eq!(p.order, [3, 2, 1, 0, 4, 5, 6, 7]);
    assert_eq!(
        p.visible,
        [true, false, false, true, true, true, true, true]
    );
    p.tools.low = 15;
    p.tools.work = 47;
    p.tools.sound = true;
    p.tools.release = true;
    p.layouts[FILES] = Mode::Full;
    let mut copy = Options::default();
    for line in p.save().lines() {
        copy.load(line);
    }
    assert_eq!(copy, p);
}
#[test]
fn focus_and_shelf_share_the_top() {
    let mut m = Model::new(Preferences::default());
    m.media = Some(crate::fixtures::sample());
    m.tools
        .timer
        .action(0, m.prefs.options.tools, Instant::now());
    m.tools.shelf.add(vec!["File.txt".into()], 12);
    let pair = m.sides();
    assert_eq!(pair[0].id, FOCUS);
    assert_eq!(pair[1].id, FILES);
    m.reveal(Instant::now());
    m.peek(FILES);
    assert_eq!(m.page, Page::Shelf);
    let at = m.origin.unwrap();
    assert!(at.center > 0.);
    m.close();
    assert_eq!(m.sides(), pair);
    m.peek(FOCUS);
    assert!(m.origin.unwrap().center < 0.);
    m.close();
    assert_eq!(m.activity(), Page::Player);
}
#[test]
fn legacy_power_settings_and_airpods_option() {
    let mut c = Config::default();
    c.read("2,35,45,10,1,1,6,1,0");
    assert!(c.airpods && !c.alerts && c.power == 2 && c.low == 35);
    c.airpods = false;
    let mut copy = Config::default();
    copy.read(c.encode().trim().strip_prefix("tools=").unwrap());
    assert_eq!(c, copy);
}
