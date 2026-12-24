# Design fidelity: reference HTML to egui

Source of truth: `vaal-value-overlay-original.html`, the approved
pre-settings design. Every value below is extracted from its CSS
into a named constant in `crates/core/src/design.rs`. The overlay
sets egui `item_spacing` to zero everywhere (global style plus
every band, cell and row) and adds space explicitly from these
constants. No eyeballing, no egui default spacing, no percent
column widths, no default checkbox, no separators where the CSS
has border-top, no tooltip on the eye.

Fonts: embedded Inter Regular, Bold and ExtraBold
(`assets/fonts/`, SIL OFL 1.1 license included). Proportional and
Monospace families are Inter Regular, custom family InterBold is
CSS weight 700, InterExtraBold is weights 800 and 900. The eframe
`default_fonts` feature is removed, so no default font is bundled
or used. Line height is explicit on every text run:
`LINE_HEIGHT_NORMAL` 1.21 from Inter font metrics (browser
`normal`), `.meta` 1.5. Letter-spacing .11em uses egui
`extra_letter_spacing` at exactly size times 0.11.

Fixed grids solve at 512 logical width (`DESIGN_WIDTH`), the
640 physical overlay at 125 percent DPI. The 1fr column is always
total minus fixed columns, gaps and padding, solved by
`item_text_width`, `price_main_width`, `mod_text_width`,
`listing_price_width` and `header_league_width`, unit tested to
sum exactly at 512. The scrollbar is floating and allocates no
width, so it never shrinks the grid. The app border is 1px square
and content insets by it, like CSS border-box.

Leonardo later rules kept on top of the reference: single column
listings below modifiers (not the HTML 1.2fr/0.8fr side grid), X
close slot reserved in the header, overlay fixed beside the
character inventory, currency name shown for every non-Divine
currency, checked age in the item meta. The HTML max-width 640px
media query is intentionally not applied: at 512 the meta column
and all price columns stay visible per those rules.

## CSS selector to Rust constant

