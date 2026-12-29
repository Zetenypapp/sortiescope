//! A dashboard on a tablet or phone in the same home network. Off until turned on, view only: this
//! server can draw pictures and nothing else. The browser gets lines and words to draw, not images.
use crate::board::{self, Boards};
use crate::gauges::{Piece, Scene};
use crate::kit;
use crate::trips::{self, MapView};
use crate::watch::{Moment, Shared};
use eframe::egui::{self, epaint::Shape, Color32, Pos2, Rect, Vec2};
use sortiescope::diary;
use sortiescope::layers::{self, Thing, GROUPS, LOOKS};
use sortiescope::settings::Opts;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 4267;

/// What the page in the app shows about the server.
#[derive(Default)]
pub struct Link {
    pub problem: Option<String>,
    /// Address of a device, whether it is a phone, and when it last asked.
    pub seen: Vec<(IpAddr, bool, Instant)>,
    wrong: Vec<Instant>,
}

/// This PC in the home network. Nothing is sent, it only asks Windows which address it would use.
pub fn address() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip()).filter(|a| !a.is_unspecified())
}

/// Six digits nobody can guess.
pub fn new_code() -> String {
    use std::hash::{BuildHasher, Hasher};
    let n = std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:06}", n % 1_000_000)
}

/// Devices at home, never the internet.
fn home(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback() || a.to_ipv4_mapped().is_some_and(|a| home(a.into())),
    }
}

pub fn start(shared: Arc<Mutex<Shared>>) -> Arc<Mutex<Link>> {
    let link = Arc::new(Mutex::new(Link::default()));
    let out = link.clone();
    std::thread::Builder::new().name("tablet".into()).spawn(move || {
        let busy = Arc::new(AtomicUsize::new(0));
        let pen = Arc::new(Mutex::new(None::<egui::Context>));
        let mut listener: Option<TcpListener> = None;
        loop {
            let on = { let mut s = shared.lock().unwrap_or_else(|e| e.into_inner()); let on = s.opts.on("tab.on"); s.tablet = on; on };
            if !on {
                listener = None;
                std::thread::sleep(Duration::from_millis(400));
                continue;
            }
            let Some(l) = &listener else {
                let port = std::env::var("SORTIESCOPE_TABLET").ok().and_then(|p| p.parse().ok()).unwrap_or(PORT); // for tests
                let made = TcpListener::bind(("0.0.0.0", port)).and_then(|l| l.set_nonblocking(true).map(|_| l));
                link.lock().unwrap_or_else(|e| e.into_inner()).problem = made.as_ref().err().map(|e| format!("Can't open the page: {e}"));
                match &made {
                    Ok(_) => log::info!(target: "tablet", "Listening on port {port}"),
                    Err(e) => log::warn!(target: "tablet", "Can't listen on port {port}: {e}"),
                }
                if made.is_err() {
                    std::thread::sleep(Duration::from_secs(2));
                }
                listener = made.ok();
                continue;
            };
            let Ok((stream, from)) = l.accept() else {
                std::thread::sleep(Duration::from_millis(15));
                continue;
            };
            if !home(from.ip()) || busy.load(Ordering::Relaxed) >= 16 {
                continue;
            }
            busy.fetch_add(1, Ordering::Relaxed);
            let (shared, link, busy, pen) = (shared.clone(), link.clone(), busy.clone(), pen.clone());
            std::thread::spawn(move || {
                // One broken request must not end anything else.
                if let Ok(Err(e)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(stream, from.ip(), &shared, &link, &pen))) {
                    log::debug!(target: "tablet", "{}: {e}", from.ip());
                }
                busy.fetch_sub(1, Ordering::Relaxed);
            });
        }
    }).expect("a thread");
    out
}

