use crate::parser::Item;
use crate::pricing::Listing;
use crate::stats::{load_stat_index, StatIndex};
use serde_json::{json, Value};

pub const TRADE_BASE: &str = "https://www.pathofexile.com";

#[derive(Debug, Clone, PartialEq)]
pub enum MarketState { Live, TradeDown, NinjaDown, BothDown, RateLimited }
impl MarketState {
    pub fn banner(&self) -> Option<&'static str> {
        match self {
            MarketState::Live => None,
            MarketState::TradeDown => Some("Trade unavailable. Showing last known price."),
            MarketState::NinjaDown => None, // rate only: header shows it discreetly, no banner
            MarketState::BothDown => Some("Market unavailable. Showing last known price."),
            MarketState::RateLimited => Some("Trade rate limit. Showing cached result."),
        }
    }
}

pub fn http_client() -> reqwest::blocking::Client {
    let mut builder = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .user_agent("VaalValue/0.1.7 (price check overlay)");
    // Honour the system proxy when present (corporate networks, tests).
    if let Ok(proxy) = std::env::var("HTTPS_PROXY").or_else(|_| std::env::var("https_proxy")) {
        if let Ok(p) = reqwest::Proxy::all(&proxy) { builder = builder.proxy(p); }
    }
    builder.build().unwrap_or_else(|_| reqwest::blocking::Client::new())
}
fn agent() -> reqwest::blocking::Client { http_client() }

pub const FALLBACK_LEAGUES: &[&str] =
    &["Conquerors of Wraeclast", "HC Conquerors of Wraeclast", "Standard", "Hardcore"];

pub fn parse_leagues(v: &Value) -> Vec<String> {
    v["result"].as_array().map(|a| a.iter()
        .filter_map(|l| l["id"].as_str().map(String::from)).collect()).unwrap_or_default()
}

pub fn fetch_leagues() -> Result<Vec<String>, String> {
    let v: Value = agent().get(&format!("{TRADE_BASE}/api/trade2/data/leagues"))
        .send().map_err(|e| e.to_string())?.json().map_err(|e| e.to_string())?;
    let leagues = parse_leagues(&v);
    if leagues.is_empty() { Err("empty league list".into()) } else { Ok(leagues) }
}

/// Live leagues when reachable, else the cached list, else the built-in
/// fallback. Returns (leagues, came_from_live_call).
pub fn leagues_with_fallback(cached: &[String]) -> (Vec<String>, bool) {
    match fetch_leagues() {
        Ok(l) => (l, true),
        Err(_) if !cached.is_empty() => (cached.to_vec(), false),
        Err(_) => (FALLBACK_LEAGUES.iter().map(|s| s.to_string()).collect(), false),
    }
}

/// Build the official trade search body. Exact resistances by type are sent
/// as separate stat filters when the caller supplies stat ids; the name/base
/// search always works, and unknown mods are never silently dropped from the
/// UI even when they cannot enter the query yet.
pub fn search_body(item: &Item) -> Value { search_body_with_stats(item, None).0 }

/// Search body with per-modifier stat filters when a stat index is
/// available. Returns the body plus raw texts of enabled modifiers that
/// could not be mapped (New mods), so the UI reports them instead of
/// silently dropping them.
pub fn search_body_with_stats(item: &Item, stats: Option<&StatIndex>) -> (Value, Vec<String>) {
    let mut query = json!({
        "status": { "option": "securable" },
        "stats": [{ "type": "and", "filters": [] }],
        "filters": { "misc_filters": { "filters": {} } }
    });
    if item.rarity == "Unique" { query["name"] = json!(item.name); }
    // Base must be a singular base type (Lunar Amulet), never the
    // plural item class (Amulets) the clipboard header carries; a
    // class name as type returns zero listings. When only the class
    // is known, omit type instead of searching a wrong one.
    const CLASSES: &[&str] = &["Amulets","Rings","Belts","Helmets","Body Armours",
        "Gloves","Boots","Shields","Quivers","Flasks","Charms","Jewels","Waystones",
        "Tablets","Relics","Talismans","Wands","Staves","Sceptres","Bows","Crossbows",
        "Spears","Flails","Daggers","Claws","Foci","Bucklers","Targes"];
    if !item.base.is_empty() && !CLASSES.contains(&item.base.as_str()) {
        query["type"] = json!(item.base);
    }
    if item.corrupted {
        query["filters"]["misc_filters"]["filters"]["corrupted"] = json!({ "option": "true" });
    }
    if let Some(tier) = item.waystone_tier {
        query["filters"]["map_filters"] = json!({ "filters": {
            "map_tier": { "min": tier, "max": tier } } });
    }
    if item.twice_corrupted {
        query["filters"]["misc_filters"]["filters"]["twice_corrupted"] = json!({ "option": "true" });
    }
    // Item level is shown as a chip, not a hard filter: an exact ilvl
    // minimum starves listings for ordinary gear.
    let mut unmapped = Vec::new();
    if let Some(idx) = stats {
        let (filters, missing) = idx.stat_filters(&item.modifiers);
        unmapped = missing;
        query["stats"][0]["filters"] = json!(filters);
    }
    (json!({ "query": query, "sort": { "price": "asc" } }), unmapped)
}

