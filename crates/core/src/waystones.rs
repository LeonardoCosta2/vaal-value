//! Embedded official Waystone tier art, instant at parse.
use crate::parser::Item;
macro_rules! tier { ($n:literal) => { include_bytes!(concat!("../../../assets/waystone/tier", stringify!($n), ".webp")).as_slice() }; }
pub fn waystone_icon(tier: u32) -> Option<&'static [u8]> {
    Some(match tier {
        1=>tier!(1),2=>tier!(2),3=>tier!(3),4=>tier!(4),5=>tier!(5),6=>tier!(6),
        7=>tier!(7),8=>tier!(8),9=>tier!(9),10=>tier!(10),11=>tier!(11),12=>tier!(12),
        13=>tier!(13),14=>tier!(14),15=>tier!(15),16=>tier!(16),_=>return None })
}
pub fn canonical_art_base(base: &str) -> &str {
    base.strip_prefix("Exceptional ")
        .or_else(|| base.strip_prefix("Superior "))
        .unwrap_or(base)
}
fn art_field(value: &str) -> String { format!("{}:{}", value.len(), value) }
pub fn unique_art_key(name: &str, base: &str) -> String {
    format!("art-v4|unique|{}|{}", art_field(name), art_field(canonical_art_base(base)))
}
pub fn currency_art_key(id: &str) -> String {
    format!("art-v4|currency|{}", art_field(id))
}
pub fn socketable_art_key(kind: &str, name: &str) -> String {
    format!("art-v4|socketable|{}|{}", art_field(kind), art_field(name))
}
pub fn listing_art_key(url: &str) -> String {
    // Two independent 64-bit hashes of the exact official URL.
    // The URL itself is identity for a listing icon; a readable
    // sanitized stem collided on punctuation and case.
    let mut a: u64 = 0xcbf29ce484222325;
    let mut b: u64 = 0x84222325cbf29ce4;
    for byte in url.bytes() {
        a ^= byte as u64; a = a.wrapping_mul(0x100000001b3);
        b ^= (byte as u64).rotate_left(17); b = b.wrapping_mul(0x100000001b3);
    }
    format!("art-v4|listing|{a:016x}{b:016x}")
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
    Some(match canonical_art_base(&item.base) {
        "Obsidian Dagger" => include_bytes!("../../../assets/base/obsidian-dagger.webp").as_slice(),
        "Gold Amulet" => include_bytes!("../../../assets/base/gold-amulet.webp").as_slice(),
        "Pearl Ring" => include_bytes!("../../../assets/base/pearl-ring.webp").as_slice(),
        "Voltaic Staff" => include_bytes!("../../../assets/base/voltaic-staff.webp").as_slice(),
        _ => return None,
    })
}
pub fn item_icon_key(item: &Item) -> String {
    // Art identity is structured and versioned. Old readable
    // keys could be poisoned by another item (Bonemeld base
    // art, Rift Loop brown ring) and are never read again.
    // Unique identity includes base because one unique name
    // can exist on more than one base. Unidentified unique
    // gets its own namespace, never the rare base namespace.
    let base = canonical_art_base(&item.base);
    if item.rarity == "Unique" && !item.unidentified
        && !item.name.is_empty() && item.name != item.base {
        return unique_art_key(&item.name, base);
    }
    if item.rarity == "Unique" {
        return format!("art-v4|unidentified-unique|{}|{}",
            art_field(&item.item_class), art_field(base));
    }
    if let Some(t) = item.waystone_tier {
        return format!("art-v4|waystone|{t}");
    }
    if item.is_gem() {
        return format!("art-v4|gem|{}|{}",
            art_field(&item.item_class), art_field(&item.name));
    }
    if item.rarity.eq_ignore_ascii_case("Currency")
        || crate::parser::is_exchange_item_class(&item.item_class) {
        return format!("art-v4|stackable|{}|{}",
            art_field(&item.item_class), art_field(&item.name));
    }
    format!("art-v4|base|{}|{}",
        art_field(&item.item_class), art_field(base))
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
        assert_eq!(item_icon_key(&unique), unique_art_key("Bonemeld", "Gold Amulet"));
        let rare = parse_item("Item Class: Amulets\nRarity: Rare\nDoom Torc\nGold Amulet\n--------\nItem Level: 79");
        assert!(instant_item_icon(&rare).is_some());
        assert!(item_icon_key(&rare).starts_with("art-v4|base|"));
    }
    #[test] fn rare_base_art_key_never_reads_poisoned_cache() {
        // Rift Loop, Topaz Ring: disk cache instant art was
        // a dark brown ring, not the yellow silver Topaz
        // Ring art. The plain base key entry is poisoned.
        let ring = parse_item("Item Class: Rings\nRarity: Rare\nRift Loop\nTopaz Ring\n--------\nItem Level: 81");
        assert!(item_icon_key(&ring).starts_with("art-v4|base|"));
    }
    #[test] fn tier15_instant_before_search() {
        let it = parse_item("Item Class: Waystones\nRarity: Rare\nX\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\n--------\nItem Level: 79");
        assert!(instant_item_icon(&it).is_some());
        assert_eq!(item_icon_key(&it), "art-v4|waystone|15");
    }
}

#[cfg(test)] mod art_identity_tests {
    use super::*; use crate::parse_item;
    #[test] fn exceptional_superior_and_unidentified_unique_identities() {
        let rare = parse_item("Item Class: Rings\nRarity: Rare\nRift Loop\nTopaz Ring\n--------\nItem Level: 81");
        let exceptional = parse_item("Item Class: Rings\nRarity: Rare\nRift Loop\nExceptional Topaz Ring\n--------\nItem Level: 81");
        let superior = parse_item("Item Class: Rings\nRarity: Rare\nRift Loop\nSuperior Topaz Ring\n--------\nItem Level: 81");
        assert_eq!(item_icon_key(&rare), item_icon_key(&exceptional));
        assert_eq!(item_icon_key(&rare), item_icon_key(&superior));
        let unidentified = parse_item("Item Class: Rings\nRarity: Unique\nTopaz Ring\n--------\nItem Level: 81\n--------\nUnidentified");
        assert_ne!(item_icon_key(&rare), item_icon_key(&unidentified));
        assert_ne!(unique_art_key("Same Name", "Topaz Ring"),
                   unique_art_key("Same Name", "Gold Ring"));
        assert_ne!(listing_art_key("https://web.poecdn.com/a-b.png"),
                   listing_art_key("https://web.poecdn.com/a/b.png"));
    }
}
