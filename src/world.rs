//! One moment of a flight in three dimensions: where the camera is, what stands where, trails and
//! labels. No drawing here. Metres; x is east, y up, z south. Everything is measured from the camera,
//! so the small numbers of a graphics card stay exact anywhere on the map.
use crate::facts::velocity;
use crate::fight::{End, Study};
use crate::flight::{Flight, Pose, Side, Track};
use crate::library::plain;
use crate::now::own_at;

type V = [f64; 3];
fn add(a: V, b: V, k: f64) -> V {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn sub(a: V, b: V) -> V {
    add(a, b, -1.0)
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V) -> V {
    let l = dot(a, a).sqrt();
    if l < 1e-9 { [0.0, 0.0, -1.0] } else { a.map(|v| v / l) }
}
fn small(a: V) -> [f32; 3] {
    a.map(|v| v as f32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cam {
    Chase,
    Cockpit,
    Free,
    Flyby,
    Lock,
}

#[derive(Clone, Debug)]
pub struct Eye {
    pub cam: Cam,
    /// Object it follows. None: the player.
    pub who: Option<u64>,
    /// Radians the user turned it by.
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    /// Half the picture's height at one metre: 12 mm of film over the focal length.
    pub half: f64,
    pub dist: f64,
    /// Percent.
    pub shake: f64,
    /// Metres right and up from the middle of the lens.
    pub lens: (f64, f64),
    /// Whom the lock camera looks at. None: the nearest enemy.
    pub to: Option<u64>,
    /// When the fly-by camera is passed. None: every 7 seconds a new place.
    pub pass: Option<f64>,
    /// Real sizes and no trails behind aircraft.
    pub film: bool,
}
/// How a camera stands before the user turns it.
const YAW: f64 = -0.55;
const PITCH: f64 = 0.22;
impl Default for Eye {
    fn default() -> Self {
        Self { cam: Cam::Chase, who: None, yaw: YAW, pitch: PITCH, zoom: 1.0, half: 0.375, dist: 1.0, shake: 0.0, lens: (0.0, 0.0), to: None, pass: None, film: false }
    }
}

#[derive(Clone, Debug)]
pub struct Label {
    pub at: [f32; 3],
    pub name: String,
    pub sub: String,
    pub side: Side,
    pub plane: bool,
}

/// Something in the air right now, for the list.
#[derive(Clone, Debug)]
pub struct Thing {
    pub id: u64,
    pub name: String,
    pub sub: String,
    pub side: Side,
    pub plane: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub front: [f32; 3],
    /// Half the picture's height at one metre.
    pub half: f32,
    /// Where on the ground pattern the camera is, and how high above the ground.
    pub ground: [f32; 3],
    /// Shape number, then right, up, back and place.
    pub bodies: Vec<(usize, [f32; 12])>,
    /// Trails, smoke and fire: triangles of place, no direction, colour, 10 numbers a corner.
    pub glow: Vec<f32>,
    pub labels: Vec<Label>,
    pub things: Vec<Thing>,
    pub who: Option<u64>,
}

impl Picture {
    /// Where a point is in the picture, 0 to 1 from the top left.
    pub fn spot(&self, p: [f32; 3], aspect: f32) -> Option<(f32, f32)> {
        let d = |a: [f32; 3]| a[0] * p[0] + a[1] * p[1] + a[2] * p[2];
        let z = d(self.front);
        (z > 2.0).then(|| (0.5 + d(self.right) / z / self.half / aspect * 0.5, 0.5 - d(self.up) / z / self.half * 0.5)).filter(|s| (0.0..1.0).contains(&s.0) && (0.0..1.0).contains(&s.1))
    }
}

/// Lengths after which the ground pattern repeats.
pub const REPEAT: f64 = 102_400.0;

fn axes(p: &Pose) -> (V, V, V) {
    let ((sh, ch), (sp, cp), (sb, cb)) = (p.heading.sin_cos(), p.pitch.sin_cos(), p.bank.sin_cos());
    let front = [sh * cp, sp, -ch * cp];
    let flat = [ch, 0.0, sh];
    let up = cross(flat, front);
    (add(flat.map(|v| v * cb), up, -sb), add(up.map(|v| v * cb), flat, sb), front)
}

/// Which of our own shapes comes closest.
fn shape(k: &Track) -> usize {
    let n = k.info.name.to_uppercase().replace('_', "-");
    let any = |l: &[&str]| l.iter().any(|w| n.contains(w));
    match k.info.kind {
        [1, 2, ..] => HELICOPTER,
        [1, ..] if any(&["E-3", "E-2", "KC-", "KC1", "C-130", "C-17", "C-5", "IL-", "AN-26", "AN-30", "A-50", "TU-", "B-52", "B-1", "YAK-40", "S-3", "KJ-"]) => HEAVY,
        [1, ..] if any(&["A-18", "F-18"]) => 0,
        [1, ..] if any(&["SU-27", "SU-30", "SU-33", "SU-34", "SU-35", "J-11", "J-15", "F-15", "F-14", "F-22"]) => 2,
        [1, ..] if any(&["MIG-29", "MIG-31", "MIG-25", "F-4", "TORNADO", "A-10", "SU-25", "SU-24"]) => 3,
        [1, ..] => 1,
        [4, ..] => MISSILE,
        [3, ..] => SHIP,
        _ => VEHICLE,
    }
}
const HEAVY: usize = 4;
const HELICOPTER: usize = 5;
const MISSILE: usize = 6;
const VEHICLE: usize = 7;
const SHIP: usize = 8;

fn tint(s: Side) -> [f32; 3] {
    match s { Side::Blue => [0.36, 0.69, 1.0], Side::Red => [1.0, 0.36, 0.44], Side::Neutral => [0.75, 0.78, 0.82] }
}

/// Smooth chance from 0 to 1, the same every time.
fn wobble(t: f64, seed: u64) -> f64 {
    let at = |i: i64| { let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed.wrapping_mul(0xD1B5_4A32_D192_ED03); x ^= x >> 31; x = x.wrapping_mul(0x94D0_49BB_1331_11EB); (x >> 40) as f64 / (1u64 << 24) as f64 };
    let (i, f) = (t.floor(), t - t.floor());
    let u = f * f * (3.0 - 2.0 * f);
    at(i as i64) * (1.0 - u) + at(i as i64 + 1) * u
}

/// Fixed place the metres are counted from.
struct Home(f64, f64, f64);
impl Home {
    fn of(f: &Flight) -> Self {
        let p = f.tracks.values().find(|k| k.info.is_aircraft()).or_else(|| f.tracks.values().next()).and_then(|k| k.samples.first()).map_or((0.0, 0.0), |s| (s.1.lat, s.1.lon));
        Self(p.0, p.1, 111_320.0 * p.0.to_radians().cos())
    }
    fn at(&self, p: &Pose) -> V {
        [((p.lon - self.1 + 180.0).rem_euclid(360.0) - 180.0) * self.2, p.alt, (self.0 - p.lat) * 111_200.0]
    }
}

/// Where it is, or was last.
fn pose(k: &Track, t: f64) -> Option<Pose> {
    k.at(t).or_else(|| k.samples.last().filter(|s| s.0 <= t).map(|s| s.1))
}

/// How high the ground is where the player flies, from the height above ground DCS gives.
fn ground(f: &Flight, t: f64) -> f64 {
    let list: Vec<f64> = (-3..=3).filter_map(|i| {
        let t = t + i as f64;
        let (_, me) = own_at(f, t)?;
        Some(me.at(t)?.alt - crate::facts::reading(f, "agl", 0, t)?)
    }).collect();
    if list.is_empty() { 0.0 } else { list.iter().sum::<f64>() / list.len() as f64 }
}

pub struct Show {
    pub trails: bool,
    pub labels: bool,
    pub metric: bool,
}

pub fn picture(f: &Flight, y: &Study, t: f64, e: &Eye, show: &Show) -> Option<Picture> {
    let home = Home::of(f);
    let own = own_at(f, t).map(|o| o.0);
    let here = |id: &u64| f.tracks.get(id).and_then(|k| pose(k, t)).is_some();
    let who = e.who.filter(here).or(own).or_else(|| y.own.iter().copied().find(here)).or_else(|| y.people.iter().map(|p| p.id).find(here))?;
    let me = &f.tracks[&who];
    let p = pose(me, t)?;
    let at = home.at(&p);
    let k = e.zoom * e.dist * match shape(me) { MISSILE => 0.35, HEAVY => 2.4, SHIP => 6.0, _ => 1.0 };
    let half = e.half;

    let mut cam = e.cam;
    let foe = if cam == Cam::Lock { e.to.filter(here).or_else(|| y.shots.iter().find(|m| m.id == who).and_then(|m| m.to).filter(here)).or_else(|| {
        f.tracks.iter().filter(|(i, o)| **i != who && o.info.is_aircraft() && o.info.side != me.info.side).filter_map(|(i, o)| { let d = sub(home.at(&o.at(t)?), at); Some((dot(d, d), *i)) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }) } else { None };
    if cam == Cam::Lock && foe.is_none() {
        cam = Cam::Chase;
    }
    let sky = [0.0, 1.0, 0.0];
    let around = |yaw: f64, pitch: f64, d: f64| [yaw.sin() * pitch.cos() * d, pitch.sin() * d, -yaw.cos() * pitch.cos() * d];
    let (right, up, front) = axes(&p);
    let (mut eye, to, top) = match cam {
        Cam::Cockpit => {
            let nose = add(add(at, front, 4.0), up, 1.2);
            // Looking around: right and left, up and down, from straight ahead.
            let (sy, cy) = (e.yaw - YAW).sin_cos();
            let (sp, cp) = (e.pitch - PITCH).sin_cos();
            (nose, add(add(add(nose, front, cy * cp), right, -sy * cp), up, -sp), up)
        }
        Cam::Free => (add(at, around(e.yaw + 0.3, e.pitch + 0.15, 600.0 * k), 1.0), at, sky),
        Cam::Flyby => {
            let c = pose(me, e.pass.unwrap_or((t / 7.0).floor() * 7.0 + 3.5).min(me.gone.unwrap_or(f64::MAX))).unwrap_or(p);
            let (r, u, fr) = axes(&Pose { bank: 0.0, ..c });
            (add(add(add(home.at(&c), r, 38.0 * k), u, -12.0 * k), fr, 50.0), at, sky)
        }
        Cam::Lock => {
            let d = norm(sub(home.at(&pose(&f.tracks[&foe?], t)?), at));
            let r = norm(cross(d, sky));
            (add(add(add(at, d, -42.0 * k), sky, 6.5 * k), r, 11.0 * k), add(at, d, 600.0), sky)
        }
        Cam::Chase => {
            // A moment behind, so a turn can be seen.
            let late = me.at(t - 0.35).unwrap_or(p).heading;
            (add(at, around(late + std::f64::consts::PI + e.yaw, e.pitch, 52.0 * k * 0.375 / half.min(0.375)), 1.0), add(at, sky, 2.0 * k.min(1.0)), sky)
        }
    };
    let floor = ground(f, t).min(at[1]);
    if cam != Cam::Cockpit {
        eye[1] = eye[1].max(floor + 2.0);
    }
    let mut look = norm(sub(to, eye));
    let mut side = norm(cross(look, top));
    let mut above = cross(side, look);
    if e.shake > 0.0 && cam != Cam::Cockpit {
        // As a hand on a long lens: slow, and never quite still.
        let a = e.shake * 0.000_35 * half / 0.375 * 2.0;
        look = norm(add(add(look, side, (wobble(t * 1.6, 1) - 0.5) * a * 4.0), above, (wobble(t * 1.6, 7) - 0.5) * a * 4.0));
        let roll = (wobble(t, 21) - 0.5) * e.shake * 0.001_2;
        side = norm(add(cross(look, top), above, roll));
        above = cross(side, look);
    }
    if e.lens != (0.0, 0.0) && cam != Cam::Cockpit {
        // Everything as far away as the aircraft stays sharp.
        let sharp = add(eye, look, dot(sub(at, eye), look).max(5.0));
        eye = add(add(eye, side, e.lens.0), above, e.lens.1);
        look = norm(sub(sharp, eye));
        side = norm(cross(look, above));
        above = cross(side, look);
    }
    let mut out = Picture { right: small(side), up: small(above), front: small(look), half: half as f32, ground: [eye[0].rem_euclid(REPEAT) as f32, (eye[1] - floor).max(1.0) as f32, eye[2].rem_euclid(REPEAT) as f32], who: Some(who), ..Default::default() };

    let mut glow = Glow { eye, side, up: above, half, out: vec![] };
    for (id, o) in &f.tracks {
        let i = &o.info;
        let missile = i.kind[..2] == [4, 4];
        let Some(q) = o.at(t) else {
            // Smoke hangs in the air after the missile is gone.
            if let (true, true, Some(g)) = (show.trails, missile, o.gone.filter(|g| (0.0..26.0).contains(&(t - g)))) {
                glow.strip(o, &home, t, g, 26.0, 1.1, [0.95, 0.96, 0.98], 0.6);
            }
            continue;
        };
        let s = home.at(&q);
        let rel = sub(s, eye);
        let far = dot(rel, rel).sqrt();
        if far > 250e3 || !i.is_aircraft() && far > 60e3 {
            continue;
        }
        if i.is_decoy() {
            glow.puff(s, (far * half * 0.004).max(0.8), [1.0, 0.85, 0.6], 0.9);
            continue;
        }
        let n = shape(o);
        if i.is_weapon() && !missile && i.kind[1] != 5 {
            glow.puff(s, (far * half * 0.003).max(0.3), [1.0, 0.8, 0.5], 0.9);
            continue;
        }
        // Far away they are drawn bigger, or nobody would find them.
        let big = if e.film { 1.0 } else { match n { MISSILE => (far * half / 130.0).max(1.0), VEHICLE => (far * half / 500.0).clamp(1.0, 8.0), SHIP => 1.0, HEAVY => (far * half / 800.0).max(1.0), _ => (far * half / 420.0).max(1.0) } };
        let (r, u, fr) = axes(&q);
        if !(cam == Cam::Cockpit && *id == who) {
            let (a, b, c, d) = (r.map(|v| v * big), u.map(|v| v * big), fr.map(|v| -v * big), rel);
            out.bodies.push((n, [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2], d[0], d[1], d[2]].map(|v| v as f32)));
        }
        if i.is_aircraft() {
            if show.trails && !e.film && far < 90e3 {
                glow.strip(o, &home, t, if cam == Cam::Cockpit && *id == who { t - 0.3 } else { t - 0.06 }, 34.0, 1.6, tint(i.side), 0.85);
            }
            // DCS doesn't tell who uses the afterburner: fast jets get a flame.
            if n < HEAVY && far < 20e3 && *id != who || n < HEAVY && *id == who && cam != Cam::Cockpit {
                if velocity(o, t).is_some_and(|v| crate::facts::len(v) > 290.0) {
                    let j = &JETS[n];
                    for e in if j.twin { &[-1.0, 1.0][..] } else { &[0.0] } {
                        glow.puff(add(add(s, fr, -9.5 * big), r, e * j.engine * big), 1.1 * big, [1.0, 0.8, 0.62], 0.9);
                    }
                }
            }
        } else if missile {
            if show.trails {
                glow.strip(o, &home, t, t, 26.0, 1.1, [0.95, 0.96, 0.98], 0.75);
            }
            if o.samples.first().is_some_and(|s| t - s.0 < 6.0) {
                glow.puff(add(s, fr, -2.0 * big), 1.2 * big, [1.0, 0.92, 0.8], 1.0);
            }
        }
        if show.labels && (*id != who || cam == Cam::Free) && (i.is_aircraft() || missile) {
            let d = sub(s, at);
            let miles = dot(d, d).sqrt();
            let height = if show.metric { format!("{:.1} km up", s[1] / 1000.0) } else { format!("{:.0}k ft", s[1] * 3.28084 / 1000.0) };
            let sub = if *id == who { height } else if show.metric { format!("{:.1} km", miles / 1000.0) } else { format!("{:.1} nm", miles / 1852.0) };
            let name = if missile { crate::facts::missile(&i.name) } else if i.unit.is_empty() { plain(&i.name) } else { i.unit.clone() };
            out.labels.push(Label { at: small(rel), name, sub: if i.is_aircraft() { format!("{}  {sub}", plain(&i.name)) } else { String::new() }, side: i.side, plane: i.is_aircraft() });
        }
    }
    for (when, id) in &y.booms {
        let a = (t - when) / 2.4;
        if (0.0..1.0).contains(&a) {
            if let Some(q) = f.tracks.get(id).and_then(|k| pose(k, *when)) {
                let s = home.at(&q);
                let d = sub(s, eye);
                let z = (dot(d, d).sqrt() * half / 1500.0).max(1.0);
                glow.puff(s, (20.0 + 70.0 * a.sqrt()) * z, [1.0, 0.86, 0.66], 0.95 * (1.0 - a));
                glow.puff(s, 30.0 * z * (1.0 - a), [1.0, 1.0, 0.95], 1.0 - a);
            }
        }
    }
    out.glow = glow.out;
    out.labels.sort_by(|a, b| { let d = |l: &Label| l.at.iter().map(|v| v * v).sum::<f32>(); d(b).total_cmp(&d(a)) });
    let up = |id: u64| f.tracks.get(&id).is_some_and(|k| k.at(t).is_some());
    out.things = y.people.iter().filter(|p| up(p.id)).map(|p| Thing { id: p.id, name: p.name.clone(), sub: p.plane.clone(), side: p.side, plane: true })
        .chain(y.shots.iter().filter(|m| up(m.id) && (t < m.end + 1.0 || m.result == End::Flying)).map(|m| Thing { id: m.id, name: m.name.clone(), sub: if m.by.is_empty() { String::new() } else { format!("From {}", m.by) }, side: m.side, plane: false })).collect();
    Some(out)
}

/// Collects what shines or smokes. Always faces the camera.
struct Glow {
    eye: V,
    side: V,
    up: V,
    half: f64,
    out: Vec<f32>,
}
impl Glow {
    fn point(&mut self, p: V, c: [f32; 3], a: f64) {
        let p = small(sub(p, self.eye));
        // Never quite 1: that is how the shader tells them from solid things.
        self.out.extend([p[0], p[1], p[2], 0.0, 0.0, 0.0, c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 0.99) as f32]);
    }
    fn puff(&mut self, p: V, size: f64, c: [f32; 3], a: f64) {
        const N: usize = 18;
        let edge = |g: &Self, i: usize| { let (s, k) = (i as f64 / N as f64 * std::f64::consts::TAU).sin_cos(); add(add(p, g.side, k * size), g.up, s * size) };
        for i in 0..N {
            let (a1, a2) = (edge(self, i), edge(self, i + 1));
            self.point(p, c, a);
            self.point(a1, c, 0.0);
            self.point(a2, c, 0.0);
        }
    }
    /// A ribbon along the path up to `end`, fading out over `long` seconds.
    #[allow(clippy::too_many_arguments)]
    fn strip(&mut self, o: &Track, home: &Home, t: f64, end: f64, long: f64, wide: f64, c: [f32; 3], strong: f64) {
        let Some(first) = o.samples.first() else { return };
        let from = first.0.max(t - long);
        let n = (((end - from) / 0.3).ceil()).clamp(0.0, 120.0) as usize;
        let mut before: Option<(V, V, f64)> = None;
        let mut last: Option<V> = None;
        for i in 0..=n {
            if n == 0 {
                return;
            }
            let q = from + (end - from) * i as f64 / n as f64;
            let Some(p) = o.at(q).map(|p| home.at(&p)) else { before = None; continue };
            let step = last.map(|l| sub(p, l)).filter(|d| dot(*d, *d) > 0.01);
            last = Some(p);
            let Some(way) = step else { continue };
            let e = sub(p, self.eye);
            let far = dot(e, e).sqrt();
            let across = norm(cross(norm(way), e));
            let w = wide.max(far * self.half * 0.0021);
            // It would fill the picture right in front of the camera.
            let near = if o.info.is_aircraft() { ((far - 120.0) / 500.0).clamp(0.0, 1.0) } else { ((far - 30.0) / 300.0).clamp(0.0, 1.0) };
            let a = strong * (1.0 - (t - q) / long).clamp(0.0, 1.0).powf(0.7) * near;
            let now = (add(p, across, w), add(p, across, -w), a);
            if let Some(b) = before {
                for (p, a) in [(b.0, b.2), (b.1, b.2), (now.0, a), (now.0, a), (b.1, b.2), (now.1, a)] {
                    self.point(p, c, a);
                }
            }
            before = Some(now);
        }
    }
}

struct Jet {
    twin: bool,
    engine: f64,
    span: f64,
    lead: f64,
    sweep: f64,
    tip: f64,
    root: f64,
    cant: f64,
    skin: [f32; 3],
}
/// Our own simple shapes, nothing from the game: roughly a Hornet, a Viper, a Flanker and a Fulcrum.
const JETS: [Jet; 4] = [
    Jet { twin: true, engine: 0.62, span: 5.7, lead: -0.6, sweep: 1.7, tip: 1.9, root: 4.6, cant: 1.2, skin: [0.58, 0.63, 0.69] },
    Jet { twin: false, engine: 0.0, span: 4.8, lead: -1.4, sweep: 3.6, tip: 1.2, root: 5.0, cant: 0.0, skin: [0.62, 0.66, 0.7] },
    Jet { twin: true, engine: 1.2, span: 7.1, lead: -1.8, sweep: 4.6, tip: 1.6, root: 6.6, cant: 0.1, skin: [0.5, 0.6, 0.68] },
    Jet { twin: true, engine: 1.05, span: 5.6, lead: -1.2, sweep: 3.7, tip: 1.4, root: 5.4, cant: 0.3, skin: [0.55, 0.6, 0.58] },
];

#[derive(Default)]
struct Build(Vec<f32>);
impl Build {
    fn tri(&mut self, p: [V; 3], c: [f32; 3]) {
        let n = small(norm(cross(sub(p[1], p[0]), sub(p[2], p[0]))));
        for p in p.map(small) {
            self.0.extend([p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2], 1.0]);
        }
    }
    fn quad(&mut self, p: [V; 4], c: [f32; 3]) {
        self.tri([p[0], p[1], p[2]], c);
        self.tri([p[0], p[2], p[3]], c);
    }
    /// Rings of place along the body, half width, half height, and height of the middle.
    fn hull(&mut self, rings: &[[f64; 4]], x: f64, c: [f32; 3]) {
        const N: usize = 10;
        let at = |r: &[f64; 4], s: usize| { let a = s as f64 / N as f64 * std::f64::consts::TAU; [x + a.cos() * r[1], r[3] + a.sin() * r[2], r[0]] };
        for w in rings.windows(2) {
            for j in 0..N {
                self.quad([at(&w[0], j), at(&w[0], j + 1), at(&w[1], j + 1), at(&w[1], j)], c);
            }
        }
    }
    fn slab(&mut self, p: [V; 4], h: f64, c: [f32; 3], edge: [f32; 3]) {
        let (u, l) = (p.map(|q| [q[0], q[1] + h, q[2]]), p.map(|q| [q[0], q[1] - h, q[2]]));
        self.quad(u, c);
        self.quad(l, c);
        for i in 0..4 {
            self.quad([u[i], u[(i + 1) % 4], l[(i + 1) % 4], l[i]], edge);
        }
    }
    fn block(&mut self, a: V, b: V, c: [f32; 3]) {
        let floor = [[a[0], a[1], a[2]], [b[0], a[1], a[2]], [b[0], a[1], b[2]], [a[0], a[1], b[2]]];
        self.slab(floor.map(|p| [p[0], (a[1] + b[1]) / 2.0, p[2]]), (b[1] - a[1]) / 2.0, c, c.map(|v| v * 0.8));
    }
}

/// Every shape, nose to -z, in metres. The order is the shape number.
pub fn shapes() -> Vec<Vec<f32>> {
    let mut all: Vec<Vec<f32>> = JETS.iter().map(jet).collect();
    let glass = [0.1, 0.15, 0.2];
    let grey = [0.66f32, 0.69, 0.72];
    let dark = grey.map(|v| v * 0.62);
    let mut b = Build::default();
    b.hull(&[[-19.0, 0.1, 0.1, -0.3], [-17.0, 1.4, 1.4, 0.0], [-13.0, 2.0, 2.1, 0.1], [9.0, 2.0, 2.1, 0.1], [19.0, 0.3, 0.4, 1.2]], 0.0, grey);
    b.hull(&[[-17.4, 0.3, 0.2, 1.0], [-16.0, 1.2, 0.7, 1.25], [-14.6, 0.4, 0.3, 1.7]], 0.0, glass);
    for s in [-1.0, 1.0] {
        b.slab([[s * 1.6, -0.4, -4.5], [s * 20.0, 0.7, 5.0], [s * 20.0, 0.7, 7.0], [s * 1.6, -0.4, 3.0]], 0.15, grey, dark);
        b.slab([[s * 0.4, 1.3, 14.5], [s * 6.5, 1.5, 17.8], [s * 6.5, 1.5, 19.2], [s * 0.4, 1.3, 18.2]], 0.1, grey, dark);
        for (x, z) in [(6.5, -3.2), (12.0, -0.4)] {
            b.hull(&[[z - 0.2, 0.75, 0.75, -1.1], [z + 2.0, 0.8, 0.8, -1.1], [z + 4.0, 0.4, 0.4, -1.0]], s * x, dark);
        }
    }
    b.slab([[0.0, 1.5, 13.0], [0.0, 7.6, 17.5], [0.0, 7.6, 19.6], [0.0, 1.5, 18.4]], 0.08, grey, dark);
    all.push(b.0);
    // A helicopter: its blades are a thin dark cross.
    let mut b = Build::default();
    let green = [0.36, 0.4, 0.33];
    b.hull(&[[-6.0, 0.1, 0.1, -0.3], [-5.0, 0.8, 0.9, 0.0], [-2.0, 1.2, 1.3, 0.1], [2.0, 1.1, 1.2, 0.2], [4.0, 0.4, 0.5, 0.6], [10.0, 0.2, 0.25, 0.8]], 0.0, green);
    b.hull(&[[-5.6, 0.2, 0.2, 0.4], [-4.0, 0.9, 0.7, 0.6], [-2.4, 0.4, 0.3, 1.1]], 0.0, glass);
    b.slab([[0.0, 0.8, 8.8], [0.0, 3.0, 10.2], [0.0, 3.0, 11.0], [0.0, 0.8, 10.4]], 0.05, green, green);
    b.block([-0.25, 1.3, -0.6], [0.25, 2.1, 0.3], [0.2, 0.2, 0.2]);
    b.block([-7.5, 2.05, -0.2], [7.5, 2.12, 0.2], [0.15, 0.15, 0.15]);
    b.block([-0.2, 2.05, -7.5], [0.2, 2.12, 7.5], [0.15, 0.15, 0.15]);
    all.push(b.0);
    let mut b = Build::default();
    let white = [0.86, 0.88, 0.9];
    b.hull(&[[-1.9, 0.01, 0.01, 0.0], [-1.5, 0.1, 0.1, 0.0], [1.8, 0.1, 0.1, 0.0]], 0.0, white);
    for z in [-0.3, 1.2] {
        for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            b.quad([[x * 0.1, y * 0.1, z], [x * 0.36, y * 0.36, z + 0.35], [x * 0.36, y * 0.36, z + 0.55], [x * 0.1, y * 0.1, z + 0.6]], white);
        }
    }
    all.push(b.0);
    let mut b = Build::default();
    b.block([-1.5, 0.3, -3.2], [1.5, 1.6, 3.2], [0.34, 0.36, 0.28]);
    b.block([-1.0, 1.6, -0.8], [1.0, 2.6, 1.6], [0.3, 0.32, 0.25]);
    all.push(b.0);
    let mut b = Build::default();
    let hull = [0.42, 0.45, 0.48];
    b.slab([[0.0, 3.0, -75.0], [9.0, 3.0, -35.0], [9.0, 3.0, 70.0], [0.0, 3.0, 70.0]], 5.0, hull, hull);
    b.slab([[0.0, 3.0, -75.0], [-9.0, 3.0, -35.0], [-9.0, 3.0, 70.0], [0.0, 3.0, 70.0]], 5.0, hull, hull);
    b.block([-6.0, 8.0, -20.0], [6.0, 18.0, 15.0], [0.55, 0.58, 0.6]);
    all.push(b.0);
    all
}

fn jet(k: &Jet) -> Vec<f32> {
    let (skin, dark, glass) = (k.skin, k.skin.map(|c| c * 0.62), [0.1, 0.15, 0.2]);
    let mut b = Build::default();
    b.hull(&[[-9.0, 0.02, 0.02, 0.0], [-7.4, 0.42, 0.42, 0.02], [-5.0, 0.75, 0.78, 0.1], [-2.0, 1.05, 0.9, 0.1], [2.0, 1.2, 0.8, 0.0], [6.8, 0.95, 0.6, 0.0], [8.0, 0.4, 0.35, 0.0]], 0.0, skin);
    b.hull(&[[-6.2, 0.05, 0.05, 0.7], [-5.2, 0.42, 0.5, 0.82], [-3.8, 0.46, 0.58, 0.85], [-2.2, 0.1, 0.1, 0.85]], 0.0, glass);
    for s in if k.twin { &[-1.0, 1.0][..] } else { &[0.0] } {
        let x = s * k.engine;
        b.hull(&[[-2.6, 0.62, 0.55, -0.35], [2.0, 0.72, 0.68, -0.25], [7.0, 0.66, 0.62, 0.0], [8.7, 0.5, 0.5, 0.0]], x, dark);
        b.hull(&[[8.7, 0.46, 0.46, 0.0], [8.4, 0.01, 0.01, 0.0]], x, [1.0, 0.72, 0.5]);
    }
    for s in [-1.0, 1.0] {
        let x = |x: f64, y: f64, z: f64| [s * x, y, z];
        b.slab([x(0.9, 0.1, k.lead), x(k.span, 0.0, k.lead + k.sweep), x(k.span, 0.0, k.lead + k.sweep + k.tip), x(0.9, 0.05, k.lead + k.root)], 0.07, skin, dark);
        b.slab([x(0.7, 0.2, -5.2), x(1.5, 0.12, -2.4), x(1.7, 0.1, k.lead + 0.6), x(0.7, 0.1, k.lead + 0.8)], 0.05, skin, dark);
        b.slab([x(1.0, 0.0, 6.0), x(3.5, 0.0, 8.0), x(3.5, 0.0, 9.3), x(1.0, 0.0, 8.6)], 0.05, skin, dark);
        let z = k.lead + k.sweep;
        b.hull(&[[z - 1.0, 0.02, 0.02, 0.0], [z - 0.5, 0.08, 0.08, 0.0], [z + 2.0, 0.08, 0.08, 0.0]], s * k.span, [0.85, 0.87, 0.9]);
        if k.twin {
            for (d, c) in [(0.0, skin), (0.12, dark)] {
                b.quad([x(1.35 + d, 0.4, 3.6), x(1.35 + k.cant + d, 3.5, 6.3), x(1.35 + k.cant + d, 3.5, 7.7), x(1.35 + d, 0.4, 7.3)], c);
            }
        }
    }
    if !k.twin {
        for x in [-0.07, 0.07] {
            b.quad([[x, 0.5, 3.4], [x, 4.0, 6.4], [x, 4.0, 8.1], [x, 0.5, 7.6]], skin);
        }
    }
    b.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{facts::story, fight::study};

    #[test]
    fn right_wing_goes_down_in_a_right_bank() {
        let (r, u, f) = axes(&Pose { heading: std::f64::consts::FRAC_PI_2, bank: 0.5, ..Default::default() });
        assert!(f[0] > 0.999 && r[1] < -0.4 && u[1] > 0.8 && r[2] > 0.8, "{r:?} {u:?} {f:?}");
        let (r, u, f) = axes(&Pose { heading: 1.0, pitch: std::f64::consts::FRAC_PI_2, bank: 0.3, ..Default::default() });
        assert!(f[1] > 0.999 && dot(r, u).abs() < 1e-9 && dot(r, f).abs() < 1e-9 && (dot(u, u) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn every_camera_sees_the_sample() {
        let f = crate::sample::flight();
        let y = study(&f, &story(&f));
        let show = Show { trails: true, labels: true, metric: false };
        for cam in [Cam::Chase, Cam::Cockpit, Cam::Free, Cam::Flyby, Cam::Lock] {
            for t in [0.0, 3.0, 60.0, 131.0, 150.0, 199.0] {
                let p = picture(&f, &y, t, &Eye { cam, ..Default::default() }, &show).unwrap();
                assert!(p.glow.iter().chain(p.bodies.iter().flat_map(|b| &b.1)).all(|v| v.is_finite()) && p.glow.len() % 60 == 0 || p.glow.len() % 30 == 0, "{cam:?} {t}");
                assert_eq!(p.who, Some(own_at(&f, t).unwrap().0));
                assert!(p.ground[1] >= 1.0);
                if matches!(cam, Cam::Chase | Cam::Free | Cam::Flyby) {
                    let me = p.bodies.iter().map(|b| [b.1[9], b.1[10], b.1[11]]).filter_map(|q| p.spot(q, 1.6)).min_by(|a, b| (a.0 - 0.5).abs().total_cmp(&(b.0 - 0.5).abs())).unwrap();
                    assert!((me.0 - 0.5).abs() < 0.02 && (me.1 - 0.5).abs() < 0.1, "{cam:?} {t} {me:?}");
                }
            }
        }
        // A missile can be followed too, also after it hit.
        let m = &y.shots[4];
        let p = picture(&f, &y, m.t + 1.0, &Eye { who: Some(m.id), ..Default::default() }, &show).unwrap();
        assert!(p.who == Some(m.id) && p.things.iter().any(|x| x.id == m.id && !x.plane));
        assert!(picture(&f, &y, m.end + 2.0, &Eye { who: Some(m.id), cam: Cam::Lock, ..Default::default() }, &show).is_some());
    }

    #[test]
    fn shapes_are_whole_triangles() {
        for s in shapes() {
            assert!(s.len() > 300 && s.len() % 30 == 0 && s.iter().all(|v| v.is_finite()));
        }
        assert_eq!(shapes().len(), SHIP + 1);
    }
}
