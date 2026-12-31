//! Entry mod selection, Guia do Exilado mechanism
//! (Leonardo 2026-12-26: same staff and gloves in both
//! apps, ours priced against the wrong comparable set).
//!
//! Behaviour, line by line from the comparable search:
//! every stat starts unchecked at its exact roll, the four
//! total pseudos (elemental resistance, chaos resistance,
//! life, movement speed) start checked, pseudo mana,
//! increased maximum ES and attributes never start checked
//! and never compete. Each explicit, fractured, crafted,
//! essence or desecrated mod scores by tier, roll position,
//! header tags weighted per item class, and text bonuses
//! (skill levels, more spell damage, spirit, rarity) or
//! penalties (light radius, gain on kill, leech). A pseudo
//! scores from its best origin line plus a quarter point
//! per extra origin line. Candidates scoring at least 3
//! compete for at most four checked filters counting the
//! pseudos; property rows (defence totals, DPS, Spirit)
//! stay checked outside the cap and hide their component
//! mods from the competition. If no candidate reaches 3,
//! the starting pseudos stay checked and mods stay off.
//! Written from the observed behaviour; no third-party
//! code copied.

use crate::parser::{is_property_component, Item, Modifier, Origin};
use crate::stats::{
    is_chaos_resistance, is_elemental_resistance, is_flat_life,
    is_movement_speed, pseudo_chaos_resistance, pseudo_life,
    pseudo_movement_speed, pseudo_resistance_for,
};

const MIN_SCORE: f64 = 3.0;
const MAX_CHECKED: usize = 4;

/// Tag weights per item class. A tag absent from the table
/// weighs 0 but still counts as a category.
fn tag_weight(item_class: &str, tag: &str) -> f64 {
    let table: &[(&str, f64)] = match item_class {
        // Attack weapons.
        "Bows" | "Crossbows" | "Spears" | "Flails" | "Daggers"
        | "Rune Daggers" | "Claws" | "Quarterstaves" | "Warstaves"
        | "Talismans" | "Traps" | "One Hand Axes" | "One Hand Maces"
        | "One Hand Swords" | "Two Hand Axes" | "Two Hand Maces"
        | "Two Hand Swords" => &[
            ("Damage", 3.0), ("Critical", 3.0), ("Attack", 2.0),
            ("Physical", 2.0), ("Elemental", 2.0), ("Caster", 2.0),
            ("Speed", 2.0), ("Life", 1.0), ("Mana", -1.0),
            ("Defences", -1.0), ("Minion", -2.0)],
        // Caster weapons and foci.
        "Wands" | "Staves" | "Foci" => &[
            ("Caster", 3.0), ("Critical", 3.0), ("Damage", 2.0),
            ("Elemental", 2.0), ("Speed", 2.0), ("Life", 1.0),
            ("Defences", 1.0), ("Mana", -1.0), ("Attack", -2.0),
            ("Minion", -2.0)],
        "Belts" | "Helmets" | "Body Armours" => &[
            ("Resistance", 3.0), ("Life", 2.0), ("Defences", 2.0),
            ("Attribute", 1.0), ("Mana", -1.0), ("Critical", -1.0),
            ("Minion", -2.0)],
        "Shields" | "Tower Shields" | "Crest Shields" | "Targes"
        | "Bucklers" => &[
            ("Resistance", 3.0), ("Defences", 3.0), ("Life", 2.0),
            ("Attribute", 1.0), ("Mana", 1.0), ("Critical", -1.0),
            ("Attack", -1.0), ("Minion", -2.0)],
        "Amulets" => &[
            ("Gem", 3.0), ("Damage", 3.0), ("Critical", 2.0),
            ("Life", 2.0), ("Resistance", 2.0), ("Defences", 2.0),
            ("Attribute", 1.0), ("Mana", -1.0)],
        "Rings" => &[
            ("Resistance", 3.0), ("Life", 3.0), ("Damage", 2.0),
            ("Critical", 2.0), ("Attribute", 1.0), ("Speed", 1.0),
            ("Mana", -1.0), ("Minion", -2.0)],
        "Boots" => &[
            ("Speed", 3.0), ("Resistance", 2.0), ("Life", 2.0),
            ("Defences", 2.0), ("Attribute", 1.0), ("Mana", -1.0),
            ("Caster", -2.0), ("Minion", -2.0)],
        "Gloves" => &[
            ("Damage", 3.0), ("Attack", 3.0), ("Critical", 2.0),
            ("Elemental", 2.0), ("Speed", 2.0), ("Life", 2.0),
            ("Resistance", 1.0), ("Defences", 1.0), ("Mana", -1.0),
            ("Minion", -2.0)],
        "Quivers" => &[
            ("Damage", 3.0), ("Critical", 3.0), ("Attack", 2.0),
            ("Elemental", 2.0), ("Speed", 2.0), ("Life", 2.0),
            ("Resistance", 1.0), ("Mana", -1.0), ("Minion", -2.0)],
        "Jewels" => &[
            ("Damage", 3.0), ("Critical", 3.0), ("Resistance", 2.0),
            ("Life", 2.0), ("Attribute", 1.0), ("Attack", 1.0),
            ("Speed", 1.0), ("Mana", -1.0), ("Minion", -1.0)],
        "Sceptres" => &[
            ("Minion", 3.0), ("Aura", 3.0), ("Damage", 2.0),
            ("Resistance", 2.0), ("Attribute", 1.0), ("Mana", -1.0),
            ("Attack", -2.0)],
        _ => return 0.0,
    };
    table.iter().find(|(t, _)| *t == tag)
        .map(|(_, w)| *w).unwrap_or(0.0)
}

pub fn scored_class(item: &Item) -> bool {
    matches!(item.item_class.as_str(),
        "Bows" | "Crossbows" | "Spears" | "Flails" | "Daggers"
        | "Rune Daggers" | "Claws" | "Quarterstaves" | "Warstaves"
        | "Talismans" | "Traps" | "One Hand Axes" | "One Hand Maces"
        | "One Hand Swords" | "Two Hand Axes" | "Two Hand Maces"
        | "Two Hand Swords" | "Wands" | "Staves" | "Foci"
        | "Belts" | "Helmets" | "Body Armours" | "Shields"
        | "Tower Shields" | "Crest Shields" | "Targes" | "Bucklers"
        | "Amulets" | "Rings" | "Boots" | "Gloves" | "Quivers"
        | "Jewels" | "Sceptres")
}

