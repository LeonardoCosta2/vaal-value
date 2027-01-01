//! Unidentified unique identification for every base type.
//!
//! Clipboard text for an unidentified unique carries only the
//! base ("Topaz Ring"), never which unique it is. The official
//! trade data/items index lists every unique by exact base type
//! (flags.unique), so the chooser is complete for all bases and
//! picks up new-league uniques without an app update. Official
//! item art and the 7-day price trend come from the poe.ninja
//! PoE2 unique overview line for that exact name + base (its
//! icon is the official web.poecdn art); a candidate poe.ninja
//! does not list still shows, with art from the normal item-art
//! fallback and no invented trend.
use crate::parser::Item;
use crate::trade::{http_client, read_response_json_limited, urlencode,
                   MAX_JSON_RESPONSE_BYTES};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct UniqueTrend {
    /// Percent change over the last 7 days (poe.ninja totalChange).
    pub total_change: f64,
    /// Daily percent samples for the sparkline, oldest first.
    pub data: Vec<f64>,
    /// Currency/stackables only: items traded per hour, from
    /// poe.ninja volumePrimaryValue / primaryValue (traded
    /// volume in the primary currency over its hourly window,
    /// divided by the unit price). None for uniques, and
    /// never invented when the line carries no volume.
    pub volume_per_hour: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UniqueCandidate {
    pub name: String,
    pub base: String,
    pub icon_url: Option<String>,
    pub trend: Option<UniqueTrend>,
}

/// True when the item is an unidentified unique whose identity
/// is still unknown: parser leaves name == base for those.
pub fn needs_unique_choice(item: &Item) -> bool {
    item.rarity == "Unique" && item.unidentified
        && (item.name.is_empty() || item.name == item.base)
}

pub fn canonical_unique_base(base: &str) -> &str {
    base.strip_prefix("Exceptional ")
        .or_else(|| base.strip_prefix("Superior "))
        .unwrap_or(base)
}

/// The official index still carries GGG's unfinished-unique
/// placeholder rows: name "Incomplete", flags.unique true, on
/// bases whose only real unique is another name (Leonardo
/// 2026-12-30: unidentified Bastard Sword offered Incomplete
/// with no art beside Shiversting, the only unique on that
/// base). Incomplete placeholders are not drop-enabled
/// uniques a player can match art against, so they are never
/// chooser candidates. Filtering them also lets a one-unique
/// base auto identify instead of asking.
fn is_placeholder_unique_name(name: &str) -> bool {
    name.is_empty() || name == "Incomplete"
}

/// Every unique on this exact base from official data/items.
/// Legacy discriminator rows are skipped when a current row for
/// the same name exists; names dedupe, order is alphabetical.
pub fn parse_official_candidates(v: &Value, base: &str) -> Vec<UniqueCandidate> {
    let base = canonical_unique_base(base);
    let mut names: Vec<String> = Vec::new();
    let mut legacy: Vec<String> = Vec::new();
    for group in v["result"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        for e in group["entries"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            if e["type"].as_str() != Some(base)
                || e["flags"]["unique"].as_bool() != Some(true) {
                continue;
            }
            let Some(name) = e["name"].as_str()
                .filter(|n| !is_placeholder_unique_name(n)) else { continue };
            if e["disc"].as_str() == Some("legacy") {
                if !legacy.iter().any(|n| n == name) { legacy.push(name.into()); }
            } else if !names.iter().any(|n| n == name) {
                names.push(name.into());
            }
        }
    }
    let _ = legacy; // legacy-only names never offered
    names.sort();
    names.into_iter().map(|name| UniqueCandidate {
        name, base: base.into(), icon_url: None, trend: None,
    }).collect()
}

/// poe.ninja PoE2 unique overview type for an item class.
/// Unknown classes return every type so a new class still
/// resolves art/trend instead of silently showing neither.
pub fn ninja_unique_types(item_class: &str) -> Vec<&'static str> {
    match item_class {
        "Rings" | "Amulets" | "Belts" => vec!["UniqueAccessories"],
        "Helmets" | "Body Armours" | "Gloves" | "Boots" | "Shields"
        | "Bucklers" | "Targes" | "Foci" | "Quivers" => vec!["UniqueArmours"],
        "Wands" | "Staves" | "Sceptres" | "Bows" | "Crossbows" | "Spears"
        | "Flails" | "Daggers" | "Claws" | "One Hand Swords"
        | "Two Hand Swords" | "One Hand Axes" | "Two Hand Axes"
        | "One Hand Maces" | "Two Hand Maces" | "Quarterstaves"
        | "Traps" => vec!["UniqueWeapons"],
        "Flasks" => vec!["UniqueFlasks"],
        "Charms" => vec!["UniqueCharms"],
        "Jewels" => vec!["UniqueJewels"],
        "Relics" => vec!["UniqueSanctumRelics"],
        "Tablets" => vec!["UniqueTablets"],
        _ => vec!["UniqueAccessories", "UniqueArmours", "UniqueWeapons",
                  "UniqueFlasks", "UniqueCharms", "UniqueJewels",
                  "UniqueSanctumRelics", "UniqueTablets"],
    }
}

