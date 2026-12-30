//! Finds installed games. Only ever reads.
use crate::{sys::{self, Folder, Hive}, vdf::Vdf};
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}};

/// One way a game can be started. The user picks one the first time they press Play.
#[derive(Clone, Debug, Default)]
pub struct Way {
    pub id: String, pub label: String, pub note: String, pub target: String, pub args: String,
    pub takes_args: bool,
    /// Program and first arguments to use instead of `target` when there are launch options.
    pub args_via: Option<(String, String)>,
}
fn way(id: &str, label: &str, target: String) -> Way { Way { id: id.into(), label: label.into(), target, ..Default::default() } }

#[derive(Clone, Debug, Default)]
pub struct Game {
    pub id: String, pub name: String, pub source: String, pub ways: Vec<Way>, pub app_ids: Vec<String>, pub dir: PathBuf,
    pub last: i64, pub seconds: i64,
    /// The store gives us no play time, so we count it ourselves.
    pub own_time: bool,
    /// Tools, soundtracks, one-off test instances.
    pub quiet: bool,
    pub update: bool, pub steam_art: Option<String>,
    /// In the account, but not on this PC.
    pub owned: bool,
    pub tall_url: Option<String>, pub wide_url: Option<String>,
    /// Program names without .exe. A trailing * matches the start of a name.
    pub processes: Vec<String>,
    /// The one Minecraft entry, which asks which version to start.
    pub hub: bool,
    /// A version of Minecraft. It lives inside that entry unless it has been put on the shelf.
    pub inside: bool,
}

pub fn clean(s: &str) -> String { s.replace(['\u{ae}', '\u{2122}', '\u{a9}'], "").split_whitespace().collect::<Vec<_>>().join(" ") }
/// A game's name the way two stores can agree on it: no capitals, signs or spaces, "&" said as "and",
/// and none of the extra words stores add for the same game.
pub fn key(name: &str) -> String {
    let mut k: String = name.to_lowercase().replace('&', " and ").chars().filter(|c| c.is_alphanumeric()).collect();
    // Ubisoft and 2K put the franchise in front on some stores and not others.
    for p in ["tomclancys", "sidmeiers"] { if let Some(r) = k.strip_prefix(p).filter(|r| r.len() > 3) { k = r.into(); } }
    // Only editions that are always the same game. "Definitive" and "Enhanced" are often a different one.
    for s in ["gameoftheyearedition", "gotyedition", "standardedition"] { if let Some(r) = k.strip_suffix(s).filter(|r| r.len() > 3) { k = r.into(); break; } }
    // The EA app can name a game after its folder.
    match k.as_str() { "apex" => "apexlegends".into(), _ => k }
}

/// Which launcher is best when a game is in more than one, best first. Steam leads: it keeps play time,
/// cloud saves, its overlay and controller support, and starts the game without a second launcher in between.
pub const BEST_FIRST: [&str; 12] = ["steam", "gog", "epic", "xbox", "ea", "ubisoft", "bnet", "riot", "rockstar", "prism", "app", "shortcut"];
/// Games where one launcher is the clear choice whatever the general order says, by `key`.
const BEST_FOR: &[(&str, &str)] = &[("apexlegends", "steam")];
/// The launcher a way belongs to: "steam-ask" is Steam, "get-epic" is Epic.
pub fn launcher(way_id: &str) -> &str { let w = way_id.strip_prefix("get-").unwrap_or(way_id); w.split('-').next().unwrap_or(w) }
/// Puts a game's ways in order, best launcher first. Ways from one launcher keep their own order.
pub fn rank_ways(name: &str, ways: &mut [Way]) {
    let want = BEST_FOR.iter().find(|b| b.0 == key(name)).map(|b| b.1);
    let rank = |w: &Way| { let l = launcher(&w.id); (Some(l) != want, BEST_FIRST.iter().position(|b| *b == l).unwrap_or(BEST_FIRST.len())) };
    ways.sort_by_key(rank); // stable
}
fn file_name(p: &Path) -> String { p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }
fn stem(p: &str) -> String {
    let f = p.rsplit(['\\', '/']).next().unwrap_or(p);
    if f.to_lowercase().ends_with(".exe") { f[..f.len() - 4].into() } else { f.into() }
}
pub fn dirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort();
    v
}
pub fn files(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect()).unwrap_or_default();
    v.sort();
    v
}
fn add_new(l: &mut Vec<String>, more: Vec<String>) { for p in more { if !l.iter().any(|x| x.eq_ignore_ascii_case(&p)) { l.push(p); } } }
/// Names of the programs in a game's own folder, for stores that don't say what the game runs as.
/// Only the few places games keep them, and nothing that could just as well belong to something else.
fn programs_in(dir: &Path) -> Vec<String> {
    let mut places = vec![dir.to_path_buf()];
    for d in dirs(dir) {
        let n = file_name(&d).to_lowercase();
        if n != "engine" { places.push(d.join("Binaries").join("Win64")); } // Unreal Engine
        if ["bin", "bin64", "bin_x64", "binaries", "x64", "win64", "game", "retail"].contains(&n.as_str()) { places.push(d.join("Win64")); places.push(d); }
    }
    let odd = ["unins", "setup", "install", "redist", "crash", "report", "update", "launcher", "helper", "config", "settings", "server", "editor", "benchmark", "touchup", "cleanup", "easyanticheat", "battleye", "beservice", "dxweb", "directx", "dotnet", "webview", "subprocess", "cefprocess", "ffmpeg", "7z", "python"];
    let plain = ["game", "start", "play", "client", "main", "app", "run", "test", "node", "java", "javaw", "upc"];
    let mut out: Vec<String> = vec![];
    for f in places.iter().flat_map(|p| files(p)) {
        let n = file_name(&f);
        let l = n.to_lowercase();
        if let Some(s) = l.strip_suffix(".exe") { if s.len() > 2 && !odd.iter().any(|o| s.contains(o)) && !plain.contains(&s) && !out.iter().any(|x| x.eq_ignore_ascii_case(s)) { out.push(stem(&n)); } }
    }
    out
}
/// The program a Windows shortcut starts, if it's one on this PC.
pub fn shortcut_target(b: &[u8]) -> Option<String> {
    let n16 = |p: usize| Some(u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?) as usize);
    let n32 = |p: usize| Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize);
    const LINK: usize = 0x4c;
    if n32(0)? != LINK { return None; }
    let flags = n32(20)?;
    // A list of ids may come first, then the part with the path in it.
    let at = LINK + if flags & 1 != 0 { 2 + n16(LINK)? } else { 0 };
    if flags & 2 == 0 || n32(at + 8)? & 1 == 0 { return None; }
    let narrow = |p: usize| Some(b.get(p..)?.iter().take_while(|c| **c != 0).map(|c| *c as char).collect::<String>());
    let wide = |p: usize| Some(String::from_utf16_lossy(&b.get(p..)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>()));
    // Newer shortcuts have the path a second time, with every letter Windows knows.
    let (base, rest) = if n32(at + 4)? >= 0x24 { (wide(at + n32(at + 28)?)?, wide(at + n32(at + 32)?)?) } else { (narrow(at + n32(at + 16)?)?, narrow(at + n32(at + 24)?)?) };
    Some(base + &rest).filter(|p| !p.is_empty())
}
fn not_empty(p: &Path) -> bool { fs::read_dir(p).map(|mut r| r.next().is_some()).unwrap_or(false) }

