//! PoE account session (POESESSID) captured once from the in-app
//! login window (Steam login included, it is a button on the
//! official login page). Stored locally only, DPAPI-encrypted on
//! Windows, never logged, never sent anywhere except
//! pathofexile.com trade requests, so searches use the account
//! rate-limit bucket instead of the stricter anonymous IP bucket.

use std::path::PathBuf;
use std::sync::Mutex;

static SESSION: Mutex<Option<String>> = Mutex::new(None);

pub fn session_path() -> PathBuf {
    crate::settings::Settings::path().with_file_name("session.bin")
}

/// Validate a POESESSID value before storing/sending: opaque token,
/// no whitespace or header separators (header injection guard).
pub fn valid_session(value: &str) -> bool {
    value.len() >= 16 && value.len() <= 512
        && value.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

pub fn set_session(value: Option<String>) {
    let value = value.filter(|v| valid_session(v));
    crate::log::log(if value.is_some() {
        "poe session cookie set (value not logged)"
    } else { "poe session cookie cleared" });
    if let Ok(mut s) = SESSION.lock() { *s = value; }
}

/// Decides when the login window should verify a POESESSID it just
/// read from the webview cookies. The window may open already logged
/// in (persistent webview profile, page still on /login showing the
/// account), so capture must not wait for a navigation away from
/// /login: the first valid cookie is verified immediately, a changed
/// cookie (anonymous -> logged in) is verified at once, and the same
/// cookie is only re-verified after a pause so an anonymous cookie
/// does not hammer /api/profile while the user is still logging in.
#[derive(Default)]
pub struct SessionCapturePoll {
    // WebView2 can return several POESESSID cookies at once (host
    // www.pathofexile.com vs domain .pathofexile.com, different
    // paths): a stale anonymous one first in the list used to win
    // the old .find() and the logged-in one was never tried, which
    // is exactly "my-account shows my account, app never changes".
    // Track attempts per candidate value, verify every candidate.
    attempts: Vec<(String, u64)>,
}

impl SessionCapturePoll {
    pub fn should_verify(&mut self, value: &str, now_ms: u64) -> bool {
        if !valid_session(value) { return false; }
        if let Some((_, last)) = self.attempts.iter_mut().find(|(v, _)| v == value) {
            if now_ms.saturating_sub(*last) < 5_000 { return false; }
            *last = now_ms;
            return true;
        }
        if self.attempts.len() >= 16 { self.attempts.remove(0); }
        self.attempts.push((value.to_string(), now_ms));
        true
    }
}

/// Order POESESSID candidates from the webview cookie jar: domain
/// cookie (.pathofexile.com, the one GGG sets at login) first, then
/// root path, then httpOnly. Dedupes identical values. Metadata
/// only in, values out, nothing logged here.
pub fn order_session_candidates(
    mut cands: Vec<(String, Option<String>, Option<String>, Option<bool>)>,
) -> Vec<String> {
    cands.truncate(32);
    cands.sort_by_key(|(_, domain, path, http_only)| {
        let domain_rank = match domain.as_deref() {
            Some(".pathofexile.com") => 0,
            Some("pathofexile.com") => 1,
            Some("www.pathofexile.com") => 2,
            _ => 3,
        };
        let path_rank = if path.as_deref() == Some("/") { 0 } else { 1 };
        let http_rank = if *http_only == Some(true) { 0 } else { 1 };
        (domain_rank, path_rank, http_rank)
    });
    let mut out: Vec<String> = Vec::new();
    for (value, ..) in cands {
        if out.len() < 16 && valid_session(&value) && !out.contains(&value) { out.push(value); }
    }
    out
}

/// Account name out of a /api/profile body, tolerating the shapes
/// GGG has used (top-level name, nested account.name).
pub fn profile_account_name(v: &serde_json::Value) -> Option<String> {
    v["name"].as_str()
        .or_else(|| v["account"]["name"].as_str())
        .or_else(|| v["profile"]["name"].as_str())
        .filter(|n| !n.is_empty())
        .map(|n| n.chars().take(128).collect())
}

pub fn has_session() -> bool {
    SESSION.lock().map(|s| s.is_some()).unwrap_or(false)
}

/// Cookie header for trade requests, if logged in.
pub fn cookie_header() -> Option<String> {
    SESSION.lock().ok()?.as_ref().map(|v| format!("POESESSID={v}"))
}

pub fn save_session(value: &str) -> std::io::Result<()> {
    if !valid_session(value) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid session"));
    }
    let p = session_path();
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    std::fs::write(&p, protect(value.as_bytes())?)?;
    set_session(Some(value.to_string()));
    Ok(())
}

