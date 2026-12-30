//! What's in the stores right now. Looks only: buying always happens in Steam or Epic itself.
use crate::{art::{hash, Art}, engine::{Item, Kind}, sys};
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, time::{Duration, SystemTime}};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Stage { #[default] Fresh, Loading, Ready, Offline }
/// Rows of store games. `rows` holds each row's title and how many of `items` are in it.
/// `blurbs` is what Epic's list already says about its games, by id.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Shop { pub term: String, pub stage: Stage, pub rows: Vec<(String, usize)>, pub items: Vec<Item>, pub pictures: Vec<String>, pub blurbs: HashMap<String, String> }

/// One store game's page, as far as it has arrived. `shots` are screenshots already on disk.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Detail { pub blurb: String, pub genres: String, pub date: String, pub by: String, pub shots: Vec<PathBuf>, pub done: bool, pub failed: bool }

const STEAM: &str = "https://store.steampowered.com/api";
const EPIC: &str = "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US";

pub fn dir() -> PathBuf { crate::data_dir().join("shop") }
/// A number never used before, so two lookups can't share a file.
fn once() -> u32 { static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }
fn get(url: &str) -> Option<Value> {
    let f = dir().join(format!("{:08x}-{}.json.tmp", hash(url), once()));
    let r = sys::download(url, &f).ok().and_then(|_| fs::read_to_string(&f).ok()).and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok());
    let _ = fs::remove_file(&f);
    r
}
pub fn money(cents: i64, currency: &str) -> String {
    if cents <= 0 { return "Free".into(); }
    // Steam always sends hundredths. Yen, won and a few others are whole units, so 198000 is 1980, not 1980.00.
    let n = if whole(currency) { format!("{}", cents / 100) } else { format!("{}.{:02}", cents / 100, cents % 100) };
    match currency { "USD" | "" => format!("${n}"), "GBP" => format!("\u{a3}{n}"), "EUR" => format!("{n}\u{20ac}"), c => format!("{n} {c}") }
}
/// Currencies Steam itself writes without a fractional part.
fn whole(currency: &str) -> bool {
    matches!(currency, "CLP" | "COP" | "CRC" | "IDR" | "INR" | "JPY" | "KRW" | "KZT" | "TWD" | "UAH" | "UYU" | "VND")
}
fn picture(url: &str) -> Option<PathBuf> { (!url.is_empty()).then(|| dir().join(format!("{:08x}.jpg", hash(url)))) }
/// Only the stores' own picture servers.
fn trusted(url: &str) -> bool { url.split('|').all(server) }
fn server(url: &str) -> bool { url.strip_prefix("app:").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())) || url.strip_prefix("https://").and_then(|u| u.split('/').next()).is_some_and(|h| h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') && [".steamstatic.com", ".epicgames.com", ".akamaihd.net", ".unrealengine.com"].iter().any(|t| h.ends_with(t))) }

fn steam_item(v: &Value, seen: &mut Vec<String>) -> Option<(Item, String)> {
    let id = v["id"].as_i64().filter(|i| *i > 0)?;
    let name = crate::scan::clean(v["name"].as_str()?);
    if name.is_empty() || crate::scan::not_a_game(&name) || ["Steam Deck", "Steam Controller", "Steam Machine", "Steam Frame", "Valve Index"].iter().any(|h| name.starts_with(h)) || v["type"].as_i64().unwrap_or(0) != 0 { return None; }
    let sid = format!("store:steam:{id}");
    if seen.contains(&sid) { return None; }
    seen.push(sid.clone());
    // Lists and search name the same things differently.
    let p = &v["price"];
    let cur = v["currency"].as_str().or(p["currency"].as_str()).unwrap_or("USD");
    let now = v["final_price"].as_i64().or(p["final"].as_i64());
    let was = v["original_price"].as_i64().or(p["initial"].as_i64()).unwrap_or(0);
    let off = v["discount_percent"].as_i64().filter(|d| *d > 0).unwrap_or_else(|| match now { Some(n) if was > n && was > 0 => (was - n) * 100 / was, _ => 0 });
    // Search leaves the price out for free games and for ones not out yet, so don't claim either.
    let price = now.map(|n| money(n, cur)).unwrap_or_else(|| "See price".into());
    let url = ["large_capsule_image", "header_image", "tiny_image"].iter().find_map(|k| v[*k].as_str()).unwrap_or("");
    // Search only gives a tiny picture. Most games also have big ones at fixed addresses, so those are tried first:
    // the large capsule (616 by 353) that the store's own front page uses, then the header.
    let base = format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{id}");
    let url = if v["tiny_image"].is_string() { format!("{base}/capsule_616x353.jpg|{base}/header.jpg|app:{id}|{url}") } else { url.into() };
    Some((Item { id: sid, name, source: "Steam".into(), price, was: if off > 0 { money(was, cur) } else { String::new() }, off, kind: Kind::Store, art: Art::default(), ..Default::default() }, url))
}

fn epic_items(v: &Value, blurbs: &mut HashMap<String, String>) -> Vec<(Item, String)> {
    let mut out = vec![];
    for x in v["data"]["Catalog"]["searchStore"]["elements"].as_array().into_iter().flatten() {
        let free = |k: &str| x["promotions"][k].as_array().into_iter().flatten().flat_map(|o| o["promotionalOffers"].as_array().into_iter().flatten()).find(|o| o["discountSetting"]["discountPercentage"] == 0);
        let now = free("promotionalOffers");
        let next = free("upcomingPromotionalOffers");
        let Some(name) = x["title"].as_str().map(crate::scan::clean).filter(|n| !n.is_empty()) else { continue };
        let day = |o: &Value, k: &str| o[k].as_str().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).map(|d| d.with_timezone(&chrono::Local).format("%B %-d").to_string());
        let was = x["price"]["totalPrice"]["originalPrice"].as_i64().unwrap_or(0);
        let (price, when) = match (now, next) {
            (Some(o), _) => ("Free".to_string(), day(o, "endDate").map(|d| format!("until {d}"))),
            (None, Some(o)) => ("Soon".to_string(), day(o, "startDate").map(|d| format!("Free from {d}"))),
            _ => continue,
        };
        let slug = x["offerMappings"].as_array().and_then(|m| m.first()).and_then(|m| m["pageSlug"].as_str()).or_else(|| x["catalogNs"]["mappings"].as_array().and_then(|m| m.first()).and_then(|m| m["pageSlug"].as_str())).or(x["productSlug"].as_str()).unwrap_or("").trim_end_matches("/home");
        // Next week's surprise has no page yet.
        let slug = if !slug.is_empty() && slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { slug } else { "free-games" };
        let pic = ["OfferImageWide", "DieselStoreFrontWide", "featuredMedia", "OfferImageTall", "Thumbnail", "VaultClosed"].iter().find_map(|k| x["keyImages"].as_array()?.iter().find(|i| i["type"] == **k)?["url"].as_str()).unwrap_or("");
        let mut id = format!("store:epic:{slug}:{:06x}", hash(&name) & 0xffffff);
        while out.iter().any(|(i, _): &(Item, String)| i.id == id) { id.push('x'); }
        if let Some(d) = x["description"].as_str().map(text).filter(|d| !d.is_empty() && *d != name) { blurbs.insert(id.clone(), d); }
        out.push((Item { id, name, source: "Epic Games".into(), price, was: if was > 0 && x["price"]["totalPrice"]["currencyCode"].as_str().is_none_or(|c| c == "USD") { money(was, "USD") } else { String::new() }, note: when.unwrap_or_default(), kind: Kind::Store, ..Default::default() }, pic.into()));
    }
    out.sort_by_key(|x| x.0.price != "Free");
    out
}

