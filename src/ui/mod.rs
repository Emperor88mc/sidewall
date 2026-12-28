//! The window. Draws only when something changes, straight to the graphics card.
pub mod look;
pub mod menu;
pub mod paint;
pub mod pick;
pub mod storefront;
pub mod words;

use crate::{shop::Stage, art::{name_hue, Loaded, Loader, Look, Part}, engine::*, pads::{Pad, PadEvent}, sound::{self, Knock, Sound}, sys};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Event, Id, Key, Painter, PointerButton, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use look::{font, Palette, Style};
use menu::{Act, Menu, Row, STARTS};
use paint::*;
use std::{collections::{HashMap, HashSet}, sync::{atomic::{AtomicBool, Ordering}, mpsc::{Receiver, Sender}, Arc}, time::Duration};

pub struct Tex { pub t: Option<TextureHandle>, pub grey: Option<TextureHandle>, pub look: Look, used: u64 }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus { Home, Band(usize), Tabs(usize), Find }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter { All, Pinned, Tune, Owned, Store }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Wall, Covers, Shelf, Store }
const TABS: [Filter; 5] = [Filter::All, Filter::Pinned, Filter::Tune, Filter::Owned, Filter::Store];
struct Open { menu: Menu, at: usize, scroll: f32, want: f32 }

/// What the mouse did this frame.
#[derive(Default, Clone, Copy)]
struct Mouse { at: Option<Pos2>, moved: bool, delta: Vec2, press: Option<Pos2>, right: Option<Pos2> }

pub struct App {
    pub view: Arc<View>, shared: Shared, cmd: Sender<Cmd>, news: Receiver<News>, loaded: Receiver<Loaded>, loader: Loader, sound: Sound, window: sys::Window,
    pads: Receiver<PadEvent>, pad_on: Arc<AtomicBool>, pad_thread: Option<std::thread::Thread>, pad_held: HashMap<Pad, f64>, using_pad: bool, sony: bool,
    pub sel: Option<String>, pub shown: Vec<usize>, pub query: String, pub filter: Filter, pub focus: Focus,
    widths: HashMap<String, f32>, tex: HashMap<(String, Part), Tex>, asked: HashMap<(String, Part), u32>, frame: u64, colors: Palette, tint: Option<Color32>,
    menus: Vec<Open>, input: String, input_fresh: bool, skipped: HashMap<String, HashSet<String>>,
    pub starting: Option<(String, f64)>, launching: f64, moved_on: bool, say: Option<(String, f64)>,
    first: usize, edge_at: f64, wheel: f32, wheel_at: f64, mouse: Mouse, last_press: (f64, Option<String>), hide_mouse_at: f64,
    scroll: f32, scroll_want: f32, columns: usize, find_wants: bool,
    touched: f64, pub ambient: f32, pub idle: bool, drift: f64, slid: f64, time: f64,
    is_full: Option<bool>, spot: ([i32; 4], f64), extra: Vec<&'static str>, focused: bool, moving: bool, loaded_once: bool, quit: bool, pub knocks: u32, heard: Vec<String>, tabs: i32, pub copy: Option<String>, want_play: bool, u: f32, tall: bool, mouse_in_menu: bool, arts: HashMap<String, crate::art::Art>, wall_len: f32, pub go_rects: Vec<Rect>, aim: Vec2, edge_live: f64, covers: Rect, seen_at: (usize, usize), ppp: f32, mode_was: Option<Mode>, shelves: Vec<Row1>, slots: usize, shelf_rects: Vec<Rect>, rest_at: f64, look_up: Option<(String, f64)>, settle: u8, engine: Option<std::thread::JoinHandle<()>>,
    front: storefront::Front,
    spin: Option<pick::Spin>, offered: HashSet<String>, want_pick: bool, pub pick_rect: Option<Rect>,
}

pub struct Parts { pub shared: Shared, pub cmd: Sender<Cmd>, pub news: Receiver<News>, pub loaded: Receiver<Loaded>, pub loader: Loader, pub sound: Sound, pub window: sys::Window, pub pads: Receiver<PadEvent>, pub pad_on: Arc<AtomicBool>, pub pad_thread: Option<std::thread::Thread>, pub engine: Option<std::thread::JoinHandle<()>> }

/// One shelf: a label for the store, and which of `shown` stand on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row1 { pub label: String, pub from: usize, pub to: usize }
/// How long a game gets to show up before the button goes back to Play.
const START: f64 = 45.0;
const FIND: &str = "find";
const TYPE: &str = "menu-input";

impl App {
    pub fn new(ctx: &Context, p: Parts) -> App {
        look::setup(ctx);
        let view = p.shared.lock().unwrap().clone();
        App {
            view, shared: p.shared, cmd: p.cmd, news: p.news, loaded: p.loaded, loader: p.loader, sound: p.sound, window: p.window, pads: p.pads, pad_on: p.pad_on, pad_thread: p.pad_thread, pad_held: HashMap::new(), using_pad: false, sony: false,
            sel: None, shown: vec![], query: String::new(), filter: Filter::All, focus: Focus::Home, widths: HashMap::new(), tex: HashMap::new(), asked: HashMap::new(), frame: 0, colors: Palette::new(265.0, 24.0, 12.0), tint: None,
            menus: vec![], input: String::new(), input_fresh: false, skipped: HashMap::new(), starting: None, launching: 0.0, moved_on: false, say: None, first: 0, edge_at: 0.0, wheel: 0.0, wheel_at: 0.0, mouse: Mouse::default(), last_press: (0.0, None), hide_mouse_at: f64::MAX,
            scroll: 0.0, scroll_want: 0.0, columns: 1, find_wants: false, touched: 0.0, ambient: 0.0, idle: false, drift: 0.0, slid: 0.0, time: 0.0, is_full: None, spot: ([0; 4], 0.0), extra: vec![], focused: true, moving: false, loaded_once: false, quit: false, knocks: 0, heard: vec![], tabs: 0, copy: None, want_play: false, u: 8.0, tall: false, mouse_in_menu: false, arts: HashMap::new(), wall_len: 0.0, go_rects: vec![], aim: Vec2::ZERO, edge_live: 0.0, covers: Rect::ZERO, seen_at: (0, 0), ppp: 1.0, mode_was: None, shelves: vec![], slots: 1, shelf_rects: vec![], rest_at: 0.0, look_up: None, settle: 0, engine: p.engine,
            front: Default::default(),
            spin: None, offered: HashSet::new(), want_pick: false, pick_rect: None,
        }
    }

    // ---------- small questions ----------

    fn tell(&self, c: Cmd) { let _ = self.cmd.send(c); }
    fn look(&self, k: &str) -> &'static str { look::get(&self.view.look, k) }
    pub fn mode(&self) -> Mode {
        if self.filter == Filter::Store { return Mode::Store; }
        match self.look(if self.view.full { "fullView" } else { "windowView" }) { "covers" => Mode::Covers, "wall" if self.filter == Filter::All => Mode::Wall, _ => Mode::Shelf }
    }
    pub fn wall(&self) -> bool { self.mode() == Mode::Wall }
    /// What's being browsed: your games, or the store's.
    pub fn pool(&self) -> &[Item] { if self.filter == Filter::Store { &self.view.shop.items } else { &self.view.games } }
    pub fn current(&self) -> Option<&Item> { let s = self.sel.as_ref()?; self.shown.iter().filter_map(|&i| self.pool().get(i)).find(|g| g.id == *s) }
    fn at(&self) -> Option<usize> { let s = self.sel.as_ref()?; self.shown.iter().position(|&i| self.pool().get(i).is_some_and(|g| g.id == *s)) }
    fn item(&self, n: usize) -> &Item { &self.pool()[self.shown[n]] }
    fn running(&self, id: &str) -> Option<i64> { self.view.running.iter().find(|r| r.0 == id).map(|r| r.1) }
    fn can_play(&self) -> bool { self.current().is_some_and(|g| self.running(&g.id).is_none() && self.starting.as_ref().is_none_or(|s| s.0 != g.id)) }
    /// Whether the main button does anything: Play, or Stop and Cancel once it's going.
    fn main_on(&self) -> bool { self.can_play() || self.current().is_some_and(|g| g.kind == Kind::Here) }
    pub fn menu(&self) -> Option<&Menu> { self.menus.last().map(|m| &m.menu) }
    pub fn menu_at(&self) -> usize { self.menus.last().map_or(0, |m| m.at) }
    /// Hue and strength of a game's color, once its picture is in.
    fn hue(&self, g: &Item) -> (f32, f32) {
        match [Part::Hero, Part::Cover, Part::Wide].iter().find_map(|p| self.tex.get(&(g.id.clone(), *p))) {
            Some(t) => t.look.hue.map_or((265.0, 5.0), |h| (h, t.look.sat.clamp(14.0, 42.0))),
            None if g.art.hero.is_none() && g.art.cover.is_none() => (name_hue(&g.name), 34.0),
            None => (265.0, 24.0),
        }
    }

    // ---------- list ----------

