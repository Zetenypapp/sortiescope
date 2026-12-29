//! Prints what a recording really holds: cargo run --example report -- file.sortie
use sortiescope::{file, library};
use std::collections::BTreeMap;

fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).expect("which recording?"));
    let (f, lost) = file::read(&path).unwrap();
    let s = library::summary(Some(&path), &f, lost > 0);
    println!("{} | {} | {} | {:.1} s | kills {} | bytes unreadable {lost} | {:?}", s.name, s.aircraft, s.map, s.seconds, s.kills, f.meta);
    for (n, v) in &s.got {
        println!("  {n}: {}", if v.is_empty() { "-" } else { v });
    }
    println!("OBJECTS");
    for (id, k) in &f.tracks {
        let (a, b) = (k.samples.first(), k.samples.last());
        let gap = k.samples.windows(2).map(|w| w[1].0 - w[0].0).fold(0.0, f64::max);
        println!("  {id} {:?} {:?} {} '{}' human={} n={} {:.1}-{:.1} gone={:?} alt {:.0}-{:.0} biggest gap {gap:.2}", k.info.kind, k.info.side, k.info.name, k.info.unit, k.info.human, k.samples.len(), a.map_or(0.0, |s| s.0), b.map_or(0.0, |s| s.0), k.gone, k.samples.iter().map(|s| s.1.alt).fold(f64::MAX, f64::min), k.samples.iter().map(|s| s.1.alt).fold(f64::MIN, f64::max));
    }
    println!("OWN");
    let mut own: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    f.own.iter().for_each(|o| own.entry(&o.key).or_default().push(o));
    for (k, v) in own {
        let wide = v.iter().map(|o| o.values.len()).max().unwrap_or(0);
        let range: Vec<_> = (0..wide).map(|i| v.iter().filter_map(|o| o.values.get(i)).filter(|x| x.is_finite()).fold((f32::MAX, f32::MIN), |r, x| (r.0.min(*x), r.1.max(*x)))).map(|r| if r.0 > r.1 { "none".into() } else { format!("{:.3}..{:.3}", r.0, r.1) }).collect();
        println!("  {k} n={} {:.1}-{:.1}: {}", v.len(), v[0].t, v[v.len() - 1].t, range.join(" | "));
    }
    println!("EVENTS");
    f.events.iter().for_each(|e| println!("  {:.1} {} {:?}", e.t, e.name, e.args));
}
