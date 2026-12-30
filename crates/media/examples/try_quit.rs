//! Starts and stops the part many times, in the middle of whatever it's doing, and says how long stopping took.
mod shared;
use base::{Settings, Tell, media::*};
use media::Media;
use shared::*;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn main() {
    lab(true);
    let n: u64 = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(20);
    let _p = Pretend::start("pretend.quit", &["--silent"]);
    let mut all = vec![];
    for i in 0..n {
        let tell: Tell = Arc::new(|_| {});
        let m = Media::start(Arc::new(Settings::default()), tell);
        std::thread::sleep(Duration::from_millis(i * 37 % 700));
        match i % 5 {
            1 => m.send(MediaCmd::Clip(Some(Clip::All))),
            2 => m.send(MediaCmd::Pause("test")),
            3 => m.send(MediaCmd::Clip(Some(Clip::Game))),
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(i * 91 % 1500));
        let t = Instant::now();
        m.stop();
        all.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("{:?}", all.iter().map(|v| v.round() as i32).collect::<Vec<_>>());
    all.sort_by(|a, b| a.total_cmp(b));
    println!("stopping took {:.0} ms (median), {:.0} ms at worst, memory {:.1} MB", all[all.len() / 2], all[all.len() - 1], cost().1);
}
