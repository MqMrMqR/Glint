pub use crate::idle::Idle;
use crate::{
    audio::Volume,
    discord::Voice,
    lyrics::Lyrics,
    media::{Command, Playback, Track},
};
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

pub const LIFETIME: Duration = Duration::from_secs(5);
pub const WIDTH: f32 = 1160.;
pub const HEIGHT: f32 = 462.;
pub const ACTIVITY_HEIGHT: f32 = 192.;
pub const MIN_SIZE: u8 = 75;
pub const MAX_SIZE: u8 = 140;
pub const SIZE_LEFT: f32 = 88.;
pub const SIZE_WIDTH: f32 = 205.;
pub const PLAYER: f32 = 376.;
pub const SCRUB_START: f32 = 64.;
pub const SCRUB_END: f32 = PLAYER - SCRUB_START;
pub const PANEL: f32 = 380.;
pub const TOAST: f32 = 376.;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Notch,
    Island,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub style: Style,
    pub enabled: bool,
    pub hide: bool,
    pub idle: Idle,
    pub lyrics: bool,
    pub discord: bool,
    pub size: u8,
    pub options: crate::options::Options,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            style: Style::Island,
            enabled: true,
            hide: false,
            idle: Idle::default(),
            lyrics: true,
            discord: false,
            size: 100,
            options: Default::default(),
        }
    }
}

