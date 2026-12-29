//! Follows the live flight on its own thread, so callouts and the tablet go on when the window is
//! minimised or behind the game. Sleeps when neither is on.
use crate::app::lock;
use crate::calls::{Call, Caller, Say, Voice};
use crate::gauges::Scene;
use sortiescope::diary;
use sortiescope::facts::{self, Facts, Story};
use sortiescope::fight::{self, Study};
use sortiescope::flight::Flight;
use sortiescope::layers::{self, Thing};
use sortiescope::now::{self, Now};
use sortiescope::record::Recorder;
use sortiescope::screens::Screens;
use sortiescope::settings::Opts;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One moment of the live flight with everything a dashboard needs.
#[derive(Clone, Default)]
pub struct Moment {
    pub now: Now,
    pub facts: Facts,
    pub story: Arc<Story>,
    pub past: BTreeMap<i64, Facts>,
    pub start: f64,
    pub end: f64,
    pub said: Option<Call>,
    /// What is on the full map, for every choice of layers a tablet asked for.
    pub things: BTreeMap<String, Arc<Vec<Thing>>>,
}

/// A choice of layers on a tablet: a name for it, the settings, and when it was last asked for.
pub type Want = (String, Opts, Instant);

pub fn on_maps(wants: &[Want], f: &Flight, y: &Study, t: f64, ground: f64) -> BTreeMap<String, Arc<Vec<Thing>>> {
    wants.iter().filter(|w| w.2.elapsed() < Duration::from_secs(4)).map(|w| (w.0.clone(), Arc::new(layers::things(f, y, t, &w.1, ground)))).collect()
}

/// How high the ground below the player is, as a guess for the land around.
pub fn low(n: &Now, f: &Facts) -> f64 {
    n.me.zip(f.get("agl")).map_or(0.0, |(m, a)| (m.alt - a).max(0.0))
}

#[derive(Default)]
pub struct Shared {
    pub opts: Opts,
    /// Someone is looking from a tablet.
    pub tablet: bool,
    pub said: Vec<Call>,
    pub moment: Moment,
    /// When the live moment came.
    pub heard: Option<Instant>,
    /// The moment of the recording that is open in the window.
    pub recorded: Option<Moment>,
    pub wants: Vec<Want>,
}

impl Moment {
    pub fn scene<'a>(&'a self, opts: &'a Opts) -> Scene<'a> {
        Scene { now: &self.now, facts: &self.facts, story: &self.story, past: &self.past, opts, start: self.start, end: self.end, said: self.said.as_ref() }
    }
}
impl Shared {
    /// A tablet shows the full map with these layers.
    pub fn want(&mut self, name: &str, o: &Opts) {
        self.wants.retain(|w| w.0 != name && w.2.elapsed() < Duration::from_secs(4));
        // More than a few tablets at once would only be somebody playing tricks.
        if self.wants.len() < 6 {
            self.wants.push((name.into(), o.clone(), Instant::now()));
        }
    }
    /// What a tablet shows: the flight that is going on, or else the open recording.
    pub fn newest(&self) -> Moment {
        match &self.recorded { Some(m) if self.heard.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) => m.clone(), _ => self.moment.clone() }
    }
}

pub fn start(recorder: Arc<Mutex<Recorder>>) -> Arc<Mutex<Shared>> {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let out = shared.clone();
    std::thread::Builder::new().name("callouts".into()).spawn(move || {
        let voice = Voice::new();
        let (mut screens, mut caller, mut number, mut story, mut looked, mut wait) = (Screens::default(), Caller::default(), 0, Arc::new(Story::default()), None::<Instant>, Duration::ZERO);
        let mut past: BTreeMap<i64, Facts> = BTreeMap::new();
        let mut last = 0.0;
        let mut study = Study::default();
        loop {
            std::thread::sleep(Duration::from_millis(150));
            let (opts, tablet, wants) = { let s = shared.lock().unwrap_or_else(|e| e.into_inner()); (s.opts.clone(), s.tablet, if s.tablet { s.wants.clone() } else { vec![] }) };
            if !opts.on("voice.on") && !tablet {
                looked = None;
                caller = Caller::default();
                std::thread::sleep(Duration::from_millis(350));
                continue;
            }
            let begin = Instant::now();
            let r = lock(&recorder);
            let live = &r.live;
            if live.number != number {
                (screens, caller, past, looked, last) = (Screens::default(), Caller::default(), BTreeMap::new(), None, 0.0);
                number = live.number;
                shared.lock().unwrap_or_else(|e| e.into_inner()).said.clear();
            }
            if live.t <= last {
                continue;
            }
            last = live.t;
            if looked.is_none_or(|t| t.elapsed() > wait) {
                let begin = Instant::now();
                story = Arc::new(facts::story(&live.flight));
                if !wants.is_empty() {
                    study = fight::study(&live.flight, &story);
                }
                (looked, wait) = (Some(begin), (begin.elapsed() * 40).max(Duration::from_secs(1)));
                diary::time("callouts and tablet, story of the flight", begin.elapsed());
            }
            let n = now::now(&live.flight, &mut screens, live.t);
            let f = facts::facts(&live.flight, &story, &n, &screens);
            let things = on_maps(&wants, &live.flight, &study, live.t, low(&n, &f));
            let start = live.flight.tracks.values().filter_map(|k| k.samples.first()).map(|s| s.0).fold(live.t, f64::min);
            drop(r);
            diary::time("callouts and tablet, all", begin.elapsed());
            past.insert(f.t.floor() as i64, f.clone());
            past.retain(|q, _| *q >= f.t.floor() as i64 - 60);
            let calls: Vec<Call> = if opts.on("voice.on") { caller.step(&n, &f, &story, &opts).into_iter().filter(|c| opts.on(&format!("call.{}", c.key))).collect() } else { vec![] };
            for c in &calls {
                log::debug!(target: "app", "Callout at {:.1} s: {}", c.t, c.key);
                voice.say(Say::of(&opts, &c.text, c.urgent() && opts.on("voice.cut")));
            }
            let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
            s.said.extend(calls);
            if tablet {
                s.moment = Moment { now: n, facts: f, story: story.clone(), past: past.clone(), start, end: last, said: s.said.last().filter(|c| last - c.t < 12.0).cloned(), things };
                s.heard = Some(Instant::now());
            }
        }
    }).expect("a thread");
    out
}
