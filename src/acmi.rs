//! Tacview's .acmi files, plain text or zipped.
use crate::flight::{Event, Flight, Pose, Side, Track};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, Cursor, Read, Write};
use std::path::Path;

/// More text than any real flight, so a broken zip can't fill the memory.
const MAX_TEXT: u64 = 2 << 30;

fn bad(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}

pub fn read(path: &Path) -> io::Result<Flight> {
    let mut data = std::fs::read(path)?;
    if data.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(Cursor::new(&data)).map_err(|e| bad(&e.to_string()))?;
        if z.is_empty() {
            return Err(bad("The .acmi file is empty"));
        }
        let mut out = Vec::new();
        z.by_index(0).map_err(|e| bad(&e.to_string()))?.take(MAX_TEXT).read_to_end(&mut out)?;
        data = out;
    }
    parse(&String::from_utf8_lossy(&data))
}

/// Splits at commas that have no backslash in front, and removes the backslashes.
fn fields(s: &str) -> Vec<String> {
    let (mut out, mut now, mut it) = (Vec::new(), String::new(), s.chars());
    while let Some(c) = it.next() {
        match c {
            '\\' => now.extend(it.next()),
            ',' => out.push(std::mem::take(&mut now)),
            _ => now.push(c),
        }
    }
    out.push(now);
    out
}

const TYPES: [(&str, [u8; 4]); 10] = [
    ("Rotorcraft", [1, 2, 0, 0]),
    ("Missile", [4, 4, 0, 0]),
    ("Bomb", [4, 5, 0, 0]),
    ("Rocket", [4, 7, 0, 0]),
    ("Shell", [4, 6, 0, 0]),
    ("Weapon", [4, 0, 0, 0]),
    ("Air", [1, 1, 0, 0]),
    ("Sea", [3, 0, 0, 0]),
    ("Static", [5, 0, 0, 0]),
    ("Ground", [2, 0, 0, 0]),
];

pub fn parse(text: &str) -> io::Result<Flight> {
    let text = text.trim_start_matches('\u{feff}');
    if !text.starts_with("FileType=text/acmi") {
        return Err(bad("Not a Tacview .acmi file"));
    }
    let mut f = Flight::default();
    f.meta.insert("source".into(), "acmi".into());
    let (mut t, mut lat0, mut lon0) = (0.0, 0.0, 0.0);
    // Tacview may use a number again once its object is gone, we don't.
    let mut live: HashMap<u64, u64> = HashMap::new();
    let mut next = 1;
    let mut lines = text.lines();
    while let Some(first) = lines.next() {
        let mut line = first.to_string();
        // A backslash at the end carries on on the next line.
        while line.ends_with('\\') {
            line.pop();
            line.push('\n');
            line.push_str(lines.next().unwrap_or_default());
        }
        if let Some(s) = line.strip_prefix('#') {
            t = s.trim().parse().ok().filter(|v: &f64| v.is_finite()).unwrap_or(t);
        } else if let Some(s) = line.strip_prefix('-') {
            let id = u64::from_str_radix(s.trim(), 16).ok().and_then(|id| live.remove(&id));
            if let Some(k) = id.and_then(|id| f.tracks.get_mut(&id)) {
                k.gone = Some(t);
            }
        } else {
            let parts = fields(&line);
            let Ok(id) = u64::from_str_radix(parts[0].trim(), 16) else { continue };
            let props = parts[1..].iter().filter_map(|p| p.split_once('='));
            if id == 0 {
                for (k, v) in props {
                    match k {
                        "ReferenceLatitude" => lat0 = v.parse().unwrap_or(0.0),
                        "ReferenceLongitude" => lon0 = v.parse().unwrap_or(0.0),
                        "Event" => {
                            let mut a = v.split('|').map(String::from);
                            let name = a.next().unwrap_or_default().to_lowercase();
                            // Numbers become ours, so an event still points at its objects.
                            let args = a.map(|s| u64::from_str_radix(&s, 16).ok().and_then(|n| live.get(&n)).map_or(s, |n| n.to_string())).collect();
                            f.events.push(Event { t, name, args });
                        }
                        _ => drop(f.meta.insert(k.into(), v.into())),
                    }
                }
                continue;
            }
            let ours = *live.entry(id).or_insert_with(|| {
                next += 1;
                next - 1
            });
            let k = f.tracks.entry(ours).or_default();
            for (name, v) in props {
                match name {
                    "T" => place(k, t, v, lat0, lon0),
                    "Name" => k.info.name = v.into(),
                    "Pilot" => k.info.unit = v.into(),
                    "Group" => k.info.group = v.into(),
                    "Type" => k.info.kind = TYPES.iter().find(|(n, _)| v.split('+').any(|p| p == *n)).map_or([0; 4], |x| x.1),
                    "Color" => k.info.side = match v { "Red" => Side::Red, "Blue" => Side::Blue, _ => Side::Neutral },
                    _ => {}
                }
            }
        }
    }
    f.tracks.retain(|_, k| !k.samples.is_empty());
    if f.tracks.is_empty() {
        return Err(bad("There is no flight in this .acmi file"));
    }
    Ok(f)
}

