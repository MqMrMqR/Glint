//! Explorer-compatible file references. Never request a move or delete the source.
use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, POINTL},
        System::{Com::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::*,
    },
    core::{HSTRING, Ref, Result, implement},
};
#[derive(Default)]
pub struct Shelf {
    pub files: Vec<PathBuf>,
    pub previews: std::collections::HashMap<PathBuf, Option<std::sync::Arc<crate::model::Logo>>>,
    pub page: usize,
    pub hovering: bool,
    pub message: &'static str,
}
impl Shelf {
    pub fn add(&mut self, files: Vec<PathBuf>, limit: usize) {
        self.message = "";
        let mut inserted = 0;
        for p in files {
            if self.files.contains(&p) {
                continue;
            }
            if self.files.len() >= limit {
                self.message = "Shelf full";
                break;
            }
            self.files.push(p);
            inserted += 1;
        }
        if inserted > 0 {
            self.page = (self.files.len() - 1) / 3;
        }
    }
    pub fn take(&mut self, i: usize) {
        if i < self.files.len() {
            self.previews.remove(&self.files.remove(i));
        }
        self.page = self.page.min(self.files.len().saturating_sub(1) / 3);
        self.message = "";
    }
}
#[derive(Default)]
struct State {
    enabled: Cell<bool>,
    sending: Cell<bool>,
    allow: Cell<bool>,
    hover: Cell<bool>,
    last_over: Cell<Option<Instant>>,
    pending: RefCell<Vec<PathBuf>>,
}
impl State {
    fn leave(&self) {
        self.hover.set(false);
        self.allow.set(false);
        self.last_over.set(None);
    }

    fn reconcile(&self, now: Instant, dragging_here: bool) {
        // Give OLE time to deliver Drop after button-up. A cancelled or
        // terminated source can vanish without calling DragLeave.
        if !dragging_here
            && self
                .last_over
                .get()
                .is_some_and(|at| now.saturating_duration_since(at) >= Duration::from_millis(250))
        {
            self.leave();
        }
    }
}
#[implement(IDropTarget)]
struct Target(Rc<State>);
fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}
fn paths(data: &IDataObject) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    unsafe {
        let list: IShellItemArray = SHCreateShellItemArrayFromDataObject(data)?;
        for i in 0..list.GetCount()?.min(64) {
            let Ok(item) = list.GetItemAt(i) else {
                continue;
            };
            let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else {
                continue;
            };
            let p = PathBuf::from(OsString::from_wide(name.as_wide()));
            CoTaskMemFree(Some(name.0.cast()));
            if p.is_absolute() {
                files.push(p)
            }
        }
    }
    Ok(files)
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.0.allow.set(
            self.0.enabled.get()
                && !self.0.sending.get()
                && data
                    .as_ref()
                    .is_some_and(|d| unsafe { d.QueryGetData(&format()).is_ok() }),
        );
        self.DragOver(keys, pt, effect)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        if let Some(e) = unsafe { effect.as_mut() } {
            let ok = self.0.enabled.get() && self.0.allow.get() && e.0 & DROPEFFECT_COPY.0 != 0;
            self.0.hover.set(ok);
            self.0.last_over.set(ok.then(Instant::now));
            *e = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.0.leave();
        Ok(())
    }
    fn Drop(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.DragOver(keys, pt, effect)?;
        if self.0.hover.get() {
            let files = data
                .as_ref()
                .and_then(|d| paths(d).ok())
                .unwrap_or_default();
            if files.is_empty() {
                unsafe { *effect = DROPEFFECT_NONE }
            } else {
                self.0.pending.borrow_mut().extend(files);
            }
        }
        self.DragLeave()
    }
}
pub struct Port {
    hwnd: HWND,
    state: Rc<State>,
    registered: bool,
}
impl Port {
    pub fn new(hwnd: windows_sys::Win32::Foundation::HWND, enabled: bool) -> Self {
        let mut port = Self {
            hwnd: HWND(hwnd),
            state: Rc::default(),
            registered: false,
        };
        port.enable(enabled);
        port
    }
    pub fn enable(&mut self, on: bool) {
        self.state.enabled.set(on);
        if on && !self.registered {
            let drop_target: IDropTarget = Target(self.state.clone()).into();
            self.registered = unsafe { RegisterDragDrop(self.hwnd, &drop_target).is_ok() };
        } else if !on && self.registered {
            unsafe {
                let _ = RevokeDragDrop(self.hwnd);
            }
            self.registered = false;
            self.state.leave();
            self.state.pending.borrow_mut().clear();
        }
    }
    pub fn poll(&self, now: Instant) -> (bool, Vec<PathBuf>) {
        if self.state.hover.get() {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
            };
            let held = unsafe {
                GetAsyncKeyState(VK_LBUTTON as i32) < 0 || GetAsyncKeyState(VK_RBUTTON as i32) < 0
            };
            self.state
                .reconcile(now, held && crate::window::pointer_over(self.hwnd.0));
        }
        (self.state.hover.get(), self.state.pending.take())
    }
    pub fn available(&self) -> bool {
        self.registered
    }
    pub fn send(&self, p: &Path) -> Result<bool> {
        self.state.leave();
        self.state.sending.set(true);
        let result = outgoing(p).and_then(|data| unsafe {
            SHDoDragDrop(Some(self.hwnd), &data, None, DROPEFFECT_COPY)
        });
        self.state.leave();
        self.state.sending.set(false);
        result.map(|d| d.0 & DROPEFFECT_COPY.0 != 0)
    }
}
impl Drop for Port {
    fn drop(&mut self) {
        self.enable(false);
    }
}
fn outgoing(p: &Path) -> Result<IDataObject> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(p.as_os_str()), None)?;
        item.BindToHandler(None, &BHID_DataObject)
    }
}
#[test]
fn abandoned_hover_expires_without_discarding_accepted_files() {
    let s = State::default();
    let t = Instant::now();
    s.hover.set(true);
    s.allow.set(true);
    s.last_over.set(Some(t));
    s.pending.borrow_mut().push("accepted.txt".into());
    s.reconcile(t + Duration::from_millis(200), false);
    assert!(s.hover.get());
    s.reconcile(t + Duration::from_secs(10), true);
    assert!(s.hover.get());
    s.reconcile(t + Duration::from_secs(11), false);
    assert!(!s.hover.get() && !s.allow.get() && s.last_over.get().is_none());
    assert_eq!(s.pending.take(), [PathBuf::from("accepted.txt")]);
}

