//! Games you own but haven't installed, read from the lists Steam and Epic already keep on this PC.
use crate::scan::{clean, not_a_game, read_bytes, Game, Way};
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, path::Path};

/// Reads little-endian numbers and never runs off the end.
struct Bytes<'a> { b: &'a [u8], p: usize }
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let r = self.b.get(self.p..self.p.checked_add(n)?)?; self.p += n; Some(r) }
    fn u8(&mut self) -> Option<u8> { Some(self.take(1)?[0]) }
    fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn text(&mut self) -> Option<String> { let n = self.b.get(self.p..)?.iter().position(|c| *c == 0)?; let s = String::from_utf8_lossy(self.take(n)?).into_owned(); self.p += 1; Some(s) }
}
enum Node { Tree(Vec<(String, Node)>), Text(String), Num(u32), Other }
impl Node {
    fn get(&self, k: &str) -> Option<&Node> { if let Node::Tree(t) = self { t.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| &x.1) } else { None } }
    fn str(&self, k: &str) -> &str { if let Some(Node::Text(s)) = self.get(k) { s } else { "" } }
}
/// Valve's binary tree. Names are either written out, or numbers into a list of names.
fn tree(b: &mut Bytes, names: Option<&[String]>, deep: u32) -> Option<Node> {
    if deep > 40 { return None; }
    let mut out = vec![];
    loop {
        let kind = b.u8()?;
        if kind == 8 { return Some(Node::Tree(out)); }
        let name = match names { Some(n) => n.get(b.u32()? as usize)?.clone(), None => b.text()? };
        let v = match kind { 0 => tree(b, names, deep + 1)?, 1 => Node::Text(b.text()?), 2 => Node::Num(b.u32()?), 3 | 4 | 6 => { b.take(4)?; Node::Other } 7 | 10 => { b.take(8)?; Node::Other } _ => return None };
        out.push((name, v));
    }
}

/// What's in each package Steam has come across on this PC. That covers every account that ever signed in here and
/// packages nobody has, so it says nothing about who owns what.
pub fn steam_packages(b: &[u8]) -> Option<HashMap<u32, Vec<u32>>> {
    let mut b = Bytes { b, p: 0 };
    if b.u32()? != 0x0656_5528 { return None; }
    b.u32()?;
    let mut out = HashMap::new();
    loop {
        let id = b.u32()?;
        if id == u32::MAX { return Some(out); }
        b.take(20 + 4 + 8)?;
        let t = tree(&mut b, None, 0)?;
        if id == 0 { continue; } // what every account has: tools and test apps
        let inner = if let (None, Node::Tree(k)) = (t.get("appids"), &t) { k.first().map(|x| &x.1).unwrap_or(&t) } else { &t };
        if let Some(Node::Tree(a)) = inner.get("appids") { out.insert(id, a.iter().filter_map(|x| if let Node::Num(n) = x.1 { Some(n) } else { None }).collect()); }
    }
}

/// Steam scrambles an account's own license list with a run of numbers that starts from the account's number.
/// Doing it twice gives back the original.
pub fn unscramble(b: &[u8], account: u32) -> Vec<u8> {
    let step = |n: i64| { let k = n / 127_773; let r = 16_807 * (n - k * 127_773) - 2_836 * k; if r < 0 { r + 0x7fff_ffff } else { r } };
    let mut n = (account as i32 as i64).abs().max(1);
    let mut pool = [0i64; 32];
    for j in (0..40).rev() { n = step(n); if j < 32 { pool[j] = n; } }
    let mut last = pool[0];
    let mut next = || { n = step(n); let j = (last / (1 + 0x7fff_fffe / 32)) as usize; last = pool[j]; pool[j] = n; last };
    const SPAN: i64 = 95;
    b.iter().map(|c| { let r = loop { let r = next(); if r <= 0x7fff_ffff - 0x8000_0000 % SPAN { break r; } }; c ^ (32 + r % SPAN) as u8 }).collect()
}

