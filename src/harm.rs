//! The three HARM threat tables of the F-16C: which codes they hold, and what to change for the radars around.
//! They start as DCS fills them. What the WPN page and the HARM page on the DED show replaces that.
use crate::flight::Flight;
use crate::screens::{jets, Page, Screens};

pub type Tables = [[Option<u16>; 5]; 3];
/// From the F-16C manual of DCS 2.9.34, chapter HARM.
const DEFAULT: Tables = [[Some(110), Some(104), Some(103), Some(115), Some(107)], [Some(120), Some(119), Some(117), Some(121), Some(109)], [Some(123), Some(122), Some(108), Some(126), Some(118)]];
/// Code and what the screens call it. Where two share a name the usual one comes first.
const NAMES: [(u16, &str); 34] = [
    (110, "10"), (104, "BB"), (103, "CS"), (115, "11"), (107, "SD"), (120, "19"), (119, "15"), (132, "15"), (117, "8"), (121, "A"), (207, "A"), (208, "A"), (109, "DE"), (123, "3"), (122, "S"), (108, "6"), (126, "2"), (118, "13"),
    (129, "5"), (130, "TS"), (127, "7"), (128, "HQ"), (131, "FC"), (134, "22"), (135, "IT"), (202, "P"), (204, "HK"), (203, "HK"), (206, "HK"), (209, "NS"), (124, "RP"), (125, "RT"), (201, "RO"), (205, "RO"),
];
pub fn name(code: u16) -> &'static str {
    NAMES.iter().find(|n| n.0 == code).map_or("", |n| n.1)
}

#[derive(Default)]
pub struct Harm {
    tables: Option<Tables>,
    /// The table on the WPN page, 0 to 2, when it was last seen.
    pub shown: Option<usize>,
    /// Which tables were read from the aircraft.
    pub seen: [bool; 3],
    screens: Screens,
    next: usize,
    at: f64,
    /// When the aircraft appeared: a new one has its tables as DCS fills them.
    jet: f64,
}

impl Harm {
    pub fn tables(&self) -> Tables {
        self.tables.unwrap_or(DEFAULT)
    }

    /// Reads everything up to a time. Going back starts over.
    pub fn go(&mut self, f: &Flight, t: f64) {
        if t < self.at || self.next > f.events.len() {
            *self = Self::default();
        }
        self.at = t;
        let starts: Vec<f64> = jets(f).iter().map(|k| k.samples[0].0).collect();
        while let Some(e) = f.events.get(self.next).filter(|e| e.t <= t) {
            self.next += 1;
            let Some(n) = e.args.first().filter(|n| e.name == "screen" && ["4", "5", "6"].contains(&n.as_str())) else { continue };
            self.screens.go(f, e.t);
            self.screens.from = crate::screens::since(&jets(f), e.t);
            let jet = starts.iter().copied().filter(|s| *s <= e.t).fold(0.0, f64::max);
            if jet != self.jet {
                (self.jet, self.tables, self.shown, self.seen) = (jet, None, None, [false; 3]);
            }
            let Some(page) = self.screens.page(n) else { continue };
            let mut all = self.tables.unwrap_or(DEFAULT);
            if let Some((i, codes)) = weapon_page(page, &all) {
                (all[i], self.shown, self.seen[i]) = (codes, Some(i), true);
            } else if let Some((i, codes)) = entry_page(page).filter(|_| n == "6") {
                (all[i], self.seen[i]) = (codes, true);
            } else {
                continue;
            }
            self.tables = Some(all);
        }
        let last = starts.into_iter().filter(|s| *s <= t).fold(0.0, f64::max);
        if last != self.jet {
            (self.jet, self.tables, self.shown, self.seen) = (last, None, None, [false; 3]);
        }
    }
}

fn number(s: &str) -> Option<usize> {
    s.trim().parse::<usize>().ok()?.checked_sub(1).filter(|i| *i < 3)
}

/// The WPN page: "TBL3" and five names, the first of the table is the last of the page.
fn weapon_page(page: &Page, old: &Tables) -> Option<(usize, [Option<u16>; 5])> {
    let i = page.values().find_map(|v| number(v.strip_prefix("TBL")?))?;
    let mut list: Vec<(u32, &str)> = page.iter().filter_map(|(k, v)| {
        let id = k.strip_prefix("Table. Root. Unic ID: _id:")?.split_once(". TextPH")?.0.parse().ok()?;
        NAMES.iter().any(|n| n.1 == v).then_some((id, v.as_str()))
    }).collect();
    list.sort();
    let names: Vec<&str> = list.iter().rev().map(|x| x.1).collect();
    let names: [&str; 5] = names.try_into().ok()?;
    let mut n = 0;
    // The page only has names, so a code that fits its name stays.
    Some((i, names.map(|s| { n += 1; old[i][n - 1].filter(|c| name(*c) == s).or_else(|| NAMES.iter().find(|x| x.1 == s).map(|x| x.0)) })))
}

