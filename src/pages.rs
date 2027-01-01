//! Threat map, Weapons, Systems, Formation, Missile defence and Controls: what they need and how they look.
use crate::flying::{entry, note, tiles, title, View};
use crate::gauges::{self, hour, side_color, Piece, Scene};
use crate::graphs::outcome;
use crate::kit::*;
use crate::scopes::{Look, Pic, METAL, P};
use crate::trips::{jet, Extra, Ring};
use eframe::egui::{Align2, Color32, Ui};
use sortiescope::controls::{jerks, window, Hands};
use sortiescope::danger::{foes, harm, sites, Foe, Site};
use sortiescope::defence::{dodge, Dodge};
use sortiescope::facts::show;
use sortiescope::fight::{End, Launch, Study};
use sortiescope::flight::{Flight, Side};
use sortiescope::formation::{form, friends, Form, Friend};
use sortiescope::harm::{plan, Harm, Tables};
use sortiescope::layers::{things, Thing};
use sortiescope::now::own_at;
use sortiescope::plan::{Dangers, Plan};
use sortiescope::settings::Opts;
use std::time::{Duration, Instant};

type Asked = (f64, (f64, f64), [bool; 3]);

/// What only one of these pages needs, worked out while that page is open.
#[derive(Default)]
pub struct More {
    pub view: Option<View>,
    sites: Vec<Site>,
    foes: Vec<Foe>,
    /// The spot on the map the user clicked, and the way there.
    pub goal: Option<(f64, f64)>,
    dangers: Dangers,
    plan: Option<Plan>,
    /// When the way was worked out, for which moment, spot and choices.
    made: Option<(Instant, Asked)>,
    pub things: Vec<Thing>,
    pub panel: crate::atlas::Panel,
    friends: Vec<Friend>,
    form: Option<Form>,
    /// The aircraft the user picked. None: a tanker or friend that is near.
    pub lead: Option<u64>,
    hands: Vec<Hands>,
    /// The missile the user picked, by its id.
    pub shot: Option<u64>,
    dodge: Option<(u64, u64, Dodge)>,
    harm: Harm,
}

/// Missiles at the player, and which one of them is shown.
fn at_me<'a>(y: &'a Study, picked: Option<u64>, t: f64) -> (Vec<&'a Launch>, Option<&'a Launch>) {
    let all: Vec<&Launch> = y.shots.iter().filter(|m| m.to.is_some_and(|i| y.own.contains(&i))).collect();
    let one = all.iter().find(|m| Some(m.id) == picked).or(all.iter().rev().find(|m| m.t <= t)).or(all.first()).copied();
    (all, one)
}

impl More {
    pub fn update(&mut self, f: &Flight, y: &Study, t: f64, o: &Opts, ground: f64) {
        let me = own_at(f, t).map(|o| o.0);
        match (self.view, me) {
            (Some(View::Threats | View::Map), Some(me)) => {
                self.things = if self.view == Some(View::Map) { things(f, y, t, o, ground) } else { vec![] };
                (self.sites, self.foes) = (sites(f, me, t, o.on("risk.height")), foes(f, me, t));
                let zero = own_at(f, t).and_then(|m| m.1.at(t)).map_or((0.0, 0.0), |p| (p.lat, p.lon));
                self.dangers = Dangers::new(zero, &self.sites, if o.on("risk.fighters") { &self.foes } else { &[] });
                let ask = self.goal.map(|g| (t, g, [o.get("risk.way") == "Safest", o.on("risk.fighters"), o.on("risk.height")]));
                // A click or another choice counts at once, flying on only every 2 seconds.
                if let Some(a) = ask.filter(|a| self.made.is_none_or(|(at, b)| (a.1, a.2) != (b.1, b.2) || a.0 != b.0 && at.elapsed() > Duration::from_secs(2))) {
                    self.plan = Some(self.dangers.plan(a.1, if a.2[0] { 60.0 } else { 2.0 }));
                    self.made = Some((Instant::now(), a));
                } else if ask.is_none() {
                    (self.plan, self.made) = (None, None);
                }
            }
            (Some(View::Harm), Some(me)) => {
                self.sites = sites(f, me, t, false);
                self.harm.go(f, t);
            }
            (Some(View::Form), Some(me)) => {
                self.friends = friends(f, me, t);
                let near = self.friends.iter().find(|x| x.range < 2000.0 && sortiescope::formation::tanker(&x.plane)).or(self.friends.first());
                let to = self.lead.filter(|l| self.friends.iter().any(|x| x.id == *l)).or(near.map(|x| x.id));
                self.form = to.and_then(|to| form(f, me, to, t));
            }
            (Some(View::Hands), _) => self.hands = window(f, t - 60.0, t),
            (Some(View::Defence), _) => {
                let one = at_me(y, self.shot, t).1;
                // Looked at again only when it is another missile, or the same one flew on.
                if let Some(m) = one.filter(|m| self.dodge.as_ref().is_none_or(|d| (d.0, d.1) != (m.id, m.end.to_bits()))) {
                    self.dodge = dodge(f, m).map(|d| (m.id, m.end.to_bits(), d));
                }
                if one.is_none() {
                    self.dodge = None;
                }
            }
            _ => (self.sites, self.foes, self.friends, self.form, self.things) = Default::default(),
        }
    }

    pub fn extra(&self, o: &Opts) -> Extra<'_> {
        let layers = self.view == Some(View::Map);
        let rings = self.sites.iter().filter(|_| o.on("map.rings") && !layers).map(|s| Ring { lat: s.lat, lon: s.lon, far: s.reach, name: harm(s.name).first().map_or(s.name.into(), |h| format!("{}  {}", s.name, h.1)), inside: s.far < s.reach }).collect();
        Extra { rings, heat: o.on("map.risk").then_some(&self.dangers), plan: self.plan.as_ref(), things: layers.then_some(&self.things) }
    }
}

fn text(k: &str, v: f64, metric: bool) -> String {
    let (a, b) = show(k, v, metric);
    if b.is_empty() || b == "°" { a + b } else { format!("{a} {b}") }
}
/// Short distances, in feet or metres.
fn short(m: f64, metric: bool) -> String {
    if metric { format!("{m:.0} m") } else { format!("{:.0} ft", m * 3.28084) }
}
fn line(ui: &mut Ui, name: &str, v: String, c: Color32) {
    row(ui, name, 34.0, |ui| { ui.label(big(v, 15.0).color(c)); });
}

