//! A pretend PC for tests on Linux: files live under $SIDEWALL_FAKE, and nothing here changes the machine.
use super::*;
use crate::stop::Proc;
use std::{collections::HashSet, path::{Path, PathBuf}, sync::Mutex};

pub static CALLS: Mutex<Vec<String>> = Mutex::new(vec![]);
/// Program names. A Java can have its command line after a bar.
pub static RUNNING: Mutex<Vec<String>> = Mutex::new(vec![]);
pub static STEAM_APP: Mutex<String> = Mutex::new(String::new());
fn call(s: String) { CALLS.lock().unwrap().push(s) }
fn root() -> PathBuf { std::env::var("SIDEWALL_FAKE").unwrap_or("/tmp/fx".into()).into() }

pub fn map(p: &str) -> PathBuf {
    let p = p.replace('\\', "/");
    if p.starts_with('/') { return p.into(); }
    if p.as_bytes().get(1) == Some(&b':') { return root().join(p[..1].to_uppercase()).join(p[2..].trim_start_matches('/')); }
    p.into()
}
pub fn reg_str(h: Hive, k: &str, n: &str) -> Option<String> {
    if let Some(l) = reg_lines().into_iter().find(|l| l[0] == k && l[1] == n) { return Some(l[2].clone()); }
    match n { "SteamPath" if h == Hive::User && root().join("C/Program Files (x86)/Steam").exists() => Some("C:/Program Files (x86)/Steam".into()), "RunningAppID" => Some(STEAM_APP.lock().unwrap().clone()), _ => None }
}
/// Lines of `key|name|value` in reg.txt, for launchers that only leave notes in the registry.
fn reg_lines() -> Vec<[String; 3]> { std::fs::read_to_string(root().join("reg.txt")).unwrap_or_default().lines().filter_map(|l| { let mut p = l.splitn(3, '|').map(String::from); Some([p.next()?, p.next()?, p.next()?]) }).collect() }
pub fn reg_keys(_: Hive, k: &str) -> Vec<String> { let mut v: Vec<String> = reg_lines().into_iter().filter_map(|l| Some(l[0].strip_prefix(&format!("{k}\\"))?.split('\\').next()?.to_string())).collect(); v.dedup(); v }
pub fn rel(p: &str) -> PathBuf { p.replace('\\', "/").into() }
pub fn folder(f: Folder) -> PathBuf {
    let r = root().join("C");
    match f {
        Folder::LocalAppData => r.join("Users/d/AppData/Local"), Folder::AppData => r.join("Users/d/AppData/Roaming"), Folder::ProgramData => r.join("ProgramData"),
        Folder::ProgramFiles => r.join("Program Files"), Folder::StartMenu => r.join("Users/d/AppData/Roaming/Microsoft/Windows/Start Menu"), Folder::Profile => r.join("Users/d"), _ => r.join("nowhere"),
    }
}
pub fn drives() -> Vec<PathBuf> { vec![root().join("C")] }
pub fn processes() -> HashSet<String> { RUNNING.lock().unwrap().iter().map(|s| s.split('|').next().unwrap().to_lowercase()).collect() }
pub fn programs() -> Vec<Proc> { RUNNING.lock().unwrap().iter().enumerate().map(|(i, n)| Proc { pid: 100_000_000 + i as u32, name: n.split('|').next().unwrap().into(), cmd: n.split_once('|').map_or(String::new(), |x| x.1.into()), born: crate::now(), ..Default::default() }).collect() }
pub fn javas() -> Vec<Proc> { programs().into_iter().filter(|p| p.name == "javaw").collect() }
pub fn more_downloads() {}
pub fn close(l: &[Proc], force: bool, _grace: std::time::Duration) -> bool { for p in l { call(format!("close {} {force}", p.name)); RUNNING.lock().unwrap().retain(|n| n.split('|').next() != Some(&p.name) || n.split_once('|').map_or("", |x| x.1) != p.cmd); } true }
pub fn open(t: &str, a: &str, _d: Option<&Path>) -> Result<(), (u32, String)> { call(format!("open {t} {a}").trim().into()); if t.contains("missing") { Err((2, "not found".into())) } else { Ok(()) } }
pub fn download(u: &str, to: &Path) -> Result<(), bool> {
    // A pretend internet: files named after the address, without what follows "&t=".
    let n: String = u.split("&t=").next().unwrap().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(200).collect();
    std::fs::copy(root().join("net").join(n), to).map(|_| ()).map_err(|_| false)
}
pub fn monitors() -> Vec<Monitor> { vec![Monitor { id: "A".into(), x: -1920, w: 1920, h: 1080, work: [-1920, 0, 1920, 1040], hz: 60, best_hz: 60, ..Default::default() }, Monitor { id: "B".into(), primary: true, w: 1920, h: 1080, work: [0, 0, 1920, 1040], hz: 144, best_hz: 240, ..Default::default() }] }
pub fn gpu() -> String { "NVIDIA GeForce RTX 3070 Ti".into() }
pub fn ram_gb() -> u64 { 32 }
pub fn set_hz(id: &str, hz: u32, keep: bool) -> Result<(), String> { call(format!("hz {id} {hz} {keep}")); Ok(()) }
pub fn game_mode() -> bool { false }
pub fn set_game_mode(on: bool) { call(format!("gamemode {on}")) }
pub fn windowed_boost() -> bool { true }
pub fn set_windowed_boost(on: bool) { call(format!("windowed {on}")) }
pub fn recording() -> bool { false }
pub fn set_recording(on: bool) { call(format!("recording {on}")) }
pub fn mouse() -> [i32; 3] { [6, 10, 1] }
pub fn set_mouse(v: [i32; 3]) { call(format!("mouse {v:?}")) }
pub fn power_plan() -> Option<String> { Some("381b4222-f694-41f0-9685-ff5bb260df2e".into()) }
pub fn set_power_plan(p: &str) -> bool { call(format!("power {p}")); true }
pub fn startup() -> bool { true }
pub fn set_startup(on: bool) { call(format!("startup {on}")) }
pub fn refresh_startup() {}
pub fn pick_file(title: &str, _pictures: bool, _dir: &Path) -> Option<PathBuf> { call(format!("pick {title}")); None }
pub fn sleep_pc() { call("sleep".into()) }
pub fn shut_down(restart: bool) { call(format!("shutdown {restart}")) }
pub fn country() -> String { "US".into() }
pub fn summon_keys() -> &'static str { "Ctrl + Alt + G" }
pub fn alert(_: &str) {}
pub fn time_24h() -> bool { false }
pub fn work_priority_low() {}
#[derive(Clone, Copy, Default)]
pub struct Window;
impl Window {
    pub fn of(_: &eframe::CreationContext<'_>) -> Window { Window }
    pub fn rect(&self) -> [i32; 4] { [0, 0, 1200, 760] }
    pub fn place(&self, _: [i32; 4]) {}
    pub fn minimize(&self) { call("minimize".into()) }
    pub fn reappear(&self) { call("reappear".into()) }
    pub fn bring_up(&self) {}
    pub fn minimized(&self) -> bool { false }
    pub fn maximized(&self) -> bool { false }
    pub fn tint(&self, _: [u8; 3]) {}
    pub fn close(&self) {}
}
pub fn only_one(_restarted: bool) -> bool { true }
pub fn on_summon(_: impl Fn() + Send + 'static) {}
pub fn system_font(_: &str) -> Option<Vec<u8>> { None }