pub fn load_session() -> bool {
    let Ok(bytes) = std::fs::read(session_path()) else { return false };
    if bytes.len() > 4096 { return false; }
    let Some(plain) = unprotect(&bytes) else { return false };
    let Ok(value) = String::from_utf8(plain) else { return false };
    if !valid_session(&value) { return false; }
    set_session(Some(value));
    true
}

pub fn clear_session() {
    let _ = std::fs::remove_file(session_path());
    set_session(None);
}

/// Verify a candidate cookie really is a logged-in account (an
/// anonymous POESESSID exists before login too). Returns the
/// account name. Cookie value is never logged.
pub fn verify_session(value: &str) -> Option<String> {
    if !valid_session(value) {
        crate::log::log("poe profile verify skipped: candidate value invalid shape");
        return None;
    }
    let resp = match crate::trade::http_client()
        .get("https://www.pathofexile.com/api/profile")
        .header("Accept", "application/json")
        .header("Referer", "https://www.pathofexile.com/my-account")
        .header("Cookie", format!("POESESSID={value}"))
        .send() {
        Ok(r) => r,
        Err(e) => {
            crate::log::log(&format!("poe profile verify network error: {e}"));
            return None;
        }
    };
    let status = resp.status().as_u16();
    let text = crate::trade::read_response_text_limited(resp, 64 * 1024)
        .unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let keys: Vec<&str> = v.as_object()
        .map(|o| o.keys().map(|k| k.as_str()).collect())
        .unwrap_or_default();
    // Status and JSON keys only, never the cookie value.
    crate::log::log(&format!(
        "poe profile verify http={status} keys={keys:?} body_len={}", text.len()));
    if status != 200 { return None; }
    profile_account_name(&v)
}

#[cfg(not(windows))]
fn protect(bytes: &[u8]) -> std::io::Result<Vec<u8>> { Ok(bytes.to_vec()) }
#[cfg(not(windows))]
fn unprotect(bytes: &[u8]) -> Option<Vec<u8>> { Some(bytes.to_vec()) }

#[cfg(windows)]
fn protect(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    dpapi(bytes, true).ok_or_else(|| std::io::Error::new(
        std::io::ErrorKind::Other, "DPAPI protect failed"))
}
#[cfg(windows)]
fn unprotect(bytes: &[u8]) -> Option<Vec<u8>> { dpapi(bytes, false) }

