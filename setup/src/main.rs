// Sortiescope's setup: its own window in the app's look, running the normal NSIS installer silently
// underneath (files, shortcuts and uninstall are NSIS's). The same window as HotSwap's setup. See build.sh.
#![windows_subsystem = "windows"]

use eframe::egui::{self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::sync::{Arc, Mutex};
use std::time::Instant;

static NSIS: &[u8] = include_bytes!(env!("SORTIESCOPE_NSIS"));
const VERSION: &str = env!("CARGO_PKG_VERSION");

const BG: Color32 = Color32::from_rgb(0x10, 0x11, 0x15);
const SIDE: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0f);
const TILE: Color32 = Color32::from_rgb(0x10, 0x11, 0x15);
const LINE: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x36);
const RAISE: Color32 = Color32::from_rgb(0x25, 0x28, 0x2e);
const INK: Color32 = Color32::from_rgb(0xf2, 0xf3, 0xf5);
const DIM: Color32 = Color32::from_rgb(0x9a, 0x9f, 0xa8);
const LIME: Color32 = Color32::from_rgb(0xc8, 0xf5, 0x3c);
const BAD: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);

const STEPS: [&str; 3] = ["Privacy", "Folder", "Install"];

#[derive(Clone, PartialEq)]
enum Run {
    Idle,
    Busy(Instant),
    Done,
    Failed(String),
}

struct App {
    step: usize,
    dir: String,
    desktop: bool,
    launch: bool,
    run: Arc<Mutex<Run>>,
    /// Dev aid: SORTIESCOPE_SETUP_SHOT=<folder> saves each page as a .ppm off-screen, then quits (frames drawn, page).
    shot: Option<(String, u32, usize)>,
}

/// Where it is already, so an update replaces it, or else the usual place for one user.
fn default_dir() -> String {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (mut b, mut n) = ([0u16; 1024], 2048u32);
        if RegGetValueW(HKEY_CURRENT_USER, wide(r"Software\Sortiescope").as_ptr(), wide("Folder").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut n) == 0 && n > 2 {
            return String::from_utf16_lossy(&b[..n as usize / 2 - 1]);
        }
    }
    format!("{}\\Sortiescope", std::env::var("LOCALAPPDATA").unwrap_or_else(|_| "C:\\".into()))
}

fn fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, bytes) in [("body", &include_bytes!("../../assets/Inter-Medium.ttf")[..]), ("head", &include_bytes!("../../assets/SpaceGrotesk-Bold.ttf")[..])] {
        defs.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let mut stack = vec![name.to_string()];
        stack.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), stack);
    }
    defs.families.entry(FontFamily::Proportional).or_default().insert(0, "body".into());
    ctx.set_fonts(defs);
    let mut style = (*ctx.global_style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.extreme_bg_color = RAISE;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = LIME.gamma_multiply(0.5);
    v.selection.stroke = Stroke::new(1.0, LIME);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.corner_radius = CornerRadius::same(8);
        w.bg_stroke = Stroke::NONE;
    }
    v.widgets.inactive.bg_fill = RAISE;
    v.widgets.inactive.weak_bg_fill = RAISE;
    v.widgets.hovered.bg_fill = LINE;
    v.widgets.hovered.weak_bg_fill = LINE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.5, INK);
    // Checkbox boxes need an edge to show on the dark page.
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4f, 0x58));
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, LIME);
    v.widgets.active.fg_stroke = Stroke::new(1.5, LIME);
    style.visuals = v;
    style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(15.0));
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(16.0, 9.0);
    ctx.set_global_style(style);
}

fn head(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("head".into()))
}