/// The HARM page on the DED: the number of the table and five codes.
fn entry_page(page: &Page) -> Option<(usize, [Option<u16>; 5])> {
    let i = number(page.get("TblNum")?)?;
    page.get("T5_code")?;
    Some((i, [1, 2, 3, 4, 5].map(|n| page.get(&format!("T{n}_code")).and_then(|c| c.trim().parse().ok()).filter(|c| *c > 99))))
}

/// The one table to use, and what to type into which place of it (0 to 4).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub table: usize,
    pub typed: Vec<(usize, u16)>,
}

/// `need`: codes, the most urgent first. A table holds five, so only those count.
pub fn plan(tables: &Tables, shown: Option<usize>, need: &[u16]) -> Option<Plan> {
    let (all, need) = (need, &need[..need.len().min(5)]);
    let has = |i: usize| need.iter().filter(|c| tables[i].contains(&Some(**c))).count();
    let table = (0..3).max_by_key(|i| (has(*i), shown == Some(*i), 3 - i)).filter(|_| !need.is_empty())?;
    // What nobody around has goes first.
    let mut free: Vec<usize> = (0..5).filter(|n| tables[table][*n].is_none_or(|c| !need.contains(&c))).collect();
    free.sort_by_key(|n| tables[table][*n].is_some_and(|c| all.contains(&c)));
    let mut free = free.into_iter();
    Some(Plan { table, typed: need.iter().filter(|c| !tables[table].contains(&Some(**c))).filter_map(|c| Some((free.next()?, *c))).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Event;

    #[test]
    fn picks_a_table_and_what_to_type() {
        assert_eq!(plan(&DEFAULT, None, &[]), None);
        assert_eq!(plan(&DEFAULT, Some(0), &[108, 118]), Some(Plan { table: 2, typed: vec![] }));
        assert_eq!(plan(&DEFAULT, None, &[108, 118, 119]), Some(Plan { table: 2, typed: vec![(0, 119)] }));
        // More than a table holds: the first five.
        let p = plan(&DEFAULT, None, &[110, 108, 119, 117, 115, 118]).unwrap();
        assert_eq!((p.table, p.typed.len()), (0, 3));
        // The 19 is around too, only less urgent: DE makes room before it.
        assert_eq!(plan(&DEFAULT, Some(1), &[119, 117, 121, 108, 118, 120]).unwrap().typed, [(4, 108), (0, 118)]);
    }

    #[test]
    fn reads_the_tables_from_both_pages() {
        let screen = |t: f64, n: &str, list: &[(&str, &str)]| Event { t, name: "screen".into(), args: vec![n.into(), list.iter().map(|(k, v)| format!("{k}\t{v}")).collect::<Vec<_>>().join("\n")] };
        let mut f = Flight::default();
        let label = |i: u32| format!("Table. Root. Unic ID: _id:{i}. TextPH_id:{}. Text", i + 3);
        let l: Vec<String> = [17, 13, 9, 5, 1].map(label).into();
        f.events.push(screen(1.0, "4", &[("TBL1 Table. Root. Unic ID: _id:2. Text", "TBL3"), (&l[0], "15"), (&l[1], "S"), (&l[2], "6"), (&l[3], "2"), (&l[4], "13")]));
        f.events.push(screen(2.0, "6", &[("HARM", "HARM"), ("TblNum", "1"), ("T1_code", "129"), ("T2_code", "104"), ("T3_code", "XXX"), ("T4_code", "115"), ("T5_code", "107")]));
        let mut h = Harm::default();
        h.go(&f, 1.5);
        assert_eq!((h.shown, h.tables()[2], h.tables()[0]), (Some(2), [119, 122, 108, 126, 118].map(Some), DEFAULT[0]));
        h.go(&f, 3.0);
        assert_eq!((h.tables()[0], h.seen), ([Some(129), Some(104), None, Some(115), Some(107)], [true, false, true]));
        h.go(&f, 0.5);
        assert_eq!((h.tables(), h.shown), (DEFAULT, None));
    }

    #[test]
    fn knows_every_code_of_the_threat_map() {
        for n in ["SA-2", "SA-3", "SA-5", "SA-6", "SA-8", "SA-10", "SA-11", "SA-13", "SA-15", "SA-19", "SA-22", "Shilka", "HQ-7", "Patriot", "Hawk", "NASAMS", "Rapier", "Roland", "Gepard", "Vulcan"] {
            let list = crate::danger::harm(n);
            assert!(!list.is_empty() && list.iter().all(|(s, c)| name(*c) == *s), "{n}");
        }
    }
}
