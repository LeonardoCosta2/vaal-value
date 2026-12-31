<p align="center"><img src="assets/readme-banner.svg" alt="Vaal Value, price check for Path of Exile 2" width="900"></p>

# Vaal Value

A native Rust price checker for Path of Exile 2. No Electron, no embedded browser. The app lives in the system tray, works in the background, never shows a taskbar button, and only appears when you call it.

The app font is Alegreya SC, a free small caps font under the OFL, very close to Path of Exile's Fontin SmallCaps. Fontin's redistribution license is not clear enough to embed in the installer, so it does not ship with the app. Numbers use Cinzel SemiBold, also under the OFL, so values line up beside the small caps instead of sitting low like Alegreya SC old style figures. The banner above uses the same embedded Alegreya SC.

## Install

1. Download `VaalValue-Setup-<version>.exe` from the latest GitHub release.
2. Install it normally. Rust is not required.
3. When setup finishes, the app opens in Settings so you can configure it.
4. Pick your league, check the language, and optionally log in to your Path of Exile account under Settings, Market.
5. Click Start using Vaal Value. After that it stays in the tray.

Updating in place keeps your league and settings. Start with Windows is off by default and only turns on if you enable it.

## Hotkeys

Every hotkey only works while Path of Exile 2 is in focus. Outside the game, nothing happens. All hotkeys are editable under Settings, Hotkeys, and chat commands under Settings, Chat commands.

| Hotkey | What it does |
| --- | --- |
| Ctrl+D | Price check the item under your mouse |
| Ctrl+Alt+D | Pin the overlay open |
| Alt+W | Open the item wiki |
| Alt+E | Read the Expedition Verisium pillar and price its rewards |
| Ctrl+E | Mark or unmark the hovered Ritual Favours item as trash |
| Ctrl+Shift+E | Force the Ritual trash marks on or off (manual override) |
| Shift+Space | Open Settings |
| F5 | Return to your hideout, the `/hideout` command |
| Esc | Close the overlay and quick preview |
| Click the tray icon | Native Windows menu with Settings/League and Quit |

Hold Ctrl to keep the overlay on screen: releasing Ctrl closes it, even with the mouse inside it. Keep holding Ctrl for 2 seconds and the overlay pins itself, staying after you release Ctrl; a pinned overlay only closes from the X button or a click outside it. Ctrl+Alt+D pins it too. Clicking outside the native tray menu closes it.

## Price checking an item

1. Hover the item in game.
2. Press Ctrl+D.
3. The overlay opens beside your inventory with the official item image, name, base, Suggested, Quick and Fair prices, modifiers with tier and origin, and live instant buyout listings.
4. Check or uncheck modifiers, adjust Min and Max, then hover Search to search again. You do not need to click, entering the button already searches. Clicking works too.
5. Hover the eye on a listing to open the quick preview comparing your item with that listing: runes, total defence or DPS, tiers on both sides, and roll differences.
6. If the listing is instant buyout from another player, the quick preview shows the seller name with Travel to Hideout aligned to the right, so you can go to the seller's hideout and buy it. Your own listing gets a Yours badge and no travel button.
7. Trade opens the exact search on the official trade site. Wiki and PoEDB open the item pages. Craft of Exile opens the Craft of Exile crafting calculator in PoE2 mode. Why this price explains the suggestion. On the Verisium pillar the bottom buttons are Wiki, PoEDB and Craft of Exile, with no Why this price.

### How search thinks

- Rare and magic items search by category and checked modifiers, never by name. Uniques search by name, base, corrupted state, and rolls.
- An unidentified unique only carries its base type, so the overlay asks which unique it is: every unique on that exact base, from the official trade index, as buttons with the official item art. Pick the art you see in game and it searches that unique still unidentified. Every item with a real market series shows the 7-day price trend graph: uniques, currency and stackables, with small Lucide chevrons-up in green when rising and chevrons-down in red when falling, percent and sparkline. Rare and magic gear has no market series, so no trend is invented there.
- Elemental resistance uses the pseudo total by default. Separate resistances only by turning pseudo off.
- Essence, crafted, fractured, and rune modifiers start unchecked. Recheck them if you want to filter by them. Price holding exceptions, such as flat Mana and chaos resistance on body armour, start checked.
- Grants Skill is optional and starts unchecked. Checking it searches the exact skill and level.
- Body armour, helmets, and boots search total defence: Armour, Evasion, and Energy Shield as the item shows them, including mixed defence.
- Waystones search by exact tier and pseudo stats: pack size, drop chance, rarity, effectiveness, and modifier count. Explicit modifiers stay collapsed and optional.
- Tablets search the exact type, uses remaining, and checked modifiers.
- A wombgift is an item, not currency. It searches exact name and item level.
- Real currency goes through the bulk exchange with live price, bulk, stock, and stack value.
- No automatic relaxation and no showing cheapest. Zero listings means zero, the app never invents a price.

### Base item

Check Base item when you want to price the crafting base, not the rolled item.

- A normal item searches normal bases by base name and item level.
- A magic item searches magic bases with at most 1 checked prefix and 1 checked suffix.
- A rare item with Base item checked looks for normal or magic bases, never rare listings.
- A granted skill only enters the search if you check it, because a base with a skill level can be worth a lot on its own.
- Waystones, tablets, currency, gems, and wombgifts have no Base item option.

### Suggested, Quick, and Fair

