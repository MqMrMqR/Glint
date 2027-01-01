//! Fetch profiles only from the official CDN, independently of speaking events.
use crate::{discord::Voice, http, model::Logo};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use windows::Win32::{System::WinRT::*, UI::Shell::SHCreateMemStream};

pub fn path(user: &Value) -> Option<String> {
    let id = user["id"].as_str()?.parse::<u64>().ok()?;
    if let Some(hash) = user["avatar"].as_str() {
        let hex = hash.strip_prefix("a_").unwrap_or(hash);
        if hex.len() != 32 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        Some(format!("/avatars/{id}/{hash}.png?size=128"))
    } else {
        let legacy = user["discriminator"]
            .as_str()
            .and_then(|d| d.parse::<u64>().ok())
            .unwrap_or(0);
        let index = if legacy == 0 {
            (id >> 22) % 6
        } else {
            legacy % 5
        };
        Some(format!("/embed/avatars/{index}.png"))
    }
}
fn fetch(path: &str) -> Option<Arc<Logo>> {
    let bytes = http::fetch("cdn.discordapp.com", path, None)?;
    let stream = unsafe { SHCreateMemStream(Some(&bytes)) }?;
    crate::listener::decode_icon(&stream).ok().map(Arc::new)
}
type Reply = (String, Option<Arc<Logo>>);
pub struct Avatars {
    tx: mpsc::SyncSender<String>,
    rx: mpsc::Receiver<Reply>,
    cache: HashMap<String, (Instant, Option<Arc<Logo>>)>,
}
impl Avatars {
    pub fn new() -> Self {
        let (tx, requests) = mpsc::sync_channel::<String>(24);
        let (done, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            for path in requests {
                let image = fetch(&path);
                if done.send((path, image)).is_err() {
                    break;
                }
            }
            unsafe {
                RoUninitialize();
            }
        });
        Self {
            tx,
            rx,
            cache: HashMap::new(),
        }
    }
    pub fn apply(&mut self, v: &mut Voice, on: bool) -> bool {
        let mut changed = false;
        for (path, image) in self.rx.try_iter() {
            if let Some(entry) = self.cache.get_mut(&path) {
                *entry = (Instant::now(), image)
            }
        }
        self.cache
            .retain(|path, _| on && v.people.iter().any(|p| p.path.as_ref() == Some(path)));
        for p in &mut v.people {
            let mut next = None;
            if on && let Some(path) = &p.path {
                if let Some((_, Some(img))) = self.cache.get(path) {
                    next = Some(img.clone())
                } else if self
                    .cache
                    .get(path)
                    .is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(60))
                    && self.cache.len() < 128
                    && self.tx.try_send(path.clone()).is_ok()
                {
                    self.cache.insert(path.clone(), (Instant::now(), None));
                }
            }
            if next != p.avatar {
                p.avatar = next;
                changed = true
            }
        }
        changed
    }
}
#[test]
fn avatar_path_safety() {
    use serde_json::json;
    assert_eq!(
        path(&json!({"id":"4194304","discriminator":"0"})).unwrap(),
        "/embed/avatars/1.png"
    );
    assert!(path(&json!({"id":"3","avatar":"../../example"})).is_none());
    assert!(
        path(&json!({"id":"3","avatar":"a_123456789012345678901234567890ab"}))
            .unwrap()
            .starts_with("/avatars/3/a_")
    );
}
#[test]
#[ignore = "downloads a public Discord default avatar only"]
fn public_avatar() -> windows::core::Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let logo = fetch("/embed/avatars/1.png").expect("CDN avatar");
    assert!(logo.width >= 32 && logo.height == logo.width);
    Ok(())
}
