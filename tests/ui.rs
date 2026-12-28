//! Runs on the pretend PC in src/sys/fake.rs: everywhere but Windows, and there with `--features pretend`.
#![cfg(any(not(windows), feature = "pretend"))]
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect};
use sidewall::{art, engine::*, pads::{Pad, PadEvent}, sound::Sound, store::*, sys::{self, fake_state::*}, ui::{menu::Menu, window_spot, App, Filter, Focus, Mode, Parts}};
use std::{fs, path::PathBuf, sync::{mpsc::*, Arc, OnceLock}, time::{Duration, Instant}};

mod pretend;
/// The pretend PC, made once for all of these.
fn root() -> &'static PathBuf { static R: OnceLock<PathBuf> = OnceLock::new(); R.get_or_init(|| pretend::build("ui")) }

struct T { ctx: egui::Context, app: App, e: Engine, rx: Receiver<Cmd>, pad: Sender<PadEvent>, news: Sender<News>, t: f64, size: egui::Vec2, seen: Vec<String>, focus: bool }
impl T {
    fn new(w: f32, h: f32, full: bool) -> T { T::with(w, h, full, vec![], |_| {}) }
    /// Opened with these programs already running.
    fn with(w: f32, h: f32, full: bool, up: Vec<String>, set: impl FnOnce(&mut Store)) -> T {
        root();
        for f in ["sidewall.json", "sidewall.json.bak"] { let _ = fs::remove_file(sidewall::data_dir().join(f)); }
        CALLS.lock().unwrap().clear(); *RUNNING.lock().unwrap() = up; STEAM_APP.lock().unwrap().clear();
        let ctx = egui::Context::default();
        let (tx, news) = channel();
        let mut s = Store::open(sidewall::data_dir().join("sidewall.json"));
        s.state.full = full;
        s.state.moved_in = 4;
        s.state.set_up = true;
        s.state.look.insert("fullView".into(), "wall".into());
        set(&mut s);
        let (mut e, cmd, rx, shared) = Engine::new(s, tx.clone(), Arc::new(|| {}), Default::default());
        e.start();
        let ((lt, loaded), (pad, pads)) = (channel(), channel());
        let app = App::new(&ctx, Parts { shared, cmd, news, loaded, loader: art::Loader::new(lt, || {}), sound: Sound::silent(), window: sys::Window::default(), pads, pad_on: Default::default(), pad_thread: None, engine: None });
        let mut t = T { ctx, app, e, rx, pad, news: tx, t: 1.0, size: vec2(w, h), seen: vec![], focus: true };
        t.run(5);
        t
    }
    fn go(&mut self, ev: Vec<Event>) {
        self.t += 1.0 / 60.0;
        let mut i = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.t), events: ev, focused: self.focus, ..Default::default() };
        self.app.take_tabs(&mut i);
        let app = &mut self.app;
        let o = self.ctx.run(i, |c| app.frame(c));
        self.seen = vec![];
        fn walk(s: &egui::Shape, out: &mut Vec<String>) { match s { egui::Shape::Text(t) => out.push(t.galley.text().into()), egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)), _ => {} } }
        o.shapes.iter().for_each(|s| walk(&s.shape, &mut self.seen));
        while let Ok(c) = self.rx.try_recv() { self.e.handle(c); }
    }
    fn run(&mut self, n: usize) { for _ in 0..n { self.go(vec![]); } }
    fn mv(&mut self, x: f32, y: f32) { self.go(vec![Event::PointerMoved(pos2(x, y))]); }
    fn press(&mut self, x: f32, y: f32, b: PointerButton) {
        self.mv(x, y);
        for p in [true, false] { self.go(vec![Event::PointerButton { pos: pos2(x, y), button: b, pressed: p, modifiers: Modifiers::NONE }]); }
        self.run(2);
    }
    fn click(&mut self, x: f32, y: f32) { self.press(x, y, PointerButton::Primary) }
    fn key(&mut self, k: Key) { self.go(vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }, Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]); self.run(2); }
    fn text(&mut self, s: &str) { for c in s.chars() { self.go(vec![Event::Text(c.into())]); } self.run(2); }
    fn pad(&mut self, p: Pad) { self.pad.send(PadEvent::Down(p)).unwrap(); self.go(vec![]); self.pad.send(PadEvent::Up(p)).unwrap(); self.run(2); }
    fn sel(&self) -> String { self.app.current().map(|g| g.name.clone()).unwrap_or_default() }
    fn sees(&self, s: &str) -> bool { self.seen.iter().any(|t| t.contains(s)) }
    fn settle(&mut self) { self.run(60); }
    fn calls(&self) -> Vec<String> { std::mem::take(&mut *CALLS.lock().unwrap()) }
    fn go_rects(&self) -> Vec<Rect> { self.app.go_rects.clone() }
    fn names(&self) -> Vec<String> { self.app.shown.iter().map(|&i| self.app.pool()[i].name.clone()).collect() }
}