pub fn parse_trend(line: &Value) -> Option<UniqueTrend> {
    let spark = if line["sparkLine"].is_object() { &line["sparkLine"] }
        else { &line["sparkline"] };
    let total = spark["totalChange"].as_f64()?;
    let data: Vec<f64> = spark["data"].as_array()?
        .iter().take(64).filter_map(|n| n.as_f64()).collect();
    if data.len() < 2 { return None; }
    Some(UniqueTrend { total_change: total, data, volume_per_hour: None })
}

/// Exchange-overview line: trend plus traded volume per hour.
/// volumePrimaryValue is volume in the primary currency, so
/// items/hour = volumePrimaryValue / primaryValue.
pub fn parse_exchange_trend(line: &Value) -> Option<UniqueTrend> {
    let mut trend = parse_trend(line)?;
    let primary = line["primaryValue"].as_f64().filter(|v| *v > 0.0);
    let volume = line["volumePrimaryValue"].as_f64().filter(|v| *v > 0.0);
    if let (Some(primary), Some(volume)) = (primary, volume) {
        trend.volume_per_hour = Some(volume / primary);
    }
    Some(trend)
}

/// "1,240" / "320" / "4.2": volume reads at a glance.
pub fn format_volume_per_hour(v: f64) -> String {
    if v < 10.0 { return format!("{v:.1}"); }
    let n = v.round() as i64;
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 { out.push(','); }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// Attach official art + 7-day trend from poe.ninja lines,
/// matched on exact name AND base (same name can sit on two
/// bases, e.g. Eventide Petals).
#[derive(Clone)]
struct NinjaUniqueLine {
    name: String,
    base: String,
    icon_url: Option<String>,
    trend: Option<UniqueTrend>,
}
fn parse_ninja_unique_lines(overview: &Value) -> Vec<NinjaUniqueLine> {
    overview["lines"].as_array().map(|a| a.as_slice()).unwrap_or(&[])
        .iter().take(4096).filter_map(|line| {
            let name = line["name"].as_str().filter(|v| v.len() <= 128)?;
            let base = line["baseType"].as_str().filter(|v| v.len() <= 128)?;
            Some(NinjaUniqueLine {
                name: name.to_string(), base: base.to_string(),
                icon_url: line["icon"].as_str()
                    .filter(|u| u.len() <= 2048
                        && u.starts_with("https://web.poecdn.com/"))
                    .map(|u| u.to_string()),
                trend: parse_trend(line),
            })
        }).collect()
}
fn enrich_candidates_parsed(
    candidates: &mut [UniqueCandidate], lines: &[NinjaUniqueLine],
) {
    for line in lines {
        for c in candidates.iter_mut() {
            if c.name == line.name && c.base == line.base {
                if c.icon_url.is_none() { c.icon_url = line.icon_url.clone(); }
                if c.trend.is_none() { c.trend = line.trend.clone(); }
            }
        }
    }
}
pub fn enrich_candidates(candidates: &mut [UniqueCandidate], overview: &Value) {
    enrich_candidates_parsed(candidates, &parse_ninja_unique_lines(overview));
}

type CandidateCache = HashMap<String, Vec<UniqueCandidate>>;
static OFFICIAL_CACHE: Mutex<Option<(Instant, CandidateCache)>> = Mutex::new(None);
static OFFICIAL_FAILURE: Mutex<Option<Instant>> = Mutex::new(None);
static NINJA_CACHE: Mutex<Option<(
    Instant, String, HashMap<String, Arc<Vec<NinjaUniqueLine>>>)>> =
    Mutex::new(None);
static OFFICIAL_FLIGHT: Mutex<()> = Mutex::new(());
static NINJA_FLIGHT: Mutex<()> = Mutex::new(());

fn fetch_json(url: &str) -> Option<Value> {
    // poe.ninja only. Official GGG data goes through the trade
    // sender below so headers, pacing and restriction apply.
    // A GGG restriction must not block poe.ninja trend either.
    let resp = http_client().get(url)
        .timeout(Duration::from_secs(6)).send().ok()?;
    if !resp.status().is_success() {
        crate::log::log(&format!("unique data fetch FAILED status={} url={url}", resp.status()));
        return None;
    }
    read_response_json_limited(resp, MAX_JSON_RESPONSE_BYTES)
}

/// Official unique-by-base index, cached 24h in memory only.
/// The full index is reduced to base -> candidates on parse, so
/// the retained map stays small.
fn official_candidate_map(v: &Value) -> CandidateCache {
    // Reduce every base at once: one fetch serves all choosers.
    let mut map: CandidateCache = HashMap::new();
    for group in v["result"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        for e in group["entries"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            if e["flags"]["unique"].as_bool() != Some(true)
                || e["disc"].as_str() == Some("legacy") { continue; }
            let (Some(base), Some(name)) =
                (e["type"].as_str(), e["name"].as_str()
                    .filter(|n| !is_placeholder_unique_name(n)))
                else { continue };
            let list = map.entry(base.to_string()).or_default();
            if !list.iter().any(|c| c.name == name) {
                list.push(UniqueCandidate { name: name.into(), base: base.into(),
                    icon_url: None, trend: None });
            }
        }
    }
    for list in map.values_mut() { list.sort_by(|a, b| a.name.cmp(&b.name)); }
    map
}

fn candidates_for_base(map: &CandidateCache, base: &str)
    -> Vec<UniqueCandidate> {
    // Production lookup, not only the parse helper: the
    // clipboard base can carry Exceptional or Superior while
    // every official index key is the real base. Looking up
    // the raw clipboard base made Serle's Grit return zero
    // candidates on v0.4.163, so name and art never resolved.
    map.get(canonical_unique_base(base)).cloned().unwrap_or_default()
}

fn official_candidates(base: &str) -> Vec<UniqueCandidate> {
    let cached = || {
        let cache = OFFICIAL_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        cache.as_ref().and_then(|(at, map)| {
            (at.elapsed() < Duration::from_secs(24 * 3600))
                .then(|| candidates_for_base(map, base))
        })
    };
    if let Some(candidates) = cached() { return candidates; }
    // Single-flight: two unidentified uniques in a row share
    // one data/items fetch, followers read the finished map.
    let _flight = OFFICIAL_FLIGHT.lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(candidates) = cached() { return candidates; }
    if OFFICIAL_FAILURE.lock().unwrap_or_else(|e| e.into_inner())
        .is_some_and(|at| at.elapsed() < Duration::from_secs(300)) {
        crate::log::log("data-items skipped, negative cache");
        return Vec::new();
    }
    let fetched = crate::trade::trade_get_json(
        "https://www.pathofexile.com/api/trade2/data/items");
    let v = match fetched {
        Ok(crate::trade::TradeResponse { status: 200, body, .. }) => body,
        Ok(response) => {
            crate::log::log(&format!(
                "data-items failed http={}, negative cache 300s",
                response.status));
            *OFFICIAL_FAILURE.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Instant::now());
            return Vec::new();
        }
        Err(e) => {
            crate::log::log(&format!(
                "data-items failed {e:?}, negative cache 300s"));
            *OFFICIAL_FAILURE.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Instant::now());
            return Vec::new();
        }
    };
    let map = official_candidate_map(&v);
    crate::log::log(&format!("official unique index bases={} uniques={}",
        map.len(), map.values().map(|l| l.len()).sum::<usize>()));
    let out = candidates_for_base(&map, base);
    *OFFICIAL_CACHE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((Instant::now(), map));
    *OFFICIAL_FAILURE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    out
}

