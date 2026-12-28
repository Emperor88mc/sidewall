//! A few drawing helpers. Everything ends up as plain textured triangles.
use eframe::egui::{epaint::{text::{LayoutJob, TextWrapping}, Galley, RectShape, Vertex}, pos2, vec2, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, TextFormat, TextureId, Vec2};
use std::sync::Arc;

pub const FULL_UV: Rect = Rect { min: Pos2 { x: 0.0, y: 0.0 }, max: Pos2 { x: 1.0, y: 1.0 } };

/// The piece of a picture that shows through `window`, when the picture fills `area` around the same middle.
pub fn cover_uv(tex: Vec2, area: Vec2, window: Rect) -> Rect {
    let k = (area.x / tex.x).max(area.y / tex.y).max(window.width() / tex.x).max(window.height() / tex.y);
    let half = vec2(window.width() / (tex.x * k), window.height() / (tex.y * k)) / 2.0;
    Rect::from_min_max(pos2(0.5 - half.x, 0.5 - half.y), pos2(0.5 + half.x, 0.5 + half.y))
}
pub fn image(p: &Painter, r: Rect, t: TextureId, uv: Rect, tint: Color32, corner: f32) {
    if corner < 1.0 {
        let mut m = Mesh::with_texture(t);
        m.add_rect_with_uv(r, uv, tint);
        p.add(m);
    } else { p.add(RectShape::filled(r, corner, tint).with_texture(t, uv)); }
}
/// A picture with its light and shadow worked into it, on a small grid.
pub fn shaded(p: &Painter, r: Rect, t: TextureId, uv: Rect, light: impl Fn(f32, f32) -> u8, alpha: f32) {
    const X: [f32; 4] = [0.0, 0.35, 0.62, 1.0];
    const Y: [f32; 5] = [0.0, 0.35, 0.38, 0.845, 1.0];
    let mut m = Mesh::with_texture(t);
    for y in Y { for x in X { m.vertices.push(Vertex { pos: r.lerp_inside(vec2(x, y)), uv: uv.lerp_inside(vec2(x, y)), color: Color32::from_gray(light(x, y)).gamma_multiply(alpha) }); } }
    for j in 0..Y.len() as u32 - 1 { for i in 0..X.len() as u32 - 1 { let a = j * X.len() as u32 + i; m.add_triangle(a, a + 1, a + 5); m.add_triangle(a, a + 5, a + 4); } }
    p.add(m);
}
fn quad(p: &Painter, r: Rect, c: [Color32; 4]) {
    if r.width() <= 0.0 || r.height() <= 0.0 { return; }
    let mut m = Mesh::default();
    for (pos, c) in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().zip(c) { m.colored_vertex(pos, c); }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
}
pub fn fade_x(p: &Painter, r: Rect, a: Color32, b: Color32) { quad(p, r, [a, b, b, a]); }
pub fn fade_y(p: &Painter, r: Rect, a: Color32, b: Color32) { quad(p, r, [a, a, b, b]); }

/// Soft light behind a dark logo.
pub fn glow(p: &Painter, r: Rect, c: Color32) {
    let mut m = Mesh::default();
    const N: u32 = 40;
    let rings = [(0.0, 1.0), (0.45, 0.72), (0.75, 0.25), (1.0, 0.0)];
    for (k, a) in rings {
        for i in 0..N {
            let t = i as f32 / N as f32 * std::f32::consts::TAU;
            m.vertices.push(Vertex { pos: r.center() + vec2(t.cos() * r.width(), t.sin() * r.height()) * 0.5 * k, uv: eframe::egui::epaint::WHITE_UV, color: c.gamma_multiply(a) });
        }
    }
    for q in 0..rings.len() as u32 - 1 { for i in 0..N { let (a, b) = (q * N + i, q * N + (i + 1) % N); m.add_triangle(a, b, a + N); m.add_triangle(b, b + N, a + N); } }
    p.add(m);
}

/// Text that wraps, and ends in dots when there isn't room for all of it.
pub fn block(p: &Painter, s: &str, f: FontId, c: Color32, width: f32, rows: usize, spacing: f32) -> Arc<Galley> {
    let h = f.size * spacing;
    let mut j = LayoutJob::single_section(s.into(), TextFormat { font_id: f, color: c, line_height: Some(h), ..Default::default() });
    j.wrap = TextWrapping { max_width: width.max(10.0), max_rows: rows, break_anywhere: rows == 1, overflow_character: Some('\u{2026}') };
    p.fonts(|x| x.layout_job(j))
}
/// The size at which the longest word still fits on a line, so no word is ever cut in two.
pub fn fit(p: &Painter, s: &str, face: &str, size: f32, width: f32) -> FontId {
    let f = super::look::font(face, size);
    let widest = s.split(|c: char| c.is_whitespace() || c == '-').map(|w| p.layout_no_wrap(format!("{w}-"), f.clone(), Color32::WHITE).size().x).fold(1.0, f32::max);
    FontId { size: size * (width / widest).clamp(0.4, 1.0), ..f }
}
pub fn line(p: &Painter, s: &str, f: FontId, c: Color32, width: f32) -> Arc<Galley> { block(p, s, f, c, width, 1, 1.2) }

pub fn shadow_text(p: &Painter, at: Pos2, a: Align2, s: &str, f: FontId, c: Color32) {
    let d = f.size * 0.02;
    for (x, y) in [(0.0, 2.0), (2.0, 0.0), (-2.0, 0.0), (0.0, -1.0), (0.0, 4.0)] { p.text(at + vec2(x * d, y * d), a, s, f.clone(), Color32::from_black_alpha((c.a() as f32 * 0.22) as u8)); }
    p.text(at, a, s, f, c);
}
