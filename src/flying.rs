//! The pages that show a flight, live or recorded: which flight, which moment, Sensors and MFD.
use crate::app::lock;
use crate::calls::{self, Call, Say, Voice, CALLS};
use crate::tablet::{self, Link};
use crate::watch::{self, Moment, Shared};
use crate::atlas;
use crate::board::{self, Desk};
use crate::fuels;
use crate::pages::{self, More};
use crate::gauges::{self, Scene};
use crate::export::{self, Job, Progress};
use crate::gpu::Gpu;
use crate::graphs;
use crate::kit::*;
use crate::trips::{self, MapView};
use crate::scopes::{self, Look, Pic};
use eframe::egui::{self, Color32, FontFamily, FontId, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use sortiescope::facts::{self, Facts, Story};
use sortiescope::fight::{self, Pair, Study};
use sortiescope::film::{self, Shot};
use sortiescope::flight::{Flight, Side};
use sortiescope::now::{self, Kind, Now, Row, CODES};
use sortiescope::record::Recorder;
use sortiescope::screens::Screens;
use sortiescope::settings::Opts;
use sortiescope::world::{self, Cam, Eye, Picture, Show};
use sortiescope::{diary, file, library, sample};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum View {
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
}

struct Loaded {
    title: String,
    flight: Arc<Flight>,
    rows: Vec<Row>,
    story: Arc<Story>,
    study: Study,
}

pub struct Flying {
    pub live: bool,
    /// Live: stay at the newest moment.
    follow: bool,
    t: f64,
    playing: bool,
    speed: f64,
    /// None in it while nothing was opened yet, or why it can't be read.
    loaded: Result<Option<Loaded>, String>,
    loading: Option<String>,
    screens: Screens,
    live_screens: Screens,
    live_rows: (Option<Instant>, u32, Vec<Row>),
    pub now: Now,
    facts: Facts,
    live_story: (Option<Instant>, Story),
    live_study: Study,
    /// The Analysis page was drawn last time, so its numbers are needed.
    studying: bool,
    /// The two aircraft the user picked, the missile, and the start of the shown minutes.
    two: [Option<u64>; 2],
    shot: Option<usize>,
    win: f64,
    pair: Option<Pair>,
    gpu: Option<Gpu>,
    eye: Eye,
    picture: Option<Picture>,
    /// Speed, altitude, G, angle of attack and energy of the followed object, and whether they are measured.
    reads: Option<([f64; 5], bool, f64, f64)>,
    worlding: bool,
    /// Cinema: the shots, whether they were picked for this flight, the one that is open.
    film: Vec<Shot>,
    directed: bool,
    cut: usize,
    filming: bool,
    asking: bool,
    export: Option<Arc<Progress>>,
    frames: Vec<Picture>,
    story_wait: Duration,
    /// One set of numbers for every second, for the graphs.
    past: BTreeMap<i64, Facts>,
    past_screens: Screens,
    desk: Desk,
    /// What was or will be said in the open flight.
    calls: Vec<Call>,
    voice: Voice,
    spoken: f64,
    pub shared: Arc<Mutex<Shared>>,
    link: Arc<Mutex<Link>>,
    /// When the open recording last went to the tablet.
    sent: Option<Instant>,
    calls_tx: mpsc::Sender<(u64, Vec<Call>)>,
    calls_rx: mpsc::Receiver<(u64, Vec<Call>)>,
    /// Counts opened flights, so late callouts of an old one are dropped.
    opened: u64,
    /// How the option was when they were worked out.
    said_own: bool,
    view: MapView,
    /// Waypoint and landing the user clicked.
    way: Option<i32>,
    touch: Option<usize>,
    span: (f64, f64),
    grown: Option<usize>,
    panel: bool,
    tab: &'static str,
    find: String,
    heard: (HashSet<String>, HashSet<String>, HashSet<String>),
    settled: Option<Instant>,
    tx: mpsc::Sender<Result<Loaded, String>>,
    rx: mpsc::Receiver<Result<Loaded, String>>,
    /// Tests and screenshots never put a window on a monitor.
    quiet: bool,
    more: More,
}

const SPEEDS: [(&str, &str); 8] = [("0.1", "0.1x"), ("0.25", "0.25x"), ("0.5", "0.5x"), ("1", "1x"), ("2", "2x"), ("4", "4x"), ("8", "8x"), ("16", "16x")];

fn clock(t: f64) -> String {
    let s = t.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl Flying {
    pub fn new(o: &mut Opts, recorder: Arc<Mutex<Recorder>>, render: Option<eframe::egui_wgpu::RenderState>) -> Self {
        let (tx, rx) = mpsc::channel();
        let (calls_tx, calls_rx) = mpsc::channel();
        if !o.on("mfd.again") {
            (0..3).for_each(|i| o.set(&format!("mfd.pop{i}"), 0));
        }
        let shared = watch::start(recorder);
        let quiet = std::env::var_os("SORTIESCOPE_SHOT").is_some() || std::env::var_os("SORTIESCOPE_HIDDEN").is_some();
        Self {
            live: false, follow: true, t: 0.0, playing: false, speed: 1.0, loaded: Ok(None), loading: None, screens: Screens::default(), live_screens: Screens::default(), live_rows: (None, 0, vec![]), now: Now::default(), facts: Facts::default(), live_story: Default::default(), live_study: Study::default(), studying: false, two: [None; 2], shot: None, win: 0.0, pair: None, gpu: render.map(Gpu::window), eye: start_eye(), picture: None, reads: None, worlding: false, film: vec![], directed: false, cut: 0, filming: false, asking: std::env::var_os("SORTIESCOPE_PANEL").is_some(), export: None, frames: vec![], story_wait: Duration::from_secs(1), past: BTreeMap::new(), past_screens: Screens::default(), desk: Desk::new(o), calls: vec![], voice: Voice::new(), spoken: 0.0, link: tablet::start(shared.clone()), shared, sent: None, calls_tx, calls_rx, opened: 0, said_own: false, view: MapView::default(), way: None, touch: None, span: (0.0, 0.0),
            grown: None, panel: std::env::var_os("SORTIESCOPE_PANEL").is_some(), tab: "Screens", find: String::new(), heard: Default::default(), settled: None, tx, rx, quiet, more: More::default(),
        }
    }

    /// Opens a recording, or the sample without a path.
    pub fn open(&mut self, ctx: &egui::Context, path: Option<PathBuf>, o: &Opts) {
        if self.loading.is_some() {
            return;
        }
        self.live = false;
        self.loading = Some(path.as_ref().map_or("the sample flight".into(), |p| p.file_stem().unwrap_or_default().to_string_lossy().into_owned()));
        self.opened += 1;
        let (tx, ctx, later, id, o) = (self.tx.clone(), ctx.clone(), self.calls_tx.clone(), self.opened, o.clone());
        self.said_own = o.on("voice.own");
        std::thread::spawn(move || {
            let begin = Instant::now();
            let read = match &path { Some(p) => file::read(p).map(|f| f.0).map_err(|e| e.to_string()), None => Ok(sample::flight()) };
            if let Err(e) = &read {
                log::error!(target: "app", "A recording can't be read: {e}");
            }
            diary::time("reading a recording", begin.elapsed());
            let read = read.map(|f| (Arc::new(facts::story(&f)), Arc::new(f)));
            let again = read.as_ref().ok().cloned();
            let _ = tx.send(read.map(|(story, flight)| {
                let s = library::summary(path.as_deref(), &flight, false);
                Loaded { title: format!("{}, {}", s.name, s.map), rows: now::rows(&flight), study: fight::study(&flight, &story), story, flight }
            }));
            ctx.request_repaint();
            if let Some((story, f)) = again {
                let _ = later.send((id, calls::whole(&f, &story, &o)));
                ctx.request_repaint();
            }
        });
    }

    /// Before drawing, every frame. `showing` is false on pages without a flight.
    pub fn update(&mut self, ctx: &egui::Context, showing: bool, r: &Mutex<Recorder>, o: &Opts, newest: Option<PathBuf>) {
        while let Ok(l) = self.rx.try_recv() {
            self.loading = None;
            self.calls.clear();
            (self.screens, self.past, self.past_screens) = Default::default();
            self.heard = Default::default();
            (self.view, self.way, self.touch) = Default::default();
            // For test pictures: a clicked spot as "lat,lon".
            self.more.goal = std::env::var("SORTIESCOPE_GOAL").ok().and_then(|g| g.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))));
            (self.two, self.shot, self.pair, self.eye.who) = Default::default();
            if let Ok(l) = &l {
                self.t = l.flight.span().0;
                if let Some(s) = std::env::var("SORTIESCOPE_AT").ok().and_then(|s| s.parse::<f64>().ok()) {
                    self.t += s;
                }
            }
            (self.playing, self.directed) = (false, false);
            self.loaded = l.map(Some);
        }
        while let Ok((id, c)) = self.calls_rx.try_recv() {
            if id == self.opened {
                self.calls = c;
            }
        }
        if !showing {
            // Pop-outs and the tablet go on, the big pictures don't.
            (self.studying, self.worlding, self.filming) = (false, false, false);
        }
        let popped = (0..o.num("mfd.n") as usize).any(|i| o.on(&format!("mfd.pop{i}")));
        if !showing && !popped && self.desk.boards.out.is_empty() && !(o.on("tab.on") && !self.live) {
            return;
        }
        if matches!(self.loaded, Ok(None)) && self.loading.is_none() && !self.live {
            // The first visit: what is happening right now, or else the last flight.
            let flying = lock(r).status.last_packet.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
            if flying && !self.filming && std::env::var_os("SORTIESCOPE_AT").is_none() {
                self.live = true;
            } else {
                self.open(ctx, newest, o);
            }
        }
        let step = (ctx.input(|i| i.stable_dt) as f64).min(0.25);
        if self.live {
            let mut r = lock(r);
            let live = &mut r.live;
            let first = live.flight.tracks.values().filter_map(|k| k.samples.first()).map(|s| s.0).fold(f64::MAX, f64::min).min(live.t);
            self.span = (first, live.t);
            if live.number != self.live_rows.1 {
                (self.live_screens, self.live_rows, self.follow) = (Screens::default(), (None, live.number, vec![]), true);
                (self.past, self.past_screens, self.live_story) = Default::default();
                (self.two, self.shot, self.pair, self.more.goal) = Default::default();
            }
            if self.live_rows.0.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                self.live_rows = (Some(Instant::now()), live.number, now::rows(&live.flight));
            }
            if self.live_story.0.is_none_or(|t| t.elapsed() > self.story_wait) {
                let start = Instant::now();
                self.live_story = (Some(start), facts::story(&live.flight));
                if self.studying || self.worlding || matches!(self.more.view, Some(View::Defence | View::Weapons | View::Map)) {
                    self.live_study = fight::study(&live.flight, &self.live_story.1);
                }
                // A long mission takes longer to look through, so that happens less often then.
                diary::time("window, story of the flight", start.elapsed());
                self.story_wait = (start.elapsed() * 40).max(Duration::from_secs(1));
            }
            self.t = if self.follow { live.t } else { (self.t + if self.playing { step } else { 0.0 }).clamp(first, live.t) };
            {
                let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
                if self.calls.len() != s.said.len() || self.calls.last() != s.said.last() {
                    self.calls = s.said.clone();
                }
            }
            self.now = now::now(&live.flight, &mut self.live_screens, self.t);
            self.facts = facts::facts(&live.flight, &self.live_story.1, &self.now, &self.live_screens);
            fill(&mut self.past, &mut self.past_screens, &live.flight, &self.live_story.1, self.t, ctx);
            self.more.update(&live.flight, &self.live_study, self.t, o, watch::low(&self.now, &self.facts));
            if self.studying {
                compare(&live.flight, &self.live_story.1, &self.live_study, self.two, (self.span.0, self.span.1.ceil()), live.t, self.t, o, &mut self.win, &mut self.pair);
            }
        } else if let Ok(Some(l)) = &self.loaded {
            self.span = l.flight.span();
            if self.said_own != o.on("voice.own") {
                self.said_own = o.on("voice.own");
                self.opened += 1;
                let (f, s, o, tx, id, ctx) = (l.flight.clone(), l.story.clone(), o.clone(), self.calls_tx.clone(), self.opened, ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send((id, calls::whole(&f, &s, &o)));
                    ctx.request_repaint();
                });
            }
            if self.filming && !self.directed {
                self.directed = true;
                self.film = film::direct(&l.flight, &l.story, &l.study, o.on("film.kills"), o.on("film.merges"), o.on("film.launches"));
                self.cut = self.film.iter().position(|s| (s.from..s.until).contains(&self.t)).unwrap_or(0);
                self.t = self.film.get(self.cut).map_or(self.t, |s| self.t.clamp(s.from, s.until));
            }
            if let (true, true, Some(s)) = (self.playing, self.filming, self.film.get(self.cut)) {
                self.t += step * s.rate(self.t);
                if self.t >= s.until {
                    self.playing = self.cut + 1 < self.film.len();
                    self.cut += self.playing as usize;
                    self.t = if self.playing { self.film[self.cut].from } else { s.until };
                }
            } else if self.playing {
                self.t += step * self.speed;
                self.playing = self.t < self.span.1;
            }
            self.t = self.t.clamp(self.span.0, self.span.1);
            self.now = now::now(&l.flight, &mut self.screens, self.t);
            self.facts = facts::facts(&l.flight, &l.story, &self.now, &self.screens);
            fill(&mut self.past, &mut self.past_screens, &l.flight, &l.story, self.t, ctx);
            self.more.update(&l.flight, &l.study, self.t, o, watch::low(&self.now, &self.facts));
            if self.studying {
                compare(&l.flight, &l.story, &l.study, self.two, self.span, self.span.1, self.t, o, &mut self.win, &mut self.pair);
            }
        } else {
            (self.now, self.facts) = Default::default();
            self.span = (0.0, 0.0);
        }
        self.frames.clear();
        if let (true, Ok(Some(l)), Some(s)) = (self.filming, &self.loaded, self.film.get(self.cut)) {
            // Standing still there is time to show the blur as well.
            self.frames = s.pictures(&l.flight, &l.study, self.t, 1.0 / o.num("film.rate").max(1.0) as f64, if self.playing { 1 } else { 16 });
        }
        if self.worlding {
            let show = Show { trails: o.on("world.trails"), labels: o.on("world.labels"), metric: o.get("units") == "Metric" };
            let look = |f: &Flight, y: &Study| {
                let p = world::picture(f, y, self.t, &self.eye, &show);
                let reads = p.as_ref().and_then(|p| p.who).and_then(|id| {
                    let k = f.tracks.get(&id)?;
                    let own = y.own.contains(&id);
                    Some((fight::point(f, id, own, self.t)?, own, k.at(self.t)?.heading.to_degrees().rem_euclid(360.0), facts::velocity(k, self.t)?[2]))
                });
                (p, reads)
            };
            (self.picture, self.reads) = if self.live { look(&lock(r).live.flight, &self.live_study) } else if let Ok(Some(l)) = &self.loaded { look(&l.flight, &l.study) } else { (None, None) };
        }
        if !self.live && self.playing && self.speed == 1.0 && o.on("voice.on") && o.on("voice.rec") && (0.0..1.0).contains(&(self.t - self.spoken)) {
            for c in self.calls.iter().filter(|c| c.t > self.spoken && c.t <= self.t && o.on(&format!("call.{}", c.key))) {
                self.voice.say(Say::of(o, &c.text, c.urgent() && o.on("voice.cut")));
            }
        }
        self.spoken = self.t;
        if o.on("tab.on") && self.sent.is_none_or(|t| t.elapsed() > Duration::from_millis(180)) {
            self.sent = Some(Instant::now());
            let wants = self.shared.lock().unwrap_or_else(|e| e.into_inner()).wants.clone();
            let m = match &self.loaded {
                Ok(Some(l)) if !self.live => Some(Moment { now: self.now.clone(), facts: self.facts.clone(), story: l.story.clone(), past: self.past.range(self.t as i64 - 60..=self.t as i64).map(|x| (*x.0, x.1.clone())).collect(), start: self.span.0, end: self.span.1, said: self.scene(o).said.cloned(), things: watch::on_maps(&wants, &l.flight, &l.study, self.t, watch::low(&self.now, &self.facts)) }),
                _ => None,
            };
            self.shared.lock().unwrap_or_else(|e| e.into_inner()).recorded = m;
        }
        if self.live && self.follow || self.playing && self.speed == 1.0 {
            self.beep(o);
        }
        // The screens in DCS change ten times a second at most.
        if self.live || self.playing {
            ctx.request_repaint_after(Duration::from_millis(if self.worlding || self.filming { if self.live { 16 } else { 8 } } else if self.live { 100 } else { 33 }));
        }
    }

    fn beep(&mut self, o: &Opts) {
        let list = scopes::threats(&self.now, o);
        let of = |k: Option<Kind>| list.iter().filter(|t| k.is_none_or(|k| t.kind == k)).map(|t| t.code.clone()).collect::<HashSet<_>>();
        let (all, locks, launches) = (of(None), of(Some(Kind::Lock)), of(Some(Kind::Launch)));
        let sound = [("beep.launch", &launches, &self.heard.2, 1700, 5), ("beep.lock", &locks, &self.heard.1, 1250, 2), ("beep.new", &all, &self.heard.0, 850, 1)].into_iter().find(|s| o.on(s.0) && s.1.difference(s.2).next().is_some());
        if let (Some((_, _, _, pitch, times)), false) = (sound, self.quiet) {
            #[cfg(windows)]
            std::thread::spawn(move || (0..times).for_each(|_| {
                unsafe { windows_sys::Win32::System::Diagnostics::Debug::Beep(pitch, 90) };
                std::thread::sleep(Duration::from_millis(60));
            }));
        }
        // A radar that fades for a moment is not a new one.
        let quiet = self.settled.is_none_or(|t| t.elapsed() > Duration::from_secs(10));
        if quiet {
            self.settled = Some(Instant::now());
            self.heard = (all, locks, launches);
        } else {
            self.heard.0.extend(all);
            (self.heard.1, self.heard.2) = (locks, launches);
        }
    }

    /// What goes behind the page title.
    pub fn top(&mut self, ui: &mut Ui, view: View) {
        if view == View::Cinema {
            // Films are made of recordings only.
        } else if let Some(m) = seg(ui, &[("live", "Live"), ("rec", "Recording")], if self.live { "live" } else { "rec" }) {
            (self.live, self.follow, self.playing) = (m == "live", true, false);
            self.eye.who = None;
            (self.two, self.shot, self.pair) = Default::default();
            (self.past, self.past_screens) = Default::default();
        }
        let text = match (&self.loading, &self.loaded, self.live) {
            (Some(n), _, false) => format!("Reading {n}…"),
            (_, _, true) => self.now.plane.clone(),
            (_, Ok(Some(l)), _) => l.title.clone(),
            _ => String::new(),
        };
        ui.add(egui::Label::new(dim(text)).truncate());
    }

    /// The button on the right of the top line.
    pub fn top_right(&mut self, ui: &mut Ui, view: View, o: &mut Opts) -> bool {
        let before = o.clone();
        if view == View::Dash {
            self.desk.top_right(ui, o);
        }
        if view == View::Cinema && !self.film.is_empty() && self.gpu.is_some() && button(ui, "Export video", true) {
            self.asking = true;
        }
        if view == View::Sensors && button(ui, if self.panel { "Hide settings" } else { "Sensor settings" }, false) {
            self.panel = !self.panel;
        }
        *o != before
    }

    /// Gives back whether a setting changed.
    pub fn page(&mut self, ui: &mut Ui, view: View, o: &mut Opts) -> bool {
        let before = o.clone();
        if (self.studying, self.worlding) != (view == View::Analysis, view == View::World || view == View::Analysis && !o.on("study.map")) {
            (self.studying, self.worlding) = (view == View::Analysis, view == View::World || view == View::Analysis && !o.on("study.map"));
            self.live_story.0 = None;
            ui.ctx().request_repaint();
        }
        if self.more.view != Some(view) {
            self.more.view = Some(view);
            self.live_story.0 = None;
            ui.ctx().request_repaint();
        }
        if self.filming != (view == View::Cinema) {
            self.filming = view == View::Cinema;
            if self.live && self.filming {
                (self.live, self.playing) = (false, false);
                (self.past, self.past_screens) = Default::default();
            }
            ui.ctx().request_repaint();
        }
        if view != View::Dash || !self.desk.busy() {
            self.keys(ui);
        }
        let mut changed = false;
        egui::Panel::bottom("bar").exact_size(76.0).resizable(false).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 9))).show(ui, |ui| self.bar(ui));
        if view == View::Cinema {
            egui::Panel::bottom("film").exact_size(152.0).resizable(false).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 12))).show(ui, |ui| self.strip(ui));
        }
        if match view { View::Mfd | View::Route | View::Fuel | View::Harm | View::Threats | View::Weapons | View::Systems | View::Form | View::Defence | View::Hands | View::Auto | View::Landing | View::Voice | View::Tablet | View::World | View::Cinema => true, View::Dash => self.desk.edit, View::Map => o.on("map.panel"), _ => self.panel } {
            egui::Panel::right("choices").exact_size(if matches!(view, View::World | View::Cinema) { 276.0 } else { 340.0 }).resizable(false).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::same(14))).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(self.tab).auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    match view {
                        View::Mfd => mfd_choices(ui, o),
                        View::Map => self.map_side(ui, o),
                        View::Route => self.route_side(ui, o),
                        View::Harm | View::Threats | View::Weapons | View::Systems | View::Form | View::Defence | View::Hands => self.more_side(ui, view, o),
                        View::Fuel => {
                            let l = Look::of(o, "");
                            fuels::side(ui, &self.scene(o), &l);
                            fuels::choices(ui, o, &l);
                        }
                        View::Auto => self.auto_side(ui, o),
                        View::Landing => self.landing_side(ui, o),
                        View::Voice => self.voice_side(ui, o),
                        View::Tablet => self.tablet_side(ui, o),
                        View::World => self.world_side(ui, o),
                        View::Cinema => self.shot_side(ui),
                        View::Dash => changed |= self.desk.choices(ui, o.get("units") == "Metric"),
                        _ => self.choices(ui, o),
                    }
                });
            });
        }
        if view == View::World {
            egui::Panel::left("things").exact_size(236.0).resizable(false).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::same(12))).show(ui, |ui| self.things(ui, o));
        }
        if view == View::Cinema {
            egui::Panel::left("director").exact_size(254.0).resizable(false).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::same(12))).show(ui, |ui| self.director(ui, o));
            self.ask(ui, o);
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(if matches!(view, View::World | View::Cinema) { 0 } else { 10 }))).show(ui, |ui| {
            let problem = match (&self.loading, &self.loaded, self.live) {
                (_, _, true) if self.span.1 <= 0.0 => Some("Nothing from DCS yet. Start a mission and it shows up here by itself.".to_string()),
                (Some(_), _, false) => Some("Reading the flight…".into()),
                (_, Err(e), false) => Some(format!("This recording can't be read: {e}")),
                _ => None,
            };
            if let Some(p) = problem {
                ui.centered_and_justified(|ui| ui.label(dim(p).size(16.0)));
                return;
            }
            match view {
                View::Dash => {
                    let s = Scene { now: &self.now, facts: &self.facts, story: story(&self.loaded, &self.live_story.1, self.live), past: &self.past, opts: o, start: self.span.0, end: self.span.1, said: self.calls.iter().rev().find(|c| c.t <= self.t && o.on(&format!("call.{}", c.key))).filter(|c| self.t - c.t < 12.0) };
                    changed |= self.desk.page(ui, &s);
                }
                View::Analysis => self.analysis(ui, o),
                View::World => self.world(ui, ui.max_rect(), o),
                View::Cinema => self.cinema(ui, o),
                View::Tablet => self.tablet_page(ui, o),
                View::Voice => self.voice_page(ui, o),
                View::Route => self.route(ui, o),
                View::Threats | View::Map => self.chart(ui, ui.max_rect(), o, true),
                View::Harm | View::Weapons | View::Systems | View::Form | View::Defence | View::Hands => self.more_page(ui, view, o),
                View::Fuel => {
                    let (a, b) = stack(ui, (ui.max_rect().height() * 0.38).max(150.0));
                    let (s, l) = (self.scene(o), Look::of(o, ""));
                    let mid = a.center().x;
                    fuels::tanks(&pane(ui, a.with_max_x(mid - 5.0), "Tanks and engines", &l), &s, &l);
                    crate::scopes::stores(&pane(ui, a.with_min_x(mid + 5.0), "On the wings", &l), s.now, &l);
                    fuels::history(&pane(ui, b, "Fuel over the flight", &l), &s, &l);
                }
                View::Auto => {
                    let (a, b) = stack(ui, 150.0);
                    let s = self.scene(o);
                    let l = Look::of(o, "");
                    trips::autopilot(&pane(ui, a, "Autopilot", &l), &s, &l);
                    trips::modes(&pane(ui, b, "Over the flight", &l), &s, self.span.1, &l);
                }
                View::Landing => {
                    let s = self.scene(o);
                    let l = Look::of(o, "");
                    let (a, b) = stack(ui, (ui.max_rect().height() - 10.0) / 2.0);
                    let list = &s.story.trip.landings;
                    for (r, name, above) in [(a, "From the side", false), (b, "From above", true)] {
                        let g = pane(ui, r, name, &l);
                        match self.touch.or(list.len().checked_sub(1)).and_then(|i| list.get(i)) {
                            Some(m) => trips::landing(&g, m, above, &l),
                            None if above => {}
                            None => g.note("No landing in this flight yet."),
                        }
                    }
                }
                View::Sensors => self.sensors(ui, o),
                View::Mfd => self.mfd(ui, o),
            }
        });
        if changed {
            self.desk.boards.save(o);
        }
        *o != before
    }

    fn keys(&mut self, ui: &Ui) {
        if ui.ctx().memory(|m| m.focused().is_some()) {
            return;
        }
        let (space, left, right) = ui.input(|i| (i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
        if space {
            self.toggle();
        }
        if left || right {
            self.step(if right { 1.0 } else { -1.0 });
        }
    }

    fn toggle(&mut self) {
        if self.live && self.follow {
            (self.follow, self.playing) = (false, false);
        } else {
            self.playing = !self.playing;
            if !self.live && self.t >= self.span.1 {
                self.t = self.span.0;
            }
        }
    }

    fn step(&mut self, by: f64) {
        (self.follow, self.playing) = (false, false);
        self.t += by / 30.0;
    }

    fn bar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let size = Vec2::new(48.0, 36.0);
            if icon(ui, "Back one frame", size, false, false, &[&[(7.0, 5.0), (7.0, 19.0)], &[(18.0, 6.0), (11.0, 12.0), (18.0, 18.0), (18.0, 6.0)]], false) {
                self.step(-1.0);
            }
            let going = self.playing || self.live && self.follow;
            let shape: &[&[(f32, f32)]] = if going { &[&[(7.0, 5.0), (10.0, 5.0), (10.0, 19.0), (7.0, 19.0)], &[(14.0, 5.0), (17.0, 5.0), (17.0, 19.0), (14.0, 19.0)]] } else { &[&[(8.0, 5.0), (19.0, 12.0), (8.0, 19.0)]] };
            if icon(ui, if going { "Pause" } else { "Play" }, size, true, false, shape, true) {
                self.toggle();
            }
            if icon(ui, "Forward one frame", size, false, false, &[&[(17.0, 5.0), (17.0, 19.0)], &[(6.0, 6.0), (13.0, 12.0), (6.0, 18.0), (6.0, 6.0)]], false) {
                self.step(1.0);
            }
            let t = self.t - self.span.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(84.0, 36.0), Sense::hover());
            ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, format!("{}.{}", clock(t), (t.max(0.0) * 10.0) as u64 % 10), FontId::new(18.0, FontFamily::Name("big".into())), INK);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.filming {
                    // Every shot has its own speed.
                } else if !self.live {
                    let now = format!("{}", self.speed);
                    ui.allocate_ui_with_layout(Vec2::new(374.0, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if let Some(s) = seg(ui, &SPEEDS, &now) {
                            self.speed = s.parse().unwrap_or(1.0);
                        }
                    });
                } else if !self.follow && button(ui, "Go live", true) {
                    (self.follow, self.playing) = (true, false);
                }
                self.timeline(ui);
            });
        });
    }

    fn timeline(&mut self, ui: &mut Ui) {
        let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::slider(true, self.t - self.span.0, "Time in the flight"));
        let (from, to) = self.span;
        let long = (to - from).max(1.0);
        let x = |t: f64| rect.left() + 8.0 + ((t - from) / long).clamp(0.0, 1.0) as f32 * (rect.width() - 16.0);
        if let Some(p) = r.interact_pointer_pos() {
            self.t = from + ((p.x - rect.left() - 8.0) / (rect.width() - 16.0)).clamp(0.0, 1.0) as f64 * long;
            self.follow = false;
            if self.filming && !self.film.get(self.cut).is_some_and(|s| (s.from..s.until).contains(&self.t)) {
                self.cut = self.film.iter().position(|s| (s.from..s.until).contains(&self.t)).unwrap_or(self.cut);
            }
        }
        let p = ui.painter_at(rect);
        let gap = [5.0, 10.0, 20.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0, 1800.0, 3600.0].into_iter().find(|g| g / long * rect.width() as f64 > 68.0).unwrap_or(7200.0);
        let font = FontId::proportional(12.0);
        for i in 0..=(long / gap) as usize {
            let a = x(from + i as f64 * gap);
            p.vline(a, rect.top() + 16.0..=rect.bottom(), Stroke::new(1.0, LINE));
            let align = if i == 0 { egui::Align2::LEFT_CENTER } else if a > rect.right() - 24.0 { egui::Align2::RIGHT_CENTER } else { egui::Align2::CENTER_CENTER };
            p.text(egui::pos2(a, rect.top() + 6.0), align, clock(i as f64 * gap), font.clone(), DIM);
        }
        let rows = if self.live { &self.live_rows.2 } else { self.loaded.as_ref().ok().and_then(|l| l.as_ref()).map_or(&self.live_rows.2, |l| &l.rows) };
        for (i, row) in rows.iter().enumerate() {
            let y = rect.top() + 22.0 + i as f32 * 9.5;
            let end = if i == 0 && self.live { to } else { row.to };
            let c = match row.side { Side::Red => RED, Side::Blue => BLUE, Side::Neutral => DIM };
            p.rect_filled(Rect::from_min_max(egui::pos2(x(row.from), y), egui::pos2(x(end), y + 4.0)), 0, c.gamma_multiply(0.4));
            for s in &row.shots {
                let (a, b) = (x(*s), y + 2.0);
                p.add(egui::Shape::convex_polygon(vec![egui::pos2(a - 4.0, b - 5.0), egui::pos2(a + 5.0, b), egui::pos2(a - 4.0, b + 5.0)], Color32::WHITE, Stroke::NONE));
            }
            if let Some(l) = row.lost {
                let (a, b) = (x(l), y + 2.0);
                for d in [5.0, -5.0] {
                    p.line_segment([egui::pos2(a - 5.0, b - d), egui::pos2(a + 5.0, b + d)], Stroke::new(2.6, LIME));
                }
            }
        }
        let a = x(self.t);
        p.vline(a, rect.top() + 14.0..=rect.bottom(), Stroke::new(2.0, Color32::WHITE));
        p.add(egui::Shape::convex_polygon(vec![egui::pos2(a - 6.0, rect.top() + 13.0), egui::pos2(a + 6.0, rect.top() + 13.0), egui::pos2(a, rect.top() + 21.0)], Color32::WHITE, Stroke::NONE));
        focus(ui, &r);
        r.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    fn sensors(&mut self, ui: &mut Ui, o: &Opts) {
        let l = Look::of(o, "");
        let all = ui.max_rect();
        let on = |k: &str| o.on(&format!("show.{k}"));
        let main: Vec<usize> = [(0, "rwr"), (1, "radar")].into_iter().filter(|x| on(x.1)).map(|x| x.0).collect();
        let extra: Vec<usize> = [(2, "stores"), (3, "sys")].into_iter().filter(|x| on(x.1)).map(|x| x.0).collect();
        let gap = 10.0;
        let split = |r: Rect, n: usize, across: bool| -> Vec<Rect> {
            let k = |i: usize| i as f32;
            (0..n).map(|i| if across {
                let w = (r.width() - gap * k(n - 1)) / k(n);
                Rect::from_min_size(r.min + Vec2::new(k(i) * (w + gap), 0.0), Vec2::new(w, r.height()))
            } else {
                let h = (r.height() - gap * k(n - 1)) / k(n);
                Rect::from_min_size(r.min + Vec2::new(0.0, k(i) * (h + gap)), Vec2::new(r.width(), h))
            }).collect()
        };
        let mut places: Vec<(usize, Rect)> = Vec::new();
        if let Some(g) = self.grown {
            places.push((g, all));
        } else if main.is_empty() || extra.is_empty() {
            let list = if main.is_empty() { &extra } else { &main };
            places.extend(list.iter().copied().zip(split(all, list.len(), true)));
        } else if all.width() / all.height() < 1.4 {
            let low = Rect::from_min_max(egui::pos2(all.left(), all.bottom() - 186.0), all.max);
            let high = Rect::from_min_max(all.min, egui::pos2(all.right(), low.top() - gap));
            places.extend(main.iter().copied().zip(split(high, main.len(), true)).chain(extra.iter().copied().zip(split(low, extra.len(), true))));
        } else {
            let side = (all.width() * 0.19).clamp(250.0, 400.0);
            let right = Rect::from_min_max(egui::pos2(all.right() - side, all.top()), all.max);
            let left = Rect::from_min_max(all.min, egui::pos2(right.left() - gap, all.bottom()));
            let mut wide = split(left, main.len(), true);
            if let [a, b] = wide.as_mut_slice() {
                // The round one needs no more than a square, so the radar gets the rest.
                a.set_right(a.right().min(a.left() + all.height()));
                b.set_left(a.right() + gap);
            }
            places.extend(main.iter().copied().zip(wide).chain(extra.iter().copied().zip(split(right, extra.len(), false))));
        }
        if places.is_empty() {
            ui.centered_and_justified(|ui| ui.label(dim("All screens are off. Turn them on in Sensor settings.").size(16.0)));
        }
        for (i, r) in places {
            let n = &self.now;
            let (kind, name, (say, c)) = match i {
                0 => ("rwr", "Radar warning", scopes::rwr_say(n, o, &l)),
                1 => ("radar", "Radar", scopes::radar_say(n, &l)),
                2 => ("stores", "Weapons", scopes::stores_say(n)),
                _ => ("sys", "Aircraft", scopes::sys_say(n, o, &l)),
            };
            ui.painter().rect(r, 10, DEEP, Stroke::new(1.0, LINE), StrokeKind::Inside);
            let inner = r.shrink2(Vec2::new(12.0, 10.0));
            let head = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 30.0));
            let mut grow = false;
            ui.scope_builder(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                ui.label(big(name, 14.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let s = if self.grown.is_some() { [[(9.0, 4.0), (9.0, 9.0), (4.0, 9.0)], [(15.0, 4.0), (15.0, 9.0), (20.0, 9.0)], [(9.0, 20.0), (9.0, 15.0), (4.0, 15.0)], [(15.0, 20.0), (15.0, 15.0), (20.0, 15.0)]] } else { [[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)], [(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)], [(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)], [(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]] };
                    let s: Vec<&[(f32, f32)]> = s.iter().map(|l| l.as_slice()).collect();
                    grow = icon(ui, if self.grown.is_some() { "Show all screens" } else { "Make it big" }, Vec2::splat(30.0), false, true, &s, false);
                    ui.add(egui::Label::new(semi(say).size(13.0).color(c)).truncate());
                });
            });
            let body = Rect::from_min_max(egui::pos2(inner.left(), head.bottom() + 6.0), inner.max);
            scopes::draw(kind, &Pic::new(&ui.painter_at(body.expand(4.0)), body, 0, 1.0, l.text), n, o, &l);
            if grow {
                self.grown = if self.grown.is_some() { None } else { Some(i) };
            }
        }
    }

    fn choices(&mut self, ui: &mut Ui, o: &mut Opts) {
        if let Some(t) = seg(ui, &["Screens", "Warning", "Radar", "Names"].map(|t| (t, t)), self.tab) {
            self.tab = ["Screens", "Warning", "Radar", "Names"].into_iter().find(|x| *x == t).unwrap_or("Screens");
        }
        let metric = o.get("units") == "Metric";
        match self.tab {
            "Screens" => {
                checks(ui, o, "Show", &[("show.rwr", "Radar warning"), ("show.radar", "Radar"), ("show.stores", "Weapons"), ("show.sys", "Aircraft")]);
                pick(ui, o, "Text size", "text", &same(["Small", "Normal", "Large"]));
                pick(ui, o, "Colour", "color", &same(["Lime", "Green", "Blue", "White"]));
                pick(ui, o, "Units", "units", &same(["Aviation", "Metric"]));
                let l = Look::of(o, "");
                slider(ui, o, "Low fuel warning", "fuel", 1000.0, 10000.0, 500.0, |v| l.weight(v as f64));
            }
            "Warning" => {
                pick(ui, o, "Label each radar with", "rwr.text", &same(["Code", "Name", "Both"]));
                checks(ui, o, "Show", &[("rwr.scan", "Searching radars"), ("rwr.lock", "Locks"), ("rwr.launch", "Missile launches"), ("rwr.land", "Ground and ship radars"), ("rwr.friends", "Friendly radars")]);
                slider(ui, o, "Symbol size", "rwr.size", 70.0, 160.0, 10.0, |v| format!("{v}%"));
                slider(ui, o, "Most radars at once", "rwr.most", 1.0, 16.0, 1.0, |v| v.to_string());
                checks(ui, o, "Screen", &[("rwr.rings", "Rings"), ("rwr.clock", "Clock numbers"), ("rwr.line", "Line to the biggest threat"), ("rwr.north", "North up")]);
                note(ui, "Distance from the middle is signal strength where DCS gives it. The F/A-18C does not, so there only the direction counts. It needs the helmet display switched on.");
                checks(ui, o, "Sounds", &[("beep.new", "New radar"), ("beep.lock", "Lock"), ("beep.launch", "Missile launch")]);
            }
            "Radar" => {
                pick(ui, o, "Shape", "radar.view", &same(["Square", "Fan"]));
                let far: Vec<(String, String)> = std::iter::once(("Auto".to_string(), "Auto".to_string())).chain([10, 20, 40, 80].map(|n| (n.to_string(), if metric { format!("{:.0} km", n as f32 * 1.852) } else { format!("{n} nm") }))).collect();
                pick(ui, o, "Range", "radar.range", &far.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>());
                pick(ui, o, "Width", "radar.width", &[("20", "20°"), ("40", "40°"), ("60", "60°")]);
                checks(ui, o, "Next to each contact", &[("tag.name", "Type"), ("tag.height", "Altitude"), ("tag.close", "Closure")]);
                checks(ui, o, "Screen", &[("radar.link", "Datalink contacts"), ("radar.reach", "Missile reach"), ("radar.heads", "Heading lines"), ("radar.trail", "Past positions"), ("radar.grid", "Grid"), ("radar.readout", "Numbers for the locked target")]);
                note(ui, "This changes how the data is drawn, not the radar in your aircraft. The F/A-18C only shares the target you locked and the datalink, not every radar contact.");
            }
            _ => self.names(ui, o),
        }
        ui.add_space(16.0);
        if button(ui, "Reset all sensor settings", false) {
            o.reset(&["show.", "text", "color", "fuel", "rwr.", "beep.", "radar.", "tag.", "name."]);
            self.grown = None;
            self.find.clear();
        }
    }

    fn names(&mut self, ui: &mut Ui, o: &mut Opts) {
        note(ui, "Codes from the F-15C manual in your DCS folder, and the ones your F/A-18C showed. Other aircraft can use different ones. Click a name to change it.");
        field(ui, &mut self.find, "Find a code or name", 280.0);
        let want = self.find.trim().to_lowercase();
        let mut any = false;
        for (code, name, place, what) in CODES {
            let mut v = scopes::code_name(o, place, code);
            if !want.is_empty() && !format!("{code} {v} {name} {what}").to_lowercase().contains(&want) {
                continue;
            }
            any = true;
            ui.push_id((code, place), |ui| ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), Sense::hover());
                ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, code, FontId::new(17.0, FontFamily::Name("big".into())), INK);
                ui.vertical(|ui| {
                    if field(ui, &mut v, name, 224.0) {
                        o.set(&format!("name.{place}{code}"), if v.trim() == name { "" } else { v.as_str() });
                    }
                    ui.label(dim(format!("{}, {what}", match place { 'a' => "In the air", 'g' => "Ground", _ => "Ship" })).size(12.0));
                });
            }));
        }
        if !any {
            ui.label(dim("No code matches."));
        }
    }

    fn study(&self) -> &Study {
        match &self.loaded { Ok(Some(x)) if !self.live => &x.study, _ => &self.live_study }
    }

    fn more_page(&self, ui: &Ui, view: View, o: &Opts) {
        let (s, l, y, m, all) = (self.scene(o), Look::of(o, ""), self.study(), &self.more, ui.max_rect());
        match view {
            View::Harm => {
                let (a, b) = stack(ui, all.height() * 0.42);
                pages::harm_codes(&pane(ui, a, "What to look for", &l), m, &s, &l);
                pages::harm_tables(&pane(ui, b, "Your tables", &l), m, &s, &l);
            }
            View::Weapons => {
                let (a, b) = stack(ui, all.height() * 0.42);
                let x = a.left() + a.width() * 0.42;
                scopes::stores(&pane(ui, a.with_max_x(x - 5.0), "On the wings", &l), s.now, &l);
                pages::shot(&pane(ui, a.with_min_x(x + 5.0), "Your shot", &l), &s, &l);
                pages::away(&pane(ui, b, "Your missiles", &l), &s, y, &l);
            }
            View::Systems => {
                let x = all.left() + all.width() * 0.58;
                pages::engines(&pane(ui, all.with_max_x(x - 5.0), "Engines and hydraulics", &l), &s);
                pages::lights(&pane(ui, all.with_min_x(x + 5.0), "Warning lights", &l), &s);
            }
            View::Form => {
                let x = all.center().x;
                pages::formation(&pane(ui, all.with_max_x(x - 5.0), "From above", &l), m, true, &l);
                pages::formation(&pane(ui, all.with_min_x(x + 5.0), "From behind", &l), m, false, &l);
            }
            View::Defence => {
                let (a, b) = stack(ui, all.height() * 0.5);
                pages::paths(&pane(ui, a, "From above", &l), m, y, &s, &l);
                pages::dodging(&pane(ui, b, "What happened", &l), m, y, &s, &l);
            }
            _ => {
                let x = all.left() + all.width() * 0.42;
                pages::stick(&pane(ui, all.with_max_x(x - 5.0), "Stick, rudder and throttle", &l), m, &l);
                pages::hands(&pane(ui, all.with_min_x(x + 5.0), "The last minute", &l), m, &s, &l);
            }
        }
    }

    fn more_side(&mut self, ui: &mut Ui, view: View, o: &mut Opts) {
        let l = Look::of(o, "");
        let (mut lead, mut shot, mut clear) = (None, None, false);
        {
            let (s, y, m) = (self.scene(o), self.study(), &self.more);
            match view {
                View::Threats => clear = pages::plan_side(ui, m, &s, &l),
                View::Harm => pages::harm_side(ui, m, &s, &l),
                View::Weapons => pages::weapons_side(ui, &s, y, &l),
                View::Systems => pages::systems_side(ui, &s, &l),
                View::Form => lead = pages::formation_side(ui, m, &s, &l),
                View::Defence => shot = pages::defence_side(ui, m, y, &s, &l),
                _ => pages::hands_side(ui, m, &s),
            }
        }
        if clear {
            self.more.goal = None;
        }
        if view == View::Threats {
            pick(ui, o, "Way", "risk.way", &[("Safest", "Safest"), ("Balanced", "Shorter, some risk")]);
            for (key, name) in [("risk.fighters", "Keep away from enemy fighters"), ("risk.height", "Leave out what can't reach your height")] {
                let mut on = o.on(key);
                if check(ui, &mut on, name) {
                    o.set(key, on as u8);
                }
            }
            let seen: Vec<String> = self.scene(o).now.threats.iter().map(|x| x.code.clone()).collect();
            pages::threats_side(ui, &self.more, &l, &seen.iter().map(String::as_str).collect::<Vec<_>>());
            pick(ui, o, "Top of the map", "map.up", &[("North", "North"), ("Heading", "Your heading")]);
        }
        if let Some(l) = lead {
            self.more.lead = l;
        }
        if let Some((id, t)) = shot {
            (self.more.shot, self.t, self.follow, self.playing) = (Some(id), t, false, false);
        }
    }

    fn scene<'a>(&'a self, o: &'a Opts) -> Scene<'a> {
        Scene { now: &self.now, facts: &self.facts, story: story(&self.loaded, &self.live_story.1, self.live), past: &self.past, opts: o, start: self.span.0, end: self.span.1, said: self.calls.iter().rev().find(|c| c.t <= self.t && o.on(&format!("call.{}", c.key))).filter(|c| self.t - c.t < 12.0) }
    }

    fn route(&mut self, ui: &mut Ui, o: &mut Opts) {
        let (a, b) = stack(ui, 150.0);
        let l = Look::of(o, "");
        let s = self.scene(o);
        trips::profile(&pane(ui, b, if s.story.route(s.facts.t).is_empty() { "Your height and the ground" } else { "Height along the route" }, &l), &s, &l);
        self.chart(ui, a, o, false);
    }

    /// A map to drag and zoom.
    fn chart(&mut self, ui: &mut Ui, a: Rect, o: &mut Opts, threats: bool) {
        let l = Look::of(o, "");
        let layers = self.more.view == Some(View::Map);
        let mut view = self.view;
        // Air defences are further away than waypoints.
        if view.far.is_none() && threats && !view.all {
            view.far = Some(50.0 * 1852.0);
        }
        let start = view;
        let r = ui.interact(a, ui.scope_id().with("map"), Sense::click_and_drag());
        if let Some((mid, far, turn)) = trips::frame(&view, &self.scene(o), o) {
            let k = far / (a.width().min(a.height()) / 2.0) as f64;
            let d = r.drag_delta();
            if d != Vec2::ZERO {
                let (x, y) = (d.x as f64 * k, d.y as f64 * k);
                let (sin, cos) = turn.sin_cos();
                let (east, south) = (x * cos - y * sin, x * sin + y * cos);
                view = MapView { mid: Some((mid.0 + south / 111_200.0, mid.1 - east / (111_320.0 * mid.0.to_radians().cos()))), far: Some(far), all: false };
            }
            if let Some(p) = r.interact_pointer_pos().filter(|_| threats && r.clicked()) {
                let d = p - a.center();
                let (x, y) = (d.x as f64 * k, d.y as f64 * k);
                let (sin, cos) = turn.sin_cos();
                self.more.goal = Some((mid.0 - (x * sin + y * cos) / 111_200.0, mid.1 + (x * cos - y * sin) / (111_320.0 * mid.0.to_radians().cos())));
                ui.ctx().request_repaint();
            }
            let wheel = if r.hovered() { ui.input(|i| i.smooth_scroll_delta().y) } else { 0.0 };
            if wheel != 0.0 {
                view = MapView { mid: if view.all { Some(mid) } else { view.mid }, far: Some((far * (-wheel as f64 / 300.0).exp()).clamp(1000.0, 600e3)), all: false };
            }
        }
        let p = ui.painter_at(a);
        p.rect_filled(a, 10, DEEP);
        let s = self.scene(o);
        trips::map(&Pic::new(&p, a, 0, 1.0, l.text), &s, &view, &l, self.way, threats.then(|| self.more.extra(o)).as_ref());
        p.rect_stroke(a, 10, Stroke::new(1.0, LINE), StrokeKind::Inside);
        r.on_hover_cursor(if threats { egui::CursorIcon::Crosshair } else { egui::CursorIcon::Grab });
        // The wind has its place in the corner on the right.
        let top = Rect::from_min_max(a.min + Vec2::splat(12.0), a.max - Vec2::new(96.0, 12.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(top).layout(egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true)), |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            if button(ui, "Centre on me", false) {
                view = MapView::default();
            }
            if button(ui, "Whole route", false) {
                view = MapView { all: true, ..Default::default() };
            }
            for (key, name) in [("map.land", "Land"), ("map.places", "Places"), ("map.rings", "Ranges"), ("map.risk", "Risk"), ("map.others", "Aircraft"), ("map.names", "Names"), ("map.path", "Your path")].into_iter().filter(|x| match () { _ if layers => !matches!(x.0, "map.rings" | "map.others" | "map.names" | "map.path"), _ => threats || x.0 == "map.land" || x.0 == "map.places" }).chain(layers.then_some(("map.panel", "Set up"))) {
                let mut on = o.on(key);
                if chip(ui, &mut on, name) {
                    o.set(key, on as u8);
                }
            }
        });
        if view != start {
            self.view = view;
        }
    }

    fn map_side(&mut self, ui: &mut Ui, o: &mut Opts) {
        if self.more.goal.is_some() {
            let l = Look::of(o, "");
            if pages::plan_side(ui, &self.more, &self.scene(o), &l) {
                self.more.goal = None;
            }
            pick(ui, o, "Way", "risk.way", &[("Safest", "Safest"), ("Balanced", "Shorter, some risk")]);
            ui.add_space(12.0);
        }
        atlas::panel(ui, o, &mut self.more.panel);
        pick(ui, o, "Top of the map", "map.up", &[("North", "North"), ("Heading", "Your heading")]);
    }

    fn route_side(&mut self, ui: &mut Ui, o: &mut Opts) {
        let l = Look::of(o, "");
        let metric = l.metric;
        let mut go = None;
        {
            let s = self.scene(o);
            let list = trips::waypoints(&s);
            let next = s.facts.next.as_ref().map(|n| n.n).or(s.facts.get("wn").map(|n| n as i32));
            let picked = self.way.filter(|n| list.iter().any(|w| w.n == *n)).or(next);
            let w = list.iter().find(|w| Some(w.n) == picked);
            let head = match picked { Some(n) => format!("{}{n}{}", if picked == next { "Next: " } else { "" }, w.filter(|w| !w.action.is_empty()).map_or(String::new(), |w| format!(", {}", trips::action(&w.action).to_lowercase()))), None => "No waypoint".into() };
            ui.label(big(head, 20.0));
            // The aircraft's own numbers for the waypoint it steers to, ours for any other.
            let f = |k: &str| s.facts.get(k);
            let (bearing, far, time, off) = if picked == next { (f("wb"), f("wd"), f("wt"), s.facts.right) } else { s.now.me.zip(picked).and_then(|(m, n)| trips::way_to(s.facts, &m, &list, n)).map_or((None, None, None, None), |w| (Some(w.0), Some(w.1), w.2, w.3)) };
            let text = |k: &str, v: Option<f64>| v.map_or("None".to_string(), |v| { let (a, b) = facts::show(k, v, metric); if b.is_empty() || b == "°" { a + b } else { format!("{a} {b}") } });
            let side = off.map_or("None".into(), |v| format!("{}{}", text("off", Some(v.abs())), if v.abs() < 100.0 { "" } else if v < 0.0 { " left" } else { " right" }));
            tiles(ui, &[(&text("wb", bearing), "Bearing"), (&text("wd", far), "Distance"), (&text("wt", time), "Time to go"), (&side, "Off the route")], 2);
            title(ui, "Waypoints");
            if list.is_empty() {
                note(ui, "None known. Flaming Cliffs aircraft share the whole route. The F/A-18C only shares the waypoint on its map page, so each one shows up here once you have selected it with the HSI page open.");
            }
            for w in &list {
                let sub = if w.alt != 0.0 { format!("{}, {}", text("alt", Some(w.alt)), text("ias", Some(w.speed))) } else { "Seen on the HSI page".into() };
                let end = if w.speed == 0.0 { String::new() } else if next.is_some_and(|n| w.n < n) { "Done".into() } else { facts::show("clock", w.eta, false).0 };
                let c = if Some(w.n) == next { LIME } else if next.is_some_and(|n| w.n < n) && w.speed != 0.0 { hex(0x7a828f) } else { INK };
                if entry(ui, &w.n.to_string(), c, trips::action(&w.action), &sub, &end, self.way == Some(w.n)) {
                    go = Some((w.n, (w.lat, w.lon)));
                }
            }
            title(ui, "Wind");
            let from = s.facts.wind.map(|w| (-w[1]).atan2(-w[0]).to_degrees().rem_euclid(360.0));
            row(ui, "From", 38.0, |ui| { ui.label(big(from.map_or("None".into(), |a| format!("{}, {}", text("wb", Some(a)), text("ws", f("ws")))), 15.0)); });
            row(ui, "Helping or slowing you", 38.0, |ui| { ui.label(big(f("tail").map_or("None".into(), |v| format!("{}{}", if v >= 0.0 { "+" } else { "" }, text("tail", Some(v)))), 15.0)); });
        }
        if let Some((n, at)) = go {
            (self.way, self.view.mid, self.view.all) = if self.way == Some(n) { (None, None, false) } else { (Some(n), Some(at), false) };
        }
        pick(ui, o, "Top of the map", "map.up", &[("North", "North"), ("Heading", "Your heading")]);
        checks(ui, o, "Show", &[("map.path", "Where you flew"), ("map.others", "Other aircraft"), ("map.sites", "Enemy air defences"), ("map.wind", "Wind")]);
        note(ui, "The ground is the real world, from free public maps, so small things can differ from DCS. The thin circles are distances from you.");
    }

    fn auto_side(&mut self, ui: &mut Ui, o: &Opts) {
        let s = self.scene(o);
        let mode = trips::mode_at(&s);
        ui.label(big("Aircraft mode", 14.0));
        ui.label(big(mode.map(|m| m.master.as_str()).filter(|m| !m.is_empty()).unwrap_or("Not shared"), 26.0));
        let sub = mode.map(|m| m.sub.clone()).filter(|m| !m.is_empty()).unwrap_or_else(|| [s.now.radar_mode.as_str(), s.now.weapon.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", "));
        ui.label(dim(sub));
        title(ui, "Warning lights");
        for (c, name, state) in gauges::lights(&s) {
            row(ui, &name, 30.0, |ui| { ui.label(semi(state).color(c)); });
        }
        note(ui, "The F/A-18C shares no targets, only which autopilot mode you picked and the heading you set. Other values show for Flaming Cliffs aircraft.");
    }

    /// The picture in three dimensions. Dragging turns it, the wheel goes nearer.
    fn world(&mut self, ui: &mut Ui, all: Rect, o: &Opts) {
        let b = ui.interact(all, ui.scope_id().with("world"), Sense::click_and_drag());
        b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "The flight in 3D"));
        let d = b.drag_delta();
        if d != Vec2::ZERO {
            self.eye.yaw += d.x as f64 * 0.006 * if o.on("drag.x") { -1.0 } else { 1.0 };
            self.eye.pitch = (self.eye.pitch + d.y as f64 * 0.005 * if o.on("drag.y") { -1.0 } else { 1.0 }).clamp(-1.2, 1.4);
            ui.ctx().request_repaint();
        }
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if b.hovered() && wheel != 0.0 {
            self.eye.zoom = (self.eye.zoom * (-wheel as f64 / 400.0).exp()).clamp(0.3, 60.0);
            ui.ctx().request_repaint();
        }
        let paper = ui.painter_at(all);
        let Some(p) = &self.picture else {
            paper.text(all.center(), egui::Align2::CENTER_CENTER, "Nothing in the air at this moment.", FontId::proportional(16.0), DIM);
            return;
        };
        let Some(gpu) = &mut self.gpu else {
            paper.text(all.center(), egui::Align2::CENTER_CENTER, "The 3D view needs a graphics card.", FontId::proportional(16.0), DIM);
            return;
        };
        let k = ui.ctx().pixels_per_point();
        let Some(id) = gpu.draw(std::slice::from_ref(p), [(all.width() * k).round() as u32, (all.height() * k).round() as u32]) else { return };
        paper.image(id, all, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
        let aspect = all.width() / all.height();
        // The nearest ones get their name first; one that would cover it only keeps its corners.
        let mut used: Vec<Rect> = Vec::new();
        for l in p.labels.iter().rev() {
            let Some((x, y)) = p.spot(l.at, aspect) else { continue };
            let (at, c) = (egui::pos2(all.left() + x * all.width(), all.top() + y * all.height()), gauges::side_color(Some(l.side)));
            if l.plane {
                for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let q = |x: f32, y: f32| at + Vec2::new(a * x, b * y);
                    paper.line(vec![q(15.0, 8.0), q(15.0, 15.0), q(8.0, 15.0)], Stroke::new(1.6, c));
                }
            }
            let font = |s: f32| FontId::new(s, FontFamily::Name("semi".into()));
            let (n, s) = (paper.layout_no_wrap(l.name.clone(), font(13.0), c), paper.layout_no_wrap(l.sub.clone(), font(12.0), hex(0xdfe3ea)));
            let size = Vec2::new(n.size().x.max(s.size().x) + 14.0, if l.plane { 38.0 } else { 21.0 });
            let up = if !l.plane { -11.0 } else if l.side == Side::Red { 4.0 } else { -40.0 };
            let to = egui::pos2((at.x + 22.0).clamp(all.left() + 4.0, (all.right() - size.x - 4.0).max(all.left() + 4.0)), (at.y + up).clamp(all.top() + 4.0, (all.bottom() - 44.0).max(all.top() + 4.0)));
            let r = Rect::from_min_size(to, size);
            if used.iter().any(|u| u.intersects(r)) {
                continue;
            }
            used.push(r);
            paper.rect_filled(r, 5, Color32::from_rgba_unmultiplied(12, 13, 16, 189));
            paper.galley(to + Vec2::new(7.0, 3.0), n, c);
            paper.galley(to + Vec2::new(7.0, 19.0), s, DIM);
        }
        let cams = [("0", "Chase"), ("1", "Cockpit"), ("2", "Free"), ("3", "Fly-by"), ("4", "Lock")];
        let list = [Cam::Chase, Cam::Cockpit, Cam::Free, Cam::Flyby, Cam::Lock];
        let now = list.iter().position(|c| *c == self.eye.cam).unwrap_or(0).to_string();
        let bar = Rect::from_min_size(all.min + Vec2::splat(12.0), Vec2::new((all.width() - 24.0).max(60.0), 36.0));
        if let Some(c) = ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| seg(ui, &cams, &now)).inner {
            self.eye = Eye { cam: list[c.parse::<usize>().unwrap_or(0)], who: self.eye.who, ..Eye::default() };
            ui.ctx().request_repaint();
        }
    }

    /// What is in the air now.
    fn things(&mut self, ui: &mut Ui, o: &mut Opts) {
        let mut go = None;
        let empty = Picture::default();
        let p = self.picture.as_ref().unwrap_or(&empty);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(big("Objects", 14.0));
        ui.add_space(6.0);
        let tall = 46.0;
        egui::ScrollArea::vertical().id_salt("things").auto_shrink(false).max_height((ui.available_height() - 118.0).max(80.0)).show_rows(ui, tall, p.things.len(), |ui, range| {
            for t in &p.things[range] {
                let (r, b) = ui.allocate_exact_size(Vec2::new(ui.available_width(), tall), Sense::click());
                let on = p.who == Some(t.id);
                b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("{}, {}", t.name, t.sub)));
                let g = ui.painter_at(r);
                if on || b.hovered() {
                    g.rect_filled(r, 7, if on { HOVER } else { RAISE });
                }
                let c = gauges::side_color(Some(t.side));
                let at = r.left_center() + Vec2::new(18.0, 0.0);
                if t.plane { trips::jet(&Pic::new(&g, Rect::from_center_size(at, Vec2::splat(24.0)), 0, 1.0, 1.0), (12.0, 12.0), 0.0, c, 0.75) } else {
                    g.rect_filled(Rect::from_center_size(at, Vec2::new(3.0, 14.0)), 1, c);
                    g.rect_filled(Rect::from_center_size(at + Vec2::new(0.0, 6.0), Vec2::new(8.0, 3.0)), 1, c);
                }
                let semi = |z: f32| FontId::new(z, FontFamily::Name("semi".into()));
                g.text(r.left_center() + Vec2::new(37.0, -9.0), egui::Align2::LEFT_CENTER, &t.name, semi(14.0), INK);
                g.text(r.left_center() + Vec2::new(37.0, 9.0), egui::Align2::LEFT_CENTER, &t.sub, semi(12.0), DIM);
                focus(ui, &b);
                if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    go = Some(t.id);
                }
            }
        });
        checks(ui, o, "Show", &[("world.trails", "Trails"), ("world.labels", "Labels")]);
        if go.is_some() {
            self.eye.who = go;
            ui.ctx().request_repaint();
        }
    }

    /// Numbers of the followed object, and what happened.
    fn world_side(&mut self, ui: &mut Ui, o: &Opts) {
        let l = Look::of(o, "");
        if let Some(t) = self.picture.as_ref().and_then(|p| p.things.iter().find(|t| Some(t.id) == p.who)) {
            ui.add(egui::Label::new(big(&t.name, 20.0)).truncate());
            ui.label(dim(format!("{}{}", t.sub, match (t.plane, t.side) { (false, _) => "", (_, Side::Red) => ", red", (_, Side::Blue) => ", blue", _ => ", neutral" })));
            ui.add_space(4.0);
        }
        if let Some((v, own, heading, climb)) = self.reads {
            for (name, key, v, est) in [("Speed", "tas", v[0], false), ("Altitude", "alt", v[1], false), ("G", "g", v[2], !own), ("AoA", "aoa", v[3], !own), ("Heading", "hdg", heading, false), ("Climb", "climb", climb, false)] {
                let (a, b) = facts::show(key, v, l.metric);
                row(ui, name, 36.0, |ui| {
                    ui.label(big(if b == "°" { a + b } else if key == "g" { a } else { format!("{a} {b}") }, 15.0));
                    if est {
                        ui.label(dim("est."));
                    }
                });
            }
        }
        title(ui, "Events");
        let (study, end) = match &self.loaded { Ok(Some(x)) if !self.live => (&x.study, self.span.1), _ => (&self.live_study, self.span.1) };
        let kills = &story(&self.loaded, &self.live_story.1, self.live).kills;
        // Time, text, colour, and whom to look at.
        let mut list: Vec<(f64, String, Color32, Option<u64>)> = study.shots.iter().map(|m| (m.t, if m.by.is_empty() { m.name.clone() } else { format!("{}, {}", m.by, m.name) }, gauges::side_color(Some(m.side)), m.from)).collect();
        list.extend(kills.iter().map(|k| (k.t, format!("Kill, {}", k.who), LIME, study.people.iter().find(|p| p.name == k.by).map(|p| p.id))));
        list.retain(|e| e.0 <= end);
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        if list.is_empty() {
            ui.label(dim("Nothing yet."));
        }
        let mut go = None;
        for (t, text, c, who) in &list {
            if entry(ui, if *c == LIME { "×" } else { "›" }, *c, text, "", &clock(t - self.span.0), false) {
                go = Some((*t, *who));
            }
        }
        if let Some((t, who)) = go {
            (self.t, self.follow) = ((t - 2.0).max(self.span.0), false);
            self.eye.who = who.or(self.eye.who);
            ui.ctx().request_repaint();
        }
    }

    fn show(&mut self, k: usize) {
        if let Some(s) = self.film.get(k) {
            (self.cut, self.t) = (k, s.from);
        }
    }

    /// The film as it will look, in its own shape.
    fn cinema(&mut self, ui: &mut Ui, o: &mut Opts) {
        let all = ui.max_rect();
        let p = ui.painter_at(all);
        p.rect_filled(all, 0, hex(0x08090b));
        if self.frames.is_empty() {
            let text = if self.gpu.is_none() { "Cinema needs a graphics card." } else { "Nothing to film with these choices." };
            p.text(all.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(16.0), DIM);
        } else if let Some(gpu) = &mut self.gpu {
            let shape: f32 = if o.get("film.shape") == "9:16" { 9.0 / 16.0 } else { 16.0 / 9.0 };
            let w = all.width().min(all.height() * shape);
            let r = Rect::from_center_size(all.center(), Vec2::new(w, w / shape));
            let k = ui.ctx().pixels_per_point();
            if let Some(id) = gpu.draw(&self.frames, [(r.width() * k).round() as u32, (r.height() * k).round() as u32]) {
                p.image(id, r, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            }
            let thin = Stroke::new(1.0, Color32::from_white_alpha(50));
            for i in 1..3 {
                let (x, y) = (r.left() + r.width() * i as f32 / 3.0, r.top() + r.height() * i as f32 / 3.0);
                p.vline(x, r.y_range(), thin);
                p.hline(r.x_range(), y, thin);
            }
        }
        let at = Rect::from_min_size(egui::pos2(all.right() - 126.0, all.top() + 12.0), Vec2::new(120.0, 36.0));
        let now = if o.get("film.shape") == "9:16" { "9:16" } else { "16:9" };
        if let Some(s) = ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| seg(ui, &same(["16:9", "9:16"]), now)).inner {
            o.set("film.shape", s);
        }
    }

    fn director(&mut self, ui: &mut Ui, o: &mut Opts) {
        let before = ["film.kills", "film.merges", "film.launches"].map(|k| o.on(k));
        ui.label(big("Auto director", 14.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        for (key, name) in [("film.kills", "Kills"), ("film.merges", "Merges"), ("film.launches", "Missile launches")] {
            let mut on = o.on(key);
            if check(ui, &mut on, name) {
                o.set(key, on as u8);
            }
        }
        ui.add_space(6.0);
        if button(ui, "Pick shots again", false) || before != ["film.kills", "film.merges", "film.launches"].map(|k| o.on(k)) {
            self.directed = false;
            ui.ctx().request_repaint();
        }
        title(ui, "Shots");
        let mut go = None;
        let who = |id: u64| match &self.loaded { Ok(Some(l)) => l.study.people.iter().find(|p| p.id == id).map_or("", |p| p.name.as_str()), _ => "" };
        egui::ScrollArea::vertical().id_salt("film").auto_shrink(false).show_rows(ui, 46.0, self.film.len(), |ui, range| {
            for i in range {
                let s = &self.film[i];
                if entry(ui, "", INK, &s.name, &format!("{}, {}", cam_name(s.cam), who(s.who)), &format!("{:.1} s", s.long()), i == self.cut) {
                    go = Some(i);
                }
            }
        });
        if let Some(k) = go {
            self.show(k);
        }
    }

    /// Camera of the open shot.
    fn shot_side(&mut self, ui: &mut Ui) {
        ui.label(big("Camera", 14.0));
        let Some(s) = self.film.get_mut(self.cut) else {
            ui.label(dim("No shot is open."));
            return;
        };
        let cams = [Cam::Chase, Cam::Cockpit, Cam::Flyby, Cam::Lock];
        let names = cams.map(|c| (cam_name(c), cam_name(c)));
        if let Some(c) = seg(ui, &names, cam_name(s.cam)) {
            s.cam = cams.into_iter().find(|x| cam_name(*x) == c).unwrap_or(s.cam);
        }
        ui.add_space(8.0);
        type Text = fn(f32) -> String;
        let list: [(&str, &mut f64, f32, f32, f32, Text); 6] = [
            ("Focal length", &mut s.mm, 14.0, 200.0, 1.0, |v| format!("{v:.0} mm")), ("Focus blur", &mut s.stop, 1.4, 16.0, 0.1, |v| format!("f/{v:.1}")),
            ("Motion blur", &mut s.blur, 0.0, 360.0, 5.0, |v| format!("{v:.0}°")), ("Slowest speed", &mut s.slow, 0.1, 1.0, 0.05, |v| format!("{v:.2}x")),
            ("Handheld shake", &mut s.shake, 0.0, 100.0, 1.0, |v| format!("{v:.0}%")), ("Distance", &mut s.dist, 0.5, 5.0, 0.1, |v| format!("{v:.1}x")),
        ];
        for (name, v, min, max, step, text) in list {
            title(ui, name);
            let mut n = *v as f32;
            let now = text(n);
            if slide(ui, name, &mut n, min, max, step, &now) {
                *v = n as f64;
                ui.ctx().request_repaint();
            }
        }
        note(ui, "Blur is shown while the film stands still, and in the finished video.");
    }

    /// All shots after each other, with how speed and focal length go.
    fn strip(&mut self, ui: &mut Ui) {
        let (all, b) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        let p = ui.painter_at(all);
        let longs: Vec<f64> = self.film.iter().map(Shot::long).collect();
        let sum = longs.iter().sum::<f64>().max(1e-6);
        let (mut x, mut go) = (all.left(), None);
        let font = FontId::new(12.0, FontFamily::Name("semi".into()));
        for (i, (s, long)) in self.film.iter().zip(&longs).enumerate() {
            let w = (long / sum) as f32 * all.width();
            let on = i == self.cut;
            let r = Rect::from_min_size(egui::pos2(x, all.top()), Vec2::new((w - 3.0).max(1.0), 44.0));
            let hit = ui.interact(r, ui.scope_id().with(("shot", i)), Sense::click());
            hit.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &s.name));
            p.rect(r, 6, if on { hex(0x3d4a1c) } else { hex(0x2a323e) }, Stroke::new(if on { 2.0 } else { 0.0 }, LIME), StrokeKind::Inside);
            p.with_clip_rect(r.shrink2(Vec2::new(8.0, 0.0)).intersect(all)).text(r.left_center() + Vec2::new(9.0, 0.0), egui::Align2::LEFT_CENTER, &s.name, font.clone(), INK);
            focus(ui, &hit);
            if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(i);
            }
            let low = Rect::from_min_size(egui::pos2(x, all.top() + 52.0), Vec2::new((w - 3.0).max(1.0), 74.0));
            p.rect_filled(low, 0, if on { LIME.gamma_multiply(0.08) } else { Color32::from_white_alpha(8) });
            let (c, white) = if on { (LIME, Color32::WHITE) } else { (hex(0x7a828f), hex(0x7a828f)) };
            let (fast, mm) = (|v: f64| low.top() + 33.0 - v as f32 * 20.0, low.top() + 71.0 - ((s.mm - 14.0) / 186.0).clamp(0.0, 1.0) as f32 * 24.0);
            let at = |t: f64| low.left() + (s.film(t) / long.max(1e-6)) as f32 * low.width();
            let curve: Vec<egui::Pos2> = (0..=24).map(|k| { let t = s.from + (s.until - s.from) * k as f64 / 24.0; egui::pos2(at(t), fast(s.rate(t))) }).collect();
            p.line(curve, Stroke::new(1.8, c));
            p.hline(low.x_range(), mm, Stroke::new(1.8, white));
            for t in [s.from, s.peak, s.until] {
                let x = at(t).clamp(low.left() + 5.0, (low.right() - 5.0).max(low.left() + 5.0));
                for (y, c) in [(fast(s.rate(t)), c), (mm, white)] {
                    p.add(egui::Shape::convex_polygon(vec![egui::pos2(x, y - 5.0), egui::pos2(x + 5.0, y), egui::pos2(x, y + 5.0), egui::pos2(x - 5.0, y)], c, Stroke::NONE));
                }
            }
            if on && w > 170.0 {
                p.text(egui::pos2(low.left() + 14.0, low.top() + 26.0), egui::Align2::LEFT_CENTER, "Speed", font.clone(), LIME);
                p.text(egui::pos2(low.left() + 14.0, low.top() + 44.0), egui::Align2::LEFT_CENTER, "Focal length", font.clone(), Color32::WHITE);
            }
            if on {
                p.vline(at(self.t.clamp(s.from, s.until)), all.y_range(), Stroke::new(2.0, Color32::WHITE));
            }
            x += w;
        }
        b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, "Shots of the film"));
        if let Some(k) = go {
            self.show(k);
        }
    }

    /// How the video should be, and how far it is.
    fn ask(&mut self, ui: &mut Ui, o: &mut Opts) {
        if !self.asking && self.export.is_none() {
            return;
        }
        let (mut close, mut start) = (false, false);
        let frame = egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(12).inner_margin(22);
        egui::Modal::new(egui::Id::unique("export")).frame(frame).show(ui.ctx(), |ui| {
            ui.set_width(330.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(big("Export video", 20.0));
            if let Some(p) = &self.export {
                use std::sync::atomic::Ordering::Relaxed;
                let end = p.end.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let (done, all) = (p.done.load(Relaxed) as f32, p.all.load(Relaxed).max(1) as f32);
                match end {
                    None => {
                        let left = p.began.elapsed().as_secs_f32() / done.max(1.0) * (all - done);
                        let left = if done < 20.0 { String::new() } else if left < 60.0 { ", less than a minute left".into() } else { format!(", about {:.0} min left", left / 60.0) };
                        ui.label(dim(format!("{:.0}% done{left}", done / all * 100.0)));
                        let (r, _) = ui.allocate_exact_size(Vec2::new(330.0, 8.0), Sense::hover());
                        ui.painter().rect_filled(r, 4, DEEP);
                        ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * done / all, 8.0)), 4, LIME);
                        if button(ui, "Stop", false) {
                            p.stop.store(true, Relaxed);
                        }
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                    Some(r) => {
                        match r {
                            Ok(()) => ui.label("The video is saved."),
                            Err(e) => ui.label(e),
                        };
                        close = button(ui, "Close", true);
                    }
                }
                return;
            }
            for (name, key, list) in [("Shape", "film.shape", &["16:9", "9:16", "Both"][..]), ("Size", "film.size", &["1080p", "1440p", "4K"]), ("Pictures a second", "film.rate", &["30", "60"])] {
                ui.label(name);
                if let Some(v) = seg(ui, &list.iter().map(|v| (*v, *v)).collect::<Vec<_>>(), o.get(key)) {
                    o.set(key, v);
                }
            }
            ui.label(dim(format!("{} long, without sound.", clock(self.film.iter().map(Shot::long).sum()))));
            ui.horizontal(|ui| {
                start = button(ui, "Export", true);
                close = button(ui, "Cancel", false);
            });
        });
        if close {
            (self.asking, self.export) = (false, None);
        }
        let (true, Ok(Some(l)), Some(gpu)) = (start, &self.loaded, &self.gpu) else { return };
        let Some(path) = rfd::FileDialog::new().set_title("Save the video").add_filter("Video", &["mp4"]).set_file_name("Sortiescope film.mp4").save_file() else { return };
        let path = path.with_extension("mp4");
        let p = match o.get("film.size") { "4K" => 2160, "1440p" => 1440, _ => 1080 };
        let (wide, tall) = ([p * 16 / 9, p], [p, p * 16 / 9]);
        let films = match o.get("film.shape") {
            "9:16" => vec![(path, tall)],
            "Both" => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                // The dialog only asked about the first file, so the second one takes a free name.
                let free = (1..).map(|n| path.with_file_name(if n == 1 { format!("{name} 9x16.mp4") } else { format!("{name} 9x16 {n}.mp4") })).find(|p| !p.exists()).unwrap();
                vec![(path.clone(), wide), (free, tall)]
            }
            _ => vec![(path, wide)],
        };
        self.playing = false;
        self.export = Some(export::start(gpu.beside(), Job { flight: l.flight.clone(), study: l.study.clone(), shots: self.film.clone(), films, rate: o.num("film.rate") as u32 }));
    }

    /// Two aircraft next to each other, and every missile.
    fn analysis(&mut self, ui: &mut Ui, o: &mut Opts) {
        let all = ui.max_rect();
        let l = Look::of(o, "");
        let split = all.left() + all.width() * 0.52;
        let low = (all.height() * 0.38).clamp(180.0, 330.0);
        let (up, down) = (Rect::from_min_max(all.min, egui::pos2(split, all.bottom() - low - 10.0)), Rect::from_min_max(egui::pos2(all.left(), all.bottom() - low), egui::pos2(split, all.bottom())));
        let right = Rect::from_min_max(egui::pos2(split + 10.0, all.top()), all.max);
        let ids = self.pair.as_ref().map(|p| p.ids);
        // Places of the two, for the map between them. Until the 3D view exists the map takes its place.
        let spot = self.pair.as_ref().and_then(|p| p.spots);
        let flat = o.on("study.map") || self.gpu.is_none();
        if flat {
            let s = self.scene(o);
            pane(ui, up, "", &l);
            let paper = ui.painter_at(up.shrink(1.0));
            let g = Pic::new(&paper, up, 0, 1.0, l.text);
            let view = spot.map_or_else(MapView::default, |(a, b, far)| MapView { mid: Some(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)), far: [1.5, 3.0, 6.0, 12.0, 25.0, 50.0, 100.0].into_iter().map(|v| v * 1852.0).find(|v| *v > far * 0.62), all: false });
            trips::map(&g, &s, &view, &l, None, None);
        }
        if !flat {
            self.world(ui, up, o);
        }
        let r = Rect::from_min_size(egui::pos2(up.right() - 116.0, up.bottom() - 48.0), Vec2::new(110.0, 36.0));
        if let Some(v) = ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| seg(ui, &[("0", "3D"), ("1", "Map")], o.get("study.map"))).inner {
            o.set("study.map", v);
        }
        let study = match &self.loaded { Ok(Some(x)) if !self.live => &x.study, _ => &self.live_study };
        let (mut go, mut two, mut shot, mut who) = (None, None, self.shot, None);
        ui.painter().rect(down, 10, DEEP, Stroke::new(1.0, LINE), StrokeKind::Inside);
        ui.scope_builder(egui::UiBuilder::new().max_rect(down.shrink2(Vec2::new(14.0, 12.0))), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let w = ui.available_width();
            // Missile, fired by, at, range, flight, result.
            let col = [0.0, 0.15, 0.345, 0.43, 0.53, 0.625].map(|c| c * w + 8.0);
            let line = |ui: &mut Ui, cells: [(&str, Color32); 6], more: &str, tall: f32, on: Option<bool>| {
                let (r, b) = ui.allocate_exact_size(Vec2::new(w, tall), if on.is_some() { Sense::click() } else { Sense::hover() });
                if on == Some(true) || on.is_some() && b.hovered() {
                    ui.painter().rect_filled(r, 6, if on == Some(true) { HOVER } else { RAISE });
                }
                for (i, (text, c)) in cells.into_iter().enumerate() {
                    let end = col.get(i + 1).map_or(w, |c| c - 8.0);
                    let p = ui.painter().with_clip_rect(Rect::from_min_max(egui::pos2(r.left() + col[i], r.top()), egui::pos2(r.left() + end, r.bottom())).intersect(ui.clip_rect()));
                    let font = FontId::new(13.0, FontFamily::Name("semi".into()));
                    let used = p.text(egui::pos2(r.left() + col[i], r.center().y), egui::Align2::LEFT_CENTER, text, font.clone(), c);
                    if i == 5 && !more.is_empty() {
                        p.text(egui::pos2(used.right() + 6.0, r.center().y), egui::Align2::LEFT_CENTER, more, font, DIM);
                    }
                }
                b
            };
            crate::kit::line(ui, 34.0, |ui| {
                ui.label(big("Missiles", 14.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.allocate_ui_with_layout(Vec2::new(152.0, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if let Some(v) = seg(ui, &[("0", "All"), ("1", "Only yours")], o.get("study.mine")) {
                            o.set("study.mine", v);
                        }
                    });
                });
            });
            line(ui, ["Missile", "Fired by", "At", "Range", "Flight", "Result"].map(|t| (t, DIM)), "", 28.0, None);
            let tall = 32.0;
            let yours = |id: Option<u64>| id.is_some_and(|i| study.own.contains(&i));
            // Fired by the player, or at the player.
            let shots: Vec<_> = study.shots.iter().enumerate().filter(|(_, m)| !o.on("study.mine") || yours(m.from) || yours(m.to)).collect();
            if shots.is_empty() {
                ui.label(dim("No missile yet."));
            }
            egui::ScrollArea::vertical().id_salt("shots").auto_shrink(false).show_rows(ui, tall, shots.len(), |ui, range| {
                for i in range {
                    let (i, m) = shots[i];
                    let (word, c, more, by) = graphs::outcome(m, l.metric);
                    let far = m.range.map_or("–".into(), |r| l.far(r));
                    let b = line(ui, [(&m.name, INK), (&m.by, gauges::side_color(Some(m.side))), (&clock(m.t - self.span.0), INK), (&far, INK), (&format!("{:.0} s", m.end - m.t), INK), (word, c)], &more, tall, Some(shot == Some(i)));
                    b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, shot == Some(i), format!("{} {} {word} {more}", m.name, m.by)));
                    focus(ui, &b);
                    let b = if more.is_empty() { b } else { b.on_hover_text(if more == by { more.clone() } else { format!("{more}, {by}") }) };
                    if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        (go, shot, who) = (Some(m.t + 0.5), Some(i), Some(m.id));
                        if m.from.is_some_and(|f| study.people.iter().any(|p| p.id == f)) && m.to.is_some() {
                            two = Some([m.from, m.to]);
                        }
                    }
                }
            });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let name = |id: u64| study.people.iter().find(|p| p.id == id).map_or("Nobody", |p| p.name.as_str());
            crate::kit::line(ui, 36.0, |ui| {
                ui.spacing_mut().interact_size.y = 36.0;
                let w = (ui.available_width() - 76.0) / 2.0;
                for (k, word) in ["From", "to"].into_iter().enumerate() {
                    ui.label(word);
                    let now = ids.map(|p| if k == 0 { p.0 } else { p.1 });
                    let c = egui::ComboBox::from_id_salt(("two", k)).width(w - 8.0).height(420.0).truncate().selected_text(semi(now.map_or("Nobody", name))).show_ui(ui, |ui| {
                        for p in &study.people {
                            if ui.selectable_label(now == Some(p.id), format!("{}, {}", p.name, p.plane)).clicked() {
                                let mut t = [ids.map(|p| p.0), ids.map(|p| p.1)];
                                t[k] = Some(p.id);
                                (two, who) = (Some(t), t[0]);
                            }
                        }
                    });
                    c.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("{word} {}", now.map_or("Nobody", name))));
                }
            });
            let Some(p) = &self.pair else {
                ui.label(dim("No aircraft yet."));
                return;
            };
            let n = p.now;
            let text = |k: &str, v: Option<f64>| v.map_or("–".into(), |v| { let (a, b) = facts::show(k, v, l.metric); if b == "°" { a + b } else { format!("{a} {b}") } });
            tiles(ui, &[(&text("near", n[0]), "Range"), (&text("close", n[1]), "Closure"), (&text("asp", n[2]), "Aspect"), (&text("dalt", n[3]), "Height difference")], 4);
            if let Some(v) = seg(ui, &[("0", "Whole flight"), ("300", "5 minutes"), ("60", "1 minute")], o.get("study.win")) {
                o.set("study.win", v);
            }
            let (r, b) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            b.widget_info(|| egui::WidgetInfo::slider(true, self.t - self.span.0, "Speed, altitude, G, angle of attack, energy and range over time"));
            if let Some(at) = b.interact_pointer_pos() {
                go = Some(p.from + ((at.x - r.left() - graphs::LEFT) / (r.width() - graphs::LEFT - graphs::RIGHT)).clamp(0.0, 1.0) as f64 * (p.to - p.from));
            }
            graphs::graph(&Pic::new(ui.painter(), r, 0, 1.0, l.text), p, p.sides, p.own.map(|o| !o), self.t, l.metric);
            b.on_hover_cursor(egui::CursorIcon::Crosshair);
        });
        if let Some(t) = go {
            (self.t, self.follow) = (t.min(self.span.1), false);
        }
        self.shot = shot;
        if who.is_some() {
            self.eye.who = who;
        }
        if let Some(t) = two {
            self.two = t;
            ui.ctx().request_repaint();
        }
    }

    /// How it looks on a tablet and a phone, smaller.
    fn tablet_page(&self, ui: &mut Ui, o: &Opts) {
        let all = ui.max_rect();
        let on = o.on("tab.on");
        let w = (all.width() * 0.66).min((all.height() - 60.0) * 1.42);
        let pw = (all.width() * 0.22).min((all.height() - 60.0) * 0.5);
        let left = all.center().x - (w + pw + 26.0) / 2.0;
        for (phone, x, size) in [(false, left, Vec2::new(w, w / 1.42)), (true, left + w + 26.0, Vec2::new(pw, pw * 2.0))] {
            let r = Rect::from_min_size(egui::pos2(x, all.center().y - size.y / 2.0), size);
            ui.painter().rect(r, 24, BG, Stroke::new(12.0, LINE), StrokeKind::Inside);
            let r = r.shrink(14.0);
            let k = 0.5882;
            let big = Rect::from_min_size(egui::Pos2::ZERO, r.size() / k);
            ui.with_visual_transform(egui::emath::TSTransform::new(r.min.to_vec2(), k), |ui| {
                ui.scope_builder(egui::UiBuilder::new().max_rect(big), |ui| {
                    ui.set_clip_rect(big);
                    tablet::layout(ui, big, &tablet::shows(o, "", phone), &self.scene(o), o, None);
                });
            });
            if !on {
                ui.painter().rect_filled(r, 12, BG.gamma_multiply(0.7));
            }
        }
    }

    fn tablet_side(&mut self, ui: &mut Ui, o: &mut Opts) {
        let on = o.on("tab.on");
        if button(ui, if on { "Turn off" } else { "Turn on tablet and phone view" }, !on) {
            o.set("tab.on", !on as u8);
            if !on {
                o.set("tab.code", tablet::new_code());
            }
        }
        if on {
            let link = self.link.lock().unwrap_or_else(|e| e.into_inner());
            ui.add_space(6.0);
            if let Some(p) = &link.problem {
                ui.label(semi(p).color(RED));
            } else {
                ui.label(dim("Open this in the browser on your tablet or phone:"));
                ui.label(big(tablet::address().map_or("No network".into(), |a| format!("{a}:{}", tablet::PORT)), 22.0));
                ui.horizontal(|ui| {
                    ui.label("Code");
                    ui.label(big(o.get("tab.code"), 22.0).color(LIME));
                });
                title(ui, "Connected");
                let seen: Vec<_> = link.seen.iter().filter(|d| d.2.elapsed() < Duration::from_secs(10)).collect();
                if seen.is_empty() {
                    ui.label(dim("Nothing yet."));
                }
                for (a, phone, _) in seen {
                    row(ui, if *phone { "Phone" } else { "Tablet" }, 34.0, |ui| { ui.label(dim(a.to_string())); });
                    let key = format!("tab.as.{a}");
                    let now = o.get(&key).to_string();
                    let boards: Vec<(String, String)> = self.desk.boards.list.iter().enumerate().map(|(i, b)| (format!("board {i}"), format!("Board: {}", b.name))).collect();
                    let list = [("", "Automatic")].into_iter().chain(boards.iter().map(|b| (b.0.as_str(), b.1.as_str()))).chain(screens());
                    let name = list.clone().find(|x| x.0 == now).map_or("Automatic", |x| x.1);
                    ui.label(dim("Shows"));
                    ui.scope(|ui| {
                        ui.spacing_mut().interact_size.y = 36.0;
                        egui::ComboBox::from_id_salt(&key).width(ui.available_width() - 8.0).height(400.0).selected_text(semi(name)).show_ui(ui, |ui| {
                            for (k, name) in list {
                                if ui.selectable_label(k == now, name).clicked() {
                                    o.set(&key, k);
                                }
                            }
                        });
                    });
                }
            }
        }
        title(ui, "Tablets show, on Automatic");
        let names: Vec<(String, String)> = self.desk.boards.list.iter().enumerate().map(|(i, b)| (i.to_string(), b.name.clone())).collect();
        if let Some(b) = seg(ui, &names.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), o.get("tab.board")) {
            o.set("tab.board", b);
        }
        title(ui, "Phones show, on Automatic");
        let now = o.get("tab.phone").to_string();
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 36.0;
            egui::ComboBox::from_id_salt("phone").width(ui.available_width() - 8.0).height(400.0).selected_text(semi(screens().find(|s| s.0 == now).map_or("Radar warning", |s| s.1))).show_ui(ui, |ui| {
                for (k, name) in screens() {
                    if ui.selectable_label(k == now, name).clicked() {
                        o.set("tab.phone", k);
                    }
                }
            });
        });
        note(ui, "Works on your own Wi-Fi only, nothing goes to the internet. On the tablet itself you pick what it shows in the bar at the bottom. That changes nothing on your PC. Windows may ask once if Sortiescope may use your private network. Set the tablet itself to keep its screen on.");
    }

    fn voice_page(&mut self, ui: &mut Ui, o: &mut Opts) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            for group in ["Danger", "Fight", "Flying", "Route"] {
                card(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(big(group, 17.0));
                    for (key, _, name, example) in CALLS.iter().filter(|c| c.1 == group) {
                        let k = format!("call.{key}");
                        let mut on = o.on(&k);
                        let w = ui.available_width();
                        line(ui, 42.0, |ui| {
                            ui.allocate_ui_with_layout(Vec2::new(w * 0.42, 42.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_width(w * 0.42);
                                if check(ui, &mut on, name) {
                                    o.set(&k, on as u8);
                                }
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if button(ui, "Listen", false) {
                                    self.voice.say(Say::of(o, example, true));
                                }
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.label(dim(format!("\"{}\"", calls::words(example, o.get("voice.words") == "Short")))));
                            });
                        });
                    }
                });
            }
        });
    }

    fn voice_side(&mut self, ui: &mut Ui, o: &mut Opts) {
        let on = o.on("voice.on");
        if button(ui, if on { "Turn callouts off" } else { "Turn callouts on" }, !on) {
            o.set("voice.on", !on as u8);
            if !on {
                self.voice.say(Say::of(o, "Callouts on", true));
            }
        }
        pick(ui, o, "Wording", "voice.words", &same(["Short", "Full"]));
        pick(ui, o, "Speaking speed", "voice.rate", &same(["Slow", "Normal", "Fast"]));
        slider(ui, o, "Volume", "voice.volume", 0.0, 100.0, 5.0, |v| format!("{v}%"));
        checks(ui, o, "Options", &[("voice.cut", "Missile warnings interrupt the rest"), ("voice.rec", "Also speak in recordings"), ("voice.own", "Only what your own aircraft noticed")]);
        note(ui, "Missile warnings also use the positions DCS shares, so they can warn of a missile your aircraft can't see. The last option turns that off.");
        title(ui, "Said this flight");
        let said: Vec<(f64, String)> = self.calls.iter().rev().filter(|c| o.on(&format!("call.{}", c.key)) && (!self.live || c.t <= self.span.1)).take(200).map(|c| (c.t, calls::words(&c.text, o.get("voice.words") == "Short"))).collect();
        if said.is_empty() {
            ui.label(dim(if self.live && !on { "Nothing, callouts are off." } else { "Nothing yet." }));
        }
        for (t, text) in said {
            if entry(ui, "", INK, &text, "", &clock(t - self.span.0), false) {
                (self.t, self.follow) = (t - 1.0, false);
            }
        }
    }

    fn landing_side(&mut self, ui: &mut Ui, o: &Opts) {
        let l = Look::of(o, "");
        let mut click = None;
        {
            let s = self.scene(o);
            let list = &s.story.trip.landings;
            let i = self.touch.or(list.len().checked_sub(1)).unwrap_or(0);
            if let Some(m) = list.get(i) {
                ui.horizontal(|ui| {
                    ui.label(big(m.score.to_string(), 34.0));
                    ui.label(dim("out of 100").size(18.0));
                });
                ui.label(dim(&m.say));
                ui.add_space(6.0);
                let text = |k: &str, v: f64| { let (a, b) = facts::show(k, v, l.metric); if b == "°" { a + b } else { format!("{a} {b}") } };
                let mut rows = vec![("Speed at touchdown", text("ias", m.speed)), ("Descent at touchdown", text("climb", m.sink)), ("Bank at touchdown", text("bank", m.bank)), ("Runway direction", text("hdg", m.heading))];
                rows.extend(m.aoa.map(|a| ("AoA at touchdown", text("aoa", a))));
                for (name, v) in rows {
                    row(ui, name, 38.0, |ui| { ui.label(big(v, 15.0)); });
                }
            } else {
                ui.label(big("No landing", 26.0));
                ui.label(dim("Land and it shows up here by itself."));
            }
            if !list.is_empty() {
                title(ui, "Landings in this flight");
            }
            for (k, m) in list.iter().enumerate() {
                if entry(ui, &m.score.to_string(), LIME, &m.place, &format!("At {}", facts::show("clock", m.t - s.start, false).0), "", k == i) {
                    click = Some((k, m.t));
                }
            }
        }
        if let Some((k, t)) = click {
            (self.touch, self.t, self.follow, self.playing) = (Some(k), t - 30.0, false, false);
        }
        note(ui, "The score is worked out by Sortiescope, DCS does not grade landings here. DCS does not share where its runways are either, so the line is where you rolled after touchdown.");
    }

    fn mfd(&mut self, ui: &mut Ui, o: &mut Opts) {
        let all = ui.max_rect();
        let n = (o.num("mfd.n") as usize).clamp(1, 3);
        let gap = 12.0;
        let w = (all.height() - 44.0).min((all.width() - gap * (n - 1) as f32) / n as f32);
        let left = all.center().x - (w * n as f32 + gap * (n - 1) as f32) / 2.0;
        for i in 0..n {
            let r = Rect::from_min_size(egui::pos2(left + i as f32 * (w + gap), all.center().y - (w + 42.0) / 2.0), Vec2::new(w, w + 42.0));
            let (src, pop) = (format!("mfd.src{i}"), format!("mfd.pop{i}"));
            let out = o.on(&pop);
            ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(r.min, Vec2::new(w, 36.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                if button(ui, if out { "Put back" } else { "Pop out" }, false) {
                    o.set(&pop, !out as u8);
                }
                let now = o.get(&src).to_string();
                ui.scope(|ui| {
                    ui.spacing_mut().interact_size.y = 36.0;
                    ui.spacing_mut().button_padding = Vec2::new(12.0, 8.0);
                    let v = &mut ui.visuals_mut().widgets;
                    (v.inactive.weak_bg_fill, v.hovered.weak_bg_fill, v.open.weak_bg_fill, v.active.weak_bg_fill) = (RAISE, HOVER, HOVER, HOVER);
                    egui::ComboBox::from_id_salt(&src).width(ui.available_width() - 8.0).height(400.0).selected_text(semi(scopes::kind_name(&now))).show_ui(ui, |ui| {
                        for (k, name) in scopes::KINDS {
                            if ui.selectable_label(k == now, name).clicked() {
                                o.set(&src, k);
                            }
                        }
                    });
                });
            });
            let b = Rect::from_min_max(egui::pos2(r.left(), r.top() + 42.0), r.max);
            ui.painter().rect(b, 10, DEEP, Stroke::new(1.0, LINE), StrokeKind::Inside);
            if out {
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "In its own window", FontId::proportional(14.0), DIM);
            } else {
                picture(ui, b.shrink(14.0), o, o.get(&src), &self.now);
            }
        }
    }

    /// The pictures in their own windows. They stay open on every page. Gives back whether a setting changed.
    pub fn windows(&mut self, ctx: &egui::Context, o: &mut Opts) -> bool {
        let before = o.clone();
        let monitors = monitors();
        for i in 0..(o.num("mfd.n") as usize).clamp(1, 3) {
            let (pop, at) = (format!("mfd.pop{i}"), format!("mfd.at{i}"));
            if !o.on(&pop) {
                continue;
            }
            let src = o.get(&format!("mfd.src{i}")).to_string();
            let now = &self.now;
            let (back, moved) = pop_out(ctx, ("mfd", i), scopes::kind_name(&src), o.get(&at), i, &monitors, o, self.quiet, |ui, all| {
                let side = all.width().min(all.height()) - 24.0;
                picture(ui, Rect::from_center_size(all.center(), Vec2::splat(side)), o, &src, now);
            });
            if back {
                o.set(&pop, 0);
            } else if let Some(v) = moved {
                o.set(&at, v);
            }
        }
        let s = Scene { now: &self.now, facts: &self.facts, story: story(&self.loaded, &self.live_story.1, self.live), past: &self.past, opts: o, start: self.span.0, end: self.span.1, said: self.calls.iter().rev().find(|c| c.t <= self.t && o.on(&format!("call.{}", c.key))).filter(|c| self.t - c.t < 12.0) };
        let was = self.desk.boards.out.clone();
        let mut i = 0;
        self.desk.boards.out.retain_mut(|(p, at)| {
            let (back, moved) = pop_out(ctx, ("piece", i), gauges::name(&p.kind), at, i + 3, &monitors, o, self.quiet, |ui, all| board::piece(ui, all.shrink(6.0), p, &s));
            i += 1;
            if let Some(v) = moved {
                *at = v;
            }
            !back
        });
        if self.desk.boards.out != was {
            self.desk.boards.save(o);
        }
        *o != before
    }
}

