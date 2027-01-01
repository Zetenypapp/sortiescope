//! Colours, fonts and the few widgets, as in mockup/project/Main.dc.html.
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;

pub const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
pub const BG: Color32 = hex(0x101115);
pub const DEEP: Color32 = hex(0x0c0d10);
pub const PANEL: Color32 = hex(0x17191e);
pub const RAISE: Color32 = hex(0x22252c);
pub const HOVER: Color32 = hex(0x30343d);
pub const LINE: Color32 = hex(0x2a2d35);
pub const INK: Color32 = hex(0xf1f3f6);
pub const DIM: Color32 = hex(0xa0a7b3);
pub const GREY: Color32 = hex(0x59606c);
pub const LIME: Color32 = hex(0xc8f53c);
pub const BLUE: Color32 = hex(0x5cb0ff);
pub const RED: Color32 = hex(0xff5c70);
pub const YELLOW: Color32 = hex(0xffd84d);

pub fn style(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    for (name, data) in [("inter", include_bytes!("../assets/Inter-Medium.ttf").as_slice()), ("semi", include_bytes!("../assets/Inter-SemiBold.ttf")), ("grotesk", include_bytes!("../assets/SpaceGrotesk-Bold.ttf"))] {
        f.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(data)));
    }
    // Names from DCS can be in any script.
    let mut rest = f.families[&FontFamily::Proportional].clone();
    for (name, file) in [("segoe", "segoeui.ttf"), ("cjk", "msyh.ttc")] {
        if let Ok(b) = std::fs::read(format!("C:\\Windows\\Fonts\\{file}")) {
            f.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(b)));
            rest.push(name.into());
        }
    }
    for (family, first) in [(FontFamily::Proportional, "inter"), (FontFamily::Name("semi".into()), "semi"), (FontFamily::Name("big".into()), "grotesk")] {
        f.families.insert(family, std::iter::once(first.to_string()).chain(rest.clone()).collect());
    }
    ctx.set_fonts(f);
    ctx.global_style_mut(|s| {
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        (v.panel_fill, v.window_fill, v.extreme_bg_color) = (BG, PANEL, DEEP);
        v.window_stroke = Stroke::new(1.0, LINE);
        v.override_text_color = Some(INK);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
            w.corner_radius = 7.into();
            w.bg_stroke = Stroke::NONE;
        }
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::new(14.0, FontFamily::Name("semi".into())));
        s.spacing.item_spacing = Vec2::new(12.0, 8.0);
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.interaction.selectable_labels = false;
    });
}

pub fn semi(s: impl Into<String>) -> RichText {
    RichText::new(s).family(FontFamily::Name("semi".into()))
}
pub fn big(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s).font(FontId::new(size, FontFamily::Name("big".into())))
}
pub fn dim(s: impl Into<String>) -> RichText {
    RichText::new(s).color(DIM)
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(11).inner_margin(egui::Margin::symmetric(20, 18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), add).inner
    }).inner
}

pub fn focus(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(2.0), 8, Stroke::new(2.0, Color32::WHITE), StrokeKind::Middle);
    }
}

