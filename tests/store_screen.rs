//! The store screen, drawn without a window from a made-up store. Runs anywhere, Windows included.
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect};
use sidewall::{art, engine::*, pads::{Pad, PadEvent}, shop::{Detail, Shop, Stage}, sound::Sound, sys, ui::{menu::Menu, App, Filter, Focus, Mode, Parts}};
use std::{collections::HashMap, sync::{mpsc::*, Arc, Mutex}};

struct T { ctx: egui::Context, app: App, shared: Shared, cmds: Receiver<Cmd>, _keep: (Sender<News>, Sender<PadEvent>), t: f64, size: egui::Vec2, seen: Vec<String>, sent: Vec<Cmd>, focus: bool }
impl T {
    fn new(view: View, w: f32, h: f32) -> T {
        let ctx = egui::Context::default();
        let shared: Shared = Arc::new(Mutex::new(Arc::new(view)));
        let (cmd, cmds) = channel();
        let (tx, news) = channel();
        let ((lt, loaded), (pad, pads)) = (channel(), channel());
        let app = App::new(&ctx, Parts { shared: shared.clone(), cmd, news, loaded, loader: art::Loader::new(lt, || {}), sound: Sound::silent(), window: sys::Window::default(), pads, pad_on: Default::default(), pad_thread: None, engine: None });
        let mut t = T { ctx, app, shared, cmds, _keep: (tx, pad), t: 1.0, size: vec2(w, h), seen: vec![], sent: vec![], focus: true };
        t.run(3);
        t
    }
    fn go(&mut self, ev: Vec<Event>) {
        self.t += 1.0 / 60.0;
        let mut i = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.t), events: ev, focused: self.focus, ..Default::default() };
        self.app.take_tabs(&mut i);
        let app = &mut self.app;
        let o = self.ctx.run(i, |c| app.frame(c));
        self.seen.clear();
        fn walk(s: &egui::Shape, out: &mut Vec<String>) { match s { egui::Shape::Text(t) => out.push(t.galley.text().into()), egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)), _ => {} } }
        o.shapes.iter().for_each(|s| walk(&s.shape, &mut self.seen));
        self.sent.extend(self.cmds.try_iter());
    }
    fn run(&mut self, n: usize) { for _ in 0..n { self.go(vec![]); } }
    fn mv(&mut self, p: Pos2) { self.go(vec![Event::PointerMoved(p)]); }
    fn click(&mut self, p: Pos2) { self.mv(p); for down in [true, false] { self.go(vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }]); } self.run(2); }
    fn key(&mut self, k: Key) { self.go(vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }, Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]); self.run(2); }
    fn sees(&self, s: &str) -> bool { self.seen.iter().any(|t| t.contains(s)) }
    fn sel(&self) -> String { self.app.current().map(|g| g.id.clone()).unwrap_or_default() }
    fn at(&self) -> usize { self.app.at_now() }
    fn change(&mut self, f: impl FnOnce(&mut View)) { let mut v = (**self.shared.lock().unwrap()).clone(); f(&mut v); *self.shared.lock().unwrap() = Arc::new(v); self.run(2); }
    fn took(&mut self) -> Vec<Cmd> { std::mem::take(&mut self.sent) }
}

fn item(n: usize, row: &str) -> Item {
    let (price, off, was, note, source) = match n % 4 { 0 => ("Free", 0, "$24.99", "until January 8", "Epic Games"), 1 => ("$9.99", 50, "$19.99", "", "Steam"), 2 => ("Free", 0, "", "", "Steam"), _ => ("$59.99", 0, "", "", "Steam") };
    let id = if source == "Steam" { format!("store:steam:{}", 1000 + n) } else { format!("store:epic:game-{n}:abc{n:03}") };
    Item { id, name: format!("{row} game {n}"), source: source.into(), price: price.into(), off, was: was.into(), note: note.into(), kind: Kind::Store, ..Default::default() }
}
fn front_page() -> Shop {
    let rows = [("Featured, and free on Epic", 5), ("On sale on Steam", 12), ("Popular and free to play", 7)];
    let mut s = Shop { stage: Stage::Ready, ..Default::default() };
    let mut n = 0;
    for (label, k) in rows { s.rows.push((label.into(), k)); for _ in 0..k { s.items.push(item(n, label.split(',').next().unwrap())); n += 1; } }
    s.blurbs.insert(s.items[0].id.clone(), "Epic's own words about it.".into());
    s
}
fn view(shop: Shop) -> View { View { shop: Arc::new(shop), games: Arc::new(vec![Item { id: "steam:1".into(), name: "A game you have".into(), source: "Steam".into(), ..Default::default() }]), ..Default::default() } }