/// A picture in its own window. Gives back whether to close it, and where it is when that changed.
#[allow(clippy::too_many_arguments)]
fn pop_out(ctx: &egui::Context, id: (&str, usize), name: &str, at: &str, i: usize, monitors: &[[i32; 4]], o: &Opts, quiet: bool, mut draw: impl FnMut(&Ui, Rect)) -> (bool, Option<String>) {
    let mut place = place(at, monitors, o.get("mfd.screen"), o.get("mfd.shape") == "Fill" && id.0 == "mfd", i, ctx.pixels_per_point());
    if quiet {
        place = place.translate(Vec2::splat(-20000.0));
    }
    let fixed = o.on("mfd.fixed");
    let view = egui::ViewportBuilder::default().with_title(format!("{name} - Sortiescope")).with_position(place.min).with_inner_size(place.size()).with_min_inner_size([180.0, if id.0 == "mfd" { 180.0 } else { 90.0 }])
        .with_decorations(!o.on("mfd.bare")).with_resizable(!fixed).with_active(false);
    let view = if o.on("mfd.top") { view.with_always_on_top() } else { view };
    let (back, moved) = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(id), view, |ui, _| {
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0, hex(0x08090b));
        let grip = ui.interact(all, ui.scope_id().with("grip"), Sense::drag());
        let corner = Rect::from_min_max(all.max - Vec2::splat(22.0), all.max);
        if !fixed && grip.drag_started() {
            let from = grip.interact_pointer_pos().unwrap_or_default();
            ui.ctx().send_viewport_cmd(if corner.contains(from) { egui::ViewportCommand::BeginResize(egui::viewport::ResizeDirection::SouthEast) } else { egui::ViewportCommand::StartDrag });
        }
        draw(ui, all);
        let mut back = ui.input(|i| i.viewport().close_requested());
        if ui.rect_contains_pointer(all) {
            let head = Rect::from_min_size(all.min, Vec2::new(all.width(), 34.0));
            ui.painter().rect_filled(head, 0, RAISE);
            ui.scope_builder(egui::UiBuilder::new().max_rect(head.shrink2(Vec2::new(8.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                ui.spacing_mut().interact_size.y = 26.0;
                back |= ui.button("Put back").clicked();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(semi(name).size(13.0)).truncate()));
            });
        }
        let moved = ui.input(|i| {
            let v = i.viewport();
            Some((v.outer_rect?, v.inner_rect?, i.pixels_per_point, i.pointer.any_down()))
        });
        (back, moved)
    });
    let moved = moved.filter(|m| !m.3 && m.1.width() > 100.0 && o.get("mfd.shape") != "Fill").map(|(outer, inner, k, _)| [outer.min.x * k, outer.min.y * k, inner.width() * k, inner.height() * k].map(|v| (v.round() as i32).to_string()).join(","));
    (back, moved.filter(|v| v != at))
}

