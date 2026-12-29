//! The Map page: how the layers look, and the panel where each one is set up.
use crate::flying::{field, note, title};
use crate::gauges::side_color;
use crate::kit::*;
use crate::scopes::{Look, Pic, P};
use crate::trips::{free, jet};
use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use sortiescope::layers::{self, get, has, num, on, set, Thing, GROUPS, LOOKS};
use sortiescope::settings::Opts;

pub fn color(o: &Opts, layer: &str) -> Option<Color32> {
    u32::from_str_radix(get(o, layer, "color").strip_prefix('#')?, 16).ok().filter(|c| *c <= 0xffffff).map(hex)
}

/// Everything on the layers. `at` turns degrees into places on the picture.
pub fn draw(g: &Pic, list: &[Thing], o: &Opts, l: &Look, turn: f64, scale: f64, at: &dyn Fn(f64, f64) -> P, taken: &mut Vec<Rect>) {
    let (w, h, z) = (g.w, g.h, g.z.min(1.2));
    let near = |p: P, m: f32| p.0 > -m && p.1 > -m && p.0 < w + m && p.1 < h + m;
    let ink = |x: &Thing| color(o, x.layer).unwrap_or(side_color(Some(x.side)));
    for x in list.iter().filter(|x| x.reach.is_some() && on(o, "sams", "range")) {
        let (p, r) = (at(x.pose.lat, x.pose.lon), (x.reach.unwrap_or(0.0) * scale) as f32);
        if near(p, r) {
            g.dot(p, r, ink(x).gamma_multiply(0.06));
            g.ring(p, r, 1.4, ink(x).gamma_multiply(0.65));
        }
    }
    for x in list {
        let (c, k) = (ink(x), num(o, x.layer, "size") / 100.0);
        let thin = if matches!(x.layer, "shells" | "flares") { 1.0 } else { 2.0 };
        if x.path.len() > 1 {
            let mut line: Vec<P> = Vec::new();
            for p in x.path.iter().map(|p| at(p.0, p.1)) {
                if line.last().is_none_or(|q| (q.0 - p.0).abs() + (q.1 - p.1).abs() > 1.0) {
                    line.push(p);
                }
            }
            g.line(&line, thin * k, c.gamma_multiply(0.7));
        }
        // Dashes: not what happened, but what is likely.
        let way: Vec<P> = x.ahead.iter().map(|p| at(p.0, p.1)).collect();
        let (mut full, mut run) = (true, 0.0f32);
        for s in way.windows(2) {
            let d = (s[1].0 - s[0].0).hypot(s[1].1 - s[0].1);
            if d > 4000.0 || !(near(s[0], 50.0) || near(s[1], 50.0)) {
                continue;
            }
            let mut a = 0.0f32;
            while a < d {
                let b = (a + if full { 7.0 - run } else { 5.0 - run }).min(d);
                let on = |q: f32| (s[0].0 + (s[1].0 - s[0].0) * q / d, s[0].1 + (s[1].1 - s[0].1) * q / d);
                if full {
                    g.line(&[on(a), on(b)], thin * k, c);
                }
                run += b - a;
                if run >= if full { 6.99 } else { 4.99 } {
                    (full, run) = (!full, 0.0);
                }
                a = b;
            }
        }
        if let Some(p) = way.last().filter(|_| x.hits && thin > 1.0) {
            g.line(&[(p.0 - 4.0, p.1 - 4.0), (p.0 + 4.0, p.1 + 4.0)], 2.0, c);
            g.line(&[(p.0 - 4.0, p.1 + 4.0), (p.0 + 4.0, p.1 - 4.0)], 2.0, c);
        }
        if let Some(to) = x.to.filter(|_| on(o, "missiles", "line") && get(o, "missiles", "show") != "Predicted") {
            g.line(&[at(x.pose.lat, x.pose.lon), at(to.0, to.1)], 1.0, c.gamma_multiply(0.5));
        }
    }
    let mut seen: Vec<(P, &Thing)> = list.iter().filter(|x| get(o, x.layer, "show") != "Predicted").map(|x| (at(x.pose.lat, x.pose.lon), x)).filter(|x| near(x.0, 20.0)).collect();
    taken.extend(seen.iter().filter(|x| layers::group(x.1.layer) != 2 && !matches!(x.1.layer, "shells" | "flares")).map(|x| Rect::from_center_size(x.0.into(), (16.0, 16.0).into())));
    // You last, on top; names go to aircraft first, then weapons, then what stands around.
    seen.sort_by_key(|x| (x.1.layer == "me", std::cmp::Reverse(layers::group(x.1.layer))));
    for (p, x) in &seen {
        let (c, k) = (ink(x), num(o, x.layer, "size") / 100.0 * z.max(1.0));
        let a = (x.pose.heading - turn) as f32;
        let (sin, cos) = a.sin_cos();
        let to = |dx: f32, dy: f32| (p.0 + (dx * cos - dy * sin) * k, p.1 + (dx * sin + dy * cos) * k);
        match x.layer {
            "me" => jet(g, *p, a, c, 1.35 * k),
            "helis" => {
                g.dot(*p, 4.0 * k, c);
                g.line(&[to(-8.0, -8.0), to(8.0, 8.0)], 2.0 * k, c);
                g.line(&[to(-8.0, 8.0), to(8.0, -8.0)], 2.0 * k, c);
                g.line(&[*p, to(0.0, 12.0)], 2.5 * k, c);
            }
            "friends" | "enemies" | "support" | "neutral" => jet(g, *p, a, c, 0.85 * k),
            "missiles" | "rockets" => g.shape(&[to(0.0, -8.0), to(3.0, 5.0), to(-3.0, 5.0)], c),
            "bombs" => g.dot(*p, 3.5 * k, c),
            "shells" => g.dot(*p, 1.4 * k, c),
            "flares" => g.dot(*p, 1.8 * k, c),
            "sams" => g.line(&[(p.0, p.1 - 6.0 * k), (p.0 + 6.0 * k, p.1 + 4.5 * k), (p.0 - 6.0 * k, p.1 + 4.5 * k), (p.0, p.1 - 6.0 * k)], 1.8, c),
            "ships" => g.shape(&[to(0.0, -9.0), to(3.5, -2.0), to(3.5, 8.0), to(-3.5, 8.0), to(-3.5, -2.0)], c),
            _ => g.fill(p.0 - 2.0 * k, p.1 - 2.0 * k, 4.0 * k, 4.0 * k, 0, c),
        }
    }
    seen.sort_by_key(|x| (layers::group(x.1.layer), x.1.layer != "me"));
    for (p, x) in &seen {
        let put = |f: &str| has(x.layer, f) && on(o, x.layer, f);
        let mut say: Vec<String> = Vec::new();
        if put("name") {
            say.push(x.name.chars().take(18).collect());
        }
        if put("type") && !(put("name") && x.name == x.plane) {
            say.push(x.plane.clone());
        }
        if put("height") {
            say.push(l.high(x.pose.alt));
        }
        if put("speed") {
            say.push(l.fast(x.speed));
        }
        let say = say.join(", ");
        if say.is_empty() || !near(*p, 0.0) {
            continue;
        }
        if let Some(q) = free(taken, *p, (g.width(&say, 12.0 * z, false), 14.0 * z), 12.0) {
            g.text(q, Align2::LEFT_TOP, &say, 12.0 * z, false, ink(x));
        }
    }
}

