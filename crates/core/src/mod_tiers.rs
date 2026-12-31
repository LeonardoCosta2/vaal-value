//! Real tier ladder counts per mod family, generated
//! from poe2db class pages by
//! examples/update_mod_tiers.rs. Clipboard text only
//! prints the tier, never how many tiers the family
//! has. Unknown, ambiguous or stale families return
//! None and the score keeps its 8 tier fallback.

use crate::parser::{Item, Modifier, Origin};
use std::sync::OnceLock;

/// Poe2db class page slugs, one bit each in the table
/// variant mask. Armour variants carry defence suffixes,
/// jewels carry their base.
pub const VARIANTS: &[&str] = &[
    "Bows", "Crossbows", "Spears", "Flails", "Daggers",
    "Claws", "Quarterstaves", "Talismans", "Traps", "One_Hand_Axes", "One_Hand_Maces",
    "One_Hand_Swords", "Two_Hand_Axes", "Two_Hand_Maces",
    "Two_Hand_Swords", "Wands", "Staves", "Foci", "Sceptres",
    "Quivers", "Tower_Shields", "Crest_Shields", "Targes",
    "Bucklers", "Belts", "Amulets", "Rings",
    "Helmets_str", "Helmets_dex", "Helmets_int",
    "Helmets_str_dex", "Helmets_str_int", "Helmets_dex_int",
    "Body_Armours_str", "Body_Armours_dex", "Body_Armours_int",
    "Body_Armours_str_dex", "Body_Armours_str_int",
    "Body_Armours_dex_int",
    "Gloves_str", "Gloves_dex", "Gloves_int",
    "Gloves_str_dex", "Gloves_str_int", "Gloves_dex_int",
    "Boots_str", "Boots_dex", "Boots_int",
    "Boots_str_dex", "Boots_str_int", "Boots_dex_int",
    "Ruby", "Emerald", "Sapphire", "Diamond",
    "Time-Lost_Ruby", "Time-Lost_Emerald",
    "Time-Lost_Sapphire", "Time-Lost_Diamond",
];

fn variant_index(item: &Item) -> Option<usize> {
    let class = item.item_class.trim();
    let slug = match class {
        "Helmets" | "Body Armours" | "Gloves" | "Boots" => {
            let has = |name: &str| item.properties.iter()
                .any(|p| p.name == name);
            let mut parts: Vec<&str> = Vec::new();
            if has("Armour") { parts.push("str"); }
            if has("Evasion Rating") { parts.push("dex"); }
            if has("Energy Shield") { parts.push("int"); }
            if parts.is_empty() { return None; }
            format!("{}_{}", class.replace(' ', "_"),
                parts.join("_"))
        }
        "Jewels" | "Abyss Jewels" => {
            let base = item.base.trim();
            base.replace(' ', "_")
        }
        "Shields" => return None,
        _ => class.replace(' ', "_"),
    };
    VARIANTS.iter().position(|v| *v == slug)
}

pub fn normalize_template(text: &str) -> String {
    // Poe2db ranges print as (42-50), clipboard rolls as
    // 46(42-50) or plain 46. All become one slot.
    let mut cleaned = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '(' {
            let mut inner = String::new();
            for n in chars.by_ref() {
                if n == ')' { break; }
                inner.push(n);
            }
            if inner.chars().any(|n| n.is_ascii_digit()) {
                cleaned.push('#');
            } else {
                cleaned.push('(');
                cleaned.push_str(&inner);
                cleaned.push(')');
            }
        } else {
            cleaned.push(c);
        }
    }
    let text = cleaned.as_str();
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit()
            || (c == '-' && chars.peek()
                .is_some_and(|n| n.is_ascii_digit())
                && out.ends_with([' ', '('])) {
            if !out.ends_with('#') { out.push('#'); }
            while chars.peek().is_some_and(|n|
                n.is_ascii_digit() || *n == '.') {
                chars.next();
            }
        } else {
            out.push(c.to_ascii_lowercase());
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
        .replace(" %", "%")
}