/// poe.ninja unique overviews for the needed types, cached 1h
/// per league (their data refreshes roughly hourly).
fn ninja_overviews(
    league: &str, types: &[&str],
) -> Vec<Arc<Vec<NinjaUniqueLine>>> {
    {
        let cache = NINJA_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, cached_league, map)) = &*cache {
            if cached_league == league && at.elapsed() < Duration::from_secs(3600)
                && types.iter().all(|t| map.contains_key(*t)) {
                return types.iter().filter_map(|t| map.get(*t).cloned()).collect();
            }
        }
    }
    let _flight = NINJA_FLIGHT.lock()
        .unwrap_or_else(|e| e.into_inner());
    {
        let cache = NINJA_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, cached_league, map)) = &*cache {
            if cached_league == league && at.elapsed() < Duration::from_secs(3600)
                && types.iter().all(|t| map.contains_key(*t)) {
                return types.iter().filter_map(|t| map.get(*t).cloned()).collect();
            }
        }
    }
    let mut fetched: HashMap<String, Arc<Vec<NinjaUniqueLine>>> =
        HashMap::new();
    for t in types {
        let url = format!(
            "https://poe.ninja/poe2/api/economy/stash/current/item/overview?league={}&type={}",
            urlencode(league), t);
        if let Some(v) = fetch_json(&url) {
            fetched.insert(t.to_string(),
                Arc::new(parse_ninja_unique_lines(&v)));
        }
    }
    let out: Vec<Arc<Vec<NinjaUniqueLine>>> = types.iter()
        .filter_map(|t| fetched.get(*t).cloned()).collect();
    if !fetched.is_empty() {
        *NINJA_CACHE.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((Instant::now(), league.to_string(), fetched));
    }
    out
}

