//! Runs the volume half alone and prints what it sees once a second. Never without the test switch:
//!
//!     cargo run -p loud --example watch -- --lab-dir targets/loud/lab --lab-output "Steam Streaming Speakers" --lab-only pretend
//!
//! Commands come line by line: `loudness 72`, `step -1`, `hush on`, `compare on`, `rest`, `resume`, `mute NAME on`, `lower NAME 10`,
//! `forget NAME`, `title APP [NUMBER [NUMBER OF THE SONG]]`, `sounds 60`, `set {"loud":{"guard":false}}`, `watch on`, `arrived`, `every 0.1`, `quit`.
//! `--quiet` prints nothing, to see what the engine alone costs. `--json` prints one line of JSON each time instead of a table, `--for 20` ends after that many seconds.
use base::{Event, Settings, loud::*};
use loud::Loud;
use std::{
    io::{BufRead, Write},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

fn main() {
    let args = match base::lab::from_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => return eprintln!("{e}"),
    };
    if base::lab::lab().output.is_none() || base::lab::lab().only.is_none() {
        return eprintln!("only with --lab-dir, --lab-output and --lab-only, so that no real program is touched");
    }
    let has = |a: &str| args.iter().any(|x| x == a);
    let after = |a: &str| args.iter().position(|x| x == a).and_then(|i| args.get(i + 1)).cloned();
    if has("--still-held") {
        return println!("{}", loud::still_held());
    }
    if has("--put-back") {
        return println!("{} sliders given back", loud::put_back());
    }
    let (json, quiet, end) = (has("--json"), has("--quiet"), after("--for").and_then(|v| v.parse::<f64>().ok()));
    let mut set = Settings { set_up: true, ..Settings::load().0 };
    if let Some(s) = after("--set") {
        set = merge(&set, &s);
    }
    let set = Mutex::new(set);
    let start = set.lock().unwrap().clone();
    let (tx, events) = mpsc::channel();
    let tx = Mutex::new(tx);
    let l = Loud::start(
        Arc::new(start),
        Arc::new(move |e: Event| {
            if !matches!(e, Event::Loud(LoudEvent::Changed)) {
                let _ = tx.lock().unwrap().send(format!("{e:?}"));
            }
        }),
    );
    let (tl, lines) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tl.send(l).is_err() {
                return;
            }
        }
        // Whoever steered us is gone. Then end properly, or somebody's sliders would stay down.
        if json {
            let _ = tl.send("quit".into());
        }
    });
    if !json {
        l.send(LoudCmd::Watch(true));
    }
    let mut again: Vec<String> = vec![];
    let (t0, mut every, mut next) = (Instant::now(), if json { 0.1f64 } else { 1.0 }, 0.0f64);
    'all: loop {
        while let Some(c) = again.pop().or_else(|| lines.try_recv().ok()) {
            let w: Vec<&str> = c.split_whitespace().collect();
            let num = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let on = |i: usize| w.get(i) != Some(&"off");
            let key = |i: usize| {
                let n = w.get(i).copied().unwrap_or("");
                l.view().programs.iter().map(|p| p.key.clone()).find(|k| k.0.contains(n)).unwrap_or(ProgramKey(n.into()))
            };
            match w.first().copied().unwrap_or("") {
                "loudness" => l.send(LoudCmd::Loudness(num(1))),
                "step" => l.send(LoudCmd::Step(num(1) as i32)),
                "hush" => l.send(LoudCmd::Hush(on(1))),
                "compare" => l.send(LoudCmd::Compare(on(1))),
                "rest" => l.send(LoudCmd::Rest),
                "resume" => l.send(LoudCmd::Resume),
                "mute" => l.send(LoudCmd::MuteProgram(key(1), on(2))),
                "lower" => l.send(LoudCmd::Lower(key(1), (num(2) != 0.0).then_some(num(2)))),
                "forget" => l.send(LoudCmd::Forget(key(1))),
                "forgetall" => l.send(LoudCmd::ForgetAll),
                "title" => l.send(LoudCmd::Title { app: w.get(1).unwrap_or(&"").to_string(), who: w.get(2).and_then(|v| v.parse().ok()), song: w.get(3).and_then(|v| v.parse().ok()) }),
                "sounds" => l.send(LoudCmd::SoundsLike(num(1))),
                "watch" => l.send(LoudCmd::Watch(on(1))),
                "calls" => {
                    let _ = writeln!(std::io::stdout(), "calls {}", l.calls());
                    let _ = std::io::stdout().flush();
                }
                "arrived" => l.arrived(),
                "hide" => l.hide(on(1)),
                "service" => l.service(),
                "every" => every = num(1) as f64,
                "set" => {
                    let mut s = set.lock().unwrap();
                    *s = merge(&s, c.trim_start().trim_start_matches("set"));
                    l.send(LoudCmd::Settings(Arc::new(s.clone())));
                }
                "crash" => std::process::abort(),
                "quit" => break 'all,
                "" => {}
                x => eprintln!("I don't know `{x}`"),
            }
        }
        while let Ok(e) = events.try_recv() {
            let _ = writeln!(std::io::stdout(), "event {e}");
        }
        let t = t0.elapsed().as_secs_f64();
        if end.is_some_and(|e| t >= e) {
            break;
        }
        if quiet {
            // Asleep until somebody says something.
            match lines.recv() {
                Ok(l) => again.push(l),
                Err(_) => break,
            }
            continue;
        }
        if t >= next {
            next = t + every;
            let v = l.view();
            if json { print_json(t, &v, l.calls()) } else { print_table(t, &v, l.calls()) }
            let _ = std::io::stdout().flush();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    l.stop();
    // The last word comes right before the end.
    while let Ok(e) = events.try_recv() {
        let _ = writeln!(std::io::stdout(), "event {e}");
    }
    let _ = writeln!(std::io::stdout(), "stopped");
}
/// Changes some settings: `{"loud":{"guard":false}}`
fn merge(s: &Settings, change: &str) -> Settings {
    fn into(a: &mut serde_json::Value, b: serde_json::Value) {
        match (a, b) {
            (serde_json::Value::Object(a), serde_json::Value::Object(b)) => b.into_iter().for_each(|(k, v)| into(a.entry(k).or_insert(serde_json::Value::Null), v)),
            (a, b) => *a = b,
        }
    }
    let (Ok(mut a), Ok(b)) = (serde_json::to_value(s), serde_json::from_str(change)) else {
        eprintln!("that isn't JSON: {change}");
        return s.clone();
    };
    into(&mut a, b);
    serde_json::from_value(a).unwrap_or_else(|e| {
        eprintln!("{e}");
        s.clone()
    })
}
fn print_table(t: f64, v: &LoudView, calls: u64) {
    match &v.output {
        None => println!("{t:6.1} s  no output"),
        Some(o) => println!(
            "{t:6.1} s  {} at {:.0} %: about {:.0} dB (from {:.0} to {:.0}, limit {:?}, ceiling {:?}){}{}{}  {calls} calls",
            o.name,
            o.volume * 100.0,
            o.loudness,
            o.quietest,
            o.loudest,
            o.limit,
            o.ceiling,
            if v.on { "" } else { ", off" },
            if v.hush { ", hush" } else { "" },
            if v.compare { ", without me" } else { "" }
        ),
    }
    let n = |v: Option<f32>| v.map_or("   ?".into(), |v| format!("{v:4.0}"));
    for p in &v.programs {
        println!(
            "          {} {:28} would be {} is {}  live {:4.0} of {:4.0}  turned {:5.1}  offset {:+.1}{}{}{}{}",
            if p.playing { ">" } else { " " },
            p.name,
            n(p.would_be),
            n(p.is),
            p.live,
            p.live_raw,
            p.turned,
            p.offset,
            if p.game { "  game" } else { "" },
            if p.exempt { "  left alone" } else { "" },
            if p.muted { "  muted" } else { "" },
            p.elsewhere.as_ref().map_or(String::new(), |e| format!("  on {e}"))
        );
    }
    for n in &v.notices {
        println!("          {n:?}");
    }
}
fn print_json(t: f64, v: &LoudView, calls: u64) {
    let o = v.output.clone().unwrap_or_default();
    let p: Vec<_> = v.programs.iter().map(|p| serde_json::json!({"key": p.key.0, "playing": p.playing, "would_be": p.would_be, "is": p.is, "live": p.live, "live_raw": p.live_raw, "turned": p.turned, "offset": p.offset, "game": p.game, "exempt": p.exempt, "muted": p.muted, "caught": p.caught.map(|c| c.elapsed().as_secs_f32())})).collect();
    let _ = writeln!(
        std::io::stdout(),
        "{}",
        serde_json::json!({"t": t, "on": v.on, "volume": o.volume, "muted": o.muted, "loudness": o.loudness, "ceiling": o.ceiling, "limit": o.limit, "target": o.target, "hush": v.hush, "compare": v.compare, "resting": v.resting, "programs": p, "caught": v.caught.len(), "stomps": v.week.stomps, "notices": v.notices.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>(), "calls": calls})
    );
}
