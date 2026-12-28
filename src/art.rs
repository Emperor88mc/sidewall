//! Finds each game's pictures and gets them ready for the graphics card, on a side thread and only when they're needed.
use crate::{scan::Game, sys};
use eframe::egui::{Color32, ColorImage};
use image::{imageops::{self, FilterType}, RgbaImage};
use std::{fs, path::{Path, PathBuf}, sync::{mpsc::Sender, Arc, Condvar, Mutex}, time::{Duration, SystemTime}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Art { pub hero: Option<PathBuf>, pub logo: Option<PathBuf>, pub cover: Option<PathBuf> }

/// `Wide` is a whole picture, never cut down: store art and screenshots.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part { Hero, Logo, Cover, Wide }

/// What a picture is like: its main color, and whether a logo is too dark for a shadow behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look { pub hue: Option<f32>, pub sat: f32, pub dark: bool }

pub struct Loaded { pub tall: u32, pub id: String, pub part: Part, pub image: Option<ColorImage>, pub grey: Option<ColorImage>, pub look: Look }

// Steam has used three layouts over the years, and one library can hold all of them:
//   librarycache/730_library_hero.jpg, librarycache/730/library_hero.jpg, librarycache/730/<hash>/library_hero.jpg
fn find(cache: &Path, app: &str, names: &[&str]) -> Option<PathBuf> {
    let mut found = vec![];
    let dir = cache.join(app);
    for n in names {
        found.push(cache.join(format!("{app}_{n}")));
        found.push(dir.join(n));
        for d in crate::scan::dirs(&dir) { found.push(d.join(n)); }
    }
    found.into_iter().filter_map(|p| { let m = fs::metadata(&p).ok()?; (m.is_file() && m.len() > 200).then_some((m.modified().ok()?, p)) }).max().map(|x| x.1)
}

pub struct Finder { pub cache: Option<PathBuf>, pub dir: PathBuf }
impl Finder {
    /// The pictures on this PC, plus which ones could be fetched from Steam's public picture server.
    pub fn art(&self, g: &Game, own: Option<&String>) -> (Art, Vec<(String, String)>) {
        let mut a = Art::default();
        let mut want: Vec<(String, String)> = vec![];
        // Games from stores that keep no pictures here borrow the ones Steam has for the same game.
        let lone = g.steam_art.is_none() && g.wide_url.is_none() && !g.quiet && g.source.split(" and ").all(|s| ["GOG", "EA", "Battle.net", "Ubisoft", "Xbox", "Epic Games"].contains(&s));
        let matched = lone.then(|| {
            let name = format!("match-{:08x}.txt", hash(&crate::shop::plain_name(&g.name)));
            match fs::read_to_string(self.dir.join(&name)) { Ok(t) => Some(t.trim().to_string()).filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())), Err(_) => { want.push((name, format!("match:{}", g.name))); None } }
        }).flatten();
        if let Some(app) = &g.steam_art.clone().or(matched) {
            let local = |names: &[&str]| self.cache.as_ref().and_then(|c| find(c, app, names));
            let net = |f: &str| Some(self.dir.join(format!("net-{app}-{f}"))).filter(|p| p.is_file());
            a.hero = local(&["library_hero.jpg"]).or_else(|| net("library_hero.jpg")).or_else(|| local(&["library_600x900.jpg", "library_capsule.jpg"])).or_else(|| local(&["library_header.jpg", "header.jpg"]));
            a.cover = local(&["library_600x900.jpg", "library_capsule.jpg"]).or_else(|| net("library_600x900.jpg"));
            // FiveM and RedM borrow a picture, but the logo on it would name the wrong game.
            let named = !g.id.starts_with("app:");
            if named { a.logo = local(&["logo.png"]).or_else(|| net("logo.png")); }
            if !g.quiet {
                let mut ask = |app: &str, f: &str| want.push((format!("net-{app}-{f}"), format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app}/{f}")));
                if a.hero.is_none() { ask(app, "library_hero.jpg"); }
                if a.cover.is_none() { ask(app, "library_600x900.jpg"); }
                if a.logo.is_none() && named { ask(app, "logo.png"); }
            }
        }
        // Epic's list comes with addresses instead of files.
        for (url, slot) in [(&g.wide_url, &mut a.hero), (&g.tall_url, &mut a.cover)] {
            let Some(u) = url.as_ref().filter(|_| slot.is_none()) else { continue };
            let name = format!("net-epic-{:08x}.jpg", hash(u));
            let f = self.dir.join(&name);
            if f.is_file() { *slot = Some(f); } else { want.push((name, u.clone())); }
        }
        if let Some(p) = own.map(|o| self.dir.join(o)).filter(|p| p.is_file()) { a = Art { hero: Some(p), ..Default::default() }; }
        (a, want)
    }

    /// Fetches missing pictures, saying so every few, so a big library fills in as you watch.
    pub fn fetch(&self, want: Vec<(String, String)>, arrived: impl Fn()) -> bool {
        let _ = fs::create_dir_all(&self.dir);
        let (mut got, mut any) = (0, false);
        let mut told = std::time::Instant::now();
        for (name, url) in want {
            if let Some(game) = url.strip_prefix("match:") {
                // Remembered either way, unless Steam couldn't be reached.
                if let Some(id) = crate::shop::same_game(game) { any |= fs::write(self.dir.join(&name), id).is_ok(); }
                continue;
            }
            let dest = self.dir.join(&name);
            let none = self.dir.join(format!("{name}.none"));
            let fresh = fs::metadata(&none).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d < Duration::from_secs(7 * 86400));
            if dest.exists() || fresh { continue; }
            let tmp = self.dir.join(format!("{name}.tmp"));
            let missing = match sys::download(&url, &tmp) {
                Ok(()) if is_picture(&tmp) => { let ok = fs::rename(&tmp, &dest).is_ok(); got += ok as u32; any |= ok; false }
                Ok(()) => true,  // an error page instead of a picture
                Err(gone) => gone, // only "no such picture" is worth remembering; no internet yet is not
            };
            let _ = fs::remove_file(&tmp);
            if missing { let _ = fs::write(&none, ""); }
            if got > 0 && told.elapsed() > Duration::from_secs(3) { got = 0; told = std::time::Instant::now(); arrived(); }
        }
        if got > 0 { arrived(); }
        any
    }

    /// Keeps a copy of a picture the user picked.
    pub fn keep_own(&self, id: &str, from: &Path) -> Option<String> {
        open(from)?;
        fs::create_dir_all(&self.dir).ok()?;
        let name = format!("own-{}-{}.{}", safe(id), crate::now(), from.extension()?.to_string_lossy().to_lowercase());
        fs::copy(from, self.dir.join(&name)).ok()?;
        self.drop_but(id, &name); // only once the new one is safely here: it may even be the old one
        Some(name)
    }
    pub fn drop_own(&self, id: &str) { self.drop_but(id, "") }
    fn drop_but(&self, id: &str, keep: &str) {
        let start = format!("own-{}-", safe(id));
        for f in crate::scan::files(&self.dir) { if f.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with(&start) && n != keep }) { let _ = fs::remove_file(f); } }
    }
}
/// Readable, plus a hash so two ids can never share a file.
pub fn safe(id: &str) -> String {
    let s: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(40).collect();
    format!("{s}_{:08x}", hash(id))
}
pub fn hash(s: &str) -> u32 { s.chars().fold(2166136261, |h: u32, c| (h ^ c as u32).wrapping_mul(16777619)) }

