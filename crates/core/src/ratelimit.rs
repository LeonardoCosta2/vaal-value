//! GGG header driven pacing (Leonardo approved 2027-01-01).
//!
//! No invented spacing while the budget is ample. Response
//! headers are grouped by policy, reconciled with our own sent
//! timestamps, and only a request that would spend the reserved
//! last hit waits. Search, necessary fetch and current exchange
//! may spend that hit. Extra fetch and data reserve one hit for
//! the next search, background work reserves two. An active GGG
//! restriction is never retried into: callers get the wait and
//! send nothing until it ends.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

pub const CTRL_D_DEBOUNCE_MS: u64 = 900;
/// Legacy name kept for callers and docs. There is no fixed
/// spacing any more, pacing comes from the live headers.
pub const SEARCH_MIN_INTERVAL_MS: u64 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RequestKind {
    Search,
    Fetch,
    Exchange,
    FetchExtra,
    Data,
    Background,
    Other,
}
impl RequestKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::Fetch => "fetch",
            Self::Exchange => "exchange",
            Self::FetchExtra => "fetch-extra",
            Self::Data => "data",
            Self::Background => "background",
            Self::Other => "other",
        }
    }
    /// Hits kept for a future user search. Current search,
    /// necessary fetch and current exchange are the user search,
    /// so they may spend the last hit.
    pub fn reserve_hits(self) -> u64 {
        match self {
            Self::Search | Self::Fetch | Self::Exchange => 0,
            Self::FetchExtra | Self::Data | Self::Other => 1,
            Self::Background => 2,
        }
    }
    /// Longest automatic pacing sleep. Longer than this the
    /// caller gets the wait instead of a worker sleeping into a
    /// stale generation. Background work never sleeps for budget.
    pub fn max_pace_ms(self) -> u64 {
        match self {
            Self::Search | Self::Fetch | Self::Exchange => 15_000,
            Self::FetchExtra | Self::Data | Self::Other => 2_000,
            Self::Background => 0,
        }
    }
    pub fn from_label(label: &str) -> Self {
        match label {
            "search" | "whisper" => Self::Search,
            "fetch" => Self::Fetch,
            "fetch-extra" => Self::FetchExtra,
            "exchange" => Self::Exchange,
            "exchange-background" | "data-static" => Self::Background,
            label if label.starts_with("data-") => Self::Data,
            _ => Self::Other,
        }
    }
}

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

#[derive(Debug, Clone, Default)]
struct PolicyState {
    rules: Vec<RateRule>,
    states: Vec<RateState>,
    observed_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateDecision {
    Send { remaining: Option<u64> },
    Pace { wait_ms: u64, remaining: Option<u64> },
    Blocked { wait_secs: u64, remaining: Option<u64> },
}
impl RateDecision {
    pub fn remaining(self) -> Option<u64> {
        match self {
            Self::Send { remaining }
            | Self::Pace { remaining, .. }
            | Self::Blocked { remaining, .. } => remaining,
        }
    }
}

/// Pure budget state, unit tested without sleeping or network.
/// All times are unix milliseconds supplied by the caller.
#[derive(Debug, Clone, Default)]
pub struct RateBudget {
    pub cooldown_until_ms: u64,
    pub last_search_ms: u64,
    pub last_request_ms: u64,
    pub tight: bool,
    pub search_interval_ms: u64,
    policies: HashMap<String, PolicyState>,
    sent_ms: VecDeque<u64>,
    endpoint_cooldown_until_ms: HashMap<String, u64>,
    endpoint_429_ms: HashMap<String, VecDeque<u64>>,
}

impl RateBudget {
    fn prune_sent(&mut self, now_ms: u64) {
        // Longest GGG period seen in the wild is well under an
        // hour. Keep one hour and a hard count cap so a tray app
        // running for days never grows this without bound.
        while self.sent_ms.front().is_some_and(|at| {
            now_ms.saturating_sub(*at) > 3600 * 1000
        }) {
            self.sent_ms.pop_front();
        }
        while self.sent_ms.len() > 4096 {
            self.sent_ms.pop_front();
        }
    }