/// Stores rewrite their files while we read, so a busy file gets a few more tries.
pub fn read(p: &Path) -> std::io::Result<String> { read_bytes(p).map(|b| if b.starts_with(&[0xFF, 0xFE]) {
                String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
            } else { String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b)).into_owned() }) }
pub fn read_bytes(p: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match fs::read(p) {
            Ok(b) => return Ok(b),
            Err(e) if tries < 3 && e.kind() != std::io::ErrorKind::NotFound => { tries += 1; std::thread::sleep(std::time::Duration::from_millis(150)) }
            Err(e) => return Err(e),
        }
    }
}

// Things in a Steam library that aren't games.
pub fn not_a_game(name: &str) -> bool {
    let l = name.to_lowercase();
    let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).collect();
    ["steamworks common", "redistributable", "soundtrack", "development tools", "development assets", "dedicated server", "steam linux runtime", "steamvr", "crosshair", "wallpaper engine"]
        .iter().any(|x| l.contains(x)) || words.contains(&"ost") || words.contains(&"sdk") || words.first() == Some(&"proton")
}

#[derive(Default)]
pub struct Scan { pub games: Vec<Game>, pub problems: Vec<String> }

pub fn steam_root() -> Option<PathBuf> {
    let p = sys::reg_str(Hive::User, r"Software\Valve\Steam", "SteamPath").filter(|s| !s.is_empty())
        .or_else(|| sys::reg_str(Hive::Machine, r"SOFTWARE\Valve\Steam", "InstallPath"))?;
    let p = sys::map(&p.replace('/', "\\"));
    p.is_dir().then_some(p)
}

pub fn scan() -> Scan {
    let mut s = Scan::default();
    let shortcuts = shortcut_files();
    let play = s.steam();
    s.epic();
    s.riot();
    s.xbox();
    s.ubisoft();
    s.rockstar();
    s.gog();
    s.ea();
    s.battle_net();
    s.prism();
    s.shortcuts(&shortcuts);
    let here: HashSet<String> = s.games.iter().filter(|g| !g.quiet).map(|g| key(&g.name)).collect();
    let ids: HashSet<String> = s.games.iter().map(|g| g.id.to_lowercase()).collect();
    let mut more = steam_root().map(|r| crate::owned::steam(&r, &play)).unwrap_or_default();
    let list = sys::folder(Folder::ProgramData).join("Epic").join("EpicGamesLauncher").join("Data").join("Catalog").join("catcache.bin");
    more.extend(read_bytes(&list).ok().and_then(|b| serde_json::from_slice(&crate::owned::unwrap64(&b)).ok()).map(|v| crate::owned::epic(&v)).unwrap_or_default());
    // Epic's list has pictures for its installed games too.
    for g in &mut s.games { if let Some(m) = more.iter().find(|m| m.id.eq_ignore_ascii_case(&g.id)) { g.tall_url = m.tall_url.clone(); g.wide_url = m.wide_url.clone(); } }
    let mine = crate::owned::epic_mine();
    more.retain(|g| g.id.strip_prefix("epic:").is_none_or(|a| mine.contains(a)));
    more.retain(|g| !here.contains(&key(&g.name)) && !ids.contains(&g.id.to_lowercase()));
    s.games.extend(more);
    let mut seen = HashSet::new();
    s.games.retain(|g| !g.name.is_empty() && seen.insert(g.id.to_lowercase()));
    s.games = merge(std::mem::take(&mut s.games));
    let apps: Vec<(String, String)> = shortcuts.iter().map(|f| (f.file_stem().unwrap_or_default().to_string_lossy().into_owned(), f.to_string_lossy().into_owned())).collect();
    one_minecraft(&mut s.games, &apps);
    s
}

