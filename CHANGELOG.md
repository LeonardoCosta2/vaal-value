## 0.4.53

- Listing ages floor like EE2, never round (Leonardo 2026-12-25, Woe Beads: EE2 showed 25 Divine há 1h, 65 há 6h, 170 há 4h while ours read 2h, 7h, 5h). The indexed timestamp is UTC and now is unix time, so there was no timezone shift: age_text rounded 1h36m up to 2h. Minutes, hours and days now floor.
- No checkbox starts checked in the overlay (Leonardo 2026-12-25): Ctrl+D opens the item with every modifier, pseudo, waystone and granted-skill checkbox unchecked and the Search button always visible beside Trade, so the user marks what they want and hovers Search to search. Items with checkboxes wait for that hover instead of auto-searching a broad pool; currency and other checkbox-less items still search at once, and the unidentified unique chooser still opens.

## 0.4.52

- Woe Beads amulet search matches EE2 (Leonardo screenshots 2026-12-25: EE2 matched 10, ours 0; PC log query was pseudo resistance>=55, implicit rarity>=17, desecrated body-armour ES>=41, spell skills>=4). The Breach Maximum Quality was unchecked on both sides and was not the cause. EE2 checks the pseudo total increased maximum Energy Shield row (prefix 29% tier 4, min 27) and leaves the conditional desecrated 46% increased Energy Shield from Equipped Body Armour unchecked; ours left the tier 4 prefix unchecked and checked the desecrated roll. Global increased maximum Energy Shield now collapses into the official pseudo.pseudo_increased_energy_shield row like pseudo Mana, conditional from-Equipped mods start unchecked, and the pseudo resistance min keeps the summed tier floors (lightning 37 + cold 25 = 62 total, EE2 min 57, ours 55).

## 0.4.51

- Rune circles inside the item art are small balls now (Leonardo screenshot 2026-12-25: the 24px circles swallowed the whole 48x72 art). Diameter 15px with a thinner ring, rune image fitted inside, click target stays 20px so toggling the filter is still easy. Positions by item type unchanged: staff/wand stack, 6 sockets read 2 columns.

## 0.4.50

