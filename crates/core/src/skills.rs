//! Granted skill icons, resolved by skill name for ANY granted skill.
//!
//! Many items grant different skills (unique items, bases), so embedding
//! one icon is not enough. Resolution order:
//! 1. Disk cache (downloaded once, size limited, oldest pruned).
//! 2. Curated map of verified official skill icon URLs (checked live
//!    2026-12-24, each returned 200 image/webp).
//! 3. Candidate skillicons URLs derived from the name, accepted only
//!    when the server really returns an image (never a guessed 404).
//! 4. The skill page on metabot.gg: its og:image is the skill icon for
//!    granted skills. Accepted only under /2dart/ (skill/buff icon),
//!    never a gem image under /2ditems/, per Leonardo's rule that the
//!    Grants Skill line shows the skill icon, not the gem.
//! Unresolved skills show text only, no wrong icon, and are logged.

use std::path::PathBuf;

const ICON_BASE: &str = "https://metabot.gg/web/path-of-exile-2/2dart";
pub const CACHE_LIMIT_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ICON_BYTES: usize = 512 * 1024;

/// Verified live 2026-12-24 (200 image/webp): 212 of 218 granted
/// skills from the official trade stats skill group. Key: normalized name.
const KNOWN_ICONS: &[(&str, &str)] = &[
    ("abyssalpact", "skillicons/abyssdeathpactskill.webp"),
    ("acceleratedgrowth", "skillicons/explosivegrowthskillicon.webp"),
    ("alchemistsboon", "skillicons/alchemistsboonskill.webp"),
    ("anchordrop", "skillicons/anchordrop.webp"),
    ("arcaneparry", "skillicons/duelistarcaneparry.webp"),
    ("archmage", "skillicons/archmageskill.webp"),
    ("arcticarmour", "skillicons/sorceressarcticarmour.webp"),
    ("arcticcyclone", "skillicons/shiversting.webp"),
    ("arctictomb", "skillicons/arctictombskill.webp"),
    ("arohonguisbloodmoon", "skillicons/arohonguisbloodmoon.webp"),
    ("attrition", "skillicons/attritionskill.webp"),
    ("azmerianswarms", "skillicons/fluttermothskillicon.webp"),
    ("azmerianwolf", "skillicons/thepackleaderbaseminionskill.webp"),
    ("barkskin", "skillicons/druidbarkskin.webp"),
    ("barrierinvocation", "skillicons/sorceressbarrierinvocation.webp"),
    ("bastionoflight", "skillicons/timeofneedskill.webp"),
    ("batwingbrume", "bufficons/belmundsbane.webp"),
    ("beetleswarm", "bufficons/beetlebite.webp"),
    ("berserk", "skillicons/beserkskill.webp"),
    ("blackpowderblitz", "skillicons/shankgonneskill.webp"),
    ("blazingglare", "skillicons/soleraisradiance.webp"),
    ("blazingvortex", "skillicons/theflameofhope.webp"),
    ("blessingoflunaris", "skillicons/everlastinggaze.webp"),
    ("blink", "skillicons/sorceressblinkreservation.webp"),
    ("bloodnova", "skillicons/bloodnovaskillicon.webp"),
    ("bloodpool", "skillicons/conquerorsbloodpools.webp"),
    ("bloodsacrifice", "skillicons/theriver.webp"),
    ("bloodmooncrystals", "skillicons/bloodmooncrystals.webp"),
    ("boneblast", "skillicons/boneblastweaponskill.webp"),
    ("bonespearfield", "skillicons/theinfinitepursuit.webp"),
    ("briarpatch", "skillicons/druidbriarpatch.webp"),
    ("bunkerbuster", "skillicons/siegebreaker.webp"),
    ("burningeffigy", "skillicons/searingwandskill.webp"),
    ("burstingfentoad", "skillicons/murkshafttoads.webp"),
    ("cacklingcompanions", "skillicons/handoftheclanskill.webp"),
    ("candlemakersincinerate", "skillicons/candlemakerincinerate.webp"),
    ("castonblock", "skillicons/castonmeleeblockskill.webp"),
    ("castoncharmuse", "skillicons/castoncharm.webp"),
    ("castoncritical", "skillicons/castoncritskill.webp"),
    ("castondodge", "skillicons/castondodgerollskill.webp"),
    ("castonelementalailment", "skillicons/castonfreezeshockignite.webp"),
    ("castonminiondeath", "skillicons/castonminiondeath.webp"),
    ("chaosbolt", "skillicons/chaosboltweaponskill.webp"),
    ("chaoticsurge", "skillicons/spireofireskillicon.webp"),
    ("chargeregulation", "skillicons/chargemasterydeath.webp"),
    ("chayulasgrasp", "skillicons/handofthelords.webp"),
    ("cloakofdarkness", "skillicons/shadowcloakofdarkness.webp"),
    ("coilingbolts", "skillicons/coilofundoingskill.webp"),
    ("combatfrenzy", "skillicons/rangercombatfrenzyskill.webp"),
    ("composerequiem", "skillicons/requiemchargeskillcrossbow.webp"),
    ("conduit", "skillicons/shadowtrapconduitskill.webp"),
    ("consecrate", "bufficons/consecrated.webp"),
    ("convalescence", "skillicons/convalescenceskillicon.webp"),
    ("cracklingpalm", "skillicons/thunderfistuniqueskill.webp"),
    ("crater", "skillicons/craterskillicon.webp"),
    ("crushingearth", "skillicons/ervigsruinbouldertoss.webp"),
    ("crushingfear", "skillicons/chokingmistsskillicon.webp"),
    ("curtaincall", "skillicons/fidelioskill.webp"),
    ("dntpoisoncoating", "skillicons/rangerbrewconcoctionpoisonskill.webp"),
    ("dancingmirages", "skillicons/dancingmiragesskill.webp"),
    ("decompose", "skillicons/decomposeskill.webp"),
    ("defiancebanner", "skillicons/defiancebannerskill.webp"),
    ("discipline", "skillicons/disciplineweaponskill.webp"),
    ("dreadbanner", "skillicons/dreadbannerskill.webp"),
    ("elementalconflux", "skillicons/elementalconfluxskill.webp"),
    ("elementaldischarge", "skillicons/elementaldischargeskillicon.webp"),
    ("elementalinvocation", "skillicons/elementalinvocationskill.webp"),
    ("emberfusillade", "skillicons/sorceressblazingcluster.webp"),
    ("empowermedallion", "skillicons/empoweredmedallion.webp"),
    ("enduringlegacy", "skillicons/fallenformation.webp"),
    ("enervatingnova", "skillicons/enervatingnovaweaponskill.webp"),
    ("eternalrage", "skillicons/ceaselessrageskill.webp"),
    ("eternalscreams", "skillicons/screamcatcher.webp"),
    ("fangsofagnar", "skillicons/agnarskill.webp"),
    ("feastofflesh", "skillicons/weaponfeastofflesh.webp"),
    ("feastingblade", "skillicons/reachofnight.webp"),
    ("feralinvocation", "skillicons/druidferalinvocation.webp"),
    ("fireball", "skillicons/sorceressgreaterfireball.webp"),
    ("firebolt", "skillicons/fireballskillstaff.webp"),
    ("flamewalker", "skillicons/birthoffury.webp"),
    ("fleshchunks", "skillicons/fleshchunksskillicon.webp"),
    ("freezingshards", "skillicons/freezingshardsstaff.webp"),
    ("frostflame", "skillicons/blueflamebracers.webp"),
    ("fulmination", "skillicons/wrathauraweaponskill.webp"),
    ("fungalterrain", "skillicons/ervigsruinmushrooms.webp"),
    ("futurepast", "skillicons/hinekorassightunique.webp"),
    ("galvanicfield", "skillicons/galvanicfieldweaponskill.webp"),
    ("geminisurge", "skillicons/amazonelementalinfusionskillicon.webp"),
    ("geyser", "skillicons/geyser.webp"),
    ("ghostdance", "skillicons/monkghostdance.webp"),
    ("grimbargain", "skillicons/shadowgrimbargain.webp"),
    ("guillotine", "skillicons/guillotinedrop.webp"),
    ("harbingerofmadness", "skillicons/murkmaw.webp"),
    ("heartofice", "skillicons/heartofice.webp"),
    ("heraldofash", "skillicons/heraldofashskill.webp"),
    ("heraldofblood", "skillicons/heraldofbloodskill.webp"),
    ("heraldofice", "skillicons/heraldoficeskill.webp"),
    ("heraldofplague", "skillicons/heraldofagonyskill.webp"),
    ("heraldofthunder", "skillicons/heraldofthunderskill.webp"),
    ("heraldoftheroyalqueen", "skillicons/atziriheraldofblood.webp"),
    ("hisfoulemergence", "skillicons/screamingdevastation.webp"),
    ("hisgravecommand", "skillicons/gravecommand.webp"),
    ("hisscatteringcalamity", "skillicons/scatteringcalamity.webp"),
    ("hisvileintrusion", "skillicons/viledisruption.webp"),
    ("hiswinnowingflame", "skillicons/winnowingflame.webp"),
    ("icefragments", "skillicons/icefragmentsskillicon.webp"),
    ("icestorm", "skillicons/icestormskillstaff.webp"),
    ("idlehands", "skillicons/idlehands.webp"),
    ("impalingblade", "skillicons/impalingblade.webp"),
    ("impurity", "skillicons/purityofchaosweaponskill.webp"),
    ("infernalstep", "skillicons/orossacrifice.webp"),
    ("ironward", "skillicons/wardingsteel.webp"),
    ("jaggededge", "skillicons/shadowjaggededge.webp"),
    ("kineticoverload", "skillicons/hammerhead.webp"),
    ("liferemnants", "skillicons/bloodchannel.webp"),
    ("lightlessstalker", "skillicons/watcherinthedark1.webp"),
    ("lightningbolt", "skillicons/lightningboltskillstaff.webp"),
    ("lingeringillusion", "skillicons/monklingeringillusion.webp"),
    ("livingbomb", "skillicons/livingbombweaponskill.webp"),
    ("loadgravenstakes", "skillicons/penance.webp"),
    ("magmabarrier", "skillicons/brutemagmabarrier.webp"),
    ("malice", "skillicons/maliceweaponskill.webp"),
    ("manadrain", "skillicons/manadrainweaponskill.webp"),
    ("manaremnants", "skillicons/sorceressenergyremnants.webp"),
    ("manatempest", "skillicons/sorceressmanatempest.webp"),
    ("maul", "skillicons/druidbearmaul.webp"),
    ("midnightzenith", "skillicons/nattblomskillicon.webp"),
    ("mirrorofrefraction", "skillicons/atzirisrule.webp"),
    ("mistraven", "skillicons/mistravensummon.webp"),
    ("moltencrash", "skillicons/vesselofwrath.webp"),
    ("moltenshower", "skillicons/volcaniceruptionskillicon.webp"),
    ("mountainswake", "skillicons/kaomsbootsskill.webp"),
    ("oakswornflame", "skillicons/flameoakswornskill.webp"),
    ("overwhelmingpresence", "skillicons/overwhelmingpressureskill.webp"),
    ("parry", "skillicons/huntressbucklerparry.webp"),
    ("perfectdraw", "skillicons/perfectdraw.webp"),
    ("perfectsquall", "skillicons/windripper.webp"),
    ("phantasmalarrow", "skillicons/ghostfusearrow.webp"),
    ("pinnacleofpower", "skillicons/elementalpowerskillwand.webp"),
    ("plaguebearer", "skillicons/rangerplaguebearerskill.webp"),
    ("powerleylines", "skillicons/expeditionleylines.webp"),
    ("powersiphon", "skillicons/powersiphonweaponskill.webp"),
    ("projectedmirage", "skillicons/lingeringmirageskill.webp"),
    ("purityoffire", "skillicons/purityoffireweaponskill.webp"),
    ("purityofice", "skillicons/purityofcoldweaponskill.webp"),
    ("purityoflightning", "skillicons/purityoflightningweaponskill.webp"),
    ("radiance", "skillicons/radiantgrief.webp"),
    ("ragingspirits", "skillicons/witchreservationraginspirits.webp"),
    ("raisehusk", "skillicons/rodofenervation.webp"),
    ("raiseshield", "skillicons/bruteshieldblock.webp"),
    ("ravenousswarm", "skillicons/witchravenousswarm.webp"),
    ("reap", "skillicons/reapweaponskill.webp"),
    ("reapersinvocation", "skillicons/meleeinvocationskill.webp"),
    ("releasetoxins", "skillicons/shadowtrapgascloud.webp"),
    ("rend", "skillicons/druidwyvernswipe.webp"),
    ("rhoamount", "skillicons/rhoamountskillicon.webp"),
    ("righteousdescent", "skillicons/challengersascentskill.webp"),
    ("riteofrestoration", "skillicons/huskofdreamsskill.webp"),
    ("runictempering", "skillicons/serlesmasterwork.webp"),
    ("sacrifice", "skillicons/harvesterskill.webp"),
    ("sandblink", "skillicons/sandblink.webp"),
    ("sanguinerevelry", "skillicons/crimsonchrysalis.webp"),
    ("savagefury", "skillicons/druidwildbeast.webp"),
    ("scavengedplating", "skillicons/brutescavengedplating.webp"),
    ("scrapcollector", "skillicons/shadowpartsscavenger.webp"),
    ("seethingmetal", "skillicons/seethingmetal.webp"),
    ("selfsacrifice", "skillicons/liguriumtalisman.webp"),
    ("serpentbearer", "skillicons/serpentbearerskill.webp"),
    ("shadowillusion", "skillicons/gloomform.webp"),
    ("shadowstep", "skillicons/shadowstepskill.webp"),
    ("shardscavenger", "skillicons/mercsharddespoiler.webp"),
    ("shardofwinter", "skillicons/shardofwinter.webp"),
    ("shatteringspite", "skillicons/atziriscontempt.webp"),
    ("shred", "skillicons/druidfrozenclaws.webp"),
    ("siegeofsands", "skillicons/warpedhorizonskill.webp"),
    ("sigilofpower", "skillicons/sigilofpowerweaponskill.webp"),
    ("siphonelements", "skillicons/siphonelements.webp"),
    ("sirensscales", "skillicons/sirensscales.webp"),
    ("skitteringstone", "skillicons/skitteringstoneskillicon.webp"),
    ("soaringmidnight", "skillicons/shieldnightfall1.webp"),
    ("solarorb", "skillicons/sorceresssolarorb.webp"),
    ("soulrend", "skillicons/soulrendskill.webp"),
    ("spark", "skillicons/sorceressspark.webp"),
    ("spellslinger", "skillicons/spellslingerweaponskill.webp"),
    ("spirallingconspiracy", "skillicons/roostoftheravenkingswarm.webp"),
    ("spiritvessel", "skillicons/theancientorder.webp"),
    ("spiritsofsolerai", "skillicons/spiritsofsolerai.webp"),
    ("starbornonslaught", "skillicons/himindrygrskillicon.webp"),
    ("stoneward", "skillicons/stoneward.webp"),
    ("stormcaster", "skillicons/stormcastercold.webp"),
    ("stormhunt", "skillicons/atmohuaslie.webp"),
    ("suspendintime", "skillicons/thesandsoftime.webp"),
    ("tasalioscharge", "skillicons/depthcharge.webp"),
    ("tearthroughreality", "skillicons/keepersoblation.webp"),
    ("thestarsanswer", "skillicons/runeseeker.webp"),
    ("thundergodswrath", "skillicons/castlightningspellonhitskill.webp"),
    ("thunderousimpact", "skillicons/thunderstepskill.webp"),
    ("timeofneed", "skillicons/timeofneedskill.webp"),
    ("trailofcaltrops", "skillicons/caltropsondodgeskillicon.webp"),
    ("transience", "skillicons/temporalscepteraura.webp"),
    ("trinity", "skillicons/huntresstrinityskillicon.webp"),
    ("unleash", "skillicons/sorceresstemporalistunleash.webp"),
    ("untether", "skillicons/abyssallivingbomb.webp"),
    ("valakoscharge", "skillicons/valakoslucklightningcoilskill.webp"),
    ("volatiledead", "skillicons/volatiledeadweaponskill.webp"),
    ("warbanner", "skillicons/warbannerskill.webp"),
    ("warmth", "skillicons/igniferis.webp"),
    ("werewolfpack", "skillicons/alphashowlskill.webp"),
    ("wildwoodsgifts", "skillicons/thehollowmaskskill.webp"),
    ("winddancer", "skillicons/rangerwinddancerskill.webp"),
    ("witheringpresence", "skillicons/witchwitheringpresence.webp"),
    ("wolfpack", "skillicons/druidsummonwolf.webp"),
];

