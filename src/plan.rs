//! The safest way to a point on the map: around air defences and fighters, without flying further than needed.
use crate::danger::{Foe, Site};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const LAT: f64 = 111_200.0;
type P = [f64; 2];

#[derive(Clone, Debug)]
struct Danger {
    at: P,
    reach: f64,
    /// Fighters move and may never shoot, so they count less than something that stands there.
    fighter: bool,
    name: String,
}

/// Everything that can shoot, in metres north and east of the player.
#[derive(Clone, Debug, Default)]
pub struct Dangers {
    zero: (f64, f64),
    list: Vec<Danger>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Turning points, beginning at the player and ending at the goal.
    pub way: Vec<(f64, f64)>,
    /// Metres, and how many of them inside the range of an air defence.
    pub far: f64,
    pub inside: f64,
    pub straight: f64,
    pub straight_inside: f64,
    /// Whose range it still goes through.
    pub through: Vec<String>,
}

/// How near an enemy fighter is worth a detour. Not a weapon range: a guess that keeps some room.
const ROOM: f64 = 28_000.0;

impl Plan {
    /// Degrees from true north and metres of every leg.
    pub fn legs(&self) -> Vec<(f64, f64)> {
        self.way.windows(2).map(|w| {
            let (n, e) = ((w[1].0 - w[0].0) * LAT, (w[1].1 - w[0].1) * 111_320.0 * w[0].0.to_radians().cos());
            (e.atan2(n).to_degrees().rem_euclid(360.0), n.hypot(e))
        }).collect()
    }
}

