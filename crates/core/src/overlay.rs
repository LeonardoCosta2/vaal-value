//! Overlay visibility state machine, extracted so show/hide/pin/focus
//! behaviour is unit tested without a window.
//!
//! The v0.1.1 bug: Ctrl+D showed the overlay, Windows never granted it
//! focus (game in foreground), and the focus-loss rule hid it again
//! after the grace period, so it looked like nothing happened and the
//! app had crashed. Rule now: focus loss only hides the overlay if it
//! actually had focus at least once since it was shown.

pub const FOCUS_GRACE_MS: u64 = 4_000;
/// Holding Ctrl this long pins the overlay (Leonardo
/// 2026-12-25): release before it and the overlay closes,
/// reach it and the overlay stays pinned until the X button
/// or a click outside it. Two seconds is long enough that a
/// normal Ctrl+D glance never pins by accident.
pub const CTRL_HOLD_PIN_MS: u64 = 2_000;

/// Frame pacing period by input kind (Leonardo 2026-12-25:
/// scroll list felt 10fps, idle CPU ~10%). Scroll, drag, keys
/// and Ctrl transitions are never paced: the old flat 80ms
/// active period capped scrolling at about 12fps exactly.
/// Pointer movement is unpaced too: the 16ms sleep stacked
/// on the vsync present and halved hover/click fps on
/// Leonardo's PC (log 2026-12-25: 13-26fps, frame_ms 0-2
/// per second, update itself is cheap now). Input-less wakes (hover tooltip
/// timers, polls, spurious egui repaints) cap at 250ms so an
/// idle overlay cannot redraw itself into a full core.
pub fn frame_pacing_ms(scroll_or_drag_or_key: bool,
                       pointer_moved: bool,
                       ctrl_transition: bool) -> u64 {
    if ctrl_transition || scroll_or_drag_or_key || pointer_moved { 0 }
    else { 250 }
}

/// Header layout budget inside the 440px overlay. The close button is
/// a fixed slot at the top right that league name and Divine rate can
/// never push off screen: Leonardo reported no visible close button
/// in v0.1.3, where a right aligned layout inside a vertically
/// scrolling area could be clipped by wider content below.
pub const OVERLAY_WIDTH: f32 = 520.0;
pub const HEADER_PADDING: f32 = 10.0;
pub const HEADER_ICON: f32 = 30.0;
pub const HEADER_LEAGUE_MAX: f32 = 150.0;
pub const HEADER_RATE_MAX: f32 = 170.0;
pub const HEADER_CLOSE: f32 = 30.0;
pub fn header_fits(width: f32) -> bool {
    HEADER_PADDING * 2.0 + HEADER_ICON + HEADER_LEAGUE_MAX
        + HEADER_RATE_MAX + HEADER_CLOSE <= width
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayState {
    pub visible: bool,
    pub pinned: bool,
    pub settings_open: bool,
    pub ctrl_held: bool,
    /// Ctrl was held while this overlay was up: releasing it
    /// closes the overlay (Leonardo 2026-12-25, hold Ctrl to
    /// keep it on screen, release and it goes away, easier
    /// than mouse-leave guessing). Armed only by an observed
    /// hold, so an Alt+E pillar opened without Ctrl is not
    /// closed by a Ctrl that was never held; pressing and
    /// holding Ctrl over it arms the same release-to-close.
    pub ctrl_hold_armed: bool,
    /// When the current observed Ctrl hold began, for the
    /// hold-to-pin threshold. None when Ctrl is up or the
    /// hold was never observed over a visible overlay.
    pub ctrl_hold_since_ms: Option<u64>,
    pub shown_at_ms: u64,
    pub had_focus: bool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self { visible: true, pinned: false, settings_open: false,
               ctrl_held: false, ctrl_hold_armed: false,
               ctrl_hold_since_ms: None,
               shown_at_ms: 0, had_focus: false }
    }
}

impl OverlayState {
    pub fn show(&mut self, now_ms: u64) {
        self.visible = true;
        self.shown_at_ms = now_ms;
        self.had_focus = false;
        // A fresh show starts unarmed: the next observed Ctrl
        // hold arms release-to-close for this showing only.
        self.ctrl_hold_armed = false;
        self.ctrl_hold_since_ms = None;
    }
    pub fn hide(&mut self) {
        self.visible = false;
        self.had_focus = false;
        self.ctrl_held = false;
        self.ctrl_hold_armed = false;
        self.ctrl_hold_since_ms = None;
        // Closing by X, Esc or click outside ends the pin: the
        // next showing starts unpinned and hold-to-keep
        // applies again instead of a stale pin lingering.
        self.pinned = false;
    }
    /// Feed the physical Ctrl state. Returns true when the
    /// overlay should hide now: Ctrl was held while the
    /// overlay was up and has just been released. Pin is the
    /// exception (Ctrl+Alt+D keeps it up after release);
    /// settings and caller exemptions (ready toast, Open in
    /// Trade hold) also survive the release and disarm, so a
    /// stale arm never closes a later showing. Unpinning
    /// while Ctrl is held re-arms, so releasing after unpin
    /// closes again.
    pub fn on_ctrl(&mut self, held: bool, exempt: bool, now_ms: u64) -> bool {
        self.ctrl_held = held;
        if held {
            if self.visible && !self.settings_open && !exempt {
                self.ctrl_hold_armed = true;
                if self.ctrl_hold_since_ms.is_none() {
                    self.ctrl_hold_since_ms = Some(now_ms);
                }
                self.check_ctrl_hold_pin(now_ms, exempt);
            } else {
                self.ctrl_hold_since_ms = None;
            }
            return false;
        }
        // Released after the threshold but before any frame
        // ran the pin check: the hold still earned the pin,
        // never close on that release.
        if self.visible && !self.settings_open && !exempt
            && self.ctrl_hold_since_ms
                .map(|since| now_ms.saturating_sub(since)
                    >= CTRL_HOLD_PIN_MS)
                .unwrap_or(false) {
            self.pinned = true;
        }
        let armed = self.ctrl_hold_armed;
        self.ctrl_hold_armed = false;
        self.ctrl_hold_since_ms = None;
        if armed && self.visible && !self.pinned
            && !self.settings_open && !exempt {
            self.hide();
            return true;
        }
        false
    }
    /// Pin once Ctrl has been held for CTRL_HOLD_PIN_MS over
    /// the visible overlay. Returns true only on the frame
    /// the pin engages, so the caller can log it and sync
    /// window level and watcher state once. After pinning,
    /// releasing Ctrl no longer closes; X, Esc or a click
    /// outside closes it.
    pub fn check_ctrl_hold_pin(&mut self, now_ms: u64, exempt: bool) -> bool {
        if self.pinned || !self.visible || self.settings_open || exempt
            || !self.ctrl_held {
            return false;
        }
        let Some(since) = self.ctrl_hold_since_ms else { return false };
        if now_ms.saturating_sub(since) >= CTRL_HOLD_PIN_MS {
            self.pinned = true;
            self.ctrl_hold_armed = false;
            return true;
        }
        false
    }
    /// Milliseconds until the current Ctrl hold pins, for
    /// scheduling exactly one wake at the threshold instead
    /// of repaint polling (idle CPU rule). None when no
    /// hold is counting toward a pin.
    pub fn ctrl_hold_pin_remaining_ms(&self, now_ms: u64) -> Option<u64> {
        if self.pinned || !self.visible || !self.ctrl_held {
            return None;
        }
        let since = self.ctrl_hold_since_ms?;
        Some(CTRL_HOLD_PIN_MS.saturating_sub(
            now_ms.saturating_sub(since)))
    }
    /// Click outside a pinned overlay closes it (Leonardo:
    /// pinned by holding Ctrl, X, Esc or clicking outside
    /// exits). Unpinned overlays keep their normal
    /// mouse-leave and Ctrl-release rules, so a stray click
    /// outside never closes a hold-to-keep showing early.
    pub fn on_click_outside(&mut self) -> bool {
        if self.visible && self.pinned && !self.settings_open {
            self.hide();
            return true;
        }
        false
    }
    /// Returns true when the overlay should hide now.
    pub fn on_focus(&mut self, focused: bool, now_ms: u64) -> bool {
        if focused {
            if self.visible { self.had_focus = true; }
            return false;
        }
        // Ctrl held (Leonardo): never close on focus loss;
        // only after release does the normal rule apply again.
        if !self.visible || self.pinned || self.settings_open || self.ctrl_held { return false; }
        if !self.had_focus { return false; } // never got focus: stay up
        if now_ms.saturating_sub(self.shown_at_ms) <= FOCUS_GRACE_MS { return false; }
        self.hide();
        true
    }
    pub fn on_escape(&mut self) -> bool {
        // Esc always closes a visible overlay, pinned or
        // not. Pin only exempts Ctrl release, focus loss
        // and mouse leave. Leonardo 2026-12-28: Ctrl+D
        // auto pinned during the search and Esc then did
        // nothing, because the audit had made pinned Esc
        // pass through to the game.
        if self.visible { self.hide(); true } else { false }
    }
    pub fn toggle_pin(&mut self, now_ms: u64) -> bool {
        self.pinned = !self.pinned;
        if self.pinned { self.show(now_ms); }
        self.pinned
    }
    /// Pin command (Ctrl+Alt+D) always pins, never unpins
    /// (Leonardo 2026-12-26: pin command was not pinning).
    /// Holding Ctrl already auto-pins at 2s, so a toggle
    /// pressed after that silently unpinned and releasing
    /// Ctrl closed the overlay, reading as a broken pin.
    /// Unpinning stays X, Esc or click outside.
    pub fn pin(&mut self, now_ms: u64) -> bool {
        self.pinned = true;
        self.show(now_ms);
        // show() disarms the Ctrl hold; re-arm so the state
        // stays consistent while Ctrl is still physically
        // down. Release checks pinned first, so it stays up.
        self.ctrl_hold_armed = true;
        true
    }
}

