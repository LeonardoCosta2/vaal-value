//! Mod value score for entry defaults (Leonardo 2026-12-26).
//!
//! A rare item's price is carried by a small core of mods the
//! buyer actually pays for. Checking every strong-looking roll
//! ANDs noise into the search and prices the item against a
//! narrow, cheaper comparable set; checking nothing prices it
//! against generic junk. The score below ranks each modifier
//! by item class, mod family, tier and roll quality, then the
//! entry defaults check only the core: at most four additions
//! beside the pseudo resistance/Life and property rows, each
//! scoring at least 60 and within 55 points of the best mod.
//!
//! Origin matters because of how the stat searches: fractured
//! and desecrated rolls search their explicit equivalent, so
//! they stay comparable with a small penalty. Essence and
//! crafted rolls search the crafted family and are craftable
//! on demand, so they are heavily penalized and only enter
//! when they are the item's defining mod. Runes never enter.
//! This is our own scoring, written from the comparable-set
//! behaviour above; no third-party code or tables.

use crate::parser::{
    is_local_defence_increased, is_property_component, Item, Modifier,
    Origin,
};
use crate::stats::{
    is_attribute, is_elemental_resistance, is_flat_life, is_flat_mana,
    is_increased_max_es, pseudo_attribute, pseudo_es, pseudo_life,
    pseudo_mana, pseudo_resistance_for,
};

const CASTER_WEAPONS: &[&str] = &["Staves", "Wands", "Sceptres"];
const MARTIAL_WEAPONS: &[&str] = &[
    "Bows", "Crossbows", "Spears", "Flails", "Daggers", "Rune Daggers",
    "Claws", "Talismans", "Traps", "Quarterstaves", "Warstaves",
    "One Hand Axes", "One Hand Maces", "One Hand Swords",
    "Two Hand Axes", "Two Hand Maces", "Two Hand Swords",
];
const JEWELLERY: &[&str] = &["Rings", "Amulets", "Belts"];
const ARMOUR: &[&str] = &[
    "Helmets", "Body Armours", "Gloves", "Boots", "Shields",
    "Tower Shields", "Crest Shields", "Targes", "Bucklers", "Foci",
    "Quivers",
];

fn class_in(item: &Item, classes: &[&str]) -> bool {
    classes.contains(&item.item_class.as_str())
}

/// Classes the score understands. Anything else (currency,
/// waystones, tablets, gems, wombgifts) keeps its own entry
/// behaviour and never gets scored mods checked.
pub fn scored_class(item: &Item) -> bool {
    class_in(item, CASTER_WEAPONS) || class_in(item, MARTIAL_WEAPONS)
        || class_in(item, JEWELLERY) || class_in(item, ARMOUR)
        || matches!(item.item_class.as_str(),
            "Jewels" | "Flasks" | "Charms")
}

