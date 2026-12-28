//! Embedded official Waystone tier art, instant at parse.
use crate::parser::Item;
macro_rules! tier { ($n:literal) => { include_bytes!(concat!("../../../assets/waystone/tier", stringify!($n), ".webp")).as_slice() }; }
pub fn waystone_icon(tier: u32) -> Option<&'static [u8]> {
    Some(match tier {
        1=>tier!(1),2=>tier!(2),3=>tier!(3),4=>tier!(4),5=>tier!(5),6=>tier!(6),
        7=>tier!(7),8=>tier!(8),9=>tier!(9),10=>tier!(10),11=>tier!(11),12=>tier!(12),
        13=>tier!(13),14=>tier!(14),15=>tier!(15),16=>tier!(16),_=>return None })
}
pub fn instant_item_icon(item: &Item) -> Option<&'static [u8]> {
    // Identified uniques have their own official art. Embedded
    // base art must never stand in for it: Bonemeld (Gold
    // Amulet) showed the normal Gold Amulet (Leonardo
    // 2026-12-26). Unidentified uniques still read as base.
    if item.rarity == "Unique" && !item.name.is_empty() && item.name != item.base {
        return None;
    }
    if let Some(icon) = item.waystone_tier.and_then(waystone_icon) { return Some(icon); }
    // Embedded official base art must actually be used. The
    // Obsidian Dagger asset existed but was never wired here,
    // so Leonardo kept seeing a blank box (2026-12-25).
    Some(match item.base.as_str() {
        "Obsidian Dagger" => include_bytes!("../../../assets/base/obsidian-dagger.webp").as_slice(),
        "Gold Amulet" => include_bytes!("../../../assets/base/gold-amulet.webp").as_slice(),
        "Pearl Ring" => include_bytes!("../../../assets/base/pearl-ring.webp").as_slice(),
        "Voltaic Staff" => include_bytes!("../../../assets/base/voltaic-staff.webp").as_slice(),
        _ => return None,
    })
}
pub fn item_icon_key(item: &Item) -> String {
    if let Some(t) = item.waystone_tier { format!("Waystone Tier {t}") }
    // v2: older builds cached embedded base art under the
    // unique name (Bonemeld), so that disk entry is poisoned
    // and must never be read again.
    else if item.rarity == "Unique" && !item.name.is_empty() && item.name != item.base {
        format!("unique-v2-{}", item.name)
    }
    // v3: the unversioned base key is poisoned on Leonardo
    // PC. Topaz Ring disk cache held a dark brown ring,
    // 6393 bytes, while the official TopazRing art is the
    // yellow silver ring he sent, 6568 bytes from the CDN.
    // An older build saved wrong art under the plain base
    // name and every later check read it instant, preload
    // skipped because art was already present. Versioned
    // key never reads that entry again.
    else { format!("base-v3-{}", item.base) }
}
#[cfg(test)] mod tests {
    use super::*; use crate::parse_item;
    #[test] fn all_tiers_embedded_distinct() {
        let mut s = std::collections::HashSet::new();
        for t in 1..=16 { let i = waystone_icon(t).unwrap();
            assert_eq!(&i[0..4], b"RIFF"); assert!(s.insert(i)); }
        assert!(waystone_icon(17).is_none());
    }
    #[test] fn obsidian_dagger_embedded_art_is_used() {
        let it = parse_item("Item Class: Daggers\nRarity: Magic\nObsidian Dagger\n--------\nItem Level: 80\n--------\nUnidentified (Tier 5)");
        let icon = instant_item_icon(&it).expect("embedded Obsidian Dagger art");
        assert_eq!(&icon[0..4], b"RIFF");
    }
    #[test] fn identified_unique_never_gets_embedded_base_art() {
        let unique = parse_item("Item Class: Amulets\nRarity: Unique\nBonemeld\nGold Amulet\n--------\nItem Level: 79");
        assert!(instant_item_icon(&unique).is_none());
        assert_eq!(item_icon_key(&unique), "unique-v2-Bonemeld");
        let rare = parse_item("Item Class: Amulets\nRarity: Rare\nDoom Torc\nGold Amulet\n--------\nItem Level: 79");
        assert!(instant_item_icon(&rare).is_some());
        assert_eq!(item_icon_key(&rare), "base-v3-Gold Amulet");
    }
    #[test] fn rare_base_art_key_never_reads_poisoned_cache() {
        // Rift Loop, Topaz Ring: disk cache instant art was
        // a dark brown ring, not the yellow silver Topaz
        // Ring art. The plain base key entry is poisoned.
        let ring = parse_item("Item Class: Rings\nRarity: Rare\nRift Loop\nTopaz Ring\n--------\nItem Level: 81");
        assert_eq!(item_icon_key(&ring), "base-v3-Topaz Ring");
    }
    #[test] fn tier15_instant_before_search() {
        let it = parse_item("Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\n--------\nItem Level: 79");
        assert!(instant_item_icon(&it).is_some());
        assert_eq!(item_icon_key(&it), "Waystone Tier 15");
    }
}