fn picture(ui: &Ui, r: Rect, o: &Opts, src: &str, n: &Now) {
    let l = Look::of(o, "mfd.");
    let g = Pic::new(ui.painter(), r, (o.num("mfd.turn") / 90.0) as u32, o.num("mfd.light") / 100.0, l.text);
    scopes::draw(src, &g, n, o, &l);
}

/// Where a window goes, in points: where it was, if a monitor is still there, or on the chosen monitor.
fn place(saved: &str, monitors: &[[i32; 4]], which: &str, fill: bool, i: usize, scale: f32) -> Rect {
    let k = match which { "Main" => 0, "Third" => 2, _ => 1 };
    let m = monitors.get(k).or(monitors.last()).copied().unwrap_or([0, 0, 1920, 1080]);
    let v: Vec<i32> = saved.split(',').filter_map(|s| s.parse().ok()).collect();
    let r = match v[..] {
        _ if fill => m,
        [x, y, w, h] if monitors.iter().any(|m| x + w / 2 >= m[0] && x + w / 2 < m[0] + m[2] && y + 20 >= m[1] && y + 20 < m[1] + m[3]) => [x, y, w, h],
        _ => [m[0] + 80 + i as i32 * 460, m[1] + 80, 440, 440],
    };
    Rect::from_min_size(egui::pos2(r[0] as f32, r[1] as f32) / scale, Vec2::new(r[2] as f32, r[3] as f32) / scale)
}

