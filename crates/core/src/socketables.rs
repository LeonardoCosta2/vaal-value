//! Socketable (rune / soul core / idol) identity: exact name from
//! the item text, its own official icon, and its own color.
//! Leonardo: the Betrayal of Aldur rune showed no image and no
//! rune color. A named socketable must never fall back to the
//! generic rune icon when its specific art exists.

use std::path::PathBuf;

/// Exact socketable name from a provenance line:
/// "Forged by the Betrayal of Aldur" -> "Betrayal of Aldur",
/// "Forged by Breath of Aldur" -> "Breath of Aldur".
/// Also accepts a bare "Socketed: X" shape. None otherwise.
/// Canonical name: strip provenance prefixes and trailing origin
/// tags. Log v0.1.20: name='Betrayal of Aldur (rune)' unresolved
/// because the tag stayed in the lookup key.
pub fn canonical_socketable_name(name: &str) -> String {
    let mut n = name.trim().trim_end_matches('.').trim();
    for prefix in ["Forged by the ", "Forged by ", "Socketed: ", "Socketed "] {
        if let Some(rest) = n.strip_prefix(prefix) { n = rest.trim(); break; }
    }
    loop {
        let lower = n.to_lowercase();
        let mut stripped = false;
        for tag in [" (rune)", " (added rune)", " (augment)", " (socketable)"] {
            if lower.ends_with(tag) { n = n[..n.len()-tag.len()].trim(); stripped = true; }
        }
        if !stripped { break; }
    }
    n.to_string()
}
pub fn socketable_name_from_line(line: &str) -> Option<String> {
    let line = line.trim().trim_end_matches('.');
    for prefix in ["Forged by the ", "Forged by ", "Socketed: ", "Socketed "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            let name = canonical_socketable_name(rest);
            if !name.is_empty() && name.chars().count() <= 60 {
                return Some(name);
            }
        }
    }
    // Bare tagged provenance: "Betrayal of Aldur (rune)".
    let name = canonical_socketable_name(line);
    if name != line && known_icon_url(&name).is_some() { return Some(name); }
    None
}

/// Rune identity from its effect line when the copy names no
/// rune: +1 spell skills in wand/staff is Hedgewitch Assandra's
/// Rune of Wisdom (screenshot 2026-12-24, second socket empty).
pub fn socketable_name_for_effect(line: &str) -> Option<&'static str> {
    let l = line.to_lowercase();
    if l.contains("to level of all spell skills") {
        Some("Hedgewitch Assandra's Rune of Wisdom")
    } else { None }
}

/// Rune identity AND count from a combined effect line: the game
/// copy merges identical runes into one line (Apocalypse Suit:
/// 2 sockets, one line "40% increased Armour, Evasion and Energy
/// Shield" = 2x Perfect Iron Rune at 20% each; the listing side
/// named both runes, ours showed none, Leonardo). Tier values
/// Lesser / plain / Greater / Perfect per family, count bounded
/// by the socket count, count closest to full sockets preferred.
/// Unknown effect: empty, caller falls back to the effect label,
/// never a blank rune row.
pub fn socketables_for_effect(line: &str, sockets: u32) -> Vec<String> {
    let l = line.to_lowercase();
    // (effect needle, family, [Lesser, plain, Greater, Perfect])
    const FAMILIES: &[(&str, &str, [f64; 4])] = &[
        ("increased armour, evasion and energy shield", "Iron Rune",
         [14.0, 16.0, 18.0, 20.0]),
        ("increased physical damage", "Iron Rune",
         [14.0, 16.0, 18.0, 20.0]),
    ];
    let value = line.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find(|t| !t.is_empty()).and_then(|t| t.parse::<f64>().ok());
    let Some(value) = value else { return Vec::new() };
    for (needle, family, tiers) in FAMILIES {
        if !l.contains(needle) { continue; }
        let max_count = sockets.max(1);
        // Prefer the count closest to full sockets that divides
        // the combined value into a real tier value.
        for count in (1..=max_count).rev() {
            let per = value / count as f64;
            if let Some(tier) = tiers.iter().position(|t| (*t - per).abs() < 0.01) {
                let name = match tier {
                    0 => format!("Lesser {family}"),
                    1 => family.to_string(),
                    2 => format!("Greater {family}"),
                    _ => format!("Perfect {family}"),
                };
                return vec![name; count as usize];
            }
        }
    }
    Vec::new()
}
pub fn normalize_socketable_name(name: &str) -> String {
    canonical_socketable_name(name).to_lowercase().chars()
        .filter(|c| c.is_ascii_alphanumeric()).collect()
}
/// Expedition Aldur runes embedded offline, verified WebP art.
/// No network on the price-check path for these four.
pub fn embedded_icon(name: &str) -> Option<&'static [u8]> {
    Some(match normalize_socketable_name(name).as_str() {
        "betrayalofaldur" => include_bytes!("../../../assets/socketable/aldur-chaos.webp").as_slice(),
        "breathofaldur" => include_bytes!("../../../assets/socketable/aldur-cold.webp").as_slice(),
        "passionofaldur" => include_bytes!("../../../assets/socketable/aldur-fire.webp").as_slice(),
        "ireofaldur" => include_bytes!("../../../assets/socketable/aldur-lightning.webp").as_slice(),
        _ => return None,
    })
}

