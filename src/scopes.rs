//! The cockpit pictures: radar warning, radar, weapons, aircraft, and the DCS screens drawn again.
use crate::kit::*;
use eframe::egui::{self, epaint::TextShape, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use sortiescope::facts::thousands;
use sortiescope::flight::Side;
use sortiescope::now::{Contact, Kind, Now, CODES, KT, NM};
use sortiescope::screens::Page;
use sortiescope::settings::Opts;

pub const GRID: Color32 = hex(0x343842);
pub const METAL: Color32 = hex(0x262a32);

/// What a picture is drawn with.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub color: Color32,
    /// Text size from the settings.
    pub text: f32,
    pub metric: bool,
}

impl Look {
    /// `page` is "" for the Sensors page or "mfd." for the MFD page.
    pub fn of(o: &Opts, page: &str) -> Self {
        Self {
            color: match o.get(&format!("{page}color")) { "Green" => hex(0x4be38a), "Blue" => BLUE, "White" => Color32::WHITE, _ => LIME },
            text: match o.get(&format!("{page}text")) { "Small" => 0.86, "Large" => 1.25, _ => 1.0 },
            metric: o.get("units") == "Metric",
        }
    }
    pub fn far(&self, m: f64) -> String {
        let v = if self.metric { m / 1000.0 } else { m / NM };
        format!("{} {}", if v < 9.95 { format!("{v:.1}") } else { format!("{v:.0}") }, if self.metric { "km" } else { "nm" })
    }
    pub fn high(&self, m: f64) -> String {
        if self.metric { format!("{:.1} km", m / 1000.0) } else { format!("{:.0}k ft", m * 3.28084 / 1000.0) }
    }
    pub fn fast(&self, v: f64) -> String {
        if self.metric { format!("{:.0} km/h", v * 3.6) } else { format!("{:.0} kt", v / KT) }
    }
    pub fn weight(&self, lb: f64) -> String {
        if self.metric { format!("{} kg", thousands(lb * 0.453592)) } else { format!("{} lb", thousands((lb / 10.0).round() * 10.0)) }
    }
}

/// A place to draw on, in its own coordinates, that can be turned and dimmed for a cockpit panel.
pub struct Pic<'a> {
    p: &'a Painter,
    r: Rect,
    turn: u32,
    light: f32,
    pub w: f32,
    pub h: f32,
    /// Size of text and symbols.
    pub z: f32,
}

pub type P = (f32, f32);