/// The same game owned in two launchers is one game with two ways to start it, the best launcher first.
pub fn merge(games: Vec<Game>) -> Vec<Game> {
    let mut out: Vec<Game> = vec![];
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for g in games {
        let k = key(&g.name);
        // Minecraft instances are separate worlds even when they share a name.
        let alone = g.source == "Minecraft" || g.quiet || k.is_empty();
        match by_name.get(&k) {
            // Two copies from one store are two different things (a demo, a test branch), so they stay apart.
            Some(&i) if !alone && !out[i].source.split(" and ").any(|s| s == g.source) => {
                let f = &mut out[i];
                for w in g.ways { if f.ways.iter().all(|x| x.id != w.id) { f.ways.push(w); } }
                for p in g.processes { if !f.processes.contains(&p) { f.processes.push(p); } }
                f.app_ids.extend(g.app_ids);
                f.last = f.last.max(g.last);
                f.seconds += g.seconds;
                f.own_time |= g.own_time;
                f.steam_art = f.steam_art.take().or(g.steam_art);
                f.tall_url = f.tall_url.take().or(g.tall_url);
                f.wide_url = f.wide_url.take().or(g.wide_url);
                f.source = format!("{} and {}", f.source, g.source);
            }
            _ => { if !alone { by_name.entry(k).or_insert(out.len()); } out.push(g); }
        }
    }
    for g in &mut out {
        rank_ways(&g.name, &mut g.ways);
        // The id stays the first copy's, so settings keep working; the launcher in use is named first.
        if g.source.contains(" and ") { let best = g.ways.first().map(|w| launcher(&w.id).to_string()).unwrap_or_default(); g.source = order_sources(&g.source, &best); }
    }
    out
}
/// "Epic Games and Steam" becomes "Steam and Epic Games" when Steam is the one in use.
fn order_sources(s: &str, best: &str) -> String {
    let mut v: Vec<&str> = s.split(" and ").collect();
    let name = |l: &str| match l { "steam" => "Steam", "epic" => "Epic Games", "xbox" => "Xbox", "gog" => "GOG", "ea" => "EA", "ubisoft" => "Ubisoft", "bnet" => "Battle.net", "riot" => "Riot", "rockstar" => "Rockstar", _ => "" };
    if let Some(i) = v.iter().position(|x| *x == name(best)) { let b = v.remove(i); v.insert(0, b); }
    v.join(" and ")
}

/// Minecraft is one game however many launchers and modpacks there are: one entry that can open any of them.
/// `apps` is the name and path of every shortcut on this PC.
pub fn one_minecraft(games: &mut Vec<Game>, apps: &[(String, String)]) {
    let java = |g: &Game| { let n = g.name.to_lowercase(); !g.inside && !g.owned && n.starts_with("minecraft") && n.contains("java") };
    let app = |n: &str| apps.iter().find(|a| a.0 == n).map(|a| a.1.clone());
    let at = match games.iter().position(java) {
        Some(i) => i,
        // CurseForge alone doesn't mean Minecraft: it does other games too.
        None if games.iter().any(|g| g.inside) || ["Minecraft Launcher", "Prism Launcher", "Modrinth App"].iter().any(|n| app(n).is_some()) => { games.push(Game { id: "minecraft".into(), own_time: true, ..Default::default() }); games.len() - 1 }
        None => return,
    };
    let prism = app("Prism Launcher").or_else(|| games.iter().filter(|g| g.inside).flat_map(|g| &g.ways).find(|w| w.id == "prism-open").map(|w| w.target.clone()));
    let mc = &mut games[at];
    (mc.name, mc.source, mc.hub) = ("Minecraft".into(), "Minecraft".into(), true);
    if !mc.processes.iter().any(|p| p == "javaw") { mc.processes.push("javaw".into()); }
    if let (true, Some(t)) = (mc.ways.is_empty(), app("Minecraft Launcher")) { mc.ways.push(way("app-minecraft-launcher", "Minecraft Launcher", t)); }
    for w in &mut mc.ways { if w.note.is_empty() { w.note = "The normal game.".into(); } }
    for (id, label, note, target) in [("app-prism-launcher", "Open Prism Launcher", "To set up or change your Prism versions.", prism), ("app-curseforge", "Open CurseForge", "For your CurseForge modpacks.", app("CurseForge")), ("app-modrinth-app", "Open Modrinth App", "For your Modrinth modpacks.", app("Modrinth App"))] {
        if let Some(t) = target.filter(|_| mc.ways.iter().all(|w| w.id != id)) { mc.ways.push(Way { note: note.into(), ..way(id, label, t) }); }
    }
}