/// One field of the message format Steam uses.
enum Field<'a> { Num(u64), Part(&'a [u8]), Other }
fn field<'a>(b: &mut Bytes<'a>) -> Option<(u64, Field<'a>)> {
    fn num(b: &mut Bytes) -> Option<u64> { let mut v = 0; for s in (0..70).step_by(7) { let c = b.u8()?; v |= ((c & 127) as u64).checked_shl(s).unwrap_or(0); if c < 128 { return Some(v); } } None }
    let t = num(b)?;
    let v = match t & 7 { 0 => Field::Num(num(b)?), 1 => { b.take(8)?; Field::Other } 2 => { let n = num(b)? as usize; Field::Part(b.take(n)?) } 5 => { b.take(4)?; Field::Other } _ => return None };
    Some((t >> 3, v))
}
/// The packages this account really has: its own, and not run out. None if the list can't be read, or is someone else's.
pub fn steam_licenses(b: &[u8], account: u32) -> Option<HashSet<u32>> {
    let plain = unscramble(b, account);
    let list = plain.get(..plain.len().checked_sub(4)?)?; // the last four are a checksum
    let mut b = Bytes { b: list, p: 0 };
    let (mut out, mut fine) = (HashSet::new(), false);
    while b.p < list.len() {
        match field(&mut b)? {
            (1, Field::Num(r)) => fine = r == 1,
            (2, Field::Part(l)) => {
                let (mut package, mut flags, mut owner) = (0, 0, account as u64);
                let mut l = Bytes { b: l, p: 0 };
                while l.p < l.b.len() { match field(&mut l)? { (1, Field::Num(n)) => package = n as u32, (7, Field::Num(n)) => flags = n, (12, Field::Num(n)) => owner = n, _ => {} } }
                // Pending, run out, cancelled by you, by Steam or by a fraud check, or never activated.
                if flags & (0x4 | 0x8 | 0x10 | 0x20 | 0x400 | 0x800) == 0 && owner == account as u64 { out.insert(package); }
            }
            _ => {}
        }
    }
    fine.then_some(out)
}
/// The account signed in to Steam right now. None if Steam is closed or signed out.
pub(crate) fn steam_signed_in() -> Option<u32> {
    crate::sys::reg_str(crate::sys::Hive::User, r"Software\Valve\Steam\ActiveProcess", "ActiveUser").and_then(|s| s.parse::<u32>().ok()).filter(|n| *n != 0)
}
/// The account signed in to Steam, or the last one that was.
pub(crate) fn steam_account(root: &Path) -> Option<u32> {
    steam_signed_in().or_else(|| {
        let v = crate::vdf::Vdf::parse(&String::from_utf8_lossy(&read_bytes(&root.join("config").join("loginusers.vdf")).ok()?));
        let id = v.get("users")?.kids.iter().find(|u| u.1.num("MostRecent") == 1)?.0.parse::<u64>().ok()?;
        Some(id as u32) // the lower half of the long number is the account
    })
}
/// Every app the signed-in account can install. Nothing at all rather than a guess if Steam's list can't be read.
pub fn steam_mine(root: &Path) -> Option<HashSet<u32>> {
    let account = steam_account(root)?;
    let have = steam_licenses(&read_bytes(&root.join("userdata").join(account.to_string()).join("config").join("licensecache")).ok()?, account)?;
    let packages = steam_packages(&read_bytes(&root.join("appcache").join("packageinfo.vdf")).ok()?)?;
    Some(packages.into_iter().filter(|p| have.contains(&p.0)).flat_map(|p| p.1).collect())
}

/// Name and kind of each app in one of Steam's app info files.
pub fn steam_apps(data: &[u8]) -> Option<Vec<(u32, String, String)>> {
    let mut b = Bytes { b: data, p: 0 };
    if b.u32()? != 0x0756_442A { return None; }
    b.take(12)?;
    let (count, names_at, names, names_len) = (b.u32()?, b.u32()? as usize, b.u32()?, b.u32()? as usize);
    if count == 0 { return Some(vec![]); }
    let names_at = names_at.checked_add(44)?; // counted from the end of the header
    let mut n = Bytes { b: data.get(..names_at.checked_add(names_len)?)?, p: names_at };
    let list: Vec<String> = (0..names).map_while(|_| n.text()).collect();
    let mut out = vec![];
    for i in 0..count as usize {
        let mut e = Bytes { b: data, p: 44 + i * 80 };
        let (id, at, len) = (e.u32()?, e.u32()? as usize, e.u32()? as usize);
        let start = names_at + names_len + at;
        let Some(chunk) = data.get(start..start.saturating_add(len)) else { continue };
        let Some(t) = tree(&mut Bytes { b: chunk, p: 20 }, Some(&list), 0) else { continue };
        let Some(c) = t.get("appinfo").and_then(|a| a.get("common")) else { continue };
        out.push((id, c.str("name").to_string(), c.str("type").to_lowercase()));
    }
    Some(out)
}

