//! Everything the cockpit pages show, worked out for one moment of a flight.
use crate::flight::{wrap, Flight, Own, Pose, Side, Track};
use crate::library::plain;
use crate::screens::{Page, Screens};
use std::collections::{HashMap, HashSet};

pub const NM: f64 = 1852.0;
pub const KT: f64 = 0.514444;
/// Cockpit values that stood still this long come from something that is switched off.
const STALE: f64 = 5.0;

/// Radar warning codes: DCS F-15C manual, tables on pages 81-82, and what the F/A-18C showed on real
/// flights. a = aircraft, g = ground, s = ship.
pub const CODES: [(&str, &str, char, &str); 48] = [
    ("11", "Buk", 'g', "SA-11, launcher"), ("SD", "Buk search", 'g', "SA-11 Snow Drift, search radar"), ("6", "Kub", 'g', "SA-6"), ("8", "Osa", 'g', "SA-8"), ("10", "S-300", 'g', "SA-10, tracking radar"),
    ("BB", "S-300 search", 'g', "SA-10 Big Bird, search radar"), ("CS", "S-300 low search", 'g', "SA-10 Clam Shell, search radar"), ("13", "Strela-10", 'g', "SA-13"), ("15", "Tor", 'g', "SA-15"),
    ("LB", "S-125", 'g', "SA-3 Low Blow, tracking radar"), ("FF", "S-125 search", 'g', "SA-3 Flat Face, search radar"), ("S6", "Tunguska", 'g', "2S6, guns and missiles"), ("23", "Shilka", 'g', "ZSU-23-4, guns"),
    ("DE", "Dog Ear", 'g', "Search radar for short range defences"), ("P", "Patriot", 'g', "Search and tracking radar"), ("H", "Hawk", 'g', "Tracking radar"), ("HA", "Hawk search", 'g', "Search radar"),
    ("RO", "Roland", 'g', "Tracking radar"), ("GR", "Roland search", 'g', "Giraffe, search radar"), ("GP", "Gepard", 'g', "Guns"), ("VU", "Vulcan", 'g', "M163, guns"), ("S", "Search radar", 'g', "As the F/A-18C shows it"),
    ("M", "Active missile", 'a', "A missile using its own radar"), ("29", "MiG-29, Su-27", 'a', "Also Su-33"), ("30", "Su-30", 'a', "Aircraft"), ("31", "MiG-31", 'a', "Aircraft"), ("25", "MiG-25", 'a', "Aircraft"), ("23", "MiG-23", 'a', "Aircraft"),
    ("50", "A-50", 'a', "Radar plane"), ("E2", "E-2C", 'a', "Radar plane"), ("E3", "E-3", 'a', "Radar plane"), ("F4", "F-4E", 'a', "Aircraft"), ("14", "F-14", 'a', "Aircraft"), ("15", "F-15", 'a', "Aircraft"), ("16", "F-16C", 'a', "Aircraft"),
    ("18", "F/A-18C", 'a', "Aircraft"), ("21", "MiG-21", 'a', "Aircraft"), ("19", "MiG-19", 'a', "Aircraft"), ("M2", "Mirage 2000", 'a', "Aircraft"), ("F5", "F-5E", 'a', "Aircraft"),
    ("49", "Ship radar", 's', "As the F/A-18C shows it"), ("T2", "Moskva", 's', "Slava class cruiser"), ("SW", "Kuznetsov", 's', "Aircraft carrier"), ("HP", "Albatros", 's', "Grisha V class frigate"),
    ("TP", "Rezky or Neustrashimy", 's', "Frigates"), ("SS", "Carl Vinson", 's', "Aircraft carrier, Sea Sparrow"), ("SM", "Ticonderoga or Perry", 's', "Standard missile"), ("PS", "Patriot search", 'g', "Search radar"),
];