struct Ladder {
    template: String,
    desecrated: bool,
    mask: u64,
    steps: Vec<Vec<(f64, f64)>>,
}

fn table() -> &'static [Ladder] {
    static TABLE: OnceLock<Vec<Ladder>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("../data/mod_tiers.tsv").lines()
            .filter(|l| !l.starts_with("# Tier") && !l.trim().is_empty())
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let template = parts.next()?.to_string();
                let desecrated = parts.next()? == "desecrated";
                let mask = u64::from_str_radix(parts.next()?, 16).ok()?;
                let steps = parts.next()?.split(';').map(|tier| {
                    if tier.is_empty() { return Vec::new(); }
                    tier.split(',').filter_map(|range| {
                        let (lo, hi) = range.split_once(':')?;
                        Some((lo.parse().ok()?, hi.parse().ok()?))
                    }).collect()
                }).collect();
                Some(Ladder { template, desecrated, mask, steps })
            }).collect()
    })
}

fn lookup(_item: &Item, m: &Modifier, template: &str,
          variant: usize) -> Option<u8> {
    let want_desecrated =
        m.all_origins().contains(&Origin::Desecrated);
    for desecrated in [want_desecrated, !want_desecrated] {
        let mut counts: Vec<u8> = Vec::new();
        for ladder in table() {
            if ladder.desecrated != desecrated
                || ladder.template != template
                || ladder.mask & (1u64 << variant) == 0 {
                continue;
            }
            let count = ladder.steps.len() as u8;
            if m.tier.is_some_and(|t| t > count) { continue; }
            // Value must fit the printed tier range when
            // the slot counts align.
            if let (Some(tier), Some(value)) = (m.tier, m.value) {
                if let Some(ranges) = ladder.steps
                    .get((tier - 1) as usize) {
                    if ranges.len() == 1 {
                        let (lo, hi) = ranges[0];
                        if value < lo.min(hi) || value > lo.max(hi) {
                            continue;
                        }
                    }
                }
            }
            if !counts.contains(&count) { counts.push(count); }
        }
        if counts.len() == 1 { return Some(counts[0]); }
        if counts.len() > 1 { return None; }
    }
    None
}

/// Real ladder length for this mod on this item, or
/// None when the family, variant or match is not safe.
pub fn tier_count(item: &Item, m: &Modifier) -> Option<u8> {
    let variant = variant_index(item)?;
    if m.group != 0 {
        let joined = item.modifiers.iter()
            .filter(|x| x.group == m.group)
            .map(|x| normalize_template(&x.name))
            .collect::<Vec<_>>().join(" | ");
        if let Some(count) = lookup(item, m, &joined, variant) {
            return Some(count);
        }
    }
    lookup(item, m, &normalize_template(&m.name), variant)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_item;

    #[test]
    fn table_parses_and_brood_ladders() {
        assert!(table().len() > 400, "{}", table().len());
        let it = parse_item("Item Class: Staves\nRarity: Rare\nBrood Song\nChiming Staff\n--------\nItem Level: 81\n--------\n{ Suffix Modifier (Tier: 2) }\n+1 to Maximum number of Elemental Infusions\n{ Desecrated Prefix Modifier (Tier: 1) }\nGain 46(42-50)% of Damage as Extra Chaos Damage (desecrated)\n{ Fractured Prefix Modifier (Tier: 1) }\n90(88-100)% more Spell Damage (fractured)");
        assert_eq!(tier_count(&it, &it.modifiers[0]), Some(2));
        assert_eq!(tier_count(&it, &it.modifiers[1]), Some(1));
        assert_eq!(tier_count(&it, &it.modifiers[2]), Some(8), "{:?} variant={:?} template={}", it.modifiers[2], variant_index(&it), normalize_template(&it.modifiers[2].name));
    }
    #[test]
    fn unknown_family_and_shields_fallback() {
        let it = parse_item("Item Class: Shields\nRarity: Rare\nX\nTower Shield\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n+120(100-130) to maximum Life");
        assert_eq!(tier_count(&it, &it.modifiers[0]), None);
    }
}