/// T= has 3 (place), 5 (place, map x and y), 6 (place, roll, pitch, yaw) or 9 numbers. Empty ones did
/// not change.
fn place(k: &mut Track, t: f64, v: &str, lat0: f64, lon0: f64) {
    let n: Vec<Option<f64>> = v.split('|').map(|s| s.parse().ok().filter(|v: &f64| v.is_finite())).collect();
    let mut p = k.samples.last().map_or(Pose::default(), |s| s.1);
    let get = |i: usize| n.get(i).copied().flatten();
    p.lon = get(0).map_or(p.lon, |v| v + lon0);
    p.lat = get(1).map_or(p.lat, |v| v + lat0);
    p.alt = get(2).unwrap_or(p.alt);
    if n.len() >= 6 {
        p.bank = get(3).map_or(p.bank, f64::to_radians);
        p.pitch = get(4).map_or(p.pitch, f64::to_radians);
        p.heading = get(5).map_or(p.heading, f64::to_radians);
    }
    match k.samples.last_mut() {
        Some(last) if last.0 >= t => last.1 = p,
        _ => k.samples.push((t, p)),
    }
}

fn clean(s: &str) -> String {
    s.replace('\\', "\\\\").replace(',', "\\,").replace(['\n', '\r'], " ")
}

fn kind(k: &[u8; 4]) -> &'static str {
    match (k[0], k[1]) {
        (1, 2) => "Air+Rotorcraft",
        (1, _) => "Air+FixedWing",
        (3, _) => "Sea+Watercraft",
        (4, 4) => "Weapon+Missile",
        (4, 5) => "Weapon+Bomb",
        (4, 6) => "Projectile+Shell",
        (4, 7) => "Weapon+Rocket",
        (4, _) => "Weapon",
        (5, _) => "Ground+Static",
        _ => "Ground+Vehicle",
    }
}

