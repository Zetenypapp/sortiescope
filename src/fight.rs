//! Two aircraft next to each other, and what became of every missile. All of it comes from positions,
//! so why a missile missed is an estimate and has to be shown as one.
use crate::facts::{angle, len, reading, velocity, Story};
use crate::flight::{Flight, Side, Track};
use crate::library::plain;
use crate::now::{contact, metres, own_at};
use std::collections::BTreeSet;

const G: f64 = 9.80665;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Kill,
    Miss,
    Flying,
    /// Nothing in the air was near its path: fired at the ground, or the server hides the target.
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Launch {
    pub id: u64,
    pub t: f64,
    pub name: String,
    pub by: String,
    pub side: Side,
    pub from: Option<u64>,
    pub to: Option<u64>,
    /// Metres to the target when fired.
    pub range: Option<f64>,
    /// When it hit, or was nearest to the target.
    pub end: f64,
    pub result: End,
    pub why: &'static str,
    /// The reason was worked out, not seen.
    pub guess: bool,
    /// Metres it missed by.
    pub pass: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Person {
    pub id: u64,
    pub name: String,
    pub plane: String,
    pub side: Side,
}

#[derive(Clone, Debug, Default)]
pub struct Study {
    pub shots: Vec<Launch>,
    pub people: Vec<Person>,
    /// Every aircraft the player flew.
    pub own: BTreeSet<u64>,
    /// When and what was hit.
    pub booms: Vec<(f64, u64)>,
}

fn far(a: &Track, b: &Track, t: f64) -> Option<f64> {
    Some(len(metres(&a.at(t)?, &b.at(t)?)))
}

pub fn study(f: &Flight, s: &Story) -> Study {
    let (begin, to) = f.span();
    let hits = f.hits();
    let planes: Vec<(u64, &Track)> = f.tracks.iter().filter(|(_, k)| k.info.is_aircraft()).map(|(i, k)| (*i, k)).collect();
    let decoys: Vec<&Track> = f.tracks.values().filter(|k| k.info.is_decoy()).collect();
    let mut shots: Vec<Launch> = s.shots.iter().filter_map(|m| {
        let k = f.tracks.get(&m.id)?;
        // Already on its way when the recording began: nobody saw who fired it.
        if m.from.is_none() && m.t < begin + 1.0 {
            return None;
        }
        let ground = ["AGM-", "BGM-", "Vikhr", "Kh-", "X_", "Ataka", "Shturm", "9M114", "9M120", "9M127"].iter().any(|n| m.name.starts_with(n));
        let last = k.gone.unwrap_or(to).min(m.t + 150.0);
        // The nearest it ever came to an aircraft: first roughly, then exactly.
        let nearest = |o: &Track, from: f64, to: f64, step: f64| {
            (0..=((to - from) / step).max(0.0) as usize).filter_map(|i| { let t = from + i as f64 * step; Some((far(k, o, t)?, t)) }).min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let known = hits.iter().find(|h| h.1 == m.id);
        let target = match known {
            Some(h) => planes.iter().find(|p| p.0 == h.2).copied(),
            None if ground => None,
            None => {
                let start = k.at(m.t)?;
                planes.iter().filter(|(i, o)| Some(*i) != m.from && o.info.side != k.info.side && o.at(m.t).is_some_and(|p| len(metres(&start, &p)) < 150e3))
                    .filter_map(|(i, o)| Some((nearest(o, m.t, last, 1.0)?.0, (*i, *o)))).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|x| x.0 < 15e3).map(|x| x.1)
            }
        };
        let mut out = Launch { id: m.id, t: m.t, name: m.name.clone(), by: m.by.clone(), side: m.side, from: m.from, to: target.map(|t| t.0), range: None, end: last, result: End::Unknown, why: "", guess: false, pass: None };
        let Some((_, o)) = target else {
            if m.hit {
                (out.end, out.result) = (m.end.unwrap_or(last), End::Kill);
            } else if k.gone.is_none() && to - m.t < 60.0 {
                out.result = End::Flying;
            } else if ground {
                out.why = "fired at the ground";
            }
            return Some(out);
        };
        out.range = far(k, o, m.t);
        let (_, t) = nearest(o, m.t, last, 0.5)?;
        let (pass, t) = nearest(o, (t - 0.6).max(m.t), (t + 0.6).min(last), 0.02)?;
        (out.end, out.result) = (t, End::Miss);
        if m.hit {
            (out.end, out.result) = (known.map_or(m.end.unwrap_or(t), |h| h.3), End::Kill);
        } else if k.gone.is_none() && t > to - 1.5 {
            out.result = End::Flying;
        } else {
            out.pass = Some(pass);
            let early = pass > 1000.0 && k.gone.is_some_and(|g| g - t < 0.7);
            (out.why, out.guess) = if pass > 200.0 && o.gone.is_some_and(|g| g - t < 0.7) { ("target was already down", false) } else if early { ("disappeared on the way", false) } else { (reason(k, o, &decoys, &m.name, m.t, t), true) };
        }
        Some(out)
    }).collect();
    // An aircraft that was hit goes on falling for a while: whatever arrives then didn't miss for a reason of its own.
    let down: Vec<(Option<u64>, f64)> = shots.iter().filter(|m| m.result == End::Kill && m.to.is_some()).map(|m| (m.to, m.end)).collect();
    for m in shots.iter_mut().filter(|m| m.result == End::Miss && down.iter().any(|d| d.0 == m.to && d.1 < m.end)) {
        (m.why, m.guess) = ("target was already down", false);
    }
    let pilot = f.meta.get("pilot").map_or("", String::as_str);
    let own: BTreeSet<u64> = planes.iter().filter(|(_, k)| k.info.human && !pilot.is_empty() && k.info.unit == pilot).map(|p| p.0).chain(s.shots.iter().filter(|m| m.mine).filter_map(|m| m.from)).chain(own_at(f, to).map(|o| o.0)).collect();
    let mut people: Vec<Person> = planes.iter().map(|(id, k)| Person { id: *id, name: if k.info.unit.is_empty() { plain(&k.info.name) } else { k.info.unit.clone() }, plane: plain(&k.info.name), side: k.info.side }).collect();
    people.sort_by_cached_key(|p| (!own.contains(&p.id), p.side != Side::Red, p.name.to_lowercase(), p.id));
    let mut booms: Vec<(f64, u64)> = hits.iter().map(|h| (h.3, h.2)).collect();
    booms.extend(shots.iter().filter(|m| m.result == End::Kill).filter_map(|m| Some((m.end, m.to?))).filter(|b| hits.iter().all(|h| h.2 != b.1)));
    Study { shots, people, own, booms }
}

/// Why it missed, from what the two did in the last seconds.
fn reason(k: &Track, o: &Track, decoys: &[&Track], name: &str, fired: f64, t: f64) -> &'static str {
    let radar = ["AIM-120", "AIM-7", "AIM-54", "R-27R", "R-27ER", "R-77", "MICA RF", "SD-10"].iter().any(|n| name.starts_with(n));
    let at = |q: f64| Some((velocity(k, q)?, velocity(o, q)?, metres(&o.at(q)?, &k.at(q)?)));
    if let Some((v, w, _)) = at(t - 0.1) {
        if len(v) < (len(w) * 1.15).max(250.0) {
            return "ran out of speed";
        }
    }
    let list: Vec<f64> = (0..24).map(|i| t - i as f64 * 0.5).filter(|q| *q > fired + 1.0).filter_map(|q| { let (_, w, d) = at(q)?; Some(angle(w, d)) }).collect();
    // Seconds the target flew across the missile, where a radar loses it against the ground.
    if radar && list.iter().filter(|a| (75.0..105.0).contains(*a)).count() >= 6 {
        return "target notched";
    }
    let dropped = decoys.iter().filter_map(|d| d.samples.first()).any(|(q, p)| (t - 8.0..=t).contains(q) && o.at(*q).is_some_and(|a| len(metres(&a, p)) < 150.0));
    if dropped {
        return "flares or chaff";
    }
    if list.iter().filter(|a| **a > 120.0).count() * 2 > list.len() { "target turned away" } else { "" }
}

