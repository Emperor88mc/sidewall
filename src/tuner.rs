//! Knows which settings matter in which game. It works on the same settings files the game's own
//! video menu writes, and never touches a running game, its memory or its program files.
use crate::{scan::{dirs, files, Game}, settings::{Kind, Settings}, store::UndoStep, sys::{self, Folder}};
use std::{collections::HashSet, fs, io, path::{Path, PathBuf}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goal { Fps, Balanced, Looks }
impl Goal {
    pub fn id(self) -> &'static str { match self { Goal::Fps => "fps", Goal::Balanced => "balanced", Goal::Looks => "looks" } }
    pub fn from(s: &str) -> Goal { match s { "fps" => Goal::Fps, "looks" => Goal::Looks, _ => Goal::Balanced } }
    pub fn label(self) -> &'static str { match self { Goal::Fps => "Highest FPS", Goal::Balanced => "Balanced", Goal::Looks => "Best looking" } }
    pub fn step(self, by: i32) -> Goal { [Goal::Fps, Goal::Balanced, Goal::Looks][(self as i32 + by).rem_euclid(3) as usize] }
}

#[derive(Clone, Default, Debug)]
pub struct Hardware { pub gpu: String, pub ram_gb: u64, pub hz: u32 }
impl Hardware { fn nvidia(&self) -> bool { self.gpu.to_uppercase().contains("NVIDIA") } }

#[derive(Clone, Debug, Default)]
pub struct Advice { pub key: String, pub title: String, pub why: String, pub now: String, pub want: String, pub good: bool, pub optional: bool }

#[derive(Clone, Debug)]
pub struct Report { pub goal: Goal, pub file: Option<PathBuf>, pub items: Vec<Advice>, pub tips: Vec<&'static str>, pub note: &'static str }
impl Report { pub fn open(&self) -> usize { self.items.iter().filter(|i| !i.good && !i.optional).count() } }

#[derive(Clone, Copy, PartialEq)]
enum Fine { Exact, AtMost, AtLeast, Ladder, Cap }

#[derive(Clone)]
struct Rule { key: String, title: &'static str, why: &'static str, want: [Option<String>; 3], fine: Fine, names: &'static [&'static str], optional: bool }

const QUALITY: &[&str] = &["Low", "Medium", "High", "Very high"];
const UE: &[&str] = &["Low", "Medium", "High", "Epic", "Cinematic"];
const LEVELS: &[&str] = &["Off", "Low", "Medium", "High"];
const OFF_ON: &[&str] = &["Off", "On"];
const REFLEX: &[&str] = &["Off", "On", "On + Boost", "On + Boost"];

/// want: values for FPS, balanced, looks. "" means any value is fine for that goal.
fn rule(key: &str, title: &'static str, why: &'static str, want: [&str; 3], fine: Fine, names: &'static [&'static str]) -> Rule {
    Rule { key: key.into(), title, why, want: want.map(|w| (!w.is_empty()).then(|| w.to_string())), fine, names, optional: false }
}
use Fine::*;
const VSYNC: &str = "Makes your mouse feel late.";
const REFLEX_WHY: &str = "Shortens the time between your click and the shot.";