/// "Level 18 Cast on Critical" / "Cast on Critical!" -> "castoncritical".
/// Strips a leading level, punctuation and spaces, lowercases.
pub fn normalize_skill_name(name: &str) -> String {
    // Belt grants carry an "Unscalable Value" suffix that is not
    // part of the skill name (Purity of Ice icon never resolved).
    let name = name.split(" \u{2014} Unscalable Value").next().unwrap_or(name)
        .split(" - Unscalable Value").next().unwrap_or(name);
    let mut s = name.trim().to_lowercase();
    if let Some(rest) = s.strip_prefix("level ") {
        let rest = rest.trim_start();
        let digits: usize = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 { s = rest[digits..].trim_start().to_string(); }
    }
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// "Cast on Critical" -> "cast-on-critical" (metabot skill page slug).
pub fn skill_slug(name: &str) -> String {
    let mut s = name.trim().to_lowercase();
    if let Some(rest) = s.clone().strip_prefix("level ") {
        let rest = rest.trim_start().to_string();
        let digits: usize = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 { s = rest[digits..].trim_start().to_string(); }
    }
    let mut out = String::new();
    let mut last_dash = true;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() { out.push(c); last_dash = false; }
        else if !last_dash { out.push('-'); last_dash = true; }
    }
    out.trim_end_matches('-').to_string()
}

