//! Stopping a game: that it finds the right program, and, on Windows, that it really closes it and nothing else.
use sidewall::{scan::Game, stop::{minecraft, Proc, Target}};

fn p(pid: u32, name: &str, path: &str) -> Proc { Proc { pid, name: name.into(), path: path.into(), born: 1000, ..Default::default() } }
fn java(pid: u32, cmd: &str, born: i64) -> Proc { Proc { cmd: cmd.into(), born, ..p(pid, "javaw", r"C:\Java\bin\javaw.exe") } }
fn found(g: &Game, since: i64, all: &[Proc]) -> Vec<u32> { Target::new(g, since).find(all).iter().map(|p| p.pid).collect() }

#[test]
fn only_the_game_itself() {
    let lib = r"D:\Steam\steamapps\common";
    let all = [p(10, "steam", r"D:\Steam\steam.exe"), p(11, "hl2", &format!(r"{lib}\Portal 2\hl2.exe")), p(12, "helper", &format!(r"{lib}\PORTAL 2\bin\helper.exe")), p(13, "hl2", &format!(r"{lib}\Portal 2 Demo\hl2.exe")), p(14, "Discord", r"C:\Users\d\Discord.exe"), p(15, "secret", "")];
    let g = |dir: &str, procs: &[&str]| Game { id: "steam:1".into(), dir: dir.into(), processes: procs.iter().map(|s| s.to_string()).collect(), ..Default::default() };
    assert_eq!(found(&g(&format!(r"{lib}\Portal 2"), &[]), 0, &all), [11, 12]);
    // A folder that holds every game, or a whole drive, is never taken for the game's own.
    for d in [lib, r"D:\", r"D:\Steam\steamapps", r"C:\Program Files", ""] { assert!(found(&g(d, &[]), 0, &all).is_empty(), "{d}"); }
    // By name when nothing runs from its folder.
    assert_eq!(found(&g(r"E:\Elsewhere", &["hl2"]), 0, &all), [11, 13]);
    assert_eq!(found(&g("", &["Disc*"]), 0, &all), [14]);
    assert!(found(&g("", &["*"]), 0, &all).is_empty());
    // One you added yourself might sit on the desktop beside other things.
    let own = Game { id: "own:1".into(), dir: r"C:\Users\d".into(), processes: vec!["game".into()], ..Default::default() };
    assert!(found(&own, 0, &all).is_empty());
    assert_eq!(found(&own, 0, &[p(20, "game", r"C:\Users\d\game.exe"), p(21, "Discord", r"C:\Users\d\Discord.exe")]), [20]);
}

#[test]
fn the_right_minecraft() {
    let at = |n: &str| format!("javaw -Djava.library.path=C:/Prism/instances/{n}/natives net.minecraft.Main");
    let all = [java(30, &at("Cozy Vale"), 500), java(31, &at("Cozy Vale 2"), 500), java(32, "javaw -jar C:/tools/thing.jar", 900), java(33, "", 900), java(34, &at("Other"), 950), p(35, "prismlauncher", r"C:\Prism\prismlauncher.exe")];
    let v = |n: &str| Game { inside: true, dir: format!(r"C:\Prism\instances\{n}").into(), processes: vec!["javaw".into()], ..Default::default() };
    assert_eq!(found(&v("Cozy Vale"), 0, &all), [30]);
    assert_eq!(found(&v("Cozy Vale 2"), 0, &all), [31]);
    assert!(found(&v("Cozy"), 0, &all).is_empty());
    // Started from a launcher: a Minecraft that came up since, and no other Java.
    let hub = Game { hub: true, processes: vec!["Minecraft".into(), "javaw".into()], dir: r"C:\XboxGames\Minecraft\Content".into(), ..Default::default() };
    assert_eq!(found(&hub, 940, &all), [34]);
}

#[test]
fn which_minecraft_is_up() {
    let at = |n: &str| format!("javaw -Djava.library.path=C:/Prism/instances/{n}/natives net.minecraft.Main");
    let v = |n: &str| Game { id: format!("prism:{n}"), inside: true, dir: format!(r"C:\Prism\instances\{n}").into(), processes: vec!["javaw".into()], ..Default::default() };
    let games = [Game { id: "mc".into(), hub: true, ..Default::default() }, v("Cozy Vale"), v("Cozy Vale 2")];
    let up = |l: &[Proc]| minecraft(&games, l);
    // Nobody here started it, and it's still known, with the time it really began.
    assert_eq!(up(&[java(41, &at("Cozy Vale"), 500)]), [("prism:Cozy Vale".into(), 500)]);
    // Several at once are all known, and a version isn't taken for plain Minecraft too.
    let all = [java(41, &at("Cozy Vale"), 500), java(42, &at("Cozy Vale 2"), 900), java(43, "javaw -Djava.library.path=C:/curse/natives net.minecraft.client.main.Main", 700)];
    assert_eq!(up(&all), [("prism:Cozy Vale".into(), 500), ("prism:Cozy Vale 2".into(), 900), ("mc".into(), 700)]);
    // From another launcher it's simply Minecraft. Other Java programs aren't.
    assert_eq!(up(&[java(43, "javaw -Djava.library.path=C:/curse/natives net.minecraft.client.main.Main", 700)]), [("mc".into(), 700)]);
    assert!(up(&[java(44, "javaw -jar C:/tools/thing.jar", 700), java(45, "", 700), java(46, "javaw -jar minecraft-installer.jar", 700)]).is_empty());
}

#[cfg(windows)]
mod real {
    use super::*;
    use sidewall::sys;
    use std::{path::{Path, PathBuf}, process::{Child, Command, Stdio}, time::{Duration, Instant}};
    use windows_sys::Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};

    fn temp(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("sidewall-stop-{}-{n}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d }
    /// A harmless program that waits until it's closed.
    fn wait_in(dir: &Path, name: &str, note: &str) -> Child {
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join(name);
        if !exe.exists() { std::fs::copy(r"C:\Windows\System32\cmd.exe", &exe).unwrap(); }
        Command::new(exe).args(["/k", "rem", note]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
    }
    fn up(c: &mut Child) -> bool { c.try_wait().unwrap().is_none() }
    fn stop(g: &Game) -> bool { let l = Target::new(g, 0).find(&sys::programs()); assert_eq!(l.len(), 1, "{l:?}"); sys::close(&l, false, Duration::from_secs(2)) }

    #[test]
    fn closes_that_one_and_nothing_else() {
        let d = temp("dirs");
        let mut a = wait_in(&d.join("Game"), "play.exe", "");
        let mut b = wait_in(&d.join("Game Two"), "play.exe", "");
        let mut one = wait_in(&d.join("java"), "javaw.exe", "C:/Prism/instances/Cozy/natives");
        let mut two = wait_in(&d.join("java"), "javaw.exe", "C:/Prism/instances/Cozy 2/natives");
        std::thread::sleep(Duration::from_millis(300));
        // Told apart while running, though Sidewall never started either.
        let v = |n: &str| Game { id: n.into(), inside: true, dir: format!(r"C:\Prism\instances\{n}").into(), ..Default::default() };
        let (id, born) = minecraft(&[v("Other"), v("Cozy")], &sys::javas()).remove(0);
        assert!(id == "Cozy" && (sidewall::now() - born).abs() < 20, "{id} {born}");
        assert!(stop(&Game { id: "x".into(), dir: d.join("Game"), processes: vec!["play".into()], ..Default::default() }));
        assert!(!up(&mut a) && up(&mut b) && up(&mut one) && up(&mut two));
        assert!(stop(&Game { inside: true, dir: r"C:\Prism\instances\Cozy".into(), ..Default::default() }));
        assert!(!up(&mut one) && up(&mut two) && up(&mut b));
        // A number that has since gone to some other program is left alone.
        let mut wrong = sys::programs().into_iter().find(|p| p.pid == b.id()).unwrap();
        wrong.born -= 100;
        sys::close(&[wrong], true, Duration::ZERO); assert!(up(&mut b));
        for c in [&mut b, &mut two] { let _ = c.kill(); let _ = c.wait(); }
        let _ = std::fs::remove_dir_all(d);
    }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_CLOSE {
            if std::env::var("STOP_HOW").as_deref() == Ok("saves") { std::thread::sleep(Duration::from_millis(700)); std::fs::write(std::env::var("STOP_CHILD").unwrap(), "saved").unwrap(); std::process::exit(0); }
            return 0; // refuses
        }
        DefWindowProcW(h, m, w, l)
    }
    /// Not a test by itself: the pretend game the next one starts. Its window sits far off screen and never takes the keyboard.
    #[test]
    fn pretend_game() {
        let Ok(f) = std::env::var("STOP_CHILD") else { return };
        unsafe {
            let name: Vec<u16> = "SidewallPretendGame\0".encode_utf16().collect();
            let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(std::ptr::null()), lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&c);
            let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, name.as_ptr(), name.as_ptr(), WS_POPUP, -9000, -9000, 20, 20, std::ptr::null_mut(), std::ptr::null_mut(), c.hInstance, std::ptr::null());
            ShowWindow(h, SW_SHOWNOACTIVATE);
            std::fs::write(f, "ready").unwrap();
            let until = Instant::now() + Duration::from_secs(30);
            let mut m = std::mem::zeroed();
            while Instant::now() < until { while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); } std::thread::sleep(Duration::from_millis(20)); }
        }
    }
    #[test]
    fn lets_it_save_first_and_insists_if_it_wont() {
        let d = temp("polite");
        for (how, force, says) in [("saves", false, "saved"), ("refuses", false, "ready"), ("saves", true, "ready")] {
            let f = d.join(format!("{how}{force}"));
            let mut c = Command::new(std::env::current_exe().unwrap()).args(["--exact", "real::pretend_game"]).env("STOP_CHILD", &f).env("STOP_HOW", how).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
            let t = Instant::now();
            while !f.exists() { assert!(t.elapsed() < Duration::from_secs(10)); std::thread::sleep(Duration::from_millis(20)); }
            std::thread::sleep(Duration::from_millis(50));
            let l: Vec<_> = sys::programs().into_iter().filter(|p| p.pid == c.id()).collect();
            let t = Instant::now();
            assert!(sys::close(&l, force, Duration::from_secs(2)), "{how}");
            assert!(!up(&mut c)); assert_eq!(std::fs::read_to_string(&f).unwrap(), says, "{how} {force}");
            assert!(t.elapsed() < Duration::from_secs(4) && (how == "saves" || t.elapsed() >= Duration::from_secs(2)));
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