fn counter_strike(hw: &Hardware) -> Vec<Rule> {
    let mut r = vec![rule("setting.mat_vsync", "V-Sync", "Makes your mouse feel late unless it's paired with G-Sync and Reflex.", ["0", "", ""], Exact, OFF_ON)];
    if hw.nvidia() { r.push(rule("setting.r_low_latency", "NVIDIA Reflex", REFLEX_WHY, ["1", "1", "1"], AtLeast, REFLEX)); }
    r.extend([
        rule("setting.videocfg_particle_detail", "Particle detail", "Smoke, fire and explosions cost frames exactly when a fight starts.", ["0", "1", "3"], Ladder, QUALITY),
        rule("setting.videocfg_hdr_detail", "High dynamic range", "Performance mode is faster and you won't spot the difference mid-round.", ["-1", "", "3"], Ladder, QUALITY),
        rule("setting.shaderquality", "Shader detail", "Costs frames for fancier surfaces.", ["0", "0", "1"], Ladder, &["Low", "High"]),
        rule("setting.videocfg_ao_detail", "Ambient occlusion", "Soft corner shadows. Pretty, slow, no help in a fight.", ["0", "0", "2"], Ladder, LEVELS),
        rule("setting.videocfg_parallax_detail", "Parallax mapping", "Fake depth on walls and floors.", ["0", "0", ""], Exact, OFF_ON),
        rule("setting.videocfg_shadow_quality", "Shadow quality", "The one to keep up: on Low you miss enemy shadows that others can see.", ["1", "1", "3"], AtLeast, QUALITY),
        rule("setting.videocfg_dynamic_shadows", "Dynamic shadows", "Shows shadows from every light, which gives players away.", ["1", "1", "1"], AtLeast, &["Sun only", "All"]),
        rule("setting.videocfg_fsr_detail", "Upscaling", "Blurs the picture. Only worth it on a weak graphics card.", ["0", "0", "0"], Exact, &["Off", "On", "On", "On", "On"]),
    ]);
    r
}

fn deadlock(hw: &Hardware) -> Vec<Rule> {
    let mut r = vec![
        rule("setting.r_citadel_motion_blur", "Motion blur", "Smears the screen when you turn.", ["0", "0", ""], Exact, OFF_ON),
        rule("setting.r_depth_of_field", "Depth of field", "Blurs the background. Costs frames and hides people.", ["false", "false", ""], Exact, OFF_ON),
        rule("setting.r_citadel_ssao_quality", "Ambient occlusion", "Soft corner shadows. One of the heavier settings here.", ["0", "1", "3"], Ladder, LEVELS),
        rule("setting.r_citadel_shadow_quality", "Shadow quality", "Heavy in team fights.", ["0", "1", "2"], Ladder, QUALITY),
        rule("setting.r_citadel_fog_quality", "Fog quality", "Mostly scenery.", ["0", "", "1"], Ladder, QUALITY),
        rule("setting.r_post_bloom", "Bloom", "Glow around bright things. Clutters big fights.", ["false", "", ""], Exact, OFF_ON),
        rule("setting.r_effects_bloom", "Effects bloom", "The same glow, on abilities.", ["false", "", ""], Exact, OFF_ON),
        rule("setting.r_arealights", "Area lights", "Softer lighting that costs frames.", ["false", "", "true"], Exact, OFF_ON),
        rule("setting.mat_vsync", "V-Sync", VSYNC, ["0", "", ""], Exact, OFF_ON),
    ];
    if hw.nvidia() { r.push(rule("setting.r_low_latency", "NVIDIA Reflex", REFLEX_WHY, ["1", "1", "1"], AtLeast, REFLEX)); }
    r
}

fn apex() -> Vec<Rule> {
    vec![
        rule("setting.mat_vsync_mode", "V-Sync", VSYNC, ["0", "", ""], Exact, &["Off", "On", "On", "On"]),
        rule("setting.volumetric_lighting", "Volumetric lighting", "Sun shafts. Heavy, and they hide players.", ["0", "0", "1"], Exact, OFF_ON),
        rule("setting.ssao_quality", "Ambient occlusion", "Soft corner shadows. One of the heaviest settings in Apex.", ["0", "1", "3"], Ladder, LEVELS),
        rule("setting.shadow_enable", "Spot shadows", "Extra shadows from lamps and effects.", ["0", "", "1"], Exact, OFF_ON),
        rule("setting.r_createmodeldecals", "Marks on characters", "Hit marks drawn on people. Pure decoration.", ["0", "", "1"], Exact, OFF_ON),
        rule("setting.cl_ragdoll_maxcount", "Ragdolls", "Physics on bodies. Pure decoration.", ["0", "", ""], AtMost, &[]),
        rule("setting.dvs_enable", "Adaptive resolution", "Quietly blurs the picture when things get busy.", ["0", "0", "0"], Exact, OFF_ON),
    ]
}

