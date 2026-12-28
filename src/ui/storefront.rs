//! The store, laid out like a shop window: one game in a banner across the top with its screenshots, then rows of big pictures.
use super::{look::{font, Style}, paint::*, App, Focus, How, Row1};
use crate::{art::{rgb, Part}, engine::{Cmd, Item}};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};
use std::{path::PathBuf, time::Duration};

/// Store pictures are this shape: Steam's large capsule, 616 by 353.
const CARD: f32 = 616.0 / 353.0;
/// The most cards across, on the very widest screens.
const MOST: usize = 16;
/// How long each picture in the spotlight stays before the next comes round.
const DWELL: f64 = 6.0;

/// Where the store has got to: which picture the spotlight shows, how far along each row is, how far down the page.
#[derive(Default)]
pub struct Front {
    /// Cards across one row, as last drawn.
    pub cols: usize,
    spot: Option<String>, slide: usize, slide_was: Option<usize>, slide_at: f64,
    first: Vec<f32>, first_want: Vec<usize>, term: String,
    scroll: f32, scroll_want: f32, sideways: f32,
    ask: Option<(String, f64)>, rest: Option<(usize, f64)>,
    by_mouse: bool, last_sel: Option<String>,
    cards: Vec<(usize, Rect)>,
}
impl Front {
    /// The mouse wheel: up and down scrolls the page, sideways turns the row under the mouse.
    pub fn wheel(&mut self, d: f32, sideways: bool) { if sideways { self.sideways += d; } else { self.scroll_want -= d; } }
}

/// Where everything goes. `spot` is the big picture and the panel beside or under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan { pub spot: Option<(Rect, Rect)>, pub rows: Rect, pub cols: usize, pub card: Vec2, pub gap: f32, pub label: f32, pub row_h: f32 }

/// Lays out the store in `area`: the spotlight if there's room for it, and cards as big as still fit a whole row below.
pub fn plan(area: Rect, u: f32) -> Plan {
    let inner = area.shrink2(vec2(u * 3.4, 0.0));
    let (gap, label, under) = (u * 2.4, u * 4.6, u * 6.4);
    let (mut spot, mut top) = (None, inner.top());
    if inner.height() >= u * 58.0 && inner.width() >= u * 60.0 {
        // Cards first: the fewest across, so the biggest, that still leave the spotlight its share of the height.
        // It's a banner, not half the page: about a third at most.
        let most = (inner.height() * 0.36).min(inner.width() * 0.28);
        let left = |c: usize| { let w = (inner.width() - gap * (c - 1) as f32) / c as f32; (w <= u * 46.0).then(|| inner.height() - w / CARD - (label + under + u * 1.6) - u * 3.0) };
        let h = (1..=MOST).filter_map(left).find(|h| *h >= (inner.height() * 0.28).max(u * 22.0)).map_or(most, |h| h.min(most));
        let w = h * 16.0 / 9.0;
        if inner.width() - w >= u * 52.0 {
            let media = Rect::from_min_size(inner.min, vec2(w, h));
            spot = Some((media, Rect::from_min_max(pos2(media.right() + u * 3.0, media.top() + u * 1.8), pos2(inner.right() - u * 1.8, media.bottom() - u * 1.8))));
            top = media.bottom() + u * 3.0;
        } else {
            // Narrow, or a screen standing up: the picture across the top and the words under it.
            let h = (inner.width() * 9.0 / 16.0).min(inner.height() * 0.4);
            let words = u * 24.0;
            if inner.height() - h - words >= u * 32.0 {
                let media = Rect::from_center_size(pos2(inner.center().x, inner.top() + h / 2.0), vec2(h * 16.0 / 9.0, h));
                let side = Rect::from_min_size(pos2(inner.left(), media.bottom() + u * 2.0), vec2(inner.width(), words));
                spot = Some((media, side));
                top = side.bottom() + u * 2.0;
            }
        }
    }
    let rows = Rect::from_min_max(pos2(inner.left(), top), pos2(inner.right(), area.bottom().max(top)));
    // As big as still lets a whole row show, and never too small to read.
    let extra = label + under + u * 1.6;
    let widest = (u * 46.0).min(((rows.height() - extra) * CARD).max(u * 20.0));
    let most = (((rows.width() + gap) / (u * 22.0 + gap)) as usize).clamp(1, MOST);
    let cols = (((rows.width() + gap) / (widest + gap)).ceil() as usize).clamp(1, most);
    let w = ((rows.width() - gap * (cols - 1) as f32) / cols as f32).max(1.0);
    let card = vec2(w, w / CARD);
    Plan { spot, rows, cols, card, gap, label, row_h: card.y + extra }
}

