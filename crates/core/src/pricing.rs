use serde::{Deserialize, Serialize};
use crate::parser::Item;

/// Full item data of one trade listing, parsed from the fetch
/// result item object. Powers the eye hover compare panel: the
/// listing side must show its own name, base, item level, official
/// icon and every modifier line with numbers, never our item again.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListingItem {
    #[serde(default)] pub name: String,
    /// Trade typeLine, the base type.
    #[serde(default)] pub base: String,
    #[serde(default)] pub item_level: Option<u32>,
    #[serde(default)] pub icon: String,
    #[serde(default)] pub rarity: String,
    #[serde(default)] pub corrupted: bool,
    #[serde(default)] pub twice_corrupted: bool,
    #[serde(default = "default_true")] pub identified: bool,
    #[serde(default)] pub mirrored: bool,
    #[serde(default)] pub sanctified: bool,
    #[serde(default)] pub implicit_mods: Vec<String>,
    #[serde(default)] pub explicit_mods: Vec<String>,
    #[serde(default)] pub fractured_mods: Vec<String>,
    #[serde(default)] pub desecrated_mods: Vec<String>,
    #[serde(default)] pub crafted_mods: Vec<String>,
    #[serde(default)] pub enchant_mods: Vec<String>,
    #[serde(default)] pub rune_mods: Vec<String>,
    #[serde(default)] pub mutated_mods: Vec<String>,
    #[serde(default)] pub properties: Vec<String>,
    #[serde(default)] pub requirements: Vec<String>,
    #[serde(default)] pub grants: Vec<String>,
    /// Socket count from trade socketedItems / Sockets property.
    #[serde(default)] pub sockets: u32,
    /// Names of socketed runes/augments for quick view.
    #[serde(default)] pub socketed: Vec<String>,
    /// Official icon URL per socketed rune, straight from
    /// trade socketedItems, so quick view draws the real rune
    /// art instead of an empty-looking circle.
    #[serde(default)] pub socketed_icons: Vec<(String, String)>,
    /// Tier per modifier line from trade extended.mods, so the
    /// preview shows the listing tier beside ours.
    #[serde(default)] pub mod_tiers: Vec<(String, u8)>,
    /// Special origin per line occurrence from trade
    /// flags, domain, hash, affix and legacy mod arrays:
    /// Forgemark, Bloodmark, Breach, Desecrated, Essence,
    /// Mutated, Fractured, Corrupted, Crafted, Enchant,
    /// Rune or Veiled.
    #[serde(default)] pub mod_origins: Vec<(String, String)>,
    /// Prefix or Suffix per modifier line, from the P/S letter
    /// trade carries in tier strings like P1 and S3. Empty when
    /// trade gave no affix proof, never guessed.
    #[serde(default)] pub mod_affixes: Vec<(String, String)>,
    /// Roll ranges per modifier line from trade magnitudes,
    /// in the order numbers appear in the line.
    #[serde(default)] pub mod_ranges: Vec<(String, Vec<(f64, f64)>)>,
}
fn default_true() -> bool { true }

/// One quick view modifier row, listing only, no comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickModLine {
    pub text: String,
    pub origin: Option<String>,
    pub affix: Option<String>,
    pub tier: Option<u8>,
    pub ranges: Vec<(f64, f64)>,
}
impl QuickModLine {
    /// Section shown at the left of the quick view. The
    /// renderer and the dynamic height estimate share this
    /// exact label so section spacing can never drift.
    pub fn section_label(&self) -> &str {
        match self.origin.as_deref() {
            Some("Implicit") => "Implicit",
            Some("Enchant") => "Enchant",
            _ => self.affix.as_deref().unwrap_or(""),
        }
    }
}
/// Insert roll ranges right after each number, no space inside
/// the parentheses: +78(65-79), 7.35(7-7.9)%.
pub fn format_mod_ranges(text: &str, ranges: &[(f64, f64)]) -> String {
    if ranges.is_empty() { return text.to_string(); }
    let fmt = |v: f64| if v.fract() == 0.0 { format!("{v:.0}") }
        else { format!("{v}") };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0; let mut used = 0;
    while i < chars.len() {
        let sign = (chars[i] == '+' || chars[i] == '-')
            && chars.get(i + 1).map(|c| c.is_ascii_digit()).unwrap_or(false);
        if chars[i].is_ascii_digit() || sign {
            let start = i;
            if sign { i += 1; }
            while i < chars.len() && (chars[i].is_ascii_digit()
                || chars[i] == '.' || chars[i] == ',') { i += 1; }
            out.extend(&chars[start..i]);
            if let Some((lo, hi)) = ranges.get(used) {
                out.push_str(&format!("({}-{})", fmt(*lo), fmt(*hi)));
                used += 1;
            }
        } else { out.push(chars[i]); i += 1; }
    }
    out
}
/// A crafted alloy hybrid component is Crafted, never an
/// essence inferred from one half of the pair. The pair
/// must both be present in the crafted lines: Transcendent
/// Gain Extra Cold plus Cast Speed, Celestial maximum Mana
/// plus Spell Skills. A crafted singleton guarantee keeps
/// the essence identity rule.
pub fn crafted_alloy_component(line: &str, crafted: &[String]) -> bool {
    let has = |needle: &str| crafted.iter().any(|l|
        l.to_lowercase().contains(needle));
    let lower = line.to_lowercase();
    (lower.contains("extra cold damage")
        || lower.contains("increased cast speed"))
        && has("extra cold damage") && has("increased cast speed")
        || (lower.contains("maximum mana")
            || lower.contains("level of all spell skills"))
            && has("maximum mana")
            && has("level of all spell skills")
}
impl ListingItem {
    /// Non-implicit modifier lines in display order.
    pub fn explicit_all(&self) -> Vec<String> {
        let mut out = Vec::new();
        for group in [&self.explicit_mods, &self.fractured_mods,
                      &self.desecrated_mods, &self.crafted_mods,
                      &self.enchant_mods, &self.rune_mods,
                      &self.mutated_mods] {
            out.extend(group.iter().cloned());
        }
        out
    }
    /// Modifier lines for the compare panel: rune socket effects
    /// never enter modifier comparison (Leonardo v0.1.44), they
    /// live only in the header socket count + rune rows.
    pub fn explicit_compare(&self) -> Vec<String> {
        let mut out = Vec::new();
        for group in [&self.explicit_mods, &self.fractured_mods,
                      &self.desecrated_mods, &self.crafted_mods,
                      &self.enchant_mods] {
            out.extend(group.iter().cloned());
        }
        out
    }
    /// Origin label of a listing modifier line, for quick view
    /// colors and icons (Desecrated green, Fractured red, ...).
    pub fn origin_of(&self, line: &str) -> Option<&'static str> {
        if let Some((_, label)) = self.mod_origins.iter()
            .find(|(l, _)| l == line) {
            return Some(match label.as_str() {
                "Forgemark" => "Forgemark",
                "Bloodmark" => "Bloodmark",
                "Breach" => "Breach",
                "Desecrated" => "Desecrated",
                "Essence" => "Essence",
                "Mutated" => "Mutated",
                "Fractured" => "Fractured",
                "Corrupted" => "Corrupted",
                "Crafted" => "Crafted",
                "Enchant" => "Enchant",
                "Rune" => "Rune",
                "Veiled" => "Veiled",
                _ => return None,
            });
        }
        let lower = line.to_lowercase();
        if lower.starts_with("bloodmarked by") { return Some("Bloodmark"); }
        if matches!(lower.as_str(), "forgemark" | "greater forgemark"
            | "perfect forgemark" | "upgrading forgemark") {
            return Some("Forgemark");
        }
        if self.fractured_mods.iter().any(|l| l == line) {
            if lower.contains("maximum quality") { return Some("Breach"); }
            // Multiple fractured mods only come from one reforge.
            if self.fractured_mods.len() > 1 { return Some("Forgemark"); }
            return Some("Fractured");
        }
        if self.mutated_mods.iter().any(|l| l == line) {
            return Some("Mutated");
        }
        if self.crafted_mods.iter().any(|l| l == line)
            && crate::essences::essence_for_mod(line).is_some()
            && !crafted_alloy_component(line, &self.crafted_mods) {
            return Some("Essence");
        }
        for (label, group) in [("Fractured", &self.fractured_mods),
            ("Desecrated", &self.desecrated_mods),
            ("Crafted", &self.crafted_mods),
            ("Enchant", &self.enchant_mods),
            ("Rune", &self.rune_mods)] {
            if group.iter().any(|l| l == line) { return Some(label); }
        }
        None
    }
    pub fn tier_of(&self, line: &str) -> Option<u8> {
        let clean = strip_mod_markup(line);
        self.mod_tiers.iter()
            .find(|(l, _)| strip_mod_markup(l) == clean).map(|(_, t)| *t)
            .or_else(|| self.mod_tiers.iter()
                .find(|(l, _)| mod_template(l) == mod_template(&clean)
                    && mod_numbers(l) == mod_numbers(&clean))
                .map(|(_, t)| *t))
    }
    pub fn affix_of(&self, line: &str) -> Option<String> {
        let clean = strip_mod_markup(line);
        self.mod_affixes.iter()
            .find(|(l, _)| strip_mod_markup(l) == clean)
            .map(|(_, a)| a.clone())
    }
    pub fn ranges_of(&self, line: &str) -> Vec<(f64, f64)> {
        let clean = strip_mod_markup(line);
        self.mod_ranges.iter()
            .find(|(l, _)| strip_mod_markup(l) == clean)
            .map(|(_, r)| r.clone()).unwrap_or_default()
    }
    /// Quick view rows in tooltip order: implicit, enchant and
    /// rune effects as item attributes, then Prefix group, then
    /// Suffix group, unknown affix last. Grants Skill text is
    /// never a row, it lives on the skill icon hover.
    pub fn quick_mod_lines(&self) -> Vec<QuickModLine> {
        let make = |text: &String, origin: Option<String>| QuickModLine {
            text: text.clone(), origin,
            affix: self.affix_of(text), tier: self.tier_of(text),
            ranges: self.ranges_of(text),
        };
        let mut out = Vec::new();
        for line in &self.implicit_mods {
            out.push(make(line, Some("Implicit".into())));
        }
        let mut seen: Vec<String> = Vec::new();
        for line in self.enchant_mods.iter().chain(&self.rune_mods) {
            if line.to_lowercase().starts_with("grants skill")
                || seen.contains(line) { continue; }
            seen.push(line.clone());
            out.push(make(line, Some("Enchant".into())));
        }
        let mut explicit: Vec<QuickModLine> = Vec::new();
        // Consume origin proof per occurrence, in fetch
        // order, so two identical lines with different
        // origins do not both inherit the first line color.
        let mut origin_queue = self.mod_origins.clone();
        for (group, group_origin) in [
            (&self.explicit_mods, None),
            (&self.fractured_mods, Some("Fractured")),
            (&self.desecrated_mods, Some("Desecrated")),
            (&self.crafted_mods, Some("Crafted")),
            (&self.mutated_mods, Some("Mutated")),
        ] {
            for line in group {
                if line.to_lowercase().starts_with("grants skill") { continue; }
                let queued = origin_queue.iter()
                    .position(|(l, _)| l == line)
                    .map(|at| origin_queue.remove(at).1);
                // With fetch origin proof present, a line
                // whose occurrence consumed no proof is a
                // plain explicit line. Falling back to a
                // text search would repaint it with the
                // first identical line origin. Legacy
                // arrays without proof keep group origin,
                // with essence inference on crafted lines.
                let origin = queued.or_else(|| {
                    if self.mod_origins.is_empty() {
                        self.origin_of(line).map(str::to_string)
                    } else if group_origin == Some("Crafted")
                        && crate::essences::essence_for_mod(line).is_some()
                        && !crafted_alloy_component(
                            line, &self.crafted_mods) {
                        Some("Essence".to_string())
                    } else {
                        group_origin.map(str::to_string)
                    }
                });
                explicit.push(make(line, origin));
            }
        }
        // Stable sort keeps trade order inside each affix group.
        explicit.sort_by_key(|m| match m.affix.as_deref() {
            Some("Prefix") => 0, Some("Suffix") => 1, _ => 2,
        });
        out.extend(explicit);
        out
    }
    /// Quick view rows for one item class. Tablet and
    /// waystone mods carry no fractured, desecrated or
    /// essence origin in game (Leonardo 2026-12-27): even
    /// when trade buckets a line under those arrays, the
    /// row reads standard color with its Prefix or Suffix
    /// section and tier, corrupted stays a chip only.
    /// Implicit uses remaining keeps the Implicit section.
    pub fn quick_mod_lines_for_class(&self, item_class: &str)
        -> Vec<QuickModLine> {
        let mut lines = self.quick_mod_lines();
        if matches!(item_class.trim(), "Tablets" | "Tablet"
            | "Waystones" | "Waystone") {
            for line in &mut lines {
                if line.origin.as_deref() != Some("Implicit") {
                    line.origin = None;
                }
            }
        }
        lines
    }
    /// Total defence / weapon DPS line, same builder as our
    /// item so both quick view cards match (Leonardo).
    pub fn total_info_line(&self, item_class: &str) -> Option<String> {
        let props: Vec<(String, String)> = self.properties.iter()
            .filter_map(|p| p.split_once(':')
                .map(|(n, v)| (n.trim().to_string(), v.trim().to_string())))
            .collect();
        crate::parser::total_info_from_properties(&props, item_class)
    }
    fn property_number(&self, names: &[&str]) -> Option<u32> {
        self.properties.iter().find_map(|prop| {
            let (name, value) = prop.split_once(':')?;
            if !names.iter().any(|n| name.trim().eq_ignore_ascii_case(n)) {
                return None;
            }
            let digits: String = value.chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u32>().ok()
        })
    }
    /// EE2 gem table columns from the fetch item properties.
    pub fn gem_level(&self) -> Option<u32> {
        self.property_number(&["Level", "Gem Level"])
    }
    pub fn gem_quality(&self) -> Option<u32> {
        self.property_number(&["Quality"])
    }
    /// Tablet uses remaining from the fetch item implicit
    /// line, markup stripped. None when the listing carries
    /// no readable uses, never a guessed count.
    pub fn uses_remaining(&self) -> Option<f64> {
        self.implicit_mods.iter().cloned()
            .chain(self.explicit_all())
            .chain(self.properties.iter().cloned())
            .find_map(|l| crate::parser::tablet_uses_value(
                &strip_mod_markup(&l)))
    }
    pub fn gem_sockets(&self) -> Option<u32> {
        if let Some(n) = self.property_number(&["Gem Sockets"]) {
            return Some(n);
        }
        if let Some(prop) = self.properties.iter()
            .find(|p| p.to_lowercase().starts_with("sockets:")) {
            let value = prop.split_once(':').map(|(_, v)| v).unwrap_or("");
            let count = value.matches('S').count() as u32;
            if count > 0 { return Some(count); }
            return self.property_number(&["Sockets"]);
        }
        (self.sockets > 0).then_some(self.sockets)
    }
    /// Physical rune sockets for quick view circles, the
    /// Sockets stat and the Runes chip. One derivation for
    /// all three so they can never disagree: the stored
    /// count, filled runes, and any Has N Sockets line in
    /// the listing mods, range form included. The granted
    /// skill pseudo socket never counts, it is not in
    /// socketed and carries no Has line.
    pub fn physical_sockets(&self) -> u32 {
        let from_mods = self.implicit_mods.iter()
            .chain(&self.explicit_mods)
            .chain(&self.fractured_mods)
            .chain(&self.desecrated_mods)
            .chain(&self.crafted_mods)
            .chain(&self.enchant_mods)
            .chain(&self.rune_mods)
            .chain(&self.mutated_mods)
            .filter_map(|line| crate::parser::socket_count_mod_value(
                &strip_mod_markup(line)))
            .max().unwrap_or(0);
        self.sockets.max(self.socketed.len() as u32).max(from_mods)
    }
    pub fn is_empty(&self) -> bool {
        self.name.is_empty() && self.base.is_empty()
            && self.implicit_mods.is_empty() && self.explicit_all().is_empty()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Listing {
    pub price_divine: f64,
    /// Seller amount in seller currency, shown exactly as listed.
    #[serde(default)] pub amount: f64,
    pub currency: String,
    pub age_minutes: f64,
    pub instant_buyout: bool,
    pub in_demand: bool,
    pub gone: bool,
    pub seller: String,
    #[serde(default)] pub stock: f64,
    /// Copies of this row grouped from the same seller.
    #[serde(default)] pub count: u32,
    /// Bulk exchange ratio exactly as listed: pay bulk_have of
    /// `currency` for bulk_want units. Price per unit is
    /// bulk_have / bulk_want, never rounded to 1 (v0.1.46 Omen).
    #[serde(default)] pub bulk_have: f64,
    #[serde(default)] pub bulk_want: f64,
    pub id: String,
    /// Official item image URL from the trade listing (item.icon).
    #[serde(default)] pub icon: String,
    /// Full listing item for the eye hover compare panel.
    #[serde(default)] pub item: ListingItem,
    /// Official hideout travel token from the fetch listing,
    /// present only on securable instant-buyout listings where
    /// the trade site shows its Travel to Hideout button. It is
    /// a short-lived credential: never serialized, never logged,
    /// redacted from Debug, sent once only on the user's click.
    #[serde(default, skip_serializing)] pub hideout_token: String,
}
impl std::fmt::Debug for Listing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listing")
            .field("price_divine", &self.price_divine)
            .field("amount", &self.amount)
            .field("currency", &self.currency)
            .field("age_minutes", &self.age_minutes)
            .field("instant_buyout", &self.instant_buyout)
            .field("in_demand", &self.in_demand)
            .field("gone", &self.gone)
            .field("seller", &self.seller)
            .field("id", &self.id)
            .field("hideout_token_present", &!self.hideout_token.is_empty())
            .finish_non_exhaustive()
    }
}
/// Order listings by converted value on one Divine scale,
/// using the atomic rate snapshot already baked into
/// price_divine at parse time. GGG sort price asc ranks by
/// its own currency worth, which can disagree with our
/// displayed conversion (Leonardo 2027-01-01: 4 Divine
/// shown as 77.7 Chaos ahead of 62 Chaos). Rows without a
/// reliable rate keep their GGG order after priced rows,
/// never an invented conversion. Stable for equal values.
pub fn sort_listings_by_converted_price(rows: &mut [Listing]) {
    rows.sort_by(|a, b| {
        let ap = if a.price_divine.is_finite() && a.price_divine > 0.0 {
            a.price_divine } else { f64::INFINITY };
        let bp = if b.price_divine.is_finite() && b.price_divine > 0.0 {
            b.price_divine } else { f64::INFINITY };
        ap.total_cmp(&bp)
    });
}

