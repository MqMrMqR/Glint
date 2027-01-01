//! WASAPI render loopback. Packets live only until ReleaseBuffer. Only six
//! smoothed magnitudes and endpoint volume cross the thread boundary.
use std::{
    ptr::{null, null_mut},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Media::Audio::{
            Endpoints::{IAudioEndpointVolume, IAudioMeterInformation},
            *,
        },
        System::{Com::*, WinRT::*},
    },
    core::Result,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const UPDATE: u32 = WM_APP + 6;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Volume {
    pub level: u8,
    pub muted: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub input: bool,
    pub default: bool,
    pub selected: bool,
    pub volume: Volume,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mixer {
    pub devices: Vec<Device>,
    pub active: String,
    pub follow: bool,
    pub mic_live: bool,
}
impl Mixer {
    pub fn current(&self) -> Option<&Device> {
        self.devices
            .iter()
            .find(|d| d.id == self.active && d.selected)
    }
    pub fn other(&self, step: i8) -> Option<String> {
        let list: Vec<_> = self.devices.iter().filter(|d| d.selected).collect();
        if list.is_empty() {
            return None;
        }
        let pages = list.len().div_ceil(3);
        let next = (self.start() as i32 / 3 + i32::from(step)).rem_euclid(pages as i32);
        Some(list[next as usize * 3].id.clone())
    }
}

#[derive(Default)]
struct Selection {
    ids: Vec<String>,
    active: String,
}
impl Selection {
    fn file() -> Option<std::path::PathBuf> {
        Some(
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("Glint")
                .join("audio.json"),
        )
    }
    fn load() -> Self {
        let Some((ids, active)) = Self::file()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<(Vec<String>, String)>(&b).ok())
        else {
            return Self::default();
        };
        Self { ids, active }
    }
    fn save(&self) {
        if let Some(path) = Self::file() {
            let _ = std::fs::create_dir_all(path.parent().unwrap());
            let _ = std::fs::write(path, serde_json::json!([self.ids, self.active]).to_string());
        }
    }
    fn apply(&mut self, m: &mut Mixer) {
        m.follow = self.ids.is_empty();
        for d in &mut m.devices {
            d.selected = if m.follow {
                d.default && !d.input
            } else {
                self.ids.contains(&d.id)
            };
        }
        m.active = m
            .devices
            .iter()
            .find(|d| d.selected && d.id == self.active)
            .or_else(|| m.devices.iter().find(|d| d.selected))
            .map(|d| d.id.clone())
            .unwrap_or_default();
    }
    fn toggle(&mut self, m: &mut Mixer, id: String) {
        if !m.devices.iter().any(|d| d.id == id) {
            return;
        }
        if self.ids.is_empty() {
            self.ids = m
                .devices
                .iter()
                .filter(|d| d.selected)
                .map(|d| d.id.clone())
                .collect()
        }
        if self.ids.contains(&id) {
            self.ids.retain(|s| *s != id)
        } else {
            self.ids.push(id.clone());
            self.active = id;
        }
        self.apply(m);
        self.active = m.active.clone();
    }
}
pub enum Change {
    Level(String, u8),
    Mute(String),
    Analyze(Option<&'static str>),
    Toggle(String),
    Select(String),
    Default,
    Privacy(bool),
}
pub struct Audio {
    commands: mpsc::Sender<Change>,
    pub volume: mpsc::Receiver<Mixer>,
    bands: Arc<Mutex<[f32; 6]>>,
}
impl Audio {
    pub fn start(hwnd: HWND, mut privacy: bool) -> Self {
        let (commands, rx) = mpsc::channel();
        let (tx, volume) = mpsc::channel();
        let bands = Arc::new(Mutex::new([0.; 6]));
        let output = bands.clone();
        let target = hwnd as usize;
        std::thread::spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            let mut selection = Selection::load();
            let mut controls = Vec::new();
            let mut mixer = Mixer::default();
            let mut last = None;
            let mut analyze = None;
            let mut capture: Option<Capture> = None;
            let mut meter: Option<IAudioMeterInformation> = None;
            let mut refresh = Instant::now();
            let mut scan = refresh;
            let mut poll = refresh;
            loop {
                let now = Instant::now();
                if now >= refresh {
                    if let Ok((devices, eps)) = endpoints(privacy) {
                        controls = eps;
                        mixer = devices;
                        selection.apply(&mut mixer);
                    }
                    refresh = now + Duration::from_millis(950);
                    poll = now;
                }
                if now >= poll {
                    for (d, ep) in mixer.devices.iter_mut().zip(&controls) {
                        if let Ok(v) = ep.volume() {
                            d.volume = v
                        }
                    }
                    if last.as_ref() != Some(&mixer) {
                        last = Some(mixer.clone());
                        if tx.send(mixer.clone()).is_err() {
                            break;
                        }
                        unsafe {
                            PostMessageW(target as HWND, UPDATE, 0, 0);
                        }
                    }
                    poll = now + Duration::from_millis(55);
                }
                if let Some(source) = analyze {
                    if now >= scan {
                        if let Some(render) = route(source).or_else(|| default_device().ok()) {
                            let id = device_id(&render).unwrap_or_default();
                            if capture.as_ref().is_none_or(|c| c.id != id) {
                                meter = unsafe { render.Activate(CLSCTX_ALL, None).ok() };
                                capture = Capture::open(&render).ok();
                            }
                        } else {
                            meter = None;
                            capture = None;
                        }
                        scan = now + Duration::from_secs(3);
                    }
                    let levels = match capture.as_mut().map(Capture::read) {
                        Some(Ok(b)) => b,
                        _ => {
                            capture = None;
                            let peak = meter
                                .as_ref()
                                .and_then(|m| unsafe { m.GetPeakValue().ok() })
                                .unwrap_or(0.);
                            [peak.clamp(0., 1.).sqrt(); 6]
                        }
                    };
                    *output.lock().unwrap() = levels;
                } else {
                    capture = None;
                    meter = None;
                    *output.lock().unwrap() = [0.; 6];
                }
                match rx.recv_timeout(Duration::from_millis(if analyze.is_some() {
                    12
                } else {
                    55
                })) {
                    Ok(cmd) => {
                        let mut save = false;
                        for c in std::iter::once(cmd).chain(rx.try_iter()) {
                            match c {
                                Change::Analyze(source) => {
                                    analyze = source;
                                    scan = Instant::now();
                                }
                                Change::Privacy(on) => {
                                    privacy = on;
                                    refresh = Instant::now();
                                }
                                Change::Toggle(id) => {
                                    selection.toggle(&mut mixer, id);
                                    save = true;
                                }
                                Change::Select(id) => {
                                    selection.active = id;
                                    selection.apply(&mut mixer);
                                    save = true;
                                }
                                Change::Default => {
                                    selection = Selection::default();
                                    selection.apply(&mut mixer);
                                    save = true;
                                }
                                Change::Level(ref id, _) | Change::Mute(ref id) => {
                                    if let Some((d, ep)) = mixer
                                        .devices
                                        .iter()
                                        .zip(&controls)
                                        .find(|(d, _)| d.selected && &d.id == id)
                                    {
                                        if let Change::Level(_, n) = c {
                                            let _ = ep.set(n, d.input);
                                        } else {
                                            let _ = ep.toggle();
                                        }
                                    }
                                }
                            }
                        }
                        if save {
                            selection.save()
                        }
                        poll = Instant::now();
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
                }
            }
            drop(controls);
            drop(capture);
            drop(meter);
            unsafe {
                RoUninitialize();
            }
        });
        Self {
            commands,
            volume,
            bands,
        }
    }
    pub fn send(&self, c: Change) {
        let _ = self.commands.send(c);
    }
    pub fn levels(&self) -> [f32; 6] {
        *self.bands.lock().unwrap()
    }
}

