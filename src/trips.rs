//! Pictures of the Route, Autopilot and Landing pages. Dashboards use them too.
use crate::gauges::{side_color, Scene};
use crate::kit::*;
use crate::scopes::{code_name, Look, Pic, METAL, P};
use eframe::egui::{self, Align2, Color32, Rect, TextureHandle};
use sortiescope::facts::{show, Facts, Waypoint};
use sortiescope::flight::Pose;
use sortiescope::land::{self, Land, Paint};
use sortiescope::layers::{self, Thing};
use sortiescope::now::NM;
use sortiescope::plan::{Dangers, Plan};
use sortiescope::settings::Opts;
use sortiescope::trip::{slope, Landing, Mode};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Which part of the world the map shows.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct MapView {
    /// Middle of the map. None: the player.
    pub mid: Option<(f64, f64)>,
    /// Metres from the middle to the nearer edge. None: whatever fits.
    pub far: Option<f64>,
    pub all: bool,
}

const LAT: f64 = 111_200.0;
fn east(lat: f64) -> f64 {
    111_320.0 * lat.to_radians().cos()
}

struct Ground {
    land: Land,
    /// Sharp, and smaller for when it is far away. None for the tablet, which gets the picture once and keeps it.
    paint: Option<[TextureHandle; 2]>,
}
/// The one map that is loaded: its number, the ground once it is ready, and when and with how many learned squares it was asked for.
type Loaded = Arc<Mutex<(Option<usize>, Option<Arc<Ground>>, Option<(Instant, usize)>)>>;

pub fn no_pictures(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("no pictures"), true));
}

/// The ground around a place. The first time it takes a moment, on its own thread.
fn ground(ctx: &egui::Context, lat: f64, lon: f64) -> Option<Arc<Ground>> {
    let n = land::which(lat, lon)?;
    let (all, plain) = ctx.data_mut(|d| (d.get_temp_mut_or_default::<Loaded>(egui::Id::unique("ground")).clone(), d.get_temp(egui::Id::unique("no pictures")).unwrap_or(false)));
    let mut now = all.lock().unwrap_or_else(|e| e.into_inner());
    // What DCS taught in the meantime shows once a minute.
    let more = !plain && now.1.is_some() && now.2.is_some_and(|(t, k)| t.elapsed() > Duration::from_secs(60) && land::known(n) != k);
    if now.0 != Some(n) || more {
        let before = now.1.take().filter(|_| more);
        *now = (Some(n), before, Some((Instant::now(), land::known(n))));
        let (all, ctx) = (all.clone(), ctx.clone());
        std::thread::spawn(move || {
            let Some((land, paint)) = land::load(n) else { return };
            let hand = |p: &Paint| ctx.load_texture("ground", egui::ColorImage::new([p.wide, p.tall], p.rgb.iter().map(|c| Color32::from_rgb(c[0], c[1], c[2])).collect()), egui::TextureOptions::LINEAR);
            let ground = Ground { land, paint: (!plain).then(|| [hand(&paint), hand(&paint.small())]) };
            let mut now = all.lock().unwrap_or_else(|e| e.into_inner());
            if now.0 == Some(n) {
                now.1 = Some(Arc::new(ground));
            }
            drop(now);
            ctx.request_repaint();
        });
    }
    now.1.clone()
}

/// Every waypoint that is known now.
pub fn waypoints(s: &Scene) -> Vec<Waypoint> {
    let plan = s.story.route(s.facts.t);
    if plan.is_empty() { s.story.trip.seen.iter().filter(|w| w.0 <= s.facts.t).map(|w| w.1.clone()).collect() } else { plan.to_vec() }
}

/// Middle, metres to the edge, and the turn of the map in radians.
pub fn frame(v: &MapView, s: &Scene, o: &Opts) -> Option<((f64, f64), f64, f64)> {
    let me = s.now.me?;
    let turn = if o.get("map.up") == "Heading" { me.heading } else { 0.0 };
    if v.all {
        let pts: Vec<(f64, f64)> = waypoints(s).iter().map(|w| (w.lat, w.lon)).chain(s.story.trip.path.iter().filter(|p| p.0 <= s.facts.t).map(|p| (p.1.lat, p.1.lon))).chain([(me.lat, me.lon)]).collect();
        let span = |f: &dyn Fn(&(f64, f64)) -> f64| pts.iter().map(f).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        let (a, b) = (span(&|p| p.0), span(&|p| p.1));
        let mid = ((a.0 + a.1) / 2.0, (b.0 + b.1) / 2.0);
        return Some((mid, (((a.1 - a.0) * LAT).max((b.1 - b.0) * east(mid.0)) * 0.6).max(5000.0), turn));
    }
    Some((v.mid.unwrap_or((me.lat, me.lon)), v.far.unwrap_or(20.0 * NM), turn))
}

