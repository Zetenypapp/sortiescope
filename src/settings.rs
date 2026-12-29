//! What the user chose, as `key=value` lines in %APPDATA%\Sortiescope, and where things are.
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub dcs: PathBuf,
    pub recordings: PathBuf,
    pub auto: bool,
    pub weapons: bool,
    pub opts: Opts,
}

/// How the pages look: small choices by name. Only what differs from `START` is kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opts(std::collections::BTreeMap<String, String>);

const START: [(&str, &str); 119] = [
    ("film.kills", "1"), ("film.merges", "1"), ("film.launches", "1"), ("film.shape", "16:9"), ("film.size", "1080p"), ("film.rate", "60"),
    ("study.map", "0"),    ("world.trails", "1"), ("world.labels", "1"), ("drag.x", "0"), ("drag.y", "0"),
    ("study.win", "0"), ("study.mine", "0"),
    ("units", "Aviation"),
    ("show.rwr", "1"), ("show.radar", "1"), ("show.stores", "1"), ("show.sys", "1"), ("text", "Normal"), ("color", "Lime"), ("fuel", "3000"),
    ("rwr.text", "Both"), ("rwr.scan", "1"), ("rwr.lock", "1"), ("rwr.launch", "1"), ("rwr.land", "1"), ("rwr.friends", "1"), ("rwr.size", "100"), ("rwr.most", "12"), ("rwr.rings", "1"), ("rwr.clock", "0"), ("rwr.line", "1"), ("rwr.north", "0"),
    ("beep.new", "0"), ("beep.lock", "1"), ("beep.launch", "1"),
    ("radar.view", "Square"), ("radar.range", "Auto"), ("radar.width", "60"), ("tag.name", "1"), ("tag.height", "1"), ("tag.close", "0"), ("radar.heads", "1"), ("radar.trail", "0"), ("radar.grid", "1"), ("radar.readout", "1"), ("radar.link", "1"), ("radar.reach", "1"),
    ("mfd.n", "2"), ("mfd.src0", "L"), ("mfd.src1", "R"), ("mfd.src2", "M"), ("mfd.pop0", "0"), ("mfd.pop1", "0"), ("mfd.pop2", "0"), ("mfd.at0", ""), ("mfd.at1", ""), ("mfd.at2", ""), ("mfd.screen", "Second"), ("mfd.shape", "Square"), ("mfd.top", "1"), ("mfd.bare", "1"), ("mfd.fixed", "0"), ("mfd.again", "1"), ("mfd.turn", "0"), ("mfd.light", "100"),
    ("map.up", "North"), ("map.path", "1"), ("map.others", "1"), ("map.sites", "1"), ("map.wind", "1"), ("map.rings", "1"), ("map.panel", "1"), ("ground.learn", "0"), ("map.land", "1"), ("map.places", "1"), ("map.risk", "0"), ("map.names", "1"), ("risk.way", "Safest"), ("risk.fighters", "1"), ("risk.height", "0"), ("voice.on", "0"), ("voice.words", "Full"), ("voice.rate", "Normal"), ("voice.volume", "80"), ("voice.cut", "1"), ("voice.rec", "1"), ("voice.own", "0"),
    ("call.missile", "1"), ("call.lock", "1"), ("call.ground", "1"), ("call.stall", "1"), ("call.clear", "1"), ("call.radar", "0"), ("call.away", "1"), ("call.kill", "1"), ("call.near", "1"), ("call.last", "1"), ("call.g", "1"), ("call.slow", "1"), ("call.fuel", "1"), ("call.auto", "1"), ("call.way", "1"), ("call.off", "1"),
    ("log.on", "0"), ("log.dcs", "1"), ("log.speed", "1"), ("log.tablet", "1"), ("log.card", "1"), ("log.flight", "0"),
    ("tab.on", "0"), ("tab.board", "0"), ("tab.phone", "rwr"), ("tab.code", ""),
    ("dash.cur", "0"), ("dash.boards", ""), ("dash.out", ""),
    ("mfd.color", "Green"), ("mfd.text", "Normal"),
];

impl Opts {
    pub fn get(&self, k: &str) -> &str {
        self.0.get(k).map(String::as_str).or_else(|| START.iter().find(|s| s.0 == k).map(|s| s.1)).unwrap_or("")
    }
    pub fn on(&self, k: &str) -> bool {
        self.get(k) == "1"
    }
    pub fn num(&self, k: &str) -> f32 {
        self.get(k).parse().ok().filter(|v: &f32| v.is_finite()).or_else(|| START.iter().find(|s| s.0 == k)?.1.parse().ok()).unwrap_or(0.0)
    }
    pub fn set(&mut self, k: &str, v: impl ToString) {
        let v = v.to_string().replace(['\n', '\r'], " ");
        if START.iter().find(|s| s.0 == k).map_or("", |s| s.1) == v {
            self.0.remove(k);
        } else {
            self.0.insert(k.into(), v);
        }
    }
    /// Back to the start for every name that begins with one of these.
    pub fn reset(&mut self, begins: &[&str]) {
        self.0.retain(|k, _| !begins.iter().any(|b| k.starts_with(b)));
    }
}

