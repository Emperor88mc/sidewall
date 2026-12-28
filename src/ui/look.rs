//! Colors, sizes and the choices under Look and feel.
use crate::art::rgb;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::{collections::HashMap, sync::Arc};

pub struct Choice { pub key: &'static str, pub label: &'static str, pub options: &'static [(&'static str, &'static str)] }
/// First value of each is the default.
pub const CHOICES: &[Choice] = &[
    Choice { key: "windowView", label: "In a window", options: &[("shelf", "Bookshelf"), ("covers", "Covers"), ("wall", "Wall")] },
    Choice { key: "fullView", label: "Full screen", options: &[("shelf", "Bookshelf"), ("wall", "Wall"), ("covers", "Covers")] },
    Choice { key: "hover", label: "Pointing at a game opens it", options: &[("on", "On"), ("off", "Off")] },
    Choice { key: "size", label: "Open game size", options: &[("medium", "Half the wall"), ("large", "Most of the wall"), ("small", "A third of the wall")] },
    Choice { key: "order", label: "Order", options: &[("recent", "Last played"), ("most", "Most played"), ("name", "A to Z")] },
    Choice { key: "color", label: "Color", options: &[("game", "Follows the game"), ("violet", "Violet"), ("blue", "Blue"), ("teal", "Teal"), ("green", "Green"), ("amber", "Amber"), ("red", "Red"), ("pink", "Pink"), ("grey", "Grey")] },
    Choice { key: "names", label: "Names on closed games", options: &[("on", "On"), ("off", "Off")] },
    Choice { key: "fade", label: "Fade neglected games", options: &[("on", "On"), ("off", "Off")] },
    Choice { key: "motion", label: "Motion", options: &[("smooth", "Smooth"), ("quick", "Quick"), ("off", "Off")] },
    Choice { key: "text", label: "Text size", options: &[("normal", "Normal"), ("large", "Large"), ("small", "Small")] },
    Choice { key: "clock", label: "Clock", options: &[("auto", "Same as Windows"), ("12", "12-hour"), ("24", "24-hour")] },
    Choice { key: "idle", label: "Idle clock after", options: &[("4", "4 minutes"), ("10", "10 minutes"), ("30", "30 minutes"), ("never", "Never"), ("1", "1 minute")] },
    Choice { key: "after", label: "When a game starts", options: &[("stay", "Stay open"), ("hide", "Hide until it closes")] },
];
pub fn get(look: &HashMap<String, String>, key: &str) -> &'static str {
    let c = CHOICES.iter().find(|c| c.key == key).expect("known choice");
    look.get(key).and_then(|v| c.options.iter().find(|o| o.0 == v)).unwrap_or(&c.options[0]).0
}
/// The next value along, and wrapping round.
pub fn turn(look: &HashMap<String, String>, key: &str, by: i32) -> &'static str {
    let c = CHOICES.iter().find(|c| c.key == key).expect("known choice");
    let i = c.options.iter().position(|o| o.0 == get(look, key)).unwrap_or(0) as i32;
    c.options[(i + by).rem_euclid(c.options.len() as i32) as usize].0
}

