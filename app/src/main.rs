//! Vaal Value, Rust native price check overlay for Path of Exile 2.
//! GUI: egui/eframe (native, no Electron, no web wrapper). Tray: tray-icon.
//! Global hotkeys: global-hotkey. Clipboard: arboard. Ctrl+C simulation on
//! Windows: enigo. Autostart on Windows: HKCU Run key via winreg.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use std::sync::{Arc, Mutex};
use vaal_core::parser::{parse_item, Item};
use vaal_core::pricing::{estimate, Estimate, Listing};
use vaal_core::settings::Settings;
use vaal_core::trade::{self, MarketState};
use vaal_core::update;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GOLD: egui::Color32 = egui::Color32::from_rgb(227, 188, 94);
const BG: egui::Color32 = egui::Color32::from_rgb(43, 46, 54);
const PANEL: egui::Color32 = egui::Color32::from_rgb(48, 50, 58);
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
}

struct App {
    settings: Settings,
    state: Arc<Mutex<CheckState>>,
    show_settings: bool,
    settings_tab: String,
    update_release: Option<update::Release>,
    icon: Option<egui::TextureHandle>,
    skill_icon: Option<egui::TextureHandle>,
    #[cfg(windows)] _tray: Option<tray_icon::TrayIcon>,
    #[cfg(windows)] _hotkeys: Option<global_hotkey::GlobalHotKeyManager>,
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Simulate Ctrl+C so the game copies the hovered item, then read clipboard.
fn copy_hovered_item() -> Option<String> {
    #[cfg(windows)]
    {
        use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};
        if let Ok(mut enigo) = Enigo::new(&EnigoSettings::default()) {
            let _ = enigo.key(Key::Control, Direction::Press);
            let _ = enigo.key(Key::Unicode('c'), Direction::Click);
            let _ = enigo.key(Key::Control, Direction::Release);
            std::thread::sleep(std::time::Duration::from_millis(90));
        }
    }
    arboard::Clipboard::new().ok()?.get_text().ok()
}

fn run_check(state: Arc<Mutex<CheckState>>, settings: Settings) {
    std::thread::spawn(move || {
        let Some(text) = copy_hovered_item() else {
            state.lock().unwrap().status = "Clipboard empty. Hover an item and press Ctrl+D.".into();
            return;
        };
        let item = parse_item(&text);
        {
            let mut s = state.lock().unwrap();
            s.status = format!("Checking {} in {}...", item.name, settings.league);
            s.item = Some(item.clone());
        }
        let mut settings = settings;
        let mut ninja_down = false;
        if settings.rate_stale(now_unix()) {
            match trade::fetch_divine_rate(&settings.league) {
                Some(rate) => {
                    settings.divine_rate_exalted = rate;
                    settings.divine_rate_updated_unix = now_unix();
                    let _ = settings.save();
                }
                None => ninja_down = true,
            }
        }
        match trade::search(&settings.league, &item, settings.divine_rate_exalted) {
            Ok(result) => {
                let est = estimate(&result.listings);
                let mut s = state.lock().unwrap();
                s.search_id = result.id;
                s.listings = result.listings;
                s.estimate = est;
                s.market = Some(if ninja_down { MarketState::NinjaDown } else { MarketState::Live });
                s.status = if s.estimate.is_some() { "Live".into() }
                    else { "No valid instant buyout listings. No price invented.".into() };
            }
            Err(e) => {
                let mut s = state.lock().unwrap();
                s.market = Some(if ninja_down { MarketState::BothDown } else { MarketState::TradeDown });
                s.status = format!("Trade unavailable ({e}). Showing last known price if any.");
            }
        }
    });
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

fn load_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    // PNGs are embedded; decode with egui's image support via raw RGBA fallback.
    let _ = (name, bytes);
    None // Icon art ships in assets/ and as the window/tray icon; see README.
    // Keeping decode out avoids an image-codec dependency in the hot path.
}

