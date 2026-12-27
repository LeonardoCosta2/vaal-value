// Regression matrix: 10 cases per PoE2 item type, parse,
// entry defaults and query body, no network. Comparing the
// printed MATRIX lines between versions proves refactor
// behavior parity item by item.
use vaal_core::parser::{apply_entry_filter_defaults, parse_item};
use vaal_core::trade::search_body;

fn gear(class:&str,base:&str,rarity:&str,n:usize)->String{
 let life=80+n*5; let res=25+n;
 format!("Item Class: {class}\nRarity: {rarity}\nMatrix {n}\n{base}\n--------\nItem Level: 80\n--------\n{{ Prefix Modifier (Tier: 1) — Life }}\n+{life}(70-130) to maximum Life\n{{ Suffix Modifier (Tier: 1) — Elemental, Fire, Resistance }}\n+{res}(20-42)% to Fire Resistance\n{{ Suffix Modifier (Tier: 2) — Chaos, Resistance }}\n+{}(20-35)% to Chaos Resistance",20+n)
}
fn cases()->Vec<(String,String)>{
 let mut v=Vec::new();
 let groups:[(&str,&[(&str,&str)]);8]=[
  ("attack",&[("Bows","Gemini Bow"),("Crossbows","Siege Crossbow"),("Daggers","Vile Dagger"),("Quarterstaves","Slicing Quarterstaff"),("One Hand Maces","War Mace"),("Spears","War Spear"),("Claws","Feral Claw"),("One Hand Axes","War Axe"),("One Hand Swords","War Sword"),("Flails","War Flail")]),
  ("caster",&[("Staves","Voltaic Staff"),("Wands","Volatile Wand"),("Sceptres","Shrine Sceptre"),("Rune Daggers","Rune Dagger"),("Staves","Rending Staff"),("Wands","Omen Wand"),("Sceptres","Omen Sceptre"),("Staves","Chiming Staff"),("Wands","Withered Wand"),("Sceptres","Shrine Sceptre")]),
  ("armour",&[("Body Armours","Vile Robe"),("Helmets","Cryptic Helm"),("Gloves","Sirenscale Gloves"),("Boots","Evasion Boots"),("Body Armours","Plate Vest"),("Helmets","Iron Helm"),("Gloves","Leather Gloves"),("Boots","Iron Boots"),("Body Armours","Silk Robe"),("Helmets","Silk Hood")]),
  ("offhand",&[("Shields","Tower Shield"),("Foci","Crystal Focus"),("Quivers","Broadhead Quiver"),("Bucklers","Iron Buckler"),("Shields","Crest Shield"),("Foci","Omen Focus"),("Quivers","Primal Arrow Quiver"),("Shields","Targe"),("Foci","Crystal Focus"),("Quivers","Broadhead Quiver")]),
  ("jewellery",&[("Rings","Mnemonic Ring"),("Amulets","Gold Amulet"),("Belts","Utility Belt"),("Rings","Ruby Ring"),("Amulets","Jade Amulet"),("Belts","Leather Belt"),("Rings","Sapphire Ring"),("Amulets","Gold Amulet"),("Belts","Utility Belt"),("Rings","Topaz Ring")]),
  ("jewel_relic",&[("Jewels","Sapphire"),("Jewels","Ruby"),("Jewels","Emerald"),("Jewels","Diamond"),("Jewels","Sapphire"),("Relics","Urn Relic"),("Relics","Tapestry Relic"),("Relics","Amphora Relic"),("Relics","Urn Relic"),("Relics","Tapestry Relic")]),
  ("flask_charm",&[("Flasks","Ultimate Life Flask"),("Flasks","Ultimate Mana Flask"),("Charms","Thawing Charm"),("Charms","Dousing Charm"),("Charms","Grounding Charm"),("Flasks","Ultimate Life Flask"),("Charms","Staunching Charm"),("Charms","Stone Charm"),("Flasks","Ultimate Mana Flask"),("Charms","Ruby Charm")]),
  ("waystone_tablet",&[("Waystones","Waystone (Tier 15)"),("Tablets","Ritual Tablet"),("Waystones","Waystone (Tier 14)"),("Tablets","Breach Tablet"),("Waystones","Waystone (Tier 13)"),("Tablets","Expedition Tablet"),("Waystones","Waystone (Tier 12)"),("Tablets","Delirium Tablet"),("Waystones","Waystone (Tier 11)"),("Tablets","Ritual Tablet")]),
 ];
 for (g,items) in groups{for (i,(c,b)) in items.iter().enumerate(){
   let rarity=if *c=="Flasks"||*c=="Charms"{"Magic"}else{"Rare"};
   v.push((format!("{g}{}",i+1),gear(c,b,rarity,i+1)));}}
 for i in 1..=10{let lvl=[1,18,19,20,20,21,3,4,2,20][i-1];
  v.push((format!("gem{i}"),format!("Item Class: Skill Gems\nRarity: Gem\nSpark\n--------\nLevel: {lvl}\nQuality: +{}%\nSockets: {}\n--------\nItem Level: 80",i*2,1+i%5)));}
 for (i,name) in ["Divine Orb","Chaos Orb","Exalted Orb","Mirror of Kalandra","Vaal Orb","Regal Orb","Orb of Alchemy","Orb of Chance","Preserved Jawbone","Greater Regal Orb"].iter().enumerate(){
  v.push((format!("currency{}",i+1),format!("Item Class: Stackable Currency\nRarity: Currency\n{name}\n--------\nStack Size: {}/10",i+1)));}
 for i in 1..=10{let rarity=["Unique","Unique","Magic","Magic","Rare","Rare","Unique","Magic","Rare","Rare"][i-1];
  v.push((format!("rarity{i}"),gear("Rings","Mnemonic Ring",rarity,i)));}
 v
}
#[test]
fn matrix_10_per_item_type(){
 let cases=cases(); assert_eq!(cases.len(),110);
 for (name,text) in &cases{
  let mut item=parse_item(text); apply_entry_filter_defaults(&mut item);
  let body=search_body(&item);
  assert_eq!(body["query"]["status"]["option"],"securable","{name}");
  let checked:Vec<_>=item.modifiers.iter().filter(|m|m.enabled).map(|m|m.name.as_str()).collect();
  let pseudo=[("res",item.pseudo_resistance_enabled,item.pseudo_resistance_min),("life",item.pseudo_life_enabled,item.pseudo_life_min),("chaos",item.pseudo_chaos_enabled,item.pseudo_chaos_min),("mana",item.pseudo_mana_enabled,item.pseudo_mana_min)];
  let props:Vec<_>=item.property_filters.iter().filter(|f|f.enabled).map(|f|(f.key.as_str(),f.min)).collect();
  println!("MATRIX {name} class={} rarity={} base={} checked={checked:?} pseudo={pseudo:?} props={props:?} gem={:?}/{:?}/{:?} body={body}",item.item_class,item.rarity,item.base,item.gem_level_filter,item.gem_quality_filter,item.gem_sockets_filter);
 }
}