/// Every granted skill in the official trade stats data, 2026-12-24.
pub const GRANTED_SKILLS_TOTAL: usize = 218;
/// Granted skills with no verified icon yet. These show text only,
/// never a wrong icon, until a verified URL is added above.
pub const GRANTED_SKILLS_UNVERIFIED: &[&str] = &["Grasp of Darkness", "Holyflame Link", "Moonbeam", "Poison Pustule", "Skeletal Warrior Minion", "Spirits of Ngamahu"];

/// True for every known granted skill (212 verified + 6 unverified).
/// Sigil of Power etc. are skills, never rune sockets, even when
/// trade socketedItems carries them (Leonardo v0.1.42).
pub fn is_granted_skill_name(name: &str) -> bool {
    // Trade socketedItems can carry "Level 18 Chaos Bolt":
    // the level prefix must not turn a granted skill into a
    // rune socket (Torment Spire screenshot 2026-12-27, chip
    // read 2 Runes and the skill icon was a letter).
    let bare = granted_skill_name_from_line(name)
        .unwrap_or_else(|| name.trim().to_string());
    let key = normalize_skill_name(&bare);
    KNOWN_ICONS.iter().any(|(k, _)| *k == key)
        || GRANTED_SKILLS_UNVERIFIED.iter()
            .any(|n| normalize_skill_name(n) == key)
}
/// "Grants Skill: Level 18 Sigil of Power" -> "Sigil of Power".
/// Bare trade shapes count too: "Level 18 Chaos Bolt" and a
/// plain known skill name, so the official icon resolves and
/// the skill never lands in the rune socket list.
pub fn granted_skill_name_from_line(line: &str) -> Option<String> {
    let v = line.trim();
    let v = v.strip_prefix("Grants Skill:").unwrap_or(v).trim();
    let v = if let Some(rest) = v.strip_prefix("Level ") {
        rest.splitn(2, ' ').nth(1).unwrap_or(rest).trim()
    } else { v };
    if v.is_empty() { None } else { Some(v.to_string()) }
}
pub fn known_icon_url(name: &str) -> Option<String> {
    let key = normalize_skill_name(name);
    KNOWN_ICONS.iter().find(|(k, _)| *k == key)
        .map(|(_, path)| format!("{ICON_BASE}/{path}"))
}

