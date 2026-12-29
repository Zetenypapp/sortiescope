//! Turns packets from DCS into recordings on disk. One file per mission.
use crate::diary;
use crate::file::{Record, Writer};
use crate::flight::{true_heading, Event, Info, Own, Pose};
use crate::live::Live;
use crate::proto::{parse, Msg};
use crate::screens::Keeper;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 42674;
/// Half of the 2 seconds a crash may cost, so a slow disk still fits.
const SAVE_EVERY: Duration = Duration::from_secs(1);
/// Missing from the full list for this long (mission seconds) means destroyed or left. More than one
/// list, because UDP can lose a packet.
const GONE_AFTER: f64 = 1.0;

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub file: Option<PathBuf>,
    pub seconds: f64,
    pub objects: usize,
    pub bytes: u64,
    /// Own aircraft, other objects, sensors. None until DCS has said.
    pub allowed: Option<[bool; 3]>,
    pub last_packet: Option<Instant>,
    pub last_save: Option<Instant>,
    pub lost_packets: u64,
    pub error: Option<String>,
}

struct Open {
    writer: Writer,
    path: PathBuf,
    first: f64,
    /// Last time each object was heard of, and the last place written for it.
    seen: HashMap<u64, (f64, Pose)>,
    infos: HashMap<u64, Info>,
    screens: Keeper,
}

pub struct Recorder {
    folder: PathBuf,
    open: Option<Open>,
    session: String,
    seq: u64,
    t: f64,
    frame: Vec<(u64, Pose)>,
    meta: HashMap<String, String>,
    warnings: Vec<String>,
    tried_save: Option<Instant>,
    /// Weapons left out because the user doesn't want them.
    skipped: HashSet<u64>,
    /// Start by itself with each mission, and whether to record right now.
    pub auto: bool,
    on: bool,
    pub weapons: bool,
    pub status: Status,
    pub live: Live,
    link: Link,
}

/// For the log: what came from DCS since the last line about it.
#[derive(Default)]
struct Link {
    since: Option<Instant>,
    packets: u32,
    bytes: usize,
    lost: u64,
    gap: Duration,
    /// Every kind of reading this session gave so far, and which of them had a value.
    kinds: BTreeMap<String, bool>,
    told: usize,
    talks: bool,
}

