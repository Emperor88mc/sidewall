//! Plain-language bits: when, how long, where from.
use crate::engine::{Item, Kind};
use chrono::{Local, TimeZone};

pub fn plural(n: usize, w: &str) -> String { format!("{} {w}{}", thousands(n as i64), if n == 1 { "" } else { "s" }) }
fn thousands(n: i64) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(','); } o.push(c); } o }
pub fn days_ago(unix: i64) -> i64 { Local.timestamp_opt(unix, 0).single().map(|t| (Local::now().date_naive() - t.date_naive()).num_days()).unwrap_or(0) }
pub fn last_played(last: i64) -> String {
    if last <= 0 { return "Not played yet".into(); }
    match days_ago(last) {
        d if d <= 0 => "Played today".into(), 1 => "Played yesterday".into(), d @ 2..=13 => format!("Played {d} days ago"), d @ 14..=59 => format!("Played {} weeks ago", (d as f32 / 7.0).round()),
        d @ 60..=699 => format!("Played {} months ago", (d as f32 / 30.4).round()), d => format!("Played {} ago", plural((d as f32 / 365.0).round() as usize, "year")),
    }
}
fn total(s: i64) -> Option<String> {
    let h = s as f64 / 3600.0;
    match s { ..=59 => None, 60..=3599 => Some(format!("{} in all", plural((s / 60) as usize, "minute"))), _ if h < 9.95 => { let r = (h * 10.0).round() / 10.0; Some(format!("{r} hour{} in all", if r == 1.0 { "" } else { "s" })) } _ => Some(format!("{} in all", plural(h.round() as usize, "hour"))) }
}
/// When, and how long in all: "Played today. 33 hours in all."
pub fn played(g: &Item) -> String { let mut p = vec![last_played(g.last)]; p.extend(total(g.seconds)); p.join(". ") + "." }
pub fn facts(g: &Item, running_since: Option<i64>, starting: bool) -> String {
    match g.kind {
        Kind::Store => {
            let mut p = vec![if g.price == "Soon" { "Not out yet".into() } else if g.was.is_empty() || g.price == g.was { g.price.clone() } else { format!("{}, was {}", g.price, g.was) }];
            if g.price == "Free" && !g.note.is_empty() { p[0] = format!("Free {}", g.note); } else if !g.note.is_empty() { p[0] = g.note.clone(); }
            p.push(format!("On {}", g.source));
            if g.pinned { p.push("Already in your library".into()); }
            return p.join(". ") + ".";
        }
        Kind::Owned => { let mut p = vec!["Yours, not installed".to_string()]; p.extend(total(g.seconds)); p.push(format!("On {}", g.source)); return p.join(". ") + "."; }
        Kind::Here => {}
    }
    if let Some(since) = running_since {
        let m = ((crate::now() - since) / 60).max(0);
        return match m { 0 => "Playing now".into(), 1..=59 => format!("Playing now, {} so far", plural(m as usize, "minute")), _ => format!("Playing now, {} h {} min so far", m / 60, m % 60) };
    }
    if starting { return "Starting. The first few seconds can be quiet.".into(); }
    let from = match g.source.as_str() { _ if g.hub => Some("Every version in one place".into()), "Minecraft" if !g.inside => None, "Minecraft" => Some("Minecraft, through Prism".into()), "PC" => None, "Added by you" => Some("Added by you".into()), s => Some(format!("On {s}")) };
    let mut p = vec![last_played(g.last)];
    p.extend(total(g.seconds));
    p.extend(from);
    if g.update { p.push("Steam has an update for it".into()); }
    p.join(". ") + "."
}
fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i', 'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o', 'ú' | 'ù' | 'û' | 'ü' => 'u', 'ñ' => 'n', 'ç' => 'c', c => c }).filter(|c| c.is_alphanumeric()).collect()
}
/// Matches part of the name, or its initials ("dbd").
pub fn matches(name: &str, query: &str) -> bool {
    let q = plain(query);
    if q.is_empty() { return true; }
    let initials: String = name.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.chars().next()).collect::<String>().to_lowercase();
    plain(name).contains(&q) || q.chars().count() > 1 && initials.starts_with(&q)
}
pub fn clock(style: &str) -> (String, String) {
    let n = Local::now();
    let full = match style { "24" => true, "12" => false, _ => crate::sys::time_24h() };
    (if full { n.format("%H:%M").to_string() } else { n.format("%-I:%M").to_string() }, n.format("%A, %B %-d").to_string())
}
