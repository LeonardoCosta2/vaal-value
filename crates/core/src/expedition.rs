//! Expedition Verisium pillar rewards (Leonardo differential,
//! Alt+E): the pillar offers named stackables, mostly currency,
//! and an expensive Aldur rune is easy to walk past without a
//! price. The app screenshots the game, OCRs the choice names,
//! matches them against live poe.ninja rates fetched at press
//! time, and highlights the highest total value. Isolated from
//! Ctrl+D price check: nothing here touches item search.

/// One live rate row from poe.ninja: display name, trade id and
/// Divine per unit.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedRate {
    pub name: String,
    pub id: String,
    pub divine: f64,
}

/// One OCR line with its word-union rectangle as fractions of
/// the capture. Windows.Media.Ocr exposes BoundingRect on each
/// word, not on the line. Reading a line rectangle silently
/// produced x=0 and y=0 on Leonardo's PC in v0.4.180, so the
/// panel filter accepted the whole screen and a Greater
/// Augmentation outside the pillar survived.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub y: Option<f32>,
    pub x: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
}
impl OcrLine {
    pub fn text_only(text: impl Into<String>) -> Self {
        Self { text: text.into(), y: None, x: None,
               width: None, height: None }
    }
    pub fn positioned(text: impl Into<String>, y: f32, x: f32,
                      width: f32, height: f32) -> Self {
        Self { text: text.into(), y: Some(y), x: Some(x),
               width: Some(width), height: Some(height) }
    }
    fn valid_rect(&self) -> Option<(f32, f32, f32, f32)> {
        let (y, x, w, h) = (self.y?, self.x?, self.width?, self.height?);
        // Zero is the failed-rectangle sentinel, never a panel
        // at the capture corner. Degenerate or out-of-frame
        // rectangles are missing positions, not bounds.
        if x <= 0.0 || y <= 0.0 || w <= 0.0 || h <= 0.0
            || x >= 1.0 || y >= 1.0 || w > 1.0 || h > 1.0
            || x + w > 1.001 || y + h / 2.0 > 1.001 {
            return None;
        }
        Some((x, y, w, h))
    }
}

/// Reward-panel bounds inferred from a positioned header or
/// subtitle. Fractions of the capture: left, top, right, bottom.
pub fn expedition_panel_bounds(lines: &[OcrLine])
    -> Option<(f32, f32, f32, f32)> {
    let mut anchors: Vec<(f32, f32, f32, f32, bool)> = Vec::new();
    for line in lines.iter().take(128) {
        let Some((x, y, w, h)) = line.valid_rect() else { continue };
        let norm = normalize_ocr(&line.text);
        let header = norm.contains("verisiumremnant")
            || norm.contains("verisiumpillar");
        let subtitle = (norm.contains("choose") && norm.contains("reward"))
            || (norm.contains("escolha") && norm.contains("recompensa"));
        if header || subtitle {
            anchors.push((x, y, w, h, header));
        }
    }
    // Prefer the header, then the highest subtitle. A second
    // anchor near the first only confirms the same panel.
    anchors.sort_by(|a, b| b.4.cmp(&a.4)
        .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)));
    let &(ax, ay, aw, ah, header) = anchors.first()?;
    let center = ax + aw / 2.0;
    // Header text is narrower than the panel. The floor keeps
    // long reward rows inside at common aspect ratios, the cap
    // keeps chat and loot columns outside. Reward text starts
    // left of center, so the right edge is not a second column.
    let half = (aw * 1.45).clamp(0.16, 0.21);
    let top = ay - ah / 2.0 - 0.015;
    let bottom = ay + if header { 0.72 } else { 0.66 };
    Some(((center - half).max(0.0), top.max(0.0),
          (center + half).min(1.0), bottom.min(1.0)))
}

/// Market price in the denomination the market actually
/// trades in (Leonardo 2026-12-25): a Divine-priced row reads
/// Divine, a Chaos cluster reads Chaos, never converted to
/// Exalted just by magnitude.
#[derive(Debug, Clone, PartialEq)]
pub struct MarketPrice {
    pub divine: f64,
    pub amount: f64,
    pub currency: String,
}

/// One recognized pillar choice with its live unit price.
/// `unit_divine` is None when no live rate exists: the row still
/// shows, honestly unpriced, never with an invented number.
#[derive(Debug, Clone, PartialEq)]
pub struct PillarReward {
    pub name: String,
    pub id: String,
    pub quantity: u32,
    pub unit_divine: Option<f64>,
    /// Kalguuran skill/support and lineage gems are items, not
    /// currency (Leonardo): they price by exact-name instant
    /// trade listings, never the bulk currency exchange.
    pub gem_category: Option<String>,
    pub gem_level: Option<u32>,
    /// Unit price in market denomination when the official
    /// exchange cluster priced the row; None falls back to
    /// magnitude display from unit_divine.
    pub unit_display: Option<(f64, String)>,
    /// Fuzzy name tie: two known names equally close to the
    /// OCR line. The row shows unpriced, never guessed
    /// (Leonardo approved 2026-12-27).
    pub ambiguous: bool,
    /// False when the line shows a stack marker with no
    /// readable count ("x Divine Orb"): total stays unpriced
    /// instead of inventing quantity 1.
    pub quantity_known: bool,
    /// OCR line index and vertical position in the capture
    /// (0 top, 1 bottom) when the OCR engine reported line
    /// bounds, so the UI can mark where the priced line sits
    /// on the game screen.
    pub line_index: Option<usize>,
    pub screen_y: Option<f32>,
    pub screen_x: Option<f32>,
}
impl PillarReward {
    pub fn total_divine(&self) -> Option<f64> {
        if self.ambiguous || !self.quantity_known { return None; }
        self.unit_divine.map(|u| u * self.quantity as f64)
    }
    /// Honest unpriced reason for the UI, None when priced or
    /// a Boon (Boons explain themselves).
    pub fn no_price_reason(&self) -> Option<&'static str> {
        if self.ambiguous { Some("No price, not guessed") }
        else if !self.quantity_known { Some("No price, quantity not read") }
        else { None }
    }
    /// Permanent Boons have no market price; taking one you do
    /// not have is the right call, so the row says so instead of
    /// reading as a missing price.
    pub fn is_boon(&self) -> bool {
        self.name.ends_with("'s Boon")
    }
    pub fn is_gem_item(&self) -> bool { self.gem_category.is_some() }
}

/// Reward name as shown on the card. Currency rewards use
/// the short denomination form Leonardo ruled on
/// 2026-12-27: Chaos, Exalted, Divine, never Orb wording.
/// Recognition and pricing keep the canonical full name;
/// only the display drops Orb. Non-currency names pass
/// through untouched.
pub fn reward_display_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let mut kept: Vec<&str> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if w.eq_ignore_ascii_case("orb")
            || w.eq_ignore_ascii_case("orbs") { continue; }
        if w.eq_ignore_ascii_case("of") && i > 0
            && words[i - 1].eq_ignore_ascii_case("orb") { continue; }
        kept.push(w);
    }
    if kept.is_empty() { name.to_string() } else { kept.join(" ") }
}
/// Card label with stack count: "Chaos x2", never
/// "Chaos Orb x2".
pub fn reward_display_label(name: &str, quantity: u32) -> String {
    let short = reward_display_name(name);
    if quantity > 1 { format!("{short} x{quantity}") } else { short }
}

/// Slug used by trade/poe.ninja ids for a display name.
pub fn name_slug(name: &str) -> String {
    name.trim().to_lowercase().replace('\'', "")
        .split_whitespace().collect::<Vec<_>>().join("-")
}

/// OCR-proof normalization: case, spaces, apostrophes and the
/// classic 0-for-O misread all collapse, so "Aldurs Legacy",
/// "Aldur's Legacy" and "Divine 0rb" match their real names.
pub fn normalize_ocr(text: &str) -> String {
    text.chars().filter_map(|c| match c {
        '0' => Some('o'),
        // Portuguese client names carry accents; fold them so
        // "Orbe da Anulação" and OCR without the accent match.
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' => Some('a'),
        'é' | 'è' | 'ê' | 'É' | 'È' | 'Ê' => Some('e'),
        'í' | 'ì' | 'Í' => Some('i'),
        'ó' | 'ò' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => Some('o'),
        'ú' | 'ù' | 'Ú' => Some('u'),
        'ç' | 'Ç' => Some('c'),
        c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
        _ => None,
    }).collect()
}

/// Portuguese client aliases for pillar rewards, mapped to the
/// canonical English name used for pricing. Recognition only:
/// display and price stay on the English canonical row.
pub const PILLAR_NAMES_PT: &[(&str, &str)] = &[
    ("Espelho de Kalandra", "Mirror of Kalandra"),
    ("Orbe Divino", "Divine Orb"),
    ("Orbe Exaltado Maior", "Greater Exalted Orb"),
    ("Orbe Exaltado Perfeito", "Perfect Exalted Orb"),
    ("Orbe Exaltado", "Exalted Orb"),
    ("Orbe do Caos Maior", "Greater Chaos Orb"),
    ("Orbe do Caos Perfeito", "Perfect Chaos Orb"),
    ("Orbe do Caos", "Chaos Orb"),
    ("Orbe Real Maior", "Greater Regal Orb"),
    ("Orbe Real Perfeito", "Perfect Regal Orb"),
    ("Orbe Real", "Regal Orb"),
    ("Orbe Vaal", "Vaal Orb"),
    ("Orbe da Alquimia", "Orb of Alchemy"),
    ("Orbe da Anulação", "Orb of Annulment"),
    ("Orbe de Aumento Maior", "Greater Orb of Augmentation"),
    ("Orbe de Aumento Perfeito", "Perfect Orb of Augmentation"),
    ("Orbe de Aumento", "Orb of Augmentation"),
    ("Orbe de Transmutação Maior", "Greater Orb of Transmutation"),
    ("Orbe de Transmutação Perfeito", "Perfect Orb of Transmutation"),
    ("Orbe de Transmutação", "Orb of Transmutation"),
    ("Orbe da Chance", "Orb of Chance"),
    ("Orbe do Joalheiro Maior", "Greater Jeweller's Orb"),
    ("Orbe do Joalheiro Perfeito", "Perfect Jeweller's Orb"),
    ("Orbe do Joalheiro", "Jeweller's Orb"),
    ("Prisma do Lapidário", "Gemcutter's Prism"),
    ("Bugiganga do Vidreiro", "Glassblower's Bauble"),
    ("Fragmento do Armeiro", "Armourer's Scrap"),
    ("Pedra de Amolar do Ferreiro", "Blacksmith's Whetstone"),
    ("Orbe de Fratura", "Fracturing Orb"),
    ("Verisium Excepcional", "Exceptional Verisium"),
    ("Verisium Líquido", "Liquid Verisium"),
    ("Diário de Expedição", "Expedition Logbook"),
    ("Tábua de Expedição", "Expedition Tablet"),
    ("Minério Estelar", "Starlit Ore"),
    ("Liga Rúnica", "Runic Alloy"),
    ("Liga Prismática", "Prismatic Alloy"),
    ("Liga Soberana", "Sovereign Alloy"),
    ("Fluxo Taumatúrgico", "Thaumaturgic Flux"),
    ("Fluxo Perfeito", "Perfect Flux"),
    ("Fluxo do Vazio", "Void Flux"),
];