pub fn button(ui: &mut Ui, text: &str, main: bool) -> bool {
    let (ink, fill, over) = if main { (BG, LIME, hex(0xdcff6b)) } else { (INK, RAISE, HOVER) };
    let on = ui.is_enabled();
    let g = ui.painter().layout_no_wrap(text.into(), FontId::new(14.0, FontFamily::Name("semi".into())), if on { ink } else { GREY });
    let (rect, r) = ui.allocate_exact_size(Vec2::new(g.size().x + 28.0, 36.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, text));
    ui.painter().rect_filled(rect, 7, if !on { PANEL } else if r.hovered() { over } else { fill });
    ui.painter().galley(rect.center() - g.size() / 2.0, g, ink);
    focus(ui, &r);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> bool {
    tick(ui, on, text, 0.0)
}
/// A check with its own background, to stand on a picture.
pub fn chip(ui: &mut Ui, on: &mut bool, text: &str) -> bool {
    tick(ui, on, text, 11.0)
}
fn tick(ui: &mut Ui, on: &mut bool, text: &str, pad: f32) -> bool {
    let g = ui.painter().layout_no_wrap(text.into(), FontId::new(14.0, FontFamily::Name("semi".into())), INK);
    let (rect, mut r) = ui.allocate_exact_size(Vec2::new(g.size().x + 26.0 + pad * 2.0, 36.0), Sense::click());
    if pad > 0.0 {
        ui.painter().rect_filled(rect, 7, if r.hovered() { HOVER } else { RAISE });
    }
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, text));
    let b = egui::Rect::from_min_size(egui::pos2(rect.left() + pad, rect.center().y - 8.5), Vec2::splat(17.0));
    if *on {
        ui.painter().rect_filled(b, 4, LIME);
        let p = |x: f32, y: f32| b.min + Vec2::new(x, y) * (17.0 / 16.0);
        ui.painter().line(vec![p(3.5, 8.5), p(6.5, 11.5), p(12.5, 4.5)], Stroke::new(2.4, BG));
    } else {
        ui.painter().rect_stroke(b, 4, Stroke::new(1.5, hex(0x6b7280)), StrokeKind::Inside);
    }
    ui.painter().galley(egui::pos2(rect.left() + pad + 26.0, rect.center().y - g.size().y / 2.0), g, INK);
    focus(ui, &r);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).changed()
}

/// A few choices side by side. Gives back the one that was clicked.
pub fn seg(ui: &mut Ui, list: &[(&str, &str)], now: &str) -> Option<String> {
    let mut out = None;
    // A pill would run off a narrow panel, so it can break into rows.
    egui::Frame::new().fill(DEEP).corner_radius(8).inner_margin(3).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(2.0);
        ui.horizontal_wrapped(|ui| {
            for (key, name) in list {
                let on = *key == now;
                let g = ui.painter().layout_no_wrap((*name).into(), FontId::new(13.0, FontFamily::Name("semi".into())), Color32::PLACEHOLDER);
                let (rect, r) = ui.allocate_exact_size(Vec2::new(g.size().x + 20.0, 30.0), Sense::click());
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, *name));
                if on {
                    ui.painter().rect_filled(rect, 6, HOVER);
                }
                ui.painter().galley(rect.center() - g.size() / 2.0, g, if on || r.hovered() { Color32::WHITE } else { DIM });
                focus(ui, &r);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                    out = Some(key.to_string());
                }
            }
        });
    });
    out
}

/// A thin line with an upright grip, the value above it.
pub fn slide(ui: &mut Ui, name: &str, v: &mut f32, min: f32, max: f32, step: f32, text: &str) -> bool {
    ui.label(semi(text).size(13.0));
    let (rect, mut r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::click_and_drag());
    let before = *v;
    if let Some(p) = r.interact_pointer_pos() {
        let k = ((p.x - rect.left() - 5.0) / (rect.width() - 10.0)).clamp(0.0, 1.0);
        *v = (min + ((max - min) * k / step).round() * step).clamp(min, max);
    }
    if r.has_focus() {
        let d = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        *v = (*v + d * step).clamp(min, max);
    }
    if *v != before {
        r.mark_changed();
    }
    let value = *v as f64;
    r.widget_info(|| egui::WidgetInfo::slider(true, value, name));
    let x = rect.left() + 5.0 + (rect.width() - 10.0) * (*v - min) / (max - min);
    ui.painter().rect_filled(egui::Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 3.0)), 1, hex(0x434852));
    ui.painter().rect_filled(egui::Rect::from_center_size(egui::pos2(x, rect.center().y), Vec2::new(9.0, 17.0)), 3, hex(0xcdd2da));
    focus(ui, &r);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).changed()
}