pub fn jet(g: &Pic, (x, y): P, turn: f32, c: Color32, k: f32) {
    let (sin, cos) = turn.sin_cos();
    let at = |p: &P| (x + (p.0 * cos - p.1 * sin) * k, y + (p.0 * sin + p.1 * cos) * k);
    for part in [&[(0.0, -12.0), (2.5, -4.0), (2.0, 8.0), (-2.0, 8.0), (-2.5, -4.0)][..], &[(2.5, -4.0), (11.0, 3.0), (11.0, 6.0), (2.5, 4.0)], &[(-2.5, -4.0), (-11.0, 3.0), (-11.0, 6.0), (-2.5, 4.0)], &[(2.0, 7.0), (5.0, 11.0), (-5.0, 11.0), (-2.0, 7.0)]] {
        g.shape(&part.iter().map(at).collect::<Vec<_>>(), c);
    }
}

/// How far an air defence reaches.
pub struct Ring {
    pub lat: f64,
    pub lon: f64,
    pub far: f64,
    pub name: &'static str,
    /// The player is in it.
    pub inside: bool,
}

/// What the Threat map adds.
pub struct Extra<'a> {
    pub rings: Vec<Ring>,
    /// Coloured by risk.
    pub heat: Option<&'a Dangers>,
    pub plan: Option<&'a Plan>,
    /// The Map page: its layers take the place of our own aircraft and paths.
    pub things: Option<&'a [Thing]>,
}

/// Beside a point, where nothing is written yet. None: no room, better no name than an unreadable one.
pub fn free(taken: &mut Vec<Rect>, (x, y): P, (w, h): P, gap: f32) -> Option<P> {
    let r = [(x + gap, y - 8.0 - h / 2.0), (x - gap - w, y - 8.0 - h / 2.0), (x + gap, y + 8.0 - h / 2.0), (x - gap - w, y + 8.0 - h / 2.0), (x - w / 2.0, y - gap - h), (x - w / 2.0, y + gap)].into_iter()
        .map(|p| Rect::from_min_size(p.into(), (w, h).into())).find(|r| taken.iter().all(|t| !t.intersects(*r)))?;
    taken.push(r);
    Some((r.min.x, r.min.y))
}