/// True speed, altitude, G, angle of attack, energy height. The player's G and angle are readings from
/// DCS, everyone else's are worked out from the path (and leave out the wind).
pub fn point(f: &Flight, id: u64, own: bool, t: f64) -> Option<[f64; 5]> {
    let k = f.tracks.get(&id)?;
    let (p, v) = (k.at(t)?, velocity(k, t)?);
    let speed = len(v);
    let read = |key, i| if own { reading(f, key, i, t) } else { None };
    let g = read("g", 1).or_else(|| {
        let b = velocity(k, t - 0.6)?;
        Some(len([(v[0] - b[0]) / 0.6, (v[1] - b[1]) / 0.6, (v[2] - b[2]) / 0.6 + G]) / G)
    }).unwrap_or(1.0);
    let ((sh, ch), (sp, cp), (sb, cb)) = (p.heading.sin_cos(), p.pitch.sin_cos(), p.bank.sin_cos());
    let nose = [cp * ch, cp * sh, sp];
    // Up through the canopy: wings level first, then rolled to the right.
    let up = [-sp * ch * cb - sh * sb, -sp * sh * cb + ch * sb, cp * cb];
    let dot = |a: [f64; 3]| a.iter().zip(v).map(|(a, b)| a * b).sum::<f64>();
    let aoa = read("aoa", 0).unwrap_or_else(|| if speed > 30.0 { (-dot(up)).atan2(dot(nose)).to_degrees() } else { 0.0 });
    Some([speed, p.alt, g, aoa, p.alt + speed * speed / (2.0 * G)])
}