/// Base value of a mod family for this item class, before
/// tier, roll and origin adjustments. `None` means the line
/// never enters the entry search on its own: runes, granted
/// skills, anointments and description lines.
fn base_score(item: &Item, m: &Modifier) -> Option<i32> {
    let n = m.name.to_lowercase();
    let v = m.value.unwrap_or(0.0);
    if m.value.is_none()
        || m.has_origin(&Origin::Rune)
        || m.has_origin(&Origin::GrantsSkill)
        || m.has_origin(&Origin::Unknown)
        || n.starts_with("allocates ")
        || n.starts_with("grants ")
    {
        return None;
    }
    let caster = class_in(item, CASTER_WEAPONS);
    let martial = class_in(item, MARTIAL_WEAPONS);
    let jewellery = class_in(item, JEWELLERY);
    let armour = class_in(item, ARMOUR);
    let flask_charm = matches!(item.item_class.as_str(), "Flasks" | "Charms");

    // Base-identity implicits a buyer pays for before any roll.
    if n.contains("modifier allowed") || n.contains("modifiers allowed") {
        return Some(95);
    }
    if n.contains("charm slot") || n.contains("flask slot") {
        return Some(90);
    }
    if n.contains("maximum quality") {
        return Some(85);
    }
    // Skill levels are the price of caster weapons, amulets
    // and minion gear: +5 is a different item from +1.
    if n.contains("to level of") && (n.contains("skill") || n.contains("gem")) {
        return Some(75 + (v as i32 * 7).min(35));
    }
    if n.contains("more") && n.contains("damage") {
        return Some(90);
    }
    if n.contains("gain") && n.contains("as extra") && n.contains("damage") {
        return Some(85);
    }
    if n.contains("movement speed") {
        let mut s = if item.item_class == "Boots" { 95 } else { 80 };
        if v >= 35.0 { s += 10; } else if v >= 30.0 { s += 5; }
        else if v < 20.0 { s -= 15; }
        return Some(s);
    }
    if n.contains("additional projectile") || n.contains("pierce")
        || n.contains("chain") && n.contains("additional")
    {
        return Some(75);
    }
    // Weak or situational families never carry the price.
    if n.contains("light radius") || n.contains("thorns")
        || n.contains("stun threshold")
        || n.contains("reduced attribute requirements")
    {
        return Some(0);
    }
    if n.contains("per enemy killed") || n.contains("per enemy hit")
        || n.contains("leech") || n.contains("on kill")
        || n.contains("chance for remnants")
    {
        return Some(20);
    }
    if n.contains("to spirit") || n.contains("increased spirit") {
        return Some(80);
    }
    if n.contains("rarity of items") {
        // Rarity is a core roll on every slot that rolls it,
        // gloves included (Eagle Grasp T1 16% rarity beside
        // T1 crit and T1 increased ES): magic-find buyers
        // pay for it on armour exactly like on jewellery.
        let mut s = if jewellery { 65 }
            else if armour { 62 } else { 35 };
        if v >= 20.0 { s += 5; }
        return Some(s);
    }
    if matches!(item.item_class.as_str(),
            "Gloves" | "Helmets" | "Boots")
        && is_local_defence_increased(m)
    {
        // T1 local increased defence beside the property
        // total on small armour slots: the total alone
        // prices against any base that reaches it, the
        // increased roll is the tier the buyer compares.
        // Body and shield totals are already strict, and
        // their duplicated increased lines stay components.
        return Some(62);
    }
    if n.contains("cast speed") {
        let mut s = if caster || jewellery || armour { 70 } else { 45 };
        if v >= 35.0 { s += 5; }
        return Some(s);
    }
    if n.contains("attack speed") {
        // Weapon-local attack speed hides behind the DPS rows;
        // gloves, jewellery and quivers sell on it directly.
        return Some(if armour || jewellery { 70 } else { 45 });
    }
    if n.contains("critical damage bonus")
        || n.contains("critical strike multiplier")
        || n.contains("critical damage")
    {
        return Some(75);
    }
    if n.contains("critical hit chance")
        || n.contains("critical strike chance")
    {
        return Some(65);
    }
    if n.contains("chaos resistance") {
        let mut s = 70;
        if v >= 30.0 { s += 5; } else if v < 15.0 { s -= 10; }
        return Some(s);
    }
    if n.contains("maximum") && n.contains("resistance") {
        return Some(55);
    }
    if n.contains("to maximum mana") {
        return Some(if jewellery { 65 }
            else if armour { 55 } else { 35 });
    }
    if n.contains("increased maximum mana") {
        return Some(if jewellery { 65 } else { 55 });
    }
    if n.contains("increased maximum life") {
        return Some(65);
    }
    if n.contains("increased maximum energy shield") {
        return Some(if item.item_class == "Amulets" { 65 } else { 55 });
    }
    if n.contains("mana regeneration") {
        return Some(if jewellery || caster { 60 } else { 45 });
    }
    if n.contains("life regeneration") {
        return Some(35);
    }
    if n.contains("energy shield recharge") {
        return Some(40);
    }
    if n.contains("to strength") || n.contains("to dexterity")
        || n.contains("to intelligence") || n.contains("to all attributes")
        || n.contains("and strength") || n.contains("and dexterity")
        || n.contains("and intelligence")
    {
        return Some(if item.item_class == "Amulets" { 35 } else { 25 });
    }
    if n.contains("accuracy rating") {
        return Some(25);
    }
    if flask_charm && (n.contains("charges") || n.contains("duration")
        || n.contains("effect") || n.contains("recovery")
        || n.contains("uses"))
    {
        return Some(60);
    }
    // Damage families. Added flat damage to attacks/spells on
    // jewellery and gloves is a core roll; weapon-local flat
    // damage hides behind the DPS property rows.
    if n.starts_with("adds ") && (n.contains("to attacks")
        || n.contains("to spells"))
    {
        return Some(70);
    }
    if n.contains("spell damage") {
        return Some(if caster || jewellery || armour { 70 } else { 50 });
    }
    if n.contains("minion") && (n.contains("damage") || n.contains("life")) {
        return Some(65);
    }
    if n.contains("aura") || n.contains("presence") {
        return Some(60);
    }
    if n.contains("projectile damage") || n.contains("area damage")
        || n.contains("damage with") || n.contains("attack damage")
    {
        return Some(if martial || jewellery || armour { 65 } else { 50 });
    }
    if n.contains("increased") && n.contains("damage") {
        // Elemental/chaos/physical increased damage: the core
        // prefix of caster weapons and damage jewellery.
        return Some(if caster || jewellery || martial { 65 } else { 50 });
    }
    if n.contains("cooldown recovery") {
        return Some(55);
    }
    if n.contains("curse") && (n.contains("magnitude")
        || n.contains("effect") || n.contains("duration"))
    {
        return Some(55);
    }
    if n.contains("withered magnitude") {
        return Some(45);
    }
    if n.contains("deflection") || n.contains("suppression")
        || n.contains("block chance")
    {
        return Some(50);
    }
    if n.contains("area of effect") || n.contains("skill effect duration") {
        return Some(50);
    }
    if n.contains("magnitude") || n.contains("chance to poison")
        || n.contains("chance to bleed") || n.contains("chance to ignite")
        || n.contains("chance to shock") || n.contains("chance to freeze")
        || n.contains("chance to chill")
    {
        return Some(45);
    }
    Some(30)
}