/// Verified live 2026-12-24 (200 image/webp): the four Aldur
/// conversion runes, art path ElementalConversionRune<element>
/// from poe2db metadata, served by the metabot CDN.
const KNOWN_ICONS: &[(&str, &str)] = &[
    ("hedgewitchassandrasruneofwisdom",
     "https://metabot.gg/web/path-of-exile-2/2ditems/currency/runes/newrune1.webp"),
    ("betrayalofaldur",
     "https://metabot.gg/web/path-of-exile-2/2ditems/currency/expedition2/elementalconversionrunechaos.webp"),
    ("breathofaldur",
     "https://metabot.gg/web/path-of-exile-2/2ditems/currency/expedition2/elementalconversionrunecold.webp"),
    ("passionofaldur",
     "https://metabot.gg/web/path-of-exile-2/2ditems/currency/expedition2/elementalconversionrunefire.webp"),
    ("ireofaldur",
     "https://metabot.gg/web/path-of-exile-2/2ditems/currency/expedition2/elementalconversionrunelightning.webp"),
];

pub fn known_icon_url(name: &str) -> Option<&'static str> {
    let key = normalize_socketable_name(name);
    KNOWN_ICONS.iter().find(|(k, _)| *k == key).map(|(_, u)| *u)
}

/// The socketable's own color, by what it is: Betrayal converts to
/// chaos (purple), Breath to cold (blue), Passion to fire (orange),
/// Ire to lightning (yellow). Elemental rune families by name,
/// life red, mana blue, iron/stone gray. Default rune blue.
pub fn socketable_color(name: &str) -> (u8, u8, u8) {
    let n = name.to_lowercase();
    if n.contains("betrayal") || n.contains("chaos") || n.contains("toxic")
        || n.contains("amanamu") {
        (0xb4, 0x8a, 0xd9) // chaos purple
    } else if n.contains("breath") || n.contains("glacial") || n.contains("cold")
        || n.contains("frost") || n.contains("winter") {
        (0x7a, 0xb8, 0xd9) // cold blue
    } else if n.contains("passion") || n.contains("desert") || n.contains("fire")
        || n.contains("flame") || n.contains("ember") || n.contains("volcanic") {
        (0xe0, 0x8a, 0x4e) // fire orange
    } else if n.contains("ire of aldur") || n.contains("storm")
        || n.contains("lightning") || n.contains("thunder") {
        (0xd9, 0xc0, 0x5f) // lightning yellow
    } else if n.contains("body") || n.contains("life") || n.contains("blood") {
        (0xe0, 0x6a, 0x5e) // life red
    } else if n.contains("mind") || n.contains("mana") || n.contains("soul") {
        (0x6a, 0x9a, 0xd9) // mana blue
    } else if n.contains("iron") || n.contains("stone") || n.contains("earth") {
        (0xa8, 0xa2, 0x92) // iron gray
    } else {
        (0x7a, 0xb8, 0xd9) // rune blue
    }
}

