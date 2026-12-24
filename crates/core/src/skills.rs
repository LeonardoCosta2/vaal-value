//! Granted skill icons, resolved by skill name for ANY granted skill.
//!
//! Many items grant different skills (unique items, bases), so embedding
//! one icon is not enough. Resolution order:
//! 1. Disk cache (downloaded once, size limited, oldest pruned).
//! 2. Curated map of verified official skill icon URLs (checked live
//!    2026-12-24, each returned 200 image/webp).
//! 3. Candidate skillicons URLs derived from the name, accepted only
//!    when the server really returns an image (never a guessed 404).
//! 4. The skill page on metabot.gg: its og:image is the skill icon for
//!    granted skills. Accepted only under /2dart/ (skill/buff icon),
//!    never a gem image under /2ditems/, per Leonardo's rule that the
//!    Grants Skill line shows the skill icon, not the gem.
//! Unresolved skills show text only, no wrong icon, and are logged.

use std::path::PathBuf;

const ICON_BASE: &str = "https://metabot.gg/web/path-of-exile-2/2dart";
pub const CACHE_LIMIT_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ICON_BYTES: usize = 512 * 1024;

/// Verified live 2026-12-24 (200 image/webp). Key: normalized skill name.
const KNOWN_ICONS: &[(&str, &str)] = &[
    ("castoncritical", "skillicons/castoncritskill.webp"),
    ("werewolfpack", "skillicons/alphashowlskill.webp"),
    ("guillotine", "skillicons/guillotinedrop.webp"),
    ("oakswornflame", "skillicons/flameoakswornskill.webp"),
    ("beetleswarm", "bufficons/beetlebite.webp"),
    ("flamewalker", "skillicons/birthoffury.webp"),
    ("selfsacrifice", "skillicons/liguriumtalisman.webp"),
    ("powerleylines", "skillicons/expeditionleylines.webp"),
];

/// "Level 18 Cast on Critical" / "Cast on Critical!" -> "castoncritical".
/// Strips a leading level, punctuation and spaces, lowercases.
pub fn normalize_skill_name(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    if let Some(rest) = s.strip_prefix("level ") {
        let rest = rest.trim_start();
        let digits: usize = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 { s = rest[digits..].trim_start().to_string(); }
    }
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// "Cast on Critical" -> "cast-on-critical" (metabot skill page slug).
pub fn skill_slug(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    if let Some(rest) = s.clone().strip_prefix("level ") {
        let rest = rest.trim_start().to_string();
        let digits: usize = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 { s = rest[digits..].trim_start().to_string(); }
    }
    let mut out = String::new();
    let mut last_dash = true;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() { out.push(c); last_dash = false; }
        else if !last_dash { out.push('-'); last_dash = true; }
    }
    out.trim_end_matches('-').to_string()
}

pub fn known_icon_url(name: &str) -> Option<String> {
    let key = normalize_skill_name(name);
    KNOWN_ICONS.iter().find(|(k, _)| *k == key)
        .map(|(_, path)| format!("{ICON_BASE}/{path}"))
}

/// URLs to try in order. Candidates past the curated map are only
/// accepted when the download really returns image bytes.
pub fn candidate_icon_urls(name: &str) -> Vec<String> {
    let key = normalize_skill_name(name);
    let mut urls = Vec::new();
    if let Some(u) = known_icon_url(name) { urls.push(u); }
    for cand in [format!("{ICON_BASE}/skillicons/{key}skill.webp"),
                 format!("{ICON_BASE}/skillicons/{key}.webp")] {
        if !urls.contains(&cand) { urls.push(cand); }
    }
    urls
}

pub fn skill_page_url(name: &str) -> String {
    format!("https://metabot.gg/en/path-of-exile-2/skill-gems/{}", skill_slug(name))
}

