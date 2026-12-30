//! Builds the pretend PC the tests run on: launchers, games, settings files and a small pretend internet.
//! Every account, play time and picture is made up. Nothing outside the build folder is touched.
#![allow(dead_code)]
use serde_json::{json, Value};
use std::{fs, path::{Path, PathBuf}};

pub const ACCOUNT: u32 = 12345;
pub const EPIC: &str = "0123456789abcdef0123456789abcdef";
const DAY: i64 = 86_400;

/// Installed Steam games, latest played first: number, name, days since it was played, hours.
pub const STEAM: &[(u32, &str, i64, i64)] = &[
    (359550, "Tom Clancy's Rainbow Six\u{ae} Siege", 1, 640), (730, "Counter-Strike 2", 2, 1400), (381210, "Dead by Daylight", 3, 210), (1172470, "Apex Legends", 4, 520),
    (1366800, "Crosshair X", 5, 9), (289070, "Sid Meier's Civilization VI", 6, 88), (404350, "Sid Meier's Civilization VI Development Tools", 7, 0), (1144200, "Ready or Not", 8, 40),
    (368340, "CrossCode", 9, 96), (2379780, "Balatro", 10, 61), (286160, "Tabletop Simulator", 11, 12), (1426210, "It Takes Two", 12, 38), (291550, "Brawlhalla", 13, 5),
    (1422450, "Deadlock", 14, 77), (977880, "Eastward", 15, 20), (379430, "Kingdom Come: Deliverance", 16, 3), (1158310, "Crusader Kings III", 17, 2), (1222140, "Detroit: Become Human", 18, 30), (105600, "Terraria", 19, 143),
    (2357570, "Overwatch", 20, 15), (613100, "House Flipper", 21, 1), (228980, "Steamworks Common Redistributables", 0, 0),
];
/// In the made-up account, not installed.
const OWNED: &[(u32, &str)] = &[
    (252490, "Rust"), (3240220, "Grand Theft Auto V Enhanced"), (271590, "Grand Theft Auto V Legacy"), (620, "Portal 2"), (400, "Portal"), (1145360, "Hades"), (413150, "Stardew Valley"), (367520, "Hollow Knight"),
    (504230, "Celeste"), (264710, "Subnautica"), (292030, "The Witcher 3: Wild Hunt"), (1091500, "Cyberpunk 2077"), (220, "Half-Life 2"), (70, "Half-Life"), (550, "Left 4 Dead 2"), (440, "Team Fortress 2"),
    (4000, "Garry's Mod"), (105100, "Outer Wilds Demo Disc"), (753640, "Outer Wilds"), (588650, "Dead Cells"), (646570, "Slay the Spire"), (391540, "Undertale"), (322330, "Don't Starve Together"), (242760, "The Forest"),
    (1326470, "Sons Of The Forest"), (892970, "Valheim"), (548430, "Deep Rock Galactic"), (427520, "Factorio"), (526870, "Satisfactory"), (255710, "Cities: Skylines"), (294100, "RimWorld"), (108600, "Project Zomboid"),
    (440900, "Conan Exiles"), (346110, "ARK: Survival Evolved"), (582010, "Monster Hunter: World"), (374320, "DARK SOULS III"), (814380, "Sekiro: Shadows Die Twice"), (236850, "Europa Universalis IV"), (281990, "Stellaris"),
    (49520, "Borderlands 2"), (397540, "Borderlands 3"), (218620, "PAYDAY 2"), (232090, "Killing Floor 2"), (239140, "Dying Light"), (268500, "XCOM 2"), (257850, "Hyper Light Drifter"), (268910, "Cuphead"),
    (304430, "INSIDE"), (48000, "LIMBO"), (387290, "Ori and the Blind Forest"), (1057090, "Ori and the Will of the Wisps"), (632470, "Disco Elysium"), (1174180, "Red Dead Redemption 2"), (1794680, "Vampire Survivors"),
];
/// In Steam's lists on this PC, but another account's.
pub const NOT_MINE: (u32, &str) = (424840, "Little Nightmares");

