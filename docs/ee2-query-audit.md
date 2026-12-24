# EE2 query audit (2026-12-24, Kvan7/Exiled-Exchange-2)
Source read as text: renderer/src/web/price-check/trade/pathofexile-trade.ts
(createTradeRequest, CATEGORY_TO_TRADE_ID), filters/create-item-filters.ts,
filters/create-stat-filters.ts, filters/pseudo/index.ts.

EE2 exact: status securable, sort price asc, stats [{type:and}], rare/magic
relaxed category (accessory.ring) not exact base, unique name+base type,
rarity in type_filters (unique/nonunique), mirrored/sanctified false for
normal/magic/rare, corrupted only excludes twice or clean excludes corrupted,
min = roll -10% (searchStatRange 10), no max for positive rolls,
explicit enabled only tier<=2, desecrated/crafted disabled by default,
fractured/desecrated/crafted searched as explicit equivalent,
fetch ids joined, instant buyout = listing.fee != null.
EE2 pseudo total elemental resistance deliberately NOT used: Leonardo rule
exact Fire/Cold/Lightning/Chaos separate stat ids.

Our bugs found: rarity in misc_filters (ignored, totals thousands),
exact base type narrowing rare search, corrupted=true narrowing,
every mod enabled ANDing Fate Nail to zero then generic pricing.
Fixed v0.1.14. Ghoul Chant/Pain Hold unique name+base already correct,
rarity placement was the defect.
