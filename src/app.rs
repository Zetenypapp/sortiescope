//! The window: Flights, Record and Settings. The pages about one flight are in flying.rs.
use crate::flying::{Flying, View};
use crate::kit::*;
use eframe::egui::{self, Color32, Stroke, Ui, Vec2};
use sortiescope::{acmi, diary, file, install, land, library::{self, Entry, Summary}, record::Recorder, sample, settings::{self, Settings}};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub fn lock(r: &Mutex<Recorder>) -> MutexGuard<'_, Recorder> {
    r.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Flights,
    Record,
    Dash,
    Sensors,
    Mfd,
    Route,
    Fuel,
    Threats,
    Harm,
    Map,
    Weapons,
    Systems,
    Form,
    Defence,
    Hands,
    Auto,
    Landing,
    Voice,
    Tablet,
    Analysis,
    World,
    Cinema,
    Settings,
}

impl Page {
    /// The bar on the left: a heading, or none, and its pages.
    const GROUPS: [(&'static str, &'static [(Self, &'static str)]); 4] = [
        ("", &[(Self::Flights, "Flights"), (Self::Record, "Record"), (Self::Settings, "Settings")]),
        ("Fly", &[(Self::Dash, "Dashboard"), (Self::Map, "Map"), (Self::Threats, "Threat map"), (Self::Harm, "HARM"), (Self::Sensors, "Sensors"), (Self::Mfd, "MFD"), (Self::Weapons, "Weapons"), (Self::Systems, "Systems"), (Self::Fuel, "Fuel"), (Self::Route, "Route"), (Self::Auto, "Autopilot"), (Self::Form, "Formation"), (Self::Voice, "Callouts"), (Self::Tablet, "Tablet")]),
        ("Review", &[(Self::World, "3D view"), (Self::Analysis, "Analysis"), (Self::Defence, "Missile defence"), (Self::Hands, "Controls"), (Self::Landing, "Landing")]),
        ("Create", &[(Self::Cinema, "Cinema")]),
    ];
    fn view(self) -> Option<View> {
        match self { Self::Dash => Some(View::Dash), Self::Sensors => Some(View::Sensors), Self::Mfd => Some(View::Mfd), Self::Route => Some(View::Route), Self::Fuel => Some(View::Fuel), Self::Threats => Some(View::Threats), Self::Harm => Some(View::Harm), Self::Map => Some(View::Map), Self::Weapons => Some(View::Weapons), Self::Systems => Some(View::Systems), Self::Form => Some(View::Form), Self::Defence => Some(View::Defence), Self::Hands => Some(View::Hands), Self::Auto => Some(View::Auto), Self::Landing => Some(View::Landing), Self::Voice => Some(View::Voice), Self::Tablet => Some(View::Tablet), Self::Analysis => Some(View::Analysis), Self::World => Some(View::World), Self::Cinema => Some(View::Cinema), _ => None }
    }
}

enum Done {
    /// Path and size it was read at; the summary, or why it can't be read.
    Read(PathBuf, u64, Result<Summary, String>),
    /// Text for the user, and whether it went wrong.
    Said(String, bool),
}

struct Scripts {
    installed: bool,
    present: bool,
    others: Vec<&'static str>,
}

pub struct App {
    page: Page,
    flying: Flying,
    settings: Settings,
    recorder: Arc<Mutex<Recorder>>,
    port_error: Option<String>,
    scripts: Scripts,
    restart_dcs: bool,
    files: Vec<Entry>,
    looked: Option<Instant>,
    known: HashMap<PathBuf, (u64, Result<Summary, String>)>,
    reading: bool,
    busy: bool,
    sample: Summary,
    open: Option<PathBuf>,
    find: String,
    said: Option<(String, bool)>,
    closing: bool,
    tx: mpsc::Sender<Done>,
    rx: mpsc::Receiver<Done>,
    started: Instant,
    shot: bool,
}

const SAMPLE: &str = "\u{0}sample";

fn length(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
fn size(b: u64) -> String {
    match b {
        0..1_000_000 => format!("{} KB", b.div_ceil(1000)),
        1_000_000..10_000_000 => format!("{:.1} MB", b as f64 / 1e6),
        _ => format!("{} MB", b / 1_000_000),
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext, mut settings: Settings, recorder: Arc<Mutex<Recorder>>, port_error: Option<String>) -> Self {
        style(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let mut a = Self {
            page: Page::Record, flying: Flying::new(&mut settings.opts, recorder.clone(), cc.wgpu_render_state.clone()), scripts: Scripts { installed: false, present: false, others: vec![] }, settings, recorder, port_error, restart_dcs: false, files: vec![], looked: None,
            known: HashMap::new(), reading: false, busy: false, sample: library::summary(None, &sample::flight(), false), open: None, find: String::new(), said: None, closing: false, tx, rx, started: Instant::now(), shot: false,
        };
        a.look_at_scripts();
        a.log_start(cc);
        if a.scripts.installed {
            a.page = Page::Flights;
        }
        if let Ok(p) = std::env::var("SORTIESCOPE_PAGE") {
            a.page = match p.as_str() { "flights" => Page::Flights, "settings" => Page::Settings, "dash" => Page::Dash, "sensors" => Page::Sensors, "mfd" => Page::Mfd, "route" => Page::Route, "fuel" => Page::Fuel, "threats" => Page::Threats, "harm" => Page::Harm, "map" => Page::Map, "weapons" => Page::Weapons, "systems" => Page::Systems, "formation" => Page::Form, "defence" => Page::Defence, "controls" => Page::Hands, "auto" => Page::Auto, "landing" => Page::Landing, "voice" => Page::Voice, "tablet" => Page::Tablet, "analysis" => Page::Analysis, "world" => Page::World, "cinema" => Page::Cinema, _ => Page::Record };
        }
        if std::env::var_os("SORTIESCOPE_OPEN").is_some() {
            a.open = Some(SAMPLE.into());
        }
        if let Some(p) = std::env::var_os("SORTIESCOPE_PACKETS") {
            let data = std::fs::read(p).unwrap_or_default();
            let mut r = lock(&a.recorder);
            let mut rest = data.as_slice();
            while let Some(i) = rest.windows(3).position(|w| w == [0, 0, 0]) {
                r.feed(&rest[..i], Instant::now());
                rest = &rest[i + 3..];
            }
        }
        a
    }

    fn log_start(&self, cc: &eframe::CreationContext) {
        match &cc.wgpu_render_state {
            Some(r) => { let i = r.adapter.get_info(); log::info!(target: "card", "{} ({:?}, {:?}), driver {} {}", i.name, i.device_type, i.backend, i.driver, i.driver_info) }
            None => log::error!(target: "card", "No graphics card"),
        }
        log::info!(target: "app", "Screens (left, top, right, bottom): {:?}, scale {}", crate::flying::monitors(), cc.egui_ctx.pixels_per_point());
        let (d, s) = (&self.settings.dcs, &self.scripts);
        log::info!(target: "dcs", "Folder looks right: {}, our scripts are {}, other tools: {:?}", s.present, if s.installed { "up to date" } else if d.join(r"Scripts\Sortiescope\Export.lua").exists() { "there, but old or not turned on" } else { "not there" }, s.others);
    }

    fn look_at_scripts(&mut self) {
        let d = &self.settings.dcs;
        self.scripts = Scripts { installed: install::installed(d), present: settings::is_dcs(d), others: install::others(d) };
    }

    fn say(&mut self, text: impl Into<String>, bad: bool) {
        let text = text.into();
        log::log!(target: "app", if bad { log::Level::Warn } else { log::Level::Info }, "Told the user: {text}");
        self.said = Some((text, bad));
    }

    fn save_settings(&mut self) {
        diary::follow(&self.settings.opts);
        if let Err(e) = self.settings.save() {
            self.say(format!("Your settings could not be saved: {e}"), true);
        }
    }

    /// Work that takes a while, off the window's thread.
    fn work(&mut self, ctx: &egui::Context, f: impl FnOnce() -> Done + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn look_at_files(&mut self, ctx: &egui::Context) {
        if self.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.looked = Some(Instant::now());
            self.files = library::list(&self.settings.recordings);
        }
        let now = lock(&self.recorder).status.file.clone();
        self.files.retain(|f| Some(&f.path) != now.as_ref());
        if self.reading {
            return;
        }
        // One at a time: a two hour flight takes real memory to read.
        if let Some(f) = self.files.iter().find(|f| self.known.get(&f.path).is_none_or(|k| k.0 != f.bytes)).cloned() {
            self.reading = true;
            self.work(ctx, move || {
                let s = file::read(&f.path).map(|(flight, cut)| library::summary(Some(&f.path), &flight, cut > 0)).map_err(|e| e.to_string());
                Done::Read(f.path, f.bytes, s)
            });
        }
    }

    fn flights(&mut self, ui: &mut Ui) {
        self.look_at_files(ui.ctx());
        line(ui, 38.0, |ui| {
            ui.label(dim("Find"));
            egui::Frame::new().fill(DEEP).stroke(Stroke::new(1.0, LINE)).corner_radius(7).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.find).frame(egui::Frame::NONE).hint_text(dim("Name, aircraft or map")).desired_width(236.0));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(!self.busy, |ui| {
                    if button(ui, "Import .acmi", false) {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Tacview recording", &["acmi"]).pick_file() {
                            let to = self.settings.recordings.clone();
                            self.busy = true;
                            self.work(ui.ctx(), move || match library::import(&p, &to) {
                                Ok(_) => Done::Said(format!("Imported {}.", p.file_name().unwrap_or_default().to_string_lossy()), false),
                                Err(e) => Done::Said(format!("Could not import it: {e}."), true),
                            });
                        }
                    }
                });
                if button(ui, "Open folder", false) {
                    let _ = std::fs::create_dir_all(&self.settings.recordings);
                    let _ = std::process::Command::new("explorer").arg(&self.settings.recordings).spawn();
                }
            });
        });
        let want = self.find.trim().to_lowercase();
        let all: Vec<(PathBuf, Option<u64>, Option<Result<Summary, String>>)> = self.files.iter().map(|f| (f.path.clone(), Some(f.bytes), self.known.get(&f.path).map(|k| k.1.clone())))
            .chain([(SAMPLE.into(), None, Some(Ok(self.sample.clone())))])
            .filter(|(p, _, s)| want.is_empty() || match s {
                Some(Ok(s)) => format!("{} {} {}", s.name, s.aircraft, s.map).to_lowercase().contains(&want),
                _ => p.to_string_lossy().to_lowercase().contains(&want),
            }).collect();
        if all.is_empty() {
            ui.label(dim("No flight matches."));
        }
        for (path, bytes, s) in all {
            card(ui, |ui| self.flight(ui, &path, bytes, s));
        }
        if self.files.is_empty() && want.is_empty() {
            ui.label(dim("Your own flights show up here after your first recording. The sample is made up, so you can try things without DCS."));
        }
    }