fn seed(n: u32) -> impl FnMut(u32) -> u32 { let mut r = n as u64 * 2654435761 + 1; move |k| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((r >> 33) % k as u64) as u32 } }

/// A colorful picture that differs for every number.
fn picture(to: &Path, w: u32, h: u32, n: u32) {
    let mut r = seed(n);
    let (a, b, step) = ([r(200) + 40, r(200) + 40, r(200) + 40], [r(120), r(120), r(120)], r(20) + 12);
    let img = image::RgbImage::from_fn(w, h, |x, y| { let k = if (x / step + y / step) % 5 == 0 { 40 } else { 0 }; image::Rgb([0, 1, 2].map(|i| ((a[i] * (h - y) + b[i] * y) / h + k).min(255) as u8)) });
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    img.save(to).unwrap();
}
fn logo(to: &Path) { image::RgbaImage::from_fn(160, 60, |x, y| image::Rgba([255, 255, 255, if (x / 10 + y / 20) % 2 == 0 { 255 } else { 0 }])).save(to).unwrap(); }

struct Pc { root: PathBuf, steam: String, now: i64 }
impl Pc {
    fn put(&self, p: &str, s: impl AsRef<[u8]>) { let f = self.root.join("C").join(p); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, s).unwrap(); }
    fn dir(&self, p: &str) { fs::create_dir_all(self.root.join("C").join(p)).unwrap(); }
    /// What the pretend internet answers at this address. Same name as `download` in src/sys/fake.rs looks for.
    fn net(&self, url: &str) -> PathBuf { self.root.join("net").join(url.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(200).collect::<String>()) }
    fn answer(&self, url: &str, v: Value) { fs::write(self.net(url), v.to_string()).unwrap(); }
    fn net_picture(&self, url: &str, n: u32) { let f = self.root.join("net").join("p.jpg"); picture(&f, 320, 180, n); fs::rename(f, self.net(url)).unwrap(); }
}

/// Makes the pretend PC and points Sidewall at it. `name` keeps test programs that run side by side apart.
pub fn build(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pretend-{name}"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("net")).unwrap();
    std::env::set_var("SIDEWALL_FAKE", &root);
    let pc = Pc { root: root.clone(), steam: "Program Files (x86)/Steam".into(), now: sidewall::now() };
    fs::write(root.join("reg.txt"), [format!(r"Software\Valve\Steam\ActiveProcess|ActiveUser|{ACCOUNT}"), format!(r"Software\Epic Games\Unreal Engine\Identifiers|AccountId|{EPIC}")].join("\n")).unwrap();
    steam(&pc);
    epic(&pc);
    others(&pc);
    settings(&pc);
    store(&pc);
    root
}

