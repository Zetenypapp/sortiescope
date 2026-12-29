//! Cinema: which moments make a film, how the camera stands for each, and how time slows down.
use crate::facts::Story;
use crate::fight::{pair, Study};
use crate::flight::Flight;
use crate::world::{picture, Cam, Eye, Picture, Show};

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub name: String,
    pub cam: Cam,
    pub who: u64,
    /// The other one, for the lock camera.
    pub to: Option<u64>,
    pub from: f64,
    pub until: f64,
    /// The moment it is about: slowest there.
    pub peak: f64,
    pub slow: f64,
    /// Focal length in millimetres, f-number, shutter in degrees, shake in percent, distance.
    pub mm: f64,
    pub stop: f64,
    pub blur: f64,
    pub shake: f64,
    pub dist: f64,
}

/// A film longer than this many shots is nobody's film.
const MOST: usize = 24;

pub fn direct(f: &Flight, s: &Story, y: &Study, kills: bool, merges: bool, launches: bool) -> Vec<Shot> {
    let (begin, end) = f.span();
    let new = |name: String, cam, who, peak: f64, before: f64, after: f64, slow, mm| Shot { name, cam, who, to: None, from: (peak - before).max(begin), until: (peak + after).min(end), peak, slow, mm, stop: 2.8, blur: 180.0, shake: 25.0, dist: 1.0 };
    let mine = |id: Option<u64>| id.is_some_and(|i| y.own.contains(&i));
    // On a busy server a hundred others shoot too: then it is a film about the player.
    let busy = y.shots.len() + y.booms.len() > 14 && y.shots.iter().any(|m| mine(m.from));
    let mut out = Vec::new();
    if launches {
        let mut last = f64::MIN;
        for m in y.shots.iter().filter(|m| m.from.is_some() && (!busy || mine(m.from))) {
            // A salvo is one shot.
            if m.t - last > 3.0 || !busy {
                out.push(new(format!("{} launch", m.name), Cam::Chase, m.from.unwrap(), m.t, 2.0, 3.0, 0.5, 50.0));
            }
            last = m.t;
        }
    }
    if kills {
        for (t, id) in &y.booms {
            let by = y.shots.iter().find(|m| m.to == Some(*id) && (m.end - t).abs() < 1.0).and_then(|m| m.from);
            let air = f.tracks.get(id).is_some_and(|k| k.info.is_aircraft());
            if air && (!busy || mine(by) || mine(Some(*id))) {
                let name = y.people.iter().find(|p| p.id == *id).map_or("", |p| p.name.as_str());
                out.push(Shot { dist: 1.8, ..new(format!("Kill, {name}"), Cam::Chase, *id, *t, 5.0, 4.0, 0.25, 85.0) });
            }
        }
    }
    if merges {
        for own in &y.own {
            for p in y.people.iter().filter(|p| y.shots.iter().any(|m| m.from == Some(*own) && m.to == Some(p.id) || m.to == Some(*own) && m.from == Some(p.id))) {
                for (t, _) in pair(f, s, (*own, p.id), [true, false], begin, end, end).marks.iter().filter(|m| m.1 == "Merge") {
                    out.push(Shot { to: Some(p.id), ..new("Merge".into(), Cam::Lock, *own, *t, 5.0, 3.0, 0.4, 35.0) });
                }
            }
        }
    }
    out.retain(|s| s.until - s.from > 1.0);
    out.sort_by(|a, b| a.peak.total_cmp(&b.peak));
    out.truncate(MOST);
    // The same view twice in a row is dull.
    let mut side = true;
    for s in out.iter_mut().filter(|s| s.name.ends_with("launch")) {
        if side {
            s.cam = Cam::Flyby;
        }
        side = !side;
    }
    out
}

const STEP: f64 = 0.02;
impl Shot {
    /// How fast time runs, 1 is real time.
    pub fn rate(&self, t: f64) -> f64 {
        let x = (((t - self.peak).abs() - 0.5) / 1.2).clamp(0.0, 1.0);
        self.slow + (1.0 - self.slow) * x * x * (3.0 - 2.0 * x)
    }
    /// Seconds in the film, up to a moment of the flight.
    pub fn film(&self, t: f64) -> f64 {
        let n = ((t.min(self.until) - self.from) / STEP).max(0.0);
        (0..n as usize).map(|i| STEP / self.rate(self.from + (i as f64 + 0.5) * STEP)).sum::<f64>() + n.fract() * STEP / self.rate(t)
    }
    pub fn long(&self) -> f64 {
        self.film(self.until)
    }
    /// One picture, made of `n` that differ a little: in time for motion blur, across the lens for
    /// what is out of focus. `frame`: seconds one picture of the film lasts.
    pub fn pictures(&self, f: &Flight, y: &Study, t: f64, frame: f64, n: usize) -> Vec<Picture> {
        let show = Show { trails: true, labels: false, metric: false };
        // A real lens would blur nothing at these distances. This one is as large as in a macro shot.
        let wide = self.mm / 1000.0 / self.stop / 2.0 * 60.0;
        let open = self.blur / 360.0 * frame * self.rate(t);
        (0..n.max(1)).filter_map(|i| {
            let part = (i as f64 + 0.5) / n as f64;
            let turn = i as f64 * 2.399_963; // the golden angle spreads them evenly
            // Not in the same order as the time, or it would look like a swing.
            let r = (((i * 7 + 3) % n) as f64 + 0.5) / n as f64;
            let lens = if n < 2 { (0.0, 0.0) } else { (turn.cos() * r.sqrt() * wide, turn.sin() * r.sqrt() * wide) };
            let q = if n < 2 { t } else { t + (part - 0.5) * open };
            picture(f, y, q, &Eye { cam: self.cam, who: Some(self.who), half: 12.0 / self.mm, dist: self.dist, shake: self.shake, lens, to: self.to, pass: Some(self.peak), film: true, ..Eye::default() }, &show)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{facts::story, fight::study};

    #[test]
    fn makes_a_film_of_the_sample() {
        let f = crate::sample::flight();
        let s = story(&f);
        let y = study(&f, &s);
        let all = direct(&f, &s, &y, true, true, true);
        let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["AIM-120C launch", "R-27ER launch", "AIM-120C launch", "R-77 launch", "Kill, Bandit 2", "AIM-9X launch", "Kill, Bandit 1"]);
        assert!(direct(&f, &s, &y, true, false, false).len() == 2 && direct(&f, &s, &y, false, false, false).is_empty());
        for s in &all {
            assert!(s.rate(s.peak) == s.slow && (s.rate(s.from) - 1.0).abs() < 1e-9);
            assert!(s.long() > s.until - s.from && (s.film(s.from)).abs() < 1e-9);
            let p = s.pictures(&f, &y, s.peak, 1.0 / 30.0, 8);
            assert!(p.len() == 8 && p.iter().all(|p| p.labels.is_empty() && p.front.iter().chain(&p.glow).all(|v| v.is_finite())), "{}", s.name);
        }
    }

    #[test]
    fn half_speed_takes_twice_as_long() {
        let s = Shot { name: String::new(), cam: Cam::Chase, who: 1, to: None, from: 0.0, until: 1.0, peak: 0.5, slow: 0.5, mm: 50.0, stop: 2.8, blur: 0.0, shake: 0.0, dist: 1.0 };
        assert!((s.long() - 2.0).abs() < 0.05, "{}", s.long());
    }
}
