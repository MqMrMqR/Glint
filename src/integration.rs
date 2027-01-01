//! Per-user shell preferences shared by Glint and Glint Settings.
use std::ptr::null_mut;
use windows_sys::{
    Win32::{Foundation::HWND, System::Registry::*, UI::WindowsAndMessaging::*},
    core::w,
};
pub const CLASS: *const u16 = w!("Glint.NotificationOverlay.v1");
pub const REFRESH: u32 = WM_APP + 13;
pub const OPEN_TAB: u32 = WM_APP + 14;
pub const SETTING: u32 = WM_APP + 15;
pub fn window() -> HWND {
    unsafe { FindWindowW(CLASS, std::ptr::null()) }
}
const KEY: *const u16 = w!("Software\\MqMrMqR\\Glint");
pub const TRAY: *const u16 = w!("Tray");
pub const EVENTS: *const u16 = w!("LocalEvents");
fn flag(name: *const u16) -> bool {
    let mut b = 0u32;
    let mut size = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            name,
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut b as *mut u32).cast(),
            &mut size,
        ) == 0
            && b == 1
    }
}
pub fn tray() -> bool {
    flag(TRAY)
}
pub fn events() -> bool {
    flag(EVENTS)
}
#[allow(dead_code)]
pub fn set(name: *const u16, on: bool) -> bool {
    let b = u32::from(on);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            KEY,
            name,
            REG_DWORD,
            (&b as *const u32).cast(),
            4,
        ) == 0
    }
}