/// Full value score: family base, tier, roll position inside
/// its range, origin search behaviour and conditionality.
pub fn mod_value_score(item: &Item, m: &Modifier) -> Option<i32> {
    let mut score = base_score(item, m)?;
    score += match m.tier {
        Some(1) => 18,
        Some(2) => 12,
        Some(3) => 6,
        Some(4) => 0,
        Some(5) => -8,
        Some(_) => -16,
        None => 0,
    };
    if let (Some(v), Some((lo, hi))) = (m.value, m.range) {
        if hi > lo {
            let pos = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
            score += (pos * 10.0).round() as i32;
        }
    }
    let origins = m.all_origins();
    if origins.contains(&Origin::Essence)
        || origins.contains(&Origin::Crafted)
    {
        score -= 45;
    } else if origins.contains(&Origin::Breach) {
        score -= 25;
    } else if origins.contains(&Origin::Enchant) {
        score -= 15;
    } else if origins.contains(&Origin::Implicit) {
        // Base implicits are partly the base identity; the
        // special ones above already score high enough to
        // survive this. Resistance/life/mana implicits are
        // pseudo components and never reach here as explicit.
        score -= 15;
    } else if origins.iter().any(|o| matches!(o,
        Origin::Fractured | Origin::Forgemark | Origin::Bloodmark
        | Origin::Desecrated))
    {
        score -= 5;
    }
    if origins.contains(&Origin::Corrupted) {
        score -= 10;
    }
    let n = m.name.to_lowercase();
    if n.contains("from equipped") {
        score -= 50;
    } else if n.contains("during any flask effect")
        || n.contains("during flask effect")
    {
        score -= 45;
    } else if n.contains("recently") {
        score -= 30;
    } else if n.contains("while ") || n.contains("if you") {
        score -= 20;
    }
    Some(score)
}

