//! The layers of the Map page: what each one can be set to, everything that is on them at one moment, and
//! where it is heading. What lies ahead is worked out here: DCS doesn't share it, so it is an estimate.
use crate::facts::{len, real, velocity};
use crate::fight::Study;
use crate::flight::{Flight, Info, Pose, Side, Track};
use crate::library::plain;
use crate::now::{metres, own_at};
use crate::settings::Opts;

/// Key and name, by group.
pub const GROUPS: [(&str, &[(&str, &str)]); 4] = [
    ("Aircraft", &[("me", "You"), ("friends", "Friends"), ("enemies", "Enemies"), ("support", "Tankers and radar planes"), ("helis", "Helicopters"), ("neutral", "Neutral aircraft")]),
    ("Weapons", &[("missiles", "Missiles"), ("bombs", "Bombs"), ("rockets", "Rockets"), ("shells", "Gun rounds"), ("flares", "Flares and chaff")]),
    ("Ground and sea", &[("sams", "Air defences"), ("vehicles", "Vehicles and troops"), ("ships", "Ships")]),
    ("Map", &[("coast", "Coasts"), ("border", "Borders"), ("river", "Rivers"), ("circles", "Distance circles"), ("route", "Waypoints")]),
];
/// What can be set, one for all of them.
pub const FIELDS: [&str; 15] = ["show", "color", "size", "name", "type", "height", "speed", "path", "ahead", "players", "who", "atme", "line", "range", "width"];

pub fn group(layer: &str) -> usize {
    GROUPS.iter().position(|g| g.1.iter().any(|l| l.0 == layer)).unwrap_or(0)
}

/// Whether a layer has such a setting.
pub fn has(layer: &str, field: &str) -> bool {
    let g = group(layer);
    match field {
        "show" => true,
        "color" => layer != "route",
        "width" => g == 3 && layer != "route",
        "size" => g < 3,
        "name" => g < 3 && !matches!(layer, "shells" | "flares"),
        "type" => g == 0,
        "height" | "speed" => g < 2 && !matches!(layer, "shells" | "flares"),
        "path" => g < 2,
        "ahead" => g < 2 && layer != "flares",
        "players" => matches!(layer, "friends" | "enemies" | "helis"),
        "who" => matches!(g, 1 | 2) || matches!(layer, "support" | "helis"),
        "atme" | "line" => layer == "missiles",
        "range" => layer == "sams",
        _ => false,
    }
}

/// How it starts.
pub fn start(layer: &str, field: &str) -> &'static str {
    match (field, layer) {
        ("show", "me" | "enemies" | "missiles" | "bombs") => "Both",
        ("show", "neutral" | "flares" | "vehicles") => "Off",
        ("show", _) => "Real",
        ("color", "me") => "#ffffff",
        ("color", "flares") => "#ffd84d",
        ("color", "coast") => "#5f7690",
        ("color", "border") => "#8a7f8c",
        ("color", "river") => "#2c4a68",
        ("color", "circles") => "#565d69",
        ("color", _) => "Side",
        ("size", _) => "100",
        ("width", _) => "1",
        ("name", "me" | "vehicles") => "0",
        ("name" | "line" | "range", _) => "1",
        ("path", "me" | "missiles") => "Whole",
        ("path", "enemies") => "Minute",
        ("path", _) => "None",
        ("ahead", "shells") => "3",
        ("ahead", "bombs") => "60",
        ("ahead", _) => "30",
        ("who", _) => "All",
        _ => "0",
    }
}

