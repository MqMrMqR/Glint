#![windows_subsystem = "windows"]

mod activity;
mod airpods;
mod audio;
mod batteries;
mod bridge;
mod channels;
mod device_power;
mod discord;
#[cfg(test)]
mod fixtures;
mod graphics;
mod http;
mod idle;
mod integration;
mod listener;
mod lyrics;
mod magnet;
mod media;
mod motion;
mod tray;
use motion::Motion;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_LBUTTON,
};
mod avatars;
mod customize;
mod drop_shelf;
mod islands;
mod model;
mod oauth;
mod options;
mod panels;
mod placement;
mod previews;
mod quiet;
mod shelf_view;
mod signals;
mod tools;
mod tools_ui;
mod view;
mod voice_clock;
mod window;

use listener::{Event, Session};
use model::*;
use std::{
    ptr::null_mut,
    time::{Duration, Instant},
};
use window::Surface;
use windows::{Win32::System::WinRT::*, core::Result};
use windows_sys::{
    Win32::{
        Foundation::{HWND, SYSTEMTIME},
        System::SystemInformation::GetLocalTime,
        UI::{Controls::WM_MOUSELEAVE, WindowsAndMessaging::*},
    },
    core::w,
};

fn local_time() -> String {
    let mut t = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut t);
    }
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

fn alert(message: &str) {
    let title = w!("Glint");
    let text: Vec<_> = message.encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(null_mut(), text.as_ptr(), title, MB_ICONWARNING | MB_OK);
    }
}

fn main() {
    if let Some(code) = bridge::cli() {
        std::process::exit(code);
    }
    if let Err(e) = start() {
        alert(&format!(
            "Glint could not start or update the overlay.\n{e}"
        ));
    }
}

fn start() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        windows::Win32::System::Ole::OleInitialize(None)?;
    }
    let preview = std::env::args_os().any(|a| a == "--test");
    if let Some(hwnd) = window::create(preview)? {
        let prefs = Preferences::load();
        let first_run = prefs.is_none();
        let mut app = App::new(hwnd, prefs.unwrap_or_default())?;
        let mut tray = tray::Tray::new(hwnd);
        if app.model.prefs.enabled {
            app.listen();
        }
        if std::env::args_os().any(|a| a == "--connect-discord") {
            app.act(Action::Connect);
            if !app.model.prefs.discord {
                app.act(Action::Link(true));
            }
        } else if preview {
            app.act(Action::Preview);
        } else if std::env::args_os().any(|a| a == "--settings") {
            app.open_settings();
        } else if first_run {
            app.model.display(Notice {
                title: "Welcome to Glint".into(),
                body: "Right-click here to open settings.".into(),
                ..Notice::example(local_time())
            });
            app.model.remaining = Duration::from_secs(12);
            app.animate();
        }
        if first_run {
            app.save();
        }
        let result = app.run(&mut tray);
        bridge::advertise(hwnd, false);
        result?;
    }
    unsafe {
        windows::Win32::System::Ole::OleUninitialize();
        RoUninitialize();
    }
    Ok(())
}

struct App {
    batteries: device_power::Monitor,
    audio: audio::Audio,
    signals: signals::Signals,
    quiet: quiet::Quiet,
    discord: discord::Discord,
    linked: bool,
    lyrics: lyrics::Service,
    wheel: i32,
    drop_port: drop_shelf::Port,
    previews: previews::Loader,
    file_drag: Option<(usize, f32, f32)>,
    positioning: Option<placement::Drag>,
    volume_drag: Option<String>,
    slider_drag: Option<Action>,
    hud_until: Option<Instant>,
    analyzer: Option<&'static str>,
    next_direction: Option<(f32, Instant)>,
    hwnd: HWND,
    model: Model,
    surface: Surface,
    session: Option<Session>,
    player: media::Player,
    motion: Motion,
    pacer: window::Pacer,
    block_hover: bool,
    last_action: Instant,
    clock: String,
    last_tick: Instant,
    check_events: Instant,
    events_enabled: bool,
    hovered: bool,
    hot: Action,
    hover_since: Option<Instant>,
    close_at: Option<Instant>,
    dirty: bool,
}

impl App {
    fn new(hwnd: HWND, prefs: Preferences) -> Result<Self> {
        let mut model = Model::new(prefs);
        model.reduced_motion = window::reduced_motion();
        let motion = Motion::new(&model);
        Ok(Self {
            hwnd,
            batteries: Default::default(),
            audio: audio::Audio::start(hwnd, prefs.options.privacy),
            quiet: quiet::Quiet::new(hwnd),
            signals: signals::Signals::new(hwnd, prefs.options),
            linked: prefs.discord,
            discord: discord::Discord::start(
                hwnd,
                prefs.options.client_id,
                prefs.discord,
                prefs.options.portraits,
            ),
            lyrics: lyrics::Service::new(hwnd),
            wheel: 0,
            previews: previews::Loader::start(),
            drop_port: drop_shelf::Port::new(hwnd, prefs.options.tools.limit > 0),
            file_drag: None,
            positioning: None,
            volume_drag: None,
            slider_drag: None,
            hud_until: None,
            analyzer: None,
            next_direction: None,
            model,
            motion,
            pacer: window::Pacer::new(),
            player: media::Player::start(hwnd),
            block_hover: false,
            last_action: Instant::now(),
            surface: Surface::new(hwnd)?,
            session: None,
            clock: local_time(),
            last_tick: Instant::now(),
            check_events: Instant::now(),
            events_enabled: false,
            hovered: false,
            hot: Action::None,
            hover_since: None,
            close_at: None,
            dirty: true,
        })
    }

    fn save(&self) {
        // A pending or denied first authorization must not prompt on every launch.
        let mut persistent = self.model.prefs;
        persistent.discord &= self.linked;
        if let Err(e) = persistent.save() {
            alert(&format!("Could not save preferences.\n{e}"));
        }
    }

    fn listen(&mut self) {
        self.session = None;
        self.model.access = Access::Checking;
        match listener::start(self.hwnd) {
            Ok(session) => self.session = Some(session),
            Err(_) => self.model.access = Access::Unavailable,
        }
        self.dirty = true;
    }

