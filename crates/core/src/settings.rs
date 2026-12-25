use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(default)] pub settings_version: u32,
    pub language: String,          // only "en" ships until parser samples pass in another language
    pub league: String,
    pub font_size: f32,
    pub overlay_opacity: f32,
    pub close_on_game_focus: bool,
    pub start_with_windows: bool,  // OFF by default, Leonardo 2026-12-24
    pub hotkey_price_check: String,
    pub hotkey_pin: String,
    pub hotkey_wiki: String,
    /// Expedition Verisium pillar scan (Alt+E, Leonardo).
    /// Missing in old settings files: container default fills it.
    pub hotkey_expedition: String,
    pub hotkey_menu: String,
    pub chat_commands: Vec<(String, String)>,
    pub github_repo: String,       // "owner/repo", filled when Leonardo creates it
    pub check_updates_on_open: bool,
    pub instant_buyout_only: bool,
    pub divine_rate_exalted: f64,
    pub divine_rate_updated_unix: i64,
    #[serde(default)] pub chaos_per_divine: f64,
    /// League list cached from the live trade data call, with fallback.
    #[serde(default)] pub leagues_cache: Vec<String>,
    #[serde(default)] pub leagues_updated_unix: i64,
    /// Logged-in PoE account name only (never the cookie itself).
    #[serde(default)] pub poe_account: String,
    /// False until Welcome/settings finished once: a fresh install
    /// lands on settings, never on an empty overlay.
    #[serde(default)] pub first_run_done: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self { settings_version: 4, language: "en".into(), league: "Conquerors of Wraeclast".into(),
            font_size: 13.0, overlay_opacity: 0.97, close_on_game_focus: true,
            start_with_windows: false,
            hotkey_price_check: "Ctrl+D".into(), hotkey_pin: "Ctrl+Alt+D".into(),
            hotkey_wiki: "Alt+W".into(), hotkey_expedition: "Alt+E".into(), hotkey_menu: "Shift+Space".into(),
            chat_commands: vec![("F5".into(), "/hideout".into())], github_repo: String::new(),
            check_updates_on_open: true, instant_buyout_only: false,
            divine_rate_exalted: 0.0, divine_rate_updated_unix: 0, chaos_per_divine: 0.0,
            leagues_cache: vec![], leagues_updated_unix: 0, poe_account: String::new(), first_run_done: false }
    }
}
impl Settings {
    pub fn path() -> PathBuf {
        let base = std::env::var("APPDATA").map(PathBuf::from)
            .unwrap_or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")).unwrap_or_else(|_| PathBuf::from(".")));
        base.join("VaalValue").join("settings.json")
    }
    pub fn load() -> Self {
        // League and every pref must survive close/update: if the
        // main file is ever torn, fall back to the last good backup
        // instead of defaults (which reset league + first run).
        let read = |p: PathBuf| std::fs::read_to_string(p).ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok());
        let mut s: Self = read(Self::path())
            .or_else(|| read(Self::path().with_extension("json.bak")))
            .unwrap_or_default();
        let version = s.settings_version;
        if version < 3 {
            // v0.1.30: asking market is the real market, old
            // instant-only default priced Fate Nail at 65 Divine.
            s.instant_buyout_only = false;
        }
        if version < 2 {
            // Clear stale cache only, keep user prefs/hotkeys/league.
            s.leagues_cache.clear(); s.leagues_updated_unix = 0;
            s.divine_rate_exalted = 0.0; s.divine_rate_updated_unix = 0;
            s.chaos_per_divine = 0.0;
        }
        if version < 4 {
            // v0.1.62: F5 hideout like Exiled Exchange was never
            // actually a default (empty list shipped). Add it once
            // for existing installs that never had any command;
            // version 4 then respects a user removing it.
            if s.chat_commands.is_empty() {
                s.chat_commands.push(("F5".into(), "/hideout".into()));
            }
            s.settings_version = 4;
            let _ = s.save();
        }
        s
    }
    pub fn save(&self) -> std::io::Result<()> {
        // Atomic: write temp, keep last good as .bak, rename over.
        // A kill mid-write can never reset the saved league.
        let p = Self::path();
        if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap())?;
        if p.exists() { let _ = std::fs::copy(&p, p.with_extension("json.bak")); }
        std::fs::rename(&tmp, &p)
    }
    /// Divine rate cache: refresh about every 31 minutes.
    pub fn rate_stale(&self, now_unix: i64) -> bool {
        self.divine_rate_exalted <= 0.0 || now_unix - self.divine_rate_updated_unix > 31 * 60
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn start_with_windows_off_by_default() { assert!(!Settings::default().start_with_windows); }
    #[test] fn expedition_alt_e_default_and_old_settings_fill_it() {
        assert_eq!(Settings::default().hotkey_expedition, "Alt+E");
        // Settings saved before v0.1.84 have no expedition field.
        let old: Settings = serde_json::from_str(
            r#"{"league":"Standard","hotkey_wiki":"Alt+W"}"#).unwrap();
        assert_eq!(old.hotkey_expedition, "Alt+E");
        assert_eq!(old.league, "Standard");
    }
    #[test] fn f5_hideout_is_default_chat_command() {
        assert_eq!(Settings::default().chat_commands,
            vec![("F5".to_string(), "/hideout".to_string())]);
    }
    #[test] fn first_run_lands_on_welcome_settings() {
        assert!(!Settings::default().first_run_done);
        let mut s = Settings::default(); s.first_run_done = true;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(back.first_run_done);
    }
    #[test] fn persistence_round_trip() {
        let mut s = Settings::default(); s.league = "Standard".into(); s.start_with_windows = true;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.league, "Standard"); assert!(back.start_with_windows);
    }
    #[test] fn rate_cache_31_min() {
        let mut s = Settings::default(); s.divine_rate_exalted = 306.0; s.divine_rate_updated_unix = 1000;
        assert!(!s.rate_stale(1000 + 30 * 60)); assert!(s.rate_stale(1000 + 32 * 60));
    }
}
