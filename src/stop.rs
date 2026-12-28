//! Works out which running programs are a game, so stopping it never touches anything else.
use crate::scan::Game;
use std::path::Path;

/// A running program. `cmd` is only filled in for Java, which every Minecraft runs as. `born` is in Unix seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc { pub pid: u32, pub name: String, pub path: String, pub cmd: String, pub born: i64 }

#[derive(Clone, Debug, Default)]
pub struct Target {
    names: Vec<String>, dir: Option<String>,
    /// The folder is just wherever the program was, so other things in it aren't the game.
    loose: bool,
    /// What a Java's command line has to mention, and the earliest it can have started.
    java: Option<(String, i64)>,
}

fn plain(s: &str) -> String { s.replace('\\', "/").trim_end_matches('/').to_lowercase() }
/// The game's own folder with a slash on the end, unless it's one that holds other things too.
fn own_folder(d: &Path) -> Option<String> {
    let p = plain(&d.to_string_lossy());
    let last = p.rsplit('/').next().unwrap_or("");
    (p.split('/').filter(|x| !x.is_empty()).count() >= 2 && !["common", "steamapps", "program files", "program files (x86)", "windows", "system32", "users", "xboxgames", "games", "my games", "epic games", "gog games", "gog galaxy", "ea games", "origin games", "electronic arts", "riot games", "rockstar games", "ubisoft", "ubisoft game launcher", "desktop", "downloads", "documents"].contains(&last)).then(|| p + "/")
}

impl Target {
    /// `since` is when it was started from Sidewall.
    pub fn new(g: &Game, since: i64) -> Target {
        Target {
            names: g.processes.iter().map(|p| p.to_lowercase()).filter(|p| p != "javaw" && p != "java").collect(),
            dir: if g.hub || g.inside { None } else { own_folder(&g.dir) },
            loose: g.id.starts_with("own:"),
            // A version names its own folder. Minecraft from a launcher could be in any, but it started after the launcher was opened.
            java: if g.inside { own_folder(&g.dir).map(|d| (d, 0)) } else if g.hub { Some(("minecraft".into(), since - 5)) } else { None },
        }
    }
    /// Which of these are the game. What's in its folder is surest; only if there's nothing there do names count.
    pub fn find(&self, all: &[Proc]) -> Vec<Proc> {
        let named = |p: &Proc| { let n = p.name.to_lowercase(); self.names.iter().any(|w| match w.strip_suffix('*') { Some(s) => !s.is_empty() && n.starts_with(s), None => n == *w }) };
        let java = |p: &Proc| (p.name.eq_ignore_ascii_case("javaw") || p.name.eq_ignore_ascii_case("java")) && self.java.as_ref().is_some_and(|(s, t)| p.born >= *t && plain(&p.cmd).contains(s));
        let home = |p: &Proc| self.dir.as_ref().is_some_and(|d| plain(&p.path).starts_with(d)) && (!self.loose || named(p));
        let me = std::process::id();
        let all: Vec<&Proc> = all.iter().filter(|p| p.pid != me && p.pid > 4).collect();
        let sure = all.iter().any(|p| home(p));
        all.into_iter().filter(|p| java(p) || if sure { home(p) } else { named(p) }).cloned().collect()
    }
}

/// Which Minecrafts these Javas are, and since when, whoever started them. A version is told by its folder;
/// any other Minecraft counts as the one entry, once.
pub fn minecraft(games: &[Game], javas: &[Proc]) -> Vec<(String, i64)> {
    let mut told = std::collections::HashSet::new();
    let mut up = vec![];
    for g in games.iter().filter(|g| g.inside) {
        let mine = Target::new(g, 0).find(javas);
        if let Some(t) = mine.iter().map(|p| p.born).max() { up.push((g.id.clone(), t)); }
        told.extend(mine.iter().map(|p| p.pid));
    }
    // Every launcher tells the game where its own libraries are. Installers and other tools don't.
    let other = javas.iter().filter(|p| !told.contains(&p.pid) && { let c = plain(&p.cmd); c.contains("minecraft") && c.contains("java.library.path=") }).map(|p| p.born).max();
    if let (Some(hub), Some(t)) = (games.iter().find(|g| g.hub), other) { up.push((hub.id.clone(), t)); }
    up
}