fn default_device() -> Result<IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}
fn device_id(d: &IMMDevice) -> Result<Vec<u16>> {
    unsafe {
        let id = d.GetId()?;
        let owned = id.as_wide().to_vec();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Ok(owned)
    }
}
struct Endpoint {
    control: IAudioEndpointVolume,
}
fn friendly(device: &IMMDevice) -> Result<String> {
    use windows::Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        System::Com::StructuredStorage::PropVariantToStringAlloc,
    };
    unsafe {
        let property = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        let text = PropVariantToStringAlloc(&property)?;
        let name = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.as_ptr().cast()));
        Ok(name)
    }
}
// Session metadata only. Never initialize a capture stream on a microphone.
fn in_use(device: &IMMDevice) -> Result<bool> {
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        Ok((0..list.GetCount()?).any(|i| {
            list.GetSession(i).and_then(|s| s.GetState()).ok() == Some(AudioSessionStateActive)
        }))
    }
}
fn endpoints(privacy: bool) -> Result<(Mixer, Vec<Endpoint>)> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let mut mixer = Mixer::default();
        let mut controls = Vec::new();
        for flow in [eRender, eCapture] {
            let input = flow == eCapture;
            let default = devices
                .GetDefaultAudioEndpoint(flow, eMultimedia)
                .and_then(|d| device_id(&d))
                .unwrap_or_default();
            let Ok(list) = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
                continue;
            };
            for index in 0..list.GetCount()? {
                let Ok(d) = list.Item(index) else { continue };
                if privacy && input && !mixer.mic_live {
                    mixer.mic_live = in_use(&d).unwrap_or(false)
                }
                let Ok(id) = device_id(&d) else { continue };
                let Ok(control) = d.Activate(CLSCTX_ALL, None) else {
                    continue;
                };
                let ep = Endpoint { control };
                let Ok(volume) = ep.volume() else { continue };
                let name = friendly(&d).unwrap_or_else(|_| {
                    format!("{} {}", if input { "Input" } else { "Output" }, index + 1)
                });
                mixer.devices.push(Device {
                    input,
                    default: default == id,
                    id: String::from_utf16_lossy(&id),
                    name,
                    selected: false,
                    volume,
                });
                controls.push(ep);
            }
        }
        Ok((mixer, controls))
    }
}
impl Endpoint {
    fn volume(&self) -> Result<Volume> {
        unsafe {
            Ok(Volume {
                level: (self.control.GetMasterVolumeLevelScalar()? * 100.).round() as u8,
                muted: self.control.GetMute()?.as_bool(),
            })
        }
    }
    fn toggle(&self) -> Result<()> {
        unsafe {
            self.control
                .SetMute(!self.control.GetMute()?.as_bool(), null())
        }
    }
    fn set(&self, level: u8, input: bool) -> Result<()> {
        unsafe {
            self.control
                .SetMasterVolumeLevelScalar(level.min(100) as f32 / 100., null())?;
            if !input && level > 0 && self.control.GetMute()?.as_bool() {
                self.control.SetMute(false, null())?;
            }
            Ok(())
        }
    }
}