pub fn is_picture(p: &Path) -> bool { image::ImageReader::open(p).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.into_dimensions().ok()).is_some_and(|(w, h)| w > 8 && h > 8) }
/// Opens by what's inside, not by the name: stores do label files wrongly.
fn open(p: &Path) -> Option<RgbaImage> { Some(image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok()?.into_rgba8()) }

fn hsl(p: &image::Rgba<u8>) -> (f32, f32) {
    let [r, g, b, _] = p.0.map(|v| v as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let c = hi - lo;
    if c < 1e-4 { return (0.0, 0.0); }
    let h = if hi == r { (g - b) / c } else if hi == g { (b - r) / c + 2.0 } else { (r - g) / c + 4.0 };
    ((h * 60.0).rem_euclid(360.0), c) // chroma, so near-black and near-white don't count
}

/// The picture's main color: hues vote, weighted by how vivid they are.
fn colour(small: &RgbaImage) -> Look {
    let mut votes = [0f32; 36];
    let mut sum = 0.0;
    for p in small.pixels() { let (h, c) = hsl(p); votes[(h / 10.0) as usize % 36] += c * c; sum += c; }
    let score = |i: usize| votes[i] + 0.6 * (votes[(i + 1) % 36] + votes[(i + 35) % 36]);
    let best = (0..36).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(0);
    let mean = sum / (small.width() * small.height()) as f32;
    Look { hue: (mean >= 0.03).then_some(best as f32 * 10.0 + 5.0), sat: (mean * 260.0).min(100.0), dark: false }
}

/// The left edge (0 to 1 of the room there is) of the part of a wide picture with the most going on, leaning towards the middle.
fn subject(small: &RgbaImage, share: f32) -> f32 {
    let (w, h) = small.dimensions();
    let win = ((w as f32 * share) as u32).clamp(1, w);
    if win == w { return 0.0; }
    let at = |x: u32, y: u32| small.get_pixel(x, y).0;
    let diff = |a: [u8; 4], b: [u8; 4]| (0..3).map(|i| (a[i] as f32 - b[i] as f32).powi(2)).sum::<f32>();
    let col: Vec<f32> = (0..w).map(|x| if x == 0 { 0.0 } else { (1..h).map(|y| (diff(at(x, y), at(x - 1, y)) + diff(at(x, y), at(x, y - 1))).sqrt()).sum() }).collect();
    let room = (w - win) as f32;
    let score = |s: u32| (0..win).map(|i| col[(s + i) as usize] * (0.4 + 0.6 * (std::f32::consts::PI * (i as f32 + 0.5) / win as f32).sin())).sum::<f32>() * (1.0 - 0.18 * ((s as f32 - room / 2.0).abs() / (room / 2.0)));
    let best = (0..=w - win).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(0);
    best as f32 / room
}

fn to_egui(i: &RgbaImage) -> ColorImage { ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()) }