    fn remaining_for(&self, policy: &PolicyState, rule: &RateRule,
                     state: &RateState, now_ms: u64) -> u64 {
        let period_ms = rule.period_secs.saturating_mul(1000);
        let sent_after = self.sent_ms.iter().filter(|at| {
            **at > policy.observed_ms
                && now_ms.saturating_sub(**at) < period_ms
        }).count() as u64;
        // Header hits age out over the window. Without decay,
        // hits from the shared bucket with no own timestamps
        // would pace forever: every recheck would read the same
        // exhausted state and wait another slot. Linear decay
        // is the honest estimate when GGG sends no reset time,
        // and the next response replaces it with real state.
        let elapsed = now_ms.saturating_sub(policy.observed_ms);
        let decayed_hits = if elapsed >= period_ms {
            0
        } else {
            (state.hits.saturating_mul(period_ms - elapsed))
                .div_ceil(period_ms)
        };
        rule.max.saturating_sub(decayed_hits.saturating_add(sent_after))
    }

    pub fn min_remaining(&self, now_ms: u64) -> Option<u64> {
        let mut remaining: Option<u64> = None;
        for policy in self.policies.values() {
            for rule in &policy.rules {
                if let Some(state) = policy.states.iter()
                    .find(|s| s.period_secs == rule.period_secs) {
                    let value = self.remaining_for(policy, rule, state, now_ms);
                    remaining = Some(remaining.map_or(value, |r| r.min(value)));
                }
            }
        }
        remaining
    }

    fn wait_for_rule(&self, rule: &RateRule, remaining: u64,
                     reserve: u64, now_ms: u64) -> u64 {
        if remaining > reserve { return 0; }
        let need = reserve - remaining + 1;
        let period_ms = rule.period_secs.saturating_mul(1000).max(1);
        let own: Vec<u64> = self.sent_ms.iter().copied()
            .filter(|at| now_ms.saturating_sub(*at) < period_ms)
            .collect();
        if own.len() as u64 >= need {
            // The need-th oldest own hit leaves the window at
            // sent + period. That is the earliest honest retry.
            return own[(need - 1) as usize]
                .saturating_add(period_ms)
                .saturating_sub(now_ms)
                .max(1);
        }
        // Hits we cannot attribute to our own timestamps came
        // from the shared IP or account bucket. Headers carry no
        // window reset, so estimate one slot as period / max and
        // re-read the headers on the next response instead of
        // sleeping a whole period on a guess.
        let slot_ms = period_ms.div_ceil(rule.max.max(1));
        slot_ms.saturating_mul(need).clamp(1, period_ms)
    }

    pub fn decision(&self, kind: RequestKind, label: &str,
                    now_ms: u64) -> RateDecision {
        let remaining = self.min_remaining(now_ms);
        let blocked_until = self.cooldown_until_ms.max(
            self.endpoint_cooldown_until_ms.get(label).copied().unwrap_or(0));
        if blocked_until > now_ms {
            return RateDecision::Blocked {
                wait_secs: blocked_until.saturating_sub(now_ms).div_ceil(1000),
                remaining,
            };
        }
        let reserve = kind.reserve_hits();
        let mut wait_ms = 0u64;
        for policy in self.policies.values() {
            for rule in &policy.rules {
                if let Some(state) = policy.states.iter()
                    .find(|s| s.period_secs == rule.period_secs) {
                    let left = self.remaining_for(policy, rule, state, now_ms);
                    wait_ms = wait_ms.max(
                        self.wait_for_rule(rule, left, reserve, now_ms));
                }
            }
        }
        if wait_ms == 0 {
            RateDecision::Send { remaining }
        } else if wait_ms <= kind.max_pace_ms() {
            RateDecision::Pace { wait_ms, remaining }
        } else {
            RateDecision::Blocked {
                wait_secs: wait_ms.div_ceil(1000), remaining }
        }
    }

