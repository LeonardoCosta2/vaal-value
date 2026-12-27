# Tablet Delirium fix proposal

Case: Voidtouched Myth, Delirium Tablet ilvl 80, photo 2026-12-27.
Four T1 mods checked, banner 1 new modifier not in search, 0 matched,
no uses remaining row.

## Proven in code

- Ritual tablet path works: parser creates uses row from
  "10 uses remaining" under implicit, entry defaults always check
  uses, strong selection capped at 3 (parser.rs tablet section,
  apply_tablet_entry_defaults, trade test Godless Dictate).
- Delirium mods in photo have no key in tablet_mod_key or are not in
  Delirium strong/weak lists: additional Rare Chests, Delirium
  Encounters more likely, additional Strongbox (key exists, only
  Overseer list uses it). If Monsters increased line is not
  effectiveness, no strong or weak key matches at all.
- Empty chosen set falls back to checking every numeric non-implicit
  mod, with no cap. That is how 4 mods end checked and AND exact
  T1 mins to 0 matched.
- One mod has no stat id in our index, banner New. Unmapped mods do
  not enter query, so New alone does not zero it. The other exact
  mods ANDed together do. EE2 data shows these texts exist with
  trade ids, including a select resolve for Strongbox: Overseer
  Tablet variant vs generic variant. Our index/template matching
  misses at least one wording, likely singular an additional or
  Rare Chests plural.
- Uses row missing means this clipboard shape was not turned into
  modifier row, unlike Ritual fixture. Guia synthesizes uses pseudo
  from implicit text when stats lack it, checked min exact, and
  EE2 never hides uses remaining on tablets. We only create row
  when line parses as modifier containing uses remaining.

Exact clipboard text of this item still needed from log or copy to
prove which uses format Delirium prints. Do not guess it in code
without fixture.

## Fix plan, all tablets

1. Uses always: parse uses from any tablet line shape, implicit
   second line, property label, or plain line. Synthesize pseudo
   row checked, min exact, max empty, always visible. If uses truly
   absent, show no row and do not invent.
2. New mod never checked by default, never in query, banner honest:
   mod not in search, price ignores it. User checking it manually
   still cannot send unknown id. Add missing stat templates from
   official trade stat texts, singular/plural Rare Chest and
   Strongbox, Delirium Encounters, with base-aware select for
   Strongbox variant. Audit all tablet mod texts against index.
3. Selection cap always: strong list max 3, weak only if no strong,
   and empty-list fallback also max 3 by tier then roll, never all
   mods. Add Delirium keys: rare chests, delirium encounters,
   strongbox, monsters increased rarity/effectiveness as proven by
   fixture text.
4. Suggested uses weighting for spent tablet under 10 uses, from
   tablet-uses-compare.md: keep min query, weight listing price by
   item uses over listing uses, label adjusted by uses. Tablet 10
   unchanged.
5. Tests: fixture exact Voidtouched Myth text, every tablet base
   uses row, New mod unchecked, fallback cap 3, query ids mapped,
   matrix 10 per type unchanged elsewhere. Live spaced, stop 429.

Risk: weighting is estimate, label it. Stat template additions must
use official trade texts only, wrong id zeroes search, so fixture
plus live check before release.

## Resultado implementado 2026-12-27

Log do PC provou: uses parseava e entrava na query, linha sumia só na tela porque UI escondia implicit de tablet. Defaults do Voidtouched Myth já marcavam uses, Effectiveness e Delirium Encounters. Zero matched veio de marcação manual dos 4 explícitos, com Rare Chests sem template oficial plural e Strongbox singular mapeando variante poderosa errada para Delirium.

Correções: uses visível e sintetizado em qualquer formato sem inventar ausente, singular 1 use, aliases oficiais plural para singular com min igual contagem, Strongbox genérico fora do Overseer e OR dos dois ids no Overseer singular, Essence, Shrine, Azmeri Spirit e Abyss singular, negate reduced, less e slower com bounds invertidos, mod New nunca marcado nem na query com aviso honesto, teto forte máximo 3 com fallback máximo 3 por tier e roll, tablet Magic e Unique com uses marcado, ponderação Suggested de tablet menor que 10 uses por uses do item dividido por uses do anúncio com selo Adjusted by uses, tablet 10 sem mudança.

Testes 2 por tablet, 8 bases reais: Ritual, Breach, Delirium, Abyss, Expedition, Irradiated, Overseer e Temple. Caso A 10 uses com 4 mods, caso B 5 uses com 3 mods. Guia e Vaal mesma query de núcleo máximo 3 mais uses, EE2 todos os mods exatos mais uses. Ao vivo espaçado até 429: Ritual A 0 e 0, Ritual B 0 e 0, Breach A Guia/Vaal 335 e EE2 0, Breach B 3915 e 0, Delirium A 9224 e 0, Delirium B parou em 429 com retry 599 segundos. Restantes comparados em query e default offline, matched não inventado. Divergência esperada: EE2 estreita com todos os mods, Vaal pondera preço de tablet gasto e desmarca New.