fn unreal(hw: &Hardware) -> Vec<Rule> {
    let cap = if hw.hz > 0 { format!("{}.000000", hw.hz) } else { String::new() };
    let mut r = vec![];
    if hw.nvidia() { r.push(rule("ReflexMode", "NVIDIA Reflex", REFLEX_WHY, ["1", "1", "1"], AtLeast, REFLEX)); }
    r.extend([
        rule("bUseVSync", "V-Sync", VSYNC, ["False", "", ""], Exact, OFF_ON),
        rule("bMotionBlur", "Motion blur", "Smears the screen when you turn.", ["False", "False", ""], Exact, OFF_ON),
        rule("bRayTracing", "Ray tracing", "The heaviest setting there is.", ["False", "False", ""], Exact, OFF_ON),
        rule("bRayTracingEnabled", "Ray tracing", "The heaviest setting there is.", ["False", "False", ""], Exact, OFF_ON),
        rule("bUseDynamicResolution", "Dynamic resolution", "Quietly blurs the picture when things get busy.", ["False", "False", "False"], Exact, OFF_ON),
        rule("FrameRateLimit", "Frame limit", "Frames past what your monitor can show only make heat and noise. A steady cap feels smoother in slower games.", ["", "", &cap], Cap, &[]),
    ]);
    for pre in ["sg.", ""] {
        for (k, t, w, v) in [
            ("GlobalIlluminationQuality", "Global illumination", "Bounced light. Usually the heaviest quality setting.", ["0", "1", "3"]),
            ("ShadowQuality", "Shadows", "Heavy on both the processor and the graphics card.", ["0", "1", "3"]),
            ("ReflectionQuality", "Reflections", "Expensive for what you notice while moving.", ["0", "1", "3"]),
            ("PostProcessQuality", "Post-processing", "Bloom, blur and film effects on top of the picture.", ["0", "1", "3"]),
            ("EffectsQuality", "Effects", "Explosions and particles, which hit when you need frames most.", ["0", "2", "3"]),
            ("FoliageQuality", "Foliage", "Grass and leaves. Also hides people.", ["0", "2", "3"]),
            ("ShadingQuality", "Shading", "Surface detail.", ["1", "2", "3"]),
        ] { r.push(rule(&format!("{pre}{k}"), t, w, v, Ladder, UE)); }
    }
    r
}

fn minecraft() -> Vec<Rule> {
    let mut r = vec![
        rule("enableVsync", "V-Sync", "Holds your frames down to the monitor's speed and makes the mouse feel late.", ["false", "", ""], Exact, OFF_ON),
        rule("maxFps", "Frame limit", "Lets the game run as fast as it can.", ["260", "", ""], AtLeast, &[]),
        rule("simulationDistance", "Simulation distance", "How far away mobs and crops keep moving. Heavy on the processor, and you can't see it.", ["8", "10", ""], AtMost, &[]),
        rule("biomeBlendRadius", "Biome blend", "Smooths grass color between biomes. Causes hitches while new land loads.", ["1", "2", ""], AtMost, &[]),
        rule("entityShadows", "Entity shadows", "Round shadows under mobs. Adds up on a busy farm.", ["false", "", ""], Exact, OFF_ON),
        rule("mipmapLevels", "Mipmaps", "Keep these on. They stop far blocks shimmering and cost nearly nothing.", ["4", "4", "4"], AtLeast, &[]),
    ];
    r[5].optional = true;
    r
}

