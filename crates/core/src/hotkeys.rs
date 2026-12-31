//! Hotkey bindings and actions. Defaults match Exiled Exchange 2:
//! Ctrl+D price check, Ctrl+Alt+D pin, Alt+W wiki, Alt+E
//! Expedition pillar scan, Shift+Space menu. Ctrl+E marks a
//! Ritual Favours item as trash; the mark layer follows the
//! Favours window automatically, Ctrl+Shift+E only forces it
//! on or off when visual detection misses.
//! Chat commands bind a key to a chat text that is sent only on that key.
use crate::settings::Settings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    PriceCheck,
    PinToggle,
    Wiki,
    Expedition,
    RitualMark,
    RitualMarksToggle,
    Menu,
    ChatCommand(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Binding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String, // normalized: "D", "W", "Space", "F5", ...
}

/// Parse "Ctrl+Alt+D", "Shift+Space", "F5" into a binding.
pub fn parse_binding(s: &str) -> Option<Binding> {
    let mut b = Binding::default();
    for part in s.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()) {
        match part.to_lowercase().as_str() {
            "ctrl" | "control" => b.ctrl = true,
            "alt" => b.alt = true,
            "shift" => b.shift = true,
            "space" => b.key = "Space".into(),
            other => {
                if !b.key.is_empty() { return None; }
                b.key = other.to_uppercase();
            }
        }
    }
    let supported = b.key == "Space"
        || (b.key.len() == 1 && b.key.as_bytes()[0].is_ascii_uppercase())
        || matches!(b.key.as_str(),
            "F1"|"F2"|"F3"|"F4"|"F5"|"F6"|"F7"|"F8"|"F9"|"F10"|"F11"|"F12");
    if !supported { return None; }
    // Bare movement or dodge keys must never be swallowed.
    // Function keys are the only no-modifier bindings.
    if !b.ctrl && !b.alt && !b.shift && !b.key.starts_with('F') {
        return None;
    }
    Some(b)
}

/// Build a binding from a Settings capture button. The same
/// rules as typed settings apply: letters and Space need a
/// modifier, function keys may stand alone, and unsupported
/// keys never become a dead saved binding.
pub fn binding_from_parts(ctrl: bool, alt: bool, shift: bool,
                          key: &str) -> Option<Binding> {
    let mut label = String::new();
    if ctrl { label.push_str("Ctrl+"); }
    if alt { label.push_str("Alt+"); }
    if shift { label.push_str("Shift+"); }
    label.push_str(key);
    parse_binding(&label)
}

/// Action already using a candidate binding, ignoring the
/// action being edited. Chat commands count too, so capture
/// can never silently steal F5 hideout or another hotkey.
pub fn binding_conflict(settings: &Settings, own: &Action,
                        candidate: &Binding) -> Option<Action> {
    all_bindings(settings).into_iter()
        .find(|(binding, action)| binding == candidate && action != own)
        .map(|(_, action)| action)
}

impl Binding {
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl { parts.push("Ctrl"); }
        if self.alt { parts.push("Alt"); }
        if self.shift { parts.push("Shift"); }
        parts.push(&self.key);
        parts.join("+")
    }
}

/// Every binding the app must register, paired with its action. Chat
/// commands come from persisted settings as (key, text) pairs.
pub fn all_bindings(settings: &Settings) -> Vec<(Binding, Action)> {
    let mut out = Vec::new();
    let mut push = |s: &str, a: Action| {
        if let Some(b) = parse_binding(s) {
            if !out.iter().any(|(existing, _)| existing == &b) {
                out.push((b, a));
            }
        }
    };
    push(&settings.hotkey_price_check, Action::PriceCheck);
    push(&settings.hotkey_pin, Action::PinToggle);
    push(&settings.hotkey_wiki, Action::Wiki);
    push(&settings.hotkey_expedition, Action::Expedition);
    push(&settings.hotkey_ritual_mark, Action::RitualMark);
    push(&settings.hotkey_ritual_marks_toggle,
        Action::RitualMarksToggle);
    push(&settings.hotkey_menu, Action::Menu);
    for (key, text) in settings.chat_commands.iter().take(32) {
        if !text.trim().is_empty() {
            push(key, Action::ChatCommand(text.clone()));
        }
    }
    out
}

pub fn action_for(settings: &Settings, pressed: &Binding) -> Option<Action> {
    all_bindings(settings).into_iter()
        .find(|(b, _)| b == pressed).map(|(_, a)| a)
}

/// Exact modifier match for a raw key press from the low level
/// keyboard hook. Ctrl+D must not fire the Ctrl+Alt+D pin binding and
/// vice versa, and an unmodified D (character movement in game) must
/// never match anything.
pub fn match_pressed(bindings: &[(Binding, Action)], ctrl: bool, alt: bool,
                     shift: bool, key: &str) -> Option<Action> {
    bindings.iter()
        .find(|(b, _)| b.ctrl == ctrl && b.alt == alt && b.shift == shift
            && b.key.eq_ignore_ascii_case(key))
        .map(|(_, a)| a.clone())
}