/// The line under a card.
pub fn card_line(g: &Item) -> String {
    let on = if g.source == "Steam" { "on Steam" } else { "on Epic" };
    if g.pinned { return format!("Already yours, {on}"); }
    match g.price.as_str() {
        "Free" if !g.note.is_empty() => format!("Free {on} {}", g.note),
        "Soon" if !g.note.is_empty() => format!("{} {on}", g.note),
        "Soon" => format!("Coming soon {on}"),
        "Free" => format!("Free {on}"),
        _ if g.off > 0 && !g.was.is_empty() => format!("Was {} {on}", g.was),
        _ => if g.source == "Steam" { "On Steam".into() } else { "On Epic".into() },
    }
}

impl App {
    /// The store's rows. A search is one long list, so it wraps into a grid instead.
    fn store_lines(&self) -> Vec<Row1> {
        let c = self.front.cols.max(1);
        if !self.view.shop.term.is_empty() && self.shelves.len() == 1 {
            let s = &self.shelves[0];
            return (s.from..s.to).step_by(c).enumerate().map(|(k, f)| Row1 { label: if k == 0 { s.label.clone() } else { String::new() }, from: f, to: (f + c).min(s.to) }).collect();
        }
        self.shelves.clone()
    }
    /// Along the row. It stops at the ends rather than jumping to another row.
    pub(crate) fn store_step(&mut self, by: i32) {
        self.front.rest = None;
        let lines = self.store_lines();
        let Some(at) = self.at() else { if let Some(&i) = self.shown.first() { let id = self.pool()[i].id.clone(); self.select(id, How::Step); } return };
        let Some(l) = lines.iter().find(|l| (l.from..l.to).contains(&at)) else { return };
        let to = (at as i32 + by).clamp(l.from as i32, l.to as i32 - 1) as usize;
        if to != at { let id = self.item(to).id.clone(); self.select(id, How::Step); }
    }
    /// Up or down a row, to the card in the same place on screen. False at the top or bottom.
    pub(crate) fn store_row(&mut self, by: i32) -> bool {
        self.front.rest = None;
        let lines = self.store_lines();
        let Some(at) = self.at() else { return false };
        let Some(k) = lines.iter().position(|l| (l.from..l.to).contains(&at)) else { return false };
        let Some(j) = usize::try_from(k as i32 + by).ok().filter(|j| *j < lines.len()) else { return false };
        let first = |k: usize| self.front.first_want.get(k).copied().unwrap_or(0);
        let col = (at - lines[k].from).saturating_sub(first(k));
        let i = (first(j) + col).min(lines[j].to - lines[j].from - 1);
        let id = self.item(lines[j].from + i).id.clone();
        self.select(id, How::Step);
        true
    }
    /// Where each card was drawn last, for tests.
    pub fn store_rects(&self) -> Vec<(usize, Rect)> { self.front.cards.clone() }
    /// Which game the spotlight is showing.
    pub fn spotlight(&self) -> Option<String> { self.front.spot.clone() }

