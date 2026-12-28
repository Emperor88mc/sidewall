#![windows_subsystem = "windows"]
use sidewall::{art, data_dir, engine::{Engine, News}, log, pads, sound::Sound, store::Store, sys, ui::{window_spot, App, Parts}};
use std::{sync::{mpsc::channel, Arc}, thread};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if !sys::only_one(has("--restart")) { return; }
    let _ = std::fs::create_dir_all(data_dir());
    std::panic::set_hook(Box::new(|p| {
        log("crash", p);
        // Side threads recover by themselves. Losing the window itself needs saying.
        if matches!(thread::current().name(), Some("main" | "engine")) { sys::alert(&format!("Sidewall ran into a problem and has to close. Your games and settings are fine.\n\nOpen it again, then choose Settings, Report a problem.\n\n{}", sidewall::scrub(&p.to_string()))); std::process::exit(1); }
    }));
    tidy_up();
    old_pictures();

    let mut store = Store::open(data_dir().join("sidewall.json"));
    if has("--startup") { match store.state.start_as.as_str() { "full" => store.state.full = true, "window" => store.state.full = false, _ => {} } }
    let spot = window_spot(store.state.window.as_deref(), &sys::monitors());
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).map(|i| i.into_rgba8()).ok();
    let mut v = eframe::egui::ViewportBuilder::default().with_title("Sidewall").with_app_id("sidewall").with_decorations(!store.state.full)
        .with_inner_size([spot[2] as f32, spot[3] as f32]).with_min_inner_size([460.0, 380.0]);
    if let Some(i) = icon { v = v.with_icon(eframe::egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }); }
    let options = eframe::NativeOptions { viewport: v, multisampling: 0, depth_buffer: 0, stencil_buffer: 0, persist_window: false, dithering: false, centered: false, ..Default::default() };

    let r = eframe::run_native("Sidewall", options, Box::new(move |cc| {
        let ctx = cc.egui_ctx.clone();
        let window = sys::Window::of(cc);
        let wake = { let c = ctx.clone(); move || c.request_repaint() };
        let (news_tx, news) = channel();
        let (summon, w2) = (news_tx.clone(), wake.clone());
        sys::on_summon(move || { window.bring_up(); let _ = summon.send(News::Summon); w2(); });
        let (engine, cmd, rx, shared) = Engine::new(store, news_tx, Arc::new(wake.clone()), window);
        let engine = thread::Builder::new().name("engine".into()).spawn(move || engine.run(rx))?;
        let (tx, loaded) = channel();
        let (pad_tx, pads) = channel();
        let pad_on = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let pad_thread = Some(pads::listen(pad_on.clone(), pad_tx, wake.clone()));
        Ok(Box::new(App::new(&ctx, Parts { shared, cmd, news, loaded, loader: art::Loader::new(tx, wake), sound: Sound::new(), window, pads, pad_on, pad_thread, engine: Some(engine) })))
    }));
    if let Err(e) = r {
        log("start", &e);
        sys::alert(&format!("Sidewall couldn't open its window. This is nearly always an old graphics driver: update it from NVIDIA, AMD or Intel, then try again.\n\n{e}"));
    }
}

/// Version 2 drew itself with a web browser. Clears away the pieces of it that are left in our own folders.
fn tidy_up() {
    let Some(here) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())) else { return };
    if !here.join("WebView2Loader.dll").exists() || !here.join("Sidewall.exe").exists() || !here.join("Sidewall.exe.config").exists() { return; }
    for f in ["Microsoft.Web.WebView2.Core.dll", "Microsoft.Web.WebView2.WinForms.dll", "WebView2Loader.dll", "Sidewall.exe.config", "ui/index.html", "ui/app.js", "ui/style.css", "ui/fonts/anybody.woff2", "ui/fonts/instrument-sans.woff2", "ui/fonts/LICENSES.txt"] { let _ = std::fs::remove_file(here.join(f)); }
    for d in ["ui/fonts", "ui"] { let _ = std::fs::remove_dir(here.join(d)); } // only goes if empty
    let _ = std::fs::remove_dir_all(data_dir().join("display")); // the browser's cache
}

/// Version 2 kept its own copies of pictures. Nothing reads those any more.
fn old_pictures() {
    let dir = data_dir().join("art");
    let Ok(list) = std::fs::read_dir(&dir) else { return };
    let ours = |n: &str| ["hero-", "cover-", "logo-"].iter().any(|p| n.starts_with(p)) && n.rsplit_once('-').is_some_and(|(_, t)| t.starts_with("8d")) && [".jpg", ".png", ".look"].iter().any(|e| n.ends_with(e));
    for f in list.flatten() { if ours(&f.file_name().to_string_lossy()) { let _ = std::fs::remove_file(f.path()); } }
}