/// Physical modifier state tracked from low level hook events.
///
/// GetAsyncKeyState cannot be trusted after our own synthetic
/// Ctrl+C copy: the injected Ctrl release clears the async state
/// even while Leonardo still physically holds Ctrl. His log on
/// 2026-12-26 showed every Ctrl+Alt+D attempt after Ctrl+D as
/// ctrl=false alt=true, so the pin binding never matched, while
/// the two second Ctrl hold still pinned from hook state. The
/// hook therefore tracks each physical modifier side itself and
/// only uses the async state as a fallback for a modifier that
/// was already down before the hook was installed.
pub fn modifier_bits(vk: u32) -> u32 {
    match vk {
        0xA0 => 1 << 0, // VK_LSHIFT
        0xA1 => 1 << 1, // VK_RSHIFT
        0xA2 => 1 << 2, // VK_LCONTROL
        0xA3 => 1 << 3, // VK_RCONTROL
        0xA4 => 1 << 4, // VK_LMENU (left Alt)
        0xA5 => 1 << 5, // VK_RMENU (right Alt)
        // Generic codes get their own bits. Treating a generic
        // Ctrl down as both sides was the stuck-Ctrl bug: the
        // matching release can arrive as VK_LCONTROL, which
        // cleared only the left bit and left a phantom right
        // Ctrl held forever. Then plain D matched Ctrl+D and
        // plain F5 matched Ctrl+F5, which has no binding.
        0x10 => 1 << 6, // VK_SHIFT, side unknown
        0x11 => 1 << 7, // VK_CONTROL, side unknown
        0x12 => 1 << 8, // VK_MENU, side unknown
        0x5B => 1 << 9, // VK_LWIN
        0x5C => 1 << 10, // VK_RWIN
        _ => 0,
    }
}

/// Normalize a generic modifier code to its physical side using
/// the low level hook scan code and extended flag. Left Ctrl is
/// scan 0x1D without LLKHF_EXTENDED, right Ctrl is the same scan
/// with it; Alt is 0x38 the same way; Shift scans differ per
/// side. Specific codes pass through untouched.
pub fn normalize_modifier_vk(vk: u32, scan_code: u32, flags: u32) -> u32 {
    let extended = flags & 0x01 != 0; // LLKHF_EXTENDED
    match vk {
        0x11 => if extended { 0xA3 } else { 0xA2 },
        0x12 => if extended { 0xA5 } else { 0xA4 },
        0x10 => match scan_code {
            0x36 => 0xA1, // right Shift scan
            _ => 0xA0,
        },
        _ => vk,
    }
}

fn modifier_family_bits(vk: u32) -> u32 {
    match vk {
        0xA0 | 0xA1 | 0x10 => 0b000011 | (1 << 6),
        0xA2 | 0xA3 | 0x11 => 0b001100 | (1 << 7),
        0xA4 | 0xA5 | 0x12 => 0b110000 | (1 << 8),
        0x5B | 0x5C => (1 << 9) | (1 << 10),
        _ => 0,
    }
}

/// Family slot for the hook last-down timestamps:
/// Ctrl, Alt, Shift, Win.
pub fn modifier_family_index(vk: u32) -> Option<usize> {
    match vk {
        0xA2 | 0xA3 | 0x11 => Some(0),
        0xA4 | 0xA5 | 0x12 => Some(1),
        0xA0 | 0xA1 | 0x10 => Some(2),
        0x5B | 0x5C => Some(3),
        _ => None,
    }
}

/// Async modifier state read at a fresh key press, used only
/// to reconcile a tracked mask whose release event never
/// arrived. Alt, Shift and Win are never injected by us, so
/// their async state is trustworthy. Ctrl async is poisoned
/// by our synthetic Ctrl+C release, which reports Ctrl up
/// while Leonardo still physically holds it, so Ctrl also
/// needs the age gate below.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModifierAsync {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

/// A physically held modifier repeats its keydown event, so
/// the last-down age stays small during a real hold, pin
/// hold included. Past this age with async up, the tracked
/// Ctrl bit is a phantom from a missed release, not a hold.
pub const STALE_CTRL_AGE_MS: u64 = 2_500;

/// Clear tracked modifier families whose release was missed.
/// Leonardo 2026-12-28 log, v0.4.165: Ctrl+D pinned the
/// overlay, click outside closed it, then plain D in Muse
/// matched Ctrl+D four times with modifier_mask=0x4, left
/// Ctrl still tracked, and F5 after Esc did nothing. The
/// release event never reached the mask, so the phantom
/// survived every overlay close. Reconciling at the next
/// fresh key press, before matching, makes plain D plain
/// and plain F5 fire again without any polling. Returns
/// the new mask and the bits cleared, for the hook log.
pub fn reconcile_stale_modifiers(
    mask: u32,
    async_state: ModifierAsync,
    ages_ms: [u64; 4],
) -> (u32, u32) {
    let mut cleared = 0;
    let (ctrl, alt, shift) = modifier_mask_state(mask);
    if ctrl && !async_state.ctrl && ages_ms[0] > STALE_CTRL_AGE_MS {
        cleared |= modifier_family_bits(0x11);
    }
    if alt && !async_state.alt {
        cleared |= modifier_family_bits(0x12);
    }
    if shift && !async_state.shift {
        cleared |= modifier_family_bits(0x10);
    }
    if win_key_held(mask) && !async_state.win {
        cleared |= modifier_family_bits(0x5B);
    }
    (mask & !cleared, cleared)
}