/// Range, closure, aspect in degrees from b's nose, and how much higher b is.
pub fn between(f: &Flight, a: u64, b: u64, t: f64) -> Option<[Option<f64>; 4]> {
    let (a, b) = (f.tracks.get(&a)?, f.tracks.get(&b)?);
    let c = contact(a, t, b)?;
    Some([Some(c.range), c.closure, c.aspect.map(f64::to_degrees), Some(b.at(t)?.alt - a.at(t)?.alt)])
}

/// The graphs of two aircraft over a stretch of time.
#[derive(Clone, Debug, Default)]
pub struct Pair {
    pub ids: (u64, u64),
    pub from: f64,
    pub to: f64,
    pub lines: [Vec<Option<[f64; 5]>>; 2],
    pub range: Vec<Option<f64>>,
    pub marks: Vec<(f64, &'static str)>,
    /// Which of them the player flew: only there G and angle of attack are measured.
    pub own: [bool; 2],
    pub sides: [Side; 2],
    /// Range, closure, aspect and height difference at the shown moment.
    pub now: [Option<f64>; 4],
    /// Where they are (degrees) and how far apart.
    pub spots: Option<((f64, f64), (f64, f64), f64)>,
}

impl Pair {
    pub fn at(&mut self, f: &Flight, t: f64) {
        self.now = between(f, self.ids.0, self.ids.1, t).unwrap_or_default();
        let place = |id| { let p = f.tracks.get(&id)?.at(t)?; Some((p.lat, p.lon)) };
        self.spots = place(self.ids.0).zip(place(self.ids.1)).zip(self.now[0]).map(|((a, b), d)| (a, b, d));
    }
}

/// Without a second aircraft its number is 0. `end`: nothing is known after this. `own`: which of the two is the player.
pub fn pair(f: &Flight, s: &Story, ids: (u64, u64), own: [bool; 2], from: f64, to: f64, end: f64) -> Pair {
    const N: usize = 320;
    let times: Vec<f64> = (0..=N).map(|i| from + (to - from) * i as f64 / N as f64).collect();
    let line = |id: u64, own: bool| times.iter().map(|t| if *t > end { None } else { point(f, id, own, *t) }).collect();
    let side = |id| f.tracks.get(&id).map_or(Side::Neutral, |k| k.info.side);
    let mut out = Pair { ids, from, to, own, sides: [side(ids.0), side(ids.1)], lines: [line(ids.0, own[0]), line(ids.1, own[1])], range: vec![None; N + 1], ..Default::default() };
    let (Some(a), Some(b)) = (f.tracks.get(&ids.0), f.tracks.get(&ids.1)) else { return out };
    out.range = times.iter().map(|t| if *t > end { None } else { far(a, b, *t) }).collect();
    // A merge: they pass within a mile, after having been further apart.
    let d: Vec<(f64, f64)> = (0..=(to.min(end) - from).max(0.0) as usize).filter_map(|i| { let t = from + i as f64; Some((t, far(a, b, t)?)) }).collect();
    let mut open = d.first().is_some_and(|x| x.1 > 3000.0);
    for w in d.windows(3) {
        open |= w[1].1 > 3000.0;
        if open && w[1].1 < 1852.0 && w[1].1 <= w[0].1 && w[1].1 <= w[2].1 {
            out.marks.push((w[1].0, "Merge"));
            open = false;
        }
    }
    let names = [&a.info.unit, &b.info.unit];
    // Flying past somebody who is falling is not a merge.
    out.marks.retain(|m| !s.kills.iter().any(|k| names.contains(&&k.who) && (0.0..120.0).contains(&(m.0 - k.t))));
    out.marks.extend(s.kills.iter().filter(|k| k.t >= from && k.t <= to && (names.contains(&&k.by) || names.contains(&&k.who))).map(|k| (k.t, "Kill")));
    out
}

impl Study {
    /// Who the other one is when the user hasn't said: whom a missile was about, a kill first, else the nearest enemy.
    pub fn against(&self, f: &Flight, id: u64, t: f64) -> Option<u64> {
        let about = |m: &&Launch| m.from == Some(id) && m.to.is_some() || m.to == Some(id) && m.from.is_some();
        let shot = self.shots.iter().filter(about).min_by_key(|m| m.result != End::Kill);
        if let Some(m) = shot {
            return if m.from == Some(id) { m.to } else { m.from };
        }
        let me = f.tracks.get(&id)?;
        f.tracks.iter().filter(|(i, k)| **i != id && k.info.is_aircraft() && k.info.side != me.info.side).filter_map(|(i, k)| Some((far(me, k, t)?, *i))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::story;
    use crate::flight::{Info, Pose};

    #[test]
    fn missiles_of_the_sample() {
        let f = crate::sample::flight();
        let s = story(&f);
        let l = study(&f, &s);
        assert_eq!(l.shots.len(), 5);
        assert_eq!(l.shots.iter().filter(|m| m.result == End::Kill).count(), 2);
        assert!(l.shots.iter().all(|m| m.to.is_some() && m.from.is_some() && m.range.unwrap() > 1000.0 && m.end > m.t), "{:#?}", l.shots);
        assert!(l.shots.iter().filter(|m| m.result == End::Miss).all(|m| m.pass.unwrap() > 5.0));
        let me = own_at(&f, 10.0).unwrap().0;
        assert_eq!(l.people[0].id, me);
        let foe = l.against(&f, me, 10.0).unwrap();
        assert_eq!(f.tracks[&foe].info.side, Side::Red);
        let (a, b) = f.span();
        let p = pair(&f, &s, (me, foe), [true, false], a, b, b);
        let alone = pair(&f, &s, (me, 0), [true, false], a, b, b);
        assert!(alone.range.len() == alone.lines[0].len() && alone.lines[0][5].is_some() && alone.lines[1].iter().all(Option::is_none));
        assert!(p.marks.iter().any(|m| m.1 == "Kill") && p.lines[0].iter().flatten().all(|v| v.iter().all(|x| x.is_finite())), "{:?}", p.marks);
    }

    #[test]
    fn angle_of_attack_from_the_path() {
        // Level flight north at 200 m/s with the nose 10 degrees up, banked or not.
        let track = |bank: f64| Track { info: Info { kind: [1, 1, 1, 2], ..Default::default() }, samples: (0..40).map(|i| (i as f64 * 0.1, Pose { lat: 42.0 + i as f64 * 20.0 / 111_200.0, lon: 42.0, alt: 3000.0, heading: 0.0, pitch: 10f64.to_radians(), bank })).collect(), gone: None };
        let mut f = Flight::default();
        f.tracks.insert(1, track(0.0));
        f.tracks.insert(2, track(std::f64::consts::PI));
        let [v, alt, g, aoa, high] = point(&f, 1, false, 3.0).unwrap();
        assert!((v - 200.0).abs() < 1.0 && alt == 3000.0 && (g - 1.0).abs() < 0.02 && (aoa - 10.0).abs() < 0.1 && (high - 5039.0).abs() < 30.0);
        assert!((point(&f, 2, false, 3.0).unwrap()[3] + 10.0).abs() < 0.1);
    }

    #[test]
    fn says_why_a_missile_missed() {
        let jet = |lat: f64, north: f64, east: f64, side| Track { info: Info { kind: [1, 1, 1, 2], side, ..Default::default() }, samples: (0..=300).map(|i| { let t = i as f64 * 0.1; (t, Pose { lat: lat + north * t / 111_200.0, lon: 42.0 + east * t / 82_700.0, alt: 5000.0, ..Default::default() }) }).collect(), gone: None };
        let of = |target: Track, speed: f64, name: &str| {
            let mut f = Flight::default();
            f.tracks.insert(1, jet(42.0, 200.0, 0.0, Side::Blue));
            f.tracks.insert(2, target);
            let mut m = jet(42.0, speed, 0.0, Side::Blue);
            (m.info.kind, m.info.name) = ([4, 4, 7, 106], name.into());
            f.tracks.insert(3, m);
            let s = story(&f);
            study(&f, &s).shots[0].clone()
        };
        let a = of(jet(42.1, 0.0, 250.0, Side::Red), 900.0, "AIM_120C");
        assert_eq!((a.why, a.result, a.to), ("target notched", End::Miss, Some(2)));
        assert!((a.end - 12.0).abs() < 2.0 && (a.range.unwrap() - 11_120.0).abs() < 50.0, "{a:?}");
        let b = of(jet(42.02, 200.0, 12.0, Side::Red), 400.0, "AIM_9");
        assert_eq!(b.why, "target turned away");
        let c = of(jet(42.02, -260.0, 40.0, Side::Red), 240.0, "AIM_9");
        assert_eq!(c.why, "ran out of speed");
    }
}
