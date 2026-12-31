//! Ritual Favours trash marks. The Favours grid is mostly
//! junk, and re-price-checking an item already judged is the
//! waste this removes: Ctrl+E stamps a big X over the hovered
//! item, Ctrl+E on the same item again takes it off. A mark is
//! the item identity (a fingerprint of its copied text) plus
//! where it sat, as fractions of the game window, so a deferred
//! item that comes back in another slot is still the same mark
//! and pressing Ctrl+E on it there moves the X instead of
//! silently unmarking it. Marks persist in settings.json.
//!
//! The mark layer follows the Favours window itself: a cheap
//! pixel probe (no OCR, nothing written to disk) detects the
//! panel's gold banner, black tribute bar and dark grid, the
//! layer shows while the panel is open and hides when it
//! closes, and a click on the panel's reroll button clears
//! the board's marks because rerolled items are new items
//! nobody has judged yet. Ctrl+Shift+E stays as a manual
//! override for when visual detection misses, never as a
//! step in the normal flow.
use serde::{Deserialize, Serialize};

/// Hard cap, like every other persisted collection: a
/// hand-edited settings file can never grow tray memory or
/// the mark layer without limit. A full list evicts the
/// oldest mark when a new one lands.
pub const MAX_RITUAL_MARKS: usize = 256;

/// How close a press must be to the stored position to count
/// as the same slot. Fractions of the game window: a Favours
/// cell is roughly 0.025 wide and 0.044 tall at 1080p, so
/// half a cell each way. Pressing the same item inside that
/// box unmarks it; pressing it further away means the item
/// moved (defer reshuffle) and the mark follows it.
pub const NEAR_DX: f32 = 0.018;
pub const NEAR_DY: f32 = 0.030;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RitualMark {
    /// FNV-1a fingerprint of the normalized copied item text.
    /// Never 0 in a live mark; sanitize drops 0.
    pub fingerprint: u64,
    /// Item name or base, for reference in Settings/logs.
    pub label: String,
    /// Cursor position at mark time, 0..=1 across the game
    /// window, so resolution and window moves keep the X on
    /// the same cell.
    pub x: f32,
    pub y: f32,
}
impl Default for RitualMark {
    fn default() -> Self {
        Self { fingerprint: 0, label: String::new(), x: 0.0, y: 0.0 }
    }
}

/// What one Ctrl+E press did, for the log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RitualMarkOutcome {
    Added,
    Removed,
    Moved,
    /// A different item's mark sat on this slot (the slot was
    /// reused by a new favour) and this press replaced it.
    Replaced,
}