pub fn update_modifier_mask(mask: u32, vk: u32, down: bool) -> u32 {
    let bits = modifier_bits(vk);
    if down {
        mask | bits
    } else if matches!(vk, 0x10 | 0x11 | 0x12) {
        // A generic release cannot say which side went up, and
        // focus changes around the pin click can deliver the
        // release in generic form after a specific press.
        // Clearing the whole family is the safe direction: a
        // phantom modifier turns movement D into Ctrl+D, while
        // the async fallback still rescues the rare case of the
        // other side genuinely still held.
        mask & !modifier_family_bits(vk)
    } else {
        // A specific release also clears the generic bit of its
        // family, so generic down plus specific up cannot stick.
        mask & !(bits | modifier_family_bits(vk) & (0b111 << 6))
    }
}

/// (ctrl, alt, shift) from a physical modifier mask.
pub fn win_key_held(mask: u32) -> bool {
    mask & ((1 << 9) | (1 << 10)) != 0
}

/// Win+Shift+arrow sequence from physical hook events. The
/// Win key must be tracked like every other modifier: reading
/// only GetAsyncKeyState inside the low level hook missed the
/// combo on Leonardo's PC, so Settings never moved monitors.
pub fn win_shift_arrow_direction(mask: u32, vk: u32) -> Option<i32> {
    if !win_key_held(mask) || !modifier_mask_state(mask).2 {
        return None;
    }
    match vk { 0x25 => Some(-1), 0x27 => Some(1), _ => None }
}

pub fn modifier_mask_state(mask: u32) -> (bool, bool, bool) {
    (mask & (0b001100 | (1 << 7)) != 0,
     mask & (0b110000 | (1 << 8)) != 0,
     mask & (0b000011 | (1 << 6)) != 0)
}

/// Slot for the named hotkey keys in the hook repeat table:
/// letters, Space and F1 to F12, the same set vk_key_name knows.
pub fn hotkey_key_slot(vk: u32) -> Option<usize> {
    match vk {
        0x41..=0x5A => Some((vk - 0x41) as usize),
        0x20 => Some(26),
        0x70..=0x7B => Some(27 + (vk - 0x70) as usize),
        _ => None,
    }
}

pub const HOTKEY_KEY_SLOTS: usize = 39;

/// One bit per action kind, for the per key fired table below.
pub fn action_bit(action: &Action) -> u32 {
    match action {
        Action::PriceCheck => 1 << 0,
        Action::PinToggle => 1 << 1,
        Action::Wiki => 1 << 2,
        Action::Expedition => 1 << 3,
        Action::Menu => 1 << 4,
        Action::ChatCommand(_) => 1 << 5,
        Action::RitualMark => 1 << 6,
        Action::RitualMarksToggle => 1 << 7,
    }
}

/// Whether a keydown may fire its matched action. A fresh press
/// always may. An auto repeat may only when this same physical
/// key hold already fired another action and the modifier combo
/// changed into an action that has not fired yet: holding
/// Ctrl+D and then adding Alt turns the D repeat into
/// Ctrl+Alt+D and must pin. A movement key already held before
/// the modifier arrived fired nothing, so its repeat must never
/// become a hotkey: W held for movement plus Alt for loot is
/// not Alt+W wiki, and E held plus Alt is not Expedition.
/// Plain repeats and dropping back to an earlier combo also
/// never fire twice. The fired mask clears on key release, so
/// a real re-press fires again.
pub fn repeat_may_fire(repeat: bool, fired_mask: u32, action: &Action) -> bool {
    !repeat || (fired_mask != 0 && fired_mask & action_bit(action) == 0)
}

/// Alt+W is the wiki page for the item in the open overlay,
/// never a global browser shortcut. W is movement and Alt is
/// loot highlight, so Alt+W during normal play must pass to
/// the game instead of opening a generic wiki page when no
/// item overlay is open. Leonardo 2026-12-28 log: left Alt
/// down, W matched Wiki with no item, generic page opened.
pub fn wiki_may_open(overlay_open: bool) -> bool {
    overlay_open
}

/// Live hotkey diagnostics shown in Settings so a failure can be
/// screenshotted instead of guessed: hook installed or not, last
/// press seen, what the foreground gate decided.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HotkeyStatus {
    pub hook_active: bool,
    pub hook_error: String,
    pub last_event_unix: i64,
    pub last_action: String,
    pub last_foreground: String,
    pub last_decision: String,
}
impl HotkeyStatus {
    pub fn record(&mut self, now_unix: i64, action: &str,
                  foreground: &str, decision: &str) {
        self.last_event_unix = now_unix;
        self.last_action = action.chars().take(128).collect();
        self.last_foreground = foreground.chars().take(256).collect();
        self.last_decision = decision.chars().take(256).collect();
    }
}


/// Which app owns the foreground window when a global hotkey fires.
/// Leonardo rule 2026-12-24: hotkeys are only heard inside Path of
/// Exile 2, never while the user is in another app with Vaal Value
/// sitting in the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreground { Poe2, OwnApp, Other }

/// PoE2 client executables, standalone and Steam. /tmp/ee2 was not
/// present on this machine to cross-check, so these are the known
/// client names; the title check below separates PoE2 from PoE1,
/// which ships under the same executable names.
pub const POE2_EXECUTABLES: [&str; 4] = [
    "pathofexile.exe",
    "pathofexilesteam.exe",
    "pathofexile_x64.exe",
    "pathofexile_x64steam.exe",
];