/// The jet, the same lines as `kit::logo` in the app.
fn logo(p: &egui::Painter, r: Rect) {
    let k = r.width() / 100.0;
    p.rect(r, 22.0 * k, TILE, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let c = std::f32::consts::FRAC_1_SQRT_2 * 0.88;
    let at = |x: f32, y: f32| r.min + Vec2::new(46.0 + (x - y) * c, 55.0 + (x + y) * c) * k;
    let w = 14.0 * 0.88 * k;
    for line in [&[(0.0, -32.0), (0.0, 24.0)][..], &[(-31.0, 8.0), (0.0, -13.0), (31.0, 8.0)], &[(-14.0, 31.0), (0.0, 22.0), (14.0, 31.0)]] {
        let pts: Vec<_> = line.iter().map(|&(x, y)| at(x, y)).collect();
        for q in &pts {
            p.circle_filled(*q, w / 2.0, Color32::WHITE);
        }
        p.line(pts, Stroke::new(w, Color32::WHITE));
    }
    p.circle_filled(r.min + Vec2::new(79.5, 21.5) * k, 8.6 * k, LIME);
}

fn lime_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).font(head(15.0)).color(TILE)).fill(LIME).corner_radius(8).min_size(Vec2::new(130.0, 40.0)))
}

fn plain_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).font(head(15.0))).corner_radius(8).min_size(Vec2::new(100.0, 40.0)))
}

impl App {
    fn install(&mut self) {
        *self.run.lock().unwrap() = Run::Busy(Instant::now());
        let (run, dir, desktop) = (self.run.clone(), self.dir.trim().to_string(), self.desktop);
        std::thread::spawn(move || {
            let tmp = std::env::temp_dir().join(format!("sortiescope-setup-{}.exe", std::process::id()));
            let result = (|| -> Result<(), String> {
                std::fs::write(&tmp, NSIS).map_err(|e| format!("Couldn't unpack the installer: {e}"))?;
                let mut cmd = std::process::Command::new(&tmp);
                cmd.arg("/S");
                if !desktop {
                    cmd.arg("/NS");
                }
                // NSIS wants /D last and unquoted, even with spaces.
                #[cfg(windows)]
                std::os::windows::process::CommandExt::raw_arg(&mut cmd, format!("/D={dir}"));
                let status = cmd.status().map_err(|e| format!("Couldn't start the installer: {e}"))?;
                match status.code() {
                    Some(0) => Ok(()),
                    Some(3) => Err("Sortiescope is open. Close it and try again.".into()),
                    Some(4) => Err("Windows doesn't let it write to that folder. Pick another one.".into()),
                    c => Err(format!("The installer stopped (code {}).", c.unwrap_or(-1))),
                }
            })();
            let _ = std::fs::remove_file(&tmp);
            *run.lock().unwrap() = match result {
                Ok(()) => Run::Done,
                Err(e) => Run::Failed(e),
            };
        });
    }