impl Preferences {
    fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("Glint")
                .join("preferences.ini"),
        )
    }
    fn parse(data: &str) -> Self {
        let mut prefs = Self::default();
        for line in data.lines().map(str::trim) {
            match line {
                "style=island" => prefs.style = Style::Island,
                "style=notch" => prefs.style = Style::Notch,
                "lyrics=on" => prefs.lyrics = true,
                "lyrics=off" => prefs.lyrics = false,
                "discord=on" => prefs.discord = true,
                _ if line.starts_with("size=") => {
                    if let Ok(n) = line[5..].parse::<u8>() {
                        prefs.size = n.clamp(MIN_SIZE, MAX_SIZE);
                    }
                }
                _ if line.starts_with("idle=") => prefs.idle = Idle::parse(&line[5..]),
                "auto_hide=on" => prefs.hide = true,
                "auto_hide=off" => prefs.hide = false,
                "notifications=off" => prefs.enabled = false,
                "notifications=on" => prefs.enabled = true,
                _ => prefs.options.load(line),
            }
        }
        // A legacy UI-reader preference cannot consent to a new OAuth grant.
        prefs.discord &=
            prefs.options.client_id != 0 && data.lines().any(|l| l == "discord_rpc=true");
        prefs
    }
    pub fn load() -> Option<Self> {
        fs::read_to_string(Self::path()?)
            .ok()
            .map(|s| Self::parse(&s))
    }
    pub fn save(self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| std::io::Error::other("LOCALAPPDATA not set"))?;
        fs::create_dir_all(path.parent().unwrap())?;
        let shape = if self.style == Style::Island {
            "island"
        } else {
            "notch"
        };
        let listen = if self.enabled { "on" } else { "off" };
        let idle = self.idle.label();
        let hide = if self.hide { "on" } else { "off" };
        let lyrics = if self.lyrics { "on" } else { "off" };
        let discord = if self.discord { "on" } else { "off" };
        let size = self.size;
        fs::write(
            path,
            format!(
                "style={shape}\nnotifications={listen}\nauto_hide={hide}\nidle={idle}\nlyrics={lyrics}\ndiscord={discord}\ndiscord_rpc=true\nsize={size}\n{}",
                self.options.save()
            ),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Logo {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub type Key = (u32, i64);
#[derive(Clone)]
pub struct Notice {
    pub key: Option<Key>,
    pub event: Option<Arc<crate::bridge::Event>>,
    pub app: String,
    pub title: String,
    pub body: String,
    pub logo: Option<Arc<Logo>>,
    pub time: String,
}

impl Notice {
    pub fn example(time: String) -> Self {
        Self {
            key: None,
            event: None,
            app: "Glint".into(),
            time,
            logo: None,
            title: "Test notification".into(),
            body: "New alerts will appear here.".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Off,
    Checking,
    Listening,
    Denied,
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Compact,
    Player,
    Lyrics,
    Volume,
    Discord,
    Battery,
    Focus,
    Shelf,
    Hud,
    Inbox,
    Settings,
    Banner,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    None,
    Open,
    Settings,
    Close,
    Select(Style),
    Toggle,
    AutoHide,
    Idle(Idle),
    ToggleLyrics,
    OpenVolume,
    Mute,
    SetVolume(u8),
    ChannelMute(usize),
    ChannelLevel(usize),
    Channel(usize),
    Connect,
    ClockKey(u8),
    Tool(crate::tools::Op),
    Link(bool),
    PasteId,
    Portal,
    Guide,
    PageEdit(usize, i8),
    ResetPages,
    ResetPositions,
    Grip,
    Device(usize),
    AudioList(i8),
    Cycle(i8),
    DefaultAudio,
    Tab(u8),
    Mode(usize, crate::options::Mode),
    Option(usize),
    Side(usize),
    Size(u8),
    Effect(crate::options::Effect),
    Dismiss,
    Transport(Command),
    Inbox,
    Preview,
    Quit,
    Show(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    pub y: f32,
    pub wing: f32,
}

impl Shape {
    pub fn radius(self) -> f32 {
        (self.h * 0.5).min(38. - 10. * self.wing)
    }
    pub fn bottom_radius(self) -> f32 {
        self.radius() - (self.h * 0.12).min(3.) * self.wing
    }
    pub fn left(self) -> f32 {
        (WIDTH - self.w) * 0.5
    }
}

impl Page {
    pub fn expanded(self) -> bool {
        !matches!(self, Self::Compact | Self::Banner | Self::Hud)
    }
    pub fn inline(self) -> bool {
        matches!(
            self,
            Self::Player
                | Self::Volume
                | Self::Discord
                | Self::Lyrics
                | Self::Focus
                | Self::Shelf
                | Self::Battery
        )
    }
}
pub struct TrackChange {
    pub old: Arc<Track>,
    pub direction: f32,
    pub started: Instant,
}
pub struct Model {
    pub local: crate::activity::Activities,
    pub reduced_motion: bool,
    pub origin: Option<crate::motion::Origin>,
    pub tab: u8,
    pub tools: crate::tools::Activities,
    pub pulls: [crate::magnet::Pull; 3],
    pub pull_exit: Option<Instant>,
    pub setup_message: &'static str,
    pub devices: crate::audio::Mixer,
    pub device_start: usize,
    pub quiet: crate::quiet::State,
    pub reveal_until: Option<Instant>,
    pub flash: Option<(usize, Instant)>,
    pub replaced: Option<(Notice, Instant)>,
    pub privacy: [bool; 2],
    pub fullscreen: bool,
    pub faces: Vec<crate::discord::Face>,
    pub volume: Option<Volume>,
    pub volume_flash: Option<Instant>,
    pub levels: [f32; 6],
    pub voice: Voice,
    pub clock_edit: crate::voice_clock::Edit,
    pub lyrics: Lyrics,
    pub change: Option<TrackChange>,
    pub press: Option<(Command, Instant)>,
    pub direction: f32,
    pub prefs: Preferences,
    pub media: Option<Playback>,
    pub scrub: Option<u16>,
    pub page: Page,
    pub selection: Option<Page>,
    pub access: Access,
    pub recent: VecDeque<Notice>,
    pub active: Option<Notice>,
    pub leaving: Option<Notice>,
    pub remaining: Duration,
    pub(crate) pending: VecDeque<Notice>,
}

impl Model {
    pub fn new(prefs: Preferences) -> Self {
        Self {
            prefs,
            local: Default::default(),
            reduced_motion: false,
            origin: None,
            tab: 0,
            tools: Default::default(),
            pulls: Default::default(),
            pull_exit: None,
            setup_message: "",
            devices: Default::default(),
            device_start: 0,
            quiet: Default::default(),
            reveal_until: None,
            flash: None,
            replaced: None,
            privacy: [false; 2],
            fullscreen: false,
            faces: vec![],
            direction: 0.,
            volume: None,
            volume_flash: None,
            levels: [0.; 6],
            voice: Voice::default(),
            clock_edit: Default::default(),
            lyrics: Lyrics::default(),
            change: None,
            press: None,
            media: None,
            scrub: None,
            page: Page::Compact,
            selection: None,
            access: if prefs.enabled {
                Access::Checking
            } else {
                Access::Off
            },
            recent: VecDeque::new(),
            active: None,
            leaving: None,
            remaining: LIFETIME,
            pending: VecDeque::new(),
        }
    }
    pub fn point(&self, x: f32, y: f32) -> (f32, f32) {
        let zoom = self.zoom();
        (
            (x - WIDTH / 2.) / zoom + WIDTH / 2. - crate::motion::center(self),
            y / zoom,
        )
    }
    pub fn zoom(&self) -> f32 {
        if self.page == Page::Settings {
            1.
        } else {
            self.prefs.size as f32 / 100.
        }
    }
    pub fn size_at(&self, x: f32) -> u8 {
        let t = ((x - self.shape().left() - SIZE_LEFT) / SIZE_WIDTH).clamp(0., 1.);
        MIN_SIZE + (t * (MAX_SIZE - MIN_SIZE) as f32).round() as u8
    }
    pub fn reveal(&mut self, now: Instant) {
        self.reveal_until = Some(now + Duration::from_millis(2800));
    }
    pub fn expire_reveal(&mut self, now: Instant) -> bool {
        if self.reveal_until.is_some_and(|end| now >= end) {
            self.reveal_until = None;
            return true;
        }
        false
    }
    pub fn playing(&self) -> bool {
        self.media.as_ref().is_some_and(|p| p.playing)
    }
    pub fn has_activity(&self) -> bool {
        !self.local.is_empty() || self.has_native_activity()
    }
    fn has_native_activity(&self) -> bool {
        use crate::options::{CALL, LYRICS, MUSIC};
        let visible = self.prefs.options.visible;
        (self.playing()
            && (visible[MUSIC]
                || (visible[LYRICS]
                    && self
                        .media
                        .as_ref()
                        .is_some_and(|p| p.track.source == "Spotify"))))
            || (visible[CALL] && self.voice.since.is_some())
            || self.live_tools().next().is_some()
    }
    // The compact surface can be empty while the last page is still available
    // on hover, including the controls for a paused media session.
    pub fn compact_activity(&self) -> Page {
        if self.prefs.idle == Idle::Home || !self.has_native_activity() {
            Page::Compact
        } else {
            self.activity()
        }
    }
    pub fn is_quiet(&self) -> bool {
        if self.fullscreen && self.page != Page::Settings {
            return true;
        }
        self.page == Page::Compact
            && self.flash.is_none()
            && self.active.is_none()
            && !(self.volume_flash.is_some()
                && self.prefs.options.layouts[crate::options::SOUND].split())
            && (self.prefs.hide || (self.prefs.idle == Idle::Hide && !self.has_activity()))
            && self.reveal_until.is_none()
            && !self.local.revealing()
            && self.tools.alert_until.is_none()
    }
    pub fn activity(&self) -> Page {
        if !self.playing()
            && self.voice.since.is_none()
            && let Some(id) = self.live_tools().next()
            && !self.selection.is_some_and(|p| {
                self.live_tools()
                    .any(|i| crate::tools::TOOL_PAGES[i - 8] == p)
            })
        {
            return crate::tools::TOOL_PAGES[id - 8];
        }
        if let Some(chosen) = self.selection
            && self.pages().contains(&chosen)
            && (chosen != Page::Player || self.media.is_some())
        {
            return chosen;
        }
        let pages = self.pages();
        if pages.contains(&Page::Discord)
            && self.voice.since.is_some()
            && !self.media.as_ref().is_some_and(|p| p.playing)
        {
            Page::Discord
        } else if self.media.is_some() && pages.contains(&Page::Player) {
            Page::Player
        } else if self.voice.since.is_some() && pages.contains(&Page::Discord) {
            Page::Discord
        } else if self.media.is_some() && pages.contains(&Page::Lyrics) {
            Page::Lyrics
        } else if let Some(id) = self.live_tools().next() {
            crate::tools::TOOL_PAGES[id - 8]
        } else if pages.contains(&Page::Inbox) {
            Page::Inbox
        } else {
            pages[0]
        }
    }
    // Inspecting a second island never replaces the compact anchor.
    pub fn peek(&mut self, id: usize) {
        use crate::options::*;
        self.origin = crate::motion::Origin::capture(self, Some(id));
        match id {
            ALERT if self.active.is_some() => {
                self.page = Page::Banner;
            }
            8..=10 => self.page = crate::tools::TOOL_PAGES[id - 8],
            MUSIC | LYRICS | CALL | SOUND => self.page = PAGE_IDS[id],
            _ => {}
        }
    }
    pub fn expand(&mut self) {
        self.origin = crate::motion::Origin::capture(self, None);
        self.page = self.activity();
    }
    pub fn choose(&mut self, page: Page) {
        self.selection = Some(page);
        self.page = page;
        if self.page == Page::Inbox {
            self.active = None;
            self.pending.clear();
        }
    }
    pub fn pages(&self) -> Vec<Page> {
        let prefs = &self.prefs.options;
        let mut list = Vec::with_capacity(8);
        for id in prefs.order {
            let page = crate::options::PAGE_IDS[id];
            if prefs.automatic[id] {
                let active = match page {
                    Page::Discord => self.voice.since.is_some(),
                    Page::Battery
                        if prefs.tools.power != 0 && !self.tools.batteries.items.is_empty() =>
                    {
                        true
                    }
                    Page::Battery | Page::Focus | Page::Shelf => self.tool_live(id + 3),
                    _ => true,
                };
                if !active {
                    continue;
                }
            }
            if prefs.visible[id]
                && (page != Page::Lyrics
                    || self
                        .media
                        .as_ref()
                        .is_some_and(|p| p.track.source == "Spotify"))
            {
                list.push(page)
            }
        }
        if list.is_empty() {
            // A custom layout may contain only inactive contextual pages.
            if let Some(id) = prefs.order.into_iter().find(|&i| prefs.visible[i]) {
                list.push(crate::options::PAGE_IDS[id]);
            } else {
                list.push(Page::Inbox);
            }
        }
        list
    }
    pub fn scroll(&mut self, step: i32) {
        let pages = self.pages();
        let index = pages
            .iter()
            .position(|p| *p == self.page)
            .map(|i| i as i32)
            .unwrap_or(if step > 0 { -1 } else { 0 });
        self.choose(pages[(index + step).rem_euclid(pages.len() as i32) as usize]);
    }
    pub fn volume_at(&self, x: f32) -> u8 {
        let (left, width) = if self.page == Page::Hud {
            (56., 146.)
        } else {
            let w = self.devices.dimensions().0;
            let (left, width) = crate::channels::slider(w);
            (left + (self.shape().w - w) / 2., width)
        };
        (((x - self.shape().left() - left) / width).clamp(0., 1.) * 100.).round() as u8
    }
    pub fn seek_at(&self, x: f32) -> u16 {
        let local = x - (WIDTH - PLAYER) * 0.5;
        (((local - SCRUB_START) / (SCRUB_END - SCRUB_START)).clamp(0., 1.) * 10000.).round() as u16
    }
    pub fn shape(&self) -> Shape {
        let mut s = self.base_shape(self.page);
        if self.page.inline() && self.active.is_some() {
            s.h += 80.;
            s.w = s.w.max(PLAYER);
        }
        s
    }
    pub fn base_shape(&self, page: Page) -> Shape {
        let notch = self.prefs.style == Style::Notch;
        let (w, h) = match page {
            Page::Compact => {
                let h = if notch { 37. } else { 40. };
                if let Some(width) = self.event_only() {
                    return Shape {
                        w: width,
                        h,
                        y: if notch { 0. } else { 9. },
                        wing: if notch { 1. } else { 0. },
                    };
                }
                if let Some(item) = self.local_center() {
                    return Shape {
                        w: item.width(),
                        h,
                        y: if notch { 0. } else { 9. },
                        wing: if notch { 1. } else { 0. },
                    };
                }
                match self.compact_activity() {
                    Page::Compact if self.prefs.idle != Idle::Clock => {
                        if notch {
                            (136., 33.)
                        } else {
                            (122., 35.)
                        }
                    }
                    Page::Lyrics => (302., h),
                    Page::Volume => (self.devices.compact_width(), h),
                    Page::Discord => (216., h),
                    Page::Battery if !self.tools.batteries.items.is_empty() => (194., h),
                    Page::Battery => (142., h),
                    Page::Focus => (165., h),
                    Page::Shelf => (156., h),
                    Page::Player => (if notch { 200. } else { 196. }, h),
                    Page::Inbox if self.selection.is_some() => (194., h),
                    _ if notch => (106., 28.),
                    _ => (96., 32.),
                }
            }
            Page::Volume => self.devices.dimensions(),
            Page::Player
            | Page::Discord
            | Page::Lyrics
            | Page::Inbox
            | Page::Battery
            | Page::Focus
            | Page::Shelf => (PLAYER, ACTIVITY_HEIGHT),
            Page::Hud => (264., 48.),
            Page::Settings => (PANEL, 430.),
            Page::Banner => (TOAST, 88.),
        };
        Shape {
            w,
            h,
            y: if notch { 0. } else { 9. },
            wing: if notch { 1. } else { 0. },
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> Action {
        let shape = self.shape();
        if self.page == Page::Compact
            && let Some(side) = self.side_at(x, y)
        {
            return Action::Side(side);
        }
        let (x, y) = (x - shape.left(), y - shape.y);
        if self.page == Page::Settings
            && let Some(action) = crate::options::hit(self.tab, x, y)
        {
            return if action == Action::Link(true) && self.prefs.discord && self.voice.connected {
                Action::Side(crate::options::CALL)
            } else if action == Action::PasteId && self.prefs.discord {
                Action::None
            } else if action == Action::Link(false) && !self.prefs.discord {
                Action::Link(true)
            } else {
                action
            };
        }
        if x < 0. || y < 0. || x > shape.w || y > shape.h {
            return Action::None;
        }
        if (self.page.inline() || self.page == Page::Inbox) && y < 12. {
            return Action::Grip;
        }
        if self.page.inline() && y >= self.base_shape(self.page).h {
            return Action::Dismiss;
        }
        match self.page {
            Page::Compact => Action::Open,
            Page::Battery | Page::Focus | Page::Shelf => crate::tools_ui::hit(self, x, y),
            Page::Volume => {
                crate::channels::hit(self, x - (shape.w - self.devices.dimensions().0) / 2., y)
            }
            Page::Hud => {
                if x < 46. {
                    Action::Mute
                } else {
                    Action::SetVolume(self.volume_at(x + shape.left()))
                }
            }
            Page::Discord
                if self.voice.since.is_some() && y < 48. && (219. ..325.).contains(&x) =>
            {
                Action::Tab(7)
            }
            Page::Discord
                if (100.0..152.).contains(&y)
                    && !self.voice.connected
                    && (22.0..354.).contains(&x) =>
            {
                Action::Connect
            }
            Page::Lyrics if self.lyrics.lines.is_empty() && y > 85. => Action::Settings,
            Page::Player => {
                let Some(media) = &self.media else {
                    return Action::None;
                };
                let cmd = if (78.0..109.).contains(&y)
                    && (SCRUB_START - 8. ..SCRUB_END + 8.).contains(&x)
                {
                    Command::Seek(self.seek_at(x + shape.left()))
                } else if (109.0..165.).contains(&y) {
                    match x {
                        _ if (15.0..71.).contains(&x) => return Action::OpenVolume,
                        _ if (87.0..146.).contains(&x) => Command::Previous,
                        _ if (155.0..221.).contains(&x) => Command::Toggle,
                        _ if (230.0..289.).contains(&x) => Command::Next,
                        _ if (305.0..362.).contains(&x) => return Action::Inbox,
                        _ => return Action::None,
                    }
                } else {
                    return Action::None;
                };
                if media.allows(cmd) {
                    Action::Transport(cmd)
                } else {
                    Action::None
                }
            }
            Page::Banner => Action::Close,
            _ if y < 46. && x >= PANEL - 53. => Action::Close,
            Page::Inbox if y < 46. && x >= PANEL - 95. => Action::Settings,
            Page::Inbox
                if self.recent.is_empty()
                    && (131.0..168.).contains(&y)
                    && (100.0..280.).contains(&x) =>
            {
                Action::Preview
            }
            Page::Inbox
                if !self.recent.is_empty()
                    && (46.0..172.).contains(&y)
                    && (14.0..PANEL - 14.).contains(&x) =>
            {
                let i = ((y - 46.) / 42.) as usize;
                if i < self.recent.len() {
                    Action::Show(i)
                } else {
                    Action::None
                }
            }
            Page::Settings if (56.0..134.).contains(&y) && (18.0..185.).contains(&x) => {
                Action::Select(Style::Notch)
            }
            Page::Settings if (56.0..134.).contains(&y) && (195.0..362.).contains(&x) => {
                Action::Select(Style::Island)
            }
            Page::Settings
                if (134.0..172.).contains(&y)
                    && (SIZE_LEFT - 12. ..SIZE_LEFT + SIZE_WIDTH + 12.).contains(&x) =>
            {
                Action::Size(self.size_at(x + shape.left()))
            }
            Page::Settings if (172.0..205.).contains(&y) && (78. ..362.).contains(&x) => {
                Action::Idle(Idle::ALL[((x - 78.) / 71.) as usize])
            }
            Page::Settings if (223.0..262.).contains(&y) => Action::Toggle,
            Page::Settings if (262.0..301.).contains(&y) => Action::AutoHide,
            Page::Settings if (301.0..340.).contains(&y) => Action::ToggleLyrics,
            Page::Settings if (340.0..379.).contains(&y) => Action::Connect,
            Page::Settings if (379.0..414.).contains(&y) && (18.0..274.).contains(&x) => {
                Action::Preview
            }
            Page::Settings if (379.0..414.).contains(&y) && (284.0..362.).contains(&x) => {
                Action::Quit
            }
            _ => Action::None,
        }
    }
    pub fn display(&mut self, notice: Notice) {
        self.replace(notice);
        self.page = Page::Banner;
    }
    fn replace(&mut self, notice: Notice) {
        self.replaced = self.active.replace(notice).map(|old| (old, Instant::now()));
        self.remaining = LIFETIME;
    }
    pub fn receive(&mut self, notice: Notice) {
        self.recent.push_front(notice.clone());
        self.recent.truncate(3);
        match self.page {
            Page::Compact
                if self.prefs.options.layouts[crate::options::ALERT].split()
                    && self.live_base() =>
            {
                self.replace(notice)
            }
            Page::Compact | Page::Hud | Page::Banner => self.display(notice),
            page if page.inline() => self.replace(notice),
            Page::Inbox => {}
            _ => {
                self.pending.clear();
                self.pending.push_back(notice);
            }
        }
    }
    pub fn dismiss(&mut self) {
        self.replaced = None;
        self.leaving = self.active.clone();
        if self.page == Page::Banner {
            self.close();
        } else {
            self.active = self.pending.pop_front();
            self.remaining = LIFETIME;
        }
    }
    pub fn close(&mut self) {
        self.origin = None;
        if self.prefs.idle == Idle::Hide && !self.prefs.hide {
            self.reveal_until = None;
        }
        // Clearing the last file or resetting a timer retires that page.
        // A later session should not take over the user's primary activity.
        if let Some(page @ (Page::Shelf | Page::Focus | Page::Battery)) = self.selection
            && !self.pages().contains(&page)
        {
            self.selection = None;
        }
        if self.page.inline() && self.active.is_some() {
            if self.prefs.options.layouts[crate::options::ALERT].split() && self.live_base() {
                self.page = Page::Compact;
                return;
            }
            self.page = Page::Banner;
            return;
        }
        self.leaving = self.active.take();
        if let Some(next) = self.pending.pop_front() {
            self.display(next);
        } else {
            self.page = Page::Compact;
        }
    }
    pub fn clear_private(&mut self) {
        self.replaced = None;
        self.leaving = None;
        self.pending.clear();
        self.recent.clear();
        if self.active.as_ref().is_some_and(|n| n.key.is_some()) {
            self.active = None;
            if self.page == Page::Banner {
                self.page = Page::Compact;
            }
        }
    }
    pub fn remove(&mut self, keys: &[Key]) {
        let keep = |n: &Notice| !n.key.is_some_and(|id| keys.contains(&id));
        self.recent.retain(keep);
        self.pending.retain(keep);
        if self.active.as_ref().is_some_and(|n| !keep(n)) {
            self.dismiss();
        }
    }
    pub fn advance(&mut self, elapsed: Duration, hovered: bool) {
        if self.active.is_some() && !hovered {
            self.remaining = self.remaining.saturating_sub(elapsed);
            if self.remaining.is_zero() {
                self.dismiss();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(id: u32) -> Notice {
        Notice {
            key: Some((id, 1)),
            ..Notice::example("09:41".into())
        }
    }
    #[test]
    fn connected_voice_button_previews_without_changing_the_anchor() {
        let mut m = Model::new(Preferences::default());
        m.tab = 5;
        m.page = Page::Settings;
        m.selection = Some(Page::Player);
        let s = m.shape();
        let hit = |m: &Model, x| m.hit(s.left() + x, s.y + 270.);
        assert_eq!(hit(&m, 100.), Action::Link(true));
        assert_eq!(hit(&m, 300.), Action::Link(true));
        m.prefs.discord = true;
        m.voice.connected = true;
        assert_eq!(hit(&m, 100.), Action::Side(crate::options::CALL));
        assert_eq!(hit(&m, 300.), Action::Link(false));
        m.peek(crate::options::CALL);
        assert_eq!(m.page, Page::Discord);
        assert_eq!(m.selection, Some(Page::Player));
    }
    #[test]
    fn fresh_profile_uses_the_release_layout_without_account_access() {
        let p = Preferences::default();
        assert_eq!(p.style, Style::Island);
        assert_eq!(p.size, 100);
        assert!(p.enabled && p.lyrics && !p.hide && !p.discord);
        let o = p.options;
        assert!(o.hide_full && o.chime && o.magnet && o.portraits && !o.privacy);
        assert_eq!((o.brightness, o.pull_strength, o.words), (100, 50, 1));
        assert_eq!(o.order, [0, 1, 4, 2, 3, 5, 6, 7]);
        assert_eq!(
            o.automatic,
            [false, false, true, false, false, true, true, false]
        );
        assert_eq!(o.tools.encode().trim(), "tools=1,20,25,5,0,0,12,0,1,1");
        assert_eq!(Preferences::parse(&o.save()).options, o);
    }
    #[test]
    fn migrate_and_bound_preferences() {
        let prefs = Preferences::parse("style=island\nlyrics=on\n");
        assert_eq!(prefs.size, 100);
        assert!(!prefs.discord && prefs.lyrics);
        assert_eq!(Preferences::parse("size=180").size, MAX_SIZE);
        assert_eq!(Preferences::parse("size=10").size, MIN_SIZE);
        assert!(!Preferences::parse("discord=on").discord);
    }
    #[test]
    fn quiet_between_changes_even_with_continuous_activity() {
        let mut m = Model::new(Preferences {
            hide: true,
            ..Default::default()
        });
        let now = Instant::now();
        m.voice.since = Some(now);
        m.media = Some(crate::fixtures::sample());
        m.tools.timer.action(0, m.prefs.options.tools, now);
        m.tools.shelf.add(vec!["demo.png".into()], 3);
        m.prefs.options.tools.power = 2;
        assert!(m.is_quiet());
        m.reveal(now);
        assert!(!m.is_quiet());
        m.reveal(now + Duration::from_secs(2));
        assert!(!m.expire_reveal(now + Duration::from_secs(3)));
        assert!(m.expire_reveal(now + Duration::from_secs(5)));
        assert!(m.is_quiet());
        m.expand();
        assert!(!m.is_quiet());
        m.close();
        assert!(m.is_quiet());
        m.prefs.hide = false;
        assert!(!m.is_quiet());
        m.fullscreen = true;
        assert!(m.is_quiet());
    }
    #[test]
    fn settings_and_top_anchor() {
        let prefs = Preferences::parse("style=island\r\nnotifications=off\r\nauto_hide=on\r\n");
        let mut m = Model::new(prefs);
        assert!(m.is_quiet());
        m.prefs.hide = false;
        assert!(!m.is_quiet());
        assert_eq!(m.access, Access::Off);
        assert_eq!(m.shape().y, 9.);
        m.page = Page::Settings;
        assert_eq!(m.hit(WIDTH / 2. + 70., 110.), Action::Select(Style::Island));
        assert_eq!(m.hit(WIDTH / 2. - 80., 110.), Action::Select(Style::Notch));
        m.prefs.style = Style::Notch;
        assert_eq!(m.shape().y, 0.);
        assert_eq!(m.hit(0., 0.), Action::None);
    }
    #[test]
    fn newest_banner_wins_and_history_is_bounded() {
        let mut m = Model::new(Preferences::default());
        for i in 0..7 {
            m.receive(sample(i));
        }
        assert_eq!(m.recent.len(), 3);
        assert_eq!(m.replaced.as_ref().unwrap().0.key, Some((5, 1)));
        m.advance(LIFETIME, true);
        assert_eq!(m.active.as_ref().unwrap().key, Some((6, 1)));
        m.advance(LIFETIME, false);
        assert!(m.active.is_none());
        m.clear_private();
        assert!(m.recent.is_empty() && m.active.is_none());
        assert_eq!(m.page, Page::Compact);
    }
    #[test]
    fn alerts_do_not_interrupt_settings() {
        let mut m = Model::new(Preferences::default());
        m.page = Page::Settings;
        m.receive(sample(1));
        assert_eq!(m.page, Page::Settings);
        m.close();
        assert_eq!(m.page, Page::Banner);
    }
}
#[cfg(test)]
mod customization_tests {
    use super::*;
    use crate::options::*;
    #[test]
    fn transient_islands_restore_the_primary() {
        for mode in [Mode::Badge, Mode::Full] {
            let mut m = Model::new(Preferences::default());
            m.media = Some(crate::fixtures::sample());
            m.prefs.options.layouts[LYRICS] = mode;
            m.prefs.options.layouts[ALERT] = mode;
            let original = m.sides();
            assert_eq!(original[0].id, LYRICS);
            m.peek(LYRICS);
            assert_eq!(m.page, Page::Lyrics);
            m.close();
            assert_eq!(m.activity(), Page::Player);
            assert_eq!(m.sides(), original);
            m.receive(Notice::example("09:41".into()));
            let pair = m.sides();
            m.peek(LYRICS);
            m.close();
            assert_eq!(m.sides(), pair);
            m.peek(ALERT);
            m.close();
            assert_eq!(m.sides(), original);
            m.expand();
            m.scroll(1);
            m.close();
            assert_eq!(m.activity(), Page::Lyrics);
        }
    }
    #[test]
    fn tabs_devices_and_connection_hit_testing() {
        let mut m = Model::new(Preferences::default());
        m.page = Page::Settings;
        let x = m.shape().left();
        for (i, cx) in [42., 93., 144., 195., 246.].into_iter().enumerate() {
            assert_eq!(m.hit(x + cx, 27.), Action::Tab(i as u8));
        }
        m.tab = 3;
        assert_eq!(m.hit(x + 263., 123.), Action::PageEdit(0, 1));
        m.tab = 4;
        assert_eq!(m.hit(x + 120., 170.), Action::Device(1));
        m.tab = 5;
        assert_eq!(m.hit(x + 322., 275.), Action::Link(true));
        m.prefs.discord = true;
        assert_eq!(m.hit(x + 322., 275.), Action::Link(false));
    }
    #[test]
    fn contextual_pages_follow_activity_and_keep_user_order() {
        let mut m = Model::new(Preferences::parse(
            "page_auto=00100111\npage_order=0,1,4,2,3\npage_visibility=11111\n",
        ));
        let usual = [Page::Player, Page::Volume, Page::Inbox];
        assert_eq!(m.pages(), usual);
        m.voice.since = Some(Instant::now());
        assert!(m.pages().contains(&Page::Discord));
        m.voice.since = None;
        m.tools.alert_until = Some(Instant::now() + Duration::from_secs(5));
        assert!(m.pages().contains(&Page::Battery));
        m.tools.alert_until = None;
        m.tools.shelf.add(vec!["test.txt".into()], 12);
        assert_eq!(m.pages().last(), Some(&Page::Shelf));
        m.media = Some(crate::fixtures::sample());
        m.choose(Page::Shelf);
        m.tools.shelf.take(0);
        assert_eq!(m.activity(), Page::Player);
        m.close();
        m.tools.shelf.add(vec!["later.txt".into()], 12);
        assert_eq!(m.activity(), Page::Player);
        m.tools.shelf.take(0);
        m.page = Page::Shelf;
        m.scroll(1);
        assert_eq!(m.page, Page::Player);
        m.media = None;
        assert_eq!(m.pages(), usual);
        m.tools
            .timer
            .action(0, m.prefs.options.tools, Instant::now());
        assert_eq!(m.pages().last(), Some(&Page::Focus));
        m.prefs.options.edit_page(5, 0); // Auto to On
        assert!(m.pages().contains(&Page::Battery));
        m.prefs.options.edit_page(5, -1);
        let saved = Preferences::parse(&m.prefs.options.save());
        let mut other = Model::new(saved);
        assert_eq!(other.pages()[2], Page::Battery);
        other.prefs.options.edit_page(4, 0); // On to Off
        other.prefs.options.tools.power = 2;
        assert_eq!(other.pages(), usual);
        other.prefs.options.edit_page(4, 0); // Off to Auto
        assert_eq!(other.pages()[2], Page::Battery);
        other.prefs.options.tools.power = 1;
        assert_eq!(other.pages(), usual);
    }
    #[test]
    fn customized_pages_survive_reload() {
        let mut cfg = Preferences::default();
        cfg.options.automatic = [false; 8];
        cfg.options.edit_page(0, 1);
        cfg.options.edit_page(3, 0);
        let mut m = Model::new(Preferences::parse(&cfg.options.save()));
        m.media = Some(crate::fixtures::sample());
        assert_eq!(
            m.pages(),
            [
                Page::Lyrics,
                Page::Player,
                Page::Volume,
                Page::Inbox,
                Page::Battery,
                Page::Focus,
                Page::Shelf
            ]
        );
        m.page = Page::Volume;
        m.scroll(1);
        assert_eq!(m.page, Page::Inbox);
        for index in 0..8 {
            if m.prefs.options.visible[m.prefs.options.order[index]] {
                m.prefs.options.edit_page(index, 0)
            }
        }
        assert_eq!(m.pages().len(), 1);
    }
    #[test]
    fn microphone_does_not_wake_idle_pill() {
        let mut m = Model::new(Preferences::default());
        m.prefs.hide = true;
        m.privacy = [true, false];
        assert!(m.is_quiet());
        assert_eq!(m.event_only(), None);
        m.privacy = [false, false];
        assert!(m.is_quiet());
    }
}
#[cfg(test)]
mod idle_tests {
    use super::*;
    use crate::options::*;
    #[test]
    fn resting_island_does_not_forget_the_last_page() {
        for style in [Style::Notch, Style::Island] {
            let mut m = Model::new(Preferences {
                style,
                ..Default::default()
            });
            assert_eq!(m.compact_activity(), Page::Compact);
            assert!(!m.is_quiet());
            m.media = Some(crate::fixtures::sample());
            m.choose(Page::Lyrics);
            m.close();
            assert_eq!(m.compact_activity(), Page::Lyrics);
            m.media.as_mut().unwrap().playing = false;
            m.prefs.options.layouts[MUSIC] = Mode::Full;
            assert_eq!(m.compact_activity(), Page::Compact);
            assert!(m.sides().iter().all(|s| s.width == 0.));
            m.expand();
            assert_eq!(m.page, Page::Lyrics);
            m.scroll(-1);
            assert_eq!(m.page, Page::Player);
            m.close();
            m.media.as_mut().unwrap().playing = true;
            assert_eq!(m.compact_activity(), Page::Player);
        }
    }
    #[test]
    fn hide_only_when_idle_and_reveal_for_events() {
        let now = Instant::now();
        let mut m = Model::new(Preferences {
            idle: Idle::Hide,
            ..Default::default()
        });
        assert!(m.is_quiet());
        m.reveal(now);
        assert!(!m.is_quiet());
        m.expand();
        assert!(m.page.expanded());
        m.close();
        assert!(m.is_quiet());
        m.receive(Notice::example("11:20".to_string()));
        assert!(!m.is_quiet());
        m.advance(LIFETIME, false);
        assert!(m.is_quiet());
        m.flash = Some((COPY, now));
        assert!(!m.is_quiet());
        assert!(m.event_only().is_some());
        m.flash = None;
        m.media = Some(crate::fixtures::sample());
        assert!(!m.is_quiet());
        m.expire_reveal(now + LIFETIME);
        assert!(!m.is_quiet());
        m.media.as_mut().unwrap().playing = false;
        assert!(m.is_quiet());
        m.voice.since = Some(now);
        assert!(!m.is_quiet());
        m.voice.since = None;
        assert!(m.is_quiet());
        m.tools.timer.action(0, m.prefs.options.tools, now);
        assert!(!m.is_quiet());
        m.tools.timer.action(1, m.prefs.options.tools, now);
        assert!(m.is_quiet());
        m.prefs.options.tools.power = 2;
        assert!(!m.is_quiet());
        m.prefs.hide = true;
        assert!(m.is_quiet());
        m.prefs.hide = false;
        m.fullscreen = true;
        assert!(m.is_quiet());
    }
    #[test]
    fn general_preferences_and_targets() {
        assert_eq!(Preferences::parse("style=island\n").idle, Idle::Blank);
        assert_eq!(Preferences::parse("idle=bad\n").idle, Idle::Blank);
        for (i, mode) in Idle::ALL.into_iter().enumerate() {
            let mut m = Model::new(Preferences::parse(&format!("idle={}\n", mode.label())));
            assert_eq!(m.prefs.idle, mode);
            m.page = Page::Settings;
            let b = m.shape();
            let hit = |x, y| m.hit(b.left() + x, b.y + y);
            assert_eq!(hit(113. + 71. * i as f32, 188.), Action::Idle(mode));
            for (y, action) in [
                (243., Action::Toggle),
                (282., Action::AutoHide),
                (321., Action::ToggleLyrics),
                (360., Action::Connect),
            ] {
                assert_eq!(hit(326., y), action);
            }
        }
    }
}