    pub(crate) fn draw_store(&mut self, ui: &mut egui::Ui, r: Rect, dt: f32, _st: &Style) -> bool {
        let (u, pal) = (self.u, self.colors);
        let bar = self.top_bar(ui, r);
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        let area = Rect::from_min_max(pos2(r.left(), bar.bottom() + u * 2.4), pos2(r.right(), r.bottom().max(bar.bottom() + u * 2.4)));
        let plan = plan(area, u);
        self.front.cols = plan.cols;
        let lines = self.store_lines();
        self.front.cards.clear();
        if self.shown.is_empty() || lines.is_empty() { self.front.spot = None; return false; }
        let motion = self.look("motion") != "off";
        let ease = |now: &mut f32, want: f32, k: f32| -> bool { let d = want - *now; if d.abs() < 0.5 || !motion { *now = want; false } else { *now += d * (1.0 - (-dt * k).exp()); true } };
        let mut busy = false;

        // A new list starts at the left of every row.
        if self.front.first_want.len() != lines.len() || self.front.term != self.view.shop.term {
            self.front.first_want = vec![0; lines.len()];
            self.front.first = vec![0.0; lines.len()];
            self.front.term = self.view.shop.term.clone();
        }
        for (k, l) in lines.iter().enumerate() { let most = (l.to - l.from).saturating_sub(plan.cols); self.front.first_want[k] = self.front.first_want[k].min(most); }

        // Whatever is picked stays on screen, and its page is asked for once it's been picked a moment.
        let sel = self.at();
        if self.sel != self.front.last_sel {
            self.front.last_sel = self.sel.clone();
            if let Some(at) = sel {
                if let Some(k) = lines.iter().position(|l| (l.from..l.to).contains(&at)) {
                    let i = at - lines[k].from;
                    let f = &mut self.front.first_want[k];
                    if i < *f { *f = i; } else if i >= *f + plan.cols { *f = i + 1 - plan.cols; }
                    if !self.front.by_mouse {
                        let top = k as f32 * plan.row_h;
                        self.front.scroll_want = self.front.scroll_want.min(top).max(top + plan.row_h - plan.rows.height());
                    }
                }
            }
            self.front.by_mouse = false;
            self.front.ask = self.sel.clone().map(|id| (id, self.time + 0.25));
        }
        if let Some((id, t)) = self.front.ask.clone() {
            if self.time >= t { self.front.ask = None; if self.view.details.get(&id).is_none_or(|d| d.failed) { self.tell(Cmd::Detail(id)); } } else { ctx.request_repaint_after(Duration::from_secs_f64(t - self.time)); }
        }

        if let (Some((media, side)), Some(at)) = (plan.spot, sel) { busy |= self.draw_spot(&p, media, side, at, &ctx); } else { self.front.spot = self.sel.clone(); }

        // The rows.
        let total = lines.len() as f32 * plan.row_h;
        self.front.scroll_want = self.front.scroll_want.clamp(0.0, (total - plan.rows.height()).max(0.0));
        busy |= ease(&mut self.front.scroll, self.front.scroll_want, 20.0);
        let clip = p.with_clip_rect(plan.rows.expand2(vec2(u * 1.2, 0.0)).intersect(p.clip_rect()));
        let mouse = self.mouse.at.filter(|m| plan.rows.contains(*m) && !self.mouse_in_menu);
        let (mut page, mut hover, mut press, mut under) = (None, None, None, None);
        for (k, l) in lines.iter().enumerate() {
            let top = plan.rows.top() + k as f32 * plan.row_h - self.front.scroll;
            if mouse.is_some_and(|m| m.y >= top && m.y < top + plan.row_h) { under = Some(k); }
            busy |= ease(&mut self.front.first[k], self.front.first_want[k] as f32, 16.0);
            if top > plan.rows.bottom() || top + plan.row_h < plan.rows.top() { continue; }
            let len = l.to - l.from;
            if !l.label.is_empty() { clip.text(pos2(plan.rows.left(), top + plan.label - u * 1.3), Align2::LEFT_BOTTOM, &l.label, font("head", u * 2.6), pal.ink); }
            if len > plan.cols {
                // Arrows to turn the row, and where it's got to.
                let fw = self.front.first_want[k];
                let mut x = plan.rows.right();
                for (dir, glyph) in [(1, "\u{203A}"), (-1, "\u{2039}")] {
                    let b = Rect::from_min_max(pos2(x - u * 5.0, top + u * 0.2), pos2(x, top + plan.label - u * 0.9));
                    x = b.left() - u * 0.8;
                    let can = if dir < 0 { fw > 0 } else { fw + plan.cols < len };
                    let over = can && mouse.is_some_and(|m| b.contains(m));
                    clip.rect_filled(b, 0.0, if over { pal.line } else { pal.up });
                    clip.text(b.center(), Align2::CENTER_CENTER, glyph, font("head", u * 3.0), if can { pal.ink } else { pal.soft.gamma_multiply(0.35) });
                    if over && self.mouse.press.is_some_and(|m| b.contains(m)) { page = Some((k, dir)); }
                }
                let t = format!("{}\u{2013}{} of {}", fw + 1, (fw + plan.cols).min(len), len);
                clip.text(pos2(x - u * 0.8, top + plan.label - u * 1.3), Align2::RIGHT_BOTTOM, t, font("body", u * 1.8), pal.soft);
            }
            let f = self.front.first[k];
            let y = top + plan.label;
            for i in (f.floor() as usize)..((f.ceil() as usize + plan.cols).min(len)) {
                let n = l.from + i;
                let pic = Rect::from_min_size(pos2(plan.rows.left() + (i as f32 - f) * (plan.card.x + plan.gap), y), plan.card);
                if pic.right() < plan.rows.left() - u || pic.left() > plan.rows.right() + u { continue; }
                let cell = Rect::from_min_size(pic.min, vec2(plan.card.x, plan.row_h - plan.label - u * 1.6));
                let hit = cell.intersect(plan.rows);
                let over = mouse.is_some_and(|m| hit.contains(m));
                self.draw_card(&clip, pic, n, sel == Some(n), over);
                self.front.cards.push((n, cell));
                if over { hover = Some(n); if self.mouse.press.is_some() { press = Some(n); } }
            }
        }

        // The mouse: resting on a card picks it, clicking the picked one opens its page.
        if let Some(n) = press.filter(|_| page.is_none()) {
            if !self.menus.is_empty() { self.close(); } else {
                let id = self.item(n).id.clone();
                self.focus = Focus::Home;
                if self.sel.as_ref() == Some(&id) { self.want_play = true; } else { self.front.by_mouse = true; self.select(id, How::Step); }
            }
        } else if self.mouse.press.is_some_and(|m| area.contains(m)) && !self.mouse_in_menu && !self.menus.is_empty() { self.close(); }
        match hover {
            Some(n) if self.look("hover") != "off" && self.menus.is_empty() && self.sel.as_ref() != Some(&self.item(n).id) => {
                // Only a mouse that has moved and then stopped counts, so the rows sliding under a still one pick nothing.
                if self.mouse.moved { self.front.rest = Some((n, self.time + 0.3)); }
                if let Some((m, t)) = self.front.rest {
                    if m != n { self.front.rest = None; } else if self.time >= t { self.front.rest = None; self.front.by_mouse = true; let id = self.item(n).id.clone(); self.select(id, How::Quiet); } else { self.moving = true; }
                }
            }
            _ => self.front.rest = None,
        }
        if self.front.sideways.abs() >= u * 10.0 {
            let dir = -self.front.sideways.signum() as i32;
            self.front.sideways = 0.0;
            if let Some(k) = under { page = Some((k, dir)); }
        }
        if let Some((k, dir)) = page {
            let (l, cols) = (&lines[k], plan.cols);
            let len = l.to - l.from;
            let f = (self.front.first_want[k] as i32 + dir * cols as i32).clamp(0, len.saturating_sub(cols) as i32) as usize;
            self.front.first_want[k] = f;
            // A picked card turned out of sight hands over to one still showing.
            if let Some(at) = sel.filter(|a| (l.from..l.to).contains(a)) {
                let i = (at - l.from).clamp(f, (f + cols - 1).min(len - 1));
                if l.from + i != at { self.front.by_mouse = true; let id = self.item(l.from + i).id.clone(); self.select(id, How::Quiet); }
            }
            self.knock(&crate::sound::step());
            self.moving = true;
        }
        if total > plan.rows.height() {
            let h = plan.rows.height() * plan.rows.height() / total;
            let y = plan.rows.top() + (plan.rows.height() - h) * self.front.scroll / (total - plan.rows.height());
            p.rect_filled(Rect::from_min_size(pos2(r.right() - u * 1.4, y), vec2(u * 0.5, h)), 0.0, pal.line);
        }
        busy
    }