pub fn map(g: &Pic, s: &Scene, v: &MapView, l: &Look, picked: Option<i32>, extra: Option<&Extra>) {
    let o = s.opts;
    let (Some((mid, far, turn)), Some(me)) = (frame(v, s, o), s.now.me) else { return g.note("You are not in an aircraft.") };
    let (w, h, z) = (g.w, g.h, g.z.min(1.2));
    let k = (w.min(h) / 2.0) as f64 / far;
    let (sin, cos) = turn.sin_cos();
    let at = |lat: f64, lon: f64| -> P {
        let (x, y) = ((lon - mid.1) * east(mid.0) * k, (mid.0 - lat) * LAT * k);
        (w / 2.0 + (x * cos + y * sin) as f32, h / 2.0 + (y * cos - x * sin) as f32)
    };
    let layers = extra.and_then(|e| e.things);
    // Off, its colour, and its width: the lines of the map can be set up on the Map page.
    let shown = |key: &str| (layers::get(o, key, "show") != "Off").then(|| (crate::atlas::color(o, key).unwrap_or(METAL), layers::num(o, key, "width")));
    let here = |p: P| p.0 > -20.0 && p.1 > -20.0 && p.0 < w + 20.0 && p.1 < h + 20.0;
    let ground = (o.on("map.land") || o.on("map.places")).then(|| ground(g.ctx(), me.lat, me.lon)).flatten();
    if let Some(d) = ground.as_ref().filter(|_| o.on("map.land")) {
        let [top, left, down, across] = d.land.area;
        // The tablet knows the picture by the number of the map.
        let id = match &d.paint {
            Some([sharp, small]) => Some(if down * LAT / sharp.size()[1] as f64 * k < 0.4 { small } else { sharp }.id()),
            None => land::which(me.lat, me.lon).map(|n| egui::TextureId::User(n as u64)),
        };
        if let Some(id) = id {
            g.image(id, [at(top, left), at(top, left + across), at(top - down, left + across), at(top - down, left)]);
        }
        let kinds = ["coast", "border", "river"].map(shown);
        // What the corners of the picture reach at most, turned or not.
        let reach = (w.hypot(h) / 2.0) as f64 / k;
        let (dy, dx) = (reach / LAT, reach / east(mid.0));
        for q in d.land.lines.iter().filter(|q| q.around[0] < mid.0 + dy && q.around[1] > mid.0 - dy && q.around[2] < mid.1 + dx && q.around[3] > mid.1 - dx) {
            let Some((c, wide)) = kinds[q.kind.min(2) as usize] else { continue };
            if q.kind == 2 && far > 150e3 {
                continue;
            }
            let mut pts: Vec<P> = Vec::new();
            for (i, p) in q.points.iter().enumerate() {
                let p = at(p.0, p.1);
                // Lines are cut where they leave the picture, and points closer than a pixel are left out.
                let out = p.0 < -300.0 || p.1 < -300.0 || p.0 > w + 300.0 || p.1 > h + 300.0;
                if out && pts.len() < 2 {
                    pts = vec![p];
                    continue;
                }
                if out || i + 1 == q.points.len() || pts.last().is_none_or(|l| (l.0 - p.0).abs() + (l.1 - p.1).abs() > 1.2) {
                    pts.push(p);
                }
                if out {
                    g.line(&std::mem::replace(&mut pts, vec![p]), wide, c);
                }
            }
            if pts.len() > 1 {
                g.line(&pts, wide, c);
            }
        }
    }
    // Distance rings around the player.
    let step = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0].into_iter().find(|r| r * if l.metric { 1000.0 } else { NM } * k > 70.0).unwrap_or(200.0);
    let metres = step * if l.metric { 1000.0 } else { NM };
    let own = at(me.lat, me.lon);
    let mut worst = None;
    if let Some(d) = extra.and_then(|e| e.heat) {
        let cell = (w.max(h) / 80.0).max(8.0);
        let (nx, ny) = ((w / cell) as usize + 2, (h / cell) as usize + 2);
        let mut most = 0.0;
        let colors: Vec<Color32> = (0..nx * ny).map(|i| {
            let (x, y) = ((i % nx) as f32 * cell, (i / nx) as f32 * cell);
            let (a, b) = ((x - w / 2.0) as f64 / k, (y - h / 2.0) as f64 / k);
            let risk = d.risk(mid.0 - (a * sin + b * cos) / LAT, mid.1 + (a * cos - b * sin) / east(mid.0));
            if risk > most && x < w && y < h {
                (most, worst) = (risk, Some((x, y)));
            }
            RED.gamma_multiply((risk * 0.45).min(0.75) as f32)
        }).collect();
        g.cloud(nx, cell, &colors);
    }
    if let Some((c, wide)) = shown("circles") {
        (1..=6).for_each(|i| g.ring(own, (metres * i as f64 * k) as f32, wide, if ground.is_some() && o.on("map.land") { c } else { METAL }));
    }
    let mut named: Vec<P> = Vec::new();
    for r in extra.iter().flat_map(|e| &e.rings) {
        let (p, c) = (at(r.lat, r.lon), if r.inside { YELLOW } else { RED });
        let size = (r.far * k) as f32;
        // Huge circles far away would only cost time.
        if p.0 + size < 0.0 || p.1 + size < 0.0 || p.0 - size > w || p.1 - size > h {
            continue;
        }
        if extra.is_some_and(|e| e.heat.is_none()) {
            g.dot(p, size, c.gamma_multiply(0.07));
        }
        g.ring(p, size, 1.5, c.gamma_multiply(0.7));
        g.dot(p, 3.0, c);
        if size > 16.0 && named.iter().all(|q| (q.0 - p.0).abs() > 50.0 || (q.1 - p.1).abs() > 14.0) {
            named.push(p);
            g.text((p.0, p.1 - 6.0), Align2::CENTER_BOTTOM, r.name, 12.0 * z, false, if extra.is_some_and(|e| e.heat.is_some()) { Color32::WHITE } else { c });
        }
    }
    let list = if layers.is_some() && layers::get(o, "route", "show") == "Off" { vec![] } else { waypoints(s) };
    let next = s.facts.next.as_ref().map(|n| n.n);
    let planned = !list.is_empty() && !s.story.route(s.facts.t).is_empty();
    if planned {
        for p in list.windows(2) {
            let on = Some(p[1].n) == next;
            let done = next.is_some_and(|n| p[1].n < n);
            g.line(&[at(p[0].lat, p[0].lon), at(p[1].lat, p[1].lon)], if on { 3.0 } else { 2.0 }, if on { l.color } else { hex(0xc3c8d1).gamma_multiply(if done { 0.4 } else { 1.0 }) });
        }
    } else if let Some(n) = s.facts.next.as_ref().filter(|_| !list.is_empty()) {
        // One line in the main colour at a time.
        let planned = extra.is_some_and(|e| e.plan.is_some());
        g.line(&[own, at(n.lat, n.lon)], if planned { 1.5 } else { 3.0 }, if planned { DIM } else { l.color });
    }
    if o.on("map.path") && layers.is_none() {
        let mut line: Vec<P> = Vec::new();
        let mut before = f64::MIN;
        let path = &s.story.trip.path;
        let end = path.partition_point(|p| p.0 <= s.facts.t);
        // Thousands of points on a few hundred pixels: every fifth is plenty for the old part.
        for (i, p) in path[..end].iter().enumerate().filter(|(i, _)| i % 5 == 0 || end - i < 60) {
            if p.0 > before + 30.0 && i > 0 {
                g.line(&std::mem::take(&mut line), 2.5, BLUE);
            }
            before = p.0;
            line.push(at(p.1.lat, p.1.lon));
        }
        line.push(own);
        g.line(&line, 2.5, BLUE);
    }
    if o.on("map.sites") && extra.is_none() {
        for (code, side, p) in s.story.sites.iter() {
            let (x, y) = at(p.lat, p.lon);
            if here((x, y)) && Some(*side) != s.now.side {
                g.line(&[(x, y - 7.0), (x + 7.0, y + 5.0), (x - 7.0, y + 5.0), (x, y - 7.0)], 2.0, side_color(Some(*side)));
                g.text((x + 11.0, y), Align2::LEFT_CENTER, &code_name(o, 'g', code), 12.0 * z, false, side_color(Some(*side)));
            }
        }
    }
    if let Some(plan) = extra.and_then(|e| e.plan) {
        let way: Vec<P> = plan.way.iter().map(|p| at(p.0, p.1)).collect();
        if let ([a, .., b], true) = (&way[..], way.len() > 2) {
            let far = (b.0 - a.0).hypot(b.1 - a.1);
            // Dashes only up to a sensible number when zoomed in far.
            let n = (far / 12.0).clamp(1.0, 400.0) as i32;
            let on = |i: f32| (a.0 + (b.0 - a.0) * i / n as f32, a.1 + (b.1 - a.1) * i / n as f32);
            (0..n).for_each(|i| g.line(&[on(i as f32), on(i as f32 + 0.5)], 1.5, DIM));
        }
        g.line(&way, 7.0, BG);
        g.line(&way, 3.5, l.color);
        way.iter().skip(1).for_each(|p| g.dot(*p, 5.0, l.color));
        if let Some(p) = way.last() {
            g.ring(*p, 11.0, 2.5, l.color);
        }
    }
    let mut taken: Vec<Rect> = named.iter().map(|p| Rect::from_center_size((p.0, p.1 - 13.0).into(), (52.0, 16.0).into())).collect();
    taken.extend(list.iter().map(|q| at(q.lat, q.lon)).chain([own]).map(|p| Rect::from_center_size(p.into(), (18.0, 18.0).into())));
    // The scale in the corner.
    taken.push(Rect::from_min_max((8.0, h - 42.0).into(), (20.0 + (metres * k) as f32, h).into()));
    if o.on("map.others") && layers.is_none() {
        let mut seen: Vec<_> = s.facts.others.iter().map(|(name, side, p)| (at(p.lat, p.lon), name, side_color(Some(*side)), p.heading)).filter(|x| here(x.0)).collect();
        taken.extend(seen.iter().map(|x| x.0).map(|p| Rect::from_center_size(p.into(), (18.0, 18.0).into())));
        // Whoever is nearest gets a name first.
        let near = |p: P| (p.0 - own.0).hypot(p.1 - own.1);
        seen.sort_by(|a, b| near(a.0).total_cmp(&near(b.0)));
        for (q, name, c, heading) in seen {
            jet(g, q, (heading - turn) as f32, c, 0.85);
            let name: String = name.chars().take(18).collect();
            if let Some(p) = o.on("map.names").then(|| free(&mut taken, q, (g.width(&name, 12.0 * z, false), 14.0 * z), 13.0)).flatten() {
                g.text(p, Align2::LEFT_TOP, &name, 12.0 * z, false, c);
            }
        }
    }
    // Last, so towns only get the room that is left. In the file the important ones come first.
    if let Some(d) = ground.filter(|_| o.on("map.places")) {
        let most = match far { f if f > 250e3 => 2, f if f > 120e3 => 4, f if f > 60e3 => 7, _ => 20 };
        for q in d.land.spots.iter().filter(|q| if q.airfield { far < if q.rank == 0 { 250e3 } else { 110e3 } } else { q.rank <= most }) {
            let p = at(q.lat, q.lon);
            if p.0 < 0.0 || p.1 < 0.0 || p.0 > w || p.1 > h {
                continue;
            }
            let c = if q.airfield { hex(0xb9c2d0) } else { hex(0x8a92a0) };
            let Some(n) = free(&mut taken, p, (g.width(&q.name, 11.5 * z, false), 13.0 * z), 6.0) else { continue };
            if q.airfield {
                g.ring(p, 4.5, 1.3, c);
                g.line(&[(p.0 - 3.0, p.1 + 3.0), (p.0 + 3.0, p.1 - 3.0)], 1.6, c);
            } else {
                g.dot(p, 2.0, c);
            }
            g.text(n, Align2::LEFT_TOP, &q.name, 11.5 * z, false, c);
        }
    }
    if let Some(p) = worst {
        g.ring(p, 9.0, 2.0, Color32::WHITE);
        g.line(&[(p.0 - 4.0, p.1 - 4.0), (p.0 + 4.0, p.1 + 4.0)], 2.0, Color32::WHITE);
        g.line(&[(p.0 - 4.0, p.1 + 4.0), (p.0 + 4.0, p.1 - 4.0)], 2.0, Color32::WHITE);
        let wide = g.width("Riskiest here", 12.5, false) + 12.0;
        let (x, y) = (if p.0 + 16.0 + wide > w { p.0 - 16.0 - wide } else { p.0 + 16.0 }, p.1.clamp(12.0, h - 12.0));
        g.fill(x, y - 10.0, wide, 20.0, 5, DEEP);
        g.text((x + 6.0, y), Align2::LEFT_CENTER, "Riskiest here", 12.5, false, Color32::WHITE);
    }
    for q in &list {
        let p = at(q.lat, q.lon);
        let on = Some(q.n) == next || Some(q.n) == picked;
        g.dot(p, 11.0 * z, if on { l.color } else { DEEP });
        g.ring(p, 11.0 * z, 2.0, if on { l.color } else { Color32::WHITE });
        g.text(p, Align2::CENTER_CENTER, &q.n.to_string(), 12.5 * z, true, if on { BG } else { Color32::WHITE });
    }
    if let Some(t) = layers {
        crate::atlas::draw(g, t, o, l, turn, k, &at, &mut taken);
    } else {
        jet(g, own, (me.heading - turn) as f32, Color32::WHITE, 1.35 * z);
    }
    if let (true, Some(wind)) = (o.on("map.wind"), s.facts.wind.filter(|w| w[0].hypot(w[1]) > 0.5)) {
        g.fill(w - 84.0, 12.0, 72.0, 88.0, 8, DEEP);
        let a = (wind[1].atan2(wind[0]) - turn) as f32;
        let on = |x: f32, y: f32| (w - 48.0 + x * a.cos() - y * a.sin(), 46.0 + x * a.sin() + y * a.cos());
        g.line(&[on(0.0, 18.0), on(0.0, -18.0)], 3.0, Color32::WHITE);
        g.line(&[on(-7.0, -10.0), on(0.0, -18.0), on(7.0, -10.0)], 3.0, Color32::WHITE);
        g.text((w - 48.0, 86.0), Align2::CENTER_CENTER, "Wind", 12.5, false, INK);
    }
    let long = (metres * k) as f32;
    g.fill(14.0, h - 15.0, long, 3.0, 0, Color32::WHITE);
    g.text((14.0, h - 20.0), Align2::LEFT_BOTTOM, &format!("{step} {}", if l.metric { "km" } else { "nm" }), 12.5, false, Color32::WHITE);
}