impl Recorder {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
            open: None,
            session: String::new(),
            seq: 0,
            t: 0.0,
            frame: Vec::new(),
            meta: HashMap::new(),
            warnings: Vec::new(),
            tried_save: None,
            skipped: HashSet::new(),
            auto: true,
            on: true,
            weapons: true,
            status: Status::default(),
            live: Live::default(),
            link: Link::default(),
        }
    }

    pub fn feed(&mut self, packet: &[u8], now: Instant) {
        let Some((session, seq, messages)) = parse(packet) else { return };
        if let Some(t) = self.status.last_packet {
            self.link.gap = self.link.gap.max(now.saturating_duration_since(t));
        }
        (self.link.packets, self.link.bytes) = (self.link.packets + 1, self.link.bytes + packet.len());
        if !std::mem::replace(&mut self.link.talks, true) {
            log::info!(target: "dcs", "DCS sends data");
            self.link.gap = Duration::ZERO;
        }
        self.status.last_packet = Some(now);
        let hook = session == "hook"; // events come from a second script with its own numbering
        if !hook {
            if session != self.session {
                let mission = self.meta.remove("mission"); // the hook says it before the session begins
                self.finish();
                log::info!(target: "dcs", "A new mission begins (session {session})");
                self.link.kinds.clear();
                self.link.told = 0;
                self.live.restart();
                self.set_meta("north", "true".into());
                if let Some(m) = mission {
                    self.set_meta("mission", m);
                }
                self.session = session;
            } else if seq > self.seq + 1 {
                self.status.lost_packets += seq - self.seq - 1;
                self.link.lost += seq - self.seq - 1;
            }
            self.seq = seq;
        }
        let mut t = self.t;
        for m in messages {
            match m {
                Msg::Time(new) if hook => t = new,
                Msg::Time(new) => {
                    self.put_frame();
                    self.t = new;
                    self.live.t = new;
                    t = new;
                }
                Msg::Begin => {}
                Msg::End => {
                    log::info!(target: "dcs", "The mission ended");
                    self.finish();
                }
                Msg::Allowed(a) => {
                    if self.status.allowed != Some(a) {
                        self.status.allowed = Some(a);
                        log::info!(target: "dcs", "Allowed: own aircraft {}, others {}, sensors {}", a[0], a[1], a[2]);
                        self.set_meta("allowed", a.map(|b| if b { '1' } else { '0' }).iter().collect());
                    }
                }
                Msg::Meta(k, v) => self.set_meta(&k, v),
                Msg::Info(id, i) => {
                    self.live.info(id, i.clone());
                    if !self.weapons && i.is_weapon() {
                        self.skipped.insert(id);
                    } else if let Some(o) = self.opened() {
                        if o.infos.get(&id) != Some(&i) {
                            o.writer.push(&Record::Info(id, i.clone()));
                            o.infos.insert(id, i);
                        }
                    }
                }
                Msg::Pose(id, mut p) => {
                    p.heading = true_heading(&p);
                    self.live.pose(t, id, p);
                    if self.skipped.contains(&id) {
                        continue;
                    }
                    let Some(o) = self.opened() else { continue };
                    let before = o.seen.insert(id, (t, p));
                    // Parked and dead things stand still: nothing new to store.
                    if before.is_none_or(|(_, old)| old != p) {
                        self.frame.push((id, p));
                    }
                }
                Msg::Full => {
                    self.put_frame();
                    self.live.full(t, GONE_AFTER);
                    let Some(o) = &mut self.open else { continue };
                    let gone: Vec<_> = o.seen.iter().filter(|(_, s)| s.0 < t - GONE_AFTER).map(|(id, s)| (*id, s.0)).collect();
                    for (id, last) in gone {
                        o.writer.push(&Record::Gone(last, id));
                        o.seen.remove(&id);
                        o.infos.remove(&id);
                    }
                }
                Msg::Own(key, values) => {
                    self.link.heard(&key, values.iter().any(|v| v.is_finite() && *v != 0.0));
                    if let ("cost", [mean, most, fps, ..]) = (key.as_str(), values.as_slice()) {
                        log::debug!(target: "dcs", "Our script takes {mean:.2} ms a frame, {most:.0} ms at most, DCS runs at {fps:.0} fps");
                    }
                    let o = Own { t, key, values };
                    self.live.own(o.clone());
                    self.push(Record::Own(o));
                }
                // Not part of a recording: it goes into the map.
                Msg::Ground(r, c, h) => crate::land::learn(r, c, &h),
                Msg::Warning(w) => {
                    if !self.warnings.contains(&w) {
                        log::warn!(target: "dcs", "Our script says: {w}");
                        self.push(Record::Event(Event { t, name: "warning".into(), args: vec![w.clone()] }));
                        self.warnings.push(w);
                    }
                }
                Msg::Event(name, args) => {
                    // Only the number of a screen or the name of an event: the rest can be other players.
                    self.link.heard(&match args.first() { Some(a) if name == "display" || name == "other" => format!("{name} {a}"), _ => name.clone() }, true);
                    self.live.event(t, &name, &args);
                    let events = self.open.as_mut().map_or(vec![], |o| o.screens.event(t, &name, &args));
                    events.into_iter().for_each(|e| self.push(Record::Event(e)));
                }
            }
        }
        self.put_frame();
        self.tick(now);
    }

    /// Call at least once a second, also when nothing arrives.
    pub fn tick(&mut self, now: Instant) {
        self.link.tick(now, self.status.last_packet, self.status.objects);
        let Some(o) = &mut self.open else { return };
        self.status.seconds = (self.t - o.first).max(0.0);
        self.status.objects = o.seen.len();
        if o.writer.is_empty() || self.tried_save.is_some_and(|s| now.duration_since(s) < SAVE_EVERY) {
            return;
        }
        self.tried_save = Some(now);
        let saved = o.writer.save();
        self.status.bytes = o.writer.bytes;
        match saved {
            Ok(()) => {
                self.status.last_save = Some(now);
                self.status.error = None;
            }
            Err(e) => self.wrong(format!("Can't save the recording: {e}")),
        }
    }

    /// The mission ended.
    pub fn finish(&mut self) {
        self.close();
        self.meta.clear();
        self.t = 0.0;
        self.on = self.auto;
        self.status.allowed = None;
    }

    /// The user's own stop and start, inside a mission.
    pub fn stop(&mut self) {
        self.close();
        self.on = false;
    }
    pub fn start(&mut self) {
        self.on = true;
    }
    pub fn waiting_for_start(&self) -> bool {
        !self.on
    }

    /// Recordings from now on go here; one that is running stays where it is.
    pub fn set_folder(&mut self, folder: &Path) {
        self.folder = folder.into();
    }

    fn close(&mut self) {
        self.put_frame();
        if let Some(mut o) = self.open.take() {
            if let Err(e) = o.writer.save() {
                self.wrong(format!("The end of {} was not saved: {e}", o.path.display()));
            }
            log::info!(target: "app", "Recording closed: {:.0} s, {} bytes, {} packets lost", self.status.seconds, o.writer.bytes, self.status.lost_packets);
        }
        self.warnings.clear();
        self.skipped.clear();
        self.frame.clear();
        self.status = Status { error: self.status.error.take(), last_packet: self.status.last_packet, allowed: self.status.allowed, ..Default::default() };
    }

    fn wrong(&mut self, text: String) {
        log::error!(target: "app", "{text}");
        self.status.error = Some(text);
    }

    fn put_frame(&mut self) {
        if !self.frame.is_empty() {
            let list = std::mem::take(&mut self.frame);
            self.push(Record::Frame(self.t, list));
        }
    }

    fn push(&mut self, r: Record) {
        if let Some(o) = &mut self.open {
            o.writer.push(&r);
        }
    }

    fn set_meta(&mut self, k: &str, v: String) {
        if self.meta.get(k) != Some(&v) {
            self.meta.insert(k.into(), v.clone());
            self.live.flight.meta.insert(k.into(), v.clone());
            self.push(Record::Meta(k.into(), v));
        }
    }

    /// The current file, started when the first object shows up.
    fn opened(&mut self) -> Option<&mut Open> {
        if self.open.is_none() && self.on {
            match self.create() {
                Ok(o) => {
                    log::info!(target: "app", "Recording to {}", o.path.display());
                    self.status.file = Some(o.path.clone());
                    self.open = Some(o);
                }
                Err(e) => self.wrong(format!("Can't start a recording in {}: {e}", self.folder.display())),
            }
        }
        self.open.as_mut()
    }

    fn create(&self) -> io::Result<Open> {
        std::fs::create_dir_all(&self.folder)?;
        let now = chrono::Local::now();
        let name = now.format("%Y-%m-%d %H-%M-%S").to_string();
        let mut n = 1;
        let (path, mut writer) = loop {
            let path = self.folder.join(if n == 1 { format!("{name}.sortie") } else { format!("{name} ({n}).sortie") });
            match Writer::create(&path) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                other => break (path, other?),
            }
        };
        writer.push(&Record::Meta("recorded".into(), now.to_rfc3339()));
        self.meta.iter().for_each(|(k, v)| writer.push(&Record::Meta(k.clone(), v.clone())));
        Ok(Open { writer, path, first: self.t, seen: HashMap::new(), infos: HashMap::new(), screens: Keeper::default() })
    }
}