/// Mouse-leave auto hide, like Exiled Exchange (Leonardo
/// 2026-12-24): once the cursor has been inside the overlay and
/// then leaves it, hide after a short grace. Never hide before
/// the cursor first enters: Ctrl+D shows the overlay beside the
/// inventory with the mouse still on the item, outside the
/// overlay, and hiding then would kill the price check instantly.
/// Exemptions (pinned, settings open, eye compare panel hovered,
/// dragging, editing Min/Max) hold it open and reset the timer.
pub const MOUSE_LEAVE_GRACE_MS: u64 = 350;

/// Open in Trade hold (Leonardo v0.1.23): clicking Open in Trade
/// pins the overlay until PoE is foreground again. Browser focus
/// loss and mouse leave are suppressed while held. Release only
/// after foreground actually left PoE and came back, so the
/// browser still opening does not release it instantly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TradeHold { pub active: bool, pub saw_away: bool }
impl TradeHold {
    pub fn start(&mut self) { self.active = true; self.saw_away = false; }
    pub fn suppresses_hide(&self) -> bool { self.active }
    /// Feed foreground state. Returns true on the release frame.
    pub fn on_foreground(&mut self, poe_foreground: bool) -> bool {
        if !self.active { return false; }
        if !poe_foreground { self.saw_away = true; return false; }
        if self.saw_away {
            self.active = false; self.saw_away = false; return true;
        }
        false
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseLeaveTracker {
    pub entered: bool,
    pub outside_since_ms: Option<u64>,
}

impl MouseLeaveTracker {
    pub fn reset(&mut self) {
        self.entered = false;
        self.outside_since_ms = None;
    }
    /// Returns true when the overlay should hide now.
    pub fn on_cursor(&mut self, inside: bool, exempt: bool, now_ms: u64) -> bool {
        if inside { self.entered = true; }
        if inside || exempt {
            self.outside_since_ms = None;
            return false;
        }
        if !self.entered { return false; }
        let since = *self.outside_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= MOUSE_LEAVE_GRACE_MS {
            self.reset();
            return true;
        }
        false
    }
}

/// What a fresh Alt+E means for the Verisium surface.
/// Leonardo log 2026-12-28: a scan opened, mouse leave or
/// Esc hid it while live pricing still had many seconds to
/// run, and every later Alt+E only coalesced into that scan
/// without showing anything, so some pillars looked dead.
/// Coalescing must still reopen the running scan surface;
/// only a visible surface is a true no-op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpeditionAltE {
    StartScan,
    ReopenRunningScan,
    AlreadyVisible,
}
pub fn expedition_alt_e(scan_running: bool,
                        surface_open: bool) -> ExpeditionAltE {
    match (scan_running, surface_open) {
        (false, _) => ExpeditionAltE::StartScan,
        (true, false) => ExpeditionAltE::ReopenRunningScan,
        (true, true) => ExpeditionAltE::AlreadyVisible,
    }
}

/// A Verisium scan can price for tens of seconds when GGG
/// is slow. Mouse leave must not hide it mid-scan: the
/// cursor starts on the pillar, outside the overlay, and
/// crossing the panel then leaving used to close it before
/// the result landed. Esc and X still close it, and Alt+E
/// reopens the same running scan.
pub fn expedition_checking_holds_surface(checking: bool) -> bool {
    checking
}

/// Any surface on screen right now? When false the window is
/// hidden in the tray and update() must do no rendering, no
/// texture work and schedule no repaint polls: Leonardo saw CPU
/// fall to 0 with the overlay open and climb back to 12% after
/// closing it, because the hidden window kept painting the full
/// overlay on every wake. Toast pending counts: it polls for
/// PoE2 foreground to place the toast.
pub fn surface_visible(overlay_visible: bool, settings: bool,
                       toast: bool, toast_pending: bool) -> bool {
    overlay_visible || settings || toast || toast_pending
}

/// Ready toast lifetime. The toast is its own viewport and
/// window, never content drawn inside the overlay root:
/// showing it must not mark the overlay visible, resize the
/// overlay surface, or steal focus from the game (Leonardo
/// 2026-12-27).
pub const READY_TOAST_MS: u64 = 4_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToastPhase {
    #[default]
    Hidden,
    /// Requested, waiting for PoE2 foreground so it lands
    /// bottom center on the game monitor.
    Pending,
    Showing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ToastState {
    pub phase: ToastPhase,
    pub until_ms: u64,
    /// Logical position of the toast viewport, computed
    /// from the game monitor work area at show time.
    pub position: [f32; 2],
}

impl ToastState {
    pub fn pending(show_first: bool) -> Self {
        Self {
            phase: if show_first { ToastPhase::Pending } else { ToastPhase::Hidden },
            until_ms: 0,
            position: [0.0, 0.0],
        }
    }
    pub fn is_pending(&self) -> bool { self.phase == ToastPhase::Pending }
    pub fn is_showing(&self) -> bool { self.phase == ToastPhase::Showing }
    pub fn is_active(&self) -> bool { self.phase != ToastPhase::Hidden }
    /// A toast request (second launch) only queues when no
    /// real surface owns the screen. Settings or the overlay
    /// already up means the user is looking at the app, and a
    /// toast on top would be noise.
    pub fn request(&mut self, settings_open: bool, overlay_visible: bool) -> bool {
        if settings_open || overlay_visible || self.is_active() {
            return false;
        }
        self.phase = ToastPhase::Pending;
        true
    }
    /// PoE2 is foreground: show on its monitor for
    /// READY_TOAST_MS. Only a pending toast can show, so a
    /// stale timer can never resurrect a dismissed one.
    pub fn show(&mut self, now_ms: u64, position: [f32; 2]) -> bool {
        if !self.is_pending() { return false; }
        self.phase = ToastPhase::Showing;
        self.until_ms = now_ms + READY_TOAST_MS;
        self.position = position;
        true
    }
    /// Ctrl+D, Alt+E or Settings during the toast dismisses
    /// it at once; the overlay then opens on its own surface
    /// without resizing the toast window.
    pub fn dismiss(&mut self) {
        self.phase = ToastPhase::Hidden;
        self.until_ms = 0;
    }
    /// True exactly once, when a showing toast reaches its
    /// own timer. Pending never expires: it waits for the
    /// game however long that takes.
    pub fn expire(&mut self, now_ms: u64) -> bool {
        if self.is_showing() && now_ms >= self.until_ms {
            self.dismiss();
            return true;
        }
        false
    }
}

/// Hover-to-activate dwell for the Search button (Leonardo
/// 2026-12-25: stopping the mouse over Search disables the
/// button before searching; 2026-12-26: delay minimal, 20ms).
/// Fires once after a continuous 20ms hover, never repeats while parked,
/// leaving cancels, and a button appearing under a stationary
/// cursor does not start until leave and re-enter.
pub const SEARCH_HOVER_DWELL_MS: u64 = 20;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HoverTrigger {
    prev: Option<bool>,
    entered_at_ms: Option<u64>,
    fired: bool,
}

/// Search button visibility (Leonardo 2026-12-25): visible
/// before the first search and after a filter edit, hidden
/// while checking and after any attempted search, success
/// or failure, until an edit. Failure leaves checked_at at
/// 0; keying visibility on that alone resurfaced Search and
/// hover re-fired the identical failed query every second
/// into a GGG 429 (PC log 23:40Z, 400 x4 then 429 x8).
pub fn search_button_visible(checking: bool, filters_dirty: bool,
                             checked_at_unix: i64,
                             search_attempted: bool) -> bool {
    !checking && (filters_dirty
        || (checked_at_unix == 0 && !search_attempted))
}

impl HoverTrigger {
    pub fn reset(&mut self) { *self = Self::default(); }
    pub fn pending(&self) -> bool {
        self.entered_at_ms.is_some() && !self.fired
    }
    pub fn remaining_ms(&self, now_ms: u64) -> Option<u64> {
        self.entered_at_ms.filter(|_| !self.fired).map(|since|
            SEARCH_HOVER_DWELL_MS.saturating_sub(
                now_ms.saturating_sub(since)))
    }
    /// Feed hover state and time every frame it is visible.
    /// Returns true once, after the full dwell.
    pub fn on_hover_at(&mut self, hovered: bool, now_ms: u64) -> bool {
        if !hovered {
            self.prev = Some(false);
            self.entered_at_ms = None;
            self.fired = false;
            return false;
        }
        if self.prev == Some(false) && self.entered_at_ms.is_none() {
            self.entered_at_ms = Some(now_ms);
        }
        self.prev = Some(true);
        if !self.fired && self.entered_at_ms
            .map(|since| now_ms.saturating_sub(since)
                >= SEARCH_HOVER_DWELL_MS).unwrap_or(false) {
            self.fired = true;
            return true;
        }
        false
    }
}


/// Rune socket centers inside the item art, normalized
/// 0..1 (Leonardo 2026-12-25: remove the rune circles from
/// the header labels and put them inside the item image,
/// positioned like the game by item type; Runeseeker's Call
/// with 6 sockets is 2 columns x 3 rows, a staff with 3
/// stacks in one vertical column). Tall weapons (wand,
/// sceptre, dagger, staff, bow...) stack 1-3 sockets in a
/// single column and go 2 columns from 4 up, so the
/// 6-socket Runeseeker reads 2x3. Wide gear (body, helmet,
/// gloves, boots, shield, focus, quiver, one-handers) lays
/// 2 sockets side by side and 3 as a triangle, like the
/// inventory art.
pub fn rune_socket_layout(item_class: &str, count: usize)
    -> Vec<(f32, f32)> {
    if count == 0 { return Vec::new(); }
    let tall = matches!(item_class.trim(),
        "Wands" | "Sceptres" | "Daggers" | "Rune Daggers"
        | "Claws" | "Staves" | "Warstaves" | "Quarterstaves" | "Bows"
        | "Crossbows" | "Spears" | "Flails" | "Talismans"
        | "Traps" | "Two Hand Axes" | "Two Hand Maces"
        | "Two Hand Swords");
    let two_col = |rows: usize, last_row: usize| -> Vec<(f32, f32)> {
        let mut out = Vec::new();
        for r in 0..rows {
            let y = if rows == 1 { 0.5 }
                else { 0.5 + (r as f32 - (rows - 1) as f32 / 2.0) * 0.24 };
            let cols = if r + 1 == rows { last_row } else { 2 };
            if cols == 1 { out.push((0.5, y)); }
            else { out.push((0.32, y)); out.push((0.68, y)); }
        }
        out
    };
    match count {
        1 => vec![(0.5, 0.5)],
        2 if tall => vec![(0.5, 0.36), (0.5, 0.64)],
        2 => vec![(0.34, 0.5), (0.66, 0.5)],
        3 if tall => vec![(0.5, 0.27), (0.5, 0.5), (0.5, 0.73)],
        3 => vec![(0.34, 0.38), (0.66, 0.38), (0.5, 0.64)],
        4 => two_col(2, 2),
        5 => two_col(3, 1),
        6 => two_col(3, 2),
        n => two_col((n + 1) / 2, if n % 2 == 0 { 2 } else { 1 }),
    }
}

/// Pack chip widths into rows that fit `total`: the last chip
/// that would overflow wraps whole to the next row, never clips
/// at the edge (Evasion Rating chip cut off, Leonardo).
pub fn pack_chip_rows(widths: &[f32], total: f32, gap: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut row: Vec<usize> = Vec::new();
    let mut used = 0.0f32;
    for (i, w) in widths.iter().enumerate() {
        let need = if row.is_empty() { *w } else { gap + *w };
        if !row.is_empty() && used + need > total {
            rows.push(std::mem::take(&mut row));
            used = 0.0;
        }
        if !row.is_empty() { used += gap; }
        used += *w;
        row.push(i);
    }
    if !row.is_empty() { rows.push(row); }
    rows
}

/// Like pack_chip_rows, but the tail group starting at
/// `group_from` wraps together: rune circles beside Sockets
/// must never split one on the label row and one below
/// (Leonardo Ghoul Cry screenshot, 2 sockets). A group wider
/// than a whole row still packs individually.
pub fn pack_chip_rows_grouped(widths: &[f32], total: f32, gap: f32,
                              group_from: Option<usize>)
    -> Vec<Vec<usize>> {
    let Some(start) = group_from.filter(|s| *s < widths.len()) else {
        return pack_chip_rows(widths, total, gap);
    };
    let group_w: f32 = widths[start..].iter().sum::<f32>()
        + gap * (widths.len() - start - 1) as f32;
    if group_w > total {
        return pack_chip_rows(widths, total, gap);
    }
    let mut rows = pack_chip_rows(&widths[..start], total, gap);
    let last_used = rows.last().map(|row| {
        row.iter().map(|i| widths[*i]).sum::<f32>()
            + gap * (row.len() - 1) as f32
    }).unwrap_or(0.0);
    let group: Vec<usize> = (start..widths.len()).collect();
    if rows.is_empty() || last_used + gap + group_w > total {
        rows.push(group);
    } else if let Some(last) = rows.last_mut() {
        last.extend(group);
    }
    rows
}

#[cfg(test)]
mod tests {
    #[test]
    fn toast_is_bottom_center_exact() {
        let work = RectI { left: -1920, top: 0, right: 0, bottom: 1040 };
        assert_eq!(toast_position(work, 304, 72), (-1112, 944));
    }
    use super::*;
    #[test] fn hover_search_waits_20ms_disabled_then_fires_once() {
        let mut h = HoverTrigger::default();
        assert!(!h.on_hover_at(false, 0));
        assert!(!h.on_hover_at(true, 100));
        assert!(h.pending());
        assert_eq!(h.remaining_ms(100), Some(20));
        assert!(!h.on_hover_at(true, 119));
        assert!(h.on_hover_at(true, 120));
        assert!(!h.pending());
        assert!(!h.on_hover_at(true, 900));
        // Leaving before dwell cancels; re-enter starts over.
        assert!(!h.on_hover_at(false, 1000));
        assert!(!h.on_hover_at(true, 1100));
        assert!(!h.on_hover_at(false, 1200));
        assert!(!h.pending());
        assert!(!h.on_hover_at(true, 1300));
        assert!(h.on_hover_at(true, 1320));
        // Button spawning under stationary cursor never starts.
        h.reset();
        assert!(!h.on_hover_at(true, 2000));
        assert!(!h.pending());
        assert!(!h.on_hover_at(true, 3000));
        assert!(!h.on_hover_at(false, 3100));
        assert!(!h.on_hover_at(true, 3200));
        assert!(h.on_hover_at(true, 3220));
    }
    #[test] fn search_hover_frame_sequence_has_no_intermediate_state() {
        // Frame sequence behind the flicker Leonardo saw
        // 2026-12-28: visible enabled, visible pending for
        // the 20ms dwell, fire, then hidden while checking.
        // Pending is a functional state only, the app paints
        // it exactly like enabled, so no dim frame can show
        // before the button disappears.
        let mut h = HoverTrigger::default();
        assert!(search_button_visible(false, true, 123, true));
        assert!(!h.on_hover_at(false, 0));
        assert!(!h.pending());
        assert!(!h.on_hover_at(true, 100));
        assert!(h.pending());
        assert!(!h.on_hover_at(true, 110));
        assert!(h.pending());
        assert!(h.on_hover_at(true, 120));
        assert!(!h.pending());
        assert!(!search_button_visible(true, false, 0, true));
        // Parked cursor never repeats, leaving re-arms.
        assert!(!h.on_hover_at(true, 500));
        assert!(!h.on_hover_at(false, 600));
        assert!(!h.on_hover_at(true, 700));
        assert!(h.pending());
        assert!(!h.on_hover_at(false, 710));
        assert!(!h.pending());
    }
    #[test] fn search_button_never_loops_after_failed_search() {
        // Entry, waiting for filters: visible.
        assert!(search_button_visible(false, false, 0, false));
        // Checking: hidden, even after an edit mid-search, so
        // no second search queues behind the first.
        assert!(!search_button_visible(true, false, 0, true));
        assert!(!search_button_visible(true, true, 0, true));
        // Success: hidden until an edit.
        assert!(!search_button_visible(false, false, 123, true));
        assert!(search_button_visible(false, true, 123, true));
        // Failure (checked_at stays 0): hidden until an edit.
        // This is the 23:40Z loop: identical hover re-search
        // every second until GGG answered 429.
        assert!(!search_button_visible(false, false, 0, true));
        assert!(search_button_visible(false, true, 0, true));
    }
    #[test] fn scroll_never_paced_idle_capped() {
        // Scroll/drag/keys/Ctrl: zero pacing, vsync bounds it.
        assert_eq!(frame_pacing_ms(true, false, false), 0);
        assert_eq!(frame_pacing_ms(true, true, false), 0);
        assert_eq!(frame_pacing_ms(false, false, true), 0);
        // Pointer move only: unpaced, vsync bounds it. The
        // old 16ms sleep stacked on present and halved fps.
        assert_eq!(frame_pacing_ms(false, true, false), 0);
        // No input: 250ms, idle cannot saturate a core.
        assert_eq!(frame_pacing_ms(false, false, false), 250);
    }
    #[test] fn hidden_tray_surface_renders_nothing() {
        // Closed overlay, nothing else up: no surface, so the
        // hidden window must not paint or poll (CPU 12% closed).
        assert!(!surface_visible(false, false, false, false));
        assert!(surface_visible(true, false, false, false));
        assert!(surface_visible(false, true, false, false));
        assert!(surface_visible(false, false, true, false));
        assert!(surface_visible(false, false, false, true));
    }
    #[test] fn ready_toast_own_state_never_touches_overlay() {
        // Startup and second launch queue pending only.
        let mut toast = ToastState::pending(true);
        assert!(toast.is_pending());
        assert!(!toast.expire(u64::MAX), "pending waits for the game");
        // Showing stamps its own 4s timer and position.
        assert!(toast.show(10_000, [800.0, 900.0]));
        assert!(toast.is_showing());
        assert_eq!(toast.until_ms, 14_000);
        assert_eq!(toast.position, [800.0, 900.0]);
        assert!(!toast.show(11_000, [0.0, 0.0]), "no re-show while up");
        assert!(!toast.expire(13_999));
        assert!(toast.expire(14_000));
        assert!(!toast.is_active());
        assert!(!toast.expire(20_000), "expiry fires once");
        // A request over Settings or the overlay is dropped,
        // never queued to pop up over a real surface later.
        assert!(!toast.request(true, false));
        assert!(!toast.request(false, true));
        assert!(!toast.is_active());
        assert!(toast.request(false, false));
        assert!(!toast.request(false, false), "already pending");
        // Ctrl+D during the toast dismisses it; a dismissed
        // toast cannot show from a stale pending frame.
        assert!(toast.show(30_000, [1.0, 2.0]));
        toast.dismiss();
        assert!(!toast.show(31_000, [1.0, 2.0]));
        assert!(!toast.is_active());
    }
    #[test] fn chip_last_wraps_whole_never_clips() {
        // Item Level, Quality, Sockets, Corrupted fit; the long
        // Evasion Rating chip wraps to row two whole.
        let rows = pack_chip_rows(&[90.0, 90.0, 80.0, 80.0, 180.0], 470.0, 6.0);
        assert_eq!(rows, vec![vec![0, 1, 2, 3], vec![4]]);
        assert_eq!(pack_chip_rows(&[500.0], 470.0, 6.0), vec![vec![0]]);
        assert!(pack_chip_rows(&[], 470.0, 6.0).is_empty());
    }

    #[test] fn rune_sockets_inside_art_by_item_type() {
        // Runeseeker's Call wand, 6 sockets: 2 columns x 3
        // rows inside the art (Leonardo approved preview).
        let six = rune_socket_layout("Wands", 6);
        assert_eq!(six.len(), 6);
        assert!(six.iter().all(|(x, _)| *x == 0.32 || *x == 0.68));
        let mut ys: Vec<i32> = six.iter()
            .map(|(_, y)| (y * 100.0) as i32).collect();
        ys.sort(); ys.dedup();
        assert_eq!(ys.len(), 3);
        // Staff with 3 stacks in one vertical column.
        let staff = rune_socket_layout("Staves", 3);
        assert!(staff.iter().all(|(x, _)| *x == 0.5));
        assert!(staff[0].1 < staff[1].1 && staff[1].1 < staff[2].1);
        // Dagger/wand 2 sockets stack; body/helmet 2 sit
        // side by side, 3 as a triangle.
        assert_eq!(rune_socket_layout("Daggers", 2)[0].0, 0.5);
        let body = rune_socket_layout("Body Armours", 2);
        assert!(body[0].0 < body[1].0 && body[0].1 == body[1].1);
        let helm = rune_socket_layout("Helmets", 3);
        assert_eq!(helm[2].0, 0.5);
        assert!(helm[2].1 > helm[0].1);
        // Every center stays inside the art field.
        for class in ["Wands", "Staves", "Body Armours", "Helmets"] {
            for n in 1..=6 {
                for (x, y) in rune_socket_layout(class, n) {
                    assert!((0.0..=1.0).contains(&x)
                        && (0.0..=1.0).contains(&y));
                }
            }
        }
        assert!(rune_socket_layout("Wands", 0).is_empty());
    }
    #[test] fn rune_circles_wrap_together_never_split() {
        // Ghoul Cry labels: one 30px circle would fit after
        // Sockets, the second would wrap alone. Both circles
        // go to the next row together, also with 3 sockets.
        let rows = pack_chip_rows_grouped(
            &[55.0, 95.0, 125.0, 110.0, 95.0, 30.0, 30.0],
            548.0, 6.0, Some(5));
        assert_eq!(rows, vec![vec![0, 1, 2, 3, 4], vec![5, 6]]);
        let rows3 = pack_chip_rows_grouped(
            &[55.0, 95.0, 125.0, 110.0, 95.0, 30.0, 30.0, 30.0],
            548.0, 6.0, Some(5));
        assert_eq!(rows3, vec![vec![0, 1, 2, 3, 4], vec![5, 6, 7]]);
        // When everything fits, one row as before.
        let fit = pack_chip_rows_grouped(
            &[55.0, 95.0, 95.0, 30.0, 30.0], 548.0, 6.0, Some(3));
        assert_eq!(fit, vec![vec![0, 1, 2, 3, 4]]);
    }
    #[test] fn focus_never_granted_never_hides() {
        // The exact v0.1.1 failure: shown over the game, focus stays
        // with the game forever. Overlay must remain visible.
        let mut s = OverlayState::default();
        s.show(1_000);
        assert!(!s.on_focus(false, 2_000));
        assert!(!s.on_focus(false, 60_000));
        assert!(s.visible);
    }
    #[test] fn focus_loss_after_real_focus_hides() {
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_focus(true, 100));
        assert!(!s.on_focus(false, 500)); // inside grace
        assert!(s.visible);
        assert!(s.on_focus(false, FOCUS_GRACE_MS + 1));
        assert!(!s.visible);
    }
    #[test] fn pinned_and_settings_never_focus_hide() {
        let mut s = OverlayState::default();
        s.show(0); s.toggle_pin(0);
        s.on_focus(true, 100);
        assert!(!s.on_focus(false, 999_999));
        assert!(s.visible);
        let mut s = OverlayState::default();
        s.show(0); s.settings_open = true;
        s.on_focus(true, 100);
        assert!(!s.on_focus(false, 999_999));
    }
    #[test] fn ctrl_held_never_focus_hides_until_release() {
        let mut s = OverlayState::default();
        s.show(0); s.on_focus(true, 100);
        assert!(!s.on_ctrl(true, false, 0));
        assert!(!s.on_focus(false, 999_999));
        assert!(s.visible);
        // Release itself now closes (Leonardo hold-to-keep).
        assert!(s.on_ctrl(false, false, 0));
        assert!(!s.visible);
    }
    #[test] fn ctrl_release_closes_unless_pinned() {
        // Ctrl+D flow: overlay up while Ctrl held, release closes.
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_ctrl(true, false, 0));
        assert!(s.visible);
        assert!(s.on_ctrl(false, false, 0));
        assert!(!s.visible);
        // Pin exception: Ctrl+Alt+D while holding, release stays.
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_ctrl(true, false, 0));
        assert!(s.toggle_pin(10));
        assert!(!s.on_ctrl(true, false, 0));
        assert!(!s.on_ctrl(false, false, 0));
        assert!(s.visible && s.pinned);
        // Pin command after the 2s hold auto-pin keeps the
        // pin, never toggles it off (Leonardo 2026-12-26).
        assert!(s.pin(20));
        assert!(s.visible && s.pinned);
        assert!(!s.on_ctrl(false, false, 30));
        assert!(s.visible && s.pinned);
        // Unpin while holding Ctrl re-arms: release closes.
        assert!(!s.on_ctrl(true, false, 0));
        assert!(!s.toggle_pin(20));
        assert!(!s.on_ctrl(true, false, 0));
        assert!(s.on_ctrl(false, false, 0));
        assert!(!s.visible);
    }
    #[test] fn ctrl_never_held_never_release_closes() {
        // Alt+E pillar opened without Ctrl: no arm, stays up
        // under the normal mouse-leave/focus rules.
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_ctrl(false, false, 0));
        assert!(s.visible);
        // Pressing and holding Ctrl over it arms release-close.
        assert!(!s.on_ctrl(true, false, 0));
        assert!(s.on_ctrl(false, false, 0));
        assert!(!s.visible);
        // A fresh showing starts unarmed again.
        s.show(1_000);
        assert!(!s.on_ctrl(false, false, 0));
        assert!(s.visible);
    }
    #[test] fn ctrl_release_exemptions_disarm() {
        // Settings open: release never closes, arm cleared.
        let mut s = OverlayState::default();
        s.show(0); s.settings_open = true;
        assert!(!s.on_ctrl(true, false, 0));
        assert!(!s.on_ctrl(false, false, 0));
        assert!(s.visible);
        s.settings_open = false;
        assert!(!s.on_ctrl(false, false, 0));
        assert!(s.visible);
        // Caller exemption (toast / Open in Trade hold): same.
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_ctrl(true, false, 0));
        assert!(!s.on_ctrl(false, true, 0));
        assert!(s.visible);
        assert!(!s.on_ctrl(false, false, 0));
        assert!(s.visible);
    }
    #[test] fn hold_ctrl_two_seconds_pins_until_x_esc_or_click_outside() {
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_ctrl(true, false, 1_000));
        assert_eq!(s.ctrl_hold_pin_remaining_ms(1_000), Some(CTRL_HOLD_PIN_MS));
        // Just before the threshold: not pinned, release closes.
        assert!(!s.check_ctrl_hold_pin(1_000 + CTRL_HOLD_PIN_MS - 1, false));
        assert!(!s.pinned);
        // Threshold reached while still holding: pins once.
        assert!(s.check_ctrl_hold_pin(1_000 + CTRL_HOLD_PIN_MS, false));
        assert!(s.pinned && s.visible);
        assert!(!s.check_ctrl_hold_pin(9_999, false)); // once only
        assert_eq!(s.ctrl_hold_pin_remaining_ms(9_999), None);
        // Releasing Ctrl after pinning keeps it up.
        assert!(!s.on_ctrl(false, false, 10_000));
        assert!(s.visible && s.pinned);
        // Focus loss does not close a pinned overlay, but
        // Esc does and clears the pin.
        s.on_focus(true, 10_100);
        assert!(!s.on_focus(false, 999_999));
        assert!(s.visible && s.pinned);
        assert!(s.on_escape());
        assert!(!s.visible && !s.pinned);
        // Next showing starts unpinned: release closes again.
        s.show(20_000);
        assert!(!s.on_ctrl(true, false, 20_000));
        assert!(s.on_ctrl(false, false, 20_500));
        assert!(!s.visible);
    }
    #[test] fn release_after_threshold_without_frame_still_pins() {
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_ctrl(true, false, 0));
        // No frame at the threshold; release just after it.
        assert!(!s.on_ctrl(false, false, CTRL_HOLD_PIN_MS + 50));
        assert!(s.visible && s.pinned);
        assert!(s.on_click_outside());
        assert!(!s.visible && !s.pinned);
    }
    #[test] fn short_ctrl_hold_never_pins_and_click_outside_unpinned_keeps() {
        let mut s = OverlayState::default();
        s.show(0);
        assert!(!s.on_ctrl(true, false, 0));
        assert!(!s.on_click_outside()); // unpinned: no early close
        assert!(s.visible);
        assert!(s.on_ctrl(false, false, CTRL_HOLD_PIN_MS - 1));
        assert!(!s.visible && !s.pinned);
        // Exempt hold (settings/toast/trade) never counts.
        s.show(10_000);
        assert!(!s.on_ctrl(true, true, 10_000));
        assert_eq!(s.ctrl_hold_pin_remaining_ms(99_999), None);
        assert!(!s.check_ctrl_hold_pin(99_999, true));
        assert!(!s.pinned && s.visible);
    }
    #[test] fn escape_hides_pinned_or_not_and_reshow_resets() {
        let mut s = OverlayState::default();
        s.show(0);
        assert!(s.on_escape()); assert!(!s.visible);
        s.show(10_000);
        assert!(s.visible); assert!(!s.had_focus);
        s.toggle_pin(10_000);
        assert!(s.pinned); assert!(s.on_escape()); assert!(!s.visible && !s.pinned);
    }
    #[test] fn header_close_button_always_fits() {
        assert!(header_fits(OVERLAY_WIDTH));
        assert!(header_fits(512.0), "640 physical at DPI 125 percent = 512 logical");
        // Close slot starts well inside the window, never clipped.
        assert!(OVERLAY_WIDTH - HEADER_PADDING - HEADER_CLOSE > 460.0);
    }
    #[test] fn trade_hold_until_poe_foreground_again() {
        let mut h = TradeHold::default();
        assert!(!h.suppresses_hide());
        h.start();
        assert!(h.suppresses_hide());
        // Browser still opening, PoE still foreground: no release.
        assert!(!h.on_foreground(true));
        assert!(h.suppresses_hide());
        // Browser foreground: held through focus loss/mouse leave.
        assert!(!h.on_foreground(false));
        assert!(h.suppresses_hide());
        // Back to PoE: release once.
        assert!(h.on_foreground(true));
        assert!(!h.suppresses_hide());
        assert!(!h.on_foreground(true));
    }
    #[test] fn mouse_leave_hides_only_after_entering() {
        let mut t = MouseLeaveTracker::default();
        // Ctrl+D: mouse on the item, outside overlay, never entered.
        assert!(!t.on_cursor(false, false, 0));
        assert!(!t.on_cursor(false, false, 60_000));
        // Enter, then leave: grace, then hide.
        assert!(!t.on_cursor(true, false, 61_000));
        assert!(!t.on_cursor(false, false, 61_100));
        assert!(!t.on_cursor(false, false, 61_100 + MOUSE_LEAVE_GRACE_MS - 1));
        assert!(t.on_cursor(false, false, 61_100 + MOUSE_LEAVE_GRACE_MS));
        // After hide it needs a fresh entry before hiding again.
        assert!(!t.on_cursor(false, false, 999_999));
    }
    #[test] fn mouse_leave_exemptions_hold_and_reset() {
        // pinned / settings / compare hovered / dragging / editing
        // all arrive as exempt=true.
        let mut t = MouseLeaveTracker::default();
        assert!(!t.on_cursor(true, false, 0));
        assert!(!t.on_cursor(false, false, 100)); // timer starts
        assert!(!t.on_cursor(false, true, 200));  // exempt resets
        assert!(!t.on_cursor(false, false, 300)); // timer restarts
        assert!(!t.on_cursor(false, false, 300 + MOUSE_LEAVE_GRACE_MS - 1));
        // Re-entering cancels a pending hide.
        assert!(!t.on_cursor(true, false, 1_000));
        assert!(!t.on_cursor(false, false, 1_100));
        assert!(!t.on_cursor(true, false, 1_100 + MOUSE_LEAVE_GRACE_MS));
        assert!(!t.on_cursor(false, false, 2_000));
        assert!(t.on_cursor(false, false, 2_000 + MOUSE_LEAVE_GRACE_MS));
    }
    #[test] fn alt_e_reopens_running_verisium_scan() {
        // Leonardo 2026-12-28: scan hid by mouse leave or
        // Esc while pricing, later Alt+E coalesced and
        // showed nothing until the scan ended.
        assert_eq!(expedition_alt_e(false, false),
            ExpeditionAltE::StartScan);
        assert_eq!(expedition_alt_e(false, true),
            ExpeditionAltE::StartScan);
        assert_eq!(expedition_alt_e(true, false),
            ExpeditionAltE::ReopenRunningScan);
        assert_eq!(expedition_alt_e(true, true),
            ExpeditionAltE::AlreadyVisible);
        assert!(expedition_checking_holds_surface(true));
        assert!(!expedition_checking_holds_surface(false));
        // The hold is a mouse leave exemption: entering then
        // leaving during pricing never hides the panel.
        let mut t = MouseLeaveTracker::default();
        assert!(!t.on_cursor(true, false, 0));
        assert!(!t.on_cursor(false,
            expedition_checking_holds_surface(true), 60_000));
    }
    #[test] fn tray_reopen_after_hide() {
        let mut s = OverlayState::default();
        s.show(0); s.hide();
        assert!(!s.visible);
        s.show(5_000); // tray click / double click
        assert!(s.visible);
        assert!(!s.on_focus(false, 999_999)); // focus still with game
        assert!(s.visible);
    }
}