    fn update_notifications(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let mut alert_sound = false;
        let before = self.model.page;
        let old_height = self.model.shape().h;
        for event in session.events.try_iter() {
            match event {
                Event::Arrived(n) => {
                    self.model.receive(n);
                    alert_sound = true;
                }
                Event::Removed(keys) => self.model.remove(&keys),
                Event::Access(s) => {
                    self.model.access = s;
                    if s != Access::Listening {
                        self.quiet.stop();
                        self.model.clear_private();
                    }
                }
            }
            self.dirty = true;
        }
        if alert_sound && self.model.prefs.options.chime && !self.model.fullscreen {
            signals::chime();
        }
        if alert_sound || self.model.page != before || old_height != self.model.shape().h {
            self.animate();
        }
    }

    fn animate(&mut self) {
        self.motion.retarget(self.model.page);
        self.model.direction = 0.;
        self.last_action = Instant::now();
        self.hot = Action::None;
        self.hover_since = None;
        if !self.model.page.expanded() {
            self.close_at = None;
        }
        if self.model.page != Page::Player && self.model.scrub.take().is_some() {
            unsafe {
                ReleaseCapture();
            }
        }
        self.dirty = true;
    }
    fn open_settings(&mut self) {
        self.model.origin = None;
        self.model.active = None;
        self.model.page = Page::Settings;
        self.close_at = (!self.hovered).then(|| Instant::now() + Duration::from_secs(22));
        self.animate();
    }

    fn indicate(&mut self, id: usize) {
        if self.model.prefs.options.layouts[id] == options::Mode::Off || self.model.fullscreen {
            return;
        }
        let now = Instant::now();
        self.model.flash = Some((id, now));
        self.motion.retarget(self.model.page);
        self.dirty = true;
    }
    fn act(&mut self, action: Action) {
        match action {
            Action::Tool(op) => self.tool(op),
            Action::Device(index) => {
                if let Some(d) = self
                    .model
                    .devices
                    .devices
                    .get(self.model.device_start + index)
                {
                    self.audio.send(audio::Change::Toggle(d.id.clone()));
                }
            }
            Action::Cycle(step) => {
                if let Some(id) = self.model.devices.other(step) {
                    self.audio.send(audio::Change::Select(id));
                }
            }
            Action::AudioList(step) => {
                self.model.device_start = self
                    .model
                    .device_start
                    .saturating_add_signed(5 * step as isize)
                    .min(self.model.devices.devices.len().saturating_sub(1) / 5 * 5);
                self.dirty = true;
            }
            Action::DefaultAudio => self.audio.send(audio::Change::Default),
            Action::PageEdit(i, d) => {
                self.model.prefs.options.edit_page(i, d);
                if self
                    .model
                    .selection
                    .is_some_and(|p| !self.model.pages().contains(&p))
                {
                    self.model.selection = None;
                }
                self.save();
                self.dirty = true;
            }
            Action::ResetPositions => {
                self.model.prefs.options.placement = Default::default();
                self.save();
                self.dirty = true;
            }
            Action::ResetPages => {
                self.model.prefs.options.order = options::DEFAULT_ORDER;
                self.model.prefs.options.visible = [true; 8];
                self.model.prefs.options.automatic = options::DEFAULT_AUTO;
                self.save();
                self.dirty = true;
            }
            Action::Connect => {
                self.model.tab = 5;
                self.model.setup_message = "";
                self.open_settings();
            }
            Action::PasteId => {
                if !self.model.prefs.discord {
                    if let Some(id) = oauth::paste_id(self.hwnd) {
                        self.model.prefs.options.client_id = id;
                        self.model.setup_message = "Application ID saved";
                        self.save();
                    } else {
                        self.model.setup_message = "Copy the numeric Application ID first";
                    }
                }
                self.dirty = true;
            }
            Action::Portal => customize::open(true),
            Action::Guide => customize::open(false),
            Action::Link(on) => {
                let id = self.model.prefs.options.client_id;
                if id == 0 {
                    self.model.setup_message = "Paste your Application ID first";
                    self.dirty = true;
                    return;
                }
                self.model.prefs.discord = on;
                if !on {
                    self.linked = false;
                    voice_clock::forget();
                }
                self.model.setup_message = "";
                self.model.voice = discord::Voice {
                    status: if on { "Connecting…" } else { "" },
                    ..Default::default()
                };
                self.model.faces.clear();
                if !on && self.model.selection == Some(Page::Discord) {
                    self.model.selection = None;
                }
                self.discord.connect(id, on);
                self.save();
                self.dirty = true;
            }
            Action::ClockKey(n) => {
                if self.model.clock_edit.key(n, &mut self.model.voice) {
                    self.model.page = Page::Discord;
                    self.animate();
                }
                self.dirty = true;
            }
            Action::Tab(tab) => {
                if tab == 6
                    && let Some(i) = tools::TOOL_PAGES.iter().position(|&p| p == self.model.page)
                {
                    self.model.tools.section = i;
                }
                if tab == 7 {
                    self.model.clock_edit.begin(self.model.voice.clock_key);
                }
                if self.model.page != Page::Settings {
                    self.open_settings()
                }
                self.model.tab = tab;
                self.dirty = true;
            }
            Action::Mode(i, mode) => {
                self.model.prefs.options.layouts[i] = mode;
                self.signals.update(self.model.prefs.options);
                self.save();
                self.dirty = true;
            }
            Action::Option(i) => {
                let options = &mut self.model.prefs.options;
                match i {
                    0 => options.hide_full = !options.hide_full,
                    1 => {
                        options.privacy = !options.privacy;
                        self.audio.send(audio::Change::Privacy(options.privacy));
                        self.model.privacy = [false; 2];
                    }
                    2 => options.words = (options.words + 1) % 4,
                    3 => {
                        options.portraits = !options.portraits;
                        self.discord.pictures(options.portraits);
                    }
                    4 => options.magnet = !options.magnet,
                    5 => {
                        options.chime = !options.chime;
                        if options.chime {
                            signals::chime();
                        }
                    }
                    6 => {
                        if self.model.access == Access::Listening
                            || matches!(
                                self.model.quiet,
                                quiet::State::Owned | quiet::State::Restore
                            )
                        {
                            self.model.quiet = self.quiet.request(self.model.quiet);
                        } else {
                            self.model.tab = 0;
                        }
                    }
                    _ => {}
                }
                self.save();
                self.dirty = true;
            }
            Action::Side(id) if id >= activity::FIRST => {}
            Action::Side(id) => {
                self.model.peek(id);
                self.animate();
            }
            Action::Settings => self.open_settings(),
            Action::Open => {
                self.model.expand();
                self.animate();
            }
            Action::Select(style) => {
                if self.model.prefs.style != style {
                    self.model.prefs.style = style;
                    self.save();
                    self.animate();
                }
            }
            Action::Preview => {
                if self.model.prefs.options.chime {
                    signals::chime();
                }
                self.model.display(Notice::example(local_time()));
                self.animate();
            }
            Action::Show(i) => {
                if let Some(n) = self.model.recent.get(i).cloned() {
                    self.model.display(n);
                    self.animate();
                }
            }
            Action::Close => {
                self.block_hover = true;
                self.model.close();
                self.animate();
            }
            Action::Toggle => {
                if self.model.access == Access::Denied {
                    window::open_privacy();
                } else if matches!(self.model.access, Access::Off | Access::Unavailable) {
                    self.model.prefs.enabled = true;
                    self.listen();
                } else {
                    self.model.prefs.enabled = false;
                    self.session = None;
                    self.model.access = Access::Off;
                    self.quiet.stop();
                    self.model.clear_private();
                }
                self.save();
                self.dirty = true;
            }
            Action::Idle(mode) => {
                self.model.prefs.idle = mode;
                self.model.reveal_until = None;
                self.save();
                self.animate();
                self.dirty = true;
            }
            Action::AutoHide => {
                self.model.prefs.hide = !self.model.prefs.hide;
                self.save();
                self.dirty = true;
            }
            Action::ToggleLyrics => {
                self.model.prefs.lyrics = !self.model.prefs.lyrics;
                self.update_lyrics();
                self.save();
                self.dirty = true;
            }
            Action::Dismiss => {
                self.model.dismiss();
                self.animate();
            }
            Action::OpenVolume => {
                self.model.choose(Page::Volume);
                self.animate();
            }
            Action::ChannelMute(row) | Action::Channel(row) | Action::ChannelLevel(row) => {
                if let Some(d) = self.model.devices.channel(row) {
                    if d.id != self.model.devices.active {
                        self.audio.send(audio::Change::Select(d.id.clone()));
                    }
                    if action == Action::ChannelMute(row) {
                        self.audio.send(audio::Change::Mute(d.id.clone()));
                    }
                }
            }
            Action::SetVolume(level) => {
                self.audio.send(audio::Change::Level(
                    self.model.devices.active.clone(),
                    level,
                ));
            }
            Action::Mute => self
                .audio
                .send(audio::Change::Mute(self.model.devices.active.clone())),
            Action::Effect(_) => {}
            Action::Size(size) => {
                self.model.prefs.size = size;
                self.save();
                self.dirty = true;
            }
            Action::Transport(cmd) => {
                self.model.press = Some((cmd, Instant::now()));
                if matches!(cmd, media::Command::Previous | media::Command::Next) {
                    self.next_direction = Some((
                        if cmd == media::Command::Previous {
                            -1.
                        } else {
                            1.
                        },
                        Instant::now(),
                    ));
                }
                self.dirty = true;
                if let Some(p) = &self.model.media {
                    self.player.command(p, cmd);
                }
            }
            Action::Inbox => {
                self.model.choose(Page::Inbox);
                self.animate();
            }
            Action::Quit => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            Action::None | Action::Grip => {}
        }
    }

