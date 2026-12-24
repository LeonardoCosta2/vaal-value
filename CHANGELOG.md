# Changelog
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