/// First og:image of a skill page, accepted only when it is a skill or
/// buff icon under /2dart/. Gem images under /2ditems/ are rejected so
/// the Grants Skill line never shows a gem instead of the skill.
pub fn og_skill_icon_url(html: &str) -> Option<String> {
    let marker = "property=\"og:image\" content=\"";
    let mut rest = html;
    while let Some(i) = rest.find(marker) {
        let after = &rest[i + marker.len()..];
        let end = after.find('"')?;
        let url = &after[..end];
        if url.contains("/2dart/skillicons/") || url.contains("/2dart/bufficons/") {
            return Some(url.to_string());
        }
        rest = &after[end..];
    }
    None
}

pub fn cache_dir() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from)
        .unwrap_or_else(|_| std::env::var("HOME")
            .map(|h| PathBuf::from(h).join(".config"))
            .unwrap_or_else(|_| PathBuf::from(".")));
    base.join("VaalValue").join("skill-icons")
}

fn cache_file(name: &str) -> PathBuf {
    cache_dir().join(format!("{}.webp", normalize_skill_name(name)))
}

/// Which cached files to delete so the total fits the limit, oldest
/// first. Entries: (path, size_bytes, modified_unix).
pub fn prune_selection(mut entries: Vec<(PathBuf, u64, i64)>, limit: u64) -> Vec<PathBuf> {
    let mut total: u64 = entries.iter().map(|e| e.1).sum();
    entries.sort_by_key(|e| e.2);
    let mut out = Vec::new();
    for (path, size, _) in entries {
        if total <= limit { break; }
        total = total.saturating_sub(size);
        out.push(path);
    }
    out
}

fn prune_cache() {
    let dir = cache_dir();
    let Ok(read) = std::fs::read_dir(&dir) else { return };
    let entries: Vec<(PathBuf, u64, i64)> = read.flatten().filter_map(|e| {
        let meta = e.metadata().ok()?;
        let modified = meta.modified().ok()?
            .duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
        Some((e.path(), meta.len(), modified))
    }).collect();
    for path in prune_selection(entries, CACHE_LIMIT_BYTES) {
        let _ = std::fs::remove_file(path);
    }
}

fn download_image(url: &str) -> Option<Vec<u8>> {
    let resp = crate::trade::http_client().get(url).send().ok()?;
    if !resp.status().is_success() { return None; }
    let is_image = resp.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("image/")).unwrap_or(false);
    if !is_image { return None; }
    let bytes = resp.bytes().ok()?;
    if bytes.is_empty() || bytes.len() > MAX_ICON_BYTES { return None; }
    Some(bytes.to_vec())
}