fn steam(pc: &Pc) {
    let s = &pc.steam;
    let mut times = String::new();
    for &(id, name, days, hours) in STEAM {
        let last = if days == 0 { 0 } else { pc.now - days * DAY };
        pc.put(&format!("{s}/steamapps/appmanifest_{id}.acf"), format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{}\"\n\t\"installdir\"\t\t\"{name}\"\n\t\"LastPlayed\"\t\t\"{last}\"\n}}\n", if id == 291550 { 6 } else { 4 }).replace("\u{ae}\"\n\t\"Last", "\"\n\t\"Last"));
        pc.dir(&format!("{s}/steamapps/common/{}", name.replace([':', '\u{ae}'], "")));
        times += &format!("\"{id}\"\n{{\n\"LastPlayed\"\t\"{last}\"\n\"Playtime\"\t\"{}\"\n}}\n", hours * 60);
        let art = pc.root.join("C").join(s).join(format!("appcache/librarycache/{id}"));
        picture(&art.join("library_hero.jpg"), 640, 207, id); picture(&art.join("library_600x900.jpg"), 200, 300, id); logo(&art.join("logo.png"));
    }
    // Half an entry, and another account's file that can't be read: neither may spoil the rest.
    pc.put(&format!("{s}/steamapps/appmanifest_999.acf"), "\"AppState\" { \"appid\" \"999\"");
    pc.put(&format!("{s}/userdata/2/config/localconfig.vdf"), "\"garbage {{{ ");
    pc.put(&format!("{s}/userdata/{ACCOUNT}/config/localconfig.vdf"), format!("\"UserLocalConfigStore\"\n{{\n\"Software\"\n{{\n\"Valve\"\n{{\n\"Steam\"\n{{\n\"apps\"\n{{\n{times}}}\n}}\n}}\n}}\n}}\n"));
    // Another person who uses this PC. Their hours must not show while this account is signed in.
    let mut theirs = String::new();
    for &(id, _, days, hours) in STEAM {
        let last = if days == 0 { 0 } else { pc.now - (days - 1).max(0) * DAY };
        theirs += &format!("\"{id}\"\n{{\n\"LastPlayed\"\t\"{last}\"\n\"Playtime\"\t\"{}\"\n}}\n", (hours + 500) * 60);
    }
    pc.put(&format!("{s}/userdata/54321/config/localconfig.vdf"), format!("\"UserLocalConfigStore\"\n{{\n\"Software\"\n{{\n\"Valve\"\n{{\n\"Steam\"\n{{\n\"apps\"\n{{\n{theirs}}}\n}}\n}}\n}}\n}}\n"));

    let all: Vec<(u32, &str)> = OWNED.iter().copied().chain([NOT_MINE]).collect();
    let word = |n: u32| n.to_le_bytes().to_vec();
    let text = |s: &str| [s.as_bytes(), &[0]].concat();
    // Names of apps: a header, a table, the words used, then a tree for each.
    let words = ["appinfo", "common", "name", "type"];
    let (mut table, mut body) = (vec![], vec![]);
    for (id, name) in &all {
        let one = [vec![0; 20], vec![0], word(0), vec![0], word(1), vec![1], word(2), text(name), vec![1], word(3), text("Game"), vec![8, 8, 8]].concat();
        table.extend([word(*id), word(body.len() as u32), word(one.len() as u32), vec![0; 68]].concat());
        body.extend(one);
    }
    let list: Vec<u8> = words.iter().flat_map(|w| text(w)).collect();
    pc.put(&format!("{s}/appcache/appinfo/1.vdf"), [word(0x0756_442A), vec![0; 12], word(all.len() as u32), word(table.len() as u32), word(words.len() as u32), word(list.len() as u32), vec![0; 12], table, list, body].concat());
    // One package for each app.
    let mut packs = [word(0x0656_5528), word(1)].concat();
    for (id, _) in &all { packs.extend([word(id + 1), vec![0; 32], vec![0], text(&(id + 1).to_string()), vec![0], text("appids"), vec![2], text("0"), word(*id), vec![8, 8, 8]].concat()); }
    packs.extend(word(u32::MAX));
    pc.put(&format!("{s}/appcache/packageinfo.vdf"), packs);
    let num = |mut n: u64| { let mut v = vec![]; loop { let c = (n & 127) as u8; n >>= 7; if n == 0 { v.push(c); return v; } v.push(c | 128); } };
    let mut mine = vec![8, 1];
    for (id, _) in OWNED { let l = [vec![8], num(*id as u64 + 1), vec![7 << 3], num(512), vec![12 << 3], num(ACCOUNT as u64)].concat(); mine.extend([2 << 3 | 2, l.len() as u8]); mine.extend(l); }
    mine.extend([0; 4]);
    pc.put(&format!("{s}/userdata/{ACCOUNT}/config/licensecache"), sidewall::owned::unscramble(&mine, ACCOUNT));
}

fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(move |i| if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }).collect()
}
fn epic(pc: &Pc) {
    let one = |app: &str, name: &str, dir: &str, main: &str| pc.put(&format!("ProgramData/Epic/EpicGamesLauncher/Data/Manifests/{app}.item"), json!({ "AppName": app, "DisplayName": name, "InstallLocation": format!("C:\\Program Files\\Epic Games\\{dir}"), "CatalogNamespace": format!("ns{app}"), "CatalogItemId": format!("it{app}"), "LaunchExecutable": "Bin/x.exe", "bIsIncompleteInstall": false, "MainGameAppName": main, "AppCategories": ["public", "games", "applications"] }).to_string());
    pc.dir("Program Files/Epic Games/Fortnite"); pc.dir("Program Files/Epic Games/rocketleague");
    one("Fortnite", "Fortnite", "Fortnite", "Fortnite"); one("Sugar", "Rocket League\u{ae}", "rocketleague", "Sugar"); one("DLC1", "Skin pack", "Fortnite", "Fortnite"); one("Gone", "Gone game", "nothere", "Gone");
    pc.put("ProgramData/Epic/EpicGamesLauncher/Data/Manifests/bad.item", "{oops");
    let game = |app: &str, name: &str| json!({ "title": name, "namespace": format!("ns{app}"), "id": "d", "categories": [{ "path": "games" }], "releaseInfo": [{ "appId": app }], "keyImages": [{ "type": "DieselGameBox", "url": format!("https://cdn1.epicgames.com/{app}.jpg") }] });
    let list = json!([game("Fortnite", "Fortnite"), game("Sugar", "Rocket League"), game("Strand", "Death Stranding"), game("Nowhere", "Quiet Harbor"), game("MtMassive", "Star Battle Two")]);
    for app in ["Fortnite", "Sugar", "Strand", "Nowhere", "MtMassive"] { pc.net_picture(&format!("https://cdn1.epicgames.com/{app}.jpg"), app.len() as u32); }
    pc.put("ProgramData/Epic/EpicGamesLauncher/Data/Catalog/catcache.bin", base64(list.to_string().as_bytes()));
    let text = |s: &str| [&(s.len() as u32 + 1).to_le_bytes()[..], s.as_bytes(), &[0]].concat();
    pc.put(&format!("Users/d/AppData/Local/EpicGamesLauncher/Saved/Data/OC_{EPIC}.dat"), [vec![3, 0, 0, 0], text(EPIC), vec![7; 12], text("Sugar"), text("Fortnite"), text("Strand"), text("Nowhere"), vec![0; 24]].concat());
    pc.answer("https://store-content.ak.epicgames.com/api/content/productmapping", json!({ "nsStrand": "death-stranding" }));
}

fn others(pc: &Pc) {
    pc.put("ProgramData/Riot Games/RiotClientInstalls.json", json!({ "rc_default": "C:/Riot Games/Riot Client/RiotClientServices.exe", "rc_live": "C:/Riot Games/Riot Client/RiotClientServices.exe" }).to_string());
    pc.put("Riot Games/Riot Client/RiotClientServices.exe", "x"); pc.put("Riot Games/VALORANT/live/x", "x");
    // League's notes are still here, but the game isn't.
    for (k, d) in [("valorant.live", "VALORANT/live"), ("league_of_legends.live", "League of Legends")] { pc.put(&format!("ProgramData/Riot Games/Metadata/{k}/{k}.product_settings.yaml"), format!("auto_patching_enabled_by_player: true\nproduct_install_full_path: \"C:/Riot Games/{d}\"\nproduct_install_root: \"C:/Riot Games\"\n")); }
    let xbox = |dir: &str, id: &str, exe: &str, name: &str| pc.put(&format!("XboxGames/{dir}/Content/MicrosoftGame.config"), format!("<?xml version=\"1.0\"?><Game configVersion=\"1\"><Identity Name=\"{id}\" Publisher=\"CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US\" Version=\"1.0\"/><ExecutableList><Executable Name=\"{exe}\" Id=\"Game\"/></ExecutableList><ShellVisuals DefaultDisplayName=\"{name}\"/></Game>"));
    pc.dir("XboxGames/GameSave");
    xbox("Palworld", "Pocketpair.Palworld", "Palworld-WinGDK-Shipping.exe", "Palworld"); xbox("Minecraft- Java Edition", "Microsoft.4297127D64EC6", "Minecraft.exe", "ms-resource:AppName");
    pc.put(".GamingRoot", [b"RGBX".to_vec(), vec![1, 0, 0, 0], "XboxGames\0".encode_utf16().flat_map(|w| w.to_le_bytes()).collect()].concat());
    let prism = "Users/d/AppData/Roaming/PrismLauncher";
    for (id, name, days, hours) in [("Cozy Vale", "Cozy Vale", 0, 84), ("Tiny-v0.1", "Tiny v0.1", 4, 0), ("Far-Lands", "Far Lands", 12, 31), ("Red_Brick", "Red Brick", 200, 3)] { pc.put(&format!("{prism}/instances/{id}/instance.cfg"), format!("[General]\nConfigVersion=1.2\nname={name}\nlastLaunchTime={}000\ntotalTimePlayed={}\n", pc.now - days * DAY, hours * 3600)); }
    pc.put(&format!("{prism}/prismlauncher.cfg"), "[General]\nInstanceDir=instances\n");
    pc.put("Users/d/AppData/Local/Programs/PrismLauncher/prismlauncher.exe", "x");
    for s in ["Roblox/Roblox Player", "FiveM", "RedM", "Prism Launcher", "CurseForge", "Modrinth App", "Discord"] { pc.put(&format!("Users/d/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/{s}.lnk"), "x"); }
}

