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
pub const SEARCH_MIN_INTERVAL_MS: u64 = 2_000;
/// Minimum spacing between any other trade requests (fetch, data).
pub const REQUEST_MIN_INTERVAL_MS: u64 = 400;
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
#[derive(Debug, Clone, Default)]
pub struct RateBudget {
    pub cooldown_until_ms: u64,
    pub last_search_ms: u64,
    pub last_request_ms: u64,
    /// True when the last headers show a rule at or near its cap:
    /// relax levels stop instead of spending the last hits.
    pub tight: bool,
}
impl RateBudget {
    /// Milliseconds the caller must wait before sending, 0 = send
    /// now. Cooldown (429 / active restriction) always wins.
    pub fn wait_ms(&self, kind: RequestKind, now_ms: u64) -> u64 {
        let cooldown = self.cooldown_until_ms.saturating_sub(now_ms);
        if cooldown > 0 { return cooldown; }
        let (last, interval) = match kind {
            RequestKind::Search => (self.last_search_ms.max(self.last_request_ms),
                                    SEARCH_MIN_INTERVAL_MS),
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
            let wait = retry_after_secs.unwrap_or(60).max(1);
            self.cooldown_until_ms = self.cooldown_until_ms.max(now_ms + wait * 1000);
            note = Some(format!("rate limit 429 cooldown {wait}s until_ms={}",
                                self.cooldown_until_ms));
        }
        self.tight = false;
        for (rule, state) in rules.iter().zip(states.iter()) {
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
    budget().cooldown_remaining_secs(now_ms())
}
pub fn cooldown_until_ms() -> u64 { budget().cooldown_until_ms }
pub fn relax_allowed() -> bool { budget().relax_allowed(now_ms()) }

/// Guard held for the whole request. Acquisition waits out the
/// min interval (queue spacing) but never waits out a cooldown:
/// during cooldown the caller gets the remaining seconds back and
/// must not send anything.
pub struct RequestPermit { _queue: std::sync::MutexGuard<'static, ()> }
pub fn acquire(kind: RequestKind) -> Result<RequestPermit, u64> {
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

/// Record response headers (any trade endpoint). Header names are
/// matched case-insensitively by reqwest already; caller passes
/// the raw values it found.
pub fn note_response(status: u16, rule_headers: &[String], state_headers: &[String],
                     retry_after_secs: Option<u64>) {
    let rules: Vec<RateRule> = rule_headers.iter()
        .flat_map(|h| parse_rate_rules(h)).collect();
    let states: Vec<RateState> = state_headers.iter()
        .flat_map(|h| parse_rate_states(h)).collect();
    if rules.is_empty() && states.is_empty() && status != 429 { return; }
    crate::log::log(&format!(
        "trade rate headers status={status} rules={rules:?} states={states:?} retry_after={retry_after_secs:?}"));
    if let Some(note) = budget().note_headers(&rules, &states, retry_after_secs,
                                              status, now_ms()) {
        crate::log::log(&note);
    }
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
        assert_eq!(b.wait_ms(RequestKind::Search, 12_000), 0);
        b.note_sent(RequestKind::Other, 12_000);
        assert_eq!(b.wait_ms(RequestKind::Other, 12_100),
                   REQUEST_MIN_INTERVAL_MS - 100);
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
