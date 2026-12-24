# Trade rate limit, first request 429 investigation (v0.1.16)

Leonardo: first search of a run 429'd at 16:11 UTC, previous 429
16:06 UTC. Five minutes was not enough, so the restriction was
longer than the 60s we assumed and displayed.

Root causes found in our code:

1. Assumed cooldown: 429 with no parsed Retry-After became a fake
   60s countdown. Retry-After as HTTP date also failed parsing.
   Now: delta-seconds and IMF-fixdate both parse, no header means
   unlock unknown, nothing invented.
2. Header mispairing: all X-Rate-Limit-* rules and states were
   flattened and zipped. With Ip plus Account policies that reads
   the wrong restriction. Now grouped by policy name, raw headers
   logged exact (name: value) on every trade response.
3. Cooldown lived only in memory: restarting cleared it and the
   next first request retried into the restriction. Now persisted
   in settings (trade_cooldown_until_unix), restored before any
   request, UI countdown from the real header.
4. Startup burst: leagues fetched at startup, stats refreshed
   before first search when cache passed 24h. Now lazy: cached
   leagues or fallback at startup, live refresh only in Settings,
   disk stats cache used as-is in the search path.

EE2 comparison (code read 2026-12-24): Electron proxy sends
app.userAgentFallback (browser-like UA) with useSessionCookies,
so a logged-in POESESSID rides along and limits can key on
account. Separate SEARCH/FETCH/EXCHANGE limiters, placeholder
1 per 5s, mirrored from x-rate-limit-rules header names.
We do not spoof a browser UA. Ours is honest:
VaalValue/<version> (+https://github.com/LeonardoCosta2/vaal-value;
price check overlay), no session cookie, so we sit in the IP
bucket, which is stricter and shared. Search spacing raised to
5s to match EE2 placeholder. If the IP restriction is long, the
countdown now shows the real unlock from the header instead of
retrying early and extending it.

## v0.1.39 audit (app unavailable, browser trade works)
Browser check ran logged in as the account from a different IP;
the app sends an honest VaalValue UA with no session cookie from
Leonardo's IP, so GGG keys it on the stricter IP bucket. Bugs
found: fixed 5s retry even when Retry-After was 60/300/600s
(another hit inside the restriction), 403 HTML collapsed into a
generic network error via resp.json(), status/headers logged only
on 429, and one generic "Trade unavailable" UI line for 400/403/
429/network. Fixed: retry only short/unknown restrictions, text
body parsing, status + whitelisted headers logged on every
response, distinct UI messages, serialized trade queue (one
search + fetch 10), Accept-Language en-US. No UA spoof, no cookie.
