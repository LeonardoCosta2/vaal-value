//! Ritual Favours trash marks. The Favours grid is mostly
//! junk, and re-price-checking an item already judged is the
//! waste this removes: Ctrl+E stamps a big X over the hovered
//! item, Ctrl+E on the same item again takes it off. A mark is
//! the item identity (a fingerprint of its copied text) plus
//! where it sat, as fractions of the game window, so a deferred
//! item that comes back in another slot is still the same mark
//! and pressing Ctrl+E on it there moves the X instead of
//! silently unmarking it. Marks persist in settings.json.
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
}
