//! Plays our own sounds to an output that nobody hears, records what really comes out of this program, and measures it.
//! `try_sounds clips | stop | change | chime | awake SECONDS`
mod shared;
use base::{Event, Settings, Tell, media::*};
use media::{Media, clips::loudness::*, out::*};
use shared::*;
use std::{
    sync::{Arc, Mutex, mpsc::channel},
    time::{Duration, Instant},
};

fn main() {
    lab(false);
    let a: Vec<String> = std::env::args().skip(1).collect();
    let what = a.first().cloned().unwrap_or("clips".into());
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let tell: Tell = Arc::new(move |e| {
        if let Event::Media(m) = e {
            let _ = tx.lock().unwrap().send((clock(), m));
        }
    });
    let id = allowed(None).expect("the silent output");
    let m = Media::start(Arc::new(Settings::default()), tell);
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    let me = std::process::id();
    let wait_end = || while !matches!(rx.recv_timeout(Duration::from_secs(40)), Ok((_, MediaEvent::ClipEnded)) | Err(_)) {};
    // Recordings land next to the test's settings, for looking at them.
    let keep = |name: &str, x: &[[f32; 2]]| {
        let b: Vec<u8> = x.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let _ = std::fs::write(base::paths::data().join(format!("{name}.f32")), b);
    };
    // A corner that sticks out of its surroundings is a click.
    let click = |x: &[[f32; 2]]| {
        let d: Vec<f64> = x.windows(4).map(|w| (w[3][0] - 3.0 * w[2][0] + 3.0 * w[1][0] - w[0][0]).abs() as f64).collect();
        let (i, v) = d.iter().enumerate().fold((0, 0.0), |a, (i, v)| if *v > a.1 { (i, *v) } else { a });
        let near: f64 = d[i.saturating_sub(480)..(i + 480).min(d.len())].iter().sum::<f64>() / 960.0;
        format!("sharpest corner {:.0} times its surroundings, {:.0} dBFS", v / near.max(1e-9), 20.0 * v.max(1e-9).log10())
    };
    match what.as_str() {
        "clips" => {
            m.send(MediaCmd::OwnLoudness(a.get(1).and_then(|t| t.parse().ok()).unwrap_or(-24.0)));
            for c in [Clip::Speech, Clip::Music, Clip::Game, Clip::All] {
                let ear = Ear::on(me);
                let t = Instant::now();
                m.send(MediaCmd::Clip(Some(c)));
                wait_end();
                let secs = t.elapsed().as_secs_f32();
                nap(100);
                let (t0, x) = ear.off();
                let first = x.iter().position(|v| v[0].abs() > 1e-4).unwrap_or(0);
                let _ = t0;
                println!("{c:?}: over after {secs:.1} s, {:.2} LUFS, peak {:.1} dBFS, {}, memory {:.1} MB", loudness(&x[first..]), peak(&x), click(&x), cost().1);
            }
        }
        "stop" => {
            for after in [700, 1900, 3100] {
                let ear = Ear::output(id.clone());
                nap(500);
                m.send(MediaCmd::Clip(Some(Clip::Music)));
                while m.view().clip.is_none() {
                    nap(5);
                }
                nap(1200 + after);
                let t = clock();
                m.send(MediaCmd::Clip(None));
                wait_end();
                nap(100);
                let (t0, x) = ear.off();
                keep("stop", &x);
                let last = x.iter().rposition(|v| v[0].abs() > 1e-5).unwrap_or(0) as u64;
                println!("stopped: silent after {:.0} ms, {}", (t0 as f64 + last as f64 / 4.8e4 * 1e7 - t as f64) / 1e4, click(&x));
            }
        }
        "again" => {
            // Clicked three times quickly: the last one counts, and only its end is told.
            m.send(MediaCmd::Clip(Some(Clip::Music)));
            nap(2500);
            for c in [Clip::Game, Clip::Speech, Clip::Music] {
                m.send(MediaCmd::Clip(Some(c)));
                nap(250);
            }
            nap(1500);
            println!("shown: {:?}, ended so far: {}", m.view().clip, rx.try_iter().filter(|(_, e)| *e == MediaEvent::ClipEnded).count());
            wait_end();
            println!("then: {:?}, {:.1} MB", m.view().clip, cost().1);
            nap(61_000);
            println!("a minute later: {:.1} MB", cost().1);
        }
        "change" => {
            let ear = Ear::on(me);
            m.send(MediaCmd::OwnLoudness(-24.0));
            m.send(MediaCmd::Clip(Some(Clip::Music)));
            while m.view().clip.is_none() {
                nap(5);
            }
            nap(3000);
            m.send(MediaCmd::OwnLoudness(-34.0));
            wait_end();
            nap(100);
            let (_, x) = ear.off();
            println!("from -24 to -34 in the middle: {}", click(&x));
            println!("{:?}", moments(&x).iter().map(|v| v.round() as i32).collect::<Vec<_>>());
        }
        "chime" => {
            let ear = Ear::on(me);
            m.send(MediaCmd::Chime(Some(id)));
            nap(31_500);
            let (_, x) = ear.off();
            let tops: Vec<i32> = x.chunks(48_000 * 2).map(|c| (20.0 * c.iter().fold(1e-9f32, |a, v| a.max(v[0].abs())).log10()).round() as i32).collect();
            println!("loudest point of every two seconds, dBFS: {tops:?}, {}", click(&x));
            m.send(MediaCmd::Chime(Some("another output".into())));
            nap(200);
            println!("{:?}", rx.try_iter().map(|(_, e)| e).filter(|e| matches!(e, MediaEvent::WouldDo(_))).collect::<Vec<_>>());
        }
        "awake" => {
            let secs: u64 = a.get(1).and_then(|t| t.parse().ok()).unwrap_or(30);
            nap(3000);
            let (c0, m0) = cost();
            nap(secs * 1000);
            let (c1, _) = cost();
            println!("doing nothing: {:.1} ms of processor time in {secs} s = {:.4} % of one core, {m0:.1} MB", c1 - c0, (c1 - c0) / secs as f64 / 10.0);
            let ear = a.get(2).map(|_| Ear::on(me));
            m.send(MediaCmd::KeepAwake(Some(id)));
            nap(2000);
            let (c0, _) = cost();
            nap(secs * 1000);
            let (c1, m1) = cost();
            println!("keeping awake ({}): {:.1} ms in {secs} s = {:.4} % of one core, {m1:.1} MB", m.view().awake, c1 - c0, (c1 - c0) / secs as f64 / 10.0);
            if let Some(e) = ear {
                let (_, x) = e.off();
                keep("awake", &x);
                let zero = x.iter().skip(48_000).filter(|v| **v == [0.0; 2]).count();
                println!("recorded {:.1} s, peak {:.1} dBFS, frames of plain zero: {zero}", x.len() as f64 / 48e3, peak(&x));
            }
            m.send(MediaCmd::KeepAwake(None));
            nap(300);
            println!("still open after stopping: {}", m.view().awake);
        }
        _ => println!("clips | stop | change | chime | awake SECONDS"),
    }
    let t = Instant::now();
    m.stop();
    println!("the part stopped after {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
}