/// URLs to try in order. Candidates past the curated map are only
/// accepted when the download really returns image bytes.
pub fn candidate_icon_urls(name: &str) -> Vec<String> {
    let key = normalize_skill_name(name);
    let mut urls = Vec::new();
    if let Some(u) = known_icon_url(name) { urls.push(u); }
    for cand in [format!("{ICON_BASE}/skillicons/{key}skill.webp"),
                 format!("{ICON_BASE}/skillicons/{key}.webp")] {
        if !urls.contains(&cand) { urls.push(cand); }
    }
    urls
}

pub fn skill_page_url(name: &str) -> String {
    format!("https://metabot.gg/en/path-of-exile-2/skill-gems/{}", skill_slug(name))
}

/// First og:image of a skill page, accepted only when it is a skill or
/// buff icon under /2dart/. Gem images under /2ditems/ are rejected so
/// the Grants Skill line never shows a gem instead of the skill.
pub fn og_skill_icon_url(html: &str) -> Option<String> {
    let marker = "property=\"og:image\" content=\"";
    let mut rest = html;
    while let Some(i) = rest.find(marker) {
        let after = &rest[i + marker.len()..];
        let end = after.find('"')?;
        let url = &after[..end];
        if url.contains("/2dart/skillicons/") || url.contains("/2dart/bufficons/") {
            return Some(url.to_string());
        }
        rest = &after[end..];
    }
    None
}

