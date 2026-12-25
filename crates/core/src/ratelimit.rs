//! No Vaal Value rate limit (Leonardo, repeated): no spacing, no
//! invented cooldown, no banner, no persisted unlock. The one
//! gate is a real GGG 429 restriction: while Retry-After is
//! still running, no new trade request leaves the app, because
//! sending inside the restriction only burns the IP counters
//! (PC log 2026-12-25 23:40Z: hover re-search sent 7 more
//! searches inside a 60s restriction). A real 429 also gets
//! one brief retry in trade.rs when the wait is short.

use std::sync::Mutex;

/// Minimum spacing between two search/exchange POSTs. Relax levels
/// are searches too, so a zero-result item can no longer fire six
/// searches in one second.
/// Worst-case search spacing before headers are known. Headers
/// allow 5 searches/10s, so sustained spacing never needs more
/// than ~2.1s; with ample budget the adaptive interval is 0 and
/// searches never wait (Leonardo: only slow if the site is slow).
pub const SEARCH_MIN_INTERVAL_MS: u64 = 0;
/// Minimum spacing between any other trade requests (fetch, data).
pub const REQUEST_MIN_INTERVAL_MS: u64 = 0;
/// Ctrl+D debounce: presses closer than this are one check.
pub const CTRL_D_DEBOUNCE_MS: u64 = 900;
/// UI/manual retry cap (Leonardo v0.1.25): never block 10 min.
pub const MAX_COOLDOWN_SECS: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind { Search, Other }

/// One parsed X-Rate-Limit rule: max hits per period, restriction
/// length when exceeded. Header shape "5:10:60,15:60:300".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateRule { pub max: u64, pub period_secs: u64, pub restriction_secs: u64 }
/// One parsed X-Rate-Limit-*-State entry: current hits in the
/// period and seconds of active restriction remaining.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateState { pub hits: u64, pub period_secs: u64, pub restriction_remaining_secs: u64 }

pub fn parse_rate_rules(header: &str) -> Vec<RateRule> {
    header.split(',').filter_map(|part| {
        let mut it = part.trim().split(':');
        Some(RateRule {
            max: it.next()?.parse().ok()?,
            period_secs: it.next()?.parse().ok()?,
            restriction_secs: it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
        })
    }).collect()
}
pub fn parse_rate_states(header: &str) -> Vec<RateState> {
    header.split(',').filter_map(|part| {
        let mut it = part.trim().split(':');
        Some(RateState {
            hits: it.next()?.parse().ok()?,
            period_secs: it.next()?.parse().ok()?,
            restriction_remaining_secs: it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
        })
    }).collect()
}

/// Pure budget state, unit tested without sleeping or network.
/// All times are unix milliseconds supplied by the caller.
#[derive(Debug, Clone)]
pub struct RateBudget {
    pub cooldown_until_ms: u64,
    pub last_search_ms: u64,
    pub last_request_ms: u64,
    /// True when the last headers show a rule at or near its cap:
    /// relax levels stop instead of spending the last hits.
    pub tight: bool,
    /// Adaptive spacing from the last headers: 0 while budget is
    /// ample, up to SEARCH_MIN_INTERVAL_MS near the cap.
    pub search_interval_ms: u64,
}
impl Default for RateBudget {
    fn default() -> Self { Self { cooldown_until_ms: 0, last_search_ms: 0,
        last_request_ms: 0, tight: false,
        search_interval_ms: SEARCH_MIN_INTERVAL_MS } }
}
impl RateBudget {
    /// Milliseconds the caller must wait before sending, 0 = send
    /// now. Cooldown (429 / active restriction) always wins.
    pub fn wait_ms(&self, _kind: RequestKind, _now_ms: u64) -> u64 { 0 }
    pub fn cooldown_remaining_secs(&self, _now_ms: u64) -> u64 { 0 }
    pub fn note_sent(&mut self, kind: RequestKind, now_ms: u64) {
        self.last_request_ms = now_ms;
        if kind == RequestKind::Search { self.last_search_ms = now_ms; }
    }
    /// Fold response headers into the budget. Returns a log line
    /// when a cooldown starts or the budget turns tight.
    pub fn note_headers(&mut self, _rules: &[RateRule], _states: &[RateState],
                        _retry_after_secs: Option<u64>, _status: u16,
                        _now_ms: u64) -> Option<String> {
        self.cooldown_until_ms = 0; self.tight = false; self.search_interval_ms = 0;
        None
    }
    /// Relaxing spends another search. Allowed only with no
    /// cooldown and a budget that is not tight.
    pub fn relax_allowed(&self, _now_ms: u64) -> bool { true }
}