impl Dangers {
    pub fn new(zero: (f64, f64), sites: &[Site], foes: &[Foe]) -> Self {
        let mut out = Self { zero, list: vec![] };
        out.list = sites.iter().map(|s| Danger { at: out.flat((s.lat, s.lon)), reach: s.reach, fighter: false, name: s.name.into() })
            .chain(foes.iter().filter(|f| f.hunter).map(|f| Danger { at: out.flat((f.lat, f.lon)), reach: ROOM, fighter: true, name: f.plane.clone() })).collect();
        out
    }
    fn flat(&self, (lat, lon): (f64, f64)) -> P {
        [(lat - self.zero.0) * LAT, (lon - self.zero.1) * 111_320.0 * self.zero.0.to_radians().cos()]
    }
    fn globe(&self, p: P) -> (f64, f64) {
        (self.zero.0 + p[0] / LAT, self.zero.1 + p[1] / (111_320.0 * self.zero.0.to_radians().cos()))
    }
    /// 0 is safe. One air defence gives 0.35 at the edge of its range and 1 on top of it; more than one add up.
    fn at(&self, p: P) -> f64 {
        self.list.iter().map(|d| {
            let x = (p[0] - d.at[0]).hypot(p[1] - d.at[1]) / d.reach;
            let v = if x >= 1.08 { 0.0 } else if x >= 1.0 { 0.1 } else { 0.35 + 0.65 * (1.0 - x) };
            if d.fighter { v * 0.4 } else { v }
        }).sum()
    }
    pub fn risk(&self, lat: f64, lon: f64) -> f64 {
        self.at(self.flat((lat, lon)))
    }
    fn walk(a: P, b: P) -> impl Iterator<Item = P> {
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 400.0).ceil().clamp(1.0, 2000.0) as usize;
        (0..n).map(move |i| { let k = (i as f64 + 0.5) / n as f64; [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k] })
    }
    fn cost(&self, a: P, b: P, care: f64) -> f64 {
        let (mut sum, mut n) = (0.0, 0);
        Self::walk(a, b).for_each(|p| (sum, n) = (sum + 1.0 + care * self.at(p), n + 1));
        (b[0] - a[0]).hypot(b[1] - a[1]) * sum / n as f64
    }
    /// Metres of this way inside the range of an air defence, and whose.
    fn inside(&self, way: &[P]) -> (f64, Vec<String>) {
        let (mut sum, mut who) = (0.0, Vec::new());
        for w in way.windows(2) {
            let step = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / Self::walk(w[0], w[1]).count() as f64;
            for p in Self::walk(w[0], w[1]) {
                let mut hit = false;
                for d in self.list.iter().filter(|d| !d.fighter && (p[0] - d.at[0]).hypot(p[1] - d.at[1]) < d.reach) {
                    hit = true;
                    if !who.contains(&d.name) {
                        who.push(d.name.clone());
                    }
                }
                sum += if hit { step } else { 0.0 };
            }
        }
        (sum, who)
    }

    /// `care`: how many extra metres a metre of full risk is worth.
    pub fn plan(&self, goal: (f64, f64), care: f64) -> Plan {
        const N: usize = 150;
        let (a, b) = ([0.0, 0.0], self.flat(goal));
        let straight = b[0].hypot(b[1]);
        let total = |w: &[P]| w.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>();
        let done = |way: Vec<P>| {
            let ((inside, through), (straight_inside, _)) = (self.inside(&way), self.inside(&[a, b]));
            Plan { far: total(&way), inside, straight, straight_inside, through, way: way.into_iter().map(|p| self.globe(p)).collect() }
        };
        if straight < 200.0 || self.cost(a, b, care) < straight * 1.001 {
            return done(vec![a, b]);
        }
        // A square with room for a detour; both ends lie exactly on a crossing of nothing, so they join at the nearest one.
        let half = straight * 0.5 + (straight * 0.6).clamp(60e3, 200e3);
        let (mid, cell) = ([b[0] / 2.0, b[1] / 2.0], half * 2.0 / (N - 1) as f64);
        let place = |i: usize| -> P { [mid[0] - half + (i / N) as f64 * cell, mid[1] - half + (i % N) as f64 * cell] };
        let near = |p: P| { let k = |i: usize| (((p[i] - mid[i] + half) / cell).round() as usize).min(N - 1); k(0) * N + k(1) };
        let risk: Vec<f64> = (0..N * N).map(|i| self.at(place(i))).collect();
        let (start, end) = (near(a), near(b));
        let (mut best, mut from) = (vec![f64::MAX; N * N], vec![usize::MAX; N * N]);
        let mut open = BinaryHeap::from([(Reverse(0u64), start)]);
        best[start] = 0.0;
        while let Some((Reverse(f), i)) = open.pop() {
            if i == end {
                break;
            }
            let left = |i: usize| { let (p, q) = (place(i), place(end)); (p[0] - q[0]).hypot(p[1] - q[1]) };
            if f as f64 > best[i] + left(i) + 2.0 {
                continue;
            }
            let (r, c) = ((i / N) as i32, (i % N) as i32);
            for (dr, dc) in [(0, 1), (1, 0), (0, -1), (-1, 0), (1, 1), (1, -1), (-1, 1), (-1, -1), (1, 2), (2, 1), (-1, 2), (2, -1), (1, -2), (-2, 1), (-1, -2), (-2, -1)] {
                let (y, x) = (r + dr, c + dc);
                if y < 0 || x < 0 || y >= N as i32 || x >= N as i32 {
                    continue;
                }
                let j = y as usize * N + x as usize;
                let g = best[i] + f64::hypot(dr as f64, dc as f64) * cell * (1.0 + care * (risk[i] + risk[j]) / 2.0);
                if g < best[j] {
                    (best[j], from[j]) = (g, i);
                    open.push((Reverse((g + left(j)) as u64), j));
                }
            }
        }
        let mut way = vec![b];
        let mut i = end;
        while from[i] != usize::MAX {
            i = from[i];
            way.push(place(i));
        }
        way.pop();
        way.push(a);
        way.reverse();
        // Fewer turns: leave out points as long as the direct leg is about as good.
        loop {
            let n = way.len();
            let legs: Vec<f64> = way.windows(2).map(|w| self.cost(w[0], w[1], care)).collect();
            let (mut out, mut i) = (vec![way[0]], 0);
            while i + 1 < n {
                let (mut to, mut sum, mut misses) = (i + 1, legs[i], 0);
                for j in i + 2..n {
                    sum += legs[j - 1];
                    if self.cost(way[i], way[j], care) <= sum * 1.01 {
                        (to, misses) = (j, 0);
                    } else {
                        misses += 1;
                        if misses > 10 {
                            break;
                        }
                    }
                }
                out.push(way[to]);
                i = to;
            }
            way = out;
            if way.len() == n {
                break;
            }
        }
        done(way)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(north: f64, east: f64, reach: f64) -> Site {
        Site { name: "SA-6", n: 1, lat: 42.0 + north / LAT, lon: 41.0 + east / (111_320.0 * 42f64.to_radians().cos()), reach, far: 0.0, az: 0.0 }
    }
    const HERE: (f64, f64) = (42.0, 41.0);

    #[test]
    fn flies_around_and_not_further_than_needed() {
        let goal = site(100e3, 0.0, 1.0);
        let goal = (goal.lat, goal.lon);
        let free = Dangers::new(HERE, &[], &[]).plan(goal, 60.0);
        assert!(free.way.len() == 2 && (free.far - 100e3).abs() < 1.0 && free.inside == 0.0);
        let d = Dangers::new(HERE, &[site(50e3, 3e3, 24e3)], &[]);
        let p = d.plan(goal, 60.0);
        // Tight around a ring of 24 km would be 112 km.
        assert!(p.inside == 0.0 && p.through.is_empty() && p.straight_inside > 45e3 && (108e3..122e3).contains(&p.far), "{p:?}");
        assert!(p.way.len() < 9 && p.way[0] == HERE && (p.way[p.way.len() - 1].0 - goal.0).abs() < 1e-9, "{p:?}");
        let legs = p.legs();
        assert!(legs[0].0 > 270.0 && (legs.iter().map(|l| l.1).sum::<f64>() - p.far).abs() < 500.0, "{legs:?}");
        // To the shorter side: the ring stands a little to the east, so west.
        assert!(p.way[1..p.way.len() - 1].iter().all(|w| w.1 < 41.0), "{p:?}");
    }

    #[test]
    fn a_goal_inside_a_range_is_still_reached() {
        let s = site(60e3, 0.0, 24e3);
        let goal = (s.lat, s.lon);
        let p = Dangers::new(HERE, &[s], &[]).plan(goal, 60.0);
        assert!((23e3..27e3).contains(&p.inside) && p.through == ["SA-6"] && p.far < 65e3, "{p:?}");
    }
}