fn settings(pc: &Pc) {
    let valve = |list: &[(&str, &str)]| format!("\"config\"\r\n{{\r\n{}}}\r\n", list.iter().map(|(k, v)| format!("\t\"setting.{k}\"\t\t\"{v}\"\r\n")).collect::<String>());
    let user = format!("{}/userdata/{ACCOUNT}", pc.steam);
    pc.put(&format!("{user}/730/local/cfg/cs2_video.txt"), valve(&[("mat_vsync", "1"), ("shaderquality", "1"), ("videocfg_shadow_quality", "2"), ("videocfg_fsr_detail", "0")]));
    pc.put(&format!("{user}/1422450/local/cfg/video.txt"), valve(&[("mat_vsync", "1"), ("r_citadel_motion_blur", "1"), ("r_depth_of_field", "true"), ("r_citadel_ssao_quality", "2"), ("r_citadel_shadow_quality", "3"), ("r_low_latency", "0")]));
    // Someone else who played here long ago. The newest one is the one that counts.
    pc.put(&format!("{}/userdata/77/730/local/cfg/cs2_video.txt", pc.steam), valve(&[("mat_vsync", "1")]));
    let old = fs::File::options().write(true).open(pc.root.join("C").join(&pc.steam).join("userdata/77/730/local/cfg/cs2_video.txt")).unwrap();
    old.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)).unwrap();
    pc.put("Users/d/Saved Games/Respawn/Apex/local/videoconfig.txt", valve(&[("mat_vsync_mode", "1"), ("volumetric_lighting", "1"), ("ssao_quality", "2"), ("shadow_enable", "1"), ("cl_ragdoll_maxcount", "8"), ("dvs_enable", "1")]));
    for (project, dir) in [("DeadByDaylight", format!("{}/steamapps/common/Dead by Daylight", pc.steam)), ("FortniteGame", "Program Files/Epic Games/Fortnite".into()), ("ReadyOrNot", format!("{}/steamapps/common/Ready or Not", pc.steam))] {
        for d in ["Binaries/Win64", "Content"] { pc.dir(&format!("{dir}/{project}/{d}")); }
        pc.dir(&format!("{dir}/Engine/Binaries"));
        pc.put(&format!("Users/d/AppData/Local/{project}/Saved/Config/Windows/GameUserSettings.ini"), "[ScalabilityGroups]\r\nsg.ShadowQuality=2\r\nsg.EffectsQuality=3\r\nsg.FoliageQuality=1\r\n\r\n[/Script/Engine.GameUserSettings]\r\nbUseVSync=True\r\nbMotionBlur=True\r\nFrameRateLimit=0.000000\r\nbUseDynamicResolution=True\r\n[/Script/X.FortAudioGameUserSettings]\r\nbUseVSync=True\r\n");
    }
    pc.put("Users/d/AppData/Roaming/PrismLauncher/instances/Cozy Vale/minecraft/options.txt", "version:3953\nenableVsync:true\nmaxFps:120\nsimulationDistance:12\nbiomeBlendRadius:5\nentityShadows:true\nmipmapLevels:4\nrenderDistance:32\nlang:en_us\n");
}

