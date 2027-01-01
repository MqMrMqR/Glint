use crate::{
    graphics::{Align::*, Canvas, Font::*, GRAY, WHITE},
    model::*,
};
use windows::core::Result;
pub const MUSIC: usize = 0;
pub const LYRICS: usize = 1;
pub const CALL: usize = 2;
pub const ALERT: usize = 3;
pub const SOUND: usize = 4;
pub const COPY: usize = 5;
pub const PASTE: usize = 6;
pub const SHOT: usize = 7;
pub const PAGE_IDS: [Page; 8] = [
    Page::Player,
    Page::Lyrics,
    Page::Discord,
    Page::Inbox,
    Page::Volume,
    Page::Battery,
    Page::Focus,
    Page::Shelf,
];
// Indexed by page ID, independent of the user's scroll order.
pub const CAN_AUTO: [bool; 8] = [false, false, true, false, false, true, true, true];
pub const DEFAULT_AUTO: [bool; 8] = [false, false, true, false, false, true, true, false];
pub const DEFAULT_ORDER: [usize; 8] = [MUSIC, LYRICS, SOUND, CALL, ALERT, 5, 6, 7];
pub const KEYS: [&str; 11] = [
    "music",
    "lyrics",
    "voice",
    "notifications",
    "volume",
    "copy",
    "paste",
    "capture",
    "power",
    "focus",
    "shelf",
];
pub const TITLES: [&str; 8] = [
    "Music",
    "Synced lyrics",
    "Discord voice",
    "Notifications",
    "Volume",
    "Copy",
    "Paste shortcut",
    "Image capture",
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    Off,
    #[default]
    Merge,
    Badge,
    Full,
}
impl Mode {
    pub fn split(self) -> bool {
        matches!(self, Self::Badge | Self::Full)
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Merge => "Merge",
            Self::Badge => "Badge",
            Self::Full => "Full",
        }
    }
    pub fn choices(i: usize) -> &'static [Self] {
        use Mode::*;
        match i {
            MUSIC..=CALL | 8..=10 => &[Off, Badge, Full],
            ALERT => &[Merge, Badge, Full],
            _ => &[Off, Merge, Badge, Full],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub layouts: [Mode; 11],
    pub placement: crate::placement::Placement,
    pub tools: crate::tools::Config,
    pub privacy: bool,
    pub brightness: u8,
    pub pull_strength: u8,
    pub hide_full: bool,
    pub chime: bool,
    pub words: u8,
    pub portraits: bool,
    pub magnet: bool,
    pub client_id: u64,
    pub order: [usize; 8],
    pub visible: [bool; 8],
    pub automatic: [bool; 8],
}
impl Default for Options {
    fn default() -> Self {
        use Mode::*;
        Self {
            placement: Default::default(),
            layouts: [
                Off, Off, Off, Full, Merge, Badge, Badge, Badge, Full, Full, Badge,
            ],
            tools: Default::default(),
            privacy: false,
            brightness: 100,
            pull_strength: 50,
            hide_full: true,
            chime: true,
            words: 1,
            portraits: true,
            magnet: true,
            client_id: crate::oauth::configured(),
            order: DEFAULT_ORDER,
            visible: [true; 8],
            automatic: DEFAULT_AUTO,
        }
    }
}
impl Options {
    pub fn edit_page(&mut self, index: usize, dir: i8) {
        let Some(&id) = self.order.get(index) else {
            return;
        };
        if dir == 0 {
            if !self.visible[id] {
                self.visible[id] = true;
                self.automatic[id] = CAN_AUTO[id];
            } else if self.automatic[id] {
                self.automatic[id] = false;
            } else if self.visible.iter().filter(|v| **v).count() > 1 {
                self.visible[id] = false;
            } else {
                self.automatic[id] = CAN_AUTO[id];
            }
        } else if let Some(to) = index.checked_add_signed(dir as isize).filter(|&v| v < 8) {
            self.order.swap(index, to);
        }
    }
    pub fn load(&mut self, line: &str) {
        let Some((key, value)) = line.split_once('=') else {
            return;
        };
        match key {
            "placement" => self.placement.load(value),
            "tools" => self.tools.read(value),
            "privacy" => self.privacy = value == "true",
            "dot_brightness" => self.brightness = Effect::Dots.parse(value),
            "pull_strength" => self.pull_strength = Effect::Magnetic.parse(value),
            "hide_full" => self.hide_full = value == "true",
            "chime" => self.chime = value == "true",
            "avatars" => self.portraits = value == "true",
            "magnet" => self.magnet = value == "true",
            "client_id" => {
                if let Some(id) = crate::oauth::client_id(value) {
                    self.client_id = id
                }
            }
            "page_order" => {
                let ids: Vec<usize> = value.split(',').filter_map(|n| n.parse().ok()).collect();
                if matches!(ids.len(), 5 | 8) && (0..ids.len()).all(|i| ids.contains(&i)) {
                    self.order = DEFAULT_ORDER;
                    self.order[..ids.len()].copy_from_slice(&ids);
                }
            }
            "page_visibility"
                if matches!(value.len(), 5 | 8)
                    && value.contains('1')
                    && value.bytes().all(|b| b == b'0' || b == b'1') =>
            {
                self.visible = std::array::from_fn(|i| value.as_bytes().get(i) != Some(&b'0'))
            }
            "page_auto" if value.len() == 8 && value.bytes().all(|b| matches!(b, b'0' | b'1')) => {
                self.automatic = std::array::from_fn(|i| CAN_AUTO[i] && value.as_bytes()[i] == b'1')
            }
            "word_style" => self.words = value.parse::<u8>().unwrap_or(1).min(3),
            _ => {
                if let Some(k) = key.strip_prefix("split_")
                    && let Some(i) = KEYS.iter().position(|v| *v == k)
                    && let Some(mode) = Mode::choices(i).iter().find(|m| m.title() == value)
                {
                    self.layouts[i] = *mode;
                }
            }
        }
    }
    pub fn save(self) -> String {
        let mut data = format!(
            "privacy={}\nhide_full={}\nchime={}\nword_style={}\navatars={}\nmagnet={}\ndot_brightness={}\npull_strength={}\nclient_id={}\npage_order={}\npage_visibility={}\npage_auto={}\n",
            self.privacy,
            self.hide_full,
            self.chime,
            self.words,
            self.portraits,
            self.magnet,
            self.brightness,
            self.pull_strength,
            self.client_id,
            self.order.map(|id| id.to_string()).join(","),
            self.visible.map(|v| if v { "1" } else { "0" }).join(""),
            self.automatic.map(|v| if v { "1" } else { "0" }).join("")
        );
        data.push_str(&self.placement.encode());
        data.push_str(&self.tools.encode());
        for (i, mode) in self.layouts.iter().enumerate() {
            data.push_str(&format!("split_{}={}\n", KEYS[i], mode.title()));
        }
        data
    }
}
const RAIL_START: f32 = 106.;
const RAIL_WIDTH: f32 = 127.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Dots,
    Magnetic,
}
impl Effect {
    fn max(self) -> u8 {
        match self {
            Self::Dots => 100,
            Self::Magnetic => 160,
        }
    }
    fn parse(self, s: &str) -> u8 {
        s.parse::<i32>().unwrap_or(100).clamp(10, self.max() as i32) as u8
    }
    pub fn level(self, x: f32) -> u8 {
        let k = ((x - RAIL_START) / RAIL_WIDTH).clamp(0., 1.);
        10 + ((self.max() - 10) as f32 * k).round() as u8
    }
    pub fn set(self, prefs: &mut Options, level: u8) {
        match self {
            Self::Dots => prefs.brightness = level,
            Self::Magnetic => prefs.pull_strength = level,
        }
    }
    fn draw(self, c: &mut Canvas, prefs: Options, y: f32, hot: Action) -> Result<()> {
        let (label, n, on) = match self {
            Self::Dots => ("Brightness", prefs.brightness, prefs.privacy),
            Self::Magnetic => ("Strength", prefs.pull_strength, prefs.magnet),
        };
        let t = (n - 10) as f32 / (self.max() - 10) as f32;
        let x = RAIL_START + RAIL_WIDTH * t;
        let hover = hot == Action::Effect(self);
        c.text(label, [30., y - 11., 67., 22.], 11.4, Medium, GRAY, Start)?;
        c.fill([RAIL_START, y - 2., RAIL_WIDTH, 4.], 2., 0x46464c);
        c.fill(
            [RAIL_START, y - 2., (x - RAIL_START).max(3.), 4.],
            2.,
            if on { 0x3394ff } else { 0x83838b },
        );
        c.circle(x, y, if hover { 8. } else { 6.6 }, WHITE, 1.);
        c.text(
            &format!("{n}%"),
            [245., y - 11., 42., 22.],
            11.6,
            Bold,
            if hover { 0x85c4ff } else { GRAY },
            End,
        )
    }
}
pub fn hit(tab: u8, x: f32, y: f32) -> Option<Action> {
    if (10.0..46.).contains(&y) && (17.0..317.).contains(&x) {
        return Some(Action::Tab([0, 1, 2, 3, 4, 6][((x - 17.) / 51.) as usize]));
    }
    if tab == 0 || y < 48. {
        return None;
    }
    if tab >= 3 {
        return Some(crate::customize::hit(tab, x, y));
    }
    if tab == 1 {
        if (394. ..426.).contains(&y) && (16. ..364.).contains(&x) {
            return Some(Action::ResetPositions);
        }
        if (74.0..394.).contains(&y) && (137.0..357.).contains(&x) {
            let i = ((y - 74.) / 40.) as usize;
            let choices = Mode::choices(i);
            let n = (((x - 137.) / 220. * choices.len() as f32) as usize).min(choices.len() - 1);
            return Some(Action::Mode(i, choices[n]));
        }
    } else if (18.0..362.).contains(&x) && (59.0..411.).contains(&y) {
        let i = ((y - 59.) / 50.) as usize;
        if (RAIL_START - 12. ..RAIL_START + RAIL_WIDTH + 12.).contains(&x) && (y - 59.) % 50. >= 20.
        {
            if i == 1 {
                return Some(Action::Effect(Effect::Dots));
            }
            if i == 4 {
                return Some(Action::Effect(Effect::Magnetic));
            }
        }
        if i < 7 {
            return Some(Action::Option(i));
        }
    }
    Some(Action::None)
}
pub fn settings(c: &mut Canvas, m: &Model, hot: Action) -> Result<()> {
    let tab = m.tab;
    let prefs = m.prefs.options;
    c.fill([17., 12., 305., 32.], 16., 0x1b1b1f);
    for (i, label) in ["General", "Islands", "Behavior", "Pages", "Audio", "Tools"]
        .iter()
        .enumerate()
    {
        let x = 17. + 51. * i as f32;
        let index = if i == 5 { 6 } else { i as u8 };
        let selected = index == tab;
        if selected || hot == Action::Tab(index) {
            c.fill(
                [x + 1., 14., 48., 28.],
                14.,
                if selected { 0x414146 } else { 0x29292e },
            );
        }
        c.text(
            label,
            [x, 11., 50., 32.],
            10.25,
            Bold,
            if selected { WHITE } else { 0xc1c1c7 },
            Middle,
        )?;
    }
    if tab >= 3 {
        return crate::customize::draw(c, m, hot);
    }
    if tab == 1 {
        c.text(
            "Drag the top edge to move. Drag a side to swap.",
            [24., 46., 340., 25.],
            12.,
            Medium,
            GRAY,
            Start,
        )?;
        for (i, label) in TITLES.iter().enumerate() {
            let y = 74. + 40. * i as f32;
            c.text(label, [21., y, 116., 39.], 13., Bold, WHITE, Start)?;
            let choices = Mode::choices(i);
            c.fill([137., y + 5., 220., 30.], 15., 0x1b1b20);
            let w = 220. / choices.len() as f32;
            for (index, &mode) in choices.iter().enumerate() {
                let x = 137. + w * index as f32;
                let selected = prefs.layouts[i] == mode;
                if selected || hot == Action::Mode(i, mode) {
                    c.fill(
                        [x + 2., y + 7., w - 4., 26.],
                        13.,
                        if selected { 0x404047 } else { 0x303037 },
                    );
                }
                c.text(
                    mode.title(),
                    [x, y, w, 39.],
                    12.,
                    Bold,
                    if selected { WHITE } else { GRAY },
                    Middle,
                )?;
            }
        }
        c.text(
            "Reset positions",
            [13., 394., 354., 26.],
            13.,
            Bold,
            if hot == Action::ResetPositions {
                WHITE
            } else {
                0x83bdff
            },
            Middle,
        )?;
    }
    if tab == 2 {
        c.fill([17., 59., 346., 350.], 20., 0x19191c);
        let rows = [
            (
                "Full screen",
                "While another app fills the screen",
                if prefs.hide_full { "Hide" } else { "Float" },
            ),
            ("Privacy dots", "", if prefs.privacy { "On" } else { "Off" }),
            (
                "Lyric emphasis",
                "Highlight the current word",
                ["Off", "Tint", "Pulse", "Underline"][prefs.words as usize],
            ),
            (
                "Discord avatars",
                "Load profile photos from Discord",
                if prefs.portraits { "On" } else { "Off" },
            ),
            (
                "Magnetic edges",
                "",
                if prefs.magnet { "On" } else { "Off" },
            ),
            (
                "Glint chime",
                "Play a soft sound for new alerts",
                if prefs.chime { "On" } else { "Off" },
            ),
            {
                let (desc, action) = m.quiet.caption();
                if m.access != Access::Listening && m.quiet == crate::quiet::State::Off {
                    ("Windows banners", "Enable notifications first", "General")
                } else {
                    ("Windows banners", desc, action)
                }
            },
        ];
        for (i, (title, caption, value)) in rows.into_iter().enumerate() {
            let y = 59. + i as f32 * 50.;
            if i > 0 {
                c.fill([31., y, 316., 0.6], 0., 0x353539);
            }
            c.text(title, [30., y + 4., 213., 23.], 14., Bold, WHITE, Start)?;
            match i {
                1 => Effect::Dots.draw(c, prefs, y + 34., hot)?,
                4 => Effect::Magnetic.draw(c, prefs, y + 34., hot)?,
                _ => c.text(
                    caption,
                    [30., y + 25., 222., 19.],
                    11.5,
                    Regular,
                    GRAY,
                    Start,
                )?,
            }
            let hover = hot == Action::Option(i);
            if value == "On" || value == "Off" && i != 2 {
                let on = value == "On";
                c.fill(
                    [304., y + 12., 44., 26.],
                    13.,
                    if on {
                        0x30d158
                    } else if hover {
                        0x5c5c64
                    } else {
                        0x3b3b41
                    },
                );
                c.circle(if on { 335. } else { 317. }, y + 25., 10., WHITE, 1.);
            } else {
                c.fill(
                    [255., y + 10., 94., 30.],
                    15.,
                    if hover { 0x384962 } else { 0x202d3e },
                );
                c.text(value, [255., y + 9., 94., 30.], 13., Bold, 0x83c1ff, Middle)?;
            }
        }
    }
    Ok(())
}
#[test]
fn choices_round_trip() {
    let mut a = Options {
        words: 3,
        privacy: true,
        hide_full: true,
        chime: true,
        ..Default::default()
    };
    a.layouts[MUSIC] = Mode::Badge;
    a.layouts[LYRICS] = Mode::Full;
    a.layouts[PASTE] = Mode::Off;
    let mut b = Options::default();
    for line in a.save().lines() {
        b.load(line);
    }
    assert_eq!(a, b);
    assert_eq!(hit(1, 337., 130.), Some(Action::Mode(LYRICS, Mode::Full)));
    assert_eq!(hit(2, 330., 181.), Some(Action::Option(2)));
}
#[test]
fn intensity_controls_are_independent() {
    let mut p = Options::default();
    assert_eq!(hit(2, 158., 143.), Some(Action::Effect(Effect::Dots)));
    assert_eq!(hit(2, 210., 293.), Some(Action::Effect(Effect::Magnetic)));
    assert_eq!(hit(2, 335., 143.), Some(Action::Option(1)));
    assert_eq!(hit(2, 335., 293.), Some(Action::Option(4)));
    assert_eq!(Effect::Dots.level(0.), 10);
    assert_eq!(Effect::Dots.level(333.), 100);
    assert_eq!(Effect::Magnetic.level(333.), 160);
    Effect::Dots.set(&mut p, 36);
    Effect::Magnetic.set(&mut p, 151);
    let mut restored = Options::default();
    for line in p.save().lines() {
        restored.load(line)
    }
    assert_eq!(p, restored);
    restored.load("dot_brightness=-1");
    restored.load("pull_strength=1000");
    assert_eq!((restored.brightness, restored.pull_strength), (10, 160));
}
