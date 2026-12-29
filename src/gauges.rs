//! The pieces of a dashboard: numbers, instruments and lists.
use crate::kit::*;
use crate::trips;
use crate::scopes::{self, code_name, Look, Pic, GRID, METAL};
use eframe::egui::{Align2, Color32};
use sortiescope::facts::{scale, show, val, Facts, Story, Unit};
use sortiescope::flight::Side;
use sortiescope::now::{Kind, Now};
use sortiescope::settings::Opts;
use std::f32::consts::PI;

/// Everything a piece can draw from.
pub struct Scene<'a> {
    pub now: &'a Now,
    pub facts: &'a Facts,
    pub story: &'a Story,
    /// The last 60 seconds, one a second, the oldest first. None: not known (yet).
    pub past: &'a std::collections::BTreeMap<i64, Facts>,
    pub opts: &'a Opts,
    /// Where the clock of the flight starts.
    pub start: f64,
    /// And where it ends, or the newest moment.
    pub end: f64,
    /// The newest callout, when it was just now.
    pub said: Option<&'a crate::calls::Call>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub kind: String,
    /// Columns and rows: left, top, width, height.
    pub at: [i32; 4],
    pub title: bool,
    pub color: String,
    pub look: String,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub text: String,
}

/// Key, name, group and first size. The numbers in `facts::VALS` come after these.
pub const PIECES: [(&str, &str, &str, i32, i32); 26] = [
    ("rwr", "Radar warning", "Screens", 7, 8), ("radar", "Radar", "Screens", 8, 8), ("stores", "Weapons picture", "Screens", 5, 6), ("sys", "Aircraft", "Screens", 5, 6), ("map", "Around you", "Screens", 7, 8), ("route", "Route map", "Screens", 8, 7), ("prof", "Height along the route", "Screens", 12, 3), ("auto", "Autopilot", "Screens", 9, 7), ("modes", "Modes over the flight", "Screens", 12, 3),
    ("L", "DCS left screen", "Screens", 6, 7), ("R", "DCS right screen", "Screens", 6, 7), ("M", "DCS middle screen", "Screens", 6, 7),
    ("horizon", "Horizon", "Instruments", 5, 6), ("compass", "Compass", "Instruments", 5, 6), ("course", "Compass with route", "Instruments", 5, 6), ("tapes", "Speed tape", "Instruments", 3, 7), ("tapea", "Altitude tape", "Instruments", 3, 7), ("doghouse", "Turn rate and speed", "Instruments", 6, 6),
    ("threats", "Radars on you, list", "Lists", 6, 5), ("found", "Radar contacts, list", "Lists", 6, 4), ("shots", "Missiles, list", "Lists", 7, 5), ("feed", "Events", "Lists", 6, 5), ("lights", "Warning lights", "Lists", 6, 5), ("score", "Team score", "Lists", 6, 3), ("said", "Last callout", "Lists", 6, 2), ("note", "Note", "Lists", 6, 2),
];
pub const TINTS: [(&str, Color32); 5] = [("Lime", LIME), ("White", INK), ("Blue", BLUE), ("Green", hex(0x4be38a)), ("Red", RED)];

pub fn name(kind: &str) -> &'static str {
    PIECES.iter().find(|p| p.0 == kind).map(|p| p.1).or_else(|| val(kind.strip_prefix("v.")?).map(|v| v.1)).unwrap_or("")
}

/// Short words next to the title.
pub fn say(p: &Piece, s: &Scene, l: &Look) -> scopes::Say {
    let (n, o) = (s.now, s.opts);
    match p.kind.as_str() {
        "rwr" => scopes::rwr_say(n, o, l),
        "radar" => scopes::radar_say(n, l),
        "stores" => scopes::stores_say(n),
        "sys" => scopes::sys_say(n, o, l),
        "v.near" | "v.close" | "v.asp" | "v.dalt" => (s.facts.enemy.clone(), DIM),
        k if k.strip_prefix("v.").is_some_and(|k| s.facts.guessed(k) && s.facts.get(k).is_some()) => ("Estimate".into(), DIM),
        _ => (String::new(), DIM),
    }
}