/// Pure foreground classification, unit tested without Windows.
/// `process_name` may be a bare exe name or a full path. A browser
/// tab titled "Path of Exile 2" must never pass: the title only
/// counts when the process name is unknown, and a known non-PoE
/// process is always Other. A PoE executable whose title says
/// "Path of Exile" without the 2 is the PoE1 client, also Other.
pub fn classify_foreground(process_name: Option<&str>, title: Option<&str>,
                           pid: Option<u32>, own_pid: u32) -> Foreground {
    if pid == Some(own_pid) { return Foreground::OwnApp; }
    let exe = process_name
        .map(|n| n.rsplit(['\\', '/']).next().unwrap_or(n).trim().to_lowercase())
        .filter(|n| !n.is_empty());
    let title = title.map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
    match exe.as_deref() {
        Some(name) if POE2_EXECUTABLES.contains(&name) => {
            match title.as_deref() {
                // Loading screens can have no title yet; exe is enough.
                None => Foreground::Poe2,
                Some(t) if t.contains("path of exile 2") => Foreground::Poe2,
                Some(t) if t.contains("path of exile") => Foreground::Other, // PoE1
                Some(_) => Foreground::Poe2,
            }
        }
        Some("vaal value.exe") | Some("vaal value") | Some("Vaal Value.exe") | Some("vaal-value") => Foreground::OwnApp,
        Some(_) => Foreground::Other,
        None => match title.as_deref() {
            Some(t) if t.contains("path of exile 2") => Foreground::Poe2,
            _ => Foreground::Other,
        },
    }
}

/// Gate per action. Price check, wiki, ritual marks and chat
/// commands act on the game (clipboard copy, chat paste), so
/// they are PoE2 only, chat commands strictly so. Pin and menu
/// (Shift+Space settings) also work while Vaal Value itself is
/// foreground, so the user is never trapped in the overlay;
/// from any other app they are ignored too,
/// settings stay reachable from the tray. Esc is a local egui key,
/// only received while our window has focus, never global.
pub fn is_allowed_foreground(action: &Action, process_name: Option<&str>,
                             title: Option<&str>, pid: Option<u32>,
                             own_pid: u32) -> bool {
    is_allowed_foreground_overlay(action, process_name, title, pid,
        own_pid, false)
}

/// Same gate, plus the price check overlay itself being open.
/// Clicking overlay controls (checkbox, Search hover area, Min
/// box) activates our window, so Vaal Value becomes the
/// foreground app while the item panel is up. Leonardo then
/// hovers another item in game and presses Ctrl+D to switch
/// items without closing first: his 2026-12-27 log shows that
/// press ignored four times with foreground=Vaal Value.exe,
/// and only working after a click outside closed the overlay
/// and gave the game foreground back. With the overlay open
/// (never Settings, where Ctrl+D must stay a text key), price
/// check, expedition and wiki therefore also fire from our own
/// foreground; the app hands foreground back to PoE2 before
/// the clipboard copy so the synthetic Ctrl+C reaches the
/// hovered item. Chat commands stay PoE2 only.
pub fn is_allowed_foreground_overlay(action: &Action,
                             process_name: Option<&str>,
                             title: Option<&str>, pid: Option<u32>,
                             own_pid: u32, overlay_open: bool) -> bool {
    is_allowed_foreground_class(action,
        classify_foreground(process_name, title, pid, own_pid),
        overlay_open)
}

/// Same gate from a precomputed foreground class: the hook
/// callback caches the PoE2 pid and classifies without
/// process or title strings on the hot path.
pub fn is_allowed_foreground_class(action: &Action,
                                   class: Foreground,
                                   overlay_open: bool) -> bool {
    match class {
        Foreground::Poe2 => true,
        Foreground::OwnApp => matches!(action,
            Action::PinToggle | Action::Menu)
            || (overlay_open && matches!(action,
                Action::PriceCheck | Action::Expedition | Action::Wiki)),
        Foreground::Other => false,
    }
}

/// Wiki page for an item name/base.
pub fn wiki_url(item_name: &str) -> String {
    let slug = item_name.trim().replace(' ', "_");
    format!("https://www.poe2wiki.net/wiki/{slug}")
}

