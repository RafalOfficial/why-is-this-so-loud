//! Prints what the part `sound` sees, and every change, and changes nothing: it is always in the test mode.
//!   cargo run -p sound --example look -- [seconds] [quiet | commands]
//! With `commands` it gets every order there is, and prints what it would do.
use base::{Event, lab, log::mask, sound::*};
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

fn show(v: &SoundView) {
    for (what, all) in [("output", &v.outputs), ("microphone", &v.mics)] {
        for e in all {
            let of = e.address.map(|a| format!(", belongs to {}", mask(a))).unwrap_or_default();
            println!("  {what}: {} = {}{}{}{of}", e.device, e.name, if e.default { " [programs]" } else { "" }, if e.default_calls { " [calls]" } else { "" });
        }
    }
    for h in &v.headsets {
        println!("  headset: {} {} maker {:04x} model {:04x}, connected {}, ready {}, battery {:?}, call mode {:?}", h.name, mask(h.address), h.vendor, h.product, h.connected, h.ready, h.battery, h.call_mode);
    }
    let call = v.in_call_quality.as_ref().map(|c| c.2.as_str());
    println!("  Bluetooth {:?}, microphone muted {}, call quality because of {call:?}, busy {:?}, sound system gone {}, {} drop-outs", v.bluetooth_on, v.mic_muted, v.busy.is_some(), v.dead, v.drops.len());
}

/// Every order once. Nothing may be changed, and nothing may stay busy.
fn commands(s: sound::Sound, rx: &mpsc::Receiver<Event>) {
    use base::loud::ProgramKey;
    std::thread::sleep(Duration::from_millis(1500));
    rx.try_iter().count();
    let v = s.view();
    let (pods, other) = (v.headsets.first().map_or(1, |h| h.address), v.outputs.iter().find(|o| !o.default).map(|o| o.id.clone()).unwrap_or_default());
    let mic = v.mics.first().map(|m| m.id.clone()).unwrap_or_default();
    let mut set = base::Settings::default();
    set.sound.call_mode = base::settings::CallMode::Off;
    let all = [
        ("connect", SoundCmd::Connect(pods)),
        ("connect a stranger", SoundCmd::Connect(0x1234)),
        ("disconnect", SoundCmd::Disconnect(pods)),
        ("fix", SoundCmd::Fix),
        ("output", SoundCmd::Output(other.clone())),
        ("next output", SoundCmd::NextOutput),
        ("microphone", SoundCmd::Mic(mic)),
        ("mute", SoundCmd::MuteMic(true)),
        ("unmute", SoundCmd::MuteMic(false)),
        ("own output", SoundCmd::ProgramOutput(ProgramKey("game.exe".into()), Some(other))),
        ("call mode", SoundCmd::CallMode(pods, false)),
        ("Bluetooth", SoundCmd::Bluetooth(false)),
        ("woke up", SoundCmd::WakeUp),
        ("setting: call mode off", SoundCmd::Settings(Arc::new(set))),
    ];
    for (what, c) in all {
        s.send(c);
        std::thread::sleep(Duration::from_millis(700));
        let said: Vec<String> = rx
            .try_iter()
            .filter_map(|e| match e {
                Event::Sound(SoundEvent::Changed) => None,
                Event::Sound(SoundEvent::WouldDo(t)) => Some(t),
                Event::Sound(SoundEvent::ConnectFailed(_, t)) => Some(format!("failed: {t}")),
                e => Some(format!("{e:?}")),
            })
            .collect();
        println!("{what:>22}: {}{}", said.join(" "), s.view().busy.as_ref().map(|b| format!("   STILL BUSY {b:?}")).unwrap_or_default());
    }
    let same = |a: &[Endpoint], b: &[Endpoint]| a.iter().map(|e| (&e.id, e.default, e.default_calls)).eq(b.iter().map(|e| (&e.id, e.default, e.default_calls)));
    println!("outputs and microphones as before: {}", same(&v.outputs, &s.view().outputs) && same(&v.mics, &s.view().mics));
    s.stop();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seconds = args.first().and_then(|s| s.parse().ok()).unwrap_or(3);
    let dir = std::env::temp_dir().join("why-look");
    let _ = std::fs::create_dir_all(&dir);
    lab::set(lab::Lab { dir: Some(dir), ..Default::default() });
    assert!(!lab::lab().real_sound());

    let (tx, rx) = mpsc::channel();
    let t = Instant::now();
    let s = sound::Sound::start(Arc::new(base::Settings::default()), Arc::new(move |e| _ = tx.send(e)));
    println!("started after {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let first = rx.recv_timeout(Duration::from_secs(5));
    println!("first news {:?} after {:.1} ms", first.is_ok(), t.elapsed().as_secs_f64() * 1e3);
    show(&s.view());
    if args.get(1).is_some_and(|a| a == "commands") {
        return commands(s, &rx);
    }
    let mut last = s.view();
    while t.elapsed() < Duration::from_secs(seconds) {
        let Ok(Event::Sound(e)) = rx.recv_timeout(Duration::from_millis(500)) else { continue };
        let now = s.view();
        if e != SoundEvent::Changed {
            println!("{:7.2} s  {e:?}", t.elapsed().as_secs_f64());
        }
        if now != last && args.get(1).is_none() {
            println!("{:7.2} s  now:", t.elapsed().as_secs_f64());
            show(&now);
        }
        last = now;
    }
    let t = Instant::now();
    s.stop();
    println!("stopped after {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
}
