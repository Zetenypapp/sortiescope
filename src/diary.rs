//! The log, for finding out what went wrong on a PC we can't see. Every start gets its own file in
//! %APPDATA%\Sortiescope\logs. Problems are always written, details only with "Advanced logging" on.
//! It stays on this PC: `pack` makes one file that the user can send by hand.
use crate::settings::{self, Opts, Settings};
use log::{Level, LevelFilter, Metadata, Record};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// What can be switched on by itself: option, name, and what the code calls it.
pub const PARTS: [(&str, &str, &str); 4] = [("log.dcs", "Connection to DCS", "dcs"), ("log.speed", "Speed and memory", "speed"), ("log.tablet", "Tablet", "tablet"), ("log.card", "Graphics card", "card")];
const ALL: u8 = 1 << 7;
const KEEP: usize = 10;
const MOST: u64 = 10 << 20;
/// More lines than this in one second are counted, not written.
const A_SECOND: u32 = 200;
/// Slower than this is worth its own line.
const SLOW: Duration = Duration::from_millis(250);

static ON: AtomicU8 = AtomicU8::new(0);
static BOOK: Mutex<Option<Book>> = Mutex::new(None);
static TIMES: Mutex<BTreeMap<&str, (u32, Duration, Duration)>> = Mutex::new(BTreeMap::new());
static WINDOW: Mutex<Option<(Instant, &str, bool)>> = Mutex::new(None);
static MINUTE: Mutex<Option<Instant>> = Mutex::new(None);

struct Book {
    file: File,
    bytes: u64,
    /// Written again at the top when a full file is followed by a new one.
    head: String,
    last: String,
    again: u32,
    second: (Option<Instant>, u32),
}

struct Diary;

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn folder() -> PathBuf {
    settings::folder().join("logs")
}

fn files() -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    v.sort(); // the names are dates
    v
}

/// Part by part, as the options say.
fn wanted(o: &Opts) -> u8 {
    if !o.on("log.on") {
        return 0;
    }
    PARTS.iter().enumerate().filter(|(_, p)| o.on(p.0)).fold(ALL, |a, (i, _)| a | 1 << i)
}

fn part(target: &str) -> u8 {
    PARTS.iter().position(|p| p.2 == target).map_or(ALL, |i| 1 << i)
}

/// Call again when the options change.
pub fn follow(o: &Opts) {
    let new = wanted(o);
    if ON.swap(new, Ordering::Relaxed) != new {
        log::set_max_level(if new == 0 { LevelFilter::Info } else { LevelFilter::Debug });
        let names: Vec<_> = PARTS.iter().filter(|p| new & part(p.2) != 0).map(|p| p.1).collect();
        log::info!(target: "app", "Advanced logging: {}", if new == 0 { "off".into() } else { format!("on, with {}", names.join(", ")) });
    }
}

fn detail(target: &str) -> bool {
    ON.load(Ordering::Relaxed) & part(target) != 0
}

/// Without the name of the Windows user, which is part of most paths.
pub fn mask(s: &str) -> String {
    let small = s.to_ascii_lowercase();
    let (slash, mut out, mut at) = (|c: char| c == '\\' || c == '/', String::new(), 0);
    while let Some(i) = small[at..].find("users").map(|i| at + i) {
        let after = i + 5;
        let name = after + small[after..].len() - small[after..].trim_start_matches(slash).len();
        if name == after || !small[..i].ends_with(slash) {
            out += &s[at..after];
            at = after;
            continue;
        }
        out += &s[at..name];
        out += "~";
        at = name + s[name..].find(['\\', '/', '"', '\n', '\r']).unwrap_or(s.len() - name);
    }
    out + &s[at..]
}

