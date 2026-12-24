//! Tiny append-only diagnostic log so a Windows failure is diagnosable
//! after the fact. Location: %APPDATA%\VaalValue\logs\vaal-value.log
//! (same base as settings). Never logs item text or clipboard content,
//! only event names, sizes and error strings. Rotates at ~1 MB.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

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

pub fn log(event: &str) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = log_path();
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 1_000_000 {
            let _ = std::fs::rename(&path, path.with_extension("log.old"));
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{}] {}", timestamp(), event);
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
