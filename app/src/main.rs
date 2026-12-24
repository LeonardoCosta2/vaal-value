//! Vaal Value, Rust native price check overlay for Path of Exile 2.
//! GUI: egui/eframe (native, no Electron, no web wrapper). Tray: tray-icon.
//! Global hotkeys: WH_KEYBOARD_LL hook on a dedicated Win32 thread. Clipboard: arboard. Ctrl+C simulation on
//! Windows: enigo. Autostart on Windows: HKCU Run key via winreg.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use std::sync::{Arc, Mutex};
use vaal_core::parser::{clipboard_verdict, is_poe_item_text, parse_item, ClipboardVerdict, Item, Origin};
use vaal_core::pricing::{currency_label, display_price, estimate, format_amount, Estimate, Listing};
use vaal_core::settings::Settings;
use vaal_core::trade::{self, MarketState};
use vaal_core::hotkeys::{self, Action, HotkeyStatus};
use vaal_core::skills;
use vaal_core::update;
use vaal_core::log::log;
use vaal_core::overlay::OverlayState;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Lock that survives a panicked thread: a poisoned mutex must never
/// take the whole overlay down with it (v0.1.1 crash path).
fn lock_state(state: &Arc<Mutex<CheckState>>) -> std::sync::MutexGuard<'_, CheckState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Events from the background pump thread (hotkeys + tray). The pump
/// owns the OS event receivers and wakes the UI via request_repaint,
/// so a hidden window can never starve hotkey/tray handling.
enum AppEvent {
    Action(Action),
    TrayOpen,
    TraySettings,
    TrayLogFolder,
    TrayQuit,
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GOLD: egui::Color32 = egui::Color32::from_rgb(227, 188, 94);
const BG: egui::Color32 = egui::Color32::from_rgb(43, 46, 54);      // #2b2e36 approved
const PANEL: egui::Color32 = egui::Color32::from_rgb(45, 47, 55);   // #2d2f37 approved
const HEADER_BG: egui::Color32 = egui::Color32::from_rgb(51, 53, 62);
const BORDER: egui::Color32 = egui::Color32::from_rgb(85, 81, 69);
const OVERLAY_SIZE: [f32; 2] = [600.0, 700.0];
const SETTINGS_SIZE: [f32; 2] = [760.0, 560.0];
const TEXT: egui::Color32 = egui::Color32::from_rgb(230, 226, 214);
const MUTED: egui::Color32 = egui::Color32::from_rgb(179, 175, 163);
const GREEN: egui::Color32 = egui::Color32::from_rgb(158, 230, 174);

#[derive(Clone, Default)]
struct CheckState {
    item: Option<Item>,
    estimate: Option<Estimate>,
    listings: Vec<Listing>,
    search_id: String,
    market: Option<MarketState>,
    status: String,
    why_open: bool,
    pinned: bool,
    unmapped: Vec<String>,
    item_image: Option<Vec<u8>>,
    skill_image: Option<Vec<u8>>,
    skill_image_for: String,
    divine_image: Option<Vec<u8>>,
    exalted_image: Option<Vec<u8>>,
    leagues: Vec<String>,
    generation: u64,
    checking: bool,
    checked_at_unix: i64,
    last_known: Option<(Estimate, String, i64)>,
    currency_images: std::collections::HashMap<String, Vec<u8>>,
}

struct App {
    settings: Settings,
    state: Arc<Mutex<CheckState>>,
    show_settings: bool,
    settings_tab: String,
    update_release: Option<update::Release>,
    update_slot: Arc<Mutex<Option<update::Release>>>,
    icon: Option<egui::TextureHandle>,
    skill_icon: Option<(String, egui::TextureHandle)>,
    divine_icon: Option<egui::TextureHandle>,
    exalted_icon: Option<egui::TextureHandle>,
    currency_icons: std::collections::HashMap<String, egui::TextureHandle>,
    origin_icons: std::collections::HashMap<String, egui::TextureHandle>,
    item_tex: Option<(usize, egui::TextureHandle)>,
    events: Receiver<AppEvent>,
    overlay: OverlayState,
    quit: bool,
    hotkey_warning: String,
    hotkey_status: Arc<Mutex<HotkeyStatus>>,
    settings_shared: Arc<Mutex<Settings>>,
    visuals_set: bool,
    texture_failures: std::collections::HashSet<String>,
    frame_count: u64,
    frame_window_start_ms: u64,
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Simulate Ctrl+C so the game copies the hovered item, then read clipboard.
fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().and_then(|mut c| c.get_text()).ok()
}
/// Copy hovered item while PoE2 is STILL foreground. v0.1.6 showed
/// the overlay and took foreground first, so simulated Ctrl+C went
/// to our own window and clipboard never changed: both checks priced
/// the stale Marchioness from the previous Exiled Exchange copy.
/// Now: write a unique sentinel, simulate Ctrl+C with retries, and
/// accept only valid item text different from the sentinel. The
/// overlay is shown only after this returns.
fn copy_hovered_item() -> Option<String> {
    #[cfg(windows)]
    {
        let (exe, title, _) = foreground_snapshot();
        log(&format!("clipboard copy start foreground={} ({})",
            exe.as_deref().unwrap_or("?"), title.as_deref().unwrap_or("?")));
    }
    let sentinel = format!("VaalValue-copy-probe-{}", now_ms());
    let wrote = arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(sentinel.clone())).is_ok();
    log(&format!("clipboard sentinel written={wrote}"));
    for attempt in 0..3 {
        #[cfg(windows)]
        {
            use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};
            match Enigo::new(&EnigoSettings::default()) {
                Ok(mut enigo) => {
                    let _ = enigo.key(Key::Control, Direction::Press);
                    let _ = enigo.key(Key::Unicode('c'), Direction::Click);
                    let _ = enigo.key(Key::Control, Direction::Release);
                }
                Err(e) => log(&format!("enigo init failed: {e:?}")),
            }
        }
        for poll in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(if poll == 0 { 70 } else { 50 }));
            if let Some(text) = clipboard_text() {
                match clipboard_verdict(&sentinel, &text) {
                    ClipboardVerdict::Fresh => {
                        #[cfg(windows)]
                        {
                            let (exe, title, _) = foreground_snapshot();
                            log(&format!("clipboard copy ok attempt={attempt} poll={poll} chars={} changed=true foreground={} ({})",
                                text.len(), exe.as_deref().unwrap_or("?"), title.as_deref().unwrap_or("?")));
                        }
                        #[cfg(not(windows))]
                        log(&format!("clipboard copy ok attempt={attempt} chars={} changed=true", text.len()));
                        return Some(text);
                    }
                    ClipboardVerdict::Stale => {
                        log(&format!("clipboard stale text rejected attempt={attempt} chars={} changed=false", text.len()));
                        return None;
                    }
                    ClipboardVerdict::Invalid => {}
                }
            }
        }
        log(&format!("clipboard copy attempt={attempt} changed=false, retrying"));
    }
    #[cfg(windows)]
    {
        let (exe, title, _) = foreground_snapshot();
        log(&format!("clipboard copy failed: no fresh item text, foreground={} ({}), mouse likely off item",
            exe.as_deref().unwrap_or("?"), title.as_deref().unwrap_or("?")));
    }
    None
}

fn begin_fresh_check(state: &Arc<Mutex<CheckState>>) -> u64 {
    let mut s = lock_state(state);
    if let (Some(est), Some(item)) = (&s.estimate, &s.item) {
        if s.checked_at_unix > 0 {
            s.last_known = Some((est.clone(), item.name.clone(), s.checked_at_unix));
        }
    }
    s.generation += 1;
    s.checking = true;
    s.checked_at_unix = 0;
    s.item = None; s.estimate = None; s.listings.clear();
    s.search_id.clear(); s.market = None; s.unmapped.clear();
    s.item_image = None; s.skill_image = None; s.skill_image_for.clear();
    s.status = "Checking...".into();
    s.generation
}
fn is_current(state: &Arc<Mutex<CheckState>>, generation: u64) -> bool {
    lock_state(state).generation == generation
}

fn run_check(state: Arc<Mutex<CheckState>>, settings: Settings) {
    let generation = begin_fresh_check(&state);
    std::thread::spawn(move || {
        let state2 = state.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let copied = copy_hovered_item();
            // Only now take foreground: copy needed PoE2 in front.
            #[cfg(windows)] win32_show("ctrl+d after copy", OVERLAY_SIZE, true);
            let Some(text) = copied else {
                if is_current(&state, generation) {
                    let mut s = lock_state(&state);
                    s.checking = false;
                    s.status = "No item copied. Hover an item in game and press Ctrl+D again.".into();
                }
                return;
            };
            if !is_current(&state, generation) { log("stale check discarded after clipboard"); return; }
            let item = parse_item(&text);
            log(&format!("parsed item: {} ({})", item.name, item.base));
            search_item(state, settings, item, generation);
        }));
        if result.is_err() {
            log("price check thread panicked, recovered");
            lock_state(&state2).status = "Check failed internally, see log. Try Ctrl+D again.".into();
        }
    });
}

/// Search with the current modifier enabled/Min/Max state. Used by Ctrl+D
/// and by the re-search button after editing modifier filters.
fn run_research(state: Arc<Mutex<CheckState>>, settings: Settings, item: Item) {
    let generation = {
        let mut s = lock_state(&state);
        s.generation += 1; s.checking = true; s.checked_at_unix = 0;
        s.estimate = None; s.listings.clear(); s.search_id.clear();
        s.status = "Checking live trade...".into(); s.generation
    };
    std::thread::spawn(move || {
        let state2 = state.clone();
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            search_item(state, settings, item, generation)
        })).is_err() {
            log("re-search thread panicked, recovered");
            lock_state(&state2).status = "Search failed internally, see log.".into();
        }
    });
}