fn store(pc: &Pc) {
    const API: &str = "https://store.steampowered.com/api";
    const A: &[&str] = &["Iron", "Ember", "Lost", "Salt", "Moon", "Paper", "Glass", "Hollow", "Signal", "Copper", "Winter", "Velvet", "Orbit", "Harbor", "Static", "Thorn", "Lantern"];
    const B: &[&str] = &["Harbor", "Protocol", "Kingdom", "Runners", "Garden", "Circuit", "Tactics", "Depths", "Racers", "Saga", "Frontier"];
    // Different for every number, so no two rows are thought to be the same game.
    let name = |n: u32| format!("{} {}{}", A[n as usize % A.len()], B[n as usize % B.len()], if n % 3 == 0 { "\u{2122}" } else { "" });
    let mut count = 0;
    let mut item = |id: u32, name: String, price: i64, off: i64| {
        count += 1;
        let url = format!("https://shared.akamai.steamstatic.com/store/pic{count}.jpg");
        pc.net_picture(&url, id);
        // The game's own page: words and five screenshots.
        let shots: Vec<Value> = (0..5).map(|q| json!({ "id": q, "path_full": format!("https://shared.akamai.steamstatic.com/store/shot{}_{q}.jpg", id % 4) })).collect();
        pc.answer(&format!("{API}/appdetails?appids={id}&cc=US&l=english"), json!({ id.to_string(): { "success": true, "data": { "name": name, "short_description": "Build a railway across a frozen world, one stubborn mile at a time.", "genres": [{ "description": "Action" }], "release_date": { "coming_soon": false, "date": "Nov 4, 2025" }, "developers": ["Paper Lantern Games"], "screenshots": shots } } }));
        json!({ "id": id, "type": 0, "name": name, "discounted": off > 0, "discount_percent": off, "original_price": if price > 0 { json!(price) } else { Value::Null }, "final_price": price * (100 - off) / 100, "currency": "USD", "large_capsule_image": url })
    };
    let deals: Vec<Value> = (0..12).map(|i| item(1000 + i, name(i), 1999, [20, 50, 75, 90][i as usize % 4])).collect();
    let new: Vec<Value> = (0..14).map(|i| item(3000 + i, name(40 + i), 2999, 0)).collect();
    let soon: Vec<Value> = (0..8).map(|i| item(4000 + i, name(60 + i), 0, 0)).collect();
    let picked: Vec<Value> = (0..7).map(|i| item(6000 + i, name(20 + i), 4999, if i % 3 == 0 { 40 } else { 0 })).collect();
    let deck = json!({ "id": 99, "type": 0, "name": "Steam Deck", "final_price": 39900, "original_price": 39900, "currency": "USD", "large_capsule_image": "" });
    let new: Vec<Value> = [deck].into_iter().chain(new).collect();
    pc.answer(&format!("{API}/featuredcategories?l=english&cc=US"), json!({ "specials": { "items": deals }, "new_releases": { "items": new }, "coming_soon": { "items": soon }, "status": 1 }));
    pc.answer(&format!("{API}/featured?l=english&cc=US"), json!({ "large_capsules": picked }));
    for g in 0..4 { for q in 0..5 { pc.net_picture(&format!("https://shared.akamai.steamstatic.com/store/shot{g}_{q}.jpg"), g * 10 + q); } }

    // Two lists that are only names and pictures, with prices looked up afterwards.
    let free: Vec<(u32, String)> = [(730, "Counter-Strike 2".to_string()), (8000, "Trial Only".into())].into_iter().chain((0..18).map(|i| (8001 + i, format!("Free {}", name(80 + i))))).collect();
    let top: Vec<(u32, String)> = [(1245620, "ELDEN RING".to_string())].into_iter().chain((0..20).map(|i| (9000 + i, name(100 + i)))).collect();
    for (what, l) in [("&maxprice=free", &free), ("", &top)] {
        pc.answer(&format!("https://store.steampowered.com/search/results/?filter=topsellers{what}&category1=998&json=1&count=25&l=english"), json!({ "items": l.iter().map(|(i, n)| json!({ "name": n, "logo": format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{i}/ab/capsule_sm_120.jpg?t=1") })).collect::<Vec<_>>() }));
        for (i, _) in l { pc.net_picture(&format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{i}/capsule_616x353.jpg"), *i); }
    }
    let prices = |ids: Vec<u32>, price: &dyn Fn(u32) -> Value| pc.answer(&format!("{API}/appdetails?appids={}&filters=price_overview&cc=US", ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")), Value::Object(ids.iter().map(|i| (i.to_string(), json!({ "success": true, "data": price(*i) }))).collect()));
    prices(free.iter().skip(1).map(|x| x.0).collect(), &|i| if i == 8000 { json!({ "price_overview": { "currency": "USD", "initial": 2999, "final": 2999, "discount_percent": 0 } }) } else { json!([]) });
    prices(top.iter().map(|x| x.0).collect(), &|_| json!({ "price_overview": { "currency": "USD", "initial": 4000, "final": 3000, "discount_percent": 25 } }));

    let day = |d: i64| chrono::DateTime::from_timestamp(pc.now + d * DAY, 0).unwrap().format("%Y-%m-%dT16:00:00.000Z").to_string();
    let gift = |n: u32, title: &str, now: Option<(i64, i64)>, next: Option<(i64, i64)>, slug: &str, price: i64| {
        let url = format!("https://cdn1.epicgames.com/gift{n}.jpg"); pc.net_picture(&url, 500 + n);
        let offer = |o: Option<(i64, i64)>| o.map(|(a, b)| json!([{ "promotionalOffers": [{ "startDate": day(a), "endDate": day(b), "discountSetting": { "discountType": "PERCENTAGE", "discountPercentage": 0 } }] }])).unwrap_or(json!([]));
        json!({ "title": title, "description": "A walk nobody has finished.", "productSlug": null, "keyImages": [{ "type": "OfferImageWide", "url": url }], "price": { "totalPrice": { "originalPrice": price, "discountPrice": 0, "currencyCode": "USD" } }, "catalogNs": { "mappings": if slug.is_empty() { json!([]) } else { json!([{ "pageSlug": slug }]) } }, "offerMappings": [],
            "promotions": if now.is_none() && next.is_none() { Value::Null } else { json!({ "promotionalOffers": offer(now), "upcomingPromotionalOffers": offer(next) }) } })
    };
    pc.answer("https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=US&allowCountries=US", json!({ "data": { "Catalog": { "searchStore": { "elements": [gift(1, "Mystery Game 13", None, Some((8, 9)), "", 0), gift(2, "Unbeaten Path", Some((-1, 1)), None, "unbeaten-path-1a2b", 2499), gift(3, "Not on offer", None, None, "zz", 999)] } } } }));

    let mut hit = |id: u32, name: &str, price: Option<(i64, i64)>| { let u = format!("https://shared.akamai.steamstatic.com/store/tiny{id}.jpg"); pc.net_picture(&u, id); item(id, name.into(), 5999, 0); let mut v = json!({ "type": "app", "name": name, "id": id, "tiny_image": u }); if let Some((a, b)) = price { v["price"] = json!({ "currency": "USD", "initial": a, "final": b }); } v };
    pc.answer(&format!("{API}/storesearch/?term=elden&l=english&cc=US"), json!({ "total": 3, "items": [hit(1245620, "ELDEN RING", Some((5999, 3599))), hit(2622380, "ELDEN RING NIGHTREIGN", Some((3999, 3999))), hit(555, "Eldenlike Free", None)] }));
}