// One test, because the pretend PC is shared.
#[test]
fn ui() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut t = T::new(1920.0, 1080.0, true);
    let names = t.names();
    assert!(names.len() > 20 && t.app.wall() && t.sel() == names[0]);
    t.settle();

    // ---- sliding: each slat opens as the mouse passes, once, in order, with one sound each
    t.mv(1100.0, 300.0);
    let (mut picks, k0) = (vec![t.sel()], t.app.knocks);
    let mut x = 1100.0;
    while x < 1860.0 { x += 6.0; t.mv(x, 300.0 + x % 3.0); if picks.last() != Some(&t.sel()) { picks.push(t.sel()); } }
    let at: Vec<usize> = picks.iter().map(|p| names.iter().position(|n| n == p).unwrap()).collect();
    assert!(at.windows(2).all(|w| w[1] > w[0]), "never goes back: {at:?}");
    assert!(at.len() > 8);
    let k = t.app.knocks - k0;
    assert!(k as usize >= picks.len() * 6 / 10 && k as usize <= picks.len(), "{k} sounds for {} games", picks.len());
    // A still mouse changes nothing
    t.mv(1000.0, 300.0); let s = t.sel(); t.settle(); assert_eq!(t.sel(), s);
    // Little jitters never flip back and forth
    let mut flips = 0;
    for x in (960..1500).step_by(7) { t.mv(x as f32, 300.0); t.settle(); let a = t.sel(); for d in [1.0, -1.0, 1.0, -1.0] { t.mv(x as f32 + d, 300.0); let b = t.sel(); if b != a { flips += 1; break; } } }
    assert!(flips < 12, "{flips}");
    // Going down to the buttons keeps the game
    t.mv(700.0, 300.0); t.settle(); t.mv(1300.0, 400.0); t.settle(); let s = t.sel();
    let mut y = 400.0; let mut x = 1300.0; while y < 1000.0 { y += 14.0; x -= 6.0; t.mv(x, y); } assert_eq!(t.sel(), s, "down to the bar");
    // Resting at the edge brings the rest in, then stops with the mouse
    t.key(Key::Home); t.settle(); t.mv(1500.0, 300.0); for x in 1500..1915 { if x % 5 == 0 { t.mv(x as f32, 300.0); } }
    for i in 0..600 { t.mv(1915.0 - (i % 2) as f32, 300.0); }
    assert_eq!(&t.sel(), names.last().unwrap());
    // Every game is reachable, and no width is ever lost
    t.key(Key::Home); assert_eq!(t.sel(), names[0]);
    for n in names.iter().skip(1) { t.key(Key::ArrowRight); assert_eq!(&t.sel(), n); }
    t.key(Key::ArrowRight); assert_eq!(t.sel(), names[0], "comes round");
    t.go(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -1.0), modifiers: Modifiers::NONE }]); assert_eq!(t.sel(), names[1]);

    // ---- Play uses the best launcher by itself; asking is there for anyone who turns it on
    t.key(Key::Home); t.settle();
    let i = names.iter().position(|n| n == "Counter-Strike 2").unwrap(); for _ in 0..i { t.key(Key::ArrowRight); }
    t.calls();
    t.e.handle(Cmd::Ask("steam:730".into(), true)); t.run(3);
    t.key(Key::Enter); assert!(matches!(t.app.menu(), Some(Menu::Choose(_))) && t.sees("How should Counter-Strike 2 start?")); assert!(t.calls().is_empty());
    t.key(Key::Escape); t.e.handle(Cmd::Ask("steam:730".into(), false)); t.run(3);
    t.key(Key::Enter); assert!(t.app.menu().is_none()); assert!(t.app.starting.is_some());
    assert!(t.calls().iter().any(|c| c.contains("steam://") && c.contains("730")), "started");
    t.key(Key::Enter); assert!(t.calls().iter().all(|c| !c.starts_with("open")), "not twice");
    t.run(60 * 50); assert!(t.app.starting.is_none());
    t.key(Key::Enter); assert!(t.app.menu().is_none()); assert!(t.calls().iter().any(|c| c.starts_with("open")), "remembered"); t.run(60 * 50);

    // ---- tune
    t.go(vec![]); t.key(Key::ArrowDown); assert_eq!(t.app.focus, Focus::Band(0)); t.key(Key::ArrowRight); t.key(Key::Enter);
    assert!(matches!(t.app.menu(), Some(Menu::Tune(_)))); t.run(3); assert!(t.sees("Apply") && t.sees("What matters here"), "{:?}", t.seen);
    let cfg = root().join(format!("C/Program Files (x86)/Steam/userdata/{}/730/local/cfg/cs2_video.txt", pretend::ACCOUNT)); let orig = fs::read(&cfg).unwrap();
    t.key(Key::ArrowDown); t.key(Key::ArrowDown); t.key(Key::Enter); // untick the first
    t.key(Key::ArrowUp); t.key(Key::Enter); t.run(3);
    assert!(fs::read(&cfg).unwrap() != orig, "applied {:?} {}", t.seen, cfg.display()); assert!(t.sees("Put it back") || t.sees("Undo"), "{:?}", t.seen);
    let mut n = 0; while !t.app.menu_label().contains("ut it back") && !t.app.menu_label().contains("ndo") && n < 40 { t.key(Key::ArrowDown); n += 1; }
    t.key(Key::Enter); t.run(3); assert!(fs::read(&cfg).unwrap() == orig, "undone");
    t.key(Key::Escape); assert!(t.app.menu().is_none());

    // ---- every menu opens, every row draws, at three sizes
    let id = t.app.current().unwrap().id.clone();
    for size in [vec2(1920.0, 1080.0), vec2(560.0, 420.0), vec2(1080.0, 1920.0)] {
        t.size = size; t.settle();
        for m in [Menu::Settings, Menu::Look, Menu::Hidden, Menu::Monitor, Menu::Power, Menu::Sure("restart", "Restart"), Menu::Pc, Menu::Game(id.clone()), Menu::Choose(id.clone()), Menu::Way(id.clone()), Menu::With(id.clone()), Menu::Args(id.clone()), Menu::Rename(id.clone()), Menu::Tune(id.clone()), Menu::More, Menu::Welcome, Menu::Report, Menu::Controls, Menu::Pick(id.clone()), Menu::Versions] {
            t.app.open(m.clone()); t.run(3);
            for _ in 0..16 { t.key(Key::ArrowDown); assert_eq!(t.app.menu(), Some(&m)); }
            t.key(Key::Escape); assert!(t.app.menu().is_none(), "{m:?}");
        }
    }
    t.size = vec2(1920.0, 1080.0); t.settle();

    // ---- rename by typing; letters go in the box, not the search
    t.app.open(Menu::Rename(id.clone())); t.run(3); t.text("My CS"); t.key(Key::Enter); t.run(3); assert_eq!(t.sel(), "My CS"); assert!(t.app.query.is_empty());
    t.app.open(Menu::Rename(id.clone())); t.run(3); t.key(Key::Backspace); t.key(Key::Enter); t.run(3); assert_eq!(t.sel(), "Counter-Strike 2");
    t.app.open(Menu::Args(id.clone())); t.run(3); t.text("-novid"); t.key(Key::ArrowDown); t.key(Key::Enter); t.run(3); assert_eq!(t.app.current().unwrap().args, "-novid");

    // ---- search
    t.text("tabletop"); assert_eq!(t.names(), ["Tabletop Simulator"]); t.key(Key::Backspace); assert_eq!(t.app.query, "tabletp".replace("tp", "to")); t.key(Key::Escape); assert_eq!(t.names().len(), names.len());
    t.text("zzzz"); assert!(t.names().is_empty() && t.sees("Nothing here is called")); t.key(Key::ArrowRight); t.key(Key::ArrowDown); t.key(Key::Enter); t.key(Key::Escape); t.key(Key::Escape); assert_eq!(t.names().len(), names.len());

    // ---- controller
    let names = t.names(); t.key(Key::Home); t.pad(Pad::Right); assert_eq!(t.sel(), names[1], "{:?} {:?} {}", t.app.focus, t.app.menu(), t.app.idle); t.pad(Pad::PageRight); assert_eq!(t.sel(), names[6]);
    t.pad(Pad::Options); assert!(matches!(t.app.menu(), Some(Menu::Game(_)))); t.pad(Pad::Back); t.pad(Pad::Settings); assert_eq!(t.app.menu(), Some(&Menu::Settings)); t.pad(Pad::Back);
    t.pad.send(PadEvent::Down(Pad::Right)).unwrap(); t.run(60); let far = names.iter().position(|n| *n == t.sel()).unwrap(); assert!((10..18).contains(&far), "held: {far}"); t.pad.send(PadEvent::Up(Pad::Right)).unwrap(); t.run(40); assert_eq!(names.iter().position(|n| *n == t.sel()).unwrap(), far);

    // ---- a game that is running
    t.key(Key::Home); RUNNING.lock().unwrap().extend(["steam".into(), "cs2".into()]); *STEAM_APP.lock().unwrap() = "730".into(); t.e.tick(); t.run(5);
    assert!(t.sees("Playing"), "{:?}", t.seen); assert_eq!(t.sel(), "Counter-Strike 2"); t.calls(); t.key(Key::Enter); assert!(t.calls().iter().all(|c| !c.starts_with("open"))); assert_eq!(t.app.menu_label(), "Keep playing"); t.key(Key::Enter); assert!(t.app.menu().is_none());
    RUNNING.lock().unwrap().clear(); STEAM_APP.lock().unwrap().clear(); t.e.tick(); t.e.tick(); t.run(5); assert!(!t.sees("Playing"));

    // ---- failure is said, not hidden
    let id = t.app.current().unwrap().id.clone(); t.app.play(None); t.run(1); t.news.send(News::Failed(id, "It wouldn't open.".into())).unwrap(); t.run(2); assert!(t.app.starting.is_none() && t.sees("It wouldn't open.")); t.run(60 * 7); assert!(!t.sees("It wouldn't open."));

    // ---- look choices all draw
    t.app.open(Menu::Look); t.run(3); for _ in 0..12 { for _ in 0..5 { t.key(Key::ArrowRight); t.run(4); } t.key(Key::ArrowDown); }
    t.key(Key::Escape); t.app.view.look.len(); t.e.handle(Cmd::LookReset); t.run(3);

    // ---- idle clock: only after a while, first touch only wakes
    t.run(1); t.key(Key::Home); let s = t.sel(); t.t += 60.0 * 40.0; t.run(120); assert!(t.app.idle && t.app.ambient > 0.9); t.key(Key::ArrowRight); assert!(!t.app.idle); assert!(t.sel() == s || t.app.ambient < 1.0);

    // ---- the normal window: a bookshelf unless covers were picked
    t.key(Key::F11); t.run(3); assert_eq!(t.app.mode(), Mode::Shelf); t.e.handle(Cmd::Look("windowView".into(), "covers".into())); t.size = vec2(1200.0, 760.0); t.settle(); assert!(!t.app.view.full && !t.app.wall());
    t.key(Key::Home); t.key(Key::ArrowDown); assert_eq!(t.sel(), names[7]); t.key(Key::ArrowUp); assert_eq!(t.sel(), names[0]);
    t.click(280.0, 150.0); assert_eq!(t.sel(), names[1]); t.run(40);
    t.press(450.0, 150.0, PointerButton::Secondary); assert!(matches!(t.app.menu(), Some(Menu::Game(_)))); assert_eq!(t.sel(), names[2]); t.click(100.0, 200.0); assert!(t.app.menu().is_none()); t.run(40);
    let n = names.iter().position(|n| n == "Apex Legends").unwrap(); assert_eq!(n, 4);
    t.click(760.0, 120.0); t.calls(); t.click(760.0, 120.0); assert!(t.app.menu().is_none() && t.sel() == "Apex Legends" && t.calls().iter().any(|c| c.contains("steam://") && c.contains("1172470")), "double-click starts it on Steam"); t.run(60 * 50);
    t.click(150.0, 36.0); assert_eq!(t.app.focus, Focus::Find); t.text("civ"); assert_eq!(t.names().len(), 1); t.calls(); t.key(Key::Enter); t.run(2); assert!(t.calls().iter().any(|c| c.contains("289070"))); t.run(60 * 50); t.key(Key::Escape); t.key(Key::Escape); assert_eq!(t.app.query, ""); assert_eq!(t.names().len(), names.len());
    t.click(515.0, 36.0); assert_eq!(t.app.filter, Filter::Tune); assert!(t.names().len() < names.len()); t.click(340.0, 36.0); assert_eq!(t.app.filter, Filter::All);
    for _ in 0..80 { t.go(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -1.0), modifiers: Modifiers::NONE }]); } t.settle(); assert!(t.sees(names.last().unwrap()));
    t.key(Key::End); assert_eq!(&t.sel(), names.last().unwrap());

    t.key(Key::Home); for i in 0..4 { t.key(Key::Tab); assert_eq!(t.app.focus, Focus::Band(i)); } t.key(Key::Enter); assert_eq!(t.app.menu(), Some(&Menu::Settings)); t.key(Key::ArrowUp); assert_eq!(t.app.menu_label(), "Close Sidewall"); t.key(Key::Escape);

    // Force it closed, from the same menu, and it's gone.
    RUNNING.lock().unwrap().push("RocketLeague".into()); t.e.tick(); t.run(5); t.text("rocket"); assert_eq!(t.sel(), "Rocket League"); t.calls();
    t.key(Key::Enter); t.key(Key::ArrowUp); assert_eq!(t.app.menu_label(), "Force it closed"); t.key(Key::Enter); wait(&mut t, |t| t.sees("is closed.")); assert_eq!(t.calls()[0], "close RocketLeague true");
    t.e.tick(); t.run(60 * 7); assert!(!t.sees("Playing") && !t.sees("is closed.")); t.key(Key::Escape);

    // ---- random hammering never breaks it
    let mut r = 12345u64; let mut rnd = |n: u64| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (r >> 33) % n };
    let ks = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Enter, Key::Escape, Key::Tab, Key::PageUp, Key::PageDown, Key::Home, Key::End, Key::Backspace, Key::F11];
    let ps = [Pad::Left, Pad::Right, Pad::Up, Pad::Down, Pad::Ok, Pad::Back, Pad::Tune, Pad::Options, Pad::Settings, Pad::PageLeft, Pad::PageRight];
    for i in 0..6000 {
        match rnd(12) { 0..=3 => t.key(ks[rnd(13) as usize]), 4 => t.text(["a", "z", " ", "e"][rnd(4) as usize]), 5 | 6 => t.pad(ps[rnd(11) as usize]), 7 | 8 => { let (x, y) = (rnd(t.size.x as u64), rnd(t.size.y as u64)); t.mv(x as f32, y as f32) } 9 => { let (x, y) = (rnd(t.size.x as u64), rnd(t.size.y as u64)); t.click(x as f32, y as f32) } 10 => t.size = [vec2(460.0, 380.0), vec2(1920.0, 1080.0), vec2(1080.0, 1920.0), vec2(3840.0, 2160.0)][rnd(4) as usize], _ => { if i % 9 == 0 { t.e.handle(Cmd::Rescan); } if i % 7 == 0 { t.t += 700.0; } t.go(vec![Event::PointerGone]) } }
    }

    // ---- where the window comes back
    let m = sys::monitors();
    assert_eq!(window_spot(Some(&[-1500, 50, 900, 600]), &m), [-1500, 50, 900, 600]);
    let d = window_spot(Some(&[9000, 50, 900, 600]), &m); assert!(d[0] >= 0 && d[0] + d[2] <= 1920 && d[1] >= 0, "{d:?}");
    let _ = (Duration::ZERO, Instant::now());
}

