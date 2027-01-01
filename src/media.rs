//! The Windows media session is the only source of metadata and control.
//! Decode artwork and wait for the player on an MTA, never on the UI thread.
use crate::model::Logo;
use std::{
    ptr::null,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs, SessionsChangedEventArgs,
        TimelinePropertiesChangedEventArgs,
    },
    Win32::{
        Graphics::Imaging::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream},
            WinRT::*,
        },
    },
    core::Result,
};
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND},
    System::SystemInformation::GetSystemTimeAsFileTime,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const UPDATE: u32 = WM_APP + 5;
const SECOND: f64 = 10_000_000.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Previous,
    Toggle,
    Next,
    Seek(u16),
}

#[derive(Default)]
pub struct Track {
    pub source: &'static str,
    pub album: String,
    pub title: String,
    pub artist: String,
    pub art: Option<Arc<Logo>>,
    pub color: u32,
}

#[derive(Clone)]
pub struct Playback {
    pub track: Arc<Track>,
    pub playing: bool,
    pub toggle: bool,
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
    pub duration: f64,
    pub position: f64,
    pub sampled: Instant,
    pub rate: f64,
    pub start: i64,
}

impl Playback {
    pub fn elapsed(&self, now: Instant) -> f64 {
        let delta = if self.playing {
            now.saturating_duration_since(self.sampled).as_secs_f64() * self.rate
        } else {
            0.
        };
        (self.position + delta).clamp(0., self.duration)
    }
    pub fn allows(&self, cmd: Command) -> bool {
        match cmd {
            Command::Toggle => self.toggle,
            Command::Previous => self.previous,
            Command::Next => self.next,
            Command::Seek(_) => self.seek,
        }
    }
}

enum Request {
    Refresh,
    Artwork,
    Sessions,
    Control(Arc<Track>, Command),
    Stop,
}
pub struct Player {
    sender: Sender<Request>,
    receiver: Receiver<Option<Playback>>,
}
impl Player {
    pub fn start(hwnd: HWND) -> Self {
        let (sender, commands) = mpsc::channel();
        let (updates, receiver) = mpsc::channel();
        let signal = sender.clone();
        let window = hwnd as usize;
        std::thread::spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            let send = |value| {
                if updates.send(value).is_ok() {
                    unsafe {
                        PostMessageW(window as HWND, UPDATE, 0, 0);
                    }
                }
            };
            loop {
                if let Ok(manager) = Manager::RequestAsync().and_then(|r| r.join()) {
                    listen(manager, &signal, &commands, send);
                    break;
                }
                if matches!(
                    commands.recv_timeout(Duration::from_secs(5)),
                    Ok(Request::Stop) | Err(mpsc::RecvTimeoutError::Disconnected)
                ) {
                    break;
                }
            }
            unsafe {
                RoUninitialize();
            }
        });
        Self { sender, receiver }
    }
    pub fn command(&self, state: &Playback, command: Command) {
        if state.allows(command) {
            let _ = self
                .sender
                .send(Request::Control(state.track.clone(), command));
        }
    }
    pub fn latest(&self) -> Option<Option<Playback>> {
        self.receiver.try_iter().last()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.sender.send(Request::Stop);
    }
}

fn select(manager: &Manager) -> Option<Session> {
    let current = manager.GetCurrentSession().ok();
    let mut paused = None;
    let all = manager.GetSessions().ok();
    let sessions = all
        .iter()
        .flat_map(|v| (0..v.Size().unwrap_or(0)).filter_map(move |i| v.GetAt(i).ok()));
    for s in current.into_iter().chain(sessions) {
        match s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()) {
            Ok(Status::Playing) => return Some(s),
            Ok(Status::Paused) if paused.is_none() => paused = Some(s),
            _ => {}
        }
    }
    paused
}

// Windows may return a new COM wrapper on every query, even when the
// same source is still playing. Rebind when Windows reports a session
// change (including switching tabs within one browser), not on each tick.
fn same_source(a: &Session, b: &Session) -> bool {
    matches!((a.SourceAppUserModelId(),b.SourceAppUserModelId()),(Ok(x),Ok(y)) if x==y)
}

