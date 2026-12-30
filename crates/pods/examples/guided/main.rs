//! A guided test of four minutes that shows how early the adverts tell that a bud has come out: big words say which AirPod to take out and
//! when. A file keeps every advert, every instruction and every
//! pause of the player, each with its time. No addresses, no names, no titles.
//!   conhost.exe guided.exe FOLDER            the real one, in a window with big letters
//!   conhost.exe guided.exe FOLDER volume     it may also move Windows' volume by one step and back
//!   guided.exe FOLDER silent [volume]        nobody has to do anything: five minutes of listening, to find a silent player that they notice
//!   guided.exe FOLDER check                  only whether everything works here, a few seconds, no test
//!   guided.exe FOLDER pretend [SPEED]        made-up AirPods and a made-up player, no radio. The pictures go into a text file
//!   conhost.exe guided.exe FOLDER pretend 1 show      the same, but on the screen
use std::{
    collections::VecDeque,
    io::Write,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

mod air;
mod nudge;
#[path = "../shared/pairs.rs"]
mod pairs;
mod player;
mod pretend;
mod screen;
mod silent;

use air::Way;
use nudge::Kind;
use screen::{Back, Scene};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}
impl Side {
    pub fn word(self) -> &'static str {
        match self {
            Left => "LEFT",
            Right => "RIGHT",
        }
    }
}
use Side::{Left, Right};

/// Each one twice in a row. If the other bud takes over when the one on air comes out, the second time is about the silent one. Both ways
/// of listening get both buds.
const ROUNDS: [(Side, Way); 10] = [
    (Left, Way::Today),
    (Left, Way::Today),
    (Right, Way::Today),
    (Right, Way::Today),
    (Left, Way::Harder),
    (Left, Way::Harder),
    (Right, Way::Harder),
    (Right, Way::Harder),
    (Left, Way::Today),
    (Right, Way::Harder),
];
/// Seconds after the beginning of a round: out, back in, over.
const OUT: f32 = 3.0;
const BACK: f32 = 14.0;
const OVER: f32 = 21.0;

static FILE: OnceLock<Mutex<std::fs::File>> = OnceLock::new();
static SPEED: AtomicU32 = AtomicU32::new(1);

/// One line of the record.
pub fn note(what: &str, text: &str) {
    if let Some(f) = FILE.get() {
        let l = format!("{} {what:7} {text}\n", base::win::clock_text());
        let _ = f.lock().unwrap_or_else(|e| e.into_inner()).write_all(l.as_bytes());
    }
}
pub fn speed() -> f32 {
    SPEED.load(Relaxed) as f32
}
/// Seconds of the test. They pass faster when it is only pretended.
pub fn secs(s: f32) -> Duration {
    Duration::from_secs_f32(s / speed())
}
pub fn since(t: Instant) -> f32 {
    t.elapsed().as_secs_f32() * speed()
}

/// How much of the time between two moments is over, in steps that can be seen.
fn part(t: f32, from: f32, to: f32) -> Option<f32> {
    Some(((t - from) / (to - from) * 80.0).floor() / 80.0)
}
fn foot() -> String {
    let heard = air::last().map(|l| since(l.at));
    let air = heard.map_or("not heard yet".into(), |s| if s < 60.0 { format!("heard {s:.0} s ago") } else { "silent".into() });
    format!("Music {}      AirPods {air}      Esc ends the test", if player::plays() { "plays" } else { "is quiet" })
}

/// What is on the screen at this moment of a round.
fn scene(n: usize, side: Side, t: f32) -> Scene {
    let word = side.word();
    let mut s = Scene { side: Some(side), top: word.into(), head: format!("{} of {}", n + 1, ROUNDS.len()), foot: foot(), ..Default::default() };
    let count = |end: f32| (end - t).ceil().max(1.0) as u32;
    if t < OUT {
        s.under = format!("OUT {}", count(OUT));
        s.say = vec![format!("Get ready: at NOW take the {word} one out."), "Hold it by the round part, not by the stem.".into()];
    } else if t < OUT + 2.0 {
        (s.back, s.under) = (Back::Out, "OUT NOW".into());
        s.say = vec![format!("Take the {word} one out and lay it on the desk."), "Leave the other one in.".into()];
    } else if t < BACK - 3.0 {
        s.under = "IS OUT".into();
        s.say = vec!["Leave it on the desk. Don't touch anything.".into(), "The music may go on or stop, both are fine.".into()];
        s.bar = part(t, OUT, BACK);
    } else if t < BACK {
        s.under = format!("IN {}", count(BACK));
        s.say = vec![format!("Get ready: at NOW put the {word} one back in.")];
        s.bar = part(t, OUT, BACK);
    } else if t < BACK + 2.0 {
        (s.back, s.under) = (Back::In, "IN NOW".into());
        s.say = vec![format!("Put the {word} one back in your ear.")];
    } else {
        (s.side, s.top, s.under) = (None, "BOTH".into(), "IN".into());
        let next = ROUNDS.get(n + 1).map_or("That was the last one.".into(), |r| format!("Next: the {} one.", r.0.word()));
        s.say = vec!["Just listen to your music.".into(), next];
        s.bar = part(t, BACK, OVER);
    }
    s
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Out,
    Nudge,
    /// The music stops, as it does when the app has noticed. That is known to bring news about the silent bud, and the next thing to
    /// measure is how long "back in" takes while it's quiet.
    Pause,
    Back,
    Play,
}