/// Official icon bytes for any granted skill, by name. Cache first,
/// then verified/candidate URLs, then the skill page og:image.
/// None means unmapped: caller shows text only, never a wrong icon.
pub fn fetch_skill_icon(name: &str) -> Option<Vec<u8>> {
    if normalize_skill_name(name).is_empty() { return None; }
    let file = cache_file(name);
    if let Ok(bytes) = std::fs::read(&file) {
        if !bytes.is_empty() && bytes.len() <= MAX_ICON_BYTES { return Some(bytes); }
    }
    let mut found = None;
    for url in candidate_icon_urls(name) {
        if let Some(bytes) = download_image(&url) { found = Some(bytes); break; }
    }
    if found.is_none() {
        if let Ok(resp) = crate::trade::http_client().get(skill_page_url(name)).send() {
            if resp.status().is_success() {
                if let Ok(html) = resp.text() {
                    if let Some(url) = og_skill_icon_url(&html) {
                        found = download_image(&url);
                    }
                }
            }
        }
    }
    match found {
        Some(bytes) => {
            if let Some(dir) = file.parent() { let _ = std::fs::create_dir_all(dir); }
            let _ = std::fs::write(&file, &bytes);
            prune_cache();
            Some(bytes)
        }
        None => {
            eprintln!("vaal-value: no skill icon resolved for granted skill '{name}'");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn normalization_strips_level_punctuation_spaces() {
        assert_eq!(normalize_skill_name("Cast on Critical"), "castoncritical");
        assert_eq!(normalize_skill_name("Level 18 Cast on Critical"), "castoncritical");
        assert_eq!(normalize_skill_name("  Werewolf Pack! "), "werewolfpack");
        assert_eq!(normalize_skill_name("Alpha's Howl"), "alphashowl");
        assert_eq!(normalize_skill_name(""), "");
        assert_eq!(skill_slug("Level 18 Cast on Critical"), "cast-on-critical");
        assert_eq!(skill_slug("Werewolf Pack"), "werewolf-pack");
        assert_eq!(skill_slug("Self Sacrifice"), "self-sacrifice");
    }

    #[test] fn verified_granted_skills_map_to_official_icons() {
        // Each URL returned 200 image/webp live on 2026-12-24.
        let cases = [
            ("Cast on Critical", "skillicons/castoncritskill.webp"),
            ("Werewolf Pack", "skillicons/alphashowlskill.webp"),
            ("Guillotine", "skillicons/guillotinedrop.webp"),
            ("Oaksworn Flame", "skillicons/flameoakswornskill.webp"),
            ("Beetle Swarm", "bufficons/beetlebite.webp"),
            ("Flamewalker", "skillicons/birthoffury.webp"),
            ("Self Sacrifice", "skillicons/liguriumtalisman.webp"),
            ("Power Leylines", "skillicons/expeditionleylines.webp"),
        ];
        for (name, path) in cases {
            assert_eq!(known_icon_url(name).as_deref(),
                Some(format!("{ICON_BASE}/{path}").as_str()), "{name}");
            assert_eq!(candidate_icon_urls(name)[0],
                format!("{ICON_BASE}/{path}"), "{name} first candidate");
        }
        // Level prefix resolves the same.
        assert_eq!(known_icon_url("Level 18 Cast on Critical"),
                   known_icon_url("Cast on Critical"));
        // Unknown skill: no curated URL, candidates still derived.
        assert!(known_icon_url("Warmth").is_none());
        assert!(candidate_icon_urls("Warmth")[0]
            .ends_with("skillicons/warmthskill.webp"));
        assert_eq!(skill_page_url("Warmth"),
            "https://metabot.gg/en/path-of-exile-2/skill-gems/warmth");
    }

    #[test] fn og_image_accepts_skill_icon_rejects_gem() {
        let skill = r#"<meta property="og:image" content="https://metabot.gg/web/path-of-exile-2/2dart/skillicons/alphashowlskill.webp"/>"#;
        assert_eq!(og_skill_icon_url(skill).as_deref(),
            Some("https://metabot.gg/web/path-of-exile-2/2dart/skillicons/alphashowlskill.webp"));
        let buff = r#"<meta property="og:image" content="https://metabot.gg/web/path-of-exile-2/2dart/bufficons/beetlebite.webp"/>"#;
        assert!(og_skill_icon_url(buff).is_some());
        // Gem image must never stand in for the skill icon.
        let gem = r#"<meta property="og:image" content="https://metabot.gg/web/path-of-exile-2/2ditems/gems/new/castoncritmetaskillgem.webp"/>"#;
        assert!(og_skill_icon_url(gem).is_none());
        assert!(og_skill_icon_url("<html></html>").is_none());
    }

    #[test] fn cache_prune_oldest_first_within_limit() {
        let entries = vec![
            (PathBuf::from("new.webp"), 40, 300),
            (PathBuf::from("old.webp"), 40, 100),
            (PathBuf::from("mid.webp"), 40, 200),
        ];
        assert_eq!(prune_selection(entries.clone(), 120), Vec::<PathBuf>::new());
        assert_eq!(prune_selection(entries.clone(), 80),
            vec![PathBuf::from("old.webp")]);
        assert_eq!(prune_selection(entries, 0).len(), 3);
        assert!(cache_file("Cast on Critical").ends_with("castoncritical.webp"));
    }
}