/// Names compared the same way the library does, so a store game is "Yours" whichever store you have it from.
pub fn plain_name(n: &str) -> String { crate::scan::key(n) }

/// Store text comes with a little HTML in it. This keeps the words.
pub fn text(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() { match c { '<' => tag = true, '>' if tag => { tag = false; out.push(' '); } _ if !tag => out.push(c), _ => {} } }
    let out = out.replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words on a Steam store page, and where its screenshots are.
pub fn steam_detail(d: &Value) -> (Detail, Vec<String>) {
    let list = |k: &str, f: &str| d[k].as_array().into_iter().flatten().filter_map(|x| if f.is_empty() { x.as_str() } else { x[f].as_str() }).map(text).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    let genres = list("genres", "description");
    let date = d["release_date"]["date"].as_str().map(text).filter(|s| !s.is_empty()).map(|s| if d["release_date"]["coming_soon"] == true { format!("Coming {s}") } else { format!("Out {s}") }).unwrap_or_default();
    let shots = d["screenshots"].as_array().into_iter().flatten().filter_map(|s| s["path_full"].as_str()).filter(|u| server(u)).map(String::from).take(6).collect();
    (Detail { blurb: d["short_description"].as_str().map(text).unwrap_or_default(), genres: genres.into_iter().take(3).collect::<Vec<_>>().join(", "), date, by: list("developers", "").into_iter().next().unwrap_or_default(), ..Default::default() }, shots)
}

/// Fetches one store page, handing over the words first and then again once the screenshots are in.
pub fn detail(id: &str, blurb: Option<String>, art: Option<PathBuf>, cc: &str, got: impl Fn(Detail)) {
    let _ = fs::create_dir_all(dir());
    let Some(app) = id.strip_prefix("store:steam:").filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) else {
        // Epic's list has already said all there is to say.
        return got(Detail { blurb: blurb.unwrap_or_default(), shots: art.into_iter().collect(), done: true, ..Default::default() });
    };
    // A page doesn't change much in a day, so a copy is kept for that long.
    let keep = dir().join(format!("page-{app}-{cc}.json"));
    let young = fs::metadata(&keep).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d < Duration::from_secs(86400));
    let read = |f: &Path| fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok());
    let v = if young { read(&keep) } else { None }.or_else(|| {
        let tmp = keep.with_extension(format!("{}.tmp", once()));
        let v = sys::download(&format!("{STEAM}/appdetails?appids={app}&cc={cc}&l=english"), &tmp).ok().and_then(|_| read(&tmp)).filter(|v| v[app]["success"] == true);
        if v.is_some() { let _ = fs::rename(&tmp, &keep); } else { let _ = fs::remove_file(&tmp); }
        v
    });
    // An old copy beats none.
    let Some(v) = v.or_else(|| read(&keep)) else { return got(Detail { failed: true, done: true, ..Default::default() }) };
    let (mut d, urls) = steam_detail(&v[app]["data"]);
    let on_disk = |urls: &[String]| urls.iter().filter_map(|u| picture(u)).filter(|p| p.is_file()).collect::<Vec<_>>();
    d.shots = on_disk(&urls);
    if d.shots.len() < urls.len() {
        got(d.clone());
        std::thread::scope(|s| for u in &urls { if let Some(to) = picture(u).filter(|p| !p.is_file()) { s.spawn(move || fetch_picture(u, &to)); } });
        d.shots = on_disk(&urls);
    }
    d.done = true;
    got(d);
}