fn shortcut_files() -> Vec<PathBuf> {
    let mut out = vec![];
    for (root, deep) in [(sys::folder(Folder::StartMenu).join("Programs"), true), (sys::folder(Folder::CommonStartMenu).join("Programs"), true), (sys::folder(Folder::Desktop), false), (sys::folder(Folder::CommonDesktop), false)] {
        // Start Menu folders are shallow; the desktop we only look at the top of.
        let mut list = vec![root.clone()];
        if deep { list.extend(dirs(&root)); }
        for d in list { out.extend(files(&d).into_iter().filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))); }
    }
    out
}

/// Same game on another store: borrow the art Steam already keeps on this PC.
fn art_by_name(name: &str) -> Option<String> {
    match name.to_lowercase().as_str() { "palworld" => Some("1623730".into()), "rocket league" => Some("252950".into()), _ => None }
}

/// The 13-letter tag Windows derives from a publisher's name.
pub fn publisher_id(publisher: &str) -> String {
    use sha2::{Digest, Sha256};
    let bytes: Vec<u8> = publisher.encode_utf16().flat_map(|w| w.to_le_bytes()).collect();
    let h = Sha256::digest(&bytes);
    let n = u64::from_be_bytes(h[..8].try_into().unwrap()) as u128;
    (0..13).map(|i| b"0123456789abcdefghjkmnpqrstvwxyz"[((n << 1 >> (60 - i * 5)) & 31) as usize] as char).collect()
}

/// Quotes one command line argument the way Windows programs parse it.
pub fn quote(a: &str) -> String {
    let mut s = String::from("\"");
    let mut slashes = 0;
    for c in a.chars() {
        if c == '\\' { slashes += 1; continue; }
        s.extend(std::iter::repeat_n('\\', if c == '"' { slashes * 2 + 1 } else { slashes }));
        slashes = 0;
        s.push(c);
    }
    s.extend(std::iter::repeat_n('\\', slashes * 2));
    s.push('"');
    s
}

/// Attributes of every `<name ...>` element. Enough XML for the two small files we read.
fn elements(xml: &str, name: &str) -> Vec<HashMap<String, String>> {
    let mut out = vec![];
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        if let Some(c) = rest.strip_prefix("!--") { rest = c.find("-->").map(|e| &c[e + 3..]).unwrap_or(""); continue; }
        let tag_end = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(rest.len());
        let tag = &rest[..tag_end];
        if tag.rsplit(':').next() != Some(name) || tag.is_empty() { continue; }
        rest = &rest[tag_end..];
        let mut m = HashMap::new();
        loop {
            rest = rest.trim_start();
            if rest.is_empty() || rest.starts_with(['>', '/', '?']) { break; }
            let Some(eq) = rest.find('=') else { break };
            let k = rest[..eq].trim().to_string();
            let v = rest[eq + 1..].trim_start();
            let Some(q) = v.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
            let Some(end) = v[1..].find(q) else { break };
            m.insert(k, v[1..1 + end].replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"));
            rest = &v[end + 2..];
        }
        out.push(m);
    }
    out
}

pub fn ini(text: &str) -> HashMap<String, String> {
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| {
        let v = v.trim();
        let v = if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') { v[1..v.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\") } else { v.into() };
        (k.trim().to_lowercase(), v)
    }).collect()
}

impl Scan {
    fn oops(&mut self, what: impl std::fmt::Display, e: impl std::fmt::Display) { self.problems.push(format!("{what}: {e}")); }

    fn steam(&mut self) -> HashMap<String, (i64, i64)> {
        let Some(root) = steam_root() else { return HashMap::new() };
        let mut libs = vec![root.clone()];
        let lf = root.join("steamapps").join("libraryfolders.vdf");
        match read(&lf) {
            Ok(t) => if let Some(f) = Vdf::parse(&t).get("libraryfolders") {
                for v in f.kids.values() {
                    let Some(p) = v.value.as_deref().or(v.str("path")) else { continue }; // oldest format stored the path directly
                    if p.contains(':') || p.starts_with('\\') { let p = sys::map(p); if !libs.iter().any(|l| l.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) { libs.push(p); } }
                }
            },
            Err(e) if lf.exists() => self.oops("Steam folders", e), // the main folder still works
            _ => {}
        }
        let play = self.steam_times(&root);
        for lib in libs {
            let apps = lib.join("steamapps");
            for f in files(&apps) {
                let n = file_name(&f);
                if !n.starts_with("appmanifest_") || !n.ends_with(".acf") { continue; }
                match read(&f) { Ok(t) => if let Some(g) = steam_game(&t, &apps, &play, &root) { self.games.push(g) }, Err(e) => self.oops(n, e) }
            }
        }
        play
    }

