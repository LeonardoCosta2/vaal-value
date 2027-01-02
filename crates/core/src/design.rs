//! Design constants extracted value by value from the approved
//! pre-settings reference `vaal-value-overlay-original.html`.
//! Every margin, padding, gap, line height and font size in the
//! overlay comes from here. No eyeballing, no egui default spacing:
//! the overlay sets item_spacing to zero everywhere and adds space
//! explicitly from these constants. Mapping table:
//! docs/design-fidelity.md (CSS selector to Rust constant).
//!
//! Leonardo later rules kept on top of the reference: single column
//! listings below modifiers (not the HTML side grid), X close slot
//! in the header, fixed beside inventory, currency name for every
//! non-Divine currency, checked age in the item meta. The HTML
//! max-width 640px media query is intentionally not applied: at the
//! 512 logical overlay width the meta column and all price columns
//! stay visible per those later rules.

pub type Rgb = (u8, u8, u8);

// .app
pub const APP_BG: Rgb = (0x1d, 0x26, 0x33); // redesign aprovado Leonardo 2026-12-26
pub const APP_TEXT: Rgb = (0xe0, 0xe3, 0xea);
pub const APP_BORDER: Rgb = (0x4a, 0x3f, 0x28); // moldura dourada mockup aprovado
pub const SELECTION_PURPLE: Rgb = (0xa1, 0x6b, 0xea); // roxo só selecionado
pub const SURFACE_SECONDARY: Rgb = (0x22, 0x2d, 0x3b);
pub const RESULTS_BG: Rgb = (0x1a, 0x23, 0x2f); // banda resultados mockup
pub const FIELD_BG: Rgb = (0x18, 0x21, 0x2d);
pub const APP_BORDER_WIDTH: f32 = 1.0;
pub const APP_RADIUS: f32 = 0.0; // square corners
/// Leonardo reverted the v0.1.77 extra weight: body text is
/// Alegreya SC Regular 400 again.
pub const FONT_FAMILY: &str = "AlegreyaSCRegular";
/// Bold role at Bold 700 again.
pub const FONT_BOLD: &str = "AlegreyaSCBold";
/// Extra-bold role at ExtraBold 800 again.
pub const FONT_XBOLD: &str = "AlegreyaSCExtraBold";
/// Cinzel numerals (Leonardo 2026-12-26): Alegreya SC digits
/// are old style and read fallen beside the small caps. These
/// embedded subsets carry only digits and numeric signs, and
/// sit first in every font family chain, so every number in
/// overlay, settings, quick view, currency and Verisium uses
/// Cinzel while letters stay Alegreya SC. Every number uses
/// the same SemiBold 600 weight (Leonardo 2026-12-26), whatever
/// weight the surrounding Alegreya letters use.
pub const FONT_NUMBERS: &str = "VaalNumeralsSemiBold";
/// Parenthetical listing conversion only (Leonardo option B
/// 2026-12-27): Inter Medium 500 for the parentheses and
/// everything inside them, digits included. The price before
/// it keeps Cinzel numerals and Alegreya SC letters. The
/// embedded subset carries only conversion glyphs.
pub const FONT_CONVERSION: &str = "InterMediumConversion";
/// Conversion stays visibly subordinate to the listing
/// price (Leonardo 2026-12-27 screenshot): smaller and
/// muted, while Inter Medium option B keeps it legible.
pub const CONVERSION_FONT_SIZE: f32 = 10.5;
pub const CONVERSION_COLOR: Rgb = (0x93, 0xa0, 0xb4);
pub const CONVERSION_GAP: f32 = 7.0;
/// Letter spacing for readable small-caps text (Leonardo
/// v0.1.78): the Dark Route screenshot read cramped at zero.
pub const LETTER_SPACING_EM: f32 = 0.04;
/// EE2-like button corner radius (Leonardo v0.1.76).
pub const BUTTON_RADIUS: f32 = 4.0;
/// Suggested price: currency image plus number only, no currency
/// name, number sized proportionally to the image (Leonardo).
pub const SUGGESTED_ICON_SIZE: f32 = 25.0;
pub const SUGGESTED_FONT_SIZE: f32 = 25.0;
/// Suggested column is one fixed slot beside the item text
/// (Leonardo 2026-12-25): big price, Quick/Fair below it on
/// one line, and the item name/info can never break into it.
pub const SUGGESTED_WIDTH: f32 = 118.0;
/// Verisium redesign (Leonardo approved 2026-12-31): official
/// Expedition/Verisium art above the centered title, reward
/// cards, best card with a dark-green BEST PICK pill overlapping
/// its top edge, white text legible inside, price as currency
/// image plus number only, both center-aligned on one height.
pub const VERISIUM_TITLE_ICON: f32 = 64.0;
pub const VERISIUM_TITLE_GAP: f32 = 12.0;
pub const VERISIUM_ROW_ICON: f32 = 34.0;
pub const VERISIUM_PRICE_ICON: f32 = 26.0;
pub const VERISIUM_PRICE_FONT: f32 = 26.0;
pub const VERISIUM_PRICE_GAP: f32 = 8.0;
pub const VERISIUM_CARD_BG: Rgb = (0x18, 0x23, 0x31);
pub const VERISIUM_CARD_RADIUS: f32 = 7.0;
pub const VERISIUM_BEST_CARD_BG: Rgb = (0x1e, 0x2b, 0x3a);
pub const VERISIUM_BEST_CARD_BORDER: Rgb = (0x3f, 0x8a, 0x5c);
pub const VERISIUM_BEST_CARD_RADIUS: f32 = 7.0;
pub const VERISIUM_BEST_PICK_BG: Rgb = (0x1f, 0x7a, 0x3a);
pub const VERISIUM_BEST_PICK_H: f32 = 20.0;
pub const VERISIUM_BEST_PICK_PAD_X: f32 = 12.0;
pub const VERISIUM_BEST_PICK_LEFT: f32 = 16.0;
/// Exact reward-card heights (Leonardo 2026-12-25 screenshot:
/// one Masterwork Rune card stretched the full overlay height).
/// A card is one row only, icon plus vertical padding, never
/// the scroll viewport height.
pub const VERISIUM_CARD_PAD: f32 = 18.0;
pub const VERISIUM_BEST_CARD_PAD: f32 = 21.0;
pub const VERISIUM_CARD_H: f32 = VERISIUM_ROW_ICON + VERISIUM_CARD_PAD * 2.0;
pub const VERISIUM_BEST_CARD_H: f32 = VERISIUM_ROW_ICON + VERISIUM_BEST_CARD_PAD * 2.0;
pub const VERISIUM_LIST_GAP: f32 = 10.0;
pub const VERISIUM_PRICE_NAME_SIZE: f32 = 11.0;
/// Equal list margins on both sides (Leonardo 2026-12-27:
/// the card read decentralized and glued to the right edge).
/// The capture-position strip lives inside the left margin,
/// so it never pushes the card off center.
pub const VERISIUM_LIST_PAD_X: f32 = 17.0;
pub const VERISIUM_STRIP_CENTER_X: f32 = VERISIUM_LIST_PAD_X / 2.0;
/// Room above the best card inside the scroll clip: badge
/// overlap plus breathing, so BEST PICK is never cut by
/// the list viewport top.
pub const VERISIUM_BADGE_ROOM: f32 = VERISIUM_BEST_PICK_H / 2.0 + 4.0;
pub const VERISIUM_NAME_ICON_GAP: f32 = 10.0;
pub const VERISIUM_NAME_PRICE_GAP: f32 = 12.0;
pub const VERISIUM_NAME_MAX_SIZE: f32 = 17.0;
pub const VERISIUM_NAME_MIN_SIZE: f32 = 13.0;
pub const VERISIUM_NAME_WRAP_SIZE: f32 = 14.0;
/// Card geometry inside the overlay: left margin, card
/// width and right margin, margins always equal.
pub fn verisium_card_geometry(total_w: f32) -> (f32, f32, f32) {
    let card_w = (total_w - VERISIUM_LIST_PAD_X * 2.0).max(0.0);
    (VERISIUM_LIST_PAD_X, card_w, VERISIUM_LIST_PAD_X)
}
/// Name column left after the reward icon and the real
/// measured price, never a fixed price reserve that
/// truncates long rune names.
pub fn verisium_name_width(inner_w: f32, has_icon: bool,
                           price_w: f32) -> f32 {
    let icon_w = if has_icon {
        VERISIUM_ROW_ICON + VERISIUM_NAME_ICON_GAP
    } else { 0.0 };
    (inner_w - icon_w - VERISIUM_NAME_PRICE_GAP - price_w).max(60.0)
}
/// Card height from the real measured name and price:
/// a wrapped long name grows the card instead of being
/// cut, a short name keeps the compact one-row card.
pub fn verisium_card_height(best: bool, name_h: f32,
                            price_h: f32) -> f32 {
    let pad = if best { VERISIUM_BEST_CARD_PAD }
        else { VERISIUM_CARD_PAD };
    pad * 2.0 + VERISIUM_ROW_ICON.max(name_h).max(price_h)
}
/// Exact height of the reward list content from measured
/// card heights, badge room and gaps included.
pub fn verisium_content_height_cards(cards: &[(bool, f32)]) -> f32 {
    cards.iter().map(|(best, card_h)| {
        card_h + if *best { VERISIUM_BADGE_ROOM } else { 0.0 }
            + VERISIUM_LIST_GAP
    }).sum()
}
/// Exact height of the reward list content, badge overlap
/// room and gaps included. One reward is one short list
/// anchored under the stage pills, never a full-height
/// viewport that centers the card in empty space
/// (Leonardo 2026-12-27 screenshot).
pub fn verisium_content_height(best_flags: &[bool]) -> f32 {
    let cards: Vec<(bool, f32)> = best_flags.iter().map(|best| {
        (*best, if *best { VERISIUM_BEST_CARD_H }
         else { VERISIUM_CARD_H })
    }).collect();
    verisium_content_height_cards(&cards)
}
/// List viewport: content height when it fits, available
/// height with internal scroll only when it does not.
pub fn verisium_list_height(content_h: f32, available_h: f32) -> f32 {
    content_h.min(available_h.max(0.0))
}
/// Capture-position strip only earns its width when at
/// least two priced lines can be compared on it. A single
/// reward gets the full card width and no stray line.
pub fn verisium_strip_visible(positioned_count: usize) -> bool {
    positioned_count >= 2
}
/// Compact waystone pseudo grid: two columns of stat cards,
/// explicit mods collapsed behind one expandable row, so the
/// price list stays visible without scrolling the overlay.
pub const WAYSTONE_STAT_COLS: usize = 2;
pub const WAYSTONE_STAT_GAP: f32 = 7.0;
pub const WAYSTONE_STAT_CARD_H: f32 = 42.0;
pub const WAYSTONE_MODS_SCROLL_H: f32 = 300.0;
/// Short waystone pseudo label for the two-column cards:
/// "Waystone Drop Chance: 135%" reads "Drop Chance 135%" and
/// "Monster Effectiveness: 47%" reads "Effectiveness 47%", so
/// every card fits one line beside its Min input.
pub fn waystone_stat_short_label(label: &str) -> String {
    if let Some(count) = label.strip_suffix(" Modifiers") {
        if count.chars().all(|c| c.is_ascii_digit()) {
            return format!("Modifier Count {count}");
        }
    }
    label.replace("Waystone Drop Chance:", "Drop Chance")
        .replace("Monster Effectiveness:", "Effectiveness")
        .replace("Monster Pack Size:", "Pack Size")
        .replace(':', "")
}
/// Alegreya SC line height, closest OFL small-caps to PoE Fontin
/// SmallCaps, whose redistribution licence is not clear.
/// Every text run sets this explicitly except .meta (1.5).
pub const LINE_HEIGHT_NORMAL: f32 = 1.21;
/// Reference overlay logical width the fixed grids are solved at.
/// Slightly wider (Leonardo 2026-12-26): 480 still truncated
/// long mod names on the compact one-line rows, 500 gives the
/// text column room without turning the overlay into a panel.
pub const DESIGN_WIDTH: f32 = 500.0;

// .top
pub const TOP_PADDING_Y: f32 = 10.0;
pub const TOP_PADDING_X: f32 = 14.0;
pub const TOP_BG: Rgb = FIELD_BG;
pub const TOP_BORDER_BOTTOM: Rgb = (0x34, 0x40, 0x52);
pub const TOP_FONT_SIZE: f32 = 11.0;
pub const TOP_TEXT: Rgb = (0x92, 0x9e, 0xaf);
pub const TOP_GAP: f32 = 14.0;
pub const TOP_LEFT_GAP: f32 = 9.0;
pub const TOP_ORB_SIZE: f32 = 28.0; // compact option B header (Leonardo 2026-12-26)
pub const LEAGUE_COLOR: Rgb = (0xd9, 0xb4, 0x4a);
pub const LEAGUE_FONT_SIZE: f32 = 12.0; // weight 800
pub const RATE_GAP: f32 = 6.0;
pub const RATE_VALUE_COLOR: Rgb = (0xff, 0xff, 0xff); // .rate b
/// Leonardo later rule: X close slot reserved at the header right.
/// Width 30, height matches the 26px orb row so the bar height
/// stays the reference 10 + 26 + 10.
pub const HEADER_CLOSE_WIDTH: f32 = 30.0;
pub const HEADER_CLOSE_HEIGHT: f32 = 26.0;
pub const HEADER_CLOSE_GAP: f32 = 8.0;