/// The way to the clicked spot. Gives back true to forget it.
pub fn plan_side(ui: &mut Ui, m: &More, s: &Scene, l: &Look) -> bool {
    let Some(p) = &m.plan else {
        ui.label(big("Plan a way", 20.0));
        note(ui, "Click any spot on the map. You get the safest way there, around the air defences.");
        return false;
    };
    let (head, c) = if p.inside < 500.0 { ("Clear of all known ranges", l.color) } else { ("Not possible without risk", YELLOW) };
    ui.label(big(head, 20.0).color(c));
    ui.add_space(4.0);
    let ground = s.facts.get("ground").filter(|v| *v > 50.0);
    let time = ground.map_or("None".into(), |v| show("clock", p.far / v, false).0);
    tiles(ui, &[(&l.far(p.far), "Distance"), (&time, "At your speed now")], 2);
    let left = s.now.fuel.zip(s.facts.get("burn")).zip(ground).and_then(|((a, b), v)| sortiescope::fuel::arrive(a, b / 60.0, v, p.far));
    if let Some(v) = left {
        line(ui, "Fuel when you get there", if v < 0.0 { "Not enough".into() } else { l.weight(v) }, if v < 0.0 { RED } else { INK });
    }
    line(ui, "Inside a range", if p.inside < 500.0 { "Never".into() } else { l.far(p.inside) }, if p.inside < 500.0 { INK } else { YELLOW });
    if p.way.len() > 2 {
        line(ui, "Flying straight", format!("{}, {} inside", l.far(p.straight), l.far(p.straight_inside)), DIM);
    }
    if !p.through.is_empty() {
        note(ui, &format!("Still goes through: {}.", p.through.join(", ")));
    }
    title(ui, "Fly");
    for (i, (deg, far)) in p.legs().into_iter().enumerate() {
        entry(ui, &(i + 1).to_string(), l.color, &format!("Heading {}", show("wb", deg, false).0), "", &l.far(far), false);
    }
    ui.add_space(6.0);
    button(ui, "Clear the way", false)
}

/// `seen`: the codes on the radar warning right now.
pub fn threats_side(ui: &mut Ui, m: &More, l: &Look, seen: &[&str]) {
    ui.add_space(14.0);
    let inside: Vec<_> = m.sites.iter().filter(|x| x.far < x.reach).collect();
    ui.label(big(match inside.len() { 0 => "No air defence reaches you".to_string(), 1 => "1 air defence reaches you".into(), n => format!("{n} air defences reach you") }, 20.0).color(if inside.is_empty() { INK } else { YELLOW }));
    ui.add_space(4.0);
    let near = m.foes.first().map_or("None".into(), |x| l.far(x.range));
    tiles(ui, &[(&m.foes.len().to_string(), "Enemies in the air"), (&near, "Nearest enemy")], 2);
    title(ui, "Air defences");
    if m.sites.is_empty() {
        note(ui, "None known. Some servers hide them.");
    }
    for x in m.sites.iter().take(12) {
        let gap = x.far - x.reach;
        let sub = if gap < 0.0 { format!("You are {} inside", l.far(-gap)) } else { format!("{} until its range", l.far(gap)) };
        let name = if x.n > 1 { format!("{}, {} launchers", x.name, x.n) } else { x.name.to_string() };
        entry(ui, &hour(x.az).to_string(), if gap < 0.0 { YELLOW } else { DIM }, &name, &sub, &l.far(x.far), false);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(44.0);
            let codes = harm(x.name);
            if codes.is_empty() {
                ui.label(dim("No radar for a HARM").size(12.0));
            }
            for (code, number) in codes {
                let on = seen.contains(code);
                ui.label(dim(format!("RWR {code}")).size(13.0).color(if on { YELLOW } else { DIM }));
                ui.label(semi(number.to_string()).size(15.0).color(if on { YELLOW } else { INK }));
                ui.add_space(6.0);
            }
        });
    }
    if !m.sites.is_empty() {
        note(ui, "RWR is what your radar warning shows, yellow while it shows it now. The number is the HARM code: on the UFC in the F/A-18C (HARM page, PB, UFC), on the ICP in the F-16C.");
    }
    title(ui, "Enemy aircraft");
    if m.foes.is_empty() {
        note(ui, "None in the air.");
    }
    for x in m.foes.iter().take(20) {
        let nose = if x.aspect < 30.0 { "nose on you" } else if x.aspect > 120.0 { "flying away" } else { "passing" };
        let high = if x.above.abs() < 600.0 { "same height".into() } else { format!("{} {}", l.high(x.above.abs()), if x.above > 0.0 { "above" } else { "below" }) };
        entry(ui, &hour(x.az).to_string(), if x.aspect < 30.0 && x.closure > 0.0 { RED } else { DIM }, &format!("{}, {}", x.plane, x.name), &format!("{nose}, {high}"), &l.far(x.range), false);
    }
    note(ui, "The number in front is the direction as on a clock. Ranges of air defences are estimates from public numbers, because DCS keeps its own locked. The way does not know hills, and fighters move: it is worked out again as you fly.");
}

