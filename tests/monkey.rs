//! Someone who presses everything, and a disk that damages everything. Nothing may crash, whatever they do.
//! Runs for a few seconds each; MONKEY_SECS makes that longer and MONKEY_SEED picks another run.
#![cfg(any(not(windows), feature = "pretend"))]
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect};
use sidewall::{art, engine::*, pads::{Pad, PadEvent}, sound::Sound, store::Store, sys::{self, fake_state::*}, tuner::Goal, ui::{menu::Menu, App, Filter, Parts}};
use std::{fs, path::{Path, PathBuf}, sync::{mpsc::*, Arc, Mutex}, time::{Duration, Instant}};

mod pretend;
static LOCK: Mutex<()> = Mutex::new(());
static CRASHES: Mutex<Vec<String>> = Mutex::new(vec![]);

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 33) % n.max(1) as u64) as usize }
    fn of<'a, T>(&mut self, l: &'a [T]) -> &'a T { &l[self.roll(l.len())] }
    fn yes(&mut self) -> bool { self.roll(2) == 0 }
}
fn number(n: &str, or: u64) -> u64 { std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(or) }
/// Every crash counts, on the side threads too.
fn listen() { CRASHES.lock().unwrap().clear(); std::panic::set_hook(Box::new(|p| CRASHES.lock().unwrap().push(format!("{p}")))); }
fn fail(why: String) -> ! { let _ = std::panic::take_hook(); panic!("{why}") }
fn no_crash(did: &dyn std::fmt::Debug) { let c = std::mem::take(&mut *CRASHES.lock().unwrap()); if !c.is_empty() { fail(format!("{c:?}\nafter {did:?}")); } }

const KEYS: [Key; 18] = [Key::Enter, Key::Enter, Key::Escape, Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::PageUp, Key::PageDown, Key::Home, Key::End, Key::Backspace, Key::Tab, Key::F11, Key::F, Key::Space, Key::Delete, Key::A];
const PADS: [Pad; 12] = [Pad::Up, Pad::Down, Pad::Left, Pad::Right, Pad::Ok, Pad::Back, Pad::Tune, Pad::Options, Pad::Settings, Pad::PageLeft, Pad::PageRight, Pad::Pick];
const LOOKS: [(&str, &[&str]); 7] = [("windowView", &["shelf", "covers", "wall", "?"]), ("fullView", &["shelf", "covers", "wall"]), ("size", &["small", "medium", "large"]), ("order", &["recent", "most", "name"]), ("motion", &["off", "quick", "on"]), ("text", &["small", "large", "normal"]), ("idle", &["0.01", "off", "5"])];
const UP: [&str; 10] = ["steam", "cs2", "RocketLeague", "javaw", "prismlauncher", "FortniteClient-Win64-Shipping", "VALORANT", "RobloxPlayerBeta", "javaw|javaw -Djava.library.path=C:/x/natives net.minecraft.client.main.Main", "explorer"];

fn command(d: &mut Dice, ids: &[String]) -> Cmd {
    let id = if d.roll(12) == 0 { "nothing:here".to_string() } else { d.of(ids).clone() };
    let on = d.yes();
    match d.roll(32) {
        0 | 1 => Cmd::Launch { id, way: None }, 2 => Cmd::Launch { id, way: Some(d.of(&["steam", "epic", "prism", "file", "?"]).to_string()) },
        3 => Cmd::Stop(id, on), 4 => Cmd::Rescan, 5 => Cmd::FreshArt, 6 => Cmd::OwnedArt, 7 => Cmd::Pin(id, on), 8 => Cmd::Hide(id, on), 9 => Cmd::Shelf(id, on),
        10 => Cmd::Picture(id, PathBuf::from("nothing.png")), 11 => Cmd::ClearPicture(id), 12 => Cmd::Add(PathBuf::from(format!("C:/Games/{}.exe", d.roll(5)))),
        13 => Cmd::Remove(id), 14 => Cmd::Full(on), 15 => Cmd::Way(id, d.of(&["", "steam", "epic", "?"]).to_string()), 16 => Cmd::WayFile(id, on, "C:/Games/x.lnk".into()),
        17 => Cmd::Ask(id, on), 18 => Cmd::Args(id, "-x \"y\" \u{1F600}\n".into()), 19 => Cmd::Rename(id, d.of(&["", " ", "\u{1F600} \u{5D0}\u{4E2D}", "A name that goes on and on and on, long past the edge of anything it could fit on"]).to_string()),
        20 => Cmd::With(id, "C:/Tools/obs.exe".into()), 21 => Cmd::Without(id, "C:/Tools/obs.exe".into()),
        22 | 23 => { let l = d.of(&LOOKS); let v = d.of(l.1); Cmd::Look(l.0.into(), v.to_string()) } 24 => Cmd::LookReset, 25 => Cmd::Tune(id), 26 => Cmd::SetGoal(id, *d.of(&[Goal::Fps, Goal::Balanced, Goal::Looks])),
        27 => Cmd::Undo(id), 28 => Cmd::FullPower(id, on), 29 => Cmd::Shop(d.of(&["", "portal", "%&?"]).to_string()), 30 => Cmd::PcFix(d.of(&["hz:B", "mouse", "gamemode", "hz:Z", "?"]).to_string()), _ => Cmd::PcUndo,
    }
}