    /// A picture shown whole: any part the shape leaves over is filled with a dim copy of it. False if it isn't in yet.
    fn whole(&mut self, p: &Painter, r: Rect, id: &str, alpha: f32) -> bool {
        let Some((t, size)) = self.use_tex(id, Part::Wide).and_then(|t| t.t.as_ref().map(|t| (t.id(), t.size_vec2()))) else { return false };
        let k = (r.width() / size.x).min(r.height() / size.y);
        let fit = Rect::from_center_size(r.center(), size * k);
        if fit.width() < r.width() - 1.0 || fit.height() < r.height() - 1.0 { image(p, r, t, cover_uv(size, r.size(), r), Color32::from_gray(64).gamma_multiply(alpha), 0.0); }
        image(p, fit, t, FULL_UV, Color32::WHITE.gamma_multiply(alpha), 0.0);
        true
    }

    fn draw_card(&mut self, p: &Painter, pic: Rect, n: usize, on: bool, over: bool) {
        let (u, pal) = (self.u, self.colors);
        self.ask(n, Part::Wide, pic.height());
        let g = self.item(n).clone();
        let (hue, _) = self.hue(&g);
        p.rect_filled(pic, 0.0, rgb(hue, 25.0, 18.0));
        if !self.whole(p, pic, &g.id, 1.0) {
            let w = pic.width() - u * 3.0;
            let t = block(p, &g.name, fit(p, &g.name, "big", u * 3.0, w), Color32::WHITE, w, 3, 1.0);
            p.galley(pos2(pic.left() + u * 1.5, pic.bottom() - u * 1.5 - t.size().y), t, Color32::WHITE);
        }
        if on || over { p.rect_stroke(pic.expand(u * 0.45), 0.0, Stroke::new(u * if on { 0.5 } else { 0.25 }, if on { pal.lamp } else { pal.soft }), StrokeKind::Outside); }
        self.tag(p, pic.right_bottom() - vec2(u * 0.8, u * 0.8), &g, u * 2.0, hue);
        if g.pinned {
            let t = p.layout_no_wrap("Yours".into(), font("bold", u * 1.8), pal.lamp_ink);
            let b = Rect::from_min_size(pic.min + vec2(u * 0.8, u * 0.8), t.size() + vec2(u * 1.6, u * 0.8));
            p.rect_filled(b, 0.0, pal.ink);
            p.galley(b.min + vec2(u * 0.8, u * 0.4), t, pal.lamp_ink);
        }
        let t = line(p, &g.name, font("bold", u * 2.2), pal.ink, pic.width());
        p.galley(pos2(pic.left(), pic.bottom() + u * 1.1), t, pal.ink);
        let t = line(p, &card_line(&g), font("body", u * 1.8), pal.soft, pic.width());
        p.galley(pos2(pic.left(), pic.bottom() + u * 4.0), t, pal.soft);
    }

