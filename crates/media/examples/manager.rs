//! Does Windows give us its media controls right now, and how fast? Changes nothing and shows no names of players.
//! `manager [ROUNDS] [freeze]`: `freeze` stops a test player of its own meanwhile, which holds up every program on this PC.
mod shared;
use shared::*;
use std::time::{Duration, Instant};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;

fn main() {
    lab(false);
    let a: Vec<String> = std::env::args().collect();
    let n = a.get(1).and_then(|n| n.parse().ok()).unwrap_or(3);
    let p = (a.get(2).map(|s| s.as_str()) == Some("freeze")).then(|| {
        let p = Pretend::start("pretend.manager", &["--silent", "--paused"]);
        std::thread::sleep(Duration::from_millis(500));
        p.freeze(true);
        p
    });
    for _ in 0..n {
        let t = Instant::now();
        let r = Manager::RequestAsync().and_then(|r| r.join()).and_then(|m| m.GetSessions()).and_then(|s| s.Size());
        println!("{} after {:.0} ms", match r { Ok(n) => format!("there, {n} players"), Err(e) => format!("not there: {:08X}", e.code().0) }, t.elapsed().as_secs_f64() * 1e3);
        std::thread::sleep(Duration::from_millis(300));
    }
    if let Some(p) = p {
        p.freeze(false);
        std::thread::sleep(Duration::from_millis(300));
        let t = Instant::now();
        let r = Manager::RequestAsync().and_then(|r| r.join());
        println!("after it woke up: {:?} after {:.0} ms", r.map(|_| "there").map_err(|e| e.code()), t.elapsed().as_secs_f64() * 1e3);
    }
}