fn search_item(state: Arc<Mutex<CheckState>>, settings: Settings, item: Item, generation: u64) {
        {
            let mut s = lock_state(&state);
            s.status = format!("Checking {} live in {}...", item.name, settings.league);
            s.item = Some(item.clone());
            // Never show the previous item's skill icon on this one.
            s.skill_image = None;
            s.skill_image_for = item.grants_skill.clone().unwrap_or_default();
        }
        // Granted skill icon by name, any skill, cached on disk.
        if let Some(skill) = &item.grants_skill {
            if let Some(bytes) = skills::fetch_skill_icon(skill) {
                let mut s = lock_state(&state);
                if s.skill_image_for == *skill { s.skill_image = Some(bytes); }
            }
        }
        let mut settings = settings;
        let mut ninja_down = false;
        if settings.rate_stale(now_unix()) {
            match trade::fetch_currency_rates(&settings.league) {
                Some((rate, chaos)) => {
                    settings.divine_rate_exalted = rate;
                    settings.chaos_per_divine = chaos;
                    settings.divine_rate_updated_unix = now_unix();
                    let _ = settings.save();
                }
                None => ninja_down = true,
            }
        }
        // Always a new live search. No listing/estimate cache exists.
        log(&format!("live trade search start generation={generation} item={} league={}", item.name, settings.league));
        match trade::search(&settings.league, &item, settings.divine_rate_exalted, settings.chaos_per_divine) {
            Ok(result) if is_current(&state, generation) => {
                let result_relaxed = result.relaxed;
                let est = estimate(&result.listings);
                let mut s = lock_state(&state);
                s.search_id = result.id;
                s.unmapped = result.unmapped;
                let icon_url = result.listings.iter().map(|l| l.icon.clone())
                    .find(|u| !u.is_empty());
                let currencies: Vec<String> = result.listings.iter().map(|l| l.currency.clone()).collect();
                s.listings = result.listings;
                drop(s);
                let mut got_icon = false;
                if let Some(url) = icon_url {
                    log(&format!("item icon from fetch listing url={url}"));
                    if let Some(bytes) = trade::fetch_image_bytes(&url) {
                        lock_state(&state).item_image = Some(bytes); got_icon = true;
                    }
                }
                if !got_icon {
                    if let Some(bytes) = trade::fetch_item_icon_fallback(&item) {
                        lock_state(&state).item_image = Some(bytes);
                    } else { log(&format!("item icon fallback FAILED item={} base={}", item.name, item.base)); }
                }
                // Currency icons for every listing currency, cached in state.
                for cur in currencies {
                    if lock_state(&state).currency_images.contains_key(&cur) { continue; }
                    match trade::fetch_currency_icon(&cur) {
                        Some(bytes) => { lock_state(&state).currency_images.insert(cur, bytes); }
                        None => log(&format!("currency icon fetch failed currency={cur}, showing name text")),
                    }
                }
                let mut s = lock_state(&state);
                if s.generation != generation { return; }
                s.estimate = est;
                s.checking = false;
                s.checked_at_unix = now_unix();
                s.last_known = None;
                s.market = Some(if ninja_down { MarketState::NinjaDown } else { MarketState::Live });
                s.status = if s.estimate.is_some() && result_relaxed > 0 {
                    format!("Live, broader search (level {result_relaxed}): exact filters had no listings.")
                } else if s.estimate.is_some() { "Live".into() }
                    else { "No valid instant buyout listings. No price invented.".into() };
                log(&format!("live trade search done generation={generation} listings={} checked_at={}", s.listings.len(), s.checked_at_unix));
            }
            Ok(_) => { log(&format!("stale live search result discarded generation={generation}")); }
            Err(e) => {
                if !is_current(&state, generation) { return; }
                // Search failed: item image and parsed mods still show.
                if let Some(bytes) = trade::fetch_item_icon_fallback(&item) {
                    lock_state(&state).item_image = Some(bytes);
                }
                let mut s = lock_state(&state);
                s.checking = false;
                s.market = Some(if e.is_rate_limited() { MarketState::RateLimited }
                    else if ninja_down { MarketState::BothDown } else { MarketState::TradeDown });
                if let Some((est, name, at)) = s.last_known.clone() {
                    let age_min = ((now_unix() - at) / 60).max(0);
                    s.estimate = Some(est);
                    s.status = if e.is_rate_limited() {
                        format!("Trade rate limit. Wait {}s, then Ctrl+D again. Last known price for {name}, checked {age_min}m ago. Not live.", e.retry_after_secs())
                    } else {
                        format!("Trade unavailable ({e}). Last known price for {name}, checked {age_min}m ago. Not live.")
                    };
                } else {
                    s.status = if e.is_rate_limited() {
                        format!("Trade rate limit. Wait {}s, then Ctrl+D again. No price invented.", e.retry_after_secs())
                    } else {
                        format!("Trade unavailable ({e}). No live price, nothing invented.")
                    };
                }
            }
        }
}

/// Start with Windows: OFF by default. Toggling really registers or removes
/// the HKCU Run entry on Windows.
fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .map_err(|e| e.to_string())?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            key.set_value("VaalValue", &format!("\"{}\" --tray", exe.display()))
                .map_err(|e| e.to_string())?;
        } else {
            let _ = key.delete_value("VaalValue");
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(()) // Windows-only feature, logic covered by settings tests.
    }
}

/// Decode PNG/WebP bytes into an egui texture. Used for the Cultivation
/// Orb header/tray art, the granted skill icon, currency icons and the
/// official item image from the trade listing.
fn load_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = match image::load_from_memory(bytes) {
        Ok(img) => img.to_rgba8(),
        Err(e) => { log(&format!("texture decode FAILED name={name} bytes={} error={e}", bytes.len())); return None; }
    };
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

fn decode_rgba(bytes: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    // Crop transparent padding so the orb fills the whole tray slot
    // instead of rendering as a small dot in the middle.
    let (mut x0, mut y0, mut x1, mut y1) = (img.width(), img.height(), 0u32, 0u32);
    for (x, y, px) in img.enumerate_pixels() {
        if px[3] > 16 { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); }
    }
    let img = if x1 > x0 && y1 > y0 {
        image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
    } else { img };
    let img = image::DynamicImage::ImageRgba8(img)
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8();
    Some((img.as_raw().clone(), size, size))
}

/// Lucide eye, drawn as vector paths (no glyph placeholder).
fn lucide_eye(ui: &mut egui::Ui, size: f32, color: egui::Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let w = size * 0.46; let h = size * 0.30;
    // Eye outline: two quadratic-ish arcs sampled as line segments,
    // following the Lucide eye path proportions.
    let mut top = Vec::new(); let mut bottom = Vec::new();
    for i in 0..=20 {
        let t = i as f32 / 20.0;
        let x = c.x - w + 2.0 * w * t;
        let bow = (std::f32::consts::PI * t).sin();
        top.push(egui::pos2(x, c.y - h * bow));
        bottom.push(egui::pos2(x, c.y + h * bow));
    }
    let stroke = egui::Stroke::new(1.6_f32, color);
    p.add(egui::Shape::line(top, stroke));
    p.add(egui::Shape::line(bottom, stroke));
    p.circle_stroke(c, size * 0.14, stroke);
    resp
}

/// Lucide arrow-up-right, drawn as vector paths.
fn lucide_arrow(ui: &mut egui::Ui, size: f32, color: egui::Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let p = ui.painter();
    let stroke = egui::Stroke::new(1.8_f32, color);
    let a = egui::pos2(rect.left() + size * 0.22, rect.bottom() - size * 0.22);
    let b = egui::pos2(rect.right() - size * 0.22, rect.top() + size * 0.22);
    p.line_segment([a, b], stroke);
    p.line_segment([egui::pos2(rect.left() + size * 0.28, b.y), b], stroke);
    p.line_segment([b, egui::pos2(b.x, rect.bottom() - size * 0.28)], stroke);
    resp
}

/// Send a chat command: clipboard + Enter, Ctrl+V, Enter. Windows only;
/// the key press is the user's explicit trigger, nothing sends alone.
fn send_chat_command(text: &str) {
    if let Ok(mut clip) = arboard::Clipboard::new() {
        let _ = clip.set_text(text.to_string());
    }
    #[cfg(windows)]
    {
        use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};
        if let Ok(mut enigo) = Enigo::new(&EnigoSettings::default()) {
            let _ = enigo.key(Key::Return, Direction::Click);
            std::thread::sleep(std::time::Duration::from_millis(60));
            let _ = enigo.key(Key::Control, Direction::Press);
            let _ = enigo.key(Key::Unicode('v'), Direction::Click);
            let _ = enigo.key(Key::Control, Direction::Release);
            std::thread::sleep(std::time::Duration::from_millis(60));
            let _ = enigo.key(Key::Return, Direction::Click);
        }
    }
}

fn hotkey_warning_text(error: &str) -> String {
    format!("Keyboard hook failed to install ({error}). Hotkeys will not work; open Settings, Hotkeys for the self test and send the log file.")
}

