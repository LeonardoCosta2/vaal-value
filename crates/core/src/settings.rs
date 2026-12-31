use crate::ritual::RitualMark;
use serde::{Deserialize, Serialize};
use std::io::Read;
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
    /// Ritual Favours trash mark toggle (Ctrl+E) and the
    /// mark layer manual override (Ctrl+Shift+E); the layer
    /// otherwise follows the Favours window automatically.
    /// Missing in old settings files: container default
    /// fills them.
    pub hotkey_ritual_mark: String,
    pub hotkey_ritual_marks_toggle: String,
    pub hotkey_menu: String,
    /// Ritual items already judged trash, X marks saved on
    /// this PC. The layer itself always starts hidden.
    #[serde(default)] pub ritual_marks: Vec<RitualMark>,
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
            hotkey_wiki: "Alt+W".into(), hotkey_expedition: "Alt+E".into(),
            hotkey_ritual_mark: "Ctrl+E".into(),
            hotkey_ritual_marks_toggle: "Ctrl+Shift+E".into(),
            hotkey_menu: "Shift+Space".into(), ritual_marks: vec![],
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
        let read = |p: PathBuf| {
            let mut text = String::new();
            std::fs::File::open(p).ok()?
                .take(256 * 1024).read_to_string(&mut text).ok()?;
            serde_json::from_str::<Self>(&text).ok()
        };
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
        s.sanitize();
        s
    }
    /// Persisted/user-edited values can never make tray memory or
    /// hotkey work grow without limit.
    pub fn sanitize(&mut self) {
        fn cap(value: &mut String, max: usize) {
            if value.len() > max { *value = value.chars().take(max).collect(); }
            value.shrink_to_fit();
        }
        cap(&mut self.language, 16); cap(&mut self.league, 128);
        cap(&mut self.github_repo, 256); cap(&mut self.poe_account, 128);
        for hotkey in [&mut self.hotkey_price_check, &mut self.hotkey_pin,
                       &mut self.hotkey_wiki, &mut self.hotkey_expedition,
                       &mut self.hotkey_ritual_mark,
                       &mut self.hotkey_ritual_marks_toggle,
                       &mut self.hotkey_menu] { cap(hotkey, 64); }
        crate::ritual::sanitize_marks(&mut self.ritual_marks);
        self.chat_commands.truncate(32);
        for (key, text) in &mut self.chat_commands { cap(key, 64); cap(text, 512); }
        self.chat_commands.shrink_to_fit();
        self.leagues_cache.truncate(64);
        for league in &mut self.leagues_cache { cap(league, 128); }
        self.leagues_cache.shrink_to_fit();
        if !self.font_size.is_finite() { self.font_size = 13.0; }
        self.font_size = self.font_size.clamp(9.0, 24.0);
        if !self.overlay_opacity.is_finite() { self.overlay_opacity = 0.97; }
        self.overlay_opacity = self.overlay_opacity.clamp(0.35, 1.0);
        if !self.divine_rate_exalted.is_finite()
            || self.divine_rate_exalted < 0.0 {
            self.divine_rate_exalted = 0.0;
        }
        if !self.chaos_per_divine.is_finite()
            || self.chaos_per_divine < 0.0 {
            self.chaos_per_divine = 0.0;
        }
    }
    pub fn save(&self) -> std::io::Result<()> {
        // UI and rate refresh can save concurrently. One lock
        // plus a unique temp prevents torn settings or a
        // rename stealing the other writer temp file.
        static SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Atomic: write temp, keep last good as .bak, rename over.
        // A kill mid-write can never reset the saved league.
        let p = Self::path();
        if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
        static TMP_SEQ: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let seq = TMP_SEQ.fetch_add(1,
            std::sync::atomic::Ordering::SeqCst);
        let tmp = p.with_extension(format!(
            "json.tmp-{}-{seq}", std::process::id()));
        // Avoid cloning every string on each save when the
        // in-memory value is already bounded, the normal path.
        // Only a user-edited or oversized value pays the clone.
        let needs_bounding = self.language.len() > 16
            || self.league.len() > 128 || self.github_repo.len() > 256
            || self.poe_account.len() > 128
            || [&self.hotkey_price_check, &self.hotkey_pin,
                &self.hotkey_wiki, &self.hotkey_expedition,
                &self.hotkey_ritual_mark,
                &self.hotkey_ritual_marks_toggle,
                &self.hotkey_menu].iter().any(|v| v.len() > 64)
            || self.ritual_marks.len() > crate::ritual::MAX_RITUAL_MARKS
            || self.ritual_marks.iter().any(|m| m.fingerprint == 0
                || m.label.len() > 128
                || !m.x.is_finite() || !(0.0..=1.0).contains(&m.x)
                || !m.y.is_finite() || !(0.0..=1.0).contains(&m.y))
            || self.chat_commands.len() > 32
            || self.chat_commands.iter().any(|(k, v)| k.len() > 64 || v.len() > 512)
            || self.leagues_cache.len() > 64
            || self.leagues_cache.iter().any(|v| v.len() > 128)
            || !self.font_size.is_finite() || !(9.0..=24.0).contains(&self.font_size)
            || !self.overlay_opacity.is_finite()
            || !(0.35..=1.0).contains(&self.overlay_opacity)
            || !self.divine_rate_exalted.is_finite()
            || self.divine_rate_exalted < 0.0
            || !self.chaos_per_divine.is_finite()
            || self.chaos_per_divine < 0.0;
        let bounded;
        let value = if needs_bounding {
            bounded = { let mut b = self.clone(); b.sanitize(); b };
            &bounded
        } else { self };
        let result = (|| {
            std::fs::write(&tmp,
                serde_json::to_string_pretty(value)
                    .map_err(std::io::Error::other)?)?;
            if p.exists() {
                let _ = std::fs::copy(&p, p.with_extension("json.bak"));
            }
            std::fs::rename(&tmp, &p)
        })();
        if result.is_err() { let _ = std::fs::remove_file(&tmp); }
        result
    }
    /// Divine rate cache: refresh about every 31 minutes.
    pub fn rate_stale(&self, now_unix: i64) -> bool {
        !self.divine_rate_exalted.is_finite()
            || self.divine_rate_exalted <= 0.0
            || !self.chaos_per_divine.is_finite()
            || self.chaos_per_divine <= 0.0
            || now_unix.saturating_sub(self.divine_rate_updated_unix) > 31 * 60
            || self.divine_rate_updated_unix > now_unix.saturating_add(300)
    }
}