struct Plan { file: PathBuf, kind: Kind, rules: Vec<Rule>, processes: Vec<String>, note: &'static str }
fn procs(p: &[&str]) -> Vec<String> { p.iter().map(|s| s.to_string()).collect() }

fn valve(root: Option<&Path>, app: &str, name: &str, rules: Vec<Rule>, processes: &[&str]) -> Option<Plan> {
    // Several Steam accounts can share a PC. The one that played last is the one that matters.
    let dir = dirs(&root?.join("userdata")).into_iter().map(|u| u.join(app).join("local").join("cfg")).filter(|d| d.join(name).is_file())
        .max_by_key(|d| files(d).iter().filter_map(|f| fs::metadata(f).ok()?.modified().ok()).max())?;
    Some(Plan { file: dir.join(name), kind: Kind::Valve, rules, processes: procs(processes), note: "" })
}

/// Unreal Engine games all lay themselves out the same way, so this covers any of them, including ones not installed yet.
fn unreal_plan(g: &Game, hw: &Hardware) -> Option<Plan> {
    if g.dir.as_os_str().is_empty() { return None; }
    dirs(&g.dir).into_iter().find_map(|sub| {
        let project = sub.file_name()?.to_string_lossy().into_owned();
        if !sub.join("Binaries").is_dir() || !sub.join("Content").is_dir() || project.eq_ignore_ascii_case("engine") { return None; }
        let cfg = sys::folder(Folder::LocalAppData).join(&project).join("Saved").join("Config");
        let file = dirs(&cfg).into_iter().map(|d| d.join("GameUserSettings.ini")).filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok())?;
        // The game's real program names don't always match its folder.
        let mut processes = vec![format!("{project}*")];
        let short = project.replace("Game", "");
        if !short.is_empty() { processes.push(format!("{short}Client*")); }
        for d in dirs(&sub.join("Binaries")) { processes.extend(files(&d).iter().filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).filter_map(|f| Some(f.file_stem()?.to_string_lossy().into_owned()))); }
        Some(Plan { file, kind: Kind::Ini, rules: unreal(hw), processes, note: if project == "FortniteGame" { "Fortnite can sync settings from your account. If it changes them back, set them once in its own menu." } else { "" } })
    })
}

fn tips(name: &str) -> Vec<&'static str> {
    match name {
        "VALORANT" => vec!["Turn on Multithreaded Rendering.", "Set NVIDIA Reflex Low Latency to On + Boost.", "Put Material, Texture, Detail and UI Quality on Low, and turn V-Sync off."],
        "Tom Clancy's Rainbow Six Siege" => vec!["Turn NVIDIA Reflex on and V-Sync off.", "Put Shadows, Reflections, Ambient Occlusion and Lens Effects at their lowest.", "Keep Texture Quality high if you like. It uses video memory, not frames."],
        "Rocket League" => vec!["Set Frames Per Second to Uncapped, or a little above your monitor's speed.", "Turn off Motion Blur, Bloom, Lens Flares, Light Shafts and Weather Effects.", "Turn V-Sync off."],
        "Overwatch" => vec!["Turn NVIDIA Reflex on and Reduce Buffering on.", "Use the Low graphics preset, then raise Texture Quality if you want.", "Turn V-Sync and Triple Buffering off."],
        "Counter-Strike 2" => vec!["In Advanced Video, turn Boost Player Contrast on. It makes players stand out.", "If your monitor has G-Sync, Valve recommends G-Sync, V-Sync and Reflex all on together instead of V-Sync off."],
        "Roblox" => vec!["In a game, open Settings, set Graphics Mode to Manual and lower Graphics Quality.", "Raise Maximum Frame Rate in the same menu."],
        _ => vec![],
    }
}

pub fn default_goal(name: &str) -> Goal {
    match name {
        "Counter-Strike 2" | "VALORANT" | "Tom Clancy's Rainbow Six Siege" | "Apex Legends" | "Overwatch" | "Fortnite" | "Rocket League" | "Deadlock" | "Paladins" | "Brawlhalla" | "Intruder" | "Marvel Rivals" | "League of Legends" | "Rust" | "Hunt: Showdown 1896" => Goal::Fps,
        "Sid Meier's Civilization VI" | "Red Dead Redemption 2" | "RedM" | "Tabletop Simulator" | "Terraria" | "Subnautica 2" | "The Binding of Isaac: Rebirth" | "Cyberpunk 2077" | "Elden Ring" => Goal::Looks,
        _ => Goal::Balanced,
    }
}

fn num(s: &str) -> Option<f64> { s.trim().parse::<f64>().ok().filter(|n| n.is_finite()) }
fn flag(s: &str) -> Option<bool> { match s.trim().to_lowercase().as_str() { "true" => Some(true), "false" => Some(false), _ => None } }

/// A number only ever replaces a number, and on/off only on/off. Anything else means the game changed its format.
fn same_kind(now: &str, want: &str) -> bool { num(now).is_some() && num(want).is_some() || flag(now).is_some() && flag(want).is_some() }

