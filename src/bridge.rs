//! Versioned, local, one-way events. No network, external assets or callbacks.
use crate::model::{Model, Notice};
use std::{cell::RefCell, collections::VecDeque, io::Read, time::Instant};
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
}
pub(crate) fn parse(raw: &[u8]) -> Option<Event> {
    if raw.is_empty() || raw.len() > LIMIT {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(raw).ok()?;
    let obj = json.as_object()?;
    if obj.get("v")?.as_u64()? != 1
        || obj.keys().any(|k| {
            !matches!(
                k.as_str(),
                "v" | "type" | "app" | "id" | "title" | "body" | "progress"
            )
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
    let kind = obj.get("type")?.as_str()?;
    let clear = kind == "dismiss";
    let progress = match kind {
        "progress" => Some(
            u8::try_from(obj.get("progress")?.as_u64()?)
                .ok()
                .filter(|v| *v <= 100)?,
        ),
        "notify" | "dismiss" if !obj.contains_key("progress") => None,
        _ => return None,
    };
    if clear && (obj.contains_key("title") || obj.contains_key("body")) {
        return None;
    }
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
    Some(Event {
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
    fn push(&mut self, event: Event, now: Instant) -> bool {
        self.recent
            .retain(|t| now.saturating_duration_since(*t).as_secs() < 1);
        if self.recent.len() >= 24 || self.ready.len() >= 16 {
            return false;
        }
        self.recent.push_back(now);
        self.ready.retain(|e| e.id != event.id);
        self.ready.push_back(event);
        true
    }
}
thread_local! {static QUEUE:RefCell<Buffer>=RefCell::default();}
pub fn drain() -> VecDeque<Event> {
    QUEUE.with_borrow_mut(|q| std::mem::take(&mut q.ready))
}

/// Only called for a synchronous, Windows-marshalled WM_COPYDATA.
/// The sender's bytes are copied into owned fields before this returns.
pub unsafe fn receive(hwnd: HWND, param: isize) -> isize {
    if param == 0 || !crate::integration::events() {
        return 0;
    }
    let data = unsafe { &*(param as *const COPYDATASTRUCT) };
    if data.dwData != MAGIC || data.lpData.is_null() || data.cbData as usize > LIMIT {
        return 0;
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) };
    let Some(event) = parse(bytes) else { return 0 };
    if !QUEUE.with_borrow_mut(|q| q.push(event, Instant::now())) {
        return 0;
    }
    unsafe { (PostMessageW(hwnd, UPDATE, 0, 0) != 0) as isize }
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
    pub fn external(&mut self, e: Event) {
        let other = |n: &Notice| n.event.as_ref().is_none_or(|a| a.id != e.id);
        self.recent.retain(other);
        self.pending.retain(other);
        let replacing = self.active.as_ref().is_some_and(|n| !other(n));
        if e.clear {
            if replacing {
                self.dismiss();
            }
            return;
        }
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
            assert!(q.push(packet(p), now));
        }
        assert_eq!(q.ready.len(), 1);
        assert!(!q.push(packet(25), now));
        assert!(q.push(packet(26), now + std::time::Duration::from_secs(1)));
    }
}