fn height(m: f64, metric: bool) -> String {
    if m == 0.0 { "0".into() } else if metric { format!("{:.0} km", m / 1000.0) } else { format!("{:.0}k ft", m * 3.28084 / 1000.0) }
}

/// Height along the plan, or without a plan over the time flown, with the ground that was below.
pub fn profile(g: &Pic, s: &Scene, l: &Look) {
    let (w, h) = (g.w, g.h);
    let (plan, path, t) = (s.story.route(s.facts.t), &s.story.trip.path, s.facts.t);
    let shown = &path[..path.partition_point(|p| p.0 <= t)];
    let Some(me) = s.now.me else { return g.note("You are not in an aircraft.") };
    let top = plan.iter().map(|p| p.alt).chain(shown.iter().map(|p| p.1.alt)).fold(3000.0, f64::max) * 1.1;
    let unit = if l.metric { 1000.0 } else { 304.8 };
    let step = [1.0, 2.0, 5.0, 10.0, 15.0, 20.0, 30.0].into_iter().map(|k| k * unit).find(|k| top / k < 3.0).unwrap_or(15000.0);
    let y = |v: f64| h - 17.0 - (v.max(0.0) / top) as f32 * (h - 24.0);
    for i in 0..=(top / step) as i32 {
        let v = i as f64 * step;
        g.text((0.0, y(v)), Align2::LEFT_CENTER, &height(v, l.metric), 12.0, false, DIM);
        g.line(&[(48.0, y(v)), (w, y(v))], 1.0, LINE);
    }
    if plan.len() > 1 {
        let leg = |a: &Waypoint, b: &Waypoint| ((b.lat - a.lat) * LAT).hypot((b.lon - a.lon) * east(a.lat));
        let mut far = vec![0.0];
        plan.windows(2).for_each(|p| far.push(far[far.len() - 1] + leg(&p[0], &p[1])));
        let x = |d: f64| 48.0 + (d / far[far.len() - 1].max(1.0)) as f32 * (w - 58.0);
        g.line(&plan.iter().zip(&far).map(|(p, d)| (x(*d), y(p.alt))).collect::<Vec<_>>(), 2.0, hex(0xc3c8d1));
        let next = s.facts.next.as_ref().map(|n| n.n);
        for (p, d) in plan.iter().zip(&far) {
            g.text((x(*d).clamp(54.0, w - 6.0), h), Align2::CENTER_BOTTOM, &p.n.to_string(), 12.0, false, if Some(p.n) == next { l.color } else { DIM });
        }
        if let Some(i) = plan.iter().position(|p| Some(p.n) == next).filter(|i| *i > 0) {
            let (a, b) = (&plan[i - 1], &plan[i]);
            let (n, e) = ((b.lat - a.lat) * LAT, (b.lon - a.lon) * east(a.lat));
            let along = (((me.lat - a.lat) * LAT * n + (me.lon - a.lon) * east(a.lat) * e) / n.hypot(e).max(1.0)).clamp(0.0, n.hypot(e));
            let at = x(far[i - 1] + along);
            g.line(&[(at, 0.0), (at, h - 15.0)], 2.0, l.color);
            g.dot((at, y(me.alt)), 5.5, l.color);
        }
        return;
    }
    let from = shown.first().map_or(t, |p| p.0);
    let x = |q: f64| 48.0 + ((q - from) / (t - from).max(60.0)) as f32 * (w - 58.0);
    let thin = shown.len() / 400 + 1;
    let few: Vec<_> = shown.iter().step_by(thin).collect();
    for p in few.windows(2) {
        if let (Some(a), Some(b), true) = (p[0].2, p[1].2, p[1].0 - p[0].0 < 30.0 + thin as f64) {
            g.shape(&[(x(p[0].0), y(a)), (x(p[1].0), y(b)), (x(p[1].0), y(0.0)), (x(p[0].0), y(0.0))], hex(0x4a4f59));
            g.line(&[(x(p[0].0), y(p[0].1.alt)), (x(p[1].0), y(p[1].1.alt))], 2.0, hex(0xc3c8d1));
        }
    }
    g.dot((x(t), y(me.alt)), 5.5, l.color);
    for (q, a) in [(from, Align2::LEFT_BOTTOM), (t, Align2::RIGHT_BOTTOM)] {
        g.text((if q == from { 48.0 } else { x(t).max(130.0) }, h), a, &show("clock", q - s.start, false).0, 12.0, false, DIM);
    }
}

