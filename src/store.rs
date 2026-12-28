//! What Sidewall remembers. Same file and names as version 2, so nothing is lost moving over.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::{Path, PathBuf}};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Custom { pub id: String, pub name: String, pub path: String }

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Played { pub last: i64, pub seconds: i64 }

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Setup {
    pub way: Option<String>, pub file: Option<String>, pub args: String, pub name: String,
    pub ask_every_time: bool, pub goal: Option<String>, pub full_power: Option<bool>, pub with: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct UndoStep { pub file: String, pub kind: String, pub section: Option<String>, pub key: String, pub copy: usize, pub old: String, pub new: String }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "PascalCase")]
pub struct State {
    pub monitor: String, pub sounds: bool, pub set_up: bool, pub full: bool, pub start_as: String,
    pub window: Option<Vec<i32>>, pub maximized: bool, pub moved_in: u32, pub power_before: Option<String>,
    pub pinned: Vec<String>, pub hidden: Vec<String>, pub shown: Vec<String>, pub custom: Vec<Custom>,
    pub pictures: HashMap<String, String>, pub played: HashMap<String, Played>, pub setups: HashMap<String, Setup>,
    pub look: HashMap<String, String>, pub tuned: HashMap<String, Vec<UndoStep>>, pub pc_before: HashMap<String, String>,
}
impl Default for State {
    fn default() -> Self {
        State { monitor: "main".into(), sounds: true, set_up: false, full: false, start_as: "same".into(), window: None, maximized: false, moved_in: 0, power_before: None,
            pinned: vec![], hidden: vec![], shown: vec![], custom: vec![], pictures: HashMap::new(), played: HashMap::new(), setups: HashMap::new(),
            look: HashMap::new(), tuned: HashMap::new(), pc_before: HashMap::new() }
    }
}

pub struct Store { file: PathBuf, pub state: State }

fn no_nulls(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(m) => { m.retain(|_, x| !x.is_null()); m.values_mut().for_each(no_nulls) }
        serde_json::Value::Array(a) => { a.retain(|x| !x.is_null()); a.iter_mut().for_each(no_nulls) }
        _ => {}
    }
}
fn load(f: &Path) -> Option<State> {
    let t = String::from_utf8_lossy(&crate::scan::read_bytes(f).ok()?).into_owned();
    let mut v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
    no_nulls(&mut v);
    serde_json::from_value(v).ok()
}

impl Store {
    pub fn open(file: PathBuf) -> Store {
        if let Some(d) = file.parent() { let _ = fs::create_dir_all(d); }
        let bak = file.with_extension("json.bak");
        let state = load(&file).or_else(|| load(&bak)).unwrap_or_else(|| {
            // Never write over something that might still be rescued.
            for f in [&file, &bak] { if f.exists() { crate::log("settings", format!("{} couldn't be read, so it was set aside", f.display())); let _ = fs::rename(f, f.with_extension(format!("broken-{}", crate::now()))); } }
            State::default()
        });
        Store { file, state }
    }
    /// Writes to a side file first, so a power cut can't leave half a settings file.
    pub fn save(&self) {
        let tmp = self.file.with_extension("json.tmp");
        let Ok(j) = serde_json::to_string(&self.state) else { return };
        if fs::write(&tmp, j).is_err() { return; }
        if load(&self.file).is_some() { let _ = fs::copy(&self.file, self.file.with_extension("json.bak")); }
        let _ = fs::rename(&tmp, &self.file);
    }
}

impl State {
    pub fn setup(&self, id: &str) -> Setup { self.setups.get(id).cloned().unwrap_or_default() }
    /// Puts one version of Minecraft on the shelf as its own game, pinned to the front.
    pub fn put_out(&mut self, id: &str) {
        self.hidden.retain(|x| x != id);
        for l in [&mut self.shown, &mut self.pinned] { if !l.iter().any(|x| x == id) { l.push(id.into()); } }
    }
    /// Once: Minecraft's versions moved inside one Minecraft entry. The ones played or pinned in Sidewall stay out on the shelf.
    pub fn tuck_minecraft_in(&mut self) -> bool {
        if self.moved_in >= 6 { return false; }
        let mut mine: Vec<String> = self.pinned.iter().chain(self.played.keys()).filter(|id| id.starts_with("prism:") && !self.hidden.contains(id)).cloned().collect();
        mine.sort();
        for id in mine { self.put_out(&id); }
        self.moved_in = 6;
        true
    }
    pub fn setup_mut(&mut self, id: &str) -> &mut Setup { self.setups.entry(id.into()).or_default() }
}