pub fn open_in_trade_url(league: &str, search_id: &str) -> String {
    format!("{TRADE_BASE}/trade2/search/poe2/{}/{}", urlencode(league), search_id)
}
pub fn listing_url(league: &str, search_id: &str) -> String { open_in_trade_url(league, search_id) }

fn urlencode(s: &str) -> String { s.replace(' ', "%20") }

pub struct SearchResult { pub id: String, pub listings: Vec<Listing>, pub total: u64, pub unmapped: Vec<String>, pub relaxed: u8 }

/// One search attempt body at a relaxation level. Level 0 is the
/// EE2-like default (selected mods, 90 percent mins, rarity and
/// ilvl off). Zero listings relax progressively instead of showing
/// nothing: 1 lowers mins, 2 keeps the 4 strongest mods, 3 drops
/// stat filters and corrupted, keeping base/name only.
pub fn relaxed_body(item: &Item, stats: Option<&StatIndex>, level: u8) -> (Value, Vec<String>) {
    let mut it = item.clone();
    match level {
        0 => {}
        1 => for m in &mut it.modifiers { if let Some(min) = m.min { m.min = Some((min * 0.8).floor()); } }
        2 => {
            let mut enabled: Vec<usize> = it.modifiers.iter().enumerate()
                .filter(|(_, m)| m.enabled).map(|(i, _)| i).collect();
            enabled.sort_by(|&a, &b| it.modifiers[b].value.unwrap_or(0.0)
                .partial_cmp(&it.modifiers[a].value.unwrap_or(0.0)).unwrap_or(std::cmp::Ordering::Equal));
            for (rank, i) in enabled.into_iter().enumerate() {
                if rank >= 4 { it.modifiers[i].enabled = false; }
                else if let Some(min) = it.modifiers[i].min { it.modifiers[i].min = Some((min * 0.7).floor()); }
            }
        }
        _ => { for m in &mut it.modifiers { m.enabled = false; } it.corrupted = false; it.twice_corrupted = false; }
    }
    search_body_with_stats(&it, stats)
}

fn body_summary(body: &Value) -> String {
    let q = &body["query"];
    let ids: Vec<String> = q["stats"][0]["filters"].as_array().map(|a| a.iter()
        .map(|f| format!("{}>={}", f["id"].as_str().unwrap_or("?"),
            f["value"]["min"].as_f64().map(|v| v.to_string()).unwrap_or_else(|| "-".into())))
        .collect()).unwrap_or_default();
    format!("type={} name={} status={} stats=[{}] filters={}",
        q["type"].as_str().unwrap_or("-"), q["name"].as_str().unwrap_or("-"),
        q["status"]["option"].as_str().unwrap_or("-"), ids.join(","),
        q["filters"].to_string())
}