pub fn mode_at<'a>(s: &'a Scene) -> Option<&'a Mode> {
    let m = &s.story.trip.modes;
    m[..m.partition_point(|m| m.0 <= s.facts.t)].last().map(|m| &m.1)
}

pub fn autopilot(g: &Pic, s: &Scene, l: &Look) {
    let (w, h) = (g.w, g.h);
    let z = (w / 640.0).min(h / 420.0).clamp(0.7, 1.5);
    let mode = mode_at(s);
    let (title, c) = match mode.and_then(|m| m.auto.as_deref()) { None => ("Not shared", DIM), Some("") => ("Off", DIM), Some(m) => (m, l.color) };
    if s.now.me.is_none() {
        return g.note("You are not in an aircraft.");
    }
    let mut size = 34.0 * z;
    while size > 12.0 && g.width(title, size, true) > w {
        size -= 1.0;
    }
    g.text((0.0, 20.0 * z), Align2::LEFT_CENTER, title, size, true, c);
    let on = !matches!(mode.and_then(|m| m.auto.as_deref()), None | Some(""));
    let small = 12.5 * z;
    let below = match mode { None => "This aircraft does not share its autopilot.".into(), Some(m) => { let a = m.thrust.map(|t| format!("Auto throttle {}", if t { "on" } else { "off" })); if on { a.unwrap_or_default() } else { format!("You are flying by hand{}", a.map_or(String::new(), |a| format!(". {a}"))) } } };
    g.text((0.0, 50.0 * z), Align2::LEFT_CENTER, &below, small, false, DIM);
    let f = |k: &str| s.facts.get(k);
    let want = s.facts.want.filter(|_| on);
    let ask = |i: usize| want.map(|w| w[i]).filter(|v| v.is_finite());
    let thrust = mode.is_some_and(|m| m.thrust == Some(true));
    let mut rows = vec![("Altitude", "alt", f("alt"), ask(4), 600.0), ("Speed", "ias", f("ias"), ask(2).filter(|_| thrust), 50.0), ("Climb", "climb", f("climb"), ask(3), 50.0), ("Bank", "bank", f("bank"), ask(0).map(f64::to_degrees), 45.0), ("Pitch", "pitch", f("pitch"), ask(1).map(f64::to_degrees), 20.0)];
    if let Some(head) = mode.and_then(|m| m.heading) {
        rows.insert(0, ("Heading", "hdg", f("hdg"), Some(head), 30.0));
    }
    let (y0, wide) = (88.0 * z, w > 430.0);
    let tall = (86.0 * z).min((h - y0) / rows.len() as f32);
    let (c1, c2, b0, b1) = if wide { (w * 0.2, w * 0.38, w * 0.58, w - 4.0) } else { (w * 0.3, w * 0.66, 0.0, 0.0) };
    for (x, t) in [(c1, "Now"), (c2, "Target")] {
        g.text((x, y0 - 8.0), Align2::LEFT_CENTER, t, small, false, DIM);
    }
    let mid = (b0 + b1) / 2.0;
    if wide {
        g.text((mid, y0 - 8.0), Align2::CENTER_CENTER, "Difference", small, false, DIM);
    }
    let text = |key: &str, v: Option<f64>| v.map_or("None".into(), |v| { let (a, b) = show(key, v, l.metric); if b == "°" { a + b } else { format!("{a} {b}") } });
    for (i, (name, key, now, want, full)) in rows.iter().enumerate() {
        let y = y0 + (i as f32 + 0.55) * tall;
        g.line(&[(0.0, y0 + i as f32 * tall + 3.0), (w, y0 + i as f32 * tall + 3.0)], 1.0, LINE);
        g.text((0.0, y), Align2::LEFT_CENTER, name, small, false, DIM);
        g.text((c1, y), Align2::LEFT_CENTER, &text(key, *now), 17.0 * z, true, INK);
        g.text((c2, y), Align2::LEFT_CENTER, &text(key, *want), 17.0 * z, true, if want.is_some() { l.color } else { hex(0x7a828f) });
        if !wide {
            continue;
        }
        g.fill(b0, y - 4.0, b1 - b0, 8.0, 0, METAL);
        if let (Some(a), Some(b)) = (now, want) {
            let d = if *key == "hdg" { (a - b + 540.0).rem_euclid(360.0) - 180.0 } else { a - b };
            let d = (d / full).clamp(-1.0, 1.0) as f32 * (b1 - b0) / 2.0;
            g.fill(mid.min(mid + d), y - 4.0, d.abs(), 8.0, 0, if d.abs() > (b1 - b0) * 0.25 { YELLOW } else { l.color });
        }
        g.fill(mid - 1.0, y - 9.0, 2.0, 18.0, 0, Color32::WHITE);
    }
}