/// Steam's number for a game with exactly this name. Empty if it hasn't got it, None if Steam couldn't be asked.
pub fn same_game(name: &str) -> Option<String> {
    let _ = fs::create_dir_all(dir());
    let v = get(&format!("{STEAM}/storesearch/?term={}&l=english&cc=US", web(name)))?;
    let want = plain_name(name);
    Some(v["items"].as_array().into_iter().flatten().find(|i| i["name"].as_str().is_some_and(|n| plain_name(n) == want)).and_then(|i| i["id"].as_i64()).map(|i| i.to_string()).unwrap_or_default())
}
fn web(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

/// Steam gives the prices of many games in one go.
fn price_up(list: &mut [(Item, String)], fresh: i64, free: &std::collections::HashSet<i64>) {
    let cc = sys::country();
    let ids: Vec<&str> = list.iter().filter_map(|x| x.0.id.rsplit(':').next()).collect();
    if ids.is_empty() { return; }
    let Some(v) = get(&format!("{STEAM}/appdetails?appids={}&filters=price_overview&cc={cc}&t={fresh}", ids.join(","))) else { return };
    for (i, _) in list {
        let p = &v[i.id.rsplit(':').next().unwrap_or("")];
        if p["success"] != true { continue; }
        let p = &p["data"]["price_overview"];
        let Some(now) = p["final"].as_i64() else {
            // No price also happens for games that aren't out or aren't sold here.
            if i.id.rsplit(':').next().and_then(|n| n.parse().ok()).is_some_and(|n: i64| free.contains(&n)) { i.price = "Free".into(); }
            continue;
        };
        let cur = p["currency"].as_str().unwrap_or("USD");
        i.price = money(now, cur);
        i.off = p["discount_percent"].as_i64().unwrap_or(0);
        if i.off > 0 { i.was = money(p["initial"].as_i64().unwrap_or(now), cur); }
    }
}

pub fn build(term: &str, shelves: Vec<(&str, Vec<(Item, String)>)>) -> Shop {
    let mut s = Shop { term: term.into(), stage: Stage::Ready, ..Default::default() };
    // A game turns up once, in the first row that has it: free on Epic beats on sale on Steam.
    let mut names = HashSet::new();
    for (title, list) in shelves {
        let list: Vec<_> = list.into_iter().filter(|(i, _)| names.insert(plain_name(&i.name))).collect();
        if list.is_empty() { continue; }
        s.rows.push((title.into(), list.len()));
        for (i, u) in list { s.items.push(i); s.pictures.push(u); }
    }
    s.pictured();
    s
}
impl Shop {
    /// Hooks up the pictures that have arrived.
    fn pictured(&mut self) { for (i, u) in self.items.iter_mut().zip(&self.pictures) { let p = picture(u).filter(|p| p.is_file()); i.art = Art { hero: p, ..Default::default() }; } }
}

/// The front page is kept, so opening the store, or leaving a search, shows it straight away.
fn front_file() -> PathBuf { dir().join("front.json") }
pub fn pack(s: &Shop, at: i64, cc: &str) -> Value {
    let items: Vec<Value> = s.items.iter().zip(&s.pictures).map(|(i, u)| serde_json::json!([i.id, i.name, i.source, i.price, i.was, i.off, i.note, u])).collect();
    serde_json::json!({ "at": at, "cc": cc, "rows": s.rows, "items": items, "blurbs": s.blurbs })
}
/// The kept page and how old it is in seconds. Nothing if it's from another country, or doesn't add up.
pub fn unpack(v: &Value, now: i64, cc: &str) -> Option<(Shop, i64)> {
    let age = now - v["at"].as_i64()?;
    if v["cc"] != cc || age < 0 { return None; }
    let mut s = Shop { stage: Stage::Ready, blurbs: serde_json::from_value(v["blurbs"].clone()).ok()?, rows: serde_json::from_value(v["rows"].clone()).ok()?, ..Default::default() };
    for i in v["items"].as_array()? {
        let t = |n: usize| i[n].as_str().map(String::from);
        s.items.push(Item { id: t(0)?, name: t(1)?, source: t(2)?, price: t(3)?, was: t(4)?, off: i[5].as_i64()?, note: t(6)?, kind: Kind::Store, ..Default::default() });
        s.pictures.push(t(7)?);
    }
    (!s.items.is_empty() && s.rows.iter().map(|r| r.1).sum::<usize>() == s.items.len()).then_some((s, age))
}

/// The front page, or a search. Hands over the list first, then again as pictures come in.
/// `mine` is what's already in the library, by plain name.
pub fn fetch(term: &str, mine: &std::collections::HashSet<String>, got: impl Fn(Shop) -> bool) {
    let _ = fs::create_dir_all(dir());
    for f in crate::scan::files(&dir()) { if fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d > Duration::from_secs(10 * 86400)) { let _ = fs::remove_file(f); } }
    let mut seen = vec![];
    // The number changes every half hour, so Windows never hands back an old page.
    let fresh = crate::now() / 1800;
    let cc = sys::country();
    if term.is_empty() {
        if let Some((mut s, age)) = fs::read_to_string(front_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).and_then(|v| unpack(&v, crate::now(), &cc)) {
            s.pictured();
            // Prices don't move by the minute. An older page is only there to look at while today's is fetched.
            if age < 1800 { if got(s.clone()) { pictures(s, got); } return; }
            if age < 3 * 86400 && !got(Shop { stage: Stage::Loading, ..s }) { return; }
        }
    }
    let shop = if term.is_empty() {
        let page = |what: &str| format!("https://store.steampowered.com/search/results/?filter=topsellers{what}&category1=998&json=1&count=25&l=english&t={fresh}");
        let mut got5 = [None, None, None, None, None];
        let urls = [format!("{STEAM}/featuredcategories?l=english&cc={cc}&t={fresh}"), format!("{EPIC}&country={cc}&allowCountries={cc}&t={fresh}"), page("&maxprice=free"), page(""), format!("{STEAM}/featured?l=english&cc={cc}&t={fresh}")];
        std::thread::scope(|s| for (g, u) in got5.iter_mut().zip(&urls) { s.spawn(move || *g = get(u)); });
        let [steam, epic, free, top, picked] = got5;
        if steam.is_none() && epic.is_none() { got(Shop { stage: Stage::Offline, ..Default::default() }); return; }
        let steam = steam.unwrap_or_default();
        let shelf = |k: &str, seen: &mut Vec<String>| -> Vec<_> { steam[k]["items"].as_array().into_iter().flatten().filter_map(|v| steam_item(v, seen)).take(14).collect() };
        let mut blurbs = HashMap::new();
        // Featured: what's free on Epic, then the big games Steam puts at the top of its own front page.
        let mut featured = epic.map(|e| epic_items(&e, &mut blurbs)).unwrap_or_default();
        let gifts = featured.len();
        featured.extend(picked.iter().flat_map(|v| v["large_capsules"].as_array().into_iter().flatten()).filter_map(|v| steam_item(v, &mut seen)).take(8));
        let mut deals = shelf("specials", &mut seen);
        // If Steam's own picks didn't come, the best deals stand in for them.
        if featured.len() < 4 { let n = deals.len().min(5); featured.extend(deals.drain(..n)); }
        // These two lists come as just a name and a picture; prices are looked up after.
        let number = |x: &Value| -> Option<i64> { x["logo"].as_str()?.split("/apps/").nth(1)?.split('/').next()?.parse().ok() };
        let gratis: std::collections::HashSet<i64> = free.iter().flat_map(|v| v["items"].as_array().into_iter().flatten()).filter_map(number).collect();
        let mut plain = |v: Option<Value>, skip_mine: bool| -> Vec<(Item, String)> {
            v.iter().flat_map(|v| v["items"].as_array().into_iter().flatten()).filter_map(|x| {
                let logo = x["logo"].as_str()?;
                let id = number(x)?;
                if skip_mine && mine.contains(&plain_name(x["name"].as_str()?)) { return None; }
                steam_item(&serde_json::json!({ "id": id, "name": x["name"], "tiny_image": logo }), &mut seen)
            }).collect()
        };
        let (mut free, mut top) = (plain(free, true), plain(top, false));
        std::thread::scope(|s| { s.spawn(|| price_up(&mut free, fresh, &gratis)); price_up(&mut top, fresh, &gratis); });
        free.retain(|x| x.0.price == "Free"); // a game with a free trial is on that list too
        free.truncate(15);
        top.truncate(15);
        let mut new = shelf("new_releases", &mut seen);
        new.truncate(9);
        new.extend(shelf("coming_soon", &mut seen).into_iter().take(6).map(|(i, u)| (Item { price: "Soon".into(), was: String::new(), off: 0, ..i }, u)));
        let mut s = build("", vec![(if gifts > 0 { "Featured, and free on Epic" } else { "Featured" }, featured), ("On sale on Steam", deals), ("Popular and free to play", free), ("Best sellers on Steam", top), ("New and coming soon", new)]);
        s.blurbs = blurbs;
        let tmp = front_file().with_extension(format!("{}.tmp", once()));
        if fs::write(&tmp, pack(&s, crate::now(), &cc).to_string()).is_err() || fs::rename(&tmp, front_file()).is_err() { let _ = fs::remove_file(&tmp); }
        s
    } else {
        let q = web(term);
        let Some(v) = get(&format!("{STEAM}/storesearch/?term={q}&l=english&cc={cc}&t={fresh}")) else { got(Shop { term: term.into(), stage: Stage::Offline, ..Default::default() }); return };
        build(term, vec![("On Steam", v["items"].as_array().into_iter().flatten().filter_map(|v| steam_item(&serde_json::json!({ "id": v["id"], "name": v["name"], "price": v["price"], "tiny_image": v["tiny_image"] }), &mut seen)).collect())])
    };
    if got(shop.clone()) { pictures(shop, got); }
}
/// Fetches the pictures a page still needs, several at once, and hands the page over again as they come in.
/// A slow one never holds up the rest.
fn pictures(mut shop: Shop, got: impl Fn(Shop) -> bool) {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    let want: Vec<(String, PathBuf)> = shop.pictures.iter().filter(|u| trusted(u)).filter_map(|u| Some((u.clone(), picture(u).filter(|p| !p.is_file())?))).collect();
    let (next, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
    let (tell, done) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        for _ in 0..want.len().min(8) {
            let (tell, want, next, stop) = (tell.clone(), &want, &next, &stop);
            s.spawn(move || while let Some((u, to)) = want.get(next.fetch_add(1, Relaxed)).filter(|_| !stop.load(Relaxed)) { if fetch_picture(u, to) { let _ = tell.send(()); } });
        }
        drop(tell);
        while done.recv().is_ok() {
            std::thread::sleep(Duration::from_millis(60)); // whatever lands together is shown together
            while done.try_recv().is_ok() {}
            shop.pictured();
            if !got(shop.clone()) { stop.store(true, Relaxed); return; } // someone has searched for something else since
        }
    });
}
fn fetch_picture(url: &str, to: &Path) -> bool {
    let tmp = to.with_extension(format!("{}.part", once()));
    let ok = url.split('|').any(|u| {
        // Newer games keep their picture somewhere only their own page knows.
        let Some(id) = u.strip_prefix("app:") else { return sys::download(u, &tmp).is_ok() && crate::art::is_picture(&tmp) };
        let Some(v) = get(&format!("{STEAM}/appdetails?appids={id}&filters=basic&cc={}", sys::country())) else { return false };
        v[id]["data"]["header_image"].as_str().filter(|u| server(u)).is_some_and(|u| sys::download(u, &tmp).is_ok() && crate::art::is_picture(&tmp))
    }) && fs::rename(&tmp, to).is_ok();
    let _ = fs::remove_file(&tmp);
    ok
}