/// Loads one picture. `tall` is how many pixels high it will be drawn at most.
pub fn load(path: &Path, part: Part, tall: u32) -> Option<(ColorImage, Option<ColorImage>, Look)> {
    let img = open(path)?;
    let (w, h) = img.dimensions();
    match part {
        Part::Hero => {
            let small = imageops::thumbnail(&img, 96, 32);
            let look = colour(&small);
            // Wide pictures are cut down to the part the wall can show, around the subject.
            // Small banners from the store have the title across them, so those stay whole.
            let keep = if h <= 450 { w } else { (h as f32 * 1.25).min(w as f32) as u32 };
            let x = (subject(&small, keep as f32 / w as f32) * (w - keep) as f32) as u32;
            let mut cut = imageops::crop_imm(&img, x, 0, keep, h).to_image();
            if h > tall { cut = imageops::resize(&cut, keep * tall / h, tall, FilterType::Triangle); }
            let half = imageops::thumbnail(&cut, (cut.width() / 3).max(1), (cut.height() / 3).max(1));
            let g = ColorImage { size: [half.width() as usize, half.height() as usize], pixels: half.pixels().map(|p| Color32::from_gray((0.21 * p[0] as f32 + 0.72 * p[1] as f32 + 0.07 * p[2] as f32) as u8)).collect() };
            Some((to_egui(&cut), Some(g), look))
        }
        Part::Logo => {
            let k = (tall as f32 / h as f32).min(1.0);
            let s = if k < 1.0 { imageops::resize(&img, ((w as f32 * k) as u32).max(1), tall, FilterType::Triangle) } else { img };
            let (mut dim, mut seen) = (0, 0);
            for p in s.pixels().step_by(7) { if p[3] >= 100 { seen += 1; if 0.21 * (p[0] as f32) + 0.72 * (p[1] as f32) + 0.07 * (p[2] as f32) < 64.0 { dim += 1; } } }
            Some((to_egui(&s), None, Look { dark: seen > 0 && dim as f32 > seen as f32 * 0.45, ..Default::default() }))
        }
        Part::Wide => {
            let look = colour(&imageops::thumbnail(&img, 96, 54));
            let s = if h > tall { imageops::resize(&img, (w * tall / h).max(1), tall, FilterType::Triangle) } else { img };
            Some((to_egui(&s), None, look))
        }
        Part::Cover => {
            let look = colour(&imageops::thumbnail(&img, 48, 48));
            // Anything that isn't box-shaped is cut to 2:3 around its subject.
            let keep = (h as f32 / 1.5).min(w as f32) as u32;
            let x = if keep * 11 / 10 < w { (subject(&imageops::thumbnail(&img, 96, 32), keep as f32 / w as f32) * (w - keep) as f32) as u32 } else { (w - keep) / 2 };
            let cut = imageops::crop_imm(&img, x, 0, keep, h).to_image();
            let (cw, ch) = if h > tall { (keep * tall / h, tall) } else { (keep, h) };
            Some((to_egui(&imageops::resize(&cut, cw.max(1), ch, FilterType::Triangle)), None, look))
        }
    }
}

