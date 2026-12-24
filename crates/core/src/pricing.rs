use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Listing {
    pub price_divine: f64,
    /// Seller amount in seller currency, shown exactly as listed.
    #[serde(default)] pub amount: f64,
    pub currency: String,
    pub age_minutes: f64,
    pub instant_buyout: bool,
    pub in_demand: bool,
    pub gone: bool,
    pub seller: String,
    pub id: String,
    /// Official item image URL from the trade listing (item.icon).
    #[serde(default)] pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Estimate {
    pub suggested: f64, pub quick: f64, pub fair: f64, pub patient: f64,
    pub sell_chance: u32, pub expected: String,
    pub valid: usize, pub ignored: usize, pub confidence: String,
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() { return 0.0; }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 { v[n/2] } else { (v[n/2-1] + v[n/2]) / 2.0 }
}

/// Suggested price built to actually sell. Fresh instant buyout only for the
/// main estimate, inflated/duplicate/stale removed, in demand and gone raise
/// demand, suggested below fair, quick below suggested with a floor.
/// Never a guaranteed sale: chance and expected time only.
pub fn estimate(listings: &[Listing]) -> Option<Estimate> {
    let mut ignored = 0usize;
    // Dedupe same seller + same price (price fixing / duplicates).
    let mut seen = std::collections::HashSet::new();
    let mut pool: Vec<&Listing> = Vec::new();
    for l in listings {
        if !l.instant_buyout || l.price_divine <= 0.0 { ignored += 1; continue; }
        if !seen.insert(format!("{}|{:.2}", l.seller, l.price_divine)) { ignored += 1; continue; }
        pool.push(l);
    }
    if pool.is_empty() { return None; }
    let med = median(pool.iter().map(|l| l.price_divine).collect());
    // Remove inflated: above 2.5x median. Remove stale: older than 3 days
    // unless nothing fresher exists.
    let fresh: Vec<&&Listing> = pool.iter().filter(|l| l.age_minutes <= 4320.0).collect();
    let base: Vec<&&Listing> = if fresh.len() >= 3 { fresh } else { pool.iter().collect() };
    let mut valid: Vec<&&Listing> = Vec::new();
    for l in base {
        if l.price_divine > med * 2.5 && med > 0.0 { ignored += 1; } else { valid.push(l); }
    }
    if valid.is_empty() { return None; }
    let prices: Vec<f64> = valid.iter().map(|l| l.price_divine).collect();
    let fair = median(prices.clone());
    let demand = valid.iter().filter(|l| l.in_demand || l.gone).count() as f64;
    let demand_boost = (demand / valid.len() as f64).min(0.5);
    // Suggested: about 9% below fair, less discount when demand is proven.
    let suggested = (fair * (0.91 + demand_boost * 0.06)).max(1.0);
    // Quick: clearly below suggested, about 17% below fair, floored by the
    // cheapest fresh valid listing minus a bounded step, never desperation.
    let cheapest = prices.iter().cloned().fold(f64::INFINITY, f64::min);
    let floor = (cheapest * 0.85).max(fair * 0.70);
    let quick = (fair * 0.83).max(floor).min(suggested - 1.0).max(1.0);
    let patient = fair * 1.17;
    let chance = (78.0 + demand_boost * 30.0).min(94.0) as u32;
    Some(Estimate {
        suggested: suggested.round(), quick: quick.round().min(suggested.round() - 1.0).max(1.0),
        fair: fair.round(), patient: patient.round(),
        sell_chance: chance,
        expected: if chance >= 88 { "likely within 2h".into() } else { "likely within a day".into() },
        valid: valid.len(), ignored,
        confidence: if valid.len() >= 10 { "high".into() } else if valid.len() >= 4 { "medium".into() } else { "low".into() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(price: f64, age: f64, seller: &str) -> Listing {
        Listing { price_divine: price, amount: price, currency: "divine".into(), age_minutes: age,
            instant_buyout: true, in_demand: false, gone: false, seller: seller.into(), id: seller.into(), icon: String::new() }
    }
    #[test] fn inflated_and_duplicates_removed() {
        let mut v: Vec<Listing> = (0..8).map(|i| l(40.0 + i as f64, 60.0, &format!("s{i}"))).collect();
        v.push(l(500.0, 60.0, "inflated")); v.push(l(40.0, 60.0, "s0"));
        let e = estimate(&v).unwrap();
        assert!(e.fair < 60.0); assert!(e.ignored >= 2);
    }
    #[test] fn quick_below_fair_with_floor() {
        let v: Vec<Listing> = [39.0,42.0,44.0,46.0,48.0,50.0,52.0,54.0].iter().enumerate()
            .map(|(i,p)| l(*p, 30.0, &format!("s{i}"))).collect();
        let e = estimate(&v).unwrap();
        assert!(e.quick < e.suggested && e.suggested < e.fair && e.fair < e.patient, "{e:?}");
        assert!(e.quick >= e.fair * 0.65, "quick not desperation: {e:?}");
    }
    #[test] fn stale_and_non_instant_ignored() {
        let mut v: Vec<Listing> = (0..5).map(|i| l(20.0 + i as f64, 30.0, &format!("s{i}"))).collect();
        let mut old = l(5.0, 99999.0, "old"); v.push(old.clone());
        old.instant_buyout = false; old.seller = "manual".into(); v.push(old);
        let e = estimate(&v).unwrap();
        assert!(e.fair >= 20.0);
    }
    #[test] fn empty_is_none_never_invented() { assert!(estimate(&[]).is_none()); }
}