/// Group listings like the comparable search: same seller
/// at the same price anywhere, or at any price in one of
/// the last two rows, is one row with a copy count. Rows
/// are converted-sorted first so grouping, display and
/// the estimate sample all read cheapest first.
pub fn group_listings(mut rows: Vec<Listing>) -> Vec<Listing> {
    sort_listings_by_converted_price(&mut rows);
    let mut out: Vec<Listing> = Vec::new();
    for r in rows {
        let at = out.iter().enumerate()
            .find(|(i, o)| o.seller == r.seller
                && !o.seller.is_empty()
                && ((o.currency == r.currency
                    && o.amount == r.amount)
                    || out.len() - i <= 2))
            .map(|(i, _)| i);
        match at {
            Some(i) => out[i].count = out[i].count.max(1) + 1,
            None => { let mut r = r; r.count = r.count.max(1); out.push(r); }
        }
    }
    sort_listings_by_converted_price(&mut out);
    out
}

/// Grouped row counts without cloning listings, for the
/// fetch-more check between pages. Same grouping rule as
/// group_listings, counts only.
pub fn grouped_counts(rows: &[Listing]) -> Vec<u32> {
    let mut out: Vec<(&str, &str, f64, u32)> = Vec::new();
    for r in rows {
        let at = out.iter().enumerate()
            .find(|(i, o)| o.0 == r.seller
                && !o.0.is_empty()
                && ((o.1 == r.currency && o.2 == r.amount)
                    || out.len() - i <= 2))
            .map(|(i, _)| i);
        match at {
            Some(i) => out[i].3 = out[i].3.max(1) + 1,
            None => out.push((&r.seller, &r.currency, r.amount,
                              r.count.max(1))),
        }
    }
    out.into_iter().map(|o| o.3).collect()
}

/// Keep fetching pages while few rows show (one seller
/// listing many copies) and the site still has more.
pub fn need_more_pages(grouped_counts: &[u32], fetched: usize,
                       total_ids: usize) -> bool {
    let not_grouped = grouped_counts.iter().filter(|c| **c <= 2).count();
    (not_grouped < 7 || grouped_counts.len() < 10)
        && fetched < total_ids && fetched < 100
}