/// Stackable names a Verisium pillar can offer. Live poe.ninja
/// names are matched too; this static list covers rewards ninja
/// does not price (Boons, Sagas, Crests) and names whose ninja
/// row may be missing, so recognition never depends on the
/// price source being complete.
/// Kalguuran gems from Verisium Remnants plus the Expedition
/// lineage supports: specific skill/support ITEMS, not currency
/// (Leonardo). Category is the official trade gem category.
pub const PILLAR_GEMS: &[(&str, &str)] = &[
    // Kalguuran skills.
    ("Animus Exchange", "gem.activegem"), ("Animus Splinters", "gem.metagem"),
    ("Bitter Dead", "gem.activegem"), ("Conductive Runes", "gem.activegem"),
    ("Detonate Living", "gem.activegem"), ("Eternal March", "gem.activegem"),
    ("Fragments of the Past", "gem.activegem"), ("Frostflame Nova", "gem.activegem"),
    ("Grim Pillars", "gem.activegem"), ("Hollow Shell", "gem.activegem"),
    ("Powered by Verisium", "gem.activegem"), ("Rain of Blades", "gem.activegem"),
    ("Repulsion", "gem.activegem"), ("Runic Reprieve", "gem.activegem"),
    ("Skyfall", "gem.activegem"), ("Triskelion Cascade", "gem.activegem"),
    ("Voltaic Barrier", "gem.activegem"), ("Wardbound Minions", "gem.activegem"),
    // Kalguuran persistent buffs (spirit gems).
    ("Explosive Transmutation", "gem.activegem"), ("Leylines", "gem.activegem"),
    ("Remnants of Kalguur", "gem.activegem"),
    ("Verisium Manifestations", "gem.activegem"),
    // Kalguuran supports.
    ("Concussive Runes", "gem.supportgem"), ("Fist of Kalguur", "gem.supportgem"),
    ("Healing Runes", "gem.supportgem"), ("Runeforged Blades", "gem.supportgem"),
    ("Runic Extraction", "gem.supportgem"), ("Runic Infusion", "gem.supportgem"),
    ("Scouring Flame", "gem.supportgem"),
    // Expedition lineage supports.
    ("Olroth's Conviction", "gem.supportgem"), ("Olroth's Hubris", "gem.supportgem"),
    ("Uhtred's Augury", "gem.supportgem"), ("Uhtred's Constellation", "gem.supportgem"),
    ("Uhtred's Exodus", "gem.supportgem"), ("Uhtred's Omen", "gem.supportgem"),
    ("Uhtred's Rite", "gem.supportgem"), ("Styrn's Anthem", "gem.supportgem"),
];

pub const PILLAR_NAMES: &[&str] = &[
    // Currency orbs, every tier the pillar can stack.
    "Mirror of Kalandra", "Divine Orb", "Exalted Orb",
    "Greater Exalted Orb", "Perfect Exalted Orb", "Chaos Orb",
    "Greater Chaos Orb", "Perfect Chaos Orb", "Regal Orb",
    "Greater Regal Orb", "Perfect Regal Orb", "Vaal Orb",
    "Orb of Alchemy", "Orb of Annulment", "Orb of Augmentation",
    "Greater Orb of Augmentation", "Perfect Orb of Augmentation",
    "Orb of Transmutation", "Greater Orb of Transmutation",
    "Perfect Orb of Transmutation", "Orb of Chance",
    "Lesser Jeweller's Orb", "Jeweller's Orb",
    "Greater Jeweller's Orb",
    "Perfect Jeweller's Orb", "Gemcutter's Prism",
    "Glassblower's Bauble", "Artificer's Orb", "Armourer's Scrap",
    "Blacksmith's Whetstone", "Arcanist's Etcher",
    "Fracturing Orb", "Hinekora's Lock",
    // Expedition core.
    "Verisium", "Exceptional Verisium", "Liquid Verisium",
    "Expedition Logbook", "Expedition Tablet",
    "Shattered Triskelion", "The Triskelion Reforged",
    "Aldur's Saga", "Medved's Saga", "Olroth's Saga", "Uhtred's Saga",
    "Vorana's Saga", "Medved's Crest of the Circle",
    "Vorana's Crest of the Scythe", "Uhtred's Crest of the Chalice",
    "Olroth's Crest of the Sun",
    // Starlit Ore, every tier.
    "Starlit Ore", "Venerable Starlit Ore", "Revered Starlit Ore",
    "Veridical Starlit Ore", "Warding Starlit Ore",
    // Permanent Boons: unpriced, always worth taking once.
    "Olroth's Boon", "Uhtred's Boon", "Vorana's Boon",
    "Medved's Boon",
    // Kalguuran runes: the expensive ones Leonardo named.
    "Aldur's Legacy", "Astrid's Creativity", "Serle's Triumph",
    "Cadigan's Epiphany", "Vorana's Carnage", "Katla's Gloom",
    "Kolr's Hunt", "Thrud's Might", "Medved's Tending",
    "Uhtred's Sidereus", "Betrayal of Aldur", "Breath of Aldur",
    "Passion of Aldur", "Ire of Aldur",
    "Lesser Ward Rune", "Ward Rune", "Greater Ward Rune",
    "Lesser Charging Rune", "Charging Rune", "Greater Charging Rune",
    "Masterwork Rune",
    // Every named rune in Leonardo's Expedition screenshots.
    "Rune of Renown", "Rune of Accumulation", "Rune of Foundations",
    "Rune of the Prism", "Rune of the Blossom", "Rune of Consistency",
    "Rune of Reach", "Rune of Vital Flame", "Rune of Confrontation",
    "Ancient Rune of Extraction", "Ancient Rune of Blades",
    "Ancient Rune of Mechanism",
    "Warding Rune of Reinforcement", "Warding Rune of Protection",
    "Warding Rune of Disintegration", "Warding Rune of Desperation",
    "Warding Rune of Symbiosis", "Warding Rune of Courage",
    "Warding Rune of Stability", "Warding Rune of Glancing",
    "Warding Rune of Heart", "Warding Rune of Nourishment",
    "Warding Rune of Annihilation", "Warding Rune of Armature",
    "Warding Rune of Obsession", "Warding Rune of Equinox",
    "Warding Rune of Salvaging", "Warding Rune of Bodyguards",
    "Warding Rune of Hollowing",
    "Emergent Vigour", "Emergent Possibility", "Emergent Protection",
    "Emergent Instinct",
    // Fluxes.
    "Perfect Flux", "Void Flux", "Chilling Flux", "Blazing Flux",
    "Crackling Flux", "Thaumaturgic Flux",
    // Alloys.
    "Runic Alloy", "Adaptive Alloy", "Protective Alloy",
    "Expansive Alloy", "Swift Alloy", "Cyclonic Alloy",
    "Prismatic Alloy", "Mystic Alloy", "Celestial Alloy",
    "Transcendent Alloy", "The Runebinder's Alloy",
    "The Runefather's Alloy", "Sovereign Alloy",
    // Uncut gems: generic names recognize the row, the level
    // in the OCR line picks the priced variant below.
    "Uncut Skill Gem", "Uncut Spirit Gem", "Uncut Support Gem",
    // Other runeshape outcomes with no stackable rate row.
    "Verisium Pile", "Random Currency", "Krillson's Bay Key",
    "Unique Boots", "Unique Gloves", "Unique Helmet",
    "Unique Body Armour", "Unique Shield", "Unique Ring",
    "Unique Belt", "Unique Amulet", "Unique Jewellery",
    "Unique Wand", "Unique Two Hand Mace", "Unique Talisman",
    "Unique Staff", "Unique Spear", "Unique Sceptre",
    "Unique Quiver", "Unique Quarterstaff",
    "Unique One Hand Mace", "Unique Focus", "Unique Crossbow",
    "Unique Bow", "Rare Unique Item", "Very Rare Unique Item",
];

/// Uncut gem choice with its level: "Uncut Spirit Gem
/// (Level 19)", "Level 19 Uncut Spirit Gem" and "19 Uncut
/// Support Gem" all price the level variant poe.ninja lists
/// as uncut-spirit-gem-19. The level is never the quantity:
/// "(Level 19)" must not read as a stack of 19.
/// Byte index of the level word, English or Portuguese
/// ("Level 19", "Nível 19", OCR often drops the accent).
fn find_level_word(lower: &str) -> Option<usize> {
    lower.find("level")
        .or_else(|| lower.find("nível"))
        .or_else(|| lower.find("nivel"))
}


/// Remove only the level phrase ("Level 19", "Nível 19") from
/// a lowercased line, preserving the rest. The old removal
/// took every following alphanumeric character, so a leading
/// "Level 20 Uncut Skill Gem" lost the whole name.
fn strip_level_phrase(lower: &str) -> String {
    let Some(pos) = find_level_word(lower) else {
        return lower.to_string();
    };
    let rest = &lower[pos..];
    let word_len = ["level", "nível", "nivel"].iter()
        .find(|w| rest.starts_with(**w)).map(|w| w.len())
        .unwrap_or(5);
    let after_word = &rest[word_len..];
    let skipped = after_word.len()
        - after_word.trim_start_matches(|c: char| !c.is_ascii_digit()).len();
    let digits = after_word[skipped..].chars()
        .take_while(|c| c.is_ascii_digit()).count();
    let end = pos + word_len + skipped + digits;
    format!("{} {}", &lower[..pos], &lower[end..])
}

pub fn parse_uncut_reward(line: &str, rates: &[NamedRate])
    -> Option<PillarReward> {
    let norm = normalize_ocr(line);
    let kind = ["spirit", "skill", "support"].iter()
        .find(|k| norm.contains(&format!("uncut{k}gem")))
        .copied()
        .or_else(|| {
            // Portuguese client: "Gema de Habilidade Bruta
            // (Nível 19)", Espírito and Suporte likewise.
            if !norm.contains("gema") { return None; }
            if norm.contains("espirito") { Some("spirit") }
            else if norm.contains("suporte") { Some("support") }
            else if norm.contains("habilidade") { Some("skill") }
            else { None }
        })?;
    let lower = line.to_lowercase();
    // Explicit level first, then a bare number that is not a
    // stack count (no x beside it) inside the gem level range.
    let mut level: Option<u32> = None;
    if let Some(pos) = find_level_word(&lower) {
        let digits: String = lower[pos + 5..].chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit()).collect();
        level = digits.parse().ok();
    }
    if level.is_none() {
        for token in lower.split(|c: char| !c.is_ascii_digit() && c != 'x') {
            if token.contains('x') || token.is_empty() { continue; }
            if let Ok(n) = token.parse::<u32>() {
                if (1..=20).contains(&n) { level = Some(n); break; }
            }
        }
    }
    // Quantity from the line with the level phrase removed.
    let qty_line = strip_level_phrase(&lower);
    // Row shape only: a sentence mentioning an uncut gem
    // elsewhere on screen is not a reward row.
    let row_norm = reward_line_name_norm(&qty_line);
    let row_ok = ["uncutskillgem", "uncutspiritgem", "uncutsupportgem"]
        .contains(&row_norm.as_str())
        || (row_norm.contains("gema") && row_norm.contains("bruta")
            && row_norm.len() <= 28);
    if !row_ok { return None; }
    let quantity = parse_quantity(&qty_line);
    let kind_label = match kind {
        "spirit" => "Spirit", "skill" => "Skill", _ => "Support",
    };
    let (name, id) = match level {
        Some(l) => (format!("Uncut {kind_label} Gem (Level {l})"),
                    format!("uncut-{kind}-gem-{l}")),
        None => (format!("Uncut {kind_label} Gem"),
                 format!("uncut-{kind}-gem")),
    };
    let unit_divine = rates.iter()
        .find(|r| r.id == id || r.name == name)
        .map(|r| r.divine).filter(|v| *v > 0.0);
    Some(PillarReward { name, id, quantity, unit_divine, gem_category: None, gem_level: None, unit_display: None, ambiguous: false, quantity_known: true, line_index: None, screen_y: None, screen_x: None })
}