/// Every monitor in pixels: left, top, width, height. The main one first, the rest from left to right.
pub fn monitors() -> Vec<[i32; 4]> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Foundation::{LPARAM, RECT}, Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR}};
        unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, list: LPARAM) -> i32 {
            let (r, list) = unsafe { (*r, &mut *(list as *mut Vec<[i32; 4]>)) };
            list.push([r.left, r.top, r.right - r.left, r.bottom - r.top]);
            1
        }
        let mut list: Vec<[i32; 4]> = Vec::new();
        unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut list as *mut _ as LPARAM) };
        // Windows puts the main monitor at 0, 0.
        list.sort_by_key(|m| ((m[0], m[1]) != (0, 0), m[0]));
        list
    }
    #[cfg(not(windows))]
    vec![]
}

/// Two boxes on top of each other, the lower one this tall.
fn stack(ui: &Ui, low: f32) -> (Rect, Rect) {
    let all = ui.max_rect();
    let y = all.bottom() - low;
    (Rect::from_min_max(all.min, egui::pos2(all.right(), y - 10.0)), Rect::from_min_max(egui::pos2(all.left(), y), all.max))
}
fn pane<'a>(ui: &'a Ui, r: Rect, name: &str, l: &Look) -> Pic<'a> {
    ui.painter().rect(r, 10, DEEP, Stroke::new(1.0, LINE), StrokeKind::Inside);
    ui.painter().text(r.min + Vec2::new(14.0, 12.0), egui::Align2::LEFT_TOP, name, FontId::new(14.0, FontFamily::Name("big".into())), INK);
    Pic::new(ui.painter(), Rect::from_min_max(r.min + Vec2::new(14.0, 38.0), r.max - Vec2::new(14.0, 12.0)), 0, 1.0, l.text)
}
/// Numbers with a name below, some next to each other.
pub fn tiles(ui: &mut Ui, list: &[(&str, &str)], across: usize) {
    let w = (ui.available_width() - 8.0 * (across - 1) as f32) / across as f32;
    for pair in list.chunks(across) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (v, name) in pair {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 60.0), Sense::hover());
                let p = ui.painter_at(r);
                p.rect_filled(r, 8, RAISE);
                p.text(r.min + Vec2::new(11.0, 20.0), egui::Align2::LEFT_CENTER, v, FontId::new(18.0, FontFamily::Name("big".into())), INK);
                p.text(r.min + Vec2::new(11.0, 44.0), egui::Align2::LEFT_CENTER, name, FontId::new(12.0, FontFamily::Name("semi".into())), DIM);
            }
        });
    }
}
/// A line to click: a number, a name with something below it, and something at the end.
pub fn entry(ui: &mut Ui, n: &str, c: Color32, name: &str, sub: &str, end: &str, on: bool) -> bool {
    let (r, b) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if sub.is_empty() { 34.0 } else { 46.0 }), Sense::click());
    b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("{n} {name}")));
    let p = ui.painter_at(r);
    if on || b.hovered() {
        p.rect_filled(r, 7, if on { HOVER } else { RAISE });
    }
    let semi = |z: f32| FontId::new(z, FontFamily::Name("semi".into()));
    let left = if n.is_empty() { 8.0 } else { 44.0 };
    p.text(r.left_center() + Vec2::new(8.0, 0.0), egui::Align2::LEFT_CENTER, n, FontId::new(15.0, FontFamily::Name("big".into())), c);
    let end_at = p.text(r.right_center() - Vec2::new(8.0, 0.0), egui::Align2::RIGHT_CENTER, end, semi(14.0), DIM);
    let cut = p.with_clip_rect(Rect::from_min_max(r.min, egui::pos2(end_at.left() - 6.0, r.bottom())).intersect(ui.clip_rect()));
    cut.text(r.left_center() + Vec2::new(left, if sub.is_empty() { 0.0 } else { -8.0 }), egui::Align2::LEFT_CENTER, name, semi(14.0), INK);
    cut.text(r.left_center() + Vec2::new(left, 10.0), egui::Align2::LEFT_CENTER, sub, semi(12.0), DIM);
    focus(ui, &b);
    b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn cam_name(c: Cam) -> &'static str {
    match c { Cam::Chase => "Chase", Cam::Cockpit => "Cockpit", Cam::Free => "Free", Cam::Flyby => "Fly-by", Cam::Lock => "Lock" }
}

