//! Where a flight went: path, waypoints, autopilot and landings.
use crate::flight::{wrap, Flight, Pose, Track};
use crate::facts::{shown_waypoint, velocity, Waypoint};
use crate::now::metres;
use crate::screens::Screens;
use std::collections::BTreeMap;

/// The autopilot and what the aircraft is set to, from one moment until the next one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mode {
    /// None: this aircraft doesn't say. Empty: off.
    pub auto: Option<String>,
    pub thrust: Option<bool>,
    pub master: String,
    pub sub: String,
    /// Heading the F/A-18C autopilot is set to, by its own compass.
    pub heading: Option<f64>,
}

fn plain(word: &str) -> &str {
    let list = [
        ("FOLLOW_ROUTE", "Follow route"), ("BARO_HOLD", "Hold altitude"), ("RADIO_HOLD", "Hold height above ground"), ("BARO_ROLL_HOLD", "Hold altitude and bank"), ("HORIZON_HOLD", "Fly level"), ("PITCH_BANK_HOLD", "Hold pitch and bank"),
        ("NAV", "Navigation"), ("BVR", "Long range combat"), ("CAC", "Close combat"), ("LNG", "Missile along the nose"), ("A2G", "Air to ground"), ("ROUTE", "Route"), ("ARRIVAL", "Arrival"), ("LANDING", "Landing"), ("GUN", "Gun"), ("RWS", "Searching"),
        ("TWS", "Searching while tracking"), ("STT", "One target locked"), ("VERTICAL_SCAN", "Vertical scan"), ("BORE", "Straight ahead"), ("HELMET", "Helmet sight"), ("FLOOD", "Wide beam"), ("ETS", "Finding radars"), ("PINPOINT", "Guided weapon"), ("UNGUIDED", "Unguided weapon"),
        ("OFF", ""), ("ATTH", "Hold attitude"), ("HSEL", "Hold heading"), ("BALT", "Hold altitude"), ("RALT", "Hold height above ground"), ("CPL", "Follow waypoint"),
    ];
    list.iter().find(|x| x.0 == word).map_or(word, |x| x.1)
}

