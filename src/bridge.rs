//! Versioned, local, one-way events. No network, external assets or callbacks.
use crate::{
    activity::Spec,
    model::{Model, Notice},
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::Read,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND, System::DataExchange::COPYDATASTRUCT, UI::WindowsAndMessaging::*,
};
pub const UPDATE: u32 = WM_APP + 12;
const MAGIC: usize = 0x474c4901;
const LIMIT: usize = 4096;
#[derive(Debug)]
pub struct Event {
    pub id: String,
    app: String,
    title: String,
    body: String,
    pub progress: Option<u8>,
    clear: bool,
    activity: Option<Spec>,
    pub(crate) accepted: Instant,
}
pub(crate) fn parse(raw: &[u8]) -> Option<Event> {
    if raw.is_empty() || raw.len() > LIMIT {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(raw).ok()?;
    let obj = json.as_object()?;
    let kind = obj.get("type")?.as_str()?;
    if obj.get("v")?.as_u64()? != 1
        || obj.keys().any(|k| match k.as_str() {
            "v" | "type" | "app" | "id" => false,
            "title" | "body" => kind == "dismiss",
            "progress" => kind != "progress",
            "layout" | "ttlMs" | "hint" | "hintMs" => kind != "activity",
            _ => true,
        })
    {
        return None;
    }
    let field = |key: &str, max: usize| -> Option<String> {
        let s = obj.get(key)?.as_str()?.trim();
        if s.is_empty()
            || s.chars().count() > max
            || s.chars().any(|c| {
                c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return None;
        }
        Some(s.into())
    };
    let app = field("app", 40)?;
    let key = field("id", 64)?;
    if !key
        .bytes()
        .all(|ch| ch.is_ascii_alphanumeric() || b"_-.".contains(&ch))
    {
        return None;
    }
    let id = format!("{app}\0{key}");
    let clear = kind == "dismiss";
    let progress = match kind {
        "progress" => Some(
            u8::try_from(obj.get("progress")?.as_u64()?)
                .ok()
                .filter(|v| *v <= 100)?,
        ),
        "notify" | "dismiss" | "activity" => None,
        _ => return None,
    };
    let title = if clear {
        String::new()
    } else {
        field("title", 96)?
    };
    let body = if obj.contains_key("body") {
        field("body", 240)?
    } else {
        String::new()
    };
    let activity = if kind == "activity" {
        if let Some(layout) = obj.get("layout")
            && layout.as_str()? != "adaptive"
        {
            return None;
        }
        let millis = |key: &str, default: u64, limit: u64| {
            let ms = match obj.get(key) {
                Some(value) => value.as_u64()?,
                None => default,
            };
            (1..=limit)
                .contains(&ms)
                .then_some(Duration::from_millis(ms))
        };
        let ttl = millis("ttlMs", 15_000, 60_000)?;
        let hint = if obj.contains_key("hint") {
            field("hint", 96)?
        } else {
            String::new()
        };
        let hint_for = if hint.is_empty() && body.is_empty() {
            if obj.contains_key("hintMs") {
                return None;
            }
            Duration::ZERO
        } else {
            millis("hintMs", 1850, 60_000)?.min(ttl)
        };
        Some(Spec {
            ttl,
            hint,
            hint_for,
        })
    } else {
        None
    };
    Some(Event {
        activity,
        accepted: Instant::now(),
        id,
        app,
        title,
        body,
        progress,
        clear,
    })
}
#[derive(Default)]
struct Buffer {
    ready: VecDeque<Event>,
    recent: VecDeque<Instant>,
}
impl Buffer {
    fn push(&mut self, mut event: Event, now: Instant, wake: impl FnOnce() -> bool) -> bool {
        self.recent
            .retain(|t| now.saturating_duration_since(*t).as_secs() < 1);
        // Preserve activity ordering. A dismiss followed by a fresh start must
        // retire the old hint even if both messages arrive before one paint.
        let replace =
            |old: &Event| old.id == event.id && old.activity.is_none() && event.activity.is_none();
        if self.recent.len() >= 24
            || (self.ready.len() >= 16 && !self.ready.iter().any(replace))
            || (self.ready.is_empty() && !wake())
        {
            return false;
        }
        self.recent.push_back(now);
        self.ready.retain(|e| !replace(e));
        event.accepted = now;
        self.ready.push_back(event);
        true
    }
}
thread_local! {static QUEUE:RefCell<Buffer>=RefCell::default();}
const ACTIVITY: *const u16 = windows_sys::core::w!("Glint.LocalEvents.Activity.v1");

pub fn advertise(hwnd: HWND, enabled: bool) {
    unsafe {
        if enabled {
            if GetPropW(hwnd, ACTIVITY) as usize != 1 {
                SetPropW(hwnd, ACTIVITY, std::ptr::without_provenance_mut(1));
            }
        } else {
            RemovePropW(hwnd, ACTIVITY);
            QUEUE.with_borrow_mut(|q| *q = Buffer::default());
        }
    }
}

pub fn drain() -> VecDeque<Event> {
    QUEUE.with_borrow_mut(|q| std::mem::take(&mut q.ready))
}

/// Only called for a synchronous, Windows-marshalled WM_COPYDATA.
/// The sender's bytes are copied into owned fields before this returns.
pub unsafe fn receive(hwnd: HWND, param: isize, permitted: bool) -> isize {
    if param == 0 || !permitted {
        return 0;
    }
    let data = unsafe { &*(param as *const COPYDATASTRUCT) };
    if data.dwData != MAGIC || data.lpData.is_null() || data.cbData as usize > LIMIT {
        return 0;
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) };
    let Some(event) = parse(bytes) else { return 0 };
    QUEUE.with_borrow_mut(|q| {
        q.push(event, Instant::now(), || unsafe {
            PostMessageW(hwnd, UPDATE, 0, 0) != 0
        })
    }) as isize
}
pub fn cli() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    let mut bytes = vec![];
    match args.next()?.as_str() {
        "--event" => bytes = args.next().unwrap_or_default().into_bytes(),
        "--event-stdin" => {
            if std::io::stdin()
                .take((LIMIT + 1) as u64)
                .read_to_end(&mut bytes)
                .is_err()
            {
                return Some(2);
            }
        }
        _ => return None,
    }
    if args.next().is_some() || parse(&bytes).is_none() {
        return Some(2);
    }
    let window = crate::integration::window();
    if window.is_null() {
        return Some(3);
    }
    let data = COPYDATASTRUCT {
        dwData: MAGIC,
        cbData: bytes.len() as u32,
        lpData: bytes.as_mut_ptr().cast(),
    };
    let mut response = 0;
    let ok = unsafe {
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            0,
            &data as *const _ as isize,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            1250,
            &mut response,
        )
    };
    Some(if ok == 0 {
        5
    } else if response == 1 {
        0
    } else {
        4
    })
}
impl Model {
    /// Return true only when the display changed. Renewals do not wake the UI.
    pub fn external(&mut self, mut e: Event) -> bool {
        if let Some(spec) = e.activity.take() {
            let removed = self.remove_local_notices(Some(&e.id));
            let updated = self.local.update(
                e.id,
                e.title,
                e.body,
                spec,
                e.accepted,
                self.prefs.hide && !self.fullscreen,
            );
            return removed || updated;
        }
        let removed = self.local.remove(&e.id);
        if e.clear {
            return self.remove_local_notices(Some(&e.id)) || removed;
        }
        let other = |n: &Notice| n.event.as_ref().is_none_or(|a| a.id != e.id);
        self.recent.retain(other);
        self.pending.retain(other);
        let replacing = self.active.as_ref().is_some_and(|n| !other(n));
        let notice = Notice {
            key: None,
            app: format!("Local · {}", e.app),
            title: e.title.clone(),
            body: match e.progress {
                Some(p) if e.body.is_empty() => format!("{p}%"),
                Some(p) => format!("{p}%  ·  {}", e.body),
                None => e.body.clone(),
            },
            time: crate::local_time(),
            logo: None,
            event: Some(std::sync::Arc::new(e)),
        };
        if replacing {
            self.recent.push_front(notice.clone());
            self.recent.truncate(3);
            self.active = Some(notice);
            self.remaining = crate::model::LIFETIME;
            self.replaced = None;
        } else {
            self.receive(notice);
        }
        true
    }

