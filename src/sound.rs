//! Small wooden knocks, made on the spot. The sound device is only held while something is playing.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{sync::{mpsc::{channel, Sender}, Arc, Mutex}, time::Duration};

#[derive(Clone, Copy)]
pub struct Knock { pub hz: f32, pub after: f32, pub volume: f32, pub len: f32 }

struct Voice { k: Knock, t: f32, phase: f32 }

/// Adds one sample of every playing voice together and drops the finished ones.
fn mix(v: &mut Vec<Voice>, dt: f32) -> f32 {
    let mut s = 0.0;
    for x in v.iter_mut() {
        x.t += dt;
        let t = x.t - x.k.after;
        if t < 0.0 { continue; }
        let p = (t / x.k.len).min(1.0);
        x.phase = (x.phase + x.k.hz * 0.6f32.powf(p) * dt).fract(); // the pitch drops a little, like something solid
        let tri = 4.0 * (x.phase - 0.5).abs() - 1.0;
        s += tri * x.k.volume * (t / 0.0015).min(1.0) * (1.0 - p).powi(3);
    }
    v.retain(|x| x.t < x.k.after + x.k.len);
    s.clamp(-0.8, 0.8)
}

pub struct Sound(Option<Sender<Vec<Knock>>>);

impl Sound {
    pub fn silent() -> Sound { Sound(None) }
    pub fn new() -> Sound {
        let (tx, rx) = channel::<Vec<Knock>>();
        std::thread::spawn(move || {
            let voices: Arc<Mutex<Vec<Voice>>> = Default::default();
            while let Ok(first) = rx.recv() {
                let add = |k: Vec<Knock>| { let mut v = voices.lock().unwrap(); if v.len() < 24 { v.extend(k.into_iter().map(|k| Voice { k, t: 0.0, phase: 0.25 })); } };
                add(first);
                let Some(stream) = open(voices.clone()) else { voices.lock().unwrap().clear(); continue }; // no sound device is fine
                let _ = stream.play();
                // Stay open while knocks keep coming, so sliding through games has no gaps.
                while let Ok(k) = rx.recv_timeout(Duration::from_millis(1500)) { add(k); }
            }
        });
        Sound(Some(tx))
    }
    pub fn play(&self, k: &[Knock]) { if let Some(t) = &self.0 { let _ = t.send(k.to_vec()); } }
}

fn open(voices: Arc<Mutex<Vec<Voice>>>) -> Option<cpal::Stream> {
    let d = cpal::default_host().default_output_device()?;
    let c = d.default_output_config().ok()?;
    let (ch, dt) = (c.channels() as usize, 1.0 / c.sample_rate().0 as f32);
    if c.sample_format() != cpal::SampleFormat::F32 { return None; } // Windows always mixes in this format
    d.build_output_stream(&c.into(), move |out: &mut [f32], _| {
        let mut v = voices.lock().unwrap();
        for f in out.chunks_mut(ch) { f.fill(mix(&mut v, dt)); }
    }, |_| {}, None).ok()
}

/// The slide sound. Pitch follows the place on the wall, so sweeping across runs up and down like a xylophone.
pub fn slide(place: f32) -> [Knock; 1] { [Knock { hz: 150.0 * 2f32.powf(place.clamp(0.0, 1.0) * 0.9), after: 0.0, volume: 0.13, len: 0.07 }] }
pub fn step() -> [Knock; 1] { [Knock { hz: 190.0, after: 0.0, volume: 0.12, len: 0.06 }] }
pub fn play() -> [Knock; 2] { [Knock { hz: 220.0, after: 0.0, volume: 0.22, len: 0.18 }, Knock { hz: 330.0, after: 0.11, volume: 0.22, len: 0.36 }] }
/// Where a spin comes to rest.
pub fn land() -> [Knock; 3] { [Knock { hz: 220.0, after: 0.0, volume: 0.2, len: 0.16 }, Knock { hz: 277.0, after: 0.1, volume: 0.2, len: 0.18 }, Knock { hz: 330.0, after: 0.2, volume: 0.22, len: 0.4 }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knocks_are_short_and_never_clip() {
        let mut v: Vec<Voice> = (0..20).map(|i| Voice { k: slide(i as f32 / 20.0)[0], t: 0.0, phase: 0.25 }).collect();
        let s: Vec<f32> = (0..48000).map(|_| mix(&mut v, 1.0 / 48000.0)).collect();
        assert!(s.iter().all(|x| x.abs() <= 0.8) && s[..2000].iter().any(|x| x.abs() > 0.2));
        assert!(v.is_empty() && s[6000..].iter().all(|x| *x == 0.0));
    }
}
