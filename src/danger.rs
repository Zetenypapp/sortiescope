//! Who can reach the player: air defences with their range, and enemy aircraft.
use crate::flight::{Flight, Side};
use crate::library::plain;
use crate::now::{contact, metres};

/// Part of the DCS name of what shoots, what pilots call it, kilometres it reaches and how high.
/// DCS keeps its own numbers for these in a locked file, so these are the publicly known ones: show them as estimates.
const REACH: [(&str, &str, f64, f64); 27] = [
    ("Kub 2P25", "SA-6", 24.0, 14.0), ("Osa 9A33 ln", "SA-8", 10.0, 5.0), ("Tor 9A331", "SA-15", 12.0, 6.0), ("CHAP_TorM2", "SA-15", 15.0, 6.0), ("Strela-10", "SA-13", 5.0, 3.5), ("Strela-1 9P31", "SA-9", 4.0, 3.5), ("2S6", "SA-19", 8.0, 3.5), ("S_75M", "SA-2", 40.0, 25.0), ("5p73 s-125", "SA-3", 25.0, 18.0),
    ("S-300PS 5P85", "SA-10", 75.0, 25.0), ("Buk 9A310", "SA-11", 35.0, 22.0), ("S-200_Launcher", "SA-5", 240.0, 40.0), ("CHAP_PantsirS1", "SA-22", 20.0, 15.0), ("HQ-7_LN", "HQ-7", 12.0, 5.5), ("Patriot ln", "Patriot", 100.0, 24.0), ("Hawk ln", "Hawk", 45.0, 18.0), ("NASAMS_LN", "NASAMS", 25.0, 14.0), ("Roland ADS", "Roland", 8.0, 5.5),
    ("rapier_fsa_launcher", "Rapier", 7.0, 3.0), ("Avenger", "Avenger", 5.0, 3.8), ("Chaparral", "Chaparral", 9.0, 3.0), ("Igla", "Shoulder missile", 5.0, 3.5), ("stinger", "Shoulder missile", 5.0, 3.5), ("ZSU-23-4", "Shilka", 2.5, 2.0), ("ZU-23", "ZU-23", 2.5, 2.0), ("Gepard", "Gepard", 3.5, 3.0), ("Vulcan", "Vulcan", 2.0, 1.5),
];

const BIG: [&str; 14] = ["A-50", "KJ-2000", "E-3", "E-2", "IL-7", "Il-7", "An-", "C-130", "C-17", "KC", "Yak-40", "Tu-", "H-6", "B-"];

/// Tankers, transports and radar planes.
pub(crate) fn big(name: &str) -> bool {
    BIG.iter().any(|b| name.contains(b))
}
/// What the radar warning shows for the radars of an air defence, and the number a HARM wants for each, the one that
/// guides the missile first. From the tables in the F/A-18C and F-16C manuals of DCS 2.9.34: both use the same numbers.
/// Empty: it has no radar, so a HARM can't be fired at it.
pub fn harm(name: &str) -> &'static [(&'static str, u16)] {
    match name {
        "SA-2" => &[("2", 126), ("S", 122)],
        "SA-3" => &[("3", 123), ("S", 122)],
        "SA-5" => &[("5", 129), ("TS", 130), ("S", 122)],
        "SA-6" => &[("6", 108)],
        "SA-8" => &[("8", 117)],
        "SA-10" => &[("10", 110), ("BB", 104), ("CS", 103)],
        "SA-11" => &[("11", 115), ("SD", 107)],
        "SA-13" => &[("13", 118)],
        "SA-15" => &[("15", 119), ("15", 132)],
        "SA-19" => &[("19", 120)],
        "SA-22" => &[("22", 134)],
        "Shilka" => &[("A", 121)],
        "HQ-7" => &[("7", 127), ("HQ", 128)],
        "Patriot" => &[("P", 202)],
        "Hawk" => &[("HK", 204), ("HK", 203), ("HK", 206)],
        "NASAMS" => &[("NS", 209)],
        "Rapier" => &[("RP", 124), ("RT", 125)],
        "Roland" => &[("RO", 201), ("RO", 205)],
        "Gepard" => &[("A", 207)],
        "Vulcan" => &[("A", 208)],
        _ => &[],
    }
}
/// What pilots call an air defence, and the metres it reaches.
pub(crate) fn reach(name: &str) -> Option<(&'static str, f64)> {
    REACH.iter().find(|r| name.contains(r.0)).map(|r| (r.1, r.2 * 1000.0))
}

#[derive(Clone, Debug)]
pub struct Site {
    pub name: &'static str,
    /// How many launchers stand together.
    pub n: u32,
    pub lat: f64,
    pub lon: f64,
    pub reach: f64,
    /// Metres from the player, over the ground, and clockwise from the nose.
    pub far: f64,
    pub az: f64,
}

