use crate::model::{Access, Key, Logo, Notice};
use std::{
    collections::HashSet,
    ptr::null,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
    time::Duration,
};
use windows::{
    ApplicationModel::AppDisplayInfo,
    Foundation::{Size, TypedEventHandler},
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{
            UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Status,
        },
        NotificationKinds, UserNotification, UserNotificationChangedEventArgs,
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
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const UPDATE: u32 = WM_APP + 1;

pub enum Event {
    Access(Access),
    Arrived(Notice),
    Removed(Vec<Key>),
}

#[derive(Clone)]
struct Output {
    events: mpsc::Sender<Event>,
    window: usize,
}

impl Output {
    fn send(&self, event: Event) -> bool {
        if self.events.send(event).is_err() {
            return false;
        }
        unsafe { PostMessageW(self.window as HWND, UPDATE, 0, 0) != 0 }
    }
}

// Dropping a session disconnects both ends. A late callback from a previous
// permission request or poll can never populate the new session's inbox.
pub struct Session {
    pub events: Receiver<Event>,
    _stop: SyncSender<()>,
}

pub fn start(hwnd: HWND) -> Result<Session> {
    let (events, rx) = mpsc::channel();
    let (stop, stopped) = mpsc::sync_channel(1);
    let out = Output {
        events,
        window: hwnd as usize,
    };
    let listener = Listener::Current()?;
    let begin = move |status: Result<Status>| match status {
        // Keep monitoring the permission status so a change in Windows Settings
        // takes effect without a restart. snapshot() gates every notification read.
        Ok(_) => {
            std::thread::spawn(move || {
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    out.send(Event::Access(Access::Unavailable));
                    return;
                }
                if watch(&out, stopped).is_err() {
                    out.send(Event::Access(Access::Unavailable));
                }
                unsafe { RoUninitialize() };
            });
        }
        Err(_) => {
            out.send(Event::Access(Access::Unavailable));
        }
    };
    // Keep the STA message pump running while Windows asks for consent.
    match listener.GetAccessStatus()? {
        Status::Unspecified => listener.RequestAccessAsync()?.when(begin)?,
        status => begin(Ok(status)),
    }
    Ok(Session {
        events: rx,
        _stop: stop,
    })
}

#[derive(Default)]
struct Tracker(Option<HashSet<Key>>);

impl Tracker {
    fn update(&mut self, current: HashSet<Key>) -> (Vec<Key>, Vec<Key>) {
        let mut added = Vec::new();
        let mut removed = Vec::new();
        if let Some(previous) = &self.0 {
            added.extend(current.difference(previous).copied());
            removed.extend(previous.difference(&current).copied());
            added.sort_unstable_by_key(|&(id, time)| (time, id));
        }
        self.0 = Some(current);
        (added, removed)
    }
}

fn watch(out: &Output, stopped: Receiver<()>) -> Result<()> {
    let listener = Listener::Current()?;
    let (signal, wake) = mpsc::sync_channel(1);
    let notify = signal.clone();
    let handler =
        TypedEventHandler::<Listener, UserNotificationChangedEventArgs>::new(move |_, _| {
            let _ = notify.try_send(());
            Ok(())
        });
    // Some desktop Windows versions allow reading the list but reject
    // event subscriptions. Poll there, and periodically reconcile everywhere.
    let token = listener.NotificationChanged(&handler).ok();
    let mut tracker = Tracker::default();
    let mut state = Access::Checking;
    let mut failures = 0;
    'session: loop {
        if stopped
            .try_recv()
            .is_err_and(|e| e == mpsc::TryRecvError::Disconnected)
        {
            break;
        }
        let next = match snapshot(&listener, &mut tracker, out) {
            Ok(access) => {
                failures = 0;
                access
            }
            Err(_) => {
                failures += 1;
                if failures >= 3 {
                    Access::Unavailable
                } else {
                    state
                }
            }
        };
        if state != next {
            if !out.send(Event::Access(next)) {
                break;
            }
            state = next;
        }
        if state == Access::Denied || state == Access::Unavailable {
            tracker = Tracker::default();
        }
        let ticks = if state != Access::Listening {
            12
        } else if token.is_some() {
            20
        } else {
            1
        };
        for _ in 0..ticks {
            if let Err(mpsc::TryRecvError::Disconnected) = stopped.try_recv() {
                break 'session;
            }
            if wake.recv_timeout(Duration::from_millis(250)).is_ok() {
                break;
            }
        }
    }
    if let Some(token) = token {
        let _ = listener.RemoveNotificationChanged(token);
    }
    Ok(())
}