/// Fingerprint of copied item text. Normalization is only
/// whitespace and case: the same item copied twice differs in
/// nothing else, and two different rolls must never collide
/// into one mark. FNV-1a is enough, this is identity for a
/// local mark list, not a security boundary.
pub fn item_fingerprint(item_text: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for line in item_text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>()
            .join(" ").to_lowercase();
        if line.is_empty() { continue; }
        for byte in line.bytes().chain([b'\n']) {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    // 0 is the sanitize-drop sentinel, never a live mark.
    if hash == 0 { 1 } else { hash }
}

fn near(a: &RitualMark, x: f32, y: f32) -> bool {
    (a.x - x).abs() <= NEAR_DX && (a.y - y).abs() <= NEAR_DY
}

/// One Ctrl+E press on an item at (x, y). Same item near its
/// mark unmarks; same item far from its mark moves the mark
/// to the press (deferred item, new slot); a new item takes
/// the slot, replacing any other mark already sitting there
/// so two X's never stack on one cell.
pub fn toggle_mark(marks: &mut Vec<RitualMark>, mark: RitualMark)
    -> RitualMarkOutcome {
    if let Some(pos) = marks.iter()
        .position(|m| m.fingerprint == mark.fingerprint) {
        if near(&marks[pos], mark.x, mark.y) {
            marks.remove(pos);
            return RitualMarkOutcome::Removed;
        }
        // The item moved: the mark follows, and whatever mark
        // sat on the new slot belongs to a favour that is no
        // longer there.
        marks.retain(|m| m.fingerprint == mark.fingerprint
            || !near(m, mark.x, mark.y));
        let pos = marks.iter()
            .position(|m| m.fingerprint == mark.fingerprint)
            .expect("kept by the retain above");
        marks[pos] = mark;
        return RitualMarkOutcome::Moved;
    }
    let replaced = marks.iter().any(|m| near(m, mark.x, mark.y));
    marks.retain(|m| !near(m, mark.x, mark.y));
    marks.push(mark);
    while marks.len() > MAX_RITUAL_MARKS {
        marks.remove(0); // oldest judgment goes first
    }
    if replaced { RitualMarkOutcome::Replaced }
    else { RitualMarkOutcome::Added }
}

/// Persisted marks from a hand-edited settings file: drop
/// impossible coordinates and empty fingerprints, cap the
/// label, keep one mark per item, bound the count.
pub fn sanitize_marks(marks: &mut Vec<RitualMark>) {
    marks.retain(|m| m.fingerprint != 0
        && m.x.is_finite() && (0.0..=1.0).contains(&m.x)
        && m.y.is_finite() && (0.0..=1.0).contains(&m.y));
    let mut seen = std::collections::HashSet::new();
    marks.retain(|m| seen.insert(m.fingerprint));
    for mark in marks.iter_mut() {
        if mark.label.len() > 128 {
            mark.label = mark.label.chars().take(128).collect();
        }
        mark.label.shrink_to_fit();
    }
    marks.truncate(MAX_RITUAL_MARKS);
    marks.shrink_to_fit();
}

/// Cursor inside the game window as 0..=1 fractions, or None
/// when the press landed outside it (no mark on the desktop).
pub fn relative_position(cursor: (i32, i32),
                         rect: (i32, i32, i32, i32))
    -> Option<(f32, f32)> {
    let (left, top, right, bottom) = rect;
    let (w, h) = (right - left, bottom - top);
    if w <= 0 || h <= 0 { return None; }
    let x = (cursor.0 - left) as f32 / w as f32;
    let y = (cursor.1 - top) as f32 / h as f32;
    if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
        Some((x, y))
    } else { None }
}

/// Reroll replaces the board: every non-deferred favour is a
/// new item, so yesterday's trash judgments must not sit on
/// items nobody has judged. Clears all marks and reports how
/// many went, for the log. The caller persists settings after
/// this, exactly like a toggle.
pub fn clear_marks_on_reroll(marks: &mut Vec<RitualMark>) -> usize {
    let cleared = marks.len();
    marks.clear();
    marks.shrink_to_fit();
    cleared
}

/// Estimated Favours panel rectangle, as fractions of the
/// game window. Detection estimates it; click zones for the
/// reroll/close/offer buttons derive from it, so it only
/// needs to be close, never pixel exact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Which part of the Favours panel a click landed on, in
/// panel-relative terms. Only Reroll changes the marks;
/// Close and Offer just hide the layer (the panel is going
/// away); Defer and everything else leave marks alone,
/// because buying or deferring one item must never wipe the
/// judgments on the rest of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelZone {
    Reroll,
    Close,
    Offer,
    Defer,
    Other,
}

/// Classify a click given as fractions of the game window
/// against the estimated panel rect. Zones come from the
/// reference screenshot (524x582 panel crop): reroll hourglass
/// top right of the tribute bar, defer mirror image top left,
/// close X in the top right corner, Offer button bottom
/// center. Zones are generous because the rect is estimated,
/// but they never overlap the item grid.
pub fn panel_zone(panel: PanelRect, x: f32, y: f32) -> PanelZone {
    if panel.w <= 0.0 || panel.h <= 0.0 { return PanelZone::Other; }
    let px = (x - panel.x) / panel.w;
    let py = (y - panel.y) / panel.h;
    if (0.925..=1.0).contains(&px) && (0.0..=0.085).contains(&py) {
        PanelZone::Close
    } else if (0.795..=0.905).contains(&px)
        && (0.09..=0.18).contains(&py) {
        PanelZone::Reroll
    } else if (0.095..=0.205).contains(&px)
        && (0.09..=0.18).contains(&py) {
        PanelZone::Defer
    } else if (0.30..=0.70).contains(&px)
        && (0.93..=1.0).contains(&py) {
        PanelZone::Offer
    } else {
        PanelZone::Other
    }
}