/// Integer window/monitor rectangle in physical pixels. Coordinates
/// can be negative: Leonardo's tray rect sits at x=-195, a monitor
/// left of the primary. Absolute 12,12 anchoring put the overlay on
/// the wrong monitor, so position is computed from the PoE2 window
/// rect clamped into that monitor's work area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectI { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

pub const PANEL_FRACTION: f64 = 0.335;
/// Position beside the in-game side panel, never top-left over the
/// character. Inventory is the right panel: overlay sits immediately
/// left of it. Cursor on the left panel (stash/vendor) mirrors the
/// rule: overlay immediately right of that panel, so it never covers
/// the hovered item. Cursor elsewhere defaults to beside inventory.
/// Ready toast: bottom center of the work area (Leonardo), exact
/// window size, 24px above the taskbar edge.
/// Settings opens centered on the user's screen (Leonardo
/// 2026-12-25), centered in the monitor work area so the
/// taskbar never shifts it, clamped when the window is
/// larger than the work area. Negative monitor origins
/// (second monitor left of primary) center correctly.
pub fn centered_position(work: RectI, width: i32, height: i32) -> (i32, i32) {
    let max_x = (work.right - width).max(work.left);
    let max_y = (work.bottom - height).max(work.top);
    ((work.left + (work.right - work.left - width) / 2).clamp(work.left, max_x),
     (work.top + (work.bottom - work.top - height) / 2).clamp(work.top, max_y))
}
/// Inventory marker approved 2026-12-31: white veil at
/// 5 percent over the game monitor, clean spotlight at
/// the Ctrl+D cursor, one magenta dot only, no outline
/// and no ring. Geometry is
/// logical points for the egui viewport, from physical
/// monitor rect, physical cursor and DPI scale. The
/// spotlight is an approximate cell around the cursor,
/// never a claim about exact item bounds.
pub const INVENTORY_VEIL_ALPHA: u8 = 13;
pub const INVENTORY_SPOT_INNER: f32 = 70.0;
pub const INVENTORY_SPOT_OUTER: f32 = 190.0;
pub const INVENTORY_DOT_RADIUS: f32 = 10.0;
pub const INVENTORY_DOT_RGB: [u8; 3] = [0xff, 0x2b, 0xd6];
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InventoryMarkerGeometry {
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub center: [f32; 2],
}
/// White veil pixel composited over a game pixel.
/// Alpha 13 of 255 is the approved 5 percent. The
/// spotlight paints nothing, alpha zero, so the game
/// pixel passes through unchanged.
pub fn composite_white_veil(rgb: [u8; 3]) -> [u8; 3] {
    let a = INVENTORY_VEIL_ALPHA as u32;
    rgb.map(|c| ((255 * a + c as u32 * (255 - a)) / 255) as u8)
}
/// Short smooth entrance for the veil and dot, approved
/// 2026-12-31. Ease out so most of the 5 percent veil is
/// present quickly and the last step never pops.
pub const INVENTORY_FADE_MS: u64 = 180;
pub fn inventory_marker_fade_alpha(elapsed_ms: u64) -> u8 {
    if elapsed_ms >= INVENTORY_FADE_MS { return 255; }
    let t = elapsed_ms as f32 / INVENTORY_FADE_MS as f32;
    let eased = 1.0 - (1.0 - t).powi(3);
    (eased * 255.0).round() as u8
}
/// Premultiplied ARGB pixels for the native Windows
/// layered marker window. Veil pixels are white at alpha
/// 13 of 255, so premultiplied rgb is also 13. The
/// spotlight is circular: alpha zero at the center,
/// rising to the full veil alpha over a wide smoothstep
/// band, so no straight edge can read as a black box
/// around the item (Leonardo photo 2026-12-31, the hard
/// 180 by 180 rectangle of v0.4.197 did exactly that).
/// The magenta dot keeps the photo size, radius 10,
/// pure magenta with one pixel of antialiasing at its
/// edge, no dark outline and no ring. Magenta was
/// Leonardo choice over gold, which vanished on golden
/// waystones. This buffer is what UpdateLayeredWindow
/// composites, so no GL framebuffer alpha is involved at
/// all. The egui viewport version showed an opaque gray
/// veil and a black spotlight square on Leonardo PC
/// because the layered style winit adds for mouse
/// passthrough made DWM ignore the framebuffer alpha
/// channel.
pub fn inventory_marker_pixels(width: i32, height: i32,
                               center: (i32, i32),
                               scale: f32) -> Vec<u32> {
    let w = width.max(0) as usize;
    let h = height.max(0) as usize;
    let a = INVENTORY_VEIL_ALPHA as u32;
    let veil = (a << 24) | (a << 16) | (a << 8) | a;
    let mut pixels = vec![veil; w * h];
    if w == 0 || h == 0 { return pixels; }
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let inner = INVENTORY_SPOT_INNER * scale;
    let outer = INVENTORY_SPOT_OUTER * scale;
    let reach = outer.ceil() as i32 + 1;
    for y in (center.1 - reach)..=(center.1 + reach) {
        if y < 0 || y >= height { continue; }
        for x in (center.0 - reach)..=(center.0 + reach) {
            if x < 0 || x >= width { continue; }
            let dx = x as f32 + 0.5 - center.0 as f32;
            let dy = y as f32 + 0.5 - center.1 as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist >= outer { continue; }
            let t = ((dist - inner) / (outer - inner))
                .clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let alpha = (smooth * a as f32).round() as u32;
            pixels[y as usize * w + x as usize] =
                (alpha << 24) | (alpha << 16)
                    | (alpha << 8) | alpha;
        }
    }
    let radius = INVENTORY_DOT_RADIUS * scale;
    let reach = radius.ceil() as i32 + 1;
    for y in (center.1 - reach)..=(center.1 + reach) {
        if y < 0 || y >= height { continue; }
        for x in (center.0 - reach)..=(center.0 + reach) {
            if x < 0 || x >= width { continue; }
            let dx = x as f32 + 0.5 - center.0 as f32;
            let dy = y as f32 + 0.5 - center.1 as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            let cover = (radius + 0.5 - dist).clamp(0.0, 1.0);
            if cover <= 0.0 { continue; }
            let alpha = (cover * 255.0).round() as u32;
            let channel = |i: usize| {
                INVENTORY_DOT_RGB[i] as u32 * alpha / 255
            };
            pixels[y as usize * w + x as usize] =
                (alpha << 24) | (channel(0) << 16)
                    | (channel(1) << 8) | channel(2);
        }
    }
    pixels
}
pub fn inventory_marker_geometry(monitor: RectI,
                                 cursor: (i32, i32),
                                 scale: f32)
    -> InventoryMarkerGeometry {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    InventoryMarkerGeometry {
        position: [monitor.left as f32 / scale,
                   monitor.top as f32 / scale],
        size: [(monitor.right - monitor.left) as f32 / scale,
               (monitor.bottom - monitor.top) as f32 / scale],
        center: [(cursor.0 - monitor.left) as f32 / scale,
                 (cursor.1 - monitor.top) as f32 / scale],
    }
}
pub fn toast_position(work: RectI, width: i32, height: i32) -> (i32, i32) {
    ((work.left + ((work.right - work.left - width) / 2)).max(work.left + 4),
     (work.bottom - height - 24).max(work.top + 4))
}
pub fn overlay_position(anchor: Option<RectI>, work: RectI, width: i32, height: i32) -> (i32, i32) {
    overlay_position_beside_panel(anchor, work, width, height, None)
}
pub fn overlay_position_beside_panel(anchor: Option<RectI>, work: RectI, width: i32, height: i32,
                                     cursor: Option<(i32, i32)>) -> (i32, i32) {
    let (want_x, want_y) = match anchor {
        Some(a) => {
            let poe_w = (a.right - a.left).max(1);
            let panel = (poe_w as f64 * PANEL_FRACTION).round() as i32;
            // Cursor side decides, like EE2 (Leonardo screenshots
            // 2026-12-25, reversing the v0.1.10 fixed rule): item
            // hovered in the left panel (merchant/stash) puts the
            // overlay immediately right of that panel, item in the
            // inventory (right panel) puts it immediately left of
            // the inventory, so it never covers the hovered panel.
            // The side threshold is the window centre, not the
            // panel edge: a stash with its tab list open is wider
            // than PANEL_FRACTION, so items in its right columns
            // sat past the old threshold and intermittently opened
            // beside the inventory (Leonardo 2026-12-25). Cursor
            // at/after centre (inventory, ground, pillar) or
            // absent defaults to beside the inventory.
            match cursor {
                Some((cx, _)) if cx >= a.left && cx < a.left + poe_w / 2 =>
                    (a.left + panel + 28, a.top + 4),
                _ => (a.right - panel - width - 28, a.top + 4),
            }
        }
        None => (work.right - width - 28, work.top + 4),
    };
    let max_x = (work.right - width).max(work.left);
    let max_y = (work.bottom - height).max(work.top);
    (want_x.clamp(work.left, max_x), want_y.clamp(work.top, max_y))
}