struct Watching {
    session: Session,
    events: [Option<i64>; 3],
    track: Option<Arc<Track>>,
    retry_art: Instant,
}
impl Watching {
    fn new(s: Session, signal: &Sender<Request>) -> Self {
        let tx = signal.clone();
        let props = s
            .MediaPropertiesChanged(
                &TypedEventHandler::<Session, MediaPropertiesChangedEventArgs>::new(move |_, _| {
                    let _ = tx.send(Request::Artwork);
                    Ok(())
                }),
            )
            .ok();
        let tx = signal.clone();
        let playing = s
            .PlaybackInfoChanged(
                &TypedEventHandler::<Session, PlaybackInfoChangedEventArgs>::new(move |_, _| {
                    let _ = tx.send(Request::Refresh);
                    Ok(())
                }),
            )
            .ok();
        let tx = signal.clone();
        let time = s
            .TimelinePropertiesChanged(&TypedEventHandler::<
                Session,
                TimelinePropertiesChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx.send(Request::Refresh);
                Ok(())
            }))
            .ok();
        Self {
            session: s,
            events: [props, playing, time],
            track: None,
            retry_art: Instant::now(),
        }
    }
    fn read(&mut self, refresh: bool) -> Result<Playback> {
        let s = &self.session;
        let now = Instant::now();
        if refresh || self.track.is_none() || now >= self.retry_art {
            let props = s.TryGetMediaPropertiesAsync()?.join()?;
            let mut title = clean(props.Title()?);
            let mut artist = clean(props.Artist()?);
            if title.is_empty() {
                title = "Now Playing".into();
            }
            if artist.is_empty() {
                artist = clean(props.Subtitle().unwrap_or_default());
            }
            if artist.is_empty() {
                artist = clean(props.AlbumArtist().unwrap_or_default());
            }
            if artist.is_empty() {
                artist = source_name(&s.SourceAppUserModelId()?.to_string_lossy()).into();
            }
            if refresh
                || self
                    .track
                    .as_ref()
                    .is_none_or(|t| t.title != title || t.artist != artist || t.art.is_none())
            {
                let art = cover(&props).ok().map(Arc::new);
                let color = art.as_deref().map(accent).unwrap_or(0xd0c8ff);
                self.track = Some(Arc::new(Track {
                    source: source_name(&s.SourceAppUserModelId()?.to_string_lossy()),
                    album: clean(props.AlbumTitle().unwrap_or_default()),
                    title,
                    artist,
                    art,
                    color,
                }));
            }
            self.retry_art = now
                + Duration::from_secs(if self.track.as_ref().is_some_and(|t| t.art.is_some()) {
                    8
                } else {
                    3
                });
        }
        let info = s.GetPlaybackInfo()?;
        let controls = info.Controls()?;
        let playing = info.PlaybackStatus()? == Status::Playing;
        let rate = info
            .PlaybackRate()
            .and_then(|v| v.Value())
            .ok()
            .filter(|r| r.is_finite() && *r > 0.)
            .unwrap_or(1.);
        let mut state = Playback {
            track: self.track.clone().unwrap(),
            playing,
            rate,
            toggle: controls.IsPlayPauseToggleEnabled().unwrap_or(false)
                || if playing {
                    controls.IsPauseEnabled().unwrap_or(false)
                } else {
                    controls.IsPlayEnabled().unwrap_or(false)
                },
            previous: controls.IsPreviousEnabled().unwrap_or(false),
            next: controls.IsNextEnabled().unwrap_or(false),
            seek: false,
            duration: 0.,
            position: 0.,
            start: 0,
            sampled: Instant::now(),
        };
        if let Ok(t) = s.GetTimelineProperties() {
            state.start = t.StartTime().unwrap_or_default().Duration;
            let end = t.EndTime().unwrap_or_default().Duration;
            let pos = t.Position().unwrap_or_default().Duration;
            let length = end.saturating_sub(state.start) as f64 / SECOND;
            if length > 0. && length < 86400. * 30. {
                state.duration = length;
                let offset = pos.saturating_sub(state.start) as f64 / SECOND;
                let last = t.LastUpdatedTime().unwrap_or_default().UniversalTime;
                let lag = if playing && last > 0 {
                    age(last) * rate
                } else {
                    0.
                };
                state.position = (offset + lag).clamp(0., length);
                state.seek = controls.IsPlaybackPositionEnabled().unwrap_or(false);
            }
        }
        Ok(state)
    }
    fn dispatch(&self, state: &Playback, cmd: Command) -> Result<bool> {
        let s = &self.session;
        if !state.allows(cmd) {
            return Ok(false);
        }
        match cmd {
            Command::Previous => s.TrySkipPreviousAsync()?.join(),
            Command::Next => s.TrySkipNextAsync()?.join(),
            Command::Toggle => {
                if s.GetPlaybackInfo()?
                    .Controls()?
                    .IsPlayPauseToggleEnabled()
                    .unwrap_or(false)
                {
                    s.TryTogglePlayPauseAsync()?.join()
                } else if state.playing {
                    s.TryPauseAsync()?.join()
                } else {
                    s.TryPlayAsync()?.join()
                }
            }
            Command::Seek(fraction) => {
                let pos = state.start.saturating_add(
                    (state.duration * SECOND * fraction.min(10000) as f64 / 10000.).round() as i64,
                );
                s.TryChangePlaybackPositionAsync(pos)?.join()
            }
        }
    }
}
impl Drop for Watching {
    fn drop(&mut self) {
        if let Some(t) = self.events[0] {
            let _ = self.session.RemoveMediaPropertiesChanged(t);
        }
        if let Some(t) = self.events[1] {
            let _ = self.session.RemovePlaybackInfoChanged(t);
        }
        if let Some(t) = self.events[2] {
            let _ = self.session.RemoveTimelinePropertiesChanged(t);
        }
    }
}