/// Skill icon path from a poe2db skill page, e.g.
/// skillicons/4k/SorceressSpark.webp -> skillicons/sorceressspark.webp
/// on the metabot CDN. First icon on the page is the skill itself.
pub fn poe2db_icon_url(html: &str) -> Option<String> {
    for kind in ["skillicons", "bufficons"] {
        let marker = format!("{kind}/4k/");
        if let Some(i) = html.find(&marker) {
            let rest = &html[i + marker.len()..];
            let name: String = rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !name.is_empty() && rest[name.len()..].starts_with(".webp") {
                return Some(format!("{ICON_BASE}/{kind}/{}.webp", name.to_lowercase()));
            }
        }
    }
    None
}

pub fn cache_dir() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from)
        .unwrap_or_else(|_| std::env::var("HOME")
            .map(|h| PathBuf::from(h).join(".config"))
            .unwrap_or_else(|_| PathBuf::from(".")));
    base.join("VaalValue").join("skill-icons-v2")
}

fn cache_file(name: &str) -> PathBuf {
    cache_dir().join(format!("{}.webp", normalize_skill_name(name)))
}

/// Which cached files to delete so the total fits the limit, oldest
/// first. Entries: (path, size_bytes, modified_unix).
pub fn prune_selection(mut entries: Vec<(PathBuf, u64, i64)>, limit: u64) -> Vec<PathBuf> {
    let mut total: u64 = entries.iter().map(|e| e.1).sum();
    entries.sort_by_key(|e| e.2);
    let mut out = Vec::new();
    for (path, size, _) in entries {
        if total <= limit { break; }
        total = total.saturating_sub(size);
        out.push(path);
    }
    out
}