// Per-app routing (including virtual mixers) need not use the master output.
fn route(source: &str) -> Option<IMMDevice> {
    use windows::core::Interface;
    let exe = match source {
        "Spotify" => "spotify.exe",
        "Chrome" => "chrome.exe",
        "Microsoft Edge" => "msedge.exe",
        "Firefox" => "firefox.exe",
        "Brave" => "brave.exe",
        _ => return None,
    };
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let all = devices
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .ok()?;
        for i in 0..all.GetCount().ok()? {
            let Ok(device) = all.Item(i) else { continue };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(sessions) = manager.GetSessionEnumerator() else {
                continue;
            };
            for j in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(s) = sessions
                    .GetSession(j)
                    .and_then(|s| s.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                if s.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let Ok(id) = s.GetSessionIdentifier() else {
                    continue;
                };
                let name = String::from_utf16_lossy(id.as_wide()).to_ascii_lowercase();
                CoTaskMemFree(Some(id.as_ptr().cast()));
                if name.contains(exe) {
                    return Some(device);
                }
            }
        }
    }
    None
}
struct Capture {
    id: Vec<u16>,
    client: IAudioClient,
    reader: IAudioCaptureClient,
    channels: usize,
    bytes: usize,
    float: bool,
    bank: Bank,
}
impl Capture {
    fn open(device: &IMMDevice) -> Result<Self> {
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let fmt = *format;
            let tag = if fmt.wFormatTag == 0xfffe && fmt.cbSize >= 22 {
                let guid = (*format.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat;
                guid.data1 as u16
            } else {
                fmt.wFormatTag
            };
            let result = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                1_000_000,
                0,
                format,
                None,
            );
            CoTaskMemFree(Some(format.cast()));
            result?;
            let channels = fmt.nChannels as usize;
            let bytes = fmt.wBitsPerSample as usize / 8;
            if channels == 0
                || channels > 32
                || fmt.nBlockAlign as usize != channels * bytes
                || !matches!((tag, bytes), (3, 4) | (1, 2..=4))
            {
                return Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_INVALIDARG,
                ));
            }
            let reader = client.GetService()?;
            client.Start()?;
            Ok(Self {
                id: device_id(device)?,
                client,
                reader,
                channels,
                bytes,
                float: tag == 3,
                bank: Bank::new(fmt.nSamplesPerSec as f32),
            })
        }
    }
    fn read(&mut self) -> Result<[f32; 6]> {
        unsafe {
            for _ in 0..24 {
                if self.reader.GetNextPacketSize()? == 0 {
                    break;
                }
                let (mut data, mut frames, mut flags) = (null_mut(), 0, 0);
                self.reader
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if !data.is_null() && flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                    let stride = self.channels * self.bytes;
                    let packet = std::slice::from_raw_parts(data, frames as usize * stride);
                    for frame in packet.chunks_exact(stride) {
                        let samples = frame.chunks_exact(self.bytes).take(2);
                        for (i, s) in samples.enumerate() {
                            let value = match (self.float, self.bytes) {
                                (true, 4) => f32::from_le_bytes(s.try_into().unwrap()),
                                (_, 2) => i16::from_le_bytes(s.try_into().unwrap()) as f32 / 32768.,
                                (_, 3) => {
                                    i32::from_le_bytes([0, s[0], s[1], s[2]]) as f32 / 2147483648.
                                }
                                _ => i32::from_le_bytes(s.try_into().unwrap()) as f32 / 2147483648.,
                            };
                            self.bank.push(
                                i,
                                if value.is_finite() {
                                    value.clamp(-1., 1.)
                                } else {
                                    0.
                                },
                            );
                        }
                    }
                }
                self.reader.ReleaseBuffer(frames)?;
            }
        }
        Ok(self.bank.levels())
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

