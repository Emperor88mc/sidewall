//! Runs on the pretend PC in src/sys/fake.rs: everywhere but Windows, and there with `--features pretend`.
#![cfg(any(not(windows), feature = "pretend"))]
//! GOG, EA and Battle.net, on a pretend PC of their own.
use std::fs;
#[test]
fn other_launchers() {
    let r = std::env::temp_dir().join("sidewall-launchers"); let _ = fs::remove_dir_all(&r);
    std::env::set_var("SIDEWALL_FAKE", &r);
    let put = |p: &str, s: &str| { let f = r.join("C").join(p); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, s).unwrap(); };
    for p in ["GOG/Witcher/bin/witcher3.exe", "GOG/Galaxy/GalaxyClient.exe", "GOG/DLC/x.dat", "EA/Titanfall2/Titanfall2.exe", "EA/Trial/t.exe", "Steam/steamapps/common/It Takes Two/a.exe", "Battle.net/Battle.net.exe", "OW/Overwatch.exe", "Ubi/Far Cry 5/bin/FarCry5.exe", "Ubi/Far Cry 5/bin/CrashReporter.exe", "Ubi/Far Cry 5/unins000.exe"] { put(p, "x"); }
    put("EA/Titanfall2/__Installer/installerdata.xml", r#"<DiPManifest><runtime><launcher uid="1"><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\Respawn\Titanfall2\Install Dir]Titanfall2_trial.exe</filePath><trial>1</trial></launcher><launcher uid="2"><name locale="en_US">Titanfall 2</name><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\Respawn\Titanfall2\Install Dir]Titanfall2.exe</filePath><trial>0</trial></launcher></runtime></DiPManifest>"#);
    put("EA/Trial/__Installer/installerdata.xml", r#"<launcher><filePath>[X]..\..\evil.exe</filePath></launcher>"#);
    fs::write(r.join("reg.txt"), [
        r"SOFTWARE\GOG.com\Games\1207664663|gameName|The Witcher 3: Wild Hunt", r"SOFTWARE\GOG.com\Games\1207664663|path|C:\GOG\Witcher", r"SOFTWARE\GOG.com\Games\1207664663|exe|C:\GOG\Witcher\bin\witcher3.exe",
        r"SOFTWARE\GOG.com\Games\99|gameName|Some DLC", r"SOFTWARE\GOG.com\Games\99|path|C:\GOG\DLC", r"SOFTWARE\GOG.com\Games\99|dependsOn|1207664663",
        r"SOFTWARE\GOG.com\GalaxyClient\paths|client|C:\GOG\Galaxy",
        r"SOFTWARE\EA Games\Titanfall2|Install Dir|C:\EA\Titanfall2\", r"SOFTWARE\EA Games\Titanfall2|DisplayName|Titanfall™ 2", r"SOFTWARE\EA Games\Trial|Install Dir|C:\EA\Trial", r"SOFTWARE\EA Games\ITT|Install Dir|C:\Steam\steamapps\common\It Takes Two",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Battle.net|InstallLocation|C:\Battle.net", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Overwatch|InstallLocation|C:\OW", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Hearthstone|InstallLocation|C:\gone", r"SOFTWARE\Ubisoft\Launcher\Installs\1803|InstallDir|C:/Ubi/Far Cry 5/"].join("\n")).unwrap();
    let mut g = sidewall::scan::scan().games; g.sort_by(|a, b| a.id.cmp(&b.id));
    let got: Vec<_> = g.iter().map(|g| (g.id.as_str(), g.name.as_str(), g.ways.len())).collect();
    assert_eq!(got, [("bnet:Pro", "Overwatch", 2), ("ea:titanfall2", "Titanfall 2", 1), ("gog:1207664663", "The Witcher 3: Wild Hunt", 2), ("ubisoft:1803", "Far Cry 5", 1)]);
    // Ubisoft never says what its games run as, so it is worked out from the folder, leaving out what isn't the game.
    assert_eq!(g[3].processes, ["FarCry5"]); assert_eq!(g[2].processes, ["witcher3"]);
    assert_eq!(g[0].ways[0].args, "--exec=\"launch Pro\""); assert!(g[1].ways[0].target.ends_with("Titanfall2.exe")); assert!(g[2].ways[1].args.starts_with("/command=runGame /gameId=1207664663 /path=\""));

    // Nobody signed in to Steam: play time still comes from every account, keeping the largest numbers.
    let r = std::env::temp_dir().join("sidewall-steam-hours"); let _ = fs::remove_dir_all(&r);
    std::env::set_var("SIDEWALL_FAKE", &r);
    let put = |p: &str, s: &str| { let f = r.join("C").join(p); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, s).unwrap(); };
    let steam = "Program Files (x86)/Steam";
    put(&format!("{steam}/steamapps/appmanifest_730.acf"), "\"AppState\"\n{\n\t\"appid\"\t\t\"730\"\n\t\"name\"\t\t\"Counter-Strike 2\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"installdir\"\t\t\"Counter-Strike 2\"\n}\n");
    fs::create_dir_all(r.join("C").join(steam).join("steamapps/common/Counter-Strike 2")).unwrap();
    let times = |mins: i64, last: i64| format!("\"UserLocalConfigStore\"\n{{\n\"Software\"\n{{\n\"Valve\"\n{{\n\"Steam\"\n{{\n\"apps\"\n{{\n\"730\"\n{{\n\"LastPlayed\"\t\"{last}\"\n\"Playtime\"\t\"{mins}\"\n}}\n}}\n}}\n}}\n}}\n}}\n");
    put(&format!("{steam}/userdata/111/config/localconfig.vdf"), &times(60, 100));
    put(&format!("{steam}/userdata/222/config/localconfig.vdf"), &times(180, 200));
    // Steam is signed out, but 111 was the last account. That must not hide 222's hours.
    put(&format!("{steam}/config/loginusers.vdf"), "\"users\"\n{\n\"76561197960265839\"\n{\n\"MostRecent\"\t\t\"1\"\n}\n\"76561197960265950\"\n{\n\"MostRecent\"\t\t\"0\"\n}\n}\n");
    fs::write(r.join("reg.txt"), r"Software\Valve\Steam\ActiveProcess|ActiveUser|0").unwrap();
    let g = sidewall::scan::scan().games.into_iter().find(|g| g.id == "steam:730").expect("Counter-Strike 2");
    assert_eq!((g.seconds, g.last), (180 * 60, 200));
}
