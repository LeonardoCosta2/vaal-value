<p align="center"><img src="assets/icon.png" alt="Vaal Value" width="128"></p>

# Vaal Value

Rust native price check overlay for Path of Exile 2. No Electron, no web wrapper.
GUI in egui/eframe, tray icon and global hotkeys in Rust, core logic in `crates/core`.

Icon: Vaal Cultivation Orb, program and tray.

## What it does
- Resident in the tray. Ctrl+D price checks the hovered item (simulates Ctrl+C, reads clipboard), Ctrl+Alt+D pin, Alt+W wiki, Alt+E Expedition Verisium pillar scan (screenshot + Windows OCR of the reward names, live prices, best total highlighted), Shift+Space menu/settings. Defaults match Exiled Exchange 2 plus the pillar scan.
- Parses name, base, rarity, item level, quality, sockets, corrupted and twice corrupted, grants skill with skill icon, modifiers with origin (implicit, prefix, suffix, fractured, desecrated, essence, crafted, corrupted, rune, new unknown kept as raw text). Exact elemental resistances by type, never only the total.
- Live market from the official trade search and fetch endpoints. Per-modifier stat filters mapped from `api/trade2/data/stats` (cached 24h on disk), honoring origin family (fractured, desecrated, rune, implicit), enabled checkbox and Min/Max, exact resistances separate, never pseudo totals. Unmapped new modifiers are reported in the overlay, never silently dropped. Listing age parsed from the indexed timestamp.
- League dropdown from the live official league list, cached in settings with a built-in fallback offline. Divine rate from poe.ninja cached about 31 minutes.
- Real decoded art: Cultivation Orb in header, window and tray, granted skill icon resolved by skill name for any granted skill (verified map, candidate URLs checked live, skill page og:image under /2dart/ only, disk cache with size limit, never a gem image or a wrong icon), Divine/Exalted currency icons, official item image from the trade listing. Lucide eye and arrow drawn as vector paths in egui.
- Chat commands: bind a key to a chat text in Settings, the key sends it in game via clipboard and paste. Nothing sends without your key press.
- Suggested price built to sell: fresh instant buyout only, inflated, duplicate and stale listings removed, in demand and gone weighted, suggested below fair, quick below suggested with a floor, patient above. Sell chance and expected time, never a guaranteed sale.
- API down: trade down shows last known price, poe.ninja down shows old rate, both down one line. Never invents a price.
- Settings: General, Price check, Hotkeys, Market, Chat commands, Updates, About. Custom dropdowns, header without league or Divine rate. Start with Windows is OFF by default and really registers or removes the Windows Run entry when toggled. Only English is offered until UI and parser tests pass in another language.
- Updates from GitHub releases of the configured repo, checked on open, prompt shows version and changelog. Report bug opens a GitHub issue. No server to maintain.

## Build on Windows
Install Rust from https://rustup.rs, then:

```
cargo build --release -p vaal-value
cargo test -p vaal-core
```

Binary: `target/release/vaal-value.exe`.

## Installer
Inno Setup script in `installer/vaal-value.iss`. Build the release binary first, then compile the script with Inno Setup 6. The installer registers in Windows installed apps and Control Panel and uninstalls cleanly. GitHub Actions in `.github/workflows/release.yml` builds the Windows installer on release tags.

## Tomorrow checklist
1. Leonardo creates the GitHub repo.
2. Muse adds it as origin and pushes.
3. Set the repo as `owner/repo` in Settings, Updates, so update check and bug reports work.
4. Tag `v0.1.0` to trigger the Windows installer build, or build locally with the commands above.
5. Leonardo tests on Windows: tray, Ctrl+D over an item in game, settings, Start with Windows on and off.

## Art note
Path of Exile art belongs to Grinding Gear Games. The Cultivation Orb icon is used as the app icon per the product decision. Before any commercial release, replace it with original art in the same shape or get permission.