#[test]
fn presses_everything() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    pretend::build(&format!("monkey{}", number("MONKEY_SEED", 1)));
    listen();
    let (seed, secs) = (number("MONKEY_SEED", 1), number("MONKEY_SECS", 6));
    let start = Instant::now();
    let mut steps = 0;
    for round in 0.. {
        if start.elapsed().as_secs() >= secs { break; }
        let mut d = Dice(seed * 1000 + round);
        RUNNING.lock().unwrap().clear();
        let ctx = egui::Context::default();
        let (tx, news) = channel();
        // Settings carry over from round to round, however odd they've become.
        let (mut e, cmd, rx, shared) = Engine::new(Store::open(sidewall::data_dir().join("sidewall.json")), tx.clone(), Arc::new(|| {}), Default::default());
        let ((lt, loaded), (pad, pads)) = (channel(), channel());
        let mut app = App::new(&ctx, Parts { shared, cmd, news, loaded, loader: art::Loader::new(lt, || {}), sound: Sound::silent(), window: sys::Window::default(), pads, pad_on: Default::default(), pad_thread: None, engine: None });
        let (mut t, mut size, mut did) = (1.0, vec2(1200.0, 760.0), vec![]);
        for n in 0..500 {
            if start.elapsed().as_secs() >= secs { break; }
            if n == 3 { e.start(); } // the window is up before the games are
            t += if d.roll(150) == 0 { 700.0 } else { 1.0 / 60.0 };
            let at = pos2(d.roll(size.x as usize + 20) as f32 - 10.0, d.roll(size.y as usize + 20) as f32 - 10.0);
            let key = |key, repeat, modifiers| vec![Event::Key { key, physical_key: None, pressed: true, repeat, modifiers }, Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }];
            let (what, ev) = match d.roll(24) {
                0..=4 => { let k = *d.of(&KEYS); (format!("{k:?}"), key(k, d.roll(6) == 0, if d.roll(8) == 0 { Modifiers::CTRL } else { Modifiers::NONE })) }
                5..=8 => (format!("mouse {at:?}"), vec![Event::PointerMoved(at)]),
                9..=11 => { let button = if d.roll(4) == 0 { PointerButton::Secondary } else { PointerButton::Primary }; (format!("click {at:?} {button:?}"), [true, false].map(|pressed| Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE }).into()) }
                12 | 13 => { let p = *d.of(&PADS); let _ = pad.send(PadEvent::Down(p)); if d.roll(5) > 0 { let _ = pad.send(PadEvent::Up(p)); } (format!("{p:?}"), vec![]) }
                14 => { let s = d.of(&["m", "p", "z", " ", "\u{E9}", "\u{1F600}", "the"]).to_string(); (format!("type {s}"), vec![Event::Text(s)]) }
                15 => { let (x, y) = (d.roll(9) as f32 - 4.0, d.roll(9) as f32 - 4.0); (format!("wheel {x} {y}"), vec![Event::MouseWheel { unit: if d.yes() { MouseWheelUnit::Line } else { MouseWheelUnit::Point }, delta: vec2(x, y * 20.0), modifiers: Modifiers::NONE }]) }
                16 => { size = *d.of(&[vec2(460.0, 380.0), vec2(1200.0, 760.0), vec2(1920.0, 1081.0), vec2(1080.0, 1920.0), vec2(3840.0, 1080.0), vec2(140.0, 30.0), vec2(5120.0, 2880.0)]); (format!("size {size:?}"), vec![]) }
                17 | 18 => { let ids: Vec<String> = e.games().iter().map(|g| g.id.clone()).chain(["own:x".into()]).collect(); let c = command(&mut d, &ids); let s = format!("{c:?}"); e.handle(c); (s, vec![]) }
                19 => { let up: Vec<String> = (0..d.roll(4)).map(|_| d.of(&UP).to_string()).collect(); let s = format!("up {up:?}"); *RUNNING.lock().unwrap() = up; *STEAM_APP.lock().unwrap() = d.of(&["", "0", "730", "x"]).to_string(); if n > 3 { e.tick(); } (s, vec![]) }
                20 => { let f = *d.of(&[Filter::All, Filter::Pinned, Filter::Tune, Filter::Owned, Filter::Store]); app.show(f); (format!("{f:?}"), vec![]) }
                21 => { let id = e.games().get(d.roll(40)).map_or("x".into(), |g| g.id.clone()); let m = d.of(&[Menu::Settings, Menu::Look, Menu::Hidden, Menu::Monitor, Menu::Power, Menu::Hz, Menu::Pc, Menu::Game(id.clone()), Menu::Choose(id.clone()), Menu::Way(id.clone()), Menu::With(id.clone()), Menu::Args(id.clone()), Menu::Rename(id.clone()), Menu::Tune(id.clone()), Menu::More, Menu::Welcome, Menu::Report, Menu::Controls, Menu::Pick(id.clone()), Menu::Versions, Menu::Stop(id)]).clone(); let s = format!("{m:?}"); app.open(m); (s, vec![]) }
                _ => ("wait".into(), vec![]),
            };
            did.push(what);
            if did.len() > 25 { did.remove(0); }
            let mut i = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), events: ev, focused: d.roll(20) > 0, ..Default::default() };
            app.take_tabs(&mut i);
            let o = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let o = ctx.run(i, |c| app.frame(c));
                while let Ok(c) = rx.try_recv() { if !matches!(c, Cmd::Style) { e.handle(c); } }
                o
            }));
            no_crash(&(seed, round, n, &did));
            let lost = o.unwrap().shapes.iter().map(|s| &s.shape).find(|s| { if matches!(s, egui::Shape::Text(t) if t.galley.text().trim().is_empty()) { return false; } let r = s.visual_bounding_rect(); r.min.any_nan() || r.max.any_nan() }).map(|s| format!("{s:?}").chars().take(600).collect::<String>());
            if let Some(s) = lost { fail(format!("drew this nowhere, at {size:?}: {s}\nafter {did:?}")); }
            if !app.shown.is_empty() && app.current().is_none() { fail(format!("nothing picked, after {did:?}")); }
            steps += 1;
        }
    }
    let _ = std::panic::take_hook();
    println!("{steps} steps");
}