// Two independent channels prevent phase cancellation. Each constant-Q
// band-pass measures a different region of the audible spectrum.
struct Bank {
    filters: [[Filter; 6]; 2],
    peak: [f32; 6],
    envelope: [f32; 6],
}
#[derive(Clone, Copy)]
struct Filter {
    b: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}
impl Bank {
    fn new(rate: f32) -> Self {
        let filters = [75., 190., 470., 1150., 3100., 8200.].map(|freq: f32| {
            let (sin, cos) = (std::f32::consts::TAU * freq.min(rate * 0.42) / rate).sin_cos();
            let alpha = sin / 2.3;
            Filter {
                b: alpha / (1. + alpha),
                a1: -2. * cos / (1. + alpha),
                a2: (1. - alpha) / (1. + alpha),
                z1: 0.,
                z2: 0.,
            }
        });
        Self {
            filters: [filters; 2],
            peak: [0.; 6],
            envelope: [0.; 6],
        }
    }
    fn push(&mut self, channel: usize, x: f32) {
        for (f, peak) in self.filters[channel].iter_mut().zip(&mut self.peak) {
            let y = x * f.b + f.z1;
            f.z1 = f.z2 - f.a1 * y;
            f.z2 = -f.b * x - f.a2 * y;
            *peak = peak.max(y.abs());
        }
    }
    fn levels(&mut self) -> [f32; 6] {
        for i in 0..6 {
            let v = (self.peak[i] * [1.5, 1.8, 2.3, 3., 4.5, 6.][i])
                .min(1.)
                .sqrt();
            let a = if v > self.envelope[i] { 0.68 } else { 0.18 };
            self.envelope[i] += (v - self.envelope[i]) * a;
            self.peak[i] = 0.;
        }
        self.envelope
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frequency_response_and_silence() {
        for (index, hz) in [(0, 75.), (3, 1150.), (5, 8200.)] {
            let mut b = Bank::new(48000.);
            for i in 0..4800 {
                b.push(
                    0,
                    0.05 * (std::f32::consts::TAU * hz * i as f32 / 48000.).sin(),
                );
            }
            let levels = b.levels();
            assert_eq!(
                levels
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap()
                    .0,
                index
            );
            for _ in 0..48 {
                b.levels();
            }
            assert!(b.levels().iter().all(|x| *x < 0.001));
        }
    }
    #[test]
    #[ignore = "observes render endpoint levels, never changes volume"]
    fn live_meter() -> Result<()> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let default = default_device()?;
        let routed = route("Spotify");
        println!("Spotify output located: {}", routed.is_some());
        let mut capture = Capture::open(routed.as_ref().unwrap_or(&default))?;
        let mut hits = 0;
        let mut spread = false;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(15));
            let v = capture.read()?;
            if v.iter().any(|x| *x > 0.01) {
                hits += 1;
            }
            spread |= v.windows(2).any(|p| (p[0] - p[1]).abs() > 0.025);
        }
        println!("Non-silent windows: {hits}/40, distinct frequency levels: {spread}");
        Ok(())
    }
}