impl<'a> Pic<'a> {
    pub fn new(p: &'a Painter, r: Rect, turn: u32, light: f32, text: f32) -> Self {
        let turn = turn % 4;
        let (w, h) = if turn % 2 == 1 { (r.height(), r.width()) } else { (r.width(), r.height()) };
        Self { p, r, turn, light, w, h, z: text * (w.min(h) / 380.0).clamp(0.95, 1.6) }
    }
    /// A smaller place on this one.
    pub fn part(&self, x: f32, y: f32, w: f32, h: f32) -> Self {
        let mut p = Self::new(self.p, self.rect(x, y, w, h), self.turn, self.light, 1.0);
        p.z = self.z;
        p
    }
    pub fn at(&self, (x, y): P) -> Pos2 {
        let (x, y) = (x - self.w / 2.0, y - self.h / 2.0);
        let v = match self.turn { 1 => (-y, x), 2 => (-x, -y), 3 => (y, -x), _ => (x, y) };
        self.r.center() + Vec2::new(v.0, v.1)
    }
    pub fn c(&self, c: Color32) -> Color32 {
        let [r, g, b, a] = c.to_array();
        let k = |v: u8| (v as f32 * self.light).min(255.0) as u8;
        Color32::from_rgba_premultiplied(k(r), k(g), k(b), a)
    }
    pub fn line(&self, pts: &[P], w: f32, c: Color32) {
        self.p.line(pts.iter().map(|p| self.at(*p)).collect(), Stroke::new(w, self.c(c)));
    }
    pub fn ring(&self, at: P, r: f32, w: f32, c: Color32) {
        self.p.circle_stroke(self.at(at), r, Stroke::new(w, self.c(c)));
    }
    pub fn dot(&self, at: P, r: f32, c: Color32) {
        self.p.circle_filled(self.at(at), r, self.c(c));
    }
    pub fn arc(&self, at: P, r: f32, from: f32, to: f32, w: f32, c: Color32) {
        let n = 40;
        let pts: Vec<P> = (0..=n).map(|i| { let a = from + (to - from) * i as f32 / n as f32; (at.0 + a.sin() * r, at.1 - a.cos() * r) }).collect();
        self.line(&pts, w, c);
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_two_pos(self.at((x, y)), self.at((x + w, y + h)))
    }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, round: u8, c: Color32) {
        self.p.rect_filled(self.rect(x, y, w, h), round, self.c(c));
    }
    pub fn frame(&self, x: f32, y: f32, w: f32, h: f32, line: f32, c: Color32) {
        self.p.rect_stroke(self.rect(x, y, w, h), 0, Stroke::new(line, self.c(c)), StrokeKind::Middle);
    }
    /// Convex pieces that touch, without seams between them.
    pub fn shape(&self, pts: &[P], c: Color32) {
        let mut m = egui::Mesh::default();
        pts.iter().for_each(|p| m.colored_vertex(self.at(*p), self.c(c)));
        (2..pts.len() as u32).for_each(|i| m.add_triangle(0, i - 1, i));
        self.p.add(Shape::mesh(m));
    }
    pub fn ctx(&self) -> &egui::Context {
        self.p.ctx()
    }
    /// A picture between four corners: top left, top right, bottom right, bottom left.
    pub fn image(&self, id: egui::TextureId, corners: [P; 4]) {
        let mut m = egui::Mesh::with_texture(id);
        for (p, uv) in corners.into_iter().zip([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]) {
            m.vertices.push(egui::epaint::Vertex { pos: self.at(p), uv: uv.into(), color: self.c(Color32::WHITE) });
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        self.p.add(Shape::mesh(m));
    }
    /// Squares of a grid that starts in the corner, coloured by their corners.
    pub fn cloud(&self, across: usize, cell: f32, colors: &[Color32]) {
        let mut m = egui::Mesh::default();
        for (i, c) in colors.iter().enumerate() {
            m.colored_vertex(self.at(((i % across) as f32 * cell, (i / across) as f32 * cell)), self.c(*c));
        }
        for i in (0..colors.len().saturating_sub(across)).filter(|i| i % across + 1 < across) {
            let four = [i, i + 1, i + across, i + across + 1];
            if four.iter().any(|j| colors[*j].a() > 0) {
                let [a, b, c, d] = four.map(|j| j as u32);
                m.add_triangle(a, b, c);
                m.add_triangle(b, c, d);
            }
        }
        self.p.add(Shape::mesh(m));
    }
    pub fn lay(&self, s: &str, size: f32, bold: bool, c: Color32) -> std::sync::Arc<egui::Galley> {
        self.p.layout_no_wrap(s.into(), FontId::new(size, FontFamily::Name(if bold { "big" } else { "semi" }.into())), self.c(c))
    }
    pub fn width(&self, s: &str, size: f32, bold: bool) -> f32 {
        self.lay(s, size, bold, INK).size().x
    }
    /// `at` is where `align` of the text goes.
    pub fn text(&self, at: P, align: Align2, s: &str, size: f32, bold: bool, c: Color32) {
        let g = self.lay(s, size, bold, c);
        let r = align.anchor_size(egui::pos2(at.0, at.1), g.size());
        self.p.add(TextShape::new(self.at((r.min.x, r.min.y)), g, INK).with_angle(self.turn as f32 * std::f32::consts::FRAC_PI_2));
    }
    pub fn small(&self, at: P, align: Align2, s: &str, c: Color32) {
        self.text(at, align, s, 12.0 * self.z, false, c);
    }
    pub fn big(&self, at: P, align: Align2, s: &str, c: Color32) {
        self.text(at, align, s, 15.0 * self.z, true, c);
    }
    pub fn note(&self, s: &str) {
        let g = self.p.layout(s.into(), FontId::new(13.0, FontFamily::Proportional), self.c(DIM), self.w * 0.8);
        let size = g.size();
        self.p.add(TextShape::new(self.at(((self.w - size.x) / 2.0, (self.h - size.y) / 2.0)), g, DIM).with_angle(self.turn as f32 * std::f32::consts::FRAC_PI_2));
    }
}

pub fn code_name(o: &Opts, place: char, code: &str) -> String {
    if code == "?" {
        return "Unknown radar".into();
    }
    let own = o.get(&format!("name.{place}{code}"));
    if !own.is_empty() {
        return own.into();
    }
    CODES.iter().find(|c| c.0 == code && c.2 == place).map_or(code, |c| c.1).into()
}

/// Radars that pass the user's filters, worst first.
pub fn threats<'n>(n: &'n Now, o: &Opts) -> Vec<&'n sortiescope::now::Threat> {
    let on = |k: Kind| o.on(match k { Kind::Launch => "rwr.launch", Kind::Lock => "rwr.lock", Kind::Scan => "rwr.scan" });
    // Something that aims at you is shown even when it is a friend.
    n.threats.iter().filter(|t| on(t.kind) && (o.on("rwr.land") || t.place == 'a') && (o.on("rwr.friends") || !t.friend || t.kind != Kind::Scan)).take(o.num("rwr.most") as usize).collect()
}

/// What a picture says in its corner.
pub type Say = (String, Color32);

pub fn rwr_say(n: &Now, o: &Opts, l: &Look) -> Say {
    let list = threats(n, o);
    let Some(t) = list.first() else { return if n.rwr_on { ("Clear".into(), l.color) } else { ("No signal".into(), DIM) } };
    let what = match t.kind { Kind::Launch => "launched at you", Kind::Lock => "locked you", Kind::Scan => "searching" };
    let hour = t.az.map(|a| match (a.to_degrees().rem_euclid(360.0) / 30.0).round() as i32 % 12 { 0 => 12, h => h }).map_or(String::new(), |h| format!(", {h} o'clock"));
    (format!("{} {what}{hour}", code_name(o, t.place, &t.code)), match t.kind { Kind::Launch => RED, Kind::Lock => YELLOW, Kind::Scan => INK })
}

