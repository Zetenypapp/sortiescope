//! The ground under the maps: heights, coasts, rivers, borders, towns and airfields of the real world, from
//! free public data. `assets/land/build.py` makes the file. Nothing in it comes from DCS.
use crate::flight::MAPS;
use std::collections::HashMap;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub struct Line {
    /// 0 coast, 1 border, 2 river.
    pub kind: u8,
    pub points: Vec<(f64, f64)>,
    /// South, north, west, east.
    pub around: [f64; 4],
}

pub struct Spot {
    pub airfield: bool,
    /// 0 is the most important.
    pub rank: u8,
    pub lat: f64,
    pub lon: f64,
    pub name: String,
}

pub struct Land {
    /// North edge, west edge, degrees down and degrees across.
    pub area: [f64; 4],
    pub lines: Vec<Line>,
    pub spots: Vec<Spot>,
}

/// Colours of the ground seen from above, lit from the north west.
pub struct Paint {
    pub wide: usize,
    pub tall: usize,
    pub rgb: Vec<[u8; 3]>,
}

/// The number of the DCS map a place is on.
pub fn which(lat: f64, lon: f64) -> Option<usize> {
    MAPS.iter().position(|(_, b, _)| (b[0]..b[1]).contains(&lat) && (b[2]..b[3]).contains(&lon))
}

/// Heights DCS itself gave while flying: squares of 16 by 16 points, 240 points to a degree. They stay
/// on this PC and must never come with the app.
struct Learned {
    folder: PathBuf,
    maps: HashMap<usize, HashMap<(i16, i16), [i16; 256]>>,
}
static LEARNED: LazyLock<Mutex<Learned>> = LazyLock::new(|| Mutex::new(Learned { folder: crate::settings::folder().join("ground"), maps: HashMap::new() }));
const SQUARE: usize = 516;

fn stored(folder: &Path, map: usize) -> PathBuf {
    folder.join(MAPS[map].0).with_extension("ground")
}

impl Learned {
    fn map(&mut self, map: usize) -> &mut HashMap<(i16, i16), [i16; 256]> {
        let folder = &self.folder;
        self.maps.entry(map).or_insert_with(|| {
            let d = std::fs::read(stored(folder, map)).unwrap_or_default();
            // Later ones count, and half a square at the end from a crash is dropped.
            d.chunks_exact(SQUARE).map(|b| {
                let v = |i: usize| i16::from_le_bytes([b[i * 2], b[i * 2 + 1]]);
                ((v(0), v(1)), std::array::from_fn(|i| v(i + 2)))
            }).collect()
        })
    }
    fn add(&mut self, r: i16, c: i16, h: &[i16; 256]) -> std::io::Result<()> {
        let at = |v: i16| (v as f64 + 0.5) * 16.0 / 240.0;
        let Some(map) = which(at(r), at(c)) else { return Ok(()) };
        if self.map(map).insert((r, c), *h) == Some(*h) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.folder)?;
        let mut f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(stored(&self.folder, map))?;
        let whole = f.metadata()?.len() / SQUARE as u64 * SQUARE as u64;
        f.set_len(whole)?;
        f.seek(std::io::SeekFrom::End(0))?;
        f.write_all(&[r, c].iter().chain(h).flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>())
    }
}

/// A square of heights from DCS. A full disk only costs the map, so it is no reason to stop anything.
pub fn learn(r: i16, c: i16, h: &[i16; 256]) {
    let _ = LEARNED.lock().unwrap_or_else(|e| e.into_inner()).add(r, c, h);
}

/// How many squares are known on a map.
pub fn known(map: usize) -> usize {
    LEARNED.lock().unwrap_or_else(|e| e.into_inner()).map(map).len()
}

/// Names of the maps with learned ground, and square kilometres.
pub fn learned() -> Vec<(&'static str, f64)> {
    let mut l = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
    (0..MAPS.len()).map(|m| (MAPS[m].0, l.map(m).keys().map(|k| { let d = 16.0 / 240.0; d * 111.2 * d * 111.32 * (k.0 as f64 * d).to_radians().cos() }).sum())).filter(|m| m.1 > 0.0).collect()
}

const WATER: i32 = i32::MIN;