pub fn search(league: &str, item: &Item, divine_in_exalted: f64) -> Result<SearchResult, String> {
    let stats = load_stat_index();
    crate::log::log(&format!("trade search item={} base={} rarity={} corrupted={} mods_enabled={} stats_index={}",
        item.name, item.base, item.rarity, item.corrupted,
        item.modifiers.iter().filter(|m| m.enabled).count(),
        stats.as_ref().map(|s| s.len()).unwrap_or(0)));
    let mut last: Option<SearchResult> = None;
    for level in 0..=3u8 {
        let (body, unmapped) = relaxed_body(item, stats.as_ref(), level);
        crate::log::log(&format!("trade search attempt level={level} {}", body_summary(&body)));
        let resp = agent().post(&format!("{TRADE_BASE}/api/trade2/search/{}", urlencode(league)))
            .json(&body).send().map_err(|e| e.to_string())?;
        let status = resp.status();
        let v: Value = resp.json().map_err(|e| e.to_string())?;
        if !status.is_success() {
            crate::log::log(&format!("trade search attempt level={level} http={status} error={}", v["error"].to_string()));
            return Err(format!("trade http {status}"));
        }
        let id = v["id"].as_str().unwrap_or_default().to_string();
        let total = v["total"].as_u64().unwrap_or(0);
        let ids: Vec<String> = v["result"].as_array().map(|a| a.iter().take(20)
            .filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        crate::log::log(&format!("trade search attempt level={level} http={status} total={total} result_ids={} unmapped={}",
            ids.len(), unmapped.len()));
        if ids.is_empty() {
            last = Some(SearchResult { id, listings: vec![], total, unmapped, relaxed: level });
            continue;
        }
        let fetch_url = format!("{TRADE_BASE}/api/trade2/fetch/{}?query={}", ids.join(","), id);
        let fresp = agent().get(&fetch_url).send().map_err(|e| e.to_string())?;
        let fstatus = fresp.status();
        let fv: Value = fresp.json().map_err(|e| e.to_string())?;
        let rows = fv["result"].as_array().cloned().unwrap_or_default();
        crate::log::log(&format!("trade fetch level={level} http={fstatus} rows={}", rows.len()));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64).unwrap_or(0);
        let mut listings = Vec::new();
        let mut skipped_currency = 0usize;
        for r in &rows {
            let l = &r["listing"];
            let amount = l["price"]["amount"].as_f64().unwrap_or(0.0);
            let currency = l["price"]["currency"].as_str().unwrap_or("").to_string();
            let price_divine = match currency.as_str() {
                "divine" => amount,
                "exalted" if divine_in_exalted > 0.0 => amount / divine_in_exalted,
                "chaos" if divine_in_exalted > 0.0 => amount / (divine_in_exalted * 8.0),
                _ => { skipped_currency += 1; continue; }
            };
            listings.push(Listing {
                price_divine, amount, currency,
                age_minutes: parse_age_minutes(l["indexed"].as_str().unwrap_or(""), now),
                instant_buyout: !l["fee"].is_null(),
                in_demand: l["in_demand"].as_bool().unwrap_or(false),
                gone: r["gone"].as_bool().unwrap_or(false),
                seller: l["account"]["name"].as_str().unwrap_or("").into(),
                id: r["id"].as_str().unwrap_or("").into(),
                icon: r["item"]["icon"].as_str().unwrap_or("").into(),
            });
        }
        crate::log::log(&format!("trade search done level={level} listings={} skipped_currency={skipped_currency}", listings.len()));
        if listings.is_empty() && level < 3 {
            last = Some(SearchResult { id, listings, total, unmapped, relaxed: level });
            continue;
        }
        return Ok(SearchResult { id, listings, total, unmapped, relaxed: level });
    }
    Ok(last.unwrap_or(SearchResult { id: String::new(), listings: vec![], total: 0, unmapped: vec![], relaxed: 3 }))
}