// .item
pub const ITEM_PADDING: f32 = 16.0;
pub const ITEM_BG: Rgb = SURFACE_SECONDARY;
pub const ITEM_GRID_GAP: f32 = 14.0;
/// Compact header art (Leonardo 2026-12-25): smaller area,
/// whole art fitted inside it (zoom cropped the staff top),
/// long name wraps in its own column and never into the
/// fixed Suggested slot. Labels sit on one full-width row
/// under the header, sockets editable. Rune sockets sit
/// inside the item art, positioned by item type like the
/// game (Runeseeker 6 = 2 columns, staff 3 stacked), never
/// as circles in the header labels (Leonardo 2026-12-25).
pub const ITEM_IMG_BOX: f32 = 64.0;
pub const ITEM_IMG_H: f32 = 82.0;
/// Small balls only (Leonardo screenshots 2026-12-25 and
/// 2026-12-30: big circles swallowed the header art).
/// 12px keeps the rune readable without covering the
/// item; the click target stays larger than the drawing.
pub const RUNE_CIRCLE_SIZE: f32 = 12.0;
pub const HEADER_LABEL_ROW_H: f32 = 22.0;
pub const SOCKET_INPUT_WIDTH: f32 = 30.0;
pub const ITEM_IMG_BG: Rgb = (0x14, 0x1c, 0x27);
pub const ITEM_IMG_BORDER: Rgb = (0x3d, 0x4a, 0x5e);
pub const ITEM_NAME_SIZE: f32 = 25.0; // mockup aprovado 2026-12-26
pub const ITEM_NAME_COLOR: Rgb = (0xe8, 0xc7, 0x66);
/// Rarity name colors (Leonardo 2026-12-25): magic darkish
/// blue, normal gray, unique orange-red, rare keeps gold.
pub const MAGIC_NAME_COLOR: Rgb = (0x7f, 0x8f, 0xe8);
pub const NORMAL_NAME_COLOR: Rgb = (0xb8, 0xb8, 0xb8);
pub const UNIQUE_NAME_COLOR: Rgb = (0xe0, 0x7a, 0x2f);
pub fn rarity_name_color(rarity: &str) -> Rgb {
    match rarity {
        "Magic" => MAGIC_NAME_COLOR,
        "Normal" => NORMAL_NAME_COLOR,
        "Unique" => UNIQUE_NAME_COLOR,
        _ => ITEM_NAME_COLOR,
    }
}
pub const GRANTS_MARGIN_TOP: f32 = 2.0;
pub const GRANTS_FONT_SIZE: f32 = 13.0;
pub const GRANTS_COLOR: Rgb = (0x96, 0x91, 0x84);
pub const GRANTS_GAP: f32 = 6.0;
pub const GRANTS_ICON_SIZE: f32 = 18.0;
pub const ITEM_SUB_MARGIN_TOP: f32 = 2.0;
pub const ITEM_SUB_FONT_SIZE: f32 = 12.5;
pub const ITEM_SUB_COLOR: Rgb = (0xae, 0xb9, 0xc8);
/// Header meta separators sit dimmer than the segments
/// (approved mockup 2026-12-30, Brood Song meta).
pub const META_SEP_COLOR: Rgb = (0x5d, 0x6b, 0x80);
/// Item Level gets a light highlight in the header meta
/// (Leonardo approved mockup 2026-12-30): label white bold,
/// number gold and one point larger, no box and no glow.
pub const ITEM_LEVEL_LABEL_COLOR: Rgb = (0xf2, 0xf4, 0xf8);
pub const ITEM_LEVEL_NUMBER_COLOR: Rgb = (0xd9, 0xb6, 0x5a);
pub const ITEM_LEVEL_NUMBER_BUMP: f32 = 1.0;
pub const META_FONT_SIZE: f32 = 11.0;
pub const META_LINE_HEIGHT: f32 = 1.5;
/// .meta is `auto` in the grid; fixed budget for its longest line
/// ("24 valid listings, 3 ignored" plus checked age) at 11px.

// .props / .chip
pub const PROPS_GAP: f32 = 8.0;
pub const CHIP_BG: Rgb = SURFACE_SECONDARY;
pub const CHIP_RADIUS: f32 = 4.0;
pub const CHIP_PADDING_Y: f32 = 5.0;
pub const CHIP_PADDING_X: f32 = 12.0;
pub const CHIP_FONT_SIZE: f32 = 12.5;
pub const CHIP_COLOR: Rgb = (0xc8, 0xcf, 0xdb);
pub const CHIP_VALUE_COLOR: Rgb = (0xff, 0xff, 0xff); // .chip b
pub const CHIP_HOT_COLOR: Rgb = (0xe3, 0xbc, 0x5e);
pub const CHIP_CORRUPT_COLOR: Rgb = (0xff, 0x9a, 0x9a);

// .price
pub const PRICE_PADDING_X: f32 = 14.0;
pub const PRICE_GRID_GAP: f32 = 22.0;
pub const PRICE_SMALL_MARGIN_BOTTOM: f32 = 3.0;
pub const PRICE_MAIN_SIZE: f32 = 30.0; // weight 900
pub const PRICE_MAIN_COLOR: Rgb = (0xff, 0xff, 0xff);
pub const PRICE_SUB_SIZE: f32 = 11.0;
pub const PRICE_SUB_MARGIN_TOP: f32 = 5.0;
pub const PRICE_SUB_STRONG_COLOR: Rgb = (0x9e, 0xe6, 0xae); // .sub b
pub const PRICE_ALT_SIZE: f32 = 17.0; // weight 900
/// .alt columns are `auto`; fixed budget each (icon 20 + gap 5 +
/// amount + non-Divine currency name) so the 1fr main column is
/// solved exactly, never percent widths.
pub const PRICE_ALT_WIDTH: f32 = 70.0;
/// Suggested/Quick/Fair/Patient share ONE baseline grid: same
/// label row, same value row, same sub row heights in all four
/// columns, so no column sits below the main suggested block.
pub const PRICE_LABEL_ROW_H: f32 = 12.0;
pub const PRICE_VALUE_ROW_H: f32 = 25.0;
pub const PRICE_SUB_ROW_H: f32 = 14.0;
pub const PRICE_BLOCK_H: f32 = PRICE_LABEL_ROW_H + PRICE_SMALL_MARGIN_BOTTOM
    + PRICE_VALUE_ROW_H + PRICE_SUB_MARGIN_TOP + PRICE_SUB_ROW_H;

/// Currency page polish (Leonardo approved 2026-12-27,
/// mockup workspace/vaal-design/currency-redesign.html):
/// same overlay language, official item and currency art,
/// bigger art with a discreet frame, main price as the page
/// focus, Best/Bulk/Stock as one bordered section with
/// vertical dividers, listings table breathing. Visual
/// only, no logic, data or calculation changes.
pub const CURRENCY_BG: Rgb = (0x1d, 0x28, 0x36);
pub const CURRENCY_HERO_BG: Rgb = (0x20, 0x2b, 0x39);
pub const CURRENCY_SURFACE: Rgb = (0x18, 0x23, 0x31);
pub const CURRENCY_BORDER: Rgb = (0x34, 0x40, 0x52);
pub const CURRENCY_DIVIDER: Rgb = (0x29, 0x34, 0x46);
pub const CURRENCY_DIVIDER_SOFT: Rgb = (0x2c, 0x37, 0x48);
pub const CURRENCY_SECONDARY: Rgb = (0x92, 0x9e, 0xad);
pub const CURRENCY_RED: Rgb = (0xd8, 0x6b, 0x70);
pub const CURRENCY_HERO_PAD_X: f32 = 18.0;
pub const CURRENCY_HERO_PAD_Y: f32 = 20.0;
pub const CURRENCY_ART_W: f32 = 132.0;
pub const CURRENCY_ART_H: f32 = 104.0;
pub const CURRENCY_ART_BG: Rgb = (0x1a, 0x25, 0x34);
pub const CURRENCY_ART_BORDER: Rgb = CURRENCY_DIVIDER_SOFT;
pub const CURRENCY_ART_IMG_W: f32 = 122.0;
pub const CURRENCY_ART_IMG_H: f32 = 94.0;
pub const CURRENCY_NAME_SIZE: f32 = 27.0;
pub const CURRENCY_CAT_SIZE: f32 = 14.0;
pub const CURRENCY_PRICE_ICON: f32 = 38.0;
pub const CURRENCY_PRICE_FONT: f32 = 47.0;
pub const CURRENCY_PRICE_NAME_SIZE: f32 = 18.0;
pub const CURRENCY_PRICE_GAP: f32 = 10.0;
pub const CURRENCY_SUMMARY_H: f32 = 72.0;
pub const CURRENCY_SUMMARY_LABEL_SIZE: f32 = 13.0;
pub const CURRENCY_SUMMARY_VALUE_SIZE: f32 = 19.0;
pub const CURRENCY_MATCHED_SIZE: f32 = 14.5;
pub const CURRENCY_TABLE_HEAD_H: f32 = 32.0;
pub const CURRENCY_TABLE_HEAD_SIZE: f32 = 13.0;
pub const CURRENCY_ROW_H: f32 = 40.0;
pub const CURRENCY_ROW_FONT: f32 = 14.5;
pub const CURRENCY_ROW_ICON: f32 = 20.0;

// .panel (single column per Leonardo later rule, listings below)
pub const PANEL_PADDING_Y: f32 = 6.0;
pub const PANEL_PADDING_X: f32 = 10.0;
pub const PANEL_BG: Rgb = APP_BG;
pub const PANEL_BORDER: Rgb = (0x34, 0x40, 0x52);
pub const PANEL_HEAD_MIN_HEIGHT: f32 = 24.0;
pub const PANEL_HEAD_MARGIN_BOTTOM: f32 = 4.0;
pub const PANEL_H3_SIZE: f32 = 10.0;
pub const PANEL_H3_LETTER_SPACING_EM: f32 = 0.11;
pub const PANEL_H3_COLOR: Rgb = (0xb3, 0xaf, 0xa3);
pub const TRADE_LINK_BORDER: Rgb = (0x46, 0x56, 0x6c);
pub const TRADE_LINK_BG: Rgb = (0x26, 0x32, 0x44);
pub const TRADE_LINK_COLOR: Rgb = (0xee, 0xf1, 0xf6);
pub const TRADE_LINK_PADDING_Y: f32 = 5.0;
pub const TRADE_LINK_PADDING_X: f32 = 9.0;
pub const TRADE_LINK_FONT_SIZE: f32 = 11.0; // weight 700

// .mod
pub const MOD_GRID_CHECK_COL: f32 = 20.0;
pub const MOD_GRID_INPUT_COL: f32 = 44.0;
pub const MOD_GRID_GAP: f32 = 6.0;
/// Approved larger spacing: 16px between Min and Max.
/// The text column gives up these 8 extra pixels, so long
/// names truncate slightly earlier and hover completes them
/// in the same row height.
pub const MOD_INPUT_GAP: f32 = 16.0;
/// Origin art keeps the size craft icons already use:
/// 14px art inside an 18px slot before the origin label.
pub const ORIGIN_ICON_SIZE: f32 = 14.0;
pub const ORIGIN_ICON_SLOT: f32 = 18.0;
/// Fixed roomy tier column, long mod names never squeeze T1.
pub const MOD_TIER_COL: f32 = 0.0;
/// Respirando padding (Leonardo 2026-12-26 chose it over
/// the tighter options): 5px above and below every mod, so
/// neighbouring mods sit 10px apart and never read glued.
pub const MOD_PADDING_Y: f32 = 9.0; // mockup: linha respirando 9px
/// Extra breathing room below the first modifier hr, so the
/// first mod is not glued to the divider (Leonardo
/// 2026-12-26). First row only, listings move down just this.
pub const FIRST_MOD_TOP_GAP: f32 = 6.0;
/// Light margin-bottom between modifier items (Leonardo v0.1.15),
/// on top of the row padding, so mods breathe without gaps.
/// Compact option B (Leonardo 2026-12-26): one short line
/// per modifier, short origin beside the text, so listings
/// start near the middle of the overlay, with the respirando
/// padding he chose after seeing the options. Padding above
/// and below plus the approved 44 by 26 Min/Max inputs sum
/// to this height.
pub const MOD_ROW_H: f32 = MOD_PADDING_Y * 2.0 + MOD_INPUT_HEIGHT;
/// Approved hybrid option B refined: one 52px row for
/// the whole affix, shared checkbox, stacked mins.
pub const HYBRID_MOD_ROW_H: f32 = 52.0;
/// Stacked hybrid Min and Max boxes, 44 by 18 in the
/// approved 52px row.
pub const HYBRID_MOD_INPUT_HEIGHT: f32 = 18.0;
/// Approved larger vertical breathing between stacked
/// hybrid boxes. Two 18px boxes plus this 6px gap fill the
/// 42px content band, leaving 5px above and below in the
/// 52px row.
pub const HYBRID_MOD_STACK_GAP: f32 = 6.0;
pub const HYBRID_MOD_CONTENT_H: f32 =
    HYBRID_MOD_INPUT_HEIGHT * 2.0 + HYBRID_MOD_STACK_GAP;