/// How long the processor spends on one frame of a sweep. Run with: cargo test --release --test ui cost -- --ignored --nocapture
#[test]
#[ignore]
fn cost() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut t = T::new(1920.0, 1080.0, true);
    for _ in 0..300 { std::thread::sleep(Duration::from_millis(10)); t.go(vec![]); }
    if std::env::var("SHELF").is_ok() { t.e.handle(Cmd::Look("fullView".into(), "shelf".into())); for _ in 0..300 { std::thread::sleep(Duration::from_millis(10)); t.go(vec![]); } }
    let mut ms = vec![];
    for k in 0..4 { t.key(Key::Home); t.settle(); for i in 0..102 { let x = 980.0 + 9.0 * i as f32 + k as f32; t.t += 1.0 / 144.0;
        let i = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, t.size)), time: Some(t.t), events: vec![Event::PointerMoved(pos2(x, 300.0))], ..Default::default() };
        let a = Instant::now(); let app = &mut t.app; let o = t.ctx.run(i, |c| app.frame(c)); let p = t.ctx.tessellate(o.shapes, 1.0); ms.push(a.elapsed().as_secs_f64() * 1e3); assert!(!p.is_empty()); } }
    ms.sort_by(f64::total_cmp);
    println!("{} frames: avg {:.2} ms, 95% under {:.2}, worst {:.2}", ms.len(), ms.iter().sum::<f64>() / ms.len() as f64, ms[ms.len() * 95 / 100], ms[ms.len() - 1]);
}

