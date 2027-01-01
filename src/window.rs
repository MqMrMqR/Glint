use crate::{
    graphics::Canvas,
    model::{Action, Model, WIDTH},
    motion::Frame,
    view,
};
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    time::Duration,
};
use windows::core::{Error, Result};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::w,
};

pub const LAYOUT: u32 = WM_APP + 2;
pub const SETTINGS: u32 = WM_APP + 3;
pub const PREVIEW: u32 = WM_APP + 4;
use crate::integration::CLASS;
pub const SHELL_RESTART: u32 = WM_APP + 17;
thread_local! {static SHELL: u32 = unsafe{RegisterWindowMessageW(w!("TaskbarCreated"))};}

// Layered windows receive input on every nontransparent pixel. Keep the
// independent privacy lights out of hover, click and scroll interactions.
thread_local! {
    static LIGHTS:std::cell::Cell<Option<[i32;4]>>=const {std::cell::Cell::new(None)};
}
unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Keep application state out of the reentrant window procedure. Changes to
    // display geometry are handled in our normal message loop after dispatch.
    unsafe {
        match msg {
            WM_COPYDATA => crate::bridge::receive(hwnd, l, crate::integration::events()),
            m if m >= 0xc000 && SHELL.with(|n| *n == m) => {
                PostMessageW(hwnd, SHELL_RESTART, 0, 0);
                0
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                PostMessageW(hwnd, LAYOUT, 0, 0);
                0
            }
            WM_NCHITTEST
                if LIGHTS.get().is_some_and(|[left, t, r, b]| {
                    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                    (left..r).contains(&x) && (t..b).contains(&y)
                }) =>
            {
                HTTRANSPARENT as isize
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
            WM_DESTROY => {
                crate::bridge::advertise(hwnd, false);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

pub fn reduced_motion() -> bool {
    let mut enabled = 1i32;
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0) != 0
            && enabled == 0
    }
}

pub fn create(preview: bool) -> Result<Option<HWND>> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let existing = FindWindowW(CLASS, null());
        if !existing.is_null() {
            PostMessageW(existing, if preview { PREVIEW } else { SETTINGS }, 0, 0);
            return Ok(None);
        }
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(dispatch),
            hInstance: instance,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOPMOST,
            CLASS,
            w!("Glint"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Some(hwnd))
    }
}

// OLE can consume WM_MOUSELEAVE in its own modal loop. Use the actual
// layered-window hit test so transparent margins and gaps stay pass-through.
pub fn pointer_over(hwnd: HWND) -> bool {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) != 0 && WindowFromPoint(p) == hwnd }
}

pub fn track(hwnd: HWND) {
    unsafe {
        let mut e = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        TrackMouseEvent(&mut e);
    }
}

pub fn open_privacy() {
    unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            w!("ms-settings:privacy-notifications"),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

// This is a top-down premultiplied BGRA DIB. UpdateLayeredWindow passes clicks
// through zero-alpha pixels, including the space above the detached island.
pub struct Surface {
    dc: HDC,
    dib: HBITMAP,
    original: HGDIOBJ,
    pixels: *mut u8,
    canvas: Canvas,
    origin: POINT,
    pub scale: f32,
    pub screen: f32,
}

impl Surface {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let screen = GetSystemMetrics(SM_CXSCREEN);
            let scale = (GetDpiForWindow(hwnd).max(96) as f32 / 96.)
                .min(screen as f32 / WIDTH)
                .min(GetSystemMetrics(SM_CYSCREEN) as f32 / crate::model::HEIGHT);
            let canvas = Canvas::new(scale)?;
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: canvas.width as i32,
                    biHeight: -(canvas.height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(Error::from_thread());
            }
            let mut address = null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut address, null_mut(), 0);
            if dib.is_null() || address.is_null() {
                let error = Error::from_thread();
                DeleteDC(dc);
                return Err(error);
            }
            let original = SelectObject(dc, dib);
            if original.is_null() {
                let error = Error::from_thread();
                DeleteObject(dib);
                DeleteDC(dc);
                return Err(error);
            }
            let origin = POINT {
                x: (screen - canvas.width as i32) / 2,
                y: 0,
            };
            Ok(Self {
                dc,
                dib,
                original,
                pixels: address.cast(),
                origin,
                screen: screen as f32,
                canvas,
                scale,
            })
        }
    }

    pub fn center_px(&self) -> f32 {
        self.origin.x as f32 + self.canvas.width as f32 * 0.5
    }
    fn origin_x(&self, model: &Model, frame: Frame) -> i32 {
        let center = model
            .prefs
            .options
            .placement
            .anchor_px(self.screen, self.scale, frame);
        (center - self.canvas.width as f32 * 0.5).round() as i32
    }
    pub fn cursor(&self, model: &Model, frame: Frame) -> Option<(f32, f32)> {
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) } == 0 || p.y < 0 {
            return None;
        }
        // Invert the same placement and transform that draw() will use this frame.
        let x = (p.x - self.origin_x(model, frame)) as f32 / self.scale;
        Some((
            (x - WIDTH * 0.5) / frame.zoom + WIDTH * 0.5 - frame.shift,
            p.y as f32 / (self.scale * frame.zoom),
        ))
    }
    pub fn top_edge(&self, expanded: bool, model: &Model) -> bool {
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) } == 0 {
            return false;
        }
        at_edge(
            self.center_px(),
            self.scale,
            expanded,
            model,
            p.x as f32,
            p.y as f32,
        )
    }
    pub fn draw(
        &mut self,
        hwnd: HWND,
        model: &Model,
        frame: Frame,
        hot: Action,
        time: &str,
    ) -> Result<()> {
        self.origin.x = self.origin_x(model, frame);
        let size = SIZE {
            cx: self.canvas.width as i32,
            cy: self.canvas.height as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            // The 32-bit DIB above has no row padding and outlives this slice.
            let bytes =
                std::slice::from_raw_parts_mut(self.pixels, (size.cx * size.cy * 4) as usize);
            view::render(&mut self.canvas, model, frame, hot, time, bytes)?;
            LIGHTS.set(crate::islands::dot_origin(model, frame).map(|(x, y)| {
                let shift = frame.shift;
                let scale = self.scale * frame.zoom;
                let x = self.origin.x as f32
                    + WIDTH * 0.5 * self.scale
                    + (x + shift - WIDTH * 0.5) * scale;
                let y = self.origin.y as f32 + y * scale;
                let end = if model.privacy == [true, true] {
                    17.
                } else {
                    5.
                };
                [
                    (x - 5. * scale).floor() as i32,
                    (y - 5. * scale).floor() as i32,
                    (x + end * scale).ceil() as i32,
                    (y + 5. * scale).ceil() as i32,
                ]
            }));
            if UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &self.origin,
                &size,
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.original);
            DeleteObject(self.dib);
            DeleteDC(self.dc);
        }
    }
}

