//! Trade stat mapping: parsed modifier text -> official trade stat id.
//! Source: GET /api/trade2/data/stats (cached on disk, refreshed daily).
//! Exact resistances stay separate: Fire and Cold map to different stat ids,
//! never to a pseudo total.
use crate::parser::{Modifier, Origin};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct StatDef { pub id: String, pub text: String, pub kind: String }

#[derive(Debug, Clone, Default)]
pub struct StatIndex { by_template: HashMap<String, Vec<StatDef>> }

/// "+40% to Fire Resistance" and "#% to Fire Resistance" normalize to the
/// same template. Numbers (including ranges) collapse to '#', a leading
/// '+' is dropped because trade stat text omits it.
pub fn normalize_template(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.trim().chars().peekable();
    if chars.peek() == Some(&'+') { chars.next(); }
    // Negative roll at line start (Doryani's -33% Lightning
    // Resistance): official stat text is "#% to Lightning
    // Resistance" with a negative value, so the leading '-'
    // is the roll sign, never part of the template. Keeping
    // it left the checked mod unmapped and out of the search.
    if s.trim().starts_with('-')
        && s.trim()[1..].starts_with(|c: char| c.is_ascii_digit()) {
        chars.next();
    }
    let mut in_number = false;
    for c in chars {
        if c.is_ascii_digit() || (c == '.' && in_number) {
            if !in_number { out.push('#'); in_number = true; }
        } else {
            in_number = false;
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn preferred_kinds(origin: &Origin) -> &'static [&'static str] {
    match origin {
        Origin::Implicit => &["implicit", "explicit"],
        // EE2 principle: search by what the item contains. A
        // desecrated/fractured roll searches the explicit stat
        // equivalent by default, so ordinary items with the same
        // mod compare too; exact origin family only as fallback
        // when no explicit equivalent exists.
        Origin::Fractured => &["explicit", "fractured"],
        Origin::Desecrated => &["explicit", "desecrated"],
        Origin::Crafted | Origin::Breach =>
            &["crafted", "fractured", "explicit"],
        // Essence guaranteed mods search the explicit stat,
        // like the Guia comparable (Ghoul Chant essence cast
        // speed 43 checked as explicit, matched with the
        // ordinary cast-speed pool).
        Origin::Essence => &["explicit", "crafted"],
        // Jewel enchant cast speed (Oblivion Essence Sapphire):
        // EE2 searches explicit cast speed and matched 217;
        // enchant.stat_2891184298 matched 0. Search contents,
        // exact enchant family only when no explicit equivalent
        // exists (Allocates notable).
        Origin::Enchant => &["explicit", "enchant"],
        Origin::Corrupted => &["enchant", "explicit"],
        Origin::Unique => &["explicit"],
        Origin::Rune => &["rune", "augment", "explicit"],
        Origin::Prefix | Origin::Suffix => &["explicit"],
        _ => &["explicit", "implicit", "fractured", "desecrated", "crafted", "enchant", "augment"],
    }
}

/// EE2 pseudo row data: (total, default min) whenever elemental
/// resistance is present, even one type (gloves/boots with only
/// fire): marking resistance searches the total, separate types
/// only when the user turns pseudo off (Leonardo v0.1.38).
pub fn pseudo_resistance(mods: &[Modifier]) -> Option<(f64, f64)> {
    pseudo_resistance_for(mods, "")
}

/// EE body search (Apocalypse Suit): pseudo 48 min 47, total
/// minus one on defence-total armour, while jewellery keeps
/// the EE2 90% min (Fate Nail pseudo 58 min 52).
/// One elemental resistance component of the pseudo total.
/// "+12% to all Elemental Resistances" (Pain Hold desecrated
/// suffix) contributes 12 to EACH element, 36 to the total;
/// it used to stay a separate checked AND beside a pseudo row
/// that only counted the single-type roll (31), while EE2
/// showed one pseudo row 67 = 31 + 12x3 and matched 1 ring
/// where our split query matched 0 (Leonardo 2026-12-25).
pub fn is_elemental_resistance(m: &Modifier) -> bool {
    // "+2% to Maximum Lightning Resistance" is a cap roll,
    // never a pseudo component: Eagle Barrier showed a fake
    // 2% total Elemental Resistance row and hid the max roll
    // EE2 searches separately (Leonardo 2026-12-26).
    // No-number lines naming a resistance (Doryani's
    // "Enemies in your Presence have Lightning Resistance
    // equal to yours") are fixed unique mods, never pseudo
    // components hiding behind the pseudo row.
    m.value.is_some()
    && !m.name.contains("Maximum")
    && (m.name.contains("Fire Resistance") || m.name.contains("Cold Resistance")
     || m.name.contains("Lightning Resistance")
     || m.name.contains("all Elemental Resistances")
     || m.name.contains("to all Resistances"))
    && !m.all_origins().contains(&Origin::Rune)
}
fn elemental_contribution(m: &Modifier) -> f64 {
    let v = m.value.unwrap_or(0.0);
    if m.name.contains("all Elemental Resistances")
        || m.name.contains("to all Resistances") { v * 3.0 } else { v }
}
/// EE2 pseudo total maximum Mana row (Pain Hold: implicit +23
/// and prefix +149 collapse to 172 total, min 154; Ghoul Cry
/// single prefix +255 still reads 255 total, min 249, the tier
/// floor). Searching implicit and explicit flat Mana as
/// separate ANDs beside chaos/rarity/cast/resistance starved
/// the ring to 0 matched while EE2 matched 1 at 20 Divine.
/// Min is 90% of the total floored, never below the summed
/// tier floors of the components.
pub fn pseudo_mana(mods: &[Modifier]) -> Option<(f64, f64)> {
    let flat: Vec<&Modifier> = mods.iter().filter(|m|
        m.name.contains("to maximum Mana")
        && !m.all_origins().contains(&Origin::Rune)).collect();
    if flat.is_empty() { return None; }
    // Total maximum Mana on trade also sums 2 per
    // Intelligence when flat Mana is present.
    let intelligence: f64 = mods.iter()
        .filter(|m| is_attribute(m, "Intelligence"))
        .filter_map(|m| m.value).sum();
    let total: f64 = flat.iter().filter_map(|m| m.value).sum::<f64>()
        + intelligence * 2.0;
    if total <= 0.0 { return None; }
    let tier_floor: f64 = flat.iter()
        .filter_map(|m| m.range.map(|(lo, _)| lo)).sum();
    Some((total, (total * 0.9).floor().max(tier_floor).min(total)))
}
pub fn is_flat_mana(m: &Modifier) -> bool {
    m.name.contains("to maximum Mana")
        && !m.all_origins().contains(&Origin::Rune)
}
/// EE2 pseudo total maximum Life row (Maelstrom Knot Mnemonic
/// Ring: prefix +95 tier 3 checked as pseudo 95 min 85, matched
/// 2; ours searched explicit flat Life min 85 and matched 1,
/// missing listings whose Life total comes from implicit plus
/// explicit parts).
pub fn is_flat_life(m: &Modifier) -> bool {
    m.name.contains("to maximum Life")
        && !m.all_origins().contains(&Origin::Rune)
}
pub fn pseudo_life(mods: &[Modifier]) -> Option<(f64, f64)> {
    let flat: Vec<&Modifier> = mods.iter()
        .filter(|m| is_flat_life(m)).collect();
    if flat.is_empty() { return None; }
    // Total maximum Life on trade also sums 2 per Strength
    // when flat Life is present.
    let strength: f64 = mods.iter()
        .filter(|m| is_attribute(m, "Strength"))
        .filter_map(|m| m.value).sum();
    let total: f64 = flat.iter().filter_map(|m| m.value).sum::<f64>()
        + strength * 2.0;
    if total <= 0.0 { return None; }
    let tier_floor: f64 = flat.iter()
        .filter_map(|m| m.range.map(|(lo, _)| lo)).sum();
    Some((total, (total * 0.9).floor().max(tier_floor).min(total)))
}
/// EE2 pseudo total increased maximum Energy Shield row (Woe
/// Beads Gold Amulet: prefix 29% tier 4, range 27-32, checked
/// as pseudo min 27 while the desecrated 46% increased Energy
/// Shield from Equipped Body Armour stayed unchecked; ours
/// left the tier 4 prefix unchecked, checked the desecrated
/// roll, and matched 0 against EE2 matched 10). Only the
/// global "increased maximum Energy Shield" text collapses;
/// local armour "increased Energy Shield" never does.
pub fn is_increased_max_es(m: &Modifier) -> bool {
    m.name.contains("increased maximum Energy Shield")
        && !m.all_origins().contains(&Origin::Rune)
}
/// EE2 pseudo total attribute row: Strength, Dexterity and
/// Intelligence always collapse to one total row, unchecked
/// on entry (Bramble Strike 32 total Dexterity min 31,
/// Rage Ward 25 total Strength min 25). Hybrid rolls count
/// for both sides ("+20 to Strength and Dexterity") and
/// "+# to all Attributes" counts for every total, matching
/// what the official pseudo_total_* stats sum on trade.
pub fn is_attribute(m: &Modifier, attribute: &str) -> bool {
    if m.all_origins().contains(&Origin::Rune) { return false; }
    m.name.contains("to all Attributes")
        || m.name.contains(&format!("to {attribute}"))
        || (m.name.contains(" to ")
            && m.name.contains(&format!("and {attribute}")))
}
pub fn pseudo_attribute(mods: &[Modifier], attribute: &str)
    -> Option<(f64, f64)> {
    let flat: Vec<&Modifier> = mods.iter()
        .filter(|m| is_attribute(m, attribute)).collect();
    if flat.is_empty() { return None; }
    let total: f64 = flat.iter().filter_map(|m| m.value).sum();
    if total <= 0.0 { return None; }
    let tier_floor: f64 = flat.iter()
        .filter_map(|m| m.range.map(|(lo, _)| lo)).sum();
    Some((total, (total * 0.9).floor().max(tier_floor).min(total)))
}
pub fn pseudo_es(mods: &[Modifier]) -> Option<(f64, f64)> {
    let inc: Vec<&Modifier> = mods.iter()
        .filter(|m| is_increased_max_es(m)).collect();
    if inc.is_empty() { return None; }
    let total: f64 = inc.iter().filter_map(|m| m.value).sum();
    if total <= 0.0 { return None; }
    let tier_floor: f64 = inc.iter()
        .filter_map(|m| m.range.map(|(lo, _)| lo)).sum();
    Some((total, (total * 0.9).floor().max(tier_floor).min(total)))
}
pub fn pseudo_resistance_for(mods: &[Modifier], item_class: &str)
    -> Option<(f64, f64)> {
    let res: Vec<&Modifier> = mods.iter()
        .filter(|m| is_elemental_resistance(m)).collect();
    if res.is_empty() { return None; }
    let total: f64 = res.iter().map(|m| elemental_contribution(m)).sum();
    // A negative total is not a pseudo comparable: Doryani's
    // -33% Lightning Resistance read as -33% total Elemental
    // Resistance at min 0, a filter the item itself fails.
    // Explicit resistance rows carry negative rolls instead.
    if total <= 0.0 { return None; }
    let min = if matches!(item_class, "Body Armours" | "Helmets" | "Boots") {
        (total - 1.0).max(0.0)
    } else {
        // EE2 pseudo min keeps the summed tier floors (Woe
        // Beads: lightning 37 + cold 25 = 62 total, EE2 min
        // 57, ours floored 90% to 55). Components without a
        // known range fall back to their 90% floor, and the
        // result never drops below the 90% total floor.
        let tier_floor: f64 = res.iter().map(|m| {
            let lo = m.range.map(|(lo, _)| lo)
                .unwrap_or_else(|| (m.value.unwrap_or(0.0) * 0.9).floor());
            if m.name.contains("all Elemental Resistances")
                || m.name.contains("to all Resistances") { lo * 3.0 } else { lo }
        }).sum();
        (total * 0.9).floor().max(tier_floor).min(total)
    };
    Some((total, min))
}
/// Pseudo total Chaos Resistance component: explicit,
/// implicit, fractured and desecrated chaos resistance plus
/// all-resistances, never maximum chaos resistance and
/// never a rune roll (a rune-only chaos total starts off).
pub fn is_chaos_resistance(m: &Modifier) -> bool {
    m.value.is_some()
        && !m.name.contains("Maximum")
        && (m.name.contains("Chaos Resistance")
            || m.name.contains("to all Resistances"))
        && !m.all_origins().contains(&Origin::Rune)
}
pub fn pseudo_chaos_resistance(mods: &[Modifier])
    -> Option<(f64, f64)> {
    let parts: Vec<&Modifier> = mods.iter()
        .filter(|m| is_chaos_resistance(m)).collect();
    if parts.is_empty() { return None; }
    let total: f64 = parts.iter().filter_map(|m| m.value).sum();
    if total <= 0.0 { return None; }
    Some((total, total))
}
/// Pseudo increased Movement Speed component. An
/// implicit-only movement roll is base identity and never
/// becomes a pseudo row.
pub fn is_movement_speed(m: &Modifier) -> bool {
    m.value.is_some()
        && m.name.contains("increased Movement Speed")
        && !m.all_origins().contains(&Origin::Rune)
}
pub fn pseudo_movement_speed(mods: &[Modifier])
    -> Option<(f64, f64)> {
    let parts: Vec<&Modifier> = mods.iter()
        .filter(|m| is_movement_speed(m)).collect();
    if parts.iter().all(|m| m.all_origins()
        .contains(&Origin::Implicit)) {
        return None;
    }
    let total: f64 = parts.iter().filter_map(|m| m.value).sum();
    if total <= 0.0 { return None; }
    Some((total, total))
}
/// Context is item class, optionally "Class|Base" when the
/// base selects a stat variant, Overseer Tablet above all.
fn split_context(context: &str) -> (&str, &str) {
    match context.split_once('|') {
        Some((class, base)) => (class, base),
        None => (context, ""),
    }
}

/// Official tablet template aliases. The game prints plural
/// counts, "2 additional Rare Chests", while official stat
/// text is singular "an additional Rare Chest" with the
/// count as value. Strongbox, Essence, Shrine and Azmeri
/// Spirit have a generic and a powerful Map Boss variant:
/// non Overseer searches generic, Overseer singular is
/// ambiguous and searches both as an OR group.
fn tablet_template_aliases(template: &str, base: &str) -> Vec<String> {
    let overseer = base == "Overseer Tablet";
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| if !out.contains(&s) { out.push(s) };
    for (plural, singular) in [
        ("# additional rare chests", "an additional rare chest"),
        ("# additional essences", "an additional essence"),
        ("# additional shrines", "an additional shrine"),
        ("# additional summoning circles",
         "an additional summoning circle"),
        ("# additional times", "an additional time"),
        ("# additional rare monsters", "an additional rare monster"),
        ("# additional azmeri spirits", "# additional azmeri spirit"),
        ("# additional random modifiers", "# additional random modifier"),
        ("# additional rogue exiles", "# additional rogue exile"),
        ("# additional clasped hands", "# additional clasped hand"),
        ("# additional remnants", "# additional remnant"),
    ] {
        if template.contains(plural) {
            push(template.replace(plural, singular));
        }
    }
    if template.contains("an additional strongbox") && !overseer {
        push(template.replace("an additional strongbox",
                              "# additional strongboxes"));
    }
    if template.contains("# additional strongboxes") && overseer {
        push(template.replace("# additional strongboxes",
                              "an additional strongbox"));
    }
    if template.contains("an additional azmeri spirit") && !overseer {
        push(template.replace("an additional azmeri spirit",
                              "# additional azmeri spirit"));
    }
    if template.contains("an additional abyss")
        && !template.contains("abysses") {
        push(template.replace("an additional abyss",
                              "# additional abysses"));
    }
    out
}

fn negate_template(template: &str) -> Option<String> {
    let t = template.replace(" reduced ", " increased ")
        .replace(" less ", " more ")
        .replace(" slower ", " faster ");
    if t != template { Some(t) } else { None }
}

impl StatIndex {
    pub fn from_stats_json(v: &Value) -> Self {
        let mut by_template: HashMap<String, Vec<StatDef>> = HashMap::new();
        if let Some(groups) = v["result"].as_array() {
            let mut total = 0usize;
            for g in groups.iter().take(64) {
                let kind = g["id"].as_str().unwrap_or("");
                if kind.len() > 64 { continue; }
                if let Some(entries) = g["entries"].as_array() {
                    for e in entries.iter().take(8192) {
                        if total >= 32768 { break; }
                        if let (Some(id), Some(text)) = (e["id"].as_str(), e["text"].as_str()) {
                            if id.len() > 256 || text.len() > 512 { continue; }
                            total += 1;
                            // Entry type for runes is "augment" while the
                            // group id is "rune"; keep the group id so the
                            // origin preference above matches.
                            by_template.entry(normalize_template(text)).or_default()
                                .push(StatDef { id: id.into(), text: text.into(), kind: kind.to_string() });
                        }
                    }
                }
            }
        }
        Self { by_template }
    }

    pub fn len(&self) -> usize { self.by_template.values().map(|v| v.len()).sum() }
    pub fn is_empty(&self) -> bool { self.by_template.is_empty() }

    /// Map one modifier to a trade stat id, honouring its origin so a
    /// fractured/desecrated/rune roll searches that exact stat family.
    pub fn map_modifier(&self, m: &Modifier) -> Option<String> {
        self.map_modifier_for(m, "")
    }
    /// Armour/weapon local defence stats: trade text carries a
    /// "(Local)" suffix the item text never shows. Flat ES on
    /// gloves is explicit.stat_4052037485 "# to maximum Energy
    /// Shield (Local)"; the plain template matched the GLOBAL
    /// stat_3489782002, which no glove has, so Bramble Claw
    /// matched 0 (Leonardo v0.1.43). Same for Armour/Evasion/
    /// Accuracy flat and increased Armour/Evasion, weapon
    /// Attack Speed / Critical Hit Chance / Block.
    pub fn map_modifier_for(&self, m: &Modifier, context: &str) -> Option<String> {
        let (item_class, base) = split_context(context);
        // Allocates notable is an option stat: official text
        // "Allocates #" never matches the printed name, so it
        // stayed New and marking it searched nothing. Query
        // id carries the notable option value after a pipe.
        if let Some(notable) = crate::anointment::notable_of(&m.name) {
            if let Some(option) = crate::anointment::option_value(notable) {
                let kind = if m.has_origin(&Origin::Fractured) {
                    "fractured"
                } else if m.has_origin(&Origin::Crafted) {
                    "crafted"
                } else if m.all_origins().iter().any(|o| matches!(o,
                    Origin::Prefix | Origin::Suffix)) {
                    "explicit"
                } else { "enchant" };
                return Some(format!("{kind}.stat_2954116742|{option}"));
            }
        }
        // Unique flask/charm Duration prints generic, but
        // official trade text splits the local stat by
        // class and neither template is in data/stats.
        // Forsaken Bangle live 2026-12-27: unmapped
        // Duration searched all 2749 copies from 8
        // Exalted, charm id at min 18 found 1918 from 10.
        // Charm Effect Duration is a different suffix stat
        // and zeroed the same search.
        if normalize_template(&m.name) == "#% increased duration" {
            if item_class == "Charms" {
                return Some("explicit.stat_2541588185".into());
            }
            if matches!(item_class,
                "Flasks" | "Life Flasks" | "Mana Flasks") {
                return Some("explicit.stat_1256719186".into());
            }
        }
        // Tablet tribute mods print "costs 27% reduced Tribute"
        // but the official stat text is "costs #% increased
        // Tribute" with a negative roll (Godless Dictate).
        // Alias the template; stat_filters flips the bounds.
        let template = normalize_template(&m.name)
            .replace("costs #% reduced tribute",
                     "costs #% increased tribute")
            // Ghoul Cry: item prints "30% reduced Attribute
            // Requirements", official stat is increased with a
            // negative roll. Unaliased it stayed New/unmapped
            // and out of the search: 61 matched vs EE2 5.
            .replace("#% reduced attribute requirements",
                     "#% increased attribute requirements")
            // Blood Clasp Lament Amulet: item prints "-1 Prefix
            // Modifier allowed", official stat text is "# Prefix
            // Modifier allowed" with a negative roll. Unaliased
            // the checked implicit stayed New/unmapped and out
            // of the search: 2185 matched vs EE2 31.
            .replace("-# prefix modifier allowed",
                     "# prefix modifier allowed")
            .replace("-# suffix modifier allowed",
                     "# suffix modifier allowed")
            // The +-2 bases (Tenebrous, Penumbra) print the
            // plural "Modifiers allowed"; official text is
            // singular only, so plural stayed New/unmapped.
            // Absent (-1/-1) is singular and already covered.
            .replace("-# prefix modifiers allowed",
                     "# prefix modifier allowed")
            .replace("-# suffix modifiers allowed",
                     "# suffix modifier allowed")
            .replace("# prefix modifiers allowed",
                     "# prefix modifier allowed")
            .replace("# suffix modifiers allowed",
                     "# suffix modifier allowed")
            .replace("has # charm slots", "has # charm slot")
            // Display singular "1 use remaining (Tablets)"
            // maps to the official plural pseudo stat text.
            .replace("# use remaining (tablets)",
                     "# uses remaining (tablets)");
        // Tablet implicit prints two lines, official text
        // carries the uses line: "Adds Ritual Altars to a
        // Map \n# use remaining".
        let template = if template.starts_with("adds ")
            && template.ends_with("to a map") {
            format!("{template} # use remaining")
        } else { template };
        if item_class == "Relics" {
            if let Some(cands) = self.by_template.get(&template) {
                if let Some(hit) = cands.iter().find(|c| c.kind == "sanctum") {
                    return Some(hit.id.clone());
                }
            }
        }
        let armour = matches!(item_class, "Helmets" | "Body Armours" | "Gloves"
            | "Boots" | "Shields" | "Tower Shields" | "Crest Shields"
            | "Targes" | "Bucklers" | "Foci" | "Quivers");
        let weapon = matches!(item_class, "Bows" | "Claws" | "Daggers"
            | "Rune Daggers" | "Sceptres" | "Staves" | "Warstaves" | "Quarterstaves" | "Wands"
            | "Crossbows" | "Spears" | "Flails" | "Talismans" | "Traps"
            | "One Hand Axes" | "One Hand Maces" | "One Hand Swords"
            | "Two Hand Axes" | "Two Hand Maces" | "Two Hand Swords");
        let local_template = matches!(template.as_str(),
            "# to maximum energy shield" | "# to armour" | "# to evasion rating"
            | "# to accuracy rating" | "#% increased armour"
            | "#% increased evasion rating" | "#% increased attack speed"
            | "#% to critical hit chance" | "#% increased block chance");
        if (armour || weapon) && local_template {
            if let Some(cands) = self.by_template.get(&format!("{template} (local)")) {
                let mut kinds: Vec<&str> = Vec::new();
                for o in m.all_origins() {
                    for k in preferred_kinds(&o) { if !kinds.contains(k) { kinds.push(k); } }
                }
                for kind in kinds {
                    if let Some(hit) = cands.iter().find(|c| c.kind == kind) {
                        return Some(hit.id.clone());
                    }
                }
                if let Some(hit) = cands.first() { return Some(hit.id.clone()); }
            }
        }
        // Tablet aliases first when base is known: singular
        // Strongbox exact text is the powerful variant, wrong
        // on Delirium and every non Overseer base.
        let mut keys: Vec<String> = Vec::new();
        if base.ends_with(" Tablet") {
            keys.extend(tablet_template_aliases(&template, base));
        }
        keys.push(template.clone());
        if let Some(negated) = negate_template(&template) {
            keys.push(negated);
        }
        let mut kinds: Vec<&str> = Vec::new();
        for o in m.all_origins() {
            for k in preferred_kinds(&o) { if !kinds.contains(k) { kinds.push(k); } }
        }
        for key in &keys {
            let Some(candidates) = self.by_template.get(key) else { continue };
            for kind in &kinds {
                if let Some(hit) = candidates.iter().find(|c| &c.kind == kind) {
                    return Some(hit.id.clone());
                }
            }
            if let Some(hit) = candidates.first() {
                return Some(hit.id.clone());
            }
        }
        None
    }

    pub fn map_modifier_ids_for(&self, m: &Modifier, context: &str) -> Vec<String> {
        let Some(first) = self.map_modifier_for(m, context) else { return Vec::new() };
        let (_class, base) = split_context(context);
        let template = normalize_template(&m.name);
        let mut ids = vec![first];
        let mut kinds: Vec<&str> = Vec::new();
        for o in m.all_origins() { for k in preferred_kinds(&o) { if !kinds.contains(k) { kinds.push(k); } } }
        // Origin families of the same line, plus the local
        // twin of a global stat and the global twin of a
        // local stat: bow Accuracy searches local OR global
        // in one count group, like the Guia comparable.
        // Overseer singular variant mods collect generic and
        // powerful ids, the print does not say which.
        let overseer_variant = base == "Overseer Tablet"
            && ["strongbox", "essence", "shrine", "azmeri spirit"]
                .iter().any(|n| template.contains(n));
        let mut keys = vec![template.clone(), format!("{template} (local)")];
        if base.ends_with(" Tablet") {
            keys.extend(tablet_template_aliases(&template, base));
            if overseer_variant {
                // Generic twin templates for the OR group.
                keys.push(template.replace("an additional strongbox",
                    "# additional strongboxes"));
                keys.push(template.replace("an additional azmeri spirit",
                    "# additional azmeri spirit"));
            }
        }
        for key in keys {
            if let Some(cands) = self.by_template.get(&key) {
                for kind in &kinds {
                    for c in cands.iter().filter(|c| &c.kind == kind) {
                        if !ids.contains(&c.id)
                            && (overseer_variant
                                || !ids.iter().any(|id| {
                                    cands.iter().any(|x| &x.id == id
                                        && &x.kind == kind)
                                })) {
                            ids.push(c.id.clone());
                        }
                        if !overseer_variant { break; }
                    }
                }
            }
        }
        ids
    }

    /// Exact granted-skill filter. Official stats carry a
    /// dedicated skill family, e.g. skill.purity_of_ice with
    /// text "Grants Skill: Level # Purity of Ice"; the level is
    /// pinned min=max so a Level 12 belt never compares against
    /// another level. Falls back to the plain explicit
    /// "Grants Skill: <name>" stat when no level is known.
    pub fn granted_skill_filter(&self, skill: &str, level: Option<u32>) -> Option<Value> {
        let templates = match level {
            Some(_) => vec![
                normalize_template(&format!("Grants Skill: Level # {skill}")),
                normalize_template(&format!("Grants Skill: {skill}")),
            ],
            None => vec![normalize_template(&format!("Grants Skill: {skill}"))],
        };
        for template in templates {
            let Some(candidates) = self.by_template.get(&template) else { continue };
            let hit = ["skill", "explicit", "implicit"].iter()
                .find_map(|kind| candidates.iter().find(|c| c.kind == *kind))
                .or_else(|| candidates.first())?;
            let value = match level {
                Some(l) if hit.kind == "skill" => json!({ "min": l, "max": l }),
                _ => json!({}),
            };
            return Some(json!({ "id": hit.id, "value": value, "disabled": false }));
        }
        None
    }

    /// EE2 Elemental DPS type chips: selecting Fire +
    /// Lightning searches the edps number plus a trade NOT
    /// group excluding every other element's flat weapon
    /// damage, in every origin family it can arrive by
    /// (explicit, implicit, crafted, desecrated, fractured,
    /// enchant, rune). Any, or all three types, excludes
    /// nothing. Global "to Attacks"/"to Spells" rolls never
    /// enter: they do not feed weapon Elemental DPS.
    pub fn elemental_damage_not_filters(&self,
        selected: &[String]) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for element in ["Fire", "Cold", "Lightning"] {
            if selected.iter().any(|s| s == element) { continue; }
            let template = normalize_template(
                &format!("Adds # to # {element} Damage"));
            let Some(candidates) = self.by_template.get(&template)
                else { continue };
            for c in candidates {
                if matches!(c.kind.as_str(), "pseudo" | "sanctum") {
                    continue;
                }
                if out.iter().any(|f| f["id"] == c.id) { continue; }
                out.push(json!({ "id": c.id, "value": {},
                    "disabled": false }));
            }
        }
        out
    }

    /// Trade stat filters for enabled modifiers only, with Min/Max wired.
    /// Disabled means excluded from the search. Unmapped (New) modifiers
    /// are returned separately so the UI can say they stayed out, never
    /// silently dropped.
    pub fn stat_filters(&self, mods: &[Modifier]) -> (Vec<Value>, Vec<String>) {
        self.stat_filters_pseudo(mods, true, None)
    }
    pub fn stat_filters_pseudo(&self, mods: &[Modifier], pseudo_enabled: bool,
                               pseudo_min: Option<f64>) -> (Vec<Value>, Vec<String>) {
        self.stat_filters_pseudo_for(mods, pseudo_enabled, pseudo_min, true, None, true, None, true, None, true, None, true, None, &[], "")
    }
    pub fn stat_filters_pseudo_for(&self, mods: &[Modifier], pseudo_enabled: bool,
                               pseudo_min: Option<f64>, pseudo_mana_enabled: bool,
                               pseudo_mana_min: Option<f64>,
                               pseudo_es_enabled: bool,
                               pseudo_es_min: Option<f64>,
                               pseudo_life_enabled: bool,
                               pseudo_life_min: Option<f64>,
                               pseudo_chaos_enabled: bool,
                               pseudo_chaos_min: Option<f64>,
                               pseudo_movement_enabled: bool,
                               pseudo_movement_min: Option<f64>,
                               attributes: &[(&str, bool, Option<f64>)],
                               item_class: &str) -> (Vec<Value>, Vec<String>) {
        let (filters, _groups, unmapped) = self.stat_groups_pseudo_for(mods, pseudo_enabled, pseudo_min, pseudo_mana_enabled, pseudo_mana_min, pseudo_es_enabled, pseudo_es_min, pseudo_life_enabled, pseudo_life_min, pseudo_chaos_enabled, pseudo_chaos_min, pseudo_movement_enabled, pseudo_movement_min, attributes, item_class, true);
        (filters, unmapped)
    }
    pub fn stat_groups_pseudo_for(&self, mods: &[Modifier], pseudo_enabled: bool,
                               pseudo_min: Option<f64>, pseudo_mana_enabled: bool,
                               pseudo_mana_min: Option<f64>,
                               pseudo_es_enabled: bool,
                               pseudo_es_min: Option<f64>,
                               pseudo_life_enabled: bool,
                               pseudo_life_min: Option<f64>,
                               pseudo_chaos_enabled: bool,
                               pseudo_chaos_min: Option<f64>,
                               pseudo_movement_enabled: bool,
                               pseudo_movement_min: Option<f64>,
                               attributes: &[(&str, bool, Option<f64>)],
                               context: &str,
                               emit_disabled_pseudos: bool)
        -> (Vec<Value>, Vec<Value>, Vec<String>) {
        let (item_class, base) = split_context(context);
        // Merge duplicate stat ids (hybrid prefixes: two Armour and
        // Evasion rolls are one total stat on trade). Two filters with
        // the same id can AND into an impossible query returning 0.
        let mut merged: Vec<(String, Option<f64>, Option<f64>, bool)> = Vec::new();
        let mut or_groups: Vec<Value> = Vec::new();
        let mut unmapped = Vec::new();
        // EE2 Fate Nail: cold+lightning collapse into pseudo total
        // elemental resistance (58 -> min 52), separate AND zeroed.
        // Exact types stay displayed; search uses total when 2+ types.
        let res: Vec<&Modifier> = mods.iter()
            .filter(|m| is_elemental_resistance(m)).collect();
        let use_pseudo = pseudo_enabled
            && pseudo_resistance_for(mods, item_class).is_some();
        if use_pseudo {
            let total: f64 = res.iter().map(|m| elemental_contribution(m)).sum();
            let id = self.by_template.values().flatten()
                .find(|c| c.kind=="pseudo" && c.id.contains("total_elemental_resistance"))
                .map(|c| c.id.clone())
                .unwrap_or_else(|| "pseudo.pseudo_total_elemental_resistance".into());
            let default_min = pseudo_resistance_for(mods, item_class)
                .map(|(_, m)| m).unwrap_or_else(|| (total * 0.9).floor());
            merged.push((id, Some(pseudo_min.unwrap_or(default_min)), None, false));
        } else if emit_disabled_pseudos {
            if let Some((total, _)) = pseudo_resistance_for(mods, item_class) {
                merged.push(("pseudo.pseudo_total_elemental_resistance".into(),
                    Some(pseudo_min.unwrap_or(total)), None, true));
            }
        }
        let mana_total = pseudo_mana(mods);
        let mana_pseudo = if pseudo_mana_enabled { mana_total } else { None };
        if let Some((_, default_min)) = mana_pseudo {
            let id = self.by_template.values().flatten()
                .find(|c| c.kind=="pseudo" && c.id=="pseudo.pseudo_total_mana")
                .map(|c| c.id.clone())
                .unwrap_or_else(|| "pseudo.pseudo_total_mana".into());
            merged.push((id, Some(pseudo_mana_min.unwrap_or(default_min)), None, false));
        } else if emit_disabled_pseudos {
            if let Some((total, _)) = mana_total {
                merged.push(("pseudo.pseudo_total_mana".into(),
                    Some(pseudo_mana_min.unwrap_or(total)), None, true));
            }
        }
        let life_total = pseudo_life(mods);
        let life_pseudo = if pseudo_life_enabled { life_total } else { None };
        if let Some((_, default_min)) = life_pseudo {
            let id = self.by_template.values().flatten()
                .find(|c| c.kind=="pseudo" && c.id=="pseudo.pseudo_total_life")
                .map(|c| c.id.clone())
                .unwrap_or_else(|| "pseudo.pseudo_total_life".into());
            merged.push((id, Some(pseudo_life_min.unwrap_or(default_min)), None, false));
        } else if emit_disabled_pseudos {
            if let Some((total, _)) = life_total {
                merged.push(("pseudo.pseudo_total_life".into(),
                    Some(pseudo_life_min.unwrap_or(total)), None, true));
            }
        }
        let es_total = pseudo_es(mods);
        let es_pseudo = if pseudo_es_enabled { es_total } else { None };
        if let Some((_, default_min)) = es_pseudo {
            let id = self.by_template.values().flatten()
                .find(|c| c.kind=="pseudo" && c.id=="pseudo.pseudo_increased_energy_shield")
                .map(|c| c.id.clone())
                .unwrap_or_else(|| "pseudo.pseudo_increased_energy_shield".into());
            merged.push((id, Some(pseudo_es_min.unwrap_or(default_min)), None, false));
        } else if emit_disabled_pseudos {
            if let Some((total, _)) = es_total {
                merged.push(("pseudo.pseudo_increased_energy_shield".into(),
                    Some(pseudo_es_min.unwrap_or(total)), None, true));
            }
        }
        let chaos_total = pseudo_chaos_resistance(mods);
        let chaos_pseudo = if pseudo_chaos_enabled {
            chaos_total } else { None };
        if let Some((total, _)) = chaos_pseudo {
            merged.push(("pseudo.pseudo_total_chaos_resistance".into(),
                Some(pseudo_chaos_min.unwrap_or(total)), None, false));
        } else if emit_disabled_pseudos {
            if let Some((total, _)) = chaos_total {
                merged.push(("pseudo.pseudo_total_chaos_resistance".into(),
                    Some(pseudo_chaos_min.unwrap_or(total)), None, true));
            }
        }
        let movement_total = pseudo_movement_speed(mods);
        let movement_pseudo = if pseudo_movement_enabled {
            movement_total } else { None };
        if let Some((total, _)) = movement_pseudo {
            merged.push(("pseudo.pseudo_increased_movement_speed".into(),
                Some(pseudo_movement_min.unwrap_or(total)), None, false));
        } else if emit_disabled_pseudos {
            if let Some((total, _)) = movement_total {
                merged.push(("pseudo.pseudo_increased_movement_speed".into(),
                    Some(pseudo_movement_min.unwrap_or(total)), None, true));
            }
        }
        let mut attribute_pseudos: Vec<&str> = Vec::new();
        for (attribute, enabled, min) in attributes {
            let Some((total, default_min)) = pseudo_attribute(mods, attribute)
                else { continue };
            if *enabled { attribute_pseudos.push(attribute); }
            else if !emit_disabled_pseudos
                || (*attribute == "Strength" && life_total.is_some())
                || (*attribute == "Intelligence" && mana_total.is_some()) {
                continue;
            }
            let id = format!(
                "pseudo.pseudo_total_{}", attribute.to_lowercase());
            merged.push((id,
                Some(min.unwrap_or(if *enabled { default_min } else { total })),
                None, !enabled));
        }
        if emit_disabled_pseudos {
            // Flat ES total row stays disabled beside the
            // explicit line, like the Guia comparable.
            let flat_es: f64 = mods.iter()
                .filter(|m| m.name.contains("to maximum Energy Shield")
                    && !m.all_origins().contains(&Origin::Rune))
                .filter_map(|m| m.value).sum();
            if flat_es > 0.0 {
                merged.push(("pseudo.pseudo_total_energy_shield".into(),
                    Some(flat_es), None, true));
            }
        }
        for m in mods.iter() {
            // Socket count identity lives in equipment
            // filters, never a stat or New row.
            if crate::parser::is_socket_count_mod(&m.name) { continue; }
            if use_pseudo && is_elemental_resistance(m) { continue; }
            if mana_pseudo.is_some() && is_flat_mana(m) { continue; }
            if es_pseudo.is_some() && is_increased_max_es(m) { continue; }
            if life_pseudo.is_some() && is_flat_life(m) { continue; }
            if chaos_pseudo.is_some() && is_chaos_resistance(m) { continue; }
            if movement_pseudo.is_some() && is_movement_speed(m) { continue; }
            if attribute_pseudos.iter().any(|a| is_attribute(m, a)) { continue; }
            // Strength inside pseudo total Life and
            // Intelligence inside pseudo total Mana stay
            // hidden, explicit line included.
            if !m.enabled && ((life_total.is_some()
                    && is_attribute(m, "Strength"))
                || (mana_total.is_some()
                    && is_attribute(m, "Intelligence"))) {
                continue;
            }
            // Waystone explicit mods are hidden in the Guia
            // comparable, never disabled rows on the site.
            if item_class == "Waystones" && !m.enabled
                && !m.all_origins().iter().any(|o| matches!(o,
                    Origin::Desecrated | Origin::Implicit)) {
                continue;
            }
            match self.map_modifier_for(m, context) {
                Some(id) => {
                    // Merge only the SAME full stat id (hybrid
                    // duplicate rolls). Implicit cast 10 min 9 and
                    // explicit cast 20 min 19 stay separate EE2
                    // filters; summing into explicit min 27 matched
                    // only 1 ring at 350 Divine (Leonardo v0.1.36).
                    // Reduced tribute: min 27 reduced means the
                    // increased-tribute stat is at most -27, so
                    // bounds flip sign and swap sides.
                    let (fmin, fmax) = if m.name.starts_with("Adds ")
                        && m.name.ends_with("to a Map") {
                        (mods.iter()
                            .find(|u| crate::parser::is_tablet_uses_mod(u))
                            .and_then(|u| u.value), None)
                    } else if {
                        // Negate wording mapped through the
                        // increased or more official template:
                        // bounds flip sign and swap sides. An
                        // exact official reduced template keeps
                        // normal bounds.
                        let t = normalize_template(&m.name);
                        negate_template(&t).map(|n| {
                            !self.by_template.contains_key(&t)
                                && self.by_template.contains_key(&n)
                        }).unwrap_or(false)
                        || m.name.to_lowercase().contains("reduced tribute")
                        || m.name.to_lowercase()
                            .contains("reduced attribute requirements")
                    } {
                        (m.max.map(|v| -v), m.min.map(|v| -v))
                    } else { (m.min, m.max) };
                    let special = m.all_origins().iter().any(|o| matches!(o, Origin::Fractured|Origin::Desecrated|Origin::Crafted|Origin::Breach|Origin::Enchant|Origin::Corrupted));
                    // Local/global twin stats (bow Accuracy)
                    // also search as one OR count group.
                    let local_twin = item_class != "Relics" && matches!(
                        normalize_template(&m.name).as_str(),
                        "# to maximum energy shield" | "# to armour"
                        | "# to evasion rating" | "# to accuracy rating"
                        | "#% increased armour" | "#% increased evasion rating"
                        | "#% increased attack speed"
                        | "#% to critical hit chance"
                        | "#% increased block chance");
                    let overseer_variant = base == "Overseer Tablet"
                        && ["strongbox", "essence", "shrine",
                            "azmeri spirit"].iter()
                            .any(|n| m.name.to_lowercase().contains(n));
                    if m.enabled && (special || local_twin
                        || overseer_variant) {
                        let ids = self.map_modifier_ids_for(m, context);
                        if ids.len() > 1 {
                            // Duplicate special rolls sum
                            // before the family OR: one
                            // count group at the summed
                            // min, never two groups the
                            // same listing stat can satisfy
                            // separately.
                            let existing = or_groups.iter_mut().find(|g| {
                                g["filters"].as_array().map(|fs| {
                                    fs.len() == ids.len() && fs.iter()
                                        .all(|f| f["id"].as_str()
                                            .map(|id| ids.iter()
                                                .any(|x| x == id))
                                            .unwrap_or(false))
                                }).unwrap_or(false)
                            });
                            if let Some(g) = existing {
                                if let Some(fs) = g["filters"]
                                    .as_array_mut() {
                                    for f in fs {
                                        if let Some(min) = fmin {
                                            let old = f["value"]["min"]
                                                .as_f64().unwrap_or(0.0);
                                            f["value"]["min"] =
                                                json!(old + min);
                                        }
                                        if let Some(max) = fmax {
                                            let old = f["value"]["max"]
                                                .as_f64().unwrap_or(0.0);
                                            f["value"]["max"] =
                                                json!(old + max);
                                        }
                                    }
                                }
                            } else {
                                let mut value = json!({});
                                if let Some(min) = fmin { value["min"] = json!(min); }
                                if let Some(max) = fmax { value["max"] = json!(max); }
                                or_groups.push(json!({"type":"count","value":{"min":1},"filters":ids.into_iter().map(|id| json!({"id":id,"value":value.clone(),"disabled":false})).collect::<Vec<_>>()}));
                            }
                            continue;
                        }
                    }
                    // Disabled local twin rows carry the global
                    // id on the site, enabled rows search the
                    // local OR global count group above.
                    let id = if !m.enabled && local_twin
                        && m.all_origins().iter().all(|o| matches!(o,
                            Origin::Prefix | Origin::Suffix)) {
                        self.map_modifier_ids_for(m, context)
                            .into_iter().nth(1).unwrap_or(id)
                    } else { id };
                    if let Some(e) = merged.iter_mut().find(|e| e.0 == id && e.3 == !m.enabled) {
                        e.1 = match (e.1, fmin) { (Some(a), Some(b)) => Some(a + b), (a, b) => a.or(b) };
                        e.2 = match (e.2, fmax) { (Some(a), Some(b)) => Some(a + b), (a, b) => a.or(b) };
                    } else { merged.push((id, fmin, fmax, !m.enabled)); }
                }
                None => if m.enabled { unmapped.push(m.raw.clone()) },
            }
        }
        let filters = merged.into_iter().map(|(id, min, max, disabled)| {
            let mut value = json!({});
            if let Some(min) = min { value["min"] = json!(min); }
            if let Some(max) = max { value["max"] = json!(max); }
            json!({ "id": id, "value": value, "disabled": disabled })
        }).collect();
        (filters, or_groups, unmapped)
    }
}

/// Tablet New mod guard: a modifier with no official stat
/// id never starts checked and never enters the query, the
/// banner says price ignores it (Voidtouched Myth Rare
/// Chests, Leonardo 2026-12-27). Uses pseudo always maps
/// by its fixed pseudo id, never unchecks here.
pub fn uncheck_unmapped_tablet_mods(
    item: &mut crate::parser::Item, index: &StatIndex) {
    if item.item_class != "Tablets"
        && !item.base.trim().ends_with(" Tablet") { return; }
    let context = format!("{}|{}", item.item_class, item.base);
    for m in &mut item.modifiers {
        if m.enabled && !crate::parser::is_tablet_uses_mod(m)
            && index.map_modifier_for(m, &context).is_none() {
            m.enabled = false;
        }
    }
}

pub fn cache_path() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from)
        .unwrap_or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config"))
            .unwrap_or_else(|_| PathBuf::from(".")));
    base.join("VaalValue").join("stats-cache-v2.json")
}

