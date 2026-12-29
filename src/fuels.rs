//! The Fuel page: tanks, what hangs under the wings, the whole flight as a line, and how far it goes.
use crate::flying::{note, slider, tiles, title};
use crate::gauges::Scene;
use crate::kit::*;
use crate::scopes::{Look, Pic, METAL};
use eframe::egui::{Align2, Color32, Ui};
use sortiescope::facts::{show, thousands};
use sortiescope::fuel::{arrive, inside, kind, load, turn_back, Point, LB};
use sortiescope::settings::Opts;

/// The bingo set in the cockpit, or else the user's own low fuel number.
fn keep(s: &Scene) -> (f64, &'static str) {
    s.now.bingo.map_or((s.opts.num("fuel") as f64, "Low fuel"), |b| (b, "Bingo"))
}
fn tint(v: f64, s: &Scene, l: &Look) -> Color32 {
    let low = keep(s).0;
    if v < low * 0.6 { RED } else if v < low { YELLOW } else { l.color }
}
fn time(v: f64) -> String {
    show("bingo", v, false).0
}

/// A bar for the fuel inside, one for the outside tanks, and one for each engine.
pub fn tanks(g: &Pic, s: &Scene, l: &Look) {
    let Some(fuel) = s.now.fuel else { return g.note(if s.now.me.is_none() { "You are not in an aircraft." } else { "This aircraft does not share its fuel." }) };
    let (z, k) = (g.z.min(1.25), kind(&s.now.plane));
    let n = s.now.stations.iter().filter(|x| x.0 == "Fuel tank").map(|x| x.1).sum::<u32>();
    let inner = s.now.inner.unwrap_or(fuel).min(fuel);
    let outer = fuel - inner;
    let (low, name) = keep(s);
    let mut y = 0.0;
    g.text((0.0, y), Align2::LEFT_TOP, &l.weight(fuel), 38.0 * z, true, tint(fuel, s, l));
    if let Some(t) = s.facts.get("bingo") {
        g.text((g.w, y + 3.0), Align2::RIGHT_TOP, &time(t), 26.0 * z, true, INK);
        g.text((g.w, y + 32.0 * z), Align2::RIGHT_TOP, "until empty", 12.0 * z, false, DIM);
    }
    y += 58.0 * z;
    let flow = |k: &str| s.facts.get(k);
    let most = 60.0 * LB * 4.0;
    let tank = k.and_then(|k| k.4).map(|t| t.1 * LB * n as f64);
    let rows = [
        ("Inside", Some(inner), inside(&s.now.plane), l.weight(inner), tint(fuel, s, l)),
        ("Outside tanks", (n > 0 || outer > 50.0).then_some(outer), tank, if outer < 1.0 { "Empty".into() } else { l.weight(outer) }, BLUE),
        ("Left engine", flow("flowl"), Some(most), flow("flowl").map_or(String::new(), |v| l.weight(v) + " a minute"), INK),
        ("Right engine", flow("flowr"), Some(most), flow("flowr").map_or(String::new(), |v| l.weight(v) + " a minute"), INK),
    ];
    let tall = ((g.h - y) / 4.0).min(74.0 * z);
    for (i, (what, v, full, text, c)) in rows.into_iter().enumerate() {
        let bar = (tall * 0.34).clamp(6.0, 20.0);
        g.text((0.0, y), Align2::LEFT_TOP, what, 13.0 * z, false, DIM);
        g.text((g.w, y), Align2::RIGHT_TOP, if v.is_some() { &text } else { "None" }, 14.0 * z, true, INK);
        let top = y + 20.0 * z;
        g.fill(0.0, top, g.w, bar, 4, METAL);
        if let (Some(v), Some(full)) = (v, full.filter(|f| *f > 0.0)) {
            let part = (v / full).clamp(0.0, 1.0) as f32;
            if part > 0.005 {
                g.fill(0.0, top, g.w * part, bar, 4, c);
            }
            // The limit is about all fuel, so it only fits on the bar while nothing is outside.
            if i == 0 && outer < 50.0 && low < full {
                let x = g.w * (low / full) as f32;
                g.fill(x - 1.0, top - 3.0, 2.0, bar + 6.0, 0, Color32::WHITE);
                let w = g.width(name, 11.5 * z, false) / 2.0;
                if tall > 48.0 {
                    g.text((x.clamp(w, g.w - w), top + bar + 4.0), Align2::CENTER_TOP, name, 11.5 * z, false, DIM);
                }
            }
        }
        y += tall;
    }
}

