//! Discord desktop public client. No application secret or user password.
use crate::http;
use windows::Security::Cryptography::{
    Core::{HashAlgorithmNames, HashAlgorithmProvider},
    CryptographicBuffer as Buffer,
};
use windows_sys::Win32::{
    Foundation::HWND,
    Security::Credentials::*,
    System::{DataExchange::*, Memory::*},
};

pub fn client_id(s: &str) -> Option<u64> {
    let id = s.trim();
    ((16..=20).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_digit())
        && !id.starts_with('0'))
    .then(|| id.parse().ok())
    .flatten()
}
pub fn configured() -> u64 {
    std::env::var("GLINT_DISCORD_CLIENT_ID")
        .ok()
        .as_deref()
        .and_then(client_id)
        .or_else(|| option_env!("GLINT_DISCORD_CLIENT_ID").and_then(client_id))
        // The public Glint application identifier is safe to ship. Builds
        // for a different application can override it without source edits.
        .unwrap_or(1_588_197_182_798_827_604)
}
// Only called from the explicit Paste ID button. Read at most one short ID.
pub fn paste_id(hwnd: HWND) -> Option<u64> {
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(13);
            if handle.is_null() {
                return None;
            }
            let count = (GlobalSize(handle) / 2).min(24);
            let ptr = GlobalLock(handle) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let slice = std::slice::from_raw_parts(ptr, count);
            let id = slice
                .iter()
                .position(|&n| n == 0)
                .and_then(|len| String::from_utf16(&slice[..len]).ok())
                .and_then(|s| client_id(&s));
            GlobalUnlock(handle);
            id
        })();
        CloseClipboard();
        result
    }
}
fn urlsafe(s: windows::core::HSTRING) -> String {
    s.to_string_lossy()
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}
fn challenge(verifier: &str) -> windows::core::Result<String> {
    let sha = HashAlgorithmProvider::OpenAlgorithm(&HashAlgorithmNames::Sha256()?)?;
    let hash = sha.HashData(&Buffer::CreateFromByteArray(verifier.as_bytes())?)?;
    Ok(urlsafe(Buffer::EncodeToBase64String(&hash)?))
}
pub fn pkce() -> windows::core::Result<(String, String)> {
    let v = urlsafe(Buffer::EncodeToBase64String(&Buffer::GenerateRandom(32)?)?);
    Ok((challenge(&v)?, v))
}
fn target(id: u64) -> Vec<u16> {
    format!("Glint/Discord/{id}/refresh")
        .encode_utf16()
        .chain(Some(0))
        .collect()
}
pub fn forget(id: u64) {
    if id != 0 {
        unsafe {
            CredDeleteW(target(id).as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}
fn save(id: u64, token: &str) {
    if token.is_empty() || token.len() > 2400 {
        return;
    }
    let mut key = target(id);
    let mut user: Vec<_> = "Glint Discord".encode_utf16().chain(Some(0)).collect();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: key.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlobSize: token.len() as u32,
        CredentialBlob: token.as_ptr().cast_mut(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe {
        CredWriteW(&cred, 0);
    }
}
fn stored(id: u64) -> Option<String> {
    let mut ptr = std::ptr::null_mut();
    unsafe {
        if CredReadW(target(id).as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
            return None;
        }
        let cred = &*ptr;
        let token =
            if !cred.CredentialBlob.is_null() && (1..=2400).contains(&cred.CredentialBlobSize) {
                std::str::from_utf8(std::slice::from_raw_parts(
                    cred.CredentialBlob,
                    cred.CredentialBlobSize as usize,
                ))
                .ok()
                .map(str::to_string)
            } else {
                None
            };
        CredFree(ptr.cast());
        token
    }
}
fn exchange(id: u64, grant: String) -> Result<String, &'static str> {
    let form = format!("client_id={id}&{grant}");
    let (status, body) = http::response("discord.com", "/api/oauth2/token", Some(&form))
        .ok_or("Discord HTTPS unavailable")?;
    let response: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "Unexpected Discord response")?;
    if status != 200 {
        return Err(oauth_error(status, &response));
    }
    let access = response["access_token"]
        .as_str()
        .ok_or("Missing access token")?
        .to_string();
    if let Some(refresh) = response["refresh_token"].as_str() {
        save(id, refresh)
    }
    Ok(access)
}
fn oauth_error(status: u32, response: &serde_json::Value) -> &'static str {
    let detail = response["error_description"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match response["error"].as_str().unwrap_or_default() {
        _ if status == 429 => "Discord rate limit. Retry later",
        _ if detail.contains("redirect") => "Check OAuth redirect settings",
        _ if detail.contains("verifier") || detail.contains("challenge") => "Check PKCE settings",
        "invalid_client" | "unauthorized_client" => "Check Public Client in Discord",
        "invalid_grant" => "Grant expired. Reconnect",
        "invalid_scope" => "Discord rejected the requested scopes",
        "invalid_request" => "Invalid OAuth request",
        _ => "OAuth exchange failed",
    }
}
pub fn authorize(id: u64, code: &str, verifier: &str) -> Result<String, &'static str> {
    exchange(
        id,
        format!(
            "grant_type=authorization_code&code={}&code_verifier={}&redirect_uri=http%3A%2F%2F127.0.0.1%2Fcallback",
            http::encode(code),
            http::encode(verifier)
        ),
    )
}
pub fn refresh(id: u64) -> Option<String> {
    exchange(
        id,
        format!(
            "grant_type=refresh_token&refresh_token={}",
            http::encode(&stored(id)?)
        ),
    )
    .ok()
}
#[test]
fn public_client_and_pkce() -> windows::core::Result<()> {
    unsafe {
        windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        )?;
    }
    assert_eq!(
        challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")?,
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let (c, v) = pkce()?;
    assert_eq!((c.len(), v.len()), (43, 43));
    assert!(client_id("123456789012345678").is_some());
    assert!(client_id("not a client id").is_none());
    Ok(())
}
