//! The whole program, off screen, with packets coming in over UDP as from DCS. Needs a graphics
//! card, so by hand: cargo test --test live -- --ignored
use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

struct Run(Child, PathBuf);
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn start(name: &str, port: u16, lose_gpu: bool) -> Run {
    let home = std::env::temp_dir().join(format!("sortiescope-{}-{name}", std::process::id()));
    std::fs::create_dir_all(home.join("DCS").join("Config")).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_sortiescope"));
    // AGAIN stops the test copy from starting another one.
    c.env("SORTIESCOPE_HOME", &home).env("SORTIESCOPE_HIDDEN", "1").env("SORTIESCOPE_AGAIN", "1").env("SORTIESCOPE_PORT", port.to_string());
    if lose_gpu {
        // On the page that uses the card most.
        c.env("SORTIESCOPE_LOSE_GPU", "1").env("SORTIESCOPE_PAGE", "world");
    }
    Run(c.spawn().unwrap(), home)
}

/// 60 objects, 10 times a second. Gives back the last time that was sent.
fn fly(port: u16, seconds: f64) -> f64 {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    s.connect(("127.0.0.1", port)).unwrap();
    let (begin, mut n, mut t) = (Instant::now(), 0, 0.0);
    while begin.elapsed().as_secs_f64() < seconds {
        n += 1;
        t = begin.elapsed().as_secs_f64();
        let mut p = format!("S1\ta\t{n}\nT\t{t}\nA\t1\t1\t1");
        for id in 1..=60 {
            p += &format!("\nI\t{id}\t2\t1\t1\t1\t1\t2\t0\tF-16C\tu{id}\tg\nP\t{id}\t{}\t41\t1000\t0\t0\t0", 42.0 + t / 1000.0);
        }
        let _ = s.send((p + "\nF").as_bytes());
        std::thread::sleep(Duration::from_millis(100));
    }
    t
}

fn recorded(r: &Run) -> Vec<(f64, f64)> {
    let list = sortiescope::library::list(&r.1.join("Sortiescope"));
    list.iter().map(|e| sortiescope::file::read(&e.path).unwrap().0.span()).collect()
}

#[test]
#[ignore]
fn a_killed_program_loses_under_two_seconds() {
    let mut r = start("kill", 42691, false);
    std::thread::sleep(Duration::from_secs(1));
    let last = fly(42691, 8.0);
    r.0.kill().unwrap();
    r.0.wait().unwrap();
    let got = recorded(&r);
    assert!(got.len() == 1 && got[0].0 < 0.5 && last - got[0].1 < 2.0, "sent until {last}, have {got:?}");
}

#[test]
#[ignore]
fn a_lost_graphics_card_does_not_stop_the_recording() {
    let mut r = start("gpu", 42692, true);
    std::thread::sleep(Duration::from_secs(1));
    let last = fly(42692, 14.0);
    std::thread::sleep(Duration::from_millis(1500));
    println!("program still running: {}", r.0.try_wait().unwrap().is_none());
    let got = recorded(&r);
    assert!(got.len() == 1 && got[0].0 < 0.5 && last - got[0].1 < 0.5, "sent until {last}, have {got:?}");
}