const SWATCHES: [u32; 9] = [0xffffff, 0xa0a7b3, 0xc8f53c, 0x4ade80, 0x5cb0ff, 0x7dd3fc, 0xb794f6, 0xffd84d, 0xff5c70];

/// What of the panel is open.
#[derive(Default)]
pub struct Panel {
    /// A layer, or a group by its name.
    pub open: Option<&'static str>,
    name: String,
}

pub fn panel(ui: &mut Ui, o: &mut Opts, p: &mut Panel) {
    ui.label(big("Looks", 14.0));
    let own: Vec<String> = layers::own_looks(o).into_iter().map(|l| l.0).collect();
    let now = match o.get("looks.now") { "" => "Normal".to_string(), n => n.into() };
    let names: Vec<(&str, &str)> = LOOKS.iter().copied().chain(own.iter().map(String::as_str)).map(|n| (n, n)).collect();
    if let Some(n) = seg(ui, &names, &now) {
        layers::use_look(o, &n);
    }
    ui.horizontal(|ui| {
        field(ui, &mut p.name, "Name of your own look", 150.0);
        if ui.add_enabled_ui(!p.name.trim().is_empty(), |ui| button(ui, "Keep", false)).inner {
            layers::keep_look(o, &p.name);
            p.name.clear();
        }
    });
    ui.horizontal(|ui| {
        // Clicking the look that is on does nothing, so this brings it back after changes.
        if button(ui, "Undo changes", false) {
            layers::use_look(o, &now);
        }
        if own.contains(&now) && button(ui, "Delete look", false) {
            layers::drop_look(o, &now);
            o.set("looks.now", "");
        }
    });
    for (group, list) in GROUPS {
        title(ui, group);
        let all: Vec<&str> = list.iter().map(|l| l.0).collect();
        // Waypoints and lines have little in common, so that group is set up one by one.
        if group != "Map" {
            row_of(ui, o, p, group, "All of them", &all, true);
        }
        for (key, name) in list {
            row_of(ui, o, p, key, name, &[key], false);
        }
    }
    note(ui, "Dashed lines are our own estimate of what comes next: aircraft keep their turn, bombs and shells fall without air, missiles fly to where their target would be. Some servers hide aircraft and weapons.");
}