/// Tests can ask for a camera: SORTIESCOPE_CAM=0 to 4.
fn start_eye() -> Eye {
    let n = std::env::var("SORTIESCOPE_CAM").ok().and_then(|c| c.parse::<usize>().ok()).unwrap_or(0);
    Eye { cam: [Cam::Chase, Cam::Cockpit, Cam::Free, Cam::Flyby, Cam::Lock][n.min(4)], ..Eye::default() }
}

/// Keeps the graphs of the two aircraft up to date. They are only drawn again when something changed.
#[allow(clippy::too_many_arguments)]
fn compare(f: &Flight, s: &Story, y: &Study, two: [Option<u64>; 2], span: (f64, f64), end: f64, t: f64, o: &Opts, win: &mut f64, out: &mut Option<Pair>) {
    let own = now::own_at(f, t).map(|x| x.0);
    let a = two[0].or(own).or(out.as_ref().map(|p| p.ids.0)).or(y.people.first().map(|p| p.id));
    // Whoever was picked for us stays, unless the first one changed.
    let kept = out.as_ref().filter(|p| Some(p.ids.0) == a && p.ids.1 != 0).map(|p| p.ids.1);
    let Some(a) = a else { *out = None; return };
    let b = two[1].or(kept).or_else(|| y.against(f, a, t)).unwrap_or(0);
    let long = o.num("study.win") as f64;
    let (from, to) = if long == 0.0 || span.1 - span.0 <= long { span } else {
        if t < *win || t > *win + long {
            *win = t - long * 0.25;
        }
        *win = win.clamp(span.0, span.1 - long);
        (*win, *win + long)
    };
    let mine = |id: u64| y.own.contains(&id) || own == Some(id);
    if out.as_ref().is_none_or(|p| p.ids != (a, b) || (p.from, p.to) != (from, to)) {
        *out = Some(fight::pair(f, s, (a, b), [mine(a), mine(b)], from, to, end));
    }
    if let Some(p) = out {
        p.at(f, t);
    }
}