/// A hideout token is usable only as the exact JWT the trade
/// fetch issued for travel: three segments, payload tok=hideout
/// when the claim is present, and not expired. A whisper token
/// (in-person listings) or an expired token never travels.
pub fn hideout_token_valid(token: &str, now_unix: i64) -> bool {
    let mut parts = token.split('.');
    let (Some(_head), Some(payload), Some(_sig), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else { return false };
    if payload.is_empty() || _sig.is_empty() { return false; }
    let Some(bytes) = base64url_decode(payload) else { return false };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes)
    else { return false };
    if let Some(tok) = v["tok"].as_str() {
        if tok != "hideout" { return false; }
    }
    match v["exp"].as_i64() {
        Some(exp) => exp > now_unix,
        None => false,
    }
}
fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    }
    let bytes = input.trim_end_matches('=').as_bytes();
    if bytes.len() % 4 == 1 { return None; }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut acc = 0u32;
        for &c in chunk { acc = (acc << 6) | val(c)?; }
        let shift = (4 - chunk.len()) * 6;
        acc <<= shift;
        out.push((acc >> 16) as u8);
        if chunk.len() > 2 { out.push((acc >> 8) as u8); }
        if chunk.len() > 3 { out.push(acc as u8); }
    }
    Some(out)
}
impl Listing {
    /// Travel to Hideout exists only where the trade site shows
    /// it: securable instant-buyout listing, not gone, carrying
    /// a live hideout token. In-person/whisper listings, bulk
    /// exchange offers and expired tokens get no button.
    pub fn can_travel_to_hideout(&self, now_unix: i64) -> bool {
        self.can_travel_to_hideout_for(now_unix, "")
    }
    /// Own listings carry a token too, but GGG rejects travel
    /// with HTTP 400 "You cannot secure items that you are
    /// selling yourself" (Leonardo log 2026-12-24). The site
    /// hides the button there, so we hide it by account name.
    /// Own listing, labelled "Yours" in the list and quick
    /// view. Account name is the logged-in profile name; with
    /// no known account nothing is claimed as own.
    pub fn is_own(&self, account: &str) -> bool {
        !account.trim().is_empty() && !self.seller.trim().is_empty()
            && self.seller.trim().eq_ignore_ascii_case(account.trim())
    }
    pub fn can_travel_to_hideout_for(&self, now_unix: i64,
                                     account: &str) -> bool {
        // Seller hideout only: travel needs a known account so
        // an own listing can never slip through unlabeled.
        self.instant_buyout && !self.gone
            && hideout_token_valid(&self.hideout_token, now_unix)
            && !account.trim().is_empty()
            && !self.is_own(account)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Estimate {
    pub suggested: f64, pub quick: f64, pub fair: f64, pub patient: f64,
    pub sell_chance: u32, pub expected: String,
    /// Dominant listing currency: display follows it, never forced
    /// Divine. Amounts are in this currency.
    #[serde(default)] pub currency: String,
    #[serde(default)] pub suggested_amount: f64,
    #[serde(default)] pub quick_amount: f64,
    #[serde(default)] pub fair_amount: f64,
    #[serde(default)] pub patient_amount: f64,
    pub valid: usize, pub ignored: usize, pub confidence: String,
    /// Explanation when the cheapest visible listing was not used
    /// as the quick-sale anchor (likely bait), shown in Why.
    #[serde(default)] pub note: String,
    /// Spent tablet under 10 uses: listing prices weighted
    /// by item uses over listing uses, labelled on screen.
    #[serde(default)] pub uses_adjusted: bool,
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() { return 0.0; }
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 { v[n/2] } else { (v[n/2-1] + v[n/2]) / 2.0 }
}

/// Why a listing is not comparable to the checked item, if so.
/// Fate Nail screenshot: exact Pearl Ring cast+chaos returned 3
/// Breach-caster rings (Essence of the Breach +20 Maximum Quality,
/// implicit 14 / explicit 28 cast, quality boosted past the roll
/// range) at 65/100/111 Divine. Leonardo ring has no quality and
/// rings like his trade around 50 Chaos. Those listings must never
/// price his item.
pub fn noncomparable_reason(item: &Item, listing: &Listing) -> Option<&'static str> {
    let li = &listing.item;
    if li.is_empty() { return None; }
    let lines: Vec<String> = li.implicit_mods.iter().cloned()
        .chain(li.explicit_all()).collect();
    let user_max_quality = item.modifiers.iter()
        .any(|m| m.name.to_lowercase().contains("maximum quality"));
    if !user_max_quality && lines.iter()
        .any(|l| l.to_lowercase().contains("maximum quality")) {
        return Some("maximum quality essence, user item has none");
    }
    // Lineage support exact variant (audit 2026-12-28):
    // the poe.ninja lineage rate is one generic number per
    // name, no level, quality, sockets or corrupted split.
    // The fresh instant estimate must price the exact
    // variant in hand, never a corrupted or levelled
    // sibling the Any filters let through. Skill gems keep
    // the approved min rule, level 21 still compares to 20.
    if item.is_lineage_gem() {
        let name_ok = li.name.eq_ignore_ascii_case(&item.name)
            || li.base.eq_ignore_ascii_case(&item.name);
        if !name_ok { return Some("lineage different gem"); }
        if li.corrupted != item.corrupted
            || li.twice_corrupted != item.twice_corrupted {
            return Some("lineage corrupted variant");
        }
        if let Some(level) = item.gem_level {
            if li.gem_level() != Some(level) {
                return Some("lineage level variant");
            }
        }
        if li.gem_quality().unwrap_or(0) != item.quality.unwrap_or(0) {
            return Some("lineage quality variant");
        }
        if li.gem_sockets().unwrap_or(0) != item.sockets {
            return Some("lineage sockets variant");
        }
    }
    // Catalyst quality alone never excludes, and neither does a
    // roll above the checked item's tier range: the search mins
    // already gate comparability, and a listing with a better
    // tier (ES 95 vs our T2 71-79) or catalyst-boosted roll is
    // the comparable market. The old beyond-range exclusion
    // dropped 5 of 6 Honour amulet listings on Leonardo's PC
    // (log 2026-12-24 21:31, v0.1.69), leaving only the stale
    // 15 Chaos 4d listing to suggest 14 Chaos beside fresh
    // 4/5 Divine listings. Only Maximum Quality essence above
    // (Breach rings) is a different item class.
    None
}
pub fn comparable_listings(item: &Item, listings: &[Listing]) -> Vec<Listing> {
    listings.iter().filter(|l| {
        match noncomparable_reason(item, l) {
            Some(reason) => {
                crate::log::log(&format!(
                    "listing excluded noncomparable name={} amount={} currency={} reason={reason}",
                    l.item.name, l.amount, l.currency));
                false
            }
            None => true,
        }
    }).cloned().collect()
}
/// Estimate only from comparable listings. Even 1 to 3 comparable
/// listings give a suggested price (low confidence): Leonardo
/// v0.1.62, items with visible listings must recommend a price,
/// the old fewer-than-4 threshold silently withheld it.
/// Asking-price listings count: official trade proof 2026-12-24,
/// Pearl cast/chaos cheapest 1-5 Exalted asking while securable
/// instant-only showed 3 Breach rings at 65/100/111 Divine.
/// Gem headline: fresh instant estimate first, generic
/// poe.ninja lineage rate only as fallback when no usable
/// instant sample exists. The generic rate has no variant
/// split and can sit above the cheapest fresh comparable,
/// which Suggested must never do (audit 2026-12-28).
/// Returns (amount, currency, from_estimate).
pub fn gem_headline(estimate: Option<&Estimate>,
                    currency_price: Option<&(f64, String)>)
    -> Option<(f64, String, bool)> {
    if let Some(est) = estimate {
        return Some((est.suggested_amount, est.currency.clone(), true));
    }
    currency_price.map(|(amount, cur)| (*amount, cur.clone(), false))
}
pub fn estimate_comparable(item: &Item, listings: &[Listing]) -> Option<Estimate> {
    let comparable = comparable_listings(item, listings);
    let usable = comparable.iter()
        .filter(|l| l.price_divine.is_finite() && l.price_divine > 0.0).count();
    if comparable.len() > 3 && usable * 2 < comparable.len() {
        crate::log::log("estimate withheld: mostly unpriced listings");
        return None;
    }
    if usable == 0 {
        crate::log::log(&format!(
            "estimate withheld: 0 comparable listings of {} fetched",
            listings.len()));
        return None;
    }
    // Spent tablet uses weighting (Leonardo 2026-12-27):
    // query stays min uses so the search never zeroes, but
    // a 5-use tablet beside 10-use listings priced as full
    // in every engine. Weight each listing price by item
    // uses over listing uses, capped at 1 so it never
    // inflates, labelled adjusted by uses on screen.
    // Tablet at 10 uses is untouched. Unique tablets carry
    // fixed uses intrinsic to the unique (The Grand Project
    // always 1 use, Leonardo photo 2027-01-02): every
    // comparable listing has the same count, so adjusting
    // only mislabels the normal undercut. A normal spent
    // tablet adjusts only when a listing with strictly
    // more uses is proven in the sample; same or fewer
    // uses never triggers the label or drops unknown-uses
    // listings. When adjustment is proven, listings with
    // no readable uses leave the sample, never a guess.
    let item_uses = if item.rarity != "Unique"
        && (item.item_class == "Tablets"
            || item.base.trim().ends_with(" Tablet")) {
        item.tablet_uses()
    } else { None };
    if let Some(uses) = item_uses.filter(|u| *u > 0.0 && *u < 10.0) {
        let known: Vec<Listing> = comparable.iter()
            .filter(|l| l.item.uses_remaining()
                .map(|u| u > 0.0).unwrap_or(false))
            .cloned().collect();
        let proven_more = known.iter().any(|l| l.item
            .uses_remaining().map(|u| u > uses).unwrap_or(false));
        if proven_more {
            let weighted: Vec<Listing> = known.into_iter().map(|mut l| {
                let listing_uses = l.item.uses_remaining()
                    .unwrap_or(uses);
                let ratio = (uses / listing_uses).min(1.0);
                l.price_divine *= ratio;
                l.amount *= ratio;
                l
            }).collect();
            let mut est = estimate(&weighted)?;
            est.uses_adjusted = true;
            if est.note.is_empty() {
                est.note = format!(
                    "Adjusted by uses: {uses:.0} {} remaining, listing prices weighted by uses.",
                    if (uses - 1.0).abs() < f64::EPSILON {
                        "use" } else { "uses" });
            }
            return Some(est);
        }
    }
    estimate(&comparable)
}

/// Age weight for fair value: a listing from the last hours is
/// the live market. An old cheap listing is different evidence:
/// if it is comparable, securable and still unsold, it is a
/// ceiling, because pricing above it cannot sell while a buyer
/// can take the cheaper one instead (Leonardo, Honour amulet
/// 2026-12-25: 5 Chaos 2d, 15 Chaos 4d and 1 Divine 7d beside
/// fresh 4/5/5 Divine, Suggested 4.2 Divine cannot sell).
fn age_weight(age_minutes: f64) -> f64 {
    if age_minutes <= 360.0 { 3.0 }
    else if age_minutes <= 1440.0 { 2.0 }
    else if age_minutes <= 4320.0 { 1.0 }
    else { 0.5 }
}
/// Weighted median: smallest price whose cumulative weight
/// reaches half the total, averaging with the next price on an
/// exact half so equal-weight samples keep the classic median.
fn weighted_median(mut rows: Vec<(f64, f64)>) -> f64 {
    if rows.is_empty() { return 0.0; }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = rows.iter().map(|r| r.1).sum();
    let half = total / 2.0;
    let mut cum = 0.0;
    for i in 0..rows.len() {
        cum += rows[i].1;
        if cum >= half - 1e-9 {
            if (cum - half).abs() < 1e-9 && i + 1 < rows.len() {
                return (rows[i].0 + rows[i + 1].0) / 2.0;
            }
            return rows[i].0;
        }
    }
    rows[rows.len() - 1].0
}

/// Suggested price built to actually sell. Listings arrive in
/// seller currency and are compared converted to Divine, so a
/// 5 Chaos listing and a 4 Divine listing sit on one scale.
/// Fresh listings anchor the market, fair value is an
/// age-and-instant weighted median, and a just-listed isolated
/// far-under listing can be bait. But an unsold comparable
/// securable listing at least a day old caps fair and suggested
/// below itself: it is executable, so far-under alone is not
/// proof of bait. Only noncomparable listings (filtered by
/// estimate_comparable), gone listings and non-instant asking
/// listings are exempt from that ceiling. Display currency
/// follows the dominant listing currency of the pricing
/// sample, or a far-below-market unsold ceiling when it caps.
pub fn estimate(listings: &[Listing]) -> Option<Estimate> {
    let mut ignored = 0usize;
    // One vote per seller, cheapest price (Guia behaviour):
    // same seller at 10, 11 and 12 Divine is one market voice.
    let mut pool: Vec<&Listing> = Vec::new();
    for l in listings {
        if l.gone || !l.price_divine.is_finite() || l.price_divine <= 0.0 { ignored += 1; continue; }
        if let Some(e) = pool.iter_mut().find(|e| e.seller == l.seller && !l.seller.is_empty()) {
            ignored += 1;
            if l.price_divine < e.price_divine { *e = l; }
            continue;
        }
        pool.push(l);
    }
    if pool.is_empty() { return None; }
    // Unsold ceiling candidate: cheapest comparable listing in
    // the whole pool, securable/instant, not gone, listed at
    // least a day ago. Live Honour proof 2026-12-25: the three
    // cheap rows are Stellar Amulets meeting every checked min
    // with equal or better rolls and stronger extra mods (cast
    // speed plus resistance against his unchecked life regen),
    // method psapi with a gold fee, so they are buyable, not
    // bait and not noncomparable.
    let pool_cheapest = pool.iter().map(|l| l.price_divine)
        .fold(f64::INFINITY, f64::min);
    let unsold_ceiling: Option<&Listing> = pool.iter().copied()
        .filter(|l| l.instant_buyout && !l.gone
            && l.age_minutes >= 1440.0
            && l.price_divine <= pool_cheapest * 1.000_001)
        .min_by(|a, b| a.price_divine.total_cmp(&b.price_divine));
    // Stale listings are unsold for a reason. With two or more
    // fresh (<=3d) listings they leave the sample; alone they
    // still price the item rather than inventing nothing.
    let fresh: Vec<&&Listing> = pool.iter().filter(|l| l.age_minutes <= 4320.0).collect();
    let base: Vec<&&Listing> = if fresh.len() >= 2 {
        ignored += pool.len() - fresh.len();
        fresh
    } else { pool.iter().collect() };
    // Remove inflated: above 2.5x the base median (35 Divine
    // beside a 4-5 Divine fresh cluster never sets fair value).
    let med = median(base.iter().map(|l| l.price_divine).collect());
    let mut valid: Vec<&&Listing> = Vec::new();
    for l in base {
        if med > 0.0 && l.price_divine > med * 2.5 { ignored += 1; } else { valid.push(l); }
    }
    if valid.is_empty() { return None; }
    // Bait: a just-listed isolated listing far under the next
    // one and far under the sample median can be price fixing.
    // It leaves the sample and the note says so. An unsold
    // securable listing a day old is never bait by distance
    // alone, it caps the estimate below instead.
    let sample_med = median(valid.iter().map(|l| l.price_divine).collect());
    let mut note = String::new();
    loop {
        let mut fresh_sorted: Vec<&&Listing> = valid.iter()
            .filter(|l| l.age_minutes <= 4320.0).copied().collect();
        if fresh_sorted.is_empty() { fresh_sorted = valid.clone(); }
        fresh_sorted.sort_by(|a, b| a.price_divine.total_cmp(&b.price_divine));
        if fresh_sorted.len() < 3 { break; }
        let (cheapest, next) = (fresh_sorted[0], fresh_sorted[1]);
        if cheapest.instant_buyout && cheapest.age_minutes >= 1440.0 {
            break;
        }
        // A cheap cluster is not bait even when one seller
        // holds the copies: 10/12/15 Divine from one seller
        // collapses to one vote, but the 12 and 15 rows prove
        // 10 is a real market level, not an isolated fix.
        let support = listings.iter().filter(|l| {
            l.price_divine >= cheapest.price_divine
                && l.price_divine <= cheapest.price_divine * 1.6
                && l.age_minutes <= 4320.0 && !l.gone
        }).count();
        if support >= 3 { break; }
        if cheapest.price_divine < next.price_divine * 0.5
            && cheapest.price_divine < sample_med * 0.5 {
            note = format!(
                "Cheapest listing at {:.3} Divine ignored as likely bait, far under the next listing. Quick is anchored under the next valid listing instead.",
                cheapest.price_divine);
            ignored += 1;
            let drop_key = (cheapest.seller.clone(), cheapest.price_divine);
            valid.retain(|l| !(l.seller == drop_key.0
                && (l.price_divine - drop_key.1).abs() < 1e-9));
            if valid.is_empty() { return None; }
        } else { break; }
    }
    // Fresh market anchor: cheapest remaining fresh comparable.
    let mut fresh_valid: Vec<&&Listing> = valid.iter()
        .filter(|l| l.age_minutes <= 4320.0).copied().collect();
    if fresh_valid.is_empty() { fresh_valid = valid.clone(); }
    fresh_valid.sort_by(|a, b| a.price_divine.total_cmp(&b.price_divine));
    let anchor_listing = fresh_valid[0];
    let anchor = anchor_listing.price_divine;
    let cheapest = anchor;
    // Aspirational tail out of the pricing sample: listings
    // above 2.5x the cheapest valid comparable are asking
    // prices nobody has taken while the cheap cluster sits
    // there, and a median over them reads Fair far above the
    // market that actually sells (Leonardo Eagle Grasp
    // 2026-12-26: 10/12/15 Divine cluster beside 49/100/120/
    // 123, Fair read 100). The tail stays visible in the
    // listing rows, it just never prices the item.
    // The tail is measured from the cheapest fresh listing
    // that is not the unsold ceiling itself: a stale 5 Chaos
    // ceiling beside a fresh 4-5 Divine cluster must cap the
    // estimate with its note, not delete the cluster.
    let tail_anchor = fresh_valid.iter()
        .filter(|l| !unsold_ceiling.map(|c| {
            c.seller == l.seller
                && (c.price_divine - l.price_divine).abs() < 1e-9
        }).unwrap_or(false))
        .map(|l| l.price_divine).next().unwrap_or(anchor);
    let before_tail = valid.len();
    valid.retain(|l| l.price_divine <= tail_anchor * 2.5);
    if valid.is_empty() { valid.push(&anchor_listing); }
    ignored += before_tail - valid.len();
    fresh_valid.retain(|l| l.price_divine <= tail_anchor * 2.5);
    let prices: Vec<f64> = valid.iter().map(|l| l.price_divine).collect();
    // Fair: instant buyout is executable now (double), asking
    // needs a whisper; fresher listings weigh more (age_weight).
    let mut fair = weighted_median(valid.iter().map(|l| {
        (l.price_divine,
         age_weight(l.age_minutes) * if l.instant_buyout { 2.0 } else { 1.0 })
    }).collect());
    let demand = valid.iter().filter(|l| l.in_demand || l.gone).count() as f64;
    let demand_boost = (demand / valid.len() as f64).min(0.5);
    // A fresh cluster (two or more fresh listings within 1.6x of
    // the anchor) floors the suggestion at 88% of the anchor,
    // unless an unsold cheaper comparable caps it below.
    let cluster = fresh_valid.iter()
        .filter(|l| l.price_divine <= anchor * 1.6).count() >= 2;
    if cluster { fair = fair.max(anchor * 0.97); }
    // Scale-aware: values are in Divine, a 10 Exalted ring is 0.034
    // Divine. Never floor to 1; round relative to magnitude.
    // Suggested never sits above the cheapest valid fresh
    // comparable: while that listing is buyable, pricing over
    // it does not sell (Eagle Grasp Suggested 11 over the
    // 10 Divine listing, ring Suggested 104 over 99). It
    // matches or undercuts the anchor, Quick strictly below.
    let mut suggested = (fair * (0.91 + demand_boost * 0.06)).min(anchor);
    if cluster { suggested = suggested.max(anchor * 0.88); }
    if suggested >= fair {
        suggested = (fair * 0.91).max(if cluster { anchor * 0.88 } else { 0.0 });
    }
    let quick_cap = (anchor * 0.95).min(suggested * 0.92);
    let floor = (fair * 0.70).min(quick_cap);
    let mut quick = (fair * 0.83).clamp(floor, quick_cap);
    let mut patient = fair * 1.17;
    if fair > 0.0 && (suggested > fair * 3.0 || suggested <= 0.0) {
        crate::log::log(&format!("estimate sanity clamp suggested={suggested} fair={fair} median={med}"));
        suggested = fair * 0.91;
        quick = quick.min(suggested * 0.92).min(anchor * 0.95);
    }
    patient = patient.clamp(fair * 1.01, fair * 3.0);
    let fair_before_cap = fair;
    // Unsold ceiling wins over the fresh cluster: while the
    // cheaper comparable securable listing remains available
    // unsold, fair cannot read above it and suggested must
    // undercut it to sell. Quick undercuts further.
    let mut capped_by_unsold = false;
    if let Some(ceiling) = unsold_ceiling {
        if fair > ceiling.price_divine {
            fair = ceiling.price_divine;
            suggested = suggested.min(ceiling.price_divine * 0.95);
            quick = quick.min(ceiling.price_divine * 0.86)
                .min(suggested * 0.92);
            patient = fair * 1.17;
            capped_by_unsold = true;
            let amount = if (ceiling.amount - ceiling.amount.round()).abs() < 1e-9 {
                format!("{:.0}", ceiling.amount)
            } else { format!("{:.1}", ceiling.amount) };
            note = format!(
                "Suggested capped below the cheapest unsold comparable instant listing at {amount} {}, listed {:.0}d ago. Pricing above it would not sell while it remains available.",
                ceiling.currency, (ceiling.age_minutes / 1440.0).round().max(1.0));
            crate::log::log(&format!(
                "estimate unsold ceiling amount={} currency={} price_divine={:.4} age_minutes={:.0} instant={} seller={}",
                ceiling.amount, ceiling.currency, ceiling.price_divine,
                ceiling.age_minutes, ceiling.instant_buyout, ceiling.seller));
        }
    }
    let round_rel = |v: f64| if v >= 10.0 { v.round() }
        else if v >= 1.0 { (v * 10.0).round() / 10.0 }
        else if v >= 0.01 { (v * 1000.0).round() / 1000.0 }
        else { (v * 100000.0).round() / 100000.0 };
    let step_rel = |v: f64| if v >= 10.0 { 1.0 }
        else if v >= 1.0 { 0.1 }
        else if v >= 0.01 { 0.001 } else { 0.00001 };
    // Rounding must never break quick < suggested < fair < patient
    // or lift Quick to/above the cheapest anchor.
    let fair_r = round_rel(fair);
    let patient = round_rel(patient).max(fair_r + step_rel(fair_r));
    let suggested = round_rel(suggested)
        .min(fair_r - step_rel(fair_r)).min(anchor);
    let quick = round_rel(quick)
        .min(suggested - step_rel(suggested))
        .min(anchor - step_rel(anchor));
    let chance = (78.0 + demand_boost * 30.0).min(94.0) as u32;
    // Display currency follows the dominant listing currency
    // of the pricing sample, the denomination the market
    // actually trades in (Leonardo 2026-12-27, Godless
    // Resolve waystone: rows at 28/29/30 Chaos Orb, Suggested
    // read 400 Exalted). The old anchor rule let one
    // marginally cheaper 400 Exalted listing flip a Chaos
    // market to Exalted. The sample here is already the
    // cleaned one (one vote per seller, bait and aspirational
    // tail out, stale rows out when fresh ones exist), so a
    // stale Chaos tail cannot outvote a fresh Divine market.
    // Ties keep the anchor currency. The one exception is an
    // unsold ceiling far below the fresh market (Honour
    // amulet: 5 Chaos unsold beside 4/5 Divine): the
    // suggestion undercuts that ceiling, so it reads in the
    // ceiling currency, never a fraction of a Divine. A
    // ceiling at market level does not flip denomination.
    let dominant_currency = {
        let mut counts: Vec<(&str, usize)> = Vec::new();
        for l in &valid {
            match counts.iter_mut().find(|(c, _)| *c == l.currency) {
                Some((_, n)) => *n += 1,
                None => counts.push((l.currency.as_str(), 1)),
            }
        }
        let best = counts.iter().map(|(_, n)| *n).max().unwrap_or(0);
        if counts.iter().any(|(c, n)| *n == best
            && *c == anchor_listing.currency) {
            anchor_listing.currency.clone()
        } else {
            counts.iter().find(|(_, n)| *n == best)
                .map(|(c, _)| c.to_string())
                .unwrap_or_else(|| anchor_listing.currency.clone())
        }
    };
    let currency = if capped_by_unsold
        && unsold_ceiling.map(|c| c.price_divine < fair_before_cap * 0.5)
            .unwrap_or(false) {
        unsold_ceiling.map(|l| l.currency.clone())
            .unwrap_or(dominant_currency)
    } else { dominant_currency };
    let units_per_divine = if currency == "divine" { 1.0 } else {
        median(pool.iter()
            .filter(|l| l.currency == currency && l.price_divine > 0.0 && l.amount > 0.0)
            .map(|l| l.amount / l.price_divine).collect())
    };
    let factor = if units_per_divine > 0.0 { units_per_divine } else { 1.0 };
    let amt = |v: f64| { let a = v * factor;
        if a >= 10.0 { a.round() }
        else if a >= 1.0 { (a * 10.0).round() / 10.0 }
        else if a >= 0.01 { (a * 1000.0).round() / 1000.0 }
        else { (a * 100000.0).round() / 100000.0 } };
    // Same invariant in DISPLAY currency after conversion rounding:
    // 28.5 Divine-equivalent must not round to a Quick at/above a
    // 30 listing, and amounts stay strictly ordered.
    let fair_amount = amt(fair_r);
    let step_amt = if fair_amount >= 10.0 { 1.0 }
        else if fair_amount >= 1.0 { 0.1 }
        else if fair_amount >= 0.01 { 0.001 } else { 0.00001 };
    let patient_amount = amt(patient).max(fair_amount + step_amt);
    let anchor_amount = anchor * factor;
    let suggested_amount = amt(suggested)
        .min(fair_amount - step_amt)
        .min((anchor_amount / step_amt).floor() * step_amt);
    let quick_amount = amt(quick)
        .min(suggested_amount - step_amt)
        .min(((anchor_amount - step_amt) / step_amt).floor() * step_amt);
    crate::log::log(&format!(
        "estimate summary listings={} valid_prices={} fresh_anchor={anchor:.4} cluster={cluster} capped_by_unsold={capped_by_unsold} fair={fair:.4} currency={currency} units_per_divine={factor:.4} outputs quick={quick:.4} suggested={suggested:.4} fair={fair_r:.4} patient={patient:.4} amounts quick={quick_amount} suggested={suggested_amount} fair={fair_amount} patient={patient_amount} note={note:?}",
        listings.iter().filter(|l| l.price_divine.is_finite() && l.price_divine > 0.0).count(), prices.len()));
    let _ = cheapest;
    let ceiling_in_valid = unsold_ceiling.map(|c| valid.iter()
        .any(|l| l.seller == c.seller
            && (l.price_divine - c.price_divine).abs() < 1e-9))
        .unwrap_or(false);
    let valid_count = valid.len()
        + if capped_by_unsold && !ceiling_in_valid { 1 } else { 0 };
    let ignored_count = if capped_by_unsold && !ceiling_in_valid {
        ignored.saturating_sub(1)
    } else { ignored };
    Some(Estimate {
        suggested, quick, fair: fair_r, patient,
        sell_chance: chance,
        expected: if chance >= 88 { "likely within 2h".into() } else { "likely within a day".into() },
        valid: valid_count, ignored: ignored_count,
        confidence: {
            let mut ps = prices.clone(); ps.sort_by(|a,b| a.total_cmp(b));
            let spread = if ps.len() >= 2 && ps[0] > 0.0 { ps[ps.len()-1] / ps[0] } else { 1.0 };
            if valid_count >= 8 && spread <= 2.0 { "high".into() }
            else if valid_count >= 4 && spread <= 4.0 { "medium".into() }
            else { "low".into() }
        },
        suggested_amount, quick_amount,
        fair_amount, patient_amount, currency, note,
        uses_adjusted: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn l(price: f64, age: f64, seller: &str) -> Listing {
        Listing { price_divine: price, amount: price, currency: "divine".into(), age_minutes: age, bulk_have: 0.0, bulk_want: 0.0,
            instant_buyout: true, in_demand: false, gone: false, seller: seller.into(), stock: 0.0, count: 1, id: seller.into(), icon: String::new(), item: ListingItem::default(), hideout_token: String::new() }
    }
    #[test] fn lineage_exact_variant_and_headline() {
        let item = crate::parser::parse_item(
            "Item Class: Support Gems\nRarity: Gem\nLundara's Gale\n--------\nSupport, Lineage, Spell\nLevel: 1\n--------\nRequires: Level 65");
        assert!(item.is_lineage_gem());
        let row = |price: f64, seller: &str, level: u32,
                   quality: u32, corrupted: bool| {
            let mut r = l(price, 10.0, seller);
            r.item.name = "Lundara's Gale".into();
            r.item.base = "Lundara's Gale".into();
            r.item.properties = vec![
                format!("Level: {level}"),
                format!("Quality: +{quality}%")];
            r.item.corrupted = corrupted;
            r
        };
        let rows = vec![
            row(5.0, "a", 1, 0, false), row(6.0, "b", 1, 0, false),
            row(1.0, "cheap-corrupted", 1, 0, true),
            row(2.0, "levelled", 2, 0, false),
            row(3.0, "quality", 1, 20, false)];
        let est = estimate_comparable(&item, &rows).unwrap();
        assert!(est.suggested <= 5.0 && est.suggested > 3.0,
            "exact variant only: {est:?}");
        // Fresh estimate beats generic ninja rate headline.
        let generic = (99.0, "divine".to_string());
        let (amt, _cur, from_est) =
            gem_headline(Some(&est), Some(&generic)).unwrap();
        assert!(from_est && amt < 99.0);
        let (amt, _cur, from_est) =
            gem_headline(None, Some(&generic)).unwrap();
        assert!(!from_est && amt == 99.0);
    }
    #[test] fn estimate_ignores_nonfinite_prices() {
        let rows = vec![l(f64::INFINITY, 10.0, "inf"),
            l(f64::NAN, 10.0, "nan"), l(5.0, 10.0, "a"),
            l(6.0, 10.0, "b")];
        let e = estimate(&rows).unwrap();
        assert!(e.suggested.is_finite() && e.suggested <= 5.0);
        assert_eq!(e.ignored, 2);
    }
    #[test] fn estimate_gone_and_tiny_never_negative() {
        let mut gone = l(1.0, 10.0, "gone"); gone.gone = true;
        let rows = vec![gone, l(5.0, 10.0, "a"), l(6.0, 10.0, "b")];
        assert!(estimate(&rows).unwrap().suggested > 1.0);
        let tiny: Vec<Listing> = [0.00014, 0.00016, 0.00018]
            .iter().enumerate()
            .map(|(i, p)| l(*p, 10.0, &format!("t{i}"))).collect();
        let e = estimate(&tiny).unwrap();
        assert!(e.quick > 0.0 && e.suggested > 0.0
            && e.quick_amount > 0.0 && e.suggested_amount > 0.0, "{e:?}");
    }
    #[test] fn group_listings_same_seller_and_fetch_more() {
        let rows = vec![l(5.0, 10.0, "a"), l(5.0, 20.0, "a"),
            l(6.0, 10.0, "b"), l(7.0, 10.0, "b"), l(8.0, 10.0, "c")];
        let counts = grouped_counts(&rows);
        let g = group_listings(rows);
        assert_eq!(counts, g.iter().map(|r| r.count).collect::<Vec<_>>());
        assert_eq!(g.len(), 3, "{g:?}");
        assert_eq!(g[0].count, 2);
        assert_eq!(g[1].count, 2, "last two rows group at any price");
        assert!(need_more_pages(&counts, 20, 100));
        assert!(!need_more_pages(&counts, 100, 100));
    }
    #[test] fn listings_sort_by_converted_value_all_currencies() {
        // Leonardo photo 2027-01-01 plus every common
        // denomination on one Divine scale. Rates baked
        // into price_divine at parse: chaos 19.425/divine,
        // exalted 325/divine, chance 0.002 divine each.
        let row = |price_divine: f64, amount: f64, cur: &str, seller: &str| {
            let mut r = l(price_divine, 10.0, seller);
            r.amount = amount; r.currency = cur.into(); r
        };
        let rows = vec![
            row(4.0, 4.0, "divine", "divine4"),
            row(62.0 / 19.425, 62.0, "chaos", "chaos62"),
            row(68.0 / 19.425, 68.0, "chaos", "chaos68"),
            row(1000.0 / 325.0, 1000.0, "exalted", "exalted1000"),
            row(0.2, 100.0, "chance", "chance100"),
            row(0.0, 1.0, "mirror", "unknown"),
            row(0.0, 2.0, "unknown-orb", "unknown2"),
        ];
        let g = group_listings(rows);
        let order: Vec<&str> = g.iter().map(|r| r.seller.as_str()).collect();
        assert_eq!(order, vec!["chance100", "exalted1000", "chaos62",
            "chaos68", "divine4", "unknown", "unknown2"],
            "converted order, unpriced last in GGG order: {g:?}");
    }
    #[test] fn travel_only_securable_live_hideout_token() {
        // JWT payload {"tok":"hideout","exp":2000000000}.
        let live = "e30.eyJ0b2siOiJoaWRlb3V0IiwiZXhwIjoyMDAwMDAwMDAwfQ.sig";
        let whisper = "e30.eyJ0b2siOiJ3aGlzcGVyIiwiZXhwIjoyMDAwMDAwMDAwfQ.sig";
        let expired = "e30.eyJ0b2siOiJoaWRlb3V0IiwiZXhwIjoxMDAwMDAwMDAwfQ.sig";
        let now = 1_700_000_000;
        assert!(hideout_token_valid(live, now));
        assert!(!hideout_token_valid(whisper, now));
        assert!(!hideout_token_valid(expired, now));
        assert!(!hideout_token_valid("", now));
        assert!(!hideout_token_valid("not-a-jwt", now));
        let mut listing = l(5.0, 10.0, "seller");
        assert!(!listing.can_travel_to_hideout(now), "no token, no button");
        listing.hideout_token = live.into();
        // Seller hideout only: known account, not own listing.
        assert!(!listing.can_travel_to_hideout(now),
            "unknown account never travels");
        assert!(listing.can_travel_to_hideout_for(now, "buyer#1234"));
        assert!(!listing.is_own("buyer#1234"));
        assert!(listing.is_own("SELLER"), "own label Yours, case-insensitive");
        assert!(!listing.can_travel_to_hideout_for(now, "seller"),
            "own listing never travels");
        assert!(!listing.is_own(""), "no account, no Yours claim");
        listing.instant_buyout = false;
        assert!(!listing.can_travel_to_hideout_for(now, "buyer#1234"),
            "in-person never travels");
        listing.instant_buyout = true;
        listing.gone = true;
        assert!(!listing.can_travel_to_hideout_for(now, "buyer#1234"));
        // Token never leaks through Debug or serialization.
        assert!(!format!("{listing:?}").contains(live));
        assert!(!serde_json::to_string(&listing).unwrap().contains(live));
    }
    #[test] fn eagle_grasp_photo_suggested_and_fair() {
        // Leonardo photo 2026-12-26: 12 matched, Suggested 11,
        // Quick 9, Fair 100 beside 4/10/12/15/15 Divine.
        let rows = [(4.0,360.0),(10.0,240.0),(12.0,360.0),
            (15.0,60.0),(15.0,10080.0),(49.0,4320.0),
            (100.0,120.0),(120.0,15.0),(123.0,1440.0),
            (220.0,240.0),(230.0,12960.0),(355.0,15.0)];
        let v: Vec<Listing> = rows.iter().enumerate()
            .map(|(i,(p,a))| l(*p,*a,&format!("s{i}"))).collect();
        let e = estimate(&v).unwrap();
        assert!(e.fair <= 15.0, "fair from cheap cluster: {e:?}");
        assert!(e.suggested <= 10.0, "suggested sells: {e:?}");
        assert!(e.quick < e.suggested, "{e:?}");
    }
    #[test] fn suggested_never_above_cheapest_valid() {
        // Ring audit 2026-12-26: 99/100/120 Divine comparables
        // suggested 104, above the cheapest buyable listing.
        let v: Vec<Listing> = [99.0,100.0,120.0].iter().enumerate()
            .map(|(i,p)| l(*p, 120.0, &format!("s{i}"))).collect();
        let e = estimate(&v).unwrap();
        assert!(e.suggested <= 99.0 && e.suggested_amount <= 99.0, "{e:?}");
        assert!(e.fair <= 100.0 && e.quick < e.suggested, "{e:?}");
        // Same seller escalating 10/12/15 is one vote; the tail
        // must not drag Fair to 100 either.
        let mut rows = vec![l(4.0,360.0,"bait"), l(10.0,240.0,"same"),
            l(12.0,360.0,"same"), l(15.0,60.0,"same"),
            l(49.0,4320.0,"t1"), l(100.0,120.0,"t2"),
            l(120.0,15.0,"t3"), l(123.0,1440.0,"t4")];
        rows.shrink_to_fit();
        let e = estimate(&rows).unwrap();
        assert!(e.fair <= 15.0 && e.suggested <= 10.0, "{e:?}");
    }
    #[test] fn inflated_and_duplicates_removed() {
        let mut v: Vec<Listing> = (0..8).map(|i| l(40.0 + i as f64, 60.0, &format!("s{i}"))).collect();
        v.push(l(500.0, 60.0, "inflated")); v.push(l(40.0, 60.0, "s0"));
        let e = estimate(&v).unwrap();
        assert!(e.fair < 60.0); assert!(e.ignored >= 2);
    }
    #[test] fn quick_below_fair_with_floor() {
        let v: Vec<Listing> = [39.0,42.0,44.0,46.0,48.0,50.0,52.0,54.0].iter().enumerate()
            .map(|(i,p)| l(*p, 30.0, &format!("s{i}"))).collect();
        let e = estimate(&v).unwrap();
        assert!(e.quick < e.suggested && e.suggested < e.fair && e.fair < e.patient, "{e:?}");
        assert!(e.quick >= e.fair * 0.65, "quick not desperation: {e:?}");
    }
    #[test] fn quick_below_cheapest_30_never_39() {
        // Leonardo live: a listing at 30, Quick showed 39.
        let v: Vec<Listing> = [30.0,45.0,47.0,49.0,51.0,53.0].iter().enumerate()
            .map(|(i,p)| l(*p, 30.0, &format!("s{i}"))).collect();
        let e = estimate(&v).unwrap();
        assert!(e.quick < 30.0 && e.quick_amount < 30.0, "{e:?}");
        assert!(e.quick < e.suggested && e.suggested < e.fair && e.fair < e.patient, "{e:?}");
        assert!(e.quick_amount < e.suggested_amount
            && e.suggested_amount < e.fair_amount
            && e.fair_amount < e.patient_amount, "{e:?}");
    }
    #[test] fn quick_below_cheapest_after_currency_rounding() {
        // Cheapest 30 Exalted, cluster far above: conversion and
        // integer rounding must not lift Quick to/above 30.
        let v: Vec<Listing> = [30.0,45.0,47.0,49.0,51.0].iter().enumerate().map(|(i,ex)| {
            let mut x=l(ex/292.0,30.0,&format!("s{i}")); x.amount=*ex; x.currency="exalted".into(); x
        }).collect();
        let e=estimate(&v).unwrap();
        assert_eq!(e.currency,"exalted");
        assert!(e.quick_amount < 30.0, "{e:?}");
        assert!(e.quick_amount < e.suggested_amount
            && e.suggested_amount < e.fair_amount
            && e.fair_amount < e.patient_amount, "{e:?}");
    }
    #[test] fn bait_cheapest_explained_not_silent() {
        let v: Vec<Listing> = [5.0,45.0,47.0,49.0,51.0].iter().enumerate()
            .map(|(i,p)| l(*p, 30.0, &format!("s{i}"))).collect();
        let e = estimate(&v).unwrap();
        assert!(!e.note.is_empty(), "{e:?}");
        assert!(e.quick < 45.0, "anchored under next valid: {e:?}");
    }
    #[test] fn stale_unsold_caps_asking_included() {
        let mut v: Vec<Listing> = (0..5).map(|i| l(20.0 + i as f64, 30.0, &format!("s{i}"))).collect();
        v.push(l(5.0, 99999.0, "old"));
        let e = estimate(&v).unwrap();
        assert!(e.fair <= 5.0 && e.suggested < 5.0 && e.quick < e.suggested,
            "unsold comparable securable at 5 caps suggestion: {e:?}");
        assert!(e.note.contains("capped below"), "{e:?}");
        // Asking-price market proof: 1-5 Exalted Pearl rings.
        let asking: Vec<Listing> = [1.0,2.0,3.0,4.0,5.0].iter().enumerate().map(|(i,ex)| {
            let mut x=l(ex/292.0,30.0,&format!("a{i}")); x.amount=*ex;
            x.currency="exalted".into(); x.instant_buyout=false; x }).collect();
        let e = estimate(&asking).unwrap();
        assert_eq!(e.currency,"exalted");
        assert!(e.suggested_amount < 5.0 && e.suggested < 0.1,
            "Fate Nail range Exalted, never Divine: {e:?}");
    }
    #[test] fn fate_nail_breach_quality_listings_never_price() {
        let item = crate::parser::parse_item("Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\n10(7-10)% increased Cast Speed\n{ Prefix Modifier \"Vile\" (Tier: 1) }\n36(35-40)% increased Chaos Damage\n{ Suffix Modifier \"of Legerdemain\" (Tier: 1) }\n20(19-20)% increased Cast Speed\n{ Suffix Modifier \"of the Yeti\" (Tier: 5) }\n+24(21-25)% to Cold Resistance\n{ Crafted Suffix Modifier \"of the Maelstrom\" (Tier: 3) }\n+34(31-35)% to Lightning Resistance");
        let mut spirit = l(65.0, 60.0, "spirit");
        spirit.item.name = "Spirit Loop".into();
        spirit.item.base = "Pearl Ring".into();
        spirit.item.implicit_mods = vec!["14% increased Cast Speed".into()];
        spirit.item.explicit_mods = vec!["+20% to Maximum Quality".into(),
            "36% increased Chaos Damage".into(), "28% increased Cast Speed".into()];
        assert!(noncomparable_reason(&item, &spirit).is_some());
        let inflated = vec![spirit.clone(),
            { let mut x = spirit.clone(); x.price_divine = 100.0; x.amount = 100.0; x.seller = "b".into(); x },
            { let mut x = spirit.clone(); x.price_divine = 111.0; x.amount = 111.0; x.seller = "c".into(); x }];
        assert!(estimate_comparable(&item, &inflated).is_none(),
            "3 noncomparable Divine rings never price Fate Nail");
        // Realistic comparable chaos sample prices in chaos.
        let mut sample = inflated;
        for (i, chaos) in [40.0, 45.0, 50.0, 55.0, 60.0].iter().enumerate() {
            let mut x = l(chaos / 23.57, 60.0, &format!("s{i}"));
            x.amount = *chaos; x.currency = "chaos".into();
            x.item.name = format!("Loop {i}"); x.item.base = "Pearl Ring".into();
            x.item.implicit_mods = vec!["10% increased Cast Speed".into()];
            x.item.explicit_mods = vec!["36% increased Chaos Damage".into(),
                "20% increased Cast Speed".into(), "+24% to Cold Resistance".into()];
            sample.push(x);
        }
        let e = estimate_comparable(&item, &sample).expect(&format!("comparable={:?}", comparable_listings(&item,&sample).iter().map(|l|(l.amount,l.currency.clone(),l.price_divine)).collect::<Vec<_>>()));
        assert_eq!(e.currency, "chaos", "{e:?}");
        assert!((30.0..=60.0).contains(&e.suggested_amount), "{e:?}");
    }
    #[test] fn pain_lash_belt_quality_listings_still_suggest() {
        // Pain Lash Ornate Belt: pseudo 106, crafted Explicit
        // Resistance magnitudes, 5 matched instant, first 8 Divine,
        // but no suggested price: every listing carried catalyst
        // quality and the jewellery filter excluded them all.
        let item = crate::parser::parse_item("Item Class: Belts\nRarity: Rare\nPain Lash\nOrnate Belt\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n10% reduced Charm Charges used\n{ Implicit Modifier }\nHas 2 Charm Slots\n{ Fractured Prefix Modifier (Tier: 4) }\n+113 to maximum Life\n{ Prefix Modifier (Tier: 1) }\n+110 to maximum Mana\n{ Crafted Prefix Modifier (Tier: 1) }\n28% increased Explicit Resistance Modifier magnitudes");
        let v: Vec<Listing> = [8.0, 9.0, 10.0, 12.0, 15.0].iter().enumerate().map(|(i, p)| {
            let mut x = l(*p, 4320.0, &format!("s{i}"));
            x.item.name = format!("Belt {i}"); x.item.base = "Ornate Belt".into();
            x.item.properties = vec!["Quality: +20%".into()];
            x.item.explicit_mods = vec!["+110 to maximum Mana".into()];
            x
        }).collect();
        let e = estimate_comparable(&item, &v).expect("5 belt listings must suggest");
        assert!(e.suggested > 0.0 && e.suggested_amount > 0.0, "{e:?}");
    }
    #[test] fn honour_amulet_unsold_cheap_caps_below_fresh_cluster() {
        // Leonardo 2026-12-25 correction: 5 Chaos 1d, 15 Chaos 4d
        // and 1 Divine 6d are comparable securable listings still
        // unsold beside fresh 4-5 Divine. Pricing above the
        // cheaper unsold ones cannot sell, so they cap the
        // suggestion below 5 Chaos instead of being called bait.
        let rate = 23.57; // chaos per divine
        let mk = |amount: f64, cur: &str, age: f64, seller: &str| {
            let price = if cur == "chaos" { amount / rate } else { amount };
            let mut x = l(price, age, seller);
            x.amount = amount; x.currency = cur.into(); x
        };
        let v = vec![
            mk(5.0, "chaos", 1440.0, "a"),
            mk(15.0, "chaos", 5760.0, "b"),
            mk(1.0, "divine", 8640.0, "c"),
            mk(4.0, "divine", 240.0, "d"),
            mk(5.0, "divine", 55.0, "e"),
            mk(35.0, "divine", 420.0, "f"),
        ];
        let e = estimate(&v).unwrap();
        assert_eq!(e.currency, "chaos", "ceiling currency: {e:?}");
        assert!(e.suggested_amount < 5.0 && e.quick_amount < e.suggested_amount,
            "undercut unsold 5 Chaos: {e:?}");
        assert!(e.fair_amount <= 5.0 && e.suggested < e.fair && e.fair < e.patient, "{e:?}");
        assert!(e.note.contains("capped below"), "ceiling explained: {e:?}");
        // Same cheap listings just listed, not unsold yet: both
        // isolated lows can be bait, suggestion anchors on 4 Divine.
        let v2 = vec![
            mk(5.0, "chaos", 60.0, "a"),
            mk(15.0, "chaos", 90.0, "b"),
            mk(4.0, "divine", 240.0, "d"),
            mk(5.0, "divine", 55.0, "e"),
        ];
        let e2 = estimate(&v2).unwrap();
        assert_eq!(e2.currency, "divine", "{e2:?}");
        assert!((3.2..=4.2).contains(&e2.suggested), "{e2:?}");
    }
    #[test] fn honour_better_tier_listings_are_comparable() {
        // Real pipeline from Leonardo's log v0.1.69: the 6 photo
        // listings carry rolls above his tier ranges (better ES /
        // evasion tiers, catalyst quality), so beyond-range
        // exclusion left only stale 15 Chaos and suggested 14.
        let item = crate::parser::parse_item("Item Class: Amulets\nRarity: Rare\nHonour Medallion\nStellar Amulet\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n+5(5-7) to all Attributes\n{ Prefix Modifier (Tier: 2) }\n42(39-44)% increased Evasion Rating\n{ Prefix Modifier (Tier: 2) }\n+72(71-79) to maximum Energy Shield\n{ Prefix Modifier (Tier: 4) }\n28(27-32)% increased Armour\n{ Suffix Modifier (Tier: 2) }\n+2 to Level of all Projectile Skills");
        let rate = 24.64;
        let mk = |amount: f64, cur: &str, age: f64, seller: &str| {
            let price = if cur == "chaos" { amount / rate } else { amount };
            let mut x = l(price, age, seller);
            x.amount = amount; x.currency = cur.into();
            x.item.name = format!("Amulet {seller}");
            x.item.base = "Stellar Amulet".into();
            x.item.implicit_mods = vec!["+7 to all Attributes".into()];
            x.item.explicit_mods = vec![
                "55% increased Evasion Rating".into(),
                "+95 to maximum Energy Shield".into(),
                "40% increased Armour".into(),
                "+2 to Level of all Projectile Skills".into()];
            x
        };
        let v = vec![
            mk(5.0, "chaos", 1440.0, "a"),
            mk(15.0, "chaos", 5541.0, "b"),
            mk(1.0, "divine", 8640.0, "c"),
            mk(4.0, "divine", 240.0, "d"),
            mk(5.0, "divine", 60.0, "e"),
            mk(35.0, "divine", 480.0, "f"),
        ];
        assert_eq!(comparable_listings(&item, &v).len(), 6,
            "better-tier listings stay comparable");
        let e = estimate_comparable(&item, &v).unwrap();
        assert_eq!(e.currency, "chaos", "{e:?}");
        assert!(e.suggested_amount < 5.0,
            "comparable unsold 5 Chaos caps, never 4.2 Divine above it: {e:?}");
    }
    #[test] fn honour_amulet_live_2026_12_25_screenshot_sample() {
        // Live official trade verification 2026-12-25: exact
        // checked query (implicit attributes >=5, evasion >=39,
        // ES >=71, armour >=27, projectile skills >=2, amulet,
        // securable) matched exactly these 8 listings. Live item
        // details prove the cheap rows comparable and stronger:
        // Stellar Amulets, equal or better checked rolls, cast
        // speed plus resistance instead of unchecked life regen,
        // psapi with gold fee. They are buyable and unsold, so
        // Suggested 4.2 Divine above them cannot sell; the
        // 5 Chaos row caps suggested below 5 Chaos.
        let rate = 24.64;
        let mk = |amount: f64, cur: &str, age: f64, seller: &str| {
            let price = if cur == "chaos" { amount / rate } else { amount };
            let mut x = l(price, age, seller);
            x.amount = amount; x.currency = cur.into(); x
        };
        let v = vec![
            mk(5.0, "chaos", 2.0 * 1440.0, "a"),
            mk(15.0, "chaos", 4.0 * 1440.0, "b"),
            mk(1.0, "divine", 7.0 * 1440.0, "c"),
            mk(4.0, "divine", 14.0 * 60.0, "d"),
            mk(5.0, "divine", 5.0 * 60.0, "e"),
            mk(5.0, "divine", 11.0 * 60.0, "f"),
            mk(8.0, "divine", 4.0 * 60.0, "g"),
            mk(30.0, "divine", 60.0, "h"),
        ];
        let e = estimate(&v).unwrap();
        assert_eq!(e.currency, "chaos", "{e:?}");
        assert!(e.suggested_amount < 5.0, "undercut unsold 5 Chaos: {e:?}");
        assert!(e.quick_amount < e.suggested_amount, "{e:?}");
        assert!(e.fair_amount <= 5.0, "{e:?}");
        assert!(e.note.contains("5 chaos"), "{e:?}");
    }
    #[test] fn stale_cheap_caps_below_fresh_cluster() {
        // Two fresh listings at 20/22, unsold comparable at
        // 8/9/10: pricing above 8 cannot sell while it sits.
        let mut v = vec![l(20.0, 60.0, "f1"), l(22.0, 120.0, "f2")];
        v.extend([8.0, 9.0, 10.0].iter().enumerate()
            .map(|(i, p)| l(*p, 9999.0, &format!("old{i}"))));
        let e = estimate(&v).unwrap();
        assert!(e.suggested < 8.0 && e.fair <= 8.0, "unsold ceiling: {e:?}");
        assert!(e.quick < e.suggested && e.suggested < e.fair, "{e:?}");
    }
    #[test] fn unsold_ceiling_exempts_noninstant_gone_and_noncomparable() {
        // Asking-price old cheap can be bait nobody answers, and
        // a gone listing cannot be bought: neither caps.
        for mutate in ["asking", "gone"] {
            let mut cheap = l(0.2, 4.0 * 1440.0, "cheap");
            cheap.amount = 5.0; cheap.currency = "chaos".into();
            if mutate == "asking" { cheap.instant_buyout = false; }
            if mutate == "gone" { cheap.gone = true; }
            let v = vec![cheap, l(4.0, 240.0, "d"), l(5.0, 60.0, "e")];
            let e = estimate(&v).unwrap();
            assert_eq!(e.currency, "divine", "{mutate}: {e:?}");
            assert!(e.suggested > 3.0, "{mutate} never caps: {e:?}");
        }
        // Proven noncomparable old cheap never caps either.
        let item = crate::parser::parse_item("Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\n10(7-10)% increased Cast Speed");
        let mut cheap = l(0.2, 4.0 * 1440.0, "cheap");
        cheap.amount = 5.0; cheap.currency = "chaos".into();
        cheap.item.name = "Spirit Loop".into();
        cheap.item.base = "Pearl Ring".into();
        cheap.item.explicit_mods = vec!["+20% to Maximum Quality".into()];
        let mut d = l(4.0, 240.0, "d");
        d.item.name = "Loop D".into(); d.item.base = "Pearl Ring".into();
        let mut f = l(5.0, 60.0, "e");
        f.item.name = "Loop E".into(); f.item.base = "Pearl Ring".into();
        let e = estimate_comparable(&item, &vec![cheap, d, f]).unwrap();
        assert_eq!(e.currency, "divine", "{e:?}");
        assert!(e.suggested > 3.0, "noncomparable never caps: {e:?}");
    }
    #[test] fn empty_is_none_never_invented() { assert!(estimate(&[]).is_none()); }
    #[test] fn one_to_three_comparable_listings_still_suggest() {
        let item = crate::parser::parse_item("Item Class: Rings\nRarity: Rare\nWoe Loop\nPearl Ring\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\n10(7-10)% increased Cast Speed");
        for prices in [&[10.0][..], &[10.0, 12.0][..], &[10.0, 12.0, 14.0][..]] {
            let v: Vec<Listing> = prices.iter().enumerate()
                .map(|(i, p)| l(*p, 30.0, &format!("s{i}"))).collect();
            let e = estimate_comparable(&item, &v)
                .unwrap_or_else(|| panic!("{} listings must suggest", prices.len()));
            assert!(e.suggested > 0.0 && e.suggested_amount > 0.0, "{e:?}");
            assert_eq!(e.confidence, "low", "{e:?}");
        }
    }
    #[test] fn cheap_exalted_listings_never_suggest_one_divine() {
        // Rune Loop live: listings ~10 Exalted, rate 292.
        let v: Vec<Listing> = [8.0,10.0,12.0,10.0,11.0].iter().enumerate().map(|(i,ex)| {
            let mut x=l(ex/292.0,30.0,&format!("s{i}")); x.amount=*ex; x.currency="exalted".into(); x
        }).collect();
        let e=estimate(&v).unwrap();
        let sug_ex=e.suggested*292.0;
        assert!((7.0..=11.0).contains(&sug_ex), "suggested {sug_ex} exalted, never 292: {e:?}");
        assert!(e.quick < e.suggested && e.suggested < e.fair && e.fair < e.patient, "{e:?}");
        assert_eq!(display_price(e.suggested,292.0,23.5).currency,"exalted");
    }
    #[test] fn dominant_currency_display() {
        // Exalted ring
        let v: Vec<Listing> = [8.0,10.0,12.0].iter().enumerate().map(|(i,ex)| {
            let mut x=l(ex/292.0,30.0,&format!("s{i}")); x.amount=*ex; x.currency="exalted".into(); x }).collect();
        let e=estimate(&v).unwrap();
        assert_eq!(e.currency,"exalted"); assert!((7.0..=11.0).contains(&e.suggested_amount),"{e:?}");
        // Chaos listings
        let v: Vec<Listing> = [20.0,24.0,28.0].iter().enumerate().map(|(i,c)| {
            let mut x=l(c/23.5,30.0,&format!("s{i}")); x.amount=*c; x.currency="chaos".into(); x }).collect();
        let e=estimate(&v).unwrap();
        assert_eq!(e.currency,"chaos"); assert!((18.0..=26.0).contains(&e.suggested_amount),"{e:?}");
        // Divine listings stay Divine
        let v: Vec<Listing> = [40.0,42.0,44.0].iter().enumerate()
            .map(|(i,p)| l(*p,30.0,&format!("s{i}"))).collect();
        let e=estimate(&v).unwrap();
        assert_eq!(e.currency,"divine"); assert!(e.suggested_amount>35.0);
    }
    #[test] fn denomination_follows_dominant_market_not_anchor() {
        // Leonardo photo 2026-12-27, Godless Resolve waystone:
        // listings read 28/28/28/29/30 Chaos Orb (408 Exalted
        // conversion, 1 Divine = 375 Exalted) yet Suggested
        // read 400 with the Exalted icon, Quick 363, Fair 450.
        // One 400 Exalted anchor listing, marginally cheaper
        // than 28 Chaos, flipped the whole denomination even
        // though the market trades in Chaos. Denomination
        // follows the dominant listing currency of the pricing
        // sample, never the single anchor listing.
        let ex_per_div = 375.0;
        let chaos_per_div = 375.0 * 28.0 / 408.0;
        let mut v = Vec::new();
        let mut anchor = l(400.0 / ex_per_div, 60.0, "anchor");
        anchor.amount = 400.0; anchor.currency = "exalted".into();
        v.push(anchor);
        for (i, (chaos, age)) in [(28.0, 60.0), (28.0, 48.0),
            (28.0, 120.0), (29.0, 120.0), (29.0, 120.0),
            (29.0, 780.0), (29.0, 480.0), (29.0, 120.0),
            (29.0, 1440.0), (30.0, 420.0), (30.0, 360.0),
            (30.0, 120.0), (30.0, 180.0), (30.0, 960.0),
            (30.0, 4320.0)].iter().enumerate() {
            let mut x = l(chaos / chaos_per_div, *age,
                &format!("c{i}"));
            x.amount = *chaos; x.currency = "chaos".into();
            v.push(x);
        }
        let e = estimate(&v).unwrap();
        assert_eq!(e.currency, "chaos",
            "chaos market suggests in chaos, never 400 exalted: {e:?}");
        assert!((24.0..=28.0).contains(&e.suggested_amount), "{e:?}");
        assert!(e.quick_amount < e.suggested_amount
            && e.suggested_amount < e.fair_amount, "{e:?}");
        // Reverse: an exalted market with one marginally
        // cheaper chaos anchor still suggests in exalted.
        let mut v = Vec::new();
        let mut anchor = l(27.0 / chaos_per_div, 60.0, "anchor");
        anchor.amount = 27.0; anchor.currency = "chaos".into();
        v.push(anchor);
        for (i, ex) in [400.0, 408.0, 408.0, 423.0, 423.0,
                        437.0, 437.0].iter().enumerate() {
            let mut x = l(ex / ex_per_div, 60.0, &format!("x{i}"));
            x.amount = *ex; x.currency = "exalted".into();
            v.push(x);
        }
        let e = estimate(&v).unwrap();
        assert_eq!(e.currency, "exalted",
            "exalted market suggests in exalted: {e:?}");
        assert!((350.0..=410.0).contains(&e.suggested_amount), "{e:?}");
    }
    #[test] fn mixed_divine_chaos_exalted_cluster() {
        let mut v=vec![l(1.0,30.0,"a"),l(1.1,30.0,"b")];
        let mut c=l(24.0/23.5,30.0,"c"); c.amount=24.0; c.currency="chaos".into(); v.push(c);
        let mut x=l(300.0/292.0,30.0,"d"); x.amount=300.0; x.currency="exalted".into(); v.push(x);
        let e=estimate(&v).unwrap();
        assert!(e.suggested>0.7 && e.suggested<1.2, "{e:?}");
    }
}