/// Thaumaturgic Flux prices by level like uncut gems:
/// "Thaumaturgic Flux (Level 20)" is its own exchange item,
/// id thaumaturgic-flux-20, and the level is never quantity.
/// OCR often wraps "(Level 20)" onto the next line; the caller
/// joins that before matching.
pub fn parse_flux_reward(line: &str, rates: &[NamedRate])
    -> Option<PillarReward> {
    let norm = normalize_ocr(line);
    if !norm.contains("thaumaturgicflux")
        && !norm.contains("fluxotaumaturgico") { return None; }
    let lower = line.to_lowercase();
    let mut level: Option<u32> = None;
    if let Some(pos) = find_level_word(&lower) {
        let digits: String = lower[pos + 5..].chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit()).collect();
        level = digits.parse().ok().filter(|l| (5..=20).contains(l));
    }
    let qty_line = strip_level_phrase(&lower);
    let row_norm = reward_line_name_norm(&qty_line);
    if row_norm != "thaumaturgicflux" && row_norm != "fluxotaumaturgico" {
        return None;
    }
    let quantity = parse_quantity(&qty_line);
    let (name, id) = match level {
        Some(l) => (format!("Thaumaturgic Flux (Level {l})"),
                    format!("thaumaturgic-flux-{l}")),
        None => ("Thaumaturgic Flux".to_string(),
                 "thaumaturgic-flux".to_string()),
    };
    let unit_divine = rates.iter()
        .find(|r| r.id == id || r.name == name)
        .map(|r| r.divine).filter(|v| *v > 0.0);
    Some(PillarReward { name, id, quantity, unit_divine, gem_category: None, gem_level: None, unit_display: None, ambiguous: false, quantity_known: true, line_index: None, screen_y: None, screen_x: None })
}

/// Kalguuran / lineage gem choice: exact gem name in the OCR
/// line, optional "(Level N)" that is the gem level, never the
/// quantity. Priced from live lineage rates when present, else
/// by exact-name instant trade listings in the caller.
pub fn parse_gem_reward(line: &str, rates: &[NamedRate])
    -> Option<PillarReward> {
    let norm = normalize_ocr(line);
    let (base_name, category) = PILLAR_GEMS.iter()
        .filter(|(name, _)| norm.contains(&normalize_ocr(name)))
        .max_by_key(|(name, _)| normalize_ocr(name).len())?;
    let lower = line.to_lowercase();
    let mut level: Option<u32> = None;
    if let Some(pos) = find_level_word(&lower) {
        let digits: String = lower[pos + 5..].chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit()).collect();
        level = digits.parse().ok().filter(|l| (1..=20).contains(l));
    }
    let qty_line = strip_level_phrase(&lower);
    if reward_line_name_norm(&qty_line) != normalize_ocr(base_name) {
        return None;
    }
    let quantity = parse_quantity(&qty_line);
    let slug = name_slug(base_name);
    let (name, id) = match level {
        Some(l) => (format!("{base_name} (Level {l})"), format!("{slug}-{l}")),
        None => (base_name.to_string(), slug.clone()),
    };
    // Lineage rates carry the base name; a levelled skill gem
    // must not take a level-less rate, trade fallback prices it.
    let unit_divine = if level.is_none() {
        rates.iter().find(|r| r.id == slug || r.name == *base_name)
            .map(|r| r.divine).filter(|v| *v > 0.0)
    } else { None };
    Some(PillarReward { name, id, quantity, unit_divine,
        gem_category: Some(category.to_string()), gem_level: level,
        unit_display: None, ambiguous: false, quantity_known: true,
        line_index: None, screen_y: None, screen_x: None })
}

/// Quantity written beside a reward name: "10x Divine Orb",
/// "Divine Orb x10", "Divine Orb (10)", "10 Divine Orb".
/// Defaults to 1; absurd counts are OCR noise, not stacks.
pub fn parse_quantity(line: &str) -> u32 {
    let lower = line.to_lowercase();
    let digits: Vec<(usize, u32)> = {
        let mut out = Vec::new();
        let bytes = lower.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_digit() {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
                if let Ok(n) = lower[start..i].parse::<u32>() {
                    out.push((start, n));
                }
            } else { i += 1; }
        }
        out
    };
    for (pos, n) in &digits {
        if !(1..=1000).contains(n) { continue; }
        let before: String = lower[..*pos].chars().rev()
            .take_while(|c| c.is_whitespace() || *c == '(' || *c == 'x')
            .collect();
        let after: String = lower[pos + n.to_string().len()..].chars()
            .take_while(|c| c.is_whitespace() || *c == ')' || *c == 'x')
            .collect();
        // An x on either side, or parentheses, marks a stack.
        if before.contains('x') || after.contains('x')
            || (before.contains('(') && after.contains(')')) {
            return *n;
        }
    }
    // Leading count directly before the name: "10 Divine Orb".
    let trimmed = lower.trim_start();
    if let Some((first, _)) = trimmed.split_once(char::is_whitespace) {
        if let Ok(n) = first.parse::<u32>() {
            if (2..=1000).contains(&n) { return n; }
        }
    }
    1
}

/// Quantity with honesty: a stack marker with no readable
/// count ("x Divine Orb", "?x Divine Orb", "Divine Orb x")
/// returns None, so the row stays unpriced instead of
/// inventing a stack of 1. No marker at all is a single.
pub fn parse_quantity_known(line: &str) -> Option<u32> {
    let lower = line.to_lowercase();
    let has_digit = lower.chars().any(|c| c.is_ascii_digit());
    let marker = lower.split(|c: char| !c.is_alphanumeric())
        .any(|t| t == "x" || t == "?x")
        || lower.trim_start().starts_with('?')
        || lower.contains("?x");
    if marker && !has_digit { return None; }
    // "x" glued to a word with no count anywhere near it.
    if lower.contains(" x ") && !has_digit { return None; }
    Some(parse_quantity(line))
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() { return b.len(); }
    if b.is_empty() { return a.len(); }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}


/// Live poe.ninja names are a price source, never proof that
/// a name can be a Verisium reward. The named-rate pool spans
/// every economy type (Fragments, Delirium, Ritual, Breach,
/// Abyss, Essences), and full-screen OCR sees chat, ground
/// loot, map text and tooltips beside the pillar. Leonardo
/// 2026-12-28: Simulacrum, a Delirium fragment priced at
/// 9.8 Divine, appeared as BEST VISIBLE on a pillar with no
/// Simulacrum. Only reward families may enter recognition;
/// everything else in the pool prices nothing here.
pub fn is_pillar_reward_name(name: &str) -> bool {
    if PILLAR_NAMES.contains(&name)
        || PILLAR_GEMS.iter().any(|(n, _)| *n == name)
        || PILLAR_NAMES_PT.iter().any(|(pt, en)| *pt == name || *en == name) {
        return true;
    }
    // Rune families the static list cannot enumerate: generic
    // augment runes, Ancient and named runes, Warding runes,
    // and boss runes ("Farrul's Rune of Grace").
    if name.starts_with("Ancient Rune of ")
        || name.starts_with("Rune of ")
        || name.starts_with("Warding Rune of ")
        || name.contains("'s Rune of ")
        || name.contains("\u{2019}s Rune of ") {
        return true;
    }
    if let Some(base) = name.strip_suffix(" Rune") {
        let base = base.strip_prefix("Lesser ")
            .or_else(|| base.strip_prefix("Greater "))
            .unwrap_or(base);
        if matches!(base, "Vision" | "Glacial" | "Adept" | "Iron"
            | "Desert" | "Resolve" | "Body" | "Rebirth" | "Storm"
            | "Mind" | "Inspiration" | "Robust" | "Stone" | "Ward"
            | "Charging") {
            return true;
        }
    }
    // Family suffixes for rewards a patch may add before the
    // static list catches up. No fragment, splinter, essence,
    // omen, catalyst or reliquary family is a pillar reward.
    name.ends_with(" Alloy") || name.ends_with(" Saga")
        || name.ends_with("'s Boon") || name.ends_with(" Flux")
        || name.contains(" Crest of ")
        || name.ends_with(" Starlit Ore")
        || (name.starts_with("Uncut ") && name.contains(" Gem"))
        || name.starts_with("Emergent ")
}

/// Reward row shape: the OCR line is the name plus an optional
/// stack marker, nothing else. A sentence elsewhere on screen
/// that merely mentions a reward name is not a reward row.
/// Returns the normalized name part with quantity tokens
/// ("6x", "x6", "(6)", a bare leading count) removed.
fn reward_line_name_norm(line: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    for token in line.split(|c: char| !c.is_alphanumeric() && c != '\'') {
        let t = token.trim_matches('\'').to_lowercase();
        if t.is_empty() || t == "x" { continue; }
        let digits = t.trim_start_matches('x').trim_end_matches('x');
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        kept.push(t);
    }
    normalize_ocr(&kept.join(" "))
}

/// Match OCR text against live rates plus the static pillar
/// names. Longest name wins per line, so "Greater Exalted Orb"
/// never also counts as "Exalted Orb". A name split across OCR
/// lines still matches in the joined text. One fuzzy pass per
/// unmatched line tolerates a misread letter or two. Result is
/// sorted by total Divine value, best first, unpriced last.
pub fn match_rewards(ocr_text: &str, rates: &[NamedRate]) -> Vec<PillarReward> {
    let lines: Vec<OcrLine> = ocr_text.lines()
        .map(OcrLine::text_only).collect();
    match_rewards_positioned(&lines, rates)
}

