//! Listens for real and prints what we make of it, without addresses. Connects to nothing, changes nothing.
//!   cargo run -p pods --example listen -- SECONDS [FOLDER]
//!   cargo run -p pods --example listen -- free [FOLDER]      waits until they are out of the ears, quiet and above 25 %, says so and ends
//!   cargo run -p pods --example listen -- quiet SECONDS      prints nothing in between, to measure only the part itself
//! FOLDER keeps what is remembered between two runs, instead of the person's own folder.
use base::{
    Event, Settings,
    lab::{self, Lab},
    pods::*,
};
use pods::Pods;
use std::{
    sync::{Arc, mpsc::channel},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};

#[path = "shared/pairs.rs"]
mod pairs;

/// Processor time so far in ms, private memory and working set in MB.
fn cost() -> (f64, f64, f64) {
    unsafe {
        let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u);
        let ms = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e4;
        let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, m.cb);
        (ms(k) + ms(u), m.PrivateUsage as f64 / 1048576.0, m.WorkingSetSize as f64 / 1048576.0)
    }
}

fn show(v: &PodsView) -> String {
    let b = |n: &str, b: &Option<Battery>| {
        b.map(|b| {
            let age = b.at.elapsed().map(|a| a.as_secs()).unwrap_or(0);
            format!("{n} {}%{}{}", b.percent, if b.charging { "+" } else { "" }, if age > 60 { format!(" ({} min ago)", age / 60) } else { String::new() })
        })
        .unwrap_or(format!("{n} -"))
    };
    let mut s = format!("radio {:?}, {} nearby, {} restarts", v.radio, v.nearby, v.restarts);
    for p in &v.pairs {
        let bits = if p.whole.is_some() { b("battery", &p.whole) } else { [b("left", &p.left), b("right", &p.right), b("case", &p.case)].join(", ") };
        s += &format!("\n      {} ({}): {:?}, {:?}, {bits}, ears {:?}/{:?}, in case {}, lid open {:?}, {:?} dBm, {:?} min left", p.name, p.model, p.sure, p.doing, p.ears.left, p.ears.right, p.in_case, p.lid_open, p.signal, p.minutes_left);
    }
    s
}

/// Nobody wears them, nothing plays, and both have more than 25 %. The adverts round down to tens, so that means 30.
fn free(p: &PairView) -> bool {
    let fresh = |b: &Option<Battery>| b.is_some_and(|b| b.at.elapsed().is_ok_and(|a| a.as_secs() < 10) && b.percent >= if b.exact { 26 } else { 30 });
    let out = |e: Option<bool>| e == Some(false);
    p.sure >= Sure::Likely && out(p.ears.left) && out(p.ears.right) && matches!(p.doing, Doing::Idle | Doing::Free) && fresh(&p.left) && fresh(&p.right)
}

/// 1 if only the view changed, everything else is printed.
fn told(t: Duration, e: Event) -> u32 {
    if matches!(e, Event::Pods(PodsEvent::Changed)) {
        return 1;
    }
    println!("{:8.2} s  EVENT {e:?}", t.as_secs_f32());
    0
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (wait, quiet) = (a.get(1).is_some_and(|s| s == "free"), a.get(1).is_some_and(|s| s == "quiet"));
    let secs: u64 = if wait { 86_400 } else { a.get(if quiet { 2 } else { 1 }).and_then(|s| s.parse().ok()).unwrap_or(60) };
    let dir = a.get(2).filter(|_| !quiet).map(Into::into).unwrap_or(std::env::temp_dir().join(format!("pods-listen-{}", std::process::id())));
    std::fs::create_dir_all(&dir).expect("a folder for the test");
    lab::set(Lab { dir: Some(dir.clone()), real: vec!["bluetooth".into()], ..Default::default() });
    let before = cost();
    println!("before: {:.1} MB private, {:.1} MB in memory", before.1, before.2);

    let (tx, rx) = channel();
    let t0 = Instant::now();
    let mut s = Settings::default();
    s.pods.history = true;
    let p = Pods::start(Arc::new(s), Arc::new(move |e| drop(tx.send((t0.elapsed(), e)))));
    println!("start() took {:?}", t0.elapsed());
    let mut heads = pairs::headsets();
    p.send(PodsCmd::Headsets(heads.clone()));
    let (mut first, mut last, mut changes, mut minute, mut look) = (None, String::new(), 0, 0, Duration::from_secs(10));
    if quiet {
        std::thread::sleep(Duration::from_secs(secs));
        changes = rx.try_iter().map(|(t, e)| told(t, e)).sum();
        println!("{}", show(&p.view()));
    }
    while t0.elapsed() < Duration::from_secs(secs) {
        if let Ok((t, e)) = rx.recv_timeout(Duration::from_secs(1)) {
            changes += told(t, e);
        }
        let v = p.view();
        if first.is_none() && v.last_advert.is_some() {
            first = Some(t0.elapsed());
            println!("first message after {:.2} s", t0.elapsed().as_secs_f32());
        }
        if wait && let Some(p) = v.pairs.iter().find(|p| free(p)) {
            println!("FREE: {} at {}, in the case: {}", show(&v), base::win::clock_text(), p.in_case);
            break;
        }
        // Signal and ages change all the time, so only the rest decides whether to print.
        let now = show(&v);
        let key: String = now.split(", ").filter(|x| !x.contains("dBm")).collect();
        if key != last {
            println!("{:8.2} s  {now}", t0.elapsed().as_secs_f32());
            last = key;
        }
        if t0.elapsed().as_secs() / 300 > minute {
            minute = t0.elapsed().as_secs() / 300;
            let c = cost();
            println!("{:8.2} s  {:.0} ms of processor time so far, {:.1} MB private, {:.1} MB in memory", t0.elapsed().as_secs_f32(), c.0 - before.0, c.1, c.2);
            p.describe().iter().for_each(|l| println!("             {l}"));
        }
        // The part `sound` hears about this from Windows. Here a look every ten seconds will do.
        let h = if t0.elapsed() >= look { pairs::headsets() } else { continue };
        look = t0.elapsed() + Duration::from_secs(10);
        if h != heads {
            println!("{:8.2} s  Windows: connected {:?}", t0.elapsed().as_secs_f32(), h.iter().map(|h| h.connected).collect::<Vec<_>>());
            heads = h;
            p.send(PodsCmd::Headsets(heads.clone()));
        }
    }
    p.describe().iter().for_each(|l| println!("  {l}"));
    let after = cost();
    let t = Instant::now();
    p.stop();
    println!("stop() took {:?}", t.elapsed());
    println!(
        "{secs} s: {:.0} ms of processor time ({:.3} % of one core), {changes} changes, memory {:.1} MB private (+{:.1}), {:.1} MB in memory (+{:.1})",
        after.0 - before.0,
        (after.0 - before.0) / 10.0 / t0.elapsed().as_secs_f64(),
        after.1,
        after.1 - before.1,
        after.2,
        after.2 - before.2
    );
    println!("kept in {}", dir.display());
}
