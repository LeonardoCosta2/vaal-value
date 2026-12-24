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
    match trade::search(&league, &item, rate.unwrap_or(306.0)) {
        Ok(r) => {
            println!("trade search id={} total={} listings={}", r.id, r.total, r.listings.len());
            for l in r.listings.iter().take(5) { println!("  {:.1} divine instant={} in_demand={}", l.price_divine, l.instant_buyout, l.in_demand); }
            println!("estimate: {:?}", estimate(&r.listings));
        }
        Err(e) => println!("trade search failed: {e}"),
    }
}