/// Bar with what the missile reaches and where the target is.
pub fn shot(g: &Pic, s: &Scene, l: &Look) {
    let z = g.z.min(1.3);
    let target = s.now.locked();
    let say = |head: &str, c: Color32, sub: &str| {
        g.text((0.0, 0.0), Align2::LEFT_TOP, head, 30.0 * z, true, c);
        g.text((0.0, 42.0 * z), Align2::LEFT_TOP, sub, 14.0 * z, false, DIM);
    };
    let weapon = if s.now.weapon.is_empty() { "No missile selected" } else { &s.now.weapon };
    let Some(c) = target else { return say("No target locked", INK, weapon) };
    let who = if c.name.is_empty() { "Unknown".into() } else { c.name.clone() };
    let sub = format!("{weapon} at {who}, {}{}", l.far(c.range), c.closure.map_or(String::new(), |v| format!(", {} {}", if v < 0.0 { "opening" } else { "closing" }, l.fast(v.abs()))));
    let Some(r) = s.now.reach else {
        say("Range not shared", INK, &sub);
        return g.text((0.0, 70.0 * z), Align2::LEFT_TOP, "The F/A-18C shares it with the helmet display on.", 14.0 * z, false, DIM);
    };
    let (head, ink) = if c.range < r.min { ("Too close", YELLOW) } else if c.range <= r.sure { ("Good shot", l.color) } else if c.range <= r.max { ("In range, it can still run", YELLOW) } else { ("Too far", INK) };
    say(head, ink, &sub);
    let top = r.max.max(c.range) * 1.12;
    let x = |v: f64| (v / top) as f32 * g.w;
    let (y, tall) = ((g.h * 0.55).max(96.0 * z), 26.0 * z);
    g.fill(0.0, y, g.w, tall, 4, METAL);
    let sure = r.sure.max(r.min);
    g.fill(x(sure), y, x(r.max) - x(sure), tall, 0, YELLOW.gamma_multiply(0.55));
    g.fill(x(r.min), y, x(sure) - x(r.min), tall, 0, l.color);
    // The one that matters most first; the others only where there is room left.
    let mut used: Vec<(f32, f32)> = Vec::new();
    for (v, name) in [(sure, "Can't run"), (r.max, "Furthest"), (r.min, "Closest")] {
        let name = format!("{name} {}", l.far(v));
        let half = g.width(&name, 12.0 * z, false) / 2.0;
        let at = x(v).clamp(half, (g.w - half).max(half));
        if used.iter().all(|u| (u.0 - at).abs() > u.1 + half + 8.0) {
            g.text((at, y + tall + 6.0), Align2::CENTER_TOP, &name, 12.0 * z, false, DIM);
            used.push((at, half));
        }
    }
    let a = x(c.range).clamp(8.0, g.w - 8.0);
    g.shape(&[(a - 8.0, y - 14.0), (a + 8.0, y - 14.0), (a, y - 2.0)], Color32::WHITE);
    g.fill(a - 1.0, y, 2.0, tall, 0, Color32::WHITE);
}

/// The player's missiles, the newest first.
pub fn away(g: &Pic, s: &Scene, y: &Study, l: &Look) {
    let t = s.facts.t;
    let list: Vec<&Launch> = y.shots.iter().rev().filter(|m| m.t <= t && m.from.is_some_and(|i| y.own.contains(&i))).collect();
    if list.is_empty() {
        return g.note("You have not fired a missile yet.");
    }
    let tall = 30.0 * g.z.min(1.1);
    for (i, m) in list.iter().take((g.h / tall) as usize).enumerate() {
        let mid = (i as f32 + 0.5) * tall;
        let to = m.to.and_then(|id| y.people.iter().find(|p| p.id == id)).map_or("the ground or nobody".into(), |p| format!("{}, {}", p.plane, p.name));
        let (word, c, more, _) = if t < m.end || m.result == End::Flying { ("In flight", Color32::WHITE, format!("{:.0} s", t - m.t), String::new()) } else { outcome(m, l.metric) };
        g.text((0.0, mid), Align2::LEFT_CENTER, &show("clock", m.t - s.start, false).0, 14.0, false, DIM);
        g.text((58.0, mid), Align2::LEFT_CENTER, &m.name, 14.0, true, INK);
        g.text((150.0, mid), Align2::LEFT_CENTER, &cut(g, &format!("at {to}"), g.w * 0.55 - 158.0), 14.0, false, DIM);
        g.text((g.w * 0.55, mid), Align2::LEFT_CENTER, word, 14.0, true, c);
        let from = g.w * 0.55 + g.width(word, 14.0, true) + 10.0;
        g.text((from, mid), Align2::LEFT_CENTER, &cut(g, &more, g.w - from), 14.0, false, DIM);
    }
}
fn cut(g: &Pic, s: &str, room: f32) -> String {
    if g.width(s, 14.0, false) <= room {
        return s.into();
    }
    let mut n = s.chars().count();
    loop {
        n = n.saturating_sub(1);
        let t = s.chars().take(n).collect::<String>().trim_end().to_string() + "…";
        if n == 0 || g.width(&t, 14.0, false) <= room {
            return t;
        }
    }
}

pub fn weapons_side(ui: &mut Ui, s: &Scene, y: &Study, l: &Look) {
    let count = |v: Option<u32>| v.map_or("None".into(), |v| v.to_string());
    let left = s.facts.get("msl").map_or("None".into(), |v| format!("{v:.0}"));
    tiles(ui, &[(&left, "Missiles left"), (&count(s.now.gun), "Gun rounds"), (&count(s.now.chaff), "Chaff"), (&count(s.now.flares), "Flares")], 2);
    title(ui, "You carry");
    let hung = sortiescope::fuel::load(&s.now.plane, &s.now.stations);
    if hung.is_empty() {
        note(ui, "Nothing under the wings.");
    }
    for (name, n, lb) in &hung {
        line(ui, &format!("{n} x {name}"), lb.map_or("Weight not known".into(), |v| l.weight(v)), if lb.is_some() { INK } else { DIM });
    }
    title(ui, "Fired in this flight");
    let mut sums: Vec<(&str, [u32; 3])> = Vec::new();
    for m in y.shots.iter().filter(|m| m.t <= s.facts.t && m.from.is_some_and(|i| y.own.contains(&i))) {
        let i = sums.iter().position(|x| x.0 == m.name).unwrap_or_else(|| { sums.push((&m.name, [0; 3])); sums.len() - 1 });
        sums[i].1[0] += 1;
        sums[i].1[1] += (m.result == End::Kill && m.end <= s.facts.t) as u32;
        sums[i].1[2] += (m.result == End::Unknown) as u32;
    }
    if sums.is_empty() {
        note(ui, "No missile yet.");
    }
    for (name, [n, hit, open]) in sums {
        line(ui, name, if open == n { format!("{n} fired") } else { format!("{hit} of {n} hit") }, if hit > 0 { LIME } else { INK });
    }
    note(ui, "Good shot means the target can't outrun the missile any more, even if it turns away now. The aircraft works that out, not Sortiescope. DCS doesn't say what a missile was aimed at: that is worked out from its path.");
}

