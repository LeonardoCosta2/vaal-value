use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin { Implicit, Prefix, Suffix, Fractured, Desecrated, Essence, Crafted, Corrupted, Enchant, Rune, GrantsSkill, Unknown }
impl Origin {
    pub fn label(&self) -> &'static str {
        match self { Origin::Implicit=>"Implicit", Origin::Prefix=>"Prefix", Origin::Suffix=>"Suffix",
            Origin::Fractured=>"Fractured", Origin::Desecrated=>"Desecrated", Origin::Essence=>"Essence",
            Origin::Crafted=>"Crafted", Origin::Corrupted=>"Corrupted", Origin::Enchant=>"Enchant",
            Origin::Rune=>"Rune", Origin::GrantsSkill=>"Grants Skill", Origin::Unknown=>"New" }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Modifier {
    pub raw: String,
    pub value: Option<f64>,
    pub name: String,
    pub origin: Origin,
    pub tier: Option<u8>,
    pub enabled: bool,
    /// Search bounds wired into the trade query. Min defaults to the roll,
    /// Max empty means no limit. Disabled means excluded from the search.
    #[serde(default)] pub min: Option<f64>,
    #[serde(default)] pub max: Option<f64>,
    /// Affix name from the advanced description, e.g. Aggressor's.
    #[serde(default)] pub affix: Option<String>,
    /// Roll range from the advanced description, e.g. (33-38).
    #[serde(default)] pub range: Option<(f64, f64)>,
    /// Exact socketable name when the line names one, e.g.
    /// "Forged by the Betrayal of Aldur" -> "Betrayal of Aldur".
    /// Drives its own official icon and color, never generic rune.
    #[serde(default)] pub socketable: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Property { pub name: String, pub value: f64, pub augmented: bool }
impl Property {
    /// Value at 20% quality, the way Exiled Exchange 2 shows defences.
    pub fn at_quality_20(&self) -> f64 { (self.value * 1.2).floor() }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub base: String,
    #[serde(default)] pub item_class: String,
    /// Single header line on a Unique = unidentified: that line is the
    /// base type (Artillery Bow), there is no unique name yet. Search
    /// must use type + rarity unique, never name=base (HTTP 400
    /// Unknown item name, Leonardo v0.1.10).
    #[serde(default)] pub unidentified: bool,
    pub rarity: String,
    pub item_level: Option<u32>,
    pub quality: Option<u32>,
    pub quality_kind: Option<String>,
    pub sockets: u32,
    pub corrupted: bool,
    pub twice_corrupted: bool,
    /// "Fractured Item" state line. It is not a modifier and does
    /// not exist as a search row (Leonardo): recorded as a chip,
    /// never a New modifier row.
    #[serde(default)] pub fractured_item: bool,
    pub grants_skill: Option<String>,
    pub grants_skill_level: Option<u32>,
    #[serde(default)] pub waystone_tier: Option<u32>,
    pub modifiers: Vec<Modifier>,
    #[serde(default)] pub properties: Vec<Property>,
    pub raw_text: String,
}
impl Item {
    /// Exact elemental resistance by type, never only the total.
    pub fn resistance(&self, kind: &str) -> f64 {
        let needle = format!("{} Resistance", kind);
        self.modifiers.iter().filter(|m| m.name.contains(&needle))
            .filter_map(|m| m.value).sum()
    }
    pub fn resistances(&self) -> [(&'static str, f64); 4] {
        [("Fire", self.resistance("Fire")), ("Cold", self.resistance("Cold")),
         ("Lightning", self.resistance("Lightning")), ("Chaos", self.resistance("Chaos"))]
    }
}

fn first_number(s: &str) -> Option<f64> {
    let mut cur = String::new(); let mut seen = false;
    for c in s.chars() {
        if c.is_ascii_digit() || (c == '.' && seen) || (c == '-' && cur.is_empty()) {
            if c.is_ascii_digit() { seen = true; } cur.push(c);
        } else if seen { break; } else { cur.clear(); }
    }
    if seen { cur.parse().ok() } else { None }
}

fn origin_of(line: &str) -> Origin {
    let l = line.to_lowercase();
    if l.contains("(fractured)") { Origin::Fractured }
    else if l.contains("(desecrated)") { Origin::Desecrated }
    else if l.contains("(essence)") { Origin::Essence }
    else if l.contains("(crafted)") { Origin::Crafted }
    else if l.contains("(corrupted)") { Origin::Corrupted }
    else if l.contains("(enchant)") { Origin::Enchant }
    else if l.contains("(rune)") || l.contains("(added rune)") { Origin::Rune }
    else if l.contains("(implicit)") { Origin::Implicit }
    else if l.contains("(prefix)") { Origin::Prefix }
    else if l.contains("(suffix)") { Origin::Suffix }
    else { Origin::Unknown }
}

const KNOWN: &[&str] = &["Resistance","Cast Speed","Spell Damage","Chaos Damage","Mana","Energy Shield",
    "Intelligence","Strength","Dexterity","Life","Spirit","Critical","Movement Speed","Armour","Evasion",
    "Level of all","Freeze Buildup","Arcane Surge","Rarity","Attack Speed","Damage","Regeneration","Accuracy"];

/// Item properties/defences shown as chips, never as suffix modifiers.
const PROPERTIES: &[&str] = &["Armour", "Evasion Rating", "Energy Shield", "Ward", "Block",
    "Physical Damage", "Elemental Damage", "Chaos Damage", "Fire Damage", "Cold Damage",
    "Lightning Damage", "Critical Hit Chance", "Attacks per Second", "Spirit"];

struct BraceHeader { origin: Origin, affix: Option<String>, tier: Option<u8> }

/// Advanced description header line, e.g.
/// { Prefix Modifier "Aggressor's" (Tier: 2) — Life, Armour, Evasion }
/// { Suffix Modifier "of Magma" (Tier: 2) — Elemental, Fire, Resistance }
/// { Implicit Modifier ... } / { Fractured Prefix Modifier ... }
fn parse_brace_header(line: &str) -> Option<BraceHeader> {
    let inner = line.strip_prefix('{')?.strip_suffix('}')?.trim();
    if !inner.contains("Modifier") { return None; }
    let lower = inner.to_lowercase();
    let origin = if lower.contains("fractured") { Origin::Fractured }
        else if lower.contains("desecrated") { Origin::Desecrated }
        else if lower.contains("implicit") { Origin::Implicit }
        else if lower.contains("prefix") { Origin::Prefix }
        else if lower.contains("suffix") { Origin::Suffix }
        else if lower.contains("rune") || lower.contains("augment") { Origin::Rune }
        else if lower.contains("enchant") { Origin::Enchant }
        else if lower.contains("corrupted") { Origin::Corrupted }
        else if lower.contains("crafted") || lower.contains("essence") { Origin::Crafted }
        else { Origin::Unknown };
    let affix = inner.split('"').nth(1).map(|s| s.to_string());
    let tier = inner.split("Tier:").nth(1)
        .and_then(|rest| first_number(rest)).map(|n| n as u8);
    Some(BraceHeader { origin, affix, tier })
}

/// Strip roll ranges and origin tags from a mod line:
/// "33(33-38)% increased Armour and Evasion" -> ("33% increased Armour and Evasion", Some((33,38)))
/// "+40% to Fire Resistance (suffix)" -> ("+40% to Fire Resistance", None)
fn clean_mod_line(line: &str) -> (String, Option<(f64, f64)>) {
    let mut out = String::new();
    let mut range = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '(' {
            let inner: String = chars.by_ref().take_while(|&ch| ch != ')').collect();
            if let Some((a, b)) = inner.split_once('-') {
                if let (Ok(lo), Ok(hi)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                    range = Some((lo, hi));
                }
            }
            // Origin tags and ranges never enter the display/search text.
        } else {
            out.push(c);
        }
    }
    (out.split_whitespace().collect::<Vec<_>>().join(" "), range)
}

/// Default search minimum: 90% of the roll, like Exiled Exchange 2
/// (40 Fire Resistance searches from 36, +39 Life from 35).
fn default_min(value: Option<f64>) -> Option<f64> {
    value.map(|v| if v > 0.0 { (v * 0.9).floor() } else { v })
}

/// Parse the text the game copies with Ctrl+C / Ctrl+Alt+C (advanced
/// description). Brace headers carry origin, affix name and tier; the next
/// line is the actual modifier. Defences are properties, not modifiers.
/// Unknown modifiers are kept as raw text with Origin::Unknown, never hidden.
pub fn parse_item(text: &str) -> Item {
    let mut item = Item { raw_text: text.to_string(), ..Default::default() };
    let sections: Vec<&str> = text.split("--------").collect();
    let mut header_lines: Vec<&str> = Vec::new();
    let mut pending: Option<BraceHeader> = None;
    for (si, sec) in sections.iter().enumerate() {
        for line in sec.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
            if let Some(v) = line.strip_prefix("Item Class:") {
                item.item_class = v.trim().into();
                continue;
            }
            if let Some(v) = line.strip_prefix("Rarity:") { item.rarity = v.trim().into(); continue; }
            if let Some(v) = line.strip_prefix("Item Level:") { item.item_level = v.trim().parse().ok(); continue; }
            if let Some(v) = line.strip_prefix("Waystone Tier:") { item.waystone_tier = v.trim().parse().ok(); continue; }
            if line.starts_with("Tier:") && (item.base.contains("Waystone") || item.name.contains("Waystone")) {
                item.waystone_tier = first_number(line).map(|n| n as u32); continue;
            }
            if line.starts_with("Quality") {
                item.quality = first_number(line).map(|n| n as u32);
                if let Some(open) = line.find('(') {
                    let kind = line[open + 1..].trim_end_matches(')').trim();
                    if kind != "augmented" { item.quality_kind = Some(kind.into()); }
                }
                continue;
            }
            if let Some(v) = line.strip_prefix("Sockets:") {
                item.sockets = v.matches('S').count() as u32; continue;
            }
            if line == "Unidentified" { item.unidentified = true; continue; }
            if line == "Fractured Item" { item.fractured_item = true; continue; }
            if line == "Corrupted" { item.corrupted = true; continue; }
            if line == "Twice Corrupted" || line == "Double Corrupted" {
                item.corrupted = true; item.twice_corrupted = true; continue;
            }
            if let Some(v) = line.strip_prefix("Grants Skill:") {
                let v = v.trim();
                if let Some(rest) = v.strip_prefix("Level ") {
                    let mut it = rest.splitn(2, ' ');
                    item.grants_skill_level = it.next().and_then(|n| n.parse().ok());
                    item.grants_skill = it.next().map(|s| s.trim().into());
                } else { item.grants_skill = Some(v.into()); }
                continue;
            }
            if si == 0 { header_lines.push(line); continue; }
            if line.starts_with("Requires") || line.starts_with("Note:") { continue; }
            // Socketable provenance: "Forged by the Betrayal of
            // Aldur" is the rune socketed in the item. It shows as
            // a Rune row with that rune's own icon and color, and
            // stays out of the search (it is not a stat filter).
            if let Some(socketable) = crate::socketables::socketable_name_from_line(line) {
                pending = None;
                item.modifiers.push(Modifier {
                    raw: line.to_string(), value: None, name: line.to_string(),
                    origin: Origin::Rune, tier: None, enabled: false,
                    min: None, max: None, affix: None, range: None,
                    socketable: Some(socketable),
                });
                continue;
            }
            if let Some(header) = parse_brace_header(line) {
                pending = Some(header);
                continue;
            }
            // Defences and other colon properties: chips, not modifiers.
            if let Some((name, rest)) = line.split_once(':') {
                if PROPERTIES.contains(&name.trim()) {
                    if let Some(value) = first_number(rest) {
                        item.properties.push(Property {
                            name: name.trim().into(), value,
                            augmented: rest.contains("(augmented)"),
                        });
                    }
                    continue;
                }
                if !line.starts_with('+') && first_number(line).is_none() { continue; }
            }
            let header = pending.take();
            let (clean, range) = clean_mod_line(line);
            if clean.is_empty() { continue; }
            let mut origin = header.as_ref().map(|h| h.origin.clone())
                .unwrap_or_else(|| origin_of(line));
            let known = KNOWN.iter().any(|k| clean.contains(k));
            if origin == Origin::Unknown && known { origin = Origin::Suffix; }
            let value = first_number(&clean);
            // EE2 default selection (create-stat-filters.ts): explicit
            // prefix/suffix only when tier <= 2, desecrated/crafted off,
            // implicit/fractured/enchant/rune on. Enabling every mod
            // ANDs the query to zero (Fate Nail). Unknown tier (plain
            // copy, unique rolls) stays on. User can re-check any mod
            // and Search re-runs with the edited set.
            let tier = header.as_ref().and_then(|h| h.tier);
            let enabled = !clean.contains("Rarity of Items") && match origin {
                Origin::Desecrated | Origin::Crafted | Origin::Essence => false,
                Origin::Prefix | Origin::Suffix => tier.map(|t| t <= 2).unwrap_or(true),
                _ => true,
            };
            item.modifiers.push(Modifier {
                raw: line.to_string(), value, name: clean,
                origin,
                tier,
                enabled, min: default_min(value), max: None,
                affix: header.and_then(|h| h.affix), range,
                socketable: None,
            });
        }
    }
    if header_lines.len() >= 2 {
        // Identified rare/unique/magic: name line, then base line.
        item.name = header_lines[0].into();
        item.base = header_lines[1].into();
    } else if header_lines.len() == 1 {
        // One line only: it is the base type. On a Unique that means
        // unidentified (Artillery Bow / Forge Maul in Leonardo log:
        // base=Bows plural class, search name=base, HTTP 400). Rare
        // and magic identified items always carry name + base.
        item.name = header_lines[0].into();
        item.base = header_lines[0].into();
        if item.rarity == "Unique" { item.unidentified = true; }
    }
    if item.base.is_empty() { item.base = item.item_class.clone(); }
    if item.waystone_tier.is_none() {
        for src in [&item.name, &item.base] {
            if src.contains("Waystone") {
                if let Some(t) = src.split("Tier").nth(1).and_then(first_number) {
                    item.waystone_tier = Some(t as u32);
                }
            }
        }
    }
    if item.base.contains("Waystone") { item.base = "Waystone".into(); }
    item
}

/// True only for real PoE item clipboard text. A stray number like
/// 681730 (Leonardo log, mouse off item) must never parse as an item.
pub fn is_poe_item_text(text: &str) -> bool {
    let t = text.trim();
    t.len() >= 30 && t.contains("Item Class:") && t.contains("Rarity:")
        && t.lines().count() >= 4
}

/// Clipboard freshness verdict. Before simulating Ctrl+C the app
/// writes a unique sentinel; only valid item text different from the
/// sentinel proves the game just copied the hovered item. Unchanged
/// valid text is stale (previous Exiled Exchange copy in v0.1.6 log)
/// and must never be priced silently. Same item checked twice still
/// works because the sentinel replaced it in between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardVerdict { Fresh, Stale, Invalid }
pub fn clipboard_verdict(sentinel: &str, text: &str) -> ClipboardVerdict {
    if text == sentinel || !is_poe_item_text(text) {
        if is_poe_item_text(text) { ClipboardVerdict::Stale } else { ClipboardVerdict::Invalid }
    } else { ClipboardVerdict::Fresh }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RING: &str = "Item Class: Rings\nRarity: Rare\nBehemoth Gyre\nMnemonic Ring\n--------\nQuality (Mana Modifiers): +20%\n--------\nItem Level: 80\n--------\n+40% to Fire Resistance (suffix)\n36% increased Chaos Damage (prefix)\n+207 to maximum Mana (prefix)\n18% increased Cast Speed (suffix)\n+28% to Cold Resistance (suffix)\n37% increased effect of Arcane Surge on you (fractured)";
    #[test] fn rare_ring_exact_resistances() {
        let it = parse_item(RING);
        assert_eq!(it.name, "Behemoth Gyre"); assert_eq!(it.base, "Mnemonic Ring");
        assert_eq!(it.resistance("Fire"), 40.0); assert_eq!(it.resistance("Cold"), 28.0);
        assert_eq!(it.resistance("Lightning"), 0.0);
        assert_eq!(it.quality, Some(20));
        assert!(it.modifiers.iter().any(|m| m.origin == Origin::Fractured));
    }
    #[test] fn unique_grants_skill() {
        let t = "Item Class: Amulets\nRarity: Unique\nAbsent Amulet\nAbsent Amulet\n--------\nItem Level: 82\n--------\nGrants Skill: Level 18 Cast on Critical\n--------\n+50 to Spirit\n--------\nCorrupted";
        let it = parse_item(t);
        assert_eq!(it.grants_skill.as_deref(), Some("Cast on Critical"));
        assert_eq!(it.grants_skill_level, Some(18)); assert!(it.corrupted); assert!(!it.twice_corrupted);
    }
    #[test] fn twice_corrupted_quality_sockets_runes() {
        let t = "Item Class: Body Armours\nRarity: Rare\nDoom Shell\nSacramental Robe\n--------\nQuality: +23%\nSockets: S S S\n--------\nItem Level: 82\n--------\n+18% to Cold Resistance (rune)\n+18% to Fire Resistance (rune)\n--------\nTwice Corrupted";
        let it = parse_item(t);
        assert_eq!(it.quality, Some(23)); assert_eq!(it.sockets, 3);
        assert!(it.twice_corrupted);
        assert_eq!(it.modifiers.iter().filter(|m| m.origin == Origin::Rune).count(), 2);
    }
    #[test] fn unknown_mod_kept_raw() {
        let t = "Item Class: Rings\nRarity: Rare\nX\nGold Ring\n--------\nItem Level: 80\n--------\n+12 to Quantum Flux Resonance";
        let it = parse_item(t);
        assert_eq!(it.modifiers.len(), 1);
        assert_eq!(it.modifiers[0].origin, Origin::Unknown);
        assert!(it.modifiers[0].raw.contains("Quantum Flux"));
    }
    #[test] fn desecrated_essence_origins() {
        let t = "Item Class: Amulets\nRarity: Rare\nX\nSolar Amulet\n--------\nItem Level: 82\n--------\n+2 to Level of all Spell Skills (desecrated)\n+20% to Maximum Quality (essence)";
        let it = parse_item(t);
        assert_eq!(it.modifiers[0].origin, Origin::Desecrated);
        assert_eq!(it.modifiers[1].origin, Origin::Essence);
    }

    #[test] fn dire_crown_advanced_description() {
        // Reconstructed from Leonardo's 2026-12-24 Windows test photo.
        let t = "Item Class: Helmets\nRarity: Rare\nDire Crown\nCryptic Helm\n--------\nArmour: 400 (augmented)\nEvasion Rating: 364 (augmented)\n--------\nRequires: Level 70, 54 Str, 54 Dex\n--------\nSockets: S \n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Aggressor's\" (Tier: 2) \u{2014} Life, Armour, Evasion }\n33(33-38)% increased Armour and Evasion\n{ Prefix Modifier \"Hero's\" (Tier: 2) \u{2014} Armour, Evasion }\n80(80-91)% increased Armour and Evasion\n{ Prefix Modifier \"Stalwart\" (Tier: 2) \u{2014} Life }\n+39(33-41) to maximum Life\n{ Suffix Modifier \"of Archaeology\" (Tier: 1) \u{2014} Rarity }\n17(15-18)% increased Rarity of Items found\n{ Suffix Modifier \"of Magma\" (Tier: 2) \u{2014} Elemental, Fire, Resistance }\n+40(36-40)% to Fire Resistance";
        let it = parse_item(t);
        assert_eq!(it.name, "Dire Crown"); assert_eq!(it.base, "Cryptic Helm");
        assert_eq!(it.item_level, Some(79)); assert_eq!(it.sockets, 1);
        // Defences are properties, never suffix modifiers.
        assert_eq!(it.properties.len(), 2);
        assert_eq!(it.properties[0].name, "Armour");
        assert_eq!(it.properties[0].value, 400.0);
        assert_eq!(it.properties[0].at_quality_20(), 480.0);
        assert_eq!(it.properties[1].at_quality_20(), 436.0);
        assert!(!it.modifiers.iter().any(|m| m.name.starts_with("Armour:")));
        assert_eq!(it.modifiers.len(), 5, "{:?}", it.modifiers.iter().map(|m| &m.name).collect::<Vec<_>>());
        let m0 = &it.modifiers[0];
        assert_eq!(m0.name, "33% increased Armour and Evasion");
        assert_eq!(m0.origin, Origin::Prefix); assert_eq!(m0.tier, Some(2));
        assert_eq!(m0.affix.as_deref(), Some("Aggressor's"));
        assert_eq!(m0.range, Some((33.0, 38.0))); assert_eq!(m0.value, Some(33.0));
        // Combined hybrid prefixes sum to the 113% the game shows.
        let hybrid: f64 = it.modifiers.iter()
            .filter(|m| m.name.contains("increased Armour and Evasion"))
            .filter_map(|m| m.value).sum();
        assert_eq!(hybrid, 113.0);
        let life = it.modifiers.iter().find(|m| m.name.contains("maximum Life")).unwrap();
        assert_eq!(life.name, "+39 to maximum Life");
        assert_eq!(life.min, Some(35.0)); assert!(life.enabled);
        let rarity = it.modifiers.iter().find(|m| m.name.contains("Rarity")).unwrap();
        assert_eq!(rarity.tier, Some(1)); assert!(!rarity.enabled);
        let fire = it.modifiers.iter().find(|m| m.name.contains("Fire Resistance")).unwrap();
        assert_eq!(fire.origin, Origin::Suffix); assert_eq!(fire.min, Some(36.0));
        assert_eq!(it.resistance("Fire"), 40.0);
        assert!(!it.modifiers.iter().any(|m| m.name.contains('{') || m.origin == Origin::Unknown));
    }
}