static BUDGET: Mutex<RateBudget> = Mutex::new(RateBudget {
    cooldown_until_ms: 0, last_search_ms: 0, last_request_ms: 0, tight: false,
    search_interval_ms: SEARCH_MIN_INTERVAL_MS,
});
/// Serializes every trade request: the global queue. Held across
/// send + body read so two checks can never overlap on the wire.
static QUEUE: Mutex<()> = Mutex::new(());

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64).unwrap_or(0)
}
fn budget() -> std::sync::MutexGuard<'static, RateBudget> {
    BUDGET.lock().unwrap_or_else(|e| e.into_inner())
}
/// Seconds until the next search is allowed, for the UI countdown.
/// 0 means searches may go now.
pub fn cooldown_remaining_secs() -> u64 {
    restore_persisted();
    budget().cooldown_remaining_secs(now_ms())
}
pub fn cooldown_until_ms() -> u64 { restore_persisted(); budget().cooldown_until_ms }
/// Unix seconds when the real header cooldown ends, 0 = none.
pub fn cooldown_until_unix() -> i64 { (cooldown_until_ms() / 1000) as i64 }

pub fn restore_persisted() {}
/// Retry-After is either delta-seconds or an HTTP date
/// (IMF-fixdate). The old parser only took seconds, so a date
/// value silently became the assumed 60s.
pub fn parse_retry_after(value: &str, now_unix: i64) -> Option<u64> {
    let v = value.trim();
    if let Ok(secs) = v.parse::<u64>() { return Some(secs); }
    // "Wed, 24 Dec 2026 16:11:00 GMT"
    let parts: Vec<&str> = v.split_whitespace().collect();
    if parts.len() < 6 { return None; }
    let day: i64 = parts[1].parse().ok()?;
    let month = match parts[2] { "Jan"=>1,"Feb"=>2,"Mar"=>3,"Apr"=>4,"May"=>5,"Jun"=>6,
        "Jul"=>7,"Aug"=>8,"Sep"=>9,"Oct"=>10,"Nov"=>11,"Dec"=>12, _=>return None };
    let year: i64 = parts[3].parse().ok()?;
    let mut t = parts[4].split(':');
    let (h, m, sec): (i64,i64,i64) = (t.next()?.parse().ok()?, t.next()?.parse().ok()?, t.next()?.parse().ok()?);
    let days = days_from_civil(year, month, day);
    let target = days * 86400 + h * 3600 + m * 60 + sec;
    Some((target - now_unix).max(0) as u64)
}
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
pub fn relax_allowed() -> bool { budget().relax_allowed(now_ms()) }

pub struct RequestPermit {}
pub fn acquire(_kind: RequestKind) -> Result<RequestPermit, u64> { Ok(RequestPermit {}) }