pub fn engines(g: &Pic, s: &Scene) {
    let (w, h) = (g.w / 2.0, g.h / 3.0);
    for (i, key) in ["rpml", "rpmr", "tl", "tr", "hyl", "hyr"].into_iter().enumerate() {
        let (x, y) = ((i % 2) as f32 * w, (i / 2) as f32 * h);
        g.text((x + w / 2.0, y), Align2::CENTER_TOP, gauges::name(&format!("v.{key}")), 13.0, false, DIM);
        let p = Piece { kind: format!("v.{key}"), at: [0; 4], title: false, color: "Lime".into(), look: "Dial".into(), low: None, high: None, text: String::new() };
        gauges::draw(&g.part(x + 6.0, y + 20.0, w - 12.0, h - 26.0), &p, s);
    }
}
pub fn lights(g: &Pic, s: &Scene) {
    let all = gauges::lights(s);
    let tall = (g.h / all.len().max(1) as f32).clamp(18.0, 32.0);
    for (i, (c, name, state)) in all.iter().take((g.h / tall) as usize).enumerate() {
        let y = (i as f32 + 0.5) * tall;
        g.dot((6.0, y), 5.0, if state == "OK" { METAL } else { *c });
        g.text((22.0, y), Align2::LEFT_CENTER, name, 14.0, false, if state == "OK" { DIM } else { INK });
        g.text((g.w, y), Align2::RIGHT_CENTER, state, 14.0, state != "OK", *c);
    }
}
pub fn systems_side(ui: &mut Ui, s: &Scene, l: &Look) {
    let n = s.now;
    let broken = gauges::lights(s).iter().filter(|x| x.2 == "Warning").count();
    ui.label(big(if n.me.is_none() { "You are not in an aircraft".into() } else if broken + n.cautions.len() == 0 { "Everything works".to_string() } else { format!("{} to look at", broken + n.cautions.len()) }, 20.0).color(if broken > 0 { RED } else if !n.cautions.is_empty() { YELLOW } else { INK }));
    title(ui, "Aircraft");
    let part = |v: Option<f64>, no: &str, yes: &str| v.map_or("None".into(), |v| if v < 0.02 { no.to_string() } else if v > 0.98 { yes.into() } else { format!("{:.0}%", v * 100.0) });
    line(ui, "Landing gear", part(n.gear, "Up", "Down"), INK);
    line(ui, "Flaps", part(n.flaps, "Up", "Full"), INK);
    line(ui, "Speed brake", part(n.brake, "In", "Out"), INK);
    line(ui, "Fuel", n.fuel.map_or("None".into(), |f| l.weight(f)), INK);
    line(ui, "Chaff", n.chaff.map_or("None".into(), |v| v.to_string()), INK);
    line(ui, "Flares", n.flares.map_or("None".into(), |v| v.to_string()), INK);
    title(ui, "Strain");
    for (name, k) in [("G now", "g"), ("Highest G", "gmax"), ("AoA", "aoa")] {
        line(ui, name, s.facts.get(k).map_or("None".into(), |v| text(k, v, l.metric)), INK);
    }
    note(ui, "Only what the aircraft shares. A light can stay off although something is broken.");
}

/// Seen from above, or from behind. The other aircraft is in the middle.
pub fn formation(g: &Pic, m: &More, above: bool, l: &Look) {
    let Some(f) = &m.form else { return if above { g.note("No friend in the air.") } };
    let pick = |p: [f64; 3]| if above { (p[0], p[1]) } else { (p[0], p[2]) };
    let (x, y) = pick(f.at);
    let unit = if l.metric { 1.0 } else { 0.3048 };
    let far = f.at.iter().map(|v| v.abs()).fold(30.0, f64::max) * 1.3;
    let mid = (g.w / 2.0, g.h / 2.0);
    let k = (g.w.min(g.h) / 2.0) as f64 / far;
    let at = |(x, y): (f64, f64)| -> P { (mid.0 + (x * k) as f32, mid.1 - (y * k) as f32) };
    let mile = if l.metric { 1000.0 } else { 1852.0 };
    let step = [10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0].map(|s| s * unit).into_iter().chain([1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0].map(|s| s * mile)).find(|s| s * k > 55.0).unwrap_or(500e3);
    for i in 1..=(far / step) as i32 {
        g.ring(mid, (i as f64 * step * k) as f32, 1.0, LINE);
    }
    g.line(&[(mid.0, 0.0), (mid.0, g.h)], 1.0, LINE);
    g.line(&[(0.0, mid.1), (g.w, mid.1)], 1.0, LINE);
    let trail: Vec<P> = f.trail.iter().map(|p| at(pick(*p))).collect();
    g.line(&trail, 2.0, l.color.gamma_multiply(0.5));
    let plane = |p: P, bank: f32, c: Color32| {
        if above {
            jet(g, p, 0.0, c, 1.5);
        } else {
            let (s, k) = bank.sin_cos();
            g.line(&[(p.0 - 17.0 * k, p.1 - 17.0 * s), (p.0 + 17.0 * k, p.1 + 17.0 * s)], 3.0, c);
            g.line(&[p, (p.0 + 9.0 * s, p.1 - 9.0 * k)], 3.0, c);
            g.dot(p, 4.0, c);
        }
    };
    plane(mid, if above { 0.0 } else { f.bank as f32 }, BLUE);
    plane(at((x, y)), 0.0, l.color);
    g.text((mid.0 + 22.0, mid.1 + 14.0), Align2::LEFT_TOP, if f.tanker { "Tanker" } else { "Leader" }, 12.5, false, BLUE);
    g.text((0.0, g.h), Align2::LEFT_BOTTOM, &format!("One ring is {}", if step >= mile { l.far(step) } else { short(step, l.metric) }), 12.5, false, DIM);
}
/// Gives back a click: the aircraft, or none for "pick for me".
pub fn formation_side(ui: &mut Ui, m: &More, s: &Scene, l: &Look) -> Option<Option<u64>> {
    let mut go = None;
    let near = |v: f64| if v.abs() > 3000.0 { l.far(v.abs()) } else { short(v.abs(), l.metric) };
    if let Some(f) = &m.form {
        ui.label(big(&f.name, 20.0));
        ui.label(dim(if f.tanker { format!("{}, tanker", f.plane) } else { f.plane.clone() }));
        ui.add_space(4.0);
        let side = |v: f64, a: &str, b: &str| format!("{} {}", near(v), if v >= 0.0 { a } else { b });
        line(ui, "Sideways", side(f.at[0], "right", "left"), INK);
        line(ui, "Along", side(f.at[1], "ahead", "behind"), INK);
        line(ui, "Height", side(f.at[2], "above", "below"), INK);
        line(ui, "Distance", near(f.at.iter().map(|v| v * v).sum::<f64>().sqrt()), INK);
        line(ui, if f.closing >= 0.0 { "Closing" } else { "Falling away" }, l.fast(f.closing.abs()), if f.closing > 8.0 && f.at.iter().all(|v| v.abs() < 150.0) { YELLOW } else { INK });
        line(ui, if f.faster >= 0.0 { "You are faster by" } else { "You are slower by" }, l.fast(f.faster.abs()), INK);
        let h = &s.story.fuel;
        let now = h.partition_point(|p| p.t <= s.facts.t);
        let ago = h[..now].iter().rev().find(|p| p.t < s.facts.t - 5.0);
        if let Some((a, b)) = ago.zip(h[..now].last()).filter(|(a, b)| f.tanker && a.who == b.who && b.fuel - a.fuel > 40.0 && b.fuel - a.fuel < 1500.0) {
            line(ui, "Taking fuel", format!("{} a minute", l.weight((b.fuel - a.fuel) / (b.t - a.t) * 60.0)), LIME);
        }
    }
    title(ui, "Fly next to");
    if entry(ui, "", INK, "Pick for me", "A tanker close by, or the nearest friend", "", m.lead.is_none()) {
        go = Some(None);
    }
    for x in m.friends.iter().take(30) {
        if entry(ui, "", INK, &x.name, &x.plane, &l.far(x.range), m.lead == Some(x.id)) {
            go = Some(Some(x.id));
        }
    }
    note(ui, "Measured from the middle of one aircraft to the middle of the other. DCS doesn't share where the basket or boom is.");
    go
}

