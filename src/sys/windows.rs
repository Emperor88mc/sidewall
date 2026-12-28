use super::*;
use crate::stop::Proc;
use std::{collections::HashSet, ffi::c_void, mem::{size_of, zeroed}, os::windows::{ffi::OsStrExt, process::CommandExt}, path::{Path, PathBuf}, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*}, Storage::FileSystem::*, System::{Com::{*, Urlmon::URLDownloadToFileW}, Diagnostics::ToolHelp::*, Power::*, Registry::*, SystemInformation::*, Threading::*}, UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}};

fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn wp(p: &Path) -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() }
fn from_w(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]) }

/// Turns a path written in a store's files into one we can open.
pub fn map(p: &str) -> PathBuf { p.into() }
pub fn rel(p: &str) -> PathBuf { p.into() }

// ---------- registry ----------

struct Key(HKEY);
impl Drop for Key { fn drop(&mut self) { unsafe { RegCloseKey(self.0); } } }
fn hive(h: Hive) -> HKEY { match h { Hive::User => HKEY_CURRENT_USER, Hive::Machine => HKEY_LOCAL_MACHINE } }
/// Game stores are 32-bit programs, so that is the half of the registry they write to first. Newer ones use the other,
/// and a key can be in both with different things in it.
fn keys(h: Hive, path: &str, access: u32) -> impl Iterator<Item = Key> {
    let path = w(path);
    [KEY_WOW64_32KEY, KEY_WOW64_64KEY].into_iter().filter_map(move |half| { let mut k = null_mut(); (unsafe { RegOpenKeyExW(hive(h), path.as_ptr(), 0, access | half, &mut k) } == 0).then_some(Key(k)) })
}
fn raw(h: Hive, path: &str, name: &str) -> Option<(u32, Vec<u8>)> { keys(h, path, KEY_QUERY_VALUE).find_map(|k| value(&k, name)) }
fn value(k: &Key, name: &str) -> Option<(u32, Vec<u8>)> {
    unsafe {
        let (mut t, mut n) = (0, 0u32);
        let name = w(name);
        if RegQueryValueExW(k.0, name.as_ptr(), null(), &mut t, null_mut(), &mut n) != 0 { return None; }
        let mut b = vec![0u8; n as usize];
        (RegQueryValueExW(k.0, name.as_ptr(), null(), &mut t, b.as_mut_ptr(), &mut n) == 0).then(|| { b.truncate(n as usize); (t, b) })
    }
}
pub fn reg_str(h: Hive, path: &str, name: &str) -> Option<String> {
    match raw(h, path, name)? {
        (REG_SZ | REG_EXPAND_SZ, b) => Some(from_w(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())),
        (REG_DWORD, b) if b.len() >= 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]).to_string()),
        _ => None,
    }
}
pub fn reg_keys(h: Hive, path: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for k in keys(h, path, KEY_ENUMERATE_SUB_KEYS) {
        for i in 0.. {
            let mut b = [0u16; 256];
            let mut n = 256;
            if unsafe { RegEnumKeyExW(k.0, i, b.as_mut_ptr(), &mut n, null(), null_mut(), null_mut(), null_mut()) } != 0 { break; }
            let name = from_w(&b[..n as usize]);
            if !out.contains(&name) { out.push(name); }
        }
    }
    out
}
fn set_user(path: &str, name: &str, kind: u32, data: &[u8]) -> bool {
    unsafe {
        let mut k = null_mut();
        if RegCreateKeyExW(HKEY_CURRENT_USER, w(path).as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut k, null_mut()) != 0 { return false; }
        let k = Key(k);
        RegSetValueExW(k.0, w(name).as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) == 0
    }
}
fn set_user_str(path: &str, name: &str, v: &str) -> bool { set_user(path, name, REG_SZ, &w(v).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>()) }
fn set_user_num(path: &str, name: &str, v: u32) -> bool { set_user(path, name, REG_DWORD, &v.to_le_bytes()) }
fn del_user(path: &str, name: &str) { for k in keys(Hive::User, path, KEY_SET_VALUE) { unsafe { RegDeleteValueW(k.0, w(name).as_ptr()); } } }
fn num(path: &str, name: &str, otherwise: u32) -> u32 { reg_str(Hive::User, path, name).and_then(|s| s.parse().ok()).unwrap_or(otherwise) }

