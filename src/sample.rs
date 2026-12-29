//! A made-up 2 v 2 fight, so everything works without DCS. The same fight as in the mockup.
use crate::now::{metres, seen};
use crate::flight::{wrap, Event, Flight, Info, Own, Pose, Side, Track};

const DT: f64 = 0.1;
const END: f64 = 200.0;
const G: f64 = 9.81;
type V = [f64; 3]; // metres: east, up, north

fn add(a: V, b: V, k: f64) -> V {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn len(a: V) -> f64 {
    a.iter().map(|x| x * x).sum::<f64>().sqrt()
}
fn unit(a: V) -> V {
    add([0.0; 3], a, 1.0 / len(a).max(1e-9))
}
fn dir(heading: f64, pitch: f64) -> V {
    [heading.sin() * pitch.cos(), pitch.sin(), heading.cos() * pitch.cos()]
}

struct Plane {
    pos: V,
    heading: f64,
    pitch: f64,
    bank: f64,
    speed: f64,
    turn: f64,
    g: f64,
    alive: bool,
    down: bool,
}

struct Missile {
    id: u64,
    to: usize,
    from: usize,
    name: &'static str,
    start: f64,
    /// Stops following its target after this many seconds.
    loses: Option<f64>,
    pos: V,
    d: V,
    speed: f64,
    flying: bool,
}

/// Turn rate and climb towards another plane, `off` degrees beside it.
fn steer(a: &Plane, b: &Plane, off: f64, rate: f64, climb: f64) -> (f64, f64) {
    let d = add(b.pos, a.pos, -1.0);
    let turn = wrap(d[0].atan2(d[2]) + off.to_radians() - a.heading).to_degrees() * 0.9;
    let up = d[1].atan2(d[0].hypot(d[2])).to_degrees();
    (turn.clamp(-rate, rate), up.clamp(-climb, climb))
}

/// Turn rate (deg/s), climb (deg) and speed (m/s) each pilot wants. 0, 1 are blue, 2, 3 red.
fn wish(p: &[Plane], i: usize, t: f64) -> (f64, f64, f64) {
    let to = |b: usize, off, rate, climb, v| {
        let (w, c) = steer(&p[i], &p[b], off, rate, climb);
        (w, c, v)
    };
    let home = |rate: f64, climb| (wrap(275f64.to_radians() - p[i].heading).to_degrees().clamp(-rate, rate), climb, 270.0);
    if !p[i].alive {
        return (26.0, -55.0, 200.0);
    }
    match (i, t) {
        (0, ..46.0) => to(2, 0.0, 3.0, 3.0, 270.0),
        (0, ..64.0) => to(2, -48.0, 9.0, 4.0, 300.0),
        (0, ..92.0) => to(2, 0.0, 9.0, 8.0, 310.0),
        (0, _) if p[2].alive => to(2, 0.0, 17.0, 24.0, 235.0),
        (0, _) => home(6.0, 5.0),
        (1, ..52.0) => to(3, 0.0, 3.0, 3.0, 270.0),
        (1, ..76.0) => to(3, 50.0, 9.0, 3.0, 270.0),
        (1, ..112.0) => to(2, 14.0, 6.0, 7.0, 280.0),
        (1, _) => home(5.0, 2.0),
        (2, ..50.0) => to(0, 0.0, 3.0, 3.0, 270.0),
        (2, ..66.0) => (to(0, 88.0, 13.0, 2.0, 290.0).0, -14.0, 290.0),
        (2, ..97.0) => to(0, 0.0, 10.0, 8.0, 290.0),
        (2, _) => (10.5, (t / 7.0).sin() * 13.0 - 5.0, 225.0),
        (_, ..56.0) => to(1, 0.0, 3.0, 3.0, 270.0),
        _ => (to(1, -60.0, 11.0, 3.0, 270.0).0, -8.0, 270.0),
    }
}

fn pose(pos: V, heading: f64, pitch: f64, bank: f64) -> Pose {
    let (lat0, lon0) = (42.4f64, 42.3);
    let lat = lat0 + pos[2] / 111_320.0;
    Pose { lat, lon: lon0 + pos[0] / (111_320.0 * lat0.to_radians().cos()), alt: pos[1], heading: wrap(heading), pitch, bank: wrap(bank) }
}

pub fn flight() -> Flight {
    let names = [("Dagger 1-1", "FA-18C_hornet", Side::Blue), ("Dagger 1-2", "F-16C_50", Side::Blue), ("Bandit 1", "Su-27", Side::Red), ("Bandit 2", "MiG-29S", Side::Red)];
    let starts = [([-30e3, 7600.0, -2e3], 90.0), ([-31e3, 7200.0, 3e3], 90.0), ([30e3, 8300.0, -1e3], 270.0), ([31e3, 8000.0, 5e3], 270.0)];
    let mut f = Flight::default();
    f.meta.extend([("recorded", "2026-12-28T18:00:00+01:00"), ("mission", "Sample flight"), ("allowed", "111")].map(|(k, v)| (k.to_string(), v.to_string())));
    let mut p: Vec<Plane> = starts.iter().map(|&(pos, h)| Plane { pos, heading: f64::to_radians(h), pitch: 0.0, bank: 0.0, speed: 270.0, turn: 0.0, g: 1.0, alive: true, down: false }).collect();
    for (i, (unit, name, side)) in names.iter().enumerate() {
        let info = Info { side: *side, kind: [1, 1, 1, 0], human: i == 0, name: name.to_string(), unit: unit.to_string(), group: unit[..unit.len() - 2].to_string(), ..Default::default() };
        f.tracks.insert(i as u64 + 1, Track { info, ..Default::default() });
    }
    let mut plan = vec![(44.0, 0, 2, "AIM_120C", Some(15.0)), (47.0, 2, 0, "R-27ER", Some(13.0)), (50.0, 1, 3, "AIM_120C", None), (52.0, 3, 1, "R-77", Some(14.0))];
    let mut m: Vec<Missile> = Vec::new();
    let mut close_shot = false;
    for step in 0..=(END / DT) as usize {
        let t = step as f64 * DT;
        for i in 0..p.len() {
            if p[i].down {
                continue;
            }
            let (turn, climb, speed) = wish(&p, i, t);
            let a = &mut p[i];
            a.turn += (turn - a.turn) * 0.09;
            a.pitch += (climb.to_radians() - a.pitch) * 0.07;
            a.speed += (speed - a.speed) * 0.02;
            a.heading = wrap(a.heading + a.turn.to_radians() * DT);
            let side = a.speed * a.turn.to_radians() / G;
            a.g += (side.hypot(a.pitch.cos()) - a.g) * 0.3;
            a.bank = if a.alive { a.bank + (side.atan() - a.bank) * 0.2 } else { a.bank + 0.22 };
            a.pos = add(a.pos, dir(a.heading, a.pitch), a.speed * DT);
            let k = f.tracks.get_mut(&(i as u64 + 1)).unwrap();
            k.samples.push((t, pose(a.pos, a.heading, a.pitch, a.bank)));
            if a.pos[1] < 400.0 {
                a.down = true;
                k.gone = Some(t);
            }
            if i == 0 {
                let aoa = (1.6 + a.g * 2.3 * (270.0 / a.speed).powi(2)).to_radians();
                let mut own = |key: &str, values: Vec<f32>| f.own.push(Own { t, key: key.into(), values });
                own("self", vec![1.0]);
                own("g", vec![0.0, a.g as f32, 0.0]);
                own("aoa", vec![aoa.to_degrees() as f32]);
            }
        }
        let mut shots: Vec<_> = plan.iter().copied().filter(|s| s.0 <= t + 1e-6).collect();
        plan.retain(|s| s.0 > t + 1e-6);
        if !close_shot && t > 116.0 && p[2].alive {
            let d = add(p[2].pos, p[0].pos, -1.0);
            let ahead: f64 = unit(d).iter().zip(dir(p[0].heading, p[0].pitch)).map(|(a, b)| a * b).sum();
            if (len(d) > 1100.0 && len(d) < 4000.0 && ahead > 0.93) || t > 165.0 {
                close_shot = true;
                shots.push((t, 0, 2, "AIM_9X", None));
            }
        }
        for (_, from, to, name, loses) in shots {
            let a = &p[from];
            let id = 100 + m.len() as u64;
            // Numbered, so two of the same type can be told apart.
            let info = Info { side: names[from].2, kind: [4, 4, 7, 0], name: name.into(), unit: format!("{name} {}", id - 99), ..Default::default() };
            f.tracks.insert(id, Track { info, ..Default::default() });
            f.events.push(Event { t, name: "shot".into(), args: vec![names[from].0.into(), name.into(), names[to].0.into()] });
            m.push(Missile { id, to, from, name, start: t, loses, pos: add(a.pos, [0.0, -4.0, 0.0], 1.0), d: dir(a.heading, a.pitch), speed: a.speed, flying: true });
        }
        for k in m.iter_mut().filter(|k| k.flying) {
            let age = t - k.start;
            let target = &mut p[k.to];
            let d = add(target.pos, k.pos, -1.0);
            let guided = k.loses.is_none_or(|s| age <= s);
            k.d = if guided {
                let lead = add(target.pos, dir(target.heading, target.pitch), target.speed * len(d) / k.speed.max(300.0));
                unit(add(k.d, add(unit(add(lead, k.pos, -1.0)), k.d, -1.0), 0.12))
            } else {
                unit(add(k.d, [0.0, -0.0025, 0.0], 1.0))
            };
            k.speed = if age < 6.0 { k.speed + 115.0 * DT } else { (k.speed * 0.9982).max(300.0) };
            if k.loses.is_none() && len(d) < 260.0 {
                k.pos = target.pos;
                k.flying = false;
                target.alive = false;
                f.events.push(Event { t, name: "kill".into(), args: vec![names[k.from].0.into(), names[k.from].1.into(), String::new(), names[k.to].0.into(), names[k.to].1.into(), String::new(), k.name.into()] });
            } else {
                k.pos = add(k.pos, k.d, k.speed * DT);
                k.flying = k.pos[1] > 500.0 && age <= if k.loses.is_some() { 38.0 } else { 60.0 };
            }
            let track = f.tracks.get_mut(&k.id).unwrap();
            track.samples.push((t, pose(k.pos, k.d[0].atan2(k.d[2]), k.d[1].clamp(-1.0, 1.0).asin(), 0.0)));
            if !k.flying {
                track.gone = Some(t);
            }
        }
    }
    sensors(&mut f);
    f
}

/// What the cockpit of Dagger 1-1 would say, the way DCS sends it.
fn sensors(f: &mut Flight) {
    let mut own: Vec<Own> = Vec::new();
    for step in 0..=(END * 5.0) as usize {
        let t = step as f64 / 5.0;
        let Some(me) = f.tracks[&1].at(t) else { continue };
        let mut put = |key: &str, values: &[f64]| own.push(Own { t, key: key.into(), values: values.iter().map(|v| *v as f32).collect() });
        put("rwr", &[0.0]);
        let mut near: Option<(f64, [f64; 9])> = None;
        for id in [3u64, 4] {
            let Some(p) = f.tracks[&id].at(t) else { continue };
            let ((az, d), (back, _)) = (seen(&me, &p), seen(&p, &me));
            let fired = f.events.iter().find(|e| e.name == "shot" && e.args[0] == f.tracks[&id].info.unit && e.args[2] == "Dagger 1-1").map(|e| t - e.t);
            if back.abs() < 1.1 {
                let signal = match fired { Some(s) if (0.0..13.0).contains(&s) => 3.0, Some(s) if (-8.0..0.0).contains(&s) => 2.0, _ => 1.0 };
                put("emitter", &[id as f64, az, (1.0 - d / 70e3).max(0.05), 1.0, signal, 1.0, 1.0, 1.0, 0.0]);
            }
            let closing = match (f.tracks[&1].at(t - 0.5), f.tracks[&id].at(t - 0.5)) { (Some(a), Some(b)) => (seen(&a, &b).1 - d) * 2.0, _ => 0.0 };
            let c = [id as f64, d, closing, back.abs(), az, ((p.alt - me.alt) / d).clamp(-1.0, 1.0).asin(), 0.9, 0.0, 0.0];
            if az.abs() < 1.05 {
                put("contact", &c);
                if near.is_none_or(|n| d < n.0) {
                    near = Some((d, c));
                }
            }
        }
        if let Some((_, c)) = near.filter(|n| t > 30.0 && n.0 < 60e3) {
            put("locked", &c);
        }
        put("radar", &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.05, 0.5]);
        if step % 5 == 0 {
            let fired = |n: &str| f.events.iter().filter(|e| e.name == "shot" && e.args[0] == "Dagger 1-1" && e.args[1] == n && e.t <= t).count() as f64;
            let (m120, m9) = (fired("AIM_120C"), fired("AIM_9X"));
            put("stations", &[0.0, 578.0]);
            for (i, k, n) in [(1.0, 136.0, 1.0 - m9), (2.0, 106.0, 1.0 - m120), (3.0, 106.0, 1.0), (4.0, 106.0, 1.0), (5.0, 106.0, 1.0), (6.0, 136.0, 1.0)] {
                put("station", &[i, n, 4.0, 4.0, 7.0, k]);
            }
            let rpm = 88.0 + (t / 9.0).sin() * 6.0;
            put("engine", &[rpm, rpm - 0.8, 700.0, 692.0, 2.155, 2.155, (10800.0 - t * 9.5) / 2.20462, 0.0, 210.0, 210.0]);
            put("wind", &[-6.2, 0.0, 12.5]);
            put("snares", &[60.0 - ((t - 51.0) / 2.0).floor().clamp(0.0, 6.0), 60.0]);
            put("mech", &[0.0, 0.0, 0.0]);
        }
        put("sensors_done", &[]);
        let there = |d: f64| f.tracks[&1].at(t + d);
        if let (Some(a), Some(b)) = (there(-0.3).or(there(0.0)), there(0.3).or(there(0.0))) {
            let [n, e, u] = metres(&a, &b).map(|v| v / if there(-0.3).is_some() && there(0.3).is_some() { 0.6 } else { 0.3 });
            let v = n.hypot(e).hypot(u);
            put("speed", &[v * (-me.alt / 19000.0).exp(), v, v / (340.3 - me.alt * 0.0041).max(295.0), u]);
            put("agl", &[me.alt - 600.0 - 400.0 * (me.lon * 90.0).sin()]);
        }
        put("target", &[0.0, 0.0, 250.0, 0.0, 7600.0]);
    }
    // Where the flight was planned to go: kilometres east and north, height, action.
    let plan = [(-44.0, -6.0, 600.0, "TAKEOFF"), (-30.0, -2.0, 7600.0, "TURNPOINT"), (-12.0, -3.0, 7600.0, "TURNPOINT"), (14.0, 6.0, 7300.0, "ATTACKPOINT"), (8.0, 22.0, 5000.0, "TURNPOINT"), (-20.0, 14.0, 5000.0, "TURNPOINT"), (-44.0, -6.0, 600.0, "LANDING")];
    let (mut list, mut eta) = (Vec::new(), -56.0);
    for (i, w) in plan.iter().enumerate() {
        let before = plan[i.saturating_sub(1)];
        eta += f64::hypot(w.0 - before.0, w.1 - before.1) / 0.26;
        let p = pose([w.0 * 1000.0, w.2, w.1 * 1000.0], 0.0, 0.0, 0.0);
        list.push(format!("{i} {} {} {} 260 {eta:.0} {}", p.lat, p.lon, w.2, w.3));
    }
    let mut event = |t: f64, name: &str, args: &[&str]| f.events.push(Event { t, name: name.into(), args: args.iter().map(|a| a.to_string()).collect() });
    event(0.0, "route", &list.iter().map(String::as_str).collect::<Vec<_>>());
    for (t, n) in [(0.0, "2"), (70.0, "3"), (150.0, "4")] {
        event(t, "next_waypoint", &[n]);
    }
    for (t, master, sub, mode, thrust) in [(0.0, "NAV", "ROUTE", "FOLLOW_ROUTE", "1"), (28.0, "BVR", "TWS", "FOLLOW_ROUTE", "1"), (38.0, "BVR", "STT", "BARO_HOLD", "1"), (44.0, "BVR", "STT", "OFF", "0"), (112.0, "CAC", "HELMET", "OFF", "0"), (118.0, "CAC", "STT", "OFF", "0"), (168.0, "NAV", "ROUTE", "PITCH_BANK_HOLD", "0"), (180.0, "NAV", "ROUTE", "BARO_HOLD", "1")] {
        event(t, "mode", &[master, sub, mode, thrust]);
    }
    let pulled: Vec<(f64, f64)> = f.own.iter().filter(|o| o.key == "g").map(|o| (o.t, o.values[1] as f64)).collect();
    // Stick and rudder that fit how it flies. Pulling is above zero in the F/A-18C, checked against G.
    for step in 0..=(END * 5.0) as usize {
        let t = step as f64 / 5.0;
        let (Some(a), Some(b)) = (f.tracks[&1].at(t), f.tracks[&1].at((t - 0.4).max(0.0))) else { continue };
        let g = pulled[..pulled.partition_point(|p| p.0 <= t)].last().map_or(1.0, |p| p.1);
        let roll = (crate::flight::wrap(a.bank - b.bank) / 0.4).clamp(-2.0, 2.0) / 2.0;
        event(t, "screen", &["cockpit", &format!("BASE_SENSOR_STICK_PITCH_NORMED\t{:.3}\nBASE_SENSOR_STICK_ROLL_NORMED\t{roll:.3}\nBASE_SENSOR_RUDDER_NORMED\t{:.3}\nBASE_SENSOR_LEFT_THROTTLE_POS\t{:.2}", ((g - 1.0) / 6.0).clamp(-1.0, 1.0), roll * 0.2, 0.8 + (t / 9.0).sin() * 0.15)]);
    }
    f.events.sort_by(|a, b| a.t.total_cmp(&b.t));
    f.own.extend(own);
    f.own.sort_by(|a, b| a.t.total_cmp(&b.t));
}

#[cfg(test)]
mod tests {
    #[test]
    fn has_five_shots_and_two_kills() {
        let f = super::flight();
        let count = |n: &str| f.events.iter().filter(|e| e.name == n).count();
        assert_eq!((f.tracks.len(), count("shot"), count("kill")), (9, 5, 2));
        assert!((f.span().1 - 200.0).abs() < 1e-6);
    }
}
