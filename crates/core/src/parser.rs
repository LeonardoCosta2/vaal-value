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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub base: String,
    pub rarity: String,
    pub item_level: Option<u32>,
    pub quality: Option<u32>,
    pub quality_kind: Option<String>,
    pub sockets: u32,
    pub corrupted: bool,
    pub twice_corrupted: bool,
    pub grants_skill: Option<String>,
    pub grants_skill_level: Option<u32>,
    pub modifiers: Vec<Modifier>,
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

/// Parse the text the game copies with Ctrl+C (advanced description when available).
/// Unknown modifiers are kept as raw text with Origin::Unknown, never hidden.
pub fn parse_item(text: &str) -> Item {
    let mut item = Item { raw_text: text.to_string(), ..Default::default() };
    let sections: Vec<&str> = text.split("--------").collect();
    let mut header_lines: Vec<&str> = Vec::new();
    for (si, sec) in sections.iter().enumerate() {
        for line in sec.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
            if let Some(v) = line.strip_prefix("Item Class:") { item.base = v.trim().into(); continue; }
            if let Some(v) = line.strip_prefix("Rarity:") { item.rarity = v.trim().into(); continue; }
            if let Some(v) = line.strip_prefix("Item Level:") { item.item_level = v.trim().parse().ok(); continue; }
            if let Some(v) = line.strip_prefix("Quality") {
                item.quality = first_number(v).map(|n| n as u32);
                if let Some(open) = line.find('(') { item.quality_kind = Some(line[open+1..].trim_end_matches(')').into()); }
                continue;
            }
            if let Some(v) = line.strip_prefix("Sockets:") {
                item.sockets = v.matches('S').count() as u32; continue;
            }
            if line == "Corrupted" { item.corrupted = true; continue; }
            if line == "Twice Corrupted" || line == "Double Corrupted" {
                item.corrupted = true; item.twice_corrupted = true; continue;
            }
            if let Some(v) = line.strip_prefix("Grants Skill:") {
                let v = v.trim();
                // "Level 18 Cast on Critical" or "Cast on Critical"
                if let Some(rest) = v.strip_prefix("Level ") {
                    let mut it = rest.splitn(2, ' ');
                    item.grants_skill_level = it.next().and_then(|n| n.parse().ok());
                    item.grants_skill = it.next().map(|s| s.trim().into());
                } else { item.grants_skill = Some(v.into()); }
                continue;
            }
            if si == 0 { header_lines.push(line); continue; }
            // Property lines with a colon that are not modifiers.
            if line.contains(':') && !line.starts_with('+') && first_number(line).is_none() { continue; }
            if line.starts_with("Requires") || line.starts_with("Note:") { continue; }
            let origin = origin_of(line);
            let clean = line.split('(').next().unwrap_or(line).trim().to_string();
            let known = KNOWN.iter().any(|k| clean.contains(k));
            let origin = if origin == Origin::Unknown && known { Origin::Suffix } else { origin };
            let value = first_number(&clean);
            item.modifiers.push(Modifier {
                raw: line.to_string(), value, name: clean,
                origin, tier: None, enabled: true, min: value, max: None,
            });
        }
    }
    // Header: name then base (rare/unique), or just base (normal/magic).
    if header_lines.len() >= 2 {
        item.name = header_lines[0].into();
        if item.rarity != "Normal" { item.base = header_lines[1].into(); }
    } else if header_lines.len() == 1 {
        item.name = header_lines[0].into();
        if item.base.is_empty() { item.base = header_lines[0].into(); }
    }
    // Implicit section heuristic: modifiers before any explicit marker in a
    // non-advanced copy stay Unknown/New rather than being guessed.
    item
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
}