/// Works out missing seconds of the last minute, a few at a time so nothing stutters.
fn fill(past: &mut BTreeMap<i64, Facts>, screens: &mut Screens, f: &Flight, s: &Story, t: f64, ctx: &egui::Context) {
    let end = t.floor() as i64;
    if past.len() > 600 {
        past.retain(|q, _| (end - 60..=end).contains(q));
    }
    let missing: Vec<i64> = (end - 60..=end).filter(|q| !past.contains_key(q)).collect();
    for q in missing.iter().take(12) {
        let n = now::now(f, screens, *q as f64);
        past.insert(*q, facts::facts(f, s, &n, screens));
    }
    if missing.len() > 12 {
        ctx.request_repaint();
    }
}
/// What fills a small screen by itself.
pub fn screens<'a>() -> impl Iterator<Item = (&'a str, &'a str)> + Clone {
    gauges::PIECES.iter().filter(|p| p.2 != "Lists" || p.0 == "threats" || p.0 == "shots").map(|p| (p.0, p.1)).chain([("layers", "Map with all layers")])
}

fn story<'a>(loaded: &'a Result<Option<Loaded>, String>, live: &'a Story, on: bool) -> &'a Story {
    match loaded { Ok(Some(l)) if !on => &l.story, _ => live }
}

