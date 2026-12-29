//! Makes the video on a thread of its own, so the window stays usable.
use crate::gpu::Gpu;
use crate::video::Video;
use sortiescope::fight::Study;
use sortiescope::film::Shot;
use sortiescope::flight::Flight;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub struct Job {
    pub flight: Arc<Flight>,
    pub study: Study,
    pub shots: Vec<Shot>,
    /// File and picture size.
    pub films: Vec<(PathBuf, [u32; 2])>,
    pub rate: u32,
}

pub struct Progress {
    pub began: Instant,
    pub done: AtomicU32,
    pub all: AtomicU32,
    pub stop: AtomicBool,
    pub end: Mutex<Option<Result<(), String>>>,
}

/// Moments of the flight for every picture of a shot.
fn times(s: &Shot, rate: u32) -> Vec<f64> {
    let (mut t, mut out) = (s.from, Vec::new());
    while t < s.until {
        out.push(t);
        (0..4).for_each(|_| t += s.rate(t) / rate as f64 / 4.0);
    }
    out
}

/// Kept under another name until it is whole, so a stopped one never replaces a good one.
fn unfinished(p: &Path) -> PathBuf {
    p.with_extension("unfinished.mp4")
}

pub fn start(mut gpu: Gpu, job: Job) -> Arc<Progress> {
    let p = Arc::new(Progress { began: Instant::now(), done: AtomicU32::new(0), all: AtomicU32::new(0), stop: AtomicBool::new(false), end: Mutex::new(None) });
    let out = p.clone();
    std::thread::spawn(move || {
        // A graphics card that gives up panics somewhere deep down.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut gpu, &job, &p))).unwrap_or_else(|_| Err("The graphics card stopped.".into()));
        log::info!(target: "app", "Video: {}", match &r { Ok(_) => "done", Err(e) => e });
        if r.is_err() {
            for (path, _) in &job.films {
                let _ = std::fs::remove_file(unfinished(path));
            }
        }
        *p.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    });
    out
}

fn run(gpu: &mut Gpu, job: &Job, p: &Progress) -> Result<(), String> {
    let list: Vec<(&Shot, Vec<f64>)> = job.shots.iter().map(|s| (s, times(s, job.rate))).collect();
    p.all.store((list.iter().map(|l| l.1.len()).sum::<usize>() * job.films.len()) as u32, Relaxed);
    let say = |e: windows::core::Error| format!("Windows can't write the video: {}", e.message());
    for (path, size) in &job.films {
        let part = unfinished(path);
        let mut v = Video::new(&part, *size, job.rate).map_err(say)?;
        for (s, times) in &list {
            // 24 pictures mixed into one, or a single one when nothing is to be blurred.
            let n = if s.blur == 0.0 && s.stop >= 16.0 { 1 } else { 24 };
            for t in times {
                if p.stop.load(Relaxed) {
                    drop(v);
                    return Err("Stopped.".into());
                }
                let list = s.pictures(&job.flight, &job.study, *t, 1.0 / job.rate as f64, n);
                gpu.read(&list, *size, |b, row| v.add(b, row))?.map_err(say)?;
                p.done.fetch_add(1, Relaxed);
            }
        }
        v.finish().map_err(say)?;
        std::fs::rename(&part, path).map_err(|e| format!("Can't save the video: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn as_many_pictures_as_the_film_is_long() {
        let s = sortiescope::film::Shot { name: String::new(), cam: sortiescope::world::Cam::Chase, who: 1, to: None, from: 10.0, until: 18.0, peak: 14.0, slow: 0.25, mm: 50.0, stop: 2.8, blur: 180.0, shake: 0.0, dist: 1.0 };
        let t = super::times(&s, 30);
        assert!((t.len() as f64 / 30.0 - s.long()).abs() < 0.15, "{} {}", t.len(), s.long());
        assert!(t.windows(2).all(|w| w[1] > w[0]) && t[0] == 10.0);
    }
}