impl App {
    fn show_overlay(&mut self, ctx: &egui::Context) { self.show_overlay_at(ctx, false); }
    fn show_overlay_at(&mut self, ctx: &egui::Context, reset_position: bool) {
        self.overlay.show(now_ms());
        let _ = reset_position;
        // Single show authority (v0.1.8 flicker fix): only the input
        // thread / check thread / tray handler shows and positions
        // the window, once, with the final rect. The UI syncing state
        // must never re-show, reposition or resize: v0.1.7 log showed
        // tray show rect 976,172,1576,1047 then UI show same second
        // rect 1798,12,2548,887, a visible jump/flicker.
        log("ui show overlay sync only, no reposition");
        #[cfg(not(windows))]
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        ctx.request_repaint();
    }
    fn hide_overlay(&mut self, ctx: &egui::Context) {
        self.overlay.hide();
        log("ui hide overlay to tray");
        #[cfg(windows)] win32_hide("ui");
        #[cfg(not(windows))]
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        ctx.request_repaint();
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        // Frameless overlay: this bar is the title bar. Drag to move,
        // own X hides to tray (never exits). Fixed layout budget from
        // vaal_core::overlay: the close slot is reserved first class
        // at the top right and league/rate can never push it off
        // screen (v0.1.3 Leonardo saw no close button at all).
        use vaal_core::overlay::HEADER_CLOSE;
        let mut close_rect = egui::Rect::NOTHING;
        let bar = egui::Frame::none().fill(HEADER_BG)
            .inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
            // Exact width: right-to-left close slot is reserved first
            // inside this width, league truncates, rate compacts.
            // 640 physical at DPI 125% = 512 logical; fixed 220 league
            // + rate pushed X off screen in v0.1.10.
            let total_w = ui.available_width();
            ui.set_min_width(total_w); ui.set_max_width(total_w);
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.horizontal(|ui| {
                if let Some(tex) = &self.icon {
                    ui.image((tex.id(), egui::vec2(26.0, 26.0)));
                }
                let league_w = (total_w - 26.0 - HEADER_CLOSE - 150.0).clamp(70.0, 220.0);
                ui.add_sized([league_w, 26.0],
                    egui::Label::new(egui::RichText::new(&self.settings.league)
                        .color(GOLD).strong().size(12.0)).truncate());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Lucide X drawn as strokes in a reserved 30px slot,
                    // always visible, never a glyph that can vanish.
                    let (rect, close) = ui.allocate_exact_size(
                        egui::vec2(HEADER_CLOSE, HEADER_CLOSE), egui::Sense::click());
                    close_rect = rect;
                    let stroke = egui::Stroke::new(2.0_f32,
                        if close.hovered() { TEXT } else { MUTED });
                    let c = rect.center(); let r = 7.0;
                    ui.painter().line_segment([egui::pos2(c.x-r,c.y-r), egui::pos2(c.x+r,c.y+r)], stroke);
                    ui.painter().line_segment([egui::pos2(c.x+r,c.y-r), egui::pos2(c.x-r,c.y+r)], stroke);
                    if close.on_hover_text("Hide to tray (Esc)").clicked() {
                        let ctx = ui.ctx().clone();
                        self.hide_overlay(&ctx);
                    }
                    if self.settings.divine_rate_exalted > 0.0 {
                        if total_w > 560.0 {
                            let age = ((now_unix() - self.settings.divine_rate_updated_unix) / 60).max(0);
                            ui.label(egui::RichText::new(format!("updated {}m ago", age)).color(MUTED).size(10.0));
                        }
                        if let Some(tex) = &self.exalted_icon { ui.image((tex.id(), egui::vec2(20.0, 20.0))); }
                        ui.label(egui::RichText::new(format!("{:.0}", self.settings.divine_rate_exalted)).color(TEXT).strong().size(11.0));
                        ui.label(egui::RichText::new("=").color(MUTED).size(11.0));
                        if let Some(tex) = &self.divine_icon { ui.image((tex.id(), egui::vec2(20.0, 20.0))); }
                    } else {
                        ui.label(egui::RichText::new("rate loading").color(MUTED).size(10.0));
                    }
                });
            });
        });
        // Drag by the bar, but never from the close button itself.
        let drag = bar.response.interact(egui::Sense::drag());
        let pointer_on_close = drag.interact_pointer_pos()
            .map(|pos| close_rect.contains(pos)).unwrap_or(false);
        if drag.drag_started() && !pointer_on_close {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }


    fn currency_tex(&self, id: &str) -> Option<&egui::TextureHandle> {
        self.currency_icons.get(id)
            .or(if id=="divine" { self.divine_icon.as_ref() } else if id=="exalted" { self.exalted_icon.as_ref() } else { None })
    }
    fn money(&self, ui: &mut egui::Ui, divine_value: f64, size: f32, color: egui::Color32) {
        let d = display_price(divine_value, self.settings.divine_rate_exalted, self.settings.chaos_per_divine);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if let Some(tex) = self.currency_tex(&d.currency) {
                ui.image((tex.id(), egui::vec2(size, size)));
            }
            ui.label(egui::RichText::new(format_amount(d.amount)).color(color).size(size).strong());
            if let Some(name) = currency_label(&d.currency) {
                ui.label(egui::RichText::new(name).color(color).size(11.0).strong());
            }
        });
    }
    fn estimate_money(&self, ui: &mut egui::Ui, amount: f64, currency: &str, size: f32, color: egui::Color32) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if let Some(tex) = self.currency_tex(currency) {
                ui.image((tex.id(), egui::vec2(size, size)));
            }
            ui.label(egui::RichText::new(format_amount(amount)).color(color).size(size).strong());
            if let Some(name) = currency_label(currency) {
                ui.label(egui::RichText::new(name).color(color).size(11.0).strong());
            }
        });
    }
    fn listing_money(&self, ui: &mut egui::Ui, l: &Listing) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(tex) = self.currency_tex(&l.currency) {
                ui.image((tex.id(), egui::vec2(22.0, 22.0)));
            }
            ui.label(egui::RichText::new(format_amount(l.amount))
                .color(egui::Color32::WHITE).size(13.0).strong());
            if let Some(name) = currency_label(&l.currency) {
                ui.label(egui::RichText::new(name).color(TEXT).size(11.0).strong());
            }
        });
    }

    /// Faithful egui rebuild of workspace/vaal-value-overlay-original.html:
    /// header fixed, then single column: item, chips, price, Why,
    /// modifiers full width, Similar listings below, footer.
    fn overlay(&mut self, ui: &mut egui::Ui) {
        // Fixed header outside scroll: X never scrolls away/clips.
        self.header(ui);
        egui::ScrollArea::vertical().id_salt("overlay-body")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| { self.overlay_body(ui); });
    }
    fn overlay_body(&mut self, ui: &mut egui::Ui) {
        if !self.hotkey_warning.is_empty() {
            ui.label(egui::RichText::new(&self.hotkey_warning)
                .color(egui::Color32::from_rgb(240, 190, 150)).size(11.0));
        }
        let state = lock_state(&self.state).clone();
        if let Some(market) = &state.market {
            if let Some(banner) = market.banner() {
                egui::Frame::none().fill(egui::Color32::from_rgb(58, 38, 38))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(3.0, 16.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(192, 80, 70));
                            ui.label(egui::RichText::new(banner)
                                .color(egui::Color32::from_rgb(240, 190, 150)).size(11.0));
                        });
                    });
            }
        }
        if let Some(release) = &self.update_release {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("Update {} available", release.version)).color(GOLD));
                if ui.button("See what changed").clicked() { open_url(&release.url); }
            });
        }
        if state.checking && state.item.is_none() {
            egui::Frame::none().fill(egui::Color32::from_rgb(48,50,58))
                .inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // Static marker, not ui.spinner(): the egui
                        // spinner animates and requests a repaint
                        // every frame (full redraw flicker).
                        ui.label(egui::RichText::new("...").color(GOLD).size(14.0).strong());
                        ui.label(egui::RichText::new("Checking live trade...").color(TEXT).size(14.0));
                    });
                    ui.label(egui::RichText::new("Previous price cleared. Every Ctrl+D searches live again.")
                        .color(MUTED).size(11.0));
                });
            self.footer(ui);
            return;
        }
        let Some(item) = &state.item else {
            egui::Frame::none().fill(egui::Color32::from_rgb(48,50,58))
                .inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
                    ui.label(egui::RichText::new(&state.status).color(TEXT).size(13.0));
                    ui.label(egui::RichText::new("Hover an item in game and press Ctrl+D. Shift+Space opens settings.")
                        .color(MUTED).size(11.0));
                });
            self.footer(ui);
            return;
        };
        // Item band #30323a, 64px image box, meta right.
        egui::Frame::none().fill(egui::Color32::from_rgb(48,50,58))
            .inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                egui::Frame::none().fill(egui::Color32::from_rgb(35,36,42))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(72,76,88)))
                    .inner_margin(egui::Margin::same(2.0)).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(60.0, 60.0));
                        if let Some((_, tex)) = &self.item_tex {
                            ui.image((tex.id(), egui::vec2(60.0, 60.0)));
                        } else {
                            // Stable-size static placeholder until the
                            // trade icon lands. No spinner: it repainted
                            // every frame, forever if the icon failed.
                            ui.allocate_exact_size(egui::vec2(60.0,60.0), egui::Sense::hover());
                        }
                    });
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 118.0).max(150.0));
                    ui.label(egui::RichText::new(&item.name)
                        .color(egui::Color32::from_rgb(240,212,138)).size(16.0).strong());
                    if let Some(skill) = &item.grants_skill {
                        ui.horizontal(|ui| {
                            if let Some((for_skill, tex)) = &self.skill_icon {
                                if for_skill == skill { ui.image((tex.id(), egui::vec2(22.0,22.0))); }
                            }
                            ui.label(egui::RichText::new("Grants Skill:").color(MUTED).size(11.5));
                            let label = match item.grants_skill_level {
                                Some(l) => format!("Level {l} {skill}"), None => skill.clone() };
                            ui.label(egui::RichText::new(label).color(TEXT).size(11.5).strong());
                        });
                    }
                    ui.label(egui::RichText::new(format!("{} {} · Item Level {}",
                        item.rarity, item.base,
                        item.item_level.map(|v| v.to_string()).unwrap_or_else(|| "?".into())))
                        .color(MUTED).size(11.0));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Instant Buyout").color(TEXT).size(11.0).strong());
                        if let Some(e) = &state.estimate {
                            ui.label(egui::RichText::new(format!("{} valid listings · {} ignored", e.valid, e.ignored))
                                .color(MUTED).size(11.0));
                        }
                        if state.checked_at_unix > 0 {
                            let age = (now_unix() - state.checked_at_unix).max(0);
                            ui.label(egui::RichText::new(format!("checked {}s ago · live", age))
                                .color(GREEN).size(11.0));
                        } else if state.checking {
                            ui.label(egui::RichText::new("checking live...").color(GOLD).size(11.0));
                        }
                    });
                });
            });
        });
        // Chips #2d2f37
        egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(12.0, 9.0)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(il) = item.item_level { chip(ui, &format!("Item Level: {il}"), TEXT); }
                if let Some(t) = item.waystone_tier { chip(ui, &format!("Waystone Tier: {t}"), GOLD); }
                if let Some(q) = item.quality { chip(ui, &format!("Quality: +{q}%"), GOLD); }
                if item.sockets > 0 { chip(ui, &format!("Sockets: {}", item.sockets), TEXT); }
                if item.twice_corrupted { chip(ui, "Twice Corrupted", egui::Color32::from_rgb(255,154,154)); }
                else if item.corrupted { chip(ui, "Corrupted", egui::Color32::from_rgb(255,154,154)); }
                if item.grants_skill.is_some() { chip(ui, "Same granted skill only", TEXT); }
                for prop in &item.properties {
                    chip(ui, &format!("{}: {:.0} (Q20% {:.0})", prop.name, prop.value, prop.at_quality_20()), TEXT);
                }
            });
        });
        // Price band #32302c
        egui::Frame::none().fill(egui::Color32::from_rgb(50,48,44))
            .inner_margin(egui::Margin::symmetric(14.0, 12.0)).show(ui, |ui| {
            if let Some(e) = &state.estimate {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() * 0.30);
                        ui.label(egui::RichText::new("SUGGESTED PRICE TO SELL").color(MUTED).size(9.5));
                        self.estimate_money(ui, e.suggested_amount, &e.currency, 23.0, egui::Color32::WHITE);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(egui::RichText::new(format!("{}% sell chance", e.sell_chance))
                                .color(GREEN).size(11.0).strong());
                            ui.label(egui::RichText::new(format!("· {}", e.expected))
                                .color(MUTED).size(11.0));
                        });
                    });
                    for (label, value, color, sub) in [
                        ("QUICK SALE", e.quick_amount, GREEN, "below fair, with floor"),
                        ("FAIR", e.fair_amount, egui::Color32::WHITE, "market value"),
                        ("PATIENT", e.patient_amount, egui::Color32::WHITE, "several days")] {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() * 0.21);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                ui.label(egui::RichText::new(label).color(MUTED).size(9.5));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                self.estimate_money(ui, value, &e.currency, 17.0, color);
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                ui.label(egui::RichText::new(sub).color(MUTED).size(10.0));
                            });
                        });
                    }
                });
            } else {
                ui.label(egui::RichText::new(&state.status).color(MUTED).size(12.0));
            }
        });
        if !state.unmapped.is_empty() {
            ui.label(egui::RichText::new(format!("{} new modifier(s) not in search yet, marked New below.", state.unmapped.len()))
                .color(MUTED).size(10.5));
        }
        // Why this price switch bar
        let mut why = state.why_open;
        egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(14.0, 10.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                if switch(ui, &mut why) { lock_state(&self.state).why_open = why; }
                ui.label(egui::RichText::new("Why this price?").color(TEXT).size(12.0));
                ui.label(egui::RichText::new("test price · attributes · market proof").color(MUTED).size(10.0));
            });
            if why {
                if let Some(e) = &state.estimate {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Suggested:").color(MUTED).size(11.0));
                        self.estimate_money(ui, e.suggested_amount, &e.currency, 14.0, egui::Color32::WHITE);
                        ui.label(egui::RichText::new(format!("{} valid · {} ignored · confidence {} · checked live, no cached listings",
                            e.valid, e.ignored, e.confidence)).color(MUTED).size(11.0));
                    });
                }
                ui.label(egui::RichText::new("Fresh instant buyout listings weighted most. Inflated, duplicate and stale listings removed. Exact resistances by type. Chance and time are estimates, never a guarantee.")
                    .color(MUTED).size(11.0));
            }
        });
        // Single column (Leonardo v0.1.10): modifiers full width,
        // Similar listings BELOW modifiers, never beside. Whole
        // overlay body scrolls under the fixed header.
        let mut edited_item: Option<Item> = None;
        ui.vertical(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
                    ui.label(egui::RichText::new("ITEM MODIFIERS").color(MUTED).size(10.0).strong());
                    ui.vertical(|ui| {
                        let mut item_edit = item.clone();
                        let mut dirty = false;
                        for m in item_edit.modifiers.iter_mut() {
                            ui.horizontal_top(|ui| {
                                if ui.checkbox(&mut m.enabled, "").changed() { dirty = true; }
                                ui.vertical(|ui| {
                                    ui.set_width((ui.available_width() - 150.0).max(140.0));
                                    ui.horizontal_wrapped(|ui| {
                                        let color = if m.enabled { TEXT } else { MUTED };
                                        ui.label(egui::RichText::new(&m.name).color(color).size(11.0));
                                        if let Some(t) = m.tier {
                                            ui.label(egui::RichText::new(format!("T{t}"))
                                                .color(egui::Color32::WHITE)
                                                .background_color(egui::Color32::from_rgb(201,151,28))
                                                .size(10.0).strong());
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        if let Some(tex) = self.origin_icons.get(&format!("{:?}", m.origin)) {
                                            ui.image((tex.id(), egui::vec2(16.0,16.0)));
                                        }
                                        let origin_text = match &m.affix {
                                            Some(a) => format!("{} · {}", m.origin.label(), a),
                                            None => m.origin.label().to_string() };
                                        let ocolor = match m.origin {
                                            Origin::Fractured => egui::Color32::from_rgb(190,160,255),
                                            Origin::Desecrated => egui::Color32::from_rgb(140,220,160),
                                            Origin::Corrupted => egui::Color32::from_rgb(255,154,154),
                                            Origin::Unknown => GOLD,
                                            _ => MUTED };
                                        ui.label(egui::RichText::new(origin_text).color(ocolor).size(10.5));
                                        if let Some((lo,hi)) = m.range {
                                            ui.label(egui::RichText::new(format!("range {lo:.0} to {hi:.0}"))
                                                .color(MUTED).size(10.0));
                                        }
                                    });
                                });
                                let mut min_s = m.min.map(|v| format!("{v:.0}")).unwrap_or_default();
                                let mut max_s = m.max.map(|v| format!("{v:.0}")).unwrap_or_default();
                                if ui.add(egui::TextEdit::singleline(&mut min_s).desired_width(52.0).hint_text("Min")).changed() {
                                    m.min = min_s.trim().parse().ok(); dirty = true;
                                }
                                if ui.add(egui::TextEdit::singleline(&mut max_s).desired_width(52.0).hint_text("Max")).changed() {
                                    m.max = max_s.trim().parse().ok(); dirty = true;
                                }
                            });
                            ui.separator();
                        }
                        if dirty { edited_item = Some(item_edit); }
                    });
                });
            });
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("SIMILAR LISTINGS").color(MUTED).size(10.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Open in Trade").clicked() && !state.search_id.is_empty() {
                                open_url(&trade::open_in_trade_url(&self.settings.league, &state.search_id));
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        for l in state.listings.iter().take(20) {
                            ui.horizontal(|ui| {
                                let eye = lucide_eye(ui, 16.0, MUTED);
                                if eye.hovered() {
                                    egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(),
                                        egui::Id::new(format!("eye-{}", l.id)), |ui| {
                                        ui.label(egui::RichText::new(format!("{} · {}", item.name, item.base)).strong());
                                        for m in &item.modifiers {
                                            ui.label(egui::RichText::new(&m.name).size(11.0));
                                        }
                                        ui.horizontal(|ui| {
                                            ui.label("Listing:");
                                            self.listing_money(ui, l);
                                        });
                                    });
                                }
                                self.listing_money(ui, l);
                                let age = if l.age_minutes < 60.0 { format!("{:.0}m", l.age_minutes) }
                                    else if l.age_minutes < 1440.0 { format!("{:.0}h", l.age_minutes/60.0) }
                                    else { format!("{:.0}d", l.age_minutes/1440.0) };
                                ui.label(egui::RichText::new(age).color(MUTED).size(11.0));
                                if l.in_demand {
                                    ui.label(egui::RichText::new("● in demand").color(GOLD).size(10.5));
                                } else if l.gone {
                                    ui.label(egui::RichText::new("● gone").color(MUTED).size(10.5));
                                } else if l.instant_buyout {
                                    let (rect,_) = ui.allocate_exact_size(egui::vec2(8.0,8.0), egui::Sense::hover());
                                    ui.painter().circle_filled(rect.center(), 4.0,
                                        egui::Color32::from_rgb(105,199,121));
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let arrow = lucide_arrow(ui, 15.0, MUTED);
                                    if arrow.clicked() && !state.search_id.is_empty() {
                                        open_url(&trade::listing_url(&self.settings.league, &state.search_id));
                                    }
                                });
                            });
                            ui.separator();
                        }
                        if state.listings.is_empty() && !state.checking {
                            ui.label(egui::RichText::new("No live listings.").color(MUTED).size(11.0));
                        }
                    });
                });
            });
        });
        if let Some(edited) = edited_item {
            lock_state(&self.state).item = Some(edited.clone());
            if ui.button("Re-search live with these filters").clicked() {
                run_research(self.state.clone(), self.settings.clone(), edited);
            }
        }
        self.footer(ui);
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        egui::Frame::none().fill(egui::Color32::from_rgb(48,50,58))
            .inner_margin(egui::Margin::symmetric(12.0, 9.0)).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (k, v) in [("Ctrl+D", "Price check"), ("Ctrl+Alt+D", "Pin window"),
                           ("Alt+W", "Wiki"), ("Shift+Space", "Menu")] {
                ui.label(egui::RichText::new(k).color(TEXT).size(11.0).strong());
                ui.label(egui::RichText::new(v).color(MUTED).size(11.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new("Ready in tray").color(GREEN).size(11.0));
            });
        });
        });
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Settings").color(TEXT).size(16.0).strong());
        ui.label(egui::RichText::new("Saved automatically").color(MUTED).size(11.0));
        ui.separator();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                for tab in ["General", "Price check", "Hotkeys", "Market",
                            "Chat commands", "Updates", "About"] {
                    let selected = self.settings_tab == tab;
                    if ui.selectable_label(selected, tab).clicked() {
                        self.settings_tab = tab.into();
                    }
                    ui.add_space(6.0);
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let mut changed = false;
                match self.settings_tab.as_str() {
                    "General" => {
                        ui.label("Language");
                        // Custom dropdown, never the OS default. Only English
                        // ships until parser samples pass in another language.
                        egui::ComboBox::from_id_salt("language").selected_text("English")
                            .show_ui(ui, |ui| { ui.selectable_label(true, "English"); });
                        ui.label(egui::RichText::new("More languages appear only when UI and item parser both pass tests in that language.").color(MUTED).size(10.5));
                        changed |= ui.add(egui::Slider::new(&mut self.settings.font_size, 11.0..=18.0).text("Font size")).changed();
                        changed |= ui.add(egui::Slider::new(&mut self.settings.overlay_opacity, 0.6..=1.0).text("Overlay opacity")).changed();
                        changed |= ui.checkbox(&mut self.settings.close_on_game_focus, "Close overlay when game gains focus").changed();
                        let mut start = self.settings.start_with_windows;
                        if ui.checkbox(&mut start, "Start with Windows").changed() {
                            match set_autostart(start) {
                                Ok(()) => { self.settings.start_with_windows = start; changed = true; }
                                Err(e) => { lock_state(&self.state).status = format!("Autostart failed: {e}"); }
                            }
                        }
                        ui.label(egui::RichText::new("Off by default. When on, Vaal Value starts in the tray at Windows login.").color(MUTED).size(10.5));
                    }
                    "Price check" => {
                        changed |= ui.checkbox(&mut self.settings.instant_buyout_only, "Instant buyout listings only for the estimate").changed();
                        ui.label(egui::RichText::new("Exact resistances by type, never only the total. Unknown modifiers stay visible as New.").color(MUTED).size(11.0));
                    }
                    "Hotkeys" => {
                        for (label, value) in [("Price check", &mut self.settings.hotkey_price_check),
                                               ("Pin window", &mut self.settings.hotkey_pin),
                                               ("Wiki", &mut self.settings.hotkey_wiki),
                                               ("Menu", &mut self.settings.hotkey_menu)] {
                            ui.horizontal(|ui| { ui.label(label); changed |= ui.text_edit_singleline(value).changed(); });
                        }
                        ui.label(egui::RichText::new("Defaults match Exiled Exchange 2. Restart applies changed hotkeys. Hotkeys only act inside Path of Exile 2.").color(MUTED).size(10.5));
                        ui.separator();
                        ui.label(egui::RichText::new("Hotkey self test").color(TEXT).strong());
                        let status = self.hotkey_status.lock()
                            .unwrap_or_else(|e| e.into_inner()).clone();
                        if status.hook_active {
                            ui.label(egui::RichText::new("Keyboard hook: active").color(GREEN));
                        } else {
                            ui.label(egui::RichText::new(format!("Keyboard hook: NOT active {}", status.hook_error))
                                .color(egui::Color32::from_rgb(240, 120, 110)));
                        }
                        for (binding, action) in hotkeys::all_bindings(&self.settings) {
                            let (mark, color) = if status.hook_active { ("ready", GREEN) }
                                else { ("dead", egui::Color32::from_rgb(240, 120, 110)) };
                            ui.label(egui::RichText::new(format!("{} {:?}: {}", binding.label(), action, mark)).color(color).size(11.0));
                        }
                        #[cfg(windows)]
                        {
                            let (process, title, _pid) = foreground_snapshot();
                            ui.label(egui::RichText::new(format!("Foreground now: {} ({})",
                                process.as_deref().unwrap_or("unknown"),
                                title.as_deref().unwrap_or("no title"))).color(MUTED).size(11.0));
                        }
                        if status.last_event_unix > 0 {
                            ui.label(egui::RichText::new(format!("Last hotkey: {} {}s ago, foreground {}, {}",
                                status.last_action,
                                (now_unix() - status.last_event_unix).max(0),
                                status.last_foreground, status.last_decision)).color(MUTED).size(11.0));
                        } else {
                            ui.label(egui::RichText::new("Last hotkey: none seen yet. Press Ctrl+D in game, then check here.").color(MUTED).size(11.0));
                        }
                        ui.label(egui::RichText::new(format!("Log: {}", vaal_core::log::log_path().display())).color(MUTED).size(10.5));
                        if ui.button("Open log folder").clicked() { open_log_folder(); }
                    }
                    "Market" => {
                        ui.label("League");
                        // Live league list from the official trade data,
                        // cached in settings, built-in fallback offline.
                        let mut leagues = lock_state(&self.state).leagues.clone();
                        if leagues.is_empty() { leagues = self.settings.leagues_cache.clone(); }
                        if leagues.is_empty() {
                            leagues = trade::FALLBACK_LEAGUES.iter().map(|l| l.to_string()).collect();
                        }
                        if !leagues.contains(&self.settings.league) {
                            leagues.insert(0, self.settings.league.clone());
                        }
                        egui::ComboBox::from_id_salt("league").selected_text(self.settings.league.clone())
                            .show_ui(ui, |ui| {
                                for l in &leagues {
                                    if ui.selectable_label(&self.settings.league == l, l).clicked() {
                                        self.settings.league = l.clone(); changed = true;
                                    }
                                }
                            });
                        if ui.button("Refresh league list").clicked() {
                            let state = self.state.clone();
                            let cached = self.settings.leagues_cache.clone();
                            std::thread::spawn(move || {
                                let (leagues, _live) = trade::leagues_with_fallback(&cached);
                                lock_state(&state).leagues = leagues;
                            });
                        }
                        ui.label(egui::RichText::new("New leagues appear here by themselves from the official trade data. Divine rate caches about 31 minutes.").color(MUTED).size(10.5));
                    }
                    "Chat commands" => {
                        ui.label(egui::RichText::new("Key sends the chat text in game. Nothing sends without your key press. Restart applies new keys.").color(MUTED).size(11.0));
                        let mut remove: Option<usize> = None;
                        for (i, (key, text)) in self.settings.chat_commands.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                changed |= ui.add(egui::TextEdit::singleline(key).desired_width(70.0).hint_text("F5")).changed();
                                changed |= ui.add(egui::TextEdit::singleline(text).desired_width(220.0).hint_text("/hideout")).changed();
                                if ui.small_button("Remove").clicked() { remove = Some(i); }
                            });
                        }
                        if let Some(i) = remove { self.settings.chat_commands.remove(i); changed = true; }
                        if ui.button("Add chat command").clicked() {
                            self.settings.chat_commands.push((String::new(), String::new()));
                            changed = true;
                        }
                    }
                    "Updates" => {
                        ui.horizontal(|ui| { ui.label("GitHub repo"); changed |= ui.text_edit_singleline(&mut self.settings.github_repo).changed(); });
                        changed |= ui.checkbox(&mut self.settings.check_updates_on_open, "Check for updates on open").changed();
                        ui.label(egui::RichText::new("On open the app checks GitHub and asks before updating, showing what changed. No server to maintain.").color(MUTED).size(10.5));
                        if ui.button("Check now").clicked() {
                            self.update_release = update::check_github(&self.settings.github_repo, VERSION);
                        }
                    }
                    _ => {
                        ui.label(egui::RichText::new(format!("Vaal Value {VERSION}")).color(TEXT).strong());
                        ui.label(egui::RichText::new("Rust native price check for Path of Exile 2. Icon: Vaal Cultivation Orb.").color(MUTED).size(11.0));
                        if ui.button("Report a bug").clicked() {
                            let url = update::report_bug_url(&self.settings.github_repo);
                            if !url.is_empty() { open_url(&url); }
                        }
                    }
                }
                if changed {
                    let _ = self.settings.save();
                    *self.settings_shared.lock().unwrap_or_else(|e| e.into_inner())
                        = self.settings.clone();
                }
            });
        });
        if ui.button("Back to price check").clicked() {
            self.show_settings = false;
        }
    }
}

