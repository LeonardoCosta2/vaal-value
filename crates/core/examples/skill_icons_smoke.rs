fn main() {
    for name in ["Cast on Critical", "Werewolf Pack", "Guillotine", "Oaksworn Flame",
                 "Beetle Swarm", "Flamewalker", "Self Sacrifice", "Power Leylines",
                 "Level 18 Cast on Critical", "Totally Fake Skill XYZ"] {
        match vaal_core::skills::fetch_skill_icon(name) {
            Some(b) => println!("{name}: {} bytes, webp={}", b.len(),
                b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP"),
            None => println!("{name}: unmapped, text only"),
        }
    }
    // Second pass must hit disk cache.
    let again = vaal_core::skills::fetch_skill_icon("Werewolf Pack");
    println!("cache second pass: {:?}", again.map(|b| b.len()));
}