/// Same match with OCR line positions: screen_y is the line
/// center as a fraction of capture height, carried onto the
/// reward so the UI marks where the priced line sits.
pub fn match_rewards_positioned(lines_in: &[OcrLine],
                                rates: &[NamedRate]) -> Vec<PillarReward> {
    // Candidate pool: live reward-family names first (they
    // carry the price), then static names ninja may not list.
    // Non-reward economy names never recognize, however exact
    // the OCR text elsewhere on screen is.
    let mut candidates: Vec<(String, String, Option<f64>)> = Vec::new();
    for r in rates.iter().take(4096) {
        if r.divine > 0.0 && is_pillar_reward_name(&r.name) {
            candidates.push((r.name.clone(), r.id.clone(), Some(r.divine)));
        }
    }
    for name in PILLAR_NAMES {
        let slug = name_slug(name);
        let priced = rates.iter().find(|r| {
            r.id == slug || name_slug(&r.name) == slug
        }).map(|r| r.divine).filter(|v| *v > 0.0);
        let id = match slug.as_str() {
            "divine-orb" => "divine".to_string(),
            "exalted-orb" => "exalted".to_string(),
            "chaos-orb" => "chaos".to_string(),
            "mirror-of-kalandra" => "mirror".to_string(),
            "vaal-orb" => "vaal".to_string(),
            _ => slug,
        };
        candidates.push((name.to_string(), id, priced));
    }
    // Portuguese aliases point at the canonical English row,
    // priced from the same live rate.
    for (pt, en) in PILLAR_NAMES_PT {
        if let Some(c) = candidates.iter()
            .find(|c| c.0 == *en).cloned() {
            candidates.push((pt.to_string(), c.1, c.2));
        }
    }
    // Divine is the unit itself even if the rate row is absent.
    for c in candidates.iter_mut() {
        if c.0 == "Divine Orb" && c.2.is_none() { c.2 = Some(1.0); }
    }
    candidates.sort_by_key(|c| std::cmp::Reverse(normalize_ocr(&c.0).len()));
    candidates.dedup_by(|a, b| normalize_ocr(&a.0) == normalize_ocr(&b.0));

    let mut found: Vec<PillarReward> = Vec::new();
    let push = |found: &mut Vec<PillarReward>, cand_in: &(String, String, Option<f64>), qty: u32| {
        // Portuguese alias displays and dedups as its English
        // canonical name.
        let canonical = PILLAR_NAMES_PT.iter()
            .find(|(pt, _)| *pt == cand_in.0)
            .map(|(_, en)| en.to_string());
        let cand_owned;
        let cand = match &canonical {
            Some(en) => {
                cand_owned = (en.clone(), cand_in.1.clone(), cand_in.2);
                &cand_owned
            }
            None => cand_in,
        };
        if let Some(existing) = found.iter_mut()
            .find(|r| normalize_ocr(&r.name) == normalize_ocr(&cand.0)) {
            existing.quantity = existing.quantity.max(qty);
            if existing.unit_divine.is_none() { existing.unit_divine = cand.2; }
        } else {
            found.push(PillarReward {
                name: cand.0.clone(), id: cand.1.clone(),
                quantity: qty, unit_divine: cand.2,
                gem_category: None, gem_level: None, unit_display: None,
                ambiguous: false, quantity_known: true,
                line_index: None, screen_y: None, screen_x: None,
            });
        }
    };

    // Panel chrome is not a reward: "Verisium Remnant" in the
    // header must never count as a Verisium stack choice.
    let is_chrome = |line: &str| {
        let l = line.to_lowercase();
        // "pillar" alone is panel chrome, but Grim Pillars is
        // a Kalguuran skill gem reward, never chrome.
        l.contains("verisium remnant") || l.contains("verisium pillar")
            || l.trim() == "pillar"
            || l.contains("choose") || l.contains("reward")
            || l.contains("escolha") || l.contains("recompensa")
            || l.contains("remanescente")
    };
    // OCR wraps "(Level 20)" under Thaumaturgic Flux / uncut
    // gems: join a bare level line onto the previous line so
    // the level prices the variant and never reads as quantity.
    // Panel anchoring: capture is the full game window, so
    // loot labels, chat and tooltips share the OCR text with
    // the pillar rows. Leonardo 2026-12-28: pillar held
    // Vorana's Saga x1 and Greater Exalted x3, panel showed
    // Greater Exalted x3 and Greater Augmentation x1, text
    // read somewhere off the pillar in exact row shape.
    // When the panel header anchor carries a position, only
    // lines in the panel column below it may recognize.
    // No anchor position, no filter: never lose every row
    // because the header OCR failed.
    let bounds = expedition_panel_bounds(lines_in);
    let in_panel = |line: &OcrLine| -> bool {
        match bounds {
            Some((left, top, right, bottom)) => {
                // A positioned panel is proof of where rows may
                // live. A line with no valid rectangle cannot
                // borrow that proof, and a row below the panel
                // in the same column is loot or tooltip text.
                let Some((x, y, w, _h)) = line.valid_rect() else {
                    return false;
                };
                x >= left && x + w <= right && y >= top && y <= bottom
            }
            // Header and subtitle both malformed or unpositioned:
            // keep the read and let the row-cluster pass below
            // drop isolated off-panel rows. Never empty a panel
            // only because its chrome OCR failed.
            None => true,
        }
    };
    let mut lines: Vec<OcrLine> = Vec::new();
    for line_in in lines_in.iter().take(128) {
        if !in_panel(line_in) { continue; }
        let raw_in = &line_in.text;
        let raw_owned = raw_in.chars().take(512).collect::<String>();
        let raw = &raw_owned;
        let t = raw.trim().to_lowercase();
        let bare = t.trim_matches(|c| c == '(' || c == ')');
        let bare_level = bare.strip_prefix("level")
            .or_else(|| bare.strip_prefix("nível"))
            .or_else(|| bare.strip_prefix("nivel"))
            .map(|rest| rest.trim().chars().all(|c| c.is_ascii_digit())
                && rest.trim().chars().any(|c| c.is_ascii_digit()))
            .unwrap_or(false);
        if bare_level {
            if let Some(prev) = lines.last_mut() {
                prev.text.push(' '); prev.text.push_str(raw.trim()); continue;
            }
        }
        let mut kept = line_in.clone();
        kept.text = raw.to_string();
        lines.push(kept);
    }
    for (line_idx, ocr_line) in lines.iter().enumerate() {
        let line = ocr_line.text.as_str();
        let line_y = &ocr_line.y;
        let line_x = &ocr_line.x;
        if is_chrome(line) { continue; }
        let norm_line = normalize_ocr(line);
        if norm_line.len() < 4 { continue; }
        // Uncut gems price by level, never as a generic row
        // and never with the level counted as quantity.
        if let Some(reward) = parse_uncut_reward(line, rates)
            .or_else(|| parse_flux_reward(line, rates))
            .or_else(|| parse_gem_reward(line, rates)) {
            let mut reward = reward;
            reward.line_index = Some(line_idx);
            reward.screen_y = *line_y;
            reward.screen_x = *line_x;
            if parse_quantity_known(line).is_none() {
                reward.quantity_known = false;
            }
            if let Some(existing) = found.iter_mut()
                .find(|r| r.id == reward.id) {
                existing.quantity = existing.quantity.max(reward.quantity);
                if existing.unit_divine.is_none() {
                    existing.unit_divine = reward.unit_divine;
                }
            } else { found.push(reward); }
            continue;
        }
        let qty_known = parse_quantity_known(line);
        let qty = qty_known.unwrap_or(1);
        let line_name_norm = reward_line_name_norm(line);
        // Exact row, or exact name with at most three stray
        // OCR glyph characters around it (icon noise glued
        // to the row). A sentence still never matches: its
        // extra text is far longer than three characters.
        if let Some(cand) = candidates.iter()
            .find(|c| {
                let norm_name = normalize_ocr(&c.0);
                line_name_norm == norm_name
                    || (norm_name.len() >= 8
                        && line_name_norm.len() <= norm_name.len() + 3
                        && line_name_norm.contains(&norm_name))
            }) {
            let cand = cand.clone();
            push(&mut found, &cand, qty);
            if let Some(r) = found.iter_mut().rev().find(|r| {
                normalize_ocr(&r.name) == normalize_ocr(&cand.0)
                    || PILLAR_NAMES_PT.iter().any(|(pt, en)| {
                        *pt == cand.0 && normalize_ocr(&r.name) == normalize_ocr(en)
                    })
            }) {
                if r.line_index.is_none() {
                    r.line_index = Some(line_idx);
                    r.screen_y = *line_y;
                    r.screen_x = *line_x;
                }
                if qty_known.is_none() { r.quantity_known = false; }
            }
            continue;
        }
        // Fuzzy: OCR misread a letter. Only whole-line shapes of
        // similar length, tight distance. A tie between two
        // different names never decides: the row shows with
        // no price instead of a guessed name (Leonardo).
        let mut scored: Vec<(usize, usize)> = candidates.iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let norm_name = normalize_ocr(&c.0);
                if norm_name.len() < 8
                    || line_name_norm.len().abs_diff(norm_name.len()) > 3 {
                    return None;
                }
                let dist = levenshtein(&line_name_norm, &norm_name);
                // Tight base distance, plus two-edit tolerance
                // for short names whose head and tail read
                // clean ("Vorana's Saga" with a misread middle
                // was lost entirely, Leonardo 2026-12-28).
                // A wrapped first line alone ("Greater
                // Exalted") shares no tail with the full name
                // and still never matches by itself.
                let base = (norm_name.len() / 10).max(1);
                let head_tail = line_name_norm.len() >= 8
                    && norm_name.len() >= 8
                    && line_name_norm[..3] == norm_name[..3]
                    && line_name_norm[line_name_norm.len() - 4..]
                        == norm_name[norm_name.len() - 4..];
                if dist <= base || (dist == 2 && head_tail) {
                    Some((dist, i))
                } else { None }
            }).collect();
        scored.sort();
        if let Some(&(best_dist, best_idx)) = scored.first() {
            let best_norm = normalize_ocr(&candidates[best_idx].0);
            let tied = scored.iter().skip(1).any(|&(dist, i)| {
                dist == best_dist
                    && normalize_ocr(&candidates[i].0) != best_norm
                    // PT alias of the same canonical is not a tie.
                    && !PILLAR_NAMES_PT.iter().any(|(pt, en)| {
                        (*pt == candidates[i].0 && normalize_ocr(en) == best_norm)
                            || (*pt == candidates[best_idx].0
                                && normalize_ocr(en) == normalize_ocr(&candidates[i].0))
                    })
            });
            if tied {
                let label = line.trim().trim_matches(|c| c == '|' || c == '-')
                    .trim().to_string();
                if !found.iter().any(|r| r.ambiguous && r.name == label) {
                    found.push(PillarReward {
                        name: label.clone(),
                        id: format!("ambiguous-{}", name_slug(&label)),
                        quantity: qty, unit_divine: None,
                        gem_category: None, gem_level: None,
                        unit_display: None, ambiguous: true,
                        quantity_known: qty_known.is_some(),
                        line_index: Some(line_idx), screen_y: *line_y, screen_x: *line_x,
                    });
                }
            } else {
                let cand = candidates[best_idx].clone();
                push(&mut found, &cand, qty);
                if let Some(r) = found.iter_mut().rev()
                    .find(|r| normalize_ocr(&r.name) == best_norm
                        || PILLAR_NAMES_PT.iter().any(|(pt, en)| {
                            *pt == cand.0
                                && normalize_ocr(&r.name) == normalize_ocr(en)
                        })) {
                    if r.line_index.is_none() {
                        r.line_index = Some(line_idx);
                        r.screen_y = *line_y;
                        r.screen_x = *line_x;
                    }
                    if qty_known.is_none() { r.quantity_known = false; }
                }
            }
        }
    }
    // Name wrapped across two OCR lines: adjacent-line pass
    // for anything still missing, quantity from either line.
    // Joining the whole screen let distant unrelated text
    // assemble a reward name that was never a row.
    for (pair_idx, pair) in lines.windows(2).enumerate() {
        let a = &pair[0].text;
        let a_y = &pair[0].y;
        let a_x = &pair[0].x;
        let b = &pair[1].text;
        if is_chrome(a) || is_chrome(b) { continue; }
        let joined = format!("{}{}", reward_line_name_norm(a),
            reward_line_name_norm(b));
        if joined.len() < 8 { continue; }
        let Some(cand) = candidates.iter()
            .find(|c| joined == normalize_ocr(&c.0)) else { continue };
        let cand = cand.clone();
        let qty = parse_quantity(a).max(parse_quantity(b));
        push(&mut found, &cand, qty);
        if let Some(r) = found.iter_mut().rev().find(|r| {
            normalize_ocr(&r.name) == normalize_ocr(&cand.0)
                || PILLAR_NAMES_PT.iter().any(|(pt, en)| {
                    *pt == cand.0 && normalize_ocr(&r.name) == normalize_ocr(en)
                })
        }) {
            if r.line_index.is_none() {
                r.line_index = Some(pair_idx);
                r.screen_y = *a_y;
                r.screen_x = *a_x;
            }
            if parse_quantity_known(a).is_none()
                && parse_quantity_known(b).is_none() {
                r.quantity_known = false;
            }
        }
    }

    if bounds.is_none() && found.len() >= 3 {
        // No positioned chrome: panel rows still form one OCR
        // sequence and, when positions exist, one left-aligned
        // column with row-sized vertical gaps. Leonardo's
        // 2026-12-28 read had Vorana line 1, Greater Exalted
        // line 2 and false Greater Augmentation line 7, all
        // positions zero. Keep the first dense row cluster and
        // drop a later isolated row instead of pricing text
        // from elsewhere on screen. A cluster covering every
        // row changes nothing.
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by_key(|&i| found[i].line_index.unwrap_or(usize::MAX));
        let mut keep: Vec<bool> = vec![false; found.len()];
        let mut cluster: Vec<usize> = Vec::new();
        for &idx in &order {
            let joins = match cluster.last() {
                None => true,
                Some(&prev) => {
                    let line_gap = found[idx].line_index
                        .zip(found[prev].line_index)
                        .map(|(a, b)| a.saturating_sub(b));
                    let sequence = line_gap.map(|g| g <= 3).unwrap_or(false);
                    let geometry = match (found[idx].screen_x,
                                          found[idx].screen_y,
                                          found[prev].screen_x,
                                          found[prev].screen_y) {
                        (Some(x), Some(y), Some(px), Some(py))
                            if x > 0.0 && y > 0.0 && px > 0.0 && py > 0.0 => {
                            (x - px).abs() <= 0.10
                                && y >= py && y - py <= 0.12
                        }
                        _ => false,
                    };
                    // Valid geometry is stronger than OCR order:
                    // a far column or a drop below the panel
                    // breaks the cluster even on the next line.
                    if found[idx].screen_x.map(|x| x > 0.0).unwrap_or(false)
                        && found[prev].screen_x.map(|x| x > 0.0).unwrap_or(false) {
                        geometry
                    } else {
                        sequence
                    }
                }
            };
            if joins {
                cluster.push(idx);
            } else if cluster.len() >= 2 {
                break;
            } else {
                cluster.clear();
                cluster.push(idx);
            }
        }
        if cluster.len() >= 2 && cluster.len() < found.len() {
            for idx in cluster { keep[idx] = true; }
            let mut i = 0;
            found.retain(|_| { let k = keep[i]; i += 1; k });
        }
    }
    found.truncate(32);
    found.shrink_to_fit();
    sort_rewards(&mut found);
    found
}

