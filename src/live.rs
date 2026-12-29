//! The mission that is running, in memory, for the pages. Separate from the file on disk: pages also
//! work while nothing is recorded, and nothing here can harm a recording.
use crate::flight::{Flight, Info, Own, Pose};
use crate::screens::Keeper;
use std::collections::HashMap;

/// Other objects are kept twice a second plus their newest place, so hours of a busy server fit.
const THIN: f64 = 0.5;

#[derive(Default)]
pub struct Live {
    pub flight: Flight,
    /// Newest time from DCS.
    pub t: f64,
    /// Which mission since the program started.
    pub number: u32,
    heard: HashMap<u64, f64>,
    screens: Keeper,
}

impl Live {
    pub fn restart(&mut self) {
        *self = Self { number: self.number + 1, ..Default::default() };
    }

    pub fn info(&mut self, id: u64, i: Info) {
        let k = self.flight.tracks.entry(id).or_default();
        (k.info, k.gone) = (i, None);
    }

    pub fn pose(&mut self, t: f64, id: u64, p: Pose) {
        self.heard.insert(id, t);
        let k = self.flight.tracks.entry(id).or_default();
        k.gone = None;
        let s = &mut k.samples;
        if s.last().is_some_and(|l| l.1 == p) {
            return;
        }
        if s.last().is_some_and(|l| l.0 >= t) {
            return; // out of order
        }
        // Fast things are what the numbers come from, so the player's own aircraft stays whole.
        let own = k.info.human && self.flight.meta.get("pilot") == Some(&k.info.unit);
        if let (false, [.., before, last]) = (own, s.as_mut_slice()) {
            if last.0 - before.0 < THIN {
                *last = (t, p);
                return;
            }
        }
        s.push((t, p));
    }

    /// A whole list went out: what is missing from it is gone.
    pub fn full(&mut self, t: f64, after: f64) {
        let tracks = &mut self.flight.tracks;
        self.heard.retain(|id, last| {
            let here = *last >= t - after;
            if !here {
                tracks.entry(*id).or_default().gone = Some(*last);
            }
            here
        });
    }

    pub fn own(&mut self, o: Own) {
        self.flight.own.push(o);
    }

    pub fn event(&mut self, t: f64, name: &str, args: &[String]) {
        self.flight.events.extend(self.screens.event(t, name, args));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Event;

    #[test]
    fn thins_others_but_keeps_the_newest_place() {
        let mut l = Live::default();
        l.flight.meta.insert("pilot".into(), "Me".into());
        l.info(1, Info { human: true, unit: "Me".into(), ..Default::default() });
        l.info(2, Info::default());
        for i in 0..=100 {
            let t = i as f64 * 0.1;
            for id in [1, 2] {
                l.pose(t, id, Pose { lat: t, ..Default::default() });
            }
            l.full(t, 1.0);
        }
        let n = |id: u64| l.flight.tracks[&id].samples.len();
        assert!(n(1) == 101 && (15..=25).contains(&n(2)), "{} {}", n(1), n(2));
        assert_eq!(l.flight.tracks[&2].at(10.0).unwrap().lat, 10.0);
        assert!((l.flight.tracks[&2].at(5.03).unwrap().lat - 5.03).abs() < 0.01);
        l.pose(12.0, 1, Pose::default());
        l.full(12.0, 1.0);
        assert_eq!((l.flight.tracks[&2].gone, l.flight.tracks[&1].gone), (Some(10.0), None));
        let e = Event { t: 1.0, name: "kill".into(), args: vec![] };
        l.event(e.t, &e.name, &e.args);
        assert_eq!(l.flight.events, [e]);
    }
}