/// Currency image before the number, number not oversized.
fn price_value(ui: &mut egui::Ui, icon: &Option<egui::TextureHandle>, value: f64, size: f32, color: egui::Color32) {
    ui.horizontal(|ui| {
        if let Some(tex) = icon { ui.image((tex.id(), egui::vec2(size, size))); }
        ui.label(egui::RichText::new(format!("{value:.0}")).color(color).size(size).strong());
    });
}

fn chip(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    egui::Frame::none().fill(egui::Color32::from_rgb(23, 24, 29))
        .rounding(4.0)
        .inner_margin(egui::Margin::symmetric(8.0, 4.0)).show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).size(11.0));
        });
}

/// Common sliding knob switch.
fn switch(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(42.0, 23.0), egui::Sense::click());
    if resp.clicked() { *on = !*on; }
    let painter = ui.painter();
    let bg = if *on { egui::Color32::from_rgb(63, 122, 77) } else { egui::Color32::from_rgb(69, 71, 80) };
    painter.rect_filled(rect, 11.5, bg);
    let cx = if *on { rect.right() - 11.5 } else { rect.left() + 11.5 };
    painter.circle_filled(egui::pos2(cx, rect.center().y), 8.5, egui::Color32::from_rgb(216,210,194));
    resp.clicked()
}