    fn remove_local_notices(&mut self, id: Option<&str>) -> bool {
        let matches = |n: &Notice| {
            n.event
                .as_ref()
                .is_some_and(|e| id.is_none_or(|id| id == e.id))
        };
        let count = self.recent.len() + self.pending.len();
        self.recent.retain(|n| !matches(n));
        self.pending.retain(|n| !matches(n));
        let mut changed = count != self.recent.len() + self.pending.len();
        if self.active.as_ref().is_some_and(matches) {
            self.dismiss();
            changed = true;
        }
        if self.leaving.as_ref().is_some_and(matches) {
            self.leaving = None;
            changed = true;
        }
        if self.replaced.as_ref().is_some_and(|(n, _)| matches(n)) {
            self.replaced = None;
            changed = true;
        }
        changed
    }

    pub fn revoke_events(&mut self) -> bool {
        let changed = !self.local.is_empty();
        self.local = Default::default();
        self.remove_local_notices(None) || changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(p: u8) -> Event {
        parse(format!(r#"{{"v":1,"type":"progress","app":"Studio","id":"render","title":"Exporting","progress":{p}}}"#).as_bytes()).unwrap()
    }
    #[test]
    fn scoped_updates_and_dismissal() {
        let mut m = Model::new(Default::default());
        m.external(packet(10));
        m.external(packet(62));
        assert_eq!(
            m.active.as_ref().unwrap().event.as_ref().unwrap().progress,
            Some(62)
        );
        assert!(m.replaced.is_none() && m.recent.len() == 1);
        m.external(parse(br#"{"v":1,"type":"dismiss","app":"Other","id":"render"}"#).unwrap());
        assert!(m.active.is_some());
        m.external(parse(br#"{"v":1,"type":"dismiss","app":"Studio","id":"render"}"#).unwrap());
        assert!(m.active.is_none() && m.recent.is_empty());
    }
    #[test]
    fn strict_schema_and_backpressure() {
        for bad in [
            r#"{"v":2,"app":"X","type":"notify","title":"Hi","id":"1"}"#,
            r#"{"v":1,"app":"X","type":"notify","title":"Hi","id":"1","url":"x"}"#,
            r#"{"v":1,"app":"X","type":"progress","title":"Hi","id":"1","progress":101}"#,
            r#"{"v":1,"app":"X","type":"notify","title":"H\ni","id":"1"}"#,
        ] {
            assert!(parse(bad.as_bytes()).is_none());
        }
        assert!(parse(&[32; 4097]).is_none());
        let mut q = Buffer::default();
        let now = Instant::now();
        for p in 0..24 {
            assert!(q.push(packet(p), now, || true));
        }
        assert_eq!(q.ready.len(), 1);
        assert!(!q.push(packet(25), now, || true));
        assert!(q.push(packet(26), now + Duration::from_secs(1), || true));
    }

    #[test]
    fn strict_activity_schema_and_failed_queue_wakeup() {
        let base = serde_json::json!({"v":1,"app":"Studio","type":"activity","id":"mode","title":"Editing"});
        for (key, value) in [
            ("ttlMs", serde_json::json!(-1)),
            ("ttlMs", serde_json::json!(0)),
            ("ttlMs", serde_json::json!(60001)),
            ("ttlMs", serde_json::json!(15.5)),
            ("layout", serde_json::json!("other")),
            ("hintMs", serde_json::json!(30)),
            ("hint", serde_json::json!(["x"])),
            ("progress", serde_json::json!(1)),
            ("callback", serde_json::json!("no")),
        ] {
            let mut obj = base.clone();
            obj[key] = value;
            assert!(parse(obj.to_string().as_bytes()).is_none(), "{obj}");
        }
        let mut json = base.to_string().into_bytes();
        json.resize(LIMIT, b' ');
        let event = parse(&json).unwrap();
        let mut queue = Buffer::default();
        assert!(!queue.push(event, Instant::now(), || false));
        assert!(queue.ready.is_empty() && queue.recent.is_empty());
        json.push(b' ');
        assert!(parse(&json).is_none());
        let mut legacy = base;
        legacy["type"] = "notify".into();
        legacy["ttlMs"] = 15000.into();
        assert!(parse(legacy.to_string().as_bytes()).is_none());
    }

    use windows_sys::core::w;
    thread_local! { static ALLOWED: std::cell::Cell<bool> = const {std::cell::Cell::new(false)}; }

    fn private_receiver(name: *const u16, test: impl FnOnce(&dyn Fn() -> HWND)) {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // Independently simulate the permission value read at receipt. The
        // test neither changes the registry nor looks up a user's window.
        unsafe extern "system" fn dispatch(h: HWND, msg: u32, w: usize, l: isize) -> isize {
            if msg == WM_COPYDATA {
                return unsafe { receive(h, l, ALLOWED.get()) };
            }
            if msg == WM_DESTROY {
                advertise(h, false);
            }
            unsafe { DefWindowProcW(h, msg, w, l) }
        }
        unsafe {
            let class = WNDCLASSW {
                hInstance: GetModuleHandleW(null()),
                lpszClassName: name,
                lpfnWndProc: Some(dispatch),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let create = || {
                CreateWindowExW(
                    0,
                    class.lpszClassName,
                    null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    null_mut(),
                    class.hInstance,
                    null(),
                )
            };
            test(&create);
            UnregisterClassW(class.lpszClassName, class.hInstance);
        }
    }

    #[test]
    fn consent_and_queue_on_a_private_win32_window() {
        private_receiver(w!("Glint.Test.LocalEvents"), |create| unsafe {
            let h = create();
            assert!(!h.is_null());
            let send = |magic, bytes: &[u8]| {
                let packet = COPYDATASTRUCT {
                    dwData: magic,
                    cbData: bytes.len() as u32,
                    lpData: bytes.as_ptr().cast_mut().cast(),
                };
                SendMessageW(h, WM_COPYDATA, 0, (&raw const packet) as isize)
            };
            let packet=br#"{"v":1,"type":"activity","app":"Studio","id":"tool","title":"Edit","layout":"adaptive","ttlMs":15000,"body":"E","hintMs":1850}"#;
            assert!(GetPropW(h, ACTIVITY).is_null());
            assert_eq!(send(MAGIC, packet), 0);
            ALLOWED.set(true);
            advertise(h, true);
            assert_eq!(GetPropW(h, w!("Glint.LocalEvents.Activity.v1")) as usize, 1);
            assert_eq!(send(MAGIC + 1, packet), 0);
            assert_eq!(send(MAGIC, &[b' '; 4097]), 0);
            assert_eq!(send(MAGIC, &[&packet[..], &[0]].concat()), 0);
            assert_eq!(send(MAGIC, packet), 1);
            let mut msg = MSG::default();
            assert_ne!(PeekMessageW(&mut msg, h, UPDATE, UPDATE, PM_REMOVE), 0);
            let mut model = Model::new(Default::default());
            for e in drain() {
                model.external(e);
            }
            assert!(model.local_center().is_some());
            assert_eq!(send(MAGIC, packet), 1);
            ALLOWED.set(false);
            // A stale capability flag can never authorize an event.
            assert_eq!(send(MAGIC, packet), 0);
            advertise(h, false);
            model.revoke_events();
            assert!(
                drain().is_empty() && model.local.is_empty() && GetPropW(h, ACTIVITY).is_null()
            );
            ALLOWED.set(true);
            advertise(h, true);
            assert_eq!(send(MAGIC, packet), 1);
            DestroyWindow(h);
            let h = create();
            assert!(drain().is_empty() && GetPropW(h, ACTIVITY).is_null());
            DestroyWindow(h);
        });
    }

    #[test]
    #[ignore = "Windows and Python 3, real-time lease test in a private window"]
    fn activity_sender_exit() {
        // Exercise the published sender on a private HWND. Only discovery is
        // redirected. The capability probe, WM_COPYDATA and timeouts are real.
        private_receiver(w!("Glint.Test.SenderExit"), |create| unsafe {
            let h = create();
            assert!(!h.is_null());
            ALLOWED.set(true);
            advertise(h, true);
            let mut child = std::process::Command::new("python")
                .args([
                    "-B",
                    "-c",
                    r#"
import sys, time
from examples import activity as api
api.find = lambda name, title: int(sys.argv[1])
pair = ("Test Tool", "mode")
assert api.activity(*pair, "Editing", body="Tab")
for _ in range(3):
    time.sleep(5)
    assert api.activity(*pair, "Editing")
# Exit without a dismiss.
"#,
                ])
                .arg((h as usize).to_string())
                .spawn()
                .unwrap();
            let mut model = Model::new(Default::default());
            let begin = Instant::now();
            let mut last = begin;
            let mut received = 0;
            let mut msg = MSG::default();
            loop {
                assert!(begin.elapsed() < Duration::from_secs(40), "sender timeout");
                if PeekMessageW(&mut msg, h, UPDATE, UPDATE, PM_REMOVE) != 0 {
                    for e in drain() {
                        last = e.accepted;
                        assert_eq!(model.external(e), received == 0);
                        received += 1;
                    }
                }
                model.local.expire(Instant::now());
                if received > 0 && model.local.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let elapsed = last.elapsed();
            assert_eq!(received, 4);
            assert!(child.wait().unwrap().success());
            assert!((Duration::from_secs(15)..Duration::from_secs(16)).contains(&elapsed));
            assert!(model.recent.is_empty() && model.active.is_none());
            println!("Three heartbeats, expired {elapsed:?} after last accepted message");
            DestroyWindow(h);
        });
    }
}