/// Header tags from the advanced description. Plain copy
/// carries none, so derive the same categories from the
/// mod text; the score then ranks the same core.
fn mod_tags(m: &Modifier) -> Vec<String> {
    if !m.tags.is_empty() { return m.tags.clone(); }
    let n = m.name.as_str();
    let mut tags: Vec<&str> = Vec::new();
    let mut push = |t: &'static str| {
        if !tags.contains(&t) { tags.push(t); }
    };
    if n.contains("to Level of") { push("Gem"); }
    if n.contains("Chaos") { push("Chaos"); }
    if n.contains("Fire") { push("Fire"); }
    if n.contains("Cold") { push("Cold"); }
    if n.contains("Lightning") { push("Lightning"); }
    if n.contains("Elemental") || n.contains("Fire Resistance")
        || n.contains("Cold Resistance")
        || n.contains("Lightning Resistance") {
        push("Elemental");
    }
    if n.contains("Resistance") { push("Resistance"); }
    if n.contains("Physical") { push("Physical"); }
    if n.contains("Damage") { push("Damage"); }
    if n.contains("Critical") { push("Critical"); }
    if n.contains("Cast Speed") || n.contains("Spell") {
        push("Caster");
    }
    if n.contains("Attack Speed") || n.contains("Accuracy")
        || n.contains("to Attacks") {
        push("Attack");
    }
    if n.contains("Speed") { push("Speed"); }
    if n.contains("maximum Life") || n.contains("Life per")
        || n.contains("Life Regeneration") {
        push("Life");
    }
    if n.contains("Mana") { push("Mana"); }
    if n.contains("Armour") { push("Armour"); }
    if n.contains("Evasion") { push("Evasion"); }
    if n.contains("Energy Shield") { push("Energy Shield"); }
    if n.contains("Rarity of Items") { push("Rarity"); }
    if n.contains("Spirit") { push("Spirit"); }
    if n.contains("Minion") { push("Minion"); }
    if n.contains("Aura") || n.contains("Presence") { push("Aura"); }
    if n.contains("to Strength") || n.contains("to Dexterity")
        || n.contains("to Intelligence")
        || n.contains("to all Attributes")
        || n.contains("and Strength") || n.contains("and Dexterity")
        || n.contains("and Intelligence") {
        push("Attribute");
    }
    tags.into_iter().map(String::from).collect()
}

/// Known short tier ladders by family text. The clipboard
/// only prints the tier, not how many tiers the family has.
/// Treating every T2 as a long ladder made +1 Elemental
/// Infusions (T2 of 2) outrank Gain 46% Extra Chaos on
/// Brood Song. Unknown families return None and keep the
/// 8 tier fallback in mod_score.
fn tier_ladder_len(item: &Item, m: &Modifier) -> Option<u8> {
    let n = m.name.to_lowercase();
    let has = |s: &str| n.contains(s);
    // Two tier caster suffix families.
    if has("maximum number of elemental infusions")
        || has("decay")
        || has("increased withered magnitude")
        || has("increased curse magnitudes")
        || has("increased exposure effect")
        || has("additional projectiles")
        || has("gain an additional power charge") {
        return Some(if has("gain an additional power charge") { 1 } else { 2 });
    }
    if has("increased flammability magnitude")
        || has("increased freeze buildup")
        || has("chance to shock")
        || has("reduced attribute requirements") {
        return Some(5);
    }
    if item.item_class == "Amulets" {
        if has("to level of all") && has("skills") { return Some(3); }
        if has("rarity of items")
            || has("increased maximum life")
            || has("increased maximum mana") { return Some(3); }
        if has("to spirit") || has("recouped as") { return Some(5); }
        if has("to all elemental resistances")
            || has("chaos resistance")
            || has("critical hit chance")
            || has("cast speed")
            || has("spell damage")
            || has("mana regeneration rate") { return Some(6); }
        if has("increased armour") || has("increased evasion")
            || has("increased maximum energy shield") { return Some(7); }
        if has("accuracy rating") || has("fire resistance")
            || has("cold resistance") || has("lightning resistance")
            || has("to strength") || has("to dexterity")
            || has("to intelligence") { return Some(8); }
    }
    if has("rarity of items") { return Some(3); }
    if has("increased maximum life")
        || has("increased maximum mana") { return Some(3); }
    if has("to spirit") { return Some(5); }
    None
}

/// Mod score: tier points (up to 2), roll position (up to
/// 0.5), the three heaviest header tags at 0.75 / 0.5 /
/// 0.25, a single-heavy-tag bonus, and text bonuses.
pub fn mod_score(item: &Item, m: &Modifier) -> f64 {
    let mut categories: Vec<String> = Vec::new();
    for tag in mod_tags(m) {
        if tag.contains('%') { continue; }
        let category = if matches!(tag.as_str(),
            "Armour" | "Evasion" | "Energy Shield") {
            "Defences".to_string()
        } else { tag };
        if !categories.contains(&category) {
            categories.push(category);
        }
    }
    let mut weights: Vec<f64> = categories.iter()
        .map(|c| tag_weight(&item.item_class, c)).collect();
    weights.sort_by(|a, b| b.partial_cmp(a).unwrap());
    let mut score: f64 = weights.iter().take(3)
        .zip([0.75, 0.5, 0.25]).map(|(w, mult)| w * mult).sum();
    if categories.len() == 1 && weights.first().copied()
        .unwrap_or(0.0) >= 2.0 {
        score += 0.5;
    }
    score += match m.tier {
        // Real family ladder when known (Brood Song: +1
        // Elemental Infusions is T2 of only 2, never a
        // long-ladder T2). Unknown families keep the old
        // conservative 8 tier fallback.
        Some(t) => {
            let ladder = tier_ladder_len(item, m).unwrap_or(8);
            let n = (ladder.max(t)) as f64;
            2.0 * (n - t as f64 + 1.0) / n
        }
        None => 1.0,
    };
    let roll = match (m.value, m.range) {
        (Some(v), Some((lo, hi))) if hi > lo =>
            ((v - lo) / (hi - lo)).clamp(0.0, 1.0),
        _ => 0.5,
    };
    score += 0.5 * roll;
    let n = m.name.to_lowercase();
    if n.contains("to level of all") && n.contains("skills") {
        score += 3.0;
    }
    if n.contains("to spirit") { score += 3.0; }
    if n.contains("increased spirit") { score += 2.0; }
    if n.contains("more spell damage") { score += 3.0; }
    if n.contains("rarity of items") { score += 2.0; }
    if n.contains("life regeneration per second") { score -= 2.0; }
    if n.contains("leech") && n.contains("mana") { score -= 2.0; }
    if n.contains("per enemy") { score -= 2.0; }
    if n.contains("light radius") { score -= 4.0; }
    score
}