/// Input height for a hybrid stack. One or two components
/// keep the approved 18px boxes. Three or more shrink just
/// enough to preserve the 6px gaps inside the same content
/// band, never growing the 52px row.
pub fn hybrid_mod_input_height(members: usize) -> f32 {
    let n = members.max(1) as f32;
    ((HYBRID_MOD_CONTENT_H - HYBRID_MOD_STACK_GAP * (n - 1.0)) / n)
        .min(HYBRID_MOD_INPUT_HEIGHT)
        .max(6.0)
}
/// Compact option C approved 2027-01-02 for the Grand
/// Project case only: one 48px line, truncated text, seals
/// on the right. Scope is deliberately narrow because not
/// every tablet is alike. Only a unique tablet hybrid group
/// with long text qualifies, and only when it is the
/// implicit uses group or a group whose members are all
/// fixed. Normal, magic and rare tablets keep the hybrid
/// row with editable Min and Max, and a unique tablet group
/// with a variable roll keeps Min, Max, tier and origin.
pub const COMPACT_MOD_ROW_H: f32 = 48.0;
pub const COMPACT_MOD_MIN_CHARS: usize = 40;
pub fn compact_tablet_mod_row(unique_tablet: bool,
                              joined_chars: usize,
                              all_fixed: bool,
                              implicit_uses: bool) -> bool {
    unique_tablet
        && joined_chars >= COMPACT_MOD_MIN_CHARS
        && (all_fixed || implicit_uses)
}
/// Range text ("range 33 to 40") sits after Prefix/Suffix, whose
/// colors stay as agreed; the range itself is white-ish, never
/// yellow (Leonardo v0.1.23, Divine value area).
pub const RANGE_COLOR: Rgb = (0xe9, 0xe5, 0xda);
pub const MOD_BORDER_TOP: Rgb = (0x29, 0x34, 0x46);
/// Approved mod hover (Leonardo 2026-12-27, EE2 behaviour):
/// background highlight on the row, and only a name that
/// truncates wraps its remainder onto a second line inside
/// the same row height, hiding origin and tier there. A
/// short name never expands and never hides origin/tier.
pub const MOD_HOVER_BG: Rgb = (0x2c, 0x3a, 0x4d);
pub const MOD_HOVER_BORDER: Rgb = (0x46, 0x57, 0x6e);
pub fn mod_hover_expands(truncated: bool, hovered: bool) -> bool {
    truncated && hovered
}
pub const CHECK_SIZE: f32 = 17.0; // mockup aprovado
pub const CHECK_MARGIN_TOP: f32 = 1.5;
pub const CHECK_FONT_SIZE: f32 = 10.0; // weight 900 glyph
/// Standardized modifier type scale (Leonardo 2026-12-26):
/// 13px mod text in overlay and quick view. The 11px trial
/// read too small, so the size went back to 13.
pub const MOD_FONT_SIZE: f32 = 14.0; // mockup aprovado, lista legivel
pub const MOD_SECONDARY_SIZE: f32 = 11.0;
pub const MOD_LINE_SIZE: f32 = MOD_FONT_SIZE;
/// Default modifier text (Leonardo 2026-12-25): #F5F5F5,
/// replacing the old grayish white. Special origins keep
/// their own colors.
pub const MOD_LINE_COLOR: Rgb = (0xf5, 0xf5, 0xf5);
pub const MOD_VAL_SIZE: f32 = 13.0; // Cinzel SemiBold mockup
/// Every mod stays at 13px, long names truncate on overflow
/// instead of shrinking below their neighbours
/// (Leonardo 2026-12-26).
pub const MOD_FONT_MIN_SIZE: f32 = MOD_FONT_SIZE;
pub const MOD_VAL_COLOR: Rgb = (0xff, 0xff, 0xff);
pub const ORIGIN_SIZE: f32 = 12.0;
pub const ORIGIN_COLOR: Rgb = (0xae, 0xb9, 0xc8);
pub const TIER_FONT_SIZE: f32 = 11.0; // Cinzel SemiBold digit readable
pub const TIER_PADDING_X: f32 = 6.0;
pub const TIER_BG: Rgb = (0xc9, 0x97, 0x1c);
pub const TIER_COLOR: Rgb = (0xff, 0xff, 0xff);
/// Tier labels as agreed: T1 amber filled white text, T2 gold
/// outline, T3 light gray, T4/T5 muted. (fill, text, outline)
pub fn tier_style(tier: u8) -> (Option<Rgb>, Rgb, Option<Rgb>) {
    // Leonardo 2026-12-27: tiers must read apart at a glance,
    // never all solid gold (the redesign flattened them).
    match tier {
        1 => (Some(TIER_BG), TIER_COLOR, None),
        2 => (None, (0xd9, 0xb4, 0x5f), Some((0xc9, 0x97, 0x1c))),
        3 => (None, (0xc7, 0xc3, 0xb7), Some((0x8f, 0x8b, 0x7e))),
        4 => (None, (0x96, 0x91, 0x84), Some((0x5b, 0x5e, 0x6a))),
        _ => (None, (0x76, 0x72, 0x66), Some((0x45, 0x47, 0x50))),
    }
}
/// Origin colors (Leonardo 2026-12-24): Fracturing Orb fractured
/// yellow, Forgemark/Bloodmark (1.0 reforging) red, Essence light
/// blue, Desecrated green, Corrupted red, Rune blue.
pub fn origin_color(origin: &str) -> Rgb {
    match origin {
        "Fractured" | "Fracturing Orb" => (0xf2, 0xc9, 0x4c),
        "Forgemark" | "Bloodmark" => (0xff, 0x6b, 0x6b),
        "Breach" => (0xb4, 0x8a, 0xd9),
        "Desecrated" => (0x7e, 0xe7, 0x87),
        "Essence" => (0x8e, 0xcb, 0xff),
        "Corrupted" => (0xe0, 0x5a, 0x4e),
        "Rune" => (0x7a, 0xb8, 0xd9),
        "Unique" => (0xf0, 0xd4, 0x8a),
        "Crafted" => (0x9f, 0xd8, 0xff),
        "Enchant" => (0xb4, 0x8a, 0xd9),
        "Veiled" => (0x7e, 0xe7, 0x87),
        "Mutated" => (0xd8, 0x7e, 0xe8),
        _ => ORIGIN_COLOR,
    }
}
pub const MOD_INPUT_WIDTH: f32 = 44.0;
pub const MOD_INPUT_HEIGHT: f32 = 26.0; // approved option A Min/Max
pub const MOD_INPUT_BG: Rgb = (0x18, 0x21, 0x2d);
pub const MOD_INPUT_BORDER: Rgb = (0x34, 0x40, 0x52);
pub const MOD_INPUT_COLOR: Rgb = (0xff, 0xff, 0xff);
/// Centers the 15px input galley in the 20px box: egui
/// TextEdit top-aligns its galley inside the margin, so at
/// 1px the numbers sat 2px above the box center (Leonardo
/// 2026-12-26). (20 - 15) / 2 lands them centered.
pub const MOD_INPUT_PADDING_Y: f32 = 5.5; // centra numero na caixa 26
pub const MOD_INPUT_PADDING_X: f32 = 3.0;
pub const MOD_INPUT_FONT_SIZE: f32 = MOD_SECONDARY_SIZE;
/// Elemental DPS Any/Fire/Cold/Lightning chips sit inline in
/// front of the Elemental DPS text on the same one line
/// (Leonardo 2026-12-26), shrunk to fit there, never a second
/// row under it.
pub const ELEMENTAL_CHIP_HEIGHT: f32 = 16.0;
pub const ELEMENTAL_CHIP_GAP: f32 = 4.0;
pub const ELEMENTAL_CHIP_WIDTHS: [f32; 4] = [34.0, 34.0, 34.0, 58.0];
pub const ELEMENTAL_CHIP_FONT_SIZE: f32 = 9.0;
pub const ELEMENTAL_CHIPS_GAP_AFTER_TEXT: f32 = 8.0;
pub fn elemental_chips_width() -> f32 {
    ELEMENTAL_CHIP_WIDTHS.iter().sum::<f32>()
        + ELEMENTAL_CHIP_GAP * 3.0
}

/// Mod hover tooltip padding (Leonardo 2026-12-26: letters
/// glued to the tooltip edge). The global style zeroed
/// menu_margin for the overlay grids, and egui tooltips use
/// that margin, so the tooltip frame had no padding at all.
pub const TOOLTIP_PADDING_X: f32 = 12.0;
pub const TOOLTIP_PADDING_Y: f32 = 10.0;

// .listing
/// Price list geometry approved by Leonardo 2026-12-27: the
/// row box sits 10px from both overlay edges and its content
/// breathes 8px inside the box, so eye and listed time both
/// land 18px from their edge. Price and Listed headers use
/// the same inset, Lvl shares the row column.
pub const LISTING_BOX_MARGIN_X: f32 = 10.0;
pub const LISTING_INNER_PADDING_X: f32 = 8.0;
pub const LISTING_CONTENT_INSET_X: f32 =
    LISTING_BOX_MARGIN_X + LISTING_INNER_PADDING_X;
pub const LISTING_GRID_AGE_COL: f32 = 36.0; // Lvl column
pub const LISTING_GRID_STATUS_COL: f32 = 140.0;
/// Fixed status slot (dot / in demand / gone) right-aligned and
/// fixed age slot ("20h ago") right-aligned to the panel edge,
/// so every listed time ends on one straight line regardless
/// of age text width (Leonardo 2026-12-26).
pub const LISTING_STATUS_SLOT: f32 = 64.0;
pub const LISTING_AGE_SLOT: f32 = 70.0;
/// Breathing room between the listed time and the right edge
/// of the table row: flush to the edge, "ago" read as
/// crossing the table line (Leonardo 2026-12-26). The age
/// text and the Listed header both end this far inside.
pub const LISTING_AGE_RIGHT_INSET: f32 = 8.0;
pub const LISTING_GRID_GAP: f32 = 7.0;
pub const LISTING_PADDING_Y: f32 = 5.0;
pub const LISTING_BORDER_TOP: Rgb = (0x34, 0x40, 0x52);
pub const LISTING_FONT_SIZE: f32 = 11.5;
/// Main listing amount, larger than its conversion so the
/// item price always carries the hierarchy.
pub const LISTING_PRICE_FONT_SIZE: f32 = 13.0;
/// Age digits a step under the label, Cinzel SemiBold: at
/// full size they read big and unchanged beside "ago"
/// (Leonardo 2026-12-26).
pub const LISTING_AGE_NUMBER_SIZE: f32 = 10.0;
pub const LISTING_PRICE_COLOR: Rgb = (0xff, 0xff, 0xff); // weight 900
pub const LISTING_PRICE_GAP: f32 = 7.0;
pub const LISTING_ICON_SIZE: f32 = 18.0;
pub const EYE_SIZE: f32 = 13.0;
/// Padding around the quick-view eye so it never sits glued to the
/// price or the panel edge (Leonardo v0.1.40). Hit area is
/// EYE_SIZE + 2*EYE_PADDING, icon itself stays small.
pub const EYE_PADDING: f32 = 6.0;
pub const EYE_COLOR: Rgb = (0x96, 0x91, 0x84);
/// Quick view eye turns white on hover (Leonardo 2026-12-27):
/// hover only highlights the eye, the panel opens on click.
pub const EYE_HOVER_COLOR: Rgb = (0xff, 0xff, 0xff);
/// The eye of the listing whose quick view is open stays white
/// even without hover, so the user knows which one is active
/// (Leonardo 2026-12-27). Same white as the hover state.
pub const EYE_ACTIVE_COLOR: Rgb = EYE_HOVER_COLOR;
/// Eye color by state: active or hovered reads white, resting
/// grey otherwise.
pub fn eye_color(active: bool, hovered: bool) -> Rgb {
    if active { EYE_ACTIVE_COLOR }
    else if hovered { EYE_HOVER_COLOR }
    else { EYE_COLOR }
}
pub const AGE_COLOR: Rgb = (0xb3, 0xaf, 0xa3);
/// Listing level and listed time use the same #F5F5F5 as the
/// modifier text (Leonardo 2026-12-26).
pub const LISTING_LEVEL_COLOR: Rgb = MOD_LINE_COLOR;
pub const LISTING_AGE_COLOR: Rgb = MOD_LINE_COLOR;
pub const STATUS_DOT_SIZE: f32 = 6.0;
pub const STATUS_DOT_COLOR: Rgb = (0x69, 0xc7, 0x79);
pub const STATUS_LABEL_SIZE: f32 = 10.5; // weight 600, Bold cut
pub const STATUS_LABEL_COLOR: Rgb = (0xd9, 0xb4, 0x5f);