#[test]
fn the_store_is_a_shop_window() {
    let mut t = T::new(view(front_page()), 1920.0, 1080.0);
    // A window opens on the bookshelf unless you've chosen otherwise.
    assert_eq!(t.app.mode(), Mode::Shelf);
    t.app.show(Filter::Store); t.run(3);
    assert_eq!(t.app.mode(), Mode::Store);
    let first = t.app.pool()[0].id.clone();
    assert_eq!(t.sel(), first);
    assert_eq!(t.app.spotlight(), Some(first.clone()));
    for s in ["Featured, and free on Epic", "On sale on Steam", "Free on Epic until January 8", "Epic's own words about it.", "See on Epic"] { assert!(t.sees(s), "{s}: {:?}", t.seen); }
    // Big cards, all the same size, in a row.
    let cards = t.app.store_rects();
    let row0: Vec<_> = cards.iter().filter(|c| c.0 < 5).collect();
    assert!(row0.len() >= 3 && row0.iter().all(|c| c.1.width() > 380.0 && (c.1.top() - row0[0].1.top()).abs() < 0.5), "{cards:?}");
    assert!(row0.windows(2).all(|w| w[1].1.left() > w[0].1.right()));
    // Its store page is asked for once it has been picked a moment.
    t.run(30);
    assert!(t.took().iter().any(|c| *c == Cmd::Detail(first.clone())));

    // The words and screenshots arrive.
    let steam = t.app.pool()[1].id.clone();
    t.key(Key::ArrowRight);
    assert_eq!(t.sel(), steam);
    t.run(30);
    t.change(|v| { let mut d = HashMap::new(); d.insert(steam.clone(), Arc::new(Detail { blurb: "A squad shooter.".into(), genres: "Action, Shooter".into(), date: "Out Nov 4, 2020".into(), by: "Respawn".into(), done: true, ..Default::default() })); v.details = Arc::new(d); });
    for s in ["A squad shooter.", "Action, Shooter   \u{b7}   Out Nov 4, 2020   \u{b7}   Respawn", "-50%", "$19.99", "$9.99", "See on Steam"] { assert!(t.sees(s), "{s}: {:?}", t.seen); }

    // Keys: along a row, down to the same place in the next, and out to the tabs and the bar at the ends.
    t.key(Key::ArrowDown); assert_eq!(t.at(), 6);
    t.key(Key::ArrowDown); assert_eq!(t.at(), 18);
    t.key(Key::ArrowDown); assert_eq!(t.app.focus, Focus::Band(0));
    t.key(Key::ArrowUp); t.key(Key::ArrowUp); assert_eq!(t.at(), 6);
    t.key(Key::ArrowUp); t.key(Key::ArrowUp); assert!(matches!(t.app.focus, Focus::Tabs(_)));
    t.key(Key::ArrowDown);
    // Rows turn to keep what's picked in view, and stop at their ends.
    t.key(Key::ArrowDown); for _ in 0..20 { t.key(Key::ArrowRight); } assert_eq!(t.at(), 16, "the last one on sale");
    t.run(60);
    let shown = t.app.store_rects();
    let r = shown.iter().find(|c| c.0 == 16).map(|c| c.1).expect("the picked card is drawn");
    assert!(r.left() >= 0.0 && r.right() <= 1920.0, "{r:?}");
    assert!(!shown.iter().any(|c| c.0 == 5), "the row has turned past its first card");
    t.key(Key::PageUp); assert!(t.at() < 16 && t.at() >= 5);

    // The mouse: resting on a card picks it, clicking the picked one opens its store page.
    t.key(Key::ArrowUp); t.run(60);
    let (n, r) = t.app.store_rects().into_iter().find(|c| c.0 == 2).unwrap();
    t.mv(r.center() - vec2(5.0, 5.0)); t.mv(r.center()); t.run(30);
    assert_eq!(t.at(), n);
    assert_eq!(t.app.spotlight(), Some(t.sel()));
    t.took();
    t.click(r.center());
    assert!(t.took().iter().any(|c| *c == Cmd::Visit(t.sel())), "opens the page");
    // A still mouse picks nothing while the keys move on.
    t.key(Key::ArrowRight); t.run(40); assert_eq!(t.at(), 3);

    // Every window size, from small to a TV standing on end.
    for (w, h) in [(460.0, 380.0), (800.0, 600.0), (1200.0, 760.0), (1080.0, 1920.0), (3840.0, 2160.0), (3840.0, 1080.0)] {
        t.size = vec2(w, h); t.run(5);
        let cards = t.app.store_rects();
        assert!(!cards.is_empty() && cards.iter().all(|c| c.1.width() > 20.0 && c.1.left() > -c.1.width() && c.1.right() < w + c.1.width()), "{w}x{h} {cards:?}");
        for k in [Key::ArrowDown, Key::ArrowRight, Key::PageDown, Key::ArrowUp, Key::ArrowLeft] { t.key(k); }
    }
}