/// Epic's store, looking for this name.
pub fn epic_search(name: &str) -> String { format!("com.epicgames.launcher://store/browse?q={}&sortBy=relevancy", web(name)) }
/// A game's own page on Epic, from the list Epic publishes of where each game's page is. None if it isn't on it.
pub fn epic_page(namespace: &str) -> Option<String> {
    let _ = fs::create_dir_all(dir());
    let keep = dir().join("epic-pages.json");
    let read = || fs::read_to_string(&keep).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let v = read().filter(|v| v[namespace].is_string()).or_else(|| {
        let v = get("https://store-content.ak.epicgames.com/api/content/productmapping")?;
        let _ = fs::write(&keep, v.to_string());
        Some(v)
    })?;
    let slug = v[namespace].as_str()?;
    page(&format!("store:epic:{slug}")).filter(|_| !slug.is_empty()).map(|p| p.0)
}

/// Where a store game's page is. Built only from checked parts, never from an address a server sent.
pub fn page(id: &str) -> Option<(String, String)> {
    let mut p = id.splitn(4, ':');
    match (p.next()?, p.next()?, p.next()?) {
        ("store", "steam", n) if n.chars().all(|c| c.is_ascii_digit()) => Some((format!("steam://store/{n}"), format!("https://store.steampowered.com/app/{n}/"))),
        ("store", "epic", "free-games") => Some(("com.epicgames.launcher://store/free-games".into(), "https://store.epicgames.com/free-games".into())),
        ("store", "epic", s) if s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => Some((format!("com.epicgames.launcher://store/p/{s}"), format!("https://store.epicgames.com/p/{s}"))),
        _ => None,
    }
}
