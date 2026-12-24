use serde_json::Value;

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
pub struct Release { pub version: String, pub changelog: String, pub url: String }

/// Check GitHub releases for the configured repo ("owner/repo").
/// Empty repo (before Leonardo creates it) returns None, app works normally.
pub fn check_github(repo: &str, current: &str) -> Option<Release> {
    if repo.trim().is_empty() { return None; }
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo.trim());
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8)).build().ok()?;
    let v: Value = client.get(&url)
        .header("User-Agent", "VaalValue").send().ok()?.json().ok()?;
    let tag = v["tag_name"].as_str()?.to_string();
    if !is_newer(&tag, current) { return None; }
    Some(Release { version: tag,
        changelog: v["body"].as_str().unwrap_or("").into(),
        url: v["html_url"].as_str().unwrap_or("").into() })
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
    #[test] fn empty_repo_no_update() { assert!(check_github("", "0.1.0").is_none()); }
}