    fn refilter(&mut self) {
        let old = self.at().unwrap_or(0);
        let mode = self.mode();
        if self.mode_was != Some(mode) { self.mode_was = Some(mode); self.widths.clear(); self.go_rects.clear(); }
        let pool = self.pool();
        self.shown = (0..pool.len()).filter(|&i| {
            let g = &pool[i];
            if self.filter == Filter::Store { return true; } // the store does its own searching
            // Searching looks through everything that's yours, installed or not.
            let on = match self.filter { Filter::Owned => g.kind == Kind::Owned, _ if !self.query.is_empty() => true, _ => g.kind == Kind::Here };
            on && (!g.hidden || g.inside && !self.query.is_empty()) && (mode == Mode::Wall || match self.filter { Filter::Pinned => g.pinned, Filter::Tune => g.tune > 0, _ => true }) && words::matches(&g.name, &self.query)
        }).collect();
        // Installed ones first when a search turns up both.
        if !self.query.is_empty() && self.filter != Filter::Store { let v = self.view.clone(); self.shown.sort_by_key(|&i| v.games[i].kind != Kind::Here); }
        if self.current().is_none() {
            let n = if self.query.is_empty() { old.min(self.shown.len().saturating_sub(1)) } else { 0 };
            self.sel = self.shown.get(n).map(|&i| self.pool()[i].id.clone());
        }
        let live: HashSet<String> = self.pool().iter().map(|g| g.id.clone()).collect();
        self.widths.retain(|k, _| live.contains(k));
        self.shelve();
        self.moving = true;
        self.reveal();
    }
    pub fn select(&mut self, id: String, how: How) {
        if self.sel.as_ref() == Some(&id) { return; }
        self.sel = Some(id);
        self.moving = true;
        if how != How::Quiet { self.moved_on = true; }
        match how {
            How::Slide => if self.time - self.slid > 0.028 { self.slid = self.time; self.knock(&sound::slide(self.at().unwrap_or(0) as f32 / self.shown.len().max(2) as f32)); },
            How::Step => { self.knock(&sound::step()); }
            How::Quiet => {}
        }
        if how != How::Slide { self.centre(); }
        self.reveal();
    }
    fn step(&mut self, by: i32) {
        let n = self.shown.len() as i32;
        if n < 2 { return; }
        let to = self.at().unwrap_or(0) as i32 + by;
        let to = if by.abs() == 1 && self.mode() != Mode::Covers { to.rem_euclid(n) } else { to.clamp(0, n - 1) }; // on the wall, one step past the end comes round
        self.select(self.item(to as usize).id.clone(), How::Step);
    }
    fn row(&mut self, by: i32) -> bool {
        if self.mode() == Mode::Shelf { return self.shelf_row(by); }
        if self.mode() == Mode::Store { return self.store_row(by); }
        let (c, n) = (self.columns.max(1) as i32, self.shown.len() as i32);
        let at = self.at().unwrap_or(0) as i32;
        let row = at / c + by;
        if n == 0 || row < 0 || row > (n - 1) / c { return false; }
        self.select(self.item((at + by * c).min(n - 1) as usize).id.clone(), How::Step);
        true
    }
    fn knock(&mut self, k: &[Knock]) {
        // With another window in use, only a mouse passing over Sidewall makes a sound.
        if !self.view.sounds || !self.focused && self.mouse.at.is_none() { return; }
        self.knocks += 1;
        let v = Style::new(&self.view.style).volume;
        self.sound.play(&k.iter().map(|k| Knock { volume: k.volume * v, ..*k }).collect::<Vec<_>>());
    }
    fn search(&mut self, q: String) {
        self.spin = None;
        self.query = q;
        if self.filter == Filter::Store { self.look_up = Some((self.query.trim().to_string(), self.time + if self.query.is_empty() { 0.0 } else { 0.45 })); } // wait for a gap in the typing
        self.refilter();
    }
    pub fn show(&mut self, f: Filter) {
        if self.filter == f { return; }
        self.spin = None;
        let store = f == Filter::Store || self.filter == Filter::Store;
        self.filter = f;
        if store { self.query.clear(); self.sel = None; self.look_up = None; }
        if f == Filter::Store { self.tell(Cmd::Shop(String::new())); self.front = Default::default(); }
        if f == Filter::Owned { self.tell(Cmd::OwnedArt); }
        self.scroll = 0.0; self.scroll_want = 0.0;
        self.refilter();
        self.knock(&sound::step());
    }
    /// What the main button does for this game.
    fn verb(&self, g: &Item) -> &'static str {
        if self.running(&g.id).is_some() { "Stop" } else if self.starting.as_ref().is_some_and(|s| s.0 == g.id) { if g.kind == Kind::Here { "Cancel" } else { "Opening" } }
        else { match g.kind { Kind::Here => "Play", Kind::Owned => "Install", Kind::Store => if g.source == "Steam" { "See on Steam" } else { "See on Epic" } } }
    }

    // ---------- playing ----------

    /// Starts the open game. The first time, or when set to ask, it asks how instead.
    pub fn play(&mut self, way: Option<String>) {
        self.spin = None;
        // Enter straight after typing means "search", not "open whatever was picked before".
        if self.filter == Filter::Store { if let Some((q, _)) = self.look_up.take() { return self.tell(Cmd::Shop(q)); } if self.view.shop.stage == Stage::Loading && !self.query.is_empty() { return; } }
        if self.shown.is_empty() && way.is_none() { return self.way_out(); }
        let Some(g) = self.current().cloned() else { return };
        self.start(g, way);
    }
    /// Starts something by name rather than whatever is open. A version of Minecraft doesn't have to be on the shelf for this.
    fn play_it(&mut self, id: String, way: Option<String>) {
        let Some(g) = self.view.games.iter().find(|g| g.id == id).cloned() else { return };
        self.pick_if_here(self.shelf_id(&g));
        self.start(g, way);
    }
    /// The id a game goes by on the shelf: Minecraft's, for a version that lives inside it.
    fn shelf_id(&self, g: &Item) -> String { self.view.games.iter().find(|h| h.hub && g.inside && g.hidden).map_or(&g.id, |h| &h.id).clone() }
    fn start(&mut self, g: Item, way: Option<String>) {
        let shelf = self.shelf_id(&g);
        // Another version of Minecraft may be up; only the one asked for counts.
        let own = if g.inside { &g.id } else { &shelf };
        if self.running(own).is_some() { return self.open(Menu::Stop(own.clone())); }
        if let Some((_, until)) = self.starting.clone().filter(|s| s.0 == shelf) {
            // Not in the first moment, or a double-click on Play would start it and call it off.
            if g.kind == Kind::Here && self.time > until - START + 1.5 { self.stop_starting(); self.tell(Cmd::Stop(shelf, false)); self.note("Called off.".into()); }
            return;
        }
        if g.kind == Kind::Store { self.knock(&sound::play()); self.note(format!("{} is opening the page for {}.", g.source, g.name)); return self.tell(Cmd::Visit(g.id)); }
        // A game you own in two stores installs from the better one, unless you've said to ask.
        if g.kind == Kind::Owned && (g.ways.len() < 2 || way.is_some() || !g.ask) { self.starting = Some((g.id.clone(), self.time + 20.0)); self.knock(&sound::play()); return self.tell(Cmd::Launch { id: g.id, way }); }
        if way.is_none() && (g.way.is_none() || g.ask) { return self.open(Menu::Choose(g.id)); }
        self.starting = Some((shelf.clone(), self.time + START));
        self.moved_on = false;
        self.focus = Focus::Home;
        if !self.query.is_empty() { self.search(String::new()); }
        if shelf != g.id { self.pick_if_here(shelf); }
        self.knock(&sound::play());
        if self.mode() != Mode::Covers && g.kind == Kind::Here { self.launching = self.time + 1.7; self.moving = true; }
        self.tell(Cmd::Launch { id: g.id, way });
    }
    fn stop_starting(&mut self) { self.starting = None; self.launching = 0.0; self.moving = true; }
    fn note(&mut self, s: String) { self.say = Some((s, self.time + 6.0)); }

    /// Picks up what the engine last published, and everything here that depends on it.
    fn take_view(&mut self, ctx: &Context) {
        let v = self.shared.lock().unwrap().clone();
        if !Arc::ptr_eq(&v, &self.view) {
            let games = !Arc::ptr_eq(&v.games, &self.view.games) || !Arc::ptr_eq(&v.shop, &self.view.shop);
            self.view = v;
            if games {
                // A picture that changed on disk is loaded again.
                let art: HashMap<_, _> = self.view.games.iter().chain(&self.view.shop.items).map(|g| (g.id.clone(), g.art.clone())).collect();
                if art != self.arts { let old = std::mem::replace(&mut self.arts, art); let same = |id: &String, s: &Self| old.get(id) == s.arts.get(id); let gone: Vec<_> = self.asked.keys().filter(|k| !same(&k.0, self)).cloned().collect(); for k in gone { self.asked.remove(&k); self.tex.remove(&k); } }
                if !self.loaded_once && self.view.ready { self.loaded_once = true; if let Some((id, _)) = self.view.running.first() { self.sel = Some(id.clone()); } self.heard = self.view.running.iter().map(|r| r.0.clone()).collect(); }
                let extra = look::extra_fonts(&self.view.games.iter().chain(&self.view.shop.items).filter(|g| !g.hidden || g.inside).map(|g| g.name.as_str()).collect::<String>());
                if extra != self.extra { ctx.set_fonts(look::fonts(&extra)); self.extra = extra; }
            }
            self.refilter();
        }
    }
    fn hear(&mut self, ctx: &Context) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Say(s) => self.note(s),
                News::Failed(id, why) => { if self.starting.as_ref().is_some_and(|s| s.0 == id) { self.stop_starting(); } self.note(why); }
                News::Choose(id) => { self.take_view(ctx); self.stop_starting(); self.go_to(&id); self.open(Menu::Choose(id)); }
                News::Play(id) => { self.take_view(ctx); self.go_to(&id); let w = self.view.games.iter().find(|g| g.id == id).and_then(|g| g.way.clone()); self.play_it(id, w); }
                News::Welcome => if self.menus.is_empty() { self.open(Menu::Welcome) },
                News::HzAsk => self.open(Menu::Hz),
                News::HzDone => if self.menu() == Some(&Menu::Hz) { self.back(); },
                News::Settings => { self.take_view(ctx); self.refilter(); }
                News::Running => {
                    self.take_view(ctx);
                    self.wake();
                    let up: Vec<String> = self.view.running.iter().map(|r| r.0.clone()).collect();
                    // Only a game that has just come up is worth going to, not one still up after another closed.
                    let new: Vec<&String> = up.iter().filter(|id| !self.heard.contains(id)).collect();
                    // If something else has been started since, this news is about the earlier one: leave things alone.
                    let id = match &self.starting { Some(s) => up.iter().find(|id| **id == s.0 && !new.is_empty()), None => new.first().copied() }.cloned();
                    if let Some(id) = id {
                        self.stop_starting();
                        self.spin = None;
                        if !self.moved_on && self.menus.is_empty() && self.query.is_empty() { self.pick_if_here(id); }
                    }
                    self.heard = up;
                    self.moved_on = false;
                }
                News::Summon => { self.window.bring_up(); ctx.request_repaint(); }
            }
        }
    }

    /// Picks a game if the page that's up has it. A hidden one has no place to be picked.
    fn pick_if_here(&mut self, id: String) { if self.shown.iter().any(|&i| self.pool()[i].id == id) { self.select(id, How::Quiet); } }
    /// Goes to a game from wherever Sidewall is: the store, a search, or a page that leaves it out.
    fn go_to(&mut self, id: &str) {
        let Some(g) = self.view.games.iter().find(|g| g.id == id).cloned() else { return };
        let id = self.shelf_id(&g);
        let here = |s: &Self| s.filter != Filter::Store && s.shown.iter().any(|&i| s.pool()[i].id == id);
        if !here(self) && !self.query.is_empty() { self.search(String::new()); }
        if !here(self) { self.show(Filter::All); }
        self.pick_if_here(id);
    }

    // ---------- menus ----------

    pub fn open(&mut self, m: Menu) {
        self.spin = None;
        match &m {
            Menu::Tune(id) => self.tell(Cmd::Tune(id.clone())),
            Menu::Pc => self.tell(Cmd::Pc),
            Menu::Args(id) | Menu::Rename(id) => { let g = self.view.games.iter().find(|g| g.id == *id); self.input = g.map(|g| if matches!(m, Menu::Args(_)) { g.args.clone() } else { g.name.clone() }).unwrap_or_default(); self.input_fresh = true; }
            _ => {}
        }
        self.menus.push(Open { menu: m, at: 0, scroll: 0.0, want: 0.0 });
        self.knock(&sound::step());
    }
    fn close(&mut self) { self.menus.clear(); self.focus = Focus::Home; }
    fn back(&mut self) { self.menus.pop(); if self.menus.is_empty() { self.close(); } }
    fn stops(&self) -> Vec<Row> { self.menu().and_then(|m| self.menu_rows(m)).map(|r| r.1.into_iter().filter(Row::stop).collect()).unwrap_or_default() }
    pub fn menu_label(&self) -> String { match self.stops().get(self.menu_at()) { Some(Row::Button { label, .. }) => label.clone(), _ => String::new() } }
    fn menu_step(&mut self, by: i32) {
        let n = self.stops().len() as i32;
        if let (Some(o), true) = (self.menus.last_mut(), n > 0) { o.at = (o.at.min(n as usize - 1) as i32 + by).rem_euclid(n) as usize; self.knock(&sound::step()); }
    }
    pub fn menu_ok(&mut self, by: i32, only_turns: bool) {
        let at = self.menu_at();
        match self.stops().into_iter().nth(at) {
            Some(Row::Button { act, turns, .. }) if turns || !only_turns => self.act(act, by),
            Some(Row::Input { act, .. }) if !only_turns => self.act(act, by),
            _ => {}
        }
    }
    fn act(&mut self, a: Act, by: i32) {
        match a {
            Act::None => {}
            Act::Do(c) => self.tell(c),
            Act::DoClose(c) => { self.close(); self.tell(c); }
            Act::DoSay(c, s) => { self.close(); self.tell(c); self.note(s); }
            Act::Open(m) => self.open(m),
            Act::Back => { self.back(); self.knock(&sound::step()); }
            Act::Close => self.close(),
            Act::Show(f) => { self.close(); self.show(f); }
            Act::PlayWay(id, w) => { self.close(); self.play_it(id, Some(w)); }
            Act::Play(id) => { self.close(); self.play_it(id, None); }
            Act::Pick => { self.close(); self.start_pick(); }
            Act::Skip(id, k) => { let s = self.skipped.entry(id).or_default(); if !s.remove(&k) { s.insert(k); } }
            Act::Apply(id) => if let Some(t) = self.view.tunes.get(&id) {
                let skip = self.skipped.get(&id);
                let keys = t.report.items.iter().filter(|i| !i.good && skip.is_none_or(|s| !s.contains(&i.key))).map(|i| i.key.clone()).collect();
                self.tell(Cmd::Apply(id, keys));
            },
            Act::Turn(k) => {
                let v = look::turn(&self.view.look, k, by);
                let mut n = (*self.view).clone();
                n.look.insert(k.into(), v.into()); // shown at once; the engine catches up in a moment
                self.view = Arc::new(n);
                self.tell(Cmd::Look(k.into(), v.into()));
                self.refilter();
                self.knock(&sound::step());
            }
            Act::TurnGoal(id, g) => { self.knock(&sound::step()); self.tell(Cmd::SetGoal(id, g.step(by))); }
            Act::TurnStart => { let i = STARTS.iter().position(|s| s.0 == self.view.start_as).unwrap_or(0) as i32; self.tell(Cmd::StartAs(STARTS[(i + by).rem_euclid(3) as usize].0.into())); }
            Act::SaveArgs(id) => { self.tell(Cmd::Args(id, self.input.clone())); self.back(); }
            Act::SaveName(id) => {
                let same = self.view.games.iter().any(|g| g.id == id && g.name == self.input && !g.renamed);
                self.tell(Cmd::Rename(id, if same { String::new() } else { self.input.clone() }));
                self.back();
            }
            Act::HzKeep => { self.tell(Cmd::HzKeep); self.back(); }
            Act::Quit => self.quit = true,
            Act::CopyReport => { let (g, r) = self.view.pc.as_ref().map(|p| (p.hw.gpu.clone(), p.hw.ram_gb)).unwrap_or_default(); self.copy = Some(crate::report(&g, r)); self.close(); self.note("Copied. Paste it where you report the problem, and add what you were doing.".into()); }
        }
    }

    // ---------- one set of actions for keyboard and controller ----------

    /// The buttons in the bar right now, in order.
    fn band(&self) -> Vec<Pad> {
        let mut v = vec![];
        if self.main_on() { v.push(Pad::Ok); }
        match self.current().map(|g| g.kind) { Some(Kind::Here) => v.extend([Pad::Tune, Pad::Options]), Some(Kind::Owned) => v.push(Pad::Options), _ => {} }
        v.push(Pad::Settings);
        if self.view.full { v.push(Pad::PageRight); } // stands for the Window button
        v
    }
    fn press_band(&mut self, b: Pad) {
        match b {
            Pad::Ok => { self.close(); self.play(None); }
            Pad::PageRight => self.tell(Cmd::Full(false)),
            b => self.pad(b),
        }
    }
    pub fn pad(&mut self, p: Pad) {
        if self.spin.is_some() { if p == Pad::Back { self.spin = None; } else { self.land(); } return; }
        let menu = !self.menus.is_empty();
        let sideways = self.sideways();
        match p {
            Pad::Left | Pad::Right => {
                let by = if p == Pad::Left { -1 } else { 1 };
                match self.focus {
                    _ if menu => self.menu_ok(by, true),
                    Focus::Tabs(i) => { let n = i as i32 + by; if (0..(TABS.len() + self.pick_rect.is_some() as usize) as i32).contains(&n) { self.focus = Focus::Tabs(n as usize); self.knock(&sound::step()); } }
                    Focus::Band(i) => { let n = i as i32 + by; if (0..self.band().len() as i32).contains(&n) { self.focus = Focus::Band(n as usize); self.knock(&sound::step()); } }
                    _ if self.mode() == Mode::Store => self.store_step(by),
                    _ => self.step(by),
                }
            }
            Pad::Up => match self.focus {
                _ if menu => self.menu_step(-1),
                Focus::Band(_) => self.focus = Focus::Home,
                Focus::Find | Focus::Tabs(_) => {}
                _ => if !self.wall() { if !self.row(-1) { self.focus = Focus::Tabs(TABS.iter().position(|f| *f == self.filter).unwrap_or(0)); } } else if sideways { self.step(-1) },
            },
            Pad::Down => match self.focus {
                _ if menu => self.menu_step(1),
                Focus::Band(_) => {}
                Focus::Find | Focus::Tabs(_) => self.focus = Focus::Home,
                _ => if self.wall() && sideways { self.step(1) } else if self.wall() || !self.row(1) { self.focus = Focus::Band(0) },
            },
            Pad::Ok => match self.focus {
                _ if menu => self.menu_ok(1, false),
                Focus::Tabs(i) => match TABS.get(i) { Some(f) => self.show(*f), None => self.start_pick() },
                Focus::Band(i) => if let Some(b) = self.band().get(i).copied() { self.press_band(b) },
                _ => self.play(None),
            },
            Pad::Back => if menu { self.back(); self.knock(&sound::step()); } else { if !self.query.is_empty() { self.search(String::new()); } else if matches!(self.focus, Focus::Home) && self.filter != Filter::All { self.show(Filter::All); } self.focus = Focus::Home; },
            Pad::Tune | Pad::Options => if menu { self.close() } else if let Some(id) = self.current().filter(|g| g.kind == Kind::Here || g.kind == Kind::Owned && p == Pad::Options).map(|g| g.id.clone()) { self.open(if p == Pad::Tune { Menu::Tune(id) } else { Menu::Game(id) }) },
            Pad::Pick => if !menu || matches!(self.menu(), Some(Menu::Pick(_))) { self.start_pick(); },
            Pad::Settings => if menu { self.close() } else { self.open(Menu::Settings) },
            Pad::PageLeft | Pad::PageRight => if !menu {
                let by = if p == Pad::PageLeft { -1 } else { 1 };
                match self.mode() { Mode::Store => self.store_step(by * self.front.cols.max(1) as i32), Mode::Covers => self.step(by * 2 * self.columns as i32), _ => self.step(by * 5) }
            },
        }
    }
    fn sideways(&self) -> bool { self.tall }

    /// Notes that someone is here. True if that woke the idle clock, in which case the press did its job.
    fn wake(&mut self) -> bool { self.touched = self.time; std::mem::take(&mut self.idle) }

    /// Tab walks the buttons. Taken out of the input first, or the toolkit would use it to jump into the search box.
    pub fn take_tabs(&mut self, i: &mut egui::RawInput) {
        i.events.retain(|e| match e { Event::Key { key: Key::Tab, pressed, modifiers, .. } => { if *pressed && !modifiers.alt { self.tabs += if modifiers.shift { -1 } else { 1 }; } false } _ => true });
    }
    fn walk(&mut self, ctx: &Context) {
        let by = std::mem::take(&mut self.tabs);
        if by == 0 || self.wake() || self.spin.is_some() { return; }
        self.using_pad = false;
        if !self.menus.is_empty() { return self.menu_step(by); }
        ctx.memory_mut(|m| m.surrender_focus(Id::new(FIND)));
        let n = self.band().len() as i32 + 1;
        let now = if let Focus::Band(i) = self.focus { i as i32 + 1 } else { 0 };
        self.focus = match (now + by).rem_euclid(n) { 0 => Focus::Home, i => Focus::Band(i as usize - 1) };
    }
    fn keys(&mut self, ctx: &Context) {
        self.walk(ctx);
        let events = ctx.input(|i| i.events.clone());
        let typing = ctx.memory(|m| m.has_focus(Id::new(FIND)) || m.has_focus(Id::new(TYPE)));
        for e in events {
            match e {
                Event::Key { key, pressed: true, repeat, modifiers, .. } => {
                    self.using_pad = false;
                    if self.wake() { continue; }
                    if key == Key::F11 { if !repeat { self.tell(Cmd::Full(!self.view.full)); } continue; }
                    if modifiers.command && key == Key::F && self.menus.is_empty() { self.find_wants = !self.wall(); continue; }
                    let p = match key {
                        Key::Enter if !repeat => Some(Pad::Ok), Key::Escape if !repeat => Some(Pad::Back), Key::ArrowUp => Some(Pad::Up), Key::ArrowDown => Some(Pad::Down),
                        Key::ArrowLeft if !typing => Some(Pad::Left), Key::ArrowRight if !typing => Some(Pad::Right), Key::PageUp if !typing => Some(Pad::PageLeft), Key::PageDown if !typing => Some(Pad::PageRight),
                        _ => None,
                    };
                    if let Some(p) = p { if typing && p == Pad::Ok && self.menus.is_empty() { self.focus = Focus::Home; } self.pad(p); if typing && matches!(p, Pad::Back) { self.focus = Focus::Home; } continue; }
                    if typing || self.spin.is_some() || !self.menus.is_empty() || modifiers.any() && !modifiers.shift { continue; }
                    match key {
                        Key::Home if !self.shown.is_empty() => self.select(self.item(0).id.clone(), How::Step),
                        Key::End if !self.shown.is_empty() => self.select(self.item(self.shown.len() - 1).id.clone(), How::Step),
                        Key::Backspace if !self.query.is_empty() => { let mut q = self.query.clone(); q.pop(); self.search(q); }
                        _ => {}
                    }
                }
                // Typing anywhere searches.
                Event::Text(t) if !typing && self.menus.is_empty() => {
                    if self.wake() { continue; }
                    let t: String = t.chars().filter(|c| !c.is_control()).collect();
                    if t.is_empty() || t == " " && self.query.is_empty() || self.query.chars().count() > 40 { continue; }
                    self.focus = Focus::Home;
                    self.search(format!("{}{t}", self.query));
                }
                Event::MouseWheel { .. } if self.spin.is_some() => {}
                Event::MouseWheel { delta, unit, .. } if !self.mouse_in_menu => {
                    if self.wake() { self.wheel_at = self.time + 0.4; continue; } // the flick that wakes the wall doesn't also move it
                    let d = if delta.x.abs() > delta.y.abs() { delta.x } else { delta.y } * if unit == egui::MouseWheelUnit::Point { 1.0 / 50.0 } else { 1.0 };
                    if self.mode() == Mode::Store { if self.menus.is_empty() { self.front.wheel(d * self.u * 14.0, delta.x.abs() > delta.y.abs()); } }
                    else if self.mode() == Mode::Shelf && self.shelves.len() > self.slots {
                        self.wheel -= d;
                        if self.menus.is_empty() && self.time >= self.wheel_at && self.wheel.abs() >= 0.9 { self.turn_shelf(self.wheel.signum() as i32); self.wheel = 0.0; self.wheel_at = self.time + 0.09; }
                    } else if self.mode() != Mode::Covers {
                        self.wheel -= d;
                        if self.time >= self.wheel_at && self.wheel.abs() >= 0.9 { self.step(self.wheel.signum() as i32); self.wheel = 0.0; self.wheel_at = self.time + 0.03; }
                    } else if self.menus.is_empty() { self.scroll_want -= d * self.u * 14.0; }
                }
                Event::MouseWheel { delta, unit, .. } => if let Some(o) = self.menus.last_mut() { o.want -= delta.y * if unit == egui::MouseWheelUnit::Point { 1.0 } else { self.u * 9.0 }; },
                _ => {}
            }
        }
    }
    fn controller(&mut self, ctx: &Context) {
        while let Ok(e) = self.pads.try_recv() {
            match e {
                PadEvent::Kind { sony } => self.sony = sony,
                PadEvent::Up(p) => { self.pad_held.remove(&p); }
                PadEvent::Down(p) => { self.using_pad = true; self.pad_held.insert(p, self.time + 0.36); if !self.wake() { self.pad(p); } }
            }
        }
        if !self.focused { self.pad_held.clear(); }
        let due: Vec<Pad> = self.pad_held.iter().filter(|(p, t)| **t <= self.time && matches!(p, Pad::Up | Pad::Down | Pad::Left | Pad::Right | Pad::PageLeft | Pad::PageRight)).map(|x| *x.0).collect();
        for p in due { self.pad_held.insert(p, self.time + 0.09); self.wake(); self.pad(p); }
        if !self.pad_held.is_empty() { ctx.request_repaint_after(Duration::from_millis(30)); }
    }

    // ---------- every frame ----------

    pub fn frame(&mut self, ctx: &Context) {
        self.frame += 1;
        self.time = ctx.input(|i| i.time);
        self.ppp = ctx.pixels_per_point();
        if self.frame == 1 { self.touched = self.time; }
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        let screen = ctx.screen_rect();
        self.take_view(ctx);
        self.hear(ctx);
        self.moving |= self.take_pictures(ctx);

        // Sizes: one unit for everything, so it reads the same on a 1080p or a 4K wall.
        let st = Style::new(&self.view.style);
        self.tall = screen.height() > screen.width();
        let text = match self.look("text") { "large" => 1.2, "small" => 0.86, _ => 1.0 };
        self.u = if self.tall { (screen.width() * 0.0105).min(screen.height() * 0.0062) } else { (screen.height() * 0.01).min(screen.width() * 0.0072) }.max(6.6) * text;
        let u = self.u;
        let small = screen.width() < 860.0;
        let band_h = u * if small { st.bar.max(19.0) } else if self.tall { st.bar.max(24.0) } else { st.bar };

        // Mouse
        let m = ctx.input(|i| {
            let press = i.events.iter().find_map(|e| match e { Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } => Some(*pos), _ => None });
            let right = i.events.iter().find_map(|e| match e { Event::PointerButton { pos, button: PointerButton::Secondary, pressed: true, .. } => Some(*pos), _ => None });
            Mouse { at: i.pointer.hover_pos(), moved: i.pointer.delta() != Vec2::ZERO, delta: i.pointer.delta(), press, right }
        });
        self.mouse = m;
        if m.moved { self.hide_mouse_at = self.time + 4.0; self.using_pad = false; if self.wake() { self.mouse.moved = false; } }
        if (m.press.is_some() || m.right.is_some()) && self.wake() { self.mouse.press = None; self.mouse.right = None; }
        let menu_rect = Rect::from_min_max(pos2(screen.right() - (u * 58.0).min(if small { f32::MAX } else { screen.width() * 0.8 }).min(screen.width()), screen.top()), pos2(screen.right(), screen.bottom() - band_h));
        self.mouse_in_menu = !self.menus.is_empty() && m.at.is_some_and(|p| menu_rect.contains(p));

        // A click while it's choosing means get on with it.
        if self.spin.is_some() && (m.press.is_some() || m.right.is_some()) { self.land(); self.mouse.press = None; self.mouse.right = None; }
        self.keys(ctx);
        self.controller(ctx);
        self.turn_spin();
        if self.starting.as_ref().is_some_and(|s| s.1 < self.time) { self.starting = None; }
        self.idling();
        if let Some((q, t)) = self.look_up.clone() { if self.time >= t { self.look_up = None; if self.filter == Filter::Store { self.tell(Cmd::Shop(q)); } } else { ctx.request_repaint_after(Duration::from_millis(100)); } }

        // Colors drift to the open game's
        let g = self.current().map(|g| self.hue(g)).unwrap_or((265.0, 24.0));
        let (h, s) = look::fixed_color(self.look("color")).unwrap_or(g);
        let want = Palette::new(st.hue.unwrap_or(h), st.sat.unwrap_or(s), st.ground);
        let speed = match self.look("motion") { "off" => f32::MAX, "quick" => 40.0, _ => st.speed.unwrap_or(18.0) };
        self.colors = self.colors.towards(want, 1.0 - (-dt * speed.min(1e4) * 0.6).exp());
        let mut busy = self.colors != want;
        if self.tint != Some(want.ground) { self.tint = Some(want.ground); self.window.tint([want.ground.r(), want.ground.g(), want.ground.b()]); }

        let amb = if self.idle { 1.0 } else { 0.0 };
        self.ambient = if self.look("motion") == "off" { amb } else if (self.ambient - amb).abs() < 0.01 { amb } else { busy = true; self.ambient + (amb - self.ambient) * (1.0 - (-dt * 5.0).exp()) };

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(self.colors.ground)).show(ctx, |ui| {
            let p = ui.painter().clone();
            let full = Rect::from_min_max(screen.min, pos2(screen.right(), screen.bottom() - band_h * (1.0 - self.ambient)));
            match self.mode() { Mode::Wall => busy |= self.draw_wall(&p, full, dt, speed, &st), Mode::Covers => busy |= self.draw_covers(ui, full, dt, &st), Mode::Shelf => busy |= self.draw_shelf(ui, full, dt, speed, &st), Mode::Store => busy |= self.draw_store(ui, full, dt, &st) }
            if self.shown.is_empty() { self.draw_empty(&p, full); }
            if self.ambient < 1.0 { self.draw_band(&p, Rect::from_min_max(pos2(screen.left(), full.bottom()), pos2(screen.right(), full.bottom() + band_h)), small); }
            if self.ambient > 0.0 { let (t, _) = words::clock(self.look("clock")); let c = Color32::WHITE.gamma_multiply(self.ambient); shadow_text(&p, screen.right_bottom() - vec2(u * 5.0, u * 1.0), Align2::RIGHT_BOTTOM, &t, font("clock", u * 24.0), c); }
            if !self.menus.is_empty() { busy |= self.draw_menu(ui, menu_rect, dt); }
            self.draw_say(&p, full);
        });
        if self.time > self.hide_mouse_at && self.view.full && self.focused { ctx.set_cursor_icon(egui::CursorIcon::None); }

        // Only once everything is drawn: starting a game can change the very list being drawn.
        if std::mem::take(&mut self.want_play) { self.play(None); ctx.request_repaint(); }
        if std::mem::take(&mut self.want_pick) { self.start_pick(); ctx.request_repaint(); }
        if let Some(t) = self.copy.take() { ctx.copy_text(t); }
        self.window_chores(ctx);
        // Sleep until there is a reason to draw again.
        if std::mem::take(&mut self.moving) || busy || self.launching > self.time { ctx.request_repaint(); }
        let s = chrono::Timelike::second(&chrono::Local::now()) as f32;
        let mut next = 60.2 - s;
        if let Some((_, t)) = &self.say { next = next.min((t - self.time) as f32); }
        if let Some((_, t)) = &self.starting { next = next.min((t - self.time) as f32); }
        if let Some(i) = self.idle_after() { if self.may_idle() && !self.idle { next = next.min((self.touched + i - self.time) as f32); } }
        if self.idle { next = next.min((self.drift - self.time) as f32); }
        if self.view.full && self.hide_mouse_at > self.time { next = next.min((self.hide_mouse_at - self.time) as f32); }
        ctx.request_repaint_after(Duration::from_secs_f32(next.max(0.02)));
        if self.quit { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
    }

    fn idle_after(&self) -> Option<f64> { self.look("idle").parse::<f64>().ok().map(|m| m * 60.0) }
    /// The big clock is for a wall nobody is using. While a game is up everything holds still, so it costs the game nothing.
    fn may_idle(&self) -> bool { self.view.full && self.mode() != Mode::Covers && self.filter == Filter::All && self.view.running.is_empty() && self.starting.is_none() && !self.shown.is_empty() }
    fn idling(&mut self) {
        if !self.may_idle() { self.idle = false; return; }
        let Some(after) = self.idle_after() else { return };
        if !self.idle && self.time - self.touched >= after { self.close(); if !self.query.is_empty() { self.search(String::new()); } self.idle = true; self.drift = self.time + 40.0; }
        if self.idle && self.time >= self.drift {
            self.drift = self.time + 40.0;
            let pool: Vec<_> = self.shown.iter().filter(|&&i| self.view.games[i].art.hero.is_some() && Some(&self.view.games[i].id) != self.sel.as_ref()).collect();
            if !pool.is_empty() { let id = self.view.games[*pool[(self.time * 7919.0) as usize % pool.len()]].id.clone(); self.select(id, How::Quiet); }
        }
    }

    // ---------- pictures ----------

    /// Pictures are kept only as big as they're drawn. Asking again for a bigger one swaps it in when it's ready.
    fn ask(&mut self, n: usize, part: Part, tall: f32) {
        let g = self.item(n);
        let path = match part { Part::Hero | Part::Wide => if g.art.hero.is_some() { &g.art.hero } else { &g.art.cover }, Part::Logo => &g.art.logo, Part::Cover => if g.art.cover.is_some() { &g.art.cover } else { &g.art.hero } }.clone();
        let (id, mc, name) = (g.id.clone(), g.source == "Minecraft", g.name.clone());
        self.ask_path(id, part, path, tall, mc, &name);
    }
    /// The same for any picture, such as a store page's screenshots, which go by "<game id>#<number>".
    fn ask_path(&mut self, id: String, part: Part, path: Option<std::path::PathBuf>, tall: f32, minecraft: bool, name: &str) {
        let need = tall * self.ppp;
        let tall = [240u32, 360, 540, 800, 1200, 1600].into_iter().find(|s| *s as f32 >= need * 0.92).unwrap_or(2160);
        let k = (id, part);
        if self.asked.get(&k).is_some_and(|h| *h >= tall) { return; }
        self.loader.ask(&k.0, part, path, tall, minecraft, name);
        self.asked.insert(k, tall);
    }
    /// Hands a few finished pictures to the graphics card. A few at a time, so a scroll never hitches.
    fn take_pictures(&mut self, ctx: &Context) -> bool {
        let mut n = 0;
        while n < 3 {
            let Ok(l) = self.loaded.try_recv() else { break };
            n += 1;
            if self.asked.get(&(l.id.clone(), l.part)).is_some_and(|t| l.tall < *t) { continue; } // a bigger one is on its way
            if !self.arts.contains_key(l.id.split('#').next().unwrap_or("")) { continue; }
            let blocks = l.image.as_ref().is_some_and(|i| i.size == [30, 25]);
            let o = if blocks { TextureOptions::NEAREST } else { TextureOptions { mipmap_mode: (l.part != Part::Hero).then_some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR } };
            let t = l.image.map(|i| ctx.load_texture(&l.id, i, o));
            let grey = l.grey.map(|i| ctx.load_texture(&l.id, i, TextureOptions::LINEAR));
            self.tex.insert((l.id, l.part), Tex { t, grey, look: l.look, used: self.frame });
        }
        // Big libraries: let go of what hasn't been on screen for a while.
        if self.tex.len() > 160 && self.frame % 120 == 0 { let f = self.frame; let old: Vec<_> = self.tex.iter().filter(|x| x.1.used + 1200 < f).map(|x| x.0.clone()).collect(); for k in old { self.tex.remove(&k); self.asked.remove(&k); } }
        n > 0
    }
    fn use_tex(&mut self, id: &str, part: Part) -> Option<&Tex> { let f = self.frame; let t = self.tex.get_mut(&(id.to_string(), part))?; t.used = f; Some(t) }

    // ---------- the wall ----------

    /// How many slats fit beside the open one, and what each is wide.
    fn slats(&self, len: f32) -> (Vec<(usize, f32)>, f32, f32) {
        let n = self.shown.len();
        let at = self.at().unwrap_or(0);
        let share = if n > 1 { match self.look("size") { "small" => 0.34, "large" => 0.66, _ => 0.5 } } else { 1.0 };
        let others = (((len * (1.0 - share)) / (self.u * 4.3)) as usize).max(1).min(n.saturating_sub(1));
        let first = self.first.clamp(at.saturating_sub(others), at).min(n - 1 - others);
        if self.launching > self.time { return ((first..=first + others).map(|i| (i, if i == at { len } else { 0.0 })).collect(), len * share, len / others.max(1) as f32); }
        let weight = |i: usize| match i.abs_diff(at) { 0 => 0.0, 1 => 1.9, 2 => 1.35, _ => 1.0 };
        let sum: f32 = (first..=first + others).map(weight).sum::<f32>().max(1.0);
        let one = len * (1.0 - share) / sum;
        ((first..=first + others).map(|i| (i, if i == at { len * share } else { one * weight(i) })).collect(), len * share, one)
    }
    fn others(&self) -> usize { let len = self.wall_len; if len <= 0.0 || self.shown.is_empty() { 0 } else { self.slats(len).0.len() - 1 } }
    /// Keyboard and controller keep the open slat in the middle; the mouse doesn't move the wall under itself.
    fn centre(&mut self) { let o = self.others(); self.first = self.at().unwrap_or(0).saturating_sub(o / 2).min(self.shown.len().saturating_sub(1 + o)); }

    fn point_at_slats(&mut self, r: Rect) {
        let m = self.mouse;
        if self.shown.is_empty() { return; }
        let (t, _, _) = self.slats(self.wall_len);
        // Judged by where the slats are heading, not where they are mid-swing, so nothing jitters under the mouse.
        let tall = self.tall;
        let hit = |p: Pos2| { let mut d = if tall { p.y - r.top() } else { p.x - r.left() }; t.iter().find(|x| { d -= x.1; d < 0.0 }).or(t.last()).map(|x| x.0) };
        let free = |p: Pos2, s: &Self| r.contains(p) && !(s.mouse_in_menu);
        if let Some(p) = m.press.filter(|p| free(*p, self)) {
            if !self.menus.is_empty() { self.close(); return; }
            if self.go_rects.iter().any(|g| g.contains(p)) { return; }
            // The slats move after the first click, so a double-click plays what the first click hit.
            if self.time - self.last_press.0 < 0.4 && self.last_press.1.is_some() && self.last_press.1 == self.sel { self.last_press.1 = None; self.want_play = true; return; }
            if let Some(i) = hit(p) { let id = self.item(i).id.clone(); self.last_press = (self.time, Some(id.clone())); self.select(id, How::Slide); }
            self.focus = Focus::Home;
        }
        if let Some(p) = m.right.filter(|p| free(*p, self)) { if let (Some(i), true) = (hit(p), self.menus.is_empty()) { let id = self.item(i).id.clone(); self.select(id.clone(), How::Slide); self.open(Menu::Game(id)); return; } }
        if self.look("hover") == "off" || self.spin.is_some() || !self.menus.is_empty() || self.idle || self.launching > self.time { return; }
        let Some(p) = m.at.filter(|p| free(*p, self)) else { return };
        let Some(i) = hit(p) else { return };
        let (a, b) = if self.tall { (m.delta.x, m.delta.y) } else { (m.delta.y, m.delta.x) };
        // Heading down towards the buttons doesn't count as pointing.
        self.aim = self.aim * 0.7 + vec2(b.abs(), a.abs());
        if m.moved && self.aim.y <= self.aim.x * 1.4 && self.sel.as_ref() != Some(&self.item(i).id) { self.focus = Focus::Home; self.select(self.item(i).id.clone(), How::Slide); }
        if m.moved { self.edge_live = self.time + 1.2; }
        // The open slat is wide, so only the rim of the wall itself counts, not anywhere on an outermost game.
        let (along, rim) = (if self.tall { p.y - r.top() } else { p.x - r.left() }, (self.u * 5.0).max(if self.sel.as_ref() == Some(&self.item(i).id) { 0.0 } else { t.iter().find(|x| x.0 == i).map_or(0.0, |x| x.1) }));
        // Holding at the outermost slat brings more in from that side.
        let (f, l) = (t[0].0, t[t.len() - 1].0);
        if i == l && l + 1 < self.shown.len() && along > self.wall_len - rim || i == f && f > 0 && along < rim {
            if self.time >= self.edge_at && self.edge_live > self.time {
                self.edge_at = self.time + 0.13;
                self.edge_live = self.time + 1.2;
                let to = if i == l { self.first = f + 1; l + 1 } else { self.first = f - 1; f - 1 };
                if self.sel.as_ref() == Some(&self.item(i).id) { self.select(self.item(to).id.clone(), How::Slide); }
            }
            self.moving |= self.edge_live > self.time;
        } else { self.edge_at = self.time + 0.25; }
    }

    fn draw_wall(&mut self, p: &Painter, r: Rect, dt: f32, speed: f32, st: &Style) -> bool {
        let new = (if self.tall { r.height() } else { r.width() }) * 1.0;
        if (new - self.wall_len).abs() > 0.5 { let k = new / self.wall_len.max(1.0); self.widths.values_mut().for_each(|w| *w *= k); let fresh = self.wall_len <= 0.0; self.wall_len = new; if fresh { self.centre(); } }
        if self.shown.is_empty() { self.widths.clear(); return false; }
        self.point_at_slats(r);
        let (target, open_w, one) = self.slats(self.wall_len);
        // Ease every width towards its target. All by the same share, so they always add up to the whole wall.
        let speed = if self.idle { speed.min(4.0) } else if self.launching > 0.0 && self.launching > self.time { speed.min(12.0) } else { speed };
        let k = if speed > 1e4 || self.widths.is_empty() { 1.0 } else { 1.0 - (-dt * speed).exp() };
        let goal: HashMap<usize, f32> = target.iter().copied().collect();
        let mut row = vec![];
        let mut busy = false;
        for n in 0..self.shown.len() {
            let id = &self.view.games[self.shown[n]].id;
            let t = goal.get(&n).copied().unwrap_or(0.0);
            let w = self.widths.get(id).copied().unwrap_or(0.0);
            let mut x = w + (t - w) * k;
            if (x - t).abs() < 0.3 { x = t; } else { busy = true; }
            if x > 0.0 { if w != x { self.widths.insert(id.clone(), x); } row.push((n, x)); } else if w != 0.0 { self.widths.remove(id); }
        }
        let live: HashSet<&String> = self.shown.iter().map(|&i| &self.view.games[i].id).collect();
        self.widths.retain(|id, _| live.contains(id));
        let sum: f32 = row.iter().map(|x| x.1).sum();
        let fit = if sum > 0.0 { self.wall_len / sum } else { 1.0 };
        let mut at = if self.tall { r.top() } else { r.left() };
        let sel = self.at();
        for (n, w) in row {
            let w = w * fit;
            let s = if self.tall { Rect::from_min_size(pos2(r.left(), at), vec2(r.width(), w)) } else { Rect::from_min_size(pos2(at, r.top()), vec2(w, r.height())) };
            at += w;
            if w < 0.5 { continue; }
            let open = ((w - one * 1.9) / (open_w - one * 1.9).max(1.0)).clamp(0.0, 1.0);
            self.draw_slat(p, s, n, open, open_w.max(w), one, sel == Some(n), st);
        }
        busy
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slat(&mut self, p: &Painter, s: Rect, n: usize, open: f32, art_w: f32, one: f32, is_sel: bool, st: &Style) {
        let u = self.u;
        // With thousands of games a book is a sliver, and a plain color does.
        let sliver = s.width() * self.ppp < 10.0 && !is_sel;
        if !sliver { self.ask(n, Part::Hero, s.height().max(s.width() / 1.25).max(if is_sel { art_w / 1.25 } else { 0.0 })); }
        if is_sel || open > 0.3 { self.ask(n, Part::Logo, s.height() * 0.3); }
        let g = self.item(n).clone();
        let gap = st.gap * u / 10.0;
        let s = if self.tall { s.with_max_y((s.bottom() - gap).max(s.top())) } else { s.with_max_x((s.right() - gap).max(s.left())) };
        let corner = st.corners.min(s.width() / 2.0).min(s.height() / 2.0);
        // Games lose their color the longer they're left alone.
        let d = words::days_ago(g.last);
        let dust = if self.look("fade") == "off" || g.kind != Kind::Here { 1.0 } else if g.last <= 0 { 0.2 } else if d <= 14 { 1.0 } else { (1.0 - (d - 14) as f32 / 226.0 * 0.8).max(0.2) };
        let light = st.slat_light + (1.0 - st.slat_light) * open;
        let art = if self.tall { vec2(s.width(), art_w) } else { vec2(art_w, s.height()) };
        let (hue, _) = self.hue(&g);
        // All the shading goes into the picture itself, so each pixel is only drawn once: the far edge falls into shadow,
        // closed slats get a dark foot for the name, and the open one darkens behind its title.
        let (shut, tall, named) = (1.0 - open, self.tall, self.look("names") == "on");
        let face = (open * 2.0 - 1.0).clamp(0.0, 1.0) * (1.0 - self.ambient);
        let dark = self.use_tex(&g.id, Part::Logo).is_some_and(|t| t.t.is_some() && t.look.dark);
        let title = if dark || g.kind == Kind::Store { 0.0 } else { 0.72 * face };
        let shade = |x: f32, y: f32| {
            let ramp = |v: f32, a: f32, b: f32| ((v - a) / (b - a)).clamp(0.0, 1.0);
            let (edge, foot) = if tall { (ramp(y, 0.35, 1.0), ramp(x, 0.62, 0.0)) } else { (ramp(x, 0.35, 1.0), ramp(y, 0.38, 0.845)) };
            (1.0 - 0.39 * shut * edge) * (1.0 - if named { 0.886 * shut * foot } else { 0.0 }) * (1.0 - title * ramp(y, 0.38, 1.0))
        };
        let mut baked = false;
        if let Some((Some(t), grey)) = self.use_tex(&g.id, Part::Hero).map(|t| (t.t.as_ref().map(|t| (t.id(), t.size_vec2())), t.grey.as_ref().map(|t| t.id()))) {
            let uv = cover_uv(t.1, art, s);
            let fade = (1.0 - dust) * (1.0 - open);
            if corner < 1.0 { shaded(p, s, t.0, uv, |x, y| (light * shade(x, y) * 255.0) as u8, 1.0); } else { image(p, s, t.0, uv, Color32::from_gray((light * 255.0) as u8), corner); }
            if let (Some(gr), true) = (grey, fade > 0.01) { if corner < 1.0 { shaded(p, s, gr, uv, |x, y| (light * shade(x, y) * 255.0) as u8, fade); } else { image(p, s, gr, uv, Color32::from_gray((light * 255.0) as u8).gamma_multiply(fade), corner); } }
            baked = corner < 1.0;
        } else { p.rect_filled(s, corner, crate::art::rgb(hue, 25.0, 16.0)); }
        if shut > 0.01 && corner < 1.0 {
            let a = Color32::from_white_alpha((46.0 * shut) as u8); // the lit edge
            if self.tall { fade_y(p, s.with_max_y(s.top() + 2.0), a, Color32::TRANSPARENT); } else { fade_x(p, s.with_max_x(s.left() + 2.0), a, Color32::TRANSPARENT); }
        }
        let clip = p.with_clip_rect(s.intersect(p.clip_rect()));
        if named && shut > 0.01 {
            // Closed slats get a dark foot, so the name reads on any picture.
            let dark = Color32::from_black_alpha((226.0 * shut) as u8);
            let size = (u * 2.9).min(one * 0.56);
            let c = Color32::WHITE.gamma_multiply((shut * 1.6 - 0.6).clamp(0.0, 1.0));
            if self.tall {
                if !baked { fade_x(&clip, s.with_max_x(s.left() + s.width() * 0.62), dark, Color32::TRANSPARENT); }
                let t = line(p, &g.name, font("spine", size), c, s.width() * 0.8);
                clip.galley(pos2(s.left() + u * 4.0, s.center().y - t.size().y / 2.0), t, c);
            } else {
                if !baked {
                    let foot = s.with_min_y(s.bottom() - s.height() * 0.62);
                    fade_y(&clip, foot.with_max_y(foot.bottom() - foot.height() * 0.25), Color32::TRANSPARENT, dark);
                    clip.rect_filled(foot.with_min_y(foot.bottom() - foot.height() * 0.25), 0.0, dark);
                }
                if c.a() > 0 {
                    let t = line(p, &g.name, font("spine", size), c, s.height() * if g.kind == Kind::Store { 0.7 } else { 0.84 });
                    let at = pos2(s.center().x - t.size().y / 2.0, s.bottom() - u * 2.0);
                    clip.add(eframe::epaint::TextShape::new(at, t, c).with_angle(-std::f32::consts::FRAC_PI_2));
                }
            }
        }
        let playing = self.running(&g.id).is_some();
        if g.kind == Kind::Store || playing {
            // A price tag at the top, so a shelf can be shopped without opening anything. A game that's up says so in the same place.
            let tag = if playing { "Playing".into() } else if g.pinned { "Yours".into() } else if g.price == "Free" { "Free".into() } else if g.off > 0 { format!("-{}%", g.off) } else { String::new() };
            if !tag.is_empty() {
                let f = fit(p, &tag, "head", (u * 2.3).min(one * 0.4), one * 0.92);
                let t = p.layout_no_wrap(tag, f, self.colors.lamp_ink);
                let r = Rect::from_min_size(s.min, t.size() + vec2(t.size().y * 0.7, t.size().y * 0.35));
                clip.rect_filled(r, 0.0, crate::art::rgb(hue, 78.0, 80.0));
                clip.galley(r.center() - t.size() / 2.0, t, self.colors.lamp_ink);
            }
        } else if g.pinned {
            let c = crate::art::rgb(hue, 80.0, 80.0);
            let (w, h, x) = (egui::lerp(one * 0.3..=u * 2.0, open), egui::lerp(u * 2.4..=u * 4.0, open), egui::lerp(s.center().x..=s.left() + u * 6.0, open));
            if self.tall { clip.rect_filled(Rect::from_center_size(pos2(s.left() + u * 1.2, s.top() + one.min(s.height()) * 0.5), vec2(u * 2.4, one * 0.3)), 0.0, c); } else { clip.rect_filled(Rect::from_min_size(pos2(x - w / 2.0, s.top()), vec2(w, h)), 0.0, c); }
        }
        if is_sel { self.go_rects.clear(); }
        if face <= 0.0 { return; }

        // The open slat: logo or name, and the two buttons, so the mouse never has to cross other games to reach them.
        let logo = self.use_tex(&g.id, Part::Logo).map(|t| (t.t.as_ref().map(|t| (t.id(), t.size_vec2())), t.look.dark));
        let dark = matches!(logo, Some((Some(_), true)));
        if !dark && !baked { fade_y(&clip, s.with_min_y(s.top() + s.height() * 0.38), Color32::TRANSPARENT, Color32::from_black_alpha((184.0 * face) as u8)); }
        let (left, bh) = (s.left() + u * 5.0, u * 6.0);
        let low = if g.kind == Kind::Store { 2.0 } else { 5.0 };
        let left = if g.kind == Kind::Store { s.left() + u * 2.0 } else { left };
        let by = s.bottom() - u * low - bh;
        let room = if self.tall { s.width() } else { art_w.min(s.width().max(art_w * 0.6)) } - u * 10.0;
        let bottom = by - u * 3.0;
        match logo {
            Some((Some((t, size)), _)) => {
                let k = (room.min(u * 62.0) * 0.72 / size.x).min(s.height() * 0.3 / size.y);
                let at = Rect::from_min_size(pos2(left, bottom - size.y * k), size * k);
                if dark { glow(&clip, at.expand2(vec2(u * 9.0, u * 8.0)), Color32::WHITE.gamma_multiply(0.62 * face)); }
                image(&clip, at, t, FULL_UV, Color32::WHITE.gamma_multiply(face), 0.0);
            }
            // Store pictures have the title in them already.
            Some((None, _)) if g.kind == Kind::Store && g.art.hero.is_some() => {}
            Some((None, _)) => { let f = fit(p, &g.name, "big", u * if g.name.chars().count() > 36 { 5.4 } else { 9.0 }, room); let sky = bottom - s.top() - u * 2.0;
                let mut f = f;
                let mut t = block(p, &g.name, f.clone(), Color32::WHITE.gamma_multiply(face), room, 4, 0.94);
                while t.size().y > sky && f.size > u * 2.6 { f.size *= 0.85; t = block(p, &g.name, f.clone(), Color32::WHITE.gamma_multiply(face), room, 4, 0.94); } clip.galley(pos2(left, bottom - t.size().y), t, Color32::WHITE); }
            None => {}
        }
        if !is_sel { return; }
        let label = self.verb(&g);
        let tune = if g.tune > 0 { format!("Tune, {}", words::plural(g.tune, "idea")) } else { "Tune".into() };
        let pal = self.colors;
        let a = self.button(&clip, pos2(left, by), bh, label, "head", u * 2.5, u * 4.4, if self.main_on() { Some(pal.lamp) } else { None }, face);
        if g.kind != Kind::Here { self.go_rects = vec![a.0]; if a.1 { self.close(); self.want_play = true; } return; }
        let b = self.button(&clip, pos2(a.0.right() + u * 1.2, by), bh, &tune, "bold", u * 2.1, u * 2.6, None, face);
        self.go_rects = vec![a.0, b.0];
        if a.1 { self.close(); self.want_play = true; } else if b.1 { self.close(); self.pad(Pad::Tune); }
    }

    /// A button on top of a picture. Returns where it is and whether it was just pressed.
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, p: &Painter, at: Pos2, h: f32, label: &str, face: &str, size: f32, pad: f32, fill: Option<Color32>, alpha: f32) -> (Rect, bool) {
        let ink = if fill.is_some() { self.colors.lamp_ink } else { Color32::WHITE };
        let t = p.layout_no_wrap(label.into(), font(face, size), ink.gamma_multiply(alpha));
        let r = Rect::from_min_size(at, vec2(t.size().x + pad * 2.0, h));
        let over = self.mouse.at.is_some_and(|m| r.contains(m)) && !self.mouse_in_menu;
        p.rect_filled(r, 0.0, fill.map(|c| if over { self.colors.ink } else { c }).unwrap_or(Color32::from_black_alpha(if over { 220 } else { 158 })).gamma_multiply(alpha));
        p.galley(r.center() - t.size() / 2.0, t, ink);
        (r, over && self.mouse.press.is_some_and(|m| r.contains(m)))
    }

    /// When a page has nothing to show, what to do about it. Enter presses it too.
    fn way_out_label(&self) -> Option<&'static str> {
        if self.filter == Filter::Store { return (self.view.shop.stage == Stage::Offline && self.look_up.is_none()).then_some("Try again"); }
        if !self.view.ready { None } else if !self.query.is_empty() { Some("Look for it on Steam") } else if self.filter == Filter::All { Some("Add a game") } else { None }
    }
    fn way_out(&mut self) {
        if self.way_out_label().is_none() { return; }
        self.close();
        let q = self.query.trim().to_string();
        if self.filter == Filter::Store { self.knock(&sound::step()); self.tell(Cmd::Shop(q)); }
        else if q.is_empty() { self.tell(Cmd::AddGame); }
        else { self.show(Filter::Store); self.search(q.clone()); self.look_up = Some((q, self.time)); self.moving = true; }
    }
    fn draw_empty(&mut self, p: &Painter, r: Rect) {
        let shop = &self.view.shop;
        let s = if self.filter == Filter::Store {
            if shop.stage == Stage::Offline { "The store can't be reached. Check your internet, then try again." } else if shop.stage != Stage::Ready || self.look_up.is_some() { "Fetching the store." } else if self.query.is_empty() { "The store has nothing to show right now." } else { &format!("Steam has nothing called \u{201C}{}\u{201D}.", self.query) }
        } else if self.filter == Filter::Owned && self.query.is_empty() { "Nothing here right now. This lists what Steam and Epic say you own but haven't installed." }
        else if !self.view.ready { "Looking for your games." } else if !self.query.is_empty() { &format!("Nothing here is called \u{201C}{}\u{201D}.", self.query) }
            else if !self.wall() && self.filter == Filter::Pinned { "Nothing pinned yet. Open a game's Options and choose Pin to the front." } else if !self.wall() && self.filter == Filter::Tune { "Every game is set up the way you want it." } else { "No games found yet. Install one from any launcher, or add one yourself." };
        let t = block(p, s, font("head", self.u * 5.0), self.colors.ink, r.width() * 0.7, 4, 1.1);
        let at = pos2(r.left() + self.u * 5.0, r.center().y - t.size().y / 2.0);
        let below = at + vec2(0.0, t.size().y + self.u * 3.0);
        p.galley(at, t, self.colors.ink);
        self.go_rects.clear();
        if let Some(label) = self.way_out_label() {
            let u = self.u;
            let (b, pressed) = self.button(p, below, u * 6.4, label, "head", u * 2.5, u * 4.4, Some(self.colors.lamp), 1.0);
            self.go_rects.push(b);
            if pressed { self.want_play = true; }
        }
    }

    /// Search, tabs and the full screen button. Returns where it is.
    fn top_bar(&mut self, ui: &mut egui::Ui, r: Rect) -> Rect {
        let (u, pal) = (self.u, self.colors);
        let p = ui.painter().clone();
        // Top bar: search, filters, full screen
        self.pick_rect = None;
        let bar = Rect::from_min_size(r.min + vec2(u * 3.4, u * 2.2), vec2(r.width() - u * 6.8, u * 5.2));
        let find = Rect::from_min_size(bar.min, vec2((u * 36.0).min(bar.width() * if bar.width() < u * 85.0 { 0.23 } else { 0.34 }), bar.height()));
        p.rect_filled(find, 0.0, pal.up);
        let before = self.query.clone();
        let menu = !self.menus.is_empty();
        let hint = if self.filter == Filter::Store { "Search Steam" } else if find.width() < u * 18.0 { "Find" } else { "Find a game" };
        let out = ui.put(find.shrink2(vec2(u * 1.8, u * 0.9)), egui::TextEdit::singleline(&mut self.query).id(Id::new(FIND)).frame(false).font(font("body", u * 2.1)).text_color(pal.ink).hint_text(egui::RichText::new(hint).color(pal.soft)).char_limit(40).interactive(!menu));
        if self.mouse.press.is_some_and(|m| find.contains(m)) && !menu || std::mem::take(&mut self.find_wants) { out.request_focus(); self.focus = Focus::Find; }
        if out.has_focus() && self.focus != Focus::Find && !out.gained_focus() { out.surrender_focus(); }
        if out.has_focus() { self.focus = Focus::Find; p.rect_filled(find.with_min_y(find.bottom() - u * 0.3), 0.0, pal.lamp); } else if self.focus == Focus::Find { self.focus = Focus::Home; }
        if self.query != before { let q = self.query.clone(); self.search(q); }
        let games = &self.view.games;
        let n = |f: &dyn Fn(&Item) -> bool| games.iter().filter(|g| !g.hidden && f(g)).count();
        // No number is better than a nought.
        let some = |s: &str, n: usize| if n == 0 { s.to_string() } else { format!("{s} {n}") };
        let tabs = TABS.map(|f| (f, match f {
            Filter::All => some("Ready", n(&|g| g.kind == Kind::Here)), Filter::Pinned => some("Pinned", n(&|g| g.pinned && g.kind == Kind::Here)), Filter::Tune => some("To tune", n(&|g| g.tune > 0)),
            Filter::Owned => some("Not installed", n(&|g| g.kind == Kind::Owned)), Filter::Store => "Store".into(),
        }));
        let mut x = find.right() + u * 1.2;
        let mut set = None;
        // In a small window the numbers go first, then the space between.
        let room = bar.right() - u * 13.0 - x;
        let wide = |short: bool, gap: f32| tabs.iter().map(|t| p.layout_no_wrap(if short { t.1.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ').to_string() } else { t.1.clone() }, font("bold", u * 2.1), pal.ink).size().x + gap).sum::<f32>();
        let (short, gap) = if wide(false, u * 3.2) <= room { (false, u * 3.2) } else if wide(true, u * 3.2) <= room { (true, u * 3.2) } else { (true, u * 1.4) };
        for (k, (f, s)) in tabs.into_iter().enumerate() {
            let s = if short { s.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ').to_string() } else { s };
            let over = |r: Rect| self.mouse.at.is_some_and(|m| r.contains(m)) && !self.mouse_in_menu;
            let t = p.layout_no_wrap(s, font("bold", u * 2.1), Color32::PLACEHOLDER);
            let b = Rect::from_min_size(pos2(x, bar.top()), vec2(t.size().x + gap, bar.height()));
            x = b.right();
            p.galley(b.center() - t.size() / 2.0, t, if self.filter == f || over(b) { pal.ink } else { pal.soft });
            if self.filter == f { p.rect_filled(b.with_min_y(b.bottom() - u * 0.3), 0.0, pal.lamp); }
            if matches!(self.focus, Focus::Tabs(i) if i == k) && !menu { p.rect_stroke(b, 0.0, egui::Stroke::new(u * 0.3, pal.ink), egui::StrokeKind::Inside); }
            if over(b) && self.mouse.press.is_some() { set = Some(f); }
        }
        if let Some(f) = set { self.close(); self.show(f); }
        let t = p.layout_no_wrap(if self.view.full { "Window" } else { "Full screen" }.into(), font("bold", u * 2.1), Color32::PLACEHOLDER);
        let b = Rect::from_min_max(pos2(bar.right() - t.size().x - u * 1.6, bar.top()), bar.max);
        if x > b.left() { return bar; } // no room; F11 and Settings do the same
        let over = self.mouse.at.is_some_and(|m| b.contains(m)) && !self.mouse_in_menu;
        p.galley(b.center() - t.size() / 2.0, t, if over { pal.ink } else { pal.soft });
        if over && self.mouse.press.is_some() { self.tell(Cmd::Full(!self.view.full)); }
        // Settings has this too, for when there's no room.
        if self.may_pick() {
            for s in ["What should I play?", "Pick for me"] {
                let t = p.layout_no_wrap(s.into(), font("bold", u * 2.1), pal.ink);
                let q = Rect::from_min_max(pos2(b.left() - u * 1.6 - t.size().x - u * 3.6, bar.top()), pos2(b.left() - u * 1.6, bar.bottom()));
                if q.left() < x + u { continue; }
                let over = self.mouse.at.is_some_and(|m| q.contains(m)) && !self.mouse_in_menu;
                p.rect_filled(q, 0.0, if over { pal.line } else { pal.up });
                p.galley(q.center() - t.size() / 2.0, t, pal.ink);
                if self.focus == Focus::Tabs(TABS.len()) && !menu { p.rect_stroke(q, 0.0, egui::Stroke::new(u * 0.3, pal.ink), egui::StrokeKind::Inside); }
                if over && self.mouse.press.is_some() { self.want_pick = true; }
                self.pick_rect = Some(q);
                break;
            }
        }
        bar
    }

    // ---------- the bookshelf ----------

    /// Sorts what's shown onto shelves: the store has its own, your games are spread evenly so all of them fit without scrolling.
    /// Games you haven't installed stand on shelves the same size as the ones you have. There can be far more of them, so those scroll.
    fn shelve(&mut self) {
        self.shelves.clear();
        let n = self.shown.len();
        if !matches!(self.mode(), Mode::Shelf | Mode::Store) || n == 0 { return; }
        if self.filter == Filter::Store {
            let mut from = 0;
            for (l, k) in &self.view.shop.rows { self.shelves.push(Row1 { label: l.clone(), from, to: from + k }); from += k; }
            return;
        }
        let a = self.covers;
        let shape = if a.height() > 0.0 { a.width() / a.height() } else { 2.0 };
        // Books look right at about a third as wide as they are tall.
        let fit = |n: usize| (1..=8usize).min_by(|x, y| { let f = |r: usize| ((shape * (r * r) as f32 / n as f32) / 0.32).ln().abs(); f(*x).total_cmp(&f(*y)) }).unwrap().min(n);
        let here = if self.filter == Filter::Owned { self.view.games.iter().filter(|g| g.kind == Kind::Here && !g.hidden).count() } else { 0 };
        let rows = if here > 0 {
            self.slots = fit(here);
            // As many on each as the installed ones have, or as many as look right if there are only a few of those.
            let each = here.div_ceil(self.slots).max((shape * self.slots as f32 / 0.32) as usize).max(1);
            n.div_ceil(each)
        } else { self.slots = fit(n); self.slots };
        let mut from = 0;
        for r in 0..rows { let k = n / rows + (r < n % rows) as usize; self.shelves.push(Row1 { label: String::new(), from, to: from + k }); from += k; }
    }
    fn shelf_of(&self, n: usize) -> usize { self.shelves.iter().position(|s| (s.from..s.to).contains(&n)).unwrap_or(0) }
    /// Up or down one shelf, to whatever stands nearest.
    fn shelf_row(&mut self, by: i32) -> bool {
        let Some(at) = self.at() else { return false };
        let k = self.shelf_of(at);
        let (Some(a), Some(b)) = (self.shelves.get(k), usize::try_from(k as i32 + by).ok().and_then(|x| self.shelves.get(x))) else { return false };
        let share = (at - a.from) as f32 / (a.to - a.from).max(2) as f32;
        // Store shelves aren't all full, so there it's the same place counted from the left.
        let i = if self.filter == Filter::Store { at - a.from } else { (share * (b.to - b.from) as f32).round() as usize };
        let id = self.item(b.from + i.min(b.to - b.from - 1)).id.clone();
        self.select(id, How::Step);
        true
    }
    /// Where every book on one shelf is heading: (which, left edge, width), and the widths of a closed and an open one.
    fn books(&self, k: usize, r: Rect) -> (Vec<(usize, f32, f32)>, f32, f32) {
        let s = &self.shelves[k];
        let n = s.to - s.from;
        let most = r.height() * if self.filter == Filter::Store { 1.75 } else { 0.72 }; // store pictures lie on their side
        let even = (r.width() / n as f32).min(most);
        let open = (r.height() * if self.filter == Filter::Store { 2.1 } else { 1.3 }).max(self.u * 46.0).min(r.width() * 0.5).max(even);
        let at = self.at().filter(|a| (s.from..s.to).contains(a));
        let launch = self.launching > self.time;
        let shut = if n > 1 { ((r.width() - open) / (n - 1) as f32).min(even) } else { even };
        let mut x = r.left();
        let v = (s.from..s.to).map(|i| {
            let w = match at { None => even, Some(a) if a == i => if launch { r.width() } else { open }, Some(_) => if launch { 0.0 } else { shut } };
            let e = (i, x, w); x += w; e
        }).collect();
        (v, if at.is_some() { shut } else { even }, open)
    }

    /// Where each game on the shelves is heading, for tests.
    pub fn book_rects(&self) -> Vec<Rect> { (0..self.shelves.len()).flat_map(|k| { let r = self.shelf_rects[k]; self.books(k, r).0.into_iter().map(move |(_, x, w)| Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()))) }).collect() }
    pub fn at_now(&self) -> usize { self.at().unwrap_or(0) }

    fn draw_shelf(&mut self, ui: &mut egui::Ui, r: Rect, dt: f32, speed: f32, st: &Style) -> bool {
        let (u, pal) = (self.u, self.colors);
        let bar = self.top_bar(ui, r);
        let p = ui.painter().clone();
        let area = Rect::from_min_max(pos2(r.left() + u * 1.6, bar.bottom() + u * 1.8), pos2(r.right() - u * 1.6, r.bottom().max(bar.bottom() + u * 1.8)));
        if self.covers.size() != area.size() { self.covers = area; self.shelve(); self.widths.clear(); self.reveal(); self.scroll = self.scroll_want; }
        self.covers = area;
        if self.shelves.is_empty() { return false; }
        // Each shelf is a row of games standing on a board.
        let label = if self.filter == Filter::Store { u * 4.0 } else { 0.0 };
        let board = u * 1.0;
        let rows = self.shelves.len();
        let step = area.height() / self.slots as f32;
        let tall = (step - label - board * 1.8).max(u * 4.0);
        let mut busy = false;
        let most = step * rows.saturating_sub(self.slots) as f32;
        self.scroll_want = self.scroll_want.clamp(0.0, most);
        let d = self.scroll_want - self.scroll;
        if d.abs() < 0.5 || self.look("motion") == "off" { self.scroll = self.scroll_want; } else { self.scroll += d * (1.0 - (-dt * 18.0).exp()); busy = true; }
        let tall = if self.filter == Filter::Store { tall.min(area.width() * 0.3) } else { tall };
        self.shelf_rects = (0..rows).map(|k| Rect::from_min_size(pos2(area.left(), area.top() + step * k as f32 + label - self.scroll), vec2(area.width(), tall))).collect();
        self.point_at_shelf(area);

        let speed = if self.launching > self.time { speed.min(12.0) } else { speed };
        let k = if speed > 1e4 || self.widths.is_empty() { 1.0 } else { 1.0 - (-dt * speed).exp() };
        let sel = self.at();
        let whole = p;
        let p = if most > 0.0 { whole.with_clip_rect(area.expand2(vec2(u * 1.6, 0.0)).intersect(whole.clip_rect())) } else { whole.clone() };
        // Names, logos and buttons shrink with the shelves.
        let small = (tall / (u * 40.0)).clamp(0.52, 1.0);
        for i in 0..rows {
            let r = self.shelf_rects[i];
            if most > 0.0 && (r.top() >= area.bottom() || r.bottom() + board * 1.8 <= area.top()) { continue; }
            let row = self.shelves[i].clone();
            if !row.label.is_empty() { p.text(pos2(r.left() + u * 0.4, r.top() - u * 0.8), Align2::LEFT_BOTTOM, &row.label, font("head", u * 2.3), pal.ink); }
            let y = r.bottom();
            p.rect_filled(Rect::from_min_max(pos2(area.left() - u * 1.6, y), pos2(area.right() + u * 1.6, y + board)), 0.0, pal.line);
            fade_y(&p, Rect::from_min_max(pos2(area.left() - u * 1.6, y + board), pos2(area.right() + u * 1.6, y + board * 1.8)), Color32::from_black_alpha(110), Color32::TRANSPARENT);
            let (books, shut, open_w) = self.books(i, r);
            let full: f32 = books.iter().map(|b| b.2).sum();
            let mut now: Vec<(usize, f32)> = vec![];
            for &(n, _, want) in &books {
                let id = self.item(n).id.clone();
                let w = *self.widths.get(&id).unwrap_or(&want);
                let mut w = w + (want - w) * k;
                if (w - want).abs() < 0.3 { w = want; } else { busy = true; }
                self.widths.insert(id, w);
                now.push((n, w));
            }
            let sum: f32 = now.iter().map(|x| x.1).sum();
            // A full shelf stays full while things slide; one with room to spare can breathe.
            let fit = if full >= r.width() - 1.0 && sum > 0.0 { r.width() / sum } else { 1.0 };
            let mut x = r.left();
            let (was_u, was_tall) = (self.u, std::mem::replace(&mut self.tall, false));
            self.u = u * small;
            for (n, w) in now {
                let w = w * fit;
                let s = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
                x += w;
                if w < 0.5 { continue; }
                let open = if sel == Some(n) || w > shut * 1.05 { ((w - shut) / (open_w - shut).max(1.0)).clamp(0.0, 1.0) } else { 0.0 };
                self.draw_slat(&p, s, n, open, open_w.max(w), shut.min(w.max(1.0)).max(u), sel == Some(n), st);
            }
            (self.u, self.tall) = (was_u, was_tall);
        }
        if most > 0.0 {
            let h = area.height() * self.slots as f32 / rows as f32;
            whole.rect_filled(Rect::from_min_size(pos2(r.right() - u * 1.1, area.top() + (area.height() - h) * self.scroll / most), vec2(u * 0.6, h)), 0.0, pal.soft);
        }
        if self.ambient > 0.0 { whole.rect_filled(r, 0.0, Color32::from_black_alpha((120.0 * self.ambient) as u8)); }
        busy
    }

    fn point_at_shelf(&mut self, area: Rect) {
        let m = self.mouse;
        // The gap under a shelf counts as that shelf, so there are no dead spots between them.
        let hit = |p: Pos2, s: &Self| -> Option<usize> {
            if !area.contains(p) || s.mouse_in_menu { return None; }
            let k = s.shelf_rects.iter().rposition(|r| p.y >= r.top())?;
            if p.y > s.shelf_rects[k].bottom() + s.u * 2.0 { return None; }
            s.books(k, s.shelf_rects[k]).0.iter().find(|b| p.x < b.1 + b.2).map(|b| b.0)
        };
        if let Some(p) = m.press.filter(|p| area.contains(*p) && !self.mouse_in_menu) {
            if !self.menus.is_empty() { return self.close(); }
            if self.go_rects.iter().any(|g| g.contains(p)) { return; }
            if self.time - self.last_press.0 < 0.4 && self.last_press.1.is_some() && self.last_press.1 == self.sel { self.last_press.1 = None; self.want_play = true; return; }
            if let Some(i) = hit(p, self) { let id = self.item(i).id.clone(); self.last_press = (self.time, Some(id.clone())); self.select(id, How::Slide); }
            self.focus = Focus::Home;
            return;
        }
        if let Some(p) = m.right { if let (Some(i), true) = (hit(p, self), self.menus.is_empty()) { let id = self.item(i).id.clone(); let kind = self.item(i).kind; self.select(id.clone(), How::Slide); if kind != Kind::Store { self.open(Menu::Game(id)); } return; } }
        if self.look("hover") == "off" || self.spin.is_some() || !self.menus.is_empty() || self.idle || self.launching > self.time { return; }
        let Some(i) = m.at.and_then(|p| hit(p, self)) else { return };
        if self.sel.as_ref() == Some(&self.item(i).id) { self.rest_at = 0.0; self.aim = self.aim * 0.7 + vec2(m.delta.x.abs(), m.delta.y.abs()); return; }
        if m.moved {
            self.aim = self.aim * 0.7 + vec2(m.delta.x.abs(), m.delta.y.abs());
            // Passing over a shelf on the way to another one doesn't open everything in between, but stopping there does.
            let passing = self.aim.y > self.aim.x * 1.4 && self.aim.y > self.u * 0.8 && self.at().is_some_and(|a| self.shelf_of(a) != self.shelf_of(i));
            self.rest_at = if passing { self.time + 0.07 } else { self.time };
        }
        if self.rest_at > 0.0 {
            if self.time >= self.rest_at { self.rest_at = 0.0; self.focus = Focus::Home; let id = self.item(i).id.clone(); self.select(id, How::Slide); } else { self.moving = true; }
        }
    }

    /// The wheel on shelves that scroll: on by a whole shelf, with the same place on it picked.
    fn turn_shelf(&mut self, by: i32) {
        self.scroll_want += by as f32 * self.covers.height() / self.slots as f32;
        self.shelf_row(by);
    }

    // ---------- covers ----------

    fn cover_size(&self, w: f32, st: &Style) -> (usize, f32, f32, Vec2) {
        let u = self.u;
        let (gx, inner) = (u * 2.2, w - u * 6.8);
        let c = (((inner + gx) / (u * st.cover + gx)) as usize).max(1);
        let cw = (inner - gx * (c - 1) as f32) / c as f32;
        (c, cw, cw * 1.5 + u * 6.2, vec2(gx, u * 2.4))
    }
    /// Scrolls just enough to show the picked cover, or its whole shelf.
    fn reveal(&mut self) {
        if self.covers.width() <= 0.0 { return; }
        if self.mode() == Mode::Shelf && !self.shelves.is_empty() {
            let (h, Some(at)) = (self.covers.height(), self.at()) else { return };
            let step = h / self.slots as f32;
            let top = self.shelf_of(at) as f32 * step;
            self.scroll_want = self.scroll_want.min(top).max(top + step - h);
            return;
        }
        if self.mode() != Mode::Covers { return; }
        let st = Style::new(&self.view.style);
        let (c, _, h, gap) = self.cover_size(self.covers.width(), &st);
        let Some(at) = self.at() else { return };
        let (top, u) = ((at / c) as f32 * (h + gap.y), self.u);
        self.scroll_want = self.scroll_want.min(top).max(top + h + u * 3.0 - self.covers.height());
    }
    fn draw_covers(&mut self, ui: &mut egui::Ui, r: Rect, dt: f32, st: &Style) -> bool {
        let (u, pal) = (self.u, self.colors);
        let p = ui.painter().clone();
        let mut busy = false;

        let bar = self.top_bar(ui, r);

        // Covers
        let area = Rect::from_min_max(pos2(r.left(), bar.bottom() + u * 1.2), pos2(r.right(), r.bottom().max(bar.bottom() + u * 1.2)));
        if self.covers.size() != area.size() { self.covers = area; self.reveal(); }
        self.covers = area;
        let (c, cw, ch, gap) = self.cover_size(area.width(), st);
        self.columns = c;
        let rows = self.shown.len().div_ceil(c);
        let total = rows as f32 * (ch + gap.y) + u * 2.0;
        self.scroll_want = self.scroll_want.clamp(0.0, (total - area.height()).max(0.0));
        let d = self.scroll_want - self.scroll;
        if d.abs() < 0.5 || self.look("motion") == "off" { self.scroll = self.scroll_want; } else { self.scroll += d * (1.0 - (-dt * 22.0).exp()); busy = true; }
        let clip = p.with_clip_rect(area);
        let from = (self.scroll / (ch + gap.y)) as usize * c;
        let to = (((self.scroll + area.height()) / (ch + gap.y)) as usize + 1) * c;
        let mut todo: Option<(String, u8)> = None;
        for n in from..to.min(self.shown.len()) {
            let at = pos2(area.left() + u * 3.4 + (n % c) as f32 * (cw + gap.x), area.top() + u * 0.8 + (n / c) as f32 * (ch + gap.y) - self.scroll);
            let pic = Rect::from_min_size(at, vec2(cw, cw * 1.5));
            let cell = Rect::from_min_size(at, vec2(cw, ch));
            self.ask(n, Part::Cover, cw * 1.5);
            let g = self.item(n).clone();
            let (hue, _) = self.hue(&g);
            let corner = st.corners.min(cw / 2.0);
            match self.use_tex(&g.id, Part::Cover).and_then(|t| t.t.as_ref().map(|t| (t.id(), t.size_vec2()))) {
                Some((t, size)) => image(&clip, pic, t, cover_uv(size, pic.size(), pic), Color32::WHITE, corner),
                None => { clip.rect_filled(pic, corner, crate::art::rgb(hue, 25.0, 18.0)); }
            }
            if g.art.cover.is_none() {
                fade_y(&clip, pic.with_min_y(pic.center().y), Color32::TRANSPARENT, Color32::from_black_alpha(205));
                let t = block(&p, &g.name, fit(&p, &g.name, "big", u * 2.5, cw - u * 2.6), Color32::WHITE, cw - u * 2.6, 3, 1.0);
                // Makes way for the Play button.
                let up = if self.mouse.at.is_some_and(|m| cell.contains(m) && area.contains(m)) && !self.mouse_in_menu { u * 6.6 } else { 0.0 };
                clip.galley(pos2(pic.left() + u * 1.3, pic.bottom() - u * 1.3 - t.size().y - up), t, Color32::WHITE);
            }
            let light = crate::art::rgb(hue, 78.0, 80.0);
            if g.pinned { clip.rect_filled(Rect::from_min_size(pic.min + vec2(u * 1.2, 0.0), vec2(u * 1.4, u * 2.8)), 0.0, light); }
            let over = self.mouse.at.is_some_and(|m| cell.contains(m) && area.contains(m)) && !self.mouse_in_menu;
            let on = self.sel.as_ref() == Some(&g.id);
            if on || over { clip.rect_stroke(pic.expand(u * 0.4), corner, egui::Stroke::new(u * if on { 0.45 } else { 0.25 }, if on { pal.lamp } else { pal.soft }), egui::StrokeKind::Outside); }
            let t = line(&p, &g.name, font("bold", u * 2.1), pal.ink, cw);
            clip.galley(pos2(at.x, pic.bottom() + u * 0.9), t, pal.ink);
            let sub = if self.running(&g.id).is_some() { "Playing now".into() } else if g.kind == Kind::Owned { format!("On {}", g.source) } else { words::last_played(g.last) };
            let t = line(&p, &sub, font("body", u * 1.75), pal.soft, cw);
            clip.galley(pos2(at.x, pic.bottom() + u * 3.6), t, pal.soft);
            if !over { continue; }
            let t = p.layout_no_wrap(self.verb(&g).into(), font("head", u * 2.2), pal.lamp_ink);
            let b = Rect::from_center_size(pos2(pic.center().x, pic.bottom() - u * 4.1), vec2(t.size().x + u * 6.4, u * 5.0));
            clip.rect_filled(b, 0.0, if self.mouse.at.is_some_and(|m| b.contains(m)) { Color32::WHITE } else { light });
            clip.galley(b.center() - t.size() / 2.0, t, pal.lamp_ink);
            if let Some(m) = self.mouse.press {
                let twice = self.time - self.last_press.0 < 0.4 && self.last_press.1.as_ref() == Some(&g.id);
                todo = Some((g.id.clone(), if b.contains(m) || twice { 2 } else { 1 }));
            } else if self.mouse.right.is_some() { todo = Some((g.id.clone(), 3)); }
        }
        if let Some((id, what)) = todo {
            if !self.menus.is_empty() { self.close(); } else {
                self.last_press = (self.time, (what == 1).then(|| id.clone()));
                self.focus = Focus::Home;
                self.select(id.clone(), if what == 2 { How::Quiet } else { How::Step });
                match what { 2 => self.want_play = true, 3 => self.open(Menu::Game(id)), _ => {} }
            }
        } else if self.mouse.press.is_some_and(|m| area.contains(m)) && !self.mouse_in_menu { self.close(); }
        if total > area.height() {
            let h = area.height() * area.height() / total;
            let y = area.top() + (area.height() - h) * self.scroll / (total - area.height());
            p.rect_filled(Rect::from_min_size(pos2(area.right() - u * 0.9, y), vec2(u * 0.5, h)), 0.0, pal.line);
        }
        busy
    }

    // ---------- the bar ----------

    fn draw_band(&mut self, p: &Painter, r: Rect, small: bool) {
        let (u, pal) = (self.u, self.colors);
        p.rect_filled(r, 0.0, pal.ground);
        if !self.wall() { p.rect_filled(r.with_max_y(r.top() + (u * 0.15).max(1.0)), 0.0, pal.line); }
        let clock = r.width() >= 1080.0 || self.tall && !small;
        let pad = u * if clock { 5.0 } else { 3.4 };
        let two_rows = small || self.tall;
        let mut right = r.right() - pad;
        let top_mid = if two_rows { r.top() + r.height() * 0.3 } else { r.center().y };
        if clock {
            let (t, d) = words::clock(self.look("clock"));
            let a = p.text(pos2(right, top_mid + u * 1.3), Align2::RIGHT_BOTTOM, t, font("clock", u * 5.0), pal.ink);
            let b = p.text(pos2(right, top_mid + u * 1.5), Align2::RIGHT_TOP, d, font("body", u * 1.9), pal.soft);
            right = a.left().min(b.left()) - u * 5.0;
        }

        // Buttons, laid out from the right so the name gets what's left
        let g = self.current().cloned();
        let label = |b: Pad, s: &Self| -> String { match b { Pad::Ok => g.as_ref().map_or("Play", |g| s.verb(g)), Pad::Tune => "Tune", Pad::Options => "Options", Pad::Settings => "Settings", _ => "Window" }.into() };
        let mut list = match g.as_ref().map(|g| g.kind) { Some(Kind::Store) => vec![Pad::Ok, Pad::Settings], Some(Kind::Owned) => vec![Pad::Ok, Pad::Options, Pad::Settings], _ => vec![Pad::Ok, Pad::Tune, Pad::Options, Pad::Settings] };
        if self.view.full { list.push(Pad::PageRight); }
        let live = self.band();
        let h = u * if small { 5.6 } else { 6.4 };
        let hint = |b: Pad, s: &Self| -> &'static str { if !s.using_pad { return ""; } match (b, s.sony) { (Pad::Ok, false) => "A", (Pad::Tune, false) => "X", (Pad::Options, false) => "Y", (Pad::Ok, _) => "Cross", (Pad::Tune, _) => "Square", (Pad::Options, _) => "Triangle", (Pad::Settings, _) => "Menu", _ => "" } };
        let made: Vec<_> = list.iter().map(|&b| {
            let main = b == Pad::Ok;
            let on = live.contains(&b);
            let ink = if main && on { pal.lamp_ink } else if on { pal.ink } else { pal.soft };
            let t = p.layout_no_wrap(label(b, self), if main { font("head", u * 2.7) } else { font("bold", u * 2.1) }, ink);
            let k = hint(b, self);
            let k = (!k.is_empty()).then(|| p.layout_no_wrap(k.into(), font("bold", u * 1.6), ink));
            let badge = (b == Pad::Tune).then_some(g.as_ref().map_or(0, |g| g.tune)).filter(|n| *n > 0).map(|n| p.layout_no_wrap(n.to_string(), font("bold", u * 1.7), pal.lamp_ink));
            let w = t.size().x + u * if main { 10.0 } else { 5.0 } + k.as_ref().map_or(0.0, |k| k.size().x + u * 2.2) + badge.as_ref().map_or(0.0, |_| u * 3.8);
            (b, on, t, k, badge, w, ink)
        }).collect();
        let total: f32 = made.iter().map(|m| m.5).sum::<f32>() + u * 1.2 * (made.len() - 1) as f32;
        let (mut x, y) = if two_rows { (r.left() + pad, r.bottom() - u * if small { 1.8 } else { 3.0 } - h) } else { (right - total, r.center().y - h / 2.0) };
        let name_room = if two_rows { right - r.left() - pad } else { x - r.left() - pad - u * 4.0 };
        let mut pressed = None;
        for (b, on, t, k, badge, w, ink) in made {
            let q = Rect::from_min_size(pos2(x, y), vec2(w, h));
            x += w + u * 1.2;
            let over = on && self.mouse.at.is_some_and(|m| q.contains(m));
            p.rect_filled(q, 0.0, if b == Pad::Ok && on { if over { pal.ink } else { pal.lamp } } else if over { pal.line } else { pal.up });
            if self.menus.is_empty() && matches!(self.focus, Focus::Band(i) if live.get(i) == Some(&b)) { p.rect_stroke(q.expand(u * 0.35), 0.0, egui::Stroke::new(u * 0.35, pal.ink), egui::StrokeKind::Outside); }
            let mut cx = q.left() + (w - t.size().x - k.as_ref().map_or(0.0, |k| k.size().x + u * 2.2) - badge.as_ref().map_or(0.0, |_| u * 3.8)) / 2.0;
            if let Some(k) = k {
                let c = Rect::from_min_size(pos2(cx, q.center().y - u * 1.4), vec2(k.size().x + u * 1.2, u * 2.8));
                p.rect_stroke(c, u * 1.4, egui::Stroke::new(u * 0.2, ink), egui::StrokeKind::Inside);
                cx = c.right() + u;
                p.galley(c.center() - k.size() / 2.0, k, ink);
            }
            let tw = t.size().x;
            p.galley(pos2(cx, q.center().y - t.size().y / 2.0), t, ink);
            if let Some(n) = badge { let c = pos2(cx + tw + u * 2.4, q.center().y); p.circle_filled(c, u * 1.4, pal.lamp); p.galley(c - n.size() / 2.0, n, pal.lamp_ink); }
            if over && self.mouse.press.is_some() { pressed = Some(b); }
        }

        let quoting = !self.query.is_empty() && self.wall(); // the covers have a real search box to show this in
        let (title, facts) = match &g {
            _ if quoting => (format!("\u{201C}{}\u{201D}", self.query), if let Some(g) = &g { format!("{}. Enter plays {}, Esc clears.", if self.shown.len() == 1 { "1 match".into() } else { format!("{} matches", self.shown.len()) }, g.name) } else { "Backspace to fix it, Esc to clear.".into() }),
            Some(g) => (g.name.clone(), words::facts(g, self.running(&g.id), self.starting.as_ref().is_some_and(|s| s.0 == g.id))),
            None => (if self.filter == Filter::Store { "Store" } else if self.view.ready { "Nothing to play" } else { "Looking for your games" }.into(), String::new()),
        };
        let t = line(p, &title, font("head", u * 3.9), pal.ink, name_room);
        p.galley(pos2(r.left() + pad, top_mid - t.size().y + u * 0.6), t, pal.ink);
        let t = line(p, &facts, font("body", u * 2.1), pal.soft, name_room);
        p.galley(pos2(r.left() + pad, top_mid + u * 1.1), t, pal.soft);
        if let Some(b) = pressed {
            let same = !self.menus.is_empty();
            self.focus = Focus::Home;
            if b == Pad::Ok || b == Pad::PageRight || !same { self.press_band(b); } else {
                let again = matches!((b, &self.menus[0].menu), (Pad::Settings, Menu::Settings) | (Pad::Tune, Menu::Tune(_)) | (Pad::Options, Menu::Game(_)));
                self.close();
                if !again { self.press_band(b); }
            }
        }
    }

    // ---------- menus ----------

    fn draw_menu(&mut self, ui: &mut egui::Ui, r: Rect, dt: f32) -> bool {
        let (title, rows) = loop {
            let Some(m) = self.menu().cloned() else { self.close(); return false };
            if let Some(x) = self.menu_rows(&m) { break x; }
            self.menus.pop();
        };
        let (u, pal) = (self.u, self.colors);
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, pal.ground);
        p.rect_filled(r.with_max_x(r.left() + (u * 0.15).max(1.0)), 0.0, pal.line);
        let left = r.left() + u * 3.0;
        let width = r.width() - u * 6.0;
        let t = block(&p, &title, font("head", u * 3.9), pal.ink, width - u * 4.0, 3, 1.1);
        let top = r.top() + u * 5.0 + t.size().y + u * 2.5;
        p.galley(pos2(left + u * 2.0, r.top() + u * 5.0), t, pal.ink);
        let area = Rect::from_min_max(pos2(left, top), pos2(left + width, r.bottom() - u * 2.0));
        let clip = p.with_clip_rect(area.expand2(vec2(u * 0.5, 0.0)));
        let count = rows.iter().filter(|r| r.stop()).count();
        let o = self.menus.last_mut().unwrap();
        o.at = o.at.min(count.saturating_sub(1));
        let (at, mut y, start) = (o.at, area.top() - o.scroll, area.top() - o.scroll);
        let pad = u * 1.8;
        let mut stop = 0;
        let (mut hover, mut press, mut seen) = (None, false, None);
        let typing = ui.ctx().memory(|m| m.has_focus(Id::new(TYPE)));
        for row in &rows {
            match row {
                Row::Text(s) => { let t = block(&p, s, font("body", u * 2.0), pal.soft, width - pad * 2.0, 20, 1.3); clip.galley(pos2(left + pad, y + u * 0.9), t.clone(), pal.soft); y += t.size().y + u * 1.6; }
                Row::Head(s) => { y += u * 2.0; let t = p.layout_no_wrap(s.to_string(), font("head", u * 2.3), pal.ink); clip.galley(pos2(left + pad, y), t.clone(), pal.ink); y += t.size().y; }
                Row::Pair(a, k) => {
                    let v = p.layout_no_wrap(k.clone(), font("bold", u * 2.0), pal.ink);
                    let t = line(&p, a, font("body", u * 2.0), pal.soft, width - pad * 2.0 - v.size().x - u * 2.0);
                    y += u * 1.0;
                    clip.galley(pos2(left + width - pad - v.size().x, y), v, pal.ink);
                    let h = t.size().y;
                    clip.galley(pos2(left + pad, y), t, pal.soft);
                    y += h + u * 0.8;
                }
                Row::Input { hint, .. } => {
                    let b = Rect::from_min_size(pos2(left, y), vec2(width, u * 5.8));
                    clip.rect_filled(b, 0.0, pal.up);
                    let out = ui.put(b.shrink2(vec2(pad, u * 1.2)), egui::TextEdit::singleline(&mut self.input).id(Id::new(TYPE)).frame(false).font(font("body", u * 2.1)).text_color(pal.ink).hint_text(egui::RichText::new(*hint).color(pal.soft)).char_limit(500));
                    if std::mem::take(&mut self.input_fresh) {
                        out.request_focus();
                        let mut s = egui::text_edit::TextEditState::load(ui.ctx(), Id::new(TYPE)).unwrap_or_default();
                        s.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(self.input.chars().count()))));
                        s.store(ui.ctx(), Id::new(TYPE));
                    }
                    if at == stop && !out.has_focus() { out.request_focus(); } else if at != stop && out.has_focus() { out.surrender_focus(); }
                    clip.rect_filled(b.with_min_y(b.bottom() - u * 0.3), 0.0, if at == stop { pal.lamp } else { pal.line });
                    if self.mouse.press.is_some_and(|m| b.contains(m)) { hover = Some(stop); }
                    if at == stop { seen = Some((b.top() - start, b.bottom() - start)); }
                    stop += 1;
                    y = b.bottom() + u;
                }
                Row::Button { label, note, value, main, check, turns, .. } => {
                    let on = at == stop;
                    let (ink, soft) = if on { (pal.lamp_ink, pal.lamp_ink) } else { (pal.ink, pal.soft) };
                    let dim = if *check == Some(false) { 0.6 } else { 1.0 };
                    let x = left + pad + if check.is_some() { u * 4.0 } else { 0.0 };
                    let turned = if *turns && on { format!("\u{2039}  {value}  \u{203A}") } else { value.clone() };
                    let v = p.layout_no_wrap(turned, font("body", u * 2.1), soft.gamma_multiply(dim));
                    let room = left + width - pad - x - if value.is_empty() { 0.0 } else { v.size().x + u * 2.0 };
                    let l = block(&p, label, font(if *main { "bold" } else { "body" }, u * 2.1), ink.gamma_multiply(dim), room, 3, 1.25);
                    let nt = (!note.is_empty()).then(|| block(&p, note, font("body", u * 1.75), soft.gamma_multiply(dim), if check.is_some() || value.is_empty() { left + width - pad - x } else { room }, 6, 1.3));
                    let h = l.size().y + nt.as_ref().map_or(0.0, |n| n.size().y + u * 0.2) + u * 2.6;
                    let b = Rect::from_min_size(pos2(left, y), vec2(width, h));
                    if on || *main { clip.rect_filled(b, 0.0, if on { pal.lamp } else { pal.up }); }
                    if let Some(c) = check {
                        let q = Rect::from_min_size(pos2(left + pad, y + u * 1.4), vec2(u * 2.2, u * 2.2));
                        clip.rect_stroke(q, 0.0, egui::Stroke::new(u * 0.25, ink), egui::StrokeKind::Inside);
                        if *c { clip.rect_filled(q.shrink(u * 0.55), 0.0, ink); }
                    }
                    let lx = if *main { b.center().x - l.size().x / 2.0 } else { x };
                    let ly = y + u * 1.3;
                    let lh = l.size().y;
                    clip.galley(pos2(lx, ly), l, ink);
                    if let Some(n) = nt { clip.galley(pos2(x, ly + lh + u * 0.2), n, soft); }
                    let vy = if check.is_some() { ly } else { b.center().y - v.size().y / 2.0 };
                    if !value.is_empty() { clip.galley(pos2(left + width - pad - v.size().x, vy), v, soft); }
                    if self.mouse.at.is_some_and(|m| b.contains(m) && area.contains(m)) {
                        if self.mouse.moved && !typing || self.mouse.press.is_some() { hover = Some(stop); }
                        if self.mouse.press.is_some() { press = true; }
                    }
                    if on { seen = Some((b.top() - start, b.bottom() - start)); }
                    stop += 1;
                    y += h;
                }
            }
        }
        let total = y - start;
        let moved = hover.is_some();
        let o = self.menus.last_mut().unwrap();
        let old = o.at;
        if let Some(h) = hover { o.at = h; }
        // Keys keep the picked row in view; the mouse scrolls for itself.
        if let (Some((a, b)), false) = (seen, moved) { if self.seen_at != (self.menus.len(), old) { let o = self.menus.last_mut().unwrap(); o.want = o.want.min(a - u * 6.0).max(b + u * 6.0 - area.height()); } }
        self.seen_at = (self.menus.len(), old);
        let o = self.menus.last_mut().unwrap();
        o.want = o.want.clamp(0.0, (total - area.height()).max(0.0));
        let d = o.want - o.scroll;
        let busy = d.abs() > 0.5;
        o.scroll = if busy { o.scroll + d * (1.0 - (-dt * 22.0).exp()) } else { o.want };
        if total > area.height() && o.scroll + 1.0 < total - area.height() { fade_y(&p, Rect::from_min_max(pos2(area.left(), area.bottom() - u * 4.0), area.max), pal.ground.gamma_multiply(0.0), pal.ground); }
        if press { self.menu_ok(1, false); }
        busy || o_changed(old, hover)
    }

    fn draw_say(&mut self, p: &Painter, r: Rect) {
        let Some((s, until)) = &self.say else { return };
        if *until <= self.time { self.say = None; return; }
        let (u, pal) = (self.u, self.colors);
        let t = block(p, s, font("bold", u * 2.1), pal.lamp_ink, r.width() * 0.55, 5, 1.3);
        let b = Rect::from_min_size(pos2(r.left() + u * 5.0, r.bottom() - u * 6.2 - t.size().y), t.size() + vec2(u * 4.8, u * 3.2));
        p.rect_filled(b, 0.0, pal.ink);
        p.galley(b.min + vec2(u * 2.4, u * 1.6), t, pal.lamp_ink);
    }

    // ---------- the window itself ----------

    fn window_chores(&mut self, ctx: &Context) {
        let focused = ctx.input(|i| i.focused);
        if focused != self.focused || self.frame == 1 {
            self.focused = focused;
            self.pad_on.store(focused, Ordering::Relaxed);
            if let Some(t) = &self.pad_thread { t.unpark(); }
            if focused { self.tell(Cmd::Focused); }
        }
        if !self.view.ready && self.view.monitors.is_empty() || self.window.minimized() { return; }
        let full = self.view.full;
        if self.is_full != Some(full) {
            if self.is_full.is_some() || full { ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!full)); if full { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false)); } }
            self.is_full = Some(full);
            self.settle = 12;
            self.tint = None;
        }
        // Style changes land a frame or two late, and crossing between monitors with different scaling can take two goes.
        if full {
            if let Some(m) = self.view.monitors.iter().find(|m| m.id == self.view.monitor) {
                // One row taller than the screen: an exact fit makes some drivers take over the whole display.
                let want = [m.x, m.y, m.w, m.h + 1];
                if self.window.rect() != want { self.window.place(want); }
            }
            if self.settle > 0 { self.settle -= 1; ctx.request_repaint_after(Duration::from_millis(30)); }
        } else if self.settle > 0 {
            self.settle -= 1;
            let want = window_spot(self.view.window.as_deref(), &self.view.monitors);
            if self.window.rect() != want && !self.window.maximized() { self.window.place(want); }
            if self.settle == 0 && self.view.maximized { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true)); }
            ctx.request_repaint_after(Duration::from_millis(30));
        } else {
            let r = self.window.rect();
            if r != self.spot.0 { self.spot = (r, self.time + 0.6); }
            if self.spot.1 > 0.0 { if self.time >= self.spot.1 { self.spot.1 = 0.0; self.tell(Cmd::Spot(r, self.window.maximized())); } else { ctx.request_repaint_after(Duration::from_millis(300)); } }
        }
    }
    fn goodbye(&mut self) {
        if self.is_full == Some(false) && !self.window.minimized() { self.tell(Cmd::Spot(self.window.rect(), self.window.maximized())); }
        self.tell(Cmd::Quit);
        if let Some(e) = self.engine.take() { let _ = e.join(); } // lets it put the power plan back and save
    }
}
fn o_changed(old: usize, new: Option<usize>) -> bool { new.is_some_and(|n| n != old) }

/// Where the window was last time, as long as that's still somewhere you can see it.
pub fn window_spot(saved: Option<&[i32]>, monitors: &[sys::Monitor]) -> [i32; 4] {
    if let Some(&[x, y, w, h]) = saved {
        let (w, h) = (w.max(560), h.max(420));
        // The top strip is the part you'd drag it by.
        let seen = |m: &sys::Monitor| { let [a, b, c, d] = m.work; (x + w).min(a + c) - x.max(a) > 120 && (y + 40).min(b + d) - y.max(b) > 20 };
        if monitors.iter().any(seen) { return [x, y, w, h]; }
    }
    let [a, b, c, d] = monitors.iter().find(|m| m.primary).or(monitors.first()).map_or([0, 0, 1920, 1040], |m| m.work);
    let (w, h) = ((c * 62 / 100).max(1000).min(c - 80), (d * 70 / 100).max(640).min(d - 80));
    [a + (c - w) / 2, b + (d - h) / 2, w, h]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How { Slide, Step, Quiet }

impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &Context, i: &mut egui::RawInput) { self.take_tabs(i); }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) { self.frame(ctx); }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.goodbye(); }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { self.colors.ground.to_normalized_gamma_f32() }
}
