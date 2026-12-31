//! Respective essence identity for essence-origin modifiers.
//! The copied item text does not name the essence that made a mod,
//! so identity is inferred from the guaranteed mod text itself.
//! Icons are the verified official art for each essence type,
//! embedded offline. Tier is not guessed: Greater art represents
//! the type, the label names the type only.

pub struct EssenceKind {
    pub label: &'static str,
    pub icon: &'static [u8],
}

macro_rules! essence {
    ($label:literal, $file:literal) => {
        EssenceKind { label: $label, icon: include_bytes!(concat!("../../../assets/essence/", $file)) }
    };
}

pub fn all_essences() -> Vec<EssenceKind> {
    vec![
        essence!("Essence of the Body", "body.png"),
        essence!("Essence of the Mind", "mind.png"),
        essence!("Essence of Enhancement", "enhancement.png"),
        essence!("Essence of Abrasion", "abrasion.png"),
        essence!("Essence of Flames", "flames.png"),
        essence!("Essence of Insulation", "insulation.png"),
        essence!("Essence of Ice", "ice.png"),
        essence!("Essence of Thawing", "thawing.png"),
        essence!("Essence of Electricity", "electricity.png"),
        essence!("Essence of Grounding", "grounding.png"),
        essence!("Essence of Ruin", "ruin.png"),
        essence!("Essence of Battle", "battle.png"),
        essence!("Essence of Sorcery", "sorcery.png"),
        essence!("Essence of Haste", "haste.png"),
        essence!("Essence of the Infinite", "infinite.png"),
        essence!("Essence of Seeking", "seeking.png"),
        essence!("Essence of Opulence", "opulence.png"),
        essence!("Essence of Alacrity", "alacrity.png"),
        essence!("Essence of Command", "command.png"),
        essence!("Essence of Hysteria", "hysteria.png"),
        essence!("Essence of Delirium", "delirium.png"),
        essence!("Essence of Horror", "horror.png"),
        essence!("Essence of Insanity", "insanity.png"),
        essence!("Essence of the Abyss", "abyss.png"),
        essence!("Essence of the Breach", "breach.png"),
    ]
}


/// Fracturing Orb art for fractured mods, current 1.0 item.
/// Verified against the official 2D art (FracturingOrb.webp).
pub fn fracturing_orb_icon() -> &'static [u8] {
    include_bytes!("../../../assets/origin/fractured.png")
}

/// Official Transcendent Alloy art, embedded offline. It is
/// shown only for the guaranteed hybrid pair below, never
/// as a generic Crafted icon.
pub fn transcendent_alloy_icon() -> &'static [u8] {
    include_bytes!("../../../assets/origin/transcendent-alloy.png")
}

/// Identity of a crafted hybrid when the whole advanced
/// header proves it. Transcendent Alloy guarantees Gain
/// Elemental Damage as Extra Cold plus Cast Speed, with
/// staff ranges 11 to 16 and 39 to 47, wand and focus
/// ranges 7 to 11 and 26 to 31. A plain copy never calls
/// this as a group, and a crafted pair outside those exact
/// ranges stays plain Crafted with no invented icon.
pub fn crafted_hybrid_icon_label(
    item_class: &str,
    members: &[(&str, Option<(f64, f64)>)],
) -> Option<&'static str> {
    if members.len() != 2 { return None; }
    let (gain_range, cast_range) = match item_class {
        "Staves" | "Warstaves" => ((11.0, 16.0), (39.0, 47.0)),
        "Wands" | "Foci" => ((7.0, 11.0), (26.0, 31.0)),
        _ => return None,
    };
    let is_gain = |(name, range): &(&str, Option<(f64, f64)>)| {
        let name = name.to_lowercase();
        name.contains("gain")
            && name.contains("of elemental damage as extra cold damage")
            && *range == Some(gain_range)
    };
    let is_cast = |(name, range): &(&str, Option<(f64, f64)>)| {
        name.to_lowercase().contains("increased cast speed")
            && *range == Some(cast_range)
    };
    if members.iter().any(is_gain) && members.iter().any(is_cast) {
        Some("Transcendent Alloy")
    } else { None }
}

