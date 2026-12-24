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
        essence!("Essence of the Body", "body.webp"),
        essence!("Essence of the Mind", "mind.webp"),
        essence!("Essence of Enhancement", "enhancement.webp"),
        essence!("Essence of Abrasion", "abrasion.webp"),
        essence!("Essence of Flames", "flames.webp"),
        essence!("Essence of Insulation", "insulation.webp"),
        essence!("Essence of Ice", "ice.webp"),
        essence!("Essence of Thawing", "thawing.webp"),
        essence!("Essence of Electricity", "electricity.webp"),
        essence!("Essence of Grounding", "grounding.webp"),
        essence!("Essence of Ruin", "ruin.webp"),
        essence!("Essence of Battle", "battle.webp"),
        essence!("Essence of Sorcery", "sorcery.webp"),
        essence!("Essence of Haste", "haste.webp"),
        essence!("Essence of the Infinite", "infinite.webp"),
        essence!("Essence of Seeking", "seeking.webp"),
        essence!("Essence of Opulence", "opulence.webp"),
        essence!("Essence of Alacrity", "alacrity.webp"),
        essence!("Essence of Command", "command.webp"),
        essence!("Essence of Hysteria", "hysteria.webp"),
        essence!("Essence of Delirium", "delirium.webp"),
        essence!("Essence of Horror", "horror.webp"),
        essence!("Essence of Insanity", "insanity.webp"),
        essence!("Essence of the Abyss", "abyss.webp"),
        essence!("Essence of the Breach", "breach.webp"),
    ]
}

pub fn essence_icon(label: &str) -> Option<&'static [u8]> {
    all_essences().into_iter().find(|e| e.label == label).map(|e| e.icon)
}

/// Fracturing Orb art for fractured mods, current 1.0 item.
/// Verified against the official 2D art (FracturingOrb.webp).
pub fn fracturing_orb_icon() -> &'static [u8] {
    include_bytes!("../../../assets/origin/fractured.webp")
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
    #[test] fn every_essence_icon_is_embedded_webp() {
        let all = all_essences();
        assert_eq!(all.len(), 25);
        for e in &all {
            assert!(e.icon.len() > 1000, "{} icon too small", e.label);
            assert_eq!(&e.icon[0..4], b"RIFF", "{} not webp", e.label);
            assert_eq!(&e.icon[8..12], b"WEBP", "{} not webp", e.label);
        }
        // Distinct art per type, never one generic reused.
        let mut seen = std::collections::HashSet::new();
        for e in &all { assert!(seen.insert(e.icon), "duplicate art {}", e.label); }
    }
    #[test] fn fracturing_orb_icon_embedded() {
        let icon = fracturing_orb_icon();
        assert!(icon.len() > 1000);
        assert_eq!(&icon[0..4], b"RIFF");
        assert_eq!(&icon[8..12], b"WEBP");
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