enum Candidate {
    Explicit(usize),
    PseudoMana,
    PseudoEs,
    PseudoAttribute(&'static str),
}

/// Check the value core on entry. Pseudo resistance/Life and
/// property rows are already decided by the caller; this adds
/// the scored explicit mods and the scored pseudo rows
/// (total Mana, increased maximum ES, attributes) beside
/// them, inside one shared filter budget.
pub fn apply_value_core_defaults(item: &mut Item) {
    if item.unidentified || !scored_class(item)
        || !matches!(item.rarity.as_str(), "Rare" | "Magic")
    {
        return;
    }
    let mut candidates: Vec<(i32, Candidate)> = Vec::new();

    // Pseudo rows score from their best component, so flat
    // Mana on a ring enters as total Mana, never as separate
    // implicit and explicit ANDs.
    let component_score = |pred: &dyn Fn(&Modifier) -> bool| -> Option<i32> {
        item.modifiers.iter().filter(|m| pred(m))
            .filter_map(|m| mod_value_score(item, m)).max()
    };
    if let Some((total, _)) = pseudo_mana(&item.modifiers) {
        if let Some(mut s) = component_score(&is_flat_mana) {
            if total >= 150.0 { s += 15; }
            else if total >= 100.0 { s += 10; }
            else if total >= 60.0 { s += 5; }
            else if total < 35.0 { s -= 15; }
            candidates.push((s, Candidate::PseudoMana));
        }
    }
    if pseudo_es(&item.modifiers).is_some() {
        if let Some(s) = component_score(&is_increased_max_es) {
            candidates.push((s, Candidate::PseudoEs));
        }
    }
    for attribute in ["Strength", "Dexterity", "Intelligence"] {
        if pseudo_attribute(&item.modifiers, attribute).is_some() {
            if let Some(s) = component_score(
                &|m: &Modifier| is_attribute(m, attribute))
            {
                candidates.push((s, Candidate::PseudoAttribute(attribute)));
            }
        }
    }

    // Explicit candidates: never a pseudo component, never a
    // property-total component, one candidate per hybrid
    // group (Accuracy + Light Radius is one affix; only the
    // valued line searches) and one per duplicated stat
    // (Accuracy x2 checks both lines so the merged min is
    // the total, like the grouped row the user sees).
    let mut seen_groups: Vec<u32> = Vec::new();
    let mut seen_names: Vec<String> = Vec::new();
    let mut explicit: Vec<(i32, usize)> = Vec::new();
    for (i, m) in item.modifiers.iter().enumerate() {
        if is_elemental_resistance(m) || is_flat_life(m)
            || is_flat_mana(m) || is_increased_max_es(m)
            || ["Strength", "Dexterity", "Intelligence"].iter()
                .any(|a| is_attribute(m, a))
            || (is_property_component(m, &item.property_filters)
                && !is_local_defence_increased(m))
        {
            continue;
        }
        if let Some(s) = mod_value_score(item, m) {
            explicit.push((s, i));
        }
    }
    explicit.sort_by(|a, b| b.0.cmp(&a.0));
    for (score, i) in explicit {
        let m = &item.modifiers[i];
        if m.group != 0 && seen_groups.contains(&m.group) { continue; }
        let key = crate::stats::normalize_template(&m.name);
        if seen_names.contains(&key) { continue; }
        if m.group != 0 { seen_groups.push(m.group); }
        seen_names.push(key);
        candidates.push((score, Candidate::Explicit(i)));
    }

    if candidates.is_empty() { return; }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let top = candidates[0].0;

    // Shared budget: pseudo resistance/Life and checked
    // property rows already narrow the comparable set.
    let existing = item.property_filters.iter().filter(|p| p.enabled).count()
        + usize::from(pseudo_resistance_for(
            &item.modifiers, &item.item_class).is_some())
        + usize::from(pseudo_life(&item.modifiers).is_some());
    let cap = (6usize.saturating_sub(existing)).clamp(2, 4)
        .min(if item.rarity == "Magic" { 2 } else { 4 });

    let mut selected: Vec<&Candidate> = candidates.iter()
        .filter(|(s, _)| *s >= 60 && *s >= top - 55)
        .take(cap)
        .map(|(_, c)| c)
        .collect();
    if selected.is_empty() && existing == 0 {
        // A weak rare with no pseudo or property row still
        // needs some comparable anchor; take its best two
        // real mods instead of pricing against every base.
        selected = candidates.iter()
            .filter(|(s, _)| *s >= 35)
            .take(2)
            .map(|(_, c)| c)
            .collect();
    }

    // Exact entry mins, line by line like the comparable
    // search Leonardo approved 2026-12-26: a checked core
    // line searches its own roll (crit 34 min 34, rarity 16
    // min 16, increased ES 95 min 95, pseudo resistance 30
    // min 30), never a 90% band that pulls in a cheaper
    // tier and prices the item against it. Unchecked lines
    // keep their editable default min for manual checking.
    if let Some((total, _)) = pseudo_resistance_for(
        &item.modifiers, &item.item_class)
    {
        item.pseudo_resistance_min = Some(total);
    }
    if let Some((total, _)) = pseudo_life(&item.modifiers) {
        item.pseudo_life_min = Some(total);
    }
    for candidate in selected {
        match candidate {
            Candidate::Explicit(i) => {
                let key = crate::stats::normalize_template(
                    &item.modifiers[*i].name);
                for m in &mut item.modifiers {
                    if crate::stats::normalize_template(&m.name) == key {
                        m.enabled = true;
                        m.min = m.value;
                    }
                }
            }
            Candidate::PseudoMana => {
                item.pseudo_mana_enabled = true;
                item.pseudo_mana_min = pseudo_mana(&item.modifiers)
                    .map(|(total, _)| total);
            }
            Candidate::PseudoEs => {
                item.pseudo_es_enabled = true;
                item.pseudo_es_min = pseudo_es(&item.modifiers)
                    .map(|(total, _)| total);
            }
            Candidate::PseudoAttribute(attribute) => {
                let total = pseudo_attribute(&item.modifiers, attribute)
                    .map(|(total, _)| total);
                match *attribute {
                    "Strength" => {
                        item.pseudo_strength_enabled = true;
                        item.pseudo_strength_min = total;
                    }
                    "Dexterity" => {
                        item.pseudo_dexterity_enabled = true;
                        item.pseudo_dexterity_min = total;
                    }
                    _ => {
                        item.pseudo_intelligence_enabled = true;
                        item.pseudo_intelligence_min = total;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{apply_entry_filter_defaults, parse_item};

    fn checked_names(item: &Item) -> Vec<&str> {
        item.modifiers.iter().filter(|m| m.enabled)
            .map(|m| m.name.as_str()).collect()
    }

    #[test]
    fn ghoul_chant_core_is_levels_more_and_gain() {
        // Leonardo 2026-12-26, same staff in both apps: the
        // value core is +5 Chaos, 74% more Spell Damage and
        // Gain 49% as Extra Chaos. Essence Gain 11% and
        // Essence Cast Speed, fractured Life on kill and
        // Mana on kill are noise ANDed into our old search.
        let mut it = parse_item("Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 80\n--------\n{ Rune Modifier }\n+1 to Level of all Spell Skills (rune)\n{ Prefix Modifier (Tier: 1) }\n+5(5-5) to Level of all Chaos Spell Skills\n{ Prefix Modifier (Tier: 3) }\n74(64-76)% more Spell Damage\n{ Desecrated Prefix Modifier (Tier: 1) }\nGain 49(42-50)% of Damage as Extra Chaos Damage (desecrated)\n{ Fractured Suffix Modifier (Tier: 4) }\nGain 38(30-40) Life per enemy killed (fractured)\n{ Suffix Modifier (Tier: 2) }\nGain 30(25-32) Mana per enemy killed\n{ Essence Prefix Modifier (Tier: 1) }\nGain 11(10-12)% of Elemental Damage as Extra Cold Damage (essence)\n{ Essence Suffix Modifier (Tier: 1) }\n43(38-44)% increased Cast Speed (essence)");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert_eq!(checked.len(), 3, "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Chaos Spell Skills")));
        assert!(checked.iter().any(|n| n.contains("more Spell Damage")));
        assert!(checked.iter().any(|n| n.contains("Extra Chaos")));
        assert!(!checked.iter().any(|n| n.contains("Cast Speed")
            || n.contains("per enemy killed")
            || n.contains("Extra Cold")));
    }

    #[test]
    fn eagle_grasp_gloves_rarity_and_increased_es_core() {
        // Leonardo 2026-12-26, same gloves in both apps:
        // pseudo resistance 30, Energy Shield total, 95%
        // increased Energy Shield T1, 34% crit T1 and 16%
        // rarity T1 checked at exact mins matched 12 and
        // priced near 15 Divine; ours left rarity unchecked,
        // hid increased ES behind the total and searched
        // 90% mins, matched 786 at 1.1 Divine.
        let mut it = parse_item("Item Class: Gloves\nRarity: Rare\nEagle Grasp\nSirenscale Gloves\n--------\nEnergy Shield: 105 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n95(90-100)% increased Energy Shield\n{ Prefix Modifier (Tier: 3) }\n+20(15-25) to maximum Energy Shield\n{ Suffix Modifier (Tier: 1) }\n34(30-36)% increased Critical Hit Chance\n{ Suffix Modifier (Tier: 1) }\n16(14-18)% increased Rarity of Items found\n{ Suffix Modifier (Tier: 2) }\n+30(26-32)% to Fire Resistance");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert_eq!(checked.len(), 3, "{checked:?}");
        for (name, min) in [("increased Energy Shield", 95.0),
            ("Critical Hit Chance", 34.0), ("Rarity", 16.0)] {
            let m = it.modifiers.iter()
                .find(|m| m.name.contains(name)).unwrap();
            assert!(m.enabled, "{name} checked");
            assert_eq!(m.min, Some(min), "{name} exact min");
        }
        assert!(it.pseudo_resistance_enabled);
        assert_eq!(it.pseudo_resistance_min, Some(30.0));
        assert!(it.property_filters.iter()
            .any(|p| p.key == "es" && p.enabled));
        assert!(!checked.iter().any(|n| n.contains("maximum Energy Shield")
            || n.contains("Fire Resistance")));
    }

    #[test]
    fn ring_core_beside_pseudo_rows() {
        let mut it = parse_item("Item Class: Rings\nRarity: Rare\nBehemoth Gyre\nMnemonic Ring\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n36(33-40)% increased Chaos Damage\n{ Prefix Modifier (Tier: 1) }\n+207(180-220) to maximum Mana\n{ Suffix Modifier (Tier: 1) }\n18(17-20)% increased Cast Speed\n{ Suffix Modifier (Tier: 1) }\n+40(36-42)% to Fire Resistance\n{ Suffix Modifier (Tier: 2) }\n+28(24-30)% to Cold Resistance\n{ Suffix Modifier (Tier: 5) }\n15% increased Light Radius");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert_eq!(checked.len(), 2, "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Chaos Damage")));
        assert!(checked.iter().any(|n| n.contains("Cast Speed")));
        assert!(it.pseudo_resistance_enabled);
        assert!(it.pseudo_mana_enabled, "flat Mana enters as pseudo total");
        assert!(!checked.iter().any(|n| n.contains("Resistance")
            || n.contains("maximum Mana") || n.contains("Light Radius")));
    }

    #[test]
    fn boots_movement_and_chaos_resistance_core() {
        let mut it = parse_item("Item Class: Boots\nRarity: Rare\nBeast Span\nEvasion Boots\n--------\nEvasion Rating: 180 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n+120(100-130) to maximum Life\n{ Prefix Modifier (Tier: 2) }\n+60(50-70) to Evasion Rating\n{ Suffix Modifier (Tier: 1) }\n35(30-35)% increased Movement Speed\n{ Suffix Modifier (Tier: 1) }\n+32(28-35)% to Chaos Resistance\n{ Suffix Modifier (Tier: 2) }\n+30(24-32)% to Fire Resistance\n{ Suffix Modifier (Tier: 3) }\n+18(15-20) to Dexterity");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert_eq!(checked.len(), 2, "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Movement Speed")));
        assert!(checked.iter().any(|n| n.contains("Chaos Resistance")));
        assert!(it.pseudo_resistance_enabled && it.pseudo_life_enabled);
        assert!(!it.pseudo_dexterity_enabled);
    }

