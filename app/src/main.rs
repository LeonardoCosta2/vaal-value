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
use vaal_core::hotkeys::{self, Action};
use vaal_core::skills;
use vaal_core::update;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GOLD: egui::Color32 = egui::Color32::from_rgb(227, 188, 94);
const BG: egui::Color32 = egui::Color32::from_rgb(43, 46, 54);      // #2b2e36 approved
const PANEL: egui::Color32 = egui::Color32::from_rgb(45, 47, 55);   // #2d2f37 approved
const HEADER_BG: egui::Color32 = egui::Color32::from_rgb(51, 53, 62);
const BORDER: egui::Color32 = egui::Color32::from_rgb(85, 81, 69);
const OVERLAY_SIZE: [f32; 2] = [440.0, 660.0];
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
}

struct App {
    settings: Settings,
    state: Arc<Mutex<CheckState>>,
    show_settings: bool,
    settings_tab: String,
    update_release: Option<update::Release>,
    icon: Option<egui::TextureHandle>,
    skill_icon: Option<(String, egui::TextureHandle)>,
    divine_icon: Option<egui::TextureHandle>,
    exalted_icon: Option<egui::TextureHandle>,
    item_tex: Option<(usize, egui::TextureHandle)>,
    hotkey_actions: std::collections::HashMap<u32, Action>,
    visible: bool,
    quit: bool,
    shown_at: std::time::Instant,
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
        search_item(state, settings, item);
    });
}

/// Search with the current modifier enabled/Min/Max state. Used by Ctrl+D
/// and by the re-search button after editing modifier filters.
fn run_research(state: Arc<Mutex<CheckState>>, settings: Settings, item: Item) {
    std::thread::spawn(move || search_item(state, settings, item));
}

