//! One missile that was fired at the player: when the warning came, what the player did, how it went.
use crate::facts::{angle, len, reading, velocity};
use crate::fight::{point, Launch};
use crate::flight::Flight;
use crate::now::{metres, now, Kind};
use crate::screens::Screens;

/// One moment: metres between the two, speed of the missile, G of the player, and the angle between the
/// player's way and the missile: 0 is straight at it, 90 across its path, 180 away.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub t: f64,
    pub far: f64,
    pub speed: f64,
    pub g: f64,
    pub angle: f64,
    /// Metres north and east of where the player was at the launch.
    pub me: [f64; 2],
    pub it: [f64; 2],
}

#[derive(Clone, Debug, Default)]
pub struct Dodge {
    pub list: Vec<Moment>,
    /// The radar warning said missile.
    pub warned: Option<f64>,
    /// The first hard turn, or the first chaff or flare.
    pub acted: Option<(f64, &'static str)>,
    pub chaff: u32,
    pub flares: u32,
    pub gmax: f64,
    /// Seconds spent flying across its path, where a radar loses you.
    pub across: f64,
}

pub fn dodge(f: &Flight, m: &Launch) -> Option<Dodge> {
    const STEP: f64 = 0.25;
    let (own, k) = (f.tracks.get(&m.to?)?, f.tracks.get(&m.id)?);
    let start = own.at(m.t)?;
    let mut out = Dodge::default();
    for i in 0..=((m.end - m.t) / STEP) as usize {
        let t = m.t + i as f64 * STEP;
        let (Some(a), Some(b)) = (own.at(t), k.at(t)) else { continue };
        // Right after the launch there is no earlier place yet to get a speed from.
        let speed = velocity(k, t).map_or(0.0, len);
        let to = metres(&a, &b);
        let (p, q) = (metres(&start, &a), metres(&start, &b));
        out.list.push(Moment { t, far: len(to), speed, g: point(f, m.to?, true, t).map_or(1.0, |p| p[2]), angle: velocity(own, t).map_or(0.0, |v| angle(v, to)), me: [p[0], p[1]], it: [q[0], q[1]] });
    }
    let first = out.list.first()?.g;
    out.gmax = out.list.iter().map(|x| x.g).fold(0.0, f64::max);
    out.across = out.list.iter().filter(|x| (75.0..105.0).contains(&x.angle)).count() as f64 * STEP;
    let left = |t: f64, i: usize| reading(f, "snares", i, t);
    let used = |i: usize| left(m.t, i).zip(left(m.end, i)).map_or(0, |(a, b)| (a - b).max(0.0) as u32);
    (out.chaff, out.flares) = (used(0), used(1));
    // Whoever is turning hard already can't show a new reaction.
    out.acted = if first > 3.5 { Some((m.t, "Already turning hard")) } else { None }.or_else(|| out.list.iter().find_map(|x| {
        let less = |i: usize| left(x.t, i).zip(left(m.t, i)).is_some_and(|(a, b)| a < b);
        if x.g > 3.5 && x.g > first + 1.5 { Some((x.t, "Hard turn")) } else if less(1) { Some((x.t, "Flares")) } else if less(0) { Some((x.t, "Chaff")) } else { None }
    }));
    let mut screens = Screens::default();
    out.warned = (0..=((m.end - m.t) / 0.5) as usize).map(|i| m.t + i as f64 * 0.5).find(|t| now(f, &mut screens, *t).threats.iter().any(|x| x.kind == Kind::Launch && !x.friend));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_missile_in_the_sample() {
        let f = crate::sample::flight();
        let y = crate::fight::study(&f, &crate::facts::story(&f));
        let m = y.shots.iter().find(|m| m.to == Some(1)).unwrap();
        let d = dodge(&f, m).unwrap();
        assert!(d.warned.is_some_and(|t| t - m.t < 1.0), "{:?}", d.warned);
        assert!(d.acted.is_some_and(|a| a.0 > m.t && a.0 <= m.end) && d.flares + d.chaff > 0, "{:?} {} {}", d.acted, d.chaff, d.flares);
        assert!(d.list.len() > 20 && d.list[0].far > d.list[d.list.len() - 1].far);
    }
}