/// Best total first, unpriced last. Shared by the first match
/// and the trade-exchange fallback that prices rows poe.ninja
/// does not carry (alloys, Leonardo v0.1.85 screenshot).
pub fn sort_rewards(rewards: &mut [PillarReward]) {
    rewards.sort_by(|a, b| {
        match (a.total_divine(), b.total_divine()) {
            (Some(x), Some(y)) => y.partial_cmp(&x)
                .unwrap_or(std::cmp::Ordering::Equal),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name.cmp(&b.name),
        }
    });
}

/// Live official trade-exchange unit prices (id -> Divine per
/// unit) override poe.ninja and re-rank, but only inside a
/// sanity band around the ninja price. poe.ninja lags the
/// in-game exchange (Prismatic Alloy 9 Exalted there vs 13 in
/// game, Leonardo), so a fulfillable official ratio up to 2x
/// wins; beyond that the exchange answer is denomination
/// noise, minimum 1-Chaos and 1-Divine offers on cheap orbs
/// (Greater Chaos x3 read 1.1 Divine, Greater Regal x3 read
/// 38 Exalted, Leonardo screenshot), and ninja stays. Rows
/// ninja does not price (alloys) take the exchange price as
/// before. Boons stay unpriced.
pub fn apply_exchange_prices(rewards: &mut Vec<PillarReward>,
                             prices: &std::collections::HashMap<String, MarketPrice>) {
    for reward in rewards.iter_mut() {
        if reward.ambiguous || !reward.quantity_known {
            reward.unit_divine = None;
            reward.unit_display = None;
            continue;
        }
        if !reward.is_boon() {
            if let Some(price) = prices.get(&reward.id)
                .filter(|v| v.divine > 0.0) {
                let sane = match reward.unit_divine {
                    Some(base) if base > 0.0 =>
                        price.divine >= 0.5 * base && price.divine <= 2.0 * base,
                    _ => true,
                };
                if sane {
                    reward.unit_divine = Some(price.divine);
                    // Denomination follows the market cluster:
                    // Divine-priced reads Divine, Chaos reads
                    // Chaos (Leonardo 2026-12-25).
                    reward.unit_display =
                        Some((price.amount, price.currency.clone()));
                }
            }
        }
    }
    sort_rewards(rewards);
}


/// Scan stage shown as a pill row (Leonardo approved
/// 2026-12-27): Photo, OCR, Second read, Prices, and Scroll
/// when the list is partial and the player must scroll in
/// game and press Alt+E again. The app never scrolls or
/// clicks in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScanStage {
    #[default] Photo,
    Ocr,
    SecondRead,
    Prices,
    Scroll,
    Done,
}
impl ScanStage {
    pub fn label(self) -> &'static str {
        match self {
            ScanStage::Photo => "Photo",
            ScanStage::Ocr => "OCR",
            ScanStage::SecondRead => "Second read",
            ScanStage::Prices => "Prices",
            ScanStage::Scroll => "Scroll",
            ScanStage::Done => "Done",
        }
    }
    fn order(self) -> usize {
        match self {
            ScanStage::Photo => 0, ScanStage::Ocr => 1,
            ScanStage::SecondRead => 2, ScanStage::Prices => 3,
            ScanStage::Scroll => 4, ScanStage::Done => 5,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillState { Done, Active, Pending }
/// Pill row for the current stage. Scroll pill only appears
/// on a partial list; Done lights every pill.
pub fn stage_pills(stage: ScanStage, partial: bool)
    -> Vec<(&'static str, PillState)> {
    let mut stages = vec![ScanStage::Photo, ScanStage::Ocr,
        ScanStage::SecondRead, ScanStage::Prices];
    if partial || stage == ScanStage::Scroll {
        stages.push(ScanStage::Scroll);
    }
    stages.into_iter().map(|st| {
        let state = if stage == ScanStage::Done
            || st.order() < stage.order() {
            PillState::Done
        } else if st == stage {
            PillState::Active
        } else { PillState::Pending };
        (st.label(), state)
    }).collect()
}

/// Where the reward list scrollbar thumb sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollPosition {
    #[default] Unknown,
    Top,
    Middle,
    Bottom,
    /// No scrollbar found and the list is not suspiciously
    /// full: the whole list fit on screen.
    None,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScrollInfo {
    pub position: ScrollPosition,
    /// True when more rewards may hide below the fold. Erring
    /// toward partial is safe; claiming complete without
    /// proof was the silent Best pick error.
    pub partial: bool,
}
impl ScrollInfo {
    pub fn complete(self) -> bool { !self.partial }
    /// Best label honest about coverage.
    pub fn best_label(self) -> &'static str {
        if self.partial { "BEST VISIBLE" } else { "BEST PICK" }
    }
}

/// Decide partial from scrollbar position and reward count.
/// A full list with no detected bar is still suspect: the
/// detector can miss a thin bar at another scale.
pub fn scroll_info(position: ScrollPosition, reward_count: usize)
    -> ScrollInfo {
    // A single recognized reward is a recognition problem,
    // not a proven partial list: the status line says to
    // open the choices fully, and BEST VISIBLE never rides
    // on one card (Leonardo 2026-12-27 screenshot).
    let partial = reward_count >= 2 && match position {
        ScrollPosition::Bottom | ScrollPosition::None => {
            position == ScrollPosition::None && reward_count >= 10
        }
        ScrollPosition::Top | ScrollPosition::Middle
        | ScrollPosition::Unknown => true,
    };
    ScrollInfo { position, partial }
}

/// Detect a vertical scrollbar thumb in a 32bpp BMP capture
/// (the format our screenshot writes). Heuristic, tuned to
/// err toward partial: a narrow light column segment with a
/// dark track extending beyond it. Returns Unknown when no
/// convincing thumb exists; the caller combines that with
/// reward count, never claiming complete from silence alone
/// on a full list.
pub fn detect_scrollbar_bmp(bytes: &[u8]) -> ScrollPosition {
    // BMP header: data offset, width, height (negative is
    // top-down), bits per pixel.
    if bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return ScrollPosition::Unknown;
    }
    let rd32 = |off: usize| -> i32 {
        i32::from_le_bytes(bytes[off..off + 4].try_into().unwrap())
    };
    let data_off = rd32(10) as usize;
    let width = rd32(18);
    let height_raw = rd32(22);
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().unwrap());
    if bpp != 32 || width < 100 || height_raw == 0 {
        return ScrollPosition::Unknown;
    }
    let height = height_raw.unsigned_abs() as usize;
    let width = width as usize;
    if height < 100 || data_off >= bytes.len() {
        return ScrollPosition::Unknown;
    }
    let top_down = height_raw < 0;
    detect_scrollbar_with(width, height, |x, y| {
        let row = if top_down { y } else { height - 1 - y };
        let i = data_off + (row * width + x) * 4;
        if i + 2 >= bytes.len() { return None; }
        // BGRA bytes.
        Some((bytes[i] as u32 + bytes[i + 1] as u32
            + bytes[i + 2] as u32) / 3)
    })
}
/// Same detection directly on top-down BGRA pixels, so the
/// capture path never rereads the BMP it just wrote.
pub fn detect_scrollbar_pixels(
    width: usize, height: usize, pixels: &[u8],
) -> ScrollPosition {
    if width < 100 || height < 100
        || pixels.len() < width.saturating_mul(height).saturating_mul(4) {
        return ScrollPosition::Unknown;
    }
    detect_scrollbar_with(width, height, |x, y| {
        let i = (y * width + x) * 4;
        Some((pixels[i] as u32 + pixels[i + 1] as u32
            + pixels[i + 2] as u32) / 3)
    })
}
fn detect_scrollbar_with(
    width: usize, height: usize,
    lum: impl Fn(usize, usize) -> Option<u32>,
) -> ScrollPosition {
    // Best thumb candidate: (score, top, bottom, track_top,
    // track_bottom) in one column, width checked by requiring
    // a neighbour column with a similar run.
    let mut best: Option<(usize, usize, usize, usize, usize)> = None;
    let x_start = width / 4;
    for x in (x_start..width.saturating_sub(4)).step_by(2) {
        let mut y = 0usize;
        while y < height {
            let Some(l) = lum(x, y) else { break };
            if !(70..=210).contains(&l) { y += 1; continue; }
            let top = y;
            while y < height {
                match lum(x, y) {
                    Some(l) if (70..=210).contains(&l) => y += 1,
                    _ => break,
                }
            }
            let bottom = y;
            let len = bottom - top;
            if len < 30 || len > height * 7 / 10 { continue; }
            // Neighbour column must share the run, a lone
            // bright pixel column is scene art, not a thumb.
            let mid = (top + bottom) / 2;
            let neighbour = [x + 2, x + 4].iter().any(|nx| {
                lum(*nx, mid).map(|l| (70..=210).contains(&l))
                    .unwrap_or(false)
            });
            if !neighbour { continue; }
            // Dark track extending beyond the thumb.
            let mut track_top = top;
            while track_top > 0 {
                match lum(x, track_top - 1) {
                    Some(l) if l < 50 => track_top -= 1,
                    _ => break,
                }
            }
            let mut track_bottom = bottom;
            while track_bottom < height {
                match lum(x, track_bottom) {
                    Some(l) if l < 50 => track_bottom += 1,
                    _ => break,
                }
            }
            let track_len = track_bottom - track_top;
            if track_len < len + 40 { continue; }
            let score = track_len;
            if best.map(|b| score > b.0).unwrap_or(true) {
                best = Some((score, top, bottom, track_top, track_bottom));
            }
        }
    }
    let Some((_, top, bottom, track_top, track_bottom)) = best else {
        return ScrollPosition::None;
    };
    let above = top - track_top;
    let below = track_bottom - bottom;
    if above <= 12 && below > 40 {
        ScrollPosition::Top
    } else if below <= 12 && above > 40 {
        ScrollPosition::Bottom
    } else if above > 12 && below > 12 {
        ScrollPosition::Middle
    } else {
        ScrollPosition::Unknown
    }
}


/// Whether a fresh read may accumulate onto the previous
/// partial read. Two shared cheap rows are not proof of the
/// same pillar: opening a new pillar at the top with two
/// quality rows in common used to inherit the old pillar's
/// expensive rows. Accumulate only when the player actually
/// scrolled down (Middle or Bottom) with at least two rows
/// in common, or when the new read adds nothing the previous
/// accumulation does not already hold.
pub fn should_merge_scroll(previous: &[PillarReward],
                           new: &[PillarReward],
                           position: ScrollPosition) -> bool {
    if previous.is_empty() || new.is_empty() { return false; }
    let same_row = |a: &PillarReward, b: &PillarReward| {
        if a.ambiguous || b.ambiguous {
            a.ambiguous && b.ambiguous && a.name == b.name
        } else {
            a.id == b.id && a.quantity == b.quantity
        }
    };
    let overlap = new.iter()
        .filter(|n| previous.iter().any(|p| same_row(p, n)))
        .count();
    if overlap < 2 { return false; }
    match position {
        ScrollPosition::Middle | ScrollPosition::Bottom => true,
        _ => overlap == new.len(),
    }
}