impl Book {
    fn new(head: String) -> io::Result<Self> {
        std::fs::create_dir_all(folder())?;
        let name = chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
        let mut n = 1;
        let mut file = loop {
            match File::create_new(folder().join(if n == 1 { format!("{name}.txt") } else { format!("{name} ({n}).txt") })) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                f => break f?,
            }
        };
        file.write_all(head.as_bytes())?;
        let all = files();
        all.iter().take(all.len().saturating_sub(KEEP)).for_each(|f| drop(std::fs::remove_file(f)));
        Ok(Self { file, bytes: head.len() as u64, head, last: String::new(), again: 0, second: (None, 0) })
    }

    fn write(&mut self, text: &str) {
        if text == self.last {
            self.again += 1;
            return;
        }
        if self.second.0.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            let lost = self.second.1.saturating_sub(A_SECOND);
            self.second = (Some(Instant::now()), 0);
            if lost > 0 {
                self.put(&format!("{lost} more lines in that second were left out"));
            }
        }
        self.second.1 += 1;
        if self.second.1 > A_SECOND {
            return;
        }
        if self.again > 0 {
            let n = std::mem::take(&mut self.again);
            self.put(&format!("The line above came {n} more times"));
        }
        self.last = text.into();
        self.put(text);
    }

    fn put(&mut self, text: &str) {
        if self.bytes > MOST {
            if let Ok(b) = Book::new(self.head.clone()) {
                (self.file, self.bytes) = (b.file, b.bytes);
            }
        }
        // One write for each line, so a crash loses nothing.
        let line = format!("{} {}\n", chrono::Local::now().format("%H:%M:%S%.3f"), text.replace('\r', "").replace('\n', "\n    "));
        self.bytes += line.len() as u64;
        let _ = self.file.write_all(line.as_bytes());
    }
}

impl log::Log for Diary {
    fn enabled(&self, m: &Metadata) -> bool {
        let ours = m.target() == "app" || PARTS.iter().any(|p| p.2 == m.target());
        // Everything else comes from the window and the graphics card.
        m.level() <= Level::Warn || if ours { m.level() == Level::Info || detail(m.target()) } else { m.level() == Level::Info && detail("card") }
    }
    fn log(&self, r: &Record) {
        if self.enabled(r.metadata()) {
            let text = mask(&format!("{:5} {}: {}", r.level(), r.target(), r.args()));
            if let Some(b) = hold(&BOOK).as_mut() {
                b.write(&text);
            }
        }
    }
    fn flush(&self) {}
}

/// Once, at the start of the program.
pub fn start(s: &Settings) {
    let before = files().pop().and_then(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).trim_end().ends_with(END));
    let head = mask(&format!("Sortiescope {} ({})\n{}\n{}\n\n", env!("CARGO_PKG_VERSION"), env!("BUILD"), chrono::Local::now().to_rfc3339(), computer()));
    *hold(&BOOK) = Book::new(head).ok(); // without a log the program still works
    let _ = log::set_logger(&Diary);
    log::set_max_level(LevelFilter::Info);
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        log::error!(target: "app", "Panic in {}: {p}", std::thread::current().name().unwrap_or("a thread"));
        old(p);
    }));
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(crashed));
    }
    if before == Some(false) {
        log::warn!(target: "app", "The log before this one has no end: that window crashed, was killed, or is still open");
    }
    log::info!(target: "app", "Settings:\n{}", s.shown().trim_end());
    follow(&s.opts);
}

const END: &str = "Closed normally";
pub fn end() {
    log::info!(target: "app", "{END}");
}

/// A crash outside of Rust, for example in the graphics driver: which file it was in.
#[cfg(windows)]
unsafe extern "system" fn crashed(p: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};
    let e = &*(*p).ExceptionRecord;
    let (mut module, mut name) = (std::ptr::null_mut(), [0u16; 512]);
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, e.ExceptionAddress as _, &mut module);
    let n = if module.is_null() { 0 } else { GetModuleFileNameW(module, name.as_mut_ptr(), 512) } as usize;
    let text = mask(&format!("CRASH {:#010x} in {} at {:#x}", e.ExceptionCode as u32, String::from_utf16_lossy(&name[..n]), (e.ExceptionAddress as usize).wrapping_sub(module as usize)));
    // This thread may be the one that holds it.
    if let Ok(mut b) = BOOK.try_lock() {
        if let Some(b) = b.as_mut() {
            b.put(&text);
        }
    }
    0
}