fn snapshot(listener: &Listener, tracker: &mut Tracker, out: &Output) -> Result<Access> {
    if listener.GetAccessStatus()? != Status::Allowed {
        return Ok(Access::Denied);
    }
    let list = listener
        .GetNotificationsAsync(NotificationKinds::Toast)?
        .join()?;
    let mut keys = HashSet::new();
    let mut items = Vec::new();
    for index in 0..list.Size()? {
        let item = list.GetAt(index)?;
        let key = (item.Id()?, item.CreationTime()?.UniversalTime);
        keys.insert(key);
        items.push((key, item));
    }
    // Baseline existing IDs only. Read text and icons exclusively for new arrivals.
    let (added, removed) = tracker.update(keys);
    if !removed.is_empty() {
        out.send(Event::Removed(removed));
    }
    for &key in added.iter().skip(added.len().saturating_sub(4)) {
        if let Some((_, item)) = items.iter().find(|(id, _)| *id == key)
            && let Ok(notice) = extract(item, key)
            && !out.send(Event::Arrived(notice))
        {
            break;
        }
    }
    Ok(Access::Listening)
}

fn clean(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(512)
        .collect()
}

fn extract(item: &UserNotification, key: Key) -> Result<Notice> {
    let visual = item.Notification()?.Visual()?;
    let binding = visual
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)
        .or_else(|_| visual.Bindings()?.GetAt(0))?;
    let text = binding.GetTextElements()?;
    let mut lines = Vec::new();
    for i in 0..text.Size()?.min(8) {
        let s = clean(&text.GetAt(i)?.Text()?.to_string_lossy());
        if !s.is_empty() {
            lines.push(s);
        }
    }
    let info = item.AppInfo().and_then(|a| a.DisplayInfo()).ok();
    let app = info
        .as_ref()
        .and_then(|a| a.DisplayName().ok())
        .map(|s| clean(&s.to_string_lossy()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Windows".into());
    let logo = info
        .as_ref()
        .and_then(|info| load_logo(info).ok())
        .filter(|img| img.bgra.as_chunks::<4>().0.iter().any(|p| p[3] > 40))
        .or_else(|| {
            shell_logo(
                &item
                    .AppInfo()
                    .ok()?
                    .AppUserModelId()
                    .ok()?
                    .to_string_lossy(),
            )
            .ok()
        })
        .map(Arc::new);
    let mut lines = lines.into_iter();
    let title = lines.next().unwrap_or_else(|| "New notification".into());
    let body = lines.collect::<Vec<_>>().join("  ");
    Ok(Notice {
        key: Some(key),
        event: None,
        app,
        title,
        body,
        logo,
        time: crate::local_time(),
    })
}

fn load_logo(info: &AppDisplayInfo) -> Result<Logo> {
    let source = info
        .GetLogo(Size {
            Width: 128.,
            Height: 128.,
        })?
        .OpenReadAsync()?
        .join()?;
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&source)?;
        decode_icon(&stream)
    }
}
pub fn decode_icon(stream: &IStream) -> Result<Logo> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = factory
            .CreateDecoderFromStream(stream, null(), WICDecodeMetadataCacheOnLoad)?
            .GetFrame(0)?;
        let image = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame)?;
        logo_pixels(&image)
    }
}
fn shell_logo(id: &str) -> Result<Logo> {
    use windows::Win32::{Foundation::SIZE, Graphics::Gdi::*, UI::Shell::*};
    if id.is_empty() || id.contains(['/', '\\', ':']) {
        return Err(windows::core::Error::empty());
    }
    let item = windows::core::HSTRING::from(format!(r"shell:AppsFolder\{id}"));
    unsafe {
        let shell: IShellItemImageFactory = SHCreateItemFromParsingName(&item, None)?;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let icon = shell.GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY)?;
        let bitmap =
            wic.CreateBitmapFromHBITMAP(icon, HPALETTE::default(), WICBitmapUsePremultipliedAlpha);
        let _ = DeleteObject(icon.into());
        let image = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &bitmap?)?;
        logo_pixels(&image)
    }
}
fn logo_pixels(image: &IWICBitmapSource) -> Result<Logo> {
    unsafe {
        let (mut width, mut height) = (0, 0);
        image.GetSize(&mut width, &mut height)?;
        if !(1..=512).contains(&width) || !(1..=512).contains(&height) {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let mut bgra = vec![0; (width * height * 4) as usize];
        image.CopyPixels(null(), width * 4, &mut bgra)?;
        Ok(Logo {
            width,
            height,
            bgra,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suppress_existing_and_detect_id_reuse() {
        let mut seen = Tracker::default();
        assert_eq!(seen.update(HashSet::from([(8, 10)])), (vec![], vec![]));
        assert_eq!(
            seen.update(HashSet::from([(8, 10), (2, 15), (4, 14)])),
            (vec![(4, 14), (2, 15)], vec![])
        );
        assert_eq!(
            seen.update(HashSet::from([(8, 11), (2, 15), (4, 14)])),
            (vec![(8, 11)], vec![(8, 10)])
        );
    }
    #[test]
    fn clean_multiline_input() {
        assert_eq!(clean("  Build\r\n  completed\t! "), "Build completed !");
        assert_eq!(clean(&"x".repeat(900)).len(), 512);
    }
}

/// Manual smoke test for an interactive Windows desktop. Suppress the system
/// popup and remove only the temporary test toast once it has been observed.
#[cfg(test)]
#[test]
#[ignore = "uses Windows Notification Center"]
fn windows_toast_round_trip() -> Result<()> {
    use std::{
        ptr::{null, null_mut},
        time::Instant,
    };
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        core::HSTRING,
    };
    use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            w!("STATIC"),
            w!("Glint listener test"),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        )
    };
    assert!(!hwnd.is_null());
    let session = start(hwnd)?;
    let initial = session.events.recv_timeout(Duration::from_secs(10));
    assert!(
        matches!(initial, Ok(Event::Access(Access::Listening))),
        "Listener did not start"
    );
    let id = HSTRING::from("Glint");
    let xml = XmlDocument::new()?;
    let tag = HSTRING::from(format!("glint{}", std::process::id()));
    let group = HSTRING::from("GlintTest");
    xml.LoadXml(&HSTRING::from("<toast><visual><binding template='ToastGeneric'><text>Glint listener test</text><text>Sample from Windows</text></binding></visual><audio silent='true'/></toast>"))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetTag(&tag)?;
    toast.SetGroup(&group)?;
    toast.SetSuppressPopup(true)?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&id)?;
    let started = Instant::now();
    notifier.Show(&toast)?;
    let mut found = None;
    while started.elapsed() < Duration::from_secs(10) {
        if let Ok(Event::Arrived(n)) = session.events.recv_timeout(Duration::from_millis(200))
            && n.title == "Glint listener test"
            && n.body == "Sample from Windows"
        {
            found = n.key;
            break;
        }
    }
    println!(
        "Notification received: {}, elapsed: {:?}",
        found.is_some(),
        started.elapsed()
    );
    ToastNotificationManager::History()?.RemoveGroupedTagWithId(&tag, &group, &id)?;
    assert!(found.is_some(), "Glint test notification was not observed");
    let mut removed = false;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        if let Ok(Event::Removed(ids)) = session.events.recv_timeout(Duration::from_millis(200))
            && ids.contains(&found.unwrap())
        {
            removed = true;
            break;
        }
    }
    assert!(removed, "Listener did not observe removal");
    drop(session);
    unsafe {
        DestroyWindow(hwnd);
        RoUninitialize();
    }
    Ok(())
}