#[test]
fn a_search_wraps_into_a_grid() {
    let mut s = Shop { stage: Stage::Ready, term: "portal".into(), rows: vec![("On Steam".into(), 11)], ..Default::default() };
    for n in 0..11 { s.items.push(Item { id: format!("store:steam:{}", 400 + n), name: format!("Portal {n}"), source: "Steam".into(), price: "See price".into(), kind: Kind::Store, ..Default::default() }); }
    let mut t = T::new(view(s), 1920.0, 1080.0);
    t.app.show(Filter::Store); t.run(3);
    // show() asks for the front page; put the search back as if it had come in.
    t.change(|v| { let mut s = (*v.shop).clone(); s.term = "portal".into(); v.shop = Arc::new(s); });
    t.run(3);
    let cards = t.app.store_rects();
    let top = cards.iter().map(|c| c.1.top()).fold(f32::MAX, f32::min);
    let cols = cards.iter().filter(|c| (c.1.top() - top).abs() < 0.5).count();
    assert!(cols >= 3 && cols < 11, "{cards:?}");
    t.key(Key::Home); t.key(Key::ArrowDown); assert_eq!(t.at(), cols, "down goes to the next line of results");
    t.run(60);
    let r = t.app.store_rects().into_iter().find(|c| c.0 == cols).map(|c| c.1).expect("the next line scrolls into view");
    assert!(r.left() < 200.0 && r.top() > 0.0 && r.bottom() < 1080.0, "{r:?}");
    let _ = pos2(0.0, 0.0);
}

#[test]
fn not_installed_is_as_big_as_ready() {
    let some = |k: usize, kind: Kind, id: &str| (0..k).map(|n| Item { id: format!("{id}:{n}"), name: format!("Game {n}"), source: "Steam".into(), kind, ..Default::default() }).collect::<Vec<_>>();
    for (w, h) in [(1190.0, 722.0), (1920.0, 1080.0), (1080.0, 1920.0)] {
        for (here, owned) in [(37, 117), (37, 5), (1, 60), (90, 12)] {
            let mut games = some(here, Kind::Here, "here"); games.extend(some(owned, Kind::Owned, "owned"));
            let mut t = T::new(View { games: Arc::new(games), look: [("motion".to_string(), "off".to_string())].into(), ..Default::default() }, w, h);
            t.change(|_| {}); t.run(5); // the list comes in
            let ready = t.app.book_rects();
            t.app.show(Filter::Owned); t.run(5);
            let not = t.app.book_rects();
            assert_eq!((ready.len(), not.len()), (here, owned));
            assert!((ready[0].height() - not[0].height()).abs() < 0.5, "{w}x{h} {here}/{owned}: shelves {} and {}", ready[0].height(), not[0].height());
            if here > 1 && owned > 1 { assert!((ready[0].width() - not[0].width()).abs() < 0.5, "{w}x{h} {here}/{owned}: previews {} and {}", ready[0].width(), not[0].width()); }
            // Every game can be reached, and the picked one's whole shelf is on screen.
            for _ in 0..owned { t.run(2); let r = t.app.book_rects()[t.at()]; assert!(r.top() >= 0.0 && r.bottom() <= h, "{w}x{h} {here}/{owned} at {}: {r:?}", t.at()); if t.at() + 1 == owned { break; } t.key(Key::ArrowRight); }
            assert_eq!(t.at(), owned - 1);
            // The wheel goes back up a shelf at a time.
            t.mv(pos2(w * 0.5, h * 0.4));
            for _ in 0..owned { t.go(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 1.0), modifiers: Modifiers::NONE }]); t.run(6); }
            if owned > here { assert!(t.app.book_rects()[0].top() >= 0.0, "back at the top"); }
        }
    }
}

fn typed(t: &mut T, s: &str) { for c in s.chars() { t.go(vec![Event::Text(c.to_string())]); } t.run(2); }