fn same<const N: usize>(l: [&str; N]) -> [(&str, &str); N] {
    l.map(|v| (v, v))
}
pub fn title(ui: &mut Ui, name: &str) {
    ui.add_space(12.0);
    ui.label(big(name, 14.0));
}
pub fn note(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(dim(text).size(13.0));
}
fn pick(ui: &mut Ui, o: &mut Opts, name: &str, key: &str, list: &[(&str, &str)]) {
    title(ui, name);
    if let Some(v) = seg(ui, list, o.get(key)) {
        o.set(key, v);
    }
}
fn checks(ui: &mut Ui, o: &mut Opts, name: &str, list: &[(&str, &str)]) {
    title(ui, name);
    ui.spacing_mut().item_spacing.y = 0.0;
    for (key, text) in list {
        let mut on = o.on(key);
        if check(ui, &mut on, text) {
            o.set(key, on as u8);
        }
    }
    ui.spacing_mut().item_spacing.y = 6.0;
}
pub fn slider(ui: &mut Ui, o: &mut Opts, name: &str, key: &str, min: f32, max: f32, step: f32, text: impl Fn(f32) -> String) {
    title(ui, name);
    let mut v = o.num(key);
    let t = text(v);
    if slide(ui, name, &mut v, min, max, step, &t) {
        o.set(key, v);
    }
}
pub fn field(ui: &mut Ui, v: &mut String, hint: &str, width: f32) -> bool {
    egui::Frame::new().fill(DEEP).stroke(Stroke::new(1.0, LINE)).corner_radius(7).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| ui.add(egui::TextEdit::singleline(v).frame(egui::Frame::NONE).hint_text(dim(hint)).desired_width(width)).changed()).inner
}