    fn page(&mut self, ui: &mut egui::Ui, run: &Run) {
        let (title, sub) = match (self.step, run) {
            (0, _) => ("YOUR FLIGHTS STAY YOURS", "Sortiescope doesn't send anything anywhere."),
            (1, _) => ("WHERE TO PUT IT", "Your recordings and settings aren't stored here."),
            (_, Run::Done) => ("SORTIESCOPE IS READY", "One step is left, inside the app."),
            (_, Run::Failed(_)) => ("SOMETHING WENT WRONG", "Sortiescope wasn't installed."),
            _ => ("INSTALLING SORTIESCOPE", "This only takes a moment."),
        };
        ui.label(RichText::new(title).font(head(34.0)).color(INK));
        ui.label(RichText::new(sub).color(DIM));
        ui.add_space(26.0);
        match self.step {
            0 => {
                ui.label("No account, no ads, no tracking, no upload. Sortiescope only listens to DCS on this PC. The Tablet page shares with your own network, and only while you turn it on.");
                ui.add_space(8.0);
                ui.label(RichText::new("Free and open source. Not affiliated with Eagle Dynamics.").color(DIM));
            }
            1 => {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.dir).desired_width(ui.available_width() - 110.0).margin(Vec2::new(10.0, 9.0)));
                    if plain_button(ui, "Change").clicked() {
                        if let Some(d) = rfd::FileDialog::new().set_directory(&self.dir).pick_folder() {
                            self.dir = d.join("Sortiescope").display().to_string();
                        }
                    }
                });
                ui.add_space(8.0);
                ui.checkbox(&mut self.desktop, "Add a desktop shortcut");
            }
            _ => {
                let (frac, text) = match run {
                    Run::Busy(t) => (1.0 - (-t.elapsed().as_secs_f32() / 4.0).exp() * 0.95, "Installing files…".to_string()),
                    Run::Done => (1.0, "Done.".to_string()),
                    Run::Failed(e) => (1.0, e.clone()),
                    Run::Idle => (0.0, String::new()),
                };
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0), Sense::hover());
                ui.painter().rect_filled(r, 3.0, RAISE);
                let fill = if matches!(run, Run::Failed(_)) { BAD } else { LIME };
                ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * frac, r.height())), 3.0, fill);
                ui.add_space(6.0);
                ui.label(RichText::new(text).color(if matches!(run, Run::Failed(_)) { BAD } else { DIM }));
                if matches!(run, Run::Done) {
                    ui.add_space(14.0);
                    ui.label("Open the Record page, press Add to DCS, then restart DCS. Every flight records by itself from then on.");
                    ui.add_space(6.0);
                    ui.checkbox(&mut self.launch, "Start Sortiescope now");
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        if let Some((dir, frames, page)) = self.shot.as_mut() {
            *frames += 1;
            self.step = (*page).min(2);
            *self.run.lock().unwrap() = match *page { 2 => Run::Busy(Instant::now() - std::time::Duration::from_secs(3)), 3 => Run::Done, 4 => Run::Failed("The installer stopped (code 2).".into()), _ => Run::Idle };
            ctx.request_repaint();
            if *frames == 4 {
                let out = format!("{dir}/page{page}.ppm");
                ctx.request_screenshot(move |img| {
                    let mut b = format!("P6\n{} {}\n255\n", img.size[0], img.size[1]).into_bytes();
                    b.extend(img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]));
                    let _ = std::fs::write(&out, b);
                });
            }
            if *frames == 8 {
                *page += 1;
                *frames = 0;
                if *page > 4 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        let run = self.run.lock().unwrap().clone();
        if matches!(run, Run::Busy(_)) {
            ctx.request_repaint();
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| {
            let full = ui.max_rect();
            let p = ui.painter().clone();
            // Title bar: drag to move, × to close (not while installing).
            let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), 48.0));
            let drag = ui.interact(bar, ui.scope_id().with("bar"), Sense::click_and_drag());
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            p.rect_filled(bar, 0.0, SIDE);
            p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, LINE));
            p.text(bar.left_center() + Vec2::new(20.0, 0.0), Align2::LEFT_CENTER, "Sortiescope Setup", FontId::proportional(14.0), INK);
            let x = Rect::from_center_size(bar.right_center() - Vec2::new(26.0, 0.0), Vec2::splat(32.0));
            let xr = ui.interact(x, ui.scope_id().with("x"), Sense::click());
            let busy = matches!(run, Run::Busy(_));
            let xc = if busy { LINE } else if xr.hovered() { INK } else { DIM };
            for (a, b) in [(Vec2::new(-6.0, -6.0), Vec2::new(6.0, 6.0)), (Vec2::new(-6.0, 6.0), Vec2::new(6.0, -6.0))] {
                p.line_segment([x.center() + a, x.center() + b], Stroke::new(1.6, xc));
            }
            if xr.clicked() && !busy {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }

            // Sidebar: mark, name, steps, version.
            let side = Rect::from_min_max(Pos2::new(full.left(), bar.bottom()), Pos2::new(full.left() + 220.0, full.bottom()));
            p.rect_filled(side, 0.0, SIDE);
            p.line_segment([side.right_top(), side.right_bottom()], Stroke::new(1.0, LINE));
            logo(&p, Rect::from_min_size(side.min + Vec2::new(24.0, 28.0), Vec2::splat(40.0)));
            let name = side.min + Vec2::new(76.0, 48.0);
            p.text(name, Align2::LEFT_CENTER, "Sortiescope", head(21.0), INK);
            let done = matches!(run, Run::Done);
            for (i, s) in STEPS.iter().enumerate() {
                let row = Rect::from_min_size(side.min + Vec2::new(14.0, 100.0 + i as f32 * 54.0), Vec2::new(side.width() - 28.0, 44.0));
                let current = i == self.step && !done;
                if current {
                    p.rect_filled(row, 8.0, RAISE);
                }
                let c = row.left_center() + Vec2::new(24.0, 0.0);
                if i < self.step || done {
                    p.circle_stroke(c, 10.0, Stroke::new(2.0, LIME));
                    p.line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(-1.5, 3.5)], Stroke::new(2.0, LIME));
                    p.line_segment([c + Vec2::new(-1.5, 3.5), c + Vec2::new(5.0, -3.5)], Stroke::new(2.0, LIME));
                } else if current {
                    p.circle_filled(c, 11.0, LIME);
                    p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), head(13.0), TILE);
                } else {
                    p.circle_stroke(c, 10.0, Stroke::new(1.5, LINE));
                    p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), head(12.0), DIM);
                }
                p.text(c + Vec2::new(22.0, 0.0), Align2::LEFT_CENTER, *s, head(16.0), if i <= self.step || done { INK } else { DIM });
            }
            p.text(side.left_bottom() + Vec2::new(24.0, -24.0), Align2::LEFT_CENTER, format!("Version {VERSION}"), FontId::proportional(13.0), DIM);

            // Page and buttons.
            let body = Rect::from_min_max(Pos2::new(side.right() + 40.0, bar.bottom() + 40.0), full.max - Vec2::new(40.0, 32.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(body.min, Pos2::new(body.right(), body.bottom() - 60.0))), |ui| {
                ui.set_width(body.width());
                self.page(ui, &run);
            });
            ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(body.left(), body.bottom() - 40.0), body.max)).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                match (self.step, &run) {
                    (0..=1, _) => {
                        let next = if self.step == 1 { "INSTALL" } else { "NEXT" };
                        if lime_button(ui, next).clicked() {
                            self.step += 1;
                            if self.step == 2 {
                                self.install();
                            }
                        }
                        if self.step > 0 && plain_button(ui, "BACK").clicked() {
                            self.step -= 1;
                        }
                    }
                    (_, Run::Done) => {
                        if lime_button(ui, "FINISH").clicked() {
                            if self.launch {
                                let _ = std::process::Command::new(std::path::Path::new(self.dir.trim()).join("sortiescope.exe")).spawn();
                            }
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    (_, Run::Failed(_)) => {
                        if lime_button(ui, "TRY AGAIN").clicked() {
                            self.install();
                        }
                        if plain_button(ui, "BACK").clicked() {
                            *self.run.lock().unwrap() = Run::Idle;
                            self.step = 1;
                        }
                    }
                    _ => {}
                }
            });
        });
    }
}

fn main() -> eframe::Result {
    let shot = std::env::var("SORTIESCOPE_SETUP_SHOT").ok();
    let mut viewport = egui::ViewportBuilder::default();
    if shot.is_some() {
        viewport = viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
    }
    let options = eframe::NativeOptions {
        viewport: viewport.with_title("Sortiescope Setup").with_inner_size([880.0, 600.0]).with_resizable(false).with_decorations(false),
        ..Default::default()
    };
    eframe::run_native("Sortiescope Setup", options, Box::new(|cc| {
        fonts(&cc.egui_ctx);
        Ok(Box::new(App { step: 0, dir: default_dir(), desktop: true, launch: true, run: Arc::new(Mutex::new(Run::Idle)), shot: shot.map(|d| (d, 0, 0)) }))
    }))
}
