//! Everything that is really Windows' business, behind one small door.
#[cfg(all(windows, not(feature = "pretend")))] mod windows;
#[cfg(all(windows, not(feature = "pretend")))] pub use windows::*;
#[cfg(any(not(windows), feature = "pretend"))] mod fake;
#[cfg(any(not(windows), feature = "pretend"))] pub use fake::*;
/// Whether this is the real PC, where a change can be checked by looking again.
pub const REAL: bool = cfg!(all(windows, not(feature = "pretend")));
#[cfg(any(not(windows), feature = "pretend"))] pub mod fake_state { pub use super::fake::{CALLS, RUNNING, STEAM_APP}; }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hive { User, Machine }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Folder { LocalAppData, AppData, ProgramData, ProgramFiles, StartMenu, CommonStartMenu, Desktop, CommonDesktop, Profile }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor { pub id: String, pub primary: bool, pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub work: [i32; 4], pub hz: u32, pub best_hz: u32 }

pub fn monitor_names(m: &[Monitor]) -> Vec<String> {
    (0..m.len()).map(|i| if m.len() == 1 { "Only monitor".into() } else if i == 0 { "Left monitor".into() } else if i == m.len() - 1 { "Right monitor".into() } else if m.len() == 3 { "Middle monitor".into() } else { format!("Monitor {}", i + 1) }).collect()
}
