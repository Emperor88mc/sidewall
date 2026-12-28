//! "What should I play?": runs along the shelf, slows down, and stops on a game that's been left alone for a while.
use super::{menu::Menu, words, App, Filter, How};
use crate::{engine::{Item, Kind}, sound};
use std::hash::{BuildHasher, RandomState};

/// The games it passes, the last one being the pick, and when it moves on.
pub(super) struct Spin { path: Vec<String>, at: usize, next: f64 }

/// Which of these to suggest. Anything played in the last two weeks waits its turn, and the longer it's been, the likelier.
pub fn choose(games: &[(&str, i64)], roll: u64) -> Option<usize> {
    let days: Vec<i64> = games.iter().map(|g| if g.1 <= 0 { 180 } else { words::days_ago(g.1).clamp(0, 365) }).collect();
    let rested = days.iter().any(|d| *d >= 14);
    let weight = |d: i64| if rested && d < 14 { 0 } else { d as u64 + 1 };
    let sum: u64 = days.iter().map(|d| weight(*d)).sum();
    let mut left = roll.checked_rem(sum)?;
    days.iter().position(|d| { let w = weight(*d); if left < w { true } else { left -= w; false } })
}

impl App {
    fn suggestable(g: &Item) -> bool { g.kind == Kind::Here && !g.hidden }
    /// With one game there is nothing to choose between.
    pub fn may_pick(&self) -> bool { self.view.games.iter().filter(|g| Self::suggestable(g)).nth(1).is_some() }
    pub fn spinning(&self) -> bool { self.spin.is_some() }

    pub fn start_pick(&mut self) {
        if self.spin.is_some() || self.starting.is_some() || !self.may_pick() { return; }
        self.close();
        if self.filter != Filter::All { self.show(Filter::All); }
        if !self.query.is_empty() { self.search(String::new()); }
        let games: Vec<(&str, i64)> = self.shown.iter().map(|&i| &self.view.games[i]).filter(|g| Self::suggestable(g) && self.sel.as_ref() != Some(&g.id) && self.running(&g.id).is_none()).map(|g| (g.id.as_str(), g.last)).collect();
        // Nothing comes up twice until everything has had a go.
        let fresh: Vec<_> = games.iter().copied().filter(|g| !self.offered.contains(g.0)).collect();
        let again = fresh.is_empty();
        let pool = if again { games } else { fresh };
        let Some(id) = choose(&pool, RandomState::new().hash_one(self.frame)).map(|i| pool[i].0.to_string()) else { return };
        if again { self.offered.clear(); }
        self.offered.insert(id.clone());

        let n = self.shown.len();
        let to = (0..n).find(|&i| self.item(i).id == id).unwrap_or(0);
        // On from the open game if that's a good length, or a run-up of the same sort of length if not.
        let ahead = (to + n - self.at().unwrap_or(0)) % n;
        let steps = if self.look("motion") == "off" { 0 } else { [ahead, ahead + n].into_iter().find(|s| (10..=30).contains(s)).unwrap_or(22.min(n * 3)) };
        let path = (0..=steps).rev().map(|back| self.item((to + n * (steps / n + 1) - back) % n).id.clone()).collect();
        self.spin = Some(Spin { path, at: 0, next: self.time });
        self.moving = true;
    }

    /// Moves the spin along. Called every frame.
    pub(super) fn turn_spin(&mut self) {
        let Some(s) = &self.spin else { return };
        self.moving = true;
        if self.time < s.next { return; }
        if s.at >= s.path.len() { return self.land(); }
        let (id, done, last) = (s.path[s.at].clone(), s.at as f64 / (s.path.len() - 1).max(1) as f64, s.at + 1 == s.path.len());
        let slow = if self.look("motion") == "quick" { 0.6 } else { 1.0 };
        let wait = if last { 0.55 } else { 0.045 + 0.26 * done.powi(3) } * slow;
        if let Some(s) = &mut self.spin { s.at += 1; s.next = self.time + wait; }
        // Games can come and go while it turns.
        let Some(place) = (0..self.shown.len()).find(|&i| self.item(i).id == id) else { if last { self.spin = None; } return };
        self.select(id, How::Quiet);
        if last { self.knock(&sound::land()); } else { self.knock(&sound::slide(place as f32 / self.shown.len().max(2) as f32)); }
    }
    /// Straight to the pick, for when it has stopped or someone can't wait.
    pub(super) fn land(&mut self) {
        let Some(id) = self.spin.take().and_then(|s| s.path.last().cloned()) else { return };
        if !(0..self.shown.len()).any(|i| self.item(i).id == id) { return; }
        self.select(id.clone(), How::Quiet);
        self.open(Menu::Pick(id));
    }
}
