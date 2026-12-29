//! The .sortie file: a header, then blocks of `length, checksum, records`. Only ever added to, so
//! after a crash everything up to the last whole block is still good.
use crate::flight::{wrap, Event, Flight, Info, Own, Pose, Side};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SORTIE1\n";
/// No real block comes near this; a bigger length means a damaged file.
const MAX_BLOCK: usize = 64 << 20;

#[derive(Clone, Debug)]
pub enum Record {
    Meta(String, String),
    Info(u64, Info),
    Frame(f64, Vec<(u64, Pose)>),
    Gone(f64, u64),
    Event(Event),
    Own(Own),
}

fn text(b: &mut Vec<u8>, s: &str) {
    let mut n = s.len().min(u16::MAX as usize);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    b.extend((n as u16).to_le_bytes());
    b.extend(&s.as_bytes()[..n]);
}

fn angle(a: f64) -> [u8; 2] {
    ((wrap(a) / std::f64::consts::PI * 32767.0).round() as i16).to_le_bytes()
}

fn encode(b: &mut Vec<u8>, r: &Record) {
    match r {
        Record::Meta(k, v) => {
            b.push(1);
            text(b, k);
            text(b, v);
        }
        Record::Info(id, i) => {
            b.push(2);
            b.extend(id.to_le_bytes());
            b.push(match i.side { Side::Neutral => 0, Side::Red => 1, Side::Blue => 2 });
            b.extend(i.kind);
            b.extend(i.country.to_le_bytes());
            b.push(i.human as u8);
            for s in [&i.name, &i.unit, &i.group] {
                text(b, s);
            }
        }
        Record::Frame(t, list) => {
            for part in list.chunks(u16::MAX as usize) {
                b.push(3);
                b.extend(t.to_le_bytes());
                b.extend((part.len() as u16).to_le_bytes());
                for (id, p) in part {
                    b.extend(id.to_le_bytes());
                    // 1e-7 degrees is about a centimetre
                    b.extend(((p.lat * 1e7).round() as i32).to_le_bytes());
                    b.extend(((p.lon * 1e7).round() as i32).to_le_bytes());
                    b.extend((p.alt as f32).to_le_bytes());
                    for a in [p.heading, p.pitch, p.bank] {
                        b.extend(angle(a));
                    }
                }
            }
        }
        Record::Gone(t, id) => {
            b.push(4);
            b.extend(t.to_le_bytes());
            b.extend(id.to_le_bytes());
        }
        Record::Event(e) => {
            b.push(5);
            b.extend(e.t.to_le_bytes());
            text(b, &e.name);
            let args = &e.args[..e.args.len().min(255)];
            b.push(args.len() as u8);
            args.iter().for_each(|a| text(b, a));
        }
        Record::Own(o) => {
            b.push(6);
            b.extend(o.t.to_le_bytes());
            text(b, &o.key);
            let v = &o.values[..o.values.len().min(255)];
            b.push(v.len() as u8);
            v.iter().for_each(|x| b.extend(x.to_le_bytes()));
        }
    }
}

/// Reads fields off the front of a block. None once it runs out.
struct Cut<'a>(&'a [u8]);

