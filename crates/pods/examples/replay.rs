//! Plays what `record` or `guided` wrote through the whole chain, faster than real, and prints what the app would have been told. With a
//! file of `guided` also how long after each instruction.
//!   cargo run -p pods --example replay -- FILE [connected]
use base::{Event, Settings, pods::PodsEvent, sound::Headset};
use pods::work::{Files, Work};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

fn main() {
    let file = std::env::args().nth(1).expect("a file");
    let connected = std::env::args().nth(2).is_some();
    let told: Arc<Mutex<Vec<PodsEvent>>> = Default::default();
    let t = told.clone();
    let mut w = Work::new(
        Arc::new(Settings::default()),
        Arc::new(move |e| {
            if let Event::Pods(e) = e {
                t.lock().unwrap().push(e);
            }
        }),
        Files::default(),
    );
    let (mut now, mut n, mut last, mut sures) = (Duration::ZERO, 0, String::new(), std::collections::BTreeMap::<String, u32>::new());
    // What the person was told to do: when, which bud (0 = left), into the ear. And how long it took until we knew.
    let (mut asked, mut took): (Option<(Duration, usize, bool)>, Vec<String>) = (None, vec![]);
    let clock = |s: &str| s.split(':').filter_map(|x| x.parse().ok()).collect::<Vec<f64>>();
    for l in std::fs::read_to_string(file).expect("the file").lines() {
        // 2026-12-30 12:44:46.074 say     round 1: LEFT OUT NOW
        // 2026-12-30 12:44:46.374 player  1 paused
        let w3: Vec<&str> = l.split_whitespace().take(8).collect();
        if let [_, time, what @ ("say" | "player"), rest @ ..] = &w3[..] {
            let c = clock(time);
            let at = Duration::from_secs_f64(1e9 + c[0] * 3600.0 + c[1] * 60.0 + c[2]);
            if *what == "say" && rest.contains(&"NOW") {
                took.extend(asked.take().map(|a| format!("{} {}: never", ["LEFT", "RIGHT"][a.1], if a.2 { "in" } else { "out" })));
                asked = Some((at, rest.contains(&"RIGHT") as usize, rest.contains(&"IN")));
            } else if *what == "player" && now > Duration::ZERO && matches!(rest, [_, "plays" | "paused"]) {
                w.we_play(at.max(now), 0xA1, rest[1] == "plays");
            }
            println!("{time}  {}", rest.join(" "));
            continue;
        }
        // 2026-12-29 05:44:46.074   582.244 + 0.535 sender 1 changing type 2  -74 dBm len 27 | 01 27 20 23 … | checksum
        let Some((head, rest)) = l.split_once(" | ") else { continue };
        let h: Vec<&str> = head.split_whitespace().collect();
        let after = |w: &str| h.iter().position(|x| *x == w).and_then(|i| h.get(i + 1));
        let before = |w: &str| h.iter().position(|x| *x == w).and_then(|i| h.get(i.checked_sub(1)?));
        let (Some(sender), Some(signal)) = (after("sender").and_then(|s| s.parse::<u64>().ok()), before("dBm").and_then(|s| s.parse::<i16>().ok())) else { continue };
        let c = clock(h[1]);
        let at = Duration::from_secs_f64(1e9 + c[0] * 3600.0 + c[1] * 60.0 + c[2]);
        if now == Duration::ZERO {
            // Connected two minutes ago, not with the first message.
            w.headsets(at - Duration::from_secs(120), &[Headset { address: 0xA1, name: "Recorded".into(), vendor: 0x004C, product: 0x2027, connected, ..Default::default() }]);
        }
        // What the clock does between two messages.
        while let Some(d) = w.tick(now).filter(|d| now + *d < at && now > Duration::ZERO) {
            now += d;
        }
        now = at;
        let mut data = vec![0x07, 0x19];
        data.extend(rest.split(" | ").next().unwrap_or("").split_whitespace().filter_map(|b| u8::from_str_radix(b, 16).ok()));
        data.resize(27, 0);
        w.advert(now, 1000 + sender, signal, &data);
        w.tick(now);
        n += 1;
        for e in told.lock().unwrap().drain(..) {
            println!("{}  {e:?}", h[1]);
            if let PodsEvent::Ears { now: e, .. } = e
                && let Some((from, side, inside)) = asked
                && [e.left, e.right][side] == Some(inside)
            {
                took.push(format!("{} {}: {:.2} s", ["LEFT", "RIGHT"][side], if inside { "in" } else { "out" }, (now - from).as_secs_f64()));
                asked = None;
            }
        }
        let v = &w.view(now).pairs[0];
        *sures.entry(format!("{:?}", v.sure)).or_default() += 1;
        let s = format!("{:?} {:?} left {:?} right {:?} ears {:?}/{:?}, {} nearby", v.sure, v.doing, v.left.map(|b| b.percent), v.right.map(|b| b.percent), v.ears.left, v.ears.right, w.view(now).nearby);
        if s != last {
            println!("{}  {s}", h[1]);
            last = s;
        }
    }
    took.extend(asked.map(|a| format!("{} {}: never", ["LEFT", "RIGHT"][a.1], if a.2 { "in" } else { "out" })));
    println!("{n} messages, {sures:?}");
    took.iter().for_each(|t| println!("  {t}"));
}
