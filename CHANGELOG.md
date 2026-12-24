# Changelog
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