fn serve(mut s: TcpStream, from: IpAddr, shared: &Mutex<Shared>, link: &Mutex<Link>, pen: &Mutex<Option<egui::Context>>) -> std::io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(4)))?;
    s.set_write_timeout(Some(Duration::from_secs(4)))?;
    let (mut b, mut head) = ([0u8; 2048], Vec::new());
    let begin = Instant::now();
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut b)?;
        if n == 0 || head.len() > 8192 || begin.elapsed() > Duration::from_secs(5) {
            return Ok(());
        }
        head.extend_from_slice(&b[..n]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut line = head.lines().next().unwrap_or("").split(' ');
    let (method, target) = (line.next().unwrap_or(""), line.next().unwrap_or(""));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut reply = |code: &str, kind: &str, body: &[u8], keep: bool| {
        let h = format!("HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: {}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n", body.len(), if keep { "max-age=86400" } else { "no-store" });
        s.write_all(h.as_bytes())?;
        s.write_all(body)
    };
    if method != "GET" {
        return reply("405 Method Not Allowed", "text/plain", b"", false);
    }
    match path {
        "/" => return reply("200 OK", "text/html; charset=utf-8", include_bytes!("tablet.html"), false),
        "/semi.ttf" => return reply("200 OK", "font/ttf", include_bytes!("../assets/Inter-SemiBold.ttf"), true),
        "/big.ttf" => return reply("200 OK", "font/ttf", include_bytes!("../assets/SpaceGrotesk-Bold.ttf"), true),
        "/draw" | "/ground" | "/menu" | "/log" => {}
        _ => return reply("404 Not Found", "text/plain", b"", false),
    }
    let given = head.lines().find_map(|l| { let (k, v) = l.split_once(':')?; k.eq_ignore_ascii_case("x-code").then(|| v.trim().to_string()) }).unwrap_or_default();
    let (mut opts, moment) = { let s = shared.lock().unwrap_or_else(|e| e.into_inner()); (s.opts.clone(), s.newest()) };
    {
        let mut l = link.lock().unwrap_or_else(|e| e.into_inner());
        l.wrong.retain(|t| t.elapsed() < Duration::from_secs(60));
        // Ten guesses a minute would need weeks to find it.
        if l.wrong.len() >= 10 {
            drop(l);
            return reply("429 Too Many Requests", "text/plain", b"", false);
        }
        if given != opts.get("tab.code") || given.len() != 6 {
            if !given.is_empty() {
                l.wrong.push(Instant::now());
                log::info!(target: "tablet", "{from} tried a wrong code");
            }
            drop(l);
            return reply("401 Unauthorized", "text/plain", b"", false);
        }
    }
    if path == "/log" {
        // Only plain characters: it comes from outside.
        let said: String = query.chars().take(300).map(|c| if c.is_ascii_alphanumeric() || ".:()-".contains(c) { c } else { ' ' }).collect();
        log::debug!(target: "tablet", "{from} says: {said}");
        return reply("200 OK", "text/plain", b"", false);
    }
    let number = |k: &str| query.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')?.parse::<f32>().ok()).filter(|v| v.is_finite());
    let size = Vec2::new(number("w").unwrap_or(1024.0).clamp(200.0, 4000.0), number("h").unwrap_or(700.0).clamp(200.0, 4000.0));
    if path == "/ground" {
        return match number("n").and_then(|n| ground(n as usize)) {
            Some(d) => reply("200 OK", "image/png", &d, false),
            None => reply("404 Not Found", "text/plain", b"", false),
        };
    }
    let word = |k: &str| query.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
    // What was picked on the tablet itself. It only counts for this one answer.
    let looks: Vec<String> = LOOKS.iter().map(|l| l.to_string()).chain(layers::own_looks(&opts).into_iter().map(|l| l.0)).collect();
    if let Some(l) = word("look").parse::<usize>().ok().and_then(|i| looks.get(i)) {
        layers::use_look(&mut opts, l);
    }
    for (l, on) in word("lay").split(',').filter_map(|p| p.split_once(':')) {
        if GROUPS.iter().any(|g| g.1.iter().any(|x| x.0 == l)) && (layers::get(&opts, l, "show") != "Off") != (on == "1") {
            layers::set(&mut opts, l, "show", match (on, layers::start(l, "show")) { ("1", "Off") => "Real", ("1", s) => s, _ => "Off" });
        }
    }
    // The short side of the whole screen: a window loses height to the browser, and some tablets draw everything large.
    let phone = number("s").unwrap_or(size.min_elem()) < 480.0;
    let boards = Boards::load(&opts);
    let picked = word("show").replace('-', " ");
    let known = picked.strip_prefix("board ").map_or(crate::flying::screens().any(|s| s.0 == picked), |n| n.parse::<usize>().is_ok_and(|n| n < boards.list.len()));
    let what = if known { picked } else { shows(&opts, &from.to_string(), phone) };
    if path == "/menu" {
        let list = |l: Vec<String>| format!("[{}]", l.join(","));
        let b = list(boards.list.iter().map(|b| text(&b.name)).collect());
        let s = list(crate::flying::screens().map(|s| format!("[{},{}]", text(s.0), text(s.1))).collect());
        let l = list(GROUPS.iter().map(|g| format!("[{},{}]", text(g.0), list(g.1.iter().map(|l| format!("[{},{},{}]", text(l.0), text(l.1), (layers::get(&opts, l.0, "show") != "Off") as u8)).collect()))).collect());
        return reply("200 OK", "application/json", format!("{{\"now\":{},\"boards\":{b},\"screens\":{s},\"looks\":{},\"layers\":{l}}}", text(&what), list(looks.iter().map(|l| text(l)).collect())).as_bytes(), false);
    }
    let far = number("far").map_or(50.0 * sortiescope::now::NM, |v| v as f64).clamp(1000.0, 600e3);
    let mut view = MapView { far: Some(far), ..Default::default() };
    if let (Some(x), Some(y), Some(me)) = (number("x"), number("y"), moment.now.me) {
        // Metres to the right and down on the screen, away from the player.
        let (x, y) = ((x as f64).clamp(-2e6, 2e6), (y as f64).clamp(-2e6, 2e6));
        let (sin, cos) = if opts.get("map.up") == "Heading" { me.heading } else { 0.0 }.sin_cos();
        view.mid = Some(((me.lat - (x * sin + y * cos) / 111_200.0).clamp(-85.0, 85.0), me.lon + (x * cos - y * sin) / (111_320.0 * me.lat.to_radians().cos())));
    }
    let name = format!("{}|{}", word("look"), word("lay"));
    if what == "layers" {
        shared.lock().unwrap_or_else(|e| e.into_inner()).want(&name, &opts);
    }
    let things = moment.things.get(&name).map(|t| (t.as_slice(), &view));
    {
        let mut l = link.lock().unwrap_or_else(|e| e.into_inner());
        if !l.seen.iter().any(|d| d.0 == from && d.2.elapsed() < Duration::from_secs(10)) {
            let kind = head.lines().find(|l| l.to_ascii_lowercase().starts_with("user-agent:")).unwrap_or("no browser name");
            log::info!(target: "tablet", "{from} connected, phone: {phone}, {} by {}, shows {what:?}, {}", size.x, size.y, kind.chars().take(200).collect::<String>());
        }
        l.seen.retain(|d| d.0 != from && d.2.elapsed() < Duration::from_secs(10));
        l.seen.push((from, phone, Instant::now()));
    }
    let begin = Instant::now();
    let list = {
        let mut pen = pen.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = pen.get_or_insert_with(|| { let c = egui::Context::default(); kit::style(&c); crate::trips::no_pictures(&c); c });
        picture(ctx, size, &what, &moment, &opts, things)
    };
    diary::time("tablet, one picture", begin.elapsed());
    let note = if moment.now.me.is_none() { "Waiting for a flight" } else { "" };
    reply("200 OK", "application/json", format!("{{\"note\":\"{note}\",\"list\":[{list}]}}").as_bytes(), false)
}