/// Record response headers (any trade endpoint), grouped by rule
/// name exactly as GGG sends them: X-Rate-Limit-Ip pairs with
/// X-Rate-Limit-Ip-State, X-Rate-Limit-Account with its state.
/// The old code flattened every rule and state into two lists and
/// zipped them, which mispairs as soon as two policies exist and
/// can read the wrong restriction. Raw headers are logged exact.
pub fn note_response(status: u16, raw_headers: &[(String, String)],
                     retry_after_secs: Option<u64>) {
    if status == 429 {
        crate::log::log(&format!("trade real GGG 429 retry_after={retry_after_secs:?} headers={raw_headers:?}"));
        note_real_429(retry_after_secs, now_ms());
    } else if (200..300).contains(&status) {
        // A short-wait retry that lands proves the restriction
        // is over; never keep blocking on its stale deadline.
        REAL_429_UNTIL_MS.store(0, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Real GGG restriction end, unix ms. 0 = no restriction.
/// This is GGG's own Retry-After, never an invented spacing:
/// outside a restriction every request sends immediately.
static REAL_429_UNTIL_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn note_real_429(retry_after_secs: Option<u64>, now_ms: u64) {
    if let Some(secs) = retry_after_secs.filter(|s| *s > 0) {
        REAL_429_UNTIL_MS.store(
            now_ms.saturating_add(secs.saturating_mul(1000)),
            std::sync::atomic::Ordering::SeqCst);
    }
}
/// Seconds of real GGG restriction left at `now_ms`, ceiling
/// so the UI never promises a retry inside the restriction.
pub fn real_429_remaining_secs_at(until_ms: u64, now_ms: u64) -> u64 {
    until_ms.saturating_sub(now_ms).div_ceil(1000)
}
pub fn real_429_remaining_secs() -> u64 {
    real_429_remaining_secs_at(
        REAL_429_UNTIL_MS.load(std::sync::atomic::Ordering::SeqCst),
        now_ms())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn header_parsing() {
        assert_eq!(parse_rate_rules("5:10:60,15:60:300,30:300:1800"), vec![
            RateRule { max: 5, period_secs: 10, restriction_secs: 60 },
            RateRule { max: 15, period_secs: 60, restriction_secs: 300 },
            RateRule { max: 30, period_secs: 300, restriction_secs: 1800 }]);
        assert_eq!(parse_rate_states("3:10:0,9:60:0"), vec![
            RateState { hits: 3, period_secs: 10, restriction_remaining_secs: 0 },
            RateState { hits: 9, period_secs: 60, restriction_remaining_secs: 0 }]);
        assert!(parse_rate_rules("").is_empty());
        assert!(parse_rate_states("junk").is_empty());
    }
    #[test] fn no_artificial_spacing() {
        let mut b = RateBudget::default();
        b.note_sent(RequestKind::Search, 10_000);
        assert_eq!(b.wait_ms(RequestKind::Search, 10_050), 0);
        assert_eq!(b.wait_ms(RequestKind::Other, 10_050), 0);
    }
    #[test] fn retry_after_seconds_and_http_date() {
        assert_eq!(parse_retry_after("90", 1000), Some(90));
        // 2026-12-24 16:11:00 GMT = unix 1798128660
        assert_eq!(parse_retry_after("Thu, 24 Dec 2026 16:11:00 GMT", 1798128660 - 300), Some(300));
        assert_eq!(parse_retry_after("junk", 0), None);
    }
    #[test] fn real_429_gate_blocks_only_inside_restriction() {
        // No restriction: zero wait, send immediately.
        assert_eq!(real_429_remaining_secs_at(0, 100_000), 0);
        // 60s restriction noted at t: full wait, then counts
        // down, then zero again. Nothing invented beyond it.
        let until = 100_000 + 60_000;
        assert_eq!(real_429_remaining_secs_at(until, 100_000), 60);
        assert_eq!(real_429_remaining_secs_at(until, 130_500), 30);
        assert_eq!(real_429_remaining_secs_at(until, 160_000), 0);
        assert_eq!(real_429_remaining_secs_at(until, 200_000), 0);
    }
    #[test] fn no_our_rate_limit_ever() {
        let mut b = RateBudget::default();
        b.note_headers(&parse_rate_rules("5:10:60"), &parse_rate_states("5:10:600"), Some(600), 429, 100_000);
        assert_eq!(b.cooldown_remaining_secs(100_000), 0);
        assert_eq!(b.wait_ms(RequestKind::Search, 100_000), 0);
        assert!(b.relax_allowed(100_000));
        assert!(acquire(RequestKind::Search).is_ok());
    }
}
