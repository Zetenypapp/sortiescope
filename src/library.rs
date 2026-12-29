//! What the Flights page says about each recording.
use crate::flight::{Flight, Side, MAPS};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub name: String,
    pub aircraft: String,
    pub map: &'static str,
    pub when: String,
    pub seconds: f64,
    pub kills: usize,
    /// DCS reported no kills, so these are worked out from what disappeared together.
    pub guessed: bool,
    /// The end was cut off, by a crash or a power cut.
    pub cut: bool,
    /// Paths over the ground from above, 0 to 1 both ways. Blue is true.
    pub paths: Vec<(bool, Vec<[f32; 2]>)>,
    /// What DCS sent: name, and how much of it (empty when nothing).
    pub got: Vec<(&'static str, String)>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub bytes: u64,
    pub changed: SystemTime,
}

/// Newest first.
pub fn list(folder: &Path) -> Vec<Entry> {
    let mut v: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| {
        let (path, m) = (f.path(), f.metadata().ok()?);
        let ours = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("sortie"));
        (ours && m.is_file()).then(|| Entry { bytes: m.len(), changed: m.modified().unwrap_or(SystemTime::UNIX_EPOCH), path })
    }).collect();
    v.sort_by(|a, b| b.changed.cmp(&a.changed));
    v
}

/// By where the aircraft flew, because export gives no map name.
pub fn map(lat: f64, lon: f64) -> &'static str {
    MAPS.iter().find(|(_, b, _)| (b[0]..b[1]).contains(&lat) && (b[2]..b[3]).contains(&lon)).map_or("Unknown map", |m| m.0)
}

/// DCS names like "FA-18C_hornet" the way people write them.
pub fn plain(s: &str) -> String {
    match s {
        "FA-18C_hornet" => "F/A-18C".into(),
        "F-16C_50" => "F-16C".into(),
        _ => s.replace('_', " "),
    }
}

pub fn summary(path: Option<&Path>, f: &Flight, cut: bool) -> Summary {
    let (from, to) = f.span();
    let own_id = f.own.iter().find(|o| o.key == "self").and_then(|o| o.values.first()).map(|v| *v as f64);
    // The number arrives as f32, too short for DCS's big numbers: take the nearest aircraft number.
    let own = own_id.and_then(|n| f.tracks.iter().filter(|(_, k)| k.info.is_aircraft()).min_by(|a, b| (*a.0 as f64 - n).abs().total_cmp(&(*b.0 as f64 - n).abs()))).map(|(id, _)| *id);
    // DCS says which aircraft is yours. An imported file doesn't, so there it is the first human.
    let own = own.or_else(|| if f.meta.contains_key("allowed") { None } else { f.tracks.iter().find(|(_, k)| k.info.is_aircraft() && k.info.human).map(|(id, _)| *id) });
    let me = own.map(|id| &f.tracks[&id]);
    let names: Vec<&str> = f.meta.get("pilot").map(String::as_str).into_iter().chain(me.map(|k| k.info.unit.as_str())).filter(|n| !n.is_empty()).collect();
    let mut flown: Vec<_> = f.tracks.iter().filter(|(id, k)| k.info.is_aircraft() && k.samples.len() > 1 && Some(**id) != own).collect();
    flown.sort_by_key(|(_, k)| std::cmp::Reverse(k.samples.len()));
    let lines: Vec<_> = me.into_iter().chain(flown.into_iter().map(|(_, k)| k).take(5)).filter(|k| k.samples.len() > 1).collect();
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    let squash = me.or(lines.first().copied()).and_then(|k| k.samples.first()).map_or(1.0, |s| s.1.lat.to_radians().cos());
    let thin = |k: &crate::flight::Track| -> Vec<[f64; 2]> { k.samples.iter().step_by(k.samples.len() / 120 + 1).chain(k.samples.last()).map(|(_, p)| [p.lon * squash, -p.lat]).collect() };
    let raw: Vec<_> = lines.iter().map(|k| (k.info.side != Side::Red, thin(k))).collect();
    for p in raw.iter().flat_map(|l| &l.1) {
        for i in 0..2 {
            (lo[i], hi[i]) = (lo[i].min(p[i]), hi[i].max(p[i]));
        }
    }
    let size = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);
    let paths = raw.into_iter().map(|(b, l)| (b, l.into_iter().map(|p| [0, 1].map(|i| (0.5 + (p[i] - (lo[i] + hi[i]) / 2.0) / size) as f32)).collect())).collect();

    let count = |k: &str| f.own.iter().filter(|o| o.key == k && o.values.iter().any(|v| v.is_finite())).count();
    let times = |n: usize, what: &str| if n == 0 { String::new() } else { format!("{n} {what}") };
    let events = |names: &[&str]| f.events.iter().filter(|e| names.contains(&e.name.as_str())).count();
    let (planes, weapons) = (f.tracks.values().filter(|k| k.info.is_aircraft()).count(), f.tracks.values().filter(|k| k.info.is_weapon()).count());
    let decoys = f.tracks.values().filter(|k| k.info.is_decoy()).count();
    let got = vec![
        ("Your aircraft", me.map_or(String::new(), |k| times(k.samples.len(), "positions"))),
        ("Other aircraft", times(planes.saturating_sub(me.is_some() as usize), "seen")),
        ("Missiles, bombs and shells", times(weapons, "seen")),
        ("Flares and chaff in the air", times(decoys, "seen")),
        ("Ground, ships and the rest", times(f.tracks.len() - planes - weapons - decoys, "seen")),
        ("G", times(count("g"), "readings")),
        ("AoA", times(count("aoa"), "readings")),
        ("Speed and Mach", times(count("speed"), "readings")),
        ("Radar warning", times(count("emitter"), "signals")),
        ("Radar contacts", times(count("contact"), "readings")),
        ("Locked target", times(count("locked"), "readings")),
        ("Radar settings", times(count("radar"), "readings")),
        ("Cockpit displays", times(events(&["screen"]), "changes")),
        ("Engines and fuel", times(count("engine"), "readings")),
        ("Weapons on board", times(count("station"), "readings")),
        ("Chaff and flares", times(count("snares"), "readings")),
        ("Autopilot and modes", times(events(&["mode"]), "changes")),
        ("Route", times(f.events.iter().filter(|e| e.name == "route").map(|e| e.args.len()).max().unwrap_or(0), "waypoints")),
        ("Wind", times(count("wind"), "readings")),
        ("Kills, takeoffs and landings", times(events(&["kill", "takeoff", "landing", "crash", "eject", "pilot_death"]), "events")),
    ];
    // DCS also reports missiles that hit missiles.
    let weapon = |name: &str| f.tracks.values().any(|k| k.info.is_weapon() && k.info.name == name);
    let reported = f.events.iter().filter(|e| e.name == "kill" && e.args.first().is_some_and(|a| names.contains(&a.as_str())) && !e.args.get(4).is_some_and(|v| weapon(v))).count();
    let hits = if events(&["kill"]) == 0 { f.hits().iter().filter(|h| Some(h.0) == own).count() } else { 0 };
    let place = me.or(lines.first().copied()).and_then(|k| k.samples.first()).map(|s| s.1);
    let mission = f.meta.get("mission").or(f.meta.get("Title")).filter(|m| !m.trim().is_empty()).cloned();
    Summary {
        name: mission.or_else(|| path?.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "Flight".into()),
        aircraft: me.map_or("No own aircraft".into(), |k| plain(&k.info.name)),
        map: place.map_or("Unknown map", |p| map(p.lat, p.lon)),
        when: f.meta.get("recorded").and_then(|r| chrono::DateTime::parse_from_rfc3339(r).ok()).map_or(String::new(), |r| r.format("%-d %B %Y, %H:%M").to_string()),
        seconds: to - from,
        kills: reported + hits,
        guessed: hits > 0,
        cut,
        paths,
        got,
    }
}