/// Places and events. Sensor and engine readings have no home in this format and stay behind.
pub fn text(f: &Flight) -> String {
    enum What<'a> {
        At(&'a Pose),
        Event(&'a Event),
        Gone,
    }
    let mut all = Vec::new();
    for (id, k) in &f.tracks {
        all.extend(k.samples.iter().map(|(t, p)| (*t, *id, What::At(p))));
        all.extend(k.gone.map(|t| (t, *id, What::Gone)));
    }
    all.extend(f.events.iter().map(|e| (e.t, 0, What::Event(e))));
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut s = String::from("\u{feff}FileType=text/acmi/tacview\nFileVersion=2.1\n");
    let when = f.meta.get("ReferenceTime").cloned().unwrap_or_else(|| {
        let r = f.meta.get("recorded").and_then(|r| chrono::DateTime::parse_from_rfc3339(r).ok());
        r.map_or("2000-01-01T00:00:00Z".into(), |r| r.to_utc().format("%Y-%m-%dT%H:%M:%SZ").to_string())
    });
    let _ = writeln!(s, "0,ReferenceTime={}\n0,DataSource=DCS World\n0,DataRecorder=Sortiescope", clean(&when));
    let (mut now, mut named) = (f64::NAN, std::collections::HashSet::new());
    for (t, id, what) in all {
        if t != now {
            now = t;
            let _ = writeln!(s, "#{t:.3}");
        }
        // Number 0 is the world in this format; DCS numbers are never 0, ours from files start at 1.
        match what {
            What::At(p) => {
                let _ = write!(s, "{id:x},T={:.7}|{:.7}|{:.2}|{:.2}|{:.2}|{:.2}", p.lon, p.lat, p.alt, p.bank.to_degrees(), p.pitch.to_degrees(), p.heading.to_degrees().rem_euclid(360.0));
                if named.insert(id) {
                    let i = &f.tracks[&id].info;
                    let (side, colour) = match i.side { Side::Red => ("Enemies", "Red"), Side::Blue => ("Allies", "Blue"), Side::Neutral => ("Neutral", "Grey") };
                    let _ = write!(s, ",Type={},Name={},Pilot={},Group={},Coalition={side},Color={colour}", kind(&i.kind), clean(&i.name), clean(&i.unit), clean(&i.group));
                }
                s.push('\n');
            }
            What::Gone => drop(writeln!(s, "-{id:x}")),
            What::Event(e) => {
                let args: String = e.args.iter().map(|a| format!("|{}", clean(&a.replace('|', "/")))).collect();
                let _ = writeln!(s, "0,Event=Message{args}|{}", clean(&e.name));
            }
        }
    }
    s
}

/// Zipped when the name ends in .zip.acmi, as Tacview does it.
pub fn write(path: &Path, f: &Flight) -> io::Result<()> {
    let s = text(f);
    if !path.to_string_lossy().to_lowercase().ends_with(".zip.acmi") {
        return std::fs::write(path, s);
    }
    let mut z = zip::ZipWriter::new(std::fs::File::create(path)?);
    z.start_file("flight.txt.acmi", zip::write::SimpleFileOptions::default()).map_err(io::Error::other)?;
    z.write_all(s.as_bytes())?;
    z.finish().map_err(io::Error::other)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\u{feff}FileType=text/acmi/tacview\r\nFileVersion=2.1\r\n0,ReferenceTime=2011-06-02T05:00:00Z\r\n0,ReferenceLongitude=40\r\n0,ReferenceLatitude=42\r\n0,Comments=two\\\r\nlines\\, one comma\r\n#1.5\r\n3a01,T=1.5|0.25|2000|10|5|90,Type=Air+FixedWing,Name=F-16C,Pilot=Me\\, myself,Color=Blue\r\n3a02,T=1|0|100|7|8,Type=Weapon+Missile,Color=Red\r\n#2\r\n3a01,T=|0.26||||\r\n-3a02\r\n0,Event=Destroyed|3a01|\r\n#3\r\n3a02,T=2|2|50\r\n";

    #[test]
    fn reads_the_format() {
        let f = parse(FILE).unwrap();
        assert_eq!(f.tracks.len(), 3, "a number used again is a new object");
        let a = &f.tracks[&1];
        assert_eq!((a.info.unit.as_str(), a.info.side, a.info.kind), ("Me, myself", Side::Blue, [1, 1, 0, 0]));
        let p = a.samples[1].1;
        assert!(a.samples[1].0 == 2.0 && (p.lon - 41.5).abs() < 1e-9 && (p.lat - 42.26).abs() < 1e-9 && p.alt == 2000.0);
        assert!((p.heading.to_degrees() - 90.0).abs() < 1e-9 && (p.bank.to_degrees() - 10.0).abs() < 1e-9);
        let b = &f.tracks[&2];
        assert_eq!((b.gone, b.info.side, b.samples[0].1.bank), (Some(2.0), Side::Red, 0.0), "5 numbers have no angles");
        assert_eq!((f.events[0].name.as_str(), f.events[0].args[0].as_str()), ("destroyed", "1"));
        assert_eq!(f.meta["Comments"], "two\nlines, one comma");
        assert!(parse("hello").is_err() && parse("FileType=text/acmi/tacview\n").is_err());
    }

    #[test]
    fn text_and_zip_come_back_the_same() {
        let f = crate::sample::flight();
        for end in ["txt.acmi", "zip.acmi"] {
            let p = std::env::temp_dir().join(format!("sortiescope-{}.{end}", std::process::id()));
            write(&p, &f).unwrap();
            let g = read(&p).unwrap();
            std::fs::remove_file(&p).unwrap();
            assert_eq!((g.tracks.len(), g.events.len()), (f.tracks.len(), f.events.len()));
            for a in f.tracks.values() {
                let b = g.tracks.values().find(|b| b.info.unit == a.info.unit).unwrap();
                assert_eq!((a.samples.len(), a.gone.is_some(), a.info.side), (b.samples.len(), b.gone.is_some(), b.info.side));
                let ((_, x), (_, y)) = (a.samples[a.samples.len() / 2], b.samples[b.samples.len() / 2]);
                assert!((x.lat - y.lat).abs() < 1e-6 && (x.alt - y.alt).abs() < 0.01 && crate::flight::wrap(x.heading - y.heading).abs() < 1e-3);
            }
        }
    }
}