fn wait(t: &mut T, ok: impl Fn(&T) -> bool) { for _ in 0..500 { t.run(1); if ok(t) { return; } std::thread::sleep(Duration::from_millis(10)); } panic!("waited too long: {:?}", t.seen); }

#[test]
fn shelf_and_store() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut t = T::new(1920.0, 1080.0, true);
    t.e.handle(Cmd::Look("fullView".into(), "shelf".into())); t.settle();
    assert_eq!(t.app.mode(), Mode::Shelf);
    let names = t.names();
    // Everything you can play is on screen at once, none of it squeezed to nothing.
    for n in &names { assert!(t.sees(n.split(' ').next().unwrap()), "{n}"); }
    let widths = t.app.book_rects(); assert_eq!(widths.len(), names.len()); assert!(widths.iter().all(|r| r.width() > 40.0 && r.left() >= 0.0 && r.right() <= 1921.0 && r.bottom() <= 1080.0), "{widths:?}");
    // The mouse reaches every one without touching the edge of the screen, and what's under it is what opens.
    let mut got = std::collections::HashSet::new();
    for y in [300.0, 700.0] { let mut last = 0; for x in (20..1900).step_by(5) { t.mv(x as f32, y + (x % 2) as f32); t.run(6); let i = names.iter().position(|n| *n == t.sel()).unwrap(); assert!(i >= last || last == 0, "{last} then {i}"); last = i; got.insert(i); let r = t.app.book_rects()[i]; assert!(r.expand(4.0).contains(pos2(x as f32, y)), "{x} {y} {r:?}"); } }
    assert_eq!(got.len(), names.len());
    // Still mouse, still shelf; small jitters don't flip anything.
    for x in (30..1880).step_by(41) { t.mv(x as f32, 300.0); t.settle(); let a = t.sel(); t.mv(x as f32 + 1.0, 300.0); t.mv(x as f32, 300.0); assert_eq!(t.sel(), a); }
    // Down through a shelf in one go leaves the game alone.
    t.mv(300.0, 200.0); t.settle(); let a = t.sel(); let mut y = 200.0; while y < 1000.0 { y += 40.0; t.mv(300.0, y); } assert_eq!(t.sel(), a);
    // Keys: shelves, tabs and the bar are all reachable.
    t.key(Key::Home); t.key(Key::ArrowDown); assert!(names.iter().position(|n| *n == t.sel()).unwrap() >= names.len() / 2 - 1); t.key(Key::ArrowDown); assert_eq!(t.app.focus, Focus::Band(0)); t.key(Key::ArrowUp); t.key(Key::ArrowUp); assert_eq!(t.sel(), names[0]); t.key(Key::ArrowUp); assert_eq!(t.app.focus, Focus::Tabs(0));
    for _ in 0..3 { t.key(Key::ArrowRight); } t.key(Key::Enter); assert_eq!(t.app.filter, Filter::Owned); let owned = t.names(); assert!(owned.len() > 50 && t.app.book_rects().iter().all(|r| r.width() > 20.0), "{}", owned.len());
    // Installing hands over to Steam or Epic, remembers nothing, and says so.
    t.key(Key::ArrowDown); t.key(Key::Home); t.calls(); t.text("rust"); assert_eq!(t.sel(), "Rust"); t.key(Key::Enter); t.run(3); assert_eq!(t.calls(), ["open steam://store/252490"]); assert!(t.sees("Steam is opening its store page")); assert!(t.app.starting.is_none()); assert!(t.e.state().setups.is_empty());
    t.key(Key::Escape); t.text("death stranding"); t.key(Key::Enter); wait(&mut t, |_| !CALLS.lock().unwrap().is_empty()); assert_eq!(t.calls(), ["open com.epicgames.launcher://store/p/death-stranding"]);
    // No page of its own on Epic's list: a search for the name instead. Another account's games aren't here at all.
    t.key(Key::Escape); t.text("quiet harbor"); t.key(Key::Enter); wait(&mut t, |_| !CALLS.lock().unwrap().is_empty()); assert_eq!(t.calls(), ["open com.epicgames.launcher://store/browse?q=Quiet%20Harbor&sortBy=relevancy"]);
    for n in ["star battle", "little nightmares"] { t.key(Key::Escape); t.text(n); assert!(t.names().is_empty(), "{n}"); } t.key(Key::Escape); t.key(Key::Escape); assert_eq!(t.app.filter, Filter::All);
    // Searching from the front page finds uninstalled ones too, after the installed ones.
    t.text("grand theft"); assert!(t.app.pool()[t.app.shown[0]].kind == Kind::Owned || t.names().len() > 1); t.key(Key::Escape);

    // Playing straight out of a long search result, by button and by double-click. The list changes underneath.
    t.e.handle(Cmd::Way("steam:252950".into(), "steam".into()));
    for g in t.app.view.games.clone().iter().filter(|g| g.kind == Kind::Here) { if let Some(w) = g.ways.first() { t.e.handle(Cmd::Way(g.id.clone(), w.0.clone())); } } t.run(3);
    for view in ["shelf", "wall", "covers"] { t.e.handle(Cmd::Look("fullView".into(), view.into())); t.settle();
        for how in 0..3 { t.text("e"); assert!(t.names().len() > names.len()); t.settle(); let r = t.go_rects(); t.calls();
            if how == 0 && view != "covers" { t.click(r[0].center().x, r[0].center().y); } else if how == 1 { t.key(Key::Home); t.key(Key::Enter); } else { t.click(300.0, 300.0); t.click(300.0, 300.0); }
            assert!(t.app.query.is_empty() || t.app.menu().is_some() || view == "covers", "{view} {how}"); t.key(Key::Escape); t.key(Key::Escape); t.key(Key::Escape); t.run(60 * 50); } }
    t.e.handle(Cmd::Look("fullView".into(), "shelf".into())); t.settle();

    // ---- store
    t.key(Key::ArrowDown); assert_eq!(t.app.focus, Focus::Home); t.app.show(Filter::Store); wait(&mut t, |t| t.app.shown.len() > 30 && t.app.pool().iter().all(|g| g.art.hero.is_some()));

    assert!(t.sees("free on Epic") && ["Popular and free to play", "Best sellers on Steam"].iter().all(|r| t.app.view.shop.rows.iter().any(|x| x.0 == *r)) && !t.names().iter().any(|n| n == "Counter-Strike 2" || n == "Trial Only") && !t.names().iter().any(|n| n == "Steam Deck" || n == "Not on offer"));
    assert_eq!(t.sel(), "Unbeaten Path"); assert!(t.sees("Free until"), "{:?}", t.seen); t.calls(); t.key(Key::Enter); t.run(2); assert_eq!(t.calls(), ["open com.epicgames.launcher://store/p/unbeaten-path-1a2b"]);
    t.pad(Pad::Tune); t.pad(Pad::Options); assert!(t.app.menu().is_none());
    // A shop window: the picked game large at the top, rows of big cards under it. Resting on a card picks it.
    assert!(t.sees("Featured") && t.app.spotlight().is_some());
    let cards = t.app.store_rects(); assert!(cards.len() >= 4 && cards.iter().all(|c| c.1.width() > 300.0), "{cards:?}");
    for (i, r) in cards { if r.bottom() > 1000.0 { continue; } t.mv(r.center().x, r.center().y); t.run(30); assert_eq!(t.app.at_now(), i, "{r:?}"); assert_eq!(t.app.spotlight(), t.app.current().map(|g| g.id.clone())); }
    t.key(Key::Home); t.key(Key::ArrowDown); assert!(t.app.at_now() > 0); t.key(Key::ArrowUp); t.key(Key::ArrowUp); assert!(matches!(t.app.focus, Focus::Tabs(_))); t.key(Key::ArrowDown);
    t.text("elden"); t.key(Key::Enter); t.run(2); assert!(t.calls().is_empty(), "never opens what was picked before the search"); wait(&mut t, |t| t.names().len() == 3); assert_eq!(t.sel(), "ELDEN RING"); assert!(t.sees("$35.99, was $59.99")); t.calls(); t.key(Key::Enter); t.run(2); assert_eq!(t.calls(), ["open steam://store/1245620"]);
    t.key(Key::ArrowRight); t.key(Key::ArrowRight); assert!(t.sees("See price"));
    t.text("zzz"); wait(&mut t, |t| t.sees("can't be reached")); t.key(Key::Escape); wait(&mut t, |t| t.app.shown.len() > 30);
    t.key(Key::Escape); assert_eq!(t.app.filter, Filter::All); assert_eq!(t.names().len(), names.len());
    // Sizes, views and hammering
    let mut r = 99u64; let mut rnd = |n: u64| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (r >> 33) % n };
    let ks = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Enter, Key::Escape, Key::Tab, Key::PageUp, Key::PageDown, Key::Home, Key::End, Key::Backspace, Key::F11];
    for i in 0..5000 { match rnd(9) {
        0..=2 => t.key(ks[rnd(13) as usize]), 3 => t.text(["e", "l", "d", "z"][rnd(4) as usize]), 4 => { let (x, y) = (rnd(t.size.x as u64), rnd(t.size.y as u64)); t.mv(x as f32, y as f32) } 5 => { let (x, y) = (rnd(t.size.x as u64), rnd(t.size.y as u64)); t.click(x as f32, y as f32) }
        6 => t.size = [vec2(460.0, 380.0), vec2(1920.0, 1080.0), vec2(1080.0, 1920.0), vec2(3840.0, 1080.0)][rnd(4) as usize], 7 => t.app.show([Filter::All, Filter::Pinned, Filter::Tune, Filter::Owned, Filter::Store][rnd(5) as usize]),
        _ => { if i % 9 == 0 { t.e.handle(Cmd::Rescan); } let v = ["shelf", "wall", "covers"][rnd(3) as usize]; t.e.handle(Cmd::Look("fullView".into(), v.into())); t.e.handle(Cmd::Look("windowView".into(), v.into())); t.run(1); } } }
}