/// Merge two reads of the same pillar opening after the
/// player scrolled manually. Same id and quantity dedups,
/// keeping the priced copy; same id with a different
/// quantity stays as two rows, they can be two choices.
/// Ambiguous rows dedup by label. Prices already known are
/// reused, only genuinely new rows need pricing upstream.
pub fn merge_rewards(previous: Vec<PillarReward>,
                     new: Vec<PillarReward>) -> Vec<PillarReward> {
    let mut out = previous;
    for reward in new {
        let existing = out.iter_mut().find(|r| {
            if reward.ambiguous || r.ambiguous {
                r.ambiguous && reward.ambiguous && r.name == reward.name
            } else {
                r.id == reward.id && r.quantity == reward.quantity
            }
        });
        match existing {
            Some(r) => {
                if r.unit_divine.is_none() && reward.unit_divine.is_some() {
                    r.unit_divine = reward.unit_divine;
                    r.unit_display = reward.unit_display.clone();
                }
                if r.screen_y.is_none() { r.screen_y = reward.screen_y; r.screen_x = reward.screen_x; }
                if r.line_index.is_none() {
                    r.line_index = reward.line_index;
                }
                r.quantity_known = r.quantity_known || reward.quantity_known;
            }
            None => out.push(reward),
        }
    }
    out.truncate(48);
    sort_rewards(&mut out);
    out
}

