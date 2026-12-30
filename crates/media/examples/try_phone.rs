//! The phone's music, as far as it can be tried without a phone: the list, and what happens with one that isn't there.
//! It touches no device. `try_phone SECONDS` also waits for phones that come or go.
mod shared;
use base::{Event, Settings, Tell, lab::Lab, media::*};
use media::Media;
use shared::*;
use std::{
    sync::{Arc, Mutex, mpsc::channel},
    time::{Duration, Instant},
};

fn main() {
    let dir = std::env::temp_dir().join("media-lab");
    let _ = std::fs::create_dir_all(&dir);
    base::lab::set(Lab { dir: Some(dir), real: vec!["bluetooth".into()], ..Default::default() });
    base::win::com();
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let tell: Tell = Arc::new(move |e| {
        if let Event::Media(m) = e {
            let _ = tx.lock().unwrap().send(m);
        }
    });
    let (c0, m0) = cost();
    let m = Media::start(Arc::new(Settings::default()), tell);
    std::thread::sleep(Duration::from_millis(1500));
    let (c1, m1) = cost();
    println!("{} phones, {:.0} ms of processor time and {:.1} MB for the whole part to start", m.view().phones.len(), c1 - c0, m1 - m0);
    let t = Instant::now();
    m.send(MediaCmd::Phone(Some("no such phone".into())));
    std::thread::sleep(Duration::from_millis(100));
    println!("shown as on while it tries: {}", m.view().phone.is_some());
    while let Ok(e) = rx.recv_timeout(Duration::from_secs(40)) {
        if let MediaEvent::PhoneFailed(why) = e {
            println!("after {:.1} s: {why}", t.elapsed().as_secs_f32());
            break;
        }
    }
    println!("and off again: {}", m.view().phone.is_none());
    std::thread::sleep(Duration::from_secs(std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(0)));
    println!("{} phones", m.view().phones.len());
    m.stop();
}
