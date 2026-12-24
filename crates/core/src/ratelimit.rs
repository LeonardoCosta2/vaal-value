//! Trade request budget, EE2 style: every official trade request
//! goes through one global queue, spaced by a minimum interval,
//! and the X-Rate-Limit headers GGG returns drive a real cooldown.
//! During cooldown nothing is sent at all: the UI counts down to
//! the next allowed search instead of retrying into a longer ban.
//! Leonardo hit repeated 429 retry_after=60s because relax levels
//! fired search+fetch chunks back to back with no spacing.

use std::sync::Mutex;
use std::time::Duration;

/// Minimum spacing between two search/exchange POSTs. Relax levels
/// are searches too, so a zero-result item can no longer fire six
/// searches in one second.
/// Worst-case search spacing before headers are known. Headers
/// allow 5 searches/10s, so sustained spacing never needs more
/// than ~2.1s; with ample budget the adaptive interval is 0 and
/// searches never wait (Leonardo: only slow if the site is slow).
pub const SEARCH_MIN_INTERVAL_MS: u64 = 2_100;
/// Minimum spacing between any other trade requests (fetch, data).
pub const REQUEST_MIN_INTERVAL_MS: u64 = 100;
/// Ctrl+D debounce: presses closer than this are one check.
pub const CTRL_D_DEBOUNCE_MS: u64 = 900;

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
    pub fn wait_ms(&self, kind: RequestKind, now_ms: u64) -> u64 {
        let cooldown = self.cooldown_until_ms.saturating_sub(now_ms);
        if cooldown > 0 { return cooldown; }
        let (last, interval) = match kind {
            RequestKind::Search => (self.last_search_ms.max(self.last_request_ms),
                                    self.search_interval_ms),
            RequestKind::Other => (self.last_request_ms, REQUEST_MIN_INTERVAL_MS),
        };
        if last == 0 { return 0; }
        (last + interval).saturating_sub(now_ms)
    }
    pub fn cooldown_remaining_secs(&self, now_ms: u64) -> u64 {
        let ms = self.cooldown_until_ms.saturating_sub(now_ms);
        ms.div_ceil(1000)
    }
    pub fn note_sent(&mut self, kind: RequestKind, now_ms: u64) {
        self.last_request_ms = now_ms;
        if kind == RequestKind::Search { self.last_search_ms = now_ms; }
    }
    /// Fold response headers into the budget. Returns a log line
    /// when a cooldown starts or the budget turns tight.
    pub fn note_headers(&mut self, rules: &[RateRule], states: &[RateState],
                        retry_after_secs: Option<u64>, status: u16,
                        now_ms: u64) -> Option<String> {
        let mut note = None;
        if status == 429 {
            // Real header only, never an assumed 60s: Leonardo's
            // first request of a run 429'd 5 min after the previous
            // one, so the restriction was longer than the fake 60s
            // countdown we showed. State restriction below can
            // extend this; with neither header we log unknown and
            // invent no unlock time.
            match retry_after_secs {
                Some(wait) if wait > 0 => {
                    self.cooldown_until_ms = self.cooldown_until_ms.max(now_ms + wait * 1000);
                    note = Some(format!("rate limit 429 cooldown {wait}s from Retry-After until_ms={}",
                                        self.cooldown_until_ms));
                }
                _ => note = Some("rate limit 429 with no Retry-After header, unlock unknown from headers".into()),
            }
        }
        if !rules.is_empty() { self.tight = false; }
        for (rule, state) in rules.iter().zip(states.iter()) {
            // Adaptive: ample budget (at least 2 hits of headroom
            // on every rule) means no artificial wait at all. Near
            // the cap, space at period/max + margin, capped 2.1s.
            let needed = if state.hits + 2 <= rule.max { 0 }
                else if rule.max > 0 {
                    (rule.period_secs * 1000 / rule.max + 100)
                        .min(SEARCH_MIN_INTERVAL_MS)
                } else { SEARCH_MIN_INTERVAL_MS };
            self.search_interval_ms = self.search_interval_ms.max(needed)
                .min(SEARCH_MIN_INTERVAL_MS);
            if needed == 0 && rules.len() == 1 {
                self.search_interval_ms = 0;
            }
            if state.restriction_remaining_secs > 0 {
                let until = now_ms + state.restriction_remaining_secs * 1000;
                if until > self.cooldown_until_ms {
                    self.cooldown_until_ms = until;
                    note = Some(format!(
                        "rate limit restriction active {}s (rule {} per {}s) until_ms={}",
                        state.restriction_remaining_secs, rule.max,
                        rule.period_secs, until));
                }
            }
            // At the cap, or one hit away on a short window: stop
            // relaxing and space the next search out.
            if rule.max > 0 && state.hits + 1 >= rule.max {
                self.tight = true;
            }
        }
        if note.is_none() && self.tight {
            note = Some("rate limit budget tight, relax levels will stop".into());
        }
        note
    }
    /// Relaxing spends another search. Allowed only with no
    /// cooldown and a budget that is not tight.
    pub fn relax_allowed(&self, now_ms: u64) -> bool {
        self.cooldown_until_ms <= now_ms && !self.tight
    }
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

