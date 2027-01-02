use serde::{Deserialize, Serialize};
fn default_true() -> bool { true }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin { Implicit, Prefix, Suffix, Fractured, Forgemark, Bloodmark, Breach, Desecrated, Essence, Crafted, Corrupted, Enchant, Rune, GrantsSkill, Unique, Unknown }
impl Origin {
    pub fn label(&self) -> &'static str {
        match self { Origin::Implicit=>"Implicit", Origin::Prefix=>"Prefix", Origin::Suffix=>"Suffix",
            Origin::Fractured=>"Fractured", Origin::Forgemark=>"Forgemark", Origin::Bloodmark=>"Bloodmark", Origin::Breach=>"Breach", Origin::Desecrated=>"Desecrated", Origin::Essence=>"Essence",
            Origin::Crafted=>"Crafted", Origin::Corrupted=>"Corrupted", Origin::Enchant=>"Enchant",
            Origin::Rune=>"Rune", Origin::GrantsSkill=>"Grants Skill", Origin::Unique=>"Unique", Origin::Unknown=>"New" }
    }
}

impl Modifier {
    pub fn all_origins(&self) -> Vec<Origin> {
        if self.origins.is_empty() { vec![self.origin] } else { self.origins.clone() }
    }
    pub fn has_origin(&self, o: &Origin) -> bool { if self.origins.is_empty() { self.origin == *o } else { self.origins.contains(o) } }
    /// Consecutive stat lines from one advanced-description
    /// header are one hybrid modifier, not several affixes:
    /// Accuracy Rating + Light Radius under one Suffix Tier 1
    /// header. Counting lines would turn one fractured hybrid
    /// into two fractured mods and mislabel it Forgemark.
    pub fn same_modifier_group(&self, other: &Modifier) -> bool {
        self.group != 0 && self.group == other.group
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Modifier {
    pub raw: String,
    pub value: Option<f64>,
    pub name: String,
    pub origin: Origin,
    /// All origins when one mod has several, e.g. a desecrated mod
    /// later fractured: [Desecrated, Fractured]. Empty in old data
    /// means just `origin`. UI shows every icon/label side by side.
    #[serde(default)] pub origins: Vec<Origin>,
    /// Advanced-description header identity. Every stat line
    /// of one hybrid modifier shares a group; two distinct
    /// headers never do, even with the same tier and no affix
    /// name. Zero means plain copy or a synthetic UI row.
    #[serde(default)] pub group: u32,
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
    /// Respective essence identity for essence-origin mods,
    /// inferred from the guaranteed mod text, e.g.
    /// "Essence of Flames". Drives its own icon and label.
    #[serde(default)] pub essence: Option<String>,
    /// Advanced-description header tags, e.g. ["Damage", "Chaos"]
    /// from { Prefix Modifier (Tier: 1) — Damage, Chaos }.
    /// Drives the entry mod score, like the comparable search
    /// Leonardo approved 2026-12-26. Empty on plain copy.
    #[serde(default)] pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Property { pub name: String, pub value: f64, pub augmented: bool,
    /// Raw value text, ranges kept: "841", "25-40", "1.45".
    /// Weapon DPS needs both ends of the damage range.
    #[serde(default)] pub text: String }
impl Property {
    /// Value at 20% quality, the way Exiled Exchange 2 shows defences.
    pub fn at_quality_20(&self) -> f64 { self.at_quality_20_from(None) }
    /// Q20 value from the item's current quality: an ES 841 body
    /// already at Q20 is 841 at Q20, never 841*1.2=1009
    /// (Apocalypse Suit screenshot). No quality line means the
    /// shown value carries no quality bonus yet.
    pub fn at_quality_20_from(&self, quality: Option<u32>) -> f64 {
        let q = quality.unwrap_or(0) as f64;
        (self.value * 1.2 / (1.0 + q / 100.0)).floor()
    }
}

/// EE2 waystone pseudo row (Dark Route screenshot): the map
/// properties EE2 searches by default instead of the explicit
/// mods, Monster Pack Size, Waystone Drop Chance, Item Rarity,
/// Monster Rarity, Monster Effectiveness and the pseudo
/// modifier count. `key` is the official trade map_filters key,
/// or the pseudo stat id for the modifier count.
/// EE2 item-property filter row (Armour, Evasion, Energy
/// Shield, Block, Physical/Elemental/Total DPS, APS, Crit,
/// Spirit). Defence and DPS values are Q20-normalized like
/// EE2; `key` is the official equipment_filters key (ar, ev,
/// es, block, pdps...). Defence totals and bow Physical DPS
/// start checked (Leonardo 2026-12-26 screenshots: Eagle
/// Barrier Armour 516 min 505, Grim Keep Evasion 272 min 261
/// and ES 85 min 82, Bramble Strike Physical DPS 126 min
/// 118, all checked on entry in EE2 while ours hid the
/// defence filter or had no DPS row at all).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyFilter {
    pub key: String,
    pub label: String,
    pub value: f64,
    pub enabled: bool,
    #[serde(default)] pub min: Option<f64>,
    #[serde(default)] pub max: Option<f64>,
    /// Elemental DPS only: allowed damage types selected in
    /// the Any/Fire/Cold/Lightning chips on the Pseudo line, like
    /// EE2 (Miracle Fang: Fire + Lightning selected, Cold is
    /// excluded with a trade NOT group). Empty on other rows.
    #[serde(default)] pub elemental_types: Vec<String>,
    /// Elemental DPS only: Any selected, no type restriction.
    #[serde(default)] pub elemental_any: bool,
    /// Elemental DPS only: right-clicking a type in EE2
    /// applies the NOT type restriction without the DPS
    /// number, so the restriction stays live while the row
    /// itself is unchecked.
    #[serde(default)] pub elemental_type_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaystoneStat {
    pub key: String,
    pub label: String,
    pub value: f64,
    pub enabled: bool,
    #[serde(default)] pub min: Option<f64>,
    #[serde(default)] pub max: Option<f64>,
}

/// Filter selection saved per tab, so switching Pseudo
/// and Base item never destroys the other tab marking.
#[derive(Debug, Clone, Default)]
pub struct SelectionSnapshot {
    pub modifiers: Vec<Modifier>,
    pub property_filters: Vec<PropertyFilter>,
    pub pseudo: Vec<(bool, Option<f64>)>,
    pub grants_skill_enabled: bool,
    pub socket_filter_min: Option<Option<u32>>,
    pub base_empty_side: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub base: String,
    #[serde(default)] pub item_class: String,
    /// Single header line on a Unique = unidentified: that line is the
    /// base type (Artillery Bow), there is no unique name yet. Search
    /// must use type + rarity unique, never name=base (HTTP 400
    /// Unknown item name, Leonardo v0.1.10).
    #[serde(default)] pub unidentified: bool,
    /// Clipboard "Unidentified (Tier 5)": EE2 searches
    /// misc_filters.unidentified_tier, never a modifier row.
    #[serde(default)] pub unidentified_tier: Option<u32>,
    pub rarity: String,
    pub item_level: Option<u32>,
    pub quality: Option<u32>,
    pub quality_kind: Option<String>,
    /// Gem level from the clipboard "Level: 1" property.
    /// Support/skill/meta gems price like currency in EE2,
    /// never by their descriptive effect lines.
    #[serde(default)] pub gem_level: Option<u32>,
    /// Gem Level min filter. Born filled at the gem level
    /// from 19 up (3 on Empower, Enlighten, Enhance),
    /// blank is Any, typed value is a min, never exact,
    /// so a better gem stays comparable (Leonardo
    /// 2026-12-27, four-engine test).
    #[serde(default)] pub gem_level_filter: Option<u32>,
    /// Gem Quality min filter, born filled from 16 up.
    #[serde(default)] pub gem_quality_filter: Option<u32>,
    /// Gem Sockets min filter, born filled from 3 up,
    /// never on the special supports above.
    #[serde(default)] pub gem_sockets_filter: Option<u32>,
    /// Currency minimum-stock filter by the player's stack,
    /// off by default (None). When set, the exchange query
    /// carries it as "minimum" (Leonardo 2026-12-27).
    #[serde(default)] pub currency_min_stock: Option<u32>,
    pub sockets: u32,
    pub corrupted: bool,
    pub twice_corrupted: bool,
    /// "Fractured Item" state line. It is not a modifier and does
    /// not exist as a search row (Leonardo): recorded as a chip,
    /// never a New modifier row.
    #[serde(default)] pub fractured_item: bool,
    #[serde(default)] pub mirrored: bool,
    #[serde(default)] pub sanctified: bool,
    #[serde(default)] pub desecrated_item: bool,
    /// Unrevealed (veiled) desecrated prefix/suffix count.
    /// EE2 shows one "Veiled: 1" chip and searches misc
    /// desecrated=true; the placeholder is never a modifier row
    /// or a New unmapped stat (Ghoul Cry screenshot).
    #[serde(default)] pub veiled_count: u32,
    /// EE2 pseudo total elemental resistance search row (Fate Nail:
    /// 58 total, min 52 replaces separate cold/lightning AND).
    #[serde(default = "default_true")] pub pseudo_resistance_enabled: bool,
    #[serde(default)] pub pseudo_resistance_min: Option<f64>,
    /// EE2 pseudo total maximum Mana row (Pain Hold implicit
    /// +23 and prefix +149 = 172 total, min 154).
    #[serde(default = "default_true")] pub pseudo_mana_enabled: bool,
    #[serde(default)] pub pseudo_mana_min: Option<f64>,
    /// EE2 pseudo total increased maximum Energy Shield row
    /// (Woe Beads: prefix 29% tier 4 checked as pseudo min 27,
    /// while the desecrated body-armour ES stayed unchecked;
    /// ours checked the desecrated roll and matched 0).
    #[serde(default = "default_true")] pub pseudo_es_enabled: bool,
    #[serde(default)] pub pseudo_es_min: Option<f64>,
    /// EE2 pseudo total maximum Life row (Maelstrom Knot:
    /// +95 prefix checked as pseudo 95 min 85, matched 2;
    /// explicit flat Life alone matched 1).
    #[serde(default = "default_true")] pub pseudo_life_enabled: bool,
    #[serde(default)] pub pseudo_life_min: Option<f64>,
    /// Pseudo total Chaos Resistance row: chaos resistance
    /// searches the total (implicit plus explicit), never the
    /// explicit line alone, and competes for the entry cap.
    #[serde(default)] pub pseudo_chaos_enabled: bool,
    #[serde(default)] pub pseudo_chaos_min: Option<f64>,
    /// Pseudo increased Movement Speed row, same entry cap.
    #[serde(default)] pub pseudo_movement_enabled: bool,
    #[serde(default)] pub pseudo_movement_min: Option<f64>,
    /// EE2 pseudo total Strength/Dexterity/Intelligence rows
    /// (Bramble Strike: 32 total Dexterity min 31, unchecked;
    /// Grim Keep Intelligence and Eagle Barrier Strength the
    /// same). Components hide behind the pseudo row.
    #[serde(default)] pub pseudo_strength_enabled: bool,
    #[serde(default)] pub pseudo_strength_min: Option<f64>,
    #[serde(default)] pub pseudo_dexterity_enabled: bool,
    #[serde(default)] pub pseudo_dexterity_min: Option<f64>,
    #[serde(default)] pub pseudo_intelligence_enabled: bool,
    #[serde(default)] pub pseudo_intelligence_min: Option<f64>,
    /// User-chosen minimum rune sockets (Any=None, else 0..=3),
    /// EE2 equipment_filters.total_augment_sockets. Any item that can
    /// carry sockets exposes the selector (Leonardo v0.1.38).
    #[serde(default)] pub socket_filter_min: Option<Option<u32>>,
    pub grants_skill: Option<String>,
    pub grants_skill_level: Option<u32>,
    /// Fractured source when the granted skill itself is the
    /// fractured mod (Bloodforged "of Blood" belt grants a
    /// skill): the Grants Skill line is consumed as metadata,
    /// so without this the Bloodmark origin vanished and only
    /// the Forgemark mods beside it showed (Victory Tether).
    #[serde(default)] pub grants_skill_origin: Option<String>,
    /// Granted skill is a value differential (belt Purity of
    /// Ice): always starts unchecked (Leonardo), user checks it
    /// to narrow the search to that exact skill and level.
    #[serde(default)] pub grants_skill_enabled: bool,
    /// Base item search (Leonardo): user marks the item as a
    /// crafting base and the search finds normal/magic bases,
    /// never rare listings. Normal target is exact base name +
    /// item level only; magic target adds the checked mods a
    /// magic item can carry, at most one prefix and one suffix
    /// (a rare item with one checked prefix searches magic
    /// bases with that prefix). Starts unchecked.
    #[serde(default)] pub base_item_enabled: bool,
    /// Empty side chosen in Base item: "prefix", "suffix" or
    /// "any". Preselected to the side actually missing.
    #[serde(default)] pub base_empty_side: Option<String>,
    #[serde(skip)] pub pseudo_selection: Option<SelectionSnapshot>,
    #[serde(skip)] pub base_selection: Option<SelectionSnapshot>,
    #[serde(default)] pub waystone_tier: Option<u32>,
    /// Trial coin variant identity (Djinn Barya clipboard
    /// 2026-12-28): Area Level and Number of Trials decide
    /// the price, generic exchange slug does not exist in
    /// poe.ninja Currency or Fragments.
    #[serde(default)] pub area_level: Option<u32>,
    #[serde(default)] pub number_of_trials: Option<u32>,
    /// EE2 waystone pseudo rows, checked by default with
    /// min = value; explicit waystone mods start unchecked.
    #[serde(default)] pub waystone_stats: Vec<WaystoneStat>,
    pub modifiers: Vec<Modifier>,
    #[serde(default)] pub properties: Vec<Property>,
    #[serde(default)] pub property_filters: Vec<PropertyFilter>,
    pub raw_text: String,
}
impl Default for Item {
    fn default() -> Self { Self { name: String::new(), base: String::new(),
        item_class: String::new(), unidentified: false, unidentified_tier: None, rarity: String::new(),
        item_level: None, quality: None, quality_kind: None,
        gem_level: None, gem_level_filter: None, gem_quality_filter: None, gem_sockets_filter: None, currency_min_stock: None, sockets: 0,
        corrupted: false, twice_corrupted: false, fractured_item: false,
        mirrored: false, sanctified: false, desecrated_item: false, veiled_count: 0,
        pseudo_resistance_enabled: true, pseudo_resistance_min: None,
        pseudo_mana_enabled: true, pseudo_mana_min: None,
        pseudo_es_enabled: true, pseudo_es_min: None,
        pseudo_life_enabled: true, pseudo_life_min: None,
        pseudo_chaos_enabled: false, pseudo_chaos_min: None,
        pseudo_movement_enabled: false, pseudo_movement_min: None,
        pseudo_strength_enabled: false, pseudo_strength_min: None,
        pseudo_dexterity_enabled: false, pseudo_dexterity_min: None,
        pseudo_intelligence_enabled: false, pseudo_intelligence_min: None,
        socket_filter_min: None,
        grants_skill: None, grants_skill_level: None, grants_skill_origin: None, grants_skill_enabled: false,
        base_item_enabled: false, base_empty_side: None, pseudo_selection: None, base_selection: None, waystone_tier: None, area_level: None, number_of_trials: None, waystone_stats: Vec::new(),
        modifiers: Vec::new(), properties: Vec::new(), property_filters: Vec::new(),
        raw_text: String::new() } }
}
impl Item {
    /// Exact elemental resistance by type, never only the total.
    pub fn resistance(&self, kind: &str) -> f64 {
        let needle = format!("{} Resistance", kind);
        self.modifiers.iter().filter(|m| m.name.contains(&needle))
            .filter_map(|m| m.value).sum()
    }
    /// Identified skill/support/meta gem. Uncut gems are a
    /// stackable currency item and keep the currency page.
    pub fn is_gem(&self) -> bool {
        (self.rarity.eq_ignore_ascii_case("Gem")
            || matches!(self.item_class.trim(),
                "Skill Gems" | "Support Gems" | "Meta Gems"))
            && !self.name.trim().to_lowercase().starts_with("uncut ")
            && !self.base.trim().to_lowercase().starts_with("uncut ")
    }
    /// Lineage support tag when the clipboard carries it.
    /// Some 1.0 lineage gems omit the tag in the copied tag
    /// line (Lundara's Gale), so exchange pricing also
    /// resolves by the poe.ninja LineageSupportGems id.
    pub fn is_lineage_gem(&self) -> bool {
        self.is_gem() && self.raw_text.lines().any(|line| {
            let line = line.trim();
            line.split(',').any(|tag| tag.trim() == "Lineage")
        })
    }
    /// Djinn Barya real clipboard shape: Trial Coins class,
    /// Currency rarity, Area Level plus Number of Trials.
    pub fn is_djinn_barya(&self) -> bool {
        self.name.trim().eq_ignore_ascii_case("Djinn Barya")
            || self.base.trim().eq_ignore_ascii_case("Djinn Barya")
    }
    pub fn resistances(&self) -> [(&'static str, f64); 4] {
        [("Fire", self.resistance("Fire")), ("Cold", self.resistance("Cold")),
         ("Lightning", self.resistance("Lightning")), ("Chaos", self.resistance("Chaos"))]
    }
    /// Fractured source labels in display order, deduplicated:
    /// Fractured (single plain mod, clipboard carries no source
    /// proof: a lone Forgemark result and a Fracturing Orb mod
    /// copy identically), Breach, Forgemark and/or Bloodmark.
    pub fn fractured_source_labels(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if let Some(label) = self.grants_skill_origin.as_deref() {
            out.push(match label {
                "Forgemark" => "Forgemark",
                "Bloodmark" => "Bloodmark",
                "Breach" => "Breach",
                _ => "Fractured",
            });
        }
        for m in &self.modifiers {
            for o in m.all_origins() {
                if matches!(o, Origin::Fractured | Origin::Breach
                    | Origin::Forgemark | Origin::Bloodmark)
                    && !out.contains(&o.label()) {
                    out.push(o.label());
                }
            }
        }
        out
    }
    /// Socketed runes of OUR item for quick view / overlay
    /// circles, duplicates kept (2x Perfect Iron Rune). Exact
    /// provenance names win; otherwise the combined effect line
    /// identifies family, tier and count; unknown effect falls
    /// back to its label so the rune never vanishes (Apocalypse
    /// Suit showed Sockets: 2 with no runes, Leonardo).
    pub fn own_runes(&self) -> Vec<String> {
        let named: Vec<String> = self.modifiers.iter()
            .filter(|m| m.value.is_none())
            .filter_map(|m| m.socketable.clone()).collect();
        if !named.is_empty() { return named; }
        let mut out = Vec::new();
        for m in self.modifiers.iter().filter(|m| m.has_origin(&Origin::Rune)) {
            let inferred = crate::socketables::socketables_for_effect(
                &m.name, self.sockets);
            if !inferred.is_empty() { out.extend(inferred); }
            else if let Some(name) = &m.socketable { out.push(name.clone()); }
            else { out.push(m.name.clone()); }
        }
        out
    }
    /// Total info line: total Armour / Evasion / Energy Shield
    /// (mixed defences all shown), or weapon total DPS with its
    /// damage range and attack speed. Spell weapons (staff,
    /// wand, sceptre) never get a DPS line.
    /// Actual tablet uses remaining, value never the edited
    /// search min, raw text as fallback shape.
    pub fn tablet_uses(&self) -> Option<f64> {
        self.modifiers.iter().find(|m| is_tablet_uses_mod(m))
            .and_then(|m| m.value)
            .or_else(|| self.raw_text.lines()
                .find_map(tablet_uses_value))
    }
    pub fn total_info_line(&self) -> Option<String> {
        let props: Vec<(String, String)> = self.properties.iter()
            .map(|p| (p.name.clone(),
                if p.text.is_empty() { format!("{:.0}", p.value) }
                else { p.text.clone() })).collect();
        total_info_from_properties(&props, &self.item_class)
    }
}

/// Total defence / weapon DPS from "Name: value" properties,
/// shared by our item and the listing side of quick view so
/// both cards show the same total the same way (Leonardo).
pub fn total_info_from_properties(props: &[(String, String)],
                                  item_class: &str) -> Option<String> {
    let get = |name: &str| props.iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().trim_end_matches("(augmented)").trim().to_string());
    let mut defence: Vec<String> = Vec::new();
    for (prop, label) in [("Armour", "Armour"), ("Evasion Rating", "Evasion"),
                          ("Energy Shield", "Energy Shield"),
                          ("Runic Ward", "Runic Ward"), ("Ward", "Ward"),
                          ("Block", "Block")] {
        if let Some(v) = get(prop) {
            let v = v.trim_end_matches('%').trim();
            if !v.is_empty() && v != "0" {
                defence.push(format!("{label}: {v}"));
            }
        }
    }
    if !defence.is_empty() { return Some(defence.join(" \u{b7} ")); }
    let spell_weapon = matches!(item_class.trim(),
        "Staves" | "Wands" | "Sceptres" | "Talismans");
    if !spell_weapon {
        let range_avg = |text: &str| -> Option<f64> {
            let mut it = text.split('-');
            let lo: f64 = it.next()?.trim().parse().ok()?;
            let hi: f64 = it.next().and_then(|t| t.trim().parse().ok())
                .unwrap_or(lo);
            Some((lo + hi) / 2.0)
        };
        let mut avg = 0.0; let mut parts: Vec<String> = Vec::new();
        for (prop, label) in [("Physical Damage", "Phys"),
                              ("Elemental Damage", "Ele"),
                              ("Fire Damage", "Fire"), ("Cold Damage", "Cold"),
                              ("Lightning Damage", "Lightning"),
                              ("Chaos Damage", "Chaos")] {
            if let Some(v) = get(prop) {
                if let Some(a) = range_avg(&v) {
                    avg += a;
                    parts.push(format!("{label} {v}"));
                }
            }
        }
        let aps = get("Attacks per Second")
            .and_then(|v| v.parse::<f64>().ok());
        if avg > 0.0 {
            if let Some(aps) = aps.filter(|a| *a > 0.0) {
                let mut line = format!("Total DPS: {:.0}", avg * aps);
                parts.push(format!("{aps:.2} APS"));
                if let Some(crit) = get("Critical Hit Chance") {
                    parts.push(format!("Crit {crit}"));
                }
                line.push_str(&format!(" ({})", parts.join(" \u{b7} ")));
                return Some(line);
            }
        }
    }
    get("Spirit").map(|v| format!("Spirit: {v}"))
}

/// Fragment, key, invitation and splinter classes. These
/// price by exact type on the Currency Exchange, never as
/// gear with modifier rows. Clipboard class is plural
/// "Map Fragments" (Kulemak's Invitation, Leonardo
/// 2026-12-27), which the old "Fragments" entry missed, so
/// the flavour sentence became a New mod and matched 0.
pub fn is_fragment_key_class(item_class: &str) -> bool {
    matches!(item_class.trim(),
        "Fragments" | "Fragment" | "Map Fragments" | "Map Fragment"
        | "Splinters" | "Splinter" | "Breachstones" | "Breachstone"
        | "Simulacrum" | "Trial Keys" | "Trial Key"
        | "Pinnacle Keys" | "Pinnacle Key" | "Vault Keys" | "Vault Key"
        | "Reliquary Keys" | "Reliquary Key" | "Abyss Keys" | "Abyss Key"
        | "Invitations" | "Invitation" | "Keys" | "Key")
}
/// Every class that prices on the exchange by exact type:
/// stackable currency, augments, essences, omens, catalysts
/// and the fragment and key family above.
pub fn is_exchange_item_class(item_class: &str) -> bool {
    is_fragment_key_class(item_class)
        || matches!(item_class.trim(),
            "Stackable Currency" | "Augments" | "Essences"
            | "Omens" | "Catalysts")
}

/// Item classes that can carry rune sockets in PoE2.
pub fn supports_sockets(item_class: &str) -> bool {
    matches!(item_class.trim(), "Helmets" | "Body Armours" | "Gloves" | "Boots"
        | "Shields" | "Tower Shields" | "Crest Shields" | "Targes" | "Bucklers"
        | "Foci" | "Quivers" | "Bows" | "Claws" | "Daggers" | "Rune Daggers"
        | "Sceptres" | "Staves" | "Warstaves" | "Quarterstaves" | "Wands" | "Crossbows" | "Spears"
        | "Flails" | "Talismans" | "Traps" | "One Hand Axes" | "One Hand Maces"
        | "One Hand Swords" | "Two Hand Axes" | "Two Hand Maces" | "Two Hand Swords")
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

fn origins_of(line: &str) -> Vec<Origin> {
    // Game spellings vary: Forgemarked, Forge-marked, Reforged,
    // Blood-marked. Normalize separators so every spelling of a
    // reforge result is red, never plain fractured yellow.
    let l = line.to_lowercase().replace('-', "");
    let mut out = Vec::new();
    // Order is display order: desecrated bone before fractured orb.
    for (tag, origin) in [("(desecrated)", Origin::Desecrated),
        ("(bloodmark)", Origin::Bloodmark), ("(bloodmarked)", Origin::Bloodmark),
        ("(bloodforged)", Origin::Bloodmark),
        ("(forgemark)", Origin::Forgemark), ("(forgemarked)", Origin::Forgemark),
        ("(reforged)", Origin::Forgemark), ("(bloodforged)", Origin::Bloodmark),
        ("(fractured)", Origin::Fractured), ("(essence)", Origin::Essence),
        ("(crafted)", Origin::Crafted), ("(corrupted)", Origin::Corrupted),
        ("(enchant)", Origin::Enchant), ("(implicit)", Origin::Implicit),
        ("(prefix)", Origin::Prefix), ("(suffix)", Origin::Suffix)] {
        if l.contains(tag) { out.push(origin); }
    }
    if l.contains("(rune)") || l.contains("(added rune)") { out.push(Origin::Rune); }
    if out.is_empty() { out.push(Origin::Unknown); }
    out
}

const KNOWN: &[&str] = &["Resistance","Cast Speed","Spell Damage","Chaos Damage","Mana","Energy Shield",
    "Intelligence","Strength","Dexterity","Life","Spirit","Critical","Movement Speed","Armour","Evasion",
    "Level of all","Freeze Buildup","Arcane Surge","Rarity","Attack Speed","Damage","Regeneration","Accuracy",
    "Stun Threshold","Physical Damage Reduction","Block chance","Light Radius"];

/// Item properties/defences shown as chips, never as suffix modifiers.
const PROPERTIES: &[&str] = &["Armour", "Evasion Rating", "Energy Shield", "Ward", "Runic Ward",
    "Block", "Block chance",
    "Item Rarity", "Monster Pack Size", "Waystone Drop Chance", "Monster Rarity",
    "Monster Effectiveness", "Revives Available",
    "Physical Damage", "Elemental Damage", "Chaos Damage", "Fire Damage", "Cold Damage",
    "Lightning Damage", "Critical Hit Chance", "Attacks per Second", "Spirit"];

#[derive(Clone)]
struct BraceHeader { origins: Vec<Origin>, affix: Option<String>, tier: Option<u8>, veiled: bool, group: u32, tags: Vec<String> }

/// Advanced description header line, e.g.
/// { Prefix Modifier "Aggressor's" (Tier: 2) — Life, Armour, Evasion }
/// { Suffix Modifier "of Magma" (Tier: 2) — Elemental, Fire, Resistance }
/// { Implicit Modifier ... } / { Fractured Prefix Modifier ... }
/// { Enhancement } / { Corruption Enhancement \u{2014} Evasion, Energy Shield }
fn parse_brace_header(line: &str, group: u32) -> Option<BraceHeader> {
    // EVERY brace line is advanced-description metadata for the next
    // line, never a modifier row. Not all contain "Modifier":
    // { Corruption Enhancement \u{2014} Evasion, Energy Shield } (The Vertex,
    // Leonardo v0.1.17: it became a New row and inflated unmapped),
    // { Enhancement } (anoint), { Unique Modifier }, { Rune ... }.
    let inner = line.strip_prefix('{')?.strip_suffix('}')?.trim();
    if inner.is_empty() { return None; }
    let lower = inner.to_lowercase().replace('-', "").replace(' ', "");
    let mut origins: Vec<Origin> = Vec::new();
    // A mod can carry several origins at once: Woe Beads Gold Amulet
    // mod came from desecrated and is fractured (Leonardo). Collect
    // every special origin in the header, bone before orb.
    if lower.contains("desecrated") { origins.push(Origin::Desecrated); }
    // 1.0 reforging marks are their own origins, red with the
    // material icon, never plain fractured yellow (Leonardo).
    if lower.contains("bloodmark") || lower.contains("bloodforged") { origins.push(Origin::Bloodmark); }
    if lower.contains("forgemark") || lower.contains("reforged") { origins.push(Origin::Forgemark); }
    if lower.contains("breach") { origins.push(Origin::Breach); }
    if lower.contains("fractured") { origins.push(Origin::Fractured); }
    if lower.contains("essence") { origins.push(Origin::Essence); }
    if lower.contains("crafted") { origins.push(Origin::Crafted); }
    if lower.contains("corruptionenhancement") || lower.contains("corruptionenchantment") {
        origins.push(Origin::Corrupted);
    } else if lower.contains("enhancement") || lower.contains("enchant") {
        origins.push(Origin::Enchant);
    }
    if lower.contains("rune") || lower.contains("augment") || lower.contains("socketable") {
        origins.push(Origin::Rune);
    }
    if lower.contains("unique") { origins.push(Origin::Unique); }
    // Side is identity beside the special origin: a
    // Fractured Suffix or Essence Suffix still occupies a
    // suffix, which Base item empty counts need exact.
    if lower.contains("implicit") {
        if !origins.contains(&Origin::Implicit) {
            origins.push(Origin::Implicit);
        }
    } else if lower.contains("prefix") {
        origins.push(Origin::Prefix);
    } else if lower.contains("suffix") {
        origins.push(Origin::Suffix);
    }
    if origins.is_empty() {
        // Breach ring mods arrive as { Breach Prefix Modifier } /
        // { Breach Suffix Modifier } / { Breach Implicit Modifier }:
        // they are ordinary searchable prefix/suffix/implicit rolls
        // on the exact Mnemonic/Breach base, never Unknown/New.
        origins.push(if lower.contains("corrupted") {
            Origin::Corrupted
        } else { Origin::Unknown });
    }
    let affix = inner.split('"').nth(1).map(|s| s.to_string());
    let tier = inner.split("Tier:").nth(1)
        .and_then(|rest| first_number(rest)).map(|n| n as u8);
    let veiled = lower.contains("veiled") || affix.as_deref() == Some("Veiled");
    // Header tags after the dash: "— Life, Armour, Evasion".
    let tags: Vec<String> = inner.split(['\u{2014}', '\u{2013}']).nth(1)
        .map(|rest| rest.split(',').map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty()).collect())
        .unwrap_or_default();
    Some(BraceHeader { origins, affix, tier, veiled, group, tags })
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
            // Range separator is the '-' after a digit, so a
            // negative unique roll keeps its range:
            // -33(-40--20)% Lightning Resistance on Doryani's
            // Prototype split at the first '-' and lost it.
            for (i, c) in inner.char_indices().skip(1) {
                if c != '-' { continue; }
                let (a, b) = inner.split_at(i);
                if let (Ok(lo), Ok(hi)) = (a.trim().parse::<f64>(),
                    b[1..].trim().parse::<f64>()) {
                    range = Some((lo, hi));
                    break;
                }
            }
            // Origin tags and ranges never enter the display/search text.
        } else {
            out.push(c);
        }
    }
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let joined = joined.split(" \u{2014} Unscalable Value").next().unwrap_or(&joined)
        .split(" - Unscalable Value").next().unwrap_or(&joined).trim().to_string();
    (joined, range)
}