/// Days since unix epoch for a civil date (Howard Hinnant algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Parse an ISO8601 timestamp like 2026-12-24T07:30:00Z (offset optional)
/// into unix seconds. None when the shape is not recognized.
pub fn iso8601_to_unix(iso: &str) -> Option<i64> {
    let (date, rest) = iso.split_once('T')?;
    let mut dp = date.split('-');
    let (y, mo, d) = (dp.next()?.parse::<i64>().ok()?,
                      dp.next()?.parse::<u32>().ok()?,
                      dp.next()?.parse::<u32>().ok()?);
    let time = rest.trim_end_matches('Z');
    let (time, offset_secs) = match time.rfind(['+', '-']) {
        Some(i) if i > 0 => {
            let (t, off) = time.split_at(i);
            let sign = if off.starts_with('-') { -1 } else { 1 };
            let mut op = off[1..].split(':');
            let oh: i64 = op.next()?.parse().ok()?;
            let om: i64 = op.next().unwrap_or("0").parse().ok()?;
            (t, sign * (oh * 3600 + om * 60))
        }
        _ => (time, 0),
    };
    let mut tp = time.split(':');
    let (h, mi, sec) = (tp.next()?.parse::<i64>().ok()?,
                        tp.next()?.parse::<i64>().ok()?,
                        tp.next().unwrap_or("0").split('.').next()?.parse::<i64>().ok()?);
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + sec - offset_secs)
}

/// Listing age in minutes from its indexed timestamp. Unknown shape
/// defaults to 60m, never to a fake fresh or stale value.
pub fn parse_age_minutes(iso: &str, now_unix: i64) -> f64 {
    match iso8601_to_unix(iso) {
        Some(t) => ((now_unix - t).max(0) as f64) / 60.0,
        None => 60.0,
    }
}

/// Download image bytes (item/currency/skill art) with a size cap.
pub fn fetch_image_bytes(url: &str) -> Option<Vec<u8>> {
    let bytes = agent().get(url).send().ok()?.bytes().ok()?;
    if bytes.len() > 2_000_000 { return None; }
    Some(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn age_from_indexed_timestamp() {
        // 2026-12-24T08:00:00Z, checked against a known epoch anchor:
        // 2026-01-01T00:00:00Z == 1767225600.
        assert_eq!(iso8601_to_unix("2026-01-01T00:00:00Z"), Some(1767225600));
        let now = iso8601_to_unix("2026-12-24T10:00:00Z").unwrap();
        assert_eq!(parse_age_minutes("2026-12-24T09:30:00Z", now), 30.0);
        assert_eq!(parse_age_minutes("2026-12-21T10:00:00Z", now), 3.0 * 24.0 * 60.0);
        assert_eq!(parse_age_minutes("2026-12-24T06:00:00-03:00", now), 60.0);
        assert_eq!(parse_age_minutes("not-a-date", now), 60.0);
        assert_eq!(parse_age_minutes("2026-12-24T11:00:00Z", now), 0.0);
    }
    #[test] fn divine_rate_poe2_shape() {
        let v = json!({"core":{"primary":"divine","rates":{"exalted":292.1,"chaos":23.57}},
            "lines":[{"id":"exalted","primaryValue":0.003424}]});
        assert_eq!(parse_divine_rate(&v), Some(292.1));
        let lines_only = json!({"lines":[{"id":"exalted","primaryValue":0.004}]});
        assert_eq!(parse_divine_rate(&lines_only), Some(250.0));
        assert_eq!(parse_divine_rate(&json!({})), None);
        assert!(MarketState::NinjaDown.banner().is_none());
    }
    #[test] fn leagues_parse_and_fallback() {
        let v = json!({"result":[{"id":"Conquerors of Wraeclast"},{"id":"Standard"}]});
        assert_eq!(parse_leagues(&v), vec!["Conquerors of Wraeclast", "Standard"]);
        assert!(parse_leagues(&json!({})).is_empty());
        assert!(FALLBACK_LEAGUES.contains(&"Standard"));
    }
}

/// Divine rate in Exalted from poe.ninja PoE2 economy API.
/// Shape: { "core": { "primary": "divine", "rates": { "exalted": 292.1 } } }
/// meaning 1 Divine = 292.1 Exalted. The old PoE1 currencyoverview
/// endpoint 404s for PoE2 leagues, which is why the rate was unavailable.
/// Returns None when unreachable; caller keeps the cached rate and marks
/// it old in the header. Never invents a rate.
pub fn parse_divine_rate(v: &Value) -> Option<f64> {
    if let Some(rate) = v["core"]["rates"]["exalted"].as_f64() {
        if rate > 0.0 { return Some(rate); }
    }
    // Fallback: lines carry primaryValue in Divine per unit.
    let lines = v["lines"].as_array()?;
    let exalted = lines.iter().find(|l| l["id"].as_str() == Some("exalted"))?;
    let per_divine = exalted["primaryValue"].as_f64()?;
    if per_divine > 0.0 { Some(1.0 / per_divine) } else { None }
}