impl Link {
    fn heard(&mut self, kind: &str, value: bool) {
        if let Some(v) = self.kinds.get_mut(kind) {
            *v |= value;
        } else if self.kinds.len() < 500 {
            self.kinds.insert(kind.into(), value);
        }
    }

    fn tick(&mut self, now: Instant, last: Option<Instant>, objects: usize) {
        let quiet = last.is_none_or(|t| now.saturating_duration_since(t) > Duration::from_secs(5));
        if self.talks && quiet {
            self.talks = false;
            log::info!(target: "dcs", "Nothing from DCS for 5 s: paused, busy or closed");
        }
        let since = *self.since.get_or_insert(now);
        let s = now.saturating_duration_since(since).as_secs_f64();
        if s < 10.0 {
            return;
        }
        if self.packets > 0 {
            log::debug!(target: "dcs", "{:.0} packets and {:.0} KB a second, {} lost, longest wait {} ms, {objects} objects in the recording", self.packets as f64 / s, self.bytes as f64 / s / 1e3, self.lost, self.gap.as_millis());
        }
        let has = self.kinds.values().filter(|v| **v).count() + self.kinds.len();
        if has != self.told {
            self.told = has;
            let list = |on: bool| self.kinds.iter().filter(|k| *k.1 == on).map(|k| k.0.as_str()).collect::<Vec<_>>().join(", ");
            log::debug!(target: "dcs", "Got so far: {}\nCame, but always empty or zero: {}", list(true), list(false));
        }
        (self.since, self.packets, self.bytes, self.lost, self.gap) = (Some(now), 0, 0, 0, Duration::ZERO);
    }
}

