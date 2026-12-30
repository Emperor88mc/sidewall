//! Measures the real window while the mouse sweeps across the wall. `sweep [frames.txt]`
use sidewall::{art, data_dir, engine::*, pads, sound::Sound, store::Store, sys, ui::{App, Parts}};
use std::{sync::{mpsc::channel, Arc}, thread, time::Instant};
struct Probe { app: App, n: usize, last: Instant, all: Vec<f32>, cpu: Vec<f32>, t0: Instant, x: f32, picks: Vec<Option<String>> }
impl eframe::App for Probe {
    fn raw_input_hook(&mut self, _: &eframe::egui::Context, i: &mut eframe::egui::RawInput) {
        let t = self.t0.elapsed().as_secs_f32();
        if t > 6.0 && self.x < 1880.0 { self.x = 980.0 + ((t - 6.0) / 0.012).floor() * 9.0; i.events.push(eframe::egui::Event::PointerMoved(eframe::egui::pos2(self.x, 300.0 + self.x % 3.0))); }
    }
    fn update(&mut self, c: &eframe::egui::Context, _: &mut eframe::Frame) {
        let a = Instant::now();
        self.app.frame(c);
        let t = self.t0.elapsed().as_secs_f32();
        if t > 6.0 && self.x < 1880.0 { self.all.push(self.last.elapsed().as_secs_f32() * 1e3); self.cpu.push(a.elapsed().as_secs_f32() * 1e3); if self.picks.last() != Some(&self.app.sel) { self.picks.push(self.app.sel.clone()); } }
        self.last = a; self.n += 1;
        if t < 10.0 { c.request_repaint(); } else {
            let stat = |v: &[f32]| { let mut s = v.to_vec(); s.sort_by(f32::total_cmp); format!("avg {:.1} p95 {:.1} worst {:.1}", v.iter().sum::<f32>() / v.len() as f32, s[s.len() * 95 / 100], s[s.len() - 1]) };
            println!("frames {}  between frames ms: {}\n  our part ms: {}\n  games passed {}, sounds {}, memory {} MB", self.all.len(), stat(&self.all), stat(&self.cpu), self.picks.len(), self.app.knocks, memory_mb());
            std::process::exit(0);
        }
    }
}
/// Working set in megabytes. Linux reads `/proc`; Windows asks the process itself.
fn memory_mb() -> usize {
    #[cfg(windows)]
    {
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::System::{ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS}, Threading::GetCurrentProcess};
        unsafe {
            let mut c: PROCESS_MEMORY_COUNTERS = zeroed();
            c.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) == 0 { return 0; }
            c.WorkingSetSize / (1024 * 1024)
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string("/proc/self/statm").unwrap().split(' ').nth(1).unwrap().parse::<usize>().unwrap() * 4 / 1024
    }
}
fn main() {
    let mut store = Store::open(data_dir().join("sidewall.json"));
    store.state.full = true;
    let o = eframe::NativeOptions { viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1920.0, 1080.0]).with_decorations(false), vsync: false, dithering: false, ..Default::default() };
    eframe::run_native("sweep", o, Box::new(move |cc| {
        let ctx = cc.egui_ctx.clone();
        let wake = { let c = ctx.clone(); move || c.request_repaint() };
        let (tx, news) = channel();
        let (e, cmd, rx, shared) = Engine::new(store, tx, Arc::new(wake.clone()), sys::Window::of(cc));
        let h = thread::spawn(move || e.run(rx));
        let ((lt, loaded), (_pt, pads)) = (channel(), channel::<pads::PadEvent>());
        let app = App::new(&ctx, Parts { shared, cmd, news, loaded, loader: art::Loader::new(lt, wake), sound: Sound::silent(), window: sys::Window::of(cc), pads, pad_on: Default::default(), pad_thread: None, engine: Some(h) });
        Ok(Box::new(Probe { app, n: 0, last: Instant::now(), all: vec![], cpu: vec![], t0: Instant::now(), x: 0.0, picks: vec![] }))
    })).unwrap();
}