/// SORTIESCOPE_HOME keeps tests and screenshot runs away from the real folders.
/// Where the app keeps its own things.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("SORTIESCOPE_HOME").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from).unwrap_or_default();
    home.join("Sortiescope")
}
fn file() -> PathBuf {
    folder().join("settings.txt")
}

fn saved_games() -> PathBuf {
    if let Some(h) = std::env::var_os("SORTIESCOPE_HOME") {
        return h.into();
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_SavedGames, SHGetKnownFolderPath}};
        let mut p = std::ptr::null_mut();
        // Asked from Windows, because the folder can be moved to another drive.
        unsafe {
            let ok = SHGetKnownFolderPath(&FOLDERID_SavedGames, 0, std::ptr::null_mut(), &mut p) == 0;
            let path = ok.then(|| {
                let n = (0..).take_while(|&i| *p.add(i) != 0).count();
                PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, n)))
            });
            CoTaskMemFree(p.cast());
            if let Some(path) = path {
                return path;
            }
        }
    }
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Saved Games")
}

/// Looks like a DCS folder in Saved Games.
pub fn is_dcs(p: &Path) -> bool {
    p.join("Config").is_dir() || p.join("Logs").is_dir()
}

impl Settings {
    pub fn load() -> Self {
        let games = saved_games();
        let dcs = ["DCS", "DCS.openbeta", "DCS.release"].iter().map(|n| games.join(n)).find(|p| is_dcs(p)).unwrap_or_else(|| games.join("DCS"));
        // Not Documents: OneDrive often uploads that, and recordings must stay on this PC.
        let start = Self { dcs, recordings: games.join("Sortiescope"), auto: true, weapons: true, opts: Opts::default() };
        std::fs::read_to_string(file()).map(|s| start.clone().with(&s)).unwrap_or(start)
    }

    fn with(mut self, text: &str) -> Self {
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "dcs" if !v.is_empty() => self.dcs = v.into(),
                "recordings" if !v.is_empty() => self.recordings = v.into(),
                "auto" => self.auto = v == "1",
                "weapons" => self.weapons = v == "1",
                _ => {
                    if let Some(k) = k.strip_prefix("o.") {
                        self.opts.set(k, v);
                    }
                }
            }
        }
        self
    }

    fn text(&self) -> String {
        let opts: String = self.opts.0.iter().map(|(k, v)| format!("o.{k}={v}\n")).collect();
        format!("dcs={}\nrecordings={}\nauto={}\nweapons={}\n{opts}", self.dcs.display(), self.recordings.display(), self.auto as u8, self.weapons as u8)
    }

    /// For the log: without the code of the tablet.
    pub fn shown(&self) -> String {
        self.text().lines().map(|l| if l.starts_with("o.tab.code=") { "o.tab.code=(hidden)\n".into() } else { format!("{l}\n") }).collect()
    }

    pub fn save(&self) -> io::Result<()> {
        let f = file();
        if log::log_enabled!(target: "app", log::Level::Debug) {
            let was = Self::load().shown();
            self.shown().lines().filter(|l| !was.lines().any(|w| w == *l)).for_each(|l| log::debug!(target: "app", "Setting {l}"));
        }
        std::fs::create_dir_all(f.parent().unwrap())?;
        std::fs::write(f, self.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_the_same_and_ignores_rubbish() {
        let a = Settings { dcs: r"D:\Saved Games\DCS=x".into(), recordings: r"E:\r".into(), auto: false, weapons: true, opts: Opts::default() };
        let mut a = a;
        a.opts.set("name.gS", "Big = search\nradar");
        a.opts.set("rwr.size", 130);
        a.opts.set("rwr.most", "12"); // as it starts: not kept
        assert_eq!((a.opts.0.len(), a.opts.num("rwr.size"), a.opts.num("rwr.most"), a.opts.on("show.rwr")), (2, 130.0, 12.0, true));
        let b = Settings { dcs: "".into(), recordings: "".into(), auto: true, weapons: false, opts: Opts::default() };
        assert_eq!(b.clone().with(&a.text()), a);
        assert_eq!(b.clone().with("hello\nwhat=1\ndcs="), b);
    }
}
