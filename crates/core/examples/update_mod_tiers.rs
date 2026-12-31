//! Regenerate data/mod_tiers.tsv from poe2db class
//! pages. Development time only: runtime never fetches
//! poe2db, Ctrl+D stays offline and synchronous.
//! Factual ladder counts and ranges only, grouped by
//! family, generation side and joint mod text, steps
//! ordered by required level descending so the first
//! step is T1.

use std::collections::BTreeMap;
use vaal_core::mod_tiers::{normalize_template, VARIANTS};

fn strip_html(text: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' => { in_tag = false; out.push(' '); }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&#39;", "'")
        .replace("&quot;", "\"")
}

fn ranges(text: &str) -> Vec<(f64, f64)> {
    // Parenthesized ranges in poe2db text: (42-50),
    // (20-10) reduced wording, single (5) fixed.
    let mut out = Vec::new();
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '(' {
            let mut j = i + 1;
            let mut inner = String::new();
            while j < bytes.len() && bytes[j] != ')' {
                inner.push(bytes[j]);
                j += 1;
            }
            let inner = inner.trim();
            let parts: Vec<&str> = inner.split(['-', '–', '—'])
                .collect();
            if parts.len() == 2 {
                if let (Ok(lo), Ok(hi)) = (
                    parts[0].trim().parse::<f64>(),
                    parts[1].trim().parse::<f64>()) {
                    out.push((lo, hi));
                }
            } else if let Ok(v) = inner.parse::<f64>() {
                out.push((v, v));
            }
            i = j;
        }
        i += 1;
    }
    out
}

fn extract_mods_view(html: &str) -> serde_json::Value {
    let start = html.find("new ModsView(")
        .expect("ModsView object") + "new ModsView(".len();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (i, c) in html[start..].char_indices() {
        if in_str {
            if esc { esc = false; }
            else if c == '\\' { esc = true; }
            else if c == '"' { in_str = false; }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return serde_json::from_str(
                        &html[start..start + i + 1])
                        .expect("ModsView JSON");
                }
            }
            _ => {}
        }
    }
    panic!("unterminated ModsView object");
}

fn as_f64(v: &serde_json::Value) -> f64 {
    v.as_f64().or_else(|| v.as_str()
        .and_then(|s| s.parse().ok())).unwrap_or(0.0)
}

fn main() {
    let client = reqwest::blocking::Client::builder()
        .user_agent("VaalValue tier table generator")
        .build().unwrap();
    // (template, desecrated, steps) -> variant mask
    let mut ladders: BTreeMap<(String, bool, String), u64> =
        BTreeMap::new();
    for (variant, slug) in VARIANTS.iter().enumerate() {
        let html = client.get(format!("https://poe2db.tw/{slug}"))
            .send().unwrap_or_else(|e| panic!("{slug}: {e}"))
            .text().unwrap();
        if !html.contains("new ModsView(") {
            eprintln!("{slug} MISSING len {}", html.len());
            continue;
        }
        let view = extract_mods_view(&html);
        for (bucket, desecrated) in
            [("normal", false), ("desecrated", true)] {
            let Some(rows) = view.get(bucket)
                .and_then(|v| v.as_array()) else { continue };
            // family + side + joint template -> steps
            let mut groups: BTreeMap<String,
                Vec<(f64, Vec<(f64, f64)>)>> = BTreeMap::new();
            for row in rows {
                let gen = as_f64(&row["ModGenerationTypeID"]);
                if gen != 1.0 && gen != 2.0 { continue; }
                if !desecrated && as_f64(&row["DropChance"]) <= 0.0 {
                    continue;
                }
                let family = row["ModFamilyList"].as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_str())
                        .collect::<Vec<_>>().join("+"))
                    .unwrap_or_default();
                let text = strip_html(
                    row["str"].as_str().unwrap_or(""));
                let lines: Vec<String> = text.split('\n')
                    .map(|l| normalize_template(l.trim()))
                    .filter(|l| !l.is_empty()).collect();
                if lines.is_empty() { continue; }
                let template = lines.join(" | ");
                let level = as_f64(&row["Level"]);
                groups.entry(format!("{family}|{gen}|{template}"))
                    .or_default()
                    .push((level, ranges(&text)));
            }
            for (key, mut steps) in groups {
                let template = key.splitn(3, '|').nth(2)
                    .unwrap().to_string();
                steps.sort_by(|a, b|
                    b.0.partial_cmp(&a.0).unwrap());
                steps.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
                let encoded = steps.iter().map(|(_, ranges)| {
                    ranges.iter().map(|(lo, hi)|
                        format!("{lo}:{hi}"))
                        .collect::<Vec<_>>().join(",")
                }).collect::<Vec<_>>().join(";");
                *ladders.entry((template, desecrated, encoded))
                    .or_insert(0) |= 1u64 << variant;
            }
        }
        eprintln!("{slug} done, {} ladders", ladders.len());
    }
    let mut out = String::from(
        "# Tier ladder counts and ranges from poe2db.tw class pages, generated by examples/update_mod_tiers.rs\n");
    for ((template, desecrated, steps), mask) in &ladders {
        out.push_str(&format!("{template}\t{}\t{mask:x}\t{steps}\n",
            if *desecrated { "desecrated" } else { "normal" }));
    }
    // Sentinels: fail without writing when a known
    // ladder changes shape under us.
    let staves = 1u64 << VARIANTS.iter()
        .position(|v| *v == "Staves").unwrap();
    let count = |template: &str, desecrated: bool| {
        ladders.iter().find(|((t, d, _), mask)|
            t == template && *d == desecrated
            && *mask & staves != 0)
            .map(|((_, _, steps), _)| steps.split(';').count())
    };
    assert_eq!(count(
        "+# to maximum number of elemental infusions", false),
        Some(2), "infusions sentinel");
    assert_eq!(count(
        "gain #% of damage as extra chaos damage", true),
        Some(1), "gain chaos sentinel");
    assert_eq!(count("#% more spell damage", false),
        Some(8), "more spell sentinel");
    std::fs::write("crates/core/data/mod_tiers.tsv", out).unwrap();
    eprintln!("wrote {} ladders", ladders.len());
}