// Wait for either a frame deadline or input. Keep the timer local to this
// window, and use ordinary message waits when no animation is running.
pub struct Pacer {
    timer: HANDLE,
    pub interval: Duration,
}
impl Pacer {
    pub fn new() -> Self {
        unsafe {
            let timer = CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            );
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            EnumDisplaySettingsW(null(), ENUM_CURRENT_SETTINGS, &mut mode);
            let hz = if mode.dmDisplayFrequency < 24 {
                60
            } else {
                mode.dmDisplayFrequency.min(360)
            };
            Self {
                timer,
                interval: Duration::from_secs_f64(1. / hz as f64),
            }
        }
    }
    pub fn wait(&self, delay: Duration) {
        if delay.is_zero() {
            return;
        }
        unsafe {
            if delay < Duration::from_millis(21) && !self.timer.is_null() {
                let due = -((delay.as_nanos() / 100).max(1) as i64);
                if SetWaitableTimer(self.timer, &due, 0, None, null(), 0) != 0 {
                    MsgWaitForMultipleObjectsEx(
                        1,
                        &self.timer,
                        100,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    return;
                }
            }
            MsgWaitForMultipleObjectsEx(
                0,
                null(),
                delay.as_millis().max(1) as u32,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }
    }
}
impl Drop for Pacer {
    fn drop(&mut self) {
        if !self.timer.is_null() {
            unsafe {
                CloseHandle(self.timer);
            }
        }
    }
}
fn at_edge(
    center: f32,
    scale: f32,
    expanded: bool,
    model: &Model,
    screen_x: f32,
    screen_y: f32,
) -> bool {
    let (x, y) = model.point((screen_x - center) / scale + WIDTH / 2., screen_y / scale);
    let x = x - WIDTH / 2.;
    if !(0.0..=if expanded { 13. } else { 18. }).contains(&y) {
        return false;
    }
    let w = (model.shape().w / 2.).max(94.);
    if expanded || x.abs() <= w {
        return x.abs() <= w;
    }
    let side = model.sides()[usize::from(x >= 0.)];
    side.width > 0.
        && x.abs() <= w + side.width + side.extra + crate::islands::gap(model.shape().wing)
}
#[test]
fn reveal_zone_follows_saved_location_even_while_hidden() {
    use crate::{model::*, options::*};
    for style in [Style::Island, Style::Notch] {
        let mut m = Model::new(Preferences {
            size: 140,
            hide: true,
            style,
            ..Default::default()
        });
        m.prefs.options.placement.anchor = 8000;
        m.media = Some(crate::fixtures::sample());
        m.prefs.options.layouts[LYRICS] = Mode::Full;
        let f = Frame::target(&m, std::time::Instant::now(), 0.);
        assert_eq!(f.visibility, 0.);
        let cx = m.prefs.options.placement.anchor_px(2560., 1.25, f);
        assert!(at_edge(cx, 1.25, false, &m, cx, 13.));
        assert!(!at_edge(cx, 1.25, false, &m, 1280., 0.));
        assert!(!at_edge(cx, 1.25, false, &m, cx, 60.));
        m.reveal(std::time::Instant::now());
        assert_eq!(
            Frame::target(&m, std::time::Instant::now(), 0.).visibility,
            1.
        );
    }
}