/// `false` = the person wants to stop.
fn round(n: usize, side: Side, way: Way, nudges: &mut VecDeque<Kind>, tools: &nudge::Tools) -> bool {
    let begin = Instant::now();
    let mut todo: VecDeque<(f32, Act)> = [(OUT, Act::Out), (OUT + 3.5, Act::Nudge), (OUT + 6.0, Act::Nudge), (OUT + 8.5, Act::Pause), (BACK, Act::Back), (BACK + 3.0, Act::Play)].into();
    let (mut out, mut back, mut before) = (begin, begin, None);
    loop {
        let t = since(begin);
        if screen::ended() {
            return false;
        }
        while todo.front().is_some_and(|a| a.0 <= t) {
            let Some((_, act)) = todo.pop_front() else { break };
            // Nobody has said it yet, and the music goes on.
            let quiet = air::first(side, false, out).is_none() && player::plays();
            match act {
                Act::Out => {
                    (out, before) = (Instant::now(), air::last());
                    note("say", &format!("round {}: {} OUT NOW", n + 1, side.word()));
                    pretend::moved(side, true);
                }
                Act::Nudge if quiet => {
                    if let Some(k) = nudges.pop_front() {
                        nudges.push_back(k);
                        tools.go(k);
                    }
                }
                Act::Pause if player::plays() => player::order(player::Order::Pause),
                Act::Back => {
                    back = Instant::now();
                    note("say", &format!("round {}: {} IN NOW", n + 1, side.word()));
                    pretend::moved(side, false);
                }
                Act::Play if !player::plays() => player::order(player::Order::Play),
                Act::Nudge | Act::Pause | Act::Play => {}
            }
        }
        if t >= OVER {
            break;
        }
        screen::show(scene(n, side, t));
        std::thread::sleep(Duration::from_millis(20));
    }
    // One line that says it all, for a first look.
    let on_air = before.as_ref().map_or("nobody", |l| if l.left == (side == Left) { "this one" } else { "the other one" });
    // From the round before. Then the first message says nothing about this one.
    let old = if before.as_ref().is_some_and(|l| l.ears[side as usize] == Some(false)) { " (was said to be out already)" } else { "" };
    let after = |t: Option<f32>| t.map_or("never".into(), |t| format!("{t:.2} s"));
    let told = air::first(side, false, out);
    let who = told.as_ref().map_or("", |l| if before.as_ref().is_some_and(|b| b.sender == l.sender) { ", by the same address" } else { ", by another address" });
    let gap = |a: Instant, b: Instant| b.duration_since(a).as_secs_f32() * speed();
    note(
        "round",
        &format!(
            "{}: {} {way:?}, on air was {on_air}{old}. Out: told after {}{who}, player stopped after {}. In: told after {}",
            n + 1,
            side.word(),
            after(told.map(|l| gap(out, l.at))),
            after(player::stopped().filter(|t| *t >= out && *t < back).map(|t| gap(out, t))),
            after(air::first(side, true, back).map(|l| gap(back, l.at)))
        ),
    );
    true
}