/// The ground of a DCS map as a PNG. The last one is kept, because making it takes a moment.
fn ground(n: usize) -> Option<Arc<Vec<u8>>> {
    static LAST: Mutex<Option<(usize, Arc<Vec<u8>>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, d)) = last.as_ref().filter(|l| l.0 == n) {
        return Some(d.clone());
    }
    let paint = sortiescope::land::load(n)?.1;
    let mut d = Vec::new();
    let mut e = png::Encoder::new(&mut d, paint.wide as u32, paint.tall as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_compression(png::Compression::Fast);
    e.write_header().ok()?.write_image_data(paint.rgb.as_flattened()).ok()?;
    let d = Arc::new(d);
    *last = Some((n, d.clone()));
    Some(d)
}

/// What a device shows: a board as "board 0", or the key of one screen. The user can pick it for each device.
pub fn shows(o: &Opts, address: &str, phone: bool) -> String {
    match o.get(&format!("tab.as.{address}")) {
        "" if phone => o.get("tab.phone").into(),
        "" => format!("board {}", o.get("tab.board")),
        v => v.into(),
    }
}

/// A board or one screen as drawing orders.
fn picture(ctx: &egui::Context, size: Vec2, what: &str, m: &Moment, o: &Opts, things: Option<(&[Thing], &MapView)>) -> String {
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| layout(ui, Rect::from_min_size(Pos2::ZERO, size), what, &m.scene(o), o, things));
    out.textures_delta.clear(); // the browser has its own letters
    let mut s = String::new();
    let mut clip = Rect::NOTHING;
    for c in &out.shapes {
        if c.clip_rect != clip {
            clip = c.clip_rect;
            let r = clip.intersect(Rect::from_min_size(Pos2::ZERO, size));
            order(&mut s, format_args!("\"c\",{:.1},{:.1},{:.1},{:.1}", r.left(), r.top(), r.width().max(0.0), r.height().max(0.0)));
        }
        orders(&mut s, &c.shape);
    }
    s
}