const MAX_ICON_BYTES: usize = 512 * 1024;
const CACHE_LIMIT_BYTES: u64 = 5 * 1024 * 1024;

pub fn cache_dir() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from)
        .unwrap_or_else(|_| std::env::var("HOME")
            .map(|h| PathBuf::from(h).join(".config"))
            .unwrap_or_else(|_| PathBuf::from(".")));
    base.join("VaalValue").join("socketable-icons-v2")
}
fn cache_file(name: &str) -> PathBuf {
    cache_dir().join(format!("{}.webp", normalize_socketable_name(name)))
}

fn download_image(url: &str) -> Option<Vec<u8>> {
    let resp = crate::trade::http_client().get(url).send().ok()?;
    if !crate::trade::art_url_allowed(resp.url().as_str())
        || !resp.status().is_success() { return None; }
    let is_image = resp.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("image/png") || v.starts_with("image/webp"))
        .unwrap_or(false);
    if !is_image || !crate::trade::art_url_allowed(url) { return None; }
    let bytes = crate::trade::read_response_limited(
        resp, MAX_ICON_BYTES).ok()?;
    if bytes.len() > MAX_ICON_BYTES
        || !crate::trade::is_art_image_bytes(&bytes) { return None; }
    Some(bytes)
}

fn prune_cache() {
    let dir = cache_dir();
    let Ok(read) = std::fs::read_dir(&dir) else { return };
    let mut entries: Vec<(PathBuf, u64, i64)> = read.flatten().filter_map(|e| {
        let meta = e.metadata().ok()?;
        let modified = meta.modified().ok()?
            .duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
        Some((e.path(), meta.len(), modified))
    }).collect();
    let mut total: u64 = entries.iter().map(|e| e.1).sum();
    entries.sort_by_key(|e| e.2);
    for (path, size, _) in entries {
        if total <= CACHE_LIMIT_BYTES { break; }
        total = total.saturating_sub(size);
        let _ = std::fs::remove_file(path);
    }
}