/// A switch, the colour, and a button that opens the rest right below.
fn row_of(ui: &mut Ui, o: &mut Opts, p: &mut Panel, id: &'static str, name: &str, ids: &[&str], whole: bool) {
    let mut shown = ids.iter().any(|l| get(o, l, "show") != "Off");
    let open = p.open == Some(id);
    ui.horizontal(|ui| {
        if check(ui, &mut shown, name) {
            for l in ids {
                // Back to how it starts, or simply on.
                let v = match (shown, layers::start(l, "show")) { (false, _) => "Off", (_, "Off") => "Real", (_, s) => s };
                set(o, l, "show", v);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (r, b) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::click());
            b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, format!("Set up {name}")));
            let (c, s) = (r.center(), if open { -1.0 } else { 1.0 });
            if open || b.hovered() {
                ui.painter().rect_filled(r, 6, HOVER);
            }
            ui.painter().line(vec![c + Vec2::new(-5.0, -2.5 * s), c + Vec2::new(0.0, 2.5 * s), c + Vec2::new(5.0, -2.5 * s)], Stroke::new(2.0, INK));
            focus(ui, &b);
            if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                p.open = if open { None } else { Some(id) };
            }
            if !whole && has(ids[0], "color") {
                let (r, _) = ui.allocate_exact_size(Vec2::new(22.0, 30.0), Sense::hover());
                let r = Rect::from_center_size(r.center(), Vec2::splat(14.0));
                match color(o, ids[0]) {
                    Some(c) => { ui.painter().rect_filled(r, 4, c); }
                    None => {
                        ui.painter().rect_filled(Rect::from_min_max(r.min, egui::pos2(r.center().x, r.max.y)), 0, BLUE);
                        ui.painter().rect_filled(Rect::from_min_max(egui::pos2(r.center().x, r.min.y), r.max), 0, RED);
                    }
                }
            }
        });
    });
    if open {
        egui::Frame::new().fill(DEEP).stroke(Stroke::new(1.0, LINE)).corner_radius(8).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.push_id(id, |ui| editor(ui, o, ids));
        });
    }
}