fn listen(
    manager: Manager,
    tx: &Sender<Request>,
    requests: &Receiver<Request>,
    send: impl Fn(Option<Playback>),
) {
    let signal = tx.clone();
    let current = manager
        .CurrentSessionChanged(
            &TypedEventHandler::<Manager, CurrentSessionChangedEventArgs>::new(move |_, _| {
                let _ = signal.send(Request::Sessions);
                Ok(())
            }),
        )
        .ok();
    let signal = tx.clone();
    let sessions = manager
        .SessionsChanged(
            &TypedEventHandler::<Manager, SessionsChangedEventArgs>::new(move |_, _| {
                let _ = signal.send(Request::Sessions);
                Ok(())
            }),
        )
        .ok();
    let mut watched: Option<Watching> = None;
    let mut last: Option<Playback> = None;
    let mut rebind = false;
    let mut refresh = false;
    let mut missing = None;
    'worker: loop {
        if let Some(s) = select(&manager) {
            if rebind
                || watched
                    .as_ref()
                    .is_none_or(|w| !same_source(&w.session, &s))
            {
                watched = Some(Watching::new(s, tx));
                last = None;
            }
            rebind = false;
            if let Ok(state) = watched.as_mut().unwrap().read(refresh) {
                send(Some(state.clone()));
                last = Some(state);
                missing = None;
            } else {
                rebind = true;
                missing.get_or_insert_with(Instant::now);
            }
        } else if watched.is_some() {
            missing.get_or_insert_with(Instant::now);
        }
        if missing.is_some_and(|since| since.elapsed() > Duration::from_millis(450)) {
            watched = None;
            last = None;
            missing = None;
            send(None);
        }
        refresh = false;
        let wait = if missing.is_some() {
            500
        } else if watched.is_some() {
            1200
        } else {
            2400
        };
        let first = requests.recv_timeout(Duration::from_millis(wait)).ok();
        for msg in first.into_iter().chain(requests.try_iter()) {
            match msg {
                Request::Control(target, cmd) => {
                    if let (Some(w), Some(state)) = (&watched, &last)
                        && Arc::ptr_eq(&target, &state.track)
                    {
                        let _ = w.dispatch(state, cmd);
                    }
                }
                Request::Stop => break 'worker,
                Request::Sessions => rebind = true,
                Request::Artwork => refresh = true,
                Request::Refresh => {}
            }
        }
    }
    if let Some(t) = current {
        let _ = manager.RemoveCurrentSessionChanged(t);
    }
    if let Some(t) = sessions {
        let _ = manager.RemoveSessionsChanged(t);
    }
}

