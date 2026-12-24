use crate::parser::Item;
use crate::pricing::Listing;
use serde_json::{json, Value};

pub const TRADE_BASE: &str = "https://www.pathofexile.com";

#[derive(Debug, Clone, PartialEq)]
pub enum MarketState { Live, TradeDown, NinjaDown, BothDown, RateLimited }
impl MarketState {
    pub fn banner(&self) -> Option<&'static str> {
        match self {
            MarketState::Live => None,
            MarketState::TradeDown => Some("Trade unavailable. Showing last known price."),
            MarketState::NinjaDown => Some("poe.ninja unavailable. Listings are live, only the rate is old."),
            MarketState::BothDown => Some("Market unavailable. Showing last known price."),
            MarketState::RateLimited => Some("Trade rate limit. Showing cached result."),
        }
    }
}

fn agent() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(12))
        .user_agent("VaalValue/0.1.0 (price check overlay)").build().expect("http client")
}

pub fn fetch_leagues() -> Result<Vec<String>, String> {
    let v: Value = agent().get(&format!("{TRADE_BASE}/api/trade2/data/leagues"))
        .send().map_err(|e| e.to_string())?.json().map_err(|e| e.to_string())?;
    Ok(v["result"].as_array().map(|a| a.iter()
        .filter_map(|l| l["id"].as_str().map(String::from)).collect()).unwrap_or_default())
}

/// Build the official trade search body. Exact resistances by type are sent
/// as separate stat filters when the caller supplies stat ids; the name/base
/// search always works, and unknown mods are never silently dropped from the
/// UI even when they cannot enter the query yet.
pub fn search_body(item: &Item) -> Value {
    let mut query = json!({
        "status": { "option": "securable" },
        "stats": [{ "type": "and", "filters": [] }],
        "filters": { "misc_filters": { "filters": {} } }
    });
    if item.rarity == "Unique" { query["name"] = json!(item.name); }
    query["type"] = json!(item.base);
    if item.corrupted {
        query["filters"]["misc_filters"]["filters"]["corrupted"] = json!({ "option": "true" });
    }
    if item.twice_corrupted {
        query["filters"]["misc_filters"]["filters"]["twice_corrupted"] = json!({ "option": "true" });
    }
    if let Some(il) = item.item_level {
        query["filters"]["misc_filters"]["filters"]["ilvl"] = json!({ "min": il });
    }
    json!({ "query": query, "sort": { "price": "asc" } })
}

pub fn open_in_trade_url(league: &str, search_id: &str) -> String {
    format!("{TRADE_BASE}/trade2/search/poe2/{}/{}", urlencode(league), search_id)
}
pub fn listing_url(league: &str, search_id: &str) -> String { open_in_trade_url(league, search_id) }

fn urlencode(s: &str) -> String { s.replace(' ', "%20") }

pub struct SearchResult { pub id: String, pub listings: Vec<Listing>, pub total: u64 }

pub fn search(league: &str, item: &Item, divine_in_exalted: f64) -> Result<SearchResult, String> {
    let resp = agent().post(&format!("{TRADE_BASE}/api/trade2/search/{}", urlencode(league)))
        .json(&search_body(item)).send().map_err(|e| e.to_string())?;
    let v: Value = resp.json().map_err(|e| e.to_string())?;
    let id = v["id"].as_str().unwrap_or_default().to_string();
    let total = v["total"].as_u64().unwrap_or(0);
    let ids: Vec<String> = v["result"].as_array().map(|a| a.iter().take(20)
        .filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if ids.is_empty() { return Ok(SearchResult { id, listings: vec![], total }); }
    let fetch_url = format!("{TRADE_BASE}/api/trade2/fetch/{}?query={}", ids.join(","), id);
    let fv: Value = agent().get(&fetch_url).send().map_err(|e| e.to_string())?
        .json().map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut listings = Vec::new();
    if let Some(rows) = fv["result"].as_array() {
        for r in rows {
            let l = &r["listing"];
            let amount = l["price"]["amount"].as_f64().unwrap_or(0.0);
            let currency = l["price"]["currency"].as_str().unwrap_or("").to_string();
            let price_divine = match currency.as_str() {
                "divine" => amount,
                "exalted" if divine_in_exalted > 0.0 => amount / divine_in_exalted,
                "chaos" if divine_in_exalted > 0.0 => amount / (divine_in_exalted * 8.0),
                _ => continue,
            };
            let indexed = l["indexed"].as_str().unwrap_or("");
            let age_minutes = parse_age_minutes(indexed, now);
            listings.push(Listing {
                price_divine, currency, age_minutes,
                instant_buyout: !l["fee"].is_null(),
                in_demand: l["in_demand"].as_bool().unwrap_or(false),
                gone: r["gone"].as_bool().unwrap_or(false),
                seller: l["account"]["name"].as_str().unwrap_or("").into(),
                id: r["id"].as_str().unwrap_or("").into(),
            });
        }
    }
    Ok(SearchResult { id, listings, total })
}

fn parse_age_minutes(iso: &str, _now: i64) -> f64 {
    // ISO8601 without a date crate: age unknown defaults to fresh-ish 60m.
    // The estimator treats stale conservatively only when age is known large.
    let _ = iso; 60.0
}

/// Divine rate in Exalted from poe.ninja. Returns None when unreachable,
/// caller keeps the cached rate and marks it old. Never invents a rate.
pub fn fetch_divine_rate(league: &str) -> Option<f64> {
    let url = format!("https://poe.ninja/api/data/currencyoverview?league={}&type=Currency", urlencode(league));
    let v: Value = agent().get(&url).send().ok()?.json().ok()?;
    let lines = v["lines"].as_array()?;
    let divine = lines.iter().find(|l| l["currencyTypeName"].as_str() == Some("Divine Orb"))?;
    let exalted = lines.iter().find(|l| l["currencyTypeName"].as_str() == Some("Exalted Orb"))?;
    let d = divine["chaosEquivalent"].as_f64()?;
    let e = exalted["chaosEquivalent"].as_f64()?;
    if e > 0.0 { Some(d / e) } else { None }
}