    fn steam_times(&mut self, root: &Path) -> HashMap<String, (i64, i64)> {
        let mut out: HashMap<String, (i64, i64)> = HashMap::new();
        // A shared PC keeps every account that ever signed in. Only this one's hours belong on the shelf.
        // If nobody is signed in, fall back to every account, as before. The last account that used Steam
        // is not "signed in": that fallback is only for owned games.
        let signed_in = crate::owned::steam_signed_in();
        let users = match signed_in {
            Some(id) => {
                let u = root.join("userdata").join(id.to_string());
                if u.is_dir() { vec![u] } else { vec![] }
            }
            None => dirs(&root.join("userdata")),
        };
        for u in users {
            let f = u.join("config").join("localconfig.vdf");
            let Ok(t) = read(&f) else { continue };
            let v = Vdf::parse(&t);
            let Some(apps) = v.path(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]) else { continue };
            for (id, a) in &apps.kids {
                let e = out.entry(id.clone()).or_default();
                *e = if signed_in.is_some() { (a.num("LastPlayed"), a.num("Playtime")) } else { (e.0.max(a.num("LastPlayed")), e.1.max(a.num("Playtime"))) };
            }
        }
        out
    }

    fn epic(&mut self) {
        let dir = sys::folder(Folder::ProgramData).join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests");
        for f in files(&dir) {
            if f.extension().is_none_or(|e| e != "item") { continue; }
            let d: Value = match read(&f).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) { Ok(v) => v, Err(e) => { self.oops(format!("Epic {}", file_name(&f)), e); continue } };
            if let Some(g) = epic_game(&d) { self.games.push(g); }
        }
    }

    fn riot(&mut self) {
        let base = sys::folder(Folder::ProgramData).join("Riot Games");
        let Ok(t) = read(&base.join("RiotClientInstalls.json")) else { return };
        let d: Value = match serde_json::from_str(&t) { Ok(v) => v, Err(e) => return self.oops("Riot", e) };
        let Some(client) = ["rc_live", "rc_default"].iter().filter_map(|k| d[k].as_str()).map(|p| sys::map(&p.replace('/', "\\"))).find(|p| p.is_file()) else { return };
        let client = client.to_string_lossy().into_owned();
        for (folder, name, product, procs) in [
            ("valorant.live", "VALORANT", "valorant", vec!["VALORANT-Win64-Shipping", "VALORANT"]),
            ("league_of_legends.live", "League of Legends", "league_of_legends", vec!["League of Legends", "LeagueClientUx"]),
            ("bacon.live", "Legends of Runeterra", "bacon", vec!["LoR"]),
            ("lion.live", "2XKO", "lion", vec!["Lion-Win64-Shipping", "2XKO"]),
        ] {
            let Ok(y) = read(&base.join("Metadata").join(folder).join(format!("{folder}.product_settings.yaml"))) else { continue };
            let Some(p) = y.lines().find_map(|l| l.strip_prefix("product_install_full_path:")) else { continue };
            let dir = sys::map(&p.trim().trim_matches('"').replace('/', "\\"));
            // Riot keeps settings behind after an uninstall, so check the game is really there.
            if !not_empty(&dir) { continue; }
            self.games.push(Game {
                id: format!("riot:{product}"), name: name.into(), source: "Riot".into(), dir, own_time: true, processes: procs.into_iter().map(String::from).collect(),
                ways: vec![Way { args: format!("--launch-product={product} --launch-patchline=live"), ..way("riot", "Through Riot", client.clone()) }, way("riot-client", "Open the Riot Client first", client.clone())],
                ..Default::default()
            });
        }
    }

    fn xbox(&mut self) {
        let mut roots: Vec<PathBuf> = vec![];
        for d in sys::drives() {
            let mut add = |p: PathBuf| if !roots.iter().any(|r| r.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) { roots.push(p) };
            add(d.join("XboxGames"));
            // "RGBX", a count, then the folder name in UTF-16
            if let Ok(b) = fs::read(d.join(".GamingRoot")) {
                let w: Vec<u16> = b.get(8..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                let rel = String::from_utf16_lossy(&w);
                let rel = rel.trim_matches(['\\', '/']);
                if !rel.is_empty() { add(d.join(rel)); }
            }
        }
        for r in roots { for d in dirs(&r) { if let Some(g) = xbox_game(&d) { self.games.push(g); } } }
    }

    fn ubisoft(&mut self) {
        let k = r"SOFTWARE\Ubisoft\Launcher\Installs";
        for id in sys::reg_keys(Hive::Machine, k) {
            let Some(d) = sys::reg_str(Hive::Machine, &format!("{k}\\{id}"), "InstallDir").filter(|s| !s.is_empty()) else { continue };
            let dir = sys::map(d.replace('/', "\\").trim_end_matches('\\'));
            if d.to_lowercase().contains("steamapps") || !not_empty(&dir) { continue; } // already listed under Steam
            self.games.push(Game { id: format!("ubisoft:{id}"), name: clean(&file_name(&dir)), source: "Ubisoft".into(), ways: vec![way("ubisoft", "Through Ubisoft Connect", format!("uplay://launch/{id}/0"))], processes: programs_in(&dir), dir, own_time: true, ..Default::default() });
        }
    }

    fn gog(&mut self) {
        let k = r"SOFTWARE\GOG.com\Games";
        let galaxy = sys::reg_str(Hive::Machine, r"SOFTWARE\GOG.com\GalaxyClient\paths", "client").map(|p| sys::map(&p).join("GalaxyClient.exe")).filter(|p| p.is_file());
        for id in sys::reg_keys(Hive::Machine, k) {
            let v = |n: &str| sys::reg_str(Hive::Machine, &format!("{k}\\{id}"), n).filter(|s| !s.is_empty());
            if v("dependsOn").is_some() { continue; } // an add-on
            let (Some(name), Some(path)) = (v("gameName"), v("path")) else { continue };
            let dir = sys::map(path.trim_end_matches('\\'));
            let exe = v("exe").map(|e| sys::map(&e)).filter(|e| e.is_file());
            if !not_empty(&dir) || !id.chars().all(|c| c.is_ascii_digit()) { continue; }
            let mut ways = vec![];
            if let Some(e) = &exe { ways.push(Way { takes_args: true, ..way("gog", "Straight into the game", e.to_string_lossy().into_owned()) }); }
            if let Some(g) = &galaxy { ways.push(Way { args: format!("/command=runGame /gameId={id} /path={}", quote(&dir.to_string_lossy())), note: "Keeps cloud saves and achievements.".into(), ..way("gog-galaxy", "Through GOG Galaxy", g.to_string_lossy().into_owned()) }); }
            if ways.is_empty() { continue; }
            let mut processes: Vec<String> = exe.iter().map(|e| stem(&e.to_string_lossy())).collect();
            add_new(&mut processes, programs_in(&dir));
            self.games.push(Game { id: format!("gog:{id}"), name: clean(&name), source: "GOG".into(), dir, ways, processes, own_time: true, ..Default::default() });
        }
    }

    fn ea(&mut self) {
        for k in [r"SOFTWARE\EA Games", r"SOFTWARE\Electronic Arts", r"SOFTWARE\Origin Games"] {
            for id in sys::reg_keys(Hive::Machine, k) {
                let v = |n: &str| sys::reg_str(Hive::Machine, &format!("{k}\\{id}"), n).filter(|s| !s.is_empty());
                let Some(d) = v("Install Dir").or_else(|| v("InstallDir")) else { continue };
                let dir = sys::map(d.trim_end_matches('\\'));
                if d.to_lowercase().contains("steamapps") || !not_empty(&dir) { continue; }
                // Every EA game carries a small file saying what to run.
                let Ok(x) = read(&dir.join("__Installer").join("installerdata.xml")) else { continue };
                let Some(exe) = ea_program(&x).map(|e| dir.join(sys::rel(&e))).filter(|e| e.is_file()) else { continue };
                let name = clean(&v("DisplayName").unwrap_or_else(|| file_name(&dir)));
                let plain: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect(); // as before, so saved settings still match
                self.games.push(Game { id: format!("ea:{plain}"), name, source: "EA".into(), ways: vec![Way { takes_args: true, note: "Opens the EA app first if it needs to.".into(), ..way("ea", "Through EA", exe.to_string_lossy().into_owned()) }], processes: vec![stem(&exe.to_string_lossy())], dir, own_time: true, ..Default::default() });
            }
        }
    }

    fn battle_net(&mut self) {
        let k = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        let v = |id: &str, n: &str| sys::reg_str(Hive::Machine, &format!("{k}\\{id}"), n).filter(|s| !s.is_empty());
        let Some(app) = v("Battle.net", "InstallLocation").map(|d| sys::map(&d).join("Battle.net.exe")).filter(|p| p.is_file()) else { return };
        let app = app.to_string_lossy().into_owned();
        for (name, code, proc) in [("Overwatch", "Pro", "Overwatch"), ("Hearthstone", "WTCG", "Hearthstone"), ("Heroes of the Storm", "Hero", "HeroesOfTheStorm_x64"), ("StarCraft II", "S2", "SC2_x64"), ("StarCraft", "S1", "StarCraft"), ("Diablo III", "D3", "Diablo III64"),
            ("Diablo IV", "Fen", "Diablo IV"), ("Diablo II Resurrected", "OSI", "D2R"), ("Warcraft III", "W3", "Warcraft III"), ("World of Warcraft", "WoW", "Wow")] {
            let Some(dir) = v(name, "InstallLocation").map(|d| sys::map(d.trim_end_matches('\\'))).filter(|d| not_empty(d)) else { continue };
            self.games.push(Game { id: format!("bnet:{code}"), name: name.into(), source: "Battle.net".into(), dir, own_time: true, processes: vec![proc.into()],
                ways: vec![Way { args: format!("--exec=\"launch {code}\""), ..way("bnet", "Through Battle.net", app.clone()) }, way("bnet-open", "Open Battle.net first", app.clone())], ..Default::default() });
        }
    }

    fn rockstar(&mut self) {
        for (k, name, exe, proc, art) in [("Grand Theft Auto V", "Grand Theft Auto V", "PlayGTAV.exe", "GTA5", "271590"), ("GTAV Enhanced", "Grand Theft Auto V Enhanced", "PlayGTAV.exe", "GTA5_Enhanced", "3240220"), ("Red Dead Redemption 2", "Red Dead Redemption 2", "RDR2.exe", "RDR2", "1174180")] {
            let Some(d) = sys::reg_str(Hive::Machine, &format!(r"SOFTWARE\Rockstar Games\{k}"), "InstallFolder").filter(|s| !s.is_empty()) else { continue };
            let dir = sys::map(&d);
            let e = dir.join(exe);
            if d.to_lowercase().contains("steamapps") || !e.is_file() { continue; }
            self.games.push(Game { id: format!("rockstar:{k}"), name: name.into(), source: "Rockstar".into(), ways: vec![Way { takes_args: true, ..way("rockstar", "Through Rockstar", e.to_string_lossy().into_owned()) }], dir, own_time: true, steam_art: Some(art.into()), processes: vec![proc.into()], ..Default::default() });
        }
    }

    fn prism(&mut self) {
        let data = sys::folder(Folder::AppData).join("PrismLauncher");
        let mut inst = data.join("instances");
        if let Some(w) = read(&data.join("prismlauncher.cfg")).ok().and_then(|t| ini(&t).remove("instancedir")).filter(|w| !w.is_empty()) {
            inst = if w.contains(':') || w.starts_with('/') { sys::map(&w.replace('/', "\\")) } else { data.join(w) };
        }
        let Some(exe) = [sys::folder(Folder::LocalAppData).join("Programs"), sys::folder(Folder::ProgramFiles)].iter().map(|d| d.join("PrismLauncher").join("prismlauncher.exe")).find(|p| p.is_file()) else { return };
        let exe = exe.to_string_lossy().into_owned();
        for dir in dirs(&inst) {
            let Ok(t) = read(&dir.join("instance.cfg")) else { continue };
            let c = ini(&t);
            let n = |k: &str| c.get(k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let (last, secs, id) = (n("lastlaunchtime") / 1000, n("totaltimeplayed"), file_name(&dir));
            self.games.push(Game {
                id: format!("prism:{id}"), name: clean(c.get("name").filter(|s| !s.is_empty()).unwrap_or(&id)), source: "Minecraft".into(), last, seconds: secs,
                quiet: true, inside: true,
                ways: vec![
                    Way { args: format!("--launch {}", quote(&id)), note: "Prism starts this instance without showing its window first.".into(), ..way("prism", "Straight into the game", exe.clone()) },
                    Way { note: "To change mods or settings before playing.".into(), ..way("prism-open", "Open Prism Launcher", exe.clone()) },
                ],
                dir, processes: vec!["javaw".into()], ..Default::default()
            });
        }
    }

    fn shortcuts(&mut self, list: &[PathBuf]) {
        for f in list {
            let (name, art, procs): (&str, Option<&str>, Vec<&str>) = match f.file_stem().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
                "roblox player" => ("Roblox", None, vec!["RobloxPlayerBeta"]),
                "fivem" => ("FiveM", Some("271590"), vec!["FiveM*"]),
                "redm" => ("RedM", Some("1174180"), vec!["RedM*"]),
                "osu!" => ("osu!", None, vec!["osu!"]),
                "prism launcher" => ("Prism Launcher", None, vec![]),
                _ => continue,
            };
            self.games.push(Game { id: format!("app:{}", name.to_lowercase()), name: name.into(), source: "PC".into(), ways: vec![way("shortcut", &format!("Start {name}"), f.to_string_lossy().into_owned())],
                own_time: true, steam_art: art.map(String::from), quiet: name == "Prism Launcher", processes: procs.into_iter().map(String::from).collect(), ..Default::default() });
        }
    }
}

