//! Draws a page to a PNG without opening a window. The README's pictures are made with this.
//! `shot store|ready|owned|welcome|settings|controls|nothing|pick|minecraft|versions|playing|stop|options|look|power|more|pc|tune|covers|wall <width> <height> <file.png>`
//! `shot film <width> <height> <folder>` saves every frame of a short tour instead. The games and their pictures are invented.
use eframe::egui::{self, vec2, Color32, Pos2, Rect, TextureId};
use sidewall::{art, engine::*, shop::{Detail, Shop, Stage}, sound::Sound, sys, tuner, ui::{menu::Menu, App, Filter, Parts}};
use std::{collections::HashMap, sync::{mpsc::*, Arc, Mutex}};

mod made_up;
struct Tex { w: usize, h: usize, px: Vec<Color32> }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (what, w, h, out) = (a[1].as_str(), a[2].parse::<f32>().unwrap(), a[3].parse::<f32>().unwrap(), &a[4]);
    let pics = made_up::pictures(&std::env::temp_dir().join("sidewall-made-up"));
    let film = what == "film";
    let days = |n: usize| [0, 1, 2, 3, 5, 8, 12, 20, 33, 47, 60, 90][n % 12] * 86_400 + n as i64 * 700;
    let game = |id: String, n: usize, kind: Kind| Item { id, name: made_up::name(n).into(), source: ["Steam", "Steam", "Epic Games", "Steam", "GOG", "Xbox"][n % 6].into(), art: art::Art { hero: Some(pics[n % pics.len()].clone()), ..Default::default() }, kind, last: sidewall::now() - days(n), seconds: 3600 * [212, 34, 88, 9, 150, 61, 17, 3][n % 8], tune: if kind == Kind::Here { [0, 0, 4, 0, 0, 2][n % 6] } else { 0 }, ways: vec![("steam".into(), "Steam".into(), String::new())], way: Some("steam".into()), ..Default::default() };
    let mut s = Shop { stage: Stage::Ready, ..Default::default() };
    for (label, k) in [("Featured, and free on Epic", 7), ("On sale on Steam", 12)] {
        s.rows.push((label.into(), k));
        for _ in 0..k { let n = s.items.len(); let mut g = game(format!("store:steam:{n}"), n + 4, Kind::Store); if g.source != "Epic Games" { g.source = "Steam".into(); } (g.price, g.off, g.was) = if n % 3 == 1 { ("Free".into(), 0, String::new()) } else { ("$9.99".into(), 50, "$19.99".into()) }; s.items.push(g); }
    }
    let blurbs = ["Sail a leaking boat between islands that move every night, trade what you find, and try to be home before the lighthouse goes dark. Alone or with up to three friends.", "Build a railway across a frozen valley, keep the engine warm, and decide who gets to ride.", "A quiet game about a loud planet. Plant things, listen, and find out who was here first."];
    let details: HashMap<_, _> = s.items.iter().enumerate().map(|(n, g)| (g.id.clone(), Arc::new(Detail { blurb: blurbs[n % 3].into(), genres: "Action, Adventure".into(), date: "Out Nov 4, 2025".into(), by: "Small Studio".into(), shots: (1..5).map(|i| pics[(n + 4 + i * 5) % pics.len()].clone()).collect(), done: true, ..Default::default() }))).collect();
    let mut games: Vec<Item> = (0..pics.len()).map(|n| game(format!("a:{n}"), n, Kind::Here)).collect();
    games.extend((0..pics.len()).map(|n| game(format!("b:{n}"), n + 9, Kind::Owned)));
    let ways = [("xbox", "Minecraft Launcher", "The normal game."), ("app-prism-launcher", "Open Prism Launcher", "To set up or change your Prism versions."), ("app-curseforge", "Open CurseForge", "For your CurseForge modpacks."), ("app-modrinth-app", "Open Modrinth App", "For your Modrinth modpacks.")].map(|w| (w.0.into(), w.1.into(), w.2.into())).to_vec();
    if matches!(what, "minecraft" | "versions") {
    games.insert(0, Item { id: "mc".into(), name: "Minecraft".into(), source: "Minecraft".into(), hub: true, ask: true, ways, last: sidewall::now(), seconds: 400000, ..Default::default() });
    for (n, name) in ["Quiet Valley", "Sky Kingdoms", "Vanilla Plus", "Deep Dark"].iter().enumerate() { games.insert(n, Item { id: format!("prism:{n}"), name: name.to_string(), source: "Minecraft".into(), inside: true, hidden: n > 0, pinned: n == 0, last: sidewall::now() - n as i64 * 400000, seconds: 90000 >> n, ..Default::default() }); }
    }
    let tip = |title: &str, why: &str, now: &str, want: &str, good: bool| tuner::Advice { key: title.into(), title: title.into(), why: why.into(), now: now.into(), want: want.into(), good, ..Default::default() };
    let report = tuner::Report { file: Some("settings.ini".into()), items: vec![tip("Vertical sync", "Adds a delay to everything you do.", "On", "Off", false), tip("Shadows", "The most costly setting, and the easiest to miss.", "Ultra", "Medium", false), tip("Motion blur", "Hides what you're trying to see.", "On", "Off", false), tip("Frame limit", "Your monitor shows 165 a second.", "60", "165", false), tip("Texture detail", "", "High", "High", true), tip("Resolution scale", "", "100%", "100%", true)], goal: tuner::Goal::Fps, tips: vec![], note: "" };
    let view = View { tunes: [("a:2".to_string(), Arc::new(Tune { report, blocked: None, undo: 0, power: true }))].into(), shop: Arc::new(s), games: Arc::new(games), details: Arc::new(details), ready: true, running: matches!(what, "playing" | "stop").then(|| ("a:4".to_string(), sidewall::now() - 1500)).into_iter().collect(), look: [("motion", if film { "smooth" } else { "off" }), ("windowView", match what { "covers" => "covers", "wall" => "wall", _ => "shelf" })].map(|x| (x.0.to_string(), x.1.to_string())).into(), ..Default::default() };

    let ctx = egui::Context::default();
    let shared: Shared = Arc::new(Mutex::new(Arc::new(View::default())));
    let ((cmd, _cmds), (_news, news), (lt, loaded), (_pad, pads)) = (channel(), channel(), channel(), channel());
    let mut app = App::new(&ctx, Parts { shared: shared.clone(), cmd, news, loaded, loader: art::Loader::new(lt, || {}), sound: Sound::silent(), window: sys::Window::default(), pads, pad_on: Default::default(), pad_thread: None, engine: None });
    let mut tex: HashMap<TextureId, Tex> = HashMap::new();
    let mut last = None;
    let fps = 20.0;
    const WARM: usize = 40;
    if film { std::fs::create_dir_all(out).unwrap(); }
    let mut spun = false;
    for f in 0..if film { WARM + (FILM * fps) as usize } else { 60 } {
        let t = (f as f64 - WARM as f64) / fps;
        let at = film.then(|| hand(t.max(0.0) as f32) * vec2(w, h)).map(|p| p.to_pos2());
        if film && t >= SPIN && !spun { spun = true; app.start_pick(); }
        let i = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))), time: Some(1.0 + f as f64 / fps), focused: true, events: if f == 6 && what == "nothing" { vec![egui::Event::Text("hollow knight".into())] } else { at.map(egui::Event::PointerMoved).into_iter().collect() }, ..Default::default() };
        if f == 3 { *shared.lock().unwrap() = Arc::new(view.clone()); }
        if f == 5 { match what { "store" => app.show(Filter::Store), "owned" => app.show(Filter::Owned), "welcome" => app.open(Menu::Welcome), "settings" => app.open(Menu::Settings), "controls" => app.open(Menu::Controls), "pick" => app.start_pick(), "minecraft" => { app.select("mc".into(), sidewall::ui::How::Step); app.open(Menu::Choose("mc".into())) } "versions" => app.open(Menu::Versions), "options" => { app.select("a:3".into(), sidewall::ui::How::Step); app.open(Menu::Game("a:3".into())) } "tune" => { app.select("a:2".into(), sidewall::ui::How::Step); app.open(Menu::Tune("a:2".into())) } "look" => app.open(Menu::Look), "power" => app.open(Menu::Power), "more" => app.open(Menu::More), "pc" => app.open(Menu::Pc), "playing" => app.select("a:4".into(), sidewall::ui::How::Step), "stop" => { app.select("a:4".into(), sidewall::ui::How::Step); app.open(Menu::Stop("a:4".into())) } _ => {} } }
        let o = ctx.run(i, |c| app.frame(c));
        for (id, d) in &o.textures_delta.set {
            let (size, px) = match &d.image { egui::ImageData::Color(c) => (c.size, c.pixels.clone()), egui::ImageData::Font(f) => (f.size, f.srgba_pixels(None).collect()) };
            match d.pos { None => { tex.insert(*id, Tex { w: size[0], h: size[1], px }); } Some([x, y]) => { let t = tex.get_mut(id).unwrap(); for r in 0..size[1] { let at = (y + r) * t.w + x; t.px[at..at + size[0]].copy_from_slice(&px[r * size[0]..(r + 1) * size[0]]); } } }
        }
        if film && f >= WARM {
            let mut img = draw(&ctx, o.shapes, &tex, w, h);
            cursor(&mut img, w as usize, at.unwrap());
            save(&img, w, h, &format!("{out}/{:04}.png", f - WARM));
        } else { last = Some(o.shapes); std::thread::sleep(std::time::Duration::from_millis(60)); }
    }
    if !film { save(&draw(&ctx, last.unwrap(), &tex, w, h), w, h, out); }
}

