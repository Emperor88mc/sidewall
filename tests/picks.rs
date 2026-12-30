//! Picking the best launcher, folding copies of a game together, and the store's words and layout.
//! Needs no pretend PC and no private files, so it runs anywhere, Windows included.
use eframe::egui::{pos2, vec2, Rect};
use sidewall::{engine::{pick_way, Item, Kind}, scan::{self, key, merge, Game, Way}, shop, store::State, ui::storefront::{card_line, plan}};

fn way(id: &str) -> Way { Way { id: id.into(), label: id.into(), ..Default::default() } }
fn game(id: &str, name: &str, source: &str, ways: &[&str]) -> Game { Game { id: id.into(), name: name.into(), source: source.into(), ways: ways.iter().map(|w| way(w)).collect(), ..Default::default() } }
fn ids(g: &Game) -> Vec<&str> { g.ways.iter().map(|w| w.id.as_str()).collect() }

#[test]
fn names_two_stores_agree_on() {
    assert_eq!(key("Apex Legends"), "apexlegends");
    assert_eq!(key("Apex"), "apexlegends"); // the EA app names it after its folder
    assert_eq!(key("Tom Clancy's Rainbow Six Siege"), key("Rainbow Six Siege"));
    assert_eq!(key("The Witcher 3: Wild Hunt - Game of the Year Edition"), key("The Witcher 3: Wild Hunt"));
    assert_eq!(key("Ratchet & Clank: Rift Apart"), key("Ratchet and Clank Rift Apart"));
    assert_eq!(key(&scan::clean("Batman\u{2122}: Arkham Knight")), key("Batman: Arkham Knight"));
    // A different edition can be a different game, so those stay apart.
    assert_ne!(key("Divinity: Original Sin 2 - Definitive Edition"), key("Divinity: Original Sin 2"));
    assert_ne!(key("Portal 2"), key("Portal"));
}

#[test]
fn one_game_and_the_best_launcher_first() {
    // Apex on Epic and Steam: one game, through Steam, whichever was found first.
    for order in [["epic", "steam"], ["steam", "epic"]] {
        let all: Vec<Game> = order.iter().map(|s| if *s == "steam" { game("steam:1172470", "Apex Legends", "Steam", &["steam", "steam-ask"]) } else { game("epic:Sugar", "Apex Legends\u{2122}", "Epic Games", &["epic"]) }).collect();
        let all: Vec<Game> = all.into_iter().map(|mut g| { g.name = scan::clean(&g.name); g }).collect();
        let out = merge(all);
        assert_eq!(out.len(), 1, "{order:?}");
        assert_eq!(ids(&out[0]), ["steam", "steam-ask", "epic"], "{order:?}");
        assert_eq!(out[0].source, "Steam and Epic Games");
        // Settings are filed under the first copy's id, so that must not change from one scan to the next.
        assert_eq!(out[0].id, if order[0] == "steam" { "steam:1172470" } else { "epic:Sugar" });
    }
    // Apex in the EA app and on Epic, no Steam: the usual order decides.
    let out = merge(vec![game("ea:apex", "Apex", "EA", &["ea"]), game("epic:Sugar", "Apex Legends", "Epic Games", &["epic"])]);
    assert_eq!(out.len(), 1);
    assert_eq!(ids(&out[0]), ["epic", "ea"]);
    assert_eq!(out[0].source, "Epic Games and EA");
    // Owned in two stores, installed in neither: installs from the better one.
    let out = merge(vec![game("epic:x", "Hades", "Epic Games", &["get-epic"]), game("steam:1145360", "Hades", "Steam", &["get-steam"])]);
    assert_eq!(ids(&out[0]), ["get-steam", "get-epic"]);
    // Two copies from one store are different things (a demo, a test branch) and stay apart, and so do Minecraft worlds.
    assert_eq!(merge(vec![game("steam:1", "Thing", "Steam", &["steam"]), game("steam:2", "Thing", "Steam", &["steam"])]).len(), 2);
    assert_eq!(merge(vec![game("prism:a", "Minecraft", "Minecraft", &["prism"]), game("prism:b", "Minecraft", "Minecraft", &["prism"])]).len(), 2);
    // A game in one store is left exactly as it was.
    let out = merge(vec![game("gog:1", "Disco Elysium", "GOG", &["gog", "gog-galaxy"])]);
    assert_eq!((ids(&out[0]), out[0].source.as_str()), (vec!["gog", "gog-galaxy"], "GOG"));
}

