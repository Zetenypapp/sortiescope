//! The messages dcs\Export.lua and dcs\SortiescopeHook.lua send. Change both sides together.
use crate::flight::{Info, Pose, Side};

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Begin,
    End,
    Time(f64),
    Info(u64, Info),
    Pose(u64, Pose),
    /// A full list of objects went out just before this.
    Full,
    /// What the server allows: own aircraft, other objects, sensors.
    Allowed([bool; 3]),
    Meta(String, String),
    Own(String, Vec<f32>),
    Warning(String),
    /// Heights of the ground in metres: which square, and its 16 by 16 points from the south west.
    Ground(i16, i16, Box<[i16; 256]>),
    Event(String, Vec<String>),
}

/// Session, packet number and messages. None if it isn't ours. A line that makes no sense is
/// skipped, the rest still counts.
pub fn parse(data: &[u8]) -> Option<(String, u64, Vec<Msg>)> {
    let s = String::from_utf8_lossy(data);
    let mut lines = s.split('\n');
    let mut head = lines.next()?.split('\t');
    if head.next()? != "S1" {
        return None;
    }
    let (session, seq) = (head.next()?.to_string(), head.next()?.parse().ok()?);
    Some((session, seq, lines.filter_map(|l| {
        let m = line(l);
        if m.is_none() {
            log::debug!(target: "dcs", "Not understood: {:?}", l.chars().take(120).collect::<String>());
        }
        m
    }).collect()))
}

fn number(s: &str) -> Option<f64> {
    s.parse().ok().filter(|v: &f64| v.is_finite())
}

fn line(s: &str) -> Option<Msg> {
    let f: Vec<&str> = s.split('\t').collect();
    let id = |i: usize| f.get(i).and_then(|s| number(s)).filter(|v| *v >= 0.0).map(|v| v as u64);
    let small = |i: usize| id(i).unwrap_or(0).min(255) as u8;
    let words = |i: usize| f.iter().skip(i).map(|s| s.to_string()).collect::<Vec<_>>();
    Some(match f[0] {
        "B" => Msg::Begin,
        "Z" => Msg::End,
        "F" => Msg::Full,
        "T" => Msg::Time(number(f.get(1)?)?),
        "I" if f.len() == 12 => Msg::Info(id(1)?, Info {
            side: match f[2] { "1" => Side::Red, "2" => Side::Blue, _ => Side::Neutral },
            kind: [small(3), small(4), small(5), small(6)],
            country: id(7).unwrap_or(0) as u16,
            human: f[8] == "1",
            name: f[9].into(),
            unit: f[10].into(),
            group: f[11].into(),
        }),
        "P" if f.len() == 8 => {
            let n = |i: usize| number(f[i]);
            let (lat, lon) = (n(2)?, n(3)?);
            if lat.abs() > 90.0 || lon.abs() > 180.0 {
                return None;
            }
            Msg::Pose(id(1)?, Pose { lat, lon, alt: n(4)?, heading: n(5).unwrap_or(0.0), pitch: n(6).unwrap_or(0.0), bank: n(7).unwrap_or(0.0) })
        }
        "A" if f.len() == 4 => Msg::Allowed([f[1] == "1", f[2] == "1", f[3] == "1"]),
        "M" if f.len() == 3 => Msg::Meta(f[1].into(), f[2].into()),
        "K" if f.len() >= 2 => Msg::Own(f[1].into(), f[2..].iter().map(|s| number(s).map_or(f32::NAN, |v| v as f32)).collect()),
        "G" if f.len() == 4 => {
            let all: Vec<i16> = f[3].split(' ').filter_map(|h| h.parse().ok()).collect();
            Msg::Ground(f[1].parse().ok()?, f[2].parse().ok()?, Box::new(all.try_into().ok()?))
        }
        "W" if f.len() == 2 => Msg::Warning(f[1].into()),
        "E" if f.len() >= 2 => Msg::Event(f[1].into(), words(2)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_packet_and_skips_rubbish() {
        let p = "S1\t17\t3\nT\t12.5\nI\t16777985\t2\t1\t1\t1\t280\t2\t1\tFA-18C_hornet\tDagger 1-1\tDagger\nP\t16777985\t42.1\t41.7\t7600.5\t1.57\t0\t-0.2\nP\t5\tx\t0\t0\t0\t0\t0\nK\tg\t0\t\t1.2\n???\nE\tkill\tMe\tF-16C";
        let (session, seq, m) = parse(p.as_bytes()).unwrap();
        assert_eq!((session.as_str(), seq, m.len()), ("17", 3, 5));
        assert!(matches!(&m[1], Msg::Info(16777985, i) if i.side == Side::Blue && i.human && i.kind == [1, 1, 1, 255] && i.unit == "Dagger 1-1"));
        assert!(matches!(&m[2], Msg::Pose(_, p) if p.alt == 7600.5 && p.bank == -0.2));
        assert!(matches!(&m[3], Msg::Own(k, v) if k == "g" && v[1].is_nan() && v[2] == 1.2));
        assert_eq!(m[4], Msg::Event("kill".into(), vec!["Me".into(), "F-16C".into()]));
        let square = |n: usize| parse(format!("S1\t1\t1\nG\t630\t-3\t{}", vec!["-28"; n].join(" ")).as_bytes()).unwrap().2;
        assert!(square(255).is_empty() && square(256) == [Msg::Ground(630, -3, Box::new([-28; 256]))]);
        assert!(parse(b"hello").is_none() && parse(&[0xff, 0x00]).is_none());
    }
}