#[test]
fn moves_to_the_bookshelf_once() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    root(); let f = sidewall::data_dir().join("sidewall.json"); fs::create_dir_all(sidewall::data_dir()).unwrap();
    fs::write(&f, r#"{"Look":{"fullView":"wall","windowView":"covers","size":"small"},"Tuned":{"steam:730":[]},"MovedIn":3,"SetUp":true}"#).unwrap();
    let go = || { let (tx, _r) = channel(); let (mut e, _, _, _) = Engine::new(Store::open(sidewall::data_dir().join("sidewall.json")), tx, Arc::new(|| {}), Default::default()); e.start(); e };
    let mut e = go(); assert!(!e.state().look.contains_key("fullView") && !e.state().look.contains_key("windowView")); assert_eq!(e.state().look["size"], "small"); assert!(!e.state().tuned.is_empty());
    e.handle(Cmd::Look("fullView".into(), "wall".into())); let mut e = go(); assert_eq!(e.state().look["fullView"], "wall");
    let _ = fs::remove_file(f);
}

#[test]
fn a_strangers_first_start() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    root();
    for f in ["sidewall.json", "sidewall.json.bak"] { let _ = fs::remove_file(sidewall::data_dir().join(f)); }
    CALLS.lock().unwrap().clear();
    let (tx, news) = channel(); let (mut e, _, _, _) = Engine::new(Store::open(sidewall::data_dir().join("sidewall.json")), tx, Arc::new(|| {}), Default::default()); e.start();
    assert!(news.try_iter().any(|n| n == News::Welcome));
    assert!(CALLS.lock().unwrap().iter().all(|c| !c.starts_with("startup")), "never without asking");
    let v = e.view(); assert!(v.monitors.iter().any(|m| m.id == v.monitor && m.primary)); assert!(!v.full);
    let mut t = T::new(1200.0, 760.0, false); t.news.send(News::Welcome).unwrap(); t.run(3); assert!(t.sees("Welcome to Sidewall") && t.sees("Open Alpha 1")); t.key(Key::Escape); assert!(t.app.menu().is_none());
    sidewall::log("test", format!("{}/secret/x.exe", sys::folder(sys::Folder::Profile).display()));
    sidewall::log("test", r"E:\d\tools\x.exe C:/Users/D/y"); let r = sidewall::report("Card", 16);  assert!(r.contains("Open Alpha 1") && r.contains("(user folder)/secret") && !r.contains(&*sys::folder(sys::Folder::Profile).to_string_lossy()), "{r}");
    t.app.open(Menu::Report); t.run(3); t.key(Key::Enter); assert!(t.app.menu().is_none() && t.sees("Copied"));
}