    /// Reserve one hit atomically when the decision is Send.
    /// Parallel fetch pages each reserve, so the second page can
    /// never spend a hit the first page already claimed.
    pub fn reserve(&mut self, kind: RequestKind, label: &str,
                   now_ms: u64) -> RateDecision {
        self.prune_sent(now_ms);
        let decision = self.decision(kind, label, now_ms);
        if matches!(decision, RateDecision::Send { .. }) {
            self.note_sent(kind, now_ms);
        }
        decision
    }

    pub fn wait_ms(&self, kind: RequestKind, now_ms: u64) -> u64 {
        match self.decision(kind, kind.label(), now_ms) {
            RateDecision::Send { .. } => 0,
            RateDecision::Pace { wait_ms, .. } => wait_ms,
            RateDecision::Blocked { wait_secs, .. } =>
                wait_secs.saturating_mul(1000),
        }
    }

    pub fn cooldown_remaining_secs(&self, now_ms: u64) -> u64 {
        self.cooldown_until_ms.saturating_sub(now_ms).div_ceil(1000)
    }

    pub fn blocked_remaining_secs(&self, label: &str, now_ms: u64) -> u64 {
        let until = self.cooldown_until_ms.max(
            self.endpoint_cooldown_until_ms.get(label).copied().unwrap_or(0));
        until.saturating_sub(now_ms).div_ceil(1000)
    }

    pub fn note_sent(&mut self, kind: RequestKind, now_ms: u64) {
        self.last_request_ms = now_ms;
        if kind == RequestKind::Search { self.last_search_ms = now_ms; }
        self.sent_ms.push_back(now_ms);
        self.prune_sent(now_ms);
        self.refresh_tight(now_ms);
    }

    fn refresh_tight(&mut self, now_ms: u64) {
        self.tight = self.min_remaining(now_ms)
            .is_some_and(|remaining| remaining <= 1);
        self.search_interval_ms = 0;
    }

    /// Fold one policy pair into the budget. Kept for the pure
    /// tests and for callers that already parsed the headers.
    pub fn note_headers(&mut self, rules: &[RateRule], states: &[RateState],
                        retry_after_secs: Option<u64>, status: u16,
                        now_ms: u64) -> Option<String> {
        self.note_policy("default", rules.to_vec(), states.to_vec(), now_ms);
        self.note_status(status, "default", retry_after_secs, now_ms)
    }

    fn note_policy(&mut self, name: &str, rules: Vec<RateRule>,
                   states: Vec<RateState>, now_ms: u64) {
        if rules.is_empty() && states.is_empty() { return; }
        let entry = self.policies.entry(name.to_string()).or_default();
        if !rules.is_empty() { entry.rules = rules; }
        if !states.is_empty() { entry.states = states; }
        entry.observed_ms = now_ms;
        for state in &entry.states.clone() {
            if state.restriction_remaining_secs > 0 {
                self.cooldown_until_ms = self.cooldown_until_ms.max(
                    now_ms.saturating_add(
                        state.restriction_remaining_secs.saturating_mul(1000)));
            }
        }
        self.refresh_tight(now_ms);
    }

    /// Returns the effective wait in seconds when this response
    /// starts or confirms a restriction.
    fn note_status(&mut self, status: u16, label: &str,
                   retry_after_secs: Option<u64>,
                   now_ms: u64) -> Option<String> {
        if let Some(secs) = retry_after_secs.filter(|s| *s > 0) {
            self.cooldown_until_ms = self.cooldown_until_ms.max(
                now_ms.saturating_add(secs.saturating_mul(1000)));
        }
        if status != 429 {
            self.refresh_tight(now_ms);
            return None;
        }
        let known = self.blocked_remaining_secs(label, now_ms);
        if known > 0 {
            return Some(format!(
                "rate restriction label={label} wait_secs={known} source=headers"));
        }
        // 429 with no Retry-After, no body wait and no state
        // restriction: short endpoint backoff only, escalating on
        // repeats inside ten minutes. Other endpoints keep their
        // own budget decision, this one stops hammering.
        let history = self.endpoint_429_ms.entry(label.to_string())
            .or_default();
        while history.front().is_some_and(|at| {
            now_ms.saturating_sub(*at) > 600 * 1000
        }) {
            history.pop_front();
        }
        let wait_secs = match history.len() {
            0 => 5,
            1 => 15,
            2 => 30,
            _ => 60,
        };
        history.push_back(now_ms);
        self.endpoint_cooldown_until_ms.insert(
            label.to_string(),
            now_ms.saturating_add(wait_secs * 1000));
        Some(format!(
            "rate restriction label={label} wait_secs={wait_secs} source=endpoint-backoff"))
    }