// ---------- places ----------

pub fn folder(f: Folder) -> PathBuf {
    let id = match f {
        Folder::LocalAppData => CSIDL_LOCAL_APPDATA, Folder::AppData => CSIDL_APPDATA, Folder::ProgramData => CSIDL_COMMON_APPDATA, Folder::ProgramFiles => CSIDL_PROGRAM_FILES,
        Folder::StartMenu => CSIDL_STARTMENU, Folder::CommonStartMenu => CSIDL_COMMON_STARTMENU, Folder::Desktop => CSIDL_DESKTOPDIRECTORY, Folder::CommonDesktop => CSIDL_COMMON_DESKTOPDIRECTORY, Folder::Profile => CSIDL_PROFILE,
    };
    let mut b = [0u16; 260];
    unsafe { SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, b.as_mut_ptr()); }
    from_w(&b).into()
}
pub fn drives() -> Vec<PathBuf> {
    let bits = unsafe { GetLogicalDrives() };
    (0..26).filter(|i| bits >> i & 1 == 1).map(|i| format!("{}:\\", (b'A' + i) as char)).filter(|d| unsafe { GetDriveTypeW(w(d).as_ptr()) } == 3).map(PathBuf::from).collect()
}

// ---------- programs ----------

/// The plain list of program names, the same one Task Manager shows, in lower case and without .exe.
/// It never opens a game's process, so there is nothing here for an anti-cheat to object to.
pub fn processes() -> HashSet<String> {
    let mut out = HashSet::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return out; }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            let n = from_w(&e.szExeFile).to_lowercase();
            let n = n.strip_suffix(".exe").unwrap_or(&n).to_string();
            // Roblox leaves itself running with no window after you close it. That isn't playing.
            if n != "robloxplayerbeta" || has_window(e.th32ProcessID) { out.insert(n); }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}
fn has_window(pid: u32) -> bool {
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> BOOL {
        let find = &mut *(p as *mut (u32, bool));
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == find.0 && IsWindowVisible(h) != 0 { find.1 = true; return 0; }
        1
    }
    let mut find = (pid, false);
    unsafe { EnumWindows(Some(each), &mut find as *mut _ as LPARAM); }
    find.1
}