/// The code a radar shows as, from the DCS name of what carries it.
pub(crate) fn code_of(name: &str) -> String {
    let n = name.to_uppercase();
    let table = [
        ("FA-18", "18"), ("F-16", "16"), ("F-15", "15"), ("F-14", "14"), ("F-4E", "F4"), ("F-5", "F5"), ("E-3", "E3"), ("E-2", "E2"), ("A-50", "50"), ("MIG-29", "29"), ("SU-27", "29"), ("SU-33", "29"), ("J-11", "29"), ("SU-30", "30"),
        ("MIG-31", "31"), ("MIG-25", "25"), ("MIG-23", "23"), ("MIG-21", "21"), ("MIG-19", "19"), ("M-2000", "M2"), ("BUK SR", "SD"), ("BUK", "11"), ("KUB", "6"), ("OSA", "8"), ("40B6MD", "CS"), ("64H6E", "BB"), ("S-300", "10"), ("TOR", "15"),
        ("STRELA-10", "13"), ("SNR S-125", "LB"), ("P-19", "FF"), ("2S6", "S6"), ("SHILKA", "23"), ("DOG EAR", "DE"), ("PATRIOT", "P"), ("HAWK SR", "HA"), ("HAWK", "H"), ("ROLAND", "RO"), ("GEPARD", "GP"), ("VULCAN", "VU"), ("MOSCOW", "T2"),
        ("KUZNECOW", "SW"), ("ALBATROS", "HP"), ("REZKY", "TP"), ("NEUSTRASH", "TP"), ("VINSON", "SS"), ("TICONDEROG", "SM"), ("PERRY", "SM"),
    ];
    table.iter().find(|(p, _)| n.contains(p)).map_or_else(|| n.chars().filter(|c| c.is_alphanumeric()).take(2).collect(), |x| x.1.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Launch,
    Lock,
    Scan,
}

#[derive(Clone, Debug)]
pub struct Threat {
    pub code: String,
    /// a, g or s, see `CODES`.
    pub place: char,
    /// From the nose, clockwise. None: this aircraft doesn't say.
    pub az: Option<f64>,
    /// Signal strength, 0 to 1, when known.
    pub power: Option<f64>,
    pub kind: Kind,
    pub friend: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Contact {
    /// Empty: can't tell which one it is.
    pub name: String,
    pub side: Option<Side>,
    pub az: f64,
    pub range: f64,
    pub alt: Option<f64>,
    /// Metres a second, coming closer is positive.
    pub closure: Option<f64>,
    /// Its heading, seen from ours.
    pub turn: Option<f64>,
    /// 0 is its nose on you, 180 its tail.
    pub aspect: Option<f64>,
    pub locked: bool,
    /// From the datalink, not from the own radar.
    pub link: bool,
    /// Where it was 2, 4 ... 12 seconds ago: bearing and range.
    pub past: Vec<(f64, f64)>,
}

/// What the loaded missile can reach, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub min: f64,
    pub sure: f64,
    pub max: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Now {
    pub t: f64,
    pub me: Option<Pose>,
    pub plane: String,
    pub side: Option<Side>,
    pub threats: Vec<Threat>,
    /// Whether anything about radar warning was ever said.
    pub rwr_on: bool,
    pub contacts: Vec<Contact>,
    pub scale: Option<f64>,
    pub radar_mode: String,
    pub weapon: String,
    pub reach: Option<Reach>,
    pub missile_in: Option<f64>,
    /// Name and count, from one wing tip to the other.
    pub stations: Vec<(String, u32)>,
    pub gun: Option<u32>,
    pub rpm: [Option<f64>; 2],
    /// All fuel in pounds, the part of it that is inside, and the bingo set in the cockpit.
    pub fuel: Option<f64>,
    pub inner: Option<f64>,
    pub bingo: Option<f64>,
    pub chaff: Option<u32>,
    pub flares: Option<u32>,
    pub gear: Option<f64>,
    pub flaps: Option<f64>,
    pub brake: Option<f64>,
    pub cautions: Vec<String>,
    /// DCS names of what is broken or warning.
    pub failed: Vec<String>,
    /// The left, right and middle screens, as text.
    pub screens: [Page; 3],
}

impl Now {
    pub fn locked(&self) -> Option<&Contact> {
        self.contacts.iter().find(|c| c.locked)
    }
}

pub(crate) fn metres(a: &Pose, b: &Pose) -> [f64; 3] {
    [(b.lat - a.lat) * 111_200.0, (b.lon - a.lon) * 111_320.0 * a.lat.to_radians().cos(), b.alt - a.alt]
}
/// Bearing from a's nose, distance.
pub(crate) fn seen(a: &Pose, b: &Pose) -> (f64, f64) {
    let [n, e, u] = metres(a, b);
    (wrap(e.atan2(n) - a.heading), n.hypot(e).hypot(u))
}

/// The player's aircraft at a time. An imported file doesn't say, so there it is the first human one.
pub fn own_at(f: &Flight, t: f64) -> Option<(u64, &Track)> {
    let here = || f.tracks.iter().filter(|(_, k)| k.info.is_aircraft() && k.at(t).is_some());
    let end = f.own.partition_point(|o| o.t <= t);
    let id = f.own[..end].iter().rev().take_while(|o| o.t > t - STALE).find(|o| o.key == "self").and_then(|o| o.values.first());
    match id {
        // The number is too long for the small number it is kept in, so take the nearest one.
        Some(&n) => here().min_by(|a, b| (*a.0 as f64 - n as f64).abs().total_cmp(&(*b.0 as f64 - n as f64).abs())),
        None if f.meta.contains_key("allowed") => None,
        None => here().find(|(_, k)| k.info.human).or_else(|| here().next()),
    }.map(|(id, k)| (*id, k))
}

/// Which aircraft the numbers of a radar lock fit. None when nothing fits, or two fit about as well.
fn locked_one<'a>(f: &'a Flight, own: u64, me: &Track, t: f64, range: f64, closing: Option<f64>, bearing: Option<f64>) -> Option<&'a Track> {
    let m = me.at(t)?;
    let mut fits: Vec<_> = f.tracks.iter().filter(|(id, k)| **id != own && k.info.is_aircraft()).filter_map(|(_, k)| {
        let (az, d) = seen(&m, &k.at(t)?);
        let mut off = vec![(d - range).abs() / (150.0 + range * 0.02)];
        if let (Some(want), Some(a), Some(b)) = (closing, me.at(t - 1.0), k.at(t - 1.0)) {
            off.push((seen(&a, &b).1 - d - want).abs() / 25.0);
        }
        off.extend(bearing.map(|b| wrap(b - az).abs().to_degrees() / 4.0));
        (az.abs() < 1.3).then(|| (off.iter().sum::<f64>() / off.len() as f64, k))
    }).collect();
    fits.sort_by(|a, b| a.0.total_cmp(&b.0));
    match fits.as_slice() {
        [a, rest @ ..] if a.0 < 1.5 && rest.first().is_none_or(|b| b.0 > a.0 + 1.0) => Some(a.1),
        _ => None,
    }
}