/// Debounced settings save: editing a field used to write
/// settings.json every frame the value changed. Mark on
/// change, save once when the edit settles, flush early on
/// close, quit and update (audit 2026-12-28).
#[derive(Debug, Clone, Default)]
pub struct SaveDebounce { due_ms: Option<u64> }
impl SaveDebounce {
    pub const SETTLE_MS: u64 = 600;
    pub fn mark(&mut self, now_ms: u64) {
        self.due_ms = Some(now_ms.saturating_add(Self::SETTLE_MS));
    }
    pub fn pending(&self) -> bool { self.due_ms.is_some() }
    /// True once, when the settle window passed.
    pub fn take_ready(&mut self, now_ms: u64) -> bool {
        if self.due_ms.is_some_and(|due| now_ms >= due) {
            self.due_ms = None; true
        } else { false }
    }
    pub fn clear(&mut self) { self.due_ms = None; }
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
    #[test] fn ritual_defaults_and_old_settings_fill_them() {
        let s = Settings::default();
        assert_eq!(s.hotkey_ritual_mark, "Ctrl+E");
        assert_eq!(s.hotkey_ritual_marks_toggle, "Ctrl+Shift+E");
        assert!(s.ritual_marks.is_empty());
        // Settings saved before ritual marks have none of the
        // three fields; defaults fill them, prefs survive.
        let old: Settings = serde_json::from_str(
            r#"{"league":"Standard","hotkey_expedition":"Alt+E"}"#)
            .unwrap();
        assert_eq!(old.hotkey_ritual_mark, "Ctrl+E");
        assert_eq!(old.hotkey_ritual_marks_toggle, "Ctrl+Shift+E");
        assert!(old.ritual_marks.is_empty());
        assert_eq!(old.league, "Standard");
        // Marks round trip through settings.json untouched.
        let mut s = Settings::default();
        s.ritual_marks.push(RitualMark { fingerprint: 42,
            label: "Behemoth Gyre".into(), x: 0.3, y: 0.4,
            panel_anchored: true });
        let back: Settings = serde_json::from_str(
            &serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.ritual_marks, s.ritual_marks);
        // Marks saved before panel anchoring have no
        // panel_anchored field and window-space positions:
        // settings still load, sanitize drops the marks,
        // every other pref survives.
        let mut legacy: Settings = serde_json::from_str(
            r#"{"league":"Standard","ritual_marks":[
                {"fingerprint":42,"label":"Behemoth Gyre",
                 "x":0.3,"y":0.4}]}"#).unwrap();
        assert_eq!(legacy.ritual_marks.len(), 1);
        legacy.sanitize();
        assert!(legacy.ritual_marks.is_empty());
        assert_eq!(legacy.league, "Standard");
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
    #[test] fn sanitize_bounds_persisted_collections() {
        let mut s = Settings::default();
        s.chat_commands = (0..100).map(|i| (format!("F{i}"), "x".repeat(1000))).collect();
        s.leagues_cache = (0..100).map(|i| format!("League {i}")).collect();
        s.ritual_marks = (0..300u64).map(|i| RitualMark {
            fingerprint: i + 1, label: "x".repeat(500),
            x: 0.5, y: 0.5, panel_anchored: true }).collect();
        s.sanitize();
        assert_eq!(s.chat_commands.len(), 32);
        assert!(s.chat_commands.iter().all(|(_, t)| t.len() <= 512));
        assert_eq!(s.leagues_cache.len(), 64);
        assert_eq!(s.ritual_marks.len(),
            crate::ritual::MAX_RITUAL_MARKS);
        assert!(s.ritual_marks.iter().all(|m| m.label.len() <= 128));
    }
    #[test] fn save_debounce_settles_once() {
        let mut d = SaveDebounce::default();
        assert!(!d.take_ready(10_000));
        d.mark(1_000);
        assert!(d.pending());
        assert!(!d.take_ready(1_599));
        d.mark(1_500); // edit continues, window slides
        assert!(!d.take_ready(2_099));
        assert!(d.take_ready(2_100));
        assert!(!d.pending());
        assert!(!d.take_ready(3_000));
    }
    #[test] fn rate_cache_31_min() {
        let mut s = Settings::default(); s.divine_rate_exalted = 306.0; s.chaos_per_divine = 13.38; s.divine_rate_updated_unix = 1000;
        assert!(!s.rate_stale(1000 + 30 * 60)); assert!(s.rate_stale(1000 + 32 * 60));
        // A missing Chaos leg is stale even with a fresh
        // Exalted leg, the pair refreshes together.
        s.chaos_per_divine = 0.0;
        assert!(s.rate_stale(1000 + 30 * 60));
    }
}