/// One sampled zone of a candidate panel: fractions of
/// gold-ish and dark pixels plus mean brightness. The three
/// signals together are the panel's fingerprint; any one
/// alone occurs all over a map.
#[derive(Default, Clone, Copy)]
struct ZoneStats {
    gold: f32,
    dark: f32,
    mean: f32,
}

/// Sample a panel-relative zone from a BGRA buffer (the byte
/// order a 32bpp BitBlt capture produces: blue, green, red,
/// alpha). Strided sampling keeps a 4K probe at a few
/// thousand pixel reads, never a full frame scan.
fn zone_stats(pixels: &[u8], width: usize, height: usize,
              panel: PanelRect, zone: (f32, f32, f32, f32))
    -> ZoneStats {
    let step = (width.min(height) / 240).max(2);
    let x0 = ((panel.x + zone.0 * panel.w) * width as f32)
        .max(0.0) as usize;
    let x1 = (((panel.x + zone.1 * panel.w) * width as f32)
        as usize).min(width);
    let y0 = ((panel.y + zone.2 * panel.h) * height as f32)
        .max(0.0) as usize;
    let y1 = (((panel.y + zone.3 * panel.h) * height as f32)
        as usize).min(height);
    let (mut n, mut gold, mut dark, mut sum) = (0u32, 0u32, 0u32, 0u64);
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let i = (y * width + x) * 4;
            if i + 2 < pixels.len() {
                let (b, g, r) = (pixels[i] as u32,
                    pixels[i + 1] as u32, pixels[i + 2] as u32);
                // Parchment-gold banner and candlelight:
                // warm, red well above blue.
                if r > 115 && g > 75 && r > b + 35 && g > b + 15 {
                    gold += 1;
                }
                if r + g + b < 100 { dark += 1; }
                sum += (r + g + b) as u64;
                n += 1;
            }
            x += step;
        }
        y += step;
    }
    if n == 0 { return ZoneStats::default(); }
    ZoneStats {
        gold: gold as f32 / n as f32,
        dark: dark as f32 / n as f32,
        mean: sum as f32 / n as f32 / 3.0,
    }
}

/// Detect the Ritual Favours panel in one captured game
/// frame (BGRA, top-down rows), returning its estimated
/// rect as window fractions, or None when the panel is not
/// convincingly there. The panel is centered and its size
/// follows resolution and UI scale, so candidate heights and
/// aspect ratios around the reference panel (524x582, aspect
/// ~0.90) are scored and the best must pass every signal:
/// gold FAVOURS banner at top center, black tribute bar
/// under it, and the dark item grid filling the middle.
/// Thresholds sit well below the reference screenshot's
/// measured values (banner gold 0.72, tribute dark 0.79,
/// grid dark 0.88) to leave room for scale and hover
/// tooltips, and well above what a map produces in those
/// exact zones at once. Visual detection can still miss at
/// unusual UI scales; that is what the manual override is
/// for, and a miss only hides marks, it never deletes them.
pub fn detect_favours_panel(pixels: &[u8], width: usize,
                            height: usize) -> Option<PanelRect> {
    if width < 320 || height < 240
        || pixels.len() < width.saturating_mul(height)
            .saturating_mul(4) {
        return None;
    }
    let mut best: Option<(f32, PanelRect)> = None;
    for height_frac in [0.76f32, 0.82, 0.88, 0.93, 0.98] {
        for aspect in [0.84f32, 0.90, 0.96] {
            let panel_h = height_frac;
            let panel_w = height_frac * height as f32 * aspect
                / width as f32;
            if panel_w > 0.99 { continue; }
            for top_share in [0.5f32, 0.25] {
                let panel = PanelRect {
                    x: (1.0 - panel_w) / 2.0,
                    y: (1.0 - panel_h) * top_share,
                    w: panel_w,
                    h: panel_h,
                };
                let banner = zone_stats(pixels, width, height,
                    panel, (0.36, 0.64, 0.03, 0.075));
                if banner.gold < 0.32 { continue; }
                let tribute = zone_stats(pixels, width, height,
                    panel, (0.25, 0.75, 0.095, 0.165));
                if tribute.dark < 0.58 || tribute.mean > 52.0 {
                    continue;
                }
                let grid = zone_stats(pixels, width, height,
                    panel, (0.08, 0.92, 0.20, 0.82));
                if grid.dark < 0.62 || grid.mean > 52.0 {
                    continue;
                }
                // Candlelight in both bottom corners is a
                // bonus signal, never a requirement: item art
                // and tooltips can cover one side.
                let candles = zone_stats(pixels, width, height,
                    panel, (0.0, 0.08, 0.82, 0.95)).gold
                    + zone_stats(pixels, width, height,
                        panel, (0.92, 1.0, 0.82, 0.95)).gold;
                // A smaller candidate nested inside the real
                // panel also passes every zone, with purer
                // signal fractions, so prefer the largest
                // panel that still passes: its rect is the
                // one the click zones must derive from.
                let score = banner.gold + tribute.dark
                    + grid.dark + candles * 0.25
                    + height_frac * 0.6
                    // The panel is centered; a top-shifted
                    // candidate must win on signals, not on
                    // sitting tighter over the banner.
                    + if top_share == 0.5 { 0.03 } else { 0.0 };
                if best.map_or(true, |(s, _)| score > s) {
                    best = Some((score, panel));
                }
            }
        }
    }
    best.map(|(_, panel)| panel)
}