#[cfg(test)]
#[test]
#[ignore = "read-only endpoint diagnostics"]
fn check_outputs() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let default = device_id(&default_device()?)?;
        for i in 0..all.GetCount()? {
            let d = all.Item(i)?;
            let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
            let meter: IAudioMeterInformation = d.Activate(CLSCTX_ALL, None)?;
            let mut level = 0.0f32;
            for _ in 0..15 {
                level = level.max(meter.GetPeakValue()?);
                std::thread::sleep(Duration::from_millis(15));
            }
            println!(
                "Output {i}, default {}, muted {}, non-zero signal {}",
                default == device_id(&d)?,
                v.GetMute()?.as_bool(),
                level > 0.0001
            );
        }
    }
    Ok(())
}
#[test]
fn independent_audio_controls() {
    let mut m = Mixer {
        devices: (0..4)
            .map(|i| Device {
                id: i.to_string(),
                name: format!("Device {i}"),
                default: i == 0 || i == 2,
                input: i >= 2,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut s = Selection::default();
    s.apply(&mut m);
    assert_eq!(m.current().unwrap().id, "0");
    for i in [1, 2, 3] {
        s.toggle(&mut m, i.to_string())
    }
    assert_eq!(m.other(1).as_deref(), Some("0"));
    for i in [0, 1] {
        s.toggle(&mut m, i.to_string())
    }
    assert!(m.current().unwrap().input);
    m.devices.retain(|d| !d.input);
    s.apply(&mut m);
    assert!(m.current().is_none());
}
#[test]
#[ignore = "enumerates real devices and session state, changes no volume"]
fn live_devices() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let (m, controls) = endpoints(true)?;
    assert_eq!(m.devices.len(), controls.len());
    assert!(
        m.devices
            .iter()
            .all(|d| !d.name.is_empty() && !d.id.is_empty())
    );
    println!(
        "{} audio outputs, {} inputs, mic session active {}",
        m.devices.iter().filter(|d| !d.input).count(),
        m.devices.iter().filter(|d| d.input).count(),
        m.mic_live
    );
    Ok(())
}