#[test]
fn a_page_with_nothing_on_it_offers_a_way_on() {
    let ready = |games: Vec<Item>| { let mut t = T::new(View { games: Arc::new(games), ready: true, ..Default::default() }, 1190.0, 722.0); t.change(|_| {}); t.run(3); t };
    let mine = || vec![Item { id: "steam:1".into(), name: "Portal 2".into(), source: "Steam".into(), ..Default::default() }];
    // A search that finds nothing goes on to Steam, by button or by Enter, with the same words.
    for by_mouse in [true, false] {
        let mut t = ready(mine());
        typed(&mut t, "hades");
        assert!(t.sees("Nothing here is called") && t.sees("Look for it on Steam"), "{:?}", t.seen);
        t.took();
        if by_mouse { let r = t.app.go_rects[0]; t.click(r.center()); } else { t.key(Key::Enter); }
        t.run(5);
        assert_eq!((t.app.filter, t.app.query.as_str()), (Filter::Store, "hades"));
        let sent = t.took();
        assert_eq!(sent.iter().filter(|c| **c == Cmd::Shop("hades".into())).count(), 1, "{sent:?}");
        assert!(!sent.iter().any(|c| matches!(c, Cmd::Launch { .. } | Cmd::Visit(_) | Cmd::AddGame)), "{sent:?}");
        t.key(Key::Escape); t.key(Key::Escape);
        assert_eq!((t.app.filter, t.app.query.as_str(), t.sel().as_str()), (Filter::All, "", "steam:1"), "Esc goes back to your games");
    }
    // A search that finds something still plays it.
    let mut t = ready(mine());
    typed(&mut t, "port"); assert!(!t.sees("Look for it on Steam")); t.took(); t.key(Key::Enter);
    assert!(t.took().iter().any(|c| matches!(c, Cmd::Launch { .. })) || matches!(t.app.menu(), Some(Menu::Choose(_))));
    // No games at all.
    let mut t = ready(vec![]);
    assert!(t.sees("Add a game")); t.took(); let r = t.app.go_rects[0]; t.click(r.center());
    assert_eq!(t.took().iter().filter(|c| **c == Cmd::AddGame).count(), 1);
    // A launcher picked by hand never turns into the button on an empty page.
    t.app.play(Some("steam".into())); t.run(2); assert!(!t.took().contains(&Cmd::AddGame));
    // Still looking: nothing to press yet.
    let mut t = T::new(View::default(), 1190.0, 722.0); t.run(3);
    assert!(t.sees("Looking for your games") && !t.sees("Add a game")); t.key(Key::Enter); assert!(!t.took().iter().any(|c| matches!(c, Cmd::AddGame | Cmd::Shop(_) | Cmd::Launch { .. })));
    // The store can't be reached.
    let mut t = T::new(view(Shop { stage: Stage::Offline, ..Default::default() }), 1190.0, 722.0);
    t.app.show(Filter::Store); t.run(3); t.took();
    assert!(t.sees("Try again")); let r = t.app.go_rects[0]; t.click(r.center());
    assert!(t.took().contains(&Cmd::Shop(String::new())));
}

#[test]
fn menus_read_well_at_any_size() {
    let mut t = T::new(View { games: Arc::new(vec![Item { id: "steam:1".into(), name: "Portal 2".into(), source: "Steam".into(), ..Default::default() }]), ready: true, ..Default::default() }, 1190.0, 722.0);
    t.change(|_| {}); t.run(3);
    t.app.open(Menu::Welcome); t.run(3);
    assert!(t.sees("Welcome to Sidewall") && t.sees("double-click one to play it") && t.sees("Open Alpha 1"), "{:?}", t.seen);
    assert_eq!(t.app.menu_label(), "Got it"); t.key(Key::Enter); assert!(t.app.menu().is_none());
    t.app.open(Menu::Settings); t.run(3);
    t.key(Key::ArrowUp); assert_eq!(t.app.menu_label(), "Close Sidewall", "the last thing in the list");
    for _ in 0..40 { if t.app.menu_label() == "Controls" { break; } t.key(Key::ArrowDown); }
    t.key(Key::Enter); assert_eq!(t.app.menu(), Some(&Menu::Controls));
    assert!(["Double-click", "Just start typing", "F11", "Right-click"].iter().all(|s| t.sees(s)), "{:?}", t.seen);
    t.key(Key::Enter); assert_eq!(t.app.menu(), Some(&Menu::Settings)); t.key(Key::Escape); assert!(t.app.menu().is_none());
    // How it opens with Windows is only asked once it does.
    t.app.open(Menu::Settings); t.run(3); let has = |t: &T| t.app.menu_rows(&Menu::Settings).unwrap().1.iter().any(|r| format!("{r:?}").contains("When it does"));
    assert!(!has(&t)); t.change(|v| v.startup = true); assert!(has(&t)); t.key(Key::Escape);
    let id = "steam:1".to_string();
    for (w, h) in [(460.0, 380.0), (1190.0, 722.0), (1920.0, 1080.0), (1080.0, 1920.0)] {
        t.size = vec2(w, h);
        for m in [Menu::Settings, Menu::Look, Menu::Hidden, Menu::Monitor, Menu::Power, Menu::Pc, Menu::Controls, Menu::More, Menu::Welcome, Menu::Report, Menu::Game(id.clone()), Menu::Choose(id.clone()), Menu::Way(id.clone()), Menu::With(id.clone()), Menu::Rename(id.clone()), Menu::Tune(id.clone())] {
            t.app.open(m.clone()); t.run(3);
            for _ in 0..25 { t.key(Key::ArrowDown); }
            assert_eq!(t.app.menu(), Some(&m), "{w}x{h}"); t.key(Key::Escape); assert!(t.app.menu().is_none(), "{w}x{h} {m:?}");
        }
    }
}

