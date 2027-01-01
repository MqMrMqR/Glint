//! Metadata-only Windows events. No clipboard data, key stream or camera frames.
use crate::options::*;
use std::{
    ptr::{null, null_mut},
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Media::Audio::*,
        System::{DataExchange::*, Registry::*},
        UI::{Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::w,
};
pub struct Signals {
    hwnd: HWND,
    watching: bool,
    last_clip: u32,
    paste: bool,
    shot: bool,
    last_check: Instant,
    last_privacy: Instant,
}
impl Signals {
    pub fn new(hwnd: HWND, opts: Options) -> Self {
        let mut s = Self {
            hwnd,
            watching: false,
            last_clip: 0,
            paste: false,
            shot: false,
            last_check: Instant::now() - Duration::from_secs(1),
            last_privacy: Instant::now() - Duration::from_secs(2),
        };
        s.update(opts);
        s
    }
    pub fn update(&mut self, opts: Options) {
        let requested = opts.layouts[COPY] != Mode::Off || opts.layouts[SHOT] != Mode::Off;
        if requested != self.watching {
            unsafe {
                self.last_clip = GetClipboardSequenceNumber();
                if requested {
                    self.watching = AddClipboardFormatListener(self.hwnd) != 0;
                } else {
                    RemoveClipboardFormatListener(self.hwnd);
                    self.watching = false;
                }
            }
        }
    }
    pub fn clip(&mut self) -> Option<usize> {
        if !self.watching {
            return None;
        }
        unsafe {
            let next = GetClipboardSequenceNumber();
            if next == self.last_clip {
                return None;
            }
            self.last_clip = next;
            if IsClipboardFormatAvailable(8) != 0
                || IsClipboardFormatAvailable(17) != 0
                || IsClipboardFormatAvailable(2) != 0
            {
                Some(SHOT)
            } else if IsClipboardFormatAvailable(13) != 0 || IsClipboardFormatAvailable(15) != 0 {
                Some(COPY)
            } else {
                None
            }
        }
    }
    pub fn shortcut(&mut self, opts: Options) -> Option<usize> {
        let down = |k: u16| unsafe { GetAsyncKeyState(k as i32) < 0 };
        let paste = opts.layouts[PASTE] != Mode::Off
            && ((down(VK_CONTROL) && down(VK_V)) || (down(VK_SHIFT) && down(VK_INSERT)));
        let shot = opts.layouts[SHOT] != Mode::Off && down(VK_SNAPSHOT);
        let event = if paste && !self.paste {
            Some(PASTE)
        } else if shot && !self.shot {
            Some(SHOT)
        } else {
            None
        };
        self.paste = paste;
        self.shot = shot;
        event
    }
    pub fn environment(
        &mut self,
        now: Instant,
        opts: Options,
    ) -> (Option<bool>, Option<[bool; 2]>) {
        let full = if now.saturating_duration_since(self.last_check) > Duration::from_millis(200) {
            self.last_check = now;
            Some(opts.hide_full && fullscreen(self.hwnd))
        } else {
            None
        };
        let privacy = if opts.privacy
            && now.saturating_duration_since(self.last_privacy) > Duration::from_millis(900)
        {
            self.last_privacy = now;
            Some([in_use("microphone"), in_use("webcam")])
        } else {
            None
        };
        (full, privacy)
    }
}
impl Drop for Signals {
    fn drop(&mut self) {
        if self.watching {
            unsafe {
                RemoveClipboardFormatListener(self.hwnd);
            }
        }
    }
}
fn fullscreen(ours: HWND) -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() || window == ours || window == GetShellWindow() || IsIconic(window) != 0
        {
            return false;
        }
        let mut class = [0; 64];
        let len = GetClassNameW(window, class.as_mut_ptr(), 64);
        if matches!(
            String::from_utf16_lossy(&class[..len.max(0) as usize]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd"
        ) {
            return false;
        }
        let mut rc = RECT::default();
        if GetClientRect(window, &mut rc) == 0 {
            return false;
        }
        let mut point = POINT::default();
        if ClientToScreen(window, &mut point) == 0 {
            return false;
        }
        point.x <= 0
            && point.y <= 0
            && point.x + rc.right >= GetSystemMetrics(SM_CXSCREEN)
            && point.y + rc.bottom >= GetSystemMetrics(SM_CYSCREEN)
    }
}
fn in_use(capability: &str) -> bool {
    // Windows capability access records are best-effort and read-only.
    fn active(parent: HKEY, path: *const u16, depth: u8) -> bool {
        unsafe {
            let mut key = null_mut();
            if RegOpenKeyExW(parent, path, 0, KEY_READ, &mut key) != 0 {
                return false;
            }
            let qword = |name| {
                let mut value = 0u64;
                let mut len = 8;
                let ok = RegGetValueW(
                    key,
                    null(),
                    name,
                    RRF_RT_REG_QWORD,
                    null_mut(),
                    (&mut value as *mut u64).cast(),
                    &mut len,
                ) == 0;
                ok.then_some(value)
            };
            let mut found = qword(w!("LastUsedTimeStop")) == Some(0)
                && qword(w!("LastUsedTimeStart")).is_some_and(|v| v != 0);
            if !found && depth > 0 {
                let mut name = [0u16; 512];
                for i in 0..2048 {
                    let mut n = 511;
                    if RegEnumKeyExW(
                        key,
                        i,
                        name.as_mut_ptr(),
                        &mut n,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                    ) != 0
                    {
                        break;
                    }
                    name[n as usize] = 0;
                    if active(key, name.as_ptr(), depth - 1) {
                        found = true;
                        break;
                    }
                }
            }
            RegCloseKey(key);
            found
        }
    }
    let path = format!(
        r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{capability}"
    );
    let path: Vec<_> = path.encode_utf16().chain(Some(0)).collect();
    active(HKEY_CURRENT_USER, path.as_ptr(), 3) || active(HKEY_LOCAL_MACHINE, path.as_ptr(), 3)
}
pub fn notifications() {
    unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            w!("ms-settings:notifications"),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
pub fn chime() {
    // A short original UI click with a soft, decaying resonator.
    static WAVE: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = WAVE.get_or_init(|| {
        let hz = 44100u32;
        let count = hz / 4;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + count * 2).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        out.extend(hz.to_le_bytes());
        out.extend((hz * 2).to_le_bytes());
        out.extend(b"\x02\0\x10\0data");
        out.extend((count * 2).to_le_bytes());
        for n in 0..count {
            let t = n as f32 / hz as f32;
            let envelope = (1. - (-600. * t).exp()) * (-24. * t).exp();
            let phase = std::f32::consts::TAU * t * (1010. - 140. * t);
            let s = (phase.sin() + 0.22 * (2.16 * phase).sin()) * envelope;
            out.extend(((s * 4900.) as i16).to_le_bytes());
        }
        out
    });
    unsafe {
        PlaySoundW(
            bytes.as_ptr().cast(),
            null_mut(),
            SND_ASYNC | SND_MEMORY | SND_NODEFAULT | SND_NOSTOP,
        );
    }
}
