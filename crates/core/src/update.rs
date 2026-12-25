//! Self-update from GitHub Releases (Leonardo): the app checks the
//! latest release, and one "Update now" click downloads the Inno
//! Setup installer asset, verifies it, installs silently in place
//! and restarts. Settings live in AppData, outside the install
//! folder, so league, hotkeys and login survive every update.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
pub fn parse_version(s: &str) -> Option<Version> {
    let s = s.trim().trim_start_matches('v');
    let mut it = s.split('.').map(|p| p.parse::<u32>().ok());
    Some(Version(it.next()??, it.next().unwrap_or(Some(0))?, it.next().unwrap_or(Some(0))?))
}
pub fn is_newer(remote: &str, current: &str) -> bool {
    match (parse_version(remote), parse_version(current)) {
        (Some(r), Some(c)) => r > c, _ => false,
    }
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub changelog: String,
    pub url: String,
    /// Installer asset (VaalValue-Setup-<version>.exe). Empty when
    /// the release carries no installer: then only the release page
    /// can be opened, never a guessed download.
    pub installer_name: String,
    pub installer_url: String,
    pub installer_size: u64,
    /// "sha256:<hex>" from the GitHub API when present.
    pub installer_digest: String,
}
impl Release {
    pub fn can_auto_update(&self) -> bool {
        is_installer_asset(&self.installer_name) && is_github_download_url(&self.installer_url)
    }
}

pub fn is_installer_asset(name: &str) -> bool {
    name.starts_with("VaalValue-Setup-") && name.ends_with(".exe")
        && !name.contains('/') && !name.contains('\\')
}
/// Only ever download an installer from a GitHub release download
/// URL, never an arbitrary URL a payload might smuggle in.
pub fn is_github_download_url(url: &str) -> bool {
    url.starts_with("https://github.com/")
        && url.contains("/releases/download/")
        && url.ends_with(".exe")
}

/// Parse one GitHub "latest release" payload. None when the tag is
/// not newer than the running version.
pub fn parse_release(v: &Value, current: &str) -> Option<Release> {
    let tag = v["tag_name"].as_str()?.to_string();
    if !is_newer(&tag, current) { return None; }
    let mut release = Release {
        version: tag.chars().take(64).collect(),
        changelog: v["body"].as_str().unwrap_or("")
            .chars().take(16_384).collect(),
        url: v["html_url"].as_str().unwrap_or("")
            .chars().take(2048).collect(),
        installer_name: String::new(), installer_url: String::new(),
        installer_size: 0, installer_digest: String::new(),
    };
    if let Some(assets) = v["assets"].as_array() {
        for asset in assets.iter().take(64) {
            let name = asset["name"].as_str().unwrap_or("");
            let url = asset["browser_download_url"].as_str().unwrap_or("");
            if is_installer_asset(name) && is_github_download_url(url) {
                release.installer_name = name.chars().take(256).collect();
                release.installer_url = url.chars().take(2048).collect();
                release.installer_size = asset["size"].as_u64().unwrap_or(0);
                release.installer_digest = asset["digest"].as_str()
                    .unwrap_or("").chars().take(256).collect();
                break;
            }
        }
    }
    Some(release)
}

/// Outcome of one GitHub update check. A failed check is never
/// silently "latest version" (Leonardo v0.1.92: Check now did
/// nothing visible because the private repo answers 404 without
/// a token and the old code swallowed it as no update).
#[derive(Debug, Clone)]
pub enum UpdateCheck {
    Release(Release),
    UpToDate,
    Failed(String),
}
pub fn update_check_error(status: u16, repo: &str) -> String {
    if status == 404 {
        format!("Could not check GitHub (404): repository {repo} is private or has no release visible without a token, so new versions cannot be seen. Make the repository public to enable Update now.")
    } else if status == 403 || status == 429 {
        format!("Could not check GitHub ({status}): GitHub rate limited the update check. Try Check now again later.")
    } else {
        format!("Could not check GitHub ({status}). Try Check now again later.")
    }
}

/// Check GitHub releases for the configured repo ("owner/repo").
pub fn check_github(repo: &str, current: &str) -> UpdateCheck {
    let repo = repo.trim();
    if repo.is_empty() {
        return UpdateCheck::Failed(
            "Could not check GitHub: no repository is configured.".into());
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let client = match reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8)).build() {
        Ok(c) => c,
        Err(e) => return UpdateCheck::Failed(format!("Could not check GitHub: {e}")),
    };
    let resp = match client.get(&url).header("User-Agent", "VaalValue").send() {
        Ok(r) => r,
        Err(e) => return UpdateCheck::Failed(
            format!("Could not check GitHub: {e}. Check the connection and try Check now again.")),
    };
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return UpdateCheck::Failed(update_check_error(status, repo));
    }
    let v: Value = match crate::trade::read_response_json_limited(
        resp, 2 * 1024 * 1024) {
        Some(v) => v,
        None => return UpdateCheck::Failed(
            "Could not read the GitHub release answer.".into()),
    };
    match parse_release(&v, current) {
        Some(release) => UpdateCheck::Release(release),
        None => UpdateCheck::UpToDate,
    }
}