fn library(n: usize) -> Vec<Item> {
    let day = 86400; let now = sidewall::now();
    // The first ten were played this week, the rest longer and longer ago, and a few never.
    let mut v: Vec<Item> = (0..n).map(|i| Item { id: format!("steam:{i}"), name: format!("Game {i}"), source: "Steam".into(), way: Some("steam".into()), ways: vec![("steam".into(), "Steam".into(), String::new())], last: if i < 10 { now - day * (i as i64 / 2) } else if i % 7 == 0 { 0 } else { now - day * (20 + i as i64 * 5) }, ..Default::default() }).collect();
    v.push(Item { id: "hidden".into(), name: "Hidden".into(), hidden: true, ..Default::default() });
    v.push(Item { id: "owned".into(), name: "Owned".into(), kind: Kind::Owned, ..Default::default() });
    v
}
fn shelf(n: usize, w: f32, h: f32) -> T { let mut t = T::new(View { games: Arc::new(library(n)), ready: true, ..Default::default() }, w, h); t.change(|_| {}); t.run(3); t.took(); t }
fn launched(c: &[Cmd]) -> Vec<String> { c.iter().filter_map(|c| match c { Cmd::Launch { id, .. } => Some(id.clone()), _ => None }).collect() }

#[test]
fn what_should_i_play() {
    let mut t = shelf(37, 1190.0, 722.0);
    assert!(t.sees("What should I play?"));
    let b = t.app.pick_rect.unwrap().center();
    // It passes a good few games, slowing down, and only then says which.
    t.click(b); assert!(t.app.spinning() && t.app.menu().is_none());
    let (mut passed, mut frames) = (vec![t.sel()], 0);
    while t.app.spinning() { t.mv(pos2(300.0 + frames as f32 % 90.0, 400.0)); frames += 1; if *passed.last().unwrap() != t.sel() { passed.push(t.sel()); } assert!(frames < 400, "never stops"); }
    assert!(passed.len() >= 9 && (90..330).contains(&frames), "{} games in {frames} frames", passed.len());
    let id = t.sel();
    assert_eq!(t.app.menu(), Some(&Menu::Pick(id.clone())));
    t.run(1); assert!(t.sees("How about Game") && t.sees("Something else") && t.took().iter().all(|c| !matches!(c, Cmd::Launch { .. })), "nothing starts by itself");
    // Moving the mouse across the shelf doesn't lose the pick.
    for x in 0..60 { t.mv(pos2(20.0 + x as f32 * 10.0, 300.0)); } assert_eq!(t.sel(), id);
    t.key(Key::Enter); assert_eq!(launched(&t.took()), [id]); assert!(t.app.menu().is_none());

    // Something else, over and over: never this week's games, hidden ones or ones that aren't installed, and no repeats until all have had a go.
    let mut t = shelf(37, 1190.0, 722.0);
    let mut had = std::collections::HashSet::new();
    t.app.start_pick();
    for k in 0..27 {
        t.run(2); t.key(Key::Enter); // the second press hurries it along
        let id = t.sel(); assert_eq!(t.app.menu(), Some(&Menu::Pick(id.clone())), "pick {k}");
        let n: usize = id.strip_prefix("steam:").expect("one that's installed").parse().unwrap();
        assert!(n >= 10, "{id} was played this week"); assert!(had.insert(id), "a repeat, after {k}");
        t.key(Key::ArrowDown); assert_eq!(t.app.menu_label(), "Something else"); t.key(Key::Enter); assert!(t.app.spinning());
    }
    assert!(launched(&t.took()).is_empty());
    // Esc calls it off, typing goes to the search, and a click hurries it.
    t.key(Key::Escape); assert!(!t.app.spinning() && t.app.menu().is_none());
    t.app.start_pick(); t.run(5); typed(&mut t, "game 3"); t.run(300); assert!(!t.app.spinning() && t.app.menu().is_none()); assert_eq!(t.app.query, "game 3");
    t.app.start_pick(); assert_eq!(t.app.query, ""); t.run(5); t.click(pos2(400.0, 300.0)); assert!(matches!(t.app.menu(), Some(Menu::Pick(_))));
    t.key(Key::Escape);
    // Games vanishing half way are no trouble.
    t.app.start_pick(); t.run(10); t.change(|v| v.games = Arc::new(library(3))); t.run(400); assert!(!t.app.spinning());
    t.key(Key::Escape); t.app.start_pick(); t.run(10); t.change(|v| v.games = Arc::new(vec![])); t.run(400); assert!(!t.app.spinning() && t.app.menu().is_none());
}

