//! Drawing of the Analysis page: the graphs of two aircraft, and the list of missiles.
use crate::gauges::side_color;
use crate::kit::*;
use crate::scopes::Pic;
use eframe::egui::{Align2, Color32};
use sortiescope::facts::{scale, show, val};
use sortiescope::fight::{End, Launch, Pair};
use sortiescope::flight::Side;

/// Where the lines begin, and the room on the right.
pub const LEFT: f32 = 96.0;
pub const RIGHT: f32 = 6.0;

/// `guess`: whose G and AoA are worked out.
pub fn graph(g: &Pic, p: &Pair, sides: [Side; 2], guess: [bool; 2], t: f64, metric: bool) {
    let rows = [("Speed", "tas", 0), ("Altitude", "alt", 1), ("G", "g", 2), ("AoA", "aoa", 3), ("Energy", "energy", 4), ("Range", "near", 9)];
    let tall = (g.h - 18.0) / rows.len() as f32;
    let long = (p.to - p.from).max(1e-6);
    let x = |q: f64| LEFT + ((q - p.from) / long) as f32 * (g.w - LEFT - RIGHT);
    let colors = [side_color(Some(sides[0])), if sides[0] == sides[1] { Color32::WHITE } else { side_color(Some(sides[1])) }];
    let n = p.range.len().max(2) - 1;
    let here = (((t - p.from) / long * n as f64).round().max(0.0) as usize).min(n);
    for (i, (name, key, k)) in rows.into_iter().enumerate() {
        let (top, low) = (i as f32 * tall + 7.0, (i + 1) as f32 * tall - 5.0);
        let list: Vec<(Vec<Option<f64>>, Color32)> = if k == 9 { vec![(p.range.clone(), Color32::WHITE)] } else { (0..2).map(|a| (p.lines[a].iter().map(|v| v.map(|v| v[k])).collect(), colors[a])).collect() };
        let all = || list.iter().flat_map(|l| l.0.iter().flatten().copied());
        let (mut a, mut b) = all().fold((f64::MAX, f64::MIN), |r, v| (r.0.min(v), r.1.max(v)));
        // G, angle and range start at zero, and a steady line stays a line.
        if matches!(k, 2 | 3 | 9) {
            a = a.min(0.0);
        }
        let least = match k { 2 => 3.0, 3 => 10.0, 0 => 30.0, _ => 300.0 };
        if b - a < least {
            b = a + least;
        }
        let y = |v: f64| low - ((v - a) / (b - a)) as f32 * (low - top);
        g.line(&[(0.0, (i + 1) as f32 * tall), (g.w, (i + 1) as f32 * tall)], 1.0, LINE);
        for (line, c) in list.iter().rev() {
            for part in line.iter().enumerate().collect::<Vec<_>>().split(|v| v.1.is_none()) {
                let pts: Vec<(f32, f32)> = part.iter().map(|(j, v)| (x(p.from + long * *j as f64 / n as f64), y(v.unwrap()))).collect();
                if pts.len() > 1 {
                    g.line(&pts, 1.8, *c);
                }
            }
        }
        let unit = val(key).map_or("", |v| scale(v.3, metric).1);
        g.text((0.0, top + 5.0), Align2::LEFT_CENTER, &if key == "g" { name.into() } else { format!("{name} {unit}") }, 13.0, false, DIM);
        for (j, (line, c)) in list.iter().enumerate().take(if p.ids.1 == 0 { 1 } else { 2 }) {
            let est = matches!(k, 2 | 3) && guess[j];
            let text = line.get(here).copied().flatten().map_or("–".into(), |v| show(key, v, metric).0);
            let at = (0.0, top + 23.0 + j as f32 * 17.0);
            g.text(at, Align2::LEFT_CENTER, &text, 16.0, true, *c);
            if est && text != "–" {
                g.text((g.width(&text, 16.0, true) + 5.0, at.1 + 1.0), Align2::LEFT_CENTER, "est.", 11.0, false, DIM);
            }
        }
    }
    let mut used: Vec<(f32, f32)> = Vec::new();
    let mut marks = p.marks.clone();
    marks.sort_by_key(|m| m.1 != "Kill");
    for (q, name) in &marks {
        let a = x(*q);
        for i in 0..((g.h - 16.0) / 7.0) as usize {
            g.fill(a - 0.5, i as f32 * 7.0, 1.0, 3.0, 0, LIME.gamma_multiply(0.5));
        }
        // Names that would lie on top of each other are left out, their lines stay.
        let w = g.width(name, 12.0, false);
        if used.iter().all(|u| (u.0 - a).abs() > (u.1 + w) / 2.0 + 6.0) {
            g.text((a.min(g.w - w / 2.0), g.h - 7.0), Align2::CENTER_CENTER, name, 12.0, false, LIME);
            used.push((a, w));
        }
    }
    g.fill(x(t.clamp(p.from, p.to)) - 1.0, 0.0, 2.0, g.h - 16.0, 0, Color32::WHITE);
}

/// What became of a missile: the word, its colour, more about it, and by how much it missed.
pub fn outcome(m: &Launch, metric: bool) -> (&'static str, Color32, String, String) {
    match m.result {
        End::Kill => ("Kill", LIME, String::new(), String::new()),
        End::Flying => ("In flight", INK, String::new(), String::new()),
        End::Unknown => (if m.why.is_empty() { "Not known" } else { "Fired at the ground" }, DIM, String::new(), String::new()),
        End::Miss => {
            let by = m.pass.map(|d| {
                let (k, unit) = if metric { (1.0, "m") } else { (3.28084, "ft") };
                if d < 1000.0 { format!("{:.0} {unit} away", (d * k / 10.0).round() * 10.0) } else { let (v, u) = show("near", d, metric); format!("{v} {u} away") }
            }).unwrap_or_default();
            let why = if m.why.is_empty() { by.clone() } else if m.guess { format!("Estimate: {}", m.why) } else { m.why[..1].to_uppercase() + &m.why[1..] };
            ("Miss", INK, why, by)
        }
    }
}