/// Where the downloaded installer lands: temp, never the install
/// folder (the running exe must stay untouched until the helper
/// runs the installer after this process exits).
pub fn download_dir() -> PathBuf {
    std::env::temp_dir().join("VaalValue-update")
}

/// Download the installer asset, streaming progress as
/// (downloaded, total). Verifies the exact byte size and the
/// SHA-256 digest when GitHub published one. A partial or corrupt
/// file is deleted, never handed to the installer.
pub fn download_installer(
    release: &Release,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    if !release.can_auto_update() {
        return Err("This release has no installer to download.".into());
    }
    if release.installer_size > 512 * 1024 * 1024 {
        return Err("Installer is larger than the safety limit.".into());
    }
    let dir = download_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create update folder: {e}"))?;
    // A tray app must not accumulate old installers/partials in
    // temp across versions. Only our own known file shapes go.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten().take(128) {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("VaalValue-Setup-")
                && (name.ends_with(".exe") || name.ends_with(".exe.part")) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let dest = dir.join(&release.installer_name);
    let part = dir.join(format!("{}.part", release.installer_name));
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(300)).build()
        .map_err(|e| format!("Download failed: {e}"))?;
    let mut resp = client.get(&release.installer_url)
        .header("User-Agent", "VaalValue").send()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: GitHub answered {}.", resp.status().as_u16()));
    }
    let total = if release.installer_size > 0 { release.installer_size }
        else { resp.content_length().unwrap_or(0) };
    let result = (|| -> Result<(), String> {
        let mut file = std::fs::File::create(&part)
            .map_err(|e| format!("Could not write update file: {e}"))?;
        let mut hasher = Sha256::new();
        let mut done: u64 = 0;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = resp.read(&mut buf)
                .map_err(|e| format!("Download interrupted: {e}"))?;
            if n == 0 { break; }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Could not write update file: {e}"))?;
            hasher.update(&buf[..n]);
            done += n as u64;
            if done > 512 * 1024 * 1024
                || (release.installer_size > 0 && done > release.installer_size) {
                return Err("Download exceeded the expected installer size.".into());
            }
            progress(done, total);
        }
        file.flush().map_err(|e| format!("Could not write update file: {e}"))?;
        drop(file);
        if release.installer_size > 0 && done != release.installer_size {
            return Err(format!(
                "Download incomplete: {done} of {} bytes. Try again.", release.installer_size));
        }
        if let Some(expected) = release.installer_digest.strip_prefix("sha256:") {
            let got = format!("{:x}", hasher.finalize());
            if !got.eq_ignore_ascii_case(expected.trim()) {
                return Err("Downloaded installer failed its checksum. Try again.".into());
            }
        }
        std::fs::rename(&part, &dest)
            .map_err(|e| format!("Could not finish update file: {e}"))?;
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(&part); }
    result.map(|_| dest)
}

/// Inno Setup silent install in place: no wizard, no message
/// boxes, no restart of Windows, same folder the app already
/// lives in. The installer's postinstall launch is skipifsilent,
/// so the helper restarts the app itself afterwards.
pub fn installer_args(install_dir: &Path) -> Vec<String> {
    vec![
        "/VERYSILENT".into(),
        "/SUPPRESSMSGBOXES".into(),
        "/NORESTART".into(),
        "/SP-".into(),
        format!("/DIR={}", install_dir.display()),
    ]
}

/// Helper-process contract: a copy of this exe in temp runs as
/// `--apply-update <installer> <parent-pid> <exe-to-relaunch>`.
/// Running from temp is what lets the installer overwrite the
/// installed exe once the parent has exited.
pub const APPLY_UPDATE_ARG: &str = "--apply-update";
pub fn apply_update_args(installer: &Path, parent_pid: u32, exe: &Path) -> Vec<String> {
    vec![APPLY_UPDATE_ARG.into(), installer.display().to_string(),
         parent_pid.to_string(), exe.display().to_string()]
}
pub fn parse_apply_update(args: &[String]) -> Option<(PathBuf, u32, PathBuf)> {
    let i = args.iter().position(|a| a == APPLY_UPDATE_ARG)?;
    let installer = PathBuf::from(args.get(i + 1)?);
    let pid: u32 = args.get(i + 2)?.parse().ok()?;
    let exe = PathBuf::from(args.get(i + 3)?);
    if installer.as_os_str().is_empty() || exe.as_os_str().is_empty() { return None; }
    Some((installer, pid, exe))
}