/// Normalized modifier template for compare matching: every number
/// becomes #, sign and percent stay, case and spacing normalized.
/// "+50 to Spirit" and "+38 to Spirit" share "+# to spirit".
pub fn strip_mod_markup(line: &str) -> String {
    let mut out = String::new(); let mut rest = line;
    while let Some(start) = rest.find('[') {
        out.push_str(&rest[..start]);
        match rest[start..].find(']') {
            Some(end) => { let inner = &rest[start+1..start+end];
                out.push_str(inner.rsplit('|').next().unwrap_or(inner));
                rest = &rest[start+end+1..]; }
            None => { out.push_str(&rest[start..]); rest = ""; }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
pub fn mod_template(line: &str) -> String {
    let line_owned = strip_mod_markup(line); let line = &line_owned;
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            while chars.peek().map(|n| n.is_ascii_digit() || *n == '.').unwrap_or(false) {
                chars.next();
            }
            out.push('#');
        } else {
            out.push(c);
        }
    }
    out.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Numbers in a modifier line, in order ("Adds 10 to 20 Fire
/// Damage" gives [10, 20]).
pub fn mod_numbers(line: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in line.chars() {
        if c.is_ascii_digit() || (c == '.' && cur.chars().any(|d| d.is_ascii_digit())) {
            cur.push(c);
        } else {
            if let Ok(v) = cur.parse::<f64>() { out.push(v); }
            cur.clear();
        }
    }
    if let Ok(v) = cur.parse::<f64>() { out.push(v); }
    out
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareVerdict { BetterOrEqual, Worse, Neutral }
/// Listing value against ours on the same template: green when
/// better or equal, red when worse. First differing number decides
/// (range mods compare low roll, then high roll). No numbers on
/// either side is neutral, never colored by guess.
pub fn compare_verdict(ours: &str, theirs: &str) -> CompareVerdict {
    let (a, b) = (mod_numbers(ours), mod_numbers(theirs));
    if a.is_empty() || b.is_empty() { return CompareVerdict::Neutral; }
    for i in 0..a.len().min(b.len()) {
        if (b[i] - a[i]).abs() > f64::EPSILON {
            return if b[i] > a[i] { CompareVerdict::BetterOrEqual }
                   else { CompareVerdict::Worse };
        }
    }
    CompareVerdict::BetterOrEqual
}
#[derive(Debug, Clone, PartialEq)]
pub struct CompareRow {
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub verdict: CompareVerdict,
}
/// Align two modifier lists row by row on normalized template.
/// Our order leads, each listing line matches at most once,
/// listing-only lines append after, our-only lines keep a blank
/// listing side. Nothing is dropped on either side.
pub fn align_compare_rows(ours: &[String], theirs: &[String]) -> Vec<CompareRow> {
    let mut used = vec![false; theirs.len()];
    let mut rows = Vec::new();
    let ours: Vec<String> = ours.iter().map(|l| strip_mod_markup(l)).collect();
    let theirs: Vec<String> = theirs.iter().map(|l| strip_mod_markup(l)).collect();
    for line in &ours {
        let template = mod_template(line);
        let found = theirs.iter().enumerate()
            .find(|(i, t)| !used[*i] && mod_template(t) == template)
            .map(|(i, _)| i);
        match found {
            Some(i) => {
                used[i] = true;
                rows.push(CompareRow { ours: Some(line.clone()),
                    theirs: Some(theirs[i].clone()),
                    verdict: compare_verdict(line, &theirs[i]) });
            }
            None => rows.push(CompareRow { ours: Some(line.clone()),
                theirs: None, verdict: CompareVerdict::Neutral }),
        }
    }
    // No skipped line (Leonardo): unmatched listing mods fill the
    // blank listing slots of unmatched ours first, in order, so
    // the two lists stay one row against one row. Only leftovers
    // append. Verdict stays Neutral; diff shows only on template
    // match in the UI.
    let mut extra: Vec<String> = theirs.iter().enumerate()
        .filter(|(i, _)| !used[*i]).map(|(_, l)| l.clone()).collect();
    for row in rows.iter_mut() {
        if row.theirs.is_none() && !extra.is_empty() {
            row.theirs = Some(extra.remove(0));
        }
    }
    for line in extra {
        rows.push(CompareRow { ours: None, theirs: Some(line),
            verdict: CompareVerdict::Neutral });
    }
    rows
}
#[cfg(test)]
mod compare_tests {
    use super::*;
    #[test] fn template_and_numbers() {
        assert_eq!(mod_template("+50 to Spirit"), "+# to spirit");
        assert_eq!(mod_template("24% increased Cast Speed"), "#% increased cast speed");
        assert_eq!(mod_numbers("Adds 10 to 20 Fire Damage"), vec![10.0, 20.0]);
        assert_eq!(mod_numbers("+1.5% to Critical Hit Chance"), vec![1.5]);
        assert!(mod_numbers("Cannot be Frozen").is_empty());
    }
    #[test] fn verdict_green_equal_red_worse() {
        assert_eq!(compare_verdict("+50 to Spirit", "+50 to Spirit"), CompareVerdict::BetterOrEqual);
        assert_eq!(compare_verdict("+50 to Spirit", "+55 to Spirit"), CompareVerdict::BetterOrEqual);
        assert_eq!(compare_verdict("+50 to Spirit", "+38 to Spirit"), CompareVerdict::Worse);
        assert_eq!(compare_verdict("Adds 10 to 20 Fire Damage", "Adds 10 to 25 Fire Damage"), CompareVerdict::BetterOrEqual);
        assert_eq!(compare_verdict("Adds 10 to 20 Fire Damage", "Adds 8 to 30 Fire Damage"), CompareVerdict::Worse);
        assert_eq!(compare_verdict("Cannot be Frozen", "Cannot be Frozen"), CompareVerdict::Neutral);
    }
    #[test] fn alignment_matches_by_template_once() {
        let ours = vec!["+50 to Spirit".into(), "+38 to Intelligence".into(),
                        "24% increased Cast Speed".into()];
        let theirs = vec!["20% increased Cast Speed".into(), "+50 to Spirit".into(),
                          "+90 to maximum Life".into()];
        let rows = align_compare_rows(&ours, &theirs);
        // Compact: extra listing mod fills the blank slot, no
        // skipped line, rows stay one against one.
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].theirs.as_deref(), Some("+50 to Spirit"));
        assert_eq!(rows[0].verdict, CompareVerdict::BetterOrEqual);
        assert_eq!(rows[1].theirs.as_deref(), Some("+90 to maximum Life"));
        assert_eq!(rows[1].verdict, CompareVerdict::Neutral);
        assert_eq!(rows[2].theirs.as_deref(), Some("20% increased Cast Speed"));
        assert_eq!(rows[2].verdict, CompareVerdict::Worse);
    }
}