pub(crate) fn contact(me: &Track, t: f64, k: &Track) -> Option<Contact> {
    let (m, p) = (&me.at(t)?, &k.at(t)?);
    let (az, range) = seen(m, p);
    let then = |s: f64| Some(seen(&me.at(t - s)?, &k.at(t - s)?));
    Some(Contact {
        name: plain(&k.info.name), side: Some(k.info.side), az, range, alt: Some(p.alt),
        closure: then(1.0).map(|b| b.1 - range),
        turn: Some(wrap(p.heading - m.heading)),
        aspect: Some(seen(p, m).0.abs()),
        past: (1..7).filter_map(|i| then(i as f64 * 2.0)).collect(),
        ..Default::default()
    })
}

/// Names for what hangs under the wings: DCS types from Scripts\Database\wsTypes.lua.
fn weapon(f: &Flight, k: [u8; 4], kind: [f32; 4]) -> String {
    let long = kind[3] as u32;
    if kind[0] == 1.0 && kind[1] == 3.0 && kind[2] == 43.0 {
        return "Fuel tank".into();
    }
    let known = match (k[0], k[1], long) {
        (4, 4, 21) => "AIM-7", (4, 4, 22) => "AIM-9M", (4, 4, 23) => "AIM-54", (4, 4, 24) => "AIM-120B", (4, 4, 106) => "AIM-120C", (4, 4, 135) => "AIM-9P", (4, 4, 136) => "AIM-9X",
        (4, 4, 13) => "R-27R", (4, 4, 14) => "R-27ER", (4, 4, 15) => "R-27T", (4, 4, 16) => "R-27ET", (4, 4, 18) => "R-73", (4, 4, 19) => "R-77", (4, 4, 10) => "R-60", (4, 4, 65) => "AGM-88",
        (4, 5, 31) => "Mk-82", (4, 5, 32) => "Mk-83", (4, 5, 33) => "Mk-84", (4, 5, 36) => "GBU-10", (4, 5, 38) => "GBU-12", (4, 5, 39) => "GBU-16", (4, 5, 85) => "GBU-31", (4, 5, 86) => "GBU-38",
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    let fired = f.tracks.values().find(|t| t.info.is_weapon() && t.info.kind == k && long < 256).map(|t| t.info.name.replace('_', "-"));
    fired.unwrap_or_else(|| match (k[0], k[1]) { (4, 4) => "Missile", (4, 5) => "Bomb", (4, 7) => "Rockets", _ => "Pod" }.into())
}

fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(s.len());
    s[..end].parse().ok()
}

/// DCS says 0 for a second engine that isn't there.
pub(crate) fn one_engine(plane: &str) -> bool {
    ["F-16", "M-2000", "JF-17", "AJS37", "MiG-21", "A-4", "AV8", "Mirage"].iter().any(|p| plane.starts_with(p))
}