/// A free name in the folder for an imported file.
pub fn free(folder: &Path, stem: &str) -> PathBuf {
    (1..).map(|n| folder.join(if n == 1 { format!("{stem}.sortie") } else { format!("{stem} ({n}).sortie") })).find(|p| !p.exists()).unwrap()
}

/// Reads a Tacview file into the folder. Gives back the new file.
pub fn import(from: &Path, folder: &Path) -> std::io::Result<PathBuf> {
    let f = crate::acmi::read(from)?;
    if f.tracks.is_empty() {
        return Err(std::io::Error::other("there are no aircraft in it"));
    }
    std::fs::create_dir_all(folder)?;
    let name = from.file_name().unwrap_or_default().to_string_lossy().to_string();
    let lower = name.to_lowercase();
    let cut = [".zip.acmi", ".txt.acmi", ".acmi"].iter().find(|e| lower.ends_with(*e)).map_or(0, |e| e.len());
    let to = free(folder, &name[..name.len() - cut]);
    crate::file::write(&to, &f).inspect_err(|_| drop(std::fs::remove_file(&to)))?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_up_the_sample_flight() {
        let s = summary(None, &crate::sample::flight(), false);
        assert_eq!((s.name.as_str(), s.aircraft.as_str(), s.map, s.kills), ("Sample flight", "F/A-18C", "Caucasus", 1));
        assert!((s.seconds - 200.0).abs() < 1.0 && s.paths.len() == 4 && s.paths[0].0);
        assert!(s.paths.iter().flat_map(|p| &p.1).flatten().all(|v| (0.0..=1.0).contains(v)));
        let got = |n: &str| s.got.iter().find(|g| g.0 == n).unwrap().1.clone();
        assert_eq!((got("Other aircraft").as_str(), got("Wind").as_str()), ("3 seen", "201 readings"));
    }

    #[test]
    fn exports_and_imports_without_overwriting() {
        let d = std::env::temp_dir().join(format!("sortiescope-{}-import", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let from = d.join("My flight.zip.acmi");
        crate::acmi::write(&from, &crate::sample::flight()).unwrap();
        let (a, b) = (import(&from, &d).unwrap(), import(&from, &d).unwrap());
        assert_eq!((a.file_name().unwrap(), b.file_name().unwrap()), ("My flight.sortie".as_ref(), "My flight (2).sortie".as_ref()));
        assert_eq!((list(&d).len(), crate::file::read(&a).unwrap().0.tracks.len()), (2, 9));
        std::fs::write(&from, "hello").unwrap();
        assert!(import(&from, &d).is_err() && list(&d).len() == 2);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
