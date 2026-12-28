//! Runs on the pretend PC in src/sys/fake.rs: everywhere but Windows, and there with `--features pretend`.
#![cfg(any(not(windows), feature = "pretend"))]
//! Undo written down by version 2 still works, and a setting changed by hand since is left alone.
use sidewall::{store::UndoStep, tuner::undo};
#[test] fn version_two_history_still_undoes() {
    let f = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("pal/GameUserSettings.ini"); std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    let keys = ["ShadowQuality", "EffectsQuality", "FoliageQuality", "ShadingQuality", "ReflectionQuality", "PostProcessQuality", "GlobalIlluminationQuality"];
    let list: Vec<_> = keys.iter().map(|k| serde_json::json!({ "File": f.to_string_lossy(), "Kind": "Ini", "Section": "ScalabilityGroups", "Key": format!("sg.{k}"), "Copy": 0, "Old": "3", "New": "1" })).collect();
    let steps: Vec<UndoStep> = serde_json::from_value(list.into()).unwrap();
    let make = |v: &str, shadow: &str| format!("[/Script/Pal.PalGameLocalSettings]\r\nsg.ShadowQuality=7\r\n[ScalabilityGroups]\r\n{}[/Script/Engine.GameUserSettings]\r\nbUseVSync=True\r\n", keys.iter().map(|k| format!("sg.{k}={}\r\n", if *k == "ShadowQuality" { shadow } else { v })).collect::<String>());
    std::fs::write(&f, make("1", "1")).unwrap();
    assert_eq!(undo(&steps).unwrap(), 7);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), make("3", "3"));
    std::fs::write(&f, make("1", "2")).unwrap();
    assert_eq!(undo(&steps).unwrap(), 6);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), make("3", "2"));
}