pub fn get<'a>(o: &'a Opts, layer: &str, field: &str) -> &'a str {
    match o.get(&format!("lay.{layer}.{field}")) { "" => start(layer, field), v => v }
}
pub fn on(o: &Opts, layer: &str, field: &str) -> bool {
    get(o, layer, field) == "1"
}
pub fn num(o: &Opts, layer: &str, field: &str) -> f32 {
    get(o, layer, field).parse().ok().filter(|v: &f32| v.is_finite()).unwrap_or_else(|| start(layer, field).parse().unwrap_or(0.0))
}
/// An empty value goes back to the start.
pub fn set(o: &mut Opts, layer: &str, field: &str, v: &str) {
    o.set(&format!("lay.{layer}.{field}"), if v == start(layer, field) { "" } else { v });
}

/// Ready looks: only what differs from the start.
pub const LOOKS: [&str; 6] = ["Normal", "Everything", "Dogfight", "Missiles only", "Air defences", "Predicted only"];
fn all(show: &str, groups: std::ops::Range<usize>) -> Vec<(&'static str, &'static str, String)> {
    GROUPS[groups].iter().flat_map(|g| g.1).map(|l| (l.0, "show", show.into())).collect()
}
fn ready(name: &str) -> Vec<(&'static str, &'static str, String)> {
    let s = |l, f, v: &str| (l, f, v.to_string());
    match name {
        "Everything" => all("Both", 0..3),
        "Dogfight" => [all("Off", 1..3), vec![s("friends", "show", "Both"), s("enemies", "height", "1"), s("enemies", "speed", "1"), s("me", "ahead", "10"), s("friends", "ahead", "10"), s("enemies", "ahead", "10"), s("me", "path", "Minute"), s("friends", "path", "Minute"), s("missiles", "show", "Both"), s("shells", "show", "Real"), s("flares", "show", "Real")]].concat(),
        "Missiles only" => [all("Off", 0..3), vec![s("me", "show", "Real"), s("me", "path", "None"), s("friends", "show", "Real"), s("friends", "name", "0"), s("enemies", "show", "Real"), s("enemies", "name", "0"), s("enemies", "path", "None"), s("missiles", "show", "Both")]].concat(),
        "Air defences" => [all("Off", 0..3), vec![s("me", "show", "Both"), s("sams", "show", "Real"), s("missiles", "show", "Both")]].concat(),
        "Predicted only" => [all("Off", 0..3), all("Predicted", 0..1), vec![s("missiles", "show", "Predicted"), s("bombs", "show", "Predicted"), s("rockets", "show", "Predicted"), s("shells", "show", "Predicted"), s("neutral", "show", "Off")]].concat(),
        _ => vec![],
    }
}

/// The looks the user kept: name and what is in them.
pub fn own_looks(o: &Opts) -> Vec<(String, String)> {
    o.get("looks.own").split('\t').filter_map(|l| l.split_once('|')).map(|(a, b)| (a.into(), b.into())).collect()
}
pub fn keep_look(o: &mut Opts, name: &str) {
    let name = name.replace(['\t', '|'], " ").trim().to_string();
    if name.is_empty() || LOOKS.contains(&name.as_str()) {
        return;
    }
    let now: Vec<String> = GROUPS.iter().flat_map(|g| g.1).flat_map(|l| FIELDS.map(|f| (l.0, f))).filter_map(|(l, f)| Some(get(o, l, f)).filter(|v| *v != start(l, f)).map(|v| format!("{l}.{f}={v}"))).collect();
    let mut list = own_looks(o);
    list.retain(|l| l.0 != name);
    list.push((name.clone(), now.join(";")));
    save_looks(o, &list);
    o.set("looks.now", name);
}
pub fn drop_look(o: &mut Opts, name: &str) {
    let mut list = own_looks(o);
    list.retain(|l| l.0 != name);
    save_looks(o, &list);
}
fn save_looks(o: &mut Opts, list: &[(String, String)]) {
    o.set("looks.own", list.iter().map(|(a, b)| format!("{a}|{b}")).collect::<Vec<_>>().join("\t"));
}
pub fn use_look(o: &mut Opts, name: &str) {
    let own = own_looks(o).into_iter().find(|l| l.0 == name);
    o.reset(&["lay."]);
    ready(name).into_iter().for_each(|(l, f, v)| set(o, l, f, &v));
    for p in own.iter().flat_map(|l| l.1.split(';')) {
        if let Some(((l, f), v)) = p.split_once('=').and_then(|(k, v)| Some((k.split_once('.')?, v))) {
            set(o, l, f, v);
        }
    }
    o.set("looks.now", name);
}