struct Held(HANDLE);
impl Drop for Held { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
impl Held {
    fn open(pid: u32, access: u32) -> Option<Held> { let h = unsafe { OpenProcess(access, 0, pid) }; (!h.is_null()).then_some(Held(h)) }
    fn path(&self) -> String { let mut b = [0u16; 1024]; let mut n = 1024; if unsafe { QueryFullProcessImageNameW(self.0, 0, b.as_mut_ptr(), &mut n) } != 0 { from_w(&b[..n as usize]) } else { String::new() } }
    /// When it started, in Unix seconds.
    fn born(&self) -> i64 {
        unsafe { let mut t: [FILETIME; 4] = zeroed(); let [a, b, c, d] = &mut t; if GetProcessTimes(self.0, a, b, c, d) == 0 { return 0; } ((t[0].dwHighDateTime as i64) << 32 | t[0].dwLowDateTime as i64) / 10_000_000 - 11_644_473_600 }
    }
    fn cmd(&self) -> String {
        #[link(name = "ntdll")]
        unsafe extern "system" { fn NtQueryInformationProcess(h: HANDLE, class: u32, out: *mut c_void, len: u32, need: *mut u32) -> i32; }
        const COMMAND_LINE: u32 = 60;
        unsafe {
            let mut n = 0;
            NtQueryInformationProcess(self.0, COMMAND_LINE, null_mut(), 0, &mut n);
            if n < 16 || n > 1 << 20 { return String::new(); }
            // A length in bytes, then the text itself after a 16-byte head. Kept in u64s so it's lined up.
            let mut b = vec![0u64; n as usize / 8 + 1];
            if NtQueryInformationProcess(self.0, COMMAND_LINE, b.as_mut_ptr() as *mut c_void, n, &mut n) < 0 { return String::new(); }
            let len = (b[0] & 0xffff) as usize / 2;
            String::from_utf16_lossy(std::slice::from_raw_parts((b.as_ptr() as *const u16).add(8), len.min((b.len() * 8 - 16) / 2)))
        }
    }
    fn gone(&self, wait: std::time::Duration) -> bool { unsafe { WaitForSingleObject(self.0, wait.as_millis() as u32) == WAIT_OBJECT_0 } }
}
/// Every program running, and where from. Only looked at when someone asks to stop a game.
pub fn programs() -> Vec<Proc> { list(|_| true) }
/// Only the Javas, to tell which Minecraft is up. No other program is opened for this.
pub fn javas() -> Vec<Proc> { list(|n| n.eq_ignore_ascii_case("javaw")) }
fn list(want: impl Fn(&str) -> bool) -> Vec<Proc> {
    let mut out = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return out; }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            let n = from_w(&e.szExeFile);
            let name = if n.to_lowercase().ends_with(".exe") { n[..n.len() - 4].to_string() } else { n };
            if !want(&name) { ok = Process32NextW(snap, &mut e); continue; }
            let mut p = Proc { pid: e.th32ProcessID, name, ..Default::default() };
            if let Some(h) = Held::open(p.pid, PROCESS_QUERY_LIMITED_INFORMATION) {
                (p.path, p.born) = (h.path(), h.born());
                if p.name.to_lowercase().starts_with("java") { p.cmd = h.cmd(); }
            }
            out.push(p);
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}
/// Asks these programs to close, the way their X button does, and makes any that haven't after `grace`.
/// A frozen one isn't given as long. `force` skips the asking. True once every one of them is gone.
pub fn close(list: &[Proc], force: bool, grace: std::time::Duration) -> bool {
    use std::time::{Duration, Instant};
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> BOOL { let mut pid = 0; GetWindowThreadProcessId(h, &mut pid); if IsWindowVisible(h) != 0 { (*(p as *mut Vec<(u32, isize)>)).push((pid, h as isize)); } 1 }
    let mut all = true;
    let mut held: Vec<(u32, Held)> = vec![];
    for p in list {
        // Held from here on, so its number can't pass to another program half way.
        match Held::open(p.pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE) {
            Some(h) if h.born() == p.born => held.push((p.pid, h)),
            Some(_) => {}
            None => if unsafe { GetLastError() } == ERROR_ACCESS_DENIED { all = false; },
        }
    }
    if !force {
        let mut wins: Vec<(u32, isize)> = vec![];
        unsafe { EnumWindows(Some(each), &mut wins as *mut _ as LPARAM); }
        wins.retain(|w| held.iter().any(|h| h.0 == w.0));
        for w in &wins { unsafe { PostMessageW(w.1 as HWND, WM_CLOSE, 0, 0); } }
        let start = Instant::now();
        while !wins.is_empty() && start.elapsed() < grace {
            held.retain(|h| !h.1.gone(Duration::ZERO));
            if held.is_empty() { break; }
            if start.elapsed() > Duration::from_secs(4) && wins.iter().any(|w| unsafe { IsHungAppWindow(w.1 as HWND) } != 0) { break; }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    for (_, h) in &held { if !h.gone(Duration::ZERO) { unsafe { TerminateProcess(h.0, 1); } } }
    for (_, h) in &held { all &= h.gone(Duration::from_secs(3)); }
    all
}

pub fn open(target: &str, args: &str, dir: Option<&Path>) -> Result<(), (u32, String)> {
    let (t, a, d) = (w(target), w(args), dir.map(wp));
    unsafe {
        CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let mut e: SHELLEXECUTEINFOW = zeroed();
        e.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        e.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        e.lpFile = t.as_ptr();
        if !args.is_empty() { e.lpParameters = a.as_ptr(); }
        if let Some(d) = &d { e.lpDirectory = d.as_ptr(); }
        e.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut e) != 0 { return Ok(()); }
        let code = GetLastError();
        Err((code, std::io::Error::from_raw_os_error(code as i32).to_string()))
    }
}
/// Windows lets a program have two downloads at a time from one place unless told otherwise, which is slow for a page of pictures.
pub fn more_downloads() {
    #[link(name = "wininet")]
    unsafe extern "system" { fn InternetSetOptionW(h: *const c_void, option: u32, value: *const c_void, len: u32) -> BOOL; }
    const PER_SERVER: [u32; 2] = [73, 74]; // the limits for HTTP 1.1 and 1.0
    let n = 8u32;
    for o in PER_SERVER { unsafe { InternetSetOptionW(null(), o, &n as *const _ as *const c_void, 4); } }
}
/// Err(true) means the server says there is no such picture; Err(false) means try again another day.
pub fn download(url: &str, to: &Path) -> Result<(), bool> {
    let r = unsafe { URLDownloadToFileW(null_mut(), w(url).as_ptr(), wp(to).as_ptr(), 0, null_mut()) };
    if r == 0 { Ok(()) } else { Err(matches!(r as u32, 0x800C0006 | 0x80070002)) }
}
pub fn pick_file(title: &str, pictures: bool, dir: &Path) -> Option<PathBuf> {
    let d = rfd::FileDialog::new().set_title(title);
    let d = if pictures { d.add_filter("Pictures", &["jpg", "jpeg", "png", "bmp", "gif", "webp"]) } else { d.add_filter("Programs and shortcuts", &["exe", "lnk", "url", "bat"]) };
    if dir.is_dir() { d.set_directory(dir) } else { d }.pick_file()
}
pub fn sleep_pc() { unsafe { SetSuspendState(0, 0, 0); } }
pub fn shut_down(restart: bool) {
    // No "force" flag: anything with unsaved work still gets to stop it.
    let _ = std::process::Command::new("shutdown.exe").args([if restart { "/r" } else { "/s" }, "/t", "0"]).creation_flags(0x0800_0000).spawn();
}
pub fn work_priority_low() { unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); } }