impl<'a> Cut<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn get<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn byte(&mut self) -> Option<u8> {
        self.get::<1>().map(|b| b[0])
    }
    fn f64(&mut self) -> Option<f64> {
        self.get().map(f64::from_le_bytes)
    }
    fn id(&mut self) -> Option<u64> {
        self.get().map(u64::from_le_bytes)
    }
    fn u16(&mut self) -> Option<u16> {
        self.get().map(u16::from_le_bytes)
    }
    fn angle(&mut self) -> Option<f64> {
        self.get().map(|b| i16::from_le_bytes(b) as f64 / 32767.0 * std::f64::consts::PI)
    }
    fn text(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    fn record(&mut self) -> Option<Record> {
        Some(match self.byte()? {
            1 => Record::Meta(self.text()?, self.text()?),
            2 => {
                let id = self.id()?;
                let side = match self.byte()? { 1 => Side::Red, 2 => Side::Blue, _ => Side::Neutral };
                let (kind, country, human) = (self.get()?, self.u16()?, self.byte()? != 0);
                Record::Info(id, Info { side, kind, country, human, name: self.text()?, unit: self.text()?, group: self.text()? })
            }
            3 => {
                let (t, n) = (self.f64()?, self.u16()?);
                let mut list = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    let id = self.id()?;
                    let lat = i32::from_le_bytes(self.get()?) as f64 / 1e7;
                    let lon = i32::from_le_bytes(self.get()?) as f64 / 1e7;
                    let alt = f32::from_le_bytes(self.get()?) as f64;
                    list.push((id, Pose { lat, lon, alt, heading: self.angle()?, pitch: self.angle()?, bank: self.angle()? }));
                }
                Record::Frame(t, list)
            }
            4 => Record::Gone(self.f64()?, self.id()?),
            5 => {
                let (t, name, n) = (self.f64()?, self.text()?, self.byte()?);
                Record::Event(Event { t, name, args: (0..n).map(|_| self.text()).collect::<Option<_>>()? })
            }
            6 => {
                let (t, key, n) = (self.f64()?, self.text()?, self.byte()?);
                Record::Own(Own { t, key, values: (0..n).map(|_| self.get().map(f32::from_le_bytes)).collect::<Option<_>>()? })
            }
            _ => return None,
        })
    }
}

pub struct Writer {
    file: File,
    block: Vec<u8>,
    pub bytes: u64,
}

impl Writer {
    /// Never replaces a recording: fails if the file is already there.
    pub fn create(path: &Path) -> io::Result<Self> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(MAGIC)?;
        file.sync_all()?;
        Ok(Self { file, block: Vec::new(), bytes: MAGIC.len() as u64 })
    }

    pub fn push(&mut self, r: &Record) {
        encode(&mut self.block, r);
    }

    pub fn is_empty(&self) -> bool {
        self.block.is_empty()
    }

    /// Puts everything so far on the disk itself, not only in Windows' memory. On an error the data
    /// is kept for the next try.
    pub fn save(&mut self) -> io::Result<()> {
        if self.block.is_empty() {
            return Ok(());
        }
        let mut out = Vec::with_capacity(self.block.len() + 8);
        out.extend((self.block.len() as u32).to_le_bytes());
        out.extend(crc32fast::hash(&self.block).to_le_bytes());
        out.extend(&self.block);
        if let Err(e) = self.file.write_all(&out) {
            // A half-written block would hide all that follows it.
            use std::io::{Seek, SeekFrom};
            self.file.set_len(self.bytes)?;
            self.file.seek(SeekFrom::Start(self.bytes))?;
            return Err(e);
        }
        self.bytes += out.len() as u64;
        self.block.clear();
        self.file.sync_data()
    }
}

pub fn write(path: &Path, f: &Flight) -> io::Result<()> {
    let mut w = Writer::create(path)?;
    f.meta.iter().for_each(|(k, v)| w.push(&Record::Meta(k.clone(), v.clone())));
    for (id, k) in &f.tracks {
        w.push(&Record::Info(*id, k.info.clone()));
        k.samples.iter().for_each(|(t, p)| w.push(&Record::Frame(*t, vec![(*id, *p)])));
        if let Some(t) = k.gone {
            w.push(&Record::Gone(t, *id));
        }
        w.save()?;
    }
    f.events.iter().for_each(|e| w.push(&Record::Event(e.clone())));
    f.own.iter().for_each(|o| w.push(&Record::Own(o.clone())));
    w.save()
}

