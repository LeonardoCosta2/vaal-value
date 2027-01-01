use crate::parser::Item;
use crate::pricing::{group_listings, need_more_pages, Listing, ListingItem};
use crate::expedition::MarketPrice;
use crate::stats::{load_stat_index, StatIndex};
use serde_json::{json, Value};

pub const TRADE_BASE: &str = "https://www.pathofexile.com";

#[derive(Debug, Clone, PartialEq)]
pub enum MarketState { Live, TradeDown, NinjaDown, BothDown, RateLimited }
impl MarketState {
    pub fn banner(&self) -> Option<&'static str> {
        match self {
            MarketState::Live => None,
            MarketState::TradeDown => Some("Trade unavailable. No price invented."),
            MarketState::NinjaDown => None, // rate only: header shows it discreetly, no banner
            MarketState::BothDown => Some("Market unavailable. No price invented."),
            MarketState::RateLimited => None, // status line carries the exact wait
        }
    }
}

pub fn http_client() -> reqwest::blocking::Client {
    // One pooled client for the whole run: building a client per
    // request paid a fresh TLS handshake on every search/fetch,
    // which read as a slow search even when the site was fast.
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> =
        std::sync::OnceLock::new();
    CLIENT.get_or_init(|| build_http_client()).clone()
}
fn build_http_client() -> reqwest::blocking::Client {
    let mut builder = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        // Tray app: keep at most two idle sockets per host and
        // release them after a task, instead of a growing pool.
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(std::time::Duration::from_secs(300))
        .tcp_nodelay(true)
        .user_agent(concat!("VaalValue/", env!("CARGO_PKG_VERSION"), " (+https://github.com/LeonardoCosta2/vaal-value; price check overlay)"));
    // Honour the system proxy when present (corporate networks, tests).
    if let Ok(proxy) = std::env::var("HTTPS_PROXY").or_else(|_| std::env::var("https_proxy")) {
        if let Ok(p) = reqwest::Proxy::all(&proxy) { builder = builder.proxy(p); }
    }
    builder.build().unwrap_or_else(|_| reqwest::blocking::Client::new())
}
fn agent() -> reqwest::blocking::Client { http_client() }

pub const MAX_TRADE_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_JSON_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_HTML_RESPONSE_BYTES: usize = 1024 * 1024;
pub const MAX_IMAGE_RESPONSE_BYTES: usize = 1024 * 1024;

/// Stream a response with a hard byte ceiling. Checking length
/// after resp.bytes()/text() is too late: a bad or hostile
/// endpoint could already have allocated unbounded RAM.
pub fn read_response_limited(
    mut resp: reqwest::blocking::Response, max_bytes: usize,
) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    if resp.content_length().is_some_and(|n| n > max_bytes as u64) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData, "response exceeds memory limit"));
    }
    let mut bytes = Vec::with_capacity(
        resp.content_length().unwrap_or(0).min(max_bytes as u64) as usize);
    resp.by_ref().take(max_bytes as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData, "response exceeds memory limit"));
    }
    bytes.shrink_to_fit();
    Ok(bytes)
}
pub fn read_response_text_limited(
    resp: reqwest::blocking::Response, max_bytes: usize,
) -> std::io::Result<String> {
    String::from_utf8(read_response_limited(resp, max_bytes)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
pub fn read_response_json_limited(
    resp: reqwest::blocking::Response, max_bytes: usize,
) -> Option<Value> {
    serde_json::from_slice(&read_response_limited(resp, max_bytes).ok()?).ok()
}

/// One official trade response. retry_after_secs is the real
/// Retry-After header (seconds or HTTP date), never invented.
#[derive(Debug)]
pub struct TradeResponse { pub status: u16, pub body: Value,
    pub retry_after_secs: Option<u64> }

/// No automatic retry on a real GGG 429 (Leonardo approved
/// 2027-01-01). Retrying inside a restriction spends another
/// hit and can extend it. The caller gets the wait and the
/// user decides when to Ctrl+D again.
pub fn retry_delay_secs(_status: u16, _retry_after_secs: Option<u64>,
                        _attempt: u32) -> Option<u64> {
    None
}

/// Priority queue for official trade requests. One request on
/// the wire at a time, except necessary fetch pages which run
/// in pairs like EE2. A waiting search jumps ahead of waiting
/// data and background work, so decoration can never queue in
/// front of the price the user just asked for. Pacing sleeps
/// happen before a ticket is taken, never while holding it.
struct TradeQueueState {
    active: bool,
    waiting: Vec<(crate::ratelimit::RequestKind, u64)>,
}
static TRADE_QUEUE: std::sync::Mutex<TradeQueueState> =
    std::sync::Mutex::new(TradeQueueState { active: false, waiting: Vec::new() });
static TRADE_QUEUE_READY: std::sync::Condvar = std::sync::Condvar::new();
static TRADE_QUEUE_SEQ: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn queue_ticket_wins(waiting: &[(crate::ratelimit::RequestKind, u64)],
                     ticket: (crate::ratelimit::RequestKind, u64)) -> bool {
    // Highest priority first, oldest ticket inside a priority.
    waiting.iter().all(|other| {
        ticket.0 < other.0 || (ticket.0 == other.0 && ticket.1 <= other.1)
    })
}

struct TradeQueueGuard;
impl TradeQueueGuard {
    fn acquire(kind: crate::ratelimit::RequestKind) -> Self {
        let seq = TRADE_QUEUE_SEQ.fetch_add(1,
            std::sync::atomic::Ordering::SeqCst);
        let ticket = (kind, seq);
        let mut state = TRADE_QUEUE.lock()
            .unwrap_or_else(|e| e.into_inner());
        state.waiting.push(ticket);
        loop {
            if !state.active && queue_ticket_wins(&state.waiting, ticket) {
                state.waiting.retain(|t| *t != ticket);
                state.active = true;
                return Self;
            }
            state = TRADE_QUEUE_READY.wait(state)
                .unwrap_or_else(|e| e.into_inner());
        }
    }
}
impl Drop for TradeQueueGuard {
    fn drop(&mut self) {
        let mut state = TRADE_QUEUE.lock()
            .unwrap_or_else(|e| e.into_inner());
        state.active = false;
        drop(state);
        TRADE_QUEUE_READY.notify_all();
    }
}

/// Every official trade request: honest VaalValue user agent, no
/// browser UA spoof. When the user logged in once in Settings,
/// the POESESSID session cookie (DPAPI local, never logged) is
/// attached so GGG keys us on the account bucket instead of the
/// stricter anonymous IP bucket. Status and rate headers are
/// logged on every response so 400 vs 403 vs 429 is provable
/// from the log; set-cookie is never logged.
pub fn trade_send_json(kind: crate::ratelimit::RequestKind, label: &str,
                       build: impl FnMut(&reqwest::blocking::Client)
                           -> reqwest::blocking::RequestBuilder)
    -> Result<TradeResponse, TradeError> {
    trade_send_json_retry(kind, label, build, true)
}
/// Same sender for a travel command: one user click, one POST.
fn trade_send_json_once(label: &str,
                        build: impl FnMut(&reqwest::blocking::Client)
                            -> reqwest::blocking::RequestBuilder)
    -> Result<TradeResponse, TradeError> {
    trade_send_json_retry(crate::ratelimit::RequestKind::Search,
        label, build, true)
}
fn trade_send_json_retry(kind: crate::ratelimit::RequestKind, label: &str,
                         mut build: impl FnMut(&reqwest::blocking::Client)
                             -> reqwest::blocking::RequestBuilder,
                         queued: bool)
    -> Result<TradeResponse, TradeError> {
    // Header driven pacing before the queue ticket: a paced
    // background request sleeps here and never blocks a search
    // behind it. An active restriction sends nothing at all.
    loop {
        match crate::ratelimit::reserve(kind, label) {
            crate::ratelimit::RateDecision::Send { remaining } => {
                crate::log::log(&format!(
                    "rate decision label={label} kind={} action=send remaining={remaining:?}",
                    kind.label()));
                break;
            }
            crate::ratelimit::RateDecision::Pace { wait_ms, remaining } => {
                crate::log::log(&format!(
                    "rate decision label={label} kind={} action=pace wait_ms={wait_ms} remaining={remaining:?}",
                    kind.label()));
                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
            }
            crate::ratelimit::RateDecision::Blocked { wait_secs, remaining } => {
                crate::log::log(&format!(
                    "trade request blocked locally label={label} kind={} wait_secs={wait_secs} remaining={remaining:?}, no network request sent",
                    kind.label()));
                return Err(TradeError::RateLimited {
                    retry_after_secs: wait_secs });
            }
        }
    }
    let queue_started = std::time::Instant::now();
    let _queue = if queued {
        Some(TradeQueueGuard::acquire(kind))
    } else { None };
    let queue_wait_ms = queue_started.elapsed().as_millis();
    crate::log::log(&format!(
        "trade timing phase=queue label={label} queued={queued} wait_ms={queue_wait_ms}"));
    // A parallel fetch may have learned a restriction while
    // this request waited for the queue. Never send into it.
    let restricted = crate::ratelimit::blocked_remaining_secs(label);
    if restricted > 0 {
        crate::log::log(&format!(
            "trade request blocked locally label={label} restriction learned while queued wait_secs={restricted}, no network request sent"));
        return Err(TradeError::RateLimited {
            retry_after_secs: restricted });
    }
    let client = agent();
    let mut req = build(&client);
    if let Some(cookie) = crate::auth::cookie_header() {
        req = req.header("Cookie", cookie);
    }
    let network_started = std::time::Instant::now();
    let resp = req
        .header("Accept", "application/json")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", "https://www.pathofexile.com/trade2")
        .send()
        .map_err(|e| TradeError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    let http_version = format!("{:?}", resp.version());
    let mut raw_headers: Vec<(String, String)> = Vec::new();
    let mut retry_after = None;
    for (name, value) in resp.headers() {
        let name = name.as_str().to_lowercase();
        let Ok(value) = value.to_str() else { continue };
        if name == "retry-after" || name.starts_with("x-rate-limit")
            || name == "cf-ray" || name == "content-type" {
            raw_headers.push((name.clone(), value.to_string()));
        }
        if name == "retry-after" {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64).unwrap_or(0);
            retry_after = crate::ratelimit::parse_retry_after(value, now);
        }
    }
    // Body as text first: a 403 Cloudflare page is HTML, and
    // resp.json() used to turn it into a generic network
    // error with no status logged. Non-JSON becomes a labelled
    // error body instead.
    let text = read_response_text_limited(resp, MAX_TRADE_RESPONSE_BYTES)
        .map_err(|e| TradeError::Network(e.to_string()))?;
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({
        "error": { "message": "non-JSON response from trade" } }));
    // Body wait text is a fallback only when no header came.
    // note_response folds rules, states and restriction into
    // the budget and returns the effective 429 wait, including
    // endpoint backoff when GGG sent no wait at all.
    let effective_retry = retry_after.or_else(|| body_wait_secs(&v));
    let noted_wait = crate::ratelimit::note_response(
        status, label, &raw_headers, effective_retry);
    let effective_retry = noted_wait.or(effective_retry);
    if (200..300).contains(&status) {
        let rate_state = raw_headers.iter()
            .filter(|(n, _)| n.contains("-state"))
            .map(|(n, v)| format!("{n}={v}"))
            .collect::<Vec<_>>().join(" ");
        crate::log::log(&format!(
            "trade response label={label} http={status} version={http_version} bytes={} queue_wait_ms={queue_wait_ms} network_ms={} retry_after={effective_retry:?} remaining={:?} {rate_state}",
            text.len(), network_started.elapsed().as_millis(),
            crate::ratelimit::min_remaining()));
    } else {
        crate::log::log(&format!(
            "trade response label={label} http={status} version={http_version} bytes={} queue_wait_ms={queue_wait_ms} network_ms={} retry_after={effective_retry:?} headers={raw_headers:?} body={}",
            text.len(), network_started.elapsed().as_millis(),
            text.chars().take(200).collect::<String>()));
    }
    Ok(TradeResponse { status, body: v,
        retry_after_secs: effective_retry })
}

/// "Rate limit exceeded, wait 60 seconds" -> 60. Only a number
/// right after the word wait counts, never an error code.
fn body_wait_secs(v: &Value) -> Option<u64> {
    let msg = v["error"]["message"].as_str()?;
    let words: Vec<&str> = msg.split_whitespace().collect();
    words.windows(2).find(|w| w[0].eq_ignore_ascii_case("wait"))
        .and_then(|w| w[1].trim_matches(|c: char| !c.is_ascii_digit()).parse().ok())
}
fn trade_label(url: &str) -> &'static str {
    if url.contains("/search/") { "search" }
    else if url.contains("/fetch/") { "fetch" }
    else if url.contains("/whisper") { "whisper" }
    else if url.contains("/exchange/") { "exchange" }
    else if url.contains("/data/stats") { "data-stats" }
    else if url.contains("/data/static") { "data-static" }
    else if url.contains("/data/items") { "data-items" }
    else if url.contains("/data/leagues") { "data-leagues" }
    else { "other" }
}
pub fn trade_get_json(url: &str) -> Result<TradeResponse, TradeError> {
    let label = trade_label(url);
    trade_send_json(crate::ratelimit::RequestKind::from_label(label),
        label, |c| c.get(url))
}
/// Fetch page without the serial queue, for the first two
/// pages of one search running in parallel like EE2. Extra
/// pages are FetchExtra and reserve the last hit for search.
fn trade_fetch_json_parallel(url: &str, extra: bool)
    -> Result<TradeResponse, TradeError> {
    let (kind, label) = if extra {
        (crate::ratelimit::RequestKind::FetchExtra, "fetch-extra")
    } else {
        (crate::ratelimit::RequestKind::Fetch, "fetch")
    };
    trade_send_json_retry(kind, label, |c| c.get(url), false)
}
fn trade_post_json(url: &str, body: &Value) -> Result<TradeResponse, TradeError> {
    let label = trade_label(url);
    trade_send_json(crate::ratelimit::RequestKind::from_label(label),
        label, |c| c.post(url).json(body))
}
fn trade_post_json_kind(url: &str, body: &Value,
                        kind: crate::ratelimit::RequestKind, label: &str)
    -> Result<TradeResponse, TradeError> {
    trade_send_json(kind, label, |c| c.post(url).json(body))
}
/// Travel to Hideout, exactly the trade site button: one POST
/// to /api/trade2/whisper with the listing hideout token, on
/// the logged-in session. Human click only, called once per
/// click, no retry, token never logged. Success false means
/// the item is contested or already gone.
pub fn travel_to_hideout(token: &str) -> Result<bool, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0);
    if !crate::pricing::hideout_token_valid(token, now) {
        return Err("This listing can no longer travel. Search again.".into());
    }
    if !crate::auth::has_session() {
        return Err("Log in to Path of Exile in Settings first.".into());
    }
    let body = json!({ "token": token });
    let TradeResponse { status, body: v, .. } = trade_send_json_once(
        "whisper", |c| c.post(format!("{TRADE_BASE}/api/trade2/whisper"))
            .header("X-Requested-With", "XMLHttpRequest")
            .header("Origin", TRADE_BASE)
            .json(&body))
        .map_err(|_| "Could not reach trade. Check connection and try again.".to_string())?;
    crate::log::log(&format!(
        "travel to hideout http={status} success={:?}",
        v["success"].as_bool()));
    match status {
        200 => Ok(v["success"].as_bool().unwrap_or(false)),
        _ => Err(travel_error_message(status, &v)),
    }
}
/// Friendly travel errors from the official body. Own listing
/// is HTTP 400 code 2, not a broken endpoint or payload.
pub fn travel_error_message(status: u16, v: &Value) -> String {
    let msg = v["error"]["message"].as_str().unwrap_or("");
    if msg.contains("selling yourself") {
        "This is your own listing. Travel is not available.".into()
    } else if status == 401 || status == 403 {
        "Login expired. Log in again in Settings.".into()
    } else if status == 429 {
        "Trade rate limit. Wait a moment and try again.".into()
    } else if !msg.is_empty() {
        format!("Travel failed: {msg}")
    } else {
        format!("Travel failed (trade http {status}).")
    }
}

pub const FALLBACK_LEAGUES: &[&str] =
    &["Conquerors of Wraeclast", "HC Conquerors of Wraeclast", "Standard", "Hardcore"];

pub fn parse_leagues(v: &Value) -> Vec<String> {
    v["result"].as_array().map(|a| a.iter().take(64)
        .filter_map(|l| l["id"].as_str()
            .map(|id| id.chars().take(128).collect()))
        .collect()).unwrap_or_default()
}

static LEAGUES_CACHE: std::sync::Mutex<Option<(u64, Vec<String>)>> =
    std::sync::Mutex::new(None);
static LEAGUES_FLIGHT: std::sync::Mutex<()> = std::sync::Mutex::new(());
static LEAGUES_FAILURE_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub fn fetch_leagues() -> Result<Vec<String>, String> {
    // Cached for an hour, single-flight, short negative cache:
    // leagues change per league, not per price check, and data
    // calls spend rate budget too.
    let cached = |cache: &Option<(u64, Vec<String>)>| {
        cache.as_ref().and_then(|(at_ms, leagues)| {
            (crate::ratelimit::now_ms().saturating_sub(*at_ms)
                < 3600 * 1000).then(|| leagues.clone())
        })
    };
    if let Ok(cache) = LEAGUES_CACHE.lock() {
        if let Some(leagues) = cached(&cache) { return Ok(leagues); }
    }
    let _flight = LEAGUES_FLIGHT.lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Ok(cache) = LEAGUES_CACHE.lock() {
        if let Some(leagues) = cached(&cache) { return Ok(leagues); }
    }
    let failed_at = LEAGUES_FAILURE_MS.load(
        std::sync::atomic::Ordering::SeqCst);
    if failed_at > 0 && crate::ratelimit::now_ms()
        .saturating_sub(failed_at) < 60 * 1000 {
        return Err("leagues recently failed, negative cache".into());
    }
    let fetched = trade_get_json(
        &format!("{TRADE_BASE}/api/trade2/data/leagues"))
        .map_err(|e| e.to_string())
        .and_then(|TradeResponse { status, body: v, .. }| {
            if status != 200 {
                return Err(format!("leagues http {status}"));
            }
            let leagues = parse_leagues(&v);
            if leagues.is_empty() {
                Err("empty league list".into())
            } else { Ok(leagues) }
        });
    match fetched {
        Ok(leagues) => {
            if let Ok(mut cache) = LEAGUES_CACHE.lock() {
                *cache = Some((crate::ratelimit::now_ms(), leagues.clone()));
            }
            Ok(leagues)
        }
        Err(e) => {
            LEAGUES_FAILURE_MS.store(crate::ratelimit::now_ms(),
                std::sync::atomic::Ordering::SeqCst);
            Err(e)
        }
    }
}

/// Live leagues when reachable, else the cached list, else the built-in
/// fallback. Returns (leagues, came_from_live_call).
pub fn leagues_with_fallback(cached: &[String]) -> (Vec<String>, bool) {
    match fetch_leagues() {
        Ok(l) => (l, true),
        Err(_) if !cached.is_empty() => (cached.iter().take(64).cloned().collect(), false),
        Err(_) => (FALLBACK_LEAGUES.iter().map(|s| s.to_string()).collect(), false),
    }
}


/// Trade error kinds the UI must distinguish: a 429 stops everything
/// (no relax, no retry) and shows the wait; other HTTP errors show
/// trade unavailable. Never silently relax on a failed fetch.
#[derive(Debug, Clone, PartialEq)]
pub enum TradeError {
    RateLimited { retry_after_secs: u64 },
    Http { status: u16, detail: String },
    Network(String),
    /// Generation replaced by a newer Ctrl+D: stop spending
    /// GGG requests on a result nobody will see.
    Cancelled,
}
impl std::fmt::Display for TradeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TradeError::RateLimited { retry_after_secs } =>
                write!(f, "rate limited, retry in {retry_after_secs}s"),
            TradeError::Http { status, detail } => write!(f, "trade http {status}: {detail}"),
            TradeError::Network(e) => write!(f, "{e}"),
            TradeError::Cancelled => write!(f, "search cancelled, newer item"),
        }
    }
}
impl TradeError {
    /// Exact UI line per failure kind (Leonardo v0.1.39: app said
    /// Trade unavailable while the browser trade worked). 429 is
    /// the GGG limit on this connection/IP bucket, 403 is a block
    /// page, 400 is our query rejected, network is unreachable.
    /// Never one generic unavailable for all four.
    pub fn user_message(&self) -> String {
        match self {
            TradeError::RateLimited { retry_after_secs } if *retry_after_secs > 0 =>
                format!("GGG rate limit on this connection. Try Ctrl+D again in {retry_after_secs}s. No price invented."),
            TradeError::RateLimited { .. } =>
                "GGG rate limit on this connection. Try Ctrl+D again in a few seconds. No price invented.".into(),
            TradeError::Http { status: 403, .. } =>
                "Trade blocked this request (403). Try Ctrl+D again in a few seconds. No price invented.".into(),
            TradeError::Http { status: 400, detail } =>
                format!("Trade rejected this search (400): {detail}. No price invented."),
            TradeError::Http { status, .. } =>
                format!("Trade error (HTTP {status}). Try Ctrl+D again in a few seconds. No price invented."),
            TradeError::Network(_) =>
                "Could not reach the trade site. Try Ctrl+D again in a few seconds. No price invented.".into(),
            TradeError::Cancelled =>
                "Search replaced by a newer item.".into(),
        }
    }
    pub fn is_rate_limited(&self) -> bool { matches!(self, TradeError::RateLimited { .. }) }
    pub fn retry_after_secs(&self) -> u64 {
        match self { TradeError::RateLimited { retry_after_secs } => *retry_after_secs, _ => 0 }
    }
}

/// Official PoE2 endpoints, as EE2 uses them. The realm segment is
/// mandatory: POST /api/trade2/search/poe2/{league} (without /poe2/
/// the league is misread and results are generic, total in the
/// thousands) and GET /api/trade2/fetch/{ids}?query={id}&realm=poe2
/// with at most 10 ids per call (20 ids or missing realm = HTTP 400,
/// exactly Leonardo's v0.1.7 log).
pub fn search_url(league: &str) -> String {
    format!("{TRADE_BASE}/api/trade2/search/poe2/{}", urlencode(league))
}
pub fn exchange_url(league: &str) -> String {
    format!("{TRADE_BASE}/api/trade2/exchange/poe2/{}", urlencode(league))
}
pub const FETCH_MAX_IDS: usize = 10;
/// EE2 exactly: fetch the first 10 only. Fetching 20 in two
/// chunks spent an extra request and triggered 429
/// Retry-After 600 in Leonardo live log (v0.1.25).
pub const FETCH_SAMPLE_IDS: usize = 20;
pub fn fetch_url(ids: &[String], query_id: &str) -> String {
    let ids = &ids[..ids.len().min(FETCH_MAX_IDS)];
    format!("{TRADE_BASE}/api/trade2/fetch/{}?query={}&realm=poe2", ids.join(","), query_id)
}

/// Currency/stackable items price through the bulk exchange by
/// currency id, never as search type "Stackable Currency".
pub fn currency_id_for_name(name: &str) -> Option<String> {
    let slug = name.trim().to_lowercase().replace(char::from(39), "")
        .split_whitespace().collect::<Vec<_>>().join("-");
    // Trade currency ids are the slug for orbs/essences/runes etc.
    // (greater-regal-orb, divine-orb is "divine" though).
    if let Some(rest) = slug.strip_prefix("thaumaturgic-flux-") {
        let level = rest.trim_matches(|c: char| !c.is_ascii_digit());
        if !level.is_empty() {
            return Some(format!("thaumaturgic-flux-{level}"));
        }
    }
    Some(match slug.as_str() {
        "divine-orb" => "divine".into(),
        "exalted-orb" => "exalted".into(),
        "chaos-orb" => "chaos".into(),
        "mirror-of-kalandra" => "mirror".into(),
        "vaal-orb" => "vaal".into(),
        "regal-orb" => "regal".into(),
        "orb-of-augmentation" => "aug".into(),
        "orb-of-alchemy" => "alch".into(),
        "orb-of-annulment" => "annul".into(),
        "orb-of-transmutation" => "transmute".into(),
        "jewellers-orb" => "jewellers".into(),
        "orb-of-fusing" => "fusing".into(),
        "orb-of-chance" => "chance".into(),
        "" => return None,
        _ => slug,
    })
}
pub fn is_wombgift(item: &Item) -> bool {
    item.item_class.trim() == "Wombgifts"
        || item.name.trim().ends_with("Wombgift")
        || item.base.trim().ends_with("Wombgift")
}
/// Uncut gem exchange id with level: uncut-spirit-gem-19,
/// uncut-skill-gem-20, uncut-support-gem-5. Price rides on
/// the level, so a level-less generic id never prices it.
/// Level comes from the Gem Level property/line, never from
/// Requires Level or item level.
pub fn uncut_gem_id(item: &Item) -> Option<String> {
    let label = format!("{} {}", item.name, item.base).to_lowercase();
    let kind = ["spirit", "skill", "support"].iter()
        .find(|k| label.contains(&format!("uncut {k} gem")))?;
    let level = item.gem_level.filter(|v| *v > 0)
        .map(|v| v as u32)
        .or_else(|| item.properties.iter()
        .find(|p| p.name.eq_ignore_ascii_case("Gem Level"))
        .map(|p| p.value as u32)
        .or_else(|| item.raw_text.lines().find_map(|l| {
            let rest = l.trim().strip_prefix("Gem Level:")?;
            rest.trim().parse::<u32>().ok()
        }))
        .or_else(|| {
            let pos = label.find("level")?;
            label[pos + 5..].chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>().parse::<u32>().ok()
        }))?;
    if !(1..=20).contains(&level) { return None; }
    Some(format!("uncut-{kind}-gem-{level}"))
}
/// Exchange id for any stackable item, uncut level included.
pub fn currency_id_for_item(item: &Item) -> Option<String> {
    uncut_gem_id(item).or_else(|| currency_id_for_name(&item.name))
}
/// Identified skill/support/meta gem: EE2 currency-like gem
/// page, exact type instant listings plus the Currency
/// Exchange price for lineage supports. Never bulk exchange
/// listings and never gear modifier rows.
pub fn is_gem_item(item: &Item) -> bool { item.is_gem() }
/// poe.ninja LineageSupportGems exchange id is the name slug:
/// lundaras-gale, rakiatas-flow, garukhans-resolve,
/// ataluis-bloodletting.
pub fn gem_exchange_id(item: &Item) -> Option<String> {
    if !item.is_gem() { return None; }
    currency_id_for_name(&item.name)
}
pub fn is_currency_item(item: &Item) -> bool {
    // Uncut spirit/skill/support gems price by level through
    // exchange + poe.ninja UncutGems, never a level-mixed
    // category search.
    if uncut_gem_id(item).is_some()
        || item.item_class.eq_ignore_ascii_case("Uncut Gems") { return true; }
    // Wombgift clipboard rarity is Currency, but EE2 prices it
    // as an item: exact name + ilvl instant listings, never bulk
    // exchange (Leonardo Lavish ilvl80: 8845+, 2 Chaos listings).
    if is_wombgift(item) { return false; }
    // Djinn Barya rarity is Currency, but no generic
    // djinn-barya exchange id or poe.ninja row exists:
    // Area Level variant prices on instant listings.
    if item.is_djinn_barya() { return false; }
    // Every stackable: currency, forgemarks/bloodvials (Sanguine
    // Iron, Auric Gold), essences, runes/augments, omens, catalysts,
    // fragments. All resolve through exchange + poe.ninja, never
    // gear search, never stuck checking (Leonardo v0.1.38).
    item.base == "Stackable Currency"
        || item.rarity.eq_ignore_ascii_case("Currency")
        || crate::parser::is_exchange_item_class(&item.item_class)
        || item.raw_text.contains("Item Class: Stackable Currency")
        || item.raw_text.contains("Item Class: Augments")
}
pub fn exchange_body(currency_id: &str) -> Value {
    exchange_bodies(&[currency_id.to_string()]).into_iter().next().unwrap()
}

/// Exchange queries split by denomination (Leonardo Medved's
/// Saga still 85, live 2026-12-25): sort have-asc is by raw
/// amount, so one mixed query returns a 100-row page full of
/// 1-Divine, 1-Chaos and 1-Exalted denomination offers and the
/// real 5-Chaos x20 cluster never enters the page, leaving
/// stale poe.ninja in charge. Chaos+Exalted in one query lets
/// the real cluster in; Divine alone prices expensive rows.
pub fn exchange_bodies(currency_ids: &[String]) -> Vec<Value> {
    exchange_bodies_for(currency_ids, true, true)
}

/// Denomination queries, Divine page optional: a row the
/// shared page starved usually trades in Chaos (Master
/// Workrune 10 Chaos), so its rescue query skips the Divine
/// page unless the reference says it is Divine-priced. Fewer
/// POSTs per scan means fewer 429s, and a 429 is exactly what
/// left stale poe.ninja in charge (152 Exalted flake).
pub fn exchange_bodies_for(currency_ids: &[String], chaos: bool,
    divine: bool) -> Vec<Value> {
    exchange_bodies_min(currency_ids, chaos, divine, None)
}

/// Same denomination pages with an optional minimum stock
/// (the stack-size filter, off by default): the exchange
/// query carries it as "minimum", so the server only returns
/// sellers holding at least the player's stack.
pub fn exchange_bodies_min(currency_ids: &[String], chaos: bool,
    divine: bool, minimum: Option<u32>) -> Vec<Value> {
    let mut sets: Vec<&[&str]> = Vec::new();
    if chaos { sets.push(&["chaos", "exalted"]); }
    if divine { sets.push(&["divine"]); }
    sets.iter().map(|have| {
        let mut query = json!({
            "status": { "option": "online" },
            "have": have, "want": currency_ids });
        if let Some(min) = minimum.filter(|m| *m > 0) {
            query["minimum"] = json!(min);
        }
        json!({ "query": query,
            "sort": { "have": "asc" }, "engine": "new" })
    }).collect()
}

/// Ordered exchange pages for one currency check (Leonardo
/// 2026-12-27, currency proposal items 2 and 3): never pay
/// in the checked currency itself, primary page follows the
/// reference magnitude, and the second page exists only as
/// a rescue the caller runs when the primary formed no
/// cluster and the rescue denomination can plausibly price
/// it. Cheap item with a reference (Preserved Jawbone) gets
/// one page total. Divine Orb gets one page, paying Chaos
/// and Exalted, never Divine for Divine.
pub fn exchange_plan(id: &str, reference: Option<f64>,
    minimum: Option<u32>) -> Vec<Value> {
    let body = |have: &[&str]| {
        let mut query = json!({
            "status": { "option": "online" },
            "have": have, "want": [id] });
        if let Some(min) = minimum.filter(|m| *m > 0) {
            query["minimum"] = json!(min);
        }
        json!({ "query": query,
            "sort": { "have": "asc" }, "engine": "new" })
    };
    let cheap: Vec<&str> = ["chaos", "exalted"].into_iter()
        .filter(|c| *c != id).collect();
    let expensive = reference.is_some_and(|r| r >= 0.8);
    if id == "divine" {
        return vec![body(&cheap)];
    }
    if expensive {
        return vec![body(&["divine"]), body(&cheap)];
    }
    match reference {
        // Known cheap: the Divine page cannot price it and
        // only spends rate limit.
        Some(_) => vec![body(&cheap)],
        // Unknown magnitude: cheap page first, Divine rescue
        // only when nothing priced it.
        None => vec![body(&cheap), body(&["divine"])],
    }
}

/// Whole lots a bulk listing can actually fulfill.
pub fn fulfillable_lots(stock: f64, lot: f64) -> u64 {
    if stock <= 0.0 || lot <= 0.0 { return 0; }
    (stock / lot).floor() as u64
}

/// Units the player holds, from the clipboard Stack Size
/// line ("Stack Size: 37/40" reads 37). None when absent.
pub fn item_stack_have(item: &Item) -> Option<u32> {
    item.raw_text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("Stack Size:")?;
        rest.trim().split('/').next()?.trim().parse::<u32>().ok()
    }).filter(|n| *n > 0)
}

/// One exchange query for several stackables at once. The
/// Expedition pillar fallback prices every unpriced reward
/// (alloys poe.ninja does not carry) in a single POST instead
/// of one request per row, which would invite a 429.
pub fn exchange_body_multi(currency_ids: &[String]) -> Value {
    exchange_bodies(currency_ids).into_iter().next().unwrap()
}

/// Cheapest substantial offer cluster inside the sanity band
/// around the poe.ninja reference. Bulk listings are full of
/// minimum-denomination bait (Medved's Saga: ten 1-Chaos offers,
/// then twenty real 5-Chaos offers, in-game 66 Exalted while
/// poe.ninja read 85, Leonardo 2026-12-25). Third-cheapest
/// picked the bait, the sanity band rejected it, and stale
/// poe.ninja stayed. A cluster needs 5+ offers at one price
/// (within 3%) to override; without one, None and poe.ninja
/// stays. No reference (alloys) keeps third-cheapest fallback.
/// Index of the winning substantial cluster in price-sorted
/// (price, stock) offers. Cheapest cluster of 5+ normally wins,
/// but a thin cluster just under the real market flips scan to
/// scan as sellers come and go (Master Workrune 2026-12-25:
/// 9 Chaos x4-5 sellers vs the real 10 Chaos x26, app read 9,
/// then nothing, then stale poe.ninja 152). A nearby cluster
/// (within 25%) with at least 1.5x the depth, depth being
/// stock capped per seller so one whale cannot fake a market,
/// is the modal market price and wins. Far or shallow
/// challengers never move the price.
fn winning_cluster(offers: &[(f64, f64)]) -> Option<usize> {
    let mut clusters: Vec<(usize, f64, f64)> = Vec::new(); // start, price, depth
    let mut i = 0;
    while i < offers.len() {
        let start = offers[i].0;
        let mut j = i;
        let mut depth = 0.0;
        while j < offers.len() && offers[j].0 <= start * 1.03 {
            depth += offers[j].1.min(10.0);
            j += 1;
        }
        // Omen of Dextral Crystallisation 2026-12-25: game
        // 5 Chaos, app 10. Only 3 offers sat at 5 Chaos but
        // their stock was 1+1+9, a real fulfillable market,
        // while the first 5-offer cluster was 10 Chaos.
        // Depth qualifies a cluster too: 3+ sellers with
        // capped depth 10+ is substantial, one whale is not.
        if j - i >= 5 || (j - i >= 3 && depth >= 10.0) {
            clusters.push((i, start, depth));
        }
        i = j;
    }
    let &(first_idx, first_price, first_depth) = clusters.first()?;
    let mut best = (first_idx, first_depth);
    for &(idx, price, depth) in &clusters[1..] {
        if price <= first_price * 1.25 && depth >= first_depth * 1.5
            && depth > best.1 {
            best = (idx, depth);
        }
    }
    Some(best.0)
}

/// Cluster pick keeping the market denomination: offers are
/// (divine per unit, stock units, amount, currency). Display
/// follows the denomination the cluster trades in (Leonardo
/// 2026-12-25: Divine-priced reads Divine, Chaos reads Chaos).
pub fn pick_cluster_offer(mut offers: Vec<(f64, f64, f64, String)>,
    reference: Option<f64>) -> Option<MarketPrice> {
    offers.retain(|(price, stock, amt, _)| *price > 0.0 && *stock >= 1.0 && *amt > 0.0);
    if let Some(base) = reference.filter(|b| *b > 0.0) {
        offers.retain(|(price, ..)| *price >= 0.5 * base && *price <= 2.0 * base);
    }
    offers.sort_by(|a, b| a.0.partial_cmp(&b.0)
        .unwrap_or(std::cmp::Ordering::Equal));
    let pairs: Vec<(f64, f64)> = offers.iter().map(|o| (o.0, o.1)).collect();
    if let Some(idx) = winning_cluster(&pairs) {
        let o = &offers[idx];
        return Some(MarketPrice { divine: o.0, amount: o.2,
            currency: canonical_currency_id(&o.3) });
    }
    if let Some(base) = reference.filter(|b| *b > 0.0) {
        let near: Vec<&(f64, f64, f64, String)> = offers.iter()
            .filter(|o| o.0 >= 0.75 * base && o.0 <= 1.25 * base)
            .collect();
        if (2..=4).contains(&near.len()) {
            let o = near[1];
            return Some(MarketPrice { divine: o.0, amount: o.2,
                currency: canonical_currency_id(&o.3) });
        }
        return None;
    }
    while offers.len() >= 3 && offers[0].0 < 0.35 * offers[2].0 {
        offers.remove(0);
    }
    offers.get(2).or_else(|| offers.first()).map(|o| MarketPrice {
        divine: o.0, amount: o.2, currency: canonical_currency_id(&o.3) })
}

/// Live unit prices from a multi-want exchange response:
/// item id -> Divine per unit. Same bait rule as currency
/// fallback, isolated cheap offers drop, third cheapest exact
/// per-unit offer prices the row, never the single cheapest.
pub fn parse_exchange_unit_prices(v: &Value, divine_in_exalted: f64,
    chaos_per_divine: f64, rates: &CurrencyRates)
    -> std::collections::HashMap<String, MarketPrice> {
    // No Value clone: the multi parse borrows rows.
    parse_exchange_unit_prices_multi(std::slice::from_ref(v),
        divine_in_exalted, chaos_per_divine, rates)
}

/// Offers from the split denomination queries merged before
/// cluster picking, so the 5-Chaos cluster and Divine offers
/// compete in one sample.
pub fn parse_exchange_unit_prices_multi(vs: &[Value],
    divine_in_exalted: f64, chaos_per_divine: f64,
    rates: &CurrencyRates) -> std::collections::HashMap<String, MarketPrice> {
    let mut by_id: std::collections::HashMap<String,
        Vec<(f64, f64, f64, String, String)>> =
        std::collections::HashMap::new();
    let rows: Vec<&Value> = vs.iter().flat_map(|v| match &v["result"] {
        Value::Object(map) => map.values().collect::<Vec<_>>(),
        Value::Array(a) => a.iter().collect(),
        _ => vec![],
    }).collect();
    for r in rows {
        // An announcement with more than one offer can carry
        // another pair entirely; both reference tools drop
        // it, and reading every offer double-counted sellers
        // in the cluster (currency proposal item 4).
        let offers = r["listing"]["offers"].as_array();
        if offers.map(|a| a.len()).unwrap_or(0) != 1 { continue; }
        for offer in offers
            .map(|a| a.as_slice()).unwrap_or(&[]) {
            let item_id = offer["item"]["currency"].as_str().unwrap_or("");
            let ex_amt = offer["exchange"]["amount"].as_f64().unwrap_or(0.0);
            let ex_cur = offer["exchange"]["currency"].as_str().unwrap_or("");
            let item_amt = offer["item"]["amount"].as_f64().unwrap_or(1.0).max(1.0);
            // In-game exchange ratio only counts orders that can
            // actually fulfill: stock must cover the offer size.
            let stock = offer["item"]["stock"].as_f64().unwrap_or(item_amt);
            if item_id.is_empty() || ex_amt <= 0.0 || stock < item_amt { continue; }
            if let Some(per) = currency_price_divine(ex_cur, ex_amt / item_amt,
                divine_in_exalted, chaos_per_divine, rates)
                .filter(|p| *p > 0.0) {
                by_id.entry(item_id.to_string()).or_default()
                    .push((per, stock / item_amt, ex_amt / item_amt,
                        ex_cur.to_string(),
                        r["listing"]["account"]["name"].as_str()
                            .unwrap_or("").to_string()));
            }
        }
    }
    let mut out = std::collections::HashMap::new();
    for (id, mut offers) in by_id {
        // One vote per seller, cheapest offer: one account
        // cannot manufacture a substantial cluster.
        offers.sort_by(|a, b| a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal));
        let mut seen = std::collections::HashSet::new();
        offers.retain(|o| o.4.is_empty() || seen.insert(o.4.clone()));
        let offers: Vec<(f64, f64, f64, String)> = offers.into_iter()
            .map(|o| (o.0, o.1, o.2, o.3)).collect();
        if let Some(pick) = pick_cluster_offer(offers, rates.get(&id).copied()) {
            out.insert(id, pick);
        }
    }
    out
}

/// Divine denomination page only when a row can actually
/// trade near a Divine or has no reference to rule it out.
pub fn needs_divine_page(ids: &[String], rates: &CurrencyRates) -> bool {
    ids.iter().any(|id| match rates.get(id) {
        Some(r) if *r > 0.0 => *r >= 0.8,
        _ => true,
    })
}
/// Fetch live exchange unit prices for pillar rows. Multi-want
/// split-denomination queries first (fast common case, 2 POSTs
/// total). Master Workrune 2026-12-25: app read poe.ninja 152
/// Exalted while the game exchange read 133, because the
/// multi-want 100-row page shared with the other pillar rows
/// crowded out its real 10-Chaos x25 cluster and stale ninja
/// stayed. Ids still unpriced after the multi page get their
/// own split queries, sequential, stopping on 429, so speed
/// only pays for rows the shared page actually starved.
pub fn fetch_exchange_unit_prices(league: &str, ids: &[String],
    divine_in_exalted: f64, rates: &CurrencyRates)
    -> std::collections::HashMap<String, MarketPrice> {
    fetch_exchange_unit_prices_kind(league, ids, divine_in_exalted,
        rates, crate::ratelimit::RequestKind::Exchange, "exchange")
}
fn fetch_exchange_unit_prices_kind(league: &str, ids: &[String],
    divine_in_exalted: f64, rates: &CurrencyRates,
    kind: crate::ratelimit::RequestKind, label: &str)
    -> std::collections::HashMap<String, MarketPrice> {
    if ids.is_empty() { return std::collections::HashMap::new(); }
    let chaos_per_divine = rates.get("chaos").copied()
        .filter(|r| *r > 0.0).map(|r| 1.0 / r).unwrap_or(0.0);
    let started = std::time::Instant::now();
    crate::log::log(&format!(
        "expedition exchange fallback ids={ids:?} league={league}"));
    // Denomination queries in parallel: Verisium scan speed is
    // the slowest POST, never the sum (fluid, Leonardo).
    let fetch_bodies = |want: &[String], chaos: bool, divine: bool| -> (Vec<Value>, bool) {
        let url = exchange_url(league);
        let results: Vec<_> = std::thread::scope(|scope| {
            exchange_bodies_for(want, chaos, divine).into_iter().map(|body| {
                let url = &url;
                scope.spawn(move || trade_post_json_kind(url, &body, kind, label))
            }).collect::<Vec<_>>().into_iter()
                .map(|h| h.join().unwrap_or_else(|_| Err(TradeError::Network("exchange thread".into()))))
                .collect()
        });
        let mut bodies = Vec::new();
        let mut limited = false;
        for result in results {
            match result {
                Ok(TradeResponse { status, body: v, .. })
                    if (200..300).contains(&status) => bodies.push(v),
                Ok(TradeResponse { status, body: v, .. }) => {
                    crate::log::log(&format!(
                        "expedition exchange fallback http={status} body={}",
                        snippet(&v)));
                    if status == 429 { limited = true; }
                }
                Err(e) => crate::log::log(&format!(
                    "expedition exchange fallback failed {e:?}")),
            }
        }
        (bodies, limited)
    };
    // Skip the Divine page when every row has a sub-Divine
    // reference: it cannot price them, and the extra POST is
    // pure latency plus 429 risk under Alt+E spam (Leonardo:
    // price query still slow, spam falls to poe.ninja).
    let divine_page = needs_divine_page(ids, rates);
    let (bodies, mut rate_limited) = fetch_bodies(ids, true, divine_page);
    let mut prices = parse_exchange_unit_prices_multi(&bodies,
        divine_in_exalted, chaos_per_divine, rates);
    drop(bodies);
    if !rate_limited {
        let missing: Vec<String> = ids.iter()
            .filter(|id| !prices.contains_key(*id)).cloned().collect();
        for id in &missing {
            // Chaos/Exalted page first; the Divine page only
            // when the reference prices this row near or above
            // a Divine, or nothing priced it and no reference
            // exists to rule Divine out.
            let reference = rates.get(id).copied().filter(|r| *r > 0.0);
            let (single, limited) = fetch_bodies(
                std::slice::from_ref(id), true, reference.is_some_and(|r| r >= 0.8));
            rate_limited = limited;
            let mut got = parse_exchange_unit_prices_multi(&single,
                divine_in_exalted, chaos_per_divine, rates);
            if !rate_limited && !got.contains_key(id) && reference.is_none() {
                let (divine_page, limited) = fetch_bodies(
                    std::slice::from_ref(id), false, true);
                rate_limited = limited;
                got.extend(parse_exchange_unit_prices_multi(&divine_page,
                    divine_in_exalted, chaos_per_divine, rates));
            }
            if let Some(price) = got.get(id) {
                prices.insert(id.clone(), price.clone());
            }
            if rate_limited { break; }
        }
    }
    crate::log::log(&format!(
        "expedition exchange fallback priced={prices:?} ms={}",
        started.elapsed().as_millis()));
    prices
}

/// Exact-name instant trade body for a Verisium gem item
/// (Kalguuran skill/support, lineage support). Gems are items,
/// not currency: bulk exchange ids do not exist for them.
pub fn gem_search_body(name: &str, category: &str) -> Value {
    json!({ "query": {
        "status": { "option": "securable" },
        "type": name,
        "stats": [{ "type": "and", "filters": [] }],
        "filters": {
            "type_filters": { "filters": {
                "category": { "option": category } } },
            "misc_filters": { "filters": {
                "corrupted": { "option": "false" },
                "mirrored": { "option": "false" },
                "sanctified": { "option": "false" } } } } },
        "sort": { "price": "asc" } })
}

/// Unit price from instant gem listings: exact level only when
/// the pillar showed one, isolated bait dropped, third cheapest
/// prices the row like the exchange fallback. Pure, tested.
pub fn pick_gem_price(listings: &[Listing], level: Option<u32>) -> Option<MarketPrice> {
    let mut prices: Vec<&Listing> = listings.iter()
        .filter(|l| l.price_divine > 0.0 && l.instant_buyout)
        .filter(|l| match level {
            None => true,
            Some(want) => l.item.properties.iter().any(|prop| {
                let p = prop.to_lowercase();
                p.contains(&format!("level: {want}"))
                    || p.contains(&format!("level {want} "))
                    || p.ends_with(&format!("level {want}"))
            }),
        })
        .collect();
    prices.sort_by(|a, b| a.price_divine.partial_cmp(&b.price_divine)
        .unwrap_or(std::cmp::Ordering::Equal));
    while prices.len() >= 3 && prices[0].price_divine < 0.35 * prices[2].price_divine {
        prices.remove(0);
    }
    prices.get(2).or_else(|| prices.first()).map(|l| MarketPrice {
        divine: l.price_divine, amount: l.amount,
        currency: canonical_currency_id(&l.currency) })
}

/// Live instant prices for unpriced Verisium gem rows: one
/// exact-name search per gem, sequential, no retry loop.
pub fn fetch_gem_unit_prices(league: &str,
    gems: &[(String, String, String, Option<u32>)],
    divine_in_exalted: f64, rates: &CurrencyRates)
    -> std::collections::HashMap<String, MarketPrice> {
    let chaos_per_divine = rates.get("chaos").copied()
        .filter(|r| *r > 0.0).map(|r| 1.0 / r).unwrap_or(0.0);
    let mut out = std::collections::HashMap::new();
    for (id, name, category, level) in gems {
        let base_name = name.split(" (Level").next().unwrap_or(name);
        let body = gem_search_body(base_name, category);
        match search_and_fetch(league, &body, divine_in_exalted,
                               chaos_per_divine, rates) {
            Ok((_, total, listings)) => {
                let price = pick_gem_price(&listings, *level);
                crate::log::log(&format!(
                    "expedition gem price name={base_name} level={level:?} total={total} listings={} price={price:?}",
                    listings.len()));
                if let Some(p) = price { out.insert(id.clone(), p); }
            }
            Err(e) => crate::log::log(&format!(
                "expedition gem price failed name={base_name} {e:?}")),
        }
    }
    out
}

fn snippet(v: &Value) -> String {
    let t = v.to_string();
    t.chars().take(300).collect()
}

/// Parse a recorded/live fetch response into listings. Pure, fixture
/// tested. Unknown currencies are skipped and counted, never priced
/// with a guessed conversion.
pub type CurrencyRates = std::collections::HashMap<String, f64>; // divine per unit
/// Canonical trade currency id. Fetch ids are divine/chaos/
/// exalted, never divine-orb/chaos-orb: aliasing here stops a
/// 50 Chaos listing ever reading as 50 Divine (audit v0.1.29).
pub fn canonical_currency_id(currency: &str) -> String {
    match currency.trim().to_lowercase().as_str() {
        "divine-orb" => "divine".into(),
        "chaos-orb" => "chaos".into(),
        "exalted-orb" => "exalted".into(),
        "mirror-of-kalandra" => "mirror".into(),
        other => other.to_string(),
    }
}
pub fn currency_price_divine(currency: &str, amount: f64, divine_in_exalted: f64,
                             chaos_per_divine: f64, rates: &CurrencyRates) -> Option<f64> {
    match canonical_currency_id(currency).as_str() {
        "divine" => Some(amount),
        "exalted" if divine_in_exalted > 0.0 => Some(amount / divine_in_exalted),
        "chaos" if chaos_per_divine > 0.0 => Some(amount / chaos_per_divine),
        other => rates.get(other).filter(|r| **r > 0.0).map(|r| amount * r),
    }
}

/// Strip trade markup like <<set:MS>><<set:M>><<set:S>> from names
/// and modifier lines.
pub fn strip_trade_markup(text: &str) -> String {
    // <<set:S>> tags plus [Quality], [Chaos] and
    // [ItemRarity|Rarity of Items] keyword markup (screenshot leak).
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let next = [rest.find("<<"), rest.find('[')].into_iter().flatten().min();
        let Some(start) = next else { out.push_str(rest); break };
        out.push_str(&rest[..start]);
        if rest[start..].starts_with("<<") {
            match rest[start..].find(">>") {
                Some(end) => rest = &rest[start + end + 2..],
                None => break,
            }
        } else {
            match rest[start..].find(']') {
                Some(end) => {
                    let inner = &rest[start + 1..start + end];
                    out.push_str(inner.rsplit('|').next().unwrap_or(inner));
                    rest = &rest[start + end + 1..];
                }
                None => { out.push_str(&rest[start..]); break; }
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Modifier array from a fetch item: array of strings in the live
/// API, objects with name/text/description tolerated.
fn parse_mod_array(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|entry| {
        let raw = entry.as_str()
            .or_else(|| entry["name"].as_str())
            .or_else(|| entry["text"].as_str())
            .or_else(|| entry["description"].as_str())?;
        let clean = strip_trade_markup(raw);
        if clean.is_empty() { None } else { Some(clean) }
    }).collect()).unwrap_or_default()
}
/// properties / requirements arrays: [{name, values: [[value, type]]}]
/// rendered "Name: value", plain strings tolerated.
fn parse_named_values(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|entry| {
        if let Some(text) = entry.as_str() {
            let clean = strip_trade_markup(text);
            return if clean.is_empty() { None } else { Some(clean) };
        }
        let name = strip_trade_markup(entry["name"].as_str().unwrap_or(""));
        if name.is_empty() { return None; }
        let values: Vec<String> = entry["values"].as_array()
            .map(|vals| vals.iter().filter_map(|pair| {
                pair.as_array().and_then(|p| p.first())
                    .and_then(|v| v.as_str().map(String::from)
                        .or_else(|| v.as_f64().map(|n| format!("{n}"))))
            }).collect()).unwrap_or_default();
        if values.is_empty() { Some(name) }
        else { Some(format!("{name}: {}", values.join(", "))) }
    }).collect()).unwrap_or_default()
}
/// Full listing item from a fetch result item object. Every field
/// the eye hover compare panel needs; missing fields stay empty,
/// never invented.
pub fn parse_listing_item(item: &Value) -> ListingItem {
    let mut grants = parse_mod_array(&item["grants"]);
    // Granted skill also rides in properties or explicit lines on
    // some items; surface it once, in grants, not as a modifier.
    let mut explicit = parse_mod_array(&item["explicitMods"]);
    explicit.retain(|line| {
        if line.to_lowercase().starts_with("grants skill") {
            grants.push(line.clone()); false
        } else { true }
    });
    let properties = parse_named_values(&item["properties"]);
    for prop in &properties {
        if prop.to_lowercase().starts_with("grants skill") && !grants.contains(prop) {
            grants.push(prop.clone());
        }
    }
    // socketedItems can carry the granted skill (Sigil of Power):
    // it is a skill with icon, never a rune socket (v0.1.42).
    let mut socketed: Vec<String> = Vec::new();
    let mut socketed_icons: Vec<(String, String)> = Vec::new();
    let mut skill_socketed = 0u32;
    if let Some(a) = item["socketedItems"].as_array() {
        for si in a {
            let n = strip_trade_markup(si["name"].as_str().unwrap_or(""));
            let t = strip_trade_markup(si["typeLine"].as_str()
                .or_else(|| si["baseType"].as_str()).unwrap_or(""));
            let v = if !n.is_empty() { n } else { t };
            if v.is_empty() { continue; }
            if crate::skills::is_granted_skill_name(&v) {
                skill_socketed += 1;
                let bare = crate::skills::granted_skill_name_from_line(&v)
                    .unwrap_or_else(|| v.clone());
                let line = if v.to_lowercase().starts_with("level ") {
                    format!("Grants Skill: {v}")
                } else { format!("Grants Skill: {bare}") };
                if !grants.iter().any(|g| g.contains(&bare)) { grants.push(line); }
            } else {
                let icon = si["icon"].as_str().unwrap_or("").trim();
                if !icon.is_empty() {
                    socketed_icons.push((
                        crate::socketables::canonical_socketable_name(&v),
                        icon.to_string()));
                }
                socketed.push(v);
            }
        }
    }
    // Rune mods naming a granted skill move to grants too.
    let mut rune_mods = parse_mod_array(&item["runeMods"]);
    rune_mods.retain(|line| {
        if crate::skills::is_granted_skill_name(line)
            || line.to_lowercase().starts_with("grants skill") {
            if !grants.contains(line) { grants.push(line.clone()); }
            false
        } else { true }
    });
    let implicit_mods = parse_mod_array(&item["implicitMods"]);
    // Has N Sockets is physical identity. Exceptional
    // unidentified listings render it Has 3(3-3) Sockets
    // while the Sockets property and sockets array count
    // only 2 because the granted skill rides as a pseudo
    // socket (Leonardo quick view photo 2026-12-28). The
    // largest physical signal wins, skill never counts.
    let has_sockets = implicit_mods.iter()
        .filter_map(|line| crate::parser::socket_count_mod_value(line))
        .max().unwrap_or(0);
    let sockets = properties.iter().find(|p| p.to_lowercase().starts_with("sockets"))
        .and_then(|p| p.split(':').nth(1))
        .map(|v| v.matches('S').count() as u32).filter(|n| *n > 0)
        .or_else(|| item["sockets"].as_array()
            .map(|a| (a.len() as u32).saturating_sub(skill_socketed))
            .filter(|n| *n > 0))
        .unwrap_or(socketed.len() as u32)
        // Chip, circles and Sockets line must agree: a
        // Sockets property under the real rune count (one
        // empty S beside two filled runes) never shrinks it.
        .max(socketed.len() as u32)
        .max(has_sockets);
    let fractured_mods = parse_mod_array(&item["fracturedMods"]);
    let desecrated_mods = parse_mod_array(&item["desecratedMods"]);
    let crafted_mods = parse_mod_array(&item["craftedMods"]);
    let mut enchant_mods = parse_mod_array(&item["enchantMods"]);
    // Bonded lines are their own official array in the
    // current fetch shape and read under Enchant in the
    // quick view, exactly as the reference item shows.
    for line in parse_mod_array(&item["bondedMods"]) {
        if !enchant_mods.contains(&line) { enchant_mods.push(line); }
    }
    let mutated_mods = parse_mod_array(&item["mutatedMods"]);
    // Listing tiers from extended.mods so preview compares tier
    // vs tier both sides. Trade tier strings carry the affix
    // letter, P4 prefix and S2 suffix (v0.1.52 screenshot: every
    // listing tier missing because only a bare number parsed).
    let mut mod_tiers: Vec<(String, u8)> = Vec::new();
    let mut mod_affixes: Vec<(String, String)> = Vec::new();
    let mut mod_ranges: Vec<(String, Vec<(f64, f64)>)> = Vec::new();
    let affix_of = |v: &Value| -> Option<&'static str> {
        match v["tier"].as_str().and_then(|t| t.chars().next()) {
            Some('P') => Some("Prefix"), Some('S') => Some("Suffix"),
            _ => None,
        }
    };
    let ranges_of = |v: &Value| -> Vec<(f64, f64)> {
        v["magnitudes"].as_array().map(|a| a.iter().filter_map(|m| {
            let num = |x: &Value| x.as_f64()
                .or_else(|| x.as_str().and_then(|t| t.parse().ok()));
            Some((num(&m["min"])?, num(&m["max"])?))
        }).collect()).unwrap_or_default()
    };
    let tier_of = |v: &Value| -> Option<u8> {
        v["tier"].as_u64().map(|t| t as u8).filter(|t| *t > 0)
            .or_else(|| v["tier"].as_str().and_then(|t| {
                let digits: String = t.chars()
                    .filter(|c| c.is_ascii_digit()).collect();
                digits.parse::<u8>().ok().filter(|t| *t > 0)
            }))
    };
    let push_tiers = |lines: &[&String], ext: &[Value],
                          out: &mut Vec<(String, u8)>,
                          affixes: &mut Vec<(String, String)>,
                          ranges: &mut Vec<(String, Vec<(f64, f64)>)>| {
        for (line, e) in lines.iter().zip(ext.iter()) {
            if let Some(t) = tier_of(e) { out.push(((*line).clone(), t)); }
            if let Some(a) = affix_of(e) {
                affixes.push(((*line).clone(), a.to_string()));
            }
            let r = ranges_of(e);
            if !r.is_empty() { ranges.push(((*line).clone(), r)); }
        }
    };
    // Real fetch audit 2026-12-24: no extended.mods at all.
    // Tier lives inside each mod object:
    // explicitMods:[{description, domain, hash,
    //   mods:[{name, tier:"P3", level, magnitudes}]}]
    // Extract that first, every family, exact line text.
    for key in ["implicitMods","explicitMods","fracturedMods",
                "desecratedMods","craftedMods","enchantMods","mutatedMods"] {
        if let Some(a) = item[key].as_array() {
            for entry in a {
                let Some(raw) = entry["description"].as_str()
                    .or_else(|| entry["name"].as_str()) else { continue };
                let line = strip_trade_markup(raw);
                if let Some(m) = entry["mods"].as_array()
                    .and_then(|m| m.first()) {
                    if let Some(t) = tier_of(m) {
                        if !mod_tiers.iter().any(|(l, _)| *l == line) {
                            mod_tiers.push((line.clone(), t));
                        }
                    }
                    if let Some(a) = affix_of(m) {
                        if !mod_affixes.iter().any(|(l, _)| *l == line) {
                            mod_affixes.push((line.clone(), a.to_string()));
                        }
                    }
                    let r = ranges_of(m);
                    if !r.is_empty()
                        && !mod_ranges.iter().any(|(l, _)| *l == line) {
                        mod_ranges.push((line.clone(), r));
                    }
                }
            }
        }
    }
    let direct_tiers = !mod_tiers.is_empty();
    if !direct_tiers { if let Some(a) = item["extended"]["mods"]["implicit"].as_array() {
        let lines: Vec<&String> = implicit_mods.iter().collect();
        push_tiers(&lines, a, &mut mod_tiers, &mut mod_affixes, &mut mod_ranges);
    } }
    // Extended explicit sometimes covers every non-implicit family
    // in compare order, fractured and desecrated included, while
    // the lines sit in their own arrays. Length decides the
    // mapping, never zip a longer extended array onto explicit
    // alone and shift every tier after it.
    let compare_lines: Vec<&String> = explicit.iter().chain(&fractured_mods)
        .chain(&desecrated_mods).chain(&crafted_mods).chain(&enchant_mods).collect();
    let ext_explicit = item["extended"]["mods"]["explicit"].as_array();
    let explicit_covers_all = ext_explicit
        .map(|a| a.len() == compare_lines.len() && a.len() != explicit.len())
        .unwrap_or(false);
    if direct_tiers {
        // direct object tiers already exact, extended absent
    } else if explicit_covers_all {
        push_tiers(&compare_lines, ext_explicit.unwrap(), &mut mod_tiers, &mut mod_affixes, &mut mod_ranges);
    } else {
        for (key, lines) in [("explicit", &explicit),
            ("fractured", &fractured_mods), ("desecrated", &desecrated_mods),
            ("crafted", &crafted_mods), ("enchant", &enchant_mods)] {
            if let Some(a) = item["extended"]["mods"][key].as_array() {
                let refs: Vec<&String> = lines.iter().collect();
                push_tiers(&refs, a, &mut mod_tiers, &mut mod_affixes, &mut mod_ranges);
            }
        }
        // No per family tiers at all: fall back to extended
        // explicit over compare order.
        if mod_tiers.iter().all(|(l, _)| implicit_mods.contains(l)) {
            if let Some(a) = ext_explicit {
                push_tiers(&compare_lines, a, &mut mod_tiers, &mut mod_affixes, &mut mod_ranges);
            }
        }
    }
    // Special origin from the official fetch object itself.
    // Current GGG shape removed the old fracturedMods,
    // desecratedMods, craftedMods and mutatedMods arrays:
    // every explicit line rides in explicitMods as an
    // ItemMod whose flags carry fractured, mutated,
    // crafted, veiled, breach, desecrated, forgemark and
    // forgemarked. Reading only the fractured flags left
    // CoW red as the only colored origin in quick view
    // while desecrated, essence, crafted and plain
    // fractured lines all read standard blue violet
    // (Leonardo Behemoth Branch photo 2027-01-01).
    // Domain, hash and the legacy arrays stay as proof
    // for older fetch shapes. Priority mirrors the
    // overlay: Forgemark and Bloodmark, Breach,
    // Desecrated, Essence, Mutated, Fractured, Corrupted,
    // Crafted, Enchant, Rune, Veiled.
    let crafted_candidates: Vec<String> = {
        let mut out = crafted_mods.clone();
        if let Some(a) = item["explicitMods"].as_array() {
            for entry in a {
                let crafted = entry["flags"]["crafted"].as_bool() == Some(true)
                    || entry["domain"].as_str() == Some("crafted")
                    || entry["hash"].as_str().unwrap_or("")
                        .contains("stat.crafted.");
                if !crafted { continue; }
                if let Some(raw) = entry["description"].as_str()
                    .or_else(|| entry["name"].as_str()) {
                    out.push(strip_trade_markup(raw));
                }
            }
        }
        out
    };
    let mut origin_entries: Vec<(String, Vec<&'static str>)> = Vec::new();
    for key in ["implicitMods", "explicitMods", "veiledMods",
                "fracturedMods", "desecratedMods", "craftedMods",
                "enchantMods", "bondedMods", "mutatedMods",
                "runeMods"] {
        let Some(a) = item[key].as_array() else { continue };
        for entry in a {
            let Some(raw) = entry.as_str()
                .or_else(|| entry["description"].as_str())
                .or_else(|| entry["name"].as_str())
                .or_else(|| entry["text"].as_str()) else { continue };
            let line = strip_trade_markup(raw);
            if line.is_empty() { continue; }
            let lower = line.to_lowercase();
            let hash = entry["hash"].as_str().unwrap_or("");
            let domain = entry["domain"].as_str().unwrap_or("");
            let affix = entry["mods"].as_array()
                .and_then(|m| m.first())
                .and_then(|m| m["name"].as_str()).unwrap_or("");
            let flag = |name: &str|
                entry["flags"][name].as_bool() == Some(true);
            let mut labels: Vec<&'static str> = Vec::new();
            let add = |label: &'static str, labels: &mut Vec<&'static str>| {
                if !labels.contains(&label) { labels.push(label); }
            };
            if lower.starts_with("bloodmarked by")
                || affix == "of Blood"
                || ["|11", "|12", "|13", "|14"].iter().any(|n|
                    hash.ends_with(&format!("forgemarked{n}"))) {
                add("Bloodmark", &mut labels);
            } else if matches!(lower.as_str(), "forgemark"
                | "greater forgemark" | "perfect forgemark"
                | "upgrading forgemark")
                || flag("forgemark") || flag("forgemarked")
                || hash.contains("forgemarked|") {
                add("Forgemark", &mut labels);
            }
            if flag("breach") || domain == "breach"
                || hash.contains("stat.breach.") {
                add("Breach", &mut labels);
            }
            if flag("desecrated") || domain == "desecrated"
                || hash.contains("stat.desecrated.")
                || key == "desecratedMods" {
                add("Desecrated", &mut labels);
            }
            let crafted = flag("crafted") || domain == "crafted"
                || hash.contains("stat.crafted.")
                || key == "craftedMods";
            if crafted
                && crate::essences::essence_for_mod(&line).is_some()
                && !crate::pricing::crafted_alloy_component(
                    &line, &crafted_candidates) {
                add("Essence", &mut labels);
            }
            if flag("mutated") || domain == "mutated"
                || hash.contains("stat.mutated.")
                || key == "mutatedMods" {
                add("Mutated", &mut labels);
            }
            if flag("fractured") || domain == "fractured"
                || hash.contains("stat.fractured.")
                || key == "fracturedMods" {
                add("Fractured", &mut labels);
            }
            if domain == "corrupted"
                || hash.contains("stat.corrupted.") {
                add("Corrupted", &mut labels);
            }
            if crafted { add("Crafted", &mut labels); }
            if domain == "enchant" || hash.contains("stat.enchant.")
                || matches!(key, "enchantMods" | "bondedMods") {
                add("Enchant", &mut labels);
            }
            if domain == "rune" || hash.contains("stat.rune.")
                || key == "runeMods" {
                add("Rune", &mut labels);
            }
            if flag("veiled") || domain == "veiled"
                || hash.contains("stat.veiled.")
                || key == "veiledMods" {
                add("Veiled", &mut labels);
            }
            // +20 Maximum Quality fractured or crafted is
            // the Essence of the Breach mod and reads Breach
            // purple, never plain fractured gold.
            if lower.contains("maximum quality")
                && labels.iter().any(|l| matches!(*l,
                    "Fractured" | "Essence" | "Crafted")) {
                labels.retain(|l| !matches!(*l,
                    "Fractured" | "Essence" | "Crafted"));
                add("Breach", &mut labels);
            }
            if labels.is_empty() { continue; }
            // Legacy arrays can repeat a line the explicit
            // objects already proved. Keep one entry per
            // occurrence in the explicit shape, and merge
            // a legacy repeat into the same occurrence.
            if key != "explicitMods" && key != "implicitMods" {
                if let Some((_, existing)) = origin_entries.iter_mut()
                    .find(|(l, _)| *l == line) {
                    for label in labels {
                        if !existing.contains(&label) {
                            existing.push(label);
                        }
                    }
                    continue;
                }
            }
            origin_entries.push((line, labels));
        }
    }
    // Multiple plain fractured mods can only be one
    // reforge batch, Forgemark. A lone plain fractured
    // mod with no flag or hash proof stays generic
    // Fractured, never a guessed Fracturing Orb.
    let plain_fractured = origin_entries.iter()
        .filter(|(_, labels)| labels.contains(&"Fractured")
            && !labels.iter().any(|l| matches!(*l,
                "Forgemark" | "Bloodmark" | "Breach")))
        .count();
    let priority = |label: &str| match label {
        "Forgemark" | "Bloodmark" => 0,
        "Breach" => 1,
        "Desecrated" => 2,
        "Essence" => 3,
        "Mutated" => 4,
        "Fractured" => 5,
        "Corrupted" => 6,
        "Crafted" => 7,
        "Enchant" => 8,
        "Rune" => 9,
        _ => 10,
    };
    let mod_origins: Vec<(String, String)> = origin_entries.iter()
        .map(|(line, labels)| {
            let mut labels = labels.clone();
            if plain_fractured > 1
                && labels.contains(&"Fractured")
                && !labels.iter().any(|l| matches!(*l,
                    "Forgemark" | "Bloodmark" | "Breach")) {
                labels.retain(|l| *l != "Fractured");
                labels.push("Forgemark");
            }
            labels.sort_by_key(|l| priority(l));
            (line.clone(), labels[0].to_string())
        }).collect();
    // Trade identity: baseType is the base, typeLine is the
    // display line. Magic items carry the full affixed name
    // in typeLine (Breeding Abyss Tablet of Treasures) with
    // an empty name, so preferring typeLine as base made the
    // listing identity gate reject the official Abyss Tablet
    // icon and the main art stayed empty (Leonardo log
    // 2026-12-28). Keep the affixed line as the display name.
    let type_line = strip_trade_markup(item["typeLine"].as_str().unwrap_or(""));
    let base_type = strip_trade_markup(item["baseType"].as_str().unwrap_or(""));
    let listing_name = strip_trade_markup(item["name"].as_str().unwrap_or(""));
    let listing_name = if listing_name.is_empty()
        && !type_line.is_empty() && type_line != base_type {
        type_line.clone()
    } else { listing_name };
    let listing_base = if base_type.is_empty() { type_line } else { base_type };
    ListingItem {
        sockets, socketed, socketed_icons, mod_tiers, mod_origins,
        mod_affixes, mod_ranges,
        name: listing_name,
        base: listing_base,
        item_level: item["ilvl"].as_u64().map(|v| v as u32),
        icon: item["icon"].as_str().unwrap_or("").into(),
        rarity: item["rarity"].as_str().unwrap_or("").into(),
        corrupted: item["corrupted"].as_bool().unwrap_or(false),
        twice_corrupted: item["twiceCorrupted"].as_bool().unwrap_or(false),
        identified: item["identified"].as_bool().unwrap_or(true),
        mirrored: item["duplicated"].as_bool().unwrap_or(false),
        sanctified: item["sanctified"].as_bool().unwrap_or(false),
        implicit_mods, explicit_mods: explicit, fractured_mods,
        desecrated_mods, crafted_mods, enchant_mods,
        rune_mods, mutated_mods,
        properties,
        requirements: parse_named_values(&item["requirements"]),
        grants,
    }
}

pub fn parse_fetch_listings(v: &Value, divine_in_exalted: f64, chaos_per_divine: f64,
                            now_unix: i64) -> (Vec<Listing>, usize) {
    parse_fetch_listings_rated(v, divine_in_exalted, chaos_per_divine, now_unix, &CurrencyRates::new())
}
pub fn parse_fetch_listings_rated(v: &Value, divine_in_exalted: f64, chaos_per_divine: f64,
                            now_unix: i64, rates: &CurrencyRates) -> (Vec<Listing>, usize) {
    let empty = Vec::new();
    let rows = v["result"].as_array().unwrap_or(&empty);
    let mut listings = Vec::new(); let mut skipped = 0usize;
    for r in rows {
        if r.is_null() { continue; }
        let l = &r["listing"];
        let amount = l["price"]["amount"].as_f64().unwrap_or(0.0);
        let currency = canonical_currency_id(l["price"]["currency"].as_str().unwrap_or(""));
        if amount <= 0.0 || currency.is_empty() { skipped += 1; continue; }
        // Unknown currency rate: keep listing, show amount + name,
        // price_divine=0 excludes it from estimate. Never skip all
        // rows (Fairgraves Curse rows=0 skipped_currency=20).
        let price_divine = match currency_price_divine(&currency, amount,
            divine_in_exalted, chaos_per_divine, rates) {
            Some(p) => p,
            None => { skipped += 1;
                crate::log::log(&format!("listing currency rate unknown id={currency} amount={amount}, keeping listing with name"));
                0.0 }
        };
        // No per-listing audit log: provisional plus final
        // parsing flushed dozens of lines through the log
        // mutex before price_ready on Windows.
        listings.push(Listing {
            price_divine, amount, currency,
            age_minutes: parse_age_minutes(l["indexed"].as_str().unwrap_or(""), now_unix),
            instant_buyout: !l["fee"].is_null(),
            in_demand: l["in_demand"].as_bool().unwrap_or(false),
            gone: r["gone"].as_bool().unwrap_or(false),
            seller: l["account"]["name"].as_str().unwrap_or("").into(), stock: 0.0, count: 1, bulk_have: 0.0, bulk_want: 0.0,
            id: r["id"].as_str().unwrap_or("").into(),
            icon: r["item"]["icon"].as_str().unwrap_or("").into(),
            item: parse_listing_item(&r["item"]),
            // Only the hideout travel token of a securable
            // instant listing. The whisper_token of in-person
            // listings is never read, stored or sent.
            hideout_token: if !l["fee"].is_null() {
                l["hideout_token"].as_str().unwrap_or("").into()
            } else { String::new() },
        });
    }
    (listings, skipped)
}

/// Parse bulk exchange offers: price per unit in the offer currency.
pub fn parse_exchange_listings(v: &Value, divine_in_exalted: f64, chaos_per_divine: f64,
                               now_unix: i64) -> Vec<Listing> {
    parse_exchange_listings_rated(v, divine_in_exalted, chaos_per_divine, now_unix, &CurrencyRates::new())
}
pub fn parse_exchange_listings_rated(v: &Value, divine_in_exalted: f64, chaos_per_divine: f64,
                               now_unix: i64, rates: &CurrencyRates) -> Vec<Listing> {
    let mut out = Vec::new();
    // Live exchange shape (v0.1.8 log total=38 listings=0): result is
    // an object map id -> listing, not an array. Accept both.
    let rows: Vec<(String, Value)> = match &v["result"] {
        Value::Object(map) => map.iter().map(|(id, r)| (id.clone(), r.clone())).collect(),
        Value::Array(a) => a.iter().map(|r| (r["id"].as_str().unwrap_or_default().into(), r.clone())).collect(),
        _ => vec![],
    };
    for (row_id, r) in &rows {
        let l = &r["listing"];
        let empty_offers = Vec::new();
        let offers = l["offers"].as_array().unwrap_or(&empty_offers);
        if offers.len() != 1 { continue; }
        for offer in offers {
            let ex_amt = offer["exchange"]["amount"].as_f64().unwrap_or(0.0);
            let ex_cur = canonical_currency_id(offer["exchange"]["currency"].as_str().unwrap_or(""));
            let item_amt = offer["item"]["amount"].as_f64().unwrap_or(1.0).max(1.0);
            let amount = ex_amt / item_amt;
            if amount <= 0.0 || ex_cur.is_empty() { continue; }
            // Table rows must be fulfillable: stock below one
            // lot cannot be bought at the shown ratio.
            let stock = offer["item"]["stock"].as_f64().unwrap_or(item_amt);
            if stock < item_amt { continue; }
            let price_divine = currency_price_divine(&ex_cur, amount,
                divine_in_exalted, chaos_per_divine, rates).unwrap_or(0.0);
            out.push(Listing { price_divine, amount, currency: ex_cur,
                age_minutes: parse_age_minutes(l["indexed"].as_str().unwrap_or(""), now_unix),
                instant_buyout: true, in_demand: false, gone: false,
                seller: l["account"]["name"].as_str().unwrap_or("").into(),
                stock, count: 1,
                bulk_have: ex_amt, bulk_want: item_amt,
                id: if row_id.is_empty() { r["id"].as_str().unwrap_or("").into() } else { row_id.clone() },
                icon: offer["item"]["icon"].as_str().or_else(|| offer["item"]["image"].as_str())
                    .or_else(|| r["item"]["icon"].as_str()).unwrap_or("").into(),
                item: parse_listing_item(&r["item"]),
                // Bulk exchange has no Travel to Hideout button.
                hideout_token: String::new() });
        }
    }
    // Cheapest converted offer first across denominations,
    // same order the rows display. Rank-first sorting hid
    // cheaper Chaos and Exalted rows behind Divine rows
    // and put 4 Divine ahead of 62 Chaos (Leonardo
    // 2027-01-01). Bait removal for the priced display
    // happens in sort_bulk_offers before rows reach the
    // overlay. Unknown-rate rows stay last, GGG order.
    crate::pricing::sort_listings_by_converted_price(&mut out);
    out.truncate(20);
    out
}

/// Build the official trade search body. Exact resistances by type are sent
/// as separate stat filters when the caller supplies stat ids; the name/base
/// search always works, and unknown mods are never silently dropped from the
/// UI even when they cannot enter the query yet.
/// EE2 CATEGORY_TO_TRADE_ID by clipboard Item Class.
pub fn category_trade_id(item_class: &str) -> Option<&'static str> {
    Some(match item_class.trim() {
        "Rings" => "accessory.ring", "Amulets" => "accessory.amulet",
        "Belts" => "accessory.belt", "Helmets" => "armour.helmet",
        "Body Armours" => "armour.chest", "Gloves" => "armour.gloves",
        "Boots" => "armour.boots", "Quivers" => "armour.quiver",
        "Foci" => "armour.focus", "Bucklers" => "armour.buckler",
        "Tower Shields" => "armour.towershield", "Targes" => "armour.targe",
        "Crest Shields" => "armour.crestshield",
        "Bows" => "weapon.bow", "Claws" => "weapon.claw",
        "Daggers" => "weapon.dagger", "Rune Daggers" => "weapon.runedagger",
        "Sceptres" => "weapon.sceptre", "Staves" => "weapon.staff",
        "Warstaves" | "Quarterstaves" => "weapon.warstaff", "Wands" => "weapon.wand",
        "Crossbows" => "weapon.crossbow", "Spears" => "weapon.spear",
        "Flails" => "weapon.flail", "Talismans" => "weapon.talisman",
        "One Hand Axes" => "weapon.oneaxe", "One Hand Maces" => "weapon.onemace",
        "One Hand Swords" => "weapon.onesword", "Two Hand Axes" => "weapon.twoaxe",
        "Two Hand Maces" => "weapon.twomace", "Two Hand Swords" => "weapon.twosword",
        "Jewels" => "jewel", "Abyss Jewels" => "jewel.abyss",
        "Flasks" => "flask", "Life Flasks" => "flask.life",
        "Mana Flasks" => "flask.mana", "Charms" => "flask.charm",
        "Waystones" => "map.waystone", "Tablets" | "Tablet" => "map.tablet",
        "Relics" => "sanctum.relic", "Shields" => "armour.shield",
        "Traps" => "weapon.trap",
        "Skill Gems" => "gem.activegem", "Support Gems" => "gem.supportgem",
        "Meta Gems" => "gem.metagem", "Uncut Gems" => "gem.uncut",
        // EE2 has no trade category for Wombgift, Augment or
        // stackable currency: exact type or bulk exchange only,
        // never category currency (Leonardo Signet Wombgift).
        _ => return None,
    })
}

/// Display category like EE2 (Staves -> Staff).
pub fn category_label(item_class: &str) -> String {
    match item_class.trim() {
        "Staves" => "Staff".into(), "Warstaves" | "Quarterstaves" => "Warstaff".into(),
        "Rings" => "Ring".into(), "Amulets" => "Amulet".into(),
        "Belts" => "Belt".into(), "Helmets" => "Helmet".into(),
        "Body Armours" => "Body Armour".into(), "Gloves" => "Gloves".into(),
        "Boots" => "Boots".into(), "Wands" => "Wand".into(),
        "Sceptres" => "Sceptre".into(), "Bows" => "Bow".into(),
        "Crossbows" => "Crossbow".into(), "Spears" => "Spear".into(),
        "Waystones" => "Waystone".into(),
        "Wombgifts" => "Wombgift".into(),
        "Stackable Currency" => "Currency".into(),
        other => other.trim_end_matches('s').to_string(),
    }
}

/// First header chip: real category when clipboard rarity
/// says Currency but the item is not currency. Wombgift is
/// category Wombgift in EE2, never Currency. Other stackable
/// classes keep their own category, true stackable currency
/// stays Currency, gear keeps its rarity.
pub fn header_category_chip(item: &Item) -> String {
    if is_wombgift(item) { return "Wombgift".into(); }
    if (item.rarity.eq_ignore_ascii_case("Currency")
        || crate::parser::is_fragment_key_class(&item.item_class))
        && !item.item_class.trim().is_empty() {
        return category_label(&item.item_class);
    }
    item.rarity.clone()
}

/// Identified and corrupted state chips only when that state
/// is a real search filter. Wombgift and other Currency
/// rarity stackables send neither filter in EE2 or here, so
/// the chips would lie about the search.
pub fn header_state_chips_apply(item: &Item) -> bool {
    !is_wombgift(item)
        && !is_currency_item(item)
        && !item.rarity.eq_ignore_ascii_case("Currency")
}
/// Currency page subtitle category. Fragment and key
/// items read their real category alone (Map Fragment,
/// Breachstone, Trial Key), never "Currency" in front of
/// it. True stackables keep the Currency prefix.
pub fn currency_page_category(item: &Item) -> String {
    let label = category_label(&item.item_class);
    if crate::parser::is_fragment_key_class(&item.item_class) {
        label
    } else {
        format!("Currency \u{b7} {label}")
    }
}

/// Quality min actually sent to trade, EE2 and Guia
/// parity: charm from 10 up, flask above 20, exceptional
/// equipment above 20 when not rare (Base item rare too).
/// The value is the item quality itself as a min, so a
/// quality 20 charm never prices against quality 0 listings
/// that drag Suggested down, and below the floor nothing
/// filters. Header chip reads this same helper, so the
/// screen never promises a filter the query does not send.
pub fn quality_filter_min(item: &Item, base_mode: bool) -> Option<u32> {
    let q = item.quality?;
    let aug = matches!(item.item_class.as_str(),
        "Helmets" | "Body Armours" | "Gloves" | "Boots"
        | "Shields" | "Tower Shields" | "Crest Shields"
        | "Targes" | "Bucklers" | "Foci" | "Wands" | "Sceptres"
        | "Staves" | "Bows" | "Crossbows" | "One Hand Maces"
        | "Two Hand Maces" | "Quarterstaves" | "Spears"
        | "Flails" | "Daggers" | "Claws" | "One Hand Swords"
        | "Two Hand Swords" | "One Hand Axes" | "Two Hand Axes"
        | "Talismans" | "Traps");
    let send = (item.item_class == "Charms" && q >= 10)
        || (item.item_class.ends_with("Flasks") && q > 20)
        || (aug && q > 20
            && (item.rarity != "Rare" || base_mode)
            && item.quality_kind.is_none());
    send.then_some(q)
}

pub fn search_body(item: &Item) -> Value { search_body_with_stats(item, None).0 }

/// Normal rune sockets for the class. More than this is
/// exceptional identity and filters in Base item; the
/// ordinary count stays Any unless Leonardo types a number.
pub fn base_normal_sockets(item_class: &str) -> u32 {
    match item_class.trim() {
        "Body Armours" | "Two Hand Axes" | "Two Hand Maces"
        | "Two Hand Swords" | "Crossbows" | "Bows"
        | "Quarterstaves" | "Warstaves" | "Staves"
        | "Talismans" | "Traps" => 2,
        "Helmets" | "Shields" | "Tower Shields" | "Crest Shields"
        | "Targes" | "Gloves" | "Boots" | "One Hand Axes"
        | "One Hand Maces" | "One Hand Swords" | "Claws"
        | "Daggers" | "Rune Daggers" | "Foci" | "Spears"
        | "Flails" | "Wands" | "Bucklers" | "Sceptres" => 1,
        _ => 0,
    }
}

/// Highest item level that still changes the mod pool.
/// Staff and wand stop at 81, relic at 80, ordinary gear
/// at 82. Jewels carry no useful ilvl floor in either
/// comparable engine, so Base item sends none there.
pub fn base_item_level_cap(item: &Item) -> Option<u32> {
    match item.item_class.trim() {
        "Wands" | "Staves" => Some(81),
        "Relics" => Some(80),
        "Jewels" | "Abyss Jewels" => None,
        _ => Some(82),
    }
}

fn is_explicit_affix(m: &crate::parser::Modifier) -> bool {
    use crate::parser::Origin;
    !m.all_origins().iter().any(|o| matches!(o,
        Origin::Implicit | Origin::Rune | Origin::Enchant
        | Origin::Corrupted | Origin::GrantsSkill | Origin::Unique))
        && m.socketable.is_none()
}

fn is_fractured_mod(m: &crate::parser::Modifier) -> bool {
    use crate::parser::Origin;
    m.all_origins().iter().any(|o| matches!(o,
        Origin::Fractured | Origin::Forgemark | Origin::Bloodmark))
}

pub fn base_item_is_fractured(item: &Item) -> bool {
    item.fractured_item || item.grants_skill_origin.is_some()
        || item.modifiers.iter().any(is_fractured_mod)
}

/// A mod a buyer pays for even below tier 2: skill level,
/// more damage, gain extra, spirit, movement, rarity,
/// cast or attack speed, crit and the value score core.
/// This is the part EE2 and Guia lose on a strong rare
/// base when they only mark tier 1 and 2.
fn base_strong_mod(item: &Item, m: &crate::parser::Modifier) -> bool {
    if !is_explicit_affix(m) { return false; }
    if is_fractured_mod(m) || m.tier.map(|t| t <= 2).unwrap_or(false) {
        return true;
    }
    let n = m.name.to_lowercase();
    let keyword = (n.contains("to level of all") && n.contains("skills"))
        || n.contains("more spell damage")
        || n.contains("more attack damage")
        || n.contains("more physical damage")
        || n.contains("more elemental damage")
        || n.contains("more chaos damage")
        || (n.contains("gain") && n.contains("as extra"))
        || n.contains("to spirit") || n.contains("increased spirit")
        || n.contains("increased movement speed")
        || n.contains("rarity of items found")
        || n.contains("increased cast speed")
        || n.contains("increased attack speed")
        || n.contains("critical damage bonus")
        || n.contains("critical hit chance");
    keyword || crate::value::mod_score(item, m) >= 3.0
}

/// Base item only makes sense for crafting-base gear.
/// Waystones, tablets, currency and gems have no crafting
/// base to find, so the mode disappears for them.
pub fn is_tablet(item: &Item) -> bool {
    item.item_class.contains("Tablet")
        || item.base.trim().ends_with(" Tablet")
}
pub fn base_item_applies(item: &Item) -> bool {
    !item.unidentified && !is_tablet(item)
        && matches!(item.rarity.as_str(), "Normal" | "Magic" | "Rare")
        && !matches!(item.item_class.trim(),
            "Waystones" | "Wombgifts" | "Flasks" | "Life Flasks"
            | "Mana Flasks" | "Charms" | "Relics" | "Coins" | "Coin")
        && !item.item_class.contains("Gems")
        && item.waystone_tier.is_none()
        && !is_currency_item(item)
}

/// The Base item tab only appears with craft value or a
/// strong reusable core. A finished quality 20 item hides
/// it unless fractured, extra sockets or exceptional
/// quality make the base itself the value. Normal items
/// keep their exact-base default search either way; this
/// gate is only the tab Leonardo sees.
pub fn base_item_tab_applies(item: &Item) -> bool {
    if !base_item_applies(item) { return false; }
    let fractured = base_item_is_fractured(item);
    let extra_sockets = item.sockets > base_normal_sockets(&item.item_class);
    let exceptional_quality = item.quality.map(|q| q > 20).unwrap_or(false)
        && item.quality_kind.is_none();
    if item.quality == Some(20) && item.quality_kind.is_none()
        && !fractured && !extra_sockets && !exceptional_quality {
        return false;
    }
    let cap = base_item_level_cap(item).unwrap_or(82);
    let high_ilvl = item.item_level
        .map(|il| il >= cap.saturating_sub(15)).unwrap_or(false);
    let modifier_allowed = item.modifiers.iter().any(|m|
        m.name.contains("Modifier allowed")
        || m.name.contains("Modifiers allowed"));
    let craft_value = fractured || extra_sockets || exceptional_quality
        || high_ilvl || modifier_allowed
        || (matches!(item.item_class.trim(), "Jewels" | "Abyss Jewels")
            && item.rarity == "Magic");
    let strong_core = item.modifiers.iter()
        .any(|m| base_strong_mod(item, m));
    craft_value || strong_core
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EmptyCounts {
    prefix: u32,
    suffix: u32,
    total: u32,
    unknown_side: u32,
}

fn base_empty_counts(item: &Item) -> Option<EmptyCounts> {
    if !matches!(item.rarity.as_str(), "Magic" | "Rare") {
        return None;
    }
    let per_side = if item.rarity == "Magic" { 1 }
        else if matches!(item.item_class.trim(),
            "Jewels" | "Abyss Jewels" | "Relics") { 2 }
        else { 3 };
    let mut max_prefix = per_side as i32;
    let mut max_suffix = per_side as i32;
    for m in &item.modifiers {
        let n = m.name.to_lowercase();
        if !(n.contains("prefix modifier") || n.contains("suffix modifier"))
            || !n.contains("allowed") {
            continue;
        }
        let delta = m.value.map(|v| v.round() as i32).unwrap_or(0);
        if n.contains("prefix") { max_prefix += delta; }
        if n.contains("suffix") { max_suffix += delta; }
    }
    let mut prefixes = 0u32;
    let mut suffixes = 0u32;
    let mut unknown = item.veiled_count;
    let mut previous: Option<&crate::parser::Modifier> = None;
    for m in item.modifiers.iter().filter(|m| is_explicit_affix(m)) {
        if previous.is_some_and(|p| p.same_modifier_group(m)) {
            continue;
        }
        previous = Some(m);
        if m.has_origin(&crate::parser::Origin::Prefix) {
            prefixes += 1;
        } else if m.has_origin(&crate::parser::Origin::Suffix) {
            suffixes += 1;
        } else {
            unknown += 1;
        }
    }
    let occupied = prefixes + suffixes + unknown;
    if occupied == 0 { return None; }
    let max_prefix = max_prefix.max(0) as u32;
    let max_suffix = max_suffix.max(0) as u32;
    let empty_prefix = max_prefix.saturating_sub(prefixes + unknown);
    let empty_suffix = max_suffix.saturating_sub(suffixes + unknown);
    let empty_total = (max_prefix + max_suffix).saturating_sub(occupied);
    if empty_total == 0 { return None; }
    Some(EmptyCounts {
        prefix: empty_prefix,
        suffix: empty_suffix,
        total: empty_total,
        unknown_side: unknown,
    })
}

fn base_default_empty_side(item: &Item) -> &'static str {
    let Some(counts) = base_empty_counts(item) else { return "any" };
    if counts.unknown_side > 0 { return "any"; }
    if counts.prefix == 0 && counts.suffix > 0 { "suffix" }
    else if counts.suffix == 0 && counts.prefix > 0 { "prefix" }
    else { "any" }
}

/// Empty Modifier with the exact count for the chosen
/// side. Official pseudo counters, never the unsupported
/// item.has_empty_modifier domain. A plain copy that does
/// not say which side a special mod sits on only proves
/// the total, so Any is exact and a chosen side sends a
/// floor instead of pretending precision.
pub fn base_empty_modifier(item: &Item)
    -> Option<(&'static str, u32, &'static str, bool)> {
    let counts = base_empty_counts(item)?;
    let side = item.base_empty_side.as_deref()
        .filter(|s| matches!(*s, "any" | "prefix" | "suffix"))
        .unwrap_or_else(|| base_default_empty_side(item));
    Some(match side {
        "prefix" => ("pseudo.pseudo_number_of_empty_prefix_mods",
            counts.prefix, "Empty Prefix", counts.unknown_side == 0),
        "suffix" => ("pseudo.pseudo_number_of_empty_suffix_mods",
            counts.suffix, "Empty Suffix", counts.unknown_side == 0),
        _ => ("pseudo.pseudo_number_of_empty_affix_mods",
            counts.total, "Empty Modifier", true),
    })
}

/// Entering Base item applies the superior base set:
/// exact identity rows, tier 1 and 2 plus strong core
/// below tier 2, fractured identity, property totals
/// instead of their components, and no pseudo totals
/// duplicating the explicit lines. Cheap Allocates keeps
/// the anointment rule; modifier-allowed stays visible
/// and unchecked because the exact base carries it and
/// the empty count already accounts for it.
fn capture_selection(item: &Item) -> crate::parser::SelectionSnapshot {
    crate::parser::SelectionSnapshot {
        modifiers: item.modifiers.clone(),
        property_filters: item.property_filters.clone(),
        pseudo: vec![
            (item.pseudo_resistance_enabled, item.pseudo_resistance_min),
            (item.pseudo_mana_enabled, item.pseudo_mana_min),
            (item.pseudo_es_enabled, item.pseudo_es_min),
            (item.pseudo_life_enabled, item.pseudo_life_min),
            (item.pseudo_chaos_enabled, item.pseudo_chaos_min),
            (item.pseudo_movement_enabled, item.pseudo_movement_min),
            (item.pseudo_strength_enabled, item.pseudo_strength_min),
            (item.pseudo_dexterity_enabled, item.pseudo_dexterity_min),
            (item.pseudo_intelligence_enabled, item.pseudo_intelligence_min),
        ],
        grants_skill_enabled: item.grants_skill_enabled,
        socket_filter_min: item.socket_filter_min,
        base_empty_side: item.base_empty_side.clone(),
    }
}
fn restore_selection(item: &mut Item,
    snap: crate::parser::SelectionSnapshot) {
    item.modifiers = snap.modifiers;
    item.property_filters = snap.property_filters;
    let p = snap.pseudo;
    if p.len() == 9 {
        (item.pseudo_resistance_enabled, item.pseudo_resistance_min) = p[0];
        (item.pseudo_mana_enabled, item.pseudo_mana_min) = p[1];
        (item.pseudo_es_enabled, item.pseudo_es_min) = p[2];
        (item.pseudo_life_enabled, item.pseudo_life_min) = p[3];
        (item.pseudo_chaos_enabled, item.pseudo_chaos_min) = p[4];
        (item.pseudo_movement_enabled, item.pseudo_movement_min) = p[5];
        (item.pseudo_strength_enabled, item.pseudo_strength_min) = p[6];
        (item.pseudo_dexterity_enabled, item.pseudo_dexterity_min) = p[7];
        (item.pseudo_intelligence_enabled, item.pseudo_intelligence_min) = p[8];
    }
    item.grants_skill_enabled = snap.grants_skill_enabled;
    item.socket_filter_min = snap.socket_filter_min;
    item.base_empty_side = snap.base_empty_side;
}
/// Switch tabs keeping each tab selection separate, like
/// presets. First Base item entry uses superior defaults,
/// later entries restore what the user marked there.
pub fn switch_base_item(item: &mut Item, base_tab: bool) {
    if item.base_item_enabled == base_tab { return; }
    if base_tab {
        item.pseudo_selection = Some(capture_selection(item));
        if let Some(snap) = item.base_selection.take() {
            restore_selection(item, snap);
            item.base_item_enabled = true;
        } else {
            activate_base_item(item);
        }
    } else {
        item.base_selection = Some(capture_selection(item));
        item.base_item_enabled = false;
        if let Some(snap) = item.pseudo_selection.take() {
            restore_selection(item, snap);
        }
    }
}

pub fn activate_base_item(item: &mut Item) {
    item.base_item_enabled = true;
    if item.base_empty_side.is_none() {
        item.base_empty_side = Some(base_default_empty_side(item).into());
    }
    item.pseudo_resistance_enabled = false;
    item.pseudo_mana_enabled = false;
    item.pseudo_es_enabled = false;
    item.pseudo_life_enabled = false;
    item.pseudo_chaos_enabled = false;
    item.pseudo_movement_enabled = false;
    item.pseudo_strength_enabled = false;
    item.pseudo_dexterity_enabled = false;
    item.pseudo_intelligence_enabled = false;

    // Property identity: defence totals, bow DPS and crit,
    // spirit. Total DPS beside Physical and Elemental DPS
    // would count the same damage twice, so the split
    // rows win when they exist.
    let has_split_dps = item.property_filters.iter()
        .any(|p| matches!(p.key.as_str(), "pdps" | "edps"));
    for pf in &mut item.property_filters {
        pf.enabled = match pf.key.as_str() {
            "ar" | "ev" | "es" | "ward" | "block" | "spirit" => true,
            "pdps" | "edps" => true,
            "dps" => !has_split_dps,
            "crit" => true,
            _ => pf.enabled,
        };
    }
    let enabled_properties: Vec<crate::parser::PropertyFilter> =
        item.property_filters.iter().filter(|p| p.enabled)
            .cloned().collect();

    let strong: Vec<bool> = item.modifiers.iter()
        .map(|m| base_strong_mod(item, m)).collect();
    for (i, m) in item.modifiers.iter_mut().enumerate() {
        use crate::parser::Origin;
        let origins = m.all_origins();
        if m.socketable.is_some()
            || origins.contains(&Origin::Rune) {
            m.enabled = false;
            continue;
        }
        if m.name.starts_with("Allocates ")
            || m.name.contains("Modifier allowed")
            || m.name.contains("Modifiers allowed") {
            // Anointment defaults and exact-base identity
            // already decided these rows.
            continue;
        }
        m.enabled = if origins.contains(&Origin::Implicit)
            || origins.contains(&Origin::Enchant)
            || origins.contains(&Origin::Corrupted) {
            true
        } else if item.rarity == "Magic" {
            is_explicit_affix(m)
        } else if item.rarity == "Rare" {
            strong[i]
        } else {
            false
        };
        // A checked property total replaces its components:
        // Energy Shield 204 beside the increased ES prefix
        // would count one defence twice and can zero the
        // tiara search. Checking the component by hand
        // afterwards still enters the query.
        if m.enabled && is_explicit_affix(m)
            && crate::parser::is_property_component(
                m, &enabled_properties) {
            m.enabled = false;
        }
        if m.enabled {
            if let Some(v) = m.value {
                m.min = if m.name.starts_with("Adds ") {
                    let nums: Vec<f64> = m.name.split_whitespace()
                        .filter_map(|w| w.parse::<f64>().ok()).collect();
                    if nums.len() >= 2 {
                        Some((nums[0] + nums[1]) / 2.0)
                    } else { Some(v) }
                } else { Some(v) };
            }
        }
    }
    crate::parser::sync_hybrid_group_defaults(item);
}

/// Base item searches the item's own rarity on the exact
/// base. Rare never becomes nonunique here: a preferred
/// bow base must not mix with weaker bases or rarities.
pub fn base_item_target_rarity(item: &Item) -> Option<&'static str> {
    if !base_item_applies(item) { return None; }
    match item.rarity.as_str() {
        "Normal" => Some("normal"),
        "Magic" => Some("magic"),
        "Rare" => Some("rare"),
        _ => None,
    }
}

/// Trade type for a base line. "Exceptional " is a quality
/// variant prefix on the clipboard base (Exceptional Barbed
/// Bracers), never a trade base type: sending it returned
/// HTTP 400 Unknown item base type while EE2 searched
/// Barbed Bracers, Normal, ilvl 81, Sockets 2, matched 272
/// (Leonardo 2026-12-25; live sockets query matched 271).
pub fn trade_type_base(base: &str) -> &str {
    crate::waystones::canonical_art_base(base)
}

/// Search body with per-modifier stat filters when a stat index is
/// available. Returns the body plus raw texts of enabled modifiers that
/// could not be mapped (New mods), so the UI reports them instead of
/// silently dropping them.
/// Djinn Barya trials band by Area Level: 24-44 one
/// trial, 45-59 two, 60-74 three, 75-80 four. Search
/// min is the item level, max is the band top, so trials
/// never mix and an 80 never prices beside a 75.
pub fn djinn_area_band(area_level: u32) -> (u32, u32) {
    let top = match area_level {
        0..=44 => 44,
        45..=59 => 59,
        60..=74 => 74,
        75..=80 => 80,
        other => other,
    };
    (area_level, top)
}
pub fn search_body_with_stats(item: &Item, stats: Option<&StatIndex>) -> (Value, Vec<String>) {
    // EE2 status securable = instant buyout. PoE2 "online" is the
    // disjoint asking-price set and EXCLUDES instant listings:
    // Ghoul Chant EE2 matched 19 instant Divine, our online query
    // matched 0, then 1 listing at 99 Waystone1 (2026-12-24).
    let mut query = json!({
        "status": { "option": "securable" },
        "stats": [{ "type": "and", "filters": [] }],
        "filters": { "misc_filters": { "filters": {} }, "trade_filters": { "filters": { "collapse": { "option": "true" } } } }
    });
    const CLASSES: &[&str] = &["Amulets","Rings","Belts","Helmets","Body Armours",
        "Gloves","Boots","Shields","Quivers","Flasks","Charms","Jewels","Waystones",
        "Tablets","Relics","Talismans","Wands","Staves","Sceptres","Bows","Crossbows",
        "Spears","Flails","Daggers","Claws","Foci","Bucklers","Targes"];
    // EE2 createTradeRequest + createFilters, audited 2026-12-24.
    // Rare/magic WEAPONS search the EE2 category (Ghoul Chant
    // proof: EE2 Category: Staff matched 19 instant, our exact
    // Voltaic Staff type matched 0 with the same filters).
    // Other rare/magic keep exact base type, never item name.
    // Unique sends name + base type, status securable instant buyout like EE2, sort price
    // asc, stat group type "and", min = 90% of roll, no max.
    // Exact resistances stay separate stat ids, never pseudo total
    // (Leonardo rule, EE2 pseudo total deliberately not used).
    let category = category_trade_id(&item.item_class);
    // Plain unidentified jewel (Leonardo Ruby ilvl80): EE2
    // header is just RUBY / NOT CORRUPTED / UNIDENTIFIED and
    // matched 10000+. Live official trade 2026-12-25: category
    // jewel + identified=false matched 9996, while our exact
    // Ruby + rare + ilvl>=80 matched 345. EE2 sends neither
    // exact base, rarity, corrupted=false nor an ilvl floor
    // for this shape. Tiered unidentified bases keep the
    // exact-base search below (Obsidian Dagger tier 5).
    let plain_unidentified_jewel = item.unidentified
        && item.unidentified_tier.is_none()
        && item.rarity != "Unique"
        && matches!(item.item_class.trim(), "Jewels" | "Abyss Jewels");
    if item.rarity == "Unique" {
        query["filters"]["type_filters"] = json!({ "filters": {
            "rarity": { "option": "unique" } } });
        // Unidentified unique with identity still unknown
        // (name == base) searches type only. Once the user picks
        // which unique it is in the chooser, name + base search
        // with identified=false below, like EE2 (Call of the
        // Brotherhood, Unidentified, 54 matched).
        if item.name.is_empty() || item.name == item.base {
            if !item.base.is_empty() && !CLASSES.contains(&item.base.as_str()) {
                query["type"] = json!(trade_type_base(&item.base));
            } else if let Some(cat) = category {
                query["filters"]["type_filters"]["filters"]["category"] =
                    json!({ "option": cat });
            }
        } else {
            query["name"] = json!(item.name);
            if !item.base.is_empty() && item.base != item.name
                && !CLASSES.contains(&item.base.as_str()) {
                query["type"] = json!(trade_type_base(&item.base));
            }
        }
    } else if matches!(item.rarity.as_str(), "Normal" | "Magic" | "Rare") {
        query["filters"]["type_filters"] = json!({ "filters": {
            "rarity": { "option": if item.rarity == "Magic" && !item.unidentified { "magic" }
                else if item.rarity == "Rare" && !item.unidentified { "rare" }
                else { "nonunique" } } } });
        // Unidentified magic/rare is a crafting-base gamble:
        // EE2 searches the exact base (Obsidian Dagger), never
        // the whole dagger category pool that matched 10000
        // generic 1 Exalted listings (Leonardo 2026-12-25).
        if item.unidentified && !item.base.is_empty()
            && !CLASSES.contains(&item.base.as_str()) {
            query["type"] = json!(trade_type_base(&item.base));
            // Rarity stays "nonunique" like EE2: exact rare
            // cut Crescent Dagger tier 2 from EE2's 8 to our
            // 2 (live 2026-12-25, see tier min below).
        }
        // ALL rare/magic by EE2 category (Leonardo 16:20): ring
        // exact Pearl Ring base zeroed Fate Nail, category
        // accessory.ring finds the market like staff did.
        if item.rarity == "Magic" && !item.unidentified && !matches!(item.item_class.trim(), "Flasks" | "Life Flasks" | "Mana Flasks" | "Charms" | "Relics" | "Coins" | "Coin") && !item.base.is_empty()
            && !CLASSES.contains(&item.base.as_str()) {
            query["type"] = json!(trade_type_base(&item.base));
        } else if matches!(item.item_class.trim(), "Flasks" | "Life Flasks" | "Mana Flasks" | "Charms" | "Relics" | "Coins" | "Coin")
            && !item.base.is_empty() && !CLASSES.contains(&item.base.as_str()) {
            // Flask/charm like EE2: exact base type (Ultimate
            // Mana Flask, 2887 matched), category alone mixes
            // every life/mana flask and charm base.
            query["type"] = json!(trade_type_base(&item.base));
        } else if item.unidentified && !item.base.is_empty()
            && !CLASSES.contains(&item.base.as_str()) {
            // Exact base above wins; category would reopen the
            // generic 10000 pool.
        } else if let Some(cat) = category.filter(|c| *c != "currency") {
            query["filters"]["type_filters"]["filters"]["category"] =
                json!({ "option": cat });
        } else if !is_currency_item(item) && !item.base.is_empty()
            && !CLASSES.contains(&item.base.as_str())
            && item.base != "Stackable Currency" {
            query["type"] = json!(trade_type_base(&item.base));
        } else if let Some(cat) = category {
            query["filters"]["type_filters"]["filters"]["category"] =
                json!({ "option": cat });
        }
    }
    // Base item superior (Leonardo 2026-12-27): exact base
    // in the item's own rarity, never nonunique and never
    // a category pool. A preferred bow base cannot mix
    // with a weaker base. A Normal item's value is its
    // base, so normal rarity defaults to this exact search
    // without needing the Base item tab.
    let base_target = if (item.base_item_enabled || item.rarity == "Normal")
        && !item.base.is_empty() && !CLASSES.contains(&item.base.as_str()) {
        base_item_target_rarity(item)
    } else { None };
    let base_mode = base_target.is_some();
    if let Some(target) = base_target {
        query["type"] = json!(trade_type_base(&item.base));
        if let Some(o) = query.as_object_mut() { o.remove("name"); }
        query["filters"]["type_filters"] = json!({ "filters": {
            "rarity": { "option": target } } });
        // Crafting base value rides on item level, capped
        // at the last level that changes the mod pool.
        if let (Some(il), Some(cap)) =
            (item.item_level, base_item_level_cap(item)) {
            query["filters"]["misc_filters"]["filters"]["ilvl"] =
                json!({ "min": il.min(cap) });
        }
        // Fractured identity is a real misc filter under
        // fractured_item. The plain fractured key returned
        // HTTP 400 in v0.1.36; EE2 and Guia send this one.
        query["filters"]["misc_filters"]["filters"]["fractured_item"] =
            json!({ "option": if base_item_is_fractured(item) {
                "true" } else { "false" } });
    }
    if item.is_gem() {
        // Gems search by exact gem type + category, securable.
        // No descriptive effect line is a stat filter.
        if !item.name.is_empty() { query["type"] = json!(item.name); }
        if let Some(cat) = category {
            query["filters"]["type_filters"] = json!({ "filters": {
                "category": { "option": cat } } });
        }
    }
    let is_waystone = item.waystone_tier.is_some()
        || item.base == "Waystone"
        || item.raw_text.contains("Item Class: Waystones");
    if is_waystone {
        if let Some(o) = query.as_object_mut() { o.remove("type"); }
        query["filters"]["type_filters"] = json!({ "filters": {
            "category": { "option": "map.waystone" },
            "rarity": { "option": "nonunique" } } });
        // EE2 waystone search: exact tier plus the checked pseudo
        // map stats (pack size, drop chance, item/monster rarity,
        // effectiveness) as map_filters mins, explicit mods
        // unchecked by default. ANDing the 8 explicit mods
        // matched 1 listing; EE2 matched 4 (Dark Route).
        let mut map_filters = json!({});
        if let Some(tier) = item.waystone_tier {
            map_filters["map_tier"] = json!({ "min": tier, "max": tier });
        }
        for st in item.waystone_stats.iter().filter(|st| st.enabled
            && !st.key.starts_with("pseudo.")) {
            let mut value = json!({});
            if let Some(min) = st.min { value["min"] = json!(min); }
            if let Some(max) = st.max { value["max"] = json!(max); }
            map_filters[&st.key] = value;
        }
        if map_filters.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
            query["filters"]["map_filters"] = json!({ "filters": map_filters });
        }
    }
    // Wombgift like EE2: exact name (Lavish Wombgift) plus item
    // level floor, nothing else. Live trade: type + ilvl>=79
    // matched 9584 instant; name= is HTTP 400. No Base item.
    let is_wombgift = is_wombgift(item);
    if is_wombgift {
        let exact = if !item.name.is_empty() { &item.name } else { &item.base };
        if !exact.is_empty() { query["type"] = json!(exact); }
        if let Some(o) = query.as_object_mut() { o.remove("name"); }
        if let Some(f) = query["filters"].as_object_mut() {
            f.remove("type_filters");
        }
        if let Some(il) = item.item_level {
            query["filters"]["misc_filters"]["filters"]["ilvl"] =
                json!({ "min": il });
        }
    }
    // Djinn Barya: exact type plus misc area_level inside
    // its trials band, securable instant listings, no
    // corrupted, mirrored or sanctified state invented
    // for a trial coin. Filter key area_level is the
    // Miscellaneous Area Level filter; live proof pending
    // rate limit, recorded in the audit report.
    let is_djinn = item.is_djinn_barya();
    if is_djinn {
        query["type"] = json!("Djinn Barya");
        if let Some(o) = query.as_object_mut() { o.remove("name"); }
        if let Some(f) = query["filters"].as_object_mut() {
            f.remove("type_filters");
        }
        if let Some(area) = item.area_level {
            let (min, max) = djinn_area_band(area);
            query["filters"]["misc_filters"]["filters"]["area_level"] =
                json!({ "min": min, "max": max });
        }
    }
    // Tablet like EE2: exact base type (Ritual Tablet), never
    // the map.tablet category pool, and Not Corrupted below.
    // Godless Dictate matched 2 in EE2 with the 5 exact stats;
    // category or unmapped stats matched 10000 at 1 Chaos.
    // Unique tablets keep name + base from the unique branch.
    let tablet = is_tablet(item);
    if tablet && item.rarity != "Unique"
        && !item.base.is_empty() && !CLASSES.contains(&item.base.as_str())
        && item.base != "Tablet" && item.base != "Tablets" {
        query["type"] = json!(trade_type_base(&item.base));
        if let Some(o) = query.as_object_mut() { o.remove("name"); }
        // Guia parity: exact base plus rarity rare, never the
        // category pool.
        query["filters"]["type_filters"] = json!({ "filters": {
            "rarity": { "option": if item.rarity == "Magic" { "magic" }
                else if item.rarity == "Normal" { "normal" }
                else { "rare" } } } });
    }
    if plain_unidentified_jewel {
        if let Some(o) = query.as_object_mut() {
            o.remove("type");
            o.remove("name");
        }
        if let Some(cat) = category {
            query["filters"]["type_filters"] = json!({ "filters": {
                "category": { "option": cat } } });
        }
        // A Normal unidentified jewel would otherwise take the
        // crafting-base ilvl floor above; EE2 has no ilvl chip.
        if let Some(misc) = query["filters"]["misc_filters"]["filters"].as_object_mut() {
            misc.remove("ilvl");
        }
    }
    // EE2 misc: corrupted item only excludes twice-corrupted unless
    // twice; clean item excludes corrupted. Mirrored/sanctified
    // excluded for normal/magic/rare. Sending corrupted=true (old
    // code) over-narrowed every corrupted search.
    let misc = &mut query["filters"]["misc_filters"]["filters"];
    // Waystones: corrupted=false zeroes the EE2 pseudo query
    // live (4 matched without it, 0 with it; an 8-mod waystone
    // counts corrupted trade-side). Wombgifts search exact
    // name + ilvl only. Neither sends corrupted state.
    if is_waystone || is_wombgift || is_djinn
        || (plain_unidentified_jewel && !item.corrupted && !item.twice_corrupted) {
        // no corrupted filter
    } else if item.twice_corrupted {
        misc["twice_corrupted"] = json!({ "option": "true" });
    } else if item.corrupted {
        misc["twice_corrupted"] = json!({ "option": "false" });
    } else {
        misc["corrupted"] = json!({ "option": "false" });
    }
    // Waystone misc sends no mirrored/sanctified (Guia
    // parity); tablet sends both false like ordinary gear.
    if is_waystone || is_djinn {
        // no mirrored/sanctified filter
    } else if !plain_unidentified_jewel {
        if !item.mirrored { misc["mirrored"] = json!({ "option": "false" }); }
        if !item.sanctified { misc["sanctified"] = json!({ "option": "false" }); }
    } else if plain_unidentified_jewel {
        if item.mirrored { misc["mirrored"] = json!({ "option": "true" }); }
        if item.sanctified { misc["sanctified"] = json!({ "option": "true" }); }
    }
    if item.is_gem() {
        // Gem header is Not Corrupted (or Corrupted):
        // exact corrupted state, no mirrored/sanctified
        // gear state. Level, Quality and Sockets are
        // visible min filters born at the thresholds.
        misc.as_object_mut().map(|o| {
            o.remove("mirrored");
            o.remove("sanctified");
            o.remove("ilvl");
            o.remove("identified");
            o.remove("unidentified_tier");
        });
        if item.twice_corrupted {
            misc["corrupted"] = json!({ "option": "true" });
            misc["twice_corrupted"] = json!({ "option": "true" });
        } else {
            misc["corrupted"] = json!({
                "option": if item.corrupted { "true" } else { "false" } });
            misc.as_object_mut().map(|o| o.remove("twice_corrupted"));
        }
        // Protection mins, never exact: a level 20 gem
        // accepts 21, quality 20 accepts above, sockets 3
        // accepts more. Blank box is Any, no key sent.
        if let Some(level) = item.gem_level_filter {
            misc["gem_level"] = json!({ "min": level });
        }
        if let Some(sockets) = item.gem_sockets_filter {
            misc["gem_sockets"] = json!({ "min": sockets });
        }
    }
    // Fractured outside Base item stays a chip: sending
    // fractured=true returned HTTP 400 "Invalid filter:
    // fractured" on Ghoul Chant (v0.1.36). Base item sends
    // fractured_item above, the real misc key.
    // Revealed desecrated searches by its stat. Unrevealed
    // desecrated placeholder is EE2 "Veiled: 1" chip, but it
    // is NOT a trade filter: PC log 2026-12-25 19:32Z, our
    // desecrated=true query matched 2 listings at 4 and 5
    // Chaos ilvl80, while EE2 matched 2 at 1 and 8 Divine
    // ilvl83/82. The pre-desecrated 5-listing pool was
    // 4 Chaos ilvl80, 5 Chaos ilvl80, 1 Divine ilvl80,
    // 1 Divine ilvl83, 8 Divine ilvl82, so EE2's enabled
    // Item Level: 81 chip selects exactly its 2 listings.
    // Live 2026-12-25 v0.4.41: adding Sockets: 2 as a
    // socket filter matched 0 (rune_sockets and
    // total_augment_sockets both 0), while misc ilvl>=81
    // alone matched exactly EE2's 2. Veiled and Sockets
    // chips are information here, ilvl is the filter.
    // Explicit user socket edit still filters below.
    if item.veiled_count > 0 && !is_waystone && !is_wombgift {
        if let Some(il) = item.item_level {
            misc["ilvl"] = json!({ "min": il });
        }
    }
    if item.unidentified {
        misc["identified"] = json!({ "option": "false" });
        // EE2 Unidentified: 2 chip = misc unidentified_tier
        // MIN only, never exact. Live official trade
        // 2026-12-25, Crescent Dagger ilvl82 implicit:
        // exact rare + tier min/max matched 2 (ours),
        // dropping tier matched 5, rarity nonunique with
        // exact tier matched 5, rare + tier min matched 3,
        // and nonunique + tier min matched exactly EE2's 8.
        if let Some(tier) = item.unidentified_tier {
            misc["unidentified_tier"] = json!({ "min": tier });
        }
        if !plain_unidentified_jewel {
            if let Some(il) = item.item_level {
                misc["ilvl"] = json!({ "min": il });
            }
        }
    }
    if item.item_class == "Relics" && item.rarity != "Unique" {
        if let Some(il) = item.item_level {
            if query["filters"]["type_filters"]["filters"].is_null() {
                query["filters"]["type_filters"] =
                    json!({ "filters": {} });
            }
            query["filters"]["type_filters"]["filters"]["ilvl"] =
                json!({ "min": il.min(80) });
        }
    }
    // Quality filter, Guia entry: charm from 10, flask above
    // 20, exceptional equipment above 20 when not rare.
    // Base item is the exception: exceptional quality is
    // base identity even on a rare, so it filters there.
    // Gem quality is the visible editable min box born
    // from 16 up, blank sends nothing.
    if item.is_gem() {
        if let Some(q) = item.gem_quality_filter {
            if query["filters"]["type_filters"]["filters"].is_null() {
                query["filters"]["type_filters"] =
                    json!({ "filters": {} });
            }
            query["filters"]["type_filters"]["filters"]["quality"] =
                json!({ "min": q });
        }
    } else if let Some(q) = quality_filter_min(item, base_mode) {
        if true {
            if query["filters"]["type_filters"]["filters"].is_null() {
                query["filters"]["type_filters"] =
                    json!({ "filters": {} });
            }
            query["filters"]["type_filters"]["filters"]["quality"] =
                json!({ "min": q });
        }
    }
    // Equipment filters: user-chosen minimum rune sockets
    // (Any/0/1/2/3) plus the checked EE2 property rows
    // (defence totals ar/ev/es, block, pdps/edps/dps, aps,
    // crit, spirit). Total defence/DPS is the comparable,
    // not the split flat/inc components: Apocalypse Suit
    // ES841 Q20 min 789 from component tier lows, Eagle
    // Barrier Armour 516 min 505, Grim Keep Evasion 272 min
    // 261 and ES 85 min 82, Bramble Strike Physical DPS 126
    // min 118 (Leonardo 2026-12-26). The old hidden
    // body/helmet/boots defence filter is gone: the row is
    // visible, checked by default and editable, and shield,
    // gloves and bow DPS filter the same way EE2 does.
    // Trade ar/ev/es/pdps mins are Q20-normalized. Keys
    // proven live / EE2 pathofexile-trade mapping; long
    // armour/evasion/energy_shield keys return HTTP 400.
    let mut equipment = json!({});
    // Sockets chip is information by default, never a
    // filter; only the user's typed number filters.
    // Leonardo 2026-12-25: our unidentified filter was
    // right (exact base, rarity, identified=false, tier,
    // ilvl, checked implicit, EE2 marked-label price
    // matched ours), except Crescent Dagger tier 2
    // matched 0 while EE2 marked matched 8. Live official
    // trade same day: the full query with
    // total_augment_sockets>=1 matched 0 with or without
    // implicit/state filters, and 2 without the socket
    // filter. Veiled Ghoul Cry proved the same earlier:
    // socket filter matched 0, ilvl alone matched EE2.
    // Own Normal item: EE2 Sockets chip filters (Barbed
    // Bracers Sockets 2 matched 272; live total_augment_
    // sockets>=2 matched 271). Base mode from a rare/magic
    // item keeps name + ilvl only, and an explicit user
    // socket edit always wins over the item count.
    // More sockets than the class normally carries, or a
    // corrupted item that can no longer change, searches
    // its socket count; an ordinary count stays a chip.
    let base_sockets = base_normal_sockets(&item.item_class);
    // A typed number always wins. Typing 0 means exactly
    // zero sockets, typing more means at least that many.
    // Blank is Any for an ordinary count; extra sockets,
    // a corrupted item and an own Normal base keep their
    // count as identity.
    let typed_socket = item.socket_filter_min.flatten();
    let socket_min = match item.socket_filter_min {
        Some(v) => v,
        None if item.rarity == "Normal" && item.sockets > 0 =>
            Some(item.sockets),
        None if item.sockets > base_sockets
            || (item.corrupted && item.sockets > 0) =>
            Some(item.sockets),
        None => None,
    };
    if let Some(min) = socket_min {
        if crate::parser::supports_sockets(&item.item_class) {
            // Sockets count is total sockets on the item,
            // filled or empty: rune_sockets counts only
            // augmentable (empty) sockets, so a listing
            // with runes inserted would vanish.
            equipment["total_augment_sockets"] =
                if typed_socket == Some(0) {
                    json!({ "min": 0, "max": 0 })
                } else {
                    json!({ "min": min })
                };
            // Has N Sockets implicit is capacity in
            // total_augment_sockets: Leonardo's exceptional
            // 3 socket Serle's Grit matched 45 unidentified
            // copies whose quick view showed 2 physical
            // sockets and Has 3 Sockets. EE2 sends
            // rune_sockets, the empty physical count. An
            // unidentified item carries no runes, so both
            // filters together mean at least min real empty
            // sockets without excluding filled comparables
            // on identified gear.
            if item.unidentified && min > 0
                && item.modifiers.iter().any(|m|
                    crate::parser::is_socket_count_mod(&m.name)) {
                equipment["rune_sockets"] = json!({ "min": min });
            }
        }
    }
    // Checked property rows enter Base item too. Energy
    // Shield 204 marked on the tiara used to stay out of
    // the query, so the checkbox lied (Leonardo photo).
    if item.rarity != "Unique" {
        for pf in item.property_filters.iter().filter(|p| p.enabled) {
            let mut value = json!({});
            if let Some(min) = pf.min { value["min"] = json!(min); }
            if let Some(max) = pf.max { value["max"] = json!(max); }
            if value.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
                equipment[&pf.key] = value;
            }
        }
    }
    if equipment.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
        query["filters"]["equipment_filters"] = json!({ "filters": equipment });
    }
    // Item level is shown as a chip, not a hard filter: an exact ilvl
    // minimum starves listings for ordinary gear.
    let mut unmapped = Vec::new();
    let mut stat_filters: Vec<Value> = Vec::new();
    let mut or_groups: Vec<Value> = Vec::new();
    if let Some(idx) = stats.filter(|_| !item.is_gem()) {
        // Base mode carries every checked row and nothing
        // unchecked. Pseudo totals start unchecked on
        // entering Base item and their rows hide there, so
        // they cannot duplicate the explicit identity.
        let (mut filters, mut groups, missing) = match base_target {
            Some(_) => {
                let mut mods: Vec<crate::parser::Modifier> = item.modifiers.iter()
                    .filter(|m| m.enabled).cloned().collect();
                // Essence identity in Base item is the
                // crafted family. Pseudo keeps the wider
                // explicit comparable pool.
                for m in &mut mods {
                    if m.has_origin(&crate::parser::Origin::Essence) {
                        m.origins.retain(|o| *o != crate::parser::Origin::Essence);
                        if m.origin == crate::parser::Origin::Essence {
                            m.origin = crate::parser::Origin::Crafted;
                        }
                        if !m.origins.contains(&crate::parser::Origin::Crafted) {
                            m.origins.push(crate::parser::Origin::Crafted);
                        }
                    }
                }
                // Pseudo rows hide in Base item, so their
                // old Pseudo flags never enter this query.
                idx.stat_groups_pseudo_for(&mods,
                    false, None, false, None, false, None,
                    false, None, false, None, false, None, &[],
                    &format!("{}|{}", item.item_class, item.base), false)
            }
            // Unique searches explicit variable rolls only,
            // never pseudo totals (Doryani's Prototype EE2
            // matched 205 on explicit Life / Lightning
            // Resistance; pseudo Life plus -33% total
            // Elemental Resistance at min 0 matched 3).
            None if item.rarity == "Unique" => idx
                .stat_groups_pseudo_for(&item.modifiers,
                    false, None, false, None, false, None,
                    false, None, false, None, false, None,
                    &[], &format!("{}|{}", item.item_class, item.base), false),
            None => idx.stat_groups_pseudo_for(&item.modifiers,
                item.pseudo_resistance_enabled, item.pseudo_resistance_min,
                item.pseudo_mana_enabled, item.pseudo_mana_min,
                item.pseudo_es_enabled, item.pseudo_es_min,
                item.pseudo_life_enabled, item.pseudo_life_min,
                item.pseudo_chaos_enabled, item.pseudo_chaos_min,
                item.pseudo_movement_enabled, item.pseudo_movement_min,
                &[("Strength", item.pseudo_strength_enabled,
                   item.pseudo_strength_min),
                  ("Dexterity", item.pseudo_dexterity_enabled,
                   item.pseudo_dexterity_min),
                  ("Intelligence", item.pseudo_intelligence_enabled,
                   item.pseudo_intelligence_min)],
                &item.item_class, true),
        };
        if base_mode {
            // Special-origin identity in Base item: when the
            // exact fractured, desecrated or crafted family
            // exists, the explicit twin leaves the OR group.
            // Pseudo keeps the wider comparable pool.
            for group in &mut groups {
                let Some(filters) = group["filters"].as_array_mut()
                else { continue };
                let mut exact: Vec<Value> = filters.iter().filter(|f| {
                    f["id"].as_str().map(|id|
                        id.starts_with("fractured.")
                        || id.starts_with("desecrated.")
                        || id.starts_with("crafted."))
                        .unwrap_or(false)
                }).cloned().collect();
                // Essence turned crafted above can still
                // carry its fractured twin from the origin
                // preference list. Crafted identity wins.
                if exact.iter().any(|f| f["id"].as_str()
                    .map(|id| id.starts_with("crafted."))
                    .unwrap_or(false)) {
                    exact.retain(|f| f["id"].as_str()
                        .map(|id| id.starts_with("crafted."))
                        .unwrap_or(false));
                }
                if !exact.is_empty()
                    && exact.len() < filters.len() {
                    *filters = exact;
                }
            }
            // A count group with one exact filter is just
            // an AND filter. Merging it keeps a strong
            // Ghoul base under the anonymous complexity
            // limit more often, with no relaxation.
            let mut merged_groups = Vec::new();
            for group in groups.drain(..) {
                let single = group["filters"].as_array()
                    .filter(|f| f.len() == 1)
                    .and_then(|f| f.first()).cloned();
                if let Some(filter) = single {
                    filters.push(filter);
                } else {
                    merged_groups.push(group);
                }
            }
            groups = merged_groups;
        }
        unmapped = missing.into_iter()
            .filter(|name| !crate::parser::is_socket_count_mod(name))
            .collect();
        or_groups = groups;
        // Granted skill differential: always starts unchecked,
        // the user checks it to search the exact skill and
        // level (belt Purity of Ice). Base mode never forces
        // it. Gems grant themselves and already search exact type.
        if item.grants_skill_enabled
            && !item.item_class.contains("Gems") {
            if let Some(skill) = &item.grants_skill {
                match idx.granted_skill_filter(skill, item.grants_skill_level) {
                    Some(f) => filters.push(f),
                    None => unmapped.push(match item.grants_skill_level {
                        Some(l) => format!("Grants Skill: Level {l} {skill}"),
                        None => format!("Grants Skill: {skill}"),
                    }),
                }
            }
        }
        stat_filters = filters;
    }
    // Pseudo modifier count (EE2 "8 Modifiers" PSEUDO row) is a
    // stat filter, not a map filter; it applies with or without
    // a stat index since the id is fixed official data.
    for st in item.waystone_stats.iter().filter(|st| st.enabled
        && st.key.starts_with("pseudo.")) {
        let mut value = json!({});
        if let Some(min) = st.min { value["min"] = json!(min); }
        if let Some(max) = st.max { value["max"] = json!(max); }
        stat_filters.push(json!({ "id": st.key, "value": value,
            "disabled": false }));
    }
    // Empty Modifier exact count for Magic and Rare,
    // modifier-allowed included. Without it a base with
    // crafting room mixes with a full base at another
    // price. Zero stays zero, no hidden relaxation.
    if base_mode {
        if let Some((id, count, _label, exact)) =
            base_empty_modifier(item) {
            let mut value = json!({ "min": count });
            if exact { value["max"] = json!(count); }
            stat_filters.push(json!({ "id": id,
                "value": value,
                "disabled": false }));
        }
    }
    if !stat_filters.is_empty() {
        query["stats"][0]["filters"] = json!(stat_filters);
    }
    if !or_groups.is_empty() {
        let mut groups = vec![query["stats"][0].clone()];
        groups.extend(or_groups);
        query["stats"] = json!(groups);
    }
    // EE2 Elemental DPS chips (Miracle Fang, Leonardo
    // 2026-12-26): Fire + Lightning selected adds a NOT
    // group excluding flat Cold Damage, Any excludes
    // nothing. Right-click type-only keeps the NOT group
    // while the edps number itself stays out. The chips
    // stay live in Base item, a checkbox must never lie.
    {
        if let (Some(idx), Some(edps)) = (stats,
            item.property_filters.iter().find(|p| p.key == "edps")) {
            if (edps.enabled || edps.elemental_type_only)
                && !edps.elemental_any
                && !edps.elemental_types.is_empty()
                && edps.elemental_types.len() < 3 {
                let not_filters = idx.elemental_damage_not_filters(
                    &edps.elemental_types);
                if !not_filters.is_empty() {
                    if let Some(groups) = query["stats"].as_array_mut() {
                        groups.push(json!({ "type": "not", "filters": not_filters }));
                    }
                }
            }
        }
    }
    // A grenade-only crossbow base is worth another price:
    // a category crossbow search never mixes it in, unless
    // the item itself is that base.
    if query["filters"]["type_filters"]["filters"]["category"]["option"]
        == "weapon.crossbow"
        && !item.base.contains("Trarthan Cannon") {
        if let Some(groups) = query["stats"].as_array_mut() {
            groups.push(json!({ "type": "not", "filters": [
                { "id": "implicit.stat_3663551379",
                  "value": {}, "disabled": false }] }));
        }
    }
    // Empty filter groups never send (waystone misc).
    if let Some(groups) = query["filters"].as_object_mut() {
        groups.retain(|_, g| g["filters"].as_object()
            .map(|f| !f.is_empty()).unwrap_or(true));
    }
    (json!({ "query": query, "sort": { "price": "asc" } }), unmapped)
}

pub fn open_in_trade_url(league: &str, search_id: &str) -> String {
    format!("{TRADE_BASE}/trade2/search/poe2/{}/{}", urlencode(league), search_id)
}

pub fn urlencode(s: &str) -> String { s.replace(' ', "%20") }

/// Plain total info, Leonardo v0.1.22: never "showing cheapest",
/// that framing hid that a broadened pool was pricing the item.
pub fn matched_count_label(total: u64) -> String {
    if total >= 10_000 { "10000+".into() }
    else { total.to_string() }
}

pub fn total_label(total: u64, _shown: usize) -> String {
    format!("{} listings", matched_count_label(total))
}
/// Progressive live-search event. Listings may arrive before
/// extra pages finish, but this never carries an estimate:
/// Suggested waits for the complete current sample.
#[derive(Clone)]
pub struct SearchProgress {
    pub id: String,
    pub total: u64,
    pub listings: Vec<Listing>,
    pub sample_fetched: usize,
    pub complete_sample: bool,
    /// Rate pair that priced these listings. Conversion in
    /// the UI must use this same pair, never a fresh Exalted
    /// rate beside a stale Chaos rate (Steel Panorama
    /// 2026-12-30: header 368 Exalted, conversion still at
    /// an old 25.7 Chaos per Divine).
    pub divine_in_exalted: f64,
    pub chaos_per_divine: f64,
}
pub fn should_publish_first_page(need_more: bool, fetched: usize,
                                 available: usize) -> bool {
    need_more && fetched > 0 && fetched < available
}
#[derive(Clone)]
pub struct SearchResult { pub simplified: bool, pub id: String, pub listings: Vec<Listing>, pub total: u64, pub unmapped: Vec<String>, pub relaxed: u8,
    /// Stage 2: exact base had zero, these are category similars
    /// with the SAME checked stats (Leonardo v0.1.26). Labelled
    /// Similar items in UI, never a cheapest pool.
    pub similar: bool,
    /// Currency dedicated price: (amount, currency id) approx
    /// from poe.ninja cached rates, no listings forced.
    pub currency_price: Option<(f64, String)>,
    pub currency_icon_url: Option<String>,
    /// True when listings came from a no-stat generic search (base
    /// only). Generic listings must never become a suggested price:
    /// Fate Nail (>1 Divine) suggested 1 Regal from generic Pearl
    /// Rings. UI shows no similar listings instead.
    pub generic: bool,
    /// True when at least one fetch or exchange page failed
    /// while others landed: the sample priced the item but
    /// is not the complete current sample, and the UI must
    /// say so instead of reading plain Live (audit
    /// 2026-12-28, extra page failure was silent).
    pub sample_incomplete: bool,
    /// Rate pair that priced these listings, same contract
    /// as SearchProgress: header, conversion, ordering and
    /// Suggested all read one snapshot.
    pub divine_in_exalted: f64,
    pub chaos_per_divine: f64 }
/// Incomplete only when a page failed beside pages that
/// landed. Every page failing is an error or fallback,
/// never a partial sample claim.
pub fn sample_incomplete(failed_pages: usize, ok_pages: usize) -> bool {
    failed_pages > 0 && ok_pages > 0
}

/// Generic = no stat filters while the item has enabled mods.
pub fn is_generic_body(item: &Item, body: &Value) -> bool {
    !item.base_item_enabled && item.rarity != "Normal"
        && (item.modifiers.iter().any(|m| m.enabled)
        || item.waystone_stats.iter().any(|st| st.enabled)
        || (item.grants_skill_enabled && item.grants_skill.is_some()))
        && body["query"]["stats"][0]["filters"].as_array().map(|a| a.is_empty()).unwrap_or(true)
        && body["query"]["filters"]["map_filters"]["filters"].as_object()
            .map(|o| o.keys().all(|k| k == "map_tier")).unwrap_or(true)
        && body["query"]["filters"]["equipment_filters"]["filters"].as_object()
            .map(|o| o.is_empty()).unwrap_or(true)
        && item.rarity != "Unique"
}

fn body_summary(body: &Value) -> String {
    let q = &body["query"];
    let ids: Vec<String> = q["stats"][0]["filters"].as_array().map(|a| a.iter()
        .map(|f| format!("{}>={}", f["id"].as_str().unwrap_or("?"),
            f["value"]["min"].as_f64().map(|v| v.to_string()).unwrap_or_else(|| "-".into())))
        .collect()).unwrap_or_default();
    format!("type={} category={} name={} status={} stats=[{}] filters={}",
        q["type"].as_str().unwrap_or("-"),
        q["filters"]["type_filters"]["filters"]["category"]["option"].as_str().unwrap_or("-"),
        q["name"].as_str().unwrap_or("-"),
        q["status"]["option"].as_str().unwrap_or("-"), ids.join(","),
        q["filters"].to_string())
}

/// Stage-2 body: same checked stats, exact type swapped for the
/// item category. None when stage 1 was not exact-base or no
/// category/stats, so similars never widen a generic pool.
pub fn similar_body(item: &Item, body: &Value) -> Option<Value> {
    if item.rarity == "Unique" || item.waystone_tier.is_some()
        || is_tablet(item) { return None; }
    let cat = category_trade_id(&item.item_class)?;
    if body["query"].get("type").is_none() { return None; }
    if body["query"]["stats"][0]["filters"].as_array().map(|a| a.is_empty()).unwrap_or(true) { return None; }
    let mut b = body.clone();
    if let Some(q) = b["query"].as_object_mut() { q.remove("type"); }
    b["query"]["filters"]["type_filters"]["filters"]["category"] =
        json!({ "option": cat });
    Some(b)
}
/// Fallback display denomination, unified with the general
/// display rule (Divine from 2, Chaos only for tiny values,
/// Exalted between), so the currency route and the gear
/// route never disagree on magnitude thresholds.
pub fn currency_display_price(divine_per_unit: f64, divine_in_exalted: f64)
    -> Option<(f64, String)> {
    currency_display_price_market(divine_per_unit, divine_in_exalted, 0.0, None)
}

/// Fallback denomination follows the market when live offers
/// inside the sanity band mostly pay in one currency: an
/// item negotiating in Chaos reads in Chaos even when the
/// poe.ninja reference ends up pricing it. Without a market
/// signal the unified magnitude rule decides.
pub fn currency_display_price_market(divine_per_unit: f64,
    divine_in_exalted: f64, chaos_per_divine: f64,
    market_currency: Option<&str>) -> Option<(f64, String)> {
    if divine_per_unit <= 0.0 { return None; }
    match market_currency {
        Some("chaos") if chaos_per_divine > 0.0 => {
            return Some((divine_per_unit * chaos_per_divine, "chaos".into()));
        }
        Some("exalted") if divine_in_exalted > 0.0 => {
            return Some((divine_per_unit * divine_in_exalted, "exalted".into()));
        }
        Some("divine") => return Some((divine_per_unit, "divine".into())),
        _ => {}
    }
    let d = crate::pricing::display_price(
        divine_per_unit, divine_in_exalted, chaos_per_divine);
    Some((d.amount, d.currency))
}

/// Dominant payment currency among fulfillable offers inside
/// the sanity band around the reference. None on a tie or
/// with no usable offer, so magnitude decides instead.
pub fn dominant_offer_currency(listings: &[Listing],
    reference: f64) -> Option<String> {
    if reference <= 0.0 { return None; }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for l in listings.iter().filter(|l| l.price_divine > 0.0
        && l.stock >= l.bulk_want.max(1.0)
        && l.price_divine >= 0.5 * reference
        && l.price_divine <= 2.0 * reference) {
        let cur = canonical_currency_id(&l.currency);
        if let Some(e) = counts.iter_mut().find(|e| e.0 == cur) {
            e.1 += 1;
        } else { counts.push((cur, 1)); }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    match counts.as_slice() {
        [(cur, n), (_, m), ..] if n > m => Some(cur.clone()),
        [(cur, _)] => Some(cur.clone()),
        _ => None,
    }
}


/// Divine in Exalted and Chaos per Divine derived from the
/// poe.ninja rates map (Divine per unit), falling back to
/// the saved settings rate per currency. Lets a search use
/// the parallel rates map instead of waiting serially on a
/// separate poe.ninja call before the GGG POST. Pure.
pub fn rates_divine_chaos(rates: &CurrencyRates,
    fallback_divine_in_exalted: f64, fallback_chaos_per_divine: f64)
    -> (f64, f64) {
    // Atomic pair: a fresh Exalted rate beside a stale
    // Chaos rate breaks the Divine/Exalted/Chaos triangle
    // on screen. Both fresh from this map, or the saved
    // pair whole, never a mix of two snapshots.
    match (rates.get("exalted").copied().filter(|r| *r > 0.0),
           rates.get("chaos").copied().filter(|r| *r > 0.0)) {
        (Some(exalted), Some(chaos)) => (1.0 / exalted, 1.0 / chaos),
        _ => (fallback_divine_in_exalted, fallback_chaos_per_divine),
    }
}
fn search_and_fetch(league: &str, body: &Value, divine_in_exalted: f64,
                    chaos_per_divine: f64, rates: &CurrencyRates)
    -> Result<(String, u64, Vec<Listing>), TradeError> {
    let TradeResponse { status, body: v, retry_after_secs } = trade_post_json(&search_url(league), body)?;
    if !(200..300).contains(&status) { return Err(http_error_status(status, &v, "search", retry_after_secs)); }
    let id = v["id"].as_str().unwrap_or_default().to_string();
    let total = v["total"].as_u64().unwrap_or(0);
    let ids: Vec<String> = v["result"].as_array().map(|a| a.iter().take(FETCH_SAMPLE_IDS)
        .filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if ids.is_empty() { return Ok((id, total, vec![])); }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0);
    // Both pages at once, same requests and same order as
    // the serial loop, one round trip less (Verisium gems).
    let pages: Vec<Vec<String>> = ids.chunks(FETCH_MAX_IDS)
        .map(|c| c.to_vec()).collect();
    let responses: Vec<Result<TradeResponse, TradeError>> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = pages.iter().map(|chunk| {
                let url = fetch_url(chunk, &id);
                scope.spawn(move || trade_fetch_json_parallel(&url, false))
            }).collect();
            handles.into_iter().map(|h| h.join()
                .unwrap_or_else(|_| Err(TradeError::Network(
                    "fetch thread".into())))).collect()
        });
    let mut listings = Vec::new();
    for resp in responses {
        let TradeResponse { status: fs, body: fv, retry_after_secs } = resp?;
        if !(200..300).contains(&fs) { return Err(http_error_status(fs, &fv, "fetch", retry_after_secs)); }
        listings.extend(parse_fetch_listings_rated(
            &fv, divine_in_exalted, chaos_per_divine, now, rates).0);
    }
    Ok((id, total, listings))
}
/// Grouped seller counts from fetch bodies without parsing
/// every listing item. The old provisional parse rebuilt
/// mods, tiers, origins and ranges for all fetched rows,
/// then final parsing did it again before price_ready.
fn fetch_grouped_counts(bodies: &[Value]) -> Vec<u32> {
    let mut rows: Vec<Listing> = Vec::new();
    for body in bodies {
        let Some(result) = body["result"].as_array() else { continue };
        for r in result.iter().filter(|r| !r.is_null()) {
            let listing = &r["listing"];
            let amount = listing["price"]["amount"].as_f64().unwrap_or(0.0);
            let currency = canonical_currency_id(
                listing["price"]["currency"].as_str().unwrap_or(""));
            if amount <= 0.0 || currency.is_empty() { continue; }
            rows.push(Listing {
                price_divine: 0.0, amount, currency,
                age_minutes: 0.0, instant_buyout: false,
                in_demand: false, gone: false,
                seller: listing["account"]["name"].as_str()
                    .unwrap_or("").into(),
                stock: 0.0, count: 1, bulk_have: 0.0,
                bulk_want: 0.0, id: String::new(),
                icon: String::new(), item: Default::default(),
                hideout_token: String::new(),
            });
        }
    }
    crate::pricing::grouped_counts(&rows)
}
fn fetch_page_rows(body: &Value) -> usize {
    body["result"].as_array().map(|rows| rows.iter()
        .filter(|r| !r.is_null()
            && r["listing"]["price"]["amount"].as_f64()
                .is_some_and(|a| a > 0.0)
            && !r["listing"]["price"]["currency"].as_str()
                .unwrap_or("").is_empty()).count()).unwrap_or(0)
}
/// GGG sort price asc ranks by its own currency worth,
/// which can disagree with our atomic conversion. When
/// the first sample mixes denominations and converted
/// order diverges from fetch order, or a row has no
/// reliable rate beside priced rows, one extra pair of
/// pages makes the cheapest-20 sample sufficient instead
/// of trusting the first 20 ids. Capped at 40 fetched,
/// extra pages ride the rate limit pacing as fetch-extra.
fn needs_converted_sample(bodies: &[Value], fetched: usize,
    total_ids: usize, divine_in_exalted: f64,
    chaos_per_divine: f64, rates: &CurrencyRates) -> bool {
    if fetched >= FETCH_SAMPLE_IDS * 2 || fetched >= total_ids {
        return false;
    }
    let mut currencies: Vec<String> = Vec::new();
    let mut converted: Vec<Option<f64>> = Vec::new();
    for body in bodies {
        let Some(result) = body["result"].as_array() else { continue };
        for r in result.iter().filter(|r| !r.is_null()) {
            let listing = &r["listing"];
            let amount = listing["price"]["amount"].as_f64().unwrap_or(0.0);
            let currency = canonical_currency_id(
                listing["price"]["currency"].as_str().unwrap_or(""));
            if amount <= 0.0 || currency.is_empty() { continue; }
            if !currencies.contains(&currency) {
                currencies.push(currency.clone());
            }
            converted.push(currency_price_divine(&currency, amount,
                divine_in_exalted, chaos_per_divine, rates)
                .filter(|p| p.is_finite() && *p > 0.0));
        }
    }
    if currencies.len() < 2 { return false; }
    let priced: Vec<f64> = converted.iter().flatten().copied().collect();
    if priced.is_empty() { return false; }
    if priced.len() < converted.len() { return true; }
    priced.windows(2).any(|w| w[0] > w[1] * 1.000_001)
}
fn comparable_usable(item: &Item, listings: &[Listing]) -> usize {
    crate::pricing::comparable_listings(item, listings).iter()
        .filter(|l| l.price_divine > 0.0).count()
}
pub fn simplify_body(body: &Value) -> Value {
    let mut b = body.clone();
    if let Some(groups) = b["query"]["stats"].as_array_mut() {
        let mut out = Vec::new();
        for g in groups.drain(..) {
            if g["type"] == "count" {
                // Keep origin equivalence: count min 1 over
                // every origin is the same OR, only the outer
                // complexity changes. First-filter-only
                // silently narrowed the market.
                let filters: Vec<Value> = g["filters"].as_array()
                    .map(|a| a.iter().filter(|f| f["disabled"] != true)
                        .cloned().collect()).unwrap_or_default();
                if !filters.is_empty() {
                    out.push(json!({"type":"count","value":{"min":1},
                        "filters":filters}));
                }
            } else if g["type"] == "and" {
                let filters: Vec<Value> = g["filters"].as_array().map(|a| a.iter().filter(|f| f["disabled"] != true).cloned().collect()).unwrap_or_default();
                out.push(json!({"type":"and","filters":filters}));
            } else { out.push(g); }
        }
        // merge and groups into first
        let mut merged = Vec::new(); let mut rest = Vec::new();
        for g in out { if g["type"]=="and" { if let Some(a)=g["filters"].as_array() { merged.extend(a.iter().cloned()); } } else { rest.push(g); } }
        let mut groups2 = vec![json!({"type":"and","filters":merged})]; groups2.extend(rest); *groups = groups2;
    }
    b
}
pub fn search(league: &str, item: &Item, divine_in_exalted: f64, chaos_per_divine: f64)
    -> Result<SearchResult, TradeError> {
    search_with_progress(league, item, divine_in_exalted,
        chaos_per_divine, &mut |_| {})
}
/// Cooperative cancellation checkpoint between GGG
/// requests. In-flight HTTP cannot abort, but a replaced
/// generation never starts the next POST, fetch pair,
/// extra page or exchange page (audit 2026-12-28).
pub fn cancel_checkpoint(cancel: &dyn Fn() -> bool)
    -> Result<(), TradeError> {
    if cancel() { Err(TradeError::Cancelled) } else { Ok(()) }
}
pub fn search_with_progress(league: &str, item: &Item,
    divine_in_exalted: f64, chaos_per_divine: f64,
    progress: &mut dyn FnMut(SearchProgress))
    -> Result<SearchResult, TradeError> {
    search_with_progress_cancel(league, item, divine_in_exalted,
        chaos_per_divine, progress, &|| false)
}
/// Identical query already in flight: the second Ctrl+D joins
/// the first search instead of spending a second search plus
/// fetch sample on the same item and filters. The flight is
/// removed the moment it lands, so a later Ctrl+D is always a
/// fresh live search. No result cache exists after completion.
struct SearchFlight {
    followers: std::sync::atomic::AtomicUsize,
    latest_progress: std::sync::Mutex<Option<SearchProgress>>,
    result: std::sync::Mutex<Option<Result<SearchResult, TradeError>>>,
    ready: std::sync::Condvar,
}
impl SearchFlight {
    fn new() -> Self {
        Self {
            followers: std::sync::atomic::AtomicUsize::new(0),
            latest_progress: std::sync::Mutex::new(None),
            result: std::sync::Mutex::new(None),
            ready: std::sync::Condvar::new(),
        }
    }
}
fn search_flights() -> &'static std::sync::Mutex<
    std::collections::HashMap<String, std::sync::Arc<SearchFlight>>> {
    static FLIGHTS: std::sync::OnceLock<std::sync::Mutex<
        std::collections::HashMap<String, std::sync::Arc<SearchFlight>>>> =
        std::sync::OnceLock::new();
    FLIGHTS.get_or_init(|| std::sync::Mutex::new(
        std::collections::HashMap::new()))
}
fn search_flight_key(league: &str, item: &Item) -> String {
    // Full serialized item: name, base, rarity, every modifier
    // enabled state and Min/Max, pseudo rows and filter fields.
    // Same key means the same query inputs, never a hash guess.
    format!("{league}\n{}", serde_json::to_string(item)
        .unwrap_or_else(|_| format!("{}|{}", item.name, item.base)))
}
fn wait_search_flight(flight: &SearchFlight,
                      progress: &mut dyn FnMut(SearchProgress),
                      cancel: &dyn Fn() -> bool)
    -> Result<SearchResult, TradeError> {
    let mut sent: Option<(String, u64, usize, usize, bool)> = None;
    loop {
        if cancel() {
            flight.followers.fetch_sub(1,
                std::sync::atomic::Ordering::SeqCst);
            return Err(TradeError::Cancelled);
        }
        {
            let result_guard = flight.result.lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(result) = &*result_guard {
                let result = result.clone();
                drop(result_guard);
                // Final progress may have landed beside the
                // result. Replay it once before returning so
                // the follower surface matches the leader.
                let latest = flight.latest_progress.lock()
                    .unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(latest) = latest {
                    let mark = (latest.id.clone(), latest.total,
                        latest.sample_fetched, latest.listings.len(),
                        latest.complete_sample);
                    if sent.as_ref() != Some(&mark) {
                        progress(latest);
                    }
                }
                flight.followers.fetch_sub(1,
                    std::sync::atomic::Ordering::SeqCst);
                return result;
            }
        }
        let latest = flight.latest_progress.lock()
            .unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(latest) = latest {
            let mark = (latest.id.clone(), latest.total,
                latest.sample_fetched, latest.listings.len(),
                latest.complete_sample);
            if sent.as_ref() != Some(&mark) {
                sent = Some(mark);
                progress(latest);
            }
        }
        let result = flight.result.lock()
            .unwrap_or_else(|e| e.into_inner());
        if result.is_none() {
            let _ = flight.ready.wait_timeout(result,
                std::time::Duration::from_millis(25))
                .unwrap_or_else(|e| e.into_inner());
        }
    }
}
pub fn search_with_progress_cancel(league: &str, item: &Item,
    divine_in_exalted: f64, chaos_per_divine: f64,
    progress: &mut dyn FnMut(SearchProgress),
    cancel: &dyn Fn() -> bool)
    -> Result<SearchResult, TradeError> {
    cancel_checkpoint(cancel)?;
    let key = search_flight_key(league, item);
    let (flight, leader) = {
        let mut flights = search_flights().lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = flights.get(&key) {
            existing.followers.fetch_add(1,
                std::sync::atomic::Ordering::SeqCst);
            (existing.clone(), false)
        } else {
            let flight = std::sync::Arc::new(SearchFlight::new());
            flights.insert(key.clone(), flight.clone());
            (flight, true)
        }
    };
    if !leader {
        crate::log::log(&format!(
            "trade search dedupe joined in-flight identical query item={} league={league}",
            item.name));
        return wait_search_flight(&flight, progress, cancel);
    }
    let flight_progress = flight.clone();
    let mut leader_progress = |update: SearchProgress| {
        *flight_progress.latest_progress.lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(update.clone());
        flight_progress.ready.notify_all();
        progress(update);
    };
    // The leader generation may be superseded by the follower
    // Ctrl+D itself. While a follower still wants this exact
    // result, the leader must not cancel it away.
    let flight_cancel = flight.clone();
    let leader_cancel = || cancel()
        && flight_cancel.followers.load(
            std::sync::atomic::Ordering::SeqCst) == 0;
    let result = std::panic::catch_unwind(
        std::panic::AssertUnwindSafe(|| {
            search_with_progress_cancel_inner(league, item,
                divine_in_exalted, chaos_per_divine,
                &mut leader_progress, &leader_cancel)
        }))
        .unwrap_or_else(|_| Err(TradeError::Network(
            "search worker panicked".into())));
    {
        let mut flights = search_flights().lock()
            .unwrap_or_else(|e| e.into_inner());
        if flights.get(&key).is_some_and(|f| std::sync::Arc::ptr_eq(f, &flight)) {
            flights.remove(&key);
        }
    }
    *flight.result.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(result.clone());
    flight.ready.notify_all();
    result
}
fn search_with_progress_cancel_inner(league: &str, item: &Item,
    divine_in_exalted: f64, chaos_per_divine: f64,
    progress: &mut dyn FnMut(SearchProgress),
    cancel: &dyn Fn() -> bool)
    -> Result<SearchResult, TradeError> {
    cancel_checkpoint(cancel)?;
    if is_currency_item(item) {
        return exchange_search_cancel(league, item,
            divine_in_exalted, chaos_per_divine, cancel);
    }
    let t0 = std::time::Instant::now();
    let stats = load_stat_index();
    let t_stats = t0.elapsed().as_millis();
    // Rates only convert fetched listing currencies, the
    // search POST does not need them. Fetch in parallel
    // with the POST instead of serially before it: first
    // search of a session used to wait on poe.ninja before
    // GGG even saw the query.
    let (rates_tx, rates_rx) = std::sync::mpsc::channel();
    {
        let league = league.to_string();
        std::thread::spawn(move || {
            let _ = rates_tx.send(fetch_currency_rates_map(&league));
        });
    }
    let mut rates_rx = Some(rates_rx);
    let mut rates_ready: Option<std::sync::Arc<CurrencyRates>> = None;
    crate::log::log(&format!("trade timing phase=prepare stats_ms={t_stats} rates=parallel"));
    crate::log::log(&format!("trade search item={} base={} rarity={} corrupted={} mods_enabled={} stats_index={}",
        item.name, item.base, item.rarity, item.corrupted,
        item.modifiers.iter().filter(|m| m.enabled).count(),
        stats.as_ref().map(|s| s.len()).unwrap_or(0)));
    // EE2 exactly (Leonardo v0.1.22): ONE query with the default
    // enabled filters and mins as shown in the checkboxes. No
    // auto-relax, no silently dropping key mods, no broad pool.
    // Zero means zero and no price; the user unchecks a modifier
    // and presses Search, like Exiled Exchange.
    // Lineage supports trade on the Currency Exchange:
    // Lundara's Gale, Rakiata's Flow, Garukhan's Resolve and
    // Atalui's Bloodletting price from the poe.ninja
    // LineageSupportGems exchange overview (rates map),
    // while the table below stays instant gem listings like
    // EE2. A normal gem has no exchange row and no price is
    // invented for it.
    let (body, unmapped) = search_body_with_stats(item, stats.as_deref());
    crate::log::log(&format!("trade search single query path=/api/trade2/search/poe2/{} {} query_bytes={}",
        urlencode(league), body_summary(&body), body.to_string().len()));
    let t_attempt = std::time::Instant::now();
    let mut simplified = false;
    cancel_checkpoint(cancel)?;
    let mut resp = trade_post_json(&search_url(league), &body)?;
    if !(200..300).contains(&resp.status) && resp.body.to_string().to_lowercase().contains("too complex") {
        simplified = true;
        crate::log::log("trade search too complex, retry simplified disclosed");
        cancel_checkpoint(cancel)?;
        resp = trade_post_json(&search_url(league), &simplify_body(&body))?;
    }
    let TradeResponse { status, body: v, retry_after_secs } = resp;
    crate::log::log(&format!("trade timing phase=search ms={}", t_attempt.elapsed().as_millis()));
    // Rates join AFTER the fetch pages land, never before:
    // cold cache poe.ninja takes about a second, up to the
    // 3s type timeout, and joining here made the fetch wait
    // on it in series after the POST, the 5s search Leonardo
    // felt. Fetch needs no rates, only parsing does.
    let join_rates = |rx: &mut Option<std::sync::mpsc::Receiver<std::sync::Arc<CurrencyRates>>>,
                          ready: &mut Option<std::sync::Arc<CurrencyRates>>| {
        if let Some(rates) = ready.take() {
            crate::log::log("trade timing phase=rates_wait ms=0");
            return rates;
        }
        let t = std::time::Instant::now();
        let rates = rx.take().and_then(|r| r.recv().ok())
            .unwrap_or_else(|| std::sync::Arc::new(CurrencyRates::new()));
        crate::log::log(&format!(
            "trade timing phase=rates_wait ms={}",
            t.elapsed().as_millis()));
        rates
    };
    if !(200..300).contains(&status) {
        return Err(http_error_status(status, &v, "search", retry_after_secs));
    }
    let id = v["id"].as_str().unwrap_or_default().to_string();
    let total = v["total"].as_u64().unwrap_or(0);
    let ids: Vec<String> = v["result"].as_array().map(|a| a.iter().take(100)
        .filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    crate::log::log(&format!("trade search http={status} total={total} result_ids={} unmapped={}",
        ids.len(), unmapped.len()));
    progress(SearchProgress { id: id.clone(), total,
        listings: Vec::new(), sample_fetched: 0,
        complete_sample: total == 0 || ids.is_empty(),
        divine_in_exalted, chaos_per_divine });
    if total == 0 || ids.is_empty() {
        // One search only, fetch 10 (Leonardo v0.1.31): exact+
        // similar double query spent budget and 429'd. Zero is
        // zero until filters change and Search is pressed.
        crate::log::log(&format!("trade timing phase=done_zero total_ms={}", t0.elapsed().as_millis()));
        let (gem_exchange_price, pair) = if item.is_gem() {
            let rates = join_rates(&mut rates_rx, &mut rates_ready);
            let pair = rates_divine_chaos(&rates,
                divine_in_exalted, chaos_per_divine);
            (gem_exchange_id(item)
                .and_then(|id| rates.get(&id).copied())
                .filter(|per| *per > 0.0)
                .and_then(|per| currency_display_price(per, pair.0)), pair)
        } else { (None, (divine_in_exalted, chaos_per_divine)) };
        return Ok(SearchResult { simplified, id, listings: vec![], total, unmapped,
            relaxed: 0, similar: false, currency_price: gem_exchange_price,
            currency_icon_url: None, generic: is_generic_body(item, &body),
            sample_incomplete: false,
            divine_in_exalted: pair.0, chaos_per_divine: pair.1 });
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0);
    crate::log::log(&format!(
        "trade fetch sample={} of total={total} in chunks of {FETCH_MAX_IDS} path=/api/trade2/fetch/<ids>?query={}&realm=poe2", ids.len(), id));
    let t_fetch = std::time::Instant::now();
    // First two pages together, then one page at a time
    // while one seller fills the list (grouped rows under
    // 10, or under 7 rows with at most 2 copies), up to
    // 100 fetched. A failed extra page just ends it; the
    // first pages failing is a real error.
    let mut bodies: Vec<Value> = Vec::new();
    let mut fstatus = 200u16;
    let first = ids.len().min(FETCH_SAMPLE_IDS);
    // Pages two at a time in parallel like EE2, first pair
    // and every extra pair while one seller fills the list:
    // same page count ceiling, half the round trips of the
    // old serial extra pages, which stacked seconds when
    // grouped rows stayed under 10 up to 100 fetched.
    let mut fetched = 0usize;
    let mut failed_pages = 0usize;
    let mut first_pair = true;
    let mut converted_sample_extra = false;
    loop {
        cancel_checkpoint(cancel)?;
        let want = if first_pair { first } else { FETCH_MAX_IDS * 2 };
        let end = (fetched + want).min(ids.len());
        if fetched >= end { break; }
        let pages: Vec<Vec<String>> = ids[fetched..end]
            .chunks(FETCH_MAX_IDS).map(|c| c.to_vec()).collect();
        let responses: Vec<Result<TradeResponse, TradeError>> =
            std::thread::scope(|scope| {
                let handles: Vec<_> = pages.iter().map(|chunk| {
                    let url = fetch_url(chunk, &id);
                    scope.spawn(move || trade_fetch_json_parallel(&url, !first_pair))
                }).collect();
                handles.into_iter().map(|h| h.join()
                    .unwrap_or_else(|_| Err(TradeError::Network(
                        "fetch thread".into())))).collect()
            });
        let mut page_rows = 0usize;
        let mut first_error: Option<TradeError> = None;
        for resp in responses {
            if first_pair {
                match resp {
                    Ok(TradeResponse { status, body: fv, retry_after_secs }) => {
                        fstatus = status;
                        if (200..300).contains(&status) {
                            page_rows += fetch_page_rows(&fv);
                            bodies.push(fv);
                        } else {
                            failed_pages += 1;
                            if first_error.is_none() {
                                first_error = Some(http_error_status(
                                    status, &fv, "fetch", retry_after_secs));
                            }
                        }
                    }
                    Err(e) => {
                        failed_pages += 1;
                        if first_error.is_none() {
                            first_error = Some(e);
                        }
                    }
                }
            } else {
                // A failed extra page ends paging, and the
                // result carries sample_incomplete so the
                // price never reads as a complete sample.
                let Ok(TradeResponse { status, body: fv, .. }) = resp
                    else { failed_pages += 1; continue };
                if !(200..300).contains(&status) {
                    failed_pages += 1; continue;
                }
                fstatus = status;
                page_rows += fetch_page_rows(&fv);
                bodies.push(fv);
            }
        }
        if first_pair && bodies.is_empty() {
            if let Some(e) = first_error { return Err(e); }
        }
        let was_first_pair = first_pair;
        fetched = end;
        first_pair = false;
        if page_rows == 0 { break; }
        if rates_ready.is_none() {
            if let Some(rx) = &rates_rx {
                if let Ok(rates) = rx.try_recv() {
                    rates_ready = Some(rates);
                }
            }
        }
        let empty_rates = CurrencyRates::new();
        let partial_rates = rates_ready.as_deref()
            .unwrap_or(&empty_rates);
        let (partial_divine, partial_chaos) = rates_divine_chaos(
            partial_rates, divine_in_exalted, chaos_per_divine);
        let converted_need = needs_converted_sample(&bodies,
            fetched, ids.len(), partial_divine, partial_chaos,
            partial_rates);
        if converted_need { converted_sample_extra = true; }
        let need_more = converted_need || need_more_pages(
            &fetch_grouped_counts(&bodies), fetched, ids.len());
        if was_first_pair && should_publish_first_page(
            need_more, fetched, ids.len()) {
            let mut raw: Vec<Listing> = Vec::new();
            for fv in &bodies {
                raw.extend(parse_fetch_listings_rated(fv,
                    partial_divine, partial_chaos, now,
                    partial_rates).0);
            }
            let listings = group_listings(raw);
            crate::log::log(&format!(
                "trade timing phase=first_page_ready ms={} rows={} fetched_ids={fetched}",
                t_fetch.elapsed().as_millis(), listings.len()));
            progress(SearchProgress { id: id.clone(), total,
                listings, sample_fetched: fetched,
                complete_sample: false,
                divine_in_exalted: partial_divine,
                chaos_per_divine: partial_chaos });
        }
        if !need_more { break; }
    }
    cancel_checkpoint(cancel)?;
    let rates = join_rates(&mut rates_rx, &mut rates_ready);
    // Conversion rates from the parallel map, fresher than
    // the saved settings rate and with no serial wait.
    let (divine_in_exalted, chaos_per_divine) = rates_divine_chaos(
        &rates, divine_in_exalted, chaos_per_divine);
    let gem_exchange_price = if item.is_gem() {
        gem_exchange_id(item)
            .and_then(|id| rates.get(&id).copied())
            .filter(|per| *per > 0.0)
            .and_then(|per| currency_display_price(per, divine_in_exalted))
    } else { None };
    let mut raw: Vec<Listing> = Vec::new();
    let mut skipped = 0usize;
    for fv in &bodies {
        let (rows, skip) = parse_fetch_listings_rated(
            fv, divine_in_exalted, chaos_per_divine, now, &rates);
        raw.extend(rows); skipped += skip;
    }
    let mut listings = group_listings(raw);
    if converted_sample_extra && listings.len() > FETCH_SAMPLE_IDS {
        // Extra pages only widened the candidate pool. The
        // priced sample stays the cheapest 20 grouped rows
        // by converted value, same size as before, so
        // Suggested, Quick, Fair and denomination keep
        // their sample shape with a truer cheapest set.
        listings.truncate(FETCH_SAMPLE_IDS);
    }
    crate::log::log(&format!("trade timing phase=fetch ms={} total_ms={} sample_rows={} fetched_ids={fetched}",
        t_fetch.elapsed().as_millis(), t0.elapsed().as_millis(), listings.len()));
    crate::log::log(&format!("trade fetch http={fstatus} rows={} skipped_currency={skipped}", listings.len()));
    // Show fetched listings; estimate_comparable excludes
    // noncomparable from price only, never hides every item.
    crate::log::log(&format!("trade search done listings={} comparable={} skipped_currency={skipped}", listings.len(), comparable_usable(item,&listings)));
    Ok(SearchResult { simplified, id, listings, total, unmapped, relaxed: 0,
        similar: false, currency_price: gem_exchange_price,
        currency_icon_url: None,
        generic: is_generic_body(item, &body),
        sample_incomplete: sample_incomplete(failed_pages, bodies.len()),
        divine_in_exalted, chaos_per_divine })
}

fn http_error_status(status: u16, v: &Value, what: &str,
                     retry_after_secs: Option<u64>) -> TradeError {
    if status == 429 {
        // Real header/body cooldown only, never an assumed 60s.
        let wait = retry_after_secs.or_else(|| body_wait_secs(v)).unwrap_or(0);
        crate::log::log(&format!("trade {what} http=429 rate limited retry_after={wait}s body={}", snippet(v)));
        TradeError::RateLimited { retry_after_secs: wait }
    } else {
        crate::log::log(&format!("trade {what} http={status} body={}", snippet(v)));
        // Server message string only, raw JSON never reaches the
        // UI (Leonardo v0.1.36 screenshot).
        let detail = v["error"]["message"].as_str()
            .map(|m| m.chars().take(120).collect::<String>())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| "trade rejected the search".into());
        TradeError::Http { status, detail }
    }
}

/// Exact per-unit bulk ordering: sort by Divine per unit, drop
/// isolated bait far under the next cluster (Auric Gold 1 Chaos /
/// 5 Exalted vs 1.7 Divine), keep a real cheap cluster (Omen of
/// Dextral Necromancy ~0.22 Divine, many offers there). The old
/// Divine-first rank showed only 1 Divine / 1 rows for the Omen
/// and priced it at 1 Divine (Leonardo v0.1.46 screenshot).
pub fn sort_bulk_offers(listings: &mut Vec<Listing>) {
    listings.retain(|l| l.price_divine > 0.0 && l.amount > 0.0);
    listings.sort_by(|a, b| a.price_divine.partial_cmp(&b.price_divine)
        .unwrap_or(std::cmp::Ordering::Equal));
    let mut bait = 0;
    while listings.len() - bait >= 3
        && listings[bait].price_divine < 0.35 * listings[bait + 2].price_divine {
        bait += 1;
    }
    listings.drain(..bait);
}

/// Currency unit price: poe.ninja primaryValue when it values the
/// item at 0.5 Divine+ (Auric Gold 1.69, Forgemarks type), else
/// third cheapest Divine offer, else third cheapest overall.
/// Bait offers in cheap currencies never price a Divine item.
pub fn currency_unit_price(listings: &[Listing], ninja_divine: Option<f64>,
                           divine_in_exalted: f64) -> Option<(f64, String)> {
    currency_unit_price_rated(listings, ninja_divine, divine_in_exalted, 0.0)
}
pub fn currency_unit_price_rated(listings: &[Listing],
    ninja_divine: Option<f64>, divine_in_exalted: f64,
    chaos_per_divine: f64) -> Option<(f64, String)> {
    // poe.ninja primaryValue is Divine per unit at every magnitude:
    // Omen 0.218 Divine displays as ~66 Exalted, never 1 Divine.
    if let Some(per) = ninja_divine.filter(|p| *p > 0.0) {
        // Official cluster wins inside the sanity band
        // (Medved's Saga 5 Chaos x20 = 65 Exalted, in-game 66,
        // poe.ninja stale at 85). No cluster, poe.ninja stays.
        let mut by_seller: Vec<&Listing> = listings.iter()
            .filter(|l| l.price_divine > 0.0 && l.stock >= l.bulk_want.max(1.0))
            .collect();
        by_seller.sort_by(|a, b| a.price_divine.partial_cmp(&b.price_divine)
            .unwrap_or(std::cmp::Ordering::Equal));
        let mut seen = std::collections::HashSet::new();
        by_seller.retain(|l| l.seller.is_empty() || seen.insert(l.seller.clone()));
        let offers: Vec<(f64, f64, f64, String)> = by_seller.iter()
            .map(|l| (l.price_divine, l.stock / l.bulk_want.max(1.0),
                      l.amount, l.currency.clone()))
            .collect();
        if let Some(cluster) = pick_cluster_offer(offers, Some(per)) {
            return Some((cluster.amount, cluster.currency));
        }
        let market = dominant_offer_currency(listings, per);
        return currency_display_price_market(per, divine_in_exalted,
            chaos_per_divine, market.as_deref());
    }
    // No ninja value: third cheapest exact per-unit offer after
    // bait removal, converted by magnitude.
    let mut sorted = listings.to_vec();
    sort_bulk_offers(&mut sorted);
    let pick = sorted.get(2).or_else(|| sorted.first())?;
    // Denomination follows the market offer itself.
    Some((pick.amount, canonical_currency_id(&pick.currency)))
}

/// Bulk exchange path for currency/stackables, by currency id.
fn exchange_search_cancel(league: &str, item: &Item, divine_in_exalted: f64, chaos_per_divine: f64,
    cancel: &dyn Fn() -> bool)
    -> Result<SearchResult, TradeError> {
    let id = currency_id_for_item(item)
        .ok_or_else(|| TradeError::Network(format!("unknown currency {}", item.name)))?;
    crate::log::log(&format!("trade exchange currency={} id={id} path=/api/trade2/exchange/poe2/{}",
        item.name, urlencode(league)));
    // Reference first (cached poe.ninja map): it decides the
    // primary denomination page and whether a rescue page
    // can change the price at all.
    let rates = fetch_currency_rates_map(league);
    let (divine_in_exalted, chaos_per_divine) = rates_divine_chaos(
        &rates, divine_in_exalted, chaos_per_divine);
    let reference = rates.get(&id).copied().filter(|r| *r > 0.0)
        .or(if id == "divine" { Some(1.0) } else { None });
    let plan = exchange_plan(&id, reference, item.currency_min_stock);
    let mut bodies_ok: Vec<Value> = Vec::new();
    let mut failed_pages = 0usize;
    let mut exchange_status = 0u16;
    let mut total: u64 = 0;
    for (page, body) in plan.iter().enumerate() {
        cancel_checkpoint(cancel)?;
        match trade_post_json(&exchange_url(league), body) {
            Ok(TradeResponse { status, body: v, .. }) => {
                exchange_status = status;
                if (200..300).contains(&status) {
                    // Honest total: sum of the pages that
                    // actually ran. Payment denominations are
                    // disjoint and multi-offer rows are
                    // dropped, so no listing counts twice.
                    total += v["total"].as_u64().unwrap_or(0);
                    bodies_ok.push(v);
                } else {
                    failed_pages += 1;
                    crate::log::log(&format!("trade exchange http={status} body={}, poe.ninja fallback", snippet(&v)));
                    if status == 429 { break; }
                }
            }
            Err(e) => {
                failed_pages += 1;
                crate::log::log(&format!("trade exchange failed {e:?}"));
            }
        }
        // Rescue page only when the primary formed no cluster
        // or thin-market price. A priced primary never pays
        // for a second search that cannot change the answer.
        if page + 1 < plan.len() && !bodies_ok.is_empty() {
            let priced = parse_exchange_unit_prices_multi(
                &bodies_ok, divine_in_exalted, chaos_per_divine, &rates)
                .contains_key(&id);
            if priced { break; }
        }
    }
    if !bodies_ok.is_empty() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64).unwrap_or(0);
        let mut listings: Vec<Listing> = Vec::new();
        for body in &bodies_ok {
            for l in parse_exchange_listings_rated(body, divine_in_exalted, chaos_per_divine, now, &rates) {
                if !listings.iter().any(|x: &Listing| x.id == l.id
                    && x.currency == l.currency
                    && x.bulk_have == l.bulk_have
                    && x.bulk_want == l.bulk_want) {
                    listings.push(l);
                }
            }
        }
        sort_bulk_offers(&mut listings);
        crate::log::log(&format!("trade exchange pages={} total={total} listings={}",
            bodies_ok.len(), listings.len()));
        if !listings.is_empty() {
            // Full response cluster first: listings truncate
            // to 20 rows per page, which would hide the real
            // cluster entirely.
            let cluster = parse_exchange_unit_prices_multi(
                &bodies_ok, divine_in_exalted,
                chaos_per_divine, &rates).get(&id).cloned();
            let price = cluster
                .map(|per| (per.amount, per.currency))
                .or_else(|| currency_unit_price_rated(
                    &listings, reference, divine_in_exalted, chaos_per_divine));
            let icon = listings.iter()
                .find(|l| !l.icon.is_empty()
                    && (l.item.name == item.name || l.item.base == item.name))
                .map(|l| l.icon.clone())
                .or_else(|| currency_icon_url(&id).map(String::from));
            crate::log::log(&format!("currency exchange price id={id} pick={price:?} icon={icon:?}"));
            return Ok(SearchResult { simplified: false,
                id: bodies_ok[0]["id"].as_str().unwrap_or_default().into(),
                listings, total, unmapped: vec![], relaxed: 0, similar: false,
                currency_price: price, currency_icon_url: icon, generic: false,
                sample_incomplete: sample_incomplete(failed_pages, bodies_ok.len()),
                divine_in_exalted, chaos_per_divine });
        }
    }
    // poe.ninja fallback only.
    let slug = item.name.to_lowercase().replace(' ', "-").replace('\'', "");
    if let Some(per) = reference.or_else(|| rates.get(&slug).copied()) {
        if let Some(price) = currency_display_price_market(
            per, divine_in_exalted, chaos_per_divine, None) {
            return Ok(SearchResult { simplified: false, id: String::new(), listings: vec![],
                total: 0, unmapped: vec![], relaxed: 0, similar: false,
                currency_price: Some(price),
                currency_icon_url: currency_icon_url(&id).map(String::from),
                generic: false,
                sample_incomplete: sample_incomplete(failed_pages, bodies_ok.len()),
                divine_in_exalted, chaos_per_divine });
        }
    }
    // Honest unavailable within seconds, never stuck checking:
    // empty price + no listings, UI says unavailable, no invention.
    crate::log::log(&format!("currency unavailable id={id} exchange_status={exchange_status}"));
    Ok(SearchResult { simplified: false, id: String::new(), listings: vec![], total: 0,
        unmapped: vec![], relaxed: 0, similar: false,
        currency_price: None, currency_icon_url: currency_icon_url(&id).map(String::from),
        generic: false,
        sample_incomplete: sample_incomplete(failed_pages, bodies_ok.len()),
        divine_in_exalted, chaos_per_divine })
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
/// External art is accepted only from known HTTPS art hosts and
/// only as real PNG or WebP bytes. HTML, JSON, JPEG and truncated
/// bodies must never enter a permanent art cache.
pub fn is_art_image_bytes(bytes: &[u8]) -> bool {
    bytes.len() > 100 && (bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])
        || (bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"))
}
pub fn art_url_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split('/').next().unwrap_or("").split(':').next().unwrap_or("");
    matches!(host, "web.poecdn.com" | "cdn.poe2db.tw" | "metabot.gg"
        | "www.pathofexile.com" | "pathofexile.com")
}
pub fn fetch_image_bytes(url: &str) -> Option<Vec<u8>> {
    if !art_url_allowed(url) {
        crate::log::log(&format!("item icon fetch REJECTED host url={url}"));
        return None;
    }
    match agent().get(url).send() {
        Ok(resp) => {
            let status = resp.status();
            if !art_url_allowed(resp.url().as_str()) { return None; }
            if !status.is_success() {
                crate::log::log(&format!("item icon fetch FAILED status={status} url={url}"));
                return None;
            }
            let content_type = resp.headers().get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
            if !content_type.is_empty()
                && !content_type.starts_with("image/png")
                && !content_type.starts_with("image/webp") {
                crate::log::log(&format!(
                    "item icon fetch REJECTED content_type={content_type} url={url}"));
                return None;
            }
            match read_response_limited(resp, MAX_IMAGE_RESPONSE_BYTES) {
                Ok(bytes) if is_art_image_bytes(&bytes) => {
                    crate::log::log(&format!("item icon fetch ok status={status} bytes={} url={url}", bytes.len()));
                    Some(bytes)
                }
                Ok(bytes) => {
                    crate::log::log(&format!(
                        "item icon fetch REJECTED bytes={} magic url={url}", bytes.len()));
                    None
                }
                Err(e) => { crate::log::log(&format!("item icon fetch FAILED status={status} error={e} url={url}")); None }
            }
        }
        Err(e) => { crate::log::log(&format!("item icon fetch FAILED error={e} url={url}")); None }
    }
}

/// Fallback item art when search fails or returns no icon: official
/// trade data/items index carries name/type/icon for bases and
/// uniques. Match exact unique name first, then exact base type.
pub fn parse_item_icon_from_data(v: &Value, item: &Item) -> Option<String> {
    let groups = v["result"].as_array()?;
    let mut base_icon = None;
    for g in groups {
        for e in g["entries"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let icon = e["icon"].as_str().filter(|u| !u.is_empty());
            let Some(icon) = icon else { continue };
            if item.rarity == "Unique" && !item.unidentified
                && e["name"].as_str() == Some(item.name.as_str())
                && e["type"].as_str() == Some(trade_type_base(&item.base)) {
                return Some(icon.into());
            }
            if e["type"].as_str() == Some(trade_type_base(&item.base))
                || e["text"].as_str() == Some(trade_type_base(&item.base)) {
                base_icon = Some(icon.to_string());
            }
        }
    }
    // Identified unique: base art is the wrong item art, so
    // no base fallback when the unique row carries no icon.
    if item.rarity == "Unique" && !item.name.is_empty() && item.name != item.base {
        return None;
    }
    base_icon
}
/// poe2db page slug: Title_Case_With_Underscores. The hyphen
/// slug 404s there (Invoking Belt art missing, Leonardo
/// v0.1.49 screenshot); metabot keeps the hyphen slug.
pub fn poe2db_slug(name: &str) -> String {
    name.replace(char::from(39), "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_")
}
pub fn slugify(name: &str) -> String {
    name.to_lowercase().replace(char::from(39), "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
}
pub fn parse_og_images(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tag in html.split('<').filter(|t| t.to_ascii_lowercase().starts_with("meta")) {
        let lower = tag.to_ascii_lowercase();
        if !lower.contains("og:image") { continue; }
        for marker in ["content=\"", "content='"] {
            if let Some(rest) = tag.split(marker).nth(1) {
                let quote = marker.chars().last().unwrap();
                let raw = rest.split(quote).next().unwrap_or("");
                let url = raw.replace("&amp;", "&").replace("&#38;", "&");
                if url.starts_with("https://") && !out.contains(&url) {
                    out.push(url);
                }
            }
        }
    }
    out
}
pub fn parse_og_image(html: &str) -> Option<String> {
    parse_og_images(html).into_iter().next()
}
/// Art page names to try, in order. Identified unique: its
/// own name only, never the base (Bonemeld showed normal
/// Gold Amulet art, Leonardo 2026-12-26). Rare/magic by exact
/// base only, a rare name slug hits a generic og card.
pub fn item_icon_fallback_names(item: &Item) -> Vec<String> {
    if item.rarity == "Unique" && !item.unidentified
        && !item.name.is_empty() && item.name != item.base {
        return vec![item.name.clone()];
    }
    vec![trade_type_base(&item.base).to_string()]
}
/// Art pages for one fallback name. Identified unique
/// races poe2db and metabot uniques. A base name never
/// goes to metabot uniques: that namespace is unique
/// items, and a base slug there can only return another
/// item art or nothing. Rift Loop Topaz Ring showed a
/// dark brown ring from poisoned cache, not Topaz art.
pub fn item_icon_fallback_pages(item: &Item, name: &str) -> Vec<String> {
    let mut pages = vec![format!(
        "https://poe2db.tw/us/{}", poe2db_slug(name))];
    if item.rarity == "Unique" && !item.unidentified
        && !item.name.is_empty() && item.name != item.base {
        pages.push(format!(
            "https://metabot.gg/en/path-of-exile-2/uniques/{}",
            slugify(name)));
    }
    pages
}
/// The og:image file stem must be exactly the item name,
/// compact and lowercased: TopazRing.webp for Topaz Ring,
/// SerlesGrit.webp for Serle's Grit. Substring matches and
/// names hidden in the query string are another item until
/// proven otherwise, never cached under this identity.
pub fn icon_url_matches_name(url: &str, name: &str) -> bool {
    let compact = |text: &str| text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase()).collect::<String>();
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(file);
    let wanted = compact(name);
    !wanted.is_empty() && compact(stem) == wanted
}
/// Official internal art stem for each tablet base. The
/// display name never matches the file: Abyss Tablet is
/// PrecursorTabletAbyss, Irradiated is Generic, Overseer is
/// Boss and Temple is Incursion. Without this exact map the
/// poe2db fallback rejected every tablet og:image, so art
/// only arrived from a listing and magic tablets, whose
/// listing identity also failed, stayed empty.
pub fn tablet_art_stem(base: &str) -> Option<&'static str> {
    Some(match crate::waystones::canonical_art_base(base) {
        "Ritual Tablet" => "PrecursorTabletRitual",
        "Breach Tablet" => "PrecursorTabletBreach",
        "Delirium Tablet" => "PrecursorTabletDelirium",
        "Abyss Tablet" => "PrecursorTabletAbyss",
        "Expedition Tablet" => "PrecursorTabletExpedition",
        "Irradiated Tablet" => "PrecursorTabletGeneric",
        "Overseer Tablet" => "PrecursorTabletBoss",
        "Temple Tablet" => "PrecursorTabletIncursion",
        _ => return None,
    })
}
fn url_file_stem_compact(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(file);
    stem.chars().filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase()).collect()
}
pub fn icon_url_matches_page(item: &Item, name: &str, url: &str) -> bool {
    if icon_url_matches_name(url, name) { return true; }
    if let Some(expected) = tablet_art_stem(&item.base) {
        let path = url.split(['?', '#']).next().unwrap_or(url)
            .to_ascii_lowercase();
        if !path.contains("/currency/precursortablets/") {
            return false;
        }
        let stem = url_file_stem_compact(url);
        let expected = expected.to_ascii_lowercase();
        // Base page, normal, magic, rare and unidentified
        // unique: only the exact base stem. Identified
        // unique page is exact identity, its stem is a
        // PrecursorTablet unique variant, never the base.
        if name == crate::waystones::canonical_art_base(&item.base) {
            return stem == expected;
        }
        if item.rarity == "Unique" && !item.unidentified {
            return stem.starts_with("precursortablet") && stem != expected;
        }
        return false;
    }
    // Some official art files use internal names, Serle's
    // Grit is SerlesMasterwork.webp. The page slug is exact
    // identity, so accept only the matching art category:
    // Uniques for an identified unique, Basetypes for a base.
    let path = url.split(['?', '#']).next().unwrap_or(url)
        .to_ascii_lowercase();
    if item.rarity == "Unique" && !item.unidentified {
        path.contains("/uniques/")
    } else if item.rarity != "Unique" {
        path.contains("/basetypes/")
    } else {
        false
    }
}
pub fn fetch_item_icon_fallback(item: &Item) -> Option<Vec<u8>> {
    // Deterministic source priority, never a race: poe2db
    // exact-name page first, Metabot unique page second.
    // A fast wrong og:image cannot beat a slower exact one.
    for name in item_icon_fallback_names(item) {
        for page in item_icon_fallback_pages(item, &name) {
            let Ok(resp) = agent().get(&page).send() else { continue };
            if !resp.status().is_success()
                || !resp.url().as_str().to_ascii_lowercase()
                    .contains(&poe2db_slug(&name).to_ascii_lowercase())
                    && !resp.url().as_str().to_ascii_lowercase()
                        .contains(&slugify(&name)) { continue }
            let Ok(html) = read_response_text_limited(
                resp, MAX_HTML_RESPONSE_BYTES) else { continue };
            for icon in parse_og_images(&html) {
                if icon.contains("metabot_og_card")
                    || !icon_url_matches_page(item, &name, &icon) {
                    continue;
                }
                crate::log::log(&format!(
                    "item icon fallback page={page} url={icon}"));
                if let Some(bytes) = fetch_image_bytes(&icon) {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

/// Exact identity gate before a listing icon may become the
/// main overlay art. Rarity and identified state must agree,
/// unique name must agree, and base is canonical on both
/// sides. An unidentified unique listing can never seed the
/// rare base cache, and a rare listing can never seed a
/// unique cache.
pub fn listing_icon_matches_item(
    item: &Item, listing: &crate::pricing::ListingItem,
) -> bool {
    !listing.icon.is_empty()
        && listing_identity_matches_item(item, listing)
}

/// Identity without requiring an icon URL. Quick view uses
/// this before reusing checked-item art for a listing whose
/// trade icon field is empty.
pub fn listing_identity_matches_item(
    item: &Item, listing: &crate::pricing::ListingItem,
) -> bool {
    let listing_base = crate::waystones::canonical_art_base(&listing.base);
    let item_base = crate::waystones::canonical_art_base(&item.base);
    if item.is_gem() {
        return listing.name == item.name || listing_base == item.name;
    }
    if is_currency_item(item) {
        return listing.name == item.name || listing_base == item.name;
    }
    if item.rarity == "Unique" {
        if listing.rarity != "Unique" { return false }
        if item.unidentified {
            return !listing.identified && listing_base == item_base;
        }
        return listing.identified && listing.name == item.name
            && listing_base == item_base;
    }
    if listing.rarity == "Unique" { return false }
    if let Some(tier) = item.waystone_tier {
        return listing_base.contains("Waystone")
            && listing.base.contains(&format!("Tier {tier}"));
    }
    listing_base == item_base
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
    #[test] fn rates_map_converts_without_serial_wait() {
        let mut rates = CurrencyRates::new();
        rates.insert("exalted".into(), 1.0 / 358.0);
        rates.insert("chaos".into(), 1.0 / 13.38);
        let (d, c) = rates_divine_chaos(&rates, 368.0, 25.7);
        assert!((d - 358.0).abs() < 0.001);
        assert!((c - 13.38).abs() < 0.001);
        // Triangle closes on one snapshot: 358 Exalted per
        // Divine over 13.38 Chaos per Divine is the Exalted
        // price of one Chaos, no stale leg.
        assert!(((d / c) - (358.0 / 13.38)).abs() < 0.001);
        // Missing entries keep the saved pair whole. A lone
        // fresh Exalted rate never pairs with stale Chaos:
        // Steel Panorama 2026-12-30 read header 368 Exalted
        // beside conversion at an old 25.7 Chaos per Divine,
        // so 6 Divine read 154 Chaos instead of about 82.
        let (d, c) = rates_divine_chaos(&CurrencyRates::new(), 300.0, 20.0);
        assert_eq!((d, c), (300.0, 20.0));
        let mut lone = CurrencyRates::new();
        lone.insert("exalted".into(), 1.0 / 368.0);
        assert_eq!(rates_divine_chaos(&lone, 300.0, 20.0), (300.0, 20.0));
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
/// Multiplier from poe.ninja primary currency to Divine.
/// Early league the overview can be quoted in Exalted or
/// Chaos instead of Divine; reading primaryValue as Divine
/// then errs the reference, the sanity band and the volume
/// at once. None when the factor is unknowable, so callers
/// show no price instead of a wrong one.
pub fn ninja_divine_factor(v: &Value) -> Option<f64> {
    match v["core"]["primary"].as_str() {
        Some("divine") | None => Some(1.0),
        Some(primary) => {
            if let Some(rate) = v["core"]["rates"]["divine"].as_f64()
                .filter(|r| *r > 0.0) {
                return Some(rate);
            }
            // The Divine line itself is quoted in primary:
            // primaryValue Divine-orbs worth of primary each,
            // so one primary unit is 1/that in Divine.
            let _ = primary;
            let divine_line = v["lines"].as_array()?.iter()
                .find(|l| l["id"].as_str() == Some("divine"))?;
            let per = divine_line["primaryValue"].as_f64()
                .filter(|x| *x > 0.0)?;
            Some(1.0 / per)
        }
    }
}

pub fn parse_divine_rate(v: &Value) -> Option<f64> {
    let factor = ninja_divine_factor(v)?;
    if v["core"]["primary"].as_str() == Some("divine")
        || v["core"]["primary"].is_null() {
        if let Some(rate) = v["core"]["rates"]["exalted"].as_f64() {
            if rate > 0.0 { return Some(rate); }
        }
    }
    // Lines carry primaryValue in primary per unit; rebase
    // to Divine, then invert for Exalted per Divine.
    let lines = v["lines"].as_array()?;
    let exalted = lines.iter().find(|l| l["id"].as_str() == Some("exalted"))?;
    let per_divine = exalted["primaryValue"].as_f64()? * factor;
    if per_divine > 0.0 { Some(1.0 / per_divine) } else { None }
}

/// Header pair from the shared rates map: exalted per
/// divine and chaos per divine, inverted from divine per
/// unit. One singleflight round serves prewarm, search
/// conversion and this header refresh, never a duplicate
/// poe.ninja Currency GET beside them.
pub fn rates_pair_from_map(rates: &CurrencyRates) -> Option<(f64, f64)> {
    let exalted = rates.get("exalted").copied().filter(|r| *r > 0.0)?;
    let chaos = rates.get("chaos").copied().filter(|r| *r > 0.0)?;
    Some((1.0 / exalted, 1.0 / chaos))
}
pub fn fetch_divine_rate(league: &str) -> Option<f64> {
    fetch_currency_rates(league).map(|(rate, _)| rate)
}

pub fn parse_currency_rates(v: &Value) -> Option<(f64, f64)> {
    let exalted = parse_divine_rate(v)?;
    let factor = ninja_divine_factor(v)?;
    let chaos = if v["core"]["primary"].as_str() == Some("divine")
        || v["core"]["primary"].is_null() {
        v["core"]["rates"]["chaos"].as_f64().filter(|r| *r > 0.0)
    } else { None }
    .or_else(|| v["lines"].as_array()?.iter()
        .find(|l| l["id"].as_str() == Some("chaos"))
        .and_then(|l| l["primaryValue"].as_f64())
        .filter(|r| *r > 0.0).map(|r| 1.0 / (r * factor)))?;
    Some((exalted, chaos))
}
pub fn fetch_currency_rates(league: &str) -> Option<(f64, f64)> {
    // Fresh map answers at once. Stale or cold joins the
    // one running round, or runs it, so the header refresh
    // never duplicates prewarm or a search round.
    let rates = join_ninja_flight(
        || cached_rates_map(league)
            .filter(|(fresh, _)| *fresh)
            .map(|(_, rates)| rates),
        || refresh_ninja_rates_locked(league).0);
    rates_pair_from_map(&rates)
}
/// Common listing currencies with embedded official art.
/// Leonardo 2027-01-01: Chance listings showed text only
/// because only Divine, Exalted, Chaos, Mirror and Vaal
/// were embedded and every other price icon depended on a
/// background download. Price icons never depend on network
/// for these ids, in listings, header, Suggested, Quick,
/// Fair or conversion. Ids and official names checked
/// against the official PoE2 trade static index. Jewellers
/// and Fusing are legacy ids kept in pricing, absent from
/// the PoE2 static index, with official legacy art.
pub const COMMON_CURRENCY_ICONS: &[(&str, &str, &[u8])] = &[
    ("divine", "Divine Orb",
        include_bytes!("../../../assets/currency/divine.webp")),
    ("exalted", "Exalted Orb",
        include_bytes!("../../../assets/currency/exalted.webp")),
    ("chaos", "Chaos Orb",
        include_bytes!("../../../assets/currency/chaos.webp")),
    ("mirror", "Mirror of Kalandra",
        include_bytes!("../../../assets/currency/mirror.webp")),
    ("vaal", "Vaal Orb",
        include_bytes!("../../../assets/currency/vaal.webp")),
    ("chance", "Orb of Chance",
        include_bytes!("../../../assets/currency/chance.webp")),
    ("annul", "Orb of Annulment",
        include_bytes!("../../../assets/currency/annul.webp")),
    ("regal", "Regal Orb",
        include_bytes!("../../../assets/currency/regal.webp")),
    ("alch", "Orb of Alchemy",
        include_bytes!("../../../assets/currency/alch.webp")),
    ("aug", "Orb of Augmentation",
        include_bytes!("../../../assets/currency/aug.webp")),
    ("transmute", "Orb of Transmutation",
        include_bytes!("../../../assets/currency/transmute.webp")),
    ("jewellers", "Jeweller's Orb",
        include_bytes!("../../../assets/currency/jewellers.webp")),
    ("fusing", "Orb of Fusing",
        include_bytes!("../../../assets/currency/fusing.webp")),
];
pub fn embedded_currency_icon(id: &str) -> Option<&'static [u8]> {
    COMMON_CURRENCY_ICONS.iter()
        .find(|(entry_id, _, _)| *entry_id == id)
        .map(|(_, _, bytes)| *bytes)
}
/// Official display name for static index fallback. Rare
/// currency outside the embedded set still passes its
/// official name beside the id, like the Verisium path,
/// so slug ids that differ from static ids resolve by
/// exact name instead of missing art.
pub fn official_currency_name(id: &str) -> Option<&'static str> {
    if let Some((_, name, _)) = COMMON_CURRENCY_ICONS.iter()
        .find(|(entry_id, _, _)| *entry_id == id) {
        return Some(name);
    }
    Some(match id {
        "orb-of-annulment" => "Orb of Annulment",
        "orb-of-alchemy" => "Orb of Alchemy",
        "orb-of-augmentation" => "Orb of Augmentation",
        "orb-of-transmutation" => "Orb of Transmutation",
        "orb-of-chance" => "Orb of Chance",
        "orb-of-fusing" => "Orb of Fusing",
        "regal-orb" => "Regal Orb",
        "jewellers-orb" => "Jeweller's Orb",
        "divine-orb" => "Divine Orb",
        "exalted-orb" => "Exalted Orb",
        "chaos-orb" => "Chaos Orb",
        "vaal-orb" => "Vaal Orb",
        "greater-regal-orb" => "Greater Regal Orb",
        "perfect-regal-orb" => "Perfect Regal Orb",
        "greater-exalted-orb" => "Greater Exalted Orb",
        "perfect-exalted-orb" => "Perfect Exalted Orb",
        "greater-chaos-orb" => "Greater Chaos Orb",
        "perfect-chaos-orb" => "Perfect Chaos Orb",
        "greater-orb-of-transmutation" => "Greater Orb of Transmutation",
        "perfect-orb-of-transmutation" => "Perfect Orb of Transmutation",
        "greater-orb-of-augmentation" => "Greater Orb of Augmentation",
        "perfect-orb-of-augmentation" => "Perfect Orb of Augmentation",
        "lesser-jewellers-orb" => "Lesser Jeweller's Orb",
        "greater-jewellers-orb" => "Greater Jeweller's Orb",
        "perfect-jewellers-orb" => "Perfect Jeweller's Orb",
        "fracturing-orb" => "Fracturing Orb",
        "artificers" => "Artificer's Orb",
        "wisdom" => "Scroll of Wisdom",
        "gcp" => "Gemcutter's Prism",
        "scrap" => "Armourer's Scrap",
        "whetstone" => "Blacksmith's Whetstone",
        "etcher" => "Arcanist's Etcher",
        "bauble" => "Glassblower's Bauble",
        _ => return None,
    })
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
        "chance" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyupgradetounique.webp",
        "annul" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/annullorb.webp",
        "regal" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyupgrademagictorare.webp",
        "alch" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyupgradetorare.webp",
        "aug" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyaddmodtomagic.webp",
        "transmute" => "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyupgradetomagic.webp",
        "jewellers" => "https://web.poecdn.com/gen/image/WzI1LDE0LHsiZiI6IjJESXRlbXMvQ3VycmVuY3kvQ3VycmVuY3lSZXJvbGxTb2NrZXROdW1iZXJzIiwic2NhbGUiOjF9XQ/ba411ff58a/CurrencyRerollSocketNumbers.png",
        "fusing" => "https://web.poecdn.com/gen/image/WzI1LDE0LHsiZiI6IjJESXRlbXMvQ3VycmVuY3kvQ3VycmVuY3lSZXJvbGxTb2NrZXRMaW5rcyIsInNjYWxlIjoxfV0/c5e1959880/CurrencyRerollSocketLinks.png",
        _ => return None,
    })
}
#[cfg(test)]
mod waystone_currency_tests {
    use super::*; use crate::parser::parse_item;
    #[test] fn waystone_tier_filter_exact() {
        // Leonardo v0.1.9 Tier 15: type="Waystone" = HTTP 400
        // Unknown item base type. Category + exact tier instead.
        for tier in [15, 16] {
            let it=parse_item(&format!("Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier {tier})\n--------\nWaystone Tier: {tier}\n--------\nItem Level: 82"));
            let body=search_body(&it);
            assert_eq!(body["query"]["filters"]["map_filters"]["filters"]["map_tier"]["min"],tier);
            assert_eq!(body["query"]["filters"]["map_filters"]["filters"]["map_tier"]["max"],tier);
            assert!(body["query"].get("type").is_none(), "waystone must not send type: {body}");
            assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"map.waystone");
            let (b3,_)=search_body_with_stats(&it,None);
            assert!(b3["query"].get("type").is_none());
            assert_eq!(b3["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"map.waystone");
            assert_eq!(b3["query"]["filters"]["map_filters"]["filters"]["map_tier"]["min"],tier);
        }
    }

    #[test] fn dark_route_waystone_pseudo_stats_like_ee2() {
        // Leonardo screenshot: EE2 matched 4 by pseudo map stats
        // (pack size 9, drop chance 135, item rarity 44, monster
        // rarity 18, effectiveness 47, 8 modifiers, tier 15);
        // our AND of all 8 explicit mods matched 1.
        let t = "Item Class: Waystones\nRarity: Rare\nDark Route\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nRevives Available: 0\nItem Rarity: +44% (augmented)\nMonster Pack Size: +9% (augmented)\nWaystone Drop Chance: +135% (augmented)\nMonster Rarity: +18% (augmented)\nMonster Effectiveness: +47% (augmented)\n--------\nItem Level: 83\n--------\n{ Prefix Modifier \"Penetrating\" (Tier: 1) }\nMonster Damage Penetrates 14(12-14)% Elemental Resistances\n{ Prefix Modifier \"Profane\" (Tier: 1) }\nMonsters deal 18(15-19)% of Damage as Extra Chaos\n{ Prefix Modifier \"Infernal\" (Tier: 1) }\nMonsters deal 18(15-19)% of Damage as Extra Fire\n{ Prefix Modifier \"Fleeting\" (Tier: 1) }\nMonsters have 12(10-15)% increased Attack, Cast and Movement Speed\n{ Suffix Modifier \"of Flames\" (Tier: 1) }\nArea has patches of Ignited Ground\n{ Suffix Modifier \"of Buffering\" (Tier: 1) }\nMonsters gain 21(12-25)% of maximum Life as Extra maximum Energy Shield\n{ Suffix Modifier \"of Obstruction\" (Tier: 1) }\nMonsters take 28(26-30)% reduced Extra Damage from Critical Hits\n{ Suffix Modifier \"of Enfeebling\" (Tier: 1) }\nPlayers are periodically Cursed with Enfeeble";
        let it = crate::parser::parse_item(t);
        assert_eq!(it.waystone_tier, Some(15));
        assert!(it.modifiers.iter().all(|m| !m.enabled),
            "explicit waystone mods start unchecked");
        let labels: Vec<&str> = it.waystone_stats.iter()
            .map(|st| st.label.as_str()).collect();
        assert_eq!(labels, ["Monster Pack Size: 9%",
            "Waystone Drop Chance: 135%", "Item Rarity: 44%",
            "Monster Rarity: 18%", "Monster Effectiveness: 47%",
            "8 Modifiers"]);
        assert!(it.waystone_stats.iter().all(|st| st.enabled
            && st.min == Some(st.value)));
        let body = search_body(&it);
        let mf = &body["query"]["filters"]["map_filters"]["filters"];
        assert_eq!(mf["map_tier"], json!({"min":15,"max":15}));
        assert_eq!(mf["map_packsize"]["min"], 9.0);
        assert_eq!(mf["map_bonus"]["min"], 135.0);
        assert_eq!(mf["map_iir"]["min"], 44.0);
        assert_eq!(mf["map_rare_monsters"]["min"], 18.0);
        assert_eq!(mf["map_magic_monsters"]["min"], 47.0);
        let stats = body["query"]["stats"][0]["filters"].as_array().unwrap();
        assert_eq!(stats.len(), 1, "only pseudo count: {body}");
        assert_eq!(stats[0]["id"], "pseudo.pseudo_number_of_affix_mods");
        assert_eq!(stats[0]["value"]["min"], 8.0);
        assert!(!base_item_applies(&it), "no Base item on waystone");
        assert!(body["query"]["filters"]["misc_filters"]["filters"]
            .get("corrupted").is_none(),
            "corrupted=false zeroes waystones live: {body}");
        // Unchecking a pseudo row removes it from the query.
        let mut it2 = it.clone();
        it2.waystone_stats[0].enabled = false;
        let body2 = search_body(&it2);
        assert!(body2["query"]["filters"]["map_filters"]["filters"]
            .get("map_packsize").is_none());
        // Tablet, currency and gems also have no Base item.
        for class in ["Tablets", "Stackable Currency", "Skill Gems", "Wombgifts"] {
            let mut x = it.clone();
            x.item_class = class.into(); x.waystone_tier = None;
            assert!(!base_item_applies(&x), "{class}");
            assert_eq!(base_item_target_rarity(&x), None, "{class}");
        }
    }
    #[test] fn wombgift_exact_name_ilvl_like_ee2() {
        // EE2: exact wombgift name + item level floor only.
        // Live: type="Lavish Wombgift" ilvl>=79 matched 9584
        // instant, name= is HTTP 400. No Base item.
        let it = parse_item("Item Class: Wombgifts\nRarity: Currency\nLavish Wombgift\n--------\nItem Level: 80\n--------\nCan grow into a Currency Item on the Genesis Tree");
        assert!(is_wombgift(&it));
        assert!(!is_currency_item(&it), "item search, never bulk currency");
        let body = search_body(&it);
        assert_eq!(body["query"]["type"], "Lavish Wombgift");
        assert!(body["query"].get("name").is_none());
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"], 80);
        assert_eq!(body["query"]["status"]["option"], "securable");
        assert!(body["query"]["filters"].get("type_filters").is_none(), "{body}");
        assert!(body["query"]["filters"]["misc_filters"]["filters"]
            .get("corrupted").is_none());
        assert!(!base_item_applies(&it));
        assert_eq!(base_item_target_rarity(&it), None);
        // Category is Wombgift like EE2, never Currency,
        // and no trade category id exists for it.
        assert_eq!(header_category_chip(&it), "Wombgift");
        assert_eq!(category_label(&it.item_class), "Wombgift");
        assert_eq!(category_trade_id(&it.item_class), None);
        assert!(!header_state_chips_apply(&it));
        assert!(body["query"]["filters"]["misc_filters"]["filters"]
            .get("identified").is_none());
        // Signet photo fixture, ilvl floor 79.
        let signet = parse_item("Item Class: Wombgifts\nRarity: Currency\nSignet Wombgift\n--------\nItem Level: 79");
        assert_eq!(header_category_chip(&signet), "Wombgift");
        assert_eq!(search_body(&signet)["query"]["filters"]
            ["misc_filters"]["filters"]["ilvl"],
            json!({"min": 79}), "floor only, no max");
    }
    #[test] fn header_chip_real_category_not_clipboard_currency() {
        for (class, name, chip) in [
            ("Wombgifts", "Signet Wombgift", "Wombgift"),
            ("Augments", "Greater Iron Rune", "Augment"),
            ("Essences", "Essence of Fire", "Essence"),
            ("Omens", "Omen of Whittling", "Omen"),
            ("Catalysts", "Flesh Catalyst", "Catalyst"),
            ("Stackable Currency", "Divine Orb", "Currency"),
        ] {
            let it = parse_item(&format!(
                "Item Class: {class}\nRarity: Currency\n{name}\n--------\nStack Size: 1/10"));
            assert_eq!(header_category_chip(&it), chip, "{class}");
            assert!(!header_state_chips_apply(&it), "{class}");
        }
        for class in ["Wombgifts", "Augments", "Stackable Currency"] {
            assert_eq!(category_trade_id(class), None, "{class}");
        }
        // Gear, gem, flask, charm, waystone, tablet keep
        // rarity chip and state chips.
        for (class, rarity, base) in [
            ("Rings", "Rare", "Gold Ring"),
            ("Skill Gems", "Gem", "Spark"),
            ("Flasks", "Magic", "Ultimate Mana Flask"),
            ("Charms", "Magic", "Thawing Charm"),
            ("Waystones", "Rare", "Waystone (Tier 15)"),
            ("Tablets", "Rare", "Ritual Tablet"),
        ] {
            let it = parse_item(&format!(
                "Item Class: {class}\nRarity: {rarity}\nX\n{base}\n--------\nItem Level: 80"));
            assert_eq!(header_category_chip(&it), rarity, "{class}");
            assert!(header_state_chips_apply(&it), "{class}");
        }
    }
    #[test] fn godless_dictate_ritual_tablet_like_ee2() {
        // Leonardo screenshots: EE2 exact Ritual Tablet, Not
        // Corrupted, 5 of 5 stats checked at exact mins, uses
        // pseudo 10, rarity 10, pack 7, defer 27, reroll 30,
        // matched 2 (3 Divine, 100 Chaos). Ours showed Base
        // item, implicit checked, uses New, rarity unchecked,
        // 90% mins, 4 unmapped, 10000 matched at 1 Chaos.
        // Clipboard class is singular "Tablet".
        let t = "Item Class: Tablet\nRarity: Rare\nGodless Dictate\nRitual Tablet\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nAdds Ritual Altars to a Map\n10 uses remaining\n--------\n{ Prefix Modifier \"Collector's\" (Tier: 1) }\n10(8-12)% increased Rarity of Items found in Map\n{ Prefix Modifier \"Breeding\" (Tier: 1) }\n7(5-7)% increased Pack Size in Map\n{ Suffix Modifier \"of Devotion\" (Tier: 1) }\nDeferring Favours at Ritual Altars in Map costs 27(20-30)% reduced Tribute\n{ Suffix Modifier \"of the Dogma\" (Tier: 1) }\nRerolling Favours at Ritual Altars in Map costs 30(30-20)% reduced Tribute";
        let it = crate::parser::parse_item(t);
        assert_eq!(it.item_class, "Tablets");
        assert!(is_tablet(&it));
        assert!(!base_item_applies(&it), "no Base item on tablet");
        assert_eq!(base_item_target_rarity(&it), None);
        let implicit = it.modifiers.iter()
            .find(|m| m.name.contains("Adds Ritual Altars")).unwrap();
        assert!(!implicit.enabled, "implicit never a checked stat");
        let checked: Vec<(&str, Option<f64>)> = it.modifiers.iter()
            .filter(|m| m.enabled)
            .map(|m| (m.name.as_str(), m.min)).collect();
        assert_eq!(checked.len(), 5, "{checked:?}");
        assert_eq!(checked[0], ("10 uses remaining (Tablets)", Some(10.0)));
        assert_eq!(it.modifiers.iter().find(|m| m.enabled).unwrap()
            .affix.as_deref(), Some("Pseudo"));
        assert!(checked.iter().any(|(n, m)| n.contains("Rarity of Items")
            && *m == Some(10.0)), "rarity checked exact 10: {checked:?}");
        assert!(checked.iter().any(|(n, m)| n.contains("Pack Size")
            && *m == Some(7.0)), "pack exact 7: {checked:?}");
        assert!(checked.iter().any(|(n, m)| n.contains("Deferring")
            && *m == Some(27.0)), "defer exact 27: {checked:?}");
        assert!(checked.iter().any(|(n, m)| n.contains("Rerolling")
            && *m == Some(30.0)), "reroll exact 30: {checked:?}");
        // Official stat texts/ids from data/stats live: uses is
        // pseudo, tribute stats print increased with negative
        // rolls, so reduced 27/30 search max -27/-30.
        let idx = crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_number_of_uses_remaining","text":"# uses remaining (Tablets)","type":"pseudo"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_2306002879","text":"#% increased Rarity of Items found in Map","type":"explicit"},
                {"id":"explicit.stat_2017682521","text":"#% increased Pack Size in Map","type":"explicit"},
                {"id":"explicit.stat_1345835998","text":"Deferring Favours at Ritual Altars in Map costs #% increased Tribute","type":"explicit"},
                {"id":"explicit.stat_2282052746","text":"Rerolling Favours at Ritual Altars in Map costs #% increased Tribute","type":"explicit"}]}]}));
        let (body, unmapped) = search_body_with_stats(&it, Some(&idx));
        assert!(unmapped.is_empty(), "no New stats: {unmapped:?}");
        assert_eq!(body["query"]["type"], "Ritual Tablet");
        assert!(body["query"].get("name").is_none());
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
            "rare", "exact type plus rarity, no category: {body}");
        assert!(body["query"]["filters"]["type_filters"]["filters"].get("category").is_none());
        let misc = &body["query"]["filters"]["misc_filters"]["filters"];
        assert_eq!(misc["corrupted"]["option"], "false", "Not Corrupted");
        assert_eq!(misc["mirrored"]["option"], "false");
        assert_eq!(misc["sanctified"]["option"], "false");
        let filters = body["query"]["stats"][0]["filters"].as_array().unwrap();
        assert_eq!(filters.len(), 5, "5 of 5 stats: {filters:?}");
        let get = |id: &str| filters.iter().find(|f| f["id"] == id).unwrap();
        assert_eq!(get("pseudo.pseudo_number_of_uses_remaining")["value"]["min"], 10.0);
        assert_eq!(get("explicit.stat_2306002879")["value"]["min"], 10.0);
        assert_eq!(get("explicit.stat_2017682521")["value"]["min"], 7.0);
        assert_eq!(get("explicit.stat_1345835998")["value"]["max"], -27.0);
        assert_eq!(get("explicit.stat_2282052746")["value"]["max"], -30.0);
        assert!(similar_body(&it, &body).is_none(),
            "tablet never widens to category similars");
    }
    #[test] fn marchioness_lunar_amulet_body_exact_base() {
        let t="Item Class: Amulets\nRarity: Rare\nMarchioness\nLunar Amulet\n--------\nItem Level: 82\n--------\n+38 to Spirit (implicit)\n+44 to Intelligence (suffix)\n+31% to Lightning Resistance (suffix)\n27% increased Cast Speed (suffix)\n+96 to maximum Life (prefix)\n+58 to maximum Mana (prefix)\n35% increased Spell Damage (prefix)";
        let it=parse_item(t);
        assert_eq!(it.base,"Lunar Amulet");
        let body=search_body(&it);
        // Exact base type, never name/category; rarity nonunique
        // in type_filters; mirrored/sanctified/corrupted excluded.
        assert!(body["query"].get("type").is_none());
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.amulet");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],"rare");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["mirrored"]["option"],"false");
        assert!(body["query"].get("name").is_none(), "rare: no name filter");
        let (b3,_)=search_body_with_stats(&it,None);
        assert_eq!(b3["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.amulet");
        // class-only base never searches plural type
        let mut class_only=it.clone(); class_only.base="Amulets".into();
        assert!(search_body(&class_only)["query"].get("type").is_none());
    }
    #[test] fn fate_nail_search_by_contents_never_name_never_generic() {
        let t="Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 82\n--------\n10% increased Cast Speed (implicit)\n36% increased Chaos Damage (desecrated)\n20% increased Cast Speed (suffix)\n+24% to Cold Resistance (suffix)\n+34% to Lightning Resistance (suffix)\n+300 to Accuracy Rating (suffix)";
        let it=parse_item(t);
        let (body,_)=search_body_with_stats(&it,None);
        assert!(body["query"].get("name").is_none(), "rare never name: {body}");
        assert!(body["query"].get("type").is_none());
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.ring");
        assert_eq!(body["query"]["status"]["option"],"securable");
        // With a stat index, the single EE2 query keeps stat filters.
        let idx = crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"explicit","label":"Explicit","entries":[
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.stat_736967255","text":"#% increased Chaos Damage","type":"explicit"},
                {"id":"explicit.stat_4220027924","text":"#% to Cold Resistance","type":"explicit"},
                {"id":"explicit.stat_1671376347","text":"#% to Lightning Resistance","type":"explicit"},
                {"id":"explicit.stat_803737631","text":"+# to Accuracy Rating","type":"explicit"}]}]}));
        let (body,_)=search_body_with_stats(&it,Some(&idx));
        assert!(!is_generic_body(&it,&body), "generic: {body}");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        assert!(!filters.is_empty());
        assert_eq!(filters.iter().filter(|f| f["id"].as_str().unwrap_or("").contains("2891184298")).count(),1);
        // No silent dropping: every EE2-default enabled mod that maps
        // is in the one query at its shown min. Accuracy here is a
        // plain-copy suffix with unknown tier, so EE2 default keeps
        // it; only the user unchecking removes it.
        let mins: Vec<f64> = filters.iter()
            .filter_map(|f| f["value"]["min"].as_f64()).collect();
        assert!(mins.contains(&27.0), "cast speed min 90% of 30: {body}");
    }
    #[test] fn ghoul_chant_rare_weapon_category_like_ee2() {
        // EE2 screenshot 2026-12-24: Category: Staff, matched 19.
        // Exact Voltaic Staff type matched 0 in Vaal Value.
        let t="Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 80\n--------\nGrants Skill: Level 18 Lightning Bolt\n--------\n{ Rune Modifier }\n+1 to Level of all Spell Skills (rune)\n{ Prefix Modifier (Tier: 1) }\n+5 to Level of all Chaos Spell Skills\n{ Prefix Modifier (Tier: 3) }\n74(67-76)% more Spell Damage\n{ Desecrated Prefix Modifier (Tier: 1) }\nGain 49(40-50)% of Damage as Extra Chaos Damage\n{ Fractured Suffix Modifier (Tier: 4) }\nGain 38(29-40) Life per enemy killed (fractured)\n{ Suffix Modifier (Tier: 2) }\nGain 30(28-35) Mana per enemy killed\n{ Essence Suffix Modifier (Tier: 1) }\nGain 11(11-16)% of Elemental Damage as Extra Cold Damage (essence)\n{ Suffix Modifier (Tier: 1) }\n43(39-47)% increased Cast Speed";
        let item=parse_item(t); let body=search_body(&item);
        assert!(body["query"].get("type").is_none(), "{body}");
        assert!(body["query"].get("name").is_none());
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"weapon.staff");
        // Granted skill always starts unchecked (Leonardo);
        // without a stat index it cannot enter the body yet.
        assert!(!item.grants_skill_enabled);
        assert!(!body.to_string().contains("Lightning Bolt"), "{body}");
        let enabled: Vec<(&str, Option<f64>)> = item.modifiers.iter()
            .filter(|m| m.enabled).map(|m| (m.name.as_str(), m.min)).collect();
        let mins: Vec<f64> = enabled.iter().filter_map(|(_, m)| *m).collect();
        assert_eq!(mins, vec![5.0, 67.0, 44.0, 28.0, 39.0], "{enabled:?}");
        assert!(item.modifiers.iter().filter(|m| m.has_origin(&crate::parser::Origin::Essence)).all(|m| !m.enabled));
        assert!(item.modifiers.iter().filter(|m| m.has_origin(&crate::parser::Origin::Rune)).all(|m| !m.enabled));
        assert!(item.modifiers.iter().filter(|m| m.has_origin(&crate::parser::Origin::Fractured)).all(|m| !m.enabled));
        assert_eq!(body["query"]["status"]["option"], "securable", "instant like EE2, online excludes instant: {body}");
        let misc = &body["query"]["filters"]["misc_filters"]["filters"];
        assert!(misc.get("fractured").is_none(), "invalid fractured filter 400: {body}");
        assert!(misc.get("desecrated").is_none(), "{body}");
        // Exact EE2 query JSON with live stat ids.
        let idx = crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"skill","entries":[
                {"id":"skill.lightning_bolt","text":"Grants Skill: Level # Lightning Bolt","type":"skill"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_4226189338","text":"# to Level of all Chaos Spell Skills","type":"explicit"},
                {"id":"explicit.stat_2886964002","text":"#% more Spell Damage","type":"explicit"},
                {"id":"explicit.stat_3398787959","text":"Gain #% of Damage as Extra Chaos Damage","type":"explicit"},
                {"id":"explicit.stat_1368271171","text":"Gain # Mana per enemy killed","type":"explicit"},
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"}]},
            {"id":"desecrated","entries":[
                {"id":"desecrated.stat_3398787959","text":"Gain #% of Damage as Extra Chaos Damage","type":"desecrated"}]}]}));
        let (body2, unmapped) = search_body_with_stats(&item, Some(&idx));
        assert!(unmapped.is_empty(), "{unmapped:?}");
        let filters = body2["query"]["stats"][0]["filters"].as_array().unwrap();
        let got: Vec<(&str, f64)> = filters.iter().map(|f| (f["id"].as_str().unwrap(), f["value"]["min"].as_f64().unwrap())).collect();
        assert_eq!(got, vec![
            ("explicit.stat_4226189338", 5.0),
            ("explicit.stat_2886964002", 67.0),
            ("explicit.stat_1368271171", 28.0),
            ("explicit.stat_2891184298", 39.0)], "{body2}");
        // Granted skill unchecked by default: no skill filter
        // until Leonardo checks the option himself.
        assert!(!got.iter().any(|(id, _)| id.starts_with("skill.")), "{body2}");
        // Listing parse: Divine instant rows price, Waystone1 row
        // is kept and named but never invalidates Divine pricing.
        let v = json!({"result":[
            {"id":"a","listing":{"price":{"amount":20,"currency":"divine"},"fee":1,"indexed":"2026-12-24T18:00:00Z","account":{"name":"s1"}},"item":{"name":"A","baseType":"Chiming Staff","ilvl":79}},
            {"id":"b","listing":{"price":{"amount":99,"currency":"waystone1"},"indexed":"2026-12-24T18:00:00Z","account":{"name":"s2"}},"item":{"name":"Pain Bane","baseType":"Chiming Staff","ilvl":82}},
            {"id":"c","listing":{"price":{"amount":27,"currency":"divine"},"fee":1,"indexed":"2026-12-24T18:00:00Z","account":{"name":"s3"}},"item":{"name":"C","baseType":"Voltaic Staff","ilvl":81}}]});
        let (listings, _) = parse_fetch_listings(&v, 298.0, 23.5, 1766606400);
        assert_eq!(listings.len(), 3);
        assert_eq!(listings.iter().filter(|l| l.price_divine > 0.0).count(), 2);
        assert_eq!(crate::pricing::currency_name("waystone1"), "Waystone Tier 1");
    }
    #[test] fn fate_nail_exact_ee2_query() {
        // EE2 screenshot: Category Ring, Not Corrupted, 4 of 9 stats,
        // pseudo 58 min 52, implicit cast 10 min 9, chaos 36 min 35,
        // explicit cast 20 min 19, matched 21 at 1-10 Divine.
        let t="Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\n10(7-10)% increased Cast Speed\n{ Prefix Modifier (Tier: 1) }\n36(35-40)% increased Chaos Damage\n{ Desecrated Prefix Modifier (Tier: 4) }\n+129(124-167) to Accuracy Rating\n{ Prefix Modifier (Tier: 3) }\n+145(142-174) to Evasion Rating\n{ Suffix Modifier (Tier: 1) }\n20(19-20)% increased Cast Speed\n{ Suffix Modifier (Tier: 5) }\n+24(21-25)% to Cold Resistance\n{ Essence Suffix Modifier (Tier: 3) }\n+34(31-35)% to Lightning Resistance (essence)";
        let item=parse_item(t);
        assert!(item.modifiers.iter().filter(|m| m.has_origin(&crate::parser::Origin::Essence)).all(|m| !m.enabled), "essence unchecked");
        let idx = crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"pseudo","entries":[{"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"}]},
            {"id":"implicit","entries":[{"id":"implicit.stat_2891184298","text":"#% increased Cast Speed","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_2891184298","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.stat_736967255","text":"#% increased Chaos Damage","type":"explicit"},
                {"id":"explicit.stat_4220027924","text":"#% to Cold Resistance","type":"explicit"},
                {"id":"explicit.stat_1671376347","text":"#% to Lightning Resistance","type":"explicit"}]}]}));
        let (body, unmapped)=search_body_with_stats(&item,Some(&idx));
        assert!(unmapped.is_empty(), "{unmapped:?}");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.ring");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"],"false");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        let got: Vec<(&str,f64)>=filters.iter().map(|f|(f["id"].as_str().unwrap(),f["value"]["min"].as_f64().unwrap())).collect();
        assert_eq!(got, vec![
            ("pseudo.pseudo_total_elemental_resistance",52.0),
            ("implicit.stat_2891184298",9.0),
            ("explicit.stat_736967255",35.0),
            ("explicit.stat_2891184298",19.0)], "{body}");
    }
    #[test] fn woe_beads_gold_amulet_exact_base() {
        let t="Item Class: Amulets\nRarity: Rare\nWoe Beads\nGold Amulet\n--------\nItem Level: 82\n--------\n{ Fractured Desecrated Prefix Modifier \"Charged\" (Tier: 1) }\n+2 to Level of all Spell Skills\n+40% to Fire Resistance (suffix)";
        let it=parse_item(t);
        let (body,_)=search_body_with_stats(&it,None);
        assert!(body["query"].get("type").is_none());
        assert!(body["query"].get("name").is_none());
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.amulet");
    }
    #[test] fn item_states_filters_each() {
        for (line,key,val) in [("Corrupted","twice_corrupted","false"),
            ("Twice Corrupted","twice_corrupted","true"),
            ("Mirrored","mirrored","true"),("Sanctified","sanctified","true"),
            ("Unidentified","identified","false")] {
            let t=format!("Item Class: Rings\nRarity: Rare\nX\nPearl Ring\n--------\nItem Level: 80\n--------\n20% increased Cast Speed (suffix)\n--------\n{line}");
            let it=crate::parser::parse_item(&t);
            let (body,_)=search_body_with_stats(&it,None);
            if matches!(line, "Mirrored"|"Sanctified") {
                assert!(body["query"]["filters"]["misc_filters"]["filters"].get(key).is_none(),"{line} any {body}");
            } else {
                assert_eq!(body["query"]["filters"]["misc_filters"]["filters"][key]["option"],val,"{line} {body}");
            }
            if line == "Unidentified" {
                assert_eq!(body["query"]["type"],"Pearl Ring","exact base {body}");
                assert!(body["query"]["filters"]["type_filters"]["filters"]["category"].is_null(),"{body}");
            } else {
                assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.ring");
            }
        }
        // clean = not corrupted, not mirrored/sanctified
        let t="Item Class: Amulets\nRarity: Rare\nX\nSolar Amulet\n--------\nItem Level: 80\n--------\n+10 to Intelligence (suffix)";
        let it=crate::parser::parse_item(t);
        let (body,_)=search_body_with_stats(&it,None);
        let misc=&body["query"]["filters"]["misc_filters"]["filters"];
        assert_eq!(misc["corrupted"]["option"],"false");
        assert_eq!(misc["mirrored"]["option"],"false");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.amulet");
    }
    #[test] fn every_category_maps_and_searches_by_category() {
        for (class, cat) in [
            ("Rings","accessory.ring"),("Amulets","accessory.amulet"),("Belts","accessory.belt"),
            ("Helmets","armour.helmet"),("Body Armours","armour.chest"),("Gloves","armour.gloves"),
            ("Boots","armour.boots"),("Quivers","armour.quiver"),("Foci","armour.focus"),
            ("Bucklers","armour.buckler"),("Tower Shields","armour.towershield"),
            ("Targes","armour.targe"),("Crest Shields","armour.crestshield"),("Shields","armour.shield"),
            ("Bows","weapon.bow"),("Claws","weapon.claw"),("Daggers","weapon.dagger"),
            ("Rune Daggers","weapon.runedagger"),("Sceptres","weapon.sceptre"),("Staves","weapon.staff"),
            ("Warstaves","weapon.warstaff"),("Quarterstaves","weapon.warstaff"),("Wands","weapon.wand"),("Crossbows","weapon.crossbow"),
            ("Spears","weapon.spear"),("Flails","weapon.flail"),("Talismans","weapon.talisman"),
            ("Traps","weapon.trap"),("One Hand Axes","weapon.oneaxe"),("One Hand Maces","weapon.onemace"),
            ("One Hand Swords","weapon.onesword"),("Two Hand Axes","weapon.twoaxe"),
            ("Two Hand Maces","weapon.twomace"),("Two Hand Swords","weapon.twosword"),
            ("Jewels","jewel"),("Abyss Jewels","jewel.abyss"),("Flasks","flask"),("Life Flasks","flask.life"),("Mana Flasks","flask.mana"),
            ("Charms","flask.charm"),("Waystones","map.waystone"),("Tablets","map.tablet"),
            ("Relics","sanctum.relic"),("Skill Gems","gem.activegem"),
            ("Support Gems","gem.supportgem"),("Meta Gems","gem.metagem")] {
            assert_eq!(category_trade_id(class), Some(cat), "{class}");
            let it=parse_item(&format!("Item Class: {class}\nRarity: Rare\nX\nSome Base\n--------\nItem Level: 80"));
            let body=search_body(&it);
            if matches!(class,"Tablets"|"Flasks"|"Life Flasks"|"Mana Flasks"|"Charms"|"Relics") {
                // Exact base type, never the category pool.
                assert_eq!(body["query"]["type"],"Some Base","{class} {body}");
            } else if class=="Tablets" {
                // Tablet searches exact base type like EE2,
                // never the map.tablet category pool.
                assert_eq!(body["query"]["type"],"Some Base","{body}");
                assert!(body["query"]["filters"].get("type_filters").is_none());
            } else if cat!="currency" { assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],cat,"{class} {body}"); }
            assert_eq!(body["query"]["status"]["option"],"securable","{class}");
        }
        // Currency goes exchange, never category search type.
        let cur=parse_item("Item Class: Stackable Currency\nRarity: Currency\nDivine Orb\n--------\nStack Size: 1/10");
        assert!(is_currency_item(&cur));
        assert_eq!(exchange_body("divine")["query"]["want"][0],"divine");
    }
    #[test] fn exchange_multi_prices_alloys_ninja_misses() {
        // Leonardo pillar v0.1.84: Cyclonic and Expansive Alloy
        // showed price unavailable, poe.ninja has no alloy rows.
        // One multi-want exchange query prices both, bait first
        // offer dropped, third cheapest per unit wins.
        let ids = vec!["cyclonic-alloy".to_string(), "expansive-alloy".to_string()];
        let body = exchange_body_multi(&ids);
        assert_eq!(body["query"]["want"][0], "cyclonic-alloy");
        assert_eq!(body["query"]["want"][1], "expansive-alloy");
        let offer = |item: &str, amt: f64, cur: &str| json!({"listing":{"offers":[
            {"exchange":{"currency":cur,"amount":amt},
             "item":{"currency":item,"amount":1,"stock":1}}]}});
        let v = json!({"result":{
            "a": offer("cyclonic-alloy", 1.0, "exalted"),
            "b": offer("cyclonic-alloy", 1.0, "chaos"),
            "c": offer("cyclonic-alloy", 1.0, "chaos"),
            "d": offer("cyclonic-alloy", 2.0, "chaos"),
            "e": offer("expansive-alloy", 1.0, "divine"),
            "f": offer("expansive-alloy", 1.0, "divine"),
            "g": offer("expansive-alloy", 2.0, "divine"),
        }});
        let prices = parse_exchange_unit_prices(&v, 312.0, 24.0,
            &CurrencyRates::new());
        assert!((prices["cyclonic-alloy"].divine - 2.0 / 24.0).abs() < 1e-9, "{prices:?}");
        assert_eq!(prices["expansive-alloy"].divine, 2.0);
        assert_eq!(prices["expansive-alloy"].currency, "divine");
    }
    #[test] fn prismatic_alloy_exchange_ratio_matches_in_game() {
        // Live 2026-12-25: poe.ninja 9 Exalted, in-game 13.
        // Official offers: two 1-Exalted baits, then many
        // 1-Chaos fulfillable orders (1 Chaos = 312/24.51 =
        // 12.7 Exalted). Unfulfillable stock never prices.
        let offer = |amt: f64, cur: &str, stock: f64| json!({"listing":{"offers":[
            {"exchange":{"currency":cur,"amount":amt},
             "item":{"currency":"prismatic-alloy","amount":1,"stock":stock}}]}});
        let v = json!({"result":{
            "a": offer(1.0, "exalted", 1.0),
            "b": offer(1.0, "exalted", 64.0),
            "c": offer(1.0, "chaos", 1.0),
            "d": offer(1.0, "chaos", 3.0),
            "e": offer(1.0, "chaos", 5.0),
            "f": offer(1.0, "divine", 2.0),
        }});
        let prices = parse_exchange_unit_prices(&v, 312.0, 24.51,
            &CurrencyRates::new());
        let exalted = prices["prismatic-alloy"].divine * 312.0;
        assert!((exalted - 12.73).abs() < 0.05, "{exalted}");
    }

    #[test] fn medveds_saga_cluster_beats_stale_ninja() {
        // Live 2026-12-25: in-game 66 Exalted, app 85 from
        // poe.ninja 0.2702 Divine x 314.6. Official bulk offers:
        // ten 1-Chaos baits, exalted 50/55/60 few, twenty real
        // 5-Chaos offers. 5 Chaos = 5/24.26 Divine = 64.8
        // Exalted, the cluster prices it, never bait, never 85.
        let offer = |amt: f64, cur: &str| json!({"listing":{"offers":[
            {"exchange":{"currency":cur,"amount":amt},
             "item":{"currency":"medveds-saga","amount":1,"stock":2}}]}});
        let mut result = serde_json::Map::new();
        for i in 0..10 { result.insert(format!("bait{i}"), offer(1.0, "chaos")); }
        for (i, amt) in [50.0, 50.0, 55.0, 60.0].iter().enumerate() {
            result.insert(format!("ex{i}"), offer(*amt, "exalted"));
        }
        for i in 0..20 { result.insert(format!("real{i}"), offer(5.0, "chaos")); }
        for i in 0..10 { result.insert(format!("div{i}"), offer(1.0, "divine")); }
        let v = json!({"result": result});
        let rates = CurrencyRates::from([("medveds-saga".to_string(), 0.2702)]);
        let prices = parse_exchange_unit_prices(&v, 314.6, 24.26, &rates);
        let exalted = prices["medveds-saga"].divine * 314.6;
        assert_eq!((prices["medveds-saga"].amount, prices["medveds-saga"].currency.as_str()), (5.0, "chaos"));
        assert!((exalted - 64.8).abs() < 0.5, "{exalted}");
    }
    #[test] fn master_workrune_cluster_beats_stale_ninja() {
        // Live 2026-12-25: game exchange 133 Exalted, app 152
        // from poe.ninja 0.4843 Divine x 314.6. Official offers:
        // 5-Chaos x17 bait cluster below the sanity floor,
        // 10-Chaos x25 real cluster, 1-Divine x58 denomination
        // noise. 10 Chaos = 10/24.26 Divine = 129.7 Exalted,
        // reads in Chaos, the market denomination.
        let offer = |amt: f64, cur: &str| json!({"listing":{"offers":[
            {"exchange":{"currency":cur,"amount":amt},
             "item":{"currency":"masterwork-rune","amount":1,"stock":2}}]}});
        let mut result = serde_json::Map::new();
        for i in 0..17 { result.insert(format!("bait{i}"), offer(5.0, "chaos")); }
        for i in 0..25 { result.insert(format!("real{i}"), offer(10.0, "chaos")); }
        for i in 0..58 { result.insert(format!("div{i}"), offer(1.0, "divine")); }
        let v = json!({"result": result});
        let rates = CurrencyRates::from([("masterwork-rune".to_string(), 0.4843)]);
        let prices = parse_exchange_unit_prices(&v, 314.6, 24.26, &rates);
        let p = &prices["masterwork-rune"];
        assert_eq!((p.amount, p.currency.as_str()), (10.0, "chaos"));
        assert!((p.divine * 314.6 - 129.7).abs() < 1.0, "{p:?}");
    }
    #[test] fn omen_deep_stock_cluster_beats_ten_chaos() {
        // Leonardo 2026-12-25 screenshot: Omen of Dextral
        // Crystallisation game exchange 5 Chaos, app 10 Chaos,
        // offers 2, 3, then 5 Chaos stock 1/1/9, Best card
        // 1 Divine. Depth at 5 Chaos is the real market.
        let offer = |amt: f64, cur: &str, stock: u32| json!({"listing":{"offers":[
            {"exchange":{"currency":cur,"amount":amt},
             "item":{"currency":"omen-of-dextral-crystallisation","amount":1,"stock":stock}}]}});
        let mut result = serde_json::Map::new();
        result.insert("a".into(), offer(2.0, "chaos", 1));
        result.insert("b".into(), offer(3.0, "chaos", 1));
        for (i, stock) in [1, 1, 9].iter().enumerate() {
            result.insert(format!("real{i}"), offer(5.0, "chaos", *stock));
        }
        for i in 0..10 { result.insert(format!("ten{i}"), offer(10.0, "chaos", 2)); }
        for i in 0..10 { result.insert(format!("div{i}"), offer(1.0, "divine", 13)); }
        let v = json!({"result": result});
        let rates = CurrencyRates::from([
            ("omen-of-dextral-crystallisation".to_string(), 0.24)]);
        let prices = parse_exchange_unit_prices(&v, 318.0, 24.7, &rates);
        let p = &prices["omen-of-dextral-crystallisation"];
        assert_eq!((p.amount, p.currency.as_str()), (5.0, "chaos"), "{p:?}");
    }
    #[test] fn modal_cluster_beats_thin_cheaper_cluster() {
        // Leonardo flake 2026-12-25: Master Workrune read
        // 9 Chaos, then no item, then poe.ninja 152. Live page:
        // 9 Chaos x4 sellers stock 21, real market 10 Chaos
        // x26 stock 79. A thin cluster just under the modal
        // price flips as sellers come and go; depth decides.
        let offer = |amt: f64, stock: u32| json!({"listing":{"offers":[
            {"exchange":{"currency":"chaos","amount":amt},
             "item":{"currency":"masterwork-rune","amount":1,"stock":stock}}]}});
        let mut result = serde_json::Map::new();
        for (i, stock) in [6, 1, 13, 1, 2].iter().enumerate() {
            result.insert(format!("thin{i}"), offer(9.0, *stock));
        }
        for i in 0..26 {
            result.insert(format!("real{i}"), offer(10.0, 3));
        }
        let v = json!({"result": result});
        let rates = CurrencyRates::from([("masterwork-rune".to_string(), 0.4843)]);
        let prices = parse_exchange_unit_prices(&v, 314.6, 24.26, &rates);
        let p = &prices["masterwork-rune"];
        assert_eq!((p.amount, p.currency.as_str()), (10.0, "chaos"), "{p:?}");
    }
    #[test] fn deep_cheap_cluster_stays_and_far_challenger_never_moves() {
        // Genuinely cheap deep market stays cheap; a deeper
        // cluster 40% above never overrides it.
        let cheap: Vec<(f64, f64, f64, String)> = (0..20)
            .map(|_| (0.20, 3.0, 5.0, "chaos".to_string())).collect();
        let mut offers = cheap.clone();
        offers.extend((0..30).map(|_| (0.28, 5.0, 7.0, "chaos".to_string())));
        let p = pick_cluster_offer(offers, Some(0.30)).unwrap();
        assert_eq!(p.amount, 5.0);
        // Thin cheap, deep near: modal wins.
        let mut offers: Vec<(f64, f64, f64, String)> = (0..5)
            .map(|_| (0.20, 1.0, 5.0, "chaos".to_string())).collect();
        offers.extend((0..20).map(|_| (0.22, 3.0, 6.0, "chaos".to_string())));
        let p = pick_cluster_offer(offers, Some(0.30)).unwrap();
        assert_eq!(p.amount, 6.0);
    }
    #[test] fn exchange_queries_split_divine_from_chaos_exalted() {
        // Live 2026-12-25: mixed have query page was 88 Medved
        // offers, 75 of them 1 Divine, zero 5-Chaos cluster.
        let bodies = exchange_bodies(&["medveds-saga".to_string()]);
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[0]["query"]["have"], json!(["chaos", "exalted"]));
        assert_eq!(bodies[1]["query"]["have"], json!(["divine"]));
        // Merged parse: cluster from chaos page prices it even
        // with a divine page full of 1-Divine offers beside it.
        let offer = |amt: f64, cur: &str| json!({"listing":{"offers":[
            {"exchange":{"currency":cur,"amount":amt},
             "item":{"currency":"medveds-saga","amount":1,"stock":2}}]}});
        let mut chaos_page = serde_json::Map::new();
        for i in 0..20 { chaos_page.insert(format!("r{i}"), offer(5.0, "chaos")); }
        let mut divine_page = serde_json::Map::new();
        for i in 0..75 { divine_page.insert(format!("d{i}"), offer(1.0, "divine")); }
        let rates = CurrencyRates::from([("medveds-saga".to_string(), 0.2702)]);
        let prices = parse_exchange_unit_prices_multi(
            &[json!({"result": chaos_page}), json!({"result": divine_page})],
            314.6, 24.26, &rates);
        assert!((prices["medveds-saga"].divine * 314.6 - 64.8).abs() < 0.5, "{prices:?}");
    }
    #[test] fn divine_page_skipped_for_sub_divine_rows() {
        // Alt+E spam speed: sub-Divine rows need one POST, not
        // two; Divine-priced or unknown rows keep both pages.
        let rates = CurrencyRates::from([
            ("medveds-saga".to_string(), 0.2702),
            ("masterwork-rune".to_string(), 0.4843),
            ("aldurs-legacy".to_string(), 18.0)]);
        assert!(!needs_divine_page(
            &["medveds-saga".into(), "masterwork-rune".into()], &rates));
        assert!(needs_divine_page(&["aldurs-legacy".into()], &rates));
        assert!(needs_divine_page(&["cyclonic-alloy".into()], &rates));
    }
    #[test] fn uncut_gems_route_exchange_by_level() {
        for (name, level, id) in [
            ("Uncut Spirit Gem", 19, "uncut-spirit-gem-19"),
            ("Uncut Skill Gem", 20, "uncut-skill-gem-20"),
            ("Uncut Support Gem", 5, "uncut-support-gem-5"),
        ] {
            let text = format!("Item Class: Uncut Gems\nRarity: Gem\n{name}\n--------\nGem Level: {level}\n--------\nRequires: Level 70\n--------\nItem Level: 82");
            let it = parse_item(&text);
            assert_eq!(uncut_gem_id(&it).as_deref(), Some(id), "{text}");
            assert!(is_currency_item(&it), "{name} prices by level");
            assert_eq!(currency_id_for_item(&it).as_deref(), Some(id));
        }
        assert!(NINJA_TYPES.contains(&"UncutGems"));
        assert!(NINJA_TYPES.contains(&"LineageSupportGems"));
    }
    #[test] fn lineage_support_gems_are_currency_exchange_gem_page() {
        // Leonardo 2026-12-26: Lundara's Gale showed every
        // effect line as a New gear modifier and matched 0,
        // while EE2 shows the currency-like gem page. Rakiata,
        // Garukhan and Atalui are the same lineage shape.
        for (name, id) in [
            ("Lundara's Gale", "lundaras-gale"),
            ("Rakiata's Flow", "rakiatas-flow"),
            ("Garukhan's Resolve", "garukhans-resolve"),
            ("Atalui's Bloodletting", "ataluis-bloodletting"),
        ] {
            let text = format!("Item Class: Support Gems\nRarity: Gem\n{name}\n--------\nSupport, Lineage, Spell\nLevel: 1\nCost Multiplier: 140%\n--------\nRequires: Level 65\nSupport Requirements: +5 Int\n--------\nSupports Storm Skills\n--------\nSupported Skills Trigger Gale every 2.5 seconds\nFires 5 Projectiles\n--------\nPlace into a Skill's Support Gem socket");
            let mut it = parse_item(&text);
            assert!(it.is_gem() && it.is_lineage_gem(), "{name}");
            assert_eq!(it.gem_level, Some(1), "{name}");
            assert!(it.modifiers.is_empty(), "{name}: {:?}", it.modifiers);
            assert!(!crate::parser::has_filter_checkboxes(&it), "{name}");
            assert!(!is_currency_item(&it), "{name} instant table, not bulk");
            assert_eq!(gem_exchange_id(&it).as_deref(), Some(id), "{name}");
            let (body, unmapped) = search_body_with_stats(&it, None);
            assert!(unmapped.is_empty(), "{name}");
            assert_eq!(body["query"]["type"], name, "{name}");
            assert_eq!(body["query"]["status"]["option"], "securable");
            assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"], "gem.supportgem");
            assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"], "false");
            assert!(body["query"]["filters"]["misc_filters"]["filters"].get("gem_level").is_none(),
                "lineage level 1 stays Any: {name}");
            assert_eq!(body["query"]["stats"][0]["filters"], json!([]), "{name}");
            it.gem_level_filter = Some(1);
            let body = search_body(&it);
            assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["gem_level"],
                json!({"min": 1}), "{name} typed level is a min");
        }
        // EE2 table columns from fetch properties.
        let li = parse_listing_item(&json!({
            "typeLine": "Lundara's Gale",
            "properties": [
                {"name": "Level", "values": [["1", 0]]},
                {"name": "Quality", "values": [["+20%", 1]]},
                {"name": "Gem Sockets", "values": [["3", 0]]}
            ],
            "sockets": [{}, {}, {}]
        }));
        assert_eq!(li.gem_level(), Some(1));
        assert_eq!(li.gem_quality(), Some(20));
        assert_eq!(li.gem_sockets(), Some(3));
    }
    #[test] fn verisium_gem_items_price_by_instant_listings_not_exchange() {
        // Leonardo: Verisium specific skills are items, not
        // currency. Exact type + gem category, securable.
        let body = gem_search_body("Triskelion Cascade", "gem.activegem");
        assert_eq!(body["query"]["type"], "Triskelion Cascade");
        assert_eq!(body["query"]["status"]["option"], "securable");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"], "gem.activegem");
        let sup = gem_search_body("Olroth's Conviction", "gem.supportgem");
        assert_eq!(sup["query"]["filters"]["type_filters"]["filters"]["category"]["option"], "gem.supportgem");
        // Level exact, bait dropped, third cheapest prices.
        let v = serde_json::json!({"result": [
            {"id":"a","listing":{"price":{"amount":1,"currency":"chaos"},"indexed":"2026-12-24T00:00:00Z","account":{"name":"x"},"fee":1,"hideout_token":"t"},"item":{"typeLine":"Triskelion Cascade","properties":[{"name":"Level","values":[["19",0]]}]}},
            {"id":"b","listing":{"price":{"amount":10,"currency":"divine"},"indexed":"2026-12-24T00:00:00Z","account":{"name":"x"},"fee":1,"hideout_token":"t"},"item":{"typeLine":"Triskelion Cascade","properties":[{"name":"Level","values":[["19",0]]}]}},
            {"id":"c","listing":{"price":{"amount":11,"currency":"divine"},"indexed":"2026-12-24T00:00:00Z","account":{"name":"x"},"fee":1,"hideout_token":"t"},"item":{"typeLine":"Triskelion Cascade","properties":[{"name":"Level","values":[["19",0]]}]}},
            {"id":"d","listing":{"price":{"amount":12,"currency":"divine"},"indexed":"2026-12-24T00:00:00Z","account":{"name":"x"},"fee":1,"hideout_token":"t"},"item":{"typeLine":"Triskelion Cascade","properties":[{"name":"Level","values":[["19",0]]}]}},
            {"id":"e","listing":{"price":{"amount":2,"currency":"divine"},"indexed":"2026-12-24T00:00:00Z","account":{"name":"x"},"fee":1,"hideout_token":"t"},"item":{"typeLine":"Triskelion Cascade","properties":[{"name":"Level","values":[["20",0]]}]}}
        ]});
        let (listings, _) = parse_fetch_listings(&v, 312.0, 24.0, 1766606400);
        assert_eq!(pick_gem_price(&listings, Some(19)).map(|p| p.divine), Some(12.0));
        assert_eq!(pick_gem_price(&listings, Some(20)).map(|p| p.divine), Some(2.0));
    }
    #[test] fn windscream_and_hands_unique_flavour_excluded_search_name_base() {
        // Leonardo v0.1.38: flavour lines became New checked mods
        // and Windscream / Hands of Wisdom and Action found 0.
        let wind="Item Class: Boots\nRarity: Unique\nWindscream\nFeathered Sandals\n--------\nQuality: +20%\nEnergy Shield: 98 (augmented)\n--------\nRequires: Level 50, 45 Int\n--------\nSockets: S S\n--------\nItem Level: 79\n--------\n{ Rune Modifier }\n5% increased Movement Speed (rune)\n{ Rune Modifier }\n+22% to Fire Resistance (rune)\n--------\n{ Unique Modifier }\n18(15-20)% increased Movement Speed\n{ Unique Modifier }\n100(50-100)% increased Energy Shield\n{ Unique Modifier }\n+10(10-20) to Intelligence\n{ Unique Modifier }\nCurse Skills have 12(10-20)% increased Cast Speed\n{ Unique Modifier }\nCurses have no Activation Delay\n{ Unique Modifier }\nWhispers of Doom\n--------\nCorrupted\n--------\nThe mocking wind, a shielding spell,\nThe haunting screams, a maddening hell";
        let it=parse_item(wind);
        assert!(it.corrupted && it.sockets==2);
        assert!(!it.modifiers.iter().any(|m| m.name.contains("mocking") || m.name.contains("haunting")), "{:?}", it.modifiers.iter().map(|m|&m.name).collect::<Vec<_>>());
        assert!(!it.modifiers.iter().any(|m| m.origin==crate::parser::Origin::Unknown), "unique mods not New");
        // Unique variable rolls checked, increased ES
        // included: uniques carry no property total rows
        // (Doryani's Prototype, Leonardo 2026-12-26, EE2
        // explicit rolls matched 205, our Armour/Evasion
        // total rows plus pseudo matched 3).
        assert!(it.modifiers.iter().filter(|m| m.origin==crate::parser::Origin::Unique
            && m.value.is_some())
            .all(|m| m.enabled));
        assert!(it.property_filters.is_empty(),
            "no ES total row on a unique {:?}", it.property_filters);
        assert!(it.modifiers.iter().filter(|m| m.origin==crate::parser::Origin::Unique && m.value.is_none()).all(|m| !m.enabled));
        let body=search_body(&it);
        assert_eq!(body["query"]["name"],"Windscream");
        assert_eq!(body["query"]["type"],"Feathered Sandals");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["twice_corrupted"]["option"],"false");
        assert!(!body.to_string().contains("mocking"));
        // Socket selector 0/1/2/3 -> total augment sockets min.
        for min in [0,1,2,3] {
            let mut it2=it.clone(); it2.socket_filter_min=Some(Some(min));
            let b=search_body(&it2);
            assert_eq!(b["query"]["filters"]["equipment_filters"]["filters"]["total_augment_sockets"]["min"],min,"{b}");
        }
        // Deleted socket number = explicit Any, no filter.
        let mut any=it.clone(); any.socket_filter_min=Some(None);
        assert!(!search_body(&any).to_string().contains("augment_sockets"));
        let hands="Item Class: Gloves\nRarity: Unique\nHands of Wisdom and Action\nSinister Gloves\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n{ Unique Modifier }\nAdds 1(1-10) to 10(10-20) Lightning Damage to Attacks per 10 Intelligence\n{ Unique Modifier }\n+25(20-30) to Intelligence\n{ Unique Modifier }\n+30(25-35)% to Lightning Resistance\n--------\nCorrupted\n--------\nWisdom is the mother of action,\nand action is the proof of wisdom.";
        let it=parse_item(hands);
        assert_eq!(category_trade_id(&it.item_class),Some("armour.gloves"));
        assert!(!it.modifiers.iter().any(|m| m.name.contains("mother") || m.origin==crate::parser::Origin::Unknown));
        let body=search_body(&it);
        assert_eq!(body["query"]["name"],"Hands of Wisdom and Action");
        assert_eq!(body["query"]["type"],"Sinister Gloves");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],"unique");
    }
    #[test] fn doryani_unique_explicit_rolls_like_ee2() {
        // Leonardo 2026-12-26: EE2 Doryani's Prototype
        // checked 90% increased Armour and Evasion min 85,
        // +72 Life min 70, -33% Lightning Resistance min
        // -35, matched 205 instant. Ours checked Armour 374
        // and Evasion 334 property totals, pseudo -33% total
        // Elemental Resistance min 0 and pseudo Life min 64,
        // matched 3. Unique preset: variable rolls checked
        // at roll minus 10% of range width, fixed mods off,
        // no property rows, no pseudo rows.
        let t="Item Class: Body Armours\nRarity: Unique\nDoryani's Prototype\nScale Mail\n--------\nArmour: 312 (augmented)\nEvasion Rating: 278 (augmented)\n--------\nRequires: Level 37, 34 Str, 34 Dex\n--------\nItem Level: 79\n--------\n{ Unique Modifier }\n90(50-100)% increased Armour and Evasion\n{ Unique Modifier }\n+72(60-80) to maximum Life\n{ Unique Modifier }\n-33(-40--20)% to Lightning Resistance\n{ Unique Modifier }\n+100% of Armour also applies to Lightning Damage\n{ Unique Modifier }\nEnemies in your Presence have Lightning Resistance equal to yours\n{ Unique Modifier }\nLightning Resistance does not affect Lightning damage taken";
        let mut it=parse_item(t);
        assert_eq!(it.modifiers.len(), 6, "{:?}",
            it.modifiers.iter().map(|m|&m.name).collect::<Vec<_>>());
        assert!(it.property_filters.is_empty(),
            "no Armour/Evasion total rows on a unique");
        let checked: Vec<(&str, Option<f64>)> = it.modifiers.iter()
            .filter(|m| m.enabled)
            .map(|m| (m.name.as_str(), m.min)).collect();
        assert_eq!(checked, vec![
            ("90% increased Armour and Evasion", Some(85.0)),
            ("+72 to maximum Life", Some(70.0)),
            ("-33% to Lightning Resistance", Some(-35.0)),
        ], "{checked:?}");
        assert_eq!(it.modifiers[2].range, Some((-40.0, -20.0)),
            "negative roll range survives parsing");
        crate::parser::apply_entry_filter_defaults(&mut it);
        assert_eq!(it.modifiers.iter().filter(|m| m.enabled).count(), 3,
            "entry keeps the EE2 unique preset checked");
        assert!(!it.pseudo_resistance_enabled && !it.pseudo_life_enabled
            && !it.pseudo_mana_enabled && !it.pseudo_es_enabled);
        assert!(crate::stats::pseudo_resistance(&it.modifiers).is_none(),
            "negative total is never a pseudo row");
        let v=json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"},
                {"id":"pseudo.pseudo_total_life","text":"+# total to maximum Life","type":"pseudo"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_3321629045","text":"#% increased Armour and Evasion","type":"explicit"},
                {"id":"explicit.life","text":"# to maximum Life","type":"explicit"},
                {"id":"explicit.stat_1671376347","text":"#% to Lightning Resistance","type":"explicit"}]}]});
        let idx=crate::stats::StatIndex::from_stats_json(&v);
        let (body,unmapped)=search_body_with_stats(&it,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?}");
        assert_eq!(body["query"]["name"],"Doryani's Prototype");
        assert_eq!(body["query"]["type"],"Scale Mail");
        assert!(body["query"]["filters"]["equipment_filters"].is_null(),
            "no ar/ev equipment filters on a unique: {body}");
        let filters=&body["query"]["stats"][0]["filters"];
        let got: Vec<(&str, f64)> = filters.as_array().unwrap().iter()
            .map(|f| (f["id"].as_str().unwrap(),
                f["value"]["min"].as_f64().unwrap())).collect();
        assert_eq!(got, vec![
            ("explicit.stat_3321629045", 85.0),
            ("explicit.life", 70.0),
            ("explicit.stat_1671376347", -35.0),
        ], "{body}");
    }
    #[test] fn victory_tether_belt_flavour_weak_off_query_finds() {
        // Leonardo v0.1.49 screenshot: flavour sentence became a
        // checked New mod, pseudo row labelled New, belt art
        // missing, 0 matched. Live audit 2026-12-24: full set
        // 0, without spell-during-flask + remnants 4 instant.
        let t="Item Class: Belts\nRarity: Rare\nVictory Tether\nInvoking Belt\n--------\nRequires: Level 53\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\n12(8-12)% increased Cast Speed\n{ Implicit Modifier }\nHas 1 Charm Slot\n--------\n{ Suffix Modifier \"of Magma\" (Tier: 1) }\n+31(28-35)% to Fire Resistance\n{ Suffix Modifier \"of Bliss\" (Tier: 1) }\n43(40-49)% increased Mana Regeneration Rate\n{ Suffix Modifier \"of Magnification\" (Tier: 1) }\n13(13-14)% chance for Remnants you pick up to count as picking up an additional Remnant\n{ Prefix Modifier \"Energising\" (Tier: 1) }\n44(44-49)% increased Spell Damage during any Flask Effect\n--------\nIt is our hands that join.";
        let it=parse_item(t);
        assert!(!it.modifiers.iter().any(|m| m.name.contains("hands that join")), "{:?}", it.modifiers.iter().map(|m|&m.name).collect::<Vec<_>>());
        assert!(!it.modifiers.iter().any(|m| m.origin==crate::parser::Origin::Unknown));
        let enabled: Vec<&str> = it.modifiers.iter().filter(|m| m.enabled).map(|m| m.name.as_str()).collect();
        assert!(enabled.iter().any(|n| n.contains("Charm Slot")), "{enabled:?}");
        assert!(enabled.iter().any(|n| n.contains("Cast Speed")), "{enabled:?}");
        assert!(enabled.iter().any(|n| n.contains("Mana Regeneration")), "{enabled:?}");
        assert!(!enabled.iter().any(|n| n.contains("Flask Effect") || n.contains("Remnants")), "{enabled:?}");
        // v0.1.54 belt: fractured armour/thorns + flask situational off.
        let t2="Item Class: Belts\nRarity: Rare\nVictory Tether\nInvoking Belt\n--------\nGrants Skill: Level 12 Purity of Ice\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nHas 1 Charm Slot\n{ Fractured Prefix Modifier \"Abating\" (Tier: 2) }\n+272(268-311) to Armour\n{ Fractured Prefix Modifier \"Edged\" (Tier: 2) }\n68(58-124) to 124(98-145) Physical Thorns damage\n{ Prefix Modifier \"Energising\" (Tier: 1) }\n44(44-49)% increased Spell Damage during any Flask Effect\n{ Suffix Modifier \"of Bliss\" (Tier: 1) }\n43(40-49)% increased Mana Regeneration Rate";
        let it2=parse_item(t2);
        assert_eq!(it2.grants_skill.as_deref(),Some("Purity of Ice"));
        assert!(it2.modifiers.iter().filter(|m|m.name.contains("Armour")||m.name.contains("Thorns")||m.name.contains("Flask")).all(|m|!m.enabled),"{:?}",it2.modifiers.iter().map(|m|(&m.name,m.enabled)).collect::<Vec<_>>());
        assert_eq!(poe2db_slug(&it.base), "Invoking_Belt");
        let v=json!({"result":[
            {"id":"pseudo","entries":[{"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_2891184298","text":"#% increased Cast Speed","type":"implicit"},
                {"id":"implicit.stat_1416292992","text":"Has # Charm Slot","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_3372524247","text":"#% to Fire Resistance","type":"explicit"},
                {"id":"explicit.stat_789117908","text":"#% increased Mana Regeneration Rate","type":"explicit"},
                {"id":"explicit.stat_3422093970","text":"#% chance for Remnants you pick up to count as picking up an additional Remnant","type":"explicit"},
                {"id":"explicit.stat_1014398896","text":"#% increased Spell Damage during any Flask Effect","type":"explicit"}]}]});
        let idx=crate::stats::StatIndex::from_stats_json(&v);
        let (body,unmapped)=search_body_with_stats(&it,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?}");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.belt");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        let ids: Vec<&str>=filters.iter().filter(|f|f["disabled"]==false).filter_map(|f|f["id"].as_str()).collect();
        assert_eq!(ids.len(),4,"{ids:?}");
        assert!(ids.contains(&"pseudo.pseudo_total_elemental_resistance"));
        assert!(ids.contains(&"implicit.stat_1416292992"),"charm implicit searched {ids:?}");
        assert!(ids.contains(&"implicit.stat_2891184298"));
        assert!(ids.contains(&"explicit.stat_789117908"));
    }
    #[test] fn apocalypse_suit_total_es_pseudo_chaos_not_split_shape() {
        // Leonardo screenshot v0.1.70: Apocalypse Suit Vile Robe
        // ES841 Q20, hybrid rune 40, fire 27, cold 21, fractured
        // chaos 19, flat ES +90/+25, inc ES 33 + essence 72.
        // App suggested 15 Divine from 7 exact-shape listings
        // (2,14,15,18,20,20,355). Live official trade audit
        // 2026-12-24: es>=757 + pseudo>=43 + chaos>=17 matched
        // 292 instant, cheapest 2,2,2,4,4,4,4,4,4,5 Divine.
        // EE search aligns tighter: ES841 min 789, pseudo 48
        // min 47, chaos 19 min 17, 3 stats matched 261.
        // without chaos 4638 from 4 Chaos. Default query must
        // be total ES + pseudo + chaos, split components and
        // hybrid rune unchecked (rune already inside 841).
        let t="Item Class: Body Armours\nRarity: Rare\nApocalypse Suit\nVile Robe\n--------\nQuality: +20% (augmented)\nEnergy Shield: 841 (augmented)\n--------\nSockets: S S\n--------\nItem Level: 79\n--------\n{ Rune Modifier }\n40% increased Armour, Evasion and Energy Shield (rune)\n{ Suffix Modifier (Tier: 3) }\n+27% to Fire Resistance\n{ Fractured Suffix Modifier \"of Expulsion\" (Tier: 3) }\n+19(16-19)% to Chaos Resistance\n{ Prefix Modifier \"Incandescent\" (Tier: 2) }\n+90(81-90) to maximum Energy Shield\n{ Prefix Modifier \"Archon's\" (Tier: 2) }\n+25(21-25) to maximum Energy Shield\n{ Suffix Modifier (Tier: 3) }\n33(33-38)% increased Energy Shield\n{ Essence Prefix Modifier \"Dauntless\" (Tier: 4) }\n72(68-79)% increased Energy Shield\n{ Suffix Modifier (Tier: 4) }\n+21% to Cold Resistance\n--------\nFractured Item";
        let item=parse_item(t);
        assert_eq!(item.properties[0].at_quality_20_from(item.quality), 841.0,
            "Q20 body is 841 at Q20, never 1009");
        let enabled: Vec<&str> = item.modifiers.iter().filter(|m| m.enabled)
            .map(|m| m.name.as_str()).collect();
        assert!(enabled.iter().any(|n| n.contains("Chaos Resistance")),
            "fractured chaos checked {enabled:?}");
        assert!(!enabled.iter().any(|n| n.contains("maximum Energy Shield")
            || n.contains("increased Energy Shield")
            || n.contains("Armour, Evasion")), "split/rune off {enabled:?}");
        let idx = crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"pseudo","entries":[
                {"id":"pseudo.pseudo_total_elemental_resistance","text":"+#% total Elemental Resistance","type":"pseudo"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_3372524247","text":"#% to Fire Resistance","type":"explicit"},
                {"id":"explicit.stat_4220027924","text":"#% to Cold Resistance","type":"explicit"},
                {"id":"explicit.stat_2923486259","text":"#% to Chaos Resistance","type":"explicit"},
                {"id":"explicit.stat_4052037485","text":"# to maximum Energy Shield (Local)","type":"explicit"},
                {"id":"explicit.stat_4015621042","text":"#% increased Energy Shield","type":"explicit"}]}]}));
        let (body, unmapped)=search_body_with_stats(&item,Some(&idx));
        assert!(unmapped.is_empty(), "{unmapped:?}");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"armour.chest");
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["es"]["min"],841.0,
            "exact ES841 min {body}");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        let got: Vec<(&str,f64)>=filters.iter().filter(|f|f["disabled"]==false)
            .map(|f|(f["id"].as_str().unwrap(),f["value"]["min"].as_f64().unwrap())).collect();
        assert_eq!(got, vec![
            ("pseudo.pseudo_total_elemental_resistance",47.0),
            ("explicit.stat_2923486259",17.0)], "{body}");
    }
    #[test] fn property_rows_search_equipment_filters_like_ee2() {
        // Leonardo 2026-12-26: shield Armour/Block, helmet
        // Evasion/ES and bow Physical DPS are checked property
        // rows searching equipment_filters ar/block/ev/es/pdps
        // at EE2 Q20 tier-low mins, never hidden filters and
        // never split components.
        let shield=parse_item("Item Class: Tower Shields\nRarity: Rare\nEagle Barrier\nFortress Tower Shield\n--------\nBlock chance: 26%\nArmour: 430 (augmented)\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 5) }\n58(56-67)% increased Armour\n{ Prefix Modifier (Tier: 2) }\n35(33-38)% increased Armour\n{ Suffix Modifier (Tier: 2) }\n+2% to Maximum Lightning Resistance");
        let (body,_)=search_body_with_stats(&shield,None);
        let eq=&body["query"]["filters"]["equipment_filters"]["filters"];
        assert_eq!(eq["ar"]["min"],516.0,"{body}");
        assert!(eq["block"].is_null(), "block starts unchecked {body}");
        let bow=parse_item("Item Class: Bows\nRarity: Rare\nBramble Strike\nIronwood Shortbow\n--------\nPhysical Damage: 56-112 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.25\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 5) }\n43(35-44)% increased Physical Damage");
        let (body,_)=search_body_with_stats(&bow,None);
        let eq=&body["query"]["filters"]["equipment_filters"]["filters"];
        assert_eq!(eq["pdps"]["min"],126.0,"{body}");
        assert!(eq["aps"].is_null() && eq["crit"].is_null(),
            "APS/Crit rows start unchecked {body}");
    }
    #[test] fn elemental_dps_chips_search_not_group_like_ee2() {
        // Miracle Fang (Leonardo 2026-12-26): EE2 Total DPS
        // 197 min 177, Elemental DPS 134 min 121, chips
        // Any/Fire/Lightning with Fire + Lightning selected.
        // The search carries dps/edps equipment mins plus a
        // NOT group excluding flat Cold Damage; Any drops it.
        let idx=crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"explicit","entries":[
                {"id":"explicit.cold","text":"Adds # to # Cold Damage","type":"explicit"},
                {"id":"explicit.fire","text":"Adds # to # Fire Damage","type":"explicit"},
                {"id":"explicit.lightning","text":"Adds # to # Lightning Damage","type":"explicit"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.cold","text":"Adds # to # Cold Damage","type":"implicit"}]},
            {"id":"rune","entries":[
                {"id":"rune.cold","text":"Adds # to # Cold Damage","type":"augment"}]}]}));
        let mut dagger=parse_item("Item Class: Daggers\nRarity: Rare\nMiracle Fang\nCinquedea\n--------\nPhysical Damage: 15-45 (augmented)\nElemental Damage: 32-51 (fire), 1-70 (lightning) (augmented)\nCritical Hit Chance: 15.00%\nAttacks per Second: 1.75\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 5) }\nAdds 1 to 70 Lightning Damage\n{ Prefix Modifier (Tier: 5) }\nAdds 32 to 51 Fire Damage");
        // Entry is Any: no NOT group until chips are picked.
        let (body,_)=search_body_with_stats(&dagger,Some(&idx));
        assert_eq!(body["query"]["stats"].as_array().unwrap().len(),1,
            "entry Any carries no restriction {body}");
        for pf in &mut dagger.property_filters {
            if pf.key=="edps" { pf.elemental_any=false; }
        }
        let (body,_)=search_body_with_stats(&dagger,Some(&idx));
        let eq=&body["query"]["filters"]["equipment_filters"]["filters"];
        assert_eq!(eq["dps"]["min"],197.75,"{body}");
        assert_eq!(eq["edps"]["min"],134.75,"{body}");
        let groups=body["query"]["stats"].as_array().unwrap();
        assert_eq!(groups.len(),2,"{body}");
        assert_eq!(groups[1]["type"],"not","{body}");
        let not_ids:Vec<&str>=groups[1]["filters"].as_array().unwrap()
            .iter().map(|f|f["id"].as_str().unwrap()).collect();
        assert_eq!(not_ids,vec!["explicit.cold","implicit.cold","rune.cold"],
            "{body}");
        // Any: no restriction group at all.
        for pf in &mut dagger.property_filters {
            if pf.key=="edps" { pf.elemental_any=true; }
        }
        let (body,_)=search_body_with_stats(&dagger,Some(&idx));
        assert_eq!(body["query"]["stats"].as_array().unwrap().len(),1,
            "{body}");
        // Right-click type-only: NOT stays, edps number goes.
        for pf in &mut dagger.property_filters {
            if pf.key=="edps" {
                pf.elemental_any=false;
                pf.elemental_types=vec!["Lightning".into()];
                pf.enabled=false;
                pf.elemental_type_only=true;
            }
        }
        let (body,_)=search_body_with_stats(&dagger,Some(&idx));
        let eq=&body["query"]["filters"]["equipment_filters"]["filters"];
        assert!(eq["edps"].is_null(),"{body}");
        let groups=body["query"]["stats"].as_array().unwrap();
        assert_eq!(groups[1]["type"],"not","{body}");
        let not_ids:Vec<&str>=groups[1]["filters"].as_array().unwrap()
            .iter().map(|f|f["id"].as_str().unwrap()).collect();
        assert!(not_ids.contains(&"explicit.fire")
            && not_ids.contains(&"explicit.cold"),"{body}");
    }
    #[test] fn unidentified_tier_exact_base_like_ee2() {
        // Leonardo Obsidian Dagger: EE2 exact base, Magic,
        // ilvl80, Sockets 1, Unidentified: 5, implicit checked,
        // matched 0. Ours matched 10000 generic daggers and
        // showed Unidentified as a New modifier row.
        let t="Item Class: Daggers\nRarity: Magic\nObsidian Dagger\n--------\nPhysical Damage: 10-29\nCritical Hit Chance: 16.00%\nAttacks per Second: 1.80\n--------\nSockets: S\nItem Level: 80\n--------\n{ Implicit Modifier }\nAmbushing Hits with this Weapon Inflict Bleeding\n--------\nUnidentified (Tier 5)";
        let it=parse_item(t);
        assert!(it.unidentified); assert_eq!(it.unidentified_tier,Some(5));
        assert_eq!(it.sockets,1);
        assert!(!it.modifiers.iter().any(|m| m.name.contains("Unidentified")),"{:?}",it.modifiers);
        assert!(!base_item_applies(&it),"no Base item row on unidentified");
        let idx=crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"implicit","entries":[
                {"id":"implicit.stat_ambush","text":"Ambushing Hits with this Weapon Inflict Bleeding","type":"implicit"}]}]}));
        let (body,unmapped)=search_body_with_stats(&it,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Obsidian Dagger","{body}");
        let tf=&body["query"]["filters"]["type_filters"]["filters"];
        assert_eq!(tf["rarity"]["option"],"nonunique","{body}");
        assert!(tf["category"].is_null(),"never generic dagger pool {body}");
        let misc=&body["query"]["filters"]["misc_filters"]["filters"];
        assert_eq!(misc["identified"]["option"],"false");
        assert_eq!(misc["unidentified_tier"]["min"],5);
        assert!(misc["unidentified_tier"].get("max").is_none(),"{body}");
        assert_eq!(misc["ilvl"]["min"],80);
        assert!(!body.to_string().contains("augment_sockets"),
            "sockets chip is information, filter zeroed Crescent Dagger: {body}");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        assert_eq!(filters.len(),1,"implicit only {body}");
        assert_eq!(filters[0]["id"],"implicit.stat_ambush");
    }
    #[test] fn unidentified_crescent_dagger_keeps_filter_no_socket() {
        // Leonardo 2026-12-25: EE2 with the Unidentified: 2
        // label marked matched 8 on Crescent Dagger ilvl82
        // Sockets 1 implicit checked; ours matched 0. Our
        // unidentified filter was right, the default socket
        // filter was the zero. Then ours matched 2 vs EE2 8:
        // live variants proved EE2 sends rarity nonunique
        // and unidentified_tier min only (that pair matched
        // exactly 8, exact rare + exact tier matched 2).
        // Keep exact base, identified=false, ilvl and the
        // checked implicit; send no socket filter.
        let dag=parse_item("Item Class: Daggers\nRarity: Rare\nCrescent Dagger\n--------\nPhysical Damage: 22\nCritical Hit Chance: 15.00%\nAttacks per Second: 2.00\n--------\nSockets: S \nItem Level: 82\n--------\n{ Implicit Modifier }\nAmbushing Strikes are Lunaris Boosted\n--------\nUnidentified (Tier 2)");
        assert!(dag.unidentified); assert_eq!(dag.unidentified_tier,Some(2));
        assert_eq!(dag.sockets,1);
        let idx=crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"implicit","entries":[
                {"id":"implicit.stat_1353356489","text":"Ambushing Strikes are Lunaris Boosted","type":"implicit"}]}]}));
        let (body,unmapped)=search_body_with_stats(&dag,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Crescent Dagger","{body}");
        let tf=&body["query"]["filters"]["type_filters"]["filters"];
        assert_eq!(tf["rarity"]["option"],"nonunique","{body}");
        let misc=&body["query"]["filters"]["misc_filters"]["filters"];
        assert_eq!(misc["identified"]["option"],"false","{body}");
        assert_eq!(misc["unidentified_tier"]["min"],2,"{body}");
        assert!(misc["unidentified_tier"].get("max").is_none(),"{body}");
        assert_eq!(misc["ilvl"]["min"],82,"{body}");
        assert!(!body.to_string().contains("augment_sockets"),
            "no default socket filter: {body}");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        assert_eq!(filters.len(),1,"implicit only {body}");
        assert_eq!(filters[0]["id"],"implicit.stat_1353356489");
    }
    #[test] fn plain_unidentified_ruby_jewel_searches_category_like_ee2() {
        // Leonardo Ruby ilvl80: EE2 matched 10000+, ours 345.
        // Live trade: category jewel + identified=false was
        // 9996; exact Ruby + rare + ilvl>=80 was 345.
        let t="Item Class: Jewels\nRarity: Rare\nRuby\n--------\nItem Level: 80\n--------\nUnidentified";
        let it=parse_item(t);
        assert!(it.unidentified); assert_eq!(it.unidentified_tier,None);
        let (body,unmapped)=search_body_with_stats(&it,None);
        assert!(unmapped.is_empty(),"{unmapped:?}");
        assert!(body["query"].get("type").is_none(),"{body}");
        assert!(body["query"].get("name").is_none(),"{body}");
        let tf=&body["query"]["filters"]["type_filters"]["filters"];
        assert_eq!(tf["category"]["option"],"jewel","{body}");
        assert!(tf.get("rarity").is_none(),"{body}");
        let misc=&body["query"]["filters"]["misc_filters"]["filters"];
        assert_eq!(misc["identified"]["option"],"false","{body}");
        assert!(misc.get("ilvl").is_none(),"no ilvl floor {body}");
        assert!(misc.get("corrupted").is_none(),"{body}");
        assert!(misc.get("mirrored").is_none(),"{body}");
        assert!(misc.get("sanctified").is_none(),"{body}");
        assert!(body["query"]["stats"][0]["filters"].as_array().unwrap().is_empty(),"{body}");
    }
    #[test] fn veiled_desecrated_prefix_chip_and_search_like_ee2() {
        // Leonardo Ghoul Cry, desecrated but not revealed:
        // EE2 Veiled: 1 chip, 5 of 6 stats, matched 2. Ours
        // showed a checked Desecrated Prefix New row plus
        // banner and matched 5 revealed items too.
        let t="Item Class: Staves\nRarity: Rare\nGhoul Cry\nVoltaic Staff\n--------\nSockets: S S \nItem Level: 81\n--------\n{ Prefix Modifier \"Mazarine\" (Tier: 2) }\n+255(249-298) to maximum Mana\n{ Prefix Modifier \"Veiled\" }\nDesecrated Prefix\n{ Suffix Modifier \"of the Skilled\" (Tier: 2) }\n30% reduced Attribute Requirements";
        let it=parse_item(t);
        assert_eq!(it.veiled_count,1);
        assert!(it.desecrated_item);
        assert!(!it.modifiers.iter().any(|m| m.name.contains("Desecrated Prefix")),"{:?}",it.modifiers);
        assert_eq!(it.modifiers.len(),2,"5 of 6 shape, placeholder is not a stat row");
        let (body,unmapped)=search_body_with_stats(&it,None);
        assert!(unmapped.is_empty(),"{unmapped:?}");
        let misc=&body["query"]["filters"]["misc_filters"]["filters"];
        // Live 2026-12-25: desecrated=true matched 4/5
        // Chaos ilvl80, socket filter matched 0, misc
        // ilvl>=81 alone matched EE2's 1/8 Divine.
        assert!(misc.get("desecrated").is_none(),"{body}");
        assert!(misc.get("veiled").is_none(),"{body}");
        assert_eq!(misc["ilvl"]["min"],81,"{body}");
        assert!(!body.to_string().contains("augment_sockets"),
            "veiled sockets chip is not a filter: {body}");
        // Suffix and multiple placeholders count too.
        let it2=parse_item("Item Class: Rings\nRarity: Rare\nX\nGold Ring\n--------\nItem Level: 80\n--------\n{ Suffix Modifier \"Veiled\" }\nDesecrated Suffix\n{ Prefix Modifier \"Veiled\" }\nDesecrated Prefix");
        assert_eq!(it2.veiled_count,2);
        assert!(it2.modifiers.is_empty());
    }
    #[test] fn revealed_magic_base_empty_prefix_like_ee2() {
        // Revealed magic base, one suffix explicit: exact base
        // + checked implicit + checked explicit + empty prefix
        // (official pseudo empty prefix counter).
        let idx=crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"implicit","entries":[
                {"id":"implicit.stat_ambush","text":"Ambushing Hits with this Weapon Inflict Bleeding","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_melee","text":"+# to Level of all Melee Skills","type":"explicit"}]}]}));
        let mut it=parse_item("Item Class: Daggers\nRarity: Magic\nPhantom Kris of Dueling\nObsidian Dagger\n--------\nSockets: S\nItem Level: 80\n--------\n{ Implicit Modifier }\nAmbushing Hits with this Weapon Inflict Bleeding\n{ Suffix Modifier (Tier: 4) }\n+1 to Level of all Melee Skills");
        it.base_item_enabled=true;
        assert_eq!(base_empty_modifier(&it),Some(("pseudo.pseudo_number_of_empty_prefix_mods",1,"Empty Prefix",true)));
        let (body,unmapped)=search_body_with_stats(&it,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Obsidian Dagger");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],"magic");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"],80);
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        let ids: Vec<&str>=filters.iter().map(|f|f["id"].as_str().unwrap()).collect();
        assert_eq!(ids,vec!["implicit.stat_ambush","explicit.stat_melee","pseudo.pseudo_number_of_empty_prefix_mods"],"{body}");
        let empty=filters.iter().find(|f|f["id"]=="pseudo.pseudo_number_of_empty_prefix_mods").unwrap();
        assert_eq!(empty["value"]["min"],1);
        assert_eq!(empty["value"]["max"],1,"exact empty count");
        assert!(empty["value"]["option"].is_null(),"pseudo counter, no option");
    }
    #[test] fn granted_skill_unchecked_default_check_exact_level() {
        // Belt Purity of Ice differential (Leonardo): always
        // starts unchecked, checking searches the exact
        // skill+level stat, unchecking removes it entirely.
        let t="Item Class: Belts\nRarity: Rare\nVictory Tether\nInvoking Belt\n--------\nGrants Skill: Level 12 Purity of Ice\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nHas 1 Charm Slot";
        let mut it=parse_item(t);
        assert!(!it.grants_skill_enabled, "always starts unchecked");
        it.grants_skill_enabled=true;
        let v=json!({"result":[
            {"id":"skill","entries":[
                {"id":"skill.purity_of_ice","text":"Grants Skill: Level # Purity of Ice","type":"skill"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_2759282717","text":"Grants Skill: Purity of Ice","type":"explicit"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_1416292992","text":"Has # Charm Slot","type":"implicit"}]}]});
        let idx=crate::stats::StatIndex::from_stats_json(&v);
        let (body,unmapped)=search_body_with_stats(&it,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?}");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        let skill=filters.iter().find(|f|f["id"]=="skill.purity_of_ice")
            .expect("exact skill stat searched");
        assert_eq!(skill["value"]["min"],12);
        assert_eq!(skill["value"]["max"],12,"exact level, never another level");
        it.grants_skill_enabled=false;
        let (body2,_)=search_body_with_stats(&it,Some(&idx));
        let filters2=body2["query"]["stats"][0]["filters"].as_array().unwrap();
        assert!(!filters2.iter().any(|f|f["id"].as_str().unwrap_or("").contains("purity")),
            "unchecked removes granted skill filter: {filters2:?}");
    }
    #[test] fn base_item_superior_own_rarity_exact_base() {
        // Leonardo 2026-12-27: Base item superior. Exact
        // base in the item's own rarity, never nonunique,
        // never a category pool, empty count exact, checked
        // property rows in the query, fractured identity.
        let idx=crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"skill","entries":[
                {"id":"skill.lightning_bolt","text":"Grants Skill: Level # Lightning Bolt","type":"skill"}]},
            {"id":"implicit","entries":[
                {"id":"implicit.stat_1","text":"+# to Level of all Spell Skills","type":"implicit"},
                {"id":"implicit.stat_9","text":"#% increased Cast Speed","type":"implicit"},
                {"id":"implicit.stat_10","text":"# Suffix Modifier allowed","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.stat_2","text":"#% more Spell Damage","type":"explicit"},
                {"id":"explicit.stat_3","text":"# to maximum Energy Shield (Local)","type":"explicit"},
                {"id":"explicit.stat_4","text":"# to maximum Life","type":"explicit"},
                {"id":"explicit.stat_5","text":"#% to Fire Resistance","type":"explicit"}]}]}));
        let rarity=|b:&Value| b["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"].clone();
        let ids=|b:&Value| b["query"]["stats"][0]["filters"].as_array().unwrap()
            .iter().map(|f|f["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // Rare staff: rare Voltaic Staff, ilvl capped at
        // the useful 81, empty total exact. One prefix on
        // a rare leaves five empty affixes, not one suffix.
        let t="Item Class: Staves\nRarity: Rare\nGrim Branch\nVoltaic Staff\n--------\nGrants Skill: Level 18 Lightning Bolt\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n+2 to Level of all Spell Skills\n{ Prefix Modifier (Tier: 1) }\n74% more Spell Damage";
        let mut it=parse_item(t);
        assert!(!it.base_item_enabled, "starts unchecked");
        activate_base_item(&mut it);
        assert_eq!(base_item_target_rarity(&it),Some("rare"));
        let (body,unmapped)=search_body_with_stats(&it,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Voltaic Staff");
        assert_eq!(rarity(&body),"rare","own rarity, never nonunique {body}");
        assert!(body["query"]["filters"]["type_filters"]["filters"]["category"].is_null(),"{body}");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"],81,"staff cap");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["fractured_item"]["option"],"false");
        assert_eq!(ids(&body),vec!["implicit.stat_1","explicit.stat_2","pseudo.pseudo_number_of_empty_affix_mods"],"{body}");
        let empty=body["query"]["stats"][0]["filters"].as_array().unwrap()
            .iter().find(|f|f["id"]=="pseudo.pseudo_number_of_empty_affix_mods").unwrap();
        assert_eq!(empty["value"]["min"],5);
        assert_eq!(empty["value"]["max"],5,"exact empty total");
        assert!(!is_generic_body(&it,&body), "base search prices the base");
        it.grants_skill_enabled=true;
        let (body,_)=search_body_with_stats(&it,Some(&idx));
        assert_eq!(ids(&body),
            vec!["implicit.stat_1","explicit.stat_2","skill.lightning_bolt","pseudo.pseudo_number_of_empty_affix_mods"],"{body}");
        // Rare body: exact Vile Robe rare, checked ES
        // property enters equipment, empty total exact.
        let t2="Item Class: Body Armours\nRarity: Rare\nApocalypse Suit\nVile Robe\n--------\nEnergy Shield: 841\n--------\nItem Level: 79\n--------\n{ Prefix Modifier (Tier: 2) }\n+90 to maximum Energy Shield\n{ Prefix Modifier (Tier: 2) }\n+25 to maximum Energy Shield\n{ Suffix Modifier (Tier: 4) }\n+27% to Fire Resistance";
        let mut robe=parse_item(t2);
        robe.base_item_enabled=true;
        for m in &mut robe.modifiers { m.enabled = m.name.contains("+90"); }
        let (body,unmapped)=search_body_with_stats(&robe,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Vile Robe");
        assert_eq!(rarity(&body),"rare","{body}");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"],79);
        assert_eq!(ids(&body),vec!["explicit.stat_3","pseudo.pseudo_number_of_empty_affix_mods"],"{body}");
        assert!(body["query"]["filters"]["equipment_filters"]["filters"]["es"]["min"].is_number(),
            "checked ES property enters base query {body}");
        // Every checked explicit enters, no one-prefix cap
        // left over from the old magic target.
        for m in &mut robe.modifiers { m.enabled=true; }
        robe.modifiers[1].name="+25 to maximum Life".into();
        robe.modifiers[1].raw="+25 to maximum Life".into();
        let (body,_)=search_body_with_stats(&robe,Some(&idx));
        assert_eq!(rarity(&body),"rare","{body}");
        assert_eq!(ids(&body),vec!["explicit.stat_3","explicit.stat_4","explicit.stat_5","pseudo.pseudo_number_of_empty_affix_mods"],"{body}");
        // Nothing explicit checked still searches the exact
        // rare base with empty count and typed sockets.
        for m in &mut robe.modifiers { m.enabled=false; }
        robe.socket_filter_min=Some(Some(2));
        assert_eq!(base_item_target_rarity(&robe),Some("rare"));
        let (body,_)=search_body_with_stats(&robe,Some(&idx));
        assert_eq!(rarity(&body),"rare","{body}");
        assert_eq!(ids(&body),vec!["pseudo.pseudo_number_of_empty_affix_mods"],"{body}");
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["total_augment_sockets"]["min"],2,
            "typed socket wins {body}");
        // Own magic item: magic bases, full affixes, no
        // empty row.
        let mut magic=parse_item("Item Class: Body Armours\nRarity: Magic\nStalwart Vile Robe of Magma\nVile Robe\n--------\nItem Level: 80\n--------\n{ Prefix Modifier (Tier: 2) }\n+90 to maximum Energy Shield\n{ Suffix Modifier (Tier: 4) }\n+27% to Fire Resistance");
        magic.base_item_enabled=true;
        for m in &mut magic.modifiers { m.enabled=true; }
        let (body,_)=search_body_with_stats(&magic,Some(&idx));
        assert_eq!(rarity(&body),"magic","{body}");
        assert_eq!(ids(&body),vec!["explicit.stat_3","explicit.stat_5"],"{body}");
        // Own normal item with an implicit: unchecked stays
        // out, checked enters, a checkbox must never lie.
        let mut white=parse_item("Item Class: Rings\nRarity: Normal\nPearl Ring\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\n10% increased Cast Speed");
        white.base_item_enabled=true;
        for m in &mut white.modifiers { m.enabled=false; }
        let (body,_)=search_body_with_stats(&white,Some(&idx));
        assert_eq!(body["query"]["type"],"Pearl Ring");
        assert_eq!(rarity(&body),"normal","{body}");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"],80);
        assert!(ids(&body).is_empty(),"unchecked implicit stays out {body}");
        for m in &mut white.modifiers { m.enabled=true; }
        let (body,_)=search_body_with_stats(&white,Some(&idx));
        assert!(!ids(&body).is_empty(),"checked implicit enters {body}");
        // Distorted Amulet pair stays exact in Normal base.
        let mut distorted=parse_item("Item Class: Amulets\nRarity: Normal\nDistorted Amulet\n--------\nItem Level: 80\n--------\n{ Enchant Modifier }\nAllocates Redblade Discipline\n{ Enchant Modifier }\nAllocates Leeching Toxins\n{ Implicit Modifier }\n-1 Suffix Modifier allowed");
        crate::parser::apply_entry_filter_defaults(&mut distorted);
        let (body,unmapped)=search_body_with_stats(&distorted,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(ids(&body),vec![
            "enchant.stat_2954116742|61309",
            "enchant.stat_2954116742|63431"],"{body}");
        for m in &mut distorted.modifiers {
            if m.name.contains("Suffix Modifier") { m.enabled=true; }
        }
        let (body,_)=search_body_with_stats(&distorted,Some(&idx));
        assert_eq!(ids(&body).len(),3,"checked suffix enters {body}");
        // Normal chancing bases price themselves by default.
        for belt in ["Utility Belt", "Heavy Belt"] {
            let it = parse_item(&format!(
                "Item Class: Belts\nRarity: Normal\n{belt}\n--------\nItem Level: 80"));
            assert!(!it.base_item_enabled);
            assert!(base_item_tab_applies(&it), "high ilvl normal tab");
            let (body, _) = search_body_with_stats(&it, Some(&idx));
            assert_eq!(body["query"]["type"], belt, "{body}");
            assert_eq!(rarity(&body), "normal", "{body}");
            assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"], 80);
            assert!(ids(&body).is_empty(), "{body}");
            assert!(!is_generic_body(&it, &body), "normal base prices");
        }
        // Exceptional Barbed Bracers: exact type without
        // the Exceptional prefix, sockets identity kept.
        let gloves = parse_item("Item Class: Gloves\nRarity: Normal\nExceptional Barbed Bracers\n--------\nEvasion Rating: 163\n--------\nSockets: S S\n--------\nItem Level: 81");
        assert_eq!(gloves.sockets, 2);
        let (body, _) = search_body_with_stats(&gloves, Some(&idx));
        assert_eq!(body["query"]["type"], "Barbed Bracers", "{body}");
        assert_eq!(rarity(&body), "normal", "{body}");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"], 81);
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["total_augment_sockets"]["min"], 2, "{body}");
        assert_eq!(trade_type_base("Exceptional Vile Robe"), "Vile Robe");
        assert_eq!(trade_type_base("Vile Robe"), "Vile Robe");
    }
    #[test] fn base_item_tab_gate_and_empty_modifier_allowed() {
        // Finished quality 20 rare hides the tab even with
        // a strong core; fractured quality 20 shows it.
        let finished=parse_item("Item Class: Bows\nRarity: Rare\nDoom Song\nGemini Bow\n--------\nQuality: +20%\n--------\nItem Level: 82\n--------\n{ Prefix Modifier (Tier: 1) }\nGain 40% of Damage as Extra Cold Damage");
        assert!(!base_item_tab_applies(&finished), "finished q20 hides tab");
        let fractured=parse_item("Item Class: Bows\nRarity: Rare\nDoom Song\nGemini Bow\n--------\nQuality: +20%\n--------\nItem Level: 82\n--------\n{ Fractured Prefix Modifier (Tier: 1) }\nGain 40% of Damage as Extra Cold Damage (fractured)\n--------\nFractured Item");
        assert!(base_item_tab_applies(&fractured), "fractured q20 is base value");
        // Low ilvl normal has no tab, low ilvl magic with
        // a tier 1 core does.
        let low=parse_item("Item Class: Belts\nRarity: Normal\nUtility Belt\n--------\nItem Level: 40");
        assert!(!base_item_tab_applies(&low));
        let low_magic=parse_item("Item Class: Rings\nRarity: Magic\nHoarder's Sapphire Ring\nSapphire Ring\n--------\nItem Level: 40\n--------\n{ Prefix Modifier (Tier: 1) }\n16% increased Rarity of Items found");
        assert!(base_item_tab_applies(&low_magic));
        // Modifier allowed shrinks the suffix capacity:
        // 2 prefixes and 1 suffix on a -1 suffix rare
        // leaves 1 prefix and 1 suffix empty, total 2.
        let mut amulet=parse_item("Item Class: Amulets\nRarity: Rare\nX\nGold Amulet\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n-1 Suffix Modifier allowed\n{ Prefix Modifier (Tier: 1) }\n+90 to maximum Life\n{ Prefix Modifier (Tier: 2) }\n30% increased Chaos Damage\n{ Suffix Modifier (Tier: 1) }\n+40% to Fire Resistance");
        assert_eq!(base_empty_modifier(&amulet),
            Some(("pseudo.pseudo_number_of_empty_affix_mods",2,"Empty Modifier",true)));
        amulet.base_empty_side=Some("suffix".into());
        assert_eq!(base_empty_modifier(&amulet),
            Some(("pseudo.pseudo_number_of_empty_suffix_mods",1,"Empty Suffix",true)));
        amulet.base_empty_side=Some("prefix".into());
        assert_eq!(base_empty_modifier(&amulet),
            Some(("pseudo.pseudo_number_of_empty_prefix_mods",1,"Empty Prefix",true)));
    }
    #[test] fn base_item_five_bases_bow_ghoul_tiara_normal_fractured() {
        // Five bases, different rarity and ilvl, Leonardo
        // 2026-12-27. Bow base identity, Ghoul strong core
        // below tier 2, tiara property checkbox, normal
        // exact base, fractured exceptional quality rare.
        let idx=crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"implicit","entries":[
                {"id":"implicit.charm","text":"Has # Charm Slot","type":"implicit"}]},
            {"id":"explicit","entries":[
                {"id":"explicit.gain_cold","text":"Gain #% of Damage as Extra Cold Damage","type":"explicit"},
                {"id":"explicit.crit_damage","text":"+#% to Critical Damage Bonus","type":"explicit"},
                {"id":"explicit.chaos_level","text":"+# to Level of all Chaos Spell Skills","type":"explicit"},
                {"id":"explicit.more_spell","text":"#% more Spell Damage","type":"explicit"},
                {"id":"explicit.gain_chaos","text":"Gain #% of Damage as Extra Chaos Damage","type":"explicit"},
                {"id":"explicit.life_kill","text":"Gain # Life per enemy killed","type":"explicit"},
                {"id":"explicit.cast","text":"#% increased Cast Speed","type":"explicit"},
                {"id":"explicit.spirit","text":"+# to Spirit","type":"explicit"},
                {"id":"explicit.fire_res","text":"+#% to Fire Resistance","type":"explicit"}]},
            {"id":"desecrated","entries":[
                {"id":"desecrated.gain_chaos","text":"Gain #% of Damage as Extra Chaos Damage","type":"desecrated"}]},
            {"id":"fractured","entries":[
                {"id":"fractured.life_kill","text":"Gain # Life per enemy killed","type":"fractured"}]},
            {"id":"crafted","entries":[
                {"id":"crafted.cast","text":"#% increased Cast Speed","type":"crafted"}]}]}));
        let rarity=|b:&Value| b["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"].clone();
        let main_ids=|b:&Value| b["query"]["stats"][0]["filters"].as_array().unwrap()
            .iter().map(|f|f["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let group_ids=|b:&Value| b["query"]["stats"].as_array().unwrap().iter().skip(1)
            .flat_map(|g| g["filters"].as_array().unwrap().iter()
                .map(|f|f["id"].as_str().unwrap().to_string()).collect::<Vec<_>>())
            .collect::<Vec<_>>();

        // 1. Bow rare ilvl 82: exact Gemini Bow, pdps and
        // crit property identity, gain and tier 3 crit
        // damage checked, phys and attack speed components
        // unchecked behind pdps, empty total 2 exact.
        let mut bow=parse_item("Item Class: Bows\nRarity: Rare\nDoom Song\nGemini Bow\n--------\nPhysical Damage: 80-160 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.30\n--------\nItem Level: 82\n--------\n{ Prefix Modifier (Tier: 2) }\n90% increased Physical Damage\n{ Prefix Modifier (Tier: 1) }\nGain 40% of Damage as Extra Cold Damage\n{ Suffix Modifier (Tier: 3) }\n+35% to Critical Damage Bonus\n{ Suffix Modifier (Tier: 1) }\n12% increased Attack Speed");
        assert!(base_item_tab_applies(&bow));
        activate_base_item(&mut bow);
        let checked: Vec<&str>=bow.modifiers.iter().filter(|m|m.enabled)
            .map(|m|m.name.as_str()).collect();
        assert_eq!(checked,vec![
            "Gain 40% of Damage as Extra Cold Damage",
            "+35% to Critical Damage Bonus"],"{checked:?}");
        assert!(bow.property_filters.iter().any(|p|p.key=="pdps"&&p.enabled));
        assert!(bow.property_filters.iter().any(|p|p.key=="crit"&&p.enabled));
        let (body,unmapped)=search_body_with_stats(&bow,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Gemini Bow");
        assert_eq!(rarity(&body),"rare");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"],82);
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["fractured_item"]["option"],"false");
        assert!(body["query"]["filters"]["equipment_filters"]["filters"]["pdps"]["min"].is_number(),"{body}");
        assert!(body["query"]["filters"]["equipment_filters"]["filters"]["crit"]["min"].is_number(),"{body}");
        assert_eq!(main_ids(&body),vec!["explicit.gain_cold","explicit.crit_damage","pseudo.pseudo_number_of_empty_affix_mods"],"{body}");

        // Tab selections stay separate: Pseudo marking
        // survives a Base item round trip and back.
        let mut tabbed = bow.clone();
        tabbed.base_item_enabled = false;
        for m in &mut tabbed.modifiers {
            m.enabled = m.name.contains("increased Physical");
        }
        switch_base_item(&mut tabbed, true);
        assert!(tabbed.modifiers.iter().any(|m|
            m.name.contains("Extra Cold") && m.enabled));
        for m in &mut tabbed.modifiers {
            if m.name.contains("Extra Cold") { m.enabled = false; }
        }
        switch_base_item(&mut tabbed, false);
        assert!(tabbed.modifiers.iter().all(|m|
            m.enabled == m.name.contains("increased Physical")));
        switch_base_item(&mut tabbed, true);
        assert!(tabbed.modifiers.iter().any(|m|
            m.name.contains("Extra Cold") && !m.enabled));

        // 2. Ghoul staff rare ilvl 82: +5, more tier 3,
        // desecrated gain, fractured suffix and essence
        // cast all identity, ilvl cap 81, empty suffix 1.
        let mut ghoul=parse_item("Item Class: Staves\nRarity: Rare\nGhoul Chant\nVoltaic Staff\n--------\nItem Level: 82\n--------\n{ Prefix Modifier (Tier: 1) }\n+5 to Level of all Chaos Spell Skills\n{ Prefix Modifier (Tier: 3) }\n74% more Spell Damage\n{ Desecrated Prefix Modifier (Tier: 1) }\nGain 49% of Damage as Extra Chaos Damage (desecrated)\n{ Fractured Suffix Modifier (Tier: 4) }\nGain 38 Life per enemy killed (fractured)\n{ Essence Suffix Modifier (Tier: 1) }\n43% increased Cast Speed (essence)\n--------\nFractured Item");
        assert!(base_item_tab_applies(&ghoul));
        activate_base_item(&mut ghoul);
        assert!(ghoul.modifiers.iter().all(|m|m.enabled),"{:?}",ghoul.modifiers);
        let (body,unmapped)=search_body_with_stats(&ghoul,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Voltaic Staff");
        assert_eq!(rarity(&body),"rare");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"],81);
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["fractured_item"]["option"],"true");
        assert_eq!(main_ids(&body),vec!["explicit.chaos_level","explicit.more_spell","desecrated.gain_chaos","fractured.life_kill","crafted.cast","pseudo.pseudo_number_of_empty_suffix_mods"],"{body}");
        assert!(group_ids(&body).is_empty(),"{body}");

        // 3. Tiara magic ilvl 82 from Leonardo photo: ES
        // 204 property enters, increased ES component
        // unchecked, empty suffix 1, typed sockets 0 exact.
        let mut tiara=parse_item("Item Class: Helmets\nRarity: Magic\nUnassailable Magus Tiara\nMagus Tiara\n--------\nEnergy Shield: 204 (augmented)\n--------\nSockets: S\nItem Level: 82\n--------\n{ Prefix Modifier (Tier: 1) }\n80% increased Energy Shield");
        assert!(base_item_tab_applies(&tiara));
        activate_base_item(&mut tiara);
        assert!(!tiara.modifiers[0].enabled,"component behind ES total");
        for pf in &mut tiara.property_filters {
            if pf.key=="es" { pf.min=Some(204.0); }
        }
        tiara.socket_filter_min=Some(Some(0));
        let (body,unmapped)=search_body_with_stats(&tiara,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Magus Tiara");
        assert_eq!(rarity(&body),"magic");
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["es"]["min"],204.0);
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["total_augment_sockets"]["min"],0);
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["total_augment_sockets"]["max"],0);
        assert_eq!(main_ids(&body),vec!["pseudo.pseudo_number_of_empty_suffix_mods"],"{body}");

        // 4. Normal belt ilvl 80: exact base, implicit
        // identity checked on entering Base item.
        let mut belt=parse_item("Item Class: Belts\nRarity: Normal\nUtility Belt\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nHas 1 Charm Slot");
        assert!(base_item_tab_applies(&belt));
        activate_base_item(&mut belt);
        assert!(belt.modifiers[0].enabled);
        let (body,unmapped)=search_body_with_stats(&belt,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Utility Belt");
        assert_eq!(rarity(&body),"normal");
        assert_eq!(main_ids(&body),vec!["implicit.charm"],"{body}");

        // 5. Rare fractured quality 23 body ilvl 82:
        // exceptional quality filters even on rare,
        // fractured identity, ES property, spirit and
        // resistance checked, fractured ES component off.
        let mut robe=parse_item("Item Class: Body Armours\nRarity: Rare\nApocalypse Suit\nVile Robe\n--------\nQuality: +23%\nEnergy Shield: 700 (augmented)\n--------\nItem Level: 82\n--------\n{ Fractured Prefix Modifier (Tier: 1) }\n+90 to maximum Energy Shield (fractured)\n{ Prefix Modifier (Tier: 1) }\n+55 to Spirit\n{ Suffix Modifier (Tier: 2) }\n+40% to Fire Resistance\n--------\nFractured Item");
        assert!(base_item_tab_applies(&robe));
        activate_base_item(&mut robe);
        assert!(!robe.modifiers[0].enabled,"fractured component behind ES");
        assert!(robe.modifiers[1].enabled && robe.modifiers[2].enabled);
        let (body,unmapped)=search_body_with_stats(&robe,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Vile Robe");
        assert_eq!(rarity(&body),"rare");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["quality"]["min"],23);
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["fractured_item"]["option"],"true");
        assert!(body["query"]["filters"]["equipment_filters"]["filters"]["es"]["min"].is_number(),"{body}");
        assert_eq!(main_ids(&body),vec!["explicit.spirit","explicit.fire_res","pseudo.pseudo_number_of_empty_affix_mods"],"{body}");
    }
    #[test] fn sapphire_base_tab_exact_magic_empty_suffix() {
        let idx=crate::stats::StatIndex::from_stats_json(&json!({"result":[
            {"id":"implicit","entries":[{"id":"implicit.cold","text":"+#% to Cold Resistance","type":"implicit"}]},
            {"id":"explicit","entries":[{"id":"explicit.rarity","text":"#% increased Rarity of Items found","type":"explicit"}]}]}));
        let mut it=parse_item("Item Class: Rings\nRarity: Magic\nHoarder's Sapphire Ring\nSapphire Ring\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\n21% to Cold Resistance\n{ Prefix Modifier (Tier: 1) }\n16% increased Rarity of Items found");
        activate_base_item(&mut it);
        assert_eq!(base_empty_modifier(&it),Some(("pseudo.pseudo_number_of_empty_suffix_mods",1,"Empty Suffix",true)));
        let (body,unmapped)=search_body_with_stats(&it,Some(&idx));
        assert!(unmapped.is_empty(),"{unmapped:?} {body}");
        assert_eq!(body["query"]["type"],"Sapphire Ring");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],"magic");
        let filters=body["query"]["stats"][0]["filters"].as_array().unwrap();
        let ids:Vec<&str>=filters.iter().map(|f|f["id"].as_str().unwrap()).collect();
        assert_eq!(ids,vec!["implicit.cold","explicit.rarity","pseudo.pseudo_number_of_empty_suffix_mods"],"{body}");
        assert_eq!(filters[2]["value"]["min"],1);
        assert_eq!(filters[2]["value"]["max"],1,"exact empty suffix");
        assert!(filters[2]["value"]["option"].is_null());
        assert_eq!(it.base_empty_side.as_deref(),Some("suffix"),"preselected missing side");
        it.base_empty_side=Some("prefix".into());
        assert_eq!(base_empty_modifier(&it).unwrap().2,"Empty Prefix");
        it.base_empty_side=Some("any".into());
        assert_eq!(base_empty_modifier(&it).unwrap().0,"pseudo.pseudo_number_of_empty_affix_mods");
    }
    #[test] fn cancel_checkpoint_stops_replaced_generation() {
        assert!(cancel_checkpoint(&|| false).is_ok());
        assert_eq!(cancel_checkpoint(&|| true),
            Err(TradeError::Cancelled));
        assert!(!TradeError::Cancelled.is_rate_limited());
    }
    #[test] fn incomplete_sample_needs_failed_beside_landed() {
        assert!(sample_incomplete(1, 2));
        assert!(!sample_incomplete(0, 2));
        assert!(!sample_incomplete(2, 0));
    }
    #[test] fn progressive_first_page_only_before_extra_pages() {
        assert!(should_publish_first_page(true, 20, 100));
        assert!(!should_publish_first_page(false, 20, 20));
        assert!(!should_publish_first_page(true, 100, 100));
        assert!(!should_publish_first_page(true, 0, 100));
    }
    #[test] fn total_label_10000_plus() {
        assert_eq!(matched_count_label(9_999), "9999");
        assert_eq!(matched_count_label(10_000), "10000+");
        assert_eq!(matched_count_label(10_001), "10000+");
        assert_eq!(total_label(10_000, 10), "10000+ listings");
        assert_eq!(total_label(25_000, 10), "10000+ listings");
        assert_eq!(total_label(75, 10), "75 listings");
        assert_eq!(total_label(6, 6), "6 listings");
    }
    #[test] fn rates_and_icons() {
        let v=json!({"core":{"rates":{"exalted":292.1,"chaos":23.57}}});
        assert_eq!(parse_currency_rates(&v),Some((292.1,23.57)));
        assert!(currency_icon_url("chaos").is_some());
        assert!(currency_icon_url("unknown-thing").is_none());
    }
    #[test] fn common_currency_icons_embedded_offline_matrix() {
        // Leonardo 2027-01-01 photo: 1 Chance and 2 Chance
        // rows had no icon, only 10 Exalted had art. Every
        // common listing currency now carries embedded
        // official art, real trade id and official name,
        // so listings, header, Suggested, Quick, Fair and
        // conversion never wait on network for a price icon.
        let expected = [
            ("divine", "Divine Orb"), ("exalted", "Exalted Orb"),
            ("chaos", "Chaos Orb"), ("mirror", "Mirror of Kalandra"),
            ("vaal", "Vaal Orb"), ("chance", "Orb of Chance"),
            ("annul", "Orb of Annulment"), ("regal", "Regal Orb"),
            ("alch", "Orb of Alchemy"),
            ("aug", "Orb of Augmentation"),
            ("transmute", "Orb of Transmutation"),
            ("jewellers", "Jeweller's Orb"),
            ("fusing", "Orb of Fusing"),
        ];
        assert_eq!(COMMON_CURRENCY_ICONS.len(), expected.len());
        let mut seen: Vec<&[u8]> = Vec::new();
        for (id, name) in expected {
            let bytes = embedded_currency_icon(id)
                .unwrap_or_else(|| panic!("no embedded icon {id}"));
            assert!(bytes.len() > 1000, "{id} art too small");
            assert_eq!(&bytes[..4], b"RIFF", "{id} not webp");
            assert_eq!(&bytes[8..12], b"WEBP", "{id} not webp");
            assert!(!seen.contains(&bytes), "{id} reuses another art");
            seen.push(bytes);
            assert_eq!(official_currency_name(id), Some(name));
            assert!(currency_icon_url(id).is_some(), "{id} no url");
            assert_eq!(currency_id_for_name(name).as_deref(), Some(id),
                "{name} must round trip to {id}");
            // fetch path returns embedded bytes, no network.
            assert_eq!(fetch_currency_icon(id).as_deref(), Some(bytes));
        }
        // Wrong preload aliases from before never resolve.
        for alias in ["annulment", "augmentation", "alchemy"] {
            assert!(embedded_currency_icon(alias).is_none(), "{alias}");
        }
        // Rare fallback still carries official name by id.
        assert_eq!(official_currency_name("orb-of-annulment"),
            Some("Orb of Annulment"));
        assert_eq!(official_currency_name("greater-regal-orb"),
            Some("Greater Regal Orb"));
        assert!(official_currency_name("unknown-thing").is_none());
        assert!(embedded_currency_icon("unknown-thing").is_none());
    }
}
#[cfg(test)]
mod fetch_fixture_tests {
    use super::*; use crate::parser::parse_item;
    #[test] fn endpoints_realm_and_max_ids() {
        assert_eq!(search_url("Conquerors of Wraeclast"),
            "https://www.pathofexile.com/api/trade2/search/poe2/Conquerors%20of%20Wraeclast");
        let ids: Vec<String> = (0..20).map(|i| format!("id{i}")).collect();
        let u = fetch_url(&ids, "q123");
        assert!(u.ends_with("?query=q123&realm=poe2"), "{u}");
        assert_eq!(u.matches("id").count(), 10, "max 10 ids: {u}");
        assert!(!u.contains("id10"), "{u}");
    }
    #[test] fn unique_name_rarity_no_type() {
        let it = parse_item("Item Class: Body Armours\nRarity: Unique\nThe Sunken Vessel\nKnight Armour\n--------\nItem Level: 82");
        let body = search_body(&it);
        assert_eq!(body["query"]["name"], "The Sunken Vessel");
        assert_eq!(body["query"]["type"], "Knight Armour");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
        assert_eq!(body["query"]["status"]["option"], "securable");
    }
    #[test] fn unidentified_unique_searches_type_not_name() {
        for (class, base) in [("Bows","Artillery Bow"),("Two Hand Maces","Forge Maul")] {
            let it = parse_item(&format!("Item Class: {class}\nRarity: Unique\n{base}\n--------\nItem Level: 70\n--------\nUnidentified"));
            let body = search_body(&it);
            assert!(body["query"].get("name").is_none(), "unidentified must not send name: {body}");
            assert_eq!(body["query"]["type"], base);
            assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
            let (b3,_) = search_body_with_stats(&it, None);
            assert_eq!(b3["query"]["type"], base);
            assert!(b3["query"].get("name").is_none());
        }
    }
    #[test] fn chosen_unidentified_unique_searches_name_base_identified_false() {
        // Chooser pick (Leonardo Topaz Ring): identity known,
        // item still unidentified. EE2 matched 54 instant with
        // name + base + Unidentified + implicit stat.
        let mut it = parse_item("Item Class: Rings\nRarity: Unique\nTopaz Ring\n--------\nItem Level: 70\n--------\n{ Implicit Modifier }\n24% to Lightning Resistance (implicit)\n--------\nUnidentified");
        it.name = "Call of the Brotherhood".into();
        let (body, _) = search_body_with_stats(&it, None);
        assert_eq!(body["query"]["name"], "Call of the Brotherhood");
        assert_eq!(body["query"]["type"], "Topaz Ring");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["identified"]["option"], "false");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
    }
    #[test] fn exceptional_serles_grit_exact_physical_sockets() {
        // Leonardo photo 2026-12-28: exceptional unidentified
        // Kalguuran Forgehammer, 3 physical sockets, Grants
        // Level 18 Runic Tempering, Has 3 Sockets implicit.
        // Old query total_augment_sockets>=3 matched 45
        // copies with 2 physical sockets because that filter
        // reads implicit capacity. EE2 rune_sockets>=3 is
        // the empty physical count. Guia total only repeats
        // the flaw.
        let mut it = parse_item("Item Class: One Hand Maces\nRarity: Unique\nExceptional Kalguuran Forgehammer\n--------\nPhysical Damage: 33-55\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.45\n--------\nSockets: S S S\n--------\nItem Level: 81\n--------\nGrants Skill: Level 18 Runic Tempering\n--------\n{ Implicit Modifier }\nHas 3 Sockets (implicit)\n--------\nUnidentified");
        crate::parser::apply_entry_filter_defaults(&mut it);
        assert!(it.unidentified);
        assert_eq!(it.sockets, 3);
        assert!(it.grants_skill_enabled, "known granted skill level filters");
        assert!(!it.modifiers.iter().any(|m| m.enabled
            && crate::parser::is_socket_count_mod(&m.name)),
            "Has Sockets is equipment identity, not a stat row");
        it.name = "Serle's Grit".into();
        let (body, unmapped) = search_body_with_stats(&it, None);
        assert_eq!(body["query"]["name"], "Serle's Grit");
        assert_eq!(body["query"]["type"], "Kalguuran Forgehammer");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["identified"]["option"], "false");
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["total_augment_sockets"]["min"], 3);
        assert_eq!(body["query"]["filters"]["equipment_filters"]["filters"]["rune_sockets"]["min"], 3,
            "physical empty sockets exact: {body}");
        assert!(unmapped.is_empty(), "Has Sockets never New: {unmapped:?}");
        // Quick view physical count agrees with property and
        // sockets array, granted skill pseudo socket aside.
        // Exact quick view photo shape: property and array
        // count 2 once the granted skill pseudo socket is
        // removed, implicit renders the range Has 3(3-3).
        // Circles, Sockets stat and chip all read
        // physical_sockets, so all three show 3.
        let listing = parse_listing_item(&json!({
            "name":"Exceptional Kalguuran Forgehammer",
            "typeLine":"Exceptional Kalguuran Forgehammer",
            "identified":false,
            "properties":[{"name":"Sockets","values":[["S S",0]]}],
            "sockets":[{},{},{}],
            "socketedItems":[{"name":"","typeLine":"Level 18 Runic Tempering"}],
            "implicitMods":["Has 3(3-3) Sockets"]}));
        assert_eq!(listing.sockets, 3);
        assert_eq!(listing.physical_sockets(), 3);
        assert!(listing.socketed.is_empty());
        assert!(listing.grants.iter().any(|g| g.contains("Runic Tempering")));
        // Clipboard variant with no Sockets line: Has 3
        // Sockets alone still gives the overlay 3 circles.
        let mut no_line = parse_item("Item Class: One Hand Maces\nRarity: Unique\nExceptional Kalguuran Forgehammer\n--------\nPhysical Damage: 33-55\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.45\n--------\nItem Level: 81\n--------\nGrants Skill: Level 18 Runic Tempering\n--------\n{ Implicit Modifier }\nHas 3 Sockets (implicit)\n--------\nUnidentified");
        crate::parser::apply_entry_filter_defaults(&mut no_line);
        assert_eq!(no_line.sockets, 3);
    }
    #[test] fn item_icon_fallback_parse() {
        let v=json!({"result":[{"entries":[
            {"name":"Widowhail","type":"Artillery Bow","icon":"https://x/unique.png"},
            {"type":"Artillery Bow","text":"Artillery Bow","icon":"https://x/base.png"}]}]});
        let un=parse_item("Item Class: Bows\nRarity: Unique\nArtillery Bow\n--------\nItem Level: 70");
        assert_eq!(parse_item_icon_from_data(&v,&un).as_deref(), Some("https://x/base.png"));
        let id=parse_item("Item Class: Bows\nRarity: Unique\nWidowhail\nArtillery Bow\n--------\nItem Level: 70");
        assert_eq!(parse_item_icon_from_data(&v,&id).as_deref(), Some("https://x/unique.png"));
        // Identified unique with no unique icon row: never
        // fall back to normal base art (Bonemeld).
        let bonemeld=parse_item("Item Class: Amulets\nRarity: Unique\nBonemeld\nGold Amulet\n--------\nItem Level: 79");
        assert_eq!(item_icon_fallback_names(&bonemeld), vec!["Bonemeld".to_string()]);
        let base_only=json!({"result":[{"entries":[
            {"type":"Gold Amulet","text":"Gold Amulet","icon":"https://x/gold.png"}]}]});
        assert!(parse_item_icon_from_data(&base_only,&bonemeld).is_none());
        // Rift Loop, Topaz Ring: brown ring art from poisoned
        // cache. Base fallback never races metabot uniques,
        // and an og:image naming another item is rejected.
        let ring=parse_item("Item Class: Rings\nRarity: Rare\nRift Loop\nTopaz Ring\n--------\nItem Level: 81");
        assert_eq!(item_icon_fallback_pages(&ring, "Topaz Ring"),
            vec!["https://poe2db.tw/us/Topaz_Ring".to_string()]);
        assert!(icon_url_matches_name(
            "https://cdn.poe2db.tw/image/Art/2DItems/Rings/Basetypes/TopazRing.webp",
            "Topaz Ring"));
        assert!(!icon_url_matches_name(
            "https://cdn.poe2db.tw/image/Art/2DItems/Rings/Basetypes/IronRing.webp",
            "Topaz Ring"));
        assert!(icon_url_matches_name(
            "https://x/SerlesGrit.webp", "Serle's Grit"));
        let unique_pages = item_icon_fallback_pages(&bonemeld, "Bonemeld");
        assert_eq!(unique_pages.len(), 2);
        assert!(!icon_url_matches_name(
            "https://cdn.poe2db.tw/TopazRingLegacy.webp", "Topaz Ring"));
        let serle = parse_item(
            "Item Class: One Hand Maces\nRarity: Unique\nSerle's Grit\nKalguuran Forgehammer\n--------\nItem Level: 81");
        assert!(icon_url_matches_page(&serle, "Serle's Grit",
            "https://cdn.poe2db.tw/image/Art/2DItems/Weapons/OneHandWeapons/OneHandMaces/Uniques/SerlesMasterwork.webp"));
        assert!(!icon_url_matches_page(&ring, "Topaz Ring",
            "https://cdn.poe2db.tw/image/Art/2DItems/Rings/Uniques/CallOfTheBrotherhood.webp"));
        assert!(!icon_url_matches_name(
            "https://cdn.poe2db.tw/IronRing.webp?x=TopazRing", "Topaz Ring"));
        assert_eq!(parse_og_images(
            "<meta content='https://cdn.poe2db.tw/TopazRing.webp?a=1&amp;b=2' property='og:image'>"),
            vec!["https://cdn.poe2db.tw/TopazRing.webp?a=1&b=2".to_string()]);
        assert!(art_url_allowed("https://web.poecdn.com/gen/image/x.png"));
        assert!(!art_url_allowed("http://web.poecdn.com/gen/image/x.png"));
        assert!(!art_url_allowed("https://example.com/TopazRing.webp"));
        let mut webp = b"RIFF".to_vec(); webp.extend([0,0,0,0]);
        webp.extend(b"WEBP"); webp.resize(128, 0);
        assert!(is_art_image_bytes(&webp));
        assert!(!is_art_image_bytes(b"<html>not art</html>"));
    }
    #[test] fn quick_identity_wand_empty_listing_icon() {
        let item = parse_item(
            "Item Class: Wands\nRarity: Rare\nWoe Branch\nWithered Wand\n--------\nItem Level: 80");
        let listing = parse_listing_item(&json!({
            "name": "Woe Branch", "typeLine": "Withered Wand",
            "baseType": "Withered Wand", "rarity": "rare",
            "icon": "",
        }));
        assert!(listing_identity_matches_item(&item, &listing));
        assert!(!listing_icon_matches_item(&item, &listing));
        let other = parse_listing_item(&json!({
            "name": "Other", "typeLine": "Voltaic Wand",
            "baseType": "Voltaic Wand", "rarity": "rare",
            "icon": "",
        }));
        assert!(!listing_identity_matches_item(&item, &other));
    }
    #[test] fn tablet_art_every_type_magic_rare_unique() {
        // Leonardo 2026-12-28: Abyss Tablet magic had no art.
        // Fallback rejected PrecursorTabletAbyss and listing
        // identity used the affixed typeLine as base.
        let types = [
            ("Ritual Tablet", "PrecursorTabletRitual"),
            ("Breach Tablet", "PrecursorTabletBreach"),
            ("Delirium Tablet", "PrecursorTabletDelirium"),
            ("Abyss Tablet", "PrecursorTabletAbyss"),
            ("Expedition Tablet", "PrecursorTabletExpedition"),
            ("Irradiated Tablet", "PrecursorTabletGeneric"),
            ("Overseer Tablet", "PrecursorTabletBoss"),
            ("Temple Tablet", "PrecursorTabletIncursion"),
        ];
        for (base, stem) in types {
            assert_eq!(tablet_art_stem(base), Some(stem));
            let url = format!(
                "https://cdn.poe2db.tw/image/Art/2DItems/Currency/PrecursorTablets/{stem}.webp");
            for rarity in ["Normal", "Magic", "Rare"] {
                let name = if rarity == "Normal" { base.to_string() }
                    else { format!("Test {base}") };
                let item = parse_item(&format!(
                    "Item Class: Tablet\nRarity: {rarity}\n{name}\n{base}\n--------\nItem Level: 81"));
                assert!(icon_url_matches_page(&item, base, &url),
                    "{rarity} {base}");
                // Magic listing: empty name, affixed typeLine,
                // exact baseType. Official icon must match.
                let listing = parse_listing_item(&json!({
                    "name": if rarity == "Rare" { "Godless Test" } else { "" },
                    "typeLine": format!("Breeding {base} of Treasures"),
                    "baseType": base,
                    "rarity": rarity.to_ascii_lowercase(),
                    "icon": "https://web.poecdn.com/gen/image/x/PrecursorTablet.png",
                }));
                assert_eq!(listing.base, base);
                assert!(listing_icon_matches_item(&item, &listing),
                    "listing {rarity} {base}");
            }
            // Wrong tablet type never paints.
            let other = types.iter().find(|(b, _)| *b != base).unwrap();
            let item = parse_item(&format!(
                "Item Class: Tablet\nRarity: Magic\nTest {base}\n{base}\n--------\nItem Level: 81"));
            assert!(!icon_url_matches_page(&item, base, &format!(
                "https://cdn.poe2db.tw/image/Art/2DItems/Currency/PrecursorTablets/{}.webp",
                other.1)), "wrong type {base}");
            // Unidentified unique reads as base art.
            let unidentified = parse_item(&format!(
                "Item Class: Tablet\nRarity: Unique\n{base}\n--------\nItem Level: 81\n--------\nUnidentified"));
            assert!(icon_url_matches_page(&unidentified, base, &url));
        }
        // Identified unique tablet: unique variant on its
        // exact page, base art rejected.
        let freedom = parse_item(
            "Item Class: Tablet\nRarity: Unique\nFreedom of Faith\nRitual Tablet\n--------\nItem Level: 81");
        assert!(icon_url_matches_page(&freedom, "Freedom of Faith",
            "https://cdn.poe2db.tw/image/Art/2DItems/Currency/PrecursorTablets/PrecursorTabletRitualUnique1.webp"));
        assert!(!icon_url_matches_page(&freedom, "Freedom of Faith",
            "https://cdn.poe2db.tw/image/Art/2DItems/Currency/PrecursorTablets/PrecursorTabletRitual.webp"));
        // Exact log shape keeps display name and base apart.
        let abyss = parse_listing_item(&json!({
            "name": "",
            "typeLine": "Breeding Abyss Tablet of Treasures",
            "baseType": "Abyss Tablet",
            "rarity": "magic",
            "icon": "https://web.poecdn.com/gen/image/x/PrecursorTabletAbyss.png",
        }));
        assert_eq!(abyss.name, "Breeding Abyss Tablet of Treasures");
        assert_eq!(abyss.base, "Abyss Tablet");
    }
    #[test] fn currency_exchange_path_never_stackable_type() {
        let it = parse_item("Item Class: Stackable Currency\nRarity: Currency\nGreater Regal Orb\n--------\nStack Size: 3/20");
        assert!(is_currency_item(&it));
        assert_eq!(currency_id_for_name("Greater Regal Orb").as_deref(), Some("greater-regal-orb"));
        assert_eq!(currency_id_for_name("Divine Orb").as_deref(), Some("divine"));
        assert_eq!(currency_id_for_name("Regal Orb").as_deref(), Some("regal"));
        assert_eq!(currency_id_for_name("Orb of Augmentation").as_deref(), Some("aug"));
        assert_eq!(currency_id_for_name("Orb of Alchemy").as_deref(), Some("alch"));
        // Sanguine Iron stuck checking v0.1.37: Forgemark stackable.
        let sang=parse_item("Item Class: Stackable Currency\nRarity: Currency\nSanguine Iron\n--------\nStack Size: 1/20\n--------\nApplies a Greater Forgemark in place of a modifier of your choice on a Weapon or Quiver");
        assert!(is_currency_item(&sang));
        assert_eq!(currency_id_for_name(&sang.name).as_deref(), Some("sanguine-iron"));
        assert_eq!(exchange_body("sanguine-iron")["query"]["want"][0],"sanguine-iron");
        let body = search_body(&it);
        assert_ne!(body["query"]["type"], "Stackable Currency");
        let ex = exchange_body("greater-regal-orb");
        assert_eq!(ex["query"]["want"][0], "greater-regal-orb");
        assert_eq!(ex["query"]["have"][0], "chaos", "split denomination query, no 1-Divine page flood");
    }

    #[test] fn djinn_barya_area_level_band_not_exchange() {
        // Real clipboard fixture, EE2 issue 1124.
        let it = parse_item("Item Class: Trial Coins\nRarity: Currency\nDjinn Barya\n--------\nArea Level: 66\nNumber of Trials: 3\n--------\nItem Level: 66\n--------\nTake this item to the Relic Altar at the Trial of the Sekhemas.");
        assert_eq!(it.area_level, Some(66));
        assert_eq!(it.number_of_trials, Some(3));
        assert!(!is_currency_item(&it), "never bulk exchange slug");
        assert!(it.modifiers.iter().all(|m| !m.enabled), "flavour never a filter: {:?}", it.modifiers);
        let body = search_body(&it);
        assert_eq!(body["query"]["type"], "Djinn Barya");
        assert_eq!(body["query"]["status"]["option"], "securable");
        let area = &body["query"]["filters"]["misc_filters"]["filters"]["area_level"];
        assert_eq!(area["min"], 66);
        assert_eq!(area["max"], 74);
        assert!(body["query"]["filters"]["misc_filters"]["filters"]
            .get("corrupted").is_none());
        assert_eq!(djinn_area_band(44), (44, 44));
        assert_eq!(djinn_area_band(45), (45, 59));
        assert_eq!(djinn_area_band(75), (75, 80));
        assert_eq!(djinn_area_band(80), (80, 80));
    }
    #[test] fn fragment_key_classes_price_on_exchange() {
        // Leonardo 2026-12-27: Kulemak's Invitation, class
        // Map Fragments, opened as gear, flavour became a
        // New mod, 0 matched. Whole family prices by exact
        // type on the exchange, flavour never a modifier,
        // no Identified or Not Corrupted chips, real
        // category on the page.
        for (class, name, id, label) in [
            ("Map Fragments", "Kulemak's Invitation",
             "kulemaks-invitation", "Map Fragment"),
            ("Map Fragments", "Simulacrum", "simulacrum",
             "Map Fragment"),
            ("Fragments", "Ancient Crisis Fragment",
             "ancient-crisis-fragment", "Fragment"),
            ("Splinters", "Breach Splinter", "breach-splinter",
             "Splinter"),
            ("Breachstones", "Breachstone", "breachstone",
             "Breachstone"),
            ("Pinnacle Keys", "Weathered Crisis Fragment",
             "weathered-crisis-fragment", "Pinnacle Key"),
            ("Vault Keys", "Olroth's Reliquary Key",
             "olroths-reliquary-key", "Vault Key"),
            ("Reliquary Keys", "Xesht's Reliquary Key",
             "xeshts-reliquary-key", "Reliquary Key"),
        ] {
            let it = parse_item(&format!(
                "Item Class: {class}\nRarity: Normal\n{name}\n--------\nStack Size: 1/10\n--------\nSomething awaits you in the Well."));
            assert!(is_currency_item(&it), "{class} exchange page");
            assert!(it.modifiers.is_empty(),
                "{class} flavour never a mod: {:?}", it.modifiers);
            assert_eq!(currency_id_for_item(&it).as_deref(),
                Some(id), "{class} exact type id");
            assert_eq!(exchange_body(id)["query"]["want"][0], id);
            assert!(!header_state_chips_apply(&it),
                "{class} no state chips without real filters");
            assert_eq!(header_category_chip(&it), label, "{class}");
            assert_eq!(currency_page_category(&it), label, "{class}");
        }
        // Gear keeps its state chips and rarity chip.
        let gear = parse_item("Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 81");
        assert!(header_state_chips_apply(&gear));
        assert_eq!(header_category_chip(&gear), "Rare");
    }

    #[test] fn stage2_similar_same_checked_stats_category() {
        let it=parse_item("Item Class: Rings\nRarity: Rare\nFate Nail\nPearl Ring\n--------\nItem Level: 81");
        let mut body=search_body(&it);
        body["query"]["type"]=json!("Pearl Ring");
        body["query"]["stats"][0]["filters"]=json!([
            {"id":"explicit.stat_4226189338","value":{"min":4},"disabled":false},
            {"id":"explicit.stat_2891184298","value":{"min":38},"disabled":false}]);
        let b2=similar_body(&it,&body).expect("similar body");
        assert!(b2["query"].get("type").is_none());
        assert_eq!(b2["query"]["filters"]["type_filters"]["filters"]["category"]["option"],"accessory.ring");
        assert_eq!(b2["query"]["stats"],body["query"]["stats"],"same checked attrs");
        // No stats = no widening.
        let mut no_stats=search_body(&it); no_stats["query"]["type"]=json!("Pearl Ring");
        assert!(similar_body(&it,&no_stats).is_none());
    }
    #[test] fn currency_ninja_display_price() {
        assert_eq!(currency_display_price(0.01,300.0),Some((3.0,"exalted".into())));
        assert_eq!(currency_display_price(2.5,300.0),Some((2.5,"divine".into())));
        assert_eq!(currency_display_price(0.0,300.0),None);
    }
    #[test] fn currency_thin_live_market_beats_stale_reference() {
        // Live 2026-12-27 Mirror: offers 1990 and 2000
        // Divine, poe.ninja 2204. Second cheapest live wins.
        let offers = vec![
            (1990.0, 1.0, 1990.0, "divine".to_string()),
            (2000.0, 1.0, 2000.0, "divine".to_string())];
        let p = pick_cluster_offer(offers, Some(2204.0)).unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (2000.0, "divine"));
        // One isolated offer never prices over the reference.
        let one = vec![(1990.0, 1.0, 1990.0, "divine".to_string())];
        assert!(pick_cluster_offer(one, Some(2204.0)).is_none());
        // Denomination bait far under the reference stays out:
        // Auric Gold 1 Divine offers vs 1.69 reference.
        let bait = vec![
            (1.0, 1.0, 1.0, "divine".to_string()),
            (1.0, 2.0, 1.0, "divine".to_string()),
            (2.0, 1.0, 2.0, "divine".to_string())];
        assert!(pick_cluster_offer(bait, Some(1.69)).is_none());
        // Many spread offers are not a thin market.
        let spread: Vec<(f64, f64, f64, String)> = (0..9)
            .map(|i| (0.8 + i as f64 * 0.1, 1.0, 1.0, "divine".into()))
            .collect();
        assert!(pick_cluster_offer(spread, Some(1.0)).is_none());
    }
    #[test] fn currency_exchange_plan_never_pays_itself() {
        // Divine Orb: one page, Chaos and Exalted only.
        let plan = exchange_plan("divine", Some(1.0), None);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0]["query"]["have"], json!(["chaos", "exalted"]));
        // Chaos Orb: Exalted primary, Divine rescue page.
        let plan = exchange_plan("chaos", Some(0.0402), None);
        assert_eq!(plan[0]["query"]["have"], json!(["exalted"]));
        // Exalted Orb: Chaos primary, never Exalted payment.
        let plan = exchange_plan("exalted", Some(0.002672), None);
        assert_eq!(plan[0]["query"]["have"], json!(["chaos"]));
        // Known cheap (Preserved Jawbone 0.008265): one page,
        // the Divine page cannot price it.
        let plan = exchange_plan("preserved-jawbone", Some(0.008265), None);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0]["query"]["have"], json!(["chaos", "exalted"]));
        // Expensive: Divine primary, cheap rescue second.
        let plan = exchange_plan("mirror", Some(2204.0), None);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0]["query"]["have"], json!(["divine"]));
        assert_eq!(plan[1]["query"]["have"], json!(["chaos", "exalted"]));
        // Unknown magnitude keeps the Divine rescue.
        assert_eq!(exchange_plan("cyclonic-alloy", None, None).len(), 2);
        // Minimum stock rides the query only when set.
        let plan = exchange_plan("chaos", Some(0.04), Some(37));
        assert_eq!(plan[0]["query"]["minimum"], json!(37));
        assert!(exchange_plan("chaos", Some(0.04), None)[0]["query"]
            .get("minimum").is_none());
    }
    #[test] fn currency_multi_offer_and_unfulfillable_dropped() {
        let v = json!({"id":"q","total":3,"result":{
            "multi":{"listing":{"indexed":"2026-12-24T14:50:00Z",
                "account":{"name":"a"},"offers":[
                {"exchange":{"currency":"chaos","amount":5},
                 "item":{"currency":"x","amount":1,"stock":9}},
                {"exchange":{"currency":"divine","amount":1},
                 "item":{"currency":"y","amount":1,"stock":9}}]}},
            "thin":{"listing":{"indexed":"2026-12-24T14:50:00Z",
                "account":{"name":"b"},"offers":[
                {"exchange":{"currency":"chaos","amount":100},
                 "item":{"currency":"x","amount":200,"stock":2}}]}},
            "real":{"listing":{"indexed":"2026-12-24T14:50:00Z",
                "account":{"name":"c"},"offers":[
                {"exchange":{"currency":"chaos","amount":15},
                 "item":{"currency":"x","amount":1,"stock":600}}]}}}});
        let now = iso8601_to_unix("2026-12-24T15:00:00Z").unwrap();
        let l = parse_exchange_listings(&v, 374.2, 24.87, now);
        assert_eq!(l.len(), 1, "multi-offer and stock<lot dropped: {l:?}");
        assert_eq!(l[0].seller, "c");
        assert_eq!(fulfillable_lots(600.0, 20.0), 30);
        assert_eq!(fulfillable_lots(965.0, 1.0), 965);
        assert_eq!(fulfillable_lots(2.0, 200.0), 0);
        let rates = CurrencyRates::from([("x".to_string(), 0.6)]);
        assert!(parse_exchange_unit_prices_multi(
            std::slice::from_ref(&v), 374.2, 24.87, &rates).is_empty(),
            "one real offer left, multi-offer never clusters");
    }
    #[test] fn currency_fallback_denomination_follows_market() {
        // Chaos-negotiating item, reference prices it, display
        // still reads Chaos. Unified magnitude otherwise.
        assert_eq!(currency_display_price_market(
            0.2, 374.2, 24.87, Some("chaos")),
            Some((0.2 * 24.87, "chaos".into())));
        assert_eq!(currency_display_price_market(
            1.5, 374.2, 24.87, None).unwrap().1, "exalted",
            "unified with display_price: Divine only from 2");
        assert_eq!(currency_display_price_market(
            0.002, 374.2, 24.87, None).unwrap().1, "chaos");
        assert_eq!(currency_display_price_market(
            2.5, 374.2, 24.87, None), Some((2.5, "divine".into())));
    }
    #[test] fn ninja_rebase_when_primary_is_exalted() {
        // Early league quoted in Exalted: Divine line reads
        // 374.2 Exalted, Chaos line 15 Exalted, Jawbone 3.09.
        let v = json!({"core":{"primary":"exalted",
                "rates":{"chaos":0.0664}},
            "lines":[
                {"id":"divine","primaryValue":374.2},
                {"id":"chaos","primaryValue":15.0},
                {"id":"preserved-jawbone","primaryValue":3.09},
                {"id":"exalted","primaryValue":1.0}]});
        let map = parse_currency_rates_map(&v);
        assert!((map["chaos"] - 15.0 / 374.2).abs() < 0.0001, "{map:?}");
        assert!((map["preserved-jawbone"] - 3.09 / 374.2).abs() < 0.0001);
        assert!((map["exalted"] - 1.0 / 374.2).abs() < 0.00001);
        assert_eq!(map["divine"], 1.0);
        let (ex, chaos) = parse_currency_rates(&v).unwrap();
        assert!((ex - 374.2).abs() < 0.1, "{ex}");
        assert!((chaos - 374.2 / 15.0).abs() < 0.1, "{chaos}");
        // Unknowable factor: no reference prices, never wrong.
        let bad = json!({"core":{"primary":"exalted"},
            "lines":[{"id":"chaos","primaryValue":15.0}]});
        let map = parse_currency_rates_map(&bad);
        assert!(!map.contains_key("chaos"), "{map:?}");
    }
    #[test] fn currency_stack_have_from_clipboard() {
        let it = parse_item("Item Class: Stackable Currency\nRarity: Currency\nChaos Orb\n--------\nStack Size: 37/40");
        assert_eq!(item_stack_have(&it), Some(37));
        let bare = parse_item("Item Class: Stackable Currency\nRarity: Currency\nChaos Orb");
        assert_eq!(item_stack_have(&bare), None);
    }
    #[test] fn fetch_fixture_parses_listings() {
        // Recorded shape of GET /api/trade2/fetch/...&realm=poe2
        let v = json!({"result":[
            {"id":"a1","listing":{"indexed":"2026-12-24T14:50:00Z","fee":1,"in_demand":true,
                "price":{"amount":2,"currency":"divine"},"account":{"name":"seller1"},
                "hideout_token":"e30.eyJ0b2siOiJoaWRlb3V0IiwiZXhwIjoyMDAwMDAwMDAwfQ.sig"},
             "item":{"icon":"https://example.invalid/i.png","name":"<<set:MS>><<set:M>><<set:S>>The Sunken Vessel",
                "typeLine":"Knight Armour","ilvl":82,"corrupted":true,
                "implicitMods":["+50 to Spirit"],
                "explicitMods":["+38 to Intelligence","24% increased Cast Speed","Grants Skill: Level 18 Cast on Critical"],
                "fracturedMods":["+96 to maximum Life"],
                "properties":[{"name":"Armour","values":[["400",1]]}],
                "requirements":[{"name":"Level","values":[["70",0]]}]}},
            {"id":"a2","listing":{"indexed":"2026-12-24T14:00:00Z","fee":null,
                "price":{"amount":300,"currency":"exalted"},"account":{"name":"seller2"},
                "whisper_token":"e30.eyJ0b2siOiJ3aGlzcGVyIiwiZXhwIjoyMDAwMDAwMDAwfQ.sig",
                "hideout_token":"must-not-be-read"},
             "item":{"icon":""}},
            {"id":"a3","listing":{"indexed":"2026-12-24T14:55:00Z","fee":1,
                "price":{"amount":5,"currency":"mirror"},"account":{"name":"seller3"}},
             "item":{"icon":""}},
            null]});
        let now = iso8601_to_unix("2026-12-24T15:00:00Z").unwrap();
        let (listings, skipped) = parse_fetch_listings(&v, 300.0, 24.0, now);
        // Unknown currency (mirror, no rate) kept with name, not skipped.
        assert_eq!(listings.len(), 3); assert_eq!(skipped, 1);
        assert_eq!(listings[2].currency, "mirror"); assert_eq!(listings[2].price_divine, 0.0);
        assert_eq!(listings[0].price_divine, 2.0);
        assert!(listings[0].instant_buyout && listings[0].in_demand);
        assert!(listings[0].can_travel_to_hideout_for(1_700_000_000, "buyer#1"));
        assert!(!listings[0].can_travel_to_hideout_for(1_700_000_000, "seller1"),
            "own listing labelled Yours, no travel");
        assert!(listings[0].is_own("seller1"));
        assert!(listings[1].hideout_token.is_empty(),
            "in-person whisper token never stored");
        assert!(!listings[1].can_travel_to_hideout_for(1_700_000_000, "buyer#1"));
        assert_eq!(listings[0].age_minutes, 10.0);
        assert_eq!(listings[1].price_divine, 1.0);
        assert!(!listings[1].instant_buyout);
        // Eye hover compare data: full listing item, markup stripped,
        // grants pulled out of explicit mods, never our item again.
        let li = &listings[0].item;
        assert_eq!(li.name, "The Sunken Vessel");
        assert_eq!(li.base, "Knight Armour");
        assert_eq!(li.item_level, Some(82));
        assert!(li.corrupted);
        assert_eq!(li.icon, "https://example.invalid/i.png");
        assert_eq!(li.implicit_mods, vec!["+50 to Spirit"]);
        assert_eq!(li.explicit_mods, vec!["+38 to Intelligence", "24% increased Cast Speed"]);
        assert_eq!(li.fractured_mods, vec!["+96 to maximum Life"]);
        assert_eq!(li.grants, vec!["Grants Skill: Level 18 Cast on Critical"]);
        assert_eq!(li.properties, vec!["Armour: 400"]);
        assert_eq!(li.requirements, vec!["Level: 70"]);
        assert_eq!(li.explicit_all().len(), 3);
        assert!(listings[1].item.is_empty());
    }
    #[test] fn listing_item_all_mod_families() {
        let item = json!({"name":"X","typeLine":"Lunar Amulet","ilvl":80,
            "desecratedMods":["+2 to Level of all Spell Skills"],
            "craftedMods":["+20 to maximum Mana"],
            "enchantMods":["10% increased Rarity of Items found"],
            "runeMods":["+18% to Cold Resistance"],
            "sockets":[{},{}],
            "socketedItems":[{"name":"","typeLine":"Betrayal of Aldur"},
                             {"name":"Greater Glacial Rune","typeLine":"Greater Glacial Rune"}],
            "implicitMods":[{"name":"+38 to Spirit"}],
            "extended":{"mods":{"desecrated":[{"name":"x","tier":"P1"}],
              "crafted":[{"name":"y","tier":"S2"}]}}});
        let li = parse_listing_item(&item);
        assert_eq!(li.implicit_mods, vec!["+38 to Spirit"]);
        assert_eq!(li.explicit_all(), vec![
            "+2 to Level of all Spell Skills", "+20 to maximum Mana",
            "10% increased Rarity of Items found", "+18% to Cold Resistance"]);
        // Quick view: sockets, rune names, origin per line.
        assert_eq!(li.sockets, 2);
        assert_eq!(li.socketed, vec!["Betrayal of Aldur", "Greater Glacial Rune"]);
        assert_eq!(li.origin_of("+2 to Level of all Spell Skills"), Some("Desecrated"));
        assert_eq!(li.origin_of("+18% to Cold Resistance"), Some("Rune"));
        // Rune effects never enter modifier comparison rows.
        assert!(!li.explicit_compare().iter().any(|l| l.contains("Cold Resistance")),
            "{:?}", li.explicit_compare());
        assert_eq!(li.origin_of("+38 to Spirit"), None);
        assert_eq!(li.tier_of("+2 to Level of all Spell Skills"), Some(1));
        assert_eq!(li.tier_of("+20 to maximum Mana"), Some(2));
        // Sigil of Power in socketedItems is granted skill, not rune.
        let sigil = parse_listing_item(&json!({"name":"Grim Branch","typeLine":"Chiming Staff",
            "sockets":[{},{},{}],
            "socketedItems":[{"name":"","typeLine":"Sigil of Power"},
                             {"name":"","typeLine":"Astrid's Creativity"},
                             {"name":"","typeLine":"Hedgewitch Assandra's Rune of Wisdom"}],
            "runeMods":["Sigil of Power","+1 to Level of all Spell Skills"]}));
        assert_eq!(sigil.socketed.len(), 2);
        assert!(!sigil.socketed.iter().any(|n| n.contains("Sigil")));
        assert_eq!(sigil.sockets, 2, "only real rune sockets");
        assert!(sigil.grants.iter().any(|g| g.contains("Sigil of Power")));
        assert_eq!(sigil.rune_mods, vec!["+1 to Level of all Spell Skills"]);
        // Torment Spire 2026-12-27: Level-prefixed skill in
        // socketedItems is a grant, one real rune with its
        // official icon URL, sockets never under rune count.
        let torment = parse_listing_item(&json!({"name":"Torment Spire",
            "typeLine":"Sanctified Staff",
            "properties":[{"name":"Sockets","values":[["S",0]]}],
            "socketedItems":[
                {"name":"","typeLine":"Level 18 Chaos Bolt",
                 "icon":"https://example.invalid/chaosbolt.webp"},
                {"name":"","typeLine":"Jiquani's Soul Core of Malediction",
                 "icon":"https://example.invalid/jiquani.webp"}]}));
        assert_eq!(torment.socketed,
            vec!["Jiquani's Soul Core of Malediction"]);
        assert_eq!(torment.socketed_icons, vec![(
            "Jiquani's Soul Core of Malediction".to_string(),
            "https://example.invalid/jiquani.webp".to_string())]);
        assert_eq!(torment.sockets, 1);
        assert!(torment.grants.iter().any(|g| g.contains("Chaos Bolt")),
            "{:?}", torment.grants);
        assert_eq!(strip_trade_markup("<<set:S>>Widowhail"), "Widowhail");
        assert_eq!(strip_trade_markup("+20% to Maximum [Quality]"), "+20% to Maximum Quality");
        assert_eq!(strip_trade_markup("36% increased [Chaos] Damage"), "36% increased Chaos Damage");
        assert_eq!(strip_trade_markup("15% increased [ItemRarity|Rarity of Items] found"), "15% increased Rarity of Items found");
        assert_eq!(strip_trade_markup("+28% to [Resistances|Lightning Resistance]"), "+28% to Lightning Resistance");
    }
    #[test] fn listing_fractured_source_flags() {
        // Live fetch shape: reforge results carry
        // flags.forgemarked, placeholders flags.forgemark and
        // hash fractured.forgemarked|11..14 for Bloodmarked.
        let forge = parse_listing_item(&json!({"name":"X","typeLine":"Topaz Ring",
            "explicitMods":[{"description":"13% increased Cast Speed",
                "domain":"fractured","hash":"stat.fractured.stat_2891184298",
                "flags":{"fractured":true,"forgemarked":true},
                "mods":[{"name":"of Nimbleness","tier":"S4"}]}]}));
        assert_eq!(forge.origin_of("13% increased Cast Speed"), Some("Forgemark"));
        let blood = parse_listing_item(&json!({"name":"X","typeLine":"Spectral Kris",
            "explicitMods":[{"description":"[Bloodmark|Bloodmarked] by Komaki",
                "domain":"fractured","hash":"stat.fractured.forgemarked|11",
                "flags":{"fractured":true,"forgemark":true},
                "mods":[{"tier":"S1"}]}]}));
        assert_eq!(blood.origin_of("Bloodmarked by Komaki"), Some("Bloodmark"));
        let breach = parse_listing_item(&json!({"name":"X","typeLine":"Gold Amulet",
            "fracturedMods":["+20% to Maximum Quality"]}));
        assert_eq!(breach.origin_of("+20% to Maximum Quality"), Some("Breach"));
        let orb = parse_listing_item(&json!({"name":"X","typeLine":"Voltaic Staff",
            "fracturedMods":["Gain 38 Life per enemy killed"]}));
        assert_eq!(orb.origin_of("Gain 38 Life per enemy killed"),
            Some("Fractured"), "no flag proof, never guess the orb");
    }
    #[test] fn listing_origin_flags_current_fetch_shape() {
        // Current GGG fetch shape: no fracturedMods,
        // desecratedMods, craftedMods or mutatedMods
        // arrays. Every explicit line is an ItemMod in
        // explicitMods and origin proof rides in flags.
        // Reading only fractured flags left CoW red as
        // the only colored quick origin (Leonardo
        // Behemoth Branch photo 2027-01-01).
        let li = parse_listing_item(&json!({
            "name":"Behemoth Branch","typeLine":"Chiming Staff",
            "ilvl":81,
            "enchantMods":["+1 to Level of all Spell Skills"],
            "bondedMods":[
                "Bonded: Archon recovery period expires 30% faster"],
            "explicitMods":[
              {"description":"98% more Spell Damage",
               "domain":"explicit","flags":{"fractured":true},
               "mods":[{"name":"x","tier":"P1"}]},
              {"description":"+5 to Level of all Chaos Spell Skills",
               "domain":"explicit",
               "mods":[{"name":"x","tier":"P1"}]},
              {"description":"Gain 46% of Damage as Extra Chaos Damage",
               "domain":"explicit","flags":{"desecrated":true},
               "mods":[{"name":"x","tier":"P1"}]},
              {"description":"30% reduced Attribute Requirements",
               "domain":"fractured",
               "flags":{"fractured":true,"forgemarked":true},
               "mods":[{"name":"x","tier":"S1"}]},
              {"description":"+2 to Maximum number of Elemental Infusions",
               "domain":"explicit",
               "mods":[{"name":"x","tier":"S1"}]},
              {"description":"Gain 12% of Elemental Damage as Extra Cold Damage",
               "domain":"explicit","flags":{"crafted":true},
               "mods":[{"name":"x","tier":"S1"}]},
              {"description":"47% increased Cast Speed",
               "domain":"explicit","flags":{"crafted":true},
               "mods":[{"name":"x","tier":"S1"}]},
              {"description":"+42% to Fire Resistance",
               "domain":"explicit","flags":{"crafted":true},
               "mods":[{"name":"x","tier":"S1"}]},
              {"description":"20% increased maximum Energy Shield",
               "domain":"explicit","flags":{"mutated":true},
               "mods":[{"name":"x","tier":"P1"}]},
              {"description":"+20% to Maximum Quality",
               "domain":"explicit",
               "flags":{"fractured":true,"crafted":true,"breach":true},
               "mods":[{"name":"x","tier":"P1"}]},
              {"description":"Desecrated Suffix",
               "domain":"explicit","flags":{"veiled":true},
               "mods":[{"name":"x","tier":"S1"}]},
              {"description":"20% increased Evasion and Energy Shield",
               "domain":"corrupted",
               "mods":[{"name":"x","tier":"P1"}]}],
            "runeMods":["+18% to Cold Resistance"]}));
        let origin = |needle: &str| li.quick_mod_lines().into_iter()
            .find(|l| l.text.contains(needle))
            .and_then(|l| l.origin);
        assert_eq!(origin("98% more").as_deref(), Some("Fractured"));
        assert_eq!(origin("+5 to Level"), None);
        assert_eq!(origin("Gain 46%").as_deref(), Some("Desecrated"));
        assert_eq!(origin("reduced Attribute").as_deref(),
            Some("Forgemark"));
        assert_eq!(origin("+2 to Maximum"), None);
        // Transcendent alloy pair is Crafted, never two
        // essences inferred from each half.
        assert_eq!(origin("Gain 12%").as_deref(), Some("Crafted"));
        assert_eq!(origin("47% increased Cast").as_deref(),
            Some("Crafted"));
        // Crafted singleton guarantee is Essence.
        assert_eq!(origin("Fire Resistance").as_deref(),
            Some("Essence"));
        assert_eq!(origin("maximum Energy Shield").as_deref(),
            Some("Mutated"));
        assert_eq!(origin("Maximum Quality").as_deref(),
            Some("Breach"));
        assert_eq!(origin("Desecrated Suffix").as_deref(),
            Some("Veiled"));
        assert_eq!(origin("Evasion and Energy").as_deref(),
            Some("Corrupted"));
        assert_eq!(origin("Bonded:").as_deref(), Some("Enchant"));
        assert_eq!(li.origin_of("+18% to Cold Resistance"),
            Some("Rune"));
        // Identical text, different origins: occurrence
        // order decides, first line never colors both.
        let dup = parse_listing_item(&json!({
            "name":"X","typeLine":"Topaz Ring",
            "explicitMods":[
              {"description":"20% increased Cast Speed",
               "domain":"explicit","flags":{"crafted":true},
               "mods":[{"name":"x","tier":"S1"}]},
              {"description":"20% increased Cast Speed",
               "domain":"explicit",
               "mods":[{"name":"x","tier":"S1"}]}]}));
        let origins: Vec<_> = dup.quick_mod_lines().into_iter()
            .map(|l| l.origin).collect();
        assert_eq!(origins, vec![Some("Essence".to_string()), None]);
    }
    #[test] fn listing_tiers_affix_letter_and_extended_covers_all() {
        // Screenshot v0.1.52: Pandemonium Grip listing side had
        // no tier chips at all. Trade sends P4/S2, and extended
        // explicit covers fractured lines living in their array.
        let li = parse_listing_item(&json!({
            "name":"Pandemonium Grip","typeLine":"Sirenscale Gloves","ilvl":81,
            "explicitMods":["+95 to maximum Mana","+48 to maximum Energy Shield",
                "+36 to Dexterity"],
            "fracturedMods":["+38% to Cold Resistance"],
            "extended":{"mods":{"explicit":[
                {"name":"a","tier":"P3"},{"name":"b","tier":"P1"},
                {"name":"c","tier":"S2"},{"name":"d","tier":"S2"}]}}}));
        assert_eq!(li.tier_of("+95 to maximum Mana"), Some(3));
        assert_eq!(li.tier_of("+48 to maximum Energy Shield"), Some(1));
        assert_eq!(li.tier_of("+36 to Dexterity"), Some(2));
        assert_eq!(li.tier_of("+38% to Cold Resistance"), Some(2));
    }
    #[test] fn listing_tiers_real_fetch_object_shape() {
        // Live fetch 2026-12-24: explicitMods objects carry
        // mods[0].tier P3/S7, extended.mods absent entirely.
        let li = parse_listing_item(&json!({
            "name":"Loath Bane","typeLine":"Rending Staff","ilvl":81,
            "explicitMods":[
              {"description":"+5 to Level of all [Chaos] [Spell|Spell] Skills","domain":"explicit","mods":[{"name":"x","tier":"P1"}]},
              {"description":"41% increased Cast Speed","domain":"explicit","mods":[{"name":"y","tier":"S1","magnitudes":[{"min":"39","max":"47"}]}]}],
            "desecratedMods":[
              {"description":"Gain 44% of Damage as Extra [Chaos] Damage","domain":"desecrated","mods":[{"name":"z","tier":"P1"}]}]}));
        assert_eq!(li.tier_of("+5 to Level of all Chaos Spell Skills"), Some(1));
        assert_eq!(li.tier_of("41% increased Cast Speed"), Some(1));
        assert_eq!(li.tier_of("Gain 44% of Damage as Extra Chaos Damage"), Some(1));
        assert_eq!(li.affix_of("+5 to Level of all Chaos Spell Skills").as_deref(),
            Some("Prefix"));
        assert_eq!(li.affix_of("41% increased Cast Speed").as_deref(),
            Some("Suffix"));
        assert_eq!(li.ranges_of("41% increased Cast Speed"),
            vec![(39.0, 47.0)]);
    }
    #[test] fn fetch_currency_ids_divine_vs_chaos_audit() {
        let v = json!({"result":[
            {"id":"c1","listing":{"indexed":"2026-12-24T14:50:00Z","fee":1,
                "price":{"amount":50,"currency":"chaos"},"account":{"name":"a"}},"item":{"name":"Ring"}},
            {"id":"d1","listing":{"indexed":"2026-12-24T14:50:00Z","fee":1,
                "price":{"amount":65,"currency":"divine"},"account":{"name":"b"}},"item":{"name":"Ring"}},
            {"id":"c2","listing":{"indexed":"2026-12-24T14:50:00Z","fee":1,
                "price":{"amount":50,"currency":"chaos-orb"},"account":{"name":"c"}},"item":{"name":"Ring"}}]});
        let now = iso8601_to_unix("2026-12-24T15:00:00Z").unwrap();
        let (l, _) = parse_fetch_listings(&v, 292.0, 23.57, now);
        assert_eq!(l[0].currency, "chaos");
        assert!((l[0].price_divine - 50.0 / 23.57).abs() < 0.001, "50 chaos is not 50 divine: {:?}", l[0].price_divine);
        assert_eq!(l[1].currency, "divine"); assert_eq!(l[1].price_divine, 65.0);
        assert_eq!(l[2].currency, "chaos");
        assert!((l[2].price_divine - l[0].price_divine).abs() < 0.001);
    }
    #[test] fn exchange_fixture_per_unit() {
        // Real live shape: result is an object map id -> listing.
        let v = json!({"id":"q1","total":38,"result":{"e1":{"listing":{"indexed":"2026-12-24T14:50:00Z",
            "account":{"name":"bulk","online":{"status":"online"}},
            "offers":[{"exchange":{"currency":"exalted","amount":30},
                        "item":{"currency":"greater-regal-orb","amount":3,"stock":9}}]}},
            "e2":{"listing":{"indexed":"2026-12-24T14:40:00Z","account":{"name":"bulk2"},
            "offers":[{"exchange":{"currency":"divine","amount":1},
                        "item":{"currency":"greater-regal-orb","amount":10,"stock":20}}]}}}});
        let now = iso8601_to_unix("2026-12-24T15:00:00Z").unwrap();
        let l = parse_exchange_listings(&v, 300.0, 24.0, now);
        assert_eq!(l.len(), 2);
        // Converted order: 10 Exalted at 300/divine is
        // 0.033 Divine, cheaper than 0.1 Divine per unit.
        assert_eq!(l[0].currency, "exalted"); assert_eq!(l[0].amount, 10.0);
        assert_eq!(l[0].seller, "bulk"); assert_eq!(l[0].id, "e1");
        assert_eq!(l[0].age_minutes, 10.0);
        assert_eq!(l[1].currency, "divine"); assert_eq!(l[1].amount, 0.1);
    }
    #[test] fn auric_gold_bait_offers_never_price_it() {
        // Leonardo v0.1.36: Auric Gold showed 5.1 Exalted from bait
        // offers; EE2 shows 1.7 Divine, bulk table 1 Divine rows.
        let offer = |cur: &str, amt: f64, stock: f64| json!({"listing":{
            "indexed":"2026-12-24T14:50:00Z","account":{"name":"s"},
            "offers":[{"exchange":{"currency":cur,"amount":amt},
                        "item":{"currency":"auric-gold","amount":1,"stock":stock}}]}});
        let v = json!({"id":"q","total":126,"result":{
            "a":offer("exalted",5.0,1.0),"b":offer("chaos",1.0,1.0),
            "c":offer("divine",1.0,1.0),"d":offer("divine",1.0,2.0),
            "e":offer("divine",2.0,1.0)}});
        let now = iso8601_to_unix("2026-12-24T15:00:00Z").unwrap();
        let mut l = parse_exchange_listings(&v, 301.0, 24.0, now);
        // Parse order is converted value. The priced
        // display removes isolated bait before showing.
        assert_eq!(l[0].currency, "exalted", "converted first: {l:?}");
        sort_bulk_offers(&mut l);
        assert_eq!(l[0].currency, "divine",
            "bait removed before display: {l:?}");
        assert_eq!(currency_unit_price(&l, Some(1.69), 301.0), Some((1.69, "divine".into())));
        assert_eq!(currency_unit_price(&l, None, 301.0), Some((2.0, "divine".into())),
            "third real offer after bait removal, never 5 Exalted bait");
        let ex = exchange_body("auric-gold");
        assert_eq!(ex["query"]["want"][0], "auric-gold");
        assert_eq!(ex["query"]["have"][0], "chaos", "split denomination query, no 1-Divine page flood");
    }
    #[test] fn omen_bulk_exact_per_unit_never_one_divine() {
        // Leonardo v0.1.46: Omen of Dextral Necromancy showed
        // 1 Divine, bulk 1/1 on every row. Real value ~0.218
        // Divine (poe.ninja Ritual type, verified live), offers
        // like 1 Divine for 4 and 66 Exalted for 1.
        let offer = |seller: &str, cur: &str, amt: f64, want: f64, stock: f64| json!({"listing":{
            "indexed":"2026-12-24T14:50:00Z","account":{"name":seller},
            "offers":[{"exchange":{"currency":cur,"amount":amt},
                        "item":{"currency":"omen-of-dextral-necromancy","amount":want,"stock":stock}}]}});
        let v = json!({"id":"q","total":210,"result":{
            "a":offer("a","divine",1.0,1.0,1.0),"b":offer("b","divine",1.0,4.0,8.0),
            "c":offer("c","exalted",66.0,1.0,3.0),"d":offer("d","exalted",70.0,1.0,2.0),
            "e":offer("e","divine",1.0,5.0,10.0)}});
        let now = iso8601_to_unix("2026-12-24T15:00:00Z").unwrap();
        let mut l = parse_exchange_listings(&v, 301.0, 24.0, now);
        sort_bulk_offers(&mut l);
        assert!(l[0].price_divine < 0.25, "cheapest per unit first: {l:?}");
        let bulk = l.iter().find(|x| x.bulk_want == 4.0).unwrap();
        assert_eq!((bulk.bulk_have, bulk.amount), (1.0, 0.25), "ratio kept exact");
        // Thin live market near the reference prices it:
        // second cheapest near offer is 66 Exalted, not the
        // stale poe.ninja conversion and never 1 Divine.
        let (amt, cur) = currency_unit_price(&l, Some(0.2184), 301.0).unwrap();
        assert_eq!(cur, "exalted"); assert!((amt - 66.0).abs() < 0.2, "{amt}");
        let (amt2, cur2) = currency_unit_price(&l, None, 301.0).unwrap();
        assert_eq!(cur2, "exalted"); assert!(amt2 < 100.0, "never 1 Divine: {amt2}");
    }
    #[test] fn converted_sample_extra_page_only_on_divergence() {
        let body = |rows: &[(&str, f64, &str)]| json!({"result":
            rows.iter().map(|(id, amount, cur)| json!({"id": id,
                "listing": {"price": {"amount": amount,
                    "currency": cur},
                    "account": {"name": id}}})).collect::<Vec<_>>()});
        let rates = CurrencyRates::from([
            ("chance".to_string(), 0.002)]);
        // Leonardo photo: 4 Divine ahead of 62 Chaos at
        // 19.425 chaos per divine diverges, fetch more.
        let photo = vec![body(&[("a", 4.0, "divine"),
            ("b", 62.0, "chaos"), ("c", 68.0, "chaos")])];
        assert!(needs_converted_sample(&photo, 20, 100,
            325.0, 19.425, &rates));
        // Already converted order, no extra page.
        let ordered = vec![body(&[("b", 62.0, "chaos"),
            ("c", 68.0, "chaos"), ("a", 4.0, "divine")])];
        assert!(!needs_converted_sample(&ordered, 20, 100,
            325.0, 19.425, &rates));
        // Single denomination never diverges.
        let single = vec![body(&[("b", 62.0, "chaos"),
            ("c", 68.0, "chaos")])];
        assert!(!needs_converted_sample(&single, 20, 100,
            325.0, 19.425, &rates));
        // Chance priced from the rates map, exalted from
        // the atomic pair, unknown beside priced fetches.
        let chance = vec![body(&[("a", 100.0, "chance"),
            ("b", 1000.0, "exalted")])];
        assert!(!needs_converted_sample(&chance, 20, 100,
            325.0, 19.425, &rates),
            "0.2 divine before 3.07 divine is ordered");
        let unknown = vec![body(&[("a", 1.0, "mirror"),
            ("b", 62.0, "chaos")])];
        assert!(needs_converted_sample(&unknown, 20, 100,
            325.0, 19.425, &rates));
        // Cap and exhausted ids stop the extra fetch.
        assert!(!needs_converted_sample(&photo, 40, 100,
            325.0, 19.425, &rates));
        assert!(!needs_converted_sample(&photo, 20, 20,
            325.0, 19.425, &rates));
    }
    #[test] fn never_retry_429_automatically() {
        for wait in [Some(600), Some(60), Some(3), None] {
            assert_eq!(retry_delay_secs(429, wait, 0), None);
        }
        assert_eq!(retry_delay_secs(403, Some(3), 0), None);
        assert_eq!(retry_delay_secs(200, None, 0), None);
    }
    #[test] fn trade_queue_search_jumps_waiting_background() {
        use crate::ratelimit::RequestKind;
        let waiting = vec![(RequestKind::Background, 1),
            (RequestKind::Data, 2), (RequestKind::Search, 3)];
        assert!(queue_ticket_wins(&waiting, (RequestKind::Search, 3)));
        assert!(!queue_ticket_wins(&waiting, (RequestKind::Data, 2)));
        assert!(!queue_ticket_wins(&waiting, (RequestKind::Background, 1)));
        let fetches = vec![(RequestKind::FetchExtra, 1),
            (RequestKind::Fetch, 2), (RequestKind::Exchange, 3)];
        assert!(queue_ticket_wins(&fetches, (RequestKind::Fetch, 2)));
    }
    #[test] fn identical_query_flight_follower_gets_progress_and_result() {
        let flight = std::sync::Arc::new(SearchFlight::new());
        flight.followers.store(1, std::sync::atomic::Ordering::SeqCst);
        let writer = flight.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            *writer.latest_progress.lock().unwrap() = Some(SearchProgress {
                id: "q1".into(), total: 7, listings: vec![],
                sample_fetched: 0, complete_sample: false,
                divine_in_exalted: 300.0, chaos_per_divine: 25.0 });
            writer.ready.notify_all();
            std::thread::sleep(std::time::Duration::from_millis(20));
            *writer.result.lock().unwrap() = Some(Ok(SearchResult {
                simplified: false, id: "q1".into(), listings: vec![],
                total: 7, unmapped: vec![], relaxed: 0, similar: false,
                currency_price: None, currency_icon_url: None,
                generic: false, sample_incomplete: false,
                divine_in_exalted: 300.0, chaos_per_divine: 25.0 }));
            writer.ready.notify_all();
        });
        let mut progress_totals = Vec::new();
        let result = wait_search_flight(&flight,
            &mut |p| progress_totals.push(p.total), &|| false).unwrap();
        handle.join().unwrap();
        assert_eq!(result.total, 7);
        assert_eq!(progress_totals, vec![7]);
        assert_eq!(flight.followers.load(
            std::sync::atomic::Ordering::SeqCst), 0);
    }
    #[test] fn search_flight_key_changes_with_filter_edit() {
        let mut item = crate::parser::parse_item(
            "Item Class: Rings\nRarity: Rare\nTest Ring\nSapphire Ring\n--------\nItem Level: 80\n--------\n+40 to maximum Life");
        let before = search_flight_key("League", &item);
        if let Some(m) = item.modifiers.first_mut() { m.enabled = !m.enabled; }
        assert_ne!(before, search_flight_key("League", &item));
        assert_ne!(before, search_flight_key("Other", &item));
    }
    #[test] fn error_kinds_distinguished_in_ui() {
        let m429 = TradeError::RateLimited { retry_after_secs: 300 }.user_message();
        assert!(m429.contains("rate limit") && m429.contains("300s"), "{m429}");
        let m403 = http_error_status(403, &json!({"error":{"message":"non-JSON response from trade"}}), "search", None).user_message();
        assert!(m403.contains("403"), "{m403}");
        let m400 = http_error_status(400, &json!({"error":{"message":"Invalid filter: fractured"}}), "search", None).user_message();
        assert!(m400.contains("400") && m400.contains("Invalid filter"), "{m400}");
        assert!(TradeError::Network("dns".into()).user_message().contains("Could not reach"));
    }
    #[test] fn rate_limit_error_parse() {
        let v = json!({"error":{"code":3,"message":"Rate limit exceeded, wait 60 seconds"}});
        let e = http_error_status(429, &v, "fetch", None);
        assert!(e.is_rate_limited()); assert_eq!(e.retry_after_secs(), 60, "from body text");
        let v2 = json!({"error":{"code":3,"message":"Rate limit exceeded"}});
        assert_eq!(http_error_status(429, &v2, "fetch", None).retry_after_secs(), 0, "no header, no invented 60s");
        assert_eq!(http_error_status(429, &v2, "fetch", Some(300)).retry_after_secs(), 300, "header wins");
        assert!(!http_error_status(400, &json!({"error":{"message":"bad"}}), "fetch", None).is_rate_limited());
    }
}

/// All currency rates from poe.ninja lines: id -> Divine per unit.
/// Covers regal/transmute/etc cheap-unique listing currencies.
pub fn parse_currency_rates_map(v: &Value) -> CurrencyRates {
    let mut out = CurrencyRates::new();
    out.insert("divine".into(), 1.0);
    // Rebase to Divine when the league is quoted in another
    // primary; unknowable factor means no reference prices
    // from this overview, never wrong ones.
    let Some(factor) = ninja_divine_factor(v) else { return out };
    if let Some(lines) = v["lines"].as_array() {
        for l in lines.iter().take(4096) {
            if let (Some(id), Some(val)) = (l["id"].as_str(), l["primaryValue"].as_f64()) {
                if val > 0.0 && id.len() <= 128 {
                    out.insert(id.to_string(), val * factor);
                }
            }
        }
    }
    // poe.ninja ids differ from name slugs (alch vs orb-of-alchemy):
    // also key by normalized item name so every currency resolves.
    if let Some(items) = v["items"].as_array() {
        for it in items.iter().take(4096) {
            if out.len() >= 8192 { break; }
            if let (Some(id), Some(name)) = (it["id"].as_str(), it["name"].as_str()) {
                if name.len() <= 128 {
                    if let Some(val) = out.get(id).copied() {
                        out.insert(name.to_lowercase().replace(' ', "-").replace('\'', ""), val);
                    }
                }
            }
        }
    }
    out
}
/// poe.ninja economy types that carry stackable prices. Live
/// type names only: "Omens"/"Catalysts" return empty, omens live
/// under Ritual and catalysts under Breach. Expedition and Runes
/// carry the Aldur pillar rewards.
pub const NINJA_TYPES: &[&str] = &["Currency", "Forgemarks", "Runes",
    "Essences", "Fragments", "Ritual", "Breach", "Abyss",
    "Expedition", "Delirium", "UncutGems", "LineageSupportGems",
    "Verisium"];

/// Named live rates from one poe.ninja overview: display name,
/// id and Divine per unit, for OCR name matching on the
/// Expedition pillar. Pure, fixture tested.
pub fn parse_named_currency_rates(v: &Value)
    -> Vec<crate::expedition::NamedRate> {
    parse_named_currency_rates_with_map(v, &parse_currency_rates_map(v))
}
fn parse_named_currency_rates_with_map(
    v: &Value, map: &CurrencyRates,
) -> Vec<crate::expedition::NamedRate> {
    let mut out = Vec::new();
    if let Some(items) = v["items"].as_array() {
        for it in items.iter().take(4096) {
            if out.len() >= 4096 { break; }
            if let (Some(id), Some(name)) =
                (it["id"].as_str(), it["name"].as_str()) {
                if let Some(val) = map.get(id).copied().filter(|x| *x > 0.0) {
                    if name.len() > 128 || id.len() > 128 { continue; }
                    out.push(crate::expedition::NamedRate {
                        name: name.to_string(), id: id.to_string(),
                        divine: val,
                    });
                }
            }
        }
    }
    out
}

/// Named rates for an Expedition pillar scan. poe.ninja is
/// only the reference and fallback here, the official exchange
/// prices every row live at press time, so a 60 second cache
/// costs no accuracy and removes twelve GETs from repeat scans
/// of the same pillar (speed, Leonardo 2026-12-25). Parallel,
/// 3s timeout each, merged map refreshes the shared cache.
static NAMED_RATES_CACHE: std::sync::Mutex<Option<(
    String, u64, std::sync::Arc<Vec<crate::expedition::NamedRate>>)>> =
    std::sync::Mutex::new(None);
static RATES_MAP_CACHE: std::sync::Mutex<Option<(String, u64, std::sync::Arc<CurrencyRates>)>> =
    std::sync::Mutex::new(None);
static RATES_REFRESHING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Singleflight for every poe.ninja overview round. Prewarm
/// and the first search used to fire two identical rounds of
/// 13 types at once on a cold cache, competing with the GGG
/// search for network and CPU (Leonardo). One round runs,
/// waiters read the caches it filled. The round fills both
/// the rates map and the named rates, so a Verisium scan and
/// a price check never duplicate each other either.
static NINJA_FLIGHT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Join the one running round: fast cache hit first, then
/// wait on the flight lock and recheck before refreshing,
/// so concurrent cold callers share a single round.
fn join_ninja_flight<T>(
    cached: impl Fn() -> Option<T>,
    refresh: impl FnOnce() -> T) -> T {
    if let Some(hit) = cached() { return hit; }
    let _flight = NINJA_FLIGHT_LOCK.lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = cached() { return hit; }
    refresh()
}
fn cached_rates_map(league: &str)
    -> Option<(bool, std::sync::Arc<CurrencyRates>)> {
    let cache = RATES_MAP_CACHE.lock().ok()?;
    let (cached_league, at_ms, rates) = cache.as_ref()?;
    if cached_league != league || rates.is_empty() { return None; }
    let fresh = crate::ratelimit::now_ms()
        .saturating_sub(*at_ms) < 31 * 60 * 1000;
    Some((fresh, rates.clone()))
}
fn cached_named_rates(league: &str, max_age_ms: u64)
    -> Option<std::sync::Arc<Vec<crate::expedition::NamedRate>>> {
    let cache = NAMED_RATES_CACHE.lock().ok()?;
    let (cached_league, at_ms, rates) = cache.as_ref()?;
    if cached_league != league || rates.is_empty()
        || crate::ratelimit::now_ms().saturating_sub(*at_ms) >= max_age_ms {
        return None;
    }
    Some(rates.clone())
}
fn fetch_ninja_overviews(league: &str) -> Vec<Value> {
    // Parallel with 3s timeout each: sequential 10s timeouts
    // left Sanguine Iron stuck on checking live (v0.1.37).
    // Auric Gold / Sanguine Iron live under Forgemarks, not
    // Currency; Runes/Essences/etc cover other stackables.
    let handles: Vec<_> = NINJA_TYPES.iter().map(|typ| {
        let url = format!("https://poe.ninja/poe2/api/economy/exchange/current/overview?league={}&type={typ}", urlencode(league));
        std::thread::spawn(move || {
            agent().get(&url).timeout(std::time::Duration::from_secs(3))
                .send().ok().and_then(|r| read_response_json_limited(r, MAX_JSON_RESPONSE_BYTES))
        })
    }).collect();
    handles.into_iter().filter_map(|h| h.join().ok().flatten()).collect()
}
/// One overview round fills both caches. Caller holds
/// NINJA_FLIGHT_LOCK, so no second round can overlap.
fn refresh_ninja_rates_locked(league: &str)
    -> (std::sync::Arc<CurrencyRates>,
        std::sync::Arc<Vec<crate::expedition::NamedRate>>) {
    let values = fetch_ninja_overviews(league);
    // Partial refresh merges over previous cache. One failed
    // type must not erase its rates for 31 minutes.
    let mut merged = cached_rates_map(league)
        .map(|(_, rates)| (*rates).clone())
        .unwrap_or_default();
    let mut named: Vec<crate::expedition::NamedRate> =
        cached_named_rates(league, u64::MAX)
            .map(|rates| (*rates).clone()).unwrap_or_default();
    let mut named_ids: std::collections::HashSet<String> =
        named.iter().map(|r| r.id.clone()).collect();
    let mut fresh_named_ids = std::collections::HashSet::new();
    for v in &values {
        let map = parse_currency_rates_map(v);
        for rate in parse_named_currency_rates_with_map(v, &map) {
            if fresh_named_ids.insert(rate.id.clone()) {
                if let Some(old) = named.iter_mut()
                    .find(|r| r.id == rate.id) {
                    *old = rate;
                } else if named_ids.insert(rate.id.clone()) {
                    named.push(rate);
                }
            }
        }
        for (k, val) in map {
            merged.insert(k, val);
        }
    }
    named.truncate(1024);
    let now = crate::ratelimit::now_ms();
    let shared = std::sync::Arc::new(merged);
    if !shared.is_empty() {
        crate::log::log(&format!("currency rates map entries={}", shared.len()));
        if let Ok(mut cache) = RATES_MAP_CACHE.lock() {
            *cache = Some((league.to_string(), now, shared.clone()));
        }
    } else {
        crate::log::log("currency rates map FAILED no rates");
    }
    let named = std::sync::Arc::new(named);
    if !named.is_empty() {
        if let Ok(mut cache) = NAMED_RATES_CACHE.lock() {
            *cache = Some((league.to_string(), now, named.clone()));
        }
    }
    crate::log::log(&format!(
        "expedition live named rates entries={} league={league}", named.len()));
    (shared, named)
}
pub fn fetch_named_currency_rates(league: &str)
    -> std::sync::Arc<Vec<crate::expedition::NamedRate>> {
    // Wait for any round already running (prewarm or search),
    // then read what it filled instead of firing a second one.
    let named = join_ninja_flight(
        || cached_named_rates(league, 60_000),
        || refresh_ninja_rates_locked(league).1);
    if named.is_empty() {
        // A failed round keeps the last known named rates
        // rather than blanking a Verisium scan.
        if let Some(stale) = cached_named_rates(league, u64::MAX) {
            return stale;
        }
    }
    named
}

/// Startup prewarm: fill the poe.ninja rates cache and warm
/// its TLS pool in background, so the first search does not
/// pay cold rates. No GGG request, no price search. Shares
/// the singleflight round with a first search that lands
/// while prewarm is still running.
pub fn prewarm_currency_rates(league: &str) {
    let t = std::time::Instant::now();
    let rates = fetch_currency_rates_map(league);
    crate::log::log(&format!(
        "prewarm rates entries={} ms={}", rates.len(),
        t.elapsed().as_millis()));
}
pub fn fetch_currency_rates_map(league: &str) -> std::sync::Arc<CurrencyRates> {
    // Stale-while-revalidate: a cached map returns instantly
    // even past 31 minutes, refresh runs in background. The
    // old path blocked the search POST for up to 3s on the
    // slowest poe.ninja type every refresh window, which
    // read as a slow market (Leonardo). Rates only convert
    // listing currencies, a 31 minute old map never invents
    // a listing price.
    if let Some((fresh, rates)) = cached_rates_map(league) {
        if !fresh && !RATES_REFRESHING.swap(
            true, std::sync::atomic::Ordering::SeqCst) {
            let league = league.to_string();
            std::thread::spawn(move || {
                refresh_currency_rates_map(&league);
                RATES_REFRESHING.store(false,
                    std::sync::atomic::Ordering::SeqCst);
            });
        }
        return rates;
    }
    // Cold cache: join the round already running instead of
    // starting a duplicate one, then read its result.
    join_ninja_flight(
        || cached_rates_map(league).map(|(_, rates)| rates),
        || refresh_ninja_rates_locked(league).0)
}
fn refresh_currency_rates_map(league: &str) -> std::sync::Arc<CurrencyRates> {
    let _flight = NINJA_FLIGHT_LOCK.lock()
        .unwrap_or_else(|e| e.into_inner());
    // Another round may have refreshed while this background
    // refresh waited for the flight: never run a second one.
    if let Some((true, rates)) = cached_rates_map(league) {
        return rates;
    }
    refresh_ninja_rates_locked(league).0
}
/// Live liquid prices for anointment cost, Divine per unit
/// by liquid id. Official exchange primary, poe.ninja
/// fallback per liquid. Cached 15 minutes per league, at
/// most the 13 liquids, so Ctrl+D never waits on this: the
/// app refreshes in background and applies when it lands.
static LIQUID_CACHE: std::sync::Mutex<Option<(
    String, u64, std::sync::Arc<std::collections::HashMap<String, f64>>)>> =
    std::sync::Mutex::new(None);
pub fn cached_liquid_prices(league: &str)
    -> Option<std::sync::Arc<std::collections::HashMap<String, f64>>> {
    let cache = LIQUID_CACHE.lock().ok()?;
    let (cached_league, at_ms, prices) = cache.as_ref()?;
    (cached_league == league
        && crate::ratelimit::now_ms().saturating_sub(*at_ms) < 15 * 60 * 1000
        && !prices.is_empty()).then(|| prices.clone())
}
/// Liquid prices already present in the prewarmed poe.ninja
/// rates map. No network and no GGG request, so an automatic
/// Ctrl+D search can apply live anointment defaults at once
/// instead of waiting for the exchange refresh.
pub fn cached_liquid_prices_from_rates(league: &str, ids: &[String])
    -> std::collections::HashMap<String, f64> {
    let Some((_, rates)) = cached_rates_map(league) else {
        return std::collections::HashMap::new();
    };
    ids.iter().filter_map(|id| rates.get(id)
        .filter(|price| **price > 0.0)
        .map(|price| (id.clone(), *price))).collect()
}
pub fn fetch_liquid_prices(league: &str, ids: &[String],
    divine_in_exalted: f64) -> std::collections::HashMap<String, f64> {
    if ids.is_empty() { return std::collections::HashMap::new(); }
    if let Some(cached) = cached_liquid_prices(league) {
        if ids.iter().all(|id| cached.contains_key(id)) {
            return ids.iter().filter_map(|id|
                cached.get(id).map(|p| (id.clone(), *p))).collect();
        }
    }
    let rates = fetch_currency_rates_map(league);
    let exchange = fetch_exchange_unit_prices_kind(
        league, ids, divine_in_exalted, &rates,
        crate::ratelimit::RequestKind::Background,
        "exchange-background");
    let mut prices: std::collections::HashMap<String, f64> =
        std::collections::HashMap::new();
    for id in ids.iter().take(13) {
        let price = exchange.get(id).map(|p| p.divine)
            .filter(|p| *p > 0.0)
            .or_else(|| rates.get(id).copied().filter(|p| *p > 0.0));
        if let Some(p) = price { prices.insert(id.clone(), p); }
    }
    if !prices.is_empty() {
        if let Ok(mut cache) = LIQUID_CACHE.lock() {
            let mut merged = cache.take()
                .filter(|(l, _, _)| l == league)
                .map(|(_, _, p)| (*p).clone())
                .unwrap_or_default();
            merged.extend(prices.clone());
            merged.retain(|id, _| crate::anointment::LIQUIDS.iter()
                .any(|(_, lid)| lid == id));
            *cache = Some((league.to_string(),
                crate::ratelimit::now_ms(), std::sync::Arc::new(merged)));
        }
    }
    crate::log::log(&format!(
        "anointment liquid prices league={league} priced={prices:?}"));
    prices
}
type StaticCurrencyEntry = (String, String, String); // id, text, icon url
static STATIC_CACHE: std::sync::Mutex<Option<(
    std::time::Instant, std::sync::Arc<Vec<StaticCurrencyEntry>>)>> =
    std::sync::Mutex::new(None);
static STATIC_FAILURE: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);

fn static_currency_entries() -> Option<std::sync::Arc<Vec<StaticCurrencyEntry>>> {
    // Single-flight (Leonardo Verisium icons): every reward icon
    // thread used to fetch data/static at once through the trade
    // queue, so Perfect Orb art arrived late or not at all. Hold
    // the cache lock across the one fetch; waiters then read the
    // finished entries. Only icon threads ever wait here.
    let mut cache = STATIC_CACHE.lock().ok()?;
    if let Some((at, entries)) = &*cache {
        if at.elapsed() < std::time::Duration::from_secs(24 * 3600) {
            return Some(entries.clone());
        }
    }
    // Short negative cache: a blocked or failed static fetch
    // must not repeat on every rare currency icon job.
    if STATIC_FAILURE.lock().ok()
        .and_then(|failure| *failure)
        .is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(60)) {
        crate::log::log("data-static skipped, negative cache");
        return cache.as_ref().map(|(_, entries)| entries.clone());
    }
    let fetched = trade_get_json(
        &format!("{TRADE_BASE}/api/trade2/data/static"));
    let TradeResponse { body: v, .. } = match fetched {
        Ok(response) if response.status == 200 => response,
        Ok(response) => {
            crate::log::log(&format!(
                "data-static failed http={}, negative cache 60s",
                response.status));
            if let Ok(mut failure) = STATIC_FAILURE.lock() {
                *failure = Some(std::time::Instant::now());
            }
            return cache.as_ref().map(|(_, entries)| entries.clone());
        }
        Err(e) => {
            crate::log::log(&format!(
                "data-static failed {e:?}, negative cache 60s"));
            if let Ok(mut failure) = STATIC_FAILURE.lock() {
                *failure = Some(std::time::Instant::now());
            }
            return cache.as_ref().map(|(_, entries)| entries.clone());
        }
    };
    // Keep only the three short fields the app uses, capped, and
    // drop the full JSON tree as soon as this task ends.
    let mut entries = Vec::new();
    if let Some(groups) = v["result"].as_array() {
        for group in groups.iter().take(64) {
            let Some(rows) = group["entries"].as_array() else { continue };
            for entry in rows.iter().take(1024) {
                if entries.len() >= 4096 { break; }
                let Some(id) = entry["id"].as_str().filter(|v| v.len() <= 128) else { continue };
                let text = entry["text"].as_str().unwrap_or(id);
                let image = entry["image"].as_str().unwrap_or("");
                if text.len() > 128 || image.len() > 2048 { continue; }
                let url = if image.starts_with("http") { image.to_string() }
                    else if image.is_empty() { String::new() }
                    else { format!("{TRADE_BASE}{image}") };
                entries.push((id.to_string(), text.to_string(), url));
            }
        }
    }
    entries.shrink_to_fit();
    let shared = std::sync::Arc::new(entries);
    *cache = Some((std::time::Instant::now(), shared.clone()));
    if let Ok(mut failure) = STATIC_FAILURE.lock() { *failure = None; }
    Some(shared)
}
fn static_icon_lookup<'a>(entries: &'a [StaticCurrencyEntry],
                          id: &str, name: &str)
    -> Option<&'a StaticCurrencyEntry> {
    // Exact id first (Perfect Orb tiers, Masterwork Rune), then
    // exact display name: pillar reward ids are name slugs, but
    // official static ids for base currency differ (regal-orb
    // vs regal, orb-of-augmentation vs aug, orb-of-alchemy vs
    // alch), so slug-only lookup missed their art entirely.
    let exact_id: Vec<_> = entries.iter()
        .filter(|(entry_id, _, url)| entry_id == id && !url.is_empty())
        .collect();
    if exact_id.len() == 1 { return exact_id.first().copied(); }
    if exact_id.len() > 1
        && exact_id.iter().any(|entry| entry.2 != exact_id[0].2) {
        return None;
    }
    if !exact_id.is_empty() { return exact_id.first().copied(); }
    if name.is_empty() { return None; }
    let exact_name: Vec<_> = entries.iter()
        .filter(|(_, text, url)| text.eq_ignore_ascii_case(name)
            && !url.is_empty()).collect();
    if exact_name.len() > 1
        && exact_name.iter().any(|entry| entry.2 != exact_name[0].2) {
        return None;
    }
    exact_name.first().copied()
}
pub fn fetch_currency_icon(id: &str) -> Option<Vec<u8>> {
    // Embedded common art first, zero network on Ctrl+D.
    if let Some(bytes) = embedded_currency_icon(id) {
        return Some(bytes.to_vec());
    }
    fetch_reward_icon(id, official_currency_name(id).unwrap_or(""))
}
/// Official art for one Verisium reward, by exact static id or
/// exact display name. Never a generic or neighbouring tier
/// image: Perfect/Greater/base tiers each resolve to their own
/// official static entry.
pub fn fetch_reward_icon(id: &str, name: &str) -> Option<Vec<u8>> {
    if let Some(url) = currency_icon_url(id) {
        if let Some(bytes) = fetch_image_bytes(url) { return Some(bytes); }
    }
    let entries = static_currency_entries()?;
    let (entry_id, text, url) = static_icon_lookup(&entries, id, name)?;
    crate::log::log(&format!(
        "reward icon static id={id} entry={entry_id} name={text} url={url}"));
    fetch_image_bytes(url)
}

#[cfg(test)]
mod named_rates_tests {
    use super::*;
    #[test] fn reward_icon_lookup_exact_id_then_exact_name() {
        let entries: Vec<StaticCurrencyEntry> = vec![
            ("aug".into(), "Orb of Augmentation".into(), "aug.png".into()),
            ("perfect-orb-of-augmentation".into(),
             "Perfect Orb of Augmentation".into(), "perfect-aug.png".into()),
            ("perfect-orb-of-transmutation".into(),
             "Perfect Orb of Transmutation".into(), "perfect-trans.png".into()),
            ("masterwork-rune".into(), "Masterwork Rune".into(), "mw.png".into()),
            ("regal".into(), "Regal Orb".into(), "regal.png".into()),
        ];
        // Perfect tiers resolve to their own entry, never base art.
        assert_eq!(static_icon_lookup(&entries,
            "perfect-orb-of-augmentation", "Perfect Orb of Augmentation")
            .unwrap().2, "perfect-aug.png");
        assert_eq!(static_icon_lookup(&entries,
            "perfect-orb-of-transmutation", "Perfect Orb of Transmutation")
            .unwrap().2, "perfect-trans.png");
        assert_eq!(static_icon_lookup(&entries,
            "masterwork-rune", "Masterwork Rune").unwrap().2, "mw.png");
        // Slug id differs from official id: exact name finds it.
        assert_eq!(static_icon_lookup(&entries,
            "orb-of-augmentation", "Orb of Augmentation").unwrap().2, "aug.png");
        assert_eq!(static_icon_lookup(&entries,
            "regal-orb", "Regal Orb").unwrap().2, "regal.png");
        assert!(static_icon_lookup(&entries, "nope", "Nope").is_none());
    }
    #[test] fn ninja_flight_single_round_for_concurrent_cold_callers() {
        // Prewarm plus first search on a cold cache: eight
        // concurrent callers, exactly one refresh round, all
        // read the result that round filled.
        let cache: std::sync::Arc<std::sync::Mutex<Option<u32>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let rounds = std::sync::Arc::new(
            std::sync::atomic::AtomicUsize::new(0));
        let handles: Vec<_> = (0..8).map(|_| {
            let cache = cache.clone();
            let rounds = rounds.clone();
            std::thread::spawn(move || join_ninja_flight(
                || *cache.lock().unwrap(),
                || {
                    rounds.fetch_add(1,
                        std::sync::atomic::Ordering::SeqCst);
                    std::thread::sleep(
                        std::time::Duration::from_millis(50));
                    *cache.lock().unwrap() = Some(7);
                    7
                }))
        }).collect();
        for h in handles { assert_eq!(h.join().unwrap(), 7); }
        assert_eq!(rounds.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
    #[test] fn rates_pair_from_shared_map() {
        let mut rates = CurrencyRates::new();
        rates.insert("exalted".into(), 0.0025);
        rates.insert("chaos".into(), 0.04);
        assert_eq!(rates_pair_from_map(&rates), Some((400.0, 25.0)));
        assert_eq!(rates_pair_from_map(&CurrencyRates::new()), None);
    }
    #[test] fn trade_queue_wait_logged_separate_from_network() {
        let src = include_str!("trade.rs");
        assert!(src.contains("trade timing phase=queue"));
        assert!(src.contains("wait_ms={queue_wait_ms}"));
        assert!(src.contains("queue_wait_ms={queue_wait_ms} network_ms="));
        assert!(!src.contains(concat!("fetch listing currency ", "audit amount=")));
        assert!(!src.contains(concat!("query", "_json=")));
    }
    #[test] fn fetch_grouped_counts_lightweight_same_seller() {
        let row = |seller: &str, amount: f64| json!({
            "listing": {"account": {"name": seller},
                "price": {"amount": amount, "currency": "chaos"}},
            "item": {"name": "X", "explicitMods": ["huge mod"]}});
        let body = json!({"result": [row("a", 7.0), row("a", 7.0),
            row("b", 8.0), null,
            {"listing": {"price": {"amount": 0, "currency": "chaos"}}}]});
        assert_eq!(fetch_page_rows(&body), 3);
        assert_eq!(fetch_grouped_counts(&[body]), vec![2, 1]);
    }
    #[test] fn named_rates_carry_display_name_and_divine() {
        let v = json!({
            "lines": [
                {"id": "aldurs-legacy", "primaryValue": 18.0},
                {"id": "exalted", "primaryValue": 0.0032},
                {"id": "worthless", "primaryValue": 0.0}
            ],
            "items": [
                {"id": "aldurs-legacy", "name": "Aldur's Legacy"},
                {"id": "exalted", "name": "Exalted Orb"},
                {"id": "worthless", "name": "Worthless Thing"}
            ]
        });
        let named = parse_named_currency_rates(&v);
        assert_eq!(named.len(), 2);
        assert_eq!(named[0].name, "Aldur's Legacy");
        assert_eq!(named[0].divine, 18.0);
        assert!(NINJA_TYPES.contains(&"Expedition"));
        assert!(NINJA_TYPES.contains(&"Runes"));
    }
    #[test] fn magic_flask_like_ee2_exact_base_no_inherent_mods() {
        // Leonardo 2026-12-25: EE2 Ultimate Mana Flask ilvl65
        // Q20, 1 of 2 stats, reduced charges checked min 27,
        // 2887 matched. Ours searched the long affixed name
        // with Recovers/Currently has as checked New mods, 0.
        let t = "Item Class: Flasks\nRarity: Magic\nVicious Ultimate Mana Flask of the Brewer\n--------\nQuality: +20% (augmented)\n--------\nItem Level: 65\n--------\nRecovers 372 Mana over 1.90 Seconds\nConsumes 10 of 75 Charges on use\nCurrently has 0 Charges\n--------\n{ Prefix Modifier \"Vicious\" (Tier: 3) }\n56(56-60)% increased Recovery rate\n{ Suffix Modifier \"of the Brewer\" (Tier: 2) }\n28(27-29)% reduced Charges per use";
        let it = crate::parser::parse_item(t);
        assert_eq!(it.name, "Ultimate Mana Flask");
        assert_eq!(it.base, "Ultimate Mana Flask");
        assert_eq!(it.modifiers.len(), 2, "{:?}", it.modifiers);
        assert!(!it.modifiers[0].enabled);
        assert!(it.modifiers[1].enabled);
        assert_eq!(it.modifiers[1].min, Some(27.0));
        assert!(!base_item_applies(&it));
        let body = search_body(&it);
        assert_eq!(body["query"]["type"], "Ultimate Mana Flask");
        assert!(body["query"]["filters"]["type_filters"]["filters"]["category"].is_null(), "exact base only {body}");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], "magic");
    }
}

#[cfg(test)]
mod gem_charm_protection_tests {
    use super::*;
    use crate::parser::{apply_entry_filter_defaults, parse_item};

    fn gem(name: &str, class: &str, level: u32, quality: u32,
           sockets: u32, corrupted: bool) -> Item {
        let mut t = format!(
            "Item Class: {class}\nRarity: Gem\n{name}\n--------\nLevel: {level}");
        if quality > 0 { t += &format!("\nQuality: +{quality}%"); }
        if sockets > 0 {
            t += &format!("\nSockets: {}", vec!["S"; sockets as usize].join(" "));
        }
        t += "\n--------\nRequires: Level 70";
        if corrupted { t += "\n--------\nCorrupted"; }
        let mut it = parse_item(&t);
        apply_entry_filter_defaults(&mut it);
        it
    }
    fn charm(base: &str, quality: u32,
             mods: &[(u8, &str, &str)]) -> Item {
        let mut t = format!(
            "Item Class: Charms\nRarity: Magic\n{base}\n--------");
        if quality > 0 { t += &format!("\nQuality: +{quality}%"); }
        t += "\nItem Level: 80\n--------\n{ Implicit Modifier }\nUsed when you become Frozen";
        for (tier, kind, text) in mods {
            t += &format!(
                "\n{{ {kind} Modifier (Tier: {tier}) }}\n{text}");
        }
        let mut it = parse_item(&t);
        apply_entry_filter_defaults(&mut it);
        it
    }
    fn enabled(it: &Item) -> Vec<&str> {
        it.modifiers.iter().filter(|m| m.enabled)
            .map(|m| m.name.as_str()).collect()
    }
    fn misc<'a>(body: &'a Value, key: &str) -> &'a Value {
        &body["query"]["filters"]["misc_filters"]["filters"][key]
    }

    #[test]
    fn ten_gems_from_report_protected() {
        // (name, class, level, quality, sockets, corrupted,
        //  level filter, quality filter, sockets filter)
        let cases = [
            ("Spark", "Skill Gems", 20, 20, 3, false, Some(20), Some(20), Some(3)),
            ("Spark", "Skill Gems", 19, 0, 2, false, Some(19), None, None),
            ("Spark", "Skill Gems", 1, 0, 2, false, None, None, None),
            ("Despair", "Skill Gems", 20, 20, 3, false, Some(20), Some(20), Some(3)),
            ("Despair", "Skill Gems", 21, 20, 3, true, Some(21), Some(20), Some(3)),
            ("Archmage", "Skill Gems", 20, 0, 3, false, Some(20), None, Some(3)),
            ("Cast on Critical", "Meta Gems", 20, 20, 3, false, Some(20), Some(20), Some(3)),
            ("Rakiata's Flow", "Support Gems", 1, 0, 0, false, None, None, None),
            ("Lundara's Gale", "Support Gems", 1, 0, 0, false, None, None, None),
            ("Martial Tempo", "Support Gems", 1, 0, 0, false, None, None, None),
        ];
        for (name, class, lvl, q, s, corr, lf, qf, sf) in cases {
            let it = gem(name, class, lvl, q, s, corr);
            assert_eq!(it.gem_level_filter, lf, "{name} level");
            assert_eq!(it.gem_quality_filter, qf, "{name} quality");
            assert_eq!(it.gem_sockets_filter, sf, "{name} sockets");
            let body = search_body(&it);
            // Mins only, never exact, blank sends no key.
            match lf {
                Some(v) => assert_eq!(misc(&body, "gem_level"),
                    &json!({"min": v}), "{name} {body}"),
                None => assert!(misc(&body, "gem_level").is_null(),
                    "{name} {body}"),
            }
            match sf {
                Some(v) => assert_eq!(misc(&body, "gem_sockets"),
                    &json!({"min": v}), "{name} {body}"),
                None => assert!(misc(&body, "gem_sockets").is_null(),
                    "{name} {body}"),
            }
            let quality = &body["query"]["filters"]["type_filters"]
                ["filters"]["quality"];
            match qf {
                Some(v) => assert_eq!(quality, &json!({"min": v}),
                    "{name} {body}"),
                None => assert!(quality.is_null(), "{name} {body}"),
            }
            // Corrupted state stays exact, our edge over EE2.
            assert_eq!(misc(&body, "corrupted")["option"],
                if corr { "true" } else { "false" }, "{name}");
        }
    }

    #[test]
    fn ten_charms_from_report_protected() {
        let weak = (3, "Prefix", "Recover 50(45-65) Mana when Used");
        let strong_a = (1, "Prefix", "40(35-45)% increased Charges gained");
        let strong_b = (1, "Suffix", "30(25-35)% increased Charm Effect Duration");
        // 9 magic from the report: enabled count is the
        // protection, implicit never enabled.
        let cases: Vec<(Item, usize)> = vec![
            (charm("Thawing Charm", 0, &[weak]), 1),
            (charm("Thawing Charm", 20, &[strong_a, strong_b]), 2),
            (charm("Dousing Charm", 10, &[weak,
                (4, "Suffix", "20(15-25)% increased Charm Effect Duration")]), 1),
            (charm("Grounding Charm", 0, &[weak]), 1),
            (charm("Staunching Charm", 20, &[
                (1, "Prefix", "35(30-40)% reduced Charm Charges used"),
                (2, "Suffix", "25(20-30)% increased Charm Effect")]), 2),
            (charm("Stone Charm", 0, &[weak,
                (5, "Suffix", "15(10-20)% increased Charm Effect Duration")]), 1),
            (charm("Ruby Charm", 15, &[strong_a, weak]), 1),
            (charm("Sapphire Charm", 0, &[weak,
                (3, "Suffix", "22(18-28)% increased Charm Effect Duration")]), 1),
            (charm("Topaz Charm", 20, &[strong_a]), 1),
        ];
        for (it, count) in &cases {
            assert_eq!(enabled(it).len(), *count, "{:?}", it.modifiers);
            assert!(it.modifiers.iter()
                .filter(|m| m.has_origin(&crate::parser::Origin::Implicit))
                .all(|m| !m.enabled), "implicit never: {:?}", it.modifiers);
            for m in it.modifiers.iter().filter(|m| m.enabled) {
                assert_eq!(m.min, m.value, "exact min: {m:?}");
            }
            let body = search_body(it);
            assert_eq!(body["query"]["filters"]["type_filters"]
                ["filters"]["rarity"]["option"], "magic", "{body}");
            if it.quality.map(|q| q >= 10).unwrap_or(false) {
                assert_eq!(body["query"]["filters"]["type_filters"]
                    ["filters"]["quality"],
                    json!({"min": it.quality.unwrap()}), "{body}");
            }
        }
        // Unique charm keeps the unique path, no charm set.
        let mut u = parse_item("Item Class: Charms\nRarity: Unique\nBeira's Anguish\nDousing Charm\n--------\nItem Level: 80\n--------\n{ Implicit Modifier }\nUsed when you become Frozen\n30(20-40)% increased Charm Effect");
        apply_entry_filter_defaults(&mut u);
        assert_eq!(u.rarity, "Unique");
    }

    #[test]
    fn forsaken_bangle_base_effect_never_searches() {
        // Leonardo 2026-12-27: 0 matched. +18% Chaos
        // Resistance is the Amethyst Charm base effect,
        // not a suffix roll, and the trigger is base
        // identity. Only variable Duration searches.
        let t = "Item Class: Charms\nRarity: Unique\nForsaken Bangle\nAmethyst Charm\n--------\nLasts 4.76 Seconds\nConsumes 30 of 40 Charges on use\n+18% to Chaos Resistance\nRequires: Level 40\nUsed when you take Chaos damage from a Hit\n--------\nItem Level: 81\n--------\n{ Implicit Modifier }\nUsed when you take Chaos damage from a Hit\n{ Unique Modifier }\n19(15-25)% increased Duration\n{ Unique Modifier }\n50% of Chaos damage you prevent when Hit Recouped as Life and Mana during effect";
        let mut it = parse_item(t);
        apply_entry_filter_defaults(&mut it);
        assert_eq!(enabled(&it), vec!["19% increased Duration"],
            "{:?}", it.modifiers);
        assert!(!it.modifiers.iter().any(|m|
            m.name.contains("Chaos Resistance")
            || m.name.starts_with("Used when")), "{:?}", it.modifiers);
        assert_eq!(it.modifiers[0].min, Some(18.0));
        let body = search_body(&it);
        assert_eq!(body["query"]["name"], "Forsaken Bangle");
        assert_eq!(body["query"]["type"], "Amethyst Charm");
        let idx = crate::stats::StatIndex::from_stats_json(
            &json!({"result": []}));
        assert_eq!(idx.map_modifier_for(&it.modifiers[0],
            "Charms|Amethyst Charm").as_deref(),
            Some("explicit.stat_2541588185")); 
        let (body, unmapped) = search_body_with_stats(&it, Some(&idx));
        assert!(unmapped.is_empty(), "{unmapped:?} {body}");
    }

    #[test]
    fn charm_flask_quality_filter_parity() {
        // EE2 and Guia: charm quality from 10 filters as
        // min equal to the item, flask only above 20.
        // Below the floor nothing filters, so a quality 0
        // Forsaken Bangle searches exactly like before.
        let forsaken = |q: u32| {
            let mut t = "Item Class: Charms\nRarity: Unique\nForsaken Bangle\nAmethyst Charm\n--------".to_string();
            if q > 0 { t += &format!("\nQuality: +{q}%"); }
            t += "\nLasts 4.76 Seconds\nConsumes 30 of 40 Charges on use\n+18% to Chaos Resistance\nRequires: Level 40\nUsed when you take Chaos damage from a Hit\n--------\nItem Level: 81\n--------\n{ Unique Modifier }\n19(15-25)% increased Duration";
            let mut it = parse_item(&t);
            apply_entry_filter_defaults(&mut it);
            it
        };
        for (q, want) in [(0, None), (9, None), (10, Some(10)),
                          (20, Some(20))] {
            let it = forsaken(q);
            assert_eq!(quality_filter_min(&it, false), want, "q{q}");
            let body = search_body(&it);
            let quality = &body["query"]["filters"]["type_filters"]
                ["filters"]["quality"];
            match want {
                Some(v) => assert_eq!(quality, &json!({"min": v})),
                None => assert!(quality.is_null(), "q{q} {body}"),
            }
        }
        // Magic charm same rule, rare shaped charm too:
        // rarity never gates the quality floor.
        for rarity in ["Magic", "Rare"] {
            let t = format!("Item Class: Charms\nRarity: {rarity}\nThawing Charm\n--------\nQuality: +10%\nItem Level: 80\n--------\n{{ Implicit Modifier }}\nUsed when you become Frozen");
            let it = parse_item(&t);
            assert_eq!(quality_filter_min(&it, false), Some(10),
                "{rarity}");
        }
        // Flask: 20 is information only in both engines,
        // above 20 filters as min, unique included.
        for (rarity, name, q, want) in [
            ("Magic", "Ultimate Life Flask", 20, None),
            ("Magic", "Ultimate Life Flask", 23, Some(23)),
            ("Unique", "Olroth's Resolve", 21, Some(21)),
            ("Magic", "Ultimate Mana Flask", 9, None),
        ] {
            let base = if rarity == "Unique" {
                format!("{name}\nUltimate Life Flask") } else { name.into() };
            let t = format!("Item Class: Life Flasks\nRarity: {rarity}\n{base}\n--------\nQuality: +{q}%\nItem Level: 80");
            let it = parse_item(&t);
            assert_eq!(quality_filter_min(&it, false), want,
                "{rarity} q{q}");
            let body = search_body(&it);
            let quality = &body["query"]["filters"]["type_filters"]
                ["filters"]["quality"];
            match want {
                Some(v) => assert_eq!(quality, &json!({"min": v})),
                None => assert!(quality.is_null(), "{rarity} q{q} {body}"),
            }
        }
    }

    #[test]
    fn ten_random_gems_and_charms_protected() {
        // 5 random gems outside the report set.
        let ice = gem("Ice Nova", "Skill Gems", 20, 0, 2, false);
        assert_eq!((ice.gem_level_filter, ice.gem_quality_filter,
            ice.gem_sockets_filter), (Some(20), None, None));
        let empower = gem("Empower", "Support Gems", 3, 0, 0, false);
        assert_eq!(empower.gem_level_filter, Some(3),
            "special support counts from 3");
        let enhance = gem("Enhance", "Support Gems", 4, 20, 5, false);
        assert_eq!((enhance.gem_level_filter, enhance.gem_quality_filter,
            enhance.gem_sockets_filter), (Some(4), Some(20), None),
            "special support sockets never filter");
        let fireball = gem("Fireball", "Skill Gems", 18, 20, 3, false);
        assert_eq!((fireball.gem_level_filter, fireball.gem_quality_filter,
            fireball.gem_sockets_filter), (None, Some(20), Some(3)),
            "below 19 level stays Any, quality and sockets protect");
        let enlighten = gem("Enlighten", "Support Gems", 2, 0, 0, false);
        assert_eq!(enlighten.gem_level_filter, None,
            "special support below 3 stays Any");
        // 5 random charms outside the report set.
        let amethyst = charm("Amethyst Charm", 0, &[
            (2, "Prefix", "32(28-38)% increased Charges gained"),
            (4, "Suffix", "18(12-22)% increased Charm Effect Duration")]);
        assert_eq!(enabled(&amethyst).len(), 1, "strong only");
        let jade = charm("Jade Charm", 12, &[
            (5, "Prefix", "Recover 40(35-55) Life when Used"),
            (5, "Suffix", "12(8-16)% increased Charm Effect Duration")]);
        assert_eq!(enabled(&jade).len(), 1, "weak pair checks best one");
        let silver = charm("Silver Charm", 20, &[
            (2, "Prefix", "30(25-35)% reduced Charm Charges used"),
            (2, "Suffix", "24(20-30)% increased Charm Effect")]);
        assert_eq!(enabled(&silver).len(), 2, "tier 2 pair whole");
        let gold = charm("Gold Charm", 0, &[
            (1, "Suffix", "28(24-34)% increased Charm Effect Duration")]);
        assert_eq!(enabled(&gold).len(), 1);
        let granite = charm("Granite Charm", 9, &[
            (3, "Prefix", "Recover 60(50-70) Life when Used"),
            (2, "Suffix", "26(22-32)% increased Charm Effect")]);
        assert_eq!(enabled(&granite).len(), 1, "one strong, one weak");
        let body = search_body(&granite);
        assert!(body["query"]["filters"]["type_filters"]["filters"]
            ["quality"].is_null(), "quality 9 below charm floor: {body}");
    }
}