/// The tour: seconds, and where the mouse is by then, as a share of the window.
const PATH: &[(f32, f32, f32)] = &[(0.0, 0.05, 0.3), (0.5, 0.06, 0.32), (4.2, 0.95, 0.27), (5.0, 0.9, 0.62), (8.0, 0.1, 0.66), (8.8, 0.5, 0.95), (13.0, 0.52, 0.96)];
const SPIN: f64 = 9.0;
const FILM: f64 = 14.0;
fn hand(t: f32) -> egui::Vec2 {
    let i = PATH.iter().rposition(|p| p.0 <= t).unwrap();
    let (a, b) = (PATH[i], PATH[(i + 1).min(PATH.len() - 1)]);
    let k = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 0.0 };
    let k = k * k * (3.0 - 2.0 * k);
    vec2(a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k)
}
/// A mouse arrow, as the real one isn't part of the window.
fn cursor(img: &mut [[f32; 3]], w: usize, at: Pos2) {
    for y in 0..26usize { for x in 0..18usize {
        let (px, py) = (x as f32, y as f32);
        let inside = |m: f32| px >= m && px <= py * 0.72 - m * 1.6 && py <= 19.0 - m + px * 0.12 && !(py > 14.5 - m && px > 5.0 + (py - 14.5) * 0.4 + m) || (px - 3.6 - (py - 12.0) * 0.45).abs() < 2.4 - m && py > 12.0 && py < 23.0 - m;
        if inside(0.0) { if let Some(p) = img.get_mut((at.y as usize + y) * w + at.x as usize + x) { if at.x as usize + x < w { *p = if inside(1.2) { [1.0; 3] } else { [0.05; 3] }; } } }
    } }
}
fn save(img: &[[f32; 3]], w: f32, h: f32, to: &str) {
    let bytes: Vec<u8> = img.iter().flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8)).collect();
    image::save_buffer(to, &bytes, w as u32, h as u32, image::ColorType::Rgb8).unwrap();
}
/// Turns what the window would send to the graphics card into dots, a strip of the picture on each core.
fn draw(ctx: &egui::Context, shapes: Vec<egui::epaint::ClippedShape>, tex: &HashMap<TextureId, Tex>, w: f32, h: f32) -> Vec<[f32; 3]> {
    let (iw, ih) = (w as usize, h as usize);
    let mut img = vec![[0f32; 3]; iw * ih];
    let list = ctx.tessellate(shapes, 1.0);
    let rows = ih.div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()));
    std::thread::scope(|t| for (n, part) in img.chunks_mut(rows * iw).enumerate() { let list = &list; t.spawn(move || strip(list, tex, w, h, n * rows, part)); });
    img
}
fn strip(list: &[egui::ClippedPrimitive], tex: &HashMap<TextureId, Tex>, w: f32, h: f32, from: usize, img: &mut [[f32; 3]]) {
    let iw = w as usize;
    let to = from + img.len() / iw;
    for c in list {
        let egui::epaint::Primitive::Mesh(m) = &c.primitive else { continue };
        let Some(t) = tex.get(&m.texture_id) else { continue };
        for tri in m.indices.chunks_exact(3) {
            let v = [m.vertices[tri[0] as usize], m.vertices[tri[1] as usize], m.vertices[tri[2] as usize]];
            let area = (v[1].pos - v[0].pos).x * (v[2].pos - v[0].pos).y - (v[1].pos - v[0].pos).y * (v[2].pos - v[0].pos).x;
            if area.abs() < 1e-6 { continue; }
            let b = Rect::from_points(&[v[0].pos, v[1].pos, v[2].pos]).intersect(c.clip_rect).intersect(Rect::from_min_size(Pos2::ZERO, vec2(w, h)));
            if !b.is_positive() { continue; }
            for y in (b.top().floor() as usize).max(from)..(b.bottom().ceil() as usize).min(to) { for x in b.left().floor() as usize..(b.right().ceil() as usize).min(iw) {
                let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                if !c.clip_rect.contains(p) { continue; }
                let e = |i: usize, j: usize| ((v[j].pos - v[i].pos).x * (p - v[i].pos).y - (v[j].pos - v[i].pos).y * (p - v[i].pos).x) / area;
                let k = [e(1, 2), e(2, 0), e(0, 1)];
                // Shared edges belong to one side only, or see-through shapes would show a seam.
                if k.iter().any(|k| *k < 0.0) || k.iter().enumerate().any(|(i, k)| *k == 0.0 && { let d = v[(i + 2) % 3].pos - v[(i + 1) % 3].pos; let d = if area < 0.0 { -d } else { d }; !(d.y < 0.0 || d.y == 0.0 && d.x > 0.0) }) { continue; }
                let uv = (0..3).fold((0.0, 0.0), |s, i| (s.0 + v[i].uv.x * k[i], s.1 + v[i].uv.y * k[i]));
                let (fx, fy) = ((uv.0 * t.w as f32 - 0.5).clamp(0.0, t.w as f32 - 1.0), (uv.1 * t.h as f32 - 0.5).clamp(0.0, t.h as f32 - 1.0));
                let (x0, y0) = (fx as usize, fy as usize);
                let (x1, y1, tx, ty) = ((x0 + 1).min(t.w - 1), (y0 + 1).min(t.h - 1), fx.fract(), fy.fract());
                let at = |x: usize, y: usize| t.px[y * t.w + x].to_array().map(|c| c as f32 / 255.0);
                let (p00, p10, p01, p11) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
                let s: [f32; 4] = std::array::from_fn(|n| {
                    let col = (0..3).map(|i| v[i].color.to_array()[n] as f32 / 255.0 * k[i]).sum::<f32>();
                    ((p00[n] * (1.0 - tx) + p10[n] * tx) * (1.0 - ty) + (p01[n] * (1.0 - tx) + p11[n] * tx) * ty) * col
                });
                let d = &mut img[(y - from) * iw + x];
                for n in 0..3 { d[n] = s[n] + d[n] * (1.0 - s[3]); }
            } }
        }
    }
}