fn prune_cache() {
    let dir = cache_dir();
    let Ok(read) = std::fs::read_dir(&dir) else { return };
    let entries: Vec<(PathBuf, u64, i64)> = read.flatten().filter_map(|e| {
        let meta = e.metadata().ok()?;
        let modified = meta.modified().ok()?
            .duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
        Some((e.path(), meta.len(), modified))
    }).collect();
    for path in prune_selection(entries, CACHE_LIMIT_BYTES) {
        let _ = std::fs::remove_file(path);
    }
}

/// Real image bytes only (WebP/PNG/JPEG magic). A corrupt or HTML
/// cache entry must never poison the Grants Skill icon forever:
/// texture decode would fail once and the icon stayed missing.
pub fn is_image_bytes(bytes: &[u8]) -> bool {
    crate::trade::is_art_image_bytes(bytes)
}

fn download_image(url: &str) -> Option<Vec<u8>> {
    if !crate::trade::art_url_allowed(url) { return None; }
    let resp = crate::trade::http_client().get(url).send().ok()?;
    if !crate::trade::art_url_allowed(resp.url().as_str())
        || !resp.status().is_success() { return None; }
    let bytes = crate::trade::read_response_limited(
        resp, MAX_ICON_BYTES).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_ICON_BYTES || !is_image_bytes(&bytes) {
        return None;
    }
    Some(bytes)
}

/// Drop a cached icon that failed texture decode so the next
/// check refetches it instead of staying text only.
pub fn invalidate_skill_icon_cache(name: &str) {
    let _ = std::fs::remove_file(cache_file(name));
}

/// Official icon bytes for any granted skill, by name. Cache first,
/// then verified/candidate URLs, then the skill page og:image.
/// None means unmapped: caller shows text only, never a wrong icon.
pub fn fetch_skill_icon(name: &str) -> Option<Vec<u8>> {
    if normalize_skill_name(name).is_empty() { return None; }
    let file = cache_file(name);
    if std::fs::metadata(&file).map(|m| m.len() <= MAX_ICON_BYTES as u64).unwrap_or(false) {
      if let Ok(bytes) = std::fs::read(&file) {
        if !bytes.is_empty() && bytes.len() <= MAX_ICON_BYTES && is_image_bytes(&bytes) {
            return Some(bytes);
        }
        // Corrupt cache: drop it and refetch instead of showing
        // text only forever (Purity of Ice missing icon).
        let _ = std::fs::remove_file(&file);
    }
    }
    let mut found = None;
    for url in candidate_icon_urls(name) {
        if let Some(bytes) = download_image(&url) { found = Some(bytes); break; }
    }
    if found.is_none() {
        if let Ok(resp) = crate::trade::http_client().get(skill_page_url(name)).send() {
            if resp.status().is_success() {
                if let Ok(html) = crate::trade::read_response_text_limited(
                    resp, crate::trade::MAX_HTML_RESPONSE_BYTES) {
                    if let Some(url) = og_skill_icon_url(&html) {
                        found = download_image(&url);
                    }
                }
            }
        }
    }
    if found.is_none() {
        // poe2db skill page carries the official icon path.
        let slug = name.trim().replace(' ', "_").replace('\'', "");
        let url = format!("https://poe2db.tw/us/{slug}");
        if let Ok(resp) = crate::trade::http_client().get(&url).send() {
            if resp.status().is_success() {
                if let Ok(html) = crate::trade::read_response_text_limited(
                    resp, crate::trade::MAX_HTML_RESPONSE_BYTES) {
                    if let Some(icon) = poe2db_icon_url(&html) {
                        found = download_image(&icon);
                    }
                }
            }
        }
    }
    match found {
        Some(bytes) => {
            if let Some(dir) = file.parent() { let _ = std::fs::create_dir_all(dir); }
            let _ = std::fs::write(&file, &bytes);
            prune_cache();
            Some(bytes)
        }
        None => {
            eprintln!("vaal-value: no skill icon resolved for granted skill '{name}'");
            None
        }
    }
}