#[cfg(test)]
mod position_tests {
    use super::*;
    #[test] fn negative_monitor_anchor() {
        // PoE2 on the left monitor, work area -1920..0 like the
        // tray rect x=-195 in Leonardo's v0.1.4 log.
        let work = RectI { left: -1920, top: 0, right: 0, bottom: 1040 };
        let poe = RectI { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert_eq!(overlay_position(Some(poe), work, 720, 760), (-720-643-28, 4));
        // merchant cursor on that monitor: right of the left
        // panel (-1920 + 643 + 28), still on the same monitor
        assert_eq!(overlay_position_beside_panel(Some(poe), work, 720, 760,
            Some((-1700, 500))), (-1249, 4));
    }
    #[test] fn settings_centered_on_screen() {
        // Leonardo 2560x1440 at 125%: Settings 860x640 logical
        // is 1075x800 physical, work height 1390 with taskbar.
        let work = RectI { left: 0, top: 0, right: 2560, bottom: 1390 };
        assert_eq!(centered_position(work, 1075, 800), (742, 295));
        // second monitor left of primary centers on itself
        let left = RectI { left: -1920, top: 0, right: 0, bottom: 1040 };
        assert_eq!(centered_position(left, 860, 640), (-1390, 200));
        // window larger than work area clamps to its origin
        let small = RectI { left: 100, top: 50, right: 700, bottom: 450 };
        assert_eq!(centered_position(small, 860, 640), (100, 50));
    }
    #[test] fn clamped_inside_work_area() {
        let work = RectI { left: 0, top: 0, right: 1920, bottom: 1040 };
        let poe = RectI { left: 1800, top: 900, right: 1920, bottom: 1080 };
        assert_eq!(overlay_position(Some(poe), work, 720, 760), (1132, 280));
    }
    #[test] fn no_anchor_uses_work_origin_and_small_work() {
        let work = RectI { left: -1280, top: 0, right: -880, bottom: 600 };
        assert_eq!(overlay_position(None, work, 720, 760), (-1280, 0));
    }
    #[test] fn reshow_after_win32_show_never_focus_hides_in_grace() {
        let mut s = OverlayState::default();
        s.hide();
        s.show(100_000); // Win32 show, UI syncs state on wake
        assert!(!s.on_focus(false, 100_500));
        assert!(!s.on_focus(false, 999_999)); // never focused
        assert!(s.visible);
    }
}