pub fn fetch_divine_rate(league: &str) -> Option<f64> {
    let url = format!(
        "https://poe.ninja/poe2/api/economy/exchange/current/overview?league={}&type=Currency",
        urlencode(league));
    let v: Value = agent().get(&url).send().ok()?.json().ok()?;
    parse_divine_rate(&v)
}

pub fn parse_currency_rates(v: &Value) -> Option<(f64, f64)> {
    let exalted = parse_divine_rate(v)?;
    let chaos = v["core"]["rates"]["chaos"].as_f64().filter(|r| *r > 0.0)
        .or_else(|| v["lines"].as_array()?.iter()
            .find(|l| l["id"].as_str() == Some("chaos"))
            .and_then(|l| l["primaryValue"].as_f64())
            .filter(|r| *r > 0.0).map(|r| 1.0 / r))?;
    Some((exalted, chaos))
}
pub fn fetch_currency_rates(league: &str) -> Option<(f64, f64)> {
    let url = format!("https://poe.ninja/poe2/api/economy/exchange/current/overview?league={}&type=Currency", urlencode(league));
    let v: Value = agent().get(&url).send().ok()?.json().ok()?;
    parse_currency_rates(&v)
}
/// Official currency art by trade currency id. Unknown id returns
/// None so UI shows the name as text, never a wrong icon.
pub fn currency_icon_url(id: &str) -> Option<&'static str> {
    Some(match id {
        "divine" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencymodvalues.webp",
        "exalted" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyaddmodtorare.webp",
        "chaos" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyrerollrare.webp",
        "mirror" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyduplicate.webp",
        "vaal" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyvaal.webp",
        _ => return None,
    })
}
#[cfg(test)]
mod waystone_currency_tests {
    use super::*; use crate::parser::parse_item;
    #[test] fn waystone_tier_filter_exact() {
        let it=parse_item("Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier 16)\n--------\nWaystone Tier: 16\n--------\nItem Level: 82");
        let body=search_body(&it);
        assert_eq!(body["query"]["filters"]["map_filters"]["filters"]["map_tier"]["min"],16);
        assert_eq!(body["query"]["filters"]["map_filters"]["filters"]["map_tier"]["max"],16);
        assert_eq!(body["query"]["type"],"Waystone");
    }
    #[test] fn marchioness_lunar_amulet_body_and_relaxation() {
        let t="Item Class: Amulets\nRarity: Rare\nMarchioness\nLunar Amulet\n--------\nItem Level: 82\n--------\n+38 to Spirit (implicit)\n+44 to Intelligence (suffix)\n+31% to Lightning Resistance (suffix)\n27% increased Cast Speed (suffix)\n+96 to maximum Life (prefix)\n+58 to maximum Mana (prefix)\n35% increased Spell Damage (prefix)";
        let it=parse_item(t);
        assert_eq!(it.base,"Lunar Amulet");
        let body=search_body(&it);
        assert_eq!(body["query"]["type"],"Lunar Amulet");
        assert!(body["query"].get("name").is_none(), "rare: no name filter");
        assert!(body["query"]["filters"]["misc_filters"]["filters"].get("rarity").is_none());
        let (b3,_)=relaxed_body(&it,None,3);
        assert_eq!(b3["query"]["type"],"Lunar Amulet");
        // class-only base never searches plural type
        let mut class_only=it.clone(); class_only.base="Amulets".into();
        assert!(search_body(&class_only)["query"].get("type").is_none());
    }
    #[test] fn rates_and_icons() {
        let v=json!({"core":{"rates":{"exalted":292.1,"chaos":23.57}}});
        assert_eq!(parse_currency_rates(&v),Some((292.1,23.57)));
        assert!(currency_icon_url("chaos").is_some());
        assert!(currency_icon_url("unknown-thing").is_none());
    }
}