#[test]
fn unreadable_settings_are_kept() {
    root();
    let d = std::env::temp_dir().join("sidewall-broken"); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
    let f = d.join("sidewall.json"); fs::write(&f, r#"{"Pinned": 5}"#).unwrap(); fs::write(d.join("sidewall.json.bak"), "{").unwrap();
    let s = Store::open(f.clone()); s.save();
    let kept: Vec<_> = fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("broken")).map(|e| fs::read_to_string(e.path()).unwrap()).collect();
    assert!(kept.len() >= 1 && kept.iter().any(|k| k.contains("Pinned")), "{kept:?}");
}
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sidewall was closed while a game was up, or was never open. It knows as soon as it opens, and can stop it.
#[test]
fn opened_while_playing() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let java = |n: &str| format!("javaw|javaw -Djava.library.path={}/C/Users/d/AppData/Roaming/PrismLauncher/instances/{n}/natives org.prismlauncher.EntryPoint", root().display());
    let plain = "javaw|javaw -Djava.library.path=C:/curse/natives net.minecraft.client.main.Main".to_string();
    let hub = |t: &T| t.app.view.games.iter().find(|g| g.hub).unwrap().id.clone();
    let zen = "prism:Cozy Vale";
    let stop = |t: &mut T, force: bool| { t.key(Key::Enter); assert!(matches!(t.app.menu(), Some(Menu::Stop(_))), "{:?}", t.seen); while t.app.menu_label() != if force { "Force it closed" } else { "Stop it" } { t.key(Key::ArrowDown); } t.calls(); t.key(Key::Enter); };

    // Cozy Vale on the shelf: open on it, with Stop, before a single look at what's running has gone by.
    let mut t = T::with(1200.0, 760.0, false, vec!["prismlauncher".into(), java("Cozy Vale")], |s| s.state.put_out(zen));
    assert_eq!(t.app.current().unwrap().id, zen);
    assert!(t.sees("Stop") && t.sees("Playing now") && !t.seen.iter().any(|s| s == "Play"), "{:?}", t.seen);
    // Looking at something else, it still says so on the shelf, and that game is still free to play.
    t.key(Key::End); t.settle(); assert!(t.sees("Playing") && t.seen.iter().any(|s| s == "Play"), "{:?}", t.seen);
    // Minecraft itself says Stop as well, and stops it.
    let id = hub(&t); t.app.select(id, sidewall::ui::How::Step); t.settle(); assert!(t.seen.iter().any(|s| s == "Stop"), "{:?}", t.seen);
    stop(&mut t, true); wait(&mut t, |t| t.sees("Cozy Vale is closed.")); assert_eq!(t.calls(), ["close javaw true"]);
    t.e.tick(); t.run(5); assert!(t.app.view.running.is_empty() && !t.seen.iter().any(|s| s == "Stop"));

    // Inside Minecraft: Minecraft is what's playing. Its own version says so too.
    let t = T::with(1200.0, 760.0, false, vec![java("Cozy Vale")], |_| {});
    assert_eq!(t.app.current().unwrap().id, hub(&t)); assert!(t.seen.iter().any(|s| s == "Stop"));
    assert!(t.app.view.running.iter().any(|r| r.0 == zen));

    // Two games at once are both known. Stopping plain Minecraft leaves Cozy Vale alone.
    let mut t = T::with(1200.0, 760.0, false, vec![java("Cozy Vale"), plain, "RocketLeague".into()], |s| s.state.put_out(zen));
    let up: Vec<String> = t.app.view.running.iter().map(|r| r.0.clone()).collect(); assert!(up.contains(&zen.to_string()) && up.contains(&hub(&t)) && up.len() == 3, "{up:?}");
    let id = hub(&t); t.app.select(id, sidewall::ui::How::Step); t.run(3);
    stop(&mut t, true); wait(&mut t, |t| t.sees("is closed.")); assert_eq!(t.calls(), ["close javaw true"]);
    assert!(RUNNING.lock().unwrap().iter().any(|n| n.contains("Cozy Vale")) && RUNNING.lock().unwrap().len() == 2);
    RUNNING.lock().unwrap().clear();
}