#[cfg(test)]
mod fresh_validation_tests {
    use super::*;
    #[test] fn rejects_stray_clipboard_number() {
        assert!(!is_poe_item_text("681730"));
        assert!(!is_poe_item_text(""));
        assert!(is_poe_item_text("Item Class: Amulets\nRarity: Rare\nLoath Collar\nAmber Amulet\n--------\nItem Level: 80"));
    }
    #[test] fn clipboard_sentinel_freshness() {
        let item="Item Class: Amulets\nRarity: Rare\nMarchioness\nLunar Amulet\n--------\nItem Level: 82";
        assert_eq!(clipboard_verdict("SENTINEL", item), ClipboardVerdict::Fresh);
        assert_eq!(clipboard_verdict(item, item), ClipboardVerdict::Stale);
        assert_eq!(clipboard_verdict("SENTINEL", "SENTINEL"), ClipboardVerdict::Invalid);
        assert_eq!(clipboard_verdict("SENTINEL", "681730"), ClipboardVerdict::Invalid);
        let it=parse_item(item);
        assert_eq!(it.name,"Marchioness"); assert_eq!(it.base,"Lunar Amulet");
    }
    #[test] fn waystone_tier_16() {
        let t="Item Class: Waystones\nRarity: Rare\nChaos Waystone\nWaystone (Tier 16)\n--------\nWaystone Tier: 16\n--------\nItem Level: 82\n--------\n25% increased Monster Damage";
        let it=parse_item(t);
        assert_eq!(it.waystone_tier, Some(16));
        assert_eq!(it.base, "Waystone");
    }

    #[test] fn unidentified_unique_weapon_base_only() {
        for (class, base) in [("Bows","Artillery Bow"),("Two Hand Maces","Forge Maul")] {
            let t=format!("Item Class: {class}\nRarity: Unique\n{base}\n--------\nPhysical Damage: 10-20\n--------\nItem Level: 70\n--------\nUnidentified");
            let it=parse_item(&t);
            assert_eq!(it.name, base); assert_eq!(it.base, base);
            assert_eq!(it.item_class, class); assert!(it.unidentified);
        }
    }
    #[test] fn identified_unique_weapon_name_and_base() {
        let t="Item Class: Bows\nRarity: Unique\nWidowhail\nArtillery Bow\n--------\nItem Level: 70\n--------\n+50% to Critical Damage Bonus (implicit)";
        let it=parse_item(t);
        assert_eq!(it.name,"Widowhail"); assert_eq!(it.base,"Artillery Bow");
        assert_eq!(it.item_class,"Bows"); assert!(!it.unidentified);
    }
    #[test] fn normal_magic_rare_headers() {
        let n=parse_item("Item Class: Bows\nRarity: Normal\nArtillery Bow\n--------\nItem Level: 70");
        assert_eq!((n.name.as_str(),n.base.as_str()),("Artillery Bow","Artillery Bow"));
        let m=parse_item("Item Class: Rings\nRarity: Magic\nHealthy Gold Ring of the Fox\nGold Ring\n--------\nItem Level: 70");
        assert_eq!(m.base,"Gold Ring"); assert!(!m.unidentified);
        let r=parse_item("Item Class: Two Hand Maces\nRarity: Rare\nDoom Crusher\nForge Maul\n--------\nItem Level: 70");
        assert_eq!((r.name.as_str(),r.base.as_str()),("Doom Crusher","Forge Maul"));
    }

    #[test] fn fractured_item_line_is_state_not_new_modifier() {
        let t="Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 82\n--------\n{ Fractured Prefix Modifier \"Charged\" (Tier: 1) }\n38(33-40)% increased Cast Speed\nForged by the Betrayal of Aldur\n--------\nFractured Item";
        let it=parse_item(t);
        assert!(it.fractured_item);
        assert!(!it.modifiers.iter().any(|m| m.name.contains("Fractured Item")), "{:?}", it.modifiers.iter().map(|m| &m.name).collect::<Vec<_>>());
        assert!(!it.modifiers.iter().any(|m| m.origin == Origin::Unknown));
        let forged=it.modifiers.iter().find(|m| m.socketable.is_some()).expect("forged rune row");
        assert_eq!(forged.socketable.as_deref(), Some("Betrayal of Aldur"));
        assert_eq!(forged.origin, Origin::Rune);
        assert!(!forged.enabled, "provenance line never enters search");
        assert_eq!(forged.name, "Forged by the Betrayal of Aldur");
    }
}