fn mfd_choices(ui: &mut Ui, o: &mut Opts) {
    pick(ui, o, "Screens", "mfd.n", &same(["1", "2", "3"]));
    let was = o.get("mfd.screen").to_string();
    pick(ui, o, "New windows open on", "mfd.screen", &same(["Main", "Second", "Third"]));
    if was != o.get("mfd.screen") {
        o.reset(&["mfd.at"]);
    }
    pick(ui, o, "Window shape", "mfd.shape", &[("Square", "Square"), ("Fill", "Fill the monitor")]);
    checks(ui, o, "Windows", &[("mfd.top", "Always on top"), ("mfd.bare", "Hide the frame"), ("mfd.fixed", "Lock in place"), ("mfd.again", "Open them again next time")]);
    pick(ui, o, "Turn the picture", "mfd.turn", &[("0", "0°"), ("90", "90°"), ("180", "180°"), ("270", "270°")]);
    pick(ui, o, "Colour", "mfd.color", &same(["Green", "Lime", "Blue", "White"]));
    pick(ui, o, "Text size", "mfd.text", &same(["Small", "Normal", "Large"]));
    slider(ui, o, "Brightness", "mfd.light", 30.0, 150.0, 5.0, |v| format!("{v}%"));
    note(ui, "Drag a window to move it, or its lower right corner to resize it. The DCS screens are drawn by Sortiescope from what the aircraft shares. They follow the page you have open in the cockpit, but they are not a copy of the picture.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_come_back_only_where_a_monitor_is() {
        let two = [[0, 0, 2560, 1440], [2560, 0, 1920, 1080]];
        let at = |saved, which, fill, two: &[[i32; 4]]| { let r = place(saved, two, which, fill, 0, 1.0); [r.left(), r.top(), r.width(), r.height()] };
        assert_eq!(at("2700,50,500,500", "Main", false, &two), [2700.0, 50.0, 500.0, 500.0]);
        assert_eq!(at("2700,50,500,500", "Second", false, &two[..1]), [80.0, 80.0, 440.0, 440.0]);
        assert_eq!(at("", "Second", false, &two), [2640.0, 80.0, 440.0, 440.0]);
        assert_eq!(at("2700,50,500,500", "Second", true, &two), [2560.0, 0.0, 1920.0, 1080.0]);
        assert_eq!(at("rubbish", "Third", false, &[]), [80.0, 80.0, 440.0, 440.0]);
    }
}