#[derive(Clone, Debug)]
pub struct Foe {
    pub name: String,
    pub plane: String,
    pub range: f64,
    pub az: f64,
    pub closure: f64,
    /// Degrees its nose is away from the player.
    pub aspect: f64,
    /// Metres above the player.
    pub above: f64,
    pub lat: f64,
    pub lon: f64,
    /// Fast, and no tanker, transport or radar plane.
    pub hunter: bool,
}

/// Air defences of the other side that stand at a time, the ones that reach furthest over the player first.
/// `high`: only those that also reach up to the player.
pub fn sites(f: &Flight, me: u64, t: f64, high: bool) -> Vec<Site> {
    let Some((own, m)) = f.tracks.get(&me).and_then(|k| Some((k.info.side, k.at(t)?))) else { return vec![] };
    let mut out: Vec<Site> = Vec::new();
    for k in f.tracks.values().filter(|k| k.info.side != own && k.info.side != Side::Neutral && !k.info.is_aircraft() && !k.info.is_weapon()) {
        let Some(&(_, name, km, top)) = REACH.iter().find(|r| k.info.name.contains(r.0)) else { continue };
        let Some(p) = k.at(t) else { continue };
        if high && m.alt > p.alt + top * 1000.0 {
            continue;
        }
        let near = |s: &&mut Site| s.name == name && ((s.lat - p.lat) * 111.2).hypot((s.lon - p.lon) * 111.3 * p.lat.to_radians().cos()) < 4.0;
        if let Some(s) = out.iter_mut().find(near) {
            s.n += 1;
            continue;
        }
        let d = metres(&m, &p);
        out.push(Site { name, n: 1, lat: p.lat, lon: p.lon, reach: km * 1000.0, far: d[0].hypot(d[1]), az: crate::flight::wrap(d[1].atan2(d[0]) - m.heading) });
    }
    out.sort_by(|a, b| (a.far - a.reach).total_cmp(&(b.far - b.reach)));
    out
}

/// Enemy aircraft in the air, the nearest first.
pub fn foes(f: &Flight, me: u64, t: f64) -> Vec<Foe> {
    let Some((own, m)) = f.tracks.get(&me).and_then(|k| Some((k, k.at(t)?))) else { return vec![] };
    let mut out: Vec<Foe> = f.tracks.iter().filter(|(i, k)| **i != me && k.info.is_aircraft() && k.info.side != own.info.side && k.info.side != Side::Neutral)
        .filter(|(_, k)| crate::facts::velocity(k, t).is_some_and(|v| crate::facts::len(v) > 40.0))
        .filter_map(|(_, k)| { let (c, p) = (contact(own, t, k)?, k.at(t)?); Some(Foe { name: if k.info.unit.is_empty() { plain(&k.info.name) } else { k.info.unit.clone() }, plane: plain(&k.info.name), range: c.range, az: c.az, closure: c.closure.unwrap_or(0.0), aspect: c.aspect.unwrap_or(0.0).to_degrees(), above: c.alt.unwrap_or(m.alt) - m.alt, lat: p.lat, lon: p.lon, hunter: crate::facts::velocity(k, t).is_some_and(|v| crate::facts::len(v) > 110.0) && !big(&k.info.name) }) }).collect();
    out.sort_by(|a, b| a.range.total_cmp(&b.range));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_a_battery_and_forgets_what_is_gone() {
        let mut f = crate::sample::flight();
        let at = f.tracks[&1].at(50.0).unwrap();
        let foe = f.tracks[&3].info.side;
        for (i, name, north, gone) in [(90, "Kub 2P25 ln", 0.10, None), (91, "Kub 2P25 ln", 0.11, None), (92, "Kub 2P25 ln", 0.9, None), (93, "Osa 9A33 ln", 0.05, Some(40.0)), (94, "Ural-375", 0.0, None)] {
            let mut k = f.tracks[&3].clone();
            (k.info.name, k.info.kind, k.info.side, k.gone) = (name.into(), [2, 16, 0, 0], foe, gone);
            k.samples = vec![(0.0, crate::flight::Pose { lat: at.lat + north, lon: at.lon, ..Default::default() })];
            f.tracks.insert(i, k);
        }
        let s = sites(&f, 1, 50.0, false);
        assert_eq!(s.iter().map(|s| (s.name, s.n, s.far < s.reach)).collect::<Vec<_>>(), [("SA-6", 2, true), ("SA-6", 1, false)]);
        // At 6 km an SA-6 still reaches, nothing below 5 km does.
        assert_eq!(sites(&f, 1, 50.0, true).len(), 2);
        let a = foes(&f, 1, 50.0);
        assert!(a.len() == 2 && a[0].range <= a[1].range, "{a:?}");
    }
}