// ---------- the PC ----------

pub fn ram_gb() -> u64 { unsafe { let mut m: MEMORYSTATUSEX = zeroed(); m.dwLength = size_of::<MEMORYSTATUSEX>() as u32; GlobalMemoryStatusEx(&mut m); (m.ullTotalPhys + (1 << 29)) >> 30 } }
pub fn gpu() -> String {
    let mut names = vec![];
    unsafe {
        let mut d: DISPLAY_DEVICEW = zeroed();
        d.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        while EnumDisplayDevicesW(null(), names.len() as u32, &mut d, 0) != 0 { names.push(from_w(&d.DeviceString)); }
    }
    names.iter().find(|n| ["NVIDIA", "Radeon", "Arc"].iter().any(|x| n.contains(x))).or(names.first()).cloned().unwrap_or_default()
}
fn mode(id: &str, n: u32) -> Option<DEVMODEW> {
    unsafe { let mut m: DEVMODEW = zeroed(); m.dmSize = size_of::<DEVMODEW>() as u16; (EnumDisplaySettingsW(w(id).as_ptr(), n, &mut m) != 0).then_some(m) }
}
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
        let list = &mut *(p as *mut Vec<Monitor>);
        let mut i: MONITORINFOEXW = zeroed();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(h, &mut i as *mut _ as *mut MONITORINFO) != 0 {
            let (r, k) = (i.monitorInfo.rcMonitor, i.monitorInfo.rcWork);
            list.push(Monitor { id: from_w(&i.szDevice), primary: i.monitorInfo.dwFlags & 1 != 0, x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, work: [k.left, k.top, k.right - k.left, k.bottom - k.top], hz: 0, best_hz: 0 });
        }
        1
    }
    let mut v: Vec<Monitor> = vec![];
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(each), &mut v as *mut _ as LPARAM); }
    v.sort_by_key(|m| (m.x, m.y));
    for m in &mut v {
        let Some(now) = mode(&m.id, ENUM_CURRENT_SETTINGS) else { continue };
        m.hz = now.dmDisplayFrequency;
        m.best_hz = (0..).map_while(|i| mode(&m.id, i)).filter(|x| x.dmPelsWidth == now.dmPelsWidth && x.dmPelsHeight == now.dmPelsHeight && x.dmBitsPerPel == now.dmBitsPerPel && unsafe { x.Anonymous2.dmDisplayFlags } & 2 == 0)
            .map(|x| x.dmDisplayFrequency).max().unwrap_or(0).max(m.hz);
    }
    v
}
/// Without `keep` it is only a trial: a restart alone brings the old speed back.
pub fn set_hz(id: &str, hz: u32, keep: bool) -> Result<(), String> {
    let mut m = mode(id, ENUM_CURRENT_SETTINGS).ok_or("That monitor isn't connected.")?;
    m.dmDisplayFrequency = hz;
    m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    unsafe {
        let n = w(id);
        let mut r = ChangeDisplaySettingsExW(n.as_ptr(), &m, null_mut(), CDS_TEST, null());
        if r == 0 { r = ChangeDisplaySettingsExW(n.as_ptr(), &m, null_mut(), if keep { CDS_UPDATEREGISTRY } else { 0 }, null()); }
        if r == 0 { Ok(()) } else { Err(format!("Windows wouldn't switch that monitor to {hz} Hz.")) }
    }
}
const GAMEBAR: &str = r"Software\Microsoft\GameBar";
const CAPTURE: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";
const GPU: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
pub fn game_mode() -> bool { num(GAMEBAR, "AutoGameModeEnabled", 1) != 0 }
pub fn set_game_mode(on: bool) { set_user_num(GAMEBAR, "AutoGameModeEnabled", on as u32); }
pub fn recording() -> bool { num(CAPTURE, "HistoricalCaptureEnabled", 0) == 1 }
pub fn set_recording(on: bool) { set_user_num(CAPTURE, "HistoricalCaptureEnabled", on as u32); }
// Stored as "VRROptimizeEnable=1;SwapEffectUpgradeEnable=1;"
fn gpu_flags() -> Vec<String> { reg_str(Hive::User, GPU, "DirectXUserGlobalSettings").unwrap_or_default().split(';').filter(|s| !s.is_empty()).map(String::from).collect() }
pub fn windowed_boost() -> bool { gpu_flags().iter().any(|f| f == "SwapEffectUpgradeEnable=1") }
pub fn set_windowed_boost(on: bool) {
    let mut f: Vec<_> = gpu_flags().into_iter().filter(|f| !f.starts_with("SwapEffectUpgradeEnable=")).collect();
    f.push(format!("SwapEffectUpgradeEnable={}", on as u8));
    set_user_str(GPU, "DirectXUserGlobalSettings", &(f.join(";") + ";"));
}
pub fn mouse() -> [i32; 3] { let mut v = [0; 3]; unsafe { SystemParametersInfoW(SPI_GETMOUSE, 0, v.as_mut_ptr() as *mut c_void, 0); } v }
pub fn set_mouse(mut v: [i32; 3]) { unsafe { SystemParametersInfoW(SPI_SETMOUSE, 0, v.as_mut_ptr() as *mut c_void, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE); } }

