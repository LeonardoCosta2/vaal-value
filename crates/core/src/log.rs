//! Tiny append-only diagnostic log so a Windows failure is diagnosable
//! after the fact. Location: %APPDATA%\VaalValue\logs\vaal-value.log
//! (same base as settings). Never logs item text or clipboard content,
//! only event names, sizes and error strings. Rotates at ~1 MB.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub const MAX_LOG_EVENT_CHARS: usize = 4096;
pub const MAX_LOG_BYTES: u64 = 1_000_000;
fn bounded_event(event: &str) -> std::borrow::Cow<'_, str> {
    if event.chars().count() <= MAX_LOG_EVENT_CHARS {
        std::borrow::Cow::Borrowed(event)
    } else {
        std::borrow::Cow::Owned(
            event.chars().take(MAX_LOG_EVENT_CHARS).collect())
    }
}

pub fn log_dir() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from)
        .unwrap_or_else(|_| std::env::var("HOME")
            .map(|h| PathBuf::from(h).join(".config"))
            .unwrap_or_else(|_| PathBuf::from(".")));
    base.join("VaalValue").join("logs")
}
pub fn log_path() -> PathBuf { log_dir().join("vaal-value.log") }

fn timestamp() -> String {
    // Seconds since epoch plus a UTC clock time, no chrono dependency.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    format!("{secs} {h:02}:{m:02}:{s:02}Z")
}

static HANDLE: Mutex<Option<(PathBuf, std::fs::File, u64)>> =
    Mutex::new(None);
pub fn log(event: &str) {
    // Cached append handle: every trade search logs several
    // lines, and reopening plus metadata plus create_dir_all
    // per line paid filesystem and antivirus cost inside
    // the search path on Windows.
    let mut slot = HANDLE.lock().unwrap_or_else(|e| e.into_inner());
    let stale = slot.as_ref().map(|(_, _, bytes)|
        *bytes > MAX_LOG_BYTES).unwrap_or(true);
    if stale {
        let path = log_path();
        *slot = None;
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        if std::fs::metadata(&path).map(|m| m.len() > MAX_LOG_BYTES)
            .unwrap_or(false) {
            if std::fs::rename(&path, path.with_extension("log.old")).is_err() {
                let _ = std::fs::File::create(&path);
            }
        }
        if let Ok(f) = std::fs::OpenOptions::new()
            .create(true).append(true).open(&path) {
            let bytes = f.metadata().map(|m| m.len()).unwrap_or(0);
            *slot = Some((path, f, bytes));
        }
    }
    if let Some((_, f, bytes)) = slot.as_mut() {
        let line = format!("[{}] {}\n", timestamp(), bounded_event(event));
        *bytes += line.len() as u64;
        let _ = f.write_all(line.as_bytes());
        let _ = f.flush();
    }
}

/// Panic hook: record the panic to the log file instead of dying
/// silently behind windows_subsystem = "windows" (no console).
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(&format!("PANIC: {info}"));
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn log_event_is_bounded() {
        assert_eq!(bounded_event(&"x".repeat(10_000)).len(), MAX_LOG_EVENT_CHARS);
        assert!(matches!(bounded_event("short"), std::borrow::Cow::Borrowed(_)));
    }
}