/// Everything one layer can be set to. With more layers it shows the first and changes all.
fn editor(ui: &mut Ui, o: &mut Opts, ids: &[&str]) {
    let first = |f: &str| ids.iter().find(|l| has(l, f)).copied();
    let put = |o: &mut Opts, f: &str, v: &str| ids.iter().filter(|l| has(l, f)).for_each(|l| set(o, l, f, v));
    let head = |ui: &mut Ui, t: &str| { ui.label(semi(t).size(13.0)); };
    if first("ahead").is_some() || ids[0] == "flares" {
        head(ui, "Show");
        let list: &[(&str, &str)] = if ids == ["flares"] { &[("Off", "Off"), ("Real", "On")] } else { &[("Off", "Off"), ("Real", "Real"), ("Predicted", "Predicted"), ("Both", "Both")] };
        if let Some(v) = seg(ui, list, get(o, ids[0], "show")) {
            put(o, "show", &v);
        }
    }
    if let Some(l) = first("color") {
        head(ui, "Colour");
        let now = color(o, l);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(5.0);
            if layers::group(l) < 3 {
                if let Some(v) = seg(ui, &[("Side", "By side")], if now.is_none() { "Side" } else { "" }) {
                    put(o, "color", &v);
                }
            }
            for c in SWATCHES {
                let (r, b) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, now == Some(hex(c)), format!("Colour {c:06x}")));
                ui.painter().rect_filled(r.shrink(2.0), 5, hex(c));
                if now == Some(hex(c)) || b.hovered() {
                    ui.painter().rect_stroke(r, 6, Stroke::new(2.0, INK), StrokeKind::Inside);
                }
                focus(ui, &b);
                if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    put(o, "color", &format!("#{c:06x}"));
                }
            }
            ui.label(dim("Any").size(13.0));
            let c = now.unwrap_or(BLUE);
            let mut any = [c.r(), c.g(), c.b()];
            ui.spacing_mut().interact_size = Vec2::new(44.0, 24.0);
            if ui.color_edit_button_srgb(&mut any).on_hover_text("Any colour").changed() {
                put(o, "color", &format!("#{:02x}{:02x}{:02x}", any[0], any[1], any[2]));
            }
        });
    }
    for (f, name, min, max, step) in [("size", "Size", 50.0, 250.0, 10.0), ("width", "Line width", 0.5, 4.0, 0.5)] {
        if let Some(l) = first(f) {
            let mut v = num(o, l, f);
            let text = if f == "size" { format!("{name}: {v:.0} %") } else { format!("{name}: {v}") };
            if slide(ui, name, &mut v, min, max, step, &text) {
                put(o, f, &v.to_string());
            }
        }
    }
    let labels: Vec<(&str, &str)> = [("name", "Name"), ("type", "Type"), ("height", "Height"), ("speed", "Speed")].into_iter().filter(|f| first(f.0).is_some()).collect();
    if !labels.is_empty() {
        head(ui, "Label");
        ui.horizontal_wrapped(|ui| {
            for (f, name) in labels {
                let mut v = first(f).is_some_and(|l| on(o, l, f));
                if chip(ui, &mut v, name) {
                    put(o, f, if v { "1" } else { "0" });
                }
            }
        });
    }
    if let Some(l) = first("path") {
        head(ui, "Path flown");
        if let Some(v) = seg(ui, &[("None", "None"), ("Minute", "Last minute"), ("Whole", "Whole")], get(o, l, "path")) {
            put(o, "path", &v);
        }
    }
    if let Some(l) = first("ahead") {
        let mut v = num(o, l, "ahead");
        let text = format!("Predicted: {v:.0} seconds ahead");
        if slide(ui, "Predicted", &mut v, 1.0, 60.0, 1.0, &text) {
            put(o, "ahead", &v.to_string());
        }
    }
    if let Some(l) = first("who") {
        head(ui, "Whose");
        if let Some(v) = seg(ui, &[("All", "All"), ("Friends", "Your side"), ("Enemies", "Enemies")], get(o, l, "who")) {
            put(o, "who", &v);
        }
    }
    for (f, name) in [("players", "Only real players"), ("atme", "Only the ones flying at you"), ("line", "Line to the target"), ("range", "How far they reach")] {
        if let Some(l) = first(f) {
            let mut v = on(o, l, f);
            if check(ui, &mut v, name) {
                put(o, f, if v { "1" } else { "0" });
            }
        }
    }
    if ids == ["route"] {
        note(ui, "Your waypoints and the line to the next one.");
    }
    let changed = ids.iter().any(|l| layers::FIELDS.iter().any(|f| get(o, l, f) != layers::start(l, f)));
    if changed && button(ui, "Back to normal", false) {
        ids.iter().for_each(|l| o.reset(&[&format!("lay.{l}.")]));
    }
}
