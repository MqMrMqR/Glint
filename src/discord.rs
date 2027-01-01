//! Authorized Discord RPC over the local desktop IPC pipe.
use crate::{avatars, oauth};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::io::AsRawHandle,
    ptr::null_mut,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::System::WinRT::*;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::{
        Pipes::{GetNamedPipeServerProcessId, PeekNamedPipe},
        Threading::*,
    },
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const UPDATE: u32 = WM_APP + 8;
#[derive(Default, Clone, PartialEq)]
pub struct Voice {
    pub people: Vec<Participant>,
    pub room: Option<String>,
    pub since: Option<Instant>,
    pub carry: Duration,
    pub synced: bool,
    pub channel_checked: bool,
    pub clock_key: u64,
    pub speakers: Vec<String>,
    pub members: usize,
    pub connected: bool,
    pub status: &'static str,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Participant {
    pub id: String,
    pub path: Option<String>,
    pub name: String,
    pub active: bool,
    pub avatar: Option<std::sync::Arc<crate::model::Logo>>,
}
pub struct Face {
    pub person: Participant,
    pub intensity: f32,
}
impl Voice {
    pub fn elapsed(&self, now: Instant) -> Option<Duration> {
        self.since
            .map(|t| self.carry + now.saturating_duration_since(t))
    }
}
#[derive(Default)]
struct Call {
    id: String,
    users: BTreeMap<String, (String, Option<String>)>,
    talking: BTreeSet<String>,
    voice: Voice,
}
pub(crate) fn name(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(120)
        .collect()
}
impl Call {
    fn user(&mut self, data: &Value) {
        let user = &data["user"];
        if let Some(id) = user["id"].as_str() {
            let display = [&data["nick"], &user["global_name"], &user["username"]]
                .into_iter()
                .filter_map(|v| v.as_str())
                .find(|s| !s.is_empty())
                .unwrap_or("Participant");
            self.users
                .insert(id.into(), (name(display), avatars::path(user)));
        }
    }
    fn room(&mut self, data: &Value) {
        let id = data["id"].as_str().unwrap_or("");
        if id != self.id {
            self.talking.clear();
            self.voice.since = (!id.is_empty()).then(Instant::now);
            self.id = id.into();
        }
        self.voice.room =
            (!id.is_empty()).then(|| name(data["name"].as_str().unwrap_or("Voice call")));
        self.users.clear();
        if let Some(users) = data["voice_states"].as_array() {
            for u in users {
                self.user(u);
            }
        }
        self.talking.retain(|id| self.users.contains_key(id));
        self.update();
    }
    fn event(&mut self, evt: &str, d: &Value) {
        if self.id.is_empty() || d["channel_id"].as_str().is_some_and(|id| id != self.id) {
            return;
        }
        let id = d["user_id"]
            .as_str()
            .or_else(|| d["user"]["id"].as_str())
            .unwrap_or("");
        match evt {
            "SPEAKING_START" if !id.is_empty() => {
                self.talking.insert(id.into());
            }
            "SPEAKING_STOP" => {
                self.talking.remove(id);
            }
            "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE" => self.user(d),
            "VOICE_STATE_DELETE" => {
                self.users.remove(id);
                self.talking.remove(id);
            }
            _ => {}
        }
        self.update();
    }
    fn update(&mut self) {
        self.voice.members = self.users.len();
        self.voice.people = self
            .users
            .iter()
            .map(|(id, (name, path))| Participant {
                id: id.clone(),
                path: path.clone(),
                name: name.clone(),
                active: self.talking.contains(id),
                avatar: None,
            })
            .collect();
        self.voice.speakers = self
            .talking
            .iter()
            .filter_map(|id| self.users.get(id).map(|u| u.0.clone()))
            .collect();
    }
}
pub struct Discord {
    pub rx: mpsc::Receiver<Voice>,
    tx: mpsc::Sender<(u64, bool)>,
    portraits: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Discord {
    pub fn start(hwnd: HWND, id: u64, enabled: bool, pictures: bool) -> Self {
        let portraits = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(pictures));
        let images = portraits.clone();
        let (tx, requests) = mpsc::channel::<(u64, bool)>();
        let (updates, rx) = mpsc::channel();
        let target = hwnd as usize;
        std::thread::spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            let started = Instant::now();
            let diagnostics = std::env::args_os().any(|arg| arg == "--discord-status");
            let mut old = None;
            let mut send = |v: &Voice| {
                if old.as_ref() != Some(v) {
                    if diagnostics && started.elapsed() < Duration::from_secs(180) {
                        use std::io::Write;
                        let mut out = std::io::stdout().lock();
                        let _ = writeln!(
                            out,
                            "{} | voice={} members={} avatars={} speaking={}",
                            v.status,
                            v.room.is_some(),
                            v.members,
                            v.people.iter().filter(|p| p.avatar.is_some()).count(),
                            v.speakers.len()
                        );
                        let _ = out.flush();
                    }
                    old = Some(v.clone());
                    let _ = updates.send(v.clone());
                    unsafe {
                        PostMessageW(target as HWND, UPDATE, 0, 0);
                    }
                }
            };
            let mut interactive = !enabled;
            let mut next = (enabled && id != 0).then_some((id, true));
            while let Some((client, on)) = next.take().or_else(|| requests.recv().ok()) {
                if !on || client == 0 {
                    oauth::forget(client);
                    send(&Voice::default());
                    continue;
                }
                send(&Voice {
                    status: "Connecting to Discord…",
                    ..Default::default()
                });
                let mut token = None;
                let mut disconnected = false;
                let result = rpc(client, interactive, &mut token, &images, &mut send, || {
                    match requests.try_recv() {
                        Ok(request) => next = Some(request),
                        Err(mpsc::TryRecvError::Disconnected) => disconnected = true,
                        _ => {}
                    }
                    disconnected || next.is_some()
                });
                interactive = true;
                if disconnected {
                    break;
                }
                if let Err(status) = result {
                    send(&Voice {
                        status,
                        ..Default::default()
                    });
                    if status == OFF {
                        match requests.recv_timeout(Duration::from_secs(6)) {
                            Ok(cmd) => next = Some(cmd),
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                interactive = false;
                                next = Some((client, true));
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
            unsafe {
                RoUninitialize();
            }
        });
        Self { rx, tx, portraits }
    }
    pub fn pictures(&self, on: bool) {
        self.portraits
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn connect(&self, id: u64, on: bool) {
        let _ = self.tx.send((id, on));
    }
}

type Rpc<T> = std::result::Result<T, &'static str>;
const OFF: &str = "Open Discord desktop";
struct Pipe {
    f: File,
    nonce: u64,
}
fn process_session(file: &File) -> u64 {
    unsafe {
        let mut pid = 0;
        if GetNamedPipeServerProcessId(file.as_raw_handle(), &mut pid) == 0 {
            return 0;
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return 0;
        }
        let mut start = Default::default();
        let mut end = Default::default();
        let mut kernel = Default::default();
        let mut user = Default::default();
        let ok = GetProcessTimes(p, &mut start, &mut end, &mut kernel, &mut user);
        CloseHandle(p);
        if ok == 0 {
            0
        } else {
            (start.dwHighDateTime as u64) << 32 | start.dwLowDateTime as u64
        }
    }
}
fn trusted(file: &File) -> bool {
    unsafe {
        let mut pid = 0;
        if GetNamedPipeServerProcessId(file.as_raw_handle(), &mut pid) == 0 {
            return false;
        }
        is_discord(pid)
    }
}
pub(crate) fn is_discord(pid: u32) -> bool {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return false;
        }
        let mut image = [0u16; 1024];
        let mut size = image.len() as u32;
        let ok = QueryFullProcessImageNameW(p, 0, image.as_mut_ptr(), &mut size);
        CloseHandle(p);
        if ok == 0 {
            return false;
        }
        let path = String::from_utf16_lossy(&image[..size as usize]).to_ascii_lowercase();
        let Ok(root) = std::env::var("LOCALAPPDATA") else {
            return false;
        };
        ["discord", "discordptb", "discordcanary"]
            .iter()
            .any(|dir| {
                path.starts_with(&format!("{}\\{}\\app-", root.to_ascii_lowercase(), dir))
                    && path.ends_with(&format!("\\{dir}.exe"))
            })
    }
}
impl Pipe {
    fn open() -> Rpc<Self> {
        for i in 0..10 {
            if let Ok(f) = OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\?\pipe\discord-ipc-{i}"))
                && trusted(&f)
            {
                return Ok(Self { f, nonce: 0 });
            }
        }
        Err(OFF)
    }
    fn write(&mut self, op: u32, body: &Value) -> Rpc<()> {
        let payload = body.to_string();
        let mut packet = op.to_le_bytes().to_vec();
        packet.extend((payload.len() as u32).to_le_bytes());
        packet.extend(payload.as_bytes());
        self.f.write_all(&packet).map_err(|_| OFF)
    }
    fn cmd(&mut self, cmd: &str, args: Value, event: Option<&str>) -> Rpc<()> {
        self.nonce += 1;
        let mut msg = json!({"cmd":cmd,"args":args,"nonce":self.nonce.to_string()});
        if let Some(evt) = event {
            msg["evt"] = json!(evt);
        }
        self.write(1, &msg)
    }
    fn next(&mut self) -> Rpc<Option<Value>> {
        let mut n = 0;
        if unsafe {
            PeekNamedPipe(
                self.f.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut n,
                null_mut(),
            )
        } == 0
        {
            return Err(OFF);
        }
        if n < 8 {
            return Ok(None);
        }
        let mut head = [0u8; 8];
        self.f.read_exact(&mut head).map_err(|_| OFF)?;
        let op = u32::from_le_bytes(head[..4].try_into().unwrap());
        let size = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        if size > 1024 * 1024 {
            return Err(OFF);
        }
        let mut bytes = vec![0; size];
        self.f.read_exact(&mut bytes).map_err(|_| OFF)?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| OFF)?;
        if op == 2 {
            return Err(match data["code"].as_i64() {
                Some(4000) => "Check the application ID",
                Some(4001) => "Check the RPC origin",
                Some(4002) => "Discord rate limit. Retry later",
                Some(4003) => "Grant expired. Reconnect",
                Some(4004) => "Discord RPC version mismatch",
                _ => OFF,
            });
        }
        if op == 3 {
            self.write(4, &data)?;
            return Ok(None);
        }
        Ok((op == 1).then_some(data))
    }
}
// Never show raw Discord errors, payloads or authorization parameters.
fn rpc_error(cmd: &str, data: &Value) -> &'static str {
    let code = data["code"].as_i64();
    let message = data["message"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let has = |text: &str| message.contains(text);
    let status = match code {
        _ if has("redirect") => "Check OAuth redirect settings",
        _ if has("tester") || has("whitelist") || has("allowlist") => {
            "Discord tester access required"
        }
        _ if has("consent_required") || has("interaction_required") || has("prompt") => {
            "Approval needed. Reconnect"
        }
        _ if has("code_challenge") || has("pkce") => "Check PKCE settings",
        _ if has("scope") => "Discord rejected the requested scopes",
        _ if has("denied") || has("cancel") => "Authorization declined",
        Some(4007) => "Check the application ID",
        Some(4008) => "Check the RPC origin",
        Some(4006) => "Discord access not granted",
        Some(4000) => "Invalid Discord request",
        Some(4002) => "Discord rate limit. Retry later",
        _ if cmd == "SUBSCRIBE" => "Voice events unavailable",
        _ if cmd == "GET_SELECTED_VOICE_CHANNEL" => "Voice channel access unavailable",
        _ if cmd == "AUTHORIZE" => "Discord authorization failed",
        _ => "Discord RPC request failed",
    };
    if std::env::args_os().any(|arg| arg == "--discord-status") {
        let stage = match cmd {
            "SUBSCRIBE" | "GET_SELECTED_VOICE_CHANNEL" | "AUTHORIZE" => cmd,
            _ => "RPC",
        };
        let _ = writeln!(
            std::io::stdout().lock(),
            "{stage} error {code:?} | {status}"
        );
    }
    status
}
fn authorize(client: &str, challenge: &str, interactive: bool) -> Value {
    json!({
        "client_id":client,
        "scope":["rpc","rpc.voice.read"],
        "response_type":"code",
        "prompt": if interactive { "consent" } else { "none" },
        "code_challenge":challenge,
        "code_challenge_method":"S256"
    })
}
fn rpc(
    client_id: u64,
    interactive: bool,
    token: &mut Option<String>,
    images: &std::sync::atomic::AtomicBool,
    send: &mut impl FnMut(&Voice),
    mut cancelled: impl FnMut() -> bool,
) -> Rpc<()> {
    let mut pipe = Pipe::open()?;
    let client = client_id.to_string();
    let mut verifier = None;
    let mut pictures = avatars::Avatars::new();
    let mut next_avatar_check = Instant::now();
    pipe.write(0, &json!({"v":1,"client_id":client}))?;
    let client_session = process_session(&pipe.f);
    let mut user = String::new();
    let mut call = Call::default();
    let mut last = Instant::now();
    let mut asked = false;
    loop {
        if cancelled() {
            return Ok(());
        }
        if !call.voice.connected && last.elapsed() > Duration::from_secs(180) {
            return Err("Authorization timed out");
        }
        if call.voice.connected && last.elapsed() > Duration::from_secs(15) {
            pipe.cmd("GET_SELECTED_VOICE_CHANNEL", json!({}), None)?;
            last = Instant::now();
        }
        if call.voice.connected && Instant::now() >= next_avatar_check {
            if pictures.apply(
                &mut call.voice,
                images.load(std::sync::atomic::Ordering::Relaxed),
            ) {
                send(&call.voice);
            }
            next_avatar_check = Instant::now() + Duration::from_millis(150);
        }
        let Some(v) = pipe.next()? else {
            std::thread::sleep(Duration::from_millis(32));
            continue;
        };
        let evt = v["evt"].as_str().unwrap_or("");
        let cmd = v["cmd"].as_str().unwrap_or("");
        let d = &v["data"];
        if evt == "ERROR" {
            if cmd == "AUTHENTICATE" {
                oauth::forget(client_id);
                return Err("Grant expired. Reconnect");
            }
            if cmd == "UNSUBSCRIBE" {
                continue;
            }
            return Err(rpc_error(cmd, d));
        }
        match (cmd, evt) {
            ("DISPATCH", "READY") if !asked => {
                asked = true;
                if token.is_none() {
                    *token = oauth::refresh(client_id);
                }
                if cancelled() {
                    return Ok(());
                }
                if let Some(t) = token.as_ref() {
                    pipe.cmd("AUTHENTICATE", json!({"access_token":t}), None)?;
                } else {
                    let (challenge, v) =
                        oauth::pkce().map_err(|_| "Could not start authorization")?;
                    verifier = Some(v);
                    send(&Voice {
                        status: if interactive {
                            "Approve in Discord"
                        } else {
                            "Restoring access…"
                        },
                        ..Default::default()
                    });
                    let fields = authorize(&client, &challenge, interactive);
                    pipe.cmd("AUTHORIZE", fields, None)?;
                }
            }
            ("AUTHORIZE", _) => {
                let code = d["code"].as_str().ok_or("Authorization declined")?;
                let v = verifier.take().ok_or("Unexpected response")?;
                let access = oauth::authorize(client_id, code, &v)?;
                pipe.cmd("AUTHENTICATE", json!({"access_token":access}), None)?;
                *token = Some(access);
            }
            ("AUTHENTICATE", _) => {
                user = d["user"]["id"].as_str().unwrap_or_default().to_owned();
                call.voice.connected = true;
                call.voice.status = "Connected to Discord";
                pipe.cmd("SUBSCRIBE", json!({}), Some("VOICE_CHANNEL_SELECT"))?;
                pipe.cmd("GET_SELECTED_VOICE_CHANNEL", json!({}), None)?;
            }
            ("DISPATCH", "VOICE_CHANNEL_SELECT") => {
                pipe.cmd("GET_SELECTED_VOICE_CHANNEL", json!({}), None)?
            }
            ("GET_SELECTED_VOICE_CHANNEL", _) => {
                let old = call.id.clone();
                call.room(d);
                call.voice.channel_checked = true;
                call.voice.clock_key = if client_session != 0 && !call.id.is_empty() {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::hash::DefaultHasher::new();
                    (client_id, client_session, &user, &call.id).hash(&mut h);
                    h.finish()
                } else {
                    0
                };
                if old != call.id {
                    for evt in [
                        "VOICE_STATE_CREATE",
                        "VOICE_STATE_UPDATE",
                        "VOICE_STATE_DELETE",
                        "SPEAKING_START",
                        "SPEAKING_STOP",
                    ] {
                        if !old.is_empty() {
                            pipe.cmd("UNSUBSCRIBE", json!({"channel_id":old}), Some(evt))?;
                        }
                        if !call.id.is_empty() {
                            pipe.cmd("SUBSCRIBE", json!({"channel_id":call.id}), Some(evt))?;
                        }
                    }
                }
            }
            ("DISPATCH", _) => call.event(evt, d),
            _ => {}
        }
        if call.voice.connected {
            pictures.apply(
                &mut call.voice,
                images.load(std::sync::atomic::Ordering::Relaxed),
            );
            send(&call.voice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authorization_and_error_states() {
        assert_eq!(authorize("1", "test", true)["prompt"], "consent");
        assert_eq!(authorize("1", "test", false)["prompt"], "none");
        assert_eq!(
            rpc_error(
                "AUTHORIZE",
                &json!({"code":5000,"message":"Invalid redirect_uri"})
            ),
            "Check OAuth redirect settings"
        );
        assert_eq!(
            rpc_error("AUTHORIZE", &json!({"message":"consent_required"})),
            "Approval needed. Reconnect"
        );
        assert_eq!(
            rpc_error("AUTHORIZE", &json!({"message":"not a tester"})),
            "Discord tester access required"
        );
    }
    #[test]
    fn same_name_speakers_have_distinct_ids() {
        let mut call = Call::default();
        call.room(&json!({"id":"2","voice_states":[{"user":{"id":"41","username":"Sam"}},{"user":{"id":"42","username":"Sam"}}]}));
        call.event("SPEAKING_START", &json!({"user_id":"42"}));
        assert!(!call.voice.people[0].active && call.voice.people[1].active);
        call.event("VOICE_STATE_DELETE", &json!({"user":{"id":"42"}}));
        assert!(call.voice.speakers.is_empty());
    }
    #[test]
    fn switching_voice_rooms_and_speakers() {
        let mut call = Call::default();
        let room = json!({"id":"1","name":"Studio","voice_states":[{"nick":"Sam","user":{"id":"7"}},{"user":{"id":"4","username":"Jo"}}]});
        call.room(&room);
        let joined = call.voice.since;
        call.event("SPEAKING_START", &json!({"user_id":"7"}));
        call.event("SPEAKING_START", &json!({"user_id":"4"}));
        call.room(&room);
        assert_eq!(call.voice.since, joined);
        assert_eq!(call.voice.speakers, ["Jo", "Sam"]);
        call.event("SPEAKING_STOP", &json!({"user_id":"4"}));
        assert_eq!(call.voice.speakers, ["Sam"]);
        call.room(&Value::Null);
        assert!(call.voice.speakers.is_empty() && call.voice.since.is_none());
    }
}

#[cfg(test)]
mod desktop_tests {
    use super::*;
    #[test]
    #[ignore = "checks availability of timing fields with a previously authorized Discord connection"]
    fn desktop_timing() -> Rpc<()> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED).map_err(|_| "Windows runtime unavailable")?;
        }
        let id = crate::oauth::configured();
        let mut pipe = Pipe::open()?;
        pipe.write(0, &json!({"v":1,"client_id":id.to_string()}))?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(14) {
            if let Some(v) = pipe.next()? {
                if v["evt"] == "ERROR" {
                    return Err("Discord rejected timing request");
                }
                let d = &v["data"];
                if v["evt"] == "READY" {
                    let grant = oauth::refresh(id).ok_or("No saved grant")?;
                    pipe.cmd("AUTHENTICATE", json!({"access_token":grant}), None)?;
                } else if v["cmd"] == "AUTHENTICATE" {
                    pipe.cmd("GET_SELECTED_VOICE_CHANNEL", json!({}), None)?;
                } else if v["cmd"] == "GET_SELECTED_VOICE_CHANNEL" || v["cmd"] == "GET_CHANNEL" {
                    let state = &d["voice_states"][0];
                    for (kind, object) in [
                        ("channel", d),
                        ("participant", state),
                        ("state", &state["voice_state"]),
                    ] {
                        let fields: Vec<_> = object
                            .as_object()
                            .into_iter()
                            .flat_map(|o| o.keys())
                            .filter(|k| {
                                k.contains("time")
                                    || k.contains("session")
                                    || k.contains("join")
                                    || k.contains("start")
                                    || k.contains("duration")
                            })
                            .collect();
                        println!("{kind} timing fields: {fields:?}");
                    }
                    if v["cmd"] == "GET_CHANNEL" || !d["id"].is_string() {
                        return Ok(());
                    }
                    pipe.cmd("GET_CHANNEL", json!({"channel_id":d["id"]}), None)?;
                }
            }
            std::thread::sleep(Duration::from_millis(35));
        }
        Err("timing query timed out")
    }
    #[test]
    #[ignore = "requires signed-in Discord desktop and the configured public client"]
    fn desktop_ready() -> Rpc<()> {
        let mut pipe = Pipe::open()?;
        pipe.write(
            0,
            &json!({"v":1,"client_id":crate::oauth::configured().to_string()}),
        )?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(7) {
            if let Some(v) = pipe.next()? {
                if v["evt"] == "READY" {
                    return Ok(());
                }
                if v["evt"] == "ERROR" {
                    return Err("Discord rejected the client");
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        Err("Desktop handshake timed out")
    }
}