fn search_item(state: Arc<Mutex<CheckState>>, settings: Settings, item: Item) {
        {
            let mut s = state.lock().unwrap();
            s.status = format!("Checking {} in {}...", item.name, settings.league);
            s.item = Some(item.clone());
            // Never show the previous item's skill icon on this one.
            s.skill_image = None;
            s.skill_image_for = item.grants_skill.clone().unwrap_or_default();
        }
        // Granted skill icon by name, any skill, cached on disk.
        if let Some(skill) = &item.grants_skill {
            if let Some(bytes) = skills::fetch_skill_icon(skill) {
                let mut s = state.lock().unwrap();
                if s.skill_image_for == *skill { s.skill_image = Some(bytes); }
            }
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
                s.unmapped = result.unmapped;
                let icon_url = result.listings.iter().map(|l| l.icon.clone())
                    .find(|u| !u.is_empty());
                s.listings = result.listings;
                drop(s);
                if let Some(url) = icon_url {
                    if let Some(bytes) = trade::fetch_image_bytes(&url) {
                        state.lock().unwrap().item_image = Some(bytes);
                    }
                }
                let mut s = state.lock().unwrap();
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
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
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

impl App {
    fn show_overlay(&mut self, ctx: &egui::Context) {
        self.visible = true;
        self.shown_at = std::time::Instant::now();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }
    fn hide_overlay(&mut self, ctx: &egui::Context) {
        self.visible = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        // Frameless overlay: this bar is the title bar. Drag to move,
        // own X hides to tray (never exits).
        let bar = egui::Frame::none().fill(HEADER_BG)
            .inner_margin(egui::Margin::symmetric(10.0, 7.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(tex) = &self.icon {
                    ui.image((tex.id(), egui::vec2(30.0, 30.0)));
                }
                ui.label(egui::RichText::new(&self.settings.league).color(GOLD).strong().size(13.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close = ui.add(egui::Button::new(
                        egui::RichText::new("\u{2715}").color(MUTED).size(13.0))
                        .frame(false));
                    if close.clicked() {
                        let ctx = ui.ctx().clone();
                        self.hide_overlay(&ctx);
                    }
                    if self.settings.divine_rate_exalted > 0.0 {
                        let age = ((now_unix() - self.settings.divine_rate_updated_unix) / 60).max(0);
                        ui.label(egui::RichText::new(format!("updated {}m ago", age)).color(MUTED).size(10.0));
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
        if bar.response.interact(egui::Sense::drag()).drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }

    fn overlay(&mut self, ui: &mut egui::Ui) {
        self.header(ui);
        let state = self.state.lock().unwrap().clone();
        if let Some(market) = &state.market {
            if let Some(banner) = market.banner() {
                egui::Frame::none().fill(egui::Color32::from_rgb(58, 38, 38))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(3.0, 16.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(192, 80, 70));
                            ui.label(egui::RichText::new(banner)
                                .color(egui::Color32::from_rgb(240, 190, 150)).size(11.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(egui::Button::new(
                                    egui::RichText::new("\u{21bb}").color(MUTED).size(13.0))
                                    .frame(false)).clicked() {
                                    if let Some(it) = state.item.clone() {
                                        run_research(self.state.clone(), self.settings.clone(), it);
                                    }
                                }
                            });
                        });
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
                .inner_margin(egui::Margin::same(4.0)).show(ui, |ui| {
                    if let Some((_, tex)) = &self.item_tex {
                        ui.image((tex.id(), egui::vec2(56.0, 56.0)));
                    } else if let Some(tex) = &self.icon {
                        ui.image((tex.id(), egui::vec2(56.0, 56.0)));
                    }
                });
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(&item.name).color(egui::Color32::from_rgb(240, 212, 138)).size(17.0).strong());
                if let Some(skill) = &item.grants_skill {
                    ui.horizontal(|ui| {
                        if let Some((for_skill, tex)) = &self.skill_icon { if for_skill == skill { ui.image((tex.id(), egui::vec2(22.0, 22.0))); } }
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
            for prop in &item.properties {
                chip(ui, &format!("{}: {:.0} (Q20% {:.0})", prop.name, prop.value, prop.at_quality_20()), TEXT);
            }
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
                price_value(ui, &self.divine_icon, e.suggested, 23.0, egui::Color32::WHITE);
                price_value(ui, &self.divine_icon, e.quick, 17.0, GREEN);
                price_value(ui, &self.divine_icon, e.fair, 17.0, egui::Color32::WHITE);
                price_value(ui, &self.divine_icon, e.patient, 17.0, egui::Color32::WHITE);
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
        if !state.unmapped.is_empty() {
            ui.label(egui::RichText::new(format!("{} new modifier(s) not in search yet, marked New below.",
                state.unmapped.len())).color(MUTED).size(10.5));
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
        let mut edited_item: Option<Item> = None;
        {
            ui.label(egui::RichText::new("ITEM MODIFIERS").color(MUTED).size(10.0).strong());
            let mut item_edit = item.clone();
            let mut dirty = false;
            for m in item_edit.modifiers.iter_mut() {
                ui.horizontal(|ui| {
                    // Disabled means excluded from the search.
                    if ui.checkbox(&mut m.enabled, "").changed() { dirty = true; }
                    let color = if m.enabled { TEXT } else { MUTED };
                    ui.label(egui::RichText::new(&m.name).color(color).size(11.0));
                    if let Some(t) = m.tier {
                        ui.label(egui::RichText::new(format!("T{t}")).color(egui::Color32::WHITE)
                            .background_color(egui::Color32::from_rgb(201, 151, 28)).size(10.0).strong());
                    }
                    let origin_text = match &m.affix {
                        Some(a) => format!("{} \u{b7} {}", m.origin.label(), a),
                        None => m.origin.label().to_string(),
                    };
                    ui.label(egui::RichText::new(origin_text).color(MUTED).size(10.5));
                    if let Some((lo, hi)) = m.range {
                        ui.label(egui::RichText::new(format!("range {lo:.0} to {hi:.0}"))
                            .color(MUTED).size(10.0));
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    let mut min_s = m.min.map(|v| format!("{v:.0}")).unwrap_or_default();
                    let mut max_s = m.max.map(|v| format!("{v:.0}")).unwrap_or_default();
                    ui.label(egui::RichText::new("Min").color(MUTED).size(10.0));
                    if ui.add(egui::TextEdit::singleline(&mut min_s).desired_width(44.0)).changed() {
                        m.min = min_s.trim().parse().ok(); dirty = true;
                    }
                    ui.label(egui::RichText::new("Max").color(MUTED).size(10.0));
                    if ui.add(egui::TextEdit::singleline(&mut max_s).desired_width(44.0)).changed() {
                        m.max = max_s.trim().parse().ok(); dirty = true;
                    }
                });
            }
            if dirty { edited_item = Some(item_edit); }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("SIMILAR LISTINGS").color(MUTED).size(10.0).strong());
                if ui.button("Open in Trade").clicked() && !state.search_id.is_empty() {
                    open_url(&trade::open_in_trade_url(&self.settings.league, &state.search_id));
                }
            });
            for l in state.listings.iter().take(10) {
                ui.horizontal(|ui| {
                    // Lucide eye left, currency image, price, age, status,
                    // discreet Lucide arrow opening that listing.
                    let eye = lucide_eye(ui, 16.0, MUTED);
                    if eye.hovered() {
                        egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(),
                            egui::Id::new(format!("eye-{}", l.id)), |ui| {
                            ui.label(egui::RichText::new(format!("{} · {}", item.name, item.base)).strong());
                            for m in &item.modifiers {
                                ui.label(egui::RichText::new(&m.name).size(11.0));
                            }
                            ui.label(egui::RichText::new(format!("Listing: Divine {:.0}", l.price_divine)).color(GREEN));
                        });
                    }
                    if let Some(tex) = &self.divine_icon { ui.image((tex.id(), egui::vec2(20.0, 20.0))); }
                    ui.label(egui::RichText::new(format!("{:.0}", l.price_divine)).color(egui::Color32::WHITE).strong());
                    let age = if l.age_minutes < 60.0 { format!("{:.0}m", l.age_minutes) }
                        else if l.age_minutes < 1440.0 { format!("{:.0}h", l.age_minutes / 60.0) }
                        else { format!("{:.0}d", l.age_minutes / 1440.0) };
                    ui.label(egui::RichText::new(age).color(MUTED).size(11.0));
                    if l.in_demand { ui.label(egui::RichText::new("in demand").color(GOLD).size(10.5)); }
                    else if l.gone { ui.label(egui::RichText::new("gone").color(MUTED).size(10.5)); }
                    let arrow = lucide_arrow(ui, 15.0, MUTED);
                    if arrow.clicked() && !state.search_id.is_empty() {
                        open_url(&trade::listing_url(&self.settings.league, &state.search_id));
                    }
                });
            }
        }
        if let Some(edited) = edited_item {
            self.state.lock().unwrap().item = Some(edited.clone());
            if ui.button("Re-search with these filters").clicked() {
                run_research(self.state.clone(), self.settings.clone(), edited);
            }
        }
        self.footer(ui);
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (k, v) in [("Ctrl+D", "Price check"), ("Ctrl+Alt+D", "Pin window"),
                           ("Alt+W", "Wiki"), ("Shift+Space", "Menu")] {
                ui.label(egui::RichText::new(k).color(TEXT).size(11.0).strong());
                ui.label(egui::RichText::new(v).color(MUTED).size(11.0));
            }
            ui.label(egui::RichText::new("Ready in tray").color(GREEN).size(11.0));
            if ui.small_button("Settings").clicked() {
                self.show_settings = true;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(SETTINGS_SIZE.into()));
            }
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
                        // Live league list from the official trade data,
                        // cached in settings, built-in fallback offline.
                        let mut leagues = self.state.lock().unwrap().leagues.clone();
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
                                state.lock().unwrap().leagues = leagues;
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
                if changed { let _ = self.settings.save(); }
            });
        });
        if ui.button("Back to price check").clicked() {
            self.show_settings = false;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(OVERLAY_SIZE.into()));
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
                let st = self.state.lock().unwrap();
                (st.skill_image_for.clone(), st.skill_image.clone())
            };
            if !skill_name.is_empty()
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
            }
        }
        if self.divine_icon.is_none() {
            if let Some(bytes) = &self.state.lock().unwrap().divine_image {
                self.divine_icon = load_texture(ctx, "divine-orb", bytes);
            }
        }
        if self.exalted_icon.is_none() {
            if let Some(bytes) = &self.state.lock().unwrap().exalted_image {
                self.exalted_icon = load_texture(ctx, "exalted-orb", bytes);
            }
        }
        {
            let bytes = self.state.lock().unwrap().item_image.clone();
            if let Some(bytes) = bytes {
                let key = bytes.len();
                if self.item_tex.as_ref().map(|(k, _)| *k) != Some(key) {
                    if let Some(tex) = load_texture(ctx, "item-image", &bytes) {
                        self.item_tex = Some((key, tex));
                    }
                }
            }
        }
        #[cfg(windows)]
        while let Ok(event) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == global_hotkey::HotKeyState::Pressed {
                match self.hotkey_actions.get(&event.id) {
                    Some(Action::PriceCheck) => {
                        self.show_settings = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(OVERLAY_SIZE.into()));
                        self.show_overlay(ctx);
                        run_check(self.state.clone(), self.settings.clone());
                    }
                    Some(Action::PinToggle) => {
                        let mut st = self.state.lock().unwrap();
                        st.pinned = !st.pinned;
                        let pinned = st.pinned;
                        drop(st);
                        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                            if pinned { egui::WindowLevel::AlwaysOnTop }
                            else { egui::WindowLevel::Normal }));
                        self.show_overlay(ctx);
                    }
                    Some(Action::Wiki) => {
                        let name = self.state.lock().unwrap().item.as_ref()
                            .map(|i| if i.name.is_empty() { i.base.clone() } else { i.name.clone() })
                            .unwrap_or_else(|| "Path of Exile 2".into());
                        open_url(&hotkeys::wiki_url(&name));
                    }
                    Some(Action::Menu) => {
                        self.show_settings = !self.show_settings;
                        let size = if self.show_settings { SETTINGS_SIZE } else { OVERLAY_SIZE };
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.into()));
                        self.show_overlay(ctx);
                    }
                    Some(Action::ChatCommand(text)) => {
                        let text = text.clone();
                        std::thread::spawn(move || send_chat_command(&text));
                    }
                    None => {}
                }
                ctx.request_repaint();
            }
        }
        // Tray: left click reopens, menu Open / Settings / Quit.
        // Quit is the only exit; closing the window hides to tray.
        #[cfg(windows)]
        {
            while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                if let tray_icon::TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up, ..
                } = event {
                    self.show_overlay(ctx);
                }
            }
            while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                match event.id.as_ref() {
                    "open" => { self.show_settings = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(OVERLAY_SIZE.into()));
                        self.show_overlay(ctx); }
                    "settings" => { self.show_settings = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(SETTINGS_SIZE.into()));
                        self.show_overlay(ctx); }
                    "quit" => { self.quit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                    _ => {}
                }
            }
        }
        // Close button hides to tray, app and hotkeys stay alive.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_overlay(ctx);
        }
        let pinned = self.state.lock().unwrap().pinned;
        if self.visible && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !pinned {
            self.hide_overlay(ctx);
        }
        // Focus loss hides like EE2, unless pinned. Grace period after
        // showing so the game focus handoff does not hide it instantly.
        if self.visible && !pinned && !self.show_settings
            && self.shown_at.elapsed() > std::time::Duration::from_millis(1200)
            && ctx.input(|i| i.viewport().focused) == Some(false) {
            self.hide_overlay(ctx);
        }
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)
            .stroke(egui::Stroke::new(1.0_f32, BORDER))
            .inner_margin(egui::Margin::same(0.0))).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                    if self.show_settings { self.settings_ui(ui); } else { self.overlay(ui); }
                });
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn main() -> eframe::Result {
    let mut settings = Settings::load();
    let state = Arc::new(Mutex::new(CheckState::default()));
    // Live league list in the background, cached into settings.
    {
        let state = state.clone();
        let cached = settings.leagues_cache.clone();
        std::thread::spawn(move || {
            let (leagues, live) = trade::leagues_with_fallback(&cached);
            state.lock().unwrap().leagues = leagues.clone();
            if live {
                let mut s = Settings::load();
                s.leagues_cache = leagues;
                s.leagues_updated_unix = now_unix();
                let _ = s.save();
            }
        });
    }
    // Global hotkeys from settings, defaults matching Exiled Exchange 2,
    // plus persisted chat command keys. Each id maps to its own action.
    let mut hotkey_actions: std::collections::HashMap<u32, Action> = Default::default();
    #[cfg(windows)]
    let hotkeys_manager = global_hotkey::GlobalHotKeyManager::new().ok();
    #[cfg(windows)]
    if let Some(manager) = &hotkeys_manager {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        for (binding, action) in hotkeys::all_bindings(&settings) {
            let mut mods = Modifiers::empty();
            if binding.ctrl { mods |= Modifiers::CONTROL; }
            if binding.alt { mods |= Modifiers::ALT; }
            if binding.shift { mods |= Modifiers::SHIFT; }
            let code = match binding.key.as_str() {
                "D" => Some(Code::KeyD), "W" => Some(Code::KeyW),
                "Space" => Some(Code::Space),
                "F5" => Some(Code::F5), "F6" => Some(Code::F6),
                "F7" => Some(Code::F7), "F8" => Some(Code::F8),
                "F9" => Some(Code::F9), "F10" => Some(Code::F10),
                other if other.len() == 1 => match other.chars().next().unwrap() {
                    'A' => Some(Code::KeyA), 'B' => Some(Code::KeyB),
                    'C' => Some(Code::KeyC), 'E' => Some(Code::KeyE),
                    'F' => Some(Code::KeyF), 'G' => Some(Code::KeyG),
                    'H' => Some(Code::KeyH), 'Q' => Some(Code::KeyQ),
                    'R' => Some(Code::KeyR), 'T' => Some(Code::KeyT),
                    'X' => Some(Code::KeyX), 'Z' => Some(Code::KeyZ),
                    _ => None,
                },
                _ => None,
            };
            if let Some(code) = code {
                let hotkey = HotKey::new(if mods.is_empty() { None } else { Some(mods) }, code);
                if manager.register(hotkey).is_ok() {
                    hotkey_actions.insert(hotkey.id(), action);
                }
            }
        }
    }
    // Tray icon: the decoded Vaal Cultivation Orb art, 32x32 RGBA.
    #[cfg(windows)]
    let tray = decode_rgba(include_bytes!("../../assets/icon.png"), 64)
        .and_then(|(rgba, w, h)| tray_icon::Icon::from_rgba(rgba, w, h).ok())
        .and_then(|icon| {
            use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
            let menu = Menu::new();
            let _ = menu.append_items(&[
                &MenuItem::with_id("open", "Open Vaal Value", true, None),
                &MenuItem::with_id("settings", "Settings", true, None),
                &PredefinedMenuItem::separator(),
                &MenuItem::with_id("quit", "Quit", true, None),
            ]);
            tray_icon::TrayIconBuilder::new().with_icon(icon)
                .with_tooltip("Vaal Value")
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build().ok()
        });
    let update_release = if settings.check_updates_on_open {
        update::check_github(&settings.github_repo, VERSION)
    } else { None };
    // Window icon from the same Cultivation Orb art.
    let window_icon = decode_rgba(include_bytes!("../../assets/icon.png"), 64)
        .map(|(rgba, w, h)| egui::IconData { rgba, width: w, height: h });
    let start_in_tray = std::env::args().any(|a| a == "--tray");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(OVERLAY_SIZE)
        .with_position([12.0, 12.0])
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top()
        .with_visible(!start_in_tray)
        .with_title("Vaal Value");
    if let Some(icon) = window_icon { viewport = viewport.with_icon(icon); }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    // Currency icons download once; textures are created in update().
    let currency_state = state.clone();
    std::thread::spawn(move || {
        let divine = trade::fetch_image_bytes(
            "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencymodvalues.webp");
        let exalted = trade::fetch_image_bytes(
            "https://metabot.gg/web/path-of-exile-2/2ditems/currency/currencyaddmodtorare.webp");
        let mut st = currency_state.lock().unwrap();
        st.divine_image = divine;
        st.exalted_image = exalted;
    });
    let _ = &mut settings;
    let app = App { settings, state, show_settings: false, settings_tab: "General".into(),
        update_release, icon: None, skill_icon: None,
        visible: !start_in_tray, quit: false, shown_at: std::time::Instant::now(),
        divine_icon: None, exalted_icon: None, item_tex: None, hotkey_actions,
        #[cfg(windows)] _tray: tray,
        #[cfg(windows)] _hotkeys: hotkeys_manager };
    eframe::run_native("Vaal Value", options, Box::new(|_cc| Ok(Box::new(app))))
}