/// Windows DPAPI (CryptProtectData / CryptUnprotectData), current
/// user scope: the blob only decrypts for this Windows account.
#[cfg(windows)]
fn dpapi(input: &[u8], protect_it: bool) -> Option<Vec<u8>> {
    use std::ffi::c_void;
    #[repr(C)]
    struct DataBlob { cb_data: u32, pb_data: *mut u8 }
    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(p_data_in: *mut DataBlob, sz_data_descr: *const u16,
            p_optional_entropy: *mut DataBlob, pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void, dw_flags: u32,
            p_data_out: *mut DataBlob) -> i32;
        fn CryptUnprotectData(p_data_in: *mut DataBlob, ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *mut DataBlob, pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void, dw_flags: u32,
            p_data_out: *mut DataBlob) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" { fn LocalFree(h_mem: *mut c_void) -> *mut c_void; }
    let mut inp = DataBlob { cb_data: input.len() as u32,
        pb_data: input.as_ptr() as *mut u8 };
    let mut out = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
    let ok = unsafe {
        if protect_it {
            CryptProtectData(&mut inp, std::ptr::null(), std::ptr::null_mut(),
                std::ptr::null_mut(), std::ptr::null_mut(), 0, &mut out)
        } else {
            CryptUnprotectData(&mut inp, std::ptr::null_mut(), std::ptr::null_mut(),
                std::ptr::null_mut(), std::ptr::null_mut(), 0, &mut out)
        }
    };
    if ok == 0 || out.pb_data.is_null() { return None; }
    let bytes = unsafe {
        std::slice::from_raw_parts(out.pb_data, out.cb_data as usize).to_vec()
    };
    unsafe { LocalFree(out.pb_data as *mut c_void) };
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn session_validation_rejects_injection() {
        assert!(valid_session("0123456789abcdef0123456789abcdef"));
        assert!(!valid_session("short"));
        assert!(!valid_session("0123456789abcdef; other=1"));
        assert!(!valid_session("0123456789abcdef\r\nX: y"));
        assert!(!valid_session(""));
    }
    #[test] fn capture_poll_verifies_existing_session_immediately() {
        // Already logged in when the window opens: first cookie seen
        // verifies at once, no navigation or relogin needed.
        let mut poll = SessionCapturePoll::default();
        assert!(poll.should_verify("0123456789abcdef0123456789abcdef", 0));
        // Same cookie is not re-verified every poll tick.
        assert!(!poll.should_verify("0123456789abcdef0123456789abcdef", 500));
        assert!(!poll.should_verify("0123456789abcdef0123456789abcdef", 4_999));
        // After the pause it retries (transient verify failure).
        assert!(poll.should_verify("0123456789abcdef0123456789abcdef", 5_000));
        // Cookie changing at login verifies immediately.
        assert!(poll.should_verify("fedcba9876543210fedcba9876543210", 5_100));
        // Invalid values never verify.
        assert!(!poll.should_verify("short", 9_999));
    }
    #[test] fn candidates_domain_cookie_first_all_tried() {
        let anon = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string();
        let logged = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string();
        let out = order_session_candidates(vec![
            (anon.clone(), Some("www.pathofexile.com".into()), Some("/".into()), Some(true)),
            (logged.clone(), Some(".pathofexile.com".into()), Some("/".into()), Some(true)),
            (logged.clone(), Some(".pathofexile.com".into()), Some("/".into()), Some(true)),
            ("short".into(), Some(".pathofexile.com".into()), Some("/".into()), Some(true)),
        ]);
        assert_eq!(out, vec![logged, anon]);
        // Both candidates verify on first sight, independently.
        let mut poll = SessionCapturePoll::default();
        assert!(poll.should_verify(&out[0], 0));
        assert!(poll.should_verify(&out[1], 0));
        assert!(!poll.should_verify(&out[0], 500));
    }
    #[test] fn profile_name_shapes() {
        assert_eq!(profile_account_name(&serde_json::json!({"name":"iSelecT#0972"})).as_deref(), Some("iSelecT#0972"));
        assert_eq!(profile_account_name(&serde_json::json!({"account":{"name":"X#1"}})).as_deref(), Some("X#1"));
        assert_eq!(profile_account_name(&serde_json::json!({"error":{"code":8}})), None);
    }
    #[test] fn cookie_header_only_when_set() {
        set_session(None);
        assert_eq!(cookie_header(), None);
        set_session(Some("0123456789abcdef0123456789abcdef".into()));
        assert_eq!(cookie_header().as_deref(),
            Some("POESESSID=0123456789abcdef0123456789abcdef"));
        set_session(None);
    }
}