/// Default search minimum, EE2 rounding: 90% of the roll
/// floored, never below the tier range low, never above the
/// roll itself. Dread Spiral proof 2026-12-25: evasion 101
/// -> EE2 min 90 (not rounded 91), leech 6.87 -> 6.1;
/// tier floors still lift cold 31 (29-34) -> 29 and cast
/// 20 (19-20) -> 19.
fn default_min(value: Option<f64>, range: Option<(f64, f64)>, _gain_mod: bool) -> Option<f64> {
    value.map(|v| {
        if v <= 0.0 { return v; }
        let mut m = if v.fract() == 0.0 {
            (v * 0.9).floor()
        } else {
            (v * 0.9 * 10.0).floor() / 10.0
        };
        // EE2 mins keep the tier floor: chaos 36 -> 35, cast 20 -> 19,
        // spell damage 74 -> 67, gain mana 30 -> 28.
        if let Some((lo, _)) = range { m = m.max(lo); }
        m.min(v)
    })
}

/// EE2 unique roll min: the roll minus 10% of its roll range
/// width, floored, never below the range low. Doryani's
/// Prototype (Leonardo 2026-12-26): 90(50-100)% increased
/// Armour and Evasion min 85, +72(60-80) Life min 70,
/// -33(-40--20)% Lightning Resistance min -35. The rare 90%
/// rule gave 81 / 64 / -33 and, stacked on pseudo and
/// defence-total rows, matched 3 against EE2's 205.
fn unique_min(value: Option<f64>, range: Option<(f64, f64)>) -> Option<f64> {
    match (value, range) {
        (Some(v), Some((lo, hi))) if hi > lo => {
            let m = v - (hi - lo) * 0.1;
            let m = if v.fract() == 0.0 { m.floor() }
                else { (m * 10.0).floor() / 10.0 };
            Some(m.max(lo).min(v))
        }
        _ => default_min(value, range, false),
    }
}


/// Item state lines: chips/flags, never modifier rows.
fn is_state_line(line: &str) -> bool {
    matches!(line, "Corrupted" | "Twice Corrupted" | "Double Corrupted"
        | "Fractured Item" | "Forgemarked" | "Bloodmarked" | "Reforged"
        | "Mirrored" | "Sanctified" | "Split"
        | "Synthesised Item" | "Unidentified" | "Empty Socket")
        || (line.starts_with("Unidentified (Tier ") && line.ends_with(')'))
}

/// Phrases the game prints inside the item that are not modifiers:
/// flavour quotes, usage instructions, gem/support descriptions and
/// parenthetical explanations. Real no-number mods (Has no Attribute
/// Requirements, Cannot be Frozen) must survive, so this is a
/// denylist of sentence shapes, never "no number = drop".
fn is_phrase_line(line: &str) -> bool {
    let l = line.to_lowercase();
    line.starts_with('"') || line.starts_with('\u{201c}')
        || (line.starts_with('(') && !line[1..].starts_with(|c: char| c.is_ascii_digit() || c == '+' || c == '-'))
        || l.starts_with("right click") || l.starts_with("shift click")
        || l.starts_with("place into") || l.starts_with("place this")
        || l.starts_with("supports ") || l.starts_with("can be used")
        || l.starts_with("travel to") || l.starts_with("opens a portal")
        || l.starts_with("this item") || l.starts_with("drag ")
        || l.starts_with("use this") || l.starts_with("consumes ")
        // Flask/charm inherent properties, never searchable
        // mods (Ultimate Mana Flask: Recovers/Currently has
        // checked as New zeroed the search, EE2 2887 matched).
        || l.starts_with("recovers ") || l.starts_with("currently has ")
        || l.starts_with("lasts ")
        || l.starts_with("note:") || l.starts_with("requires")
}

/// Bare socketable name line (no stat, no number): "Greater Glacial
/// Rune", "Atziri's Soul Core of Devotion", "Carved Cunning Idol".
/// It is provenance with its own icon/color, disabled in search,
/// never an Unknown modifier. Stat lines carry a number or a verb
/// phrase and never match.
fn bare_socketable_name(line: &str) -> Option<String> {
    if crate::skills::is_granted_skill_name(line) { return None; }
    if first_number(line).is_some() || line.split_whitespace().count() > 6 { return None; }
    let l = line.to_lowercase();
    if l.ends_with(" rune") || l.contains(" soul core") || l.ends_with(" idol")
        || l.ends_with(" talisman") {
        Some(line.trim().trim_end_matches('.').to_string())
    } else { None }
}

/// Tablet uses remaining in every clipboard shape the game
/// or a plain copy can print: "10 uses remaining" under the
/// implicit, "1 use remaining", or a labelled property line
/// "Uses Remaining: 7" / "Remaining Uses: 7". A modifier
/// granting additional uses is not the remaining count.
pub fn tablet_uses_value(line: &str) -> Option<f64> {
    let l = line.trim().to_lowercase();
    if l.contains("additional") { return None; }
    // Number anchored to the phrase, never the first number
    // anywhere: "Adds a Mirror of Delirium to a Map 10 uses
    // remaining" and "(7 uses remaining)" both read the
    // count beside the phrase.
    for phrase in ["uses remaining", "use remaining"] {
        if let Some(at) = l.find(phrase) {
            let before = &line[..at];
            let mut last = None;
            let mut cur = String::new();
            for c in before.chars() {
                if c.is_ascii_digit() { cur.push(c); }
                else if !cur.is_empty() {
                    last = cur.parse::<f64>().ok();
                    cur.clear();
                }
            }
            if !cur.is_empty() { last = cur.parse::<f64>().ok(); }
            if let Some(v) = last.filter(|v| *v > 0.0) {
                return Some(v);
            }
            // Labelled shape "Uses Remaining: 7" and
            // parenthetical "Uses remaining (7)".
            if let Some(v) = first_number(&line[at + phrase.len()..])
                .filter(|v| *v > 0.0) {
                return Some(v);
            }
        }
    }
    for label in ["remaining uses", "remaining use",
                  "tablet uses", "uses"] {
        if l.starts_with(label) {
            if let Some(v) = line.split(':').nth(1)
                .and_then(first_number).filter(|v| *v > 0.0) {
                return Some(v);
            }
        }
    }
    None
}

/// Display label for the uses pseudo row, singular at 1:
/// "1 use remaining (Tablets)", never "1 uses".
pub fn tablet_uses_label(value: f64) -> String {
    if (value - 1.0).abs() < f64::EPSILON {
        "1 use remaining (Tablets)".into()
    } else {
        format!("{value:.0} uses remaining (Tablets)")
    }
}
pub fn is_tablet_uses_mod(m: &Modifier) -> bool {
    tablet_uses_value(&m.name).is_some()
        && !m.name.to_lowercase().contains("additional")
}