fn chosen<'a>(m: &'a More, y: &'a Study, t: f64) -> Option<(&'a Launch, &'a Dodge)> {
    at_me(y, m.shot, t).1.zip(m.dodge.as_ref()).filter(|(a, d)| a.id == d.0).map(|(a, d)| (a, &d.2))
}
/// Both ways from above, north up.
pub fn paths(g: &Pic, m: &More, y: &Study, s: &Scene, l: &Look) {
    let Some((shot, d)) = chosen(m, y, s.facts.t) else { return g.note("No missile was fired at you in this flight.") };
    let all = || d.list.iter().flat_map(|x| [x.me, x.it]);
    let span = |i: usize| all().map(|p| p[i]).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
    let (n, e) = (span(0), span(1));
    let k = ((g.h as f64 - 40.0) / (n.1 - n.0).max(500.0)).min((g.w as f64 - 80.0) / (e.1 - e.0).max(500.0));
    let at = |p: [f64; 2]| -> P { (g.w / 2.0 + ((p[1] - (e.0 + e.1) / 2.0) * k) as f32, g.h / 2.0 - ((p[0] - (n.0 + n.1) / 2.0) * k) as f32) };
    let foe = side_color(Some(if shot.side == Side::Neutral { Side::Red } else { shot.side }));
    g.line(&d.list.iter().map(|x| at(x.it)).collect::<Vec<_>>(), 2.4, foe);
    g.line(&d.list.iter().map(|x| at(x.me)).collect::<Vec<_>>(), 2.4, Color32::WHITE);
    let (first, last) = (&d.list[0], &d.list[d.list.len() - 1]);
    // On the side of the point where there is room.
    let word = |p: P, up: f32, s: &str, left: bool, c: Color32| {
        let left = if p.0 < 100.0 { false } else if p.0 > g.w - 100.0 { true } else { left };
        g.text((p.0 + if left { -10.0 } else { 10.0 }, p.1 + up), if left { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, s, 12.5, false, c);
    };
    word(at(first.it), 0.0, "Fired here", false, foe);
    let mark = |t: f64| d.list.iter().find(|x| x.t >= t);
    for (when, name, c) in [(d.warned, "Warned", YELLOW), (d.acted.map(|a| a.0), "You reacted", l.color)] {
        if let Some(x) = when.and_then(mark) {
            g.dot(at(x.me), 5.0, c);
            word(at(x.me), if name == "Warned" { -9.0 } else { 9.0 }, name, true, c);
        }
    }
    let here = mark(s.facts.t.max(first.t)).unwrap_or(last);
    g.line(&[at(here.me), at(here.it)], 1.0, hex(0x59606c));
    g.dot(at(here.it), 5.0, foe);
    g.ring(at(here.me), 7.0, 2.0, Color32::WHITE);
    let step = [100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10e3, 20e3, 50e3].into_iter().map(|v| v * if l.metric { 1.0 } else { 1.852 }).find(|v| v * k > 60.0).unwrap_or(100e3);
    g.fill(0.0, g.h - 3.0, (step * k) as f32, 3.0, 0, Color32::WHITE);
    g.text((0.0, g.h - 8.0), Align2::LEFT_BOTTOM, &l.far(step), 12.5, false, INK);
}
/// Distance, speed of the missile, G and the angle, one below the other.
pub fn dodging(g: &Pic, m: &More, y: &Study, s: &Scene, l: &Look) {
    let Some((shot, d)) = chosen(m, y, s.facts.t) else { return };
    const LEFT: f32 = 132.0;
    let (from, to) = (shot.t, shot.end.max(shot.t + 1.0));
    let x = |t: f64| LEFT + ((t - from) / (to - from)).clamp(0.0, 1.0) as f32 * (g.w - LEFT - 4.0);
    let tall = (g.h - 20.0) / 4.0;
    let here = d.list.iter().find(|p| p.t >= s.facts.t).unwrap_or(&d.list[d.list.len() - 1]);
    type Get = fn(&sortiescope::defence::Moment) -> f64;
    let rows: [(&str, Get, f64, String); 4] = [
        ("Distance", |p| p.far, 1000.0, l.far(here.far)), ("Missile speed", |p| p.speed, 300.0, l.fast(here.speed)), ("Your G", |p| p.g, 5.0, format!("{:.1}", here.g)), ("You fly", |p| p.angle, 180.0, format!("{:.0}°", here.angle)),
    ];
    for (i, (name, get, least, now)) in rows.into_iter().enumerate() {
        let (top, low) = (i as f32 * tall + 5.0, (i + 1) as f32 * tall - 5.0);
        let high = d.list.iter().map(get).fold(least, f64::max);
        let y = |v: f64| low - (v / high).clamp(0.0, 1.0) as f32 * (low - top);
        if i == 3 {
            // Across the path, where a radar loses you.
            g.fill(LEFT, y(105.0), g.w - LEFT - 4.0, y(75.0) - y(105.0), 0, l.color.gamma_multiply(0.18));
            g.text((g.w - 8.0, (y(105.0) + y(75.0)) / 2.0), Align2::RIGHT_CENTER, "across its path", 11.5, false, DIM);
        }
        g.line(&[(0.0, (i + 1) as f32 * tall), (g.w, (i + 1) as f32 * tall)], 1.0, LINE);
        g.line(&d.list.iter().map(|p| (x(p.t), y(get(p)))).collect::<Vec<_>>(), 2.0, INK);
        g.text((0.0, top + 6.0), Align2::LEFT_CENTER, name, 13.0, false, DIM);
        g.text((0.0, top + 25.0), Align2::LEFT_CENTER, &now, 16.0, true, INK);
    }
    for (t, name, c) in [(d.warned, "Warned", YELLOW), (d.acted.map(|a| a.0), "You reacted", l.color)] {
        if let Some(t) = t {
            g.fill(x(t) - 0.5, 0.0, 1.5, g.h - 18.0, 0, c);
            let w = g.width(name, 12.0, false) / 2.0;
            // Close together their names would lie on top of each other.
            let near = name == "Warned" && d.acted.is_some_and(|a| (x(a.0) - x(t)).abs() < 80.0);
            g.text((x(t).clamp(LEFT + w, g.w - w) - if near { 0.0f32.max(80.0 - (x(d.acted.unwrap().0) - x(t)).abs()) } else { 0.0 }, g.h), Align2::CENTER_BOTTOM, name, 12.0, false, c);
        }
    }
    g.fill(x(s.facts.t) - 1.0, 0.0, 2.0, g.h - 18.0, 0, Color32::WHITE);
}
/// Gives back the missile that was clicked: its id and when it was fired.
pub fn defence_side(ui: &mut Ui, m: &More, y: &Study, s: &Scene, l: &Look) -> Option<(u64, f64)> {
    let mut go = None;
    let (all, one) = at_me(y, m.shot, s.facts.t);
    let n = |r: End| all.iter().filter(|m| m.result == r).count().to_string();
    tiles(ui, &[(&all.len().to_string(), "Fired at you"), (&n(End::Miss), "Missed"), (&n(End::Kill), "Hit you")], 3);
    if let Some((shot, d)) = chosen(m, y, s.facts.t) {
        ui.add_space(8.0);
        let (word, _, more, by) = outcome(shot, l.metric);
        ui.label(big(match shot.result { End::Kill => "It hit you", End::Miss => "It missed you", _ => word }, 20.0).color(if shot.result == End::Kill { RED } else { LIME }));
        if shot.result == End::Miss {
            ui.label(dim(if more.is_empty() || more == by { "Why is not clear from its path".into() } else { more.clone() }));
        }
        let after = |t: f64| format!("{:.1} s after", (t - shot.t).max(0.0));
        line(ui, "Fired from", shot.range.map_or("None".into(), |r| l.far(r)), INK);
        line(ui, "In flight", format!("{:.0} s", shot.end - shot.t), INK);
        line(ui, "Warned", d.warned.map_or("Never".into(), after), if d.warned.is_some() { INK } else { YELLOW });
        line(ui, d.acted.map_or("You reacted", |a| a.1), d.acted.map_or("Never".into(), |a| after(a.0)), INK);
        if let Some((w, a)) = d.warned.zip(d.acted).filter(|(w, a)| a.0 > *w) {
            line(ui, "Time you needed", format!("{:.1} s", a.0 - w), LIME);
        }
        line(ui, "Chaff and flares", format!("{} and {}", d.chaff, d.flares), INK);
        line(ui, "Hardest turn", format!("{:.1} G", d.gmax), INK);
        line(ui, "Across its path", format!("{:.0} s", d.across), INK);
        if !by.is_empty() {
            line(ui, "Closest", by, INK);
        }
    }
    title(ui, "Missiles at you");
    if all.is_empty() {
        note(ui, "None.");
    }
    for m in &all {
        let by = if m.by.is_empty() { "Unknown" } else { &m.by };
        if entry(ui, "", INK, &format!("{}, {by}", m.name), &format!("At {}, {}", show("clock", m.t - s.start, false).0, m.range.map_or("range not known".into(), |r| l.far(r))), if m.result == End::Kill { "Hit" } else if m.result == End::Miss { "Missed" } else { "" }, one.is_some_and(|o| o.id == m.id)) {
            go = Some((m.id, m.t));
        }
    }
    note(ui, "Who a missile was meant for and why it missed are estimates from the paths. A hard turn is above 3.5 G. Heat seekers give no radar warning.");
    go
}

/// The stick from above, the rudder below it, the throttle on the right.
pub fn stick(g: &Pic, m: &More, l: &Look) {
    let Some(h) = m.hands.last() else { return g.note("This flight has no stick positions. New recordings of the F/A-18C do, once you have pressed Add to DCS again.") };
    let size = (g.w - 80.0).min(g.h - 64.0);
    let (x0, y0) = ((g.w - size - 60.0) / 2.0, 2.0);
    let at = |h: &Hands| -> P { (x0 + size / 2.0 * (1.0 + h.roll as f32), y0 + size / 2.0 * (1.0 + h.pull as f32)) };
    g.fill(x0, y0, size, size, 6, hex(0x14161b));
    g.frame(x0, y0, size, size, 1.0, METAL);
    g.line(&[(x0 + size / 2.0, y0), (x0 + size / 2.0, y0 + size)], 1.0, LINE);
    g.line(&[(x0, y0 + size / 2.0), (x0 + size, y0 + size / 2.0)], 1.0, LINE);
    g.text((x0 + size / 2.0 + 6.0, y0 + 5.0), Align2::LEFT_TOP, "Push", 12.0, false, DIM);
    g.text((x0 + size / 2.0 + 6.0, y0 + size - 5.0), Align2::LEFT_BOTTOM, "Pull", 12.0, false, DIM);
    let near: Vec<P> = m.hands.iter().filter(|p| p.t > h.t - 5.0).map(at).collect();
    g.line(&near, 2.0, l.color.gamma_multiply(0.45));
    g.dot(at(h), 8.0, l.color);
    let y = y0 + size + 34.0;
    g.text((x0, y - 8.0), Align2::LEFT_BOTTOM, "Rudder", 12.0, false, DIM);
    g.fill(x0, y, size, 8.0, 4, METAL);
    g.dot((x0 + size / 2.0 * (1.0 + h.rudder as f32), y + 4.0), 8.0, l.color);
    let (tx, up) = (x0 + size + 30.0, size * h.throttle.clamp(0.0, 1.0) as f32);
    g.fill(tx, y0, 18.0, size, 4, METAL);
    g.fill(tx, y0 + size - up, 18.0, up, 4, l.color);
    g.text((tx + 9.0, y0 + size + 6.0), Align2::CENTER_TOP, &format!("{:.0}%", h.throttle * 100.0), 13.0, true, INK);
    g.text((tx + 9.0, y0 + size + 24.0), Align2::CENTER_TOP, "Throttle", 12.0, false, DIM);
}
/// The last minute: what the hands did, and what the aircraft made of it.
pub fn hands(g: &Pic, m: &More, s: &Scene, l: &Look) {
    const LEFT: f32 = 92.0;
    let t = s.facts.t;
    let x = |q: f64| LEFT + (1.0 - (t - q) / 60.0).clamp(0.0, 1.0) as f32 * (g.w - LEFT - 4.0);
    let of = |get: fn(&Hands) -> f64| m.hands.iter().map(|h| (h.t, get(h))).chain(m.hands.last().map(|h| (t, get(h)))).collect::<Vec<_>>();
    let past = |k: &str| (t.floor() as i64 - 60..=t.floor() as i64).filter_map(|q| Some((q as f64, s.past.get(&q)?.get(k)?))).chain(s.facts.get(k).map(|v| (t, v))).filter(|p| p.0 >= t - 60.0).collect::<Vec<_>>();
    let half = |v: f64| format!("{:.0}%", (v * 100.0).round() + 0.0);
    let rows: [(&str, Vec<(f64, f64)>, (f64, f64), Color32); 6] = [("Pull", of(|h| h.pull), (-1.0, 1.0), l.color), ("Roll", of(|h| h.roll), (-1.0, 1.0), l.color), ("Rudder", of(|h| h.rudder), (-1.0, 1.0), l.color), ("Throttle", of(|h| h.throttle), (0.0, 1.0), l.color), ("G", past("g"), (-1.0, 9.0), INK), ("AoA", past("aoa"), (-5.0, 40.0), INK)];
    let tall = (g.h - 18.0) / rows.len() as f32;
    for (i, (name, list, (a, b), c)) in rows.into_iter().enumerate() {
        let (top, low) = (i as f32 * tall + 4.0, (i + 1) as f32 * tall - 4.0);
        let y = |v: f64| low - ((v - a) / (b - a)).clamp(0.0, 1.0) as f32 * (low - top);
        g.line(&[(LEFT, y(0.0)), (g.w, y(0.0))], 1.0, LINE);
        g.line(&list.iter().map(|p| (x(p.0), y(p.1))).collect::<Vec<_>>(), 2.0, c);
        g.text((0.0, (top + low) / 2.0 - 8.0), Align2::LEFT_CENTER, name, 13.0, false, DIM);
        g.text((0.0, (top + low) / 2.0 + 9.0), Align2::LEFT_CENTER, &list.last().map_or("None".into(), |p| if i < 4 { half(p.1) } else { format!("{:.1}", p.1) }), 15.0, true, INK);
    }
    g.text((LEFT, g.h), Align2::LEFT_BOTTOM, "60 s ago", 12.0, false, DIM);
    g.text((g.w, g.h), Align2::RIGHT_BOTTOM, "now", 12.0, false, DIM);
}
pub fn hands_side(ui: &mut Ui, m: &More, s: &Scene) {
    ui.label(big("The last minute", 20.0));
    ui.add_space(4.0);
    let h = &m.hands;
    let full: f64 = h.windows(2).filter(|w| w[0].pull.abs().max(w[0].roll.abs()) > 0.97).map(|w| w[1].t - w[0].t).fold(0.0, |a, b| a + b);
    let past = |k: &str| s.past.range((s.facts.t - 60.0) as i64..=s.facts.t as i64).filter_map(|x| x.1.get(k)).fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))));
    let or = |v: Option<String>| v.unwrap_or("None".into());
    let some = |v: String| if h.is_empty() { "None".into() } else { v };
    let turns = |get: fn(&Hands) -> f64| some(format!("{:.0}", jerks(h, get)));
    tiles(ui, &[(&or(past("g").map(|v| format!("{v:.1}"))), "Highest G"), (&or(past("aoa").map(|v| format!("{v:.1}°"))), "Highest AoA")], 2);
    title(ui, "Stick");
    line(ui, "Hardest pull", some(format!("{:.0}%", h.iter().map(|x| x.pull).fold(0.0, f64::max) * 100.0)), INK);
    line(ui, "At its end", some(format!("{full:.0} s")), INK);
    line(ui, "Pull and push back", turns(|h| h.pull), INK);
    line(ui, "Left and right", turns(|h| h.roll), INK);
    title(ui, "Feet and throttle");
    line(ui, "Rudder left and right", turns(|h| h.rudder), INK);
    line(ui, "Throttle up and down", turns(|h| h.throttle), INK);
    note(ui, "The last numbers count how often you went back the other way in a minute, by at least a quarter of the way. Many of those in level flight or on landing means you are chasing the aircraft: move less and wait for it.");
}