#[test]
fn shelf_files_are_scoped() {
    let mut s = Shelf::default();
    s.add(
        vec![
            "a".into(),
            "a".into(),
            "b".into(),
            "c".into(),
            "d".into(),
            "e".into(),
        ],
        4,
    );
    assert_eq!((s.files.len(), s.page), (4, 1));
    s.take(3);
    assert_eq!((s.files.len(), s.page), (3, 0));
}
#[test]
#[ignore = "read-only local Explorer OLE file format round trip"]
fn explorer_round_trip() -> Result<()> {
    unsafe {
        OleInitialize(None)?;
    }
    let p = std::env::current_dir().unwrap().join("README.md");
    {
        let data = outgoing(&p)?;
        assert!(unsafe { data.QueryGetData(&format()).is_ok() });
        let state = Rc::new(State::default());
        state.enabled.set(true);
        let t: IDropTarget = Target(state.clone()).into();
        let mut effect = DROPEFFECT_COPY;
        unsafe {
            t.DragEnter(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut effect)?;
            assert!(state.hover.get());
            t.DragLeave()?;
            assert!(!state.hover.get() && !state.allow.get());
            assert!(state.pending.borrow().is_empty());
            t.DragEnter(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut effect)?;
            t.Drop(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut effect)?;
        }
        assert_eq!(state.pending.take(), vec![p]);
        assert!(!state.hover.get());
    }
    unsafe {
        OleUninitialize();
    }
    Ok(())
}

// Use a hidden test window and a local shell data object. No real input,
// clipboard access, user files or running Glint instance are needed.
#[test]
#[ignore = "requires an interactive Windows session and the shell"]
fn island_recovers_after_ole_drop() -> Result<()> {
    use crate::{
        App,
        model::{Page, Preferences},
        options::Mode,
    };
    use std::ptr::null_mut;
    use windows::Win32::System::WinRT::*;
    use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};

    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        OleInitialize(None)?;
    }
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            w!("STATIC"),
            w!("Glint test"),
            WS_POPUP,
            -4096,
            -4096,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    assert!(!hwnd.is_null());
    {
        let mut prefs = Preferences {
            enabled: false,
            ..Default::default()
        };
        prefs.options.privacy = false;
        prefs.options.layouts.fill(Mode::Off);
        let mut app = App::new(hwnd, prefs)?;
        assert!(app.drop_port.available());
        let t: IDropTarget = Target(app.drop_port.state.clone()).into();
        let file = std::env::current_dir().unwrap().join("README.md");
        let data = outgoing(&file)?;
        app.model.media = Some(crate::fixtures::sample());
        app.model.choose(Page::Player);
        let mut effect = DROPEFFECT_COPY;
        for accept in [false, true] {
            app.hovered = true;
            unsafe {
                t.DragEnter(&data, MODIFIERKEYS_FLAGS(1), POINTL::default(), &mut effect)?;
            }
            app.update_tools(Instant::now());
            assert!(app.model.tools.shelf.hovering);
            assert_eq!(app.model.page, Page::Shelf);
            unsafe {
                if accept {
                    t.Drop(&data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut effect)?;
                } else {
                    t.DragLeave()?;
                }
            }
            app.update_tools(Instant::now());
            assert_eq!(app.model.tools.shelf.files.len(), usize::from(accept));
            assert!(!app.model.tools.shelf.hovering && !app.hovered);
            let close = app.close_at.expect("missing close after drag");
            app.tick(close + Duration::from_millis(1));
            assert_eq!(app.model.page, Page::Compact);
            assert_eq!(app.model.activity(), Page::Player);
        }
        assert_eq!(app.model.tools.shelf.files, [file]);

        // No WM_MOUSELEAVE was delivered during an outbound modal drag.
        app.model.page = Page::Shelf;
        app.hovered = true;
        app.file_drag = Some((0, 10., 10.));
        app.restore_pointer();
        assert!(!app.hovered && app.file_drag.is_none());
        app.tick(app.close_at.unwrap() + Duration::from_millis(1));
        assert_eq!(app.model.page, Page::Compact);

        // Recover even if a subsequent mouse move arrives without a leave.
        app.model.page = Page::Player;
        app.hovered = true;
        app.motion.moving = false;
        app.tick(Instant::now());
        assert!(!app.hovered);
        app.tick(app.close_at.unwrap() + Duration::from_millis(1));
        assert_eq!(app.model.page, Page::Compact);
    }
    unsafe {
        DestroyWindow(hwnd);
        OleUninitialize();
        RoUninitialize();
    }
    Ok(())
}
