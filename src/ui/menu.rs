//! What every menu says and does. Drawing and moving around in them is in mod.rs.
use super::{look, words::plural, App, Filter};
use crate::{engine::{Cmd, Kind}, sys, tuner::Goal};
use std::collections::HashSet;

#[derive(Clone, PartialEq, Debug)]
pub enum Menu { Settings, Look, Hidden, Monitor, Power, Sure(&'static str, &'static str), Hz, Pc, Game(String), Choose(String), Way(String), With(String), Args(String), Rename(String), Tune(String), More, Welcome, Report, Controls, Pick(String), Versions, Stop(String) }

#[derive(Clone, PartialEq, Debug)]
pub enum Act { None, Do(Cmd), DoClose(Cmd), DoSay(Cmd, String), Open(Menu), Back, Close, PlayWay(String, String), Play(String), Pick, Skip(String, String), Apply(String), Turn(&'static str), TurnGoal(String, Goal), TurnStart, SaveArgs(String), SaveName(String), HzKeep, Quit, CopyReport, Show(Filter) }

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Button { label: String, note: String, value: String, main: bool, check: Option<bool>, turns: bool, act: Act },
    Input { hint: &'static str, act: Act },
    Text(String),
    Head(&'static str),
    /// What something does and how to do it. Only for reading.
    Pair(&'static str, String),
}
fn b(label: impl Into<String>, act: Act) -> Row { Row::Button { label: label.into(), note: String::new(), value: String::new(), main: false, check: None, turns: false, act } }
impl Row {
    fn note(mut self, s: impl Into<String>) -> Row { if let Row::Button { note, .. } = &mut self { *note = s.into(); } self }
    fn value(mut self, s: impl Into<String>) -> Row { if let Row::Button { value, .. } = &mut self { *value = s.into(); } self }
    fn main(mut self) -> Row { if let Row::Button { main, .. } = &mut self { *main = true; } self }
    fn check(mut self, on: bool) -> Row { if let Row::Button { check, .. } = &mut self { *check = Some(on); } self }
    fn turns(mut self) -> Row { if let Row::Button { turns, .. } = &mut self { *turns = true; } self }
    pub fn stop(&self) -> bool { matches!(self, Row::Button { .. } | Row::Input { .. }) }
}
fn on(v: bool) -> &'static str { if v { "On" } else { "Off" } }
fn ideas(n: usize) -> String { if n == 0 { String::new() } else { plural(n, "idea") } }
pub const STARTS: [(&str, &str); 3] = [("same", "The way I left it"), ("window", "Window"), ("full", "Full screen")];

impl App {
    fn pc_open(&self) -> usize { self.view.pc.as_ref().map_or(0, |p| p.items.iter().filter(|i| !i.good && !i.optional).count()) }
    fn pc_value(&self) -> String { if self.pc_open() > 0 { ideas(self.pc_open()) } else if self.view.pc.is_some() { "All good".into() } else { String::new() } }

    /// Title and rows, or None when what the menu was about has gone.
    pub fn menu_rows(&self, m: &Menu) -> Option<(String, Vec<Row>)> {
        let v = &self.view;
        let game = |id: &str| v.games.iter().find(|g| g.id == id && (!g.hidden || g.inside));
        // Minecraft's versions, the last played first.
        let versions = || { let mut l: Vec<_> = v.games.iter().filter(|g| g.inside).collect(); l.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))); l };
        const PICK: &str = "Another launcher, a mod loader, or the game's own file.";
        Some(match m {
            Menu::Settings => {
                let mon = sys::monitor_names(&v.monitors);
                let mut r = vec![
                    b(if v.full { "Switch to a window" } else { "Go full screen" }, Act::DoClose(Cmd::Full(!v.full))).note("F11 does the same."),
                    Row::Head("Games"),
                    b("What should I play?", Act::Pick).note("Picks something you haven't played in a while."),
                    b("Get more games", Act::Open(Menu::More)).note("The store, free games, and sharing with family."),
                    b("Look for new games", Act::DoSay(Cmd::Rescan, "Looking for new games.".into())).note("If you just installed one and it isn't here yet."),
                    b("Add a game", Act::DoClose(Cmd::AddGame)).note("Pick any program or shortcut."),
                    b("Hidden games", Act::Open(Menu::Hidden)).value(v.games.iter().filter(|g| g.hidden && !g.inside).count().to_string()),
                    b("Tune this PC", Act::Open(Menu::Pc)).note("Windows settings that help games run better.").value(self.pc_value()),
                    Row::Head("Sidewall"),
                    b("Controls", Act::Open(Menu::Controls)).note("What the mouse, keyboard and controller do."),
                    b("Look and feel", Act::Open(Menu::Look)),
                    b("Sounds", Act::Do(Cmd::Sounds(!v.sounds))).value(on(v.sounds)),
                ];
                if v.monitors.len() > 1 { r.push(b("Full screen goes on", Act::Open(Menu::Monitor)).value(v.monitors.iter().position(|m| m.id == v.monitor).map(|i| mon[i].clone()).unwrap_or_default())); }
                r.push(b("Open when Windows starts", Act::Do(Cmd::Startup(!v.startup))).value(on(v.startup)));
                if v.startup { r.push(b("When it does, open as", Act::TurnStart).value(STARTS.iter().find(|s| s.0 == v.start_as).unwrap_or(&STARTS[0]).1).turns()); }
                r.push(b("Report a problem", Act::Open(Menu::Report)).note(format!("You're on {}.", crate::RELEASE)));
                r.push(Row::Head("Leave"));
                r.push(b("Power", Act::Open(Menu::Power)).note("Sleep, restart or shut down the PC."));
                r.push(b("Close Sidewall", Act::Quit).note(format!("{} brings it to the front from anywhere while it's open.", sys::summon_keys())));
                ("Settings".into(), r)
            }
            Menu::Welcome => ("Welcome to Sidewall".into(), vec![
                Row::Text(format!("This is {}, so some things will still be rough. {}", crate::RELEASE, if v.games.iter().any(|g| g.kind == Kind::Here && !g.hidden) { "Your games from the launchers on this PC are already here." } else if !v.ready { "Looking for your games now." } else { "No games turned up on this PC yet. Install some, or add one yourself in Settings." })),
                Row::Text("Move your mouse along the shelf to look through your games, and double-click one to play it. To find a game, just start typing its name. Right-click a game for its options.".into()),
                b("Got it", Act::Close).main(),
                b("Go full screen", Act::DoClose(Cmd::Full(true))).note("F11 goes there and back."),
                b("Open when Windows starts", Act::Do(Cmd::Startup(!v.startup))).value(on(v.startup)),
                Row::Text("Sidewall changes a game's settings only when you press Apply in Tune, and keeps the old ones so you can undo it.".into()),
            ]),
            Menu::Controls => {
                let p = |a: &'static str, k: &str| Row::Pair(a, k.into());
                // Whichever is in your hands.
                let mut r = if self.using_pad {
                    let k = |a: &'static str, b: &'static str| if self.sony { b } else { a };
                    vec![p("Look through games", "Stick or D-pad"), p("Jump further", k("LB and RB", "L1 and R1")), p("Play", k("A", "Cross")), p("Back", k("B", "Circle")), p("Tune", k("X", "Square")), p("Options for a game", k("Y", "Triangle")), p("What should I play?", k("View", "Create")), p("Settings", k("Menu", "Options"))]
                } else {
                    vec![Row::Head("Mouse"), p("Look through games", "Move along the shelf"), p("Play", "Double-click"), p("Options for a game", "Right-click"),
                        Row::Head("Keyboard"), p("Look through games", "Arrow keys"), p("Play", "Enter"), p("Find a game", "Just start typing"), p("Back", "Esc"), p("Full screen", "F11"), p("Bring Sidewall back", sys::summon_keys())]
                };
                r.push(b("Back", Act::Back));
                ("Controls".into(), r)
            }
            Menu::Report => ("Report a problem".into(), vec![
                Row::Text("Copies a short report to paste wherever you're reporting it: the version, your graphics card, memory, screens, and the last few notes Sidewall made about itself. Your Windows user name is taken out. Nothing is sent by itself.".into()),
                b("Copy the report", Act::CopyReport).main(),
                b("Back", Act::Back),
            ]),
            Menu::More => ("Get more games".into(), vec![
                b("Open the store", Act::Show(Filter::Store)).note("What's free, what's on sale, and a search of everything on Steam."),
                b("Games you own but haven't installed", Act::Show(Filter::Owned)).value(v.games.iter().filter(|g| g.kind == Kind::Owned && !g.hidden).count().to_string()),
                Row::Head("Share libraries"),
                b("Set up a Steam Family", Act::DoSay(Cmd::Page("https://store.steampowered.com/account/familymanagement"), "Opening Steam Families in your browser.".into())).note("Steam's own way to share. Up to 6 people in a household can play each other's games."),
                Row::Text("Pick who carefully. Leaving locks you out of joining another family for a year, and if someone cheats in a game you own, you can be banned from it too.".into()),
                Row::Text("Once you're in one, games you borrow show up here as soon as they're installed.".into()),
            ]),
            Menu::Look => {
                let mut r: Vec<Row> = look::CHOICES.iter().map(|c| { let now = look::get(&v.look, c.key); b(c.label, Act::Turn(c.key)).value(c.options.iter().find(|o| o.0 == now).unwrap().1).turns() }).collect();
                r.push(b("Write your own style", Act::Do(Cmd::Style)).note("Opens a small text file. Save it and Sidewall changes."));
                r.push(b("Put it all back", Act::Do(Cmd::LookReset)).note("Your own style file is left alone."));
                ("Look and feel".into(), r)
            }
            Menu::Hidden => {
                let mut l: Vec<_> = v.games.iter().filter(|g| g.hidden && !g.inside).collect();
                l.sort_by_key(|g| g.name.to_lowercase());
                ("Hidden games".into(), if l.is_empty() { vec![Row::Text("Nothing is hidden.".into())] } else { l.iter().map(|g| b(&g.name, Act::Do(Cmd::Hide(g.id.clone(), false))).note(if g.source == "PC" { "" } else { &g.source }).value("Show")).collect() })
            }
            Menu::Monitor => ("Full screen goes on".into(), v.monitors.iter().zip(sys::monitor_names(&v.monitors)).map(|(m, n)| b(n, Act::Do(Cmd::Monitor(m.id.clone()))).note(format!("{} by {}", m.w, m.h)).value(if m.id == v.monitor { "In use" } else { "" })).collect()),
            Menu::Power => ("Power".into(), vec![b("Sleep", Act::DoClose(Cmd::Power("sleep"))), b("Restart", Act::Open(Menu::Sure("restart", "Restart"))), b("Shut down", Act::Open(Menu::Sure("shutdown", "Shut down")))]),
            Menu::Sure(what, label) => (format!("{label} the PC?"), vec![b("Cancel", Act::Back), b(*label, Act::DoClose(Cmd::Power(what))).note("Save your work in other windows first.")]),
            Menu::Hz => ("Keep this monitor speed?".into(), vec![b("Keep it", Act::HzKeep).main(), Row::Text("If you don't answer in 15 seconds, it goes back by itself.".into())]),
            Menu::Pc => {
                let Some(p) = &v.pc else { return Some(("Tune this PC".into(), vec![Row::Text("Looking at Windows.".into())])) };
                let row = |i: &crate::tuner::Advice| b(&i.title, Act::Do(Cmd::PcFix(i.key.clone()))).note(&i.why).value(format!("{} to {}", i.now, i.want));
                let mut r = vec![];
                if !p.hw.gpu.is_empty() { r.push(Row::Text(format!("{}, {} GB of memory", p.hw.gpu, p.hw.ram_gb))); }
                let open: Vec<_> = p.items.iter().filter(|i| !i.good && !i.optional).map(row).collect();
                if !open.is_empty() { r.push(Row::Head("Recommended")); r.extend(open); }
                let extra: Vec<_> = p.items.iter().filter(|i| !i.good && i.optional).map(row).collect();
                if !extra.is_empty() { r.push(Row::Head("Up to you")); r.extend(extra); }
                let good: Vec<_> = p.items.iter().filter(|i| i.good).map(|i| format!("{} ({})", i.title, i.now)).collect();
                if !good.is_empty() { r.push(Row::Head("Already right")); r.push(Row::Text(good.join(", ") + ".")); }
                if p.undo > 0 { r.push(b("Put Windows back", Act::Do(Cmd::PcUndo)).note("Undoes what Sidewall changed here.")); }
                r.push(b("Back", Act::Back));
                ("Tune this PC".into(), r)
            }
            Menu::Game(id) => {
                let g = game(id)?;
                if g.kind == Kind::Owned {
                    let mut r: Vec<Row> = g.ways.iter().map(|w| b(&w.1, Act::PlayWay(id.clone(), w.0.clone())).note("Opens it there, ready to download.")).collect();
                    r.push(b("Hide", Act::DoSay(Cmd::Hide(id.clone(), true), format!("{} hidden.", g.name))).note("Bring it back from Settings, Hidden games."));
                    return Some((g.name.clone(), r));
                }
                let way = g.ways.iter().find(|w| Some(&w.0) == g.way.as_ref());
                let mut r = vec![
                    b("Tune", Act::Open(Menu::Tune(id.clone()))).note("Settings for better FPS or better looks.").value(ideas(g.tune)),
                    if g.hub { b("Pick a version", Act::Open(Menu::Choose(id.clone()))) } else { b("How it starts", Act::Open(Menu::Way(id.clone()))) }.note(match way { _ if g.hub => "Every launcher and version of Minecraft you have.".to_string(), _ if g.ask => "Asks every time".to_string(), Some(w) if g.auto => format!("Automatic: {}", w.1), Some(w) => w.1.clone(), None => "Asks the first time you play".into() }),
                    b("Start alongside", Act::Open(Menu::With(id.clone()))).value(if g.with.is_empty() { String::new() } else { g.with.len().to_string() }),
                    if g.inside && g.hidden { b("Keep on the shelf", Act::DoSay(Cmd::Shelf(id.clone(), true), format!("{} is on the shelf.", g.name))).note("Its own place at the front, beside Minecraft.") } else { b(if g.pinned { "Unpin" } else { "Pin to the front" }, Act::DoClose(Cmd::Pin(id.clone(), !g.pinned))) },
                    b(if g.own_picture { "Change picture" } else { "Choose a picture" }, Act::DoClose(Cmd::PickPicture(id.clone()))),
                    b("Rename", Act::Open(Menu::Rename(id.clone()))),
                ];
                if g.folder { r.push(b("Open its folder", Act::DoClose(Cmd::Folder(id.clone()))).note("For mods and other files.")); }
                if g.own_picture { r.push(b("Go back to the original picture", Act::DoClose(Cmd::ClearPicture(id.clone())))); }
                if self.running(id).is_some() { r.insert(0, b("Stop the game", Act::Open(Menu::Stop(id.clone())))); }
                if g.hub { r.insert(2, b("Keep a version on the shelf", Act::Open(Menu::Versions)).note("Gives a favorite its own place at the front.")); }
                if g.inside { if !g.hidden { r.push(b("Put back inside Minecraft", Act::DoSay(Cmd::Shelf(id.clone(), false), format!("{} is inside Minecraft now.", g.name))).note("Off the shelf, but still there when you press Minecraft.")); } return Some((g.name.clone(), r)); }
                r.push(if g.custom { b("Take it out", Act::DoClose(Cmd::Remove(id.clone()))).note("Only removes it from Sidewall. The game stays installed.") } else { b("Hide", Act::DoSay(Cmd::Hide(id.clone(), true), format!("{} hidden.", g.name))).note("Bring it back from Settings, Hidden games.") });
                (g.name.clone(), r)
            }
            Menu::Pick(id) => {
                let g = game(id)?;
                (format!("How about {}?", g.name), vec![
                    Row::Text(super::words::facts(g, self.running(id), false)),
                    b("Play", Act::Play(id.clone())).main(),
                    b("Something else", Act::Pick),
                    b("Not now", Act::Close),
                ])
            }
            Menu::Stop(id) => {
                let g = game(id)?;
                self.running(id)?; // closed by itself: nothing left to ask
                (format!("Stop {}?", g.name), vec![
                    b("Keep playing", Act::Close).main(),
                    b("Stop it", Act::DoClose(Cmd::Stop(id.clone(), false))).note("Asks it to close, so it can save. If it hasn't in 20 seconds, Sidewall closes it anyway."),
                    b("Force it closed", Act::DoClose(Cmd::Stop(id.clone(), true))).note("Right away, for a game that's frozen. Anything not saved is lost."),
                ])
            }
            Menu::Versions => ("Keep on the shelf".into(), {
                let mut r = vec![Row::Text("Each one you turn on gets its own place at the front of the shelf. The rest stay inside Minecraft.".into())];
                r.extend(versions().iter().map(|g| b(&g.name, Act::Do(Cmd::Shelf(g.id.clone(), g.hidden))).note(super::words::played(g)).value(on(!g.hidden))));
                r
            }),
            Menu::Choose(id) if game(id)?.hub => {
                let g = game(id)?;
                let mut r: Vec<Row> = g.ways.iter().map(|w| b(&w.1, Act::PlayWay(id.clone(), w.0.clone())).note(&w.2)).collect();
                r.push(b("Pick a program", Act::DoClose(Cmd::PickWay(id.clone(), true))).note("Another launcher, like Lunar Client."));
                let l = versions();
                if !l.is_empty() {
                    r.push(b("Keep a version on the shelf", Act::Open(Menu::Versions)).note("Gives a favorite its own place at the front."));
                    r.push(Row::Head("Straight into a version"));
                    r.extend(l.iter().map(|g| b(&g.name, Act::Play(g.id.clone())).note(super::words::played(g)).value(if g.hidden { "" } else { "On the shelf" })));
                }
                ("Which Minecraft?".into(), r)
            }
            Menu::Choose(id) => {
                let g = game(id)?;
                let mut r: Vec<Row> = g.ways.iter().map(|w| b(&w.1, Act::PlayWay(id.clone(), w.0.clone())).note(&w.2).value(match Some(&w.0) == g.way.as_ref() { true if g.auto => "Best", true => "Last time", false => "" })).collect();
                if g.kind == Kind::Owned { return Some((format!("Where should {} come from?", g.name), r)); }
                r.push(b("Pick a program", Act::DoClose(Cmd::PickWay(id.clone(), true))).note(PICK));
                r.push(Row::Text(if g.ask { "Asking every time. Change that in Options, How it starts." } else { "Sidewall remembers this. Change it any time in Options, How it starts." }.into()));
                (format!("How should {} start?", g.name), r)
            }
            Menu::Way(id) => {
                let g = game(id)?;
                // Automatic picks the best launcher you have it in, and keeps doing so as launchers come and go.
                let best = g.ways.first().map_or(String::new(), |w| format!("Right now that's {}.", w.1));
                let mut r = vec![b("Automatic", Act::Do(Cmd::Way(id.clone(), String::new()))).note(format!("The best launcher you have it in. {best}")).value(if g.auto { "In use" } else { "" })];
                r.extend(g.ways.iter().map(|w| b(&w.1, Act::Do(Cmd::Way(id.clone(), w.0.clone()))).note(&w.2).value(if !g.auto && Some(&w.0) == g.way.as_ref() { "In use" } else { "" })));
                r.push(b("Pick a program", Act::Do(Cmd::PickWay(id.clone(), false))).note(PICK));
                r.push(b("Ask every time", Act::Do(Cmd::Ask(id.clone(), !g.ask))).value(on(g.ask)));
                if g.takes_args { r.push(b("Launch options", Act::Open(Menu::Args(id.clone()))).note(if g.args.is_empty() { "Extra text handed to the game, like -novid." } else { &g.args })); }
                ("How it starts".into(), r)
            }
            Menu::With(id) => {
                let g = game(id)?;
                let mut r: Vec<Row> = g.with.iter().map(|p| { let f = p.rsplit(['\\', '/']).next().unwrap_or(p); b(f.rsplit_once('.').map_or(f, |x| x.0), Act::Do(Cmd::Without(id.clone(), p.clone()))).note(p).value("Remove") }).collect();
                r.push(b("Add a program", Act::Do(Cmd::PickWith(id.clone()))).note("Discord, OBS, a crosshair. It opens with this game if it isn't open already."));
                ("Start alongside".into(), r)
            }
            Menu::Args(id) => { game(id)?; let a = Act::SaveArgs(id.clone()); ("Launch options".into(), vec![Row::Input { hint: "For example: -novid -high", act: a.clone() }, b("Save", a), b("Cancel", Act::Back)]) }
            Menu::Rename(id) => { game(id)?; let a = Act::SaveName(id.clone()); ("Rename".into(), vec![Row::Input { hint: "Leave empty for the original name", act: a.clone() }, b("Save", a), b("Cancel", Act::Back)]) }
            Menu::Tune(id) => {
                let g = game(id)?;
                let title = format!("Tune {}", g.name);
                let Some(t) = v.tunes.get(id) else { return Some((title, vec![Row::Text("Looking at its settings.".into())])) };
                let none = HashSet::new();
                let skip = self.skipped.get(id).unwrap_or(&none);
                let rep = &t.report;
                let mut r = vec![b("What matters here", Act::TurnGoal(id.clone(), rep.goal)).value(rep.goal.label()).turns()];
                let open: Vec<_> = rep.items.iter().filter(|i| !i.good).collect();
                if !open.is_empty() {
                    let n = open.iter().filter(|i| !skip.contains(&i.key)).count();
                    r.push(match &t.blocked { Some(why) => Row::Text(why.clone()), None => b(if n == 0 { "Nothing ticked".into() } else { format!("Apply {}", plural(n, "change")) }, if n == 0 { Act::None } else { Act::Apply(id.clone()) }).main() });
                    r.extend(open.iter().map(|i| b(&i.title, Act::Skip(id.clone(), i.key.clone())).note(&i.why).value(format!("{} to {}", i.now, i.want)).check(!skip.contains(&i.key))));
                    let good: Vec<_> = rep.items.iter().filter(|i| i.good).map(|i| format!("{} ({})", i.title, i.now)).collect();
                    if !good.is_empty() { r.push(Row::Head("Already right")); r.push(Row::Text(good.join(", ") + ".")); }
                } else if rep.file.is_some() { r.push(Row::Text("This game is already set up for that. Nothing to change.".into())); }
                if !rep.tips.is_empty() { r.push(Row::Head(if rep.file.is_some() { "Also worth checking in the game" } else { "Set these in the game's own menu" })); r.extend(rep.tips.iter().map(|t| Row::Text(t.to_string()))); }
                if rep.file.is_none() && rep.tips.is_empty() && rep.note.is_empty() { r.push(Row::Text("Sidewall doesn't know this game's settings file, so it won't guess. The two below still help.".into())); }
                if !rep.note.is_empty() { r.push(Row::Text(rep.note.into())); }
                r.push(Row::Head("Around the game"));
                r.push(b("Full power while playing", Act::Do(Cmd::FullPower(id.clone(), !t.power))).note("Runs Windows' high performance plan during the game, then goes back.").value(on(t.power)));
                r.push(b("Tune this PC", Act::Open(Menu::Pc)).note("Monitor speed, Game Mode and other Windows settings.").value(self.pc_value()));
                if t.undo > 0 { r.push(b("Undo Sidewall's changes", Act::Do(Cmd::Undo(id.clone()))).note(format!("{} can go back to what {}.", plural(t.undo, "setting"), if t.undo == 1 { "it was" } else { "they were" }))); }
                (title, r)
            }
        })
    }
}
