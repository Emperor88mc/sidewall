//! The part that knows things and does things. It runs on its own thread, so the window never waits for it,
//! and sleeps between jobs, waking every few seconds only to see whether a game is running.
use crate::{art::{Art, Finder}, log, now, shop::{self, Shop, Stage}, scan::{self, Game, Way}, stop::{self, Proc, Target}, store::{Custom, Store}, sys::{self, Hive, Monitor, Window}, tuner::{self, Advice, Goal, Hardware, Report, Tuner}};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{mpsc::{channel, Receiver, RecvTimeoutError, Sender}, Arc, Mutex}, time::{Duration, Instant}};

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Launch { id: String, way: Option<String> }, Stop(String, bool), Stopped(String, Option<bool>), Rescan, FreshArt, OwnedArt, Pin(String, bool), Hide(String, bool), Shelf(String, bool), PickPicture(String), Picture(String, PathBuf), ClearPicture(String),
    AddGame, Add(PathBuf), Remove(String), Sounds(bool), Startup(bool), StartAs(String), Monitor(String), Full(bool), Spot([i32; 4], bool), Quit, Power(&'static str),
    Way(String, String), PickWay(String, bool), WayFile(String, bool, PathBuf), Ask(String, bool), Args(String, String), Rename(String, String), PickWith(String), With(String, PathBuf), Without(String, String),
    Look(String, String), LookReset, Tune(String), SetGoal(String, Goal), Apply(String, Vec<String>), Undo(String), FullPower(String, bool),
    Shop(String), ShopGot(Box<crate::shop::Shop>), Visit(String), Folder(String), Page(&'static str), Detail(String), DetailGot(String, Box<crate::shop::Detail>),
    Pc, PcFix(String), PcUndo, HzKeep, Style, Focused,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind { #[default] Here, Owned, Store }
/// One game as the window sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: String, pub name: String, pub source: String, pub last: i64, pub seconds: i64, pub pinned: bool, pub hidden: bool, pub update: bool, pub custom: bool,
    pub own_picture: bool, pub art: Art, pub tune: usize, pub ways: Vec<(String, String, String)>, pub way: Option<String>, pub ask: bool, pub takes_args: bool, pub args: String, pub renamed: bool, pub with: Vec<String>,
    /// `way` was picked by Sidewall as the best launcher there is, not by the user.
    pub auto: bool,
    /// Minecraft, with more than one thing to start. Play always asks which.
    pub hub: bool,
    /// A version of Minecraft. `hidden` means it's only found inside Minecraft, not on the shelf.
    pub inside: bool,
    /// Has a folder of its own to open.
    pub folder: bool,
    pub kind: Kind, pub price: String, pub was: String, pub off: i64, pub note: String,
}
#[derive(Clone, Debug)]
pub struct Tune { pub report: Report, pub blocked: Option<String>, pub undo: usize, pub power: bool }
#[derive(Clone, Debug, Default)]
pub struct Pc { pub items: Vec<Advice>, pub undo: usize, pub hw: Hardware }

/// Everything the window draws from. Replaced whole, never edited.
#[derive(Clone, Default)]
pub struct View {
    pub ready: bool, pub games: Arc<Vec<Item>>,
    /// Every game that's up and since when, under each name it can be found by. The first is the one to show.
    pub running: Vec<(String, i64)>, pub tunes: HashMap<String, Arc<Tune>>, pub pc: Option<Arc<Pc>>,
    pub look: HashMap<String, String>, pub style: HashMap<String, String>, pub sounds: bool, pub startup: bool, pub start_as: String, pub full: bool, pub monitors: Vec<Monitor>, pub monitor: String, pub window: Option<Vec<i32>>, pub maximized: bool, pub shop: Arc<crate::shop::Shop>,
    /// Store pages looked at so far: words and screenshots, by store id.
    pub details: Arc<HashMap<String, Arc<crate::shop::Detail>>>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News { Say(String), Failed(String, String), Choose(String), Play(String), HzAsk, HzDone, Welcome, Running, Settings, Summon }

pub type Shared = Arc<Mutex<Arc<View>>>;

pub struct Engine {
    pub store: Store, tuner: Tuner, games: Vec<Game>, arts: HashMap<String, Art>, advice: HashMap<String, usize>, view: View, shared: Shared, news: Sender<News>, wake: Arc<dyn Fn() + Send + Sync>, me: Sender<Cmd>, window: Window,
    running: Vec<Up>, launched: Option<(String, Instant)>, ticked: Instant, saved: Instant, scanned: Instant,
    trial: Option<(String, u32, Instant)>, hidden_for_game: Option<Instant>, hide_at: Option<Instant>, hidden_for_monitor: bool, style_seen: Option<std::time::SystemTime>, fetching: Arc<std::sync::atomic::AtomicBool>, shopped: Instant, see_owned: bool, shop_turn: Arc<std::sync::atomic::AtomicU64>,
    detailing: HashSet<String>,
    /// Called off while it was starting, so it's closed again if it turns up before this.
    unwanted: Option<(Target, Instant)>,
    /// A version was started and hasn't come up yet. True once Prism itself has been seen.
    prism_wait: Option<bool>,
}

const FULL_POWER: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const TICK: Duration = Duration::from_secs(4);
/// How long a game gets to save and close before it's made to. Big modpacks take their time.
const GRACE: Duration = Duration::from_secs(20);
/// A game that's running. `carry` is the part of a second not yet counted as played.
#[derive(Clone, Debug)]
struct Up { id: String, since: i64, via_steam: bool, carry: f64 }
/// These open a launcher and leave the rest to you, so there's no game on its way yet.
fn only_opens(g: &Game, way: &str) -> bool { g.hub || way == "riot-client" || way.ends_with("-open") || way.starts_with("app-") }
/// Whether Prism went away with no game to show for it. Once the game has been up, Prism can come and go as it likes.
fn prism_closed(wait: &mut Option<bool>, game_up: bool, prism_up: bool, since: Duration) -> bool {
    let Some(seen) = *wait else { return false };
    if game_up { *wait = None; return false; }
    if prism_up { *wait = Some(true); return false; }
    // It can be opened and closed between two looks, so not having seen it after a while counts too.
    let closed = seen || since > Duration::from_secs(10);
    if closed { *wait = None; }
    closed
}
fn one_line(s: &str) -> String { s.chars().filter(|c| !c.is_control()).take(500).collect::<String>().trim().into() }
fn stem(p: &str) -> String { let f = p.rsplit(['\\', '/']).next().unwrap_or(p); f.rsplit_once('.').map(|x| x.0).unwrap_or(f).into() }
/// The program names a file you picked will run as.
fn runs_as(p: &str) -> Vec<String> {
    if is_exe(p) { return vec![stem(p)]; }
    if !p.to_lowercase().ends_with(".lnk") { return vec![]; }
    std::fs::read(p).ok().and_then(|b| scan::shortcut_target(&b)).filter(|t| is_exe(t)).map(|t| stem(&t)).into_iter().collect()
}
fn is_exe(p: &str) -> bool { p.to_lowercase().ends_with(".exe") }

/// The user's pick if it's still there, otherwise the first way, which the scanner has put best first.
/// The second half says whether Sidewall chose.
pub fn pick_way<'a>(ways: &'a [Way], saved: Option<&str>) -> (Option<&'a Way>, bool) {
    match saved.and_then(|s| ways.iter().find(|w| w.id == s)) { Some(w) => (Some(w), false), None => (ways.first(), true) }
}

pub fn target_monitor<'a>(all: &'a [Monitor], want: &str) -> Option<&'a Monitor> { all.iter().find(|m| m.id == want || want == "main" && m.primary).or_else(|| all.iter().min_by_key(|m| (m.x, -(m.w as i64 * m.h as i64)))) }

impl Engine {
    pub fn new(store: Store, news: Sender<News>, wake: Arc<dyn Fn() + Send + Sync>, window: Window) -> (Engine, Sender<Cmd>, Receiver<Cmd>, Shared) {
        let (me, rx) = channel();
        let shared: Shared = Default::default();
        let old = Instant::now();
        let e = Engine {
            store, tuner: Tuner { hw: Hardware::default(), steam: None }, games: vec![], arts: HashMap::new(), advice: HashMap::new(), view: View::default(), shared: shared.clone(), news, wake, me: me.clone(), window,
            running: vec![], launched: None, ticked: old, saved: old, scanned: old, trial: None, hidden_for_game: None, hide_at: None, hidden_for_monitor: false, style_seen: None, fetching: Default::default(), shopped: Instant::now(), see_owned: false, shop_turn: Default::default(),
            detailing: HashSet::new(), unwanted: None, prism_wait: None,
        };
        e.publish_quiet();
        (e, me, rx, shared)
    }

    pub fn run(mut self, rx: Receiver<Cmd>) {
        self.start();
        loop {
            let wait = [self.trial.as_ref().map(|t| t.2), self.hide_at].into_iter().flatten().map(|t| t.saturating_duration_since(Instant::now())).fold(TICK.saturating_sub(self.ticked.elapsed()), Duration::min);
            match rx.recv_timeout(wait) {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => return self.stop(),
                Ok(c) => self.handle(c),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.timers();
        }
    }

    pub fn start(&mut self) {
        // The bookshelf replaces the wall as the full screen view, and then the covers in a window, once each. Anyone can switch back.
        if self.store.state.moved_in < 5 {
            let s = &mut self.store.state;
            if s.moved_in < 4 { s.look.remove("fullView"); }
            s.look.remove("windowView");
            s.moved_in = 5;
            self.store.save();
        }
        if self.store.state.tuck_minecraft_in() { self.store.save(); }
        if !self.store.state.set_up { self.store.state.set_up = true; self.store.save(); self.tell(News::Welcome); } else { sys::refresh_startup(); }
        self.restore_power(); // in case a crash left the PC at full power
        self.settings();
        self.rescan();
        self.pc();
    }
    fn stop(mut self) {
        self.drop_hz();
        self.restore_power(); // if this fails it is kept, and tried again next start
        self.store.save();
    }

    // ---------- telling the window ----------

    fn tell(&self, n: News) { let _ = self.news.send(n); (self.wake)(); }
    fn say(&self, s: impl Into<String>) { self.tell(News::Say(s.into())); }
    fn publish_quiet(&self) { *self.shared.lock().unwrap() = Arc::new(self.view.clone()); }
    fn publish(&self) { self.publish_quiet(); (self.wake)(); }

    fn settings(&mut self) {
        let s = &self.store.state;
        self.view.monitors = sys::monitors();
        self.view.monitor = target_monitor(&self.view.monitors, &s.monitor).map(|m| m.id.clone()).unwrap_or_default();
        (self.view.look, self.view.sounds, self.view.start_as, self.view.full, self.view.window, self.view.maximized) = (s.look.clone(), s.sounds, s.start_as.clone(), s.full, s.window.clone(), s.maximized);
        self.view.startup = sys::startup();
        self.publish_quiet();
        self.tell(News::Settings);
        self.publish();
    }

    fn ways(&self, g: &Game) -> Vec<Way> {
        let mut w = g.ways.clone();
        if let Some(f) = self.store.state.setup(&g.id).file.filter(|f| !f.is_empty()) {
            w.push(Way { id: "file".into(), label: format!("Start {}", f.rsplit(['\\', '/']).next().unwrap_or(&f)), note: "The program you picked.".into(), target: f, takes_args: true, ..Default::default() });
        }
        w
    }
    /// What Play uses: the user's own pick always wins; otherwise the best launcher the game is in.
    /// The automatic pick is never written down, so installing the game somewhere better later changes it.
    fn chosen_way(&self, g: &Game) -> (Option<Way>, bool) { let ways = self.ways(g); let (w, auto) = pick_way(&ways, self.store.state.setup(&g.id).way.as_deref()); (w.cloned(), auto) }
    fn hidden(&self, g: &Game) -> bool { let s = &self.store.state; s.hidden.contains(&g.id) || g.quiet && !s.shown.contains(&g.id) }
    /// Where a game shows: a version of Minecraft that isn't on the shelf shows as Minecraft.
    fn on_shelf(&self, id: &str) -> String {
        let tucked = self.games.iter().any(|g| g.id == id && g.inside && self.hidden(g));
        self.games.iter().find(|g| tucked && g.hub).map_or(id, |h| &h.id).to_string()
    }
    fn name(&self, g: &Game) -> String { let n = self.store.state.setup(&g.id).name; if n.is_empty() { g.name.clone() } else { n } }

    fn list(&mut self) {
        let s = &self.store.state;
        let order = s.look.get("order").map(String::as_str).unwrap_or("recent").to_string();
        let versions = self.games.iter().filter(|g| g.inside).count();
        let mut v: Vec<Item> = self.games.iter().map(|g| {
            let hub = g.hub && g.ways.len() + versions > 1;
            let (set, (way, auto)) = (s.setup(&g.id), self.chosen_way(g));
            let p = s.played.get(&g.id).cloned().unwrap_or_default();
            Item {
                id: g.id.clone(), name: self.name(g), source: g.source.clone(), last: g.last.max(p.last), seconds: g.seconds + if g.own_time { p.seconds } else { 0 },
                pinned: s.pinned.contains(&g.id), hidden: self.hidden(g), update: g.update, custom: g.id.starts_with("own:"), own_picture: s.pictures.contains_key(&g.id),
                art: self.arts.get(&g.id).cloned().unwrap_or_default(), tune: self.advice.get(&g.id).copied().unwrap_or(0),
                ways: self.ways(g).into_iter().map(|w| (w.id, w.label, w.note)).collect(), takes_args: way.as_ref().is_some_and(|w| w.takes_args), way: way.map(|w| w.id), auto, hub, inside: g.inside, folder: has_folder(g), ask: hub || set.ask_every_time, args: set.args, kind: if g.owned { Kind::Owned } else { Kind::Here }, renamed: !set.name.is_empty(), with: set.with, ..Default::default()
            }
        }).collect();
        // Minecraft has been played whenever any version of it has.
        let (last, all) = v.iter().filter(|i| i.inside).fold((0, 0), |s, i| (s.0.max(i.last), s.1 + i.seconds));
        for i in v.iter_mut().filter(|i| i.hub) { i.last = i.last.max(last); i.seconds += all; }
        let pin = |i: &Item| s.pinned.iter().position(|p| *p == i.id).unwrap_or(usize::MAX);
        v.sort_by(|a, b| pin(a).cmp(&pin(b)).then(match order.as_str() { "most" => b.seconds.cmp(&a.seconds), "name" => std::cmp::Ordering::Equal, _ => b.last.cmp(&a.last) }).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        self.view.games = Arc::new(v);
        self.view.ready = true;
        self.publish();
    }

    // ---------- library ----------

    fn finder(&self) -> Finder { Finder { cache: self.tuner.steam.as_ref().map(|r| r.join("appcache").join("librarycache")), dir: crate::data_dir().join("art") } }
    fn game(&self, id: &str) -> Option<Game> { self.games.iter().find(|g| g.id == id).cloned() }
    fn goal(&self, g: &Game) -> Goal { self.store.state.setup(&g.id).goal.map(|s| Goal::from(&s)).unwrap_or(tuner::default_goal(&g.name)) }

    pub fn rescan(&mut self) {
        self.scanned = Instant::now();
        let r = scan::scan();
        for p in &r.problems { log("scan", p); }
        self.games = r.games;
        for c in &self.store.state.custom {
            let dir = Path::new(&c.path).parent().map(Path::to_path_buf).unwrap_or_default();
            self.games.push(Game { id: c.id.clone(), name: if c.name.is_empty() { stem(&c.path) } else { c.name.clone() }, source: "Added by you".into(), dir, own_time: true, processes: runs_as(&c.path),
                ways: vec![Way { id: "own".into(), label: format!("Start {}", c.path.rsplit(['\\', '/']).next().unwrap_or("")), target: c.path.clone(), takes_args: true, ..Default::default() }], ..Default::default() });
        }
        // If the user picked their own program for a game, that's one more name to recognise it by.
        for g in &mut self.games { if let Some(f) = self.store.state.setups.get(&g.id).and_then(|s| s.file.clone()) { g.processes.extend(runs_as(&f)); } }
        if self.tuner.hw.gpu.is_empty() { self.tuner.hw = Hardware { gpu: sys::gpu(), ram_gb: sys::ram_gb(), hz: sys::monitors().iter().find(|m| m.primary).map(|m| m.hz).unwrap_or(0) }; }
        self.tuner.steam = scan::steam_root();
        let want = self.find_art();
        self.advice = self.games.iter().filter(|g| !g.owned).filter_map(|g| match self.tuner.report(g, self.goal(g)) { Ok(r) => Some((g.id.clone(), r.open())), Err(e) => { log(&format!("tune {}", g.name), e); None } }).collect();
        // What's already up is known before the shelf is first shown.
        if !self.view.ready { self.running = self.find_running(&sys::processes()); self.show_running(); self.power(); self.ticked = Instant::now(); }
        self.list();
        self.shop_marks();
        self.fetch_art(want);
    }
    fn fetch_art(&self, want: Vec<(String, String)>) {
        if want.is_empty() || self.fetching.swap(true, std::sync::atomic::Ordering::Relaxed) { return; }
        let (me, finder, busy) = (self.me.clone(), self.finder(), self.fetching.clone());
        std::thread::spawn(move || {
            let some = finder.fetch(want, || { let _ = me.send(Cmd::FreshArt); });
            busy.store(false, std::sync::atomic::Ordering::Relaxed);
            if some { let _ = me.send(Cmd::FreshArt); } // what arrived may point at more
        });
    }
    fn find_art(&mut self) -> Vec<(String, String)> {
        let finder = self.finder();
        let mut want = vec![];
        self.arts = self.games.iter().map(|g| { let (a, w) = finder.art(g, self.store.state.pictures.get(&g.id)); if !g.owned || self.see_owned { want.extend(w); } (g.id.clone(), a) }).collect();
        want
    }

    // ---------- the store ----------

    /// Looks things up without holding anything up. An empty search is the front page.
    fn shop(&mut self, term: String) {
        let s = &self.view.shop;
        // Prices don't move by the minute.
        if s.term == term && (s.stage == Stage::Loading && self.shopped.elapsed() < Duration::from_secs(30) || s.stage == Stage::Ready && self.shopped.elapsed() < Duration::from_secs(1800)) { return; }
        self.shopped = Instant::now();
        let keep = if term.is_empty() && s.term.is_empty() { (**s).clone() } else { Shop::default() };
        self.view.shop = Arc::new(Shop { term: term.clone(), stage: Stage::Loading, ..keep });
        self.publish();
        let (me, mine) = (self.me.clone(), self.my_names());
        let latest = self.shop_turn.clone();
        let turn = latest.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        sys::more_downloads();
        std::thread::spawn(move || shop::fetch(&term, &mine, |s| latest.load(std::sync::atomic::Ordering::Relaxed) == turn && me.send(Cmd::ShopGot(Box::new(s))).is_ok()));
    }
    fn shop_got(&mut self, s: Shop) {
        if s.term != self.view.shop.term { return; }
        self.view.shop = Arc::new(s);
        self.shop_marks();
        self.publish();
    }
    fn my_names(&self) -> HashSet<String> { self.games.iter().map(|g| shop::plain_name(&g.name)).collect() }
    /// Notes which store games are already yours.
    fn shop_marks(&mut self) {
        if self.view.shop.items.is_empty() { return; }
        let mine = self.my_names();
        let mut s = (*self.view.shop).clone();
        for i in &mut s.items { i.pinned = mine.contains(&shop::plain_name(&i.name)); }
        self.view.shop = Arc::new(s);
    }
    /// A store game's page: what it's about and its screenshots. Fetched once someone stops on it, then kept.
    fn detail(&mut self, id: String) {
        if self.view.details.get(&id).is_some_and(|d| !d.failed) || !self.view.shop.items.iter().any(|i| i.id == id) || !self.detailing.insert(id.clone()) { return; }
        let blurb = self.view.shop.blurbs.get(&id).cloned();
        let art = self.view.shop.items.iter().find(|i| i.id == id).and_then(|i| i.art.hero.clone());
        let me = self.me.clone();
        std::thread::spawn(move || shop::detail(&id, blurb, art, &sys::country(), |d| { let _ = me.send(Cmd::DetailGot(id.clone(), Box::new(d))); }));
    }
    fn detail_got(&mut self, id: String, d: shop::Detail) {
        if d.done { self.detailing.remove(&id); }
        let mut m = (*self.view.details).clone();
        // They're small, and the pictures stay on disk anyway, but a long evening of browsing shouldn't pile up.
        if m.len() > 80 && !m.contains_key(&id) { m.clear(); }
        m.insert(id, Arc::new(d));
        self.view.details = Arc::new(m);
        self.publish();
    }
    /// Shows a game's files in File Explorer.
    fn folder(&self, id: &str) {
        let Some(g) = self.games.iter().find(|g| g.id == id && has_folder(g)) else { return };
        // The slash on the end keeps Windows from starting a program of the same name instead.
        let dir = format!("{}{}", g.dir.display(), std::path::MAIN_SEPARATOR);
        if !g.dir.is_dir() { self.say("That folder isn't there any more. Look for new games in Settings."); } else if let Err((_, e)) = sys::open(&dir, "", None) { self.say(e); }
    }
    /// Opens a page in the store's own program, or in the browser if that isn't installed.
    fn visit(&self, id: &str) {
        let Some((app, web)) = shop::page(id) else { return };
        if sys::open(&app, "", None).is_err() { if let Err((_, e)) = sys::open(&web, "", None) { self.say(e); } }
    }

    // ---------- what's running ----------

    /// Every game that's up, whoever started it.
    fn find_running(&self, names: &HashSet<String>) -> Vec<Up> {
        let mut found: Vec<Up> = vec![];
        let add = |l: &mut Vec<Up>, id: &str, since: i64, via_steam: bool| if !l.iter().any(|u| u.id == id) { l.push(Up { id: id.into(), since, via_steam, carry: 0.0 }); };
        // Steam's note outlives a crash or a power cut, so it only counts while Steam is up.
        if names.contains("steam") {
            let app = sys::reg_str(Hive::User, r"Software\Valve\Steam", "RunningAppID").filter(|a| !a.is_empty() && a != "0");
            if let Some(app) = app {
                let hit = self.games.iter().find(|g| !g.quiet && g.app_ids.contains(&app))
                    // Steam names one app at a time, and that can be an overlay such as Crosshair X. Ask about the rest.
                    .or_else(|| self.games.iter().find(|g| !g.quiet && g.app_ids.iter().any(|a| sys::reg_str(Hive::User, &format!(r"Software\Valve\Steam\Apps\{a}"), "Running").as_deref() == Some("1"))));
                if let Some(g) = hit { add(&mut found, &g.id, now(), true); }
            }
        }
        // Every kind of Minecraft runs as "javaw", so those are told apart by what each was started with.
        let javas = if names.contains("javaw") { sys::javas() } else { vec![] };
        let mut craft = stop::minecraft(&self.games, &javas);
        // One that can't be told, or that came from a shortcut of yours, is taken for the one started here if it came up since.
        // Half an hour, because a first launch can spend a long time downloading.
        if let Some((id, at)) = self.launched.as_ref().filter(|l| self.is_up(&l.0) || l.1.elapsed() < Duration::from_secs(1800)) {
            let since = now() - at.elapsed().as_secs() as i64 - 5;
            let inside = |id: &str| self.games.iter().any(|g| g.id == id && g.inside);
            let sure = craft.iter().any(|u| u.0 == *id || inside(&u.0) && u.1 >= since);
            if !sure && self.games.iter().any(|g| g.id == *id && g.processes.iter().any(|p| p == "javaw")) {
                if let Some(p) = javas.iter().find(|p| p.born == 0 || p.born >= since) {
                    craft.retain(|u| inside(&u.0) || u.1 != p.born);
                    craft.push((id.clone(), if p.born == 0 { now() } else { p.born }));
                }
            }
        }
        for (id, born) in &craft { add(&mut found, id, *born, false); }
        // The rest go by the names of their programs. A name two games share counts for one of them: the one started here, or the last played.
        let started = self.launched.as_ref().map(|l| l.0.as_str());
        let last = |g: &Game| g.last.max(self.store.state.played.get(&g.id).map_or(0, |p| p.last));
        let mut rest: Vec<&Game> = self.games.iter().filter(|g| !g.owned && (!g.quiet || !self.hidden(g) || started == Some(g.id.as_str()))).collect();
        let known: HashSet<String> = found.iter().map(|u| u.id.clone()).collect();
        rest.sort_by_key(|g| (!known.contains(&g.id), started != Some(g.id.as_str()), !self.is_up(&g.id), -last(g)));
        let mut taken: HashSet<&str> = HashSet::new();
        for g in rest {
            let hits: Vec<&str> = g.processes.iter().map(String::as_str).filter(|p| *p != "javaw" && !taken.contains(p) && tuner::is_running(p, names)).collect();
            if !hits.is_empty() { add(&mut found, &g.id, now(), false); taken.extend(hits); }
        }
        // What was up already keeps the time it was first seen.
        for u in &mut found { if let Some(w) = self.running.iter().find(|w| w.id == u.id) { (u.since, u.carry) = (w.since, w.carry); } }
        found.sort_by_key(|u| (started != Some(u.id.as_str()), -u.since));
        found
    }
    fn is_up(&self, id: &str) -> bool { self.running.iter().any(|u| u.id == id) }
    /// For the window: where each running game is on the shelf, then Minecraft for any version of it, then a tucked away version's own name.
    fn show_running(&mut self) {
        let hub = self.games.iter().find(|g| g.hub).map(|g| g.id.clone());
        let mut v: Vec<(String, i64)> = self.running.iter().map(|u| (self.on_shelf(&u.id), u.since)).collect();
        v.extend(self.running.iter().filter(|u| self.games.iter().any(|g| g.id == u.id && g.inside)).filter_map(|u| Some((hub.clone()?, u.since))));
        v.extend(self.running.iter().map(|u| (u.id.clone(), u.since)));
        let mut seen = HashSet::new();
        v.retain(|x| seen.insert(x.0.clone()));
        self.view.running = v;
    }

    pub fn tick(&mut self) {
        // Capped, so a night asleep doesn't count as eight hours played.
        let step = self.ticked.elapsed().as_secs_f64().min(20.0);
        self.ticked = Instant::now();
        if let Some((t, until)) = self.unwanted.take() { if until > Instant::now() {
            let l = t.find(&sys::programs());
            if !l.is_empty() { std::thread::spawn(move || sys::close(&l, false, GRACE)); }
            self.unwanted = Some((t, until));
        } }
        let names = sys::processes();
        let now_running = self.find_running(&names);
        let was = std::mem::replace(&mut self.running, now_running);
        if let Some((id, at)) = self.launched.clone() {
            if prism_closed(&mut self.prism_wait, self.running.iter().any(|u| u.id == id || self.games.iter().any(|g| g.id == u.id && g.inside)), names.contains("prismlauncher"), at.elapsed()) {
                self.launched = None;
                self.come_back();
                self.tell(News::Failed(self.on_shelf(&id), "Prism was closed before the game started.".into()));
            }
        }
        for u in &mut self.running {
            let p = self.store.state.played.entry(u.id.clone()).or_default();
            p.last = now();
            // Steam keeps its own count.
            if !u.via_steam && was.iter().any(|w| w.id == u.id) { u.carry += step; p.seconds += u.carry as i64; u.carry = u.carry.fract(); }
        }
        if !self.running.is_empty() && self.saved.elapsed() > Duration::from_secs(180) { self.save(); }
        let changed = !was.iter().map(|u| &u.id).eq(self.running.iter().map(|u| &u.id));
        // A game we stepped aside for that never showed up shouldn't leave Sidewall hidden.
        let away = self.launched.as_ref().map_or(!self.running.is_empty(), |l| self.is_up(&l.0) || self.running.iter().any(|u| u.id == self.on_shelf(&l.0)));
        if !away && self.hidden_for_game.is_some_and(|t| changed || t.elapsed() > Duration::from_secs(90)) { self.hidden_for_game = None; self.window.reappear(); }
        if self.view.shop.stage == Stage::Loading && self.shopped.elapsed() > Duration::from_secs(40) {
            // The connection has stalled. Whatever it was doing no longer counts.
            self.shop_turn.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let s = (*self.view.shop).clone();
            self.view.shop = Arc::new(Shop { stage: if s.items.is_empty() { Stage::Offline } else { Stage::Ready }, ..s });
            self.publish();
        }
        self.watch_monitors();
        self.watch_style(false);
        if !changed { return; }
        self.show_running();
        self.save();
        self.power();
        self.publish_quiet(); // the window reads this as soon as it hears the news
        self.tell(News::Running);
        if was.iter().any(|w| !self.is_up(&w.id)) { self.rescan(); } // picks up the new "last played"
    }

    fn timers(&mut self) {
        if self.trial.as_ref().is_some_and(|t| t.2 <= Instant::now()) { self.drop_hz(); self.tell(News::HzDone); self.pc(); }
        if self.hide_at.is_some_and(|t| t <= Instant::now()) { self.hide_at = None; self.hidden_for_game = Some(Instant::now()); self.window.minimize(); }
        if self.ticked.elapsed() >= TICK { self.tick(); }
    }

    /// If the full-screen monitor goes to sleep, wait for it rather than landing on top of the main one.
    fn watch_monitors(&mut self) {
        let m = sys::monitors();
        // Brought back up by hand while that monitor is still away (say, a laptop that left its desk): use one that's here.
        let wanted = self.hidden_for_monitor && !self.window.minimized();
        if m == self.view.monitors && !wanted || m.is_empty() { return; }
        let gone = !m.iter().any(|x| x.id == self.view.monitor);
        if self.store.state.full && gone && !self.hidden_for_monitor && !self.window.minimized() { self.hidden_for_monitor = true; self.window.minimize(); self.view.monitors = m; return; }
        if self.hidden_for_monitor { if gone && !wanted { self.view.monitors = m; return; } self.hidden_for_monitor = false; if !wanted { self.window.reappear(); } }
        self.settings();
    }

    fn save(&mut self) { self.saved = Instant::now(); self.store.save(); }

    // ---------- power ----------

    fn wants_power(&self, g: &Game) -> bool { self.store.state.setup(&g.id).full_power.unwrap_or(self.goal(g) == Goal::Fps) }
    /// Full power while a game that wants it is up, and back to normal afterwards.
    fn power(&mut self) {
        let want = self.running.iter().filter_map(|u| self.game(&u.id)).any(|g| self.wants_power(&g));
        if !want { return self.restore_power(); }
        if self.store.state.power_before.is_some() { return; }
        let Some(plan) = sys::power_plan().filter(|p| p != FULL_POWER && !p.starts_with("e9a42b02")) else { return }; // e9a42b02: Ultimate Performance
        self.store.state.power_before = Some(plan); // written down before switching, so a crash can't lose it
        self.save();
        sys::set_power_plan(FULL_POWER);
    }
    fn restore_power(&mut self) {
        let Some(p) = self.store.state.power_before.clone() else { return };
        // If the user has picked another plan since, theirs stands.
        if sys::power_plan().is_some_and(|n| sys::REAL && n != FULL_POWER) || sys::set_power_plan(&p) { self.store.state.power_before = None; self.save(); }
    }

    // ---------- tuning ----------

    fn tune(&mut self, id: &str) {
        let Some(g) = self.game(id) else { return };
        let goal = self.goal(&g);
        let report = self.tuner.report(&g, goal).unwrap_or_else(|e| { log(&format!("tune {id}"), e); Report { goal, file: None, items: vec![], tips: vec![], note: "This game's settings file couldn't be read." } });
        let blocked = if report.file.is_some() { self.tuner.blocked(&g, &sys::processes(), self.is_up(id)) } else { None };
        let open = report.open();
        self.view.tunes.insert(id.into(), Arc::new(Tune { report, blocked, undo: self.store.state.tuned.get(id).map_or(0, Vec::len), power: self.wants_power(&g) }));
        if self.advice.insert(id.into(), open) != Some(open) { self.list(); } else { self.publish(); }
    }
    fn apply(&mut self, id: &str, keys: &[String]) {
        let Some(g) = self.game(id) else { return };
        if let Some(b) = self.tuner.blocked(&g, &sys::processes(), self.is_up(id)) { self.say(b); return self.tune(id); }
        let plain: String = id.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        match self.tuner.apply(&g, self.goal(&g), keys, &crate::data_dir().join("backup").join(plain)) {
            Ok(done) => {
                let n = done.len();
                let before = self.store.state.tuned.remove(id).unwrap_or_default();
                self.store.state.tuned.insert(id.into(), tuner::remember(before, done));
                self.save();
                self.say(if n == 0 { "Nothing needed changing.".into() } else { format!("{n} setting{} changed. They're in place next time {} starts.", if n == 1 { "" } else { "s" }, self.name(&g)) });
            }
            Err(e) => { log(&format!("apply {id}"), &e); self.say(format!("That didn't work: {e}")); }
        }
        self.tune(id);
    }
    fn undo(&mut self, id: &str) {
        let (Some(g), Some(steps)) = (self.game(id), self.store.state.tuned.get(id).cloned()) else { return };
        if let Some(b) = self.tuner.blocked(&g, &sys::processes(), self.is_up(id)) { return self.say(b); }
        match tuner::undo(&steps) {
            Ok(n) => {
                self.store.state.tuned.remove(id);
                self.save();
                self.say(if n == 0 { "Those settings have been changed since, so they were left alone.".into() } else { format!("{n} setting{} put back.", if n == 1 { "" } else { "s" }) });
            }
            Err(e) => self.say(format!("That didn't work: {e}")),
        }
        self.tune(id);
    }

    fn pc(&mut self) {
        let mut v = vec![];
        let on = |b: bool| if b { "On" } else { "Off" }.to_string();
        let mut m = sys::monitors();
        m.sort_by_key(|m| !m.primary);
        for (i, x) in m.iter().enumerate() {
            v.push(Advice { key: format!("hz:{}", x.id), title: if x.primary { "Main monitor speed".into() } else if i == 1 { "Second monitor speed".into() } else { format!("Monitor {} speed", i + 1) },
                why: "Your monitor can only show the frames you've paid for if Windows runs it at full speed.".into(), now: format!("{} Hz", x.hz), want: format!("{} Hz", x.best_hz), good: x.hz + 1 >= x.best_hz, optional: !x.primary });
        }
        let mut add = |key: &str, title: &str, why: &str, now: bool, want: bool, optional: bool| v.push(Advice { key: key.into(), title: title.into(), why: why.into(), now: on(now), want: on(want), good: now == want, optional });
        add("gamemode", "Windows Game Mode", "Holds back updates and background work while you play.", sys::game_mode(), true, false);
        add("windowed", "Windowed game boost", "Lower delay for DirectX 10 and 11 games played in a window or borderless.", sys::windowed_boost(), true, false);
        add("recording", "Background recording", "Xbox Game Bar is recording everything you play, just in case.", sys::recording(), false, false);
        add("mouse", "Enhance pointer precision", "This is Windows' name for mouse acceleration: the faster you flick, the further it goes. Off means the same hand movement always turns you the same amount. Better for shooters, but it feels different for a day or two.", sys::mouse()[2] != 0, false, true);
        self.view.pc = Some(Arc::new(Pc { items: v, undo: self.store.state.pc_before.len(), hw: self.tuner.hw.clone() }));
        self.publish();
    }
    fn pc_fix(&mut self, key: &str) {
        self.drop_hz();
        let old = if let Some(id) = key.strip_prefix("hz:") {
            let Some(m) = sys::monitors().into_iter().find(|m| m.id == id) else { return };
            if let Err(e) = sys::set_hz(id, m.best_hz, false) { return self.say(e); }
            // Only a trial until the user says it's fine. If the picture went black, nobody can press a button.
            self.trial = Some((id.into(), m.hz, Instant::now() + Duration::from_secs(15)));
            self.tell(News::HzAsk);
            None
        } else {
            match key {
                "gamemode" => { let o = sys::game_mode(); sys::set_game_mode(true); Some((o as u8).to_string()) }
                "windowed" => { let o = sys::windowed_boost(); sys::set_windowed_boost(true); Some((o as u8).to_string()) }
                "recording" => { let o = sys::recording(); sys::set_recording(false); Some((o as u8).to_string()) }
                "mouse" => { let o = sys::mouse(); sys::set_mouse([0, 0, 0]); Some(o.map(|x| x.to_string()).join(",")) }
                _ => None,
            }
        };
        if let Some(o) = old { self.store.state.pc_before.entry(key.into()).or_insert(o); self.save(); }
        self.pc();
    }
    fn drop_hz(&mut self) { if let Some((id, hz, _)) = self.trial.take() { if let Err(e) = sys::set_hz(&id, hz, false) { log("monitor speed", e); } } }
    fn keep_hz(&mut self) {
        let Some((id, old, _)) = self.trial.take() else { return };
        let hz = sys::monitors().into_iter().find(|m| m.id == id).map(|m| m.hz).unwrap_or(old);
        if let Err(e) = sys::set_hz(&id, hz, true) { log("monitor speed", e); }
        self.store.state.pc_before.entry(format!("hz:{id}")).or_insert(old.to_string());
        self.save();
        self.tuner.hw.gpu.clear(); // read the hardware again, now at the new speed
        self.rescan();
        self.pc();
    }
    fn pc_undo(&mut self) {
        self.drop_hz();
        let mut stuck = 0;
        for (k, v) in self.store.state.pc_before.clone() {
            let ok = match k.as_str() {
                "gamemode" => { sys::set_game_mode(v != "0"); true }
                "windowed" => { sys::set_windowed_boost(v == "1"); true }
                "recording" => { sys::set_recording(v == "1"); true }
                "mouse" => { let n: Vec<i32> = v.split(',').filter_map(|x| x.parse().ok()).collect(); if let [a, b, c] = n[..] { sys::set_mouse([a, b, c]); } true }
                _ => k.strip_prefix("hz:").zip(v.parse().ok()).is_none_or(|(id, hz)| sys::set_hz(id, hz, true).is_ok()),
            };
            if ok { self.store.state.pc_before.remove(&k); } else { stuck += 1; }
        }
        self.save();
        self.say(if stuck == 0 { "Windows settings put back." } else { "Put back, except for a monitor that isn't connected. Try again when it is." });
        self.pc();
    }

    // ---------- the user's own style ----------

    fn style_file() -> PathBuf { crate::data_dir().join("my-style.txt") }
    /// Checked every few seconds, so saving the file shows up right away.
    fn watch_style(&mut self, force: bool) {
        let t = std::fs::metadata(Self::style_file()).and_then(|m| m.modified()).ok();
        if !force && t == self.style_seen { return; }
        self.style_seen = t;
        self.view.style = std::fs::read_to_string(Self::style_file()).map(|s| s.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string())).collect()).unwrap_or_default();
        self.publish();
    }
    fn edit_style(&mut self) {
        let f = Self::style_file();
        if !f.exists() {
let _ = std::fs::write(&f, include_str!("../assets/my-style.txt").replace('\n', "\r\n"));
        }
        if let Err((_, e)) = sys::open("notepad.exe", &scan::quote(&f.to_string_lossy()), None) { self.say(e); }
    }

    // ---------- starting games ----------

    /// Undoes stepping aside for a game that isn't coming.
    fn come_back(&mut self) { self.hide_at = None; if self.hidden_for_game.take().is_some() { self.window.reappear(); } }
    /// Stops the game shown as `shelf`, or calls it off if it hasn't come up yet.
    fn stop_game(&mut self, shelf: &str, force: bool) {
        let mine = |id: &String| self.on_shelf(id) == shelf;
        // By its own name, by its place on the shelf, or as the Minecraft that's up.
        let up = &self.running;
        let running = up.iter().find(|u| u.id == shelf).or_else(|| up.iter().find(|u| mine(&u.id)))
            .or_else(|| up.iter().find(|u| self.games.iter().any(|g| g.hub && g.id == shelf) && self.games.iter().any(|g| g.id == u.id && g.inside))).cloned();
        let Some(g) = running.as_ref().map(|u| u.id.clone()).or_else(|| self.launched.as_ref().map(|l| l.0.clone()).filter(mine)).and_then(|id| self.game(&id)) else { return };
        let since = running.as_ref().map(|u| u.since).or_else(|| self.launched.as_ref().map(|l| now() - l.1.elapsed().as_secs() as i64)).unwrap_or_else(now);
        let t = Target::new(&g, since);
        if running.is_none() {
            self.launched = None;
            self.come_back();
            self.unwanted = Some((t, Instant::now() + Duration::from_secs(20)));
            return self.tick();
        }
        // Stopping plain Minecraft never touches a version with a folder of its own.
        let spare: Vec<Target> = self.games.iter().filter(|x| g.hub && x.inside).map(|x| Target::new(x, 0)).collect();
        self.say(format!("Closing {}.", self.name(&g)));
        let me = self.me.clone();
        std::thread::spawn(move || {
            let all = sys::programs();
            let not: HashSet<u32> = spare.iter().flat_map(|s| s.find(&all)).map(|p| p.pid).collect();
            let l: Vec<Proc> = t.find(&all).into_iter().filter(|p| !not.contains(&p.pid)).collect();
            let done = if l.is_empty() { None } else { Some(sys::close(&l, force, GRACE)) };
            let _ = me.send(Cmd::Stopped(g.id, done));
        });
    }
    fn stopped(&mut self, id: &str, done: Option<bool>) {
        let n = self.game(id).map_or("The game".into(), |g| self.name(&g));
        match done {
            Some(true) => { if self.launched.as_ref().is_some_and(|l| l.0 == id) { self.launched = None; } self.say(format!("{n} is closed.")); }
            Some(false) => self.say(format!("Windows wouldn't let Sidewall close {n}. Close it from inside the game.")),
            None => self.say(format!("Sidewall couldn't tell which program is {n}, so it left everything alone.")),
        }
        self.tick();
    }
    fn launch(&mut self, id: &str, way: Option<String>) {
        (self.unwanted, self.prism_wait) = (None, None);
        // Only things the scanner found or the user added can ever be started.
        let Some(g) = self.game(id) else { self.tell(News::Failed(id.into(), "That game isn't in the library any more.".into())); return self.rescan() };
        if g.owned {
            // Installing is a one-off, so there's nothing to remember. Steam or Epic asks where to put it.
            let Some(w) = g.ways.iter().find(|w| Some(&w.id) == way.as_ref()).or(g.ways.first()) else { return };
            // A game you own in two stores comes from the one picked, so that's the one named.
            let from = w.label.strip_prefix("Install with ").map_or(g.source.clone(), String::from);
            if w.id == "get-epic" {
                // Finding the page can take a moment, so it's done to one side. A search for the name stands in for it.
                let (space, search) = (w.args.clone(), w.target.clone());
                std::thread::spawn(move || { let page = shop::epic_page(&space).unwrap_or(search); if let Err((_, e)) = sys::open(&page, "", None) { log("epic page", e); } });
                return self.tell(News::Failed(id.into(), format!("{from} is opening its store page. Install it from there, and it shows up here.")));
            }
            return match sys::open(&w.target, "", None) {
                Ok(()) => { self.tell(News::Failed(id.into(), format!("{from} is opening its store page. Install it from there, and it shows up here."))); }
                Err((_, e)) => self.tell(News::Failed(id.into(), format!("{from} didn't open: {e}"))),
            };
        }
        if way.is_some() { self.store.state.setup_mut(id).way = way; } // picked just now: this is what gets remembered
        let (Some(w), _) = self.chosen_way(&g) else { return self.tell(News::Choose(id.into())) };
        let set = self.store.state.setup(id);
        for p in &set.with { self.companion(p); }
        // What goes alongside Minecraft goes alongside every version started from it.
        let shelf = self.on_shelf(id);
        if shelf != id { for p in self.store.state.setup(&shelf).with.iter().filter(|p| !set.with.contains(p)) { self.companion(p); } }
        let (target, args) = match (&w.args_via, w.takes_args && !set.args.is_empty()) {
            (Some((exe, pre)), true) => (exe.clone(), format!("{pre} {}", set.args)),
            (None, true) => (w.target.clone(), format!("{} {}", w.args, set.args).trim().into()),
            _ => (w.target.clone(), w.args.clone()),
        };
        match sys::open(&target, &args, home_dir(&target).as_deref()) {
            Ok(()) => {
                self.launched = Some((id.into(), Instant::now()));
                self.prism_wait = (w.id == "prism").then_some(false);
                self.store.state.played.entry(id.into()).or_default().last = now();
                self.save();
                self.list();
                if only_opens(&g, &w.id) {
                    // Not a game yet, so there's nothing to wait for or step aside for.
                    let why = match w.label.strip_prefix("Open ") { Some(l) => format!("{} is opening. Start your game from there.", l.trim_end_matches(" first").replacen("the ", "The ", 1)), None => format!("{} is opening.", self.name(&g)) };
                    return self.tell(News::Failed(shelf, why));
                }
                if self.store.state.look.get("after").is_some_and(|a| a == "hide") { self.hide_at = Some(Instant::now() + Duration::from_secs(2)); }
            }
            Err((code, e)) => {
                log(&format!("launch {id}"), &e);
                let n = self.name(&g);
                self.tell(News::Failed(shelf, match code { 1223 => "Cancelled at the Windows permission prompt.".into(), 2 | 3 => format!("{n} isn't where it used to be. Open Settings and choose Look for new games."), _ => format!("{n} didn't start: {e}") }));
            }
        }
    }
    fn companion(&self, p: &str) {
        if is_exe(p) && sys::processes().contains(&stem(p).to_lowercase()) { return; }
        if let Err((_, e)) = sys::open(p, "", home_dir(p).as_deref()) { log(&format!("companion {p}"), e); self.say(format!("{} didn't start alongside it.", stem(p))); }
    }

    /// Asks for a file without holding up the engine, then comes back with a command.
    fn pick(&self, title: String, pictures: bool, dir: PathBuf, then: impl FnOnce(PathBuf) -> Cmd + Send + 'static) {
        let me = self.me.clone();
        std::thread::spawn(move || if let Some(f) = sys::pick_file(&title, pictures, &dir) { let _ = me.send(then(f)); });
    }

    pub fn handle(&mut self, c: Cmd) {
        let known = |s: &Self, id: &str| s.games.iter().any(|g| g.id == id);
        match c {
            Cmd::Launch { id, way } => self.launch(&id, way),
            Cmd::Stop(id, force) => self.stop_game(&id, force),
            Cmd::Stopped(id, done) => self.stopped(&id, done),
            Cmd::Rescan => self.rescan(),
            Cmd::FreshArt => { let w = self.find_art(); self.list(); self.fetch_art(w); }
            Cmd::OwnedArt => if !self.see_owned { self.see_owned = true; let w = self.find_art(); self.fetch_art(w); },
            Cmd::Shop(t) => self.shop(t),
            Cmd::ShopGot(s) => self.shop_got(*s),
            Cmd::Visit(id) => self.visit(&id),
            Cmd::Folder(id) => self.folder(&id),
            Cmd::Detail(id) => self.detail(id),
            Cmd::DetailGot(id, d) => self.detail_got(id, *d),
            Cmd::Page(p) => if let Err((_, e)) = sys::open(p, "", None) { self.say(e); },
            Cmd::Focused => { if self.scanned.elapsed() > Duration::from_secs(120) { self.rescan(); } }
            Cmd::Pin(id, on) => if known(self, &id) { if on && self.game(&id).is_some_and(|g| g.inside) { self.store.state.put_out(&id); } let p = &mut self.store.state.pinned; p.retain(|x| *x != id); if on { p.push(id); } self.save(); self.list(); },
            Cmd::Hide(id, on) => if known(self, &id) {
                let s = &mut self.store.state;
                s.hidden.retain(|x| *x != id); s.shown.retain(|x| *x != id);
                if on { s.pinned.retain(|x| *x != id); s.hidden.push(id); } else { s.shown.push(id); }
                self.save(); self.list();
            },
            Cmd::Shelf(id, on) => if self.game(&id).is_some_and(|g| g.inside) {
                let s = &mut self.store.state;
                if on { s.put_out(&id); } else { for l in [&mut s.pinned, &mut s.hidden, &mut s.shown] { l.retain(|x| *x != id); } }
                self.show_running();
                self.save(); self.list();
            },
            Cmd::PickPicture(id) => if let Some(g) = self.game(&id) { self.pick(format!("Picture for {}", self.name(&g)), true, PathBuf::new(), move |f| Cmd::Picture(id, f)) },
            Cmd::Picture(id, f) => match self.finder().keep_own(&id, &f) { Some(n) => { self.store.state.pictures.insert(id, n); self.save(); self.rescan(); } None => self.say("That file couldn't be read as a picture.") },
            Cmd::ClearPicture(id) => { self.store.state.pictures.remove(&id); self.finder().drop_own(&id); self.save(); self.rescan(); }
            Cmd::AddGame => self.pick("Pick a game's program or shortcut".into(), false, PathBuf::new(), Cmd::Add),
            Cmd::Add(f) => {
                let path = f.to_string_lossy().into_owned();
                if self.store.state.custom.iter().any(|c| c.path.eq_ignore_ascii_case(&path)) { return self.say("That one is already here."); }
                let name = stem(&path);
                self.store.state.custom.push(Custom { id: format!("own:{:08x}{:x}", crate::art::hash(&path), now()), name: name.clone(), path });
                self.save(); self.rescan(); self.say(format!("{name} added."));
            }
            Cmd::Remove(id) => { let s = &mut self.store.state; s.custom.retain(|c| c.id != id); s.pinned.retain(|x| *x != id); s.hidden.retain(|x| *x != id); s.pictures.remove(&id); s.played.remove(&id); s.setups.remove(&id); s.tuned.remove(&id); self.save(); self.rescan(); }
            Cmd::Sounds(on) => { self.store.state.sounds = on; self.save(); self.settings(); }
            Cmd::Startup(on) => { sys::set_startup(on); self.settings(); if sys::startup() != on && sys::REAL { self.say("Windows wouldn't let Sidewall change its startup setting."); } }
            Cmd::StartAs(v) => { self.store.state.start_as = v; self.save(); self.settings(); }
            Cmd::Monitor(id) => {
                let m = sys::monitors();
                // "left" survives Windows renumbering the monitors; a device name might not.
                self.store.state.monitor = if m.iter().any(|x| x.id == id && x.primary) { "main".into() } else if target_monitor(&m, "left").is_some_and(|l| l.id == id) { "left".into() } else { id };
                self.save(); self.settings();
            }
            Cmd::Full(on) => { self.store.state.full = on; self.save(); self.settings(); }
            Cmd::Spot(r, max) => { let s = &mut self.store.state; if s.window.as_deref() != Some(&r[..]) || s.maximized != max { s.window = Some(r.to_vec()); s.maximized = max; self.view.window = s.window.clone(); self.view.maximized = max; self.save(); self.publish_quiet(); } }
            // An empty way hands the choice back to Sidewall.
            Cmd::Way(id, w) if w.is_empty() => if known(self, &id) { self.store.state.setup_mut(&id).way = None; self.save(); self.list(); },
            Cmd::Way(id, w) => if self.game(&id).is_some_and(|g| self.ways(&g).iter().any(|x| x.id == w)) { self.store.state.setup_mut(&id).way = Some(w); self.save(); self.list(); },
            Cmd::PickWay(id, play) => if let Some(g) = self.game(&id) { self.pick(format!("What should start {}?", self.name(&g)), false, g.dir, move |f| Cmd::WayFile(id, play, f)) },
            Cmd::WayFile(id, play, f) => {
                let f = f.to_string_lossy().into_owned();
                if let Some(g) = self.games.iter_mut().find(|g| g.id == id) { g.processes.extend(runs_as(&f)); }
                let s = self.store.state.setup_mut(&id); s.file = Some(f); s.way = Some("file".into());
                self.save(); self.list();
                if play { self.tell(News::Play(id)); }
            }
            Cmd::Ask(id, on) => if known(self, &id) { self.store.state.setup_mut(&id).ask_every_time = on; self.save(); self.list(); },
            Cmd::Args(id, t) => if known(self, &id) { self.store.state.setup_mut(&id).args = one_line(&t); self.save(); self.list(); },
            Cmd::Rename(id, t) => if known(self, &id) { self.store.state.setup_mut(&id).name = one_line(&t); self.save(); self.list(); },
            Cmd::PickWith(id) => if let Some(g) = self.game(&id) { self.pick(format!("Start alongside {}", self.name(&g)), false, PathBuf::new(), move |f| Cmd::With(id, f)) },
            Cmd::With(id, f) => { let f = f.to_string_lossy().into_owned(); let w = &mut self.store.state.setup_mut(&id).with; if !w.iter().any(|x| x.eq_ignore_ascii_case(&f)) { w.push(f); } self.save(); self.list(); }
            Cmd::Without(id, p) => { self.store.state.setup_mut(&id).with.retain(|x| *x != p); self.save(); self.list(); }
            Cmd::Look(k, v) => { let order = k == "order"; self.store.state.look.insert(k, v); self.save(); self.settings(); if order { self.list(); } }
            Cmd::LookReset => { self.store.state.look.clear(); self.save(); self.settings(); self.list(); }
            Cmd::Style => self.edit_style(),
            Cmd::Tune(id) => self.tune(&id),
            Cmd::SetGoal(id, g) => if known(self, &id) { self.store.state.setup_mut(&id).goal = Some(g.id().into()); self.save(); self.tune(&id); self.power(); },
            Cmd::Apply(id, k) => self.apply(&id, &k),
            Cmd::Undo(id) => self.undo(&id),
            Cmd::FullPower(id, on) => if known(self, &id) { self.store.state.setup_mut(&id).full_power = Some(on); self.save(); self.tune(&id); self.power(); },
            Cmd::Pc => self.pc(),
            Cmd::PcFix(k) => self.pc_fix(&k),
            Cmd::PcUndo => self.pc_undo(),
            Cmd::HzKeep => self.keep_hz(),
            Cmd::Power(what) => { self.save(); match what { "sleep" => sys::sleep_pc(), "restart" => sys::shut_down(true), _ => sys::shut_down(false) } }
            Cmd::Quit => {}
        }
    }
    pub fn state(&mut self) -> &mut crate::store::State { &mut self.store.state }
    pub fn view(&self) -> Arc<View> { self.shared.lock().unwrap().clone() }
    pub fn games(&self) -> &[Game] { &self.games }
    pub fn tuner(&self) -> &Tuner { &self.tuner }
}

/// Programs and batch files expect to start in their own folder. Links and web-style addresses don't.
fn home_dir(target: &str) -> Option<PathBuf> {
    let l = target.to_lowercase();
    (l.ends_with(".exe") || l.ends_with(".bat")).then(|| Path::new(target).parent().map(Path::to_path_buf)).flatten().filter(|p| p.is_dir())
}

/// Windows keeps some Xbox games where nobody may look.
fn has_folder(g: &Game) -> bool { !g.owned && !g.hub && !g.dir.as_os_str().is_empty() && !g.dir.components().any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps")) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prism_closing_early_is_noticed() {
        let s = Duration::from_secs;
        // Seen, then gone with no game.
        let mut w = Some(false);
        assert!(!prism_closed(&mut w, false, false, s(1)) && !prism_closed(&mut w, false, true, s(4)) && prism_closed(&mut w, false, false, s(8)));
        assert!(!prism_closed(&mut w, false, false, s(12))); // said once
        // Opened and closed between two looks.
        let mut w = Some(false);
        assert!(!prism_closed(&mut w, false, false, s(8)) && prism_closed(&mut w, false, false, s(12)));
        // Played, quit, and Prism closed afterwards: nothing to say.
        let mut w = Some(false);
        prism_closed(&mut w, false, true, s(4)); prism_closed(&mut w, true, true, s(8));
        assert!(!prism_closed(&mut w, false, true, s(900)) && !prism_closed(&mut w, false, false, s(904)));
    }
}