static RESTORED: std::sync::Once = std::sync::Once::new();
/// Load the persisted cooldown once per run, before any request.
pub fn restore_persisted() {
    RESTORED.call_once(|| {
        let until = crate::settings::Settings::load().trade_cooldown_until_unix;
        if until > 0 {
            let mut b = budget();
            b.cooldown_until_ms = b.cooldown_until_ms.max((until as u64) * 1000);
            let left = b.cooldown_remaining_secs(now_ms());
            if left > 0 {
                crate::log::log(&format!(
                    "rate limit cooldown restored from settings, {left}s left, unlock_unix={until}"));
            }
        }
    });
}
fn persist_cooldown() {
    let until = (budget().cooldown_until_ms / 1000) as i64;
    let mut s = crate::settings::Settings::load();
    if s.trade_cooldown_until_unix != until {
        s.trade_cooldown_until_unix = until;
        let _ = s.save();
        crate::log::log(&format!("rate limit cooldown persisted until_unix={until}"));
    }
}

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

/// Guard held for the whole request. Acquisition waits out the
/// min interval (queue spacing) but never waits out a cooldown:
/// during cooldown the caller gets the remaining seconds back and
/// must not send anything.
pub struct RequestPermit { _queue: std::sync::MutexGuard<'static, ()> }
pub fn acquire(kind: RequestKind) -> Result<RequestPermit, u64> {
    restore_persisted();
    let queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let wait = budget().wait_ms(kind, now_ms());
    let cooldown = budget().cooldown_remaining_secs(now_ms());
    if cooldown > 0 {
        crate::log::log(&format!(
            "trade request blocked by rate limit cooldown, {cooldown}s left, nothing sent"));
        return Err(cooldown);
    }
    if wait > 0 {
        crate::log::log(&format!("trade request queue spacing wait {wait}ms kind={kind:?}"));
        std::thread::sleep(Duration::from_millis(wait));
    }
    budget().note_sent(kind, now_ms());
    Ok(RequestPermit { _queue: queue })
}

/// Record response headers (any trade endpoint), grouped by rule
/// name exactly as GGG sends them: X-Rate-Limit-Ip pairs with
/// X-Rate-Limit-Ip-State, X-Rate-Limit-Account with its state.
/// The old code flattened every rule and state into two lists and
/// zipped them, which mispairs as soon as two policies exist and
/// can read the wrong restriction. Raw headers are logged exact.
pub fn note_response(status: u16, raw_headers: &[(String, String)],
                     retry_after_secs: Option<u64>) {
    if raw_headers.is_empty() && status != 429 { return; }
    let raw: Vec<String> = raw_headers.iter()
        .map(|(n, v)| format!("{n}: {v}")).collect();
    crate::log::log(&format!(
        "trade rate headers status={status} retry_after={retry_after_secs:?} raw=[{}]",
        raw.join(" | ")));
    let mut groups: Vec<(String, Vec<RateRule>, Vec<RateState>)> = Vec::new();
    for (name, value) in raw_headers {
        let Some(rest) = name.strip_prefix("x-rate-limit-") else { continue };
        if rest == "policy" || rest == "rules" { continue; }
        let (group, is_state) = match rest.strip_suffix("-state") {
            Some(g) => (g.to_string(), true),
            None => (rest.to_string(), false),
        };
        let entry = match groups.iter_mut().find(|(g, _, _)| *g == group) {
            Some(e) => e,
            None => { groups.push((group, vec![], vec![])); groups.last_mut().unwrap() }
        };
        if is_state { entry.2.extend(parse_rate_states(value)); }
        else { entry.1.extend(parse_rate_rules(value)); }
    }
    let mut b = budget();
    b.search_interval_ms = 0; b.tight = false;
    let before = b.cooldown_until_ms;
    // Retry-After applied once, then each policy group folds in.
    if let Some(note) = b.note_headers(&[], &[], retry_after_secs, status, now_ms()) {
        crate::log::log(&note);
    }
    for (group, rules, states) in &groups {
        crate::log::log(&format!(
            "trade rate policy group={group} rules={rules:?} states={states:?}"));
        if let Some(note) = b.note_headers(rules, states, None, 200, now_ms()) {
            crate::log::log(&format!("group={group} {note}"));
        }
    }
    if groups.is_empty() { b.search_interval_ms = SEARCH_MIN_INTERVAL_MS; }
    crate::log::log(&format!("rate budget adaptive search_interval_ms={} tight={}",
        b.search_interval_ms, b.tight));
    let changed = b.cooldown_until_ms != before;
    drop(b);
    if changed { persist_cooldown(); }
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
    #[test] fn spacing_between_searches() {
        let mut b = RateBudget::default();
        assert_eq!(b.wait_ms(RequestKind::Search, 10_000), 0);
        b.note_sent(RequestKind::Search, 10_000);
        // Next search waits the full interval, fetch waits less.
        assert_eq!(b.wait_ms(RequestKind::Search, 10_500),
                   SEARCH_MIN_INTERVAL_MS - 500);
        assert_eq!(b.wait_ms(RequestKind::Other, 10_500), 0);
        assert_eq!(b.wait_ms(RequestKind::Search, 12_100), 0);
        b.note_sent(RequestKind::Other, 15_000);
        assert_eq!(b.wait_ms(RequestKind::Other, 15_100),
                   REQUEST_MIN_INTERVAL_MS - 100);
    }
    #[test] fn retry_after_seconds_and_http_date() {
        assert_eq!(parse_retry_after("90", 1000), Some(90));
        // 2026-12-24 16:11:00 GMT = unix 1798128660
        assert_eq!(parse_retry_after("Thu, 24 Dec 2026 16:11:00 GMT", 1798128660 - 300), Some(300));
        assert_eq!(parse_retry_after("junk", 0), None);
    }
    #[test] fn cooldown_429_without_header_invents_nothing() {
        let mut b = RateBudget::default();
        let note = b.note_headers(&[], &[], None, 429, 100_000).unwrap();
        assert!(note.contains("unknown"), "{note}");
        assert_eq!(b.cooldown_remaining_secs(100_000), 0);
    }
    #[test] fn cooldown_blocks_and_counts_down() {
        let mut b = RateBudget::default();
        let note = b.note_headers(&[], &[], Some(60), 429, 100_000);
        assert!(note.unwrap().contains("60s"));
        assert_eq!(b.cooldown_remaining_secs(100_000), 60);
        assert_eq!(b.cooldown_remaining_secs(130_500), 30);
        assert_eq!(b.wait_ms(RequestKind::Search, 130_000), 30_000);
        assert!(!b.relax_allowed(130_000));
        assert_eq!(b.cooldown_remaining_secs(160_000), 0);
        assert!(b.relax_allowed(160_000));
    }
    #[test] fn active_restriction_header_sets_cooldown() {
        let mut b = RateBudget::default();
        let rules = parse_rate_rules("5:10:60");
        let states = parse_rate_states("5:10:42");
        b.note_headers(&rules, &states, None, 200, 50_000);
        assert_eq!(b.cooldown_remaining_secs(50_000), 42);
        assert!(b.tight);
    }
    #[test] fn adaptive_spacing_ample_budget_never_waits() {
        let mut b = RateBudget::default();
        // Headers: 5 searches / 10s, only 1 used. Next search now.
        b.note_headers(&parse_rate_rules("5:10:60"),
                       &parse_rate_states("1:10:0"), None, 200, 10_000);
        assert_eq!(b.search_interval_ms, 0);
        b.note_sent(RequestKind::Search, 10_000);
        assert_eq!(b.wait_ms(RequestKind::Search, 10_050), 0);
        // Near cap 4/5: spacing period/max+margin = 2.1s max.
        b.note_headers(&parse_rate_rules("5:10:60"),
                       &parse_rate_states("4:10:0"), None, 200, 10_100);
        assert_eq!(b.search_interval_ms, 2_100);
        assert!(b.tight);
        assert_eq!(b.wait_ms(RequestKind::Search, 10_100), 2_000);
    }
    #[test] fn tight_budget_stops_relax() {
        let mut b = RateBudget::default();
        let rules = parse_rate_rules("5:10:60,15:60:300");
        // One hit from the short cap: tight, no relax spend.
        let states = parse_rate_states("4:10:0,8:60:0");
        b.note_headers(&rules, &states, None, 200, 50_000);
        assert!(b.tight);
        assert!(!b.relax_allowed(50_000));
        assert_eq!(b.cooldown_remaining_secs(50_000), 0);
        // Comfortable state clears tight again.
        let states = parse_rate_states("1:10:0,2:60:0");
        b.note_headers(&rules, &states, None, 200, 60_000);
        assert!(!b.tight);
        assert!(b.relax_allowed(60_000));
    }
}