/// A square button with a drawing on it, given on a 24 by 24 grid. Closed shapes are filled.
pub fn icon(ui: &mut Ui, name: &str, size: Vec2, main: bool, bare: bool, lines: &[&[(f32, f32)]], filled: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let (ink, fill, over) = if main { (BG, LIME, hex(0xdcff6b)) } else { (INK, RAISE, HOVER) };
    if !bare || r.hovered() {
        ui.painter().rect_filled(rect, 7, if r.hovered() { over } else { fill });
    }
    let at = |p: &(f32, f32)| rect.center() + (Vec2::new(p.0, p.1) - Vec2::splat(12.0)) * (18.0 / 24.0);
    for l in lines {
        let pts: Vec<_> = l.iter().map(at).collect();
        if filled {
            ui.painter().add(egui::Shape::convex_polygon(pts, ink, Stroke::NONE));
        } else {
            ui.painter().line(pts, Stroke::new(1.8, ink));
        }
    }
    focus(ui, &r);
    r.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Everything on one line, centred on it whatever comes first.
pub fn line<R>(ui: &mut Ui, h: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_height(h);
        add(ui)
    }).inner
}

/// A line above, a name on the left, something on the right.
pub fn row(ui: &mut Ui, name: &str, h: f32, right: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    let (l, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().hline(l.x_range(), l.center().y, Stroke::new(1.0, LINE));
    line(ui, h, |ui| {
        ui.label(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
}

/// One page button in the bar on the left.
pub fn tab(ui: &mut Ui, name: &str, on: bool, tall: f32) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), tall), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    let c = if on { LIME } else if r.hovered() { Color32::WHITE } else { DIM };
    let p = ui.painter();
    if on || r.hovered() {
        p.rect_filled(rect, 7, if on { RAISE } else { PANEL });
    }
    let o = egui::pos2(rect.left() + 8.0, rect.center().y - 9.0);
    let at = |x: f32, y: f32| o + Vec2::new(x, y) * (18.0 / 24.0);
    let s = Stroke::new(1.6, c);
    match name {
        "Flights" => {
            p.add(egui::Shape::closed_line(vec![at(4.0, 6.0), at(10.0, 6.0), at(12.0, 8.0), at(20.0, 8.0), at(20.0, 19.0), at(4.0, 19.0)], s));
        }
        "Sensors" => {
            p.circle_stroke(at(12.0, 12.0), 7.5, s);
            p.circle_stroke(at(12.0, 12.0), 3.4, s);
            p.line_segment([at(12.0, 12.0), at(18.0, 6.0)], s);
        }
        "Dashboard" => {
            for (a, b, c, d) in [(4.0, 4.0, 11.0, 13.0), (13.0, 4.0, 20.0, 9.0), (13.0, 11.0, 20.0, 20.0), (4.0, 15.0, 11.0, 20.0)] {
                p.add(egui::Shape::closed_line(vec![at(a, b), at(c, b), at(c, d), at(a, d)], s));
            }
        }
        "Route" => {
            p.circle_stroke(at(6.0, 18.5), 2.2, s);
            p.circle_stroke(at(18.0, 5.5), 2.2, s);
            p.line(vec![at(8.5, 18.5), at(15.0, 18.5), at(17.2, 17.5), at(18.0, 15.5), at(17.2, 13.2), at(15.0, 12.0), at(9.0, 12.0), at(6.8, 11.0), at(6.0, 9.0), at(6.8, 6.8), at(9.0, 5.5), at(15.5, 5.5)], s);
        }
        "Fuel" => {
            p.add(egui::Shape::closed_line(vec![at(5.0, 4.0), at(14.0, 4.0), at(14.0, 20.0), at(5.0, 20.0)], s));
            p.line_segment([at(5.0, 10.0), at(14.0, 10.0)], s);
            p.line(vec![at(14.0, 12.0), at(17.0, 12.0), at(17.0, 17.0), at(20.0, 17.0), at(20.0, 9.0), at(17.0, 6.0)], s);
        }
        "Map" => {
            p.add(egui::Shape::closed_line(vec![at(4.0, 6.0), at(9.3, 4.0), at(14.7, 6.0), at(20.0, 4.0), at(20.0, 18.0), at(14.7, 20.0), at(9.3, 18.0), at(4.0, 20.0)], s));
            p.line_segment([at(9.3, 4.0), at(9.3, 18.0)], s);
            p.line_segment([at(14.7, 6.0), at(14.7, 20.0)], s);
        }
        "Threat map" => {
            p.add(egui::Shape::closed_line(vec![at(12.0, 4.0), at(21.0, 20.0), at(3.0, 20.0)], s));
            p.line_segment([at(12.0, 10.0), at(12.0, 14.5)], s);
            p.circle_filled(at(12.0, 17.2), 1.1, c);
        }
        "Weapons" => {
            p.line(vec![at(5.0, 19.0), at(17.0, 7.0), at(20.0, 4.0)], s);
            p.line(vec![at(14.5, 4.5), at(15.0, 9.0), at(19.5, 9.5)], s);
            p.line(vec![at(4.0, 14.0), at(8.0, 16.0), at(10.0, 20.0)], s);
        }
        "HARM" => {
            p.line_segment([at(5.0, 19.0), at(16.0, 8.0)], s);
            p.line(vec![at(13.0, 6.5), at(19.0, 5.0), at(17.5, 11.0)], s);
            p.line(vec![at(4.5, 14.5), at(8.0, 16.0), at(9.5, 19.5)], s);
        }
        "Systems" => {
            p.circle_stroke(at(12.0, 12.0), 3.0, s);
            p.circle_stroke(at(12.0, 12.0), 6.0, s);
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::FRAC_PI_3;
                p.line_segment([at(12.0 + a.cos() * 8.0, 12.0 + a.sin() * 8.0), at(12.0 + a.cos() * 10.5, 12.0 + a.sin() * 10.5)], s);
            }
        }
        "Formation" => {
            for (x, y) in [(12.0, 4.0), (5.0, 13.0), (19.0, 13.0)] {
                p.line(vec![at(x - 3.5, y + 6.0), at(x, y), at(x + 3.5, y + 6.0)], s);
            }
        }
        "Missile defence" => {
            p.add(egui::Shape::closed_line(vec![at(12.0, 3.0), at(20.0, 6.0), at(19.0, 14.0), at(12.0, 21.0), at(5.0, 14.0), at(4.0, 6.0)], s));
        }
        "Controls" => {
            p.circle_stroke(at(12.0, 6.5), 2.8, s);
            p.line_segment([at(12.0, 10.0), at(12.0, 17.0)], s);
            p.add(egui::Shape::closed_line(vec![at(5.0, 17.0), at(19.0, 17.0), at(19.0, 21.0), at(5.0, 21.0)], s));
        }
        "Autopilot" => {
            p.circle_stroke(at(12.0, 12.0), 7.5, s);
            p.line(vec![at(3.0, 12.0), at(8.0, 12.0), at(10.0, 14.0), at(14.0, 14.0), at(16.0, 12.0), at(21.0, 12.0)], s);
            p.line_segment([at(12.0, 14.0), at(12.0, 17.0)], s);
        }
        "Landing" => {
            p.line_segment([at(3.0, 20.0), at(21.0, 20.0)], s);
            p.line(vec![at(14.0, 16.0), at(4.0, 10.0), at(4.0, 6.0), at(19.0, 15.0), at(14.0, 16.0)], s);
        }
        "Callouts" => {
            p.add(egui::Shape::closed_line(vec![at(4.0, 9.0), at(8.0, 9.0), at(13.0, 5.0), at(13.0, 19.0), at(8.0, 15.0), at(4.0, 15.0)], s));
            for r in [3.6, 6.8] {
                p.line((-5..=5).map(|i| { let a = i as f32 * 0.18; at(14.0 + a.cos() * r, 12.0 + a.sin() * r) }).collect(), s);
            }
        }
        "Cinema" => {
            p.add(egui::Shape::closed_line(vec![at(3.0, 9.0), at(21.0, 9.0), at(21.0, 20.0), at(3.0, 20.0)], s));
            p.add(egui::Shape::line(vec![at(3.0, 9.0), at(5.0, 4.0), at(21.0, 4.0), at(21.0, 9.0)], s));
            p.line_segment([at(10.0, 4.0), at(8.0, 9.0)], s);
            p.line_segment([at(16.0, 4.0), at(14.0, 9.0)], s);
        }
        "3D view" => {
            p.add(egui::Shape::closed_line(vec![at(12.0, 3.0), at(20.0, 7.5), at(20.0, 16.5), at(12.0, 21.0), at(4.0, 16.5), at(4.0, 7.5)], s));
            p.add(egui::Shape::line(vec![at(4.0, 7.5), at(12.0, 12.0), at(20.0, 7.5)], s));
            p.line_segment([at(12.0, 12.0), at(12.0, 21.0)], s);
        }
        "Analysis" => {
            p.line_segment([at(4.0, 4.0), at(4.0, 20.0)], s);
            p.line_segment([at(4.0, 20.0), at(20.0, 20.0)], s);
            p.add(egui::Shape::line(vec![at(7.0, 15.0), at(11.0, 10.0), at(14.0, 13.0), at(20.0, 6.0)], s));
        }
        "Tablet" => {
            p.add(egui::Shape::closed_line(vec![at(5.0, 3.0), at(19.0, 3.0), at(19.0, 21.0), at(5.0, 21.0)], s));
            p.line_segment([at(11.0, 18.0), at(13.0, 18.0)], s);
        }
        "MFD" => {
            for (a, b) in [(4.0, 20.0), (8.0, 16.0)] {
                p.add(egui::Shape::closed_line(vec![at(a, a), at(b, a), at(b, b), at(a, b)], s));
            }
            for x in [8.0, 12.0, 16.0] {
                p.line_segment([at(x, 2.0), at(x, 4.0)], s);
                p.line_segment([at(x, 20.0), at(x, 22.0)], s);
            }
        }
        "Record" => {
            p.circle_stroke(at(12.0, 12.0), 8.0 * 20.0 / 24.0, s);
            p.circle_stroke(at(12.0, 12.0), 3.0 * 20.0 / 24.0, s);
        }
        _ => {
            for (y, x, a, b) in [(7.0, 16.0, 13.0, 19.0), (17.0, 8.0, 5.0, 11.0)] {
                p.line_segment([at(4.0, y), at(a, y)], s);
                p.line_segment([at(b, y), at(20.0, y)], s);
                p.circle_stroke(at(x, y), 2.5, s);
            }
        }
    }
    p.text(egui::pos2(rect.left() + 34.0, rect.center().y), egui::Align2::LEFT_CENTER, name, FontId::new(13.5, FontFamily::Name("semi".into())), c);
    focus(ui, &r);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The jet with the lime dot.
pub fn logo(ui: &mut Ui, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let (k, p) = (size / 100.0, ui.painter());
    p.rect(r, CornerRadius::same((22.0 * k) as u8), BG, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let c = std::f32::consts::FRAC_1_SQRT_2 * 0.88;
    let at = |x: f32, y: f32| r.min + Vec2::new(46.0 + (x - y) * c, 55.0 + (x + y) * c) * k;
    let w = 14.0 * 0.88 * k;
    for line in [&[(0.0, -32.0), (0.0, 24.0)][..], &[(-31.0, 8.0), (0.0, -13.0), (31.0, 8.0)], &[(-14.0, 31.0), (0.0, 22.0), (14.0, 31.0)]] {
        let pts: Vec<_> = line.iter().map(|&(x, y)| at(x, y)).collect();
        pts.iter().for_each(|q| {
            p.circle_filled(*q, w / 2.0, Color32::WHITE);
        });
        p.line(pts, Stroke::new(w, Color32::WHITE));
    }
    p.circle_filled(r.min + Vec2::new(79.5, 21.5) * k, 8.6 * k, LIME);
}