pub fn rwr(g: &Pic, n: &Now, o: &Opts, l: &Look) {
    if n.me.is_none() || !n.rwr_on {
        return g.note(if n.me.is_none() { "You are not in an aircraft." } else { "The radar warning is off, or this aircraft does not share it." });
    }
    let z = g.z;
    let list = threats(n, o);
    let unplaced: Vec<_> = list.iter().filter(|t| t.az.is_none()).collect();
    // Codes without a direction go below the circle, never at a made-up place in it.
    let mut chips: Vec<(String, String, Kind, bool, usize)> = Vec::new();
    for t in &unplaced {
        match chips.iter_mut().find(|c| c.0 == t.code && c.2 == t.kind) {
            Some(c) => c.4 += 1,
            None => chips.push((t.code.clone(), code_name(o, t.place, &t.code), t.kind, t.friend, 1)),
        }
    }
    let label = |c: &(String, String, Kind, bool, usize)| format!("{}{}", if c.1 == c.0 || o.get("rwr.text") == "Code" { String::new() } else { c.1.clone() }, if c.4 > 1 { format!(" x{}", c.4) } else { String::new() });
    let (mut rows, mut x) = (vec![vec![]], 0.0);
    for c in &chips {
        let w = g.width(&c.0, 15.0 * z, true) + 6.0 * z + g.width(&label(c), 12.0 * z, false) + 20.0 * z;
        if x + w > g.w - 16.0 && x > 0.0 {
            rows.push(vec![]);
            x = 0.0;
        }
        rows.last_mut().unwrap().push((c, x, w));
        x += w;
    }
    let tray = if chips.is_empty() { 0.0 } else { 30.0 * z + rows.len() as f32 * 24.0 * z };
    let h = g.h - tray;
    let (cx, cy) = (g.w / 2.0, h / 2.0);
    let r = (g.w.min(h) / 2.0 - if o.on("rwr.clock") { 22.0 * z } else { 8.0 }).max(20.0);
    let spin = if o.on("rwr.north") { n.me.map_or(0.0, |m| m.heading as f32) } else { 0.0 };
    let on = |a: f32, d: f32| (cx + a.sin() * d, cy - a.cos() * d);
    for k in if o.on("rwr.rings") { &[1.0, 0.66, 0.33][..] } else { &[1.0] } {
        g.ring((cx, cy), r * k, 1.5, GRID);
    }
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::PI / 6.0 + spin;
        g.line(&[on(a, r), on(a, r * if i % 3 == 0 { 0.88 } else { 0.95 })], 1.5, GRID);
        if o.on("rwr.clock") {
            g.small(on(a, r + 12.0 * z), Align2::CENTER_CENTER, &if i == 0 { 12 } else { i }.to_string(), DIM);
        }
    }
    let plane = |x: f32, y: f32| { let (s, c) = spin.sin_cos(); (cx + (x * c - y * s) * z, cy + (x * s + y * c) * z) };
    for l in [[(0.0, -10.0), (0.0, 9.0)], [(-9.0, 0.0), (9.0, 0.0)], [(-4.0, 8.0), (4.0, 8.0)]] {
        g.line(&l.map(|p| plane(p.0, p.1)), 2.0, Color32::WHITE);
    }
    let u = z * o.num("rwr.size") / 100.0;
    let r0 = 16.0 * u;
    let mut done = vec![[cx - 11.0 * z, cy - 11.0 * z, cx + 11.0 * z, cy + 11.0 * z]];
    for (i, t) in list.iter().filter(|t| t.az.is_some()).enumerate() {
        let a = t.az.unwrap_or(0.0) as f32 + spin;
        // Without a strength every radar sits on one ring, and one that locked you further in.
        let power = t.power.unwrap_or(if t.kind == Kind::Scan { 0.35 } else { 0.7 }).clamp(0.0, 1.0) as f32;
        let d0 = r * (0.26 + 0.6 * (1.0 - power));
        let name = code_name(o, t.place, &t.code);
        let (has_c, has_n) = (o.get("rwr.text") != "Name", o.get("rwr.text") != "Code" && name != t.code || o.get("rwr.text") == "Name");
        let tw = if has_n { g.width(&name, 12.0 * u, false) / 2.0 + 3.0 } else { 0.0 };
        // Move along the bearing first, so the direction stays true.
        let (mut best, mut least) = (((cx, cy), [0.0; 4]), f32::MAX);
        'find: for da in [0.0f32, 0.1, -0.1, 0.22, -0.22, 0.36, -0.36] {
            for dd in [0.0f32, 0.5, -0.5, 1.0, -1.0, 1.5, -1.5, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0] {
                let d = (d0 + dd * r0 * 2.1).clamp(r * 0.2, r * 0.94);
                let p = on(a + da, d);
                let side = tw.max(r0 + 6.0);
                let (x, y) = (p.0.clamp(side, (g.w - side).max(side)), p.1.clamp(r0 + 6.0, (h - r0 - 6.0 - if has_n && has_c { 14.0 * u } else { 0.0 }).max(r0 + 6.0)));
                let half = (r0 + 3.0).max(tw);
                let b = [x - half, y - if has_c { r0 + 3.0 } else { 10.0 * u }, x + half, y + if !has_c { 10.0 * u } else if has_n { r0 + 19.0 * u } else { r0 + 3.0 }];
                let over: f32 = done.iter().map(|q: &[f32; 4]| (b[2].min(q[2]) - b[0].max(q[0])).max(0.0) * (b[3].min(q[3]) - b[1].max(q[1])).max(0.0)).sum();
                if over < least {
                    (best, least) = (((x, y), b), over);
                }
                if over == 0.0 {
                    break 'find;
                }
            }
        }
        let ((x, y), b) = best;
        let labelled = has_n && (!has_c || least == 0.0); // no room: the code alone
        done.push(if labelled { b } else { [x - r0 - 3.0, y - r0 - 3.0, x + r0 + 3.0, y + r0 + 3.0] });
        let c = color(t.kind, t.friend, l);
        if o.on("rwr.line") && i == 0 && t.kind != Kind::Scan {
            let len = (x - cx).hypot(y - cy);
            let (f, f2) = (14.0 * z / len, 1.0 - (r0 + 8.0 * u) / len);
            if f2 > f {
                g.line(&[(cx + (x - cx) * f, cy + (y - cy) * f), (cx + (x - cx) * f2, cy + (y - cy) * f2)], 2.0, c.gamma_multiply(0.55));
            }
        }
        if has_c {
            g.dot((x, y), r0, DEEP);
            if t.kind != Kind::Scan {
                g.ring((x, y), r0, 2.0, c);
            }
            if t.kind == Kind::Launch {
                g.ring((x, y), r0 + 5.0 * u, 2.0, c);
            }
            g.text((x, y), Align2::CENTER_CENTER, &t.code, 15.0 * u, true, c);
            if t.place == 'a' {
                g.line(&[(x - 5.0 * u, y - 9.0 * u), (x, y - 13.0 * u), (x + 5.0 * u, y - 9.0 * u)], 2.0, c);
            }
            if labelled {
                g.text((x, y + r0 + if t.kind == Kind::Launch { 13.0 } else { 9.0 } * u), Align2::CENTER_CENTER, &name, 12.0 * u, false, c);
            }
        } else {
            g.fill(x - tw - 3.0, y - 10.0 * u, tw * 2.0 + 6.0, 20.0 * u, 2, DEEP);
            if t.kind != Kind::Scan {
                g.frame(x - tw - 3.0, y - 10.0 * u, tw * 2.0 + 6.0, 20.0 * u, 2.0, c);
            }
            g.text((x, y), Align2::CENTER_CENTER, &name, 12.0 * u, false, c);
        }
    }
    if !chips.is_empty() {
        g.small((8.0, h + 14.0 * z), Align2::LEFT_CENTER, "Direction not given", DIM);
        for (i, row) in rows.iter().enumerate() {
            for (c, x, _) in row {
                let (y, k) = (h + 38.0 * z + i as f32 * 24.0 * z, color(c.2, c.3, l));
                let w = g.width(&c.0, 15.0 * z, true);
                g.big((8.0 + x, y), Align2::LEFT_CENTER, &c.0, k);
                g.small((8.0 + x + w + 6.0 * z, y + 1.0), Align2::LEFT_CENTER, &label(c), DIM);
            }
        }
    }
}

