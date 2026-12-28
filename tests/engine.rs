//! Runs on the pretend PC in src/sys/fake.rs: everywhere but Windows, and there with `--features pretend`.
#![cfg(any(not(windows), feature = "pretend"))]
use sidewall::{engine::{Cmd, Engine, Item, Kind as K, News}, scan, settings::*, store::*, sys::{self, fake_state::*}, tuner::*};
use std::{collections::HashSet, fs, sync::{mpsc::*, Arc}};

mod pretend;

fn engine() -> (Engine, Receiver<News>) {
    let _ = fs::remove_file(sidewall::data_dir().join("sidewall.json"));
    let _ = fs::remove_file(sidewall::data_dir().join("sidewall.json.bak"));
    let (tx, rx) = channel();
    let (mut e, _, _, _) = Engine::new(Store::open(sidewall::data_dir().join("sidewall.json")), tx, Arc::new(|| {}), Default::default());
    e.start();
    (e, rx)
}
fn calls() -> Vec<String> { std::mem::take(&mut *CALLS.lock().unwrap()) }

#[test]
fn everything() {
    let root = pretend::build("engine");
    assert_eq!(scan::publisher_id("CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"), "8wekyb3d8bbwe");
    let (mut e, news) = engine();

    // ---- every launcher's games, once each, with what the launcher says about them
    let v = e.view();
    let here: Vec<&Item> = v.games.iter().filter(|g| g.kind == K::Here).collect();
    let find = |id: &str| *here.iter().find(|g| g.id == id).unwrap_or_else(|| panic!("missing {id}"));
    for (id, name, _, hours) in pretend::STEAM {
        if *name == "Palworld" { continue; }
        let g = find(&format!("steam:{id}"));
        assert_eq!((g.name.clone(), g.source.as_str(), g.seconds), (scan::clean(name), "Steam", hours * 3600));
        assert!(g.art.hero.is_some() && g.art.logo.is_some() && g.art.cover.is_some(), "art {id}");
        assert_eq!(g.hidden, ["Crosshair X", "Sid Meier's Civilization VI Development Tools", "Steamworks Common Redistributables"].contains(name), "{name}");
    }
    assert!(find("steam:291550").update && !find("steam:730").update);
    for (id, name) in [("epic:Fortnite", "Fortnite"), ("epic:Sugar", "Rocket League"), ("riot:valorant", "VALORANT"), ("app:roblox", "Roblox"), ("app:fivem", "FiveM")] { assert_eq!(find(id).name, name); }
    assert!(here.iter().any(|g| g.name == "Palworld" && g.source == "Xbox"));
    for gone in ["League of Legends", "Gone game", "Skin pack", "Discord"] { assert!(v.games.iter().all(|g| g.name != gone), "{gone}"); }
    let hub = here.iter().find(|g| g.hub).unwrap();
    let hub_id = hub.id.clone();
    assert_eq!((hub.name.as_str(), hub.seconds, here.iter().filter(|g| g.inside && g.hidden).count()), ("Minecraft", (84 + 31 + 3) * 3600, 4));
    assert!(here.iter().filter(|g| g.last > 0 && !g.pinned).map(|g| g.last).is_sorted_by(|a, b| a >= b));
    // Owned but not installed: only this account's.
    let owned: HashSet<&str> = v.games.iter().filter(|g| g.kind == K::Owned).map(|g| g.name.as_str()).collect();
    assert!(owned.len() > 50 && ["Rust", "Portal 2", "Death Stranding"].iter().all(|n| owned.contains(n)) && !owned.contains(pretend::NOT_MINE.1) && !owned.contains("Star Battle Two") && !owned.contains("Fortnite"));

    // ---- tuning, on every file, every goal
    for id in ["steam:730", "steam:1422450", "steam:1144200", "steam:381210", "prism:Cozy Vale", "epic:Fortnite", "steam:1172470"] {
        let g = e.games().iter().find(|g| g.id == id).unwrap().clone();
        for goal in [Goal::Fps, Goal::Balanced, Goal::Looks] {
            let r = e.tuner().report(&g, goal).unwrap();
            let f = r.file.clone().unwrap();
            let orig = fs::read(&f).unwrap();
            let keys: Vec<_> = r.items.iter().map(|i| i.key.clone()).collect();
            let steps = e.tuner().apply(&g, goal, &keys, &root.join("bk2")).unwrap();
            assert!(e.tuner().report(&g, goal).unwrap().items.iter().all(|i| i.good), "{id} {goal:?}");
            let now = fs::read(&f).unwrap();
            let lines = |b: &[u8]| b.split(|c| *c == b'\n').map(|l| l.to_vec()).collect::<Vec<_>>();
            let (a, b) = (lines(&orig), lines(&now));
            assert_eq!(a.len(), b.len());
            assert_eq!(a.iter().zip(&b).filter(|(x, y)| x != y).count(), steps.len(), "{id}: only those lines");
            assert!(a.iter().zip(&b).all(|(x, y)| x.ends_with(b"\r") == y.ends_with(b"\r")));
            assert_eq!(undo(&steps).unwrap(), steps.len());
            assert!(fs::read(&f).unwrap() == orig, "{id}: undo is byte for byte");
        }
    }
    let cs = e.games().iter().find(|g| g.id == "steam:730").unwrap().clone();
    let set = |x: &[&str]| x.iter().map(|s| s.to_lowercase()).collect::<HashSet<_>>();
    assert!(e.tuner().blocked(&cs, &set(&["cs2"]), false).is_some() && e.tuner().blocked(&cs, &set(&[]), true).is_some() && e.tuner().blocked(&cs, &set(&[]), false).is_none());
    let ron = e.games().iter().find(|g| g.id == "steam:1144200").unwrap().clone();
    assert!(e.tuner().blocked(&ron, &set(&["ReadyOrNot-Win64-Shipping"]), false).is_some());

    // awkward files
    let t = "[/Script/Engine.GameUserSettings]\r\nbUseVSync=True\r\nbMotionBlur=\r\n[/Script/X.FortAudioUserMixGameUserSettings]\r\nbUseVSync=True\r\n[ScalabilityGroups]\r\nsg.ShadowQuality = 3 \r\nbUseVSync=False\r\nName=\u{30bc}";
    for (name, bytes) in [("utf8", t.as_bytes().to_vec()), ("bom", [&[0xEF, 0xBB, 0xBF], t.as_bytes()].concat()), ("utf16", [vec![0xFF, 0xFE], t.encode_utf16().flat_map(|w| w.to_le_bytes()).collect()].concat()), ("latin", [t.as_bytes(), &[0xE9, b'\n']].concat())] {
        let f = &root.join("odd.ini");
        fs::write(f, &bytes).unwrap();
        let mut s = Settings::open(f, Kind::Ini).unwrap();
        assert_eq!(s.all(true, "bUseVSync"), ["True", "False"], "{name}");
        assert_eq!(s.get(true, "bMotionBlur", 0).as_deref(), Some(""));
        assert!(s.set(true, "sg.ShadowQuality", "0", 0) && !s.set(true, "sg.Nope", "0", 0));
        s.save().unwrap();
        let mut s = Settings::open(f, Kind::Ini).unwrap();
        assert_eq!(s.get(true, "sg.ShadowQuality", 0).as_deref(), Some("0"));
        s.set(true, "sg.ShadowQuality", "3", 0);
        s.save().unwrap();
        assert!(fs::read(f).unwrap() == bytes, "{name} survives a round trip");
    }

    // ---- through the engine: apply, undo, blocked
    e.handle(Cmd::Tune("steam:730".into()));
    let keys: Vec<_> = e.view().tunes["steam:730"].report.items.iter().map(|i| i.key.clone()).collect();
    e.handle(Cmd::Apply("steam:730".into(), keys.clone()));
    assert_eq!((e.view().tunes["steam:730"].undo, e.view().tunes["steam:730"].report.open()), (2, 0));
    e.handle(Cmd::SetGoal("steam:730".into(), Goal::Looks));
    e.handle(Cmd::Apply("steam:730".into(), e.view().tunes["steam:730"].report.items.iter().map(|i| i.key.clone()).collect()));
    e.handle(Cmd::Undo("steam:730".into()));
    e.handle(Cmd::SetGoal("steam:730".into(), Goal::Fps));
    let r = e.view().tunes["steam:730"].clone();
    assert_eq!((r.undo, r.report.open()), (0, 2), "undo goes back past both rounds");

    // ---- launching and noticing
    calls();
    let _ = news.try_iter().count();
    e.handle(Cmd::Launch { id: "steam:730".into(), way: Some("steam".into()) });
    e.handle(Cmd::Launch { id: "steam:730".into(), way: None });
    assert_eq!(calls(), ["open steam://rungameid/730"; 2]);
    e.handle(Cmd::Args("steam:730".into(), "-novid\n".into()));
    e.handle(Cmd::Launch { id: "steam:730".into(), way: None });
    assert!(calls()[0].ends_with("steam.exe -applaunch 730 -novid"));
    *RUNNING.lock().unwrap() = vec!["cs2".into()];
    *STEAM_APP.lock().unwrap() = "730".into();
    e.tick();
    assert_eq!(e.view().running, [], "a stale note from Steam doesn't count while Steam is closed");
    RUNNING.lock().unwrap().push("steam".into());
    e.tick();
    assert_eq!(e.view().running.first().map(|r| r.0.as_str()), Some("steam:730"));
    assert_eq!(calls(), ["power 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"], "full power for a shooter");
    e.handle(Cmd::Apply("steam:730".into(), keys));
    assert_eq!(e.view().tunes["steam:730"].report.open(), 2, "nothing written while it runs");
    *STEAM_APP.lock().unwrap() = "0".into();
    e.tick();
    assert_eq!(e.view().running, []);
    assert_eq!(calls(), ["power 381b4222-f694-41f0-9685-ff5bb260df2e"], "and back afterwards");
    RUNNING.lock().unwrap().push("javaw".into());
    e.tick();
    assert_eq!(e.view().running, [], "any old Java isn't Minecraft");
    e.handle(Cmd::Launch { id: "prism:Cozy Vale".into(), way: Some("prism".into()) });
    assert!(calls()[0].ends_with("prismlauncher.exe --launch \"Cozy Vale\""));
    e.tick();
    assert_eq!(e.view().running.first().map(|r| r.0.clone()), Some(hub_id.clone()), "a version shows as Minecraft");
    e.handle(Cmd::Shelf("prism:Cozy Vale".into(), true));
    assert_eq!(e.view().running.first().map(|r| r.0.as_str()), Some("prism:Cozy Vale"), "unless it has its own place");
    e.handle(Cmd::Shelf("prism:Cozy Vale".into(), false));
    RUNNING.lock().unwrap().clear();
    e.tick();
    calls();

    // ---- Windows settings
    e.handle(Cmd::PcFix("mouse".into()));
    e.handle(Cmd::PcFix("hz:B".into()));
    assert_eq!(calls(), ["mouse [0, 0, 0]", "hz B 240 false"], "a new speed is only a trial");
    e.handle(Cmd::PcFix("gamemode".into()));
    assert_eq!(calls(), ["hz B 144 false", "gamemode true"], "anything else ends the trial first");
    e.handle(Cmd::PcFix("hz:B".into()));
    e.handle(Cmd::HzKeep);
    assert_eq!(calls().last().unwrap(), "hz B 144 true"); // the pretend monitor never really changes
    e.handle(Cmd::PcUndo);
    let c = calls();
    assert!(c.contains(&"mouse [6, 10, 1]".into()) && c.contains(&"gamemode false".into()) && c.contains(&"hz B 144 true".into()), "{c:?}");
    assert_eq!(e.view().pc.as_ref().unwrap().undo, 0);

    // ---- a game's own folder
    calls();
    let cs = e.view().games.iter().find(|g| g.id == "steam:730").unwrap().clone();
    assert!(cs.folder && e.view().games.iter().all(|g| !g.folder || g.kind == K::Here && !g.hub));
    e.handle(Cmd::Folder(cs.id));
    let c = calls(); assert!(c.len() == 1 && c[0].starts_with("open ") && c[0].contains("Counter-Strike") && c[0].ends_with(std::path::MAIN_SEPARATOR), "{c:?}");
    e.handle(Cmd::Folder("steam:252490".into())); assert!(calls().is_empty(), "owned, but not here");

    // ---- the rest
    e.handle(Cmd::Add("C:\\Games\\Mine\\mine.exe".into()));
    let own = e.view().games.iter().find(|g| g.custom).unwrap().clone();
    assert_eq!(own.name, "mine");
    e.handle(Cmd::Rename(own.id.clone(), "My Game".into()));
    e.handle(Cmd::Look("order".into(), "name".into()));
    let v = e.view();
    let names: Vec<_> = v.games.iter().skip(1).map(|g| g.name.to_lowercase()).collect();
    assert!(names.is_sorted() && names.contains(&"my game".into()));
    e.handle(Cmd::WayFile(own.id.clone(), true, "/x/missing.exe".into()));
    assert_eq!(news.try_iter().last(), Some(News::Play(own.id.clone())));
    e.handle(Cmd::Launch { id: own.id.clone(), way: None });
    assert_eq!(news.try_iter().last(), Some(News::Failed(own.id.clone(), "My Game isn't where it used to be. Open Settings and choose Look for new games.".into())));
    e.handle(Cmd::Remove(own.id));
    assert!(e.view().games.iter().all(|g| !g.custom));
    e.handle(Cmd::Look("after".into(), "hide".into()));

    // ---- moving over from version 2
    fs::write(root.join("v2b.json"), r#"{"Monitor":null,"Setups":{"a":{"Way":"steam","File":null,"Args":null,"Name":null,"AskEveryTime":false,"Goal":null,"FullPower":null,"With":[]},"b":null},"Tuned":{"steam:730":[{"File":"x","Kind":"Valve","Section":null,"Key":"k","Copy":0,"Old":"1","New":"0"}]},"Window":[1,2,3,4],"PowerBefore":null}"#).unwrap();
    let s = Store::open(root.join("v2b.json"));
    assert_eq!((s.state.setups["a"].way.as_deref(), s.state.tuned["steam:730"][0].old.as_str(), s.state.window.clone()), (Some("steam"), "1", Some(vec![1, 2, 3, 4])));
    fs::write(root.join("v2.json"), "{broken").unwrap();
    s.save();
    assert_eq!(sys::monitor_names(&sys::monitors()), ["Left monitor", "Right monitor"]);
}