/// What the F/A-18C writes on its screens, looked at once a second.
fn hornet(f: &Flight, own: &dyn Fn(f64) -> Option<Pose>) -> (Vec<(f64, Mode)>, Vec<(f64, Waypoint)>) {
    let (mut modes, mut points): (Vec<(f64, Mode)>, BTreeMap<i32, (f64, f64, Waypoint)>) = Default::default();
    let screens = || f.events.iter().filter(|e| e.name == "screen");
    let (Some(from), Some(to)) = (screens().next().map(|e| e.t), f.own.last().map(|o| o.t)) else { return Default::default() };
    let (mut s, mut chosen, mut off, mut seen) = (Screens::default(), String::new(), Vec::new(), Vec::new());
    let jets = crate::screens::jets(f);
    for i in 0..=((to - from).clamp(0.0, 1e5)) as usize {
        let t = from + i as f64;
        let Some(me) = own(t) else { continue };
        s.go(f, t);
        s.from = crate::screens::since(&jets, t);
        let word = |key: &str| ["2", "3", "4"].iter().find_map(|p| s.page(p)?.get(key));
        if let Some(h) = word("AC_heading").and_then(|h| h.trim_end_matches('°').parse::<f64>().ok()) {
            off.push(wrap(me.heading - h.to_radians()));
        }
        // Read again while it changes, so the closest look counts.
        if let (Some((Some(n), b, r, _)), true) = (shown_waypoint(&s), i % 5 == 0) {
            seen.push((t, n as i32, b.to_radians(), r, me));
        }
        let Some(hud) = s.page("1") else { continue };
        let advice = word("AdvisoriesLine");
        let on = advice.map(|a| a.contains("A/P"));
        if let Some(u) = s.page("6") {
            let picked: Vec<&str> = (1..=5).filter(|i| u.get(&format!("UFC_OptionCueing{i}")).is_some_and(|c| c.contains(':'))).filter_map(|i| u.get(&format!("UFC_OptionDisplay{i}"))).map(|d| d.trim()).filter(|d| ["ATTH", "HSEL", "BALT", "RALT", "CPL"].contains(d)).map(plain).collect();
            if !picked.is_empty() {
                chosen = picked.join(", ");
            }
        }
        if on == Some(false) {
            chosen.clear();
        }
        let begins = |k: &[&str]| hud.keys().any(|h| k.iter().any(|b| h.starts_with(b)));
        let before = modes.last().map(|m| m.1.clone()).unwrap_or_default();
        let m = Mode {
            auto: on.map(|on| if !on { String::new() } else if chosen.is_empty() { "On".into() } else { chosen.clone() }).or(before.auto),
            thrust: (!hud.is_empty()).then(|| hud.values().any(|v| v == "ATC")),
            master: if hud.is_empty() { String::new() } else if begins(&["AA_", "HUD_AA"]) { "Air to air".into() } else if begins(&["AG_", "CCIP"]) { "Air to ground".into() } else { "Navigation".into() },
            sub: String::new(),
            heading: word("HSELData").and_then(|h| h.trim_end_matches('°').parse().ok()),
        };
        if modes.last().is_none_or(|l| l.1 != m) {
            modes.push((t, m));
        }
    }
    // The compass is off by the same few degrees everywhere on a map.
    off.sort_by(f64::total_cmp);
    if let Some(off) = off.get(off.len() / 2) {
        for (t, n, b, r, me) in seen {
            let a = b + off;
            let lat = me.lat + r * a.cos() / 111_200.0;
            let w = Waypoint { n, lat, lon: me.lon + r * a.sin() / (111_320.0 * me.lat.to_radians().cos()), alt: 0.0, speed: 0.0, eta: 0.0, action: String::new() };
            let first = points.get(&n).map_or(t, |p| p.0);
            if points.get(&n).is_none_or(|p| r < p.1) {
                points.insert(n, (first, r, w));
            }
        }
    }
    (modes, points.into_values().map(|p| (p.0, p.2)).collect())
}

#[derive(Clone, Debug, Default)]
pub struct Trip {
    /// Once a second: where the player was, and the height of the ground there.
    pub path: Vec<(f64, Pose, Option<f64>)>,
    pub modes: Vec<(f64, Mode)>,
    /// Waypoints of the F/A-18C, as far as its map page showed them, and since when.
    pub seen: Vec<(f64, Waypoint)>,
    pub landings: Vec<Landing>,
}

pub fn trip(f: &Flight, mine: &[&Track]) -> Trip {
    let own = |t: f64| mine.iter().find_map(|k| k.at(t));
    let mut out = Trip::default();
    let mut agl = f.own.iter().filter(|o| o.key == "agl" && o.values.first().is_some_and(|v| v.is_finite())).map(|o| (o.t, o.values[0] as f64)).peekable();
    let mut last = f64::MIN;
    let mut points: Vec<(f64, Pose)> = mine.iter().flat_map(|k| &k.samples).copied().collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (t, p) in points {
        if t < last + 1.0 {
            continue;
        }
        last = t;
        while agl.next_if(|a| a.0 < t - 0.2).is_some() {}
        out.path.push((t, p, agl.peek().filter(|a| a.0 < t + 1.0).map(|a| p.alt - a.1)));
    }
    let told: Vec<_> = f.events.iter().filter(|e| e.name == "mode" && e.args.len() > 3).map(|e| (e.t, Mode { auto: Some(plain(&e.args[2]).into()), thrust: Some(e.args[3] == "1"), master: plain(&e.args[0]).into(), sub: plain(&e.args[1]).into(), heading: None })).collect();
    if told.is_empty() {
        (out.modes, out.seen) = hornet(f, &own);
    } else {
        out.modes = told;
        out.modes.dedup_by(|a, b| a.1 == b.1);
    }
    out.landings = mine.iter().flat_map(|k| landings(f, k)).collect();
    out
}