#[cfg(test)]
mod beside_inventory_tests {
    use super::*;
    #[test] fn beside_inventory_2560() {
        let work = RectI{left:0,top:0,right:2560,bottom:1390};
        let poe = RectI{left:0,top:0,right:2560,bottom:1440};
        // inventory starts 2560-round(2560*.335)=1702; 720 wide
        // ends 1674, a little further left (28 gap, v0.1.91)
        assert_eq!(overlay_position_beside_panel(Some(poe),work,720,760,Some((2200,500))),(954,4));
        // merchant/stash cursor left panel (ends 858): overlay
        // immediately right of that panel, like EE2, never over it
        assert_eq!(overlay_position_beside_panel(Some(poe),work,720,760,Some((300,500))),(886,4));
        // wide stash (tab list open): right-column item past the
        // panel edge (858) but left of centre still opens right
        // of the left panel, never beside the inventory
        assert_eq!(overlay_position_beside_panel(Some(poe),work,720,760,Some((1000,500))),(886,4));
        assert_eq!(overlay_position_beside_panel(Some(poe),work,720,760,Some((1279,500))),(886,4));
        // merchant/stash open, item hovered in inventory (right
        // half, Leonardo log x=1823): beside inventory, never
        // forced to the merchant side
        assert_eq!(overlay_position_beside_panel(Some(poe),work,720,760,Some((1823,500))),(954,4));
        // cursor at centre defaults beside inventory
        assert_eq!(overlay_position_beside_panel(Some(poe),work,720,760,Some((1280,500))),(954,4));
        // cursor outside the PoE window defaults beside inventory
        assert_eq!(overlay_position_beside_panel(Some(poe),work,720,760,Some((-400,500))),(954,4));
        // no cursor defaults beside inventory, never 12,12
        assert_eq!(overlay_position(Some(poe),work,720,760),(954,4));
    }
}