    fn update_lyrics(&mut self) {
        if let Some(data) = self
            .lyrics
            .change(self.model.media.as_ref(), self.model.prefs.lyrics)
        {
            self.model.lyrics = data;
        }
    }
    fn turn(&mut self, delta: i32) {
        if self.positioning.is_some()
            || self.volume_drag.is_some()
            || self.file_drag.is_some()
            || self.model.tools.shelf.hovering
            || self.slider_drag.is_some()
            || self.model.scrub.is_some()
            || self.model.page == Page::Settings
        {
            return;
        }
        self.wheel += delta;
        if self.wheel.abs() < 120 {
            return;
        }
        let step = -self.wheel.signum();
        self.wheel %= 120;
        if !self.model.page.expanded() {
            self.model.expand();
        }
        self.model.scroll(step);
        self.animate();
        self.model.direction = step as f32;
        if !self.hovered {
            self.close_at = Some(Instant::now() + Duration::from_millis(550));
        }
    }
    fn volume_event(&mut self) {
        if let Some(mixer) = self.audio.volume.try_iter().last() {
            let v = mixer.current().map(|d| d.volume);
            let changed = self.model.devices.active == mixer.active
                && self.model.volume.is_some()
                && v.is_some()
                && v != self.model.volume;
            if self
                .volume_drag
                .as_ref()
                .is_some_and(|id| !mixer.channels().any(|d| &d.id == id))
            {
                self.volume_drag = None;
                unsafe {
                    ReleaseCapture();
                }
            }
            if self.model.devices.active != mixer.active
                || self.model.devices.rows() != mixer.rows()
            {
                self.motion.retarget(self.model.page);
            }
            self.model.device_start = self
                .model
                .device_start
                .min(mixer.devices.len().saturating_sub(1) / 5 * 5);
            self.model.devices = mixer;
            self.model.volume = v;
            let mode = self.model.prefs.options.layouts[options::SOUND];
            if changed && mode != options::Mode::Off {
                self.motion.retarget(self.model.page);
                self.model.volume_flash = Some(Instant::now());
            }
            if changed
                && mode == options::Mode::Merge
                && matches!(self.model.page, Page::Compact | Page::Hud)
            {
                self.hud_until = Some(Instant::now() + Duration::from_millis(1350));
                if self.model.page != Page::Hud {
                    self.model.page = Page::Hud;
                    self.animate();
                }
            }
            self.dirty = true;
        }
    }
    fn media_event(&mut self) {
        let Some(value) = self.player.latest() else {
            return;
        };
        let was_hidden = self.model.is_quiet();
        let was_page = self.model.page;
        let old_width = self.model.shape().w;
        let old_sides = self.model.sides();
        let changed = match (&self.model.media, &value) {
            (Some(a), Some(b)) => {
                a.playing != b.playing
                    || a.track.source != b.track.source
                    || a.track.title != b.track.title
                    || a.track.artist != b.track.artist
            }
            (None, None) => false,
            _ => true,
        };
        if changed && self.model.prefs.hide {
            self.model.reveal(Instant::now());
        }
        // A drag belongs to the player and track on which it began.
        if self.model.scrub.is_some()
            && !self
                .model
                .media
                .as_ref()
                .zip(value.as_ref())
                .is_some_and(|(old, new)| std::sync::Arc::ptr_eq(&old.track, &new.track))
        {
            self.model.scrub = None;
            unsafe {
                ReleaseCapture();
            }
        }
        if let (Some(old), Some(new)) = (&self.model.media, &value)
            && (old.track.title != new.track.title || old.track.artist != new.track.artist)
        {
            let direction = self
                .next_direction
                .take()
                .filter(|(_, t)| t.elapsed() < Duration::from_secs(3))
                .map(|(d, _)| d)
                .unwrap_or(1.);
            self.model.change = Some(TrackChange {
                old: old.track.clone(),
                direction,
                started: Instant::now(),
            });
        }
        self.model.media = value;
        self.update_lyrics();
        let source = self
            .model
            .media
            .as_ref()
            .filter(|p| p.playing)
            .map(|p| p.track.source);
        if source != self.analyzer {
            self.analyzer = source;
            self.audio.send(audio::Change::Analyze(source));
            self.model.levels = [0.; 6];
        }
        if self.model.page == Page::Lyrics && !self.model.pages().contains(&Page::Lyrics) {
            self.model.page = self.model.activity();
        }
        if self.model.media.is_none() && self.model.page == Page::Player {
            self.model.page = if self.hovered {
                self.model.activity()
            } else {
                Page::Compact
            };
        }
        if was_hidden != self.model.is_quiet()
            || was_page != self.model.page
            || (self.model.page == Page::Compact
                && (old_width != self.model.shape().w || old_sides != self.model.sides()))
        {
            self.animate();
        }
        self.dirty = true;
    }

