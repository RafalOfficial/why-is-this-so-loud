//! Pauses and continues a test player that doesn't know Windows' media controls, only the keys (4.11).
mod shared;
use base::{Event, Settings, Tell, media::*};
use media::{Media, out::clock};
use shared::*;
use std::{
    sync::{Arc, Mutex, mpsc::channel},
    time::Duration,
};

fn main() {
    lab(true);
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let tell: Tell = Arc::new(move |e| {
        if let Event::Media(m) = e {
            let _ = tx.lock().unwrap().send(m);
        }
    });
    let mut s = Settings::default();
    s.pods.old_players = true;
    let m = Media::start(Arc::new(s), tell);
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    let reports = || rx.try_iter().filter(|e| matches!(e, MediaEvent::PausedByUs(_) | MediaEvent::ResumedByUs(_))).collect::<Vec<_>>();
    for kind in ["--old", "--switch"] {
        let mut p = Pretend::named("pretend_old.exe", "pretend.old", &[kind]);
        nap(500);
        p.news();
        let t = clock();
        m.send(MediaCmd::Pause("test"));
        let quiet = p.wait("silent", 3000).map(|(t1, _)| (t1 - t) as f64 / 1e4);
        nap(400);
        println!("{kind}: silent after {quiet:?} ms, {:?}, {:?}", p.news(), reports());
        m.send(MediaCmd::Resume);
        nap(500);
        println!("{kind}: on again {:?}, {:?}", p.news(), reports());
        // The person paused it by hand: a switch would start it.
        p.tell("pause");
        nap(300);
        p.news();
        m.send(MediaCmd::Pause("test"));
        nap(800);
        m.send(MediaCmd::Resume);
        nap(500);
        println!("{kind}: paused by hand, then we pause and go on: {:?}, {:?} (no keys is right)", p.news(), reports());
        // We pause, the person plays: nothing left to do.
        p.tell("play");
        nap(300);
        m.send(MediaCmd::Pause("test"));
        nap(1200);
        println!("{kind}: third round: {:?}, {:?}", p.news(), reports());
        p.tell("play");
        nap(300);
        p.news();
        m.send(MediaCmd::Resume);
        nap(500);
        println!("{kind}: started by hand meanwhile: {:?} (no keys is right)", p.news());
        // We pause, the person plays on with one bud, pauses by hand, and puts the other bud in: it has to stay silent.
        m.send(MediaCmd::Pause("test"));
        nap(1200);
        p.tell("play");
        nap(1500);
        p.tell("pause");
        nap(1000);
        p.news();
        m.send(MediaCmd::Resume);
        nap(800);
        println!("{kind}: played on and paused by hand while we held it: {:?} (no keys is right)", p.news());
        p.tell("play");
        nap(300);
    }
    // A modern player next to it: the blind switch stays in the drawer.
    let mut a = Pretend::start("pretend.modern", &["--paused"]);
    let mut p = Pretend::named("pretend_old.exe", "pretend.old", &["--switch"]);
    nap(700);
    (a.news(), p.news());
    m.send(MediaCmd::Pause("test"));
    nap(2500);
    println!("next to a modern player: {:?}, {:?} (only key 47 is right)", p.news(), a.news());
    m.stop();
}