/// Consecutive agreeing probe samples before the panel
/// counts as opened or closed. Two at the probe's ~650ms
/// cadence means the layer reacts in about a second, and a
/// single tooltip-covered or half-animated frame can never
/// flicker it.
pub const PANEL_DEBOUNCE_SAMPLES: u8 = 2;

/// Debounced panel open/closed state for the probe thread.
/// Feed one detection result per sample; Some(true/false)
/// comes back exactly once per real transition.
#[derive(Debug, Default, Clone, Copy)]
pub struct PanelDebounce {
    open: bool,
    streak: u8,
}

impl PanelDebounce {
    pub fn is_open(&self) -> bool { self.open }

    pub fn observe(&mut self, present: bool) -> Option<bool> {
        if present == self.open {
            self.streak = 0;
            return None;
        }
        self.streak += 1;
        if self.streak >= PANEL_DEBOUNCE_SAMPLES {
            self.open = present;
            self.streak = 0;
            Some(present)
        } else {
            None
        }
    }

    /// Forget the panel without a transition, for when the
    /// probe stops running (no marks, layer off) and its
    /// next run must re-detect from scratch.
    pub fn reset(&mut self) {
        self.open = false;
        self.streak = 0;
    }
}

/// Mark layer visibility: automatic from the detected
/// panel, with a manual override that lasts only until the
/// next panel transition. Marking an item forces the layer
/// on at once (the X just stamped must be visible even if
/// detection is a sample behind), Esc forces it off (the
/// game closes the menu on the same press), and
/// Ctrl+Shift+E flips whatever is currently effective.
/// None of these is needed in the normal flow; the panel
/// opening and closing drives everything.
#[derive(Debug, Default, Clone, Copy)]
pub struct MarkLayerVisibility {
    panel_open: bool,
    manual_override: Option<bool>,
}

impl MarkLayerVisibility {
    pub fn visible(&self) -> bool {
        self.manual_override.unwrap_or(self.panel_open)
    }

    pub fn panel_open(&self) -> bool { self.panel_open }

    /// The probe saw the panel open or close: automatic
    /// control resumes and any override expires.
    pub fn on_panel_transition(&mut self, open: bool) {
        self.panel_open = open;
        self.manual_override = None;
    }

    pub fn on_mark(&mut self) {
        self.manual_override = Some(true);
    }

    pub fn on_escape(&mut self) {
        self.manual_override = Some(false);
    }