/// Responsive physical overlay size for any resolution/aspect/DPI.
/// Width: desired logical width scaled by DPI, capped to space left
/// of the inventory panel and to work area; floor 360 physical so
/// Min/Max and X stay usable, UI zoom scales content to fit.
/// Height capped to work area height minus margins.
pub fn responsive_size(poe: Option<RectI>, work: RectI, logical: [f32;2], dpi_scale: f32) -> (i32,i32) {
    responsive_size_for(poe, work, logical, dpi_scale, true)
}
/// Overlay height is the full PoE window height minus a small
/// margin (Leonardo v0.1.12: as tall as the user screen), fixed
/// beside the character inventory. Settings keeps a capped height.
pub fn responsive_size_for(poe: Option<RectI>, work: RectI, logical: [f32;2], dpi_scale: f32, full_height: bool) -> (i32,i32) {
    // Physical pixels throughout. logical is the design size in egui
    // points; multiplying by DPI alone made v0.1.6 900x950 physical on
    // Leonardo 2560x1440 at 125 percent, covering most of the game.
    // Hard caps: width at most 25 percent of the PoE window width and
    // at most 560 logical points. Overlay height: full PoE height
    // minus 8 (4 top + 4 bottom, near 100% of screen height,
    // Leonardo v0.1.91), capped to the work area.
    let scale = dpi_scale.clamp(0.75, 2.5);
    let mut w = ((if full_height { logical[0].min(OVERLAY_WIDTH) } else { logical[0] }) * scale) as i32;
    let mut h = (logical[1] * scale) as i32;
    if let Some(a) = poe {
        let poe_w = (a.right - a.left).max(1);
        let poe_h = (a.bottom - a.top).max(1);
        let panel = (poe_w as f64 * PANEL_FRACTION).round() as i32;
        let beside = poe_w - panel - 24;
        let quarter = (poe_w as f64 * 0.29).round() as i32;
        if full_height { w = w.min(beside.max(320)).min(quarter.max(320)); }
        h = if full_height { (poe_h - 8).max(320) }
            else { h }; // settings exact size, clamped to work area below
    } else if full_height {
        // No PoE anchor yet (tray first open): still force the
        // full work-area height, never the 1100 logical design
        // height (Leonardo: overlay height did not grow).
        h = (work.bottom - work.top - 8).max(320);
    }
    if full_height {
        w = w.min((work.right - work.left - 12).max(320)).max(320);
        // Full height means the game/screen height minus 8,
        // even when the work area is shorter (taskbar): capping
        // to the work area is what kept it visibly short.
        h = h.max(320);
    } else {
        // Settings exact logical size: no 320 floor forcing a
        // bigger window than requested. Only clamp to work area.
        w = w.min((work.right - work.left - 12).max(1)).max(1);
        h = h.min((work.bottom - work.top - 12).max(1)).max(1);
    }
    (w,h)
}
#[cfg(test)]
mod responsive_tests {
    use super::*;
    fn check(poe_w:i32,poe_h:i32,dpi:f32,left:i32) {
        let poe=RectI{left,top:0,right:left+poe_w,bottom:poe_h};
        let work=RectI{left,top:0,right:left+poe_w,bottom:poe_h-50};
        let (w,h)=responsive_size(Some(poe),work,[600.0,760.0],dpi);
        let (x,y)=overlay_position_beside_panel(Some(poe),work,w,h,Some((left+poe_w-100,400)));
        assert!(w>=320 && h>=320, "{poe_w}x{poe_h} dpi{dpi} -> {w}x{h}");
        assert!(x>=work.left && x+w<=work.right, "offscreen x {x}+{w} work {work:?}");
        assert!(y>=work.top && y+h<=poe.bottom, "offscreen y {y}+{h}");
        let inventory_x = poe.right - (poe_w as f64*PANEL_FRACTION).round() as i32;
        assert!(x+w <= inventory_x, "covers inventory {x}+{w} > {inventory_x} at {poe_w}x{poe_h} dpi{dpi}");
        assert!((w as f64) <= poe_w as f64 * 0.32, "too wide {w} of poe {poe_w} dpi{dpi}");
        assert!(h >= poe_h - 58, "overlay must be full height {h} of poe {poe_h}");
    }
    #[test] fn all_resolutions_and_dpi() {
        for (w,h) in [(1280,720),(1920,1080),(2560,1440),(3440,1440),(3840,2160)] {
            for dpi in [1.0,1.25,1.5,2.0] { check(w,h,dpi,0); }
        }
        check(1920,1080,1.0,-1920); // second monitor negative
        check(2560,1440,1.25,0);    // Leonardo main
        // Leonardo exact v0.1.6 regression: was 900x950 at x=790.
        let poe=RectI{left:0,top:0,right:2560,bottom:1440};
        let work=RectI{left:0,top:0,right:2560,bottom:1390};
        let (w,h)=responsive_size(Some(poe),work,[720.0,760.0],1.25);
        let (x,_)=overlay_position_beside_panel(Some(poe),work,w,h,Some((2200,500)));
        assert!(w<=750 && h==1432, "his size {w}x{h} forced full height 1440-8, not work-capped");
        assert!((900..=1700).contains(&x) && x+w<=1702, "his rect x={x} w={w}");
    }
}