/// `screens` is moved to `t`; keep it between calls, that makes the next one fast.
pub fn now(f: &Flight, screens: &mut Screens, t: f64) -> Now {
    screens.go(f, t);
    screens.from = crate::screens::since(&crate::screens::jets(f), t);
    let mut now = Now { t, ..Default::default() };
    let end = f.own.partition_point(|o| o.t <= t);
    let recent: Vec<&Own> = f.own[..end].iter().rev().take_while(|o| o.t > t - 3.0).collect();
    let mut last: HashMap<&str, &Own> = HashMap::new();
    for o in &recent {
        last.entry(o.key.as_str()).or_insert(o);
    }
    let get = |key: &str, i: usize| last.get(key).and_then(|o| o.values.get(i)).filter(|v| v.is_finite()).map(|v| *v as f64);
    let own = own_at(f, t);
    let Some((id, me)) = own else { return now };
    let Some(m) = me.at(t) else { return now };
    (now.me, now.plane, now.side) = (Some(m), plain(&me.info.name), Some(me.info.side));
    let blank = Page::new();
    let page = |n: &str| screens.page(n).unwrap_or(&blank);
    // The F-16C numbers its screens in its own way: two MFDs and the DED.
    let viper = now.plane.starts_with("F-16");
    let (hud, cockpit, warner, ifei) = (page("1"), page("cockpit"), if viper { &blank } else { page("7") }, if viper { &blank } else { page("5") });
    let ddi = if viper { [page("4"), page("5"), page("6")] } else { [page("2"), page("3"), page("4")] };
    now.screens = ddi.map(Page::clone);
    let shown = |key: &str| ddi.iter().find_map(|p| p.get(key));
    let dial = |key: &str| cockpit.get(key).and_then(|v| v.parse::<f64>().ok());
    let fresh = |key: &str| screens.changed(key) > t - STALE;

    // Radar warning, Flaming Cliffs aircraft.
    let round = last.get("sensors_done").map(|o| o.t);
    let of = |key: &'static str| recent.iter().filter(move |o| o.key == key && Some(o.t) == round);
    let by_id = |n: f32| f.tracks.iter().map(|(id, k)| ((*id as f64 - n as f64).abs(), k)).filter(|x| x.0 <= 2.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
    for o in of("emitter") {
        let v = |i: usize| o.values.get(i).copied().unwrap_or(f32::NAN);
        let who = by_id(v(0));
        now.threats.push(Threat {
            code: if v(5) == 4.0 { "M".into() } else { who.map_or("?".into(), |k| code_of(&k.info.name)) },
            place: match v(5) as u8 { 2 => 'g', 3 => 's', _ => 'a' },
            az: Some(v(1) as f64).filter(|a| a.is_finite()).map(wrap),
            power: Some(v(2) as f64).filter(|p| p.is_finite()),
            kind: match v(4) as u8 { 3 => Kind::Launch, 2 => Kind::Lock, _ => Kind::Scan },
            friend: who.is_some_and(|k| k.info.side == me.info.side),
        });
    }
    // Radar warning, F/A-18C: directions come with the helmet display, the rest only as codes.
    let mut marks: Vec<String> = Vec::new();
    for (p, name) in [(warner, "RWR"), (hud, "HUD_EW")] {
        marks.extend((0..16).filter(|n| p.contains_key(&format!("{name}_SpecialSymbolsStt{n}"))).filter_map(|n| p.get(&format!("{name}_ThreatSymbol{n}")).cloned()));
    }
    let mut left: Vec<String> = (0..16).filter_map(|n| warner.get(&format!("RWR_ThreatSymbol{n}"))).filter(|c| !c.is_empty()).cloned().collect();
    let place = |code: &str| CODES.iter().find(|c| c.0 == code).map_or('a', |c| c.2);
    let mut add = |code: String, az: Option<f64>, level: f64, now: &mut Now| {
        let mark = marks.iter().position(|m| *m == code);
        mark.map(|i| marks.swap_remove(i));
        let kind = if code == "M" { Kind::Launch } else if mark.is_some() || level >= 2.0 { Kind::Lock } else { Kind::Scan };
        // Whose it is: the nearest aircraft of that type in that direction.
        let whose = az.and_then(|az| f.tracks.iter().filter(|(i, k)| **i != id && k.info.is_aircraft() && code_of(&k.info.name) == code).filter_map(|(_, k)| Some((seen(&m, &k.at(t)?), k.info.side))).filter(|x| wrap(x.0 .0 - az).abs() < 0.15).min_by(|a, b| a.0 .1.total_cmp(&b.0 .1)));
        now.threats.push(Threat { place: place(&code), code, az, power: None, kind, friend: whose.is_some_and(|w| w.1 == me.info.side) });
    };
    if (1..=6).any(|i| fresh(&format!("HMD_IN_RWR_THREAT_AZIMUTH_{i}"))) {
        for i in 1..=6 {
            let v = |k: &str| dial(&format!("HMD_IN_RWR_THREAT_{k}_{i}"));
            let code: String = [v("SYMBOL_1"), v("SYMBOL_2")].into_iter().flatten().filter_map(|c| char::from_u32(c as u32)).filter(|c| c.is_ascii_alphanumeric()).collect();
            if v("VALID") != Some(1.0) || code.is_empty() {
                continue;
            }
            if let Some(k) = left.iter().position(|c| *c == code) {
                left.remove(k);
            }
            // DCS counts this one the other way round.
            add(code, v("AZIMUTH").map(|a| wrap(-a)), v("LEVEL").unwrap_or(0.0), &mut now);
        }
    }
    left.into_iter().for_each(|code| add(code, None, 0.0, &mut now));
    // Radar warning, F-16C: codes and what is drawn around them, no directions.
    let azimuth = page("17");
    for n in (1..=16).filter(|_| viper) {
        let has = |k: &str| azimuth.get(&format!("{k}{n}")).or_else(|| azimuth.get(&format!("Enlarged{k}{n}")));
        let Some(code) = has("ThreatSymbol").filter(|c| !c.is_empty()).cloned() else { continue };
        let kind = if code == "M" || has("LaunchSymbol").is_some() { Kind::Launch } else { Kind::Scan };
        now.threats.push(Threat { place: if has("AirborneSymbol").is_some() { 'a' } else { place(&code) }, code, az: None, power: None, kind, friend: false });
    }
    now.rwr_on = !now.threats.is_empty() || !warner.is_empty() || !azimuth.is_empty() || get("rwr", 0).is_some() && hud.is_empty();
    now.threats.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.power.unwrap_or(0.0).total_cmp(&a.power.unwrap_or(0.0))));

    // Radar, Flaming Cliffs aircraft.
    let locks: HashSet<u64> = of("locked").filter_map(|o| o.values.first()).map(|v| *v as u64).collect();
    let mut had = HashSet::new();
    for o in of("locked").chain(of("contact")) {
        let v = |i: usize| o.values.get(i).map(|v| *v as f64).filter(|v| v.is_finite());
        let (Some(n), Some(range)) = (v(0), v(1)) else { continue };
        if !had.insert(n as u64) {
            continue;
        }
        let mut c = by_id(n as f32).and_then(|k| contact(me, t, k)).unwrap_or_default();
        (c.range, c.closure, c.locked) = (range, v(2), locks.contains(&(n as u64)));
        c.az = v(4).unwrap_or(c.az);
        now.contacts.push(c);
    }
    // Radar, F/A-18C: only the locked target, as numbers.
    let text = hud.get("HUD_AA_targetRange_FLOOD").filter(|_| !hud.keys().any(|k| k.starts_with("MEM_RMEM")));
    let range = text.and_then(|s| Some(number(s)? * if s.ends_with("FT") { 0.3048 } else { NM }));
    if let Some(range) = range {
        let closing = hud.get("HUD_AA_targetRangeRate").and_then(|s| number(s)).map(|v| v * KT);
        // "BRA  84°/13.4": bearing by the compass, whose error the heading on the same page gives.
        let compass = shown("AC_heading").and_then(|s| number(s)).map(|h| wrap(m.heading - h.to_radians()));
        let bearing = shown("BullseyeBRAData").and_then(|s| s.strip_prefix("BRA")?.split_once('/')).and_then(|(b, r)| Some((number(b)?, number(r)? * NM))).filter(|(_, r)| (r - range).abs() < NM).zip(compass).map(|((b, _), c)| wrap(b.to_radians() + c - m.heading));
        let who = locked_one(f, id, me, t, range - closing.unwrap_or(0.0) * (t - screens.read("1")).clamp(0.0, 5.0), closing, bearing);
        let mut c = who.and_then(|k| contact(me, t, k)).unwrap_or(Contact { az: bearing.unwrap_or(0.0), ..Default::default() });
        (c.range, c.closure, c.locked) = (range, closing.or(c.closure), true);
        now.contacts.push(c);
        // The helmet keeps old numbers after a lock ends, so they have to agree with the HUD.
        if dial("HMD_IN_AA_TARGET_RANGE").is_some_and(|r| (r * NM - range).abs() < 0.6 * NM) {
            now.reach = Some(Reach { min: dial("HMD_IN_AA_MSL_RMIN").unwrap_or(0.0), sure: dial("HMD_IN_AA_MSL_RNE").unwrap_or(0.0), max: dial("HMD_IN_AA_MSL_RMAX").unwrap_or(0.0) }).filter(|r| r.max > 0.0);
        }
    }
    for i in 1..=7 {
        let k = |n: &str| format!("HMD_IN_DL_{n}_{i}");
        let side = match dial(&k("OFFBOARD_HAFU")) { Some(2.0) => Side::Blue, Some(3.0) => Side::Red, _ => continue };
        let (Some(az), Some(range)) = (dial(&k("AZIMUTH")), dial(&k("RANGE")).map(|r| r * NM)) else { continue };
        if !fresh(&k("AZIMUTH")) && !fresh(&k("RANGE")) {
            continue;
        }
        let who = f.tracks.iter().filter(|(n, k)| **n != id && k.info.is_aircraft()).filter_map(|(_, k)| Some((k, k.at(t)?))).filter(|(_, p)| { let s = seen(&m, p); wrap(s.0 - az).abs() < 0.06 && (s.1 - range).abs() < 1500.0 }).min_by(|a, b| (seen(&m, &a.1).1 - range).abs().total_cmp(&(seen(&m, &b.1).1 - range).abs()));
        let name = cockpit.get(&format!("HMD_STR_DL_UNIT_TYPE_STR_{i}")).map_or("", |s| s.trim_matches(['"', ' ']));
        let mut c = who.and_then(|(k, _)| contact(me, t, k)).unwrap_or(Contact { name: if name == "UKN" { String::new() } else { name.into() }, ..Default::default() });
        // HAFU says friend or foe as seen from the own side.
        let foe = side == Side::Red;
        c.side = Some(if foe == (me.info.side == Side::Red) { Side::Blue } else { Side::Red });
        (c.az, c.range, c.link) = (az, range, true);
        if !now.contacts.iter().any(|o| o.locked && wrap(o.az - c.az).abs() < 0.05 && (o.range - c.range).abs() < 1500.0) {
            now.contacts.push(c);
        }
    }
    now.scale = get("radar", 8).filter(|s| *s > 0.0).or_else(|| Some(number(shown("RadarRange_VS_scaleMax").or_else(|| ddi.iter().find(|p| viper && p.keys().any(|k| k.starts_with("FCR_")))?.get("Range_Scale_Value"))?)? * NM));
    now.radar_mode = shown("Radar_mode").cloned().unwrap_or_default();
    now.missile_in = shown("MissileTTG1").and_then(|s| number(s)).or(hud.get("TOF_TTG_VAL").and_then(|s| number(s))).filter(|s| *s > 0.0);
    now.weapon = hud.get("AA_Weapon_type").map_or(String::new(), |w| match w.as_str() { "AC" => "AIM-120C", "AB" => "AIM-120B", "9X" => "AIM-9X", "9M" => "AIM-9M", "7M" | "MH" => "AIM-7", w => w }.into());

    // Weapons and the aircraft itself.
    let at = last.get("stations").map(|o| o.t);
    let mut stations: Vec<_> = recent.iter().filter(|o| o.key == "station" && Some(o.t) == at && o.values.len() >= 6).map(|o| (o.values[0] as i32, o)).collect();
    stations.sort_by_key(|s| s.0);
    now.stations = stations.iter().map(|(_, o)| {
        let v = &o.values;
        (weapon(f, [v[2] as u8, v[3] as u8, v[4] as u8, v[5] as u8], [v[2], v[3], v[4], v[5]]), if v[1].is_finite() { v[1] as u32 } else { 0 })
    }).collect();
    now.gun = get("stations", 1).map(|v| v as u32);
    now.rpm = [get("engine", 0), get("engine", 1).filter(|_| !one_engine(&now.plane))];
    // DCS gives kilograms for some aircraft and a share of the tank for others.
    now.fuel = ifei.get("txt_FUEL_UP").and_then(|s| number(s)).or(dial("BASE_SENSOR_FUEL_TOTAL").filter(|k| *k > 0.0).map(|k| k * 2.20462)).or_else(|| crate::fuel::from_engine(&now.plane, get("engine", 6), get("engine", 7)));
    // The rest of the Hornet's fuel display: what is inside, and the bingo that was set.
    let shown = |k: &str| ifei.get(k).and_then(|s| number(s));
    (now.inner, now.bingo) = (shown("txt_FUEL_DOWN").or_else(|| get("engine", 7).and_then(|o| Some((now.fuel? - o.max(0.0) * crate::fuel::LB).max(0.0)))), shown("txt_BINGO").filter(|b| *b > 0.0));
    (now.chaff, now.flares) = (get("snares", 0).map(|v| v as u32), get("snares", 1).map(|v| v as u32));
    (now.gear, now.flaps, now.brake) = (get("mech", 0), get("mech", 1), get("mech", 2));
    let mut cautions: Vec<String> = now.screens.iter().flat_map(|p| p.iter()).filter(|(k, v)| k.starts_with("Caution_") && !v.is_empty()).map(|(_, v)| v.clone()).collect();
    cautions.sort();
    cautions.dedup();
    now.cautions = cautions;
    let mut told = f.events[..f.events.partition_point(|e| e.t <= t)].iter().rev().filter(|e| e.name == "failed" || e.name == "warning");
    now.failed = match told.next() {
        Some(e) if e.name == "failed" => e.args.clone(),
        // Older recordings only have the start of each.
        Some(e) => std::iter::once(e).chain(told).filter(|e| me.samples.first().is_some_and(|s| s.0 <= e.t)).flat_map(|e| e.args.clone()).collect(),
        None => vec![],
    };
    now
}