/// The same for the preview in the app.
pub fn layout(ui: &egui::Ui, all: Rect, what: &str, s: &Scene, o: &Opts, things: Option<(&[Thing], &MapView)>) {
    let what = if what == "layers" {
        if let Some((things, view)) = things {
            let l = crate::scopes::Look::of(o, "");
            return trips::map(&crate::scopes::Pic::new(&ui.painter_at(all), all, 0, 1.0, l.text), s, view, &l, None, Some(&trips::Extra { rings: vec![], heat: None, plan: None, things: Some(things) }));
        }
        "route"
    } else {
        what
    };
    let Some(n) = what.strip_prefix("board ") else {
        return board::piece(ui, all.shrink(6.0), &Piece { kind: what.into(), ..board::blank() }, s);
    };
    let boards = Boards::load(o);
    let b = &boards.list[n.parse().unwrap_or(0usize).min(boards.list.len() - 1)];
    for p in &b.items {
        board::piece(ui, board::place(all.shrink(4.0), p.at), p, s);
    }
}

fn order(s: &mut String, a: std::fmt::Arguments) {
    if !s.is_empty() {
        s.push(',');
    }
    let _ = write!(s, "[{a}]");
}
fn color(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("\"#{r:02x}{g:02x}{b:02x}\"") } else if a == 0 { "0".into() } else { format!("\"rgba({r},{g},{b},{:.2})\"", a as f32 / 255.0) }
}
fn text(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => { o.push('\\'); o.push(c); }
            c if (c as u32) < 32 => o.push(' '),
            c => o.push(c),
        }
    }
    o + "\""
}
fn points<'a>(p: impl IntoIterator<Item = &'a Pos2>) -> String {
    p.into_iter().fold(String::new(), |mut s, p| { let _ = write!(s, ",{:.1},{:.1}", p.x, p.y); s })
}