/// v0.1.9: price-check show must never steal game keyboard. Leonardo
/// could not open inventory because overlay took foreground and focus
/// grace kept it. Only explicit tray/settings/menu activation focuses.
pub fn show_activates(reason: &str) -> bool {
    matches!(reason, "tray click" | "tray menu settings" | "menu" | "gear settings" | "footer settings" | "settings back")
}
#[cfg(test)]
mod activation_tests {
    use super::*;
    #[test] fn price_check_never_activates() {
        assert!(!show_activates("ctrl+d after copy"));
        assert!(!show_activates("pin"));
        assert!(show_activates("tray click"));
        assert!(show_activates("menu"));
        assert!(show_activates("gear settings"));
        assert!(show_activates("footer settings"));
        assert!(show_activates("tray menu settings"));
    }
    #[test] fn poe_foreground_never_focus_hides() {
        // Overlay shown no-activate, PoE keeps focus: stays visible.
        let mut s = OverlayState::default(); s.show(0);
        assert!(!s.on_focus(false, 999_999)); assert!(s.visible);
    }
}

#[cfg(test)]
mod tray_size_tests {
    use super::*;
    #[test] fn settings_full_size_not_overlay_cap() {
        let work=RectI{left:0,top:0,right:2560,bottom:1390};
        let poe=RectI{left:0,top:0,right:2560,bottom:1440};
        assert_eq!(responsive_size_for(Some(poe),work,[760.0,560.0],1.25,false),(950,700));
        assert_eq!(responsive_size_for(None,work,[520.0,1100.0],1.25,true),(650,1382));
    }
}