/// Rows in `new` that still need a price fetch because the
/// accumulated list does not already price them.
pub fn unpriced_new_ids(previous: &[PillarReward],
                        new: &[PillarReward]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for reward in new {
        if reward.ambiguous || reward.is_boon() { continue; }
        let known = previous.iter().any(|r| {
            r.id == reward.id && r.quantity == reward.quantity
                && r.unit_divine.is_some()
        });
        if !known && !ids.contains(&reward.id) {
            ids.push(reward.id.clone());
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates() -> Vec<NamedRate> {
        vec![
            NamedRate { name: "Divine Orb".into(), id: "divine".into(), divine: 1.0 },
            NamedRate { name: "Exalted Orb".into(), id: "exalted".into(), divine: 0.0032 },
            NamedRate { name: "Greater Exalted Orb".into(), id: "greater-exalted-orb".into(), divine: 0.05 },
            NamedRate { name: "Aldur's Legacy".into(), id: "aldurs-legacy".into(), divine: 18.0 },
            NamedRate { name: "Perfect Chaos Orb".into(), id: "perfect-chaos-orb".into(), divine: 4.5 },
        ]
    }

    #[test] fn reward_display_never_writes_orb() {
        assert_eq!(reward_display_label("Chaos Orb", 2), "Chaos x2");
        assert_eq!(reward_display_label("Divine Orb", 1), "Divine");
        assert_eq!(reward_display_label("Greater Exalted Orb", 3),
            "Greater Exalted x3");
        assert_eq!(reward_display_label("Orb of Annulment", 1),
            "Annulment");
        assert_eq!(reward_display_label("Greater Orb of Augmentation", 2),
            "Greater Augmentation x2");
        // Non-currency rewards keep their real names.
        assert_eq!(reward_display_label("Aldur's Legacy", 1),
            "Aldur's Legacy");
        assert_eq!(reward_display_label("Masterwork Rune", 2),
            "Masterwork Rune x2");
    }

    #[test] fn inflated_exchange_offers_never_override_ninja() {
        // Leonardo screenshot: Greater Chaos x3 showed 1.1
        // Divine, Greater Exalted x3 0.86, Greater Regal x3
        // 38 Exalted. Exchange minimum-denomination offers
        // (1 Chaos / 1 Divine each) priced cheap orbs many
        // times over poe.ninja. Inside 2x still wins
        // (Prismatic Alloy 9 -> 13 Exalted).
        let rates = vec![
            NamedRate { name: "Greater Chaos Orb".into(), id: "greater-chaos-orb".into(), divine: 0.1176 },
            NamedRate { name: "Greater Exalted Orb".into(), id: "greater-exalted-orb".into(), divine: 0.01686 },
            NamedRate { name: "Greater Regal Orb".into(), id: "greater-regal-orb".into(), divine: 0.007491 },
            NamedRate { name: "Greater Orb of Augmentation".into(), id: "greater-orb-of-augmentation".into(), divine: 0.001398 },
            NamedRate { name: "Prismatic Alloy".into(), id: "prismatic-alloy".into(), divine: 9.0 / 312.0 },
        ];
        let ocr = "Greater Chaos Orb x3\nGreater Exalted Orb x3\nGreater Regal Orb x3\nGreater Orb of Augmentation x3\nPrismatic Alloy";
        let mut rewards = match_rewards(ocr, &rates);
        let prices = std::collections::HashMap::from([
            ("greater-chaos-orb".to_string(), MarketPrice{divine:0.36666,amount:0.36666,currency:"divine".into()}),
            ("greater-exalted-orb".to_string(), MarketPrice{divine:0.28518,amount:0.28518,currency:"divine".into()}),
            ("greater-regal-orb".to_string(), MarketPrice{divine:0.04074,amount:0.04074,currency:"divine".into()}),
            ("greater-orb-of-augmentation".to_string(), MarketPrice{divine:0.04074,amount:0.04074,currency:"divine".into()}),
            ("prismatic-alloy".to_string(), MarketPrice{divine:12.73/312.0,amount:1.0,currency:"chaos".into()}),
        ]);
        apply_exchange_prices(&mut rewards, &prices);
        let total = |n: &str| rewards.iter().find(|r| r.name == n)
            .and_then(|r| r.total_divine()).unwrap();
        assert!((total("Greater Chaos Orb") - 0.3528).abs() < 1e-9);
        assert!((total("Greater Exalted Orb") - 0.05058).abs() < 1e-9);
        assert!((total("Greater Regal Orb") - 0.022473).abs() < 1e-9);
        assert!(total("Greater Orb of Augmentation") < 0.01);
        assert!((total("Prismatic Alloy") * 312.0 - 12.73).abs() < 0.01);
        assert_eq!(rewards[0].name, "Greater Chaos Orb");
    }

    #[test] fn pillar_choices_ranked_best_first() {
        let ocr = "Verisium Remnant\nChoose a reward\n\
                   Aldur's Legacy\nPerfect Chaos Orb\n\
                   Greater Exalted Orb\nExalted Orb";
        let rewards = match_rewards(ocr, &rates());
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Aldur's Legacy", "Perfect Chaos Orb",
                           "Greater Exalted Orb", "Exalted Orb"]);
        assert_eq!(rewards[0].total_divine(), Some(18.0));
    }

    #[test] fn quantity_multiplies_total_and_longest_name_wins() {
        // 20 Divine beats one Aldur's Legacy; Greater Exalted
        // must not double-count as plain Exalted.
        let ocr = "20x Divine Orb\nAldur's Legacy\nGreater Exalted Orb";
        let rewards = match_rewards(ocr, &rates());
        assert_eq!(rewards.len(), 3);
        assert_eq!(rewards[0].name, "Divine Orb");
        assert_eq!(rewards[0].quantity, 20);
        assert_eq!(rewards[0].total_divine(), Some(20.0));
        assert!(!rewards.iter().any(|r| r.name == "Exalted Orb"));
        assert_eq!(parse_quantity("Divine Orb x3"), 3);
        assert_eq!(parse_quantity("Chaos Orb (25)"), 25);
        assert_eq!(parse_quantity("5 Chaos Orb"), 5);
        assert_eq!(parse_quantity("Chaos Orb"), 1);
    }

    #[test] fn ocr_noise_still_matches() {
        // Apostrophe dropped, 0 read for O, one letter misread,
        // name wrapped across lines.
        let ocr = "Aldurs Legacy\nDivine 0rb\nPerfect Chaos 0rb\n\
                   Greater Exalted\nOrb";
        let rewards = match_rewards(ocr, &rates());
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"Aldur's Legacy"), "{names:?}");
        assert!(names.contains(&"Divine Orb"), "{names:?}");
        assert!(names.contains(&"Perfect Chaos Orb"), "{names:?}");
        assert!(names.contains(&"Greater Exalted Orb"), "{names:?}");
    }

    #[test] fn unpriced_boon_shows_last_never_invented() {
        let ocr = "Olroth's Boon\nExalted Orb";
        let rewards = match_rewards(ocr, &rates());
        assert_eq!(rewards.len(), 2);
        assert_eq!(rewards[0].name, "Exalted Orb");
        assert_eq!(rewards[1].name, "Olroth's Boon");
        assert!(rewards[1].is_boon());
        assert_eq!(rewards[1].total_divine(), None);
    }

    #[test] fn panel_header_is_not_a_reward() {
        let ocr = "Verisium Remnant\nChoose your reward\nExalted Orb";
        let rewards = match_rewards(ocr, &rates());
        assert_eq!(rewards.len(), 1);
        assert_eq!(rewards[0].name, "Exalted Orb");
    }

    #[test] fn alloy_priced_by_exchange_fallback_and_reranked() {
        // Leonardo pillar: Cyclonic and Expansive Alloy have no
        // poe.ninja row, so they showed price unavailable.
        let ocr = "Glassblower's Bauble x3\nCyclonic Alloy\nExpansive Alloy";
        let mut rewards = match_rewards(ocr, &rates());
        assert!(rewards.iter().filter(|r| r.name.contains("Alloy"))
            .all(|r| r.unit_divine.is_none()));
        let prices = std::collections::HashMap::from([
            ("cyclonic-alloy".to_string(), MarketPrice{divine:0.04,amount:1.0,currency:"chaos".into()}),
            ("expansive-alloy".to_string(), MarketPrice{divine:2.0,amount:2.0,currency:"divine".into()}),
        ]);
        apply_exchange_prices(&mut rewards, &prices);
        assert_eq!(rewards[0].name, "Expansive Alloy");
        assert_eq!(rewards[0].total_divine(), Some(2.0));
        assert!(rewards.iter().filter(|r| r.name.contains("Alloy"))
            .all(|r| r.unit_divine.is_some()));
    }

    #[test] fn exchange_price_overrides_lagging_ninja_alloy() {
        // Prismatic Alloy: poe.ninja said 9 Exalted while the
        // in-game exchange ratio was 13 (Leonardo). Official
        // fulfillable exchange price must win and re-rank.
        let mut all = rates();
        all.push(NamedRate { name: "Prismatic Alloy".into(),
            id: "prismatic-alloy".into(), divine: 9.0 / 312.0 });
        let mut rewards = match_rewards("Prismatic Alloy\nExalted Orb", &all);
        let prices = std::collections::HashMap::from([
            ("prismatic-alloy".to_string(), MarketPrice{divine:13.0/312.0,amount:1.0,currency:"chaos".into()}),
        ]);
        apply_exchange_prices(&mut rewards, &prices);
        assert_eq!(rewards[0].name, "Prismatic Alloy");
        assert!((rewards[0].total_divine().unwrap() - 13.0 / 312.0).abs() < 1e-9);
    }

    #[test] fn uncut_gems_price_by_level_not_quantity() {
        let mut all = rates();
        all.push(NamedRate { name: "Uncut Spirit Gem (Level 19)".into(),
            id: "uncut-spirit-gem-19".into(), divine: 3.0 });
        all.push(NamedRate { name: "Uncut Skill Gem (Level 20)".into(),
            id: "uncut-skill-gem-20".into(), divine: 1.5 });
        all.push(NamedRate { name: "Uncut Support Gem (Level 5)".into(),
            id: "uncut-support-gem-5".into(), divine: 0.5 });
        let ocr = "Uncut Spirit Gem (Level 19)\n                   Level 20 Uncut Skill Gem\n                   2x Uncut Support Gem (Level 5)";
        let rewards = match_rewards(ocr, &all);
        assert_eq!(rewards.len(), 3, "{rewards:?}");
        assert_eq!(rewards[0].name, "Uncut Spirit Gem (Level 19)");
        assert_eq!(rewards[0].quantity, 1);
        assert_eq!(rewards[0].total_divine(), Some(3.0));
        assert_eq!(rewards[1].name, "Uncut Skill Gem (Level 20)");
        assert_eq!(rewards[2].name, "Uncut Support Gem (Level 5)");
        assert_eq!(rewards[2].quantity, 2);
        assert_eq!(rewards[2].total_divine(), Some(1.0));
    }

    #[test] fn all_expedition_screenshot_items_recognized() {
        // Leonardo screenshots: fluxes, logbook, triskelions,
        // every saga, verisium, crests, alloys, starlit ores
        // and the named Aldur runes all recognize by OCR name,
        // priced live or by exchange fallback, never missing.
        for name in [
            "Blazing Flux", "Chilling Flux", "Crackling Flux",
            "Void Flux", "Perfect Flux", "Expedition Logbook",
            "Shattered Triskelion", "The Triskelion Reforged",
            "Aldur's Saga", "Medved's Saga", "Vorana's Saga",
            "Uhtred's Saga", "Olroth's Saga", "Verisium",
            "Exceptional Verisium", "Liquid Verisium",
            "Medved's Crest of the Circle",
            "Vorana's Crest of the Scythe",
            "Uhtred's Crest of the Chalice",
            "Olroth's Crest of the Sun",
            "Runic Alloy", "Adaptive Alloy", "Protective Alloy",
            "Expansive Alloy", "Swift Alloy", "Cyclonic Alloy",
            "Prismatic Alloy", "Mystic Alloy", "Sovereign Alloy",
            "Celestial Alloy", "Transcendent Alloy",
            "The Runebinder's Alloy", "The Runefather's Alloy",
            "Starlit Ore", "Venerable Starlit Ore",
            "Revered Starlit Ore", "Veridical Starlit Ore",
            "Warding Starlit Ore",
            "Rune of Renown", "Rune of Accumulation",
            "Rune of Foundations", "Rune of the Prism",
            "Rune of the Blossom", "Rune of Consistency",
            "Rune of Reach", "Rune of Vital Flame",
            "Rune of Confrontation", "Ancient Rune of Extraction",
            "Ancient Rune of Blades", "Ancient Rune of Mechanism",
            "Warding Rune of Reinforcement",
            "Warding Rune of Protection",
            "Warding Rune of Disintegration",
            "Warding Rune of Desperation",
            "Warding Rune of Symbiosis", "Warding Rune of Courage",
            "Warding Rune of Stability", "Warding Rune of Glancing",
            "Warding Rune of Heart", "Warding Rune of Nourishment",
            "Warding Rune of Annihilation",
            "Warding Rune of Armature", "Warding Rune of Obsession",
            "Warding Rune of Equinox", "Warding Rune of Salvaging",
            "Warding Rune of Bodyguards", "Warding Rune of Hollowing",
            "Serle's Triumph", "Cadigan's Epiphany",
            "Astrid's Creativity", "Emergent Vigour",
            "Emergent Possibility", "Emergent Protection",
            "Emergent Instinct", "Uhtred's Sidereus", "Kolr's Hunt",
            "Vorana's Carnage", "Thrud's Might", "Medved's Tending",
            "Katla's Gloom", "Aldur's Legacy", "Passion of Aldur",
            "Breath of Aldur", "Ire of Aldur", "Betrayal of Aldur",
        ] {
            let rewards = match_rewards(name, &rates());
            assert_eq!(rewards.len(), 1, "{name}: {rewards:?}");
            assert_eq!(rewards[0].name, name, "{name}");
            assert!(!rewards[0].id.is_empty(), "{name}");
        }
    }

    #[test] fn thaumaturgic_flux_prices_by_level_wrapped_ocr() {
        let mut all = rates();
        all.push(NamedRate { name: "Thaumaturgic Flux (Level 20)".into(),
            id: "thaumaturgic-flux-20".into(), divine: 0.05 });
        // Level wrapped onto its own OCR line, as in game.
        let ocr = "Thaumaturgic Flux\n(Level 20)\nAldur's Saga";
        let rewards = match_rewards(ocr, &all);
        let flux = rewards.iter()
            .find(|r| r.name.contains("Thaumaturgic")).unwrap();
        assert_eq!(flux.name, "Thaumaturgic Flux (Level 20)");
        assert_eq!(flux.id, "thaumaturgic-flux-20");
        assert_eq!(flux.quantity, 1);
        assert_eq!(flux.total_divine(), Some(0.05));
        assert!(rewards.iter().any(|r| r.name == "Aldur's Saga"));
    }

    #[test] fn kalguuran_and_lineage_gems_are_items_not_currency() {
        // Leonardo: specific Verisium skills are items, not
        // currency. Every Kalguuran skill/support and the
        // Expedition lineage supports recognize by OCR name
        // with their trade gem category.
        for (name, cat) in PILLAR_GEMS {
            let rewards = match_rewards(name, &rates());
            assert_eq!(rewards.len(), 1, "{name}: {rewards:?}");
            assert_eq!(rewards[0].name, *name, "{name}");
            assert_eq!(rewards[0].gem_category.as_deref(), Some(*cat), "{name}");
            assert!(rewards[0].is_gem_item(), "{name}");
        }
        // Level is gem level, never quantity; lineage rate
        // prices the support, levelled skill waits for trade.
        let mut all = rates();
        all.push(NamedRate { name: "Olroth's Conviction".into(),
            id: "olroths-conviction".into(), divine: 12.0 });
        let ocr = "Triskelion Cascade (Level 19)\nOlroth's Conviction\nBitter Dead";
        let rewards = match_rewards(ocr, &all);
        assert_eq!(rewards.len(), 3, "{rewards:?}");
        assert_eq!(rewards[0].name, "Olroth's Conviction");
        assert_eq!(rewards[0].total_divine(), Some(12.0));
        let tri = rewards.iter().find(|r| r.name.contains("Triskelion")).unwrap();
        assert_eq!(tri.gem_level, Some(19));
        assert_eq!(tri.quantity, 1);
        assert_eq!(tri.unit_divine, None);
    }

    #[test] fn unrelated_screen_recognizes_nothing() {
        let ocr = "Path of Exile 2\nLife 1/1\nEnergy Shield 8600\n\
                   Fire Resistance 75%";
        assert!(match_rewards(ocr, &rates()).is_empty());
    }


    #[test] fn simulacrum_elsewhere_on_screen_never_a_reward() {
        // Leonardo photo 2026-12-28: BEST VISIBLE Simulacrum
        // 9.8 Divine over Armourer's Scrap x6, Blacksmith's
        // Whetstone x6 and Arcanist's Etcher x6, on a pillar
        // with no Simulacrum. Log proved a fresh scan, no old
        // merge: the full-screen OCR text matched a Delirium
        // fragment from the 606-name live pool. Non-reward
        // economy names never recognize, in any line shape.
        let mut all = rates();
        for (name, id, divine) in [
            ("Simulacrum", "simulacrum", 9.8),
            ("Simulacrum Splinter", "simulacrum-splinter", 0.03),
            ("Armourer's Scrap", "scrap", 0.00592),
            ("Blacksmith's Whetstone", "whetstone", 0.00506),
            ("Arcanist's Etcher", "etcher", 0.00484),
            ("Greater Essence of the Body", "essence", 0.2),
            ("Omen of Whittling", "omen", 3.0),
            ("Azmeri Reliquary Key", "key", 200.0),
        ] {
            all.push(NamedRate { name: name.into(), id: id.into(), divine });
        }
        let ocr = "Simulacrum\nArmourer's Scrap x6\n\
                   Blacksmith's Whetstone x6\nArcanist's Etcher x6\n\
                   Greater Essence of the Body\nOmen of Whittling\n\
                   Azmeri Reliquary Key";
        let rewards = match_rewards(ocr, &all);
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Armourer's Scrap", "Blacksmith's Whetstone",
                           "Arcanist's Etcher"], "{names:?}");
        assert!(rewards.iter().all(|r| r.quantity == 6));
        assert!(!is_pillar_reward_name("Simulacrum"));
        assert!(is_pillar_reward_name("Lesser Mind Rune"));
        assert!(is_pillar_reward_name("Ancient Rune of Witchcraft"));
        assert!(is_pillar_reward_name("Farrul's Rune of Grace"));
    }

    #[test] fn vorana_saga_pillar_never_reads_loot_off_panel() {
        // Leonardo 2026-12-28: pillar held Vorana's Saga x1
        // and Greater Exalted x3, panel showed Greater
        // Exalted x3 and Greater Augmentation x1 in both
        // reads. Full-screen OCR accepted exact-row text off
        // the pillar while the Saga line, misread in the
        // middle, matched nothing. Panel anchoring keeps
        // off-panel text out, head and tail fuzzy keeps the
        // Saga, stray glyph noise around a name still rows.
        let mut all = rates();
        all.push(NamedRate { name: "Greater Orb of Augmentation".into(),
            id: "greater-orb-of-augmentation".into(), divine: 0.001136 });
        all.push(NamedRate { name: "Vorana's Saga".into(),
            id: "voranas-saga".into(), divine: 0.5 });
        let lines = vec![
            OcrLine::positioned("Verisium Remnant", 0.20, 0.44, 0.12, 0.03),
            OcrLine::positioned("Choose a reward", 0.24, 0.43, 0.14, 0.03),
            OcrLine::positioned("Greater Exalted Orb x3", 0.30, 0.40, 0.16, 0.03),
            OcrLine::positioned("Voreena's Saga", 0.36, 0.40, 0.10, 0.03),
            // Loot label far left of the panel, exact row shape.
            OcrLine::positioned("Greater Orb of Augmentation", 0.55, 0.05, 0.18, 0.03),
            // Chat text right of the panel.
            OcrLine::positioned("Greater Orb of Augmentation", 0.70, 0.88, 0.10, 0.03),
            // Same column, below the panel: tooltip or loot
            // behind the pillar is still not a reward row.
            OcrLine::positioned("Greater Orb of Augmentation", 0.96, 0.40, 0.18, 0.03),
        ];
        let rewards = match_rewards_positioned(&lines, &all);
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Vorana's Saga", "Greater Exalted Orb"],
            "{names:?}");
        assert_eq!(rewards[1].quantity, 3);
        // Stray glyph glued to the row still recognizes.
        let glyph = match_rewards("i Vorana's Saga\nGreater Exalted Orb x3", &all);
        assert!(glyph.iter().any(|r| r.name == "Vorana's Saga"), "{glyph:?}");
        // No anchor position: fallback keeps every row, a
        // failed header OCR never empties the panel.
        let no_anchor = match_rewards(
            "Greater Orb of Augmentation\nVorana's Saga", &all);
        assert_eq!(no_anchor.len(), 2, "{no_anchor:?}");
    }

    #[test] fn zero_ocr_positions_never_anchor_or_keep_false_row() {
        // Exact v0.4.180 log shape: Vorana line 1, Greater
        // Exalted line 2, false Greater Augmentation line 7,
        // every x and y zero because the OCR script read a
        // rectangle the line object does not carry. Zero is
        // missing position, and the dense first row cluster
        // wins over the isolated later row.
        let mut all = rates();
        all.push(NamedRate { name: "Greater Orb of Augmentation".into(),
            id: "greater-orb-of-augmentation".into(), divine: 0.001136 });
        all.push(NamedRate { name: "Vorana's Saga".into(),
            id: "voranas-saga".into(), divine: 0.04962 });
        let zero = |text: &str| OcrLine::positioned(text, 0.0, 0.0, 0.0, 0.0);
        let lines = vec![
            zero("Verisium Remnant"),
            zero("Vorana's Saga"),
            zero("Greater Exalted Orb x3"),
            zero("Life 1/1"),
            zero("Energy Shield 8600"),
            zero("Fire Resistance 75%"),
            zero("Cold Resistance 75%"),
            zero("Greater Orb of Augmentation"),
        ];
        assert_eq!(expedition_panel_bounds(&lines), None);
        let rewards = match_rewards_positioned(&lines, &all);
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Greater Exalted Orb", "Vorana's Saga"],
            "{names:?}");
        assert_eq!(rewards[0].quantity, 3);
        // Malformed chrome with real row geometry: the aligned
        // panel column wins, a far exact row does not join it.
        let malformed = vec![
            OcrLine::positioned("Verisium Remnant", 0.0, 0.0, 0.0, 0.0),
            OcrLine::positioned("Vorana's Saga", 0.30, 0.40, 0.10, 0.03),
            OcrLine::positioned("Greater Exalted Orb x3", 0.36, 0.40, 0.16, 0.03),
            OcrLine::positioned("Greater Orb of Augmentation", 0.42, 0.05, 0.18, 0.03),
        ];
        let rewards = match_rewards_positioned(&malformed, &all);
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Greater Exalted Orb", "Vorana's Saga"],
            "{names:?}");
    }

    #[test] fn reward_name_in_a_sentence_is_not_a_row() {
        // Chat, ground loot text and tooltips share the full
        // screen capture. A mention inside a sentence, and a
        // name assembled from distant lines, never recognize.
        // A name wrapped over adjacent lines still does.
        let ocr = "selling my Divine Orb cheap\nLife 1/1\n\
                   Greater Exalted\nsome other text\nOrb\n\
                   Exalted Orb x2";
        let rewards = match_rewards(ocr, &rates());
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Exalted Orb"], "{names:?}");
        let wrapped = match_rewards("Greater Exalted\nOrb x3", &rates());
        assert_eq!(wrapped.len(), 1);
        assert_eq!(wrapped[0].name, "Greater Exalted Orb");
        assert_eq!(wrapped[0].quantity, 3);
    }

    #[test] fn new_pillar_at_top_never_inherits_old_rows() {
        // Scroll merge gate: two shared quality rows at the
        // top of a fresh pillar do not accumulate the old
        // pillar. Scrolled down with overlap does. A re-read
        // that adds nothing keeps the accumulation.
        let previous = match_rewards(
            "Aldur's Legacy\nArmourer's Scrap x6\nBlacksmith's Whetstone x6",
            &rates());
        let fresh_top = match_rewards(
            "Armourer's Scrap x6\nBlacksmith's Whetstone x6\nArcanist's Etcher x6",
            &rates());
        assert!(!should_merge_scroll(&previous, &fresh_top,
            ScrollPosition::Top));
        assert!(should_merge_scroll(&previous, &fresh_top,
            ScrollPosition::Bottom));
        assert!(should_merge_scroll(&previous, &fresh_top,
            ScrollPosition::Middle));
        let reread = match_rewards(
            "Armourer's Scrap x6\nBlacksmith's Whetstone x6", &rates());
        assert!(should_merge_scroll(&previous, &reread,
            ScrollPosition::Top));
        let one_shared = match_rewards(
            "Armourer's Scrap x6\nExalted Orb", &rates());
        assert!(!should_merge_scroll(&previous, &one_shared,
            ScrollPosition::Bottom));
    }

    #[test] fn fuzzy_tie_never_guesses_a_name() {
        // Two known names equally close to the OCR line: row
        // shows unpriced, never a guessed price.
        let rates = vec![
            NamedRate { name: "Rune of Alpha Stone".into(), id: "a".into(), divine: 5.0 },
            NamedRate { name: "Rune of Alpha Stona".into(), id: "b".into(), divine: 9.0 },
            NamedRate { name: "Divine Orb".into(), id: "divine".into(), divine: 1.0 },
        ];
        let rewards = match_rewards("Rune of Alpha Stonx\nDivine Orb", &rates);
        let amb = rewards.iter().find(|r| r.ambiguous)
            .expect("tie row present");
        assert_eq!(amb.total_divine(), None);
        assert_eq!(amb.no_price_reason(), Some("No price, not guessed"));
        assert!(!rewards.iter().any(|r| r.name.starts_with("Rune of Alpha Ston")
            && !r.ambiguous));
        assert_eq!(rewards[0].name, "Divine Orb");
    }

    #[test] fn quantity_not_read_stays_unpriced() {
        let rewards = match_rewards("x Divine Orb\nExalted Orb", &rates());
        let divine = rewards.iter().find(|r| r.name == "Divine Orb").unwrap();
        assert!(!divine.quantity_known);
        assert_eq!(divine.total_divine(), None);
        assert_eq!(divine.no_price_reason(),
            Some("No price, quantity not read"));
        assert_eq!(parse_quantity_known("Divine Orb"), Some(1));
        assert_eq!(parse_quantity_known("3x Divine Orb"), Some(3));
        assert_eq!(parse_quantity_known("?x Divine Orb"), None);
    }

    #[test] fn portuguese_names_recognize_as_canonical() {
        let mut all = rates();
        all.push(NamedRate { name: "Chaos Orb".into(), id: "chaos".into(), divine: 0.04 });
        all.push(NamedRate { name: "Uncut Spirit Gem (Level 19)".into(),
            id: "uncut-spirit-gem-19".into(), divine: 3.0 });
        all.push(NamedRate { name: "Thaumaturgic Flux (Level 20)".into(),
            id: "thaumaturgic-flux-20".into(), divine: 0.05 });
        let ocr = "Escolha uma recompensa\n3x Orbe Divino\nOrbe do Caos\n\
                   Gema de Espírito Bruta (Nível 19)\n\
                   Fluxo Taumatúrgico (Nível 20)";
        let rewards = match_rewards(ocr, &all);
        let names: Vec<&str> = rewards.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"Divine Orb"), "{names:?}");
        assert!(names.contains(&"Chaos Orb"), "{names:?}");
        assert!(names.contains(&"Uncut Spirit Gem (Level 19)"), "{names:?}");
        assert!(names.contains(&"Thaumaturgic Flux (Level 20)"), "{names:?}");
        let divine = rewards.iter().find(|r| r.name == "Divine Orb").unwrap();
        assert_eq!(divine.quantity, 3);
        assert_eq!(divine.total_divine(), Some(3.0));
    }

    #[test] fn positioned_lines_carry_screen_y() {
        let lines = vec![
            OcrLine::positioned("Verisium Remnant", 0.1, 0.42, 0.12, 0.03),
            OcrLine::positioned("Aldur's Legacy", 0.42, 0.40, 0.11, 0.03),
            OcrLine::positioned("Exalted Orb", 0.8, 0.40, 0.09, 0.03),
        ];
        let rewards = match_rewards_positioned(&lines, &rates());
        let aldur = rewards.iter().find(|r| r.name == "Aldur's Legacy").unwrap();
        assert_eq!(aldur.line_index, Some(1));
        assert_eq!(aldur.screen_y, Some(0.42));
    }

    #[test] fn merge_after_manual_scroll_dedups_and_reuses() {
        let first = match_rewards("2x Divine Orb\nExalted Orb", &rates());
        let second = match_rewards("Exalted Orb\nAldur's Legacy\n5x Divine Orb", &rates());
        // Only Aldur is genuinely new for pricing; Divine x5
        // is a different quantity row, also new.
        let need = unpriced_new_ids(&first, &second);
        assert!(need.contains(&"aldurs-legacy".to_string()), "{need:?}");
        assert!(!need.contains(&"exalted".to_string()), "{need:?}");
        let merged = merge_rewards(first, second);
        let exalted: Vec<_> = merged.iter()
            .filter(|r| r.name == "Exalted Orb").collect();
        assert_eq!(exalted.len(), 1);
        let divine: Vec<_> = merged.iter()
            .filter(|r| r.name == "Divine Orb").collect();
        assert_eq!(divine.len(), 2, "different quantities stay two rows");
        assert_eq!(merged[0].name, "Aldur's Legacy");
    }

    fn synthetic_bmp(thumb: Option<(usize, usize)>) -> Vec<u8> {
        let (w, h) = (400usize, 400usize);
        let mut bytes = vec![0u8; 54 + w * h * 4];
        bytes[0..2].copy_from_slice(b"BM");
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&(w as i32).to_le_bytes());
        bytes[22..26].copy_from_slice(&(h as i32).to_le_bytes());
        bytes[28..30].copy_from_slice(&32u16.to_le_bytes());
        // Bottom-up rows, dark background lum 20.
        for row in 0..h {
            for x in 0..w {
                let i = 54 + (row * w + x) * 4;
                bytes[i] = 20; bytes[i + 1] = 20; bytes[i + 2] = 20;
            }
        }
        if let Some((top, bottom)) = thumb {
            for y in top..bottom {
                let row = h - 1 - y;
                for x in 360..368 {
                    let i = 54 + (row * w + x) * 4;
                    bytes[i] = 120; bytes[i + 1] = 120; bytes[i + 2] = 120;
                }
            }
        }
        bytes
    }

    #[test] fn scrollbar_position_detected_from_capture() {
        assert_eq!(detect_scrollbar_bmp(&synthetic_bmp(Some((10, 110)))),
            ScrollPosition::Top);
        assert_eq!(detect_scrollbar_bmp(&synthetic_bmp(Some((150, 250)))),
            ScrollPosition::Middle);
        assert_eq!(detect_scrollbar_bmp(&synthetic_bmp(Some((290, 390)))),
            ScrollPosition::Bottom);
        assert_eq!(detect_scrollbar_bmp(&synthetic_bmp(None)),
            ScrollPosition::None);
        assert_eq!(detect_scrollbar_bmp(b"not a bmp"),
            ScrollPosition::Unknown);
    }

    #[test] fn partial_list_never_claims_best_pick() {
        assert!(scroll_info(ScrollPosition::Top, 6).partial);
        assert!(scroll_info(ScrollPosition::Middle, 6).partial);
        assert!(scroll_info(ScrollPosition::Unknown, 6).partial);
        assert!(!scroll_info(ScrollPosition::Bottom, 12).partial);
        assert!(!scroll_info(ScrollPosition::None, 6).partial);
        // Full list, no bar detected: still suspect.
        assert!(scroll_info(ScrollPosition::None, 10).partial);
        assert_eq!(scroll_info(ScrollPosition::Top, 6).best_label(),
            "BEST VISIBLE");
        assert_eq!(scroll_info(ScrollPosition::Bottom, 6).best_label(),
            "BEST PICK");
        // One card never carries the partial claim.
        assert!(!scroll_info(ScrollPosition::Top, 1).partial);
        assert!(!scroll_info(ScrollPosition::Unknown, 1).partial);
        assert!(!scroll_info(ScrollPosition::Unknown, 0).partial);
    }

    #[test] fn stage_pills_show_scroll_only_when_partial() {
        let pills = stage_pills(ScanStage::Prices, false);
        assert_eq!(pills.len(), 4);
        assert_eq!(pills[3], ("Prices", PillState::Active));
        let pills = stage_pills(ScanStage::Scroll, true);
        assert_eq!(pills.len(), 5);
        assert_eq!(pills[4], ("Scroll", PillState::Active));
        assert_eq!(pills[0].1, PillState::Done);
        let pills = stage_pills(ScanStage::Done, true);
        assert!(pills.iter().all(|(_, st)| *st == PillState::Done));
    }
}