fn open_log_folder() {
    let dir = vaal_core::log::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(windows)] { let _ = std::process::Command::new("explorer").arg(&dir).spawn(); }
    #[cfg(not(windows))] { let _ = std::process::Command::new("xdg-open").arg(&dir).spawn(); }
}

fn open_url(url: &str) {
    #[cfg(windows)] { let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn(); }
    #[cfg(not(windows))] { let _ = std::process::Command::new("xdg-open").arg(url).spawn(); }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.update_release.is_none() {
            if let Ok(mut slot) = self.update_slot.lock() {
                self.update_release = slot.take();
            }
        }
        if !self.visuals_set {
            self.visuals_set = true;
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = BG; visuals.window_fill = BG;
            visuals.extreme_bg_color = BG; visuals.faint_bg_color = PANEL;
            visuals.override_text_color = Some(TEXT);
            ctx.set_visuals(visuals);
            // No egui animations: hover/scroll/tooltip animation
            // requests repaints every frame (idle fps 33 in log).
            ctx.style_mut(|st| { st.animation_time = 0.0; });
            ctx.options_mut(|o| { o.max_passes = std::num::NonZeroUsize::new(1).unwrap(); });
        }
        // Repaint rate diagnostic: idle must be ~0fps, checking 4fps.
        // Release logs only when something repaints faster than that,
        // which is exactly the flicker Leonardo sees.
        self.frame_count += 1;
        let frame_now = now_ms();
        if self.frame_window_start_ms == 0 { self.frame_window_start_ms = frame_now; self.frame_count = 0; }
        if frame_now.saturating_sub(self.frame_window_start_ms) >= 1000 {
            let fps = self.frame_count;
            if cfg!(debug_assertions) || fps > 8 {
                log(&format!("repaint fps={fps} checking={} settings={}",
                    lock_state(&self.state).checking, self.show_settings));
            }
            self.frame_count = 0;
            self.frame_window_start_ms = frame_now;
        }
        // Decode embedded art once: Cultivation Orb header, granted
        // skill icon. Currency icons download once in the background.
        if self.icon.is_none() {
            self.icon = load_texture(ctx, "cultivation-orb",
                include_bytes!("../../assets/icon.png"));
        }
        // Granted skill texture keyed by skill name. Fetched icon wins;
        // embedded Cast on Critical art is only its offline fallback.
        {
            let (skill_name, skill_bytes) = {
                let st = lock_state(&self.state);
                (st.skill_image_for.clone(), st.skill_image.clone())
            };
            let skill_key = format!("skill:{skill_name}:{}", skill_bytes.as_ref().map(|b| b.len()).unwrap_or(0));
            if !skill_name.is_empty() && !self.texture_failures.contains(&skill_key)
                && self.skill_icon.as_ref().map(|(n, _)| n.as_str()) != Some(skill_name.as_str()) {
                self.skill_icon = skill_bytes.as_deref()
                    .and_then(|b| load_texture(ctx, "granted-skill", b))
                    .map(|tex| (skill_name.clone(), tex))
                    .or_else(|| {
                        if skills::normalize_skill_name(&skill_name) == "castoncritical" {
                            load_texture(ctx, "cast-on-critical",
                                include_bytes!("../../assets/cast-on-critical.png"))
                                .map(|tex| (skill_name.clone(), tex))
                        } else { None }
                    });
                // Decode failure must not retry (and log) every frame.
                if self.skill_icon.is_none() && skill_bytes.is_some() {
                    self.texture_failures.insert(skill_key);
                }
            }
        }
        if self.divine_icon.is_none() && !self.texture_failures.contains("divine-download") {
            if let Some(bytes) = &lock_state(&self.state).divine_image {
                self.divine_icon = load_texture(ctx, "divine-orb", bytes);
                if self.divine_icon.is_none() { self.texture_failures.insert("divine-download".into()); }
            }
        }
        if self.exalted_icon.is_none() && !self.texture_failures.contains("exalted-download") {
            if let Some(bytes) = &lock_state(&self.state).exalted_image {
                self.exalted_icon = load_texture(ctx, "exalted-orb", bytes);
                if self.exalted_icon.is_none() { self.texture_failures.insert("exalted-download".into()); }
            }
        }
        // Embedded critical icons offline, never wait on network:
        // Divine, Exalted, Chaos, Mirror, Vaal + origin orbs.
        if self.currency_icons.is_empty() {
            for (id, bytes) in [
                ("divine", include_bytes!("../../assets/currency/divine.webp").as_slice()),
                ("exalted", include_bytes!("../../assets/currency/exalted.webp").as_slice()),
                ("chaos", include_bytes!("../../assets/currency/chaos.webp").as_slice()),
                ("mirror", include_bytes!("../../assets/currency/mirror.webp").as_slice()),
                ("vaal", include_bytes!("../../assets/currency/vaal.webp").as_slice()),
            ] {
                match load_texture(ctx, &format!("currency-{id}"), bytes) {
                    Some(tex) => { self.currency_icons.insert(id.into(), tex); }
                    None => log(&format!("embedded currency icon decode FAILED id={id} bytes={}", bytes.len())),
                }
            }
            for (id, bytes) in [
                ("Fractured", include_bytes!("../../assets/origin/fractured.webp").as_slice()),
                ("Essence", include_bytes!("../../assets/origin/essence.webp").as_slice()),
                ("Rune", include_bytes!("../../assets/origin/rune.webp").as_slice()),
                ("Corrupted", include_bytes!("../../assets/currency/vaal.webp").as_slice()),
            ] {
                match load_texture(ctx, &format!("origin-{id}"), bytes) {
                    Some(tex) => { self.origin_icons.insert(id.into(), tex); }
                    None => log(&format!("embedded origin icon decode FAILED id={id}")),
                }
            }
            if self.divine_icon.is_none() { self.divine_icon = self.currency_icons.get("divine").cloned(); }
            if self.exalted_icon.is_none() { self.exalted_icon = self.currency_icons.get("exalted").cloned(); }
        }
        // Downloaded currency icons (other currencies) decode on UI thread.
        {
            let downloaded: Vec<(String, Vec<u8>)> = {
                let st = lock_state(&self.state);
                st.currency_images.iter()
                    .filter(|(id, _)| !self.currency_icons.contains_key(*id)
                        && !self.texture_failures.contains(&format!("currency:{id}")))
                    .map(|(id, b)| (id.clone(), b.clone())).collect()
            };
            for (id, bytes) in downloaded {
                match load_texture(ctx, &format!("currency-{id}"), &bytes) {
                    Some(tex) => { self.currency_icons.insert(id, tex); }
                    None => {
                        log(&format!("currency icon decode FAILED id={id} bytes={}", bytes.len()));
                        self.texture_failures.insert(format!("currency:{id}"));
                    }
                }
            }
        }
        {
            let bytes = lock_state(&self.state).item_image.clone();
            if bytes.is_none() { self.item_tex = None; }
            if let Some(bytes) = bytes {
                let key = bytes.len();
                let fail_key = format!("item:{key}");
                if self.item_tex.as_ref().map(|(k, _)| *k) != Some(key)
                    && !self.texture_failures.contains(&fail_key) {
                    match load_texture(ctx, "item-image", &bytes) {
                        Some(tex) => { self.item_tex = Some((key, tex)); }
                        None => { self.texture_failures.insert(fail_key); }
                    }
                }
            }
        }
        // Hotkey and tray events arrive from the background pump
        // thread, which wakes us with request_repaint even while the
        // window is hidden in the tray.
        while let Ok(event) = self.events.try_recv() {
            log("ui received event from input thread");
            match event {
                AppEvent::Action(Action::PriceCheck) => {
                    log("hotkey price check");
                    self.show_settings = false;
                    self.overlay.settings_open = false;
                    self.overlay.show(now_ms());
                    // Windows: check thread copies first with PoE2
                    // foreground, then Win32-shows beside inventory.
                    // UI must not show or resize here or Ctrl+C goes
                    // to our window and clipboard stays stale.
                    #[cfg(not(windows))]
                    { self.show_overlay(ctx);
                      lock_state(&self.state).status = "Checking...".into();
                      run_check(self.state.clone(), self.settings.clone()); }
                    ctx.request_repaint();
                }
                AppEvent::Action(Action::PinToggle) => {
                    log("hotkey pin toggle");
                    let pinned = self.overlay.toggle_pin(now_ms());
                    lock_state(&self.state).pinned = pinned;
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                        if pinned { egui::WindowLevel::AlwaysOnTop }
                        else { egui::WindowLevel::Normal }));
                    self.show_overlay(ctx);
                }
                AppEvent::Action(Action::Wiki) => {
                    let name = lock_state(&self.state).item.as_ref()
                        .map(|i| if i.name.is_empty() { i.base.clone() } else { i.name.clone() })
                        .unwrap_or_else(|| "Path of Exile 2".into());
                    open_url(&hotkeys::wiki_url(&name));
                }
                AppEvent::Action(Action::Menu) => {
                    log("hotkey menu");
                    self.show_settings = !self.show_settings;
                    self.overlay.settings_open = self.show_settings;
                    self.show_overlay(ctx);
                }
                AppEvent::Action(Action::ChatCommand(text)) => {
                    std::thread::spawn(move || send_chat_command(&text));
                }
                AppEvent::TrayOpen => {
                    log("tray open received in UI, forcing visible");
                    self.show_settings = false;
                    self.overlay.settings_open = false;
                    self.show_overlay_at(ctx, true);
                }
                AppEvent::TraySettings => {
                    log("tray settings received in UI, forcing visible");
                    self.show_settings = true;
                    self.overlay.settings_open = true;
                    self.show_overlay_at(ctx, true);
                }
                AppEvent::TrayLogFolder => { log("tray open log folder"); open_log_folder(); }
                AppEvent::TrayQuit => {
                    log("tray quit");
                    self.quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            ctx.request_repaint();
        }
        // Hook failure warning comes from live status, never silent.
        {
            let status = self.hotkey_status.lock()
                .unwrap_or_else(|e| e.into_inner()).clone();
            self.hotkey_warning = if status.hook_active || status.hook_error.is_empty() {
                String::new()
            } else { hotkey_warning_text(&status.hook_error) };
        }
        // Close button hides to tray, app and hotkeys stay alive.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_overlay(ctx);
        }
        self.overlay.settings_open = self.show_settings;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.overlay.on_escape() {
            log("escape hide");
            #[cfg(windows)] win32_hide("escape");
            #[cfg(not(windows))]
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        // Focus loss hides only if the overlay really had focus since
        // it was shown. If Windows kept focus on the game, staying up
        // is correct; hiding made Ctrl+D look like a crash in v0.1.1.
        if let Some(focused) = ctx.input(|i| i.viewport().focused) {
            let in_win32_grace = {
                #[cfg(windows)] { now_ms().saturating_sub(LAST_WIN32_SHOW_MS.load(std::sync::atomic::Ordering::SeqCst)) <= vaal_core::overlay::FOCUS_GRACE_MS }
                #[cfg(not(windows))] { false }
            };
            if !in_win32_grace && self.overlay.on_focus(focused, now_ms()) {
                log("focus loss hide");
                #[cfg(windows)] win32_hide("focus loss");
                #[cfg(not(windows))]
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
        // NO dynamic zoom. v0.1.9 set zoom = avail/600 every frame:
        // Win32 sized 640 physical at DPI 120 (512 logical), zoom
        // 0.85 changed pixels-per-point, egui resized back toward
        // 600 logical, zoom returned to 1.0, loop every frame.
        // That resize oscillation is the visible flicker. Window
        // size is fixed by Win32 responsive_size; layout uses the
        // available width proportionally instead.
        // Opaque background over the full rect every frame: no
        // transparent framebuffer showing the game through gaps.
        ctx.layer_painter(egui::LayerId::background())
            .rect_filled(ctx.screen_rect(), 0.0, BG);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)
            .stroke(egui::Stroke::new(1.0_f32, BORDER))
            .inner_margin(egui::Margin::same(0.0))).show(ctx, |ui| {
            if self.show_settings {
                egui::ScrollArea::vertical().auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
                    egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                        self.settings_ui(ui);
                    });
                });
            } else {
                // Header stays fixed (X always visible); body scrolls
                // single column below it. Header is drawn by overlay()
                // first, so scroll only via overlay_scroll flag below.
                self.overlay(ui);
            }
        });
        if lock_state(&self.state).checking {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}