/// All fuel over the flight. The dashed part is what comes if the engines keep burning like now.
pub fn history(g: &Pic, s: &Scene, l: &Look) {
    let all = &s.story.fuel;
    let t = s.facts.t;
    let before = &all[..all.partition_point(|p| p.t <= t)];
    let (Some(first), Some(last)) = (before.first(), before.last()) else { return g.note("No fuel numbers yet.") };
    let (from, z) = (first.t, g.z.min(1.2));
    let to = if s.end - t > 30.0 { s.end } else { t + ((t - from) * 0.25).max(60.0) };
    let top = all.iter().map(|p| p.fuel).fold(1000.0, f64::max) * 1.08;
    let (left, base) = (64.0 * z, g.h - 18.0);
    let x = |q: f64| left + ((q - from) / (to - from).max(1.0)) as f32 * (g.w - left - 4.0);
    let y = |v: f64| base - (v / top) as f32 * (base - 6.0);
    let unit = if l.metric { LB } else { 1.0 };
    let step = [500.0, 1000.0, 2000.0, 5000.0, 10000.0].into_iter().find(|k| top / (k * unit) < 5.0).unwrap_or(20000.0) * unit;
    for i in 0..=(top / step) as i32 {
        let v = i as f64 * step;
        g.line(&[(left, y(v)), (g.w, y(v))], 1.0, LINE);
        g.text((0.0, y(v)), Align2::LEFT_CENTER, &thousands(v / unit), 12.0, false, DIM);
    }
    let dashes = |a: (f32, f32), b: (f32, f32), c: Color32| {
        let n = (((b.0 - a.0).hypot(b.1 - a.1) / 9.0) as usize).max(1);
        let at = |k: f32| (a.0 + (b.0 - a.0) * k / n as f32, a.1 + (b.1 - a.1) * k / n as f32);
        (0..n).for_each(|i| g.line(&[at(i as f32), at(i as f32 + 0.55)], 1.8, c));
    };
    let (low, name) = keep(s);
    if low < top {
        dashes((left, y(low)), (g.w, y(low)), YELLOW);
        g.text((g.w, y(low) - 3.0), Align2::RIGHT_BOTTOM, name, 12.0, false, YELLOW);
    }
    // What a recording still has in store is there, but dim.
    let thin = all.len() / 500 + 1;
    let few: Vec<_> = all.iter().step_by(thin).chain(all.last()).collect();
    // No tanker fills faster than this: it is a new aircraft, so no line up to it.
    let same = |a: &Point, b: &Point| a.who == b.who && b.t - a.t < 20.0 + thin as f64 && b.fuel - a.fuel < 300.0 + 100.0 * (b.t - a.t);
    for p in few.windows(2).filter(|p| same(p[0], p[1])) {
        g.line(&[(x(p[0].t), y(p[0].fuel)), (x(p[1].t), y(p[1].fuel))], 2.4, if p[1].t <= t { l.color } else { hex(0x59606c) });
    }
    if let Some(burn) = s.facts.get("burn").map(|b| b / 60.0).filter(|b| *b > 0.01 && t - last.t < 5.0) {
        let end = to.min(t + last.fuel / burn);
        dashes((x(t), y(last.fuel)), (x(end), y((last.fuel - burn * (end - t)).max(0.0))), Color32::WHITE);
    }
    g.dot((x(t.clamp(from, to)), y(last.fuel)), 5.0, Color32::WHITE);
    for (q, a) in [(from, Align2::LEFT_BOTTOM), (to, Align2::RIGHT_BOTTOM)] {
        g.text((x(q), g.h), a, &show("clock", q - s.start, false).0, 12.0, false, DIM);
    }
}

