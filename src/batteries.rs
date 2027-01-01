//! Presentation state for Battery Island. IDs are session-local and never saved.
use crate::tools::{Config, Power};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Computer,
    Mouse,
    Keyboard,
    Headphones,
    Earbuds,
    Case,
    Controller,
    Device,
}
impl Kind {
    pub fn detect(name: &str, category: &str) -> Self {
        let s = format!("{name} {category}").to_lowercase();
        if s.contains("mouse") || s.contains("trackball") {
            Self::Mouse
        } else if s.contains("keyboard") {
            Self::Keyboard
        } else if s.contains("airpods max") {
            Self::Headphones
        } else if s.contains("airpods") || s.contains("buds") {
            Self::Earbuds
        } else if s.contains("headphone") || s.contains("headset") || s.contains("audio.") {
            Self::Headphones
        } else if s.contains("gamepad") || s.contains("controller") || s.contains("gaming.") {
            Self::Controller
        } else {
            Self::Device
        }
    }
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Computer => "\u{e7f8}",
            Self::Mouse => "\u{e962}",
            Self::Keyboard => "\u{e765}",
            Self::Headphones => "\u{e7f6}",
            Self::Earbuds => "\u{f4c0}",
            Self::Case => "\u{e83f}",
            Self::Controller => "\u{e7fc}",
            Self::Device => "\u{e772}",
        }
    }
}

pub type Id = (u128, u8);
const COMPUTER: Id = (0, 0);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: Id,
    pub name: String,
    pub kind: Kind,
    pub power: Power,
    pub nearby: bool,
}
impl Device {
    pub fn level(&self) -> String {
        if self.nearby {
            format!("≈{}", self.power.level())
        } else {
            self.power.level()
        }
    }
}
pub const ROWS: usize = 3;
#[derive(Default)]
pub struct Batteries {
    pub items: Vec<Device>,
    pub page: usize,
    selected: Option<Id>,
    pub alert: Option<Id>,
    initialized: bool,
}
impl Batteries {
    pub fn active(&self) -> Option<&Device> {
        self.alert
            .or(self.selected)
            .and_then(|id| self.items.iter().find(|d| d.id == id))
            .or_else(|| {
                self.items
                    .iter()
                    .filter(|d| !d.power.charging && d.power.percent.is_some())
                    .min_by_key(|d| d.power.percent)
            })
            .or_else(|| self.items.iter().find(|d| d.power.percent.is_some()))
            .or_else(|| self.items.first())
    }
    pub fn choose(&mut self, i: usize) {
        if let Some(d) = self.items.get(i) {
            self.selected = (self.selected != Some(d.id)).then_some(d.id);
            self.alert = None;
        }
    }
    pub fn is_selected(&self, d: &Device) -> bool {
        self.selected == Some(d.id)
    }
    pub fn pages(&self) -> usize {
        self.items.len().div_ceil(ROWS).max(1)
    }
    pub fn remove_nearby(&mut self) {
        self.items.retain(|d| !d.nearby);
        if self.items.len() == 1 && self.items[0].id == COMPUTER {
            self.items.clear()
        }
        self.page = self.page.min(self.pages() - 1);
        self.selected = self
            .selected
            .filter(|id| self.items.iter().any(|d| d.id == *id));
        self.alert = self
            .alert
            .filter(|id| self.items.iter().any(|d| d.id == *id));
    }
    pub fn computer_alert(&mut self) {
        self.alert = Some(COMPUTER);
    }
    pub fn refresh(&mut self, pc: Power, peripherals: Vec<Device>, cfg: Config) -> bool {
        let mut next = peripherals;
        if pc.percent.is_some() && !next.is_empty() {
            next.insert(
                0,
                Device {
                    id: COMPUTER,
                    name: "This PC".into(),
                    kind: Kind::Computer,
                    power: pc,
                    nearby: false,
                },
            );
        }
        let new_event = self.initialized && cfg.alerts;
        self.initialized = true;
        let event = next
            .iter()
            .filter(|d| d.id != COMPUTER && new_event && d.power.percent.is_some())
            .filter(|d| {
                let old = self.items.iter().find(|old| old.id == d.id);
                match old {
                    Some(old) => old.power.alert(d.power, cfg.low),
                    // Nearby broadcasts can fade in and out, so never alert on their arrival.
                    None => !d.nearby,
                }
            })
            .min_by_key(|d| d.power.percent)
            .map(|d| d.id);
        self.items = next;
        let exists = |id: &Id| self.items.iter().any(|d| &d.id == id);
        self.selected = self.selected.filter(exists);
        self.alert = event.or_else(|| self.alert.filter(exists));
        self.page = self.page.min(self.pages() - 1);
        event.is_some()
    }
}

#[cfg(test)]
pub fn sample() -> Vec<Device> {
    [
        (1, "AirPods Pro", Kind::Earbuds, 81, false),
        (2, "MX Master 3S", Kind::Mouse, 17, false),
        (3, "Magic Keyboard", Kind::Keyboard, 64, true),
    ]
    .into_iter()
    .map(|(id, name, kind, n, charging)| Device {
        id: (id, 0),
        name: name.into(),
        kind,
        power: Power {
            percent: Some(n),
            charging,
            ..Default::default()
        },
        nearby: false,
    })
    .collect()
}
#[test]
fn desktop_selection_alerts_and_removal() {
    let cfg = Config::default();
    let mut list = Batteries::default();
    let pc = Power::default();
    assert!(!list.refresh(pc, sample(), cfg));
    assert_eq!(list.active().unwrap().kind, Kind::Mouse);
    list.choose(2);
    let mut update = sample();
    update[0].power.percent = Some(20);
    assert!(list.refresh(pc, update.clone(), cfg));
    assert_eq!(list.active().unwrap().kind, Kind::Earbuds);
    list.alert = None;
    assert!(!list.refresh(pc, update, cfg));
    assert_eq!(list.active().unwrap().kind, Kind::Keyboard);
    list.refresh(pc, vec![], cfg);
    assert!(list.active().is_none());
    assert!(list.refresh(pc, sample(), cfg));
}
#[test]
fn laptop_paging_and_stable_selection() {
    let mut list = Batteries::default();
    let cfg = Config::default();
    let pc = Power {
        percent: Some(44),
        ..Default::default()
    };
    list.refresh(pc, sample(), cfg);
    assert_eq!(list.pages(), 2);
    list.choose(2);
    list.page = 1;
    let mut update = sample();
    update.remove(0);
    list.refresh(pc, update, cfg);
    assert_eq!(list.page, 0);
    assert_eq!(list.active().unwrap().kind, Kind::Mouse);
    assert_eq!(list.items[0].kind, Kind::Computer);
}