/// Win32 window show/hide, the v0.1.5 fix. Leonardo's v0.1.4 log
/// proved hook, foreground gate and tray all work: Ctrl+D allowed,
/// swallowed, action sent, tray clicks open=true. Nothing after: the
/// hidden egui window never became visible from viewport commands
/// plus request_repaint. So the input thread now shows the HWND
/// directly with ShowWindow/SetWindowPos/SetForegroundWindow and
/// starts the price check itself; egui commands are secondary sync.
#[cfg(windows)]
static OVERLAY_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
#[cfg(windows)]
static LAST_WIN32_SHOW_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(windows)]
static SHOW_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Last PoE-sized foreground rect, so tray open (foreground is the
/// taskbar/menu, not PoE) still anchors beside the inventory with
/// the same width cap instead of an uncapped work-area rect.
#[cfg(windows)]
static LAST_POE_RECT: std::sync::Mutex<Option<(i32,i32,i32,i32)>> = std::sync::Mutex::new(None);
#[cfg(windows)]
static LAST_POE_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinRect { left: i32, top: i32, right: i32, bottom: i32 }
#[cfg(windows)]
#[repr(C)]
struct MonitorInfo { cb_size: u32, rc_monitor: WinRect, rc_work: WinRect, flags: u32 }

#[cfg(windows)]
fn win32_show(reason: &str, logical_size: [f32; 2], anchor_to_foreground: bool) {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
        fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
        fn MonitorFromRect(rect: *const WinRect, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32,
                        cx: i32, cy: i32, flags: u32) -> i32;
        fn BringWindowToTop(hwnd: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
        fn GetCursorPos(pt: *mut [i32; 2]) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" { fn GetLastError() -> u32; }
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() {
        log(&format!("win32 show ({reason}) FAILED: HWND not captured yet"));
        return;
    }
    unsafe {
        let fg = GetForegroundWindow();
        let mut fg_rect = WinRect::default();
        let mut have_fg = anchor_to_foreground && !fg.is_null() && fg != hwnd
            && GetWindowRect(fg, &mut fg_rect) != 0;
        if have_fg && fg_rect.right - fg_rect.left >= 1000 && fg_rect.bottom - fg_rect.top >= 600 {
            if let Ok(mut c) = LAST_POE_RECT.lock() {
                *c = Some((fg_rect.left, fg_rect.top, fg_rect.right, fg_rect.bottom));
            }
            LAST_POE_HWND.store(fg as isize, Ordering::SeqCst);
        }
        if !have_fg && anchor_to_foreground {
            if let Ok(c) = LAST_POE_RECT.lock() {
                if let Some((l, t, r, b)) = *c {
                    fg_rect = WinRect { left: l, top: t, right: r, bottom: b };
                    have_fg = true;
                }
            }
        }
        // Tray click foreground is taskbar on second monitor; monitor
        // must come from cached PoE rect, not cursor/taskbar monitor.
        let monitor = if have_fg { MonitorFromRect(&fg_rect, 2) }
            else { MonitorFromWindow(hwnd, 2) };
        let mut info = MonitorInfo { cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(), rc_work: WinRect::default(), flags: 0 };
        let have_info = !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0;
        let work = if have_info { info.rc_work }
            else { WinRect { left: 0, top: 0, right: 1920, bottom: 1040 } };
        let dpi = { let d = GetDpiForWindow(hwnd); if d == 0 { 96 } else { d } };
        let scale = dpi as f32 / 96.0;
        let anchor_tmp = if have_fg { Some(vaal_core::overlay::RectI {
            left: fg_rect.left, top: fg_rect.top, right: fg_rect.right, bottom: fg_rect.bottom }) } else { None };
        let work_tmp = vaal_core::overlay::RectI { left: work.left, top: work.top, right: work.right, bottom: work.bottom };
        let (w, h) = vaal_core::overlay::responsive_size(anchor_tmp, work_tmp, logical_size, scale);
        let anchor = if have_fg { Some(vaal_core::overlay::RectI {
            left: fg_rect.left, top: fg_rect.top, right: fg_rect.right, bottom: fg_rect.bottom }) }
            else { None };
        let work_i = vaal_core::overlay::RectI {
            left: work.left, top: work.top, right: work.right, bottom: work.bottom };
        let mut cursor = [0i32; 2];
        let cursor = if GetCursorPos(&mut cursor) != 0 { Some((cursor[0], cursor[1])) } else { None };
        let pos_cursor = if reason.starts_with("tray") { None } else { cursor };
        let (x, y) = vaal_core::overlay::overlay_position_beside_panel(anchor, work_i, w, h, pos_cursor);
        log(&format!("win32 show ({reason}): poe_rect={} cursor={cursor:?} monitor_work={},{},{},{} dpi={dpi} chosen_rect={x},{y},{},{} beside_panel=true",
            if have_fg { format!("{},{},{},{}", fg_rect.left, fg_rect.top, fg_rect.right, fg_rect.bottom) }
            else { "none".into() },
            work.left, work.top, work.right, work.bottom, x + w, y + h));
        // Dedupe: already visible at exactly this rect = no-op.
        // Repeated SetWindowPos/BringToTop/SetForeground is flicker.
        let mut cur = WinRect::default();
        GetWindowRect(hwnd, &mut cur);
        let already = IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0
            && cur.left == x && cur.top == y
            && cur.right - cur.left == w && cur.bottom - cur.top == h;
        let count = SHOW_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
        if already {
            log(&format!("win32 show ({reason}) deduped count={count} rect={x},{y},{},{} already visible unchanged", x + w, y + h));
            return;
        }
        let was_visible_now = IsWindowVisible(hwnd) != 0;
        // Pre-size/position once before showing: SWP_SHOWWINDOW |
        // SWP_NOSENDCHANGING, plus NOACTIVATE when already visible
        // (move only, no focus steal, no redraw flash).
        let activate = vaal_core::overlay::show_activates(reason);
        // SWP_SHOWWINDOW|NOSENDCHANGING|NOACTIVATE unless explicit
        // tray/settings/menu: price check must not trap game keyboard.
        let flags = if activate && !was_visible_now { 0x0040 | 0x0400 }
            else { 0x0040 | 0x0400 | 0x0010 };
        let pos_ok = SetWindowPos(hwnd, -1isize as *mut c_void, x, y, w, h, flags);
        let pos_err = GetLastError();
        let (was_visible, top_ok, fg_ok) = if was_visible_now {
            (1, 1, 1)
        } else if activate {
            let cmd = if IsIconic(hwnd) != 0 { 9 } else { 5 }; // SW_RESTORE/SW_SHOW
            let wv = ShowWindow(hwnd, cmd);
            (wv, BringWindowToTop(hwnd), SetForegroundWindow(hwnd))
        } else {
            // SW_SHOWNOACTIVATE=4: topmost visible, PoE keeps keyboard.
            // Clicking overlay controls activates it naturally then.
            let wv = ShowWindow(hwnd, 4);
            let poe = LAST_POE_HWND.load(Ordering::SeqCst) as *mut c_void;
            let back = if !poe.is_null() && GetForegroundWindow() == hwnd {
                SetForegroundWindow(poe)
            } else { 1 };
            log(&format!("win32 show ({reason}) no-activate, foreground returned to PoE={back}"));
            (wv, 1, back)
        };
        LAST_WIN32_SHOW_MS.store(now_ms(), Ordering::SeqCst);
        log(&format!("win32 show ({reason}) count={count}"));
        let mut after = WinRect::default();
        GetWindowRect(hwnd, &mut after);
        log(&format!("win32 show ({reason}) result: SetWindowPos={pos_ok} err={pos_err} ShowWindow was_visible={was_visible} BringToTop={top_ok} SetForeground={fg_ok} IsWindowVisible={} rect_after={},{},{},{}",
            IsWindowVisible(hwnd), after.left, after.top, after.right, after.bottom));
    }
}

#[cfg(windows)]
fn win32_hide(reason: &str) {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() { log(&format!("win32 hide ({reason}): no HWND")); return; }
    unsafe {
        ShowWindow(hwnd, 0); // SW_HIDE
        log(&format!("win32 hide ({reason}): IsWindowVisible={}", IsWindowVisible(hwnd)));
    }
}

/// Action dispatch from the input thread. Showing the window and
/// starting work must not wait for the hidden UI to wake: shared
/// state is set first, Win32 show second, UI sync event last.
#[cfg(windows)]
fn dispatch_action(action: Action, state: &Arc<Mutex<CheckState>>,
                   settings_shared: &Arc<Mutex<Settings>>) {
    let settings = settings_shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match action {
        Action::PriceCheck => {
            log("dispatch price check: copying hovered item first while PoE2 foreground, overlay shows after copy");
            run_check(state.clone(), settings);
        }
        Action::PinToggle => { win32_show("pin", OVERLAY_SIZE, true); }
        Action::Menu => { win32_show("menu", SETTINGS_SIZE, true); }
        Action::Wiki => {
            let name = lock_state(state).item.as_ref()
                .map(|i| if i.name.is_empty() { i.base.clone() } else { i.name.clone() })
                .unwrap_or_else(|| "Path of Exile 2".into());
            open_url(&hotkeys::wiki_url(&name));
        }
        Action::ChatCommand(text) => {
            std::thread::spawn(move || send_chat_command(&text));
        }
    }
}

/// Foreground window snapshot for the hotkey gate: process exe name,
/// window title and pid. Direct Win32 FFI, no extra dependency.
/// Leonardo rule 2026-12-24: hotkeys only act inside PoE2 (pin/menu
/// also on our own window), never in another app.
#[cfg(windows)]
fn foreground_snapshot() -> (Option<String>, Option<String>, Option<u32>) {
    use std::ffi::c_void;
    type Hwnd = *mut c_void;
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> Hwnd;
        fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn QueryFullProcessImageNameW(proc: *mut c_void, flags: u32,
                                      buf: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() { return (None, None, None); }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let pid = if pid == 0 { None } else { Some(pid) };
        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), 512);
        let title = if title_len > 0 {
            Some(String::from_utf16_lossy(&title_buf[..title_len as usize]))
        } else { None };
        // PROCESS_QUERY_LIMITED_INFORMATION, enough for the image
        // name and allowed across integrity levels for our purpose.
        let process_name = pid.and_then(|pid| {
            let handle = OpenProcess(0x1000, 0, pid);
            if handle.is_null() { return None; }
            let mut buf = [0u16; 1024];
            let mut size: u32 = 1024;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(handle);
            if ok != 0 && size > 0 {
                Some(String::from_utf16_lossy(&buf[..size as usize]))
            } else { None }
        });
        (process_name, title, pid)
    }
}