/// Every radar of the other side once, the one that matters most first: site, name on the radar warning, code.
fn wanted(m: &More) -> Vec<(&Site, &'static str, u16)> {
    let mut out: Vec<(&Site, &'static str, u16)> = Vec::new();
    for x in &m.sites {
        if let Some(h) = harm(x.name).first().filter(|h| out.iter().all(|o| o.2 != h.1)) {
            out.push((x, h.0, h.1));
        }
    }
    out
}
fn holds(t: &Tables, code: u16) -> Option<usize> {
    (0..3).find(|i| t[*i].contains(&Some(code)))
}

/// The codes, large, and what to do with them.
pub fn harm_codes(g: &Pic, m: &More, s: &Scene, l: &Look) {
    let list = wanted(m);
    if list.is_empty() {
        return g.note("No enemy radar known. Some servers hide them.");
    }
    let viper = s.now.plane.starts_with("F-16");
    let (tables, z) = (m.harm.tables(), g.z.min(1.3));
    let plan = plan(&tables, m.harm.shown, &list.iter().map(|x| x.2).collect::<Vec<_>>()).filter(|_| viper);
    let (head, sub, c) = match &plan {
        Some(p) if p.typed.is_empty() && m.harm.shown == Some(p.table) => (format!("Ready, TBL{} is on", p.table + 1), "It has every radar below.".to_string(), l.color),
        Some(p) if p.typed.is_empty() => (format!("Select TBL{}", p.table + 1), "It has every radar you need. Nothing to type.".into(), l.color),
        Some(p) => (format!("Type {} into TBL{}", if p.typed.len() == 1 { "1 code".into() } else { format!("{} codes", p.typed.len()) }, p.table + 1), format!("Then one table finds {}. Or switch tables: each radar says where it is now.", if list.len() > 5 { "the first five" } else { "them all" }), YELLOW),
        None => ("Codes for the HARM".into(), if s.now.plane.starts_with("F/A-18") { "HARM page, PB, UFC, line 4 (TGT), the code, ENT." } else { "The radars around you." }.into(), INK),
    };
    g.text((0.0, 0.0), Align2::LEFT_TOP, &head, 28.0 * z, true, c);
    g.text((0.0, 38.0 * z), Align2::LEFT_TOP, &sub, 14.0 * z, false, DIM);
    let top = 68.0 * z;
    let across = ((g.w / (150.0 * z)) as usize).clamp(1, 5);
    let (w, h) = ((g.w - 8.0 * (across - 1) as f32) / across as f32, 116.0 * z);
    for (i, (x, sign, code)) in list.iter().enumerate() {
        let (px, py) = ((i % across) as f32 * (w + 8.0), top + (i / across) as f32 * (h + 8.0));
        if py + h > g.h {
            break;
        }
        let on = s.now.threats.iter().any(|t| t.code == *sign);
        g.fill(px, py, w, h, 8, METAL);
        g.text((px + 10.0, py + 9.0 * z), Align2::LEFT_TOP, &format!("RWR {sign}"), 14.0 * z, true, if on { YELLOW } else { DIM });
        g.text((px + w - 10.0, py + 9.0 * z), Align2::RIGHT_TOP, x.name, 13.0 * z, false, DIM);
        g.text((px + 10.0, py + 32.0 * z), Align2::LEFT_TOP, &code.to_string(), 38.0 * z, true, INK);
        if viper {
            let typed = plan.as_ref().and_then(|p| p.typed.iter().find(|t| t.1 == *code).map(|t| (p.table, t.0)));
            let (say, c) = match (holds(&tables, *code), typed) {
                (Some(t), _) => (format!("On TBL{}", t + 1), l.color),
                (None, Some((t, n))) => (format!("Type at TBL{} T{}", t + 1, n + 1), YELLOW),
                _ => ("On no table".into(), YELLOW),
            };
            g.text((px + 10.0, py + h - 10.0 * z), Align2::LEFT_BOTTOM, &say, 13.0 * z, true, c);
        }
    }
}

/// The three tables of the F-16C.
pub fn harm_tables(g: &Pic, m: &More, s: &Scene, l: &Look) {
    if !s.now.plane.starts_with("F-16") {
        return g.note("Only the F-16C has HARM tables.");
    }
    let (tables, z, need) = (m.harm.tables(), g.z.min(1.3), wanted(m));
    let plan = plan(&tables, m.harm.shown, &need.iter().map(|x| x.2).collect::<Vec<_>>());
    let (w, tall) = ((g.w - 16.0) / 3.0, ((g.h - 34.0 * z) / 5.0).min(40.0 * z));
    for (i, t) in tables.iter().enumerate() {
        let x = i as f32 * (w + 8.0);
        let on = m.harm.shown == Some(i);
        g.text((x + 8.0, 0.0), Align2::LEFT_TOP, &format!("TBL{}", i + 1), 18.0 * z, true, if on { l.color } else { INK });
        g.text((x + w - 8.0, 4.0 * z), Align2::RIGHT_TOP, if on { "Selected" } else if m.harm.seen[i] { "Read" } else { "Standard" }, 12.0 * z, false, DIM);
        for (n, code) in t.iter().enumerate() {
            let y = 30.0 * z + n as f32 * tall;
            let typed = plan.as_ref().filter(|p| p.table == i).and_then(|p| p.typed.iter().find(|t| t.0 == n));
            let wanted = code.is_some_and(|c| need.iter().any(|x| x.2 == c));
            g.fill(x, y, w, tall - 4.0, 5, if wanted || typed.is_some() { METAL } else { PANEL });
            let mid = y + tall / 2.0 - 2.0;
            let c = if wanted { l.color } else { DIM };
            g.text((x + 8.0, mid), Align2::LEFT_CENTER, &format!("T{}", n + 1), 12.0 * z, false, DIM);
            g.text((x + 34.0 * z, mid), Align2::LEFT_CENTER, code.map_or("", sortiescope::harm::name), 15.0 * z, true, c);
            match typed {
                Some(t) => g.text((x + w - 8.0, mid), Align2::RIGHT_CENTER, &format!("type {}", t.1), 15.0 * z, true, YELLOW),
                None => g.text((x + w - 8.0, mid), Align2::RIGHT_CENTER, &code.map_or("Empty".into(), |c| c.to_string()), 14.0 * z, false, c),
            }
        }
    }
}

pub fn harm_side(ui: &mut Ui, m: &More, s: &Scene, l: &Look) {
    title(ui, "Where they are");
    if m.sites.is_empty() {
        note(ui, "None known. Some servers hide them.");
    }
    for x in m.sites.iter().filter(|x| !harm(x.name).is_empty()).take(12) {
        let codes = harm(x.name).iter().map(|h| format!("{} {}", h.0, h.1)).collect::<Vec<_>>().join(", ");
        entry(ui, &hour(x.az).to_string(), if x.far < x.reach { YELLOW } else { DIM }, x.name, &codes, &l.far(x.far), false);
    }
    if s.now.plane.starts_with("F-16") {
        title(ui, "Switch the table");
        note(ui, "WPN page on an MFD: press the button at TBL (OSB 2) until it shows the right one.");
        title(ui, "Type a code");
        note(ui, "1. On the WPN page press UFC (OSB 5). The HARM page opens on the DED.");
        note(ui, "2. Up or down on the DED rocker picks the table.");
        note(ui, "3. The small switch up or down moves the stars to T1 to T5.");
        note(ui, "4. Type the code and press ENTR. The small switch to RTN goes back.");
        note(ui, "The tables start as DCS fills them. The app reads yours whenever the WPN page or the HARM page is open.");
    }
    note(ui, "The number in front is the direction as on a clock. RWR turns yellow while your radar warning shows it.");
}