/// The first real program in EA's installer file. Paths look like `[HKEY_LOCAL_MACHINE\...\Install Dir]Game.exe`.
fn ea_program(xml: &str) -> Option<String> {
    for part in xml.split("<launcher").skip(1) {
        let part = part.split("</launcher>").next()?;
        let tag = |t: &str| part.split(&format!("<{t}>")).nth(1).and_then(|r| r.split("</").next()).unwrap_or("").trim().to_string();
        if tag("trial") == "1" { continue; }
        let p = tag("filePath");
        let p = p.rsplit(']').next().unwrap_or("").trim_start_matches(['\\', '/']).to_string();
        if p.to_lowercase().ends_with(".exe") && !p.contains("..") && !p.contains(':') { return Some(p); }
    }
    None
}

fn steam_game(text: &str, apps: &Path, play: &HashMap<String, (i64, i64)>, root: &Path) -> Option<Game> {
    let v = Vdf::parse(text);
    let m = v.get("AppState")?;
    let id = m.str("appid").filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_digit()))?.to_string();
    let flags = m.num("StateFlags");
    let dir = apps.join("common").join(m.str("installdir").unwrap_or(""));
    // 4 = installed. Mid-update that can drop away while 2 (update needed) stays, so look for the files too.
    if flags & 4 == 0 && !(flags & 2 != 0 && m.num("SizeOnDisk") > 0 && dir.is_dir()) { return None; }
    let name = clean(m.str("name").unwrap_or(""));
    let (last, mins) = play.get(&id).copied().unwrap_or_default();
    Some(Game {
        id: format!("steam:{id}"), source: "Steam".into(), app_ids: vec![id.clone()], dir, last: last.max(m.num("LastPlayed")), seconds: mins * 60,
        update: flags & 2 != 0, quiet: not_a_game(&name), steam_art: Some(id.clone()), name,
        ways: vec![
            Way { takes_args: true, args_via: Some((root.join("steam.exe").to_string_lossy().into_owned(), format!("-applaunch {id}"))), ..way("steam", "Through Steam", format!("steam://rungameid/{id}")) },
            Way { note: "Steam asks about VR, DirectX and so on, if the game has a choice.".into(), ..way("steam-ask", "Through Steam, with its options", format!("steam://launch/{id}/dialog")) },
        ],
        ..Default::default()
    })
}