- Rune sockets inside the item art (Leonardo approved preview 2026-12-25: Runeseeker's Call with 6 rune slots in 2 columns, staff with 3 stacked; remove the rune circles from the overlay header and position them in the image field by weapon/item type). Tall weapons (wand, sceptre, dagger, staff, bow) stack 1-3 sockets in one vertical column and go 2 columns from 4 up, so a 6-socket Runeseeker reads 2x3; wide gear (body, helmet, gloves, boots, shield, focus, quiver, one-handers) lays 2 side by side and 3 as a triangle. Clicking a rune in the art still toggles its filter, empty sockets are dim circles, and the header labels keep only the editable Sockets number.

## 0.4.49

- Dread Spiral Breach Ring search matches EE2 mins (Leonardo screenshots 2026-12-25: EE2 matched 114, ours 42). The Breach Ring +20 Maximum Quality base implicit now searches as an implicit at exact min 20, never as Essence/crafted at min 18. EE2 90% mins floor instead of round: pseudo total elemental resistance 25 -> 22, evasion 101 -> 90, leech 6.87 -> 6.1, while tier floors keep cold 31 -> 29 and cast 20 -> 19, and skill levels stay exact.

## 0.4.48

- Unidentified search now matches EE2 exactly: rarity nonunique and unidentified tier as a minimum only. Crescent Dagger tier 2 goes from 2 matched to EE2's 8.

## 0.4.47

- Unidentified filter restored, Crescent Dagger fixed (Leonardo 2026-12-25: our filter was right, in EE2 you mark the Unidentified label and the price matched ours, except Crescent Dagger brought listings there and 0 here; remove the loosened filter from v0.4.45/v0.4.46). Unidentified non-unique again searches exact base, exact rarity, identified=false, exact unidentified tier, item level and the checked known implicit or skill, with the plain Ruby jewel category shape from v0.4.42. The one dagger fix kept: the Sockets chip is information by default and never a search filter, only a typed number filters. Live official trade proof: Crescent Dagger tier 2 full query with total_augment_sockets>=1 matched 0, without the socket filter it matched listings. Spirit and property tags compact in the header from v0.4.45 stay.

## 0.4.46

- Unidentified gear searches like Exiled Exchange: exact base type, item level chip, checked known implicit or skill, no identified or tier filter, no base defence or socket filter. Vile Robe and Crescent Dagger no longer starve to 4 or 0 matched.

## 0.4.45
- Unidentified search like EE2 (Leonardo screenshots 2026-12-25: Ruby jewel EE2 matched 10000+ with old 1 Exalted listings while ours matched 9997 fresh ones, and Rattling Sceptre tier 2 EE2 matched 5687 with Level 19 Skeletal Warrior Minion checked while ours matched 1 at 3 Chaos). PC log proof: our sceptre query was exact base + rare + ilvl82 + unidentified_tier 2 + identified=false. Live official trade: category sceptre + skill19 + ilvl82 was 7113, category + tier2 + ilvl82 + identified=false was 17, and total_augment_sockets>=1 cut the skill pool to 2515. Unidentified non-unique now searches the category pool with checked known stats and the ilvl chip when tiered, never exact base, identified=false, unidentified_tier or a default socket filter; plain Ruby jewel has no ilvl floor. The granted skill starts checked on unidentified non-unique items, numeric "Sockets: 1" parses, and unidentified unique keeps identified=false for the chooser.
- Spirit and property tags compact in the header (Leonardo: Spirit tag had an HR over it and ate vertical space). Properties, waystone tier and desecrated/mirrored/sanctified state now pack into the same header label rows as rarity/identified/sockets/runes, same chip design, wrapping whole; the separate props band and its top border are gone, so listings sit higher.

## 0.4.44
- Verisium black screen fixed (Leonardo screenshot 2026-12-25, Alt+E panel all black). PC log proof: 19:48:01Z win32 show rect 1074,0,1674,1432, OCR read the pillar, 6 rewards recognized at 19:48:02Z, no panic, yet nothing painted. Race: the temporary capture hide used the real close path, whose OVERLAY_FORCE_HIDE could land in a UI frame after the Alt+E event set overlay.visible=true; the after-capture show then revealed the HWND while app_surface_visible() stayed false, so update() returned early forever. Capture hide is now SW_HIDE only, never a close, and the expedition worker wakes the UI when intermediate/final rewards and icons land.

## 0.4.40
- Unrevealed desecrated label renamed (Leonardo: the search filter is desecrated=true, so calling it Veiled made no sense). The green header label now reads Desecrated N with the placeholder count, and the lower Desecrated chip no longer duplicates it on the same item.

## 0.4.39
- Veiled search filter corrected (Leonardo screenshot: Ghoul Cry still 0 matched on v0.4.38 against EE2 matched 2). Live official trade proof with the same 5 stats: misc veiled=true matched 0 and pseudo unrevealed matched 0, misc desecrated=true matched exactly the 2 EE2 listings. The unrevealed desecrated placeholder now searches desecrated=true; the green Veiled N label stays.

## 0.4.38
- Unrevealed desecrated modifier like EE2 (Leonardo Ghoul Cry screenshots: he desecrated the staff and did not reveal it; EE2 showed a Veiled: 1 chip, 5 of 6 stats, matched 2, ours showed a checked Desecrated Prefix row with a 1 new modifier banner and matched 5). The veiled placeholder is no longer a modifier row or unmapped stat: it counts into a green Veiled N header label (prefix, suffix and multiple placeholders) and the search sends the official misc veiled=true filter (data/filters Unrevealed), so only unrevealed listings match.

## 0.4.37
- Ghoul Cry search matches EE2 (Leonardo screenshots: EE2 matched 5, ours 61). Reduced Attribute Requirements was unmapped and excluded from the search because the official trade stat is increased Attribute Requirements with a negative roll; it now aliases and searches max -30 at the exact EE2 min 30. Flat maximum Mana always reads as the EE2 pseudo total row, even a single source (255 total, min 249 tier floor; Pain Hold 172 min 154 unchanged). Gain mods floor their 90% min (Gain 42 Mana per enemy killed min 37, not rounded 38).

## 0.4.36
- Search hover freeze after socket edit fixed (Leonardo: app crashed when he edited the socket value and hovered Search). PC log proof: no PANIC, "search triggered by hover" and "re-search after filter edit" at 18:46:37Z, then no live search ever started, and the frozen pinned overlay only hid on click outside at 18:46:43Z while the tray process stayed alive until his Quit at 18:48:49Z. Root cause was a self-deadlock: the temporary state MutexGuard in `if let Some(it) = lock_state(...).item.clone()` lives through the whole if-let body in Rust, and run_research locks the same state again on the same UI thread. The item Arc is now cloned in a scoped statement so the guard drops before re-search, the same temporary-guard shape no longer holds state across Divine/Exalted texture decode, and re-search logs its worker generation after locking so any future stall is provable from the log.

## 0.4.35
- Socket number delete stays empty (explicit Any), no reset or crash on edit.

## 0.4.34
- Magic label blue like the item name (Leonardo screenshot: Hoarder's Sapphire Ring name blue, Magic chip still yellow): the header rarity label now uses the same rarity color as the name, Magic blue, Normal gray, Unique orange, Rare gold.

## 0.4.33
- Socket quantity typing fixed (Leonardo: typing in the Sockets number behaved strangely): clicking the number selects the old value whole and typing a digit replaces it on either cursor side, instead of appending then truncating back to the old digit. Empty stays Any, values clamp to 3 in the display itself, non-digits never dirty the filter, Enter commits and releases focus, and the input keeps a stable id so header label wrapping never drops focus mid-type.
- Search button aligned with Trade (Leonardo screenshot): Search no longer floats in its own band above the listings, it sits in the matched/Instant header row beside Trade on the same baseline, same button colors and height, hover-to-search and click unchanged.
- Header labels wrap: rarity, Identified/Unidentified, Corrupted state, Sockets and rune circles are measured and packed, so anything that does not fit after the sockets wraps whole to the next row instead of clipping at the edge. One row whenever everything fits, as before.

## 0.4.32
- Removed clipped exact-base text beside Pseudo/Base item tabs.
- Item name colors by rarity: Magic blue, Normal gray, Unique orange, Rare gold.

## 0.4.31

- Rune circles beside Sockets (Leonardo approved 2026-12-25): socketed runes show as image circles only, no names, right after the Sockets chip in the header label row, empty sockets as dim circles, and clicking a circle toggles that rune filter so Search appears (hover searches). The old rune image+name row below the Pseudo/Base item tabs and the socket circles overlaid on the item art are gone, so the price list sits higher. The Sockets number sits glued to its label (narrower input, no trailing space) and typing the quantity you want sets the minimum rune-socket search filter, empty means Any. Item art top cut fixed: the 1.3x zoom center-cropped tall art like a staff, now the whole art fits inside the 48x72 area.

## 0.4.30

- Compact header Leonardo approved 2026-12-25: item art area smaller (48x72) with the art zoomed inside it and clipped, name/grants/base/category each on their own line in the wider 270px text column when they fit (long name still wraps whole in its column), and Suggested in one fixed 118px slot beside it with a bigger 28px price and Quick/Fair on one line below, never broken into. Labels all on one full-width row under the header in the existing chip design: rarity, Identified or Unidentified Tier, Corrupted/Not Corrupted, plus Sockets with an editable number like EE2 (click the number and type the minimum, empty means Any, typing marks the filter dirty so Search appears). The old Sockets min Any/0/1/2/3 selector row and the duplicated Item Level/Quality/Sockets props chips are gone, so listings sit higher. Editing the socket number is exempt from Ctrl-release and mouse-leave hide like Min/Max fields.

## 0.4.29

- Header layout Leonardo approved 2026-12-25: item image smaller (56px box, 84px tall), long item name wraps whole in its own column and never occupies the Suggested price column, Grants Skill/base/category info wraps whole below the name with no truncation, and existing chip-design labels show rarity, Identified or Unidentified Tier, and Corrupted/Not Corrupted. Forgemark is not a label like EE2, it stays mod color/icon, and header labels are never duplicated in the props chips below. Modifier font sizes standardized: one 14px size for mod text and value in overlay and quick view, one 11px secondary size for origin, tier, Min/Max inputs and hints.

## 0.4.28

- Pain Hold ring pricing like EE2 (Leonardo 2026-12-25 screenshots: EE2 matched 1 at 20 Divine with 5 of 9 stats, ours matched 0): pseudo total Elemental Resistance now counts "+12% to all Elemental Resistances" as 12 to each element, so the desecrated all-res suffix joins the single-type roll in one pseudo row (31 + 12x3 = 67) instead of staying a separate checked AND beside pseudo 31. New EE2 pseudo total maximum Mana row: implicit +23 and prefix +149 flat Mana collapse to 172 total, min 154, components hidden while pseudo is on, single flat Mana keeps its exact row. Rarity is a checked core roll on rings/amulets/belts like EE2 (18% rarity min 16), still weak-off on armour. Query is now the EE2 5-stat shape: pseudo resistance, pseudo Mana, chaos damage, rarity, cast speed.

## 0.4.27

- Forgemark vs Bloodmark distinction proof from Leonardo PC log 2026-12-25: his main weapon Ghoul Chant has one Forgemark result, but the clipboard lines are only "{ Fractured Suffix Modifier \"of Vanquishing\" (Tier: 4) — Life }" and "Fractured Item", identical to a Fracturing Orb mod, so a single plain fractured mod no longer claims Fracturing Orb and reads generic Fractured in overlay, quick view and listings without trade flag proof. Other items showed Forgemark because multiple fractured mods can only come from one reforge batch. Definite sources still distinguish: placeholder Forgemark/Bloodmarked by X, reforge spellings and state lines, multiple fractured mods as Forgemark, "of Blood" and Bloodmarked hash as Bloodmark, +20 Maximum Quality as Breach, and trade flags.forgemarked on listings. Victory Tether mixed case fixed: its "of Blood" fractured suffix is a Grants Skill line that was consumed as metadata, losing Bloodmark; grants_skill_origin now preserves it, so the belt reads Bloodmark + Forgemark.

## 0.4.26

- Verisium reward currency images all correct (Leonardo screenshot: Masterwork Rune, Perfect Orb of Augmentation, Perfect Orb of Transmutation): reward art now resolves from the official trade static index by exact id first, so Perfect/Greater/base tiers each get their own entry, then by exact display name, because pillar reward ids are name slugs while official ids for base currency differ (regal-orb vs regal, orb-of-augmentation vs aug, orb-of-alchemy vs alch) and slug-only lookup missed that art entirely. The static index fetch is single-flight: every reward icon thread used to fetch data/static at once through the trade queue, so icons arrived late or never; now one fetch serves all waiters. Socketable page art is only the fallback when static has no entry (Boons, Expedition Tablet), and the disk icon cache key is versioned so a wrong or generic icon cached by an older build cannot stick.

## 0.4.25

- Fractured mod colors in the overlay (Leonardo 2026-12-25, always yellow): reforge spellings Reforged, Forge-marked, Forgemarked and Blood-marked plus the Forgemarked/Bloodmarked/Reforged item state line now resolve to Forgemark/Bloodmark, and overlay mod text takes the priority origin color even when the mod starts unchecked, so Forgemark and Bloodmark read red and only a plain Fracturing Orb mod stays yellow. Quick view ours side uses the same priority instead of last origin winning.

## 0.4.24

- Verisium reward card exact one-row height, quick view mod name one line never wraps.

## 0.4.23

- Overlay item name never truncates: it wraps whole and the item band grows by the measured name height.
- Quick view modifier rows get full wrapped height (19px per line), diff suffix included in the estimate, so wrapped mods and their tier chip are never clipped.

## 0.4.22

- Tray Settings still dead after v0.4.21, root cause from Leonardo PC log 2026-12-25 17:31:46Z: Settings chosen in the native tray menu, then nothing for 31 seconds until he clicked again and quit. The v0.4.21 wake only queued ViewportCommand::Visible(true) through the egui Context from the input thread, but eframe applies viewport commands inside a frame and an invisible viewport never runs a frame, so the command and the TraySettings event sat queued forever. Ctrl+D always worked because the check thread ShowWindows the HWND directly. Tray Settings and Shift+Space now wake the same way, off-screen at x=-10000 with SWP_SHOWWINDOW|SWP_NOACTIVATE so winit/eframe frames run again without flashing the stale last-search framebuffer on any monitor; the UI clears, renders Settings hidden, then reveals at the real rect. Wake is a no-op when the window is already visible.

## 0.4.21

- Tray Settings opens again and Ctrl+D never asks for a second press (Leonardo 2026-12-25): v0.4.20 Visible(false) on hide stopped eframe update() entirely, so TraySettings sat queued and the pending Settings reveal frame never ran. Tray/menu now wake viewport visibility before the UI event, Settings renders in that same update while the HWND stays Win32-hidden until reveal, and one wake batch coalesces events so a stale queued Settings open is dropped when a fresh Ctrl+D or Alt+E is in the same batch instead of clearing its in-flight check.

## 0.4.20

- CPU closed fix: sync eframe/winit visibility with Win32 hide/show so hidden GL surface stops presenting at 10% CPU.

## 0.4.19
- Space bar felt held/delayed in game (Leonardo 2026-12-25): plain Space was never swallowed (only Shift+Space matches the menu, now unit tested with Ctrl/Alt variants too), but the input thread pumped messages with PeekMessage plus sleep(50ms), and WH_KEYBOARD_LL is delivered through that thread queue, so every key, dodge roll included, could wait up to 50ms before the hook saw it. The pump is now a blocking GetMessage loop that wakes instantly on key/tray messages and costs zero CPU idle; tray events drain after each dispatched batch. Plain Space without Shift also takes a lock-free fast path straight to CallNextHookEx (disabled automatically if a custom binding claims Space without Shift), and repeat tracking moved from a mutex HashSet to two atomic words so no keyup in game locks hook state.

## 0.4.18
- Scroll still under 60fps (Leonardo 2026-12-25): the per-frame UI snapshot deep-cloned the item, all listings, leagues and expedition, and the modifiers panel deep-cloned the whole item again every frame, so each scroll frame paid full string allocation before rendering. State item/listings/leagues/expedition are now Arc pointer clones in the snapshot, the editable item copy is cached across frames keyed by the state Arc and only re-cloned on a real edit, and the price list is virtualized with show_rows at the exact 32px row height so off-screen listings never lay out. Idle pacing from v0.4.16 is unchanged, scroll input is never paced.

## 0.4.17
- Settings no longer flashes the last item search: the previous query is cleared on hide and before Settings opens, the input thread never reveals the shared window early, and Settings renders one hidden frame before the window is shown.

## 0.4.16

- Scroll lag and idle CPU, measured on Leonardo PC log (2026-12-25): overlay repainted 9-13fps with frame_ms near 1000 per second while scrolling felt like 10fps and idle CPU sat near 10%. Root cause found in the log and code: frame pacing slept a flat 80ms for any input, capping scroll at about 12fps and queueing wheel events behind the sleep, and the frame timer included that sleep so frame_ms masked real update cost. Pacing is now by input kind: scroll, drag, keys and Ctrl transitions are never paced (vsync bounds them), pointer movement caps at 16ms, and only input-less wakes cap at 250ms so an idle overlay cannot redraw itself into a full core. The frame timer starts after pacing, so logged frame_ms is real update cost. Hover tooltips on the close button were removed because egui schedules repaint timers for the tooltip delay, waking an idle overlay (log causes at egui response.rs).

## 0.4.15

- Hold Ctrl for 2 seconds to pin the overlay (Leonardo 2026-12-25): releasing Ctrl before 2 seconds still closes the overlay as in v0.4.14, but reaching 2 seconds while holding pins it, so releasing Ctrl keeps it on screen. A pinned overlay then only closes from the X button or a click outside it (clicking the quick view compare panel does not count as outside); focus loss, Escape and mouse-leave no longer close it. Closing by X or click outside clears the pin, so the next showing starts unpinned. The pin threshold schedules exactly one wake instead of repaint polling, and click-outside runs on the existing background watcher thread, so idle CPU stays near zero. Ctrl+Alt+D pin keeps working and follows the same X or click-outside exit.

## 0.4.14

- Hold Ctrl to keep the overlay, release closes it (Leonardo 2026-12-25, easier than mouse-leave guessing): a Ctrl hold observed while the overlay is up arms release-to-close, so Ctrl+D stays while Ctrl is held and goes away the moment it is released, mouse inside or not. Pin with Ctrl+Alt+D is the exception and stays after release; unpinning while holding Ctrl re-arms, so the next release closes again. Settings, the ready toast and the Open in Trade hold survive a release, and an Alt+E pillar opened without Ctrl is not closed by a Ctrl that was never held. The keyboard hook wakes the UI on Ctrl down/up and that frame skips frame pacing, so arming and closing feel immediate with no repaint polling and no hidden-window wake.

## 0.4.13

- Fractured source identification (Leonardo): every fractured modifier now names its source, Fracturing Orb yellow, Breach for the +20% Maximum Quality Essence of the Breach fractured mod, and Forgemark/Bloodmark red. Clipboard placeholders reading Forgemark or Bloodmarked by Komaki/Eldra/Rithva/Sevira classify directly, a Bloodforged result is caught by its exclusive "of Blood" affix, and multiple fractured modifiers classify as one Forgemark reforge batch since Fracturing Orb and Breach each fracture only one mod and block the others. Trade listings use the official fetch flags (forgemark/forgemarked), Bloodmarked hash options and affix, so quick view shows the same source and color. The overlay chip names the source instead of plain Fractured.

## 0.4.12

- Quick view long names truncate on one line inside the card after the width reduction: item name, base, Grants Skill, total line, rune names and seller never wrap or shift the layout.

## 0.4.11

- CPU still ~10% idle (Leonardo, v0.4.10): inspected the log on his PC. After the v0.4.10 startup the toast repainted 11fps with causes at the mouse-leave/toast poll lines, and the overlay only repainted from those polls plus hover. Root cause: the UI itself repainted the full overlay just to poll the cursor. Mouse-leave now runs on a background Win32 watcher thread polling GetCursorPos every 100ms; it wakes the UI once only when it actually hides. Ctrl-held no longer schedules repaint polls either (the hook wakes on Ctrl down/up). Idle overlay now schedules zero periodic repaints. Frame cost is logged as frame_ms beside fps so the next reading is measured.
- First Ctrl+D weird drawings (Leonardo): the first frame now reads a clean Waiting for trade response... state, both before the item parses and beside the item while the search is in flight, instead of partial checking drawings.

## 0.4.10

- Narrower surfaces (Leonardo: overlay, currency, quick view and Verisium still too wide): overlay/currency/Verisium logical width 520 to 480, quick view compare width 604 to 560, grids re-solved at the new design width.
- CPU still ~10% (checked the log on Leonardo PC): overlay visible repainted 18-22fps, causes mouse-leave poll plus egui hover responses, each full redraw ~43ms saturating a core. Frame pacing tightened to 80ms with real input and 250ms without, mouse-leave poll inside the overlay slowed to 500ms (100ms only in the short outside grace before hiding). Hover, scroll and Search-by-hover stay responsive, idle redraws drop.
- Native tray menu hover: embedded Common Controls 6 visual-styles manifest, so Settings/League and Quit get the Windows themed light-gray hover highlight like Exiled Exchange instead of the classic unthemed menu.

## 0.4.9

- Native Windows tray menu (Leonardo screenshot): right click first showed a zoomed Vaal Value/Settings fragment, then our custom popup, because that popup reused and resized the shared overlay/settings window. Tray clicks now open the real Windows context menu via TrackPopupMenuEx, with only Settings/League, a separator and Quit, like Exiled Exchange. The shared egui window is never shown or resized for the menu, so there is no zoom fragment. The chosen command returns synchronously, with a dedicated offscreen owner window so click-outside dismisses it, and double-click events queued while the modal menu was up cannot reopen it.

## 0.4.8

- CPU while closed (Leonardo: 0% with overlay open, back to 12% after closing, RAM stable ~59 MB): the hidden tray window kept painting the full overlay on every wake. Now when no surface is up (overlay, settings, tray menu, toast, toast pending) update() only drains hotkey/tray events and returns, no rendering, no texture work, no mouse/checking/skill repaint polls, and Ctrl presses in game no longer wake the hidden window. Quick view design unchanged, Leonardo prefers the current one.

## 0.4.2

- Verisium redesign (Leonardo approved): official Expedition/Verisium art embedded beside the centered Verisium Pillar title, reward cards with 30px item art, best card in deep blue-green with a dark-green BEST PICK pill and white text overlapping its top edge, and every price as currency image plus number only, image and number center-aligned on the same height so the text never falls below the image. No currency name is written next to Verisium prices.

## 0.4.1

- Currency page redesign (Leonardo approved): official item image centered in its own card, full untruncated name, Currency/category line, big central price with currency image, chevron/percent/Volume line, You have/Stack totals with currency name, Best/Bulk/Stock cards where Best is the modal offer cluster never one isolated bait row, then clean Price/Bulk/Stock/Listed offers. Generic truncated item header and weak left-aligned currency table page are gone for currency/stackables.

## 0.4.0

- Currency volume per hour (Leonardo approved design): currency and stackables show Lucide chevrons-up green when rising or chevrons-down red when falling, the 7-day percent, a little space, then Volume X / hour in the same color, replacing the sparkline on that line. Volume is items traded per hour from the poe.ninja exchange overview (volumePrimaryValue divided by primaryValue), cached with the trend and never invented when the line has no volume. Uniques keep chevron, percent and the simple graph.

## 0.3.5

- Segmented Pseudo/Base item tabs (Leonardo chose segmented over folder and underline): one dark track with equal Pseudo and Base item segments, selected segment soft gold with dark text, hover and pointer cursor on the unselected segment. Search behavior unchanged from 0.3.4.

## 0.3.4

- Pseudo/Base item tabs like EE2 (Leonardo Sapphire Ring): tabs replace the Base item checkbox, Pseudo default. Entering Base item on a magic item checks implicit and its prefix/suffix, searching exact Sapphire Ring, magic rarity, cold implicit, rarity prefix and Empty Suffix instead of 10000 generic listings.

## 0.3.1

- Obsidian Dagger image (Leonardo still blank): embedded official base art is now final and never overwritten by a listing icon or fallback fetch, and instant_item_icon itself resolves the embedded base art with a regression test.
- Unique chooser hover (Leonardo): candidate names are painted directly instead of a child Label that stole hover, so the card hover border and pointer cursor stay over the whole button including the name.
- Trend graph (Leonardo): order is chevron, number %, then graph, explicit left-to-right instead of the right-aligned cell reversing it. Graph is now a filled area with baseline and endpoint dot. Trend shows for every item with a real market series, uniques and currency/stackables; rare/magic gear has no series and none is invented.

## 0.2.7

- Task Manager shows only Vaal Value (Leonardo): the exe is now Vaal Value.exe and its FileDescription, ProductName, InternalName and OriginalFilename are exactly Vaal Value, instead of vaal-value with a long description. Installer shortcuts, launch and the update helper use the new name and the old vaal-value.exe is deleted on upgrade.
- Item image instant (Leonardo Obsidian Dagger blank box): Obsidian Dagger official art is embedded, the bounded disk icon cache warms into memory at startup so the first Ctrl+D after launch paints cached art immediately, and the poe2db/metabot art fallback races both pages in parallel instead of serial page+image fetches that took over a second after the price landed.

## 0.2.6

- Tray click only opens Settings/Quit (Leonardo): left click no longer opens the overlay window. Any tray click, left, right or double, opens only the quick menu with Settings and Quit; the overlay stays on Ctrl+D inside PoE2. Double-click second event is deduped so it cannot re-show the menu.

## 0.2.5

- Alt+E capture affinity reverted (Leonardo: Alt+E stopped opening, only tray left click opened). WDA_EXCLUDEFROMCAPTURE reported success while the overlay was hidden, so the after-capture show was skipped. Restored the working hide, settle, capture, always show scan from v0.2.3. Spam coalescing, previous rewards staying on screen, early poe.ninja paint and the faster one-POST query stay.

## 0.2.4

- Alt+E spam coalesces into one Verisium scan (Leonardo: spamming fell back to poe.ninja, and once the panel opened checking, closed itself and reopened with the poe.ninja price). Extra presses while a scan runs now join that scan and touch nothing: no concurrent scan blanking rewards, no hide/show capture flicker, no doubled exchange POSTs into a 429. Previous rewards stay on screen while re-scanning, poe.ninja-priced rows paint as soon as OCR matches and the official exchange updates them in place, and capture excludes our window via WDA_EXCLUDEFROMCAPTURE instead of hiding it, falling back to hide/show only if Windows refuses or the first read finds under two rewards.
- Faster price query: the Divine denomination page is skipped when every pillar row has a sub-Divine reference, one POST instead of two for the common pillar, less latency and less 429 risk. Divine-priced or unknown rows keep both pages, rescue queries unchanged, poe.ninja stays fallback only when the main query cannot price a row.

## 0.2.1

- Windows icon cache busted on update (Leonardo: icon still unfilled after updating): Windows caches shortcut icons by path and the exe path never changes, so Explorer kept serving the old padded icon. The installer now ships the filled icon under a versioned filename, points the Start menu and desktop shortcuts and Control Panel at that new path, deletes old versioned icons, and notifies Explorer with SHChangeNotify after install.
- No header fragment before the ready toast (Leonardo screenshot): the toast landed correctly once PoE2 got focus, but before that the shared window's first frame sat at the bottom-right of the game screen rendering the overlay header while the toast was still pending. Hidden launches now start offscreen on no monitor, the HWND is explicitly hidden in the creation callback, and while the toast waits for PoE2 foreground the window renders blank instead of the overlay. Tray open cancels a pending toast, and a second launch no longer queues one over an already visible overlay.

## 0.2.0

- Ready toast only over the game (Leonardo): launching the app or launching it again no longer shows the toast on whatever monitor has focus. It waits pending and appears bottom center of the monitor Path of Exile 2 is on, only once PoE2 becomes the foreground window. Opening Settings, the tray menu or a price check cancels the pending toast. Toast text no longer wraps or clips, wider exact-fit card with one-line labels.
- Medved's Saga still reading 85 fixed at the root (live check 2026-12-25): the mixed exchange query sorted by raw amount returned a 100-row page with 88 Medved offers, 75 of them 1 Divine, and the real 5-Chaos x20 cluster never entered the page, so stale poe.ninja priced it. Exchange queries now split denominations, Chaos+Exalted in one query and Divine in another, offers merged before cluster picking, in both the Verisium pillar and Ctrl+D currency checks. A 429 stops the second query instead of hammering.
- No gear button in the overlay or Verisium header (Leonardo): Settings stays reachable from the tray menu and Shift+Space, league name gets the freed header width.

## 0.1.99

- Verisium buttons pinned to the bottom like the item overlay (Leonardo screenshot): the body now reserves its full height even with only two rewards, so Wiki, PoEDB and Craft of Exile sit at the bottom instead of floating under the rows.
- No Why this price on the Verisium pillar; Craft of Exile takes its place there, and the item overlay gains Craft of Exile too, Wiki, PoEDB, Craft of Exile, Why this price. The button opens Craft of Exile in PoE2 mode, craftofexile.com/?game=poe2, verified live showing Path of Exile 2, Conquerors of Wraeclast, patch 1.0 data, never PoE1 mode.

## 0.1.96

- App icon fills its slot like Exiled Exchange (Leonardo screenshot): the Vaal Cultivation Orb art is cropped to its real alpha edge with the transparent padding removed, then regenerated at every Windows size (16, 20, 24, 32, 40, 48, 64, 128 and 256) in icon.ico, with small sizes sharpened. The same filled art feeds the exe resource, tray, window, installer setup icon, Control Panel and shortcuts, and shortcuts now point at the exe icon itself so Windows does not keep serving a cached small icon from the old icon.ico path.

## 0.1.95

- Unidentified items search like Exiled Exchange: exact base and rarity, Unidentified tier pinned, item level minimum, sockets and checked implicit, instead of a generic category pool with 10000 listings. The chip reads Unidentified Tier 5 and the tier line is no longer a New modifier.
- Revealed magic base items: Base item searches the exact base with the checked implicit and explicit, and the empty side is a real filter, Empty Prefix when the item only has a suffix, Empty Suffix when it only has a prefix, and no empty filter when both sides are filled.
- Settings opens only on the first launch. After that, launching the app again shows a small Vaal Value is ready and running in background toast without stealing focus, then it settles into the tray. Autostart with --tray stays hidden.

## 0.1.94

- Settings picks up updates by itself (Leonardo): opening Settings re-checks GitHub in the background, and with Settings open it re-checks every 5 minutes, so a new version surfaces in Updates with no Check now click. A check from the last minute is not repeated and a running download is left alone.
- Clean update progress, approved design: gold Update available heading, Version X is ready. Your settings stay., Downloading with the percent in gold on the right, a thin 6px rounded gold bar and the MB count below, replacing the stock progress bar. Font unchanged.
- Listing conversion parentheses get breathing room inside too, reading ( 49  Chaos ), space after the opening parenthesis and before the closing one.
- Quick preview shows the seller name, Seller: account, with Travel to Hideout aligned to the right on the same row. Own listings still get Yours and no travel button.

## 0.1.93

- Unsold cheap comparable listings cap the suggestion (Leonardo correction, Honour Medallion 2026-12-25): live official trade details prove the 5 Chaos 2d, 15 Chaos 4d and 1 Divine 7d rows are Stellar Amulets meeting every checked minimum with equal or better rolls and stronger extra mods, cast speed plus resistance against his unchecked life regen, securable psapi listings with a gold fee. They are buyable and unsold, not bait and not noncomparable, so Suggested 4.2 Divine above them cannot sell. A comparable instant listing listed at least a day ago now caps Fair at its price and Suggested below it, Quick lower still, with the ceiling explained in Why this price and display currency following the ceiling. Just-listed isolated bait still drops, and noncomparable, gone, or non-instant asking listings never cap.

## 0.1.92

- Honour amulet verified live on the official trade (2026-12-25): the exact checked query (implicit attributes >=5, evasion >=39, ES >=71, armour >=27, projectile skills >=2, amulet category, securable) matched exactly the 8 screenshot listings, 5 Chaos 2d, 15 Chaos 4d, 1 Divine 7d, 4 Divine 14h, 5 Divine 5h, 5 Divine 11h, 8 Divine 4h, 30 Divine 1h. The cheap rows are old unsold/bait under the fresh 4/5/5 Divine market and 30 Divine is inflated, so Suggested 4.2 Divine and Fair 5 are correct; Quick now shows its exact decimal instead of rounding 3.8 up to a misleading 4.
- Update check failure is visible, never silent latest: Check now immediately shows Checking GitHub for updates, then the real result. A private repository answers 404 without a token, and Settings now says so plainly, that new versions cannot be seen and the repository must be public for Update now to work, instead of doing nothing. Rate limit and network failures read as their own errors too.
- Listing conversion parentheses are text only: more space after the price, no currency image inside, more space between number and written currency, and the name never ends in Orb, reading (49  Chaos), (128  Exalted) or (812  Divine).
- Listed age gets breathing room before ago, 20h  ago, with the age slot widened so alignment holds.
- Overlay height forced: full game/screen height minus 8 even when the work area is shorter, full work-area height with no PoE anchor yet, and the Win32 show verifies the resulting rect and re-applies it with FRAMECHANGED if winit restored a shorter window, logging the forced rect.

## 0.1.91

- Listing price conversions in parentheses (Leonardo): a Divine listing also reads its Chaos value, a Chaos listing its Exalted value, and a Mirror or Hinekora listing its Divine value, small space after the price, muted icon plus amount plus name for non-Divine, never invented when a rate is unknown.
- Listed age reads 20h ago instead of a bare 20h, in the price list, bulk table and quick preview.
- Status column aligned: the green instant dot (smaller, 6px), in demand and gone labels share one fixed right-aligned slot and the age starts at the same x on every row.
- Overlay near 100% of screen height (4px top and bottom margins, price list uses the height) and moved a little further left, 28px gap to the inventory instead of 12.
- Settings button renamed Close to tray: clicking it hides the app into the background tray instead of going back to the price check overlay.

## 0.1.90

- Self-update from GitHub (Leonardo): when a new release is out, the overlay banner and Settings, Updates show the version, what changed, and an Update now button. One click downloads the VaalValue-Setup installer asset from the GitHub release with progress, verifies exact size and SHA-256 digest when GitHub publishes one, saves settings, then a temp copy of the app waits for it to exit, runs the installer silently in place (/VERYSILENT, same folder) and relaunches Vaal Value by itself. Settings, league, hotkeys and login live in AppData and survive untouched. A failed download or installer leaves the old version running and says why, with Update now ready to retry. Check now runs in the background instead of freezing Settings, and the tray-resident app re-checks GitHub every 6 hours. Only installer assets on github.com release download URLs are ever fetched. README logo now sits only inside the gold VV circle in the banner, the separate icon above it is removed. Windows proof pending: Actions build, then Update now on a real newer release downloading, installing and restarting with settings kept. Note: the GitHub repo is still private, so the unauthenticated release check answers 404 until the repo is public or a token exists.

## 0.1.85

- Expedition pillar rows get left and right panel padding, no longer glued to the overlay edge (Leonardo screenshot).
- Uncut spirit, skill and support gems price by level, on the pillar and on Ctrl+D: poe.ninja UncutGems joins the live types, the OCR level picks the exact variant (uncut-spirit-gem-19) and never counts as quantity, and a copied uncut gem routes through exchange with its Gem Level instead of a level-mixed category search.
- Alloy prices on the pillar: poe.ninja carries no alloy rows, so Cyclonic and Expansive Alloy showed price unavailable. Unpriced non-Boon rewards now fall back to one live official trade-exchange query for all of them at once, third cheapest per-unit offer after bait removal, then Best re-ranks with the alloy included. Some alloys are expensive, so an unpriced alloy can no longer hide the best choice.

## 0.1.84

- Expedition Verisium pillar scan on Alt+E (Leonardo differential): with the pillar choices open in game, Alt+E screenshots the game window before our overlay shows, reads the reward names with the built-in Windows OCR engine, matches them against live poe.ninja rates fetched at press time (Currency, Runes, Expedition and the other stackable types, never the 31 minute cache), and shows the approved preview: Verisium Pillar, Expedition reward live prices, one row per choice with its icon, quantity counted into the total, best total highlighted green with a Best tag, price as currency image plus number. Expensive Aldur runes (Aldur's Legacy and the Kalguuran runes), alloys, fluxes, sagas, crests and every orb tier are recognized by name, with OCR noise tolerated (dropped apostrophe, 0 read for O, a misread letter, a name wrapped across lines) and panel chrome never counted as a reward. Unpriced rows show price unavailable, Boons show permanent, take it, nothing is invented. Isolated from Ctrl+D: a price check clears the pillar view and the pillar scan clears the item view, neither flow touches the other. Hotkey is editable in Settings, Hotkeys, Expedition pillar, and only acts with PoE2 in the foreground like every other hotkey. Windows proof pending: Actions build, then Alt+E on a real pillar recognizing the choices and highlighting the best.

## 0.1.79

- Travel to Hideout hidden on own listings, official HTTP 400 explained.

## 0.1.78
- Waystone compact like the approved faithful preview (Dark Route screenshot: pseudo rows plus 8 explicit mods pushed every price off screen): one chip row (tier, corrupted, revives), EE2 pseudo stats as two-column cards with short labels and Min inputs, explicit mods collapsed behind one "8 modifiers" row that expands into its own capped scroll area. Header, Suggested, price list and bottom bar stay fixed, no scrollbar on the overlay itself, only the expanded mods area and the price list scroll. A new waystone starts collapsed again.
- Readability: letter spacing on overlay text and modifier lines, and the v0.1.77 extra font weight reverted at Leonardo's request, back to Alegreya SC Regular/Bold/ExtraBold.
- Suggested price is currency image plus number only, no written currency name, number sized proportionally to the image.
- Travel to Hideout button in quick preview, only on securable instant-buyout listings carrying a live hideout token, exactly where the trade site shows it. One human click sends one POST to the official whisper endpoint with that token on the logged-in session, no retry, token never logged or serialized, whisper tokens of in-person listings never read. Contested/gone, login expired and rate limit read as their own status beside the button.

## 0.1.77
- Typography one weight step heavier (Leonardo): Alegreya SC has no SemiBold cut, so body text moves Regular 400 to Medium 500, bold role to ExtraBold 800 and extra-bold role to Black 900.

## 0.1.76
- PoE-like small caps typography with Alegreya SC under OFL, since Fontin SmallCaps redistribution licence is unclear. Buttons use EE2-like 4px border radius.

## 0.1.75
- Body armour search aligned to EE (Apocalypse Suit: 3 stats, ES841 min 789, pseudo 48 min 47, chaos 19 min 17, matched 261). Total defence equipment min is now about 6.2% slack instead of 90% (841 to 789, not 756), pseudo total elemental resistance min is total minus one on body/helmet/boots (48 to 47) while jewellery keeps the EE2 90% min (Fate Nail 58 to 52), chaos min 17 already matched. Overlay pseudo row shows the same min the query sends.

## 0.1.74
- Waystone search like EE2 (Dark Route screenshot: EE2 matched 4, our AND of all 8 explicit mods matched 1). Waystones now show the EE2 pseudo rows checked by default with min = value, Monster Pack Size, Waystone Drop Chance, Item Rarity, Monster Rarity, Monster Effectiveness and the pseudo modifier count, searched as official map_filters (map_packsize, map_bonus, map_iir, map_rare_monsters, map_magic_monsters) plus pseudo.pseudo_number_of_affix_mods, exact tier min=max kept. Explicit waystone mods start unchecked, user re-checks any of them. Live official trade proof: the Dark Route query matches exactly 4 instant, same as EE2; corrupted=false zeroed it live, so waystones send no corrupted state.
- Base item row and mode removed for waystones, tablets, currency, gems and wombgifts, where there is no crafting base to find.
- Wombgift like EE2: exact name (Lavish Wombgift) plus item level floor only, live type + ilvl>=79 matched 9584 instant, name= is HTTP 400. No Base item.

## 0.1.73
- Base item corrected (Leonardo screenshot: rare Vile Robe, Base item plus one checked prefix, matched 10000 rare bodies). Base item searches crafting bases, never rare listings: normal target is exact base name + item level only with no stat, socket or defence filters; magic target is exact base + item level + checked mods a magic item can carry, at most one prefix and one suffix plus a checked implicit, granted skill only when the user checks it. A rare item targets magic bases when an explicit affix is checked (the screenshot now searches magic Vile Robe ilvl 79 with the +90 Energy Shield prefix) and normal bases when nothing explicit is checked. Own normal items search normal, own magic items search magic. Overlay label shows the target rarity, normal/magic base, never rare.

## 0.1.72
- Quick view own runes show (Apocalypse Suit screenshot: Sockets: 2 with no runes on our side, listing named 2x Greater Iron Rune). The game copy merges identical runes into one combined effect line, 40% increased Armour, Evasion and Energy Shield, which now identifies family, tier and count as 2x Perfect Iron Rune in the quick view header, overlay socket circles and rune row label with its icon. Exact provenance names still win, unknown effects fall back to their label, duplicates never dedupe away.
- Quick view ilvl removed: base line only on both cards.
- Total info line in both quick view cards, same builder both sides: total Armour / Evasion / Energy Shield with mixed defences all shown (Armour: 400, Evasion: 364, Energy Shield: 90), Runic Ward and Block included, or weapon Total DPS from damage ranges and attack speed with range, APS and crit for martial weapons. Spell weapons (staff, wand, sceptre) never get a DPS line, Spirit shows instead. Listing side parses the same totals from trade properties.
- Base item checkbox in the overlay modifiers panel (Leonardo): mark the item as a base, white with nothing or at most a rare base, and the search narrows to the exact base type at the item rarity with an item level floor and only implicit plus granted-skill level differentials, because rare bases alone can be worth 20 Divine for a skill level on the base. Explicit mods, category and defence totals leave the query; unchecking restores the normal comparable search, Search hover included.

## 0.1.71
- Apocalypse Suit body armour audit (ES841 Q20, hybrid rune 40, fire 27, cold 21, fractured chaos 19, flat ES +90/+25, inc ES 33 + essence 72; app suggested 15 Divine from 7 listings 2,14,15,18,20,20,355). Live official trade: total ES>=757 + pseudo>=43 + chaos>=17 matched 292 instant, cheapest 2,2,2,4,4,4,4,4,4,5 Divine; without chaos 4638 from 4 Chaos, so chaos resistance now starts checked even fractured. Body/helmet/boots search total defence (equipment ar/ev/es, Q20-normalized, min 90% of Q20) and split flat/inc defence components plus the hybrid rune start unchecked, the rune already inside the total. Rechecking components still searches the exact shape. ES chip no longer shows 841 (Q20% 1009) on a Q20 body, and a single combined rune effect gets the full row instead of truncating.

## 0.1.70
- Honour amulet suggestion still 14 Chaos on v0.1.69, real cause from Leonardo's PC log: v0.1.69 was installed and running, but the comparable filter excluded 5 of the 6 photo listings as "quality-boosted roll beyond range" because their rolls beat his tier ranges (better ES/evasion tiers, catalyst quality), leaving only the stale 15 Chaos 4d listing to price it. A roll above the checked item's tier range is comparable market now, the search mins already gate it; only Maximum Quality essence (Breach rings) still excludes. That amulet suggests near the fresh 4 Divine cluster.
- Granted skill option always starts unchecked; checking it searches the exact skill and level.
- Granted skill modifier row: skill icon on the same line as the name, no origin line below, saving a row of height.

## 0.1.69
- Suggested price precision (Honour amulet: listings 5 Chaos 1d, 15 Chaos 4d, 1 Divine 6d, 4 Divine 4h, 5 Divine 55m, 35 Divine 7h suggested 14 Chaos; listings were pulled correctly, only the suggestion was wrong). Fresh listings anchor the market: stale over 3 days drop out when two or more fresh exist, fair value is an age-and-instant weighted median, isolated far-under listings are bait and leave the sample entirely (three fresh listings are enough to judge, repeat while the next cheapest is still isolated), a fresh cluster floors the suggestion at 88% of the cheapest fresh comparable, and display currency follows the fresh anchor listing instead of a stale-currency majority. That amulet now suggests 4.1 Divine, Quick 3.7, Fair 4.5.

## 0.1.68
- Granted skill is an optional search differential: checkbox row in the modifiers panel, checked by default, searching the exact official skill stat with level pinned min=max (belt Level 12 Purity of Ice via skill.purity_of_ice). Unchecking removes it and widens the search; Search appears and hover searches, same as any filter edit.

## 0.1.67
- Quick preview height fits all modifier rows: exact panel height (title, header, groups, every row and gaps) instead of the old estimate that clipped the last mods, viewport size synced when hovering a listing with more rows, top aligned beside the overlay, no vertical scrollbar.
- Quick preview general padding increased to 16 around the whole panel, cards solving exactly inside it with no leftover scrollbar reserve.
- Row separators clipped inside each card, inset by card padding; the old full-width line leaked past the right card edge and across the gap.
- Overlay closing closes the quick preview with it on every path, including Esc from the keyboard hook thread that hides the window without touching UI state.

## 0.1.66
- Search on hover: entering the Search button with the mouse searches at once, no click needed. Fires once on the entering edge, never repeats while hovering, and click still works.

## 0.1.65
- Tray quick menu closes on click outside: focus loss after real focus hides it, and mouse leave is no longer exempt, so Settings/Quit never stays up.
- Pain Lash belt suggested price: catalyst quality alone no longer excludes comparable belt listings (5 matched, all quality, estimate withheld). Maximum quality essence and beyond-range rolls still exclude. Stats cache is v2 and refreshes after 24h, so new league mods like Explicit Resistance Modifier magnitudes map instead of staying New.
- Quick preview raised beside the overlay, top aligned, height fits all modifier rows, no vertical scrollbar.

## 0.1.62
- Suggested price always when comparable listings exist: the fewer-than-4 threshold withheld the recommendation on items with 1 to 3 comparable listings; now they suggest with low confidence. Zero comparable or generic listings still never invent a price.
- Settings drag lag: vsync off so native-drag move events no longer wait for the next refresh, and overlay-only texture byte cloning/locking is skipped while settings is open.
- Sidebar footer is only the version, raised slightly; "Ready in tray" text removed.
- Ctrl hold works entering the overlay immediately after opening: injected keys (our simulated Ctrl+C copy) no longer clear the physical Ctrl state in the hook, and mouse-leave polling runs from the moment the overlay opens.
- F5 hideout chat command actually ships: default F5 = /hideout like Exiled Exchange, added once to existing installs with no chat commands (settings version 4), PoE2 foreground only.

## 0.1.61
- Settings drag: content stays visible while dragging (the v0.1.60 render skip that blanked the window is removed) and native sidebar/header drag stays, no full-rect interact.
- Tray quick menu height is exactly Settings + Quit: 1 border + 8 margin + 34 + 6 gap + 34 + 8 margin + 1 border = 92, trailing space removed, no slack.
- Ctrl held really holds the overlay on mouse leave: fresh GetAsyncKeyState re-checked inside the hide path itself (not only the frame-start snapshot), Ctrl keydown wakes the UI, and mouse-leave polling samples every 60ms while entered. Release resumes normal closing.
- Quick view modifier rows breathe a little more: row padding 10 to 12, shared height formula updated with it.
- Overlay itself has no scrollbar: header, item, modifiers and bottom bar fixed; only the price list scrolls, taking the height left in the body (Why band reserved when open), all fetched listings reachable.

## 0.1.60
- Settings drag without lag: native OS drag from sidebar/header only (no full-rect interact competing with every widget), heavy settings render skipped while the OS moves the window, no repaint storm per moved event.
- Left Ctrl held keeps the overlay open when the mouse leaves it: the keyboard hook tracks Ctrl keydown/keyup state (plus left/right/generic async state), mouse-leave and focus-loss stay exempt until release, release wakes the UI and normal closing resumes.
- Property chips measured and packed into rows first: the last chip that would overflow (Evasion Rating) wraps whole to the next row, never clips at the edge.
- Removed "Live trade exchange price per unit." and "No valid listings. No price invented." status prose.
- Quick view listing price discreet and aligned on the Sockets line, right side; with runes it no longer dangles mispositioned under them, header blank space trimmed.
- Breach caster quality amulet: +3 to Level of all Spell Skills with +20 Maximum Quality essence and Quality (Caster Modifiers) +35% shows, searches and compares as effective +4 like game and trade; already-effective lines never scale twice.
- Tray right-click menu discreet (Settings and Quit only, small) and opens beside the click on the same monitor, clamped inside it, never on the other screen.

## 0.1.56
- Grants Skill icon actually shows in the overlay (Purity of Ice was text only): the skill fetch ran behind the base-art preload in the shared icon thread and, when it landed after the search finished, the idle overlay never repainted to create the texture. Now it fetches first on its own thread, the UI repaints while it is pending, and corrupt/HTML cache entries are validated by image magic, dropped and refetched instead of poisoning the icon forever.

## 0.1.55
- Belt defaults: fractured armour/thorns and flask situational mods start unchecked. Grants Skill wraps full, footer fits 520 without overlap, check glyph smaller inside box, Min/Max narrower. Tray left opens full overlay, right opens full Settings; taskbar foreground never anchors/shrinks window and Settings is not capped to overlay width.

## 0.1.51
- Login window runs in a separate child process (same exe, --poe-login-window) so tao/wry owns a real main thread: side-thread window creation died with os error 0 next to the eframe loop. Child verifies and DPAPI-stores the session itself, prints only the account name back; cookie never crosses processes. Raw tao/wry errors go to the log only, UI shows one clean sentence. Login loop waits instead of Poll-spinning a core.
- Settings dropdowns actually open: egui popup_below_widget only renders while the popup is open in egui memory, and the custom dropdown never toggled it. Click toggles the real popup and repaints at once.
- Settings lag: overlay-only item/listing/socketable texture clones and the checking repaint are skipped while settings is open; duplicate login repaint removed.

## 0.1.50
- Victory Tether belt fixed: rare-base flavour sentence ("It is our hands that join.") never becomes a New modifier, pseudo row shows only Pseudo (never New), situational spell-damage-during-flask and remnants-chance suffixes start unchecked (live audit: full set matched 0, without those two 4 instant listings; pseudo, charm-slot implicit, cast implicit and mana regeneration stay checked).
- Tier label immediately after the end of the modifier text in the overlay too, painted after the last wrapped row like the preview; row height is the real text height, so a wrapped second line never overlaps the origin line below.
- Belt art: poe2db slug is Title_Case_With_Underscores (Invoking_Belt), the hyphen slug 404ed and the item image was missing.

## 0.1.49
- Settings layout fixed: sidebar is a fixed 200px vertical column and content takes the remaining width, both allocated with explicit top_down layouts. The sidebar Frame inherited the horizontal parent layout, so menu items flowed across the top and Welcome content was pushed off screen on first install.
- Preview tier on both items, ours included: small tier label sits right after the end of the modifier text with a 6px gap, never before it and never in a far fixed column. Our tier lookup is markup-insensitive so it no longer disappears.

## 0.1.48
- Approved settings design: dark sidebar with Lucide icons, soft gold active item, custom dropdown with Lucide ChevronDown, Log in with no icon. First install lands on Welcome in settings. tao EventLoopBuilder fix for the Windows build.

## 0.1.47
- Embedded login opens: login thread EventLoop now built with Windows any_thread (tao panicked outside main thread, window never opened). Already logged in session capture unchanged.
- Preview tier smaller (9.5px), aligned right after mod text with 6px gap, and listing tier from trade extended.mods shown beside ours for direct comparison.

## 0.1.46
- Quick view redesigned stronger and clean: title strip with listing price and age, gold rule, wider panel, larger art and name in a fixed text cell, lighter cards, bigger modifier type. Tier chips sit in a reserved fixed column in quick view and in the modifier list, mod text wraps before the tier so T1-T5 never break or clip at the card edge.
- Currency exact per unit: bulk offers keep the listed pay/get ratio (Bulk shows 1/4, never amount/1), offers sort by Divine per unit with isolated bait removed, and poe.ninja types fixed live (omens under Ritual, catalysts under Breach; Omens/Catalysts returned empty). Omen of Dextral Necromancy prices near 0.218 Divine, shown in Exalted, never 1 Divine.
- Header: conversion box background removed, League: label before the league name, logo slightly bigger, overlay slightly narrower (620). The button before close is Settings: real Lucide gear outline in gold, tooltip and click routed past the header drag layer that was swallowing both.

## 0.1.44
- Gloves filter fixed: fractured flat maximum Mana defaults checked (was unchecked, leaving only pseudo+ES, 602 matched and a nonsense 0.7 Suggested). Default set is mana, pseudo total resistance, local flat ES and increased ES; fractured/essence/leech/gain-on-kill/withered stay unchecked. Quick view comparison aligned: rune socket effects never enter modifier rows (socket count and rune names in the header only), no Empty socket row, Withered stays an implicit, both sides share one row-height formula.
- Login window captures an existing session: if it opens already logged in (page still on /login), the POESESSID cookie is polled from the first tick and verified against /api/profile immediately, then the window closes and Settings shows Logged in as the account. No relogin or navigation away from /login needed. A changed cookie at login verifies at once, the same anonymous cookie only re-verifies every 5s so /api/profile is not hammered while logging in.

## 0.1.43
- Settings opens from every entry point: Lucide gear in the overlay header (reserved slot beside the X), clickable footer Shift+Space Menu, tray Settings and Shift+Space all funnel through one logged open/close path with shared state, so the input thread resizes to settings when opening and back to overlay when closing. Back to price check also at the top of Settings.
- Bramble Claw gloves find listings: flat Energy Shield on armour now maps to the trade Local stat (stat_4052037485), not the global ES stat no glove has, same local handling for Armour/Evasion/Accuracy and weapon Attack Speed/Crit/Block. Withered Magnitude implicit, leech and armour gain-on-kill start unchecked; strong set is pseudo total resistance, mana, local flat ES and increased ES, the shape that matched 222 in the official trade.

## 0.1.41
- Login button fix: panic in the login window thread is caught, logged and shown instead of the click looking dead; window forced visible, focused and always on top; disconnected login channel shows an error. Fallback in Settings, Market: Open login in browser (official page, Steam login) plus paste POESESSID, verified against the account profile and stored DPAPI-encrypted locally, never logged.

## 0.1.40
- PoE account login once inside the app (Settings, Market): official login page in an in-app window, Steam login button supported, session verified against the account profile, POESESSID stored locally only and DPAPI-encrypted on Windows, never logged. Trade searches attach the session cookie so GGG uses the account rate-limit bucket instead of the stricter anonymous IP bucket. Status shows the account name, Log out clears the stored session. Honest VaalValue user agent kept, no browser UA spoof.
- Listing table quick-view eye: real Lucide eye path, smaller (13px), with 6px padding around the hit area so it no longer sits glued to the price.

## 0.1.39
- Trade unavailable audit: the browser trade is logged in (account bucket, different IP in the cloud check), the app is anonymous with an honest VaalValue user agent on Leonardo's IP bucket, so a GGG 429 in the app while the browser works is the IP restriction, not the site being down.
- Real 429 retry fixed: a long Retry-After (60/300/600s) is no longer retried into after 5s, which spent another hit inside the restriction. Retry once only when the restriction is <=5s (wait exactly that) or unknown (one brief 5s retry).
- Every trade response logs label, attempt, HTTP status, Retry-After and whitelisted rate headers (never set-cookie). A 403 HTML block page no longer becomes a generic network error.
- UI distinguishes the failure: GGG rate limit with real seconds, 403 blocked, 400 query rejected with the server message, network unreachable. No generic Trade unavailable, last known price line formats correctly.
- Trade requests are serialized in one queue: one search + fetch 10, no parallel checks or data fetches burning the bucket. Accept-Language fixed to en-US, trade Referer sent, no browser UA spoof and no session cookie.

## 0.1.38
- Pseudo total elemental resistance is the default whenever resistance is marked, even a single type on gloves/boots; separate types only with pseudo off.
- Unique flavour text excluded (Windscream, Hands of Wisdom and Action): unique mods are Unique origin, never New, numeric rolls checked, fixed mods unchecked, search by name + base + corrupted state.
- Socket count selector Any/0/1/2/3 on every socketable item, EE2 equipment_filters.rune_sockets min.
- Quick view aligned: Sockets count both sides, one rune row per socket (icon + name on one line), headers truncated, no wrapping under icons.
- Currency/stackables resolve fast: poe.ninja types in parallel with 3s timeouts (Currency, Forgemarks, Runes, Essences, Fragments, Omens, Catalysts), Sanguine Iron exchange id, no blocking static icon fetch, honest unavailable instead of stuck checking, panic recovery clears checking.
- No Vaal Value rate limit, banner, wait or 0:00 message: one search + fetch 10, only a real GGG 429 gets one brief 5s retry.

## 0.1.37
- Staff search fixed: invalid fractured/desecrated misc filters removed (trade HTTP 400), raw JSON errors never shown in the UI.
- Fate Nail ring exactly like EE2: pseudo total elemental resistance 58 min 52 replaces separate cold/lightning, implicit cast min 9 and explicit cast min 19 stay separate, chaos min 35, essence unchecked.
- Currency: Auric Gold prices in Divine (poe.ninja Forgemarks type, bait Exalted/Chaos offers ignored), bulk table aligned Price/Bulk/Stock/Listed with human ages, stack uses full stack size.
- Header conversion: Divine image, 1 = 301, Exalted image, larger icons.

## 0.1.35
- Quick view per listing: hover the Lucide eye on any listing row to compare it beside the overlay, click the eye to pin the panel (click again to close). Both items with image, name, base, item level, sockets with rune images in socket circles and rune names, all modifiers aligned with tier labels glued to your mods, origin colors and images on both sides (Desecrated, Fractured, Essence, Crafted, Rune), green/red roll diffs, listing price with currency image and listed age. No need to open the trade site.

## 0.1.32
- Ghoul Chant staff aligns with EE2: rare weapons search by category (weapon.staff, EE2 matched 19 instant) instead of exact Voltaic Staff type (matched 0), granted skill is display only with no default filter or chip, essence/crafted/fractured/rune start unchecked, desecrated and weapon explicit rolls start checked, EE2 min rounding (5/67/44/28/39). Tier labels and rune image+name kept.

## 0.1.31
- No Vaal Value rate limit: no spacing, cooldown, banner or persisted unlock. One search, fetch 10, real GGG 429 gets one brief 5s retry. Fetched listings always show, comparability filters price only.

## 0.1.30
- Market reality pricing: online sale status like EE2 default, asking-price listings included with instant weighted higher, stale and inflated guards kept. Fate Nail prices in Exalted/Chaos range, never 65 Divine from securable-only Breach rings.

## 0.1.29
- Pricing comparability: listings with Maximum Quality essence or catalyst quality, and quality-boosted rolls beyond the natural range, are excluded when the checked item has no quality. Fate Nail no longer prices from 3 Breach caster rings at 65/100/111 Divine.
- Resistances by exact type are in the default comparable set. Sparse comparable exact sample widens to category similars with the same checked attributes, labelled Similar items. No price from fewer than 4 comparable listings.
- Currency id audit: fetch ids canonicalized (divine/chaos/exalted, aliases divine-orb/chaos-orb), every listing logged with amount, currency and Divine value. 50 Chaos never reads as 50 Divine.
- Eye compare redesign to the approved design: two cards with art box, name/base/ilvl, listing price and status on one line in the card header, aligned rows, tier chips, card spacing.
## 0.1.28
- Eye compare strips [Quality]/[Chaos]/[ItemRarity|...] markup, matches quality-boosted rolls by template, aligned rows.
- Crafted essence guaranteed mods show essence art.
- Currency price from live trade exchange offers primary, poe.ninja fallback, unit/stack, art from exchange/static, no Item Level ?.
## v0.1.23
- Live searching state audit: zero listings is a normal state, never an error. Item art is cached by base (unique by name) and kept while searching and when the icon fallback is unavailable, no empty error box, stale icon writes discarded by generation.
- Fractured mods use the current Fracturing Orb art, verified against official 2D art and embedded. Essence mods show the respective essence: identity inferred from the guaranteed mod text, 25 essence types with distinct embedded official art and label, generic only when unknown.
- Eye compare rebuilt as a simple two-column table: your item left, listing right, full mod text wrapped in its cell, exact alignment, no truncation, tier by exact mod name, diff on the listing side.
- Price precision: sample fetched up to 20 listings in two chunks of 10, Suggested computed once from the full sample and never revised as icons load. Why this price explains valid of fetched and total.
- Range color white-ish, never yellow. Divine value area stays clean.
- Open in Trade holds the overlay pinned until PoE is foreground again, suppressing mouse leave and focus loss, releasing only after foreground left and returned.
- Quality only when the item text carries a real Quality line with its type on jewellery: Fate Nail ring with no caster quality applied shows no quality chip and no quality filter. Typed catalyst quality shows with its type.

## v0.1.22
- Search exactly like Exiled Exchange: one query with the shown default filters, no automatic relaxation, plain total label, long compare mods without truncation.

## v0.1.21
- Expedition Aldur rune icons embedded offline (Betrayal/Breath/Passion/Ire, verified WebP art): "Betrayal of Aldur (rune)" tag stripped from the lookup name, no network on the check path.
- Search speed: adaptive spacing from X-Rate-Limit headers (5 searches/10s), ample budget waits 0ms, near cap at most 2.1s, never the old flat 5s. One pooled HTTP client (no TLS handshake per request), skill/socketable icons load in parallel, price shows before listing icons finish.
- Smarter first query for weak-attribute items: dead mods and tier 4+ dropped, strongest 5 kept, mins eased; at most 2 relax steps (3 strongest, then 2). Total over the GGG cap shows "10000+ listings · showing cheapest 10", fetch only 10.
- Compare panel rebuilt on exact geometry solved from actual available width (scrollbar included): padding+value+name+tier == card width, both cards equal, one shared row-height formula for renderer and viewport, geometry unit tests.
- Timing log per phase: prepare stats/rates, each search attempt, fetch, price_ready, icons_parallel, total.

## v0.1.20
- Mouse leave auto hide like Exiled Exchange: cursor enters the overlay, then leaves, it hides after 350ms grace. Never hides before first entry, Ctrl+D shows it with the mouse on the item outside the overlay. Exemptions hold it open: pinned, settings open, eye compare panel hovered or crossing to it, dragging the header, editing Min/Max. Win32 cursor tracking (GetCursorPos + window rect), log reason "mouse leave".

## v0.1.19
- Mod desecrated e fractured ao mesmo tempo mostra os dois ícones lado a lado, bone e Fracturing Orb, com os dois rótulos nas cores das origens.
- Busca de raro pela base exata, Gold Amulet, nunca categoria nem nome, em todos os níveis de relaxamento.
- Relaxamento respeita o orçamento de rate limit, sem spam de buscas.

## v0.1.18
- Parser: every advanced-description brace header is metadata for the next line, never a modifier row. { Corruption Enhancement } on The Vertex no longer becomes a New modifier (unmapped inflated); { Enhancement }, desecrated/fractured/essence/crafted/rune/augment/unique headers audited the same way.
- Phrases inside the item are not modifiers: flavour quote sections, usage instructions, gem/support descriptions, parenthetical explanations, "Name: value" property lines (Cast Time, Mana Cost, Spirit), requirements, grants and state lines filtered; bare socketable names become disabled provenance rows with their own icon/color. Real no-number mods survive.
- Log lists parsed modifiers with origin and enabled state. Fixtures: The Vertex corrupted, Dire Crown, Ghoul Chant.

## v0.1.17
- Suggested block one baseline grid: Suggested/Quick/Fair/Patient labels, values and sub labels share fixed label/value/sub row heights, alt columns no longer offset 7px below the main block.
- Quick sale anchored under the cheapest valid fresh listing: cheapest 30 with median ~47 no longer gives Quick 39. Invariant quick < suggested < fair < patient enforced in Divine and again in display currency after conversion rounding, Quick never at/above the cheapest anchor. Extreme low outlier treated as likely bait only with an explanation in Why this price, anchored under the next valid listing. Estimate inputs and outputs logged.
- Per-listing arrow link removed; only Open in Trade full search on the PoE site. Eye compare stays.

## v0.1.15
- Rate limit budget like EE2: one global queue for every trade request, 2s minimum between searches (relax levels included), 400ms between other trade calls, Ctrl+D debounced, X-Rate-Limit headers parsed, cooldown from Retry-After or active restriction, nothing sent during cooldown, relax stops when the header budget is tight, fetch only first 10 ids. Stats index in memory, leagues cached 1h, currency rates map cached 31min, data/static once per run.
- Rate limit visible: countdown band under the header with next search time and why, Search button disabled with timer, footer shows the countdown instead of Ready.
- Named socketables get their own icon and color: "Forged by the Betrayal of Aldur" parses to Betrayal of Aldur, verified official chaos conversion rune art, chaos purple text, disk cache, poe2db fallback for other runes/soul cores/idols, never generic rune art for a named socketable.
- "Fractured Item" state line removed from modifiers (chip instead), light margin-bottom between modifier items, range text in a slightly different highlight color while Prefix/Suffix keep their agreed colors.

## v0.1.14
- EE2-equivalent query: category relaxed search, rarity in type_filters, mirrored/sanctified/corrupted EE2 rules, explicit T1/T2 default, desecrated/crafted off by default, exact resistances separate.
- Overlay full screen height: resizable window no longer restores 887px over Win32 rect.
- Origin icons 18px with decode test and load log. Search button under modifiers, re-search logs edited set.

## v0.1.13
- Overlay full PoE height minus margin, fixed beside character inventory.
- Open in Trade via ShellExecute, no cmd window flash.
- Search by contents: rare/magic base + mods, never name; unique name identifies, rolls price it; currency by id. Duplicate stat families merge summed, desecrated/fractured search explicit equivalent, relax drops weakest mods one by one, generic no-stat listings never become suggested price.
- Item images preserve aspect ratio, never stretched.
- Tier labels T1 amber, T2 gold outline, T3 light gray, T4/T5 muted; desecrated bone and fractured orb icons, fractured red.
- Editing checkbox/Min/Max shows Search button with what changed.

## v0.1.12
- Design fidelity rebuild: every margin, padding, gap, line height and font size from the approved pre-settings reference HTML extracted into named constants in crates/core/src/design.rs, mapping table in docs/design-fidelity.md. egui item_spacing zero everywhere in the overlay, explicit space per spec, fixed grids solved at 512 logical (item 64/1fr/auto, price 1fr plus three auto columns, modifiers 18/1fr/52/52, listings 1fr/42/82/18), border-top lines instead of separators, custom 15px check, tier chip padding 4/7, exact switch, chips, panel padding 11/12, footer fixed groups with Ready right on one line.
- Embedded Inter Regular, Bold and ExtraBold (OFL license in assets/fonts) for weights 400, 700 and 800/900, letter-spacing .11em on small labels, explicit line heights. Default fonts feature removed, no default font dependence.
- Eye hover compare panel replaces the tooltip: frameless panel left of the overlay with Your item vs Listing cards, official images both sides, name, base, item level, grants, aligned implicit and explicit modifier rows by normalized template, tier on yours, listing value green when better or equal and red when worse, price and status on one line at the bottom. Listing item data parsed from the trade fetch result (name, typeLine, ilvl, icon, all modifier families, properties, requirements, grants), listing icons fetched and cached by URL with a cap. Hover stays across eye and panel with a short grace, no repaint loop.
- Kept: single column listings below modifiers, X close slot, fixed beside inventory, currency name for non-Divine, checked age.

## v0.1.11
- Unidentified unique weapons (Artillery Bow, Forge Maul) search by base type + rarity unique, never name=base.
- Single column layout: Similar listings below modifiers, fixed header with drawn X always visible at 512 logical width.
- Overlay fixed beside character inventory regardless of cursor.
- Item icon fallback via official trade data/items when search fails, with icon fetch logging.
- Pricing scale fix: cheap Exalted listings suggest near cluster, never 1 Divine / 292 Exalted. Unknown listing currencies kept with name and rated via poe.ninja map. Identified unique search sends name + base type.
- Repaint: egui animations off, single pass, idle repaint capped.

# Changelog
## 0.1.10
- Flicker rendering audit (log proved single show, no show/hide loop): removed dynamic zoom that fought the Win32 rect at DPI 120 (512 logical, zoom 0.85, egui resize to 600, zoom 1.0, loop every frame), removed periodic 400ms repaint wake thread, replaced egui spinner (repaint every frame, forever if item icon failed) with static markers, checking repaint capped at 4fps, visuals set once, texture decode failures cached instead of retrying every frame, stable always-visible scrollbars with fixed panel height, opaque full-rect background fill, transparent framebuffer off, resizable off, vsync on, egui Visible commands no longer fight Win32 show/hide on Windows. Repaint fps logged when above 8 (always in debug).
- Waystone search fixed: type="Waystone" returned HTTP 400 Unknown item base type (Tier 15). Waystones now search by type_filters category map.waystone plus exact map_filters map_tier min=max, no type, kept through relaxation levels. Tier 15/16 fixture tests.
## 0.1.9
- Overlay no longer traps game keyboard: price check/pin show topmost with SW_SHOWNOACTIVATE + SWP_NOACTIVATE, foreground returned to PoE HWND, inventory keys work while overlay visible beside inventory. Clicking overlay controls activates only then; Esc hides via hook, X/pin unchanged. Only tray/settings/menu explicitly activate.
- Exchange parse fixed: live result is object map id->listing with offers (v0.1.8 Greater Regal total=38 listings=0); offers price per unit, seller, indexed, id parsed, fixture test.
- Tray open anchors to cached PoE rect monitor (MonitorFromRect) beside inventory, ignores tray cursor on second monitor, same size cap.
## 0.1.8
- Trade fetch fixed: search POST /api/trade2/search/poe2/{league} (missing /poe2/ made results generic, total=5401 for a unique), fetch GET /api/trade2/fetch/{ids}?query={id}&realm=poe2 in chunks of at most 10 ids (20 ids without realm was HTTP 400 every level in Leonardo's v0.1.7 log). Fetch path and error body snippet logged. Unique search sends name + rarity unique, no base type.
- No relax/retry on HTTP errors: relaxation only when search total is genuinely 0. HTTP 429 stops everything, UI shows rate limit with wait seconds, no further attempts. Typed TradeError, recorded fetch/exchange fixture tests.
- Currency/stackable items (Greater Regal Orb) price through bulk exchange /api/trade2/exchange/poe2/{league} by currency id, per-unit price, never type=Stackable Currency.
- Flicker fixed, single show authority: only input/check/tray thread shows and positions once with final rect; UI sync never re-shows, repositions or resizes (v0.1.7 tray rect 976,172,1576,1047 then UI rect 1798,12,2548,887 same second). Win32 show dedupes identical rect, pre-sizes before show, no repeated SetWindowPos/BringToTop/SetForeground when already visible, show count and reason logged. Tray open anchors to cached PoE rect with same width cap. Left click release right after tray menu (Quit) no longer reopens. Vsync explicit, repaint timer only while checking, focus-loss grace 4s.
## 0.1.7
- Clipboard order fixed: Ctrl+D copies the hovered item while PoE2 is still foreground, with a unique sentinel written first and retries, and only then shows the overlay beside the inventory. Stale clipboard text from a previous copy is rejected, never priced silently. Foreground process logged before and after copy.
- Overlay size capped: width at most 25 percent of the PoE window (640 physical on 2560x1440 at 125 percent, x about 1050 beside inventory, was 900x950 at x=790), height at most 70 percent of PoE height and work area. Physical and logical sizes separated in tests.
- Design fidelity pass against the approved reference: header padding/icon/league size and discreet X, proportional price columns and 1.2fr/0.8fr panels with no fixed-width squeeze, market dots and resistance chips and footer Settings button removed (not in reference), sell chance green, chip radius and switch knob colors matched.
- Zero-listing search relaxation: attempts logged with type, stat ids, mins, HTTP status, total and fetch rows; mins lowered, then strongest 4 mods, then base only. Duplicate stat ids merged (hybrid rolls), plural item class never searched as base type, Marchioness Lunar Amulet fixture test.
## 0.1.6
- Overlay beside the inventory panel (immediately left of the right panel, mirrored right of stash/vendor panel when cursor is there), never top-left. Cursor, PoE rect and chosen rect logged.
- Overlay rebuilt faithfully from the approved reference: header, item band, chips, price band with market range dots, Why this price switch, modifiers and listings two panels, footer. 720px wide, scroll only inside modifier/listing panels.
- Fresh price every Ctrl+D: previous item/price cleared immediately to Checking, always a new live trade search, generation guard discards stale results, checked age shown. Last known only on trade failure, labeled with age. Invalid clipboard rejected as no item under cursor.
- All currencies with official icon; name shown for every currency except Divine. Suggested/Quick/Fair/Patient currency by magnitude (Divine >= 2, else Exalted, tiny Chaos), listings in seller currency exactly. Embedded Divine/Exalted/Chaos/Mirror/Vaal and origin icons offline; other currency icons fetched by id with name fallback, failures logged.
- Waystone Tier parsed and exact map_tier filter in trade search.
- Tray Quit fast exit from input thread under 1 second, settings saved first, no waiting UI/network/search threads.
- Responsive any resolution/aspect/DPI 100-200%, ultrawide, multi-monitor negative coords, windowed/fullscreen: size capped beside inventory and work area, UI zoom scales, scroll inside panels. Pure tests 1280x720 to 3840x2160.
- Icon audit: header orb embedded, item image trade icon with loading placeholder, grants skill by name, currencies embedded/fetched, origin fractured/essence/rune/corrupted embedded, eye/arrow vector drawn, X fixed slot, tray/exe/installer multi-size ICO. Decode/fetch failures logged with name/URL.
## 0.1.5
- Window show/hide at Win32 level. Leonardo's v0.1.4 log proved the keyboard hook, PoE2 foreground gate and tray all work (Ctrl+D allowed, swallowed, action sent; tray clicks open=true), but the hidden egui window never became visible from viewport commands plus request_repaint. The overlay HWND is now captured at startup and the input thread shows it directly with ShowWindow, SetWindowPos topmost and SetForegroundWindow, sets the shared Checking state first and starts the price check itself, without waiting for the hidden UI to wake. Hide uses SW_HIDE. egui viewport commands remain as secondary sync.
- Overlay position anchors inside the PoE2 window rect (+12,+12) clamped to that monitor's work area, correct on multi-monitor setups with negative coordinates (tray rect x=-195 in the log). Absolute 12,12 anchoring is gone.
- Full step logging: HWND capture, dispatch, PoE rect, monitor work area, chosen rect, SetWindowPos/ShowWindow/SetForegroundWindow results with GetLastError, IsWindowVisible and rect after show, clipboard copy attempt and result, parsed item, UI event receipt. Tray Move/Enter/Leave log spam removed, only clicks, double clicks and menu events log.
## 0.1.4
- Hotkeys rebuilt: a dedicated Windows input thread owns a low level keyboard hook (WH_KEYBOARD_LL) and the tray icon, with its own Win32 message pump. RegisterHotKey on the eframe main thread (v0.1.1 to v0.1.3) depended on the winit loop dispatching WM_HOTKEY while the window was hidden and failed outright when another app owned Ctrl+D, so the character moved in game and no overlay opened. The hook sees Ctrl+D inside PoE2 and swallows it so the character does not move; outside PoE2 every press passes through untouched and is logged with the foreground process.
- Tray left click, double click and menu Open/Settings force the window visible, unminimized, always on top and back at the on-screen anchor. Tray menu gains Open log folder.
- Header close button is a fixed visible slot at the top right that league name and Divine rate cannot push off screen; drag never starts from the close button. Esc still hides.
- Settings, Hotkeys gains a self test: hook active or failed, each binding ready or dead, foreground app detected live, last hotkey event with gate decision, log path and Open log folder button.
- Every hotkey event, gate decision, tray event and show/hide is logged to %APPDATA%\VaalValue\logs\vaal-value.log.
## 0.1.3
- Hotkeys are only heard inside Path of Exile 2. Foreground window process and title are checked at press time: Ctrl+D, Alt+W and chat commands act only in the PoE2 client (standalone and Steam executables, PoE1 title rejected), pin and Shift+Space settings also work while Vaal Value itself is foreground, and every press in any other app is ignored completely and logged with the foreground process name. No clipboard copy, no overlay, no chat command outside the game. Settings remain reachable from the tray.
## 0.1.2
- Crash/dead-overlay fix: hotkey and tray events now run on a background pump thread that wakes the UI, so a hidden tray window can never starve Ctrl+D or tray clicks. Tray left click and double click both reopen.
- Focus-loss hide only after the overlay really had focus; if Windows keeps focus on the game the overlay stays up instead of vanishing like a crash.
- Hotkey registration failure (another app owning Ctrl+D) is logged, shown in the overlay, and retried every 5 seconds until it succeeds.
- Panic hook and diagnostic log at %APPDATA%\VaalValue\logs\vaal-value.log, poisoned-lock recovery, catch_unwind around price checks, clipboard retries, single instance, update check moved off the startup thread with a timeout.
## 0.1.1
- Frameless compact overlay anchored left, dark approved palette, own close X. Close/Esc/focus loss hide to tray, tray click reopens, Quit only in tray menu. Tray orb cropped to fill the slot.
- Advanced description parser: brace headers give origin, affix and tier, roll ranges stripped, defences are property chips at Q20, rarity off by default, search minimums at 90% of roll.
- Divine rate from poe.ninja PoE2 economy endpoint (old PoE1 endpoint 404ed). Rate-only outage shows discreetly in the header, no red banner.
- Granted skill icons resolved by name for any skill, cached on disk.

## Unreleased
- Decoded Cultivation Orb tray/window/header textures, item and granted skill and currency textures, Lucide eye/arrow vector icons.
- Hotkeys differentiated: Ctrl+D price check, Ctrl+Alt+D pin toggle, Alt+W wiki, Shift+Space settings, chat command keys send via clipboard paste.
- Trade stat mapping from api/trade2/data/stats with disk cache, Min/Max and enabled wired, exact resistances separate, listing age from indexed timestamp.
- Live league dropdown with cache and fallback. 24 core tests passing.

## 0.1.0
- First Rust native build: egui overlay matching the approved design, tray, global hotkeys, parser, live trade search, suggested price estimator, settings with Start with Windows off by default, GitHub update check, Inno Setup installer and release workflow.