// .foot
pub const FOOT_GAP: f32 = 10.0;
pub const FOOT_PADDING_X: f32 = 12.0;
pub const FOOT_BG: Rgb = FIELD_BG;
pub const FOOT_KEY_COLOR: Rgb = (0xe6, 0xe2, 0xd6); // .foot b
/// Fixed footer group budgets at 512 so Ready stays right on one
/// line (key bold + space + label at 11px), gaps FOOT_GAP.
pub const FOOT_GROUP_WIDTHS: [f32; 4] = [80.0, 96.0, 50.0, 76.0];

// Eye click compare panel (new surface, same design language)
pub const COMPARE_WIDTH: f32 = 560.0;
pub const COMPARE_GAP_FROM_OVERLAY: f32 = 8.0;
pub const COMPARE_PADDING: f32 = 16.0; // general padding around whole quick preview (Leonardo)
pub const COMPARE_CARD_GAP: f32 = 8.0;
pub const COMPARE_CARD_BG: Rgb = (0x22, 0x2d, 0x3b);
pub const COMPARE_CARD_BORDER: Rgb = (0x34, 0x40, 0x52);
pub const COMPARE_CARD_PADDING: f32 = 12.0;
pub const COMPARE_ROW_PADDING_Y: f32 = 12.0;
pub const COMPARE_ROW_BORDER_TOP: Rgb = (0x3a, 0x3c, 0x46);
pub const COMPARE_MOD_SIZE: f32 = MOD_FONT_SIZE;
pub const COMPARE_BETTER_COLOR: Rgb = (0x9e, 0xe6, 0xae);
pub const COMPARE_WORSE_COLOR: Rgb = (0xff, 0x9a, 0x9a);
pub const COMPARE_HEADER_H: f32 = 96.0;
/// Quick view header: art+name block, then Sockets count line,
/// then one aligned rune row (icon+name, one line) per socket.
/// Runes never sit beside the art wrapping under icons.
pub const COMPARE_SOCKET_LINE_H: f32 = 18.0;
pub const COMPARE_RUNE_ROW_H: f32 = 28.0;
pub const COMPARE_RUNE_ICON: f32 = 24.0;
/// Total defence / weapon DPS line in each quick view card.
pub const COMPARE_TOTAL_LINE_H: f32 = 18.0;
pub fn compare_header_height(rune_rows: usize) -> f32 {
    COMPARE_HEADER_H + COMPARE_TOTAL_LINE_H + COMPARE_SOCKET_LINE_H
        + rune_rows as f32 * COMPARE_RUNE_ROW_H
}
/// Exact quick-preview viewport height: general padding top and
/// bottom, title block, header card row, group rows and every
/// modifier row, each row2 followed by its 4px gap. The old
/// estimate omitted the title block and per-row gaps, so the
/// panel was too short and clipped the last mods with no
/// scrollbar to reach them (Leonardo).
pub fn compare_panel_height(rune_rows: usize, groups: usize,
                            rows_h: f32, row_count: usize) -> f32 {
    let title = 24.0 + 6.0 + 10.0;
    let header = compare_header_height(rune_rows) + 28.0
        + COMPARE_SOCKET_LINE_H + 8.0 + 4.0;
    let group_h = groups as f32 * (COMPARE_GROUP_H + 4.0);
    let mods = rows_h + row_count as f32 * 4.0;
    let empty = if row_count == 0 { 18.0 } else { 0.0 };
    COMPARE_PADDING * 2.0 + title + header + group_h + mods + empty
}
pub const COMPARE_GROUP_H: f32 = 34.0; // Modifiers label margin-bottom, never glued to rows
pub const COMPARE_TIER_COL: f32 = 30.0;
pub const COMPARE_TIER_GAP: f32 = 6.0;
pub const COMPARE_TIER_FONT_SIZE: f32 = MOD_SECONDARY_SIZE;
pub const COMPARE_TIER_PADDING_X: f32 = 4.0;
/// Travel to Hideout row in quick preview, only on securable
/// instant listings carrying a live hideout token.
pub const COMPARE_TRAVEL_ROW_H: f32 = 48.0;
/// Quick view v13 approved by Leonardo 2026-12-27: centered
/// PoE tooltip, listing only, no comparison. Red CoW and
/// green Desecrated a touch stronger than the overlay origin
/// colors, everything else follows the overlay palette.
pub const QUICK_WIDTH: f32 = 560.0;
pub const QUICK_TOP_H: f32 = 36.0;
pub const QUICK_PLAQUE_H: f32 = 94.0;
/// Plaque name and base stay on ONE line for every item
/// type. The caller measures the unwrapped line at its
/// base font size and this returns the exact shrink
/// factor that fits the plaque inner width, with no
/// artificial floor that would let a long name wrap
/// onto the base line below it (Exceptional Engraved
/// Bracers, Leonardo 2027-01-02). Short names keep
/// scale 1. The 0.30 floor only guards degenerate
/// widths, far below any real item name at 560px.
pub fn quick_plaque_fit_scale(measured_w: f32, width: f32) -> f32 {
    if measured_w <= 0.0 || width <= 0.0 { return 1.0; }
    (width / measured_w).clamp(0.30, 1.0)
}
pub const QUICK_ART_W: f32 = 118.0;
pub const QUICK_ART_H: f32 = 150.0;
pub const QUICK_ART_SMALL_H: f32 = 118.0;
pub const QUICK_BODY_PAD_X: f32 = 18.0;
pub const QUICK_SECTION_HEAD_H: f32 = 29.0;
pub const QUICK_SOCKET_SIZE: f32 = 38.0;
/// Quick v3 approved by Leonardo 2027-01-01: header and
/// footer use the overlay surface instead of near black,
/// body stays APP_BG, plaque lifts one step with them.
pub const QUICK_HEADER_BG: Rgb = (0x20, 0x2b, 0x39);
pub const QUICK_HEADER_BORDER: Rgb = (0x34, 0x40, 0x52);
pub const QUICK_BODY_BG: Rgb = (0x1d, 0x26, 0x33);
pub const QUICK_PLAQUE_BG: Rgb = (0x1a, 0x26, 0x38);
/// Go to Hideout is one continuous gold gradient, never
/// two stacked bands whose join reads as a line through
/// the button (Leonardo screenshot 2027-01-01).
pub const QUICK_HIDEOUT_TOP: Rgb = (0xe8, 0xc8, 0x77);
pub const QUICK_HIDEOUT_BOTTOM: Rgb = (0xc9, 0xa4, 0x4c);
pub const QUICK_HIDEOUT_BORDER: Rgb = (0xf0, 0xce, 0x72);
/// Approved socket spacing option A: centers are
/// fractions of the final rendered art rect, never of
/// the loose art box. One socket centers at 50 percent,
/// two at 30 and 70, three at 23, 50 and 77. Diameter
/// scales only with rendered art height and socket
/// count, never with the narrow width of a staff, so
/// the 138px panel art reads 44, 36 and 30px for one,
/// two and three sockets, with real breathing room
/// between neighbouring runes.
pub fn quick_socket_geometry(count: u32, art_w: f32, art_h: f32)
    -> Vec<(f32, f32, f32)> {
    if count == 0 || art_w <= 0.0 || art_h <= 0.0 { return Vec::new(); }
    let (fractions, ratio): (Vec<f32>, f32) = match count {
        1 => (vec![0.50], 44.0 / 138.0),
        2 => (vec![0.30, 0.70], 36.0 / 138.0),
        3 => (vec![0.23, 0.50, 0.77], 30.0 / 138.0),
        n => ((0..n).map(|i| 0.18 + 0.64 * i as f32
            / (n - 1) as f32).collect(), 0.20),
    };
    let diameter = art_h * ratio;
    fractions.into_iter().map(|y| (0.50, y, diameter)).collect()
}
pub fn quick_art_height(item_class: &str) -> f32 {
    if matches!(item_class.trim(), "Waystones" | "Waystone"
        | "Tablets" | "Tablet" | "Skill Gems" | "Support Gems"
        | "Map Fragments" | "Map Fragment" | "Fragments" | "Fragment") {
        QUICK_ART_SMALL_H
    } else { QUICK_ART_H }
}
pub const QUICK_SKILL_ICON: f32 = 30.0;
pub const QUICK_SIDE_COL: f32 = 52.0;
/// Compact PoE spacing approved by Leonardo 2026-12-27:
/// mod lines sit close like the game tooltip, row just
/// above the 18.8px text line, no big breathing gap.
pub const QUICK_MOD_ROW_H: f32 = 21.0;
pub const QUICK_FOOTER_H: f32 = 68.0;
/// Footer second line center above the bottom edge, so
/// conversion and seller meta keep clear breathing room
/// instead of sitting on the border (Leonardo screenshot).
pub const QUICK_FOOTER_SECOND_LINE_FROM_BOTTOM: f32 = 15.0;
/// Light breathing room between quick sections only
/// (Leonardo 2026-12-27 screenshot): Enchant block sits
/// glued to Prefix mods and the compact panel leaves empty
/// space below. A small gap separates sections without
/// returning to the old spaced rows. Enchant or Implicit
/// into explicit mods gets the larger step.
pub const QUICK_SECTION_GAP: f32 = 6.0;
pub const QUICK_ENCHANT_TO_MODS_GAP: f32 = 8.0;
pub fn quick_section_gap(previous: &str, current: &str) -> f32 {
    if previous.is_empty() || previous == current { return 0.0; }
    if matches!(previous, "Enchant" | "Implicit")
        && !matches!(current, "Enchant" | "Implicit") {
        return QUICK_ENCHANT_TO_MODS_GAP;
    }
    QUICK_SECTION_GAP
}
/// Conversion center below the price center in the quick
/// footer: glued under the item value with a small breath,
/// never detached near the bottom edge (Leonardo
/// 2026-12-27). Seller meta keeps its own second line.
pub const QUICK_FOOTER_CONVERSION_BELOW_PRICE: f32 = 19.0;
/// Quick footer price and Hideout button share one optical
/// center (Leonardo 2026-12-27 screenshot): the old price
/// sat on the seller line at footer top plus 24 while the
/// 42px button centered at top plus 34, so 2 Exalted read
/// floating above the button. With a conversion glued
/// below, price and conversion straddle the button center;
/// without one, the price itself centers on the button.
/// The icon matches the full 24px writing line height of
/// the 20px price font, not the smaller visible cap box.
pub const QUICK_FOOTER_BUTTON_H: f32 = 42.0;
pub const QUICK_FOOTER_PRICE_FONT: f32 = 20.0;
pub const QUICK_FOOTER_PRICE_LINE_H: f32 = 24.0;
pub const QUICK_FOOTER_PRICE_ICON: f32 = QUICK_FOOTER_PRICE_LINE_H;
pub const QUICK_FOOTER_PRICE_ICON_MAX_W: f32 = 32.0;
pub fn quick_footer_price_centers(has_conversion: bool)
    -> (f32, f32, Option<f32>) {
    let button_center = QUICK_FOOTER_H / 2.0;
    if has_conversion {
        let half = QUICK_FOOTER_CONVERSION_BELOW_PRICE / 2.0;
        (button_center, button_center - half,
            Some(button_center + half))
    } else {
        (button_center, button_center, None)
    }
}
/// Currency icon painted at the price writing height for
/// every texture aspect. Wide art crops symmetrically in
/// UV instead of shrinking below the writing height or
/// stretching; narrow art keeps its natural width.
pub fn quick_currency_icon_geometry(tex_w: f32, tex_h: f32)
    -> (f32, f32, f32, f32) {
    let height = QUICK_FOOTER_PRICE_ICON;
    if tex_w <= 0.0 || tex_h <= 0.0 {
        return (height, height, 0.0, 1.0);
    }
    let natural_w = tex_w / tex_h * height;
    if natural_w <= QUICK_FOOTER_PRICE_ICON_MAX_W {
        return (natural_w, height, 0.0, 1.0);
    }
    let visible = QUICK_FOOTER_PRICE_ICON_MAX_W / natural_w;
    let left = (1.0 - visible) / 2.0;
    (QUICK_FOOTER_PRICE_ICON_MAX_W, height, left, left + visible)
}
pub const QUICK_RED: Rgb = (0xff, 0x52, 0x52);
pub const QUICK_RED_PANEL: Rgb = (0xc8, 0x28, 0x3c);
pub const QUICK_GREEN: Rgb = (0x4a, 0xde, 0x80);
pub const QUICK_GREEN_PANEL: Rgb = (0x16, 0x8a, 0x4c);
pub const QUICK_TIER_COLOR: Rgb = (0xd8, 0xde, 0xe8);
/// Default quick mod writing: darker blue-violet from the
/// PoE explicit reference Leonardo sent, not overlay white.
/// Origin colors stay their own (red CoW, green Desecrated,
/// gold Fractured, pale blue Essence, purple Enchant).
pub const QUICK_MOD_COLOR: Rgb = (0x74, 0x82, 0xdc);
pub const QUICK_PANEL_ALPHA: u8 = 64;
/// Quick mod origin style: text color, tier color, side panel
/// color when the origin paints translucent borders, and
/// whether tier shows. CoW red fractured hides tier, plain
/// Fractured gold text no border tier visible, Essence pale
/// blue text no border tier plain, Desecrated green text tier
/// and translucent border, Enchant purple attribute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuickModStyle {
    pub text: Rgb, pub tier: Rgb,
    pub panel: Option<Rgb>, pub show_tier: bool,
}
pub fn quick_mod_style(origin: Option<&str>) -> QuickModStyle {
    match origin {
        Some("Forgemark") | Some("Bloodmark") => QuickModStyle {
            text: QUICK_RED, tier: QUICK_RED,
            panel: Some(QUICK_RED_PANEL), show_tier: false },
        Some("Desecrated") => QuickModStyle {
            text: QUICK_GREEN, tier: QUICK_GREEN,
            panel: Some(QUICK_GREEN_PANEL), show_tier: true },
        Some("Fractured") => QuickModStyle {
            text: origin_color("Fractured"), tier: QUICK_TIER_COLOR,
            panel: None, show_tier: true },
        Some("Essence") => QuickModStyle {
            text: origin_color("Essence"), tier: QUICK_TIER_COLOR,
            panel: None, show_tier: true },
        Some("Crafted") => QuickModStyle {
            text: origin_color("Crafted"), tier: QUICK_TIER_COLOR,
            panel: None, show_tier: true },
        Some("Enchant") => QuickModStyle {
            text: origin_color("Enchant"), tier: QUICK_TIER_COLOR,
            panel: None, show_tier: false },
        Some("Implicit") => QuickModStyle {
            text: CHIP_COLOR, tier: QUICK_TIER_COLOR,
            panel: None, show_tier: false },
        Some("Breach") => QuickModStyle {
            text: origin_color("Breach"), tier: QUICK_TIER_COLOR,
            panel: None, show_tier: true },
        Some("Mutated") => QuickModStyle {
            text: origin_color("Mutated"), tier: QUICK_TIER_COLOR,
            panel: None, show_tier: true },
        Some("Corrupted") => QuickModStyle {
            text: origin_color("Corrupted"),
            tier: QUICK_TIER_COLOR, panel: None, show_tier: false },
        Some("Rune") => QuickModStyle {
            text: origin_color("Rune"), tier: QUICK_TIER_COLOR,
            panel: None, show_tier: false },
        Some("Veiled") => QuickModStyle {
            text: QUICK_GREEN, tier: QUICK_GREEN,
            panel: Some(QUICK_GREEN_PANEL), show_tier: false },
        _ => QuickModStyle {
            text: QUICK_MOD_COLOR, tier: QUICK_TIER_COLOR,
            panel: None, show_tier: true },
    }
}
/// Quick content height from real row heights, capped by the
/// monitor in the app with scroll inside when it does not fit.
pub fn quick_panel_height(cat_h: f32, rows_h: f32) -> f32 {
    // cat_h is the measured body before mod rows: top body
    // padding, art and meta row, chips and section heads.
    QUICK_TOP_H + QUICK_PLAQUE_H + cat_h + rows_h + 14.0
        + QUICK_FOOTER_H
}
/// Legacy fallback panel height from the price list band.
/// Gear quick view no longer uses the full list height.
pub fn quick_list_height(band_h: f32, content_h: f32) -> f32 {
    if band_h > 0.0 { band_h } else { content_h }
}
/// Top limit for the gear quick view: a little above
/// halfway through the mods band (Leonardo 2026-12-27
/// higher mockup), 18 percent of the band height above
/// its center, never above the band top.
pub fn quick_top_limit(mods_top: f32, mods_h: f32) -> f32 {
    (mods_top + mods_h / 2.0 - mods_h * 0.18).max(mods_top)
}
/// Gear quick view geometry approved by Leonardo
/// 2026-12-27 from the position mockup: the top may rise
/// only to the quick_top_limit line in the mods band, the
/// bottom stays aligned with the overlay, and the height
/// is dynamic from the real content, never fixed. Short
/// content makes a short panel sitting on the overlay
/// bottom. Content taller than the space between the
/// mods halfway line and the overlay bottom fills that
/// space and scrolls inside, header and footer fixed.
/// A very short overlay keeps a usable 320 minimum,
/// bottom aligned, even if that crosses the halfway line.
pub fn quick_dynamic_geometry(overlay_top: f32,
                              overlay_h: f32,
                              mods_center_y: Option<f32>,
                              content_h: f32) -> (f32, f32) {
    if overlay_h <= 0.0 { return (overlay_top, content_h); }
    let bottom = overlay_top + overlay_h;
    let limit_top = mods_center_y
        .unwrap_or(overlay_top + overlay_h / 2.0)
        .clamp(overlay_top, bottom);
    let available = (bottom - limit_top).max(0.0);
    let min_h = 320.0_f32.min(overlay_h);
    let height = content_h.clamp(min_h,
        available.max(min_h).min(overlay_h.max(min_h)));
    (bottom - height, height)
}
pub fn quick_mod_row_height(text: &str, center_w: f32) -> f32 {
    let chars_per_line = (center_w / 10.4).max(16.0);
    let mut lines = 1.0f32; let mut used = 0.0f32;
    for word in text.split_whitespace() {
        let w = word.chars().count() as f32;
        if used > 0.0 && used + 1.0 + w > chars_per_line {
            lines += 1.0; used = w;
        } else { used += if used > 0.0 { 1.0 + w } else { w }; }
        while used > chars_per_line { lines += 1.0; used -= chars_per_line; }
    }
    (lines * 19.0 + 2.0).max(QUICK_MOD_ROW_H)
}
/// Compare geometry solved from the ACTUAL available width
/// (scrollbar included). Old code solved from COMPARE_WIDTH and
/// then added card padding inside the row columns, overflowing
/// every row by the padding: the broken design Leonardo saw.
/// Invariant: padding*2 + value + name + tier == card_w exactly,
/// and card_w*2 + gap == available exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompareLayout { pub card_w: f32, pub inner_w: f32,
    pub name_w: f32, pub header_text_w: f32 }