    /// The price tag, right-aligned to `corner`: a discount in the game's own color, then the price. Returns where it went.
    fn tag(&self, p: &Painter, corner: Pos2, g: &Item, size: f32, hue: f32) -> Rect {
        let pal = self.colors;
        if g.price == "See price" || g.price.is_empty() { return Rect::from_min_size(corner, Vec2::ZERO); }
        let pad = vec2(size * 0.55, size * 0.3);
        let free = g.price == "Free";
        let ink = if free { pal.lamp_ink } else { Color32::WHITE };
        let t = p.layout_no_wrap(g.price.clone(), font("head", size), ink);
        let mut r = Rect::from_min_max(corner - t.size() - pad * 2.0, corner);
        p.rect_filled(r, 0.0, if free { rgb(hue, 78.0, 80.0) } else { Color32::from_black_alpha(210) });
        p.galley(r.min + pad, t, ink);
        if g.off > 0 && !free {
            let o = p.layout_no_wrap(format!("-{}%", g.off), font("head", size), pal.lamp_ink);
            let b = Rect::from_min_max(pos2(r.left() - o.size().x - pad.x * 2.0, r.top()), pos2(r.left(), r.bottom()));
            p.rect_filled(b, 0.0, rgb(hue, 78.0, 80.0));
            p.galley(b.min + pad, o, pal.lamp_ink);
            r = r.union(b);
        }
        r
    }

