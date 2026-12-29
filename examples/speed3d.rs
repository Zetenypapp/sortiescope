// How long one 3D moment takes to work out, over a whole recording.
use sortiescope::{facts, fight, file, world::*};
fn main() {
    let f = file::read(std::path::Path::new(&std::env::args().nth(1).unwrap())).unwrap().0;
    let y = fight::study(&f, &facts::story(&f));
    let (a, b) = f.span();
    let show = Show { trails: true, labels: true, metric: false };
    for cam in [Cam::Chase, Cam::Free, Cam::Lock] {
        let mut l: Vec<(f64, usize, usize)> = (0..300).map(|i| { let t = a + (b - a) * i as f64 / 300.0; let s = std::time::Instant::now(); let p = picture(&f, &y, t, &Eye { cam, ..Default::default() }, &show); let d = s.elapsed().as_secs_f64() * 1e3; let p = p.unwrap_or_default(); (d, p.bodies.len(), p.glow.len() / 10) }).collect();
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{cam:?}: middle {:.2} ms, worst {:.2} ms with {} bodies, {} corners", l[150].0, l[299].0, l[299].1, l[299].2);
    }
}
