//! Vaal Value, Rust native price check overlay for Path of Exile 2.
//! GUI: egui/eframe (native, no Electron, no web wrapper). Tray: tray-icon.
//! Global hotkeys: WH_KEYBOARD_LL hook on a dedicated Win32 thread. Clipboard: arboard. Ctrl+C simulation on
//! Windows: one SendInput batch with scan codes. Autostart on Windows: HKCU Run key via winreg.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use std::sync::{Arc, Mutex};
use vaal_core::parser::{clipboard_content_kind, copy_observation, parse_item, CopyFailure, CopyObservation, Item, Origin};
use vaal_core::pricing::{conversion_text, currency_label, currency_name, estimate_comparable, format_amount, gem_headline, listing_conversion, Estimate, Listing};
use vaal_core::settings::Settings;
use vaal_core::trade::{self, MarketState};
use vaal_core::hotkeys::{self, Action, HotkeyStatus};
use vaal_core::skills;
use vaal_core::socketables;
use vaal_core::uniques::{self, UniqueCandidate, UniqueTrend};
use vaal_core::update;
use vaal_core::log::log;
use vaal_core::overlay::{frame_pacing_ms, search_button_visible, HoverTrigger, MouseLeaveTracker, OverlayState, ToastState};
use vaal_core::design as d;
use std::sync::mpsc::{sync_channel, Receiver};

/// Lock that survives a panicked thread: a poisoned mutex must never
/// take the whole overlay down with it (v0.1.1 crash path).
fn lock_state(state: &Arc<Mutex<CheckState>>) -> std::sync::MutexGuard<'_, CheckState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}
/// Write the Divine rate pair as one snapshot. Either leg
/// missing or invalid keeps the previous pair whole, so
/// header, listing conversion and quick view can never
/// mix a fresh Exalted rate with a stale Chaos rate.
fn set_rate_pair(state: &Arc<Mutex<CheckState>>,
                 divine_in_exalted: f64, chaos_per_divine: f64) {
    if divine_in_exalted > 0.0 && divine_in_exalted.is_finite()
        && chaos_per_divine > 0.0 && chaos_per_divine.is_finite() {
        let mut s = lock_state(state);
        s.divine_rate_exalted = divine_in_exalted;
        s.chaos_per_divine = chaos_per_divine;
    }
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
    TraySettings,
    ReadyToast,
}
/// Coalescing mailbox, not a lossy bounded channel: duplicate
/// state events collapse to the newest one, distinct actions
/// keep order, and TraySettings can never vanish because a
/// burst filled a 32 slot channel. Hard cap 64, drops logged.
type EventMailbox = Arc<Mutex<std::collections::VecDeque<AppEvent>>>;
fn send_event(mailbox: &EventMailbox, event: AppEvent) {
    let mut queue = mailbox.lock().unwrap_or_else(|e| e.into_inner());
    let duplicate = queue.iter().any(|queued| matches!(
        (queued, &event),
        (AppEvent::TraySettings, AppEvent::TraySettings)
        | (AppEvent::ReadyToast, AppEvent::ReadyToast)
        | (AppEvent::Action(Action::Menu), AppEvent::Action(Action::Menu))
        | (AppEvent::Action(Action::PriceCheck),
           AppEvent::Action(Action::PriceCheck))
        | (AppEvent::Action(Action::Expedition),
           AppEvent::Action(Action::Expedition))));
    if duplicate { return; }
    if queue.len() >= 64 {
        // Preserve the newest state event by evicting the
        // oldest non-settings event; never grow unbounded.
        if let Some(pos) = queue.iter().position(|queued|
            !matches!(queued, AppEvent::TraySettings)) {
            queue.remove(pos);
            log("event mailbox full: oldest non-settings event evicted");
        } else {
            log("event mailbox full: event dropped");
            return;
        }
    }
    queue.push_back(event);
}
fn drain_events(mailbox: &EventMailbox) -> Vec<AppEvent> {
    mailbox.lock().unwrap_or_else(|e| e.into_inner())
        .drain(..).collect()
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Messages from the self-update download thread.
enum UpdateEvent {
    Progress(u64, u64),
    Downloaded(std::path::PathBuf),
    Failed(String),
}
// Colors come from vaal_core::design, extracted from the approved
// reference HTML. These aliases are only for settings and chrome.
const BG: egui::Color32 = egui::Color32::from_rgb(0x1d, 0x26, 0x33);
const CARD: egui::Color32 = egui::Color32::from_rgb(0x26, 0x33, 0x4a);
const SOFT_GOLD: egui::Color32 = egui::Color32::from_rgb(0xd8, 0xb4, 0x5a);
const SETTINGS_BORDER: egui::Color32 = egui::Color32::from_rgb(0x34, 0x40, 0x52);
const SETTINGS_BG: egui::Color32 = egui::Color32::from_rgb(0x1d, 0x28, 0x36);
const SETTINGS_SIDEBAR: egui::Color32 = egui::Color32::from_rgb(0x17, 0x21, 0x31);
const SETTINGS_SURFACE: egui::Color32 = egui::Color32::from_rgb(0x20, 0x2b, 0x39);
const SETTINGS_INPUT: egui::Color32 = egui::Color32::from_rgb(0x15, 0x1f, 0x2d);
const SETTINGS_TEXT: egui::Color32 = egui::Color32::from_rgb(0xdc, 0xe0, 0xe8);
const SETTINGS_MUTED: egui::Color32 = egui::Color32::from_rgb(0x92, 0x9e, 0xad);
const SETTINGS_GOLD: egui::Color32 = egui::Color32::from_rgb(0xd9, 0xb6, 0x5a);
const SETTINGS_PURPLE: egui::Color32 = egui::Color32::from_rgb(0xa1, 0x6b, 0xea);
const SETTINGS_SUCCESS: egui::Color32 = egui::Color32::from_rgb(0x78, 0xc9, 0x9a);
const SETTINGS_SIDEBAR_W: f32 = 300.0;
const SETTINGS_COMPACT_SIDEBAR_W: f32 = 262.0;
const SETTINGS_MAIN_PAD_X: f32 = 48.0;
const SETTINGS_MAIN_PAD_Y: f32 = 42.0;
const SETTINGS_COMPACT_PAD_X: f32 = 38.0;
const SETTINGS_COMPACT_PAD_Y: f32 = 32.0;
const SETTINGS_CONTROL_H: f32 = 56.0;
fn settings_wide(width: f32, height: f32) -> bool {
    width >= 1100.0 && height >= 680.0
}
/// Approved Settings geometry: 1280x920 uses a fixed 300
/// sidebar and fills the main column without scrolling.
/// Smaller windows keep the compact 262 sidebar, main scrolls
/// by itself, and sidebar bottom controls stay anchored.
fn settings_geometry(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let wide = settings_wide(width, height);
    let wanted = if wide { SETTINGS_SIDEBAR_W }
        else { SETTINGS_COMPACT_SIDEBAR_W };
    let sidebar_w = wanted.min(width.max(0.0));
    let main_w = (width - sidebar_w).max(0.0);
    let bottom_h = if wide { 164.0 } else { 144.0 };
    let nav_top = if wide { 124.0 } else { 100.0 };
    let bottom_top = (height - bottom_h).max(nav_top);
    let nav_h = (bottom_top - nav_top).max(0.0);
    (sidebar_w, main_w, nav_h, bottom_top)
}
/// Exact Hotkeys row geometry. The label column is reserved
/// before painting, so label length can never move a field.
fn hotkey_row_rects(origin: egui::Pos2, label_w: f32,
                    field_w: f32) -> (egui::Rect, egui::Rect) {
    let label = egui::Rect::from_min_size(origin,
        egui::vec2(label_w, SETTINGS_CONTROL_H));
    let field = egui::Rect::from_min_size(
        egui::pos2(origin.x + label_w + 18.0, origin.y),
        egui::vec2(field_w, SETTINGS_CONTROL_H));
    (label, field)
}
/// Exact self-test row geometry: status owns the right
/// column and the binding text truncates before it.
fn hotkey_status_rects(origin: egui::Pos2, width: f32)
    -> (egui::Rect, egui::Rect) {
    let status_w = 58.0_f32.min(width.max(0.0));
    let text_w = (width - status_w - 12.0).max(0.0);
    (egui::Rect::from_min_size(origin, egui::vec2(text_w, 24.0)),
     egui::Rect::from_min_size(
        egui::pos2(origin.x + width - status_w, origin.y),
        egui::vec2(status_w, 24.0)))
}
fn hotkey_action_label(action: &hotkeys::Action) -> String {
    match action {
        hotkeys::Action::PriceCheck => "Price check".into(),
        hotkeys::Action::PinToggle => "Pin window".into(),
        hotkeys::Action::Wiki => "Wiki".into(),
        hotkeys::Action::Expedition => "Expedition pillar".into(),
        hotkeys::Action::Menu => "Menu".into(),
        hotkeys::Action::ChatCommand(text) => format!("Chat {text}"),
    }
}
const HOTKEY_FIELDS: [(&str, hotkeys::Action); 5] = [
    ("Price check", hotkeys::Action::PriceCheck),
    ("Pin window", hotkeys::Action::PinToggle),
    ("Wiki", hotkeys::Action::Wiki),
    ("Expedition pillar", hotkeys::Action::Expedition),
    ("Menu", hotkeys::Action::Menu),
];
fn hotkey_field_value(settings: &Settings, index: usize) -> &str {
    match index {
        0 => &settings.hotkey_price_check,
        1 => &settings.hotkey_pin,
        2 => &settings.hotkey_wiki,
        3 => &settings.hotkey_expedition,
        _ => &settings.hotkey_menu,
    }
}
fn set_hotkey_field_value(settings: &mut Settings, index: usize,
                          value: String) {
    match index {
        0 => settings.hotkey_price_check = value,
        1 => settings.hotkey_pin = value,
        2 => settings.hotkey_wiki = value,
        3 => settings.hotkey_expedition = value,
        _ => settings.hotkey_menu = value,
    }
}
fn active_binding_labels() -> Vec<(String, String)> {
    ACTIVE_BINDINGS.read()
        .unwrap_or_else(|e| e.into_inner()).clone()
}
/// Apply saved bindings to the live hook without a restart.
/// The callback reads one atomic pointer to a leaked immutable
/// vec, so it still takes no lock and allocates nothing. A
/// replaced vec is intentionally leaked: it is a few small
/// bindings, edits are user paced, and freeing it could race
/// a callback already reading it.
fn apply_hotkey_bindings(settings: &Settings) {
    let bindings = hotkeys::all_bindings(settings);
    *ACTIVE_BINDINGS.write().unwrap_or_else(|e| e.into_inner()) =
        bindings.iter()
            .map(|(b, a)| (b.label(), hotkey_action_label(a)))
            .collect();
    #[cfg(windows)]
    {
        SPACE_WITHOUT_SHIFT_PASSES.store(
            !bindings.iter().any(|(b, _)| !b.shift
                && b.key.eq_ignore_ascii_case("Space")),
            std::sync::atomic::Ordering::SeqCst);
        let ptr = Box::leak(Box::new(bindings));
        HOOK_BINDINGS_PTR.store(ptr,
            std::sync::atomic::Ordering::Release);
    }
    log(&format!("hotkey bindings applied: {}",
        hotkeys::all_bindings(settings).iter()
            .map(|(b, a)| format!("{}={a:?}", b.label()))
            .collect::<Vec<_>>().join(", ")));
}
fn set_hotkey_capture_active(active: bool) {
    #[cfg(windows)]
    HOTKEY_CAPTURE_ACTIVE.store(active,
        std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(windows))]
    let _ = active;
}
const PANEL: egui::Color32 = egui::Color32::from_rgb(0x1b, 0x22, 0x30);
const BORDER: egui::Color32 = egui::Color32::from_rgb(0x4a, 0x3f, 0x28); // moldura mockup
const OVERLAY_SIZE: [f32; 2] = [500.0, 1100.0]; // slightly wider, long mods fit one line (Leonardo 2026-12-26)
const SETTINGS_SIZE: [f32; 2] = [1280.0, 920.0];
// Wide enough that the ready line never wraps/clips
// (Leonardo: toast text looked broken at 304).
const TOAST_SIZE: [f32; 2] = [344.0, 72.0];
/// Hidden startup must be off every monitor, never bottom-right:
/// eframe/winit can present the first frame before the pending
/// ready toast is placed, and at [1500, 900] that frame was the
/// overlay header fragment Leonardo saw (v0.2.0 screenshot).
const HIDDEN_START_POSITION: [f32; 2] = [-10_000.0, -10_000.0];
fn startup_position(open_settings_first: bool) -> [f32; 2] {
    if !open_settings_first { return HIDDEN_START_POSITION; }
    // First-run Settings/Welcome opens centered on the
    // user's screen (Leonardo 2026-12-25), not at a fixed
    // offset. Primary monitor work area, logical points.
    #[cfg(windows)]
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32,
                out: *mut WinRect, win_ini: u32) -> i32;
            fn GetDpiForSystem() -> u32;
        }
        let mut work = WinRect::default();
        // SPI_GETWORKAREA = 0x0030, primary monitor work area.
        if SystemParametersInfoW(0x0030, 0, &mut work, 0) != 0
            && work.right > work.left && work.bottom > work.top {
            let dpi = GetDpiForSystem();
            let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let work_i = vaal_core::overlay::RectI {
                left: work.left, top: work.top,
                right: work.right, bottom: work.bottom };
            let (w, h) = ((SETTINGS_SIZE[0] * scale) as i32,
                          (SETTINGS_SIZE[1] * scale) as i32);
            let (x, y) = vaal_core::overlay::centered_position(work_i, w, h);
            return [x as f32 / scale, y as f32 / scale];
        }
    }
    [280.0, 140.0]
}
/// The root window renders blank whenever neither Settings
/// nor the overlay owns it. The ready toast lives in its own
/// viewport now, so the root parked off-screen behind it can
/// never leak an overlay header fragment or the toast card.
fn root_renders_blank(settings: bool, overlay_visible: bool) -> bool {
    !settings && !overlay_visible
}
/// Settings reveal state machine (Leonardo 2026-12-25: Settings
/// opened as a black screen, then rendered). The shared window
/// still had the overlay or toast size when the old code moved
/// it on screen, so the reveal itself resized the GL surface
/// and DWM showed the freshly cleared, near black backbuffer
/// until the next frame painted Settings at the final size.
/// Now: 1 = final size requested off-screen, this frame still
/// renders at the old size unseen; 2 = warm frame renders
/// Settings at the final size off-screen and presents it;
/// 3 = reveal is move only, the presented frame already holds
/// Settings at the exact size, so nothing black can show.
fn settings_pending_next(pending: u8) -> u8 {
    match pending { 1 => 2, 2 => 3, 3 => 3, _ => 0 }
}
/// Reveal only once a warm frame has presented at the final
/// logical size. The timeout never strands Settings hidden if
/// a clamped work area or a DPI rounding keeps the reported
/// size a hair off the expected one: by then several warm
/// frames have presented anyway, still move only.
fn settings_reveal_ready(pending: u8, screen: [f32; 2],
                         expected: [f32; 2], waited_ms: u64) -> bool {
    pending == 3 && ((screen[0] - expected[0]).abs() <= 1.5
        && (screen[1] - expected[1]).abs() <= 1.5
        || waited_ms > 600)
}
/// Shared settings-open truth for the input thread: Shift+Space
/// dispatch must resize to overlay when closing and to settings
/// when opening. Blindly win32_show(SETTINGS) on every Menu press
/// left the window settings-sized while UI toggled back to the
/// overlay, and tray/gear had no shared state (Leonardo v0.1.43:
/// settings would not open).
static SETTINGS_OPEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// External close request only (watcher mouse leave, click
/// outside, Esc hook): the HWND already moved off-screen and
/// the next UI frame must clear the search, close the quick
/// preview and present one blank frame before the real hide.
/// The final SW_HIDE never sets this, or a late frame would
/// resurrect the window off-screen. Cleared by win32_show and
/// by a fresh check so a fast reopen wins.
static OVERLAY_FORCE_HIDE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Generation whose fresh clipboard text parsed as a real
/// item and may show the overlay. Ctrl+D itself never shows
/// anything: no item under the mouse means total silence.
static PRICE_CHECK_ITEM_READY: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static PRICE_CHECK_PRESS_SEQ: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static OVERLAY_SURFACE_OPEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// UI acknowledgement for a tray/Menu Settings wake: bumped
/// when the UI frame actually processes the event. The wake
/// retries until this moves, so a wake the invisible
/// viewport swallowed can never strand Settings unopened
/// (Leonardo log 2026-12-25 22:52:44Z, three tray clicks,
/// no ui received event line at all).
static SETTINGS_WAKE_ACK: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
/// Mouse-leave watcher state, written by the UI frame and read
/// by a background Win32 thread. The UI must never repaint just
/// to poll the cursor: Leonardo still saw ~10% CPU idle on
/// v0.4.10, and the PC log showed repaint causes at the poll
/// lines. The watcher polls GetCursorPos itself and wakes the
/// UI once, only when it actually hides the overlay.
static OVERLAY_WATCH_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static OVERLAY_WATCH_EXEMPT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static OVERLAY_WATCH_RESET: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
/// Pinned overlay (Ctrl held 2s, or Ctrl+Alt+D): the watcher
/// thread closes it on a click outside, X and Esc also close
/// it (Leonardo 2026-12-28). Published by the UI
/// frame, read by the watcher; mouse-leave stays exempt.
static OVERLAY_PINNED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Cursor over the quick view compare panel: clicking there
/// is not clicking outside the overlay, so the pinned
/// click-outside close must not fire from the compare panel.
static COMPARE_PANEL_HOVERED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Quick view open, published by the UI for the Esc hook:
/// with the quick view up, the first Esc closes only it and
/// the overlay stays; a second Esc closes the overlay
/// (Leonardo 2026-12-27). The hook swaps this to false when
/// it takes the first Esc, so a fast second Esc (or the UI
/// frame not having consumed the request yet) still closes
/// the overlay instead of being eaten by the quick view.
static COMPARE_OPEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Esc hook asked the UI to close only the quick view.
static COMPARE_CLOSE_REQUEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SETTINGS_ESCAPE_REQUEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
fn escape_closes_compare_first(compare_open: bool, settings_open: bool) -> bool {
    compare_open && !settings_open
}
/// Ctrl down/up while a surface is up (Leonardo hold Ctrl to
/// keep the overlay, release closes it): the hook sets this
/// and wakes the UI, and that frame skips frame pacing so
/// arming on press and closing on release feel immediate
/// instead of waiting out the 250ms input-less pacing sleep.
static CTRL_TRANSITION_WAKE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// A filter edit whose visual (checkbox, name color) was
/// already painted earlier in the same frame: the repaint
/// that shows it must skip pacing, or it sleeps out the
/// 250ms input-less period and the click feels laggy
/// (Leonardo 2026-12-25, clicking the mod name).
static INTERACTION_WAKE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
fn wake_interaction(ui: &egui::Ui) {
    INTERACTION_WAKE.store(true, std::sync::atomic::Ordering::SeqCst);
    ui.ctx().request_repaint();
}
/// Toggle on mouse press, not release: clicked() waits for
/// the button to come back up, which read as a delay on
/// the mod name (Leonardo 2026-12-25).
fn pressed_down(ui: &egui::Ui, resp: &egui::Response) -> bool {
    resp.contains_pointer()
        && ui.input(|i| i.pointer.primary_pressed())
}
/// Frame cost diagnostic: total update() milliseconds in the
/// current 1s window, logged beside fps so idle CPU claims are
/// measured, not guessed (Leonardo PC log root cause).
static FRAME_MS_ACCUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
const TEXT: egui::Color32 = egui::Color32::from_rgb(230, 226, 214);
const MUTED: egui::Color32 = egui::Color32::from_rgb(179, 175, 163);
const GREEN: egui::Color32 = egui::Color32::from_rgb(158, 230, 174);

/// Eye hover compare state: which listing, our item snapshot, eye
/// rect inside the overlay, generation guard.
#[derive(Clone)]
struct CompareData {
    generation: u64,
    /// Increments every eye open or switch so the quick
    /// scroll always starts at the top, art and stats
    /// visible, never at a retained offset.
    open_seq: u64,
    item: Item,
    listing: Listing,
}

/// Expedition pillar scan state, isolated from item price check.
#[derive(Clone, Default)]
struct ExpeditionState {
    rewards: Vec<vaal_core::expedition::PillarReward>,
    status: String,
    checking: bool,
    /// Own generation, separate from the item search: hiding
    /// the panel mid-scan bumps the item generation through
    /// clear_search, and that must not stale a Verisium scan
    /// Alt+E can reopen. Ctrl+D and a fresh scan invalidate
    /// this generation instead.
    generation: u64,
    /// Pill stage and partial-list honesty (Leonardo
    /// 2026-12-27): partial means more rewards may hide
    /// below the fold, best label reads BEST VISIBLE and
    /// Alt+E after a manual scroll merges the next read.
    stage: vaal_core::expedition::ScanStage,
    partial: bool,
}

#[derive(Clone, Default)]
struct CheckState {
    // Arc so the per-frame UI snapshot is pointer clones:
    // deep-cloning item + 10 listings + leagues every frame
    // capped scroll below 60fps (Leonardo 2026-12-25).
    item: Option<Arc<Item>>,
    estimate: Option<Estimate>,
    listings: Arc<Vec<Listing>>,
    search_total: u64,
    search_id: String,
    market: Option<MarketState>,
    status: String,
    why_open: bool,
    pinned: bool,
    unmapped: Vec<String>,
    item_image: Option<Arc<Vec<u8>>>,
    /// Official listing or candidate art already painted for
    /// this generation. A late page fallback must never paint
    /// over it with weaker identity proof.
    item_art_official: bool,
    skill_image: Option<Vec<u8>>,
    skill_image_for: String,
    /// True while the granted-skill icon fetch is in flight, so
    /// the UI keeps repainting until the texture can be created.
    /// Without this the icon arrived after the search finished,
    /// the overlay went idle at 0fps, and Grants Skill showed
    /// text only (Purity of Ice screenshot).
    skill_image_pending: bool,
    skill_image_pending_since_ms: u64,
    divine_image: Option<Vec<u8>>,
    exalted_image: Option<Vec<u8>>,
    leagues: Arc<Vec<String>>,
    generation: u64,
    checking: bool,
    checked_at_unix: i64,
    /// True once a trade search was attempted for this item,
    /// success or failure. Search must not reappear after a
    /// failed attempt until a filter edit: checked_at stays 0
    /// on failure, so the old visibility rule resurfaced the
    /// button and hover re-fired the identical query every
    /// second into a GGG 429 (PC log 2026-12-25 23:40Z,
    /// Exceptional Barbed Bracers 400 x4 then 429 x8).
    search_attempted: bool,
    currency_images: std::collections::HashMap<String, Vec<u8>>,
    /// Listing item icon bytes by URL for the compare panel, capped.
    listing_images: std::collections::HashMap<String, Vec<u8>>,
    /// Specific socketable icon bytes by exact name (Betrayal of
    /// Aldur etc.), never the generic rune art for a named rune.
    socketable_images: std::collections::HashMap<String, Vec<u8>>,
    /// Granted skill descriptions by skill name for quick
    /// view skill icon hover, real page text only.
    skill_descriptions: Arc<std::collections::HashMap<String, String>>,
    /// Item icon bytes by base (unique: by name). A zero-result
    /// search or a failed icon fallback keeps the known correct
    /// art instead of an empty error-looking box.
    item_icon_cache: std::collections::HashMap<String, Vec<u8>>,
    /// Listings fetched for the estimate sample (up to 20).
    sample_fetched: usize,
    /// A fetch or exchange page failed beside landed pages:
    /// status must say the sample is incomplete.
    sample_incomplete: bool,
    similar: bool,
    currency_price: Option<(f64, String)>,
    /// Rate pair from one snapshot, always written together:
    /// a fresh Exalted leg beside a stale Chaos leg broke
    /// conversion on Steel Panorama 2026-12-30.
    divine_rate_exalted: f64,
    chaos_per_divine: f64,
    /// Some while the overlay shows the Expedition pillar scan
    /// instead of an item price check.
    expedition: Option<Arc<ExpeditionState>>,
    expedition_generation: u64,
    /// Unidentified unique chooser: every unique on this base
    /// from the official index, with official art + trend.
    unique_candidates: Arc<Vec<UniqueCandidate>>,
    unique_images: std::collections::HashMap<String, Vec<u8>>,
    /// 7-day price trend of the identified/chosen unique.
    unique_trend: Option<UniqueTrend>,
}

/// Bounded insert for icon byte caches: disk cache reloads
/// evicted art, RAM never grows without limit in a tray app
/// that runs for days (memory minimum, Leonardo 2026-12-25).
const MAX_CACHED_ICON_BYTES: usize = 1024 * 1024;
const MAX_ICON_CACHE_ENTRIES: usize = 32;
const MAX_TEXTURE_CACHE_ENTRIES: usize = 32;
const MAX_ICON_CACHE_BYTES: usize = 2 * 1024 * 1024;
fn insert_bounded(map: &mut std::collections::HashMap<String, Vec<u8>>,
                  key: String, bytes: Vec<u8>) {
    if !vaal_core::trade::is_art_image_bytes(&bytes)
        || bytes.len() > MAX_CACHED_ICON_BYTES || key.len() > 2048 {
        return;
    }
    // Entry count alone was not a memory bound: 192 icons at
    // 512 KiB could retain ~96 MiB per map. Enforce both the
    // entry and total-byte budgets; disk cache reloads evicted
    // art, so clearing a full map costs no correctness.
    let replaced = map.get(&key).map(|b| b.len()).unwrap_or(0);
    let total: usize = map.values().map(|b| b.len()).sum();
    if (!map.contains_key(&key) && map.len() >= MAX_ICON_CACHE_ENTRIES)
        || total - replaced + bytes.len() > MAX_ICON_CACHE_BYTES {
        map.clear();
        map.shrink_to_fit();
    }
    map.insert(key, bytes);
}
fn insert_texture_bounded(
    map: &mut std::collections::HashMap<String, egui::TextureHandle>,
    key: String, tex: egui::TextureHandle,
) {
    if key.len() > 2048 { return; }
    if !map.contains_key(&key) && map.len() >= MAX_TEXTURE_CACHE_ENTRIES {
        // Evict a small batch, never the whole map: embedded
        // currency art shares this cache and a full clear
        // could erase it for the rest of the session.
        let evict: Vec<String> = map.keys().take(8).cloned().collect();
        for old in evict { map.remove(&old); }
    }
    map.insert(key, tex);
}
fn art_bytes_hash(bytes: &[u8]) -> u64 {
    // Bounded sample: this runs in frame texture checks.
    // Full hashing every resident icon each frame could
    // churn megabytes for a decode shortcut.
    let mut hash: u64 = 0xcbf29ce484222325;
    let mid = bytes.len() / 2;
    let ranges = [
        0..bytes.len().min(4096),
        mid.saturating_sub(2048)..(mid + 2048).min(bytes.len()),
        bytes.len().saturating_sub(4096)..bytes.len(),
    ];
    for range in ranges {
        for byte in &bytes[range] {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash ^ bytes.len() as u64
}
fn remember_texture_failure(
    failures: &mut std::collections::HashSet<String>, key: String,
) {
    if key.len() > 2048 { return; }
    if !failures.contains(&key) && failures.len() >= 128 {
        failures.clear();
        failures.shrink_to_fit();
    }
    failures.insert(key);
}
/// Hard cap on concurrent check/scan workers. Repeated hotkeys
/// or Search-hover re-entry must coalesce/drop, never queue an
/// unbounded stack of threads waiting on the trade mutex.
static WORK_IN_FLIGHT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
struct WorkPermit;
impl WorkPermit {
    fn try_acquire() -> Option<Self> {
        let mut current = WORK_IN_FLIGHT.load(std::sync::atomic::Ordering::SeqCst);
        loop {
            if current >= 2 { return None; }
            match WORK_IN_FLIGHT.compare_exchange_weak(
                current, current + 1,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst) {
                Ok(_) => return Some(Self),
                Err(next) => current = next,
            }
        }
    }
}
impl Drop for WorkPermit {
    fn drop(&mut self) {
        WORK_IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        run_pending_intent();
    }
}
/// Newest price-check intent while both workers are busy.
/// The old behavior dropped the newest Ctrl+D or re-search
/// and kept finishing work nobody wanted any more. One slot,
/// newest replaces older, a freed worker runs it at once.
struct PendingIntentSlot {
    job: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
impl PendingIntentSlot {
    const fn new() -> Self { Self { job: Mutex::new(None) } }
    fn replace(&self, job: Box<dyn FnOnce() + Send>) -> bool {
        let mut slot = self.job.lock()
            .unwrap_or_else(|e| e.into_inner());
        let replaced = slot.is_some();
        *slot = Some(job);
        replaced
    }
    fn take(&self) -> Option<Box<dyn FnOnce() + Send>> {
        self.job.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
    fn clear(&self) {
        *self.job.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}
static PENDING_INTENT: PendingIntentSlot = PendingIntentSlot::new();
fn queue_pending_intent(label: &str, job: Box<dyn FnOnce() + Send>) {
    let replaced = PENDING_INTENT.replace(job);
    log(&format!(
        "pending intent queued label={label} replaced_older={replaced}"));
}
fn run_pending_intent() {
    if let Some(job) = PENDING_INTENT.take() {
        log("pending intent running, worker freed");
        std::thread::spawn(job);
    }
}
fn clear_pending_intent() { PENDING_INTENT.clear(); }
/// One Expedition scan at a time. Spamming Alt+E used to start
/// a second concurrent scan: it blanked the rewards back to
/// checking, hid and re-showed the overlay for its capture
/// (close/reopen flicker), doubled exchange POSTs into a 429,
/// and the survivor priced from stale poe.ninja (Leonardo
/// 2026-12-25). Extra presses while a scan runs coalesce into
/// that scan and touch nothing.
static EXPEDITION_IN_FLIGHT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
struct ExpeditionPermit;
impl ExpeditionPermit {
    fn is_running() -> bool {
        EXPEDITION_IN_FLIGHT.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn try_acquire() -> Option<Self> {
        if EXPEDITION_IN_FLIGHT.swap(true, std::sync::atomic::Ordering::SeqCst) {
            None
        } else { Some(Self) }
    }
}
impl Drop for ExpeditionPermit {
    fn drop(&mut self) {
        EXPEDITION_IN_FLIGHT.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}
struct BoolGuard(&'static std::sync::atomic::AtomicBool);
struct CountGuard(&'static std::sync::atomic::AtomicUsize);
impl Drop for CountGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}
#[cfg(windows)]
static DISPATCH_IN_FLIGHT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
impl Drop for BoolGuard {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}
static CHAT_MACRO_RUNNING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
fn spawn_chat_command(text: String) {
    if CHAT_MACRO_RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    if std::thread::Builder::new().spawn(move || {
        let _guard = BoolGuard(&CHAT_MACRO_RUNNING);
        send_chat_command(&text);
    }).is_err() {
        CHAT_MACRO_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
        log("chat command spawn failed");
    }
}

impl CheckState {
    /// Drop the last search entirely (Leonardo 2026-12-25:
    /// opening Settings flashed the previous item, proof it
    /// was still loaded behind). Generation bumps so an
    /// in-flight result can never land after the clear.
    /// League, Divine rate and reusable art caches stay.
    fn clear_search(&mut self) {
        self.generation += 1;
        self.item = None; self.estimate = None;
        self.listings = Arc::new(Vec::new()); 
        self.search_total = 0; self.search_id.clear();
        self.market = None; self.status.clear();
        self.why_open = false; self.pinned = false;
        self.unmapped.clear(); self.unmapped.shrink_to_fit();
        self.item_image = None; self.item_art_official = false; self.skill_image = None;
        self.skill_image_for.clear(); self.skill_image_pending = false;
        self.checking = false; self.checked_at_unix = 0;
        self.search_attempted = false;
        self.listing_images.clear(); self.listing_images.shrink_to_fit();
        self.sample_fetched = 0; self.sample_incomplete = false; self.similar = false;
        self.currency_price = None;
        // A Verisium scan still pricing survives a hide:
        // mouse leave or Esc used to clear it and bump the
        // generation, then Alt+E coalesced into the running
        // scan and showed nothing for tens of seconds
        // (Leonardo log 2026-12-28, scans of 33s, 11.7s and
        // 21.3s). Alt+E reopens this same scan. A finished
        // scan clears as before, so two pillars never mix.
        if !self.expedition.as_ref().is_some_and(|e| e.checking) {
            self.expedition = None;
        }
        self.unique_candidates = Arc::new(Vec::new());
        self.unique_images.clear(); self.unique_images.shrink_to_fit();
        self.unique_trend = None;
    }
    /// Per-frame UI snapshot without image byte caches: cloning
    /// every cached icon Vec each frame churned megabytes and
    /// read as drag lag. Textures live on App, bytes stay here.
    fn ui_snapshot(&self) -> CheckState {
        CheckState {
            item: self.item.clone(), estimate: self.estimate.clone(),
            listings: self.listings.clone(),
            search_total: self.search_total,
            search_id: self.search_id.clone(), market: self.market.clone(),
            status: self.status.clone(), why_open: self.why_open,
            unmapped: self.unmapped.clone(),
            skill_image_pending: self.skill_image_pending,
            generation: self.generation,
            checking: self.checking, checked_at_unix: self.checked_at_unix,
            search_attempted: self.search_attempted,
            currency_price: self.currency_price.clone(),
            divine_rate_exalted: self.divine_rate_exalted,
            chaos_per_divine: self.chaos_per_divine,
            expedition: self.expedition.clone(),
            expedition_generation: self.expedition_generation,
            unique_candidates: self.unique_candidates.clone(),
            unique_trend: self.unique_trend.clone(),
            ..Default::default()
        }
    }
}

struct App {
    settings: Settings,
    state: Arc<Mutex<CheckState>>,
    show_settings: bool,
    /// Ready toast in its own viewport and window (Leonardo
    /// 2026-12-27): pending waits for PoE2 foreground, showing
    /// runs its own 4s timer bottom center on the game
    /// monitor, and neither state marks the overlay visible
    /// or resizes the overlay root surface.
    toast: ToastState,
    /// Settings show deferred until Settings itself has
    /// presented a warm frame at the final size off-screen:
    /// see settings_pending_next. Revealing earlier flashed
    /// the previous item search still in the shared window
    /// framebuffer, and resizing on screen flashed black
    /// (Leonardo 2026-12-25).
    settings_show_pending: u8,
    /// Final logical size the warm frame must present at,
    /// and when the open started, for the reveal gate.
    settings_expected_size: [f32; 2],
    settings_pending_since_ms: u64,
    /// Close clears the drawing itself (Leonardo 2026-12-25:
    /// researching another item first pulled the previous
    /// item image with its marked mods, then updated). The
    /// shared window framebuffer keeps the last item until a
    /// cleared frame presents, so a close moves off-screen,
    /// paints one blank frame (1), then really hides (2).
    clear_frame_pending: u8,
    settings_tab: String,
    settings_save: vaal_core::settings::SaveDebounce,
    hotkey_capture: Option<usize>,
    hotkey_capture_error: String,
    update_release: Option<update::Release>,
    update_slot: Arc<Mutex<Option<update::UpdateCheck>>>,
    /// Self-update (Leonardo): one click downloads the GitHub
    /// installer, installs silently in place and restarts.
    update_rx: Option<Receiver<UpdateEvent>>,
    update_status: String,
    update_progress: Option<(u64, u64)>,
    update_checking: bool,
    last_update_check_ms: u64,
    icon: Option<egui::TextureHandle>,
    skill_icon: Option<(String, egui::TextureHandle)>,
    divine_icon: Option<egui::TextureHandle>,
    exalted_icon: Option<egui::TextureHandle>,
    currency_icons: std::collections::HashMap<String, egui::TextureHandle>,
    origin_icons: std::collections::HashMap<String, egui::TextureHandle>,
    essence_icons: std::collections::HashMap<String, egui::TextureHandle>,
    item_tex: Option<(Arc<Vec<u8>>, egui::TextureHandle)>,
    events: EventMailbox,
    overlay: OverlayState,
    quit: bool,
    hotkey_warning: String,
    hotkey_status: Arc<Mutex<HotkeyStatus>>,
    settings_shared: Arc<Mutex<Settings>>,
    visuals_set: bool,
    texture_failures: std::collections::HashSet<String>,
    compare: Option<Arc<CompareData>>,
    compare_panel_hovered: bool,
    /// Quick view opens only by clicking the eye (Leonardo
    /// 2026-12-27): hover just turns the eye white, it never
    /// opens the panel. Once clicked it stays until the same
    /// eye is clicked again or a new check starts.
    compare_pinned: bool,
    compare_last_size: [f32; 2],
    /// Editable item copy cached across frames keyed by the
    /// state Arc pointer: cloning the whole item (every mod
    /// string) each frame capped scroll below 60fps.
    edit_cache: Option<(Arc<Item>, Item)>,
    compare_last_pos: [f32; 2],
    marker_last_gen: u64,
    /// Native marker fade start and Win32 handles kept
    /// for the fade steps and cleanup. Handles are isize
    /// so the struct stays platform neutral, 0 is none.
    marker_fade_start: Option<std::time::Instant>,
    marker_native_hwnd: isize,
    marker_native_dc: isize,
    marker_native_bitmap: isize,
    marker_native_old_bitmap: isize,
    marker_native_pos: [i32; 2],
    marker_native_size: [i32; 2],
    /// Price list band rect in overlay-local coordinates,
    /// measured every overlay frame. Quick view opens top
    /// aligned with this band at exactly its height.
    listing_band_rect: Option<egui::Rect>,
    /// Mods band rect in overlay-local coordinates,
    /// measured every overlay frame. Gear quick view top
    /// may rise only to halfway through this band.
    mods_band_rect: Option<egui::Rect>,
    compare_open_seq: u64,
    listing_icons: std::collections::HashMap<String, egui::TextureHandle>,
    socketable_icons: std::collections::HashMap<String, egui::TextureHandle>,
    unique_icons: std::collections::HashMap<String, egui::TextureHandle>,
    art_texture_hashes: std::collections::HashMap<String, u64>,
    filters_dirty: bool,
    filters_dirty_generation: u64,
    /// Waystone explicit mods start collapsed behind the
    /// "N modifiers" row; expanding is per checked waystone, a
    /// new waystone starts collapsed again (Leonardo compact).
    waystone_mods_expanded: bool,
    waystone_mods_key: String,
    /// Travel to Hideout click state: one POST in flight at a
    /// time, status line beside the button, per listing.
    travel_status: String,
    travel_listing_id: String,
    travel_rx: Option<Receiver<Result<bool, String>>>,
    /// Search button hover edge: entering it searches once,
    /// no click needed, never repeats while hovering.
    search_hover: HoverTrigger,
    mouse_leave: MouseLeaveTracker,
    dragging_header: bool,
    editing_filter: bool,
    /// Editable Sockets number in the header label row
    /// (Leonardo: click the number and type, like EE2).
    /// Keyed by the item Arc so a new check reseeds it from
    /// the item socket count; typing sets the min filter.
    socket_input: String,
    socket_input_for: Option<Arc<Item>>,
    socket_editing: bool,
    /// Gem Level, Quality and Sockets min filter inputs:
    /// born filled at the protection thresholds, blank is
    /// Any. Keyed by item Arc like sockets.
    gem_level_input: String,
    gem_quality_input: String,
    gem_sockets_input: String,
    gem_level_input_for: Option<Arc<Item>>,
    gem_level_editing: bool,
    frame_count: u64,
    frame_window_start_ms: u64,
    last_frame_start_ms: u64,
    /// Open in Trade hold: overlay stays pinned until PoE is
    /// foreground again. saw_away arms the release, so the
    /// browser still opening does not release it instantly.
    trade_hold: vaal_core::overlay::TradeHold,
    login_rx: Option<Receiver<Result<(String, String), String>>>,
    login_status: String,
    login_paste: String,
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Simulate Ctrl+C so the game copies the hovered item, then read clipboard.
fn clipboard_text() -> Option<String> {
    // Item copy text is a few KiB. Never parse/log an unbounded
    // clipboard payload if another app put megabytes there.
    arboard::Clipboard::new().and_then(|mut c| c.get_text()).ok()
        .filter(|text| text.len() <= 64 * 1024)
}
/// Copy hovered item while PoE2 is STILL foreground. v0.1.6 showed
/// the overlay and took foreground first, so simulated Ctrl+C went
/// to our own window and clipboard never changed: both checks priced
/// the stale Marchioness from the previous Exiled Exchange copy.
/// Now: write a unique sentinel, simulate Ctrl+C with retries, and
/// accept only valid item text different from the sentinel. The
/// overlay is shown only after this returns.
#[cfg(windows)]
fn physical_ctrl_held() -> bool {
    CTRL_HELD_HOOK.load(std::sync::atomic::Ordering::SeqCst)
}
#[cfg(not(windows))]
fn physical_ctrl_held() -> bool { false }
fn copy_hovered_item() -> Result<String, CopyFailure> {
    // Approved 2026-12-30: specific cause per failure, bounded
    // retry in this worker only. No polling loop, hook never
    // held, old clipboard text never priced.
    let mut last_failure = CopyFailure::NoFresh;
    for attempt in 0..3u32 {
        if attempt == 1 {
            // Short wait for the next game frame, then focus
            // is confirmed again below before any Ctrl+C.
            std::thread::sleep(std::time::Duration::from_millis(70));
        }
        if attempt == 2 {
            // Final attempt waits for Ctrl release, the chat
            // link case, then sends one clean Ctrl+C.
            for _ in 0..16 {
                if !physical_ctrl_held() { break; }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            log("clipboard copy final retry after ctrl release wait");
        }
        #[cfg(windows)]
        {
            return_foreground_to_poe();
            let (class, process, title) = foreground_fast();
            if class != hotkeys::Foreground::Poe2 {
                last_failure = CopyFailure::PoeFocus;
                log(&format!("clipboard copy attempt={attempt} cause=poe_focus foreground={} ({}) seq_before=0 seq_after=0 kind=none result=not_sent",
                    process.as_deref().unwrap_or("?"),
                    title.as_deref().unwrap_or("?")));
                continue;
            }
        }
        // Fresh sentinel per attempt: a chat text overwrite on
        // attempt one must not mask the retry result.
        let sentinel = format!("VaalValue-copy-probe-{}-{attempt}", now_ms());
        let mut wrote = false;
        for _ in 0..3 {
            wrote = arboard::Clipboard::new()
                .and_then(|mut c| c.set_text(sentinel.clone())).is_ok();
            if wrote { break; }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        #[cfg(windows)]
        let seq_before = clipboard_sequence_number();
        #[cfg(not(windows))]
        let seq_before = 0u32;
        if !wrote {
            last_failure = CopyFailure::ClipboardBusy;
            log(&format!("clipboard copy attempt={attempt} cause=clipboard_busy foreground=poe2 seq_before={seq_before} seq_after={seq_before} kind=sentinel result=write_failed"));
            continue;
        }
        #[cfg(windows)]
        {
            // One clean SendInput batch with scan codes.
            // Physical Ctrl already held from Ctrl+D: tap
            // only C, never toggle his modifier. Not held:
            // Ctrl down, C down, C up, Ctrl up in one batch.
            const VK_C: u16 = 0x43;
            let physical_ctrl = physical_ctrl_held();
            let keys: &[(u16, bool)] = if physical_ctrl {
                &[(VK_C, false), (VK_C, true)]
            } else {
                &[(VK_CONTROL, false), (VK_C, false),
                  (VK_C, true), (VK_CONTROL, true)]
            };
            let sent = send_key_batch(keys);
            log(&format!("clipboard copy attempt={attempt} ctrl_c_batch sent={sent}/{} physical_ctrl={physical_ctrl}",
                keys.len()));
            if sent as usize != keys.len() {
                last_failure = CopyFailure::PoeFocus;
                continue;
            }
        }
        let mut observation = CopyObservation::NoFresh;
        let mut kind = "sentinel";
        let mut chars = 0usize;
        #[cfg(windows)]
        let mut seq_after = seq_before;
        #[cfg(not(windows))]
        let seq_after = seq_before;
        for poll in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(
                if poll == 0 { 60 } else { 40 }));
            #[cfg(windows)]
            { seq_after = clipboard_sequence_number(); }
            let text = clipboard_text();
            kind = clipboard_content_kind(&sentinel, text.as_deref());
            chars = text.as_deref().map(str::len).unwrap_or(0);
            observation = copy_observation(&sentinel, text.as_deref(),
                                           seq_before, seq_after);
            if observation == CopyObservation::Fresh {
                log(&format!("clipboard copy ok attempt={attempt} poll={poll} chars={chars} seq_before={seq_before} seq_after={seq_after} kind=item result=fresh"));
                return Ok(text.unwrap());
            }
            if observation == CopyObservation::ChatText { break; }
            // Sequence unchanged and still sentinel: keep the
            // short bounded wait for a slow game frame.
            if seq_after != seq_before && kind != "sentinel" { break; }
        }
        last_failure = match observation {
            CopyObservation::ChatText => CopyFailure::ChatText,
            _ => CopyFailure::NoFresh,
        };
        #[cfg(windows)]
        {
            let (process, title, _) = foreground_snapshot();
            log(&format!("clipboard copy attempt={attempt} cause={} foreground={} ({}) seq_before={seq_before} seq_after={seq_after} kind={kind} chars={chars} result=retry",
                last_failure.label(), process.as_deref().unwrap_or("?"),
                title.as_deref().unwrap_or("?")));
        }
        #[cfg(not(windows))]
        log(&format!("clipboard copy attempt={attempt} cause={} seq_before={seq_before} seq_after={seq_after} kind={kind} chars={chars} result=retry",
            last_failure.label()));
    }
    log(&format!("clipboard copy failed cause={} attempts=3", last_failure.label()));
    Err(last_failure)
}

fn begin_fresh_check(state: &Arc<Mutex<CheckState>>) -> u64 {
    let mut s = lock_state(state);
    // No last known price survives an item change. An error
    // on the new item must never paint the old Suggested.
    s.generation += 1;
    s.checking = true;
    s.checked_at_unix = 0;
    s.search_attempted = false;
    s.item = None; s.estimate = None; s.listings = Arc::new(Vec::new()); 
    s.search_total = 0;
    s.listing_images.clear(); s.listing_images.shrink_to_fit();
    s.unique_images.clear(); s.unique_images.shrink_to_fit();
    s.search_id.clear(); s.market = None; s.unmapped.clear();
    s.skill_image = None; s.skill_image_for.clear();
    s.skill_image_pending = false; s.sample_fetched = 0; s.sample_incomplete = false;
    s.similar = false; s.currency_price = None; s.item_image = None; s.item_art_official = false;
    // Ctrl+D supersedes a running Verisium scan: its late
    // result must never replace the item panel.
    s.expedition_generation += 1;
    s.expedition = None;
    s.unique_candidates = Arc::new(Vec::new());
    s.unique_trend = None;
    s.status = "Waiting for trade response...".into();
    s.generation
}
fn is_current(state: &Arc<Mutex<CheckState>>, generation: u64) -> bool {
    lock_state(state).generation == generation
}
fn is_current_expedition(state: &Arc<Mutex<CheckState>>,
                         generation: u64) -> bool {
    let s = lock_state(state);
    s.expedition_generation == generation
        && s.expedition.as_ref().is_some_and(|e| e.generation == generation)
}


static LAST_CTRL_D_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Cursor at the Ctrl+D press, captured in dispatch before the
/// clipboard copy. win32_show used to read GetCursorPos after
/// copy_hovered_item (70ms minimum, up to ~1s on retries), so
/// moving the mouse toward where the overlay was expected
/// flipped the stash/merchant side intermittently (Leonardo
/// 2026-12-25). The press position is the hovered item.
static CTRL_D_CURSOR_X: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MIN);
static CTRL_D_CURSOR_Y: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static CTRL_D_CURSOR_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[derive(Clone, Copy)]
struct InventoryMarker {
    generation: u64,
    geometry: vaal_core::overlay::InventoryMarkerGeometry,
    monitor: vaal_core::overlay::RectI,
    cursor: (i32, i32),
    scale: f32,
}
static INVENTORY_MARKER: std::sync::Mutex<Option<InventoryMarker>> =
    std::sync::Mutex::new(None);
static INVENTORY_MARKER_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
/// Native layered marker window handle, 0 when none.
/// Written by the UI thread that creates it, read by any
/// thread clearing the marker so it can hide the window
/// at once, for example before a Verisium screenshot.
static INVENTORY_MARKER_HWND: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);
fn clear_inventory_marker() {
    if let Ok(mut marker) = INVENTORY_MARKER.lock() {
        *marker = None;
    }
    #[cfg(windows)]
    {
        let hwnd = INVENTORY_MARKER_HWND.load(
            std::sync::atomic::Ordering::SeqCst);
        if hwnd != 0 {
            #[link(name = "user32")]
            extern "system" {
                fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
            }
            // SW_HIDE, safe from worker threads. The UI
            // thread destroys the window on its next sync.
            unsafe { ShowWindowAsync(hwnd, 0); }
        }
    }
}
#[cfg(windows)]
fn set_inventory_marker_from_cursor() {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromPoint(pt: [i32; 2], flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void,
                           info: *mut MonitorInfo) -> i32;
    }
    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(monitor: *mut c_void, dpi_type: u32,
                            dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
    }
    let Some(cursor) = ctrl_d_cursor() else {
        clear_inventory_marker();
        return;
    };
    unsafe {
        let monitor = MonitorFromPoint([cursor.0, cursor.1], 2);
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(),
            rc_work: WinRect::default(), flags: 0 };
        if monitor.is_null()
            || GetMonitorInfoW(monitor, &mut info) == 0 {
            clear_inventory_marker();
            return;
        }
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        // MDT_EFFECTIVE_DPI = 0. The shcore declaration
        // above is the real export; user32 has none.
        let _ = GetDpiForMonitor(monitor, 0, &mut dpi_x, &mut dpi_y);
        let scale = if dpi_x == 0 { 1.0 } else { dpi_x as f32 / 96.0 };
        let rect = vaal_core::overlay::RectI {
            left: info.rc_monitor.left, top: info.rc_monitor.top,
            right: info.rc_monitor.right,
            bottom: info.rc_monitor.bottom };
        let geometry = vaal_core::overlay::inventory_marker_geometry(
            rect, cursor, scale);
        let generation = INVENTORY_MARKER_GEN.fetch_add(
            1, std::sync::atomic::Ordering::SeqCst) + 1;
        if let Ok(mut marker) = INVENTORY_MARKER.lock() {
            *marker = Some(InventoryMarker {
                generation, geometry, monitor: rect, cursor, scale });
        }
        log(&format!(
            "inventory marker set cursor={},{} monitor={},{},{},{} dpi={dpi_x} veil=5% dot only",
            cursor.0, cursor.1, rect.left, rect.top,
            rect.right, rect.bottom));
    }
}
#[cfg(not(windows))]
fn set_inventory_marker_from_cursor() { clear_inventory_marker(); }
#[cfg(windows)]
fn capture_ctrl_d_cursor() {
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" { fn GetCursorPos(pt: *mut [i32; 2]) -> i32; }
    // Item side decides (Leonardo 2026-12-25): even with the
    // merchant/stash open, an item hovered there opens the
    // overlay beside that panel and an item hovered in the
    // inventory opens it beside the inventory. No screen
    // sampling for panel state, it only slowed Ctrl+D and
    // forced the merchant side for inventory items.
    let mut pt = [0i32; 2];
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        CTRL_D_CURSOR_X.store(pt[0], Ordering::SeqCst);
        CTRL_D_CURSOR_Y.store(pt[1], Ordering::SeqCst);
        CTRL_D_CURSOR_MS.store(now_ms(), Ordering::SeqCst);
        log(&format!("ctrl+d cursor captured at press: {},{}", pt[0], pt[1]));
    }
}
#[cfg(not(windows))]
fn capture_ctrl_d_cursor() {}
fn ctrl_d_cursor() -> Option<(i32, i32)> {
    use std::sync::atomic::Ordering;
    let x = CTRL_D_CURSOR_X.load(Ordering::SeqCst);
    let at = CTRL_D_CURSOR_MS.load(Ordering::SeqCst);
    if x == i32::MIN || at == 0 || now_ms().saturating_sub(at) > 5_000 { return None; }
    Some((x, CTRL_D_CURSOR_Y.load(Ordering::SeqCst)))
}
/// Persistent item-art cache: art shows instant on repeat checks,
/// before any search/fetch (Leonardo v0.1.26).
fn icon_cache_path(key: &str) -> Option<std::path::PathBuf> {
    if !key.starts_with("art-v4|") { return None; }
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))?;
    // Filename is a 128-bit hash of the structured identity.
    // Readable sanitized stems collided on punctuation/case
    // and old poisoned entries must never be read again.
    let mut a: u64 = 0xcbf29ce484222325;
    let mut b: u64 = 0x84222325cbf29ce4;
    for byte in key.bytes() {
        a ^= byte as u64; a = a.wrapping_mul(0x100000001b3);
        b ^= (byte as u64).rotate_left(23);
        b = b.wrapping_mul(0x100000001b3);
    }
    Some(base.join("VaalValue").join("icon-cache-v4")
        .join(format!("{a:016x}{b:016x}.bin")))
}
fn icon_cache_load(key: &str) -> Option<Vec<u8>> {
    if key.len() > 512 { return None; }
    let path = icon_cache_path(key)?;
    if std::fs::metadata(&path).map(|m| m.len() > MAX_CACHED_ICON_BYTES as u64)
        .unwrap_or(true) {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() <= MAX_CACHED_ICON_BYTES
        && vaal_core::trade::is_art_image_bytes(&bytes) {
        Some(bytes)
    } else {
        let _ = std::fs::remove_file(&path);
        None
    }
}
fn prune_icon_cache(dir: &std::path::Path) {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<(std::path::PathBuf, u64, i64)> = read.flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            if !meta.is_file() { return None; }
            let modified = meta.modified().ok()?
                .duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
            Some((e.path(), meta.len(), modified))
        }).collect();
    let mut total: u64 = entries.iter().map(|e| e.1).sum();
    entries.sort_by_key(|e| e.2);
    for (path, size, _) in entries {
        if total <= LIMIT { break; }
        total = total.saturating_sub(size);
        let _ = std::fs::remove_file(path);
    }
}
fn icon_cache_save(key: &str, bytes: &[u8]) {
    if key.len() > 512 || !vaal_core::trade::is_art_image_bytes(bytes)
        || bytes.len() > MAX_CACHED_ICON_BYTES {
        return;
    }
    if let Some(path) = icon_cache_path(key) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
            // Atomic publish: a concurrent reader never sees a
            // partial file and records a false texture failure.
            static TMP_SEQ: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(0);
            let seq = TMP_SEQ.fetch_add(1,
                std::sync::atomic::Ordering::SeqCst);
            let tmp = path.with_extension(format!(
                "tmp-{}-{seq}", std::process::id()));
            if std::fs::write(&tmp, bytes).is_ok() {
                if std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                    return;
                }
                // Prune at most once a minute process-wide:
                // scanning and sorting the whole directory on
                // every icon save was pure IO churn.
                static LAST_PRUNE_MS: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let now = now_ms();
                let last = LAST_PRUNE_MS.load(
                    std::sync::atomic::Ordering::SeqCst);
                if now.saturating_sub(last) >= 60_000
                    && LAST_PRUNE_MS.compare_exchange(last, now,
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst).is_ok() {
                    prune_icon_cache(dir);
                }
            }
        }
    }
}

/// Post-price icon downloads run at most two at a time.
/// Four in flight from the previous item were still running
/// when the next live search started in Leonardo log, on
/// top of trend, art, skill and rates traffic. Jobs not
/// started when the generation changes are cancelled.
const POST_PRICE_ICON_WORKERS: usize = 2;

/// Live search priority: background trend, art, skill, rune,
/// liquid and header-rate traffic waits while an automatic
/// price search is running. Price first, decoration after.
/// Manual overlay waiting for filters does not hold it, so
/// art still preloads while Leonardo chooses checkboxes.
static LIVE_SEARCH_ACTIVE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
struct LiveSearchGuard;
impl LiveSearchGuard {
    fn new(active: bool) -> Option<Self> {
        if !active { return None; }
        LIVE_SEARCH_ACTIVE.fetch_add(1,
            std::sync::atomic::Ordering::SeqCst);
        Some(Self)
    }
}
impl Drop for LiveSearchGuard {
    fn drop(&mut self) {
        LIVE_SEARCH_ACTIVE.fetch_sub(1,
            std::sync::atomic::Ordering::SeqCst);
    }
}
fn wait_for_live_search_priority(
    state: &Arc<Mutex<CheckState>>, generation: u64) -> bool {
    let started = std::time::Instant::now();
    while LIVE_SEARCH_ACTIVE.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        if !is_current(state, generation)
            || started.elapsed() > std::time::Duration::from_secs(20) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    is_current(state, generation)
}
type IconJob = Box<dyn FnOnce() + Send>;
fn run_icon_jobs_capped(jobs: Vec<IconJob>,
                        is_current: &(dyn Fn() -> bool + Sync))
    -> (usize, usize) {
    let total = jobs.len();
    if total == 0 { return (0, 0); }
    let jobs = Mutex::new(jobs.into_iter().map(Some).collect::<Vec<_>>());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let ran = std::sync::atomic::AtomicUsize::new(0);
    let cancelled = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..POST_PRICE_ICON_WORKERS.min(total) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1,
                    std::sync::atomic::Ordering::SeqCst);
                if index >= total { break; }
                let job = jobs.lock()
                    .unwrap_or_else(|e| e.into_inner())[index].take();
                let Some(job) = job else { continue };
                if !is_current() {
                    cancelled.fetch_add(1,
                        std::sync::atomic::Ordering::SeqCst);
                    continue;
                }
                // Global cap across generations: successive
                // batches each had four workers, so detached
                // coordinators could exceed four downloads.
                static ACTIVE: std::sync::atomic::AtomicUsize =
                    std::sync::atomic::AtomicUsize::new(0);
                static GATE: std::sync::Condvar = std::sync::Condvar::new();
                static GATE_LOCK: Mutex<()> = Mutex::new(());
                {
                    let mut guard = GATE_LOCK.lock()
                        .unwrap_or_else(|e| e.into_inner());
                    while ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
                        >= POST_PRICE_ICON_WORKERS {
                        let (g, _) = GATE.wait_timeout(guard,
                            std::time::Duration::from_millis(250))
                            .unwrap_or_else(|e| e.into_inner());
                        guard = g;
                        if !is_current() { break; }
                    }
                    if !is_current() {
                        cancelled.fetch_add(1,
                            std::sync::atomic::Ordering::SeqCst);
                        continue;
                    }
                    ACTIVE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                ran.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = std::panic::catch_unwind(
                    std::panic::AssertUnwindSafe(job));
                ACTIVE.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                GATE.notify_all();
            });
        }
    });
    (ran.load(std::sync::atomic::Ordering::SeqCst),
     cancelled.load(std::sync::atomic::Ordering::SeqCst))
}
fn run_post_price_icon_jobs(state: &Arc<Mutex<CheckState>>,
                            generation: u64, jobs: Vec<IconJob>) {
    let total = jobs.len();
    let (ran, cancelled) = run_icon_jobs_capped(jobs,
        &|| is_current(state, generation));
    log(&format!(
        "post-price icons generation={generation} total={total} ran={ran} cancelled={cancelled} cap={POST_PRICE_ICON_WORKERS}"));
}
fn run_expedition_icon_jobs(state: &Arc<Mutex<CheckState>>,
                            generation: u64, jobs: Vec<IconJob>) {
    let total = jobs.len();
    let (ran, cancelled) = run_icon_jobs_capped(jobs,
        &|| is_current_expedition(state, generation));
    log(&format!(
        "expedition icons generation={generation} total={total} ran={ran} cancelled={cancelled} cap={POST_PRICE_ICON_WORKERS}"));
}

/// One download per icon key at a time, disk cache first.
/// The main item art downloaded twice in the same second
/// (Bones of Ullr log) because preload and post-price each
/// fetched without checking the other. Followers wait for
/// the leader result instead of repeating the download.
struct IconFlight {
    result: Mutex<Option<Option<Vec<u8>>>>,
    ready: std::sync::Condvar,
}
fn icon_flights() -> &'static Mutex<std::collections::HashMap<
    String, Arc<IconFlight>>> {
    static FLIGHTS: std::sync::OnceLock<Mutex<
        std::collections::HashMap<String, Arc<IconFlight>>>> =
        std::sync::OnceLock::new();
    FLIGHTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}
fn icon_download_active() -> &'static std::sync::atomic::AtomicUsize {
    static ACTIVE: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    &ACTIVE
}
fn icon_download_gate() -> &'static std::sync::Condvar {
    static GATE: std::sync::Condvar = std::sync::Condvar::new();
    &GATE
}
struct IconDownloadPermit;
impl IconDownloadPermit {
    fn acquire() -> Self {
        static LOCK: Mutex<()> = Mutex::new(());
        let mut guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        while icon_download_active().load(
            std::sync::atomic::Ordering::SeqCst)
            >= POST_PRICE_ICON_WORKERS {
            guard = icon_download_gate().wait(guard)
                .unwrap_or_else(|e| e.into_inner());
        }
        icon_download_active().fetch_add(1,
            std::sync::atomic::Ordering::SeqCst);
        Self
    }
}
impl Drop for IconDownloadPermit {
    fn drop(&mut self) {
        icon_download_active().fetch_sub(1,
            std::sync::atomic::Ordering::SeqCst);
        icon_download_gate().notify_all();
    }
}
fn fetch_icon_flight(key: &str, use_disk: bool,
                     fetch: impl FnOnce() -> Option<Vec<u8>>)
    -> Option<Vec<u8>> {
    if use_disk {
        if let Some(bytes) = icon_cache_load(key) { return Some(bytes); }
    }
    let (flight, leader) = {
        let mut flights = icon_flights().lock()
            .unwrap_or_else(|e| e.into_inner());
        match flights.get(key) {
            Some(existing) => (existing.clone(), false),
            None => {
                let flight = Arc::new(IconFlight {
                    result: Mutex::new(None),
                    ready: std::sync::Condvar::new(),
                });
                flights.insert(key.to_string(), flight.clone());
                (flight, true)
            }
        }
    };
    if !leader {
        let mut result = flight.result.lock()
            .unwrap_or_else(|e| e.into_inner());
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(15);
        while result.is_none() {
            let Some(left) = deadline.checked_duration_since(
                std::time::Instant::now()) else { return None };
            let (guard, timeout) = flight.ready.wait_timeout(result, left)
                .unwrap_or_else(|e| e.into_inner());
            result = guard;
            if timeout.timed_out() && result.is_none() { return None; }
        }
        if let Some(bytes) = result.clone().flatten()
            .filter(|bytes| vaal_core::trade::is_art_image_bytes(bytes)) {
            return Some(bytes);
        }
        // Leader strategy failed or returned invalid bytes.
        // This caller still runs its own fallback plan once,
        // instead of losing listing art to a page preload.
        drop(result);
        if use_disk {
            if let Some(bytes) = icon_cache_load(key) { return Some(bytes); }
        }
        let fetched = {
            let _permit = IconDownloadPermit::acquire();
            std::panic::catch_unwind(
                std::panic::AssertUnwindSafe(fetch)).ok().flatten()
                .filter(|bytes| vaal_core::trade::is_art_image_bytes(bytes))
        };
        if use_disk {
            if let Some(bytes) = &fetched { icon_cache_save(key, bytes); }
        }
        return fetched;
    }
    // A panicking fetch must still release every follower.
    let fetched = {
        let _permit = IconDownloadPermit::acquire();
        std::panic::catch_unwind(
            std::panic::AssertUnwindSafe(fetch)).ok().flatten()
            .filter(|bytes| vaal_core::trade::is_art_image_bytes(bytes))
    };
    if use_disk {
        if let Some(bytes) = &fetched {
            let _ = std::panic::catch_unwind(
                std::panic::AssertUnwindSafe(|| icon_cache_save(key, bytes)));
        }
    }
    {
        let mut result = flight.result.lock()
            .unwrap_or_else(|e| e.into_inner());
        *result = Some(fetched.clone());
    }
    icon_flights().lock().unwrap_or_else(|e| e.into_inner())
        .remove(key);
    flight.ready.notify_all();
    fetched
}
fn fetch_icon_singleflight(key: &str,
                           fetch: impl FnOnce() -> Option<Vec<u8>>)
    -> Option<Vec<u8>> {
    fetch_icon_flight(key, true, fetch)
}
fn embedded_base_art(item: &Item) -> Option<&'static [u8]> {
    // Base art only: an identified unique has its own art
    // (Bonemeld is not a normal Gold Amulet).
    if item.rarity == "Unique" && !item.name.is_empty() && item.name != item.base {
        return None;
    }
    Some(match vaal_core::waystones::canonical_art_base(&item.base) {
        "Obsidian Dagger" => include_bytes!("../../assets/base/obsidian-dagger.webp").as_slice(),
        "Voltaic Staff" => include_bytes!("../../assets/base/voltaic-staff.webp").as_slice(),
        "Pearl Ring" => include_bytes!("../../assets/base/pearl-ring.webp").as_slice(),
        "Gold Amulet" => include_bytes!("../../assets/base/gold-amulet.webp").as_slice(),
        _ => return None,
    })
}
fn embedded_currency_art(name: &str) -> Option<&'static [u8]> {
    // One registry in core, shared by item art, listing
    // price icons, header, Suggested, Quick, Fair and
    // conversion, so no surface can miss a common icon
    // that another surface has.
    let id = trade::currency_id_for_name(name)?;
    trade::embedded_currency_icon(&id)
}
#[cfg(windows)]
fn clipboard_sequence_number() -> u32 {
    #[link(name = "user32")]
    extern "system" { fn GetClipboardSequenceNumber() -> u32; }
    unsafe { GetClipboardSequenceNumber() }
}
/// Player's own Ctrl+C on a chat link, stash, merchant or
/// ground item. The hook only arms this after a physical
/// Ctrl+C with PoE2 foreground. We never read clipboard
/// copies from other programs: sequence must change inside
/// the short window and text must parse as a PoE item.
#[cfg(windows)]
fn spawn_manual_ctrl_c_watch(state: Arc<Mutex<CheckState>>, settings: Settings) {
    static WATCHING: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if WATCHING.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    let before_seq = clipboard_sequence_number();
    capture_ctrl_d_cursor();
    let _ = std::thread::Builder::new().spawn(move || {
        let _guard = BoolGuard(&WATCHING);
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if clipboard_sequence_number() == before_seq { continue; }
            let Some(text) = clipboard_text() else { continue; };
            if vaal_core::parser::is_poe_item_text(&text) {
                log("manual ctrl+c clipboard sequence changed, item text accepted");
                run_check_manual_copy(state, settings, text);
                return;
            }
            log("manual ctrl+c clipboard changed, not item text, ignored");
            return;
        }
        log("manual ctrl+c watch expired, no clipboard change");
    });
}

fn close_price_check_silently(state: &Arc<Mutex<CheckState>>) {
    clear_pending_intent();
    clear_inventory_marker();
    PRICE_CHECK_ITEM_READY.store(0, std::sync::atomic::Ordering::SeqCst);
    // Total silence when nothing is open: do not touch a
    // ready toast, Settings, or a parked hidden window.
    if !OVERLAY_SURFACE_OPEN.load(std::sync::atomic::Ordering::SeqCst)
        || SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let _generation = begin_fresh_check(state);
    {
        let mut s = lock_state(state);
        s.checking = false;
        s.status.clear();
    }
    #[cfg(windows)]
    win32_hide_clearing("ctrl+d no valid item");
    wake_ui();
}

fn run_check(state: Arc<Mutex<CheckState>>, settings: Settings) {
    run_check_internal(state, settings, None, None);
}
fn run_check_manual_copy(state: Arc<Mutex<CheckState>>, settings: Settings, text: String) {
    run_check_internal(state, settings, Some(text), None);
}
fn run_check_internal(state: Arc<Mutex<CheckState>>, settings: Settings,
                      manual_text: Option<String>,
                      queued_press_seq: Option<u64>) {
    // Debounce: mashing Ctrl+D is one check, not a burst of
    // searches into the GGG rate limit. A queued intent keeps
    // its original press sequence and cursor, it is the same
    // press running late, not a new press.
    let press_seq = if let Some(seq) = queued_press_seq {
        seq
    } else {
        let now = now_ms();
        let last = LAST_CTRL_D_MS.swap(now,
            std::sync::atomic::Ordering::SeqCst);
        if last > 0 && now.saturating_sub(last)
            < vaal_core::ratelimit::CTRL_D_DEBOUNCE_MS {
            log("ctrl+d debounced, ignoring repeat press");
            return;
        }
        if manual_text.is_none() { capture_ctrl_d_cursor(); }
        PRICE_CHECK_PRESS_SEQ.fetch_add(1,
            std::sync::atomic::Ordering::SeqCst) + 1
    };
    let Some(permit) = WorkPermit::try_acquire() else {
        queue_pending_intent("price-check", Box::new(move || {
            run_check_internal(state, settings, manual_text,
                Some(press_seq));
        }));
        return;
    };
    PRICE_CHECK_ITEM_READY.store(0, std::sync::atomic::Ordering::SeqCst);
    std::thread::spawn(move || {
        let _permit = permit;
        let state2 = state.clone();
        let item_shown = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let item_shown2 = item_shown.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            // Cursor was captured at dispatch, before
            // this worker spawned, at the exact press.
            // Switching items with the overlay already open:
            // clicking overlay controls made us foreground, so
            // hand foreground back to PoE2 first or the
            // synthetic Ctrl+C lands on our own window and the
            // clipboard never changes (Leonardo 2026-12-27).
            let copied = if let Some(text) = manual_text {
                log("manual ctrl+c item copy accepted, no synthetic copy sent");
                Ok(text)
            } else {
                copy_hovered_item()
            };
            let text = match copied {
                Ok(text) => text,
                Err(failure) => {
                    // Leonardo 2026-12-31: Ctrl+D with no item
                    // under the mouse is total silence. No
                    // overlay, status, toast or commands, and
                    // an already open overlay closes. The
                    // cause stays in the log only.
                    if press_seq == PRICE_CHECK_PRESS_SEQ.load(
                        std::sync::atomic::Ordering::SeqCst) {
                        log(&format!(
                            "ctrl+d silent close: no valid fresh item cause={}",
                            failure.label()));
                        close_price_check_silently(&state);
                    } else {
                        log("stale ctrl+d failure discarded, newer press owns surface");
                    }
                    return;
                }
            };
            let mut item = parse_item(&text);
            if item.item_class.trim().is_empty()
                || (item.name.trim().is_empty()
                    && item.base.trim().is_empty()) {
                if press_seq == PRICE_CHECK_PRESS_SEQ.load(
                    std::sync::atomic::Ordering::SeqCst) {
                    log("ctrl+d silent close: fresh text did not parse as an item");
                    close_price_check_silently(&state);
                }
                return;
            }
            // Leonardo 2026-12-25: only pseudo elemental
            // resistance and pseudo Life start checked, like
            // EE2. User marks the rest, hovers Search.
            vaal_core::parser::apply_entry_filter_defaults(&mut item);
            if item.item_class == "Tablets" {
                if let Some(idx) = vaal_core::stats::load_stat_index() {
                    vaal_core::stats::uncheck_unmapped_tablet_mods(
                        &mut item, &idx);
                }
            }
            // Fractured source proof: log the raw clipboard lines
            // that carry the source, so a yellow-instead-of-red
            // report is measured from his PC, never guessed.
            let fractured_lines: Vec<&str> = text.lines().map(|l| l.trim())
                .filter(|l| { let l = l.to_lowercase();
                    l.contains("fractur") || l.contains("forgemark")
                    || l.contains("bloodmark") || l.contains("bloodforged")
                    || l.contains("reforged") }).collect();
            if !fractured_lines.is_empty() {
                log(&format!("fractured clipboard lines: {fractured_lines:?}"));
            }
            log(&format!("parsed item: {} ({}) mods=[{}]", item.name, item.base,
                item.modifiers.iter().map(|m| format!("{}:{}{}", m.all_origins().iter().map(|o| o.label()).collect::<Vec<_>>().join("+"), m.name,
                    if m.enabled { "" } else { " (off)" }))
                    .collect::<Vec<_>>().join(" | ")));
            if press_seq != PRICE_CHECK_PRESS_SEQ.load(
                std::sync::atomic::Ordering::SeqCst) {
                log("stale ctrl+d item discarded, newer press owns surface");
                return;
            }
            // Only a fresh valid item may clear the previous
            // surface and show this one.
            OVERLAY_FORCE_HIDE.store(false,
                std::sync::atomic::Ordering::SeqCst);
            let generation = begin_fresh_check(&state);
            PRICE_CHECK_ITEM_READY.store(generation,
                std::sync::atomic::Ordering::SeqCst);
            item_shown.store(true, std::sync::atomic::Ordering::SeqCst);
            set_inventory_marker_from_cursor();
            #[cfg(windows)]
            win32_show("ctrl+d valid item", OVERLAY_SIZE, true);
            wake_ui();
            let auto_search =
                vaal_core::parser::auto_search_on_entry(&item);
            search_item(state, settings, item, generation, auto_search);
        }));
        if result.is_err() {
            log("price check thread panicked, recovered");
            if item_shown2.load(std::sync::atomic::Ordering::SeqCst) {
                let mut s = lock_state(&state2); s.checking = false;
                s.status = "Check failed internally, see log. Try Ctrl+D again.".into();
                wake_ui();
            } else {
                close_price_check_silently(&state2);
            }
        }
    });
}


/// Expedition Verisium pillar scan (Alt+E, Leonardo differential):
/// screenshot the game BEFORE our overlay shows, OCR the reward
/// names with the built-in Windows OCR engine, price them live,
/// highlight the best total. Fully isolated from Ctrl+D: a fresh
/// price check clears this state and this clears the item state,
/// so neither flow can break the other.
#[cfg(windows)]
fn expedition_surface_open() -> bool {
    #[link(name = "user32")]
    extern "system" { fn IsWindowVisible(h: *mut std::ffi::c_void) -> i32; }
    let hwnd = OVERLAY_HWND.load(std::sync::atomic::Ordering::SeqCst)
        as *mut std::ffi::c_void;
    !SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst)
        && !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) != 0 }
        && win32_window_on_screen(hwnd)
}
#[cfg(not(windows))]
fn expedition_surface_open() -> bool { false }

/// Show the current Verisium state without starting work.
/// Alt+E during a running scan coalesces into that scan,
/// but coalescing must never mean invisible: mouse leave
/// or Esc can hide the panel while pricing still runs for
/// tens of seconds, and the next Alt+E is Leonardo asking
/// to see it again (log 2026-12-28).
fn reopen_expedition_surface(state: &Arc<Mutex<CheckState>>,
                             reason: &str) -> bool {
    {
        let mut s = lock_state(state);
        let Some(expedition) = &s.expedition else { return false };
        let (checking, status) =
            (expedition.checking, expedition.status.clone());
        s.checking = checking;
        s.status = status;
    }
    OVERLAY_FORCE_HIDE.store(false, std::sync::atomic::Ordering::SeqCst);
    #[cfg(windows)]
    win32_show(reason, OVERLAY_SIZE, true);
    #[cfg(not(windows))]
    let _ = reason;
    wake_ui();
    true
}

fn run_expedition(state: Arc<Mutex<CheckState>>, settings: Settings) {
    // Marker must never enter the Verisium screenshot.
    clear_inventory_marker();
    // A running scan wins before worker capacity: with the
    // scan plus one price worker in flight, the busy path
    // below would otherwise overwrite the running scan
    // state and stale its result.
    if ExpeditionPermit::is_running() {
        match vaal_core::overlay::expedition_alt_e(
            true, expedition_surface_open()) {
            vaal_core::overlay::ExpeditionAltE::ReopenRunningScan => {
                if reopen_expedition_surface(
                    &state, "expedition reopen running scan") {
                    log("expedition scan coalesced: Alt+E reopened running scan, no capture, no extra POSTs");
                } else {
                    log("expedition scan coalesced: running scan was superseded, nothing to reopen");
                }
            }
            vaal_core::overlay::ExpeditionAltE::AlreadyVisible => {
                log("expedition scan coalesced: Alt+E joins visible running scan, no capture, no extra POSTs");
            }
            vaal_core::overlay::ExpeditionAltE::StartScan => {
                log("expedition scan coalesced: permit held, no capture, no extra POSTs");
            }
        }
        return;
    }
    let Some(permit) = WorkPermit::try_acquire() else {
        // Never a silent no-op: Alt+E always opens a surface.
        // No capture starts while both workers are busy, so
        // show an honest busy panel instead of stale rewards
        // from another pillar.
        log("expedition scan busy: two workers already in flight, showing busy panel");
        {
            let mut s = lock_state(&state);
            s.expedition_generation += 1;
            let generation = s.expedition_generation;
            s.checking = false;
            s.item = None; s.estimate = None;
            s.listings = Arc::new(Vec::new());
            s.status = "Scan could not start yet. Press Alt+E again in a moment.".into();
            s.expedition = Some(Arc::new(ExpeditionState {
                rewards: Vec::new(), checking: false,
                status: s.status.clone(),
                stage: vaal_core::expedition::ScanStage::Done,
                partial: false, generation,
            }));
        }
        reopen_expedition_surface(&state, "expedition busy");
        return;
    };
    let Some(expedition_permit) = ExpeditionPermit::try_acquire() else {
        // Another Alt+E won the race after the check above.
        if !expedition_surface_open() {
            reopen_expedition_surface(
                &state, "expedition reopen running scan");
        }
        log("expedition scan coalesced: Alt+E joins running scan, no capture, no extra POSTs");
        return;
    };
    OVERLAY_FORCE_HIDE.store(false, std::sync::atomic::Ordering::SeqCst);
    let generation = {
        let mut s = lock_state(&state);
        s.generation += 1;
        s.checking = true;
        s.item = None; s.estimate = None; s.listings = Arc::new(Vec::new()); 
        s.listing_images.clear(); s.listing_images.shrink_to_fit();
    s.unique_images.clear(); s.unique_images.shrink_to_fit();
        s.item_image = None; s.item_art_official = false; s.skill_image = None; s.skill_image_for.clear();
        s.skill_image_pending = false;
        s.search_total = 0; s.search_id.clear(); s.currency_price = None;
        s.similar = false; s.unmapped.clear(); s.why_open = false;
        // Keep the previous rewards on screen while re-scanning:
        // blanking to a checking panel read as close/reopen.
        let previous_state = s.expedition.take();
        let previous = previous_state.as_ref()
            .map(|e| e.rewards.clone()).unwrap_or_default();
        let previous_partial = previous_state.as_ref()
            .map(|e| e.partial && !e.rewards.is_empty())
            .unwrap_or(false);
        s.expedition_generation += 1;
        let expedition_generation = s.expedition_generation;
        s.expedition = Some(Arc::new(ExpeditionState {
            rewards: previous.clone(), checking: true,
            status: "Reading the pillar choices...".into(),
            stage: vaal_core::expedition::ScanStage::Photo,
            partial: previous_partial,
            generation: expedition_generation,
        }));
        s.status = "Reading the pillar choices...".into();
        (expedition_generation, previous, previous_partial)
    };
    let (generation, previous_rewards, previous_partial) = generation;
    std::thread::spawn(move || {
        let _permit = permit;
        let _expedition_permit = expedition_permit;
        let state2 = state.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let scan_started = std::time::Instant::now();
            // Reference rates fetch in parallel with capture and
            // OCR: serial, they added their whole latency to
            // every scan (speed, Leonardo 2026-12-25).
            let rates_handle = {
                let league = settings.league.clone();
                std::thread::spawn(move ||
                    trade::fetch_named_currency_rates(&league))
            };
            let finish = |state: &Arc<Mutex<CheckState>>, rewards: Vec<vaal_core::expedition::PillarReward>, status: String,
                          stage: vaal_core::expedition::ScanStage, partial: bool| {
                if !is_current_expedition(state, generation) { return; }
                {
                    let mut s = lock_state(state);
                    s.checking = false;
                    s.checked_at_unix = now_unix();
                    s.expedition = Some(Arc::new(ExpeditionState {
                        rewards, checking: false, status: status.clone(),
                        stage, partial, generation,
                    }));
                    s.status = status;
                }
                // Worker state alone never paints: if the
                // checking repaint chain ended while the HWND
                // was capture-hidden, the shown window stayed
                // black with rewards already in state
                // (Leonardo Verisium screenshot 2026-12-25).
                wake_ui();
            };
            let set_stage = |stage: vaal_core::expedition::ScanStage,
                             status: &str| {
                if !is_current_expedition(&state, generation) { return; }
                {
                    let mut s = lock_state(&state);
                    if let Some(exp) = &s.expedition {
                        let mut next = (**exp).clone();
                        next.stage = stage;
                        next.status = status.to_string();
                        s.expedition = Some(Arc::new(next));
                    }
                    s.status = status.to_string();
                }
                wake_ui();
            };
            // Capture with only the game on screen. Our own
            // overlay from the previous scan covered the pillar
            // on a repeat Alt+E, so OCR read our panel instead
            // of the rewards and found no item (Leonardo
            // 2026-12-25 flake). Hide first, settle one frame,
            // capture, show again.
            // v0.2.5: capture affinity reverted. It reported
            // success while the overlay was hidden, so the
            // after-capture show was skipped and Alt+E opened
            // nothing (Leonardo). Restore the working v0.2.3
            // hide, settle, capture, always show path.
            // One capture: photo, scrollbar read from the same
            // BMP, OCR lines with screen positions. No scroll
            // or click is ever sent to the game; the player
            // scrolls manually and presses Alt+E again.
            let capture_ocr = || -> Result<(Vec<vaal_core::expedition::OcrLine>,
                vaal_core::expedition::ScrollPosition), String> {
                #[cfg(windows)]
                if win32_hide_for_capture("expedition before capture") {
                    std::thread::sleep(std::time::Duration::from_millis(70));
                }
                let shot = capture_foreground_bmp();
                #[cfg(windows)] win32_show("expedition after capture", OVERLAY_SIZE, true);
                let (path, scroll) = shot?;
                let ocr = ocr_image_text(&path);
                let _ = std::fs::remove_file(&path);
                ocr.map(|lines| (lines, scroll))
            };
            let (lines, mut scroll_pos) = match capture_ocr() {
                Ok(t) => t,
                Err(e) => {
                    log(&format!("expedition capture/OCR failed: {e}"));
                    finish(&state, Vec::new(),
                        "Could not read the pillar choices. Open the pillar and press Alt+E again.".into(),
                        vaal_core::expedition::ScanStage::Done, false);
                    return;
                }
            };
            set_stage(vaal_core::expedition::ScanStage::Ocr,
                "Reading reward names...");
            let ocr_ms = scan_started.elapsed().as_millis();
            // Never log raw OCR: a wrong-window capture must
            // not persist private text in the diagnostic log.
            let positioned = lines.iter()
                .filter(|l| l.x.map(|x| x > 0.0).unwrap_or(false)
                    && l.y.map(|y| y > 0.0).unwrap_or(false))
                .count();
            log(&format!("expedition OCR lines={} positioned={positioned} panel_bounds={:?} ms={ocr_ms} scroll={scroll_pos:?}",
                lines.len(),
                vaal_core::expedition::expedition_panel_bounds(&lines)));
            let rates = rates_handle.join().unwrap_or_default();
            if let (Some(exalted), Some(chaos)) = (
                rates.iter().find(|r| r.id == "exalted" && r.divine > 0.0),
                rates.iter().find(|r| r.id == "chaos" && r.divine > 0.0)) {
                set_rate_pair(&state,
                    1.0 / exalted.divine, 1.0 / chaos.divine);
            }
            let mut rewards = vaal_core::expedition::match_rewards_positioned(
                &lines, &rates);
            if rewards.len() < 4
                || rewards.iter().any(|r| r.ambiguous) {
                // Second read of the names when the first read
                // recognized little or tied a name: one extra
                // capture, merged, never replacing a good read.
                // Bounded to a single extra capture.
                set_stage(vaal_core::expedition::ScanStage::SecondRead,
                    "Reading reward names again...");
                std::thread::sleep(std::time::Duration::from_millis(250));
                if let Ok((lines2, scroll2)) = capture_ocr() {
                    let rewards2 = vaal_core::expedition::match_rewards_positioned(
                        &lines2, &rates);
                    log(&format!("expedition OCR second read rewards={} (first {})",
                        rewards2.len(), rewards.len()));
                    if scroll2 != vaal_core::expedition::ScrollPosition::Unknown {
                        scroll_pos = scroll2;
                    }
                    let resolved_lines: Vec<Option<usize>> = rewards2.iter()
                        .filter(|r| !r.ambiguous)
                        .map(|r| r.line_index).collect();
                    rewards.retain(|r| !r.ambiguous
                        || !resolved_lines.contains(&r.line_index));
                    rewards = vaal_core::expedition::merge_rewards(
                        rewards, rewards2);
                }
            }
            set_stage(vaal_core::expedition::ScanStage::Prices,
                "Checking live prices...");
            // Show poe.ninja-priced rows immediately, exchange
            // updates them in place: waiting for every POST
            // before first paint was the slow feeling, and
            // Leonardo accepts poe.ninja when the main query
            // cannot answer. No blank checking panel.
            if rewards.len() >= 2 && is_current_expedition(&state, generation) {
                let mut s = lock_state(&state);
                s.expedition = Some(Arc::new(ExpeditionState {
                    rewards: rewards.clone(), checking: true,
                    status: "Checking live prices...".into(),
                    stage: vaal_core::expedition::ScanStage::Prices,
                    partial: previous_partial, generation,
                }));
                s.status = "Checking live prices...".into();
                drop(s);
                wake_ui();
            }
            // Alloys and other stackables poe.ninja does not
            // carry showed price unavailable (Leonardo pillar
            // screenshot). One live trade-exchange query prices
            // every unpriced non-Boon row, then re-ranks Best.
            // Gem items (Kalguuran skills, lineage supports)
            // are not currency: exact-name instant trade
            // listings price them, bulk exchange never sees
            // their ids. Stackables keep the exchange fallback.
            let rate_map: std::collections::HashMap<String, f64> =
                rates.iter().map(|r| (r.id.clone(), r.divine)).collect();
            let divine_in_exalted = rates.iter()
                .find(|r| r.id == "exalted" && r.divine > 0.0)
                .map(|r| 1.0 / r.divine)
                .unwrap_or(settings.divine_rate_exalted);
            // Accumulating after a manual scroll: rows the
            // previous read already priced keep their price,
            // only genuinely new rows hit the trade APIs.
            let new_ids: Vec<String> = if previous_partial {
                vaal_core::expedition::unpriced_new_ids(
                    &previous_rewards, &rewards)
            } else {
                rewards.iter().map(|r| r.id.clone()).collect()
            };
            let unpriced_gems: Vec<(String, String, String, Option<u32>)> =
                rewards.iter()
                    .filter(|r| r.unit_divine.is_none() && r.is_gem_item()
                        && new_ids.contains(&r.id))
                    .map(|r| (r.id.clone(), r.name.clone(),
                              r.gem_category.clone().unwrap_or_default(),
                              r.gem_level)).collect();
            if !unpriced_gems.is_empty()
                && is_current_expedition(&state, generation) {
                let prices = trade::fetch_gem_unit_prices(
                    &settings.league, &unpriced_gems,
                    divine_in_exalted, &rate_map);
                vaal_core::expedition::apply_exchange_prices(
                    &mut rewards, &prices);
            }
            // Official exchange overrides poe.ninja for every
            // stackable row: ninja lags the in-game ratio
            // (Prismatic Alloy 9 vs 13 Exalted, Leonardo).
            let mut unpriced: Vec<String> = Vec::new();
            for r in rewards.iter()
                .filter(|r| !r.is_boon() && !r.is_gem_item()
                    && !r.ambiguous && new_ids.contains(&r.id)) {
                if !unpriced.contains(&r.id) { unpriced.push(r.id.clone()); }
            }
            if !unpriced.is_empty()
                && is_current_expedition(&state, generation) {
                let prices = trade::fetch_exchange_unit_prices(
                    &settings.league, &unpriced, divine_in_exalted, &rate_map);
                vaal_core::expedition::apply_exchange_prices(
                    &mut rewards, &prices);
            }
            log(&format!("expedition rewards recognized={} [{}]", rewards.len(),
                rewards.iter().map(|r| format!(
                    "{} x{} total={:?} line={:?} x={:?} y={:?}",
                    r.name, r.quantity, r.total_divine(),
                    r.line_index, r.screen_x, r.screen_y))
                    .collect::<Vec<_>>().join(", ")));
            // Reward icons detached, text-only fallback per
            // row: prices show first, icons fill in, joining
            // every icon thread delayed the whole result.
            // At most four downloads at once, and jobs not
            // started when a new scan replaces this one are
            // cancelled instead of competing with it.
            {
                let wanted: Vec<(String, String)> = rewards.iter()
                    .map(|r| (r.id.clone(), r.name.clone()))
                    .chain(std::iter::once(("divine".to_string(), "Divine Orb".to_string())))
                    .chain(std::iter::once(("exalted".to_string(), "Exalted Orb".to_string())))
                    .chain(std::iter::once(("chaos".to_string(), "Chaos Orb".to_string())))
                    .filter(|(id, _)| !lock_state(&state).currency_images.contains_key(id))
                    .take(35).collect();
                let jobs: Vec<IconJob> = wanted.into_iter().map(|(id, name)| {
                    let st = state.clone();
                    Box::new(move || {
                        // Official static art by exact id/name
                        // first (Perfect tiers, Masterwork Rune,
                        // base currency whose slug differs from
                        // the official id); socketable page art
                        // only when static has no entry (Boons,
                        // Expedition Tablet). Cache key versioned
                        // so a wrong/generic icon cached by an
                        // older build can never stick. Disk and
                        // in-flight downloads are shared.
                        let cache_key = vaal_core::waystones::currency_art_key(&id);
                        let bytes = embedded_currency_art(&name).map(|b| b.to_vec())
                            .or_else(|| fetch_icon_singleflight(&cache_key, || {
                                trade::fetch_reward_icon(&id, &name)
                                    .or_else(|| socketables::fetch_socketable_icon(&name))
                            }));
                        if let Some(bytes) = bytes {
                            insert_bounded(&mut lock_state(&st).currency_images, id, bytes);
                            wake_ui();
                        }
                    }) as IconJob
                }).collect();
                let st = state.clone();
                std::thread::spawn(move || {
                    run_expedition_icon_jobs(&st, generation, jobs);
                });
            }
            // Manual scroll merge: previous partial read plus
            // this read, deduped. Closing the overlay clears
            // the accumulation, so two pillars never mix.
            // Two shared cheap rows never prove the same
            // pillar. Accumulate only on a scrolled-down read
            // with overlap, or a re-read that adds nothing new;
            // a fresh pillar at the top replaces, never
            // inherits the old pillar's rows.
            let same_pillar = vaal_core::expedition::should_merge_scroll(
                &previous_rewards, &rewards, scroll_pos);
            let rewards = if previous_partial && same_pillar {
                vaal_core::expedition::merge_rewards(
                    previous_rewards.clone(), rewards)
            } else { rewards };
            let scroll = vaal_core::expedition::scroll_info(
                scroll_pos, rewards.len());
            let partial = scroll.partial && rewards.len() >= 2;
            log(&format!("expedition scan total ms={} partial={partial} scroll={scroll_pos:?}",
                scan_started.elapsed().as_millis()));
            let status = if partial {
                "Partial list. Scroll in game and press Alt+E again.".to_string()
            } else if rewards.len() >= 2 {
                "Live prices, best total highlighted.".to_string()
            } else if rewards.len() == 1 {
                "Only one reward recognized. Open the pillar choices fully and press Alt+E again.".to_string()
            } else {
                "No Verisium rewards recognized. Open the pillar choices and press Alt+E again.".to_string()
            };
            let stage = if partial {
                vaal_core::expedition::ScanStage::Scroll
            } else {
                vaal_core::expedition::ScanStage::Done
            };
            finish(&state, rewards, status, stage, partial);
        }));
        if result.is_err() {
            log("expedition thread panicked, recovered");
            {
                let mut s = lock_state(&state2);
                if s.expedition_generation == generation
                    && s.expedition.as_ref()
                        .is_some_and(|e| e.generation == generation) {
                    s.checking = false;
                    s.expedition = Some(Arc::new(ExpeditionState {
                        rewards: Vec::new(), checking: false,
                        status: "Expedition scan failed internally, see log. Press Alt+E again.".into(),
                        stage: vaal_core::expedition::ScanStage::Done,
                        partial: false, generation,
                    }));
                }
            }
            wake_ui();
        }
    });
}

/// Screenshot the foreground (game) window to a temp BMP via GDI.
/// Direct Win32 FFI like the rest of the app, no new dependency.
#[cfg(windows)]
fn capture_foreground_bmp() -> Result<(std::path::PathBuf,
    vaal_core::expedition::ScrollPosition), String> {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct BitmapInfoHeader {
        size: u32, width: i32, height: i32, planes: u16, bit_count: u16,
        compression: u32, size_image: u32, x_pels: i32, y_pels: i32,
        clr_used: u32, clr_important: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, dc: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(dc: *mut c_void, w: i32, h: i32) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, obj: *mut c_void) -> *mut c_void;
        fn BitBlt(dst: *mut c_void, x: i32, y: i32, w: i32, h: i32,
                  src: *mut c_void, sx: i32, sy: i32, rop: u32) -> i32;
        fn GetDIBits(dc: *mut c_void, bmp: *mut c_void, start: u32, lines: u32,
                     bits: *mut u8, info: *mut BitmapInfoHeader, usage: u32) -> i32;
        fn DeleteObject(obj: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    unsafe {
        // Capture the PoE window rect, never whatever app is
        // foreground. Alt+E with overlay foreground used to
        // photograph our hidden overlay rect, and a fast app
        // switch could capture private content.
        let (process, _title, _pid) = foreground_snapshot();
        let foreground_is_poe = process.as_deref()
            .map(|p| p.contains("PathOfExile")).unwrap_or(false);
        let title: Vec<u16> = "Path of Exile 2".encode_utf16()
            .chain(std::iter::once(0)).collect();
        let poe_hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        let hwnd = if foreground_is_poe {
            GetForegroundWindow()
        } else if !poe_hwnd.is_null() {
            poe_hwnd
        } else {
            return Err("Path of Exile 2 window not found for capture".into());
        };
        if hwnd.is_null() { return Err("no PoE window".into()); }
        let mut rect = Rect::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return Err("GetWindowRect failed".into());
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if !(100..=7680).contains(&width) || !(100..=4320).contains(&height)
            || (width as i64) * (height as i64) > 16_777_216 {
            return Err(format!("foreground rect {width}x{height} unusable"));
        }
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() { return Err("GetDC failed".into()); }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
        if mem_dc.is_null() || bitmap.is_null() {
            if !bitmap.is_null() { DeleteObject(bitmap); }
            if !mem_dc.is_null() { DeleteDC(mem_dc); }
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            return Err("compatible DC/bitmap failed".into());
        }
        let old = SelectObject(mem_dc, bitmap);
        // SRCCOPY | CAPTUREBLT: include layered game content.
        let blit = BitBlt(mem_dc, 0, 0, width, height,
                          screen_dc, rect.left, rect.top, 0x00CC_0020 | 0x4000_0000);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut info = BitmapInfoHeader {
            size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            width, height: -height, // top-down rows
            planes: 1, bit_count: 32, ..Default::default()
        };
        // GetDIBits requires the bitmap NOT selected into a DC.
        SelectObject(mem_dc, old);
        let lines = if blit != 0 {
            GetDIBits(mem_dc, bitmap, 0, height as u32,
                      pixels.as_mut_ptr(), &mut info, 0)
        } else { 0 };
        DeleteObject(bitmap);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        if lines == 0 { return Err("BitBlt/GetDIBits failed".into()); }
        // 32bpp BMP, bottom-up rows, streamed to disk: never
        // duplicate the whole frame in a second Vec.
        let row = (width * 4) as usize;
        let dir = std::env::var_os("TEMP").map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let path = dir.join(format!("vaal-expedition-{}-{}.bmp",
            std::process::id(), now_ms()));
        {
            use std::io::Write;
            let mut file = std::io::BufWriter::new(
                std::fs::File::create(&path).map_err(|e| e.to_string())?);
            file.write_all(b"BM").map_err(|e| e.to_string())?;
            file.write_all(&((54 + pixels.len()) as u32).to_le_bytes())
                .map_err(|e| e.to_string())?;
            file.write_all(&[0u8; 4]).map_err(|e| e.to_string())?;
            file.write_all(&54u32.to_le_bytes()).map_err(|e| e.to_string())?;
            file.write_all(&40u32.to_le_bytes()).map_err(|e| e.to_string())?;
            file.write_all(&width.to_le_bytes()).map_err(|e| e.to_string())?;
            file.write_all(&height.to_le_bytes()).map_err(|e| e.to_string())?;
            file.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?;
            file.write_all(&32u16.to_le_bytes()).map_err(|e| e.to_string())?;
            file.write_all(&[0u8; 24]).map_err(|e| e.to_string())?;
            for y in (0..height as usize).rev() {
                file.write_all(&pixels[y * row..(y + 1) * row])
                    .map_err(|e| e.to_string())?;
            }
            file.flush().map_err(|e| e.to_string())?;
        }
        let scroll = vaal_core::expedition::detect_scrollbar_pixels(
            width as usize, height as usize, &pixels);
        log(&format!("expedition screenshot {width}x{height} bytes={}", 54 + pixels.len()));
        Ok((path, scroll))
    }
}
#[cfg(not(windows))]
fn capture_foreground_bmp() -> Result<(std::path::PathBuf,
    vaal_core::expedition::ScrollPosition), String> {
    Err("Expedition scan is Windows only".into())
}

/// OCR one image with the built-in Windows.Media.Ocr engine via
/// PowerShell WinRT projection: no bundled OCR model, no new
/// dependency, works with the language packs already on the PC.
/// English first (item names are English), user profile fallback.
/// Run a child with piped output drained while it runs,
/// capped at 64 KiB per stream, with a hard timeout that
/// kills and reaps. Reading only after exit deadlocks when
/// output exceeds the pipe buffer, and Command::output
/// accumulates unbounded stdout and stderr.
#[cfg(windows)]
fn run_child_bounded(
    mut command: std::process::Command,
    timeout: std::time::Duration,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), String> {
    use std::io::Read;
    command.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            if let Some(mut pipe) = pipe {
                let mut buf = [0u8; 8192];
                loop {
                    match pipe.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if kept.len() < 64 * 1024 {
                                let take = n.min(64 * 1024 - kept.len());
                                kept.extend_from_slice(&buf[..take]);
                            }
                        }
                    }
                }
            }
            kept
        })
    };
    let out_thread = drain(child.stdout.take()
        .map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err_thread = drain(child.stderr.take()
        .map(|p| Box::new(p) as Box<dyn Read + Send>));
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_thread.join();
                let _ = err_thread.join();
                return Err(format!("timed out after {}s", timeout.as_secs()));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Ok((status, stdout, stderr))
}

#[cfg(windows)]
fn ocr_image_text(path: &std::path::Path)
    -> Result<Vec<vaal_core::expedition::OcrLine>, String> {
    use std::os::windows::process::CommandExt;
    let escaped = path.to_string_lossy().replace('\'', "''");
    let script = format!(r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Globalization.Language, Windows.Foundation, ContentType = WindowsRuntime]
function Await($Task, $ResultType) {{
    $asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() |
        Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and
            $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }} |
        Select-Object -First 1
    $netTask = $asTask.MakeGenericMethod($ResultType).Invoke($null, @($Task))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}
$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync('{escaped}')) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage(
    [Windows.Globalization.Language]::new('en-US'))
if (-not $engine) {{
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage(
        [Windows.Globalization.Language]::new('pt-BR'))
}}
if (-not $engine) {{
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
}}
if (-not $engine) {{ throw 'no OCR language available' }}
$result = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
$h = [double]$bitmap.PixelHeight
$w = [double]$bitmap.PixelWidth
$result.Lines | ForEach-Object {{
    # OcrLine has no BoundingRect. Each OcrWord does. Reading
    # the missing line property silently yielded 0,0 for every
    # line on Leonardo's PC, disabling the panel filter.
    $words = @($_.Words)
    $y = -1.0
    $x = -1.0
    $lineW = -1.0
    $lineH = -1.0
    if ($words.Count -gt 0 -and $h -gt 0 -and $w -gt 0) {{
        $left = ($words | ForEach-Object {{ $_.BoundingRect.X }} |
            Measure-Object -Minimum).Minimum
        $top = ($words | ForEach-Object {{ $_.BoundingRect.Y }} |
            Measure-Object -Minimum).Minimum
        $right = ($words | ForEach-Object {{
            $_.BoundingRect.X + $_.BoundingRect.Width }} |
            Measure-Object -Maximum).Maximum
        $bottom = ($words | ForEach-Object {{
            $_.BoundingRect.Y + $_.BoundingRect.Height }} |
            Measure-Object -Maximum).Maximum
        $x = $left / $w
        $y = (($top + $bottom) / 2) / $h
        $lineW = ($right - $left) / $w
        $lineH = ($bottom - $top) / $h
    }}
    [string]::Format([System.Globalization.CultureInfo]::InvariantCulture, "{{0:F4}}`t{{1:F4}}`t{{2:F4}}`t{{3:F4}}`t{{4}}", $y, $x, $lineW, $lineH, $_.Text)
}}
"#);
    let mut command = std::process::Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
               "-Command", &script])
        .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let (status, stdout, stderr) = run_child_bounded(
        command, std::time::Duration::from_secs(20))
        .map_err(|e| format!("OCR {e}"))?;
    if !status.success() {
        return Err(format!("OCR exit {}: {}", status,
            String::from_utf8_lossy(&stderr).chars().take(300).collect::<String>()));
    }
    let text = String::from_utf8_lossy(&stdout).to_string();
    Ok(parse_ocr_output(&text))
}
#[cfg(not(windows))]
fn ocr_image_text(_path: &std::path::Path)
    -> Result<Vec<vaal_core::expedition::OcrLine>, String> {
    Err("Expedition scan is Windows only".into())
}

/// Parse y, x, width, height, text rows from the OCR script.
/// Zero and negative geometry is a failed rectangle, never a
/// line at the capture corner.
fn parse_ocr_output(text: &str)
    -> Vec<vaal_core::expedition::OcrLine> {
    text.lines().take(128).map(|line| {
        let mut parts = line.splitn(5, '\t');
        let parsed = (parts.next(), parts.next(), parts.next(),
                      parts.next(), parts.next());
        match parsed {
            (Some(y), Some(x), Some(w), Some(h), Some(rest)) => {
                let valid = |v: &str| v.trim().parse::<f32>().ok()
                    .filter(|n| *n > 0.0 && *n <= 1.0);
                vaal_core::expedition::OcrLine {
                    text: rest.to_string(),
                    y: valid(y), x: valid(x),
                    width: valid(w), height: valid(h),
                }
            }
            _ => vaal_core::expedition::OcrLine::text_only(line),
        }
    }).collect()
}

/// Filter edit: the old Suggested priced the old filters, so
/// it leaves the header at once. Listings stay visible until
/// the re-search lands, price does not.
fn apply_filter_edit(state: &Arc<Mutex<CheckState>>, item: Arc<Item>) {
    let mut s = lock_state(state);
    s.item = Some(item);
    s.estimate = None;
    s.currency_price = None;
    s.checked_at_unix = 0;
    s.status = "Filters changed. Hover Search.".into();
}

/// Search with the current modifier enabled/Min/Max state. Used by Ctrl+D
/// and by the re-search button after editing modifier filters.
fn run_research(state: Arc<Mutex<CheckState>>, settings: Settings, item: Item) -> bool {
    log(&format!("re-search after filter edit item={} enabled={}/{}",
        item.name, item.modifiers.iter().filter(|m| m.enabled).count(), item.modifiers.len()));
    let Some(permit) = WorkPermit::try_acquire() else {
        queue_pending_intent("re-search", Box::new(move || {
            run_research(state, settings, item);
        }));
        return true;
    };
    let generation = {
        let mut s = lock_state(&state);
        s.generation += 1; s.checking = true; s.checked_at_unix = 0;
        s.search_attempted = true;
        s.estimate = None; s.listings = Arc::new(Vec::new()); 
        s.listing_images.clear(); s.listing_images.shrink_to_fit();
    s.unique_images.clear(); s.unique_images.shrink_to_fit();
        s.search_total = 0; s.search_id.clear(); s.sample_fetched = 0; s.sample_incomplete = false;
        s.expedition = None;
        s.unique_candidates = Arc::new(Vec::new());
        s.status = "Checking live trade...".into(); s.generation
    };
    log(&format!("re-search worker spawning generation={generation}"));
    std::thread::spawn(move || {
        let _permit = permit;
        let state2 = state.clone();
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            search_item(state, settings, item, generation, true)
        })).is_err() {
            log("re-search thread panicked, recovered");
            let mut s = lock_state(&state2); s.checking = false;
            s.status = "Search failed internally, see log.".into();
        }
    });
    true
}


/// Unidentified unique: clipboard carries only the base, so
/// price is meaningless until the user matches the art in game
/// to one candidate (Leonardo Topaz Ring: Call of the
/// Brotherhood / Levinstone / The Burrower). Candidates come
/// from the official index for EVERY base; art is the official
/// item art per candidate. One candidate = no ambiguity, it
/// identifies itself and searches at once. Zero candidates
/// (brand new unique) falls through to the old base search.
fn run_unique_chooser(state: Arc<Mutex<CheckState>>, settings: Settings,
                      mut item: Item, generation: u64,
                      auto_search: bool) -> bool {
    if !uniques::needs_unique_choice(&item) { return false; }
    {
        // While candidates load, show the real base, never
        // the three-line Exceptional clipboard name.
        let mut shown = item.clone();
        shown.name = uniques::canonical_unique_base(&item.base).to_string();
        let mut s = lock_state(&state);
        s.item = Some(Arc::new(shown));
        s.checking = true;
        s.status = format!("Which unique is this {}?",
            uniques::canonical_unique_base(&item.base));
    }
    let candidates = uniques::fetch_unique_candidates(&settings.league, &item);
    if !is_current(&state, generation) { return true; }
    if candidates.len() == 1 {
        let candidate = candidates[0].clone();
        item.name = candidate.name.clone();
        {
            // Name resolves before art download finishes, so
            // the header never sits on the Exceptional base.
            let mut s = lock_state(&state);
            if s.generation == generation {
                s.item = Some(Arc::new(item.clone()));
                s.unique_trend = candidate.trend.clone();
            }
            drop(s);
            wake_ui();
        }
        // Candidate official art seeds the overlay. Falling
        // through to base art painted a generic club for
        // Serle's Grit (Leonardo 2026-12-28).
        let cache_key = vaal_core::waystones::unique_art_key(&candidate.name, &candidate.base);
        let name_fetch = candidate.name.clone();
        let base_fetch = candidate.base.clone();
        let url_fetch = candidate.icon_url.clone();
        let art_state = state.clone();
        let art_candidate = candidate.clone();
        std::thread::spawn(move || {
        if let Some(bytes) = fetch_icon_singleflight(&cache_key, move || {
            url_fetch.as_deref().and_then(trade::fetch_image_bytes)
                .or_else(|| {
                    let mut probe = Item::default();
                    probe.rarity = "Unique".into();
                    probe.name = name_fetch;
                    probe.base = base_fetch;
                    trade::fetch_item_icon_fallback(&probe)
                })
        }) {
            icon_cache_save(&cache_key, &bytes);
            let mut s = lock_state(&art_state);
            if s.generation == generation {
                insert_bounded(&mut s.unique_images,
                    cache_key.clone(), bytes.clone());
                insert_bounded(&mut s.item_icon_cache,
                    cache_key, bytes.clone());
                s.item_image = Some(Arc::new(bytes));
                s.item_art_official = true;
                s.unique_trend = art_candidate.trend.clone();
            }
            drop(s);
            wake_ui();
        }
        });
        log(&format!("unique chooser single candidate auto base={} name={}", item.base, item.name));
        search_item(state, settings, item, generation, auto_search);
        return true;
    }
    if candidates.is_empty() { return false; }
    {
        let mut s = lock_state(&state);
        s.unique_candidates = Arc::new(candidates.clone());
        s.checking = false;
        s.status = format!("Unidentified {}: pick the art you see in game.",
            uniques::canonical_unique_base(&item.base));
    }
    // Official art per candidate, disk cache first so repeat
    // choosers paint instantly. Capped at two downloads and
    // cancelled by generation like post-price icons.
    {
        let jobs: Vec<IconJob> = candidates.into_iter().map(|candidate| {
            let st = state.clone();
            let base = item.base.clone();
            Box::new(move || {
                let cache_key = vaal_core::waystones::unique_art_key(&candidate.name, &candidate.base);
                let name_fetch = candidate.name.clone();
                let url_fetch = candidate.icon_url.clone();
                let bytes = fetch_icon_singleflight(&cache_key, move || {
                    url_fetch.as_deref()
                        .and_then(trade::fetch_image_bytes)
                        .or_else(|| {
                            let mut probe = Item::default();
                            probe.rarity = "Unique".into();
                            probe.name = name_fetch;
                            probe.base = base;
                            trade::fetch_item_icon_fallback(&probe)
                        })
                });
                if let Some(bytes) = bytes {
                    let mut s = lock_state(&st);
                    if s.generation == generation {
                        insert_bounded(&mut s.unique_images, cache_key.clone(), bytes.clone());
                        insert_bounded(&mut s.item_icon_cache,
                            cache_key, bytes);
                        drop(s);
                        wake_ui();
                    }
                }
            }) as IconJob
        }).collect();
        let st = state.clone();
        std::thread::spawn(move || {
            run_post_price_icon_jobs(&st, generation, jobs);
        });
    }
    true
}

fn search_item(state: Arc<Mutex<CheckState>>, settings: Settings, mut item: Item, generation: u64, auto_search: bool) {
        if run_unique_chooser(state.clone(), settings.clone(), item.clone(), generation, auto_search) {
            return;
        }
        let _live_search_guard = LiveSearchGuard::new(auto_search);
        // Anointment liquid cost: fresh cache applies at once,
        // stale cache refreshes in background and updates the
        // Allocates checkbox only if the user has not edited
        // filters or searched yet. Ctrl+D never waits on it.
        {
            let ids = vaal_core::anointment::price_liquid_ids(&item);
            if !ids.is_empty() {
                let cached = trade::cached_liquid_prices(&settings.league);
                let mut immediate = cached.as_ref()
                    .map(|prices| (**prices).clone())
                    .unwrap_or_default();
                for (id, price) in trade::cached_liquid_prices_from_rates(
                    &settings.league, &ids) {
                    immediate.entry(id).or_insert(price);
                }
                if !immediate.is_empty() {
                    vaal_core::anointment::apply_anointment_defaults(
                        &mut item, Some(&immediate));
                }
                let complete = cached.as_ref().map(|p|
                    ids.iter().all(|id| p.contains_key(id))).unwrap_or(false);
                // Background liquid only while it can still
                // apply: a manual item waiting for filters. In
                // auto search the old thread waited for the live
                // search, spent an exchange, then discarded the
                // result because search_attempted was already true.
                if !complete && !auto_search {
                    let snapshot: Vec<(bool, Option<u64>, Option<u64>)> =
                        item.modifiers.iter().map(|m| (m.enabled,
                            m.min.map(f64::to_bits),
                            m.max.map(f64::to_bits))).collect();
                    let st = state.clone();
                    let league = settings.league.clone();
                    let rate = settings.divine_rate_exalted;
                    std::thread::spawn(move || {
                        if !wait_for_live_search_priority(&st, generation) {
                            return;
                        }
                        {
                            let s = lock_state(&st);
                            if s.generation != generation
                                || s.search_attempted {
                                log("anointment liquid skipped, no longer applicable");
                                return;
                            }
                        }
                        let prices = trade::fetch_liquid_prices(
                            &league, &ids, rate);
                        if prices.is_empty() { return; }
                        let mut s = lock_state(&st);
                        if s.generation != generation || s.search_attempted {
                            return;
                        }
                        if let Some(current) = s.item.clone() {
                            let now: Vec<(bool, Option<u64>, Option<u64>)> =
                                current.modifiers.iter().map(|m| (m.enabled,
                                    m.min.map(f64::to_bits),
                                    m.max.map(f64::to_bits))).collect();
                            if now != snapshot { return; }
                            let mut updated = (*current).clone();
                            vaal_core::anointment::apply_anointment_defaults(
                                &mut updated, Some(&prices));
                            s.item = Some(Arc::new(updated));
                            drop(s);
                            wake_ui();
                        }
                    });
                }
            }
        }
        // 7-day trend only where a real series exists, after
        // the live search. Waystone, tablet, rare and magic
        // gear spawn no trend thread at all.
        if uniques::trend_eligible(&item) {
            let st = state.clone();
            let league = settings.league.clone();
            let probe = item.clone();
            std::thread::spawn(move || {
                if !wait_for_live_search_priority(&st, generation) {
                    return;
                }
                if let Some(trend) = uniques::fetch_item_trend(&league, &probe) {
                    let mut s = lock_state(&st);
                    if s.generation == generation {
                        log(&format!("item trend name={} change={:.1}%", probe.name, trend.total_change));
                        s.unique_trend = Some(trend);
                        drop(s);
                        wake_ui();
                    }
                }
            });
        }
        {
            let mut s = lock_state(&state);
            s.status = if auto_search {
                format!("Checking {} live in {}...", item.name, settings.league)
            } else {
                "Check what you want, then hover Search.".into()
            };
            s.item = Some(Arc::new(item.clone()));
            s.item_art_official = false;
            // Keep the known correct art for this base/name while
            // searching and if the icon fallback later fails.
            // Zero results is a normal state, never an error box.
            let icon_key = vaal_core::waystones::item_icon_key(&item);
            if let Some(bytes) = vaal_core::waystones::instant_item_icon(&item) {
                // Embedded Waystone tier art: instant, before search.
                s.item_image = Some(Arc::new(bytes.to_vec()));
                insert_bounded(&mut s.item_icon_cache, icon_key.clone(), bytes.to_vec());
                log(&format!("item icon embedded instant key={icon_key} bytes={}", bytes.len()));
            } else if let Some(bytes) = embedded_base_art(&item) {
                s.item_image = Some(Arc::new(bytes.to_vec()));
                insert_bounded(&mut s.item_icon_cache, icon_key.clone(), bytes.to_vec());
                log(&format!("item icon embedded base instant base={}", item.base));
            } else if let Some(bytes) = embedded_currency_art(&item.name) {
                s.item_image = Some(Arc::new(bytes.to_vec()));
                log("item icon embedded currency instant");
            } else if let Some(bytes) = s.item_icon_cache.get(&icon_key) {
                s.item_image = Some(Arc::new(bytes.clone()));
            } else if let Some(bytes) = icon_cache_load(&icon_key) {
                log(&format!("item icon disk cache instant key={icon_key} bytes={}", bytes.len()));
                insert_bounded(&mut s.item_icon_cache, icon_key.clone(), bytes.clone());
                s.item_image = Some(Arc::new(bytes));
            } else {
                // Never stale other-item art (ring on staff screenshot).
                s.item_image = None;
            }
            // Never show the previous item's skill icon on this one.
            s.skill_image = None;
            s.skill_image_for = item.grants_skill.clone().unwrap_or_default();
            s.skill_image_pending = item.grants_skill.is_some();
            s.skill_image_pending_since_ms = now_ms();
        }
        // Granted skill icon FIRST on its own thread: it used to
        // queue behind the base-art preload in the shared icon
        // thread, so a slow base fetch delayed/missed the icon.
        if let Some(skill) = item.grants_skill.clone() {
            let state_skill = state.clone();
            std::thread::spawn(move || {
                if !wait_for_live_search_priority(&state_skill, generation) {
                    let mut s = lock_state(&state_skill);
                    if s.generation == generation
                        && s.skill_image_for == skill {
                        s.skill_image_pending = false;
                    }
                    return;
                }
                let skill_fetch = skill.clone();
                let fetched = fetch_icon_singleflight(
                    &vaal_core::waystones::socketable_art_key("skill", &skill),
                    move || skills::fetch_skill_icon(&skill_fetch));
                let mut s = lock_state(&state_skill);
                if s.generation == generation && s.skill_image_for == skill {
                    s.skill_image_pending = false;
                    match fetched {
                        Some(bytes) => {
                            log(&format!("grants skill icon ready skill={skill} bytes={}", bytes.len()));
                            insert_bounded(&mut s.socketable_images, skill.clone(), bytes.clone());
                            s.skill_image = Some(bytes);
                        }
                        None => log(&format!("grants skill icon unresolved skill={skill}, text only")),
                    }
                    drop(s);
                    wake_ui();
                }
            });
        }
        // Socketable icons load in parallel, never blocking
        // the trade search (embedded Aldur art is instant anyway).
        {
            let state_icons = state.clone();
            let item_icons = item.clone();
            std::thread::spawn(move || {
                let t = std::time::Instant::now();
                // Decoration after price: embedded and disk art
                // already painted above, network art waits for
                // the live search instead of competing with it.
                if !wait_for_live_search_priority(&state_icons, generation) {
                    return;
                }
                // Currency art FIRST: it used to queue behind the
                // slow poe2db base-page fallback, so the currency
                // image arrived late (Leonardo).
                if trade::is_currency_item(&item_icons)
                    && lock_state(&state_icons).item_image.is_none() {
                    if let Some(id) = trade::currency_id_for_item(&item_icons) {
                        let id_fetch = id.clone();
                        if let Some(bytes) = fetch_icon_singleflight(
                            &vaal_core::waystones::currency_art_key(&id),
                            move || trade::fetch_currency_icon(&id_fetch)) {
                            let mut st = lock_state(&state_icons);
                            if st.generation == generation {
                                insert_bounded(&mut st.currency_images, id, bytes.clone());
                                st.item_image = Some(Arc::new(bytes));
                                st.item_art_official = true;
                                log("currency icon ready parallel first");
                                drop(st);
                                wake_ui();
                            }
                        }
                    }
                }
                // Base art preloads in parallel with the search,
                // never after price. Listing icons stay async after.
                if vaal_core::waystones::instant_item_icon(&item_icons).is_none()
                    && lock_state(&state_icons).item_image.is_none() {
                    let preload_item = item_icons.clone();
                    if let Some(bytes) = fetch_icon_singleflight(
                        &vaal_core::waystones::item_icon_key(&item_icons),
                        move || trade::fetch_item_icon_fallback(&preload_item)) {
                        let mut st = lock_state(&state_icons);
                        if st.generation == generation && !st.item_art_official
                            && st.item.as_ref().map(|i| i.base == item_icons.base
                            && i.name == item_icons.name).unwrap_or(false) {
                            insert_bounded(&mut st.item_icon_cache,
                                vaal_core::waystones::item_icon_key(&item_icons), bytes.clone());
                            st.item_image = Some(Arc::new(bytes));
                            log("item icon base preload ready parallel");
                            drop(st);
                            wake_ui();
                        }
                    }
                }
                for m in &item_icons.modifiers {
                    if m.has_origin(&Origin::Essence) {
                        log(&format!("essence mod identity={:?} text={}", m.essence, m.name));
                    }
                }
                let mut names: Vec<String> = Vec::new();
                for name in item_icons.own_runes() {
                    let name = socketables::canonical_socketable_name(&name);
                    if !names.contains(&name) { names.push(name); }
                }
                for name in names {
                    if lock_state(&state_icons).socketable_images.contains_key(&name) { continue; }
                    let name_fetch = name.clone();
                    match fetch_icon_singleflight(
                        &vaal_core::waystones::socketable_art_key("rune", &name),
                        move || socketables::fetch_socketable_icon(&name_fetch)) {
                        Some(bytes) => {
                            insert_bounded(&mut lock_state(&state_icons).socketable_images, name, bytes);
                            wake_ui();
                        }
                        None => log(&format!("socketable icon unresolved name={name}, text only")),
                    }
                }
                log(&format!("timing phase=icons_parallel ms={}", t.elapsed().as_millis()));
            });
        }
        if !auto_search {
            // Item + mods + art show, nothing searched yet:
            // only pseudo resistance/Life are checked and Search shows
            // for the hover until a search runs (Leonardo 2026-12-25).
            let mut s = lock_state(&state);
            if s.generation == generation {
                s.checking = false;
                s.status = "Check what you want, then hover Search.".into();
            }
            log(&format!("overlay waiting for user filters item={}", item.name));
            wake_ui();
            return;
        }
        if !is_current(&state, generation) {
            log(&format!("stale check discarded before trade search generation={generation}"));
            return;
        }
        {
            let mut s = lock_state(&state);
            if s.generation == generation { s.search_attempted = true; }
        }
        let settings = settings;
        let ninja_down = false;
        // Stale saved rate never blocks the search: the trade
        // search converts with the parallel poe.ninja rates
        // map, and this background refresh only updates the
        // header rate for next time. Serial here used to add
        // up to 3s before GGG even saw the query.
        if settings.rate_stale(now_unix()) {
            let st = state.clone();
            let league = settings.league.clone();
            std::thread::spawn(move || {
                if let Some((rate, chaos)) =
                    trade::fetch_currency_rates(&league) {
                    set_rate_pair(&st, rate, chaos);
                    // Save only rate fields onto the freshest
                    // settings on disk: a whole clone captured
                    // before the fetch could revert a user
                    // change made while it ran.
                    let mut fresh = Settings::load();
                    fresh.divine_rate_exalted = rate;
                    fresh.chaos_per_divine = chaos;
                    fresh.divine_rate_updated_unix = now_unix();
                    let _ = fresh.save();
                    wake_ui();
                }
            });
        }
        // Always a new live search. No listing/estimate cache exists.
        let t_search = std::time::Instant::now();
        log(&format!("live trade search start generation={generation} item={} league={}", item.name, settings.league));
        let progress_state = state.clone();
        let mut on_progress = move |progress: trade::SearchProgress| {
            let mut s = lock_state(&progress_state);
            if s.generation != generation { return; }
            if progress.divine_in_exalted > 0.0
                && progress.divine_in_exalted.is_finite()
                && progress.chaos_per_divine > 0.0
                && progress.chaos_per_divine.is_finite() {
                s.divine_rate_exalted = progress.divine_in_exalted;
                s.chaos_per_divine = progress.chaos_per_divine;
            }
            s.search_id = progress.id;
            s.search_total = progress.total;
            s.sample_fetched = progress.sample_fetched;
            if !progress.listings.is_empty() {
                s.listings = Arc::new(progress.listings);
                s.status = "Loading more listings...".into();
            } else if !progress.complete_sample {
                s.status = "Trade answered. Fetching listings...".into();
            }
            // Progressive rows only. Suggested stays empty
            // until the complete current sample lands.
            s.estimate = None;
            s.checking = true;
            drop(s);
            wake_ui();
        };
        let cancel_state = state.clone();
        let cancel = move || !is_current(&cancel_state, generation);
        match trade::search_with_progress_cancel(&settings.league, &item,
            settings.divine_rate_exalted, settings.chaos_per_divine,
            &mut on_progress, &cancel) {
            Ok(result) if is_current(&state, generation) => {
                // Generic no-stat listings never price the item.
                let est = if result.generic || result.listings.is_empty()
                    || (result.currency_price.is_some() && !trade::is_gem_item(&item)) { None }
                    else { estimate_comparable(&item, &result.listings) };
                let mut s = lock_state(&state);
                if result.divine_in_exalted > 0.0
                    && result.divine_in_exalted.is_finite()
                    && result.chaos_per_divine > 0.0
                    && result.chaos_per_divine.is_finite() {
                    s.divine_rate_exalted = result.divine_in_exalted;
                    s.chaos_per_divine = result.chaos_per_divine;
                }
                s.search_id = result.id;
                s.unmapped = result.unmapped;
                // Own base art only: a listing icon counts only
                // when that listing is the same base (or same
                // unique). Staff07 art for a Voltaic Staff is wrong.
                let icon_url = result.currency_icon_url.clone().filter(|u| !u.is_empty())
                    .or_else(|| result.listings.iter()
                    .find(|l| trade::listing_icon_matches_item(&item, &l.item))
                    .map(|l| if !l.item.icon.is_empty() { l.item.icon.clone() } else { l.icon.clone() }));
                let currencies: Vec<String> = result.listings.iter().map(|l| l.currency.clone()).collect();
                let result_total = result.total;
                let result_generic = result.generic;
                s.sample_fetched = result.listings.len();
                s.sample_incomplete = result.sample_incomplete;
                s.similar = result.similar;
                s.currency_price = result.currency_price.clone();
                s.listings = Arc::new(result.listings);
                s.search_total = result_total;
                // Price is ready NOW; icons fill in after. Waiting
                // for every listing icon read as a slow search.
                s.estimate = est.clone();
                s.checking = false;
                s.checked_at_unix = now_unix();
                s.market = Some(if ninja_down { MarketState::NinjaDown } else { MarketState::Live });
                s.status = if trade::is_gem_item(&item) && result_total == 0 {
                    if s.currency_price.is_some() {
                        "No instant listings. Exchange price above.".into()
                    } else {
                        "No instant listings for this gem.".into()
                    }
                } else if s.currency_price.is_some() && !trade::is_gem_item(&item) {
                    String::new()
                } else if trade::is_currency_item(&item) {
                    "Price unavailable right now. No price invented.".into()
                } else if result.simplified {
                    "Search simplified by trade site: any-origin mods count as normal, unchecked filters left out.".into()
                } else if result.similar {
                    "Similar items: no exact base listings, same checked attributes.".into()
                } else if result_total == 0 {
                    // EE2 exactly: zero is zero, no auto-relax and
                    // no price. User unchecks a modifier, Search.
                    "No listings with these filters. Uncheck a modifier and press Search.".into()
                } else if result_generic {
                    "No similar listings with these modifiers. No suggested price from generic listings.".into()
                } else if est.is_some() { "Live".into() }
                    else { String::new() };
                if s.sample_incomplete {
                    // Honest partial sample: a page failed
                    // beside landed pages, price is from the
                    // pages that answered only.
                    if s.status.is_empty() {
                        s.status = "Some listing pages failed. Sample incomplete.".into();
                    } else if s.status == "Live" {
                        s.status = "Live. Some listing pages failed, sample incomplete.".into();
                    }
                    log("sample incomplete: failed page beside landed pages");
                }
                log(&format!("timing phase=price_ready ms={} total={result_total} sample_fetched={} estimate_origin={} suggested={:?} valid={} ignored={}",
                    t_search.elapsed().as_millis(), s.sample_fetched,
                    if est.is_some() { "live_search" }
                    else if result_total == 0 { "none_zero" }
                    else if s.currency_price.is_some() { "exchange_or_rates" }
                    else { "none_no_estimate" },
                    est.as_ref().map(|e| e.suggested), est.as_ref().map(|e| e.valid).unwrap_or(0),
                    est.as_ref().map(|e| e.ignored).unwrap_or(0)));
                drop(s);
                // Paint the result now: checking frames repaint
                // at 4fps, so without this wake a landed result
                // waited up to 250ms for the next scheduled
                // frame and the search felt delayed after the
                // market had already answered.
                wake_ui();
                // Post-price icons on a detached thread: this
                // worker held one of two work permits while
                // fetching up to 20 listing icons serially, so
                // the NEXT Ctrl+D could drop or wait behind
                // art that price never needed. Now every icon
                // job shares one capped queue: at most two
                // downloads at once, jobs not started when a
                // new search replaces this generation are
                // cancelled, and each key downloads once with
                // disk cache first (Leonardo).
                {
                let listings = lock_state(&state).listings.clone();
                let mut jobs: Vec<IconJob> = Vec::new();
                // Main item art first in the queue.
                {
                    let state = state.clone();
                    let item = item.clone();
                    jobs.push(Box::new(move || {
                        // Embedded instant art is final: a listing
                        // icon overwriting it left Obsidian
                        // Dagger blank.
                        if vaal_core::waystones::instant_item_icon(&item).is_some()
                            || embedded_base_art(&item).is_some() {
                            return;
                        }
                        let key = vaal_core::waystones::item_icon_key(&item);
                        let item_fetch = item.clone();
                        let official_url = icon_url.clone();
                        let bytes = if let Some(url) = official_url {
                            // Official listing art supersedes any
                            // provisional page fallback or disk
                            // entry. Download by exact URL identity,
                            // then publish under item identity.
                            let url_fetch = url.clone();
                            let fetched = fetch_icon_singleflight(
                                &vaal_core::waystones::listing_art_key(&url),
                                move || trade::fetch_image_bytes(&url_fetch));
                            if let Some(bytes) = &fetched {
                                icon_cache_save(&key, bytes);
                            }
                            fetched.map(|bytes| (bytes, true))
                        } else {
                            fetch_icon_singleflight(&key, move ||
                                trade::fetch_item_icon_fallback(&item_fetch))
                                .map(|bytes| (bytes, false))
                        };
                        match bytes {
                            Some((bytes, official)) => {
                                let mut st = lock_state(&state);
                                if st.generation == generation
                                    && (official || !st.item_art_official) {
                                    insert_bounded(&mut st.item_icon_cache,
                                        key, bytes.clone());
                                    st.item_image = Some(Arc::new(bytes));
                                    if official { st.item_art_official = true; }
                                    drop(st);
                                    wake_ui();
                                }
                            }
                            None => log(&format!(
                                "item icon fallback unavailable item={} base={}, keeping known art",
                                item.name, item.base)),
                        }
                    }));
                }
                // Currency icons for every listing currency.
                {
                    let mut uniq: Vec<String> = Vec::new();
                    for c in currencies { if !uniq.contains(&c) { uniq.push(c); } }
                    for cur in uniq {
                        // Embedded common art is already a
                        // texture, no download job, no network
                        // after price for a price icon.
                        if trade::embedded_currency_icon(&cur).is_some() {
                            continue;
                        }
                        let st = state.clone();
                        jobs.push(Box::new(move || {
                            if lock_state(&st).currency_images.contains_key(&cur) { return; }
                            let key = vaal_core::waystones::currency_art_key(&cur);
                            let cur_fetch = cur.clone();
                            let bytes = fetch_icon_singleflight(&key, move || {
                                trade::fetch_currency_icon(&cur_fetch)
                            });
                            match bytes {
                                Some(bytes) if is_current(&st, generation) => {
                                    insert_bounded(&mut lock_state(&st).currency_images, cur, bytes);
                                    wake_ui();
                                }
                                Some(_) => {}
                                None => log(&format!("currency icon fetch failed currency={cur}, showing name text")),
                            }
                        }));
                    }
                }
                // Listing item icons for the eye hover compare
                // panel: distinct URLs only, capped at 20.
                {
                    let mut urls: Vec<String> = Vec::new();
                    for l in listings.iter() {
                        let url = if !l.item.icon.is_empty() { &l.item.icon } else { &l.icon };
                        if !url.is_empty() && !urls.contains(url) { urls.push(url.clone()); }
                        if urls.len() >= 20 { break; }
                    }
                    for url in urls {
                        if lock_state(&state).listing_images.contains_key(&url) { continue; }
                        let st = state.clone();
                        jobs.push(Box::new(move || {
                            // Disk cache keyed by a stable URL
                            // hash, shared in-flight download.
                            let key = vaal_core::waystones::listing_art_key(&url);
                            let url_fetch = url.clone();
                            if let Some(bytes) = fetch_icon_singleflight(&key, move || {
                                trade::fetch_image_bytes(&url_fetch)
                            }) {
                                if is_current(&st, generation) {
                                    let mut state = lock_state(&st);
                                    if state.listing_images.len() < 20 {
                                        insert_bounded(&mut state.listing_images, url, bytes);
                                    }
                                    drop(state);
                                    wake_ui();
                                }
                            }
                        }));
                    }
                }
                // Listing rune and skill icons for quick view.
                {
                    let mut names: Vec<String> = Vec::new();
                    let mut icon_urls: std::collections::HashMap<String, String> =
                        std::collections::HashMap::new();
                    for l in listings.iter() {
                        for (n, url) in &l.item.socketed_icons {
                            icon_urls.entry(n.clone())
                                .or_insert_with(|| url.clone());
                        }
                        for g in &l.item.grants {
                            if let Some(n) = skills::granted_skill_name_from_line(g) {
                                if !names.contains(&n) { names.push(n); }
                            }
                        }
                        for n in &l.item.socketed {
                            let n = socketables::canonical_socketable_name(n);
                            if !names.contains(&n) { names.push(n); }
                        }
                    }
                    for name in names {
                        let st = state.clone();
                        let url = icon_urls.get(&name).cloned();
                        jobs.push(Box::new(move || {
                            if skills::is_granted_skill_name(&name)
                                && !lock_state(&st).skill_descriptions.contains_key(&name) {
                                if let Some(text) = skills::fetch_skill_description(&name) {
                                    if is_current(&st, generation) {
                                        let mut state = lock_state(&st);
                                        if state.skill_descriptions.len() < 32 {
                                            Arc::make_mut(&mut state.skill_descriptions).insert(name.clone(), text);
                                        }
                                    }
                                }
                            }
                            if lock_state(&st).socketable_images.contains_key(&name) { return; }
                            // Official art URL from the listing
                            // itself first, name lookup fallback,
                            // one shared download per name.
                            let key = vaal_core::waystones::socketable_art_key(
                                if skills::is_granted_skill_name(&name) { "skill" } else { "rune" },
                                &name);
                            let name_fetch = name.clone();
                            let bytes = fetch_icon_singleflight(&key, move || {
                                url.as_deref()
                                    .and_then(trade::fetch_image_bytes)
                                    .or_else(|| if skills::is_granted_skill_name(&name_fetch) {
                                        skills::fetch_skill_icon(&name_fetch)
                                    } else {
                                        socketables::fetch_socketable_icon(&name_fetch)
                                    })
                            });
                            if let Some(bytes) = bytes {
                                if is_current(&st, generation) {
                                    insert_bounded(&mut lock_state(&st).socketable_images, name, bytes);
                                    wake_ui();
                                }
                            }
                        }));
                    }
                }
                let state = state.clone();
                std::thread::spawn(move || {
                    run_post_price_icon_jobs(&state, generation, jobs);
                });
                }
                let s = lock_state(&state);
                if s.generation != generation { return; }
                log(&format!("live trade search done generation={generation} listings={} checked_at={} timing_total_ms={}", s.listings.len(), s.checked_at_unix, t_search.elapsed().as_millis()));
            }
            Ok(_) => { log(&format!("stale live search result discarded generation={generation}")); }
            Err(e) => {
                if !is_current(&state, generation) { return; }
                // Search failed: item image and parsed mods still show.
                let error_item = item.clone();
                if let Some(bytes) = fetch_icon_singleflight(
                    &vaal_core::waystones::item_icon_key(&item),
                    move || trade::fetch_item_icon_fallback(&error_item)) {
                    let mut st = lock_state(&state);
                    if st.generation == generation && !st.item_art_official {
                        st.item_image = Some(Arc::new(bytes));
                    }
                }
                let mut s = lock_state(&state);
                s.checking = false;
                s.market = Some(if e.is_rate_limited() { MarketState::RateLimited }
                    else if ninja_down { MarketState::BothDown } else { MarketState::TradeDown });
                // Exact failure kind (429 GGG limit on this
                // connection vs 403 block vs 400 query vs
                // network), never one generic unavailable.
                s.estimate = None;
                s.currency_price = None;
                s.status = e.user_message();
                log(&format!(
                    "live trade search failed generation={generation} estimate_origin=none_error error={e:?} wait_secs={}",
                    e.retry_after_secs()));
                drop(s);
                wake_ui();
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
    if img.width() > 1024 || img.height() > 1024
        || img.width() == 0 || img.height() == 0 {
        log(&format!("texture decode REJECTED dimensions name={name} {}x{}",
            img.width(), img.height()));
        return None;
    }
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

/// Draw texture fitted inside box preserving aspect ratio, never
/// stretched. Item art is tall/wide by slot size; forcing 60x60
/// distorted it (Leonardo v0.1.12).
fn draw_image_fit(ui: &egui::Ui, box_rect: egui::Rect, tex: &egui::TextureHandle) {
    let [tw, th] = tex.size();
    if tw == 0 || th == 0 { return; }
    let scale = (box_rect.width() / tw as f32).min(box_rect.height() / th as f32);
    let size = egui::vec2(tw as f32 * scale, th as f32 * scale);
    let rect = egui::Rect::from_center_size(box_rect.center(), size);
    ui.painter().image(tex.id(), rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE);
}
fn image_fit(ui: &mut egui::Ui, box_size: f32, tex: &egui::TextureHandle) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(box_size, box_size), egui::Sense::hover());
    draw_image_fit(ui, rect, tex);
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

/// Real Lucide "eye" icon (24x24 path: M2 12s3.5-7 10-7 10 7 10 7
/// -3.5 7-10 7-10-7-10-7Z, circle cx12 cy12 r3, stroke 2), drawn
/// as vector paths scaled to `size`, inside a padded hit area so
/// it never sits glued to the price (Leonardo v0.1.40).
fn lucide_eye(ui: &mut egui::Ui, size: f32, active: bool) -> egui::Response {
    let hit = size + d::EYE_PADDING * 2.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(hit, hit), egui::Sense::click());
    // White on hover, and white while this listing quick view
    // is open so the active eye is obvious (Leonardo
    // 2026-12-27), resting color otherwise.
    let color = col(d::eye_color(active, resp.hovered()));
    let p = ui.painter();
    let c = rect.center();
    let k = size / 24.0;
    let pt = |x: f32, y: f32| egui::pos2(c.x + (x - 12.0) * k, c.y + (y - 12.0) * k);
    // Cubic segments of the Lucide eye outline.
    let segs = [((2.0,12.0),(5.5,5.0),(8.5,5.0),(12.0,5.0)),
                ((12.0,5.0),(15.5,5.0),(18.5,5.0),(22.0,12.0)),
                ((22.0,12.0),(18.5,19.0),(15.5,19.0),(12.0,19.0)),
                ((12.0,19.0),(8.5,19.0),(5.5,19.0),(2.0,12.0))];
    let stroke = egui::Stroke::new((2.0 * k).max(1.2), color);
    for (a,b,cc,e) in segs {
        let mut pts = Vec::new();
        for i in 0..=16 {
            let t = i as f32 / 16.0; let u = 1.0 - t;
            let x = u*u*u*a.0 + 3.0*u*u*t*b.0 + 3.0*u*t*t*cc.0 + t*t*t*e.0;
            let y = u*u*u*a.1 + 3.0*u*u*t*b.1 + 3.0*u*t*t*cc.1 + t*t*t*e.1;
            pts.push(pt(x, y));
        }
        p.add(egui::Shape::line(pts, stroke));
    }
    p.circle_stroke(c, 3.0 * k, stroke);
    pointer(resp)
}

/// Chat macro (Leonardo 2026-12-25): in Exiled Exchange the
/// chat never visibly opens on F5. Our 12ms + 4ms pauses gave
/// the game frames to render the open chat between Enter,
/// paste and Enter. The whole sequence now goes out as ONE
/// SendInput batch with zero pauses, so the game drains
/// open, paste and send from its input queue before the next
/// rendered frame and the chat is never drawn.
const VK_RETURN: u16 = 0x0D;
const VK_CONTROL: u16 = 0x11;
const VK_V: u16 = 0x56;
const CHAT_MACRO_KEYS: &[(u16, bool)] = &[
    (VK_RETURN, false), (VK_RETURN, true),
    (VK_CONTROL, false), (VK_V, false),
    (VK_V, true), (VK_CONTROL, true),
    (VK_RETURN, false), (VK_RETURN, true),
];

#[cfg(windows)]
fn send_key_batch(keys: &[(u16, bool)]) -> u32 {
    #[repr(C)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        _pad: u32,
        dw_extra_info: usize,
    }
    #[repr(C)]
    struct Input {
        kind: u32,
        _pad: u32,
        ki: KeybdInput,
        // INPUT's union is sized by MOUSEINPUT on Windows.
        _tail: [u64; 1],
    }
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const _: () = assert!(std::mem::size_of::<Input>() == 40);
    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
        fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
    }
    let inputs: Vec<Input> = keys.iter().map(|&(vk, key_up)| Input {
        kind: INPUT_KEYBOARD,
        _pad: 0,
        ki: KeybdInput {
            w_vk: vk,
            // Scan code too: games reading raw input can ignore a
            // virtual-key-only synthetic event.
            w_scan: unsafe { MapVirtualKeyW(vk as u32, 0) as u16 },
            dw_flags: if key_up { KEYEVENTF_KEYUP } else { 0 },
            time: 0,
            _pad: 0,
            dw_extra_info: 0,
        },
        _tail: [0],
    }).collect();
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(),
                  std::mem::size_of::<Input>() as i32)
    }
}

/// Send a chat command: clipboard first, then Enter, Ctrl+V and
/// Enter as one single SendInput batch with no pauses, so the
/// chat opens and sends inside one input drain and is never
/// rendered. Windows only; the key press is the user's explicit
/// trigger, nothing sends alone.
fn send_chat_command(text: &str) {
    let started = std::time::Instant::now();
    #[cfg(windows)]
    {
        let (process, _title, _pid) = foreground_snapshot();
        if !process.as_deref().map(|p| p.contains("PathOfExile"))
            .unwrap_or(false) {
            log("chat command aborted: PoE2 not foreground");
            return;
        }
    }
    let wrote = arboard::Clipboard::new()
        .and_then(|mut clip| clip.set_text(text.to_string())).is_ok();
    if !wrote {
        // Enter plus paste would send stale clipboard text.
        log("chat command aborted: clipboard write failed");
        return;
    }
    #[cfg(windows)]
    {
        let sent = send_key_batch(CHAT_MACRO_KEYS);
        log(&format!(
            "chat command macro sent one_batch={sent}/{} elapsed_ms={}",
            CHAT_MACRO_KEYS.len(), started.elapsed().as_millis()));
    }
    #[cfg(not(windows))]
    let _ = started;
}


/// In-app PoE login window (official login page, Steam button
/// included). Runs in a SEPARATE PROCESS (same exe,
/// --poe-login-window): tao/wry window creation on a side thread
/// of the eframe process dies with os error 0 on Leonardo's
/// Windows (v0.1.50 screenshot), any_thread or not, because the
/// main thread already owns a winit loop. In the child the login
/// window owns the main thread, the only setup tao guarantees.
/// The child verifies the session, stores it DPAPI itself and
/// prints only "OK\t<account>" on stdout: the cookie value never
/// crosses processes, never logs. Raw errors go to the log only,
/// the UI gets one clean sentence.
const LOGIN_CHILD_ARG: &str = "--poe-login-window";
const LOGIN_FAIL_UI: &str = "Login window could not open. Use Open login in browser below, then paste the POESESSID session.";

#[cfg(windows)]
fn spawn_login_window() -> Receiver<Result<(String, String), String>> {
    let (tx, rx) = sync_channel(1);
    log("poe login button clicked, spawning login child process");
    std::thread::spawn(move || {
        let exe = match std::env::current_exe() {
            Ok(e) => e,
            Err(e) => { log(&format!("poe login current_exe failed: {e}"));
                let _ = tx.send(Err(LOGIN_FAIL_UI.into())); wake_ui(); return; }
        };
        let mut command = std::process::Command::new(exe);
        command.arg(LOGIN_CHILD_ARG);
        let out = run_child_bounded(
            command, std::time::Duration::from_secs(600));
        let (status, stdout, stderr) = match out {
            Ok(o) => o,
            Err(e) => { log(&format!("poe login child failed: {e}"));
                let _ = tx.send(Err(LOGIN_FAIL_UI.into())); wake_ui(); return; }
        };
        let err_text = String::from_utf8_lossy(&stderr);
        if !err_text.trim().is_empty() {
            log(&format!("poe login child stderr: {}", err_text.trim()));
        }
        let text = String::from_utf8_lossy(&stdout);
        let line = text.lines().next().unwrap_or("").trim().to_string();
        log(&format!("poe login child exited status={} result={}",
            status, if line.starts_with("OK\t") { "ok" } else { "not-ok" }));
        if let Some(account) = line.strip_prefix("OK\t").filter(|a| !a.is_empty()) {
            // Child already stored the session DPAPI; load it here
            // so trade requests pick up the account bucket now.
            if vaal_core::auth::load_session() {
                let _ = tx.send(Ok((String::new(), account.to_string()))); wake_ui();
            } else {
                log("poe login child stored session but parent load failed");
                let _ = tx.send(Err(LOGIN_FAIL_UI.into())); wake_ui();
            }
        } else if line == "ERR\tcancelled" {
            let _ = tx.send(Err("Login cancelled.".into())); wake_ui();
        } else {
            let _ = tx.send(Err(LOGIN_FAIL_UI.into())); wake_ui();
        }
    });
    rx
}
#[cfg(not(windows))]
fn spawn_login_window() -> Receiver<Result<(String, String), String>> {
    let (tx, rx) = sync_channel(1);
    let _ = tx.send(Err("Login window is Windows only in this build.".into()));
    rx
}

/// Child-process entry: main thread, tao loop, cookie poll,
/// verify, DPAPI store, one stdout line out. Exit code mirrors it.
#[cfg(windows)]
fn run_login_child() -> i32 {
    use std::io::Write;
    let result = std::panic::catch_unwind(login_window_blocking);
    let (line, code) = match result {
        Ok(Ok((sess, account))) => match vaal_core::auth::save_session(&sess) {
            Ok(()) => { log(&format!("poe login child stored session account={account}"));
                (format!("OK\t{account}"), 0) }
            Err(e) => { log(&format!("poe login child store failed: {e}"));
                ("ERR\tfailed".to_string(), 1) }
        },
        Ok(Err(kind)) => (format!("ERR\t{kind}"), 1),
        Err(e) => {
            let msg = e.downcast_ref::<&str>().map(|v| v.to_string())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".into());
            log(&format!("poe login child panicked: {msg}"));
            ("ERR\tfailed".to_string(), 1)
        }
    };
    println!("{line}");
    let _ = std::io::stdout().flush();
    code
}
#[cfg(not(windows))]
fn run_login_child() -> i32 { println!("ERR\tfailed"); 1 }

/// The login window itself, blocking, on the calling (main)
/// thread. Err is a short kind only: cancelled or failed. Raw
/// tao/wry errors are logged here, never returned to any UI.
#[cfg(windows)]
fn login_window_blocking() -> Result<(String, String), &'static str> {
    use tao::{event::{Event, WindowEvent},
              event_loop::{ControlFlow, EventLoopBuilder},
              platform::windows::WindowBuilderExtWindows,
              window::WindowBuilder};
    // No with_any_thread: this IS the main thread of the child.
    let event_loop = EventLoopBuilder::new().build();
    let window = WindowBuilder::new()
        .with_title("Log in to Path of Exile")
        .with_inner_size(tao::dpi::LogicalSize::new(900.0, 700.0))
        .with_visible(true)
        .with_focused(true)
        .with_always_on_top(true)
        // Background app like Exiled Exchange: tray only, never a
        // taskbar button, even for the login window.
        .with_skip_taskbar(true)
        .build(&event_loop)
        .map_err(|e| { log(&format!("poe login window failed: {e}")); "failed" })?;
    // WebView2 default user-data folder sits beside the exe.
    // Installed under Program Files that folder is read-only and
    // creation fails instantly (Leonardo v0.1.52: click, immediate
    // "could not open"). Force the profile into AppData Roaming,
    // which also persists the PoE session between logins.
    let data_dir = std::env::var_os("APPDATA")
        .map(|a| std::path::PathBuf::from(a).join("VaalValue").join("webview2"))
        .unwrap_or_else(|| std::env::temp_dir().join("VaalValue-webview2"));
    let _ = std::fs::create_dir_all(&data_dir);
    log(&format!("poe login webview2 data dir {}", data_dir.display()));
    let mut web_context = wry::WebContext::new(Some(data_dir));
    let webview = wry::WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url("https://www.pathofexile.com/login")
        .build(&window)
        .map_err(|e| { log(&format!("poe login webview failed: {e}")); "failed" })?;
    window.set_visible(true);
    window.set_focus();
    log("poe login window open in child process, loading official login page");
    // Poll cookies from the first tick, whatever the URL: an
    // already logged-in profile opens on /login showing the
    // account, capture must not wait for a relogin. Every
    // POESESSID candidate is tried, domain cookie first,
    // /api/profile proves it. Metadata logged, values never.
    let started = std::time::Instant::now();
    let mut last_check: Option<std::time::Instant> = None;
    let mut poll = vaal_core::auth::SessionCapturePoll::default();
    let mut last_meta: Vec<String> = Vec::new();
    let mut outcome: Option<Result<(String, String), &'static str>> = None;
    event_loop.run(move |event, _, control_flow| {
        // Wait with a timeout, not Poll: Poll spins a core at
        // 100% for the whole login, which reads as app lag.
        *control_flow = ControlFlow::WaitUntil(
            std::time::Instant::now() + std::time::Duration::from_millis(250));
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            if outcome.is_none() { outcome = Some(Err("cancelled")); }
            finish_login_child(&outcome);
            *control_flow = ControlFlow::Exit;
            return;
        }
        if outcome.is_some() { *control_flow = ControlFlow::Exit; return; }
        if let Some(t) = last_check {
            if t.elapsed() < std::time::Duration::from_millis(500) { return; }
        }
        last_check = Some(std::time::Instant::now());
        let mut jar = webview.cookies().unwrap_or_default();
        if let Ok(mut more) = webview.cookies_for_url("https://www.pathofexile.com/my-account") {
            jar.append(&mut more);
        }
        let meta: Vec<String> = jar.iter()
            .filter(|c| c.name() == "POESESSID")
            .map(|c| format!("domain={:?} path={:?} http_only={:?} secure={:?} value_len={}",
                c.domain(), c.path(), c.http_only(), c.secure(), c.value().len()))
            .collect();
        if meta != last_meta {
            log(&format!("poe login cookie jar total={} poesessid={} [{}]",
                jar.len(), meta.len(), meta.join("; ")));
            last_meta = meta;
        }
        let cands = vaal_core::auth::order_session_candidates(jar.iter()
            .filter(|c| c.name() == "POESESSID")
            .map(|c| (c.value().to_string(),
                      c.domain().map(String::from),
                      c.path().map(String::from),
                      c.http_only()))
            .collect());
        for sess in cands {
            if !poll.should_verify(&sess, started.elapsed().as_millis() as u64) { continue; }
            log("poe login verifying a POESESSID candidate against /api/profile");
            if let Some(account) = vaal_core::auth::verify_session(&sess) {
                log(&format!("poe login verified account={account}"));
                outcome = Some(Ok((sess, account)));
                finish_login_child(&outcome);
                *control_flow = ControlFlow::Exit;
                return;
            }
            log("poe login candidate not a logged-in account, trying next / still waiting");
        }
    });
    // tao run() diverges on Windows (process exits inside), so
    // reaching here means the loop returned: report what we have.
    outcome.unwrap_or(Err("cancelled"))
}

/// tao EventLoop::run never returns on Windows, so the child
/// stores, prints its one line and exits from inside the loop.
#[cfg(windows)]
fn finish_login_child(outcome: &Option<Result<(String, String), &'static str>>) {
    use std::io::Write;
    let (line, code) = match outcome {
        Some(Ok((sess, account))) => match vaal_core::auth::save_session(sess) {
            Ok(()) => { log(&format!("poe login child stored session account={account}"));
                (format!("OK\t{account}"), 0) }
            Err(e) => { log(&format!("poe login child store failed: {e}"));
                ("ERR\tfailed".to_string(), 1) }
        },
        Some(Err(kind)) => (format!("ERR\t{kind}"), 1),
        None => ("ERR\tfailed".to_string(), 1),
    };
    println!("{line}");
    let _ = std::io::stdout().flush();
    std::process::exit(code);
}

/// Lucide icon drawn as clean stroke paths (24x24 grid), no box
/// behind it. Kinds: settings, gem, keyboard, store, message,
/// refresh, info, chevron-down, check.
fn lucide_icon_at(ui: &egui::Ui, kind: &str, center: egui::Pos2, size: f32, color: egui::Color32) {
    let p = ui.painter();
    let k = size / 24.0;
    let pt = |x: f32, y: f32| egui::pos2(center.x + (x - 12.0) * k, center.y + (y - 12.0) * k);
    let stroke = egui::Stroke::new(2.0 * k, color);
    let line = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|&(x, y)| pt(x, y)).collect(), stroke));
    };
    match kind {
        "chevron-down" => line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]),
        // Lucide chevrons-up / chevrons-down (price trend):
        // m17 11-5-5-5 5 / m17 18-5-5-5 5 and mirrored.
        "chevrons-up" => {
            line(&[(17.0, 11.0), (12.0, 6.0), (7.0, 11.0)]);
            line(&[(17.0, 18.0), (12.0, 13.0), (7.0, 18.0)]);
        }
        "chevrons-down" => {
            line(&[(7.0, 6.0), (12.0, 11.0), (17.0, 6.0)]);
            line(&[(7.0, 13.0), (12.0, 18.0), (17.0, 13.0)]);
        }
        "check" => line(&[(20.0, 6.0), (9.0, 17.0), (4.0, 12.0)]),
        "info" => {
            p.circle_stroke(center, 10.0 * k, stroke);
            line(&[(12.0, 16.0), (12.0, 12.0)]);
            p.circle_filled(pt(12.0, 8.0), 1.2 * k, color);
        }
        "gem" => {
            line(&[(6.0, 3.0), (18.0, 3.0), (22.0, 9.0), (12.0, 22.0), (2.0, 9.0), (6.0, 3.0)]);
            line(&[(2.0, 9.0), (22.0, 9.0)]);
            line(&[(12.0, 22.0), (8.0, 9.0), (12.0, 3.0), (16.0, 9.0), (12.0, 22.0)]);
        }
        "keyboard" => {
            p.rect_stroke(egui::Rect::from_min_max(pt(2.0, 4.0), pt(22.0, 20.0)), 2.0 * k, stroke);
            for (x, y) in [(6.0,8.0),(10.0,8.0),(14.0,8.0),(18.0,8.0),
                           (8.0,12.0),(12.0,12.0),(16.0,12.0)] {
                p.circle_filled(pt(x, y), 1.1 * k, color);
            }
            line(&[(7.0, 16.0), (17.0, 16.0)]);
        }
        "store" => {
            line(&[(15.0,21.0),(15.0,16.0),(14.0,15.0),(10.0,15.0),(9.0,16.0),(9.0,21.0)]);
            line(&[(2.2,10.3),(5.1,6.1),(7.0,2.0),(17.0,2.0),(18.9,6.1),(21.8,10.3),(20.0,13.5),(17.8,10.3),(15.5,13.5),(12.8,10.3),(10.5,13.5),(8.2,10.3),(6.0,13.5),(4.0,10.9),(2.2,10.3)]);
            line(&[(4.0,10.95),(4.0,19.0),(6.0,21.0),(18.0,21.0),(20.0,19.0),(20.0,10.95)]);
        }
        "message" => {
            line(&[(21.0, 15.0), (21.0, 5.0), (3.0, 5.0), (3.0, 15.0), (8.0, 15.0), (8.0, 20.0), (13.0, 15.0), (21.0, 15.0)]);
        }
        "refresh" => {
            // Lucide refresh-cw: two arcs with arrow heads.
            let arc = |a0: f32, a1: f32| {
                let pts: Vec<egui::Pos2> = (0..=20).map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / 20.0;
                    pt(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin())
                }).collect();
                p.add(egui::Shape::line(pts, stroke));
            };
            arc(-1.2, 2.2);
            arc(1.95, 5.35);
            line(&[(21.0, 3.0), (21.0, 8.0), (16.0, 8.0)]);
            line(&[(3.0, 21.0), (3.0, 16.0), (8.0, 16.0)]);
        }
        "scan-search" => {
            line(&[(3.0,7.0),(3.0,5.0),(5.0,3.0),(7.0,3.0)]);
            line(&[(17.0,3.0),(19.0,3.0),(21.0,5.0),(21.0,7.0)]);
            line(&[(21.0,17.0),(21.0,19.0),(19.0,21.0),(17.0,21.0)]);
            line(&[(7.0,21.0),(5.0,21.0),(3.0,19.0),(3.0,17.0)]);
            p.circle_stroke(center, 3.0*k, stroke);
            line(&[(16.0,16.0),(14.1,14.1)]);
        }
        "message-square" => {
            line(&[(22.0,17.0),(20.0,19.0),(6.8,19.0),(4.6,21.2),(2.0,21.3),(2.0,5.0),(4.0,3.0),(20.0,3.0),(22.0,5.0),(22.0,17.0)]);
        }
        "folder-open" => {
            line(&[(6.0,14.0),(7.5,11.1),(9.2,10.0),(20.0,10.0),(21.9,12.5),(20.5,18.5),(18.5,20.0),(4.0,20.0),(2.0,18.0),(2.0,5.0),(4.0,3.0),(7.9,3.0),(9.6,3.9),(10.4,5.1),(12.1,6.0),(18.0,6.0),(20.0,8.0),(20.0,10.0)]);
        }
        "log-out" => {
            line(&[(16.0,17.0),(21.0,12.0),(16.0,7.0)]);
            line(&[(21.0,12.0),(9.0,12.0)]);
            line(&[(9.0,21.0),(5.0,21.0),(3.0,19.0),(3.0,5.0),(5.0,3.0),(9.0,3.0)]);
        }
        "x" => {
            line(&[(18.0,6.0),(6.0,18.0)]);
            line(&[(6.0,6.0),(18.0,18.0)]);
        }
        "download" => {
            line(&[(21.0,15.0),(21.0,19.0),(19.0,21.0),(5.0,21.0),(3.0,19.0),(3.0,15.0)]);
            line(&[(7.0,10.0),(12.0,15.0),(17.0,10.0)]);
            line(&[(12.0,15.0),(12.0,3.0)]);
        }
        "circle-check" => {
            p.circle_stroke(center, 10.0*k, stroke);
            line(&[(9.0,12.0),(11.0,14.0),(15.0,10.0)]);
        }
        "trash" => {
            line(&[(3.0,6.0),(21.0,6.0)]);
            line(&[(19.0,6.0),(19.0,20.0),(17.0,22.0),(7.0,22.0),(5.0,20.0),(5.0,6.0)]);
            line(&[(8.0,6.0),(8.0,4.0),(10.0,2.0),(14.0,2.0),(16.0,4.0),(16.0,6.0)]);
        }
        "bug" => {
            p.rect_stroke(egui::Rect::from_min_max(pt(7.0, 6.0), pt(17.0, 21.0)), 5.0*k, stroke);
            line(&[(12.0,8.0),(12.0,21.0)]);
            line(&[(8.0,2.0),(8.0,6.0)]); line(&[(16.0,2.0),(16.0,6.0)]);
            line(&[(5.0,13.0),(2.0,13.0)]); line(&[(22.0,13.0),(19.0,13.0)]);
            line(&[(5.0,8.0),(3.0,6.0)]); line(&[(19.0,8.0),(21.0,6.0)]);
        }
        "book-open" => {
            line(&[(12.0,7.0),(12.0,21.0)]);
            line(&[(3.0,5.0),(7.0,4.0),(12.0,7.0),(17.0,4.0),(21.0,5.0),(21.0,19.0),(17.0,18.0),(12.0,21.0),(7.0,18.0),(3.0,19.0),(3.0,5.0)]);
        }
        "database" => {
            p.add(egui::Shape::ellipse_stroke(pt(12.0,5.0),
                egui::vec2(9.0*k,3.0*k), stroke));
            line(&[(3.0,5.0),(3.0,19.0),(7.0,21.0),(17.0,21.0),(21.0,19.0),(21.0,5.0)]);
            line(&[(3.0,12.0),(7.0,14.0),(17.0,14.0),(21.0,12.0)]);
        }
        "hammer" => {
            line(&[(15.0,12.0),(8.0,19.0),(5.0,16.0),(12.0,9.0)]);
            line(&[(13.0,7.0),(17.0,3.0),(21.0,7.0),(17.0,11.0),(13.0,7.0)]);
            line(&[(11.0,5.0),(14.0,2.0),(17.0,5.0)]);
        }
        "circle-help" => {
            p.circle_stroke(center, 10.0*k, stroke);
            line(&[(9.5,9.0),(10.5,7.0),(13.5,7.0),(15.0,9.0),(12.0,12.0),(12.0,14.0)]);
            p.circle_filled(pt(12.0,17.0), 1.1*k, color);
        }
        "plus" => {
            line(&[(5.0,12.0),(19.0,12.0)]);
            line(&[(12.0,5.0),(12.0,19.0)]);
        }
        _ => {
            // Lucide settings gear: 8 teeth + center circle.
            let mut pts: Vec<egui::Pos2> = Vec::new();
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                for (da, r) in [(-0.30f32, 6.4f32), (-0.16, 9.2), (0.16, 9.2), (0.30, 6.4)] {
                    let (sin, cos) = (a + da).sin_cos();
                    pts.push(egui::pos2(center.x + cos * r * size / 20.0,
                                        center.y + sin * r * size / 20.0));
                }
            }
            pts.push(pts[0]);
            p.add(egui::Shape::line(pts, stroke));
            p.circle_stroke(center, 3.0 * size / 20.0, stroke);
        }
    }
}

/// Every clickable shows pointer cursor on hover (Leonardo).
fn pointer(resp: egui::Response) -> egui::Response {
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// Approved Settings button: 48 high, surface fill, thin
/// border, uppercase label, optional clean Lucide stroke icon
/// with no box behind it. Primary is gold with dark text.
fn settings_button(ui: &mut egui::Ui, label: &str, icon: Option<&str>,
                   width: Option<f32>, primary: bool, danger: bool) -> egui::Response {
    let text_w = label.chars().count() as f32 * 8.4;
    let natural = text_w + 48.0 + if icon.is_some() { 26.0 } else { 0.0 };
    let w = width.unwrap_or(natural).max(44.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 48.0), egui::Sense::click());
    let resp = pointer(resp);
    let fill = if primary { SETTINGS_GOLD }
        else if resp.hovered() { egui::Color32::from_rgb(0x26,0x34,0x46) }
        else { SETTINGS_SURFACE };
    ui.painter().rect_filled(rect, 0.0, fill);
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32,
        if primary { SETTINGS_GOLD } else { SETTINGS_BORDER }));
    let color = if primary { SETTINGS_SIDEBAR }
        else if danger { egui::Color32::from_rgb(0xf0,0xa4,0x9c) }
        else { SETTINGS_TEXT };
    let label = label.to_uppercase();
    let galley = ui.painter().layout_no_wrap(label.clone(), inter(13.0), color);
    let content_w = galley.size().x + if icon.is_some() { 26.0 } else { 0.0 };
    let mut x = rect.center().x - content_w / 2.0;
    if let Some(icon) = icon {
        lucide_icon_at(ui, icon, egui::pos2(x + 8.0, rect.center().y), 16.0, color);
        x += 26.0;
    }
    paint_galley_centered_y(ui, x, rect.center().y, galley, color);
    resp
}
fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    settings_button(ui, label, None, Some(ui.available_width()), true, false)
}
fn settings_label(ui: &mut egui::Ui, label: &str) {
    ui.add_space(34.0);
    ui.label(txt(&label.to_uppercase(), 13.0, SETTINGS_MUTED));
    ui.add_space(12.0);
}
fn settings_note(ui: &mut egui::Ui, text: &str, size: f32) {
    ui.label(txt(text, size, SETTINGS_MUTED));
}
fn settings_panel<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none().fill(SETTINGS_SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, SETTINGS_BORDER))
        .inner_margin(egui::Margin::same(26.0))
        .show(ui, add).inner
}
fn settings_rule(ui: &mut egui::Ui) {
    ui.add_space(32.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, SETTINGS_BORDER);
}
fn settings_text_edit(ui: &mut egui::Ui, value: &mut String, width: f32,
                      hint: &str, center: bool, password: bool) -> egui::Response {
    let mut edit = egui::TextEdit::singleline(value)
        .font(inter(16.0))
        .text_color(SETTINGS_TEXT)
        .margin(egui::Margin::symmetric(20.0, 16.0))
        .desired_width((width - 40.0).max(20.0))
        .hint_text(egui::RichText::new(hint).font(inter(16.0)).color(SETTINGS_MUTED));
    if center { edit = edit.horizontal_align(egui::Align::Center); }
    if password { edit = edit.password(true); }
    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = SETTINGS_INPUT;
    visuals.widgets.inactive.bg_fill = SETTINGS_INPUT;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, SETTINGS_BORDER);
    visuals.widgets.hovered.bg_fill = SETTINGS_INPUT;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, SETTINGS_BORDER);
    visuals.widgets.active.bg_fill = SETTINGS_INPUT;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, SETTINGS_GOLD);
    visuals.selection.bg_fill = SETTINGS_PURPLE;
    ui.add_sized([width, SETTINGS_CONTROL_H], edit)
}

fn dropdown_list_rect(field: egui::Rect, options: usize) -> egui::Rect {
    dropdown_list_rect_in(field, options, f32::MAX)
}
fn dropdown_list_rect_in(field: egui::Rect, options: usize,
                         screen_bottom: f32) -> egui::Rect {
    let height = (options.min(8) as f32 * 38.0).max(38.0);
    let below = field.bottom();
    let top = if below + height <= screen_bottom {
        below
    } else {
        (field.top() - height).max(0.0)
    };
    egui::Rect::from_min_size(egui::pos2(field.left(), top),
        egui::vec2(field.width(), height))
}

/// Custom dropdown in the approved Settings style: full width,
/// 56 high, dark input, Lucide ChevronDown in gold, surface
/// popup with gold check on the chosen row.
fn custom_dropdown(ui: &mut egui::Ui, id: &str, selected: &str,
                   options: &[String]) -> Option<String> {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, SETTINGS_CONTROL_H), egui::Sense::click()); let resp = pointer(resp);
    let popup_id = egui::Id::new(id).with("popup");
    if resp.clicked() {
        ui.memory_mut(|mem| mem.toggle_popup(popup_id));
        ui.ctx().request_repaint();
    }
    let open = ui.memory(|mem| mem.is_popup_open(popup_id));
    ui.painter().rect_filled(rect, 0.0, SETTINGS_INPUT);
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32,
        if open { SETTINGS_GOLD } else { SETTINGS_BORDER }));
    let galley = ui.painter().layout_no_wrap(selected.to_uppercase(), inter(16.0), SETTINGS_TEXT);
    paint_galley_centered_y(ui, rect.min.x + 20.0, rect.center().y, galley, SETTINGS_TEXT);
    lucide_icon_at(ui, "chevron-down",
        egui::pos2(rect.max.x - 22.0, rect.center().y), 19.0, SETTINGS_GOLD);
    let mut picked = None;
    if open {
        // Own list, never egui popup_below_widget: that helper
        // wraps content in its popup frame before this closure
        // runs, so clearing shadow and stroke inside was too
        // late and Leonardo still saw an inner box, double
        // border and shadow (2026-12-28 photo). One Area, one
        // surface, one border, exact field width, flush rows.
        let list_rect = dropdown_list_rect_in(rect, options.len(),
            ui.ctx().screen_rect().bottom());
        egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(list_rect.min)
            .show(ui.ctx(), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                egui::Frame::none().fill(SETTINGS_SURFACE)
                    .stroke(egui::Stroke::new(1.0_f32, SETTINGS_BORDER))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        egui::ScrollArea::vertical()
                            .id_salt(popup_id.with("scroll"))
                            .max_height(list_rect.height())
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                        for opt in options {
                            let (r, row) = ui.allocate_exact_size(
                                egui::vec2(width, 38.0), egui::Sense::click());
                            let row = pointer(row);
                            if row.hovered() {
                                ui.painter().rect_filled(r, 0.0, SETTINGS_INPUT);
                            }
                            if opt == selected {
                                lucide_icon_at(ui, "check",
                                    egui::pos2(r.min.x + 18.0, r.center().y),
                                    15.0, SETTINGS_GOLD);
                            }
                            let color = if opt == selected {
                                SETTINGS_TEXT
                            } else { SETTINGS_MUTED };
                            let galley = ui.painter().layout_no_wrap(
                                opt.clone(), inter(15.0), color);
                            paint_galley_centered_y(ui, r.min.x + 38.0,
                                r.center().y, galley, color);
                            if row.clicked() { picked = Some(opt.clone()); }
                        }
                            });
                    });
            });
        let clicked_outside = ui.ctx().input(|i| {
            i.pointer.primary_clicked()
                && i.pointer.interact_pos().map(|pos|
                    !rect.contains(pos) && !list_rect.contains(pos))
                    .unwrap_or(false)
        });
        if picked.is_some() || clicked_outside {
            ui.memory_mut(|mem| mem.close_popup());
            ui.ctx().request_repaint();
        }
    }
    picked
}

fn app_surface_visible(app: &App) -> bool {
    vaal_core::overlay::surface_visible(app.overlay.visible,
        app.show_settings, app.toast.is_showing(),
        app.toast.is_pending())
}

fn hotkey_warning_text(error: &str) -> String {
    format!("Keyboard hook failed to install ({error}). Hotkeys will not work; open Settings, Hotkeys for the self test and send the log file.")
}

impl App {
    fn show_overlay(&mut self, ctx: &egui::Context) {
        self.overlay.show(now_ms());
        self.mouse_leave.reset();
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
        self.hide_overlay_reason(ctx, "ui");
    }
    /// Nothing from the last search survives a hide or a
    /// Settings open: item, listings, estimate, expedition,
    /// chooser, compare, travel and their textures/bytes.
    fn clear_last_search(&mut self) {
        self.compare = None; self.compare_pinned = false;
        self.edit_cache = None;
        self.listing_icons.clear(); self.listing_icons.shrink_to_fit();
        self.unique_icons.clear(); self.unique_icons.shrink_to_fit();
        // Hashes must die with their textures. Keeping them
        // made the next identical listing skip decode forever
        // and quick view stayed blank (Woe Branch wand).
        self.art_texture_hashes.retain(|k, _|
            !k.starts_with("listing:") && !k.starts_with("unique:"));
        self.art_texture_hashes.shrink_to_fit();
        self.item_tex = None; self.skill_icon = None;
        self.texture_failures.retain(|k| !k.starts_with("listing:") && !k.starts_with("item:"));
        self.texture_failures.shrink_to_fit();
        self.filters_dirty = false; self.editing_filter = false;
        self.socket_input.clear(); self.socket_input_for = None;
        self.socket_editing = false;
        self.gem_level_input.clear(); self.gem_quality_input.clear();
        self.gem_sockets_input.clear(); self.gem_level_input_for = None;
        self.gem_level_editing = false;
        self.search_hover.reset();
        self.waystone_mods_expanded = false; self.waystone_mods_key.clear();
        self.travel_status.clear(); self.travel_listing_id.clear();
        // travel_rx stays: dropping it would forget an
        // in-flight POST and allow a duplicate on reopen.
        lock_state(&self.state).clear_search();
    }
    fn hide_overlay_reason(&mut self, ctx: &egui::Context, reason: &str) {
        clear_pending_intent();
        clear_inventory_marker();
        PRICE_CHECK_PRESS_SEQ.fetch_add(1,
            std::sync::atomic::Ordering::SeqCst);
        PRICE_CHECK_ITEM_READY.store(0,
            std::sync::atomic::Ordering::SeqCst);
        OVERLAY_SURFACE_OPEN.store(false,
            std::sync::atomic::Ordering::SeqCst);
        self.settings_show_pending = 0;
        self.clear_last_search();
        self.compare_panel_hovered = false;
        COMPARE_PANEL_HOVERED.store(false, std::sync::atomic::Ordering::SeqCst);
        self.mouse_leave.reset();
        self.dragging_header = false;
        self.overlay.hide(); // also clears the pin
        OVERLAY_PINNED.store(false, std::sync::atomic::Ordering::SeqCst);
        lock_state(&self.state).pinned = false;
        log(&format!("{reason} hide overlay to tray"));
        // Off-screen visible, never SW_HIDE yet: one cleared
        // frame must present or the framebuffer still holds
        // the last item image and marked mods for the next
        // Ctrl+D show to flash (Leonardo 2026-12-25).
        #[cfg(windows)]
        { win32_offscreen_for_settings("close clear frame");
          self.clear_frame_pending = 1; }
        #[cfg(not(windows))]
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        ctx.request_repaint();
    }

    /// Every settings entry point (gear, footer Menu, tray,
    /// Shift+Space) funnels here: state, shared atomic, overlay
    /// exemptions and the Win32 resize all move together, logged.
    fn open_settings(&mut self, ctx: &egui::Context, reason: &str) {
        clear_inventory_marker();
        log(&format!("settings open via {reason}: was={} visible={}",
            self.show_settings, self.overlay.visible));
        // Clear first, render Settings hidden, reveal after:
        // the shared window still holds the last item frame.
        self.clear_last_search();
        self.clear_frame_pending = 0;
        self.settings_show_pending = 1;
        self.settings_pending_since_ms = now_ms();
        self.settings_expected_size = SETTINGS_SIZE;
        // Resize to the final Settings size while still
        // off-screen, never during the on-screen reveal:
        // a resize on screen clears the GL surface to the
        // near black clear color until the next frame
        // paints, which is the black screen Leonardo saw.
        #[cfg(windows)]
        { if let Some(expected) =
              win32_offscreen_resize_for_settings("settings open warm frame") {
              self.settings_expected_size = expected;
          }
          OVERLAY_FORCE_HIDE.store(false, std::sync::atomic::Ordering::SeqCst); }
        #[cfg(not(windows))]
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
            egui::vec2(SETTINGS_SIZE[0], SETTINGS_SIZE[1])));
        // Viewport must be visible to eframe or the pending
        // reveal frame never runs (v0.4.20 tray Settings dead:
        // Visible(false) on hide stopped update() entirely).
        // HWND stays OS-visible off-screen above until reveal,
        // and this same update renders Settings, so no stale
        // item frame flashes and frames keep running.
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.show_settings = true;
        self.toast.dismiss();
        self.overlay.settings_open = true;
        self.overlay.show(now_ms());
        self.mouse_leave.reset();
        self.compare = None; self.compare_pinned = false;
        SETTINGS_OPEN.store(true, std::sync::atomic::Ordering::SeqCst);
        // No show here: update() reveals the window only
        // after a hidden Settings frame has presented.
        ctx.request_repaint();
        log(&format!("settings open via {reason}: now=true"));
        // Settings picks up a new version by itself (Leonardo
        // v0.1.94): opening Settings re-checks GitHub in the
        // background, no Check now click needed. A check from
        // the last minute is not repeated, and a known release
        // or a running download is left alone.
        if self.settings.check_updates_on_open && self.update_release.is_none()
            && !self.update_checking && self.update_rx.is_none()
            && now_ms().saturating_sub(self.last_update_check_ms) > 60_000 {
            self.check_update_now();
        }
    }
    fn close_settings(&mut self, ctx: &egui::Context, reason: &str) {
        self.hotkey_capture = None;
        self.hotkey_capture_error.clear();
        set_hotkey_capture_active(false);
        // Debounced edit flushes on close, never waits for
        // a reopen that may come days later.
        if self.settings_save.pending() {
            self.settings_save.clear();
            let _ = self.settings.save();
        }
        log(&format!("settings close via {reason}: was={}", self.show_settings));
        self.settings_show_pending = 0;
        self.show_settings = false;
        self.overlay.settings_open = false;
        self.mouse_leave.reset();
        SETTINGS_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
        #[cfg(windows)] win32_show(reason, OVERLAY_SIZE, true);
        #[cfg(not(windows))]
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
            egui::vec2(OVERLAY_SIZE[0], OVERLAY_SIZE[1])));
        ctx.request_repaint();
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        // Rate fetched on check thread lands in shared state;
        // App.settings copy never saw it (rate loading forever).
        let (state_rate, state_chaos) = {
            let s = lock_state(&self.state);
            (s.divine_rate_exalted, s.chaos_per_divine)
        };
        if state_rate > 0.0 && state_chaos > 0.0 {
            self.settings.divine_rate_exalted = state_rate;
            self.settings.chaos_per_divine = state_chaos;
        }
        // .top exactly: padding 10/12, orb 26, league 12px 800 gold,
        // rate icons 20 gap 6, border-bottom #484a54. Leonardo later
        // rule: X close slot reserved first at the right, league
        // truncates, rate can never push X off screen. Frameless:
        // this bar drags, X hides to tray, never exits.
        let total = ui.available_width();
        let mut close_rect = egui::Rect::NOTHING;
        let rect = band(ui, col(d::TOP_BG), d::TOP_PADDING_X, d::TOP_PADDING_Y, None, |ui| {
            let rate_w = if self.settings.divine_rate_exalted > 0.0 {
                // icon = value icon, plus updated text budget
                26.0 + d::RATE_GAP + 28.0 + d::RATE_GAP + 36.0 + d::RATE_GAP + 26.0
            } else { 76.0 };
            // No gear button in overlay/Verisium header
            // (Leonardo 2026-12-25): Settings stays on tray and
            // Shift+Space. League gets the freed width.
            let league_w = d::header_league_width(total, rate_w);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                cell(ui, d::TOP_ORB_SIZE, d::TOP_ORB_SIZE,
                    egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some(tex) = &self.icon {
                        image_fit(ui, d::TOP_ORB_SIZE, tex);
                    }
                });
                ui.add_space(d::TOP_LEFT_GAP);
                cell(ui, league_w, d::TOP_ORB_SIZE,
                    egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.label(txt("League: ", d::LEAGUE_FONT_SIZE, col(d::TOP_TEXT)));
                    ui.add(egui::Label::new(xbold(&self.settings.league,
                        d::LEAGUE_FONT_SIZE, col(d::LEAGUE_COLOR))).truncate());
                });
                ui.add_space(d::TOP_GAP);
                cell(ui, rate_w, d::TOP_ORB_SIZE,
                    egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    if self.settings.divine_rate_exalted > 0.0 {
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        // Conversion with NO box background
                        // (Leonardo v0.1.46), left to right exactly:
                        // Divine image, 1, =, 301, Exalted image.
                        if let Some(tex) = &self.divine_icon { image_fit(ui, 26.0, tex); }
                        ui.add_space(d::RATE_GAP);
                        centered_label(ui, "1 =", inter_bold(13.0), col(d::TOP_TEXT), 26.0);
                        ui.add_space(d::RATE_GAP);
                        centered_label(ui, &format!("{:.0}", self.settings.divine_rate_exalted), inter_bold(13.0), col(d::RATE_VALUE_COLOR), 26.0);
                        ui.add_space(d::RATE_GAP);
                        if let Some(tex) = &self.exalted_icon { image_fit(ui, 26.0, tex); }
                        });
                    } else {
                        ui.label(txt("rate loading", d::TOP_FONT_SIZE, col(d::TOP_TEXT)));
                    }
                });
                ui.add_space(d::HEADER_CLOSE_GAP);
                let (rect, close) = ui.allocate_exact_size(
                    egui::vec2(d::HEADER_CLOSE_WIDTH, d::HEADER_CLOSE_HEIGHT),
                    egui::Sense::click());
                close_rect = rect; let close = pointer(close);
                let stroke = egui::Stroke::new(2.0_f32,
                    if close.hovered() { col(d::APP_TEXT) } else { col(d::TOP_TEXT) });
                let c = rect.center(); let r = 7.0;
                ui.painter().line_segment([egui::pos2(c.x - r, c.y - r), egui::pos2(c.x + r, c.y + r)], stroke);
                ui.painter().line_segment([egui::pos2(c.x + r, c.y - r), egui::pos2(c.x - r, c.y + r)], stroke);
                if close.clicked() {
                    let ctx = ui.ctx().clone();
                    self.hide_overlay(&ctx);
                }
            });
        });
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5,
            egui::Stroke::new(1.0_f32, col(d::TOP_BORDER_BOTTOM)));
        let drag = ui.interact(rect, egui::Id::new("header-drag"),
            egui::Sense::click_and_drag());
        // The full-width drag layer sits above close and was
        // swallowing its click + tooltip. Route it here.
        if drag.clicked() {
            if let Some(pos) = drag.interact_pointer_pos() {
                if close_rect.contains(pos) {
                    let ctx = ui.ctx().clone();
                    self.hide_overlay(&ctx);
                    return;
                }
            }
        }
        let pointer_on_close = ui.input(|input| input.pointer.hover_pos())
            .or_else(|| drag.interact_pointer_pos())
            .map(|pos| close_rect.contains(pos))
            .unwrap_or(false);
        if pointer_on_close {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if drag.drag_started() && !pointer_on_close {
            self.dragging_header = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.drag_stopped() { self.dragging_header = false; }
    }

    fn currency_tex(&self, id: &str) -> Option<&egui::TextureHandle> {
        self.currency_icons.get(id)
            .or(if id == "divine" { self.divine_icon.as_ref() }
                else if id == "exalted" { self.exalted_icon.as_ref() } else { None })
    }
    /// Icon, amount, currency name (name for every non-Divine
    /// currency, Leonardo rule). Gap is the flex gap of its band.
    fn money(&self, ui: &mut egui::Ui, amount: f64, currency: &str,
             icon_size: f32, font_size: f32, color: egui::Color32, gap: f32) {
        money_row(ui, self.currency_tex(currency), amount, currency,
                  icon_size, font_size, color, gap, true, 11.0, false);
    }
    /// Currency page main price (approved polish): official
    /// currency icon, big number, currency name legible
    /// beside it, all center-aligned by money_row.
    fn money_big(&self, ui: &mut egui::Ui, amount: f64, currency: &str) {
        money_row(ui, self.currency_tex(currency), amount, currency,
                  d::CURRENCY_PRICE_ICON, d::CURRENCY_PRICE_FONT,
                  col(d::PRICE_MAIN_COLOR), d::CURRENCY_PRICE_GAP,
                  true, d::CURRENCY_PRICE_NAME_SIZE, false);
    }
    /// Suggested price (approved mockup 2026-12-30): icon,
    /// number and the currency name written out, "27
    /// Exalted", so the denomination never depends on
    /// reading a small icon. The whole row shrinks to fit
    /// the fixed Suggested column, values unchanged.
    fn money_suggested(&self, ui: &mut egui::Ui, amount: f64, currency: &str) {
        let amount_w = ui.painter().layout_no_wrap(
            format_amount(amount),
            inter_xbold(d::SUGGESTED_FONT_SIZE),
            col(d::PRICE_MAIN_COLOR)).size().x;
        let name_w = ui.painter().layout_no_wrap(
            currency_name(currency), inter_bold(12.0),
            col(d::PRICE_MAIN_COLOR)).size().x;
        let natural = d::SUGGESTED_ICON_SIZE + 6.0 + amount_w
            + 6.0 + name_w;
        let scale = if natural > d::SUGGESTED_WIDTH {
            (d::SUGGESTED_WIDTH / natural).max(0.7)
        } else { 1.0 };
        money_row(ui, self.currency_tex(currency), amount, currency,
                  d::SUGGESTED_ICON_SIZE * scale,
                  d::SUGGESTED_FONT_SIZE * scale,
                  col(d::PRICE_MAIN_COLOR), 6.0 * scale, true,
                  12.0 * scale, true);
    }
    fn listing_money(&self, ui: &mut egui::Ui, l: &Listing) {
        self.money(ui, l.amount, &l.currency, d::LISTING_ICON_SIZE,
                   d::LISTING_PRICE_FONT_SIZE, col(d::LISTING_PRICE_COLOR), d::LISTING_PRICE_GAP);
        // Parenthetical conversion, option B approved by
        // Leonardo 2026-12-27: only the parentheses and
        // everything inside them use Inter Medium 500 in
        // muted grey-blue, with no space inside either parenthesis:
        // (49 Chaos), (128 Exalted), (812 Divine). The main
        // price before it keeps Cinzel numerals and Alegreya
        // SC letters. This one listing_money path serves
        // gear, tablet and gem listings; Suggested, Quick,
        // Fair and the currency table show no conversion.
        if let Some((amt, cur)) = listing_conversion(l.amount, &l.currency,
                l.price_divine, self.settings.divine_rate_exalted,
                self.settings.chaos_per_divine) {
            ui.add_space(d::CONVERSION_GAP);
            conversion_label(ui, &conversion_text(amt, cur),
                             d::LISTING_ICON_SIZE);
        }
    }

    /// Faithful egui rebuild of vaal-value-overlay-original.html at
    /// 512 logical, single column: header, item, chips, price, Why,
    /// modifiers full width, Similar listings below, footer.
    /// item_spacing is zero everywhere; every space is explicit
    /// from vaal_core::design constants.
    fn overlay(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        self.header(ui);
        // Wiki/PoEDB/Why fixed at the bottom with padding, never
        // glued to the edge and never scrolling away; the old
        // hotkey footer text under them is gone (Leonardo).
        let bottom_h = if lock_state(&self.state).expedition.is_some() {
            62.0
        } else { 52.0 };
        let body_h = (ui.available_height() - bottom_h).max(120.0);
        // No scrollbar on the overlay itself (Leonardo): header,
        // item, mods and bottom bar stay fixed; only the price
        // list inside overlay_body scrolls.
        // Reserve the full body height even when the content is
        // short (Verisium with two rewards): allocate_ui shrank to
        // content and pulled the bottom bar up under the rows
        // instead of pinning it to the bottom like the overlay
        // (Leonardo screenshot).
        let (body_rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), body_h), egui::Sense::hover());
        let mut body_ui = ui.new_child(egui::UiBuilder::new()
            .max_rect(body_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)));
        body_ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        self.overlay_body(&mut body_ui);
        self.bottom_bar(ui);
    }
    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        let total = ui.available_width();
        let (base, expedition) = {
            let st = lock_state(&self.state);
            if st.expedition.is_some() { ("Expedition".to_string(), true) }
            else { (st.item.as_ref().map(|i| i.base.clone()).unwrap_or_default(), false) }
        };
        // Verisium has no Why this price (Leonardo): Wiki, PoEDB
        // and Craft of Exile. The item overlay keeps Why and gains
        // Craft of Exile too.
        let labels: &[&str] = if expedition {
            &["Wiki", "PoEDB", "Craft of Exile"]
        } else {
            &["Wiki", "PoEDB", "Craft of Exile", "Why this price?"]
        };
        band(ui, col(d::FOOT_BG), 12.0,
             if expedition { 10.0 } else { 11.0 },
             Some(col(d::PANEL_BORDER)), |ui| {
            ui.set_width(total - d::PANEL_PADDING_X * 2.0);
            let bw = (total - d::PANEL_PADDING_X * 2.0
                - 8.0 * (labels.len() as f32 - 1.0)) / labels.len() as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                for (i, label) in labels.iter().enumerate() {
                    if i > 0 { ui.add_space(8.0); }
                    let button_h = if expedition { 42.0 } else { 30.0 };
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(bw, button_h), egui::Sense::click());
                    let resp = pointer(resp);
                    ui.painter().rect_filled(rect, 6.0,
                        if resp.hovered() { col(d::MOD_HOVER_BG) }
                        else { col(d::VERISIUM_CARD_BG) });
                    ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0_f32,
                        if resp.hovered() { col(d::MOD_HOVER_BORDER) }
                        else { col(d::PANEL_BORDER) }));
                    let font = inter(if labels.len() > 3 { 12.0 } else { 13.0 });
                    let galley = ui.painter().layout_no_wrap(
                        label.to_string(), font, col(d::APP_TEXT));
                    let icon = match *label {
                        "Wiki" => "book-open",
                        "PoEDB" => "database",
                        "Craft of Exile" => "hammer",
                        _ => "circle-help",
                    };
                    if expedition {
                        let content_w = 16.0 + 8.0 + galley.size().x;
                        let x = rect.center().x - content_w / 2.0;
                        lucide_icon_at(ui, icon,
                            egui::pos2(x + 8.0, rect.center().y), 16.0,
                            col(d::APP_TEXT));
                        paint_galley_centered_y(ui, x + 24.0,
                            rect.center().y, galley, col(d::APP_TEXT));
                    } else {
                        paint_galley_centered_y(ui,
                            rect.center().x - galley.size().x / 2.0,
                            rect.center().y, galley, col(d::APP_TEXT));
                    }
                    if resp.clicked() && !base.is_empty() {
                        match *label {
                            "Wiki" => open_url(&hotkeys::wiki_url(&base)),
                            "PoEDB" => open_url(&format!("https://poe2db.tw/us/{}", base.replace(' ', "_"))),
                            "Craft of Exile" => open_url(hotkeys::CRAFT_OF_EXILE_URL),
                            _ => { let v = !lock_state(&self.state).why_open; lock_state(&self.state).why_open = v; }
                        }
                    }
                }
            });
        });
    }
    /// Expedition pillar view, Leonardo approved redesign
    /// 2026-12-31: official art above the centered gold
    /// title, capture stage controls, live reward cards
    /// sorted best first, best card with a green BEST
    /// VISIBLE or BEST PICK pill overlapping its top edge.
    fn expedition_ui(&mut self, ui: &mut egui::Ui, state: &CheckState, total: f32) {
        let Some(exp) = &state.expedition else { return };
        band(ui, col(d::APP_BG), 18.0, 16.0, None, |ui| {
            ui.set_width(total - 36.0);
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(d::VERISIUM_TITLE_ICON,
                        d::VERISIUM_TITLE_ICON), egui::Sense::hover());
                if let Some(tex) = self.currency_tex("verisium") {
                    draw_image_fit(ui, rect, tex);
                }
                ui.add_space(8.0);
                ui.label(bold("VERISIUM PILLAR", 34.0,
                    col(d::LEAGUE_COLOR)));
                ui.add_space(4.0);
                ui.label(txt("EXPEDITION REWARD · LIVE PRICES",
                    12.0, col(d::TOP_TEXT)));
                ui.add_space(14.0);
                let (rule, _) = ui.allocate_exact_size(
                    egui::vec2(total - 36.0, 1.0), egui::Sense::hover());
                ui.painter().rect_filled(rule, 0.0,
                    col(d::PANEL_BORDER));
                ui.add_space(14.0);
                // Stage controls: Photo, OCR, Second Read,
                // Prices, plus Scroll on a partial list.
                // Visual state only, capture logic unchanged.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    let pills = vaal_core::expedition::stage_pills(
                        exp.stage, exp.partial);
                    let widths: Vec<f32> = pills.iter().map(|(label, _)| {
                        ui.painter().layout_no_wrap(
                            label.to_uppercase(), inter(11.5),
                            egui::Color32::WHITE).size().x + 22.0
                    }).collect();
                    let total_w: f32 = widths.iter().sum::<f32>()
                        + (pills.len().saturating_sub(1) as f32) * 7.0;
                    let avail = total - 36.0;
                    ui.add_space(((avail - total_w) / 2.0).max(0.0));
                    for (i, (label, state)) in pills.iter().enumerate() {
                        if i > 0 { ui.add_space(7.0); }
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(widths[i], 26.0),
                            egui::Sense::hover());
                        let (fill, border, text_col) = match state {
                            vaal_core::expedition::PillState::Active =>
                                (col(d::VERISIUM_CARD_BG),
                                 col(d::LEAGUE_COLOR),
                                 col(d::LEAGUE_COLOR)),
                            vaal_core::expedition::PillState::Done =>
                                (col(d::VERISIUM_CARD_BG),
                                 col(d::VERISIUM_BEST_CARD_BORDER), GREEN),
                            vaal_core::expedition::PillState::Pending =>
                                (col(d::VERISIUM_CARD_BG),
                                 col(d::PANEL_BORDER), col(d::TOP_TEXT)),
                        };
                        ui.painter().rect_filled(rect, 5.0, fill);
                        ui.painter().rect_stroke(rect, 5.0,
                            egui::Stroke::new(1.0_f32, border));
                        let galley = ui.painter().layout_no_wrap(
                            label.to_uppercase(), inter(11.5), text_col);
                        ui.painter().galley(egui::pos2(
                            rect.center().x - galley.size().x / 2.0,
                            rect.center().y - galley.size().y / 2.0),
                            galley, text_col);
                    }
                });
                if !exp.status.trim().is_empty() {
                    ui.add_space(9.0);
                    ui.label(txt(&exp.status, 12.0, col(d::TOP_TEXT)));
                }
            });
        });
        if exp.checking && exp.rewards.is_empty() {
            band(ui, col(d::APP_BG), 18.0, 14.0, None, |ui| {
                ui.set_width(total - 36.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.label(xbold("...", 14.0, col(d::LEAGUE_COLOR)));
                    ui.add_space(8.0);
                    ui.label(txt("Reading names and checking live prices...", 14.0, col(d::APP_TEXT)));
                });
            });
            return;
        }
        if exp.rewards.is_empty() {
            band(ui, col(d::APP_BG), 18.0, 14.0, None, |ui| {
                ui.set_width(total - 36.0);
                ui.label(txt("Open the pillar choices in game, then press Alt+E.", 13.0, col(d::APP_TEXT)));
            });
            return;
        }
        let rate = if state.divine_rate_exalted > 0.0 {
            state.divine_rate_exalted
        } else { self.settings.divine_rate_exalted };
        let best_total = exp.rewards.iter()
            .filter_map(|r| r.total_divine()).fold(0.0f64, f64::max);
        // Equal margins both sides, card centered in the
        // overlay (Leonardo 2026-12-27: cutting and
        // decentralized). The position strip lives inside
        // the left margin and never pushes the card.
        band(ui, col(d::APP_BG), d::VERISIUM_LIST_PAD_X, 0.0, None, |ui| {
        let (_, card_w, _) = d::verisium_card_geometry(total);
        ui.set_width(card_w);
        ui.add_space(12.0);
        // Measure every card before allocating the list:
        // real price width first, then the name shrinks or
        // wraps inside what is left, never truncates, and
        // the card height follows the measured name.
        struct CardLayout {
            is_best: bool,
            card_h: f32,
            name_galley: std::sync::Arc<egui::Galley>,
            price_galley: std::sync::Arc<egui::Galley>,
            price_currency: Option<String>,
            price_w: f32,
        }
        let layouts: Vec<CardLayout> = exp.rewards.iter().map(|reward| {
            let is_best = reward.total_divine()
                .map(|t| t > 0.0 && (t - best_total).abs() < f64::EPSILON)
                .unwrap_or(false);
            let pad = if is_best { d::VERISIUM_BEST_CARD_PAD }
                else { d::VERISIUM_CARD_PAD };
            // Denomination follows the market cluster
            // (Divine reads Divine, Chaos reads Chaos),
            // magnitude only as poe.ninja fallback.
            let (price_galley, price_currency) =
                if let Some((amount, currency)) = &reward.unit_display {
                    (ui.fonts(|f| f.layout_job(verisium_price_job(
                        amount * reward.quantity as f64, currency))),
                     Some(currency.clone()))
                } else { match reward.total_divine() {
                    Some(total_divine) if total_divine >= 0.5 => {
                        (ui.fonts(|f| f.layout_job(verisium_price_job(
                            total_divine, "divine"))),
                         Some("divine".to_string()))
                    }
                    Some(total_divine) if rate > 0.0 => {
                        (ui.fonts(|f| f.layout_job(verisium_price_job(
                            total_divine * rate, "exalted"))),
                         Some("exalted".to_string()))
                    }
                    Some(total_divine) => {
                        (ui.fonts(|f| f.layout_job(mixed_number_job(
                            &format_amount(total_divine),
                            inter_xbold(d::SUGGESTED_FONT_SIZE),
                            col(d::PRICE_MAIN_COLOR), 0.0))), None)
                    }
                    None if reward.no_price_reason().is_some() => {
                        (ui.fonts(|f| f.layout_job(mixed_number_job(
                            reward.no_price_reason().unwrap(),
                            inter(12.0), col(d::TOP_TEXT), 0.0))), None)
                    }
                    None if reward.is_boon() => {
                        (ui.fonts(|f| f.layout_job(mixed_number_job(
                            "Permanent, take it",
                            inter(12.0), GREEN, 0.0))), None)
                    }
                    None => {
                        (ui.fonts(|f| f.layout_job(mixed_number_job(
                            "PRICE UNAVAILABLE",
                            inter(11.0), col(d::TOP_TEXT), 0.0))), None)
                    }
                } };
            let price_icon_w = if price_currency.as_deref()
                .map(|c| self.currency_tex(c).is_some())
                .unwrap_or(false) {
                d::VERISIUM_PRICE_ICON + d::VERISIUM_PRICE_GAP
            } else { 0.0 };
            let price_w = price_icon_w + price_galley.size().x;
            let price_h = d::VERISIUM_PRICE_ICON
                .max(price_galley.mesh_bounds.height());
            let has_icon = self.currency_tex(&reward.id).is_some();
            let label = vaal_core::expedition::reward_display_label(
                &reward.name, reward.quantity);
            let name_w = d::verisium_name_width(
                card_w - pad * 2.0, has_icon, price_w);
            let name_galley = verisium_name_galley(
                ui.ctx(), &label, name_w);
            let card_h = d::verisium_card_height(
                is_best, name_galley.size().y, price_h);
            CardLayout { is_best, card_h, name_galley,
                price_galley, price_currency, price_w }
        }).collect();
        let card_heights: Vec<(bool, f32)> = layouts.iter()
            .map(|l| (l.is_best, l.card_h)).collect();
        let content_h = d::verisium_content_height_cards(&card_heights);
        let list_h = d::verisium_list_height(
            content_h, (ui.available_height() - 8.0).max(0.0));
        let (list_rect, _) = ui.allocate_exact_size(
            egui::vec2(card_w, list_h), egui::Sense::hover());
        let mut list_ui = ui.new_child(egui::UiBuilder::new()
            .max_rect(list_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)));
        list_ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        egui::ScrollArea::vertical().id_salt("expedition-rewards")
            .scroll_bar_visibility(
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(&mut list_ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            for (reward, layout) in exp.rewards.iter().zip(layouts.iter()) {
                let is_best = layout.is_best;
                let fill = if is_best {
                    col(d::VERISIUM_BEST_CARD_BG)
                } else { col(d::VERISIUM_CARD_BG) };
                let stroke_color = if is_best {
                    col(d::VERISIUM_BEST_CARD_BORDER)
                } else { col(d::PANEL_BORDER) };
                let radius = if is_best { d::VERISIUM_BEST_CARD_RADIUS }
                    else { d::VERISIUM_CARD_RADIUS };
                let pad = if is_best { d::VERISIUM_BEST_CARD_PAD }
                    else { d::VERISIUM_CARD_PAD };
                // Badge room inside the scroll clip: overlap
                // plus breathing, BEST PICK never cut.
                if is_best { ui.add_space(d::VERISIUM_BADGE_ROOM); }
                let (card_rect, _) = ui.allocate_exact_size(
                    egui::vec2(card_w, layout.card_h),
                    egui::Sense::hover());
                ui.painter().rect_filled(card_rect, radius, fill);
                ui.painter().rect_stroke(card_rect, radius,
                    egui::Stroke::new(1.0_f32, stroke_color));
                let inner = card_rect.shrink2(egui::vec2(pad, pad));
                let center_y = card_rect.center().y;
                let mut name_x = inner.left();
                if let Some(tex) = self.currency_tex(&reward.id) {
                    draw_image_fit(ui, egui::Rect::from_min_size(
                        egui::pos2(name_x,
                            center_y - d::VERISIUM_ROW_ICON / 2.0),
                        egui::vec2(d::VERISIUM_ROW_ICON,
                            d::VERISIUM_ROW_ICON)), tex);
                    name_x += d::VERISIUM_ROW_ICON
                        + d::VERISIUM_NAME_ICON_GAP;
                }
                // Full name, shrunk or wrapped by measurement,
                // glyphs centered on the card center line.
                let name_galley = layout.name_galley.clone();
                ui.painter().galley(egui::pos2(name_x,
                    center_y - name_galley.size().y / 2.0),
                    name_galley, col(d::APP_TEXT));
                // Price right aligned inside the card pad:
                // icon, amount and currency name on one
                // baseline, glyph center on the card center.
                let price_left = inner.right() - layout.price_w;
                let mut price_x = price_left;
                if let Some(currency) = &layout.price_currency {
                    if let Some(tex) = self.currency_tex(currency) {
                        draw_image_fit(ui, egui::Rect::from_min_size(
                            egui::pos2(price_x,
                                center_y - d::VERISIUM_PRICE_ICON / 2.0),
                            egui::vec2(d::VERISIUM_PRICE_ICON,
                                d::VERISIUM_PRICE_ICON)), tex);
                        price_x += d::VERISIUM_PRICE_ICON
                            + d::VERISIUM_PRICE_GAP;
                    }
                }
                paint_galley_centered_y(ui, price_x, center_y,
                    layout.price_galley.clone(),
                    col(d::PRICE_MAIN_COLOR));
                if is_best {
                    // Dark-green BEST PICK pill, white text,
                    // overlapping the card top edge, fully
                    // inside the list clip by badge room.
                    let galley = ui.painter().layout_no_wrap(
                        if exp.partial { "BEST VISIBLE" } else { "BEST PICK" }
                            .to_string(), inter(11.0),
                        egui::Color32::WHITE);
                    let badge_w = galley.size().x
                        + d::VERISIUM_BEST_PICK_PAD_X * 2.0;
                    let badge = egui::Rect::from_min_size(egui::pos2(
                        card_rect.left() + d::VERISIUM_BEST_PICK_LEFT,
                        card_rect.top() - d::VERISIUM_BEST_PICK_H / 2.0),
                        egui::vec2(badge_w, d::VERISIUM_BEST_PICK_H));
                    ui.painter().rect_filled(badge,
                        d::VERISIUM_BEST_PICK_H / 2.0,
                        col(d::VERISIUM_BEST_PICK_BG));
                    paint_galley_centered_y(ui,
                        badge.center().x - galley.size().x / 2.0,
                        badge.center().y, galley,
                        egui::Color32::WHITE);
                }
                ui.add_space(d::VERISIUM_LIST_GAP);
            }
        });
        });
    }
    /// Currency page redesign (Leonardo approved 2026-12-25,
    /// polish approved 2026-12-27): official item image
    /// centered and slightly bigger with a discreet frame,
    /// full name, main price in focus with the official
    /// currency icon, chevron/percent/volume, have/stack,
    /// Best/Bulk/Stock as one bordered section, then the
    /// listings table breathing. Visual only.
    fn currency_ui(&mut self, ui: &mut egui::Ui, state: &CheckState,
                   item: &Item, total: f32) {
        let mut min_stock_toggle = false;
        let mut search_trigger = false;
        let search_visible = search_button_visible(
            state.checking, self.filters_dirty,
            state.checked_at_unix, state.search_attempted);
        if !search_visible { self.search_hover.reset(); }
        band(ui, col(d::CURRENCY_HERO_BG), d::CURRENCY_HERO_PAD_X,
             d::CURRENCY_HERO_PAD_Y, None, |ui| {
            ui.set_width(total - d::CURRENCY_HERO_PAD_X * 2.0);
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                ui.add_space(4.0);
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(d::CURRENCY_ART_W, d::CURRENCY_ART_H),
                    egui::Sense::hover());
                ui.painter().rect_filled(rect, 5.0, col(d::CURRENCY_ART_BG));
                ui.painter().rect_stroke(rect, 5.0,
                    egui::Stroke::new(1.0_f32, col(d::CURRENCY_ART_BORDER)));
                if let Some((_, tex)) = &self.item_tex {
                    draw_image_fit(ui, egui::Rect::from_center_size(
                        rect.center(), egui::vec2(d::CURRENCY_ART_IMG_W,
                            d::CURRENCY_ART_IMG_H)), tex);
                }
                ui.add_space(16.0);
                ui.label(bold(&item.name, d::CURRENCY_NAME_SIZE,
                    col(d::ITEM_NAME_COLOR)));
                ui.add_space(6.0);
                ui.label(txt(&trade::currency_page_category(item),
                    d::CURRENCY_CAT_SIZE, col(d::ITEM_SUB_COLOR)));
                ui.add_space(18.0);
                if let Some((amount, cur)) = &state.currency_price {
                    self.money_big(ui, *amount, cur);
                } else {
                    ui.label(txt(&state.status, 14.0, col(d::TOP_TEXT)));
                }
                if let Some(trend) = &state.unique_trend {
                    ui.add_space(14.0);
                    let rising = trend.total_change >= 0.0;
                    let color = if rising { GREEN }
                        else { col(d::CURRENCY_RED) };
                    // Volume row left-aligned like the mockup,
                    // period and stack stay centered below.
                    ui.allocate_ui_with_layout(
                        egui::vec2(total - d::CURRENCY_HERO_PAD_X * 2.0, 18.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(15.0, 15.0), egui::Sense::hover());
                        lucide_icon_at(ui,
                            if rising { "chevrons-up" } else { "chevrons-down" },
                            rect.center(), 15.0, color);
                        ui.add_space(1.0);
                        ui.label(bold(&format!("{:.0} %",
                            trend.total_change.abs()), 14.0, color));
                        if let Some(volume) = trend.volume_per_hour {
                            ui.add_space(8.0);
                            ui.label(bold(&format!("Volume {} / hour",
                                uniques::format_volume_per_hour(volume)),
                                14.0, col(d::CHIP_COLOR)));
                        }
                        });
                    ui.add_space(12.0);
                    ui.label(txt("Last 7 days", 13.0,
                        col(d::CURRENCY_SECONDARY)));
                }
                if let Some((amount, cur)) = &state.currency_price {
                    let (have, stack) = item.raw_text.lines()
                        .find_map(|l| l.strip_prefix("Stack Size:"))
                        .map(|r| { let mut it = r.trim().split('/');
                            (it.next().and_then(|n| n.trim().parse::<f64>().ok()).unwrap_or(1.0),
                             it.next().and_then(|n| n.trim().parse::<f64>().ok()).unwrap_or(1.0)) })
                        .unwrap_or((1.0, 1.0));
                    ui.add_space(7.0);
                    let unit = currency_label(cur).unwrap_or_else(|| "Divine".into());
                    ui.label(txt(&format!(
                        "You have x{have:.0}: {} {unit} · Stack x{stack:.0}: {} {unit}",
                        format_amount(amount * have),
                        format_amount(amount * stack)),
                        13.5, col(d::ITEM_SUB_COLOR)));
                }
                // Minimum-stock filter by the player's stack,
                // off by default. Toggling is a filter edit:
                // Search appears and hover re-searches with
                // the exchange "minimum", same rule as gems.
                if let Some(have) = trade::item_stack_have(item) {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let mut enabled = item.currency_min_stock.is_some();
                        if settings_check(ui, &mut enabled,
                            &format!("Min stock x{have}")) {
                            min_stock_toggle = true;
                        }
                        if search_visible {
                            ui.add_space(14.0);
                            let pending = self.search_hover.pending();
                            let resp = trade_link_enabled(ui, "Search", !pending);
                            let entered = self.search_hover
                                .on_hover_at(resp.hovered(), now_ms());
                            if let Some(ms) = self.search_hover
                                .remaining_ms(now_ms()) {
                                ui.ctx().request_repaint_after(
                                    std::time::Duration::from_millis(ms.max(1)));
                            }
                            if entered { search_trigger = true; }
                        }
                    });
                }
            });
        });
        if min_stock_toggle {
            let mut edited = item.clone();
            edited.currency_min_stock = if item.currency_min_stock.is_some() {
                None
            } else {
                trade::item_stack_have(item)
            };
            log(&format!("currency min stock edit {:?}",
                edited.currency_min_stock));
            apply_filter_edit(&self.state, Arc::new(edited));
            self.filters_dirty = true;
            wake_interaction(ui);
        }
        if search_trigger {
            let item = { lock_state(&self.state).item.clone() };
            if let Some(it) = item {
                log("search triggered by hover");
                self.filters_dirty = false;
                if !run_research(self.state.clone(),
                    self.settings.clone(), (*it).clone()) {
                    self.filters_dirty = true;
                    lock_state(&self.state).status =
                        "Busy, hover Search again in a moment.".into();
                }
            }
        }
        if state.listings.is_empty() { return; }
        // Best is the modal offer cluster, never one isolated
        // bait row: most rows at the same amount/currency,
        // then deepest stock, then cheapest.
        // Best follows the priced modal cluster: counting
        // rows alone crowned 1-Divine denomination noise
        // (Omen screenshot Best 1 Divine vs real 5 Chaos).
        let mut best: Option<&Listing> = state.currency_price.as_ref()
            .and_then(|(amount, cur)| state.listings.iter()
                .filter(|l| &l.currency == cur
                    && (l.amount - amount).abs() < 0.001)
                .max_by(|a, b| a.stock.partial_cmp(&b.stock)
                    .unwrap_or(std::cmp::Ordering::Equal)));
        let mut best_key = (0usize, 0i64);
        for l in if best.is_some() { &[][..] } else { &state.listings[..] } {
            let count = state.listings.iter().filter(|x|
                x.currency == l.currency && (x.amount - l.amount).abs() < 0.001)
                .count();
            let key = (count, l.stock as i64);
            if best.is_none() || key > best_key
                || (key == best_key && l.price_divine
                    < best.unwrap().price_divine) {
                best = Some(l); best_key = key;
            }
        }
        if let Some(best) = best {
            // Summary and listings on the currency background,
            // sections separated by spacing and thin borders,
            // never one card per row (approved polish).
            self.listing_band_rect = Some(band(ui, col(d::CURRENCY_BG), 16.0, 14.0,
                 Some(col(d::CURRENCY_BORDER)), |ui| {
                let avail = total - 32.0;
                ui.set_width(avail);
                let ratio = if best.bulk_want > 0.0 {
                    format!("{} / {}", format_amount(best.bulk_have),
                        format_amount(best.bulk_want))
                } else { "-".into() };
                let cards = [
                    ("Best", format!("{} {}", format_amount(best.amount),
                        currency_label(&best.currency)
                            .unwrap_or_else(|| "Divine".into()))),
                    ("Bulk", ratio),
                    ("Stock", format!("{:.0} · {} lots", best.stock,
                        trade::fulfillable_lots(best.stock, best.bulk_want))),
                ];
                // One delimited section, three equal columns,
                // vertical dividers between them.
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(avail, d::CURRENCY_SUMMARY_H),
                    egui::Sense::hover());
                ui.painter().rect_filled(rect, 5.0, col(d::CURRENCY_SURFACE));
                ui.painter().rect_stroke(rect, 5.0,
                    egui::Stroke::new(1.0_f32, col(d::CURRENCY_BORDER)));
                let col_w = avail / 3.0;
                for i in 1..3 {
                    let x = rect.min.x + col_w * i as f32;
                    ui.painter().vline(x, rect.y_range(),
                        egui::Stroke::new(1.0_f32,
                            col(d::CURRENCY_DIVIDER_SOFT)));
                }
                for (i, (label, value)) in cards.iter().enumerate() {
                    let cx = rect.min.x + col_w * (i as f32 + 0.5);
                    ui.painter().text(
                        egui::pos2(cx, rect.min.y + 22.0),
                        egui::Align2::CENTER_CENTER, *label,
                        inter(d::CURRENCY_SUMMARY_LABEL_SIZE),
                        col(d::CURRENCY_SECONDARY));
                    ui.painter().text(
                        egui::pos2(cx, rect.min.y + 48.0),
                        egui::Align2::CENTER_CENTER, value,
                        inter_bold(d::CURRENCY_SUMMARY_VALUE_SIZE),
                        egui::Color32::WHITE);
                }
                ui.add_space(16.0);
                let mut curs: Vec<String> = vec![];
                for l in state.listings.iter() {
                    if !curs.contains(&l.currency) { curs.push(l.currency.clone()); }
                }
                let curs_label = curs.iter()
                    .map(|c| currency_name(c)).collect::<Vec<_>>()
                    .join(" / ");
                ui.label(mixed_number_job(&format!("{} matched · {}",
                    trade::matched_count_label(state.search_total), curs_label),
                    inter(d::CURRENCY_MATCHED_SIZE), col(d::TRADE_LINK_COLOR),
                    d::CURRENCY_MATCHED_SIZE * d::LETTER_SPACING_EM));
                ui.add_space(10.0);
                // Mockup column proportions 1.7 / .7 / .7 / .9.
                let unit = avail / 4.0;
                let cols = [unit * 1.7, unit * 0.7, unit * 0.7, unit * 0.9];
                let (head, _) = ui.allocate_exact_size(
                    egui::vec2(avail, d::CURRENCY_TABLE_HEAD_H),
                    egui::Sense::hover());
                ui.painter().rect_filled(head, 0.0, col(d::CURRENCY_HERO_BG));
                ui.painter().hline(head.x_range(), head.top() + 0.5,
                    egui::Stroke::new(1.0_f32, col(d::CURRENCY_BORDER)));
                ui.painter().hline(head.x_range(), head.bottom() - 0.5,
                    egui::Stroke::new(1.0_f32, col(d::CURRENCY_BORDER)));
                let mut hx = head.min.x + 2.0;
                for (i, h) in ["Price", "Bulk", "Stock/Lots", "Listed"].iter().enumerate() {
                    let galley = ui.painter().layout_no_wrap(h.to_string(),
                        inter(d::CURRENCY_TABLE_HEAD_SIZE),
                        col(d::CURRENCY_SECONDARY));
                    let x = if i == 3 {
                        head.max.x - 2.0 - d::LISTING_AGE_RIGHT_INSET
                            - galley.size().x
                    } else { hx };
                    paint_galley_centered_y(ui, x, head.center().y, galley,
                        col(d::CURRENCY_SECONDARY));
                    hx += cols[i];
                }
                let rows: Vec<&Listing> = state.listings.iter().take(5).collect();
                for (ri, l) in rows.iter().enumerate() {
                    let row_top = ui.cursor().top();
                    ui.horizontal(|ui| { ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        cell(ui, cols[0], d::CURRENCY_ROW_H,
                            egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add_space(2.0);
                            self.money(ui, l.amount, &l.currency,
                                d::CURRENCY_ROW_ICON, d::CURRENCY_ROW_FONT,
                                col(d::TRADE_LINK_COLOR), 8.0); });
                        cell(ui, cols[1], d::CURRENCY_ROW_H,
                            egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let ratio = if l.bulk_want > 0.0 {
                                format!("{}/{}", format_amount(l.bulk_have),
                                    format_amount(l.bulk_want))
                            } else { "-".into() };
                            centered_label(ui, &ratio,
                                inter(d::CURRENCY_ROW_FONT),
                                col(d::CHIP_COLOR), d::CURRENCY_ROW_H); });
                        cell(ui, cols[2], d::CURRENCY_ROW_H,
                            egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            centered_label(ui, &format!("{:.0}/{}",
                                l.stock,
                                trade::fulfillable_lots(l.stock, l.bulk_want)),
                                inter(d::CURRENCY_ROW_FONT),
                                col(d::CHIP_COLOR), d::CURRENCY_ROW_H); });
                        cell(ui, cols[3], d::CURRENCY_ROW_H,
                            egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            age_label_right(ui, l.age_minutes, d::CURRENCY_ROW_H); });
                    });
                    if ri + 1 < rows.len() {
                        ui.painter().hline(
                            egui::Rangef::new(ui.min_rect().left(),
                                ui.min_rect().left() + avail),
                            row_top + d::CURRENCY_ROW_H - 0.5,
                            egui::Stroke::new(1.0_f32,
                                col(d::CURRENCY_DIVIDER)));
                    }
                }
            }));
        }
    }

    /// EE2 gem page (Leonardo 2026-12-26, Lundara's Gale,
    /// Rakiata's Flow, Garukhan's Resolve, Atalui's
    /// Bloodletting): lineage supports price on the Currency
    /// Exchange like currency, with the instant table below
    /// in EE2 columns Price, Level, Gem Sockets, Quality,
    /// Listed. No descriptive effect line is a modifier row.
    /// Level, Quality and Sockets boxes are born filled
    /// at the protection thresholds (19, 16, 3), blank is
    /// Any, editing marks dirty and hover Search re-searches
    /// with mins, never exact.
    fn gem_ui(&mut self, ui: &mut egui::Ui, state: &CheckState,
              item: &Arc<Item>, total: f32) {
        if !self.gem_level_input_for.as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, item)) {
            self.gem_level_input_for = Some(item.clone());
            self.gem_level_input = item.gem_level_filter
                .map(|n| n.to_string()).unwrap_or_default();
            self.gem_quality_input = item.gem_quality_filter
                .map(|n| n.to_string()).unwrap_or_default();
            self.gem_sockets_input = item.gem_sockets_filter
                .map(|n| n.to_string()).unwrap_or_default();
        }
        let mut level_input = std::mem::take(&mut self.gem_level_input);
        let mut quality_input = std::mem::take(&mut self.gem_quality_input);
        let mut sockets_input = std::mem::take(&mut self.gem_sockets_input);
        let mut level_editing = false;
        let mut gem_change: Option<(Option<u32>, Option<u32>, Option<u32>)> = None;
        band(ui, col(d::ITEM_BG), d::ITEM_PADDING, 18.0, None, |ui| {
            ui.set_width(total - d::ITEM_PADDING * 2.0);
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(112.0, 112.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 8.0,
                    egui::Color32::from_rgb(0x1b,0x22,0x30));
                if let Some((_, tex)) = &self.item_tex {
                    draw_image_fit(ui, egui::Rect::from_center_size(
                        rect.center(), egui::vec2(96.0, 96.0)), tex);
                }
                ui.add_space(14.0);
                ui.label(bold(&item.name, 26.0, col(d::ITEM_NAME_COLOR)));
                ui.add_space(4.0);
                let category = item.item_class.trim()
                    .trim_end_matches('s');
                let category = if category.is_empty() { "Gem" } else { category };
                ui.label(txt(&format!("{} · {}", category,
                    if item.twice_corrupted { "Twice Corrupted" }
                    else if item.corrupted { "Corrupted" }
                    else { "Not Corrupted" }),
                    13.0, col(d::ITEM_SUB_COLOR)));
                ui.add_space(16.0);
                // Fresh instant estimate is the headline;
                // generic poe.ninja lineage rate is fallback
                // only, it has no variant split.
                if let Some((amount, cur, _from_est)) = gem_headline(
                    state.estimate.as_ref(),
                    state.currency_price.as_ref()) {
                    self.money(ui, amount, &cur, 34.0, 38.0,
                        col(d::PRICE_MAIN_COLOR), 10.0);
                } else if state.checking {
                    ui.label(txt(&state.status, 14.0, col(d::TOP_TEXT)));
                } else {
                    ui.label(txt(&state.status, 14.0, col(d::TOP_TEXT)));
                }
                if let Some(trend) = &state.unique_trend {
                    ui.add_space(10.0);
                    let rising = trend.total_change >= 0.0;
                    let color = if rising { GREEN }
                        else { egui::Color32::from_rgb(240, 120, 110) };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(15.0, 15.0), egui::Sense::hover());
                        lucide_icon_at(ui,
                            if rising { "chevrons-up" } else { "chevrons-down" },
                            rect.center(), 15.0, color);
                        ui.add_space(1.0);
                        ui.label(bold(&format!("{:.0} %",
                            trend.total_change.abs()), 13.0, color));
                        if let Some(volume) = trend.volume_per_hour {
                            ui.add_space(8.0);
                            ui.label(bold(&format!("Volume {} / hour",
                                uniques::format_volume_per_hour(volume)),
                                13.0, color));
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(txt("Last 7 days", 11.0, col(d::TOP_TEXT)));
                }
                if let Some(est) = &state.estimate {
                    ui.add_space(10.0);
                    ui.label(mixed_number_job(&format!(
                        "Quick {} · Fair {}",
                        format_amount(est.quick_amount),
                        format_amount(est.fair_amount)),
                        inter(12.0), col(d::TOP_TEXT),
                        12.0 * d::LETTER_SPACING_EM));
                }
            });
        });
        self.editing_filter = self.gem_level_editing;
        // Level, Quality, Sockets min filter row.
        let mut search_trigger = false;
        let search_visible = search_button_visible(
            state.checking, self.filters_dirty,
            state.checked_at_unix, state.search_attempted);
        if !search_visible { self.search_hover.reset(); }
        band(ui, col(d::PANEL_BG), d::PANEL_PADDING_X, d::PANEL_PADDING_Y,
             Some(col(d::PANEL_BORDER)), |ui| {
            ui.set_width(total - d::PANEL_PADDING_X * 2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let mut changed = false;
                for (label, input, salt) in [
                    ("Level", &mut level_input, "gem-level-input"),
                    ("Quality", &mut quality_input, "gem-quality-input"),
                    ("Gem sockets", &mut sockets_input, "gem-sockets-input"),
                ] {
                    centered_label(ui, label, inter_bold(12.0),
                        col(d::APP_TEXT), 24.0);
                    ui.add_space(6.0);
                    let before = input.clone();
                    let output = egui::TextEdit::singleline(input)
                        .id_salt(salt)
                        .hint_text("Any")
                        .font(inter_bold(12.0))
                        .horizontal_align(egui::Align::Center)
                        .margin(egui::Margin::symmetric(4.0, 2.0))
                        .desired_width(44.0)
                        .show(ui);
                    let resp = output.response;
                    if resp.has_focus() { level_editing = true; }
                    if resp.gained_focus() && !input.is_empty() {
                        let mut st = output.state;
                        st.cursor.set_char_range(Some(
                            egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(
                                    input.chars().count()))));
                        st.store(ui.ctx(), resp.id);
                    }
                    if resp.has_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        resp.surrender_focus();
                        level_editing = false;
                    }
                    if resp.changed() {
                        *input = normalize_gem_level_input(input, &before);
                        if *input != before { changed = true; }
                    }
                    ui.add_space(14.0);
                }
                if changed {
                    gem_change = Some((
                        level_input.parse::<u32>().ok(),
                        quality_input.parse::<u32>().ok(),
                        sockets_input.parse::<u32>().ok()));
                }
                centered_label(ui, &format!("{} matched{}",
                    trade::matched_count_label(state.search_total),
                    if state.listings.iter().any(|l| l.instant_buyout) {
                        " · Instant" } else { "" }),
                    inter(12.0), col(d::APP_TEXT), 24.0);
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let buttons_w = trade_link_width("Trade")
                    + if search_visible {
                        8.0 + trade_link_width("Search")
                    } else { 0.0 };
                cell(ui, total - 32.0 - buttons_w,
                    d::PANEL_HEAD_MIN_HEIGHT,
                    egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if state.listings.is_empty() && !state.checking {
                        ui.label(txt("No live listings.", 11.0,
                            col(d::TOP_TEXT)));
                    }
                });
                cell(ui, buttons_w, d::PANEL_HEAD_MIN_HEIGHT,
                    egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    if trade_link(ui, "Trade").clicked()
                        && !state.search_id.is_empty() {
                        self.trade_hold.start();
                        log("open in trade: overlay held until PoE foreground");
                        open_url(&trade::open_in_trade_url(
                            &self.settings.league, &state.search_id));
                    }
                    if search_visible {
                        ui.add_space(8.0);
                        let pending = self.search_hover.pending();
                        let resp = trade_link_enabled(ui, "Search", !pending);
                        let entered = self.search_hover
                            .on_hover_at(resp.hovered(), now_ms());
                        if let Some(ms) = self.search_hover
                            .remaining_ms(now_ms()) {
                            ui.ctx().request_repaint_after(
                                std::time::Duration::from_millis(ms.max(1)));
                        }
                        if entered { search_trigger = true; }
                    }
                });
            });
            ui.add_space(2.0);
            let avail = total - d::PANEL_PADDING_X * 2.0;
            let cols = [avail - 330.0, 70.0, 100.0, 70.0, 90.0];
            ui.horizontal(|ui| { ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                for (i, h) in ["Price", "Level", "Gem Sockets",
                               "Quality", "Listed"].iter().enumerate() {
                    let layout = if i == 4 {
                        egui::Layout::right_to_left(egui::Align::Center)
                    } else {
                        egui::Layout::left_to_right(egui::Align::Center)
                    };
                    cell(ui, cols[i], 14.0, layout, |ui| {
                        if *h == "Listed" {
                            ui.add_space(d::LISTING_AGE_RIGHT_INSET);
                        }
                        ui.label(small_caps(h, 11.0, col(d::TOP_TEXT), 0.0, false)); });
                } });
            ui.add_space(4.0);
            for (idx, l) in state.listings.iter().take(10).enumerate() {
                if idx % 2 == 0 {
                    let r = egui::Rect::from_min_size(ui.cursor().min,
                        egui::vec2(avail, 28.0));
                    ui.painter().rect_filled(r, 0.0,
                        egui::Color32::from_rgb(0x28,0x34,0x49));
                }
                ui.horizontal(|ui| { ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    cell(ui, cols[0], 28.0,
                        egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        self.listing_money(ui, l); });
                    cell(ui, cols[1], 28.0,
                        egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        centered_label(ui,
                            &l.item.gem_level().map(|v| v.to_string())
                                .unwrap_or_default(),
                            inter_bold(d::LISTING_FONT_SIZE),
                            col(d::LISTING_LEVEL_COLOR), 28.0); });
                    cell(ui, cols[2], 28.0,
                        egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        centered_label(ui,
                            &l.item.gem_sockets().map(|v| v.to_string())
                                .unwrap_or_default(),
                            inter_bold(d::LISTING_FONT_SIZE),
                            col(d::LISTING_LEVEL_COLOR), 28.0); });
                    cell(ui, cols[3], 28.0,
                        egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        centered_label(ui,
                            &l.item.gem_quality()
                                .map(|v| format!("+{v}%"))
                                .unwrap_or_default(),
                            inter_bold(d::LISTING_FONT_SIZE),
                            col(d::LISTING_LEVEL_COLOR), 28.0); });
                    cell(ui, cols[4], 28.0,
                        egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        age_label_right(ui, l.age_minutes, 28.0); });
                });
            }
        });
        self.gem_level_input = level_input;
        self.gem_quality_input = quality_input;
        self.gem_sockets_input = sockets_input;
        self.gem_level_editing = level_editing;
        self.editing_filter = level_editing;
        if let Some((level, quality, sockets)) = gem_change {
            let mut edited = (**item).clone();
            edited.gem_level_filter = level;
            edited.gem_quality_filter = quality;
            edited.gem_sockets_filter = sockets;
            let edited = Arc::new(edited);
            self.gem_level_input_for = Some(edited.clone());
            log(&format!("gem filter edit level={:?} quality={:?} sockets={:?}",
                edited.gem_level_filter, edited.gem_quality_filter,
                edited.gem_sockets_filter));
            apply_filter_edit(&self.state, edited);
            self.filters_dirty = true;
            wake_interaction(ui);
        }
        if search_trigger {
            let item = { lock_state(&self.state).item.clone() };
            if let Some(it) = item {
                log("search triggered by hover");
                self.filters_dirty = false;
                if !run_research(self.state.clone(),
                    self.settings.clone(), (*it).clone()) {
                    self.filters_dirty = true;
                    lock_state(&self.state).status =
                        "Busy, hover Search again in a moment.".into();
                }
            }
        }
    }

    fn overlay_body(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let total = ui.available_width();
        if !self.hotkey_warning.is_empty() {
            band(ui, col(d::APP_BG), d::PANEL_PADDING_X, d::PANEL_PADDING_Y, None, |ui| {
                ui.set_width(total - d::PANEL_PADDING_X * 2.0);
                ui.label(txt(&self.hotkey_warning, 11.0,
                    egui::Color32::from_rgb(240, 190, 150)));
            });
        }
        let state = lock_state(&self.state).ui_snapshot();
        if self.filters_dirty_generation != state.generation {
            self.filters_dirty_generation = state.generation;
            self.filters_dirty = false;
            self.search_hover.reset();
        }
        if let Some(market) = &state.market {
            if let Some(banner) = market.banner() {
                band(ui, egui::Color32::from_rgb(58, 38, 38),
                     d::PANEL_PADDING_X, 6.0, None, |ui| {
                    ui.set_width(total - d::PANEL_PADDING_X * 2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(3.0, 16.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(192, 80, 70));
                        ui.add_space(8.0);
                        ui.label(txt(banner, 11.0, egui::Color32::from_rgb(240, 190, 150)));
                    });
                });
            }
        }
        if let Some(release) = self.update_release.clone() {
            band(ui, col(d::PANEL_BG), d::PANEL_PADDING_X, d::PANEL_PADDING_Y, None, |ui| {
                ui.set_width(total - d::PANEL_PADDING_X * 2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.label(bold(&format!("Update {} available", release.version),
                        11.0, col(d::LEAGUE_COLOR)));
                    ui.add_space(9.0);
                    if self.update_rx.is_some() {
                        ui.label(txt(&self.update_status, 11.0, col(d::TOP_TEXT)));
                    } else if release.can_auto_update() {
                        if trade_link(ui, "Update now").clicked() {
                            self.start_update(&release);
                        }
                        ui.add_space(6.0);
                        if trade_link(ui, "What changed").clicked() { open_url(&release.url); }
                    } else if trade_link(ui, "See what changed").clicked() {
                        open_url(&release.url);
                    }
                });
                if !self.update_status.is_empty() && self.update_rx.is_none()
                    && !self.update_status.starts_with("Update ") {
                    ui.add_space(4.0);
                    ui.label(txt(&self.update_status, 11.0,
                        egui::Color32::from_rgb(240, 190, 150)));
                }
            });
        }
        if state.expedition.is_some() {
            self.expedition_ui(ui, &state, total);
            return;
        }
        if state.checking && state.item.is_none() {
            self.filters_dirty = false;
            band(ui, col(d::ITEM_BG), d::ITEM_PADDING, d::ITEM_PADDING, None, |ui| {
                ui.set_width(total - d::ITEM_PADDING * 2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    // Static marker, not ui.spinner(): the spinner
                    // animates and repaints every frame (flicker).
                    ui.label(xbold("...", 14.0, col(d::LEAGUE_COLOR)));
                    ui.add_space(8.0);
                    ui.label(txt("Waiting for trade response...", 14.0, col(d::APP_TEXT)));
                });
                ui.add_space(4.0);
                ui.label(txt("Previous price cleared. Every Ctrl+D searches live again.",
                    11.0, col(d::TOP_TEXT)));
            });
            return;
        }
        let Some(item) = &state.item else {
            band(ui, col(d::ITEM_BG), d::ITEM_PADDING, d::ITEM_PADDING, None, |ui| {
                ui.set_width(total - d::ITEM_PADDING * 2.0);
                ui.label(txt(&state.status, 13.0, col(d::APP_TEXT)));
                ui.add_space(4.0);
                ui.label(txt("Hover an item in game and press Ctrl+D. Shift+Space opens settings.",
                    11.0, col(d::TOP_TEXT)));
            });
            return;
        };
        // Unidentified unique chooser (approved design): match
        // the art in game, image in every button, two columns.
        if !state.unique_candidates.is_empty() && uniques::needs_unique_choice(item) {
            let mut picked: Option<UniqueCandidate> = None;
            band(ui, col(d::ITEM_BG), d::ITEM_PADDING, d::ITEM_PADDING, None, |ui| {
                ui.set_width(total - d::ITEM_PADDING * 2.0);
                ui.label(bold("Which unique is this?", 24.0, col(d::LEAGUE_COLOR)));
                ui.add_space(4.0);
                ui.label(txt(&format!("Unidentified {} · match the art in game", item.base),
                    13.0, col(d::ITEM_SUB_COLOR)));
                ui.add_space(14.0);
                let avail = total - d::ITEM_PADDING * 2.0;
                let card_w = (avail - 10.0) / 2.0;
                for row in state.unique_candidates.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        for (i, candidate) in row.iter().enumerate() {
                            if i > 0 { ui.add_space(10.0); }
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(card_w, 76.0), egui::Sense::click());
                            let resp = pointer(resp);
                            ui.painter().rect_filled(rect, 6.0,
                                egui::Color32::from_rgb(0x34, 0x41, 0x5a));
                            if resp.hovered() {
                                ui.painter().rect_stroke(rect, 6.0,
                                    egui::Stroke::new(1.0_f32, SOFT_GOLD));
                            }
                            if let Some(tex) = self.unique_icons.get(&vaal_core::waystones::unique_art_key(&candidate.name, &candidate.base)) {
                                let img_box = egui::Rect::from_center_size(
                                    egui::pos2(rect.min.x + 38.0, rect.center().y),
                                    egui::vec2(56.0, 64.0));
                                draw_image_fit(ui, img_box, tex);
                            }
                            // Name wraps inside the card, never clips.
                            let name_rect = egui::Rect::from_min_max(
                                egui::pos2(rect.min.x + 72.0, rect.min.y + 8.0),
                                egui::pos2(rect.max.x - 10.0, rect.max.y - 8.0));
                            // Paint the name directly: a child
                            // Label stole hover from the card,
                            // killing hover + pointer over the
                            // name (Leonardo).
                            let galley = ui.painter().layout(
                                candidate.name.clone(), inter(15.0),
                                col(d::UNIQUE_NAME_COLOR), name_rect.width());
                            ui.painter().galley(
                                egui::pos2(name_rect.min.x,
                                    rect.center().y - galley.size().y / 2.0),
                                galley, col(d::UNIQUE_NAME_COLOR));
                            if resp.clicked() { picked = Some(candidate.clone()); }
                        }
                    });
                    ui.add_space(10.0);
                }
            });
            if let Some(candidate) = picked {
                let mut chosen = (**item).clone();
                chosen.name = candidate.name.clone();
                {
                    let mut st = lock_state(&self.state);
                    st.unique_trend = candidate.trend.clone();
                    if let Some(bytes) = st.unique_images.get(&vaal_core::waystones::unique_art_key(&candidate.name, &candidate.base)).cloned() {
                        st.item_image = Some(Arc::new(bytes));
                    }
                }
                log(&format!("unique chooser picked base={} name={}", chosen.base, chosen.name));
                if vaal_core::parser::manual_entry_item(&chosen) {
                    let mut st = lock_state(&self.state);
                    st.item = Some(Arc::new(chosen));
                    st.unique_candidates = Arc::new(Vec::new());
                    st.checking = false;
                    st.search_attempted = false;
                    st.checked_at_unix = 0;
                    st.status = "Check what you want, then hover Search.".into();
                    self.filters_dirty = false;
                    self.search_hover.reset();
                } else if !run_research(self.state.clone(), self.settings.clone(), chosen) {
                    lock_state(&self.state).status =
                        "Busy, pick the unique again in a moment.".into();
                }
            }
            return;
        }
        if trade::is_currency_item(item) {
            self.currency_ui(ui, &state, item, total);
            return;
        }
        if trade::is_gem_item(item) {
            self.gem_ui(ui, &state, item, total);
            return;
        }
        let is_waystone = item.waystone_tier.is_some()
            || item.item_class == "Waystones";
        // .item grid: 64px 1fr auto, gap 12, padding 12, align center.
        // Item name on ONE line (approved mockup 2026-12-30):
        // never truncates and never wraps, the font only
        // shrinks as much as the measured name needs to fit
        // the text column, same rule as Grants Skill.
        let name_w = ui.painter().layout(item.name.clone(),
            inter_bold(d::ITEM_NAME_SIZE),
            col(d::rarity_name_color(&item.rarity)),
            f32::INFINITY).size().x
            + item.name.chars().count() as f32
                * d::ITEM_NAME_SIZE * d::LETTER_SPACING_EM;
        let name_font = d::fit_font_size(d::ITEM_NAME_SIZE, name_w,
            d::item_text_width(total), 14.0);
        let name_h = name_font * d::LINE_HEIGHT_NORMAL;
        // Header info wraps whole below the name (never
        // truncated), then existing-design labels: rarity,
        // identified/unidentified tier, corrupted state.
        // Forgemark is not a label (EE2): it stays mod color.
        // Compact: grants, base/ilvl and category each get
        // one line in the wider text column when they fit;
        // labels moved to their own full-width row below.
        // Grants Skill stays on ONE line in the header
        // (Leonardo 2026-12-26 screenshot: "Bolt" wrapped and
        // pushed Category behind the chips). The font only
        // shrinks as much as the measured label needs to fit
        // the text column beside its icon, never truncates.
        let grants_label = item.grants_skill.as_ref().map(|skill|
            match item.grants_skill_level {
                Some(l) => format!("Grants Skill: Level {l} {skill}"),
                None => format!("Grants Skill: {skill}") });
        let grants_font = grants_label.as_ref().map(|label| {
            let avail = d::item_text_width(total)
                - d::GRANTS_ICON_SIZE - d::GRANTS_GAP;
            let w = ui.painter().layout(label.clone(),
                inter_bold(d::GRANTS_FONT_SIZE), col(d::APP_TEXT),
                f32::INFINITY).size().x;
            d::fit_font_size(d::GRANTS_FONT_SIZE, w, avail, 10.0)
        }).unwrap_or(d::GRANTS_FONT_SIZE);
        // Sub and category lines are measured wrapped, so the
        // band always grows to fit them and the chips row
        // below never overlaps or clips them.
        // Meta lines under the name. Gear reads as ONE line
        // (approved mockup 2026-12-30): base only when the
        // name does not already say it, then Item Level and
        // Category together, so nothing wraps or clips
        // behind the chips. Wombgift and tablet keep their
        // own two-line identity.
        let quality_chip_class = item.item_class == "Charms"
            || item.item_class.ends_with("Flasks");
        let header_quality = if !is_waystone && !quality_chip_class {
            item.quality
        } else { None };
        let header_meta: Vec<String> = if trade::is_wombgift(item) {
            vec![match item.item_level {
                Some(il) => format!("Wombgift · Item Level {il}+"),
                None => "Wombgift".into(),
            }, "Category Wombgift".into()]
        } else if trade::is_tablet(item) {
            vec![match item.item_level {
                Some(il) => format!("{} · Item Level {}",
                    item.base, il),
                None => item.base.clone(),
            }, format!("Exact {} \u{b7} {}", item.base,
                if item.twice_corrupted { "Twice Corrupted" }
                else if item.corrupted { "Corrupted" }
                else { "Not Corrupted" })]
        } else {
            vec![d::header_meta_line(&item.name, &item.base,
                item.item_level,
                &trade::category_label(&item.item_class),
                header_quality)]
        };
        // One-line meta shrinks to fit, never wraps the
        // Item Level number onto its own line.
        let meta_font = header_meta.first().map(|line| {
            // Measure the styled job itself, bold label and
            // larger gold number included, so the shrink
            // decision matches what actually paints.
            let w = ui.fonts(|f| f.layout_job(
                header_meta_job(line, d::ITEM_SUB_FONT_SIZE)))
                .size().x;
            d::fit_font_size(d::ITEM_SUB_FONT_SIZE, w,
                d::item_text_width(total), 10.0)
        }).unwrap_or(d::ITEM_SUB_FONT_SIZE);
        let wrapped_h = |text: &str, font: egui::FontId| {
            ui.painter().layout(text.to_string(), font,
                col(d::APP_TEXT), d::item_text_width(total)).size().y
        };
        let text_h = name_h
            + if grants_label.is_some() {
                d::GRANTS_MARGIN_TOP + d::GRANTS_ICON_SIZE } else { 0.0 }
            + d::ITEM_SUB_MARGIN_TOP
            + header_meta.iter().enumerate().map(|(i, line)| {
                (if i == 0 { 0.0 } else { 2.0 })
                    + if i == 0 {
                        ui.fonts(|f| f.layout_job(
                            header_meta_job(line, meta_font)))
                            .size().y
                    } else {
                        wrapped_h(line, inter(12.0))
                    }
            }).sum::<f32>();
        let meta_lines = 1.0 + if state.estimate.is_some() { 1.0 } else { 0.0 }
            + if state.checked_at_unix > 0 || state.checking { 1.0 } else { 0.0 };
        // Trend block is fixed height: 18 row + 4 margin +
        // 14 Last 7 days + 4 margin = 40. It never grows the
        // band beyond the 110px image row (Leonardo: graph
        // pushed everything below it down).
        let trend_h = if state.unique_trend.is_some() { 40.0 } else { 0.0 };
        let meta_h = meta_lines * d::META_FONT_SIZE * d::META_LINE_HEIGHT + trend_h;
        let item_row_h = d::ITEM_IMG_H.max(text_h).max(meta_h);
        // Seed the editable Sockets number per checked item.
        if !self.socket_input_for.as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, item)) {
            self.socket_input_for = Some(item.clone());
            self.socket_input = match item.socket_filter_min {
                Some(Some(n)) => n.to_string(),
                Some(None) => String::new(),
                None => item.sockets.to_string(),
            };
        }
        let mut socket_input = std::mem::take(&mut self.socket_input);
        let mut socket_editing = false;
        let mut socket_change: Option<Option<u32>> = None;
        let mut rune_toggle: Option<usize> = None;
        let supports_sockets =
            vaal_core::parser::supports_sockets(&item.item_class);
        // Rune sockets live INSIDE the item art now, laid
        // out by item type like the game (Leonardo approved
        // preview: Runeseeker 6 sockets 2 columns, staff 3
        // stacked). The header label circles are gone.
        // Clicking a rune in the art still toggles its
        // filter; an empty socket is a dim circle.
        let mut overlay_runes: Vec<(Option<usize>,
            Option<egui::TextureHandle>, bool)> = Vec::new();
        if supports_sockets {
            let mut shown = 0u32;
            for (idx, m) in item.modifiers.iter().enumerate()
                .filter(|(_, m)| m.socketable.is_some()
                    || m.has_origin(&Origin::Rune)) {
                let inferred = socketables::socketables_for_effect(
                    &m.name, item.sockets);
                let rune_name = m.socketable.clone()
                    .or_else(|| inferred.first().cloned());
                let count = if m.socketable.is_none() && inferred.len() > 1 {
                    inferred.len() as u32 } else { 1 };
                for _ in 0..count {
                    let tex = rune_name.as_ref().and_then(|n|
                        self.socketable_icons.get(
                            &socketables::canonical_socketable_name(n)))
                        .or_else(|| self.origin_icons.get("Rune"))
                        .cloned();
                    overlay_runes.push((Some(idx), tex, m.enabled));
                    shown += 1;
                }
            }
            while shown < item.sockets {
                overlay_runes.push((None, None, false));
                shown += 1;
            }
        }
        band(ui, col(d::ITEM_BG), d::ITEM_PADDING, 13.0, None, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                // Compact option B header art, centered in the row.
                let (cell_rect, _) = ui.allocate_exact_size(
                    egui::vec2(d::ITEM_IMG_BOX, item_row_h), egui::Sense::hover());
                // Exact compact art area, never a tall empty
                // square: 48x72 centered in the row, whole art
                // fitted inside it. Zoom cropped the top of
                // tall art like a staff (Leonardo screenshot).
                let rect = egui::Rect::from_center_size(cell_rect.center(),
                    egui::vec2(d::ITEM_IMG_BOX, d::ITEM_IMG_H));
                ui.painter().rect_filled(rect, 5.0, col(d::ITEM_IMG_BG));
                ui.painter().rect_stroke(rect, 5.0,
                    egui::Stroke::new(1.0_f32, col(d::ITEM_IMG_BORDER)));
                ui.painter().rect_stroke(rect.shrink(3.0), 4.0,
                    egui::Stroke::new(1.0_f32, col(d::APP_BG)));
                if let Some((_, tex)) = &self.item_tex {
                    draw_image_fit(ui, rect.shrink(5.0), tex);
                }
                // Rune circles over the art, inside its
                // field, positioned by item type (core
                // rune_socket_layout). Diameter fits the
                // grid: 6 sockets in the 48x72 art field
                // still read clearly, a lone socket is big.
                if !overlay_runes.is_empty() {
                    let layout = vaal_core::overlay::rune_socket_layout(
                        &item.item_class, overlay_runes.len());
                    let cols = {
                        let mut xs: Vec<i32> = layout.iter()
                            .map(|(x, _)| (x * 100.0) as i32).collect();
                        xs.sort(); xs.dedup(); xs.len().max(1) as f32
                    };
                    let rows = {
                        let mut ys: Vec<i32> = layout.iter()
                            .map(|(_, y)| (y * 100.0) as i32).collect();
                        ys.sort(); ys.dedup(); ys.len().max(1) as f32
                    };
                    let diameter = (d::RUNE_CIRCLE_SIZE)
                        .min((rect.width() - 4.0) / cols - 2.0)
                        .min((rect.height() - 4.0) / rows - 2.0)
                        .max(10.0);
                    for ((idx, tex, enabled), (fx, fy)) in
                        overlay_runes.iter().zip(layout.iter()) {
                        let center = egui::pos2(
                            rect.min.x + rect.width() * fx,
                            rect.min.y + rect.height() * fy);
                        let mut enabled = *enabled;
                        if draw_rune_circle(ui, center, diameter,
                                            &mut enabled, tex.as_ref(),
                                            idx.is_some()) {
                            if let Some(idx) = idx {
                                rune_toggle = Some(*idx);
                            }
                        }
                    }
                }
                ui.add_space(d::ITEM_GRID_GAP);
                cell(ui, d::item_text_width(total), item_row_h,
                    egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(((item_row_h - text_h) / 2.0).max(0.0));
                    ui.add(egui::Label::new(bold(&item.name,
                        name_font, col(d::rarity_name_color(&item.rarity))))
                        .wrap_mode(egui::TextWrapMode::Extend));
                    if let Some(skill) = &item.grants_skill {
                        ui.add_space(d::GRANTS_MARGIN_TOP);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            if let Some((for_skill, tex)) = &self.skill_icon {
                                if for_skill == skill {
                                    image_fit(ui, d::GRANTS_ICON_SIZE, tex);
                                    ui.add_space(d::GRANTS_GAP);
                                }
                            }
                            let label = grants_label.clone()
                                .unwrap_or_default();
                            ui.add(egui::Label::new(bold(&label,
                                grants_font, col(d::APP_TEXT)))
                                .wrap_mode(egui::TextWrapMode::Extend));
                        });
                    }
                    ui.add_space(d::ITEM_SUB_MARGIN_TOP);
                    for (i, line) in header_meta.iter().enumerate() {
                        if i > 0 { ui.add_space(2.0); }
                        // Styled segments, one centered
                        // baseline, Item Level highlighted
                        // light (approved mockup 2026-12-30).
                        ui.add(egui::Label::new(header_meta_job(line,
                            if i == 0 { meta_font } else { 12.0 }))
                            .wrap_mode(egui::TextWrapMode::Extend));
                    }
                });
                ui.add_space(d::ITEM_GRID_GAP);
                // Suggested right: currency img+number only, Quick/Fair one line.
                cell(ui, d::SUGGESTED_WIDTH, item_row_h,
                    egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    // 7-day trend, approved design 2026-12-25:
                    // Lucide chevrons-up green / chevrons-down red,
                    // 15px chevron aligned with the number and
                    // lightly glued to it, "5 %" with the percent
                    // sign at the same height as the digit, and a
                    // 4px margin below the percent row.
                    if let Some(trend) = &state.unique_trend {
                        let rising = trend.total_change >= 0.0;
                        let color = if rising { GREEN }
                            else { egui::Color32::from_rgb(240, 120, 110) };
                        // Exact 18px rect: with_layout inside the
                        // tall right-aligned cell grabbed the full
                        // cell height and shoved Last 7 days and
                        // the price to the bottom. Order is
                        // chevron, number %, simple graph line.
                        let (trend_rect, _) = ui.allocate_exact_size(
                            egui::vec2(d::SUGGESTED_WIDTH, 18.0),
                            egui::Sense::hover());
                        let mut row = ui.new_child(egui::UiBuilder::new()
                            .max_rect(trend_rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)));
                        row.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        // Currency volume line (approved
                        // 2026-12-25) is wider than the graph
                        // row: chevron, percent, a little space,
                        // then Volume X / hour, all one color.
                        let row_w = if trend.volume_per_hour.is_some() {
                            d::SUGGESTED_WIDTH } else { 112.0 };
                        row.add_space((d::SUGGESTED_WIDTH - row_w).max(0.0));
                        let (rect, _) = row.allocate_exact_size(
                            egui::vec2(15.0, 15.0), egui::Sense::hover());
                        lucide_icon_at(&mut row,
                            if rising { "chevrons-up" } else { "chevrons-down" },
                            rect.center(), 15.0, color);
                        row.add_space(1.0);
                        row.label(bold(&format!("{:.0} %", trend.total_change.abs()),
                            12.0, color));
                        if let Some(volume) = trend.volume_per_hour {
                            // Approved spacing: a little space
                            // between the percent and Volume.
                            row.add_space(8.0);
                            row.label(bold(&format!("Volume {} / hour",
                                uniques::format_volume_per_hour(volume)),
                                12.0, color));
                        } else {
                        row.add_space(8.0);
                        let (srect, _) = row.allocate_exact_size(
                            egui::vec2(52.0, 18.0), egui::Sense::hover());
                        let min = trend.data.iter().cloned().fold(f64::MAX, f64::min);
                        let max = trend.data.iter().cloned().fold(f64::MIN, f64::max);
                        let span = (max - min).max(1.0);
                        let pts: Vec<egui::Pos2> = trend.data.iter().enumerate()
                            .map(|(i, v)| egui::pos2(
                                srect.min.x + srect.width() * i as f32
                                    / (trend.data.len() - 1).max(1) as f32,
                                srect.max.y - 2.0 - ((v - min) / span) as f32
                                    * (srect.height() - 4.0)))
                            .collect();
                        // Simple graph again: one clean line,
                        // no filled area, baseline or dot.
                        row.painter().add(egui::Shape::line(pts,
                            egui::Stroke::new(1.8_f32, color)));
                        }
                        ui.add_space(4.0);
                        ui.label(txt("Last 7 days", 11.0, col(d::TOP_TEXT)));
                        ui.add_space(4.0);
                    }
                    if let Some(e) = &state.estimate {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            self.money_suggested(ui, e.suggested_amount, &e.currency);
                        });
                        ui.add_space(4.0);
                        // Mockup: "Quick 25 · Fair 30 Exalted",
                        // currency written, values unchanged,
                        // font shrinks to the column one line.
                        let qf = format!("Quick {} · Fair {} {}",
                            format_amount(e.quick_amount),
                            format_amount(e.fair_amount),
                            currency_name(&e.currency));
                        let qf_w = ui.painter().layout(qf.clone(),
                            inter(12.0), col(d::TOP_TEXT),
                            f32::INFINITY).size().x
                            + qf.chars().count() as f32 * 12.0
                                * d::LETTER_SPACING_EM;
                        let qf_font = d::fit_font_size(12.0, qf_w,
                            d::SUGGESTED_WIDTH, 9.5);
                        ui.add(egui::Label::new(txt(&qf, qf_font,
                            col(d::TOP_TEXT)))
                            .wrap_mode(egui::TextWrapMode::Extend));
                        if e.uses_adjusted {
                            ui.add_space(2.0);
                            ui.label(txt("Adjusted by uses", 11.0, col(d::TOP_TEXT)));
                        }
                    } else if state.checking {
                        ui.label(txt(&state.status, 12.0, col(d::LEAGUE_COLOR)));
                    } else {
                        ui.label(txt(&state.status, 12.0, col(d::TOP_TEXT)));
                    }
                });
            });
            // Header chips on one compact row whenever they
            // fit, wrapping whole only when they cannot.
            // Header labels wrap whole to the next row when
            // more follows Sockets/runes than fits (Leonardo
            // asked): measured and packed first, never clipped
            // at the edge, one row whenever everything fits.
            ui.add_space(6.0);
            enum HeaderLabel {
                Chip(Option<String>, String, egui::Color32),
                Sockets,
            }
            let mut header_labels: Vec<HeaderLabel> = Vec::new();
            if !item.rarity.is_empty() {
                // Real category chip: Wombgift clipboard
                // rarity is Currency, category is Wombgift
                // like EE2, never Currency (Leonardo).
                header_labels.push(HeaderLabel::Chip(
                    None, trade::header_category_chip(item),
                    col(d::rarity_name_color(&item.rarity))));
            }
            if !trade::header_state_chips_apply(item) {
                // No identified/corrupted filter in the
                // wombgift search, so no state chips lying
                // about it.
            } else if item.unidentified {
                let v = match item.unidentified_tier {
                    Some(t) => format!("Unidentified Tier {t}"),
                    None => "Unidentified".into(),
                };
                header_labels.push(HeaderLabel::Chip(
                    None, v, col(d::CHIP_CORRUPT_COLOR)));
            } else {
                header_labels.push(HeaderLabel::Chip(
                    None, "Identified".into(), col(d::CHIP_COLOR)));
            }
            if !trade::header_state_chips_apply(item) {
            } else if item.twice_corrupted {
                header_labels.push(HeaderLabel::Chip(
                    None, "Twice Corrupted".into(), col(d::CHIP_CORRUPT_COLOR)));
            } else if item.corrupted {
                header_labels.push(HeaderLabel::Chip(
                    None, "Corrupted".into(), col(d::CHIP_CORRUPT_COLOR)));
            } else {
                header_labels.push(HeaderLabel::Chip(
                    None, "Not Corrupted".into(), col(d::CHIP_COLOR)));
            }
            // Honest quality chip, same helper the query
            // uses: plus means min filter sent (charm from
            // 10, flask above 20), no plus means information
            // only and listings below can still price it.
            if (item.item_class == "Charms"
                || item.item_class.ends_with("Flasks"))
                && item.quality.is_some() {
                let q = item.quality.unwrap();
                let filters = trade::quality_filter_min(item, false)
                    .is_some();
                header_labels.push(HeaderLabel::Chip(
                    Some("Quality: ".into()),
                    if filters { format!("+{q}%+") }
                    else { format!("+{q}%") },
                    col(d::CHIP_COLOR)));
            }
            if item.veiled_count > 0 {
                // Unrevealed desecrated placeholder, green
                // Desecrated N label (Leonardo rename: the
                // search filter is desecrated=true, so the
                // label says Desecrated, not Veiled).
                header_labels.push(HeaderLabel::Chip(
                    None, format!("Desecrated {}", item.veiled_count),
                    egui::Color32::from_rgb(0x7e, 0xe2, 0xa0)));
            }
            if supports_sockets {
                header_labels.push(HeaderLabel::Sockets);
            }
            // Property tags (Spirit, defences, waystone tier,
            // desecrated/mirrored/sanctified state) live in the
            // same header label packing, never a separate band
            // with an HR above it eating vertical space
            // (Leonardo: Spirit tag had a line over it and
            // pushed listings down). Same chip design, wraps
            // whole to the next row when it does not fit.
            if let Some(t) = item.waystone_tier {
                header_labels.push(HeaderLabel::Chip(
                    Some("Waystone Tier: ".into()), t.to_string(),
                    col(d::CHIP_HOT_COLOR)));
            }
            if item.desecrated_item && item.veiled_count == 0 {
                header_labels.push(HeaderLabel::Chip(
                    None, "Desecrated".into(), col(d::CHIP_COLOR)));
            }
            if item.mirrored {
                header_labels.push(HeaderLabel::Chip(
                    None, "Mirrored".into(), col(d::CHIP_COLOR)));
            }
            if item.sanctified {
                header_labels.push(HeaderLabel::Chip(
                    None, "Sanctified".into(), col(d::CHIP_COLOR)));
            }
            for prop in &item.properties {
                if is_waystone && !prop.name.contains("Revives") { continue; }
                // Property totals live as checked filter rows
                // in the panel now (Armour/Evasion/ES/Block/DPS,
                // Leonardo 2026-12-26), never duplicated as a
                // header chip pushing listings down.
                if !item.property_filters.is_empty() && matches!(
                    prop.name.as_str(), "Armour" | "Evasion Rating"
                    | "Energy Shield" | "Ward" | "Runic Ward" | "Block"
                    | "Physical Damage" | "Elemental Damage"
                    | "Fire Damage" | "Cold Damage" | "Lightning Damage"
                    | "Chaos Damage" | "Critical Hit Chance"
                    | "Attacks per Second" | "Spirit") { continue; }
                let q20 = prop.at_quality_20_from(item.quality);
                let text = if is_waystone || item.quality.unwrap_or(0) >= 20 {
                    format!("{:.0}", prop.value)
                } else {
                    format!("{:.0} (Q20% {:.0})", prop.value, q20)
                };
                header_labels.push(HeaderLabel::Chip(
                    Some(format!("{}: ", prop.name)), text,
                    col(d::CHIP_COLOR)));
            }
            let labels_avail = total - d::ITEM_PADDING * 2.0;
            let label_widths: Vec<f32> = header_labels.iter().map(|l| match l {
                HeaderLabel::Chip(label, text, color) =>
                    chip_width(ui, label.as_deref(), text, *color),
                HeaderLabel::Sockets => ui.painter().layout(
                    "Sockets:".to_string(), inter(d::CHIP_FONT_SIZE),
                    col(d::CHIP_COLOR), f32::INFINITY).size().x
                    + 6.0 + d::SOCKET_INPUT_WIDTH + 4.0 + d::CHIP_PADDING_X * 2.0 + 4.0,
            }).collect();
            let label_rows = vaal_core::overlay::pack_chip_rows(
                &label_widths, labels_avail, d::PROPS_GAP);
            for (ri, row) in label_rows.iter().enumerate() {
                if ri > 0 { ui.add_space(d::PROPS_GAP); }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing =
                        egui::vec2(d::PROPS_GAP, 0.0);
                    ui.set_min_height(d::HEADER_LABEL_ROW_H);
                    for &i in row {
                        match &header_labels[i] {
                            HeaderLabel::Chip(label, text, color) =>
                                chip(ui, label.as_deref(), text, *color),
                            HeaderLabel::Sockets => {
                                // Click the number and type the
                                // minimum, like EE2 Sockets: 2.
                                // Empty means Any. Focus selects
                                // the old number whole, so typing
                                // a digit replaces it instead of
                                // appending then truncating back
                                // to the old value (Leonardo:
                                // typing behaved strangely).
                                let before = socket_input.clone();
                                egui::Frame::none().fill(col(d::CHIP_BG))
                                    .rounding(d::CHIP_RADIUS)
                                    .inner_margin(egui::Margin::symmetric(
                                        d::CHIP_PADDING_X, d::CHIP_PADDING_Y))
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing =
                                            egui::Vec2::ZERO;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing =
                                                egui::Vec2::ZERO;
                                            ui.label(txt("Sockets:",
                                                d::CHIP_FONT_SIZE,
                                                col(d::CHIP_COLOR)));
                                            ui.add_space(6.0);
                                            // Visible input box around
                                            // the number (Leonardo
                                            // 2026-12-26): click inside
                                            // the box and type the
                                            // minimum sockets to search,
                                            // empty means Any.
                                            let output = egui::Frame::none()
                                                .fill(col(d::FIELD_BG))
                                                .rounding(4.0)
                                                .stroke(egui::Stroke::new(1.0_f32,
                                                    col(d::PANEL_BORDER)))
                                                .inner_margin(egui::Margin::symmetric(2.0, 2.0))
                                                .show(ui, |ui| {
                                            egui::TextEdit::singleline(
                                                &mut socket_input)
                                                .id_salt("socket-input")
                                                .font(inter_bold(d::CHIP_FONT_SIZE))
                                                .text_color(col(d::CHIP_VALUE_COLOR))
                                                .horizontal_align(egui::Align::Center)
                                                .margin(egui::Margin::symmetric(0.0, 0.0))
                                                .desired_width(d::SOCKET_INPUT_WIDTH)
                                                .frame(false)
                                                .show(ui)
                                                }).inner;
                                            let resp = output.response;
                                            socket_editing = resp.has_focus();
                                            if resp.gained_focus()
                                                && !socket_input.is_empty() {
                                                let mut state = output.state;
                                                state.cursor.set_char_range(Some(
                                                    egui::text::CCursorRange::two(
                                                        egui::text::CCursor::new(0),
                                                        egui::text::CCursor::new(
                                                            socket_input.chars().count()))));
                                                state.store(ui.ctx(), resp.id);
                                            }
                                            if resp.has_focus()
                                                && ui.input(|i| i.key_pressed(
                                                    egui::Key::Enter)) {
                                                resp.surrender_focus();
                                                socket_editing = false;
                                            }
                                            if resp.changed() {
                                                socket_input =
                                                    normalize_socket_input(
                                                        &socket_input, &before);
                                                if socket_input != before {
                                                    socket_change = Some(
                                                        socket_input
                                                            .parse::<u32>().ok());
                                                }
                                            }
                                        });
                                    });
                            }
                        }
                    }
                });
            }
        });
        self.socket_input = socket_input;
        self.socket_editing = socket_editing;
        if socket_change.is_some() || rune_toggle.is_some() {
            // Typing the socket number or clicking a rune
            // circle is a filter edit: mark dirty so Search
            // appears (hover searches), and keep the edit
            // cache in sync so a later mod edit never
            // overwrites it with the old value.
            let mut edited = (**item).clone();
            if let Some(min) = socket_change {
                edited.socket_filter_min = Some(min);
            }
            if let Some(idx) = rune_toggle {
                if let Some(m) = edited.modifiers.get_mut(idx) {
                    m.enabled = !m.enabled;
                }
            }
            if let Some((known, cached)) = &mut self.edit_cache {
                if Arc::ptr_eq(known, item) {
                    cached.socket_filter_min = edited.socket_filter_min;
                    if let Some(idx) = rune_toggle {
                        if let (Some(cm), Some(em)) = (
                            cached.modifiers.get_mut(idx),
                            edited.modifiers.get(idx)) {
                            cm.enabled = em.enabled;
                        }
                    }
                }
            }
            let edited = Arc::new(edited);
            // New Arc must not reset the socket input next
            // frame (deleted value came back, Leonardo).
            self.socket_input_for = Some(edited.clone());
            if let Some((known, _)) = &mut self.edit_cache {
                if Arc::ptr_eq(known, item) { *known = edited.clone(); }
            }
            log(&format!("socket filter edit input={:?} min={:?}",
                self.socket_input, edited.socket_filter_min));
            apply_filter_edit(&self.state, edited);
            self.filters_dirty = true;
        }
        // .panel Item modifiers, single column full width.
        let mut editing_filter = false;
        let mut item_edit = match self.edit_cache.take() {
            Some((known, cached)) if Arc::ptr_eq(&known, item) => cached,
            _ => (**item).clone(),
        };
        let mut dirty = false;
        // Waystone explicit mods collapsed by default per item:
        // a new waystone never inherits the expanded state.
        let waystone_key = format!("{}|{}|{:?}|{:?}", item.name, item.base,
            item.item_level, item.waystone_tier);
        if self.waystone_mods_key != waystone_key {
            self.waystone_mods_key = waystone_key;
            self.waystone_mods_expanded = false;
        }
        let mut waystone_expanded = self.waystone_mods_expanded;
        // Wombgift has no modifiers to filter: exact name + ilvl
        // listings only, price/ilvl/listed below (EE2).
        let mut mods_band_rect = None;
        if !trade::is_wombgift(item) { mods_band_rect = Some(band(ui, col(d::PANEL_BG), d::PANEL_PADDING_X, d::PANEL_PADDING_Y, None, |ui| {
            ui.set_width(total - d::PANEL_PADDING_X * 2.0);
            if !state.unmapped.is_empty() {
                ui.label(txt(&format!("{} new modifier(s) not in search, price ignores them, marked New below.",
                    state.unmapped.len()), d::ORIGIN_SIZE, col(d::ORIGIN_COLOR)));
                ui.add_space(d::PANEL_HEAD_MARGIN_BOTTOM);
            }
            // Base item tab only with craft value or a
            // strong core (Leonardo 2026-12-27). Finished
            // quality 20 hides it unless fractured, extra
            // sockets or exceptional quality. If Base item
            // is already active the tabs stay, so Pseudo is
            // always one click back.
            if matches!(item_edit.rarity.as_str(), "Normal" | "Magic" | "Rare")
                && (trade::base_item_tab_applies(&item_edit)
                    || item_edit.base_item_enabled) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(10.0, 0.0);
                    // Chips juntos, segmented track. Selected
                    // is purple translucent with white text,
                    // no purple border under the name
                    // (Leonardo 2026-12-27).
                    let (track, _) = ui.allocate_exact_size(
                        egui::vec2(220.0, 34.0), egui::Sense::hover());
                    ui.painter().rect_filled(track, 6.0, col(d::FIELD_BG));
                    ui.painter().rect_stroke(track, 6.0,
                        egui::Stroke::new(1.0_f32, col(d::PANEL_BORDER)));
                    for (i, (label, base_tab)) in [("Pseudo", false),
                        ("Base item", true)].into_iter().enumerate() {
                        let selected = item_edit.base_item_enabled == base_tab;
                        let rect = egui::Rect::from_min_size(
                            egui::pos2(track.min.x + 3.0 + i as f32 * 107.0,
                                track.min.y + 3.0),
                            egui::vec2(107.0, 28.0));
                        let resp = ui.interact(rect,
                            ui.id().with(("pseudo-base-segment", label)),
                            egui::Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if selected {
                            let purple = col(d::SELECTION_PURPLE);
                            ui.painter().rect_filled(rect, 4.0,
                                egui::Color32::from_rgba_unmultiplied(
                                    purple.r(), purple.g(), purple.b(), 41));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 4.0,
                                egui::Color32::from_rgb(0x26, 0x32, 0x44));
                        }
                        ui.painter().text(rect.center(),
                            egui::Align2::CENTER_CENTER, label,
                            inter_bold(13.5),
                            if selected { egui::Color32::WHITE }
                            else { col(d::TOP_TEXT) });
                        if resp.clicked() && !selected {
                            trade::switch_base_item(
                                &mut item_edit, base_tab);
                            dirty = true;
                        }
                    }
                    // No exact-base text beside tabs: it clipped (Leonardo).
                });
                ui.add_space(6.0);
            }
            // Sockets minimum is typed in the header label
            // row now (EE2 style), no selector row pushing
            // the prices down.
            // Runes live as circles beside Sockets in the
            // header label row now, no name row here pushing
            // the price list down (Leonardo approved).
            // First modifier row gets a little space below
            // its hr divider, mods read glued to it otherwise
            // (Leonardo 2026-12-26). Whichever row renders
            // first consumes the gap, the rest stay compact.
            let mut first_mod_row = true;
            macro_rules! first_mod_gap {
                () => {{
                    let gap = if first_mod_row {
                        d::FIRST_MOD_TOP_GAP } else { 0.0 };
                    first_mod_row = false;
                    gap
                }};
            }
            // Anointment first: Allocates notable leads the
            // modifier list, before pseudo and property rows
            // (Leonardo 2026-12-26, Woe Beads screenshot had it
            // third behind two pseudo rows). explicit_mod_rows
            // skips it so it never renders twice.
            let allocates: Vec<usize> = item_edit.modifiers.iter()
                .enumerate()
                .filter(|(_, m)| m.name.starts_with("Allocates "))
                .map(|(i, _)| i).collect();
            for idx in allocates {
                let texes: Vec<&egui::TextureHandle> = self.origin_icons
                    .get(Origin::Enchant.label()).into_iter().collect();
                let gap = first_mod_gap!();
                mod_row(ui, total, &mut item_edit.modifiers[idx],
                    &mut dirty, &mut editing_filter, &texes, None, gap);
            }
            // Granted skill differential row: always starts
            // unchecked, checking searches exact skill and level.
            // Search appears on edit and hover searches.
            if !item_edit.item_class.contains("Gems") {
                if let Some(skill) = item_edit.grants_skill.clone() {
                    let label = match item_edit.grants_skill_level {
                        Some(l) => format!("Grants Skill: Level {l} {skill}"),
                        None => format!("Grants Skill: {skill}"),
                    };
                    let mut gm = vaal_core::parser::Modifier {
                        raw: label.clone(), value: None, name: label,
                        origin: Origin::GrantsSkill,
                        origins: vec![Origin::GrantsSkill], group: 0, tier: None,
                        enabled: item_edit.grants_skill_enabled,
                        min: None, max: None, affix: None, range: None,
                        socketable: None, essence: None, tags: Vec::new() };
                    let texes: Vec<&egui::TextureHandle> = self.skill_icon.as_ref()
                        .filter(|(for_skill, _)| for_skill == &skill)
                        .map(|(_, tex)| tex).into_iter().collect();
                    mod_row(ui, total, &mut gm, &mut dirty,
                        &mut editing_filter, &texes, None,
                        first_mod_gap!());
                    item_edit.grants_skill_enabled = gm.enabled;
                }
            }
            // EE2 waystone pseudo stats (pack size, drop chance,
            // item/monster rarity, effectiveness, modifier
            // count): checked by default. Compact two-column
            // cards (approved preview) instead of five full
            // rows, so the price list stays visible. Editing
            // shows Search, hover searches, same as any filter.
            if is_waystone && !item_edit.waystone_stats.is_empty() {
                let avail = total - d::PANEL_PADDING_X * 2.0;
                let card_w = (avail - d::WAYSTONE_STAT_GAP
                    * (d::WAYSTONE_STAT_COLS - 1) as f32)
                    / d::WAYSTONE_STAT_COLS as f32;
                let count = item_edit.waystone_stats.len();
                let mut idx = 0;
                while idx < count {
                    if idx > 0 { ui.add_space(d::WAYSTONE_STAT_GAP); }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        for col_idx in 0..d::WAYSTONE_STAT_COLS {
                            if idx + col_idx >= count { break; }
                            if col_idx > 0 { ui.add_space(d::WAYSTONE_STAT_GAP); }
                            let st = &mut item_edit.waystone_stats[idx + col_idx];
                            waystone_stat_card(ui, card_w, st,
                                &mut dirty, &mut editing_filter);
                        }
                    });
                    idx += d::WAYSTONE_STAT_COLS;
                }
                ui.add_space(10.0);
            }
            // EE2 property rows first (Leonardo 2026-12-26):
            // Armour/Evasion/ES/Block and bow Physical DPS
            // enter checked with Q20 values and tier-low mins,
            // editable like any filter row. Component mods
            // stay hidden below, the total is the comparable.
            for pf in item_edit.property_filters.iter_mut() {
                let mut pm = vaal_core::parser::Modifier {
                    raw: pf.label.clone(), value: Some(pf.value),
                    name: pf.label.clone(),
                    origin: Origin::Unknown, origins: vec![], group: 0, tier: None,
                    enabled: pf.enabled, min: pf.min, max: pf.max,
                    affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new() };
                // EE2 Any/Fire/Cold/Lightning chips inline in
                // front of the Elemental DPS text, shrunk to
                // fit the same line (Leonardo 2026-12-26),
                // each in its element color.
                let elemental = if pf.key == "edps" {
                    Some(&mut *pf)
                } else { None };
                let chip_clicked = mod_row(ui, total,
                    &mut pm, &mut dirty, &mut editing_filter, &[],
                    elemental, first_mod_gap!());
                // A chip click already set enabled/type-only
                // on pf; syncing the checkbox over it would
                // undo right-click type-only and re-enable.
                if !chip_clicked {
                    pf.enabled = pm.enabled;
                    if pf.enabled { pf.elemental_type_only = false; }
                }
                pf.min = pm.min;
                pf.max = pm.max;
            }
            // EE2 pseudo row replaces separate resistance rows.
            // Uniques carry no pseudo rows: explicit variable
            // rolls are the comparable (Doryani's Prototype,
            // Leonardo 2026-12-26, EE2 matched 205 explicit
            // against our pseudo matched 3).
            let is_unique = item_edit.rarity == "Unique";
            let pseudo = if is_unique || item_edit.base_item_enabled { None } else {
                vaal_core::stats::pseudo_resistance_for(&item_edit.modifiers, &item_edit.item_class)
            };
            if let Some((total_res, default_min)) = pseudo {
                let mut pm = vaal_core::parser::Modifier {
                    raw: format!("{total_res:.0}% total Elemental Resistance"),
                    value: Some(total_res),
                    name: format!("{total_res:.0}% total Elemental Resistance"),
                    origin: Origin::Unknown, origins: vec![], group: 0, tier: None,
                    enabled: item_edit.pseudo_resistance_enabled,
                    min: Some(item_edit.pseudo_resistance_min.unwrap_or(default_min)),
                    max: None, affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new() };
                mod_row(ui, total, &mut pm, &mut dirty, &mut editing_filter, &[], None, first_mod_gap!());
                item_edit.pseudo_resistance_enabled = pm.enabled;
                item_edit.pseudo_resistance_min = pm.min;
            }
            // EE2 pseudo total maximum Mana row (Pain Hold:
            // implicit +23 and prefix +149 = 172, min 154).
            let pseudo_mana = if is_unique || item_edit.base_item_enabled { None } else {
                vaal_core::stats::pseudo_mana(&item_edit.modifiers)
            };
            if let Some((total_mana, default_min)) = pseudo_mana {
                let mut pm = vaal_core::parser::Modifier {
                    raw: format!("{total_mana:.0} total Maximum Mana"),
                    value: Some(total_mana),
                    name: format!("{total_mana:.0} total Maximum Mana"),
                    origin: Origin::Unknown, origins: vec![], group: 0, tier: None,
                    enabled: item_edit.pseudo_mana_enabled,
                    min: Some(item_edit.pseudo_mana_min.unwrap_or(default_min)),
                    max: None, affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new() };
                mod_row(ui, total, &mut pm, &mut dirty, &mut editing_filter, &[], None, first_mod_gap!());
                item_edit.pseudo_mana_enabled = pm.enabled;
                item_edit.pseudo_mana_min = pm.min;
            }
            // EE2 pseudo total increased maximum Energy Shield
            // row (Woe Beads prefix 29% tier 4, min 27).
            let pseudo_es = if is_unique || item_edit.base_item_enabled { None } else {
                vaal_core::stats::pseudo_es(&item_edit.modifiers)
            };
            if let Some((total_es, default_min)) = pseudo_es {
                let mut pm = vaal_core::parser::Modifier {
                    raw: format!("{total_es:.0}% total increased maximum Energy Shield"),
                    value: Some(total_es),
                    name: format!("{total_es:.0}% total increased maximum Energy Shield"),
                    origin: Origin::Unknown, origins: vec![], group: 0, tier: None,
                    enabled: item_edit.pseudo_es_enabled,
                    min: Some(item_edit.pseudo_es_min.unwrap_or(default_min)),
                    max: None, affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new() };
                mod_row(ui, total, &mut pm, &mut dirty, &mut editing_filter, &[], None, first_mod_gap!());
                item_edit.pseudo_es_enabled = pm.enabled;
                item_edit.pseudo_es_min = pm.min;
            }
            // EE2 pseudo total maximum Life row (Maelstrom
            // Knot +95 prefix, pseudo 95 min 85).
            let pseudo_life = if is_unique || item_edit.base_item_enabled { None } else {
                vaal_core::stats::pseudo_life(&item_edit.modifiers)
            };
            if let Some((total_life, default_min)) = pseudo_life {
                let mut pm = vaal_core::parser::Modifier {
                    raw: format!("{total_life:.0} total Maximum Life"),
                    value: Some(total_life),
                    name: format!("{total_life:.0} total Maximum Life"),
                    origin: Origin::Unknown, origins: vec![], group: 0, tier: None,
                    enabled: item_edit.pseudo_life_enabled,
                    min: Some(item_edit.pseudo_life_min.unwrap_or(default_min)),
                    max: None, affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new() };
                mod_row(ui, total, &mut pm, &mut dirty, &mut editing_filter, &[], None, first_mod_gap!());
                item_edit.pseudo_life_enabled = pm.enabled;
                item_edit.pseudo_life_min = pm.min;
            }
            // Pseudo total Chaos Resistance and Movement
            // Speed rows: starting pseudos that compete for
            // the entry cap of four checked filters.
            let pseudo_chaos = if is_unique || item_edit.base_item_enabled { None } else {
                vaal_core::stats::pseudo_chaos_resistance(&item_edit.modifiers)
            };
            if let Some((total_chaos, default_min)) = pseudo_chaos {
                let mut pm = vaal_core::parser::Modifier {
                    raw: format!("{total_chaos:.0}% total Chaos Resistance"),
                    value: Some(total_chaos),
                    name: format!("{total_chaos:.0}% total Chaos Resistance"),
                    origin: Origin::Unknown, origins: vec![], group: 0, tier: None,
                    enabled: item_edit.pseudo_chaos_enabled,
                    min: Some(item_edit.pseudo_chaos_min.unwrap_or(default_min)),
                    max: None, affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new() };
                mod_row(ui, total, &mut pm, &mut dirty, &mut editing_filter, &[], None, first_mod_gap!());
                item_edit.pseudo_chaos_enabled = pm.enabled;
                item_edit.pseudo_chaos_min = pm.min;
            }
            let pseudo_movement = if is_unique || item_edit.base_item_enabled { None } else {
                vaal_core::stats::pseudo_movement_speed(&item_edit.modifiers)
            };
            if let Some((total_move, default_min)) = pseudo_movement {
                let mut pm = vaal_core::parser::Modifier {
                    raw: format!("{total_move:.0}% increased Movement Speed"),
                    value: Some(total_move),
                    name: format!("{total_move:.0}% increased Movement Speed"),
                    origin: Origin::Unknown, origins: vec![], group: 0, tier: None,
                    enabled: item_edit.pseudo_movement_enabled,
                    min: Some(item_edit.pseudo_movement_min.unwrap_or(default_min)),
                    max: None, affix: Some("Pseudo".into()), range: None,
                    socketable: None, essence: None, tags: Vec::new() };
                mod_row(ui, total, &mut pm, &mut dirty, &mut editing_filter, &[], None, first_mod_gap!());
                item_edit.pseudo_movement_enabled = pm.enabled;
                item_edit.pseudo_movement_min = pm.min;
            }
            // EE2 pseudo total attribute rows, unchecked on
            // entry: Bramble Strike 32 total Dexterity min 31,
            // Grim Keep Intelligence, Eagle Barrier Strength.
            // Components hide behind the pseudo row below.
            if !is_unique && !item_edit.base_item_enabled {
                for attribute in ["Strength", "Dexterity", "Intelligence"] {
                    let Some((total_attr, default_min)) =
                        vaal_core::stats::pseudo_attribute(
                            &item_edit.modifiers, attribute) else { continue };
                    let (enabled, min) = match attribute {
                        "Strength" => (item_edit.pseudo_strength_enabled,
                            item_edit.pseudo_strength_min),
                        "Dexterity" => (item_edit.pseudo_dexterity_enabled,
                            item_edit.pseudo_dexterity_min),
                        _ => (item_edit.pseudo_intelligence_enabled,
                            item_edit.pseudo_intelligence_min),
                    };
                    let mut pm = vaal_core::parser::Modifier {
                        raw: format!("{total_attr:.0} total to {attribute}"),
                        value: Some(total_attr),
                        name: format!("{total_attr:.0} total to {attribute}"),
                        origin: Origin::Unknown, origins: vec![], group: 0,
                        tier: None, enabled,
                        min: Some(min.unwrap_or(default_min)), max: None,
                        affix: Some("Pseudo".into()), range: None,
                        socketable: None, essence: None, tags: Vec::new() };
                    mod_row(ui, total, &mut pm, &mut dirty,
                        &mut editing_filter, &[], None,
                        first_mod_gap!());
                    match attribute {
                        "Strength" => {
                            item_edit.pseudo_strength_enabled = pm.enabled;
                            item_edit.pseudo_strength_min = pm.min; }
                        "Dexterity" => {
                            item_edit.pseudo_dexterity_enabled = pm.enabled;
                            item_edit.pseudo_dexterity_min = pm.min; }
                        _ => {
                            item_edit.pseudo_intelligence_enabled = pm.enabled;
                            item_edit.pseudo_intelligence_min = pm.min; }
                    }
                }
            }
            let pseudo_arg = pseudo.filter(|_| item_edit.pseudo_resistance_enabled);
            let pseudo_mana_arg = pseudo_mana.filter(|_| item_edit.pseudo_mana_enabled);
            let pseudo_es_arg = pseudo_es.filter(|_| item_edit.pseudo_es_enabled);
            let pseudo_life_arg = pseudo_life.filter(|_| item_edit.pseudo_life_enabled);
            let pseudo_chaos_arg = pseudo_chaos.filter(|_| item_edit.pseudo_chaos_enabled);
            let pseudo_movement_arg = pseudo_movement.filter(|_| item_edit.pseudo_movement_enabled);
            if is_waystone {
                // Explicit mods collapsed behind one row; opened,
                // only this mods area scrolls (capped height),
                // header, Suggested, prices and bottom bar stay
                // fixed. No scrollbar on the overlay itself.
                let explicit_count = item_edit.modifiers.iter()
                    .filter(|m| m.socketable.is_none()
                        && !m.has_origin(&Origin::Rune)).count();
                if explicit_count > 0 {
                    let avail = total - d::PANEL_PADDING_X * 2.0;
                    if waystone_mods_header(ui, avail, explicit_count,
                                            waystone_expanded) {
                        waystone_expanded = !waystone_expanded;
                    }
                    if waystone_expanded {
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .id_salt("waystone-mods")
                            .auto_shrink([false, false])
                            .max_height(d::WAYSTONE_MODS_SCROLL_H)
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                explicit_mod_rows(ui, total, &mut item_edit,
                                    pseudo_arg, pseudo_mana_arg, pseudo_es_arg, pseudo_life_arg,
                                    pseudo_chaos_arg, pseudo_movement_arg,
                                    &mut dirty, &mut editing_filter,
                                    &self.socketable_icons, &self.essence_icons,
                                    &self.origin_icons, &mut first_mod_row);
                            });
                    }
                }
            } else {
                explicit_mod_rows(ui, total, &mut item_edit,
                    pseudo_arg, pseudo_mana_arg, pseudo_es_arg, pseudo_life_arg,
                    pseudo_chaos_arg, pseudo_movement_arg,
                    &mut dirty, &mut editing_filter,
                    &self.socketable_icons, &self.essence_icons,
                    &self.origin_icons, &mut first_mod_row);
            }
            if item_edit.base_item_enabled {
                if let Some((_id, count, label, _exact)) =
                    trade::base_empty_modifier(&item_edit) {
                    // Below the modifiers: exact empty count
                    // label, then chips juntos Any, Prefix
                    // and Suffix in one segmented track.
                    // Selected purple translucent, white
                    // text, no purple border under the name.
                    ui.add_space(10.0);
                    ui.label(txt(&format!("{count} {label}"),
                        12.0, col(d::TOP_TEXT)));
                    ui.add_space(6.0);
                    let avail = total - d::PANEL_PADDING_X * 2.0;
                    let (track, _) = ui.allocate_exact_size(
                        egui::vec2(avail, 34.0), egui::Sense::hover());
                    ui.painter().rect_filled(track, 6.0, col(d::FIELD_BG));
                    ui.painter().rect_stroke(track, 6.0,
                        egui::Stroke::new(1.0_f32, col(d::PANEL_BORDER)));
                    let segment_w = (avail - 6.0) / 3.0;
                    for (i, (label, side)) in [("Any", "any"),
                        ("Prefix", "prefix"), ("Suffix", "suffix")]
                        .into_iter().enumerate() {
                        let selected = item_edit.base_empty_side.as_deref()
                            == Some(side);
                        let rect = egui::Rect::from_min_size(
                            egui::pos2(track.min.x + 3.0
                                + i as f32 * segment_w,
                                track.min.y + 3.0),
                            egui::vec2(segment_w, 28.0));
                        let resp = ui.interact(rect,
                            ui.id().with(("empty-side-segment", label)),
                            egui::Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(
                                egui::CursorIcon::PointingHand);
                        }
                        if selected {
                            let purple = col(d::SELECTION_PURPLE);
                            ui.painter().rect_filled(rect, 4.0,
                                egui::Color32::from_rgba_unmultiplied(
                                    purple.r(), purple.g(), purple.b(), 41));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 4.0,
                                egui::Color32::from_rgb(0x26, 0x32, 0x44));
                        }
                        ui.painter().text(rect.center(),
                            egui::Align2::CENTER_CENTER, label,
                            inter_bold(11.0),
                            if selected { egui::Color32::WHITE }
                            else { col(d::TOP_TEXT) });
                        if resp.clicked() && !selected {
                            item_edit.base_empty_side = Some(side.into());
                            dirty = true;
                        }
                    }
                    // Breathing room between the chip track
                    // and the price list hr below it.
                    ui.add_space(12.0);
                }
            }
        })); }
        self.mods_band_rect = mods_band_rect;
        self.waystone_mods_expanded = waystone_expanded;
        self.editing_filter = editing_filter || self.socket_editing;
        if dirty {
            wake_interaction(ui);
            self.filters_dirty = true;
            let arc = Arc::new(item_edit.clone());
            self.edit_cache = Some((arc.clone(), item_edit));
            apply_filter_edit(&self.state, arc);
        } else {
            self.edit_cache = Some((item.clone(), item_edit));
        }
        // Search sits in the listings header row, aligned with
        // Trade on the same baseline and in the same button
        // colors (Leonardo screenshot: Search floated in its
        // own band above). Hovering Search disables it and
        // searches after a 20ms dwell (Leonardo 2026-12-26).
        let mut search_trigger: Option<&str> = None;
        // Search shows before the first search (overlay opens
        // with only pseudo resistance/Life checked, user marks
        // the rest, hover Search searches), hides once a
        // search runs, and returns only on a filter edit
        // (Leonardo 2026-12-25). A failed search also hides
        // it: checked_at stays 0 on failure, and resurfacing
        // there let hover re-fire the identical failed query
        // every second into a GGG 429 (PC log 23:40Z). Retry
        // is a filter edit or a fresh Ctrl+D, never a loop.
        // While checking it stays hidden even after an edit,
        // so a second search can never queue behind the first.
        let search_visible = search_button_visible(
            state.checking, self.filters_dirty,
            state.checked_at_unix, state.search_attempted);
        if !search_visible { self.search_hover.reset(); }
        // .panel Similar listings BELOW modifiers (Leonardo rule).
        let mut clicked_eye: Option<Listing> = None;
        self.listing_band_rect = Some(band(ui, col(d::RESULTS_BG), d::LISTING_BOX_MARGIN_X, 12.0,
             Some(col(d::PANEL_BORDER)), |ui| {
            ui.set_width(total - d::LISTING_BOX_MARGIN_X * 2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let buttons_w = trade_link_width("Trade")
                    + if search_visible {
                        8.0 + trade_link_width("Search")
                    } else { 0.0 };
                ui.add_space(d::LISTING_INNER_PADDING_X);
                cell(ui, total - d::LISTING_CONTENT_INSET_X * 2.0 - buttons_w,
                    d::PANEL_HEAD_MIN_HEIGHT,
                    egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(mixed_number_job(&format!("{} matched{}", trade::matched_count_label(state.search_total), if state.listings.iter().any(|l| l.instant_buyout) { " · Instant" } else { "" }), inter(12.0), col(d::APP_TEXT), 12.0 * d::LETTER_SPACING_EM)); });
                cell(ui, buttons_w, d::PANEL_HEAD_MIN_HEIGHT,
                    egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    if trade_link(ui, "Trade").clicked() && !state.search_id.is_empty() {
                        // Hold pinned until PoE foreground again:
                        // browser focus and mouse leave must not
                        // close the overlay (Leonardo v0.1.23).
                        self.trade_hold.start();
                        log("open in trade: overlay held until PoE foreground");
                        open_url(&trade::open_in_trade_url(&self.settings.league, &state.search_id));
                    }
                    if search_visible {
                        ui.add_space(8.0);
                        // Hover dwell (Leonardo): stopping over
                        // Search disables it for 20ms, then the
                        // search runs. Disabled still senses hover
                        // so leaving cancels and the timer frame
                        // can fire; click cannot bypass the dwell.
                        let pending = self.search_hover.pending();
                        let resp = trade_link_enabled(ui, "Search", !pending);
                        let entered = self.search_hover
                            .on_hover_at(resp.hovered(), now_ms());
                        if let Some(ms) = self.search_hover
                            .remaining_ms(now_ms()) {
                            ui.ctx().request_repaint_after(
                                std::time::Duration::from_millis(ms.max(1)));
                        }
                        if entered { search_trigger = Some("hover"); }
                    }
                });
                ui.add_space(d::LISTING_INNER_PADDING_X);
            });
            // Compact option B: matched header above is the
            // count, no duplicate total line or big gap
            // pushing listings down.
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                // Price header starts over the eye, both at
                // the approved 18px content inset.
                ui.add_space(d::LISTING_INNER_PADDING_X);
                cell(ui, d::listing_price_width(total), 14.0, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(small_caps("Price", 11.0, col(d::TOP_TEXT), 0.0, false));
                });
                ui.add_space(d::LISTING_GRID_GAP);
                cell(ui, d::LISTING_GRID_AGE_COL, 14.0, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(small_caps("Lvl", 11.0, col(d::TOP_TEXT), 0.0, false));
                });
                ui.add_space(d::LISTING_GRID_GAP);
                cell(ui, d::LISTING_GRID_STATUS_COL, 14.0, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(d::LISTING_AGE_RIGHT_INSET);
                    ui.label(small_caps("Listed", 11.0, col(d::TOP_TEXT), 0.0, false));
                });
                ui.add_space(d::LISTING_INNER_PADDING_X);
            });
            ui.add_space(4.0);
            // Only the price list scrolls (Leonardo): it takes the
            // height left in the body, minus the Why band reserve.
            let rows_h = (ui.available_height()
                - if state.why_open { 96.0 } else { 0.0 }).clamp(60.0, 1400.0);
            egui::ScrollArea::vertical().id_salt("price-list")
                .auto_shrink([false, false])
                .max_height(rows_h)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                // Virtualized: only visible rows render, row
                // height is exact (7 + 18 + 7), so scrolling
                // never lays out off-screen listings.
                .show_rows(ui, d::LISTING_PADDING_Y * 2.0 + d::LISTING_ICON_SIZE,
                    state.listings.len().min(20), |ui, range| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    for idx in range {
                        let l = &state.listings[idx];
                        let eye_active = self.compare_pinned && self.compare.as_ref()
                            .map(|c| c.listing.id == l.id
                                && c.generation == state.generation)
                            .unwrap_or(false);
                        if self.listing_row(ui, total, l, idx, eye_active,
                            quick_view_allowed(&item)) {
                            clicked_eye = Some(l.clone());
                        }
                    }
                    if state.listings.is_empty() && !state.checking {
                        ui.label(txt("No live listings.", 11.0, col(d::TOP_TEXT)));
                    }
                });
        }));
        if let Some(how) = search_trigger {
            // Clone the item Arc and DROP the state guard before
            // run_research locks state again on this UI thread.
            // A temporary guard in an `if let` scrutinee lives
            // through the whole body in Rust, so the old shape
            // deadlocked the UI inside run_research: PC log
            // 2026-12-25 showed "search triggered by hover" and
            // "re-search after filter edit", then no live search
            // ever started and the frozen pinned overlay only
            // vanished on click outside, looking like a crash.
            let item = { lock_state(&self.state).item.clone() };
            if let Some(it) = item {
                log(&format!("search triggered by {how}"));
                self.filters_dirty = false;
                // Search hides now; hover resets while hidden so
                // it returning under a parked cursor on the next
                // edit never fires a search by itself.
                if !run_research(self.state.clone(), self.settings.clone(), (*it).clone()) {
                    self.filters_dirty = true;
                    lock_state(&self.state).status =
                        "Busy, hover Search again in a moment.".into();
                }
            }
        }
        if state.why_open {
            band(ui, col(d::PANEL_BG), d::PANEL_PADDING_X, 10.0, None, |ui| {
                ui.set_width(total - d::PANEL_PADDING_X * 2.0);
                if let Some(e) = &state.estimate {
                    ui.label(txt(&format!("Patient {:.0} · {}% sell chance · {} · {} valid, {} ignored · confidence {}", e.patient_amount, e.sell_chance, e.expected, e.valid, e.ignored, e.confidence), 11.0, col(d::TOP_TEXT)));
                    ui.add_space(4.0);
                    if !e.note.is_empty() { ui.label(txt(&e.note, 11.0, col(d::TOP_TEXT))); ui.add_space(4.0); }
                }
                ui.label(txt("Fresh listings, instant buyout weighted most, asking price included. Inflated, duplicate and stale listings removed. Exact resistances by type. Chance and time are estimates, never a guarantee.", 11.0, col(d::TOP_TEXT)));
            });
        }
        // Eye click compare state (Leonardo 2026-12-27): hover
        // only turns the eye white, it never opens the panel,
        // it was getting in the way. Clicking an eye opens that
        // listing and it stays; clicking the same eye again
        // closes it; clicking another eye switches to it.
        if self.compare.as_ref().map(|c| c.generation != state.generation).unwrap_or(false) {
            self.compare = None; self.compare_pinned = false;
        }
        if let Some(listing) = clicked_eye.filter(|_|
            quick_view_allowed(&item)) {
            let same = self.compare.as_ref()
                .map(|c| c.listing.id == listing.id && c.generation == state.generation)
                .unwrap_or(false);
            if same && self.compare_pinned {
                self.compare = None; self.compare_pinned = false;
            } else {
                self.compare_pinned = true;
                self.compare_open_seq += 1;
                // Route proof in the log (Leonardo 2026-12-27
                // tablet still old): every type opens the one
                // quick panel, no legacy fallback exists.
                log(&format!("quick panel open class={:?} listing={}",
                    item.item_class, listing.id));
                let quick_url = if !listing.item.icon.is_empty() {
                    listing.item.icon.clone()
                } else { listing.icon.clone() };
                let generation = state.generation;
                self.compare = Some(Arc::new(CompareData {
                    generation,
                    open_seq: self.compare_open_seq,
                    item: (**item).clone(), listing }));
                // Clicked listing jumps the post-price queue.
                // It still respects the global two-download
                // gate and singleflight disk cache.
                if !quick_url.is_empty()
                    && !self.listing_icons.contains_key(&quick_url)
                    && !lock_state(&self.state).listing_images
                        .contains_key(&quick_url) {
                    let st = self.state.clone();
                    let job: IconJob = Box::new(move || {
                        let key = vaal_core::waystones::listing_art_key(&quick_url);
                        let url_fetch = quick_url.clone();
                        if let Some(bytes) = fetch_icon_singleflight(&key, move ||
                            trade::fetch_image_bytes(&url_fetch)) {
                            if is_current(&st, generation) {
                                insert_bounded(
                                    &mut lock_state(&st).listing_images,
                                    quick_url, bytes);
                                wake_ui();
                            }
                        }
                    });
                    let gate_state = self.state.clone();
                    std::thread::spawn(move || {
                        run_icon_jobs_capped(vec![job], &move ||
                            is_current(&gate_state, generation));
                    });
                }
            }
            COMPARE_OPEN.store(self.compare.is_some(),
                std::sync::atomic::Ordering::SeqCst);
            ui.ctx().request_repaint();
        }
    }

    /// .listing grid 1fr 42px 82px gap 7, padding 7/0, no per-listing arrow link (only Open in Trade full search),
    /// border-top. Returns true only when the eye is clicked:
    /// hover turns the eye white but never opens quick view
    /// (Leonardo 2026-12-27).
    fn listing_row(&self, ui: &mut egui::Ui, total: f32, l: &Listing, idx: usize,
                   eye_active: bool, quick_allowed: bool) -> bool {
        let mut eye_clicked = false;
        if idx % 2 == 0 {
            let r = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(total - d::LISTING_BOX_MARGIN_X * 2.0, d::LISTING_ICON_SIZE + d::LISTING_PADDING_Y * 2.0));
            ui.painter().rect_filled(r, 0.0, egui::Color32::from_rgb(0x28,0x34,0x49));
        }
        ui.add_space(d::LISTING_PADDING_Y);
        let row_rect = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            // Eye glyph at the same 18px inset as the Price
            // header: its 6px click padding sits inside the
            // 8px inner breathing, and the price cell grows
            // by that padding so Lvl keeps the header column.
            // Listed time ends 18px from the right edge.
            ui.add_space(d::LISTING_INNER_PADDING_X - d::EYE_PADDING);
            cell(ui, d::listing_price_width(total) + d::EYE_PADDING,
                d::LISTING_ICON_SIZE,
                egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                if quick_allowed {
                    let eye = pointer(lucide_eye(ui, d::EYE_SIZE, eye_active));
                    if eye.clicked() { eye_clicked = true; }
                } else {
                    // Currency has no quick view: keep the
                    // price column aligned, no eye to click.
                    ui.allocate_exact_size(
                        egui::vec2(d::EYE_SIZE + d::EYE_PADDING * 2.0,
                            d::LISTING_ICON_SIZE),
                        egui::Sense::hover());
                }
                ui.add_space(d::LISTING_PRICE_GAP);
                self.listing_money(ui, l);
                // Own listing label: seller is the logged-in
                // account, so it never reads as a buy target.
                if l.count > 1 {
                    ui.add_space(8.0);
                    centered_label(ui, &format!("x{}", l.count),
                        inter_bold(d::STATUS_LABEL_SIZE),
                        col(d::STATUS_LABEL_COLOR), d::LISTING_ICON_SIZE);
                }
                if l.is_own(&self.settings.poe_account) {
                    ui.add_space(8.0);
                    centered_label(ui, "Yours", inter_bold(d::STATUS_LABEL_SIZE),
                        col(d::STATUS_LABEL_COLOR), d::LISTING_ICON_SIZE);
                }
            });
            ui.add_space(d::LISTING_GRID_GAP);
            cell(ui, d::LISTING_GRID_AGE_COL, d::LISTING_ICON_SIZE,
                egui::Layout::left_to_right(egui::Align::Center), |ui| {
                // Cinzel SemiBold numerals, level in the same
                // #F5F5F5 as modifier text (Leonardo 2026-12-26).
                centered_label(ui, &l.item.item_level.map(|v| v.to_string()).unwrap_or_default(),
                    inter_bold(d::LISTING_FONT_SIZE), col(d::LISTING_LEVEL_COLOR), d::LISTING_ICON_SIZE);
            });
            ui.add_space(d::LISTING_GRID_GAP);
            cell(ui, d::LISTING_GRID_STATUS_COL, d::LISTING_ICON_SIZE,
                egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                // Fixed status slot, right-aligned: every dot,
                // in demand and gone label shares one right edge,
                // and the age slot starts at the same x on every
                // row (Leonardo v0.1.91, they were misaligned).
                cell(ui, d::LISTING_STATUS_SLOT, d::LISTING_ICON_SIZE,
                    egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if l.in_demand {
                        centered_label(ui, "in demand", inter_bold(d::STATUS_LABEL_SIZE),
                            col(d::STATUS_LABEL_COLOR), d::LISTING_ICON_SIZE);
                    } else if l.gone {
                        centered_label(ui, "gone", inter_bold(d::STATUS_LABEL_SIZE), col(d::AGE_COLOR), d::LISTING_ICON_SIZE);
                    } else if l.instant_buyout {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(d::STATUS_DOT_SIZE, d::STATUS_DOT_SIZE),
                            egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(),
                            d::STATUS_DOT_SIZE / 2.0, col(d::STATUS_DOT_COLOR));
                    }
                });
                ui.add_space(6.0);
                cell(ui, d::LISTING_AGE_SLOT, d::LISTING_ICON_SIZE,
                    egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    age_label_right(ui, l.age_minutes, d::LISTING_ICON_SIZE);
                });
            });
            ui.add_space(d::LISTING_INNER_PADDING_X);
        }).response.rect;
        // padding 7/0 and border-top, explicit.
        ui.add_space(d::LISTING_PADDING_Y);
        ui.painter().hline(
            egui::Rangef::new(row_rect.left(), row_rect.left() + total - d::LISTING_BOX_MARGIN_X * 2.0),
            row_rect.top() - d::LISTING_PADDING_Y + 0.5,
            egui::Stroke::new(1.0_f32, col(d::LISTING_BORDER_TOP)));
        eye_clicked
    }

    /// Eye click quick view: separate frameless viewport left of
    /// the overlay, reference frame with current mods, listing
    /// only for gear, tablet, waystone, gem and fragment.
    /// Currency has no quick view. Stays until eye re-clicked.
    fn render_compare(&mut self, ctx: &egui::Context) {
        if self.compare.as_ref().map(|compare|
            compare.generation != lock_state(&self.state).generation)
            .unwrap_or(false) {
            self.compare = None;
            self.compare_pinned = false;
        }
        if self.compare.as_ref().map(|compare|
            !quick_view_allowed(&compare.item)).unwrap_or(false) {
            self.compare = None;
            self.compare_pinned = false;
        }
        let Some(compare) = self.compare.clone() else {
            self.compare_panel_hovered = false;
            self.compare_last_size = [0.0, 0.0];
            self.compare_last_pos = [f32::NAN, f32::NAN];
            return;
        };
        // Travel result lands here; status is per listing and a
        // new listing never inherits the previous travel line.
        if self.travel_listing_id != compare.listing.id
            && self.travel_rx.is_none() {
            self.travel_listing_id = compare.listing.id.clone();
            self.travel_status.clear();
        }
        let can_travel = compare.listing.can_travel_to_hideout_for(now_unix(), &self.settings.poe_account);
        let listing_is_own = compare.listing.is_own(&self.settings.poe_account);
        let travel_in_flight = self.travel_rx.is_some();
        let travel_status = self.travel_status.clone();
        let outer = ctx.input(|i| i.viewport().outer_rect)
            .unwrap_or(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(512.0, 700.0)));
        // Raised beside the overlay, top aligned with it, height
        // fits all rows: no vertical scrollbar in quick preview
        // (Leonardo). Old eye-anchored 760 cap forced scrolling.
        let monitor_h = ctx.input(|i| i.viewport().monitor_size)
            .map(|m| m.y).unwrap_or(outer.height());
        // One quick panel for approved types (Leonardo
        // 2027-01-01): gear, tablet, waystone, gem and
        // fragment, reference frame, current mods, listing
        // only. Currency never opens quick view.
        let content_height = {
            let lines = compare.listing.item
                .quick_mod_lines_for_class(&compare.item.item_class);
            let center_w = d::QUICK_WIDTH - d::QUICK_SIDE_COL * 2.0;
            // Measure the same galleys the renderer paints,
            // with the same shrink steps and section gaps.
            // The old character estimate overcounted long
            // Enchant lines as wrapped and counted a skill
            // icon before its art existed, leaving empty
            // space below the mods (Leonardo 2026-12-27).
            let mut q_rows_h = if lines.is_empty() { 24.0 } else { 0.0 };
            let mut previous_section = "\0";
            for line in &lines {
                let section = line.section_label();
                if section != previous_section {
                    q_rows_h += d::QUICK_SECTION_HEAD_H;
                }
                previous_section = section;
                let formatted = vaal_core::pricing::format_mod_ranges(
                    &line.text, &line.ranges);
                let style = d::quick_mod_style(line.origin.as_deref());
                let mut scale = 1.0f32;
                let galley = ctx.fonts(|fonts| loop {
                    let job = quick_mod_job_sized(&formatted,
                        col(style.text), center_w, scale);
                    let g = fonts.layout_job(job);
                    if g.size().x <= center_w || scale <= 0.76 {
                        break g;
                    }
                    scale -= 0.06;
                });
                q_rows_h += (galley.size().y + 2.0)
                    .max(d::QUICK_MOD_ROW_H);
            }
            // Body before mods: padding, art and meta row,
            // chips row. Section heads ride in q_rows_h.
            let cat_h = 14.0
                + d::quick_art_height(&compare.item.item_class)
                + 14.0 + 30.0;
            // Real content height, dynamic panel: few
            // mods make a short panel, many mods fill to
            // the mods halfway cap and scroll inside.
            d::quick_panel_height(cat_h, q_rows_h)
                .min((monitor_h - 16.0).max(320.0))
        };
        // Quick view approved position (Leonardo
        // 2026-12-27 mockup): top rises only to halfway
        // through the measured mods band, bottom aligned
        // with the overlay, height dynamic from content.
        // Taller content scrolls inside, header and
        // footer fixed, every item type.
        let (y, height) = {
            let mods_center = self.mods_band_rect
                .map(|b| outer.top()
                    + d::quick_top_limit(b.top(), b.height()));
            let (y, h) = d::quick_dynamic_geometry(
                outer.top(), outer.height(), mods_center,
                content_height);
            (y.max(0.0),
             h.clamp(320.0, (monitor_h - 8.0).max(320.0)))
        };
        let mut x = outer.left() - d::COMPARE_WIDTH - d::COMPARE_GAP_FROM_OVERLAY;
        if x < 0.0 { x = outer.right() + d::COMPARE_GAP_FROM_OVERLAY; }
        let listing_tex = self.listing_icons.get(&compare.listing.item.icon).cloned()
            .or_else(|| self.listing_icons.get(&compare.listing.icon).cloned())
            .or_else(|| {
                // Same exact identity as the checked item:
                // main art is this listing base or unique art,
                // never a similar-search substitute.
                if trade::listing_identity_matches_item(
                    &compare.item, &compare.listing.item) {
                    self.item_tex.as_ref().map(|(_, tex)| tex.clone())
                } else { None }
            });
        let currency_tex = self.currency_tex(&compare.listing.currency).cloned();
        let socketable_texes: std::collections::HashMap<
            String, egui::TextureHandle> = self.socketable_icons.iter()
            .filter(|(name, _)| {
                compare.listing.item.socketed.iter().any(|rune|
                    socketables::canonical_socketable_name(rune) == **name)
                || compare.listing.item.grants.iter().any(|grant|
                    skills::granted_skill_name_from_line(grant)
                        .as_deref() == Some(name.as_str()))
            })
            .map(|(name, tex)| (name.clone(), tex.clone())).collect();
        let hovered = std::rc::Rc::new(std::cell::Cell::new(false));
        let hovered_inner = hovered.clone();
        let travel_listing_id = compare.listing.id.clone();
        let travel_token = compare.listing.hideout_token.clone();
        let travel_clicked = std::rc::Rc::new(std::cell::Cell::new(false));
        let travel_clicked_inner = travel_clicked.clone();
        let close_clicked = std::rc::Rc::new(std::cell::Cell::new(false));
        let close_clicked_inner = close_clicked.clone();
        let league = self.settings.league.clone();
        let divine_rate = if lock_state(&self.state).divine_rate_exalted > 0.0 {
            lock_state(&self.state).divine_rate_exalted
        } else { self.settings.divine_rate_exalted };
        let logo_tex = self.icon.clone();
        let divine_tex = self.divine_icon.clone();
        let exalted_tex = self.exalted_icon.clone();
        let conversion = listing_conversion(compare.listing.amount,
            &compare.listing.currency, compare.listing.price_divine,
            self.settings.divine_rate_exalted,
            self.settings.chaos_per_divine)
            .map(|(amt, cur)| conversion_text(amt, cur));
        let skill_descriptions = lock_state(&self.state)
            .skill_descriptions.clone();
        let builder = egui::ViewportBuilder::default()
            .with_title("Vaal Value compare")
            .with_inner_size([d::COMPARE_WIDTH, height])
            .with_position([x, y])
            .with_decorations(false)
            .with_resizable(true) // resizable=false made winit restore 700 logical (887 physical) over the Win32 full-height rect
            .with_transparent(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_close_button(false)
            .with_minimize_button(false)
            .with_maximize_button(false);
        let compare_id = egui::ViewportId::from_hash_of("vaal-compare");
        // Builder inner size only applies when the viewport is
        // created; hovering a listing with more mods while the
        // preview is open kept the old small height and clipped
        // rows. Sync size and top-aligned position on change.
        if self.compare_last_size != [d::COMPARE_WIDTH, height] {
            ctx.send_viewport_cmd_to(compare_id,
                egui::ViewportCommand::InnerSize(egui::vec2(d::COMPARE_WIDTH, height)));
            self.compare_last_size = [d::COMPARE_WIDTH, height];
        }
        if self.compare_last_pos != [x, y] {
            ctx.send_viewport_cmd_to(compare_id,
                egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            self.compare_last_pos = [x, y];
        }
        ctx.show_viewport_immediate(
            compare_id, builder, move |ctx, _class| {
            egui::CentralPanel::default().frame(egui::Frame::none()
                .fill(col(d::QUICK_BODY_BG))
                .stroke(egui::Stroke::new(1.0_f32, col(d::APP_BORDER)))
                .inner_margin(egui::Margin::same(
                    0.0)))
                .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                if ui.ui_contains_pointer() { hovered_inner.set(true); }
                match quick_panel(ui, &compare, &league, divine_rate,
                    &logo_tex, &divine_tex, &exalted_tex,
                    &listing_tex, &currency_tex, &socketable_texes,
                    &skill_descriptions, &conversion,
                    can_travel, travel_in_flight, &travel_status,
                    listing_is_own) {
                    QuickAction::Travel => travel_clicked_inner.set(true),
                    QuickAction::Close => close_clicked_inner.set(true),
                    QuickAction::None => {}
                }
                if ui.ui_contains_pointer() { hovered_inner.set(true); }
            });
        });
        if close_clicked.get() {
            self.compare = None; self.compare_pinned = false;
            self.compare_panel_hovered = false;
            COMPARE_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
            ctx.request_repaint();
            return;
        }
        if travel_clicked.get() && self.travel_rx.is_none() && can_travel {
            // One human click, one POST with the hideout token.
            // Token moves into the worker thread only, never logged.
            let token = travel_token;
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            self.travel_rx = Some(rx);
            self.travel_listing_id = travel_listing_id;
            self.travel_status = "Traveling...".into();
            log("travel to hideout clicked");
            std::thread::spawn(move || {
                let _ = tx.send(trade::travel_to_hideout(&token));
                wake_ui();
            });
            ctx.request_repaint();
        }
        self.compare_panel_hovered = hovered.get();
    }


    /// Check GitHub in the background (Check now button and the
    /// 6 hour tray re-check). Never blocks the UI thread.
    fn check_update_now(&mut self) {
        if self.update_checking { return; }
        self.update_checking = true;
        // Visible feedback at once (Leonardo: Check now did
        // nothing): the status line says it is checking, then
        // the result, including a private-repo 404, replaces it.
        self.update_status = "Checking GitHub for updates...".into();
        self.last_update_check_ms = now_ms();
        log("update check started (Check now / scheduled)");
        let slot = self.update_slot.clone();
        let repo = self.settings.github_repo.clone();
        std::thread::spawn(move || {
            let result = update::check_github(&repo, VERSION);
            match &result {
                update::UpdateCheck::Release(r) => log(&format!(
                    "update available: {} installer={}", r.version, r.can_auto_update())),
                update::UpdateCheck::UpToDate => log("update check: up to date"),
                update::UpdateCheck::Failed(e) => log(&format!("update check failed: {e}")),
            }
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
            wake_ui();
        });
    }

    /// Update now (Leonardo): download the GitHub installer in the
    /// background with progress, then hand over to the temp helper
    /// that installs silently in place and restarts the app.
    /// Settings are saved first and live in AppData, so league,
    /// hotkeys and login survive the update untouched.
    fn start_update(&mut self, release: &update::Release) {
        if self.update_rx.is_some() { return; }
        if !cfg!(windows) {
            self.update_status =
                "Self-update installs the Windows build; open the release page instead.".into();
            return;
        }
        let _ = self.settings.save();
        self.update_status = format!("Downloading {}...", release.version);
        self.update_progress = Some((0, release.installer_size));
        log(&format!("self-update started: {} -> {}",
            VERSION, release.version));
        let (tx, rx) = sync_channel::<UpdateEvent>(4);
        self.update_rx = Some(rx);
        let release = release.clone();
        std::thread::spawn(move || {
            let tx_progress = tx.clone();
            let mut last_pct = u64::MAX;
            let result = update::download_installer(&release, |done, total| {
                let pct = if total > 0 { done * 100 / total } else { 0 };
                if pct != last_pct {
                    last_pct = pct;
                    let _ = tx_progress.try_send(UpdateEvent::Progress(done, total));
                }
            });
            let _ = tx.send(match result {
                Ok(path) => UpdateEvent::Downloaded(path),
                Err(e) => UpdateEvent::Failed(e),
            });
            wake_ui();
        });
    }

    fn poll_travel(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.travel_rx else { return };
        match rx.try_recv() {
            Ok(Ok(true)) => {
                self.travel_status = "Traveling to hideout...".into();
                self.travel_rx = None;
            }
            Ok(Ok(false)) => {
                self.travel_status =
                    "Item contested or already gone.".into();
                self.travel_rx = None;
            }
            Ok(Err(e)) => {
                self.travel_status = e;
                self.travel_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.travel_status = "Travel failed. Try again.".into();
                self.travel_rx = None;
            }
            Err(_) => ctx.request_repaint_after(
                std::time::Duration::from_millis(500)),
        }
    }

    fn poll_update(&mut self, ctx: &egui::Context, surface: bool) {
        let Some(rx) = &self.update_rx else { return };
        if surface { ctx.request_repaint_after(std::time::Duration::from_millis(120)); }
        loop {
            match rx.try_recv() {
                Ok(UpdateEvent::Progress(done, total)) => {
                    self.update_progress = Some((done, total));
                    self.update_status = if total > 0 {
                        format!("Downloading update... {:.0}%",
                            done as f64 * 100.0 / total as f64)
                    } else { "Downloading update...".into() };
                }
                Ok(UpdateEvent::Downloaded(installer)) => {
                    self.update_rx = None;
                    self.update_progress = None;
                    self.update_status =
                        "Installing update and restarting...".into();
                    log(&format!("self-update downloaded: {}",
                        installer.display()));
                    let _ = self.settings.save();
                    match spawn_update_helper(&installer) {
                        Ok(()) => {
                            log("self-update helper spawned, exiting for install");
                            std::process::exit(0);
                        }
                        Err(e) => {
                            log(&format!("self-update helper failed: {e}"));
                            self.update_status = format!(
                                "Could not start the installer: {e}. Try Update now again.");
                        }
                    }
                    return;
                }
                Ok(UpdateEvent::Failed(e)) => {
                    self.update_rx = None;
                    self.update_progress = None;
                    log(&format!("self-update failed: {e}"));
                    self.update_status = e;
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.update_rx = None;
                    self.update_progress = None;
                    self.update_status =
                        "Update download stopped. Try Update now again.".into();
                    return;
                }
            }
        }
    }

    /// Drain the login channel every frame, not only while the
    /// settings tab renders: capture finishing while settings is
    /// hidden used to sit in the channel and the status never
    /// changed on screen.
    fn poll_login(&mut self, ctx: &egui::Context, surface: bool) {
        if let Some(rx) = &self.login_rx {
            match rx.try_recv() {
                Ok(Ok((sess, account))) => {
                    // Empty sess: login child already stored it
                    // DPAPI and parent loaded it. Pasted session
                    // arrives with a value and stores here.
                    let stored = if sess.is_empty() { Ok(()) }
                        else { vaal_core::auth::save_session(&sess) };
                    match stored {
                        Ok(()) => {
                            self.settings.poe_account = account.clone();
                            let _ = self.settings.save();
                            self.login_status = format!("Logged in as {account}. Searches use your account rate limit.");
                            log(&format!("poe login status updated live account={account}"));
                        }
                        Err(e) => { log(&format!("poe login store failed: {e}"));
                            self.login_status = "Could not store the session securely. Try again.".into(); }
                    }
                    self.login_rx = None;
                }
                Ok(Err(e)) => { self.login_status = e; self.login_rx = None; }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    log("poe login channel disconnected without result");
                    self.login_status = "Login window closed without a result. Try again, or use Open login in browser and paste the POESESSID session.".into();
                    self.login_rx = None;
                }
                Err(_) => {} // repaint scheduled below, once
            }
        }
        if surface && self.login_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Ready toast in its own immediate viewport, like the
    /// quick view: own HWND, no-activate, always on top, no
    /// taskbar or Alt-Tab entry, mouse passthrough so clicks
    /// reach the game, exact 344x72 bottom center on the
    /// game monitor. The overlay root stays parked
    /// off-screen and hidden behind it; Ctrl+D or Alt+E
    /// dismisses the toast and opens the overlay on its own
    /// surface, never resizing this window (Leonardo
    /// 2026-12-27).
    /// Inventory marker: white veil at 5 percent over
    /// the game monitor, clean transparent spotlight at
    /// the Ctrl+D cursor, one magenta dot only, no
    /// outline, no ring, circular smooth spotlight, short
    /// smooth fade in. On Windows this is a native
    /// layered window composited by DWM from a
    /// premultiplied bitmap, click through, no focus, no
    /// taskbar. The earlier egui viewport version showed
    /// an opaque gray veil and a black spotlight square
    /// on Leonardo PC in v0.4.194 to v0.4.196: winit adds
    /// WS_EX_LAYERED for mouse passthrough, and a layered
    /// OpenGL window without UpdateLayeredWindow makes
    /// DWM ignore the framebuffer alpha, so the veil rgb
    /// showed as gray and the transparent clear showed
    /// as black. Root transparent config did not change
    /// that. The bitmap path has no GL alpha to ignore.
    /// It never tracks inventory scrolling or item
    /// movement; closing the overlay clears it and a new
    /// Ctrl+D recaptures the point.
    fn render_inventory_marker(&mut self, ctx: &egui::Context) {
        let desired = if self.show_settings || !self.overlay.visible {
            None
        } else {
            INVENTORY_MARKER.lock().ok().and_then(|m| *m)
        };
        #[cfg(windows)]
        self.sync_native_marker(ctx, desired);
        #[cfg(not(windows))]
        self.render_marker_viewport(ctx, desired);
    }

    /// Fade progress for the current marker generation.
    /// Returns constant alpha 0 to 255 and schedules the
    /// next 16ms repaint only while the fade runs, so
    /// idle CPU stays at zero after about 180ms.
    fn marker_fade_alpha(&mut self, ctx: &egui::Context,
                         generation: u64) -> u8 {
        if self.marker_last_gen != generation {
            self.marker_last_gen = generation;
            self.marker_fade_start = Some(std::time::Instant::now());
        }
        let elapsed = self.marker_fade_start
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(vaal_core::overlay::INVENTORY_FADE_MS);
        let alpha = vaal_core::overlay::inventory_marker_fade_alpha(elapsed);
        if alpha < 255 {
            ctx.request_repaint_after(
                std::time::Duration::from_millis(16));
        }
        alpha
    }

    #[cfg(windows)]
    fn destroy_native_marker(&mut self) {
        use std::ffi::c_void;
        #[link(name = "user32")]
        extern "system" {
            fn DestroyWindow(hwnd: *mut c_void) -> i32;
        }
        #[link(name = "gdi32")]
        extern "system" {
            fn SelectObject(dc: *mut c_void, obj: *mut c_void)
                -> *mut c_void;
            fn DeleteObject(obj: *mut c_void) -> i32;
            fn DeleteDC(dc: *mut c_void) -> i32;
        }
        unsafe {
            if self.marker_native_dc != 0 {
                if self.marker_native_old_bitmap != 0 {
                    SelectObject(self.marker_native_dc as *mut c_void,
                        self.marker_native_old_bitmap as *mut c_void);
                }
                DeleteDC(self.marker_native_dc as *mut c_void);
            }
            if self.marker_native_bitmap != 0 {
                DeleteObject(self.marker_native_bitmap as *mut c_void);
            }
            if self.marker_native_hwnd != 0 {
                DestroyWindow(self.marker_native_hwnd as *mut c_void);
            }
        }
        self.marker_native_hwnd = 0;
        self.marker_native_dc = 0;
        self.marker_native_bitmap = 0;
        self.marker_native_old_bitmap = 0;
        self.marker_fade_start = None;
        INVENTORY_MARKER_HWND.store(0,
            std::sync::atomic::Ordering::SeqCst);
    }

    #[cfg(windows)]
    fn sync_native_marker(&mut self, ctx: &egui::Context,
                          desired: Option<InventoryMarker>) {
        use std::ffi::c_void;
        #[repr(C)]
        struct BlendFunction {
            blend_op: u8, blend_flags: u8,
            constant_alpha: u8, alpha_format: u8,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct BitmapInfoHeader {
            size: u32, width: i32, height: i32, planes: u16,
            bit_count: u16, compression: u32, size_image: u32,
            x_pels: i32, y_pels: i32, clr_used: u32,
            clr_important: u32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn RegisterClassW(cls: *const c_void) -> u16;
            fn CreateWindowExW(ex_style: u32, class: *const u16,
                title: *const u16, style: u32, x: i32, y: i32,
                w: i32, h: i32, parent: *mut c_void,
                menu: *mut c_void, instance: *mut c_void,
                param: *mut c_void) -> *mut c_void;
            fn GetDC(hwnd: *mut c_void) -> *mut c_void;
            fn ReleaseDC(hwnd: *mut c_void, dc: *mut c_void) -> i32;
            fn UpdateLayeredWindow(hwnd: *mut c_void,
                dc_dst: *mut c_void, ppt_dst: *const [i32; 2],
                psize: *const [i32; 2], dc_src: *mut c_void,
                ppt_src: *const [i32; 2], cr_key: u32,
                pblend: *const BlendFunction, flags: u32) -> i32;
            fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
            fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void,
                x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
            fn DefWindowProcW(hwnd: *mut c_void, msg: u32,
                w: usize, l: isize) -> isize;
            fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        }
        #[link(name = "gdi32")]
        extern "system" {
            fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
            fn CreateDIBSection(dc: *mut c_void,
                info: *const BitmapInfoHeader, usage: u32,
                bits: *mut *mut c_void, section: *mut c_void,
                offset: u32) -> *mut c_void;
            fn SelectObject(dc: *mut c_void, obj: *mut c_void)
                -> *mut c_void;
        }
        let Some(marker) = desired else {
            if self.marker_native_hwnd != 0 {
                self.destroy_native_marker();
            }
            return;
        };
        let new_generation = self.marker_last_gen != marker.generation
            || self.marker_native_hwnd == 0;
        let alpha = self.marker_fade_alpha(ctx, marker.generation);
        if new_generation {
            self.destroy_native_marker();
            self.marker_last_gen = marker.generation;
            self.marker_fade_start = Some(std::time::Instant::now());
            let width = marker.monitor.right - marker.monitor.left;
            let height = marker.monitor.bottom - marker.monitor.top;
            if width <= 0 || height <= 0 { return; }
            let center = (marker.cursor.0 - marker.monitor.left,
                          marker.cursor.1 - marker.monitor.top);
            let pixels = vaal_core::overlay::inventory_marker_pixels(
                width, height, center, marker.scale);
            unsafe {
                // Register once per process; a second call
                // fails harmlessly with class exists.
                #[repr(C)]
                struct WndClassW {
                    style: u32,
                    wnd_proc: Option<unsafe extern "system" fn(
                        *mut c_void, u32, usize, isize) -> isize>,
                    cls_extra: i32, wnd_extra: i32,
                    instance: *mut c_void, icon: *mut c_void,
                    cursor: *mut c_void, background: *mut c_void,
                    menu_name: *const u16, class_name: *const u16,
                }
                let class_name: Vec<u16> =
                    "VaalValueInventoryMarker".encode_utf16()
                        .chain([0]).collect();
                let title: Vec<u16> =
                    "Vaal Value inventory marker".encode_utf16()
                        .chain([0]).collect();
                let instance = GetModuleHandleW(std::ptr::null());
                let cls = WndClassW {
                    style: 0,
                    wnd_proc: Some(DefWindowProcW),
                    cls_extra: 0, wnd_extra: 0,
                    instance, icon: std::ptr::null_mut(),
                    cursor: std::ptr::null_mut(),
                    background: std::ptr::null_mut(),
                    menu_name: std::ptr::null(),
                    class_name: class_name.as_ptr(),
                };
                RegisterClassW(&cls as *const WndClassW as *const c_void);
                // WS_EX_LAYERED, WS_EX_TRANSPARENT,
                // WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                // WS_EX_TOPMOST. WS_POPUP, never activated.
                let hwnd = CreateWindowExW(
                    0x0008_0000 | 0x0000_0020 | 0x0800_0000
                        | 0x0000_0080 | 0x0000_0008,
                    class_name.as_ptr(), title.as_ptr(),
                    0x8000_0000,
                    marker.monitor.left, marker.monitor.top,
                    width, height,
                    std::ptr::null_mut(), std::ptr::null_mut(),
                    instance, std::ptr::null_mut());
                if hwnd.is_null() {
                    log("inventory marker native window failed");
                    return;
                }
                let screen_dc = GetDC(std::ptr::null_mut());
                let mem_dc = CreateCompatibleDC(screen_dc);
                let header = BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width, height: -height, planes: 1,
                    bit_count: 32, compression: 0, size_image: 0,
                    x_pels: 0, y_pels: 0, clr_used: 0,
                    clr_important: 0,
                };
                let mut bits: *mut c_void = std::ptr::null_mut();
                let bitmap = CreateDIBSection(screen_dc, &header, 0,
                    &mut bits, std::ptr::null_mut(), 0);
                if mem_dc.is_null() || bitmap.is_null() || bits.is_null() {
                    log("inventory marker bitmap failed");
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                    self.marker_native_hwnd = hwnd as isize;
                    self.destroy_native_marker();
                    return;
                }
                std::ptr::copy_nonoverlapping(pixels.as_ptr(),
                    bits as *mut u32, pixels.len());
                let old = SelectObject(mem_dc, bitmap);
                self.marker_native_hwnd = hwnd as isize;
                self.marker_native_dc = mem_dc as isize;
                self.marker_native_bitmap = bitmap as isize;
                self.marker_native_old_bitmap = old as isize;
                self.marker_native_pos =
                    [marker.monitor.left, marker.monitor.top];
                self.marker_native_size = [width, height];
                INVENTORY_MARKER_HWND.store(hwnd as isize,
                    std::sync::atomic::Ordering::SeqCst);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                log(&format!(
                    "inventory marker native layered {}x{} at {},{} veil=5% fade={}ms dot only",
                    width, height, marker.monitor.left,
                    marker.monitor.top,
                    vaal_core::overlay::INVENTORY_FADE_MS));
            }
        }
        if self.marker_native_hwnd == 0 { return; }
        unsafe {
            let blend = BlendFunction {
                blend_op: 0, blend_flags: 0,
                constant_alpha: alpha, alpha_format: 1,
            };
            let src = [0i32, 0];
            // ULW_ALPHA = 2, per pixel alpha from the
            // bitmap times the fade constant alpha.
            UpdateLayeredWindow(
                self.marker_native_hwnd as *mut c_void,
                std::ptr::null_mut(),
                &self.marker_native_pos,
                &self.marker_native_size,
                self.marker_native_dc as *mut c_void,
                &src, 0, &blend, 2);
            if new_generation {
                // SW_SHOWNOACTIVATE, then below the overlay
                // root so the veil never washes the panel,
                // still above the game.
                ShowWindow(self.marker_native_hwnd as *mut c_void, 4);
                let root = OVERLAY_HWND.load(
                    std::sync::atomic::Ordering::SeqCst) as *mut c_void;
                if !root.is_null() {
                    SetWindowPos(self.marker_native_hwnd as *mut c_void,
                        root, 0, 0, 0, 0,
                        0x0001 | 0x0002 | 0x0010);
                }
            }
        }
    }

    #[cfg(not(windows))]
    fn render_marker_viewport(&mut self, ctx: &egui::Context,
                              desired: Option<InventoryMarker>) {
        let Some(marker) = desired else { return };
        let fade = self.marker_fade_alpha(ctx, marker.generation);
        let g = marker.geometry;
        let builder = egui::ViewportBuilder::default()
            .with_title("Vaal Value inventory marker")
            .with_inner_size(g.size)
            .with_position(g.position)
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_mouse_passthrough(true)
            .with_close_button(false)
            .with_minimize_button(false)
            .with_maximize_button(false);
        let marker_id = egui::ViewportId::from_hash_of(
            "vaal-inventory-marker");
        ctx.request_repaint_of(marker_id);
        ctx.show_viewport_deferred(marker_id, builder,
            move |ctx, _class| {
            egui::CentralPanel::default().frame(
                egui::Frame::none().fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::ZERO))
                .show(ctx, |ui| {
                let rect = ui.max_rect();
                let center = egui::pos2(
                    rect.min.x + g.center[0],
                    rect.min.y + g.center[1]);
                let inner = vaal_core::overlay::INVENTORY_SPOT_INNER;
                let outer = vaal_core::overlay::INVENTORY_SPOT_OUTER;
                let veil_alpha = (vaal_core::overlay::INVENTORY_VEIL_ALPHA
                    as u32 * fade as u32 / 255) as u8;
                let veil = egui::Color32::from_rgba_unmultiplied(
                    255, 255, 255, veil_alpha);
                let clear = egui::Color32::TRANSPARENT;
                let painter = ui.painter();
                // Veil outside the spotlight bounding square.
                let spot = egui::Rect::from_center_size(
                    center, egui::vec2(outer * 2.0, outer * 2.0));
                painter.rect_filled(egui::Rect::from_min_max(
                    rect.min, egui::pos2(rect.max.x, spot.min.y)),
                    0.0, veil);
                painter.rect_filled(egui::Rect::from_min_max(
                    egui::pos2(rect.min.x, spot.max.y), rect.max),
                    0.0, veil);
                painter.rect_filled(egui::Rect::from_min_max(
                    egui::pos2(rect.min.x, spot.min.y),
                    egui::pos2(spot.min.x, spot.max.y)), 0.0, veil);
                painter.rect_filled(egui::Rect::from_min_max(
                    egui::pos2(spot.max.x, spot.min.y),
                    egui::pos2(rect.max.x, spot.max.y)), 0.0, veil);
                // Circular spotlight mesh: alpha zero inside
                // the inner radius, smoothstep rings up to
                // the veil alpha at the outer radius, then
                // veil out to the bounding square. No
                // straight spotlight edge, no black box.
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(center, clear);
                let segments = 72u32;
                let rings = 12u32;
                for ring in 0..=rings {
                    let t = ring as f32 / rings as f32;
                    let smooth = t * t * (3.0 - 2.0 * t);
                    let radius = inner + (outer - inner) * t;
                    let alpha = (veil_alpha as f32 * smooth)
                        .round() as u8;
                    let color = egui::Color32::from_rgba_unmultiplied(
                        255, 255, 255, alpha);
                    for i in 0..segments {
                        let a = i as f32 / segments as f32
                            * std::f32::consts::TAU;
                        mesh.colored_vertex(egui::pos2(
                            center.x + radius * a.cos(),
                            center.y + radius * a.sin()), color);
                    }
                }
                for i in 0..segments {
                    let a = i as f32 / segments as f32
                        * std::f32::consts::TAU;
                    let (sin, cos) = a.sin_cos();
                    let t = outer / cos.abs().max(sin.abs());
                    mesh.colored_vertex(egui::pos2(
                        center.x + t * cos,
                        center.y + t * sin), veil);
                }
                let ring_base = |ring: u32| 1 + ring * segments;
                for i in 0..segments {
                    let j = (i + 1) % segments;
                    mesh.add_triangle(0, ring_base(0) + i,
                        ring_base(0) + j);
                    for ring in 0..rings {
                        let (a0, b0) = (ring_base(ring) + i,
                            ring_base(ring) + j);
                        let (a1, b1) = (ring_base(ring + 1) + i,
                            ring_base(ring + 1) + j);
                        mesh.add_triangle(a0, a1, b1);
                        mesh.add_triangle(a0, b1, b0);
                    }
                    let square = ring_base(rings + 1);
                    mesh.add_triangle(ring_base(rings) + i,
                        square + i, square + j);
                    mesh.add_triangle(ring_base(rings) + i,
                        square + j, ring_base(rings) + j);
                }
                painter.add(egui::Shape::mesh(mesh));
                let rgb = vaal_core::overlay::INVENTORY_DOT_RGB;
                painter.circle_filled(center,
                    vaal_core::overlay::INVENTORY_DOT_RADIUS,
                    egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
                        .gamma_multiply(fade as f32 / 255.0));
            });
        });
    }

    fn render_ready_toast(&mut self, ctx: &egui::Context) {
        if !self.toast.is_showing() { return; }
        let icon = self.icon.clone();
        let builder = egui::ViewportBuilder::default()
            .with_title("Vaal Value ready toast")
            .with_inner_size(TOAST_SIZE)
            .with_min_inner_size(TOAST_SIZE)
            .with_max_inner_size(TOAST_SIZE)
            .with_position(self.toast.position)
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_mouse_passthrough(true)
            .with_close_button(false)
            .with_minimize_button(false)
            .with_maximize_button(false);
        let toast_id = egui::ViewportId::from_hash_of("vaal-ready-toast");
        ctx.show_viewport_immediate(toast_id, builder, move |ctx, _class| {
            egui::CentralPanel::default().frame(egui::Frame::none()
                .fill(BG).inner_margin(egui::Margin::ZERO))
                .show(ctx, |ui| ready_toast_ui(ui, icon.as_ref()));
        });
        // Own HWND gets the background-only style too, so no
        // taskbar button or Alt-Tab entry can appear for it.
        #[cfg(windows)]
        apply_toast_window_style();
    }
}
/// Toast card content, drawn only inside the toast viewport.
fn ready_toast_ui(ui: &mut egui::Ui, icon: Option<&egui::TextureHandle>) {
    // EE2-style ready toast (Leonardo screenshot): logo,
    // name, one line, no focus steal, auto-hides to tray.
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    ui.set_min_size(ui.available_size());
    egui::Frame::none().fill(CARD)
        .inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            if let Some(icon) = icon {
                ui.image((icon.id(), egui::vec2(44.0, 44.0)));
                ui.add_space(14.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                ui.add(egui::Label::new(bold("Vaal Value", 17.0, TEXT)).wrap_mode(egui::TextWrapMode::Extend));
                ui.add_space(4.0);
                ui.add(egui::Label::new(txt("Is ready and running in background", 13.0, MUTED)).wrap_mode(egui::TextWrapMode::Extend));
            });
        });
    });
}
impl App {
    fn hotkey_self_test(&mut self, ui: &mut egui::Ui, wide: bool) {
        ui.label(txt("HOTKEY SELF TEST", 18.0, SETTINGS_TEXT));
        ui.add_space(16.0);
        let status = self.hotkey_status.lock()
            .unwrap_or_else(|e| e.into_inner()).clone();
        if status.hook_active {
            ui.label(txt("Keyboard hook: active", 15.0, SETTINGS_SUCCESS));
        } else {
            ui.label(txt(&format!("Keyboard hook: NOT active {}", status.hook_error),
                15.0, egui::Color32::from_rgb(240, 120, 110)));
        }
        ui.add_space(18.0);
        settings_panel(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let edited: Vec<(String, String)> =
                hotkeys::all_bindings(&self.settings).into_iter()
                    .map(|(b, a)| (b.label(), hotkey_action_label(&a)))
                    .collect();
            let active = active_binding_labels();
            let bindings = if active.is_empty() { edited.clone() } else { active };
            let count = bindings.len();
            for (i, (binding, action)) in bindings.into_iter().enumerate() {
                let width = ui.available_width();
                let (row, _) = ui.allocate_exact_size(
                    egui::vec2(width, 24.0), egui::Sense::hover());
                let (text_rect, status_rect) =
                    hotkey_status_rects(row.min, width);
                let text = format!("{binding} {action}");
                let mut child = ui.new_child(
                    egui::UiBuilder::new().max_rect(text_rect));
                truncated_label(&mut child, text_rect.width(),
                    text_rect.height(), &text, inter(15.0), SETTINGS_TEXT);
                let (mark, color) = if status.hook_active { ("READY", SETTINGS_SUCCESS) }
                    else { ("DEAD", egui::Color32::from_rgb(240, 120, 110)) };
                let galley = ui.painter().layout_no_wrap(
                    mark.into(), inter(12.0), color);
                paint_galley_centered_y(ui,
                    status_rect.max.x - galley.size().x,
                    status_rect.center().y, galley, color);
                if i + 1 < count {
                    ui.add_space(11.0);
                    let w = ui.available_width();
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(0x2b,0x37,0x48));
                    ui.add_space(11.0);
                }
            }
        });
        ui.add_space(20.0);
        {
            let edited: Vec<(String, String)> =
                hotkeys::all_bindings(&self.settings).into_iter()
                    .map(|(b, a)| (b.label(), hotkey_action_label(&a)))
                    .collect();
            let active = active_binding_labels();
            if !active.is_empty() && active != edited {
                settings_note(ui, "Bindings above are the active ones. A captured binding applies at once and saves on this PC.", 14.0);
                ui.add_space(6.0);
            }
        }
        #[cfg(windows)]
        {
            let (process, title, _pid) = foreground_snapshot();
            let _ = title;
            settings_note(ui, &format!("Foreground app: {} (diagnostic only, not an error)",
                process.as_deref().map(|p| p.rsplit(['\\','/']).next().unwrap_or(p)).unwrap_or("unknown")), 14.0);
            ui.add_space(6.0);
        }
        if status.last_event_unix > 0 {
            settings_note(ui, &format!("Last hotkey worked: {} {}s ago ({})",
                status.last_action,
                (now_unix() - status.last_event_unix).max(0),
                status.last_decision), 14.0);
        } else {
            settings_note(ui, "Last hotkey: none seen yet. Press Ctrl+D in game, then check here.", 14.0);
        }
        ui.add_space(6.0);
        settings_note(ui, "Diagnostic log is available from Open log folder.", 14.0);
        ui.add_space(22.0);
        if settings_button(ui, "Open log folder", Some("folder-open"), None, false, false).clicked() {
            open_log_folder();
        }
        let _ = wide;
    }
    fn process_hotkey_capture(&mut self, ui: &egui::Ui) -> bool {
        let Some(index) = self.hotkey_capture else { return false };
        set_hotkey_capture_active(true);
        let events = ui.ctx().input(|i| i.events.clone());
        for event in events {
            let egui::Event::Key { key, pressed: true, repeat: false,
                                   modifiers, .. } = event else { continue };
            if key == egui::Key::Escape {
                self.hotkey_capture = None;
                self.hotkey_capture_error.clear();
                set_hotkey_capture_active(false);
                log("hotkey capture cancelled with Esc");
                return false;
            }
            let key_name = format!("{key:?}");
            let Some(candidate) = hotkeys::binding_from_parts(
                modifiers.ctrl || modifiers.command,
                modifiers.alt, modifiers.shift, &key_name) else {
                self.hotkey_capture_error =
                    "Use Ctrl, Alt or Shift with a letter or Space. Function keys can stand alone.".into();
                continue;
            };
            let own = &HOTKEY_FIELDS[index].1;
            if let Some(conflict) =
                hotkeys::binding_conflict(&self.settings, own, &candidate) {
                self.hotkey_capture_error = format!(
                    "{} is already used by {}. Press another combination or Esc.",
                    candidate.label(), hotkey_action_label(&conflict));
                continue;
            }
            let label = candidate.label();
            set_hotkey_field_value(&mut self.settings, index, label.clone());
            self.hotkey_capture = None;
            self.hotkey_capture_error.clear();
            set_hotkey_capture_active(false);
            match self.settings.save() {
                Ok(()) => log(&format!(
                    "hotkey capture saved {}={label}", HOTKEY_FIELDS[index].0)),
                Err(e) => {
                    self.hotkey_capture_error =
                        "Binding applied, but saving it on this PC failed.".into();
                    log(&format!("hotkey capture save failed: {e}"));
                }
            }
            apply_hotkey_bindings(&self.settings);
            return true;
        }
        false
    }
    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        // Approved Settings design (Leonardo 2026-12-28):
        // 1280x920, sidebar 300, controls 56, no page scroll.
        // Smaller windows use the compact sidebar and main
        // scrolls alone. Palette and Lucide icons preserved.
        // Logic, persistence, auth, hotkeys and tray unchanged.
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let mut changed = false;
        let mut finish_welcome = false;
        let mut close_to_tray = false;
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, SETTINGS_BG);
        let wide = settings_wide(full.width(), full.height());
        let tall = wide && full.height() >= 880.0;
        let (sidebar_w, main_w, nav_h, bottom_top) =
            settings_geometry(full.width(), full.height());
        let side_pad = if wide { 24.0 } else { 20.0 };
        let nav_top = if wide { 124.0 } else { 100.0 };
        for (id, rect) in [
            ("settings-drag-sidebar", egui::Rect::from_min_size(full.min, egui::vec2(sidebar_w, full.height()))),
            ("settings-drag-header", egui::Rect::from_min_size(
                egui::pos2(full.min.x + sidebar_w, full.min.y),
                egui::vec2(main_w, 96.0))),
        ] {
            let drag = ui.interact(rect, egui::Id::new(id), egui::Sense::click_and_drag());
            if drag.drag_started() {
                #[cfg(windows)] start_cursor_drag_thread();
                #[cfg(not(windows))]
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }
        // Sidebar fixed column.
        let sidebar = egui::Rect::from_min_size(full.min, egui::vec2(sidebar_w, full.height()));
        ui.painter().rect_filled(sidebar, 0.0, SETTINGS_SIDEBAR);
        ui.painter().vline(sidebar.max.x - 0.5, sidebar.y_range(),
            egui::Stroke::new(1.0_f32, SETTINGS_BORDER));
        if let Some(tex) = &self.icon {
            let icon = if wide { 54.0 } else { 46.0 };
            let rect = egui::Rect::from_min_size(
                egui::pos2(full.min.x + if wide { 32.0 } else { 28.0 },
                    full.min.y + if wide { 30.0 } else { 26.0 }),
                egui::vec2(icon, icon));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| { image_fit(ui, icon, tex); });
        }
        let brand_x = full.min.x + if wide { 102.0 } else { 88.0 };
        let galley = ui.painter().layout_no_wrap("VAAL VALUE".into(), inter(if wide { 24.0 } else { 21.0 }),
            egui::Color32::from_rgb(0xf0,0xe6,0xcf));
        paint_galley_centered_y(ui, brand_x, full.min.y + if wide { 50.0 } else { 40.0 }, galley,
            egui::Color32::from_rgb(0xf0,0xe6,0xcf));
        let galley = ui.painter().layout_no_wrap(if wide { "PATH OF EXILE 2" } else { "SETTINGS" }.into(), inter(if wide { 12.0 } else { 13.0 }), SETTINGS_MUTED);
        paint_galley_centered_y(ui, brand_x, full.min.y + if wide { 74.0 } else { 62.0 }, galley, SETTINGS_MUTED);
        let mut picked_tab: Option<String> = None;
        let nav_rect = egui::Rect::from_min_size(
            egui::pos2(full.min.x + side_pad, full.min.y + nav_top),
            egui::vec2((sidebar_w - side_pad * 2.0).max(0.0), nav_h));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(nav_rect), |ui| {
            ui.set_width(nav_rect.width());
            ui.set_height(nav_rect.height());
            egui::ScrollArea::vertical().id_salt("settings-nav")
                .auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                ui.set_width(nav_rect.width());
                for (tab, label, icon) in [
                    ("General", "General", "settings"),
                    ("Price check", "Price Check", "scan-search"),
                    ("Hotkeys", "Hotkeys", "keyboard"),
                    ("Market", "Market", "store"),
                    ("Chat commands", "Chat Commands", "message-square"),
                    ("Updates", "Updates", "refresh"),
                    ("About", "About", "info")] {
                    let selected = self.settings_tab == tab;
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(nav_rect.width(), if wide { 54.0 } else { 46.0 }), egui::Sense::click());
                    let resp = pointer(resp);
                    if selected || resp.hovered() {
                        ui.painter().rect_filled(rect, 0.0, SETTINGS_SURFACE);
                    }
                    if selected {
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                            0.0, SETTINGS_PURPLE);
                    }
                    lucide_icon_at(ui, icon, egui::pos2(rect.min.x + if wide { 28.0 } else { 24.0 }, rect.center().y),
                        if wide { 20.0 } else { 18.0 }, if selected { SETTINGS_GOLD } else { SETTINGS_MUTED });
                    let color = if selected { SETTINGS_TEXT } else { SETTINGS_MUTED };
                    let galley = ui.painter().layout_no_wrap(label.to_uppercase(), inter(if wide { 16.0 } else { 15.0 }), color);
                    paint_galley_centered_y(ui, rect.min.x + if wide { 54.0 } else { 47.0 }, rect.center().y, galley, color);
                    if resp.clicked() { picked_tab = Some(tab.into()); }
                    ui.add_space(if wide { 8.0 } else { 6.0 });
                }
            });
        });
        if let Some(tab) = picked_tab {
            if tab != "Hotkeys" && self.hotkey_capture.take().is_some() {
                self.hotkey_capture_error.clear();
                set_hotkey_capture_active(false);
            }
            self.settings_tab = tab;
        }
        let bottom_rect = egui::Rect::from_min_size(
            egui::pos2(full.min.x + side_pad, full.min.y + bottom_top),
            egui::vec2((sidebar_w - side_pad * 2.0).max(0.0), if wide { 140.0 } else { 124.0 }));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bottom_rect), |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.set_width(bottom_rect.width());
            if settings_button(ui, "Open Log Folder", Some("folder-open"),
                Some(bottom_rect.width()), false, false).clicked() {
                open_log_folder();
            }
            ui.add_space(if wide { 10.0 } else { 9.0 });
            if settings_button(ui, "Quit Vaal Value", Some("log-out"),
                Some(bottom_rect.width()), false, false).clicked() {
                log("quit requested from settings sidebar");
                let _ = self.settings.save();
                std::process::exit(0);
            }
            ui.add_space(if wide { 10.0 } else { 9.0 });
            ui.label(txt(&format!("Version {VERSION}"), if wide { 13.0 } else { 12.0 }, SETTINGS_MUTED));
        });
        // Main column, vertical scroll only here.
        let main_rect = egui::Rect::from_min_size(
            egui::pos2(full.min.x + sidebar_w, full.min.y),
            egui::vec2(main_w, full.height()));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(main_rect), |ui| {
            ui.set_width(main_w);
            ui.set_height(full.height());
            egui::ScrollArea::vertical().id_salt("settings-main")
                .auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(
                    if wide { SETTINGS_MAIN_PAD_X } else { SETTINGS_COMPACT_PAD_X },
                    if wide { SETTINGS_MAIN_PAD_Y } else { SETTINGS_COMPACT_PAD_Y }))
                .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.set_min_width((main_w - if wide { SETTINGS_MAIN_PAD_X } else { SETTINGS_COMPACT_PAD_X } * 2.0).max(240.0));
            let welcome = !self.settings.first_run_done && self.settings_tab == "General";
            if welcome {
                ui.label(bold("WELCOME", if wide { 40.0 } else { 34.0 }, SETTINGS_GOLD));
                ui.add_space(10.0);
                settings_note(ui, "Set league and account once. Then hover an item in game and press Ctrl+D.", 15.0);
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let title = match self.settings_tab.as_str() {
                            "Price check" => "Price Check",
                            "Chat commands" => "Chat Commands",
                            other => other,
                        };
                        ui.label(bold(&title.to_uppercase(), if wide { 40.0 } else { 34.0 }, SETTINGS_GOLD));
                        ui.add_space(if wide { 12.0 } else { 10.0 });
                        let description = if wide { match self.settings_tab.as_str() {
                            "General" => "League, language and startup behavior.",
                            "Price check" => "How live listings become a suggested price.",
                            "Hotkeys" => "Bindings act only inside Path of Exile 2.",
                            "Market" => "Account session and league market data.",
                            "Chat commands" => "One key sends one chat text in game.",
                            "Updates" => "GitHub releases and one click install.",
                            _ => "Vaal Value for Path of Exile 2.",
                        } } else { "Changes save by themselves." };
                        settings_note(ui, description, if wide { 16.0 } else { 15.0 });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if settings_button(ui, "Close to Tray", Some("x"), None, false, false).clicked() {
                            close_to_tray = true;
                        }
                    });
                });
            }
            match self.settings_tab.as_str() {
                "General" => {
                    let mut leagues = lock_state(&self.state).leagues.clone();
                    if leagues.is_empty() { leagues = Arc::new(self.settings.leagues_cache.clone()); }
                    if leagues.is_empty() {
                        leagues = Arc::new(trade::FALLBACK_LEAGUES.iter().map(|l| l.to_string()).collect());
                    }
                    if !leagues.contains(&self.settings.league) {
                        Arc::make_mut(&mut leagues)
                            .insert(0, self.settings.league.clone());
                    }
                    if wide {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(28.0, 0.0);
                            let col_w = (ui.available_width() - 28.0) / 2.0;
                            ui.allocate_ui_with_layout(egui::vec2(col_w, if tall { 250.0 } else { 190.0 }),
                                egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.set_width(col_w);
                                settings_label(ui, "League");
                                if let Some(picked) = custom_dropdown(ui, "general-league",
                                        &self.settings.league.clone(), &leagues) {
                                    self.settings.league = picked; changed = true;
                                }
                                ui.add_space(12.0);
                                settings_note(ui, "Searches use this league. The list refreshes from official trade data.", 15.0);
                            });
                            ui.allocate_ui_with_layout(egui::vec2(col_w, if tall { 250.0 } else { 190.0 }),
                                egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.set_width(col_w);
                                settings_label(ui, "Language");
                                let _ = custom_dropdown(ui, "general-language", "English",
                                    &["English".to_string()]);
                                ui.add_space(12.0);
                                settings_note(ui, "Interface language. English is fully supported.", 15.0);
                            });
                        });
                    } else {
                        settings_label(ui, "League");
                        if let Some(picked) = custom_dropdown(ui, "general-league",
                                &self.settings.league.clone(), &leagues) {
                            self.settings.league = picked; changed = true;
                        }
                        settings_label(ui, "Language");
                        let _ = custom_dropdown(ui, "general-language", "English",
                            &["English".to_string()]);
                        ui.add_space(11.0);
                        settings_note(ui, "More languages appear only when UI and item parser both pass tests in that language.", 14.0);
                        ui.add_space(24.0);
                    }
                    settings_panel(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            ui.allocate_ui_with_layout(
                                egui::vec2((ui.available_width()-170.0).max(180.0), if wide { 76.0 } else { 52.0 }),
                                egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.label(txt("PATH OF EXILE ACCOUNT", 17.0, SETTINGS_TEXT));
                                ui.add_space(9.0);
                                if vaal_core::auth::has_session() {
                                    let who = if self.settings.poe_account.is_empty() {
                                        "Logged in".to_string()
                                    } else { format!("Logged in as {}", self.settings.poe_account) };
                                    ui.label(txt(&who, 16.0, SETTINGS_SUCCESS));
                                } else {
                                    ui.label(txt("Faster searches, account rate limit", 15.0, SETTINGS_MUTED));
                                }
                                if wide {
                                    ui.add_space(9.0);
                                    settings_note(ui, "Searches use your account rate limit. Session stays on this PC, encrypted.", 15.0);
                                }
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if vaal_core::auth::has_session() {
                                    if settings_button(ui, "Log Out", None, None, false, false).clicked() {
                                        vaal_core::auth::clear_session();
                                        self.settings.poe_account.clear();
                                        changed = true;
                                        self.login_status = "Logged out. Searches are anonymous again.".into();
                                    }
                                } else if self.login_rx.is_some() {
                                    ui.label(txt("Login window open...", 14.0, SETTINGS_MUTED));
                                } else if settings_button(ui, "Log in", None, None, false, false).clicked() {
                                    self.login_rx = Some(spawn_login_window());
                                    self.login_status = "Opening login window...".into();
                                }
                            });
                        });
                    });
                    if !self.login_status.is_empty() {
                        ui.add_space(14.0);
                        settings_note(ui, &self.login_status.clone(), 14.0);
                    }
                    ui.add_space(if tall { 58.0 } else if wide { 34.0 } else { 32.0 });
                    if welcome {
                        if primary_button(ui, "Start using Vaal Value").clicked() {
                            finish_welcome = true;
                        }
                    } else {
                        changed |= settings_check(ui, &mut self.settings.close_on_game_focus, "Close overlay when game gains focus");
                        ui.add_space(if tall { 34.0 } else { 22.0 });
                        let mut start = self.settings.start_with_windows;
                        if settings_check(ui, &mut start, "Start with Windows") {
                            match set_autostart(start) {
                                Ok(()) => { self.settings.start_with_windows = start; changed = true; }
                                Err(e) => { log(&format!("autostart failed: {e}")); lock_state(&self.state).status = "Start with Windows could not be changed.".into(); }
                            }
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(40.0);
                            settings_note(ui, "Off by default. When on, Vaal Value starts in the tray at Windows login.", 14.0);
                        });
                    }
                    if !wide { settings_rule(ui); }
                }
                "Price check" => {
                    ui.add_space(if tall { 72.0 } else { 42.0 });
                    changed |= settings_check(ui, &mut self.settings.instant_buyout_only, "Instant buyout listings only for the estimate");
                    ui.add_space(if tall { 58.0 } else { 38.0 });
                    settings_panel(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        ui.label(txt("EXACT FILTERS", 17.0, SETTINGS_TEXT));
                        ui.add_space(14.0);
                        settings_note(ui, "Exact resistances by type, never only the total. Unknown modifiers stay visible as New. Prices are always fresh, with no cached listing shown as current.", 16.0);
                    });
                    if wide {
                        ui.add_space(if tall { 40.0 } else { 24.0 });
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(20.0, 0.0);
                            let card_w = (ui.available_width() - 40.0) / 3.0;
                            for (label, value) in [("Search", "Live"), ("Status", "Instant buyout"), ("Matched cap", "10000+")] {
                                ui.allocate_ui_with_layout(egui::vec2(card_w, if tall { 132.0 } else { 96.0 }),
                                    egui::Layout::top_down(egui::Align::Min), |ui| {
                                    egui::Frame::none().fill(SETTINGS_SURFACE)
                                        .stroke(egui::Stroke::new(1.0_f32, SETTINGS_BORDER))
                                        .inner_margin(egui::Margin::same(22.0))
                                        .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                        ui.set_width(card_w - 44.0);
                                        ui.label(txt(&label.to_uppercase(), 13.0, SETTINGS_MUTED));
                                        ui.add_space(10.0);
                                        ui.label(txt(value, 22.0, SETTINGS_TEXT));
                                    });
                                });
                            }
                        });
                    } else { settings_rule(ui); }
                }
                "Hotkeys" => {
                    ui.add_space(if tall { 54.0 } else { 36.0 });
                    changed |= self.process_hotkey_capture(ui);
                    let fields = |app: &mut Self, ui: &mut egui::Ui| {
                        for (index, (label, _action)) in
                            HOTKEY_FIELDS.iter().enumerate() {
                            let field_w = if wide { 220.0 } else { 190.0 };
                            let label_w = 260.0f32.min(
                                (ui.available_width() - field_w - 18.0).max(140.0));
                            let (row, _) = ui.allocate_exact_size(
                                egui::vec2(label_w + 18.0 + field_w,
                                    SETTINGS_CONTROL_H), egui::Sense::hover());
                            let (label_rect, field_rect) =
                                hotkey_row_rects(row.min, label_w, field_w);
                            let galley = ui.painter().layout_no_wrap(
                                (*label).into(), inter(17.0), SETTINGS_TEXT);
                            paint_galley_centered_y(ui, label_rect.min.x,
                                label_rect.center().y, galley, SETTINGS_TEXT);
                            let capturing = app.hotkey_capture == Some(index);
                            let mut child = ui.new_child(
                                egui::UiBuilder::new().max_rect(field_rect));
                            child.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            let (rect, resp) = child.allocate_exact_size(
                                field_rect.size(), egui::Sense::click());
                            let resp = pointer(resp);
                            child.painter().rect_filled(rect, 0.0,
                                if capturing || resp.hovered() {
                                    egui::Color32::from_rgb(0x26,0x34,0x46)
                                } else { SETTINGS_INPUT });
                            child.painter().rect_stroke(rect, 0.0,
                                egui::Stroke::new(1.0_f32,
                                    if capturing { SETTINGS_GOLD }
                                    else { SETTINGS_BORDER }));
                            let shown = if capturing { "Press keys...".to_string() }
                                else { hotkey_field_value(&app.settings, index).to_string() };
                            let color = if capturing { SETTINGS_GOLD } else { SETTINGS_TEXT };
                            let galley = child.painter().layout_no_wrap(
                                shown, inter(16.0), color);
                            paint_galley_centered_y(&child,
                                rect.center().x - galley.size().x / 2.0,
                                rect.center().y, galley, color);
                            if resp.clicked() {
                                if capturing {
                                    app.hotkey_capture = None;
                                    set_hotkey_capture_active(false);
                                    log("hotkey capture cancelled by button");
                                } else {
                                    app.hotkey_capture = Some(index);
                                    app.hotkey_capture_error.clear();
                                    set_hotkey_capture_active(true);
                                    log(&format!(
                                        "hotkey capture started {}", label));
                                }
                                ui.ctx().request_repaint();
                            }
                            ui.add_space(if tall { 30.0 } else { 18.0 });
                        }
                        if !app.hotkey_capture_error.is_empty() {
                            ui.label(txt(&app.hotkey_capture_error.clone(),
                                14.0, egui::Color32::from_rgb(240, 190, 150)));
                            ui.add_space(10.0);
                        }
                        settings_note(ui, "Click a binding, then press the new combination. Esc cancels. It saves on this PC and applies at once. Hotkeys only act inside Path of Exile 2.", 14.0);
                    };
                    if wide {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(44.0, 0.0);
                            let left_w = 520.0;
                            let right_w = (ui.available_width() - left_w - 44.0).max(280.0);
                            ui.allocate_ui_with_layout(egui::vec2(left_w, if tall { 660.0 } else { 470.0 }),
                                egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.set_width(left_w);
                                fields(self, ui);
                            });
                            ui.allocate_ui_with_layout(egui::vec2(right_w, if tall { 660.0 } else { 470.0 }),
                                egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.set_width(right_w);
                                self.hotkey_self_test(ui, true);
                            });
                        });
                    } else {
                        fields(self, ui);
                        settings_rule(ui);
                        ui.add_space(34.0);
                        self.hotkey_self_test(ui, false);
                    }
                }
                "Market" => {
                    ui.add_space(if tall { 64.0 } else if wide { 42.0 } else { 38.0 });
                    settings_panel(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            ui.allocate_ui_with_layout(
                                egui::vec2((ui.available_width()-170.0).max(220.0), if wide { 96.0 } else { 86.0 }),
                                egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.label(txt("PATH OF EXILE ACCOUNT", 17.0, SETTINGS_TEXT));
                                ui.add_space(8.0);
                                if vaal_core::auth::has_session() {
                                    let who = if self.settings.poe_account.is_empty() {
                                        "Logged in".to_string()
                                    } else { format!("Logged in as {}", self.settings.poe_account) };
                                    ui.label(txt(&who, 15.0, SETTINGS_SUCCESS));
                                    ui.add_space(10.0);
                                    settings_note(ui, "Searches use your account rate limit, not the anonymous IP limit. Session stays on this PC, encrypted.", 14.0);
                                } else {
                                    settings_note(ui, "Not logged in. Anonymous searches hit the stricter IP rate limit.", 14.0);
                                }
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if vaal_core::auth::has_session() {
                                    if settings_button(ui, "Log Out", None, None, false, false).clicked() {
                                        vaal_core::auth::clear_session();
                                        self.settings.poe_account.clear();
                                        changed = true;
                                        self.login_status = "Logged out. Searches are anonymous again.".into();
                                    }
                                } else if self.login_rx.is_some() {
                                    ui.label(txt("Login window open...", 14.0, SETTINGS_MUTED));
                                } else if settings_button(ui, "Log in", None, None, false, false).clicked() {
                                    self.login_rx = Some(spawn_login_window());
                                    self.login_status = "Opening login window...".into();
                                }
                            });
                        });
                        if !vaal_core::auth::has_session() {
                            ui.add_space(18.0);
                            if self.login_rx.is_some() {
                                settings_note(ui, "Login window open. If you are already logged in there it captures by itself, no relogin needed. Steam button works too.", 14.0);
                                ui.add_space(14.0);
                            }
                            if self.login_paste.len() > 1024 {
                                self.login_paste = self.login_paste.chars().take(1024).collect();
                            }
                            settings_note(ui, "Window did not open? Log in in your browser, then paste the POESESSID cookie value from pathofexile.com here. It stays on this PC, encrypted, never logged.", 14.0);
                            ui.add_space(16.0);
                            if settings_button(ui, "Open login in browser", None, None, false, false).clicked() {
                                log("poe login fallback: opening official login in default browser");
                                open_url("https://www.pathofexile.com/login");
                                self.login_status = "Browser login opened. After logging in, paste POESESSID below.".into();
                            }
                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(14.0, 0.0);
                                let field_w = (ui.available_width() - 224.0).max(180.0);
                                settings_text_edit(ui, &mut self.login_paste, field_w, "POESESSID", false, true);
                                if settings_button(ui, "Use pasted session", None, None, false, false).clicked()
                                    && self.login_rx.is_none() {
                                    let sess = self.login_paste.trim()
                                        .trim_start_matches("POESESSID=").trim().to_string();
                                    self.login_paste.clear();
                                    let (tx, rx) = sync_channel(1);
                                    self.login_rx = Some(rx);
                                    self.login_status = "Verifying session...".into();
                                    std::thread::spawn(move || {
                                        match vaal_core::auth::verify_session(&sess) {
                                            Some(account) => { let _ = tx.send(Ok((sess, account))); }
                                            None => { let _ = tx.send(Err("Session not accepted. Log in first, then copy the current POESESSID value.".into())); }
                                        }
                                    });
                                }
                            });
                        }
                    });
                    if !self.login_status.is_empty() {
                        ui.add_space(14.0);
                        settings_note(ui, &self.login_status.clone(), 14.0);
                    }
                    settings_label(ui, "League");
                    let mut leagues = lock_state(&self.state).leagues.clone();
                    if leagues.is_empty() { leagues = Arc::new(self.settings.leagues_cache.clone()); }
                    if leagues.is_empty() {
                        leagues = Arc::new(trade::FALLBACK_LEAGUES.iter().map(|l| l.to_string()).collect());
                    }
                    if !leagues.contains(&self.settings.league) {
                        Arc::make_mut(&mut leagues)
                            .insert(0, self.settings.league.clone());
                    }
                    if let Some(picked) = custom_dropdown(ui, "market-league",
                            &self.settings.league.clone(), &leagues) {
                        self.settings.league = picked; changed = true;
                    }
                    ui.add_space(if tall { 34.0 } else { 20.0 });
                    if settings_button(ui, "Refresh league list", Some("refresh"), None, false, false).clicked() {
                        let state = self.state.clone();
                        let cached = self.settings.leagues_cache.clone();
                        std::thread::spawn(move || {
                            let (leagues, _live) = trade::leagues_with_fallback(&cached);
                            lock_state(&state).leagues = Arc::new(leagues);
                        });
                    }
                    ui.add_space(if tall { 36.0 } else { 22.0 });
                    settings_note(ui, "New leagues appear here by themselves from the official trade data. Divine rate caches about 31 minutes.", 14.0);
                    if !wide { settings_rule(ui); }
                }
                "Chat commands" => {
                    ui.add_space(if tall { 54.0 } else if wide { 26.0 } else { 34.0 });
                    settings_note(ui, "Key sends the chat text in game. Nothing sends without your key press. New keys apply at once and save on this PC.", if wide { 16.0 } else { 14.0 });
                    ui.add_space(if tall { 48.0 } else if wide { 30.0 } else { 34.0 });
                    let mut remove: Option<usize> = None;
                    for (i, (key, text)) in self.settings.chat_commands.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(16.0, 0.0);
                            changed |= settings_text_edit(ui, key, if wide { 140.0 } else { 110.0 }, "F5", true, false).changed();
                            let text_w = (ui.available_width() - 160.0).max(180.0);
                            changed |= settings_text_edit(ui, text, text_w, "/hideout", false, false).changed();
                            if settings_button(ui, "Remove", Some("trash"), None, false, true).clicked() {
                                remove = Some(i);
                            }
                        });
                        ui.add_space(16.0);
                    }
                    if let Some(i) = remove { self.settings.chat_commands.remove(i); changed = true; }
                    ui.add_space(8.0);
                    if self.settings.chat_commands.len() < 32
                        && settings_button(ui, "Add chat command", Some("plus"), None, false, false).clicked() {
                        self.settings.chat_commands.push((String::new(), String::new()));
                        changed = true;
                    }
                    if !wide { settings_rule(ui); }
                }
                "Updates" => {
                    settings_label(ui, "GitHub repo");
                    let repo_w = ui.available_width();
                    changed |= settings_text_edit(ui, &mut self.settings.github_repo, repo_w, "", false, false).changed();
                    ui.add_space(if tall { 52.0 } else if wide { 34.0 } else { 32.0 });
                    changed |= settings_check(ui, &mut self.settings.check_updates_on_open, "Check for updates on open");
                    ui.add_space(if tall { 40.0 } else { 24.0 });
                    settings_note(ui, "When a new version is on GitHub, Update now downloads it, installs it in place and restarts Vaal Value by itself. Your league, hotkeys and login stay saved.", 14.0);
                    ui.add_space(if tall { 38.0 } else { 22.0 });
                    settings_panel(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        settings_note(ui, &format!("Installed version: v{VERSION}"), 14.0);
                        if let Some(release) = self.update_release.clone() {
                            ui.add_space(14.0);
                            ui.label(bold("UPDATE AVAILABLE", 22.0, SETTINGS_GOLD));
                            ui.add_space(10.0);
                            ui.label(txt(&format!("Version {} is ready. Your settings stay.", release.version), 16.0, SETTINGS_TEXT));
                            let notes: String = release.changelog.lines()
                                .filter(|l| !l.trim().is_empty()).take(6)
                                .collect::<Vec<_>>().join("\n");
                            if !notes.is_empty() {
                                ui.add_space(12.0);
                                settings_note(ui, &notes, 14.0);
                            }
                            if self.update_rx.is_some() {
                                ui.add_space(20.0);
                                if let Some((done, total)) = self.update_progress {
                                    if total > 0 {
                                        clean_progress(ui, done, total);
                                    } else {
                                        ui.label(txt(&self.update_status, 16.0, SETTINGS_TEXT));
                                    }
                                } else {
                                    ui.label(txt(&self.update_status, 16.0, SETTINGS_TEXT));
                                }
                            } else {
                                ui.add_space(22.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
                                    if release.can_auto_update() {
                                        if settings_button(ui, "Update now", Some("download"), None, true, false).clicked() {
                                            self.start_update(&release);
                                        }
                                    } else if settings_button(ui, "Open release page", None, None, false, false).clicked() {
                                        open_url(&release.url);
                                    }
                                    if settings_button(ui, "Check now", Some("refresh"), None, false, false).clicked()
                                        && !self.update_checking {
                                        self.check_update_now();
                                    }
                                });
                                if !release.can_auto_update() {
                                    ui.add_space(14.0);
                                    settings_note(ui, "This release has no installer asset, so it cannot install itself.", 14.0);
                                }
                            }
                        } else if self.update_status.starts_with("Installing update") {
                            ui.add_space(20.0);
                            clean_progress_state(ui, 1, 1, true);
                        } else {
                            ui.add_space(12.0);
                            if self.update_checking {
                                settings_note(ui, "Checking GitHub for updates...", 16.0);
                            } else if self.update_status == "You are on the latest version GitHub shows." {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(10.0, 0.0);
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                                    lucide_icon_at(ui, "circle-check", rect.center(), 18.0, SETTINGS_SUCCESS);
                                    ui.label(txt(&self.update_status, 16.0, SETTINGS_SUCCESS));
                                });
                            } else if self.update_status.is_empty() {
                                settings_note(ui, "Press Check now to look for a new version on GitHub.", 16.0);
                            } else {
                                ui.label(txt(&self.update_status, 16.0,
                                    egui::Color32::from_rgb(240, 190, 150)));
                            }
                            ui.add_space(22.0);
                            if settings_button(ui,
                                if self.update_checking { "Checking..." } else { "Check now" },
                                Some("refresh"), None, false, false).clicked()
                                && !self.update_checking {
                                self.check_update_now();
                            }
                        }
                    });
                }
                _ => {
                    ui.add_space(if tall { 170.0 } else if wide { 70.0 } else { 38.0 });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(if wide { 42.0 } else { 24.0 }, 0.0);
                        if let Some(tex) = &self.icon { image_fit(ui, if wide { 120.0 } else { 92.0 }, tex); }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            ui.set_max_width(if wide { 620.0 } else { 520.0 });
                            ui.add_space(if wide { 6.0 } else { 14.0 });
                            ui.label(txt("VAAL VALUE", if wide { 42.0 } else { 28.0 },
                                egui::Color32::from_rgb(0xf0,0xe6,0xcf)));
                            ui.add_space(12.0);
                            ui.label(txt(&format!("Version {VERSION}"), if wide { 18.0 } else { 16.0 }, SETTINGS_GOLD));
                            ui.add_space(if wide { 24.0 } else { 18.0 });
                            ui.label(txt(if wide {
                                "Fast live price checks beside the item, exact filters, clean suggested price and Expedition pillar scan. Tray resident, hotkeys only inside Path of Exile 2."
                            } else {
                                "Rust native price check for Path of Exile 2. Icon: Vaal Cultivation Orb."
                            }, if wide { 17.0 } else { 16.0 }, SETTINGS_MUTED));
                            ui.add_space(if wide { 30.0 } else { 24.0 });
                            if settings_button(ui, "Report a bug", Some("bug"), None, false, false).clicked() {
                                let url = update::report_bug_url(&self.settings.github_repo);
                                if !url.is_empty() { open_url(&url); }
                            }
                        });
                    });
                    if !wide { settings_rule(ui); }
                }
            }
            });
            });
        });
        if changed {
            // Live shared copy updates now, disk save waits
            // for the edit to settle instead of writing
            // settings.json every changed frame.
            *self.settings_shared.lock().unwrap_or_else(|e| e.into_inner())
                = self.settings.clone();
            let edited: Vec<(String, String)> =
                hotkeys::all_bindings(&self.settings).into_iter()
                    .map(|(b, a)| (b.label(), hotkey_action_label(&a)))
                    .collect();
            if active_binding_labels() != edited {
                apply_hotkey_bindings(&self.settings);
            }
            self.settings_save.mark(now_ms());
            ui.ctx().request_repaint_after(
                std::time::Duration::from_millis(650));
        }
        if self.settings_save.take_ready(now_ms()) {
            let _ = self.settings.save();
        }
        if close_to_tray {
            self.hotkey_capture = None;
            self.hotkey_capture_error.clear();
            set_hotkey_capture_active(false);
            self.settings_save.clear();
            let _ = self.settings.save();
            *self.settings_shared.lock().unwrap_or_else(|e| e.into_inner())
                = self.settings.clone();
            self.show_settings = false;
            self.overlay.settings_open = false;
            SETTINGS_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
            let ctx = ui.ctx().clone();
            self.hide_overlay_reason(&ctx, "settings close to tray");
        }
        if finish_welcome {
            if !self.settings.first_run_done {
                self.settings.first_run_done = true;
                let _ = self.settings.save();
                *self.settings_shared.lock().unwrap_or_else(|e| e.into_inner())
                    = self.settings.clone();
                log("welcome finished, first run done");
            }
            let ctx = ui.ctx().clone();
            self.close_settings(&ctx, "settings back");
        }
    }
}
/// Design color from vaal_core::design constants.
fn col(rgb: d::Rgb) -> egui::Color32 { egui::Color32::from_rgb(rgb.0, rgb.1, rgb.2) }
fn inter(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(d::FONT_FAMILY.into()))
}
fn inter_bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(d::FONT_BOLD.into()))
}
fn inter_xbold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(d::FONT_XBOLD.into()))
}
/// Inter Medium 500, scoped only to the parenthetical
/// conversion and its contents (Leonardo option B).
fn conversion_font(size: f32) -> egui::FontId {
    egui::FontId::new(size,
        egui::FontFamily::Name(d::FONT_CONVERSION.into()))
}
/// Alegreya SC Regular (400, extra weight reverted) with
/// explicit line height and letter spacing so small caps read
/// without cramping (Leonardo Dark Route screenshot).
fn txt(text: &str, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text).font(inter(size)).color(color)
        .line_height(Some(size * d::LINE_HEIGHT_NORMAL))
        .extra_letter_spacing(size * d::LETTER_SPACING_EM)
}
/// Bold role, Alegreya SC Bold (700).
fn bold(text: &str, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text).font(inter_bold(size)).color(color)
        .line_height(Some(size * d::LINE_HEIGHT_NORMAL))
        .extra_letter_spacing(size * d::LETTER_SPACING_EM)
}
/// Extra-bold role, Alegreya SC ExtraBold (800).
fn xbold(text: &str, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text).font(inter_xbold(size)).color(color)
        .line_height(Some(size * d::LINE_HEIGHT_NORMAL))
        .extra_letter_spacing(size * d::LETTER_SPACING_EM)
}
/// Cinzel SemiBold numeral font, explicit family.
fn numbers_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(d::FONT_NUMBERS.into()))
}
/// Optical center shift for Cinzel digits beside Alegreya SC
/// letters (Leonardo 2026-12-26: mod text and its numbers, and
/// the tier T and digit, did not read centered on each other).
/// Baseline alignment leaves the taller Cinzel digit sitting
/// high: measured in the real egui layout, digit glyph centers
/// landed 1.5 to 3px above the letter centers at overlay
/// sizes. The shift is applied through line_height plus
/// valign Center in the mixed jobs below, which moves only
/// the digit sections down by this much.
fn number_center_shift(letter_size: f32, number_size: f32) -> f32 {
    (0.75 * letter_size - 0.60 * number_size).max(0.0)
}
/// Mixed text with Cinzel numbers: listing age digits read
/// as the old style to Leonardo (2026-12-26), so numeric
/// runs get their own explicit Cinzel section instead of
/// relying on fallback inside a mixed RichText. Covers
/// age, tier, sockets, matched and quick view labels.
fn mixed_number_job(text: &str, letter_font: egui::FontId,
                    color: egui::Color32, letter_spacing: f32)
                    -> egui::text::LayoutJob {
    let size = letter_font.size;
    mixed_number_job_sized(text, letter_font, color,
        letter_spacing, size)
}
/// Same split, digits at their own size: listing age digits
/// read big beside the letters at the full label size, so
/// they sit a step smaller in Cinzel SemiBold (Leonardo
/// 2026-12-26).
fn mixed_number_job_sized(text: &str, letter_font: egui::FontId,
                    color: egui::Color32, letter_spacing: f32,
                    number_size: f32)
                    -> egui::text::LayoutJob {
    mixed_number_job_shifted(text, letter_font, color,
        letter_spacing, number_size, 0.0)
}
/// Tier chip label jobs, T and digit separate (Leonardo
/// 2026-12-26: in the padding options image only T1 read
/// aligned, the 3 in T3 hung below the T). Cinzel 3 and 5
/// descend below the baseline, so in one galley their glyph
/// center lands half a pixel under the T center and egui
/// baseline rounding cannot move half a pixel. Painting
/// each glyph centered on its own mesh bounds aligns every
/// tier, 1 to 5, exactly. The digit runs half a point
/// larger so its glyph height matches the T.
fn tier_text_jobs(tier: u8, size: f32, color: egui::Color32,
                  letter_spacing: f32)
                  -> (egui::text::LayoutJob, egui::text::LayoutJob) {
    (mixed_number_job_shifted("T", inter_bold(size), color,
        letter_spacing, size, 0.0),
     mixed_number_job_shifted(&tier.to_string(), inter_bold(size),
        color, letter_spacing, size + 0.5, -0.5))
}
fn tier_galleys(ui: &egui::Ui, tier: u8, size: f32,
                color: egui::Color32, letter_spacing: f32)
                -> (std::sync::Arc<egui::Galley>,
                    std::sync::Arc<egui::Galley>, f32) {
    let (letter_job, digit_job) =
        tier_text_jobs(tier, size, color, letter_spacing);
    let letter = ui.fonts(|f| f.layout_job(letter_job));
    let digit = ui.fonts(|f| f.layout_job(digit_job));
    let width = letter.size().x + letter_spacing + digit.size().x;
    (letter, digit, width)
}
fn paint_tier_galleys(ui: &egui::Ui, left: f32, center_y: f32,
                      letter: std::sync::Arc<egui::Galley>,
                      digit: std::sync::Arc<egui::Galley>,
                      letter_spacing: f32, color: egui::Color32) {
    let letter_w = letter.size().x;
    paint_galley_centered_y(ui, left, center_y, letter, color);
    paint_galley_centered_y(ui, left + letter_w + letter_spacing,
        center_y, digit, color);
}
fn mixed_number_job_shifted(text: &str, letter_font: egui::FontId,
                    color: egui::Color32, letter_spacing: f32,
                    number_size: f32, shift_adjust: f32)
                    -> egui::text::LayoutJob {
    let size = letter_font.size;
    let chars: Vec<char> = text.chars().collect();
    let mut job = egui::text::LayoutJob::default();
    let mut i = 0;
    while i < chars.len() {
        let sign = (chars[i] == '+' || chars[i] == '-')
            && chars.get(i + 1).map(|c| c.is_ascii_digit()).unwrap_or(false);
        if chars[i].is_ascii_digit() || sign {
            let start = i;
            if sign { i += 1; }
            while i < chars.len()
                && (chars[i].is_ascii_digit() || chars[i] == '.'
                    || chars[i] == ',') { i += 1; }
            if i < chars.len() && chars[i] == '%' { i += 1; }
            let value: String = chars[start..i].iter().collect();
            job.append(&value, 0.0, egui::TextFormat {
                font_id: numbers_font(number_size), color,
                line_height: Some(size * d::LINE_HEIGHT_NORMAL
                    - 2.0 * (number_center_shift(size, number_size)
                        + shift_adjust)),
                valign: egui::Align::Center,
                extra_letter_spacing: letter_spacing,
                ..Default::default() });
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_ascii_digit()
                && !((chars[i] == '+' || chars[i] == '-')
                    && chars.get(i + 1)
                        .map(|c| c.is_ascii_digit()).unwrap_or(false)) {
                i += 1;
            }
            let rest: String = chars[start..i].iter().collect();
            job.append(&rest, 0.0, egui::TextFormat {
                font_id: letter_font.clone(), color,
                line_height: Some(size * d::LINE_HEIGHT_NORMAL),
                valign: egui::Align::Center,
                extra_letter_spacing: letter_spacing,
                ..Default::default() });
        }
    }
    job
}
/// Header meta line as styled segments on one centered
/// baseline (approved mockup 2026-12-30, Brood Song):
/// regular segments muted, separators dimmer, Item Level
/// label white bold and its number gold one point larger.
/// Digit runs inside regular segments get the Cinzel
/// section with the same center shift as the mixed jobs,
/// so no number hangs below the letters.
fn header_meta_job(line: &str, size: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let spacing = size * d::LETTER_SPACING_EM;
    let mut push = |job: &mut egui::text::LayoutJob, text: &str,
                    font: egui::FontId, color: egui::Color32,
                    number_size: Option<f32>| {
        let line_height = match number_size {
            Some(ns) => size * d::LINE_HEIGHT_NORMAL
                - 2.0 * number_center_shift(size, ns),
            None => size * d::LINE_HEIGHT_NORMAL,
        };
        job.append(text, 0.0, egui::TextFormat {
            font_id: font, color,
            line_height: Some(line_height),
            valign: egui::Align::Center,
            extra_letter_spacing: spacing,
            ..Default::default() });
    };
    for seg in d::header_meta_segments(line) {
        match seg {
            d::MetaSegment::Sep => push(&mut job, " \u{b7} ",
                inter(size), col(d::META_SEP_COLOR), None),
            d::MetaSegment::ItemLevelLabel => push(&mut job,
                "Item Level ", inter_bold(size),
                col(d::ITEM_LEVEL_LABEL_COLOR), None),
            d::MetaSegment::ItemLevelNumber(num) => {
                let ns = size + d::ITEM_LEVEL_NUMBER_BUMP;
                push(&mut job, &num, numbers_font(ns),
                    col(d::ITEM_LEVEL_NUMBER_COLOR), Some(ns));
            }
            d::MetaSegment::Text(text) => {
                // Split digit runs so Quality +20% aligns
                // on the same baseline as the letters.
                let chars: Vec<char> = text.chars().collect();
                let mut i = 0;
                while i < chars.len() {
                    let sign = (chars[i] == '+' || chars[i] == '-')
                        && chars.get(i + 1)
                            .map(|c| c.is_ascii_digit()).unwrap_or(false);
                    if chars[i].is_ascii_digit() || sign {
                        let start = i;
                        if sign { i += 1; }
                        while i < chars.len()
                            && (chars[i].is_ascii_digit()
                                || chars[i] == '.' || chars[i] == ',') {
                            i += 1;
                        }
                        if i < chars.len() && chars[i] == '%' { i += 1; }
                        let value: String =
                            chars[start..i].iter().collect();
                        push(&mut job, &value, numbers_font(size),
                            col(d::ITEM_SUB_COLOR), Some(size));
                    } else {
                        let start = i;
                        while i < chars.len()
                            && !chars[i].is_ascii_digit()
                            && !((chars[i] == '+' || chars[i] == '-')
                                && chars.get(i + 1)
                                    .map(|c| c.is_ascii_digit())
                                    .unwrap_or(false)) {
                            i += 1;
                        }
                        let rest: String =
                            chars[start..i].iter().collect();
                        push(&mut job, &rest, inter(size),
                            col(d::ITEM_SUB_COLOR), None);
                    }
                }
            }
        }
    }
    job
}
/// Uppercase label with CSS letter-spacing .11em, exact.
fn small_caps(text: &str, size: f32, color: egui::Color32,
              letter_spacing_em: f32, is_bold: bool) -> egui::RichText {
    let base = if is_bold { bold(&text.to_uppercase(), size, color) }
               else { txt(&text.to_uppercase(), size, color) };
    base.extra_letter_spacing(size * letter_spacing_em)
}
/// Fixed grid cell: exact width and height, spacing zero inside.
fn cell<R>(ui: &mut egui::Ui, width: f32, height: f32,
           layout: egui::Layout, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    // Reserve the exact grid rect first: allocate_ui_with_layout
    // advances only by content size, so short content would
    // collapse the column and shift every later column.
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    add(&mut child)
}

/// One-line label that truncates with an ellipsis inside an
/// exact width. egui Label::truncate can still wrap when the
/// parent frame grows (quick view at 560: long item/rune names
/// broke to a second line and shifted the card, Leonardo).
/// This allocates the exact rect and paints a clipped galley,
/// so a long name can never change the row height.
fn truncated_label(ui: &mut egui::Ui, width: f32, height: f32,
                   text: &str, font: egui::FontId, color: egui::Color32) {
    let width = width.max(20.0);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, height), egui::Sense::hover());
    let full = ui.fonts(|f| f.layout_job(mixed_number_job(
        text, font.clone(), color, 0.0)));
    let shown = if full.size().x <= width { text.to_string() } else {
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let cand: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
            if ui.fonts(|f| f.layout_job(mixed_number_job(
                &cand, font.clone(), color, 0.0))).size().x <= width {
                lo = mid;
            } else { hi = mid - 1; }
        }
        chars[..lo].iter().collect::<String>() + "\u{2026}"
    };
    let galley = ui.fonts(|f| f.layout_job(mod_line_job_sized(
        &shown, color, color, d::COMPARE_MOD_SIZE)));
    let pos = egui::pos2(rect.left(),
        rect.center().y - galley.size().y / 2.0);
    ui.painter().with_clip_rect(rect).galley(pos, galley, color);
}

/// Full width band with exact padding and optional border-top.
/// Returns the band rect. Spacing zero inside, always.
fn band<R>(ui: &mut egui::Ui, fill: egui::Color32, padding_x: f32,
           padding_y: f32, border_top: Option<egui::Color32>,
           add: impl FnOnce(&mut egui::Ui) -> R) -> egui::Rect {
    let response = egui::Frame::none().fill(fill)
        .inner_margin(egui::Margin::symmetric(padding_x, padding_y))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            add(ui)
        }).response;
    if let Some(color) = border_top {
        ui.painter().hline(response.rect.x_range(), response.rect.top() + 0.5,
            egui::Stroke::new(1.0_f32, color));
    }
    response.rect
}
/// .trade-link: border #50525e, bg #373943, padding 5/9, 11px 700.

/// Socket quantity typing: one digit 0..=3, empty is Any.
/// Typing a digit over the old number replaces it whichever
/// side of the cursor it lands on (appending then truncating
/// kept the old digit, Leonardo: typing behaved strangely).
/// Non-digits never dirty the filter, values clamp to 3 in
/// the display itself, never 9 shown while searching 3.
/// Gem Level box: digits only, 1 to 40, blank is Any.
/// Typing over a selected level replaces it, same as the
/// socket box; an out of range level clamps to 40.
fn normalize_gem_level_input(raw: &str, before: &str) -> String {
    if raw.is_empty() { return String::new(); }
    if !raw.chars().all(|c| c.is_ascii_digit()) {
        return before.to_string();
    }
    let digits = raw.trim_start_matches('0');
    if digits.is_empty() { return String::new(); }
    match digits.parse::<u32>() {
        Ok(n) if n > 40 => "40".into(),
        Ok(_) => digits.to_string(),
        Err(_) => before.to_string(),
    }
}
fn normalize_socket_input(raw: &str, before: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return if raw.is_empty() { String::new() } else { before.to_string() };
    }
    let digit = if digits.len() == 1 {
        digits.chars().next().unwrap()
    } else if digits.starts_with(before) && !before.is_empty() {
        digits.chars().last().unwrap()
    } else if digits.ends_with(before) && !before.is_empty() {
        digits.chars().next().unwrap()
    } else {
        digits.chars().last().unwrap()
    };
    digit.to_digit(10).unwrap().min(3).to_string()
}
fn trade_link_width(text: &str) -> f32 {
    text.chars().count() as f32 * 6.1 + d::TRADE_LINK_PADDING_X * 2.0
        + if text == "Trade" { 16.0 } else { 0.0 }
}
fn trade_link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let width = trade_link_width(text);
    let height = d::TRADE_LINK_FONT_SIZE * d::LINE_HEIGHT_NORMAL
        + d::TRADE_LINK_PADDING_Y * 2.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click()); let resp = pointer(resp);
    ui.painter().rect_filled(rect, d::BUTTON_RADIUS, col(d::TRADE_LINK_BG));
    ui.painter().rect_stroke(rect, d::BUTTON_RADIUS,
        egui::Stroke::new(1.0_f32, col(d::TRADE_LINK_BORDER)));
    if text == "Trade" {
        // Lucide ArrowUpRight: M7 17 17 7, M8 7h9v9.
        let c = egui::pos2(rect.left() + 12.0, rect.center().y);
        let stroke = egui::Stroke::new(1.8_f32, col(d::TRADE_LINK_COLOR));
        ui.painter().line_segment([egui::pos2(c.x-4.0,c.y+4.0), egui::pos2(c.x+4.0,c.y-4.0)], stroke);
        ui.painter().line_segment([egui::pos2(c.x-1.0,c.y-4.0), egui::pos2(c.x+4.0,c.y-4.0)], stroke);
        ui.painter().line_segment([egui::pos2(c.x+4.0,c.y-4.0), egui::pos2(c.x+4.0,c.y+1.0)], stroke);
        ui.painter().text(egui::pos2(rect.center().x + 8.0, rect.center().y), egui::Align2::CENTER_CENTER, text,
            inter_bold(d::TRADE_LINK_FONT_SIZE), col(d::TRADE_LINK_COLOR));
    } else {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text,
            inter_bold(d::TRADE_LINK_FONT_SIZE), col(d::TRADE_LINK_COLOR));
    }
    resp
}
/// Search button during the hover dwell: functionally
/// disabled, with hover sense only so leaving cancels and a
/// click cannot bypass the wait. Paint stays identical to
/// the enabled button. The old dimmed disabled paint showed
/// for the one or two frames inside the 20ms dwell, then
/// the button hid when checking started, which read as a
/// flicker before disappearing (Leonardo 2026-12-28).
fn trade_link_enabled(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    if enabled { return trade_link(ui, text); }
    let width = trade_link_width(text);
    let height = d::TRADE_LINK_FONT_SIZE * d::LINE_HEIGHT_NORMAL
        + d::TRADE_LINK_PADDING_Y * 2.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    // Search dwell disables the button while hovered; the
    // pointer cursor must stay during that disabled hover
    // (Leonardo 2026-12-25).
    let resp = pointer(resp);
    ui.painter().rect_filled(rect, d::BUTTON_RADIUS, col(d::TRADE_LINK_BG));
    ui.painter().rect_stroke(rect, d::BUTTON_RADIUS,
        egui::Stroke::new(1.0_f32, col(d::TRADE_LINK_BORDER)));
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text,
        inter_bold(d::TRADE_LINK_FONT_SIZE), col(d::TRADE_LINK_COLOR));
    resp
}
/// .chip: bg #17181d, radius 4, padding 4/8, 11px, value white bold.
fn chip_width(ui: &egui::Ui, label: Option<&str>, value: &str, color: egui::Color32) -> f32 {
    ui.painter().layout(format!("{}{}", label.unwrap_or(""), value),
        inter(d::CHIP_FONT_SIZE), color, f32::INFINITY).size().x
        + d::CHIP_PADDING_X * 2.0 + 4.0
}
fn chip(ui: &mut egui::Ui, label: Option<&str>, value: &str, color: egui::Color32) {
    // Rarity chip wears its own rarity color, never purple
    // (Leonardo 2026-12-26): Rare yellow, Unique orange-red,
    // Magic blue, Normal gray, same color as the item name,
    // passed in as `color`. Purple is selection only. The
    // color sits on the border around the whole chip only,
    // no thick underline along the bottom edge (approved
    // mockup, Leonardo 2026-12-26).
    let rarity = matches!(value, "Rare" | "Magic" | "Unique" | "Normal");
    let mut frame = egui::Frame::none().fill(col(d::CHIP_BG)).rounding(d::CHIP_RADIUS)
        .stroke(egui::Stroke::new(1.0_f32,
            if rarity { color } else { col(d::PANEL_BORDER) }));
    if rarity { frame = frame.fill(col(d::SURFACE_SECONDARY)); }
    frame
        .inner_margin(egui::Margin::symmetric(d::CHIP_PADDING_X, d::CHIP_PADDING_Y))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                if let Some(label) = label {
                    ui.label(txt(label, d::CHIP_FONT_SIZE, color));
                    ui.label(bold(value, d::CHIP_FONT_SIZE, col(d::CHIP_VALUE_COLOR)));
                } else {
                    ui.label(txt(value, d::CHIP_FONT_SIZE, color));
                }
            });
        });
}
/// .check exactly: 15x15, bg #d8b96a, dark check, margin-top 2
/// handled by caller cell. Disabled: dark box, no check.
/// Settings checkbox identical to overlay mod_check.
fn settings_check(ui: &mut egui::Ui, enabled: &mut bool, label: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 0.0);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
        let resp = pointer(resp);
        if resp.clicked() { *enabled = !*enabled; clicked = true; }
        ui.painter().rect_filled(rect, 0.0,
            if *enabled { SETTINGS_PURPLE } else { SETTINGS_INPUT });
        ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32,
            if *enabled { SETTINGS_PURPLE } else { SETTINGS_BORDER }));
        if *enabled {
            lucide_icon_at(ui, "check", rect.center(), 16.0, egui::Color32::WHITE);
        }
        if pointer(ui.add(egui::Label::new(txt(label, 17.0, SETTINGS_TEXT))
            .sense(egui::Sense::click()))).clicked() {
            *enabled = !*enabled; clicked = true;
        }
    });
    clicked
}
fn mod_check(ui: &mut egui::Ui, enabled: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(d::CHECK_SIZE, d::CHECK_SIZE), egui::Sense::click()); let resp = pointer(resp);
    let toggled = pressed_down(ui, &resp);
    if toggled { *enabled = !*enabled; }
    draw_mod_check(ui, rect, *enabled);
    toggled
}
/// Checkbox painting only, no interaction: the waystone
/// stat card owns the whole-card click, so its checkbox
/// must not toggle a second time on the same press.
fn draw_mod_check(ui: &egui::Ui, rect: egui::Rect, enabled: bool) {
    // Square box, never round (Leonardo).
    ui.painter().rect_filled(rect, 3.0,
        if enabled { egui::Color32::from_rgb(0x2a,0x21,0x40) }
        else { col(d::FIELD_BG) });
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0_f32,
        if enabled { col(d::SELECTION_PURPLE) } else { egui::Color32::from_rgb(0x4b,0x5a,0x70) }));
    if enabled {
        // Lucide check path M20 6 9 17l-5-5 scaled into 21px box.
        let stroke = egui::Stroke::new(1.9_f32, egui::Color32::from_rgb(0xc7,0x9b,0xff));
        let p = |x: f32, y: f32| egui::pos2(rect.center().x + (x - 12.0) / 24.0 * d::CHECK_SIZE * 0.62, rect.center().y + (y - 12.0) / 24.0 * d::CHECK_SIZE * 0.62);
        ui.painter().line_segment([p(20.0,6.0), p(9.0,17.0)], stroke);
        ui.painter().line_segment([p(9.0,17.0), p(4.0,12.0)], stroke);
    }
}
/// Rune circle drawn inside the item art at `center`
/// (Leonardo: runes positioned in the image field by item
/// type, no header circles). Real rune image inside, gold
/// ring when the filter is on, dim when off or empty.
/// Click toggles when clickable; returns true on click.
fn draw_rune_circle(ui: &mut egui::Ui, center: egui::Pos2,
                    diameter: f32, enabled: &mut bool,
                    tex: Option<&egui::TextureHandle>,
                    clickable: bool) -> bool {
    // Small drawn ball, comfortable click target.
    let hit = diameter.max(20.0);
    let rect = egui::Rect::from_center_size(center,
        egui::vec2(hit, hit));
    let resp = ui.interact(rect, ui.id().with(center.x.to_bits())
        .with(center.y.to_bits()),
        if clickable { egui::Sense::click() }
        else { egui::Sense::hover() });
    let resp = if clickable { pointer(resp) } else { resp };
    let toggled = clickable && pressed_down(ui, &resp);
    if toggled { *enabled = !*enabled; wake_interaction(ui); }
    ui.painter().circle_filled(center, diameter / 2.0,
        egui::Color32::from_rgb(0x11,0x18,0x27));
    ui.painter().circle_stroke(center, diameter / 2.0,
        egui::Stroke::new(1.5_f32,
            if *enabled { egui::Color32::from_rgb(0xe8,0xc1,0x5a) }
            // Empty socket ring stays clearly countable over
            // official art. The old dim ring made Leonardo
            // read 3 sockets as missing in the preview.
            else { egui::Color32::from_rgb(0x9a,0xa7,0xba) }));
    if let Some(tex) = tex {
        let inner = (diameter - 3.0).max(8.0);
        draw_image_fit(ui, egui::Rect::from_center_size(center,
            egui::vec2(inner, inner)), tex);
    }
    toggled
}
/// Preview mod line with its tier label right AFTER the end of
/// the text, 6px gap, never before it and never in a far fixed
/// column (Leonardo 2026-12-24). Text wraps reserving chip room,
/// so the chip always fits after the last line, both sides.
fn mod_line_with_tier(ui: &mut egui::Ui, width: f32, line: &str,
                      color: egui::Color32, tier: Option<u8>) {
    // Leonardo 2026-12-25: quick-view mod name stays on ONE
    // line, truncated with ellipsis, tier beside it on the
    // same line. Wrapping pushed the tier and layout down.
    let reserve = if tier.is_some() { d::COMPARE_TIER_COL + d::COMPARE_TIER_GAP } else { 0.0 };
    let text_w = (width - reserve).max(40.0);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, 20.0), egui::Sense::hover());
    let full = ui.fonts(|f| f.layout_job(mod_line_job_sized(
        line, color, color, d::COMPARE_MOD_SIZE)));
    let shown = if full.size().x <= text_w { line.to_string() } else {
        let chars: Vec<char> = line.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let cand: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
            if ui.fonts(|f| f.layout_job(mod_line_job_sized(
                &cand, color, color, d::COMPARE_MOD_SIZE))).size().x <= text_w {
                lo = mid;
            } else { hi = mid - 1; }
        }
        chars[..lo].iter().collect::<String>() + "\u{2026}"
    };
    let galley = ui.fonts(|f| f.layout_job(mod_line_job_sized(
        &shown, color, color, d::COMPARE_MOD_SIZE)));
    let pos = egui::pos2(rect.left(),
        rect.center().y - galley.size().y / 2.0);
    let end_x = rect.left() + galley.size().x;
    ui.painter().with_clip_rect(egui::Rect::from_min_size(
        rect.min, egui::vec2(text_w, rect.height()))).galley(pos, galley, color);
    if let Some(t) = tier {
        let (fill, text, outline) = d::tier_style(t);
        let (tier_letter, tier_digit, tw) = tier_galleys(ui, t,
            d::COMPARE_TIER_FONT_SIZE, col(text), 0.0);
        let chip = egui::Rect::from_min_size(
            egui::pos2(end_x + d::COMPARE_TIER_GAP, rect.center().y - 7.5),
            egui::vec2(tw + d::COMPARE_TIER_PADDING_X * 2.0, 15.0));
        if let Some(bg) = fill { ui.painter().rect_filled(chip, 3.0, col(bg)); }
        if let Some(line_c) = outline {
            ui.painter().rect_stroke(chip, 3.0,
                egui::Stroke::new(1.0_f32, col(line_c)));
        }
        paint_tier_galleys(ui, chip.center().x - tw / 2.0,
            chip.center().y, tier_letter, tier_digit, 0.0, col(text));
    }
}
fn mod_line_job_sized(line: &str, value_color: egui::Color32,
                rest_color: egui::Color32, size: f32) -> egui::text::LayoutJob {
    // Every numeric run is SemiBold Cinzel, not only the
    // first value (Leonardo 2026-12-26: numbers after the
    // first, like Level 18, still read as the old digits).
    let chars: Vec<char> = line.chars().collect();
    let mut job = egui::text::LayoutJob::default();
    let mut i = 0;
    while i < chars.len() {
        let sign = (chars[i] == '+' || chars[i] == '-')
            && chars.get(i + 1).map(|c| c.is_ascii_digit()).unwrap_or(false);
        if chars[i].is_ascii_digit() || sign {
            let start = i;
            if sign { i += 1; }
            while i < chars.len()
                && (chars[i].is_ascii_digit() || chars[i] == '.'
                    || chars[i] == ',') { i += 1; }
            if i < chars.len() && chars[i] == '%' { i += 1; }
            let value: String = chars[start..i].iter().collect();
            // Mod numbers a touch smaller than the mod text
            // (Leonardo 2026-12-26), proportion kept when a
            // long name shrinks to fit its line.
            let number_size = size * d::MOD_VAL_SIZE / d::MOD_FONT_SIZE;
            job.append(&value, 0.0, egui::TextFormat {
                font_id: numbers_font(number_size), color: value_color,
                line_height: Some(size * d::LINE_HEIGHT_NORMAL
                    - 2.0 * number_center_shift(size, number_size)),
                valign: egui::Align::Center,
                extra_letter_spacing: size * d::LETTER_SPACING_EM,
                ..Default::default() });
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_ascii_digit()
                && !((chars[i] == '+' || chars[i] == '-')
                    && chars.get(i + 1)
                        .map(|c| c.is_ascii_digit()).unwrap_or(false)) {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            job.append(&text, 0.0, egui::TextFormat {
                font_id: inter(size), color: rest_color,
                line_height: Some(size * d::LINE_HEIGHT_NORMAL),
                valign: egui::Align::Center,
                extra_letter_spacing: size * d::LETTER_SPACING_EM,
                ..Default::default() });
        }
    }
    job
}

/// Min/Max input visuals: exact colors and no hover
/// effect at all (Leonardo 2026-12-26). Inactive, hovered
/// and active share fill, stroke, rounding and zero
/// expansion, so the box never changes under the mouse;
/// only the focus stroke still shows while editing.
fn mod_input_visuals(ui: &mut egui::Ui) {
    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = col(d::MOD_INPUT_BG);
    for widget in [&mut visuals.widgets.inactive,
                   &mut visuals.widgets.hovered,
                   &mut visuals.widgets.active] {
        widget.bg_fill = col(d::MOD_INPUT_BG);
        widget.weak_bg_fill = col(d::MOD_INPUT_BG);
        widget.bg_stroke =
            egui::Stroke::new(1.0_f32, col(d::MOD_INPUT_BORDER));
        widget.rounding = egui::Rounding::same(d::BUTTON_RADIUS);
        widget.expansion = 0.0;
    }
}
/// The Min number box inside a waystone stat card: right
/// aligned in the 8px inner padding, vertically centered.
/// This is the one part of the card that does not toggle.
fn waystone_stat_input_rect(rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(rect.right() - 8.0 - d::MOD_INPUT_WIDTH,
                   rect.center().y - d::MOD_INPUT_HEIGHT / 2.0),
        egui::vec2(d::MOD_INPUT_WIDTH, d::MOD_INPUT_HEIGHT))
}
/// Card area minus the number box, as four strips: left of
/// the box full height, above and below it, and the right
/// padding beside it. Their union is the whole card except
/// the number box, so pointer and click cover every other
/// pixel Leonardo can land on (2026-12-26).
fn waystone_card_click_strips(rect: egui::Rect,
                              input: egui::Rect) -> [egui::Rect; 4] {
    [
        egui::Rect::from_min_max(rect.min,
            egui::pos2(input.left(), rect.bottom())),
        egui::Rect::from_min_max(
            egui::pos2(input.left(), rect.top()),
            egui::pos2(rect.right(), input.top())),
        egui::Rect::from_min_max(
            egui::pos2(input.left(), input.bottom()), rect.max),
        egui::Rect::from_min_max(
            egui::pos2(input.right(), input.top()),
            egui::pos2(rect.right(), input.bottom())),
    ]
}
/// A press toggles the waystone stat when it lands anywhere
/// on the card except inside the number box, where it is
/// for typing the Min instead.
fn waystone_card_press_toggles(rect: egui::Rect, input: egui::Rect,
                               pos: egui::Pos2) -> bool {
    rect.contains(pos) && !input.contains(pos)
}
/// Compact waystone pseudo card (approved preview): checkbox,
/// short label with value, Min input, two cards per row. Max
/// stays in the search state untouched, the preview card shows
/// the Min that drives the EE2 pseudo search. The whole card
/// is the click target with cursor pointer (Leonardo
/// 2026-12-26): pressing anywhere on it toggles the checkbox,
/// except inside the number box, which stays for typing.
fn waystone_stat_card(ui: &mut egui::Ui, width: f32,
                      st: &mut vaal_core::parser::WaystoneStat,
                      dirty: &mut bool, editing: &mut bool) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, d::WAYSTONE_STAT_CARD_H), egui::Sense::hover());
    let input_rect = waystone_stat_input_rect(rect);
    // Toggle on press, before painting, so checkbox and
    // label color already show the new state this frame.
    // Sole toggler for the card: checkbox and label below
    // paint only, never toggle again on the same press.
    let pressed = ui.input(|i| i.pointer.primary_pressed()
        .then(|| i.pointer.hover_pos()).flatten());
    let toggled = pressed.is_some_and(|pos|
        waystone_card_press_toggles(rect, input_rect, pos));
    if toggled {
        st.enabled = !st.enabled;
        *dirty = true;
        wake_interaction(ui);
    }
    // Same approved hover as mod rows: background highlight
    // over the card except the number box, whole-card click
    // unchanged below.
    let card_hovered = ui.input(|i| i.pointer.hover_pos())
        .filter(|pos| ui.clip_rect().contains(*pos))
        .is_some_and(|pos| rect.contains(pos)
            && !input_rect.contains(pos));
    ui.painter().rect_filled(rect, 6.0,
        if card_hovered { col(d::MOD_HOVER_BG) }
        else { egui::Color32::from_rgb(0x2b,0x35,0x48) });
    ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0_f32,
        if card_hovered { col(d::MOD_HOVER_BORDER) }
        else { egui::Color32::from_rgb(0x46,0x53,0x6a) }));
    let inner = rect.shrink2(egui::vec2(8.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner)
        .layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let (check_rect, _) = child.allocate_exact_size(
        egui::vec2(d::CHECK_SIZE, d::CHECK_SIZE), egui::Sense::hover());
    draw_mod_check(&child, check_rect, st.enabled);
    child.add_space(6.0);
    let label_w = (inner.width() - d::CHECK_SIZE - 6.0
        - d::MOD_INPUT_WIDTH - 6.0).max(40.0);
    cell(&mut child, label_w, d::WAYSTONE_STAT_CARD_H,
        egui::Layout::left_to_right(egui::Align::Center), |ui| {
        // Only a truncated label wraps onto a second line
        // inside the same card height on hover, no tooltip.
        let label = d::waystone_stat_short_label(&st.label);
        let color = if st.enabled { col(d::APP_TEXT) }
            else { col(d::ORIGIN_COLOR) };
        let full_w = ui.painter().layout_no_wrap(label.clone(),
            inter_bold(11.5), color).size().x;
        let expanded = d::mod_hover_expands(full_w > label_w, card_hovered);
        let mut job = egui::text::LayoutJob::default();
        job.append(&label, 0.0, egui::TextFormat {
            font_id: inter_bold(11.5), color,
            ..Default::default() });
        job.wrap.max_width = label_w;
        job.wrap.max_rows = if expanded { 2 } else { 1 };
        job.wrap.break_anywhere = false;
        let galley = ui.fonts(|f| f.layout_job(job));
        let (lrect, _) = ui.allocate_exact_size(
            egui::vec2(label_w, d::WAYSTONE_STAT_CARD_H),
            egui::Sense::hover());
        ui.painter().galley(egui::pos2(lrect.left(),
            lrect.center().y - galley.size().y / 2.0), galley, color);
    });
    child.add_space(6.0);
    let mut text = st.min.map(|v| format!("{v:.0}")).unwrap_or_default();
    let edit = egui::TextEdit::singleline(&mut text)
        .font(inter(d::MOD_INPUT_FONT_SIZE))
        .text_color(col(d::MOD_INPUT_COLOR))
        .horizontal_align(egui::Align::Center)
        .margin(egui::Margin::symmetric(
            d::MOD_INPUT_PADDING_X, d::MOD_INPUT_PADDING_Y))
        .desired_width(d::MOD_INPUT_WIDTH)
        .hint_text(egui::RichText::new("Min").font(inter(d::MOD_SECONDARY_SIZE))
            .color(col(d::ORIGIN_COLOR)));
    mod_input_visuals(&mut child);
    let response = child.add_sized([d::MOD_INPUT_WIDTH, d::MOD_INPUT_HEIGHT], edit);
    // A card press toggles and leaves number editing; only a
    // press inside the number box itself keeps typing there.
    if toggled { response.surrender_focus(); }
    if response.has_focus() { *editing = true; }
    if response.changed() {
        st.min = text.trim().parse().ok();
        *dirty = true;
    }
    drop(child);
    // Pointer over the whole card except the number box:
    // interact the four strips around the actual input rect
    // last, so they sit on top of checkbox, label and gaps,
    // while the number box keeps its text cursor and typing.
    for (idx, strip) in waystone_card_click_strips(rect, response.rect)
        .into_iter().enumerate() {
        let resp = ui.interact(strip,
            ui.id().with("waystone-stat-card").with(idx)
                .with(rect.left().to_bits()).with(rect.top().to_bits()),
            egui::Sense::click());
        pointer(resp);
    }
}
/// Collapsed waystone explicit mods row: "8 modifiers" plus a
/// chevron, whole row clickable, cursor pointer. Expanded it
/// reads the same row with the chevron up, mods scroll below.
fn waystone_mods_header(ui: &mut egui::Ui, width: f32, count: usize,
                        expanded: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, 32.0), egui::Sense::click());
    let resp = pointer(resp);
    ui.painter().rect_filled(rect, 6.0, col(d::PANEL_BG));
    ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0_f32,
        egui::Color32::from_rgb(0x46,0x53,0x6a)));
    ui.painter().text(egui::pos2(rect.left() + 11.0, rect.center().y),
        egui::Align2::LEFT_CENTER, format!("{count} modifiers"),
        inter_bold(12.0), col(d::APP_TEXT));
    // Lucide ChevronDown / ChevronUp at the right edge.
    let c = egui::pos2(rect.right() - 18.0, rect.center().y);
    let stroke = egui::Stroke::new(1.8_f32, col(d::LEAGUE_COLOR));
    let (a, b, e) = if expanded {
        (egui::pos2(c.x - 6.0, c.y + 3.0), egui::pos2(c.x, c.y - 3.0),
         egui::pos2(c.x + 6.0, c.y + 3.0))
    } else {
        (egui::pos2(c.x - 6.0, c.y - 3.0), egui::pos2(c.x, c.y + 3.0),
         egui::pos2(c.x + 6.0, c.y - 3.0))
    };
    ui.painter().line_segment([a, b], stroke);
    ui.painter().line_segment([b, e], stroke);
    resp.clicked()
}
/// EE2 Elemental DPS type chips (Miracle Fang, Leonardo
/// 2026-12-26): Any, Fire, Cold and Lightning inline in
/// front of the Elemental DPS text, shrunk to fit, each label
/// in its element color, selected chip filled in a dark
/// tint of the same color. Left click toggles an allowed
/// type, Any clears the restriction, right click on a type
/// keeps only that type without the DPS number, like EE2.
/// Every change is a filter edit, so Search comes back.
/// Returns true when a chip was clicked, so the caller keeps
/// the chip's enabled/type-only state instead of syncing the
/// checkbox state over it.
fn elemental_dps_chips(ui: &mut egui::Ui, origin: egui::Pos2,
                       pf: &mut vaal_core::parser::PropertyFilter,
                       dirty: &mut bool, editing: &mut bool) -> bool {
    // (label, text color, selected fill, width)
    let chips: [(&str, egui::Color32, egui::Color32, f32); 4] = [
        ("Any", col(d::CHIP_COLOR),
         egui::Color32::from_rgb(0x3a, 0x46, 0x5c),
         d::ELEMENTAL_CHIP_WIDTHS[0]),
        ("Fire", egui::Color32::from_rgb(0xff, 0x5a, 0x4e),
         egui::Color32::from_rgb(0x4a, 0x20, 0x28),
         d::ELEMENTAL_CHIP_WIDTHS[1]),
        ("Cold", egui::Color32::from_rgb(0x6f, 0xc3, 0xff),
         egui::Color32::from_rgb(0x17, 0x34, 0x4d),
         d::ELEMENTAL_CHIP_WIDTHS[2]),
        ("Lightning", egui::Color32::from_rgb(0xff, 0xe4, 0x5e),
         egui::Color32::from_rgb(0x4a, 0x44, 0x20),
         d::ELEMENTAL_CHIP_WIDTHS[3]),
    ];
    let mut clicked = false;
    let mut x = origin.x;
    for (label, text_color, fill, width) in chips {
        let rect = egui::Rect::from_min_size(
            egui::pos2(x, origin.y),
            egui::vec2(width, d::ELEMENTAL_CHIP_HEIGHT));
        x += width + d::ELEMENTAL_CHIP_GAP;
        let selected = if label == "Any" { pf.elemental_any }
            else { !pf.elemental_any
                && pf.elemental_types.iter().any(|t| t == label) };
        let resp = ui.interact(rect,
            ui.id().with(("elemental-dps-chip", label)),
            egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().rect_filled(rect, d::BUTTON_RADIUS,
            if selected { fill }
            else if resp.hovered() {
                egui::Color32::from_rgb(0x2a, 0x35, 0x48)
            } else { col(d::CHIP_BG) });
        ui.painter().rect_stroke(rect, d::BUTTON_RADIUS,
            egui::Stroke::new(1.0_f32,
                if selected { text_color }
                else { col(d::TRADE_LINK_BORDER) }));
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER,
            label, inter_bold(d::ELEMENTAL_CHIP_FONT_SIZE),
            if selected || resp.hovered() { text_color }
            else { text_color.gamma_multiply(0.75) });
        if resp.secondary_clicked() && label != "Any" {
            pf.elemental_any = false;
            pf.elemental_types = vec![label.to_string()];
            pf.enabled = false;
            pf.elemental_type_only = true;
            *dirty = true;
            *editing = true;
            clicked = true;
        } else if resp.clicked() {
            if label == "Any" {
                pf.elemental_any = true;
                pf.elemental_type_only = false;
            } else {
                pf.elemental_any = false;
                pf.elemental_type_only = false;
                pf.enabled = true;
                if let Some(pos) = pf.elemental_types.iter()
                    .position(|t| t == label) {
                    pf.elemental_types.remove(pos);
                    if pf.elemental_types.is_empty() {
                        pf.elemental_any = true;
                    }
                } else {
                    // Keep Fire/Cold/Lightning display order.
                    let order = ["Fire", "Cold", "Lightning"];
                    pf.elemental_types.push(label.to_string());
                    pf.elemental_types.sort_by_key(|t|
                        order.iter().position(|o| o == t).unwrap_or(3));
                }
            }
            *dirty = true;
            *editing = true;
            clicked = true;
        }
    }
    clicked
}
/// Explicit modifier rows shared by the normal panel and the
/// expanded waystone mods scroll area, one renderer both ways.
#[allow(clippy::too_many_arguments)]
fn explicit_mod_rows(ui: &mut egui::Ui, total: f32, item_edit: &mut Item,
                     pseudo: Option<(f64, f64)>,
                     pseudo_mana: Option<(f64, f64)>,
                     pseudo_es: Option<(f64, f64)>,
                     pseudo_life: Option<(f64, f64)>,
                     pseudo_chaos: Option<(f64, f64)>,
                     pseudo_movement: Option<(f64, f64)>,
                     dirty: &mut bool,
                     editing_filter: &mut bool,
                     socketable_icons: &std::collections::HashMap<String, egui::TextureHandle>,
                     essence_icons: &std::collections::HashMap<String, egui::TextureHandle>,
                     origin_icons: &std::collections::HashMap<String, egui::TextureHandle>,
                     first_mod_row: &mut bool) {
    let hide_tablet_implicit = vaal_core::trade::is_tablet(item_edit);
    let property_filters = item_edit.property_filters.clone();
    let pseudo_tab = !item_edit.base_item_enabled
        && item_edit.rarity != "Unique";
    let visible: Vec<usize> = item_edit.modifiers.iter().enumerate()
        .filter(|(_, m)| m.socketable.is_none()
            && !m.has_origin(&Origin::Rune))
        // Allocates renders first in the panel, never again here.
        .filter(|(_, m)| !m.name.starts_with("Allocates "))
        // Local defence components hide behind the property
        // total (Eagle Grasp 95% increased Energy Shield
        // inside Energy Shield: 126), like the Guia search.
        .filter(|(_, m)| !vaal_core::parser::is_property_component(
            m, &property_filters))
        // Tablet base implicit hides, uses remaining pseudo
        // never does: it is a checked filter the user must
        // see and edit (Voidtouched Myth, Leonardo
        // 2026-12-27, uses searched but invisible).
        .filter(|(_, m)| !(hide_tablet_implicit
            && m.has_origin(&Origin::Implicit)
            && !vaal_core::parser::is_tablet_uses_mod(m)))
        .filter(|(_, m)| pseudo.is_none()
            || !vaal_core::stats::is_elemental_resistance(m))
        .filter(|(_, m)| pseudo_mana.is_none()
            || !vaal_core::stats::is_flat_mana(m))
        .filter(|(_, m)| pseudo_es.is_none()
            || !vaal_core::stats::is_increased_max_es(m))
        .filter(|(_, m)| pseudo_life.is_none()
            || !vaal_core::stats::is_flat_life(m))
        .filter(|(_, m)| pseudo_chaos.is_none()
            || !vaal_core::stats::is_chaos_resistance(m))
        .filter(|(_, m)| pseudo_movement.is_none()
            || !vaal_core::stats::is_movement_speed(m))
        .filter(|(_, m)| !pseudo_tab || !["Strength", "Dexterity",
            "Intelligence"].iter().any(|a|
                vaal_core::stats::is_attribute(m, a)))
        .map(|(i, _)| i).collect();
    // EE2 duplicate explicit total row: Bramble Strike +95
    // and +49 Accuracy Rating read one 144 row, Explicit x2,
    // Tier 1, min 129. Display grouping only, components
    // stay separate underneath so Base item can still pick
    // one prefix/suffix and property tier lows stay exact.
    // Search already merges the same stat id mins.
    fn template(name: &str) -> String {
        let mut out = String::new();
        let mut in_number = false;
        for c in name.chars() {
            if c.is_ascii_digit() {
                if !in_number { out.push('#'); in_number = true; }
            } else { in_number = false; out.push(c); }
        }
        out.to_lowercase()
    }
    let mut shown: Vec<usize> = Vec::new();
    for &i in &visible {
        if shown.contains(&i) { continue; }
        // Hybrid object first: every member of the advanced
        // header renders once as the 52px option B row.
        // Represented members stay in the joined text with
        // a Total slot, visible members share one checkbox.
        let hybrid_group = item_edit.modifiers[i].group;
        if hybrid_group != 0 {
            let members: Vec<usize> = item_edit.modifiers.iter()
                .enumerate()
                .filter(|(_, m)| m.group == hybrid_group
                    && m.socketable.is_none()
                    && !m.has_origin(&Origin::Rune)
                    && !m.name.starts_with("Allocates "))
                .map(|(j, _)| j).collect();
            if members.len() > 1 {
                let visible_members: Vec<usize> = members.iter()
                    .copied().filter(|j| visible.contains(j))
                    .collect();
                shown.extend(visible_members.iter().copied());
                let first = &item_edit.modifiers[members[0]];
                let priority = first.all_origins().into_iter()
                    .min_by_key(|o| match o {
                        Origin::Forgemark | Origin::Bloodmark => 0,
                        Origin::Breach => 1, Origin::Desecrated => 2,
                        Origin::Essence => 3, Origin::Fractured => 4,
                        Origin::Corrupted => 5, Origin::Crafted => 6,
                        Origin::Enchant => 7, Origin::Rune => 8,
                        _ => 9 });
                let same_essence = members.iter().all(|&j|
                    item_edit.modifiers[j].essence == first.essence);
                // Crafted hybrid identity only from the whole
                // guaranteed pair, Transcendent Alloy. Plain
                // Crafted gets no invented icon, essence needs
                // one shared specific essence, desecrated and
                // fractured use their copied origin art.
                let member_refs: Vec<(&str, Option<(f64, f64)>)> =
                    members.iter().map(|&j| {
                        let m = &item_edit.modifiers[j];
                        (m.name.as_str(), m.range)
                    }).collect();
                let crafted_label = if priority == Some(Origin::Crafted) {
                    vaal_core::essences::crafted_hybrid_icon_label(
                        &item_edit.item_class, &member_refs)
                } else { None };
                let tex = priority.as_ref().and_then(|o| {
                    if *o == Origin::Essence && same_essence {
                        first.essence.as_ref()
                            .and_then(|e| essence_icons.get(e))
                            .or_else(|| origin_icons.get(o.label()))
                    } else if let Some(label) = crafted_label {
                        origin_icons.get(label)
                    } else if *o == Origin::Crafted {
                        None
                    } else { origin_icons.get(o.label()) }
                });
                let gap = if *first_mod_row {
                    *first_mod_row = false; d::FIRST_MOD_TOP_GAP
                } else { 0.0 };
                // Compact option C, Grand Project case only:
                // unique tablet, long hybrid text, implicit
                // uses group or all fixed group. Every other
                // tablet and every variable roll keeps the
                // hybrid row below with Min, Max and tier.
                let joined_chars: usize = members.iter()
                    .map(|&j| item_edit.modifiers[j].name.chars().count())
                    .sum::<usize>() + members.len().saturating_sub(1) * 2;
                let all_fixed = members.iter().all(|&j| {
                    let m = &item_edit.modifiers[j];
                    m.value.is_none()
                        || m.range.map(|(lo, hi)| lo >= hi)
                            .unwrap_or(false)
                });
                let implicit_uses = members.iter().any(|&j| {
                    let m = &item_edit.modifiers[j];
                    m.has_origin(&Origin::Implicit)
                        && vaal_core::parser::is_tablet_uses_mod(m)
                });
                if d::compact_tablet_mod_row(
                    item_edit.rarity == "Unique"
                        && vaal_core::trade::is_tablet(item_edit),
                    joined_chars, all_fixed, implicit_uses) {
                    compact_mod_row(ui, total, item_edit, &members,
                        &visible_members, dirty, gap);
                } else {
                    hybrid_mod_row(ui, total, item_edit, &members,
                        &visible_members, dirty, editing_filter,
                        tex, gap);
                }
                continue;
            }
        }
        let group: Vec<usize> = if pseudo_tab {
            let first = &item_edit.modifiers[i];
            if first.group == 0 && first.value.is_some()
                && first.essence.is_none()
                && first.all_origins().len() == 1
                && matches!(first.origin, Origin::Prefix | Origin::Suffix) {
                visible.iter().copied().filter(|&j| {
                    let m = &item_edit.modifiers[j];
                    m.group == 0 && m.origin == first.origin
                        && m.value.is_some()
                        && m.essence.is_none()
                        && template(&m.name) == template(&first.name)
                }).collect()
            } else { vec![i] }
        } else { vec![i] };
        shown.extend(group.iter().copied());
        if group.len() == 1 {
            let m = &mut item_edit.modifiers[i];
            let texes: Vec<&egui::TextureHandle> = match &m.socketable {
                Some(name) => socketable_icons
                    .get(&socketables::canonical_socketable_name(name))
                    .into_iter().collect(),
                None => m.all_origins().iter().filter_map(|o| {
                    if *o == Origin::Essence {
                        m.essence.as_ref().and_then(|e| essence_icons.get(e))
                            .or_else(|| origin_icons.get(o.label()))
                    } else { origin_icons.get(o.label()) }
                }).collect(),
            };
            let gap = if *first_mod_row {
                *first_mod_row = false; d::FIRST_MOD_TOP_GAP } else { 0.0 };
            mod_row(ui, total, m, dirty, editing_filter, &texes, None, gap);
            continue;
        }
        let mut combined = item_edit.modifiers[i].clone();
        let total_value: f64 = group.iter()
            .filter_map(|&j| item_edit.modifiers[j].value).sum();
        let old = format!("{:.0}", combined.value.unwrap_or(0.0));
        combined.name = combined.name.replacen(
            &old, &format!("{total_value:.0}"), 1);
        combined.value = Some(total_value);
        combined.min = group.iter()
            .filter_map(|&j| item_edit.modifiers[j].min)
            .reduce(|a, b| a + b);
        combined.max = group.iter()
            .filter_map(|&j| item_edit.modifiers[j].max)
            .reduce(|a, b| a + b);
        combined.tier = group.iter()
            .filter_map(|&j| item_edit.modifiers[j].tier).min();
        combined.range = None;
        combined.affix = Some(format!("Explicit x{}", group.len()));
        let before_min = combined.min;
        let before_max = combined.max;
        let gap = if *first_mod_row {
            *first_mod_row = false; d::FIRST_MOD_TOP_GAP } else { 0.0 };
        mod_row(ui, total, &mut combined, dirty,
            editing_filter, &[], None, gap);
        for &j in &group {
            item_edit.modifiers[j].enabled = combined.enabled;
        }
        // Edited total min/max lands on the first component;
        // search merges component mins back to the total.
        if combined.min != before_min {
            let rest: f64 = group[1..].iter()
                .filter_map(|&j| item_edit.modifiers[j].min).sum();
            item_edit.modifiers[i].min =
                combined.min.map(|v| v - rest);
        }
        if combined.max != before_max {
            let rest: f64 = group[1..].iter()
                .filter_map(|&j| item_edit.modifiers[j].max).sum();
            item_edit.modifiers[i].max =
                combined.max.map(|v| v - rest);
        }
    }
}
/// Compact option C approved 2027-01-02 for the Grand
/// Project case: one 48px line, checkbox centered, text
/// truncated with ellipsis, seals aligned on the right,
/// each seal once. Hover over truncated text completes it
/// inside the same height while the seals hide, shrinking
/// one step at a time only when two lines need it. Scope
/// is decided by design::compact_tablet_mod_row, unique
/// tablet long implicit uses or all fixed groups only, so
/// normal rows keep Min, Max, tier and origin untouched.
fn compact_mod_row(ui: &mut egui::Ui, total: f32,
                   item: &mut Item, members: &[usize],
                   visible_members: &[usize],
                   dirty: &mut bool, extra_top: f32) {
    let row_h = d::COMPACT_MOD_ROW_H;
    let content_w = total - d::PANEL_PADDING_X * 2.0;
    let row_rect = egui::Rect::from_min_size(
        egui::pos2(ui.cursor().left() - 6.0, ui.cursor().top()),
        egui::vec2(content_w + 12.0, row_h + extra_top));
    let first = item.modifiers[members[0]].clone();
    let joined = members.iter()
        .map(|&j| item.modifiers[j].name.clone())
        .collect::<Vec<_>>().join(", ");
    let implicit_uses = members.iter().any(|&j| {
        let m = &item.modifiers[j];
        m.has_origin(&Origin::Implicit)
            && vaal_core::parser::is_tablet_uses_mod(m)
    });
    // Seals once each, in mockup order: origin, then
    // Total and Max for the uses group, or Fixed once for
    // the all fixed group, never Fixed per member.
    let muted = col(d::ORIGIN_COLOR);
    let mut chips: Vec<Vec<(String, egui::Color32)>> = vec![
        vec![(first.origin.label().to_string(),
              col(d::origin_color(first.origin.label())))],
    ];
    if implicit_uses {
        let uses = members.iter()
            .find(|&&j| vaal_core::parser::is_tablet_uses_mod(
                &item.modifiers[j]))
            .and_then(|&j| item.modifiers[j].value);
        let fmt = |v: f64| if v.fract() == 0.0 {
            format!("{v:.0}")
        } else {
            format!("{v:.2}").trim_end_matches('0')
                .trim_end_matches('.').to_string()
        };
        chips.push(vec![("Total ".to_string(), muted),
            (uses.map(fmt).unwrap_or_default(),
             col(d::MOD_VAL_COLOR))]);
        let max = members.iter()
            .find(|&&j| vaal_core::parser::is_tablet_uses_mod(
                &item.modifiers[j]))
            .and_then(|&j| item.modifiers[j].max);
        chips.push(vec![(match max {
            Some(v) => format!("Max {}", fmt(v)),
            None => "Max".to_string(),
        }, muted)]);
    } else {
        chips.push(vec![("Fixed".to_string(), muted)]);
    }
    let chip_pad_x = 11.0;
    let chip_gap = 7.0;
    let chip_h = 22.0;
    let measured: Vec<(Vec<(String, egui::Color32)>, f32)> = chips
        .into_iter().map(|segments| {
            let text_w: f32 = segments.iter().map(|(text, color)| {
                ui.painter().layout_no_wrap(text.clone(),
                    inter(11.0), *color).size().x
            }).sum();
            (segments, text_w + chip_pad_x * 2.0)
        }).collect();
    let chips_w: f32 = measured.iter().map(|(_, w)| *w).sum::<f32>()
        + chip_gap * measured.len().saturating_sub(1) as f32;
    let text_x = ui.cursor().left() + d::MOD_GRID_CHECK_COL + 12.0;
    let text_w = (content_w - d::MOD_GRID_CHECK_COL - 12.0
        - chips_w - 12.0).max(80.0);
    let text_rect = egui::Rect::from_min_size(
        egui::pos2(text_x, ui.cursor().top() + extra_top),
        egui::vec2(text_w, row_h));
    let pointer_pos = ui.input(|i| i.pointer.hover_pos())
        .filter(|pos| ui.clip_rect().contains(*pos));
    let name_hovered = pointer_pos.is_some_and(|pos| text_rect.contains(pos));
    let row_hovered = pointer_pos.is_some_and(|pos| row_rect.contains(pos));
    let all_enabled = visible_members.iter()
        .all(|&j| item.modifiers[j].enabled);
    if row_hovered {
        ui.painter().rect_filled(row_rect, 6.0, col(d::MOD_HOVER_BG));
        ui.painter().rect_stroke(row_rect, 6.0,
            egui::Stroke::new(1.0_f32, col(d::MOD_HOVER_BORDER)));
    } else if all_enabled {
        ui.painter().rect_filled(row_rect, 6.0,
            egui::Color32::from_rgb(0x21, 0x2c, 0x3c));
    }
    let rest = col(d::MOD_LINE_COLOR);
    let full_w = ui.fonts(|f| f.layout_job(mod_line_job_sized(
        &joined, col(d::MOD_VAL_COLOR), rest, d::MOD_FONT_SIZE)))
        .size().x;
    let expanded = d::mod_hover_expands(full_w > text_w, name_hovered);
    let expanded_w = (content_w - d::MOD_GRID_CHECK_COL - 12.0)
        .max(80.0);
    // Hover completes the text in the same 48px: two lines
    // at full size, one step smaller only when needed.
    let galley = if expanded {
        let mut chosen = None;
        for size in [d::MOD_FONT_SIZE, 13.0, 12.0] {
            let mut job = mod_line_job_sized(&joined,
                col(d::MOD_VAL_COLOR), rest, size);
            job.wrap.max_width = expanded_w;
            job.wrap.max_rows = 2;
            job.wrap.break_anywhere = false;
            let g = ui.fonts(|f| f.layout_job(job));
            let fits = g.rows.len() <= 2
                && g.size().y <= row_h - 4.0;
            chosen = Some(g);
            if fits { break; }
        }
        chosen.unwrap()
    } else {
        let mut job = mod_line_job_sized(&joined,
            col(d::MOD_VAL_COLOR), rest, d::MOD_FONT_SIZE);
        job.wrap.max_width = text_w;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = false;
        ui.fonts(|f| f.layout_job(job))
    };
    if extra_top > 0.0 { ui.add_space(extra_top); }
    let mut row_left = ui.cursor().left();
    let mut toggle = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        row_left = ui.cursor().left();
        let mut checked = all_enabled;
        cell(ui, d::MOD_GRID_CHECK_COL, row_h,
            egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.add_space((row_h - d::CHECK_SIZE) / 2.0);
            if mod_check(ui, &mut checked) { toggle = true; }
        });
        ui.add_space(12.0);
        let paint_w = if expanded { expanded_w } else { text_w };
        let name_clicked = cell(ui, paint_w, row_h,
            egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let (click_rect, name_resp) = ui.allocate_exact_size(
                egui::vec2(paint_w, row_h), egui::Sense::click());
            let name_resp = pointer(name_resp);
            ui.painter().galley(
                egui::pos2(click_rect.min.x,
                    click_rect.center().y - galley.size().y / 2.0),
                galley.clone(), rest);
            pressed_down(ui, &name_resp)
        });
        if name_clicked { toggle = true; }
        if !expanded {
            ui.add_space(12.0);
            let (chips_rect, _) = ui.allocate_exact_size(
                egui::vec2(chips_w, row_h), egui::Sense::hover());
            let mut x = chips_rect.min.x;
            for (segments, w) in &measured {
                let chip = egui::Rect::from_min_size(
                    egui::pos2(x, chips_rect.center().y - chip_h / 2.0),
                    egui::vec2(*w, chip_h));
                ui.painter().rect_filled(chip, 999.0,
                    egui::Color32::from_rgb(0x20, 0x2b, 0x39));
                ui.painter().rect_stroke(chip, 999.0,
                    egui::Stroke::new(1.0_f32,
                        col(d::MOD_INPUT_BORDER)));
                let mut sx = chip.min.x + chip_pad_x;
                for (text, color) in segments {
                    let g = ui.painter().layout_no_wrap(
                        text.clone(), inter(11.0), *color);
                    ui.painter().galley(
                        egui::pos2(sx,
                            chip.center().y - g.size().y / 2.0),
                        g.clone(), *color);
                    sx += g.size().x;
                }
                x += w + chip_gap;
            }
        }
    });
    if toggle {
        let next = !all_enabled;
        for &j in visible_members {
            item.modifiers[j].enabled = next;
        }
        *dirty = true;
        wake_interaction(ui);
    }
    if extra_top == 0.0 {
        ui.painter().hline(
            egui::Rangef::new(row_left, row_left + content_w),
            row_rect.top() + 0.5,
            egui::Stroke::new(1.0_f32, col(d::MOD_BORDER_TOP)));
    }
}
/// Hybrid affix as one object, option B refined approved
/// 2026-12-31: 52px row, shared checkbox, one origin and
/// tier, joined text truncated at rest, hover completes
/// the text in the same height while origin and tier hide,
/// stacked Min and Max in text order, Fixed seal instead
/// of a box for a fixed or no-number component, Total for
/// a component represented by a pseudo or property row.
#[allow(clippy::too_many_arguments)]
fn hybrid_mod_row(ui: &mut egui::Ui, total: f32,
                  item: &mut Item, members: &[usize],
                  visible_members: &[usize],
                  dirty: &mut bool, editing: &mut bool,
                  origin_tex: Option<&egui::TextureHandle>,
                  extra_top: f32) {
    let row_h = d::HYBRID_MOD_ROW_H;
    let content_h = d::HYBRID_MOD_CONTENT_H;
    let content_top = (row_h - content_h) / 2.0;
    let row_rect = egui::Rect::from_min_size(
        egui::pos2(ui.cursor().left() - 6.0, ui.cursor().top()),
        egui::vec2(total - d::PANEL_PADDING_X * 2.0 + 12.0,
            row_h + extra_top));
    let text_rect = egui::Rect::from_min_size(
        egui::pos2(ui.cursor().left() + d::MOD_GRID_CHECK_COL
            + d::MOD_GRID_GAP,
            ui.cursor().top() + content_top + extra_top),
        egui::vec2(d::mod_text_width(total), content_h));
    let inputs_rect = egui::Rect::from_min_size(
        egui::pos2(text_rect.right() + d::MOD_GRID_GAP, text_rect.top()),
        egui::vec2(d::MOD_INPUT_WIDTH * 2.0 + d::MOD_INPUT_GAP,
            content_h));
    let pointer_pos = ui.input(|i| i.pointer.hover_pos())
        .filter(|pos| ui.clip_rect().contains(*pos));
    let name_hovered = pointer_pos.is_some_and(|pos| text_rect.contains(pos));
    let row_hovered = pointer_pos.is_some_and(|pos|
        row_rect.contains(pos) && !inputs_rect.contains(pos));
    let all_enabled = visible_members.iter()
        .all(|&j| item.modifiers[j].enabled);
    if row_hovered {
        ui.painter().rect_filled(row_rect, 6.0, col(d::MOD_HOVER_BG));
        ui.painter().rect_stroke(row_rect, 6.0,
            egui::Stroke::new(1.0_f32, col(d::MOD_HOVER_BORDER)));
    } else if all_enabled {
        ui.painter().rect_filled(row_rect, 6.0,
            egui::Color32::from_rgb(0x21, 0x2c, 0x3c));
    }
    let first = item.modifiers[members[0]].clone();
    let joined = members.iter()
        .map(|&j| item.modifiers[j].name.clone())
        .collect::<Vec<_>>().join(", ");
    let priority_origin = first.all_origins().into_iter()
        .min_by_key(|o| match o {
            Origin::Forgemark | Origin::Bloodmark => 0,
            Origin::Breach => 1, Origin::Desecrated => 2,
            Origin::Essence => 3, Origin::Fractured => 4,
            Origin::Corrupted => 5, Origin::Crafted => 6,
            Origin::Enchant => 7, Origin::Rune => 8, _ => 9 });
    let special = first.all_origins().iter().any(|o| matches!(o,
        Origin::Fractured | Origin::Forgemark | Origin::Bloodmark
        | Origin::Breach | Origin::Desecrated | Origin::Essence
        | Origin::Corrupted | Origin::Rune | Origin::Crafted
        | Origin::Enchant));
    let rest = if special {
        col(d::origin_color(priority_origin.as_ref()
            .map(|o| o.label()).unwrap_or(first.origin.label())))
    } else { col(d::MOD_LINE_COLOR) };
    let origin_label = priority_origin.as_ref()
        .map(|o| o.label()).unwrap_or(first.origin.label()).to_string();
    let origin_color = col(d::origin_color(&origin_label));
    ui.add_space(content_top);
    let hr_y = ui.cursor().top() - content_top + 0.5;
    if extra_top > 0.0 { ui.add_space(extra_top); }
    let mut row_left = ui.cursor().left();
    let mut toggle = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        row_left = ui.cursor().left();
        let mut checked = all_enabled;
        cell(ui, d::MOD_GRID_CHECK_COL, content_h,
            egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.add_space((content_h - d::CHECK_SIZE) / 2.0);
            if mod_check(ui, &mut checked) { toggle = true; }
        });
        ui.add_space(d::MOD_GRID_GAP);
        let text_w = d::mod_text_width(total);
        let origin_icon_w = if origin_tex.is_some() { d::ORIGIN_ICON_SLOT } else { 0.0 };
        let origin_w = ui.painter().layout_no_wrap(
            origin_label.clone(), inter(d::ORIGIN_SIZE),
            origin_color).size().x + origin_icon_w + 8.0;
        let tier_reserve = if first.tier.is_some() { 34.0 } else { 0.0 };
        let name_avail = (text_w - tier_reserve - origin_w).max(40.0);
        let expanded = name_hovered;
        let mut job = mod_line_job_sized(&joined,
            col(d::MOD_VAL_COLOR), rest, d::MOD_FONT_SIZE);
        job.wrap.max_width = if expanded { text_w } else { name_avail };
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = false;
        let galley = ui.fonts(|f| f.layout_job(job));
        let name_clicked = cell(ui, text_w, content_h,
            egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let (click_rect, name_resp) = ui.allocate_exact_size(
                egui::vec2(text_w, content_h), egui::Sense::click());
            let name_resp = pointer(name_resp);
            ui.painter().galley(
                egui::pos2(click_rect.min.x,
                    click_rect.center().y - galley.size().y / 2.0),
                galley.clone(), rest);
            if !expanded {
                if let Some(tier) = first.tier {
                    let end_x = click_rect.min.x
                        + galley.rows.first()
                            .map(|r| r.rect.max.x)
                            .unwrap_or(galley.size().x);
                    let (fill, text, outline) = d::tier_style(tier);
                    let (tier_letter, tier_digit, tw) = tier_galleys(ui,
                        tier, d::TIER_FONT_SIZE, col(text), 0.0);
                    let chip = egui::Rect::from_center_size(
                        egui::pos2(end_x + 6.0
                            + (tw + d::TIER_PADDING_X * 2.0) / 2.0,
                            click_rect.center().y),
                        egui::vec2(tw + d::TIER_PADDING_X * 2.0, 15.0));
                    if let Some(bg) = fill {
                        ui.painter().rect_filled(chip, 3.0, col(bg));
                    }
                    if let Some(line_c) = outline {
                        ui.painter().rect_stroke(chip, 3.0,
                            egui::Stroke::new(1.0_f32, col(line_c)));
                    }
                    paint_tier_galleys(ui, chip.center().x - tw / 2.0,
                        chip.center().y, tier_letter, tier_digit, 0.0,
                        col(text));
                }
                let mut x = click_rect.max.x - origin_w + 8.0;
                if origin_icon_w > 0.0 {
                    if let Some(tex) = origin_tex {
                        draw_image_fit(ui, egui::Rect::from_center_size(
                            egui::pos2(x + 7.0, click_rect.center().y),
                            egui::vec2(d::ORIGIN_ICON_SIZE, d::ORIGIN_ICON_SIZE)), tex);
                    }
                    x += origin_icon_w;
                }
                let og = ui.painter().layout_no_wrap(
                    origin_label.clone(), inter(d::ORIGIN_SIZE),
                    origin_color);
                ui.painter().galley(
                    egui::pos2(x, click_rect.center().y - og.size().y / 2.0),
                    og, origin_color);
            }
            pressed_down(ui, &name_resp)
        });
        if name_clicked { toggle = true; }
        ui.add_space(d::MOD_GRID_GAP);
        // Stacked Min then Max, same order as the text.
        // Approved larger spacing: 16px between the Min and
        // Max columns and 6px between stacked boxes. Two
        // 18px boxes plus the gap fill the 42px content band
        // of the 52px row exactly.
        let input_h = d::hybrid_mod_input_height(members.len());
        let stack_h = input_h * members.len().max(1) as f32
            + d::HYBRID_MOD_STACK_GAP
                * members.len().saturating_sub(1) as f32;
        for is_min in [true, false] {
            cell(ui, d::MOD_INPUT_WIDTH, content_h,
                egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                ui.add_space(((content_h - stack_h) / 2.0).max(0.0));
                for (member_idx, &j) in members.iter().enumerate() {
                    let last = member_idx + 1 == members.len();
                    let slot_h = input_h
                        + if last { 0.0 } else { d::HYBRID_MOD_STACK_GAP };
                    let represented = !visible_members.contains(&j);
                    let fixed = item.modifiers[j].value.is_none()
                        || item.modifiers[j].range
                            .map(|(lo, hi)| lo >= hi).unwrap_or(false);
                    if represented || fixed {
                        let label = if is_min {
                            if represented { "Total" } else { "Fixed" }
                        } else { "" };
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(d::MOD_INPUT_WIDTH, slot_h),
                            egui::Sense::hover());
                        if !label.is_empty() {
                            let g = ui.painter().layout_no_wrap(
                                label.to_string(), inter(10.0),
                                col(d::ORIGIN_COLOR));
                            ui.painter().galley(
                                egui::pos2(rect.center().x - g.size().x / 2.0,
                                    rect.top() + input_h / 2.0
                                        - g.size().y / 2.0),
                                g, col(d::ORIGIN_COLOR));
                        }
                        continue;
                    }
                    let value = if is_min {
                        &mut item.modifiers[j].min
                    } else {
                        &mut item.modifiers[j].max
                    };
                    let mut text = value.map(|v| if v.fract() == 0.0 {
                        format!("{v:.0}")
                    } else {
                        format!("{v:.2}").trim_end_matches('0')
                            .trim_end_matches('.').to_string()
                    }).unwrap_or_default();
                    let edit = egui::TextEdit::singleline(&mut text)
                        .font(inter(11.0))
                        .text_color(col(d::MOD_INPUT_COLOR))
                        .horizontal_align(egui::Align::Center)
                        .margin(egui::Margin::symmetric(2.0, 1.0))
                        .desired_width(d::MOD_INPUT_WIDTH)
                        .hint_text(egui::RichText::new(
                            if is_min { "Min" } else { "Max" })
                            .font(inter(10.0))
                            .color(col(d::ORIGIN_COLOR)));
                    mod_input_visuals(ui);
                    let response = ui.add_sized(
                        [d::MOD_INPUT_WIDTH, input_h], edit);
                    if !last {
                        ui.add_space(d::HYBRID_MOD_STACK_GAP);
                    }
                    if response.has_focus() { *editing = true; }
                    if response.changed() {
                        *value = text.trim().parse().ok();
                        *dirty = true;
                    }
                }
            });
            if is_min { ui.add_space(d::MOD_INPUT_GAP); }
        }
    });
    if toggle {
        let next = !all_enabled;
        for &j in visible_members {
            item.modifiers[j].enabled = next;
        }
        *dirty = true;
        wake_interaction(ui);
    }
    ui.add_space(content_top);
    if extra_top == 0.0 {
        ui.painter().hline(
            egui::Rangef::new(row_left,
                row_left + total - d::PANEL_PADDING_X * 2.0),
            hr_y,
            egui::Stroke::new(1.0_f32, col(d::MOD_BORDER_TOP)));
    }
}
/// .mod grid 18px 1fr 52px 52px gap 8, padding 7/0, border-top,
/// align start. Inputs 52x28, bg #212228, border, centered 12px.
/// One filter row. When `elemental` is set (Elemental DPS
/// row only), the Any/Fire/Cold/Lightning chips render inline
/// in front of the text, and the return value tells
/// the caller a chip was clicked.
fn mod_row(ui: &mut egui::Ui, total: f32,
           m: &mut vaal_core::parser::Modifier, dirty: &mut bool,
           editing: &mut bool,
           origin_texes: &[&egui::TextureHandle],
           mut elemental: Option<&mut vaal_core::parser::PropertyFilter>,
           extra_top: f32)
           -> bool {
    let mut elemental_clicked = false;
    // Approved hover geometry (Leonardo 2026-12-27): the
    // row rect is known before painting, so hover paints
    // its background under checkbox, name and inputs in
    // this same frame, no delay and no sleep. Hover over
    // the Min/Max boxes never expands the name, typing
    // there stays untouched.
    let row_rect = egui::Rect::from_min_size(
        egui::pos2(ui.cursor().left() - 6.0, ui.cursor().top()),
        egui::vec2(total - d::PANEL_PADDING_X * 2.0 + 12.0,
            d::MOD_ROW_H + extra_top));
    let text_rect = egui::Rect::from_min_size(
        egui::pos2(ui.cursor().left() + d::MOD_GRID_CHECK_COL
            + d::MOD_GRID_GAP,
            ui.cursor().top() + d::MOD_PADDING_Y + extra_top),
        egui::vec2(d::mod_text_width(total), d::MOD_INPUT_HEIGHT));
    let inputs_rect = egui::Rect::from_min_size(
        egui::pos2(text_rect.right() + d::MOD_GRID_GAP, text_rect.top()),
        egui::vec2(d::MOD_INPUT_WIDTH * 2.0 + d::MOD_INPUT_GAP,
            d::MOD_INPUT_HEIGHT));
    let pointer_pos = ui.input(|i| i.pointer.hover_pos())
        .filter(|pos| ui.clip_rect().contains(*pos));
    let name_hovered = pointer_pos.is_some_and(|pos| text_rect.contains(pos));
    let row_hovered = pointer_pos.is_some_and(|pos|
        row_rect.contains(pos) && !inputs_rect.contains(pos));
    if row_hovered {
        ui.painter().rect_filled(row_rect, 6.0, col(d::MOD_HOVER_BG));
        ui.painter().rect_stroke(row_rect, 6.0,
            egui::Stroke::new(1.0_f32, col(d::MOD_HOVER_BORDER)));
    } else if m.enabled {
        ui.painter().rect_filled(row_rect, 6.0,
            egui::Color32::from_rgb(0x21, 0x2c, 0x3c));
    }
    ui.add_space(d::MOD_PADDING_Y);
    // The hr sits at the row top; extra_top (first row only)
    // pushes the mod content below it without moving the hr.
    let hr_y = ui.cursor().top() - d::MOD_PADDING_Y + 0.5;
    if extra_top > 0.0 { ui.add_space(extra_top); }
    let mut row_left = ui.cursor().left();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        row_left = ui.cursor().left();
        cell(ui, d::MOD_GRID_CHECK_COL, d::MOD_INPUT_HEIGHT,
            egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.add_space(d::CHECK_MARGIN_TOP);
            if mod_check(ui, &mut m.enabled) { *dirty = true; }
        });
        ui.add_space(d::MOD_GRID_GAP);
        let text_w = d::mod_text_width(total);
        // Compact option B (Leonardo 2026-12-26): one respirando
        // line per modifier, short origin beside the text,
        // tier right after the text, long names elide on the
        // one line at rest and wrap in place on hover.
        // Listings start near mid-overlay
        // instead of below two-line mod rows.
        let special = m.all_origins().iter().any(|o| matches!(o,
            Origin::Fractured | Origin::Forgemark | Origin::Bloodmark | Origin::Breach | Origin::Desecrated | Origin::Essence
            | Origin::Corrupted | Origin::Rune | Origin::Crafted
            | Origin::Enchant));
        // Origin color by priority, not m.origin: a Forgemark or
        // Bloodmark mod must read red in the overlay even when it
        // starts unchecked, never plain fractured yellow
        // (Leonardo 2026-12-25).
        let priority_origin = m.all_origins().into_iter().min_by_key(|o| match o {
            Origin::Forgemark | Origin::Bloodmark => 0,
            Origin::Breach => 1, Origin::Desecrated => 2,
            Origin::Essence => 3, Origin::Fractured => 4,
            Origin::Corrupted => 5, Origin::Crafted => 6,
            Origin::Enchant => 7, Origin::Rune => 8, _ => 9 });
        let rest = if let Some(name) = &m.socketable {
            col(socketables::socketable_color(name))
        } else if special {
            col(d::origin_color(priority_origin.as_ref()
                .map(|o| o.label()).unwrap_or(m.origin.label())))
        } else { col(d::MOD_LINE_COLOR) };
        let is_grants = m.all_origins().iter()
            .any(|o| *o == Origin::GrantsSkill);
        let is_pseudo = m.affix.as_deref() == Some("Pseudo")
            || m.affix.as_deref().is_some_and(|a|
                a.starts_with("Explicit x"));
        // Short origin beside the text, Pseudo included on
        // the Elemental DPS line after its inline chips.
        let origin_short: Option<String> = if is_grants {
            None
        } else if is_pseudo {
            m.affix.clone()
        } else if m.socketable.is_some() {
            Some("Rune".into())
        } else {
            Some(priority_origin.as_ref()
                .map(|o| o.label()).unwrap_or(m.origin.label())
                .to_string())
        };
        let origin_color = match &m.socketable {
            Some(name) => col(socketables::socketable_color(name)),
            None => col(d::origin_color(priority_origin.as_ref()
                .map(|o| o.label()).unwrap_or(m.origin.label()))),
        };
        let grants_icon_w = if is_grants && !origin_texes.is_empty() {
            22.0 } else { 0.0 };
        let origin_icon_w = if origin_short.is_some()
            && !origin_texes.is_empty() { d::ORIGIN_ICON_SLOT } else { 0.0 };
        let origin_w = origin_short.as_ref().map(|s| {
            ui.painter().layout_no_wrap(s.clone(),
                inter(d::ORIGIN_SIZE), origin_color).size().x
                + origin_icon_w + 8.0
        }).unwrap_or(0.0);
        let tier_reserve = if m.tier.is_some() { 34.0 } else { 0.0 };
        let elemental_w = if elemental.is_some() {
            d::ELEMENTAL_CHIPS_GAP_AFTER_TEXT
                + d::elemental_chips_width()
        } else { 0.0 };
        let name_avail = (text_w - tier_reserve - origin_w
            - grants_icon_w - elemental_w).max(40.0);
        // All mods at 14px mod font, a long name truncates on
        // overflow instead of shrinking (Leonardo 2026-12-26).
        let fit_size = d::MOD_FONT_SIZE;
        let full_w = ui.fonts(|f| f.layout_job(mod_line_job_sized(
            &m.name, col(d::MOD_VAL_COLOR), rest, fit_size))).size().x;
        let truncated = full_w > name_avail;
        let expanded = d::mod_hover_expands(truncated, name_hovered);
        let mut job = mod_line_job_sized(&m.name,
            col(d::MOD_VAL_COLOR), rest, fit_size);
        // Expanded, origin and tier hide under the second
        // line, so the name may use their room. Row height
        // never grows and the next mod never moves.
        job.wrap.max_width = if expanded {
            (text_w - grants_icon_w - elemental_w).max(40.0)
        } else { name_avail };
        job.wrap.max_rows = if expanded { 2 } else { 1 };
        job.wrap.break_anywhere = false;
        let galley = ui.fonts(|f| f.layout_job(job));
        let name_h = d::MOD_INPUT_HEIGHT;
        // Every row is one line now, Elemental DPS included:
        // its shrunk chips sit inline in front of the text.
        let mod_h = name_h;
        let name_click_w = if elemental.is_some() {
            galley.size().x + 4.0
        } else { text_w };
        // Clicking the mod name toggles its checkbox, no need
        // to aim at the small box (Leonardo 2026-12-25).
        let name_clicked = cell(ui, text_w, mod_h,
            egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let (click_rect, name_resp) = ui.allocate_exact_size(
                egui::vec2(name_click_w, name_h), egui::Sense::click());
            let rect = egui::Rect::from_min_size(click_rect.min,
                egui::vec2(text_w, name_h));
            let name_resp = pointer(name_resp);
            // No tooltip (Leonardo 2026-12-27): a truncated
            // name shows its remainder in the row itself.
            if grants_icon_w > 0.0 {
                if let Some(tex) = origin_texes.first() {
                    draw_image_fit(ui, egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + 9.0, rect.center().y),
                        egui::vec2(18.0, 18.0)), tex);
                }
            }
            ui.painter().galley(
                egui::pos2(rect.min.x + grants_icon_w,
                    if expanded {
                        row_rect.center().y - galley.size().y / 2.0
                    } else {
                        rect.center().y - galley.size().y / 2.0
                    }),
                galley.clone(), rest);
            if !expanded { if let Some(tier) = m.tier {
                let end_x = rect.min.x + grants_icon_w
                    + galley.rows.last().map(|r| r.rect.max.x)
                        .unwrap_or(galley.size().x);
                let (fill, text, outline) = d::tier_style(tier);
                let (tier_letter, tier_digit, tw) = tier_galleys(ui,
                    tier, d::TIER_FONT_SIZE, col(text), 0.0);
                let chip = egui::Rect::from_center_size(
                    egui::pos2(end_x + 6.0
                        + (tw + d::TIER_PADDING_X * 2.0) / 2.0,
                        rect.center().y),
                    egui::vec2(tw + d::TIER_PADDING_X * 2.0, 15.0));
                if let Some(bg) = fill { ui.painter().rect_filled(chip, 3.0, col(bg)); }
                if let Some(line_c) = outline {
                    ui.painter().rect_stroke(chip, 3.0,
                        egui::Stroke::new(1.0_f32, col(line_c)));
                }
                paint_tier_galleys(ui, chip.center().x - tw / 2.0,
                    chip.center().y, tier_letter, tier_digit, 0.0,
                    col(text));
            } }
            if !expanded { if let Some(short) = &origin_short {
                // Short origin in a fixed right slot of the
                // text column, icon before it when the mod
                // carries origin art, all on the name line.
                let mut x = rect.max.x - origin_w + 8.0;
                if origin_icon_w > 0.0 {
                    if let Some(tex) = origin_texes.first() {
                        draw_image_fit(ui, egui::Rect::from_center_size(
                            egui::pos2(x + 7.0, rect.center().y),
                            egui::vec2(d::ORIGIN_ICON_SIZE, d::ORIGIN_ICON_SIZE)), tex);
                    }
                    x += origin_icon_w;
                }
                let og = ui.painter().layout_no_wrap(short.clone(),
                    inter(d::ORIGIN_SIZE), origin_color);
                ui.painter().galley(
                    egui::pos2(x, rect.center().y - og.size().y / 2.0),
                    og, origin_color);
            } }
            if let Some(pf) = elemental.as_deref_mut() {
                // Shrunk chips inline in front of the text on
                // the same line, Pseudo origin after them in
                // its right slot (Leonardo 2026-12-26).
                let chips_origin = egui::pos2(
                    rect.min.x + galley.size().x
                        + d::ELEMENTAL_CHIPS_GAP_AFTER_TEXT,
                    rect.center().y - d::ELEMENTAL_CHIP_HEIGHT / 2.0);
                if elemental_dps_chips(ui, chips_origin, pf,
                                       dirty, editing) {
                    elemental_clicked = true;
                }
            }
            pressed_down(ui, &name_resp)
        });
        if name_clicked { m.enabled = !m.enabled; *dirty = true; wake_interaction(ui); }
        ui.add_space(d::MOD_GRID_GAP);
        if m.value.is_none() {
            // No numeric roll: no Min/Max boxes (Leonardo).
            ui.add_space(d::MOD_INPUT_WIDTH * 2.0 + d::MOD_INPUT_GAP);
            return;
        }
        for (value, hint) in [(&mut m.min, "Min"), (&mut m.max, "Max")] {
            // APS/Crit property mins carry decimals (1.25),
            // integer rolls stay clean (505).
            let mut text = value.map(|v| if v.fract() == 0.0 {
                format!("{v:.0}")
            } else {
                format!("{v:.2}").trim_end_matches('0')
                    .trim_end_matches('.').to_string()
            }).unwrap_or_default();
            let edit = egui::TextEdit::singleline(&mut text)
                .font(inter(d::MOD_INPUT_FONT_SIZE))
                .text_color(col(d::MOD_INPUT_COLOR))
                .horizontal_align(egui::Align::Center)
                .margin(egui::Margin::symmetric(
                    d::MOD_INPUT_PADDING_X, d::MOD_INPUT_PADDING_Y))
                .desired_width(d::MOD_INPUT_WIDTH)
                .hint_text(egui::RichText::new(hint).font(inter(d::MOD_SECONDARY_SIZE)).color(col(d::ORIGIN_COLOR)));
            // Exact input colors, no hover effect.
            mod_input_visuals(ui);
            let response = ui.add_sized([d::MOD_INPUT_WIDTH, d::MOD_INPUT_HEIGHT], edit);
            if response.has_focus() { *editing = true; }
            if response.changed() {
                *value = text.trim().parse().ok();
                *dirty = true;
            }
            if hint == "Min" { ui.add_space(d::MOD_INPUT_GAP); }
        }
    });
    ui.add_space(d::MOD_PADDING_Y);
    // No hr above the first modifier row, under the
    // Pseudo/Base item tabs (Leonardo 2026-12-26): extra_top
    // only marks that first row, dividers between the
    // remaining rows stay.
    if extra_top == 0.0 {
        ui.painter().hline(
            egui::Rangef::new(row_left, row_left + total - d::PANEL_PADDING_X * 2.0),
            hr_y,
            egui::Stroke::new(1.0_f32, col(d::MOD_BORDER_TOP)));
    }
    elemental_clicked
}
/// Approved clean update progress (Leonardo 2026-12-25):
/// Downloading left, percent right in gold, 6px rounded track
/// with gold fill, MB count below. Replaces the stock egui
/// ProgressBar. Font unchanged.
fn clean_progress(ui: &mut egui::Ui, done: u64, total: u64) {
    clean_progress_state(ui, done, total, false);
}
fn clean_progress_state(ui: &mut egui::Ui, done: u64, total: u64, installing: bool) {
    let frac = if installing { 1.0 }
        else { (done as f32 / total.max(1) as f32).clamp(0.0, 1.0) };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.label(txt(if installing { "Installing update and restarting..." } else { "Downloading" },
            16.0, SETTINGS_TEXT));
        if !installing {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(bold(&format!("{:.0}%", frac * 100.0), 18.0, SETTINGS_GOLD));
            });
        }
    });
    ui.add_space(8.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 3.0, egui::Color32::from_rgb(0x14, 0x1a, 0x26));
    if frac > 0.0 {
        let fill = egui::Rect::from_min_size(rect.min,
            egui::vec2((rect.width() * frac).max(6.0), 6.0));
        ui.painter().rect_filled(fill, 3.0,
            if installing { SETTINGS_SUCCESS } else { SETTINGS_GOLD });
    }
    if !installing {
        ui.add_space(8.0);
        ui.label(txt(&format!("{} of {}",
            format_mb(done), format_mb(total)), 14.0, SETTINGS_MUTED));
    }
}
fn format_mb(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 10.0 { format!("{mb:.1} MB") } else { format!("{mb:.2} MB") }
}
/// Listed age always reads with ago and breathing room before
/// it: 20h  ago (Leonardo v0.1.91, spacing v0.1.92).
/// Floor, never round (Leonardo 2026-12-25, Woe Beads): EE2
/// shows 1h for a 1h36m listing and 6h for 6h40m; rounding
/// read 2h and 7h, looking like a timezone shift. The indexed
/// timestamp is UTC and now is unix time, no timezone math.
fn age_text(age_minutes: f64) -> String {
    let age = age_minutes.max(0.0);
    if age < 60.0 { format!("{:.0}m  ago", age.floor()) }
    else if age < 1440.0 { format!("{:.0}h  ago", (age / 60.0).floor()) }
    else { format!("{:.0}d  ago", (age / 1440.0).floor()) }
}
/// Paint text so the visible glyph box, not the font line box,
/// is centered on center_y. Alegreya SC line leading made every
/// price look fallen below its currency image even when the
/// galley box was centered (Leonardo screenshots 2026-12-25).
fn paint_galley_centered_y(ui: &egui::Ui, x: f32, center_y: f32,
                           galley: std::sync::Arc<egui::Galley>,
                           color: egui::Color32) {
    let glyph_center = if galley.mesh_bounds.is_finite()
        && galley.mesh_bounds.height() > 0.0 {
        galley.mesh_bounds.center().y
    } else { galley.size().y / 2.0 };
    ui.painter().galley(egui::pos2(x, center_y - glyph_center),
        galley, color);
}
/// Verisium price as one measured job: amount in Cinzel
/// at price size, short currency name in Alegreya beside
/// it, one baseline through the mixed number shift, so
/// icon, number and name never sit on different heights
/// (Leonardo 2026-12-27: 5.05 Exalted read decentralized).
fn verisium_price_job(amount: f64, currency: &str)
    -> egui::text::LayoutJob {
    // Amount glyphs baseline at their font size, name
    // glyphs at theirs: the amount section line height
    // grows by twice the size difference so valign Center
    // lands both baselines on the same line.
    let name_line_h = d::VERISIUM_PRICE_NAME_SIZE
        * d::LINE_HEIGHT_NORMAL;
    let amount_line_h = name_line_h
        + 2.0 * (d::VERISIUM_PRICE_FONT
            - d::VERISIUM_PRICE_NAME_SIZE);
    let mut job = egui::text::LayoutJob::default();
    job.append(&format_amount(amount), 0.0, egui::TextFormat {
        font_id: numbers_font(d::VERISIUM_PRICE_FONT),
        color: col(d::PRICE_MAIN_COLOR),
        line_height: Some(amount_line_h),
        valign: egui::Align::Center,
        extra_letter_spacing: 0.3,
        ..Default::default() });
    job.append(&format!(" {}", currency_name(currency)), 0.0,
        egui::TextFormat {
            font_id: inter_bold(d::VERISIUM_PRICE_NAME_SIZE),
            color: col(d::PRICE_MAIN_COLOR),
            line_height: Some(name_line_h),
            valign: egui::Align::Center,
            extra_letter_spacing: 0.3,
            ..Default::default() });
    job
}
/// Verisium reward name measured to fit: shrink one step
/// at a time down to the minimum size, then wrap to two
/// lines. The full name always shows, never an ellipsis
/// cutting Warding Rune of Reinforcement (Leonardo).
fn verisium_name_galley(ctx: &egui::Context, label: &str,
                        width: f32) -> std::sync::Arc<egui::Galley> {
    for size in [d::VERISIUM_NAME_MAX_SIZE, 15.0,
                 d::VERISIUM_NAME_WRAP_SIZE,
                 d::VERISIUM_NAME_MIN_SIZE] {
        let galley = ctx.fonts(|f| f.layout_job(mixed_number_job(
            label, inter_bold(size), col(d::APP_TEXT), 0.3)));
        if galley.size().x <= width { return galley; }
    }
    for size in [d::VERISIUM_NAME_WRAP_SIZE,
                 d::VERISIUM_NAME_MIN_SIZE] {
        let mut job = mixed_number_job(
            label, inter_bold(size), col(d::APP_TEXT), 0.3);
        job.wrap.max_width = width;
        job.wrap.max_rows = 2;
        let galley = ctx.fonts(|f| f.layout_job(job));
        if galley.rows.len() <= 2
            && galley.size().x <= width + 0.5 {
            return galley;
        }
    }
    let mut job = mixed_number_job(
        label, inter_bold(d::VERISIUM_NAME_MIN_SIZE),
        col(d::APP_TEXT), 0.3);
    job.wrap.max_width = width;
    ctx.fonts(|f| f.layout_job(job))
}
/// Label whose visible glyphs center in a fixed-height row,
/// for text sitting beside a currency image.
fn centered_label(ui: &mut egui::Ui, text: &str, font: egui::FontId,
                  color: egui::Color32, height: f32) {
    let galley = ui.fonts(|f| f.layout_job(mixed_number_job(
        text, font, color, 0.0)));
    let width = galley.size().x;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, height.max(galley.mesh_bounds.height())),
        egui::Sense::hover());
    paint_galley_centered_y(ui, rect.left(), rect.center().y, galley, color);
}
/// Parenthetical conversion painted as one plain Inter
/// Medium galley. Never mixed_number_job: that would split
/// its digits back into Cinzel, and Leonardo approved Inter
/// Medium for parentheses, number and currency alike.
fn conversion_label(ui: &mut egui::Ui, text: &str, height: f32) {
    let color = col(d::CONVERSION_COLOR);
    let galley = ui.painter().layout_no_wrap(text.to_string(),
        conversion_font(d::CONVERSION_FONT_SIZE), color);
    let width = galley.size().x;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, height.max(galley.mesh_bounds.height())),
        egui::Sense::hover());
    paint_galley_centered_y(ui, rect.left(), rect.center().y,
                            galley, color);
}
/// Listed time painted one inset inside the right edge of
/// its cell, vertically centered on the row: every age ends
/// on one straight line under the Listed header, whatever
/// its text width, and "ago" stays inside the table row
/// instead of crossing its edge (Leonardo 2026-12-26).
/// Digits stay Cinzel SemiBold a step smaller than letters.
fn age_label_right(ui: &mut egui::Ui, age_minutes: f64, height: f32) {
    let galley = ui.fonts(|f| f.layout_job(mixed_number_job_sized(
        &age_text(age_minutes), inter_bold(d::LISTING_FONT_SIZE),
        col(d::LISTING_AGE_COLOR),
        d::LISTING_FONT_SIZE * d::LETTER_SPACING_EM,
        d::LISTING_AGE_NUMBER_SIZE)));
    let width = galley.size().x;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width + d::LISTING_AGE_RIGHT_INSET,
            height.max(galley.mesh_bounds.height())),
        egui::Sense::hover());
    paint_galley_centered_y(ui,
        rect.right() - d::LISTING_AGE_RIGHT_INSET - width,
        rect.center().y, galley, col(d::LISTING_AGE_COLOR));
}
/// Icon, amount, non-Divine currency name, exact flex gap.
fn money_row(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>,
             amount: f64, currency: &str, icon_size: f32,
             font_size: f32, color: egui::Color32, gap: f32,
             show_name: bool, name_size: f32, force_name: bool) {
    // Exact rect, image and every text centered on the same
    // center line (Leonardo 2026-12-25: header and currency
    // text fell below the currency image). egui horizontal
    // top-aligns, and small-caps line leading drops glyphs.
    let amount_galley = ui.painter().layout_no_wrap(
        format_amount(amount), inter_xbold(font_size), color);
    let name_galley = if show_name {
        // force_name writes Divine too (Suggested header,
        // approved mockup); other rows keep the label rule.
        let label = if force_name {
            Some(currency_name(currency))
        } else { currency_label(currency) };
        label.map(|name| ui.painter()
            .layout_no_wrap(name, inter_bold(name_size), color))
    } else { None };
    let mut width = amount_galley.size().x;
    if tex.is_some() { width += icon_size + gap; }
    if let Some(g) = &name_galley { width += gap + g.size().x; }
    let height = icon_size.max(amount_galley.size().y)
        .max(name_galley.as_ref().map(|g| g.size().y).unwrap_or(0.0));
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, height), egui::Sense::hover());
    let mut x = rect.left();
    if let Some(tex) = tex {
        draw_image_fit(ui, egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - icon_size / 2.0),
            egui::vec2(icon_size, icon_size)), tex);
        x += icon_size + gap;
    }
    let amount_w = amount_galley.size().x;
    paint_galley_centered_y(ui, x, rect.center().y, amount_galley, color);
    x += amount_w;
    if let Some(g) = name_galley {
        x += gap;
        paint_galley_centered_y(ui, x, rect.center().y, g, color);
    }
}
/// Compare panel, approved design: two cards side by side with
/// art, name, base/ilvl, listing price+status on one line in its
/// card header, aligned modifier rows with shared height, tier
/// chips and card spacing. Not a plain table (Leonardo).
#[allow(clippy::too_many_arguments)]
/// Diff suffix shown after the listing mod, shared by the
/// renderer and both height estimates so a wrapped diff can
/// never outgrow its row.
#[derive(Clone, Copy, PartialEq)]
enum QuickAction { None, Travel, Close }

/// Centered stat lines under the category, shared by the
/// renderer and the dynamic height estimate so they can
/// never drift. Waystone map stats, gem level quality and
/// sockets, currency stack, gear quality sockets total.
/// Tablet uses remaining is the Implicit mod row itself.
/// Quick view scope approved by Leonardo 2027-01-01:
/// gear, waystone, tablet, gem and fragment only. Currency
/// has no quick view and never opens one. Fragment keeps
/// its panel even though it prices through exchange.
fn quick_view_allowed(item: &vaal_core::parser::Item) -> bool {
    if vaal_core::parser::is_fragment_key_class(&item.item_class) {
        return true;
    }
    if item.is_gem() { return true; }
    !trade::is_currency_item(item)
}
fn quick_stat_lines(compare: &CompareData) -> Vec<String> {
    let li = &compare.listing.item;
    let class = compare.item.item_class.trim();
    let prop = |names: &[&str]| li.properties.iter()
        .find(|p| p.split_once(':').is_some_and(|(n, _)|
            names.iter().any(|w| n.trim().eq_ignore_ascii_case(w))))
        .cloned();
    if class == "Waystones" {
        // Godless Compass shape (Leonardo 2026-12-27):
        // Tier 15, Monster Level 79, Revives 0, Rarity 13,
        // Pack 24, Effectiveness 28, Drop Chance 85.
        let mut out = Vec::new();
        if let Some(t) = compare.item.waystone_tier {
            out.push(format!("Waystone Tier: {t}"));
        }
        for names in [&["Monster Level"][..],
            &["Revives Available", "Revives"][..],
            &["Item Rarity"][..],
            &["Monster Pack Size", "Pack Size"][..],
            &["Monster Effectiveness"][..],
            &["Waystone Drop Chance", "Drop Chance"][..]] {
            if let Some(p) = prop(names) {
                if !out.iter().any(|o| o == &p) { out.push(p); }
            }
        }
        return out;
    }
    if compare.item.is_gem() {
        let mut out = Vec::new();
        if let Some(l) = li.gem_level() {
            out.push(format!("Level: {l}"));
        }
        if let Some(q) = li.gem_quality() {
            out.push(format!("Quality: +{q}%"));
        }
        if let Some(n) = li.gem_sockets() {
            out.push(format!("Gem Sockets: {n}"));
        }
        return out;
    }
    if vaal_core::parser::is_fragment_key_class(&compare.item.item_class) {
        let mut out = Vec::new();
        if let Some(p) = prop(&["Stack Size"]) { out.push(p); }
        let stock = compare.listing.stock;
        if stock > 0.0 {
            out.push(format!("Stock x{stock:.0}"));
        }
        return out;
    }
    if matches!(class, "Tablets" | "Tablet") {
        return Vec::new();
    }
    let mut sub: Vec<String> = Vec::new();
    if let Some(q) = li.properties.iter()
        .find(|p| p.to_lowercase().starts_with("quality")) {
        sub.push(q.clone());
    }
    let socket_total = li.physical_sockets();
    if socket_total > 0 {
        sub.push(format!("Sockets {socket_total}"));
    }
    if let Some(total) = li.total_info_line(class) {
        sub.push(total);
    }
    sub
}
fn quick_category(item_class: &str) -> String {
    trade::category_label(item_class)
}
/// Paint origin for a halign Center galley. egui centers
/// such a galley on x zero: rect is minus half width to
/// plus half width, not zero to width. Subtracting half
/// the width again shifted every line left by half its
/// width and the center clip cut the start (Torment
/// Spire v0.4.135, Additional, Level, Damage clipped).
fn quick_galley_pos(rect: egui::Rect, galley: &egui::Galley)
    -> egui::Pos2 {
    egui::pos2(rect.center().x - galley.rect.center().x,
        rect.center().y - galley.rect.center().y)
}
fn quick_centered(ui: &mut egui::Ui, width: f32, height: f32,
                  text: &str, font: egui::FontId, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, height), egui::Sense::hover());
    // One line, always: measure the unwrapped glyphs and
    // shrink the font by the exact fit factor. The old
    // wrap width plus a 0.7 scale floor let a long plaque
    // name wrap onto a second line inside its fixed band
    // and paint over the base below it (Exceptional
    // Engraved Bracers, Leonardo 2027-01-02). No wrap and
    // no floor above the fit factor means name and base
    // each stay in their own band for every item type.
    let layout = |scale: f32| {
        let f = egui::FontId::new(font.size * scale, font.family.clone());
        let mut job = mixed_number_job(text, f, color, 0.6);
        job.wrap.max_width = f32::INFINITY;
        job.halign = egui::Align::Center;
        ui.fonts(|f| f.layout_job(job))
    };
    let mut galley = layout(1.0);
    if galley.size().x > width {
        let mut scale = d::quick_plaque_fit_scale(galley.size().x, width);
        galley = layout(scale);
        // Letter spacing does not shrink with the font, so
        // a second exact pass closes any small remainder.
        if galley.size().x > width {
            scale *= d::quick_plaque_fit_scale(galley.size().x, width);
            galley = layout(scale);
        }
    }
    let pos = quick_galley_pos(rect, &galley);
    ui.painter().with_clip_rect(rect).galley(pos, galley, color);
}
fn quick_tooltip(resp: egui::Response, title: &str, body: Option<&str>) {
    if !resp.hovered() { return; }
    let title = title.to_string();
    let body = body.map(str::to_string);
    resp.on_hover_ui(|ui| {
        ui.set_max_width(250.0);
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.label(bold(&title, 14.0, egui::Color32::WHITE));
        if let Some(body) = &body {
            ui.add_space(3.0);
            ui.label(txt(body, 13.0, col((0x9f, 0xd8, 0xff))));
        }
    });
}
/// Mod text job: letters in origin color, value white Cinzel,
/// roll range Inter Medium white with no space inside.
/// Value, range and letters share ONE baseline, solved
/// from the real font ascents in the egui layout: glyph
/// baseline is font ascent plus half of max row height
/// minus section line height. Measured 2026-12-27 at
/// scale 1, letters 15.5 Alegreya baseline 15.65, Cinzel
/// value 14 ascent 13.66, Inter range 13 ascent 12.59,
/// so value line height is the letter line height minus
/// 3.97 and range minus 6.11. The old optical center
/// shift put value baseline at 17, range at 14 and
/// letters at 16, numbers flying (Leonardo Torment).
fn quick_mod_job(text: &str, color: egui::Color32, width: f32)
    -> egui::text::LayoutJob {
    quick_mod_job_sized(text, color, width, 1.0)
}
fn quick_mod_job_sized(text: &str, color: egui::Color32, width: f32,
                       scale: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    job.halign = egui::Align::Center;
    let letter_size = 15.5 * scale;
    let line_h = letter_size * d::LINE_HEIGHT_NORMAL;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            let start = i;
            while i < chars.len() && chars[i] != ')' { i += 1; }
            if i < chars.len() { i += 1; }
            let seg: String = chars[start..i].iter().collect();
            job.append(&seg, 0.0, egui::TextFormat {
                font_id: conversion_font(13.0 * scale),
                color: col((0xe2, 0xe8, 0xf2)),
                // Same baseline as the letters, solved
                // from the Inter ascent above.
                line_height: Some(line_h - 6.11 * scale),
                valign: egui::Align::Center,
                ..Default::default() });
        } else if chars[i].is_ascii_digit()
            || ((chars[i] == '+' || chars[i] == '-')
                && chars.get(i + 1).map(|c| c.is_ascii_digit()).unwrap_or(false)) {
            let start = i;
            if chars[i] == '+' || chars[i] == '-' { i += 1; }
            while i < chars.len() && (chars[i].is_ascii_digit()
                || chars[i] == '.' || chars[i] == ',') { i += 1; }
            if i < chars.len() && chars[i] == '%' { i += 1; }
            let seg: String = chars[start..i].iter().collect();
            job.append(&seg, 0.0, egui::TextFormat {
                font_id: numbers_font(14.0 * scale),
                color: egui::Color32::WHITE,
                // Same baseline as the letters, solved
                // from the Cinzel ascent above.
                line_height: Some(line_h - 3.97 * scale),
                valign: egui::Align::Center,
                extra_letter_spacing: 0.4,
                ..Default::default() });
        } else {
            let start = i;
            while i < chars.len() && chars[i] != '('
                && !chars[i].is_ascii_digit()
                && !((chars[i] == '+' || chars[i] == '-')
                    && chars.get(i + 1)
                        .map(|c| c.is_ascii_digit()).unwrap_or(false)) {
                i += 1;
            }
            let seg: String = chars[start..i].iter().collect();
            job.append(&seg, 0.0, egui::TextFormat {
                font_id: inter(letter_size), color,
                line_height: Some(line_h),
                valign: egui::Align::Center,
                extra_letter_spacing: 0.4,
                ..Default::default() });
        }
    }
    job
}
/// Continuous vertical gold gradient inside the rounded
/// Go to Hideout button: one mesh, perimeter vertices
/// colored by height, fan through the center. No stacked
/// bands, so no seam line can cross the button.
fn paint_quick_hideout_gradient(painter: &egui::Painter,
                                rect: egui::Rect) {
    let radius = 6.0f32.min(rect.height() / 2.0);
    let color_at = |y: f32| {
        let t = ((y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (a as f32
            + (b as f32 - a as f32) * t).round() as u8;
        egui::Color32::from_rgb(
            mix(d::QUICK_HIDEOUT_TOP.0, d::QUICK_HIDEOUT_BOTTOM.0),
            mix(d::QUICK_HIDEOUT_TOP.1, d::QUICK_HIDEOUT_BOTTOM.1),
            mix(d::QUICK_HIDEOUT_TOP.2, d::QUICK_HIDEOUT_BOTTOM.2))
    };
    let mut points = Vec::new();
    for (cx, cy, start) in [
        (rect.right() - radius, rect.top() + radius, -90.0f32),
        (rect.right() - radius, rect.bottom() - radius, 0.0),
        (rect.left() + radius, rect.bottom() - radius, 90.0),
        (rect.left() + radius, rect.top() + radius, 180.0)] {
        for step in 0..=6 {
            let a = (start + step as f32 * 15.0).to_radians();
            points.push(egui::pos2(cx + radius * a.cos(),
                cy + radius * a.sin()));
        }
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center().y));
    for point in &points {
        mesh.colored_vertex(*point, color_at(point.y));
    }
    for i in 0..points.len() {
        let j = (i + 1) % points.len();
        mesh.add_triangle(0, 1 + i as u32, 1 + j as u32);
    }
    painter.add(egui::Shape::mesh(mesh));
}
fn quick_panel(ui: &mut egui::Ui, compare: &CompareData,
               league: &str, divine_rate: f64,
               logo_tex: &Option<egui::TextureHandle>,
               divine_tex: &Option<egui::TextureHandle>,
               exalted_tex: &Option<egui::TextureHandle>,
               listing_tex: &Option<egui::TextureHandle>,
               currency_tex: &Option<egui::TextureHandle>,
               socketable_texes: &std::collections::HashMap<String, egui::TextureHandle>,
               skill_descriptions: &std::collections::HashMap<String, String>,
               conversion: &Option<String>,
               can_travel: bool, travel_in_flight: bool,
               travel_status: &str, listing_is_own: bool) -> QuickAction {
    let mut action = QuickAction::None;
    let listing = &compare.listing;
    let li = &listing.item;
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let rarity_raw = if li.rarity.is_empty() {
        compare.item.rarity.clone()
    } else { li.rarity.clone() };
    let rarity = {
        let lower = rarity_raw.trim().to_lowercase();
        let mut chars = lower.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>()
                + chars.as_str(),
            None => String::new(),
        }
    };
    let name_color = col(d::rarity_name_color(&rarity));
    let name = if !li.name.is_empty() { li.name.clone() }
        else if !li.base.is_empty() { li.base.clone() }
        else { compare.item.name.clone() };
    let base = if li.base.is_empty() { compare.item.base.clone() }
        else { li.base.clone() };
    // Reserve fixed bands first, paint them AFTER the scroll
    // middle: scroll content (item art, mods) must stay under
    // the header plaque and footer, never paint over them
    // while scrolling (Leonardo Ryslatha screenshot).
    let (top_rect, _) = ui.allocate_exact_size(
        egui::vec2(total_w, d::QUICK_TOP_H), egui::Sense::hover());
    let (plaque_rect, _) = ui.allocate_exact_size(
        egui::vec2(total_w, d::QUICK_PLAQUE_H), egui::Sense::hover());
    // Footer fixed, middle scrolls when mods do not fit.
    let middle_h = (total_h - d::QUICK_TOP_H - d::QUICK_PLAQUE_H
        - d::QUICK_FOOTER_H).max(120.0);
    let (middle_rect, _) = ui.allocate_exact_size(
        egui::vec2(total_w, middle_h), egui::Sense::hover());
    let mut middle = ui.new_child(egui::UiBuilder::new()
        .max_rect(middle_rect)
        .layout(egui::Layout::top_down(egui::Align::Min)));
    middle.spacing_mut().item_spacing = egui::Vec2::ZERO;
    middle.set_clip_rect(middle_rect);
    egui::ScrollArea::vertical().auto_shrink([false, false])
        .id_salt(("quick-scroll", compare.open_seq,
            &compare.listing.id))
        .show(&mut middle, |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let w = ui.available_width();
        ui.add_space(14.0);
        // Reference frame body: art left, meta right, chips
        // below. Sockets fit the final rendered art rect.
        {
            let art_h = d::quick_art_height(&compare.item.item_class);
            let (row, _) = ui.allocate_exact_size(
                egui::vec2(w, art_h), egui::Sense::hover());
            let art = egui::Rect::from_min_size(
                egui::pos2(row.left() + d::QUICK_BODY_PAD_X, row.top()),
                egui::vec2(d::QUICK_ART_W, art_h));
            ui.painter().rect_filled(art, 6.0, col((0x0a, 0x0e, 0x14)));
            ui.painter().rect_stroke(art, 6.0,
                egui::Stroke::new(1.0_f32, col((0x2c, 0x36, 0x46))));
            // Final rendered art rect after fit, the exact
            // rect sockets are centered on.
            let fitted = if let Some(tex) = listing_tex {
                let box_rect = art.shrink2(egui::vec2(7.0, 6.0));
                let [tw, th] = tex.size();
                let scale = if tw > 0 && th > 0 {
                    (box_rect.width() / tw as f32)
                        .min(box_rect.height() / th as f32)
                } else { 0.0 };
                let rect = egui::Rect::from_center_size(
                    box_rect.center(),
                    egui::vec2(tw as f32 * scale, th as f32 * scale));
                draw_image_fit(ui, box_rect, tex);
                rect
            } else { art.shrink2(egui::vec2(7.0, 6.0)) };
            let socket_count = li.physical_sockets().min(6);
            for (idx, (fx, fy, size)) in d::quick_socket_geometry(
                socket_count, fitted.width(), fitted.height())
                .into_iter().enumerate() {
                let center = egui::pos2(
                    fitted.left() + fx * fitted.width(),
                    fitted.top() + fy * fitted.height());
                let circle = egui::Rect::from_center_size(
                    center, egui::vec2(size, size));
                let rune = li.socketed.get(idx);
                let border = if rune.is_some() {
                    col((0xe8, 0xc1, 0x5a))
                } else { col((0x9a, 0xa7, 0xba)) };
                ui.painter().circle_filled(center, size / 2.0,
                    egui::Color32::from_rgba_unmultiplied(
                        0x11, 0x18, 0x27, 235));
                ui.painter().circle_stroke(center, size / 2.0,
                    egui::Stroke::new(2.0_f32, border));
                if let Some(name) = rune {
                    if let Some(tex) = socketable_texes.get(
                        &socketables::canonical_socketable_name(name)) {
                        draw_image_fit(ui, circle.shrink(2.0), tex);
                    } else {
                        // Filled rune without resolved art:
                        // solid disc, never hollow empty look.
                        let disc = col(socketables::socketable_color(name));
                        ui.painter().circle_filled(center,
                            size / 2.0 - 3.0, disc);
                        ui.painter().circle_filled(center, 3.5,
                            egui::Color32::from_rgba_unmultiplied(
                                0x10, 0x17, 0x22, 230));
                    }
                }
                let resp = ui.interact(circle,
                    ui.id().with(("quick-rune", idx)),
                    egui::Sense::hover());
                quick_tooltip(resp,
                    rune.map(String::as_str).unwrap_or("Empty Socket"),
                    None);
            }
            // Meta right of the art.
            let meta_x = art.right() + 18.0;
            let meta_w = (row.right() - d::QUICK_BODY_PAD_X - meta_x)
                .max(80.0);
            let mut meta_lines: Vec<String> = Vec::new();
            let category = quick_category(&compare.item.item_class);
            let mut cat = category.clone();
            if let Some(ilvl) = li.item_level.or(compare.item.item_level) {
                cat = format!("{cat} \u{b7} Item Level {ilvl}");
            }
            meta_lines.push(cat);
            meta_lines.extend(quick_stat_lines(compare));
            if !li.requirements.is_empty() {
                meta_lines.push(format!("Requires {}",
                    li.requirements.join(", ")));
            }
            let mut y = row.top() + 16.0;
            for line in &meta_lines {
                let galley = ui.fonts(|f| f.layout_job(
                    mixed_number_job(line, inter(15.0),
                        col((0xc8, 0xcf, 0xda)), 0.5)));
                let clip = egui::Rect::from_min_size(
                    egui::pos2(meta_x, y - 10.0),
                    egui::vec2(meta_w, 20.0));
                ui.painter().with_clip_rect(clip).galley(
                    egui::pos2(meta_x,
                        y - galley.mesh_bounds.center().y),
                    galley, col((0xc8, 0xcf, 0xda)));
                y += 22.0;
                if y > row.bottom() - 8.0 { break; }
            }
            // Grants Skill icon in the meta column, hover
            // shows what the skill does. Official art only.
            if let Some(grant) = li.grants.first() {
                let skill_name = skills::granted_skill_name_from_line(grant)
                    .unwrap_or_else(|| grant.clone());
                let title = grant.strip_prefix("Grants Skill: ")
                    .unwrap_or(grant).to_string();
                if let Some(tex) = socketable_texes.get(&skill_name) {
                    let icon_rect = egui::Rect::from_min_size(
                        egui::pos2(meta_x, (y + 2.0)
                            .min(row.bottom() - d::QUICK_SKILL_ICON)),
                        egui::vec2(d::QUICK_SKILL_ICON,
                            d::QUICK_SKILL_ICON));
                    ui.painter().rect_filled(icon_rect, 6.0,
                        col(d::FIELD_BG));
                    ui.painter().rect_stroke(icon_rect, 6.0,
                        egui::Stroke::new(1.0_f32,
                            col((0x7a, 0xb8, 0xd9))));
                    draw_image_fit(ui, icon_rect.shrink(3.0), tex);
                    let resp = ui.interact(icon_rect,
                        ui.id().with("quick-skill"), egui::Sense::hover());
                    quick_tooltip(resp, &title,
                        skill_descriptions.get(&skill_name)
                            .map(String::as_str));
                }
            }
        }
        ui.add_space(14.0);
        // Chips left aligned, rarity border only.
        {
            let mut chips: Vec<(String, egui::Color32, egui::Color32)> =
                Vec::new();
            if !rarity.is_empty() && rarity != "Currency" {
                chips.push((rarity.clone(), name_color, name_color));
            }
            let fragment = vaal_core::parser::is_fragment_key_class(
                &compare.item.item_class);
            if !fragment {
                chips.push((if li.identified { "Identified".into() }
                    else { "Unidentified".into() },
                    col((0x3a, 0x46, 0x5a)), col((0xc8, 0xcf, 0xda))));
                chips.push((if li.corrupted { "Corrupted".into() }
                    else { "Not Corrupted".into() },
                    col((0x3a, 0x46, 0x5a)),
                    if li.corrupted { col(d::CHIP_CORRUPT_COLOR) }
                    else { col((0xc8, 0xcf, 0xda)) }));
            }
            if li.mirrored {
                chips.push(("Mirrored".into(),
                    col((0x3a, 0x46, 0x5a)), col((0xc8, 0xcf, 0xda))));
            }
            if li.sanctified {
                chips.push(("Sanctified".into(),
                    col((0x3a, 0x46, 0x5a)), col((0xc8, 0xcf, 0xda))));
            }
            let runes = li.socketed.len();
            if runes > 0 || li.physical_sockets() > 0 {
                let empty = li.physical_sockets().max(runes as u32)
                    .saturating_sub(runes as u32);
                let label = if empty > 0 {
                    format!("{runes} Runes \u{b7} {empty} Empty")
                } else { format!("{runes} Runes") };
                chips.push((label, col((0x3f, 0x6d, 0x8a)),
                    col((0xbf, 0xe3, 0xff))));
            }
            let (row, _) = ui.allocate_exact_size(
                egui::vec2(w, 30.0), egui::Sense::hover());
            let mut x = row.left() + d::QUICK_BODY_PAD_X;
            for (label, border, color) in &chips {
                let galley = ui.fonts(|f| f.layout_job(mixed_number_job(
                    label, inter(12.5), *color, 0.7)));
                let cw = galley.size().x + 26.0;
                if x + cw > row.right() - d::QUICK_BODY_PAD_X { break; }
                let rect = egui::Rect::from_min_size(
                    egui::pos2(x, row.center().y - 12.0),
                    egui::vec2(cw, 24.0));
                ui.painter().rect_filled(rect, 5.0, col((0x13, 0x1b, 0x27)));
                ui.painter().rect_stroke(rect, 5.0,
                    egui::Stroke::new(1.0_f32, *border));
                paint_galley_centered_y(ui,
                    rect.center().x - galley.size().x / 2.0,
                    rect.center().y, galley, *color);
                x += cw + 8.0;
            }
        }
        // Mods current format: centered blue violet, white
        // number, roll range, plain tier right, origin color,
        // hybrid two lines. Section heads from the reference.
        let lines = li.quick_mod_lines_for_class(
            &compare.item.item_class);
        if lines.is_empty() {
            quick_centered(ui, w, 24.0,
                "No modifier data in this listing.",
                inter(13.0), col(d::TOP_TEXT));
        }
        let mut previous_section = "\0";
        for (idx, line) in lines.iter().enumerate() {
            let section = line.section_label();
            if section != previous_section {
                let count = lines.iter()
                    .filter(|l| l.section_label() == section).count();
                let title = if section.is_empty() { "Modifiers" }
                    else { section };
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(w, d::QUICK_SECTION_HEAD_H),
                    egui::Sense::hover());
                let gold = col((0xe8, 0xc8, 0x77));
                if matches!(section, "Enchant" | "Implicit") {
                    let galley = ui.painter().layout_no_wrap(
                        title.to_uppercase(), inter_bold(15.0), gold);
                    paint_galley_centered_y(ui,
                        rect.center().x - galley.size().x / 2.0,
                        rect.center().y + 3.0, galley, gold);
                } else {
                    let galley = ui.painter().layout_no_wrap(
                        title.to_uppercase(), inter_bold(15.0), gold);
                    let title_x = rect.left() + d::QUICK_BODY_PAD_X;
                    paint_galley_centered_y(ui, title_x,
                        rect.center().y + 3.0, galley.clone(), gold);
                    let count_text = format!("{count} modifiers");
                    let cg = ui.fonts(|f| f.layout_job(
                        mixed_number_job(&count_text, inter(11.5),
                            col((0x8b, 0x95, 0xa5)), 0.5)));
                    let count_x = rect.right()
                        - d::QUICK_BODY_PAD_X - cg.size().x;
                    ui.painter().hline(egui::Rangef::new(
                        title_x + galley.size().x + 12.0,
                        count_x - 12.0),
                        rect.center().y + 3.0,
                        egui::Stroke::new(1.0_f32,
                            col((0x6b, 0x58, 0x30))));
                    paint_galley_centered_y(ui, count_x,
                        rect.center().y + 3.0, cg,
                        col((0x8b, 0x95, 0xa5)));
                }
                previous_section = section;
            }
            let formatted = vaal_core::pricing::format_mod_ranges(
                &line.text, &line.ranges);
            let center_w = (w - d::QUICK_SIDE_COL * 2.0).max(160.0);
            let style = d::quick_mod_style(line.origin.as_deref());
            let mut scale = 1.0f32;
            let galley = loop {
                let job = quick_mod_job_sized(&formatted,
                    col(style.text), center_w, scale);
                let g = ui.fonts(|f| f.layout_job(job));
                if g.size().x <= center_w || scale <= 0.76 { break g; }
                scale -= 0.06;
            };
            let h = (galley.size().y + 2.0).max(d::QUICK_MOD_ROW_H);
            let (rect, resp) = ui.allocate_exact_size(
                egui::vec2(w, h), egui::Sense::hover());
            if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0,
                    col(d::SURFACE_SECONDARY));
            }
            if let Some(panel) = style.panel {
                for side in 0..2 {
                    for strip in 0..24 {
                        let t = strip as f32 / 24.0;
                        let alpha = (d::QUICK_PANEL_ALPHA as f32
                            * (1.0 - t)) as u8;
                        let x0 = if side == 0 {
                            rect.left() + strip as f32 * 3.8
                        } else {
                            rect.right() - (strip as f32 + 1.0) * 3.8
                        };
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(x0, rect.top() + 2.0),
                                egui::vec2(3.8, rect.height() - 4.0)),
                            0.0, egui::Color32::from_rgba_unmultiplied(
                                panel.0, panel.1, panel.2, alpha));
                    }
                    let bx = if side == 0 { rect.left() + 1.5 }
                        else { rect.right() - 1.5 };
                    ui.painter().vline(bx,
                        egui::Rangef::new(rect.top() + 2.0,
                            rect.bottom() - 2.0),
                        egui::Stroke::new(3.0_f32,
                            egui::Color32::from_rgba_unmultiplied(
                                panel.0, panel.1, panel.2, 150)));
                }
            }
            let pos = quick_galley_pos(rect, &galley);
            let center_clip = egui::Rect::from_center_size(
                rect.center(), egui::vec2(center_w, rect.height()));
            ui.painter().with_clip_rect(center_clip).galley(
                pos, galley, col(style.text));
            if matches!(line.origin.as_deref(),
                Some("Forgemark") | Some("Bloodmark")) {
                let galley = ui.fonts(|f| f.layout_job(
                    mixed_number_job("CoW", inter_bold(12.0),
                        col(d::QUICK_RED), 0.6)));
                paint_galley_centered_y(ui,
                    rect.right() - 10.0 - galley.size().x,
                    rect.center().y, galley, col(d::QUICK_RED));
            } else if style.show_tier {
                if let Some(t) = line.tier {
                    let (letter, digit, tw) =
                        tier_galleys(ui, t, 12.0,
                            col(style.tier), 0.6);
                    paint_tier_galleys(ui,
                        rect.right() - 10.0 - tw,
                        rect.center().y, letter, digit, 0.6,
                        col(style.tier));
                }
            }
            let _ = idx;
        }
        ui.add_space(6.0);
    });
    // Top bar reference: logo, Vaal Value, league, rate, X.
    {
        let rect = top_rect;
        ui.painter().rect_filled(rect, 0.0, col(d::QUICK_HEADER_BG));
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5,
            egui::Stroke::new(1.0_f32, col(d::QUICK_HEADER_BORDER)));
        let mut x = rect.left() + 12.0;
        if let Some(tex) = logo_tex {
            draw_image_fit(ui, egui::Rect::from_center_size(
                egui::pos2(x + 10.0, rect.center().y),
                egui::vec2(20.0, 20.0)), tex);
        }
        x += 28.0;
        let brand = ui.painter().layout_no_wrap(
            "VAAL VALUE".into(), inter_bold(12.0),
            col((0xc8, 0xcf, 0xda)));
        paint_galley_centered_y(ui, x, rect.center().y,
            brand.clone(), col((0xc8, 0xcf, 0xda)));
        x += brand.size().x + 10.0;
        ui.painter().vline(x,
            egui::Rangef::new(rect.center().y - 9.0,
                rect.center().y + 9.0),
            egui::Stroke::new(1.0_f32, col(d::COMPARE_CARD_BORDER)));
        x += 10.0;
        let league_label = ui.painter().layout_no_wrap(
            "LEAGUE: ".into(), inter(11.5), col((0x8b, 0x95, 0xa5)));
        paint_galley_centered_y(ui, x, rect.center().y,
            league_label.clone(), col((0x8b, 0x95, 0xa5)));
        x += league_label.size().x;
        let league_galley = ui.painter().layout_no_wrap(
            league.to_uppercase(), inter_bold(11.5),
            col(d::LEAGUE_COLOR));
        let league_clip = egui::Rect::from_min_size(
            egui::pos2(x, rect.top()),
            egui::vec2((rect.right() - 190.0 - x).max(40.0),
                rect.height()));
        ui.painter().with_clip_rect(league_clip).galley(
            egui::pos2(x, rect.center().y
                - league_galley.mesh_bounds.center().y),
            league_galley, col(d::LEAGUE_COLOR));
        // Rate right, before X: Divine 1 = rate Exalted.
        if divine_rate > 0.0 {
            let rate_text = format!("1 = {:.0}", divine_rate);
            let rg = ui.fonts(|f| f.layout_job(mixed_number_job(
                &rate_text, inter_bold(13.0), col(d::APP_TEXT), 0.4)));
            let rate_right = rect.right() - 48.0;
            if let Some(tex) = exalted_tex {
                draw_image_fit(ui, egui::Rect::from_center_size(
                    egui::pos2(rate_right - 9.5, rect.center().y),
                    egui::vec2(19.0, 19.0)), tex);
            }
            let text_right = rate_right - 25.0;
            paint_galley_centered_y(ui, text_right - rg.size().x,
                rect.center().y, rg.clone(), col(d::APP_TEXT));
            if let Some(tex) = divine_tex {
                draw_image_fit(ui, egui::Rect::from_center_size(
                    egui::pos2(text_right - rg.size().x - 15.5,
                        rect.center().y),
                    egui::vec2(19.0, 19.0)), tex);
            }
        }
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 22.0, rect.center().y),
            egui::vec2(30.0, 30.0));
        let resp = ui.interact(close_rect,
            ui.id().with("quick-close"), egui::Sense::click());
        let resp = pointer(resp);
        let c = if resp.hovered() { egui::Color32::WHITE }
            else { col((0xae, 0xb9, 0xc8)) };
        ui.painter().text(close_rect.center(),
            egui::Align2::CENTER_CENTER, "\u{d7}", inter(20.0), c);
        if resp.clicked() { action = QuickAction::Close; }
    }
    // Plaque reference: gold ornamented plate, name and
    // base centered gold. quick view plaque corners are
    // line ornaments, no convex polygons needed.
    {
        let outer = plaque_rect;
        ui.painter().rect_filled(outer, 0.0, col(d::QUICK_BODY_BG));
        let rect = egui::Rect::from_min_max(
            egui::pos2(outer.left() + 12.0, outer.top() + 12.0),
            egui::pos2(outer.right() - 12.0, outer.bottom() - 4.0));
        ui.painter().rect_filled(rect, 0.0, col(d::QUICK_PLAQUE_BG));
        ui.painter().rect_stroke(rect.expand(3.0), 0.0,
            egui::Stroke::new(1.0_f32, col((0x3d, 0x34, 0x1f))));
        ui.painter().rect_stroke(rect, 0.0,
            egui::Stroke::new(1.0_f32, col((0x8a, 0x6d, 0x2f))));
        let corner = col((0xc9, 0xa4, 0x4c));
        let stroke = egui::Stroke::new(1.6_f32, corner);
        for (cx, cy, sx, sy) in [
            (rect.left() + 3.0, rect.top() + 3.0, 1.0, 1.0),
            (rect.right() - 3.0, rect.top() + 3.0, -1.0, 1.0),
            (rect.left() + 3.0, rect.bottom() - 3.0, 1.0, -1.0),
            (rect.right() - 3.0, rect.bottom() - 3.0, -1.0, -1.0)] {
            let p = |dx: f32, dy: f32| egui::pos2(
                cx + sx * dx, cy + sy * dy);
            ui.painter().line_segment([p(0.0, 30.0), p(0.0, 10.0)], stroke);
            ui.painter().line_segment([p(0.0, 10.0), p(10.0, 0.0)], stroke);
            ui.painter().line_segment([p(10.0, 0.0), p(30.0, 0.0)], stroke);
            ui.painter().line_segment([p(4.0, 30.0), p(4.0, 16.0)], stroke);
            ui.painter().line_segment([p(4.0, 16.0), p(16.0, 4.0)], stroke);
            ui.painter().line_segment([p(16.0, 4.0), p(30.0, 4.0)], stroke);
            ui.painter().circle_filled(p(10.0, 10.0), 2.4, corner);
        }
        let mut child = ui.new_child(egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(44.0, 10.0)))
            .layout(egui::Layout::top_down(egui::Align::Center)));
        child.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let w = rect.width() - 88.0;
        quick_centered(&mut child, w, 36.0,
            &name.to_uppercase(), inter_xbold(28.0),
            col((0xe8, 0xc8, 0x77)));
        if base != name {
            quick_centered(&mut child, w, 22.0,
                &base.to_uppercase(), inter_bold(15.0),
                col(d::LEAGUE_COLOR));
        }
    }
    // Footer: seller, price with conversion B, Go to Hideout.
    {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(total_w, d::QUICK_FOOTER_H), egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, col(d::QUICK_HEADER_BG));
        ui.painter().hline(rect.x_range(), rect.top() + 0.5,
            egui::Stroke::new(1.0_f32, col(d::QUICK_HEADER_BORDER)));
        let seller = listing.seller.trim();
        let seller_label = if listing_is_own { "Seller \u{b7} Yours" }
            else { "Seller" };
        // Seller label and name on the same line, name
        // lightly highlighted (Leonardo 2026-12-27).
        let label_galley = ui.painter().layout_no_wrap(
            seller_label.to_uppercase(), inter_bold(10.0),
            col(d::TOP_TEXT));
        let seller_text = if seller.is_empty() { "Unknown" } else { seller };
        let name_galley = ui.fonts(|f| f.layout_job(mixed_number_job(
            seller_text, inter_bold(15.0), egui::Color32::WHITE, 0.5)));
        let line_y = rect.top() + 24.0;
        paint_galley_centered_y(ui, rect.left() + 15.0, line_y,
            label_galley.clone(), col(d::TOP_TEXT));
        let name_x = rect.left() + 15.0 + label_galley.size().x + 10.0;
        let pill = egui::Rect::from_min_size(
            egui::pos2(name_x - 6.0, line_y - 12.0),
            egui::vec2((name_galley.size().x + 12.0).min(190.0), 24.0));
        ui.painter().rect_filled(pill, 4.0, col((0x26, 0x34, 0x49)));
        let glyph_c = name_galley.mesh_bounds.center().y;
        ui.painter().with_clip_rect(pill.shrink2(egui::vec2(4.0, 0.0)))
            .galley(egui::pos2(name_x, line_y - glyph_c),
                name_galley, egui::Color32::WHITE);
        let meta = if !travel_status.is_empty() {
            travel_status.to_string()
        } else {
            format!("{} \u{b7} {}", age_text(listing.age_minutes),
                if listing.instant_buyout { "instant buyout" }
                else { "online" })
        };
        let galley = ui.fonts(|f| f.layout_job(mixed_number_job(
            &meta, inter(11.0), col(d::TOP_TEXT), 0.4)));
        let second_line_y = rect.bottom()
            - d::QUICK_FOOTER_SECOND_LINE_FROM_BOTTOM;
        let meta_glyph_c = galley.mesh_bounds.center().y;
        ui.painter().with_clip_rect(egui::Rect::from_min_size(
            rect.min, egui::vec2(220.0, rect.height())))
            .galley(egui::pos2(rect.left() + 15.0,
                second_line_y - meta_glyph_c),
                galley, col(d::TOP_TEXT));
        // Price group optical center equals the Hideout
        // button center (Leonardo 2026-12-27 screenshot:
        // 2 Exalted floated above the button on the seller
        // line). Icon height equals the full writing line,
        // conversion glued below straddles the same center
        // instead of displacing the group.
        let (button_center, price_center, conversion_center) =
            d::quick_footer_price_centers(conversion.is_some());
        let button_y = rect.top() + button_center;
        let price_y = rect.top() + price_center;
        let price_right = rect.right() - 178.0;
        let amount = format_amount(listing.amount);
        let cur_name = currency_name(&listing.currency);
        let price_text = format!("{amount} {cur_name}");
        let galley = ui.fonts(|f| f.layout_job(mixed_number_job(
            &price_text, inter_xbold(d::QUICK_FOOTER_PRICE_FONT),
            col((0xf0, 0xce, 0x72)), 0.5)));
        let price_left = price_right - galley.size().x;
        if let Some(tex) = currency_tex {
            let [tex_w, tex_h] = tex.size();
            let (icon_w, icon_h, uv_left, uv_right) =
                d::quick_currency_icon_geometry(
                    tex_w as f32, tex_h as f32);
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(price_left - 6.0 - icon_w / 2.0,
                    price_y),
                egui::vec2(icon_w, icon_h));
            ui.painter().image(tex.id(), icon_rect,
                egui::Rect::from_min_max(
                    egui::pos2(uv_left, 0.0),
                    egui::pos2(uv_right, 1.0)),
                egui::Color32::WHITE);
        }
        paint_galley_centered_y(ui, price_left, price_y,
            galley, col((0xf0, 0xce, 0x72)));
        if let (Some(conv), Some(conversion_center)) =
            (conversion, conversion_center) {
            // Glued under the item value with a small
            // breath, aligned to the price right edge.
            // Seller meta alone keeps the lower second
            // line, conversion never detaches to it.
            let conversion_y = rect.top() + conversion_center;
            let galley = ui.painter().layout_no_wrap(conv.clone(),
                conversion_font(d::CONVERSION_FONT_SIZE),
                col(d::CONVERSION_COLOR));
            paint_galley_centered_y(ui,
                price_right - galley.size().x, conversion_y,
                galley, col(d::CONVERSION_COLOR));
        }
        let btn = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 89.0, button_y),
            egui::vec2(148.0, d::QUICK_FOOTER_BUTTON_H));
        let enabled = can_travel && !travel_in_flight;
        let resp = ui.interact(btn, ui.id().with("quick-hideout"),
            if enabled { egui::Sense::click() } else { egui::Sense::hover() });
        let resp = if enabled { pointer(resp) } else { resp };
        if enabled {
            // One continuous gold gradient mesh. The old
            // two stacked bands joined at the center and
            // read as a line through the button.
            paint_quick_hideout_gradient(ui.painter(), btn);
        } else {
            ui.painter().rect_filled(btn, 6.0,
                col((0x2c, 0x36, 0x48)));
        }
        ui.painter().rect_stroke(btn, 6.0,
            egui::Stroke::new(1.0_f32, col(d::QUICK_HIDEOUT_BORDER)));
        ui.painter().text(btn.center(), egui::Align2::CENTER_CENTER,
            if travel_in_flight { "Traveling..." } else { "Go to Hideout" },
            inter_bold(13.0),
            if enabled { col(d::APP_BG) } else { col(d::TOP_TEXT) });
        if resp.clicked() && enabled { action = QuickAction::Travel; }
        if !enabled && resp.hovered() {
            quick_tooltip(resp, "Go to Hideout",
                Some(if listing_is_own { "Your own listing." }
                     else if travel_in_flight { "Traveling..." }
                     else { "No live hideout token on this listing." }));
        }
    }
    action
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.clear();
    fonts.families.clear();
    // PoE uses Fontin SmallCaps, but its redistribution licence
    // is not clear, so embed Alegreya SC (OFL 1.1, licence in
    // assets/fonts/AlegreyaSC-OFL.txt), the closest free small
    // caps. Inter stays as glyph fallback for symbols.
    // Numbers are Cinzel SemiBold 600 (Leonardo 2026-12-26,
    // licence in assets/fonts/Cinzel-OFL.txt): the subset
    // holds only digits and numeric signs, so putting it
    // first in every chain makes egui pick SemiBold Cinzel
    // for every number and Alegreya SC for every letter, in
    // every surface and input, with no per call site split.
    for (name, bytes) in [
        (d::FONT_FAMILY, include_bytes!("../../assets/fonts/AlegreyaSC-Regular.ttf").as_slice()),
        (d::FONT_BOLD, include_bytes!("../../assets/fonts/AlegreyaSC-Bold.ttf").as_slice()),
        (d::FONT_XBOLD, include_bytes!("../../assets/fonts/AlegreyaSC-ExtraBold.ttf").as_slice()),
        (d::FONT_NUMBERS, include_bytes!("../../assets/fonts/VaalNumerals-SemiBold.ttf").as_slice()),
        ("InterFallback", include_bytes!("../../assets/fonts/Inter-Regular.ttf").as_slice()),
        (d::FONT_CONVERSION, include_bytes!("../../assets/fonts/InterMedium-ConversionSubset.ttf").as_slice()),
    ] {
        fonts.font_data.insert(name.to_string(),
            egui::FontData::from_static(bytes));
    }
    let chain = |numbers: &str, letters: &str| vec![
        numbers.to_string(), letters.to_string(),
        "InterFallback".to_string()];
    for (family, letters) in [
        (d::FONT_FAMILY, d::FONT_FAMILY),
        (d::FONT_BOLD, d::FONT_BOLD),
        (d::FONT_XBOLD, d::FONT_XBOLD),
        (d::FONT_NUMBERS, d::FONT_FAMILY),
    ] {
        fonts.families.insert(egui::FontFamily::Name(family.into()),
            chain(d::FONT_NUMBERS, letters));
    }
    // Default egui text and inputs (settings fields, plain
    // labels) get the same numerals, never Alegreya digits.
    // Conversion family has no Cinzel first: its digits are
    // Inter Medium too, by Leonardo approved option B.
    fonts.families.insert(
        egui::FontFamily::Name(d::FONT_CONVERSION.into()),
        vec![d::FONT_CONVERSION.to_string(),
             "InterFallback".to_string()]);
    fonts.families.insert(egui::FontFamily::Proportional,
        chain(d::FONT_NUMBERS, d::FONT_FAMILY));
    fonts.families.insert(egui::FontFamily::Monospace,
        chain(d::FONT_NUMBERS, d::FONT_FAMILY));
    ctx.set_fonts(fonts);
}

fn open_log_folder() {
    let dir = vaal_core::log::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    open_path(&dir.to_string_lossy());
}

/// Open URL/path with ShellExecuteW on Windows: no cmd window ever
/// flashes before the browser (Leonardo v0.1.12 Open in Trade).
fn open_path(target: &str) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(hwnd: *mut c_void, op: *const u16, file: *const u16,
                             params: *const u16, dir: *const u16, show: i32) -> *mut c_void;
        }
        let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let op = wide("open");
        let file = wide(target);
        let result = unsafe {
            ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(),
                          std::ptr::null(), std::ptr::null(), 1) // SW_SHOWNORMAL
        };
        log(&format!("open_path ShellExecute result={} target={target}", result as isize));
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        let _ = std::process::Command::new("xdg-open").arg(target)
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
            .process_group(0).spawn();
    }
}
fn open_url(url: &str) { open_path(url); }

impl eframe::App for App {
    /// Never the eframe default near black (12,12,12): any
    /// frame DWM shows before egui paints, first launch or a
    /// resize, clears to the app background instead of a
    /// black screen (Leonardo 2026-12-25).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The inventory marker is a native layered bitmap
        // window on Windows, not an egui viewport, so the
        // root always clears to the app background.
        BG.to_normalized_gamma_f32()
    }
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Frame pacing by input kind (Leonardo 2026-12-25, log
        // on his PC: overlay 9-13fps, frame_ms ~1000/s, scroll
        // felt 10fps, idle CPU ~10%). The old flat 80ms active
        // period capped scrolling at about 12fps exactly, and
        // sleeping inside update() queued wheel events behind
        // the sleep. Now scroll/drag/keys/Ctrl and pointer
        // movement are never paced (vsync bounds them), and
        // only input-less wakes (tooltip timers, polls,
        // spurious egui repaints) schedule the next repaint
        // 250ms out so idle cannot redraw itself into a full
        // core. Pacing never sleeps inside update() anymore:
        // that blocked the event loop and queued clicks
        // behind it (Leonardo 2026-12-27). frame_ms in the
        // log is real update cost.
        if app_surface_visible(self) {
            let (scroll_or_drag_or_key, pointer_moved) = ctx.input(|i| {
                let mut hard = i.smooth_scroll_delta != egui::Vec2::ZERO
                    || i.raw_scroll_delta != egui::Vec2::ZERO
                    || i.pointer.primary_down()
                    || i.pointer.secondary_down()
                    || i.pointer.middle_down();
                let mut moved = false;
                for e in &i.events {
                    match e {
                        egui::Event::MouseWheel { .. }
                        | egui::Event::PointerButton { .. }
                        | egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Touch { .. } => hard = true,
                        egui::Event::PointerMoved(_) => moved = true,
                        _ => {}
                    }
                }
                (hard, moved)
            });
            let ctrl_transition = CTRL_TRANSITION_WAKE
                .swap(false, std::sync::atomic::Ordering::SeqCst)
                || INTERACTION_WAKE
                    .swap(false, std::sync::atomic::Ordering::SeqCst);
            // A pending external close (Esc hook, mouse leave,
            // click outside) must never sleep out the pacing:
            // the Esc wake carries no egui input, so it read as
            // an input-less wake and slept up to 250ms before
            // OVERLAY_FORCE_HIDE was even consumed, and the
            // off-screen SetWindowPos from the hook thread
            // queued behind that sleeping UI frame, so the
            // overlay visibly lingered after Esc (Leonardo
            // 2026-12-25). Close wakes are interaction wakes.
            let min_period_ms = if self.settings_show_pending > 0 || self.clear_frame_pending > 0
                || OVERLAY_FORCE_HIDE.load(std::sync::atomic::Ordering::SeqCst)
                || COMPARE_CLOSE_REQUEST.load(std::sync::atomic::Ordering::SeqCst) { 0 }
                else { frame_pacing_ms(
                    scroll_or_drag_or_key, pointer_moved, ctrl_transition) };
            let now = now_ms();
            if self.last_frame_start_ms > 0 && min_period_ms > 0 {
                let elapsed = now.saturating_sub(self.last_frame_start_ms);
                if elapsed < min_period_ms {
                    // Never sleep inside update(): the sleep
                    // blocks the winit event loop, so a click
                    // landing during an input-less pacing frame
                    // queued behind it for up to 250ms and the
                    // checkbox felt delayed (Leonardo
                    // 2026-12-27, waystone stat card). Schedule
                    // the next idle repaint instead and render
                    // this frame now; the click frame itself is
                    // hard input and never paces.
                    ctx.request_repaint_after(
                        std::time::Duration::from_millis(
                            min_period_ms - elapsed));
                }
            }
            self.last_frame_start_ms = now_ms();
        }
        struct FrameTimer(std::time::Instant);
        impl Drop for FrameTimer {
            fn drop(&mut self) {
                FRAME_MS_ACCUM.fetch_add(
                    self.0.elapsed().as_millis() as u64,
                    std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _frame_timer = FrameTimer(std::time::Instant::now());
        // Overlay hidden from any path (Esc hook thread, focus,
        // mouse leave, X): quick preview closes with it, always.
        if OVERLAY_FORCE_HIDE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            // Unconditional, even when overlay.visible is
            // already false: Leonardo log 2026-12-25 21:29:55Z,
            // click outside started the clear, Esc woke the UI
            // and the close finished, then the Esc hook thread
            // ran late and moved the HWND off-screen visible
            // again. The old visible/compare gate consumed
            // this flag and did nothing, so the window stayed
            // OS-visible off-screen forever and the hook
            // swallowed every Esc meant for the game. An
            // external close always clears and really hides.
            log("overlay hide closes quick preview");
            self.settings_show_pending = 0;
            self.show_settings = false;
            self.overlay.settings_open = false;
            SETTINGS_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
            self.toast.dismiss();
            // External close paths (watcher mouse leave, click
            // outside, escape hook) only set the flag: the last
            // search, its image and marked mods must drop here
            // too, not survive into the next item.
            self.clear_last_search();
            #[cfg(windows)] { self.clear_frame_pending = 1; }
            self.compare = None; self.compare_pinned = false;
            self.compare_panel_hovered = false;
            COMPARE_PANEL_HOVERED.store(false, std::sync::atomic::Ordering::SeqCst);
            self.overlay.hide(); // also clears the pin
            OVERLAY_PINNED.store(false, std::sync::atomic::Ordering::SeqCst);
            lock_state(&self.state).pinned = false;
            self.mouse_leave.reset();
        }
        // First Esc with the quick view open closes only the
        // quick view; the overlay stays up (Leonardo
        // 2026-12-27). The hook already swapped COMPARE_OPEN
        // off, so the next Esc closes the overlay as before.
        if COMPARE_CLOSE_REQUEST.swap(false, std::sync::atomic::Ordering::SeqCst) {
            log("escape closes quick view only, overlay stays");
            self.compare = None; self.compare_pinned = false;
            self.compare_panel_hovered = false;
            COMPARE_PANEL_HOVERED.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        COMPARE_OPEN.store(
            self.compare.is_some() && !self.show_settings,
            std::sync::atomic::Ordering::SeqCst);
        if self.show_settings && settings_reveal_ready(
            self.settings_show_pending,
            ctx.screen_rect().size().into(),
            self.settings_expected_size,
            now_ms().saturating_sub(self.settings_pending_since_ms)) {
            // Warm frames presented Settings at the final
            // size off-screen: reveal is move only, no resize
            // on screen, so no black clear and no stale item
            // frame can flash.
            self.settings_show_pending = 0;
            log(&format!("settings reveal after hidden settings frame screen={:?} expected={:?} waited_ms={}",
                ctx.screen_rect().size(), self.settings_expected_size,
                now_ms().saturating_sub(self.settings_pending_since_ms)));
            #[cfg(windows)] win32_show("settings", SETTINGS_SIZE, true);
            #[cfg(not(windows))]
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        let surface = app_surface_visible(self);
        self.poll_login(ctx, surface);
        self.poll_update(ctx, surface);
        self.poll_travel(ctx);
        if let Ok(mut slot) = self.update_slot.lock() {
            // Some means the check finished: release, up to date
            // or a visible failure (private repo 404). Checking
            // always clears and the status line always says why.
            if let Some(result) = slot.take() {
                self.update_checking = false;
                match result {
                    update::UpdateCheck::Release(release) => {
                        self.update_status = format!("Update {} available.", release.version);
                        self.update_release = Some(release);
                    }
                    update::UpdateCheck::UpToDate => {
                        self.update_release = None;
                        self.update_status =
                            "You are on the latest version GitHub shows.".into();
                    }
                    update::UpdateCheck::Failed(e) => {
                        self.update_release = None;
                        self.update_status = e;
                    }
                }
                ctx.request_repaint();
            }
        }
        // Tray-resident for days: re-check GitHub every 6 hours
        // whenever a frame runs, so a new version still surfaces
        // with its Update now button without reopening the app.
        // With Settings open it re-checks every 5 minutes, so
        // the Updates tab picks a new version up by itself
        // while Leonardo is looking at it (v0.1.94).
        let recheck_ms = if self.show_settings { 5 * 60 * 1000 }
            else { 6 * 60 * 60 * 1000 };
        if self.settings.check_updates_on_open && self.update_release.is_none()
            && !self.update_checking && self.update_rx.is_none() {
            let elapsed = now_ms().saturating_sub(self.last_update_check_ms);
            if elapsed > recheck_ms {
                self.check_update_now();
            } else {
                // One scheduled wake at the recheck deadline,
                // so tray residence does not depend on some
                // unrelated frame happening to run.
                ctx.request_repaint_after(std::time::Duration::from_millis(
                    recheck_ms - elapsed));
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
            // No egui default spacing in the overlay: item_spacing
            // zero, button padding zero, every space explicit from
            // design constants. Floating scrollbar allocates no
            // width, so fixed grids solve at the full 512 logical.
            ctx.style_mut(|st| {
                st.animation_time = 0.0;
                // Rune and skill hover names show the same
                // frame, never after egui tooltip delay.
                st.interaction.tooltip_delay = 0.0;
                st.interaction.tooltip_grace_time = 0.0;
                st.spacing.item_spacing = egui::Vec2::ZERO;
                st.spacing.button_padding = egui::Vec2::ZERO;
                st.spacing.window_margin = egui::Margin::ZERO;
                // Tooltip padding (Leonardo 2026-12-26: mod
                // tooltip letters glued to the edge). egui
                // tooltips use menu_margin as their frame
                // padding, zero here meant no padding at all.
                st.spacing.menu_margin = egui::Margin::symmetric(
                    d::TOOLTIP_PADDING_X, d::TOOLTIP_PADDING_Y);
                st.spacing.scroll.floating = true;
                st.spacing.scroll.bar_width = 8.0;
                st.spacing.scroll.floating_width = 4.0;
                st.spacing.scroll.floating_allocated_width = 0.0;
            });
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
                log(&format!("repaint fps={fps} frame_ms={} checking={} settings={} visible={} causes={:?}",
                    FRAME_MS_ACCUM.swap(0, std::sync::atomic::Ordering::SeqCst),
                    lock_state(&self.state).checking, self.show_settings,
                    app_surface_visible(self),
                    ctx.repaint_causes()));
            }
            if fps <= 8 {
                FRAME_MS_ACCUM.store(0, std::sync::atomic::Ordering::SeqCst);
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
        // Overlay-only texture work skipped in settings: cloning
        // skill/currency image bytes and locking state every
        // settings frame taxed the native drag (lag profile).
        if app_surface_visible(self) && !self.show_settings {
        // Granted skill texture keyed by skill name. Fetched icon wins;
        // embedded Cast on Critical art is only its offline fallback.
        {
            let (skill_name, skill_bytes) = {
                let st = lock_state(&self.state);
                // No per-frame byte clone once this skill's
                // texture already exists (CPU/memory churn).
                let have = self.skill_icon.as_ref().map(|(n, _)| n.as_str())
                    == Some(st.skill_image_for.as_str());
                (st.skill_image_for.clone(),
                 if have { None } else { st.skill_image.clone() })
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
                    log(&format!("grants skill icon decode FAILED skill={skill_name}, cache invalidated"));
                    skills::invalidate_skill_icon_cache(&skill_name);
                    remember_texture_failure(&mut self.texture_failures, skill_key);
                }
            }
        }
        if self.divine_icon.is_none() && !self.texture_failures.contains("divine-download") {
            let bytes = { lock_state(&self.state).divine_image.clone() };
            if let Some(bytes) = &bytes {
                self.divine_icon = load_texture(ctx, "divine-orb", bytes);
                if self.divine_icon.is_none() { remember_texture_failure(&mut self.texture_failures, "divine-download".into()); }
            }
        }
        if self.exalted_icon.is_none() && !self.texture_failures.contains("exalted-download") {
            let bytes = { lock_state(&self.state).exalted_image.clone() };
            if let Some(bytes) = &bytes {
                self.exalted_icon = load_texture(ctx, "exalted-orb", bytes);
                if self.exalted_icon.is_none() { remember_texture_failure(&mut self.texture_failures, "exalted-download".into()); }
            }
        }
        }
        // Embedded critical icons offline, never wait on network:
        // every common currency in the core registry + origin orbs.
        if self.essence_icons.is_empty() {
            for (id, bytes) in trade::COMMON_CURRENCY_ICONS.iter()
                .map(|(id, _, bytes)| (*id, *bytes))
                .chain([
                // Official Expedition/Verisium art for the
                // pillar title (Leonardo redesign), embedded
                // offline like the other currency art.
                ("verisium", include_bytes!("../../assets/expedition/verisium.webp").as_slice()),
            ]) { if let Some(t)=load_texture(ctx,id,bytes){ self.currency_icons.insert(id.into(),t);} }
            for (label, bytes) in [
                ("Desecrated", include_bytes!("../../assets/origin/desecrated.png").as_slice()),
                ("Fractured", include_bytes!("../../assets/origin/fractured.png").as_slice()),
                ("Fracturing Orb", include_bytes!("../../assets/origin/fractured.png").as_slice()),
                ("Breach", include_bytes!("../../assets/essence/breach.png").as_slice()),
                ("Forgemark", include_bytes!("../../assets/origin/forgemark.webp").as_slice()),
                ("Bloodmark", include_bytes!("../../assets/origin/bloodmark.webp").as_slice()),
                ("Essence", include_bytes!("../../assets/origin/essence.png").as_slice()),
                ("Rune", include_bytes!("../../assets/origin/rune.png").as_slice()),
                ("Corrupted", include_bytes!("../../assets/currency/vaal.webp").as_slice()),
                ("Transcendent Alloy", vaal_core::essences::transcendent_alloy_icon()),
            ] { if let Some(t)=load_texture(ctx,label,bytes){ self.origin_icons.insert(label.into(),t);} }
            for e in vaal_core::essences::all_essences() {
                if let Some(t)=load_texture(ctx,e.label,e.icon){ self.essence_icons.insert(e.label.into(),t);} }
            log(&format!("embedded icons loaded currency={} origin={} essence={} origin_keys={:?}",
                self.currency_icons.len(), self.origin_icons.len(), self.essence_icons.len(),
                self.origin_icons.keys().collect::<Vec<_>>()));
            if self.divine_icon.is_none() { self.divine_icon = self.currency_icons.get("divine").cloned(); }
            if self.exalted_icon.is_none() { self.exalted_icon = self.currency_icons.get("exalted").cloned(); }
        }
        // Overlay-only texture work is skipped in settings: the
        // item/listing byte clones below ran every settings frame
        // for a panel that is not even on screen (lag feel).
        if app_surface_visible(self) && !self.show_settings {
        // Specific socketable icons decode on UI thread, by name.
        {
            let downloaded: Vec<(String, Vec<u8>)> = {
                let st = lock_state(&self.state);
                st.socketable_images.iter()
                    .filter(|(name, bytes)| (!self.socketable_icons.contains_key(*name)
                        || self.art_texture_hashes
                        .get(&format!("socketable:{name}")) != Some(&art_bytes_hash(bytes)))
                        && !self.texture_failures.contains(
                            &format!("socketable:{name}:{}", art_bytes_hash(bytes))))
                    .map(|(name, b)| (name.clone(), b.clone())).collect()
            };
            for (name, bytes) in downloaded {
                match load_texture(ctx, &vaal_core::waystones::socketable_art_key("rune", &name), &bytes) {
                    Some(tex) => {
                        log(&format!("socketable icon texture loaded name={name}"));
                        self.art_texture_hashes.insert(
                            format!("socketable:{name}"), art_bytes_hash(&bytes));
                        insert_texture_bounded(&mut self.socketable_icons, name, tex);
                    }
                    None => {
                        log(&format!("socketable icon decode FAILED name={name} bytes={}", bytes.len()));
                        remember_texture_failure(&mut self.texture_failures,
                            format!("socketable:{name}:{}", art_bytes_hash(&bytes)));
                    }
                }
            }
        }
        // Unique chooser candidate art decode on UI thread.
        {
            let downloaded: Vec<(String, Vec<u8>)> = {
                let st = lock_state(&self.state);
                st.unique_images.iter()
                    .filter(|(name, bytes)| (!self.unique_icons.contains_key(*name)
                        || self.art_texture_hashes
                        .get(&format!("unique:{name}")) != Some(&art_bytes_hash(bytes)))
                        && !self.texture_failures.contains(
                            &format!("unique:{name}:{}", art_bytes_hash(bytes))))
                    .map(|(name, b)| (name.clone(), b.clone())).collect()
            };
            for (name, bytes) in downloaded {
                match load_texture(ctx, &format!("unique-{name}"), &bytes) {
                    Some(tex) => {
                        self.art_texture_hashes.insert(
                            format!("unique:{name}"), art_bytes_hash(&bytes));
                        insert_texture_bounded(&mut self.unique_icons, name, tex);
                    }
                    None => { remember_texture_failure(&mut self.texture_failures,
                        format!("unique:{name}:{}", art_bytes_hash(&bytes))); }
                }
            }
        }
        // Downloaded currency icons (other currencies) decode on UI thread.
        {
            let downloaded: Vec<(String, Vec<u8>)> = {
                let st = lock_state(&self.state);
                st.currency_images.iter()
                    .filter(|(id, bytes)| (!self.currency_icons.contains_key(*id)
                        || self.art_texture_hashes
                        .get(&format!("currency:{id}")) != Some(&art_bytes_hash(bytes)))
                        && !self.texture_failures.contains(
                            &format!("currency:{id}:{}", art_bytes_hash(bytes))))
                    .map(|(id, b)| (id.clone(), b.clone())).collect()
            };
            for (id, bytes) in downloaded {
                match load_texture(ctx, &vaal_core::waystones::currency_art_key(&id), &bytes) {
                    Some(tex) => {
                        self.art_texture_hashes.insert(
                            format!("currency:{id}"), art_bytes_hash(&bytes));
                        insert_texture_bounded(&mut self.currency_icons, id, tex);
                    }
                    None => {
                        log(&format!("currency icon decode FAILED id={id} bytes={}", bytes.len()));
                        remember_texture_failure(&mut self.texture_failures,
                            format!("currency:{id}:{}", art_bytes_hash(&bytes)));
                    }
                }
            }
        }
        {
            // Identity is the Arc itself: sampled-byte keys
            // could collide and keep another item art, while
            // hashing every frame would churn CPU.
            let bytes = lock_state(&self.state).item_image.clone();
            let need = match (&bytes, &self.item_tex) {
                (Some(current), Some((known, _))) =>
                    !Arc::ptr_eq(current, known),
                (Some(_), None) => true,
                _ => false,
            };
            if bytes.is_none() { self.item_tex = None; }
            if let (true, Some(bytes)) = (need, bytes) {
                let fail_key = format!("item:{:p}", Arc::as_ptr(&bytes));
                if !self.texture_failures.contains(&fail_key) {
                    match load_texture(ctx, "item-image", &bytes) {
                        Some(tex) => { self.item_tex = Some((bytes, tex)); }
                        None => {
                            self.item_tex = None;
                            remember_texture_failure(&mut self.texture_failures, fail_key);
                        }
                    }
                }
            }
        }
        // Listing item icons decode on the UI thread, capped cache
        // by URL for the eye hover compare panel.
        {
            let downloaded: Vec<(String, Vec<u8>)> = {
                let st = lock_state(&self.state);
                st.listing_images.iter()
                    .filter(|(url, bytes)| (!self.listing_icons.contains_key(*url)
                        || self.art_texture_hashes
                        .get(&format!("listing:{url}")) != Some(&art_bytes_hash(bytes)))
                        && !self.texture_failures.contains(
                            &format!("listing:{url}:{}", art_bytes_hash(bytes))))
                    .map(|(url, b)| (url.clone(), b.clone())).collect()
            };
            // The clicked eye wins decode order. HashMap order
            // could leave its art for a later frame while four
            // unseen listings decoded first.
            let selected_url = self.compare.as_ref().map(|c|
                if !c.listing.item.icon.is_empty() {
                    c.listing.item.icon.clone()
                } else { c.listing.icon.clone() });
            let mut downloaded = downloaded;
            downloaded.sort_by_key(|(url, _)| {
                selected_url.as_deref() != Some(url.as_str())
            });
            if downloaded.len() > 4 {
                ctx.request_repaint();
            }
            for (url, bytes) in downloaded.into_iter().take(4) {
                match load_texture(ctx, "listing-item", &bytes) {
                    Some(tex) => {
                        self.art_texture_hashes.insert(
                            format!("listing:{url}"), art_bytes_hash(&bytes));
                        insert_texture_bounded(&mut self.listing_icons, url, tex);
                    }
                    None => { remember_texture_failure(&mut self.texture_failures,
                        format!("listing:{url}:{}", art_bytes_hash(&bytes))); }
                }
            }
        }
        if self.art_texture_hashes.len() > 160 {
            // Session-long tray app: hashes are only a decode
            // shortcut, never identity. Clearing costs one
            // redecode of resident maps and bounds growth.
            self.art_texture_hashes.clear();
            self.art_texture_hashes.shrink_to_fit();
            ctx.request_repaint();
        }
        } // end overlay-only texture work
        OVERLAY_SURFACE_OPEN.store(
            self.overlay.visible && !self.show_settings,
            std::sync::atomic::Ordering::SeqCst);
        // Ctrl+D shows only after the worker proves a fresh
        // valid item. The press event below never shows.
        let ready_generation = PRICE_CHECK_ITEM_READY.swap(
            0, std::sync::atomic::Ordering::SeqCst);
        if ready_generation > 0
            && lock_state(&self.state).generation == ready_generation {
            self.settings_show_pending = 0;
            self.clear_frame_pending = 0;
            self.show_settings = false;
            self.toast.dismiss();
            self.overlay.settings_open = false;
            SETTINGS_OPEN.store(false,
                std::sync::atomic::Ordering::SeqCst);
            self.overlay.show(now_ms());
            self.mouse_leave.reset();
            #[cfg(not(windows))]
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            log("price check overlay shown for valid fresh item");
        }
        // Hotkey and tray events arrive from the background pump
        // thread, which wakes us with request_repaint even while the
        // window is hidden in the tray.
        // Coalesce one wake batch: a TraySettings queued while
        // the viewport was invisible must never land after a
        // fresh Ctrl+D and clear its in-flight check, which
        // read as "press Ctrl+D again" (Leonardo 2026-12-25).
        let batch = drain_events(&self.events);
        let batch_has_check = batch.iter().any(|e| matches!(e,
            AppEvent::Action(Action::PriceCheck)
            | AppEvent::Action(Action::Expedition)));
        for event in batch {
            if batch_has_check && matches!(event,
                AppEvent::TraySettings
                | AppEvent::Action(Action::Menu)) {
                log("stale settings event dropped, fresh check in same wake");
                continue;
            }
            log("ui received event from input thread");
            match event {
                AppEvent::Action(Action::PriceCheck) => {
                    // Press alone shows nothing. Worker copies
                    // with PoE2 foreground and signals only a
                    // fresh valid item, or closes silently.
                    log("hotkey price check: waiting for valid fresh item");
                    #[cfg(not(windows))]
                    run_check(self.state.clone(), self.settings.clone());
                    ctx.request_repaint();
                }
                AppEvent::Action(Action::Expedition) => {
                    log("hotkey expedition pillar scan");
                    self.settings_show_pending = 0;
                    self.clear_frame_pending = 0;
                    self.show_settings = false;
                    self.toast.dismiss();
                    self.overlay.settings_open = false;
                    SETTINGS_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
                    self.overlay.show(now_ms());
                    self.mouse_leave.reset();
                    self.compare = None; self.compare_pinned = false;
                    // Reopening a running scan after mouse
                    // leave or Esc: restore the checking
                    // repaint chain the hide cleared.
                    {
                        let mut s = lock_state(&self.state);
                        if let Some(expedition) = &s.expedition {
                            let (checking, status) = (expedition.checking,
                                expedition.status.clone());
                            s.checking = checking;
                            s.status = status;
                        }
                    }
                    // Windows: dispatch thread captures first, then
                    // Win32-shows. UI sync only, never reposition.
                    #[cfg(not(windows))]
                    { self.show_overlay(ctx);
                      run_expedition(self.state.clone(), self.settings.clone()); }
                    ctx.request_repaint();
                }
                AppEvent::Action(Action::PinToggle) => {
                    // Pin command always pins (Leonardo
                    // 2026-12-26): holding Ctrl auto-pins at
                    // 2s, so toggling here unpinned it and
                    // releasing Ctrl closed the overlay.
                    if !self.overlay.visible || self.show_settings {
                        log("hotkey pin ignored: no item surface open");
                        continue;
                    }
                    log("hotkey pin");
                    let pinned = self.overlay.pin(now_ms());
                    lock_state(&self.state).pinned = pinned;
                    OVERLAY_PINNED.store(pinned, std::sync::atomic::Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                        if pinned { egui::WindowLevel::AlwaysOnTop }
                        else { egui::WindowLevel::Normal }));
                    self.show_overlay(ctx);
                }
                AppEvent::Action(Action::Wiki) => {
                    match lock_state(&self.state).item.as_ref()
                        .map(|i| if i.name.is_empty() { i.base.clone() } else { i.name.clone() }) {
                        Some(name) => open_url(&hotkeys::wiki_url(&name)),
                        None => log("wiki ignored: no current item"),
                    }
                }
                AppEvent::Action(Action::Menu) => {
                    SETTINGS_WAKE_ACK.fetch_add(1,
                        std::sync::atomic::Ordering::SeqCst);
                    if self.show_settings {
                        self.close_settings(ctx, "menu");
                    } else {
                        self.open_settings(ctx, "menu");
                    }
                }
                AppEvent::Action(Action::ChatCommand(text)) => {
                    spawn_chat_command(text.clone());
                }
                AppEvent::TraySettings => {
                    SETTINGS_WAKE_ACK.fetch_add(1,
                        std::sync::atomic::Ordering::SeqCst);
                    self.open_settings(ctx, "tray menu settings");
                }
                AppEvent::ReadyToast => {
                    // Wait for PoE2 foreground (Leonardo): the
                    // toast shows when he enters the game, on
                    // the game's monitor, not right away on
                    // whatever monitor has focus now. Over
                    // Settings or the overlay it is dropped.
                    if self.toast.request(self.show_settings, self.overlay.visible) {
                        log("ready toast pending until PoE2 foreground");
                        // Root parked off-screen OS-visible so
                        // frames keep running for the pending
                        // poll; the toast itself is a separate
                        // viewport, the overlay stays hidden.
                        #[cfg(windows)]
                        win32_offscreen_for_settings("ready toast pending root parked");
                        #[cfg(not(windows))]
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    }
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
        // Hidden in tray (Leonardo: CPU 0 open, 12% closed):
        // events above are drained so hotkey/tray can show us,
        // but a hidden window renders nothing, runs no mouse,
        // checking or skill polls and schedules no repaint.
        // Whatever wakes egui while hidden now costs ~nothing.
        if !app_surface_visible(self) {
            OVERLAY_WATCH_ACTIVE.store(false,
                std::sync::atomic::Ordering::SeqCst);
            COMPARE_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
            self.compare = None; self.compare_pinned = false;
            self.compare_panel_hovered = false;
            // One blank frame off-screen replaces the last item
            // drawing in the framebuffer; the next frame hides
            // for real. No repaint is scheduled after that, so
            // hidden CPU stays at zero.
            if self.clear_frame_pending == 1 {
                ctx.layer_painter(egui::LayerId::background())
                    .rect_filled(ctx.screen_rect(), 0.0, BG);
                self.clear_frame_pending = 2;
                ctx.request_repaint();
            } else if self.clear_frame_pending == 2 {
                self.clear_frame_pending = 0;
                log("close clear frame presented, hide to tray");
                #[cfg(windows)] win32_hide("close clear frame done");
                #[cfg(not(windows))]
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            return;
        }
        // Close button hides to tray, app and hotkeys stay alive.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_overlay(ctx);
        }
        self.overlay.settings_open = self.show_settings;
        if SETTINGS_ESCAPE_REQUEST.swap(false,
            std::sync::atomic::Ordering::SeqCst) && self.show_settings {
            // Layered Esc: hotkey capture, popup, focused
            // edit, then Settings.
            if self.hotkey_capture.take().is_some() {
                self.hotkey_capture_error.clear();
                set_hotkey_capture_active(false);
                log("hotkey capture cancelled with Esc");
            } else if ctx.memory(|mem| mem.any_popup_open()) {
                ctx.memory_mut(|mem| mem.close_popup());
            } else if let Some(id) = ctx.memory(|mem| mem.focused()) {
                ctx.memory_mut(|mem| mem.surrender_focus(id));
            } else {
                self.close_settings(ctx, "escape");
            }
            ctx.request_repaint();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && escape_closes_compare_first(self.compare.is_some(), self.show_settings) {
            // Quick view up: this Esc closes only it, the
            // overlay stays; Esc again closes the overlay.
            log("escape closes quick view only, overlay stays");
            self.compare = None; self.compare_pinned = false;
            self.compare_panel_hovered = false;
            COMPARE_PANEL_HOVERED.store(false, std::sync::atomic::Ordering::SeqCst);
            COMPARE_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
        } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.overlay.on_escape() {
            log("escape hide"); self.compare = None; self.compare_pinned = false;
            self.show_settings = false; self.overlay.settings_open = false;
            SETTINGS_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
            self.hide_overlay_reason(ctx, "escape");
        }
        // Hold Ctrl to keep the overlay, release closes it
        // (Leonardo 2026-12-25). Armed only by a Ctrl hold
        // observed while the overlay is up, so Alt+E without
        // Ctrl keeps the normal mouse-leave rules. Pin
        // (Ctrl+Alt+D) is the exception; settings, the ready
        // toast and the Open in Trade hold also survive a
        // release. Events above run first, so a pin pressed
        // in the same wake wins over the release. No repaint
        // poll: the keyboard hook wakes this frame on Ctrl
        // down/up and it skips frame pacing.
        let was_pinned = self.overlay.pinned;
        if self.overlay.on_ctrl(ctrl_held(ctx),
            self.trade_hold.suppresses_hide()
                || self.editing_filter || self.socket_editing
                || self.toast.is_active(),
            now_ms()) {
            log("ctrl release hide");
            self.hide_overlay_reason(ctx, "ctrl release");
            return;
        }
        // Hold Ctrl 2s pins (Leonardo): pin engages inside
        // on_ctrl above; sync once on the transition. While
        // the hold is counting, schedule exactly one wake at
        // the threshold, never a repaint poll (idle CPU).
        if self.overlay.pinned && !was_pinned {
            log("ctrl held 2s: overlay pinned, X Esc or click outside closes");
            lock_state(&self.state).pinned = true;
            OVERLAY_PINNED.store(true, std::sync::atomic::Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::AlwaysOnTop));
            self.mouse_leave.reset();
        } else if let Some(remaining) =
            self.overlay.ctrl_hold_pin_remaining_ms(now_ms()) {
            if remaining > 0 {
                ctx.request_repaint_after(
                    std::time::Duration::from_millis(remaining));
            }
        }
        // Non-Windows dev click-outside for a pinned overlay;
        // Windows uses the watcher thread (no-activate window
        // never sees game clicks as egui events).
        #[cfg(not(windows))]
        if self.overlay.pinned && !self.compare_panel_hovered
            && ctx.input(|i| i.pointer.primary_clicked()
                && i.pointer.hover_pos().is_none())
            && self.overlay.on_click_outside() {
            log("click outside pinned overlay hide");
            self.hide_overlay_reason(ctx, "click outside");
            return;
        }
        // Focus loss hides only if the overlay really had focus since
        // it was shown. If Windows kept focus on the game, staying up
        // is correct; hiding made Ctrl+D look like a crash in v0.1.1.
        // Open in Trade hold release: once foreground left PoE
        // (browser) and PoE is foreground again, release and
        // reset mouse tracking so it does not close at once.
        if self.trade_hold.active {
            #[cfg(windows)]
            {
                let (exe, title, _) = foreground_snapshot();
                let poe = hotkeys::classify_foreground(exe.as_deref(), title.as_deref(), None, 0)
                    == hotkeys::Foreground::Poe2;
                if self.trade_hold.on_foreground(poe) {
                    self.mouse_leave.reset();
                    log("open in trade hold released, PoE foreground again");
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        // Ctrl held holds overlay open through focus loss and
        // mouse leave; releasing it closes the overlay above
        // unless pinned. Fresh state for the focus rule here.
        self.overlay.ctrl_held = ctrl_held(ctx); // fresh GetAsyncKeyState
        // No repaint poll while Ctrl is held: the keyboard hook
        // wakes the UI on Ctrl down/up, and the mouse-leave
        // watcher reads CTRL_HELD_HOOK directly.
        if let Some(focused) = ctx.input(|i| i.viewport().focused) {
            let in_win32_grace = {
                #[cfg(windows)] { now_ms().saturating_sub(LAST_WIN32_SHOW_MS.load(std::sync::atomic::Ordering::SeqCst)) <= vaal_core::overlay::FOCUS_GRACE_MS }
                #[cfg(not(windows))] { false }
            };
            if !self.trade_hold.suppresses_hide() && !in_win32_grace && self.overlay.on_focus(focused, now_ms()) {
                log("focus loss hide"); self.compare = None; self.compare_pinned = false;
                self.hide_overlay_reason(ctx, "focus loss");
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
        if self.toast.is_pending() {
            if self.show_settings || self.overlay.visible {
                log("ready toast pending cancelled, real surface open");
                self.toast.dismiss();
            } else {
                #[cfg(windows)]
                {
                    if let Some(position) = toast_game_monitor_position(true) {
                        log("ready toast show, PoE2 foreground on its monitor");
                        // Root stays parked off-screen and the
                        // overlay stays hidden: only the toast
                        // viewport appears, bottom center.
                        win32_offscreen_for_settings("ready toast root parked");
                        self.toast.show(now_ms(), position);
                    }
                }
                #[cfg(not(windows))]
                {
                    let monitor = ctx.input(|i| i.viewport().monitor_size)
                        .unwrap_or(egui::vec2(1920.0, 1080.0));
                    let position = [((monitor.x - TOAST_SIZE[0]) / 2.0).max(4.0),
                                    (monitor.y - TOAST_SIZE[1] - 24.0).max(4.0)];
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                        egui::pos2(HIDDEN_START_POSITION[0], HIDDEN_START_POSITION[1])));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    self.toast.show(now_ms(), position);
                }
                if self.toast.is_pending() {
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
            }
        }
        if self.toast.expire(now_ms()) {
            log("ready toast auto hide to tray");
            // Toast viewport closes by not rendering it; the
            // parked root then presents one blank frame and
            // really hides, clearing its drawing.
            if !self.show_settings && !self.overlay.visible {
                self.clear_frame_pending = 1;
            }
            ctx.request_repaint();
        }
        if self.toast.is_showing() {
            // Own 4s timer, checked twice a second so a game
            // monitor change mid-toast repositions it bottom
            // center on the new screen. Eight wakes total,
            // never a repaint poll loop.
            #[cfg(windows)]
            if let Some(position) = toast_game_monitor_position(false) {
                if position != self.toast.position {
                    log("ready toast repositioned, game monitor changed");
                    self.toast.position = position;
                    ctx.send_viewport_cmd_to(
                        egui::ViewportId::from_hash_of("vaal-ready-toast"),
                        egui::ViewportCommand::OuterPosition(
                            egui::pos2(position[0], position[1])));
                }
            }
            let remaining = self.toast.until_ms.saturating_sub(now_ms());
            ctx.request_repaint_after(
                std::time::Duration::from_millis(remaining.clamp(1, 500)));
        }
        let root_blank = root_renders_blank(self.show_settings, self.overlay.visible);
        let panel_margin = if root_blank { 0.0 } else { d::APP_BORDER_WIDTH };
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)
            .stroke(egui::Stroke::new(panel_margin, BORDER))
            .inner_margin(egui::Margin::same(panel_margin))).show(ctx, |ui| {
            if root_blank {
                // Blank root parked off-screen; the toast, if
                // any, draws in its own viewport below.
            } else if self.show_settings {
                // Always render, drag included: the v0.1.60 render
                // skip blanked the content while dragging.
                egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                    self.settings_ui(ui);
                });
            } else {
                self.overlay(ui);
            }
        });
        self.render_inventory_marker(ctx);
        self.render_ready_toast(ctx);
        if self.settings_show_pending > 0 && self.show_settings {
            // Advance 1 to 2 to 3, then hold at 3 rendering
            // warm frames until the reveal gate passes. No
            // pacing sleep while pending, so this is two
            // vsync frames, never a visible delay.
            self.settings_show_pending =
                settings_pending_next(self.settings_show_pending);
            ctx.request_repaint();
        }
        if !self.show_settings && self.overlay.visible {
            self.render_compare(ctx);
        } else {
            self.compare = None; self.compare_pinned = false;
            self.editing_filter = false;
        }
        // Mouse leave auto hide like EE2: cursor entered the
        // overlay, then left it for the grace period. Exemptions:
        // pinned, settings open, eye compare panel hovered (or
        // still crossing the gap to it), dragging the header, or
        // editing a Min/Max field. Win32 cursor tracking because
        // the no-activate overlay gets no egui pointer events
        // while the mouse is over the game.
        if self.overlay.visible && !self.quit {
            if self.dragging_header
                && !ctx.input(|i| i.pointer.primary_down()) {
                self.dragging_header = false;
            }
            // Fresh GetAsyncKeyState in the hide path itself, not
            // the frame-start snapshot: Ctrl pressed after the
            // frame began still holds the overlay (Leonardo).
            self.overlay.ctrl_held = ctrl_held(ctx);
            let expedition_checking = lock_state(&self.state)
                .expedition.as_ref().is_some_and(|e| e.checking);
            let exempt = self.overlay.ctrl_held
                || self.trade_hold.suppresses_hide()
                || vaal_core::overlay::expedition_checking_holds_surface(
                    expedition_checking)
                || self.overlay.pinned
                || self.show_settings
                || self.compare_panel_hovered
                || self.dragging_header
                || self.editing_filter;
            let inside = cursor_inside_overlay(ctx);
            if let Some(inside) = inside {
                if self.mouse_leave.on_cursor(inside, exempt, now_ms()) {
                    log("mouse leave hide");
                    self.hide_overlay_reason(ctx, "mouse leave");
                }
            }
            // Windows: the background watcher thread polls the
            // cursor and hides; the UI schedules NO repaint for
            // mouse-leave (v0.4.10 still ~10% CPU idle, log
            // repaint causes were these poll lines). Publish
            // active/exempt for the watcher instead. Non-Windows
            // dev keeps the frame poll.
            #[cfg(windows)]
            {
                use std::sync::atomic::Ordering;
                // Pinned stays watched for click-outside; the
                // exempt flag keeps mouse-leave from closing it.
                OVERLAY_WATCH_ACTIVE.store(
                    !self.show_settings,
                    Ordering::SeqCst);
                OVERLAY_WATCH_EXEMPT.store(exempt, Ordering::SeqCst);
                OVERLAY_PINNED.store(self.overlay.pinned, Ordering::SeqCst);
                COMPARE_PANEL_HOVERED.store(
                    self.compare_panel_hovered, Ordering::SeqCst);
            }
            #[cfg(not(windows))]
            if !self.overlay.pinned && !self.show_settings {
                let poll_ms = if inside == Some(false) && self.mouse_leave.entered { 100 } else { 500 };
                ctx.request_repaint_after(std::time::Duration::from_millis(poll_ms));
            }
        }
        if !self.show_settings {
            let mut st = lock_state(&self.state);
            if st.skill_image_pending {
                if now_ms().saturating_sub(st.skill_image_pending_since_ms)
                    > 15_000 {
                    // Worker hung or died: stop repainting
                    // forever for an icon that may never land.
                    st.skill_image_pending = false;
                } else {
                    ctx.request_repaint_after(
                        std::time::Duration::from_millis(250));
                }
            }
        }
        if !self.show_settings && lock_state(&self.state).checking {
            // 4fps while checking or counting down the rate limit,
            // so the timer visibly ticks without a repaint loop.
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

/// Primary monitor work area and DPI. Settings always opens
/// centered on the primary monitor (Leonardo 2026-12-27):
/// a stale PoE rect on the secondary monitor used to win
/// over tray and cursor and Settings landed there.
#[cfg(windows)]
fn primary_monitor_work_dpi() -> Option<(WinRect, u32)> {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromPoint(pt: [i32; 2], flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    }
    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(monitor: *mut c_void, dpi_type: u32,
                            dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
    }
    unsafe {
        // MONITOR_DEFAULTTOPRIMARY.
        let monitor = MonitorFromPoint([0, 0], 1);
        if monitor.is_null() { return None; }
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(),
            rc_work: WinRect::default(), flags: 0 };
        if GetMonitorInfoW(monitor, &mut info) == 0 { return None; }
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        // MDT_EFFECTIVE_DPI.
        if GetDpiForMonitor(monitor, 0, &mut dpi_x, &mut dpi_y) != 0
            || dpi_x == 0 {
            dpi_x = 96;
        }
        Some((info.rc_work, dpi_x))
    }
}

/// Win+Shift+Left/Right while Settings is foreground: move
/// to the adjacent monitor, preserving size and relative
/// position. The frameless tool window is not a normal app
/// window, so the native Windows shortcut never applies;
/// handling it here keeps no taskbar button and no Alt-Tab.
#[cfg(windows)]
fn move_settings_to_adjacent_monitor(direction: i32) {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn EnumDisplayMonitors(dc: *mut c_void, clip: *const WinRect,
            callback: unsafe extern "system" fn(
                *mut c_void, *mut c_void, *mut WinRect, isize) -> i32,
            data: isize) -> i32;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
        fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void,
            x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    unsafe extern "system" fn collect(
        monitor: *mut c_void, _dc: *mut c_void,
        _rect: *mut WinRect, data: isize,
    ) -> i32 {
        let list = &mut *(data as *mut Vec<*mut c_void>);
        list.push(monitor);
        1
    }
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() {
        log("settings monitor move skipped: no hwnd");
        return;
    }
    unsafe {
        let mut monitors: Vec<*mut c_void> = Vec::new();
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(),
            collect, &mut monitors as *mut _ as isize);
        let mut works: Vec<WinRect> = monitors.iter().filter_map(|monitor| {
            let mut info = MonitorInfo {
                cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: WinRect::default(),
                rc_work: WinRect::default(), flags: 0 };
            if GetMonitorInfoW(*monitor, &mut info) != 0 {
                Some(info.rc_work)
            } else { None }
        }).collect();
        works.sort_by_key(|work| work.left);
        if works.len() < 2 {
            log(&format!("settings monitor move skipped: {} monitors", works.len()));
            return;
        }
        let mut rect = WinRect::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            log("settings monitor move skipped: GetWindowRect failed");
            return;
        }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let center_x = (rect.left + rect.right) / 2;
        let current = works.iter().position(|work|
            center_x >= work.left && center_x < work.right)
            .unwrap_or(0);
        let target_index = current as i32 + direction;
        if target_index < 0 || target_index as usize >= works.len() {
            log(&format!(
                "settings monitor move skipped: current={current} direction={direction} monitors={}",
                works.len()));
            return;
        }
        let from = works[current];
        let to = works[target_index as usize];
        let rel_x = rect.left - from.left;
        let rel_y = rect.top - from.top;
        let x = (to.left + rel_x).clamp(to.left,
            (to.right - w).max(to.left));
        let y = (to.top + rel_y).clamp(to.top,
            (to.bottom - h).max(to.top));
        // SWP_NOZORDER|SWP_NOSENDCHANGING, keep activation.
        let ok = SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h,
            0x0004 | 0x0400);
        log(&format!(
            "settings moved monitor direction={direction} rect={x},{y},{},{} ok={ok}",
            x + w, y + h));
    }
}

/// Settings drag following the cursor on its own thread:
/// SetWindowPos every 4ms while the left button is down, so the
/// window tracks the mouse even when an egui frame is heavy.
/// Content is never hidden or skipped (Leonardo v0.1.60/61).
#[cfg(windows)]
static DRAG_THREAD_RUNNING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(not(windows))]
fn start_cursor_drag_thread() {}
#[cfg(windows)]
fn start_cursor_drag_thread() {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst);
    if hwnd == 0 { return; }
    if DRAG_THREAD_RUNNING.swap(true, Ordering::SeqCst) { return; }
    if std::thread::Builder::new().spawn(move || {
        let _guard = BoolGuard(&DRAG_THREAD_RUNNING);
        #[link(name = "user32")]
        extern "system" {
            fn GetCursorPos(pt: *mut [i32; 2]) -> i32;
            fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
            fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32,
                            cx: i32, cy: i32, flags: u32) -> i32;
            fn GetAsyncKeyState(vk: i32) -> i16;
        }
        let hwnd = hwnd as *mut c_void;
        unsafe {
            let mut pt = [0i32; 2];
            let mut rect = WinRect::default();
            if GetCursorPos(&mut pt) == 0 || GetWindowRect(hwnd, &mut rect) == 0 {
                return;
            }
            let (ox, oy) = (pt[0] - rect.left, pt[1] - rect.top);
            // SWP_NOSIZE|NOZORDER|NOACTIVATE|NOSENDCHANGING
            let flags = 0x0001 | 0x0004 | 0x0010 | 0x0400;
            while GetAsyncKeyState(0x01) < 0 { // VK_LBUTTON
                let mut cur = [0i32; 2];
                if GetCursorPos(&mut cur) != 0 {
                    SetWindowPos(hwnd, std::ptr::null_mut(),
                        cur[0] - ox, cur[1] - oy, 0, 0, flags);
                }
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
        }
    }).is_err() {
        DRAG_THREAD_RUNNING.store(false, Ordering::SeqCst);
        log("settings drag spawn failed");
    }
}

/// Extended style for a background-only window: WS_EX_TOOLWINDOW
/// set, WS_EX_APPWINDOW clear, so Windows shows no taskbar button
/// (and no Alt-Tab entry) for overlay, settings or tray menu,
/// which all share this one HWND. Tray icon is the only presence,
/// like Exiled Exchange (Leonardo 2026-12-24).
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
fn background_exstyle(style: isize) -> isize {
    (style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
}

#[cfg(windows)]
fn apply_background_window_style(hwnd: isize) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: *mut c_void, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> isize;
        fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32,
                        cx: i32, cy: i32, flags: u32) -> i32;
    }
    if hwnd == 0 { return; }
    let hwnd = hwnd as *mut c_void;
    unsafe {
        let old = GetWindowLongPtrW(hwnd, -20); // GWL_EXSTYLE
        let new = background_exstyle(old);
        if new != old {
            SetWindowLongPtrW(hwnd, -20, new);
            // SWP_NOSIZE|NOMOVE|NOZORDER|NOACTIVATE|FRAMECHANGED:
            // make the shell drop the taskbar button immediately.
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0,
                         0x0001 | 0x0002 | 0x0004 | 0x0010 | 0x0020);
            log(&format!("background window style applied exstyle {old:#x} -> {new:#x}, no taskbar button"));
        }
    }
}

/// Toast viewport HWND, captured by title once it exists.
/// Its own window, never the overlay root HWND.
#[cfg(windows)]
static TOAST_HWND: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);

/// Find the toast viewport window by its exact title and
/// apply the background-only style, so it never gains a
/// taskbar button or Alt-Tab entry. Runs each showing frame
/// every showing frame: the viewport window is destroyed
/// on close, so a cached handle could be reused by Windows
/// for an unrelated window and must never be trusted.
#[cfg(windows)]
fn apply_toast_window_style() {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
    }
    let title: Vec<u16> = "Vaal Value ready toast".encode_utf16()
        .chain([0]).collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if !hwnd.is_null() && hwnd as isize != OVERLAY_HWND.load(Ordering::SeqCst) {
        if TOAST_HWND.swap(hwnd as isize, Ordering::SeqCst) != hwnd as isize {
            log(&format!("ready toast own HWND captured: {:#x}", hwnd as isize));
        }
        apply_background_window_style(hwnd as isize);
    }
}



/// Logical bottom-center position for the toast viewport on
/// the monitor PoE2 is foreground on, or None while the game
/// is not foreground. Physical work area and game DPI come
/// from Win32, so a second monitor at negative coordinates
/// and mixed scaling place it on the game screen, never on
/// whatever monitor happens to be focused at launch.
#[cfg(windows)]
fn toast_game_monitor_position(log_it: bool) -> Option<[f32; 2]> {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
        fn MonitorFromRect(rect: *const WinRect, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
        fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
    }
    let (exe, title, pid) = foreground_snapshot();
    if hotkeys::classify_foreground(exe.as_deref(), title.as_deref(),
        pid, std::process::id()) != hotkeys::Foreground::Poe2 {
        return None;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() { return None; }
        let mut rect = WinRect::default();
        if GetWindowRect(fg, &mut rect) == 0 { return None; }
        if let Ok(mut c) = LAST_POE_RECT.lock() {
            *c = Some((rect.left, rect.top, rect.right, rect.bottom));
        }
        LAST_POE_HWND.store(fg as isize,
            std::sync::atomic::Ordering::SeqCst);
        let monitor = MonitorFromRect(&rect, 2);
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(),
            rc_work: WinRect::default(), flags: 0 };
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let dpi = { let d = GetDpiForWindow(fg); if d == 0 { 96 } else { d } };
        let scale = dpi as f32 / 96.0;
        let work = vaal_core::overlay::RectI {
            left: info.rc_work.left, top: info.rc_work.top,
            right: info.rc_work.right, bottom: info.rc_work.bottom };
        let w = (TOAST_SIZE[0] * scale).round() as i32;
        let h = (TOAST_SIZE[1] * scale).round() as i32;
        let (x, y) = vaal_core::overlay::toast_position(work, w, h);
        if log_it {
            log(&format!(
                "ready toast position game monitor work={},{},{},{} dpi={dpi} physical={x},{y} logical={:.0},{:.0}",
                work.left, work.top, work.right, work.bottom,
                x as f32 / scale, y as f32 / scale));
        }
        Some([x as f32 / scale, y as f32 / scale])
    }
}

/// Keep winit/eframe visibility in sync with the Win32 show/hide.
/// Leonardo log 2026-12-25: overlay open 0.4% CPU, closed 10%,
/// no repaint fps lines after hide and tray Settings events sat
/// unprocessed. ShowWindow hid the HWND but winit still believed
/// the window visible, so eframe kept presenting the hidden GL
/// surface where vsync no longer blocks, saturating a core in
/// present outside update(). Visible(false) stops that paint;
/// Visible(true) plus request_repaint wakes it for real surfaces.
#[cfg(windows)]
fn sync_viewport_visible(visible: bool) {
    let ctx = HOOK_CTX.get().cloned();
    if let Some(ctx) = ctx {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(visible));
        ctx.request_repaint();
    }
}
/// Wake the UI for a Settings open from the input thread.
/// Leonardo log 2026-12-25 17:31:46Z: tray Settings chosen,
/// then nothing for 31s until he clicked again and quit.
/// v0.4.21 only queued ViewportCommand::Visible(true) through
/// the egui Context from this thread, but eframe applies
/// viewport commands inside a frame, and an invisible
/// viewport never runs a frame, so the command and the
/// TraySettings event sat queued forever. Ctrl+D works
/// because the check thread ShowWindows the HWND directly.
/// Same wake here, but off-screen: SetWindowPos with
/// SWP_SHOWWINDOW at x=-10000 makes the HWND OS-visible so
/// winit/eframe frames run again, without flashing the
/// stale last-search framebuffer on any monitor. The UI
/// then clears, renders Settings hidden (open_settings
/// win32_hide) and reveals at the real rect, which also
/// clears the off-screen position. No-op when already
/// visible (overlay or Settings already up).
#[cfg(windows)]
fn win32_wake_for_settings(reason: &str) {
    // Leonardo log 2026-12-25 22:52:44Z: after the clear-frame
    // close synced the viewport Visible(false), three tray
    // Settings clicks in a row produced no "ui received
    // event" line at all. External ShowWindow off-screen
    // plus request_repaint no longer woke a frame: winit
    // still believed the window invisible and dropped the
    // repaint, so the queued Visible(true) and the
    // TraySettings event sat forever. Ctrl+D never hit this
    // because win32_show brings the window to top and
    // foregrounds it, and those activation events run a
    // frame that applies the queued commands. Wake the same
    // way here, and retry until the UI ack moves.
    let ack_before = SETTINGS_WAKE_ACK.load(
        std::sync::atomic::Ordering::SeqCst);
    win32_wake_for_settings_once(reason);
    let reason = reason.to_string();
    std::thread::spawn(move || {
        for attempt in 1..=8 {
            std::thread::sleep(std::time::Duration::from_millis(300));
            if SETTINGS_WAKE_ACK.load(
                std::sync::atomic::Ordering::SeqCst) != ack_before {
                return;
            }
            log(&format!(
                "settings wake retry {attempt} ({reason}): UI ack not moved"));
            win32_wake_for_settings_once(&reason);
        }
        log(&format!(
            "settings wake gave up ({reason}): UI never acked"));
    });
}
#[cfg(windows)]
fn win32_wake_for_settings_once(reason: &str) {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32,
                        cx: i32, cy: i32, flags: u32) -> i32;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn BringWindowToTop(hwnd: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn InvalidateRect(hwnd: *mut c_void, rect: *const WinRect,
                          erase: i32) -> i32;
        fn UpdateWindow(hwnd: *mut c_void) -> i32;
    }
    sync_viewport_visible(true);
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() {
        log(&format!("win32 wake for settings ({reason}) FAILED: HWND not captured yet"));
        return;
    }
    unsafe {
        if IsWindowVisible(hwnd) != 0 {
            // Already up (overlay, Settings, or the off-screen
            // park from a swallowed wake): never move it, but
            // still activate and invalidate, because the
            // second and third tray clicks at 22:52:48Z and
            // 22:52:53Z took this branch and woke nothing.
            let fg = SetForegroundWindow(hwnd);
            BringWindowToTop(hwnd);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            UpdateWindow(hwnd);
            log(&format!("win32 wake for settings ({reason}): already visible, activate fg={fg} invalidate"));
            sync_viewport_visible(true);
            return;
        }
        apply_background_window_style(hwnd as isize);
        OVERLAY_FORCE_HIDE.store(false, Ordering::SeqCst);
        // SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW, topmost,
        // far left of every monitor (his second monitor is
        // negative-x but only -1920 wide).
        let pos_ok = SetWindowPos(hwnd, -1isize as *mut c_void,
            -10000, 0, 0, 0, 0x0001 | 0x0010 | 0x0040);
        let was_visible = ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE
        // Activation is the wake winit cannot drop; Settings
        // foregrounds on reveal anyway, so no focus surprise
        // beyond the Settings open he just asked for.
        BringWindowToTop(hwnd);
        let fg = SetForegroundWindow(hwnd);
        InvalidateRect(hwnd, std::ptr::null(), 0);
        UpdateWindow(hwnd);
        log(&format!("win32 wake for settings ({reason}): offscreen show SetWindowPos={pos_ok} ShowWindow was_visible={was_visible} IsWindowVisible={} activate fg={fg}",
            IsWindowVisible(hwnd)));
    }
    sync_viewport_visible(true);
}
/// Keep the shared HWND OS-visible but off every monitor
/// while the first Settings frame renders. SW_HIDE here
/// (v0.4.22 to v0.4.42) made winit mark the window
/// invisible, so the pending=2 reveal frame never ran and
/// Settings only opened on the second tray click, which
/// woke the HWND again (Leonardo 2026-12-25). Off-screen
/// visible keeps update() running, stale frame unseen,
/// and the next frame reveals at the real rect.
#[cfg(windows)]
fn win32_offscreen_for_settings(reason: &str) {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32,
                        cx: i32, cy: i32, flags: u32) -> i32;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }
    sync_viewport_visible(true);
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() {
        log(&format!("win32 offscreen for settings ({reason}): no HWND"));
        return;
    }
    apply_background_window_style(hwnd as isize);
    unsafe {
        // SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW, topmost.
        let pos_ok = SetWindowPos(hwnd, -1isize as *mut c_void,
            -10000, 0, 0, 0, 0x0001 | 0x0010 | 0x0040);
        ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE
        log(&format!("win32 offscreen for settings ({reason}): SetWindowPos={pos_ok} visible={}",
            IsWindowVisible(hwnd)));
    }
}
#[cfg(not(windows))]
#[allow(dead_code)]
fn win32_offscreen_for_settings(_reason: &str) {}
/// Move the shared HWND off every monitor AND resize it to
/// the final Settings size in the same SetWindowPos, so the
/// warm frames render and present at that exact size before
/// the reveal. The reveal then only moves the window, DWM
/// keeps the presented Settings frame, and no black cleared
/// surface ever reaches a monitor (Leonardo 2026-12-25:
/// Settings opened black, then rendered). Returns the final
/// logical size for the reveal gate. Same sizing rule as
/// win32_show for Settings: exact logical size times DPI,
/// clamped only to the work area.
#[cfg(windows)]
fn win32_offscreen_resize_for_settings(reason: &str) -> Option<[f32; 2]> {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32,
                        cx: i32, cy: i32, flags: u32) -> i32;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
        fn GetCursorPos(pt: *mut [i32; 2]) -> i32;
        fn MonitorFromPoint(pt: [i32; 2], flags: u32) -> *mut c_void;
        fn MonitorFromRect(rect: *const WinRect, flags: u32) -> *mut c_void;
        fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    }
    sync_viewport_visible(true);
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() {
        log(&format!("win32 offscreen resize for settings ({reason}): no HWND"));
        return None;
    }
    apply_background_window_style(hwnd as isize);
    unsafe {
        // Work area of the monitor Settings will reveal on:
        // the last PoE rect when known, else the cursor
        // monitor (tray click), else nearest to the HWND.
        let mut monitor = std::ptr::null_mut();
        if let Ok(c) = LAST_POE_RECT.lock() {
            if let Some((l, t, r, b)) = *c {
                let rect = WinRect { left: l, top: t, right: r, bottom: b };
                monitor = MonitorFromRect(&rect, 2);
            }
        }
        if monitor.is_null() {
            let mut pt = [0i32; 2];
            if GetCursorPos(&mut pt) != 0 {
                monitor = MonitorFromPoint(pt, 2);
            }
        }
        if monitor.is_null() { monitor = MonitorFromWindow(hwnd, 2); }
        let mut info = MonitorInfo { cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(), rc_work: WinRect::default(), flags: 0 };
        let (work, dpi) = match primary_monitor_work_dpi() {
            Some((work, dpi)) => (work, dpi),
            None => {
                let work = if !monitor.is_null()
                    && GetMonitorInfoW(monitor, &mut info) != 0 {
                    info.rc_work
                } else { WinRect { left: 0, top: 0, right: 1920, bottom: 1040 } };
                let dpi = { let d = GetDpiForWindow(hwnd);
                    if d == 0 { 96 } else { d } };
                (work, dpi)
            }
        };
        let scale = dpi as f32 / 96.0;
        let work_i = vaal_core::overlay::RectI {
            left: work.left, top: work.top, right: work.right, bottom: work.bottom };
        let (w, h) = vaal_core::overlay::responsive_size_for(
            None, work_i, SETTINGS_SIZE, scale, false);
        // SWP_NOACTIVATE|SWP_SHOWWINDOW, topmost, off-screen,
        // at the final size: resize happens unseen here.
        let pos_ok = SetWindowPos(hwnd, -1isize as *mut c_void,
            -10000, 0, w, h, 0x0010 | 0x0040);
        ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE
        log(&format!("win32 offscreen resize for settings ({reason}): SetWindowPos={pos_ok} size={w}x{h} dpi={dpi} visible={}",
            IsWindowVisible(hwnd)));
        Some([w as f32 / scale, h as f32 / scale])
    }
}
#[cfg(windows)]
fn win32_show(reason: &str, logical_size: [f32; 2], anchor_to_foreground: bool) {
    sync_viewport_visible(true);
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
        fn MonitorFromPoint(pt: [i32; 2], flags: u32) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" { fn GetLastError() -> u32; }
    OVERLAY_FORCE_HIDE.store(false, Ordering::SeqCst);
    // Fresh show: mouse-leave watcher starts un-entered, so the
    // cursor sitting on the item outside the overlay can never
    // hide the price check it just opened.
    OVERLAY_WATCH_RESET.fetch_add(1, Ordering::SeqCst);
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() {
        log(&format!("win32 show ({reason}) FAILED: HWND not captured yet"));
        return;
    }
    // Reassert on every show, before the dedupe return: overlay,
    // settings must never gain a taskbar button.
    apply_background_window_style(hwnd as isize);
    unsafe {
        let fg = GetForegroundWindow();
        let mut fg_rect = WinRect::default();
        // Anchor is the PoE2 window only. Any large foreground
        // window used to count, so moving the mouse to the
        // second monitor made Muse the anchor, overwrote
        // LAST_POE_RECT with its rect and the overlay opened
        // on the other monitor (Leonardo 2026-12-25, log
        // poe_rect=-1726,96,-526,896). Non-PoE foreground falls
        // back to the last real PoE rect below.
        let fg_is_poe = if anchor_to_foreground {
            let (exe, title, pid) = foreground_snapshot();
            hotkeys::classify_foreground(exe.as_deref(), title.as_deref(),
                pid, std::process::id()) == hotkeys::Foreground::Poe2
        } else { false };
        let mut have_fg = anchor_to_foreground && fg_is_poe && !fg.is_null() && fg != hwnd
            && GetWindowRect(fg, &mut fg_rect) != 0;
        if have_fg && (fg_rect.right - fg_rect.left < 1000 || fg_rect.bottom - fg_rect.top < 600) {
            // Tray click foreground is taskbar/tray popup, never an
            // anchor: it shrank the window to a tiny popup (v0.1.54).
            have_fg = false;
        }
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
        let mut cursor_pt = [0i32; 2];
        let have_cursor = GetCursorPos(&mut cursor_pt) != 0;
        // Settings centers on the user's screen: game monitor
        // when known, else the cursor monitor (tray click).
        // The HWND sits off-screen at x=-10000 while warming,
        // so MonitorFromWindow would pick the leftmost monitor.
        let monitor = if have_fg { MonitorFromRect(&fg_rect, 2) }
            else if logical_size == SETTINGS_SIZE && have_cursor {
                MonitorFromPoint(cursor_pt, 2)
            } else { MonitorFromWindow(hwnd, 2) };
        let mut info = MonitorInfo { cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect::default(), rc_work: WinRect::default(), flags: 0 };
        let have_info = !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0;
        let primary = if logical_size == SETTINGS_SIZE {
            primary_monitor_work_dpi()
        } else { None };
        let (work, dpi) = match primary {
            Some((work, dpi)) => (work, dpi),
            None => {
                let work = if have_info { info.rc_work }
                    else { WinRect { left: 0, top: 0, right: 1920, bottom: 1040 } };
                let dpi = { let d = GetDpiForWindow(hwnd);
                    if d == 0 { 96 } else { d } };
                (work, dpi)
            }
        };
        let scale = dpi as f32 / 96.0;
        let anchor_tmp = if have_fg { Some(vaal_core::overlay::RectI {
            left: fg_rect.left, top: fg_rect.top, right: fg_rect.right, bottom: fg_rect.bottom }) } else { None };
        let work_tmp = vaal_core::overlay::RectI { left: work.left, top: work.top, right: work.right, bottom: work.bottom };
        let full_height = logical_size != SETTINGS_SIZE;
        let (w, h) = vaal_core::overlay::responsive_size_for(anchor_tmp, work_tmp, logical_size, scale, full_height);
        let anchor = if have_fg { Some(vaal_core::overlay::RectI {
            left: fg_rect.left, top: fg_rect.top, right: fg_rect.right, bottom: fg_rect.bottom }) }
            else { None };
        let work_i = vaal_core::overlay::RectI {
            left: work.left, top: work.top, right: work.right, bottom: work.bottom };
        let cursor = if have_cursor { Some((cursor_pt[0], cursor_pt[1])) } else { None };
        // Cursor side positions the price check only
        // (merchant/stash left panel vs inventory right panel,
        // like EE2), from the cursor captured at the Ctrl+D
        // press, never the live cursor after the copy delay.
        // Settings, expedition, pin and toast keep their fixed
        // spot wherever the cursor is.
        // Item side decides even with merchant/stash open
        // (Leonardo 2026-12-25): cursor captured at the press
        // over the merchant/stash opens beside that panel,
        // over the inventory opens beside the inventory.
        let pos_cursor = if reason == "ctrl+d valid item" {
            ctrl_d_cursor()
        } else { None };
        let (mut x, mut y) = if logical_size == SETTINGS_SIZE {
            // Settings opens centered on the user's screen
            // (Leonardo 2026-12-25), never beside the inventory
            // like the price check overlay.
            vaal_core::overlay::centered_position(work_i, w, h)
        } else {
            vaal_core::overlay::overlay_position_beside_panel(anchor, work_i, w, h, pos_cursor)
        };
        if reason == "pin" {
            // Pinning an already open overlay must never move it:
            // the cursor is inside the overlay (middle zone), so
            // cursor-side positioning would jump a merchant-side
            // overlay back beside the inventory.
            let mut cur = WinRect::default();
            GetWindowRect(hwnd, &mut cur);
            if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0
                && cur.right - cur.left == w && cur.bottom - cur.top == h {
                x = cur.left; y = cur.top;
            }
        }
        log(&format!("win32 show ({reason}): poe_rect={} cursor={cursor:?} pos_cursor={pos_cursor:?} monitor_work={},{},{},{} dpi={dpi} chosen_rect={x},{y},{},{} centered_settings={}",
            if have_fg { format!("{},{},{},{}", fg_rect.left, fg_rect.top, fg_rect.right, fg_rect.bottom) }
            else { "none".into() },
            work.left, work.top, work.right, work.bottom, x + w, y + h,
            logical_size == SETTINGS_SIZE));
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
        // Force the full-height rect (Leonardo: height did not
        // grow): if winit/egui restored a shorter window over
        // the Win32 rect, set it again with FRAMECHANGED and
        // log the forced result instead of accepting it.
        if full_height && (after.right - after.left != w || after.bottom - after.top != h) {
            let forced = SetWindowPos(hwnd, -1isize as *mut c_void, x, y, w, h,
                flags | 0x0020); // SWP_FRAMECHANGED
            let mut forced_rect = WinRect::default();
            GetWindowRect(hwnd, &mut forced_rect);
            log(&format!("win32 show ({reason}) forced full height: SetWindowPos={forced} rect_after={},{},{},{} wanted={x},{y},{},{}",
                forced_rect.left, forced_rect.top, forced_rect.right, forced_rect.bottom,
                x + w, y + h));
        }
    }
}

/// Hand foreground back to PoE2 before the clipboard copy
/// when our own overlay holds it. Switching items with the
/// overlay already open (Leonardo 2026-12-27): clicking
/// overlay controls activated our window, the gate ignored
/// Ctrl+D entirely, and even past the gate the synthetic
/// Ctrl+C would land on us instead of the hovered item.
/// We own the foreground window in that case, so Windows
/// lets us give it away; poll briefly in the worker (never
/// the hook) until the game really is foreground, capped,
/// so the copy that follows reaches the game. No-op when
/// PoE2 already has foreground, the normal first Ctrl+D.
#[cfg(windows)]
fn return_foreground_to_poe() {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn BringWindowToTop(hwnd: *mut c_void) -> i32;
    }
    let poe = LAST_POE_HWND.load(Ordering::SeqCst) as *mut c_void;
    let ours = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if poe.is_null() || ours.is_null() { return; }
    if unsafe { GetForegroundWindow() } != ours { return; }
    let ok = unsafe { SetForegroundWindow(poe) };
    unsafe { BringWindowToTop(poe) };
    let mut waited_ms = 0;
    while unsafe { GetForegroundWindow() } != poe && waited_ms < 200 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        waited_ms += 10;
    }
    log(&format!("foreground returned to PoE before copy: set={ok} waited_ms={waited_ms} poe_foreground={}",
        unsafe { GetForegroundWindow() } == poe));
}

#[cfg(windows)]
static CTRL_HELD_HOOK: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
fn ctrl_held(_ctx: &egui::Context) -> bool {
    // Hook state first (left Ctrl tracked on keydown/keyup):
    // GetAsyncKeyState alone missed the hold while the mouse
    // left the no-activate overlay over the game.
    if CTRL_HELD_HOOK.load(std::sync::atomic::Ordering::SeqCst) { return true; }
    #[link(name = "user32")]
    extern "system" { fn GetAsyncKeyState(vk: i32) -> i16; }
    unsafe {
        GetAsyncKeyState(0xA2) < 0 // VK_LCONTROL
            || GetAsyncKeyState(0xA3) < 0 // VK_RCONTROL
            || GetAsyncKeyState(0x11) < 0 // VK_CONTROL
    }
}
#[cfg(not(windows))]
fn ctrl_held(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.modifiers.ctrl)
}

/// Is the cursor inside the overlay window rect right now?
/// Win32 GetCursorPos + GetWindowRect on the captured HWND, so it
/// works while PoE2 has focus and egui sees no pointer events.
/// None when the window is hidden or not captured yet.
#[cfg(windows)]
fn cursor_inside_overlay(_ctx: &egui::Context) -> Option<bool> {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(pt: *mut [i32; 2]) -> i32;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() { return None; }
    unsafe {
        if IsWindowVisible(hwnd) == 0 { return None; }
        let mut pt = [0i32; 2];
        if GetCursorPos(&mut pt) == 0 { return None; }
        let mut rect = WinRect::default();
        if GetWindowRect(hwnd, &mut rect) == 0 { return None; }
        Some(pt[0] >= rect.left && pt[0] < rect.right
            && pt[1] >= rect.top && pt[1] < rect.bottom)
    }
}
#[cfg(windows)]
fn cursor_inside_overlay_detached() -> Option<bool> {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(pt: *mut [i32; 2]) -> i32;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() { return None; }
    unsafe {
        if IsWindowVisible(hwnd) == 0 { return None; }
        let mut pt = [0i32; 2];
        if GetCursorPos(&mut pt) == 0 { return None; }
        let mut rect = WinRect::default();
        if GetWindowRect(hwnd, &mut rect) == 0 { return None; }
        Some(pt[0] >= rect.left && pt[0] < rect.right
            && pt[1] >= rect.top && pt[1] < rect.bottom)
    }
}
#[cfg(not(windows))]
fn cursor_inside_overlay(ctx: &egui::Context) -> Option<bool> {
    Some(ctx.input(|i| i.pointer.hover_pos().is_some()))
}

#[cfg(windows)]
fn left_button_down_detached() -> bool {
    #[link(name = "user32")]
    extern "system" { fn GetAsyncKeyState(vk: i32) -> i16; }
    unsafe { GetAsyncKeyState(0x01) < 0 } // VK_LBUTTON
}

/// Background mouse-leave watcher (Windows). Polls the cursor
/// against the overlay rect every 100ms on its own thread and
/// hides once, waking the UI a single time. This replaces the
/// UI repaint poll that kept the full overlay redrawing while
/// idle (Leonardo ~10% CPU doing nothing, v0.4.10 log repaint
/// causes at the poll lines). Exemptions arrive via atomics
/// from the UI frame; Ctrl is read live from the hook state.
#[cfg(windows)]
fn spawn_mouse_leave_watcher() {
    use std::sync::atomic::Ordering;
    std::thread::spawn(move || {
        let mut tracker = MouseLeaveTracker::default();
        let mut seen_reset = OVERLAY_WATCH_RESET.load(Ordering::SeqCst);
        let mut prev_left_down = false;
        loop {
            // 50ms while a surface is watched so a short
            // click outside is not missed; 500ms in tray,
            // where there is nothing to watch.
            let active = OVERLAY_WATCH_ACTIVE.load(Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(
                if active { 50 } else { 500 }));
            let left_down = left_button_down_detached();
            let click_edge = left_down && !prev_left_down;
            prev_left_down = left_down;
            let reset = OVERLAY_WATCH_RESET.load(Ordering::SeqCst);
            if reset != seen_reset { seen_reset = reset; tracker.reset(); }
            if !OVERLAY_WATCH_ACTIVE.load(Ordering::SeqCst) {
                tracker.reset();
                continue;
            }
            let Some(inside) = cursor_inside_overlay_detached() else {
                tracker.reset();
                continue;
            };
            // Pinned overlay: X, Esc or click outside closes.
            // A fresh left-click while the cursor is outside
            // the overlay (and not over the quick view panel)
            // hides it; the UI wake syncs pin and compare.
            if click_edge && OVERLAY_PINNED.load(Ordering::SeqCst)
                && !inside
                && !COMPARE_PANEL_HOVERED.load(Ordering::SeqCst)
                && !SETTINGS_OPEN.load(Ordering::SeqCst) {
                log("click outside pinned overlay hide (watcher thread)");
                OVERLAY_PINNED.store(false, Ordering::SeqCst);
                OVERLAY_WATCH_ACTIVE.store(false, Ordering::SeqCst);
                tracker.reset();
                win32_hide_clearing("click outside");
                wake_ui();
                continue;
            }
            let exempt = OVERLAY_WATCH_EXEMPT.load(Ordering::SeqCst)
                || CTRL_HELD_HOOK.load(Ordering::SeqCst)
                || SETTINGS_OPEN.load(Ordering::SeqCst);
            if tracker.on_cursor(inside, exempt, now_ms()) {
                log("mouse leave hide (watcher thread)");
                OVERLAY_WATCH_ACTIVE.store(false, Ordering::SeqCst);
                win32_hide_clearing("mouse leave");
                wake_ui();
            }
        }
    });
}
#[cfg(not(windows))]
fn spawn_mouse_leave_watcher() {}

#[cfg(windows)]
fn win32_hide(reason: &str) -> bool {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }
    // Final hide only: never queue another external close.
    // Setting OVERLAY_FORCE_HIDE here left a stale flag that
    // a later frame consumed against an already hidden UI,
    // stranding the HWND off-screen visible (Esc dead).
    // Settings-open clear renders one hidden Settings frame
    // before reveal, so that hide must not stop eframe updates.
    if reason != "settings open clear stale frame" {
        sync_viewport_visible(false);
    }
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() { log(&format!("win32 hide ({reason}): no HWND")); return false; }
    unsafe {
        let was_visible = IsWindowVisible(hwnd) != 0;
        ShowWindow(hwnd, 0); // SW_HIDE
        log(&format!("win32 hide ({reason}): was_visible={was_visible}"));
        was_visible
    }
}
#[cfg(not(windows))]
fn win32_hide(_reason: &str) -> bool { false }

/// Close from a non-UI thread (watcher, escape hook): move
/// off-screen visible instead of SW_HIDE, so the UI wake can
/// clear the last search and present one blank frame before
/// the real hide. SW_HIDE here left the item drawing in the
/// framebuffer and stopped frames from running to clear it.
#[cfg(windows)]
fn win32_hide_clearing(reason: &str) {
    clear_inventory_marker();
    if reason != "ctrl+d no valid item" {
        PRICE_CHECK_PRESS_SEQ.fetch_add(1,
            std::sync::atomic::Ordering::SeqCst);
        PRICE_CHECK_ITEM_READY.store(0,
            std::sync::atomic::Ordering::SeqCst);
    }
    OVERLAY_SURFACE_OPEN.store(false,
        std::sync::atomic::Ordering::SeqCst);
    win32_offscreen_for_settings(reason);
    OVERLAY_FORCE_HIDE.store(true, std::sync::atomic::Ordering::SeqCst);
    INTERACTION_WAKE.store(true, std::sync::atomic::Ordering::SeqCst);
    log(&format!("win32 hide clearing ({reason}): offscreen, UI clears drawing"));
    // Wake after the flag is set, never before: the Esc hook
    // requests a repaint before spawning this thread, and a
    // frame that ran in between used to leave the flag with
    // no wake behind it, stranding the off-screen window.
    wake_ui();
}
#[cfg(not(windows))]
fn win32_hide_clearing(_reason: &str) {}

/// True only when the shared window is actually on a monitor.
/// The clear-frame close parks it OS-visible at x=-10000, so
/// IsWindowVisible alone made the Esc hook swallow every Esc
/// meant for the game while no overlay was on screen
/// (Leonardo log 2026-12-25 21:30:51Z to 21:31:43Z, Esc
/// repeated, nothing opened). A second monitor at negative x
/// still counts: only the -10000 park is off-screen.
#[cfg(windows)]
fn win32_window_on_screen(hwnd: *mut std::ffi::c_void) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowRect(hwnd: *mut std::ffi::c_void, rect: *mut WinRect) -> i32;
    }
    if hwnd.is_null() { return false; }
    let mut rect = WinRect::default();
    unsafe { GetWindowRect(hwnd, &mut rect) != 0 && rect.right > -5000 }
}

/// Wake the UI from a worker thread after it lands new
/// state. Checking frames repaint at 4fps, but that chain
/// only exists while a frame ran with checking=true; a
/// result landing after it ended must paint by itself.
#[cfg(windows)]
fn wake_ui() {
    if let Some(ctx) = HOOK_CTX.get() { ctx.request_repaint(); }
}
#[cfg(not(windows))]
fn wake_ui() {}

/// Temporary HWND hide for the Alt+E screenshot only.
/// This is NOT a close: it must not set OVERLAY_FORCE_HIDE
/// or sync the eframe viewport invisible. Leonardo log
/// 2026-12-25 19:48:01Z: show rect 1074,0,1674,1432 and
/// 6 rewards recognized, yet the panel was a black screen.
/// Race: the UI event set overlay.visible=true, then the
/// capture hide's FORCE_HIDE landed in a later frame and
/// hid the overlay in UI state, then win32_show revealed
/// the HWND while app_surface_visible() stayed false, so
/// update() returned early forever and nothing painted.
/// SW_HIDE alone keeps the panel out of the screenshot
/// while UI visibility state survives to the show.
#[cfg(windows)]
fn win32_hide_for_capture(reason: &str) -> bool {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }
    let hwnd = OVERLAY_HWND.load(Ordering::SeqCst) as *mut c_void;
    if hwnd.is_null() {
        log(&format!("win32 hide for capture ({reason}): no HWND"));
        return false;
    }
    unsafe {
        let was_visible = IsWindowVisible(hwnd) != 0;
        ShowWindow(hwnd, 0); // SW_HIDE, capture only
        log(&format!("win32 hide for capture ({reason}): was_visible={was_visible}"));
        was_visible
    }
}
#[cfg(not(windows))]
fn win32_hide_for_capture(_reason: &str) -> bool { false }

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
        Action::PinToggle => {
            if OVERLAY_SURFACE_OPEN.load(std::sync::atomic::Ordering::SeqCst)
                && !SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst) {
                win32_show("pin", OVERLAY_SIZE, true);
            } else {
                log("pin ignored: no item surface open");
            }
        }
        Action::Menu => {
            // Never reveal here: the shared framebuffer still
            // holds the last item search. The UI event clears
            // it, renders Settings hidden, then reveals.
            let open = SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst);
            log(&format!("dispatch menu: settings_open={open}, UI reveals after clear"));
            win32_wake_for_settings("menu");
        }
        Action::Wiki => {
            // Wiki is for the current item only. No item means
            // no page: Alt+W movement plus loot highlight must
            // never open the generic wiki.
            match lock_state(state).item.as_ref()
                .map(|i| if i.name.is_empty() { i.base.clone() } else { i.name.clone() }) {
                Some(name) => open_url(&hotkeys::wiki_url(&name)),
                None => log("wiki ignored: no current item"),
            }
        }
        Action::ChatCommand(text) => {
            spawn_chat_command(text.clone());
        }
        Action::Expedition => {
            log("dispatch expedition: capturing pillar before overlay shows");
            run_expedition(state.clone(), settings);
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
        // Same foreground window: reuse process, title and
        // pid instead of OpenProcess plus two text queries
        // on every matched hotkey and Esc.
        static CACHE: Mutex<Option<(usize, Option<String>,
            Option<String>, Option<u32>)>> = Mutex::new(None);
        let mut raw_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut raw_pid);
        let pid = if raw_pid == 0 { None } else { Some(raw_pid) };
        if let Ok(cache) = CACHE.lock() {
            if let Some((cached_hwnd, process, title, cached_pid)) = &*cache {
                // HWND reuse after PoE closes must never inherit
                // PoE identity. PID is revalidated every call.
                if *cached_hwnd == hwnd as usize && *cached_pid == pid {
                    return (process.clone(), title.clone(), pid);
                }
            }
        }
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
        if let Ok(mut cache) = CACHE.lock() {
            *cache = Some((hwnd as usize, process_name.clone(),
                title.clone(), pid));
        }
        (process_name, title, pid)
    }
}



/// Fast foreground class for the hook callback: cached
/// PoE2 hwnd plus pid in atomics, revalidated by pid on
/// every press so HWND reuse never inherits PoE identity.
/// Full snapshot only on a new foreground window. Returns
/// class plus process and title for the worker log; on the
/// cached path those stay None and the log reads unknown,
/// decision correctness never depends on them.
#[cfg(windows)]
static FG_POE_HWND: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(windows)]
static FG_POE_PID: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
#[cfg(windows)]
fn foreground_fast() -> (hotkeys::Foreground, Option<String>, Option<String>) {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
    }
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return (hotkeys::Foreground::Other, None, None);
    }
    let mut raw_pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut raw_pid); }
    if raw_pid == std::process::id() {
        return (hotkeys::Foreground::OwnApp, None, None);
    }
    if raw_pid != 0
        && FG_POE_HWND.load(Ordering::SeqCst) == hwnd as usize
        && FG_POE_PID.load(Ordering::SeqCst) == raw_pid {
        return (hotkeys::Foreground::Poe2, None, None);
    }
    let (process, title, pid) = foreground_snapshot();
    let class = hotkeys::classify_foreground(
        process.as_deref(), title.as_deref(), pid,
        std::process::id());
    if class == hotkeys::Foreground::Poe2 {
        FG_POE_HWND.store(hwnd as usize, Ordering::SeqCst);
        FG_POE_PID.store(raw_pid, Ordering::SeqCst);
    }
    (class, process, title)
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
    tx: Option<EventMailbox>,
    ctx: Option<egui::Context>,
    status: Option<Arc<Mutex<HotkeyStatus>>>,
    state: Option<Arc<Mutex<CheckState>>>,
    settings_shared: Option<Arc<Mutex<Settings>>>,
}
/// Repeat tracking without a mutex: every keyup in game used to
/// lock HOOK_STATE just to remove the key from a HashSet, and
/// every named keydown locked it to insert. Two atomic words
/// cover every vk the hook names (letters, Space, F1-F12).
#[cfg(windows)]
static HOOK_DOWN: [std::sync::atomic::AtomicU64; 2] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];
#[cfg(windows)]
fn hook_mark_down(vk: u32) -> bool {
    if vk >= 128 { return false; }
    let bit = 1u64 << (vk % 64);
    HOOK_DOWN[(vk / 64) as usize]
        .fetch_or(bit, std::sync::atomic::Ordering::SeqCst) & bit != 0
}
#[cfg(windows)]
fn hook_clear_down(vk: u32) {
    if vk >= 128 { return; }
    let bit = 1u64 << (vk % 64);
    HOOK_DOWN[(vk / 64) as usize]
        .fetch_and(!bit, std::sync::atomic::Ordering::SeqCst);
}
#[cfg(windows)]
fn hook_is_down(vk: u32) -> bool {
    if vk >= 128 { return false; }
    let bit = 1u64 << (vk % 64);
    HOOK_DOWN[(vk / 64) as usize]
        .load(std::sync::atomic::Ordering::SeqCst) & bit != 0
}
/// Physical modifier sides tracked from hook events only.
/// Injected keys return before this is touched, so our synthetic
/// Ctrl+C release cannot erase a Ctrl Leonardo still holds.
/// GetAsyncKeyState did exactly that: his 2026-12-26 log shows
/// Ctrl+Alt+D after Ctrl+D as ctrl=false alt=true three times,
/// pin never matched, while the 2s hold pin from hook state
/// worked. Async state stays a fallback for a modifier already
/// down before the hook was installed.
#[cfg(windows)]
static MODIFIER_MASK: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
/// Last physical keydown, repeats included, per modifier
/// family: Ctrl, Alt, Shift, Win. A real hold repeats, so
/// the age stays small; a phantom bit from a missed release
/// ages past the stale gate and reconciles away at the
/// next fresh press. No polling, read only inside the hook.
#[cfg(windows)]
static MODIFIER_LAST_DOWN_MS: [std::sync::atomic::AtomicU64; 4] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];
#[cfg(windows)]
fn hook_update_modifier(vk: u32, raw_vk: u32, scan_code: u32,
                        flags: u32, down: bool) -> u32 {
    use std::sync::atomic::Ordering;
    if down {
        if let Some(family) = hotkeys::modifier_family_index(vk) {
            MODIFIER_LAST_DOWN_MS[family].store(now_ms(), Ordering::SeqCst);
        }
    }
    let old = MODIFIER_MASK.load(Ordering::SeqCst);
    let mask = MODIFIER_MASK
        .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |m| {
            Some(hotkeys::update_modifier_mask(m, vk, down))
        })
        .map(|old| hotkeys::update_modifier_mask(old, vk, down))
        .unwrap_or_else(|old| old);
    CTRL_HELD_HOOK.store(hotkeys::modifier_mask_state(mask).0,
        Ordering::SeqCst);
    if mask != old {
        // Transitions only, repeats never log: the next
        // stuck key report reads the exact down and up
        // sequence instead of guessing which key it was.
        log(&format!(
            "modifier transition vk={vk:#x} raw={raw_vk:#x} down={down} mask={old:#x}->{mask:#x} scan={scan_code:#x} flags={flags:#x}"));
    }
    mask
}
/// Clear phantom modifier bits before matching a fresh
/// press. Leonardo 2026-12-28, v0.4.165: pin, click
/// outside, plain D matched Ctrl+D four times in Muse,
/// mask 0x4, left Ctrl release never reached the mask.
/// Async state plus last-down age separate a phantom from
/// a real hold, whose keydown repeats keep the age small
/// and whose Ctrl async state our synthetic copy release
/// poisons. Fresh presses only: a D repeat mid-hold, Alt
/// joining for the pin, never reconciles.
#[cfg(windows)]
fn hook_reconcile_stale_modifiers(flags: u32) -> u32 {
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" { fn GetAsyncKeyState(vk: i32) -> i16; }
    let old = MODIFIER_MASK.load(Ordering::SeqCst);
    if old == 0 { return old; }
    let async_state = unsafe { hotkeys::ModifierAsync {
        ctrl: GetAsyncKeyState(0x11) < 0,
        alt: GetAsyncKeyState(0x12) < 0 || flags & 0x20 != 0,
        shift: GetAsyncKeyState(0x10) < 0,
        win: GetAsyncKeyState(0x5B) < 0
            || GetAsyncKeyState(0x5C) < 0,
    } };
    let now = now_ms();
    let ages = MODIFIER_LAST_DOWN_MS.each_ref().map(|last| {
        let last = last.load(Ordering::SeqCst);
        if last == 0 { u64::MAX } else { now.saturating_sub(last) }
    });
    let (mask, cleared) =
        hotkeys::reconcile_stale_modifiers(old, async_state, ages);
    if cleared != 0 {
        MODIFIER_MASK.store(mask, Ordering::SeqCst);
        CTRL_HELD_HOOK.store(hotkeys::modifier_mask_state(mask).0,
            Ordering::SeqCst);
        log(&format!(
            "stale modifier cleared cleared={cleared:#x} mask={old:#x}->{mask:#x} async_ctrl={} async_alt={} async_shift={} async_win={} ages_ms={ages:?}",
            async_state.ctrl, async_state.alt,
            async_state.shift, async_state.win));
    }
    mask
}
/// Actions already fired during the current physical hold of
/// each named key, one mask per key slot. Adding Alt while D
/// is still held turns its auto repeat into Ctrl+Alt+D, a new
/// action that must fire; repeats of an action already fired
/// in this hold never refire. Cleared on key release.
#[cfg(windows)]
static HOOK_FIRED: [std::sync::atomic::AtomicU32;
    hotkeys::HOTKEY_KEY_SLOTS] =
    [const { std::sync::atomic::AtomicU32::new(0) };
        hotkeys::HOTKEY_KEY_SLOTS];
/// True when no binding uses Space without Shift, so a plain
/// Space press (dodge roll in game) can pass straight through
/// the hook without locking state or matching bindings. Set
/// once from the real bindings before the hook is installed;
/// a custom plain/Ctrl/Alt+Space binding turns it off.
#[cfg(windows)]
static SPACE_WITHOUT_SHIFT_PASSES: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static HOOK_STATE: std::sync::OnceLock<Mutex<HookState>> = std::sync::OnceLock::new();
#[cfg(windows)]
fn hook_state() -> &'static Mutex<HookState> {
    HOOK_STATE.get_or_init(|| Mutex::new(HookState {
        tx: None, ctx: None, status: None, state: None, settings_shared: None,
    }))
}


/// Hook callback budget (audit 2026-12-28): the low level
/// keyboard callback only reads atomics, matches the
/// immutable binding snapshot and try_sends one small job.
/// No log, no format, no thread spawn and no state lock in
/// the callback, Windows removes slow low level hooks and
/// every millisecond there is input lag in game. Four
/// pre-spawned workers run the jobs, same parallelism the
/// old per-press spawn had, bounded queue of 64.
#[cfg(windows)]
struct HookSnapshot {
    tx: EventMailbox,
    status: Arc<Mutex<HotkeyStatus>>,
    state: Arc<Mutex<CheckState>>,
    settings_shared: Arc<Mutex<Settings>>,
}
#[cfg(windows)]
static HOOK_SNAPSHOT: std::sync::OnceLock<HookSnapshot> =
    std::sync::OnceLock::new();
#[cfg(windows)]
static HOOK_CTX: std::sync::OnceLock<egui::Context> =
    std::sync::OnceLock::new();
/// Live bindings for the hook callback. Settings capture
/// swaps this pointer to a new leaked immutable vec, so a
/// changed hotkey applies at once with no callback lock.
#[cfg(windows)]
static HOOK_BINDINGS_PTR: std::sync::atomic::AtomicPtr<
    Vec<(hotkeys::Binding, Action)>> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
/// While a Settings capture button waits for keys, the hook
/// passes named keys to Settings instead of firing Pin or
/// Menu from our own foreground and swallowing the combo.
#[cfg(windows)]
static HOTKEY_CAPTURE_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
enum HookJob {
    EscapeHide,
    MoveSettings(i32),
    ManualCtrlC,
    Unmatched { ctrl: bool, alt: bool, shift: bool,
        key: &'static str, flags: u32, mask: u32 },
    WikiIgnored { ctrl: bool, alt: bool, shift: bool,
        key: &'static str, mask: u32 },
    WinShiftArrow { vk: u32, direction: i32, mask: u32,
        tracked: bool, async_combo: bool, ours: bool,
        over_game: bool },
    Hotkey { action: Action, ctrl: bool, alt: bool,
        shift: bool, key: &'static str, repeat: bool,
        mask: u32, process: Option<String>,
        title: Option<String>, allowed: bool },
}
#[cfg(windows)]
static HOOK_JOBS: std::sync::OnceLock<
    std::sync::mpsc::SyncSender<HookJob>> =
    std::sync::OnceLock::new();
#[cfg(windows)]
static ESCAPE_HIDE_RUNNING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static HOOK_JOBS_DROPPED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(windows)]
fn queue_hook_job(job: HookJob) -> bool {
    match HOOK_JOBS.get() {
        Some(tx) => match tx.try_send(job) {
            Ok(()) => true,
            Err(_) => {
                HOOK_JOBS_DROPPED.fetch_add(1,
                    std::sync::atomic::Ordering::SeqCst);
                false
            }
        },
        None => false,
    }
}
#[cfg(windows)]
fn spawn_hook_workers() {
    let (tx, rx) = std::sync::mpsc::sync_channel::<HookJob>(64);
    if HOOK_JOBS.set(tx).is_err() { return; }
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..4 {
        let rx = rx.clone();
        std::thread::spawn(move || loop {
            let job = {
                let guard = rx.lock()
                    .unwrap_or_else(|e| e.into_inner());
                guard.recv()
            };
            let Ok(job) = job else { return };
            let dropped = HOOK_JOBS_DROPPED.swap(0,
                std::sync::atomic::Ordering::SeqCst);
            if dropped > 0 {
                log(&format!(
                    "hook jobs dropped queue full count={dropped}"));
            }
            run_hook_job(job);
        });
    }
}
#[cfg(windows)]
fn run_hook_job(job: HookJob) {
    let Some(snap) = HOOK_SNAPSHOT.get() else { return };
    match job {
        HookJob::EscapeHide => {
            let _guard = BoolGuard(&ESCAPE_HIDE_RUNNING);
            log("escape hide via hook (no-activate overlay)");
            win32_hide_clearing("escape hook");
            wake_ui();
        }
        HookJob::MoveSettings(direction) => {
            move_settings_to_adjacent_monitor(direction);
            wake_ui();
        }
        HookJob::ManualCtrlC => {
            let settings = snap.settings_shared.lock()
                .unwrap_or_else(|e| e.into_inner()).clone();
            log("manual ctrl+c in poe2, clipboard watch armed for chat link");
            spawn_manual_ctrl_c_watch(snap.state.clone(), settings);
        }
        HookJob::Unmatched { ctrl, alt, shift, key, flags, mask } => {
            log(&format!("hotkey unmatched ctrl={ctrl} alt={alt} shift={shift} key={key} flags={flags:#x} modifier_mask={mask:#x}"));
        }
        HookJob::WikiIgnored { ctrl, alt, shift, key, mask } => {
            log(&format!(
                "hotkey wiki ignored no item overlay open ctrl={ctrl} alt={alt} shift={shift} key={key} modifier_mask={mask:#x}"));
        }
        HookJob::WinShiftArrow { vk, direction, mask, tracked,
                async_combo, ours, over_game } => {
            log(&format!(
                "win-shift-arrow vk={vk:#x} direction={direction} mask={mask:#x} tracked={tracked} async={async_combo} foreground_ours={ours} over_game={over_game}"));
        }
        HookJob::Hotkey { action, ctrl, alt, shift, key, repeat,
                mask, process, title, allowed } => {
            let foreground = format!("{} ({})",
                process.as_deref()
                    .map(|p| p.rsplit(['\\', '/']).next().unwrap_or(p))
                    .unwrap_or("unknown"),
                title.as_deref().unwrap_or("no title"));
            let decision = if allowed {
                "allowed, swallowed, overlay action sent"
            } else { "ignored outside PoE2, passed through" };
            log(&format!("hotkey event {action:?} ctrl={ctrl} alt={alt} shift={shift} key={key} repeat={repeat} modifier_mask={mask:#x} foreground={foreground} decision={decision}"));
            if let Ok(mut st) = snap.status.lock() {
                st.record(now_unix(), &format!("{action:?}"),
                    &foreground, decision);
            }
            if !allowed { return; }
            // ChatCommand and Wiki are fully handled by
            // dispatch. Queueing them for the UI too made
            // F5 fire twice (Leonardo log 2026-12-25).
            let needs_ui = !matches!(action,
                Action::ChatCommand(_) | Action::Wiki);
            dispatch_action(action.clone(), &snap.state,
                &snap.settings_shared);
            if needs_ui {
                send_event(&snap.tx, AppEvent::Action(action));
                wake_ui();
            }
        }
    }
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
    // KBDLLHOOKSTRUCT: vkCode, scanCode, flags.
    let raw_vk = *(lparam as *const u32);
    let scan_code = *((lparam as *const u8).add(4) as *const u32);
    let flags = *((lparam as *const u8).add(8) as *const u32);
    // Generic modifier codes resolve to their physical side by
    // scan code and extended flag, so press and release always
    // touch the same mask bit. A generic Ctrl press followed by
    // a left Ctrl release used to leave phantom Ctrl held: plain
    // D opened the overlay and plain F5 matched nothing
    // (Leonardo 2026-12-27, after the 2s pin and click outside).
    let vk = hotkeys::normalize_modifier_vk(raw_vk, scan_code, flags);
    // Injected keys are ours (simulated Ctrl+C copy, Ctrl+V chat):
    // they must never clear the physical Ctrl hold. The copy's
    // synthetic Ctrl release erased CTRL_HELD_HOOK while Leonardo
    // still held Ctrl from Ctrl+D, so entering the overlay right
    // after opening and leaving closed it; only after a fresh
    // Ctrl press (quick view path) did the hold work.
    if flags & 0x10 != 0 || flags & 0x02 != 0 {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    if matches!(wparam, WM_KEYUP | WM_SYSKEYUP) {
        let mask = hook_update_modifier(vk, raw_vk, scan_code, flags, false);
        if matches!(vk, 0x11 | 0xA2 | 0xA3)
            && !hotkeys::modifier_mask_state(mask).0 {
            // Wake UI: releasing Ctrl closes the overlay now
            // (hold-to-keep), unless pinned. Only while a
            // surface is up: Ctrl in game with the overlay
            // closed must not wake the hidden window.
            #[link(name = "user32")] extern "system" { fn IsWindowVisible(h: *mut c_void) -> i32; }
            let hwnd = OVERLAY_HWND.load(std::sync::atomic::Ordering::SeqCst) as *mut c_void;
            if !hwnd.is_null() && IsWindowVisible(hwnd) != 0 {
                CTRL_TRANSITION_WAKE.store(true,
                    std::sync::atomic::Ordering::SeqCst);
                wake_ui();
            }
        }
        hook_clear_down(vk);
        if let Some(slot) = hotkeys::hotkey_key_slot(vk) {
            HOOK_FIRED[slot].store(0, std::sync::atomic::Ordering::SeqCst);
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    if !matches!(wparam, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    // Modifier keys themselves never trigger; they only update
    // the physical modifier mask the next key matches against.
    if hotkeys::modifier_bits(vk) != 0 {
        hook_update_modifier(vk, raw_vk, scan_code, flags, true);
        if matches!(vk, 0x11 | 0xA2 | 0xA3) {
            // Wake UI so the hold arms release-to-close at once,
            // only while a surface is up (hidden window stays
            // asleep, CPU rule).
            #[link(name = "user32")] extern "system" { fn IsWindowVisible(h: *mut c_void) -> i32; }
            let hwnd = OVERLAY_HWND.load(std::sync::atomic::Ordering::SeqCst) as *mut c_void;
            if !hwnd.is_null() && IsWindowVisible(hwnd) != 0 {
                CTRL_TRANSITION_WAKE.store(true,
                    std::sync::atomic::Ordering::SeqCst);
                wake_ui();
            }
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    if vk == 0x1B { // Esc: overlay is no-activate, PoE has keyboard
        // A fresh Esc also reconciles a phantom modifier, so
        // the D or F5 after closing is plain again. Repeats
        // never reconcile, and the clear logs only when it
        // actually clears, keeping the fast path quiet.
        if !hook_is_down(vk) { hook_reconcile_stale_modifiers(flags); }
        #[link(name = "user32")] extern "system" { fn IsWindowVisible(h: *mut c_void) -> i32; }
        let hwnd = OVERLAY_HWND.load(std::sync::atomic::Ordering::SeqCst) as *mut c_void;
        // Fast path first: no surface on screen means Esc is
        // the game's, untouched. No foreground snapshot and
        // no log file write in the hook callback on this
        // path, so a closed overlay can never delay or trap
        // the game's Esc (Leonardo 2026-12-25, twice).
        // Off-screen visible is the clear-frame park (or a
        // Settings reveal in flight): Esc belongs to the game.
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0
            || !win32_window_on_screen(hwnd) {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }
        let (fg_class, _p, _t) = foreground_fast();
        let in_poe = fg_class != hotkeys::Foreground::Other;
        // Swallow Esc only for a surface really on screen.
        if in_poe {
            if SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst) {
                if hook_mark_down(vk) { return 1; }
                SETTINGS_ESCAPE_REQUEST.store(true,
                    std::sync::atomic::Ordering::SeqCst);
                INTERACTION_WAKE.store(true,
                    std::sync::atomic::Ordering::SeqCst);
                wake_ui();
                return 1;
            }
            // Pinned still closes on Esc. Pin exempts Ctrl
            // release, focus loss and mouse leave only.
            // Leonardo 2026-12-28 log 19:47Z: Ctrl+D auto
            // pinned during search, quick view Esc worked,
            // then overlay Esc passed to the game and the
            // pinned overlay stayed up.
            // Held Esc repeats are one press, one stage:
            // quick view first, overlay on the next press.
            if hook_mark_down(vk) {
                return 1;
            }
            INTERACTION_WAKE.store(true, std::sync::atomic::Ordering::SeqCst);
            // Quick view open: first Esc closes only it, the
            // overlay stays up (Leonardo 2026-12-27). Swap
            // COMPARE_OPEN off here so a fast second Esc
            // closes the overlay even before the UI frame
            // consumes the request.
            if escape_closes_compare_first(
                COMPARE_OPEN.swap(false, std::sync::atomic::Ordering::SeqCst),
                SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst)) {
                COMPARE_CLOSE_REQUEST.store(true,
                    std::sync::atomic::Ordering::SeqCst);
                wake_ui();
                return 1;
            }
            if !ESCAPE_HIDE_RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
                if !queue_hook_job(HookJob::EscapeHide) {
                    ESCAPE_HIDE_RUNNING.store(false,
                        std::sync::atomic::Ordering::SeqCst);
                }
            }
            wake_ui();
            return 1;
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    if HOTKEY_CAPTURE_ACTIVE.load(std::sync::atomic::Ordering::SeqCst)
        && SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst) {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    // Win+Shift+Left/Right moves Settings between monitors.
    // Win and Shift are tracked physically in MODIFIER_MASK:
    // GetAsyncKeyState alone inside the hook missed the combo
    // on Leonardo's PC (2026-12-28), and Settings can be open
    // over PoE2 while the game still holds foreground because
    // the window is no-activate. Only Settings open over our
    // window or PoE2 is ours; any other foreground app keeps
    // the native Windows shortcut untouched.
    if matches!(vk, 0x25 | 0x27) && !hook_is_down(vk) {
        // Phantom Win or Shift must not move Settings on a
        // plain arrow, and must not stick past the arrow.
        hook_reconcile_stale_modifiers(flags);
    }
    if matches!(vk, 0x25 | 0x27)
        && SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst) {
        let mask = MODIFIER_MASK.load(std::sync::atomic::Ordering::SeqCst);
        let tracked = hotkeys::win_shift_arrow_direction(mask, vk);
        let async_combo = (GetAsyncKeyState(0x5B) < 0
            || GetAsyncKeyState(0x5C) < 0)
            && (GetAsyncKeyState(0x10) < 0
                || GetAsyncKeyState(0xA0) < 0
                || GetAsyncKeyState(0xA1) < 0);
        let direction = tracked.or_else(|| async_combo.then_some(
            if vk == 0x25 { -1 } else { 1 }));
        if let Some(direction) = direction {
            #[link(name = "user32")]
            extern "system" { fn GetForegroundWindow() -> *mut c_void; }
            let ours = OVERLAY_HWND.load(
                std::sync::atomic::Ordering::SeqCst) as *mut c_void;
            let foreground = GetForegroundWindow();
            let (fg_class, _p, _t) = foreground_fast();
            let over_game = fg_class != hotkeys::Foreground::Other;
            queue_hook_job(HookJob::WinShiftArrow {
                vk, direction, mask, tracked: tracked.is_some(),
                async_combo, ours: foreground == ours, over_game });
            if !ours.is_null() && (foreground == ours || over_game) {
                if hook_mark_down(vk) { return 1; }
                queue_hook_job(HookJob::MoveSettings(direction));
                return 1;
            }
        }
    }
    let Some(key) = vk_key_name(vk) else {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };
    // Fresh press only: clear a phantom modifier whose
    // release never arrived before it can turn movement D
    // into Ctrl+D or plain F5 into a dead Ctrl+F5.
    if !hook_is_down(vk) { hook_reconcile_stale_modifiers(flags); }
    // Physical mask first: our synthetic Ctrl+C release clears
    // GetAsyncKeyState for a Ctrl still physically held, which
    // is why Ctrl+Alt+D after Ctrl+D logged ctrl=false
    // alt=true and never pinned (Leonardo 2026-12-26 log).
    // Async state and LLKHF_ALTDOWN (0x20, set on the event
    // itself while Alt is down) stay as fallbacks for a
    // modifier already down before the hook was installed.
    let modifier_mask = MODIFIER_MASK
        .load(std::sync::atomic::Ordering::SeqCst);
    let (tracked_ctrl, tracked_alt, tracked_shift) =
        hotkeys::modifier_mask_state(modifier_mask);
    let ctrl = tracked_ctrl || GetAsyncKeyState(0x11) < 0;
    let alt = tracked_alt || GetAsyncKeyState(0x12) < 0
        || flags & 0x20 != 0;
    let shift = tracked_shift || GetAsyncKeyState(0x10) < 0;
    // Plain Space is the dodge roll: never held, never matched,
    // never locked. Only Shift+Space (menu) is ours, and only
    // while no custom binding claims Space without Shift.
    if vk == 0x20 && !shift
        && SPACE_WITHOUT_SHIFT_PASSES.load(std::sync::atomic::Ordering::SeqCst) {
        hook_mark_down(vk);
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    let repeat = hook_mark_down(vk);
    if HOOK_SNAPSHOT.get().is_none() {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    let bindings_ptr = HOOK_BINDINGS_PTR.load(
        std::sync::atomic::Ordering::Acquire);
    let bindings: &[(hotkeys::Binding, Action)] = if bindings_ptr.is_null() {
        &[]
    } else {
        // Leaked on apply and never freed, see
        // apply_hotkey_bindings.
        unsafe { &*bindings_ptr }
    };
    let action = hotkeys::match_pressed(bindings, ctrl, alt, shift, key);
    let is_binding_key = bindings.iter()
        .any(|(b, _)| b.key.eq_ignore_ascii_case(key));
    let Some(action) = action else {
        // Player's own Ctrl+C on a chat link: never swallow
        // it, game copies the linked item. Arm a short
        // clipboard sequence watch only with PoE2 foreground,
        // then price the fresh item text. Custom Ctrl+C
        // bindings above still win.
        if vk == 0x43 && ctrl && !alt && !shift && !repeat {
            let (fg_class, _p, _t) = foreground_fast();
            if fg_class == hotkeys::Foreground::Poe2 {
                queue_hook_job(HookJob::ManualCtrlC);
            }
        }
        // Every binding key with a modifier held and no
        // match logs, not only D: a phantom Shift or Ctrl
        // killing plain F5 was invisible in the log before.
        if is_binding_key && !repeat
            && (ctrl || alt || shift
                || hotkeys::win_key_held(modifier_mask)) {
            queue_hook_job(HookJob::Unmatched { ctrl, alt, shift,
                key, flags, mask: modifier_mask });
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    };
    // Overlay open on screen (not Settings): clicking its
    // controls made us the foreground app, and Ctrl+D over
    // another item must still switch items without closing
    // first (Leonardo 2026-12-27, log ignored x4 with
    // foreground=Vaal Value.exe). The off-screen clear-frame
    // park never counts as open.
    let overlay_open = {
        #[link(name = "user32")]
        extern "system" { fn IsWindowVisible(h: *mut c_void) -> i32; }
        let hwnd = OVERLAY_HWND.load(std::sync::atomic::Ordering::SeqCst)
            as *mut c_void;
        !SETTINGS_OPEN.load(std::sync::atomic::Ordering::SeqCst)
            && !hwnd.is_null() && IsWindowVisible(hwnd) != 0
            && win32_window_on_screen(hwnd)
    };
    // Alt+W wiki belongs to the item in the open overlay.
    // W is movement and Alt is loot highlight: with no item
    // overlay open, Alt+W is gameplay and passes to PoE2.
    // Leonardo 2026-12-28 log, v0.4.169: left Alt down at
    // 13:03:07, W matched Wiki, no current item, generic
    // wiki page opened twice. No phantom modifier: mask was
    // exactly left Alt and Alt released cleanly after.
    if matches!(action, Action::Wiki)
        && !hotkeys::wiki_may_open(overlay_open) {
        if !repeat {
            queue_hook_job(HookJob::WikiIgnored { ctrl, alt, shift,
                key, mask: modifier_mask });
        }
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    // Held key repeats swallow, except a combo change into an
    // action not fired yet in a hold that already fired one:
    // Ctrl+D held, Alt added, the D repeat is Ctrl+Alt+D and
    // must pin. A movement key held before its modifier
    // arrived fired nothing and never becomes a hotkey on
    // repeat. Dropping Alt back to Ctrl+D never price checks
    // twice in one hold.
    let fired_slot = hotkeys::hotkey_key_slot(vk);
    let fired_mask = fired_slot
        .map(|slot| HOOK_FIRED[slot]
            .load(std::sync::atomic::Ordering::SeqCst))
        .unwrap_or(0);
    if !hotkeys::repeat_may_fire(repeat, fired_mask, &action) {
        // Held movement key plus modifier later never fired:
        // repeats belong to the foreground app or game.
        if repeat && fired_mask == 0 {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }
        return 1;
    }
    if let Some(slot) = fired_slot {
        HOOK_FIRED[slot].fetch_or(hotkeys::action_bit(&action),
            std::sync::atomic::Ordering::SeqCst);
    }
    let (fg_class, process, title) = foreground_fast();
    let allowed = hotkeys::is_allowed_foreground_class(
        &action, fg_class, overlay_open);
    queue_hook_job(HookJob::Hotkey { action, ctrl, alt, shift,
        key, repeat, mask: modifier_mask, process, title,
        allowed });
    if !allowed {
        return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
    }
    1 // swallow: D must not move the character
}


/// Native Windows tray context menu, like Exiled Exchange:
/// TrackPopupMenuEx with only Settings/League and Quit. The old
/// custom egui popup reused the shared overlay/settings window,
/// so right click first showed a zoomed Vaal Value/Settings
/// fragment while that window resized, then the popup. This menu
/// never shows or resizes the egui window. TPM_RETURNCMD gives
/// the chosen command synchronously, so it does not depend on
/// muda MenuEvent delivery, which never arrived on Leonardo's
/// Windows in v0.1.52. Owner is a dedicated 1x1 offscreen tool
/// window on the input thread, shown no-activate only while the
/// menu is up so click-outside dismisses it.
#[cfg(windows)]
fn show_native_tray_menu(owner: &mut isize, x: i32, y: i32) -> i32 {
    use std::ffi::c_void;
    #[repr(C)]
    struct WndClassW {
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
    }
    #[link(name = "user32")]
    extern "system" {
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn RegisterClassW(class: *const WndClassW) -> u16;
        fn CreateWindowExW(ex_style: u32, class_name: *const u16, window_name: *const u16,
                           style: u32, x: i32, y: i32, w: i32, h: i32,
                           parent: *mut c_void, menu: *mut c_void,
                           instance: *mut c_void, param: *mut c_void) -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn CreatePopupMenu() -> *mut c_void;
        fn AppendMenuW(menu: *mut c_void, flags: u32, id: usize, item: *const u16) -> i32;
        fn TrackPopupMenuEx(menu: *mut c_void, flags: u32, x: i32, y: i32,
                            hwnd: *mut c_void, params: *mut c_void) -> i32;
        fn DestroyMenu(menu: *mut c_void) -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
    unsafe {
        if *owner == 0 {
            let class_name = wide("VaalValueTrayMenuOwner");
            let instance = GetModuleHandleW(std::ptr::null());
            let class = WndClassW {
                style: 0,
                wnd_proc: Some(DefWindowProcW),
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: class_name.as_ptr(),
            };
            if RegisterClassW(&class) == 0 {
                log(&format!("native tray menu RegisterClassW failed err={}", GetLastError()));
                return 0;
            }
            // WS_EX_TOOLWINDOW | WS_POPUP, far off every monitor.
            let hwnd = CreateWindowExW(0x0000_0080, class_name.as_ptr(),
                std::ptr::null(), 0x8000_0000, -32_000, -32_000, 1, 1,
                std::ptr::null_mut(), std::ptr::null_mut(), instance,
                std::ptr::null_mut());
            if hwnd.is_null() {
                log(&format!("native tray menu owner create failed err={}", GetLastError()));
                return 0;
            }
            *owner = hwnd as isize;
        }
        let hwnd = *owner as *mut c_void;
        let menu = CreatePopupMenu();
        if menu.is_null() {
            log(&format!("native tray menu CreatePopupMenu failed err={}", GetLastError()));
            return 0;
        }
        let settings = wide("Settings/League");
        let quit = wide("Quit");
        AppendMenuW(menu, 0, 1001, settings.as_ptr()); // MF_STRING
        AppendMenuW(menu, 0x0000_0800, 0, std::ptr::null()); // MF_SEPARATOR
        AppendMenuW(menu, 0, 1002, quit.as_ptr());
        ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE, offscreen owner
        let foreground = SetForegroundWindow(hwnd);
        // TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON |
        // TPM_RETURNCMD | TPM_NONOTIFY: native menu above the
        // tray click, chosen id returned directly.
        let command = TrackPopupMenuEx(menu,
            0x0000_0020 | 0x0000_0002 | 0x0000_0100 | 0x0000_0080,
            x, y, hwnd, std::ptr::null_mut());
        DestroyMenu(menu);
        PostMessageW(hwnd, 0, 0, 0); // WM_NULL, dismiss bookkeeping
        ShowWindow(hwnd, 0); // SW_HIDE owner again
        log(&format!("native tray menu command={command} foreground={foreground} at={x},{y}"));
        command
    }
}

/// Bindings the hook is actually using right now. Capture
/// swaps them live, and the self test reads this same list.
static ACTIVE_BINDINGS: std::sync::RwLock<Vec<(String, String)>> =
    std::sync::RwLock::new(Vec::new());

#[cfg(windows)]
fn spawn_windows_input(settings: Settings, status: Arc<Mutex<HotkeyStatus>>,
                       tx: EventMailbox, state: Arc<Mutex<CheckState>>,
                       settings_shared: Arc<Mutex<Settings>>) {
    {
        let mut st = hook_state().lock().unwrap_or_else(|e| e.into_inner());
        st.tx = Some(tx.clone());
        st.status = Some(status.clone());
        st.state = Some(state.clone());
        st.settings_shared = Some(settings_shared.clone());
        let _ = HOOK_SNAPSHOT.set(HookSnapshot {
            tx: tx.clone(), status: status.clone(), state,
            settings_shared,
        });
    }
    apply_hotkey_bindings(&settings);
    spawn_hook_workers();
    spawn_mouse_leave_watcher();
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
            fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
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
                // No muda menu and no custom egui popup: tray
                // clicks open the native Windows menu below.
                tray_icon::TrayIconBuilder::new().with_icon(icon)
                    .with_tooltip("Vaal Value")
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
        let mut tray_menu_owner: isize = 0;
        let mut last_tray_menu_closed_ms: u64 = 0;
        loop {
            // Blocking pump, never a sleep: WH_KEYBOARD_LL is
            // delivered through this thread message queue, so
            // the old PeekMessage + sleep(50ms) loop delayed
            // every key (plain Space dodge roll included) by
            // up to 50ms before the hook even saw it. GetMessage
            // wakes the instant a key or tray message arrives
            // and costs zero CPU while idle. Tray events are
            // produced by the tray window proc during dispatch,
            // so draining the channel after each batch is exact.
            unsafe {
                let mut msg = Msg { hwnd: std::ptr::null_mut(), message: 0,
                    wparam: 0, lparam: 0, time: 0, pt: [0, 0], private: 0 };
                let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
                if got <= 0 { break; } // WM_QUIT or error
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 1) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            let mut sent = false;
            while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
                // Leonardo 2026-12-25: tray click opens only the
                // native Windows menu, Settings/League and Quit,
                // like Exiled Exchange. Never the overlay and
                // never a custom popup in the shared window.
                let click = match event {
                    TrayIconEvent::Click { position, button, button_state: MouseButtonState::Down, .. }
                        if button != MouseButton::Middle =>
                        Some((position.x.round() as i32, position.y.round() as i32)),
                    _ => None,
                };
                if let Some((x, y)) = click {
                    // Events queued by a double click while the
                    // modal native menu was up must not reopen it.
                    if now_ms().saturating_sub(last_tray_menu_closed_ms) <= 500 {
                        continue;
                    }
                    log("tray click: opening native Windows menu Settings/League, Quit");
                    let command = show_native_tray_menu(&mut tray_menu_owner, x, y);
                    last_tray_menu_closed_ms = now_ms();
                    match command {
                        1001 => {
                            SETTINGS_OPEN.store(true, std::sync::atomic::Ordering::SeqCst);
                            log("native tray menu Settings/League chosen, UI reveals after clear");
                            // Wake before queueing, like Menu
                            // dispatch, so the ack snapshot in
                            // the wake predates UI processing.
                            win32_wake_for_settings("tray menu settings");
                            send_event(&tx, AppEvent::TraySettings);
                            sent = true;
                        }
                        1002 => {
                            // Fast quit, under 1s: never wait UI/network/search
                            // threads (v0.1.5 log: quit 14:15:07, exit 14:15:30).
                            let t0 = std::time::Instant::now();
                            log("quit requested from native tray menu, fast exit path");
                            if let Ok(st) = hook_state().lock() {
                                if let Some(settings) = &st.settings_shared {
                                    let settings = settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
                                    let _ = settings.save();
                                }
                            }
                            win32_hide("quit");
                            log(&format!("quit exiting process now elapsed_ms={}", t0.elapsed().as_millis()));
                            std::process::exit(0);
                        }
                        _ => log("native tray menu dismissed"),
                    }
                }
            }
            let _ = sent;
        }
    });
}

/// Non-Windows dev build: no hook/tray, just keep the UI waking.
#[cfg(not(windows))]
fn spawn_event_pump(_ctx: egui::Context, _tx: EventMailbox) {
    // No periodic repaint (flicker). State changes request repaints.
}



/// Spawn the update helper: a copy of this exe in temp, so the
/// installer can overwrite the installed exe after we exit. The
/// helper waits for this process, installs silently in place and
/// relaunches the app. Settings in AppData are never touched.
fn spawn_update_helper(installer: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("could not find the app file: {e}"))?;
    let dir = update::download_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("could not create update folder: {e}"))?;
    let helper = dir.join("Vaal Value.exe");
    std::fs::copy(&exe, &helper)
        .map_err(|e| format!("could not prepare the updater: {e}"))?;
    let mut cmd = std::process::Command::new(&helper);
    cmd.args(update::apply_update_args(installer, std::process::id(), &exe))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flash while updating.
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map_err(|e| format!("could not start the updater: {e}"))?;
    Ok(())
}

fn process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    unsafe {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
            fn CloseHandle(handle: isize) -> i32;
        }
        // SYNCHRONIZE access is enough to wait on the process.
        let handle = OpenProcess(0x0010_0000, 0, pid);
        if handle == 0 { return false; }
        // WAIT_TIMEOUT (258) means still running.
        let alive = WaitForSingleObject(handle, 0) == 258;
        CloseHandle(handle);
        alive
    }
    #[cfg(not(windows))]
    unsafe {
        extern "C" { fn kill(pid: i32, sig: i32) -> i32; }
        kill(pid as i32, 0) == 0
    }
}

/// Helper mode, running from the temp copy: wait for the app to
/// exit, run the installer silently in place, relaunch the app.
/// On any failure the old app is relaunched so the user is never
/// left with nothing running. Exit code mirrors the installer.
fn run_apply_update(installer: &std::path::Path, parent_pid: u32,
                    exe: &std::path::Path) -> i32 {
    log(&format!("update helper: waiting for pid {parent_pid} to exit"));
    for _ in 0..300 {
        if !process_alive(parent_pid) { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // Small settle so file handles and the single-instance UDP
    // lock are fully released before the installer replaces us.
    std::thread::sleep(std::time::Duration::from_millis(400));
    let install_dir = exe.parent()
        .map(|d| d.to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("."));
    log(&format!("update helper: installing {} into {}",
        installer.display(), install_dir.display()));
    let mut cmd = std::process::Command::new(installer);
    cmd.args(update::installer_args(&install_dir));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let code = match cmd.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            log(&format!("update helper: installer failed to start: {e}"));
            1
        }
    };
    log(&format!("update helper: installer exit code {code}, relaunching {}",
        exe.display()));
    let mut relaunch = std::process::Command::new(exe);
    relaunch.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        relaunch.creation_flags(0x0800_0000);
    }
    if let Err(e) = relaunch.spawn() {
        log(&format!("update helper: relaunch failed: {e}"));
        return 1;
    }
    code
}

fn main() -> eframe::Result {
    vaal_core::log::install_panic_hook();
    // Update helper: temp copy of this exe, bypasses the
    // single-instance lock, installs silently and restarts us.
    let args: Vec<String> = std::env::args().collect();
    if let Some((installer, parent_pid, exe)) = update::parse_apply_update(&args) {
        std::process::exit(run_apply_update(&installer, parent_pid, &exe));
    }
    // Login child process: own main thread for tao/wry, bypasses
    // the single-instance lock, exits from inside its loop.
    if std::env::args().any(|a| a == LOGIN_CHILD_ARG) {
        log("poe login child process starting");
        std::process::exit(run_login_child());
    }
    log(&format!("startup Vaal Value {VERSION}"));
    // Single instance: a second copy would fight the first for the
    // same global hotkeys and tray. Localhost UDP bind as the lock.
    let instance_lock = match std::net::UdpSocket::bind("127.0.0.1:47821") {
        Ok(sock) => Some(sock),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            // Second launch while running: EE2-style ready toast
            // only. Settings opens on first launch, tray, gear or
            // Shift+Space, never just because the exe ran again
            // (Leonardo 2026-12-25).
            log(&format!("another instance already running ({e}), signalling ready toast"));
            if let Ok(sock) = std::net::UdpSocket::bind("127.0.0.1:0") {
                let _ = sock.send_to(b"ready-v1", "127.0.0.1:47821");
            }
            return Ok(());
        }
        Err(e) => {
            // A bind failure that is not AddrInUse is not a
            // second instance: log it and run without the
            // signal socket instead of silently exiting.
            log(&format!("instance lock bind failed ({e}), continuing without it"));
            None
        }
    };
    let mut settings = Settings::load();
    if vaal_core::auth::load_session() {
        log("poe session loaded from DPAPI store (value not logged)");
    } else if !settings.poe_account.is_empty() {
        settings.poe_account.clear();
    }
    if settings.github_repo.trim().is_empty() {
        settings.github_repo = "LeonardoCosta2/vaal-value".into();
    }
    let state = Arc::new(Mutex::new(CheckState::default()));
    let event_tx: EventMailbox = Arc::new(Mutex::new(std::collections::VecDeque::new()));
    let event_rx = event_tx.clone();
    // Lazy leagues: no trade request at startup. Cached list or
    // built-in fallback now, live refresh only from Settings.
    // The old startup burst (leagues + stats + rates) spent the
    // budget before the first Ctrl+D, which then 429'd.
    vaal_core::ratelimit::restore_persisted();
    // Exe renamed to Vaal Value.exe in 0.2.7: refresh an enabled
    // autostart entry so it never points at the deleted old name.
    if settings.start_with_windows { let _ = set_autostart(true); }
    lock_state(&state).leagues = Arc::new(if settings.leagues_cache.is_empty() {
        trade::FALLBACK_LEAGUES.iter().map(|s| s.to_string()).collect()
    } else { settings.leagues_cache.clone() });
    // Hotkeys + tray on a dedicated Windows input thread with its
    // own message pump and a low level keyboard hook. RegisterHotKey
    // on the eframe main thread (v0.1.1-v0.1.3) depended on the
    // winit loop dispatching WM_HOTKEY while hidden and failed
    // outright when another app owned Ctrl+D: the character moved
    // in game and nothing opened. See spawn_windows_input.
    let hotkey_status: Arc<Mutex<HotkeyStatus>> = Arc::new(Mutex::new(HotkeyStatus::default()));
    let settings_shared: Arc<Mutex<Settings>> = Arc::new(Mutex::new(settings.clone()));
    // Safe prewarm in background: fresh stats cache parsed
    // from disk and poe.ninja rates filled, warming that TLS
    // pool. No GGG request and no price search at startup,
    // the old startup burst spent trade budget and 429'd
    // the first Ctrl+D.
    {
        let league = settings.league.clone();
        std::thread::spawn(move || {
            let t = std::time::Instant::now();
            let stats = vaal_core::stats::prewarm_stat_index_from_disk();
            trade::prewarm_currency_rates(&league);
            log(&format!("prewarm done stats_disk={stats} ms={}",
                t.elapsed().as_millis()));
        });
    }
    if let Some(sock) = instance_lock {
        let tx = event_tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 32];
            loop {
                match sock.recv_from(&mut buf) {
                    Ok((n, _)) if &buf[..n] == b"ready-v1" => {
                        log("second instance signal: ready toast pending PoE2 foreground, no settings");
                        send_event(&tx, AppEvent::ReadyToast);
                    }
                    Ok(_) => {}
                    Err(e) => { log(&format!("instance signal recv failed: {e}")); break; }
                }
            }
        });
    }
    #[cfg(windows)]
    spawn_windows_input(settings.clone(), hotkey_status.clone(), event_tx.clone(),
                        state.clone(), settings_shared.clone());
    let hotkey_warning = String::new();
    // Update check in the background with a timeout; it used to block
    // startup on the UI thread before the window existed.
    let update_slot: Arc<Mutex<Option<update::UpdateCheck>>> = Arc::new(Mutex::new(None));
    if settings.check_updates_on_open {
        let slot = update_slot.clone();
        let repo = settings.github_repo.clone();
        std::thread::spawn(move || {
            let result = update::check_github(&repo, VERSION);
            match &result {
                update::UpdateCheck::Release(r) =>
                    log(&format!("update available: {}", r.version)),
                update::UpdateCheck::UpToDate => log("update check: up to date"),
                update::UpdateCheck::Failed(e) =>
                    log(&format!("update check failed: {e}")),
            }
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
            wake_ui();
        });
    }
    let window_icon = decode_rgba(include_bytes!("../../assets/icon.png"), 64)
        .map(|(rgba, w, h)| egui::IconData { rgba, width: w, height: h });
    let start_in_tray = std::env::args().any(|a| a == "--tray");
    // Fresh install lands on Welcome/settings, never empty overlay
    // (Leonardo 2026-12-24). Tray autostart stays hidden, settings
    // is what opens first from tray/Shift+Space then.
    let first_run = !settings.first_run_done;
    // Settings/Welcome only on the very first launch
    // (Leonardo 2026-12-25, EE2 behavior). Every later manual
    // launch goes straight to background with the ready toast;
    // --tray autostart stays fully hidden.
    let open_settings_first = first_run && !start_in_tray;
    let show_toast_first = !first_run && !start_in_tray;
    if first_run { log("first run: opening Welcome settings"); }
    else if show_toast_first { log("later launch: ready toast pending PoE2 foreground, no settings"); }
    SETTINGS_OPEN.store(open_settings_first, std::sync::atomic::Ordering::SeqCst);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(if open_settings_first { SETTINGS_SIZE }
            else { OVERLAY_SIZE })
        // egui default minimum restored the tray menu to 256x256
        // physical (log rect_after) over the Win32 168x92 rect:
        // huge empty space under Settings/Quit (Leonardo).
        .with_min_inner_size([120.0, 80.0])
        .with_position(startup_position(open_settings_first))
        .with_decorations(false)
        .with_resizable(true) // resizable=false made winit restore 700 logical (887 physical) over the Win32 full-height rect
        // Root stays opaque. The inventory marker is a
        // native layered bitmap window, so no GL alpha
        // config is needed anywhere in the app.
        .with_transparent(false)
        .with_always_on_top()
        // Background only: no taskbar button in any mode (overlay
        // and settings share this root window; the ready toast
        // and quick view are separate viewports), tray only.
        .with_taskbar(false)
        .with_visible(open_settings_first)
        .with_title("Vaal Value");
    if let Some(icon) = window_icon { viewport = viewport.with_icon(icon); }
    // vsync on (Leonardo CPU 12% idle): vsync off let spurious
    // wakes paint unthrottled, 80fps in settings. The settings
    // drag itself moves on its own Win32 thread, so vsync no
    // longer trails the cursor; frame pacing in update() caps
    // input-less repaints on top of this.
    let options = eframe::NativeOptions { viewport, vsync: true, ..Default::default() };
    // Old readable icon cache is not warmed: entries could
    // carry another item art under a colliding stem. The v4
    // hashed cache loads by structured identity on demand.
    // Currency icons at startup come from disk only. The
    // old serial download of 18 icons could sit in the
    // trade queue ahead of the first Ctrl+D search, and
    // the divine/exalted art fetched over the network in
    // parallel with prewarm. Missing art downloads after
    // the first price instead, capped and generation
    // guarded, or shows embedded art meanwhile (Leonardo).
    {
        let st = state.clone();
        std::thread::spawn(move || {
            let mut loaded = 0usize;
            let mut missing = 0usize;
            for id in ["divine","exalted","chaos","regal","vaal","mirror","chance","annul","alch","aug","transmute","jewellers","fusing","greater-regal-orb","perfect-regal-orb","greater-exalted-orb","perfect-exalted-orb","greater-chaos-orb","perfect-chaos-orb","fracturing-orb"] {
                match icon_cache_load(&vaal_core::waystones::currency_art_key(id)) {
                    Some(bytes) => {
                        let mut state = lock_state(&st);
                        if !state.currency_images.contains_key(id) {
                            insert_bounded(&mut state.currency_images, id.into(), bytes);
                        }
                        loaded += 1;
                    }
                    None => missing += 1,
                }
            }
            // Disk reads outside the state lock.
            let divine = icon_cache_load(&vaal_core::waystones::currency_art_key("divine"))
                .or_else(|| embedded_currency_art("Divine Orb")
                    .map(|b| b.to_vec()));
            let exalted = icon_cache_load(&vaal_core::waystones::currency_art_key("exalted"))
                .or_else(|| embedded_currency_art("Exalted Orb")
                    .map(|b| b.to_vec()));
            {
                let mut state = lock_state(&st);
                if state.divine_image.is_none() {
                    state.divine_image = divine;
                }
                if state.exalted_image.is_none() {
                    state.exalted_image = exalted;
                }
            }
            log(&format!(
                "currency icons startup disk only loaded={loaded} missing_deferred={missing}"));
        });
    }
    let mut overlay = OverlayState::default();
    overlay.visible = open_settings_first;
    overlay.shown_at_ms = now_ms();
    overlay.settings_open = open_settings_first;
    let app = App { settings, state, show_settings: open_settings_first,
        toast: ToastState::pending(show_toast_first), settings_show_pending: 0, settings_expected_size: SETTINGS_SIZE, settings_pending_since_ms: 0, clear_frame_pending: 0, settings_tab: "General".into(), settings_save: Default::default(), hotkey_capture: None, hotkey_capture_error: String::new(),
        update_release: None, update_slot, update_rx: None, update_status: String::new(), update_progress: None, update_checking: false, last_update_check_ms: now_ms(), icon: None, skill_icon: None,
        events: event_rx, overlay, quit: false, hotkey_warning,
        divine_icon: None, exalted_icon: None, currency_icons: Default::default(), origin_icons: Default::default(), essence_icons: Default::default(), item_tex: None,
        hotkey_status, settings_shared, visuals_set: false,
        texture_failures: Default::default(), filters_dirty: false, filters_dirty_generation: 0, waystone_mods_expanded: false, waystone_mods_key: String::new(), travel_status: String::new(), travel_listing_id: String::new(), travel_rx: None, search_hover: HoverTrigger::default(), frame_count: 0, frame_window_start_ms: now_ms(), last_frame_start_ms: 0,
        compare: None, compare_panel_hovered: false, compare_pinned: false,
        compare_last_size: [0.0, 0.0], compare_last_pos: [f32::NAN, f32::NAN], marker_last_gen: 0, marker_fade_start: None, marker_native_hwnd: 0, marker_native_dc: 0, marker_native_bitmap: 0, marker_native_old_bitmap: 0, marker_native_pos: [0, 0], marker_native_size: [0, 0], edit_cache: None,
        listing_band_rect: None, mods_band_rect: None,
        compare_open_seq: 0,
        mouse_leave: MouseLeaveTracker::default(),
        dragging_header: false, editing_filter: false, socket_input: String::new(), socket_input_for: None, socket_editing: false, gem_level_input: String::new(), gem_quality_input: String::new(), gem_sockets_input: String::new(), gem_level_input_for: None, gem_level_editing: false, trade_hold: Default::default(),
        listing_icons: Default::default(), socketable_icons: Default::default(), unique_icons: Default::default(), art_texture_hashes: Default::default(),
        login_rx: None, login_status: String::new(), login_paste: String::new() };
    let result = eframe::run_native("Vaal Value", options, Box::new(move |cc| {
        install_fonts(&cc.egui_ctx);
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
                            apply_background_window_style(win.hwnd.get() as isize);
                            log(&format!("overlay HWND captured: {:#x}", win.hwnd.get()));
                        } else { log("HWND capture: not a Win32 handle"); }
                    }
                    Err(e) => log(&format!("HWND capture failed: {e:?}")),
                }
            }
            if !open_settings_first {
                // Belt and braces with the offscreen start position:
                // a later launch / --tray start is background only
                // until PoE2 foreground places the ready toast, or
                // a hotkey/tray action shows a real surface. No
                // header fragment at the bottom-right before that.
                win32_hide("startup background");
            }
            // Give the input thread the egui context so a hotkey or
            // tray click can wake a hidden window immediately, and
            // keep waking periodically so queued events are drained
            // even if a repaint request is coalesced while hidden.
            let _ = HOOK_CTX.set(cc.egui_ctx.clone());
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

#[cfg(test)]
mod embedded_icon_tests {
    #[test] fn post_price_icons_capped_at_two_live_search_priority() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let current = std::sync::Arc::new(AtomicUsize::new(0));
        let peak = std::sync::Arc::new(AtomicUsize::new(0));
        let jobs: Vec<super::IconJob> = (0..20).map(|_| {
            let current = current.clone();
            let peak = peak.clone();
            Box::new(move || {
                let now = current.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(20));
                current.fetch_sub(1, Ordering::SeqCst);
            }) as super::IconJob
        }).collect();
        let (ran, cancelled) = super::run_icon_jobs_capped(jobs, &|| true);
        assert_eq!((ran, cancelled), (20, 0));
        assert!(peak.load(Ordering::SeqCst) <= super::POST_PRICE_ICON_WORKERS,
            "peak {}", peak.load(Ordering::SeqCst));
        assert!(peak.load(Ordering::SeqCst) > 1, "jobs must still parallelize");
        assert_eq!(super::POST_PRICE_ICON_WORKERS, 2);
        let src = include_str!("main.rs");
        assert!(src.contains("LiveSearchGuard::new(auto_search)"));
        assert!(src.contains("search_with_progress"));
        assert!(src.contains("Loading more listings"));
        assert!(src.contains("IconDownloadPermit::acquire"));
    }
    #[test] fn post_price_icons_cancelled_on_generation_change() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let current = std::sync::Arc::new(AtomicBool::new(true));
        let jobs: Vec<super::IconJob> = (0..12).map(|_| {
            let current = current.clone();
            Box::new(move || {
                // First started job simulates the user moving
                // to a new search while icons download.
                current.store(false, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }) as super::IconJob
        }).collect();
        let flag = current.clone();
        let (ran, cancelled) = super::run_icon_jobs_capped(
            jobs, &move || flag.load(Ordering::SeqCst));
        assert_eq!(ran + cancelled, 12);
        assert!(ran <= super::POST_PRICE_ICON_WORKERS, "ran {ran}");
        assert!(cancelled >= 12 - super::POST_PRICE_ICON_WORKERS);
    }
    #[test] fn icon_download_singleflight_and_disk_cache() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let key = format!("art-v4|test|{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        let downloads = std::sync::Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..8).map(|_| {
            let key = key.clone();
            let downloads = downloads.clone();
            std::thread::spawn(move || super::fetch_icon_flight(
                &key, false, move || {
                    downloads.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
                    bytes.resize(128, 7);
                    Some(bytes)
                }))
        }).collect();
        for h in handles {
            let mut expected = b"RIFF\0\0\0\0WEBP".to_vec();
            expected.resize(128, 7);
            assert_eq!(h.join().unwrap(), Some(expected));
        }
        assert_eq!(downloads.load(Ordering::SeqCst), 1,
            "eight callers, one download");
        // Disk cache: saved art loads without a new download.
        if let Some(path) = super::icon_cache_path(&key) {
            let mut saved = b"RIFF\0\0\0\0WEBP".to_vec();
            saved.resize(128, 9);
            super::icon_cache_save(&key, &saved);
            let again = super::fetch_icon_singleflight(&key, || {
                downloads.fetch_add(1, Ordering::SeqCst);
                let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
                bytes.resize(128, 1);
                Some(bytes)
            });
            assert_eq!(again, Some(saved));
            assert_eq!(downloads.load(Ordering::SeqCst), 1);
            let _ = std::fs::remove_file(path);
        }
    }
    #[test] fn startup_currency_icons_disk_only() {
        let src = include_str!("main.rs");
        assert!(src.contains("currency icons startup disk only"));
        assert!(!src.contains(concat!("currency icons preloaded ", "cache")));
        assert!(!src.contains(concat!("currencymodvalues", ".webp\")")));
        assert!(src.contains("run_post_price_icon_jobs(&state, generation, jobs)"));
        assert!(src.contains("fetch_icon_singleflight(&key, move ||"));
    }
    #[test] fn cinzel_numerals_everywhere_letters_stay_alegreya() {
        // Leonardo 2026-12-26: Cinzel SemiBold numbers in overlay,
        // settings, quick view, currency and Verisium, values
        // included, not only mod rolls. Every family chain
        // starts with the Cinzel numeral subset, so egui picks
        // it for digits and numeric signs and falls through to
        // Alegreya SC for letters. Cinzel 8 is wider than the
        // Alegreya old style 8 at the same size, and the
        // letter A keeps the exact Alegreya width.
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx.fonts(|fonts| {
            for font in [super::inter(20.0), super::inter_bold(20.0),
                         super::inter_xbold(20.0),
                         egui::FontId::proportional(20.0),
                         egui::FontId::monospace(20.0)] {
                assert!(fonts.glyph_width(&font, '8') > 10.5,
                    "{font:?} digit 8 not Cinzel width");
                assert!(fonts.glyph_width(&font, '%') > 12.0);
                assert!(fonts.has_glyphs(&font, "841 Chaos 48% +19 -3.5 / 1,240"));
            }
            let a = fonts.glyph_width(&super::inter(20.0), 'A');
            assert!(a > 11.0 && a < 12.5, "letter A width {a}");
            // Listing age digits read as the old style to
            // Leonardo (2026-12-26), so mixed labels now split
            // numeric runs into an explicit Cinzel section.
            // The split job must lay "22" out at Cinzel width.
            let mixed = fonts.layout_job(super::mixed_number_job(
                "22h  ago", super::inter_bold(20.0),
                egui::Color32::WHITE, 0.0));
            let plain = fonts.layout_no_wrap("22h  ago".into(),
                super::inter_bold(20.0), egui::Color32::WHITE);
            let adv = |g: &egui::Galley| g.rows[0].glyphs[0].advance_width;
            assert!(adv(&mixed) > 11.0,
                "age digits not Cinzel: mixed {} plain {} widths {} {}",
                adv(&mixed), adv(&plain),
                mixed.size().x, plain.size().x);
        });
        // Listing age and tier digits specifically (Leonardo
        // 2026-12-26 screenshot doubted both): the numeric
        // section of each job must name the Cinzel SemiBold
        // family explicitly, at the real overlay sizes, never
        // the Alegreya letter family.
        let numbers = egui::FontFamily::Name(
            super::d::FONT_NUMBERS.into());
        let age = super::mixed_number_job_sized("23h  ago",
            super::inter_bold(super::d::LISTING_FONT_SIZE),
            egui::Color32::WHITE, 0.0,
            super::d::LISTING_AGE_NUMBER_SIZE);
        assert_eq!(age.sections[0].format.font_id.family, numbers);
        assert_eq!(age.sections[0].format.font_id.size,
            super::d::LISTING_AGE_NUMBER_SIZE);
        let (_, tier_digit) = super::tier_text_jobs(2,
            super::d::TIER_FONT_SIZE, egui::Color32::WHITE, 0.0);
        assert_eq!(tier_digit.sections[0].format.font_id.family, numbers);
        assert_eq!(tier_digit.sections[0].format.font_id.size,
            super::d::TIER_FONT_SIZE + 0.5);
        // Mod numbers a touch smaller than mod text.
        let job = super::mod_line_job_sized("+297 to Accuracy Rating",
            egui::Color32::WHITE, egui::Color32::WHITE,
            vaal_core::design::MOD_FONT_SIZE);
        assert_eq!(job.sections[0].format.font_id.size,
            vaal_core::design::MOD_VAL_SIZE);
        assert!(vaal_core::design::MOD_VAL_SIZE
            < vaal_core::design::MOD_FONT_SIZE);
    }


    #[test] fn conversion_option_b_inter_medium_only_parentheses() {
        // Leonardo option B 2026-12-27: parentheses and all
        // contents in Inter Medium 500, muted and smaller
        // than the main price so conversion never outshines
        // the item value, no
        // inner spaces. Main price digits stay Cinzel and
        // its letters Alegreya SC, so conversion glyphs must
        // differ from both at the same size.
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx.fonts(|fonts| {
            let conv = super::conversion_font(
                super::d::CONVERSION_FONT_SIZE);
            assert_eq!(conv.family, egui::FontFamily::Name(
                super::d::FONT_CONVERSION.into()));
            assert!(fonts.has_glyphs(&conv,
                "(41.5 Exalted) (25.7 Chaos) (514 Divine)"));
            let conv8 = fonts.glyph_width(&conv, '8');
            let cinzel8 = fonts.glyph_width(
                &super::inter_bold(super::d::CONVERSION_FONT_SIZE), '8');
            assert!((conv8 - cinzel8).abs() > 0.25,
                "conversion digit still Cinzel {conv8} {cinzel8}");
            let conv_a = fonts.glyph_width(&conv, 'a');
            let alegreya_a = fonts.glyph_width(
                &super::inter(super::d::CONVERSION_FONT_SIZE), 'a');
            assert!((conv_a - alegreya_a).abs() > 0.25,
                "conversion letter still Alegreya {conv_a} {alegreya_a}");
        });
        assert_eq!(super::d::CONVERSION_COLOR, (0x93, 0xa0, 0xb4));
        assert!(super::d::CONVERSION_FONT_SIZE
            < super::d::LISTING_PRICE_FONT_SIZE);
        assert!(super::d::CONVERSION_FONT_SIZE >= 10.0);
        assert!(super::d::QUICK_FOOTER_SECOND_LINE_FROM_BOTTOM
            >= 14.0);
        let src = include_str!("main.rs");
        assert!(src.contains("second_line_y"));
        assert!(src.contains("d::LISTING_PRICE_FONT_SIZE"));
        // One plain galley, never mixed_number_job splitting
        // conversion digits into Cinzel, and one shared path
        // for gear, tablet and gem listings.
        assert!(src.contains("fn conversion_label"));
        assert!(src.contains("conversion_text(amt, cur)"));
        assert_eq!(src.matches(concat!("self.listing_money", "(ui, l)")).count(), 2);
        // Approved list geometry and chip breathing room.
        assert_eq!(super::d::LISTING_BOX_MARGIN_X, 10.0);
        assert_eq!(super::d::LISTING_INNER_PADDING_X, 8.0);
        assert_eq!(super::d::LISTING_CONTENT_INSET_X, 18.0);
        assert!(src.contains(
            "band(ui, col(d::RESULTS_BG), d::LISTING_BOX_MARGIN_X"));
        assert!(src.contains(
            "LISTING_INNER_PADDING_X - d::EYE_PADDING"));
        assert!(src.contains(
            "Breathing room between the chip track"));
    }

    #[test] fn cinzel_digits_center_on_alegreya_letters() {
        // Leonardo 2026-12-26: mod text and its numbers read
        // off-center from each other, and so did the tier T
        // and its digit. Baseline alignment left the taller
        // Cinzel digit glyph centers 1.5 to 3px above the
        // Alegreya SC letter centers in the real egui layout.
        // Mixed jobs now shift digit sections down optically;
        // glyph centers must land within a pixel of each other.
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let center = |g: &egui::Galley, digit: bool| {
            let glyphs: Vec<f32> = g.rows[0].glyphs.iter()
                .filter(|gl| !gl.chr.is_whitespace()
                    && gl.chr.is_ascii_digit() == digit
                    && gl.chr != '%')
                .map(|gl| gl.pos.y + gl.uv_rect.offset.y
                    + gl.uv_rect.size.y / 2.0)
                .collect();
            glyphs.iter().sum::<f32>() / glyphs.len() as f32
        };
        ctx.fonts(|fonts| {
            for (label, job) in [
                ("mod", super::mod_line_job_sized(
                    "62% total Elemental Resistance",
                    egui::Color32::WHITE, egui::Color32::WHITE, 13.0)),
                ("age", super::mixed_number_job_sized("22h  ago",
                    super::inter_bold(11.5), egui::Color32::WHITE,
                    0.0, 10.0)),
            ] {
                let g = fonts.layout_job(job);
                let diff = (center(&g, true) - center(&g, false)).abs();
                assert!(diff <= 1.0,
                    "{label} digit center off letter center by {diff}");
            }
            // Every tier, 1 to 5: T and digit paint centered
            // on their own mesh bounds at the same center_y,
            // so their glyph centers coincide exactly. In one
            // galley Cinzel 3 and 5 descend below the baseline
            // and hung half a pixel under the T (Leonardo
            // 2026-12-26, only T1 read aligned).
            for tier in 1..=5u8 {
                let (letter_job, digit_job) = super::tier_text_jobs(
                    tier, super::d::TIER_FONT_SIZE,
                    egui::Color32::WHITE, 0.0);
                let letter = fonts.layout_job(letter_job);
                let digit = fonts.layout_job(digit_job);
                assert!(letter.mesh_bounds.is_finite()
                    && digit.mesh_bounds.is_finite());
                // paint_galley_centered_y offsets each galley
                // by its own mesh center, landing both mesh
                // centers on the chip center: diff is zero by
                // construction, heights stay matched.
                let lh = letter.mesh_bounds.height();
                let dh = digit.mesh_bounds.height();
                assert!((lh - dh).abs() <= 1.0,
                    "tier {tier} glyph heights {lh} vs {dh}");
            }
            // Min/Max numbers centered in the 20px box: the
            // 11px input galley is 15px tall with its mesh
            // center at 7, and the 2.5px margin lands it on
            // the box center within half a pixel.
            let input = fonts.layout_no_wrap("57".into(),
                super::inter(super::d::MOD_INPUT_FONT_SIZE),
                egui::Color32::WHITE);
            assert_eq!(input.size().y, 15.0);
            let mesh_center = super::d::MOD_INPUT_PADDING_Y
                + input.mesh_bounds.center().y;
            assert!((mesh_center - super::d::MOD_INPUT_HEIGHT / 2.0)
                .abs() <= 0.5, "input mesh center {mesh_center}");
        });
        // Allocates leads the modifier list and the first row
        // breathes below its hr (Leonardo 2026-12-26).
        let src = include_str!("main.rs");
        let allocates = src.find("Anointment first: Allocates notable")
            .expect("allocates first block");
        let pseudo = src.find("EE2 pseudo row replaces")
            .expect("pseudo row");
        assert!(allocates < pseudo);
        assert!(src.contains(
            ".filter(|(_, m)| !m.name.starts_with(\"Allocates \"))"));
        assert!(vaal_core::design::FIRST_MOD_TOP_GAP > 0.0);
        // Listed time ends inside the table edge, header too.
        assert!(src.matches("LISTING_AGE_RIGHT_INSET").count() >= 5);
        assert!(vaal_core::design::LISTING_AGE_RIGHT_INSET >= 6.0);
        // Respirando mod padding and Min/Max with no hover
        // effect (Leonardo 2026-12-26).
        assert_eq!(vaal_core::design::MOD_PADDING_Y, 9.0);
        assert_eq!(vaal_core::design::MOD_ROW_H, 44.0);
        assert!(src.matches("mod_input_visuals(").count() >= 3);
        assert!(src.contains("widget.expansion = 0.0;"));
        assert!(src.matches("paint_tier_galleys(").count() >= 4);
    }
    #[test] fn chat_link_manual_ctrl_c_and_held_ctrl_copy_wired() {
        let src = include_str!("main.rs");
        assert!(src.contains("manual ctrl+c in poe2, clipboard watch armed for chat link"));
        assert!(src.contains("GetClipboardSequenceNumber"));
        assert!(src.contains("let physical_ctrl = physical_ctrl_held();"));
        assert!(src.contains("close chat input, then Ctrl+D. Or press Ctrl+C on the link."));
    }
    #[test] fn chat_macro_is_one_batch_with_no_pauses() {
        // Regression for Leonardo watching F5 open the chat
        // while Exiled Exchange never shows it: any pause
        // between Enter, paste and Enter lets the game render
        // the open chat. The macro is one key sequence sent in
        // a single SendInput batch, open, paste, send.
        assert_eq!(super::CHAT_MACRO_KEYS, &[
            (super::VK_RETURN, false), (super::VK_RETURN, true),
            (super::VK_CONTROL, false), (super::VK_V, false),
            (super::VK_V, true), (super::VK_CONTROL, true),
            (super::VK_RETURN, false), (super::VK_RETURN, true),
        ]);
        let src = include_str!("main.rs");
        assert!(!src.contains(concat!("CHAT_OPEN_", "DELAY_MS")));
        assert!(!src.contains(concat!("CHAT_PASTE_", "DELAY_MS")));
        // F5 must fire once: dispatch sends the macro, so the
        // action must not also queue for the hidden UI, whose
        // stale drain on the next Ctrl+D sent /hideout again
        // (Leonardo log 2026-12-25 21:50:56Z and 21:51:10Z).
        assert!(src.contains("let needs_ui = !dispatched || !matches!(action,"));
        assert!(src.contains("Action::ChatCommand(_) | Action::Wiki);"));
    }

    #[test] fn hidden_startup_never_shows_header_fragment() {
        // Leonardo v0.2.0: toast itself landed correctly on PoE2
        // focus, but before that a header fragment sat at the
        // bottom-right of the game screen. That was the shared
        // window's first frame at [1500, 900] rendering the
        // overlay while the toast was still pending.
        assert_eq!(super::startup_position(false), [-10_000.0, -10_000.0]);
        // First-run Settings centers on the primary work area;
        // on non-Windows test hosts it is the fixed fallback.
        #[cfg(not(windows))]
        assert_eq!(super::startup_position(true), [280.0, 140.0]);
        assert!(super::root_renders_blank(false, false));
        assert!(!super::root_renders_blank(true, false));
        assert!(!super::root_renders_blank(false, true));
    }

    #[test] fn header_close_hover_shows_pointer_above_drag_layer() {
        // Leonardo 2026-12-30: the full width header drag
        // layer sits above the X, so the X response alone
        // cannot show the pointer cursor on hover.
        let src = include_str!("main.rs");
        let header = src.split("fn header(&mut self").nth(1).unwrap()
            .split("fn currency_tex").next().unwrap();
        assert!(header.contains("input.pointer.hover_pos()"));
        assert!(header.contains("if pointer_on_close"));
        assert!(header.contains("set_cursor_icon(egui::CursorIcon::PointingHand)"));
    }

    #[test] fn ready_toast_is_own_viewport_never_root_content() {
        // Leonardo 2026-12-27: toast drawn inside the overlay
        // root coupled the two surfaces, one HWND resizing
        // between toast, overlay and Settings. It is a
        // separate immediate viewport now, like quick view.
        let src = include_str!("main.rs");
        let render = src.split("fn render_ready_toast(").nth(1).unwrap()
            .split("fn ready_toast_ui(").next().unwrap();
        assert!(render.contains("vaal-ready-toast"));
        assert!(render.contains("show_viewport_immediate"));
        assert!(render.contains("with_taskbar(false)"));
        assert!(render.contains("with_active(false)"));
        assert!(render.contains("with_mouse_passthrough(true)"));
        assert!(render.contains("with_always_on_top()"));
        // Root panel never draws the toast card, and showing
        // the toast never marks the overlay visible.
        assert!(!src.contains(concat!("self.", "ready_toast_ui(ui)")));
        let pending = src.split("if self.toast.is_pending() {").nth(1).unwrap()
            .split("if self.toast.expire(").next().unwrap();
        assert!(!pending.contains("overlay.show"));
        assert!(!pending.contains("win32_show"));
    }

    #[test] fn hybrid_row_and_inventory_marker_wired() {
        let src = include_str!("main.rs");
        let hybrid = src.split("fn hybrid_mod_row(").nth(1).unwrap()
            .split("/// .mod grid").next().unwrap();
        assert!(hybrid.contains("HYBRID_MOD_ROW_H"));
        assert!(hybrid.contains("\"Fixed\""));
        assert!(hybrid.contains("visible_members"));
        assert!(hybrid.contains("ORIGIN_ICON_SLOT"));
        assert!(hybrid.contains("ORIGIN_ICON_SIZE"));
        assert!(hybrid.contains("HYBRID_MOD_CONTENT_H"));
        assert!(hybrid.contains("HYBRID_MOD_STACK_GAP"));
        assert!(hybrid.contains("hybrid_mod_input_height"));
        assert!(hybrid.contains("MOD_INPUT_GAP"));
        assert!(src.contains("crafted_hybrid_icon_label"));
        assert!(src.contains("Transcendent Alloy"));
        // Compact option C wiring: scoped criterion, seals
        // once, hover completes truncated text in place.
        assert!(src.contains("compact_tablet_mod_row"));
        let compact = src.split("fn compact_mod_row(").nth(1).unwrap()
            .split("/// Hybrid affix").next().unwrap();
        assert!(compact.contains("COMPACT_MOD_ROW_H"));
        assert!(compact.contains("\"Fixed\""));
        assert!(compact.contains("\"Total \""));
        assert!(compact.contains("mod_hover_expands"));
        let marker = src.split("fn render_inventory_marker(")
            .nth(1).unwrap().split("fn render_ready_toast(")
            .next().unwrap();
        // Windows marker is a native layered bitmap, the
        // egui viewport remains only as non Windows
        // fallback. Fade in is part of the wiring.
        assert!(marker.contains("sync_native_marker"));
        assert!(marker.contains("UpdateLayeredWindow"));
        assert!(marker.contains("inventory_marker_pixels"));
        assert!(marker.contains("marker_fade_alpha"));
        assert!(marker.contains("vaal-inventory-marker"));
        assert!(marker.contains("with_mouse_passthrough(true)"));
        assert!(marker.contains("INVENTORY_VEIL_ALPHA"));
        assert!(marker.contains("circle_filled"));
        assert!(!marker.contains("circle_stroke"),
            "magenta dot only, no outline, no ring");
        assert!(!src.contains(concat!("apply_marker", "_window_style")),
            "manual layered style on a GL viewport broke alpha");
        assert!(src.contains("set_inventory_marker_from_cursor();"));
        assert!(src.contains("clear_inventory_marker();"));
    }
    #[test] fn background_window_has_no_taskbar_button() {
        // Toolwindow on, appwindow off, other bits untouched.
        let style = super::background_exstyle(0x0008_0000 | super::WS_EX_APPWINDOW);
        assert_ne!(style & super::WS_EX_TOOLWINDOW, 0);
        assert_eq!(style & super::WS_EX_APPWINDOW, 0);
        assert_ne!(style & 0x0008_0000, 0);
        assert_eq!(super::background_exstyle(style), style);
    }

    #[test] fn app_icon_fills_every_windows_size() {
        // Leonardo screenshot: our orb sat tiny inside its Windows
        // slot next to Exiled Exchange filling theirs. The art is
        // cropped to its alpha edge, and the ICO carries every
        // Windows size so Explorer/tray/installer never downscale
        // a padded 256 into a small dot.
        let img = image::load_from_memory(
            include_bytes!("../../assets/icon.png")).unwrap().to_rgba8();
        let (mut x0, mut y0, mut x1, mut y1) =
            (img.width(), img.height(), 0u32, 0u32);
        for (x, y, px) in img.enumerate_pixels() {
            if px[3] > 16 {
                x0 = x0.min(x); y0 = y0.min(y);
                x1 = x1.max(x); y1 = y1.max(y);
            }
        }
        assert!(x0 <= 2 && y0 <= 2, "icon padding left/top {x0},{y0}");
        assert!(x1 + 3 >= img.width() && y1 + 3 >= img.height(),
                "icon padding right/bottom {x1},{y1} of {}x{}",
                img.width(), img.height());
        let ico = include_bytes!("../../assets/icon.ico");
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let sizes: Vec<u32> = (0..count).map(|i| {
            let w = ico[6 + i * 16] as u32;
            if w == 0 { 256 } else { w }
        }).collect();
        assert_eq!(sizes, vec![16, 20, 24, 32, 40, 48, 64, 128, 256]);
    }

    #[test] fn installer_icon_path_is_versioned_against_cache() {
        // Leonardo: icon still unfilled after the v0.1.96 fill
        // update. Windows caches shortcut icons by path and the
        // exe path never changes, so the installer must ship a
        // versioned icon file, point shortcuts and Control Panel
        // at it, delete old ones, and notify Explorer.
        let iss = include_str!("../../installer/vaal-value.iss");
        assert!(iss.contains("vaal-value-icon-{#MyAppVersion}.ico"));
        assert!(iss.contains(
            "UninstallDisplayIcon={app}\\vaal-value-icon-{#MyAppVersion}.ico"));
        assert_eq!(iss.matches(
            "IconFilename: \"{app}\\vaal-value-icon-{#MyAppVersion}.ico\"").count(), 2);
        assert!(iss.contains("vaal-value-icon-*.ico"));
        assert!(iss.contains("SHChangeNotify"));
        assert!(!iss.contains("IconFilename: \"{app}\\vaal-value.exe\""));
        // Task Manager shows only Vaal Value (Leonardo): exe
        // file and FileDescription are exactly that, old
        // vaal-value.exe is deleted on upgrade.
        assert!(iss.contains("DestName: \"Vaal Value.exe\""));
        assert!(iss.contains("Filename: \"{app}\\Vaal Value.exe\""));
        assert!(iss.contains("Name: \"{app}\\vaal-value.exe\""));
        let build = include_str!("../build.rs");
        assert!(build.contains("res.set(\"FileDescription\", \"Vaal Value\")"));
        assert!(build.contains("res.set(\"OriginalFilename\", \"Vaal Value.exe\")"));
        // Obsidian Dagger art embedded: instant, no fetch.
        let dagger = vaal_core::parse_item("Item Class: Daggers\nRarity: Magic\nObsidian Dagger\n--------\nItem Level: 80");
        let art = super::embedded_base_art(&dagger).unwrap();
        assert_eq!(&art[0..4], b"RIFF");
    }

    #[test] fn clear_search_drops_last_query() {
        // Leonardo 2026-12-25: Settings flashed the previous
        // item search, proof it stayed loaded behind. Clear
        // must drop item/listings/expedition and bump the
        // generation so a late result cannot land.
        let mut st = super::CheckState::default();
        st.generation = 7; st.checking = true;
        st.search_total = 27; st.search_id = "abc".into();
        st.status = "27 matched".into();
        st.expedition = Some(std::sync::Arc::new(Default::default()));
        st.currency_price = Some((5.0, "chaos".into()));
        st.leagues = std::sync::Arc::new(vec!["Conquerors of Wraeclast".into()]);
        st.divine_rate_exalted = 318.0;
        st.chaos_per_divine = 13.38;
        st.clear_search();
        assert_eq!(st.generation, 8);
        assert!(!st.checking && st.item.is_none()
            && st.estimate.is_none() && st.listings.is_empty()
            && st.search_total == 0 && st.search_id.is_empty()
            && st.status.is_empty() && st.expedition.is_none()
            && st.currency_price.is_none() && st.estimate.is_none());
        assert_eq!(st.leagues.len(), 1);
        assert_eq!(st.divine_rate_exalted, 318.0);
        assert_eq!(st.chaos_per_divine, 13.38);
        // A Verisium scan still pricing survives the hide
        // that clears the item search, with its own
        // generation intact for Alt+E to reopen.
        let mut running = super::CheckState::default();
        running.generation = 10;
        running.expedition_generation = 4;
        running.expedition = Some(std::sync::Arc::new(
            super::ExpeditionState {
                checking: true, generation: 4,
                status: "Checking live prices...".into(),
                ..Default::default()
            }));
        running.clear_search();
        assert_eq!(running.generation, 11);
        assert_eq!(running.expedition_generation, 4);
        assert!(running.expedition.as_ref()
            .is_some_and(|e| e.checking && e.generation == 4));
        // Input thread never reveals Settings before the UI
        // clears and renders it hidden.
        let src = include_str!("main.rs");
        assert!(!src.contains(concat!("win32_show(\"tray menu settings\"")));
        assert!(!src.contains(concat!("win32_show(\"menu\", SETTINGS_SIZE")));
        assert!(src.contains("settings reveal after hidden settings frame"));
    }

    #[test] fn pending_intent_newest_replaces_older() {
        let slot = super::PendingIntentSlot::new();
        let ran = std::sync::Arc::new(
            std::sync::atomic::AtomicUsize::new(0));
        let first = ran.clone();
        assert!(!slot.replace(Box::new(move || {
            first.store(1, std::sync::atomic::Ordering::SeqCst);
        })));
        let second = ran.clone();
        assert!(slot.replace(Box::new(move || {
            second.store(2, std::sync::atomic::Ordering::SeqCst);
        })));
        slot.take().unwrap()();
        assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert!(slot.take().is_none());
    }

    #[test] fn filter_edit_and_error_never_keep_old_price() {
        let state = std::sync::Arc::new(super::Mutex::new(
            super::CheckState::default()));
        {
            let mut s = super::lock_state(&state);
            s.currency_price = Some((5.0, "chaos".into()));
            s.checked_at_unix = 123;
            s.status = "Live".into();
        }
        let item = vaal_core::parse_item(
            "Item Class: Rings\nRarity: Rare\nTest Ring\nSapphire Ring\n--------\nItem Level: 80");
        super::apply_filter_edit(&state, std::sync::Arc::new(item));
        let s = super::lock_state(&state);
        assert!(s.estimate.is_none() && s.currency_price.is_none());
        assert_eq!(s.checked_at_unix, 0);
        assert!(s.status.contains("Filters changed"));
        drop(s);
        let src = include_str!("main.rs");
        assert!(!src.contains(concat!("last_", "known")));
        assert!(!src.contains(concat!("Showing last known", " price")));
        assert!(src.contains("estimate_origin=none_error"));
        assert!(src.contains("uniques::trend_eligible(&item)"));
        assert!(src.contains("if !complete && !auto_search"));
    }

    #[test] fn ctrl_d_side_uses_cursor_at_press_not_after_copy() {
        // Leonardo 2026-12-25: stash side worked sometimes and
        // sometimes not. The cursor was read in win32_show
        // after copy_hovered_item (70ms+), so mouse movement
        // during the copy flipped the side. Capture at press.
        let src = include_str!("main.rs");
        let run = src.split("fn run_check(").nth(1).unwrap()
            .split("fn icon_cache_path").next().unwrap();
        assert!(run.find("capture_ctrl_d_cursor();").unwrap()
            < run.find("copy_hovered_item()").unwrap());
        assert!(!src.contains(concat!("ctrl_d_cursor()", ".or(cursor)")));
        // Slow/inverted/other-monitor (Leonardo 2026-12-25):
        // screen sampling slowed Ctrl+D and any large
        // foreground window became the anchor. No sampling,
        // PoE-only anchor.
        assert!(!src.contains(concat!("fn Get", "Pixel")));
        assert!(!src.contains(concat!("Stretch", "Blt")));
        assert!(src.contains("fg_is_poe"));
        assert!(src.contains("pos_cursor={pos_cursor:?}"));
        // Item side decides even with merchant/stash open
        // (Leonardo 2026-12-25): no panel-open override.
        assert!(!src.contains(concat!("CTRL_D_LEFT", "_PANEL")));
        assert!(src.contains("Item side decides even with merchant/stash open"));
    }

    #[test] fn close_clears_overlay_drawing_before_next_item() {
        // Leonardo 2026-12-25: closing must clear the overlay
        // drawing; researching another item first pulled the
        // previous item image with its marked mods, then
        // updated. Every close path drops the search and one
        // blank frame presents off-screen before the real
        // hide, so the framebuffer holds no stale item.
        let src = include_str!("main.rs");
        assert!(src.contains("win32_offscreen_for_settings(\"close clear frame\")"));
        assert!(src.contains("clear_frame_pending = 1"));
        assert!(src.contains("close clear frame presented, hide to tray"));
        assert!(src.contains("win32_hide_clearing(\"mouse leave\")"));
        assert!(src.contains("win32_hide_clearing(\"click outside\")"));
        assert!(src.contains("win32_hide_clearing(\"escape hook\")"));
        assert!(src.contains("hide_overlay_reason(ctx, \"escape\")"));
        assert!(src.contains("hide_overlay_reason(ctx, \"focus loss\")"));
        assert!(!src.contains(concat!("win32_hide(\"mouse", " leave\")")));
        assert!(!src.contains(concat!("win32_hide(\"click", " outside\")")));
        // A fresh Ctrl+D cancels a queued close so it can
        // never clear the new check in a later UI frame.
        assert!(src.contains("A close queued just before this press"));
    }

    #[test] fn settings_opens_rendered_never_black() {
        // Leonardo 2026-12-25: Settings opened as a black
        // screen, then rendered. The warm frame rendered at
        // the old overlay or toast size and the reveal
        // resized on screen, so DWM showed the cleared near
        // black surface until the next frame. Final size is
        // now set off-screen, warm frames present at that
        // size, reveal is move only, clear color is BG.
        assert_eq!(super::settings_pending_next(1), 2);
        assert_eq!(super::settings_pending_next(2), 3);
        assert_eq!(super::settings_pending_next(3), 3);
        assert_eq!(super::settings_pending_next(0), 0);
        // No reveal before the warm frame at final size.
        assert!(!super::settings_reveal_ready(1, [1280.0, 720.0], [1280.0, 720.0], 10));
        assert!(!super::settings_reveal_ready(2, [1280.0, 720.0], [1280.0, 720.0], 10));
        assert!(!super::settings_reveal_ready(3, [480.0, 1100.0], [1280.0, 720.0], 10));
        assert!(super::settings_reveal_ready(3, [1279.2, 720.0], [1280.0, 720.0], 10));
        // Timeout never strands Settings hidden.
        assert!(super::settings_reveal_ready(3, [480.0, 1100.0], [1280.0, 720.0], 601));
        let src = include_str!("main.rs");
        let open = src.split("fn open_settings(").nth(1).unwrap()
            .split("fn close_settings(").next().unwrap();
        assert!(open.contains("win32_offscreen_resize_for_settings"));
        assert!(!open.contains("win32_show("));
        assert!(src.contains("BG.to_normalized_gamma_f32()"));
        assert!(src.contains("settings_reveal_ready("));
        // Resize off-screen at final size, not NOSIZE.
        let helper = src.split("fn win32_offscreen_resize_for_settings")
            .nth(1).unwrap().split("fn win32_show(").next().unwrap();
        assert!(helper.contains("-10000, 0, w, h"));
        assert!(!helper.contains("0x0001"));
    }

    #[test] fn settings_approved_layout_all_pages_heights() {
        // Approved 2026-12-28: exact 1280x920, sidebar 300,
        // main 980, controls 56, no page scroll. Smaller
        // windows keep compact sidebar and main scrolls alone.
        assert_eq!(super::SETTINGS_SIZE, [1280.0, 920.0]);
        assert_eq!(super::SETTINGS_CONTROL_H, 56.0);
        assert!(super::settings_wide(1280.0, 920.0));
        assert!(!super::settings_wide(1280.0, 640.0));
        assert_eq!(super::settings_geometry(1280.0, 920.0),
            (300.0, 980.0, 632.0, 756.0));
        // Pixel geometry: every Hotkeys field shares x,
        // width and center baseline regardless of label.
        let origin = egui::pos2(348.0, 220.0);
        let mut field_x = None;
        for row in 0..5 {
            let y = origin.y + row as f32 * 86.0;
            let (label, field) = super::hotkey_row_rects(
                egui::pos2(origin.x, y), 260.0, 220.0);
            assert_eq!(label.width(), 260.0);
            assert_eq!(field.width(), 220.0);
            assert_eq!(label.center().y, field.center().y);
            assert_eq!(*field_x.get_or_insert(field.min.x), field.min.x);
        }
        // Self test text and READY columns never overlap.
        let (text, status) = super::hotkey_status_rects(
            egui::pos2(900.0, 300.0), 268.0);
        assert!(text.max.x < status.min.x);
        assert_eq!(status.max.x, 1168.0);
        assert_eq!(super::hotkey_action_label(
            &super::Action::ChatCommand("/hideout".into())),
            "Chat /hideout");
        assert_eq!(super::settings_geometry(860.0, 640.0),
            (262.0, 598.0, 396.0, 496.0));
        assert_eq!(super::settings_geometry(860.0, 520.0),
            (262.0, 598.0, 276.0, 376.0));
        assert_eq!(super::settings_geometry(1024.0, 900.0),
            (262.0, 762.0, 656.0, 756.0));
        let (_, _, nav_h, bottom_top) = super::settings_geometry(700.0, 480.0);
        assert!(nav_h > 0.0 && bottom_top + 124.0 <= 480.0);
        let src = include_str!("main.rs");
        let settings = src.split("fn settings_ui").nth(1).unwrap()
            .split("/// Design color").next().unwrap();
        for tab in ["General", "Price Check", "Hotkeys", "Market",
                    "Chat Commands", "Updates", "About"] {
            assert!(settings.contains(tab), "missing {tab}");
        }
        for icon in ["scan-search", "keyboard", "store", "message-square",
                     "refresh", "info", "folder-open", "log-out", "bug"] {
            assert!(settings.contains(icon), "missing {icon}");
        }
        assert!(settings.contains("settings-main"));
        assert!(settings.contains("settings-nav"));
        assert!(settings.contains("Open Log Folder"));
        assert!(settings.contains("Quit Vaal Value"));
        assert!(settings.contains("Update now"));
        assert!(settings.contains("clean_progress"));
        assert!(settings.contains("clean_progress_state"));
        assert!(!settings.contains("Cancel download"));
        assert!(!settings.contains("MB/s"));
        // Wide pages fill instead of ending in the old rule.
        assert!(settings.contains("if !wide { settings_rule(ui); }"));
        assert!(settings.contains("let left_w = 520.0"));
        assert!(settings.contains("hotkey_self_test(ui, true)"));
        // Hotkey fields are capture buttons, not typed text:
        // click, press combo, Esc cancels, save and live apply.
        assert!(settings.contains("Press keys..."));
        assert!(settings.contains("process_hotkey_capture(ui)"));
        assert!(src.contains("HOTKEY_CAPTURE_ACTIVE"));
        assert!(src.contains("hotkey capture saved"));
        assert!(src.contains("apply_hotkey_bindings(&self.settings)"));
        assert!(!settings.contains("Restart applies changed hotkeys"));
        // Dropdown list is our own flush Area, exact field
        // width, never the egui popup frame that drew the
        // inner box and double border in Leonardo's photo.
        let field = egui::Rect::from_min_size(
            egui::pos2(400.0, 240.0), egui::vec2(430.0, 56.0));
        let list = super::dropdown_list_rect(field, 4);
        assert_eq!(list.min, field.left_bottom());
        assert_eq!(list.width(), field.width());
        assert_eq!(list.height(), 152.0);
        let dropdown = src.split("fn custom_dropdown").nth(1).unwrap()
            .split("fn app_surface_visible").next().unwrap();
        assert!(!dropdown.contains("popup_below_widget(ui"));
        assert!(dropdown.contains("egui::Area::new(popup_id)"));
        assert!(dropdown.contains("Order::Foreground"));
    }

    #[test] fn escape_never_swallowed_by_offscreen_clear_window() {
        // Leonardo 2026-12-25: Esc stopped working with the
        // app open. Log 21:29:54Z click outside started the
        // clear, 21:29:55Z Esc woke the UI and the close
        // finished, then the Esc hook thread ran late, parked
        // the HWND off-screen visible and set the flag against
        // an already hidden UI. The gated consumption did
        // nothing, the window stayed OS-visible at x=-10000,
        // and every later Esc (21:30:51Z to 21:31:43Z) was
        // swallowed by the hook instead of reaching the game.
        let src = include_str!("main.rs");
        // External close consumption is unconditional.
        assert!(!src.contains(concat!(
            "OVERLAY_FORCE_HIDE.swap(false, std::sync::atomic::Ordering::SeqCst)\n            && (self.compare.is_some()")));
        // Final SW_HIDE never queues another external close.
        let hide = src.split("fn win32_hide(reason: &str) -> bool {")
            .nth(1).unwrap().split("fn win32_hide_clearing").next().unwrap();
        assert!(!hide.contains("OVERLAY_FORCE_HIDE.store(true"));
        // Clearing wakes the UI after setting the flag.
        let clearing = src.split("fn win32_hide_clearing(reason: &str) {")
            .nth(1).unwrap().split("fn win32_window_on_screen").next().unwrap();
        assert!(clearing.contains("wake_ui();"));
        // Esc is swallowed only for an on-screen surface.
        assert!(src.contains("win32_window_on_screen(hwnd)"));
        assert!(src.contains("rect.right > -5000"));
    }

    #[test] fn escape_close_never_sleeps_in_frame_pacing() {
        // Leonardo 2026-12-25: Esc with the overlay open took
        // a beat to close, and the game's Esc must never be
        // trapped again. The Esc wake carries no egui input,
        // so pacing read it as input-less and slept up to
        // 250ms before consuming OVERLAY_FORCE_HIDE, with the
        // hook thread's off-screen move queued behind the
        // sleeping UI frame. A pending external close is an
        // interaction wake and never paces. With no surface
        // on screen, Esc passes through before any foreground
        // snapshot or log write in the hook callback.
        let src = include_str!("main.rs");
        assert!(src.contains(
            "OVERLAY_FORCE_HIDE.load(std::sync::atomic::Ordering::SeqCst) { 0 }"));
        let clearing = src.split("fn win32_hide_clearing(reason: &str) {")
            .nth(1).unwrap().split("fn win32_window_on_screen").next().unwrap();
        assert!(clearing.contains(
            "INTERACTION_WAKE.store(true, std::sync::atomic::Ordering::SeqCst);"));
        let esc = src.split("if vk == 0x1B {").nth(1).unwrap()
            .split("let Some(key) = vk_key_name(vk)").next().unwrap();
        let on_screen = esc.find("win32_window_on_screen(hwnd)").unwrap();
        let snapshot = esc.find("foreground_fast()").unwrap();
        assert!(on_screen < snapshot,
            "closed overlay Esc must pass before any snapshot");
        assert!(esc.contains(
            "INTERACTION_WAKE.store(true, std::sync::atomic::Ordering::SeqCst);"));
    }

    #[test] fn hook_callback_no_log_spawn_or_state_lock() {
        // Audit 2026-12-28: callback only atomics, snapshot
        // match and try_send. Log, format, spawn and locks
        // live on the pre-spawned hook workers.
        let src = include_str!("main.rs");
        let cb = src.split("unsafe extern \"system\" fn keyboard_hook_proc(")
            .nth(1).unwrap()
            .split("/// Native Windows tray context menu").next().unwrap();
        assert!(!cb.contains("log("), "log in hook callback");
        assert!(!cb.contains("Builder::new().spawn"),
            "spawn in hook callback");
        assert!(!cb.contains("hook_state().lock"),
            "state lock in hook callback");
        assert!(!cb.contains("send_event("),
            "mailbox lock in hook callback");
        assert!(cb.contains("queue_hook_job(HookJob::Hotkey"));
        assert!(src.contains("fn spawn_hook_workers()"));
    }

    #[test] fn quick_view_v13_centered_tooltip_wired() {
        let src = include_str!("main.rs");
        assert!(src.contains("fn quick_panel"));
        assert!(!src.contains(concat!("fn legacy_", "compare")),
            "one quick panel, no comparison panel");
        assert!(src.contains("quick_mod_lines_for_class"));
        assert!(src.contains("fn quick_stat_lines"));
        assert!(src.contains("Go to Hideout"));
        assert!(src.contains("Empty Socket"));
        assert!(src.contains("quick_stat_lines(&compare)"));
        assert!(src.contains("skill_descriptions"));
        assert!(src.contains("ScrollArea::vertical()"));
        assert!(src.contains("QuickAction::Close"));
        // Tablet old layout 2026-12-27 was the installed
        // 0.4.153 binary, not a route: render_compare has
        // exactly one panel call and no comparison text.
        let render = src.split("fn render_compare").nth(1).unwrap()
            .split(concat!("fn quick_panel", "(ui")).next().unwrap();
        assert_eq!(render.matches(concat!("quick_panel", "(ui")).count(), 1);
        assert!(!src.contains(concat!("YOUR ", "ITEM")));
        assert!(!src.contains(concat!("Your item vs ", "listing")));
        assert!(src.contains("quick panel open class="));
        // Woe Branch wand 2026-12-28: cleared textures kept
        // decode hashes, so identical bytes never decoded
        // again. Presence, not hash alone, gates decode.
        assert!(src.contains("!self.listing_icons.contains_key(*url)"));
        assert!(src.contains("!self.socketable_icons.contains_key(*name)"));
        assert!(src.contains("!self.unique_icons.contains_key(*name)"));
        assert!(src.contains("!self.currency_icons.contains_key(*id)"));
        assert!(src.contains("listing_identity_matches_item"));
        assert!(src.contains("Clicked listing jumps the post-price queue"));
    }
    #[test] fn quick_stat_lines_every_type() {
        // One panel, every type: waystone map stats in
        // Godless Compass order, gem level quality sockets,
        // fragment stock, tablet uses stays implicit row,
        // gear quality sockets total on one line.
        let listing = |props: Vec<&str>, stock: f64| super::Listing {
            price_divine: 1.0, amount: 1.0, currency: "divine".into(),
            age_minutes: 0.0, instant_buyout: true, in_demand: false,
            gone: false, seller: "Seller".into(), stock, count: 1,
            bulk_have: 0.0, bulk_want: 0.0, id: "x".into(),
            icon: String::new(),
            item: vaal_core::pricing::ListingItem {
                properties: props.iter().map(|p| p.to_string()).collect(),
                ..Default::default() },
            hideout_token: String::new() };
        let compare = |text: &str, listing: super::Listing| super::CompareData {
            generation: 1, open_seq: 1,
            item: vaal_core::parser::parse_item(text), listing };
        let way = compare(
            "Item Class: Waystones\nRarity: Rare\nGodless Compass\nWaystone (Tier 15)\n--------\nItem Level: 80",
            listing(vec!["Monster Level: 79", "Revives Available: 0",
                "Item Rarity: +13%", "Monster Pack Size: +24%",
                "Monster Effectiveness: +28%",
                "Waystone Drop Chance: +85%"], 0.0));
        assert_eq!(super::quick_stat_lines(&way), vec![
            "Waystone Tier: 15", "Monster Level: 79",
            "Revives Available: 0", "Item Rarity: +13%",
            "Monster Pack Size: +24%",
            "Monster Effectiveness: +28%",
            "Waystone Drop Chance: +85%"]);
        let gem = compare(
            "Item Class: Skill Gems\nRarity: Gem\nSpark\n--------\nLevel: 20",
            listing(vec!["Level: 20", "Quality: +20%",
                "Gem Sockets: 3"], 0.0));
        assert_eq!(super::quick_stat_lines(&gem), vec![
            "Level: 20", "Quality: +20%", "Gem Sockets: 3"]);
        let frag = compare(
            "Item Class: Map Fragments\nRarity: Normal\nKulemak's Invitation\n--------\nStack Size: 1/10",
            listing(vec!["Stack Size: 1/10"], 7.0));
        assert_eq!(super::quick_stat_lines(&frag), vec![
            "Stack Size: 1/10", "Stock x7"]);
        let tablet = compare(
            "Item Class: Tablets\nRarity: Rare\nVoidtouched Myth\nRitual Tablet\n--------\nItem Level: 80",
            listing(vec![], 0.0));
        assert!(super::quick_stat_lines(&tablet).is_empty());
        let gear = compare(
            "Item Class: Staves\nRarity: Rare\nGhoul Chant\nRoaring Staff\n--------\nItem Level: 82",
            listing(vec!["Quality: +20%"], 0.0));
        assert_eq!(super::quick_stat_lines(&gear),
            vec!["Quality: +20%"]);
    }
    #[test] fn quick_footer_price_button_pixel_alignment() {
        // Leonardo 2026-12-27 screenshot: 2 Exalted icon
        // smaller than the writing and the whole price
        // floating above Go to Hideout. Real glyph mesh
        // for every denomination the footer can write:
        // icon height equals the writing line, painted
        // mesh center and icon center share price_y, and
        // the price group center equals the button center
        // with or without the glued conversion.
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let (button, price, conversion) =
            super::d::quick_footer_price_centers(false);
        assert_eq!(price, button);
        assert_eq!(conversion, None);
        let (button_c, price_c, conversion_c) =
            super::d::quick_footer_price_centers(true);
        let conversion_c = conversion_c.unwrap();
        assert_eq!((price_c + conversion_c) / 2.0, button_c);
        assert_eq!(conversion_c - price_c,
            super::d::QUICK_FOOTER_CONVERSION_BELOW_PRICE);
        for (amount, id) in [(2.0, "exalted"), (20.0, "divine"),
            (514.0, "chaos"), (1.0, "mirror"), (3.0, "annul"),
            (10.0, "regal"), (7.0, "alch"), (4.0, "vaal"),
            (9.0, "gcp"), (12.0, "jewellers"), (6.0, "fusing"),
            (8.0, "chance"), (15.0, "transmutation"),
            (11.0, "augmentation"), (13.0, "alteration"),
            (2.0, "greater-exalted-orb"),
            (25.0, "perfect-chaos-orb"),
            (1.0, "hinekora's-lock")] {
            let text = format!("{} {}",
                super::format_amount(amount),
                super::currency_name(id));
            assert!(!text.contains("Orb"), "{text}");
            let g = ctx.fonts(|f| f.layout_job(
                super::mixed_number_job(&text,
                    super::inter_xbold(
                        super::d::QUICK_FOOTER_PRICE_FONT),
                    egui::Color32::WHITE, 0.5)));
            assert_eq!(g.size().y,
                super::d::QUICK_FOOTER_PRICE_LINE_H,
                "{text} writing line");
            assert!(g.mesh_bounds.height()
                <= super::d::QUICK_FOOTER_PRICE_ICON,
                "{text} glyphs taller than icon");
            // Painted mesh center lands exactly on price_y
            // by paint_galley_centered_y construction.
            let painted_center = price - g.mesh_bounds.center().y
                + g.mesh_bounds.center().y;
            assert_eq!(painted_center, button);
            // Number and name baselines stay on one line:
            // Cinzel digits sit 2px below Alegreya letters
            // by the optical center shift, never flying.
            let baselines: Vec<f32> = g.rows.iter()
                .flat_map(|r| r.glyphs.iter())
                .filter(|gl| !gl.chr.is_whitespace())
                .map(|gl| gl.pos.y)
                .collect();
            let spread = baselines.iter().cloned()
                .fold(f32::MIN, f32::max)
                - baselines.iter().cloned()
                    .fold(f32::MAX, f32::min);
            assert!(spread <= 2.5,
                "{text} baselines {baselines:?}");
            for (tex_w, tex_h) in [(108.0, 108.0),
                (64.0, 128.0), (128.0, 64.0), (256.0, 64.0)] {
                let (w, h, uv_l, uv_r) =
                    super::d::quick_currency_icon_geometry(
                        tex_w, tex_h);
                assert_eq!(h, g.size().y,
                    "{text} icon height vs writing");
                assert!(w <= super::d::QUICK_FOOTER_PRICE_ICON_MAX_W);
                assert!(uv_l >= 0.0 && uv_r <= 1.0 && uv_r > uv_l);
            }
        }
        let src = include_str!("main.rs");
        let panel = src.split("fn quick_panel").nth(1).unwrap()
            .split("fn compare_diff").next().unwrap();
        assert!(panel.contains(
            "d::quick_footer_price_centers(conversion.is_some())"));
        assert!(panel.contains(
            "d::quick_currency_icon_geometry("));
        assert!(panel.contains("egui::pos2(rect.right() - 89.0, button_y)"));
        assert!(!panel.contains(
            "paint_galley_centered_y(ui, price_left, line_y"));
    }
    #[test] fn verisium_card_centered_badge_name_price() {
        // Leonardo 2026-12-27: BEST PICK cut at the card
        // top, Warding Rune name truncated, price pieces
        // decentralized, stray strip line, card glued to
        // the right edge.
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        // Equal margins, strip inside the left margin.
        let (left, card_w, right) =
            super::d::verisium_card_geometry(480.0);
        assert_eq!(left, right);
        assert_eq!(left + card_w + right, 480.0);
        assert!(super::d::VERISIUM_STRIP_CENTER_X + 5.0 < left);
        assert!(!super::d::verisium_strip_visible(1));
        assert!(super::d::verisium_strip_visible(2));
        // Badge fully below the scroll clip top.
        assert_eq!(super::d::VERISIUM_BADGE_ROOM
            - super::d::VERISIUM_BEST_PICK_H / 2.0, 4.0);
        // Real measured price, then the long name fits
        // whole by shrinking or wrapping, never ellipsis.
        let price = ctx.fonts(|f| f.layout_job(
            super::verisium_price_job(5.05, "exalted")));
        let price_w = super::d::VERISIUM_PRICE_ICON
            + super::d::VERISIUM_PRICE_GAP + price.size().x;
        let inner = card_w - super::d::VERISIUM_BEST_CARD_PAD * 2.0;
        let name_w = super::d::verisium_name_width(inner, true, price_w);
        for label in ["Warding Rune of Reinforcement",
                      "Warding Rune of Reinforcement x3",
                      "Exceptional Verisium x10", "Chaos x2"] {
            let g = super::verisium_name_galley(&ctx, label, name_w);
            assert!(g.rows.len() <= 2, "{label} rows {}", g.rows.len());
            assert!(g.size().x <= name_w + 0.5,
                "{label} width {} over {name_w}", g.size().x);
            let shown: String = g.rows.iter()
                .flat_map(|r| r.glyphs.iter().map(|gl| gl.chr))
                .collect();
            assert!(!shown.contains('\u{2026}'), "{label} truncated");
            for word in label.split_whitespace() {
                assert!(shown.contains(word),
                    "{label} lost {word}: {shown}");
            }
            let card_h = super::d::verisium_card_height(
                true, g.size().y, super::d::VERISIUM_PRICE_ICON);
            assert!(card_h >= super::d::VERISIUM_BEST_CARD_H);
        }
        // Amount and currency name one baseline.
        let ys: Vec<f32> = price.rows.iter()
            .flat_map(|r| r.glyphs.iter())
            .filter(|gl| !gl.chr.is_whitespace())
            .map(|gl| gl.pos.y).collect();
        let spread = ys.iter().cloned().fold(f32::MIN, f32::max)
            - ys.iter().cloned().fold(f32::MAX, f32::min);
        assert!(spread <= 2.5, "price baselines {ys:?}");
        assert!(price.mesh_bounds.height()
            <= super::d::VERISIUM_PRICE_ICON + 2.0);
        // Many cards: content height is measured cards,
        // badge room and gaps, list scrolls only past it.
        let cards = vec![(true, 78.0); 12];
        let content = super::d::verisium_content_height_cards(&cards);
        assert_eq!(super::d::verisium_list_height(content, 900.0), 900.0);
        assert_eq!(super::d::verisium_list_height(content, 2000.0), content);
        let src = include_str!("main.rs");
        let panel = src.split("fn expedition_ui").nth(1).unwrap()
            .split("fn currency_ui").next().unwrap();
        assert!(panel.contains("verisium_card_geometry(total)"));
        assert!(panel.contains("VERISIUM_BADGE_ROOM"));
        assert!(panel.contains("verisium_name_galley"));
        assert!(!panel.contains("168.0"));
        assert!(!panel.contains("truncated_label"));
        assert!(!panel.contains("horizontal_top"));
    }
    #[test] fn quick_higher_seller_price_line_and_tier_glyphs() {
        // Leonardo 2026-12-27 higher mockup: seller label
        // and name same line highlighted, price writing
        // centered with currency icon same height, tier
        // T and digit separate glyphs same height.
        let src = include_str!("main.rs");
        let panel = src.split("fn quick_panel").nth(1).unwrap()
            .split("fn compare_diff").next().unwrap();
        assert!(panel.contains("Seller label and name on the same line"));
        assert!(panel.contains("let line_y = rect.top() + 24.0;"));
        assert!(panel.contains("d::QUICK_FOOTER_PRICE_FONT"));
        assert!(panel.contains(
            "paint_galley_centered_y(ui, price_left, price_y"));
        assert!(panel.contains("conversion_center"));
        assert!(panel.contains("QUICK_SECTION_HEAD_H"));
        assert!(panel.contains("modifiers"));
        assert!(panel.contains("quick_socket_geometry"));
        assert!(panel.contains("QUICK_HEADER_BG"));
        assert!(panel.contains("QUICK_HEADER_BORDER"));
        assert!(panel.contains("QUICK_PLAQUE_BG"));
        assert!(panel.contains("paint_quick_hideout_gradient"));
        assert!(!panel.contains(concat!("top", "_half")));
        assert!(!panel.contains(concat!("bottom", "_half")));
        assert!(panel.contains("VAAL VALUE"));
        assert!(!super::quick_view_allowed(
            &vaal_core::parser::parse_item(
                "Item Class: Stackable Currency\nRarity: Currency\nDivine Orb")));
        assert!(super::quick_view_allowed(
            &vaal_core::parser::parse_item(
                "Item Class: Map Fragments\nRarity: Normal\nKulemak's Invitation")));
        assert!(super::quick_view_allowed(
            &vaal_core::parser::parse_item(
                "Item Class: Staves\nRarity: Rare\nBrood Song\nChiming Staff")));
        assert!(src.contains("Measure the same galleys the renderer paints"));
        assert!(src.contains("let cur_name = currency_name(&listing.currency);"));
        assert!(panel.contains("tier_galleys(ui, t, 12.0"));
        assert!(panel.contains("paint_tier_galleys(ui,"));
        assert!(src.contains("d::quick_top_limit(b.top(), b.height())"));
        // Search never waits rates before fetch pages.
        let trade = include_str!("../../crates/core/src/trade.rs");
        let search = trade.split("pub fn search(league").nth(1).unwrap();
        let fetch_at = search.find("Pages two at a time").unwrap();
        let join_at = search.rfind("let rates = join_rates").unwrap();
        assert!(fetch_at < join_at,
            "rates join must come after fetch pages");
        assert!(search.contains("phase=rates_wait"));
    }
    #[test] fn quick_scroll_under_header_numbers_baseline() {
        // Ryslatha 2026-12-27: art painted over the fixed
        // header while scrolling, range numbers flying.
        let src = include_str!("main.rs");
        let panel = src.split("fn quick_panel").nth(1).unwrap()
            .split("fn compare_diff").next().unwrap();
        let scroll = panel.find("ScrollArea::vertical()").unwrap();
        let plaque = panel.find("let outer = plaque_rect;").unwrap();
        let footer = panel.find("Footer: seller").unwrap();
        assert!(scroll < plaque && plaque < footer,
            "header plaque must paint after scroll middle");
        assert!(panel.contains("middle.set_clip_rect(middle_rect);"));
        let job = super::quick_mod_job(
            "31(30-40)% more maximum Physical Attack Damage",
            egui::Color32::WHITE, 416.0);
        assert!(job.sections.iter().all(|sec|
            sec.format.valign == egui::Align::Center));
        // Real glyph baselines, not intentions: value,
        // range and letters sit on the same pos.y line.
        // Old job measured value 17, range 14, letters 16.
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        for text in ["+5(5-5) to Level of all Chaos Spell Skills",
            "31(30-40)% more maximum Physical Attack Damage",
            "Gain 49(40-50)% of Damage as Extra Chaos Damage"] {
            let g = ctx.fonts(|f| f.layout_job(
                super::quick_mod_job(text,
                    egui::Color32::WHITE, 416.0)));
            for row in &g.rows {
                let ys: Vec<f32> = row.glyphs.iter()
                    .filter(|gl| !gl.chr.is_whitespace())
                    .map(|gl| gl.pos.y).collect();
                let spread = ys.iter().cloned()
                    .fold(f32::MIN, f32::max)
                    - ys.iter().cloned().fold(f32::MAX, f32::min);
                assert!(spread <= 1.0,
                    "{text} baselines spread {spread}: {ys:?}");
            }
        }
        let src2 = src;
        assert!(src2.contains("quick_dynamic_geometry"));
        assert!(src2.contains("mods_band_rect"));
        assert!(src2.contains("\"quick-scroll\""));
        assert_eq!(super::d::quick_mod_style(None).text,
            super::d::QUICK_MOD_COLOR);
        // Search speed wiring: rates parallel, icons detached.
        assert!(src.contains("Post-price icons on a detached thread"));
        let cargo = include_str!("../../crates/core/Cargo.toml");
        assert!(cargo.contains("\"gzip\"") && cargo.contains("\"http2\""));
    }
    #[test] fn quick_view_list_height_centered_no_clip() {
        // Torment Spire 2026-12-27: mods clipped left, panel
        // taller than the price list, rune hover delayed,
        // Grants letter placeholder, empty-looking runes.
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let center_w = super::d::QUICK_WIDTH
            - super::d::QUICK_SIDE_COL * 2.0;
        for text in [
            "+5(5-5) to Level of all Chaos Spell Skills",
            "Gain 49(40-50)% of Damage as Extra Chaos Damage",
            "Leech 7.35(7-7.9)% of Physical Attack Damage as Life",
            "Gain 11(8-12)% of Elemental Damage as Extra Cold Damage",
            "Adds 120(90-140) to 210(160-240) Physical Damage to Attacks",
            "Can have 1 additional Crafted Modifier",
        ] {
            let mut scale = 1.0f32;
            let galley = ctx.fonts(|fonts| loop {
                let job = super::quick_mod_job_sized(text,
                    egui::Color32::WHITE, center_w, scale);
                let g = fonts.layout_job(job);
                if g.size().x <= center_w || scale <= 0.76 { break g; }
                scale -= 0.06;
            });
            assert!(galley.size().x <= center_w,
                "{text} width {} over {center_w}", galley.size().x);
            // Painted bounds from the real galley rect: a
            // halign Center galley spans minus half to plus
            // half, so the origin is the panel center, never
            // center minus half width (that double shift
            // clipped Additional, Level, Damage, Gain).
            let row = egui::Rect::from_min_size(egui::Pos2::ZERO,
                egui::vec2(super::d::QUICK_WIDTH, 34.0));
            let pos = super::quick_galley_pos(row, &galley);
            let left = pos.x + galley.rect.left();
            let right = pos.x + galley.rect.right();
            assert!(left >= super::d::QUICK_SIDE_COL - 1.0,
                "{text} painted left {left}");
            assert!(right <= super::d::QUICK_WIDTH
                - super::d::QUICK_SIDE_COL + 1.0,
                "{text} painted right {right}");
            assert!(((left + right) / 2.0
                - super::d::QUICK_WIDTH / 2.0).abs() < 0.6,
                "{text} painted center {}", (left + right) / 2.0);
            for r in &galley.rows {
                assert!(pos.x + r.rect.left()
                    >= super::d::QUICK_SIDE_COL - 1.0);
                assert!(pos.x + r.rect.right()
                    <= super::d::QUICK_WIDTH
                        - super::d::QUICK_SIDE_COL + 1.0);
            }
        }
        for label in ["PREFIX", "SUFFIX", "ENCHANT", "IMPLICIT"] {
            let mut size = 9.0f32;
            let w = ctx.fonts(|fonts| loop {
                let g = fonts.layout_no_wrap(label.into(),
                    super::inter_bold(size), egui::Color32::WHITE);
                if g.size().x <= super::d::QUICK_SIDE_COL - 16.0
                    || size <= 7.0 { break g.size().x; }
                size -= 0.5;
            });
            assert!(w <= super::d::QUICK_SIDE_COL - 16.0, "{label} {w}");
        }
        assert_eq!(super::d::quick_dynamic_geometry(
            0.0, 1080.0, Some(440.0), 980.0), (440.0, 640.0));
        assert_eq!(super::d::quick_dynamic_geometry(
            0.0, 1080.0, Some(440.0), 500.0), (580.0, 500.0));
        let src = include_str!("main.rs");
        assert!(src.contains("quick_dynamic_geometry"));
        assert!(src.contains("st.interaction.tooltip_delay = 0.0"));
        assert!(src.contains("Official skill icon or nothing"));
        assert!(!src.contains(concat!("let initial = skill_name", ".chars()")));
        assert!(src.contains("solid colored disc"));
        assert!(src.contains("socketed_icons"));
    }

    #[test] fn escape_closes_quick_view_before_overlay() {
        // Leonardo 2026-12-27: with the quick view open over
        // the overlay, Esc closes only the quick view; Esc
        // again closes the overlay. Settings keeps its Esc.
        assert!(super::escape_closes_compare_first(true, false));
        assert!(!super::escape_closes_compare_first(false, false));
        assert!(!super::escape_closes_compare_first(true, true));
        let src = include_str!("main.rs");
        let esc = src.split("if vk == 0x1B {").nth(1).unwrap()
            .split("let Some(key) = vk_key_name(vk)").next().unwrap();
        let compare_first = esc.find("COMPARE_CLOSE_REQUEST.store(true").unwrap();
        let overlay_hide = esc.find("HookJob::EscapeHide").unwrap();
        assert!(compare_first < overlay_hide,
            "quick view Esc must be taken before the overlay hide");
        assert!(esc.contains("COMPARE_OPEN.swap(false"),
            "hook swaps compare open off so second Esc closes overlay");
        assert!(src.contains("escape closes quick view only, overlay stays"));
        assert!(!esc.contains("OVERLAY_PINNED.load"),
            "pinned overlay must still close on Esc");
        assert!(esc.contains("SETTINGS_ESCAPE_REQUEST.store(true"),
            "Settings keeps its layered Esc");
        assert!(esc.contains("queue_hook_job(HookJob::EscapeHide)"),
            "overlay Esc stays on the light hook queue");
    }

    #[test] fn click_never_queues_behind_pacing_sleep() {
        // Leonardo 2026-12-27: clicking a waystone stat card
        // felt delayed before the checkbox marked. The card
        // toggles on primary_pressed before painting, so no
        // intentional delay there; the delay was frame
        // pacing sleeping inside update() on input-less
        // wakes, blocking the winit event loop and queueing
        // the click behind up to 250ms of sleep. Pacing now
        // only schedules the next idle repaint.
        let src = include_str!("main.rs");
        let pacing = src.split("else { frame_pacing_ms(")
            .nth(1).unwrap()
            .split("self.last_frame_start_ms = now_ms();").next().unwrap();
        assert!(!pacing.contains("std::thread::sleep"),
            "pacing must never sleep, clicks queue behind it");
        assert!(pacing.contains("ctx.request_repaint_after("));
        // Waystone card still toggles on press, before paint.
        let card = src.split("fn waystone_stat_card(").nth(1).unwrap()
            .split("fn waystone_mods_header").next().unwrap();
        let press = card.find("primary_pressed()").unwrap();
        let paint = card.find("draw_mod_check").unwrap();
        assert!(press < paint,
            "waystone toggle must land before checkbox paint");
    }

    #[test] fn tray_settings_wakes_invisible_viewport_and_stale_event_dropped() {
        // Leonardo log 2026-12-25 17:31:46Z: Settings chosen
        // in the tray, nothing for 31s. A queued
        // Visible(true) viewport command never applies
        // because an invisible viewport runs no frame; the
        // input thread must ShowWindow the HWND itself,
        // off-screen so the stale frame never flashes.
        let src = include_str!("main.rs");
        assert!(src.contains("win32_wake_for_settings(\"tray menu settings\")"));
        assert!(src.contains("win32_wake_for_settings(\"menu\")"));
        assert!(src.contains("-10000, 0, 0, 0, 0x0001 | 0x0010 | 0x0040"));
        assert!(src.contains("stale settings event dropped, fresh check in same wake"));
        // 22:52:44Z: clear-frame Visible(false) made winit
        // drop the off-screen wake entirely, three clicks,
        // no UI event. Wake must activate, invalidate and
        // retry until the UI ack moves.
        assert!(src.contains("SETTINGS_WAKE_ACK"));
        assert!(src.contains("settings wake retry"));
        assert!(src.contains("already visible, activate"));
        assert!(src.contains("InvalidateRect(hwnd, std::ptr::null(), 0)"));
        assert!(src.contains("batch_has_check"));
        // Second-click bug: SW_HIDE during the clear frame
        // stopped the reveal frame; off-screen visible only.
        assert!(src.contains("win32_offscreen_resize_for_settings(\"settings open warm frame\")"));
        assert!(!src.contains(concat!("win32_hide(\"settings open", " clear stale frame\")")));
    }

    #[test] fn expedition_capture_hide_never_closes_ui_surface() {
        // Leonardo Verisium black screen 2026-12-25: log
        // 19:48:01Z show rect 1074,0,1674,1432, 6 rewards
        // recognized, panel black. The capture hide used
        // win32_hide, whose OVERLAY_FORCE_HIDE could land
        // in a UI frame after the Alt+E event set
        // overlay.visible=true; win32_show then revealed
        // the HWND while app_surface_visible() was false,
        // so update() returned early and nothing painted.
        // Capture hide is SW_HIDE only, and the worker
        // wakes the UI when rewards land.
        let src = include_str!("main.rs");
        assert!(src.contains(
            "win32_hide_for_capture(\"expedition before capture\")"));
        assert!(!src.contains(concat!(
            "win32_hide(\"expedition", " before capture\")")));
        assert!(src.contains("fn win32_hide_for_capture"));
        assert!(src.contains("wake_ui();"));
    }

    #[test] fn scroll_snapshot_is_pointer_clone_and_list_virtualized() {
        // Leonardo 2026-12-25: scroll under 60fps. Snapshot
        // must stay Arc pointer clones, editable item cached,
        // price list virtualized at exact row height.
        let src = include_str!("main.rs");
        assert!(src.contains("listings: Arc<Vec<Listing>>"));
        assert!(src.contains("item: Option<Arc<Item>>"));
        assert!(src.contains("edit_cache: Option<(Arc<Item>, Item)>"));
        assert!(src.contains(".show_rows(ui, d::LISTING_PADDING_Y * 2.0 + d::LISTING_ICON_SIZE,"));
        assert!(!src.contains(concat!("let mut item_edit = item", ".clone();")));
    }

    #[test] fn expedition_spam_coalesces_to_one_scan() {
        // Leonardo spamming Alt+E: second press must join the
        // running scan, never start a concurrent one that
        // blanks rewards, hides/shows and doubles POSTs into
        // a 429 poe.ninja fallback.
        let first = super::ExpeditionPermit::try_acquire();
        assert!(first.is_some());
        assert!(super::ExpeditionPermit::try_acquire().is_none());
        drop(first);
        assert!(super::ExpeditionPermit::try_acquire().is_some());
        // Coalescing reopens a hidden running scan and
        // mouse leave cannot hide it while it prices:
        // Leonardo log 2026-12-28, Alt+E opened, mouse
        // leave hid at 7s, four later Alt+E presses only
        // coalesced until the 33s scan ended.
        let src = include_str!("main.rs");
        assert!(src.contains("expedition reopen running scan"));
        assert!(src.contains("expedition_alt_e("));
        assert!(src.contains(
            "expedition_checking_holds_surface(\n                    expedition_checking)"));
        assert!(src.contains("is_current_expedition(&state, generation)"));
    }

    #[test] fn tray_click_never_opens_overlay() {
        // Leonardo 2026-12-25: any tray click only opens the
        // native Windows Settings/League and Quit menu, never
        // the shared egui window (its resize looked like a zoom
        // fragment before the old custom popup appeared).
        let src = include_str!("main.rs");
        assert!(!src.contains(concat!("Tray", "Open")));
        assert!(src.contains("TrackPopupMenuEx"));
        assert!(src.contains("Settings/League"));
        assert!(!src.contains(concat!("tray_menu", "_ui")));
        assert!(!src.contains(concat!("TRAY_MENU", "_SIZE")));
    }

    #[test] fn unique_chooser_and_chevrons_trend_wired() {
        // Leonardo 2026-12-25: unidentified unique asks which
        // one with the item image in every button; trend is
        // Lucide chevrons-up green / chevrons-down red.
        let src = include_str!("main.rs");
        assert!(src.contains("Which unique is this?"));
        assert!(src.contains("unique_art_key(&candidate.name, &candidate.base)"));
        assert!(src.contains("\"chevrons-up\""));
        assert!(src.contains("\"chevrons-down\""));
        assert!(src.contains("Last 7 days"));
        // Approved spacing: 15px chevron glued to the number,
        // "5 %" same-height percent, 4px margin below the row.
        assert!(src.contains("egui::vec2(15.0, 15.0)"));
        assert!(src.contains("rect.center(), 15.0, color"));
        assert!(src.contains(r#"{:.0} %"#));
        // Fixed-height trend: exact rect, simple line only,
        // never pushes the price below the band.
        assert!(src.contains("egui::vec2(d::SUGGESTED_WIDTH, 18.0)"));
        // Convex polygon is only the quick view plaque and
        // separator diamonds, never a trend area fill.
        assert!(src.contains("quick view plaque"));
        assert!(src.contains("d::ITEM_IMG_H.max(text_h).max(meta_h)"));
        // Currency volume (approved 2026-12-25): chevron,
        // percent, space, Volume X / hour in trend color.
        assert!(src.contains("Volume {} / hour"));
        assert!(src.contains("format_volume_per_hour(volume)"));
        // Gem sockets label (Leonardo 2026-12-27): the box
        // filters support-gem sockets via gem_sockets min,
        // named so it never reads as equipment sockets.
        assert!(src.contains("\"Gem sockets\""));
        assert!(!src.contains("(\"Sockets\", &mut sockets_input"));
    }

    #[test] fn compact_option_b_mod_rows_one_line() {
        // Leonardo 2026-12-26 chose option B to test, revert
        // if he dislikes it: one respirando line per mod, short
        // origin beside the text, listings near mid-overlay,
        // no filter hidden. Elemental chips sit inline in
        // front of the text, shrunk, on the same one line.
        let src = include_str!("main.rs");
        assert!(src.contains("Compact option B (Leonardo 2026-12-26): one respirando"));
        assert!(src.contains("job.wrap.max_rows = 1;"));
        assert!(src.contains("truncates on"));
        assert_eq!(vaal_core::design::MOD_FONT_SIZE, 14.0);
        assert_eq!(vaal_core::design::MOD_FONT_MIN_SIZE, 14.0);
        assert_eq!(vaal_core::design::MOD_VAL_SIZE, 13.0);
        assert!(src.contains("14px mod font"));
        assert_eq!(vaal_core::design::ELEMENTAL_CHIP_HEIGHT, 16.0);
        assert!(src.contains("Short origin in a fixed right slot"));
        assert!(src.contains("mod_hover_expands(truncated, name_hovered)"));
        assert!(src.contains("No tooltip (Leonardo 2026-12-27)"));
        // Hover tooltip exists only in quick view rune and
        // skill icon hover, never on overlay mod rows.
        assert!(src.contains("fn quick_tooltip"));
        assert!(src.contains("d::TOOLTIP_PADDING_X"));
        assert_eq!(vaal_core::design::DESIGN_WIDTH, 500.0);
        assert_eq!(vaal_core::design::MOD_INPUT_HEIGHT, 26.0);
        assert!(src.contains("no duplicate total line or big gap"));
        assert_eq!(vaal_core::design::MOD_ROW_H, 44.0);
    }
    #[test] fn compact_header_labels_one_line_sockets_editable() {
        // Leonardo 2026-12-25: labels all on one row, socket
        // number typed like EE2, Suggested in a fixed slot,
        // art zoomed in a smaller area, prices higher up.
        let src = include_str!("main.rs");
        assert!(src.contains("Header labels wrap whole to the next row"));
        assert!(src.contains("pack_chip_rows("));
        assert!(src.contains("normalize_socket_input("));
        assert!(src.contains("resp.gained_focus()"));
        // Search aligned with Trade, same header row/colors.
        assert!(src.contains("Search sits in the listings header row"));
        assert!(src.contains("trade_link_width(\"Search\")"));
        assert!(src.contains("draw_image_fit(ui, rect.shrink(2.0), tex)"));
        assert!(src.contains("cell(ui, d::SUGGESTED_WIDTH, item_row_h,"));
        assert!(src.contains("TextEdit::singleline(&mut socket_input)"));
        assert!(src.contains("edited.socket_filter_min = Some(min);"));
        // Rune circles beside Sockets, no name row below.
        assert!(src.contains("Rune circles only, no names, right beside"));
        assert!(src.contains("rune_toggle = Some(idx);"));
        assert!(!src.contains(concat!("Runes: one row ", "side by side")));
        assert!(!src.contains(concat!("\"Sockets ", "min\"")));
        // Unrevealed placeholder label renamed Desecrated N
        // (search filter is desecrated=true), never Veiled,
        // and the lower Desecrated chip never duplicates it.
        assert!(src.contains("format!(\"Desecrated {}\", item.veiled_count)"));
        assert!(!src.contains(concat!("format!(\"Veiled ", "{}\", item.veiled_count)")));
        assert!(src.contains("item.desecrated_item && item.veiled_count == 0"));
    }

    #[test] fn money_text_centers_visible_glyphs_not_line_box() {
        // Leonardo screenshots: 5 Chaos Orb, header 1 = 318,
        // suggested 19 and listing 18 all fell below the image
        // when centered by galley line height.
        let src = include_str!("main.rs");
        assert!(src.contains("galley.mesh_bounds.center().y"));
        assert!(src.contains("paint_galley_centered_y(ui, x, rect.center().y, amount_galley"));
        assert!(src.contains("centered_label(ui, \"1 =\""));
        assert!(src.contains("d::COMPARE_SOCKET_LINE_H"));
        assert!(src.contains("paint_galley_centered_y(ui, x, rect.center().y, galley"));
    }

    #[test] fn socket_typing_replaces_old_digit() {
        // Typing over 2 replaces it on either cursor side,
        // never appends then truncates back to 2.
        assert_eq!(super::normalize_socket_input("23", "2"), "3");
        assert_eq!(super::normalize_socket_input("32", "2"), "3");
        assert_eq!(super::normalize_socket_input("3", "2"), "3");
        assert_eq!(super::normalize_socket_input("", "2"), "");
        assert_eq!(super::normalize_socket_input("9", "2"), "3");
        assert_eq!(super::normalize_socket_input("x", "2"), "2");
        assert_eq!(super::normalize_socket_input("0", ""), "0");
    }

    #[test] fn gem_level_input_blank_any_exact_level() {
        // EE2 gem page: Level starts blank, typed level exact.
        assert_eq!(super::normalize_gem_level_input("", "1"), "");
        assert_eq!(super::normalize_gem_level_input("1", ""), "1");
        assert_eq!(super::normalize_gem_level_input("20", ""), "20");
        assert_eq!(super::normalize_gem_level_input("41", ""), "40");
        assert_eq!(super::normalize_gem_level_input("x", "1"), "1");
        assert_eq!(super::normalize_gem_level_input("0", ""), "");
        let src = include_str!("main.rs");
        assert!(src.contains("fn gem_ui("));
        assert!(src.contains("\"Gem Sockets\""));
        // Listed time ends flush right in gear, currency
        // and gem tables, one straight line.
        assert!(src.matches("age_label_right(ui, l.age_minutes")
            .count() >= 3);
    }

    #[test] fn search_hover_never_holds_state_guard_into_research() {
        // PC log 2026-12-25: Search hover after socket edit
        // froze the UI. The temporary MutexGuard in the old
        // `if let Some(it) = lock_state(...).item.clone()`
        // scrutinee lived through the body, and run_research
        // locking state again on the same thread deadlocked.
        // No live search started; click outside hid the frozen
        // pinned overlay, which looked like a crash. Clone in
        // a scoped statement so the guard drops first.
        let src = include_str!("main.rs");
        assert!(!src.contains(concat!(
            "if let Some(it) = lock_state", "(&self.state).item.clone()")));
        assert!(src.contains(
            "let item = { lock_state(&self.state).item.clone() };"));
        assert!(src.contains("re-search worker spawning generation="));
    }

    #[test] fn search_hover_pending_paints_like_enabled_no_flicker() {
        // Leonardo 2026-12-28: Search flickered before
        // disappearing on hover. Pending used dimmed input
        // colors for the frames inside the 20ms dwell, then
        // checking hid the button. Pending must stay hover
        // sense only, click cannot bypass, with paint and
        // geometry identical to enabled.
        let src = include_str!("main.rs");
        let start = src.find("fn trade_link_enabled").unwrap();
        let end = src[start..].find("fn chip_width").unwrap() + start;
        let body = &src[start..end];
        assert!(body.contains("egui::Sense::hover()"));
        assert!(body.contains("trade_link_width(text)"));
        assert!(body.contains("col(d::TRADE_LINK_BG)"));
        assert!(body.contains("col(d::TRADE_LINK_BORDER)"));
        assert!(body.contains("col(d::TRADE_LINK_COLOR)"));
        assert!(!body.contains("MOD_INPUT_BG"));
        assert!(!body.contains("MOD_INPUT_BORDER"));
        assert!(!body.contains("ORIGIN_COLOR"));
    }
    #[test] fn pack_2026_12_31_wiring() {
        let src = include_str!("main.rs");
        // Ctrl+D press alone never shows. Only fresh valid
        // item signals ready, failure closes silently.
        assert!(src.contains("hotkey price check: waiting for valid fresh item"));
        assert!(src.contains("ctrl+d silent close: no valid fresh item"));
        assert!(src.contains("win32_show(\"ctrl+d valid item\""));
        assert!(!src.contains(concat!("win32_show(\"ctrl+d after ", "copy\"")));
        assert!(src.contains("auto_search_on_entry(&item)"));
        assert!(src.contains("manual_entry_item(&chosen)"));
        assert!(src.contains("filters_dirty_generation"));
        // Hover clean, purple only in checked checkbox.
        assert!(!src.contains(concat!("vec2(3.0, row_rect", ".height())")));
        assert!(!src.contains(concat!("vec2(3.0, rect", ".height())\n            0.0, col(d::SELECTION_PURPLE)")));
        // Verisium approved composition, no Why in expedition.
        assert!(src.contains("EXPEDITION REWARD · LIVE PRICES"));
        assert!(src.contains("PRICE UNAVAILABLE"));
        assert!(src.contains("&[\"Wiki\", \"PoEDB\", \"Craft of Exile\"]"));
        assert!(src.contains("book-open"));
        assert!(src.contains("database"));
        assert!(src.contains("hammer"));
    }
    #[test] fn origin_icons_decode() {
        for (name, bytes) in [
            ("desecrated", include_bytes!("../../assets/origin/desecrated.png").as_slice()),
            ("fractured", include_bytes!("../../assets/origin/fractured.png").as_slice()),
            ("forgemark", include_bytes!("../../assets/origin/forgemark.webp").as_slice()),
            ("bloodmark", include_bytes!("../../assets/origin/bloodmark.webp").as_slice()),
            ("rune", include_bytes!("../../assets/origin/rune.png").as_slice()),
            ("essence", include_bytes!("../../assets/origin/essence.png").as_slice()),
        ] {
            let img = image::load_from_memory(bytes)
                .unwrap_or_else(|e| panic!("{name} decode: {e}")).to_rgba8();
            assert!(img.width() >= 64 && img.height() >= 64, "{name} {}x{}", img.width(), img.height());
            assert!(img.pixels().any(|p| p[3] > 16), "{name} fully transparent");
        }
    }
    #[test] fn listing_age_floors_like_exchange() {
        // Woe Beads 2026-12-25: EE2 1h / 6h / 4h, ours read
        // 2h / 7h / 5h from rounding, not timezone.
        assert_eq!(super::age_text(36.0), "36m  ago");
        assert_eq!(super::age_text(96.0), "1h  ago");
        assert_eq!(super::age_text(400.0), "6h  ago");
        assert_eq!(super::age_text(59.9), "59m  ago");
        assert_eq!(super::age_text(47.0 * 60.0), "1d  ago");
        // Search shows on entry, hides after searching,
        // returns on any filter edit (Leonardo 2026-12-25).
        let src = include_str!("main.rs");
        assert!(src.contains("apply_entry_filter_defaults(&mut item)"));
        assert!(src.contains("Check what you want, then hover Search."));
        assert!(src.contains("let search_visible = search_button_visible("));
        assert!(src.contains("if search_visible {"));
        assert!(src.contains("if !search_visible { self.search_hover.reset(); }"));
        // Clicking the mod name toggles its checkbox
        // (Leonardo 2026-12-25). Waystone stat cards toggle
        // from the whole card instead (2026-12-26, below).
        assert!(src.contains("let name_clicked = cell(ui, text_w"));
        assert!(src.contains("if name_clicked { m.enabled = !m.enabled; *dirty = true; wake_interaction(ui); }"));
        assert!(src.contains("pressed_down(ui, &name_resp)"));
        // Disabled Search during hover dwell keeps pointer.
        assert!(src.contains("pointer cursor must stay during that disabled hover"));
    }
    #[test] fn waystone_card_clicks_everywhere_but_number_box() {
        // Leonardo 2026-12-26: while the mouse is inside a
        // waystone stat card it is cursor pointer, and
        // clicking anywhere in the card toggles the
        // checkbox, except inside the number box, which is
        // for typing the Min.
        let rect = egui::Rect::from_min_size(
            egui::pos2(10.0, 20.0), egui::vec2(230.0, 42.0));
        let input = super::waystone_stat_input_rect(rect);
        assert_eq!(input.width(), super::d::MOD_INPUT_WIDTH);
        assert_eq!(input.height(), super::d::MOD_INPUT_HEIGHT);
        assert_eq!(input.right(), rect.right() - 8.0);
        assert_eq!(input.center().y, rect.center().y);
        // Checkbox, label, gaps, padding, corners: toggle.
        for pos in [rect.min, rect.center(),
                    egui::pos2(rect.left() + 16.0, rect.center().y),
                    egui::pos2(input.left() - 3.0, rect.center().y),
                    egui::pos2(input.right() + 4.0, rect.center().y),
                    egui::pos2(input.center().x, rect.top() + 2.0),
                    egui::pos2(input.center().x, rect.bottom() - 2.0)] {
            assert!(super::waystone_card_press_toggles(rect, input, pos),
                "card press at {pos:?} must toggle");
        }
        // Inside the number box, and outside the card: no.
        assert!(!super::waystone_card_press_toggles(
            rect, input, input.center()));
        assert!(!super::waystone_card_press_toggles(
            rect, input, egui::pos2(rect.left() - 1.0, rect.center().y)));
        // Pointer strips cover the card minus the number
        // box exactly: no strip touches the box, and their
        // areas add up to card area minus box area.
        let strips = super::waystone_card_click_strips(rect, input);
        let area: f32 = strips.iter().map(|s| s.area()).sum();
        assert_eq!(area, rect.area() - input.area());
        for strip in strips {
            assert_eq!(strip.intersect(input).area(), 0.0,
                "pointer strip {strip:?} covers the number box");
        }
        // Sole toggler wiring: checkbox and label paint
        // only, strips carry pointer, number box typing
        // stays untouched by a card press.
        let src = include_str!("main.rs");
        assert!(src.contains("draw_mod_check(&child, check_rect, st.enabled)"));
        assert!(src.contains("waystone_card_click_strips(rect, response.rect)"));
        assert!(src.contains("if toggled { response.surrender_focus(); }"));
    }

    #[test] fn ocr_output_zero_geometry_is_missing_position() {
        // v0.4.180 log: every reward x=0 y=0. The script read
        // BoundingRect from OcrLine, which has none. Words carry
        // the rectangles, and zero geometry must parse as no
        // position so it can never anchor a fake panel.
        let lines = super::parse_ocr_output(
            "0.0000\t0.0000\t0.0000\t0.0000\tGreater Orb of Augmentation\n\
             0.3600\t0.4000\t0.1600\t0.0300\tGreater Exalted Orb x3");
        assert_eq!(lines[0].x, None);
        assert_eq!(lines[0].y, None);
        assert_eq!(lines[1].x, Some(0.4));
        assert_eq!(lines[1].width, Some(0.16));
        let src = include_str!("main.rs");
        assert!(src.contains("$words = @($_.Words)"));
        assert!(src.contains("$_.BoundingRect.X"));
        assert!(!src.contains(concat!("$y = ($_.Bounding", "Rect.Y")));
    }
}
