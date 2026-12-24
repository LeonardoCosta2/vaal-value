use vaal_core::{parse_item, estimate, trade};
fn main() {
    let text = "Item Class: Amulets\nRarity: Unique\nAbsent Amulet\nAbsent Amulet\n--------\nItem Level: 82\n--------\nGrants Skill: Level 18 Cast on Critical\n--------\n+50 to Spirit\n--------\nCorrupted";
    let item = parse_item(text);
    println!("parsed: {} base={} skill={:?} corrupted={}", item.name, item.base, item.grants_skill, item.corrupted);
    match trade::fetch_leagues() {
        Ok(leagues) => println!("leagues live: {} first={:?}", leagues.len(), leagues.first()),
        Err(e) => println!("leagues failed: {e}"),
    }
    let league = std::env::args().nth(1).unwrap_or_else(|| "Conquerors of Wraeclast".into());
    let rate = trade::fetch_divine_rate(&league);
    println!("divine rate poe.ninja: {rate:?}");
    match trade::search(&league, &item, rate.unwrap_or(306.0), 24.0) {
        Ok(r) => {
            println!("trade search id={} total={} listings={} unmapped={:?}", r.id, r.total, r.listings.len(), r.unmapped);
            for l in r.listings.iter().take(5) { println!("  {:.1} divine instant={} in_demand={} age={:.0}m icon={}", l.price_divine, l.instant_buyout, l.in_demand, l.age_minutes, !l.icon.is_empty()); }
            println!("estimate: {:?}", estimate(&r.listings));
        }
        Err(e) => println!("trade search failed: {e}"),
    }
    // Rare ring: exact Fire/Cold resistances must enter as separate stats.
    let ring = parse_item("Item Class: Rings\nRarity: Rare\nBehemoth Gyre\nMnemonic Ring\n--------\nItem Level: 80\n--------\n+40% to Fire Resistance (suffix)\n36% increased Chaos Damage (prefix)\n+207 to maximum Mana (prefix)\n18% increased Cast Speed (suffix)\n+28% to Cold Resistance (suffix)");
    match trade::search(&league, &ring, rate.unwrap_or(306.0), 24.0) {
        Ok(r) => println!("ring exact-res search id={} total={} listings={} unmapped={:?} estimate={:?}",
            r.id, r.total, r.listings.len(), r.unmapped, estimate(&r.listings)),
        Err(e) => println!("ring search failed: {e}"),
    }
}
