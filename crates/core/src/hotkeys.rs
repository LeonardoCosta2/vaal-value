//! Hotkey bindings and actions. Defaults match Exiled Exchange 2:
//! Ctrl+D price check, Ctrl+Alt+D pin, Alt+W wiki, Shift+Space menu.
//! Chat commands bind a key to a chat text that is sent only on that key.
use crate::settings::Settings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    PriceCheck,
    PinToggle,
    Wiki,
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
    push(&settings.hotkey_menu, Action::Menu);
    for (key, text) in &settings.chat_commands {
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

/// Wiki page for an item name/base.
pub fn wiki_url(item_name: &str) -> String {
    let slug = item_name.trim().replace(' ', "_");
    format!("https://www.poe2wiki.net/wiki/{slug}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn defaults_are_distinct_actions() {
        let s = Settings::default();
        assert_eq!(action_for(&s, &parse_binding("Ctrl+D").unwrap()), Some(Action::PriceCheck));
        assert_eq!(action_for(&s, &parse_binding("Ctrl+Alt+D").unwrap()), Some(Action::PinToggle));
        assert_eq!(action_for(&s, &parse_binding("Alt+W").unwrap()), Some(Action::Wiki));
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

    #[test] fn parse_and_label() {
        assert_eq!(parse_binding("ctrl+alt+d").unwrap().label(), "Ctrl+Alt+D");
        assert_eq!(parse_binding("Shift+Space").unwrap().key, "Space");
        assert!(parse_binding("Ctrl+").is_none());
        assert!(parse_binding("").is_none());
    }
}