/// Until they are in the ears and music plays in them. Never for ever.
fn wait_for_them(pretended: bool) -> bool {
    let (begin, mut good): (Instant, Option<Instant>) = (Instant::now(), None);
    let (mut looked, mut connected): (Option<Instant>, bool) = (None, pretended);
    loop {
        if !pretended && looked.is_none_or(|l| since(l) > 1.5) {
            (looked, connected) = (Some(Instant::now()), pairs::headsets().iter().any(|h| h.vendor == 0x004C && h.connected));
        }
        let l = air::last();
        let heard = connected && l.as_ref().is_some_and(|l| since(l.at) < 6.0);
        // They say themselves whether sound arrives. On the speakers it would be another test.
        let plays = player::plays() && l.as_ref().is_some_and(|l| l.sounding);
        let both = l.is_some_and(|l| l.ears == [Some(true); 2]);
        good = if heard && plays { good.or(Some(Instant::now())) } else { None };
        // What they say about the silent bud can be old, so that alone doesn't hold anybody up.
        if good.is_some_and(|g| since(g) >= if both { 4.0 } else { 20.0 }) || screen::space() {
            note("begin", &format!("heard {heard}, both in {both}, music {plays}"));
            return true;
        }
        if screen::ended() || since(begin) > 900.0 {
            return false;
        }
        screen::show(Scene {
            top: "READY".into(),
            list: vec![(heard, "Your AirPods are connected to this PC".into()), (both, "Both are in your ears".into()), (plays, "Your music plays in them, not too loud".into())],
            say: vec!["Then just do what the big words say, for four minutes.".into(), "Hold an AirPod by its round part. The stem is a button.".into(), "It begins by itself when all three are done.".into()],
            foot: "Space begins at once      Esc ends the test".into(),
            ..Default::default()
        });
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(a.get(1).cloned().unwrap_or(".".into()));
    let pretended = a.get(2).is_some_and(|s| s == "pretend");
    std::fs::create_dir_all(&dir).expect("the folder");
    let name: String = base::win::clock_text()[..19].chars().map(|c| if c.is_ascii_digit() { c } else { '-' }).collect();
    let file = dir.join(format!("buds-{name}.txt"));
    let _ = FILE.set(Mutex::new(std::fs::File::create(&file).expect("the file")));
    std::panic::set_hook(Box::new(|p| note("broken", &p.to_string())));
    base::win::com();

    if pretended {
        SPEED.store(a.get(3).and_then(|s| s.parse().ok()).unwrap_or(10), Relaxed);
        pretend::start();
    }
    let shown = a.iter().any(|s| s == "show");
    let quiet = (pretended && !shown) || a.get(2).is_some_and(|s| s == "check" || s == "silent");
    screen::start(quiet.then(|| dir.join(format!("buds-{name}-pictures.txt"))));
    let pair = pairs::headsets().into_iter().filter(|h| h.vendor == 0x004C && h.product != 0).max_by_key(|h| h.connected);
    let model = pair.as_ref().map_or(0x2027, |h| h.product);
    note("begin", &format!("model {model:04X}, connected {}, Windows {}, pretended {pretended}", pair.as_ref().is_some_and(|h| h.connected), base::win::build()));
    air::start(model);
    let mut ears = if pretended { None } else { air::Air::start().map_err(|e| note("broken", &format!("listening: {}", e.message()))).ok() };
    if !pretended {
        player::start();
    }
    let address = pair.map(|h| h.address);
    let tools = nudge::Tools::new(address, !pretended);
    if a.get(2).is_some_and(|s| s == "check") {
        nudge::check(address);
        std::thread::sleep(Duration::from_secs(4));
        note("check", &format!("heard {:?}, music {}", air::last().map(|l| l.ears), player::plays()));
        air::counts();
        return;
    }
    if a.get(2).is_some_and(|s| s == "silent") {
        air::way(Way::Harder);
        if let Some(e) = &mut ears {
            e.way(Way::Harder);
        }
        // How long: for trying it out.
        let minutes = std::env::var("MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(5.0);
        silent::run(minutes, a.iter().any(|s| s == "volume"));
        air::counts();
        println!("{}", file.display());
        return;
    }
    let mut nudges: VecDeque<Kind> = [Kind::Media, Kind::Services, Kind::Active].into();
    if a.iter().any(|s| s == "volume") {
        nudges.insert(1, Kind::Volume);
    }

    let mut done = 0;
    if wait_for_them(pretended) {
        for (n, (side, way)) in ROUNDS.into_iter().enumerate() {
            air::way(way);
            if let Some(e) = &mut ears {
                e.way(way);
            }
            if !round(n, side, way, &mut nudges, &tools) {
                break;
            }
            done = n + 1;
        }
    }
    if !player::plays() {
        player::order(player::Order::Play);
    }
    note("end", &format!("{done} of {} rounds", ROUNDS.len()));
    air::counts();
    drop(ears);
    let end = Instant::now();
    let _ = screen::ended();
    let all = done == ROUNDS.len();
    while since(end) < 40.0 && !screen::space() && !screen::ended() {
        screen::show(Scene {
            back: if all { Back::In } else { Back::Calm },
            top: "DONE".into(),
            under: if all { "THANKS".into() } else { String::new() },
            say: vec!["You can put them where you like now.".into(), "This window closes by itself.".into()],
            foot: "Space closes it".into(),
            ..Default::default()
        });
        std::thread::sleep(Duration::from_millis(50));
    }
    screen::stop();
    println!("{}", file.display());
}