fn age(timestamp: i64) -> f64 {
    let mut t = FILETIME::default();
    unsafe {
        GetSystemTimeAsFileTime(&mut t);
    }
    let ticks = ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64;
    (ticks.saturating_sub(timestamp) as f64 / SECOND).max(0.)
}
fn clean(text: windows::core::HSTRING) -> String {
    text.to_string_lossy()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}
fn source_name(id: &str) -> &'static str {
    let id = id.to_ascii_lowercase();
    if id.contains("spotify") {
        "Spotify"
    } else if id.contains("youtube") {
        "YouTube"
    } else if id.contains("chrome") {
        "Chrome"
    } else if id.contains("msedge") {
        "Microsoft Edge"
    } else if id.contains("firefox") {
        "Firefox"
    } else {
        "Media"
    }
}

fn cover(props: &Properties) -> Result<Logo> {
    let source = props.Thumbnail()?.OpenReadAsync()?.join()?;
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&source)?;
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = factory
            .CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnLoad)?
            .GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let side = w.min(h);
        let crop = factory.CreateBitmapClipper()?;
        crop.Initialize(
            &frame,
            &WICRect {
                X: ((w - side) / 2) as i32,
                Y: ((h - side) / 2) as i32,
                Width: side as i32,
                Height: side as i32,
            },
        )?;
        let scale = factory.CreateBitmapScaler()?;
        let size = side.min(160);
        scale.Initialize(&crop, size, size, WICBitmapInterpolationModeFant)?;
        let image = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &scale)?;
        let mut bgra = vec![0; (size * size * 4) as usize];
        image.CopyPixels(null(), size * 4, &mut bgra)?;
        Ok(Logo {
            width: size,
            height: size,
            bgra,
        })
    }
}

// Favor saturated pixels while ignoring dark letterboxing and white lettering.
fn accent(img: &Logo) -> u32 {
    let mut sum = [0f32; 3];
    let mut total = 0.;
    for &[b, g, r, a] in img.bgra.as_chunks::<4>().0.iter().step_by(3) {
        let hi = r.max(g).max(b);
        let lo = r.min(g).min(b);
        if a < 160 || hi < 48 || lo > 218 {
            continue;
        }
        let weight = (hi - lo) as f32 + 10.;
        for (channel, value) in sum.iter_mut().zip([r, g, b]) {
            *channel += weight * value as f32;
        }
        total += weight;
    }
    if total < 1. {
        return 0xd0d0d5;
    }
    let max = sum[0].max(sum[1]).max(sum[2]);
    sum.into_iter()
        .fold(0, |rgb, v| (rgb << 8) | (55. + 200. * v / max) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn artwork_tint_preserves_main_color() {
        assert_eq!(
            accent(&Logo {
                width: 1,
                height: 1,
                bgra: vec![0, 0, 255, 255]
            }),
            0xff3737
        );
        assert_eq!(
            accent(&Logo {
                width: 1,
                height: 1,
                bgra: vec![0; 4]
            }),
            0xd0d0d5
        );
    }
}

/// Optional read-only check of the media sources on this desktop.
/// Keep all titles, artists, and media images out of the test output.
#[cfg(test)]
#[test]
#[ignore = "inspects current Windows media sessions without sending controls"]
fn check_available_players() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let manager = Manager::RequestAsync()?.join()?;
    let active = select(&manager);
    let all = manager.GetSessions()?;
    let (tx, _) = mpsc::channel();
    for i in 0..all.Size()? {
        let s = all.GetAt(i)?;
        let selected = active.as_ref().is_some_and(|a| same_source(a, &s));
        let id = s.SourceAppUserModelId()?.to_string_lossy();
        let player = source_name(&id);
        let mut watcher = Watching::new(s, &tx);
        let state = watcher.read(true)?;
        println!(
            "Player {player}, selected {selected}, active {}, decoded artwork {}, toggle {}, seek {}, progress in range {}",
            state.playing,
            state.track.art.is_some(),
            state.toggle,
            state.seek,
            (0.0..state.duration).contains(&state.position)
        );
    }
    Ok(())
}