/// Puts learned heights over the stored ones.
fn cover(h: &mut [i32], tall: usize, wide: usize, area: &[f64; 4], known: &HashMap<(i16, i16), [i16; 256]>) {
    let (down, across) = (area[2] / tall as f64, area[3] / wide as f64);
    let get = |y: i32, x: i32| known.get(&(y.div_euclid(16) as i16, x.div_euclid(16) as i16)).map(|s| s[(y.rem_euclid(16) * 16 + x.rem_euclid(16)) as usize]);
    for &(r, c) in known.keys() {
        let (y0, x0, d) = (r as f64 * 16.0 / 240.0, c as f64 * 16.0 / 240.0, 16.0 / 240.0);
        let span = |a: f64, b: f64, n: usize| (a.ceil().max(0.0) as usize)..(b.ceil().max(0.0) as usize).min(n);
        for i in span((area[0] - y0 - d) / down - 0.5, (area[0] - y0) / down - 0.5, tall) {
            for j in span((x0 - area[1]) / across - 0.5, (x0 + d - area[1]) / across - 0.5, wide) {
                let (y, x) = ((area[0] - (i as f64 + 0.5) * down) * 240.0, (area[1] + (j as f64 + 0.5) * across) * 240.0);
                let (yi, xi) = (y.floor() as i32, x.floor() as i32);
                let Some(a) = get(yi, xi) else { continue };
                let (v, u) = (y - yi as f64, x - xi as f64);
                let four = [a, get(yi, xi + 1).unwrap_or(a), get(yi + 1, xi).unwrap_or(a), get(yi + 1, xi + 1).unwrap_or(a)].map(f64::from);
                let m = (four[0] * (1.0 - u) + four[1] * u) * (1.0 - v) + (four[2] * (1.0 - u) + four[3] * u) * v;
                let old = &mut h[i * wide + j];
                // DCS gives 0 on the sea. Water that lies high up is a lake.
                *old = if a == 0 || *old == WATER && m > 60.0 { WATER } else { m.round() as i32 };
            }
        }
    }
}

/// Metres in one step of the stored heights, as in build.py.
const STEP: i32 = 8;

pub fn load(map: usize) -> Option<(Land, Paint)> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&include_bytes!("../assets/land.zip")[..])).ok()?;
    let mut d = Vec::new();
    zip.by_name(&map.to_string()).ok()?.read_to_end(&mut d).ok()?;
    let mut at = 0;
    let mut take = |n: usize| { at += n; d.get(at - n..at) };
    let mut area = [0.0; 4];
    for a in &mut area {
        *a = f32::from_le_bytes(take(4)?.try_into().ok()?) as f64;
    }
    let short = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    let (tall, wide) = (short(take(2)?) as usize, short(take(2)?) as usize);
    let (low, high) = (take(tall * wide)?, take(tall * wide)?);
    // Every height is kept as the difference to its neighbour on the left, the first of a row to the one above.
    let mut h = vec![0i32; tall * wide];
    for i in 0..h.len() {
        let u = low[i] as i32 | (high[i] as i32) << 8;
        let before = if i % wide > 0 { h[i - 1] } else if i > 0 { h[i - wide] } else { 0 };
        h[i] = before + ((u >> 1) ^ -(u & 1));
    }
    let place = |y: u16, x: u16| (area[0] - (y as f64 - 7000.0) / 50000.0 * area[2], area[1] + (x as f64 - 7000.0) / 50000.0 * area[3]);
    let long = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let mut lines = Vec::new();
    for _ in 0..long(take(4)?) {
        let kind = take(1)?[0];
        let n = short(take(2)?) as usize;
        let sums = |b: &[u8]| b.chunks_exact(2).scan(0u16, |s, b| { *s = s.wrapping_add(short(b)); Some(*s) }).collect::<Vec<_>>();
        let (y, x) = (sums(take(n * 2)?), sums(take(n * 2)?));
        let points: Vec<_> = y.into_iter().zip(x).map(|(y, x)| place(y, x)).collect();
        let around = points.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |a, p| [a[0].min(p.0), a[1].max(p.0), a[2].min(p.1), a[3].max(p.1)]);
        lines.push(Line { kind, points, around });
    }
    let mut spots = Vec::new();
    for _ in 0..long(take(4)?) {
        let b = take(7)?;
        let (lat, lon) = place(short(&b[2..]), short(&b[4..]));
        let (airfield, rank, n) = (b[0] == 1, b[1], b[6] as usize);
        spots.push(Spot { airfield, rank, lat, lon, name: String::from_utf8_lossy(take(n)?).into_owned() });
    }
    h.iter_mut().for_each(|v| *v = if *v == 0 { WATER } else { (*v - 61) * STEP });
    cover(&mut h, tall, wide, &area, LEARNED.lock().unwrap_or_else(|e| e.into_inner()).map(map));
    let cell = (area[2] * 111_200.0 / tall as f64) as f32;
    let rgb = (0..h.len()).map(|i| {
        if h[i] == WATER {
            return [9, 16, 28];
        }
        let (r, c) = (i / wide, i % wide);
        // The sea counts as flat ground, so coasts don't look like cliffs.
        let m = |r: usize, c: usize| { let v = h[r * wide + c]; if v == WATER { 0.0 } else { v as f32 } };
        let (east, south) = (m(r, (c + 1).min(wide - 1)) - m(r, c.saturating_sub(1)), m((r + 1).min(tall - 1), c) - m(r.saturating_sub(1), c));
        // Slopes twice as steep as they are, or hills would hardly show.
        let (x, y) = (east / cell, south / cell);
        let light = (0.72 + 0.5 * x + 0.5 * y) / (1.0 + x * x + y * y).sqrt() / 0.72;
        let up = (m(r, c) / 3500.0).clamp(0.0, 1.0).sqrt();
        let k = light.clamp(0.35, 1.7);
        [(21.0, 66.0), (25.0, 66.0), (26.0, 70.0)].map(|(a, b)| ((a + (b - a) * up) * k) as u8)
    }).collect();
    Some((Land { area, lines, spots }, Paint { wide, tall, rgb }))
}