/// Skill description from the skill page metadata, real source
/// text only. None means the hover shows the skill title alone,
/// never an invented description.
pub fn parse_skill_description(html: &str) -> Option<String> {
    for marker in ["property=\"og:description\" content=\"",
                   "name=\"description\" content=\"",
                   "property='og:description' content='"] {
        let Some(i) = html.find(marker) else { continue };
        let after = &html[i + marker.len()..];
        let quote = marker.chars().last().unwrap_or('"');
        let Some(end) = after.find(quote) else { continue };
        let raw = &after[..end];
        let text = raw.replace("&amp;", "&").replace("&quot;", "\"")
            .replace("&#39;", "'").replace("&lt;", "<")
            .replace("&gt;", ">");
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        // Reject generic site blurbs that do not describe a skill.
        if text.len() >= 24 && text.len() <= 600
            && !text.to_lowercase().starts_with("path of exile") {
            return Some(text);
        }
    }
    None
}
fn description_cache_file(name: &str) -> PathBuf {
    cache_dir().parent().map(|p| p.join("skill-descriptions"))
        .unwrap_or_else(|| PathBuf::from("skill-descriptions"))
        .join(format!("{}.txt", normalize_skill_name(name)))
}
pub fn fetch_skill_description(name: &str) -> Option<String> {
    if normalize_skill_name(name).is_empty() { return None; }
    let file = description_cache_file(name);
    if let Ok(text) = std::fs::read_to_string(&file) {
        let text = text.trim().to_string();
        if text.len() >= 24 && text.len() <= 600 { return Some(text); }
        let _ = std::fs::remove_file(&file);
    }
    let slug = name.trim().replace(' ', "_").replace('\'', "");
    for url in [skill_page_url(name),
                format!("https://poe2db.tw/us/{slug}")] {
        let Ok(resp) = crate::trade::http_client().get(&url).send()
            else { continue };
        if !resp.status().is_success() { continue; }
        let Ok(html) = crate::trade::read_response_text_limited(
            resp, crate::trade::MAX_HTML_RESPONSE_BYTES) else { continue };
        if let Some(text) = parse_skill_description(&html) {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&file, &text);
            return Some(text);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn skill_description_metadata_only_real_text() {
        let html = "<meta property=\"og:description\" content=\"Unleashes a bolt of lightning that chains to nearby enemies.\">";
        assert_eq!(parse_skill_description(html).as_deref(),
            Some("Unleashes a bolt of lightning that chains to nearby enemies."));
        assert_eq!(parse_skill_description(
            "<meta property=\"og:description\" content=\"Path of Exile 2 is an action RPG.\">"),
            None);
        assert_eq!(parse_skill_description("<html></html>"), None);
    }
    #[test] fn normalization_strips_level_punctuation_spaces() {
        assert_eq!(normalize_skill_name("Cast on Critical"), "castoncritical");
        assert_eq!(normalize_skill_name("Level 18 Cast on Critical"), "castoncritical");
        assert_eq!(normalize_skill_name("  Werewolf Pack! "), "werewolfpack");
        assert_eq!(normalize_skill_name("Alpha's Howl"), "alphashowl");
        assert_eq!(normalize_skill_name(""), "");
        assert_eq!(skill_slug("Level 18 Cast on Critical"), "cast-on-critical");
        assert_eq!(skill_slug("Werewolf Pack"), "werewolf-pack");
        assert_eq!(skill_slug("Self Sacrifice"), "self-sacrifice");
    }

    #[test] fn verified_granted_skills_map_to_official_icons() {
        // Each URL returned 200 image/webp live on 2026-12-24.
        let cases = [
            ("Cast on Critical", "skillicons/castoncritskill.webp"),
            ("Werewolf Pack", "skillicons/alphashowlskill.webp"),
            ("Guillotine", "skillicons/guillotinedrop.webp"),
            ("Oaksworn Flame", "skillicons/flameoakswornskill.webp"),
            ("Beetle Swarm", "bufficons/beetlebite.webp"),
            ("Flamewalker", "skillicons/birthoffury.webp"),
            ("Self Sacrifice", "skillicons/liguriumtalisman.webp"),
            ("Power Leylines", "skillicons/expeditionleylines.webp"),
        ];
        for (name, path) in cases {
            assert_eq!(known_icon_url(name).as_deref(),
                Some(format!("{ICON_BASE}/{path}").as_str()), "{name}");
            assert_eq!(candidate_icon_urls(name)[0],
                format!("{ICON_BASE}/{path}"), "{name} first candidate");
        }
        // Level prefix resolves the same.
        assert_eq!(known_icon_url("Level 18 Cast on Critical"),
                   known_icon_url("Cast on Critical"));
        // Unknown skill: no curated URL, candidates still derived.
        assert!(known_icon_url("Quantum Flux").is_none());
        assert!(candidate_icon_urls("Quantum Flux")[0]
            .ends_with("skillicons/quantumfluxskill.webp"));
        assert_eq!(skill_page_url("Warmth"),
            "https://metabot.gg/en/path-of-exile-2/skill-gems/warmth");
    }

    #[test] fn bare_and_level_skill_shapes_resolve() {
        // Torment Spire 2026-12-27: bare and Level-prefixed
        // trade shapes must resolve to the skill, never a rune.
        assert_eq!(granted_skill_name_from_line("Chaos Bolt").as_deref(),
            Some("Chaos Bolt"));
        assert_eq!(granted_skill_name_from_line("Level 18 Chaos Bolt").as_deref(),
            Some("Chaos Bolt"));
        assert!(is_granted_skill_name("Level 18 Chaos Bolt"));
        assert!(is_granted_skill_name("Chaos Bolt"));
        assert!(!is_granted_skill_name("Greater Glacial Rune"));
        assert!(known_icon_url("Chaos Bolt").is_some());
    }

    #[test] fn purity_of_ice_maps_and_image_magic_validates() {
        assert_eq!(known_icon_url("Purity of Ice").as_deref(),
            Some("https://metabot.gg/web/path-of-exile-2/2dart/skillicons/purityofcoldweaponskill.webp"));
        let mut webp = b"RIFF\x00\x00\x00\x00WEBPVP8 ".to_vec();
        webp.resize(128, 0);
        assert!(is_image_bytes(&webp));
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.resize(128, 0);
        assert!(is_image_bytes(&png));
        assert!(!is_image_bytes(b"<html>not an image</html>"));
        assert!(!is_image_bytes(b""));
    }

    #[test] fn og_image_accepts_skill_icon_rejects_gem() {
        let skill = r#"<meta property="og:image" content="https://metabot.gg/web/path-of-exile-2/2dart/skillicons/alphashowlskill.webp"/>"#;
        assert_eq!(og_skill_icon_url(skill).as_deref(),
            Some("https://metabot.gg/web/path-of-exile-2/2dart/skillicons/alphashowlskill.webp"));
        let buff = r#"<meta property="og:image" content="https://metabot.gg/web/path-of-exile-2/2dart/bufficons/beetlebite.webp"/>"#;
        assert!(og_skill_icon_url(buff).is_some());
        // Gem image must never stand in for the skill icon.
        let gem = r#"<meta property="og:image" content="https://metabot.gg/web/path-of-exile-2/2ditems/gems/new/castoncritmetaskillgem.webp"/>"#;
        assert!(og_skill_icon_url(gem).is_none());
        assert!(og_skill_icon_url("<html></html>").is_none());
    }

    #[test] fn cache_prune_oldest_first_within_limit() {
        let entries = vec![
            (PathBuf::from("new.webp"), 40, 300),
            (PathBuf::from("old.webp"), 40, 100),
            (PathBuf::from("mid.webp"), 40, 200),
        ];
        assert_eq!(prune_selection(entries.clone(), 120), Vec::<PathBuf>::new());
        assert_eq!(prune_selection(entries.clone(), 80),
            vec![PathBuf::from("old.webp")]);
        assert_eq!(prune_selection(entries, 0).len(), 3);
        assert!(cache_file("Cast on Critical").ends_with("castoncritical.webp"));
    }

    #[test] fn granted_skill_coverage_audit() {
        // Universe: official trade stats "Grants Skill:" entries,
        // audited live 2026-12-24 against metabot and poe2db.
        assert_eq!(GRANTED_SKILLS_TOTAL, 218);
        assert_eq!(KNOWN_ICONS.len(), 212);
        assert_eq!(GRANTED_SKILLS_UNVERIFIED.len(), 6);
        for name in GRANTED_SKILLS_UNVERIFIED {
            assert!(known_icon_url(name).is_none(), "{name} listed unverified but mapped");
        }
        // Spot checks across uniques and skill granting bases.
        for name in ["Cast on Critical", "Spark", "Cast on Elemental Ailment",
                     "Raise Shield", "Parry", "Skeletal Warrior Minion"] {
            if !GRANTED_SKILLS_UNVERIFIED.contains(&name) {
                assert!(known_icon_url(name).is_some(), "{name}");
            }
        }
    }

    #[test] fn poe2db_icon_extraction() {
        let html = r#"<img src="https://cdn.poe2db.tw/image/art/2dart/skillicons/4k/SorceressSpark.webp">"#;
        assert_eq!(poe2db_icon_url(html).as_deref(),
            Some("https://metabot.gg/web/path-of-exile-2/2dart/skillicons/sorceressspark.webp"));
        assert!(poe2db_icon_url("<html></html>").is_none());
    }
}