/// Parse the text the game copies with Ctrl+C / Ctrl+Alt+C (advanced
/// description). Brace headers carry origin, affix name and tier; the next
/// line is the actual modifier. Defences are properties, not modifiers.
/// Unknown modifiers are kept as raw text with Origin::Unknown, never hidden.
pub fn parse_item(text: &str) -> Item {
    let mut item = Item { raw_text: text.to_string(), ..Default::default() };
    let sections: Vec<&str> = text.split("--------").collect();
    let mut header_lines: Vec<&str> = Vec::new();
    let mut pending: Option<BraceHeader>;
    let mut next_group = 1u32;
    let mut after_corrupted = false;
    let mut fractured_state_source: Option<Origin> = None;
    // Unusable item (Beira's Anguish charm, Leonardo 2026-12-25):
    // the copy puts "You cannot use this item. Its stats will be
    // ignored" alone in the header section and pushes name/base
    // into the next section. Taking the warning as the base made
    // name/base New modifier rows, marked the identified unique
    // unidentified and sent the warning as trade type (HTTP 400
    // Unknown item base type) while EE2 matched 7760. The
    // warning is never name/base/mod; when it displaces the
    // header, the next section's first plain lines are name/base.
    let explicit_unidentified = text.lines().map(|l| l.trim()).any(|l|
        l == "Unidentified"
        || (l.starts_with("Unidentified (Tier ") && l.ends_with(')')));
    let mut header_displaced = false;
    let mut displaced_taken = 0usize;
    for (si, sec) in sections.iter().enumerate() {
        // A brace header belongs to one modifier group in one
        // section. Hybrid mods print several stat lines under
        // that one header (of Radiance: Accuracy Rating, then
        // Light Radius), so it persists across those lines
        // below, but never across a separator into the next
        // section (implicit group, then explicit group).
        pending = None;
        // Unique flavour prose is its own separator section of
        // numberless sentences after the mods (Windscream: "The
        // mocking wind..." / "The haunting screams..."). It must
        // never become New checked modifiers zeroing the search.
        let sec_lines: Vec<&str> = sec.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        // Rare/magic bases can carry one flavour sentence too
        // (Victory Tether Invoking Belt: "It is our hands that
        // join." became a checked New mod, Leonardo v0.1.49).
        // A trailing separator section of numberless prose after
        // real mods is flavour at any rarity; a lone sentence
        // ending in a period is prose, real no-number mods do
        // not end in a period.
        let mut flavour_section = si > 0 && !item.modifiers.is_empty()
            && !sec_lines.is_empty()
            && sec_lines.iter().all(|l| first_number(l).is_none()
                && !l.starts_with('{') && !is_state_line(l)
                && (item.rarity == "Unique" || l.ends_with('.')));
        // Flask/charm base identity section: Lasts, Consumes,
        // Recovers and the base effect itself (+18% Chaos
        // Resistance on Amethyst Charm). The exact base or
        // unique name already carries it, so a plain effect
        // line here is never a searchable suffix roll.
        // Forsaken Bangle searched that effect as explicit
        // Chaos Resistance and matched 0 (Leonardo
        // 2026-12-27), while EE2 and Guia search only the
        // variable Unique Modifier rolls.
        let flask_charm = matches!(item.item_class.as_str(),
            "Flasks" | "Life Flasks" | "Mana Flasks" | "Charms");
        let inherent_section = flask_charm && sec_lines.iter().any(|l| {
            let l = l.to_lowercase();
            l.starts_with("lasts ") || l.starts_with("consumes ")
                || l.starts_with("recovers ")
                || l.starts_with("currently has ")
        });
        for line in sec.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
            if line.starts_with("You cannot use this item") {
                if si == 0 && header_lines.is_empty() { header_displaced = true; }
                pending = None; continue;
            }
            if let Some(v) = line.strip_prefix("Item Class:") {
                // Clipboard class is singular "Tablet" (Godless
                // Dictate screenshot); every other rule keys on
                // the plural class name, so normalize once here.
                // Missing this showed Base item on a tablet and
                // skipped the tablet search shape entirely.
                item.item_class = match v.trim() {
                    "Tablet" => "Tablets".into(),
                    other => other.into(),
                };
                continue;
            }
            if let Some(v) = line.strip_prefix("Rarity:") { item.rarity = v.trim().into(); continue; }
            if let Some(v) = line.strip_prefix("Item Level:") { item.item_level = v.trim().parse().ok(); continue; }
            if let Some(v) = line.strip_prefix("Waystone Tier:") { item.waystone_tier = v.trim().parse().ok(); continue; }
            if let Some(v) = line.strip_prefix("Area Level:") { item.area_level = v.trim().parse().ok(); continue; }
            if let Some(v) = line.strip_prefix("Number of Trials:") { item.number_of_trials = v.trim().parse().ok(); continue; }
            if line.starts_with("Tier:") && (item.base.contains("Waystone") || item.name.contains("Waystone")) {
                item.waystone_tier = first_number(line).map(|n| n as u32); continue;
            }
            if (line.starts_with("Level:") || line.starts_with("Gem Level:"))
                && (item.rarity.eq_ignore_ascii_case("Gem")
                    || item.item_class.contains("Gems")) {
                item.gem_level = first_number(line).map(|n| n as u32)
                    .filter(|n| (1..=40).contains(n));
                pending = None; continue;
            }
            if line.starts_with("Quality") && line.contains(':') {
                // Quality only exists when the item text carries a
                // real Quality line. Catalyst quality on jewellery
                // always names its type, "Quality (Caster
                // Modifiers): +20%"; a bare generic Quality line on
                // a ring (Fate Nail) is not caster quality applied
                // and must not show or filter. Armour and weapons
                // carry plain "Quality: +20% (augmented)".
                let (head, value) = line.split_once(':').unwrap();
                let kind = head.find('(').and_then(|open| {
                    head[open + 1..].find(')').map(|close| head[open + 1..open + 1 + close].trim().to_string())
                }).filter(|k| !k.is_empty() && k != "augmented");
                let jewellery = matches!(item.item_class.as_str(),
                    "Rings" | "Amulets" | "Belts" | "Jewels" | "Abyss Jewels");
                let q = first_number(value).map(|n| n as u32).filter(|n| *n > 0);
                if q.is_some() && (!jewellery || kind.is_some()) {
                    item.quality = q;
                    item.quality_kind = kind;
                }
                continue;
            }
            if let Some(v) = line.strip_prefix("Sockets:") {
                // "Sockets: S S" identified, "Sockets: 1" on an
                // unidentified sceptre (EE2 chip Sockets: 1,
                // ours read 0, Leonardo 2026-12-25).
                item.sockets = v.trim().parse::<u32>()
                    .unwrap_or_else(|_| v.matches('S').count() as u32);
                continue;
            }
            if line == "Unidentified" || (line.starts_with("Unidentified (Tier ")
                && line.ends_with(')')) {
                item.unidentified = true;
                item.unidentified_tier = first_number(line).map(|n| n as u32);
                pending = None; continue;
            }
            if line == "Fractured Item" { item.fractured_item = true; pending = None; continue; }
            if matches!(line, "Forgemarked" | "Reforged") {
                item.fractured_item = true;
                fractured_state_source = Some(Origin::Forgemark);
                pending = None; continue;
            }
            if line == "Bloodmarked" {
                item.fractured_item = true;
                fractured_state_source = Some(Origin::Bloodmark);
                pending = None; continue;
            }
            if line == "Mirrored" { item.mirrored = true; pending = None; continue; }
            if line == "Sanctified" { item.sanctified = true; pending = None; continue; }
            if line == "Desecrated" { item.desecrated_item = true; pending = None; continue; }
            if line == "Corrupted" { item.corrupted = true; after_corrupted = true; pending = None; continue; }
            if line == "Twice Corrupted" || line == "Double Corrupted" {
                item.corrupted = true; item.twice_corrupted = true; after_corrupted = true; pending = None; continue;
            }
            // Flavour text follows the Corrupted state line on
            // uniques; nothing after it is a modifier.
            if after_corrupted && !is_state_line(line) { pending = None; continue; }
            if is_state_line(line) { pending = None; continue; }
            if let Some(v) = line.strip_prefix("Grants Skill:") {
                // "Level 12 Purity of Ice \u{2014} Unscalable Value": the
                // suffix is not part of the skill name; keeping it
                // broke the icon lookup and wrapped the line.
                let v = v.trim().split(" \u{2014} Unscalable Value").next().unwrap_or(v.trim())
                    .split(" - Unscalable Value").next().unwrap_or(v.trim()).trim();
                if let Some(rest) = v.strip_prefix("Level ") {
                    let mut it = rest.splitn(2, ' ');
                    item.grants_skill_level = it.next().and_then(|n| n.parse().ok());
                    item.grants_skill = it.next().map(|s| s.trim().into());
                } else { item.grants_skill = Some(v.into()); }
                if let Some(h) = pending.clone() {
                    item.grants_skill_origin = if h.affix.as_deref() == Some("of Blood")
                        || h.origins.contains(&Origin::Bloodmark) {
                        Some("Bloodmark".into())
                    } else if h.origins.contains(&Origin::Forgemark) {
                        Some("Forgemark".into())
                    } else if h.origins.contains(&Origin::Breach) {
                        Some("Breach".into())
                    } else if h.origins.contains(&Origin::Fractured) {
                        Some("Fractured".into())
                    } else { None };
                    if item.grants_skill_origin.is_some() {
                        item.fractured_item = true;
                    }
                }
                pending = None;
                continue;
            }
            if header_displaced && si == 1 {
                // Identified rare/unique carry name + base;
                // unidentified, magic and normal carry one line.
                let wanted = if matches!(item.rarity.as_str(), "Rare" | "Unique")
                    && !explicit_unidentified { 2 } else { 1 };
                if displaced_taken < wanted {
                    let plain = !line.starts_with('{') && !line.contains(':')
                        && first_number(line).is_none() && !is_state_line(line)
                        && !is_phrase_line(line)
                        && !line.starts_with("Grants ") && !line.starts_with("Has ")
                        && !line.starts_with("Cannot ") && !line.starts_with("Allocates ");
                    if plain {
                        header_lines.push(line);
                        displaced_taken += 1;
                        continue;
                    }
                    displaced_taken = wanted;
                }
            }
            if si == 0 { header_lines.push(line); continue; }
            if flavour_section { pending = None; continue; }
            if line.starts_with('"') || line.starts_with('\u{201c}') {
                // Flavour text section: the quote and everything
                // after it in this section is prose, not modifiers.
                flavour_section = true; pending = None; continue;
            }
            if is_phrase_line(line) { pending = None; continue; }
            if flask_charm && (line.starts_with("Used when ")
                || (inherent_section && pending.is_none()
                    && !line.starts_with('{'))) {
                // Trigger and base effect come with the exact
                // base type. Keeping the trigger made it the
                // unmapped New row in the Forsaken Bangle
                // screenshot, and keeping the effect zeroed
                // the search as a fake suffix.
                pending = None; continue;
            }
            // Bare granted skill name (Sigil of Power) is a skill,
            // never a rune socket or modifier.
            if crate::skills::is_granted_skill_name(line) {
                if item.grants_skill.is_none() {
                    item.grants_skill = Some(line.to_string());
                }
                pending = None;
                continue;
            }
            {
                if let Some(name) = bare_socketable_name(line) {
                    pending = None;
                    item.modifiers.push(Modifier {
                        raw: line.to_string(), value: None, name: line.to_string(),
                        origin: Origin::Rune, origins: vec![Origin::Rune], group: 0, tier: None, enabled: false,
                        min: None, max: None, affix: None, range: None,
                        socketable: Some(name), essence: None, tags: Vec::new(),
                    });
                    continue;
                }
            }
            // Socketable provenance: "Forged by the Betrayal of
            // Aldur" is the rune socketed in the item. It shows as
            // a Rune row with that rune's own icon and color, and
            // stays out of the search (it is not a stat filter).
            if let Some(socketable) = crate::socketables::socketable_name_from_line(line) {
                pending = None;
                item.modifiers.push(Modifier {
                    raw: line.to_string(), value: None, name: line.to_string(),
                    origin: Origin::Rune, origins: vec![Origin::Rune], group: 0, tier: None, enabled: false,
                    min: None, max: None, affix: None, range: None,
                    socketable: Some(socketable), essence: None, tags: Vec::new(),
                });
                continue;
            }
            if let Some(header) = parse_brace_header(line, next_group) {
                next_group += 1;
                pending = Some(header);
                continue;
            }
            // "Name: value" lines are properties/metadata (defences,
            // Cast Time, Mana Cost, Stack Size, Revives Available),
            // never modifiers. Grants Skill handled above; no real
            // modifier line carries a colon label.
            {
                if let Some((name, rest)) = line.split_once(':') {
                    let name = name.trim();
                    if !name.is_empty() && name.chars().count() <= 40
                        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                        pending = None;
                        if PROPERTIES.contains(&name) {
                            if let Some(value) = first_number(rest) {
                                item.properties.push(Property {
                                    name: if name == "Block chance" {
                                        "Block".into()
                                    } else { name.into() }, value,
                                    augmented: rest.contains("(augmented)"),
                                    text: rest.trim()
                                        .trim_end_matches("(augmented)").trim()
                                        .to_string(),
                                });
                            }
                        }
                        continue;
                    }
                }
            }
            // Clone, never take: one advanced-description header
            // covers every stat line of a hybrid modifier. Taking
            // it on Accuracy Rating left the next line, 15%
            // increased Light Radius, with no origin or tier, so
            // it showed as New while EE2 showed Suffix Tier 1
            // (Rage Ward helmet and Bramble Strike bow,
            // Leonardo 2026-12-26). The next brace header, a
            // separator, a state/property/provenance line or
            // flavour ends the group.
            let mut header = pending.clone();
            // A trailing (rune) line after an explicit group is
            // a separate socketable mod with no brace header of
            // its own (Ghoul Chant: fractured cast speed, then
            // Gain Chaos Damage (rune), then provenance). It
            // must never inherit the fractured header, or one
            // fractured mod counts as two and turns Forgemark.
            let line_origins = origins_of(line);
            if line_origins.contains(&Origin::Rune)
                && !header.as_ref().is_some_and(|h|
                    h.origins.contains(&Origin::Rune)) {
                header = None;
                pending = None;
            }
            let (clean, range) = clean_mod_line(line);
            if clean.is_empty() { continue; }
            let mut origins = header.as_ref().map(|h| h.origins.clone())
                .unwrap_or_else(|| line_origins.clone());
            // Header plus trailing tags can each carry one origin.
            for o in line_origins {
                if o != Origin::Unknown && !origins.contains(&o)
                    && !matches!(o, Origin::Prefix | Origin::Suffix | Origin::Implicit) {
                    origins.push(o);
                }
            }
            // Unrevealed desecrated placeholder (Ghoul Cry:
            // "{ Prefix Modifier \"Veiled\" }" + "Desecrated
            // Prefix"): EE2 counts it as Veiled: 1 chip and
            // searches misc desecrated=true, 5 of 6 stats, matched
            // 2. Ours made it a checked New modifier row with
            // a banner and matched 5 revealed items too.
            let veiled_placeholder = header.as_ref().map(|h| h.veiled).unwrap_or(false)
                || matches!(clean.to_lowercase().as_str(),
                    "desecrated prefix" | "desecrated suffix"
                    | "veiled prefix" | "veiled suffix"
                    | "unrevealed prefix" | "unrevealed suffix");
            if veiled_placeholder {
                pending = None;
                item.veiled_count += 1;
                if clean.to_lowercase().contains("desecrated")
                    || origins.contains(&Origin::Desecrated) {
                    item.desecrated_item = true;
                }
                continue;
            }
            // +20 Maximum Quality is Essence of the Breach mod,
            // often Fractured+Crafted in header. Essence wins
            // over Crafted so its icon shows beside Fractured.
            let clean_lower = clean.to_lowercase();
            let header_affix = header.as_ref().and_then(|h| h.affix.as_deref());
            let affix_essence = header.as_ref().and_then(|h| h.affix.as_deref())
                .map(|a| a.to_lowercase().contains("essence")).unwrap_or(false);
            if affix_essence && !origins.contains(&Origin::Essence) {
                origins.push(Origin::Essence);
            }
            // Essence guaranteed mod under Crafted header (Fate
            // Nail crafted lightning resistance): essence art.
            // Alloy hybrids are Crafted, never an essence
            // inferred per component (Transcendent Gain Cold
            // plus Cast Speed, Celestial Mana plus Spell
            // level). A crafted singleton guarantee keeps
            // the old essence art rule.
            let alloy_text = clean_lower.contains("extra cold damage")
                || clean_lower.contains("level of all spell skills")
                || header_affix == Some("of the Stars");
            if origins.contains(&Origin::Crafted) && !alloy_text
                && header.as_ref().and_then(|h| h.affix.as_deref()).is_some()
                && crate::essences::essence_for_mod(&clean).is_some()
                && !origins.contains(&Origin::Essence) {
                origins.push(Origin::Essence);
            }
            // Breach Ring base implicit +20 Maximum Quality is
            // an implicit in EE2, never Essence/crafted: our
            // crafted-family search matched 42 vs EE2 114 on
            // Dread Spiral (2026-12-25). Only non-implicit
            // Maximum Quality is the Essence of the Breach mod.
            if clean.to_lowercase().contains("maximum quality")
                && !origins.contains(&Origin::Implicit) {
                origins.retain(|o| *o != Origin::Crafted);
                if !origins.contains(&Origin::Essence) { origins.push(Origin::Essence); }
            }
            // Fractured source identification (Leonardo): the
            // placeholder itself reads Forgemark / Bloodmarked by
            // X before reforge, a Bloodforged result carries the
            // exclusive affix name "of Blood", and +20 Maximum
            // Quality is Essence of the Breach fractured in 1.0.
            // Plain single fractured left over stays generic
            // Fractured: clipboard proof from Leonardo PC log
            // 2026-12-25, his Forgemark Ghoul Chant copies only
            // "{ Fractured Suffix Modifier ... }" plus
            // "Fractured Item", identical to a Fracturing Orb
            // mod, so naming the orb was a guess.
            if clean_lower.starts_with("bloodmarked by")
                || header_affix == Some("of Blood") {
                origins.retain(|o| *o != Origin::Fractured);
                if !origins.contains(&Origin::Bloodmark) {
                    origins.push(Origin::Bloodmark);
                }
            } else if matches!(clean_lower.as_str(),
                "forgemark" | "greater forgemark" | "perfect forgemark"
                | "upgrading forgemark") {
                origins.retain(|o| *o != Origin::Fractured);
                if !origins.contains(&Origin::Forgemark) {
                    origins.push(Origin::Forgemark);
                }
            }
            if clean_lower.contains("maximum quality")
                && origins.iter().any(|o| matches!(o,
                    Origin::Fractured | Origin::Essence | Origin::Crafted)) {
                origins.retain(|o| !matches!(o,
                    Origin::Fractured | Origin::Essence | Origin::Crafted));
                if !origins.contains(&Origin::Breach) {
                    origins.push(Origin::Breach);
                }
            }
            // 1.0 marks replace plain fractured display: a
            // Forgemark/Bloodmark mod is red with its material
            // icon, never yellow Fracturing Orb (Ghoul Chant).
            if origins.iter().any(|o| matches!(o, Origin::Forgemark | Origin::Bloodmark)) {
                origins.retain(|o| *o != Origin::Fractured);
            }
            origins.sort_by_key(|o| match o {
                Origin::Forgemark | Origin::Bloodmark => 0,
                Origin::Desecrated => 1, Origin::Essence | Origin::Breach => 2,
                Origin::Fractured => 3, _ => 4 });
            let mut origin = if origins.contains(&Origin::Breach)
                && !origins.contains(&Origin::Fractured) {
                origins.iter().find(|o| matches!(o,
                    Origin::Implicit | Origin::Prefix | Origin::Suffix))
                    .cloned().unwrap_or_else(|| origins[0].clone())
            } else { origins[0].clone() };
            let known = KNOWN.iter().any(|k| clean.contains(k));
            // Only plain-copy lines get the known-word guess. A brace
            // header already told us the origin; Unknown there (unique
            // mods) stays New instead of a fabricated Suffix.
            if header.is_none() && origin == Origin::Unknown && known { origin = Origin::Suffix; origins = vec![Origin::Suffix]; }
            let mut value = first_number(&clean);
            // Quality-boosted implicit (14% cast) must not search:
            // no real quality line yet at mod time for jewellery,
            // clamp implicit roll to its range top (10% Pearl Ring).
            if origins.contains(&Origin::Implicit) {
                if let (Some(v), Some((_, hi))) = (value, range) {
                    if v > hi { value = Some(hi); }
                }
            }
            // EE2 default selection (create-stat-filters.ts): explicit
            // prefix/suffix only when tier <= 2, desecrated/crafted off,
            // implicit/fractured/enchant/rune on. Enabling every mod
            // ANDs the query to zero (Fate Nail). Unknown tier (plain
            // copy, unique rolls) stays on. User can re-check any mod
            // and Search re-runs with the edited set.
            let tier = header.as_ref().and_then(|h| h.tier);
            // Resistances by exact type are part of the default
            // comparable set (Leonardo): cast+chaos alone priced
            // Fate Nail from Breach quality rings. A resistance
            // roll defines the ring, whatever its tier/origin
            // (crafted lightning included), runes stay optional.
            // EE2 defaults (Ghoul Chant screenshot 2026-12-24):
            // strong explicit + desecrated T1/T2 on, augment/rune,
            // fractured and essence/crafted off. Essence cold
            // checked zeroed our staff while EE2 matched 19.
            // Resistance exception only for plain explicit rolls,
            // never essence/crafted (Fate Nail crafted lightning
            // starts off, user re-checks + Search).
            // Fractured/essence/crafted/rune start off, EXCEPT flat
            // maximum Mana: it is a core comparable roll (Bramble
            // Claw screenshot v0.1.44: fractured +78 Mana unchecked
            // left only pseudo+ES, 602 matched, Suggested 0.7
            // nonsense). Mana checked, pseudo, ES local/increased
            // on; fractured/essence/leech/gain/withered stay off.
            let is_flat_mana = clean.contains("to maximum Mana");
            // Chaos resistance is a core comparable roll even
            // fractured (Apocalypse Suit: ES841 body, fractured
            // +19 Chaos; live trade ES>=757 + pseudo>=43 alone
            // matched 4638 from 4 Chaos, adding chaos>=17 matched
            // 292 from 2 Divine). It starts checked like flat
            // Mana; rune chaos stays optional.
            let is_chaos_resistance = clean.contains("Chaos Resistance")
                && !origins.contains(&Origin::Rune);
            let special_off = (clean.contains("Maximum Quality") && !origins.contains(&Origin::Implicit)) || !is_flat_mana && !is_chaos_resistance
                && origins.iter().any(|o| matches!(o,
                Origin::Crafted | Origin::Essence | Origin::Forgemark
                | Origin::Bloodmark | Origin::Fractured
                | Origin::Rune));
            let is_resistance = clean.contains("Resistance") && !special_off;
            // Bramble Claw gloves (Leonardo v0.1.43): Withered
            // Magnitude implicit, leech and gain-on-kill ANDed
            // with mana/fire/ES zeroed the search. EE2 leaves
            // these weak situational mods unchecked; the strong
            // comparable set is pseudo res + mana + local ES.
            // Gain-on-kill stays checked on weapons (Ghoul Chant
            // EE2 checks Gain 30 Mana min 28); on armour it is a
            // weak suffix that starves gloves/boots searches.
            let armour_class = matches!(item.item_class.as_str(),
                "Helmets" | "Body Armours" | "Gloves" | "Boots" | "Shields"
                | "Tower Shields" | "Crest Shields" | "Targes" | "Bucklers");
            // Situational belt suffixes starve the search the
            // same way (Victory Tether audit 2026-12-24: spell
            // damage during flask + remnants chance ANDed with
            // pseudo/charm/cast/mana-regen matched 0 live;
            // without those two, 4 instant listings). They start
            // unchecked, user re-checks + Search.
            let weak_off = clean.starts_with("Allocates ")
                // Conditional on another equipped item (Woe Beads
                // desecrated 46% increased Energy Shield from
                // Equipped Body Armour): EE2 leaves it unchecked
                // and checks the pseudo ES row instead; ANDing
                // it with spell skills + rarity + pseudo res
                // matched 0 against EE2 matched 10.
                || clean.contains("from Equipped")
                || clean.contains("during any Flask Effect")
                || clean.contains("chance for Remnants")
                || clean.contains("Withered Magnitude")
                || clean.contains("Physical Thorns damage")
                || clean.to_lowercase().contains("leech")
                || (armour_class && (clean.contains("per Enemy Killed")
                    || clean.contains("per enemy killed")
                    || clean.contains("on Kill")));
            // Defence components on body/helmet/boots start
            // unchecked: the total defence property filter
            // (equipment es/ar/ev at 90% of Q20, trade.rs) is
            // the comparable. ANDing split flat ES (+90 and
            // +25), suffix inc ES 33 and essence inc ES 72
            // searched one crafted shape: 7 listings, Suggested
            // 15 Divine, while total ES841 + pseudo + chaos
            // trades at 2-5 Divine live. The hybrid rune 40%
            // is already inside the 841 total, never a separate
            // filter. Gloves keep the proven Bramble shape.
            let defence_total_class = matches!(item.item_class.as_str(),
                "Body Armours" | "Helmets" | "Boots" | "Gloves"
                | "Shields" | "Tower Shields" | "Crest Shields"
                | "Targes" | "Bucklers" | "Foci")
                && item.properties.iter().any(|p| matches!(p.name.as_str(),
                    "Armour" | "Evasion Rating" | "Energy Shield" | "Block"));
            let defence_component = defence_total_class && (
                clean.contains("to maximum Energy Shield")
                || clean.contains("to Armour")
                || clean.contains("to Evasion Rating")
                || (clean.contains("increased") && (clean.contains("Energy Shield")
                    || clean.contains("Armour") || clean.contains("Evasion")
                    || clean.contains("Block chance") || clean.contains("Ward"))
                    && !clean.contains("Recharge")
                    && !clean.contains("maximum Energy Shield")));
            // Waystone explicit mods start unchecked (EE2 Dark
            // Route: ANDing all 8 explicit mods matched 1 listing
            // while EE2 matched 4 by the pseudo map stats).
            let waystone_mod = item.item_class == "Waystones";
            // Tablet like EE2 (Godless Dictate Ritual Tablet):
            // exact base, Not Corrupted, 5 of 5 stats checked at
            // exact mins, uses remaining pseudo min 10, rarity
            // 10, pack size 7, defer 27, reroll 30, matched 2.
            // The implicit "Adds Ritual Altars to a Map" is the
            // base identity, never a checked stat; uses remaining
            // is the pseudo row. Our 90% mins, unchecked rarity
            // and 4 unmapped stats matched 10000 at 1 Chaos.
            let tablet_mod = item.item_class == "Tablets";
            let tablet_uses = tablet_mod
                && tablet_uses_value(&clean).is_some();
            let enabled = if tablet_mod {
                // Uses remaining prints under the implicit
                // header beside Adds Ritual Altars, but it is
                // the checked pseudo row, never an implicit stat.
                tablet_uses || !origins.contains(&Origin::Implicit)
            } else if item.rarity == "Unique" {
                // EE2 unique preset (Doryani's Prototype,
                // Leonardo 2026-12-26): every variable roll
                // checked at its range min, fixed and
                // no-number mods unchecked, name + base carry
                // the fixed identity. Defence components and
                // weak situational rolls stay checked here,
                // unlike rares: the increased Armour and
                // Evasion roll IS the comparable, there is no
                // defence-total row on a unique. Rune and
                // crafted/essence/fractured rolls stay off.
                // A plain copy carries no ranges or headers,
                // so numeric rolls stay checked there.
                value.is_some() && !special_off
                    && !origins.contains(&Origin::Rune)
                    && range.map(|(lo, hi)| lo < hi)
                        .unwrap_or(header.is_none())
            } else { !waystone_mod
                && !(origin == Origin::Unique && value.is_none())
                && !special_off && !weak_off && !defence_component
                && (is_resistance
                // Rarity is a core value roll on jewellery
                // (Pain Hold ring EE2 checks 18% rarity min 16
                // among its 5 stats); on armour it stays a
                // weak suffix that starves the comparable.
                || (clean.contains("Rarity of Items")
                    && matches!(item.item_class.as_str(),
                        "Rings" | "Amulets" | "Belts")
                    && tier.map(|t| t <= 2).unwrap_or(true))
                || (!clean.contains("Rarity of Items")
                && match origin {
                    // EE2 staff checks 74% spell damage T3 too:
                    // rare weapons key on every strong explicit.
                    Origin::Prefix | Origin::Suffix | Origin::Desecrated =>
                        tier.map(|t| t <= 2 || matches!(item.item_class.as_str(),
                            "Staves" | "Warstaves" | "Quarterstaves" | "Wands" | "Sceptres" | "Bows"
                            | "Crossbows" | "Spears" | "Flails" | "Daggers"
                            | "Rune Daggers" | "Claws" | "Talismans"
                            | "One Hand Axes" | "One Hand Maces" | "One Hand Swords"
                            | "Two Hand Axes" | "Two Hand Maces" | "Two Hand Swords"))
                            .unwrap_or(true),
                    _ => true,
                })) };
            let clean = match (first_number(&clean), value) {
                (Some(old), Some(new)) if old != new =>
                    clean.replacen(&format!("{old:.0}"), &format!("{new:.0}"), 1),
                _ => clean,
            };
            let socketable = if origins.contains(&Origin::Rune) {
                crate::socketables::socketable_name_for_effect(&clean).map(String::from)
            } else { None };
            let essence = if origins.contains(&Origin::Essence)
                || origins.contains(&Origin::Breach) {
                crate::essences::essence_for_mod(&clean).map(String::from)
            } else { None };
            if tablet_uses {
                value = tablet_uses_value(&clean).or(value);
            }
            if tablet_mod && value.is_none()
                && clean.to_lowercase().contains("an additional") {
                // Singular count mod, official value is 1,
                // searched min 1 like EE2 and Guia.
                value = Some(1.0);
            }
            let display_name = if tablet_uses {
                // EE2 pseudo row label, official stat text.
                tablet_uses_label(value.unwrap_or(0.0))
            } else { clean.clone() };
            if clean.starts_with("Allocates ") { pending = None; }
            item.modifiers.push(Modifier {
                raw: line.to_string(), value, name: display_name,
                origin, origins,
                group: header.as_ref().map(|h| h.group).unwrap_or(0),
                tier,
                enabled,
                // Tablet stats search at the exact roll, never
                // the generic 90% EE2 gear rounding.
                // Reduced Attribute Requirements searches the
                // increased stat at max -30, EE2 exact min 30
                // (Ghoul Cry), never the 90% min 27.
                // Modifier(s) allowed is a discrete count:
                // exact roll, never 90% (+2 -> 1 pulls +1
                // bases in, +1 -> 0 matches everything).
                // A tiered advanced line with no roll range is
                // fixed at that tier, so its tier floor is the
                // roll itself: Light Radius 15 min 15 and
                // additional Physical Damage Reduction 6 min 6
                // in EE2, never 90% mins 13 and 5.
                min: if tablet_mod
                    || (tier.is_some() && range.is_none())
                    || clean.to_lowercase().contains("maximum quality")
                    || clean.contains("to Level of all")
                    || clean.contains("Modifier allowed")
                    || clean.contains("Modifiers allowed")
                    || clean.contains("reduced Attribute Requirements") {
                    value
                } else if item.rarity == "Unique" {
                    unique_min(value, range)
                } else {
                    default_min(value, range, clean.starts_with("Gain "))
                }, max: None,
                affix: if tablet_uses { Some("Pseudo".into()) }
                    else { header.as_ref().and_then(|h| h.affix.clone()) }, range,
                socketable,
                essence,
                tags: header.as_ref().map(|h| h.tags.clone())
                    .unwrap_or_default(),
            });
        }
    }
    // Item-level Forgemarked/Bloodmarked state: every plain
    // fractured mod on it is that reforge result, red.
    if let Some(source) = fractured_state_source {
        for m in &mut item.modifiers {
            if m.has_origin(&Origin::Fractured) {
                for o in &mut m.origins {
                    if *o == Origin::Fractured { *o = source.clone(); }
                }
                if m.origins.is_empty() { m.origins = vec![source.clone()]; }
                if m.origin == Origin::Fractured { m.origin = source.clone(); }
            }
        }
    }
    // More than one fractured modifier can only come from one
    // reforge batch: Fracturing Orb and Essence of the Breach
    // each fracture one mod and block every other fracture
    // source. Plain fractured lines beside another fractured
    // source are therefore Forgemark results, red, never the
    // yellow Fracturing Orb (Leonardo).
    // Distinct modifier groups, never stat lines: one
    // fractured hybrid prints two lines under one header and
    // is still one fractured modifier.
    let mut fractured_count = usize::from(item.grants_skill_origin.is_some());
    let mut previous: Option<&Modifier> = None;
    for m in &item.modifiers {
        let fractured = m.all_origins().iter().any(|o| matches!(o,
            Origin::Fractured | Origin::Forgemark | Origin::Bloodmark
            | Origin::Breach));
        if fractured && !previous.is_some_and(|p| p.same_modifier_group(m)) {
            fractured_count += 1;
        }
        previous = Some(m);
    }
    if fractured_count > 1 {
        for m in &mut item.modifiers {
            if m.has_origin(&Origin::Fractured) {
                for o in &mut m.origins {
                    if *o == Origin::Fractured { *o = Origin::Forgemark; }
                }
                if m.origin == Origin::Fractured {
                    m.origin = Origin::Forgemark;
                }
            }
        }
    }
    // Caster catalyst quality past the cap (Essence of the
    // Breach +20 Maximum Quality, Quality (Caster Modifiers)
    // +35%): game and trade show +3 spell skills as effective
    // +4, clipboard line still reads +3(2-3). Display, search
    // min and compare all use the effective value. Guard: a
    // line already above its range top is already effective.
    if let (Some(q), Some(kind)) = (item.quality, item.quality_kind.clone()) {
        if kind.to_lowercase().contains("caster") {
            for m in &mut item.modifiers {
                if m.name.contains("to Level of all") && m.name.contains("Spell Skills") {
                    if let Some(v) = m.value {
                        let already = m.range.map(|(_, hi)| v > hi).unwrap_or(false);
                        if !already {
                            let eff = (v * (1.0 + q as f64 / 100.0)).floor();
                            if eff > v {
                                m.name = m.name.replacen(
                                    &format!("{v:.0}"), &format!("{eff:.0}"), 1);
                                m.value = Some(eff);
                                m.min = Some(eff);
                            }
                        }
                    }
                }
            }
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
    // Magic one-line header carries affixes in the name:
    // "Vicious Ultimate Mana Flask of the Brewer" is base
    // Ultimate Mana Flask (EE2 title/search), never the long
    // affixed name as exact type. Strip the known prefix and
    // suffix affix names from the advanced headers.
    if item.rarity == "Magic" && header_lines.len() == 1 {
        let mut base = item.base.clone();
        for m in &item.modifiers {
            if let Some(affix) = &m.affix {
                if let Some(rest) = base.strip_prefix(&format!("{affix} ")) {
                    base = rest.to_string();
                }
                if let Some(rest) = base.strip_suffix(&format!(" {affix}")) {
                    base = rest.to_string();
                }
            }
        }
        if !base.is_empty() && base != item.base {
            item.base = base;
            if matches!(item.item_class.as_str(), "Flasks" | "Life Flasks" | "Mana Flasks" | "Charms") {
                item.name = item.base.clone();
            }
        }
    }
    // Unidentified non-unique: the granted skill is the one
    // known stat EE2 checks (Rattling Sceptre tier 2, Level 19
    // Skeletal Warrior Minion checked, 5687 matched; ours left
    // it unchecked and exact-base tier search matched 1).
    // Identified items keep the differential unchecked rule.
    if item.unidentified && item.rarity != "Unique"
        && item.grants_skill.is_some() {
        item.grants_skill_enabled = true;
    }
    // Exchange items have no searchable modifiers: flavour
    // prose and use descriptions are never New mods
    // (Kulemak's Invitation "Something awaits you in the
    // Well." matched 0 as gear, Leonardo 2026-12-27).
    if is_exchange_item_class(&item.item_class)
        || item.is_djinn_barya() {
        item.modifiers.clear();
    }
    if item.base.is_empty() { item.base = item.item_class.clone(); }
    // Tablet uses remaining always gets its pseudo row
    // (Leonardo Voidtouched Myth 2026-12-27: the row parsed
    // and searched, but the panel hid every tablet implicit,
    // uses included, so the filter was invisible). Some copy
    // shapes print uses as a labelled property line, which
    // the generic property branch drops. Synthesize the row
    // from the raw text in that case, checked at exact min.
    // Truly absent uses invents nothing.
    if item.item_class == "Tablets" || item.base.trim().ends_with(" Tablet") {
        if let Some(m) = item.modifiers.iter_mut()
            .find(|m| is_tablet_uses_mod(m)) {
            // Normalize in place, singular included, exactly
            // one pseudo row, never a duplicate beside it.
            if let Some(v) = tablet_uses_value(&m.name).or(m.value) {
                m.value = Some(v);
                m.min = Some(v);
                m.name = tablet_uses_label(v);
            }
            m.affix = Some("Pseudo".into());
            m.enabled = true;
        } else {
            if let Some((raw, value)) = text.lines()
                .find_map(|l| tablet_uses_value(l)
                    .map(|v| (l.trim().to_string(), v))) {
                let at = item.modifiers.iter().position(|m|
                    m.has_origin(&Origin::Implicit))
                    .map(|i| i + 1).unwrap_or(0);
                item.modifiers.insert(at, Modifier {
                    raw, value: Some(value),
                    name: tablet_uses_label(value),
                    origin: Origin::Implicit,
                    origins: vec![Origin::Implicit],
                    group: 0, tier: None, enabled: true,
                    min: Some(value), max: None,
                    affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new(),
                });
            }
        }
    }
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
    if item.item_class == "Waystones" || item.waystone_tier.is_some() {
        // EE2 order and labels, official map_filters keys from
        // /api/trade2/data/filters (map_packsize, map_bonus,
        // map_iir, map_rare_monsters, map_magic_monsters).
        let rows: [(&str, &str, &str); 5] = [
            ("Monster Pack Size", "map_packsize", "Monster Pack Size"),
            ("Waystone Drop Chance", "map_bonus", "Waystone Drop Chance"),
            ("Item Rarity", "map_iir", "Item Rarity"),
            ("Monster Rarity", "map_rare_monsters", "Monster Rarity"),
            ("Monster Effectiveness", "map_magic_monsters", "Monster Effectiveness"),
        ];
        for (prop, key, label) in rows {
            if let Some(p) = item.properties.iter().find(|p| p.name == prop) {
                item.waystone_stats.push(WaystoneStat {
                    key: key.into(),
                    label: format!("{label}: {:.0}%", p.value),
                    value: p.value, enabled: true,
                    min: Some(p.value), max: None,
                });
            }
        }
        // Affix count includes no-number mods (Ignited Ground,
        // Enfeeble): Dark Route is 4 prefix + 4 suffix = 8.
        // Hybrid stat lines under one header count once.
        let mut affixes = 0usize;
        let mut previous: Option<&Modifier> = None;
        for m in &item.modifiers {
            if (m.has_origin(&Origin::Prefix) || m.has_origin(&Origin::Suffix))
                && !previous.is_some_and(|p| p.same_modifier_group(m)) {
                affixes += 1;
            }
            previous = Some(m);
        }
        if affixes > 0 {
            item.waystone_stats.push(WaystoneStat {
                key: "pseudo.pseudo_number_of_affix_mods".into(),
                label: format!("{affixes} Modifiers"),
                value: affixes as f64, enabled: true,
                min: Some(affixes as f64), max: None,
            });
        }
    }
    if item.is_gem() {
        // EE2 gem page (Lundara's Gale, Rakiata's Flow,
        // Garukhan's Resolve, Atalui's Bloodletting): exact
        // gem identity, Level filter, Price / Level / Gem
        // Sockets / Quality / Listed. Tags, effect text and
        // flavour are description, never New modifier rows
        // ANDed into the search until it matched 0.
        item.modifiers.clear();
        item.modifiers.shrink_to_fit();
        item.property_filters.clear();
        item.grants_skill = None;
        item.grants_skill_level = None;
        item.grants_skill_enabled = false;
        item.pseudo_resistance_enabled = false;
        item.pseudo_mana_enabled = false;
        item.pseudo_es_enabled = false;
        item.pseudo_life_enabled = false;
        item.pseudo_strength_enabled = false;
        item.pseudo_dexterity_enabled = false;
        item.pseudo_intelligence_enabled = false;
    } else {
        item.property_filters = build_property_filters(&item);
    }
    item
}


/// One component family of a property total: (flat value,
/// flat tier-low sum, increased value, increased tier-low
/// sum). EE2 calc-q20 recomputes the total with every
/// component at its tier low; that bound, never below 90%
/// of the Q20 value, is the default search min (Armour 516
/// min 505 from 58/35% inc at tier lows 56/33, Evasion 272
/// min 261, ES 85 min 82, Physical DPS 126 min 118).
fn component_sums(item: &Item, kind: &str) -> (f64, f64, f64, f64) {
    let (mut flat, mut flat_min, mut inc, mut inc_min) = (0.0, 0.0, 0.0, 0.0);
    for m in &item.modifiers {
        let n = m.name.as_str();
        let Some(v) = m.value else { continue };
        let lo = m.range.map(|(lo, _)| lo).unwrap_or(v);
        let is_flat = match kind {
            "armour" => n.contains("to Armour"),
            "evasion" => n.contains("to Evasion Rating"),
            "es" => n.contains("to maximum Energy Shield"),
            "ward" => n.contains("to maximum Runic Ward") || n.contains("to Ward"),
            "phys" => n.starts_with("Adds ") && n.contains("Physical Damage"),
            "ele" => n.starts_with("Adds ") && (n.contains("Fire Damage")
                || n.contains("Cold Damage") || n.contains("Lightning Damage")),
            "crit" => n.contains("to Critical Hit Chance"),
            "spirit" => n.contains("to Spirit"),
            _ => false,
        };
        let is_inc = n.contains("increased") && match kind {
            "armour" => n.contains("Armour"),
            "evasion" => n.contains("Evasion"),
            "es" => n.contains("Energy Shield")
                && !n.contains("maximum Energy Shield")
                && !n.contains("Recharge") && !n.contains("from Equipped"),
            "ward" => n.contains("Ward"),
            "block" => n.contains("Block chance"),
            "phys" => n.contains("Physical Damage"),
            "aps" => n.contains("Attack Speed"),
            "crit" => n.contains("Critical Hit Chance")
                || n.contains("Critical Strike Chance"),
            "spirit" => n.contains("Spirit"),
            _ => false,
        };
        if is_flat {
            // Adds X to Y: the component is the average hit.
            let avg = if kind == "phys" || kind == "ele" {
                let nums: Vec<f64> = n.split_whitespace()
                    .filter_map(|w| w.parse::<f64>().ok()).collect();
                if nums.len() >= 2 { (nums[0] + nums[1]) / 2.0 } else { v }
            } else { v };
            flat += avg;
            flat_min += if kind == "phys" || kind == "ele" {
                avg * 0.9
            } else { lo };
        } else if is_inc {
            inc += v;
            inc_min += lo;
        }
    }
    (flat, flat_min, inc, inc_min)
}

fn property_row(key: &str, label: String, value: f64, bound_min: f64,
                enabled: bool, decimals: bool) -> PropertyFilter {
    let floor = |x: f64| if decimals {
        // Round to cents: 227 * 1.2 is 272.39999 in binary
        // and must read 272.4, never 272.39.
        (x * 100.0).round() / 100.0
    } else { x.floor() };
    let value = floor(value);
    // Exact entry min at the Q20 value (Leonardo 2026-12-26,
    // Guia parity): ES 126 min 126, PDPS 187.2 min 187.2,
    // never a 90% band pulling a cheaper tier in. bound_min
    // is kept for the call sites' tier-low reconstruction.
    let _ = bound_min;
    let min = value;
    PropertyFilter { key: key.into(), label, value, enabled,
        min: Some(min), max: None, elemental_types: Vec::new(),
        elemental_any: false, elemental_type_only: false }
}


pub fn is_property_component(m: &Modifier, property_filters: &[PropertyFilter]) -> bool {
    if property_filters.is_empty() { return false; }
    let has = |key: &str| property_filters.iter().any(|p| p.key == key);
    let n = m.name.as_str();
    let defence = (has("ar") || has("ev") || has("es") || has("ward")
        || has("block")) && (
        n.contains("to Armour") || n.contains("to Evasion Rating")
        || n.contains("to maximum Energy Shield")
        || n.contains("to maximum Runic Ward")
        || (n.contains("increased") && (n.contains("Armour")
            || n.contains("Evasion") || n.contains("Block chance")
            || n.contains("Ward")
            || (n.contains("Energy Shield")
                && !n.contains("maximum Energy Shield")
                && !n.contains("Recharge")
                && !n.contains("from Equipped")))));
    let weapon = (has("pdps") || has("edps") || has("dps")
        || has("aps") || has("crit") || has("spirit")) && (
        (n.starts_with("Adds ") && (n.contains("Physical Damage")
            || n.contains("Fire Damage") || n.contains("Cold Damage")
            || n.contains("Lightning Damage")))
        || n.contains("increased Physical Damage")
        || n.contains("increased Attack Speed")
        || n.contains("to Critical Hit Chance")
        || n.contains("increased Critical Hit Chance")
        || n.contains("increased Critical Strike Chance")
        || n.contains("increased Spirit"));
    defence || weapon
}

fn build_property_filters(item: &Item) -> Vec<PropertyFilter> {
    // EE2 property rows are a rare/magic comparable: a unique
    // searches name + base + its variable rolls, never an
    // Armour/Evasion/DPS total row. Doryani's Prototype
    // (Leonardo 2026-12-26): EE2 checked 90% increased Armour
    // and Evasion, Life and Lightning Resistance and matched
    // 205; our checked Armour 374 / Evasion 334 total rows
    // plus pseudo rows matched 3.
    if item.rarity == "Unique" { return Vec::new(); }
    let mut out = Vec::new();
    let prop = |name: &str| item.properties.iter().find(|p| p.name == name);
    let quality = item.quality.unwrap_or(0) as f64;
    let modifiable = !item.corrupted && !item.mirrored && !item.sanctified;
    let target_q = if modifiable { quality.max(20.0) } else { quality };
    let armour_class = matches!(item.item_class.as_str(),
        "Body Armours" | "Helmets" | "Gloves" | "Boots" | "Shields"
        | "Tower Shields" | "Crest Shields" | "Targes" | "Bucklers"
        | "Foci");
    if armour_class {
        for (name, key, kind, label) in [
            ("Armour", "ar", "armour", "Armour"),
            ("Evasion Rating", "ev", "evasion", "Evasion Rating"),
            ("Energy Shield", "es", "es", "Energy Shield"),
            ("Runic Ward", "ward", "ward", "Runic Ward"),
            ("Ward", "ward", "ward", "Ward"),
        ] {
            if let Some(p) = prop(name) {
                if p.value <= 0.0 { continue; }
                let (flat, flat_min, inc, inc_min) = component_sums(item, kind);
                let base = p.value / (1.0 + quality / 100.0)
                    / (1.0 + inc / 100.0) - flat;
                let value = (base + flat) * (1.0 + inc / 100.0)
                    * (1.0 + target_q / 100.0);
                let bound = (base + flat_min) * (1.0 + inc_min / 100.0)
                    * (1.0 + target_q / 100.0);
                out.push(property_row(key,
                    format!("{label}: {:.0}", value.floor()), value, bound,
                    key != "ward", true));
            }
        }
        if let Some(p) = prop("Block") {
            if p.value > 0.0 {
                let (_, _, inc, inc_min) = component_sums(item, "block");
                let base = p.value / (1.0 + inc / 100.0);
                let bound = base * (1.0 + inc_min / 100.0);
                out.push(property_row("block",
                    format!("Block: {:.0}%", p.value), p.value, bound,
                    false, false));
            }
        }
    }
    if item.item_class == "Quivers" {
        // Guia parity (full suite 2026-12-26): a quiver defence
        // line is a checked property at the shown value, never
        // Q20 scaled (weapon quality does not raise defence).
        for (name, key, label) in [
            ("Armour", "ar", "Armour"),
            ("Evasion Rating", "ev", "Evasion Rating"),
            ("Energy Shield", "es", "Energy Shield"),
        ] {
            if let Some(p) = prop(name) {
                if p.value > 0.0 {
                    out.push(property_row(key,
                        format!("{label}: {:.0}", p.value), p.value,
                        p.value, true, true));
                }
            }
        }
    }
    let weapon_class = matches!(item.item_class.as_str(),
        "Bows" | "Claws" | "Daggers" | "Rune Daggers" | "Sceptres"
        | "Staves" | "Warstaves" | "Quarterstaves" | "Wands" | "Crossbows" | "Spears"
        | "Flails" | "Talismans" | "Traps" | "One Hand Axes"
        | "One Hand Maces" | "One Hand Swords" | "Two Hand Axes"
        | "Two Hand Maces" | "Two Hand Swords");
    if weapon_class {
        let range_avg = |p: &Property| -> f64 {
            let mut it = p.text.split('-');
            let lo: f64 = it.next().and_then(|t| t.trim().parse().ok())
                .unwrap_or(p.value);
            let hi: f64 = it.next().and_then(|t| t.trim().parse().ok())
                .unwrap_or(lo);
            (lo + hi) / 2.0
        };
        let aps = prop("Attacks per Second").map(|p| p.value).unwrap_or(0.0);
        let (_, _, aps_inc, aps_inc_min) = component_sums(item, "aps");
        let aps_base = if aps > 0.0 { aps / (1.0 + aps_inc / 100.0) } else { 0.0 };
        let aps_bound = aps_base * (1.0 + aps_inc_min / 100.0);
        let phys_avg = prop("Physical Damage").map(range_avg).unwrap_or(0.0);
        let (phys_flat, phys_flat_min, phys_inc, phys_inc_min) =
            component_sums(item, "phys");
        let phys_base = if phys_avg > 0.0 {
            phys_avg / (1.0 + quality / 100.0) / (1.0 + phys_inc / 100.0)
                - phys_flat
        } else { 0.0 };
        let phys_q20 = (phys_base + phys_flat) * (1.0 + phys_inc / 100.0)
            * (1.0 + target_q / 100.0);
        let phys_bound = (phys_base + phys_flat_min)
            * (1.0 + phys_inc_min / 100.0) * (1.0 + target_q / 100.0);
        let pdps = phys_q20 * aps;
        let pdps_bound = phys_bound * aps_bound;
        // Elemental Damage property aggregates every type:
        // "32-51 (fire), 1-70 (lightning)" on Miracle Fang.
        // Reading only the first range priced Elemental DPS
        // from the fire roll alone; EE2 shows 134 from both.
        let ranges_avg_sum = |text: &str| -> f64 {
            let nums: Vec<f64> = text.split(|c: char|
                !(c.is_ascii_digit() || c == '.'))
                .filter_map(|t| t.parse::<f64>().ok()).collect();
            nums.chunks(2).filter(|p| p.len() == 2)
                .map(|p| (p[0] + p[1]) / 2.0).sum()
        };
        let ele_prop_avg = prop("Elemental Damage")
            .map(|p| ranges_avg_sum(&p.text)).unwrap_or(0.0);
        let ele_split_avg: f64 = ["Fire Damage", "Cold Damage",
            "Lightning Damage"].iter().filter_map(|n| prop(n))
            .map(range_avg).sum();
        let (ele_flat, ele_flat_min, _, _) = component_sums(item, "ele");
        let ele_avg = ele_prop_avg.max(ele_split_avg).max(ele_flat);
        // Types actually on the weapon start selected in the
        // Any/Fire/Cold/Lightning chips, like EE2: Miracle
        // Fang enters Fire + Lightning, so Cold comparables
        // are excluded until the user picks Any.
        let ele_text = prop("Elemental Damage")
            .map(|p| p.text.to_lowercase()).unwrap_or_default();
        let elemental_types: Vec<String> = ["Fire", "Cold", "Lightning"]
            .iter().filter(|element| {
                ele_text.contains(&format!("({})", element.to_lowercase()))
                    || prop(&format!("{element} Damage")).is_some()
                    || item.modifiers.iter().any(|m|
                        m.name.starts_with("Adds ")
                        && m.name.contains(&format!("{element} Damage"))
                        && !m.name.contains("to Attacks")
                        && !m.name.contains("to Spells"))
            }).map(|element| element.to_string()).collect();
        let ele_base = (ele_avg - ele_flat).max(0.0);
        let edps = ele_avg * aps;
        let edps_bound = (ele_base + ele_flat_min) * aps_bound;
        let total_dps = pdps + edps;
        if ele_avg > 0.0 && aps > 0.0 {
            // EE2 Total DPS min is plain 90% (197 -> 177 on
            // Miracle Fang): the tier-low bound of the parts
            // would pin it at 184 and starve other bases.
            out.push(property_row("dps",
                format!("Total DPS: {:.0}", total_dps.floor()),
                total_dps, total_dps * 0.9, true, true));
            let mut edps_row = property_row("edps",
                format!("Elemental DPS: {:.0}", edps.floor()),
                edps, edps_bound,
                total_dps > 0.0 && edps / total_dps >= 0.15, true);
            edps_row.elemental_any = true;
            edps_row.elemental_types = elemental_types;
            out.push(edps_row);
        }
        if phys_avg > 0.0 && aps > 0.0 {
            let important = matches!(item.item_class.as_str(),
                "Bows" | "Crossbows" | "Spears" | "Flails" | "Traps"
                | "Warstaves" | "Quarterstaves" | "One Hand Axes" | "One Hand Maces"
                | "One Hand Swords" | "Two Hand Axes" | "Two Hand Maces"
                | "Two Hand Swords");
            out.push(property_row("pdps",
                format!("Physical DPS: {:.0}", pdps.floor()),
                pdps, pdps_bound,
                important && (total_dps <= 0.0
                    || pdps / total_dps >= 0.67), true));
        }
        if aps > 0.0 {
            out.push(property_row("aps",
                format!("Attacks per Second: {aps:.2}"),
                aps, aps_bound, false, true));
        }
        if let Some(p) = prop("Critical Hit Chance") {
            if p.value > 0.0 {
                let (flat, flat_min, inc, inc_min) = component_sums(item, "crit");
                let base = (p.value - flat) / (1.0 + inc / 100.0);
                let bound = (base + flat_min) * (1.0 + inc_min / 100.0);
                out.push(property_row("crit",
                    format!("Critical Hit Chance: {:.0}%", p.value),
                    p.value, bound, false, true));
            }
        }
        if let Some(p) = prop("Spirit") {
            if p.value > 0.0 {
                let (flat, flat_min, inc, inc_min) =
                    component_sums(item, "spirit");
                let base = p.value / (1.0 + inc / 100.0) - flat;
                let bound = (base + flat_min) * (1.0 + inc_min / 100.0);
                out.push(property_row("spirit",
                    format!("Spirit: {:.0}", p.value),
                    p.value, bound, true, false));
            }
        }
    }
    out
}

/// Overlay entry state (Leonardo 2026-12-25, property rows
/// and mod value score 2026-12-26): pseudo total Elemental
/// Resistance, pseudo total maximum Life and the EE2
/// property rows (defence totals, Block, Physical/Total
/// DPS, Spirit) start checked, and the value core of the
/// item starts checked beside them: the mods a buyer
/// actually pays for, scored by class, family, tier and
/// roll in value.rs, at most four additions inside one
/// shared filter budget. Noise rolls (essence/crafted,
/// gain on kill, light radius, conditional mods) start
/// unchecked; the user marks the rest, then hovers Search.
/// Parser defaults stay as the EE2 recommended set for
/// query building/tests; the app applies this on Ctrl+D
/// entry. The pseudo flags are harmless when the item has
/// no such row: no row renders and no pseudo filter is
/// built.
/// Tablet entry selection, Guia behaviour (full suite
/// 2026-12-26): every tablet mod is tier 1, so the checked
/// set is a per-base strong list, at most three, weak list
/// only when no strong mod is present, all mods when
/// neither list matches. Uses remaining always checks.
fn tablet_mod_key(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    let has = |s: &str| n.contains(s);
    Some(if has("chance to be omens") { "omens" }
    else if has("allow rerolling favours an additional") { "rerolls" }
    else if has("additional random modifier") { "random" }
    else if has("grant") && has("increased tribute") { "tribute_gain" }
    else if has("deferring favours") { "defer" }
    else if has("quantity of hiveblood") { "hiveblood" }
    else if has("quantity of wombgifts") { "wombgifts" }
    else if has("when stabilised") { "stabilised" }
    else if has("unique bosses") { "unique_bosses" }
    else if has("simulacrum splinters") { "splinters" }
    else if has("fracturing mirrors") { "fracturing_mirrors" }
    else if has("mirror shards") { "mirror_shards" }
    else if has("deliriousness") { "deliriousness" }
    else if has("four additional abysses") { "four_abysses" }
    else if has("abyssal depths") { "abyssal_depths" }
    else if has("rare monsters are spawned from abysses") { "abyss_rare_spawn" }
    else if has("additional verisium remnant") { "verisium_remnant" }
    else if has("additional runic modifier") { "runic_modifier" }
    else if has("expedition monster rarity") { "expedition_monster_rarity" }
    else if has("quantity of items dropped by map bosses") { "boss_quantity" }
    else if has("additional rare chest") { "rare_chests" }
    else if has("delirium encounters") { "delirium_encounters" }
    else if has("additional strongbox") { "strongbox" }
    else if has("additional azmeri spirit") { "azmeri" }
    else if has("additional crystal") { "crystal" }
    else if has("unique monsters have") && has("rare modifier") { "unique_rare" }
    else if has("increased number of rare monsters") { "rare_monsters" }
    else if has("increased monster rarity") { "monster_rarity" }
    else if has("increased pack size") { "pack" }
    else if has("increased rarity of items found in map") { "item_rarity" }
    else if has("increased experience gain") { "experience" }
    else if has("quantity of waystones found") { "waystones_qty" }
    else if has("inhabited by") && has("rogue exile") { "rogue_exile" }
    else if has("chance to contain rogue exiles") { "rogue_chance" }
    else if has("effectiveness of rare breach monsters") { "breach_effectiveness" }
    else if has("abyssal modifiers") { "abyssal_modifiers" }
    else if has("desecrated currency from abysses") { "desecrated_currency" }
    else if has("additional abyss") { "additional_abyss" }
    else if has("effectiveness for each closed pit") { "pit_effectiveness" }
    else if has("duplicate runic monsters") { "duplicate_runic" }
    else if has("vaal relic") { "vaal_relics" }
    else if has("buried strongbox") { "buried_strongboxes" }
    else if has("boss encased in ice") { "ice_boss" }
    else if has("rarity of items dropped by map bosses") { "boss_rarity" }
    else if has("quantity of waystones dropped by map bosses") { "boss_waystones" }
    else if has("additional summoning circle") { "summoning_circle" }
    else if has("monsters have") && has("increased effectiveness") { "effectiveness" }
    else { return None })
}

fn apply_tablet_entry_defaults(item: &mut Item) {
    let (strong, weak): (&[&str], &[&str]) = match item.base.as_str() {
        "Ritual Tablet" => (
            &["omens", "rerolls", "random", "tribute_gain",
              "defer", "monster_rarity", "pack"],
            &["effectiveness", "experience", "item_rarity"]),
        "Breach Tablet" => (
            &["hiveblood", "wombgifts", "stabilised",
              "effectiveness", "random", "unique_rare",
              "experience", "rare_monsters", "monster_rarity"],
            &["breach_effectiveness", "item_rarity"]),
        "Delirium Tablet" => (
            &["effectiveness", "delirium_encounters", "rare_chests",
              "unique_bosses", "splinters", "strongbox",
              "fracturing_mirrors", "mirror_shards", "random",
              "rare_monsters", "deliriousness", "unique_rare"],
            &["monster_rarity", "item_rarity", "experience"]),
        "Abyss Tablet" => (
            &["effectiveness", "four_abysses", "rare_monsters",
              "abyssal_depths", "random", "abyss_rare_spawn",
              "rogue_exile", "pit_effectiveness",
              "monster_rarity", "unique_rare"],
            &["item_rarity", "abyssal_modifiers",
              "desecrated_currency", "additional_abyss"]),
        "Expedition Tablet" => (
            &["verisium_remnant", "effectiveness", "random",
              "rare_monsters", "runic_modifier", "experience",
              "expedition_monster_rarity", "unique_rare"],
            &["monster_rarity", "duplicate_runic", "item_rarity",
              "vaal_relics", "buried_strongboxes", "ice_boss"]),
        "Irradiated Tablet" => (
            &["random", "effectiveness", "experience",
              "item_rarity", "waystones_qty", "unique_rare",
              "rogue_exile", "rogue_chance"],
            &["monster_rarity", "rare_monsters", "pack"]),
        "Overseer Tablet" => (
            &["effectiveness", "boss_quantity", "strongbox",
              "azmeri", "waystones_qty", "rogue_exile", "random",
              "item_rarity", "rare_monsters", "unique_rare"],
            &["boss_rarity", "boss_waystones", "monster_rarity",
              "summoning_circle"]),
        "Temple Tablet" => (
            &["crystal", "effectiveness", "unique_rare", "random"],
            &["experience", "item_rarity", "monster_rarity"]),
        _ => (&[], &[]),
    };
    let pick = |keys: &[&str], item: &Item| -> Vec<usize> {
        let mut out = Vec::new();
        for key in keys {
            for (i, m) in item.modifiers.iter().enumerate() {
                if m.all_origins().iter().any(|o| matches!(o,
                    Origin::Prefix | Origin::Suffix
                    | Origin::Desecrated | Origin::Fractured
                    | Origin::Crafted))
                    && tablet_mod_key(&m.name) == Some(key)
                    && !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        out.truncate(3);
        out
    };
    let strong_pick = pick(strong, item);
    let weak_pick = pick(weak, item);
    let chosen = if !strong_pick.is_empty() { strong_pick }
        else if !weak_pick.is_empty() { weak_pick }
        else {
            // No list key matched (new base or new mod texts):
            // cap at three by tier then roll, never every mod.
            // Checking all exact T1 mins ANDed Voidtouched
            // Myth to 0 matched (Leonardo 2026-12-27).
            let mut cand: Vec<usize> = item.modifiers.iter()
                .enumerate()
                .filter(|(_, m)| m.value.is_some()
                    && !is_tablet_uses_mod(m)
                    && m.all_origins().iter().any(|o| matches!(o,
                        Origin::Prefix | Origin::Suffix
                        | Origin::Desecrated | Origin::Fractured
                        | Origin::Crafted)))
                .map(|(i, _)| i).collect();
            cand.sort_by(|&a, &b| {
                let (ma, mb) = (&item.modifiers[a], &item.modifiers[b]);
                ma.tier.unwrap_or(9).cmp(&mb.tier.unwrap_or(9))
                    .then_with(|| mb.value.unwrap_or(0.0).abs()
                        .partial_cmp(&ma.value.unwrap_or(0.0).abs())
                        .unwrap_or(std::cmp::Ordering::Equal))
            });
            cand.truncate(3);
            cand
        };
    for (i, m) in item.modifiers.iter_mut().enumerate() {
        m.enabled = is_tablet_uses_mod(m) || chosen.contains(&i);
    }
}

/// Charm magic entry set (Leonardo 2026-12-27): the mod is
/// where charm price lives, base alone prices the floor in
/// EE2, Guia and our old default alike. Explicit tier 1/2
/// start checked at exact min, implicit never (exact base
/// already carries it). One strong plus one weak checks
/// only the strong; both weak checks only the best one,
/// so a weak pair never zeroes the search.
fn apply_charm_entry_defaults(item: &mut Item) {
    let explicit: Vec<usize> = item.modifiers.iter().enumerate()
        .filter(|(_, m)| m.value.is_some()
            && m.all_origins().iter().any(|o| matches!(o,
                Origin::Prefix | Origin::Suffix)))
        .map(|(i, _)| i).collect();
    let strong: Vec<usize> = explicit.iter().copied()
        .filter(|&i| item.modifiers[i].tier.map(|t| t <= 2)
            .unwrap_or(false)).collect();
    let chosen: Vec<usize> = if !strong.is_empty() { strong }
        else if let Some(&best) = explicit.iter().min_by(|&&a, &&b| {
            let ta = item.modifiers[a].tier.unwrap_or(9);
            let tb = item.modifiers[b].tier.unwrap_or(9);
            ta.cmp(&tb).then_with(|| {
                let va = item.modifiers[a].value.unwrap_or(0.0).abs();
                let vb = item.modifiers[b].value.unwrap_or(0.0).abs();
                vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal)
            })
        }) { vec![best] } else { Vec::new() };
    for (i, m) in item.modifiers.iter_mut().enumerate() {
        m.enabled = chosen.contains(&i);
    }
}

/// Physical socket count carried by a Has N Sockets line.
/// Trade listings render the roll range inline, Has 3(3-3)
/// Sockets, while clipboard text reads Has 3 Sockets. Both
/// are the same identity and both must count, otherwise a
/// listing property or sockets array that also carries the
/// granted skill undercounts the hammer at 2 (Leonardo
/// quick view photo 2026-12-28).
pub fn socket_count_mod_value(name: &str) -> Option<u32> {
    let clean = name.trim().trim_end_matches(" (implicit)");
    let rest = clean.strip_prefix("Has ")?;
    if !(clean.ends_with(" Socket") || clean.ends_with(" Sockets")) {
        return None;
    }
    let token = rest.split_whitespace().next()?;
    let digits: String = token.chars()
        .take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok().filter(|n| *n > 0)
}

pub fn is_socket_count_mod(name: &str) -> bool {
    socket_count_mod_value(name).is_some()
}

/// Hybrid group entry invariant: if selection chose any
/// searchable member, every searchable member of that
/// advanced-description group is enabled. Allocates, rune,
/// socketable and grants never ride along. Property total
/// components stay represented by their total row.
pub fn sync_hybrid_group_defaults(item: &mut Item) {
    let property_filters = item.property_filters.clone();
    let mut groups: Vec<u32> = Vec::new();
    for m in &item.modifiers {
        if m.group != 0 && m.enabled && !groups.contains(&m.group) {
            groups.push(m.group);
        }
    }
    for m in &mut item.modifiers {
        if groups.contains(&m.group)
            && m.socketable.is_none()
            && !m.all_origins().contains(&Origin::Rune)
            && !m.all_origins().contains(&Origin::Implicit)
            && !m.name.starts_with("Allocates ")
            && !m.name.starts_with("Grants ")
            && !m.name.contains("Maximum Quality")
            && !is_property_component(m, &property_filters) {
            m.enabled = true;
            if m.min.is_none() { m.min = m.value; }
        }
    }
}

pub fn apply_entry_filter_defaults(item: &mut Item) {
    // Unidentified gear can carry socket identity only as
    // the Has N Sockets implicit, with no Sockets line for
    // the parser to count. Derive the physical count here
    // so query, header chip and the circles inside the art
    // all agree on 3 for Serle's Grit.
    if let Some(n) = item.modifiers.iter()
        .filter(|m| is_socket_count_mod(&m.name))
        .filter_map(|m| socket_count_mod_value(&m.name))
        .max() {
        item.sockets = item.sockets.max(n);
    }
    if item.is_gem() {
        // Four-engine protection: level counts from 19 up
        // (3 on Empower, Enlighten, Enhance), quality from
        // 16 up, gem sockets from 3 up except special
        // supports. Below the thresholds the gem is floor
        // priced and filters stay Any. Lineage level 1 and
        // ordinary support level 1 stay Any by the same rule.
        let special = matches!(item.name.trim(),
            "Empower" | "Enlighten" | "Enhance");
        let level_floor = if special { 3 } else { 19 };
        item.gem_level_filter = item.gem_level
            .filter(|l| *l >= level_floor);
        item.gem_quality_filter = item.quality
            .filter(|q| *q >= 16);
        item.gem_sockets_filter = if !special && item.sockets >= 3 {
            Some(item.sockets)
        } else { None };
        return;
    }
    for w in &mut item.waystone_stats { w.enabled = false; }
    item.grants_skill_enabled = false;
    if item.rarity == "Unique" && item.unidentified {
        // EE2 unidentified unique: known implicits and the
        // granted skill level are the differential. Has N
        // Sockets is socket identity, handled by the socket
        // filter, never a New stat row (Serle's Grit photo
        // 2026-12-28). Guia drops every stat here, which
        // mixes granted skill levels.
        item.pseudo_resistance_enabled = false;
        item.pseudo_mana_enabled = false;
        item.pseudo_es_enabled = false;
        item.pseudo_life_enabled = false;
        item.pseudo_chaos_enabled = false;
        item.pseudo_movement_enabled = false;
        item.pseudo_strength_enabled = false;
        item.pseudo_dexterity_enabled = false;
        item.pseudo_intelligence_enabled = false;
        item.grants_skill_enabled = item.grants_skill.is_some();
        for m in &mut item.modifiers {
            m.enabled = m.all_origins().contains(&Origin::Implicit)
                && !is_socket_count_mod(&m.name);
        }
        return;
    }
    if item.rarity == "Unique" && !item.unidentified {
        // Unique preset enters with its variable rolls checked
        // and no pseudo rows at all (Doryani's Prototype:
        // explicit Life and Lightning Resistance, never pseudo
        // total Life or a -33% total Elemental Resistance row
        // at min 0 excluding the item itself). Parser defaults
        // already carry that set.
        item.pseudo_resistance_enabled = false;
        item.pseudo_mana_enabled = false;
        item.pseudo_es_enabled = false;
        item.pseudo_life_enabled = false;
        item.pseudo_chaos_enabled = false;
        item.pseudo_movement_enabled = false;
        item.pseudo_strength_enabled = false;
        item.pseudo_dexterity_enabled = false;
        item.pseudo_intelligence_enabled = false;
        if item.item_class == "Tablets" {
            for m in &mut item.modifiers {
                if is_tablet_uses_mod(m) { m.enabled = true; }
            }
        }
        sync_hybrid_group_defaults(item);
        return;
    }
    // Guia do Exilado entry mechanism (Leonardo 2026-12-26,
    // same items in both apps): every stat starts unchecked
    // at its exact roll, the four total pseudos (elemental
    // resistance, chaos resistance, life, movement speed)
    // start checked, pseudo mana / increased ES / attributes
    // never start checked, then the mod score in value.rs
    // keeps at most four of {pseudos + explicit mods} with
    // score at least 3. Property rows (defence totals, DPS,
    // Spirit) stay checked outside that cap, at exact Q20
    // mins. Magic searches its exact base with every
    // explicit mod checked and no pseudo; flask keeps
    // tier 1/2 explicit + implicit, charm checks tier 1/2
    // explicit only (best one when both are weak).
    for m in &mut item.modifiers {
        m.enabled = false;
        if m.value.is_some()
            && !m.name.to_lowercase().contains("reduced tribute")
            && !m.name.to_lowercase()
                .contains("reduced attribute requirements") {
            m.min = if m.name.starts_with("Adds ") {
                let nums: Vec<f64> = m.name.split_whitespace()
                    .filter_map(|w| w.parse::<f64>().ok()).collect();
                if nums.len() >= 2 { Some((nums[0] + nums[1]) / 2.0) }
                else { m.value }
            } else { m.value };
        }
    }
    item.pseudo_mana_enabled = false;
    item.pseudo_es_enabled = false;
    item.pseudo_strength_enabled = false;
    item.pseudo_dexterity_enabled = false;
    item.pseudo_intelligence_enabled = false;
    if item.rarity == "Magic" && !item.unidentified {
        item.pseudo_resistance_enabled = false;
        item.pseudo_life_enabled = false;
        item.pseudo_chaos_enabled = false;
        item.pseudo_movement_enabled = false;
        if item.item_class == "Tablets" {
            // Magic tablet follows tablet selection, uses
            // always checked, never the generic magic set
            // that left uses unchecked.
            apply_tablet_entry_defaults(item);
            sync_hybrid_group_defaults(item);
            return;
        }
        for m in &mut item.modifiers {
            // Magic charm checks its tier 1/2 explicit set
            // below; magic flask keeps tier 1/2 + implicit.
            m.enabled = if item.item_class == "Charms" { false }
            else if matches!(item.item_class.as_str(),
                "Flasks" | "Life Flasks" | "Mana Flasks") {
                m.all_origins().contains(&Origin::Implicit)
                    || (m.value.is_some()
                        && m.tier.map(|t| t <= 2).unwrap_or(false)
                        && m.all_origins().iter().any(|o| matches!(o,
                            Origin::Prefix | Origin::Suffix)))
            } else {
                m.value.is_some() && m.all_origins().iter().any(|o|
                    matches!(o, Origin::Prefix | Origin::Suffix
                        | Origin::Desecrated | Origin::Fractured
                        | Origin::Crafted | Origin::Essence | Origin::Breach
                        | Origin::Forgemark | Origin::Bloodmark))
            };
        }
        if item.item_class == "Charms" {
            apply_charm_entry_defaults(item);
        }
        sync_hybrid_group_defaults(item);
        crate::anointment::apply_anointment_defaults(item, None);
        return;
    }
    if matches!(item.item_class.as_str(), "Flasks" | "Life Flasks" | "Mana Flasks" | "Charms") {
        item.pseudo_resistance_enabled = false;
        item.pseudo_life_enabled = false;
        item.pseudo_chaos_enabled = false;
        item.pseudo_movement_enabled = false;
        for m in &mut item.modifiers {
            m.enabled = item.item_class != "Charms"
                && (m.all_origins().contains(&Origin::Implicit)
                    || (m.value.is_some()
                        && m.tier.map(|t| t <= 2).unwrap_or(false)
                        && m.all_origins().iter().any(|o| matches!(o,
                            Origin::Prefix | Origin::Suffix))));
        }
        if item.item_class == "Charms" && item.rarity != "Unique" {
            apply_charm_entry_defaults(item);
        }
        sync_hybrid_group_defaults(item);
        return;
    }
    if matches!(item.item_class.as_str(), "Relics" | "Tablets" | "Coins" | "Coin") {
        item.pseudo_resistance_enabled = false;
        item.pseudo_life_enabled = false;
        item.pseudo_chaos_enabled = false;
        item.pseudo_movement_enabled = false;
        if item.item_class == "Tablets" {
            apply_tablet_entry_defaults(item);
        } else {
            // Every mod counts on relics and coins.
            for m in &mut item.modifiers {
                m.enabled = m.value.is_some();
            }
        }
        sync_hybrid_group_defaults(item);
        return;
    }
    item.pseudo_resistance_enabled = true;
    item.pseudo_life_enabled = true;
    item.pseudo_chaos_enabled = true;
    item.pseudo_movement_enabled = true;
    crate::value::apply_value_core_defaults(item);
    sync_hybrid_group_defaults(item);
    // Anointment outside the value cap: expensive liquid
    // recipe, pair identity or unmodifiable marks Allocates.
    crate::anointment::apply_anointment_defaults(item, None);
}

/// True when the overlay shows filter checkboxes for this item,
/// so entry waits for the user to mark and hover Search.
/// Currency and other checkbox-less items search at once.
pub fn has_filter_checkboxes(item: &Item) -> bool {
    !item.is_gem() && (!item.modifiers.is_empty() || !item.waystone_stats.is_empty()
        || !item.property_filters.is_empty()
        || item.grants_skill.is_some())
}

/// Leonardo 2026-12-31 entry rule: every item searches on
/// Ctrl+D except Waystones and Tablets, which keep their
/// current manual marking and wait for Search hover. The
/// base and tier fallbacks cover clipboard variants whose
/// Item Class line is singular or abbreviated.
pub fn manual_entry_item(item: &Item) -> bool {
    let class = item.item_class.trim();
    let base = item.base.trim();
    matches!(class, "Waystones" | "Waystone")
        || class.contains("Tablet")
        || item.waystone_tier.is_some()
        || base == "Waystone"
        || base == "Tablet"
        || base.ends_with(" Tablet")
        || item.raw_text.contains("Item Class: Waystones")
        || item.raw_text.contains("Item Class: Tablets")
}

pub fn auto_search_on_entry(item: &Item) -> bool {
    !manual_entry_item(item)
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

/// Why a Ctrl+D copy failed, approved mockup 2026-12-30.
/// Each cause gets its own overlay status and action, never
/// one generic message for mouse, chat, focus and clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFailure { NoFresh, ChatText, PoeFocus, ClipboardBusy }
impl CopyFailure {
    pub fn label(self) -> &'static str {
        match self {
            Self::NoFresh => "no_fresh",
            Self::ChatText => "chat_text",
            Self::PoeFocus => "poe_focus",
            Self::ClipboardBusy => "clipboard_busy",
        }
    }
    pub fn status(self) -> &'static str {
        match self {
            Self::NoFresh => "No fresh item copy. The game did not copy a new item, your mouse may have left the item or linked tooltip. Hover the item again and press Ctrl+D.",
            Self::ChatText => "Copy reached chat or text. Clipboard changed, but the copied text was not a PoE item. Close chat input, hover the link, then Ctrl+D.",
            Self::PoeFocus => "PoE2 did not regain focus. The copy was not sent because the game was not confirmed in foreground. Click PoE2 once, hover the item, then Ctrl+D.",
            Self::ClipboardBusy => "Clipboard is busy. Windows did not accept the freshness marker, so old item text was not trusted. Press Ctrl+D again. Details were written to the log.",
        }
    }
}

/// One copy attempt observation. Sequence is the Windows
/// clipboard sequence after our sentinel write: unchanged
/// means the game copied nothing new, changed with non item
/// text means chat or another text field took the Ctrl+C,
/// changed with valid item text different from the sentinel
/// is the only fresh proof. Old item text never prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyObservation { Fresh, NoFresh, ChatText }
pub fn copy_observation(sentinel: &str, text: Option<&str>,
                        seq_before: u32, seq_after: u32) -> CopyObservation {
    match text {
        Some(t) if t != sentinel && is_poe_item_text(t) => CopyObservation::Fresh,
        Some(t) if seq_after != seq_before && t != sentinel => CopyObservation::ChatText,
        _ => CopyObservation::NoFresh,
    }
}
pub fn clipboard_content_kind(sentinel: &str, text: Option<&str>) -> &'static str {
    match text {
        None => "unreadable",
        Some(t) if t == sentinel => "sentinel",
        Some(t) if is_poe_item_text(t) => "item",
        Some(_) => "text",
    }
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
    #[test] fn breach_caster_quality_spell_skills_effective_four() {
        // Woe Beads (Leonardo): +3 spell skills, +20 Maximum
        // Quality essence, Quality (Caster Modifiers) +35%.
        // Game/trade show effective +4; overlay/search/compare
        // must too, never +3.
        let t = "Item Class: Amulets\nRarity: Rare\nWoe Beads\nGold Amulet\n--------\nQuality (Caster Modifiers): +35%\nItem Level: 80\n--------\n{ Fractured Crafted Prefix Modifier }\n+20(20-20)% to Maximum Quality\n{ Suffix Modifier \"of the Sorcerer\" (Tier: 1) }\n+3(2-3) to Level of all Spell Skills";
        let it = parse_item(t);
        let m = it.modifiers.iter().find(|m| m.name.contains("Spell Skills")).unwrap();
        assert_eq!(m.name, "+4 to Level of all Spell Skills");
        assert_eq!(m.value, Some(4.0));
        assert_eq!(m.min, Some(4.0));
        // Already-effective line never scales twice.
        let t2 = t.replace("+3(2-3)", "+4(2-3)");
        let it2 = parse_item(&t2);
        let m2 = it2.modifiers.iter().find(|m| m.name.contains("Spell Skills")).unwrap();
        assert_eq!(m2.value, Some(4.0));
    }
    #[test] fn fate_nail_ring_has_no_quality() {
        // Leonardo v0.1.23: Fate Nail has no caster quality
        // applied, yet quality showed. No Quality line in the
        // text means no quality, and a bare generic Quality line
        // on a ring is not catalyst quality without its type.
        let t = "Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n10(8-12)% increased Cast Speed\n{ Prefix Modifier \"Chaotic\" (Tier: 1) }\n36(33-40)% increased Chaos Damage (desecrated)\n{ Suffix Modifier \"of the Skilled\" (Tier: 1) }\n20(17-20)% increased Cast Speed\n{ Suffix Modifier \"of the Ice\" (Tier: 2) }\n+24(21-25)% to Cold Resistance\n{ Suffix Modifier \"of the Storm\" (Tier: 2) }\n+34(31-35)% to Lightning Resistance";
        let it = parse_item(t);
        assert_eq!(it.quality, None);
        assert_eq!(it.quality_kind, None);
        let generic = t.replace("Item Level: 82", "Quality: +20%\n--------\nItem Level: 82");
        let it = parse_item(&generic);
        assert_eq!(it.quality, None, "generic quality on ring must not show");
        let typed = t.replace("Item Level: 82",
            "Quality (Caster Modifiers): +20% (augmented)\n--------\nItem Level: 82");
        let it = parse_item(&typed);
        assert_eq!(it.quality, Some(20));
        assert_eq!(it.quality_kind.as_deref(), Some("Caster Modifiers"));
    }
    #[test] fn essence_mod_carries_respective_essence() {
        let t = "Item Class: Bows\nRarity: Rare\nX\nGemini Bow\n--------\nItem Level: 82\n--------\n{ Prefix Modifier \"Essence\" }\nGain 18(15-20)% of Damage as Extra Fire Damage (essence)";
        let it = parse_item(t);
        assert_eq!(it.modifiers[0].origin, Origin::Essence);
        assert_eq!(it.modifiers[0].essence.as_deref(), Some("Essence of Flames"));
    }
    #[test] fn sigil_of_power_is_skill_not_rune_socket() {
        let t = "Item Class: Staves\nRarity: Rare\nGrim Branch\nChiming Staff\n--------\nSockets: S S\n--------\nItem Level: 79\n--------\nGrants Skill: Level 18 Sigil of Power\n--------\nSigil of Power\n+40% to Fire Resistance";
        let it = parse_item(t);
        assert_eq!(it.grants_skill.as_deref(), Some("Sigil of Power"));
        assert_eq!(it.sockets, 2);
        assert!(!it.modifiers.iter().any(|m| m.socketable.as_deref() == Some("Sigil of Power")));
        assert!(!it.modifiers.iter().any(|m| m.name == "Sigil of Power"));
    }
    #[test] fn grants_unscalable_and_reforging_origins() {
        let t = "Item Class: Belts\nRarity: Rare\nVictory Tether\nInvoking Belt\n--------\nGrants Skill: Level 12 Purity of Ice \u{2014} Unscalable Value\n--------\nItem Level: 81\n--------\n{ Forgemark Prefix Modifier (Tier: 2) }\n+272(268-311) to Armour\n{ Bloodmark Suffix Modifier (Tier: 1) }\n+40(36-40)% to Fire Resistance";
        let it = parse_item(t);
        assert_eq!(it.grants_skill.as_deref(), Some("Purity of Ice"));
        assert_eq!(it.grants_skill_level, Some(12));
        assert!(it.modifiers[0].has_origin(&Origin::Forgemark));
        assert!(it.modifiers[1].has_origin(&Origin::Bloodmark));
        assert!(!it.modifiers[0].enabled && !it.modifiers[1].enabled);
    }
    #[test] fn forgemark_fractured_red_and_allocates_off() {
        let t = "Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 80\n--------\n{ Forgemark Suffix Modifier (Tier: 4) }\nGain 38(29-40) Life per enemy killed (fractured)\n{ Enhancement }\nAllocates Conservative Casting";
        let it = parse_item(t);
        assert_eq!(it.modifiers[0].origin, Origin::Forgemark);
        assert!(!it.modifiers[0].has_origin(&Origin::Fractured));
        assert!(!it.modifiers[1].enabled);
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
        assert_eq!(it.modifiers[1].origin, Origin::Breach);
    }


    #[test] fn woe_beads_essence_fractured_and_desecrated_fractured() {
        let t = "Item Class: Amulets\nRarity: Rare\nWoe Beads\nGold Amulet\n--------\nItem Level: 82\n--------\n{ Fractured Crafted Prefix Modifier }\n+20% to Maximum Quality\n{ Desecrated Fractured Suffix Modifier (Tier: 1) }\n+40(36-40)% to Fire Resistance";
        let it = parse_item(t);
        assert_eq!(it.modifiers[0].all_origins(), vec![Origin::Breach, Origin::Prefix]);
        assert_eq!(it.modifiers[0].essence.as_deref(), Some("Essence of the Breach"));
        // Two fractured sources only come from one reforge batch.
        assert_eq!(it.modifiers[1].all_origins(), vec![Origin::Desecrated, Origin::Forgemark, Origin::Suffix]);
    }
    #[test] fn fractured_source_orb_breach_forgemark_bloodmark() {
        // Leonardo: identify whether fractured came from
        // Fracturing Orb, Breach, Forgemark or Bloodmark, with
        // Forgemark/Bloodmark red.
        let orb = parse_item("Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 80\n--------\n{ Fractured Suffix Modifier \"of Vanquishing\" (Tier: 4) }\nGain 38(29-40) Life per enemy killed\n--------\nFractured Item");
        assert_eq!(orb.fractured_source_labels(), vec!["Fractured"], "single plain fractured has no source proof in clipboard");
        assert_eq!(crate::design::origin_color("Fracturing Orb"), (0xf2, 0xc9, 0x4c));
        let marks = parse_item("Item Class: Staves\nRarity: Rare\nX\nVoltaic Staff\n--------\nItem Level: 80\n--------\nForgemark (fractured)\nBloodmarked by Komaki (fractured)\n--------\nFractured Item");
        assert_eq!(marks.modifiers[0].origin, Origin::Forgemark);
        assert_eq!(marks.modifiers[1].origin, Origin::Bloodmark);
        assert_eq!(crate::design::origin_color("Forgemark"), (0xff, 0x6b, 0x6b));
        assert_eq!(crate::design::origin_color("Bloodmark"), (0xff, 0x6b, 0x6b));
        let blood = parse_item("Item Class: Staves\nRarity: Rare\nX\nVoltaic Staff\n--------\nItem Level: 80\n--------\n{ Fractured Suffix Modifier \"of Blood\" }\nPhysical Spell Hits inflict Bleeding\n--------\nFractured Item");
        assert_eq!(blood.modifiers[0].origin, Origin::Bloodmark);
        let multi = parse_item("Item Class: Rings\nRarity: Rare\nX\nTopaz Ring\n--------\nItem Level: 80\n--------\n{ Fractured Suffix Modifier (Tier: 4) }\n13(13-14)% increased Cast Speed\n{ Fractured Suffix Modifier (Tier: 2) }\n+40(36-40)% to Fire Resistance\n--------\nFractured Item");
        assert!(multi.modifiers.iter().all(|m| m.origin == Origin::Forgemark));
        assert_eq!(multi.fractured_source_labels(), vec!["Forgemark"]);
        // Victory Tether shape from Leonardo PC log: two plain
        // fractured prefixes plus an "of Blood" fractured suffix
        // whose line is Grants Skill. Bloodmark must survive the
        // Grants Skill consumption and plain mods read Forgemark.
        let belt = parse_item("Item Class: Belts\nRarity: Rare\nVictory Tether\nInvoking Belt\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nHas 1 Charm Slot\n{ Fractured Prefix Modifier \"Abating\" (Tier: 2) }\n+272(268-311) to Armour\n{ Fractured Prefix Modifier \"Edged\" (Tier: 2) }\n68 to 124 Physical Thorns damage\n{ Fractured Suffix Modifier \"of Blood\" (Tier: 1) }\nGrants Skill: Level 12 Purity of Ice\n--------\nFractured Item");
        assert_eq!(belt.grants_skill_origin.as_deref(), Some("Bloodmark"));
        assert_eq!(belt.fractured_source_labels(), vec!["Bloodmark", "Forgemark"]);
    }
    #[test] fn reforged_spellings_and_state_are_red_never_yellow() {
        // Leonardo 2026-12-25: fractured mods always showed yellow
        // in the overlay. Every reforge spelling and the item
        // state line must resolve to Forgemark/Bloodmark red.
        for header in ["{ Reforged Suffix Modifier (Tier: 4) }",
            "{ Forge-marked Suffix Modifier (Tier: 4) }",
            "{ Forgemarked Suffix Modifier (Tier: 4) }"] {
            let t = format!("Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 80\n--------\n{header}\nGain 38(29-40) Life per enemy killed (fractured)\n--------\nFractured Item");
            let it = parse_item(&t);
            assert_eq!(it.modifiers[0].origin, Origin::Forgemark, "{header}");
            assert!(!it.modifiers[0].has_origin(&Origin::Fractured), "{header}");
        }
        let state = parse_item("Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 80\n--------\n{ Fractured Suffix Modifier (Tier: 4) }\nGain 38(29-40) Life per enemy killed\n--------\nForgemarked");
        assert_eq!(state.modifiers[0].origin, Origin::Forgemark);
        assert_eq!(state.fractured_source_labels(), vec!["Forgemark"]);
        let blood = parse_item("Item Class: Staves\nRarity: Rare\nX\nVoltaic Staff\n--------\nItem Level: 80\n--------\nGain 38 Life per enemy killed (blood-marked)");
        assert_eq!(blood.modifiers[0].origin, Origin::Bloodmark);
    }
    #[test] fn the_vertex_corruption_enhancement_header_is_metadata() {
        // Leonardo v0.1.17: { Corruption Enhancement } became a New
        // modifier row and unmapped hit 5. Header = metadata for the
        // next line; flavour and state lines are not modifiers.
        let t = "Item Class: Helmets\nRarity: Unique\nThe Vertex\nTribal Mask\n--------\nEvasion Rating: 210 (augmented)\nEnergy Shield: 72 (augmented)\n--------\nRequires: Level 33\n--------\nSockets: S \n--------\nItem Level: 82\n--------\n{ Corruption Enhancement \u{2014} Evasion, Energy Shield }\n20(15-25)% increased Evasion and Energy Shield\n--------\nHas no Attribute Requirements\n125(100-150)% increased Evasion and Energy Shield\n25(20-30)% increased Critical Hit Chance\n+15(13-17)% to Chaos Resistance\nEquipment has no Attribute Requirements\n--------\n\"A queen should be seen, admired, but never touched.\"\n--------\nCorrupted";
        let it = parse_item(t);
        assert_eq!(it.name, "The Vertex"); assert_eq!(it.base, "Tribal Mask");
        assert!(it.corrupted); assert_eq!(it.properties.len(), 2);
        let names: Vec<&str> = it.modifiers.iter().map(|m| m.name.as_str()).collect();
        assert!(!names.iter().any(|n| n.contains('{') || n.contains("Corruption Enhancement")
            || n.contains("queen")), "{names:?}");
        assert_eq!(it.modifiers.len(), 6, "{names:?}");
        let ench = &it.modifiers[0];
        assert_eq!(ench.origin, Origin::Corrupted);
        assert_eq!(ench.name, "20% increased Evasion and Energy Shield");
        assert_eq!(ench.range, Some((15.0, 25.0)));
        // Real no-number unique mods survive phrase filtering.
        assert!(names.contains(&"Has no Attribute Requirements"));
        assert!(names.contains(&"Equipment has no Attribute Requirements"));
    }

    #[test] fn every_advanced_header_is_metadata_never_a_row() {
        let cases: &[(&str, Origin)] = &[
            ("{ Implicit Modifier \u{2014} Resistance }", Origin::Implicit),
            ("{ Prefix Modifier \"Stalwart\" (Tier: 2) \u{2014} Life }", Origin::Prefix),
            ("{ Suffix Modifier \"of Magma\" (Tier: 1) \u{2014} Fire }", Origin::Suffix),
            ("{ Fractured Prefix Modifier \"Charged\" (Tier: 1) }", Origin::Fractured),
            ("{ Desecrated Suffix Modifier \"of Kurgal\" (Tier: 1) }", Origin::Desecrated),
            ("{ Essence Prefix Modifier }", Origin::Essence),
            ("{ Crafted Suffix Modifier }", Origin::Crafted),
            ("{ Enhancement }", Origin::Enchant),
            ("{ Corruption Enhancement \u{2014} Attack }", Origin::Corrupted),
            ("{ Rune Modifier }", Origin::Rune),
            ("{ Augment Modifier }", Origin::Rune),
            ("{ Unique Modifier }", Origin::Unique),
        ];
        for (header, want) in cases {
            let t = format!("Item Class: Helmets\nRarity: Rare\nX\nCryptic Helm\n--------\nItem Level: 80\n--------\n{header}\n+40(36-40)% to Fire Resistance");
            let it = parse_item(&t);
            assert_eq!(it.modifiers.len(), 1, "{header}: {:?}", it.modifiers.iter().map(|m| &m.name).collect::<Vec<_>>());
            assert_eq!(it.modifiers[0].origin, *want, "{header}");
            assert_eq!(it.modifiers[0].name, "+40% to Fire Resistance");
        }
    }

    #[test] fn ghoul_chant_headers_rune_and_state_lines() {
        let t = "Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nSpirit: 100\n--------\nRequires: Level 78, 98 Int\n--------\nSockets: S S \n--------\nItem Level: 82\n--------\n{ Implicit Modifier \u{2014} Damage }\n44(40-50)% increased Lightning Damage\n{ Desecrated Prefix Modifier \"of Amanamu\" (Tier: 1) }\n+4(4-5) to Level of all Spell Skills\n{ Fractured Suffix Modifier \"of Finesse\" (Tier: 1) }\n38(33-40)% increased Cast Speed\nGain 12% of Damage as Extra Chaos Damage (rune)\nForged by the Betrayal of Aldur\n--------\nFractured Item";
        let it = parse_item(t);
        let names: Vec<&str> = it.modifiers.iter().map(|m| m.name.as_str()).collect();
        assert!(!names.iter().any(|n| n.contains('{') || n.contains("Fractured Item")), "{names:?}");
        assert_eq!(it.modifiers[0].origin, Origin::Implicit);
        assert_eq!(it.modifiers[1].origin, Origin::Desecrated);
        assert!(it.modifiers[1].enabled, "desecrated T1 on by default, EE2");
        assert_eq!(it.modifiers[2].origin, Origin::Fractured);
        assert_eq!(it.modifiers[3].origin, Origin::Rune);
        let forged = it.modifiers.iter().find(|m| m.socketable.is_some()).unwrap();
        assert_eq!(forged.socketable.as_deref(), Some("Betrayal of Aldur"));
        assert!(!forged.enabled);
        assert!(it.fractured_item);
        assert_eq!(it.properties.len(), 1, "Spirit is a property chip");
    }

    #[test] fn phrases_properties_grants_socketables_not_modifiers() {
        let t = "Item Class: Skill Gems\nRarity: Gem\nSpark\n--------\nCast Time: 0.70 sec\nCritical Hit Chance: 9.00%\nMana Cost: 42\n--------\nRequires: Level 70, 98 Int\n--------\nGrants Skill: Level 20 Spark\n--------\nRight click this item then left click a socket to place it.\nShift click to unstack.\nSupports any skill that hits enemies.\n(Flavour explanation in parentheses.)\nGreater Glacial Rune\n+18% to Cold Resistance (rune)\n--------\nCorrupted";
        let it = parse_item(t);
        // EE2 gem page: descriptive lines, grants text and
        // stray socketable text are never modifier rows.
        assert!(it.is_gem());
        assert_eq!(it.grants_skill, None);
        assert!(it.modifiers.is_empty(), "{:?}", it.modifiers);
        assert!(it.corrupted);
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

    #[test] fn woe_beads_desecrated_and_fractured_both_origins() {
        // Leonardo: mod came from desecrated and is fractured, show
        // bone + Fracturing Orb side by side, both labels/colors.
        for header in ["{ Fractured Desecrated Prefix Modifier \"Charged\" (Tier: 1) }",
                       "{ Desecrated Prefix Modifier \"of Amanamu\" (Tier: 1) }"] {
            let suffix = if header.contains("Fractured") { "" } else { " (fractured)" };
            let t = format!("Item Class: Amulets\nRarity: Rare\nWoe Beads\nGold Amulet\n--------\nItem Level: 82\n--------\n+18(15-20)% to Fire Resistance (implicit)\n{header}\n+2(2-3) to Level of all Spell Skills{suffix}\n--------\nFractured Item");
            let it = parse_item(&t);
            assert_eq!(it.base, "Gold Amulet");
            let m = it.modifiers.iter().find(|m| m.name.contains("Spell Skills")).unwrap();
            assert_eq!(m.all_origins(), vec![Origin::Desecrated, Origin::Fractured, Origin::Prefix], "{header}");
            assert!(m.has_origin(&Origin::Desecrated) && m.has_origin(&Origin::Fractured));
            assert!(!m.enabled, "fractured default off even when desecrated");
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
    #[test] fn copy_failure_causes_and_statuses() {
        let item="Item Class: Amulets\nRarity: Rare\nMarchioness\nLunar Amulet\n--------\nItem Level: 82";
        assert_eq!(copy_observation("S", Some(item), 10, 11), CopyObservation::Fresh);
        assert_eq!(copy_observation("S", Some("S"), 10, 10), CopyObservation::NoFresh);
        assert_eq!(copy_observation("S", Some("hello chat"), 10, 11), CopyObservation::ChatText);
        assert_eq!(copy_observation("S", Some("hello chat"), 10, 10), CopyObservation::NoFresh);
        assert_eq!(copy_observation(item, Some(item), 10, 10), CopyObservation::NoFresh);
        assert_eq!(copy_observation("S", None, 10, 11), CopyObservation::NoFresh);
        assert_eq!(clipboard_content_kind("S", Some("S")), "sentinel");
        assert_eq!(clipboard_content_kind("S", Some(item)), "item");
        assert_eq!(clipboard_content_kind("S", Some("x")), "text");
        assert_eq!(clipboard_content_kind("S", None), "unreadable");
        for (f, title) in [(CopyFailure::NoFresh, "No fresh item copy"),
            (CopyFailure::ChatText, "Copy reached chat or text"),
            (CopyFailure::PoeFocus, "PoE2 did not regain focus"),
            (CopyFailure::ClipboardBusy, "Clipboard is busy")] {
            assert!(f.status().starts_with(title), "{}", f.status());
            assert!(!f.label().is_empty());
        }
    }
    #[test] fn hybrid_plain_copy_never_invents_group() {
        let plain = parse_item("Item Class: Staves\nRarity: Rare\nX\nChiming Staff\n--------\nItem Level: 81\n--------\nGain 11% of Elemental Damage as Extra Cold Damage (crafted)\n46% increased Cast Speed (crafted)");
        assert!(plain.modifiers.iter().all(|m| m.group == 0),
            "plain copy cannot prove one affix: {:?}", plain.modifiers);
        let celestial = parse_item("Item Class: Staves\nRarity: Rare\nX\nChiming Staff\n--------\nItem Level: 81\n--------\n{ Crafted Suffix Modifier \"of the Stars\" (Tier: 1) }\n+165(142-188) to maximum Mana\n+1(1-1) to Level of all Spell Skills (crafted)");
        assert_eq!(celestial.modifiers.len(), 2);
        assert!(celestial.modifiers[0]
            .same_modifier_group(&celestial.modifiers[1]));
        assert!(celestial.modifiers.iter().all(|m|
            m.has_origin(&Origin::Crafted)
            && !m.has_origin(&Origin::Essence)),
            "Celestial alloy is Crafted once: {:?}", celestial.modifiers);
        assert_eq!(celestial.modifiers[1].range, Some((1.0, 1.0)));
    }
    #[test] fn mnemonic_breach_ring_mods_searchable() {
        let t = "Item Class: Rings\nRarity: Rare\nBehemoth Gyre\nMnemonic Ring\n--------\nItem Level: 80\n--------\n{ Breach Implicit Modifier }\n6(4-6)% increased maximum Mana (implicit)\n--------\n{ Breach Prefix Modifier \"Passionate\" (Tier: 1) }\n36(33-40)% increased Chaos Damage\n{ Suffix Modifier \"of the Essence\" (Tier: 1) }\n20(17-20)% increased Cast Speed (essence)";
        let it = parse_item(t);
        assert_eq!(it.base, "Mnemonic Ring");
        assert_eq!(it.modifiers[0].origin, Origin::Implicit);
        assert_eq!(it.modifiers[1].origin, Origin::Prefix);
        assert!(it.modifiers[1].enabled);
        assert_eq!(it.modifiers[2].origin, Origin::Essence);
        assert_eq!(it.modifiers[2].essence.as_deref(), Some("Essence of Alacrity"));
        let fate = parse_item("Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 81\n--------\n{ Crafted Suffix Modifier \"of the Maelstrom\" (Tier: 3) }\n+34(31-35)% to Lightning Resistance");
        assert!(fate.modifiers[0].has_origin(&Origin::Essence), "{:?}", fate.modifiers[0].all_origins());
        assert_eq!(fate.modifiers[0].essence.as_deref(), Some("Essence of Grounding"));
    }
    #[test] fn ghoul_chant_first_search_not_zeroed_by_special_origins() {
        let t = "Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 82\n--------\n{ Rune Modifier }\n+1 to Level of all Spell Skills (rune)\n{ Prefix Modifier (Tier: 1) }\n+5 to Level of all Chaos Spell Skills\n{ Fractured Suffix Modifier (Tier: 1) }\nGain 30 Life per enemy killed (fractured)\n{ Suffix Modifier (Tier: 1) }\nGain 38 Mana per enemy killed\n{ Suffix Modifier (Tier: 1) }\n43% increased Cast Speed";
        let it = parse_item(t);
        let enabled: Vec<&str> = it.modifiers.iter().filter(|m| m.enabled)
            .map(|m| m.name.as_str()).collect();
        assert_eq!(enabled.len(), 3, "{enabled:?}");
        assert!(enabled.iter().any(|n| n.contains("Chaos Spell")));
        assert!(enabled.iter().any(|n| n.contains("Cast Speed")));
        assert!(!enabled.iter().any(|n| n.contains("Life per")));
        // Leonardo rule: runes optional, never on by default.
        assert!(it.modifiers.iter().filter(|m| m.has_origin(&Origin::Rune)).all(|m| !m.enabled));
        assert_eq!(it.modifiers[0].socketable.as_deref(),
            Some("Hedgewitch Assandra's Rune of Wisdom"));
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
    #[test] fn cannot_use_warning_never_name_or_base() {
        // Beira's Anguish (Leonardo 2026-12-25): warning alone
        // in the header, name/base pushed to the next section.
        // Ours searched the warning as base type (400, 0 matched)
        // and showed name/base as New mods; EE2 matched 7760.
        let t="Item Class: Charms\nRarity: Unique\nYou cannot use this item. Its stats will be ignored\n--------\nBeira's Anguish\nDousing Charm\n--------\nItem Level: 79\n--------\nGrants Immunity to Ignite\n--------\n{ Unique Modifier }\n20(20-25)% Chance to gain a charge when you kill an enemy\n{ Unique Modifier }\nCreates Ignited Ground for 4 seconds when used, Igniting enemies as though dealing Fire damage equal to 500% of your maximum Life";
        let it=parse_item(t);
        assert_eq!(it.name,"Beira's Anguish");
        assert_eq!(it.base,"Dousing Charm");
        assert!(!it.unidentified, "identified unique, warning is not unidentified");
        assert_eq!(it.item_level,Some(79));
        let names: Vec<&str> = it.modifiers.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names.len(),3,"{names:?}");
        assert!(!names.iter().any(|n| n.contains("cannot use")
            || *n=="Beira's Anguish" || *n=="Dousing Charm"),"{names:?}");
        let chance=it.modifiers.iter().find(|m| m.name.contains("Chance to gain"))
            .expect("charge mod");
        assert_eq!(chance.value,Some(20.0));
        assert_eq!(chance.min,Some(20.0), "EE2 min 20");
        // Warning after a normal header is dropped the same way.
        let t2="Item Class: Charms\nRarity: Unique\nBeira's Anguish\nDousing Charm\n--------\nYou cannot use this item. Its stats will be ignored\n--------\nItem Level: 79\n--------\nGrants Immunity to Ignite";
        let it2=parse_item(t2);
        assert_eq!((it2.name.as_str(),it2.base.as_str()),("Beira's Anguish","Dousing Charm"));
        assert!(!it2.unidentified);
        assert_eq!(it2.modifiers.len(),1);
        // Unidentified displaced header keeps base only.
        let t3="Item Class: Charms\nRarity: Unique\nYou cannot use this item. Its stats will be ignored\n--------\nDousing Charm\n--------\nItem Level: 79\n--------\nGrants Immunity to Ignite\n--------\nUnidentified";
        let it3=parse_item(t3);
        assert_eq!(it3.base,"Dousing Charm");
        assert!(it3.unidentified);
        assert_eq!(it3.modifiers.len(),1);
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
    #[test] fn own_runes_and_total_defence_apocalypse_suit() {
        // Quick view screenshot: Sockets: 2, our runes missing,
        // listing named 2x Greater Iron Rune. Combined 40%
        // line is 2x Perfect Iron Rune; total ES shows.
        let t = "Item Class: Body Armours\nRarity: Rare\nApocalypse Suit\nVile Robe\n--------\nQuality: +20% (augmented)\nEnergy Shield: 841 (augmented)\n--------\nSockets: S S\n--------\nItem Level: 79\n--------\n{ Rune Modifier }\n40% increased Armour, Evasion and Energy Shield (rune)\n{ Prefix Modifier (Tier: 2) }\n+90 to maximum Energy Shield";
        let it = parse_item(t);
        assert_eq!(it.own_runes(),
            vec!["Perfect Iron Rune", "Perfect Iron Rune"]);
        assert_eq!(it.total_info_line().as_deref(),
            Some("Energy Shield: 841"));
        // Mixed defence shows every total.
        let mixed = parse_item("Item Class: Helmets\nRarity: Rare\nDire Crown\nCryptic Helm\n--------\nArmour: 400 (augmented)\nEvasion Rating: 364 (augmented)\nEnergy Shield: 90 (augmented)\n--------\nItem Level: 79");
        assert_eq!(mixed.total_info_line().as_deref(),
            Some("Armour: 400 \u{b7} Evasion: 364 \u{b7} Energy Shield: 90"));
        // Weapon DPS from ranges and APS; spell staff never.
        let bow = parse_item("Item Class: Bows\nRarity: Rare\nDoom Song\nGemini Bow\n--------\nPhysical Damage: 25-40 (augmented)\nElemental Damage: 10-20 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.45 (augmented)\n--------\nItem Level: 80");
        assert_eq!(bow.total_info_line().as_deref(),
            Some("Total DPS: 69 (Phys 25-40 \u{b7} Ele 10-20 \u{b7} 1.45 APS \u{b7} Crit 5.00%)"));
        let staff = parse_item("Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nSpirit: 100\n--------\nItem Level: 82");
        assert_eq!(staff.total_info_line().as_deref(), Some("Spirit: 100"));
    }

    #[test] fn entry_defaults_pseudo_rows_and_value_core_checked() {
        // Leonardo 2026-12-25 pseudo resistance and Life on
        // entry, 2026-12-26 value score beside them: flat
        // Mana 207 on a ring is core and enters as the pseudo
        // total Mana row, never an explicit AND. Components
        // themselves stay unchecked, user marks the rest,
        // hover Search searches.
        let mut it = parse_item("Item Class: Rings\nRarity: Rare\nBehemoth Gyre\nMnemonic Ring\n--------\nItem Level: 80\n--------\n+40% to Fire Resistance (suffix)\n+207 to maximum Mana (prefix)\n+95 to maximum Life (prefix)");
        assert!(has_filter_checkboxes(&it));
        apply_entry_filter_defaults(&mut it);
        assert!(it.modifiers.iter().all(|m| !m.enabled));
        assert!(it.pseudo_resistance_enabled);
        assert!(!it.pseudo_mana_enabled, "pseudo Mana never starts checked");
        assert!(!it.pseudo_es_enabled);
        assert!(it.pseudo_life_enabled);
        assert!(!it.grants_skill_enabled);
        assert!(it.waystone_stats.iter().all(|w| !w.enabled));
        let bare = Item::default();
        assert!(!has_filter_checkboxes(&bare));
    }
    #[test] fn auto_search_all_except_waystone_and_tablet() {
        for class in ["Rings", "Amulets", "Staves", "Flasks",
            "Charms", "Relics", "Coins", "Jewels", "Stackable Currency",
            "Skill Gems", "Support Gems", "Wombgifts", "Map Fragments"] {
            let mut it = Item::default();
            it.item_class = class.into();
            it.base = "Test Base".into();
            assert!(auto_search_on_entry(&it), "{class} must auto search");
        }
        for (class, base) in [("Waystones", "Waystone (Tier 15)"),
            ("Waystone", "Waystone"), ("Tablets", "Ritual Tablet"),
            ("Tablet", "Tablet"), ("Precursor Tablets", "Tablet")] {
            let mut it = Item::default();
            it.item_class = class.into();
            it.base = base.into();
            assert!(manual_entry_item(&it), "{class} {base} must stay manual");
            assert!(!auto_search_on_entry(&it));
        }
        let mut tier = Item::default();
        tier.item_class = "Maps".into();
        tier.waystone_tier = Some(15);
        assert!(manual_entry_item(&tier));
    }

    #[test] fn property_defaults_armour_defence_bow_dps_like_ee2() {
        // Leonardo 2026-12-26 screenshots. Eagle Barrier tower
        // shield: EE2 Armour 516 min 505 and Block 26 checked;
        // ours had no Armour row, increased Armour rows
        // checked and +2 Maximum Lightning Resistance folded
        // into a fake pseudo elemental row, matched 122 vs 7.
        let mut shield = parse_item("Item Class: Tower Shields\nRarity: Rare\nEagle Barrier\nFortress Tower Shield\n--------\nBlock chance: 26%\nArmour: 430 (augmented)\n--------\nSockets: S\n--------\nItem Level: 80\n--------\nGrants Skill: Raise Shield\n--------\n{ Prefix Modifier \"Buttressed\" (Tier: 5) }\n58(56-67)% increased Armour\n{ Prefix Modifier \"Elephant's\" (Tier: 2) }\n35(33-38)% increased Armour\n{ Suffix Modifier (Tier: 2) }\n+93(64-94) to Stun Threshold\n{ Suffix Modifier \"of the Sentry\" (Tier: 3) }\n6% additional Physical Damage Reduction\n{ Suffix Modifier \"of the Gorilla\" (Tier: 4) }\n+22(21-24) to Strength\n{ Suffix Modifier (Tier: 2) }\n+2% to Maximum Lightning Resistance");
        let pf = |it: &Item, key: &str| it.property_filters.iter()
            .find(|p| p.key == key).unwrap().clone();
        assert_eq!((pf(&shield, "ar").value, pf(&shield, "ar").min),
            (516.0, Some(516.0)));
        assert!(pf(&shield, "ar").enabled);
        assert_eq!((pf(&shield, "block").value, pf(&shield, "block").min),
            (26.0, Some(26.0)));
        assert!(!pf(&shield, "block").enabled, "block starts unchecked");
        assert!(crate::stats::pseudo_resistance(&shield.modifiers).is_none(),
            "maximum resistance is never pseudo elemental");
        assert!(shield.modifiers.iter()
            .filter(|m| m.name.contains("increased Armour"))
            .all(|m| is_property_component(m, &shield.property_filters)));
        apply_entry_filter_defaults(&mut shield);
        assert!(shield.property_filters.iter()
            .filter(|p| p.key != "block").all(|p| p.enabled),
            "defence rows stay checked on entry, block off");
        // Value core (2026-12-26): +2 Maximum Lightning
        // Resistance is the one explicit core roll beside
        // Armour and Block; stun, physical reduction and
        // Strength filler stay unchecked.
        let shield_checked: Vec<&str> = shield.modifiers.iter()
            .filter(|m| m.enabled).map(|m| m.name.as_str()).collect();
        assert_eq!(shield_checked,
            vec!["+2% to Maximum Lightning Resistance"],
            "{shield_checked:?}");
        // Grim Keep helmet: EE2 Evasion 272 min 261 and ES 85
        // min 82 checked beside pseudo resistance/Life.
        let helmet = parse_item("Item Class: Helmets\nRarity: Rare\nGrim Keep\nDeath Mask\n--------\nEvasion Rating: 227 (augmented)\nEnergy Shield: 71 (augmented)\n--------\nSockets: S\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\n+169 to maximum Life\n{ Prefix Modifier \"Cherub's\" (Tier: 2) }\n+74(65-78) to Evasion Rating\n{ Suffix Modifier (Tier: 2) }\n+24(22-25) to maximum Energy Shield\n{ Suffix Modifier (Tier: 2) }\n+22% to Fire Resistance");
        assert_eq!((pf(&helmet, "ev").value, pf(&helmet, "ev").min),
            (272.4, Some(272.4)));
        assert_eq!((pf(&helmet, "es").value, pf(&helmet, "es").min),
            (85.2, Some(85.2)));
        assert!(pf(&helmet, "ev").enabled && pf(&helmet, "es").enabled);
        // Bramble Strike bow: EE2 Physical DPS 126 min 118
        // checked, APS 1.25 and Crit 5% rows unchecked; ours
        // had no DPS row and the increased Physical Damage
        // component showing instead.
        let mut bow = parse_item("Item Class: Bows\nRarity: Rare\nBramble Strike\nIronwood Shortbow\n--------\nPhysical Damage: 56-112 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.25\n--------\nSockets: S S\n--------\nItem Level: 80\n--------\n{ Prefix Modifier \"Mercenary's\" (Tier: 5) }\n43(35-44)% increased Physical Damage\n{ Suffix Modifier (Tier: 1) }\n+32(31-33) to Dexterity");
        assert_eq!((pf(&bow, "pdps").value, pf(&bow, "pdps").min),
            (126.0, Some(126.0)));
        assert!(pf(&bow, "pdps").enabled);
        assert!(!pf(&bow, "aps").enabled && !pf(&bow, "crit").enabled);
        assert_eq!(pf(&bow, "aps").min, Some(1.25));
        assert!(bow.modifiers.iter()
            .filter(|m| m.name.contains("increased Physical Damage"))
            .all(|m| is_property_component(m, &bow.property_filters)));
        apply_entry_filter_defaults(&mut bow);
        assert!(pf(&bow, "pdps").enabled, "bow DPS stays checked on entry");
        // Miracle Fang dagger (Leonardo 2026-12-26): EE2
        // Total DPS 197 min 177 and Elemental DPS 134 min
        // 121 checked, Any/Fire/Lightning chips on the Pseudo line of the
        // elemental row with Fire + Lightning selected.
        let dagger = parse_item("Item Class: Daggers\nRarity: Rare\nMiracle Fang\nCinquedea\n--------\nPhysical Damage: 15-45 (augmented)\nElemental Damage: 32-51 (fire), 1-70 (lightning) (augmented)\nCritical Hit Chance: 15.00%\nAttacks per Second: 1.75\n--------\nSockets: S\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nExtracts an additional Impale on Hit\n--------\n{ Prefix Modifier \"Arcing\" (Tier: 5) }\nAdds 1(1-4) to 70(63-82) Lightning Damage\n{ Prefix Modifier \"Amazon's\" (Tier: 1) }\n+523(451-550) to Accuracy Rating\n{ Prefix Modifier (Tier: 5) }\nAdds 32 to 51 Fire Damage\n{ Suffix Modifier \"of Siphoning\" (Tier: 3) }\nGain 27(21-27) Mana per enemy killed\n{ Suffix Modifier \"of the Apt\" (Tier: 4) }\n20% reduced Attribute Requirements\n{ Suffix Modifier \"of Legend\" (Tier: 1) }\nGain 75(69-84) Life per enemy killed");
        assert_eq!((pf(&dagger, "dps").value, pf(&dagger, "dps").min),
            (197.75, Some(197.75)));
        assert!(pf(&dagger, "dps").enabled);
        assert_eq!((pf(&dagger, "edps").value, pf(&dagger, "edps").min),
            (134.75, Some(134.75)));
        assert!(pf(&dagger, "edps").enabled);
        assert_eq!(pf(&dagger, "edps").elemental_types,
            vec!["Fire".to_string(), "Lightning".to_string()]);
        assert!(pf(&dagger, "edps").elemental_any, "entry Any, no NOT group");
        assert!(dagger.modifiers.iter()
            .filter(|m| m.name.starts_with("Adds "))
            .all(|m| is_property_component(m, &dagger.property_filters)),
            "flat elemental rows hide behind Elemental DPS");
    }

    #[test] fn hybrid_second_line_keeps_header_not_new() {
        // Rage Ward helmet and Bramble Strike bow (Leonardo
        // 2026-12-26): of Radiance is one Suffix Tier 1 hybrid
        // printing Accuracy Rating first and Light Radius
        // second under one header. Ours consumed the header on
        // Accuracy and showed Light Radius as New with min 13;
        // EE2 shows Explicit Tier 1, min 15.
        for (class, name, base, accuracy) in [
            ("Helmets", "Rage Ward", "Warmonger Greathelm", 54),
            ("Bows", "Bramble Strike", "Ironwood Shortbow", 49),
        ] {
            let it = parse_item(&format!(
                "Item Class: {class}\nRarity: Rare\n{name}\n{base}\n--------\nItem Level: 80\n--------\n{{ Suffix Modifier \"of Radiance\" (Tier: 1) }}\n+{accuracy}(41-60) to Accuracy Rating\n15% increased Light Radius\n{{ Suffix Modifier \"of the Goliath\" (Tier: 3) }}\n+25(25-27) to Strength"));
            let acc = &it.modifiers[0];
            let light = &it.modifiers[1];
            assert_eq!(acc.origin, Origin::Suffix);
            assert_eq!(light.origin, Origin::Suffix, "{name}: {light:?}");
            assert_eq!(light.tier, Some(1));
            assert_eq!(light.affix.as_deref(), Some("of Radiance"));
            assert_eq!(light.min, Some(15.0), "fixed tier roll, EE2 min");
            assert!(acc.same_modifier_group(light), "one hybrid affix");
            assert_eq!(it.modifiers[2].tier, Some(3),
                "next header replaces the group");
            assert!(!it.modifiers.iter().any(|m| m.origin == Origin::Unknown));
        }
        // One fractured hybrid is one fractured modifier, never
        // two lines reclassified as a Forgemark batch.
        let fractured = parse_item("Item Class: Helmets\nRarity: Rare\nX\nWarmonger Greathelm\n--------\nItem Level: 80\n--------\n{ Fractured Suffix Modifier \"of Radiance\" (Tier: 1) }\n+54(41-60) to Accuracy Rating\n15% increased Light Radius\n--------\nFractured Item");
        assert!(fractured.modifiers.iter()
            .all(|m| m.has_origin(&Origin::Fractured)
                && !m.has_origin(&Origin::Forgemark)),
            "{:?}", fractured.modifiers);
        // The header never leaks across a separator: a plain
        // unknown line in the next section stays New.
        let leaked = parse_item("Item Class: Helmets\nRarity: Rare\nX\nWarmonger Greathelm\n--------\nItem Level: 80\n--------\n{ Suffix Modifier \"of Radiance\" (Tier: 1) }\n+54(41-60) to Accuracy Rating\n15% increased Light Radius\n--------\n15% increased Something Entirely New");
        assert_eq!(leaked.modifiers[2].origin, Origin::Unknown);
        // Plain copy without advanced headers: Light Radius is
        // a known suffix stat, never New.
        let plain = parse_item("Item Class: Helmets\nRarity: Rare\nX\nWarmonger Greathelm\n--------\nItem Level: 80\n--------\n15% increased Light Radius");
        assert_eq!(plain.modifiers[0].origin, Origin::Suffix);
    }

    #[test] fn voidtouched_myth_tablet_uses_visible_and_capped() {
        // Leonardo photo and PC log 2026-12-27: uses parsed
        // and searched but hidden with tablet implicits, and
        // manual checks of all four explicit mods zeroed it.
        // Entry set is uses plus three strong mods.
        let mut it = parse_item("Item Class: Tablet\nRarity: Rare\nVoidtouched Myth\nDelirium Tablet\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nAdds a Mirror of Delirium to a Map\n10 uses remaining\n--------\n{ Prefix Modifier (Tier: 1) }\nMap contains 2 additional Rare Chests\n{ Prefix Modifier (Tier: 1) }\nMonsters have 14% increased Effectiveness\n{ Suffix Modifier (Tier: 1) }\nDelirium Encounters in Map are 21% more likely to spawn Unique Bosses\n{ Suffix Modifier (Tier: 1) }\nMap contains an additional Strongbox");
        apply_entry_filter_defaults(&mut it);
        let uses: Vec<_> = it.modifiers.iter()
            .filter(|m| is_tablet_uses_mod(m)).collect();
        assert_eq!(uses.len(), 1, "{:?}", it.modifiers);
        assert_eq!(uses[0].name, "10 uses remaining (Tablets)");
        assert_eq!((uses[0].value, uses[0].min, uses[0].enabled),
            (Some(10.0), Some(10.0), true));
        let checked: Vec<&str> = it.modifiers.iter()
            .filter(|m| m.enabled).map(|m| m.name.as_str()).collect();
        assert_eq!(checked.len(), 4, "uses plus max 3 mods: {checked:?}");
        assert!(checked.iter().any(|n| n.contains("Rare Chests")));
        assert!(checked.iter().any(|n| n.contains("Effectiveness")));
        assert!(checked.iter().any(|n| n.contains("Delirium Encounters")));
        assert!(!checked.iter().any(|n| n.contains("Strongbox")));
    }

    #[test] fn tablet_uses_every_base_and_shape() {
        for base in ["Ritual Tablet", "Breach Tablet", "Delirium Tablet",
                     "Abyss Tablet", "Expedition Tablet",
                     "Irradiated Tablet", "Overseer Tablet",
                     "Temple Tablet"] {
            for shape in ["10 uses remaining", "1 use remaining",
                          "Uses Remaining: 7", "Remaining Uses: 7",
                          "(7 uses remaining)"] {
                let mut it = parse_item(&format!(
                    "Item Class: Tablet\nRarity: Rare\nTest\n{base}\n--------\nItem Level: 80\n--------\n{{ Implicit Modifier }}\nAdds Something to a Map\n{shape}\n--------\n{{ Prefix Modifier (Tier: 1) }}\n10% increased Rarity of Items found in Map"));
                apply_entry_filter_defaults(&mut it);
                let uses: Vec<_> = it.modifiers.iter()
                    .filter(|m| is_tablet_uses_mod(m)).collect();
                assert_eq!(uses.len(), 1, "{base} {shape}: {:?}", it.modifiers);
                assert!(uses[0].enabled, "{base} {shape}");
                assert_eq!(uses[0].min, uses[0].value);
                if shape == "1 use remaining" {
                    assert_eq!(uses[0].name,
                        "1 use remaining (Tablets)");
                }
            }
        }
        // Absent uses invents nothing, additional uses is a
        // modifier, never the remaining count.
        let none = parse_item("Item Class: Tablet\nRarity: Rare\nTest\nRitual Tablet\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 1) }\nMap contains 2 additional Rare Chests");
        assert!(!none.modifiers.iter().any(is_tablet_uses_mod));
        assert_eq!(tablet_uses_value(
            "Grants 2 additional uses remaining"), None);
    }

    #[test] fn tablet_fallback_caps_three_by_tier() {
        let mut it = parse_item("Item Class: Tablet\nRarity: Rare\nTest\nUnknown Tablet\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nAdds Something to a Map\n9 uses remaining\n--------\n{ Prefix Modifier (Tier: 3) }\n30% increased Alpha\n{ Prefix Modifier (Tier: 1) }\n10% increased Beta\n{ Suffix Modifier (Tier: 1) }\n20% increased Gamma\n{ Suffix Modifier (Tier: 2) }\n40% increased Delta");
        apply_entry_filter_defaults(&mut it);
        let checked: Vec<&str> = it.modifiers.iter()
            .filter(|m| m.enabled && !is_tablet_uses_mod(m))
            .map(|m| m.name.as_str()).collect();
        assert_eq!(checked.len(), 3, "{checked:?}");
        assert!(!checked.iter().any(|n| n.contains("Alpha")));
    }

}
