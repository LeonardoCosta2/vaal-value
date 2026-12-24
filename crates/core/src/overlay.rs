//! Overlay visibility state machine, extracted so show/hide/pin/focus
//! behaviour is unit tested without a window.
//!
//! The v0.1.1 bug: Ctrl+D showed the overlay, Windows never granted it
//! focus (game in foreground), and the focus-loss rule hid it again
//! after the grace period, so it looked like nothing happened and the
//! app had crashed. Rule now: focus loss only hides the overlay if it
//! actually had focus at least once since it was shown.

pub const FOCUS_GRACE_MS: u64 = 2_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayState {
    pub visible: bool,
    pub pinned: bool,
    pub settings_open: bool,
    pub shown_at_ms: u64,
    pub had_focus: bool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self { visible: true, pinned: false, settings_open: false,
               shown_at_ms: 0, had_focus: false }
    }
}

impl OverlayState {
    pub fn show(&mut self, now_ms: u64) {
        self.visible = true;
        self.shown_at_ms = now_ms;
        self.had_focus = false;
    }
    pub fn hide(&mut self) {
        self.visible = false;
        self.had_focus = false;
    }
    /// Returns true when the overlay should hide now.
    pub fn on_focus(&mut self, focused: bool, now_ms: u64) -> bool {
        if focused {
            if self.visible { self.had_focus = true; }
            return false;
        }
        if !self.visible || self.pinned || self.settings_open { return false; }
        if !self.had_focus { return false; } // never got focus: stay up
        if now_ms.saturating_sub(self.shown_at_ms) <= FOCUS_GRACE_MS { return false; }
        self.hide();
        true
    }
    pub fn on_escape(&mut self) -> bool {
        if self.visible && !self.pinned { self.hide(); true } else { false }
    }
    pub fn toggle_pin(&mut self, now_ms: u64) -> bool {
        self.pinned = !self.pinned;
        if self.pinned { self.show(now_ms); }
        self.pinned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    #[test] fn escape_hides_unless_pinned_and_reshow_resets() {
        let mut s = OverlayState::default();
        s.show(0);
        assert!(s.on_escape()); assert!(!s.visible);
        s.show(10_000);
        assert!(s.visible); assert!(!s.had_focus);
        s.toggle_pin(10_000);
        assert!(!s.on_escape()); assert!(s.visible);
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
