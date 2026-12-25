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

/// One recognized pillar choice with its live unit price.
/// `unit_divine` is None when no live rate exists: the row still
/// shows, honestly unpriced, never with an invented number.
#[derive(Debug, Clone, PartialEq)]
pub struct PillarReward {
    pub name: String,
    pub id: String,
    pub quantity: u32,
    pub unit_divine: Option<f64>,
}
impl PillarReward {
    pub fn total_divine(&self) -> Option<f64> {
        self.unit_divine.map(|u| u * self.quantity as f64)
    }
    /// Permanent Boons have no market price; taking one you do
    /// not have is the right call, so the row says so instead of
    /// reading as a missing price.
    pub fn is_boon(&self) -> bool {
        self.name.ends_with("'s Boon")
    }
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
        c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
        _ => None,
    }).collect()
}

/// Stackable names a Verisium pillar can offer. Live poe.ninja
/// names are matched too; this static list covers rewards ninja
/// does not price (Boons, Sagas, Crests) and names whose ninja
/// row may be missing, so recognition never depends on the
/// price source being complete.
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
    "Jeweller's Orb", "Greater Jeweller's Orb",
    "Perfect Jeweller's Orb", "Gemcutter's Prism",
    "Glassblower's Bauble", "Artificer's Orb", "Armourer's Scrap",
    "Blacksmith's Whetstone", "Arcanist's Etcher",
    "Fracturing Orb", "Hinekora's Lock",
    // Expedition core.
    "Verisium", "Exceptional Verisium", "Liquid Verisium",
    "Expedition Logbook", "Expedition Tablet",
    "Medved's Saga", "Olroth's Saga", "Uhtred's Saga",
    "Vorana's Saga", "Medved's Crest of the Circle",
    "Vorana's Crest of the Scythe", "Uhtred's Crest of the Chalice",
    "Olroth's Crest of the Sun",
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
    "Masterwork Rune", "Rune of Heart", "Rune of Glancing",
    "Rune of Stability", "Rune of Hollowing",
    "Rune of Annihilation", "Rune of Protection",
    // Fluxes.
    "Perfect Flux", "Void Flux", "Chilling Flux", "Blazing Flux",
    "Crackling Flux", "Thaumaturgic Flux",
    // Alloys.
    "Runic Alloy", "Adaptive Alloy", "Protective Alloy",
    "Expansive Alloy", "Swift Alloy", "Cyclonic Alloy",
    "Prismatic Alloy", "Mystic Alloy", "Celestial Alloy",
    "Transcendent Alloy", "The Runebinder's Alloy",
    "The Runefather's Alloy", "Sovereign Alloy",
];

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

/// Match OCR text against live rates plus the static pillar
/// names. Longest name wins per line, so "Greater Exalted Orb"
/// never also counts as "Exalted Orb". A name split across OCR
/// lines still matches in the joined text. One fuzzy pass per
/// unmatched line tolerates a misread letter or two. Result is
/// sorted by total Divine value, best first, unpriced last.
pub fn match_rewards(ocr_text: &str, rates: &[NamedRate]) -> Vec<PillarReward> {
    // Candidate pool: live names first (they carry the price),
    // then static names ninja may not list.
    let mut candidates: Vec<(String, String, Option<f64>)> = Vec::new();
    for r in rates {
        if r.divine > 0.0 && !r.name.trim().is_empty() {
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
    // Divine is the unit itself even if the rate row is absent.
    for c in candidates.iter_mut() {
        if c.0 == "Divine Orb" && c.2.is_none() { c.2 = Some(1.0); }
    }
    candidates.sort_by_key(|c| std::cmp::Reverse(normalize_ocr(&c.0).len()));
    candidates.dedup_by(|a, b| normalize_ocr(&a.0) == normalize_ocr(&b.0));

    let mut found: Vec<PillarReward> = Vec::new();
    let mut push = |found: &mut Vec<PillarReward>, cand: &(String, String, Option<f64>), qty: u32| {
        if let Some(existing) = found.iter_mut()
            .find(|r| normalize_ocr(&r.name) == normalize_ocr(&cand.0)) {
            existing.quantity = existing.quantity.max(qty);
            if existing.unit_divine.is_none() { existing.unit_divine = cand.2; }
        } else {
            found.push(PillarReward {
                name: cand.0.clone(), id: cand.1.clone(),
                quantity: qty, unit_divine: cand.2,
            });
        }
    };

    // Panel chrome is not a reward: "Verisium Remnant" in the
    // header must never count as a Verisium stack choice.
    let is_chrome = |line: &str| {
        let l = line.to_lowercase();
        l.contains("remnant") || l.contains("pillar")
            || l.contains("choose") || l.contains("reward")
    };
    for line in ocr_text.lines() {
        if is_chrome(line) { continue; }
        let norm_line = normalize_ocr(line);
        if norm_line.len() < 4 { continue; }
        let qty = parse_quantity(line);
        if let Some(cand) = candidates.iter()
            .find(|c| norm_line.contains(&normalize_ocr(&c.0))) {
            let cand = cand.clone();
            push(&mut found, &cand, qty);
            continue;
        }
        // Fuzzy: OCR misread a letter. Only whole-line shapes of
        // similar length, tight distance, longest names first.
        let fuzzy = candidates.iter().find(|c| {
            let norm_name = normalize_ocr(&c.0);
            norm_name.len() >= 8
                && norm_line.len().abs_diff(norm_name.len()) <= 3
                && levenshtein(&norm_line, &norm_name)
                    <= (norm_name.len() / 10).max(1)
        });
        if let Some(cand) = fuzzy {
            let cand = cand.clone();
            push(&mut found, &cand, qty);
        }
    }
    // Name wrapped across two OCR lines: joined-text pass for
    // anything still missing, quantity unknown so 1.
    let norm_all = normalize_ocr(&ocr_text.lines()
        .filter(|l| !is_chrome(l)).collect::<Vec<_>>().join("\n"));
    for cand in &candidates {
        let norm_name = normalize_ocr(&cand.0);
        if norm_name.len() >= 8 && norm_all.contains(&norm_name)
            && !found.iter().any(|r| normalize_ocr(&r.name) == norm_name) {
            // Skip names that are a substring of a found longer
            // name (Exalted Orb inside Greater Exalted Orb).
            if found.iter().any(|r| normalize_ocr(&r.name).contains(&norm_name)) {
                continue;
            }
            let cand = cand.clone();
            push(&mut found, &cand, 1);
        }
    }

    found.sort_by(|a, b| {
        match (a.total_divine(), b.total_divine()) {
            (Some(x), Some(y)) => y.partial_cmp(&x)
                .unwrap_or(std::cmp::Ordering::Equal),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name.cmp(&b.name),
        }
    });
    found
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

    #[test] fn unrelated_screen_recognizes_nothing() {
        let ocr = "Path of Exile 2\nLife 1/1\nEnergy Shield 8600\n\
                   Fire Resistance 75%";
        assert!(match_rewards(ocr, &rates()).is_empty());
    }
}
