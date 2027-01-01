//! Fuel and weight: what is in the tanks, what it was over the flight, and how far it goes.
use crate::flight::Flight;
use crate::now::own_at;

pub const LB: f64 = 2.20462;

/// Name, empty, fuel inside and most at takeoff in kilograms, and one outside tank: empty, fuel.
/// From the aircraft files of DCS 2.9.34 (CoreMods\aircraft).
type Kind = (&'static str, f64, f64, f64, Option<(f64, f64)>);
const KINDS: [Kind; 9] = [
    ("F/A-18C", 11382.0, 4900.0, 23541.0, Some((132.0, 1018.0))), ("F-16C", 9026.0, 3249.0, 19187.0, None), ("F-15E", 17661.0, 10245.5, 36741.0, None), ("F-4E", 14742.0, 5510.5, 28122.0, None), ("A-10A", 11625.0, 5029.0, 21081.0, None),
    ("AJS37", 10749.0, 4476.0, 20000.0, None), ("M-2000C", 7600.0, 3165.0, 16500.0, None), ("JF-17", 6586.0, 2325.0, 12500.0, None), ("J-11A", 17500.0, 9400.0, 33000.0, None),
];
/// Kilograms, from the weapon files of DCS 2.9.34. Racks and pylons are not in here.
const LOADS: [(&str, f64); 16] = [
    ("AIM-120C", 161.48), ("AIM-120B", 157.85), ("AIM-9X", 84.46), ("AIM-9M", 85.73), ("AIM-9P", 74.84), ("AIM-7", 231.0), ("R-27R", 253.0), ("R-27ER", 351.0), ("R-27T", 245.0), ("R-27ET", 343.0), ("R-60", 43.5),
    ("Mk-82", 228.0), ("Mk-83", 454.0), ("Mk-84", 908.0), ("GBU-31", 934.0), ("GBU-38", 241.0),
];

pub fn kind(plane: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| plane.starts_with(k.0))
}
/// Fuel that fits inside, in pounds.
pub fn inside(plane: &str) -> Option<f64> {
    kind(plane).map(|k| k.2 * LB)
}

fn number(s: &str) -> Option<f64> {
    s.trim().trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()
}

/// Pounds from the engine numbers: kilograms for some aircraft, a share of the tank for others.
pub fn from_engine(plane: &str, inner: Option<f64>, outer: Option<f64>) -> Option<f64> {
    let outer = outer.unwrap_or(0.0).max(0.0);
    match inner? {
        k if k > 2.0 => Some((k + outer) * LB),
        share if share > 0.0 => Some(share * inside(plane)? + outer * LB),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub t: f64,
    /// Which aircraft, so a new one starts a new line.
    pub who: u64,
    /// Pounds.
    pub fuel: f64,
    /// Pounds a second.
    pub flow: f64,
    /// Pounds this aircraft burned so far.
    pub used: f64,
}

/// One point for every second of the flight.
pub fn history(f: &Flight) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    // Total on the fuel display, and the value in the cockpit in kilograms.
    let (mut shown, mut dial) = (None, None);
    let mut screens = f.events.iter().filter(|e| e.name == "screen" && matches!(e.args.first().map(String::as_str), Some("5" | "cockpit"))).peekable();
    let mut own = None;
    for o in &f.own {
        if o.key == "self" {
            let new = o.values.first().map(|v| *v as u64);
            // Another aircraft: what the last one showed says nothing about it.
            if new != own {
                (own, shown, dial) = (new, None, None);
            }
        }
        if o.key != "engine" || o.values.len() < 6 {
            continue;
        }
        if out.last().is_some_and(|p| o.t < p.t + 1.0) {
            continue;
        }
        while let Some(e) = screens.next_if(|e| e.t <= o.t) {
            for line in e.args[1..].iter().flat_map(|a| a.split('\n')) {
                match line.split_once('\t') {
                    Some(("txt_FUEL_UP", v)) => shown = number(v),
                    Some(("BASE_SENSOR_FUEL_TOTAL", v)) => dial = v.parse::<f64>().ok().filter(|k| *k > 0.0).map(|k| k * LB),
                    None if line == "txt_FUEL_UP" => shown = None,
                    _ => {}
                }
            }
        }
        // Looking through every aircraft is slow, so only when DCS did not say which one it is.
        let Some(who) = own.or_else(|| own_at(f, o.t).map(|k| k.0)) else { continue };
        let v = |i: usize| o.values.get(i).filter(|v| v.is_finite()).map(|v| *v as f64);
        let Some(fuel) = shown.or(dial).or_else(|| from_engine(&crate::library::plain(&own_at(f, o.t)?.1.info.name), v(6), v(7))) else { continue };
        let flow = (v(4).unwrap_or(0.0) + v(5).unwrap_or(0.0)) * LB;
        // A long hole is no flying time we know anything about.
        let used = out.last().filter(|p| p.who == who).map_or(0.0, |p| p.used + (p.flow + flow) / 2.0 * (o.t - p.t).min(10.0));
        out.push(Point { t: o.t, who, fuel, flow, used });
    }
    out
}