impl Paint {
    /// The same picture with a quarter of the points each way, for when it is far away.
    pub fn small(&self) -> Self {
        let (wide, tall) = (self.wide / 4, self.tall / 4);
        let rgb = (0..wide * tall).map(|i| {
            let (r, c) = (i / wide * 4, i % wide * 4);
            [0, 1, 2].map(|k| ((0..16).map(|j| self.rgb[(r + j / 4) * self.wide + c + j % 4][k] as u32).sum::<u32>() / 16) as u8)
        }).collect();
        Self { wide, tall, rgb }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sea_land_and_airfields_are_where_they_should_be() {
        let (l, p) = load(which(42.0, 41.0).unwrap()).unwrap();
        let at = |lat: f64, lon: f64| p.rgb[((l.area[0] - lat) / l.area[2] * p.tall as f64) as usize * p.wide + ((lon - l.area[1]) / l.area[3] * p.wide as f64) as usize];
        let sea = [9, 16, 28];
        // Middle of the Black Sea, Tbilisi, and the coast west and east of Batumi.
        assert!(at(43.3, 34.0) == sea && at(41.7, 44.8) != sea && at(41.65, 41.4) == sea && at(41.65, 41.75) != sea);
        // Elbrus is brighter than the plain near Krasnodar.
        let bright = |lat: f64, lon: f64| (0..100).map(|i| at(lat + (i / 10) as f64 * 0.01, lon + (i % 10) as f64 * 0.01)[0] as u32).sum::<u32>();
        assert!(bright(43.3, 42.4) > bright(45.3, 39.5) * 3 / 2);
        let batumi = l.spots.iter().find(|s| s.airfield && s.name.contains("Batumi")).unwrap();
        assert!((batumi.lat - 41.610).abs() < 0.01 && (batumi.lon - 41.600).abs() < 0.01, "{} {}", batumi.lat, batumi.lon);
        assert!(l.lines.iter().any(|l| l.kind == 1) && l.lines.iter().any(|l| l.kind == 2));
    }

    #[test]
    fn learned_ground_is_kept_and_put_in_the_right_place() {
        let folder = std::env::temp_dir().join(format!("sortiescope-{}-ground", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let new = || Learned { folder: folder.clone(), maps: HashMap::new() };
        // The square from 42.0 north and 41.6 east, higher to the north and the east.
        let square: [i16; 256] = std::array::from_fn(|i| (100 + i / 16 * 10 + i % 16) as i16);
        let mut l = new();
        l.add(630, 624, &[5; 256]).unwrap();
        l.add(630, 624, &square).unwrap();
        l.add(630, 624, &square).unwrap(); // known already
        l.add(0, 0, &square).unwrap(); // on no map
        let file = stored(&folder, 0);
        assert_eq!(std::fs::metadata(&file).unwrap().len(), 2 * SQUARE as u64);
        std::fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(&[1; 77]).unwrap();
        new().add(631, 624, &[0; 256]).unwrap();
        let mut l = new();
        assert!(l.map(0).len() == 2 && l.map(0)[&(630, 624)] == square);
        // One degree by one degree with 400 cells each way.
        let (area, mut h) = ([42.5, 41.0, 1.0, 1.0], vec![-7; 160_000]);
        cover(&mut h, 400, 400, &area, l.map(0));
        let at = |lat: f64, lon: f64| h[((42.5 - lat) * 400.0) as usize * 400 + ((lon - 41.0) * 400.0) as usize];
        let want = |lat: f64, lon: f64| 100.0 + (lat - 42.0) * 2400.0 + (lon - 41.6) * 240.0;
        for (a, b) in [(42.0113, 41.6113), (42.0513, 41.6513), (42.0313, 41.6113)] {
            assert!((at(a, b) as f64 - want(a, b)).abs() <= 5.0, "{} {}", at(a, b), want(a, b));
        }
        assert!(at(41.98, 41.62) == -7 && at(42.02, 41.58) == -7 && at(42.1, 41.62) == WATER);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn every_map_loads() {
        for i in 0..MAPS.len() {
            let (l, p) = load(i).unwrap_or_else(|| panic!("{}", MAPS[i].0));
            assert!(p.rgb.len() == p.wide * p.tall && p.wide.max(p.tall) <= 8192 && !l.spots.is_empty() && !l.lines.is_empty());
        }
    }
}
