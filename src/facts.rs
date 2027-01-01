//! Every number a dashboard can show, for one moment, and what happened so far in a flight.
use crate::flight::{Flight, Pose, Side, Track};
use crate::library::plain;
use crate::now::{code_of, contact, metres, own_at, seen, Kind, Now, CODES, NM};
use crate::screens::Screens;
use crate::trip::{trip, Trip};
use std::collections::{BTreeMap, BTreeSet};

const G: f64 = 9.80665;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Speed,
    Height,
    Climb,
    Energy,
    Far,
    Fuel,
    Turned,
    Deg,
    Deg1,
    Rate,
    Percent,
    Heat,
    Press,
    G,
    One,
    Mach,
    Sec,
    Time,
}
use Unit::*;

/// Key, name, group, unit, and the lowest and highest a bar or dial shows, in metres, seconds and pounds.
pub type Val = (&'static str, &'static str, &'static str, Unit, f64, f64);
pub const VALS: [Val; 51] = [
    ("ias", "Speed", "Flying", Speed, 0.0, 400.0), ("tas", "True speed", "Flying", Speed, 0.0, 500.0), ("mach", "Mach", "Flying", Mach, 0.0, 1.6), ("alt", "Altitude", "Flying", Height, 0.0, 12000.0), ("agl", "Height above ground", "Flying", Height, 0.0, 12000.0),
    ("climb", "Climb", "Flying", Climb, -150.0, 150.0), ("hdg", "Heading", "Flying", Turned, 0.0, 360.0), ("bank", "Bank", "Flying", Deg, -90.0, 90.0), ("pitch", "Pitch", "Flying", Deg, -60.0, 60.0), ("g", "G", "Flying", Unit::G, 0.0, 9.0), ("gmax", "Highest G", "Flying", Unit::G, 0.0, 9.0),
    ("aoa", "AoA", "Flying", Deg1, 0.0, 25.0), ("turn", "Turn rate", "Flying", Rate, 0.0, 25.0), ("radius", "Turn radius", "Flying", Height, 0.0, 4000.0), ("roll", "Roll rate", "Flying", Rate, 0.0, 120.0), ("energy", "Energy height", "Flying", Height, 0.0, 18000.0), ("ps", "Energy gained or lost", "Flying", Energy, -200.0, 200.0),
    ("fuel", "Fuel", "Engines and fuel", Fuel, 0.0, 10800.0), ("flow", "Fuel per minute", "Engines and fuel", Fuel, 0.0, 1200.0), ("bingo", "Fuel time left", "Engines and fuel", Time, 0.0, 3600.0), ("rpml", "Left engine", "Engines and fuel", Percent, 0.0, 105.0), ("rpmr", "Right engine", "Engines and fuel", Percent, 0.0, 105.0),
    ("tl", "Left engine heat", "Engines and fuel", Heat, 0.0, 950.0), ("tr", "Right engine heat", "Engines and fuel", Heat, 0.0, 950.0), ("hyl", "Left hydraulics", "Engines and fuel", Press, 0.0, 280.0), ("hyr", "Right hydraulics", "Engines and fuel", Press, 0.0, 280.0),
    ("msl", "Missiles left", "Weapons", One, 0.0, 10.0), ("n120", "AIM-120 left", "Weapons", One, 0.0, 8.0), ("n9", "AIM-9 left", "Weapons", One, 0.0, 4.0), ("gun", "Gun rounds", "Weapons", One, 0.0, 578.0), ("chaff", "Chaff", "Weapons", One, 0.0, 60.0), ("flare", "Flares", "Weapons", One, 0.0, 60.0),
    ("near", "Nearest enemy", "Fight", Far, 0.0, 60e3), ("close", "Closing speed", "Fight", Speed, -400.0, 700.0), ("asp", "Aspect", "Fight", Deg, 0.0, 180.0), ("dalt", "Enemy above or below", "Fight", Height, -4000.0, 4000.0), ("lockr", "Locked target range", "Fight", Far, 0.0, 60e3), ("radars", "Radars on you", "Fight", One, 0.0, 6.0),
    ("inc", "Missiles at you", "Fight", One, 0.0, 4.0), ("hit", "Missile arrives in", "Fight", Sec, 0.0, 60.0), ("left", "Enemies in the air", "Fight", One, 0.0, 8.0), ("kills", "Your kills", "Fight", One, 0.0, 4.0),
    ("wn", "Next waypoint", "Route", One, 0.0, 10.0), ("wb", "Waypoint bearing", "Route", Turned, 0.0, 360.0), ("wd", "Waypoint distance", "Route", Far, 0.0, 100e3), ("wt", "Waypoint time", "Route", Time, 0.0, 600.0), ("late", "Late or early", "Route", Sec, -120.0, 120.0), ("off", "Off the route", "Route", Far, 0.0, 20e3),
    ("ws", "Wind", "Route", Speed, 0.0, 50.0), ("tail", "Tailwind", "Route", Speed, -20.0, 20.0), ("clock", "Flight time", "Route", Time, 0.0, 3600.0),
];
pub fn val(key: &str) -> Option<&'static Val> {
    VALS.iter().find(|v| v.0 == key)
}