#[cfg(windows)]
fn computer() -> String {
    use windows_sys::{Wdk::System::SystemServices::RtlGetVersion, Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOW}};
    unsafe {
        let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..std::mem::zeroed() };
        RtlGetVersion(&mut v);
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..std::mem::zeroed() };
        GlobalMemoryStatusEx(&mut m);
        let env = |k: &str| std::env::var(k).unwrap_or_default();
        format!("Windows {}.{}.{}, {} threads ({}), memory {} MB, {} MB free", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber, env("NUMBER_OF_PROCESSORS"), env("PROCESSOR_IDENTIFIER"), m.ullTotalPhys >> 20, m.ullAvailPhys >> 20)
    }
}
#[cfg(not(windows))]
fn computer() -> String {
    std::env::consts::OS.into()
}

/// What this program uses now, in MB.
#[cfg(windows)]
fn memory() -> usize {
    use windows_sys::Win32::System::{ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS}, Threading::GetCurrentProcess};
    unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        m.WorkingSetSize >> 20
    }
}
#[cfg(not(windows))]
fn memory() -> usize {
    0
}

/// How long something took. Goes into a summary once a minute, slow ones also at once.
pub fn time(what: &'static str, took: Duration) {
    if !detail("speed") {
        return;
    }
    {
        let mut all = hold(&TIMES);
        let t = all.entry(what).or_default();
        *t = (t.0 + 1, t.1 + took, t.2.max(took));
    }
    if took > SLOW {
        log::debug!(target: "speed", "Slow: {what} took {} ms", took.as_millis());
    }
}

/// The window begins to draw a page, or is done with it.
pub fn drawing(page: Option<&'static str>) {
    let was = std::mem::replace(&mut *hold(&WINDOW), page.map(|p| (Instant::now(), p, false)));
    if let Some((_, p, true)) = was {
        log::warn!(target: "app", "The window goes on ({p})");
    }
}

/// From the recorder's thread a few times a second: it runs also while the window hangs.
pub fn tick() {
    if let Some(w) = hold(&WINDOW).as_mut().filter(|w| !w.2 && w.0.elapsed() > Duration::from_secs(3)) {
        w.2 = true;
        log::warn!(target: "app", "The window has not moved for 3 s ({}). Normal while a file dialog is open", w.1);
    }
    let mut minute = hold(&MINUTE);
    if minute.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(60) {
        return;
    }
    *minute = Some(Instant::now());
    let all = std::mem::take(&mut *hold(&TIMES));
    if detail("speed") {
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        let list: String = all.iter().map(|(k, t)| format!("\n{k}: {} times, {:.1} ms on average, {:.1} ms at most", t.0, ms(t.1) / t.0 as f64, ms(t.2))).collect();
        log::debug!(target: "speed", "Last minute, {} MB of memory{list}", memory());
    }
}

/// The lines of DCS's own log that are about the PC, its version or our scripts. The rest can hold
/// names and addresses of other players.
fn from_dcs(text: &str) -> String {
    let about = ["APP (Main): DCS/", "CPU cores:", "CPU: ", "Driver Version", "GPU", "SORTIESCOPE", "Sortiescope", "Export.lua", "LuaExport"];
    text.lines().filter(|l| about.iter().any(|a| l.contains(a))).take(2000).map(|l| mask(l) + "\n").collect()
}