#[derive(Clone, Copy, PartialEq)]
enum Candidate {
    PseudoResistance,
    PseudoChaos,
    PseudoLife,
    PseudoMovement,
    Explicit(usize),
}

/// A mod line that can compete: explicit, fractured,
/// crafted, essence or desecrated, never implicit, rune,
/// enchant or a granted skill, and never a component of a
/// checked property row or of a starting pseudo total.
fn competing_mod(item: &Item, m: &Modifier) -> bool {
    if m.value.is_none() || m.name.starts_with("Allocates ")
        || m.name.starts_with("Grants ") {
        return false;
    }
    let origins = m.all_origins();
    if !origins.iter().any(|o| matches!(o,
        Origin::Prefix | Origin::Suffix | Origin::Desecrated
        | Origin::Fractured | Origin::Crafted | Origin::Essence
        | Origin::Breach | Origin::Forgemark | Origin::Bloodmark)) {
        return false;
    }
    // Pseudo components hide behind their total row.
    if is_elemental_resistance(m) || is_chaos_resistance(m)
        || is_flat_life(m) || is_movement_speed(m) {
        return false;
    }
    // Property components hide behind the total row: local
    // defence beside Armour/Evasion/ES, weapon damage and
    // attack speed beside DPS, spirit beside Spirit.
    // Increased maximum Energy Shield is global, never a
    // local component, and stays eligible.
    if is_property_component(m, &item.property_filters) {
        return false;
    }
    let has_property = |key: &str| item.property_filters.iter()
        .any(|p| p.key == key && p.enabled);
    let n = m.name.as_str();
    if (has_property("dps") || has_property("pdps"))
        && (n.contains("increased Physical Damage")
            || n.contains("increased Attack Speed")
            || (n.starts_with("Adds ")
                && n.contains("Physical Damage"))) {
        return false;
    }
    if has_property("dps") && n.starts_with("Adds ")
        && (n.contains("Fire Damage") || n.contains("Cold Damage")
            || n.contains("Lightning Damage")) {
        return false;
    }
    if has_property("spirit")
        && (n.contains("to Spirit") || n.contains("increased Spirit")) {
        return false;
    }
    true
}

/// Pseudo score from its origin lines: the best positive
/// origin score plus a quarter point per extra positive
/// origin. Implicit origins carry no score.
fn pseudo_score(item: &Item, pred: &dyn Fn(&Modifier) -> bool) -> f64 {
    let mut scores: Vec<f64> = item.modifiers.iter()
        .filter(|m| pred(m))
        .filter(|m| !m.all_origins().contains(&Origin::Implicit)
            && !m.all_origins().contains(&Origin::Rune))
        .map(|m| mod_score(item, m))
        .filter(|s| *s > 0.0).collect();
    if scores.is_empty() { return 0.0; }
    scores.sort_by(|a, b| b.partial_cmp(a).unwrap());
    scores[0] + 0.25 * (scores.len() - 1) as f64
}