#[test]
fn picking_works_from_anywhere() {
    for (w, h) in [(460.0, 380.0), (1190.0, 722.0), (1920.0, 1080.0), (1080.0, 1920.0)] { for full in ["shelf", "wall", "covers"] { for n in [2, 3, 37, 200] {
        let mut t = shelf(n, w, h);
        t.change(|v| { v.full = true; v.look.insert("fullView".into(), full.into()); });
        if let Some(b) = t.app.pick_rect { assert!(b.left() > 0.0 && b.right() < w); }
        // Settings always has it.
        t.app.open(Menu::Settings); t.run(2); t.key(Key::ArrowDown); assert_eq!(t.app.menu_label(), "What should I play?"); t.key(Key::Enter); assert!(t.app.spinning());
        for _ in 0..400 { if !t.app.spinning() { break; } t.run(1); } assert!(matches!(t.app.menu(), Some(Menu::Pick(_))), "{w}x{h} {full} {n}"); assert_eq!(t.app.menu(), Some(&Menu::Pick(t.sel())));
    } } }
    // From the store, and with a controller.
    let mut t = shelf(37, 1190.0, 722.0);
    t.app.show(Filter::Store); t.run(3); t._keep.1.send(PadEvent::Down(Pad::Pick)).unwrap(); t._keep.1.send(PadEvent::Up(Pad::Pick)).unwrap(); t.run(400);
    assert_eq!(t.app.filter, Filter::All); assert_eq!(t.app.menu(), Some(&Menu::Pick(t.sel())));
    t.key(Key::Escape);
    // Up to the tabs and along.
    t.app.focus = Focus::Tabs(4); t.key(Key::ArrowRight); assert_eq!(t.app.focus, Focus::Tabs(5)); t.key(Key::ArrowRight); assert_eq!(t.app.focus, Focus::Tabs(5)); t.key(Key::Enter); assert!(t.app.spinning());
    // No motion means no spin.
    let mut t = shelf(37, 1190.0, 722.0); t.change(|v| { v.look.insert("motion".into(), "off".into()); }); t.app.start_pick(); t.run(40); assert!(matches!(t.app.menu(), Some(Menu::Pick(_))));
    // One game, or none, is nothing to choose between.
    for n in [0, 1] { let mut t = shelf(n, 1190.0, 722.0); assert!(!t.sees("What should I play?") && t.app.pick_rect.is_none()); t.app.start_pick(); t.run(5); assert!(!t.app.spinning()); }
}

/// Minecraft with `n` versions inside, and the first of them on the shelf.
fn mined(n: usize) -> Vec<Item> {
    let w = |id: &str, l: &str| (id.to_string(), l.to_string(), String::new());
    let mut v = library(12);
    v.push(Item { id: "xbox:mc".into(), name: "Minecraft".into(), source: "Minecraft".into(), hub: true, ask: true, auto: true, way: Some("xbox".into()), ways: vec![w("xbox", "Minecraft Launcher"), w("app-prism-launcher", "Open Prism Launcher"), w("app-curseforge", "Open CurseForge")], last: sidewall::now(), ..Default::default() });
    v.extend((0..n).map(|i| Item { id: format!("prism:{i}"), name: format!("Pack {i}"), source: "Minecraft".into(), inside: true, hidden: i > 0, pinned: i == 0, auto: true, way: Some("prism".into()), ways: vec![w("prism", "Straight into the game"), w("prism-open", "Open Prism Launcher")], last: sidewall::now() - i as i64 * 86400, seconds: 7200, ..Default::default() }));
    v
}

