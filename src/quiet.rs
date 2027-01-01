//! An explicit session uses the Windows Settings Do not disturb toggle.
//! Never alter the user's existing DND session, priority list or history.
use std::{
    ptr::{null, null_mut},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::{Com::*, Variant::VARIANT, WinRT::*},
        UI::Accessibility::*,
    },
    core::Result,
};
use windows_sys::{
    Win32::{Foundation::CloseHandle, System::Threading::*, UI::WindowsAndMessaging::*},
    core::w,
};

const DND: &str = "SystemSettings_Notifications_QuietHours_MuteNotification_Enabled_ToggleSwitch";
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    #[default]
    Off,
    Working,
    Owned,
    Existing,
    Unavailable,
    Restore,
}
impl State {
    pub fn caption(self) -> (&'static str, &'static str) {
        match self {
            Self::Off => ("Start Windows Do not disturb", "Quiet"),
            Self::Working => ("Opening Windows Settings…", "Wait"),
            Self::Owned => ("Windows Do not disturb is on", "Restore"),
            Self::Existing => ("Already on in Windows", "Check"),
            Self::Unavailable => ("Open Windows notification settings", "Manage"),
            Self::Restore => ("Restore Do not disturb in Windows", "Retry"),
        }
    }
    fn owned(self) -> bool {
        matches!(self, Self::Owned | Self::Restore)
    }
}
pub const UPDATE: u32 = WM_APP + 10;
fn settings_pid(pid: u32) -> bool {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return false;
        }
        let mut text = [0u16; 512];
        let mut size = text.len() as u32;
        let success = QueryFullProcessImageNameW(p, 0, text.as_mut_ptr(), &mut size) != 0;
        CloseHandle(p);
        let Ok(dir) = std::env::var("SystemRoot") else {
            return false;
        };
        success
            && String::from_utf16_lossy(&text[..size as usize])
                .eq_ignore_ascii_case(&format!(r"{dir}\ImmersiveControlPanel\SystemSettings.exe"))
    }
}
fn switch(api: &IUIAutomation) -> Result<IUIAutomationTogglePattern> {
    unsafe {
        let cond = api.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(DND))?;
        for class in [
            w!("ApplicationFrameWindow"),
            w!("Windows.UI.Core.CoreWindow"),
        ] {
            let mut handle = null_mut();
            loop {
                handle = FindWindowExW(null_mut(), handle, class, null());
                if handle.is_null() {
                    break;
                }
                if IsWindowVisible(handle) == 0 {
                    continue;
                }
                if let Ok(w) = api.ElementFromHandle(HWND(handle))
                    && let Ok(toggle) = w.FindFirst(TreeScope_Descendants, &cond)
                    && toggle.CurrentIsEnabled()?.as_bool()
                    && settings_pid(toggle.CurrentProcessId()? as u32)
                {
                    return toggle.GetCurrentPatternAs(UIA_TogglePatternId);
                }
            }
        }
        Err(windows::core::Error::empty())
    }
}
fn set(on: bool) -> Result<State> {
    unsafe {
        let api: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        let mut button = switch(&api);
        if button.is_err() {
            crate::signals::notifications();
            let start = Instant::now();
            while button.is_err() && start.elapsed() < Duration::from_secs(4) {
                std::thread::sleep(Duration::from_millis(180));
                button = switch(&api);
            }
        }
        let button = button?;
        let previous = button.CurrentToggleState()?;
        if previous == ToggleState_On && on {
            return Ok(State::Existing);
        }
        if previous == ToggleState_Off && !on {
            return Ok(State::Off);
        }
        if previous != ToggleState_Off && previous != ToggleState_On {
            return Err(windows::core::Error::empty());
        }
        button.Toggle()?;
        std::thread::sleep(Duration::from_millis(130));
        if let Ok(now) = button.CurrentToggleState()
            && now == previous
        {
            return Err(windows::core::Error::empty());
        }
        Ok(if on { State::Owned } else { State::Off })
    }
}
pub struct Quiet {
    tx: mpsc::Sender<Option<bool>>,
    pub rx: mpsc::Receiver<State>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Quiet {
    pub fn new(target: windows_sys::Win32::Foundation::HWND) -> Self {
        let (tx, requests) = mpsc::channel::<Option<bool>>();
        let (updates, rx) = mpsc::channel();
        let hwnd = target as usize;
        let thread = std::thread::spawn(move || {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                return;
            }
            let mut owned = false;
            while let Ok(Some(on)) = requests.recv() {
                if !on && !owned {
                    continue;
                }
                let state = set(on).unwrap_or(if owned {
                    State::Restore
                } else {
                    State::Unavailable
                });
                owned = state.owned();
                let _ = updates.send(state);
                unsafe {
                    PostMessageW(hwnd as _, UPDATE, 0, 0);
                }
            }
            if owned && set(false).is_err() {
                crate::signals::notifications();
            }
            unsafe {
                RoUninitialize();
            }
        });
        Self {
            tx,
            rx,
            thread: Some(thread),
        }
    }
    pub fn request(&self, state: State) -> State {
        if state == State::Working {
            return state;
        }
        if state == State::Unavailable {
            crate::signals::notifications();
            return State::Off;
        }
        if self.tx.send(Some(!state.owned())).is_ok() {
            State::Working
        } else {
            State::Unavailable
        }
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Some(false));
    }
}
impl Drop for Quiet {
    fn drop(&mut self) {
        let _ = self.tx.send(None);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
#[test]
#[ignore = "read-only check with Windows Notifications settings open"]
fn inspect_dnd() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let api: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        let value = switch(&api)?.CurrentToggleState()?;
        assert!(value == ToggleState_On || value == ToggleState_Off);
        Ok(())
    }
}