| CSS | HTML value | Rust constant |
|---|---|---|
| .app background | #2b2e36 | APP_BG |
| .app color | #e6e2d6 | APP_TEXT |
| .app border | 1px solid #555145, square | APP_BORDER, APP_BORDER_WIDTH, APP_RADIUS |
| .app font-family | Inter | FONT_FAMILY, FONT_BOLD, FONT_XBOLD |
| line-height normal | Inter metrics 1.21 | LINE_HEIGHT_NORMAL |
| .top padding | 10px 12px | TOP_PADDING_Y, TOP_PADDING_X |
| .top background | #33353e | TOP_BG |
| .top border-bottom | 1px #484a54 | TOP_BORDER_BOTTOM |
| .top font-size, color | 11px, #b3afa3 | TOP_FONT_SIZE, TOP_TEXT |
| .top gap | 14px | TOP_GAP |
| .top .left gap | 9px | TOP_LEFT_GAP |
| .top orb img | 26px | TOP_ORB_SIZE |
| .league | #e3bc5e, 800, 12px | LEAGUE_COLOR, LEAGUE_FONT_SIZE |
| .rate gap | 6px | RATE_GAP |
| .rate img | 20px | RATE_ICON_SIZE |
| .rate b color | #fff | RATE_VALUE_COLOR |
| header X slot (later rule) | 30px wide, 26px row | HEADER_CLOSE_WIDTH, HEADER_CLOSE_HEIGHT, HEADER_CLOSE_GAP |
| .item grid | 64px 1fr auto, gap 12px | ITEM_IMG_BOX, item_text_width, META_WIDTH, ITEM_GRID_GAP |
| .item padding, background | 12px, #30323a | ITEM_PADDING, ITEM_BG |
| .itemimg | 64px, #23242a, border #484c58 | ITEM_IMG_BOX, ITEM_IMG_BG, ITEM_IMG_BORDER |
| .itemimg img | max 60px | ITEM_IMG_MAX |
| .item h2 | 16px, #f0d48a, bold | ITEM_NAME_SIZE, ITEM_NAME_COLOR |
| .grants | margin-top 4px, 11.5px, #969184, gap 6px, icon 22px | GRANTS_MARGIN_TOP, GRANTS_FONT_SIZE, GRANTS_COLOR, GRANTS_GAP, GRANTS_ICON_SIZE |
| .item p | margin-top 3px, 11px, #b3afa3 | ITEM_SUB_MARGIN_TOP, ITEM_SUB_FONT_SIZE, ITEM_SUB_COLOR |
| .meta | right, 11px, #b3afa3, line-height 1.5 | META_FONT_SIZE, META_COLOR, META_LINE_HEIGHT, META_WIDTH |
| .props | gap 7px, padding 9px 12px, #2d2f37, border-top #3a3c46 | PROPS_GAP, PROPS_PADDING_Y, PROPS_PADDING_X, PROPS_BG, PROPS_BORDER_TOP |
| .chip | #17181d, radius 4px, padding 4px 8px, 11px, #d8d2c2 | CHIP_BG, CHIP_RADIUS, CHIP_PADDING_Y, CHIP_PADDING_X, CHIP_FONT_SIZE, CHIP_COLOR |
| .chip b | #fff | CHIP_VALUE_COLOR |
| .chip.hot | #e3bc5e | CHIP_HOT_COLOR |
| .chip.corrupt | #ff9a9a | CHIP_CORRUPT_COLOR |
| .price grid | 1fr auto auto auto, gap 22px | price_main_width, PRICE_ALT_WIDTH, PRICE_GRID_GAP |
| .price padding, background, border-top | 12px 14px, #32302c, #52483a | PRICE_PADDING_Y, PRICE_PADDING_X, PRICE_BG, PRICE_BORDER_TOP |
| .price small | 9.5px, letter-spacing .11em, uppercase, #a9a499, margin-bottom 3px | PRICE_SMALL_SIZE, PRICE_SMALL_LETTER_SPACING_EM, PRICE_SMALL_COLOR, PRICE_SMALL_MARGIN_BOTTOM |
| .main | 23px, 900, #fff, gap 7px, icon 25px | PRICE_MAIN_SIZE, PRICE_MAIN_COLOR, PRICE_MAIN_GAP, PRICE_MAIN_ICON |
| .sub | 11px, #b3afa3, margin-top 5px | PRICE_SUB_SIZE, PRICE_SUB_COLOR, PRICE_SUB_MARGIN_TOP |
| .sub b | #9ee6ae | PRICE_SUB_STRONG_COLOR |
| .alt .v | 17px, 900, right, gap 5px, icon 20px | PRICE_ALT_SIZE, PRICE_ALT_GAP, PRICE_ALT_ICON |
| .alt.quick .v | #9ee6ae | PRICE_ALT_QUICK_COLOR |
| .alt span | 10px, #969184 | PRICE_ALT_SPAN_SIZE, PRICE_ALT_SPAN_COLOR |
| .togglebar | padding 10px 14px, #2d2f37, border-bottom #41434d | TOGGLE_PADDING_Y, TOGGLE_PADDING_X, TOGGLE_BG, TOGGLE_BORDER_BOTTOM |
| .switchrow | gap 9px, 12px, small #969184 | SWITCHROW_GAP, SWITCHROW_FONT_SIZE, SWITCHROW_SMALL_SIZE, SWITCHROW_SMALL_COLOR |
| .switch | 42x23, radius 999, #454750, border #5b5e6a | SWITCH_WIDTH, SWITCH_HEIGHT, SWITCH_RADIUS, SWITCH_BG, SWITCH_BORDER |
| .switch knob | 17px, #d8d2c2, top 2 left 2 | SWITCH_KNOB_SIZE, SWITCH_KNOB_COLOR, SWITCH_KNOB_OFFSET |
| .panel | padding 11px 12px, #2d2f37 | PANEL_PADDING_Y, PANEL_PADDING_X, PANEL_BG |
| .panel border | #41434d | PANEL_BORDER |
| .panel-head | min-height 26px, margin-bottom 6px | PANEL_HEAD_MIN_HEIGHT, PANEL_HEAD_MARGIN_BOTTOM |
| .panel h3 | 10px, letter-spacing .11em, uppercase, #b3afa3 | PANEL_H3_SIZE, PANEL_H3_LETTER_SPACING_EM, PANEL_H3_COLOR |
| .trade-link | border #50525e, #373943, #e2ded2, padding 5px 9px, 11px 700 | TRADE_LINK_BORDER, TRADE_LINK_BG, TRADE_LINK_COLOR, TRADE_LINK_PADDING_Y, TRADE_LINK_PADDING_X, TRADE_LINK_FONT_SIZE |
| .mod grid | 18px 1fr 52px 52px, gap 8px | MOD_GRID_CHECK_COL, mod_text_width, MOD_GRID_INPUT_COL, MOD_GRID_GAP |
| .mod | padding 7px 0, border-top #3a3c46, align start | MOD_PADDING_Y, MOD_BORDER_TOP |
| .check | 15px, #d8b96a, #1c1a14, 10px 900, margin-top 2px | CHECK_SIZE, CHECK_BG, CHECK_COLOR, CHECK_FONT_SIZE, CHECK_MARGIN_TOP |
| .mod-line | 11px, #c7c3b7 | MOD_LINE_SIZE, MOD_LINE_COLOR |
| .val | 12.5px, 800, #fff | MOD_VAL_SIZE, MOD_VAL_COLOR |
| .origin | 10.5px, #969184, margin-top 2px | ORIGIN_SIZE, ORIGIN_COLOR, ORIGIN_MARGIN_TOP |
| .tier | margin-left 7px, 10px 900, padding 4px 7px, #c9971c, #fff | TIER_MARGIN_LEFT, TIER_FONT_SIZE, TIER_PADDING_Y, TIER_PADDING_X, TIER_BG, TIER_COLOR |
| .mod input | 52px, height 28px, #212228, border #50525e, #fff, padding 5px 6px, center, 12px | MOD_INPUT_WIDTH, MOD_INPUT_HEIGHT, MOD_INPUT_BG, MOD_INPUT_BORDER, MOD_INPUT_COLOR, MOD_INPUT_PADDING_Y, MOD_INPUT_PADDING_X, MOD_INPUT_FONT_SIZE |
| .listing grid | 1fr 42px 82px 18px, gap 7px | listing_price_width, LISTING_GRID_AGE_COL, LISTING_GRID_STATUS_COL, LISTING_GRID_ARROW_COL, LISTING_GRID_GAP |
| .listing | padding 7px 0, border-top #3a3c46, 12px | LISTING_PADDING_Y, LISTING_BORDER_TOP, LISTING_FONT_SIZE |
| .lprice | 900, #fff, gap 7px, icon 22px | LISTING_PRICE_COLOR, LISTING_PRICE_GAP, LISTING_ICON_SIZE |
| .eye | 16px, #969184 | EYE_SIZE, EYE_COLOR |
| .age | #b3afa3 | AGE_COLOR |
| .status dot | 8px, #69c779, right | STATUS_DOT_SIZE, STATUS_DOT_COLOR |
| .label | 10.5px, 600, #d9b45f | STATUS_LABEL_SIZE, STATUS_LABEL_COLOR |
| listing arrow | 15px, #8f8b7e, right | ARROW_SIZE, ARROW_COLOR |
| .foot | gap 14px, padding 9px 12px, #30323a, border-top #41434d, 11px, #b3afa3 | FOOT_GAP, FOOT_PADDING_Y, FOOT_PADDING_X, FOOT_BG, FOOT_BORDER_TOP, FOOT_FONT_SIZE, FOOT_COLOR, FOOT_GROUP_WIDTHS |
| .foot b | #e6e2d6 | FOOT_KEY_COLOR |
| .foot ready | right, #9ee6ae | FOOT_READY_COLOR |

## Eye hover compare panel

Hovering a listing eye opens a frameless compare viewport left of
the overlay (`COMPARE_WIDTH` 560, gap 8, right side only when the
left has no room), never a tooltip. Two cards side by side, Your
item vs Listing, official images both sides (listing icon fetched
by URL and cached, capped at 24 textures), name, base, item level,
grants and corrupted in each header, tier chip on your modifiers.
Implicit and explicit modifier rows align by normalized template
(numbers become #), listing value green when better or equal, red
when worse, first differing number decides. Listing price, age,
status and seller sit on one line at the bottom. The panel stays
while the eye or the panel is hovered, with a 300ms grace across
the gap (`COMPARE_HOVER_GRACE_MS`) and one scheduled wake to
close, no repaint loop.

Listing item data comes from the trade fetch result item object:
name, typeLine, ilvl, icon, rarity, corrupted, implicitMods,
explicitMods, fracturedMods, desecratedMods, craftedMods,
enchantMods, runeMods, properties, requirements and grants,
fixture tested in `crates/core/src/trade.rs`.