/// The biggest size up to `most` at which it still fits.
fn fit(g: &Pic, s: &str, most: f32, width: f32) -> f32 {
    let w = g.width(s, most, true);
    if w > width { most * width / w } else { most }
}

/// A number with its unit behind it. `x` is its left end, or its middle.
fn number(g: &Pic, (x, y): (f32, f32), middle: bool, width: f32, size: f32, (text, unit): (&str, &str), ink: Color32) {
    let tight = unit == "°" || unit == "%";
    let text = if tight { format!("{text}{unit}") } else { text.to_string() };
    let small = (size * 0.42).max(11.0);
    let mut uw = if tight || unit.is_empty() { 0.0 } else { g.width(unit, small, false) + size * 0.12 };
    if uw > width * 0.42 {
        uw = 0.0;
    }
    let z = fit(g, &text, size, width - uw);
    let tw = g.width(&text, z, true);
    let x = if middle { x - (tw + uw) / 2.0 } else { x };
    g.text((x, y), Align2::LEFT_CENTER, &text, z, true, ink);
    if uw > 0.0 {
        g.text((x + tw + size * 0.12, y + z * 0.36), Align2::LEFT_BOTTOM, unit, small, false, DIM);
    }
}

fn value(g: &Pic, p: &Piece, key: &str, s: &Scene, c: Color32, metric: bool) {
    let Some(&(_, _, _, unit, lo, hi)) = val(key) else { return };
    let (k, _, _) = scale(unit, metric);
    let v = s.facts.get(key);
    // The limits are typed in the unit on the screen.
    let warn = v.is_some_and(|v| p.low.is_some_and(|l| v * k < l) || p.high.is_some_and(|h| v * k > h));
    let c = if warn { YELLOW } else { c };
    let ink = if v.is_none() { hex(0x7a828f) } else if warn { YELLOW } else { INK };
    let text = v.map_or(("None".into(), ""), |v| show(key, v, metric));
    let text = (text.0.as_str(), text.1);
    let part = |v: f64| ((v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
    let zero = if lo < 0.0 { part(0.0) } else { 0.0 };
    let (w, h) = (g.w, g.h);
    match p.look.as_str() {
        "Bar" => {
            let tall = (h * 0.14).max(5.0);
            number(g, (0.0, (h - tall) * 0.46), false, w, (h * 0.55).min(60.0), text, ink);
            g.fill(0.0, h - tall - 1.0, w, tall, 0, METAL);
            if let Some(v) = v {
                let (a, b) = (zero.min(part(v)) * w, zero.max(part(v)) * w);
                g.fill(a, h - tall - 1.0, (b - a).max(2.0), tall, 0, c);
            }
        }
        "Dial" => {
            let r = (w / 2.0 - 6.0).min((h - 9.0) / 1.84);
            let at = (w / 2.0, r + 5.0);
            // From lower left over the top to lower right; 0 is up.
            let turn = |k: f32| (-0.7 + k * 1.4) * PI;
            let line = (r * 0.13).clamp(4.0, 13.0);
            g.arc(at, r - line / 2.0, turn(0.0), turn(1.0), line, METAL);
            if let Some(v) = v {
                let (a, b) = (turn(zero.min(part(v))), turn(zero.max(part(v))));
                g.arc(at, r - line / 2.0, a, b.max(a + 0.012), line, c);
            }
            number(g, at, true, r * 1.35, r * 0.5, text, ink);
            if r > 48.0 {
                for (x, v) in [(-0.6, lo), (0.6, hi)] {
                    let t = if unit == Unit::Time { show(key, v, metric).0 } else { sortiescope::facts::thousands(round2(v * k)) };
                    g.text((at.0 + x * r, at.1 + r * 0.82), Align2::CENTER_CENTER, &t, 11.5, false, DIM);
                }
            }
        }
        "Graph" => {
            let last = s.facts.t.floor() as i64;
            let mut pts: Vec<Option<(f64, f64)>> = (last - 60..=last).map(|q| Some((q as f64, s.past.get(&q)?.get(key)?))).collect();
            pts.push(v.map(|v| (s.facts.t, v)));
            let ok = || pts.iter().flatten().map(|p| p.1);
            let (a, b) = (ok().fold(f64::MAX, f64::min), ok().fold(f64::MIN, f64::max));
            let size = (h * 0.26).clamp(14.0, 30.0);
            let (y0, y1) = (size + 8.0, h - 16.0);
            for q in [0.0, 0.5, 1.0] {
                let y = y0 + q * (y1 - y0);
                g.line(&[(0.0, y), (w, y)], 1.0, LINE);
            }
            if a <= b {
                // A steady number stays a flat line instead of blown up noise.
                let least = scale(unit, metric).2 * 4.0 / k;
                let (mid, half) = ((a + b) / 2.0, ((b - a) * 0.58).max(least));
                let at = |p: (f64, f64)| ((1.0 - (s.facts.t - p.0) / 60.0).clamp(0.0, 1.0) as f32 * w, y1 - ((p.1 - mid + half) / (2.0 * half)) as f32 * (y1 - y0));
                for part in pts.split(|p| p.is_none()) {
                    let line: Vec<_> = part.iter().flatten().filter(|p| p.0 >= s.facts.t - 60.0).map(|p| at(*p)).collect();
                    if line.len() > 1 {
                        g.line(&line, 2.2, c);
                    }
                }
            }
            number(g, (0.0, size * 0.55), false, w * 0.6, size, text, ink);
            g.text((0.0, h), Align2::LEFT_BOTTOM, "60 s ago", 11.5, false, DIM);
            g.text((w, h), Align2::RIGHT_BOTTOM, "now", 11.5, false, DIM);
        }
        _ => number(g, (0.0, h / 2.0), false, w, (h * 0.86).min(120.0), text, ink),
    }
}
/// Two digits that matter: a nice end for a scale.
fn round2(v: f64) -> f64 {
    if v == 0.0 { return 0.0 }
    let k = 10f64.powf(v.abs().log10().floor() - 1.0);
    (v / k).round() * k
}

fn horizon(g: &Pic, s: &Scene, c: Color32) {
    let (Some(bank), Some(pitch)) = (s.facts.get("bank"), s.facts.get("pitch")) else { return g.note("You are not in an aircraft.") };
    let (w, h) = (g.w, g.h);
    let (r, at, px) = (w.min(h) / 2.0, (w / 2.0, h / 2.0), h / 60.0);
    let (sin, cos) = (-(bank as f32).to_radians()).sin_cos();
    let turn = |(x, y): (f32, f32)| (at.0 + x * cos - y * sin, at.1 + x * sin + y * cos);
    let y = pitch as f32 * px;
    let far = (w + h) * 2.0;
    g.shape(&[(-far, y - far * 3.0), (far, y - far * 3.0), (far, y), (-far, y)].map(turn), hex(0x2c5f8f));
    g.shape(&[(-far, y), (far, y), (far, y + far * 3.0), (-far, y + far * 3.0)].map(turn), hex(0x4b4238));
    g.line(&[(-far, y), (far, y)].map(turn), 2.0, Color32::WHITE);
    for q in (-80i32..=80).step_by(10).filter(|q| *q != 0) {
        let (yy, half) = (y - q as f32 * px, if q % 20 == 0 { r * 0.32 } else { r * 0.16 });
        g.line(&[(-half, yy), (half, yy)].map(turn), 1.5, Color32::WHITE);
        if q % 20 == 0 {
            g.text(turn((-half - 14.0, yy)), Align2::CENTER_CENTER, &q.abs().to_string(), 12.0, false, Color32::WHITE);
        }
    }
    for k in [-1.0, 1.0] {
        g.line(&[(at.0 + k * r * 0.6, at.1), (at.0 + k * r * 0.22, at.1), (at.0 + k * r * 0.12, at.1 + r * 0.1)], 4.0, c);
    }
    g.dot(at, 3.5, c);
}

fn compass(g: &Pic, s: &Scene, c: Color32, route: bool) {
    let Some(heading) = s.facts.get("hdg") else { return g.note("You are not in an aircraft.") };
    let r = g.w.min(g.h) / 2.0 - 6.0;
    let at = (g.w / 2.0, g.h / 2.0);
    let on = |a: f32, d: f32| (at.0 + a.sin() * d, at.1 - a.cos() * d);
    let me = (heading as f32).to_radians();
    g.ring(at, r, 1.5, GRID);
    let size = (r * 0.13).clamp(10.0, 20.0);
    for q in (0..360).step_by(10) {
        let a = (q as f32).to_radians() - me;
        g.line(&[on(a, r), on(a, r * if q % 30 == 0 { 0.89 } else { 0.95 })], 1.5, hex(0x8b93a1));
        if q % 30 == 0 {
            let t = match q { 0 => "N".into(), 90 => "E".into(), 180 => "S".into(), 270 => "W".into(), q => (q / 10).to_string() };
            g.text(on(a, r * 0.76), Align2::CENTER_CENTER, &t, size, true, if q % 90 == 0 { Color32::WHITE } else { DIM });
        }
    }
    if let (true, Some(b)) = (route, s.facts.get("wb")) {
        let a = (b as f32).to_radians() - me;
        g.line(&[on(a, r * 0.32), on(a, r * 0.58)], 3.0, c);
        g.line(&[on(a + PI, r * 0.32), on(a + PI, r * 0.62)], 3.0, c);
        g.shape(&[on(a, r * 0.7), on(a - 0.14, r * 0.56), on(a + 0.14, r * 0.56)], c);
    }
    g.shape(&[(at.0, at.1 - r + 8.0), (at.0 - 7.0, at.1 - r - 4.0), (at.0 + 7.0, at.1 - r - 4.0)], Color32::WHITE);
    g.text(at, Align2::CENTER_CENTER, &format!("{:03}°", heading.round() as i64 % 360), (r * 0.26).clamp(14.0, 44.0), true, INK);
}

fn tape(g: &Pic, s: &Scene, c: Color32, speed: bool, metric: bool) {
    let key = if speed { "ias" } else { "alt" };
    let Some(v) = s.facts.get(key) else { return g.note("You are not in an aircraft.") };
    let (k, unit, _) = scale(if speed { Unit::Speed } else { Unit::Height }, metric);
    let (v, small) = (v * k, if speed { 10.0 } else { 100.0 });
    let (w, h, px) = (g.w, g.h, 62.0 / (small * 5.0));
    let half = h as f64 / px / 2.0;
    for i in ((v - half) / small).ceil().max(0.0) as i64..=((v + half) / small) as i64 {
        let y = h / 2.0 - ((i as f64 * small - v) * px) as f32;
        let big = i % 5 == 0;
        g.line(&[(0.0, y), (if big { 14.0 } else { 7.0 }, y)], 1.5, hex(0x8b93a1));
        if big && (y - h / 2.0).abs() > 24.0 && y < h - 22.0 {
            g.text((20.0, y), Align2::LEFT_CENTER, &sortiescope::facts::thousands(i as f64 * small), 13.0, false, DIM);
        }
    }
    let y = h / 2.0;
    let edge = [(2.0, y), (12.0, y - 17.0), (w - 2.0, y - 17.0), (w - 2.0, y + 17.0), (12.0, y + 17.0), (2.0, y)];
    g.shape(&edge[..5], DEEP);
    g.line(&edge, 2.0, c);
    let text = show(key, v / k, metric).0;
    g.text((16.0, y), Align2::LEFT_CENTER, &text, fit(g, &text, 20.0, w - 22.0), true, INK);
    g.text((w - 2.0, h - 1.0), Align2::RIGHT_BOTTOM, unit, 12.0, false, DIM);
}

/// Speed along the bottom, turn rate up: where you turn best shows as the top of the dots.
fn doghouse(g: &Pic, s: &Scene, c: Color32, metric: bool) {
    let (w, h) = (g.w, g.h);
    let x = |kt: f64| 30.0 + (kt / 700.0).clamp(0.0, 1.0) as f32 * (w - 38.0);
    let y = |deg: f64| h - 20.0 - (deg / 25.0).clamp(0.0, 1.0) as f32 * (h - 28.0);
    for q in [0.0, 10.0, 20.0] {
        g.line(&[(30.0, y(q)), (w, y(q))], 1.0, LINE);
        g.text((25.0, y(q)), Align2::RIGHT_CENTER, &format!("{q}°"), 11.5, false, DIM);
    }
    for q in [200.0f64, 400.0, 600.0] {
        g.text((x(q), h), Align2::CENTER_BOTTOM, &match (metric, q == 600.0) { (true, true) => "1100 km/h".into(), (true, _) => format!("{:.0}", (q * 0.01852).round() * 100.0), (_, true) => "600 kt".into(), _ => q.to_string() }, 11.5, false, DIM);
    }
    let at = |f: &Facts| Some((x(f.get("ias")? * 1.943_844), y(f.get("turn")?)));
    let last = s.facts.t.floor() as i64;
    for i in (0..30).rev() {
        if let Some(p) = s.past.get(&(last - i)).and_then(at) {
            g.dot(p, 3.0, c.gamma_multiply(0.55 * (1.0 - i as f32 / 31.0)));
        }
    }
    if let Some(p) = at(s.facts) {
        g.dot(p, 6.0, Color32::WHITE);
    }
}

pub fn side_color(s: Option<Side>) -> Color32 {
    match s { Some(Side::Red) => RED, Some(Side::Blue) => BLUE, _ => INK }
}
pub fn hour(az: f64) -> i32 {
    match (az.to_degrees().rem_euclid(360.0) / 30.0).round() as i32 % 12 { 0 => 12, h => h }
}

/// The names DCS has for what can fail, and ours.
const LIGHTS: [(&str, &str); 18] = [("MasterWarning", "Master warning"), ("StallSignalization", "Stall"), ("LeftEngineFailure", "Left engine"), ("RightEngineFailure", "Right engine"), ("HydraulicsFailure", "Hydraulics"), ("ACSFailure", "Flight control"), ("AutopilotFailure", "Autopilot"), ("RadarFailure", "Radar"), ("RWSFailure", "Radar warning"), ("ECMFailure", "Jammer"), ("MFDFailure", "Screens"), ("HUDFailure", "HUD"), ("GearFailure", "Landing gear"), ("FuelTankDamage", "Fuel tank"), ("CannonFailure", "Gun"), ("CanopyOpen", "Canopy open"), ("LeftTailPlaneFailure", "Left tail"), ("RightTailPlaneFailure", "Right tail")];

fn rows(p: &Piece, s: &Scene, c: Color32, l: &Look) -> Vec<(Color32, String, String)> {
    let (n, t) = (s.now, s.facts.t);
    let clock = |t: f64| show("clock", t - s.start, false).0;
    match p.kind.as_str() {
        "threats" => scopes::threats(n, s.opts).iter().map(|x| {
            let (k, what) = match x.kind { Kind::Launch => (RED, "Missile"), Kind::Lock => (YELLOW, "Locked"), Kind::Scan => (if x.friend { BLUE } else { INK }, "Searching") };
            (k, code_name(s.opts, x.place, &x.code), x.az.map_or(what.into(), |a| format!("{what}, {}", hour(a))))
        }).collect(),
        "found" => n.contacts.iter().map(|x| (if x.locked { c } else { side_color(x.side) }, if x.name.is_empty() { "Unknown".into() } else { x.name.clone() }, l.far(x.range))).collect(),
        "shots" => s.story.shots.iter().rev().filter(|m| m.t <= t).map(|m| {
            let end = m.end.filter(|e| *e <= t);
            (side_color(Some(m.side)), if m.by.is_empty() { m.name.clone() } else { format!("{}, {}", m.name, m.by) }, if end.is_none() { format!("{:.0} s in flight", t - m.t) } else if m.hit { "Hit".into() } else { "Missed".into() })
        }).take(40).collect(),
        "feed" => {
            let kills = s.story.kills.iter().map(|k| (k.t, if k.mine || k.me { c } else { side_color(k.side) }, format!("{} shot down {}", k.by, k.who)));
            let shots = s.story.shots.iter().map(|m| (m.t, if m.mine { c } else { side_color(Some(m.side)) }, format!("{} fired {}", if m.by.is_empty() { "Someone" } else { &m.by }, m.name)));
            let mut all: Vec<_> = kills.chain(shots).filter(|e| e.0 <= t).collect();
            all.sort_by(|a, b| b.0.total_cmp(&a.0));
            all.into_iter().take(40).map(|(at, k, text)| (k, text, clock(at))).collect()
        }
        _ => lights(s),
    }
}
/// Cautions on the screens first, then everything that can break.
pub fn lights(s: &Scene) -> Vec<(Color32, String, String)> {
    s.now.cautions.iter().map(|x| (YELLOW, x.clone(), "Caution".into())).chain(LIGHTS.iter().map(|(key, name)| {
        let on = s.now.failed.iter().any(|f| f == key);
        (if on { RED } else { DIM }, name.to_string(), if on { "Warning".into() } else { "OK".into() })
    })).collect()
}

fn list(g: &Pic, rows: &[(Color32, String, String)]) {
    if rows.is_empty() {
        return g.text((0.0, 2.0), Align2::LEFT_TOP, "Nothing yet", 14.0, false, DIM);
    }
    let tall = (g.h / 5.0).clamp(20.0, 28.0);
    for (i, (c, left, right)) in rows.iter().take((g.h / tall) as usize).enumerate() {
        let y = (i as f32 + 0.5) * tall;
        g.text((g.w, y), Align2::RIGHT_CENTER, right, 13.0, false, DIM);
        let room = g.w - g.width(right, 13.0, false) - 10.0;
        let mut text = left.clone();
        let mut kept = left.chars().count();
        while kept > 0 && g.width(&text, 14.0, false) > room {
            kept -= 1;
            text = left.chars().take(kept).collect::<String>().trim_end_matches([' ', ',']).to_string() + "…";
        }
        g.text((0.0, y), Align2::LEFT_CENTER, &text, 14.0, false, *c);
    }
}

pub fn draw(g: &Pic, p: &Piece, s: &Scene) {
    let c = TINTS.iter().find(|t| t.0 == p.color).map_or(LIME, |t| t.1);
    let l = Look { color: c, ..Look::of(s.opts, "") };
    match p.kind.as_str() {
        "route" => trips::map(g, s, &Default::default(), &l, None, None),
        "prof" => trips::profile(g, s, &l),
        "auto" => trips::autopilot(g, s, &l),
        "modes" => trips::modes(g, s, s.end, &l),
        "horizon" => horizon(g, s, c),
        "compass" | "course" => compass(g, s, c, p.kind == "course"),
        "tapes" | "tapea" => tape(g, s, c, p.kind == "tapes", l.metric),
        "doghouse" => doghouse(g, s, c, l.metric),
        "said" => {
            let (t, c) = s.said.map_or(("Quiet".into(), DIM), |x| (crate::calls::words(&x.text, s.opts.get("voice.words") == "Short"), if ["missile", "lock", "ground", "stall"].contains(&x.key) { RED } else { INK }));
            g.text((0.0, g.h / 2.0), Align2::LEFT_CENTER, &t, fit(g, &t, (g.h * 0.7).min(40.0), g.w), true, c);
        }
        "note" => {
            let t = if p.text.is_empty() { "Type your note under Piece" } else { &p.text };
            g.text((0.0, g.h / 2.0), Align2::LEFT_CENTER, t, fit(g, t, (g.h * 0.7).min(40.0), g.w), true, c);
        }
        "score" => {
            let size = (g.h * 0.8).min(g.w * 0.2).min(80.0);
            for (side, x) in [(Side::Blue, 0.25), (Side::Red, 0.75)] {
                let n = s.story.kills.iter().filter(|k| k.side == Some(side) && k.t <= s.facts.t).count();
                g.text((g.w * x, g.h / 2.0), Align2::CENTER_CENTER, &n.to_string(), size, true, side_color(Some(side)));
            }
            g.text((g.w / 2.0, g.h / 2.0), Align2::CENTER_CENTER, ":", size * 0.5, true, DIM);
        }
        "threats" | "found" | "shots" | "feed" | "lights" => list(g, &rows(p, s, c, &l)),
        k => match k.strip_prefix("v.") {
            Some(key) => value(g, p, key, s, c, l.metric),
            None => scopes::draw(k, g, s.now, s.opts, &l),
        },
    }
}