#[derive(Clone, Debug, Default)]
pub struct Thing {
    pub layer: &'static str,
    pub side: Side,
    pub name: String,
    pub plane: String,
    pub pose: Pose,
    /// Metres a second.
    pub speed: f64,
    pub path: Vec<(f64, f64)>,
    /// From here on, as it probably goes.
    pub ahead: Vec<(f64, f64)>,
    /// It comes down, or meets its target, at the end of that.
    pub hits: bool,
    /// What the missile flies at.
    pub to: Option<(f64, f64)>,
    /// How far an air defence reaches.
    pub reach: Option<f64>,
}

fn layer(i: &Info, own: Side) -> Option<&'static str> {
    Some(match i.kind {
        [1, 3, ..] => "flares",
        [1, 2, ..] => "helis",
        [1, ..] if i.side == Side::Neutral => "neutral",
        [1, ..] if crate::danger::big(&i.name) => "support",
        [1, ..] => if i.side == own { "friends" } else { "enemies" },
        [2, ..] => if crate::danger::reach(&i.name).is_some() { "sams" } else { "vehicles" },
        [3, ..] => "ships",
        [4, 4, ..] if real(&i.name) => "missiles",
        [4, 5, ..] => "bombs",
        [4, 6, ..] => "shells",
        [4, 7, ..] => "rockets",
        _ => return None,
    })
}

fn moved(p: &Pose, n: f64, e: f64) -> (f64, f64) {
    (p.lat + n / 111_200.0, p.lon + e / (111_320.0 * p.lat.to_radians().cos()))
}

/// Keeps its speed and its turn.
fn flies_on(p: &Pose, v: [f64; 3], turn: f64, seconds: f64) -> Vec<(f64, f64)> {
    let (speed, mut h, mut at) = (v[0].hypot(v[1]), v[1].atan2(v[0]), [0.0, 0.0]);
    let mut out = vec![(p.lat, p.lon)];
    for i in 0..seconds.ceil() as i32 {
        let dt = (seconds - i as f64).min(1.0);
        h += turn * dt / 2.0;
        at = [at[0] + speed * dt * h.cos(), at[1] + speed * dt * h.sin()];
        h += turn * dt / 2.0;
        out.push(moved(p, at[0], at[1]));
    }
    out
}

/// Falls without air until it is down at `ground`, or the time is over.
fn falls(p: &Pose, v: [f64; 3], ground: f64, seconds: f64) -> (Vec<(f64, f64)>, bool) {
    let down = (v[2] + (v[2] * v[2] + 2.0 * 9.81 * (p.alt - ground).max(0.0)).sqrt()) / 9.81;
    let t = down.min(seconds);
    (vec![(p.lat, p.lon), moved(p, v[0] * t, v[1] * t)], down <= seconds)
}

/// Straight to where the target will be if it doesn't turn.
fn meets(p: &Pose, speed: f64, to: &Pose, v: [f64; 3], seconds: f64) -> Option<Vec<(f64, f64)>> {
    let d = metres(p, to);
    let at = |t: f64| [d[0] + v[0] * t, d[1] + v[1] * t, d[2] + v[2] * t];
    let mut t = 0.0;
    for _ in 0..12 {
        t = len(at(t)) / speed.max(1.0);
    }
    let q = at(t);
    (t <= seconds).then(|| vec![(p.lat, p.lon), moved(p, q[0], q[1])])
}

