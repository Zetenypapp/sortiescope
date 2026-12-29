//! The spoken warnings: what is said, and when. Works the same for a live flight and a recording.
use crate::gauges::hour;
use crate::scopes::{code_name, threats};
use sortiescope::facts::{Facts, Story};
use sortiescope::now::{Kind, Now};
use sortiescope::settings::Opts;
use std::collections::{HashMap, HashSet};

/// Key, group, name, example.
pub const CALLS: [(&str, &str, &str, &str); 16] = [
    ("missile", "Danger", "Missile launched at you", "Missile, 3 o'clock"), ("lock", "Danger", "Radar locked you", "MiG-29 locked you, 2 o'clock"), ("ground", "Danger", "Close to the ground", "Pull up"), ("stall", "Danger", "About to stall", "Stall"), ("clear", "Danger", "Missile no longer a threat", "Missile gone"),
    ("radar", "Fight", "New radar found you", "Osa, 5 o'clock"), ("away", "Fight", "You fired", "Missile away, 5 left"), ("kill", "Fight", "Someone was shot down", "Bandit 2 is down"), ("near", "Fight", "Enemy close", "Enemy, 5 miles, 2 o'clock"), ("last", "Fight", "Last missile", "One missile left"),
    ("g", "Flying", "High G", "High G"), ("slow", "Flying", "Too slow", "Speed"), ("fuel", "Flying", "Low fuel", "Low fuel"), ("auto", "Flying", "Autopilot turned on or off", "Autopilot off"),
    ("way", "Route", "Waypoint reached", "Next, waypoint 3"), ("off", "Route", "Off the route", "Off route, 3 miles"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub t: f64,
    pub key: &'static str,
    pub text: String,
}
impl Call {
    pub fn urgent(&self) -> bool {
        ["missile", "ground"].contains(&self.key)
    }
}

/// The same with fewer words.
pub fn words(s: &str, short: bool) -> String {
    if !short {
        return s.into();
    }
    let s = s.replace(" o'clock", "").replace(" locked you", " lock").replace(" miles", "").replace(" mile", "").replace(" is down", " down");
    match s.split_once(" away, ") { Some((a, _)) => format!("{a} away"), None => s }
}

/// Follows a flight and says what is new. Feed it moments in order.
#[derive(Default)]
pub struct Caller {
    /// Radars heard: how bad, and when last.
    heard: HashMap<String, (Kind, f64)>,
    /// What was already true, so it is said once.
    was: HashSet<&'static str>,
    missiles: HashSet<u64>,
    danger: Option<f64>,
    /// When a missile was last called out, and from where.
    warned: Option<(f64, f64)>,
    shots: HashSet<u64>,
    kills: usize,
    near: Option<f64>,
    way: Option<i32>,
    auto: Option<bool>,
    recent: Vec<(f64, String)>,
    begun: bool,
}

impl Caller {
    pub fn step(&mut self, n: &Now, f: &Facts, s: &Story, o: &Opts) -> Vec<Call> {
        let t = f.t;
        let first = !std::mem::replace(&mut self.begun, true);
        if n.me.is_none() {
            // Out of the aircraft: the next one starts clean, but old kills stay old.
            *self = Self { begun: true, kills: s.kills.iter().filter(|k| k.t <= t).count(), shots: self.shots.clone(), ..Default::default() };
            return vec![];
        }
        let mut out: Vec<(&'static str, String)> = Vec::new();
        let at = |az: Option<f64>| az.map_or(String::new(), |a| format!(", {} o'clock", hour(a)));
        let mut launch = false;
        for x in threats(n, o) {
            let key = format!("{}{}", x.place, x.code);
            let before = self.heard.get(&key).filter(|h| h.1 > t - 10.0).map(|h| h.0);
            let name = code_name(o, x.place, &x.code);
            let name = name.split(',').next().unwrap_or("Radar").to_string();
            launch |= x.kind == Kind::Launch;
            match x.kind {
                Kind::Launch if before != Some(Kind::Launch) => {
                    out.push(("missile", format!("Missile{}", at(x.az))));
                    self.warned = Some((t, x.az.unwrap_or(f64::NAN)));
                }
                Kind::Lock if before.is_none_or(|b| b == Kind::Scan) => out.push(("lock", format!("{name} locked you{}", at(x.az)))),
                Kind::Scan if before.is_none() && !x.friend => out.push(("radar", format!("{name}{}", at(x.az)))),
                _ => {}
            }
            // Two radars of one kind share a code: the worst one counts.
            let e = self.heard.entry(key).or_insert((x.kind, t));
            *e = if e.1 == t { (e.0.min(x.kind), t) } else { (x.kind, t) };
        }
        let coming: Vec<_> = if o.on("voice.own") { vec![] } else { f.coming.iter().filter(|c| c.2 < 40.0).collect() };
        for c in &coming {
            // The radar warning and the missile itself are the same news.
            let same = self.warned.is_some_and(|(q, az)| t - q < 6.0 && !(sortiescope::flight::wrap(az - c.3).abs() > 0.7));
            if self.missiles.insert(c.0) && !same {
                self.warned = Some((t, c.3));
                out.push(("missile", format!("Missile, {} o'clock", hour(c.3))));
            }
        }
        if launch || !coming.is_empty() {
            self.danger = Some(t);
        } else if self.danger.is_some_and(|d| t > d + 1.5) {
            self.danger = None;
            out.push(("clear", "Missile gone".into()));
        }
        let v = |k: &str| f.get(k);
        let up = n.gear.is_none_or(|g| g < 0.5);
        let mut once = |key: &'static str, on: bool, text: String| {
            if !on {
                self.was.remove(key);
            } else if self.was.insert(key) {
                out.push((key, text));
            }
        };
        // Only while going down fast enough to hit it within a few seconds.
        once("ground", up && v("climb").zip(v("agl")).is_some_and(|(c, h)| c < -20.0 && h / -c < 8.0), "Pull up".into());
        once("stall", v("aoa").is_some_and(|a| a > 32.0) && v("agl").is_none_or(|h| h > 30.0) || n.failed.iter().any(|x| x == "StallSignalization"), "Stall".into());
        once("g", v("g").is_some_and(|g| g > 7.5), "High G".into());
        once("slow", up && v("ias").is_some_and(|s| s < 95.0) && v("agl").is_some_and(|h| h > 150.0), "Speed".into());
        once("fuel", n.fuel.is_some_and(|x| x < o.num("fuel") as f64), "Low fuel".into());
        once("off", v("off").is_some_and(|d| d > 5556.0), format!("Off route, {:.0} miles", v("off").unwrap_or(0.0) / 1852.0));
        let left = v("msl");
        once("last", left == Some(1.0), "One missile left".into());
        for m in s.shots.iter().filter(|m| m.mine && m.t <= t) {
            if self.shots.insert(m.id) && t - m.t < 4.0 {
                out.push(("away", format!("Missile away{}", left.map_or(String::new(), |l| format!(", {l:.0} left")))));
            }
        }
        let kills: Vec<_> = s.kills.iter().filter(|k| k.t <= t).collect();
        for k in kills.iter().skip(self.kills).filter(|k| k.air && !k.me && t - k.t < 10.0) {
            // Names that mission makers give to AI are not for reading aloud.
            let who = if k.who.len() <= 14 && !k.who.contains('_') { k.who.clone() } else if k.side == n.side { "Enemy".into() } else { "Friendly".into() };
            out.push(("kill", format!("{who} is down")));
        }
        self.kills = kills.len();
        if let Some(r) = v("near").filter(|r| *r < 9260.0) {
            if self.near.is_none_or(|q| t - q > 40.0) {
                out.push(("near", format!("Enemy, {} mile{}{}", (r / 1852.0).round().max(1.0), if r < 2778.0 { "" } else { "s" }, at(f.near_at))));
                self.near = Some(t);
            }
        }
        if let Some(w) = v("wn").map(|w| w as i32) {
            if self.way.replace(w).is_some_and(|b| b != w) {
                out.push(("way", format!("Next, waypoint {w}")));
            }
        }
        let modes = &s.trip.modes;
        if let Some(a) = modes[..modes.partition_point(|m| m.0 <= t)].last().and_then(|m| m.1.auto.as_ref()).map(|a| !a.is_empty()) {
            if self.auto.replace(a).is_some_and(|b| b != a) {
                out.push(("auto", format!("Autopilot {}", if a { "on" } else { "off" })));
            }
        }
        // What was already so when the listening began is not news.
        if first {
            return vec![];
        }
        // Shot down: a falling jet has nothing more to tell.
        if s.kills.iter().any(|k| k.me && (0.0..30.0).contains(&(t - k.t))) {
            return vec![];
        }
        self.recent.retain(|r| r.0 > t - 8.0);
        out.retain(|c| {
            let new = !self.recent.iter().any(|r| r.1 == c.1);
            self.recent.push((t, c.1.clone()));
            new
        });
        out.into_iter().map(|(key, text)| Call { t, key, text }).collect()
    }
}

/// Everything that would be said in a recording.
pub fn whole(f: &sortiescope::flight::Flight, s: &Story, o: &Opts) -> Vec<Call> {
    let (from, to) = f.span();
    let (mut c, mut screens) = (Caller::default(), Default::default());
    (0..=((to - from) * 2.0).min(40_000.0) as usize).flat_map(|i| {
        let n = sortiescope::now::now(f, &mut screens, from + i as f64 / 2.0);
        c.step(&n, &sortiescope::facts::facts(f, s, &n, &screens), s, o)
    }).collect()
}

/// The voice of Windows, on its own thread. Works without internet.
pub struct Voice(std::sync::mpsc::Sender<Say>);
pub struct Say {
    pub text: String,
    /// Stops what is being said.
    pub cut: bool,
    pub volume: u16,
    pub rate: i32,
}
impl Say {
    pub fn of(o: &Opts, text: &str, cut: bool) -> Self {
        Self { text: words(text, o.get("voice.words") == "Short"), cut, volume: o.num("voice.volume") as u16, rate: match o.get("voice.rate") { "Slow" => -2, "Fast" => 5, _ => 1 } }
    }
}

impl Voice {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<Say>();
        std::thread::spawn(move || {
            #[cfg(windows)]
            unsafe {
                use windows::core::HSTRING;
                use windows::Win32::Media::Speech::{ISpVoice, SpVoice, SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK};
                use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
                // No voice is made before the first word, most people never turn this on.
                let mut voice: Option<ISpVoice> = None;
                for s in rx {
                    if voice.is_none() {
                        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                        voice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL).ok();
                    }
                    let Some(v) = &voice else { continue };
                    let _ = v.SetVolume(s.volume.min(100));
                    let _ = v.SetRate(s.rate);
                    let how = SPF_ASYNC.0 | SPF_IS_NOT_XML.0 | if s.cut { SPF_PURGEBEFORESPEAK.0 } else { 0 };
                    let _ = v.Speak(&HSTRING::from(s.text), how as u32, None);
                }
            }
            #[cfg(not(windows))]
            rx.iter().for_each(drop);
        });
        Self(tx)
    }
    pub fn say(&self, s: Say) {
        // Test runs are silent.
        if std::env::var_os("SORTIESCOPE_SHOT").is_none() && std::env::var_os("SORTIESCOPE_HIDDEN").is_none() {
            let _ = self.0.send(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_happens_in_the_sample() {
        let f = sortiescope::sample::flight();
        let s = sortiescope::facts::story(&f);
        let list = whole(&f, &s, &Opts::default());
        let said = |k: &str| list.iter().filter(|c| c.key == k).map(|c| (c.t.round(), c.text.as_str())).collect::<Vec<_>>();
        assert_eq!(said("away"), [(44.0, "Missile away, 5 left"), (said("away")[1].0, "Missile away, 4 left")], "{list:#?}");
        assert!(said("missile").len() == 1 && (47.0..50.0).contains(&said("missile")[0].0) && said("missile")[0].1.ends_with("o'clock"), "{list:#?}");
        assert!(said("clear").iter().any(|c| c.0 > 50.0) && said("kill").len() == 2 && said("way").len() == 2 && said("auto").len() == 2, "{list:#?}");
        assert!(list.len() < 40, "{list:#?}");
    }

    #[test]
    fn short_wording() {
        assert_eq!(words("MiG-29 locked you, 2 o'clock", true), "MiG-29 lock, 2");
        assert_eq!(words("Missile away, 5 left", true), "Missile away");
        assert_eq!(words("Missile away, 5 left", false), "Missile away, 5 left");
    }

    /// Silent, volume 0: only whether Windows takes the words. cargo test --bins voice -- --ignored
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn windows_voice_takes_words() {
        use windows::Win32::{Media::Speech::*, System::Com::*};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let v: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL).unwrap();
            v.SetVolume(0).unwrap();
            v.SetRate(5).unwrap();
            v.Speak(&windows::core::HSTRING::from("Missile"), SPF_IS_NOT_XML.0 as u32, None).unwrap();
        }
    }

    #[test]
    #[ignore]
    fn list_calls_of_a_recording() {
        let f = sortiescope::file::read(std::path::Path::new(&std::env::var("REC").unwrap())).unwrap().0;
        let begin = std::time::Instant::now();
        let list = whole(&f, &sortiescope::facts::story(&f), &Opts::default());
        println!("{:?}", begin.elapsed());
        list.iter().for_each(|c| println!("{:.0} {} {}", c.t - f.span().0, c.key, c.text));
    }
}