/// Display currency chosen by magnitude, never force Divine on a
/// cheap item. Thresholds: >= 2 Divine shows Divine; below that
/// Exalted while it is at least 1 Exalted; tiny values Chaos when
/// a chaos rate is known, else Exalted with decimals.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayPrice { pub amount: f64, pub currency: String }
/// Denomination written beside a price, conversion, list
/// row, Suggested value or currency summary. Leonardo
/// 2026-12-27: never write Orb here, only Exalted, Chaos,
/// Divine and the same short form for every other currency.
/// This is not the official item name: a currency item in
/// the overlay keeps its real name, while a Verisium
/// reward card shows the same short form.
pub fn currency_name(id: &str) -> String {
    if let Some(tier) = id.strip_prefix("waystone") {
        if !tier.is_empty() && tier.chars().all(|c| c.is_ascii_digit()) {
            return format!("Waystone Tier {tier}");
        }
    }
    match id {
        "divine" => "Divine".into(), "exalted" => "Exalted".into(),
        "chaos" => "Chaos".into(), "mirror" => "Mirror of Kalandra".into(),
        "annul" => "Annulment".into(), "regal" => "Regal".into(),
        "alch" => "Alchemy".into(), "vaal" => "Vaal".into(),
        "gcp" => "Gemcutter's Prism".into(), "jewellers" => "Jeweller's".into(),
        "fusing" => "Fusing".into(), "chance" => "Chance".into(),
        "transmutation" => "Transmutation".into(),
        "augmentation" => "Augmentation".into(),
        "alteration" => "Alteration".into(),
        other => {
            // Generic trade ids keep their tier words and
            // drop only the Orb wording: greater-exalted-orb
            // reads Greater Exalted, orb-of-annulment reads
            // Annulment, greater-orb-of-augmentation reads
            // Greater Augmentation.
            let words: Vec<&str> = other.split(['-','_'])
                .filter(|w| !w.is_empty()).collect();
            let mut kept: Vec<&str> = Vec::new();
            for (i, w) in words.iter().enumerate() {
                if w.eq_ignore_ascii_case("orb")
                    || w.eq_ignore_ascii_case("orbs") { continue; }
                if w.eq_ignore_ascii_case("of")
                    && i > 0 && words[i - 1].eq_ignore_ascii_case("orb") {
                    continue;
                }
                kept.push(w);
            }
            if kept.is_empty() { kept = words; }
            kept.iter().map(|w| {
                let mut c = w.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>()
                        + c.as_str(),
                    None => String::new(),
                }
            }).collect::<Vec<_>>().join(" ")
        }
    }
}
/// Name is mandatory for every currency except Divine (Leonardo rule).
pub fn currency_label(id: &str) -> Option<String> {
    if id == "divine" { None } else { Some(currency_name(id)) }
}
pub fn display_price(divine_value: f64, exalted_per_divine: f64, chaos_per_divine: f64) -> DisplayPrice {
    if divine_value >= 2.0 || exalted_per_divine <= 0.0 {
        return DisplayPrice { amount: divine_value, currency: "divine".into() };
    }
    let exalted = divine_value * exalted_per_divine;
    if exalted < 1.0 && chaos_per_divine > 0.0 {
        return DisplayPrice { amount: divine_value * chaos_per_divine, currency: "chaos".into() };
    }
    DisplayPrice { amount: exalted, currency: "exalted".into() }
}
/// Parenthetical conversion shown beside a listing price
/// (Leonardo v0.1.91): Divine listings also read in Chaos, Chaos
/// listings in Exalted, and Mirror/Hinekora listings in Divine
/// (their divine value already comes from live rates at parse
/// time). No conversion is invented when a rate is unknown.
pub fn listing_conversion(amount: f64, currency: &str, price_divine: f64,
                          exalted_per_divine: f64, chaos_per_divine: f64)
                          -> Option<(f64, &'static str)> {
    if amount <= 0.0 || !amount.is_finite() { return None; }
    // Secondary denomination stays readable and subordinate:
    // pick the first candidate whose amount reads between 1
    // and 999. Exalted listings used to get no conversion at
    // all, and a 100 Divine listing read (2450 Chaos), noise
    // beside the price instead of help (audit 2026-12-28).
    // No rate, no conversion invented.
    let divine_value = match currency.trim().to_lowercase().as_str() {
        "divine" | "divine-orb" => amount,
        "chaos" | "chaos-orb" if chaos_per_divine > 0.0 =>
            amount / chaos_per_divine,
        "exalted" | "exalted-orb" if exalted_per_divine > 0.0 =>
            amount / exalted_per_divine,
        "mirror" | "mirror-of-kalandra" | "hinekora" | "hinekora's-lock"
        | "hinekoras-lock" | "hinekora-lock" if price_divine > 0.0 =>
            return Some((price_divine, "divine")),
        _ => return None,
    };
    if divine_value <= 0.0 || !divine_value.is_finite() { return None; }
    let own = currency.trim().to_lowercase();
    let candidates: [(f64, &'static str); 3] = [
        (divine_value * chaos_per_divine, "chaos"),
        (divine_value * exalted_per_divine, "exalted"),
        (divine_value, "divine"),
    ];
    // Preference order keeps the old reading where it was
    // already readable: Divine reads Chaos, Chaos reads
    // Exalted, Exalted reads Chaos.
    let order: [usize; 3] = if own.starts_with("chaos") {
        [1, 0, 2]
    } else { [0, 1, 2] };
    for i in order {
        let (amt, cur) = candidates[i];
        if own.starts_with(cur) { continue; }
        if amt >= 1.0 && amt < 1000.0 { return Some((amt, cur)); }
    }
    None
}
/// Short written conversion name, never ending in Orb
/// (Leonardo v0.1.92): Chaos, Exalted, Divine.
pub fn conversion_name(currency: &str) -> &'static str {
    match currency { "chaos" => "Chaos", "exalted" => "Exalted",
                     "divine" => "Divine", _ => "" }
}
/// Exact parenthetical conversion text, no space after the
/// opening parenthesis or before the closing one (Leonardo
/// 2026-12-27): `(41.5 Exalted)`, `(25.7 Chaos)`.
pub fn conversion_text(amount: f64, currency: &str) -> String {
    format!("({} {})", format_amount(amount),
            conversion_name(currency))
}
pub fn format_amount(amount: f64) -> String {
    if amount >= 100.0 { format!("{amount:.0}") }
    else if amount >= 10.0 { format!("{amount:.1}").trim_end_matches(".0").to_string() }
    else { format!("{amount:.2}").trim_end_matches('0').trim_end_matches('.').to_string() }
}
#[cfg(test)]
mod currency_tests {
    use super::*;
    #[test] fn magnitude_thresholds() {
        assert_eq!(display_price(42.0,292.0,23.5).currency,"divine");
        let cheap=display_price(0.5,292.0,23.5);
        assert_eq!(cheap.currency,"exalted"); assert!((cheap.amount-146.0).abs()<0.1);
        assert_eq!(display_price(0.002,292.0,23.5).currency,"chaos");
        assert_eq!(display_price(1.5,292.0,23.5).currency,"exalted");
    }
    #[test] fn listing_conversion_parentheses() {
        // 2 Divine at 24.5 chaos/divine reads (49 Chaos).
        assert_eq!(listing_conversion(2.0, "divine", 2.0, 314.0, 24.5),
                   Some((49.0, "chaos")));
        // 10 Chaos reads in Exalted: 10 * 314 / 24.5.
        let (amt, cur) = listing_conversion(10.0, "chaos", 0.4, 314.0, 24.5).unwrap();
        assert_eq!(cur, "exalted"); assert!((amt - 128.16).abs() < 0.01);
        // Mirror and Hinekora read in Divine from live value.
        assert_eq!(listing_conversion(1.0, "mirror", 812.0, 314.0, 24.5),
                   Some((812.0, "divine")));
        assert_eq!(listing_conversion(1.0, "hinekora's-lock", 96.0, 314.0, 24.5),
                   Some((96.0, "divine")));
        assert_eq!(conversion_name("chaos"), "Chaos");
        assert_eq!(conversion_name("exalted"), "Exalted");
        assert_eq!(conversion_name("divine"), "Divine");
        assert_eq!(conversion_text(41.5, "exalted"),
                   "(41.5 Exalted)");
        assert_eq!(conversion_text(25.7, "chaos"),
                   "(25.7 Chaos)");
        assert_eq!(conversion_text(514.0, "chaos"),
                   "(514 Chaos)");
        for text in [conversion_text(41.5, "exalted"),
                     conversion_text(25.7, "chaos")] {
            assert!(!text.contains("( ") && !text.contains(" )"));
        }
        // Exalted reads Chaos as secondary denomination.
        let (amt, cur) = listing_conversion(50.0, "exalted", 0.16, 314.0, 24.5).unwrap();
        assert_eq!(cur, "chaos"); assert!((amt - 3.90).abs() < 0.01);
        // Huge Divine never reads thousands of Chaos.
        assert_eq!(listing_conversion(100.0, "divine", 100.0, 314.0, 24.5), None);
        // Tiny Chaos below every readable secondary stays bare.
        assert_eq!(listing_conversion(1.0, "chaos", 0.04, 314.0, 24.5)
            .map(|(_, c)| c), Some("exalted"));
        // Steel Panorama 2026-12-30, live triangle about
        // 370 Exalted and 13.7 Chaos per Divine: 6 Divine
        // reads about 82 Chaos, never 154, and 85 Chaos
        // reads about 6.2 Divine, never 3.31. The stale
        // 25.7 Chaos leg was the whole bug.
        let (amt, cur) = listing_conversion(6.0, "divine", 6.0, 370.0, 13.7).unwrap();
        assert_eq!(cur, "chaos"); assert!((amt - 82.2).abs() < 0.01);
        let (amt, cur) = listing_conversion(85.0, "chaos", 85.0 / 13.7, 370.0, 13.7).unwrap();
        assert_eq!(cur, "divine"); assert!((amt - 6.20).abs() < 0.01);
        assert_eq!(listing_conversion(2.0, "divine", 2.0, 0.0, 0.0), None);
        assert_eq!(listing_conversion(1.0, "mirror", 0.0, 314.0, 24.5), None);
    }
    #[test] fn spent_tablet_uses_weighting() {
        let tablet = |uses: u32| crate::parser::parse_item(&format!(
            "Item Class: Tablet\nRarity: Rare\nTest\nRitual Tablet\n--------\nItem Level: 80\n--------\n{{ Implicit Modifier }}\nAdds Ritual Altars to a Map\n{uses} uses remaining"));
        let rows = |uses: u32| (0..5).map(|i| {
            let mut row = crate::pricing::tests::l(
                20.0, 10.0, &format!("s{i}"));
            row.amount = 20.0;
            row.currency = "chaos".into();
            row.item.implicit_mods = vec![format!(
                "Adds Ritual Altars to a Map {uses} uses remaining")];
            row
        }).collect::<Vec<_>>();
        let spent = estimate_comparable(&tablet(5), &rows(10)).unwrap();
        assert!(spent.uses_adjusted);
        assert!(spent.suggested_amount <= 10.0, "{spent:?}");
        assert!(spent.note.contains("Adjusted by uses"));
        let full = estimate_comparable(&tablet(10), &rows(10)).unwrap();
        assert!(!full.uses_adjusted);
        assert!(full.suggested_amount > spent.suggested_amount);
        // Listing with fewer uses never inflates the spent
        // item, and same or fewer uses never adjusts: the
        // label needs a proven listing with more uses.
        let fewer = estimate_comparable(&tablet(5), &rows(3)).unwrap();
        assert!(!fewer.uses_adjusted);
        assert!(fewer.suggested_amount <= full.suggested_amount);
        let same = estimate_comparable(&tablet(5), &rows(5)).unwrap();
        assert!(!same.uses_adjusted);
        assert!(!same.note.contains("Adjusted by uses"));
        // Unique tablet uses are fixed by the unique itself:
        // The Grand Project at 1 use beside 1-use listings
        // never adjusts, and even a stray higher reading on
        // a listing cannot trigger it.
        let grand = crate::parser::parse_item(
            "Item Class: Tablets\nRarity: Unique\nThe Grand Project\nIrradiated Tablet\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\nAdds Irradiated to a Map\n1 use remaining");
        assert_eq!(grand.tablet_uses(), Some(1.0));
        for listing_uses in [1u32, 10] {
            let est = estimate_comparable(&grand,
                &rows(listing_uses)).unwrap();
            assert!(!est.uses_adjusted, "{listing_uses}: {est:?}");
            assert!(!est.note.contains("Adjusted by uses"));
        }
    }
    #[test] fn quick_mod_lines_origins_affix_ranges() {
        let mut li = ListingItem::default();
        li.implicit_mods = vec!["32% increased Lightning Damage".into()];
        li.enchant_mods = vec!["+1 to Level of all Spell Skills".into()];
        li.rune_mods = vec!["+1 to Level of all Spell Skills".into(),
            "+1 to Level of all Curse Skills".into()];
        li.explicit_mods = vec!["43% increased Cast Speed".into(),
            "+5 to Level of all Chaos Spell Skills".into()];
        li.desecrated_mods = vec![
            "Gain 49% of Damage as Extra Chaos Damage".into()];
        li.fractured_mods = vec!["Gain 38 Life per enemy killed".into()];
        li.crafted_mods = vec![
            "Gain 11% of Elemental Damage as Extra Cold Damage".into()];
        li.grants = vec!["Grants Skill: Level 18 Lightning Bolt".into()];
        li.mod_affixes = vec![
            ("43% increased Cast Speed".into(), "Suffix".into()),
            ("+5 to Level of all Chaos Spell Skills".into(), "Prefix".into()),
            ("Gain 49% of Damage as Extra Chaos Damage".into(), "Prefix".into()),
            ("Gain 38 Life per enemy killed".into(), "Suffix".into()),
            ("Gain 11% of Elemental Damage as Extra Cold Damage".into(), "Suffix".into())];
        li.mod_tiers = vec![
            ("+5 to Level of all Chaos Spell Skills".into(), 1),
            ("Gain 49% of Damage as Extra Chaos Damage".into(), 1)];
        li.mod_ranges = vec![
            ("Gain 49% of Damage as Extra Chaos Damage".into(),
             vec![(40.0, 50.0)])];
        let lines = li.quick_mod_lines();
        assert_eq!(lines[0].origin.as_deref(), Some("Implicit"));
        assert_eq!(lines[1].origin.as_deref(), Some("Enchant"));
        assert_eq!(lines[2].text, "+1 to Level of all Curse Skills");
        assert!(lines.iter().all(|l| !l.text.contains("Grants Skill")));
        let prefix_at = lines.iter().position(|l|
            l.text.contains("Chaos Spell")).unwrap();
        let suffix_at = lines.iter().position(|l|
            l.text.contains("Cast Speed")).unwrap();
        assert!(prefix_at < suffix_at, "{lines:?}");
        let des = lines.iter().find(|l|
            l.origin.as_deref() == Some("Desecrated")).unwrap();
        assert_eq!(format_mod_ranges(&des.text, &des.ranges),
            "Gain 49(40-50)% of Damage as Extra Chaos Damage");
        assert_eq!(format_mod_ranges("Leech 7.35% of Damage",
            &[(7.0, 7.9)]), "Leech 7.35(7-7.9)% of Damage");
        assert!(lines.iter().any(|l|
            l.origin.as_deref() == Some("Essence")));
        assert!(lines.iter().any(|l|
            l.origin.as_deref() == Some("Fractured")));
    }
    #[test] fn crafted_alloy_pair_is_not_two_essences() {
        let mut li = ListingItem::default();
        li.crafted_mods = vec![
            "Gain 12% of Elemental Damage as Extra Cold Damage".into(),
            "47% increased Cast Speed".into(),
            "+42% to Fire Resistance".into()];
        assert_eq!(li.origin_of(
            "Gain 12% of Elemental Damage as Extra Cold Damage"),
            Some("Crafted"));
        assert_eq!(li.origin_of("47% increased Cast Speed"),
            Some("Crafted"));
        assert_eq!(li.origin_of("+42% to Fire Resistance"),
            Some("Essence"));
        let mut celestial = ListingItem::default();
        celestial.crafted_mods = vec![
            "+165 to maximum Mana".into(),
            "+1 to Level of all Spell Skills".into()];
        assert_eq!(celestial.origin_of("+165 to maximum Mana"),
            Some("Crafted"));
        assert_eq!(celestial.origin_of(
            "+1 to Level of all Spell Skills"), Some("Crafted"));
    }
    #[test] fn quick_tablet_waystone_standard_origins() {
        // Tablet: generally 2 prefix and 2 suffix, uses
        // implicit on top, tiers kept, no special origin
        // colors even if trade buckets lines elsewhere.
        let mut tablet = ListingItem::default();
        tablet.implicit_mods = vec!["10 uses remaining".into()];
        tablet.explicit_mods = vec![
            "40% increased Pack Size in Map".into(),
            "15% increased Rarity of Items found in Map".into()];
        tablet.desecrated_mods = vec![
            "20% increased Tribute in Map".into()];
        tablet.fractured_mods = vec![
            "10% increased Monster Effectiveness".into()];
        tablet.mod_affixes = vec![
            ("40% increased Pack Size in Map".into(), "Prefix".into()),
            ("20% increased Tribute in Map".into(), "Prefix".into()),
            ("15% increased Rarity of Items found in Map".into(), "Suffix".into()),
            ("10% increased Monster Effectiveness".into(), "Suffix".into())];
        tablet.mod_tiers = vec![
            ("40% increased Pack Size in Map".into(), 1),
            ("15% increased Rarity of Items found in Map".into(), 2)];
        let lines = tablet.quick_mod_lines_for_class("Tablets");
        assert_eq!(lines[0].section_label(), "Implicit");
        assert!(lines[0].text.contains("uses remaining"));
        assert!(lines[1..].iter().all(|l| l.origin.is_none()),
            "{lines:?}");
        assert_eq!(lines.iter().filter(|l|
            l.section_label() == "Prefix").count(), 2);
        assert_eq!(lines.iter().filter(|l|
            l.section_label() == "Suffix").count(), 2);
        assert_eq!(lines[1].tier, Some(1));
        // Waystone Godless Compass shape: 6 modifiers,
        // Prefix and Suffix tiers, corrupted chip only.
        let mut way = ListingItem::default();
        way.corrupted = true;
        way.explicit_mods = (0..6).map(|i|
            format!("Mod {i} in Area")).collect();
        way.crafted_mods = vec!["Essence shaped mod".into()];
        way.mod_affixes = (0..6).map(|i| (format!("Mod {i} in Area"),
            if i < 3 { "Prefix".into() } else { "Suffix".into() }))
            .collect();
        way.mod_tiers = (0..6).map(|i|
            (format!("Mod {i} in Area"), 1)).collect();
        let lines = way.quick_mod_lines_for_class("Waystones");
        assert!(lines.iter().all(|l| l.origin.is_none()), "{lines:?}");
        assert_eq!(lines.iter().filter(|l|
            l.section_label() == "Prefix").count(), 3);
        assert!(lines.iter().take(6).all(|l| l.tier == Some(1)));
        // Gear keeps its origin colors untouched.
        let gear = tablet.quick_mod_lines_for_class("Staves");
        assert!(gear.iter().any(|l|
            l.origin.as_deref() == Some("Desecrated")));
    }
    #[test] fn naming_rule() {
        // Leonardo 2026-12-27: denomination, conversion,
        // price list, Suggested and currency summary never
        // write Orb. Official currency item names elsewhere
        // are untouched by this display rule.
        assert_eq!(currency_label("divine"),None);
        assert_eq!(currency_name("divine"),"Divine");
        assert_eq!(currency_label("chaos").as_deref(),Some("Chaos"));
        assert_eq!(currency_label("exalted").as_deref(),Some("Exalted"));
        assert_eq!(currency_label("mirror").as_deref(),Some("Mirror of Kalandra"));
        assert_eq!(currency_name("perfect-jewellers-orb"),"Perfect Jewellers");
        for id in ["divine", "exalted", "chaos", "annul", "regal",
                   "alch", "vaal", "jewellers", "fusing", "chance",
                   "transmutation", "augmentation", "alteration",
                   "greater-exalted-orb", "perfect-chaos-orb",
                   "greater-regal-orb", "orb-of-annulment",
                   "greater-orb-of-augmentation",
                   "perfect-orb-of-transmutation", "artificers-orb"] {
            let name = currency_name(id);
            assert!(!name.split_whitespace().any(|w|
                w.eq_ignore_ascii_case("orb")),
                "{id} denomination still writes Orb: {name}");
            if let Some(label) = currency_label(id) {
                assert!(!label.split_whitespace().any(|w|
                    w.eq_ignore_ascii_case("orb")),
                    "{id} label still writes Orb: {label}");
            }
        }
        assert_eq!(currency_name("greater-exalted-orb"),"Greater Exalted");
        assert_eq!(currency_name("orb-of-annulment"),"Annulment");
        assert_eq!(currency_name("greater-orb-of-augmentation"),
            "Greater Augmentation");
    }
}

#[cfg(test)]
mod markup_compare_tests {
    use super::*;
    #[test] fn screenshot_rows_match() {
        let ours = vec!["36% increased Chaos Damage".into(),"+129 to Accuracy Rating".into(),
            "20% increased Cast Speed".into(),"+34% to Lightning Resistance".into()];
        let theirs = vec!["+20% to Maximum [Quality]".into(),"36% increased [Chaos] Damage".into(),
            "28% increased Cast Speed".into(),"15% increased [ItemRarity|Rarity of Items] found".into(),
            "+28% to [Resistances|Lightning Resistance]".into()];
        let rows = align_compare_rows(&ours, &theirs);
        assert_eq!(rows[0].theirs.as_deref(), Some("36% increased Chaos Damage"));
        assert_eq!(rows[2].theirs.as_deref(), Some("28% increased Cast Speed"));
        assert_eq!(rows[3].theirs.as_deref(), Some("+28% to Lightning Resistance"));
        assert!(rows.iter().all(|r| !r.theirs.as_deref().unwrap_or("").contains('[')));
    }
}
