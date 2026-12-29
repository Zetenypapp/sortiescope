//! The Dashboard page: boards of pieces on a grid of 24 by 14 that the user puts together.
use crate::flying::{field, title};
use crate::gauges::{self, Piece, Scene, PIECES, TINTS};
use crate::kit::*;
use crate::scopes::{Look, Pic};
use eframe::egui::{self, FontFamily, FontId, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use sortiescope::facts::{val, Unit, VALS};
use sortiescope::settings::Opts;

const W: i32 = 24;
const H: i32 = 14;

#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub name: String,
    pub items: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Boards {
    pub cur: usize,
    pub list: Vec<Board>,
    /// In their own windows: the piece, and where its window is.
    pub out: Vec<(Piece, String)>,
}

const NAMES: [&str; 4] = ["Fight", "Flying", "Route", "Graphs"];
/// kind, left, top, width, height, look.
fn start(name: &str) -> Vec<Piece> {
    let list: &[(&str, [i32; 4], &str)] = match name {
        "Fight" => &[("rwr", [0, 0, 8, 9], ""), ("radar", [8, 0, 10, 9], ""), ("threats", [18, 0, 6, 5], ""), ("shots", [18, 5, 6, 4], ""), ("v.near", [0, 9, 4, 2], ""), ("v.close", [4, 9, 4, 2], ""), ("v.asp", [0, 11, 4, 3], "Dial"), ("v.dalt", [4, 11, 4, 3], "Dial"), ("stores", [8, 9, 5, 5], ""), ("v.g", [13, 9, 5, 5], "Dial"), ("v.chaff", [18, 9, 3, 2], ""), ("v.flare", [21, 9, 3, 2], ""), ("v.hit", [18, 11, 6, 3], "")],
        "Flying" => &[("tapes", [0, 0, 3, 9], ""), ("horizon", [3, 0, 9, 9], ""), ("tapea", [12, 0, 3, 9], ""), ("course", [15, 0, 9, 9], ""), ("v.g", [0, 9, 4, 5], "Dial"), ("v.aoa", [4, 9, 4, 5], "Dial"), ("doghouse", [8, 9, 7, 5], ""), ("v.fuel", [15, 9, 5, 2], "Bar"), ("v.bingo", [20, 9, 4, 2], ""), ("v.ps", [15, 11, 9, 3], "Graph")],
        "Route" => &[("route", [0, 0, 15, 10], ""), ("prof", [0, 10, 15, 4], ""), ("course", [15, 0, 9, 7], ""), ("v.wd", [15, 7, 5, 2], ""), ("v.wt", [20, 7, 4, 2], ""), ("v.wb", [15, 9, 5, 2], ""), ("v.wn", [20, 9, 4, 2], ""), ("v.ws", [15, 11, 3, 3], ""), ("v.tail", [18, 11, 3, 3], ""), ("v.bingo", [21, 11, 3, 3], "")],
        "Graphs" => &[("v.ias", [0, 0, 12, 3], "Graph"), ("v.alt", [12, 0, 12, 3], "Graph"), ("v.g", [0, 3, 12, 4], "Graph"), ("v.aoa", [12, 3, 12, 4], "Graph"), ("v.energy", [0, 7, 12, 4], "Graph"), ("v.turn", [12, 7, 12, 4], "Graph"), ("modes", [0, 11, 24, 3], "")],
        _ => &[],
    };
    list.iter().map(|(k, at, look)| Piece { at: *at, look: if look.is_empty() { "Number" } else { look }.into(), ..new(k) }).collect()
}
pub fn blank() -> Piece {
    new("rwr")
}
/// Where a piece goes in a rectangle.
pub fn place(all: Rect, at: [i32; 4]) -> Rect {
    let cell = Vec2::new(all.width() / W as f32, all.height() / H as f32);
    Rect::from_min_size(all.min + Vec2::new(at[0] as f32 * cell.x, at[1] as f32 * cell.y), Vec2::new(at[2] as f32 * cell.x, at[3] as f32 * cell.y)).shrink(4.0)
}
fn new(kind: &str) -> Piece {
    let (w, h) = PIECES.iter().find(|p| p.0 == kind).map_or((4, 2), |p| (p.3, p.4));
    Piece { kind: kind.into(), at: [0, 0, w, h], title: true, color: "Lime".into(), look: "Number".into(), low: None, high: None, text: String::new() }
}
/// Back inside the grid.
fn inside([x, y, w, h]: [i32; 4]) -> [i32; 4] {
    let (w, h) = (w.clamp(2, W), h.clamp(2, H));
    [x.clamp(0, W - w), y.clamp(0, H - h), w, h]
}

// One line of text in the settings: boards end with a tab, pieces with |, the rest is split by commas.
fn clean(s: &str) -> String {
    s.replace(['\t', '|', '\n', '\r'], " ")
}
fn write(p: &Piece) -> String {
    let n = |v: Option<f64>| v.map_or(String::new(), |v| v.to_string());
    format!("{},{},{},{},{},{},{},{},{},{},{}", p.kind, p.at[0], p.at[1], p.at[2], p.at[3], p.title as u8, p.color, p.look, n(p.low), n(p.high), clean(&p.text))
}
fn read(s: &str) -> Option<Piece> {
    let v: Vec<&str> = s.splitn(11, ',').collect();
    let n = |i: usize| v.get(i)?.parse::<i32>().ok();
    let p = Piece { at: inside([n(1)?, n(2)?, n(3)?, n(4)?]), title: *v.get(5)? == "1", color: v.get(6)?.to_string(), look: v.get(7)?.to_string(), low: v.get(8)?.parse().ok(), high: v.get(9)?.parse().ok(), text: v.get(10)?.to_string(), ..new(v[0]) };
    (!gauges::name(&p.kind).is_empty()).then_some(p)
}

impl Boards {
    pub fn load(o: &Opts) -> Self {
        let saved = o.get("dash.boards");
        let list: Vec<Board> = saved.split('\t').filter(|b| !b.is_empty()).map(|b| {
            let mut v = b.split('|');
            Board { name: v.next().unwrap_or("").into(), items: v.filter_map(read).collect() }
        }).collect();
        let list = if list.is_empty() { NAMES.map(|n| Board { name: n.into(), items: start(n) }).to_vec() } else { list };
        let out = o.get("dash.out").split('\t').filter_map(|s| { let (at, p) = s.split_once('|')?; Some((read(p)?, at.to_string())) }).collect();
        Self { cur: (o.num("dash.cur") as usize).min(list.len() - 1), list, out }
    }
    pub fn save(&self, o: &mut Opts) {
        o.set("dash.cur", self.cur);
        o.set("dash.boards", self.list.iter().map(|b| std::iter::once(clean(&b.name)).chain(b.items.iter().map(write)).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join("\t"));
        o.set("dash.out", self.out.iter().map(|(p, at)| format!("{at}|{}", write(p))).collect::<Vec<_>>().join("\t"));
    }
    fn items(&mut self) -> &mut Vec<Piece> {
        &mut self.list[self.cur].items
    }
    /// Puts it in the first free place, or a little lower than the last one.
    fn add(&mut self, mut p: Piece) -> usize {
        let items = self.items();
        let [_, _, w, h] = p.at;
        let free = |x: i32, y: i32| !items.iter().any(|q| x < q.at[0] + q.at[2] && x + w > q.at[0] && y < q.at[1] + q.at[3] && y + h > q.at[1]);
        let n = items.len() as i32 * 2;
        let (x, y) = (0..=H - h).flat_map(|y| (0..=W - w).map(move |x| (x, y))).find(|c| free(c.0, c.1)).unwrap_or((n % (W + 1 - w), n % (H + 1 - h)));
        p.at = [x, y, w, h];
        items.push(p);
        items.len() - 1
    }
}

pub struct Desk {
    pub boards: Boards,
    pub edit: bool,
    tab: &'static str,
    find: String,
    pick: Option<usize>,
    /// Being moved or resized: which, resized, and how it was.
    drag: Option<(usize, bool, [i32; 4], egui::Pos2)>,
    past: Vec<Boards>,
    limits: (Option<usize>, [String; 2]),
}

impl Desk {
    pub fn new(o: &Opts) -> Self {
        Self { boards: Boards::load(o), edit: std::env::var_os("SORTIESCOPE_PANEL").is_some(), tab: "Add", find: String::new(), pick: None, drag: None, past: vec![], limits: (None, Default::default()) }
    }

    /// The arrow keys belong to the picked piece then.
    pub fn busy(&self) -> bool {
        self.edit && self.pick.is_some()
    }

    fn keep(&mut self) {
        self.past.push(self.boards.clone());
        if self.past.len() > 30 {
            self.past.remove(0);
        }
    }

    pub fn top_right(&mut self, ui: &mut Ui, o: &mut Opts) {
        if button(ui, if self.edit { "Done" } else { "Edit" }, self.edit) {
            (self.edit, self.pick, self.tab) = (!self.edit, None, "Add");
        }
        let names: Vec<(String, String)> = self.boards.list.iter().enumerate().map(|(i, b)| (i.to_string(), b.name.clone())).collect();
        let names: Vec<(&str, &str)> = names.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let w: f32 = names.iter().map(|n| ui.painter().layout_no_wrap(n.1.into(), FontId::new(13.0, FontFamily::Name("semi".into())), INK).size().x + 22.0).sum::<f32>() + 6.0;
        let clicked = ui.allocate_ui_with_layout(Vec2::new(w.min(ui.available_width() - 40.0), 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| seg(ui, &names, &self.boards.cur.to_string())).inner;
        if let Some(i) = clicked.and_then(|i| i.parse().ok()) {
            (self.boards.cur, self.pick) = (i, None);
            self.boards.save(o);
        }
    }

    pub fn page(&mut self, ui: &mut Ui, s: &Scene) -> bool {
        let before = self.boards.clone();
        let all = ui.max_rect();
        let cell = Vec2::new(all.width() / W as f32, all.height() / H as f32);
        if self.edit {
            let p = ui.painter();
            (0..=W).for_each(|i| { p.vline(all.left() + i as f32 * cell.x, all.y_range(), Stroke::new(1.0, hex(0x23262e))); });
            (0..=H).for_each(|i| { p.hline(all.x_range(), all.top() + i as f32 * cell.y, Stroke::new(1.0, hex(0x23262e))); });
        }
        if self.boards.items().is_empty() {
            ui.painter().text(all.center(), egui::Align2::CENTER_CENTER, "Empty dashboard. Press Edit and add pieces.", FontId::proportional(16.0), DIM);
        }
        for i in 0..self.boards.items().len() {
            let p = self.boards.items()[i].clone();
            let r = place(all, p.at);
            piece(ui, r, &p, s);
            if !self.edit {
                continue;
            }
            let hold = ui.interact(r, ui.scope_id().with(("piece", self.boards.cur, i)), Sense::click_and_drag());
            hold.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}. Arrow keys move it, Shift and arrows resize it, Delete removes it.", gauges::name(&p.kind))));
            let c = r.max - Vec2::splat(4.0);
            for d in [5.0, 10.0] {
                ui.painter().line_segment([c - Vec2::new(d, 0.0), c - Vec2::new(0.0, d)], Stroke::new(1.8, hex(0x8b93a1)));
            }
            if hold.has_focus() {
                self.pick = Some(i);
                ui.memory_mut(|m| m.set_focus_lock_filter(hold.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
            }
            let on = self.pick == Some(i);
            if on || hold.hovered() {
                ui.painter().rect_stroke(r, 9, if on { Stroke::new(2.0, LIME) } else { Stroke::new(1.0, hex(0x6b7280)) }, StrokeKind::Inside);
            }
            let corner = |at: egui::Pos2| at.x > r.right() - 24.0 && at.y > r.bottom() - 24.0;
            if hold.is_pointer_button_down_on() && self.drag.is_none() {
                let from = hold.interact_pointer_pos().unwrap_or(r.center());
                self.keep();
                self.drag = Some((i, corner(from), p.at, from));
                (self.pick, self.tab) = (Some(i), "Piece");
                hold.request_focus();
            }
            let size = hold.hover_pos().is_some_and(corner) || self.drag.is_some_and(|d| d.1);
            hold.on_hover_cursor(if size { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::Move });
        }
        if let Some((i, size, was, from)) = self.drag {
            let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.any_down()));
            if let (Some(at), Some(p)) = (at, self.boards.items().get_mut(i)) {
                let (a, b) = (((at.x - from.x) / cell.x).round() as i32, ((at.y - from.y) / cell.y).round() as i32);
                p.at = if size { inside([was[0], was[1], (was[2] + a).min(W - was[0]), (was[3] + b).min(H - was[1])]) } else { inside([was[0] + a, was[1] + b, was[2], was[3]]) };
            }
            if !down {
                self.drag = None;
                // A click that moved nothing is nothing to undo.
                if self.past.last() == Some(&self.boards) {
                    self.past.pop();
                }
            }
        }
        if let (true, Some(i)) = (self.busy() && self.drag.is_none(), self.pick) {
            let typing = ui.ctx().egui_wants_keyboard_input();
            let (dx, dy, shift, gone) = ui.input(|k| {
                let n = |key| k.num_presses(key) as i32;
                (n(egui::Key::ArrowRight) - n(egui::Key::ArrowLeft), n(egui::Key::ArrowDown) - n(egui::Key::ArrowUp), k.modifiers.shift, k.key_pressed(egui::Key::Delete))
            });
            if !typing && gone {
                self.keep();
                self.boards.items().remove(i);
                self.pick = None;
            } else if !typing && (dx, dy) != (0, 0) {
                self.keep();
                let [x, y, w, h] = self.boards.items()[i].at;
                self.boards.items()[i].at = inside(if shift { [x, y, w + dx, h + dy] } else { [x + dx, y + dy, w, h] });
            }
        }
        self.drag.is_none() && self.boards != before || self.drag.is_none() && self.past.last().is_some_and(|b| *b != self.boards)
    }

    /// The panel on the right while editing.
    pub fn choices(&mut self, ui: &mut Ui, metric: bool) -> bool {
        let before = self.boards.clone();
        ui.horizontal(|ui| {
            if let Some(t) = seg(ui, &[("Add", "Add"), ("Piece", "Piece"), ("Boards", "Dashboards")], self.tab) {
                self.tab = ["Add", "Piece", "Boards"].into_iter().find(|x| *x == t).unwrap_or("Add");
            }
            ui.add_enabled_ui(!self.past.is_empty(), |ui| if button(ui, "Undo", false) {
                if let Some(b) = self.past.pop() {
                    (self.boards, self.pick) = (b, None);
                }
            });
        });
        let undone = self.boards != before;
        match self.tab {
            "Add" => self.add_tab(ui),
            "Piece" => self.piece_tab(ui, metric),
            _ => self.boards_tab(ui),
        }
        if self.boards != before && !undone {
            self.past.push(before);
            return true;
        }
        undone
    }

    fn add_tab(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        field(ui, &mut self.find, "Find a piece", 288.0);
        ui.label(dim(format!("{} pieces. Click to add, then drag it. Pull the corner to resize.", PIECES.len() + VALS.len())).size(13.0));
        let want = self.find.trim().to_lowercase();
        let all: Vec<(String, &str, &str)> = PIECES.iter().map(|p| (p.0.to_string(), p.1, p.2)).chain(VALS.iter().map(|v| (format!("v.{}", v.0), v.1, v.2))).filter(|p| format!("{} {}", p.1, p.2).to_lowercase().contains(&want)).collect();
        let mut groups: Vec<&str> = all.iter().map(|p| p.2).collect();
        groups.dedup();
        for g in groups {
            title(ui, g);
            let list: Vec<_> = all.iter().filter(|p| p.2 == g).collect();
            if let Some(i) = two(ui, &list.iter().map(|p| (p.1, false)).collect::<Vec<_>>()) {
                self.pick = Some(self.boards.add(new(&list[i].0)));
            }
        }
        if all.is_empty() {
            ui.label(dim("No piece has that name."));
        }
    }

    fn piece_tab(&mut self, ui: &mut Ui, metric: bool) {
        ui.add_space(8.0);
        let Some(i) = self.pick.filter(|i| *i < self.boards.items().len()) else {
            ui.label(big("No piece picked", 18.0));
            ui.label(dim("Click a piece on the dashboard to change it."));
            return;
        };
        let p = &mut self.boards.items()[i];
        ui.label(big(gauges::name(&p.kind), 18.0));
        let number = p.kind.strip_prefix("v.").and_then(val);
        if number.is_some() {
            title(ui, "Look");
            if let Some(v) = seg(ui, &["Number", "Bar", "Dial", "Graph"].map(|v| (v, v)), &p.look) {
                p.look = v;
            }
        }
        title(ui, "Colour");
        if let Some(v) = seg(ui, &TINTS.map(|t| (t.0, t.0)), &p.color) {
            p.color = v;
        }
        title(ui, "Title");
        check(ui, &mut p.title, "Show the title");
        if p.kind == "note" {
            title(ui, "Text");
            field(ui, &mut p.text, "Your note", 288.0);
        }
        if let Some(v) = number.filter(|v| v.3 != Unit::Time) {
            let unit = sortiescope::facts::scale(v.3, metric).1;
            title(ui, &if unit.is_empty() { "Turn yellow".to_string() } else { format!("Turn yellow, in {unit}") });
            let text = |v: Option<f64>| v.map_or(String::new(), |v| v.to_string());
            let limits = &mut self.limits;
            let p = &mut self.boards.list[self.boards.cur].items[i];
            if limits.0 != Some(i) {
                *limits = (Some(i), [text(p.low), text(p.high)]);
            }
            ui.horizontal(|ui| for (k, name) in ["Below", "Above"].into_iter().enumerate() {
                ui.vertical(|ui| {
                    ui.label(dim(name).size(13.0));
                    if field(ui, &mut limits.1[k], "Off", 126.0) {
                        let v = limits.1[k].trim().replace(',', ".").parse().ok();
                        *(if k == 0 { &mut p.low } else { &mut p.high }) = v;
                    }
                });
            });
        } else {
            self.limits.0 = None;
        }
        ui.add_space(12.0);
        match two(ui, &[("Pop out", false), ("Make a copy", false), ("Bring to front", false), ("Remove", true)]) {
            Some(0) => {
                let p = self.boards.items()[i].clone();
                self.boards.out.push((p, String::new()));
            }
            Some(1) => {
                let p = self.boards.items()[i].clone();
                self.pick = Some(self.boards.add(p));
            }
            Some(2) => {
                let p = self.boards.items().remove(i);
                self.boards.items().push(p);
                self.pick = Some(self.boards.items().len() - 1);
            }
            Some(_) => {
                self.boards.items().remove(i);
                self.pick = None;
            }
            None => {}
        }
        if self.limits.0 != self.pick {
            self.limits.0 = None;
        }
    }

    fn boards_tab(&mut self, ui: &mut Ui) {
        title(ui, "Name");
        let b = &mut self.boards;
        let cur = b.cur;
        if field(ui, &mut b.list[cur].name, "Dashboard", 288.0) {
            b.list[cur].name = b.list[cur].name.chars().take(18).collect();
        }
        title(ui, "New dashboard from");
        let from: Vec<&str> = NAMES.into_iter().chain(["This one", "Empty"]).collect();
        if let Some(i) = two(ui, &from.iter().map(|n| (*n, false)).collect::<Vec<_>>()) {
            let items = if from[i] == "This one" { b.items().clone() } else { start(from[i]) };
            b.list.push(Board { name: format!("New {}", b.list.len() + 1), items });
            (b.cur, self.pick) = (b.list.len() - 1, None);
        }
        title(ui, "This dashboard");
        match two(ui, &[("Remove all pieces", false), ("Delete dashboard", true)]) {
            Some(0) => (b.items().clear(), self.pick = None).0,
            Some(_) if b.list.len() > 1 => {
                b.list.remove(b.cur);
                (b.cur, self.pick) = (0, None);
            }
            _ => {}
        }
        ui.label(dim("Undo brings back what you removed.").size(13.0));
    }
}

/// Buttons in two columns. Gives back which one was clicked. The second part of each: red.
fn two(ui: &mut Ui, list: &[(&str, bool)]) -> Option<usize> {
    let mut out = None;
    let w = (ui.available_width() - 5.0) / 2.0;
    for (n, pair) in list.chunks(2).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (k, (name, red)) in pair.iter().enumerate() {
                let g = ui.painter().layout((*name).into(), FontId::new(13.0, FontFamily::Name("semi".into())), if *red { RED } else { INK }, w - 18.0);
                let (r, b) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
                b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *name));
                ui.painter().rect_filled(r, 7, if b.hovered() { HOVER } else { RAISE });
                ui.painter().galley(egui::pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0), g, INK);
                focus(ui, &b);
                if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    out = Some(n * 2 + k);
                }
            }
        });
    }
    out
}