/// One landing, measured against a line of our own: DCS doesn't share where its runways are.
#[derive(Clone, Debug)]
pub struct Landing {
    pub t: f64,
    /// Name of the airfield when DCS said it.
    pub place: String,
    pub carrier: bool,
    /// Compass direction of the roll, which is where the runway points.
    pub heading: f64,
    /// Metres to touchdown (negative after it), metres high above the touchdown point, metres right of the line.
    pub path: Vec<(f64, f64, f64)>,
    pub speed: f64,
    pub sink: f64,
    pub aoa: Option<f64>,
    pub bank: f64,
    pub score: u32,
    pub say: String,
}

/// The ideal way down, in degrees.
pub fn slope(carrier: bool) -> f64 {
    if carrier { 3.5 } else { 3.0 }
}

fn landings(f: &Flight, k: &Track) -> Vec<Landing> {
    let mut out: Vec<Landing> = Vec::new();
    let (Some(first), Some(end)) = (k.samples.first(), k.samples.last()) else { return out };
    // Height above whatever is below: from DCS when it says so.
    let heights: Vec<(f64, f64)> = f.own.iter().filter(|o| o.key == "agl" && o.t >= first.0 && o.t <= end.0 && o.values.first().is_some_and(|v| v.is_finite())).map(|o| (o.t, o.values[0] as f64)).collect();
    // The wheels are down where the height stays what it is when standing.
    let Some(low) = heights.iter().map(|h| h.1).reduce(f64::min).filter(|h| *h < 8.0) else { return out };
    let mut flew = false;
    for (i, (t, h)) in heights.iter().enumerate() {
        flew |= *h > low + 30.0;
        if !flew || *h > low + 0.6 || heights[i..].iter().take_while(|x| x.0 < t + 2.0).any(|x| x.1 > low + 2.0) {
            continue;
        }
        flew = false;
        let (Some(down), Some(v)) = (k.at(*t), velocity(k, *t)) else { continue };
        let ship = f.tracks.values().filter(|s| s.info.kind[0] == 3).filter_map(|s| Some((metres(&s.at(*t)?, &down), s))).filter(|s| s.0[0].hypot(s.0[1]) < 250.0).map(|s| s.1).next();
        // On a ship everything is seen from the ship, which moves.
        let base = |q: f64| ship.and_then(|s| Some(metres(&s.at(*t)?, &s.at(q)?))).unwrap_or([0.0; 3]);
        let place = |q: f64| k.at(q).map(|p| { let (a, b) = (metres(&down, &p), base(q)); [a[0] - b[0], a[1] - b[1], a[2]] });
        // The runway points where the roll goes: from two seconds after touchdown until it gets slow.
        let roll: Vec<[f64; 3]> = (2..25).filter_map(|s| place(t + s as f64)).take_while(|p| p[0].hypot(p[1]) < 3000.0).collect();
        let fast = roll.windows(2).take_while(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) > 20.0).count();
        let (from, to) = if fast > 1 { (roll[0], roll[fast]) } else { ([0.0; 3], [v[0], v[1], 0.0]) };
        let a = (to[1] - from[1]).atan2(to[0] - from[0]);
        let (sin, cos) = a.sin_cos();
        let path: Vec<(f64, f64, f64)> = (0..).map(|n| t - 240.0 + n as f64 * 0.5).take_while(|q| *q < t + 12.0).filter_map(place).map(|p| {
            let q = [p[0] - from[0], p[1] - from[1]];
            (-(p[0] * cos + p[1] * sin), p[2], q[1] * cos - q[0] * sin)
        }).collect();
        // Only the last straight part counts.
        let start = path.iter().rposition(|p| p.0 > 9000.0 || p.0 > 200.0 && p.2.abs() > p.0 * 0.35).map_or(0, |i| i + 1);
        let path = path[start..].to_vec();
        let near = |key: &str| f.own[f.own.partition_point(|o| o.t < t - 1.0)..].iter().take_while(|o| o.t < t + 0.3).filter(|o| o.key == key).last().and_then(|o| o.values.first()).map(|v| *v as f64);
        let sink = k.at(t - 1.0).zip(k.at(t - 0.3)).map_or(0.0, |(a, b)| ((a.alt - b.alt) / 0.7).max(0.0));
        let carrier = ship.is_some();
        let named = f.events.iter().find(|e| e.name == "landing" && (e.t - t).abs() < 15.0 && (e.args.first() == Some(&k.info.unit) || e.args.first() == f.meta.get("pilot"))).and_then(|e| e.args.get(2)).filter(|n| !n.is_empty()).cloned();
        let mut l = Landing { t: *t, place: named.unwrap_or_else(|| if carrier { "Carrier".into() } else { "Landing".into() }), carrier, heading: a.to_degrees().rem_euclid(360.0), path, speed: near("speed").unwrap_or(v[0].hypot(v[1])), sink, aoa: near("aoa"), bank: down.bank.to_degrees().abs(), score: 0, say: String::new() };
        (l.score, l.say) = judge(&l);
        out.push(l);
    }
    out
}