/// One line on the timeline.
#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub side: Side,
    pub from: f64,
    pub to: f64,
    pub shots: Vec<f64>,
    /// When it was shot down.
    pub lost: Option<f64>,
}

/// The player's aircraft first, then up to three that mattered most to it.
pub fn rows(f: &Flight) -> Vec<Row> {
    let hits = f.hits();
    let (from, to) = f.span();
    let pilot = f.meta.get("pilot").map(String::as_str).unwrap_or("");
    let first = own_at(f, to).or_else(|| (0..20).rev().find_map(|i| own_at(f, from + (to - from) * i as f64 / 20.0))).map(|o| o.0);
    let mine = |id: u64, k: &Track| k.info.is_aircraft() && (Some(id) == first || !pilot.is_empty() && k.info.human && k.info.unit == pilot);
    let own: Vec<u64> = f.tracks.iter().filter(|(id, k)| mine(**id, k)).map(|(id, _)| *id).collect();
    let mut others: Vec<u64> = hits.iter().filter(|h| own.contains(&h.0)).map(|h| h.2).chain(hits.iter().filter(|h| own.contains(&h.2)).map(|h| h.0)).filter(|id| !own.contains(id)).collect();
    // DCS names people, not numbers.
    let kills = || f.events.iter().filter(|e| e.name == "kill" && e.args.len() > 4);
    others.extend(kills().filter(|e| e.args[0] == pilot).filter_map(|e| f.tracks.iter().find(|(_, k)| k.info.is_aircraft() && (k.info.unit == e.args[3] && !e.args[3].is_empty() || e.args[3].is_empty() && k.info.name == e.args[4]) && k.gone.is_some_and(|g| (g - e.t).abs() < 20.0))).map(|x| *x.0));
    if others.len() < 3 && f.tracks.len() < 40 {
        others.extend(f.tracks.iter().filter(|(id, k)| k.info.is_aircraft() && !own.contains(id)).map(|x| *x.0));
    }
    let mut seen_ids = HashSet::new();
    others.retain(|id| seen_ids.insert(*id));
    others.truncate(3);
    let line = |ids: &[u64]| -> Option<Row> {
        let k: Vec<&Track> = ids.iter().map(|id| &f.tracks[id]).collect();
        let mut shots: Vec<f64> = Vec::new();
        for w in f.tracks.values().filter(|w| w.info.is_weapon()) {
            let Some((t, p)) = w.samples.first() else { continue };
            if k.iter().filter_map(|k| k.at(*t)).any(|a| seen(&a, p).1 < 200.0) {
                shots.push(*t);
            }
        }
        shots.sort_by(f64::total_cmp);
        shots.dedup_by(|a, b| *a - *b < 3.0); // a burst of shells is one mark
        let lost = hits.iter().filter(|h| ids.contains(&h.2)).map(|h| h.3).chain(kills().filter(|e| !e.args[3].is_empty() && k.iter().any(|k| k.info.unit == e.args[3])).map(|e| e.t)).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
        Some(Row {
            name: k.first()?.info.unit.clone(), side: k[0].info.side,
            from: k.iter().filter_map(|k| k.samples.first()).map(|s| s.0).fold(f64::MAX, f64::min),
            to: k.iter().map(|k| k.gone.unwrap_or(to)).fold(f64::MIN, f64::max), shots, lost,
        })
    };
    line(&own).into_iter().chain(others.iter().filter_map(|id| line(&[*id]))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{Event, Info};

    fn plane(name: &str, side: Side, lat: f64, lon: f64, speed: f64) -> Track {
        let info = Info { side, kind: [1, 1, 1, 0], name: name.into(), human: side == Side::Blue, unit: name.into(), ..Default::default() };
        Track { info, samples: (0..=20).map(|i| (i as f64, Pose { lat: lat + speed * i as f64 / 111_200.0, lon, alt: 5000.0, ..Default::default() })).collect(), gone: None }
    }
    fn screen(t: f64, n: &str, list: &[(&str, &str)]) -> Event {
        Event { t, name: "screen".into(), args: vec![n.into(), list.iter().map(|(k, v)| format!("{k}\t{v}")).collect::<Vec<_>>().join("\n")] }
    }
    fn hornet() -> Flight {
        let mut f = Flight::default();
        f.meta.insert("allowed".into(), "111".into());
        f.tracks.insert(1, plane("FA-18C_hornet", Side::Blue, 42.0, 42.0, 200.0));
        f.tracks.insert(2, plane("MiG-29A", Side::Red, 42.2, 42.0, -200.0));
        f.own.push(Own { t: 10.0, key: "self".into(), values: vec![1.0] });
        f
    }

    #[test]
    fn names_a_lock_only_when_one_aircraft_fits() {
        let mut f = hornet();
        // At 10 s they are 22240 - 4000 m apart, closing at 400 m/s.
        f.events.push(screen(9.5, "1", &[("HUD_AA_targetRange_FLOOD", "9.8RNG"), ("HUD_AA_targetRangeRate", "780V")]));
        let n = now(&f, &mut Screens::default(), 10.0);
        let c = n.locked().unwrap();
        assert_eq!((c.name.as_str(), c.side), ("MiG-29A", Some(Side::Red)));
        assert!(c.az.abs() < 0.01 && c.aspect.unwrap() > 3.0, "{c:?}"); // its heading is north too
        f.tracks.insert(3, plane("F-16C_50", Side::Blue, 42.2, 42.01, -200.0));
        let n = now(&f, &mut Screens::default(), 10.0);
        assert!(n.locked().unwrap().name.is_empty());
        f.events[0].args[1] += "\nMEM_RMEM_Label\tMEM";
        assert!(now(&f, &mut Screens::default(), 10.0).locked().is_none());
    }

    #[test]
    fn reads_directions_from_the_helmet_and_the_rest_from_the_text() {
        let mut f = hornet();
        let az = (-0.5f64).rem_euclid(std::f64::consts::TAU).to_string();
        f.events.push(screen(8.0, "7", &[("RWR_ThreatSymbol0", "29"), ("RWR_ThreatSymbol1", "E3"), ("RWR_SpecialSymbolsStt0", "")]));
        f.events.push(screen(9.0, "cockpit", &[("HMD_IN_RWR_THREAT_AZIMUTH_1", &az), ("HMD_IN_RWR_THREAT_SYMBOL_1_1", "50"), ("HMD_IN_RWR_THREAT_SYMBOL_2_1", "57"), ("HMD_IN_RWR_THREAT_VALID_1", "1")]));
        let mut s = Screens::default();
        let n = now(&f, &mut s, 10.0);
        let list: Vec<_> = n.threats.iter().map(|t| (t.code.as_str(), t.az.map(|a| (a * 10.0).round()), t.kind)).collect();
        assert_eq!(list, [("29", Some(5.0), Kind::Lock), ("E3", None, Kind::Scan)]);
        // The helmet stopped talking: no direction rather than an old one.
        f.own.push(Own { t: 18.0, key: "self".into(), values: vec![1.0] });
        assert!(now(&f, &mut s, 19.0).threats.iter().all(|t| t.az.is_none()));
    }

    #[test]
    fn nobody_is_the_player_before_spawning() {
        let mut f = hornet();
        assert_eq!(own_at(&f, 10.0).unwrap().0, 1);
        assert!(own_at(&f, 5.0).is_none());
        f.meta.clear();
        assert_eq!(own_at(&f, 5.0).unwrap().0, 1);
    }

    #[test]
    fn sample_fills_every_screen() {
        let f = crate::sample::flight();
        let n = now(&f, &mut Screens::default(), 55.0);
        let c = n.locked().unwrap();
        assert!(c.name == "Su-27" && c.side == Some(Side::Red) && c.az.abs() < 1.05 && c.closure.unwrap() > 100.0, "{c:?}");
        assert!(n.threats.iter().any(|t| t.code == "29" && t.kind == Kind::Launch && t.az.is_some() && !t.friend));
        assert_eq!((n.stations.len(), n.stations.iter().map(|s| s.1).sum::<u32>(), n.gun, n.chaff), (6, 5, Some(578), Some(58)));
        assert!((n.fuel.unwrap() - 10277.0).abs() < 2.0 && n.rwr_on);
    }

    #[test]
    fn timeline_of_the_sample() {
        let r = rows(&crate::sample::flight());
        assert_eq!((r.len(), r[0].name.as_str(), r[0].shots.len(), r[0].lost), (4, "Dagger 1-1", 2, None));
        assert_eq!(r.iter().filter(|r| r.lost.is_some()).count(), 2);
    }
}