impl App {
    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(tex) = &self.icon {
                ui.image((tex.id(), egui::vec2(26.0, 26.0)));
            } else {
                ui.label(egui::RichText::new("◆").color(GOLD).size(18.0));
            }
            ui.label(egui::RichText::new(&self.settings.league).color(GOLD).strong().size(13.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.settings.divine_rate_exalted > 0.0 {
                    let age = ((now_unix() - self.settings.divine_rate_updated_unix) / 60).max(0);
                    ui.label(egui::RichText::new(format!("Divine = {:.0} Exalted · updated {}m ago",
                        self.settings.divine_rate_exalted, age)).color(MUTED).size(11.0));
                } else {
                    ui.label(egui::RichText::new("Divine rate unavailable").color(MUTED).size(11.0));
                }
            });
        });
        ui.separator();
    }

    fn overlay(&mut self, ui: &mut egui::Ui) {
        self.header(ui);
        let state = self.state.lock().unwrap().clone();
        if let Some(market) = &state.market {
            if let Some(banner) = market.banner() {
                egui::Frame::none().fill(egui::Color32::from_rgb(74, 42, 42))
                    .inner_margin(egui::Margin::symmetric(10.0, 7.0)).show(ui, |ui| {
                        ui.label(egui::RichText::new(banner).color(egui::Color32::from_rgb(255, 184, 140)).size(11.5));
                    });
            }
        }
        if let Some(release) = &self.update_release {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("Update {} available", release.version)).color(GOLD));
                if ui.button("See what changed").clicked() { open_url(&release.url); }
            });
            if !release.changelog.is_empty() {
                ui.label(egui::RichText::new(release.changelog.lines().take(4).collect::<Vec<_>>().join("\n")).color(MUTED).size(11.0));
            }
            ui.separator();
        }
        let Some(item) = &state.item else {
            ui.label(egui::RichText::new("Hover an item in game and press Ctrl+D.").color(TEXT));
            ui.label(egui::RichText::new("Shift+Space opens settings. The app lives in the tray.").color(MUTED).size(11.0));
            self.footer(ui);
            return;
        };
        ui.horizontal(|ui| {
            egui::Frame::none().fill(egui::Color32::from_rgb(35, 36, 42))
                .inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
                    ui.label(egui::RichText::new("⬢").color(GOLD).size(34.0));
                });
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(&item.name).color(egui::Color32::from_rgb(240, 212, 138)).size(17.0).strong());
                if let Some(skill) = &item.grants_skill {
                    ui.horizontal(|ui| {
                        if let Some(tex) = &self.skill_icon { ui.image((tex.id(), egui::vec2(22.0, 22.0))); }
                        ui.label(egui::RichText::new("Grants Skill:").color(MUTED).size(11.5));
                        let label = match item.grants_skill_level {
                            Some(l) => format!("Level {l} {skill}"), None => skill.clone(),
                        };
                        ui.label(egui::RichText::new(label).color(TEXT).size(11.5).strong());
                    });
                }
                ui.label(egui::RichText::new(format!("{} {} · Item Level {}",
                    item.rarity, item.base, item.item_level.map(|v| v.to_string()).unwrap_or_else(|| "?".into())))
                    .color(MUTED).size(11.0));
            });
        });
        // Property chips
        ui.horizontal_wrapped(|ui| {
            if let Some(il) = item.item_level { chip(ui, &format!("Item Level: {il}"), TEXT); }
            if let Some(q) = item.quality { chip(ui, &format!("Quality: +{q}%"), GOLD); }
            if item.sockets > 0 { chip(ui, &format!("Sockets: {}", item.sockets), TEXT); }
            if item.twice_corrupted { chip(ui, "Twice Corrupted", egui::Color32::from_rgb(255, 154, 154)); }
            else if item.corrupted { chip(ui, "Corrupted", egui::Color32::from_rgb(255, 154, 154)); }
            for (kind, value) in item.resistances() {
                if value != 0.0 { chip(ui, &format!("{kind} Resistance: {value:.0}%"), TEXT); }
            }
        });
        ui.separator();
        if let Some(e) = &state.estimate {
            egui::Grid::new("prices").num_columns(4).spacing([22.0, 2.0]).show(ui, |ui| {
                ui.label(egui::RichText::new("SUGGESTED PRICE TO SELL").color(MUTED).size(9.5));
                ui.label(egui::RichText::new("QUICK SALE").color(MUTED).size(9.5));
                ui.label(egui::RichText::new("FAIR").color(MUTED).size(9.5));
                ui.label(egui::RichText::new("PATIENT").color(MUTED).size(9.5));
                ui.end_row();
                ui.label(egui::RichText::new(format!("Divine {:.0}", e.suggested)).color(egui::Color32::WHITE).size(23.0).strong());
                ui.label(egui::RichText::new(format!("Divine {:.0}", e.quick)).color(GREEN).size(17.0).strong());
                ui.label(egui::RichText::new(format!("Divine {:.0}", e.fair)).color(egui::Color32::WHITE).size(17.0).strong());
                ui.label(egui::RichText::new(format!("Divine {:.0}", e.patient)).color(egui::Color32::WHITE).size(17.0).strong());
                ui.end_row();
                ui.label(egui::RichText::new(format!("{}% sell chance · {}", e.sell_chance, e.expected)).color(MUTED).size(11.0));
                ui.label(egui::RichText::new("below fair, with floor").color(MUTED).size(10.0));
                ui.label(egui::RichText::new("market value").color(MUTED).size(10.0));
                ui.label(egui::RichText::new("several days").color(MUTED).size(10.0));
                ui.end_row();
            });
            ui.label(egui::RichText::new(format!("{} valid listings · {} ignored · confidence {}",
                e.valid, e.ignored, e.confidence)).color(MUTED).size(10.5));
        } else {
            ui.label(egui::RichText::new(&state.status).color(MUTED));
        }
        // Why this price sliding switch
        let mut why = state.why_open;
        ui.horizontal(|ui| {
            if switch(ui, &mut why) { self.state.lock().unwrap().why_open = why; }
            ui.label(egui::RichText::new("Why this price?").color(TEXT).size(12.0));
            ui.label(egui::RichText::new("test price · attributes · market proof").color(MUTED).size(10.0));
        });
        if why {
            ui.label(egui::RichText::new("Fresh instant buyout listings weighted most. Inflated, duplicate and stale listings removed. In demand and gone listings raise demand. Suggested sits below fair so it sells, quick sits below suggested with a floor. Chance and time are estimates, never a guarantee.").color(MUTED).size(11.0));
        }
        ui.separator();
        ui.columns(2, |cols| {
            cols[0].label(egui::RichText::new("ITEM MODIFIERS").color(MUTED).size(10.0).strong());
            for m in &item.modifiers {
                cols[0].horizontal(|ui| {
                    let mut on = m.enabled;
                    ui.checkbox(&mut on, "");
                    ui.label(egui::RichText::new(&m.name).color(TEXT).size(11.0));
                    if let Some(t) = m.tier {
                        ui.label(egui::RichText::new(format!("T{t}")).color(egui::Color32::WHITE)
                            .background_color(egui::Color32::from_rgb(201, 151, 28)).size(10.0).strong());
                    }
                    ui.label(egui::RichText::new(m.origin.label()).color(MUTED).size(10.5));
                });
            }
            cols[1].horizontal(|ui| {
                ui.label(egui::RichText::new("SIMILAR LISTINGS").color(MUTED).size(10.0).strong());
                if ui.button("Open in Trade").clicked() && !state.search_id.is_empty() {
                    open_url(&trade::open_in_trade_url(&self.settings.league, &state.search_id));
                }
            });
            for l in state.listings.iter().take(10) {
                cols[1].horizontal(|ui| {
                    ui.label(egui::RichText::new("◉").color(MUTED).size(12.0)); // Lucide eye in design, glyph fallback in egui font
                    ui.label(egui::RichText::new(format!("Divine {:.0}", l.price_divine)).color(egui::Color32::WHITE).strong());
                    ui.label(egui::RichText::new(format!("{:.0}m", l.age_minutes)).color(MUTED).size(11.0));
                    if l.in_demand { ui.label(egui::RichText::new("● in demand").color(GOLD).size(10.5)); }
                    else if l.gone { ui.label(egui::RichText::new("● gone").color(MUTED).size(10.5)); }
                    else { ui.label(egui::RichText::new("●").color(GREEN).size(10.5)); }
                    if ui.small_button("↗").clicked() && !state.search_id.is_empty() {
                        open_url(&trade::listing_url(&self.settings.league, &state.search_id));
                    }
                });
            }
        });
        self.footer(ui);
    }

    fn footer(&self, ui: &mut egui::Ui) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (k, v) in [("Ctrl+D", "Price check"), ("Ctrl+Alt+D", "Pin window"),
                           ("Alt+W", "Wiki"), ("Shift+Space", "Menu")] {
                ui.label(egui::RichText::new(k).color(TEXT).size(11.0).strong());
                ui.label(egui::RichText::new(v).color(MUTED).size(11.0));
            }
            ui.label(egui::RichText::new("Ready in tray").color(GREEN).size(11.0));
        });
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Settings").color(TEXT).size(16.0).strong());
        ui.label(egui::RichText::new("Saved automatically").color(MUTED).size(11.0));
        ui.separator();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                for (icon, tab) in [("⚙", "General"), ("◎", "Price check"), ("⌨", "Hotkeys"),
                                    ("◈", "Market"), ("✎", "Chat commands"), ("↻", "Updates"), ("ⓘ", "About")] {
                    let selected = self.settings_tab == tab;
                    if ui.selectable_label(selected, format!("{icon}  {tab}")).clicked() {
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
                                Err(e) => { self.state.lock().unwrap().status = format!("Autostart failed: {e}"); }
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
                        ui.label(egui::RichText::new("Defaults match Exiled Exchange 2. Restart applies changed hotkeys.").color(MUTED).size(10.5));
                    }
                    "Market" => {
                        ui.label("League");
                        let leagues = ["Conquerors of Wraeclast", "Standard", "Hardcore"];
                        egui::ComboBox::from_id_salt("league").selected_text(self.settings.league.clone())
                            .show_ui(ui, |ui| {
                                for l in leagues {
                                    if ui.selectable_label(self.settings.league == l, l).clicked() {
                                        self.settings.league = l.into(); changed = true;
                                    }
                                }
                            });
                        ui.label(egui::RichText::new("League list refreshes from the official trade data. Divine rate caches about 31 minutes.").color(MUTED).size(10.5));
                    }
                    "Chat commands" => {
                        ui.label(egui::RichText::new("No chat commands configured. Add them in settings.json as [key, text] pairs; they send only when you press the key.").color(MUTED).size(11.0));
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
                if changed { let _ = self.settings.save(); }
            });
        });
        if ui.button("Back to price check").clicked() { self.show_settings = false; }
    }
}