/// Infer which essence guarantees this modifier text.
/// Returns None when the text is not a known essence guarantee,
/// so the UI falls back to the plain Essence label and icon
/// instead of showing a wrong essence.
pub fn essence_for_mod(mod_text: &str) -> Option<&'static str> {
    let t = mod_text.to_lowercase();
    let has = |s: &str| t.contains(s);
    if has("maximum quality") { return Some("Essence of the Breach"); }
    // Resistances first: "Fire Resistance" is Insulation, not Flames.
    if has("fire resistance") { return Some("Essence of Insulation"); }
    if has("cold resistance") { return Some("Essence of Thawing"); }
    if has("lightning resistance") { return Some("Essence of Grounding"); }
    if has("chaos resistance") { return Some("Essence of Ruin"); }
    // Elemental and physical damage guarantees.
    if has("extra fire damage") || has("adds") && has("fire damage")
        || has("increased fire damage") { return Some("Essence of Flames"); }
    if has("extra cold damage") || has("adds") && has("cold damage")
        || has("increased cold damage") { return Some("Essence of Ice"); }
    if has("extra lightning damage") || has("adds") && has("lightning damage")
        || has("increased lightning damage") { return Some("Essence of Electricity"); }
    if has("extra chaos damage") || has("adds") && has("chaos damage")
        || has("increased chaos damage") { return Some("Essence of Ruin"); }
    if has("extra physical damage") || has("adds") && has("physical damage")
        || has("increased physical damage") { return Some("Essence of Abrasion"); }
    // Life, mana, defences.
    if has("maximum life") || has("life regeneration") { return Some("Essence of the Body"); }
    if has("maximum mana") || has("mana regeneration") { return Some("Essence of the Mind"); }
    if has("increased armour") || has("increased evasion")
        || has("increased energy shield") || has("to armour")
        || has("to evasion") || has("to energy shield") {
        return Some("Essence of Enhancement");
    }
    // Speed: cast speed is Alacrity, attack and movement are Haste.
    if has("cast speed") { return Some("Essence of Alacrity"); }
    if has("attack speed") || has("movement speed") { return Some("Essence of Haste"); }
    // Skills and damage families.
    if has("level of all spell skills") || has("spell damage")
        || has("level of all") && has("spell") { return Some("Essence of Sorcery"); }
    if has("level of all attack skills") || has("accuracy rating")
        || has("level of all") && has("attack") { return Some("Essence of Battle"); }
    if has("critical") { return Some("Essence of Seeking"); }
    if has("rarity of items") { return Some("Essence of Opulence"); }
    if has("to all attributes") || has("to strength") || has("to dexterity")
        || has("to intelligence") { return Some("Essence of the Infinite"); }
    if has("minion") || has("ally") || has("allies") || has("aura") {
        return Some("Essence of Command");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn every_essence_icon_is_embedded_png() {
        let all = all_essences();
        assert_eq!(all.len(), 25);
        for e in &all {
            assert!(e.icon.len() > 1000, "{} icon too small", e.label);
            assert_eq!(&e.icon[1..4], b"PNG", "{} not png", e.label);
        }
        // Distinct art per type, never one generic reused.
        let mut seen = std::collections::HashSet::new();
        for e in &all { assert!(seen.insert(e.icon), "duplicate art {}", e.label); }
    }
    #[test] fn fracturing_orb_icon_embedded() {
        let icon = fracturing_orb_icon();
        assert!(icon.len() > 1000);
        assert_eq!(&icon[1..4], b"PNG");
    }
    #[test] fn transcendent_alloy_identity_needs_exact_pair() {
        let icon = transcendent_alloy_icon();
        assert!(icon.len() > 1000);
        assert_eq!(&icon[1..4], b"PNG");
        let staff = [
            ("Gain 11% of Elemental Damage as Extra Cold Damage",
                Some((11.0, 16.0))),
            ("46% increased Cast Speed", Some((39.0, 47.0))),
        ];
        assert_eq!(crafted_hybrid_icon_label("Staves", &staff),
            Some("Transcendent Alloy"));
        let wand = [
            ("28% increased Cast Speed", Some((26.0, 31.0))),
            ("Gain 9% of Elemental Damage as Extra Cold Damage",
                Some((7.0, 11.0))),
        ];
        assert_eq!(crafted_hybrid_icon_label("Wands", &wand),
            Some("Transcendent Alloy"));
        // Same words, wrong ranges or class: plain Crafted,
        // no icon invented from a resemblance.
        let wrong_range = [
            ("Gain 11% of Elemental Damage as Extra Cold Damage",
                Some((5.0, 10.0))),
            ("46% increased Cast Speed", Some((39.0, 47.0))),
        ];
        assert_eq!(crafted_hybrid_icon_label("Staves", &wrong_range), None);
        assert_eq!(crafted_hybrid_icon_label("Rings", &staff), None);
        assert_eq!(crafted_hybrid_icon_label("Staves", &staff[..1]), None);
    }
    #[test] fn essence_identity_from_mod_text() {
        assert_eq!(essence_for_mod("Gain 18% of Damage as Extra Fire Damage"),
            Some("Essence of Flames"));
        assert_eq!(essence_for_mod("+42% to Fire Resistance"),
            Some("Essence of Insulation"));
        assert_eq!(essence_for_mod("+38% to Cold Resistance"),
            Some("Essence of Thawing"));
        assert_eq!(essence_for_mod("9% increased maximum Life"),
            Some("Essence of the Body"));
        assert_eq!(essence_for_mod("24% increased Cast Speed"),
            Some("Essence of Alacrity"));
        assert_eq!(essence_for_mod("Adds 12 to 20 Chaos Damage"),
            Some("Essence of Ruin"));
        assert_eq!(essence_for_mod("+3 to Level of all Spell Skills"),
            Some("Essence of Sorcery"));
        assert_eq!(essence_for_mod("+20% to Maximum Quality"), Some("Essence of the Breach"));
        assert_eq!(essence_for_mod("Something entirely unknown"), None);
    }
}
