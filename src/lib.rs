pub mod art;
pub mod engine;
pub mod owned;
pub mod pads;
pub mod scan;
pub mod settings;
pub mod shop;
pub mod sound;
pub mod stop;
pub mod store;
pub mod sys;
pub mod tuner;
pub mod ui;
pub mod vdf;

use std::{io::Write, path::PathBuf};

/// What people see. The number in Cargo.toml is for the file's own details.
pub const RELEASE: &str = "Open Alpha 1";

/// Takes the Windows user name out of anything meant to be shared.
pub fn scrub(s: &str) -> String {
    let home = sys::folder(sys::Folder::Profile).to_string_lossy().into_owned();
    if home.len() < 4 { return s.into(); }
    let mut out = s.to_string();
    for h in [home.replace('\\', "/"), home.replace('\\', "\\\\"), home] {
        // Windows paths come in any mix of capitals.
        while let Some(i) = out.to_ascii_lowercase().find(&h.to_ascii_lowercase()) { out.replace_range(i..i + h.len(), "(user folder)"); }
    }
    // The name can turn up on its own too, in a folder on another drive or shortened by Windows.
    let name = home_name();
    if name.chars().count() > 2 {
        let short: String = name.chars().filter(|c| !c.is_whitespace()).take(6).collect();
        out = out.split_inclusive(['\\', '/', '\n', '"']).map(|p| {
            let (body, end) = match p.char_indices().last() { Some((i, c)) if ['\\', '/', '\n', '"'].contains(&c) => p.split_at(i), _ => (p, "") };
            let b = body.trim_end_matches('\r').to_lowercase();
            if b == name.to_lowercase() || b.starts_with(&format!("{}~", short.to_lowercase())) { format!("(user name){end}") } else { p.to_string() }
        }).collect();
    }
    out
}
fn home_name() -> String { sys::folder(sys::Folder::Profile).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
/// Everything useful for fixing a problem, and nothing about who it is.
pub fn report(gpu: &str, ram: u64) -> String {
    let log = std::fs::read(data_dir().join("log.txt")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    let screens: Vec<String> = sys::monitors().iter().map(|m| format!("{}x{} at {} Hz", m.w, m.h, m.hz)).collect();
    scrub(&format!("Sidewall {RELEASE} ({})\n{}, {ram} GB of memory\nScreens: {}\n\nLast notes:\n{}\n", env!("CARGO_PKG_VERSION"), if gpu.is_empty() { "Unknown graphics card" } else { gpu }, screens.join(", "), lines[lines.len().saturating_sub(25)..].join("\n")))
}

pub fn data_dir() -> PathBuf { sys::folder(sys::Folder::LocalAppData).join("Sidewall") }

pub fn log(what: &str, detail: impl std::fmt::Display) {
    // The same trouble at every look for games would push everything else out of a problem report.
    static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
    let line = format!("{what}  {detail}");
    if let Ok(mut s) = SAID.try_lock() { if s.contains(&line) { return; } if s.len() > 200 { s.clear(); } s.push(line.clone()); }
    let f = data_dir().join("log.txt");
    if std::fs::metadata(&f).map(|m| m.len() > 512 * 1024).unwrap_or(false) { let _ = std::fs::remove_file(&f); }
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
        let _ = writeln!(o, "{}  {line}\r", chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"));
    }
}
pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