pub fn power_plan() -> Option<String> {
    unsafe {
        let mut g: *mut windows_sys::core::GUID = null_mut();
        if PowerGetActiveScheme(null_mut(), &mut g) != 0 || g.is_null() { return None; }
        let v = *g;
        LocalFree(g as *mut c_void);
        let d = v.data4;
        Some(format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{}", v.data1, v.data2, v.data3, d[0], d[1], d[2..].iter().map(|b| format!("{b:02x}")).collect::<String>()))
    }
}
pub fn set_power_plan(p: &str) -> bool {
    let h: String = p.chars().filter(|c| *c != '-').collect();
    let Ok(n) = u128::from_str_radix(&h, 16) else { return true };
    if h.len() != 32 { return true; }
    unsafe { PowerSetActiveScheme(null_mut(), &windows_sys::core::GUID::from_u128(n)) == 0 && power_plan().as_deref() == Some(&p.to_lowercase()) }
}

// ---------- opening at sign-in: the same place Task Manager's Startup tab reads ----------

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
fn command() -> String { format!("\"{}\" --startup", std::env::current_exe().unwrap_or_default().display()) }
pub fn startup() -> bool { reg_str(Hive::User, RUN, "Sidewall").is_some() && raw(Hive::User, APPROVED, "Sidewall").is_none_or(|(_, b)| b.first().is_none_or(|x| x & 1 == 0)) } // odd = switched off in Task Manager
pub fn set_startup(on: bool) { if on { set_user_str(RUN, "Sidewall", &command()); del_user(APPROVED, "Sidewall"); } else { del_user(RUN, "Sidewall"); } }
/// If the folder was moved, point the existing entry at where the app is now.
pub fn refresh_startup() { if reg_str(Hive::User, RUN, "Sidewall").is_some_and(|c| c != command()) { set_user_str(RUN, "Sidewall", &command()); } }
/// Two letters, for prices in the right money.
pub fn country() -> String {
    let mut b = [0u16; 16];
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultGeoName(b.as_mut_ptr(), b.len() as i32) };
    let s = if n > 1 { String::from_utf16_lossy(&b[..n as usize - 1]) } else { String::new() };
    if s.len() == 2 && s.chars().all(|c| c.is_ascii_uppercase()) { s } else { "US".into() }
}
pub fn alert(text: &str) { unsafe { MessageBoxW(null_mut(), w(text).as_ptr(), w("Sidewall").as_ptr(), MB_OK | MB_ICONWARNING); } }
pub fn time_24h() -> bool { reg_str(Hive::User, r"Control Panel\International", "iTime").as_deref() == Some("1") }

