//! The text on the cockpit displays. DCS sends whole pages; a recording only keeps what changed, as
//! "screen" events: display number, then `name\tvalue` for each new value and `name` for what went.
use crate::flight::{Event, Flight, Track};
use std::collections::{BTreeMap, HashMap};

pub type Page = BTreeMap<String, String>;

/// A page as `list_indication` gives it. Things without a value stay: a lock is only a symbol that is
/// there or not. Names can come twice, so later ones get a number.
pub fn parse(text: &str) -> Page {
    let mut page = Page::new();
    for part in text.split("-----------------------------------------\n") {
        let mut lines = part.lines().map(str::trim);
        let Some(name) = lines.next().filter(|n| !n.is_empty() && *n != "}" && *n != "children are {") else { continue };
        let value = lines.filter(|l| !l.is_empty() && *l != "}" && *l != "children are {").collect::<Vec<_>>().join(" ").replace('\t', " ");
        let mut key = name.replace('\t', " ");
        let mut n = 2;
        while page.contains_key(&key) {
            key = format!("{name}#{n}");
            n += 1;
        }
        page.insert(key, value);
    }
    page
}

fn apply(page: &mut Page, args: &[String]) {
    for a in args {
        match a.split_once('\t') {
            Some((k, v)) => drop(page.insert(k.into(), v.into())),
            None => drop(page.remove(a)),
        }
    }
}

/// Turns what DCS sends into what is kept.
#[derive(Default)]
pub struct Keeper {
    pages: HashMap<String, Page>,
    /// A long page comes in parts, each saying where it starts.
    part: Option<(f64, String, String)>,
}

impl Keeper {
    /// Gives back what to store, if anything. `args` is display number, where the part starts, text.
    pub fn display(&mut self, t: f64, args: &[String]) -> Vec<Event> {
        let [n, start, text] = args else { return vec![] };
        let first = start == "1";
        let done = if first { self.flush() } else { None };
        match &mut self.part {
            _ if first => self.part = Some((t, n.clone(), text.clone())),
            Some(p) if p.1 == *n => p.2 += text,
            _ => {} // its beginning got lost
        }
        // A part under the limit is the last one, so the page is ready now.
        done.into_iter().chain(if text.len() < 6900 { self.flush() } else { None }).collect()
    }

    pub fn flush(&mut self) -> Option<Event> {
        let (t, n, text) = self.part.take()?;
        self.page(t, n, parse(&text.replace("\\n", "\n")))
    }

    /// Single values, `name\tvalue`. They only ever get added or changed.
    pub fn values(&mut self, t: f64, n: &str, args: &[String]) -> Option<Event> {
        let mut page = self.pages.get(n).cloned().unwrap_or_default();
        apply(&mut page, args);
        self.page(t, n.into(), page)
    }

    /// What to keep for any event from DCS.
    pub fn event(&mut self, t: f64, name: &str, args: &[String]) -> Vec<Event> {
        match name {
            "display" => self.display(t, args),
            "values" => self.values(t, "cockpit", &args.iter().map(|a| a.replacen('=', "\t", 1)).collect::<Vec<_>>()).into_iter().collect(),
            _ => vec![Event { t, name: name.into(), args: args.to_vec() }],
        }
    }

    fn page(&mut self, t: f64, n: String, new: Page) -> Option<Event> {
        let old = self.pages.entry(n.clone()).or_default();
        let mut args: Vec<_> = new.iter().filter(|(k, v)| old.get(*k) != Some(v)).map(|(k, v)| format!("{k}\t{v}")).collect();
        args.extend(old.keys().filter(|k| !new.contains_key(*k)).cloned());
        *old = new;
        // The file has room for 255 values per event; a first page can have more.
        (!args.is_empty()).then(|| Event { t, name: "screen".into(), args: std::iter::once(n).chain([args.join("\n")]).collect() })
    }
}

/// Recordings from before 29 December 2026 have the whole texts.
pub fn upgrade(f: &mut Flight) {
    if !f.events.iter().any(|e| e.name == "display") {
        return;
    }
    let mut keep = Keeper::default();
    let (mut dump, mut at) = (String::new(), f64::MIN);
    let old = std::mem::take(&mut f.events);
    for e in old {
        match e.name.as_str() {
            "display" => f.events.extend(keep.display(e.t, &e.args)),
            // Once a minute, all cockpit values as "name:value" lines in parts.
            "params" => {
                if e.t != at {
                    dump.clear();
                }
                at = e.t;
                dump += e.args.last().map_or("", |s| s);
                if e.args.last().is_some_and(|s| s.len() < 6900) {
                    let list: Vec<_> = dump.split("\\n").filter(|l| l.starts_with("HMD_")).map(|l| l.replacen(':', "\t", 1)).collect();
                    f.events.extend(keep.values(e.t, "cockpit", &list));
                }
            }
            _ => f.events.push(e),
        }
    }
    f.events.extend(keep.flush());
    f.events.sort_by(|a, b| a.t.total_cmp(&b.t));
}