pub fn report_bug_url(repo: &str) -> String {
    if repo.trim().is_empty() { return String::new(); }
    format!("https://github.com/{}/issues/new?title=%5BBug%5D%20&body=Version%3A%20{}%0AWhat%20happened%3A%0AItem%20text%20(Ctrl%2BC)%3A",
        repo.trim(), env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn version_compare() {
        assert!(is_newer("v1.1.0", "1.0.9"));
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("bad", "0.1.0"));
    }
    #[test] fn empty_repo_no_update() {
        assert!(matches!(check_github("", "0.1.0"), UpdateCheck::Failed(_)));
    }
    #[test] fn private_repo_404_is_visible_never_latest() {
        let msg = update_check_error(404, "LeonardoCosta2/vaal-value");
        assert!(msg.contains("404") && msg.contains("private"), "{msg}");
        assert!(msg.contains("public"), "{msg}");
        assert!(update_check_error(429, "a/b").contains("rate limited"));
    }
    fn payload(tag: &str) -> Value {
        serde_json::json!({
            "tag_name": tag, "body": "What changed", 
            "html_url": "https://github.com/LeonardoCosta2/vaal-value/releases/tag/v0.1.90",
            "assets": [
                {"name": "notes.txt", "size": 3,
                 "browser_download_url": "https://github.com/LeonardoCosta2/vaal-value/releases/download/v0.1.90/notes.txt"},
                {"name": "VaalValue-Setup-0.1.90.exe", "size": 12345,
                 "digest": "sha256:abc123",
                 "browser_download_url": "https://github.com/LeonardoCosta2/vaal-value/releases/download/v0.1.90/VaalValue-Setup-0.1.90.exe"}
            ]
        })
    }
    #[test] fn parse_release_picks_installer_asset() {
        let r = parse_release(&payload("v0.1.90"), "0.1.89").unwrap();
        assert_eq!(r.version, "v0.1.90");
        assert_eq!(r.installer_name, "VaalValue-Setup-0.1.90.exe");
        assert_eq!(r.installer_size, 12345);
        assert_eq!(r.installer_digest, "sha256:abc123");
        assert!(r.can_auto_update());
        // Same or older tag: no update offered.
        assert!(parse_release(&payload("v0.1.89"), "0.1.89").is_none());
        assert!(parse_release(&payload("v0.1.88"), "0.1.89").is_none());
    }
    #[test] fn foreign_or_missing_asset_never_auto_updates() {
        let mut v = payload("v0.1.90");
        v["assets"][1]["browser_download_url"] =
            serde_json::json!("https://evil.example/VaalValue-Setup-0.1.90.exe");
        let r = parse_release(&v, "0.1.89").unwrap();
        assert!(!r.can_auto_update());
        assert!(download_installer(&r, |_, _| {}).is_err());
        let mut v = payload("v0.1.90");
        v["assets"] = serde_json::json!([]);
        assert!(!parse_release(&v, "0.1.89").unwrap().can_auto_update());
        assert!(!is_installer_asset("../VaalValue-Setup-0.1.90.exe"));
        assert!(!is_github_download_url(
            "http://github.com/a/b/releases/download/v1/VaalValue-Setup-1.exe"));
    }
    #[test] fn installer_args_silent_in_place() {
        let args = installer_args(Path::new(r"C:\Program Files\Vaal Value"));
        assert!(args.contains(&"/VERYSILENT".to_string()));
        assert!(args.contains(&"/SUPPRESSMSGBOXES".to_string()));
        assert!(args.contains(&"/NORESTART".to_string()));
        assert!(args.iter().any(|a| a == r"/DIR=C:\Program Files\Vaal Value"));
    }
    #[test] fn apply_update_args_round_trip() {
        let args = apply_update_args(
            Path::new(r"C:\Temp\VaalValue-Setup-0.1.90.exe"), 4242,
            Path::new(r"C:\Program Files\Vaal Value\vaal-value.exe"));
        let (installer, pid, exe) = parse_apply_update(&args).unwrap();
        assert_eq!(installer, PathBuf::from(r"C:\Temp\VaalValue-Setup-0.1.90.exe"));
        assert_eq!(pid, 4242);
        assert_eq!(exe, PathBuf::from(r"C:\Program Files\Vaal Value\vaal-value.exe"));
        assert!(parse_apply_update(&["--tray".into()]).is_none());
        assert!(parse_apply_update(&[APPLY_UPDATE_ARG.into(), "x".into()]).is_none());
    }
}