/// The flight, and how many bytes at the end were damaged (0 for a file that closed normally).
pub fn read(path: &Path) -> io::Result<(Flight, usize)> {
    let mut data = Vec::new();
    File::open(path)?.read_to_end(&mut data)?;
    let mut rest = data.strip_prefix(MAGIC.as_slice()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Not a Sortiescope recording"))?;
    let mut f = Flight::default();
    while rest.len() >= 8 {
        let n = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        let sum = u32::from_le_bytes(rest[4..8].try_into().unwrap());
        let Some(block) = rest.get(8..8 + n.min(MAX_BLOCK)).filter(|b| b.len() == n && crc32fast::hash(b) == sum) else { break };
        let mut cut = Cut(block);
        while let Some(r) = cut.record() {
            add(&mut f, r);
        }
        rest = &rest[8 + n..];
    }
    for k in f.tracks.values_mut() {
        k.samples.sort_by(|a, b| a.0.total_cmp(&b.0));
        k.samples.dedup_by(|a, b| a.0 == b.0);
    }
    f.events.sort_by(|a, b| a.t.total_cmp(&b.t));
    f.own.sort_by(|a, b| a.t.total_cmp(&b.t));
    crate::screens::upgrade(&mut f);
    // Recordings from before 29 December 2026 have headings as DCS gives them.
    if f.meta.contains_key("mission_start") && !f.meta.contains_key("north") {
        f.tracks.values_mut().flat_map(|k| &mut k.samples).for_each(|s| s.1.heading = crate::flight::true_heading(&s.1));
    }
    Ok((f, rest.len()))
}

fn add(f: &mut Flight, r: Record) {
    match r {
        Record::Meta(k, v) => drop(f.meta.insert(k, v)),
        Record::Info(id, i) => f.tracks.entry(id).or_default().info = i,
        Record::Frame(t, list) => list.into_iter().for_each(|(id, p)| f.tracks.entry(id).or_default().samples.push((t, p))),
        Record::Gone(t, id) => f.tracks.entry(id).or_default().gone = Some(t),
        Record::Event(e) => f.events.push(e),
        Record::Own(o) => f.own.push(o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("sortiescope-{}-{name}.sortie", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn comes_back_the_same() {
        let (p, f) = (temp("same"), crate::sample::flight());
        write(&p, &f).unwrap();
        let (g, damaged) = read(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!((damaged, &g.meta, &g.events), (0, &f.meta, &f.events));
        assert_eq!(g.own.len(), f.own.len());
        for (id, a) in &f.tracks {
            let b = &g.tracks[id];
            assert_eq!((&a.info, a.gone, a.samples.len()), (&b.info, b.gone, b.samples.len()));
            for ((_, x), (_, y)) in a.samples.iter().zip(&b.samples) {
                assert!((x.lat - y.lat).abs() < 1e-7 && (x.lon - y.lon).abs() < 1e-7 && (x.alt - y.alt).abs() < 0.01);
                assert!(wrap(x.heading - y.heading).abs() < 1e-4 && wrap(x.bank - y.bank).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn a_cut_or_damaged_end_keeps_what_came_before() {
        let p = temp("cut");
        let mut w = Writer::create(&p).unwrap();
        for t in 0..5 {
            w.push(&Record::Frame(t as f64, vec![(7, Pose::default())]));
            w.save().unwrap();
        }
        drop(w);
        let whole = std::fs::read(&p).unwrap();
        let block = (whole.len() - MAGIC.len()) / 5;
        for cut in 1..block {
            std::fs::write(&p, &whole[..whole.len() - cut]).unwrap();
            let (f, damaged) = read(&p).unwrap();
            assert_eq!((f.tracks[&7].samples.len(), damaged), (4, block - cut));
        }
        let mut bad = whole.clone();
        *bad.last_mut().unwrap() ^= 1;
        std::fs::write(&p, bad).unwrap();
        assert_eq!(read(&p).unwrap().0.tracks[&7].samples.len(), 4);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn never_overwrites_a_recording() {
        let p = temp("keep");
        drop(Writer::create(&p).unwrap());
        assert!(Writer::create(&p).is_err());
        std::fs::remove_file(&p).unwrap();
    }
}