// ---------- art for games that come with none ----------

pub fn rgb(h: f32, s: f32, l: f32) -> Color32 {
    let (s, l) = (s.clamp(0.0, 100.0) / 100.0, l.clamp(0.0, 100.0) / 100.0);
    let a = s * l.min(1.0 - l);
    let f = |n: f32| { let k = (n + h / 30.0).rem_euclid(12.0); ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8 };
    Color32::from_rgb(f(0.0), f(8.0), f(4.0))
}
pub fn seed(text: &str) -> impl FnMut() -> f32 {
    let mut h = hash(text);
    move || { h = (h ^ (h >> 15)).wrapping_mul(2246822507); h ^= h >> 13; h as f32 / u32::MAX as f32 }
}
pub fn name_hue(name: &str) -> f32 { (seed(name)() * 360.0).floor() }

/// Blocky hills at a time of day picked from the name. One pixel per block: the graphics card does the rest.
pub fn landscape(name: &str) -> ColorImage {
    let (mut r, h) = (seed(&format!("{name}!")), name_hue(name));
    const W: usize = 30;
    const H: usize = 25;
    let mut p = vec![Color32::BLACK; W * H];
    let mut set = |x: i32, y: i32, c: Color32| if (0..W as i32).contains(&x) && (0..H as i32).contains(&y) { p[y as usize * W + x as usize] = c };
    for y in 0..H as i32 { for x in 0..W as i32 { set(x, y, rgb(h + y as f32 * 2.0, 48.0 - y as f32 * 0.4, 22.0 + y as f32 * 2.3)); } }
    let (sx, sy) = (5 + (r() * 18.0) as i32, 3 + (r() * 4.0) as i32);
    for y in 0..3 { for x in 0..3 { set(sx + x, sy + y, rgb(h + 40.0, 90.0, 84.0)); } }
    for layer in 0..3 {
        let l = layer as f32;
        let (a, b, base, amp) = (r() * 6.0, r() * 6.0, 11.0 + l * 4.0, 3.4 - l * 0.7);
        for i in 0..W as i32 {
            let top = (base + (i as f32 / 4.2 + a).sin() * amp + (i as f32 / 1.9 + b).sin() * amp * 0.4).round() as i32;
            for y in top..H as i32 { set(i, y, rgb(h + 90.0 - l * 14.0, 26.0 + l * 5.0, 40.0 - l * 11.0 + if y == top { 9.0 } else { 0.0 } - ((y - top) as f32).min(8.0) + r() * 2.5)); }
            if layer == 2 && i % 5 == 2 && r() > 0.35 {
                for y in 1..4 { set(i, top - y, rgb(h + 20.0, 26.0, 15.0)); }
                for y in 4..6 { for x in -1..2 { set(i + x, top - y, rgb(h + 78.0, 36.0, 24.0)); } }
                set(i, top - 6, rgb(h + 78.0, 36.0, 24.0));
            }
        }
    }
    ColorImage { size: [W, H], pixels: p }
}

