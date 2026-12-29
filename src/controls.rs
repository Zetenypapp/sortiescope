//! What the hands and feet did: stick, rudder and throttle.
use crate::flight::Flight;

/// All from -1 to 1, the throttle from 0 to 1. Pulling and right are above zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands {
    pub t: f64,
    pub pull: f64,
    pub roll: f64,
    pub rudder: f64,
    pub throttle: f64,
}

/// Every change between two moments, beginning with how it was at the first. Empty: not in this recording.
pub fn window(f: &Flight, from: f64, to: f64) -> Vec<Hands> {
    let (a, b) = (f.events.partition_point(|e| e.t <= from), f.events.partition_point(|e| e.t <= to));
    let cockpit = |e: &&crate::flight::Event| e.name == "screen" && e.args.first().is_some_and(|n| n == "cockpit");
    let mut now = Hands::default();
    let mut had = false;
    let mut read = |now: &mut Hands, text: &str| {
        let mut any = false;
        for (k, v) in text.split('\n').filter_map(|l| l.split_once('\t')) {
            let part = match k {
                "BASE_SENSOR_STICK_PITCH_NORMED" => &mut now.pull,
                "BASE_SENSOR_STICK_ROLL_NORMED" => &mut now.roll,
                "BASE_SENSOR_RUDDER_NORMED" => &mut now.rudder,
                "BASE_SENSOR_LEFT_THROTTLE_POS" => &mut now.throttle,
                _ => continue,
            };
            if let Some(v) = v.parse::<f64>().ok().filter(|v| v.is_finite()) {
                (*part, any) = (v, true);
            }
        }
        had |= any;
        any
    };
    // Only changes are kept, so each one can be a while back.
    for e in f.events[f.events[..a].partition_point(|e| e.t < from - 60.0)..a].iter().filter(cockpit) {
        read(&mut now, e.args.get(1).map_or("", |s| s));
    }
    let mut out = vec![Hands { t: from, ..now }];
    for e in f.events[a..b].iter().filter(cockpit) {
        if read(&mut now, e.args.get(1).map_or("", |s| s)) {
            out.push(Hands { t: e.t, ..now });
        }
    }
    if had { out } else { vec![] }
}

/// How often a movement of at least a quarter of the way turned round, a minute.
pub fn jerks(list: &[Hands], what: fn(&Hands) -> f64) -> f64 {
    let (Some(a), Some(b)) = (list.first(), list.last()) else { return 0.0 };
    let (mut low, mut high, mut up, mut n) = (what(a), what(a), None, 0);
    for v in list.iter().map(what) {
        (low, high) = (low.min(v), high.max(v));
        if v - low > 0.25 && up != Some(true) {
            n += up.is_some() as u32;
            (up, high) = (Some(true), v);
        } else if high - v > 0.25 && up != Some(false) {
            n += up.is_some() as u32;
            (up, low) = (Some(false), v);
        }
        if up == Some(true) { low = high } else if up == Some(false) { high = low }
    }
    n as f64 / ((b.t - a.t) / 60.0).max(1.0 / 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_turns_not_small_shakes() {
        let line = |v: &[f64]| v.iter().enumerate().map(|(i, v)| Hands { t: i as f64 * 60.0 / (v.abs().max(1.0) * 6.0), pull: *v, ..Default::default() }).collect::<Vec<_>>();
        let l = line(&[0.0, 0.5, 1.0, 0.5, 0.0, 0.6, 0.0]);
        assert_eq!(jerks(&l, |h| h.pull), 3.0);
        assert_eq!(jerks(&line(&[0.0, 0.1, 0.0, 0.1, 0.0, 0.1, 0.0]), |h| h.pull), 0.0);
    }

    #[test]
    fn reads_the_sample() {
        let f = crate::sample::flight();
        let l = window(&f, 40.0, 100.0);
        assert!(l.len() > 100 && l[0].t == 40.0 && l.iter().any(|h| h.pull > 0.3) && l.iter().all(|h| h.pull.abs() <= 1.0 && h.throttle > 0.0), "{} {:?}", l.len(), &l[..3.min(l.len())]);
        assert!(window(&crate::flight::Flight::default(), 0.0, 10.0).is_empty());
    }
}