#[test]
fn a_launcher_you_picked_stays_picked() {
    let ways = vec![way("steam"), way("steam-ask"), way("epic")];
    let got = |saved: Option<&str>| { let (w, auto) = pick_way(&ways, saved); (w.map(|w| w.id.clone()), auto) };
    assert_eq!(got(None), (Some("steam".into()), true));
    assert_eq!(got(Some("epic")), (Some("epic".into()), false));
    assert_eq!(got(Some("steam-ask")), (Some("steam-ask".into()), false));
    // Uninstalled from the one you picked: back to the best one there is, without asking.
    assert_eq!(got(Some("gone")), (Some("steam".into()), true));
    assert_eq!(pick_way(&[], None).0.map(|w| w.id.clone()), None);
}

#[test]
fn prices_without_decimals() {
    // Steam sends yen in hundredths: 198000 is ¥1,980, which should not pick up a needless .00.
    assert_eq!(shop::money(198_000, "JPY"), "1980 JPY");
    assert_eq!(shop::money(220_000, "KRW"), "2200 KRW");
    assert_eq!(shop::money(1999, "USD"), "$19.99");
    assert_eq!(shop::money(0, "JPY"), "Free");
}

#[test]
fn store_words() {
    assert_eq!(shop::text("<p>Fight &amp; build</p><br/>with&nbsp;friends &quot;now&quot;"), "Fight & build with friends \"now\"");
    let d: serde_json::Value = serde_json::json!({
        "short_description": "A <b>squad</b> shooter.",
        "genres": [{ "description": "Action" }, { "description": "Adventure" }, { "description": "Free To Play" }, { "description": "Shooter" }],
        "release_date": { "coming_soon": false, "date": "Nov 4, 2020" },
        "developers": ["Respawn"],
        "screenshots": [{ "path_full": "https://shared.akamai.steamstatic.com/a.jpg" }, { "path_full": "https://evil.example.com/b.jpg" }, { "path_full": "https://cdn.akamai.steamstatic.com/c.jpg" }],
    });
    let (d, shots) = shop::steam_detail(&d);
    assert_eq!((d.blurb.as_str(), d.genres.as_str(), d.date.as_str(), d.by.as_str()), ("A squad shooter.", "Action, Adventure, Free To Play", "Out Nov 4, 2020", "Respawn"));
    assert_eq!(shots, ["https://shared.akamai.steamstatic.com/a.jpg", "https://cdn.akamai.steamstatic.com/c.jpg"], "only the stores' own picture servers");
    let (d, _) = shop::steam_detail(&serde_json::json!({ "release_date": { "coming_soon": true, "date": "2027" } }));
    assert_eq!(d.date, "Coming 2027");

    // A game shows once, in the first row that has it.
    let it = |id: &str, name: &str| (Item { id: id.into(), name: name.into(), source: "Steam".into(), kind: Kind::Store, ..Default::default() }, String::new());
    let s = shop::build("", vec![("Featured", vec![it("store:steam:1", "Apex Legends\u{2122}"), it("store:steam:2", "Portal 2")]), ("On sale", vec![it("store:steam:3", "APEX LEGENDS"), it("store:steam:4", "Hades")]), ("Empty", vec![it("store:steam:5", "Portal 2")])]);
    assert_eq!(s.rows, [("Featured".to_string(), 2), ("On sale".to_string(), 1)]);
    assert_eq!(s.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Apex Legends\u{2122}", "Portal 2", "Hades"]);

    let g = |price: &str, note: &str, off: i64, was: &str, source: &str| Item { price: price.into(), note: note.into(), off, was: was.into(), source: source.into(), kind: Kind::Store, ..Default::default() };
    assert_eq!(card_line(&g("Free", "until January 8", 0, "$19.99", "Epic Games")), "Free on Epic until January 8");
    assert_eq!(card_line(&g("Soon", "Free from January 8", 0, "", "Epic Games")), "Free from January 8 on Epic");
    assert_eq!(card_line(&g("$9.99", "", 50, "$19.99", "Steam")), "Was $19.99 on Steam");
    assert_eq!(card_line(&g("Soon", "", 0, "", "Steam")), "Coming soon on Steam");
    assert_eq!(card_line(&Item { pinned: true, ..g("$9.99", "", 0, "", "Steam") }), "Already yours, on Steam");
}

#[test]
fn store_layout_fits_any_window() {
    // A 1080p screen: the spotlight at the top, then big cards, a whole row of them in view.
    let u = 10.8;
    let p = plan(Rect::from_min_max(pos2(0.0, 82.0), pos2(1920.0, 929.0)), u);
    let (media, side) = p.spot.expect("room for the spotlight");
    assert!((media.width() / media.height() - 16.0 / 9.0).abs() < 0.01 && media.height() > 240.0 && media.height() < 847.0 * 0.37, "a banner, not half the page: {media:?}");
    assert!(side.left() > media.right() && side.width() >= u * 46.0);
    assert!((3..=5).contains(&p.cols) && p.card.x > 400.0, "{p:?}");
    assert!(p.row_h <= p.rows.height() + 0.5, "a whole row shows: {p:?}");
    // Standing up: the words go under the picture.
    let p = plan(Rect::from_min_max(pos2(0.0, 80.0), pos2(1080.0, 1700.0)), 11.3);
    let (media, side) = p.spot.expect("portrait spotlight");
    assert!(side.top() > media.bottom() && p.rows.top() > side.bottom());
    // Too short for one: just the rows.
    assert!(plan(Rect::from_min_max(pos2(0.0, 60.0), pos2(860.0, 330.0)), 6.6).spot.is_none());
    for w in (480..=3840).step_by(160) { for h in (200..=2160).step_by(110) {
        let (w, h) = (w as f32, h as f32);
        let u = (h * 0.01).min(w * 0.0072).max(6.6);
        let area = Rect::from_min_max(pos2(0.0, u * 8.0), pos2(w, h - u * 14.0));
        let p = plan(area, u);
        let row = p.card.x * p.cols as f32 + p.gap * (p.cols - 1) as f32;
        assert!(p.cols >= 1 && p.card.x > 0.0 && (row - p.rows.width()).abs() < 1.0, "{w}x{h} {p:?}");
        assert!(p.rows.left() >= area.left() && p.rows.right() <= area.right() + 0.5, "{w}x{h}");
        if let Some((m, s)) = p.spot {
            assert!(area.expand(0.5).contains_rect(m) && area.expand(0.5).contains_rect(s) && !m.intersects(s.shrink(0.5)), "{w}x{h} {m:?} {s:?}");
            assert!(p.rows.top() >= m.bottom().max(s.bottom()), "{w}x{h}");
        }
        if p.rows.height() >= u * 30.0 && w <= 3840.0 { assert!(p.row_h <= p.rows.height() + 0.5, "{w}x{h} {p:?}"); }
    } }
    let _ = vec2(0.0, 0.0);
}

#[test]
fn every_minecraft_is_one_minecraft() {
    let app = |n: &str| (n.to_string(), format!("C:\\{n}.lnk"));
    let version = |id: &str| Game { inside: true, quiet: true, ..game(id, id, "Minecraft", &["prism", "prism-open"]) };
    let all = [app("Prism Launcher"), app("CurseForge"), app("Modrinth App"), app("Discord")];
    let mut g = vec![game("steam:1", "Portal", "Steam", &["steam"]), Game { processes: vec!["Minecraft".into()], ..game("xbox:mc", "Minecraft: Java Edition", "Xbox", &["xbox"]) }, version("prism:Minecraft Java test"), version("prism:b")];
    scan::one_minecraft(&mut g, &all);
    let hubs: Vec<_> = g.iter().filter(|g| g.hub).collect();
    assert_eq!((g.len(), hubs.len()), (4, 1));
    assert_eq!((hubs[0].id.as_str(), hubs[0].name.as_str()), ("xbox:mc", "Minecraft"), "keeps its id, so its settings stay");
    assert_eq!(ids(hubs[0]), ["xbox", "app-prism-launcher", "app-curseforge", "app-modrinth-app"]);
    assert!(hubs[0].processes.iter().any(|p| p == "javaw"));
    // Without the normal launcher there is still one, and Prism is found even with no shortcut.
    let mut g = vec![version("prism:a")];
    scan::one_minecraft(&mut g, &[]);
    assert_eq!((g[1].id.as_str(), g[1].hub, ids(&g[1])), ("minecraft", true, vec!["app-prism-launcher"]));
    // No Minecraft, no entry. CurseForge does other games too.
    let mut g = vec![game("steam:1", "Minecraft Dungeons", "Steam", &["steam"])];
    scan::one_minecraft(&mut g, &[app("CurseForge")]);
    assert_eq!((g.len(), g[0].hub), (1, false));

    // Moving over: the ones played here stay on the shelf, at the front, once.
    let mut s = State { moved_in: 5, hidden: vec!["prism:No".into()], pinned: vec!["steam:1".into()], ..Default::default() };
    for id in ["prism:Yes", "prism:No", "steam:2"] { s.played.insert(id.into(), Default::default()); }
    assert!(s.tuck_minecraft_in() && !s.tuck_minecraft_in());
    assert_eq!((s.pinned.clone(), s.shown.clone(), s.hidden.clone()), (vec!["steam:1".to_string(), "prism:Yes".into()], vec!["prism:Yes".to_string()], vec!["prism:No".to_string()]));
}

#[test]
fn the_front_page_is_kept() {
    let it = |id: &str, name: &str| (sidewall::engine::Item { id: id.into(), name: name.into(), source: "Steam".into(), price: "$9.99".into(), was: "$19.99".into(), off: 50, note: "until May 1".into(), kind: Kind::Store, ..Default::default() }, format!("https://x.steamstatic.com/{name}.jpg"));
    let mut s = shop::build("", vec![("Featured", vec![it("store:steam:1", "Portal 2")]), ("On sale", vec![it("store:steam:2", "Rust"), it("store:steam:3", "Hades \"II\"")])]);
    s.blurbs.insert("store:steam:1".into(), "Think.".into());
    let v: serde_json::Value = serde_json::from_str(&shop::pack(&s, 1000, "US").to_string()).unwrap();
    assert_eq!(shop::unpack(&v, 1060, "US"), Some((s, 60)));
    // Prices from another country, a clock set back, or a damaged file: look it up again.
    assert!(shop::unpack(&v, 1060, "GB").is_none() && shop::unpack(&v, 900, "US").is_none());
    let mut bad = v.clone(); bad["items"].as_array_mut().unwrap().pop(); assert!(shop::unpack(&bad, 1060, "US").is_none());
    assert!(shop::unpack(&serde_json::json!({}), 1060, "US").is_none());
}

#[test]
fn only_what_this_steam_account_has() {
    use sidewall::owned::{steam_licenses, unscramble};
    // A made-up list: package, flags, owner. Fields 1, 7 and 12, each a number.
    let num = |mut n: u64| { let mut v = vec![]; loop { let c = (n & 127) as u8; n >>= 7; if n == 0 { v.push(c); return v; } v.push(c | 128); } };
    let me = 12345u32;
    let list = |items: &[(u64, u64, u64)]| {
        let mut b = vec![8, 1];
        for (package, flags, owner) in items { let l: Vec<u8> = [vec![8], num(*package), vec![7 << 3], num(*flags), vec![12 << 3], num(*owner)].concat(); b.push(2 << 3 | 2); b.push(l.len() as u8); b.extend(l); }
        b.extend([0; 4]); b
    };
    let mine = me as u64;
    let b = unscramble(&list(&[(100, 512, mine), (200_000, 0, mine), (300, 520, mine), (400, 0x20, mine), (500, 512, 999), (600, 0x800, mine)]), me);
    // Run out, cancelled, somebody else's and never activated are all left out.
    let mut got: Vec<u32> = steam_licenses(&b, me).unwrap().into_iter().collect(); got.sort();
    assert_eq!(got, [100, 200_000]);
    // Another account's list, or a damaged one, is no list at all.
    assert!(steam_licenses(&b, 54321).is_none() && steam_licenses(&b[..20], me).is_none() && steam_licenses(&[], me).is_none());
}

#[test]
fn only_what_this_epic_account_has() {
    use sidewall::owned::{epic, epic_names};
    let text = |s: &str| [&(s.len() as u32 + 1).to_le_bytes()[..], s.as_bytes(), &[0]].concat();
    let me = "0123456789abcdef0123456789abcdef";
    let b = [vec![3, 0, 0, 0], text(me), vec![7; 12], text("space"), text("item"), text("Sugar"), vec![200; 24], text("fn"), text("item2"), text("Fortnite"), vec![0; 24]].concat();
    let have = epic_names(&b, me).unwrap();
    assert!(have.contains("Sugar") && have.contains("Fortnite") && !have.contains("MtMassive"));
    // Someone else's file, or none.
    assert!(epic_names(&b, "ffff").is_none() && epic_names(&[], me).is_none() && epic_names(&b, "").is_none() && epic_names(&[255; 9], me).is_none());
    // Install goes to the store, never straight to an install that may not be allowed.
    let g = epic(&serde_json::json!([{ "title": "Tin & Kingdom", "namespace": "abc", "id": "d", "categories": [{ "path": "games" }], "releaseInfo": [{ "appId": "Boga" }] }]));
    assert_eq!((g[0].name.as_str(), g[0].ways[0].target.as_str(), g[0].ways[0].args.as_str()), ("Tin & Kingdom", "com.epicgames.launcher://store/browse?q=Tin%20%26%20Kingdom&sortBy=relevancy", "abc"));
}

#[test]
fn where_a_shortcut_leads() {
    // Made up the way Windows writes them: a list of ids to skip, then the path in both spellings.
    let link = |wide: bool| {
        let mut b = vec![0u8; 0x4c]; b[0] = 0x4c; b[20] = 3;
        b.extend([4, 0, 9, 9, 0, 0]);
        let head: u32 = if wide { 0x24 } else { 0x1c };
        let (old, tail) = (b"D:\\Games\\Caf_.exe\0".to_vec(), b"\0".to_vec());
        let new: Vec<u8> = "D:\\Games\\Café.exe\0\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let at = |n: usize| head + n as u32;
        let mut f = vec![at(old.len() + tail.len() + new.len()), head, 1, 0, at(0), 0, at(old.len())];
        if wide { let n = old.len() + tail.len(); f.extend([at(n), at(n + new.len() - 2)]); }
        for x in f { b.extend(x.to_le_bytes()); }
        b.extend(old); b.extend(tail); b.extend(new); b
    };
    assert_eq!(scan::shortcut_target(&link(true)).as_deref(), Some("D:\\Games\\Café.exe"));
    assert_eq!(scan::shortcut_target(&link(false)).as_deref(), Some("D:\\Games\\Caf_.exe"));
    for n in 0..0x70 { let _ = scan::shortcut_target(&link(true)[..n]); } // cut short: nothing, and no crash
    assert_eq!(scan::shortcut_target(b"not a shortcut at all"), None);
}