/// Runs until the program ends. Its own thread, so a busy window never costs data.
pub fn listen(recorder: Arc<Mutex<Recorder>>) -> io::Result<()> {
    let port = std::env::var("SORTIESCOPE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PORT); // for tests
    let socket = UdpSocket::bind(("127.0.0.1", port))?;
    // Room for seconds of data, in case a page holds the flight for a moment.
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Networking::WinSock::{setsockopt, SOL_SOCKET, SO_RCVBUF};
        let size = 4i32 << 20;
        setsockopt(std::os::windows::io::AsRawSocket::as_raw_socket(&socket) as _, SOL_SOCKET, SO_RCVBUF, (&size as *const i32).cast(), 4);
    }
    socket.set_read_timeout(Some(Duration::from_millis(250)))?;
    std::thread::Builder::new().name("recorder".into()).spawn(move || {
        let mut b = vec![0; 65536];
        loop {
            // An error here is the timeout, or Windows reporting a closed port on the other side.
            let got = socket.recv(&mut b);
            let begin = Instant::now();
            let mut r = recorder.lock().unwrap_or_else(|e| e.into_inner());
            let mine = Instant::now();
            match got {
                Ok(n) => r.feed(&b[..n], mine),
                Err(_) => r.tick(mine),
            }
            drop(r);
            diary::time("recorder, waiting for its turn", mine - begin);
            diary::time("recorder, one packet", mine.elapsed());
            diary::tick();
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn dir(name: &str) -> Dir {
        let p = std::env::temp_dir().join(format!("sortiescope-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Dir(p)
    }
    fn files(d: &Dir) -> Vec<PathBuf> {
        let mut v: Vec<_> = std::fs::read_dir(&d.0).unwrap().map(|f| f.unwrap().path()).collect();
        v.sort();
        v
    }
    fn info(id: u32) -> String {
        format!("I\t{id}\t2\t1\t1\t1\t1\t2\t0\tF-16C\tu{id}\tg")
    }

    #[test]
    fn records_moves_and_notices_what_is_gone() {
        let d = dir("moves");
        let mut r = Recorder::new(&d.0);
        let now = Instant::now();
        for i in 0..40 {
            let t = i as f64 * 0.1;
            let mut p = format!("S1\ta\t{}\nT\t{t}\n{}\nP\t1\t{}\t41\t1000\t0\t0\t0\n{}\nP\t3\t42\t41\t0\t0\t0\t0", i + 1, info(1), 42.0 + t / 100.0, info(3));
            if i < 15 {
                p += &format!("\n{}\nP\t2\t{}\t41\t1000\t0\t0\t0", info(2), 42.0 - t / 100.0);
            }
            r.feed((p + "\nF").as_bytes(), now + Duration::from_secs_f64(t));
        }
        r.feed(b"S1\thook\t1\nT\t3.5\nE\tlanding\tMe", now);
        assert_eq!(r.status.objects, 2);
        r.finish();
        let (f, damaged) = crate::file::read(&files(&d)[0]).unwrap();
        assert_eq!((damaged, f.tracks[&1].samples.len(), f.tracks[&2].samples.len()), (0, 40, 15));
        assert_eq!(f.tracks[&3].samples.len(), 1, "parked objects are stored once");
        assert!((f.tracks[&2].gone.unwrap() - 1.4).abs() < 1e-9 && f.tracks[&3].gone.is_none());
        assert_eq!((f.events[0].t, f.events[0].name.as_str()), (3.5, "landing"));
    }

    #[test]
    fn a_new_mission_gets_a_new_file_and_a_crash_loses_under_two_seconds() {
        let d = dir("crash");
        let mut r = Recorder::new(&d.0);
        let now = Instant::now();
        for (n, session) in ["a", "b"].iter().enumerate() {
            for i in 0..100 {
                let t = i as f64 * 0.1;
                let p = format!("S1\t{session}\t{}\nT\t{t}\n{}\nP\t1\t{}\t41\t1000\t0\t0\t0", i + 1, info(1), 42.0 + t / 100.0);
                r.feed(p.as_bytes(), now + Duration::from_secs_f64(t + n as f64 * 10.0));
            }
        }
        std::mem::forget(r); // the program dies here: nothing gets to finish
        let all = files(&d);
        assert_eq!(all.len(), 2);
        let last = |p: &PathBuf| crate::file::read(p).unwrap().0.tracks[&1].samples.last().unwrap().0;
        // By end, not by name: "x (2)" sorts before "x".
        let mut ends = [last(&all[0]), last(&all[1])];
        ends.sort_by(f64::total_cmp);
        assert!(ends[0] > 7.9 && ends[1] == 9.9, "{ends:?}");
    }

    #[test]
    fn stop_and_start_inside_a_mission_and_leave_weapons_out() {
        let d = dir("stop");
        let mut r = Recorder::new(&d.0);
        r.weapons = false;
        r.feed(b"S1\thook\t1\nT\t0\nM\tmission\tTest", Instant::now());
        let mut n = 0;
        let mut fly = |r: &mut Recorder| {
            for _ in 0..5 {
                n += 1;
                let shot = info(9).replace("\t2\t1\t1\t1\t1\t", "\t2\t4\t4\t7\t1\t");
                r.feed(format!("S1\ta\t{n}\nT\t{n}\nA\t1\t1\t0\n{}\nP\t1\t4.{n}\t4\t1\t0\t0\t0\n{shot}\nP\t9\t4.{n}\t4\t1\t0\t0\t0\nF", info(1)).as_bytes(), Instant::now());
            }
        };
        fly(&mut r);
        r.stop();
        fly(&mut r);
        assert!(r.status.file.is_none() && r.waiting_for_start() && r.status.allowed == Some([true, true, false]));
        r.start();
        fly(&mut r);
        r.finish();
        assert!(!r.waiting_for_start(), "the next mission records by itself again");
        let all: Vec<_> = files(&d).iter().map(|p| crate::file::read(p).unwrap().0).collect();
        assert_eq!(all.len(), 2);
        for f in all {
            assert_eq!((f.meta["mission"].as_str(), f.tracks.len(), f.tracks[&1].samples.len()), ("Test", 1, 5));
        }
    }

    #[test]
    fn counts_lost_packets() {
        let d = dir("lost");
        let mut r = Recorder::new(&d.0);
        for n in [1, 2, 5] {
            r.feed(format!("S1\ta\t{n}\nT\t{n}").as_bytes(), Instant::now());
        }
        assert_eq!(r.status.lost_packets, 2);
        assert!(!d.0.exists(), "no object yet, so no file");
    }
}