fn every_file(d: &Path, out: &mut Vec<PathBuf>) { for f in fs::read_dir(d).into_iter().flatten().flatten() { let p = f.path(); if p.is_dir() { every_file(&p, out); } else { out.push(p); } } }

#[test]
fn reads_damaged_files() {
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = pretend::build(&format!("damage{}", number("MONKEY_SEED", 1)));
    listen();
    let (tx, _news) = channel();
    let (mut e, _c, _rx, _s) = Engine::new(Store::open(sidewall::data_dir().join("sidewall.json")), tx, Arc::new(|| {}), Default::default());
    e.start();
    let mut all = vec![];
    every_file(&root.join("C"), &mut all);
    // Pictures are checked by the picture library itself; the rest is ours to read.
    all.retain(|f| fs::metadata(f).is_ok_and(|m| m.len() > 4) && !f.extension().is_some_and(|e| ["jpg", "png", "exe"].iter().any(|x| e == *x)));
    assert!(all.len() > 20);
    let (seed, secs) = (number("MONKEY_SEED", 1), number("MONKEY_SECS", 6));
    let (mut d, start, mut n) = (Dice(seed), Instant::now(), 0);
    while start.elapsed() < Duration::from_secs(secs) {
        let f = d.of(&all).clone();
        let Ok(good) = fs::read(&f) else { continue };
        let mut b = good.clone();
        match d.roll(5) {
            0 => b.truncate(d.roll(b.len())),
            1 => for _ in 0..=d.roll(8) { let i = d.roll(b.len()); b[i] = d.roll(256) as u8; },
            2 => { let i = d.roll(b.len()); for x in b.iter_mut().skip(i).take(4) { *x = 0xff; } }
            3 => { let (i, k) = (d.roll(b.len()), d.roll(64)); let bit: Vec<u8> = b[i..(i + k).min(good.len())].to_vec(); let at = d.roll(b.len()); b.splice(at..at, bit); }
            _ => b = vec![0; b.len()],
        }
        fs::write(&f, &b).unwrap();
        let what = (seed, n, f.display().to_string());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            e.handle(Cmd::Rescan);
            let ids: Vec<String> = e.games().iter().filter(|g| !g.owned).map(|g| g.id.clone()).collect();
            for _ in 0..3 { let id = d.of(&ids).clone(); e.handle(Cmd::Tune(id.clone())); if d.yes() { let k = e.view().tunes.get(&id).map(|t| t.report.items.iter().map(|i| i.key.clone()).collect()).unwrap_or_default(); e.handle(Cmd::Apply(id.clone(), k)); e.handle(Cmd::Undo(id)); } }
            let _ = Store::open(root.join("nowhere.json"));
        }));
        no_crash(&what);
        r.unwrap();
        fs::write(&f, &good).unwrap();
        n += 1;
    }
    let _ = std::panic::take_hook();
    println!("{n} damaged files");
}