/// When the autopilot and each mode was on, over the whole flight.
pub fn modes(g: &Pic, s: &Scene, end: f64, l: &Look) {
    let (w, h, left) = (g.w, g.h, 92.0);
    let list = &s.story.trip.modes;
    if list.is_empty() {
        return g.note("This aircraft does not share its modes.");
    }
    let x = |t: f64| left + ((t - s.start) / (end - s.start).max(1.0)).clamp(0.0, 1.0) as f32 * (w - left);
    let tall = h / 3.0;
    type Say = fn(&Mode) -> String;
    let rows: [(&str, Say, Color32); 3] = [("Autopilot", |m| m.auto.clone().unwrap_or_default(), l.color), ("Auto throttle", |m| if m.thrust == Some(true) { "On".into() } else { String::new() }, l.color), ("Aircraft mode", |m| m.master.clone(), hex(0x5c6472))];
    for (i, (name, say, c)) in rows.into_iter().enumerate() {
        let (y, th) = (i as f32 * tall + 3.0, tall - 7.0);
        g.text((0.0, y + th / 2.0), Align2::LEFT_CENTER, name, 12.0, false, DIM);
        let mut k = 0;
        while k < list.len() {
            let text = say(&list[k].1);
            let mut n = k + 1;
            while n < list.len() && say(&list[n].1) == text {
                n += 1;
            }
            let (a, b) = (x(list[k].0), list.get(n).map_or(x(end), |m| x(m.0)));
            let ink = if c == l.color { BG } else { Color32::WHITE };
            g.fill(a, y, (b - a - 2.0).max(1.0), th, if text.is_empty() { 0 } else { 4 }, if text.is_empty() { hex(0x1b1e24) } else { c });
            if !text.is_empty() && g.width(&text, 12.0, false) < b - a - 14.0 {
                g.text((a + 7.0, y + th / 2.0), Align2::LEFT_CENTER, &text, 12.0, false, ink);
            }
            k = n;
        }
    }
    g.fill(x(s.facts.t).clamp(left, w - 2.0) - 1.0, 0.0, 2.0, h, 0, Color32::WHITE);
}