// ---------- our window ----------

#[derive(Clone, Copy, Default)]
pub struct Window(isize);
impl Window {
    pub fn of(cc: &eframe::CreationContext<'_>) -> Window {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match cc.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => Window(h.hwnd.get()), _ => Window(0) }
    }
    fn h(&self) -> HWND { self.0 as HWND }
    pub fn rect(&self) -> [i32; 4] {
        unsafe {
            let mut p: WINDOWPLACEMENT = zeroed();
            p.length = size_of::<WINDOWPLACEMENT>() as u32;
            let mut r: RECT = zeroed();
            if (IsIconic(self.h()) != 0 || IsZoomed(self.h()) != 0) && GetWindowPlacement(self.h(), &mut p) != 0 { r = p.rcNormalPosition; } else { GetWindowRect(self.h(), &mut r); }
            [r.left, r.top, r.right - r.left, r.bottom - r.top]
        }
    }
    pub fn place(&self, r: [i32; 4]) { unsafe { SetWindowPos(self.h(), null_mut(), r[0], r[1], r[2], r[3], SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED); } }
    pub fn minimize(&self) { unsafe { ShowWindow(self.h(), SW_MINIMIZE); } }
    /// Back on screen without taking the keyboard from whatever is being used.
    pub fn reappear(&self) { unsafe { ShowWindow(self.h(), SW_SHOWNOACTIVATE); } }
    pub fn bring_up(&self) { unsafe { if IsIconic(self.h()) != 0 { ShowWindow(self.h(), SW_RESTORE); } SetForegroundWindow(self.h()); } }
    pub fn minimized(&self) -> bool { unsafe { IsIconic(self.h()) != 0 } }
    pub fn maximized(&self) -> bool { unsafe { IsZoomed(self.h()) != 0 } }
    /// Colors the title bar to match what's on screen (Windows 11).
    pub fn tint(&self, c: [u8; 3]) {
        let (dark, bar) = (1i32, c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16);
        unsafe { DwmSetWindowAttribute(self.h(), 20, &dark as *const _ as *const c_void, 4); DwmSetWindowAttribute(self.h(), 35, &bar as *const _ as *const c_void, 4); }
    }
    pub fn close(&self) { unsafe { PostMessageW(self.h(), WM_CLOSE, 0, 0); } }
}