    fn flight(&mut self, ui: &mut Ui, path: &Path, bytes: Option<u64>, s: Option<Result<Summary, String>>) {
        let file_name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let s = match s {
            Some(Ok(s)) => s,
            other => {
                ui.label(semi(file_name));
                ui.label(match other { Some(Err(e)) => egui::RichText::new(format!("Can't be read: {e}")).color(RED), _ => dim("Reading…") });
                return;
            }
        };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(104.0, 60.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 7, DEEP);
            let k = 50.0;
            for (blue, line) in s.paths.iter().rev() {
                let pts = line.iter().map(|p| r.center() + Vec2::new(p[0] - 0.5, p[1] - 0.5) * k).collect();
                ui.painter().line(pts, Stroke::new(2.0, if *blue { BLUE } else { RED }));
            }
            ui.add_space(6.0);
            let right = 86.0 * 3.0 + 350.0;
            ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - right).max(150.0), 60.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(egui::Label::new(semi(&s.name).size(16.0)).truncate());
                let when = if bytes.is_none() { "made-up flight".to_string() } else { s.when.clone() };
                ui.add(egui::Label::new(dim([s.aircraft.as_str(), s.map, when.as_str()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(", "))).truncate());
                if s.cut {
                    ui.add(egui::Label::new(egui::RichText::new("Recovered after a crash. The last moments may be missing.").color(LIME).size(13.0)).truncate());
                }
            });
            for (v, name) in [(length(s.seconds), "Length"), (s.kills.to_string(), if s.guessed { "Kills (est.)" } else { "Your kills" }), (bytes.map_or("None".into(), size), "Size")] {
                ui.allocate_ui_with_layout(Vec2::new(74.0, 44.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_min_width(74.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(semi(v));
                    ui.label(dim(name));
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let shown = self.open.as_deref() == Some(path);
                if button(ui, if shown { "Hide details" } else { "Details" }, false) {
                    self.open = (!shown).then(|| path.into());
                }
                if button(ui, "Open", true) {
                    self.flying.open(ui.ctx(), bytes.map(|_| path.into()), &self.settings.opts);
                    self.page = Page::Sensors;
                }
                ui.add_enabled_ui(!self.busy, |ui| {
                    if button(ui, "Export .acmi", false) {
                        self.export(ui.ctx(), path, bytes.is_none(), if bytes.is_none() { &s.name } else { &file_name });
                    }
                });
            });
        });
        if self.open.as_deref() == Some(path) {
            ui.add_space(8.0);
            ui.label(big(if bytes.is_none() { "What is in it" } else { "What DCS sent" }, 17.0));
            ui.spacing_mut().item_spacing.x = 32.0;
            ui.columns(2, |c| {
                let half = s.got.len().div_ceil(2);
                for (i, (name, v)) in s.got.iter().enumerate() {
                    row(&mut c[i / half], name, 24.0, |ui| {
                        ui.label(if v.is_empty() { semi("Nothing").color(YELLOW) } else { semi(v).color(LIME) });
                    });
                }
            });
        }
    }

    fn export(&mut self, ctx: &egui::Context, path: &Path, made_up: bool, name: &str) {
        let Some(to) = rfd::FileDialog::new().add_filter("Tacview, zipped", &["zip.acmi"]).add_filter("Tacview, text", &["txt.acmi"]).set_file_name(format!("{name}.zip.acmi")).save_file() else { return };
        let from = path.to_path_buf();
        self.busy = true;
        self.work(ctx, move || {
            let flight = if made_up { Ok(sample::flight()) } else { file::read(&from).map(|f| f.0) };
            match flight.and_then(|f| acmi::write(&to, &f)) {
                Ok(()) => Done::Said(format!("Saved {}. Sensor and engine data only exist in the Sortiescope file.", to.file_name().unwrap_or_default().to_string_lossy()), false),
                Err(e) => Done::Said(format!("Could not export it: {e}."), true),
            }
        });
    }

    fn record(&mut self, ui: &mut Ui) {
        let (s, off) = {
            let r = lock(&self.recorder);
            (r.status.clone(), r.waiting_for_start())
        };
        let ago = |t: Option<Instant>| t.map(|t| t.elapsed().as_secs_f64());
        let linked = ago(s.last_packet).is_some_and(|a| a < 3.0);
        let on = s.file.is_some();
        if linked {
            self.restart_dcs = false;
        }
        card(ui, |ui| {
            let (title, sub, c) = match (on, linked, off, self.scripts.installed) {
                (true, true, ..) => ("Recording", "If DCS or the PC crashes, you lose 2 seconds at most.", RED),
                (true, false, ..) => ("Paused", "DCS sends nothing right now. That is normal while the game is paused.", YELLOW),
                (false, true, true, _) => ("Not recording", "Press the button to record this flight.", GREY),
                (false, true, false, _) => ("Connected to DCS", "Recording begins as soon as there is something to record.", LIME),
                (false, false, _, true) if self.restart_dcs => ("Restart DCS once", "Then start a mission and recording begins by itself.", YELLOW),
                (false, false, true, true) => ("Waiting for DCS", "Start a mission, then press the button here to record.", GREY),
                (false, false, false, true) => ("Waiting for DCS", "Start a mission and recording begins by itself.", GREY),
                (false, false, _, false) => ("Not connected to DCS yet", "Press Add to DCS below. You only do this once.", GREY),
            };
            line(ui, 48.0, |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 11.0, c);
                ui.label(big(title, 38.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if on {
                        if button(ui, "Stop recording", false) {
                            lock(&self.recorder).stop();
                            self.looked = None;
                        }
                    } else if off && (linked || !self.settings.auto) && button(ui, "Start recording", true) {
                        lock(&self.recorder).start();
                    }
                });
            });
            ui.label(dim(sub).size(16.0));
            if on {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 44.0;
                    for (v, name) in [(length(s.seconds), "Recorded"), (s.objects.to_string(), "Objects"), (ago(s.last_save).map_or("Not yet".into(), |a| format!("{a:.1} s ago")), "Last saved"), (size(s.bytes), "File size"), (s.lost_packets.to_string(), "Lost packets")] {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(big(v, 25.0));
                            ui.label(dim(name));
                        });
                    }
                });
            }
            for e in s.error.iter().chain(&self.port_error) {
                ui.add_space(6.0);
                ui.label(semi(e).color(RED));
            }
        });
        ui.columns(2, |c| {
            card(&mut c[0], |ui| {
                ui.label(big("What this server allows", 17.0));
                for (i, name) in ["Your own aircraft", "Other objects and weapons", "Radar and sensors"].iter().enumerate() {
                    row(ui, name, 24.0, |ui| {
                        ui.label(match s.allowed.filter(|_| linked || on) {
                            None => semi("Not known yet").color(DIM),
                            Some(a) if a[i] => semi("Allowed").color(LIME),
                            Some(_) => semi("Blocked").color(RED),
                        });
                    });
                }
                ui.label(dim(match s.allowed.filter(|_| linked || on) {
                    None => "Each server decides this. It shows here once you join.",
                    Some([_, false, _]) => "This server hides other aircraft, so the replay will show only you.",
                    Some([true, true, true]) => "Everything DCS offers is being recorded.",
                    Some(_) => "The blocked parts will be missing from the recording.",
                }));
            });
            card(&mut c[1], |ui| self.connection(ui, on || linked));
        });
    }

    fn connection(&mut self, ui: &mut Ui, busy: bool) {
        ui.label(big("DCS connection", 17.0));
        row(ui, "Sortiescope in DCS", 24.0, |ui| {
            ui.label(if self.scripts.installed { semi("Added").color(LIME) } else { semi("Not added").color(YELLOW) });
        });
        row(ui, "Other tools found", 24.0, |ui| {
            ui.label(semi(if self.scripts.others.is_empty() { "None".into() } else { self.scripts.others.join(", ") }));
        });
        ui.add(egui::Label::new(dim(self.settings.dcs.display().to_string())).truncate());
        if !self.scripts.present {
            ui.label(semi("This does not look like your DCS folder. Pick it in Settings.").color(YELLOW));
        }
        ui.label(dim("Adds one line to Export.lua and keeps a backup of it. Your other tools keep working."));
        ui.add_space(4.0);
        if self.scripts.installed {
            ui.add_enabled_ui(!busy, |ui| {
                if button(ui, "Remove from DCS", false) {
                    match install::uninstall(&self.settings.dcs) {
                        Ok(()) => self.say("Removed. Your DCS folder is as it was before.", false),
                        Err(e) => self.say(format!("Could not remove everything: {e}"), true),
                    }
                    self.look_at_scripts();
                }
            });
        } else {
            ui.add_enabled_ui(self.scripts.present, |ui| {
                if button(ui, "Add to DCS", true) {
                    let done = install::install(&self.settings.dcs).and_then(|b| install::ground(&self.settings.dcs, self.settings.opts.on("ground.learn")).map(|_| b));
                    match done {
                        Ok(b) => {
                            self.restart_dcs = true;
                            self.say(b.map_or("Added. Restart DCS if it is running.".into(), |b| format!("Added. Your old Export.lua is saved as {}. Restart DCS if it is running.", b.file_name().unwrap_or_default().to_string_lossy())), false);
                        }
                        Err(e) => self.say(format!("Could not add it: {e}"), true),
                    }
                    self.look_at_scripts();
                }
            });
        }
    }

    fn settings_page(&mut self, ui: &mut Ui) {
        ui.columns(2, |c| {
            card(&mut c[0], |ui| {
                ui.label(big("Recording", 17.0));
                let a = check(ui, &mut self.settings.auto, "Record every flight by itself");
                let b = check(ui, &mut self.settings.weapons, "Record weapons");
                if a || b {
                    let mut r = lock(&self.recorder);
                    (r.auto, r.weapons) = (self.settings.auto, self.settings.weapons);
                    if a && self.settings.auto {
                        r.start();
                    } else if a && r.status.file.is_none() {
                        r.stop();
                    }
                    drop(r);
                    self.save_settings();
                }
                let (mut dcs, mut to) = (None, None);
                row(ui, "DCS folder", 40.0, |ui| {
                    if button(ui, "Change", false) {
                        dcs = rfd::FileDialog::new().set_title("Your DCS folder in Saved Games").set_directory(&self.settings.dcs).pick_folder();
                    }
                });
                ui.add(egui::Label::new(dim(self.settings.dcs.display().to_string())).truncate());
                row(ui, "Recordings folder", 40.0, |ui| {
                    if button(ui, "Change", false) {
                        to = rfd::FileDialog::new().set_title("Where recordings go").set_directory(&self.settings.recordings).pick_folder();
                    }
                });
                ui.add(egui::Label::new(dim(self.settings.recordings.display().to_string())).truncate());
                if let Some(d) = dcs {
                    if self.scripts.installed && d != self.settings.dcs {
                        self.say("Press Remove from DCS on the Record page first, then change the folder.", true);
                    } else {
                        self.settings.dcs = d;
                        self.look_at_scripts();
                        self.save_settings();
                    }
                }
                if let Some(d) = to {
                    lock(&self.recorder).set_folder(&d);
                    self.settings.recordings = d;
                    self.looked = None;
                    self.save_settings();
                }
            });
            c[0].add_space(16.0);
            card(&mut c[0], |ui| self.help(ui));
            card(&mut c[1], |ui| {
                ui.label(big("Units", 17.0));
                let units = seg(ui, &[("Aviation", "Aviation"), ("Metric", "Metric")], self.settings.opts.get("units"));
                if let Some(u) = units {
                    self.settings.opts.set("units", u);
                    self.save_settings();
                }
                ui.add_space(10.0);
                ui.label(big("Dragging in the 3D view", 17.0));
                for (key, name) in [("drag.x", "Invert left and right"), ("drag.y", "Invert up and down")] {
                    let mut on = self.settings.opts.on(key);
                    if check(ui, &mut on, name) {
                        self.settings.opts.set(key, on as u8);
                        self.save_settings();
                    }
                }
                ui.add_space(10.0);
                ui.label(big("The ground from DCS", 17.0));
                let mut on = self.settings.opts.on("ground.learn");
                if check(ui, &mut on, "Learn it while you fly") {
                    self.settings.opts.set("ground.learn", on as u8);
                    self.save_settings();
                    if let Err(e) = install::ground(&self.settings.dcs, on) {
                        self.say(format!("Can't tell DCS: {e}"), true);
                    }
                }
                let known: Vec<_> = land::learned().iter().map(|(n, k)| format!("{n} {k:.0} km²")).collect();
                ui.label(dim(if on && !self.scripts.installed { "Press Add to DCS on the Record page, then restart DCS.".into() } else if known.is_empty() { "Your maps get the heights of the game, about 60 km around where you fly. It stays on this PC.".into() } else { format!("Learned: {}", known.join(", ")) }));
                ui.add_space(10.0);
                ui.label(big("Privacy", 17.0));
                ui.label(dim("No account. Nothing is uploaded. Sortiescope only listens to DCS on this PC. The Tablet page shares with your own network, only while you turn it on."));
                ui.add_space(6.0);
                ui.label(dim(format!("Version {}", env!("CARGO_PKG_VERSION"))));
            });
        });
    }

    fn help(&mut self, ui: &mut Ui) {
        ui.label(big("Help and logs", 17.0));
        let (mut change, parts) = (vec![], self.settings.opts.on("log.on"));
        let mut one = |ui: &mut Ui, key: &'static str, name: &str| {
            let mut on = self.settings.opts.on(key);
            if check(ui, &mut on, name) {
                change.push((key, on as u8));
            }
        };
        one(ui, "log.on", "Advanced logging");
        if parts {
            ui.indent("parts", |ui| diary::PARTS.iter().for_each(|p| one(ui, p.0, p.1)));
        }
        ui.label(dim("Writes down what the app does, so a problem can be found later. Turn it on before you fly."));
        ui.add_space(6.0);
        one(ui, "log.flight", "Put my newest flight in the support file");
        if !change.is_empty() {
            change.into_iter().for_each(|(k, v)| self.settings.opts.set(k, v));
            self.save_settings();
        }
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!self.busy, |ui| {
                if button(ui, "Save support file", true) {
                    let name = chrono::Local::now().format("Sortiescope support %Y-%m-%d %H-%M.zip").to_string();
                    if let Some(to) = rfd::FileDialog::new().set_file_name(name).add_filter("Zip", &["zip"]).save_file() {
                        self.busy = true;
                        let now = lock(&self.recorder).status.file.clone();
                        let flight = self.settings.opts.on("log.flight").then(|| library::list(&self.settings.recordings).into_iter().map(|e| e.path).find(|p| Some(p) != now.as_ref())).flatten();
                        let s = self.settings.clone();
                        self.work(ui.ctx(), move || match diary::pack(&to, &s, flight.as_deref()) {
                            Ok(()) => Done::Said("Saved. Send that file to whoever helps you.".into(), false),
                            Err(e) => Done::Said(format!("Could not save it: {e}"), true),
                        });
                    }
                }
            });
            if button(ui, "Open log folder", false) {
                let _ = std::process::Command::new("explorer").arg(diary::folder()).spawn();
            }
        });
        ui.label(dim("In it: the logs, your settings and the lines about Sortiescope from the DCS log. Your Windows name and the tablet code are left out. A flight also holds the names of the pilots in it. Nothing is sent by itself."));
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(out) = std::env::var_os("SORTIESCOPE_SHOT") else { return };
        if self.shot || self.started.elapsed() < Duration::from_millis(1500 + if self.page.view().is_some() { 1500 } else { 0 }) {
            return ctx.request_repaint_after(Duration::from_millis(50));
        }
        self.shot = true;
        let c = ctx.clone();
        ctx.request_screenshot(move |i| {
            let mut b = format!("P6 {} {} 255\n", i.size[0], i.size[1]).into_bytes();
            b.extend(i.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]));
            let _ = std::fs::write(&out, b);
            c.send_viewport_cmd(egui::ViewportCommand::Close);
            c.request_repaint();
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let page = Page::GROUPS.iter().flat_map(|g| g.1).find(|p| p.0 == self.page).map_or("", |p| p.1);
        diary::drawing(Some(page));
        self.draw(ui, frame);
        diary::drawing(None);
        // The one before this: this one is not on the screen yet.
        if let Some(s) = frame.info().cpu_usage {
            diary::time(page, Duration::from_secs_f32(s));
        }
    }
}