/// Chooser candidates for an unidentified unique: complete from
/// the official index, enriched with official art + trend.
pub fn fetch_unique_candidates(league: &str, item: &Item) -> Vec<UniqueCandidate> {
    let mut candidates = official_candidates(&item.base);
    if candidates.is_empty() {
        crate::log::log(&format!(
            "unique chooser no official candidates base={}", item.base));
        return candidates;
    }
    for overview in ninja_overviews(league, &ninja_unique_types(&item.item_class)) {
        enrich_candidates_parsed(&mut candidates, &overview);
    }
    crate::log::log(&format!(
        "unique chooser base={} candidates={} with_art={} with_trend={}",
        item.base, candidates.len(),
        candidates.iter().filter(|c| c.icon_url.is_some()).count(),
        candidates.iter().filter(|c| c.trend.is_some()).count()));
    candidates
}

/// 7-day trend for an identified (or just chosen) unique.
pub fn fetch_unique_trend(league: &str, item: &Item) -> Option<UniqueTrend> {
    if item.rarity != "Unique" || needs_unique_choice(item) { return None; }
    let mut candidate = vec![UniqueCandidate { name: item.name.clone(),
        base: canonical_unique_base(&item.base).to_string(), icon_url: None, trend: None }];
    for overview in ninja_overviews(league, &ninja_unique_types(&item.item_class)) {
        enrich_candidates_parsed(&mut candidate, &overview);
    }
    candidate.into_iter().next().and_then(|c| c.trend)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn official() -> Value {
        json!({"result":[
            {"id":"accessory","entries":[
                {"type":"Topaz Ring"},
                {"type":"Topaz Ring","name":"Call of the Brotherhood","flags":{"unique":true}},
                {"type":"Topaz Ring","name":"Levinstone","flags":{"unique":true}},
                {"type":"Topaz Ring","name":"The Burrower","flags":{"unique":true}},
                {"type":"Sapphire Ring","name":"Whisper of the Brotherhood","flags":{"unique":true}},
                {"type":"Heavy Belt","name":"Headhunter","flags":{"unique":true}},
                {"type":"Heavy Belt","name":"Waistgate","flags":{"unique":true}},
                {"type":"Artillery Bow","name":"Widowhail","flags":{"unique":true}},
                {"type":"Kalguuran Forgehammer","name":"Serle's Grit","flags":{"unique":true}},
                {"type":"Utility Belt","name":"Mageblood","flags":{"unique":true}},
                {"type":"Bastard Sword","name":"Incomplete","flags":{"unique":true}},
                {"type":"Bastard Sword","name":"Shiversting","flags":{"unique":true}},
                {"type":"Placeholder Base","name":"Incomplete","flags":{"unique":true}},
                {"type":"Linen Belt","name":"Midnight Braid","disc":"legacy","flags":{"unique":true}},
                {"type":"Linen Belt","name":"Midnight Braid","flags":{"unique":true}}
            ]},
            {"id":"armour","entries":[
                {"type":"Tribal Mask","name":"The Vertex","flags":{"unique":true}},
                {"type":"Feathered Sandals","name":"Windscream","flags":{"unique":true}}
            ]}
        ]})
    }

    #[test]
    fn topaz_ring_candidates_exact_three() {
        let c = parse_official_candidates(&official(), "Topaz Ring");
        assert_eq!(c.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Call of the Brotherhood", "Levinstone", "The Burrower"]);
    }

    #[test]
    fn every_base_resolves_not_only_rings() {
        for (base, want) in [("Heavy Belt", 2), ("Artillery Bow", 1),
                             ("Tribal Mask", 1), ("Feathered Sandals", 1),
                             ("Linen Belt", 1), ("No Such Base", 0)] {
            assert_eq!(parse_official_candidates(&official(), base).len(), want, "{base}");
        }
    }

    #[test]
    fn exceptional_unidentified_unique_candidate_uses_real_base() {
        // Leonardo 2026-12-28: Exceptional Kalguuran
        // Forgehammer found zero candidates because the
        // official type has no Exceptional prefix, so the
        // single Serle's Grit never auto identified and the
        // overlay painted generic base art.
        for base in ["Exceptional Kalguuran Forgehammer",
                     "Superior Kalguuran Forgehammer"] {
            let c = parse_official_candidates(&official(), base);
            assert_eq!(c.len(), 1, "{base}");
            assert_eq!(c[0].name, "Serle's Grit");
            assert_eq!(c[0].base, "Kalguuran Forgehammer");
            // Same production cache lookup official_candidates
            // uses after fetching data/items. v0.4.163 parsed
            // canonical here but looked up the raw Exceptional
            // base in the cache, returning zero live.
            let map = official_candidate_map(&official());
            let cached = candidates_for_base(&map, base);
            assert_eq!(cached.len(), 1, "cache lookup {base}");
            assert_eq!(cached[0].name, "Serle's Grit");
        }
    }

    #[test]
    fn incomplete_placeholder_never_a_candidate() {
        // Leonardo 2026-12-30: unidentified Bastard Sword
        // chooser showed Incomplete (no art) beside
        // Shiversting. Incomplete is GGG's unfinished-unique
        // placeholder row in the official index, not a real
        // unique on the base, so Bastard Sword resolves to
        // Shiversting alone and auto identifies.
        let c = parse_official_candidates(&official(), "Bastard Sword");
        assert_eq!(c.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Shiversting"]);
        // Production cache map filters it too, and a base with
        // only the placeholder yields zero candidates, which
        // falls through to the base search instead of asking
        // the user to match art that does not exist.
        let map = official_candidate_map(&official());
        let cached = candidates_for_base(&map, "Bastard Sword");
        assert_eq!(cached.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Shiversting"]);
        assert!(candidates_for_base(&map, "Placeholder Base").is_empty());
        assert!(parse_official_candidates(&official(), "Placeholder Base")
            .is_empty());
    }

    #[test]
    fn enrich_exact_name_and_base_with_art_and_trend() {
        let mut c = parse_official_candidates(&official(), "Topaz Ring");
        let overview = json!({"lines":[
            {"name":"Call of the Brotherhood","baseType":"Topaz Ring",
             "icon":"https://web.poecdn.com/gen/image/x/Call.png",
             "sparkLine":{"totalChange":5.0,"data":[0,1.2,3.0,5.0]}},
            {"name":"Levinstone","baseType":"Sapphire Ring",
             "icon":"https://web.poecdn.com/gen/image/x/Wrong.png",
             "sparkLine":{"totalChange":-9.0,"data":[0,-9.0]}}
        ]});
        enrich_candidates(&mut c, &overview);
        assert_eq!(c[0].icon_url.as_deref(),
            Some("https://web.poecdn.com/gen/image/x/Call.png"));
        assert_eq!(c[0].trend.as_ref().unwrap().total_change, 5.0);
        // Wrong-base line never paints Levinstone.
        assert!(c[1].icon_url.is_none() && c[1].trend.is_none());
    }

    #[test]
    fn falling_trend_keeps_negative_change() {
        let line = json!({"sparkLine":{"totalChange":-27.18,
            "data":[0,-2.05,-10.77,-27.18]}});
        let t = parse_trend(&line).unwrap();
        assert!(t.total_change < 0.0);
        assert!(parse_trend(&json!({})).is_none());
    }

    #[test]
    fn ninja_type_by_class_all_covered() {
        assert_eq!(ninja_unique_types("Rings"), ["UniqueAccessories"]);
        assert_eq!(ninja_unique_types("Bows"), ["UniqueWeapons"]);
        assert_eq!(ninja_unique_types("Helmets"), ["UniqueArmours"]);
        assert_eq!(ninja_unique_types("Flasks"), ["UniqueFlasks"]);
        assert_eq!(ninja_unique_types("Charms"), ["UniqueCharms"]);
        assert_eq!(ninja_unique_types("Jewels"), ["UniqueJewels"]);
        assert_eq!(ninja_unique_types("Relics"), ["UniqueSanctumRelics"]);
        assert_eq!(ninja_unique_types("Tablets"), ["UniqueTablets"]);
        assert_eq!(ninja_unique_types("Brand New Class").len(), 8);
    }

    #[test]
    fn exchange_sparkline_lowercase_parses() {
        // Currency/stackable lines carry lowercase sparkline.
        let line = json!({"id":"divine","sparkline":
            {"totalChange":12.5,"data":[0,4.0,12.5]}});
        assert_eq!(parse_trend(&line).unwrap().total_change, 12.5);
    }

    #[test]
    fn exchange_volume_per_hour_from_primary_values() {
        // Leonardo 2026-12-25: currency shows Volume X / hour.
        let line = json!({"id":"divine","primaryValue":1.0,
            "volumePrimaryValue":1240.0,
            "sparkline":{"totalChange":4.0,"data":[0,4.0]}});
        let t = parse_exchange_trend(&line).unwrap();
        assert_eq!(t.volume_per_hour, Some(1240.0));
        assert_eq!(format_volume_per_hour(1240.0), "1,240");
        // Cheap currency: volume in primary / tiny unit price.
        let cheap = json!({"id":"exalted","primaryValue":0.003,
            "volumePrimaryValue":96.0,
            "sparkline":{"totalChange":-6.0,"data":[0,-6.0]}});
        let t = parse_exchange_trend(&cheap).unwrap();
        assert!((t.volume_per_hour.unwrap() - 32000.0).abs() < 1.0);
        assert_eq!(format_volume_per_hour(32000.0), "32,000");
        assert_eq!(format_volume_per_hour(4.24), "4.2");
        // No volume on the line: trend only, nothing invented.
        let bare = json!({"sparkline":{"totalChange":1.0,"data":[0,1.0]}});
        assert_eq!(parse_exchange_trend(&bare).unwrap().volume_per_hour, None);
        // Unique trend never carries volume.
        assert_eq!(parse_trend(&line).unwrap().volume_per_hour, None);
    }

    #[test]
    fn trend_only_unique_and_currency_stackable() {
        let rare_staff = crate::parse_item(
            "Item Class: Staves\nRarity: Rare\nBrood Song\nChiming Staff\n--------\nItem Level: 81");
        assert!(!trend_eligible(&rare_staff));
        let magic = crate::parse_item(
            "Item Class: Rings\nRarity: Magic\nSapphire Ring of the Fox\n--------\nItem Level: 80");
        assert!(!trend_eligible(&magic));
        let waystone = crate::parse_item(
            "Item Class: Waystones\nRarity: Rare\nBlasted Charge\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\n--------\nItem Level: 82");
        assert!(!trend_eligible(&waystone));
        let tablet = crate::parse_item(
            "Item Class: Tablets\nRarity: Rare\nTest Tablet\nBreach Tablet\n--------\nItem Level: 80");
        assert!(!trend_eligible(&tablet));
        let currency = crate::parse_item(
            "Item Class: Stackable Currency\nRarity: Currency\nDivine Orb\n--------\nStack Size: 1/10");
        assert!(trend_eligible(&currency));
        let unique = crate::parse_item(
            "Item Class: Rings\nRarity: Unique\nCall of the Brotherhood\nTopaz Ring\n--------\nItem Level: 70");
        assert!(trend_eligible(&unique));
        let unidentified = crate::parse_item(
            "Item Class: Rings\nRarity: Unique\nTopaz Ring\n--------\nItem Level: 70\n--------\nUnidentified");
        assert!(!trend_eligible(&unidentified));
    }

    #[test]
    fn needs_choice_only_unidentified_unknown_unique() {
        let un = crate::parse_item(
            "Item Class: Rings\nRarity: Unique\nTopaz Ring\n--------\nItem Level: 70\n--------\nUnidentified");
        assert!(needs_unique_choice(&un));
        let mut chosen = un.clone();
        chosen.name = "Call of the Brotherhood".into();
        assert!(!needs_unique_choice(&chosen));
        let id = crate::parse_item(
            "Item Class: Rings\nRarity: Unique\nCall of the Brotherhood\nTopaz Ring\n--------\nItem Level: 70");
        assert!(!needs_unique_choice(&id));
    }
}

static EXCHANGE_CACHE: Mutex<Option<(
    Instant, String, Arc<HashMap<String, UniqueTrend>>)>> =
    Mutex::new(None);
static EXCHANGE_FLIGHT: Mutex<()> = Mutex::new(());

fn exchange_trends(league: &str) -> Arc<HashMap<String, UniqueTrend>> {
    {
        let cache = EXCHANGE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, cached_league, trends)) = &*cache {
            if cached_league == league && at.elapsed() < Duration::from_secs(3600) {
                return trends.clone();
            }
        }
    }
    let _flight = EXCHANGE_FLIGHT.lock()
        .unwrap_or_else(|e| e.into_inner());
    {
        let cache = EXCHANGE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, cached_league, trends)) = &*cache {
            if cached_league == league && at.elapsed() < Duration::from_secs(3600) {
                return trends.clone();
            }
        }
    }
    // Four workers at most: thirteen simultaneous overview
    // threads competed with the live search for sockets and
    // CPU, while the trend itself is auxiliary.
    let types = crate::trade::NINJA_TYPES;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let fetched: Mutex<Vec<Value>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4.min(types.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1,
                    std::sync::atomic::Ordering::SeqCst);
                let Some(typ) = types.get(i) else { break };
                let url = format!(
                    "https://poe.ninja/poe2/api/economy/exchange/current/overview?league={}&type={typ}",
                    urlencode(league));
                if let Some(v) = fetch_json(&url) {
                    fetched.lock().unwrap_or_else(|e| e.into_inner()).push(v);
                }
            });
        }
    });
    let mut trends: HashMap<String, UniqueTrend> = HashMap::new();
    for overview in fetched.into_inner().unwrap_or_else(|e| e.into_inner()) {
        for line in overview["lines"].as_array()
            .map(|a| a.as_slice()).unwrap_or(&[]).iter().take(4096) {
            if trends.len() >= 8192 { break; }
            let Some(id) = line["id"].as_str().filter(|v| v.len() <= 128)
                else { continue };
            if !trends.contains_key(id) {
                if let Some(trend) = parse_exchange_trend(line) {
                    trends.insert(id.to_string(), trend);
                }
            }
        }
    }
    let trends = Arc::new(trends);
    if !trends.is_empty() {
        *EXCHANGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((Instant::now(), league.to_string(), trends.clone()));
    }
    trends
}

/// Trend only where a real series exists: identified unique
/// from the stash overview, currency and stackable exchange
/// items by real exchange id. Waystone, tablet, rare and magic
/// gear have no market series. currency_id_for_item slugs any
/// name, so without this gate a rare staff fired the thirteen
/// poe.ninja exchange overviews for a trend that cannot exist.
pub fn trend_eligible(item: &Item) -> bool {
    (item.rarity == "Unique" && !needs_unique_choice(item))
        || crate::trade::is_currency_item(item)
}
pub fn fetch_item_trend(league: &str, item: &Item) -> Option<UniqueTrend> {
    if !trend_eligible(item) { return None; }
    if item.rarity == "Unique" {
        return fetch_unique_trend(league, item);
    }
    let id = crate::trade::currency_id_for_item(item)?;
    exchange_trends(league).get(&id).cloned()
}
