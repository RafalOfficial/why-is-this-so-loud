//! Pauses and continues test players for real and measures how long it takes until they are silent.
//! Only players of the test are touched, and they play to an output that nobody hears.
//! `try_pause ROUNDS [warm]`: `warm` leaves out the frozen player, for the time when a copy of the app is running.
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
    let rounds: usize = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(10);
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let tell: Tell = Arc::new(move |e| {
        if let Event::Media(m) = e {
            let _ = tx.lock().unwrap().send((clock(), m));
        }
    });
    let mut a = Pretend::start("pretend.a", &["--title", "Song one"]);
    let mut b = Pretend::start("pretend.b", &["--title", "Song two", "--artist", "Somebody else"]);
    let mut c = Pretend::start("pretend.c", &["--title", "Song three", "--paused"]);
    let m = Media::start(Arc::new(Settings::default()), tell);
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    let event = |want: fn(&MediaEvent) -> bool, ms: u64| {
        let end = std::time::Instant::now() + Duration::from_millis(ms);
        while let Ok((t, e)) = rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
            if want(&e) {
                return Some((t, e));
            }
        }
        None
    };
    for _ in 0..100 {
        if m.view().players.len() == 3 && m.view().players.iter().all(|p| !p.title.is_empty()) {
            break;
        }
        nap(50);
    }
    nap(200);
    for p in &m.view().players {
        println!("{} {:?} playing {} can skip {}", p.app, p.title, p.playing, p.can_skip);
    }
    println!("titles told: {:?}", rx.try_iter().filter(|(_, e)| matches!(e, MediaEvent::Title { .. })).map(|(_, e)| e).collect::<Vec<_>>());
    for p in [&mut a, &mut b, &mut c] {
        p.news();
    }

    let (mut button, mut silent, mut heard, mut on, mut back) = (vec![], vec![], vec![], vec![], vec![]);
    let us = |a: u64, b: u64| (b as f64 - a as f64) / 1e4;
    for _ in 0..rounds {
        let ear = Ear::on(a.child.id());
        nap(150);
        let t = clock();
        m.send(MediaCmd::Pause("test"));
        let (tb, _) = a.wait("button 1", 2000).expect("a gets no button");
        let (ts, _) = a.wait("silent", 2000).expect("a isn't silent");
        assert!(b.wait("button 1", 2000).is_some());
        let (te, e) = event(|e| matches!(e, MediaEvent::PausedByUs(_)), 2000).expect("no report");
        assert_eq!(e, MediaEvent::PausedByUs(2));
        nap(100);
        let (t0, x) = ear.off();
        let last = x.iter().rposition(|v| v[0].abs() > 1e-4).unwrap_or(0) as u64;
        button.push(us(t, tb));
        silent.push(us(t, ts));
        heard.push(us(t, t0 + last * 10_000_000 / 48_000));
        on.push(us(t, te));
        let t = clock();
        m.send(MediaCmd::Resume);
        back.push(us(t, a.wait("button 0", 2000).expect("a doesn't go on").0));
        assert!(b.wait("button 0", 2000).is_some());
        assert_eq!(event(|e| matches!(e, MediaEvent::ResumedByUs(_)), 2000).map(|e| e.1), Some(MediaEvent::ResumedByUs(2)));
        nap(200);
        assert_eq!(c.news(), Vec::<String>::new(), "c was touched");
    }
    let show = |n: &str, v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        println!("{n}: median {:.1} ms, worst {:.1} ms (n {})", v[v.len() / 2], v[v.len() - 1], v.len());
    };
    show("command to the player's button", &mut button);
    show("command to our report", &mut on);
    show("command to silence, as the player says", &mut silent);
    show("command to silence, recorded", &mut heard);
    show("command to going on", &mut back);

    println!("-- the person presses play in between");
    m.send(MediaCmd::Pause("test"));
    nap(2500);
    a.tell("play");
    nap(200);
    b.news();
    m.send(MediaCmd::Resume);
    nap(300);
    println!("b after going on: {:?} (nothing is right)", b.news());
    b.tell("play");
    nap(300);

    if std::env::args().nth(2).is_none() {
        println!("-- a frozen player");
        a.freeze(true);
        b.news();
        while rx.try_recv().is_ok() {}
        let t = clock();
        m.send(MediaCmd::Pause("test"));
        let tb = b.wait("button 1", 3000).expect("b waits for a").0;
        println!("the other one gets its button after {:.1} ms", us(t, tb));
        let (te, e) = event(|e| matches!(e, MediaEvent::PausedByUs(_)), 3000).expect("no report");
        println!("{e:?} after {:.0} ms", us(t, te));
        nap(300);
        m.send(MediaCmd::Resume);
        println!("b goes on: {}", b.wait("button 0", 2000).is_some());
        nap(1000);
        a.freeze(false);
        nap(700);
        println!("a woke up and said: {:?}", a.news());
        println!("a plays: {}", m.view().players.iter().any(|p| p.app == "pretend.a" && p.playing));
    }

    println!("-- a slow player: out, and in again before it has done anything");
    let mut s = Pretend::start("pretend.slow", &["--slow", "500", "--silent"]);
    nap(500);
    s.news();
    m.send(MediaCmd::Pause("test"));
    nap(200);
    m.send(MediaCmd::Resume);
    nap(2500);
    println!("{:?}, in the end it plays: {}", s.news(), m.view().players.iter().any(|p| p.app == "pretend.slow" && p.playing));
    // And now the person: out and in quickly, then pause by hand within 5 s.
    m.send(MediaCmd::Pause("test"));
    nap(150);
    m.send(MediaCmd::Resume);
    nap(2500);
    s.news();
    s.tell("pause");
    nap(1500);
    println!("paused by hand soon after: {:?} (no button is right)", s.news());
    drop(s);
    nap(300);

    println!("-- another tab after a livestream");
    b.tell("play");
    nap(300);
    let mut l = Pretend::start("pretend.live", &["--length", "0", "--silent", "--title", "Some stream"]);
    nap(500);
    m.send(MediaCmd::Pause("test"));
    nap(2500);
    l.tell("title A radio changes its song|Station");
    nap(500);
    l.news();
    m.send(MediaCmd::Resume);
    nap(500);
    println!("a radio with a new title goes on: {:?}", l.news());
    m.send(MediaCmd::Pause("test"));
    nap(2500);
    l.tell("length 200");
    l.tell("title A video in another tab|Somebody");
    nap(500);
    l.news();
    m.send(MediaCmd::Resume);
    nap(700);
    println!("the page was closed and its controls belong to a video: {:?} (no button is right)", l.news());
    // That made our whole pause void, so the others stay paused, too, until somebody plays them.
    println!("and the others wait for the person: {}", !m.view().players.iter().any(|p| p.playing));
    drop(l);
    b.tell("play");
    nap(500);

    println!("-- a player that quits");
    m.send(MediaCmd::Pause("test"));
    nap(300);
    b.news();
    drop(a);
    nap(500);
    m.send(MediaCmd::Resume);
    println!("b goes on: {}", b.wait("button 0", 2000).is_some());
    println!("players left: {:?}", m.view().players.iter().map(|p| p.app.clone()).collect::<Vec<_>>());

    println!("-- two windows of one program, and one of them quits");
    nap(300);
    let mut d = Pretend::start("pretend.same", &["--title", "Song four", "--length", "100"]);
    nap(50);
    let mut e = Pretend::start("pretend.same", &["--title", "Song five", "--length", "200"]);
    nap(300);
    m.send(MediaCmd::Pause("test"));
    println!("both get their button: {} {}", d.wait("button 1", 1000).is_some(), e.wait("button 1", 1000).is_some());
    nap(2300);
    drop(d);
    nap(500);
    m.send(MediaCmd::Resume);
    println!("the other one goes on: {}", e.wait("button 0", 1000).is_some());
    nap(300);
    drop(e);
    nap(300);

    println!("-- titles");
    while rx.try_recv().is_ok() {}
    let mut told = |what: &str| {
        b.tell(what);
        nap(600);
        println!("{what}: {:?}", rx.try_iter().filter_map(|(_, e)| if let MediaEvent::Title { who, .. } = e { Some(who) } else { None }).collect::<Vec<_>>());
    };
    for t in ["title New song|Somebody else", "title New song|Somebody else", "title (2) New song|Somebody else", "artist Another one", "title No name|"] {
        told(t);
    }

    println!("-- the buttons of the panel");
    b.news();
    m.send(MediaCmd::Skip(1));
    println!("skip: {:?}", b.wait("button 6", 1000).is_some());
    nap(200);
    m.send(MediaCmd::PlayPause);
    println!("pause: {:?}", b.wait("button 1", 1000).is_some());
    nap(200);
    m.send(MediaCmd::PlayPause);
    println!("play: {:?}", b.wait("button 0", 1000).is_some());
    nap(200);
    println!("titles told: {:?}", rx.try_iter().filter(|(_, e)| matches!(e, MediaEvent::Title { .. })).map(|(_, e)| e).collect::<Vec<_>>());
    let t = std::time::Instant::now();
    m.stop();
    println!("stopped after {:?}", t.elapsed());
}