fn flown(k: &Track, from: f64, t: f64) -> Vec<(f64, f64)> {
    let part = &k.samples[k.samples.partition_point(|s| s.0 < from)..k.samples.partition_point(|s| s.0 <= t)];
    let step = part.len() / 300 + 1;
    part.iter().step_by(step).map(|s| (s.1.lat, s.1.lon)).chain(k.at(t).map(|p| (p.lat, p.lon))).collect()
}

/// Everything the switches allow. `ground`: metres above the sea of the land around, for what falls.
pub fn things(f: &Flight, y: &Study, t: f64, o: &Opts, ground: f64) -> Vec<Thing> {
    let Some((me, own)) = own_at(f, t) else { return vec![] };
    let mut out: Vec<Thing> = Vec::new();
    // Read once: there are hundreds of objects and this runs for every picture.
    struct Set { show: String, path: String, who: String, players: bool, seconds: f64 }
    let sets: std::collections::HashMap<&str, Set> = GROUPS[..3].iter().flat_map(|g| g.1).map(|l| (l.0, Set { show: get(o, l.0, "show").into(), path: get(o, l.0, "path").into(), who: get(o, l.0, "who").into(), players: on(o, l.0, "players"), seconds: num(o, l.0, "ahead") as f64 })).collect();
    let at_me = on(o, "missiles", "atme");
    for (id, k) in &f.tracks {
        let i = &k.info;
        let Some(layer) = (if *id == me { Some("me") } else { layer(i, own.info.side) }) else { continue };
        let s = &sets[layer];
        if s.show == "Off" || s.players && !i.human || match s.who.as_str() { "Enemies" => i.side == own.info.side, "Friends" => i.side != own.info.side, _ => false } {
            continue;
        }
        let Some(pose) = k.at(t) else { continue };
        let v = velocity(k, t).unwrap_or_default();
        let speed = len(v);
        // Parked aircraft, and missiles still on their rail or lying around.
        if matches!(layer, "friends" | "enemies" | "support" | "neutral" | "missiles" | "bombs" | "rockets" | "shells") && speed < 20.0 {
            continue;
        }
        let shot = (layer == "missiles").then(|| y.shots.iter().find(|s| s.id == *id)).flatten();
        if layer == "missiles" && at_me && shot.and_then(|s| s.to) != Some(me) {
            continue;
        }
        let real = s.show != "Predicted";
        let to = shot.filter(|s| s.end > t).and_then(|s| f.tracks.get(&s.to?)).and_then(|k| Some((k.at(t)?, velocity(k, t).unwrap_or_default())));
        let (mut ahead, mut hits) = (vec![], false);
        if matches!(s.show.as_str(), "Predicted" | "Both") && speed > 20.0 && has(layer, "ahead") {
            match layer {
                "missiles" => match to.as_ref().and_then(|(p, v)| meets(&pose, speed, p, *v, s.seconds)) {
                    Some(w) => (ahead, hits) = (w, true),
                    None => ahead = flies_on(&pose, v, 0.0, s.seconds),
                },
                "bombs" | "rockets" | "shells" => (ahead, hits) = falls(&pose, v, ground, s.seconds),
                _ => {
                    // The turn of the last second, but no more than an aircraft can do.
                    let before = velocity(k, t - 1.0).unwrap_or(v);
                    let turn = crate::flight::wrap(v[1].atan2(v[0]) - before[1].atan2(before[0])).clamp(-0.5, 0.5);
                    ahead = flies_on(&pose, v, turn, s.seconds);
                }
            }
        }
        let path = if real { match s.path.as_str() { "Whole" => flown(k, f64::MIN, t), "Minute" => flown(k, t - 60.0, t), _ => vec![] } } else { vec![] };
        let site = crate::danger::reach(&i.name).filter(|_| layer == "sams");
        let plane = site.map_or_else(|| if i.is_weapon() { crate::facts::missile(&plain(&i.name)) } else { plain(&i.name) }, |s| s.0.into());
        // Launchers of one battery stand together: one ring and one name are enough.
        let alone = |x: &&Thing| x.layer == "sams" && x.plane == plane && { let d = metres(&x.pose, &pose); d[0].hypot(d[1]) < 4000.0 };
        if site.is_some() && out.iter().any(|x| alone(&x)) {
            continue;
        }
        let name = if i.is_aircraft() && !i.unit.is_empty() { i.unit.clone() } else { plane.clone() };
        out.push(Thing { layer, side: i.side, name, plane, pose, speed, path, ahead, hits, to: to.map(|p| (p.0.lat, p.0.lon)), reach: site.map(|s| s.1) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_lies_ahead() {
        let p = Pose { lat: 42.0, lon: 41.0, alt: 1000.0, ..Default::default() };
        let far = |w: &[(f64, f64)]| { let e = w[w.len() - 1]; metres(&p, &Pose { lat: e.0, lon: e.1, ..p }) };
        let d = far(&flies_on(&p, [200.0, 0.0, 0.0], 0.0, 30.0));
        assert!((d[0] - 6000.0).abs() < 1.0 && d[1].abs() < 1.0);
        // Half a circle at 200 m/s in 30 s ends two radii to the right.
        let d = far(&flies_on(&p, [200.0, 0.0, 0.0], std::f64::consts::PI / 30.0, 30.0));
        assert!(d[0].abs() < 30.0 && (d[1] - 2.0 * 6000.0 / std::f64::consts::PI).abs() < 30.0, "{d:?}");
        // From 1000 m a bomb needs 14.3 s without air.
        let (w, hit) = falls(&p, [100.0, 0.0, 0.0], 0.0, 60.0);
        assert!(hit && (far(&w)[0] - 1428.0).abs() < 2.0);
        assert!(!falls(&p, [100.0, 0.0, 0.0], 0.0, 5.0).1);
        // Head on at 800 and 200 m/s from 10 km: they meet after 10 s, 8 km out.
        let foe = Pose { lat: 42.0 + 10_000.0 / 111_200.0, ..p };
        assert!((far(&meets(&p, 800.0, &foe, [-200.0, 0.0, 0.0], 30.0).unwrap())[0] - 8000.0).abs() < 5.0);
        assert!(meets(&p, 800.0, &foe, [-200.0, 0.0, 0.0], 5.0).is_none());
    }

    #[test]
    fn looks_and_layers() {
        let f = crate::sample::flight();
        let y = crate::fight::study(&f, &crate::facts::story(&f));
        let shot = y.shots.iter().find(|s| s.to.is_some()).unwrap();
        let (mut o, t) = (Opts::default(), shot.t + 3.0);
        let count = |o: &Opts, l: &str| things(&f, &y, t, o, 0.0).iter().filter(|x| x.layer == l).count();
        assert!(count(&o, "me") == 1 && count(&o, "enemies") > 0 && count(&o, "missiles") > 0);
        use_look(&mut o, "Predicted only");
        let all = things(&f, &y, t, &o, 0.0);
        assert!(!all.is_empty() && all.iter().all(|x| x.path.is_empty() && x.ahead.len() > 1));
        set(&mut o, "enemies", "show", "Off");
        set(&mut o, "me", "color", "#112233");
        keep_look(&mut o, "My|look");
        use_look(&mut o, "Normal");
        assert!(count(&o, "enemies") > 0 && get(&o, "me", "color") == "#ffffff");
        use_look(&mut o, "My look");
        assert!(count(&o, "enemies") == 0 && get(&o, "me", "color") == "#112233" && get(&o, "missiles", "show") == "Predicted");
        keep_look(&mut o, "Normal"); // the ready ones stay as they are
        drop_look(&mut o, "My look");
        assert!(own_looks(&o).is_empty());
        for l in GROUPS.iter().flat_map(|g| g.1) {
            assert!(FIELDS.iter().filter(|f| has(l.0, f)).count() >= 1);
        }
    }
}