/// Name, how many, and pounds together. None: not known what it weighs.
pub fn load(plane: &str, stations: &[(String, u32)]) -> Vec<(String, u32, Option<f64>)> {
    let mut out: Vec<(String, u32, Option<f64>)> = Vec::new();
    for (name, n) in stations.iter().filter(|s| s.1 > 0) {
        let one = if name == "Fuel tank" { kind(plane).and_then(|k| k.4).map(|t| t.0) } else { LOADS.iter().find(|l| l.0 == name).map(|l| l.1) }.map(|k| k * LB * *n as f64);
        match out.iter_mut().find(|o| o.0 == *name) {
            Some(o) => (o.1, o.2) = (o.1 + n, o.2.zip(one).map(|(a, b)| a + b)),
            None => out.push((name.clone(), *n, one)),
        }
    }
    out
}

/// Pounds left after flying there, below zero when it is too far. Speed in metres and burn in pounds a second.
pub fn arrive(fuel: f64, burn: f64, speed: f64, far: f64) -> Option<f64> {
    (speed > 50.0 && burn > 0.01).then(|| fuel - burn * far / speed)
}
/// Seconds you can keep flying straight away before the way back uses more than `keep` leaves.
pub fn turn_back(arrive: f64, keep: f64, burn: f64) -> f64 {
    (arrive - keep) / (2.0 * burn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_sample() {
        let h = history(&crate::sample::flight());
        let (a, b) = (h[0], h[h.len() - 1]);
        assert!(h.len() > 150 && (a.fuel - 10800.0).abs() < 60.0 && (a.fuel - b.fuel - (b.used - a.used)).abs() < 30.0, "{a:?} {b:?}");
    }

    #[test]
    fn a_dial_that_stays_at_zero_is_no_empty_tank() {
        // The F-16C has the Hornet's value in its cockpit, but it is always 0.
        let mut f = crate::sample::flight();
        f.events.retain(|e| e.name != "screen");
        f.events.push(crate::flight::Event { t: 0.0, name: "screen".into(), args: vec!["cockpit".into(), "BASE_SENSOR_FUEL_TOTAL\t0".into()] });
        f.events.sort_by(|a, b| a.t.total_cmp(&b.t));
        assert!(history(&f).iter().all(|p| p.fuel > 1000.0));
        assert!(crate::now::now(&f, &mut Default::default(), 60.0).fuel.is_some_and(|x| x > 1000.0));
    }

    #[test]
    fn engine_numbers_of_both_sorts() {
        assert_eq!(from_engine("F/A-18C", Some(0.5), None).map(f64::round), Some(5401.0));
        assert_eq!(from_engine("Su-27", Some(1000.0), Some(100.0)).map(f64::round), Some(2425.0));
        assert_eq!((from_engine("Su-27", Some(0.5), None), number("9720T"), number("")), (None, Some(9720.0), None));
    }

    #[test]
    fn weighs_what_hangs_there() {
        let l = load("F/A-18C", &[("AIM-120C".into(), 2), ("Fuel tank".into(), 1), ("AIM-120C".into(), 1), ("Bomb".into(), 1), ("Pod".into(), 0)]);
        assert_eq!(l.len(), 3);
        assert!(l[0].1 == 3 && (l[0].2.unwrap() - 1068.0).abs() < 1.0 && (l[1].2.unwrap() - 291.0).abs() < 1.0 && l[2].2.is_none());
    }

    #[test]
    fn turning_back_in_time_leaves_exactly_the_rest() {
        let (fuel, burn, v, far) = (6000.0, 2.0, 200.0, 100e3);
        let t = turn_back(arrive(fuel, burn, v, far).unwrap(), 3000.0, burn);
        assert_eq!(t, 500.0);
        assert_eq!(arrive(fuel - burn * t, burn, v, far + v * t), Some(3000.0));
        assert_eq!(arrive(fuel, burn, 10.0, far), None);
    }
}