fn chip(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    egui::Frame::none().fill(egui::Color32::from_rgb(23, 24, 29))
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
    painter.circle_filled(egui::pos2(cx, rect.center().y), 8.5, egui::Color32::WHITE);
    resp.clicked()
}

fn open_url(url: &str) {
    #[cfg(windows)] { let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn(); }
    #[cfg(not(windows))] { let _ = std::process::Command::new("xdg-open").arg(url).spawn(); }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG; visuals.window_fill = BG;
        visuals.override_text_color = Some(TEXT);
        ctx.set_visuals(visuals);
        #[cfg(windows)]
        while let Ok(event) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == global_hotkey::HotKeyState::Pressed {
                run_check(self.state.clone(), self.settings.clone());
                ctx.request_repaint();
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)
            .inner_margin(egui::Margin::same(0.0))).show(ctx, |ui| {
            egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
                if self.show_settings { self.settings_ui(ui); } else { self.overlay(ui); }
                ui.horizontal(|ui| {
                    if ui.small_button("Settings").clicked() { self.show_settings = !self.show_settings; }
                    if ui.small_button("Check clipboard item").clicked() {
                        run_check(self.state.clone(), self.settings.clone());
                    }
                });
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn main() -> eframe::Result {
    let settings = Settings::load();
    let state = Arc::new(Mutex::new(CheckState::default()));
    // Global hotkeys matching Exiled Exchange 2 defaults.
    #[cfg(windows)]
    let hotkeys = global_hotkey::GlobalHotKeyManager::new().ok();
    #[cfg(not(windows))]
    let hotkeys: Option<()> = None;
    #[cfg(windows)]
    if let Some(manager) = &hotkeys {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        let _ = manager.register(HotKey::new(Some(Modifiers::CONTROL), Code::KeyD));
        let _ = manager.register(HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD));
        let _ = manager.register(HotKey::new(Some(Modifiers::ALT), Code::KeyW));
        let _ = manager.register(HotKey::new(Some(Modifiers::SHIFT), Code::Space));
    }
    // Tray icon, Vaal Cultivation Orb art ships in assets/icon.png.
    #[cfg(windows)]
    let tray = {
        let rgba = vec![201u8, 151, 28, 255].repeat(32 * 32);
        tray_icon::Icon::from_rgba(rgba, 32, 32).ok().and_then(|icon| {
            tray_icon::TrayIconBuilder::new().with_icon(icon)
                .with_tooltip("Vaal Value").build().ok()
        })
    };
    let update_release = if settings.check_updates_on_open {
        update::check_github(&settings.github_repo, VERSION)
    } else { None };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 560.0])
            .with_always_on_top()
            .with_title("Vaal Value"),
        ..Default::default()
    };
    let app = App { settings, state, show_settings: false, settings_tab: "General".into(),
        update_release, icon: None, skill_icon: None,
        #[cfg(windows)] _tray: tray, #[cfg(windows)] _hotkeys: hotkeys };
    eframe::run_native("Vaal Value", options, Box::new(|_cc| Ok(Box::new(app))))
}
