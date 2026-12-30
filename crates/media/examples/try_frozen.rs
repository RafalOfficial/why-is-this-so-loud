//! Some players are frozen. How long does the healthy one wait? `try_frozen ROUNDS FROZEN [full]`: `full` also keeps every core busy.
mod shared;
use base::{Settings, Tell, media::*};
use media::{Media, out::clock};
use shared::*;
use std::{sync::Arc, time::Duration};

fn main() {
    lab(true);
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a.get(1).and_then(|n| n.parse().ok()).unwrap_or(10);
    let tell: Tell = Arc::new(|_| {});
    let m = Media::start(Arc::new(Settings::default()), tell);
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    let many: usize = a.get(2).and_then(|n| n.parse().ok()).unwrap_or(1);
    let frozen: Vec<Pretend> = (0..many).map(|i| Pretend::start(&format!("pretend.frozen{i}"), &["--silent", "--seconds", "300"])).collect();
    let mut b = Pretend::start("pretend.b", &["--silent", "--seconds", "300"]);
    while m.view().players.iter().filter(|p| p.playing).count() < many + 1 {
        nap(50);
    }
    nap(500);
    if a.get(3).is_some() {
        for _ in 0..std::thread::available_parallelism().map_or(6, |n| n.get()) {
            std::thread::spawn(|| {
                loop {
                    std::hint::spin_loop();
                }
            });
        }
    }
    frozen.iter().for_each(|f| f.freeze(true));
    let (mut all, mut shown) = (vec![], vec![]);
    let began = std::time::Instant::now();
    for _ in 0..n {
        b.news();
        let t = clock();
        m.send(MediaCmd::Pause("test"));
        let ms = b.wait("button 1", 12_000).map_or(99_999.0, |(t1, _)| (t1 as f64 - t as f64) / 1e4);
        nap(200);
        shown.push(m.view().players.iter().find(|p| p.app == "pretend.b").is_some_and(|p| !p.playing) && m.view().players.iter().filter(|p| p.playing).count() == many);
        m.send(MediaCmd::Resume);
        let t = clock();
        let back = b.wait("button 0", 12_000).map_or(99_999.0, |(t1, _)| (t1 as f64 - t as f64) / 1e4);
        all.push((ms.round(), back.round()));
        nap(400);
    }
    println!("{many} frozen: the healthy one pauses after and goes on after (ms): {all:?}");
    frozen.iter().for_each(|f| f.freeze(false));
    println!("frozen for {:.1} s. The panel says the healthy one is paused and the frozen ones play, as last seen: {shown:?}", began.elapsed().as_secs_f32());
    // And one that was frozen before we came: no list at first, but the pause isn't forgotten.
    m.stop();
    b.tell("play");
    nap(300);
    frozen.iter().for_each(|f| f.freeze(true));
    let tell: Tell = Arc::new(|_| {});
    let m = Media::start(Arc::new(Settings::default()), tell);
    nap(500);
    b.news();
    m.send(MediaCmd::Pause("test"));
    nap(1500);
    println!("no list yet, and the pause has come: {:?}, players known: {}", b.news(), m.view().players.len());
    frozen.iter().for_each(|f| f.freeze(false));
    let t = clock();
    println!("after the frozen one woke up, the pause arrives after {:?} ms", b.wait("button 1", 15_000).map(|(t1, _)| ((t1 as f64 - t as f64) / 1e4).round()));
    nap(500);
    m.send(MediaCmd::Resume);
    println!("and it goes on: {}", b.wait("button 0", 3_000).is_some());
    m.stop();
}