pub fn compare_layout(available: f32) -> CompareLayout {
    let card_w = ((available - COMPARE_CARD_GAP) / 2.0).max(120.0);
    let inner_w = card_w - COMPARE_CARD_PADDING * 2.0;
    // Both paddings reserved: old math left the tier column
    // flush against the card edge with no right padding.
    // Simple two-column table (Leonardo v0.1.23): each cell is
    // the full inner width, mod text wraps whole, no value/name/
    // tier sub-columns to truncate or misalign.
    let name_w = inner_w.max(40.0);
    let header_text_w = inner_w.max(40.0);
    CompareLayout { card_w, inner_w, name_w, header_text_w }
}
/// One row height for both sides, from the longer line, shared by
/// the panel renderer and the viewport height estimate so they
/// can never disagree (old code used two different formulas).
pub fn compare_row_height(ours: Option<&str>, theirs: Option<&str>,
                          name_w: f32) -> f32 {
    // Name column shows the line without its number, wrapped by
    // words. Estimate with real word wrap at 7.2px/char
    // (Alegreya SC 11.5 small caps, measured from Leonardo
    // screenshot: 5.9px/char undercounted wrapped lines and
    // clipped the tier) so long mods never clip or overlap
    // the next row; both sides share the taller height.
    fn wrapped_lines(text: &str, name_w: f32) -> f32 {
        let chars_per_line = (name_w / 7.2).max(8.0);
        let mut lines = 1.0f32; let mut used = 0.0f32;
        for word in text.split_whitespace() {
            let w = word.chars().count() as f32;
            if used > 0.0 && used + 1.0 + w > chars_per_line {
                lines += 1.0; used = w;
            } else {
                used += if used > 0.0 { 1.0 + w } else { w };
            }
            while used > chars_per_line { lines += 1.0; used -= chars_per_line; }
        }
        lines
    }
    let lines = ours.map(|t| wrapped_lines(t, name_w)).unwrap_or(1.0)
        .max(theirs.map(|t| wrapped_lines(t, name_w)).unwrap_or(1.0))
        .max(1.0);
    // Real galley line height at COMPARE_MOD_SIZE is ~17px and
    // the tier chip sits on the last line: 15px/line clipped
    // the second/third line and its tier (Leonardo screenshot
    // 2026-12-25, Gain 11% mod). 19px/line + padding fits.
    lines * 19.0 + COMPARE_ROW_PADDING_Y * 2.0
}

/// Compare modifier row height used by BOTH the viewport estimate
/// and the panel renderer, reserving origin icon + tier chip width
/// so wrapped text never outgrows the shared row (v0.1.44 rows
/// misaligned from two different formulas).
pub fn compare_mod_row_height(_ours: Option<&str>, _theirs: Option<&str>,
                              _inner_w: f32) -> f32 {
    // Leonardo 2026-12-25: a quick-view mod name never wraps to
    // a second line or pushes the tier/layout down. The renderer
    // truncates it on one line beside the tier, so every mod row
    // has this one fixed height on both sides.
    44.0
}

/// One-line header text (Leonardo approved mockup
/// 2026-12-30, Exceptional Chronal Sceptre): the font only
/// shrinks as much as the measured label needs to fit its
/// column, never wraps and never truncates the name.
pub fn fit_font_size(base: f32, measured_w: f32, avail_w: f32,
                     min: f32) -> f32 {
    if measured_w > avail_w && measured_w > 0.0 && avail_w > 0.0 {
        (base * avail_w / measured_w).max(min)
    } else { base }
}
fn strip_quality_prefix(s: &str) -> &str {
    s.strip_prefix("Exceptional ")
        .or_else(|| s.strip_prefix("Superior "))
        .unwrap_or(s)
}
/// Header meta on ONE line (approved mockup 2026-12-30):
/// "Item Level 82 · Category Sceptre". The base repeats
/// only when the item name does not already say it, so a
/// normal or magic base item never prints its own name
/// twice and pushes Category behind the chips. Rare and
/// unique names keep their base, Exceptional and Superior
/// prefixes compare canonically on both sides.
pub fn header_meta_line(name: &str, base: &str,
                        item_level: Option<u32>, category: &str,
                        quality: Option<u32>) -> String {
    let mut parts: Vec<String> = Vec::new();
    let name_c = strip_quality_prefix(name.trim());
    let base_c = strip_quality_prefix(base.trim());
    if !base_c.is_empty() && name_c != base_c {
        parts.push(base_c.to_string());
    }
    if let Some(il) = item_level {
        parts.push(format!("Item Level {il}"));
    }
    if !category.trim().is_empty() {
        parts.push(format!("Category {}", category.trim()));
    }
    if let Some(q) = quality {
        parts.push(format!("Quality +{q}%"));
    }
    parts.join(" · ")
}

/// One styled piece of a header meta line. The renderer
/// paints every piece on the same centered baseline, so
/// the Item Level number never hangs below the letters
/// the way the single-label fallback digits did
/// (Leonardo screenshot 2026-12-30, Brood Song).
#[derive(Debug, Clone, PartialEq)]
pub enum MetaSegment {
    Text(String),
    Sep,
    ItemLevelLabel,
    ItemLevelNumber(String),
}
/// Split a header meta line into styled segments. Works
/// for the gear line and for the Wombgift and tablet
/// identity lines, which carry Item Level the same way.
pub fn header_meta_segments(line: &str) -> Vec<MetaSegment> {
    let mut out = Vec::new();
    for (i, part) in line.split(" \u{b7} ").enumerate() {
        if i > 0 { out.push(MetaSegment::Sep); }
        if let Some(num) = part.strip_prefix("Item Level ") {
            out.push(MetaSegment::ItemLevelLabel);
            out.push(MetaSegment::ItemLevelNumber(num.to_string()));
        } else if !part.is_empty() {
            out.push(MetaSegment::Text(part.to_string()));
        }
    }
    out
}