/// Walks over the pages in time order. Going back starts over.
#[derive(Default)]
pub struct Screens {
    next: usize,
    at: f64,
    pages: HashMap<String, Page>,
    /// When each cockpit value last changed. Values of a part that is off just stop.
    changed: HashMap<String, f64>,
    read: HashMap<String, f64>,
    /// Pages last written before this belong to another type of aircraft, see `since`.
    pub from: f64,
}

/// Every aircraft the player flew.
pub fn jets(f: &Flight) -> Vec<&Track> {
    let pilot = f.meta.get("pilot").map_or("", String::as_str);
    f.tracks.values().filter(|k| k.info.is_aircraft() && k.info.human && !pilot.is_empty() && k.info.unit == pilot && !k.samples.is_empty()).collect()
}
/// When the player left the last aircraft of another type. DCS never clears its screens, so they would stay for good.
pub fn since(jets: &[&Track], t: f64) -> f64 {
    let start = |k: &Track| k.samples[0].0;
    let Some(me) = jets.iter().filter(|k| start(k) <= t).max_by(|a, b| start(a).total_cmp(&start(b))) else { return 0.0 };
    jets.iter().filter(|k| start(k) <= t && k.info.name != me.info.name).filter_map(|k| k.samples.last()).map(|s| s.0).fold(0.0, f64::max)
}

impl Screens {
    pub fn go(&mut self, f: &Flight, t: f64) {
        if t < self.at || self.next > f.events.len() {
            *self = Self::default();
        }
        self.at = t;
        while let Some(e) = f.events.get(self.next).filter(|e| e.t <= t) {
            self.next += 1;
            if let ("screen", [n, changes]) = (e.name.as_str(), e.args.as_slice()) {
                let changes: Vec<_> = changes.split('\n').map(String::from).collect();
                self.read.insert(n.clone(), e.t);
                apply(self.pages.entry(n.clone()).or_default(), &changes);
                if n == "cockpit" {
                    self.changed.extend(changes.iter().filter_map(|c| Some((c.split_once('\t')?.0.to_string(), e.t))));
                }
            }
        }
    }
    pub fn page(&self, n: &str) -> Option<&Page> {
        self.pages.get(n).filter(|_| self.read(n) >= self.from)
    }
    /// When something on this page last changed.
    pub fn read(&self, n: &str) -> f64 {
        self.read.get(n).copied().unwrap_or(f64::MIN)
    }
    pub fn changed(&self, name: &str) -> f64 {
        self.changed.get(name).copied().unwrap_or(f64::MIN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "-----------------------------------------\\n";

    #[test]
    fn keeps_only_changes_and_plays_them_back() {
        let page = |speed: &str, lock: bool| format!("{LINE}box\\n\\nchildren are {{\\n{LINE}speed\\n{speed}\\n}}\\n{LINE}PB\\nG\\nU\\nN\\n{}", if lock { format!("{LINE}Stt0\\n") } else { String::new() });
        let mut k = Keeper::default();
        let mut f = Flight::default();
        for (t, speed, lock) in [(1.0, "460", false), (2.0, "460", false), (3.0, "470", true), (4.0, "470", false)] {
            f.events.extend(k.display(t, &["1".into(), "1".into(), page(speed, lock)]));
        }
        f.events.extend(k.values(5.0, "cockpit", &["range\t7.5".into()]));
        assert_eq!(f.events.len(), 4);
        assert_eq!(f.events[1].args[1], "Stt0\t\nspeed\t470");
        let mut s = Screens::default();
        s.go(&f, 3.5);
        assert_eq!((s.page("1").unwrap()["speed"].as_str(), s.page("1").unwrap()["PB"].as_str(), s.page("1").unwrap().contains_key("Stt0")), ("470", "G U N", true));
        s.go(&f, 9.0);
        assert!(!s.page("1").unwrap().contains_key("Stt0") && s.page("cockpit").unwrap()["range"] == "7.5");
        s.go(&f, 1.5);
        assert!(s.page("1").unwrap()["speed"] == "460" && s.page("cockpit").is_none());
    }

    #[test]
    fn puts_long_pages_together() {
        let text = format!("{LINE}a\\n{}\\n{LINE}b\\n2\\n", "x".repeat(8000));
        let mut k = Keeper::default();
        assert!(k.display(1.0, &["3".into(), "1".into(), text[..7000].into()]).is_empty());
        let e = k.display(1.0, &["3".into(), "7001".into(), text[7000..].into()]);
        assert!(e.len() == 1 && e[0].args[1].ends_with("b\t2") && e[0].args[1].len() > 8000);
    }
}