/// Craft of Exile in PoE2 mode, verified live 2026-12-25:
/// craftofexile.com/?game=poe2 opens Path of Exile 2,
/// Conquerors of Wraeclast, patch 1.0 data. Without ?game=poe2
/// it can land on PoE1.
pub const CRAFT_OF_EXILE_URL: &str = "https://www.craftofexile.com/?game=poe2";

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn craft_of_exile_opens_poe2_site() {
        assert_eq!(CRAFT_OF_EXILE_URL, "https://www.craftofexile.com/?game=poe2");
    }

    #[test] fn defaults_are_distinct_actions() {
        let s = Settings::default();
        assert_eq!(action_for(&s, &parse_binding("Ctrl+D").unwrap()), Some(Action::PriceCheck));
        assert_eq!(action_for(&s, &parse_binding("Ctrl+Alt+D").unwrap()), Some(Action::PinToggle));
        assert_eq!(action_for(&s, &parse_binding("Alt+W").unwrap()), Some(Action::Wiki));
        assert_eq!(action_for(&s, &parse_binding("Alt+E").unwrap()), Some(Action::Expedition));
        assert_eq!(action_for(&s, &parse_binding("Ctrl+E").unwrap()), Some(Action::RitualMark));
        assert_eq!(action_for(&s, &parse_binding("Ctrl+Shift+E").unwrap()), Some(Action::RitualMarksToggle));
        assert_eq!(action_for(&s, &parse_binding("Shift+Space").unwrap()), Some(Action::Menu));
        assert_eq!(action_for(&s, &parse_binding("Ctrl+W").unwrap()), None);
    }

    #[test] fn capture_binding_rules_and_conflicts() {
        assert_eq!(binding_from_parts(true, false, false, "Q")
            .unwrap().label(), "Ctrl+Q");
        assert_eq!(binding_from_parts(false, false, false, "F6")
            .unwrap().label(), "F6");
        assert_eq!(binding_from_parts(false, false, false, "Q"), None);
        assert_eq!(binding_from_parts(false, false, false, "Space"), None);
        assert_eq!(binding_from_parts(true, false, false, "Enter"), None);
        let s = Settings::default();
        assert_eq!(binding_conflict(&s, &Action::Wiki,
            &parse_binding("Ctrl+D").unwrap()), Some(Action::PriceCheck));
        assert_eq!(binding_conflict(&s, &Action::PriceCheck,
            &parse_binding("Ctrl+D").unwrap()), None);
        assert_eq!(binding_conflict(&s, &Action::Wiki,
            &parse_binding("F5").unwrap()),
            Some(Action::ChatCommand("/hideout".into())));
        // Capture can never steal the ritual bindings either.
        assert_eq!(binding_conflict(&s, &Action::Wiki,
            &parse_binding("Ctrl+E").unwrap()),
            Some(Action::RitualMark));
        assert_eq!(binding_conflict(&s, &Action::RitualMark,
            &parse_binding("Ctrl+Shift+E").unwrap()),
            Some(Action::RitualMarksToggle));
        assert_eq!(binding_conflict(&s, &Action::RitualMark,
            &parse_binding("Ctrl+E").unwrap()), None);
    }

    #[test] fn chat_command_binding_from_settings() {
        let mut s = Settings::default();
        s.chat_commands = vec![("F5".into(), "/hideout".into()), ("F6".into(), "  ".into())];
        assert_eq!(action_for(&s, &parse_binding("F5").unwrap()),
                   Some(Action::ChatCommand("/hideout".into())));
        // Empty chat text never registers a dead hotkey.
        assert_eq!(action_for(&s, &parse_binding("F6").unwrap()), None);
        // Persisted round trip keeps the command.
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.chat_commands.len(), 2);
    }

    #[test] fn exact_modifier_match_only() {
        let s = Settings::default();
        let b = all_bindings(&s);
        assert_eq!(match_pressed(&b, true, false, false, "D"), Some(Action::PriceCheck));
        assert_eq!(match_pressed(&b, true, true, false, "D"), Some(Action::PinToggle));
        assert_eq!(match_pressed(&b, false, false, false, "D"), None); // movement key
        assert_eq!(match_pressed(&b, false, true, false, "W"), Some(Action::Wiki));
        assert_eq!(match_pressed(&b, false, true, false, "E"), Some(Action::Expedition));
        assert_eq!(match_pressed(&b, true, false, false, "E"), Some(Action::RitualMark));
        assert_eq!(match_pressed(&b, true, false, true, "E"), Some(Action::RitualMarksToggle));
        assert_eq!(match_pressed(&b, false, false, false, "E"), None); // movement key
        assert_eq!(match_pressed(&b, false, false, true, "Space"), Some(Action::Menu));
        // Plain Space is the dodge roll: never ours, with or
        // without Ctrl/Alt. Only Shift+Space opens the menu.
        assert_eq!(match_pressed(&b, false, false, false, "Space"), None);
        assert_eq!(match_pressed(&b, true, false, false, "Space"), None);
        assert_eq!(match_pressed(&b, false, true, false, "Space"), None);
        assert_eq!(match_pressed(&b, true, false, true, "D"), None);
    }

    #[test] fn physical_modifier_mask_survives_synthetic_ctrl_release() {
        // Leonardo 2026-12-26 log: Ctrl+D, synthetic Ctrl+C copy,
        // then Ctrl+Alt+D read ctrl=false alt=true from
        // GetAsyncKeyState and never pinned. The physical mask
        // only changes on real hook key events, injected copy
        // keys never reach it.
        let mut mask = 0;
        mask = update_modifier_mask(mask, 0xA2, true); // left Ctrl down
        assert_eq!(modifier_mask_state(mask), (true, false, false));
        mask = update_modifier_mask(mask, 0xA4, true); // left Alt down
        assert_eq!(modifier_mask_state(mask), (true, true, false));
        // The pin binding matches from the mask alone.
        let b = all_bindings(&Settings::default());
        let (ctrl, alt, shift) = modifier_mask_state(mask);
        assert_eq!(match_pressed(&b, ctrl, alt, shift, "D"),
                   Some(Action::PinToggle));
        // Releasing Alt keeps Ctrl; releasing one of two Ctrl
        // sides keeps Ctrl until both are up.
        mask = update_modifier_mask(mask, 0xA4, false);
        mask = update_modifier_mask(mask, 0xA3, true);
        mask = update_modifier_mask(mask, 0xA2, false);
        assert_eq!(modifier_mask_state(mask), (true, false, false));
        mask = update_modifier_mask(mask, 0xA3, false);
        assert_eq!(modifier_mask_state(mask), (false, false, false));
        // Shift sides and generic codes.
        mask = update_modifier_mask(mask, 0xA1, true);
        assert_eq!(modifier_mask_state(mask), (false, false, true));
        mask = update_modifier_mask(mask, 0x10, false);
        assert_eq!(mask, 0);
        assert_eq!(modifier_bits(0x44), 0); // D is not a modifier
    }

    #[test] fn generic_modifier_release_never_sticks() {
        // Leonardo 2026-12-27: Ctrl held 2s pinned the overlay,
        // click outside closed it, then plain D opened the
        // overlay and plain F5 did nothing. A generic Ctrl down
        // used to set both side bits and the specific left Ctrl
        // release cleared only one, leaving phantom Ctrl held.
        let b = all_bindings(&Settings {
            chat_commands: vec![("F5".into(), "/hideout".into())],
            ..Settings::default()
        });
        for (down_vk, up_vk) in [(0x11, 0xA2), (0x11, 0xA3),
                                  (0xA2, 0x11), (0xA3, 0x11),
                                  (0x12, 0xA4), (0xA5, 0x12),
                                  (0x10, 0xA0), (0xA1, 0x10)] {
            let mut mask = update_modifier_mask(0, down_vk, true);
            assert_ne!(modifier_mask_state(mask), (false, false, false),
                "down {down_vk:#x}");
            mask = update_modifier_mask(mask, up_vk, false);
            assert_eq!(mask, 0, "down {down_vk:#x} up {up_vk:#x}");
            let (ctrl, alt, shift) = modifier_mask_state(mask);
            assert_eq!(match_pressed(&b, ctrl, alt, shift, "D"), None);
            assert_eq!(match_pressed(&b, ctrl, alt, shift, "F5"),
                Some(Action::ChatCommand("/hideout".into())));
        }
        // Pin sequence with scan normalization: left Ctrl down
        // generic form, D price checks, Alt joins for the pin,
        // click outside, left Ctrl release specific form, then
        // movement D and F5 are plain again.
        let mut mask = 0;
        mask = update_modifier_mask(mask,
            normalize_modifier_vk(0x11, 0x1D, 0), true);
        let (ctrl, alt, shift) = modifier_mask_state(mask);
        assert_eq!(match_pressed(&b, ctrl, alt, shift, "D"),
            Some(Action::PriceCheck));
        mask = update_modifier_mask(mask,
            normalize_modifier_vk(0x12, 0x38, 0), true);
        let (ctrl, alt, shift) = modifier_mask_state(mask);
        assert_eq!(match_pressed(&b, ctrl, alt, shift, "D"),
            Some(Action::PinToggle));
        mask = update_modifier_mask(mask, 0xA4, false);
        mask = update_modifier_mask(mask, 0xA2, false);
        assert_eq!(mask, 0);
        // Right side normalization via the extended flag.
        assert_eq!(normalize_modifier_vk(0x11, 0x1D, 0x01), 0xA3);
        assert_eq!(normalize_modifier_vk(0x12, 0x38, 0x01), 0xA5);
        assert_eq!(normalize_modifier_vk(0x10, 0x36, 0), 0xA1);
        assert_eq!(normalize_modifier_vk(0xA2, 0x1D, 0), 0xA2);
    }

    #[test] fn stale_modifier_reconciles_before_matching() {
        // Leonardo 2026-12-28, v0.4.165 log: Ctrl+D pinned,
        // click outside closed, plain D in Muse matched
        // Ctrl+D four times, mask 0x4, left Ctrl phantom.
        // The release never reached the mask. At the next
        // fresh press, async up plus an old last-down age
        // clears the phantom before matching, so D is
        // movement again and F5 fires.
        let b = all_bindings(&Settings {
            chat_commands: vec![("F5".into(), "/hideout".into())],
            ..Settings::default()
        });
        let phantom = update_modifier_mask(0, 0xA2, true);
        assert_eq!(phantom, 0x4);
        let (mask, cleared) = reconcile_stale_modifiers(
            phantom, ModifierAsync::default(),
            [8_000, u64::MAX, u64::MAX, u64::MAX]);
        assert_eq!(mask, 0);
        assert_ne!(cleared, 0);
        let (ctrl, alt, shift) = modifier_mask_state(mask);
        assert_eq!(match_pressed(&b, ctrl, alt, shift, "D"), None);
        assert_eq!(match_pressed(&b, ctrl, alt, shift, "F5"),
            Some(Action::ChatCommand("/hideout".into())));
        // A real Ctrl hold repeats its keydown, age stays
        // small, and async up is our synthetic copy release
        // lying. The pin hold and Ctrl+Alt+D keep Ctrl.
        let (mask, cleared) = reconcile_stale_modifiers(
            phantom, ModifierAsync::default(),
            [120, u64::MAX, u64::MAX, u64::MAX]);
        assert_eq!((mask, cleared), (phantom, 0));
        // Async Ctrl down always keeps the bit, any age.
        let (mask, cleared) = reconcile_stale_modifiers(
            phantom,
            ModifierAsync { ctrl: true, ..Default::default() },
            [60_000, u64::MAX, u64::MAX, u64::MAX]);
        assert_eq!((mask, cleared), (phantom, 0));
        // Alt, Shift and Win are never injected by us:
        // async up clears a phantom at once, no age gate.
        // Alt+Tab and Win+Shift releases the system eats
        // cannot stick into the next D, Space or arrow.
        for vk in [0xA4, 0xA0, 0x5B] {
            let stuck = update_modifier_mask(0, vk, true);
            let (mask, cleared) = reconcile_stale_modifiers(
                stuck, ModifierAsync::default(), [0; 4]);
            assert_eq!(mask, 0, "vk {vk:#x}");
            assert_ne!(cleared, 0, "vk {vk:#x}");
        }
        // Held Alt, Shift or Win, async down, stays tracked
        // for Alt+E, Shift+Space and Win+Shift+arrow.
        let held = update_modifier_mask(
            update_modifier_mask(
                update_modifier_mask(0, 0xA4, true), 0xA0, true),
            0x5B, true);
        let (mask, cleared) = reconcile_stale_modifiers(
            held,
            ModifierAsync { ctrl: false, alt: true,
                            shift: true, win: true },
            [u64::MAX; 4]);
        assert_eq!((mask, cleared), (held, 0));
        assert_eq!(win_shift_arrow_direction(mask, 0x27), Some(1));
        assert_eq!(modifier_family_index(0xA2), Some(0));
        assert_eq!(modifier_family_index(0xA5), Some(1));
        assert_eq!(modifier_family_index(0x10), Some(2));
        assert_eq!(modifier_family_index(0x5C), Some(3));
        assert_eq!(modifier_family_index(0x44), None);
    }

    #[test] fn win_shift_arrow_sequence_tracked_physically() {
        for win in [0x5B, 0x5C] {
            for shift in [0xA0, 0xA1, 0x10] {
                let mut mask = update_modifier_mask(0, win, true);
                assert_eq!(win_shift_arrow_direction(mask, 0x27), None);
                mask = update_modifier_mask(mask, shift, true);
                assert_eq!(win_shift_arrow_direction(mask, 0x25), Some(-1));
                assert_eq!(win_shift_arrow_direction(mask, 0x27), Some(1));
                mask = update_modifier_mask(mask, shift, false);
                assert_eq!(win_shift_arrow_direction(mask, 0x27), None);
                mask = update_modifier_mask(mask, win, false);
                assert_eq!(mask, 0);
            }
        }
        // Shift first, then Win, same result.
        let mut mask = update_modifier_mask(0, 0xA0, true);
        mask = update_modifier_mask(mask, 0x5B, true);
        assert_eq!(win_shift_arrow_direction(mask, 0x27), Some(1));
    }

    #[test] fn repeat_fires_only_on_new_combo_during_same_hold() {
        // Hold Ctrl+D, add Alt while D stays down: the D auto
        // repeat is Ctrl+Alt+D and must pin once. Dropping Alt
        // back to Ctrl+D must not price check again, and plain
        // repeats never refire. Key release clears the mask in
        // the hook, so the next real press fires.
        let mut fired = 0;
        assert!(repeat_may_fire(false, fired, &Action::PriceCheck));
        fired |= action_bit(&Action::PriceCheck);
        assert!(!repeat_may_fire(true, fired, &Action::PriceCheck));
        assert!(repeat_may_fire(true, fired, &Action::PinToggle));
        fired |= action_bit(&Action::PinToggle);
        assert!(!repeat_may_fire(true, fired, &Action::PinToggle));
        assert!(!repeat_may_fire(true, fired, &Action::PriceCheck));
        assert!(repeat_may_fire(false, fired, &Action::PriceCheck));
        // Movement key held before the modifier: nothing fired
        // in this hold, so the repeat is never a hotkey. W plus
        // Alt loot is not wiki, E plus Alt is not Expedition,
        // D plus Ctrl is not price check, Space plus Shift is
        // not menu.
        for action in [Action::Wiki, Action::Expedition,
                       Action::PriceCheck, Action::Menu,
                       Action::RitualMark,
                       Action::RitualMarksToggle] {
            assert!(!repeat_may_fire(true, 0, &action));
            assert!(repeat_may_fire(false, 0, &action));
        }
        assert!(!wiki_may_open(false));
        assert!(wiki_may_open(true));
        assert_eq!(hotkey_key_slot(0x44), Some(3)); // D
        assert_eq!(hotkey_key_slot(0x20), Some(26)); // Space
        assert_eq!(hotkey_key_slot(0x74), Some(31)); // F5
        assert_eq!(hotkey_key_slot(0x1B), None); // Esc
        assert!(hotkey_key_slot(0x7B).unwrap() < HOTKEY_KEY_SLOTS);
    }

    #[test] fn status_records_last_press() {
        let mut st = HotkeyStatus::default();
        assert!(!st.hook_active);
        st.hook_active = true;
        st.record(123, "PriceCheck", "PathOfExile_x64Steam.exe", "allowed, overlay shown");
        assert_eq!(st.last_event_unix, 123);
        assert_eq!(st.last_action, "PriceCheck");
    }

    #[test] fn parse_and_label() {
        assert_eq!(parse_binding("ctrl+alt+d").unwrap().label(), "Ctrl+Alt+D");
        assert_eq!(parse_binding("Shift+Space").unwrap().key, "Space");
        assert!(parse_binding("Ctrl+").is_none());
        assert!(parse_binding("").is_none());
    }

    #[test] fn foreground_gate_poe2_only() {
        let own = 4242;
        // Steam and standalone PoE2 clients pass every action.
        for exe in ["PathOfExileSteam.exe", "PathOfExile_x64Steam.exe",
                    "PathOfExile.exe", "PathOfExile_x64.exe",
                    r"C:\Games\Path of Exile 2\PathOfExile_x64Steam.exe"] {
            assert!(is_allowed_foreground(&Action::PriceCheck, Some(exe),
                Some("Path of Exile 2"), Some(100), own), "{exe}");
            assert!(is_allowed_foreground(&Action::ChatCommand("/hideout".into()),
                Some(exe), Some("Path of Exile 2"), Some(100), own), "{exe}");
        }
        // PoE1 client shares exe names; its title gives it away.
        assert!(!is_allowed_foreground(&Action::PriceCheck,
            Some("PathOfExile_x64Steam.exe"), Some("Path of Exile"), Some(100), own));
        // Other apps ignored completely, even with a PoE2 tab title.
        for (exe, title) in [("chrome.exe", "Path of Exile 2 trade"),
                             ("Discord.exe", "Discord"),
                             ("explorer.exe", ""),
                             ("Code.exe", "main.rs")] {
            for action in [Action::PriceCheck, Action::PinToggle, Action::Wiki,
                           Action::Expedition, Action::Menu,
                           Action::RitualMark,
                           Action::RitualMarksToggle,
                           Action::ChatCommand("/hideout".into())] {
                assert!(!is_allowed_foreground(&action, Some(exe),
                    Some(title), Some(200), own), "{exe} {action:?}");
            }
        }
        // Desktop / unknown foreground ignored.
        assert!(!is_allowed_foreground(&Action::PriceCheck, None, None, None, own));
        // Own overlay/settings foreground: pin and menu work so the
        // user is not trapped; price check, wiki and chat stay PoE2 only.
        assert!(is_allowed_foreground(&Action::PinToggle,
            Some("Vaal Value.exe"), Some("Vaal Value"), Some(own), own));
        assert!(is_allowed_foreground(&Action::Menu,
            Some("Vaal Value.exe"), Some("Vaal Value"), Some(own), own));
        assert!(!is_allowed_foreground(&Action::PriceCheck,
            Some("Vaal Value.exe"), Some("Vaal Value"), Some(own), own));
        // Expedition screenshots the game: PoE2 foreground only.
        assert!(!is_allowed_foreground(&Action::Expedition,
            Some("Vaal Value.exe"), Some("Vaal Value"), Some(own), own));
        assert!(is_allowed_foreground(&Action::Expedition,
            Some("PathOfExile_x64Steam.exe"), Some("Path of Exile 2"),
            Some(100), own));
        assert!(!is_allowed_foreground(&Action::ChatCommand("/hideout".into()),
            Some("Vaal Value.exe"), Some("Vaal Value"), Some(own), own));
        // Ritual marks copy the hovered game item and toggle a
        // layer over the game: PoE2 foreground only, even with
        // the price overlay open on our own foreground.
        for action in [Action::RitualMark,
                       Action::RitualMarksToggle] {
            assert!(is_allowed_foreground(&action,
                Some("PathOfExile_x64Steam.exe"),
                Some("Path of Exile 2"), Some(100), own));
            assert!(!is_allowed_foreground(&action,
                Some("Vaal Value.exe"), Some("Vaal Value"),
                Some(own), own));
            assert!(!is_allowed_foreground_overlay(&action,
                Some("Vaal Value.exe"), Some("Vaal Value"),
                Some(own), own, true));
        }
        // Process query failed but exact game title present: allowed.
        assert!(is_allowed_foreground(&Action::PriceCheck, None,
            Some("Path of Exile 2"), Some(100), own));
        // Overlay open and focused after clicking its controls:
        // Ctrl+D switches to the newly hovered item without
        // closing first (Leonardo 2026-12-27, log ignored x4).
        for action in [Action::PriceCheck, Action::Expedition,
                       Action::Wiki] {
            assert!(is_allowed_foreground_overlay(&action,
                Some("Vaal Value.exe"), Some("Vaal Value"),
                Some(own), own, true), "{action:?}");
            // Settings open (overlay_open false) stays strict.
            assert!(!is_allowed_foreground_overlay(&action,
                Some("Vaal Value.exe"), Some("Vaal Value"),
                Some(own), own, false), "{action:?}");
        }
        // Chat commands never fire from our own foreground.
        assert!(!is_allowed_foreground_overlay(
            &Action::ChatCommand("/hideout".into()),
            Some("Vaal Value.exe"), Some("Vaal Value"),
            Some(own), own, true));
        // Overlay open never rescues another app's foreground.
        assert!(!is_allowed_foreground_overlay(&Action::PriceCheck,
            Some("chrome.exe"), Some("Path of Exile 2 trade"),
            Some(200), own, true));
    }
}
