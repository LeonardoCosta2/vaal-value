//! Hotkey bindings and actions. Defaults match Exiled Exchange 2:
//! Ctrl+D price check, Ctrl+Alt+D pin, Alt+W wiki, Alt+E
//! Expedition pillar scan, Shift+Space menu.
//! Chat commands bind a key to a chat text that is sent only on that key.
use crate::settings::Settings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    PriceCheck,
    PinToggle,
    Wiki,
    Expedition,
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
    if b.key.is_empty() { None } else { Some(b) }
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
        if let Some(b) = parse_binding(s) { out.push((b, a)); }
    };
    push(&settings.hotkey_price_check, Action::PriceCheck);
    push(&settings.hotkey_pin, Action::PinToggle);
    push(&settings.hotkey_wiki, Action::Wiki);
    push(&settings.hotkey_expedition, Action::Expedition);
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

/// Gate per action. Price check, wiki and chat commands act on the
/// game (clipboard copy, chat paste), so they are PoE2 only, chat
/// commands strictly so. Pin and menu (Shift+Space settings) also
/// work while Vaal Value itself is foreground, so the user is never
/// trapped in the overlay; from any other app they are ignored too,
/// settings stay reachable from the tray. Esc is a local egui key,
/// only received while our window has focus, never global.
pub fn is_allowed_foreground(action: &Action, process_name: Option<&str>,
                             title: Option<&str>, pid: Option<u32>,
                             own_pid: u32) -> bool {
    match classify_foreground(process_name, title, pid, own_pid) {
        Foreground::Poe2 => true,
        Foreground::OwnApp => matches!(action, Action::PinToggle | Action::Menu),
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
        assert_eq!(action_for(&s, &parse_binding("Shift+Space").unwrap()), Some(Action::Menu));
        assert_eq!(action_for(&s, &parse_binding("Ctrl+W").unwrap()), None);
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
        assert_eq!(match_pressed(&b, false, false, false, "E"), None); // movement key
        assert_eq!(match_pressed(&b, false, false, true, "Space"), Some(Action::Menu));
        // Plain Space is the dodge roll: never ours, with or
        // without Ctrl/Alt. Only Shift+Space opens the menu.
        assert_eq!(match_pressed(&b, false, false, false, "Space"), None);
        assert_eq!(match_pressed(&b, true, false, false, "Space"), None);
        assert_eq!(match_pressed(&b, false, true, false, "Space"), None);
        assert_eq!(match_pressed(&b, true, false, true, "D"), None);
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
        // Process query failed but exact game title present: allowed.
        assert!(is_allowed_foreground(&Action::PriceCheck, None,
            Some("Path of Exile 2"), Some(100), own));
    }
}
