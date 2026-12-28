//! Controllers. Only listens while Sidewall is the window in use, so it costs a running game nothing.
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use std::{collections::HashSet, sync::{atomic::{AtomicBool, Ordering}, mpsc::Sender, Arc}, thread, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Pad { Up, Down, Left, Right, Ok, Back, Tune, Options, Settings, PageLeft, PageRight, Pick }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PadEvent { Down(Pad), Up(Pad), Kind { sony: bool } }

fn button(b: Button) -> Option<Pad> {
    Some(match b {
        Button::South => Pad::Ok, Button::East => Pad::Back, Button::West => Pad::Tune, Button::North => Pad::Options, Button::Start => Pad::Settings, Button::Select => Pad::Pick,
        Button::LeftTrigger => Pad::PageLeft, Button::RightTrigger => Pad::PageRight,
        Button::DPadUp => Pad::Up, Button::DPadDown => Pad::Down, Button::DPadLeft => Pad::Left, Button::DPadRight => Pad::Right, _ => return None,
    })
}

/// `focused` is flipped by the window, which also unparks this thread.
pub fn listen(focused: Arc<AtomicBool>, tx: Sender<PadEvent>, wake: impl Fn() + Send + 'static) -> thread::Thread {
    thread::spawn(move || loop {
        while !focused.load(Ordering::Relaxed) { thread::park(); }
        let Ok(mut g) = Gilrs::new() else { return };
        let since = Instant::now();
        let mut stick: Option<(GamepadId, Pad)> = None;
        let mut down: HashSet<(GamepadId, Pad)> = HashSet::new();
        let mut ignored: HashSet<Pad> = HashSet::new();
        while focused.load(Ordering::Relaxed) {
            let Some(ev) = g.next_event_blocking(Some(Duration::from_millis(400))) else { continue };
            let mut out = vec![];
            match ev.event {
                EventType::ButtonPressed(b, _) => if let Some(p) = button(b) {
                    // Already held when we came back (say, the button that quit a game): it has to be let go first.
                    if since.elapsed() < Duration::from_millis(250) { ignored.insert(p); } else {
                        out.push(PadEvent::Kind { sony: g.gamepad(ev.id).vendor_id() == Some(0x054c) });
                        out.push(PadEvent::Down(p));
                        down.insert((ev.id, p));
                    }
                },
                EventType::ButtonReleased(b, _) => if let Some(p) = button(b) { down.remove(&(ev.id, p)); if !ignored.remove(&p) { out.push(PadEvent::Up(p)); } },
                EventType::AxisChanged(Axis::LeftStickX | Axis::LeftStickY, ..) => {
                    // Two controllers: whichever is steering keeps it until it lets go.
                    if stick.is_some_and(|s| s.0 != ev.id) { continue; }
                    let pad = g.gamepad(ev.id);
                    let (x, y) = (pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY));
                    // Easier to hold than to start, so a stick resting near the edge doesn't chatter.
                    let edge = if stick.is_some() { 0.4 } else { 0.55 };
                    let now = if x.abs() > edge && x.abs() >= y.abs() { Some(if x < 0.0 { Pad::Left } else { Pad::Right }) } else if y.abs() > edge { Some(if y > 0.0 { Pad::Up } else { Pad::Down }) } else { None };
                    if now != stick.map(|s| s.1) { out.extend(stick.map(|s| PadEvent::Up(s.1))); out.extend(now.map(PadEvent::Down)); stick = now.map(|n| (ev.id, n)); }
                }
                // Unplugged or out of battery part way through a press: nothing else will ever say it was let go.
                EventType::Disconnected => {
                    down.retain(|d| { if d.0 == ev.id { out.push(PadEvent::Up(d.1)); } d.0 != ev.id });
                    if let Some(s) = stick.take_if(|s| s.0 == ev.id) { out.push(PadEvent::Up(s.1)); }
                }
                _ => {}
            }
            if !out.is_empty() { for e in out { if tx.send(e).is_err() { return; } } wake(); }
        }
    }).thread().clone()
}