#[test]
fn one_minecraft_to_pick_from() {
    let start = || { let mut t = T::new(View { games: Arc::new(mined(25)), ready: true, ..Default::default() }, 1190.0, 722.0); t.change(|_| {}); t.run(3); t.took(); t };
    let find = |t: &mut T, label: &str| { for _ in 0..80 { if t.app.menu_label() == label { return; } t.key(Key::ArrowDown); } panic!("no {label}"); };
    let mut t = start();
    // One Minecraft and the one that's out; the rest are inside.
    let names: Vec<_> = t.app.shown.iter().map(|&i| t.app.pool()[i].name.clone()).collect();
    assert_eq!((names.iter().filter(|n| *n == "Minecraft").count(), names.iter().filter(|n| n.starts_with("Pack")).count()), (1, 1), "{names:?}");
    // Play asks which. A launcher opens it, and the game shown as starting is Minecraft.
    typed(&mut t, "minecraft"); t.key(Key::Enter);
    assert_eq!(t.app.menu(), Some(&Menu::Choose("xbox:mc".into()))); assert!(t.sees("Which Minecraft?") && t.sees("Straight into a version") && t.sees("On the shelf"), "{:?}", t.seen);
    find(&mut t, "Open CurseForge"); t.key(Key::Enter);
    assert!(t.took().contains(&Cmd::Launch { id: "xbox:mc".into(), way: Some("app-curseforge".into()) }) && t.app.starting.as_ref().unwrap().0 == "xbox:mc");
    // It asks again next time. A version inside starts straight away, and shows as Minecraft.
    let mut t = start();
    t.app.open(Menu::Choose("xbox:mc".into())); t.run(2); find(&mut t, "Pack 7"); t.key(Key::Enter);
    assert_eq!(launched(&t.took()), ["prism:7"]); assert_eq!((t.sel().as_str(), t.app.starting.as_ref().unwrap().0.as_str()), ("xbox:mc", "xbox:mc")); assert!(t.app.query.is_empty());
    // One on the shelf shows as itself.
    let mut t = start();
    t.app.open(Menu::Choose("xbox:mc".into())); t.run(2); find(&mut t, "Pack 0"); t.key(Key::Enter);
    assert_eq!(launched(&t.took()), ["prism:0"]); assert_eq!(t.sel(), "prism:0");
    // Searching finds the ones inside too, and plays them.
    let mut t = start();
    typed(&mut t, "pack 12"); assert_eq!(t.sel(), "prism:12"); t.key(Key::Enter); assert_eq!(launched(&t.took()), ["prism:12"]); assert_eq!(t.sel(), "xbox:mc");
    // Putting one out on the shelf, and back.
    let mut t = start();
    t.app.open(Menu::Choose("xbox:mc".into())); t.run(2); find(&mut t, "Keep a version on the shelf"); t.key(Key::Enter); assert_eq!(t.app.menu(), Some(&Menu::Versions));
    find(&mut t, "Pack 3"); t.key(Key::Enter); assert!(t.took().contains(&Cmd::Shelf("prism:3".into(), true)));
    find(&mut t, "Pack 0"); t.key(Key::Enter); assert!(t.took().contains(&Cmd::Shelf("prism:0".into(), false)));
    for (id, label, on) in [("prism:0", "Put back inside Minecraft", false), ("prism:5", "Keep on the shelf", true)] { let mut t = start(); t.app.open(Menu::Game(id.into())); t.run(2); find(&mut t, label); t.key(Key::Enter); assert!(t.took().contains(&Cmd::Shelf(id.into(), on))); assert!(t.app.menu().is_none()); }
    // They don't clutter the hidden games.
    let rows = format!("{:?}", start().app.menu_rows(&Menu::Hidden)); assert!(rows.contains("Hidden") && !rows.contains("Pack"), "{rows}");
    for (w, h) in [(460.0, 380.0), (1920.0, 1080.0), (1080.0, 1920.0)] { let mut t = start(); t.size = vec2(w, h); for m in [Menu::Choose("xbox:mc".into()), Menu::Versions, Menu::Game("xbox:mc".into())] { t.app.open(m.clone()); t.run(2); for _ in 0..40 { t.key(Key::ArrowDown); } assert_eq!(t.app.menu(), Some(&m)); t.key(Key::Escape); } }
}

