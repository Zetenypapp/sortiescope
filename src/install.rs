//! Puts the two scripts into Saved Games\DCS and takes them out again. Export.lua belongs to the user
//! and to SRS, Tacview and others: it is backed up, and only our one line is added or removed.
use std::io;
use std::path::{Path, PathBuf};

const LINE: &str = r"pcall(function() dofile(lfs.writedir() .. [[Scripts\Sortiescope\Export.lua]]) end) -- Sortiescope";
const EXPORT: &str = include_str!("../dcs/Export.lua");
const HOOK: &str = include_str!("../dcs/SortiescopeHook.lua");

struct Paths {
    export: PathBuf,
    ours: PathBuf,
    hook: PathBuf,
}

/// `dcs` is the folder in Saved Games, e.g. Saved Games\DCS.
fn paths(dcs: &Path) -> Paths {
    let s = dcs.join("Scripts");
    Paths { export: s.join("Export.lua"), ours: s.join("Sortiescope"), hook: s.join("Hooks").join("SortiescopeHook.lua") }
}

/// Bytes, not text: the file can hold other encodings, and those must survive.
fn read(p: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Written beside it first, so a crash can't leave half an Export.lua.
fn replace(p: &Path, data: &[u8]) -> io::Result<()> {
    let temp = p.with_extension("lua.sortiescope-new");
    std::fs::write(&temp, data)?;
    std::fs::rename(&temp, p)
}

/// Where our line starts, if it is there and not commented out.
fn find(data: &[u8]) -> Option<usize> {
    let l = LINE.as_bytes();
    (0..data.len().saturating_sub(l.len() - 1)).find(|&i| data[i..].starts_with(l) && (i == 0 || data[i - 1] == b'\n'))
}

pub fn installed(dcs: &Path) -> bool {
    let p = paths(dcs);
    let same = |f: &Path, want: &str| std::fs::read(f).is_ok_and(|b| b == want.as_bytes());
    std::fs::read(&p.export).is_ok_and(|b| find(&b).is_some()) && same(&p.ours.join("Export.lua"), EXPORT) && same(&p.hook, HOOK)
}

/// Other tools that already use Export.lua.
pub fn others(dcs: &Path) -> Vec<&'static str> {
    let data = std::fs::read(paths(dcs).export).unwrap_or_default();
    let s = String::from_utf8_lossy(&data).to_lowercase();
    [("srs", "SRS"), ("simpleradio", "SRS"), ("tacview", "Tacview"), ("simshaker", "SimShaker"), ("helios", "Helios"), ("bios", "DCS-BIOS"), ("simhub", "SimHub")]
        .iter()
        .filter(|(k, _)| s.contains(k))
        .map(|(_, n)| *n)
        .fold(Vec::new(), |mut v, n| {
            if !v.contains(&n) {
                v.push(n);
            }
            v
        })
}

/// Also updates older scripts of ours. Gives back the backup of Export.lua if one was made.
pub fn install(dcs: &Path) -> io::Result<Option<PathBuf>> {
    let p = paths(dcs);
    std::fs::create_dir_all(&p.ours)?;
    std::fs::create_dir_all(p.hook.parent().unwrap())?;
    std::fs::write(p.ours.join("Export.lua"), EXPORT)?;
    std::fs::write(&p.hook, HOOK)?;
    let Some(old) = read(&p.export)? else {
        replace(&p.export, format!("{LINE}\n").as_bytes())?;
        return Ok(None);
    };
    if find(&old).is_some() {
        return Ok(None);
    }
    let backup = (1..).map(|n| p.export.with_extension(format!("lua.backup-{n}"))).find(|b| !b.exists()).unwrap();
    std::fs::write(&backup, &old)?;
    let mut new = old;
    if new.is_empty() || new.ends_with(b"\n") {
        new.extend(LINE.bytes().chain(*b"\n"));
    } else {
        new.extend(b"\n".iter().copied().chain(LINE.bytes()));
    }
    replace(&p.export, &new)?;
    Ok(Some(backup))
}

/// Whether the script asks DCS for the height of the ground: it does while this file is there.
pub fn ground(dcs: &Path, on: bool) -> io::Result<()> {
    let p = paths(dcs).ours;
    if on && p.is_dir() {
        return std::fs::write(p.join("ground.txt"), "Sortiescope learns the ground while this file is here. Turn it off in its settings.\n");
    }
    match std::fs::remove_file(p.join("ground.txt")) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn uninstall(dcs: &Path) -> io::Result<()> {
    let p = paths(dcs);
    if let Some(mut data) = read(&p.export)? {
        while let Some(i) = find(&data) {
            let end = i + LINE.len();
            if data[end..].starts_with(b"\r\n") {
                data.drain(i..end + 2);
            } else if data[end..].starts_with(b"\n") {
                data.drain(i..end + 1);
            } else {
                data.drain(i.saturating_sub(1)..end);
            }
        }
        if data.is_empty() {
            std::fs::remove_file(&p.export)?;
        } else {
            replace(&p.export, &data)?;
        }
    }
    for f in [p.ours.join("Export.lua"), p.ours.join("ground.txt"), p.hook] {
        match std::fs::remove_file(f) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    let _ = std::fs::remove_dir(&p.ours); // stays if the user put something in it
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_export_lua_exactly_as_it_was() {
        let d = std::env::temp_dir().join(format!("sortiescope-{}-install", std::process::id()));
        let export = d.join("Scripts").join("Export.lua");
        let cases: [Option<&[u8]>; 5] = [None, Some(b"dofile('SRS.lua')\r\n"), Some(b"local x = 1 -- no newline"), Some(b"-- \xe9\xff tacview\n\n"), Some(b"a\r\nb")];
        for old in cases {
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("Scripts")).unwrap();
            if let Some(o) = old {
                std::fs::write(&export, o).unwrap();
            }
            let backup = install(&d).unwrap();
            assert!(installed(&d));
            assert_eq!(backup.map(|b| std::fs::read(b).unwrap()), old.map(|o| o.to_vec()));
            assert_eq!(install(&d).unwrap(), None, "a second install changes nothing");
            let now = std::fs::read(&export).unwrap();
            assert!(now.starts_with(old.unwrap_or_default()));
            assert_eq!(String::from_utf8_lossy(&now).matches("Sortiescope\\Export.lua").count(), 1);
            ground(&d, true).unwrap();
            assert!(d.join("Scripts/Sortiescope/ground.txt").exists());
            uninstall(&d).unwrap();
            ground(&d, true).unwrap(); // without our folder there is nothing to do
            assert_eq!(std::fs::read(&export).ok(), old.map(|o| o.to_vec()));
            assert!(!installed(&d) && !d.join("Scripts").join("Sortiescope").exists());
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