    /// Relaxing spends another search. Allowed only with no
    /// restriction and more than the reserved last hit left.
    pub fn relax_allowed(&self, now_ms: u64) -> bool {
        self.cooldown_remaining_secs(now_ms) == 0
            && self.min_remaining(now_ms).is_none_or(|r| r > 1)
    }
}

static BUDGET: Mutex<Option<RateBudget>> = Mutex::new(None);
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64).unwrap_or(0)
}
fn budget() -> std::sync::MutexGuard<'static, Option<RateBudget>> {
    BUDGET.lock().unwrap_or_else(|e| e.into_inner())
}
fn with_budget<R>(f: impl FnOnce(&mut RateBudget) -> R) -> R {
    let mut guard = budget();
    f(guard.get_or_insert_with(RateBudget::default))
}

/// Seconds until the next search is allowed, for the UI countdown.
/// 0 means searches may go now.
pub fn cooldown_remaining_secs() -> u64 {
    with_budget(|b| b.cooldown_remaining_secs(now_ms()))
}
pub fn cooldown_until_ms() -> u64 {
    with_budget(|b| b.cooldown_until_ms)
}
pub fn restore_persisted() {}
pub fn relax_allowed() -> bool {
    with_budget(|b| b.relax_allowed(now_ms()))
}

/// Reserve a hit for one request. Pace means sleep outside every
/// queue and ask again, Blocked means send nothing and show wait.
pub fn reserve(kind: RequestKind, label: &str) -> RateDecision {
    with_budget(|b| b.reserve(kind, label, now_ms()))
}
pub fn blocked_remaining_secs(label: &str) -> u64 {
    with_budget(|b| b.blocked_remaining_secs(label, now_ms()))
}
pub fn min_remaining() -> Option<u64> {
    with_budget(|b| b.min_remaining(now_ms()))
}