    fn go_slide(&mut self, to: usize) {
        if to == self.front.slide { return; }
        self.front.slide_was = Some(self.front.slide);
        self.front.slide = to;
        self.front.slide_at = self.time;
        self.moving = true;
    }

    /// The picked game, large: its pictures on the left, what it is and what it costs on the right.
    fn draw_spot(&mut self, p: &Painter, media: Rect, side: Rect, n: usize, ctx: &egui::Context) -> bool {
        let (u, pal) = (self.u, self.colors);
        let g = self.item(n).clone();
        let d = self.view.details.get(&g.id).cloned();
        // The store's own picture first, then the screenshots.
        let mut slides: Vec<(String, Option<PathBuf>)> = vec![(g.id.clone(), None)];
        for (i, s) in d.iter().flat_map(|d| d.shots.iter()).enumerate() { if Some(s) != g.art.hero.as_ref() { slides.push((format!("{}#{}", g.id, i + 1), Some(s.clone()))); } }
        if self.front.spot.as_ref() != Some(&g.id) { self.front.spot = Some(g.id.clone()); self.front.slide = 0; self.front.slide_was = None; self.front.slide_at = self.time; }
        let count = slides.len();
        self.front.slide = self.front.slide.min(count - 1);
        let motion = self.look("motion") != "off";
        let over = self.mouse.at.filter(|m| media.contains(*m) && !self.mouse_in_menu);
        // It turns by itself, but not while you're looking closely or anything is open over it.
        if over.is_some() { self.front.slide_at = self.front.slide_at.max(self.time - DWELL + 2.0); }
        if count > 1 && motion && self.focused && over.is_none() && self.menus.is_empty() {
            let left = self.front.slide_at + DWELL - self.time;
            if left <= 0.0 { self.go_slide((self.front.slide + 1) % count); } else { ctx.request_repaint_after(Duration::from_secs_f64(left)); }
        }

        // Picture, words and thumbnails sit on one panel. The thumbnails are a block of four at its far end, if there's room.
        let banner = side.top() < media.bottom();
        if banner { p.rect_filled(Rect::from_min_max(media.min, pos2(side.right() + u * 1.8, media.bottom())), 0.0, pal.up); }
        let gap = u * 1.0;
        let th = (side.height() - gap) / 2.0;
        let tw = th * 16.0 / 9.0;
        let block_w = tw * 2.0 + gap;
        let thumbs = banner && count > 1 && side.width() - block_w >= u * 52.0;
        let w = if thumbs { side.width() - block_w - u * 3.0 } else { side.width() }.min(u * 86.0);
        let (now, next) = (self.front.slide, (self.front.slide + 1) % count);
        for (j, (id, path)) in slides.iter().enumerate() {
            let tall = if j == now || j == next { media.height() } else { th };
            if j == 0 { self.ask(n, Part::Wide, tall); } else { self.ask_path(id.clone(), Part::Wide, path.clone(), tall, false, &g.name); }
        }

        let (hue, _) = self.hue(&g);
        p.rect_filled(media, 0.0, rgb(hue, 25.0, 14.0));
        let fade = if motion { ((self.time - self.front.slide_at) / 0.4).clamp(0.0, 1.0) as f32 } else { 1.0 };
        let mut busy = fade < 1.0;
        let was_in = match self.front.slide_was.filter(|_| fade < 1.0) { Some(w) => { let id = slides[w.min(count - 1)].0.clone(); self.whole(p, media, &id, 1.0) } None => false };
        let id = slides[now].0.clone();
        if !self.whole(p, media, &id, fade) && !was_in && now == 0 {
            let room = media.width() - u * 8.0;
            let t = block(p, &g.name, fit(p, &g.name, "big", u * 7.0, room), Color32::WHITE, room, 3, 1.0);
            p.galley(pos2(media.left() + u * 4.0, media.bottom() - u * 4.0 - t.size().y), t, Color32::WHITE);
        }
        if count > 1 {
            // Where it's got to, along the foot of the picture.
            let (bw, bg) = (u * 2.6, u * 0.8);
            let x0 = media.center().x - (count as f32 * (bw + bg) - bg) / 2.0;
            for j in 0..count { p.rect_filled(Rect::from_min_size(pos2(x0 + j as f32 * (bw + bg), media.bottom() - u * 1.6), vec2(bw, u * 0.45)), 0.0, if j == now { pal.lamp } else { Color32::from_white_alpha(90) }); }
            if let Some(m) = over {
                // Arrows to turn it by hand.
                for (dir, glyph, x) in [(-1i32, "\u{2039}", media.left()), (1, "\u{203A}", media.right() - u * 6.0)] {
                    let b = Rect::from_min_size(pos2(x, media.center().y - u * 5.0), vec2(u * 6.0, u * 10.0));
                    let on = b.contains(m);
                    p.rect_filled(b, 0.0, Color32::from_black_alpha(if on { 200 } else { 120 }));
                    p.text(b.center(), Align2::CENTER_CENTER, glyph, font("head", u * 4.4), Color32::WHITE);
                    if on && self.mouse.press.is_some_and(|q| b.contains(q)) { self.go_slide((now as i32 + dir).rem_euclid(count as i32) as usize); busy = true; }
                }
            }
        }

        // The words.
        let x = side.left();
        let mut y = side.top();
        let title = block(p, &g.name, fit(p, &g.name, "head", u * 3.8, w), pal.ink, w, if side.height() >= u * 20.0 { 2 } else { 1 }, 1.05);
        let title_h = title.size().y;
        p.galley(pos2(x, y), title, pal.ink);
        y += title_h + u * 0.8;
        let mut facts: Vec<String> = d.iter().flat_map(|d| [d.genres.clone(), d.date.clone(), d.by.clone()]).filter(|s| !s.is_empty()).collect();
        if facts.is_empty() { facts.push(format!("On {}", g.source)); }
        if g.pinned { facts.insert(0, "Already in your library".into()); }
        let t = line(p, &facts.join("   \u{b7}   "), font("bold", u * 2.0), pal.soft, w);
        let facts_h = t.size().y;
        p.galley(pos2(x, y), t, pal.soft);
        y += facts_h + u * 1.3;

        // The button and price stand at the foot, and the blurb gets what's left.
        let bh = u * 5.2;
        let foot = side.bottom() - bh;
        let blurb = d.as_ref().map(|d| d.blurb.clone()).filter(|b| !b.is_empty()).or_else(|| self.view.shop.blurbs.get(&g.id).cloned());
        // Offline, or the store is busy. It's asked for again in a while, for as long as this game is up.
        let failed = d.as_ref().is_some_and(|d| d.failed);
        if failed && self.focused && self.front.ask.is_none() { self.front.ask = Some((g.id.clone(), self.time + 20.0)); ctx.request_repaint_after(Duration::from_secs(20)); }
        let (text, ink) = match (&blurb, &d) { (Some(b), _) => (b.clone(), pal.ink), (None, Some(_)) if failed => (format!("{}'s page isn't loading right now. Sidewall will try again.", g.source), pal.soft), (None, None) => ("Fetching the store page.".to_string(), pal.soft), (None, Some(_)) => (String::new(), pal.soft) };
        let size = u * 2.0;
        let rows = ((foot - u * 1.0 - y) / (size * 1.35)).floor().clamp(0.0, 7.0) as usize;
        if rows > 0 && !text.is_empty() { p.galley(pos2(x, y), block(p, &text, font("body", size), ink, w, rows, 1.35), ink); }
        if thumbs {
            for j in 0..count.min(4) {
                let b = Rect::from_min_size(pos2(side.right() - block_w + (j % 2) as f32 * (tw + gap), side.top() + (j / 2) as f32 * (th + gap)), vec2(tw, th));
                p.rect_filled(b, 0.0, pal.line);
                let id = slides[j].0.clone();
                self.whole(p, b, &id, 1.0);
                let on = self.mouse.at.is_some_and(|m| b.contains(m)) && !self.mouse_in_menu;
                if j == now || on { p.rect_stroke(b.expand(u * 0.3), 0.0, Stroke::new(u * if j == now { 0.4 } else { 0.25 }, if j == now { pal.lamp } else { pal.soft }), StrokeKind::Outside); }
                if on && self.mouse.press.is_some_and(|m| b.contains(m)) { self.go_slide(j); busy = true; }
            }
        }
        let label = self.verb(&g);
        let fill = if self.can_play() { Some(pal.lamp) } else { None };
        let (b, pressed) = self.button(p, pos2(x, foot), bh, label, "head", u * 2.3, u * 3.6, fill, 1.0);
        if pressed { self.close(); self.want_play = true; }
        // The price beside it.
        let mut px = b.right() + u * 2.4;
        let mid = b.center().y;
        if g.off > 0 && g.price != "Free" {
            let o = p.layout_no_wrap(format!("-{}%", g.off), font("head", u * 2.6), pal.lamp_ink);
            let c = Rect::from_min_size(pos2(px, mid - o.size().y / 2.0 - u * 0.5), o.size() + vec2(u * 2.0, u * 1.0));
            p.rect_filled(c, 0.0, rgb(hue, 78.0, 80.0));
            p.galley(c.min + vec2(u * 1.0, u * 0.5), o, pal.lamp_ink);
            px = c.right() + u * 1.6;
            if !g.was.is_empty() {
                let t = p.layout_no_wrap(g.was.clone(), font("body", u * 2.0), pal.soft);
                let r = Rect::from_min_size(pos2(px, mid - t.size().y / 2.0), t.size());
                p.galley(r.min, t, pal.soft);
                p.line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], Stroke::new((u * 0.2).max(1.0), pal.soft));
                px = r.right() + u * 1.2;
            }
        }
        let end = x + w;
        let price = match (g.price.as_str(), g.note.is_empty()) { ("See price", _) => String::new(), ("Soon", true) => "Coming soon".into(), ("Soon", false) => g.note.clone(), ("Free", false) => format!("Free {}", g.note), (s, _) => s.to_string() };
        if !price.is_empty() && px < end {
            let t = line(p, &price, font("head", u * 2.7), pal.ink, end - px);
            p.galley(pos2(px, mid - t.size().y / 2.0), t, pal.ink);
        }
        busy
    }
}