/// One landing from the side, or from above.
pub fn landing(g: &Pic, m: &Landing, above: bool, l: &Look) {
    let (w, h) = (g.w, g.h);
    let unit = if l.metric { 1000.0 } else { NM };
    let far = m.path.first().map_or(0.0, |p| p.0).clamp(1500.0, 8000.0);
    let (rw, base) = (w * 0.13, if above { (h - 18.0) / 2.0 } else { h - 30.0 });
    let x0 = w - rw - 8.0;
    let x = |d: f64| if d >= 0.0 { 8.0 + ((far - d) / far) as f32 * (x0 - 8.0) } else { x0 + (-d / 1200.0).min(1.0) as f32 * rw };
    let steep = slope(m.carrier).to_radians().tan();
    // From above the same scale as the band: a few degrees each way.
    let (amp, tall) = ((h - 60.0) as f64, far * steep);
    let y = |up: f64, right: f64| if above { base + (right / tall * amp / 1.6) as f32 } else { base - (up / tall * amp * 0.86) as f32 };
    let (a, b) = if above { ((y(0.0, -far * 0.035), y(0.0, far * 0.035)), (base - 3.0, base + 3.0)) } else { ((y(far * steep * 1.23, 0.0), y(far * steep * 0.77, 0.0)), (base - 3.0, base)) };
    g.shape(&[(x(far), a.0), (x0, b.0), (x0, b.1), (x(far), a.1)], l.color.gamma_multiply(0.1));
    if above {
        g.fill(x0, base - 11.0, rw, 22.0, 0, hex(0x9aa1ad));
        (0..6).for_each(|i| g.fill(x0 + 12.0 + i as f32 * rw / 6.5, base - 1.0, rw / 14.0, 2.0, 0, BG));
    } else {
        g.fill(0.0, base + 1.0, w, 2.0, 0, LINE);
        g.fill(x0, base, rw, 5.0, 0, hex(0x9aa1ad));
    }
    let (from, to) = ((x(far), y(far * steep, 0.0)), (x0, base));
    for i in (0..60).step_by(2) {
        let at = |k: f32| (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
        g.line(&[at(i as f32 / 60.0), at((i + 1) as f32 / 60.0)], 2.0, l.color);
    }
    let line: Vec<P> = m.path.iter().filter(|p| p.0 <= far && p.0 > -1200.0).map(|p| (x(p.0), y(p.1, p.2).clamp(4.0, if above { h - 22.0 } else { base - 1.0 }))).collect();
    g.line(&line, 2.6, Color32::WHITE);
    let touch = m.path.iter().min_by(|a, b| a.0.abs().total_cmp(&b.0.abs())).map_or(0.0, |p| p.2);
    g.dot((x0, if above { y(0.0, touch) } else { base - 2.0 }), 5.0, Color32::WHITE);
    let step = if far / unit > 5.0 { 2.0 } else { 1.0 };
    let mut d = step;
    while d * unit < far * 0.95 {
        g.text((x(d * unit), h), Align2::CENTER_BOTTOM, &format!("{d} {}", if l.metric { "km" } else { "nm" }), 12.0, false, DIM);
        d += step;
    }
    g.text((x0 + rw / 2.0, h), Align2::CENTER_BOTTOM, if m.carrier { "Deck" } else { "Runway" }, 12.0, false, DIM);
    for (i, (c, name)) in [(Color32::WHITE, "You"), (l.color, "Ideal")].into_iter().enumerate() {
        let x = w - 170.0 + i as f32 * 78.0;
        g.fill(x, 6.0, 18.0, 3.0, 0, c);
        g.text((x + 26.0, 7.5), Align2::LEFT_CENTER, name, 12.0, false, INK);
    }
}

/// Bearing in degrees, metres, seconds and metres off to the right of the leg for any waypoint.
pub fn way_to(f: &Facts, me: &Pose, list: &[Waypoint], n: i32) -> Option<(f64, f64, Option<f64>, Option<f64>)> {
    let i = list.iter().position(|w| w.n == n)?;
    let from = |a: (f64, f64), b: (f64, f64)| ((b.0 - a.0) * LAT, (b.1 - a.1) * east(a.0));
    let (w, own) = ((list[i].lat, list[i].lon), (me.lat, me.lon));
    let d = from(own, w);
    let far = d.0.hypot(d.1);
    let off = i.checked_sub(1).filter(|_| list[i].alt != 0.0 || list[i].speed != 0.0).map(|i| {
        let q = (list[i].lat, list[i].lon);
        let (leg, at) = (from(q, w), from(q, own));
        (leg.0 * at.1 - leg.1 * at.0) / leg.0.hypot(leg.1).max(1.0)
    });
    Some((d.1.atan2(d.0).to_degrees().rem_euclid(360.0), far, f.get("tas").filter(|v| *v > 20.0).map(|v| far / v), off))
}

pub fn action(a: &str) -> &str {
    match a.to_uppercase().replace('_', "").as_str() { "TAKEOFF" => "Takeoff", "LANDING" => "Landing", "ATTACKPOINT" => "Target", "TURNPOINT" | "TURNINGPOINT" => "Turn point", _ => "Waypoint" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_never_cover_each_other() {
        let mut taken = Vec::new();
        let got = (0..12).filter(|i| free(&mut taken, (100.0 + *i as f32, 100.0), (80.0, 14.0), 13.0).is_some()).count();
        assert!((4..12).contains(&got) && got == taken.len(), "{got}");
        assert!(taken.iter().enumerate().all(|(i, a)| taken[..i].iter().all(|b| !a.intersects(*b))));
    }
}