/// Windows input thread: owns the low level keyboard hook AND the
/// tray icon on one dedicated thread with its own Win32 message pump.
///
/// Why not RegisterHotKey (global-hotkey) on the main thread, as in
/// v0.1.1 to v0.1.3: that crate creates a hidden window on the
/// creating thread and WM_HOTKEY is only delivered when that thread
/// pumps messages. Ours was the eframe/winit main thread, whose loop
/// can sleep while the overlay is hidden, and if another app (Exiled
/// Exchange) already registered Ctrl+D, registration failed and the
/// combo never existed, so D moved the character in game. A
/// WH_KEYBOARD_LL hook on its own pumping thread sees the press
/// regardless of who registered what, and swallowing it inside PoE2
/// stops the character moving. Outside PoE2 the press passes through
/// untouched (Leonardo rule). Tray lives on the same pumping thread,
/// per tray-icon docs, so tray clicks can never starve either.
#[cfg(windows)]
struct HookState {
    bindings: Vec<(hotkeys::Binding, Action)>,
    tx: Option<Sender<AppEvent>>,
    ctx: Option<egui::Context>,
    status: Option<Arc<Mutex<HotkeyStatus>>>,
    state: Option<Arc<Mutex<CheckState>>>,
    settings_shared: Option<Arc<Mutex<Settings>>>,
    down: std::collections::HashSet<u32>,
}
#[cfg(windows)]
static HOOK_STATE: std::sync::OnceLock<Mutex<HookState>> = std::sync::OnceLock::new();
#[cfg(windows)]
fn hook_state() -> &'static Mutex<HookState> {
    HOOK_STATE.get_or_init(|| Mutex::new(HookState {
        bindings: Vec::new(), tx: None, ctx: None, status: None, state: None, settings_shared: None,
        down: Default::default(),
    }))
}

#[cfg(windows)]
fn vk_key_name(vk: u32) -> Option<&'static str> {
    Some(match vk {
        0x41 => "A", 0x42 => "B", 0x43 => "C", 0x44 => "D", 0x45 => "E",
        0x46 => "F", 0x47 => "G", 0x48 => "H", 0x49 => "I", 0x4A => "J",
        0x4B => "K", 0x4C => "L", 0x4D => "M", 0x4E => "N", 0x4F => "O",
        0x50 => "P", 0x51 => "Q", 0x52 => "R", 0x53 => "S", 0x54 => "T",
        0x55 => "U", 0x56 => "V", 0x57 => "W", 0x58 => "X", 0x59 => "Y",
        0x5A => "Z", 0x20 => "Space",
        0x70 => "F1", 0x71 => "F2", 0x72 => "F3", 0x73 => "F4",
        0x74 => "F5", 0x75 => "F6", 0x76 => "F7", 0x77 => "F8",
        0x78 => "F9", 0x79 => "F10", 0x7A => "F11", 0x7B => "F12",
        _ => return None,
    })
}