/// .item grid 1fr column: 64px img, auto meta, two 12px gaps,
/// 12px padding each side.
pub fn item_text_width(total: f32) -> f32 {
    (total - ITEM_PADDING * 2.0 - ITEM_IMG_BOX - SUGGESTED_WIDTH - ITEM_GRID_GAP * 2.0).max(80.0)
}
/// .price grid 1fr column: three auto alt columns, three 22px
/// gaps, 14px padding each side.
pub fn price_main_width(total: f32) -> f32 {
    (total - PRICE_PADDING_X * 2.0 - PRICE_ALT_WIDTH * 3.0 - PRICE_GRID_GAP * 3.0).max(90.0)
}
/// .mod grid 1fr column inside panel padding.
pub fn mod_text_width(total: f32) -> f32 {
    (total - PANEL_PADDING_X * 2.0 - MOD_GRID_CHECK_COL
        - MOD_TIER_COL - MOD_GRID_INPUT_COL * 2.0 - MOD_GRID_GAP * 2.0
        - MOD_INPUT_GAP).max(80.0)
}
/// .listing grid 1fr price column inside the approved row
/// box: 10px box margin plus 8px inner padding on both
/// sides, then Lvl, status and the two grid gaps.
pub fn listing_price_width(total: f32) -> f32 {
    (total - LISTING_CONTENT_INSET_X * 2.0 - LISTING_GRID_AGE_COL
        - LISTING_GRID_STATUS_COL
        - LISTING_GRID_GAP * 2.0).max(80.0)
}
/// Header league 1fr space: orb, left gap, top gap, rate budget,
/// close gap and close slot are all reserved first.
pub fn header_league_width(total: f32, rate_width: f32) -> f32 {
    (total - TOP_PADDING_X * 2.0 - TOP_ORB_SIZE - TOP_LEFT_GAP - TOP_GAP
        - rate_width - HEADER_CLOSE_GAP - HEADER_CLOSE_WIDTH).max(40.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn mod_hover_only_truncated_text_expands() {
        assert!(mod_hover_expands(true, true));
        assert!(!mod_hover_expands(false, true));
        assert!(!mod_hover_expands(true, false));
        assert_eq!(MOD_ROW_H, 44.0);
        assert_eq!(HYBRID_MOD_ROW_H, 52.0);
    }
    #[test] fn compact_row_only_unique_tablet_long_fixed_or_uses() {
        assert_eq!(COMPACT_MOD_ROW_H, 48.0);
        // Grand Project: implicit uses group and the long
        // all fixed Unique group both qualify.
        assert!(compact_tablet_mod_row(true, 48, false, true));
        assert!(compact_tablet_mod_row(true, 97, true, false));
        // Normal, magic and rare tablets never compact, so
        // their uses Min and Max stay editable.
        assert!(!compact_tablet_mod_row(false, 97, true, true));
        // A unique tablet group with a variable roll keeps
        // the normal hybrid row with Min, Max and tier.
        assert!(!compact_tablet_mod_row(true, 97, false, false));
        // Short unique text already aligns, no compaction.
        assert!(!compact_tablet_mod_row(true, 39, true, false));
    }
    #[test] fn rarity_name_colors() {
        assert_eq!(rarity_name_color("Magic"), MAGIC_NAME_COLOR);
        assert_eq!(rarity_name_color("Normal"), NORMAL_NAME_COLOR);
        assert_eq!(rarity_name_color("Unique"), UNIQUE_NAME_COLOR);
        assert_eq!(rarity_name_color("Rare"), ITEM_NAME_COLOR);
    }
    #[test] fn header_meta_never_repeats_the_base() {
        // Approved mockup 2026-12-30, exact reported item.
        assert_eq!(header_meta_line("Exceptional Chronal Sceptre",
            "Exceptional Chronal Sceptre", Some(82), "Sceptre", None),
            "Item Level 82 · Category Sceptre");
        assert_eq!(header_meta_line("Superior Topaz Ring",
            "Superior Topaz Ring", Some(81), "Ring", None),
            "Item Level 81 · Category Ring");
        assert_eq!(header_meta_line("Chronal Sceptre",
            "Exceptional Chronal Sceptre", Some(82), "Sceptre", None),
            "Item Level 82 · Category Sceptre");
        // Rare and unique names keep their real base.
        assert_eq!(header_meta_line("Woe Branch", "Withered Wand",
            Some(80), "Wand", None),
            "Withered Wand · Item Level 80 · Category Wand");
        assert_eq!(header_meta_line("Serle's Grit",
            "Exceptional Kalguuran Forgehammer", Some(81), "Mace", None),
            "Kalguuran Forgehammer · Item Level 81 · Category Mace");
        assert_eq!(header_meta_line("Pain Hold", "Lazuli Ring",
            Some(82), "Ring", Some(20)),
            "Lazuli Ring · Item Level 82 · Category Ring · Quality +20%");
        assert_eq!(header_meta_line("Chronal Sceptre",
            "Chronal Sceptre", None, "Sceptre", None),
            "Category Sceptre");
    }
    #[test] fn header_meta_segments_highlight_item_level() {
        // Approved mockup 2026-12-30, exact reported item.
        assert_eq!(header_meta_segments(
            "Chiming Staff \u{b7} Item Level 81 \u{b7} Category Staff \u{b7} Quality +20%"),
            vec![MetaSegment::Text("Chiming Staff".into()),
                MetaSegment::Sep,
                MetaSegment::ItemLevelLabel,
                MetaSegment::ItemLevelNumber("81".into()),
                MetaSegment::Sep,
                MetaSegment::Text("Category Staff".into()),
                MetaSegment::Sep,
                MetaSegment::Text("Quality +20%".into())]);
        // Wombgift keeps its plus, no level stays plain.
        assert_eq!(header_meta_segments("Wombgift \u{b7} Item Level 81+"),
            vec![MetaSegment::Text("Wombgift".into()),
                MetaSegment::Sep,
                MetaSegment::ItemLevelLabel,
                MetaSegment::ItemLevelNumber("81+".into())]);
        assert_eq!(header_meta_segments("Category Sceptre"),
            vec![MetaSegment::Text("Category Sceptre".into())]);
    }
    #[test] fn header_name_shrinks_to_one_line() {
        assert_eq!(fit_font_size(25.0, 200.0, 258.0, 14.0), 25.0);
        let shrunk = fit_font_size(25.0, 340.0, 258.0, 14.0);
        assert!(shrunk < 25.0 && shrunk >= 14.0);
        assert_eq!(fit_font_size(25.0, 900.0, 258.0, 14.0), 14.0);
        assert_eq!(fit_font_size(25.0, 0.0, 258.0, 14.0), 25.0);
    }
    #[test] fn poe_like_font_and_button_radius() {
        // Extra weight reverted (Leonardo): Regular/Bold/ExtraBold.
        assert_eq!(FONT_FAMILY, "AlegreyaSCRegular");
        assert_eq!(FONT_BOLD, "AlegreyaSCBold");
        assert_eq!(FONT_XBOLD, "AlegreyaSCExtraBold");
        // Cinzel SemiBold numerals in every surface (Leonardo).
        assert_eq!(FONT_NUMBERS, "VaalNumeralsSemiBold");
        assert_eq!(BUTTON_RADIUS, 4.0);
        assert!(LETTER_SPACING_EM > 0.0);
        // Suggested number proportional to its currency image.
        assert_eq!(SUGGESTED_FONT_SIZE, SUGGESTED_ICON_SIZE);
    }
    #[test] fn waystone_compact_grid_and_labels() {
        assert_eq!(WAYSTONE_STAT_COLS, 2);
        assert_eq!(waystone_stat_short_label("Waystone Drop Chance: 135%"),
            "Drop Chance 135%");
        assert_eq!(waystone_stat_short_label("Monster Effectiveness: 47%"),
            "Effectiveness 47%");
        assert_eq!(waystone_stat_short_label("Monster Pack Size: 30%"),
            "Pack Size 30%");
        assert_eq!(waystone_stat_short_label("Item Rarity: 44%"),
            "Item Rarity 44%");
        assert_eq!(waystone_stat_short_label("8 Modifiers"),
            "Modifier Count 8");
        // Five pseudo rows in two columns take three card rows,
        // far less than five full modifier rows plus eight
        // explicit rows, so listings stay on screen.
        let rows = (5 + WAYSTONE_STAT_COLS - 1) / WAYSTONE_STAT_COLS;
        assert_eq!(rows, 3);
        assert!(rows as f32 * WAYSTONE_STAT_CARD_H < 150.0);
    }
    #[test] fn grids_solve_exactly_at_design_width() {
        // Leonardo 2026-12-25: surfaces still too wide.
        assert_eq!(DESIGN_WIDTH, 500.0);
        assert_eq!(COMPARE_WIDTH, 560.0);
        let w = DESIGN_WIDTH;
        assert_eq!(ITEM_PADDING * 2.0 + ITEM_IMG_BOX + item_text_width(w)
            + SUGGESTED_WIDTH + ITEM_GRID_GAP * 2.0, w);
        // Compact header: text column wide enough that name,
        // grants and info stay on their own lines at 500.
        assert_eq!(item_text_width(w), 258.0); // mockup arte 64
        assert_eq!(PRICE_PADDING_X * 2.0 + price_main_width(w)
            + PRICE_ALT_WIDTH * 3.0 + PRICE_GRID_GAP * 3.0, w);
        assert_eq!(PANEL_PADDING_X * 2.0 + MOD_GRID_CHECK_COL + mod_text_width(w)
            + MOD_TIER_COL + MOD_GRID_INPUT_COL * 2.0 + MOD_GRID_GAP * 2.0
            + MOD_INPUT_GAP, w);
        assert_eq!(LISTING_CONTENT_INSET_X * 2.0
            + listing_price_width(w)
            + LISTING_GRID_AGE_COL + LISTING_GRID_STATUS_COL
            + LISTING_GRID_GAP * 2.0, w);
        // Approved list margins: 10px box plus 8px inner
        // breathing equals 18px on both sides, and the age
        // inset is that same inner breathing.
        assert_eq!(LISTING_BOX_MARGIN_X, 10.0);
        assert_eq!(LISTING_INNER_PADDING_X, 8.0);
        assert_eq!(LISTING_CONTENT_INSET_X, 18.0);
        assert_eq!(LISTING_AGE_RIGHT_INSET,
            LISTING_INNER_PADDING_X);
        // Conversion option B stays scoped to parentheses.
        assert_eq!(FONT_CONVERSION, "InterMediumConversion");
        assert_eq!(CONVERSION_FONT_SIZE, 10.5);
        assert_eq!(CONVERSION_COLOR, (0x93, 0xa0, 0xb4));
        assert!(CONVERSION_FONT_SIZE < LISTING_PRICE_FONT_SIZE);
        // Status slot + gap + age slot fill the status column
        // exactly; age text ends one inset inside the table
        // edge, under the Listed header (Leonardo 2026-12-26:
        // flush "ago" crossed the table line).
        assert_eq!(LISTING_STATUS_SLOT + 6.0 + LISTING_AGE_SLOT,
            LISTING_GRID_STATUS_COL);
        assert!(LISTING_AGE_RIGHT_INSET >= 6.0
            && LISTING_AGE_RIGHT_INSET < LISTING_AGE_SLOT / 2.0);
        // Footer groups + gaps + Ready budget fit the padded width.
        let groups: f32 = FOOT_GROUP_WIDTHS.iter().sum();
        assert!(groups + FOOT_GAP * 4.0 + 110.0 <= w - FOOT_PADDING_X * 2.0,
            "footer {groups}");
    }
    #[test] fn currency_polish_approved_measures() {
        // Approved mockup: art bigger, discreet frame, main
        // price in focus, summary one section, table rows
        // breathing, official icons only (art fits the box).
        assert_eq!((CURRENCY_ART_W, CURRENCY_ART_H), (132.0, 104.0));
        assert!(CURRENCY_ART_IMG_W < CURRENCY_ART_W);
        assert!(CURRENCY_ART_IMG_H < CURRENCY_ART_H);
        assert_eq!(CURRENCY_PRICE_FONT, 47.0);
        assert_eq!(CURRENCY_PRICE_ICON, 38.0);
        assert_eq!(CURRENCY_PRICE_NAME_SIZE, 18.0);
        assert_eq!(CURRENCY_SUMMARY_H, 72.0);
        assert_eq!(CURRENCY_ROW_H, 40.0);
        assert_eq!(CURRENCY_BG, (0x1d, 0x28, 0x36));
        assert_eq!(CURRENCY_BORDER, (0x34, 0x40, 0x52));
    }
    #[test] fn elemental_chips_fit_inline_at_design_width() {
        // Elemental DPS text budget 130px + gap + shrunk chips
        // + Pseudo origin budget must fit the mod text column
        // on the same one line, never pushing into Min/Max.
        let line = 100.0 + ELEMENTAL_CHIPS_GAP_AFTER_TEXT
            + elemental_chips_width() + 8.0 + 42.0;
        assert!(line <= mod_text_width(DESIGN_WIDTH - 10.0),
            "elemental line {line}");
        assert_eq!(elemental_chips_width(), 172.0);
        assert_eq!(ELEMENTAL_CHIP_HEIGHT, 16.0);
        assert_eq!(ELEMENTAL_CHIP_FONT_SIZE, 9.0);
    }
    #[test] fn compact_option_b_rows() {
        // One respirando line per mod: 9px padding above and
        // below the approved 44 by 26 Min/Max boxes,
        // listings row 28px, header chips one 22px row.
        assert_eq!(MOD_INPUT_WIDTH, 44.0);
        assert_eq!(MOD_INPUT_HEIGHT, 26.0);
        assert_eq!(MOD_INPUT_GAP, 16.0);
        assert_eq!(HYBRID_MOD_ROW_H, 52.0);
        assert_eq!(HYBRID_MOD_INPUT_HEIGHT, 18.0);
        assert_eq!(HYBRID_MOD_STACK_GAP, 6.0);
        assert_eq!(HYBRID_MOD_CONTENT_H, 42.0);
        assert_eq!(hybrid_mod_input_height(1), 18.0);
        assert_eq!(hybrid_mod_input_height(2), 18.0);
        assert_eq!(hybrid_mod_input_height(3), 10.0);
        // Narrow, design and wide overlays all solve exactly:
        // the wider Min/Max gap comes out of the text column,
        // never out of the row edge.
        for w in [440.0, 500.0, 560.0, 750.0] {
            assert_eq!(PANEL_PADDING_X * 2.0 + MOD_GRID_CHECK_COL
                + mod_text_width(w) + MOD_TIER_COL
                + MOD_GRID_INPUT_COL * 2.0 + MOD_GRID_GAP * 2.0
                + MOD_INPUT_GAP, w, "width {w}");
        }
        assert_eq!(ORIGIN_ICON_SIZE, 14.0);
        assert_eq!(ORIGIN_ICON_SLOT, 18.0);
        assert_eq!(MOD_PADDING_Y, 9.0);
        assert_eq!(MOD_ROW_H, 44.0);
        // Input galley centered in its box, never top-glued.
        assert_eq!(MOD_INPUT_PADDING_Y * 2.0 + 15.0, MOD_INPUT_HEIGHT);
        assert_eq!(TIER_FONT_SIZE, 11.0);
        assert!(TOOLTIP_PADDING_X >= 12.0 && TOOLTIP_PADDING_Y >= 10.0);
        assert_eq!(LISTING_PADDING_Y * 2.0 + LISTING_ICON_SIZE, 28.0);
        assert_eq!(HEADER_LABEL_ROW_H, 22.0);
        assert!(TOP_PADDING_Y * 2.0 + TOP_ORB_SIZE <= 48.0);
        // Eight mods still save 160px against the old
        // two-line ~50px rows, listings near mid-overlay.
        assert!(MOD_ROW_H < 50.0);
    }
    #[test] fn quick_v13_origin_styles_stronger_red_green() {
        let cow = quick_mod_style(Some("Forgemark"));
        assert_eq!(cow.text, QUICK_RED);
        assert!(cow.panel.is_some() && !cow.show_tier);
        assert!(QUICK_RED.1 < origin_color("Forgemark").1);
        let des = quick_mod_style(Some("Desecrated"));
        assert_eq!(des.text, QUICK_GREEN);
        assert_eq!(des.tier, QUICK_GREEN);
        assert!(des.panel.is_some() && des.show_tier);
        assert!(QUICK_GREEN.0 < origin_color("Desecrated").0);
        let frac = quick_mod_style(Some("Fractured"));
        assert!(frac.panel.is_none() && frac.show_tier);
        assert_eq!(frac.tier, QUICK_TIER_COLOR);
        let ess = quick_mod_style(Some("Essence"));
        assert!(ess.panel.is_none() && ess.show_tier);
        assert_eq!(ess.tier, QUICK_TIER_COLOR);
        assert_eq!(quick_mod_style(None).tier, QUICK_TIER_COLOR);
        assert_eq!(quick_mod_style(None).text, QUICK_MOD_COLOR);
        assert_ne!(QUICK_MOD_COLOR, MOD_LINE_COLOR);
        assert!(QUICK_MOD_COLOR.2 > QUICK_MOD_COLOR.0
            && QUICK_MOD_COLOR.0 < 0x90,
            "default quick writing is darker blue");
        // Full origin matrix, not only CoW red: every
        // special origin keeps its own quick color.
        for (origin, color) in [
            ("Forgemark", QUICK_RED), ("Bloodmark", QUICK_RED),
            ("Desecrated", QUICK_GREEN),
            ("Veiled", QUICK_GREEN),
            ("Fractured", origin_color("Fractured")),
            ("Essence", origin_color("Essence")),
            ("Crafted", origin_color("Crafted")),
            ("Breach", origin_color("Breach")),
            ("Mutated", origin_color("Mutated")),
            ("Corrupted", origin_color("Corrupted")),
            ("Enchant", origin_color("Enchant")),
            ("Rune", origin_color("Rune")),
        ] {
            assert_eq!(quick_mod_style(Some(origin)).text, color,
                "{origin} quick color");
            assert_ne!(color, QUICK_MOD_COLOR, "{origin} plain");
        }
        assert_eq!(quick_panel_height(100.0, 300.0), 612.0);
        assert_eq!(quick_list_height(512.0, 900.0), 512.0);
        // Dynamic height, bottom aligned, top capped at
        // halfway through the mods band. Tall overlay,
        // mods band center 440, content 700 fits under
        // the cap only partly: panel fills 440..1080.
        assert_eq!(quick_dynamic_geometry(0.0, 1080.0,
            Some(440.0), 700.0), (440.0, 640.0));
        // Few mods: content 500 is the height, panel sits
        // on the overlay bottom below the cap line.
        assert_eq!(quick_dynamic_geometry(0.0, 1080.0,
            Some(440.0), 500.0), (580.0, 500.0));
        // Many mods on a tall overlay: cap is the mods
        // halfway line, rest scrolls inside.
        assert_eq!(quick_dynamic_geometry(20.0, 1440.0,
            Some(520.0), 1200.0), (520.0, 940.0));
        // No measured mods band falls back to halfway
        // through the overlay, still dynamic.
        assert_eq!(quick_dynamic_geometry(0.0, 1080.0,
            None, 400.0), (680.0, 400.0));
        // Short overlay keeps the usable minimum.
        assert_eq!(quick_dynamic_geometry(0.0, 600.0,
            Some(500.0), 900.0), (280.0, 320.0));
        assert_eq!(quick_dynamic_geometry(10.0, 0.0,
            None, 900.0), (10.0, 900.0));
        // Higher mockup: limit sits above mods halfway.
        // Band 290..590 center 440, limit 440-54=386.
        assert_eq!(quick_top_limit(290.0, 300.0), 386.0);
        assert!(quick_top_limit(290.0, 300.0) < 440.0);
        assert_eq!(quick_dynamic_geometry(0.0, 1080.0,
            Some(quick_top_limit(290.0, 300.0)), 900.0),
            (386.0, 694.0));
        assert!(QUICK_ART_H < 200.0 && QUICK_ART_W < 170.0);
        assert!(quick_mod_row_height("short", 408.0) == QUICK_MOD_ROW_H);
        assert!(quick_mod_row_height(
            "Gain a very long modifier line that wraps onto another line here",
            200.0) > QUICK_MOD_ROW_H);
        // Compact PoE spacing: staff with 9 mods, one
        // wrapping, fits the space above the top limit
        // on a 1080 overlay without scrolling; few mods
        // make a clearly shorter dynamic panel.
        let staff_rows = 8.0 * QUICK_MOD_ROW_H
            + quick_mod_row_height(
                "Gain 13(11-16)% of Elemental Damage as Extra Cold Damage",
                408.0);
        let staff_cat = 14.0 + QUICK_ART_H + 14.0 + 30.0
            + 3.0 * QUICK_SECTION_HEAD_H;
        let staff_h = quick_panel_height(staff_cat, staff_rows);
        assert!(staff_h <= 760.0,
            "reference staff height: {staff_h}");
        // Taller than the space under the top limit, the
        // panel fills that space and mods scroll inside
        // with plaque and footer fixed.
        assert_eq!(quick_dynamic_geometry(0.0, 1080.0,
            Some(quick_top_limit(290.0, 300.0)), staff_h),
            (386.0, 694.0));
        let few_h = quick_panel_height(staff_cat,
            3.0 * QUICK_MOD_ROW_H);
        assert!(few_h < staff_h - 100.0);
        // Approved socket fit on the final rendered art.
        assert_eq!(QUICK_HEADER_BG, (0x20, 0x2b, 0x39));
        assert_eq!(QUICK_HEADER_BORDER, (0x34, 0x40, 0x52));
        assert_eq!(QUICK_BODY_BG, APP_BG);
        assert_eq!(QUICK_PLAQUE_BG, (0x1a, 0x26, 0x38));
        assert_eq!(QUICK_HIDEOUT_TOP, (0xe8, 0xc8, 0x77));
        assert_eq!(QUICK_HIDEOUT_BOTTOM, (0xc9, 0xa4, 0x4c));
        assert_eq!(QUICK_HIDEOUT_BORDER, (0xf0, 0xce, 0x72));
        // Narrow staff art must not shrink sockets: panel
        // art height 138 reads exactly 44, 36 and 30 in
        // approved spacing option A.
        let one = quick_socket_geometry(1, 45.0, 138.0);
        assert_eq!(one.len(), 1);
        assert!((one[0].1 - 0.50).abs() < 0.001);
        assert!((one[0].2 - 44.0).abs() < 0.01);
        let two = quick_socket_geometry(2, 45.0, 138.0);
        assert!((two[0].1 - 0.30).abs() < 0.001);
        assert!((two[1].1 - 0.70).abs() < 0.001);
        assert!((two[0].2 - 36.0).abs() < 0.01);
        // Neighbouring rune borders keep breathing room,
        // never the old glued 0.6px gap.
        assert!((two[1].1 - two[0].1) * 138.0 - two[0].2 > 19.0);
        let staff = quick_socket_geometry(2, 104.0, 138.0);
        assert!((staff[0].2 - 36.0).abs() < 0.01);
        let three = quick_socket_geometry(3, 45.0, 138.0);
        assert_eq!(three.iter().map(|g| g.1).collect::<Vec<_>>(),
            vec![0.23, 0.50, 0.77]);
        assert!((three[0].2 - 30.0).abs() < 0.01);
        assert!((three[1].1 - three[0].1) * 138.0
            - three[0].2 > 7.0);
        assert!(quick_socket_geometry(0, 104.0, 184.0).is_empty());
        // Plaque one line fit: short names keep full size,
        // long names of every quick type shrink by the
        // exact factor instead of wrapping over the base.
        // Inner width at the 560 panel is 448.
        assert_eq!(quick_plaque_fit_scale(300.0, 448.0), 1.0);
        for measured in [520.0, 640.0, 900.0] {
            let s = quick_plaque_fit_scale(measured, 448.0);
            assert!(s < 1.0 && measured * s <= 448.01,
                "measured {measured} scale {s}");
        }
        assert_eq!(quick_plaque_fit_scale(0.0, 448.0), 1.0);
        assert_eq!(quick_art_height("Staves"), QUICK_ART_H);
        assert_eq!(quick_art_height("Waystones"), QUICK_ART_SMALL_H);
        // Section spacing stays light and compact.
        assert_eq!(quick_section_gap("Enchant", "Enchant"), 0.0);
        assert_eq!(quick_section_gap("Enchant", "Prefix"),
            QUICK_ENCHANT_TO_MODS_GAP);
        assert_eq!(quick_section_gap("Implicit", "Enchant"),
            QUICK_SECTION_GAP);
        assert_eq!(quick_section_gap("Prefix", "Suffix"),
            QUICK_SECTION_GAP);
        assert!(QUICK_ENCHANT_TO_MODS_GAP <= 8.0);
        // Conversion glued under the price, clear of the
        // detached second line near the footer bottom.
        assert_eq!(QUICK_FOOTER_CONVERSION_BELOW_PRICE, 19.0);
        // Price group optical center equals button center,
        // with and without the glued conversion.
        let (button, price, conversion) =
            quick_footer_price_centers(false);
        assert_eq!(button, QUICK_FOOTER_H / 2.0);
        assert_eq!(price, button);
        assert_eq!(conversion, None);
        let (button, price, conversion) =
            quick_footer_price_centers(true);
        let conversion = conversion.unwrap();
        assert_eq!((price + conversion) / 2.0, button);
        assert_eq!(conversion - price,
            QUICK_FOOTER_CONVERSION_BELOW_PRICE);
        assert!(conversion
            < QUICK_FOOTER_H - QUICK_FOOTER_SECOND_LINE_FROM_BOTTOM);
        assert_eq!(QUICK_FOOTER_PRICE_ICON,
            QUICK_FOOTER_PRICE_LINE_H);
        for (tex_w, tex_h) in [(108.0, 108.0), (64.0, 128.0),
            (128.0, 64.0), (256.0, 64.0), (0.0, 0.0)] {
            let (w, h, uv_l, uv_r) =
                quick_currency_icon_geometry(tex_w, tex_h);
            assert_eq!(h, QUICK_FOOTER_PRICE_LINE_H);
            assert!(w <= QUICK_FOOTER_PRICE_ICON_MAX_W);
            assert!(uv_l >= 0.0 && uv_r <= 1.0 && uv_r > uv_l);
        }
    }
    #[test] fn quick_view_eye_hover_is_white() {
        // Leonardo 2026-12-27: hover only highlights the eye
        // white, quick view itself opens on click.
        assert_eq!(EYE_HOVER_COLOR, (0xff, 0xff, 0xff));
        assert_ne!(EYE_COLOR, EYE_HOVER_COLOR);
    }
    #[test] fn quick_view_eye_active_stays_white() {
        // Leonardo 2026-12-27: the open listing eye stays white
        // without hover, marking which quick view is active.
        assert_eq!(EYE_ACTIVE_COLOR, (0xff, 0xff, 0xff));
        assert_eq!(eye_color(true, false), EYE_ACTIVE_COLOR);
        assert_eq!(eye_color(true, true), EYE_ACTIVE_COLOR);
        assert_eq!(eye_color(false, true), EYE_HOVER_COLOR);
        assert_eq!(eye_color(false, false), EYE_COLOR);
    }
    #[test] fn default_mod_text_is_f5f5f5() {
        assert_eq!(MOD_LINE_COLOR, (0xf5, 0xf5, 0xf5));
        // Listing level and time share the mod text color.
        assert_eq!(LISTING_LEVEL_COLOR, MOD_LINE_COLOR);
        assert_eq!(LISTING_AGE_COLOR, MOD_LINE_COLOR);
    }
    #[test] fn range_color_is_whiteish_not_yellow() {
        let (r, g, b) = RANGE_COLOR;
        assert!(r > 220 && g > 210 && b > 190, "range {RANGE_COLOR:?}");
        assert!(r - b < 40, "range must not read yellow {RANGE_COLOR:?}");
    }
    #[test] fn compare_geometry_solves_exactly() {
        // Screenshot-test logic: at panel width and narrower
        // (scrollbar stolen), columns sum exact, no overflow.
        for available in [536.0, 524.0, 488.0] {
            let l = compare_layout(available);
            assert_eq!(l.card_w * 2.0 + COMPARE_CARD_GAP, available);
            assert_eq!(COMPARE_CARD_PADDING * 2.0 + l.name_w, l.card_w);
            assert_eq!(l.inner_w + COMPARE_CARD_PADDING * 2.0, l.card_w);
            assert!(l.header_text_w > 40.0);
            // Same height both sides regardless of which is longer.
            assert_eq!(compare_row_height(Some("+38% to Lightning Resistance"),
                                          Some("+31% to Cold Resistance"), l.name_w),
                       compare_row_height(Some("+31% to Cold Resistance"),
                                          Some("+38% to Lightning Resistance"), l.name_w));
            assert!(compare_row_height(None, None, l.name_w) >= 25.0);
        }
    }

    #[test] fn compare_long_names_truncate_inside_card_at_560() {
        // Leonardo 2026-12-25: after quick view narrowed to 560,
        // long names wrapped and broke the card layout. Header
        // text (beside 64px art + gap) and rune text (beside the
        // 24px socket + gap) get exact one-line budgets inside
        // the card; the renderer truncates to these widths.
        let l = compare_layout(COMPARE_WIDTH - COMPARE_PADDING * 2.0);
        assert_eq!(l.card_w, 260.0);
        assert_eq!(l.inner_w, 236.0);
        let header_text_w = l.inner_w - 74.0;
        let rune_text_w = l.inner_w - COMPARE_RUNE_ICON - 8.0;
        assert_eq!(header_text_w, 162.0);
        assert_eq!(rune_text_w, 204.0);
        assert!(header_text_w + 74.0 + COMPARE_CARD_PADDING * 2.0 == l.card_w);
        assert!(rune_text_w + COMPARE_RUNE_ICON + 8.0
            + COMPARE_CARD_PADDING * 2.0 == l.card_w);
    }

    #[test] fn compare_long_mods_get_taller_rows() {
        // Realistic long mods from Leonardo items: height grows
        // with wrapped lines, identical whichever side is longer,
        // header columns fit inside the card.
        let l = compare_layout(524.0);
        let long = "Gain 49% of Damage as Extra Chaos Damage";
        let longer = "+2 to Level of all Spell Skills and 38% increased Cast Speed with Minions and 49% of Damage as Extra Chaos Damage";
        let h_long = compare_row_height(Some(long), Some("+38% to Cold Resistance"), l.name_w);
        let h_longer = compare_row_height(Some(longer), Some(long), l.name_w);
        assert!(h_long >= 25.0, "long mod row {h_long}");
        assert!(h_longer > h_long, "{h_longer} vs {h_long}");
        assert_eq!(h_longer, compare_row_height(Some(long), Some(longer), l.name_w));
        assert_eq!(COMPARE_CARD_PADDING * 2.0 + l.header_text_w, l.card_w);
        assert!(l.name_w >= 120.0, "name column usable: {}", l.name_w);
    }
    #[test] fn compare_header_socket_rune_rows_aligned() {
        assert_eq!(compare_header_height(0), COMPARE_HEADER_H + COMPARE_TOTAL_LINE_H + COMPARE_SOCKET_LINE_H);
        assert_eq!(compare_header_height(3), COMPARE_HEADER_H + COMPARE_TOTAL_LINE_H + COMPARE_SOCKET_LINE_H + 3.0 * COMPARE_RUNE_ROW_H);
        assert!(COMPARE_RUNE_ROW_H >= COMPARE_RUNE_ICON);
        // Aligned mod rows: same height whichever side is longer,
        // never below the 42px floor both renderers share.
        let inner = compare_layout(524.0).inner_w;
        assert_eq!(compare_mod_row_height(Some("Gain 49% of Damage as Extra Chaos Damage"), None, inner),
                   compare_mod_row_height(None, Some("Gain 49% of Damage as Extra Chaos Damage"), inner));
        assert!(compare_mod_row_height(Some("+78 to maximum Mana"), Some("+40% to Fire Resistance"), inner) >= 44.0);
        // Leonardo 2026-12-25: long quick-view mod names stay
        // on one truncated line, never wrap or push the tier to
        // the line below, so screenshot mods keep fixed height.
        let inner560 = compare_layout(COMPARE_WIDTH - COMPARE_PADDING * 2.0).inner_w;
        assert_eq!(compare_mod_row_height(
            Some("+5 to Level of all Chaos Spell Skills"),
            Some("+5 to Level of all Chaos Spell Skills"), inner560), 44.0);
        assert_eq!(compare_mod_row_height(
            Some("Gain 11% of Elemental Damage as Extra Cold Damage"),
            Some("Gain 16% of Elemental Damage as Extra Cold Damage  (+5)"),
            inner560), 44.0);
    }
    #[test] fn compare_panel_height_fits_all_rows() {
        // 1 implicit + 6 explicit typical belt/gloves: height
        // grows with every row and group, padding included.
        let inner = compare_layout(COMPARE_WIDTH - COMPARE_PADDING * 2.0).inner_w;
        let row = compare_mod_row_height(Some("+78 to maximum Mana"),
            Some("+40% to Fire Resistance"), inner);
        let h7 = compare_panel_height(1, 2, row * 7.0, 7);
        let h1 = compare_panel_height(1, 1, row, 1);
        assert!(h7 > h1 + row * 5.0, "{h7} vs {h1}");
        assert!(h7 >= COMPARE_PADDING * 2.0 + 40.0 + row * 7.0);
        assert_eq!(compare_panel_height(0, 0, 0.0, 0),
            COMPARE_PADDING * 2.0 + 40.0
            + compare_header_height(0) + 28.0 + COMPARE_SOCKET_LINE_H + 12.0 + 18.0);
    }
    #[test] fn verisium_redesign_values_pinned() {
        // Approved design: dark green pill, white text legible,
        // title art 64, row art 34, price image 26 + number + name.
        assert_eq!(VERISIUM_BEST_PICK_BG, (0x1f, 0x7a, 0x3a));
        assert_eq!(VERISIUM_BEST_CARD_BG, (0x1e, 0x2b, 0x3a));
        assert_eq!(VERISIUM_BEST_CARD_BORDER, (0x3f, 0x8a, 0x5c));
        assert_eq!(VERISIUM_CARD_BG, (0x18, 0x23, 0x31));
        assert_eq!(VERISIUM_TITLE_ICON, 64.0);
        assert_eq!(VERISIUM_ROW_ICON, 34.0);
        assert_eq!(VERISIUM_PRICE_ICON, 26.0);
        assert!(VERISIUM_PRICE_FONT <= VERISIUM_PRICE_ICON);
        // One reward is one compact row, never full height.
        assert_eq!(VERISIUM_CARD_H, 70.0);
        assert_eq!(VERISIUM_BEST_CARD_H, 76.0);
    }
    #[test] fn verisium_list_anchors_top_dynamic_height() {
        // One best reward: badge room + card + gap only,
        // far below a full overlay viewport.
        let one = verisium_content_height(&[true]);
        assert_eq!(one, VERISIUM_BADGE_ROOM + 76.0 + 10.0);
        // Badge top sits 4px below the scroll clip top.
        assert_eq!(VERISIUM_BADGE_ROOM - VERISIUM_BEST_PICK_H / 2.0, 4.0);
        // Card margins equal, strip inside the left margin.
        let (left, card_w, right) = verisium_card_geometry(480.0);
        assert_eq!(left, right);
        assert_eq!(left + card_w + right, 480.0);
        assert!(VERISIUM_STRIP_CENTER_X + 5.0 < left);
        // Wrapped name grows the card, short name stays compact.
        assert_eq!(verisium_card_height(true, 20.0, 24.0),
            VERISIUM_BEST_CARD_H);
        assert!(verisium_card_height(true, 38.0, 24.0)
            > VERISIUM_BEST_CARD_H);
        assert_eq!(verisium_content_height_cards(&[(true, 78.0)]),
            VERISIUM_BADGE_ROOM + 78.0 + VERISIUM_LIST_GAP);
        assert_eq!(verisium_list_height(one, 900.0), one);
        // Many rewards fill, then scroll inside available.
        let many = verisium_content_height(&[true; 12]);
        assert!(many > 900.0);
        assert_eq!(verisium_list_height(many, 900.0), 900.0);
        assert_eq!(verisium_content_height(&[]), 0.0);
        // Position strip only with lines to compare.
        assert!(!verisium_strip_visible(0));
        assert!(!verisium_strip_visible(1));
        assert!(verisium_strip_visible(2));
        assert!(verisium_strip_visible(9));
    }
    #[test] fn reference_values_pinned() {
        assert_eq!(APP_BG, (0x1d, 0x26, 0x33)); assert_eq!(SELECTION_PURPLE, (0xa1,0x6b,0xea));
        assert_eq!(CHECK_SIZE, 17.0); assert_eq!(TIER_BG, (0xc9, 0x97, 0x1c));
        assert_eq!(META_LINE_HEIGHT, 1.5);
        assert_eq!(PRICE_MAIN_SIZE, 30.0); assert_eq!(PRICE_ALT_SIZE, 17.0);
        // Smaller header art, standardized mod type scale.
        assert_eq!(ITEM_IMG_BOX, 64.0); assert_eq!(ITEM_IMG_H, 82.0);
        assert_eq!(RUNE_CIRCLE_SIZE, 12.0);
        assert_eq!(SOCKET_INPUT_WIDTH, 30.0); // visible type-in box
        assert_eq!(SUGGESTED_WIDTH, 118.0);
        assert!(SUGGESTED_FONT_SIZE > PRICE_SUB_SIZE * 2.0);
        assert_eq!(MOD_FONT_SIZE, 14.0); // mockup aprovado
        assert_eq!(MOD_FONT_MIN_SIZE, MOD_FONT_SIZE); // all 13, overflow truncates
        assert_eq!(MOD_VAL_SIZE, MOD_LINE_SIZE - 1.0); // mod numbers a touch smaller
        assert_eq!(COMPARE_MOD_SIZE, MOD_FONT_SIZE);
        // Tier digit one step up so Cinzel reads (Leonardo).
        assert_eq!(TIER_FONT_SIZE, 11.0);
        assert_eq!(COMPARE_TIER_FONT_SIZE, MOD_SECONDARY_SIZE);
        assert_eq!(MOD_INPUT_FONT_SIZE, MOD_SECONDARY_SIZE);
        // Age digits smaller than the listing label (Leonardo).
        assert!(LISTING_AGE_NUMBER_SIZE < LISTING_FONT_SIZE);
    }
    #[test] fn tier_styles_read_apart() {
        // Leonardo 2026-12-27: every tier solid gold read as
        // one tier. T1 filled amber, T2 gold outline, T3
        // light gray, T4/T5 muted, all distinct.
        let styles: Vec<_> = (1..=5u8).map(tier_style).collect();
        for i in 0..styles.len() {
            for j in i + 1..styles.len() {
                assert_ne!(styles[i], styles[j], "tiers {} and {}", i + 1, j + 1);
            }
        }
        assert_eq!(tier_style(1).0, Some(TIER_BG));
        assert_eq!(tier_style(2).0, None);
        assert_eq!(tier_style(3).0, None);
    }
}
