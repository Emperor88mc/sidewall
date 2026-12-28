//! Someone else's PC on the first day: no launchers, no games, no internet, and once with nowhere to save.
#![cfg(any(not(windows), feature = "pretend"))]
use eframe::egui::{self, vec2, Event, Key, Modifiers, Pos2, Rect};
use sidewall::{art, engine::*, sound::Sound, store::Store, sys, ui::{menu::Menu, App, Filter, Parts}};
use std::{fs, path::Path, sync::{mpsc::*, Arc}, time::Duration};

struct Pc { ctx: egui::Context, app: App, e: Engine, rx: Receiver<Cmd>, t: f64, seen: Vec<String> }
impl Pc {
    fn new() -> Pc {
        let ctx = egui::Context::default();
        let (tx, news) = channel();
        let (mut e, cmd, rx, shared) = Engine::new(Store::open(sidewall::data_dir().join("sidewall.json")), tx, Arc::new(|| {}), Default::default());
        let ((lt, loaded), (_, pads)) = (channel(), channel());
        let app = App::new(&ctx, Parts { shared, cmd, news, loaded, loader: art::Loader::new(lt, || {}), sound: Sound::silent(), window: sys::Window::default(), pads, pad_on: Default::default(), pad_thread: None, engine: None });
        e.start();
        let mut p = Pc { ctx, app, e, rx, t: 1.0, seen: vec![] };
        p.run(4);
        p
    }
    fn go(&mut self, events: Vec<Event>) {
        self.t += 1.0 / 60.0;
        let i = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 760.0))), time: Some(self.t), events, focused: true, ..Default::default() };
        let app = &mut self.app;
        let o = self.ctx.run(i, |c| app.frame(c));
        fn walk(s: &egui::Shape, out: &mut Vec<String>) { match s { egui::Shape::Text(t) => out.push(t.galley.text().into()), egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)), _ => {} } }
        self.seen.clear();
        o.shapes.iter().for_each(|s| walk(&s.shape, &mut self.seen));
        while let Ok(c) = self.rx.try_recv() { self.e.handle(c); }
    }
    fn run(&mut self, n: usize) { for _ in 0..n { self.go(vec![]); } }
    fn key(&mut self, key: Key) { for pressed in [true, false] { self.go(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]); } self.run(2); }
    fn sees(&self, s: &str) -> bool { self.seen.iter().any(|t| t.contains(s)) }
    fn page(&mut self, f: Filter) { self.app.show(f); self.run(5); }
}

fn every_menu(p: &mut Pc) {
    for m in [Menu::Settings, Menu::Look, Menu::Hidden, Menu::Monitor, Menu::Power, Menu::Pc, Menu::More, Menu::Report, Menu::Controls, Menu::Versions] {
        p.app.open(m.clone());
        p.run(3);
        for _ in 0..12 { p.key(Key::ArrowDown); }
        p.key(Key::Escape);
        assert!(p.app.menu().is_none(), "{m:?} won't close");
    }
}

#[test]
fn first_day() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bare");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("C")).unwrap();
    std::env::set_var("SIDEWALL_FAKE", &root);
    let mut p = Pc::new();
    assert!(p.sees("Welcome to Sidewall"), "{:?}", p.seen);
    p.key(Key::Escape);
    assert!(p.sees("No games found yet") && p.sees("Add a game"), "{:?}", p.seen);
    for f in [Filter::Pinned, Filter::Tune, Filter::Owned] { p.page(f); assert!(p.app.shown.is_empty() && !p.seen.is_empty()); }
    // The store says it can't be reached and offers another go.
    p.page(Filter::Store);
    for _ in 0..200 { if p.sees("Try again") { break; } std::thread::sleep(Duration::from_millis(20)); p.run(1); }
    assert!(p.sees("can't be reached") && p.sees("Try again"), "{:?}", p.seen);
    p.key(Key::Enter);
    p.page(Filter::All);
    every_menu(&mut p);
    p.app.play(None);
    p.run(3);
    // Adding a first game by hand is all it takes.
    let exe = root.join("C/Games/Mine/mine.exe");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "x").unwrap();
    p.e.handle(Cmd::Add(exe));
    p.run(5);
    assert_eq!(p.app.shown.len(), 1);
    p.key(Key::Enter);
    assert!(p.app.starting.is_some());
    p.e.handle(Cmd::Quit);
    drop(p);
    // It's there next time, without another welcome.
    let mut p = Pc::new();
    assert!(p.app.shown.len() == 1 && !p.sees("Welcome to Sidewall"));
    // Where settings go can't be written: it still works, for as long as it's open.
    let data = sidewall::data_dir();
    fs::remove_dir_all(&data).unwrap();
    fs::write(&data, "in the way").unwrap();
    let mut q = Pc::new();
    q.key(Key::Escape);
    every_menu(&mut q);
    q.page(Filter::Store);
    q.page(Filter::All);
    q.e.handle(Cmd::Quit);
    p.e.handle(Cmd::Quit);
    assert_eq!(fs::read_to_string(&data).unwrap(), "in the way");
}