#[cfg(test)]
mod inventory_marker_tests {
    use super::*;
    #[test]
    fn marker_negative_monitor_and_dpi() {
        let g = inventory_marker_geometry(
            RectI { left: -1920, top: 0, right: 0, bottom: 1080 },
            (-960, 540), 1.25);
        assert_eq!(g.position, [-1536.0, 0.0]);
        assert_eq!(g.size, [1536.0, 864.0]);
        assert_eq!(g.center, [768.0, 432.0]);
        assert_eq!(INVENTORY_VEIL_ALPHA, 13);
        // 5 percent white over dark game pixel stays
        // near the game color, never gray opaque.
        assert_eq!(composite_white_veil([20, 30, 40]),
            [31, 41, 50]);
        assert_eq!(composite_white_veil([0, 0, 0]),
            [13, 13, 13]);
    }
    #[test]
    fn marker_pixels_veil_spotlight_dot_and_fade() {
        // 400x300 at scale 1, cursor in the middle.
        let px = inventory_marker_pixels(400, 300, (200, 150), 1.0);
        assert_eq!(px.len(), 400 * 300);
        // Corner is premultiplied white at 5 percent.
        assert_eq!(px[0], 0x0d0d_0d0d);
        // Spotlight interior away from the dot is fully
        // transparent zero, never black opaque.
        assert_eq!(px[100 * 400 + 150], 0);
        assert_eq!(px[150 * 400 + 280], 0);
        // Dot is pure opaque magenta to its edge, no
        // dark outline and no ring around it.
        assert_eq!(px[150 * 400 + 200], 0xffff_2bd6);
        assert_eq!(px[150 * 400 + 208], 0xffff_2bd6);
        // Edge pixel is antialiased magenta, never dark.
        let edge = px[150 * 400 + 209];
        assert!(edge >> 24 > 200 && (edge >> 16) as u8 > 200);
        assert_eq!(px[150 * 400 + 215], 0);
        // Spotlight ramp: alpha zero at the center, full
        // veil far away, monotonic with no step above one
        // level between neighbours, along the row and the
        // diagonal, so no black box edge can appear.
        let alpha_at = |x: usize, y: usize| px[y * 400 + x] >> 24;
        assert_eq!(alpha_at(215, 150), 0);
        assert_eq!(alpha_at(399, 150), 13);
        assert_eq!(alpha_at(399, 299), 13);
        let mut prev = 0;
        for x in 215..400 {
            let a = alpha_at(x, 150);
            assert!(a >= prev && a - prev <= 1,
                "row ramp step at {x}: {prev} to {a}");
            prev = a;
        }
        assert_eq!(prev, 13);
        let mut prev = 0;
        for d in 15..140 {
            let a = alpha_at(200 + d, 150 + d);
            assert!(a >= prev && a - prev <= 1,
                "diagonal ramp step at {d}: {prev} to {a}");
            prev = a;
        }
        // Fade: starts invisible, ends full at 180ms,
        // monotonic, ease out past half by the midpoint.
        assert_eq!(inventory_marker_fade_alpha(0), 0);
        assert_eq!(inventory_marker_fade_alpha(180), 255);
        assert_eq!(inventory_marker_fade_alpha(10_000), 255);
        assert!(inventory_marker_fade_alpha(90) > 200);
        let mut prev = 0;
        for ms in (0..=180).step_by(15) {
            let a = inventory_marker_fade_alpha(ms);
            assert!(a >= prev, "fade went backwards at {ms}");
            prev = a;
        }
    }
}