/// One piece in its box.
pub fn piece(ui: &Ui, r: Rect, p: &Piece, s: &Scene) {
    let g = ui.painter_at(r);
    g.rect(r, 9, DEEP, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let mut body = r.shrink2(Vec2::new(10.0, 8.0));
    if p.title {
        let font = |f: &str| FontId::new(12.0, FontFamily::Name(f.into()));
        let name = g.layout_no_wrap(gauges::name(&p.kind).into(), font("semi"), DIM);
        let room = body.width() - name.size().x - 8.0;
        g.galley(egui::pos2(body.left(), r.top() + 7.0), name, DIM);
        let (text, c) = gauges::say(p, s, &Look { color: TINTS.iter().find(|t| t.0 == p.color).map_or(LIME, |t| t.1), ..Look::of(s.opts, "") });
        if room > 30.0 && !text.is_empty() {
            let mut job = egui::text::LayoutJob::simple_singleline(text, font("semi"), c);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            let say = g.layout_job(job);
            g.galley(egui::pos2(body.right() - say.size().x, r.top() + 7.0), say, c);
        }
        body.min.y = r.top() + 28.0;
    }
    if body.width() > 24.0 && body.height() > 14.0 {
        gauges::draw(&Pic::new(&g, body, 0, 1.0, Look::of(s.opts, "").text), p, s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boards_survive_the_settings_file() {
        let mut o = Opts::default();
        let mut b = Boards::load(&o);
        assert_eq!(b.list.len(), 4);
        for (kind, at) in b.list.iter().flat_map(|b| &b.items).map(|p| (&p.kind, p.at)) {
            assert!(at == inside(at) && !gauges::name(kind).is_empty(), "{kind}");
        }
        b.cur = 1;
        let i = b.add(Piece { text: "Flaps, 300 | kt\tx".into(), low: Some(-1.5), look: "Dial".into(), title: false, ..new("note") });
        b.out.push((new("v.g"), "1,2,3,4".into()));
        b.save(&mut o);
        let c = Boards::load(&o);
        assert_eq!((c.cur, c.list[1].items[i].text.as_str(), c.list[1].items[i].low, c.out.len()), (1, "Flaps, 300   kt x", Some(-1.5), 1));
        assert_eq!(c.list[0], b.list[0]);
        o.set("dash.boards", "Mine|v.g,99,99,0,0,1,Lime,Dial,,,|nothing,1,1,1,1,1,,,,,|broken");
        let c = Boards::load(&o);
        assert_eq!((c.list.len(), c.list[0].items.len(), c.list[0].items[0].at), (1, 1, [22, 12, 2, 2]));
    }

    #[test]
    fn new_pieces_take_a_free_place() {
        let mut b = Boards { cur: 0, list: vec![Board { name: "A".into(), items: vec![] }], out: vec![] };
        for _ in 0..42 {
            b.add(new("v.g"));
        }
        let cells = b.list[0].items.iter().flat_map(|p| (p.at[0]..p.at[0] + p.at[2]).flat_map(|x| (p.at[1]..p.at[1] + p.at[3]).map(move |y| (x, y)))).collect::<std::collections::HashSet<_>>();
        assert_eq!(cells.len(), (W * H) as usize);
        assert_eq!(b.add(new("rwr")), 42);
    }
}