#[cfg(windows)]
unsafe extern "system" fn keyboard_hook_proc(
    code: i32, wparam: usize, lparam: isize,
) -> isize {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn CallNextHookEx(hook: *mut c_void, code: i32, wparam: usize, lparam: isize) -> isize;
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    const WM_KEYDOWN: usize = 0x0100;
    const WM_KEYUP: usize = 0x0101;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_SYSKEYUP: usize = 0x0105;
    if code < 0 || lparam == 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    // KBDLLHOOKSTRUCT first field is vkCode.
    let vk = *(lparam as *const u32);
    if matches!(wparam, WM_KEYUP | WM_SYSKEYUP) {
        if let Ok(mut st) = hook_state().lock() { st.down.remove(&vk); }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    if !matches!(wparam, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    // Modifier keys themselves never trigger.
    if matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    if vk == 0x1B { // Esc: overlay is no-activate, PoE has keyboard
        #[link(name = "user32")] extern "system" { fn IsWindowVisible(h: *mut c_void) -> i32; }
        let hwnd = OVERLAY_HWND.load(std::sync::atomic::Ordering::SeqCst) as *mut c_void;
        let (process, _t, pid) = foreground_snapshot();
        let in_poe = process.as_deref().map(|p| p.contains("PathOfExile")).unwrap_or(false)
            || pid == Some(std::process::id());
        if in_poe && !hwnd.is_null() && IsWindowVisible(hwnd) != 0 {
            log("escape hide via hook (no-activate overlay)");
            std::thread::spawn(|| win32_hide("escape hook"));
            return 1;
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    let Some(key) = vk_key_name(vk) else {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };
    let ctrl = GetAsyncKeyState(0x11) < 0;
    let alt = GetAsyncKeyState(0x12) < 0;
    let shift = GetAsyncKeyState(0x10) < 0;
    let (action, tx, ctx, status, repeat) = {
        let Ok(mut st) = hook_state().lock() else {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        };
        let action = hotkeys::match_pressed(&st.bindings, ctrl, alt, shift, key);
        let repeat = !st.down.insert(vk);
        (action, st.tx.clone(), st.ctx.clone(), st.status.clone(), repeat)
    };
    let Some(action) = action else {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };
    if repeat { return 1; } // held key: swallow repeats, fire once
    let (process, title, pid) = foreground_snapshot();
    let allowed = hotkeys::is_allowed_foreground(
        &action, process.as_deref(), title.as_deref(), pid, std::process::id());
    let foreground = format!("{} ({})",
        process.as_deref().unwrap_or("unknown"),
        title.as_deref().unwrap_or("no title"));
    let decision = if allowed { "allowed, swallowed, overlay action sent" }
        else { "ignored outside PoE2, passed through" };
    log(&format!("hotkey event {action:?} ctrl={ctrl} alt={alt} shift={shift} key={key} foreground={foreground} decision={decision}"));
    if let Some(status) = &status {
        if let Ok(mut st) = status.lock() {
            st.record(now_unix(), &format!("{action:?}"), &foreground, decision);
        }
    }
    if !allowed {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    // Show + start work from here, never wait for hidden UI wake.
    // Spawned so the hook callback itself returns fast (Windows
    // removes slow low level hooks).
    {
        let (state, settings_shared) = {
            let st = hook_state().lock().unwrap_or_else(|e| e.into_inner());
            (st.state.clone(), st.settings_shared.clone())
        };
        if let (Some(state), Some(settings_shared)) = (state, settings_shared) {
            let action2 = action.clone();
            std::thread::spawn(move || dispatch_action(action2, &state, &settings_shared));
        } else {
            log("dispatch skipped: shared state not wired yet");
        }
    }
    if let Some(tx) = tx { let _ = tx.send(AppEvent::Action(action)); }
    if let Some(ctx) = ctx { ctx.request_repaint(); }
    1 // swallow: D must not move the character
}

#[cfg(windows)]
fn spawn_windows_input(settings: Settings, status: Arc<Mutex<HotkeyStatus>>,
                       tx: Sender<AppEvent>, state: Arc<Mutex<CheckState>>,
                       settings_shared: Arc<Mutex<Settings>>) {
    {
        let mut st = hook_state().lock().unwrap_or_else(|e| e.into_inner());
        st.bindings = hotkeys::all_bindings(&settings);
        st.tx = Some(tx.clone());
        st.status = Some(status.clone());
        st.state = Some(state);
        st.settings_shared = Some(settings_shared);
        log(&format!("hotkey bindings: {}",
            st.bindings.iter().map(|(b, a)| format!("{}={a:?}", b.label()))
                .collect::<Vec<_>>().join(", ")));
    }
    std::thread::spawn(move || {
        use std::ffi::c_void;
        #[repr(C)]
        struct Msg { hwnd: *mut c_void, message: u32, wparam: usize,
                     lparam: isize, time: u32, pt: [i32; 2], private: u32 }
        #[link(name = "user32")]
        extern "system" {
            fn SetWindowsHookExW(id: i32, proc: unsafe extern "system" fn(i32, usize, isize) -> isize,
                                 module: *mut c_void, thread_id: u32) -> *mut c_void;
            fn PeekMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
            fn TranslateMessage(msg: *const Msg) -> i32;
            fn DispatchMessageW(msg: *const Msg) -> isize;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetModuleHandleW(name: *const u16) -> *mut c_void;
            fn GetLastError() -> u32;
        }
        // Tray on this pumping thread, per tray-icon docs.
        let tray = decode_rgba(include_bytes!("../../assets/icon.png"), 64)
            .and_then(|(rgba, w, h)| tray_icon::Icon::from_rgba(rgba, w, h).ok())
            .and_then(|icon| {
                use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
                let menu = Menu::new();
                let _ = menu.append_items(&[
                    &MenuItem::with_id("open", "Open Vaal Value", true, None),
                    &MenuItem::with_id("settings", "Settings", true, None),
                    &MenuItem::with_id("logfolder", "Open log folder", true, None),
                    &PredefinedMenuItem::separator(),
                    &MenuItem::with_id("quit", "Quit", true, None),
                ]);
                tray_icon::TrayIconBuilder::new().with_icon(icon)
                    .with_tooltip("Vaal Value")
                    .with_menu(Box::new(menu))
                    .with_menu_on_left_click(false)
                    .build().map_err(|e| log(&format!("tray build failed: {e}"))).ok()
            });
        log(if tray.is_some() { "tray icon created on input thread" }
            else { "tray icon FAILED to create" });
        let hook = unsafe {
            SetWindowsHookExW(13, keyboard_hook_proc, GetModuleHandleW(std::ptr::null()), 0)
        };
        if hook.is_null() {
            let err = unsafe { GetLastError() };
            log(&format!("keyboard hook FAILED to install, GetLastError={err}"));
            if let Ok(mut st) = status.lock() {
                st.hook_active = false;
                st.hook_error = format!("GetLastError {err}");
            }
        } else {
            log("keyboard hook installed (WH_KEYBOARD_LL)");
            if let Ok(mut st) = status.lock() { st.hook_active = true; }
        }
        let _tray_alive = tray; // lives for the whole pump loop
        let mut last_tray_menu_ms: u64 = 0;
        loop {
            unsafe {
                let mut msg = Msg { hwnd: std::ptr::null_mut(), message: 0,
                    wparam: 0, lparam: 0, time: 0, pt: [0, 0], private: 0 };
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 1) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            let mut sent = false;
            while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
                if matches!(event, TrayIconEvent::Click { button: MouseButton::Right, .. }) {
                    last_tray_menu_ms = now_ms();
                }
                let mut open = matches!(event,
                    TrayIconEvent::Click { button: MouseButton::Left,
                        button_state: MouseButtonState::Up, .. }
                    | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. });
                if open && now_ms().saturating_sub(last_tray_menu_ms) < 1200 {
                    // Left release right after the tray menu (e.g.
                    // choosing Quit) must not reopen the overlay.
                    log("tray left click suppressed: menu was just open");
                    open = false;
                }
                // No Move/Enter/Leave spam (v0.1.4 log was mostly that).
                if matches!(event, TrayIconEvent::Click { .. }
                    | TrayIconEvent::DoubleClick { .. }) {
                    log(&format!("tray icon event {event:?} open={open}"));
                }
                if open {
                    win32_show("tray click", OVERLAY_SIZE, true);
                    let _ = tx.send(AppEvent::TrayOpen); sent = true;
                }
            }
            while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                last_tray_menu_ms = now_ms();
                log(&format!("tray menu event {}", event.id.as_ref()));
                let msg = match event.id.as_ref() {
                    "open" => Some(AppEvent::TrayOpen),
                    "settings" => Some(AppEvent::TraySettings),
                    "logfolder" => Some(AppEvent::TrayLogFolder),
                    "quit" => Some(AppEvent::TrayQuit),
                    _ => None,
                };
                match &msg {
                    Some(AppEvent::TrayOpen) => win32_show("tray menu open", OVERLAY_SIZE, true),
                    Some(AppEvent::TraySettings) => win32_show("tray menu settings", SETTINGS_SIZE, true),
                    Some(AppEvent::TrayQuit) => {
                        // Fast quit, under 1s: never wait UI/network/search
                        // threads (v0.1.5 log: quit 14:15:07, exit 14:15:30).
                        let t0 = std::time::Instant::now();
                        log("quit requested from tray, fast exit path");
                        if let Ok(st) = hook_state().lock() {
                            if let Some(settings) = &st.settings_shared {
                                let settings = settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
                                let _ = settings.save();
                            }
                        }
                        win32_hide("quit");
                        log(&format!("quit exiting process now elapsed_ms={}", t0.elapsed().as_millis()));
                        // Dropping tray/hook happens with process teardown;
                        // exit directly so no thread can delay it.
                        std::process::exit(0);
                    }
                    _ => {}
                }
                if let Some(msg) = msg { let _ = tx.send(msg); sent = true; }
            }
            if sent {
                if let Ok(st) = hook_state().lock() {
                    if let Some(ctx) = &st.ctx { ctx.request_repaint(); }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });
}

/// Non-Windows dev build: no hook/tray, just keep the UI waking.
#[cfg(not(windows))]
fn spawn_event_pump(_ctx: egui::Context, _tx: Sender<AppEvent>) {
    // No periodic repaint (flicker). State changes request repaints.
}

fn main() -> eframe::Result {
    vaal_core::log::install_panic_hook();
    log(&format!("startup Vaal Value {VERSION}"));
    // Single instance: a second copy would fight the first for the
    // same global hotkeys and tray. Localhost UDP bind as the lock.
    let _instance_lock = match std::net::UdpSocket::bind("127.0.0.1:47821") {
        Ok(sock) => Some(sock),
        Err(e) => {
            log(&format!("another instance already running ({e}), exiting"));
            return Ok(());
        }
    };
    let mut settings = Settings::load();
    if settings.github_repo.trim().is_empty() {
        settings.github_repo = "LeonardoCosta2/vaal-value".into();
    }
    let state = Arc::new(Mutex::new(CheckState::default()));
    let (event_tx, event_rx) = channel::<AppEvent>();
    // Live league list in the background, cached into settings.
    {
        let state = state.clone();
        let cached = settings.leagues_cache.clone();
        std::thread::spawn(move || {
            let (leagues, live) = trade::leagues_with_fallback(&cached);
            lock_state(&state).leagues = leagues.clone();
            if live {
                let mut s = Settings::load();
                s.leagues_cache = leagues;
                s.leagues_updated_unix = now_unix();
                let _ = s.save();
            }
        });
    }
    // Hotkeys + tray on a dedicated Windows input thread with its
    // own message pump and a low level keyboard hook. RegisterHotKey
    // on the eframe main thread (v0.1.1-v0.1.3) depended on the
    // winit loop dispatching WM_HOTKEY while hidden and failed
    // outright when another app owned Ctrl+D: the character moved
    // in game and nothing opened. See spawn_windows_input.
    let hotkey_status: Arc<Mutex<HotkeyStatus>> = Arc::new(Mutex::new(HotkeyStatus::default()));
    let settings_shared: Arc<Mutex<Settings>> = Arc::new(Mutex::new(settings.clone()));
    #[cfg(windows)]
    spawn_windows_input(settings.clone(), hotkey_status.clone(), event_tx.clone(),
                        state.clone(), settings_shared.clone());
    let hotkey_warning = String::new();
    // Update check in the background with a timeout; it used to block
    // startup on the UI thread before the window existed.
    let update_slot: Arc<Mutex<Option<update::Release>>> = Arc::new(Mutex::new(None));
    if settings.check_updates_on_open {
        let slot = update_slot.clone();
        let repo = settings.github_repo.clone();
        std::thread::spawn(move || {
            let release = update::check_github(&repo, VERSION);
            if let Some(r) = &release { log(&format!("update available: {}", r.version)); }
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = release;
        });
    }
    let window_icon = decode_rgba(include_bytes!("../../assets/icon.png"), 64)
        .map(|(rgba, w, h)| egui::IconData { rgba, width: w, height: h });
    let start_in_tray = std::env::args().any(|a| a == "--tray");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(OVERLAY_SIZE)
        .with_position([12.0, 12.0])
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(false)
        .with_always_on_top()
        .with_visible(!start_in_tray)
        .with_title("Vaal Value");
    if let Some(icon) = window_icon { viewport = viewport.with_icon(icon); }
    let options = eframe::NativeOptions { viewport, vsync: true, ..Default::default() };
    // Currency icons download once; textures are created in update().
    let currency_state = state.clone();
    std::thread::spawn(move || {
        let divine = trade::fetch_image_bytes(
            "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencymodvalues.webp");
        let exalted = trade::fetch_image_bytes(
            "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyaddmodtorare.webp");
        let mut st = lock_state(&currency_state);
        st.divine_image = divine;
        st.exalted_image = exalted;
    });
    let mut overlay = OverlayState::default();
    overlay.visible = !start_in_tray;
    overlay.shown_at_ms = now_ms();
    let app = App { settings, state, show_settings: false, settings_tab: "General".into(),
        update_release: None, update_slot, icon: None, skill_icon: None,
        events: event_rx, overlay, quit: false, hotkey_warning,
        divine_icon: None, exalted_icon: None, currency_icons: Default::default(), origin_icons: Default::default(), item_tex: None,
        hotkey_status, settings_shared, visuals_set: false,
        texture_failures: Default::default(), frame_count: 0, frame_window_start_ms: now_ms() };
    let result = eframe::run_native("Vaal Value", options, Box::new(move |cc| {
        #[cfg(windows)]
        {
            // Capture the HWND once; the input thread shows/hides it
            // directly via Win32 without waiting for the hidden UI.
            {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                match cc.window_handle() {
                    Ok(handle) => {
                        if let RawWindowHandle::Win32(win) = handle.as_raw() {
                            OVERLAY_HWND.store(win.hwnd.get() as isize,
                                std::sync::atomic::Ordering::SeqCst);
                            log(&format!("overlay HWND captured: {:#x}", win.hwnd.get()));
                        } else { log("HWND capture: not a Win32 handle"); }
                    }
                    Err(e) => log(&format!("HWND capture failed: {e:?}")),
                }
            }
            // Give the input thread the egui context so a hotkey or
            // tray click can wake a hidden window immediately, and
            // keep waking periodically so queued events are drained
            // even if a repaint request is coalesced while hidden.
            if let Ok(mut st) = hook_state().lock() {
                st.ctx = Some(cc.egui_ctx.clone());
            }
            // No periodic repaint wake: it redrew the whole overlay
            // 2.5x/s forever. Hotkey/tray events request a repaint
            // when they actually change state; checking repaints at
            // 4fps max via request_repaint_after(250ms).
        }
        #[cfg(not(windows))]
        spawn_event_pump(cc.egui_ctx.clone(), event_tx);
        #[cfg(windows)]
        let _ = &event_tx;
        Ok(Box::new(app))
    }));
    log("event loop exited");
    result
}