/// Started from its own shortcut while Sidewall is on a page without it, or while it's hidden.
#[test]
fn a_shortcut_works_from_any_page() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut t = T::new(1200.0, 760.0, false);
    let id = t.app.current().unwrap().id.clone();
    for (page, hidden) in [(Filter::Pinned, false), (Filter::Store, false), (Filter::Owned, false), (Filter::All, true)] {
        t.app.show(page);
        t.e.handle(Cmd::Hide(id.clone(), hidden));
        t.run(3);
        t.calls();
        t.news.send(News::Play(id.clone())).unwrap();
        t.run(3);
        assert!(!t.calls().is_empty(), "nothing started from {page:?}, hidden {hidden}");
        assert!(t.app.current().is_some() && t.app.filter == Filter::All);
        assert_eq!(t.app.current().unwrap().id == id, !hidden);
        t.app.starting = None;
        RUNNING.lock().unwrap().clear();
        t.e.tick();
        t.run(3);
    }
    t.e.handle(Cmd::Hide(id, false));
}

/// Windows can make a window smaller than it asks to be.
#[test]
fn a_sliver_of_a_window() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for view in ["shelf", "covers", "wall"] {
        let mut t = T::with(1200.0, 760.0, false, vec![], |s| { s.state.look.insert("windowView".into(), view.into()); });
        for page in [Filter::Store, Filter::Owned, Filter::All] { t.app.show(page); for size in [vec2(1.0, 1.0), vec2(140.0, 30.0), vec2(1200.0, 60.0), vec2(1200.0, 760.0)] { t.size = size; t.run(3); } }
        assert!(t.app.current().is_some());
    }
}
