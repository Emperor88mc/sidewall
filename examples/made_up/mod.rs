//! Invented games with pictures painted on the spot, so screenshots never need anyone else's art.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
enum Scene { Peaks, Sea, City, Space, Pines, Dunes, Castle, Volcano }
use Scene::*;

/// Name, scene, color of the sky, color near the ground.
const GAMES: &[(&str, Scene, f32, f32)] = &[
    ("Lantern Tide", Sea, 222.0, 28.0), ("Tin Kingdom", Castle, 14.0, 42.0), ("Hollow Orbit", Space, 268.0, 320.0), ("Wolfwinter", Pines, 205.0, 190.0),
    ("Neon Orchard", City, 285.0, 330.0), ("Saltglass Desert", Dunes, 200.0, 32.0), ("Little Volcano", Volcano, 335.0, 18.0), ("The Long Way Down", Peaks, 250.0, 12.0),
    ("Moth & Ember", Pines, 275.0, 22.0), ("Deepwater Nine", Sea, 190.0, 165.0), ("Copper Skies", Peaks, 24.0, 44.0), ("Last Light Station", Space, 215.0, 38.0),
    ("Paperstorm City", City, 205.0, 48.0), ("Kite Season", Dunes, 196.0, 60.0), ("Sunken Crown", Castle, 175.0, 145.0), ("Iron Meadow", Pines, 95.0, 58.0),
    ("Static Bloom", City, 310.0, 185.0), ("Ghostline Express", Peaks, 232.0, 285.0), ("Ashen Harbor", Sea, 8.0, 34.0), ("Starling Drift", Space, 178.0, 225.0),
    ("Red Mesa Run", Dunes, 340.0, 20.0), ("Thornwick Keep", Castle, 258.0, 300.0), ("Cinderfall", Volcano, 260.0, 8.0), ("Quiet Glacier", Peaks, 196.0, 210.0),
];
pub fn name(n: usize) -> &'static str { GAMES[n % GAMES.len()].0 }