pub fn side(ui: &mut Ui, s: &Scene, l: &Look) {
    let f = |k: &str| s.facts.get(k);
    let or = |v: Option<String>| v.unwrap_or("None".into());
    let far = |v: f64| { let (a, b) = show("wd", v, l.metric); format!("{a} {b}") };
    let (burn, ground) = (f("burn").map(|b| b / 60.0), f("ground"));
    let per = burn.zip(ground).filter(|x| x.1 > 50.0).map(|(b, v)| b / v * if l.metric { 1000.0 } else { sortiescope::now::NM });
    let small = |lb: f64| if l.metric { format!("{:.1} kg", lb / LB) } else { format!("{lb:.0} lb") };
    let range = s.now.fuel.zip(burn).zip(ground).filter(|x| x.0 .1 > 0.01 && x.1 > 50.0).map(|((a, b), v)| a / b * v);
    let (a, b, c, d) = (or(burn.map(|b| l.weight(b * 60.0))), or(per.map(small)), or(range.map(far)), or(f("used").map(|v| l.weight(v))));
    tiles(ui, &[(&a, "Burned a minute"), (&b, if l.metric { "Per kilometre" } else { "Per nautical mile" }), (&c, "Range left"), (&d, "Used so far")], 2);
    let line = |ui: &mut Ui, name: &str, v: String, c: Color32| row(ui, name, 34.0, |ui| { ui.label(big(v, 15.0).color(c)); });
    let (low, limit) = keep(s);
    let there = |d: Option<f64>| arrive(s.now.fuel?, burn?, ground?, d?);
    title(ui, "Back to where you took off");
    match f("home") {
        None => note(ui, "Not known: this flight began in the air, or on a ship."),
        Some(d) => {
            line(ui, "Distance", far(d), INK);
            let left = there(Some(d));
            line(ui, "Fuel when you get there", left.map_or("None".into(), |v| if v > 0.0 { l.weight(v) } else { "Not enough".into() }), left.map_or(INK, |v| tint(v, s, l)));
            let turn = left.zip(burn).map(|(v, b)| turn_back(v, low, b));
            line(ui, "Turn back within", turn.map_or("None".into(), |t| if t > 0.0 { time(t) } else { "Now".into() }), turn.map_or(INK, |t| if t > 0.0 { INK } else { RED }));
        }
    }
    if let Some(d) = f("wd") {
        title(ui, "Next waypoint");
        line(ui, "Distance", far(d), INK);
        let left = there(Some(d));
        line(ui, "Fuel when you get there", left.map_or("None".into(), |v| if v > 0.0 { l.weight(v) } else { "Not enough".into() }), left.map_or(INK, |v| tint(v, s, l)));
    }
    let hung = load(&s.now.plane, &s.now.stations);
    title(ui, "On the wings");
    if hung.is_empty() {
        note(ui, "Nothing.");
    }
    for (name, n, lb) in &hung {
        line(ui, &format!("{n} x {name}"), lb.map_or("Weight not known".into(), |v| l.weight(v)), if lb.is_some() { INK } else { DIM });
    }
    title(ui, "Weight, estimate");
    match (kind(&s.now.plane), s.now.fuel) {
        (Some(k), Some(fuel)) => {
            let hang = hung.iter().filter_map(|h| h.2).fold(0.0, |a, b| a + b);
            let sum = k.1 * LB + fuel + hang;
            line(ui, "Aircraft", l.weight(k.1 * LB), INK);
            line(ui, "Fuel", l.weight(fuel), INK);
            line(ui, "On the wings", l.weight(hang), INK);
            line(ui, "Together", l.weight(sum), l.color);
            line(ui, "Most at takeoff", l.weight(k.3 * LB), DIM);
        }
        _ => note(ui, "Not known for this aircraft."),
    }
    note(ui, &format!("Times and distances go by the last 30 seconds: climbing or the afterburner changes them a lot. They keep {} ({}) in the tanks. Racks and gun rounds are not in the weight.", l.weight(low), limit.to_lowercase()));
}

pub fn choices(ui: &mut Ui, o: &mut Opts, l: &Look) {
    slider(ui, o, "Low fuel, when no bingo is set", "fuel", 1000.0, 10000.0, 500.0, |v| l.weight(v as f64));
}
