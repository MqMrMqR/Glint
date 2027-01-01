#![windows_subsystem = "windows"]
#![allow(non_snake_case)]
//! Standalone, keyboard-accessible Windows settings. Glint remains the sole
//! writer of preferences.ini so edits never replace a running user's layout.
#[path = "../idle.rs"]
mod idle;
use idle::Idle;
#[path = "../integration.rs"]
mod integration;
use std::{
    path::PathBuf,
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
    core::w,
};
const CLASS: *const u16 = w!("Glint.Settings.v1");
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn engine() -> Option<HWND> {
    if !integration::window().is_null() {
        return Some(integration::window());
    }
    let path = std::env::current_exe().ok()?.with_file_name("Glint.exe");
    std::process::Command::new(path).spawn().ok()?;
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(50));
        let handle = integration::window();
        if !handle.is_null() {
            return Some(handle);
        }
    }
    None
}
fn preferences() -> ([bool; 7], Idle) {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Glint")
        .join("preferences.ini");
    let data = std::fs::read_to_string(path).unwrap_or_default();
    let yes = |key: &str, value: &str, default: bool| {
        data.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(k, _)| *k == key)
            .map_or(default, |(_, v)| v == value)
    };
    let idle = data
        .lines()
        .find_map(|line| line.strip_prefix("idle="))
        .map(Idle::parse)
        .unwrap_or_default();
    (
        [
            yes("style", "island", true),
            yes("auto_hide", "on", false),
            yes("hide_full", "true", true),
            yes("chime", "true", true),
            yes("lyrics", "on", true),
            integration::tray(),
            integration::events(),
        ],
        idle,
    )
}
fn refresh(hwnd: HWND) {
    let (flags, idle) = preferences();
    unsafe {
        SendMessageW(GetDlgItem(hwnd, 8), CB_SETCURSEL, idle as usize, 0);
    }
    for (i, checked) in flags.into_iter().enumerate() {
        unsafe {
            SendMessageW(
                GetDlgItem(hwnd, i as i32 + 1),
                BM_SETCHECK,
                checked as usize,
                0,
            );
        }
    }
}
unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ACTIVATE if w & 0xffff != 0 => {
                refresh(hwnd);
                0
            }
            WM_COMMAND => {
                let id = w & 0xffff;
                if id == 40 {
                    DestroyWindow(hwnd);
                    return 0;
                }
                if id == 8 && w >> 16 != CBN_SELCHANGE as usize {
                    return 0;
                }
                let state = id <= 7 && SendMessageW(l as HWND, BM_GETCHECK, 0, 0) == 1;
                if id == 6 || id == 7 {
                    let key = if id == 6 {
                        integration::TRAY
                    } else {
                        integration::EVENTS
                    };
                    if !integration::set(key, state) {
                        MessageBoxW(
                            hwnd,
                            w!("Could not save this preference."),
                            w!("Glint Settings"),
                            MB_ICONERROR,
                        );
                        refresh(hwnd);
                        return 0;
                    }
                }
                if let Some(main) = engine() {
                    match id {
                        1..=5 => {
                            PostMessageW(main, integration::SETTING, id, state as isize);
                        }
                        6 | 7 => {
                            PostMessageW(main, integration::REFRESH, id, state as isize);
                        }
                        8 => {
                            let mode = SendMessageW(l as HWND, CB_GETCURSEL, 0, 0);
                            if Idle::ALL.get(mode as usize).is_some() {
                                PostMessageW(main, integration::SETTING, id, mode);
                            }
                        }
                        20..=26 => {
                            PostMessageW(main, integration::OPEN_TAB, id - 20, 0);
                        }
                        30 => {
                            PostMessageW(main, WM_APP + 4, 0, 0);
                        }
                        _ => {}
                    }
                } else {
                    MessageBoxW(
                        hwnd,
                        w!("Keep Glint.exe and Glint-Settings.exe together in the same folder."),
                        w!("Glint Settings"),
                        MB_ICONERROR,
                    );
                    refresh(hwnd);
                }
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
fn main() {
    unsafe {
        let other = FindWindowW(CLASS, null());
        if !other.is_null() {
            ShowWindow(other, SW_RESTORE);
            SetForegroundWindow(other);
            return;
        }
        let module = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            hInstance: module,
            lpfnWndProc: Some(dispatch),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(module, std::ptr::dangling()),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            right: 514,
            bottom: 594,
            ..Default::default()
        };
        AdjustWindowRect(&mut rect, style, 0);
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            CLASS,
            w!("Glint Settings"),
            style,
            ((GetSystemMetrics(SM_CXSCREEN) - w) / 2).max(0),
            ((GetSystemMetrics(SM_CYSCREEN) - h) / 2).max(0),
            w,
            h,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let font = |height: i32, bold: bool| {
            CreateFontW(
                -height,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe UI"),
            )
        };
        let body = font(15, false);
        let title = font(26, true);
        let section = font(16, true);
        let child = |id: usize, text: &str, x, y, cx, cy, f: HFONT| {
            let (class, flags) = if id == 8 {
                (
                    w!("COMBOBOX"),
                    WS_TABSTOP | CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
                )
            } else if id == 0 {
                (w!("STATIC"), 0)
            } else {
                (
                    w!("BUTTON"),
                    WS_TABSTOP
                        | if id < 10 {
                            BS_AUTOCHECKBOX as u32
                        } else {
                            BS_PUSHBUTTON as u32
                        },
                )
            };
            let h = CreateWindowExW(
                0,
                class,
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | flags,
                x,
                y,
                cx,
                cy,
                hwnd,
                id as HMENU,
                module,
                null(),
            );
            SendMessageW(h, WM_SETFONT, f as usize, 1);
            h
        };
        child(0, "Glint Settings", 24, 15, 440, 36, title);
        child(
            0,
            "Right-click the island to open its controls. Changes save instantly.",
            25,
            56,
            473,
            25,
            body,
        );
        child(0, "Appearance and sound", 25, 89, 464, 25, section);
        for (i, name) in [
            "Dynamic Island  (clear for Notch)",
            "Auto-hide between events",
            "Hide in full screen",
            "Play a notification chime",
            "Synced lyrics  ·  Share Spotify track details with LRCLIB",
        ]
        .iter()
        .enumerate()
        {
            child(i + 1, name, 26, 118 + 28 * i as i32, 460, 25, body);
        }
        child(0, "Idle island", 26, 264, 121, 24, body);
        let choices = child(8, "", 148, 260, 340, 160, body);
        for (mode, detail) in Idle::ALL.into_iter().zip([
            "Black when idle",
            "Keep activities on the sides",
            "Slide away when idle",
            "Show time when idle",
        ]) {
            let label = wide(&format!("{}  ·  {}", mode.label(), detail));
            SendMessageW(choices, CB_ADDSTRING, 0, label.as_ptr() as isize);
        }
        child(0, "Windows and integrations", 25, 307, 464, 25, section);
        child(
            6,
            "Show the Glint icon in the system tray",
            26,
            337,
            463,
            25,
            body,
        );
        child(
            7,
            "Allow local apps to send events (API)",
            26,
            365,
            463,
            25,
            body,
        );
        child(
            0,
            "Any local app in your session can send display text when enabled.",
            26,
            393,
            474,
            25,
            body,
        );
        child(0, "Open in the island", 25, 431, 450, 25, section);
        for (i, label) in [
            "General",
            "Islands",
            "Behavior",
            "Pages",
            "Audio",
            "Discord",
            "Tools",
            "Test alert",
        ]
        .iter()
        .enumerate()
        {
            child(
                if i == 7 { 30 } else { 20 + i },
                label,
                24 + 118 * (i as i32 % 4),
                460 + 38 * (i as i32 / 4),
                111,
                32,
                body,
            );
        }
        child(
            0,
            concat!("Glint  ", env!("CARGO_PKG_VERSION")),
            25,
            552,
            250,
            24,
            body,
        );
        child(40, "Done", 378, 544, 111, 32, body);
        refresh(hwnd);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetFocus(GetDlgItem(hwnd, 1));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam == 27 {
                DestroyWindow(hwnd);
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for f in [title, section, body] {
            DeleteObject(f);
        }
    }
}