fn orders(s: &mut String, shape: &Shape) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|x| orders(s, x)),
        Shape::Circle(c) => order(s, format_args!("\"o\",{:.1},{:.1},{:.1},{},{},{:.1}", c.center.x, c.center.y, c.radius, color(c.fill), color(c.stroke.color), c.stroke.width)),
        Shape::LineSegment { points: p, stroke } => order(s, format_args!("\"l\",{},{:.1}{}", color(stroke.color), stroke.width, points(p))),
        Shape::Path(p) => {
            if p.fill != Color32::TRANSPARENT {
                order(s, format_args!("\"p\",{}{}", color(p.fill), points(&p.points)));
            }
            if let (true, egui::epaint::ColorMode::Solid(c)) = (p.stroke.width > 0.0, &p.stroke.color) {
                let end = if p.closed { p.points.first() } else { None };
                order(s, format_args!("\"l\",{},{:.1}{}", color(*c), p.stroke.width, points(p.points.iter().chain(end))));
            }
        }
        Shape::Rect(r) => order(s, format_args!("\"r\",{:.1},{:.1},{:.1},{:.1},{},{},{},{:.1}", r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height(), r.corner_radius.nw, color(r.fill), color(if r.stroke.width > 0.0 { r.stroke.color } else { Color32::TRANSPARENT }), r.stroke.width)),
        // The ground: which one, and its corners top left, top right and bottom left.
        Shape::Mesh(m) if m.vertices.len() == 4 && matches!(m.texture_id, egui::TextureId::User(_)) => {
            let egui::TextureId::User(n) = m.texture_id else { return };
            order(s, format_args!("\"g\",{n}{}", points([0, 1, 3].map(|i| &m.vertices[i].pos))));
        }
        // Only our own convex shapes come as a mesh, with the corners in order.
        Shape::Mesh(m) if !m.vertices.is_empty() && m.texture_id == egui::TextureId::default() => order(s, format_args!("\"p\",{}{}", color(m.vertices[0].color), points(m.vertices.iter().map(|v| &v.pos)))),
        Shape::Text(t) => {
            let Some(part) = t.galley.job.sections.first() else { return };
            let c = t.override_text_color.unwrap_or(if part.format.color == Color32::PLACEHOLDER { t.fallback_color } else { part.format.color });
            let family = if part.format.font_id.family == egui::FontFamily::Name("big".into()) { "big" } else { "semi" };
            let (sin, cos) = t.angle.sin_cos();
            for row in &t.galley.rows {
                let Some(first) = row.row.glyphs.first() else { continue };
                let v = row.pos.to_vec2() + first.pos.to_vec2();
                let at = t.pos + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
                let words: String = row.row.glyphs.iter().map(|g| g.chr).collect();
                order(s, format_args!("\"t\",{:.1},{:.1},{:.3},{:.1},\"{family}\",{},{}", at.x, at.y, t.angle, part.format.font_id.size, color(c), text(&words)));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, path: &str, code: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\nX-Code: {code}\r\n\r\n").unwrap();
        let mut b = Vec::new();
        s.read_to_end(&mut b).unwrap();
        String::from_utf8_lossy(&b).into_owned()
    }

    #[test]
    fn serves_only_with_the_code_and_only_pictures() {
        std::env::set_var("SORTIESCOPE_TABLET", "42691");
        let shared = Arc::new(Mutex::new(Shared::default()));
        {
            let f = sortiescope::sample::flight();
            let story = Arc::new(sortiescope::facts::story(&f));
            let mut screens = Default::default();
            let now = sortiescope::now::now(&f, &mut screens, 60.0);
            let facts = sortiescope::facts::facts(&f, &story, &now, &screens);
            let mut s = shared.lock().unwrap();
            s.recorded = Some(Moment { now, facts, story, ..Default::default() });
            s.opts.set("tab.code", "123456");
            s.opts.set("tab.on", "1");
        }
        let link = start(shared.clone());
        std::thread::sleep(Duration::from_millis(900));
        assert!(get(42691, "/", "").contains("<title>Sortiescope"));
        assert!(get(42691, "/draw?w=1200&h=800", "").starts_with("HTTP/1.1 401"));
        let good = get(42691, "/draw?w=1200&h=800", "123456");
        let body = good.split_once("\r\n\r\n").unwrap().1;
        assert!(good.starts_with("HTTP/1.1 200") && body.contains("\"AIM-120C\"") && body.contains("Radar warning"), "{}", &good[..300.min(good.len())]);
        assert!(!body.contains("NaN") && !body.contains("inf"));
        let phone = get(42691, "/draw?w=390&h=800", "123456");
        assert!(phone.contains("Radar warning") && !phone.contains("Closing speed"));
        // A tablet that draws everything large is still a tablet, and the user has the last word.
        assert!(get(42691, "/draw?w=700&h=430&s=533", "123456").contains("Closing speed"));
        shared.lock().unwrap().opts.set("tab.as.127.0.0.1", "rwr");
        assert!(!get(42691, "/draw?w=1200&h=800&s=800", "123456").contains("Closing speed"));
        shared.lock().unwrap().opts.set("tab.as.127.0.0.1", "board 0");
        assert!(get(42691, "/draw?w=390&h=800&s=390", "123456").contains("Closing speed"));
        // A map brings the ground: first its place, then once the picture itself.
        shared.lock().unwrap().opts.set("tab.as.127.0.0.1", "route");
        let until = Instant::now() + Duration::from_secs(10);
        while !get(42691, "/draw?w=800&h=800", "123456").contains("[\"g\",0,") {
            assert!(Instant::now() < until, "no ground");
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(get(42691, "/ground?n=0", "").starts_with("HTTP/1.1 401") && get(42691, "/ground?n=99", "123456").starts_with("HTTP/1.1 404"));
        let d = ground(0).unwrap();
        println!("the ground is {} KB", d.len() / 1024);
        let r = png::Decoder::new(std::io::Cursor::new(&d[..])).read_info().unwrap();
        assert!(r.info().width > 3000 && r.info().height > 2000 && d.len() < 12_000_000);
        // Picked on the tablet itself: a board, a screen, or the full map with its own layers. The PC keeps its settings.
        let menu = get(42691, "/menu?show=board-1&look=0&lay=shells:0,flares:1", "123456");
        assert!(menu.contains("\"now\":\"board 1\"") && menu.contains("\"Dogfight\"") && menu.contains("[\"shells\",\"Gun rounds\",0]") && menu.contains("[\"flares\",\"Flares and chaff\",1]"), "{menu}");
        assert!(get(42691, "/menu?show=nonsense", "123456").contains("\"now\":\"route\"") && get(42691, "/menu", "").starts_with("HTTP/1.1 401"));
        let map = "/draw?w=800&h=500&show=layers&look=2&lay=&far=30000&x=1000&y=-500";
        get(42691, map, "123456");
        let wants = shared.lock().unwrap().wants.clone();
        assert!(wants.len() == 1 && wants[0].0 == "2|" && layers::get(&wants[0].1, "me", "ahead") == "10");
        let f = sortiescope::sample::flight();
        let y = sortiescope::fight::study(&f, &sortiescope::facts::story(&f));
        shared.lock().unwrap().recorded.as_mut().unwrap().things = crate::watch::on_maps(&wants, &f, &y, 60.0, 0.0);
        let full = get(42691, map, "123456");
        assert!(full.contains("[\"g\",0,") && full.contains(" kt") && !full.contains("NaN"), "speeds of the look are there");
        assert_eq!(layers::get(&shared.lock().unwrap().opts, "me", "ahead"), "30");
        assert_eq!(link.lock().unwrap().seen.len(), 1);
        assert!(get(42691, "/../Cargo.toml", "123456").starts_with("HTTP/1.1 404"));
        // Guessing stops soon, also for the right code.
        (0..10).for_each(|_| assert!(get(42691, "/draw", "000000").starts_with("HTTP/1.1 401")));
        assert!(get(42691, "/draw", "123456").starts_with("HTTP/1.1 429"));
        shared.lock().unwrap().opts.set("tab.on", "0");
        std::thread::sleep(Duration::from_millis(900));
        assert!(TcpStream::connect(("127.0.0.1", 42691)).is_err());
    }

    #[test]
    fn only_home_addresses_and_safe_text() {
        assert!(home("192.168.1.24".parse().unwrap()) && home("10.0.0.3".parse().unwrap()) && !home("8.8.8.8".parse().unwrap()));
        assert_eq!(text("a\"b\\\n"), "\"a\\\"b\\\\ \"");
        assert!(new_code().len() == 6 && new_code() != new_code());
    }
}