    #[test]
    fn amulet_levels_rarity_and_pseudo_es_core() {
        let mut it = parse_item("Item Class: Amulets\nRarity: Rare\nWoe Beads\nGold Amulet\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n+3(2-3) to Level of all Spell Skills\n{ Prefix Modifier (Tier: 4) }\n29(27-32)% increased maximum Energy Shield\n{ Suffix Modifier (Tier: 1) }\n19(16-20)% increased Rarity of Items found\n{ Suffix Modifier (Tier: 1) }\n+37(33-40)% to Lightning Resistance\n{ Desecrated Suffix Modifier (Tier: 1) }\n46(40-50)% increased Energy Shield from Equipped Body Armour (desecrated)");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert!(checked.iter().any(|n| n.contains("Spell Skills")), "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Rarity")), "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("from Equipped")));
        assert!(it.pseudo_es_enabled);
        assert!(it.pseudo_resistance_enabled);
    }

    #[test]
    fn bow_dps_row_plus_damage_core_not_accuracy() {
        let mut it = parse_item("Item Class: Bows\nRarity: Rare\nDoom Song\nGemini Bow\n--------\nPhysical Damage: 80-160 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.30\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 2) }\n90(80-100)% increased Physical Damage\n{ Prefix Modifier (Tier: 1) }\nGain 40(35-45)% of Damage as Extra Cold Damage\n{ Suffix Modifier (Tier: 1) }\n+35(30-38)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) }\n+400(350-450) to Accuracy Rating\n{ Suffix Modifier (Tier: 1) }\n+32(31-33) to Dexterity");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert!(checked.iter().any(|n| n.contains("Extra Cold")), "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Critical Damage")), "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("Accuracy")
            || n.contains("Dexterity")
            || n.contains("increased Physical Damage")));
        assert!(!it.pseudo_dexterity_enabled);
        assert!(it.property_filters.iter()
            .any(|p| p.key == "pdps" && p.enabled));
    }

    #[test]
    fn essence_roll_never_displaces_natural_core() {
        let mut it = parse_item("Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n36(33-40)% increased Chaos Damage\n{ Essence Suffix Modifier (Tier: 1) }\n20(17-20)% increased Cast Speed (essence)\n{ Suffix Modifier (Tier: 1) }\n+40(36-42)% to Fire Resistance");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert_eq!(checked.len(), 1, "{checked:?}");
        assert!(checked[0].contains("Chaos Damage"));
    }

    #[test]
    fn weak_rare_without_rows_keeps_best_anchor() {
        let mut it = parse_item("Item Class: Wands\nRarity: Rare\nDusk Call\nCarved Wand\n--------\nItem Level: 70\n--------\n{ Prefix Modifier (Tier: 5) }\n30(25-35)% increased Spell Damage\n{ Suffix Modifier (Tier: 5) }\n12(10-15)% increased Cast Speed\n{ Suffix Modifier (Tier: 5) }\n15% increased Light Radius");
        apply_entry_filter_defaults(&mut it);
        let checked = checked_names(&it);
        assert!(checked.iter().any(|n| n.contains("Spell Damage")), "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("Light Radius")));
    }
    #[test]
    fn belt_body_gloves_jewel_sceptre_charm_cores() {
        // Belt: charm slots implicit and rarity beside pseudo
        // Life/resistance; flask-effect conditional stays off.
        let mut belt = parse_item("Item Class: Belts\nRarity: Rare\nVictory Tether\nUtility Belt\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nHas 2 Charm Slots (implicit)\n{ Prefix Modifier (Tier: 1) }\n+150(130-160) to maximum Life\n{ Suffix Modifier (Tier: 1) }\n18(16-20)% increased Rarity of Items found\n{ Suffix Modifier (Tier: 1) }\n+40(36-42)% to Fire Resistance\n{ Suffix Modifier (Tier: 2) }\n25(20-30)% increased Spell Damage during any Flask Effect");
        apply_entry_filter_defaults(&mut belt);
        let checked = checked_names(&belt);
        assert!(checked.iter().any(|n| n.contains("Charm Slots")), "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Rarity")), "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("Flask Effect")));

        // Body: Spirit and Chaos Resistance beside the ES
        // total and pseudo resistance; attribute filler off.
        let mut body = parse_item("Item Class: Body Armours\nRarity: Rare\nApocalypse Suit\nVile Robe\n--------\nEnergy Shield: 700 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n+90(80-100) to maximum Energy Shield\n{ Prefix Modifier (Tier: 1) }\n+55(45-60) to Spirit\n{ Suffix Modifier (Tier: 1) }\n+32(28-35)% to Chaos Resistance\n{ Suffix Modifier (Tier: 1) }\n+40(36-42)% to Cold Resistance\n{ Suffix Modifier (Tier: 2) }\n+25(21-27) to Intelligence");
        apply_entry_filter_defaults(&mut body);
        let checked = checked_names(&body);
        assert!(checked.iter().any(|n| n.contains("Spirit")), "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Chaos Resistance")), "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("Intelligence")
            || n.contains("maximum Energy Shield")));

        // Gloves: attack speed and crit damage beside pseudo
        // Life/resistance; accuracy filler off.
        let mut gloves = parse_item("Item Class: Gloves\nRarity: Rare\nMiracle Hold\nGrim Gloves\n--------\nEnergy Shield: 120 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n+100(90-110) to maximum Life\n{ Suffix Modifier (Tier: 1) }\n15(13-16)% increased Attack Speed\n{ Suffix Modifier (Tier: 1) }\n+30(26-32)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) }\n+38(33-40)% to Fire Resistance\n{ Suffix Modifier (Tier: 1) }\n+300(250-350) to Accuracy Rating");
        apply_entry_filter_defaults(&mut gloves);
        let checked = checked_names(&gloves);
        assert!(checked.iter().any(|n| n.contains("Attack Speed")), "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Critical Damage")), "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("Accuracy")));

        // Jewel: damage, crit and ES percent are the core;
        // light radius never is.
        let mut jewel = parse_item("Item Class: Jewels\nRarity: Rare\nOblivion Essence\nSapphire\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n18(15-20)% increased Chaos Damage\n{ Prefix Modifier (Tier: 1) }\n12(10-14)% increased maximum Energy Shield\n{ Suffix Modifier (Tier: 1) }\n+15(12-16)% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) }\n15% increased Light Radius");
        apply_entry_filter_defaults(&mut jewel);
        let checked = checked_names(&jewel);
        assert_eq!(checked.len(), 2, "{checked:?}");
        assert!(jewel.pseudo_es_enabled,
            "increased maximum ES enters as the pseudo row");
        assert!(!checked.iter().any(|n| n.contains("Light Radius")));

        // Sceptre: minion levels and damage beside Spirit.
        let mut sceptre = parse_item("Item Class: Sceptres\nRarity: Rare\nRattling Cry\nRattling Sceptre\n--------\nSpirit: 100\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n+4(3-4) to Level of all Minion Skills\n{ Prefix Modifier (Tier: 1) }\n80(70-90)% increased Minion Damage\n{ Suffix Modifier (Tier: 2) }\n20(15-25)% increased Life Regeneration Rate");
        apply_entry_filter_defaults(&mut sceptre);
        let checked = checked_names(&sceptre);
        assert!(checked.iter().any(|n| n.contains("Minion Skills")), "{checked:?}");
        assert!(checked.iter().any(|n| n.contains("Minion Damage")), "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("Regeneration")));

        // Charm: duration and charges are the core rolls.
        let mut charm = parse_item("Item Class: Charms\nRarity: Rare\nStone Charm\nStone Charm\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n40(35-45)% increased Charm Duration\n{ Suffix Modifier (Tier: 1) }\n30(25-35)% increased Charges gained\n{ Suffix Modifier (Tier: 2) }\n15% increased Light Radius");
        apply_entry_filter_defaults(&mut charm);
        let checked = checked_names(&charm);
        assert_eq!(checked.len(), 2, "{checked:?}");
    }
}