/// Everything for a report in one zip. Nothing sends it: that is up to the user.
pub fn pack(to: &Path, s: &Settings, flight: Option<&Path>) -> io::Result<()> {
    let done = (|| {
        let mut z = zip::ZipWriter::new(File::create(to)?);
        let mut add = |name: &str, from: &mut dyn io::Read| -> io::Result<()> {
            z.start_file(name, zip::write::SimpleFileOptions::default().large_file(true)).map_err(io::Error::other)?;
            io::copy(from, &mut z).map(drop)
        };
        for f in files() {
            add(&format!("logs/{}", f.file_name().unwrap_or_default().to_string_lossy()), &mut File::open(f)?)?;
        }
        add("settings.txt", &mut mask(&s.shown()).as_bytes())?;
        for name in ["dcs.log", "dcs.log.old"] {
            if let Ok(b) = std::fs::read(s.dcs.join("Logs").join(name)) {
                add(&format!("{name}.txt"), &mut from_dcs(&String::from_utf8_lossy(&b)).as_bytes())?;
            }
        }
        if let Some(f) = flight {
            add(&f.file_name().unwrap_or_default().to_string_lossy(), &mut File::open(f)?)?;
        }
        z.finish().map_err(io::Error::other)?;
        Ok(())
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(to); // never half a file
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_the_user() {
        assert_eq!(mask(r"open C:\Users\Zoë Li\Saved Games\DCS and c:/users/Zoë/x"), r"open C:\Users\~\Saved Games\DCS and c:/users/~/x");
        assert_eq!(mask(r#"Path("C:\\Users\\Bob") users 3, C:\Users\Bob"#), r#"Path("C:\\Users\\~") users 3, C:\Users\~"#);
        assert_eq!(from_dcs("INFO APP (Main): DCS/2.9\nINFO NET: Bob joined from 1.2.3.4\nERROR SORTIESCOPE (Main): boom C:\\Users\\Bob\\x"), "INFO APP (Main): DCS/2.9\nERROR SORTIESCOPE (Main): boom C:\\Users\\~\\x\n");
    }

    #[test]
    fn details_only_where_switched_on() {
        let mut o = Opts::default();
        assert_eq!(wanted(&o), 0);
        o.set("log.on", 1);
        o.set("log.tablet", 0);
        let w = wanted(&o);
        assert_eq!([w & part("app"), w & part("dcs"), w & part("tablet")].map(|b| b != 0), [true, true, false]);
    }

    #[test]
    fn repeats_and_floods_stay_small() {
        let p = std::env::temp_dir().join(format!("sortiescope-diary-{}.txt", std::process::id()));
        let mut b = Book { file: File::create(&p).unwrap(), bytes: 0, head: String::new(), last: String::new(), again: 0, second: (None, 0) };
        (0..5000).for_each(|_| b.write("same"));
        b.write("two\nlines");
        (0..5000).for_each(|i| b.write(&format!("n {i}")));
        let s = std::fs::read_to_string(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        assert!(s.contains("came 4999 more times") && s.contains("two\n    lines") && s.lines().count() < 210, "{} lines", s.lines().count());
    }

    #[test]
    fn support_file_has_no_code_and_no_name() {
        let d = std::env::temp_dir().join(format!("sortiescope-pack-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Logs")).unwrap();
        std::fs::write(d.join("Logs/dcs.log"), "x SORTIESCOPE hello\nBob says hi").unwrap();
        std::fs::write(d.join("a.sortie"), "flight").unwrap();
        let mut s = Settings { dcs: d.clone(), recordings: r"C:\Users\Bob\x".into(), auto: true, weapons: true, opts: Opts::default() };
        s.opts.set("tab.code", "123456");
        pack(&d.join("out.zip"), &s, Some(&d.join("a.sortie"))).unwrap();
        let mut z = zip::ZipArchive::new(File::open(d.join("out.zip")).unwrap()).unwrap();
        let mut read = |n: &str| { let mut t = String::new(); io::Read::read_to_string(&mut z.by_name(n).unwrap(), &mut t).unwrap(); t };
        let set = read("settings.txt");
        assert!(set.contains(r"recordings=C:\Users\~\x") && set.contains("tab.code=(hidden)") && !set.contains("123456"), "{set}");
        assert_eq!((read("dcs.log.txt").as_str(), read("a.sortie").as_str()), ("x SORTIESCOPE hello\n", "flight"));
        assert!(pack(&d.join("no/out.zip"), &s, None).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}