fn hash(x: i64, k: i64) -> f32 { let mut h = (x.wrapping_mul(0x9E37_79B9_7F4A_7C15u64 as i64) ^ k.wrapping_mul(0x632B_E59B_D9B4_E019)) as u64; h ^= h >> 31; h = h.wrapping_mul(0xD6E8_FEB8_6659_FD93); h ^= h >> 32; (h % 10_000) as f32 / 10_000.0 }
fn step(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn noise(x: f32, k: i64) -> f32 { let i = x.floor(); let (a, b) = (hash(i as i64, k), hash(i as i64 + 1, k)); a + (b - a) * step(0.0, 1.0, x - i) }
fn rough(x: f32, k: i64) -> f32 { (0..5).map(|o| noise(x * (1 << o) as f32, k + o as i64) / (2 << o) as f32).sum() }
type C = [f32; 3];
fn mix(a: C, b: C, t: f32) -> C { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
fn hsl(h: f32, s: f32, l: f32) -> C { std::array::from_fn(|i| { let k = ([0.0, 8.0, 4.0][i] + h.rem_euclid(360.0) / 30.0) % 12.0; l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) }) }

/// How high the land stands at `x` on one layer: 0 is far away, 1 is close.
fn land(s: Scene, x: f32, near: f32, k: i64) -> f32 {
    match s {
        Peaks => { let r = 1.0 - (2.0 * rough(x * (1.3 + near), k) - 1.0).abs(); 0.62 - near * 0.42 + (r - 0.6) * (0.95 - near * 0.45) }
        Pines => { let w = 0.05 + near * 0.1; let i = (x / w).floor(); let c = (x / w - i - 0.5).abs() * 2.0; let tall = (0.1 + near * 0.3) * (0.55 + hash(i as i64, k) * 0.6); 0.36 - near * 0.3 + rough(x * 1.5, k + 9) * 0.12 + tall * (1.0 - c) * (0.75 + 0.25 * ((1.0 - c) * 5.0).fract()) }
        City => { let w = 0.05 + near * 0.06; let i = (x / w).floor(); let e = x / w - i; let h = hash(i as i64, k); let spire = if h > 0.8 && (e - 0.5).abs() < 0.04 { 0.09 } else { 0.0 }; 0.2 - near * 0.12 + h * h * (0.55 - near * 0.12) + spire }
        Dunes => 0.42 - near * 0.36 + ((x * (2.2 + near) + k as f32 * 1.7).sin() * 0.5 + (x * 5.1 + k as f32).sin() * 0.14) * (0.12 + near * 0.05),
        Castle => {
            let hill = 0.3 - near * 0.22 + rough(x * 2.0, k) * 0.2;
            if !(0.3..0.7).contains(&near) { return hill; }
            let towers = [(0.0, 0.055, 0.68), (-0.15, 0.04, 0.54), (0.16, 0.042, 0.58), (-0.27, 0.034, 0.42), (0.28, 0.034, 0.44)];
            let t = towers.iter().map(|(c, w, h)| { let d = (x - 0.89 - c).abs(); if d < *w { h + if ((x * 90.0).floor() as i64) % 2 == 0 { 0.018 } else { 0.0 } } else { 0.0 } }).fold(0.0, f32::max);
            let roof = towers.iter().map(|(c, w, h)| h + 0.14 * (1.0 - (x - 0.89 - c).abs() / (w * 1.15))).zip(towers).filter(|(_, (c, w, _))| (x - 0.89 - c).abs() < w * 1.15 && *w < 0.05).map(|(h, _)| h).fold(0.0, f32::max);
            let wall = if (x - 0.89).abs() < 0.3 { 0.34 + if ((x * 60.0).floor() as i64) % 2 == 0 { 0.015 } else { 0.0 } } else { 0.0 };
            hill.max(t).max(roof).max(wall)
        }
        Volcano => { let d = (x - 0.89).abs(); if near < 0.45 { (0.74 - d.max(0.075) * 1.05 + rough(x * 9.0, k) * 0.05).max(0.24) } else { 0.4 - near * 0.34 + rough(x * 2.4, k) * 0.16 } }
        Sea | Space => 0.0,
    }
}

fn paint(n: usize, x: f32, y: f32, px: f32) -> C {
    let (_, s, h1, h2) = GAMES[n];
    let k = n as i64 * 101 + 7;
    let up = 1.0 - y;
    let (top, low, dark) = (hsl(h1, 0.62, 0.13), hsl(h2, 0.82, 0.66), hsl(h1, 0.55, 0.055));
    let line = match s { Sea => 0.4, Space => -0.2, _ => 0.25 };
    let mut c = mix(low, hsl((h1 + h2) / 2.0 + if (h1 - h2).abs() > 180.0 { 180.0 } else { 0.0 }, 0.6, 0.36), step(line, line + 0.32, up));
    c = mix(c, top, step(line + 0.12, 1.02, up));
    // Stars, fewer near the ground.
    let (sx, sy) = ((x * 46.0).floor(), (y * 46.0).floor());
    let r = hash(sx as i64 * 977 + sy as i64, k);
    if r > 0.86 { let at = (0.2 + 0.6 * hash(sx as i64, sy as i64 + k), 0.2 + 0.6 * hash(sy as i64, sx as i64 - k)); let d = ((x * 46.0 - sx - at.0).powi(2) + (y * 46.0 - sy - at.1).powi(2)).sqrt() / 46.0; c = mix(c, [1.0; 3], step(0.0022 * (r - 0.4), 0.0, d) * step(line + 0.25, 0.95, up)); }
    // A sun or a moon.
    let (cx, cy, size) = match s { Space => (0.96, 0.56, 0.27), Sea => (0.89, 0.6, 0.15), City => (0.78, 0.6, 0.19), Volcano => (0.89, 0.83, 0.0), _ => (0.68 + hash(k, 3) * 0.42, 0.7, 0.105) };
    let d = ((x - cx).powi(2) + (up - cy).powi(2)).sqrt();
    let glow = hsl(h2, 0.95, 0.72);
    c = mix(c, glow, (-(d - size).max(0.0) * 6.5).exp() * 0.62);
    if size > 0.0 {
        let mut disc = mix(hsl(h2, 0.9, 0.9), hsl(h2, 0.85, 0.68), step(0.2, -0.2, up - cy));
        if matches!(s, Space) { let light = step(-0.35, 1.0, ((x - cx) * -0.7 + (up - cy) * 0.7) / size); let band = noise((up - cy) * 26.0 + noise(x * 5.0, k) * 1.2, k + 4); disc = mix(hsl(h1, 0.6, 0.07), mix(hsl(h2, 0.7, 0.56), hsl(h2 + 24.0, 0.75, 0.74), band), light); }
        if matches!(s, City) { let cut = ((up - cy) * 60.0 + 30.0).fract(); if up < cy && cut < 0.42 { disc = c; } }
        c = mix(c, disc, step(px, -px, d - size));
    }
    match s {
        Space => {
            // Its ring passes behind the planet at the top and in front at the bottom.
            let (rx, ry) = ((x - cx) * 0.94 + (up - cy) * 0.34, (up - cy) * 0.94 - (x - cx) * 0.34);
            let e = (rx * rx + (ry * 4.6).powi(2)).sqrt();
            if (0.36..0.52).contains(&e) && !(ry > 0.0 && d < size) { c = mix(c, hsl(h2 + 14.0, 0.7, 0.8), (0.25 + 0.6 * noise(e * 70.0, k)) * step(0.36, 0.375, e) * step(0.52, 0.505, e)); }
            let (mx, my) = (x - 0.42, up - 0.8); let m = (mx * mx + my * my).sqrt();
            c = mix(c, mix(hsl(h1, 0.5, 0.1), hsl(h1, 0.5, 0.72), step(-0.05, 0.05, my - mx)), step(px, -px, m - 0.05));
            // The ground you're standing on.
            let g = 0.1 + rough(x * 2.2, k) * 0.13; c = mix(c, dark, step(-px, px, g - up));
        }
        Sea => {
            if up < line {
                let deep = (line - up) / line;
                let wave = (noise(x * (9.0 - deep * 5.0) + y * 3.0, (y * 170.0 / (1.0 + deep * 2.0)) as i64 + k) - 0.5).abs();
                c = mix(hsl(h2, 0.55, 0.42), dark, step(0.0, 1.0, deep * 1.15));
                c = mix(c, glow, step(0.2 + deep * 0.12, 0.0, (x - cx).abs() + wave * 0.24) * (0.95 - deep * 0.5) * step(0.12, 0.4, wave));
            }
            for i in 0..2 { let f = i as f32; let h = line + (rough(x * 2.6 + f * 7.0, k + i) - 0.42) * (0.3 - f * 0.12) * step(0.1, 0.75, (x - 0.89).abs()); if up > line && up < h { c = mix(low, dark, 0.42 + f * 0.3); } }
            // A small boat with a lamp.
            let (bx, by) = (x - 0.7, up - 0.3);
            let hull = by < 0.028 && by > 0.0 && bx.abs() < 0.075 + by * 0.9;
            let sail = by > 0.034 && by < 0.24 && bx > 0.004 && bx < 0.1 * (1.0 - (by - 0.034) / 0.206) || by > 0.05 && by < 0.2 && bx < -0.006 && bx > -0.065 * (1.0 - (by - 0.05) / 0.15) || bx.abs() < 0.003 && by > 0.0 && by < 0.26;
            if hull || sail { c = mix(dark, c, if hull { 0.0 } else { 0.12 }); }
            c = mix(c, [1.0, 0.86, 0.55], (-((bx + 0.055).powi(2) + (by - 0.05).powi(2)).sqrt() * 60.0).exp());
        }
        _ => {
            if matches!(s, Volcano) {
                // Smoke and fire over the crater.
                let v = up - 0.62; let wide = 0.05 + v.max(0.0) * 0.5;
                if v > 0.0 { let puff = noise(x * 13.0 + noise(up * 9.0, k) * 2.0, (up * 11.0) as i64 + k); c = mix(c, hsl(h2, 0.95, 0.6), step(wide, 0.0, (x - 0.89 - v * 0.12).abs()) * (0.35 + 0.5 * puff) * (1.0 - v)); }
            }
            const N: usize = 5;
            for i in 0..N {
                let near = i as f32 / (N - 1) as f32;
                let h = land(s, x + if matches!(s, Castle | Volcano) { 0.0 } else { i as f32 * 3.7 }, near, k + i as i64 * 13);
                let mut g = mix(mix(low, hsl(h1, 0.5, 0.3), 0.45), dark, step(0.0, 0.95, near + 0.1));
                g = mix(g, low, (1.0 - near) * 0.3 * step(0.35, 0.0, up)); // haze in the valleys
                if matches!(s, City) && near > 0.2 { let (wx, wy) = ((x + i as f32 * 3.7) * (125.0 - near * 45.0), up * (105.0 - near * 35.0)); if wx.fract() > 0.45 && wy.fract() > 0.5 && up < h - 0.02 && hash(wx as i64, wy as i64 + k + i as i64) > 0.66 { g = mix(g, hsl(h2 + 20.0 * hash(wx as i64, k), 0.95, 0.72), 0.85); } }
                if matches!(s, Volcano) && near < 0.45 { let v = 0.68 - up; let run = (x - 0.89 + (rough(up * 7.0, k) - 0.48) * 0.16 * v.max(0.0) * 4.0).abs(); if v > 0.0 { g = mix(g, [1.0, 0.62, 0.2], step(0.018 + v * 0.02, 0.0, run) * step(0.42, 0.0, v)); } }
                if matches!(s, Castle) && near == 0.5 { let (wx, wy) = (x * 46.0, up * 24.0); if (wx.fract() - 0.5).abs() < 0.13 && (wy.fract() - 0.5).abs() < 0.24 && up > 0.3 && up < 0.66 && hash(wx as i64, wy as i64 + k) > 0.5 { g = hsl(44.0, 0.95, 0.7); } }
                c = mix(c, g, step(-px, px, h - up));
            }
            // Snow, embers or fireflies.
            let q = 17.0; let (sx, sy) = ((x * q).floor(), (y * q).floor()); let r = hash(sx as i64 + 31, sy as i64 * 57 + k);
            if r > 0.72 { let d = ((x * q - sx - 0.2 - 0.6 * hash(sx as i64, k)).powi(2) + (y * q - sy - 0.2 - 0.6 * hash(sy as i64, k)).powi(2)).sqrt() / q; c = mix(c, hsl(h2, 1.0, 0.86), step(0.0055 * (r - 0.4), 0.0, d) * 0.85); }
        }
    }
    let shade = 1.0 - 0.3 * ((x - 0.89).powi(2) + (y - 0.5).powi(2)).min(1.0);
    c.map(|v| (v * shade).clamp(0.0, 1.0))
}

/// Paints every game once into `dir`, on as many cores as there are, and gives back the files in order.
pub fn pictures(dir: &Path) -> Vec<PathBuf> {
    const H: u32 = 720;
    std::fs::create_dir_all(dir).unwrap();
    let files: Vec<PathBuf> = (0..GAMES.len()).map(|n| dir.join(format!("{n:02}.png"))).collect();
    std::thread::scope(|t| for (n, f) in files.iter().enumerate().filter(|(_, f)| !f.exists()) {
        t.spawn(move || {
            // Two by two samples for each dot, for smooth edges.
            let img = image::RgbImage::from_fn(H * 16 / 9, H, |x, y| { let s = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].map(|(a, b)| paint(n, (x as f32 + a) / H as f32, (y as f32 + b) / H as f32, 0.7 / H as f32)); image::Rgb(std::array::from_fn(|i| (s.iter().map(|c| c[i]).sum::<f32>() * 63.75 + 0.5) as u8)) });
            img.save(f).unwrap();
        });
    });
    files
}