/// Our own marks: 40 for the way down, 30 for the line, 20 for how hard, 10 for level wings.
fn judge(l: &Landing) -> (u32, String) {
    let want = slope(l.carrier).to_radians().tan();
    let final_part: Vec<_> = l.path.iter().filter(|p| (300.0..5500.0).contains(&p.0)).collect();
    // Degrees too high and degrees right, seen from the touchdown point.
    let mean = |f: &dyn Fn(&(f64, f64, f64)) -> f64| if final_part.is_empty() { None } else { Some(final_part.iter().map(|p| f(p)).sum::<f64>() / final_part.len() as f64) };
    let high = mean(&|p| ((p.1 - p.0 * want) / p.0).to_degrees());
    let (off, side) = (mean(&|p| ((p.1 - p.0 * want) / p.0).to_degrees().abs()), mean(&|p| (p.2 / p.0).to_degrees().abs()));
    let part = |v: f64, good: f64, bad: f64| 1.0 - ((v - good) / (bad - good)).clamp(0.0, 1.0);
    let hard = if l.carrier { (4.5, 8.0) } else { (2.0, 6.0) };
    let score = 40.0 * off.map_or(0.0, |v| part(v, 0.3, 2.5)) + 30.0 * side.map_or(0.0, |v| part(v, 0.4, 4.0)) + 20.0 * part(l.sink, hard.0, hard.1) + 10.0 * part(l.bank, 2.0, 12.0);
    let mut say: Vec<&str> = Vec::new();
    match high { Some(h) if h > 0.7 => say.push("too high on the way in"), Some(h) if h < -0.7 => say.push("too low on the way in"), None => say.push("no straight approach"), _ => {} }
    if side.is_some_and(|s| s > 1.5) { say.push("not lined up") }
    if l.sink > hard.1 * 0.75 { say.push("a hard touchdown") }
    if l.bank > 6.0 { say.push("one wing low") }
    let mut text = if say.is_empty() { "on the path, lined up and soft".to_string() } else { say.join(", ") } + ".";
    text[..1].make_ascii_uppercase();
    (score.round() as u32, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{Event, Info, Own};

    /// Comes in along a heading of 80 degrees at 70 m/s, `steep` degrees down, and rolls out.
    fn approach(steep: f64) -> Flight {
        let mut f = Flight::default();
        f.meta.insert("allowed".into(), "111".into());
        let (dir, mut k) = (80f64.to_radians(), Track { info: Info { kind: [1, 1, 1, 0], unit: "Me".into(), human: true, ..Default::default() }, ..Default::default() });
        for i in 0..1300 {
            let t = i as f64 / 10.0;
            let before = 100.0 - t;
            // Slows down from 70 m/s after touchdown.
            let along = if before > 0.0 { -before * 70.0 } else { let s = -before; 70.0 * s - 1.2 * s * s };
            let up = (-along).max(0.0) * steep.to_radians().tan();
            let p = Pose { lat: 42.0 + along * dir.cos() / 111_200.0, lon: 42.0 + along * dir.sin() / (111_320.0 * 42f64.to_radians().cos()), alt: 50.0 + up, heading: dir, ..Default::default() };
            k.samples.push((t, p));
            f.own.push(Own { t, key: "self".into(), values: vec![1.0] });
            f.own.push(Own { t, key: "agl".into(), values: vec![2.0 + up as f32] });
        }
        f.tracks.insert(1, k);
        f.events.push(Event { t: 100.5, name: "landing".into(), args: vec!["Me".into(), "5".into(), "Kutaisi".into()] });
        f
    }

    #[test]
    fn finds_and_judges_a_landing() {
        let f = approach(3.0);
        let l = trip(&f, &[&f.tracks[&1]]).landings;
        assert_eq!(l.len(), 1);
        let l = &l[0];
        assert!((l.t - 100.0).abs() < 1.0 && l.place == "Kutaisi" && (l.heading - 80.0).abs() < 0.5 && !l.carrier, "{} {} {}", l.t, l.place, l.heading);
        assert!((l.speed - 70.0).abs() < 1.0 && (l.sink - 3.67).abs() < 0.3 && l.path.iter().all(|p| p.2.abs() < 3.0), "{} {}", l.speed, l.sink);
        let steep = approach(5.5);
        let s = &trip(&steep, &[&steep.tracks[&1]]).landings[0];
        assert!(l.score > 85 && s.score < 60 && s.say.starts_with("Too high"), "{} {} {}", l.score, s.score, s.say);
    }

    #[test]
    fn learns_waypoints_and_autopilot_from_the_screens() {
        let mut f = approach(3.0);
        let screen = |t: f64, n: &str, s: &str| Event { t, name: "screen".into(), args: vec![n.into(), s.into()] };
        // The compass reads 6 degrees less than true north says; the point is due east, 10 miles.
        f.events = vec![screen(0.0, "1", "HUD_glass\tx"), screen(0.0, "3", "AC_heading\t74°\nAdvisoriesLine\tADV-A/P,"), screen(0.0, "4", "TRCData\t084°/ 10.0\nWYPT_Page_Number\t2\nHSELData\t120°"), screen(0.0, "6", "UFC_OptionCueing1\t:\nUFC_OptionDisplay1\tBALT"), screen(50.0, "3", "AdvisoriesLine\tADV-BIT,")];
        let s = trip(&f, &[&f.tracks[&1]]);
        let w = &s.seen[0].1;
        let d = metres(&f.tracks[&1].samples[0].1, &Pose { lat: w.lat, lon: w.lon, ..Default::default() });
        assert!(w.n == 2 && d[0].abs() < 200.0 && (d[1] - 18520.0).abs() < 200.0, "{w:?} {d:?}");
        assert_eq!((s.modes[0].1.auto.as_deref(), s.modes[0].1.heading, s.modes[0].1.master.as_str()), (Some("Hold altitude"), Some(120.0), "Navigation"));
        assert_eq!((s.modes[1].0, s.modes[1].1.auto.as_deref()), (50.0, Some("")));
    }

    #[test]
    fn modes_of_the_sample() {
        let f = crate::sample::flight();
        let s = trip(&f, &[&f.tracks[&1]]);
        assert_eq!((s.modes.len(), s.modes[0].1.auto.as_deref(), s.modes[0].1.sub.as_str()), (8, Some("Follow route"), "Route"));
        assert!(s.path.len() == 201 && s.path[100].2.is_some() && s.landings.is_empty());
    }
}