/// Display currency chosen by magnitude, never force Divine on a
/// cheap item. Thresholds: >= 2 Divine shows Divine; below that
/// Exalted while it is at least 10 Exalted; tiny values Chaos when
/// a chaos rate is known, else Exalted with decimals.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayPrice { pub amount: f64, pub currency: String }
pub fn currency_name(id: &str) -> String {
    match id {
        "divine" => "Divine Orb".into(), "exalted" => "Exalted Orb".into(),
        "chaos" => "Chaos Orb".into(), "mirror" => "Mirror of Kalandra".into(),
        "annul" => "Orb of Annulment".into(), "regal" => "Regal Orb".into(),
        "alch" => "Orb of Alchemy".into(), "vaal" => "Vaal Orb".into(),
        "gcp" => "Gemcutter's Prism".into(), "jewellers" => "Jeweller's Orb".into(),
        "fusing" => "Orb of Fusing".into(), "chance" => "Orb of Chance".into(),
        "transmutation" => "Orb of Transmutation".into(),
        "augmentation" => "Orb of Augmentation".into(),
        "alteration" => "Orb of Alteration".into(),
        other => other.split(['-','_']).map(|w| {
            let mut c=w.chars(); match c.next(){Some(f)=>f.to_uppercase().collect::<String>()+c.as_str(),None=>String::new()}
        }).collect::<Vec<_>>().join(" "),
    }
}
/// Name is mandatory for every currency except Divine (Leonardo rule).
pub fn currency_label(id: &str) -> Option<String> {
    if id == "divine" { None } else { Some(currency_name(id)) }
}
pub fn display_price(divine_value: f64, exalted_per_divine: f64, chaos_per_divine: f64) -> DisplayPrice {
    if divine_value >= 2.0 || exalted_per_divine <= 0.0 {
        return DisplayPrice { amount: divine_value, currency: "divine".into() };
    }
    let exalted = divine_value * exalted_per_divine;
    if exalted < 10.0 && chaos_per_divine > 0.0 {
        return DisplayPrice { amount: divine_value * chaos_per_divine, currency: "chaos".into() };
    }
    DisplayPrice { amount: exalted, currency: "exalted".into() }
}
pub fn format_amount(amount: f64) -> String {
    if amount >= 100.0 { format!("{amount:.0}") }
    else if amount >= 10.0 { format!("{amount:.1}").trim_end_matches(".0").to_string() }
    else { format!("{amount:.2}").trim_end_matches('0').trim_end_matches('.').to_string() }
}
#[cfg(test)]
mod currency_tests {
    use super::*;
    #[test] fn magnitude_thresholds() {
        assert_eq!(display_price(42.0,292.0,23.5).currency,"divine");
        let cheap=display_price(0.5,292.0,23.5);
        assert_eq!(cheap.currency,"exalted"); assert!((cheap.amount-146.0).abs()<0.1);
        assert_eq!(display_price(0.02,292.0,23.5).currency,"chaos");
        assert_eq!(display_price(1.5,292.0,23.5).currency,"exalted");
    }
    #[test] fn naming_rule() {
        assert_eq!(currency_label("divine"),None);
        assert_eq!(currency_label("chaos").as_deref(),Some("Chaos Orb"));
        assert_eq!(currency_label("exalted").as_deref(),Some("Exalted Orb"));
        assert_eq!(currency_label("mirror").as_deref(),Some("Mirror of Kalandra"));
        assert_eq!(currency_name("perfect-jewellers-orb"),"Perfect Jewellers Orb");
    }
}