    pub fn manual_toggle(&mut self) {
        self.manual_override = Some(!self.visible());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(fingerprint: u64, x: f32, y: f32) -> RitualMark {
        RitualMark { fingerprint, label: format!("item {fingerprint}"),
            x, y }
    }

    #[test] fn fingerprint_stable_and_roll_sensitive() {
        let a = "Item Class: Rings\nRarity: Rare\nBehemoth Gyre\n+40% to Fire Resistance";
        // Same item, clipboard whitespace/case noise only.
        let b = "item class: rings\n  Rarity:   Rare\nBehemoth Gyre\n+40% to Fire Resistance\n";
        assert_eq!(item_fingerprint(a), item_fingerprint(b));
        // A different roll is a different item, never one mark.
        let c = a.replace("+40%", "+41%");
        assert_ne!(item_fingerprint(a), item_fingerprint(&c));
        assert_ne!(item_fingerprint(a), 0);
    }

    #[test] fn toggle_adds_then_same_item_near_removes() {
        let mut marks = Vec::new();
        assert_eq!(toggle_mark(&mut marks, mark(7, 0.30, 0.40)),
            RitualMarkOutcome::Added);
        assert_eq!(marks.len(), 1);
        // Same item, cursor a few pixels off inside the cell.
        assert_eq!(toggle_mark(&mut marks, mark(7, 0.31, 0.42)),
            RitualMarkOutcome::Removed);
        assert!(marks.is_empty());
    }

    #[test] fn same_item_far_moves_mark_instead_of_unmarking() {
        // Deferred item returns in another slot: Ctrl+E there
        // is the user pointing at their mark, not unmarking.
        let mut marks = vec![mark(7, 0.30, 0.40), mark(9, 0.60, 0.40)];
        assert_eq!(toggle_mark(&mut marks, mark(7, 0.60, 0.40)),
            RitualMarkOutcome::Moved);
        assert_eq!(marks.len(), 1, "slot occupant replaced");
        assert_eq!(marks[0].fingerprint, 7);
        assert_eq!((marks[0].x, marks[0].y), (0.60, 0.40));
    }

    #[test] fn new_item_replaces_mark_on_reused_slot() {
        let mut marks = vec![mark(7, 0.30, 0.40)];
        assert_eq!(toggle_mark(&mut marks, mark(8, 0.305, 0.41)),
            RitualMarkOutcome::Replaced);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].fingerprint, 8);
    }

    #[test] fn cap_evicts_oldest() {
        let mut marks: Vec<RitualMark> = (0..MAX_RITUAL_MARKS as u64)
            .map(|i| mark(i + 1, (i % 16) as f32 / 16.0,
                (i / 16) as f32 / 16.0)).collect();
        // Far corner press, no near replacement: pure cap path.
        toggle_mark(&mut marks, mark(9999, 0.99, 0.99));
        assert_eq!(marks.len(), MAX_RITUAL_MARKS);
        assert!(!marks.iter().any(|m| m.fingerprint == 1),
            "oldest evicted");
        assert!(marks.iter().any(|m| m.fingerprint == 9999));
    }

    #[test] fn sanitize_drops_impossible_marks() {
        let mut marks = vec![
            mark(1, 0.5, 0.5),
            mark(0, 0.5, 0.5),              // empty fingerprint
            mark(2, 1.5, 0.5),              // outside the window
            mark(3, f32::NAN, 0.5),
            mark(1, 0.6, 0.6),              // duplicate item
            RitualMark { label: "x".repeat(500),
                ..mark(4, 0.1, 0.1) },
        ];
        sanitize_marks(&mut marks);
        assert_eq!(marks.iter().map(|m| m.fingerprint)
            .collect::<Vec<_>>(), vec![1, 4]);
        assert!(marks[1].label.len() <= 128);
    }

    #[test] fn relative_position_inside_only() {
        let rect = (100, 50, 2020, 1130);
        assert_eq!(relative_position((100, 50), rect), Some((0.0, 0.0)));
        assert_eq!(relative_position((1060, 590), rect),
            Some((0.5, 0.5)));
        assert_eq!(relative_position((99, 590), rect), None);
        assert_eq!(relative_position((1060, 2000), rect), None);
        assert_eq!(relative_position((0, 0), (0, 0, 0, 0)), None);
    }

    // Synthetic BGRA frame helpers: paint like the reference
    // screenshot, at a chosen panel size over a map backdrop.
    fn paint(buf: &mut [u8], w: usize, h: usize,
             rect: (f32, f32, f32, f32), rgb: (u8, u8, u8)) {
        let x0 = (rect.0 * w as f32) as usize;
        let x1 = ((rect.0 + rect.2) * w as f32) as usize;
        let y0 = (rect.1 * h as f32) as usize;
        let y1 = ((rect.1 + rect.3) * h as f32) as usize;
        for y in y0..y1.min(h) {
            for x in x0..x1.min(w) {
                let i = (y * w + x) * 4;
                buf[i] = rgb.2; buf[i + 1] = rgb.1;
                buf[i + 2] = rgb.0; buf[i + 3] = 255;
            }
        }
    }

    fn map_frame(w: usize, h: usize, dark: bool) -> Vec<u8> {
        let mut buf = vec![0u8; w * h * 4];
        // Colorful, varied backdrop: gradient ground, bright
        // patches, a gold-ish blob nowhere near banner shape.
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let (r, g, b) = if dark {
                    (12 + (x * 20 / w) as u8, 14, 22)
                } else {
                    ((60 + x * 140 / w) as u8,
                     (90 + y * 100 / h) as u8, 70)
                };
                buf[i] = b; buf[i + 1] = g; buf[i + 2] = r;
                buf[i + 3] = 255;
            }
        }
        paint(&mut buf, w, h, (0.05, 0.55, 0.18, 0.25),
            (190, 150, 70));
        paint(&mut buf, w, h, (0.78, 0.08, 0.15, 0.20),
            (200, 60, 50));
        buf
    }

    fn panel_frame(w: usize, h: usize, height_frac: f32)
        -> (Vec<u8>, PanelRect) {
        let mut buf = map_frame(w, h, false);
        let panel_w = height_frac * h as f32 * 0.90 / w as f32;
        let panel = PanelRect { x: (1.0 - panel_w) / 2.0,
            y: (1.0 - height_frac) / 2.0, w: panel_w,
            h: height_frac };
        let zone = |zx: f32, zy: f32, zw: f32, zh: f32|
            (panel.x + zx * panel.w, panel.y + zy * panel.h,
             zw * panel.w, zh * panel.h);
        // Dark panel body, gold banner, black tribute bar,
        // dark blue grid with a few bright item blobs, and
        // candlelight in the bottom corners.
        paint(&mut buf, w, h, (panel.x, panel.y, panel.w, panel.h),
            (16, 12, 18));
        paint(&mut buf, w, h, zone(0.33, 0.02, 0.34, 0.065),
            (216, 182, 120));
        paint(&mut buf, w, h, zone(0.22, 0.09, 0.56, 0.085),
            (4, 4, 4));
        paint(&mut buf, w, h, zone(0.07, 0.19, 0.86, 0.65),
            (8, 8, 24));
        paint(&mut buf, w, h, zone(0.10, 0.22, 0.10, 0.14),
            (150, 90, 60));
        paint(&mut buf, w, h, zone(0.30, 0.45, 0.08, 0.12),
            (170, 170, 180));
        paint(&mut buf, w, h, zone(0.0, 0.82, 0.07, 0.15),
            (220, 160, 80));
        paint(&mut buf, w, h, zone(0.93, 0.82, 0.07, 0.15),
            (220, 160, 80));
        (buf, panel)
    }

    #[test] fn detects_panel_at_several_scales() {
        for (w, h, frac) in [(1920, 1080, 0.93), (1920, 1080, 0.82),
                              (2560, 1080, 0.93), (1366, 768, 0.88)] {
            let (buf, want) = panel_frame(w, h, frac);
            let got = detect_favours_panel(&buf, w, h)
                .unwrap_or_else(|| panic!(
                    "panel missed at {w}x{h} frac {frac}"));
            assert!((got.x - want.x).abs() < 0.03
                && (got.y - want.y).abs() < 0.04
                && (got.w - want.w).abs() < 0.04
                && (got.h - want.h).abs() < 0.07,
                "{w}x{h} frac {frac}: got {got:?} want {want:?}");
        }
    }

    #[test] fn map_frames_do_not_detect() {
        // Bright map and dark cave alike: no banner over a
        // tribute bar over a grid, no detection.
        for dark in [false, true] {
            let buf = map_frame(1920, 1080, dark);
            assert_eq!(detect_favours_panel(&buf, 1920, 1080),
                None, "dark={dark}");
        }
        // Gold banner shape alone over a bright map is not
        // the panel: tribute and grid signals must agree.
        let (mut buf, panel) = panel_frame(1920, 1080, 0.93);
        paint(&mut buf, 1920, 1080,
            (panel.x, panel.y + 0.09 * panel.h,
             panel.w, 0.75 * panel.h), (120, 140, 90));
        assert_eq!(detect_favours_panel(&buf, 1920, 1080), None);
        // Truncated or tiny buffers never detect.
        assert_eq!(detect_favours_panel(&buf[..100], 1920, 1080),
            None);
        assert_eq!(detect_favours_panel(&buf, 100, 100), None);
    }

    #[test] fn debounce_needs_two_agreeing_samples() {
        let mut d = PanelDebounce::default();
        assert_eq!(d.observe(true), None);
        assert!(!d.is_open());
        // A flicker back resets the streak.
        assert_eq!(d.observe(false), None);
        assert_eq!(d.observe(true), None);
        assert_eq!(d.observe(true), Some(true));
        assert!(d.is_open());
        assert_eq!(d.observe(true), None, "no repeat event");
        // One tooltip-covered frame cannot close it.
        assert_eq!(d.observe(false), None);
        assert_eq!(d.observe(true), None);
        assert_eq!(d.observe(false), None);
        assert_eq!(d.observe(false), Some(false));
        assert!(!d.is_open());
        d.observe(true);
        d.reset();
        assert_eq!(d.observe(true), None, "reset restarts streak");
    }

    #[test] fn panel_zones_from_estimated_rect() {
        let panel = PanelRect { x: 0.27, y: 0.035, w: 0.46, h: 0.93 };
        let at = |px: f32, py: f32|
            (panel.x + px * panel.w, panel.y + py * panel.h);
        let (x, y) = at(0.85, 0.135);
        assert_eq!(panel_zone(panel, x, y), PanelZone::Reroll);
        let (x, y) = at(0.96, 0.045);
        assert_eq!(panel_zone(panel, x, y), PanelZone::Close);
        let (x, y) = at(0.50, 0.965);
        assert_eq!(panel_zone(panel, x, y), PanelZone::Offer);
        let (x, y) = at(0.15, 0.135);
        assert_eq!(panel_zone(panel, x, y), PanelZone::Defer);
        // Grid clicks (buying an item) and clicks outside the
        // panel never touch the marks.
        let (x, y) = at(0.50, 0.50);
        assert_eq!(panel_zone(panel, x, y), PanelZone::Other);
        assert_eq!(panel_zone(panel, 0.05, 0.50), PanelZone::Other);
    }

    #[test] fn reroll_clear_persists_as_empty_marks() {
        let mut marks = vec![mark(7, 0.30, 0.40), mark(9, 0.60, 0.40)];
        assert_eq!(clear_marks_on_reroll(&mut marks), 2);
        assert!(marks.is_empty());
        // What settings.json then holds: an empty list that
        // loads back empty, so the rerolled board stays clean
        // across a restart too.
        let saved = serde_json::to_string(&marks).unwrap();
        let loaded: Vec<RitualMark> =
            serde_json::from_str(&saved).unwrap();
        assert!(loaded.is_empty());
        assert_eq!(clear_marks_on_reroll(&mut marks), 0);
    }

    #[test] fn layer_visibility_follows_panel_with_override() {
        let mut layer = MarkLayerVisibility::default();
        assert!(!layer.visible(), "starts hidden");
        layer.on_panel_transition(true);
        assert!(layer.visible(), "panel opens, marks show");
        layer.on_panel_transition(false);
        assert!(!layer.visible(), "panel closes, marks hide");
        // Manual override holds until the next transition.
        layer.manual_toggle();
        assert!(layer.visible());
        layer.on_panel_transition(true);
        assert!(layer.visible());
        layer.manual_toggle();
        assert!(!layer.visible(), "forced off while open");
        layer.on_panel_transition(false);
        layer.on_panel_transition(true);
        assert!(layer.visible(), "override expired, auto again");
        // Esc hides at once; marking shows at once.
        layer.on_escape();
        assert!(!layer.visible());
        layer.on_mark();
        assert!(layer.visible());
    }
}