/// Numbers from the user's own style file, kept inside sensible limits.
pub struct Style { pub hue: Option<f32>, pub sat: Option<f32>, pub ground: f32, pub gap: f32, pub corners: f32, pub slat_light: f32, pub bar: f32, pub speed: Option<f32>, pub cover: f32, pub volume: f32 }
impl Style {
    pub fn new(s: &HashMap<String, String>) -> Style {
        let n = |k: &str, lo: f32, hi: f32| s.get(k).and_then(|v| v.split_whitespace().next()?.parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(lo, hi));
        Style { hue: n("hue", 0.0, 360.0), sat: n("saturation", 0.0, 100.0), ground: n("background", 0.0, 40.0).unwrap_or(12.0), gap: n("gap", 0.0, 40.0).unwrap_or(3.0), corners: n("corners", 0.0, 60.0).unwrap_or(0.0),
            slat_light: n("slat_light", 10.0, 100.0).unwrap_or(80.0) / 100.0, bar: n("bar", 10.0, 30.0).unwrap_or(14.0), speed: n("speed", 4.0, 60.0), cover: n("cover", 11.0, 50.0).unwrap_or(19.0), volume: n("volume", 0.0, 200.0).unwrap_or(100.0) / 100.0 }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Palette { pub ground: Color32, pub up: Color32, pub line: Color32, pub ink: Color32, pub soft: Color32, pub lamp: Color32, pub lamp_ink: Color32 }
impl Palette {
    pub fn new(h: f32, s: f32, ground: f32) -> Palette {
        Palette { ground: rgb(h, s, ground), up: rgb(h, s, ground + 8.0), line: rgb(h, s, ground + 20.0), ink: rgb(h, 40.0, 95.0), soft: rgb(h, 22.0, 78.0), lamp: rgb(h, 78.0, 80.0), lamp_ink: rgb(h, 50.0, 11.0) }
    }
    pub fn towards(self, o: Palette, t: f32) -> Palette {
        let m = |a: Color32, b: Color32| if t >= 1.0 || (a.r().abs_diff(b.r()) as u32 + a.g().abs_diff(b.g()) as u32 + a.b().abs_diff(b.b()) as u32) < 5 { b } else {
            let c = |x: u8, y: u8| { let d = (y as f32 - x as f32) * t; (x as f32 + if d > 0.0 { d.max(1.0) } else if d < 0.0 { d.min(-1.0) } else { 0.0 }).round() as u8 };
            Color32::from_rgb(c(a.r(), b.r()), c(a.g(), b.g()), c(a.b(), b.b())) };
        Palette { ground: m(self.ground, o.ground), up: m(self.up, o.up), line: m(self.line, o.line), ink: m(self.ink, o.ink), soft: m(self.soft, o.soft), lamp: m(self.lamp, o.lamp), lamp_ink: m(self.lamp_ink, o.lamp_ink) }
    }
}
pub fn fixed_color(name: &str) -> Option<(f32, f32)> {
    Some(match name { "violet" => (265.0, 34.0), "blue" => (215.0, 40.0), "teal" => (180.0, 38.0), "green" => (145.0, 34.0), "amber" => (36.0, 42.0), "red" => (355.0, 42.0), "pink" => (325.0, 38.0), "grey" => (265.0, 4.0), _ => return None })
}

const FONTS: &[(&str, &[u8])] = &[
    ("head", include_bytes!("../../assets/head.ttf")), ("big", include_bytes!("../../assets/big.ttf")), ("spine", include_bytes!("../../assets/spine.ttf")),
    ("clock", include_bytes!("../../assets/clock.ttf")), ("body", include_bytes!("../../assets/body.ttf")), ("bold", include_bytes!("../../assets/bold.ttf")),
];
/// Which of Windows' own fonts are needed for characters ours don't have.
pub fn extra_fonts(text: &str) -> Vec<&'static str> {
    let f = ab_glyph::FontRef::try_from_slice(FONTS[0].1).unwrap();
    use ab_glyph::Font;
    let mut v = vec![];
    for c in text.chars().filter(|c| !c.is_whitespace() && f.glyph_id(*c).0 == 0) {
        let n = match c as u32 { 0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0x3000..=0x303F => "YuGothB.ttc", 0xAC00..=0xD7AF | 0x1100..=0x11FF => "malgun.ttf", _ => "segoeui.ttf" };
        if !v.contains(&n) { v.push(n); }
        // Japanese fonts miss many simplified Chinese characters.
        if (0x4E00..=0x9FFF).contains(&(c as u32)) && !v.contains(&"msyh.ttc") { v.push("msyh.ttc"); }
    }
    v.sort();
    v
}
pub fn fonts(extra: &[&'static str]) -> FontDefinitions {
    let mut d = FontDefinitions::empty();
    for (n, b) in FONTS { d.font_data.insert(n.to_string(), Arc::new(FontData::from_static(b))); }
    let more: Vec<String> = extra.iter().filter_map(|n| { d.font_data.insert(n.to_string(), Arc::new(FontData::from_owned(crate::sys::system_font(n)?))); Some(n.to_string()) }).collect();
    let with = |n: &str| [vec![n.to_string()], more.clone()].concat();
    for (n, _) in FONTS { d.families.insert(FontFamily::Name((*n).into()), with(n)); }
    d.families.insert(FontFamily::Proportional, with("body"));
    d.families.insert(FontFamily::Monospace, with("body"));
    d
}
pub fn font(name: &str, size: f32) -> FontId { FontId::new(size, FontFamily::Name(name.into())) }
pub fn setup(ctx: &egui::Context) { ctx.set_fonts(fonts(&[])); ctx.options_mut(|o| { o.zoom_with_keyboard = false; o.theme_preference = egui::ThemePreference::Dark; }); }
