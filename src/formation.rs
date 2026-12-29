//! Where the player is, seen from another aircraft: a leader or a tanker.
use crate::facts::velocity;
use crate::flight::Flight;
use crate::library::plain;
use crate::now::metres;

#[derive(Clone, Debug, Default)]
pub struct Form {
    pub id: u64,
    pub name: String,
    pub plane: String,
    pub tanker: bool,
    /// Metres right of it, ahead of it and above it.
    pub at: [f64; 3],
    /// Metres a second coming nearer, and faster than it.
    pub closing: f64,
    pub faster: f64,
    pub bank: f64,
    /// The last 30 seconds, the oldest first.
    pub trail: Vec<[f64; 3]>,
}

#[derive(Clone, Debug)]
pub struct Friend {
    pub id: u64,
    pub name: String,
    pub plane: String,
    pub range: f64,
}

pub fn tanker(name: &str) -> bool {
    ["KC135", "KC-135", "KC130", "KC-130", "IL-78", "Il-78", "Tanker", "KC_10", "KC-10", "KJ-2000T"].iter().any(|n| name.contains(n))
}

/// Friends in the air, the nearest first.
pub fn friends(f: &Flight, me: u64, t: f64) -> Vec<Friend> {
    let Some((own, m)) = f.tracks.get(&me).and_then(|k| Some((k, k.at(t)?))) else { return vec![] };
    let mut out: Vec<Friend> = f.tracks.iter().filter(|(i, k)| **i != me && k.info.is_aircraft() && k.info.side == own.info.side && velocity(k, t).is_some_and(|v| crate::facts::len(v) > 40.0))
        .filter_map(|(i, k)| Some(Friend { id: *i, name: if k.info.unit.is_empty() { plain(&k.info.name) } else { k.info.unit.clone() }, plane: plain(&k.info.name), range: crate::facts::len(metres(&m, &k.at(t)?)) })).collect();
    out.sort_by(|a, b| a.range.total_cmp(&b.range));
    out
}

pub fn form(f: &Flight, me: u64, to: u64, t: f64) -> Option<Form> {
    let (own, k) = (f.tracks.get(&me)?, f.tracks.get(&to)?);
    let place = |t: f64| {
        let (a, b) = (k.at(t)?, own.at(t)?);
        let [n, e, u] = metres(&a, &b);
        let (sin, cos) = a.heading.sin_cos();
        Some([e * cos - n * sin, n * cos + e * sin, u])
    };
    let at = place(t)?;
    let size = |v: [f64; 3]| crate::facts::len(v);
    let speed = |k| velocity(k, t).map_or(0.0, size);
    Some(Form {
        id: to, name: if k.info.unit.is_empty() { plain(&k.info.name) } else { k.info.unit.clone() }, plane: plain(&k.info.name), tanker: tanker(&k.info.name), at,
        closing: place(t - 1.0).map_or(0.0, |p| size(p) - size(at)), faster: speed(own) - speed(k), bank: k.at(t)?.bank,
        trail: (0..=60).rev().filter_map(|i| place(t - i as f64 * 0.5)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{Pose, Track};

    #[test]
    fn right_behind_and_below_an_eastbound_tanker() {
        let mut f = crate::sample::flight();
        let info = f.tracks[&1].info.clone();
        // East at 200 m/s; the player starts 60 m south, 80 m behind, 10 m low and comes 1 m/s nearer from behind.
        let fly = |north: f64, east: f64, v: f64, alt: f64| -> Vec<(f64, Pose)> {
            (0..=20).map(|t| (t as f64, Pose { lat: 42.0 + north / 111_200.0, lon: 41.0 + (east + v * t as f64) / (111_320.0 * 42f64.to_radians().cos()), alt, heading: std::f64::consts::FRAC_PI_2, ..Default::default() })).collect()
        };
        f.tracks.clear();
        f.tracks.insert(1, Track { info: info.clone(), samples: fly(-60.0, -80.0, 201.0, 990.0), gone: None });
        f.tracks.insert(2, Track { info: crate::flight::Info { name: "KC135MPRS".into(), ..info }, samples: fly(0.0, 0.0, 200.0, 1000.0), gone: None });
        let a = form(&f, 1, 2, 10.0).unwrap();
        assert!(a.tanker && (a.at[0] - 60.0).abs() < 0.5 && (a.at[1] + 70.0).abs() < 0.5 && (a.at[2] + 10.0).abs() < 0.5, "{:?}", a.at);
        assert!((0.5..1.0).contains(&a.closing) && (a.faster - 1.0).abs() < 0.1, "{} {}", a.closing, a.faster);
        assert_eq!(friends(&f, 1, 10.0).len(), 1);
    }
}