fn is_fine(r: &Rule, now: &str, want: &str, goal: Goal) -> bool {
    if now.trim().eq_ignore_ascii_case(want) { return true; }
    let (Some(n), Some(w)) = (num(now), num(want)) else { return false };
    match r.fine {
        Exact => n == w,
        AtMost => n <= w,
        AtLeast => n >= w,
        // Too high is the problem when chasing frames, too low when chasing looks.
        Ladder => if goal == Goal::Looks { n >= w } else { n <= w },
        Cap => n > 0.0 && n <= w,
    }
}

fn say(r: &Rule, v: &str) -> String {
    if r.key == "setting.videocfg_hdr_detail" { return if v == "-1" { "Performance" } else { "Quality" }.into(); }
    if let Some(b) = flag(v) { return if b { "On" } else { "Off" }.into(); }
    let n = num(v).unwrap_or(0.0);
    match r.key.as_str() {
        "FrameRateLimit" => if n <= 0.0 { "None".into() } else { format!("{n:.0} fps") },
        "maxFps" => if n >= 260.0 { "Unlimited".into() } else { format!("{n:.0} fps") },
        _ => if n >= 0.0 && n.fract() == 0.0 { r.names.get(n as usize).map(|s| s.to_string()) } else { None }.unwrap_or(v.into()),
    }
}

pub struct Tuner { pub hw: Hardware, pub steam: Option<PathBuf> }

impl Tuner {
    fn plan(&self, g: &Game) -> Option<Plan> {
        let has = |a: &str| g.app_ids.iter().any(|x| x == a);
        let root = self.steam.as_deref();
        if has("730") { return valve(root, "730", "cs2_video.txt", counter_strike(&self.hw), &["cs2"]); }
        if has("1422450") {
            return valve(root, "1422450", "video.txt", deadlock(&self.hw), &["deadlock", "project8"]).or_else(|| {
                let file = g.dir.join("game").join("citadel").join("cfg").join("video.txt"); // older installs keep it with the game
                file.is_file().then(|| Plan { file, kind: Kind::Valve, rules: deadlock(&self.hw), processes: procs(&["deadlock", "project8"]), note: "" })
            });
        }
        if has("1172470") {
            let file = sys::folder(Folder::Profile).join("Saved Games").join("Respawn").join("Apex").join("local").join("videoconfig.txt");
            return file.is_file().then(|| Plan { file, kind: Kind::Valve, rules: apex(), processes: procs(&["r5apex", "r5apex_dx12"]), note: "" });
        }
        if g.id.starts_with("prism:") {
            let file = ["minecraft", ".minecraft"].iter().map(|s| g.dir.join(s).join("options.txt")).find(|f| f.is_file())?;
            return Some(Plan { file, kind: Kind::Colon, rules: minecraft(), processes: procs(&["javaw"]), note: "Render distance is left alone, since far-view mods like Voxy depend on it." });
        }
        unreal_plan(g, &self.hw)
    }

    pub fn report(&self, g: &Game, goal: Goal) -> io::Result<Report> {
        let mut r = Report { goal, file: None, items: vec![], tips: if goal == Goal::Looks { vec![] } else { tips(&g.name) }, note: "" };
        let Some(plan) = self.plan(g) else { return Ok(r) };
        let file = Settings::open(&plan.file, plan.kind)?;
        r.note = plan.note;
        for rule in &plan.rules {
            let Some(want) = &rule.want[goal as usize] else { continue };
            for now in file.all(true, &rule.key) {
                if !same_kind(&now, want) { continue; }
                let good = is_fine(rule, &now, want, goal);
                // Some games store a setting twice. Show it once, and show the copy that needs work.
                if let Some(i) = r.items.iter().position(|i| i.title == rule.title) { if !r.items[i].good || good { continue; } r.items.remove(i); }
                r.items.push(Advice { key: rule.key.clone(), title: rule.title.into(), why: rule.why.into(), now: say(rule, &now), want: say(rule, want), good, optional: rule.optional });
            }
        }
        r.file = Some(plan.file);
        Ok(r)
    }