Suggested is calculated once from the live comparable sample. Inflated and just-listed isolated bait listings are removed from the math, but a comparable instant buyout listing that has sat unsold for at least a day caps Fair and Suggested below itself, because pricing above a cheaper buyable listing cannot sell while it remains available. Only noncomparable, gone, or non-instant asking listings are exempt from that ceiling. Quick sits below Suggested for a fast sale, Fair is the fair market value. With few comparable listings the suggestion shows with low confidence. With no comparables, no price is invented.

## Using the Verisium pillar

1. Open the Expedition Verisium pillar in game with the choices visible.
2. Press Alt+E.
3. The app captures the game screen, reads the reward names with Windows OCR, and checks live prices on the spot.
4. Every choice shows its icon, quantity, and total value. The best choice is highlighted with a dark-green BEST PICK badge overlapping its card, and every price reads as currency image plus number only.
5. Pick the highlighted reward, or the one your craft needs.

Prices come from the live official exchange first. poe.ninja only steps in when the official exchange finds nothing, and an official offer far outside the poe.ninja price never overrides it, so cheap orbs cannot read as a Divine. This avoids stale prices, such as an alloy showing cheaper than it is in game.

It recognizes Expedition rewards: currency and orbs of every tier, alloys, sagas, crests, starlit ore, fluxes including Thaumaturgic Flux by level, verisium, logbooks, triskelions, runes including Aldur and Warding runes, uncut skill, support, and spirit gems by level, and Kalguuran skills and lineage supports as items, priced by exact name on instant trade listings. A permanent Boon shows as permanent, take it. A row without a price shows price unavailable, never an invented number.

If fewer than 2 choices are recognized, open the pillar fully and press Alt+E again.

## Marking Ritual trash

In the Ritual Favours window most items are trash, and it is easy to price check the same bad item twice. Hover an item you already judged and press Ctrl+E: a big red X is stamped over it, meaning trash, do not check again. Press Ctrl+E on the same item to remove the X. If you defer an item and it comes back in another slot, Ctrl+E on it moves the X to the new slot instead of removing it.

The marks follow the Favours window on their own: they appear when it opens, disappear when you close it, press Esc, offer tribute, or alt-tab away, and come back when you return. Rerolling replaces the board, so a click on the reroll button clears the marks and the new items start clean; buying or deferring an item never clears the rest. Marking an item also turns the marks on at once, and they start hidden every time the app opens. Marks are saved on this PC with your settings and survive restarting the app. Settings, Hotkeys shows how many marks are saved and can clear them all.

Detection is visual: while marks exist, the app samples the game window in memory about twice a second and looks for the panel's gold banner, tribute bar and dark grid, wherever the panel sits. Nothing is written to disk, and no sampling happens with no marks saved. Marks are anchored to the panel itself, so opening or closing your inventory, which shoves the Favours window sideways, carries every X with its item. At unusual resolutions or UI scales detection can miss; Ctrl+Shift+E then forces the marks on or off until the window next opens or closes. It is a fallback, not part of the normal flow.

## Login and market

Settings, Market, Log in to Path of Exile opens the official login window, and Steam works. Your session stays only on your machine, encrypted with Windows DPAPI, and never goes into a log. Logged in, searches use your account bucket and Travel to Hideout works. Log out deletes the session.

If trade goes down, the app shows the last known price with its age and low confidence. If poe.ninja goes down, only the conversion rate is stale. If both are down, Market unavailable. A price is never invented.

The only rate limit is GGG's real one. The app has no wait of its own, no cooldown banner, and no countdown. One search, fetch 10 listings, serialized queue.

## Settings

General, Price check, Hotkeys, Market, Chat commands, Updates, and About. Custom app dropdowns, a draggable window, no vertical scrollbar, the logo in the sidebar, and the version in the footer. Your chosen league is saved and only changes when you change it.

Chat commands: bind a key to a chat text. F5 with `/hideout` comes ready. The key pastes the command and sends it fast, too fast to see the chat open. Nothing sends until you press the key.

## Updates and bugs

The app checks GitHub when it opens, every time Settings opens, every 5 minutes while Settings stays open, and every 6 hours while it sits in the tray, so Settings picks a new version up by itself. Check now always shows its result: checking, up to date, update available, or the exact failure. A private GitHub repository answers 404 without a token, so Settings says new versions cannot be seen until the repository is public. When a new version is out, the overlay and Settings, Updates show what changed with an **Update now** button. One click downloads the installer from the GitHub release, verifies its size and checksum, installs it silently in place, and restarts Vaal Value by itself. Your league, hotkeys and login are kept, because settings live outside the install folder. Windows may ask for administrator approval during the install. Report bug opens a GitHub issue. No server to maintain.

## Building on Windows

Install Rust from https://rustup.rs, then:

```
cargo build --release -p vaal-value
cargo test
```

Binary: `target/release/vaal-value.exe`, installed as `Vaal Value.exe` so Task Manager shows only Vaal Value.

## Installer

The Inno Setup script lives in `installer/vaal-value.iss`. GitHub Actions in `.github/workflows/release.yml` runs tests and builds the Windows installer on release tags, publishing `VaalValue-Setup-<version>.exe`. The installer registers in Installed apps and Control Panel with the Vaal Cultivation Orb icon and uninstalls cleanly.

Old releases can be cleaned up in one run: GitHub, Actions, **Cleanup old releases**, **Run workflow**. It keeps the newest release by default and deletes every older one. Git tags stay unless the delete tags option is checked, and dry run only lists what would be deleted. Pushing a tag named `cleanup-releases-<anything>` runs the same cleanup and the trigger tag deletes itself.

## Art note

Path of Exile art belongs to Grinding Gear Games. The Vaal Cultivation Orb icon is used as the app icon by product decision. Before any commercial release, replace it with original art in the same format or ask for permission.
