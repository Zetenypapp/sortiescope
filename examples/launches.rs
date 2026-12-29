// Every missile of a recording, and how long working it out took.
fn main() {
    let f = std::env::args().nth(1).map_or_else(sortiescope::sample::flight, |p| sortiescope::file::read(std::path::Path::new(&p)).unwrap().0);
    let s = sortiescope::facts::story(&f);
    let t = std::time::Instant::now();
    let l = sortiescope::fight::study(&f, &s);
    println!("{} aircraft, {} missiles, {:?}", l.people.len(), l.shots.len(), t.elapsed());
    for m in &l.shots {
        println!("{:6.0} {:10} {:22} {:>5.1} nm {:4.0} s {:?} {} {:.0?}", m.t - f.span().0, m.name, m.by, m.range.unwrap_or(0.0) / 1852.0, m.end - m.t, m.result, m.why, m.pass);
    }
}