pub fn steam(root: &Path, play: &HashMap<String, (i64, i64)>) -> Vec<Game> {
    let cache = root.join("appcache");
    let Some(mine) = steam_mine(root) else { crate::log("steam licenses", "couldn't be read, so games that aren't installed are left out"); return vec![] };
    let mut out = vec![];
    for f in crate::scan::files(&cache.join("appinfo")) {
        for (id, name, kind) in read_bytes(&f).ok().and_then(|b| steam_apps(&b)).unwrap_or_default() {
            let name = clean(&name);
            if !mine.contains(&id) || kind != "game" || name.is_empty() || not_a_game(&name) || ["test server", "playtest", "public test"].iter().any(|t| name.to_lowercase().contains(t)) { continue; }
            let id = id.to_string();
            let (last, mins) = play.get(&id).copied().unwrap_or_default();
            out.push(Game { id: format!("steam:{id}"), source: "Steam".into(), app_ids: vec![id.clone()], last, seconds: mins * 60, steam_art: Some(id.clone()), name, owned: true,
                ways: vec![Way { id: "get-steam".into(), label: "Install with Steam".into(), target: format!("steam://store/{id}"), ..Default::default() }], ..Default::default() });
        }
    }
    out
}

/// The names written in one of Epic's ownership files, or None if it isn't this account's.
pub fn epic_names(b: &[u8], account: &str) -> Option<HashSet<String>> {
    let (mut out, mut p) = (HashSet::new(), 0);
    while let Some(n) = b.get(p..p + 4) {
        // Each one is its length, the text, and a zero. What lies between them isn't needed.
        let n = u32::from_le_bytes(n.try_into().ok()?) as usize;
        match b.get(p + 4..(p + 4).saturating_add(n)).filter(|_| (2..=200).contains(&n)).and_then(|t| t.strip_suffix(&[0])).filter(|t| t.iter().all(|c| (32..127).contains(c))) {
            Some(t) => { out.insert(String::from_utf8_lossy(t).into_owned()); p += 4 + n; }
            None => p += 1,
        }
    }
    (!account.is_empty() && out.contains(account)).then_some(out)
}
/// What the account signed in to Epic owns, by Epic's names for its apps. Nothing rather than a guess if that can't be read.
pub fn epic_mine() -> HashSet<String> {
    let read = || {
        let account = crate::sys::reg_str(crate::sys::Hive::User, r"Software\Epic Games\Unreal Engine\Identifiers", "AccountId").filter(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric()))?;
        epic_names(&read_bytes(&crate::sys::folder(crate::sys::Folder::LocalAppData).join("EpicGamesLauncher").join("Saved").join("Data").join(format!("OC_{account}.dat"))).ok()?, &account)
    };
    read().unwrap_or_default()
}

/// Every game in Epic's catalog on this PC. That covers every account that ever signed in here, so being in it doesn't
/// make a game yours: see `epic_mine`.
pub fn epic(list: &Value) -> Vec<Game> {
    let mut out = vec![];
    for x in list.as_array().into_iter().flatten() {
        let s = |k: &str| x[k].as_str().unwrap_or("");
        let cats: Vec<&str> = x["categories"].as_array().into_iter().flatten().filter_map(|c| c["path"].as_str()).collect();
        let Some(app) = x["releaseInfo"].as_array().and_then(|r| r.first()).and_then(|r| r["appId"].as_str()).filter(|a| !a.is_empty()) else { continue };
        // Epic writes ? where a trademark sign or curly quote should be.
        let t: Vec<char> = s("title").chars().collect();
        let name = clean(&t.iter().enumerate().filter_map(|(i, c)| if *c != '?' { Some(*c) } else { (t.get(i + 1) == Some(&'s')).then_some('\'') }).collect::<String>());
        let l = name.to_lowercase();
        if !cats.contains(&"games") || cats.iter().any(|c| ["addons", "digitalextras", "software", "engines", "hidden"].iter().any(|x| c.starts_with(x))) || not_a_game(&name) || l.contains("art book") || l.contains("artbook") || l.ends_with("wallpaper") || name.is_empty() { continue; }
        let pic = |kinds: &[&str]| kinds.iter().find_map(|k| x["keyImages"].as_array()?.iter().find(|i| i["type"] == **k)?["url"].as_str()).filter(|u| u.starts_with("https://")).map(String::from);
        out.push(Game { id: format!("epic:{app}"), source: "Epic Games".into(), owned: true, own_time: true, tall_url: pic(&["DieselGameBoxTall", "OfferImageTall"]), wide_url: pic(&["DieselGameBox", "OfferImageWide"]),
            ways: vec![Way { id: "get-epic".into(), label: "Install with Epic Games".into(), target: crate::shop::epic_search(&name), args: s("namespace").into(), ..Default::default() }], name, ..Default::default() });
    }
    out
}

/// Epic keeps its list as JSON wrapped in base64.
pub fn unwrap64(b: &[u8]) -> Vec<u8> {
    let (mut out, mut hold, mut bits) = (Vec::with_capacity(b.len() * 3 / 4), 0u32, 0);
    for c in b {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue } as u32;
        hold = hold << 6 | v; bits += 6;
        if bits >= 8 { bits -= 8; out.push((hold >> bits) as u8); hold &= (1 << bits) - 1; }
    }
    out
}