/// The number as text, and its unit.
pub fn show(key: &str, v: f64, metric: bool) -> (String, &'static str) {
    let (k, unit, step) = scale(val(key).map_or(One, |v| v.3), metric);
    if unit == "time" {
        let s = v.max(0.0) as u64;
        return (if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }, "");
    }
    let r = (v * k / step).round() * step + 0.0;
    (match step {
        s if s < 0.1 => format!("{r:.2}"),
        s if s < 1.0 => format!("{r:.1}"),
        _ if val(key).is_some_and(|v| v.3 == Turned) => format!("{:03}", r as i64 % 360),
        _ => thousands(r),
    }, unit)
}
/// How often it goes into one base unit, its name, and what it is rounded to.
pub fn scale(u: Unit, metric: bool) -> (f64, &'static str, f64) {
    match (u, metric) {
        (Speed, true) => (3.6, "km/h", 1.0), (Speed, _) => (1.943_844, "kt", 1.0),
        (Height, true) => (1.0, "m", 10.0), (Height, _) => (3.28084, "ft", 10.0),
        (Climb, true) => (1.0, "m/s", 1.0), (Climb, _) => (196.85, "ft/min", 100.0),
        (Energy, true) => (1.0, "m/s", 1.0), (Energy, _) => (3.28084, "ft/s", 1.0),
        (Far, true) => (0.001, "km", 0.1), (Far, _) => (1.0 / NM, "nm", 0.1),
        (Fuel, true) => (0.453_592, "kg", 10.0), (Fuel, _) => (1.0, "lb", 10.0),
        (Turned | Deg, _) => (1.0, "°", 1.0), (Deg1, _) => (1.0, "°", 0.1), (Rate, _) => (1.0, "°/s", 0.1),
        (Percent, _) => (1.0, "%", 1.0), (Heat, _) => (1.0, "°C", 1.0), (Press, _) => (1.0, "kg/cm²", 1.0), (Unit::G, _) => (1.0, "G", 0.1),
        (One, _) => (1.0, "", 1.0), (Mach, _) => (1.0, "", 0.01), (Sec, _) => (1.0, "s", 1.0), (Time, _) => (1.0, "time", 1.0),
    }
}
pub fn thousands(v: f64) -> String {
    let s = format!("{v:.0}");
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 && !out.ends_with('-') {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[derive(Clone, Debug)]
pub struct Kill {
    pub t: f64,
    pub by: String,
    pub who: String,
    /// Side of the shooter.
    pub side: Option<Side>,
    pub mine: bool,
    /// The player was shot down.
    pub me: bool,
    /// An aircraft, not something on the ground.
    pub air: bool,
}
#[derive(Clone, Debug)]
pub struct Shot {
    pub id: u64,
    pub t: f64,
    pub end: Option<f64>,
    pub name: String,
    pub by: String,
    /// Who fired it.
    pub from: Option<u64>,
    pub side: Side,
    pub mine: bool,
    pub hit: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Waypoint {
    pub n: i32,
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub speed: f64,
    pub eta: f64,
    pub action: String,
}

/// What takes too long to work out for every picture. Made once for a recording, now and then live.
#[derive(Clone, Debug, Default)]
pub struct Story {
    pub kills: Vec<Kill>,
    pub shots: Vec<Shot>,
    /// Each new highest G. Starts again with every aircraft.
    gmax: Vec<(f64, f64)>,
    routes: Vec<(f64, Vec<Waypoint>)>,
    pub trip: Trip,
    pub fuel: Vec<crate::fuel::Point>,
    /// Air defences whose place is known: code and side.
    pub sites: Vec<(&'static str, Side, Pose)>,
}

/// AIM_120C is AIM-120C, and P_33E is what everyone calls R-33E.
/// Servers also send launch rails, some without a name, as if they were missiles.
pub(crate) fn real(name: &str) -> bool {
    !name.is_empty() && !name.starts_with("APU-")
}
pub fn missile(s: &str) -> String {
    let s = s.replace('_', "-");
    s.strip_prefix("P-").map_or(s.clone(), |r| format!("R-{r}"))
}

pub fn story(f: &Flight) -> Story {
    let mut s = Story::default();
    let pilot = f.meta.get("pilot").map_or("", String::as_str);
    let (from, to) = f.span();
    let own = own_at(f, to).or_else(|| (0..20).rev().find_map(|i| own_at(f, from + (to - from) * i as f64 / 20.0))).map(|o| o.0);
    let mine = |id: u64| Some(id) == own || f.tracks.get(&id).is_some_and(|k| k.info.human && !pilot.is_empty() && k.info.unit == pilot);
    let named = |k: &Track| if k.info.unit.is_empty() { plain(&k.info.name) } else { k.info.unit.clone() };
    let hits = f.hits();
    for (id, k) in f.tracks.iter().filter(|(_, k)| k.info.kind[..2] == [4, 4] && real(&k.info.name)) {
        let Some((t, p)) = k.samples.first() else { continue };
        let far = |o: &Pose| metres(o, p).iter().map(|x| x * x).sum::<f64>().sqrt();
        let from = f.tracks.iter().filter(|(_, o)| o.info.kind[0] != 4 && !o.info.is_decoy()).filter_map(|(i, o)| Some((far(&o.at(*t)?), *i, o))).filter(|x| x.0 < 400.0).min_by(|a, b| a.0.total_cmp(&b.0));
        s.shots.push(Shot { id: *id, t: *t, end: k.gone, name: missile(&k.info.name), by: from.map_or(String::new(), |x| named(x.2)), from: from.map(|x| x.1), side: k.info.side, mine: from.is_some_and(|x| mine(x.1)), hit: hits.iter().any(|h| h.1 == *id) });
    }
    s.shots.sort_by(|a, b| a.t.total_cmp(&b.t));
    // Who carried a name; two sides can share one only by accident.
    let find = |unit: &str| f.tracks.values().find(|k| k.info.unit == unit && !k.info.is_weapon());
    let side = |s: Option<&String>| match s.map(String::as_str) { Some("1") => Some(Side::Red), Some("2") => Some(Side::Blue), _ => None };
    let weapons: BTreeSet<&str> = f.tracks.values().filter(|k| k.info.is_weapon()).map(|k| k.info.name.as_str()).collect();
    let planes: BTreeSet<&str> = f.tracks.values().filter(|k| k.info.is_aircraft()).map(|k| k.info.name.as_str()).collect();
    for e in f.events.iter().filter(|e| e.name == "kill" && e.args.len() > 4 && !weapons.contains(e.args[4].as_str())) {
        let name = |unit: &str, kind: &str| if unit.is_empty() { plain(kind) } else { unit.to_string() };
        let me = |unit: &str| !unit.is_empty() && (unit == pilot || own.and_then(|i| f.tracks.get(&i)).is_some_and(|k| k.info.unit == unit));
        s.kills.push(Kill { t: e.t, by: name(&e.args[0], &e.args[1]), who: name(&e.args[3], &e.args[4]), side: side(e.args.get(2)).or(find(&e.args[0]).map(|k| k.info.side)), mine: me(&e.args[0]), me: me(&e.args[3]), air: planes.contains(e.args[4].as_str()) });
        let by = |m: &&Shot| m.by == e.args[0] || e.args[0].is_empty() && m.from.and_then(|i| f.tracks.get(&i)).is_some_and(|k| k.info.name == e.args[1]);
        let w = e.args.get(6).map_or("", String::as_str);
        let named = s.shots.iter().filter(by).filter(|m| missile(w).starts_with(&m.name) && m.end.is_some_and(|g| (g - e.t).abs() < 2.0)).min_by(|a, b| (a.end.unwrap() - e.t).abs().total_cmp(&(b.end.unwrap() - e.t).abs()));
        // DCS often reports a kill seconds after the hit, when the pilot is out or the wreck is down, and then
        // without a weapon, or with a long name of its own ("3M9M Kub (SA-6 Gainful)" for SA3M9M): it was the killer's missile that went off beside the victim.
        let near = || s.shots.iter().filter(by).filter(|m| m.end.is_some_and(|g| (0.0..60.0).contains(&(e.t - g)))).filter_map(|m| {
            let end = f.tracks.get(&m.id)?.samples.last()?;
            let d = f.tracks.values().filter(|k| k.info.is_aircraft() && k.info.unit == e.args[3] && k.info.name == e.args[4]).filter_map(|k| Some(len(metres(&k.at(end.0)?, &end.1)))).min_by(f64::total_cmp)?;
            (d < 60.0).then_some((d, m))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
        if let Some(id) = named.or_else(near).map(|m| m.id) {
            s.shots.iter_mut().filter(|m| m.id == id).for_each(|m| m.hit = true);
        }
    }
    if s.kills.is_empty() {
        s.kills = hits.iter().filter_map(|h| Some((h, f.tracks.get(&h.0)?, f.tracks.get(&h.2)?))).map(|(h, a, b)| Kill { t: h.3, by: named(a), who: named(b), side: Some(a.info.side), mine: mine(h.0), me: mine(h.2), air: true }).collect();
    }
    s.kills.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut before = f64::MIN;
    for o in f.own.iter().filter(|o| o.key == "g" && o.values.len() > 1) {
        let g = o.values[1] as f64;
        if o.t > before + 10.0 || s.gmax.last().is_none_or(|m| g > m.1) {
            s.gmax.push((o.t, g));
        }
        before = o.t;
    }
    s.routes = f.events.iter().filter(|e| e.name == "route").map(|e| (e.t, e.args.iter().filter_map(|a| {
        let v: Vec<&str> = a.split(' ').collect();
        let n = |i: usize| v.get(i)?.parse::<f64>().ok();
        Some(Waypoint { n: n(0)? as i32, lat: n(1)?, lon: n(2)?, alt: n(3).unwrap_or(0.0), speed: n(4).unwrap_or(0.0), eta: n(5).unwrap_or(0.0), action: v.get(6).unwrap_or(&"").to_string() })
    }).collect())).collect();
    s.routes.dedup_by(|a, b| a.1 == b.1);
    s.trip = trip(f, &f.tracks.iter().filter(|(i, k)| k.info.is_aircraft() && mine(**i)).map(|x| x.1).collect::<Vec<_>>());
    s.fuel = crate::fuel::history(f);
    s.sites = f.tracks.values().filter(|k| !k.info.is_aircraft() && !k.info.is_weapon() && !k.info.is_decoy()).filter_map(|k| Some((defence(&k.info.name)?, k.info.side, k.samples.last()?.1))).collect();
    s
}
/// The radar code of an air defence, from its DCS name. None for everything else.
fn defence(name: &str) -> Option<&'static str> {
    let code = code_of(name);
    // Two letters of any other name can look like a code, so the name has to say more.
    (code.len() < 3 && !name.to_uppercase().starts_with(&code)).then(|| CODES.iter().find(|c| c.0 == code && c.2 == 'g').map(|c| c.0)).flatten()
}

impl Story {
    /// The plan that was in the aircraft at a time. Empty when it doesn't share one.
    pub fn route(&self, t: f64) -> &[Waypoint] {
        self.routes.iter().rev().find(|r| r.0 <= t).map_or(&[], |r| &r.1)
    }
}

/// The newest reading before a time, unless it is old.
pub(crate) fn reading(f: &Flight, key: &str, i: usize, t: f64) -> Option<f64> {
    let end = f.own.partition_point(|o| o.t <= t);
    f.own[..end].iter().rev().take_while(|o| o.t > t - 3.0).find(|o| o.key == key)?.values.get(i).filter(|v| v.is_finite()).map(|v| *v as f64)
}
/// Metres a second: north, east, up.
pub fn velocity(k: &Track, t: f64) -> Option<[f64; 3]> {
    const D: f64 = 0.6;
    Some(metres(&k.at(t - D)?, &k.at(t)?).map(|v| v / D))
}
pub(crate) fn len(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
pub(crate) fn angle(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(a, b)| a * b).sum();
    (dot / (len(a) * len(b)).max(1e-9)).clamp(-1.0, 1.0).acos().to_degrees()
}
/// Degrees north to south and back, for a heading in radians.
fn compass(a: f64) -> f64 {
    a.to_degrees().rem_euclid(360.0)
}

/// Which one, how far, seconds until it is here, and where from, clockwise from the nose.
pub type Coming = (u64, f64, f64, f64);

/// Missiles of the other side that fly at the player: every one that will come close.
/// DCS doesn't say what a missile aims at, so this is an estimate: whoever is most in front of it.
pub fn coming(f: &Flight, me: u64, t: f64) -> Vec<Coming> {
    let Some(own) = f.tracks.get(&me) else { return vec![] };
    let mut out = Vec::new();
    for (id, k) in f.tracks.iter().filter(|(_, k)| k.info.kind[..2] == [4, 4] && real(&k.info.name) && k.info.side != own.info.side) {
        let (Some(p), Some(v)) = (k.at(t), velocity(k, t)) else { continue };
        // How far it looks past an aircraft that keeps flying straight on.
        let miss = |o: &Track| {
            let d = metres(&p, &o.at(t)?);
            let w = velocity(o, t)?;
            let rel = [0, 1, 2].map(|i| v[i] - w[i]);
            let closing = (0..3).map(|i| rel[i] * d[i]).sum::<f64>() / len(d).max(1.0);
            (closing > 50.0 && len(d) < 80e3).then(|| (angle(rel, d), len(d), len(d) / closing))
        };
        let Some((off, far, eta)) = miss(own) else { continue };
        let better = || f.tracks.iter().any(|(i, o)| *i != me && o.info.is_aircraft() && o.info.side == own.info.side && miss(o).is_some_and(|m| m.0 < off));
        if off < 25.0 && (off < 4.0 || !better()) {
            out.push((*id, far, eta, own.at(t).map_or(0.0, |m| seen(&m, &p).0)));
        }
    }
    out.sort_by(|a, b| a.2.total_cmp(&b.2));
    out
}

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub t: f64,
    v: BTreeMap<&'static str, f64>,
    /// Worked out from positions, because DCS didn't give it.
    guess: BTreeSet<&'static str>,
    pub coming: Vec<Coming>,
    /// Name of the nearest enemy.
    pub enemy: String,
    /// Where it is, clockwise from the nose.
    pub near_at: Option<f64>,
    /// Metres right of the line to the next waypoint, or left when negative.
    pub right: Option<f64>,
    /// Every other aircraft in the air: name, side, place.
    pub others: Vec<(String, Side, Pose)>,
    /// The waypoint the aircraft steers to, when its place is known.
    pub next: Option<Waypoint>,
    /// Roll, pitch, speed, climb and altitude the aircraft asks for.
    pub want: Option<[f64; 5]>,
    /// Metres a second the wind blows to: north, east.
    pub wind: Option<[f64; 2]>,
}
impl Facts {
    pub fn get(&self, key: &str) -> Option<f64> {
        self.v.get(key).copied()
    }
    pub fn guessed(&self, key: &str) -> bool {
        self.guess.contains(key)
    }
}

pub fn facts(f: &Flight, s: &Story, n: &Now, screens: &Screens) -> Facts {
    let t = n.t;
    let mut out = Facts { t, ..Default::default() };
    let (Some(m), Some((id, me))) = (n.me, own_at(f, t)) else { return out };
    let mut put = |key: &'static str, v: Option<f64>| {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            out.v.insert(key, v);
        }
    };
    let read = |key: &str, i: usize| reading(f, key, i, t);
    let vel = velocity(me, t);
    // The air gets thinner and colder with height: standard atmosphere.
    let (cold, thin) = (288.15 - 0.0065 * m.alt.min(11000.0), (1.0 - m.alt.min(11000.0) * 2.25577e-5).max(0.1).powf(4.2559));
    let given = |key: &str, i: usize| read(key, i);
    let tas = given("speed", 1).or(vel.map(len));
    let g = given("g", 1).or_else(|| {
        let (a, b) = (velocity(me, t - 0.6)?, vel?);
        Some(len([(b[0] - a[0]) / 0.6, (b[1] - a[1]) / 0.6, (b[2] - a[2]) / 0.6 + G]) / G)
    });
    put("tas", tas);
    put("ias", given("speed", 0).or(tas.map(|v| v * thin.sqrt())));
    put("mach", given("speed", 2).or(tas.map(|v| v / (20.0468 * cold.sqrt()))));
    put("climb", given("speed", 3).or(vel.map(|v| v[2])));
    put("g", g);
    put("gmax", s.gmax.iter().rev().find(|x| x.0 <= t).map(|x| x.1.max(g.unwrap_or(0.0))));
    put("alt", Some(m.alt));
    put("agl", read("agl", 0));
    put("aoa", read("aoa", 0));
    (put("hdg", Some(compass(m.heading))), put("bank", Some(m.bank.to_degrees())), put("pitch", Some(m.pitch.to_degrees())));
    let turn = vel.zip(velocity(me, t - 0.6)).filter(|v| len(v.0) > 30.0).map(|(a, b)| angle(a, b) / 0.6);
    put("turn", turn);
    put("radius", tas.zip(turn).filter(|x| x.1 > 1.0).map(|(v, w)| v / w.to_radians()));
    put("roll", me.at(t - 0.4).map(|b| crate::flight::wrap(m.bank - b.bank).abs().to_degrees() / 0.4));
    let energy = |v: f64, h: f64| h + v * v / (2.0 * G);
    let high = tas.map(|v| energy(v, m.alt));
    put("energy", high);
    let then = reading(f, "speed", 1, t - 1.0).or_else(|| velocity(me, t - 1.0).map(len)).zip(me.at(t - 1.0)).map(|(v, p)| energy(v, p.alt));
    put("ps", high.zip(then).map(|(a, b)| a - b));

    // DCS says kilograms a second.
    let flow = read("engine", 4).map(|l| (l + read("engine", 5).unwrap_or(0.0)) * 2.20462);
    (put("fuel", n.fuel), put("flow", flow.map(|v| v * 60.0)));
    // The throttle moves all the time, so how long it lasts goes by the last 30 seconds.
    let lately = &s.fuel[s.fuel.partition_point(|p| p.t < t - 30.0)..s.fuel.partition_point(|p| p.t <= t)];
    let burn = if lately.is_empty() { flow } else { Some(lately.iter().map(|p| p.flow).sum::<f64>() / lately.len() as f64) };
    (put("burn", burn.map(|v| v * 60.0)), put("used", lately.last().map(|p| p.used)));
    put("bingo", n.fuel.zip(burn).filter(|x| x.1 > 0.01).map(|(a, b)| a / b));
    (put("flowl", read("engine", 4).map(|v| v * 60.0 * 2.20462)), put("flowr", read("engine", 5).filter(|_| !crate::now::one_engine(&n.plane)).map(|v| v * 60.0 * 2.20462)));
    put("ground", vel.map(|v| v[0].hypot(v[1])));
    // Where the wheels last stood on the ground.
    let path = &s.trip.path[..s.trip.path.partition_point(|p| p.0 <= t)];
    put("home", path.iter().rev().find(|p| p.2.is_some_and(|g| p.1.alt - g < 5.0)).map(|p| { let d = metres(&m, &p.1); d[0].hypot(d[1]) }));
    for (key, i) in [("rpml", 0), ("rpmr", 1), ("tl", 2), ("tr", 3), ("hyl", 8), ("hyr", 9)].into_iter().filter(|x| !matches!(x.1, 1 | 3) || !crate::now::one_engine(&n.plane)) {
        put(key, read("engine", i));
    }
    if !n.stations.is_empty() {
        let count = |p: &dyn Fn(&str) -> bool| Some(n.stations.iter().filter(|x| p(&x.0)).map(|x| x.1).sum::<u32>() as f64);
        put("msl", count(&|x| ["AIM", "R-", "Missile"].iter().any(|b| x.starts_with(b))));
        (put("n120", count(&|x| x.starts_with("AIM-120"))), put("n9", count(&|x| x.starts_with("AIM-9"))));
    }
    (put("gun", n.gun.map(f64::from)), put("chaff", n.chaff.map(f64::from)), put("flare", n.flares.map(f64::from)));

    let enemy = match me.info.side { Side::Red => Side::Blue, _ => Side::Red };
    let foes: Vec<_> = f.tracks.values().filter(|k| k.info.is_aircraft() && k.info.side == enemy && velocity(k, t).is_some_and(|v| len(v) > 40.0)).filter_map(|k| Some((k, contact(me, t, k)?))).collect();
    put("left", Some(foes.len() as f64));
    out.others = f.tracks.iter().filter(|(i, k)| **i != id && k.info.is_aircraft()).filter_map(|(_, k)| Some((k, k.at(t)?, velocity(k, t).filter(|v| len(*v) > 20.0)?))).map(|(k, p, _)| (if k.info.unit.is_empty() { plain(&k.info.name) } else { k.info.unit.clone() }, k.info.side, p)).collect();
    let (mut name, mut near_at) = (String::new(), None);
    if let Some((k, c)) = foes.iter().min_by(|a, b| a.1.range.total_cmp(&b.1.range)) {
        name = if k.info.unit.is_empty() { plain(&k.info.name) } else { k.info.unit.clone() };
        near_at = Some(c.az);
        (put("near", Some(c.range)), put("close", c.closure), put("asp", c.aspect.map(f64::to_degrees)), put("dalt", c.alt.map(|a| a - m.alt)));
    }
    put("lockr", n.locked().map(|c| c.range));
    put("radars", n.rwr_on.then(|| n.threats.iter().filter(|x| !x.friend).count() as f64));
    let coming = coming(f, id, t);
    let warned = n.threats.iter().filter(|x| x.kind == Kind::Launch && !x.friend).count();
    put("inc", Some(coming.len().max(warned) as f64));
    put("hit", coming.first().map(|c| c.2));
    put("kills", Some(s.kills.iter().filter(|k| k.mine && k.t <= t).count() as f64));

    // Route: a list from Flaming Cliffs aircraft, or what the F/A-18C writes on its map page.
    let wind = [0, 2].map(|i| read("wind", i).unwrap_or(0.0));
    if read("wind", 0).is_some() {
        put("ws", Some(wind[0].hypot(wind[1])));
        put("tail", vel.map(|v| (wind[0] * v[0] + wind[1] * v[1]) / v[0].hypot(v[1]).max(1.0)));
    }
    let gone = vel.map_or(0.0, |v| v[0].hypot(v[1]));
    let route = s.route(t);
    let next = f.events.iter().rev().filter(|e| e.t <= t && e.name == "next_waypoint").find_map(|e| e.args.first()?.parse::<i32>().ok());
    let (mut right, mut heading_for) = (None, None);
    if let Some(i) = next.and_then(|n| route.iter().position(|w| w.n == n)) {
        let w = &route[i];
        heading_for = Some(w.clone());
        let to = metres(&m, &Pose { lat: w.lat, lon: w.lon, ..Default::default() });
        let far = to[0].hypot(to[1]);
        (put("wn", Some(w.n as f64)), put("wb", Some(compass(to[1].atan2(to[0])))), put("wd", Some(far)), put("wt", (gone > 20.0).then(|| far / gone)));
        put("late", (gone > 20.0 && w.eta > 0.0).then(|| t + far / gone - w.eta));
        if let Some(q) = i.checked_sub(1).map(|i| &route[i]) {
            let from = Pose { lat: q.lat, lon: q.lon, ..Default::default() };
            let (leg, at) = (metres(&from, &Pose { lat: w.lat, lon: w.lon, ..Default::default() }), metres(&from, &m));
            right = Some((leg[0] * at[1] - leg[1] * at[0]) / leg[0].hypot(leg[1]).max(1.0));
            put("off", right.map(f64::abs));
        }
    } else if let Some((n, bearing, far, time)) = shown_waypoint(screens) {
        (put("wn", n), put("wb", Some(bearing)), put("wd", Some(far)), put("wt", time));
        heading_for = n.and_then(|n| s.trip.seen.iter().find(|w| w.1.n == n as i32)).map(|w| w.1.clone());
    }
    put("clock", me.samples.first().map(|s| t - s.0));
    if read("speed", 1).is_none() {
        out.guess.extend(["tas", "ias", "mach", "climb", "energy", "ps"]);
    }
    if read("g", 1).is_none() {
        out.guess.insert("g");
    }
    out.guess.insert("hit");
    out.guess.insert("inc");
    (out.coming, out.enemy, out.right, out.next) = (coming, name, right, heading_for);
    out.near_at = near_at;
    out.wind = read("wind", 0).map(|_| wind);
    let want = [0, 1, 2, 3, 4].map(|i| read("target", i));
    out.want = want.iter().any(Option::is_some).then(|| want.map(|v| v.unwrap_or(f64::NAN)));
    out
}

/// Number, bearing as the compass says, metres and seconds of the waypoint on the F/A-18C map page.
pub fn shown_waypoint(s: &Screens) -> Option<(Option<f64>, f64, f64, Option<f64>)> {
    let page = ["2", "3", "4"].iter().filter_map(|p| s.page(p)).find(|p| p.contains_key("TRCData"))?;
    let (b, r) = page["TRCData"].split_once(['°', '/'])?;
    let clock = |s: &String| { let v: Vec<f64> = s.split(':').filter_map(|p| p.parse().ok()).collect(); (v.len() == 3).then(|| v[0] * 3600.0 + v[1] * 60.0 + v[2]) };
    Some((page.get("WYPT_Page_Number").and_then(|n| n.parse().ok()), b.trim().parse().ok()?, r.trim_matches(['/', ' ']).parse::<f64>().ok()? * NM, page.get("TRCTime").and_then(clock)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::now::now;

    #[test]
    fn numbers_of_the_sample() {
        let f = crate::sample::flight();
        let s = story(&f);
        let mut screens = Screens::default();
        let mut at = |t: f64| { let n = now(&f, &mut screens, t); facts(&f, &s, &n, &screens) };
        let a = at(52.0);
        // 270 m/s at first, then faster; one missile fired at the player and one kill later on.
        assert!((a.get("tas").unwrap() - 285.0).abs() < 15.0 && a.get("alt").unwrap() > 6000.0, "{a:?}");
        assert_eq!((a.get("inc"), a.get("kills"), a.get("left")), (Some(1.0), Some(0.0), Some(2.0)));
        assert!((2.0..60.0).contains(&a.get("hit").unwrap()) && a.coming.len() == 1, "{a:?}");
        let b = at(199.0);
        assert_eq!((b.get("kills"), b.get("left"), b.get("inc")), (Some(1.0), Some(0.0), Some(0.0)));
        assert!(b.get("gmax").unwrap() >= a.get("gmax").unwrap());
        assert_eq!((s.shots.len(), s.shots.iter().filter(|x| x.mine).count(), s.shots.iter().filter(|x| x.hit).count()), (5, 2, 2));
        // Every number has something to show in the sample.
        let empty: Vec<_> = VALS.iter().filter(|v| at(60.0).get(v.0).is_none()).map(|v| v.0).collect();
        assert!(empty.iter().all(|k| ["hit", "radius"].contains(k)), "{empty:?}");
    }

    #[test]
    fn a_kill_by_a_nameless_pilot_belongs_to_its_missile() {
        // Aircraft flown by the computer have no name in the kill message. One missile that missed is said to have hit.
        let mut f = crate::sample::flight();
        let m = story(&f).shots.iter().find(|m| !m.hit && !m.mine && m.end.is_some() && m.from.is_some()).unwrap().clone();
        let k = &f.tracks[&m.from.unwrap()].info;
        let args = ["", k.name.as_str(), "1", "Dagger 1-1", "FA-18C_hornet", "2", f.tracks[&m.id].info.name.as_str()].map(String::from).to_vec();
        f.events.push(crate::flight::Event { t: m.end.unwrap() + 0.1, name: "kill".into(), args });
        assert!(story(&f).shots.iter().any(|s| s.id == m.id && s.hit));
    }

    #[test]
    fn a_late_kill_without_a_known_weapon_belongs_to_the_missile_beside_the_victim() {
        let mut f = crate::sample::flight();
        let m = story(&f).shots.iter().find(|m| !m.hit && !m.mine && m.end.is_some() && m.from.is_some()).unwrap().clone();
        let (me, end) = (f.tracks[&1].clone(), m.end.unwrap());
        let args = ["", f.tracks[&m.from.unwrap()].info.name.as_str(), "1", me.info.unit.as_str(), me.info.name.as_str(), "2", "3M9M Kub (SA-6 Gainful)"].map(String::from).to_vec();
        f.events.push(crate::flight::Event { t: end + 5.0, name: "kill".into(), args });
        let hit = |f: &Flight| story(f).shots.iter().any(|s| s.id == m.id && s.hit);
        for (north, want) in [(20.0, true), (500.0, false)] {
            let last = f.tracks[&m.id].samples.last().unwrap().0;
            let mut p = me.at(last).unwrap();
            p.lat += north / 111_320.0;
            f.tracks.get_mut(&m.id).unwrap().samples.last_mut().unwrap().1 = p;
            assert_eq!(hit(&f), want, "{north} m away");
        }
    }

    #[test]
    fn numbers_as_text() {
        assert_eq!(show("alt", 1000.0, false), ("3,280".into(), "ft"));
        assert_eq!(show("dalt", -435.9, false), ("-1,430".into(), "ft"));
        assert_eq!(show("hdg", 359.8, false), ("000".into(), "°"));
        assert_eq!(show("g", -0.01, false).0, "0.0");
        assert_eq!(show("wt", 3725.0, true).0, "1:02:05");
        assert_eq!(thousands(-100.0), "-100");
    }
}