/// Official icon bytes for one exact socketable name. Cache first,
/// then the verified map, then the poe2db page og:image (official
/// item art). None = unresolved: caller shows text only, never the
/// generic rune icon in place of a named socketable.
pub fn fetch_socketable_icon(name: &str) -> Option<Vec<u8>> {
    let canonical = canonical_socketable_name(name);
    let name = canonical.as_str();
    if normalize_socketable_name(name).is_empty() { return None; }
    if let Some(bytes) = embedded_icon(name) {
        crate::log::log(&format!("socketable icon embedded name={name} bytes={}", bytes.len()));
        return Some(bytes.to_vec());
    }
    let file = cache_file(name);
    if std::fs::metadata(&file).map(|m| m.len() <= MAX_ICON_BYTES as u64).unwrap_or(false) {
      if let Ok(bytes) = std::fs::read(&file) {
        if bytes.len() <= MAX_ICON_BYTES
            && crate::trade::is_art_image_bytes(&bytes) {
            crate::log::log(&format!("socketable icon cache hit name={name} bytes={}", bytes.len()));
            return Some(bytes);
        }
    }
    }
    let mut found = known_icon_url(name).and_then(|url| {
        let bytes = download_image(url);
        crate::log::log(&format!("socketable icon known name={name} url={url} ok={}", bytes.is_some()));
        bytes
    });
    if found.is_none() {
        // poe2db page for the exact name carries the official art
        // as og:image, same fallback as item icons.
        let slug = name.trim().replace(' ', "_").replace('\'', "");
        let page = format!("https://poe2db.tw/{slug}");
        if let Ok(resp) = crate::trade::http_client().get(&page).send() {
            if resp.status().is_success() {
                if let Ok(html) = crate::trade::read_response_text_limited(
                    resp, crate::trade::MAX_HTML_RESPONSE_BYTES) {
                    if let Some(url) = crate::trade::parse_og_images(&html)
                        .into_iter()
                        .find(|url| crate::trade::icon_url_matches_name(url, name)) {
                        found = download_image(&url);
                        crate::log::log(&format!(
                            "socketable icon poe2db name={name} page={page} url={url} ok={}",
                            found.is_some()));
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
            crate::log::log(&format!("socketable icon UNRESOLVED name={name}, text only"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn forged_by_line_gives_exact_rune_name() {
        assert_eq!(socketable_name_from_line("Forged by the Betrayal of Aldur").as_deref(),
                   Some("Betrayal of Aldur"));
        assert_eq!(socketable_name_from_line("Forged by Breath of Aldur").as_deref(),
                   Some("Breath of Aldur"));
        assert_eq!(socketable_name_from_line("+40% to Fire Resistance"), None);
        assert_eq!(socketable_name_from_line("Fractured Item"), None);
        assert_eq!(socketable_name_from_line("Forged by the Betrayal of Aldur (rune)").as_deref(),
                   Some("Betrayal of Aldur"));
        assert_eq!(socketable_name_from_line("Betrayal of Aldur (rune)").as_deref(),
                   Some("Betrayal of Aldur"));
        assert_eq!(canonical_socketable_name("Ire of Aldur (added rune)"), "Ire of Aldur");
    }
    #[test] fn combined_iron_rune_effect_names_both_runes() {
        // Apocalypse Suit: 2 sockets, combined 40% line.
        assert_eq!(socketables_for_effect(
            "40% increased Armour, Evasion and Energy Shield", 2),
            vec!["Perfect Iron Rune", "Perfect Iron Rune"]);
        assert_eq!(socketables_for_effect(
            "36% increased Armour, Evasion and Energy Shield", 2),
            vec!["Greater Iron Rune", "Greater Iron Rune"]);
        assert_eq!(socketables_for_effect(
            "18% increased Armour, Evasion and Energy Shield", 1),
            vec!["Greater Iron Rune"]);
        assert!(socketables_for_effect("+27% to Fire Resistance", 2).is_empty());
    }
    #[test] fn aldur_runes_have_verified_icons_and_own_colors() {
        for name in ["Betrayal of Aldur", "Breath of Aldur",
                     "Passion of Aldur", "Ire of Aldur"] {
            assert!(known_icon_url(name).is_some(), "{name}");
        }
        assert!(known_icon_url("Betrayal of Aldur").unwrap().contains("runechaos"));
        // Each Aldur rune its own color, chaos purple for Betrayal.
        assert_eq!(socketable_color("Betrayal of Aldur"), (0xb4, 0x8a, 0xd9));
        assert_ne!(socketable_color("Betrayal of Aldur"),
                   socketable_color("Breath of Aldur"));
        assert_ne!(socketable_color("Passion of Aldur"),
                   socketable_color("Ire of Aldur"));
        assert_eq!(socketable_color("Greater Desert Rune"), (0xe0, 0x8a, 0x4e));
        assert_eq!(socketable_color("Greater Glacial Rune"), (0x7a, 0xb8, 0xd9));
        assert_eq!(socketable_color("Perfect Iron Rune"), (0xa8, 0xa2, 0x92));
        for name in ["Betrayal of Aldur (rune)", "Breath of Aldur",
                     "Passion of Aldur", "Ire of Aldur"] {
            let b = embedded_icon(name).expect(name);
            assert_eq!(&b[0..4], b"RIFF", "{name}");
            assert_eq!(&b[8..12], b"WEBP", "{name}");
            assert!(b.len() > 1000, "{name} bytes={}", b.len());
        }
    }
}