pub struct RequestPermit {}
pub fn acquire(kind: RequestKind) -> Result<RequestPermit, u64> {
    match reserve(kind, kind.label()) {
        RateDecision::Send { .. } => Ok(RequestPermit {}),
        RateDecision::Pace { wait_ms, .. } => Err(wait_ms.div_ceil(1000)),
        RateDecision::Blocked { wait_secs, .. } => Err(wait_secs),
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

/// Record response headers grouped by policy exactly as GGG
/// sends them: X-Rate-Limit-Ip pairs with X-Rate-Limit-Ip-State,
/// X-Rate-Limit-Account with its state. Flattening every rule
/// and state into two lists mispairs as soon as two policies
/// exist. Returns the effective restriction wait on a 429.
pub fn note_response(status: u16, label: &str,
                     raw_headers: &[(String, String)],
                     retry_after_secs: Option<u64>) -> Option<u64> {
    let now = now_ms();
    let mut policies: HashMap<String, (Vec<RateRule>, Vec<RateState>)> =
        HashMap::new();
    for (name, value) in raw_headers {
        let Some(rest) = name.strip_prefix("x-rate-limit-") else { continue };
        if rest == "policy" || rest == "rules" { continue; }
        if let Some(policy) = rest.strip_suffix("-state") {
            policies.entry(policy.to_string()).or_default().1 =
                parse_rate_states(value);
        } else {
            policies.entry(rest.to_string()).or_default().0 =
                parse_rate_rules(value);
        }
    }
    let log_line = with_budget(|b| {
        for (name, (rules, states)) in policies {
            b.note_policy(&name, rules, states, now);
        }
        b.note_status(status, label, retry_after_secs, now)
    });
    if status == 429 {
        crate::log::log(&format!(
            "trade real GGG 429 label={label} retry_after={retry_after_secs:?} headers={raw_headers:?}"));
    }
    if let Some(line) = &log_line {
        crate::log::log(line);
    }
    if status == 429 {
        let wait = blocked_remaining_secs(label);
        return (wait > 0).then_some(wait);
    }
    None
}

/// Real GGG restriction end, unix ms. 0 = no restriction.
pub fn note_real_429(retry_after_secs: Option<u64>, now_ms: u64) {
    if let Some(secs) = retry_after_secs.filter(|s| *s > 0) {
        with_budget(|b| {
            b.cooldown_until_ms = b.cooldown_until_ms.max(
                now_ms.saturating_add(secs.saturating_mul(1000)));
        });
    }
}
/// Seconds of real GGG restriction left at `now_ms`, ceiling
/// so the UI never promises a retry inside the restriction.
pub fn real_429_remaining_secs_at(until_ms: u64, now_ms: u64) -> u64 {
    until_ms.saturating_sub(now_ms).div_ceil(1000)
}
pub fn real_429_remaining_secs() -> u64 {
    cooldown_remaining_secs()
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
    #[test] fn ample_budget_never_paces() {
        let mut b = RateBudget::default();
        b.note_headers(&parse_rate_rules("5:10:60,15:60:300"),
            &parse_rate_states("1:10:0,3:60:0"), None, 200, 100_000);
        for kind in [RequestKind::Search, RequestKind::Fetch,
                     RequestKind::Exchange, RequestKind::FetchExtra,
                     RequestKind::Data, RequestKind::Background] {
            assert!(matches!(b.decision(kind, kind.label(), 100_050),
                RateDecision::Send { .. }), "{kind:?}");
        }
        assert_eq!(b.min_remaining(100_050), Some(4));
    }
    #[test] fn last_hit_reserved_for_search() {
        let mut b = RateBudget::default();
        // One hit left in the tight rule.
        b.note_headers(&parse_rate_rules("5:10:60"),
            &parse_rate_states("4:10:0"), None, 200, 100_000);
        assert!(matches!(b.decision(RequestKind::Search, "search", 100_000),
            RateDecision::Send { remaining: Some(1) }));
        assert!(matches!(b.decision(RequestKind::Fetch, "fetch", 100_000),
            RateDecision::Send { .. }));
        assert!(matches!(b.decision(RequestKind::Exchange, "exchange", 100_000),
            RateDecision::Send { .. }));
        for kind in [RequestKind::FetchExtra, RequestKind::Data,
                     RequestKind::Background] {
            assert!(!matches!(b.decision(kind, kind.label(), 100_000),
                RateDecision::Send { .. }), "{kind:?} spent the last hit");
        }
        assert!(b.tight);
        assert!(!b.relax_allowed(100_000));
    }
    #[test] fn background_reserves_two_hits() {
        let mut b = RateBudget::default();
        b.note_headers(&parse_rate_rules("5:10:60"),
            &parse_rate_states("3:10:0"), None, 200, 100_000);
        assert!(matches!(b.decision(RequestKind::Data, "data-stats", 100_000),
            RateDecision::Send { remaining: Some(2) }));
        assert!(!matches!(b.decision(
            RequestKind::Background, "data-static", 100_000),
            RateDecision::Send { .. }));
    }
    #[test] fn own_timestamps_reconcile_after_headers() {
        let mut b = RateBudget::default();
        b.note_headers(&parse_rate_rules("5:10:60"),
            &parse_rate_states("2:10:0"), None, 200, 100_000);
        // Two sends after the header observation consume the
        // remaining budget down to the reserved last hit.
        assert!(matches!(b.reserve(RequestKind::Search, "search", 100_100),
            RateDecision::Send { .. }));
        assert!(matches!(b.reserve(RequestKind::Fetch, "fetch", 100_200),
            RateDecision::Send { .. }));
        assert_eq!(b.min_remaining(100_200), Some(1));
        assert!(!matches!(b.decision(RequestKind::Data, "data-stats", 100_200),
            RateDecision::Send { .. }));
        // After the window passes the own hits age out.
        assert_eq!(b.min_remaining(110_300), Some(5));
    }
    #[test] fn pacing_waits_for_oldest_own_hit_to_age_out() {
        let mut b = RateBudget::default();
        for at in [100_000, 101_000, 102_000, 103_000, 104_000] {
            b.note_sent(RequestKind::Search, at);
        }
        b.note_headers(&parse_rate_rules("5:10:60"),
            &parse_rate_states("5:10:0"), None, 200, 104_500);
        // Search cannot spend a sixth hit. Oldest own hit at
        // 100s leaves the 10s window at 110s, wait 5.5s, paced.
        assert_eq!(b.decision(RequestKind::Search, "search", 104_500),
            RateDecision::Pace { wait_ms: 5_500, remaining: Some(0) });
    }
    #[test] fn external_hits_decay_instead_of_pacing_forever() {
        let mut b = RateBudget::default();
        b.note_headers(&parse_rate_rules("5:10:60"),
            &parse_rate_states("5:10:0"), None, 200, 100_000);
        assert!(!matches!(b.decision(RequestKind::Search, "search", 100_000),
            RateDecision::Send { .. }));
        // One slot later the shared-bucket hits have aged
        // enough for the search to spend the freed hit.
        assert!(matches!(b.decision(RequestKind::Search, "search", 102_100),
            RateDecision::Send { remaining: Some(1) }));
        assert_eq!(b.min_remaining(110_000), Some(5));
    }
    #[test] fn active_restriction_blocks_everything() {
        let mut b = RateBudget::default();
        b.note_headers(&parse_rate_rules("5:10:60"),
            &parse_rate_states("5:10:42"), None, 200, 100_000);
        assert_eq!(b.cooldown_remaining_secs(100_000), 42);
        assert_eq!(b.decision(RequestKind::Search, "search", 100_000),
            RateDecision::Blocked { wait_secs: 42, remaining: Some(0) });
        assert_eq!(b.decision(RequestKind::Background, "data-static", 141_000),
            RateDecision::Blocked { wait_secs: 1, remaining: Some(5) });
    }
    #[test] fn retry_after_seconds_and_http_date() {
        assert_eq!(parse_retry_after("90", 1000), Some(90));
        assert_eq!(parse_retry_after("Thu, 24 Dec 2026 16:11:00 GMT", 1798128660 - 300), Some(300));
        assert_eq!(parse_retry_after("junk", 0), None);
    }
    #[test] fn real_429_gate_blocks_only_inside_restriction() {
        assert_eq!(real_429_remaining_secs_at(0, 100_000), 0);
        let until = 100_000 + 60_000;
        assert_eq!(real_429_remaining_secs_at(until, 100_000), 60);
        assert_eq!(real_429_remaining_secs_at(until, 130_500), 30);
        assert_eq!(real_429_remaining_secs_at(until, 160_000), 0);
    }
    #[test] fn bare_429_backs_off_only_that_endpoint() {
        let mut b = RateBudget::default();
        let line = b.note_headers(&[], &[], None, 429, 100_000);
        assert!(line.unwrap().contains("endpoint-backoff"));
        // note_headers uses the default label. The search label
        // path goes through note_status with its own label.
        assert_eq!(b.blocked_remaining_secs("default", 100_000), 5);
        assert_eq!(b.blocked_remaining_secs("fetch", 100_000), 0);
        assert_eq!(b.cooldown_remaining_secs(100_000), 0);
        // Repeat inside ten minutes escalates.
        b.note_status(429, "default", None, 106_000);
        assert_eq!(b.blocked_remaining_secs("default", 106_000), 15);
    }
    #[test] fn policies_pair_by_name_not_position() {
        let mut b = RateBudget::default();
        b.note_policy("ip", parse_rate_rules("5:10:60"),
            parse_rate_states("5:10:0"), 100_000);
        b.note_policy("account", parse_rate_rules("15:60:300"),
            parse_rate_states("2:60:0"), 100_000);
        // IP rule is exhausted even though account is ample.
        assert_eq!(b.min_remaining(100_000), Some(0));
        assert!(!matches!(b.decision(RequestKind::Search, "search", 100_000),
            RateDecision::Send { .. }));
    }
}