    /// Why the settings can't be changed this second, or None when they can.
    pub fn blocked(&self, g: &Game, running: &HashSet<String>, playing: bool) -> Option<String> {
        let open = |n: &str| Some(format!("{n} is open. Close it first, or it will write its old settings back over these."));
        if playing { return open(&g.name); }
        let Some(plan) = self.plan(g) else { return Some("Sidewall doesn't have settings it can change for this game.".into()) };
        for p in plan.processes.iter().chain(&g.processes) { if is_running(p, running) { return open(if p == "javaw" { "Minecraft" } else { &g.name }); } }
        if fs::metadata(&plan.file).map(|m| m.permissions().readonly()).unwrap_or(false) { return Some("This game's settings file is locked as read-only, so Sidewall left it alone.".into()); }
        None
    }

    /// Changes the picked settings, after keeping a copy of the file. Returns what was changed.
    pub fn apply(&self, g: &Game, goal: Goal, keys: &[String], backup: &Path) -> io::Result<Vec<UndoStep>> {
        let Some(plan) = self.plan(g) else { return Ok(vec![]) };
        let mut file = Settings::open(&plan.file, plan.kind)?;
        let titles: HashSet<_> = plan.rules.iter().filter(|r| keys.contains(&r.key)).map(|r| r.title).collect(); // both copies of a doubled setting
        let mut done = vec![];
        for r in plan.rules.iter().filter(|r| titles.contains(r.title)) {
            let Some(want) = &r.want[goal as usize] else { continue };
            for (copy, now) in file.all(true, &r.key).into_iter().enumerate() {
                if !same_kind(&now, want) || is_fine(r, &now, want, goal) { continue; }
                file.set(true, &r.key, want, copy);
                done.push(UndoStep { file: plan.file.to_string_lossy().into_owned(), kind: plan.kind.name().into(), section: None, key: r.key.clone(), copy, old: now, new: want.clone() });
            }
        }
        if !file.changed { return Ok(done); }
        fs::create_dir_all(backup)?;
        fs::copy(&plan.file, backup.join(format!("{} {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S"), plan.file.file_name().unwrap_or_default().to_string_lossy())))?;
        let mut old = files(backup);
        old.reverse();
        for f in old.into_iter().skip(10) { let _ = fs::remove_file(f); }
        file.save()?;
        // Read it back: only claim what is really in the file.
        let check = Settings::open(&plan.file, plan.kind)?;
        done.retain(|s| check.get(true, &s.key, s.copy).as_deref() == Some(&s.new));
        Ok(done)
    }
}

pub fn is_running(p: &str, running: &HashSet<String>) -> bool {
    let p = p.to_lowercase();
    match p.strip_suffix('*') { Some(s) => running.iter().any(|n| n.starts_with(s)), None => running.contains(&p) }
}

/// Puts old values back, except where the user has since changed one by hand.
pub fn undo(steps: &[UndoStep]) -> io::Result<usize> {
    let mut n = 0;
    let mut names: Vec<&str> = steps.iter().map(|s| s.file.as_str()).collect();
    names.dedup();
    for f in names {
        let path = Path::new(f);
        if !path.is_file() { continue; }
        let mine: Vec<_> = steps.iter().filter(|s| s.file == f).collect();
        let mut file = Settings::open(path, Kind::from(&mine[0].kind))?;
        for s in mine { if file.get(true, &s.key, s.copy).as_deref() == Some(&s.new) && file.set(true, &s.key, &s.old, s.copy) { n += 1; } }
        if file.changed { file.save()?; }
    }
    Ok(n)
}

/// Adds new steps to what can be undone, keeping the very first value of each setting.
pub fn remember(before: Vec<UndoStep>, now: Vec<UndoStep>) -> Vec<UndoStep> {
    let mut all = before;
    for s in now {
        match all.iter_mut().find(|x| x.file == s.file && x.key == s.key && x.copy == s.copy) { Some(x) => x.new = s.new, None => all.push(s) }
    }
    all.retain(|x| x.old != x.new);
    all
}