/// True if this is the only Sidewall. If not, the one already open is asked to come forward.
pub fn only_one(restarted: bool) -> bool {
    unsafe {
        let m = CreateMutexW(null(), 0, w("Sidewall.OnlyOne.v1").as_ptr());
        let r = WaitForSingleObject(m, if restarted { 10000 } else { 0 });
        if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED { return true; } // the handle is kept on purpose, for as long as we run
        AllowSetForegroundWindow(ASFW_ANY);
        let e = OpenEventW(EVENT_MODIFY_STATE, 0, w("Sidewall.Show.v3").as_ptr());
        if !e.is_null() { SetEvent(e); CloseHandle(e); }
        false
    }
}
/// On keyboards where Ctrl+Alt+G types a character (AltGr+G is ] in Hungary and Czechia), Shift joins in so that key still works.
fn needs_shift() -> bool {
    static N: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *N.get_or_init(|| unsafe {
        let mut all = [null_mut(); 32];
        let n = GetKeyboardLayoutList(all.len() as i32, all.as_mut_ptr());
        let mut held = [0u8; 256];
        for k in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] { held[k as usize] = 0x80; }
        all[..n.clamp(0, 32) as usize].iter().any(|l| { let mut out = [0u16; 8]; ToUnicodeEx(b'G' as u32, MapVirtualKeyExW(b'G' as u32, MAPVK_VK_TO_VSC, *l), held.as_ptr(), out.as_mut_ptr(), 8, 4, *l) != 0 && out[0] >= 32 })
    })
}
pub fn summon_keys() -> &'static str { if needs_shift() { "Ctrl + Alt + Shift + G" } else { "Ctrl + Alt + G" } }
/// Calls back when Ctrl+Alt+G is pressed anywhere, or Sidewall is started a second time.
pub fn on_summon(f: impl Fn() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let e = CreateEventW(null(), 0, 0, w("Sidewall.Show.v3").as_ptr());
        RegisterHotKey(null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT | if needs_shift() { MOD_SHIFT } else { 0 }, b'G' as u32);
        loop {
            // Asleep until one of the two happens.
            let r = MsgWaitForMultipleObjects(1, &e, 0, INFINITE, QS_ALLINPUT);
            if r == WAIT_OBJECT_0 { f(); continue; }
            if r == WAIT_FAILED { return; }
            let mut m: MSG = zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { if m.message == WM_HOTKEY { f(); } }
        }
    });
}
pub fn system_font(name: &str) -> Option<Vec<u8>> {
    let mut b = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(b.as_mut_ptr(), 260) } as usize;
    std::fs::read(Path::new(&from_w(&b[..n])).join("Fonts").join(name)).ok()
}
