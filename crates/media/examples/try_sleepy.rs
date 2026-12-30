//! A bud goes back in, and the player says yes and does nothing: how long until it really plays? With test players that sleep through the
//! first orders, like a browser with its page in the background. Only those are touched, and they play to an output that nobody hears.
mod shared;
use base::{Event, Settings, Tell, media::*};
use media::Media;
use shared::*;
use std::{
    sync::{Arc, Mutex, mpsc::channel},
    time::{Duration, Instant},
};

fn main() {
    lab(true);
    let mut wrong = 0;
    for (n, most) in [(0, 400), (1, 1000), (2, 2000), (3, 4200)] {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let tell: Tell = Arc::new(move |e| {
            if let Event::Media(m) = e {
                let _ = tx.lock().unwrap().send(m);
            }
        });
        let _p = Pretend::start("pretend.sleepy", &["--title", "A song", "--sleepy", &n.to_string()]);
        let m = Media::start(Arc::new(Settings::default()), tell);
        let plays = || m.view().players.iter().find(|p| p.app.contains("pretend")).map(|p| p.playing);
        let until = |want: bool, ms: u64| {
            let t = Instant::now();
            while plays() != Some(want) && t.elapsed() < Duration::from_millis(ms) {
                std::thread::sleep(Duration::from_millis(5));
            }
            (plays() == Some(want)).then(|| t.elapsed().as_millis() as u64)
        };
        assert!(until(true, 5000).is_some(), "the player isn't there");
        std::thread::sleep(Duration::from_millis(500));
        m.send(MediaCmd::Pause(BUD_OUT));
        let paused = until(false, 2000);
        std::thread::sleep(Duration::from_millis(2500));
        while rx.try_recv().is_ok() {}
        let t = Instant::now();
        m.send(MediaCmd::Resume);
        // The view believes what the player has accepted, so only Windows' own word counts.
        let real = || shared::state_of("pretend.sleepy");
        while real() != Some(true) && t.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let ms = (real() == Some(true)).then(|| t.elapsed().as_millis() as u64);
        let ok = ms.is_some_and(|ms| ms <= most);
        wrong += !ok as i32;
        println!("sleeps through {n}: paused after {paused:?} ms, plays again after {ms:?} ms, at most {most}: {}", if ok { "right" } else { "WRONG" });
        m.stop();
    }
    std::process::exit(wrong);
}