fn color(k: Kind, friend: bool, l: &Look) -> Color32 {
    match k { Kind::Launch => RED, Kind::Lock => YELLOW, _ if friend => BLUE, _ if l.color == LIME => INK, _ => l.color }
}

pub fn radar_say(n: &Now, l: &Look) -> Say {
    let found = n.contacts.iter().filter(|c| !c.link).count();
    match n.locked() {
        Some(c) if c.name.is_empty() => ("Locked, can't tell which".into(), l.color),
        Some(c) => (format!("Locked, {}{}", if c.side.is_some() && c.side == friend(n) { "friendly " } else { "" }, c.name), if c.side == friend(n) { BLUE } else { l.color }),
        None if found > 0 => (format!("{found} found"), DIM),
        None => (if n.radar_mode.is_empty() { "No lock".into() } else { format!("{}, no lock", n.radar_mode) }, DIM),
    }
}

/// The own side. Datalink and locks carry a side, so it is needed to tell friend from foe.
fn friend(n: &Now) -> Option<Side> {
    n.side
}

pub fn radar(g: &Pic, n: &Now, o: &Opts, l: &Look) {
    if n.me.is_none() {
        return g.note("You are not in an aircraft.");
    }
    let z = g.z;
    let (fan, wide) = (o.get("radar.view") == "Fan", o.num("radar.width"));
    let readout = o.on("radar.readout");
    let all: Vec<&Contact> = n.contacts.iter().filter(|c| (c.az.to_degrees().abs() as f32) <= wide && (!c.link || o.on("radar.link"))).collect();
    let most = all.iter().filter(|c| !c.link || c.locked).map(|c| c.range).fold(8000.0, f64::max);
    let range = match o.get("radar.range") {
        "Auto" => n.scale.filter(|s| *s >= most).unwrap_or_else(|| [10.0, 20.0, 40.0, 80.0].map(|k| k * NM).into_iter().find(|k| *k > most).unwrap_or(160.0 * NM)),
        s => s.parse::<f64>().unwrap_or(40.0) * NM,
    };
    let list: Vec<&&Contact> = all.iter().filter(|c| c.range <= range).collect();
    let (x0, x1, y0, y1) = (8.0, g.w - 8.0, 8.0, g.h - if readout { 54.0 * z } else { 8.0 });
    let half = wide.to_radians();
    let (cx, len) = (g.w / 2.0, (y1 - y0 - 4.0).min((g.w / 2.0 - 10.0) / half.sin()));
    let pos = |az: f32, k: f32| -> P {
        if fan { (cx + az.sin() * k * len, y1 - az.cos() * k * len) } else { (cx + az / half * (x1 - x0) / 2.0, y1 - k * (y1 - y0)) }
    };
    if fan {
        g.line(&[pos(-half, 1.0), (cx, y1), pos(half, 1.0)], 1.5, GRID);
        g.arc((cx, y1), len, -half, half, 1.5, GRID);
    } else {
        g.frame(x0, y0, x1 - x0, y1 - y0, 1.5, GRID);
    }
    if o.on("radar.grid") {
        for a in [-half / 2.0, 0.0, half / 2.0] {
            g.line(&[pos(a, 0.0), pos(a, 1.0)], 1.5, GRID);
        }
        for k in [0.25, 0.5, 0.75] {
            if fan { g.arc((cx, y1), len * k, -half, half, 1.5, GRID) } else { g.line(&[pos(-half, k), pos(half, k)], 1.5, GRID) }
        }
    }
    g.small((x0 + 6.0, y0 + 5.0 * z), Align2::LEFT_TOP, &l.far(range), DIM);
    g.small((x0 + 6.0, y1 - 4.0 * z), Align2::LEFT_BOTTOM, &format!("{wide:.0}°"), DIM);
    g.small((x1 - 6.0, y1 - 4.0 * z), Align2::RIGHT_BOTTOM, &format!("{wide:.0}°"), DIM);
    let mode = [n.radar_mode.as_str(), n.weapon.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  ");
    g.small((x1 - 6.0, y0 + 5.0 * z), Align2::RIGHT_TOP, &mode, DIM);
    let spot = |c: &Contact| pos(c.az as f32, (c.range / range) as f32);
    if let (Some(r), Some(c), true) = (n.reach, n.locked(), o.on("radar.reach")) {
        // How far the loaded missile gets against this target, along its bearing.
        for (m, w) in [(r.max, 8.0), (r.sure, 14.0), (r.min, 8.0)] {
            if m > 0.0 && m < range {
                let (x, y) = pos(c.az as f32, (m / range) as f32);
                g.line(&[(x - w * z, y), (x + w * z, y)], 2.5, if m == r.sure { l.color } else { DIM });
            }
        }
    }
    let mut used: Vec<[f32; 4]> = list.iter().map(|c| { let (x, y) = spot(c); [x - 9.0 * z, y - 9.0 * z, x + 9.0 * z, y + 9.0 * z] }).collect();
    used.push([x0, y0, x0 + 60.0 * z, y0 + 20.0 * z]);
    for c in &list {
        let (x, y) = spot(c);
        let k = if c.locked { l.color } else if c.link { if c.side == friend(n) { BLUE } else { RED } } else { INK };
        if o.on("radar.trail") {
            for (i, (az, r)) in c.past.iter().enumerate().filter(|(_, p)| p.1 <= range && (p.0.abs() as f32) <= half) {
                let (a, b) = pos(*az as f32, (*r / range) as f32);
                g.fill(a - 2.0 * z, b - 2.0 * z, 4.0 * z, 4.0 * z, 0, k.gamma_multiply(0.52 - i as f32 * 0.08));
            }
        }
        if let (true, Some(t)) = (o.on("radar.heads"), c.turn) {
            g.line(&[(x, y), (x + t.sin() as f32 * 24.0 * z, y - t.cos() as f32 * 24.0 * z)], 2.0, k);
        }
        if c.locked {
            let s = 9.0 * z;
            g.shape(&[(x, y - s), (x + s, y), (x, y + s), (x - s, y)], DEEP);
            g.line(&[(x, y - s), (x + s, y), (x, y + s), (x - s, y), (x, y - s)], 2.0, k);
        } else if c.link {
            g.dot((x, y), 5.0 * z, DEEP);
            g.ring((x, y), 5.0 * z, 2.0, k);
        } else {
            g.fill(x - 7.0 * z, y - 4.0 * z, 14.0 * z, 8.0 * z, 0, k);
        }
        let mut text = Vec::new();
        if o.on("tag.name") {
            text.push(if c.name.is_empty() { "Unknown".into() } else { c.name.clone() });
        }
        text.extend(c.alt.filter(|_| o.on("tag.height")).map(|a| l.high(a)));
        text.extend(c.closure.filter(|_| o.on("tag.close")).map(|v| format!("{}{}", if v > 0.0 { "+" } else { "" }, l.fast(v))));
        let text = text.join("  ");
        if text.is_empty() {
            continue;
        }
        let tw = g.width(&text, 12.0 * z, false);
        let mut place = (x + 14.0 * z, y);
        for (a, b) in [(14.0 * z, 0.0), (-14.0 * z - tw, 0.0), (14.0 * z, 16.0 * z), (14.0 * z, -17.0 * z), (-14.0 * z - tw, 16.0 * z), (-14.0 * z - tw, -17.0 * z), (-tw / 2.0, 22.0 * z), (-tw / 2.0, -24.0 * z)] {
            let (p, q) = (x + a, y + b);
            let bx = [p, q - 7.0 * z, p + tw, q + 7.0 * z];
            if bx[0] > x0 && bx[2] < x1 && bx[1] > y0 && bx[3] < y1 && !used.iter().any(|u| bx[0] < u[2] && bx[2] > u[0] && bx[1] < u[3] && bx[3] > u[1]) {
                place = (p, q);
                break;
            }
        }
        used.push([place.0, place.1 - 7.0 * z, place.0 + tw, place.1 + 7.0 * z]);
        g.fill(place.0 - 2.0, place.1 - 7.0 * z, tw + 4.0, 14.0 * z, 2, DEEP.gamma_multiply(0.8));
        g.small(place, Align2::LEFT_CENTER, &text, k);
    }
    if readout {
        let cells: Vec<(&str, String)> = match n.locked() {
            Some(c) => {
                let or = |v: Option<String>| v.unwrap_or("?".into());
                let mut v = vec![("Range", l.far(c.range)), ("Closure", or(c.closure.map(|v| l.fast(v)))), ("Aspect", or(c.aspect.map(|a| format!("{:.0}°", a.to_degrees())))), ("Altitude", or(c.alt.map(|a| l.high(a))))];
                if let Some(s) = n.missile_in {
                    v[2] = ("Missile hits in", format!("{s:.0} s"));
                }
                v
            }
            None => vec![("Locked target", "None".into())],
        };
        for (i, (name, v)) in cells.iter().enumerate() {
            let x = x0 + i as f32 * (g.w - 16.0) / 4.0;
            g.small((x, g.h - 26.0 * z), Align2::LEFT_BOTTOM, name, DIM);
            g.big((x, g.h - 3.0 * z), Align2::LEFT_BOTTOM, v, if n.locked().is_some() { INK } else { DIM });
        }
    }
}

fn missiles(n: &Now) -> u32 {
    n.stations.iter().filter(|s| s.0.starts_with("AIM") || s.0.starts_with("R-") || s.0 == "Missile").map(|s| s.1).sum()
}

pub fn stores_say(n: &Now) -> Say {
    match (n.stations.is_empty(), missiles(n)) {
        (true, _) => (String::new(), DIM),
        (_, 1) => ("1 missile left".into(), DIM),
        (_, m) => (format!("{m} missiles left"), DIM),
    }
}

pub fn stores(g: &Pic, n: &Now, l: &Look) {
    if n.stations.is_empty() && n.gun.is_none() {
        return g.note(if n.me.is_none() { "You are not in an aircraft." } else { "This aircraft does not share its weapons." });
    }
    let z = g.z;
    let flat = g.w > g.h * 2.0;
    let k = if flat { g.h / 230.0 } else { (g.w / 300.0).min((g.h - 50.0 * z) / 230.0) };
    let c = if flat { (g.w * 0.24, g.h / 2.0) } else { (g.w / 2.0, (g.h - 44.0 * z) / 2.0) };
    let at = |x: f32, y: f32| (c.0 + x * k, c.1 + y * k);
    for part in [
        &[(0.0, -105.0), (9.0, -80.0), (13.0, -38.0), (-13.0, -38.0), (-9.0, -80.0)][..], &[(13.0, -38.0), (40.0, -12.0), (-40.0, -12.0), (-13.0, -38.0)], &[(-40.0, -12.0), (40.0, -12.0), (36.0, 46.0), (-36.0, 46.0)],
        &[(40.0, -12.0), (118.0, 26.0), (118.0, 50.0), (36.0, 46.0)], &[(-40.0, -12.0), (-118.0, 26.0), (-118.0, 50.0), (-36.0, 46.0)], &[(36.0, 46.0), (22.0, 62.0), (-22.0, 62.0), (-36.0, 46.0)],
        &[(22.0, 62.0), (52.0, 88.0), (52.0, 100.0), (14.0, 96.0)], &[(-22.0, 62.0), (-52.0, 88.0), (-52.0, 100.0), (-14.0, 96.0)], &[(-22.0, 62.0), (22.0, 62.0), (14.0, 96.0), (0.0, 100.0), (-14.0, 96.0)],
    ] {
        g.shape(&part.iter().map(|p| at(p.0, p.1)).collect::<Vec<_>>(), METAL);
    }
    // A pod is not a weapon, and its place on the wing is not known.
    let hung: Vec<_> = n.stations.iter().filter(|s| s.0 != "Pod").collect();
    for (i, (name, count)) in hung.iter().enumerate() {
        let x = if hung.len() < 2 { 0.0 } else { -120.0 + 240.0 * i as f32 / (hung.len() - 1) as f32 };
        let (y, len) = (10.0 - (1.0 - x.abs() / 120.0) * 12.0, if x.abs() > 115.0 { 40.0 } else { 52.0 });
        let (w, c) = match (count, name.as_str()) { (0, _) => (2.0, hex(0x6b7280)), (_, "Fuel tank") => (11.0, hex(0x59606c)), _ => (7.0, l.color) };
        for j in 0..(*count).clamp(1, 3) {
            let x = x + (j as f32 - ((*count).clamp(1, 3) - 1) as f32 / 2.0) * 10.0;
            g.line(&[at(x, y), at(x, y + len)], w * k, c);
            if *count > 0 {
                g.dot(at(x, y), w * k / 2.0, c);
                g.dot(at(x, y + len), w * k / 2.0, c);
            }
        }
    }
    let mut sums: Vec<(&str, u32)> = Vec::new();
    for (name, count) in n.stations.iter().filter(|s| s.1 > 0 && s.0 != "Pod" && s.0 != "Fuel tank") {
        match sums.iter_mut().find(|s| s.0 == name) {
            Some(s) => s.1 += count,
            None => sums.push((name, *count)),
        }
    }
    sums.truncate(4);
    sums.extend(n.gun.map(|r| ("Gun", r)));
    for (i, (name, v)) in sums.iter().enumerate() {
        let m = sums.len() as f32;
        let (x, y) = if flat { (g.w * (0.46 + (i as f32 + 0.5) * 0.54 / m), g.h / 2.0 + 18.0 * z) } else { (g.w * (i as f32 + 0.5) / m, g.h - 3.0 * z) };
        g.small((x, y - 20.0 * z), Align2::CENTER_BOTTOM, name, DIM);
        g.big((x, y), Align2::CENTER_BOTTOM, &v.to_string(), INK);
    }
}

pub fn sys_say(n: &Now, o: &Opts, l: &Look) -> Say {
    match (n.me, n.fuel) {
        (None, _) => (String::new(), DIM),
        (_, Some(f)) if f < o.num("fuel") as f64 => ("Low fuel".into(), YELLOW),
        _ if !n.cautions.is_empty() => (n.cautions.join(", "), YELLOW),
        _ if n.screens.iter().all(|s| s.is_empty()) => (String::new(), DIM),
        _ => ("No cautions".into(), l.color),
    }
}

pub fn sys(g: &Pic, n: &Now, o: &Opts, l: &Look) {
    if n.me.is_none() {
        return g.note("You are not in an aircraft.");
    }
    let z = g.z;
    let low = n.fuel.is_some_and(|f| f < o.num("fuel") as f64);
    let count = |v: Option<u32>| v.map_or("?".into(), |v| v.to_string());
    let rpm = |v: Option<f64>| v.map_or("?".into(), |v| format!("{v:.0}%"));
    let rows = [
        ("Left engine", n.rpm[0].unwrap_or(0.0) as f32, rpm(n.rpm[0])), ("Right engine", n.rpm[1].unwrap_or(0.0) as f32, if n.rpm[0].is_some() && n.rpm[1].is_none() { "None".into() } else { rpm(n.rpm[1]) }),
        // Full is what a Hornet carries inside, only for the length of the bar.
        (if low { "Low fuel" } else { "Fuel" }, n.fuel.unwrap_or(0.0) as f32 / 108.0, n.fuel.map_or("?".into(), |f| l.weight(f))),
        ("Chaff", n.chaff.unwrap_or(0) as f32 / 0.6, count(n.chaff)), ("Flares", n.flares.unwrap_or(0) as f32 / 0.6, count(n.flares)),
    ];
    let flat = g.w > g.h * 2.0;
    let (cw, rh) = (g.w / 5.0, (64.0 * z).min((g.h - 56.0 * z) / 5.0));
    for (i, (name, v, text)) in rows.iter().enumerate() {
        let bad = low && i == 2;
        let (dim, ink, bar) = if bad { (YELLOW, YELLOW, YELLOW) } else { (DIM, INK, l.color) };
        let full = v.clamp(0.0, 100.0) / 100.0;
        if flat {
            let x = i as f32 * cw;
            g.small((x, 2.0 * z), Align2::LEFT_TOP, name, dim);
            g.big((x, 18.0 * z), Align2::LEFT_TOP, text, ink);
            g.fill(x, 41.0 * z, cw - 14.0, 6.0, 0, METAL);
            g.fill(x, 41.0 * z, (cw - 14.0) * full, 6.0, 0, bar);
        } else {
            let y = 10.0 * z + i as f32 * rh;
            g.small((0.0, y), Align2::LEFT_CENTER, name, dim);
            g.big((g.w, y), Align2::RIGHT_CENTER, text, ink);
            g.fill(0.0, y + 11.0 * z, g.w, 6.0, 0, METAL);
            g.fill(0.0, y + 11.0 * z, g.w * full, 6.0, 0, bar);
        }
    }
    let state = |v: Option<f64>, no: &'static str, yes: &'static str| v.map_or("?".to_string(), |v| match v { v if v < 0.05 => no.into(), v if v > 0.95 => yes.into(), v => format!("{:.0}%", v * 100.0) });
    for (i, (name, v)) in [("Gear", state(n.gear, "Up", "Down")), ("Flaps", state(n.flaps, "Up", "Down")), ("Speed brake", state(n.brake, "In", "Out"))].iter().enumerate() {
        let x = g.w * (i as f32 + 0.5) / 3.0;
        g.small((x, g.h - 23.0 * z), Align2::CENTER_BOTTOM, name, DIM);
        g.big((x, g.h - 2.0 * z), Align2::CENTER_BOTTOM, v, INK);
    }
}

/// A map around the player, nose up: datalink, lock and compass.
fn around(g: &Pic, n: &Now, l: &Look, page: &Page) {
    let Some(me) = n.me else { return g.note("You are not in an aircraft.") };
    let z = g.z;
    let far = page.values().find_map(|v| v.strip_prefix("SCL/")?.parse::<f64>().ok()).unwrap_or(40.0) * NM;
    let (cx, cy, r) = (g.w / 2.0, g.h / 2.0, (g.w.min(g.h) / 2.0 - 34.0 * z).max(20.0));
    let on = |a: f32, d: f32| (cx + a.sin() * d, cy - a.cos() * d);
    g.ring((cx, cy), r, 1.5, GRID);
    g.ring((cx, cy), r / 2.0, 1.5, GRID);
    for i in 0..36 {
        let a = i as f32 * 10f32.to_radians() - me.heading as f32;
        g.line(&[on(a, r), on(a, r + if i % 3 == 0 { 8.0 } else { 4.0 } * z)], 1.5, DIM);
        if i % 3 == 0 {
            let t = match i { 0 => "N".into(), 9 => "E".into(), 18 => "S".into(), 27 => "W".into(), i => i.to_string() };
            g.small(on(a, r + 18.0 * z), Align2::CENTER_CENTER, &t, if i % 9 == 0 { l.color } else { DIM });
        }
    }
    for s in [[(0.0, -9.0), (0.0, 8.0)], [(-8.0, 0.0), (8.0, 0.0)], [(-4.0, 7.0), (4.0, 7.0)]] {
        g.line(&s.map(|p| (cx + p.0 * z, cy + p.1 * z)), 2.0, Color32::WHITE);
    }
    for c in n.contacts.iter().filter(|c| c.range < far) {
        let (x, y) = on(c.az as f32, (c.range / far) as f32 * r);
        let k = if c.side == friend(n) { BLUE } else if c.side.is_some() { RED } else { INK };
        if let Some(t) = c.turn {
            g.line(&[(x, y), (x + t.sin() as f32 * 18.0 * z, y - t.cos() as f32 * 18.0 * z)], 2.0, k);
        }
        g.dot((x, y), 5.0 * z, if c.locked { k } else { DEEP });
        g.ring((x, y), 5.0 * z, 2.0, k);
        g.small((x, y + 7.0 * z), Align2::CENTER_TOP, &c.name, k);
    }
    g.small((8.0, 6.0), Align2::LEFT_TOP, &l.far(far), DIM);
    let first = |keys: &[&str]| keys.iter().find_map(|k| page.get(*k)).cloned();
    if let Some(w) = first(&["TRCData", "Window_6"]) {
        g.small((g.w - 8.0, 6.0), Align2::RIGHT_TOP, &format!("Waypoint {w}"), l.color);
        g.small((g.w - 8.0, 6.0 + 16.0 * z), Align2::RIGHT_TOP, &first(&["TRCTime", "Window_7"]).unwrap_or_default(), DIM);
    }
    if let Some(s) = first(&["GroundSpeed_TN_UP_Mode", "Window_18"]) {
        g.small((8.0, g.h - 6.0), Align2::LEFT_BOTTOM, &format!("Ground speed {}", s.trim_end_matches('G')), DIM);
    }
    let decoys: Vec<String> = ["Chaff_ProgressBar_Label", "Flares_ProgressBar_Label"].iter().filter_map(|k| page.get(*k).cloned()).collect();
    if !decoys.is_empty() {
        g.small((g.w - 8.0, g.h - 6.0), Align2::RIGHT_BOTTOM, &decoys.join("  "), DIM);
    }
}

/// One of the DCS screens. DCS only gives its words and numbers, so the known pages are drawn again
/// from those, and any other page as a list.
fn screen(g: &Pic, n: &Now, o: &Opts, l: &Look, i: usize) {
    let page = &n.screens[i];
    let begins = |s: &str| page.keys().any(|k| k.starts_with(s));
    if page.is_empty() {
        // Aircraft whose screens can't be read share the data itself.
        return match i { 0 => radar(g, n, o, l), 1 => stores(g, n, l), _ => around(g, n, l, page) };
    }
    if begins("RadarRange_VS") {
        radar(g, n, o, l)
    } else if begins("STA1_") || begins("Gun_Data_Rounds") || begins("STA9_") {
        stores(g, n, l)
    } else if begins("HSI_Compass") || begins("SA_") {
        around(g, n, l, page)
    } else {
        let mut lines: Vec<&str> = page.iter().filter(|(k, v)| v.len() > 1 && !v.contains("Unic ID") && !k.starts_with("FPPL_") && !k.starts_with("MENU_")).map(|(_, v)| v.as_str()).collect();
        lines.dedup();
        if lines.is_empty() {
            return g.note("This screen is dark.");
        }
        let (z, rows) = (g.z, ((g.h - 16.0) / (19.0 * g.z)) as usize);
        for (i, s) in lines.iter().take(rows * 3).enumerate() {
            g.small((10.0 + (i / rows.max(1)) as f32 * g.w / 3.0, 8.0 + (i % rows.max(1)) as f32 * 19.0 * z), Align2::LEFT_TOP, s, l.color);
        }
    }
}

pub const KINDS: [(&str, &str); 8] = [("L", "DCS left screen"), ("R", "DCS right screen"), ("M", "DCS middle screen"), ("rwr", "Radar warning"), ("radar", "Radar"), ("stores", "Weapons"), ("sys", "Aircraft"), ("map", "Around you")];

pub fn kind_name(k: &str) -> &'static str {
    KINDS.iter().find(|x| x.0 == k).map_or("", |x| x.1)
}

pub fn draw(kind: &str, g: &Pic, n: &Now, o: &Opts, l: &Look) {
    match kind {
        "L" => screen(g, n, o, l, 0),
        "R" => screen(g, n, o, l, 1),
        "M" => screen(g, n, o, l, 2),
        "rwr" => rwr(g, n, o, l),
        "radar" => radar(g, n, o, l),
        "stores" => stores(g, n, l),
        "sys" => sys(g, n, o, l),
        _ => around(g, n, l, &Page::new()),
    }
}