#[test]
fn a_game_can_be_stopped() {
    let mut t = shelf(12, 1190.0, 722.0);
    let id = t.sel();
    t.key(Key::Enter); assert_eq!(launched(&t.took()), [id.clone()]); assert!(t.sees("Cancel"), "{:?}", t.seen);
    // A second click straight after Play is a double-click, not a change of mind.
    t.run(20); t.key(Key::Enter); assert!(t.app.starting.is_some() && !t.took().contains(&Cmd::Stop(id.clone(), false)));
    t.run(90); t.key(Key::Enter); assert!(t.app.starting.is_none() && t.sees("Called off.") && t.sees("Play")); assert!(t.took().contains(&Cmd::Stop(id.clone(), false)));
    // The engine saying it's only a launcher, or that it came to nothing, ends the wait too.
    t.key(Key::Enter); assert!(t.app.starting.is_some()); t._keep.0.send(News::Failed(id.clone(), "Prism Launcher is opening.".into())).unwrap(); t.run(2); assert!(t.app.starting.is_none() && t.sees("Prism Launcher is opening."));
    // While it's up: Stop, which asks first and has the harmless answer picked.
    for (label, force) in [("Stop it", false), ("Force it closed", true)] {
        let (i, since) = (id.clone(), sidewall::now()); t.change(|v| v.running = vec![(i, since)]); t.took();
        assert!(t.sees("Stop") && t.sees("Playing now"), "{:?}", t.seen);
        t.key(Key::Enter); assert_eq!(t.app.menu(), Some(&Menu::Stop(id.clone()))); assert_eq!(t.app.menu_label(), "Keep playing");
        t.key(Key::Enter); assert!(t.app.menu().is_none() && t.took().iter().all(|c| !matches!(c, Cmd::Stop(..) | Cmd::Launch { .. })));
        let r = t.app.go_rects[0]; t.click(r.center()); assert_eq!(t.app.menu(), Some(&Menu::Stop(id.clone())));
        while t.app.menu_label() != label { t.key(Key::ArrowDown); } t.key(Key::Enter);
        assert!(t.took().contains(&Cmd::Stop(id.clone(), force)) && t.app.menu().is_none());
    }
    // If the game closes by itself, the question goes away.
    t.app.open(Menu::Stop(id.clone())); t.run(2); assert!(t.app.menu().is_some()); t.change(|v| v.running = vec![]); assert!(t.app.menu().is_none());
}

/// A page that won't load says so, and is asked for again after a while.
#[test]
fn a_page_that_fails_is_tried_again() {
    let mut t = T::new(view(front_page()), 1920.0, 1080.0);
    t.app.show(Filter::Store); t.run(3);
    t.key(Key::ArrowRight); t.run(30);
    let id = t.sel();
    assert!(t.sees("Fetching the store page."));
    let asked = |c: &[Cmd]| c.iter().filter(|c| **c == Cmd::Detail(id.clone())).count();
    assert_eq!(asked(&t.took()), 1);
    t.change(|v| v.details = Arc::new(HashMap::from([(id.clone(), Arc::new(Detail { failed: true, done: true, ..Default::default() }))])));
    assert!(t.sees("isn't loading right now") && !t.sees("Fetching"), "{:?}", t.seen);
    t.run(60 * 15); assert_eq!(asked(&t.took()), 0);
    t.run(60 * 8); assert_eq!(asked(&t.took()), 1);
    t.change(|v| v.details = Arc::new(HashMap::from([(id.clone(), Arc::new(Detail { blurb: "Here at last.".into(), done: true, ..Default::default() }))])));
    assert!(t.sees("Here at last."));
    t.run(60 * 30); assert_eq!(asked(&t.took()), 0);
}

/// Sweeping the mouse over the shelf is heard even while another window is in use. Nothing else is.
#[test]
fn heard_without_a_click() {
    let mut t = shelf(12, 1920.0, 1080.0);
    t.change(|v| v.sounds = true);
    let sweep = |t: &mut T| { let k = t.app.knocks; for x in (100..1800).step_by(30) { t.mv(pos2(x as f32, 300.0)); t.run(1); } t.app.knocks - k };
    assert!(sweep(&mut t) > 4, "in use");
    t.go(vec![Event::PointerGone]); t.focus = false; t.run(5);
    assert!(sweep(&mut t) > 4, "another window in use");
    assert!(!t.took().iter().any(|c| matches!(c, Cmd::Launch { .. })));
    t.go(vec![Event::PointerGone]); t.run(5);
    let k = t.app.knocks; t.key(Key::ArrowRight); t.run(5); assert_eq!(t.app.knocks, k, "the mouse is elsewhere");
    t.change(|v| v.sounds = false);
    assert_eq!(sweep(&mut t), 0, "sounds are off");
}
