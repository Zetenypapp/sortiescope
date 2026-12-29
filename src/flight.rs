//! A flight in memory, and where everything was at any moment in it.
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Neutral,
    Red,
    Blue,
}

/// What an object is. `kind` is the DCS type (level1..level4 of wsTypes.lua).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub side: Side,
    pub kind: [u8; 4],
    pub country: u16,
    pub human: bool,
    pub name: String,
    pub unit: String,
    pub group: String,
}

impl Info {
    pub fn is_aircraft(&self) -> bool {
        self.kind[0] == 1 && !self.is_decoy()
    }
    /// Flares and chaff: DCS files them under air, free fall.
    pub fn is_decoy(&self) -> bool {
        self.kind[..2] == [1, 3]
    }
    pub fn is_weapon(&self) -> bool {
        self.kind[0] == 4
    }
}

/// Degrees, metres above the sea, radians. Heading 0 is north, clockwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub heading: f64,
    pub pitch: f64,
    pub bank: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub info: Info,
    pub samples: Vec<(f64, Pose)>,
    /// Set when the object was destroyed or left. None: still there at the end.
    pub gone: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub t: f64,
    pub name: String,
    pub args: Vec<String>,
}

/// A reading from the player's own aircraft, e.g. "g" or "emitter". Missing numbers are NaN.
#[derive(Clone, Debug)]
pub struct Own {
    pub t: f64,
    pub key: String,
    pub values: Vec<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct Flight {
    pub meta: BTreeMap<String, String>,
    pub tracks: BTreeMap<u64, Track>,
    pub events: Vec<Event>,
    pub own: Vec<Own>,
}

/// Name, where it is (degrees), and the meridian its flat grid is drawn around.
pub const MAPS: [(&str, [f64; 4], f64); 12] = [
    ("Caucasus", [39.0, 48.0, 27.0, 48.0], 33.0), ("Sinai", [25.0, 31.3, 28.0, 36.5], 33.0), ("Syria", [31.3, 39.0, 29.0, 43.0], 39.0), ("Iraq", [28.0, 38.0, 38.0, 50.0], 45.0),
    ("Persian Gulf", [21.0, 33.0, 46.0, 64.0], 57.0), ("Afghanistan", [27.0, 40.0, 58.0, 76.0], 63.0), ("Nevada", [33.0, 40.0, -120.0, -111.0], -117.0), ("Normandy or The Channel", [47.0, 53.0, -5.0, 6.0], -3.0),
    ("Cold War Germany", [48.0, 56.0, 6.0, 18.0], 21.0), ("Kola", [63.0, 72.0, 7.0, 43.0], 21.0), ("Marianas", [10.0, 22.0, 136.0, 152.0], 147.0), ("South Atlantic", [-60.0, -45.0, -80.0, -50.0], -57.0),
];

/// DCS counts headings from the top of its flat map, which is up to 8 degrees off true north. Checked
/// on the Caucasus map only: there it matches flown tracks and the datalink of the F/A-18C.
pub fn true_heading(p: &Pose) -> f64 {
    let map = MAPS.iter().find(|(_, b, _)| (b[0]..b[1]).contains(&p.lat) && (b[2]..b[3]).contains(&p.lon));
    map.map_or(p.heading, |m| wrap(p.heading + (p.lon - m.2).to_radians() * p.lat.to_radians().sin()))
}

pub fn wrap(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Position between two samples: a curve through both that also leaves each one at the speed the
/// neighbouring samples give it, so turns stay round in slow motion.
fn curve(p: [f64; 4], t: [f64; 4], at: f64) -> f64 {
    let span = t[2] - t[1];
    let slope = |a: usize, b: usize| {
        let d = t[b] - t[a];
        if d > 0.0 { (p[b] - p[a]) / d * span } else { 0.0 }
    };
    let (m1, m2) = (slope(0, 2), slope(1, 3));
    let u = (at - t[1]) / span;
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * p[1] + (u3 - 2.0 * u2 + u) * m1 + (3.0 * u2 - 2.0 * u3) * p[2] + (u3 - u2) * m2
}

/// Objects that stand still are only stored when they move, so after a longer hole than this the
/// object waited at the old place rather than drifting slowly to the new one.
const HOLE: f64 = 2.0;

/// Whether the object stood still between two samples. When DCS itself hangs for some seconds the hole
/// is as long, but then everything has flown on at its speed.
fn waited(a: &(f64, Pose), b: &(f64, Pose)) -> bool {
    let north = (b.1.lat - a.1.lat) * 111_200.0;
    let east = ((b.1.lon - a.1.lon + 180.0).rem_euclid(360.0) - 180.0) * 111_320.0 * a.1.lat.to_radians().cos();
    let speed = north.hypot(east).hypot(b.1.alt - a.1.alt) / (b.0 - a.0).max(1e-9);
    b.0 - a.0 > HOLE && !(b.0 - a.0 < 30.0 && (20.0..1500.0).contains(&speed))
}

impl Track {
    pub fn at(&self, t: f64) -> Option<Pose> {
        let s = &self.samples;
        if s.is_empty() || t < s[0].0 || self.gone.is_some_and(|g| t > g) {
            return None;
        }
        let next = s.partition_point(|x| x.0 <= t);
        let i = next - 1;
        if next == s.len() || waited(&s[i], &s[next]) {
            return Some(s[i].1);
        }
        // A neighbour across a hole says nothing about the speed here.
        let before = if i > 0 && !waited(&s[i - 1], &s[i]) { i - 1 } else { i };
        let after = if next + 1 < s.len() && !waited(&s[next], &s[next + 1]) { next + 1 } else { next };
        let k = [before, i, next, after];
        let times = k.map(|j| s[j].0);
        let (a, b) = (s[i].1, s[next].1);
        let u = (t - s[i].0) / (s[next].0 - s[i].0);
        let place = |f: fn(&Pose) -> f64| curve(k.map(|j| f(&s[j].1)), times, t);
        let turn = |a: f64, b: f64| wrap(a + wrap(b - a) * u);
        // Longitudes are unrolled around the current one, for flights across the date line.
        let lon = curve(k.map(|j| a.lon + (s[j].1.lon - a.lon + 180.0).rem_euclid(360.0) - 180.0), times, t);
        Some(Pose {
            lat: place(|p| p.lat),
            lon: (lon + 180.0).rem_euclid(360.0) - 180.0,
            alt: place(|p| p.alt),
            heading: turn(a.heading, b.heading),
            pitch: turn(a.pitch, b.pitch),
            bank: turn(a.bank, b.bank),
        })
    }
}

impl Flight {
    /// Shooter, weapon, target, time. An estimate, because DCS doesn't always report kills: a weapon
    /// and an aircraft that disappear together, close to each other. The shooter is the aircraft
    /// nearest to where the weapon first showed up.
    pub fn hits(&self) -> Vec<(u64, u64, u64, f64)> {
        let metres = |a: &Pose, b: &Pose| {
            let north = (a.lat - b.lat) * 111_320.0;
            let east = (a.lon - b.lon) * 111_320.0 * a.lat.to_radians().cos();
            (north * north + east * east + (a.alt - b.alt).powi(2)).sqrt()
        };
        // Few aircraft among thousands of shells: pick them out once.
        let planes: Vec<(&u64, &Track)> = self.tracks.iter().filter(|(_, k)| k.info.is_aircraft()).collect();
        let aircraft = || planes.iter().copied();
        let mut hits: Vec<(u64, u64, u64, f64)> = Vec::new();
        for (weapon, w) in self.tracks.iter().filter(|(_, k)| k.info.is_weapon()) {
            let (Some(end), Some(first), Some(last)) = (w.gone, w.samples.first(), w.samples.last()) else { continue };
            let target = aircraft().filter(|(_, k)| k.gone.is_some_and(|g| (g - end).abs() < 0.5)).filter_map(|(id, k)| Some((*id, metres(&last.1, &k.samples.last()?.1)))).filter(|x| x.1 < 150.0).min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((target, _)) = target.filter(|x| hits.iter().all(|h| h.2 != x.0)) else { continue };
            let shooter = aircraft().filter(|(id, _)| **id != target).filter_map(|(id, k)| Some((*id, metres(&first.1, &k.at(first.0)?)))).min_by(|a, b| a.1.total_cmp(&b.1));
            hits.extend(shooter.map(|s| (s.0, *weapon, target, end)));
        }
        hits
    }

    pub fn span(&self) -> (f64, f64) {
        let mut out = (f64::INFINITY, f64::NEG_INFINITY);
        let ends = self.tracks.values().flat_map(|k| [k.samples.first(), k.samples.last()]).flatten().map(|s| s.0);
        let gone = self.tracks.values().filter_map(|k| k.gone);
        for t in ends.chain(gone).chain(self.events.iter().map(|e| e.t)).chain(self.own.iter().map(|o| o.t)) {
            out = (out.0.min(t), out.1.max(t));
        }
        if out.0 > out.1 { (0.0, 0.0) } else { out }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(points: &[(f64, f64, f64)]) -> Track {
        let samples = points.iter().map(|&(t, lat, heading)| (t, Pose { lat, heading, ..Default::default() })).collect();
        Track { samples, ..Default::default() }
    }

    #[test]
    fn works_out_a_hit_when_dcs_reports_none() {
        let track = |kind, path: &[(f64, f64)], gone| Track { info: Info { kind, ..Default::default() }, samples: path.iter().map(|(t, lat)| (*t, Pose { lat: *lat, alt: 4000.0, ..Default::default() })).collect(), gone };
        let (jet, missile, flare) = ([1, 1, 1, 2], [4, 4, 7, 136], [1, 3, 31, 14]);
        let mut f = Flight::default();
        f.tracks.insert(1, track(jet, &[(0.0, 42.0), (1.0, 42.0)], None));
        f.tracks.insert(2, track(jet, &[(0.0, 42.05), (1.0, 42.05)], Some(1.0)));
        f.tracks.insert(3, track(missile, &[(0.0, 42.0001), (1.0, 42.0497)], Some(1.0)));
        f.tracks.insert(4, track(flare, &[(0.0, 42.05), (1.0, 42.05)], Some(1.0)));
        f.tracks.insert(5, track(missile, &[(0.0, 42.0001), (1.0, 42.03)], Some(1.0)));
        assert_eq!(f.hits(), [(1, 3, 2, 1.0)]);
        assert!(f.tracks[&4].info.is_decoy() && !f.tracks[&4].info.is_aircraft());
    }

    #[test]
    fn goes_through_every_sample() {
        let k = track(&[(0.0, 1.0, 0.0), (0.1, 1.3, 0.1), (0.2, 1.1, 0.2), (0.35, 2.0, 0.3)]);
        for (t, p) in &k.samples {
            assert!((k.at(*t).unwrap().lat - p.lat).abs() < 1e-12);
        }
    }

    #[test]
    fn steady_speed_stays_steady_with_uneven_samples() {
        let k = track(&[(0.0, 0.0, 0.0), (0.1, 0.1, 0.0), (0.25, 0.25, 0.0), (0.3, 0.3, 0.0), (0.5, 0.5, 0.0)]);
        for i in 0..=50 {
            let t = i as f64 * 0.01;
            assert!((k.at(t).unwrap().lat - t).abs() < 1e-9, "at {t}");
        }
    }

    #[test]
    fn turns_the_short_way_past_north() {
        let k = track(&[(0.0, 0.0, 350f64.to_radians()), (1.0, 0.0, 10f64.to_radians())]);
        assert!(wrap(k.at(0.5).unwrap().heading).abs() < 1e-9);
    }

    #[test]
    fn crosses_the_date_line() {
        let mut k = track(&[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)]);
        k.samples[0].1.lon = 179.9;
        k.samples[1].1.lon = -179.9;
        assert!((k.at(0.5).unwrap().lon.abs() - 180.0).abs() < 1e-9);
    }

    #[test]
    fn flies_on_while_dcs_hangs() {
        let k = track(&[(0.0, 42.0, 0.0), (0.1, 42.0002, 0.0), (3.1, 42.0062, 0.0), (3.2, 42.0064, 0.0)]);
        for t in [0.5, 1.6, 2.9] {
            assert!((k.at(t).unwrap().lat - 42.0 - t * 0.002).abs() < 1e-9, "at {t}");
        }
    }

    #[test]
    fn waits_across_a_hole_and_ends_when_gone() {
        let mut k = track(&[(0.0, 1.0, 0.0), (60.0, 2.0, 0.0)]);
        k.gone = Some(61.0);
        assert_eq!(k.at(30.0).unwrap().lat, 1.0);
        assert_eq!(k.at(60.5).unwrap().lat, 2.0);
        assert!(k.at(-0.1).is_none() && k.at(61.1).is_none());
    }
}