static INDEX_CACHE: std::sync::Mutex<Option<(std::time::Instant,
    std::sync::Arc<StatIndex>)>> = std::sync::Mutex::new(None);
static INDEX_FLIGHT: std::sync::Mutex<()> = std::sync::Mutex::new(());
static INDEX_FAILURE: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

fn cached_stat_index() -> Option<std::sync::Arc<StatIndex>> {
    INDEX_CACHE.lock().ok().and_then(|cache| {
        cache.as_ref().and_then(|(at, idx)| {
            (at.elapsed() < std::time::Duration::from_secs(24 * 3600))
                .then(|| idx.clone())
        })
    })
}
fn stale_stat_index() -> Option<std::sync::Arc<StatIndex>> {
    if let Ok(cache) = INDEX_CACHE.lock() {
        if let Some((_, idx)) = &*cache { return Some(idx.clone()); }
    }
    let v = read_stats_cache(&cache_path())?;
    let idx = StatIndex::from_stats_json(&v);
    (!idx.is_empty()).then(|| std::sync::Arc::new(idx))
}

/// Fetch stats, cache to disk, fall back to the cache when offline.
/// Cache is considered fresh for 24h so a new league's stats arrive
/// alone. Single-flight with a five minute negative cache: two
/// workers with a stale file used to fetch data/stats twice, and
/// a failed fetch repeated on every Ctrl+D.
pub fn load_stat_index() -> Option<std::sync::Arc<StatIndex>> {
    if let Some(idx) = cached_stat_index() { return Some(idx); }
    let _flight = INDEX_FLIGHT.lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(idx) = cached_stat_index() { return Some(idx); }
    if INDEX_FAILURE.lock().ok()
        .and_then(|failure| *failure)
        .is_some_and(|at| at.elapsed()
            < std::time::Duration::from_secs(300)) {
        crate::log::log("data-stats skipped, negative cache");
        return stale_stat_index();
    }
    let (loaded, network_failed) = load_stat_index_uncached();
    let loaded = loaded.map(std::sync::Arc::new);
    if network_failed {
        if let Ok(mut failure) = INDEX_FAILURE.lock() {
            *failure = Some(std::time::Instant::now());
        }
    } else if let Ok(mut failure) = INDEX_FAILURE.lock() {
        *failure = None;
    }
    if let Some(idx) = &loaded {
        // A stale index served after a failed refresh keeps an
        // expired memory timestamp, so the negative cache window
        // is the only thing delaying the next real refresh.
        let at = if network_failed {
            std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(24 * 3600))
                .unwrap_or_else(std::time::Instant::now)
        } else {
            std::time::Instant::now()
        };
        if let Ok(mut cache) = INDEX_CACHE.lock() {
            *cache = Some((at, idx.clone()));
        }
    }
    loaded
}
/// Startup prewarm, disk only: parse a fresh stats cache into
/// memory before the first Ctrl+D, with no trade request at
/// all. A stale or missing cache is left alone here, the
/// search path refreshes it exactly as before, so prewarm
/// never spends GGG budget or blocks behind the trade queue.
pub fn prewarm_stat_index_from_disk() -> bool {
    if let Ok(cache) = INDEX_CACHE.lock() {
        if cache.as_ref().is_some_and(|(at, _)|
            at.elapsed() < std::time::Duration::from_secs(24 * 3600)) {
            return true;
        }
    }
    let path = cache_path();
    let fresh = std::fs::metadata(&path).and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok())
        .map(|age| age.as_secs() < 24 * 3600).unwrap_or(false);
    if !fresh { return false; }
    let Some(v) = read_stats_cache(&path) else { return false };
    let idx = StatIndex::from_stats_json(&v);
    if idx.is_empty() { return false; }
    if let Ok(mut cache) = INDEX_CACHE.lock() {
        *cache = Some((std::time::Instant::now(), std::sync::Arc::new(idx)));
    }
    true
}
fn read_stats_cache(path: &PathBuf) -> Option<Value> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?
        .take(crate::trade::MAX_TRADE_RESPONSE_BYTES as u64 + 1)
        .read_to_end(&mut bytes).ok()?;
    if bytes.len() > crate::trade::MAX_TRADE_RESPONSE_BYTES { return None; }
    serde_json::from_slice(&bytes).ok()
}
fn load_stat_index_uncached() -> (Option<StatIndex>, bool) {
    let path = cache_path();
    // Lazy disk cache: any existing cache is used as-is in the
    // search path. Refreshing data/stats right before the first
    // search spent trade budget and helped 429 the first request.
    // Fresh only under 24h: the old exists-forever cache never
    // learned new league stats, so Explicit Resistance Modifier
    // magnitudes stayed New/unmapped (Pain Lash, Leonardo).
    // v2 filename also forces one refetch on upgrade.
    let fresh = std::fs::metadata(&path).and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok())
        .map(|age| age.as_secs() < 24 * 3600).unwrap_or(false);
    if fresh {
        if let Some(v) = read_stats_cache(&path) {
            let idx = StatIndex::from_stats_json(&v);
            if !idx.is_empty() { return (Some(idx), false); }
        }
    }
    // Through the rate budget queue; during cooldown this sends
    // nothing and the stale disk cache below is used instead.
    if let Ok(crate::trade::TradeResponse { status: 200, body: v, .. }) = crate::trade::trade_get_json(
        "https://www.pathofexile.com/api/trade2/data/stats") {
        let idx = StatIndex::from_stats_json(&v);
        if !idx.is_empty() {
            if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
            let _ = std::fs::write(&path, v.to_string());
            return (Some(idx), false);
        }
    }
    // Offline: stale cache beats no mapping. The failure flag
    // arms the negative cache in the caller.
    let Some(v) = read_stats_cache(&path) else {
        return (None, true);
    };
    let idx = StatIndex::from_stats_json(&v);
    if idx.is_empty() { (None, true) } else { (Some(idx), true) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_item;

    // Fixture trimmed from the live /api/trade2/data/stats payload shape.
    fn fixture() -> StatIndex {
        let v = json!({"result":[
            {"id":"pseudo","label":"Pseudo","entries":[
                {"id":"pseudo.pseudo_total_fire_resistance","text":"+#% total to Fire Resistance","type":"pseudo"}]},
            {"id":"explicit","label":"Explicit","entries":[
                {"id":"explicit.stat_3372524247","text":"#% to Fire Resistance","type":"explicit"},
                {"id":"explicit.stat_4220027924","text":"#% to Cold Resistance","type":"explicit"},
                {"id":"explicit.stat_736967255","text":"#% increased Chaos Damage","type":"explicit"},
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.stat_1050105434","text":"+# to maximum Mana","type":"explicit"},
                {"id":"explicit.stat_3321629045","text":"#% increased Armour and Evasion","type":"explicit"},
                {"id":"explicit.stat_3299347043","text":"+# to maximum Life","type":"explicit"},
                {"id":"explicit.stat_3917489142","text":"#% increased Rarity of Items found","type":"explicit"}]},
            {"id":"fractured","label":"Fractured","entries":[
                {"id":"fractured.stat_2891184298","text":"#% increased Cast Speed","type":"fractured"}]},
            {"id":"rune","label":"Augment","entries":[
                {"id":"rune.stat_4220027924","text":"#% to Cold Resistance","type":"augment"}]},
            {"id":"desecrated","label":"Desecrated","entries":[
                {"id":"desecrated.stat_3372524247","text":"#% to Fire Resistance","type":"desecrated"}]}
        ]});
        StatIndex::from_stats_json(&v)
    }

    const RING: &str = "Item Class: Rings\nRarity: Rare\nBehemoth Gyre\nMnemonic Ring\n--------\nItem Level: 80\n--------\n+40% to Fire Resistance (suffix)\n36% increased Chaos Damage (prefix)\n+207 to maximum Mana (prefix)\n18% increased Cast Speed (suffix)\n+28% to Cold Resistance (suffix)";

    #[test] fn tablet_new_mod_never_starts_checked() {
        let idx = fixture();
        let mut item = parse_item("Item Class: Tablet\nRarity: Rare\nTest\nDelirium Tablet\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nAdds a Mirror of Delirium to a Map\n10 uses remaining\n--------\n{ Prefix Modifier (Tier: 1) }\nMap contains 2 additional Rare Chests\n{ Suffix Modifier (Tier: 1) }\nMap contains an additional Totally New Thing");
        crate::parser::apply_entry_filter_defaults(&mut item);
        for m in &mut item.modifiers { m.enabled = true; }
        uncheck_unmapped_tablet_mods(&mut item, &idx);
        assert!(item.modifiers.iter()
            .find(|m| crate::parser::is_tablet_uses_mod(m))
            .map(|m| m.enabled).unwrap_or(false));
        assert!(!item.modifiers.iter()
            .find(|m| m.name.contains("Totally New"))
            .map(|m| m.enabled).unwrap_or(true),
            "unmapped New mod unchecked: {:?}", item.modifiers);
    }

    #[test] fn tablet_official_aliases_and_overseer_variant() {
        // Official ids verified live 2026-12-27.
        let v = json!({"result":[{"id":"explicit","label":"Explicit","entries":[
            {"id":"explicit.stat_231864447","text":"Map contains an additional Rare Chest","type":"explicit"},
            {"id":"explicit.stat_3240183538","text":"Map contains # additional Strongboxes","type":"explicit"},
            {"id":"explicit.stat_3040603554","text":"Map contains an additional Strongbox","type":"explicit"},
            {"id":"explicit.stat_3962960008","text":"Delirium Encounters in Map are #% more likely to spawn Unique Bosses","type":"explicit"}
        ]}]});
        let idx = StatIndex::from_stats_json(&v);
        let delirium = parse_item("Item Class: Tablet\nRarity: Rare\nVoidtouched Myth\nDelirium Tablet\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\nMap contains 2 additional Rare Chests\n{ Suffix Modifier (Tier: 1) }\nMap contains an additional Strongbox");
        assert_eq!(idx.map_modifier_for(&delirium.modifiers[0],
            "Tablets|Delirium Tablet").as_deref(),
            Some("explicit.stat_231864447"));
        assert_eq!(delirium.modifiers[0].min, Some(2.0));
        assert_eq!(idx.map_modifier_for(&delirium.modifiers[1],
            "Tablets|Delirium Tablet").as_deref(),
            Some("explicit.stat_3240183538"),
            "generic Strongbox off Overseer");
        assert_eq!(delirium.modifiers[1].min, Some(1.0));
        let overseer = parse_item("Item Class: Tablet\nRarity: Rare\nTest\nOverseer Tablet\n--------\nItem Level: 80\n--------\n{ Suffix Modifier (Tier: 1) }\nMap contains an additional Strongbox");
        let ids = idx.map_modifier_ids_for(&overseer.modifiers[0],
            "Tablets|Overseer Tablet");
        assert!(ids.contains(&"explicit.stat_3040603554".to_string()));
        assert!(ids.contains(&"explicit.stat_3240183538".to_string()),
            "Overseer singular OR both: {ids:?}");
    }

    #[test] fn resistances_collapse_to_pseudo_total_ee2() {
        let idx = fixture();
        let item = parse_item(RING);
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let ids: Vec<&str> = filters.iter().filter_map(|f| f["id"].as_str()).collect();
        assert!(ids.iter().any(|i| i.starts_with("pseudo")), "EE2 pseudo total: {ids:?}");
        assert!(!ids.contains(&"explicit.stat_3372524247"), "no separate fire AND: {ids:?}");
    }

    #[test] fn min_max_and_disabled_wired() {
        let idx = fixture();
        let mut item = parse_item(RING);
        item.modifiers[0].min = Some(35.0);
        item.modifiers[0].max = Some(45.0);
        item.modifiers[1].enabled = false; // chaos damage excluded
        let (filters, _) = idx.stat_filters(&item.modifiers);
        let fire = filters.iter().find(|f| f["id"].as_str().unwrap_or("").starts_with("pseudo")).unwrap();
        assert_eq!(fire["value"]["min"], 61.0, "pseudo total 40+28=68, min 90%");
        assert!(filters.iter().any(|f| f["id"] == "explicit.stat_736967255" && f["disabled"] == true));
    }

    #[test] fn fate_nail_duplicate_stat_merges_and_desecrated_explicit() {
        // Fate Nail, Pearl Ring: implicit cast speed + explicit cast
        // speed + desecrated mod. One cast-speed filter, summed mins,
        // desecrated via explicit equivalent, never name search.
        let mut v = json!({"result":[
            {"id":"implicit","label":"Implicit","entries":[
                {"id":"implicit.stat_2891184298","text":"#% increased Cast Speed","type":"implicit"}]},
            {"id":"explicit","label":"Explicit","entries":[
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.stat_736967255","text":"#% increased Chaos Damage","type":"explicit"},
                {"id":"explicit.stat_4220027924","text":"#% to Cold Resistance","type":"explicit"},
                {"id":"explicit.stat_1671376347","text":"#% to Lightning Resistance","type":"explicit"}]},
            {"id":"desecrated","label":"Desecrated","entries":[
                {"id":"desecrated.stat_736967255","text":"#% increased Chaos Damage","type":"desecrated"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n10(8-12)% increased Cast Speed\n{ Prefix Modifier \"Chaotic\" (Tier: 1) }\n36(33-40)% increased Chaos Damage (desecrated)\n{ Suffix Modifier \"of the Skilled\" (Tier: 1) }\n20(17-20)% increased Cast Speed\n{ Suffix Modifier \"of the Ice\" (Tier: 2) }\n+24(21-25)% to Cold Resistance\n{ Suffix Modifier \"of the Storm\" (Tier: 2) }\n+34(31-35)% to Lightning Resistance";
        let mut item = parse_item(t);
        // Desecrated off by default; user re-checks it, then it
        // must search the explicit equivalent.
        for m in item.modifiers.iter_mut() { m.enabled = true; }
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let cast: Vec<_> = filters.iter().filter(|f| f["id"].as_str().unwrap_or("").contains("2891184298")).collect();
        assert_eq!(cast.len(), 2, "implicit and explicit separate EE2: {filters:?}");
        assert!(cast.iter().any(|f| f["id"]=="implicit.stat_2891184298" && f["value"]["min"]==9.0));
        assert!(cast.iter().any(|f| f["id"]=="explicit.stat_2891184298"));
        assert!(filters.iter().any(|f| f["id"]=="pseudo.pseudo_total_elemental_resistance" && f["value"]["min"]==52.0), "pseudo 58 min 52: {filters:?}");
        assert!(!filters.iter().any(|f| f["id"]=="explicit.stat_4220027924" || f["id"]=="explicit.stat_1671376347"), "no separate cold/lightning: {filters:?}");
        let (_filters, groups, _) = idx.stat_groups_pseudo_for(&item.modifiers, true, None, true, None, true, None, true, None, true, None, true, None, &[], &item.item_class, true);
        assert!(groups.iter().any(|g| g["type"]=="count" && g["filters"].as_array().unwrap().iter().any(|f| f["id"]=="explicit.stat_736967255") && g["filters"].as_array().unwrap().iter().any(|f| f["id"]=="desecrated.stat_736967255")), "desecrated OR explicit: {groups:?}");
        let _ = &mut v;
    }
    #[test] fn origin_prefers_its_stat_family() {
        let idx = fixture();
        let t = "Item Class: Body Armours\nRarity: Rare\nX\nSacramental Robe\n--------\nItem Level: 82\n--------\n+18% to Cold Resistance (rune)\n20% increased Cast Speed (fractured)\n+30% to Fire Resistance (desecrated)";
        let item = parse_item(t);
        assert_eq!(idx.map_modifier(&item.modifiers[0]).as_deref(), Some("rune.stat_4220027924"));
        assert_eq!(idx.map_modifier(&item.modifiers[1]).as_deref(), Some("explicit.stat_2891184298"), "fractured searches explicit equivalent");
        assert_eq!(idx.map_modifier(&item.modifiers[2]).as_deref(), Some("explicit.stat_3372524247"), "desecrated searches explicit equivalent");
    }

    #[test] fn light_radius_hybrid_line_maps_official_explicit_stat() {
        // Official data/stats, verified 2026-12-26:
        // explicit.stat_1263695895 "#% increased Light Radius".
        // It only looked New because the hybrid header was
        // consumed by Accuracy Rating, the line before it.
        let v = json!({"result":[
            {"id":"explicit","entries":[
                {"id":"explicit.stat_691932474","text":"# to Accuracy Rating (Local)","type":"explicit"},
                {"id":"explicit.stat_1263695895","text":"#% increased Light Radius","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let item = parse_item("Item Class: Helmets\nRarity: Rare\nRage Ward\nWarmonger Greathelm\n--------\nItem Level: 80\n--------\n{ Suffix Modifier \"of Radiance\" (Tier: 1) }\n+54(41-60) to Accuracy Rating\n15% increased Light Radius");
        assert_eq!(idx.map_modifier_for(&item.modifiers[0], "Helmets").as_deref(),
            Some("explicit.stat_691932474"), "local accuracy");
        let (filters, unmapped) = idx.stat_filters_pseudo_for(
            &item.modifiers, true, None, true, None, true, None,
            true, None, true, None, true, None, &[], "Helmets");
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let light = filters.iter()
            .find(|f| f["id"] == "explicit.stat_1263695895").unwrap();
        assert_eq!(light["value"]["min"], 15.0);
    }

    #[test] fn jewel_enchant_cast_speed_searches_explicit_like_ee2() {
        // Oblivion Essence Sapphire: pseudo ES min 16, enchant
        // cast speed min 2, stun threshold min 9. Ours sent
        // enchant.stat_2891184298 and matched 0; EE2 explicit
        // cast speed matched 217, verified live 2026-12-25.
        let v = json!({"result":[
            {"id":"explicit","entries":[
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"}]},
            {"id":"enchant","entries":[
                {"id":"enchant.stat_2891184298","text":"#% increased Cast Speed","type":"enchant"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Jewels\nRarity: Rare\nOblivion Essence\nSapphire\n--------\nItem Level: 80\n--------\n{ Enchant Modifier \"of Enchanting\" (Tier: 1) }\n3(2-4)% increased Cast Speed";
        let item = parse_item(t);
        assert_eq!(idx.map_modifier(&item.modifiers[0]).as_deref(),
            Some("explicit.stat_2891184298"));
    }

    #[test] fn unknown_mod_unmapped_not_dropped() {
        let idx = fixture();
        let t = "Item Class: Rings\nRarity: Rare\nX\nGold Ring\n--------\nItem Level: 80\n--------\n+12 to Quantum Flux Resonance";
        let item = parse_item(t);
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(filters.is_empty());
        assert_eq!(unmapped.len(), 1);
        assert!(unmapped[0].contains("Quantum Flux"));
    }

    #[test] fn normalize_templates() {
        assert_eq!(normalize_template("+40% to Fire Resistance"),
                   normalize_template("#% to Fire Resistance"));
        assert_eq!(normalize_template("36% increased Chaos Damage"),
                   "#% increased chaos damage");
    }

    #[test] fn dire_crown_mods_all_map() {
        let idx = fixture();
        let t = "Item Class: Helmets\nRarity: Rare\nDire Crown\nCryptic Helm\n--------\nArmour: 400 (augmented)\nEvasion Rating: 364 (augmented)\n--------\nItem Level: 79\n--------\n{ Prefix Modifier \"Aggressor's\" (Tier: 2) \u{2014} Life, Armour, Evasion }\n33(33-38)% increased Armour and Evasion\n{ Prefix Modifier \"Hero's\" (Tier: 2) \u{2014} Armour, Evasion }\n80(80-91)% increased Armour and Evasion\n{ Prefix Modifier \"Stalwart\" (Tier: 2) \u{2014} Life }\n+39(33-41) to maximum Life\n{ Suffix Modifier \"of Archaeology\" (Tier: 1) \u{2014} Rarity }\n17(15-18)% increased Rarity of Items found\n{ Suffix Modifier \"of Magma\" (Tier: 2) \u{2014} Elemental, Fire, Resistance }\n+40(36-40)% to Fire Resistance";
        let mut item = parse_item(t);
        // Defence components default unchecked on helmets: total
        // ar/ev equipment filters carry the comparable. Rechecking
        // both hybrid rolls merges them into one summed filter.
        assert!(item.modifiers.iter()
            .filter(|m| m.name.contains("increased Armour and Evasion"))
            .all(|m| !m.enabled));
        for m in &mut item.modifiers {
            if m.name.contains("increased Armour and Evasion") { m.enabled = true; }
        }
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        assert_eq!(filters.iter().filter(|f| f["disabled"]==false).count(), 3, "hybrid duplicate stat ids merged");
        let ids: Vec<&str> = filters.iter().filter_map(|f| f["id"].as_str()).collect();
        assert!(ids.contains(&"pseudo.pseudo_total_life"), "life pseudo {ids:?}");
        assert!(ids.contains(&"pseudo.pseudo_total_elemental_resistance"), "single fire resistance searches pseudo total {ids:?}");
        assert_eq!(ids.iter().filter(|i| **i == "explicit.stat_3321629045").count(), 1);
        let hybrid = filters.iter().find(|f| f["id"] == "explicit.stat_3321629045").unwrap();
        assert_eq!(hybrid["value"]["min"], 113.0, "tier floors 33 + 80 summed");
        let life = filters.iter().find(|f| f["id"] == "pseudo.pseudo_total_life").unwrap();
        assert_eq!(life["value"]["min"], 35.0);
    }
    #[test] fn bramble_claw_gloves_local_es_pseudo_weak_off() {
        // Leonardo gloves: Q20 ES213, Withered implicit, +78 Mana,
        // +40 Fire, leech, +50 ES, gain mana on kill, 71% inc ES.
        // Browser proof: category Gloves pseudo>=35 mana>=65
        // fire>=35 ES(local)>=40 incES>=55 matched 222. Our query
        // must be that shape: pseudo, mana, plus the checked
        // Energy Shield total property row (EE2, Leonardo
        // 2026-12-26: split flat/inc ES components hide behind
        // the total, gloves included); withered/leech/gain
        // unchecked, never global ES.
        let v = json!({"result":[
            {"id":"pseudo","entries":[{"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_1050105434","text":"# to maximum Mana","type":"explicit"},
                {"id":"explicit.stat_3372524247","text":"#% to Fire Resistance","type":"explicit"},
                {"id":"explicit.stat_4052037485","text":"# to maximum Energy Shield (Local)","type":"explicit"},
                {"id":"explicit.stat_3489782002","text":"# to maximum Energy Shield","type":"explicit"},
                {"id":"explicit.stat_4015621042","text":"#% increased Energy Shield","type":"explicit"},
                {"id":"explicit.stat_3973629633","text":"#% increased Withered Magnitude","type":"explicit"},
                {"id":"explicit.stat_2557965901","text":"Leech #% of Physical Attack Damage as Life","type":"explicit"},
                {"id":"explicit.stat_1368271171","text":"Gain # Mana per enemy killed","type":"explicit"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_3973629633","text":"#% increased Withered Magnitude","type":"implicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Gloves\nRarity: Rare\nBramble Claw\nSirenscale Gloves\n--------\nQuality: +20% (augmented)\nEnergy Shield: 213 (augmented)\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n20% increased Withered Magnitude\n{ Fractured Prefix Modifier (Tier: 2) }\n+78 to maximum Mana\n{ Suffix Modifier (Tier: 1) }\n+40% to Fire Resistance\n{ Suffix Modifier (Tier: 2) }\nLeech 4% of Physical Attack Damage as Life\n{ Prefix Modifier (Tier: 2) }\n+50 to maximum Energy Shield\n{ Suffix Modifier (Tier: 2) }\nGain 24 Mana per Enemy Killed\n{ Prefix Modifier (Tier: 2) }\n71% increased Energy Shield";
        let item = parse_item(t);
        // Fractured flat Mana stays CHECKED by default (v0.1.44
        // screenshot: mana unchecked -> 602 matched, price 0.7).
        let mana = item.modifiers.iter().find(|m| m.name.contains("maximum Mana")).unwrap();
        assert!(mana.enabled, "fractured mana must default checked");
        assert!(mana.has_origin(&crate::parser::Origin::Fractured));
        // Withered is an implicit, never a rune/socketable.
        let withered = item.modifiers.iter().find(|m| m.name.contains("Withered")).unwrap();
        assert_eq!(withered.origin, crate::parser::Origin::Implicit);
        assert!(withered.socketable.is_none());
        let off: Vec<&str> = item.modifiers.iter().filter(|m| !m.enabled).map(|m| m.name.as_str()).collect();
        assert!(off.iter().any(|n| n.contains("Withered")), "{off:?}");
        assert!(off.iter().any(|n| n.contains("Leech")), "{off:?}");
        assert!(off.iter().any(|n| n.contains("per Enemy Killed")), "{off:?}");
        let (filters, unmapped) = idx.stat_filters_pseudo_for(&item.modifiers, true, None, true, None, true, None, true, None, true, None, true, None, &[], &item.item_class);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let ids: Vec<(&str, f64)> = filters.iter().filter(|f| f["disabled"]==false).map(|f| (f["id"].as_str().unwrap(), f["value"]["min"].as_f64().unwrap_or(0.0))).collect();
        assert!(ids.contains(&("pseudo.pseudo_total_elemental_resistance", 36.0)), "{ids:?}");
        assert!(ids.contains(&("pseudo.pseudo_total_mana", 70.0)), "mana 78 pseudo min 70 {ids:?}");
        assert!(!ids.iter().any(|(i,_)| *i=="explicit.stat_4052037485"
            || *i=="explicit.stat_3489782002" || *i=="explicit.stat_4015621042"),
            "split ES components hide behind the total row {ids:?}");
        assert_eq!(ids.len(), 2, "pseudo + mana stats only {ids:?}");
        let es = item.property_filters.iter().find(|p| p.key == "es").unwrap();
        assert!(es.enabled && es.value == 213.0, "ES total row checked {es:?}");
    }
    #[test] fn pain_hold_pseudo_mana_and_all_res_ee2() {
        // Leonardo 2026-12-25: EE2 matched 1 ring at 20 Divine
        // with 5 of 9 stats (pseudo ele 67, pseudo mana 172
        // min 154, chaos 35, rarity 16, cast 19); ours matched
        // 0 splitting pseudo 31 + desecrated all-res 12 and
        // implicit mana 23 + prefix mana 149 as separate ANDs.
        let v = json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"},
                {"id":"pseudo.pseudo_total_mana","text":"+# total maximum Mana","type":"pseudo"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_1050105434","text":"# to maximum Mana","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_1050105434","text":"# to maximum Mana","type":"explicit"},
                {"id":"explicit.stat_736967255","text":"#% increased Chaos Damage","type":"explicit"},
                {"id":"explicit.stat_3917489142","text":"#% increased Rarity of Items found","type":"explicit"},
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.stat_1671376347","text":"#% to Lightning Resistance","type":"explicit"},
                {"id":"explicit.stat_2901986750","text":"#% to all Elemental Resistances","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Rings\nRarity: Rare\nPain Hold\nLazuli Ring\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n+23(20-30) to maximum Mana\n{ Prefix Modifier \"Chaotic\" (Tier: 1) }\n37(35-40)% increased Chaos Damage\n{ Prefix Modifier \"Mazarine\" (Tier: 3) }\n+149(125-149) to maximum Mana\n{ Suffix Modifier \"Hoarder's\" (Tier: 1) }\n18(16-19)% increased Rarity of Items found\n{ Suffix Modifier \"of Legerdemain\" (Tier: 1) }\n20(19-20)% increased Cast Speed\n{ Suffix Modifier \"of the Storm\" (Tier: 2) }\n+31% to Lightning Resistance\n{ Desecrated Suffix Modifier \"of Variegation\" (Tier: 2) }\n+12% to all Elemental Resistances (desecrated)";
        let item = parse_item(t);
        assert_eq!(pseudo_resistance_for(&item.modifiers, "Rings").map(|(t,_)| t), Some(67.0), "31 + 12x3");
        assert_eq!(pseudo_mana(&item.modifiers), Some((172.0, 154.0)));
        let rarity = item.modifiers.iter().find(|m| m.name.contains("Rarity")).unwrap();
        assert!(rarity.enabled, "ring rarity core roll checked like EE2");
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let ids: Vec<(&str, f64)> = filters.iter().filter(|f| f["disabled"]==false).map(|f| (
            f["id"].as_str().unwrap(), f["value"]["min"].as_f64().unwrap_or(0.0))).collect();
        assert_eq!(ids.len(), 5, "EE2 5 of 9 stats: {ids:?}");
        assert!(ids.iter().any(|(i,m)| *i=="pseudo.pseudo_total_elemental_resistance" && *m==60.0), "{ids:?}");
        assert!(ids.contains(&("pseudo.pseudo_total_mana", 154.0)), "{ids:?}");
        assert!(ids.contains(&("explicit.stat_736967255", 35.0)), "{ids:?}");
        assert!(ids.contains(&("explicit.stat_3917489142", 16.0)), "{ids:?}");
        assert!(ids.contains(&("explicit.stat_2891184298", 19.0)), "{ids:?}");
        assert!(!ids.iter().any(|(i,_)| i.contains("1050105434")
            || i.contains("1671376347") || i.contains("2901986750")),
            "no split mana/resistance ANDs: {ids:?}");
    }

    #[test] fn dread_spiral_breach_ring_ee2_mins() {
        // Leonardo 2026-12-25: EE2 matched 114, ours 42.
        // EE2 mins: pseudo 25 -> 22, implicit Maximum Quality
        // 20 exact, cold 31 -> 29, evasion 101 -> 90, leech
        // 6.87 -> 6.1, cast 20 -> 19. Ours rounded pseudo to
        // 23, searched quality as crafted at min 18.
        let v = json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_quality","text":"+#% to Maximum Quality","type":"implicit"}]},
            {"id":"crafted","entries":[
                {"id":"crafted.stat_quality","text":"+#% to Maximum Quality","type":"crafted"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_cold","text":"#% increased Cold Damage","type":"explicit"},
                {"id":"explicit.stat_cast","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.stat_fire","text":"#% to Fire Resistance","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Rings\nRarity: Rare\nDread Spiral\nBreach Ring\n--------\nItem Level: 79\n--------\n{ Implicit Modifier }\n+20% to Maximum Quality\n{ Prefix Modifier \"Hailing\" (Tier: 2) }\n31(29-34)% increased Cold Damage\n{ Prefix Modifier \"Blurred\" (Tier: 5) }\n+101(80-107) to Evasion Rating\n{ Suffix Modifier \"of the Locust\" (Tier: 2) }\nLeech 6.87(6-7)% of Physical Attack Damage as Life\n{ Suffix Modifier \"of Legerdemain\" (Tier: 1) }\n20(19-20)% increased Cast Speed\n{ Suffix Modifier (Tier: 2) }\n+25% to Fire Resistance";
        let item = parse_item(t);
        let quality = item.modifiers.iter().find(|m| m.name.contains("Maximum Quality")).unwrap();
        assert!(quality.enabled && quality.has_origin(&crate::parser::Origin::Implicit), "{quality:?}");
        assert_eq!(quality.min, Some(20.0));
        assert_eq!(pseudo_resistance_for(&item.modifiers, "Rings"), Some((25.0, 22.0)));
        let evasion = item.modifiers.iter().find(|m| m.name.contains("Evasion")).unwrap();
        assert_eq!(evasion.min, Some(90.0));
        let leech = item.modifiers.iter().find(|m| m.name.contains("Leech")).unwrap();
        assert_eq!(leech.min, Some(6.1));
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let get = |id: &str| filters.iter().find(|f| f["id"] == id).unwrap();
        assert_eq!(get("pseudo.pseudo_total_elemental_resistance")["value"]["min"], 22.0);
        assert_eq!(get("implicit.stat_quality")["value"]["min"], 20.0);
        assert!(!filters.iter().any(|f| f["id"] == "crafted.stat_quality"));
        assert_eq!(get("explicit.stat_cold")["value"]["min"], 29.0);
        assert_eq!(get("explicit.stat_cast")["value"]["min"], 19.0);
    }

    #[test] fn ghoul_cry_ee2_pseudo_mana_reduced_requirements() {
        // Leonardo 2026-12-25: EE2 matched 5 with pseudo mana
        // 255 min 249, extra fire 55, reduced requirements 30,
        // cast 34, gain mana kill 37. Ours matched 61: explicit
        // mana, reduced requirements unmapped and excluded
        // (official stat is increased, negative roll), gain
        // min rounded to 38.
        let v = json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_total_mana","text":"+# total maximum Mana","type":"pseudo"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_1050105434","text":"# to maximum Mana","type":"explicit"},
                {"id":"explicit.stat_3015669065","text":"Gain #% of Damage as Extra Fire Damage","type":"explicit"},
                {"id":"explicit.stat_3639275092","text":"#% increased Attribute Requirements","type":"explicit"},
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.stat_1368271171","text":"Gain # Mana per enemy killed","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Staves\nRarity: Rare\nGhoul Cry\nVoltaic Staff\n--------\nItem Level: 81\n--------\n{ Prefix Modifier \"Mazarine\" (Tier: 2) }\n+255(249-298) to maximum Mana\n{ Prefix Modifier \"Flamebound\" (Tier: 1) }\nGain 56(55-60)% of Damage as Extra Fire Damage\n{ Suffix Modifier \"of the Skilled\" (Tier: 2) }\n30% reduced Attribute Requirements\n{ Suffix Modifier \"of Assimilation\" (Tier: 3) }\n35(34-37)% increased Cast Speed\n{ Suffix Modifier \"of Assimilation\" (Tier: 1) }\nGain 42(36-45) Mana per enemy killed";
        let item = parse_item(t);
        assert_eq!(pseudo_mana(&item.modifiers), Some((255.0, 249.0)));
        let (filters, unmapped) = idx.stat_filters_pseudo_for(
            &item.modifiers, true, None, true, None, true, None, true, None, true, None, true, None, &[], &item.item_class);
        assert!(unmapped.is_empty(), "reduced requirements mapped: {unmapped:?}");
        let get = |id: &str| filters.iter()
            .find(|f| f["id"] == id).unwrap_or_else(|| panic!("{id} in {filters:?}"));
        assert_eq!(get("pseudo.pseudo_total_mana")["value"]["min"], 249.0);
        assert_eq!(get("explicit.stat_3015669065")["value"]["min"], 55.0);
        let req = get("explicit.stat_3639275092");
        assert_eq!(req["value"]["max"], -30.0, "reduced 30 = increased max -30");
        assert!(req["value"].get("min").is_none(), "{req:?}");
        assert_eq!(get("explicit.stat_2891184298")["value"]["min"], 34.0);
        assert_eq!(get("explicit.stat_1368271171")["value"]["min"], 37.0);
        assert_eq!(filters.len(), 5, "EE2 5 of 7 stats: {filters:?}");
    }

    #[test] fn blood_clasp_negative_prefix_allowed_implicit_ee2() {
        // Leonardo 2026-12-25: EE2 matched 31 checking the
        // implicit -1 Prefix Modifier allowed min -1, evasion
        // 33, spell damage 29 and life regen 18. Ours matched
        // 2185: the implicit stayed New/unmapped (official
        // text "# Prefix Modifier allowed", negative roll)
        // and never entered the query. Live check with the
        // implicit filter matched 30, market drift from 31.
        let v = json!({"result":[
            {"id":"implicit","entries":[
                {"id":"implicit.stat_3182714256","text":"# Prefix Modifier allowed","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_2106365538","text":"#% increased Evasion Rating","type":"explicit"},
                {"id":"explicit.stat_2974417149","text":"#% increased Spell Damage","type":"explicit"},
                {"id":"explicit.stat_3325883026","text":"# Life Regeneration per second","type":"explicit"},
                {"id":"explicit.stat_dex","text":"# to Dexterity","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Amulets\nRarity: Rare\nBlood Clasp\nLament Amulet\n--------\nItem Level: 79\n--------\n{ Implicit Modifier }\n-1 Prefix Modifier allowed\n{ Prefix Modifier \"Phantasm's\" (Tier: 3) }\n37(33-38)% increased Evasion Rating\n{ Prefix Modifier \"Professor's\" (Tier: 3) }\n31(29-34)% increased Spell Damage\n{ Suffix Modifier \"of Recuperation\" (Tier: 3) }\n21(18-23) Life Regeneration per second\n{ Suffix Modifier \"of the Jaguar\" (Tier: 2) }\n+30(28-30) to Dexterity";
        let mut item = parse_item(t);
        for m in item.modifiers.iter_mut() {
            m.enabled = !m.name.contains("Dexterity");
        }
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let get = |id: &str| filters.iter()
            .find(|f| f["id"] == id).unwrap_or_else(|| panic!("{id} in {filters:?}"));
        assert_eq!(get("implicit.stat_3182714256")["value"]["min"], -1.0);
        assert_eq!(get("explicit.stat_2106365538")["value"]["min"], 33.0);
        assert_eq!(get("explicit.stat_2974417149")["value"]["min"], 29.0);
        assert_eq!(filters.iter().filter(|f| f["disabled"]==false).count(), 4, "EE2 4 of 7 stats: {filters:?}");
    }

    #[test] fn modifier_allowed_plural_and_absent_variants_map_exact() {
        // Leonardo 2026-12-25: check the Absent Amulet too.
        // Absent prints -1 Prefix and -1 Suffix Modifier
        // allowed (singular, covered by the Blood Clasp
        // alias), but the +-2 bases print the PLURAL:
        // Tenebrous -2 Prefix Modifiers allowed / +2 Suffix
        // Modifiers allowed, Penumbra the mirror. Official
        // stat text is singular only (implicit.stat_3182714256
        // prefix, implicit.stat_718638445 suffix, verified in
        // the cached data/stats index), so the plural stayed
        // New/unmapped. The count is discrete: min is the
        // exact roll, never the 90% gear min (+2 -> 1 would
        // pull +1 bases into the pool, +1 -> 0 everything).
        let v = json!({"result":[
            {"id":"implicit","entries":[
                {"id":"implicit.stat_3182714256","text":"# Prefix Modifier allowed","type":"implicit"},
                {"id":"implicit.stat_718638445","text":"# Suffix Modifier allowed","type":"implicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        for (base, lines, want) in [
            ("Absent Amulet",
             "{ Implicit Modifier }\n-1 Prefix Modifier allowed\n{ Implicit Modifier }\n-1 Suffix Modifier allowed",
             (-1.0, -1.0)),
            ("Tenebrous Amulet",
             "{ Implicit Modifier }\n-2 Prefix Modifiers allowed\n{ Implicit Modifier }\n+2 Suffix Modifiers allowed",
             (-2.0, 2.0)),
            ("Penumbra Amulet",
             "{ Implicit Modifier }\n+2 Prefix Modifiers allowed\n{ Implicit Modifier }\n-2 Suffix Modifiers allowed",
             (2.0, -2.0)),
        ] {
            let t = format!("Item Class: Amulets\nRarity: Rare\nTest Clasp\n{base}\n--------\nItem Level: 80\n--------\n{lines}");
            let mut item = parse_item(&t);
            for m in item.modifiers.iter_mut() { m.enabled = true; }
            let (filters, unmapped) = idx.stat_filters(&item.modifiers);
            assert!(unmapped.is_empty(), "{base}: {unmapped:?}");
            let get = |id: &str| filters.iter()
                .find(|f| f["id"] == id)
                .unwrap_or_else(|| panic!("{base} {id} in {filters:?}"));
            assert_eq!(get("implicit.stat_3182714256")["value"]["min"], want.0, "{base} prefix");
            assert_eq!(get("implicit.stat_718638445")["value"]["min"], want.1, "{base} suffix");
            assert_eq!(filters.len(), 2, "{base}: {filters:?}");
        }
    }

    #[test] fn woe_beads_pseudo_es_desecrated_body_off_ee2() {
        // Leonardo 2026-12-25: EE2 matched 10, ours 0. PC log
        // query was pseudo res>=55, implicit rarity>=17,
        // desecrated body-armour ES>=41, spell skills>=4.
        // EE2 checks pseudo res 62 min 57 (tier floors 36+21),
        // pseudo total increased maximum Energy Shield 29
        // min 27 (tier 4 prefix), implicit rarity and spell
        // skills; Breach Maximum Quality and the desecrated
        // body-armour ES stay unchecked.
        let v = json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"},
                {"id":"pseudo.pseudo_increased_energy_shield","text":"#% total increased maximum Energy Shield","type":"pseudo"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_3917489142","text":"#% increased Rarity of Items found","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_2482852589","text":"#% increased maximum Energy Shield","type":"explicit"},
                {"id":"explicit.stat_1195319608","text":"#% increased Energy Shield from Equipped Body Armour","type":"explicit"},
                {"id":"explicit.stat_124131830","text":"# to Level of all Spell Skills","type":"explicit"},
                {"id":"explicit.stat_1671376347","text":"#% to Lightning Resistance","type":"explicit"},
                {"id":"explicit.stat_4220027924","text":"#% to Cold Resistance","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Amulets\nRarity: Rare\nWoe Beads\nGold Amulet\n--------\nQuality (Caster Modifiers): +35%\nItem Level: 80\n--------\n{ Enchant Modifier }\nAllocates Conservative Casting\n{ Implicit Modifier }\n19(12-20)% increased Rarity of Items found\n{ Fractured Crafted Prefix Modifier \"Breachlord's\" (Tier: 1) }\n+20% to Maximum Quality\n{ Prefix Modifier \"Fearless\" (Tier: 4) }\n29(27-32)% increased maximum Energy Shield\n{ Desecrated Prefix Modifier \"Kurgal's\" (Tier: 1) }\n46(35-50)% increased Energy Shield from Equipped Body Armour\n{ Fractured Suffix Modifier \"of the Lightning\" (Tier: 2) }\n+37(36-40)% to Lightning Resistance\n{ Suffix Modifier \"of the Sorcerer\" (Tier: 1) }\n+3(2-3) to Level of all Spell Skills\n{ Suffix Modifier (Tier: 2) }\n+25(21-25)% to Cold Resistance\n--------\nFractured Item";
        let item = parse_item(t);
        let desecrated = item.modifiers.iter()
            .find(|m| m.name.contains("from Equipped Body Armour")).unwrap();
        assert!(!desecrated.enabled, "conditional desecrated starts unchecked like EE2");
        assert_eq!(pseudo_resistance_for(&item.modifiers, "Amulets"), Some((62.0, 57.0)));
        assert_eq!(pseudo_es(&item.modifiers), Some((29.0, 27.0)));
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let ids: Vec<(&str, f64)> = filters.iter().filter(|f| f["disabled"]==false).map(|f| (
            f["id"].as_str().unwrap(), f["value"]["min"].as_f64().unwrap_or(0.0))).collect();
        assert_eq!(ids.len(), 4, "EE2 4 of 11 stats: {ids:?}");
        assert!(ids.contains(&("pseudo.pseudo_total_elemental_resistance", 57.0)), "{ids:?}");
        assert!(ids.contains(&("pseudo.pseudo_increased_energy_shield", 27.0)), "{ids:?}");
        assert!(ids.contains(&("implicit.stat_3917489142", 17.0)), "{ids:?}");
        assert!(ids.contains(&("explicit.stat_124131830", 4.0)), "{ids:?}");
        assert!(!ids.iter().any(|(i, _)| *i == "explicit.stat_1195319608"
            || *i == "explicit.stat_2482852589"), "no desecrated/split ES AND: {ids:?}");
    }
    #[test] fn maelstrom_knot_pseudo_life_ee2() {
        // Leonardo 2026-12-25: EE2 matched 2 checking pseudo
        // total maximum Life 95 min 85, implicit mana, lightning
        // damage and cast speed. Ours searched explicit flat
        // Life min 85 and matched 1.
        let v = json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_total_life","text":"+# total maximum Life","type":"pseudo"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_mana","text":"#% increased maximum Mana","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_life","text":"# to maximum Life","type":"explicit"},
                {"id":"explicit.stat_lightning","text":"#% increased Lightning Damage","type":"explicit"},
                {"id":"explicit.stat_cast","text":"#% increased Cast Speed","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Rings\nRarity: Rare\nMaelstrom Knot\nMnemonic Ring\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\n6(4-6)% increased maximum Mana\n{ Prefix Modifier \"Robust\" (Tier: 3) }\n+95(80-99) to maximum Life\n{ Prefix Modifier \"Smiting\" (Tier: 1) }\n38(35-40)% increased Lightning Damage\n{ Suffix Modifier \"of Legerdemain\" (Tier: 1) }\n20(19-20)% increased Cast Speed";
        let item = parse_item(t);
        assert_eq!(pseudo_life(&item.modifiers), Some((95.0, 85.0)));
        let (filters, unmapped) = idx.stat_filters(&item.modifiers);
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let ids: Vec<(&str, f64)> = filters.iter().filter(|f| f["disabled"]==false).map(|f| (
            f["id"].as_str().unwrap(), f["value"]["min"].as_f64().unwrap_or(0.0))).collect();
        assert_eq!(ids.len(), 4, "EE2 4 of 7 stats: {ids:?}");
        assert!(ids.contains(&("pseudo.pseudo_total_life", 85.0)), "{ids:?}");
        assert!(!ids.iter().any(|(i, _)| *i == "explicit.stat_life"), "no explicit life AND: {ids:?}");
    }

    #[test] fn bramble_strike_dex_pseudo_accuracy_total_ee2() {
        // Leonardo 2026-12-26: EE2 bow rows are Physical DPS
        // 126 checked, 32 total Dexterity min 31 pseudo,
        // 144 Accuracy Explicit x2 min 129, Light Radius 15.
        // Ours showed +32 Dexterity and two Accuracy rows.
        let v = json!({"result":[
            {"id":"explicit","entries":[
                {"id":"explicit.stat_691932474","text":"# to Accuracy Rating (Local)","type":"explicit"},
                {"id":"explicit.stat_dex","text":"# to Dexterity","type":"explicit"}]}]});
        let idx = StatIndex::from_stats_json(&v);
        let t = "Item Class: Bows\nRarity: Rare\nBramble Strike\nIronwood Shortbow\n--------\nPhysical Damage: 56-112 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.25\n--------\nItem Level: 80\n--------\n{ Prefix Modifier \"Mercenary's\" (Tier: 5) }\n43(35-44)% increased Physical Damage\n{ Suffix Modifier (Tier: 1) }\n+95(73-97) to Accuracy Rating\n{ Suffix Modifier \"of the Desperate\" (Tier: 1) }\nLeeches 8.72(8-9)% of Physical Damage as Mana\n{ Suffix Modifier \"of Radiance\" (Tier: 1) }\n+49(41-60) to Accuracy Rating\n15% increased Light Radius\n{ Suffix Modifier \"of the Phantom\" (Tier: 1) }\n+32(31-33) to Dexterity";
        let mut item = parse_item(t);
        assert_eq!(pseudo_attribute(&item.modifiers, "Dexterity"),
            Some((32.0, 31.0)));
        crate::parser::apply_entry_filter_defaults(&mut item);
        assert!(!item.pseudo_dexterity_enabled,
            "attribute pseudo unchecked on entry like EE2");
        for m in &mut item.modifiers {
            m.enabled = m.name.contains("Accuracy")
                || m.name.contains("Dexterity");
        }
        let (filters, unmapped) = idx.stat_filters_pseudo_for(
            &item.modifiers, false, None, false, None, false, None,
            false, None, false, None, false, None,
            &[("Dexterity", true, None)], "Bows");
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let ids: Vec<(&str, f64)> = filters.iter().map(|f| (
            f["id"].as_str().unwrap(),
            f["value"]["min"].as_f64().unwrap_or(0.0))).collect();
        assert!(ids.contains(&("pseudo.pseudo_total_dexterity", 31.0)),
            "{ids:?}");
        assert!(ids.contains(&("explicit.stat_691932474", 144.0)),
            "Accuracy 95 + 49 exact merged: {ids:?}");
        assert!(!ids.iter().any(|(i, _)| *i == "explicit.stat_dex"),
            "no explicit Dexterity beside pseudo: {ids:?}");
    }

    #[test] fn attribute_pseudo_hybrid_and_all_attributes() {
        // Rage Ward helmet: 25 total Strength min 25 unchecked.
        // Neighbours: hybrid "+20 to Strength and Dexterity"
        // counts for both totals and "+10 to all Attributes"
        // for all three, like the official pseudo sums.
        let t = "Item Class: Helmets\nRarity: Rare\nRage Ward\nWarmonger Greathelm\n--------\nItem Level: 80\n--------\n{ Suffix Modifier \"of the Goliath\" (Tier: 3) }\n+25(25-27) to Strength\n{ Suffix Modifier (Tier: 2) }\n+20(18-22) to Strength and Dexterity\n{ Suffix Modifier (Tier: 1) }\n+10(9-11) to all Attributes";
        let item = parse_item(t);
        assert_eq!(pseudo_attribute(&item.modifiers, "Strength"),
            Some((55.0, 52.0)), "25 + 20 hybrid + 10 all, tier lows 25+18+9");
        assert_eq!(pseudo_attribute(&item.modifiers, "Dexterity"),
            Some((30.0, 27.0)), "20 hybrid + 10 all, tier lows 18+9");
        assert_eq!(pseudo_attribute(&item.modifiers, "Intelligence"),
            Some((10.0, 9.0)), "all Attributes alone still totals");
    }
}
