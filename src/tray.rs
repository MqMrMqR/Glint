use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub const CALLBACK: u32 = WM_APP + 16;
pub struct Tray {
    data: NOTIFYICONDATAW,
    active: bool,
}
impl Tray {
    pub fn new(hwnd: HWND) -> Self {
        unsafe {
            let mut data: NOTIFYICONDATAW = std::mem::zeroed();
            data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = hwnd;
            data.uID = 1;
            data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
            data.uCallbackMessage = CALLBACK;
            data.hIcon = LoadIconW(
                GetModuleHandleW(std::ptr::null()),
                std::ptr::dangling::<u16>(),
            );
            if data.hIcon.is_null() {
                data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
            }
            for (d, v) in data
                .szTip
                .iter_mut()
                .zip("Glint · Click for settings".encode_utf16())
            {
                *d = v;
            }
            let mut s = Self {
                data,
                active: false,
            };
            s.sync(false);
            s
        }
    }
    pub fn sync(&mut self, restart: bool) {
        let want = crate::integration::tray();
        if restart {
            self.active = false;
        }
        if self.active != want {
            unsafe {
                self.active =
                    Shell_NotifyIconW(if want { NIM_ADD } else { NIM_DELETE }, &self.data) != 0
                        && want;
            }
        }
    }
    pub fn click(&self, hwnd: HWND, msg: u32) {
        if !self.active {
            return;
        }
        unsafe {
            let choice = match msg {
                WM_LBUTTONUP => 1,
                WM_RBUTTONUP => {
                    let menu = CreatePopupMenu();
                    if menu.is_null() {
                        return;
                    }
                    AppendMenuW(menu, MF_STRING, 1, w!("Glint Settings"));
                    AppendMenuW(menu, MF_STRING, 2, w!("Overlay settings"));
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                    AppendMenuW(menu, MF_STRING, 3, w!("Quit Glint"));
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    let n = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        std::ptr::null(),
                    );
                    DestroyMenu(menu);
                    PostMessageW(hwnd, WM_NULL, 0, 0);
                    n
                }
                _ => return,
            };
            match choice {
                1 => {
                    let launched = std::env::current_exe().ok().and_then(|exe| {
                        std::process::Command::new(exe.with_file_name("Glint-Settings.exe"))
                            .spawn()
                            .ok()
                    });
                    if launched.is_none() {
                        PostMessageW(hwnd, crate::window::SETTINGS, 0, 0);
                    }
                }
                2 => {
                    PostMessageW(hwnd, crate::window::SETTINGS, 0, 0);
                }
                3 => {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        if self.active {
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
        }
    }
}