    fn tool(&mut self, op: tools::Op) {
        use tools::Op::*;
        let cfg = self.model.prefs.options.tools;
        let state = &mut self.model.tools;
        match op {
            Timer(n) => {
                state.timer.action(n, cfg, Instant::now());
                self.model.reveal(Instant::now());
            }
            Section(n) => state.section = n,
            Open(n) => {
                let i = if n == 3 { state.section } else { n };
                self.model.origin = None;
                let page = tools::TOOL_PAGES[i];
                self.model.page = page;
                if self.model.pages().contains(&page) {
                    self.model.selection = Some(page);
                }
                self.animate();
            }
            Setting(row, d) => {
                self.model.tool_settings(row, d);
                let prev = cfg;
                let cfg = self.model.prefs.options.tools;
                if cfg.power != prev.power || cfg.airpods != prev.airpods {
                    self.model.tools.sample = None;
                    self.batteries = Default::default();
                    if cfg.power == 0 {
                        self.model.tools.power = Default::default();
                        self.model.tools.batteries = Default::default();
                    }
                    if !cfg.airpods {
                        self.model.tools.batteries.remove_nearby();
                    }
                }
                self.drop_port.enable(cfg.limit > 0);
                if cfg.limit == 0 {
                    self.model.tools.shelf = Default::default()
                }
                if cfg.power == 0 || !cfg.alerts {
                    self.model.tools.alert_until = None;
                    self.model.tools.batteries.alert = None;
                }
                self.save();
            }
            File(_) => {}
            Forget(i) => state.shelf.take(i),
            Browse(d) => {
                state.shelf.page = state
                    .shelf
                    .page
                    .saturating_add_signed(d as isize)
                    .min(state.shelf.files.len().saturating_sub(1) / 3)
            }
            BatteryPage(delta) => {
                let list = &mut state.batteries;
                list.page = list
                    .page
                    .saturating_add_signed(delta as isize)
                    .min(list.pages() - 1);
            }
            SelectBattery(index) => state.batteries.choose(index),
            Clear => state.shelf = Default::default(),
        }
        self.dirty = true;
    }
    fn update_tools(&mut self, now: Instant) {
        let cfg = self.model.prefs.options.tools;
        let state = &mut self.model.tools;
        let mut changed = false;
        if state
            .sample
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(3))
        {
            let p = if cfg.power > 0 {
                tools::Power::read()
            } else {
                Default::default()
            };
            if cfg.power > 0
                && cfg.alerts
                && state.sample.is_some()
                && state.power.alert(p, cfg.low)
            {
                state.batteries.computer_alert();
                state.alert_until = Some(now + Duration::from_secs(6));
                changed = true;
            }
            self.dirty |= state.power != p;
            state.power = p;
            if let Some(pc) = state
                .batteries
                .items
                .first_mut()
                .filter(|d| d.kind == batteries::Kind::Computer)
            {
                pc.power = p;
            }
            state.sample = Some(now);
        }
        if let Some(list) = self.batteries.poll(
            now,
            cfg.power != 0,
            cfg.airpods,
            self.model.page == Page::Battery,
        ) {
            if state.batteries.refresh(state.power, list, cfg) {
                state.alert_until = Some(now + Duration::from_secs(6));
                changed = true;
            }
            self.dirty = true;
        }
        if state.alert_until.is_some_and(|t| now >= t) {
            state.alert_until = None;
            state.batteries.alert = None;
            changed = true;
        }
        let phase_changed = state.timer.tick(cfg, now);
        if phase_changed {
            if cfg.sound && !self.model.fullscreen {
                signals::chime();
            }
            changed = true;
        }
        let seconds = state.timer.seconds(cfg, now);
        if state.second != Some(seconds) {
            state.second = Some(seconds);
            self.dirty = true;
        }
        let (hover, files) = self.drop_port.poll(now);
        let finished_drag = !hover && (state.shelf.hovering || !files.is_empty());
        let dropping = !files.is_empty();
        if dropping {
            state.shelf.add(files, cfg.limit as usize);
        }
        if cfg.limit > 0 && !self.drop_port.available() {
            state.shelf.message = "File drops unavailable";
        }
        if (hover && !state.shelf.hovering) || dropping {
            self.model.origin = None;
            self.model.page = Page::Shelf;
            changed = true;
        }
        self.dirty |= self.previews.poll(&mut state.shelf);
        state.shelf.hovering = hover;
        if hover {
            self.close_at = None;
        } else if finished_drag {
            self.restore_pointer();
        }
        if phase_changed || dropping {
            self.model.reveal(now);
        }
        if changed {
            self.animate();
        }
    }
    fn restore_pointer(&mut self) {
        self.file_drag = None;
        self.leave();
        self.model.pull_exit = None;
        // SHDoDragDrop pumps window messages behind our back. Re-arm
        // tracking even if the pointer came back to the same place.
        if window::pointer_over(self.hwnd) {
            self.hovered = true;
            self.close_at = None;
            window::track(self.hwnd);
        }
    }
    fn move_island(&mut self, screen_x: f32) {
        if let Some(drag) = &mut self.positioning {
            let old = self.model.prefs.options.placement;
            let page = self.model.page;
            let start = drag.update(&mut self.model, screen_x);
            if start {
                self.hover_since = None;
                self.hot = Action::Grip;
            }
            if drag.moved {
                self.model.reveal(Instant::now());
                self.close_at = None;
                if old.slots != self.model.prefs.options.placement.slots || self.model.page != page
                {
                    self.motion = Motion::new(&self.model);
                }
                self.dirty |= old != self.model.prefs.options.placement || self.model.page != page;
            }
        }
    }
    fn end_positioning(&mut self, cancel: bool) -> bool {
        let Some(drag) = self.positioning.take() else {
            return false;
        };
        unsafe {
            if GetCapture() == self.hwnd {
                ReleaseCapture();
            }
        }
        if drag.moved {
            if cancel {
                self.model.prefs.options.placement = drag.before;
                self.motion = Motion::new(&self.model);
            } else {
                self.save();
            }
            self.block_hover = true;
            self.restore_pointer();
        }
        drag.moved
    }
    fn mouse(&mut self, msg: &MSG) {
        if !self.hovered {
            self.hovered = true;
            self.model.pull_exit = None;
            self.close_at = None;
            window::track(self.hwnd);
            if self.model.page == Page::Compact && !self.block_hover {
                self.hover_since.get_or_insert_with(Instant::now);
            }
        }
        let x = msg.lParam as i16 as f32 / self.surface.scale;
        let y = (msg.lParam >> 16) as i16 as f32 / self.surface.scale;
        let (x, y) = self.model.point(x, y);
        let hit = self.model.hit(x, y);
        if msg.message == WM_LBUTTONDOWN
            && self.positioning.is_none()
            && let Some(drag) =
                placement::Drag::begin(&self.model, hit, y, msg.pt.x as f32, &self.surface)
        {
            self.positioning = Some(drag);
            unsafe {
                SetCapture(self.hwnd);
            }
            return;
        }
        if self.positioning.is_some() {
            self.move_island(msg.pt.x as f32);
            if msg.message != WM_LBUTTONUP || self.end_positioning(false) {
                return;
            }
        }
        if msg.message == WM_LBUTTONDOWN
            && let Action::Tool(tools::Op::File(i)) = hit
        {
            self.file_drag = Some((i, x, y));
            unsafe {
                SetCapture(self.hwnd);
            }
            return;
        }
        if let Some((i, x0, y0)) = self.file_drag {
            // A queued move can arrive after release or capture loss. Starting
            // a modal drag then would leave no matching button-up for OLE.
            let captured = unsafe { GetCapture() == self.hwnd };
            let down = captured && unsafe { GetAsyncKeyState(VK_LBUTTON as i32) < 0 };
            let dragging = down && msg.message == WM_MOUSEMOVE && (x - x0).hypot(y - y0) > 5.;
            if dragging || !down || msg.message == WM_LBUTTONUP {
                self.file_drag = None;
                if captured {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                let shelf = &mut self.model.tools.shelf;
                if dragging && let Some(file) = shelf.files.get(i) {
                    match self.drop_port.send(file) {
                        Ok(true) if self.model.prefs.options.tools.release => shelf.take(i),
                        Err(_) => shelf.message = "Unavailable",
                        _ => {}
                    }
                    // Re-read worker queues whose wakeups OLE may have dispatched.
                    for update in [
                        audio::UPDATE,
                        media::UPDATE,
                        listener::UPDATE,
                        discord::UPDATE,
                        lyrics::UPDATE,
                        quiet::UPDATE,
                    ] {
                        unsafe {
                            PostMessageW(self.hwnd, update, 0, 0);
                        }
                    }
                }
                self.restore_pointer();
            }
            return;
        }
        if msg.message == WM_LBUTTONDOWN && matches!(hit, Action::Size(_) | Action::Effect(_)) {
            self.slider_drag = Some(hit);
            unsafe {
                SetCapture(self.hwnd);
            }
        }
        if let Some(slider) = self.slider_drag {
            if let Action::Effect(effect) = slider {
                let n = effect.level(x - self.model.shape().left());
                effect.set(&mut self.model.prefs.options, n);
                self.hot = slider;
            } else {
                let size = self.model.size_at(x);
                self.model.prefs.size = size;
                self.hot = Action::Size(size);
            }
            self.dirty = true;
            if msg.message == WM_LBUTTONUP {
                self.slider_drag = None;
                unsafe {
                    ReleaseCapture();
                }
                self.save();
            }
            return;
        }
        if self.hot != hit {
            self.hot = hit;
            self.dirty = true;
        }
        if msg.message == WM_LBUTTONDOWN
            && matches!(hit, Action::SetVolume(_) | Action::ChannelLevel(_))
        {
            self.volume_drag = if let Action::ChannelLevel(row) = hit {
                self.act(hit);
                self.model.devices.channel(row).map(|d| d.id.clone())
            } else {
                self.model.devices.current().map(|d| d.id.clone())
            };
            if self.volume_drag.is_some() {
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
        }
        if let Some(id) = &self.volume_drag {
            self.audio
                .send(audio::Change::Level(id.clone(), self.model.volume_at(x)));
            if msg.message == WM_LBUTTONUP {
                self.volume_drag = None;
                unsafe {
                    ReleaseCapture();
                }
            }
            return;
        }
        if msg.message == WM_RBUTTONUP {
            self.open_settings();
            return;
        }
        if msg.message == WM_LBUTTONDOWN
            && let Action::Transport(media::Command::Seek(v)) = hit
        {
            self.model.scrub = Some(v);
            unsafe {
                SetCapture(self.hwnd);
            }
            self.dirty = true;
        }
        if self.model.scrub.is_some() {
            let value = self.model.seek_at(x);
            self.model.scrub = Some(value);
            self.dirty = true;
            if msg.message == WM_LBUTTONUP {
                self.model.scrub = None;
                unsafe {
                    ReleaseCapture();
                }
                self.act(Action::Transport(media::Command::Seek(value)));
            }
            return;
        }
        if msg.message == WM_LBUTTONUP
            && (!self.motion.moving || self.last_action.elapsed() > Duration::from_millis(140))
        {
            self.act(hit);
        }
    }

    fn interacting(&self) -> bool {
        self.positioning.is_some()
            || self.model.scrub.is_some()
            || self.volume_drag.is_some()
            || self.file_drag.is_some()
            || self.model.tools.shelf.hovering
            || self.slider_drag.is_some()
    }

    fn leave(&mut self) {
        let now = Instant::now();
        if self.hovered && !self.interacting() {
            self.model.begin_pull_exit(now);
        }
        self.hovered = false;
        self.hover_since = None;
        self.hot = Action::None;
        self.dirty = true;
        if self.model.page.expanded()
            || (self.model.page == Page::Banner
                && self.model.prefs.options.layouts[options::ALERT].split()
                && self.model.live_base())
        {
            self.close_at = Some(now + Duration::from_millis(285));
        }
    }

    fn sync_events(&mut self, now: Instant, revoke: bool) {
        self.check_events = now + Duration::from_millis(250);
        let enabled = integration::events();
        if revoke || !enabled {
            bridge::advertise(self.hwnd, false);
            if self.model.revoke_events() {
                self.motion = Motion::new(&self.model);
                self.dirty = true;
            }
        }
        if enabled {
            bridge::advertise(self.hwnd, true);
        }
        self.events_enabled = enabled;
    }

    fn update_events(&mut self) {
        let now = Instant::now();
        self.sync_events(now, false);
        if !self.events_enabled {
            return;
        }
        let before = self.model.page;
        let mut changed = false;
        for event in bridge::drain() {
            changed |= self.model.external(event);
        }
        if before != self.model.page {
            self.animate();
        } else if changed {
            self.motion.retarget(before);
            self.dirty = true;
        }
    }

    fn tick(&mut self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;
        if now >= self.check_events {
            self.sync_events(now, false);
        }
        if self.model.local.expire(now) {
            self.motion.retarget(self.model.page);
            self.dirty = true;
        }
        if !self.model.reduced_motion && self.model.local.fading(now) {
            self.dirty = true;
        }
        if self.positioning.is_some() {
            let mut p = windows_sys::Win32::Foundation::POINT::default();
            unsafe {
                if GetCapture() != self.hwnd
                    || GetAsyncKeyState(
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE as i32,
                    ) < 0
                {
                    self.end_positioning(true);
                } else if GetAsyncKeyState(VK_LBUTTON as i32) >= 0 {
                    self.end_positioning(false);
                } else if GetCursorPos(&mut p) != 0 {
                    self.move_island(p.x as f32);
                }
            }
        }
        if self.file_drag.is_some()
            && unsafe { GetCapture() != self.hwnd || GetAsyncKeyState(VK_LBUTTON as i32) >= 0 }
        {
            unsafe {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
            }
            self.restore_pointer();
        }
        if self.model.page == Page::Compact && self.hovered && self.model.reveal_until.is_some() {
            self.model.reveal(now);
        }
        if self.model.expire_reveal(now) && self.model.page == Page::Compact {
            self.motion.retarget(Page::Compact);
            self.dirty = true;
        }
        self.update_tools(now);
        if let Some(id) = self.signals.shortcut(self.model.prefs.options) {
            self.indicate(id);
        }
        let (full, mut privacy) = self.signals.environment(now, self.model.prefs.options);
        if let Some(ref mut dots) = privacy {
            dots[0] |= self.model.devices.mic_live;
        }
        if full.is_some_and(|v| v != self.model.fullscreen)
            || privacy.is_some_and(|p| p != self.model.privacy)
        {
            self.model.fullscreen = full.unwrap_or(self.model.fullscreen);
            self.model.privacy = privacy.unwrap_or(self.model.privacy);
            self.motion.retarget(self.model.page);
            self.dirty = true;
        }
        if self
            .model
            .flash
            .is_some_and(|(_, start)| now.duration_since(start) > Duration::from_millis(1450))
        {
            self.model.flash = None;
            self.motion.retarget(self.model.page);
            self.dirty = true;
        }
        if let Some((_, at)) = &self.model.replaced {
            if at.elapsed() >= Duration::from_millis(285) {
                self.model.replaced = None;
            }
            self.dirty = true;
        }
        for face in &mut self.model.faces {
            let target = if face.person.active { 1. } else { 0. };
            if (target - face.intensity).abs() > 0.001 {
                let speed = if face.person.active { 24. } else { 12. };
                face.intensity +=
                    (target - face.intensity) * (1. - (-speed * elapsed.as_secs_f32()).exp());
                self.dirty = true;
            } else {
                face.intensity = target;
            }
        }
        if self.model.scrub.is_some()
            && unsafe { GetCapture() != self.hwnd || GetAsyncKeyState(VK_LBUTTON as i32) >= 0 }
        {
            self.model.scrub = None;
            unsafe {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
            }
            self.dirty = true;
        }
        if self.slider_drag.is_some()
            && unsafe { GetCapture() != self.hwnd || GetAsyncKeyState(VK_LBUTTON as i32) >= 0 }
        {
            self.slider_drag = None;
            unsafe {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
            }
            self.save();
            self.dirty = true;
        }
        if self.volume_drag.is_some()
            && unsafe { GetCapture() != self.hwnd || GetAsyncKeyState(VK_LBUTTON as i32) >= 0 }
        {
            self.volume_drag = None;
            unsafe {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
            }
        }
        if self.model.page == Page::Hud
            && !self.hovered
            && self.volume_drag.is_none()
            && self.hud_until.is_some_and(|t| now >= t)
        {
            self.hud_until = None;
            self.model.close();
            self.animate();
        }
        if self
            .model
            .change
            .as_ref()
            .is_some_and(|change| change.started.elapsed().as_millis() >= 430)
        {
            self.model.change = None;
            self.dirty = true;
        }
        if self
            .model
            .press
            .is_some_and(|(_, t)| t.elapsed().as_millis() >= 320)
        {
            self.model.press = None;
            self.dirty = true;
        }
        if self
            .model
            .volume_flash
            .is_some_and(|t| t.elapsed() > Duration::from_millis(1400))
        {
            self.model.volume_flash = None;
            self.motion.retarget(self.model.page);
            self.dirty = true;
        }
        let interacting = self.interacting();
        if self.hovered
            && !interacting
            && (!self.motion.moving || self.last_action.elapsed() > Duration::from_millis(500))
            && !window::pointer_over(self.hwnd)
        {
            self.leave();
        }
        let expanded = self.model.page != Page::Compact;
        let edge = self.surface.top_edge(expanded, &self.model);
        if !self.hovered && !edge {
            self.block_hover = false;
        }
        if !expanded && !self.model.fullscreen && self.positioning.is_none() {
            if (edge || self.hovered) && !self.block_hover {
                if self.model.is_quiet() {
                    self.model.reveal(now);
                    self.motion.retarget(Page::Compact);
                    self.dirty = true;
                }
                let since = self.hover_since.get_or_insert(now);
                if now.saturating_duration_since(*since) >= Duration::from_millis(195) {
                    if let Action::Side(id) = self.hot {
                        self.act(Action::Side(id));
                    } else {
                        self.act(Action::Open);
                    }
                    if !self.hovered {
                        self.close_at = Some(now + Duration::from_millis(350));
                    }
                }
            } else {
                self.hover_since = None;
            }
        }
        // Bridge the real transparent gap between a floating island and y=0.
        if edge && !self.hovered && self.model.page.expanded() {
            self.close_at = Some(now + Duration::from_millis(300));
        }
        if self.close_at.is_some_and(|t| now >= t) && !interacting {
            self.close_at = None;
            self.act(Action::Close);
        }
        if self.model.active.is_some() {
            let before = self.model.page;
            let existed = (self.model.shape().h, self.model.sides());
            self.model.advance(
                elapsed,
                if before == Page::Banner {
                    self.hovered
                } else {
                    self.hot == Action::Dismiss
                },
            );
            if before != self.model.page || existed != (self.model.shape().h, self.model.sides()) {
                self.animate();
            }
            self.dirty = true;
        }
        if self.model.page == Page::Compact && !self.model.is_quiet() {
            let timer_changed = self.model.voice.since.is_some_and(|start| {
                let duration = now.saturating_duration_since(start);
                duration.as_secs() != duration.saturating_sub(elapsed).as_secs()
            });
            self.dirty |= match self.model.compact_activity() {
                Page::Lyrics => true,
                Page::Discord => timer_changed,
                _ => false,
            };
        }
        if self.model.page == Page::Compact
            && self.model.prefs.idle == Idle::Clock
            && !self.model.is_quiet()
            && !self.model.has_activity()
        {
            let clock = local_time();
            if self.clock != clock {
                self.clock = clock;
                self.dirty = true;
            }
        }
        if self.analyzer.is_some() {
            let values = self.audio.levels();
            let mix = 1. - (-elapsed.as_secs_f32() * 55.).exp();
            for (old, value) in self.model.levels.iter_mut().zip(values) {
                *old += (value - *old) * mix;
            }
        }
        if self.model.page == Page::Compact
            && !self.model.is_quiet()
            && self
                .model
                .sides()
                .iter()
                .any(|s| s.width > 0. && s.id == options::LYRICS)
        {
            self.dirty = true;
        }
        if self.waveform()
            || self.model.change.is_some()
            || self.model.press.is_some()
            || matches!(self.model.page, Page::Lyrics | Page::Discord)
        {
            self.dirty = true;
        }
        elapsed.as_secs_f32()
    }

    fn waveform(&self) -> bool {
        (self.model.page == Page::Player
            || (self.model.page == Page::Compact
                && !self.model.is_quiet()
                && self.model.compact_activity() == Page::Player))
            && self.model.media.as_ref().is_some_and(|p| p.playing)
    }

    fn interval(&self) -> Duration {
        if self.positioning.is_some()
            || self.motion.moving
            || (!self.model.reduced_motion && self.model.local.fading(self.last_tick))
            || self.model.pulls.iter().any(|p| p.active())
            || self.model.replaced.is_some()
            || self
                .model
                .faces
                .iter()
                .any(|p| (if p.person.active { 1. } else { 0. } - p.intensity).abs() > 0.001)
            || self.model.scrub.is_some()
            || self.model.press.is_some()
            || self.model.change.is_some()
            || self.volume_drag.is_some()
            || self.slider_drag.is_some()
        {
            return self.pacer.interval;
        }
        if self.waveform()
            || self.model.page == Page::Lyrics
            || (self.model.page == Page::Compact
                && !self.model.is_quiet()
                && self.model.compact_activity() == Page::Lyrics)
        {
            return self.pacer.interval.max(Duration::from_secs_f64(1. / 60.));
        }
        let ms = if self.model.tools.timer.running.is_some() && self.model.page == Page::Focus {
            40
        } else if self.model.active.is_some() || self.model.page == Page::Hud {
            35
        } else if self.hover_since.is_some() {
            16
        } else if self.model.page == Page::Compact || self.close_at.is_some() {
            25
        } else if self.model.page == Page::Banner && !self.hovered {
            32
        } else {
            500
        };
        Duration::from_millis(
            if self.model.prefs.options.layouts[options::PASTE] != options::Mode::Off {
                ms.min(24)
            } else {
                ms.min(170)
            },
        )
    }

    fn paint(&mut self, now: Instant, dt: f32) -> Result<()> {
        let track = !self.hovered && !self.interacting() && self.model.tracks_magnet();
        let redraw = self.dirty || self.motion.moving;
        if !redraw && !track && !self.model.pulls.iter().any(|p| p.active()) {
            return Ok(());
        }
        // Sample once. The destination can already be compact while the
        // visible outline is still returning to its original position.
        let frame = self.motion.sample(&self.model, now);
        let cursor = if track {
            self.surface.cursor(&self.model, frame)
        } else {
            None
        };
        let pulled = self.model.magnet(cursor, frame, dt);
        if redraw || pulled || self.motion.moving {
            if !self.motion.moving {
                self.model.leaving = None;
            }
            self.surface
                .draw(self.hwnd, &self.model, frame, self.hot, &self.clock)?;
            self.dirty = false;
        }
        Ok(())
    }
    fn run(&mut self, tray: &mut tray::Tray) -> Result<()> {
        self.sync_events(Instant::now(), false);
        self.paint(Instant::now(), 0.)?;
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        let mut deadline = Instant::now();
        let mut msg = MSG::default();
        loop {
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                if msg.hwnd == self.hwnd {
                    match msg.message {
                        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP => {
                            self.mouse(&msg)
                        }
                        WM_MOUSELEAVE => self.leave(),
                        WM_MOUSEWHEEL => self.turn((msg.wParam >> 16) as i16 as i32),
                        WM_CLIPBOARDUPDATE => {
                            if let Some(id) = self.signals.clip() {
                                self.indicate(id);
                            }
                        }
                        audio::UPDATE => self.volume_event(),
                        lyrics::UPDATE => {
                            if let Some(l) = self.lyrics.latest() {
                                self.model.lyrics = l;
                                self.dirty = true;
                            }
                        }
                        discord::UPDATE => {
                            if let Some(mut v) = self.discord.rx.try_iter().last() {
                                let was = (
                                    self.model.is_quiet(),
                                    self.model.compact_activity(),
                                    self.model.sides(),
                                );
                                if self.model.prefs.discord {
                                    voice_clock::reconcile(&self.model.voice, &mut v);
                                    if self.model.tab == 7
                                        && self.model.voice.clock_key != v.clock_key
                                    {
                                        self.model.tab = 5;
                                    }
                                    if v.connected && !self.linked {
                                        self.linked = true;
                                        self.save();
                                    }
                                    if self.model.voice.since.is_some()
                                        && v.since.is_none()
                                        && self.model.selection == Some(Page::Discord)
                                    {
                                        self.model.selection = None;
                                    }
                                    self.model.faces = v
                                        .people
                                        .iter()
                                        .map(|person| {
                                            let intensity = self
                                                .model
                                                .faces
                                                .iter()
                                                .find(|f| f.person.id == person.id)
                                                .map_or(0., |f| f.intensity);
                                            discord::Face {
                                                person: person.clone(),
                                                intensity,
                                            }
                                        })
                                        .collect();
                                    let old = &self.model.voice;
                                    if self.model.prefs.hide
                                        && (old.room != v.room
                                            || old.members != v.members
                                            || (old.speakers != v.speakers
                                                && !v.speakers.is_empty()))
                                    {
                                        self.model.reveal(Instant::now());
                                    }
                                    self.model.voice = v;
                                }
                                if self.model.page == Page::Compact
                                    && was
                                        != (
                                            self.model.is_quiet(),
                                            self.model.compact_activity(),
                                            self.model.sides(),
                                        )
                                {
                                    self.animate();
                                }
                                self.dirty = true;
                            }
                        }
                        quiet::UPDATE => {
                            if let Some(state) = self.quiet.rx.try_iter().last() {
                                self.model.quiet = state;
                                self.dirty = true;
                            }
                        }
                        listener::UPDATE => self.update_notifications(),
                        media::UPDATE => self.media_event(),
                        bridge::UPDATE => self.update_events(),
                        integration::REFRESH => {
                            self.sync_events(Instant::now(), msg.wParam == 7 && msg.lParam == 0);
                            tray.sync(false);
                        }
                        window::SHELL_RESTART => tray.sync(true),
                        tray::CALLBACK => tray.click(self.hwnd, msg.lParam as u32),
                        integration::OPEN_TAB if msg.wParam <= 6 => {
                            self.act(Action::Tab(msg.wParam as u8))
                        }
                        integration::SETTING if msg.wParam == 8 => {
                            if let Some(mode) = Idle::ALL.get(msg.lParam as usize) {
                                self.act(Action::Idle(*mode));
                            }
                        }
                        integration::SETTING if msg.lParam == 0 || msg.lParam == 1 => {
                            let on = msg.lParam == 1;
                            let p = self.model.prefs;
                            match msg.wParam {
                                1 => self.act(Action::Select(if on {
                                    Style::Island
                                } else {
                                    Style::Notch
                                })),
                                2 if p.hide != on => self.act(Action::AutoHide),
                                3 if p.options.hide_full != on => self.act(Action::Option(0)),
                                4 if p.options.chime != on => self.act(Action::Option(5)),
                                5 if p.lyrics != on => self.act(Action::ToggleLyrics),
                                _ => {}
                            }
                        }
                        window::SETTINGS => self.open_settings(),
                        window::PREVIEW => self.act(Action::Preview),
                        window::LAYOUT => {
                            self.model.reduced_motion = window::reduced_motion();
                            self.motion = Motion::new(&self.model);
                            self.surface = Surface::new(self.hwnd)?;
                            self.pacer = window::Pacer::new();
                            self.dirty = true;
                        }
                        _ => unsafe {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        },
                    }
                } else {
                    unsafe {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            let now = Instant::now();
            if now >= deadline || self.dirty {
                let dt = self.tick(now);
                self.paint(now, dt)?;
                let interval = self.interval();
                if now >= deadline && now.duration_since(deadline) < interval / 2 {
                    deadline += interval;
                } else {
                    deadline = now + interval;
                }
            } else {
                deadline = deadline.min(now + self.interval());
            }
            self.pacer
                .wait(deadline.saturating_duration_since(Instant::now()));
        }
    }
}
