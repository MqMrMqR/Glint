//! Bounded HTTPS for user-enabled text lyrics and Discord OAuth.
use serde_json::Value;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::{Win32::Networking::WinHttp::*, core::w};
struct Handle(*mut c_void);
impl Handle {
    fn from(ptr: *mut c_void) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
pub fn encode(text: &str) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            s.push(b as char);
        } else {
            let _ = write!(s, "%{b:02X}");
        }
    }
    s
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn request(host: &str, path: &str, form: Option<&str>) -> Option<Value> {
    let bytes = fetch(host, path, form)?;
    serde_json::from_slice(&bytes).ok()
}
pub fn fetch(host: &str, path: &str, form: Option<&str>) -> Option<Vec<u8>> {
    let (status, bytes) = response(host, path, form)?;
    (status == 200).then_some(bytes)
}
pub fn response(host: &str, path: &str, form: Option<&str>) -> Option<(u32, Vec<u8>)> {
    unsafe {
        let agent = Handle::from(WinHttpOpen(
            w!("Glint/0.9.3 (Windows desktop)"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(agent.0, 4000, 4000, 6000, 8000);
        let connection = Handle::from(WinHttpConnect(agent.0, wide(host).as_ptr(), 443, 0))?;
        let method = if form.is_some() {
            w!("POST")
        } else {
            w!("GET")
        };
        let r = Handle::from(WinHttpOpenRequest(
            connection.0,
            method,
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        if WinHttpSetOption(
            r.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        ) == 0
        {
            return None;
        }
        let data = form.unwrap_or_default();
        let size = data.len() as u32;
        let headers = if form.is_some() {
            w!("Content-Type: application/x-www-form-urlencoded\r\n")
        } else {
            w!("Accept: */*\r\n")
        };
        if WinHttpSendRequest(r.0, headers, u32::MAX, data.as_ptr().cast(), size, size, 0) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut length = 4;
        if WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut length,
            null_mut(),
        ) == 0
        {
            return None;
        }
        let mut bytes = Vec::new();
        let mut part = [0u8; 8192];
        while bytes.len() < 512 * 1024 {
            let mut n = 0;
            if WinHttpReadData(r.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) == 0 {
                return None;
            }
            if n == 0 {
                return Some((status, bytes));
            }
            bytes.extend_from_slice(&part[..n as usize]);
        }
    }
    None
}