/// Entry selection for an identified rare: at most four
/// checked filters among the starting pseudos and the
/// competing mods, each scoring at least 3. Property rows
/// are already checked outside the cap.
pub fn apply_value_core_defaults(item: &mut Item) {
    if item.unidentified || item.rarity != "Rare"
        || !scored_class(item) {
        // No score table for this class: the starting
        // pseudos stay checked at their exact totals and
        // explicit mods stay off.
        if let Some((total, _)) =
            pseudo_resistance_for(&item.modifiers, &item.item_class) {
            item.pseudo_resistance_min = Some(total);
        }
        if let Some((total, _)) = pseudo_life(&item.modifiers) {
            item.pseudo_life_min = Some(total);
        }
        if let Some((total, _)) =
            pseudo_chaos_resistance(&item.modifiers) {
            item.pseudo_chaos_min = Some(total);
        }
        if let Some((total, _)) =
            pseudo_movement_speed(&item.modifiers) {
            item.pseudo_movement_min = Some(total);
        }
        return;
    }
    // Exact pseudo mins, the total itself.
    if let Some((total, _)) =
        pseudo_resistance_for(&item.modifiers, &item.item_class) {
        item.pseudo_resistance_min = Some(total);
    }
    if let Some((total, _)) = pseudo_life(&item.modifiers) {
        item.pseudo_life_min = Some(total);
    }
    if let Some((total, _)) =
        pseudo_chaos_resistance(&item.modifiers) {
        item.pseudo_chaos_min = Some(total);
    }
    if let Some((total, _)) =
        pseudo_movement_speed(&item.modifiers) {
        item.pseudo_movement_min = Some(total);
    }

    // Candidates in plan order: pseudos first (elemental,
    // chaos, life, movement), then mods in item order.
    // Ties keep that order.
    let mut candidates: Vec<(f64, Candidate)> = Vec::new();
    if pseudo_resistance_for(&item.modifiers, &item.item_class)
        .is_some() {
        candidates.push((pseudo_score(item, &is_elemental_resistance),
            Candidate::PseudoResistance));
    }
    if pseudo_chaos_resistance(&item.modifiers).is_some() {
        candidates.push((pseudo_score(item, &is_chaos_resistance),
            Candidate::PseudoChaos));
    }
    if pseudo_life(&item.modifiers).is_some() {
        candidates.push((pseudo_score(item, &is_flat_life),
            Candidate::PseudoLife));
    }
    if pseudo_movement_speed(&item.modifiers).is_some() {
        candidates.push((pseudo_score(item, &is_movement_speed),
            Candidate::PseudoMovement));
    }
    // One candidate per hybrid group and per duplicated
    // stat template, scored by its best line.
    let mut explicit: Vec<(f64, usize)> = Vec::new();
    for (i, m) in item.modifiers.iter().enumerate() {
        if competing_mod(item, m) {
            explicit.push((mod_score(item, m), i));
        }
    }
    let mut seen_groups: Vec<u32> = Vec::new();
    let mut seen_templates: Vec<String> = Vec::new();
    let mut ranked = explicit.clone();
    ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let mut keep: Vec<usize> = Vec::new();
    for (_, i) in ranked {
        let m = &item.modifiers[i];
        if m.group != 0 && seen_groups.contains(&m.group) { continue; }
        let template = crate::stats::normalize_template(&m.name);
        if seen_templates.contains(&template) { continue; }
        if m.group != 0 { seen_groups.push(m.group); }
        seen_templates.push(template);
        keep.push(i);
    }
    for (score, i) in explicit {
        if keep.contains(&i) {
            // Hybrid group score: best line, a quarter
            // point per extra competing component, and
            // companion penalties the best line hides
            // (Radiance Accuracy must carry Light Radius).
            let group = item.modifiers[i].group;
            let mut group_score = score;
            if group != 0 {
                for (j, m) in item.modifiers.iter().enumerate() {
                    if j == i || m.group != group { continue; }
                    if competing_mod(item, m) {
                        group_score += 0.25;
                    }
                    let n = m.name.to_lowercase();
                    if n.contains("light radius") { group_score -= 4.0; }
                    if n.contains("leech") && n.contains("mana") {
                        group_score -= 2.0;
                    }
                    if n.contains("per enemy") { group_score -= 2.0; }
                    if n.contains("life regeneration per second") {
                        group_score -= 2.0;
                    }
                }
            }
            candidates.push((group_score, Candidate::Explicit(i)));
        }
    }

    let mut eligible: Vec<(f64, Candidate)> = candidates.into_iter()
        .filter(|(s, _)| *s >= MIN_SCORE).collect();
    if eligible.is_empty() {
        // Nothing reaches the cut: starting pseudos stay
        // checked, mods stay off.
        return;
    }
    eligible.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let selected: Vec<Candidate> = eligible.iter()
        .take(MAX_CHECKED).map(|(_, c)| *c).collect();

    item.pseudo_resistance_enabled =
        selected.contains(&Candidate::PseudoResistance);
    item.pseudo_chaos_enabled =
        selected.contains(&Candidate::PseudoChaos);
    item.pseudo_life_enabled =
        selected.contains(&Candidate::PseudoLife);
    item.pseudo_movement_enabled =
        selected.contains(&Candidate::PseudoMovement);
    for candidate in selected {
        if let Candidate::Explicit(i) = candidate {
            let template = crate::stats::normalize_template(
                &item.modifiers[i].name);
            let group = item.modifiers[i].group;
            let competing: Vec<usize> = item.modifiers.iter()
                .enumerate()
                .filter(|(_, m)| {
                    // Hybrid object: winning candidate enables
                    // every searchable line of its group, not
                    // only the best template. Fixed and
                    // no-number companions still enter by
                    // presence. Rune, socketable, grants and
                    // allocates never ride along.
                    let same_group = group != 0 && m.group == group
                        && m.socketable.is_none()
                        && !m.all_origins().contains(&Origin::Rune)
                        && !m.name.starts_with("Allocates ")
                        && !m.name.starts_with("Grants ")
            && !m.name.contains("Maximum Quality");
                    same_group || (competing_mod(item, m)
                        && crate::stats::normalize_template(&m.name)
                            == template)
                })
                .map(|(j, _)| j).collect();
            for j in competing {
                item.modifiers[j].enabled = true;
                // Adds X to Y searches the average hit.
                item.modifiers[j].min =
                    if item.modifiers[j].name.starts_with("Adds ") {
                        let nums: Vec<f64> = item.modifiers[j].name
                            .split_whitespace()
                            .filter_map(|w| w.parse::<f64>().ok())
                            .collect();
                        if nums.len() >= 2 {
                            Some((nums[0] + nums[1]) / 2.0)
                        } else { item.modifiers[j].value }
                    } else { item.modifiers[j].value };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{apply_entry_filter_defaults, parse_item};

    fn entry(text: &str) -> Item {
        let mut it = parse_item(text);
        apply_entry_filter_defaults(&mut it);
        it
    }
    fn checked(item: &Item) -> Vec<&str> {
        item.modifiers.iter().filter(|m| m.enabled)
            .map(|m| m.name.as_str()).collect()
    }
    fn pseudos(item: &Item) -> Vec<&str> {
        let mut out = Vec::new();
        if item.pseudo_resistance_enabled { out.push("ele"); }
        if item.pseudo_chaos_enabled { out.push("chaos"); }
        if item.pseudo_life_enabled { out.push("life"); }
        if item.pseudo_movement_enabled { out.push("movement"); }
        if item.pseudo_mana_enabled { out.push("mana"); }
        if item.pseudo_es_enabled { out.push("es"); }
        out
    }

    // Leonardo 2026-12-26: ten items, same entry set in
    // both apps. Fixtures carry the advanced-description
    // header tags the score reads.
    const F01: &str = "Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 80\n--------\n{ Rune Modifier }\n+1 to Level of all Spell Skills (rune)\n{ Prefix Modifier (Tier: 1) — Gem, Chaos, Caster }\n+5(5-5) to Level of all Chaos Spell Skills\n{ Prefix Modifier (Tier: 3) — Damage, Caster }\n74(64-76)% more Spell Damage\n{ Desecrated Prefix Modifier (Tier: 1) — Damage, Chaos }\nGain 49(42-50)% of Damage as Extra Chaos Damage\n{ Fractured Suffix Modifier (Tier: 4) — Life }\nGain 38(30-40) Life per enemy killed\n{ Suffix Modifier (Tier: 2) — Mana }\nGain 30(25-32) Mana per enemy killed\n{ Essence Prefix Modifier (Tier: 1) — Damage, Elemental, Cold }\nGain 11(10-12)% of Elemental Damage as Extra Cold Damage\n{ Essence Suffix Modifier (Tier: 1) — Caster, Speed }\n43(38-44)% increased Cast Speed";
    const F02: &str = "Item Class: Gloves\nRarity: Rare\nEagle Grasp\nSirenscale Gloves\n--------\nEnergy Shield: 105 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Energy Shield }\n95(90-100)% increased Energy Shield\n{ Prefix Modifier (Tier: 3) — Energy Shield }\n+20(15-25) to maximum Energy Shield\n{ Suffix Modifier (Tier: 1) — Critical }\n34(30-36)% increased Critical Hit Chance\n{ Suffix Modifier (Tier: 1) — Rarity }\n16(14-18)% increased Rarity of Items found\n{ Suffix Modifier (Tier: 2) — Elemental, Fire, Resistance }\n+30(26-32)% to Fire Resistance";
    const F03: &str = "Item Class: Rings\nRarity: Rare\nBehemoth Gyre\nMnemonic Ring\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Chaos }\n36(33-40)% increased Chaos Damage\n{ Prefix Modifier (Tier: 1) — Mana }\n+207(180-220) to maximum Mana\n{ Suffix Modifier (Tier: 1) — Caster, Speed }\n18(17-20)% increased Cast Speed\n{ Suffix Modifier (Tier: 1) — Elemental, Fire, Resistance }\n+40(36-42)% to Fire Resistance\n{ Suffix Modifier (Tier: 2) — Elemental, Cold, Resistance }\n+28(24-30)% to Cold Resistance\n{ Suffix Modifier (Tier: 5) }\n15% increased Light Radius";
    const F04: &str = "Item Class: Boots\nRarity: Rare\nBeast Span\nEvasion Boots\n--------\nEvasion Rating: 180 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Life }\n+120(100-130) to maximum Life\n{ Prefix Modifier (Tier: 2) — Evasion }\n+60(50-70) to Evasion Rating\n{ Suffix Modifier (Tier: 1) — Speed }\n35(30-35)% increased Movement Speed\n{ Suffix Modifier (Tier: 1) — Chaos, Resistance }\n+32(28-35)% to Chaos Resistance\n{ Suffix Modifier (Tier: 2) — Elemental, Fire, Resistance }\n+30(24-32)% to Fire Resistance\n{ Suffix Modifier (Tier: 3) — Attribute }\n+18(15-20) to Dexterity";
    const F05: &str = "Item Class: Amulets\nRarity: Rare\nWoe Beads\nGold Amulet\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Gem, Caster }\n+3(2-3) to Level of all Spell Skills\n{ Prefix Modifier (Tier: 4) — Energy Shield }\n29(27-32)% increased maximum Energy Shield\n{ Suffix Modifier (Tier: 1) — Rarity }\n19(16-20)% increased Rarity of Items found\n{ Suffix Modifier (Tier: 1) — Elemental, Lightning, Resistance }\n+37(33-40)% to Lightning Resistance\n{ Desecrated Suffix Modifier (Tier: 1) — Energy Shield }\n46(40-50)% increased Energy Shield from Equipped Body Armour";
    const F06: &str = "Item Class: Bows\nRarity: Rare\nDoom Song\nGemini Bow\n--------\nPhysical Damage: 80-160 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.30\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 2) — Damage, Physical, Attack }\n90(80-100)% increased Physical Damage\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Cold, Attack }\nGain 40(35-45)% of Damage as Extra Cold Damage\n{ Suffix Modifier (Tier: 1) — Critical, Attack }\n+35(30-38)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) — Attack }\n+400(350-450) to Accuracy Rating\n{ Suffix Modifier (Tier: 1) — Attribute }\n+32(31-33) to Dexterity";
    const F07: &str = "Item Class: Body Armours\nRarity: Rare\nApocalypse Suit\nVile Robe\n--------\nEnergy Shield: 700 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Energy Shield }\n+90(80-100) to maximum Energy Shield\n{ Prefix Modifier (Tier: 1) — Spirit }\n+55(45-60) to Spirit\n{ Suffix Modifier (Tier: 1) — Chaos, Resistance }\n+32(28-35)% to Chaos Resistance\n{ Suffix Modifier (Tier: 1) — Elemental, Cold, Resistance }\n+40(36-42)% to Cold Resistance\n{ Suffix Modifier (Tier: 2) — Attribute }\n+25(21-27) to Intelligence";
    const F08: &str = "Item Class: Helmets\nRarity: Rare\nDire Crown\nCryptic Helm\n--------\nArmour: 400 (augmented)\nEvasion Rating: 364 (augmented)\n--------\nRequires: Level 70, 54 Str, 54 Dex\n--------\nSockets: S\n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Aggressor's\" (Tier: 2) — Life, Armour, Evasion }\n33(33-38)% increased Armour and Evasion\n{ Prefix Modifier \"Hero's\" (Tier: 2) — Armour, Evasion }\n80(80-91)% increased Armour and Evasion\n{ Prefix Modifier \"Stalwart\" (Tier: 2) — Life }\n+39(33-41) to maximum Life\n{ Suffix Modifier \"of Archaeology\" (Tier: 1) — Rarity }\n17(15-18)% increased Rarity of Items found\n{ Suffix Modifier \"of Magma\" (Tier: 2) — Elemental, Fire, Resistance }\n+40(36-40)% to Fire Resistance";
    const F09: &str = "Item Class: Belts\nRarity: Rare\nVictory Tether\nUtility Belt\n--------\nItem Level: 80\n--------\n{ Implicit Modifier — Charm }\nHas 2 Charm Slots (implicit)\n{ Prefix Modifier (Tier: 1) — Life }\n+150(130-160) to maximum Life\n{ Suffix Modifier (Tier: 1) — Rarity }\n18(16-20)% increased Rarity of Items found\n{ Suffix Modifier (Tier: 1) — Elemental, Fire, Resistance }\n+40(36-42)% to Fire Resistance\n{ Suffix Modifier (Tier: 2) — Damage, Caster }\n25(20-30)% increased Spell Damage during any Flask Effect";
    const F10: &str = "Item Class: Jewels\nRarity: Rare\nOblivion Essence\nSapphire\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Chaos }\n18(15-20)% increased Chaos Damage\n{ Prefix Modifier (Tier: 1) — Energy Shield }\n12(10-14)% increased maximum Energy Shield\n{ Suffix Modifier (Tier: 1) — Critical }\n+15(12-16)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) }\n15% increased Light Radius";

    const F11: &str = "Item Class: Wands\nRarity: Rare\nFate Spire\nVolatile Wand\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Gem, Chaos, Caster }\n+4(4-4) to Level of all Chaos Spell Skills\n{ Prefix Modifier (Tier: 1) — Damage, Chaos }\n45(40-50)% increased Chaos Damage\n{ Suffix Modifier (Tier: 1) — Caster, Speed }\n28(25-30)% increased Cast Speed\n{ Suffix Modifier (Tier: 1) — Critical }\n+32(30-36)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 2) — Mana }\n+80(70-90) to maximum Mana";
    const F12: &str = "Item Class: Sceptres\nRarity: Rare\nRune Call\nShrine Sceptre\n--------\nSpirit: 120 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Spirit }\n+45(40-50) to Spirit\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Fire }\n40(35-45)% increased Fire Damage\n{ Suffix Modifier (Tier: 1) — Caster, Speed }\n24(22-27)% increased Cast Speed\n{ Suffix Modifier (Tier: 1) — Elemental, Fire, Resistance }\n+38(36-42)% to Fire Resistance";
    const F13: &str = "Item Class: Daggers\nRarity: Rare\nMiracle Fang\nVile Dagger\n--------\nPhysical Damage: 40-90 (augmented)\nElemental Damage: 30-70 (augmented)\nCritical Hit Chance: 8.50%\nAttacks per Second: 1.60\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Fire, Attack }\nAdds 30(25-35) to 70(60-80) Fire Damage\n{ Prefix Modifier (Tier: 1) — Damage, Physical, Attack }\n80(70-90)% increased Physical Damage\n{ Suffix Modifier (Tier: 1) — Critical, Attack }\n+35(30-38)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) — Attack, Speed }\n22(20-25)% increased Attack Speed";
    const F14: &str = "Item Class: Shields\nRarity: Rare\nEagle Barrier\nTower Shield\n--------\nArmour: 500 (augmented)\nBlock chance: 26%\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Armour }\n90(80-100)% increased Armour\n{ Prefix Modifier (Tier: 1) — Life }\n+120(100-130) to maximum Life\n{ Suffix Modifier (Tier: 1) — Elemental, Lightning, Resistance }\n+40(36-42)% to Lightning Resistance\n{ Suffix Modifier (Tier: 1) — Chaos, Resistance }\n+30(28-35)% to Chaos Resistance";
    const F15: &str = "Item Class: Foci\nRarity: Rare\nStorm Eye\nCrystal Focus\n--------\nEnergy Shield: 180 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Energy Shield }\n+70(60-80) to maximum Energy Shield\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Lightning }\n42(38-48)% increased Lightning Damage\n{ Suffix Modifier (Tier: 1) — Caster, Speed }\n26(23-28)% increased Cast Speed\n{ Suffix Modifier (Tier: 1) — Critical }\n+30(28-34)% to Critical Damage Bonus";
    const F16: &str = "Item Class: Quivers\nRarity: Rare\nHavoc Shaft\nBroadhead Quiver\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Physical, Attack }\nAdds 12(10-15) to 28(24-32) Physical Damage\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Cold, Attack }\nGain 30(25-35)% of Damage as Extra Cold Damage\n{ Suffix Modifier (Tier: 1) — Critical, Attack }\n+32(30-36)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) — Attack, Speed }\n18(16-20)% increased Attack Speed";
    const F17: &str = "Item Class: Crossbows\nRarity: Rare\nDoom Bolt\nSiege Crossbow\n--------\nPhysical Damage: 120-260 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.40\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Physical, Attack }\n110(100-120)% increased Physical Damage\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Lightning, Attack }\nAdds 20(15-25) to 90(80-100) Lightning Damage\n{ Suffix Modifier (Tier: 1) — Attack, Speed }\n20(18-23)% increased Attack Speed\n{ Suffix Modifier (Tier: 1) — Critical, Attack }\n+30(28-34)% to Critical Damage Bonus";
    const F18: &str = "Item Class: Quarterstaves\nRarity: Rare\nGale Song\nSlicing Quarterstaff\n--------\nPhysical Damage: 90-200 (augmented)\nCritical Hit Chance: 6.00%\nAttacks per Second: 1.50\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Physical, Attack }\n100(90-110)% increased Physical Damage\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Cold, Attack }\nGain 35(30-40)% of Damage as Extra Cold Damage\n{ Suffix Modifier (Tier: 1) — Attack, Speed }\n24(22-27)% increased Attack Speed\n{ Suffix Modifier (Tier: 1) — Critical, Attack }\n+34(30-38)% to Critical Damage Bonus";
    const F19: &str = "Item Class: One Hand Maces\nRarity: Rare\nRage Maul\nWar Mace\n--------\nPhysical Damage: 70-150 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.30\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Physical, Attack }\n95(85-105)% increased Physical Damage\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Fire, Attack }\nAdds 25(20-30) to 65(55-75) Fire Damage\n{ Suffix Modifier (Tier: 1) — Attack, Speed }\n20(18-23)% increased Attack Speed\n{ Suffix Modifier (Tier: 2) — Attribute }\n+25(21-27) to Strength";
    const F20: &str = "Item Class: Spears\nRarity: Rare\nStorm Pike\nWar Spear\n--------\nPhysical Damage: 80-170 (augmented)\nCritical Hit Chance: 6.50%\nAttacks per Second: 1.60\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Physical, Attack }\n105(95-115)% increased Physical Damage\n{ Prefix Modifier (Tier: 1) — Damage, Elemental, Lightning, Attack }\nGain 38(33-43)% of Damage as Extra Lightning Damage\n{ Suffix Modifier (Tier: 1) — Critical, Attack }\n+36(32-40)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) — Attack, Speed }\n22(20-25)% increased Attack Speed";

    #[test]
    fn brood_song_real_ladder_and_hybrid_group() {
        // Leonardo photo 2026-12-31: Gain 46 Extra Chaos
        // enters, +1 Elemental Infusions (T2 of 2) leaves,
        // Transcendent Gain Cold plus Cast Speed check
        // together as one hybrid candidate.
        let it = entry("Item Class: Staves\nRarity: Rare\nBrood Song\nChiming Staff\n--------\nItem Level: 81\n--------\n{ Fractured Prefix Modifier (Tier: 1) — Damage, Caster }\n90(88-100)% more Spell Damage (fractured)\n{ Prefix Modifier (Tier: 1) — Gem, Chaos, Caster }\n+5(5-5) to Level of all Chaos Spell Skills\n{ Desecrated Prefix Modifier (Tier: 1) — Damage, Chaos }\nGain 46(42-50)% of Damage as Extra Chaos Damage (desecrated)\n{ Suffix Modifier (Tier: 2) }\n36(30-40)% increased Decay inflicted\n{ Suffix Modifier (Tier: 2) }\n+1 to Maximum number of Elemental Infusions\n{ Crafted Suffix Modifier (Tier: 1) — Damage, Elemental, Cold, Caster, Speed }\nGain 11(11-16)% of Elemental Damage as Extra Cold Damage\n46(39-47)% increased Cast Speed (crafted)");
        let on = checked(&it);
        assert!(on.iter().any(|n| n.contains("Extra Chaos")), "{on:?}");
        assert!(!on.iter().any(|n| n.contains("Elemental Infusions")), "{on:?}");
        assert!(on.iter().any(|n| n.contains("Extra Cold")), "{on:?}");
        assert!(on.iter().any(|n| n.contains("Cast Speed")), "{on:?}");
        let hybrid: Vec<_> = it.modifiers.iter()
            .filter(|m| m.name.contains("Extra Cold")
                || m.name.contains("Cast Speed")).collect();
        assert_eq!(hybrid.len(), 2);
        assert_ne!(hybrid[0].group, 0);
        assert_eq!(hybrid[0].group, hybrid[1].group);
        assert!(hybrid.iter().all(|m| !m.has_origin(&Origin::Essence)),
            "alloy is Crafted, never essence per component: {hybrid:?}");
    }
    #[test]
    fn staff_ghoul_chant_matches_guia() {
        let it = entry(F01);
        assert_eq!(checked(&it).len(), 4, "{:?}", checked(&it));
        assert!(checked(&it).iter().any(|n| n.contains("Chaos Spell Skills")));
        assert!(checked(&it).iter().any(|n| n.contains("more Spell Damage")));
        assert!(checked(&it).iter().any(|n| n.contains("Extra Cold")));
        assert!(checked(&it).iter().any(|n| n.contains("Cast Speed")));
        assert!(!checked(&it).iter().any(|n| n.contains("Extra Chaos")));
        assert!(pseudos(&it).is_empty(), "{:?}", pseudos(&it));
    }
    #[test]
    fn gloves_eagle_grasp_matches_guia() {
        let it = entry(F02);
        assert_eq!(checked(&it).len(), 2, "{:?}", checked(&it));
        assert!(checked(&it).iter().any(|n| n.contains("Critical Hit Chance")));
        assert!(checked(&it).iter().any(|n| n.contains("Rarity")));
        assert!(!checked(&it).iter().any(|n| n.contains("increased Energy Shield")));
        assert_eq!(pseudos(&it), ["ele"]);
        assert_eq!(it.pseudo_resistance_min, Some(30.0));
        let es = it.property_filters.iter().find(|p| p.key == "es").unwrap();
        assert!(es.enabled && es.min == Some(126.0), "{es:?}");
    }
    #[test]
    fn ring_matches_guia() {
        let it = entry(F03);
        assert_eq!(checked(&it).len(), 1, "{:?}", checked(&it));
        assert!(checked(&it)[0].contains("Chaos Damage"));
        assert_eq!(pseudos(&it), ["ele"]);
        assert_eq!(it.pseudo_resistance_min, Some(68.0));
    }
    #[test]
    fn boots_match_guia() {
        let it = entry(F04);
        assert!(checked(&it).is_empty(), "{:?}", checked(&it));
        assert_eq!(pseudos(&it), ["ele", "chaos", "life", "movement"]);
        assert_eq!(it.pseudo_chaos_min, Some(32.0));
        assert_eq!(it.pseudo_movement_min, Some(35.0));
        assert_eq!(it.pseudo_life_min, Some(120.0));
        let ev = it.property_filters.iter().find(|p| p.key == "ev").unwrap();
        assert!(ev.enabled && ev.min == Some(216.0), "{ev:?}");
    }
    #[test]
    fn amulet_matches_guia() {
        let it = entry(F05);
        assert_eq!(checked(&it).len(), 3, "{:?}", checked(&it));
        assert!(checked(&it).iter().any(|n| n.contains("Spell Skills")));
        assert!(checked(&it).iter().any(|n| n.contains("Rarity")));
        assert!(checked(&it).iter().any(|n| n.contains("from Equipped")));
        assert_eq!(pseudos(&it), ["ele"]);
    }
    #[test]
    fn bow_matches_guia() {
        let it = entry(F06);
        assert_eq!(checked(&it).len(), 3, "{:?}", checked(&it));
        assert!(checked(&it).iter().any(|n| n.contains("Extra Cold")));
        assert!(checked(&it).iter().any(|n| n.contains("Critical Damage")));
        assert!(checked(&it).iter().any(|n| n.contains("Accuracy")));
        let pdps = it.property_filters.iter().find(|p| p.key == "pdps").unwrap();
        assert!(pdps.enabled && pdps.min == Some(187.2), "{pdps:?}");
    }
    #[test]
    fn body_matches_guia() {
        let it = entry(F07);
        assert_eq!(checked(&it).len(), 1, "{:?}", checked(&it));
        assert!(checked(&it)[0].contains("Spirit"));
        assert_eq!(pseudos(&it), ["ele", "chaos"]);
        let es = it.property_filters.iter().find(|p| p.key == "es").unwrap();
        assert!(es.enabled && es.min == Some(840.0), "{es:?}");
    }
    #[test]
    fn helmet_matches_guia() {
        let it = entry(F08);
        assert_eq!(checked(&it).len(), 1, "{:?}", checked(&it));
        assert!(checked(&it)[0].contains("Rarity"));
        assert_eq!(pseudos(&it), ["ele", "life"]);
        let ar = it.property_filters.iter().find(|p| p.key == "ar").unwrap();
        let ev = it.property_filters.iter().find(|p| p.key == "ev").unwrap();
        assert!(ar.enabled && ar.min == Some(480.0), "{ar:?}");
        assert!(ev.enabled && ev.min == Some(436.8), "{ev:?}");
    }
    #[test]
    fn belt_matches_guia() {
        let it = entry(F09);
        assert_eq!(checked(&it).len(), 1, "{:?}", checked(&it));
        assert!(checked(&it)[0].contains("Rarity"));
        assert_eq!(pseudos(&it), ["ele", "life"]);
    }
    #[test]
    fn jewel_matches_guia() {
        let it = entry(F10);
        assert_eq!(checked(&it).len(), 2, "{:?}", checked(&it));
        assert!(checked(&it).iter().any(|n| n.contains("Chaos Damage")));
        assert!(checked(&it).iter().any(|n| n.contains("Critical Damage")));
        assert!(pseudos(&it).is_empty(), "{:?}", pseudos(&it));
    }

    // Leonardo 2026-12-26, second ten: wand, sceptre,
    // dagger, shield, focus, quiver, crossbow,
    // quarterstaff, mace and spear, same entry set.
    #[test]
    fn second_ten_match_guia() {
        let wand = entry(F11);
        assert_eq!(checked(&wand).len(), 4, "{:?}", checked(&wand));
        let sceptre = entry(F12);
        assert_eq!(checked(&sceptre).len(), 1, "{:?}", checked(&sceptre));
        assert!(checked(&sceptre)[0].contains("Fire Damage"));
        assert_eq!(pseudos(&sceptre), ["ele"]);
        let spirit = sceptre.property_filters.iter()
            .find(|p| p.key == "spirit").unwrap();
        assert!(spirit.enabled && spirit.min == Some(120.0), "{spirit:?}");
        let dagger = entry(F13);
        assert_eq!(checked(&dagger).len(), 1, "{:?}", checked(&dagger));
        assert!(checked(&dagger)[0].contains("Critical Damage"));
        let edps = dagger.property_filters.iter()
            .find(|p| p.key == "edps").unwrap();
        assert!(edps.elemental_any, "entry Any, no NOT group");
        let shield = entry(F14);
        assert!(checked(&shield).is_empty(), "{:?}", checked(&shield));
        assert_eq!(pseudos(&shield), ["ele", "chaos", "life"]);
        let block = shield.property_filters.iter()
            .find(|p| p.key == "block").unwrap();
        assert!(!block.enabled, "block starts unchecked");
        let focus = entry(F15);
        assert_eq!(checked(&focus).len(), 3, "{:?}", checked(&focus));
        let quiver = entry(F16);
        assert_eq!(checked(&quiver).len(), 4, "{:?}", checked(&quiver));
        let flat = quiver.modifiers.iter()
            .find(|m| m.name.starts_with("Adds ")).unwrap();
        assert_eq!(flat.min, Some(20.0), "Adds min is the average hit");
        let crossbow = entry(F17);
        assert_eq!(checked(&crossbow).len(), 1, "{:?}", checked(&crossbow));
        assert!(checked(&crossbow)[0].contains("Critical Damage"));
        let quarter = entry(F18);
        assert_eq!(checked(&quarter).len(), 2, "{:?}", checked(&quarter));
        assert!(checked(&quarter).iter().any(|n| n.contains("Extra Cold")));
        assert!(checked(&quarter).iter().any(|n| n.contains("Critical Damage")));
        let pdps = quarter.property_filters.iter()
            .find(|p| p.key == "pdps").unwrap();
        assert!(pdps.enabled && pdps.min == Some(261.0), "{pdps:?}");
        assert_eq!(crate::trade::category_trade_id("Quarterstaves"),
            Some("weapon.warstaff"));
        let mace = entry(F19);
        assert!(checked(&mace).is_empty(), "{:?}", checked(&mace));
        let spear = entry(F20);
        assert_eq!(checked(&spear).len(), 2, "{:?}", checked(&spear));
    }
}
#[cfg(test)]
mod suite_entry_tests {
    use crate::parser::{apply_entry_filter_defaults, parse_item};
    #[test]
    fn full_suite_entry_defaults() {
        // Quiver defence property checked at shown value.
        let mut q = parse_item("Item Class: Quivers\nRarity: Rare\nTest\nPrimal Arrow Quiver\n--------\nEnergy Shield: 180\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) — Damage, Bow }\nAdds 12(10-16) to 24(20-30) Physical Damage to Attacks");
        apply_entry_filter_defaults(&mut q);
        let es = q.property_filters.iter().find(|p| p.key == "es").unwrap();
        assert!(es.enabled && es.min == Some(180.0), "{es:?}");
        // Magic charm checks its best explicit mod, never
        // the implicit the exact base already carries.
        let mut c = parse_item("Item Class: Charms\nRarity: Magic\nMistbound Thawing Charm\n--------\nItem Level: 60\n--------\n{ Implicit Modifier }\nUsed when you become Frozen\n{ Prefix Modifier \"Mistbound\" (Tier: 3) — Charm, Mana }\nRecover 50(45-65) Mana when Used");
        apply_entry_filter_defaults(&mut c);
        let on: Vec<&str> = c.modifiers.iter().filter(|m| m.enabled)
            .map(|m| m.name.as_str()).collect();
        assert_eq!(on, ["Recover 50 Mana when Used"], "{:?}", c.modifiers);
        // Ritual tablet: uses + pack + tribute, rarity out.
        let mut t = parse_item("Item Class: Tablets\nRarity: Rare\nTest\nRitual Tablet\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nAdds Ritual Altars to a Map\n10 uses remaining\n{ Prefix Modifier (Tier: 1) — Map }\n10(8-12)% increased Rarity of Items found in Map\n{ Prefix Modifier (Tier: 1) — Map }\n7(5-9)% increased Pack Size in Map\n{ Suffix Modifier (Tier: 1) — Map }\nDeferring Favours at Ritual Altars in Map costs 27(20-30)% reduced Tribute\n{ Suffix Modifier (Tier: 1) — Map }\nRerolling Favours at Ritual Altars in Map costs 30(20-30)% reduced Tribute");
        apply_entry_filter_defaults(&mut t);
        let on: Vec<&str> = t.modifiers.iter().filter(|m| m.enabled)
            .map(|m| m.name.as_str()).collect();
        assert_eq!(on.len(), 3, "{on:?}");
        assert!(!on.iter().any(|n| n.contains("Rarity")), "{on:?}");
    }
}