/// The name itself, far too big for the frame.
pub fn letters(name: &str) -> ColorImage {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    let h = name_hue(name);
    let (w, t) = (480usize, 400usize);
    let mut p = vec![rgb(h, 46.0, 34.0); w * t];
    let font = FontRef::try_from_slice(include_bytes!("../assets/big.ttf")).unwrap();
    let scale = PxScale::from(620.0);
    let chars: Vec<char> = name.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_uppercase()).filter(|c| font.glyph_id(*c).0 != 0).take(3).collect();
    for (i, spot, c) in [(2, (436.0, 60.0), rgb(h + 10.0, 48.0, 42.0)), (1, (52.0, 344.0), rgb(h - 22.0, 50.0, 27.0)), (0, (240.0, 188.0), rgb(h + 28.0, 64.0, 56.0))] {
        let Some(ch) = chars.get(i) else { continue };
        let id = font.glyph_id(*ch);
        let adv = font.as_scaled(scale).h_advance(id);
        let cap = font.as_scaled(scale).ascent() * 0.74;
        let Some(o) = font.outline_glyph(id.with_scale_and_position(scale, ab_glyph::point(spot.0 - adv / 2.0, spot.1 + cap / 2.0))) else { continue };
        let b = o.px_bounds();
        o.draw(|x, y, cov| {
            let (x, y) = (x as i32 + b.min.x as i32, y as i32 + b.min.y as i32);
            if (0..w as i32).contains(&x) && (0..t as i32).contains(&y) { let q = &mut p[y as usize * w + x as usize]; *q = q.lerp_to_gamma(c, cov.clamp(0.0, 1.0)); }
        });
    }
    ColorImage { size: [w, t], pixels: p }
}

// ---------- the side thread ----------

type Job = (String, Part, Option<PathBuf>, u32, bool, String);
#[derive(Clone)]
pub struct Loader { jobs: Arc<(Mutex<Vec<Job>>, Condvar)> }
impl Loader {
    pub fn new(out: Sender<Loaded>, wake: impl Fn() + Send + Clone + 'static) -> Loader {
        let l = Loader { jobs: Default::default() };
        for _ in 0..2 {
            let (jobs, out, wake) = (l.jobs.clone(), out.clone(), wake.clone());
            std::thread::spawn(move || { sys::work_priority_low(); loop {
                let job = { let mut q = jobs.0.lock().unwrap(); loop { if let Some(j) = q.pop() { break j; } q = jobs.1.wait(q).unwrap(); } };
                let (id, part, path, tall, minecraft, name) = job;
                let r = path.and_then(|p| std::panic::catch_unwind(|| load(&p, part, tall)).ok().flatten());
                let l = match r {
                    Some((i, g, look)) => Loaded { tall, id, part, image: Some(i), grey: g, look },
                    None if part == Part::Logo => Loaded { tall, id, part, image: None, grey: None, look: Look::default() },
                    None => Loaded { tall, part, image: Some(if minecraft { landscape(&name) } else { letters(&name) }), grey: None, look: Look { hue: Some(name_hue(&name)), sat: 34.0, dark: false }, id },
                };
                if out.send(l).is_err() { return; }
                wake();
            } });
        }
        l
    }
    /// Newest first: what was asked for last is what's on screen now.
    pub fn ask(&self, id: &str, part: Part, path: Option<PathBuf>, tall: u32, minecraft: bool, name: &str) {
        self.jobs.0.lock().unwrap().push((id.into(), part, path, tall, minecraft, name.into()));
        self.jobs.1.notify_one();
    }
}