impl App {
    fn draw(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshot(&ctx);
        #[cfg(debug_assertions)]
        if std::env::var_os("SORTIESCOPE_LOSE_GPU").is_some() && self.started.elapsed() > Duration::from_secs(2) {
            frame.wgpu_render_state().unwrap().device.destroy(); // what a driver restart looks like
        }
        let _ = frame;
        while let Ok(d) = self.rx.try_recv() {
            match d {
                Done::Read(p, bytes, s) => {
                    self.reading = false;
                    self.known.insert(p, (bytes, s));
                }
                Done::Said(s, bad) => {
                    (self.busy, self.looked) = (false, None);
                    self.say(s, bad);
                }
            }
        }
        let recording = lock(&self.recorder).status.file.is_some();
        if ctx.input(|i| i.viewport().close_requested()) && recording && !self.closing && !self.shot {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing = true;
        }
        if self.page.view().is_some() {
            self.look_at_files(&ctx);
        }
        let newest = self.files.first().map(|f| f.path.clone());
        {
            let mut s = self.flying.shared.lock().unwrap_or_else(|e| e.into_inner());
            if s.opts != self.settings.opts {
                s.opts = self.settings.opts.clone();
            }
        }
        self.flying.update(&ctx, self.page.view().is_some(), &self.recorder, &self.settings.opts, newest);
        if self.flying.windows(&ctx, &mut self.settings.opts) {
            self.save_settings();
        }
        egui::Panel::left("pages").exact_size(158.0).resizable(false).frame(egui::Frame::new().fill(DEEP).inner_margin(egui::Margin::symmetric(8, 8))).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            logo(ui, 40.0);
            ui.add_space(6.0);
            let rows: usize = Page::GROUPS.iter().map(|g| g.1.len()).sum();
            let tall = ((ui.available_height() - 78.0) / rows as f32 - 1.0).clamp(27.0, 34.0);
            // A low window has no room for all of them.
            egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                for (group, pages) in Page::GROUPS {
                    if !group.is_empty() {
                        ui.add_space(6.0);
                        ui.label(dim(group).size(12.0));
                    }
                    for (p, name) in pages {
                        if tab(ui, name, self.page == *p, tall) {
                            self.page = *p;
                            log::debug!(target: "app", "Page {name}");
                            self.look_at_scripts();
                        }
                    }
                }
            });
        });
        egui::Panel::top("top").exact_size(52.0).frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(16, 0))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(big(Page::GROUPS.iter().flat_map(|g| g.1).find(|p| p.0 == self.page).map_or("", |p| p.1), 19.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if recording {
                        ui.label(semi("Recording").color(RED));
                    } else {
                        let linked = lock(&self.recorder).status.last_packet.is_some_and(|t| t.elapsed() < Duration::from_secs(3));
                        ui.label(dim(if linked { "Connected to DCS" } else { "DCS not running" }));
                    }
                    if let Some(v) = self.page.view() {
                        if self.flying.top_right(ui, v, &mut self.settings.opts) {
                            self.save_settings();
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| self.flying.top(ui, v));
                    }
                });
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, LINE));
            if let Some(v) = self.page.view() {
                if self.flying.page(ui, v, &mut self.settings.opts) {
                    self.save_settings();
                }
                return;
            }
            egui::ScrollArea::vertical().id_salt(self.page as u8).auto_shrink(false).show(ui, |ui| {
                let side = ((ui.available_width() - 1120.0) / 2.0).clamp(26.0, 127.0) as i8;
                egui::Frame::new().inner_margin(egui::Margin::symmetric(side, 22)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    let mut hide = false;
                    if let Some((text, bad)) = &self.said {
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    hide = button(ui, "OK", false);
                                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(semi(text).color(if *bad { RED } else { INK })).wrap()));
                                });
                            });
                        });
                    }
                    if hide {
                        self.said = None;
                    }
                    match self.page {
                        Page::Flights => self.flights(ui),
                        Page::Record => self.record(ui),
                        Page::Settings => self.settings_page(ui),
                        _ => {} // drawn above
                    }
                });
            });
        });
        if self.closing {
            egui::Modal::new(egui::Id::unique("closing")).backdrop_color(Color32::from_black_alpha(170)).show(&ctx, |ui| {
                ui.set_width(380.0);
                ui.label(big("Still recording", 20.0));
                ui.label(dim("What you have so far is saved. If you close now, the rest of this flight is not recorded."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if button(ui, "Keep recording", true) {
                        self.closing = false;
                    }
                    if button(ui, "Stop and close", false) {
                        lock(&self.recorder).finish();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        }
        // Slow on purpose: the game needs the graphics card more than this window does.
        ctx.request_repaint_after(Duration::from_millis(if self.page == Page::Record { 250 } else { 1000 }));
    }
}