fn epic_game(d: &Value) -> Option<Game> {
    let s = |k: &str| d[k].as_str().unwrap_or("");
    let (app, dir, main) = (s("AppName"), s("InstallLocation"), s("MainGameAppName"));
    if app.is_empty() || dir.is_empty() || d["bIsIncompleteInstall"] == true || !main.is_empty() && main != app { return None; }
    let cats: Vec<&str> = d["AppCategories"].as_array().map(|a| a.iter().filter_map(|c| c.as_str()).collect()).unwrap_or_default();
    if !cats.contains(&"games") && cats.iter().any(|c| ["addons", "plugins", "engines", "digitalextras"].iter().any(|x| c.starts_with(x))) { return None; }
    let dir = sys::map(dir);
    if !dir.is_dir() { return None; }
    let name = clean(s("DisplayName"));
    let full = if s("CatalogNamespace").is_empty() || s("CatalogItemId").is_empty() { app.to_string() } else { format!("{}%3A{}%3A{app}", s("CatalogNamespace"), s("CatalogItemId")) };
    let mut procs = match name.as_str() { "Fortnite" => vec!["FortniteClient-Win64-Shipping".into(), "FortniteLauncher".into()], "Rocket League" => vec!["RocketLeague".into()], _ if s("LaunchExecutable").is_empty() => vec![], _ => vec![stem(s("LaunchExecutable"))] };
    // That can be a small launcher, so the game itself is looked for too.
    if name != "Fortnite" { add_new(&mut procs, programs_in(&dir)); }
    Some(Game { id: format!("epic:{app}"), source: "Epic Games".into(), dir, own_time: true, steam_art: art_by_name(&name), name, processes: procs,
        ways: vec![way("epic", "Through Epic Games", format!("com.epicgames.launcher://apps/{full}?action=launch&silent=true"))], ..Default::default() })
}

fn xbox_game(dir: &Path) -> Option<Game> {
    let content = dir.join("Content");
    let config = files(&content).into_iter().find(|f| file_name(f).eq_ignore_ascii_case("MicrosoftGame.config")).and_then(|f| read(&f).ok()).unwrap_or_default();
    let appx = files(&content).into_iter().find(|f| file_name(f).eq_ignore_ascii_case("appxmanifest.xml")).and_then(|f| read(&f).ok()).unwrap_or_default();
    let attr = |x: &str, e: &str, a: &str| elements(x, e).into_iter().find_map(|mut m| m.remove(a)).filter(|v| !v.is_empty());
    // Console builds can be listed beside the PC one.
    let mut exes: Vec<_> = elements(&config, "Executable").into_iter().filter(|e| e.get("IsDevOnly").map(|v| v.to_lowercase()) != Some("true".into())).collect();
    exes.sort_by_key(|e| match e.get("TargetDeviceFamily").map(String::as_str) { Some("PC") => 0, None | Some("") => 1, _ => 2 });
    let exe = exes.first().and_then(|e| e.get("Name").cloned()).unwrap_or_default();
    // The appx file is what Windows actually registered, so it wins.
    let id_name = attr(&appx, "Identity", "Name").or_else(|| attr(&config, "Identity", "Name"))?;
    let publisher = attr(&appx, "Identity", "Publisher").or_else(|| attr(&config, "Identity", "Publisher"))?;
    let app = attr(&appx, "Application", "Id").or_else(|| exes.first().and_then(|e| e.get("Id").cloned())).filter(|s| !s.is_empty()).unwrap_or("Game".into());
    let display = attr(&config, "ShellVisuals", "DefaultDisplayName").filter(|d| !d.to_lowercase().starts_with("ms-resource")).unwrap_or_else(|| file_name(dir).replace("- ", ": "));
    let mut name = clean(&display);
    for t in [" (Game Preview)", " (PC)", " (Windows)"] { if let Some(n) = name.strip_suffix(t) { name = n.into(); } }
    let mc = name.starts_with("Minecraft");
    let mut processes = if exe.is_empty() { vec![] } else { vec![stem(&exe)] };
    if mc { processes.push("javaw".into()); } // its launcher closes once the game is up; after that it's just Java
    let family = format!("{id_name}_{}", publisher_id(&publisher));
    Some(Game { id: format!("xbox:{family}"), source: "Xbox".into(), dir: content, own_time: true, steam_art: art_by_name(&name), name, processes,
        ways: vec![way("xbox", if mc { "Minecraft Launcher" } else { "Through Xbox" }, format!(r"shell:AppsFolder\{family}!{app}"))], ..Default::default() })
}
