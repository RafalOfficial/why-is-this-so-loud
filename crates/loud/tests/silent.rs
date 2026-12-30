//! The whole engine against pretend programs on the silent output "Steam Streaming Speakers". It takes minutes, so it only runs
//! when asked:
//!
//!     cargo build -p proof --bin pretend && cargo build -p loud --example watch
//!     cargo test -p loud --test silent -- --ignored --nocapture --test-threads=1
mod lab;
use lab::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

/// The most important one: with the test switch on, nothing but pretend programs on the named output is ever touched.
#[test]
#[ignore = "plays to the silent output"]
fn a_switch_holds() {
    let _a = alone();
    let before = world();
    let spies = Spies::start();
    // The same program under a name that isn't allowed, and a loud one.
    let mut decoy = pretend("decoy", &["noise:40s:-1db"]);
    let d = session(decoy.pid());
    d.set(0.83);
    let mut e = Engine::new("switch");
    let _p = pretend("loudlane-switch", &["blast:2s+silence:500ms+noise:20s:-12lufs", "speech:20s:-14lufs"]);
    nap(1500);
    for c in ["watch on", "loudness 60", "step 3", "hush on", "hush off", "compare on", "compare off", "mute loudlane on", "mute loudlane off", "lower loudlane 10", "lower loudlane 0", "loudness 200", "arrived", "rest", "resume", "sounds 70", "loudness 60"] {
        e.tell(c);
        nap(250);
    }
    nap(1000);
    let p = e.program("loudlane-switch");
    assert!(p["turned"].as_f64().unwrap() < -5.0, "the engine did nothing, so this proves nothing: {p}");
    assert_eq!(e.view()["programs"].as_array().unwrap().len(), 1, "{}", e.view());
    assert_eq!(d.get(), 0.83, "the decoy's slider was moved");
    nap(6000);
    let log = e.stop();
    nap(6000);
    assert_eq!(d.get(), 0.83, "the decoy's slider was moved");
    decoy.end();
    let after = world();
    let (sessions, outs) = spies.count();
    let seen = spies.seen.lock().unwrap().clone();
    println!("watched {sessions} sessions of other programs and {outs} other outputs, {} sliders, {} registry entries", before.sliders.len(), before.registry.len());
    println!("changes seen there: {seen:?}");
    let ours: Vec<_> = seen.iter().filter(|s| s.2).collect();
    assert!(ours.is_empty(), "we touched {ours:?}\n{log}");
    let diff: Vec<String> = differences(&before, &after).into_iter().filter(|d| !d.contains("decoy")).collect();
    assert!(diff.is_empty(), "something else changed, by us or by somebody: {diff:#?}");
}

// ---------------------------------------------------------------- one loudness

/// Four clips 22 dB apart. The target is low here, so that the quietest one can reach it.
#[test]
#[ignore = "plays to the silent output"]
fn b_everything_at_one_loudness() {
    let _a = beside();
    let e = Engine::beside("even", r#"{"loud":{"target":-32}}"#);
    let clips = [-32.0f32, -12.0, -24.0, -10.0];
    for (name, kind) in [("loudlane-even", "speech"), ("loudlane-even2", "noise"), ("loudlane-even3", "music")] {
        let score: Vec<String> = clips.iter().enumerate().map(|(i, c)| format!("silence:600ms+{kind}:8s:{c}lufs:seed={}:by=0", i + 1)).collect();
        let x = played(name, &[&score.join("+")]);
        let mut out = vec![];
        for (i, c) in clips.iter().enumerate() {
            let t = 0.6 + i as f32 * 8.6;
            let (first, late, itself) = (x.loud(t, t + 1.0), x.loud(t + 2.0, t + 8.0), x.source(t + 2.0, t + 8.0));
            // Sliders only go down: what is quieter than the target stays as it is.
            let want = itself.min(-32.0);
            println!("{kind} at {c:6.1} LUFS came out at {late:6.1} after 2 s, wanted {want:6.1}; {first:6.1} in the first second");
            out.push(late - want);
        }
        let (lo, _, hi) = spread(&mut out);
        println!("{kind}: between {lo:+.1} and {hi:+.1} dB off");
        // Real voices have loud and quiet sentences, and taking those away would be pumping.
        let most = if kind == "speech" { 2.2 } else { 1.0 };
        assert!(lo > -most && hi < most, "{kind}: {out:?}");
    }
    e.stop();
}

/// Known programs are right from the first moment, also in the next run.
#[test]
#[ignore = "plays to the silent output"]
fn b_known_programs_start_right() {
    let _a = beside();
    let e = Engine::beside("known", "{}");
    let dir = e.dir.clone();
    let mut p = pretend("loudlane-known", &["speech:14s:-10lufs"]);
    p.wait();
    e.stop();
    let e = Engine::again(dir, "{}");
    let x = played("loudlane-known", &["speech:6s:-10lufs"]);
    let l = x.loud(0.0, 1.0) - (x.source(0.0, 1.0) + 10.0);
    println!("the first second of a program we know came out at {l:.1} LUFS");
    assert!((l + 24.0).abs() < 2.0, "{l}");
    e.stop();
}

/// A loud channel and a quiet one in the same browser. The second time each of them starts right.
#[test]
#[ignore = "plays to the silent output"]
fn b_known_channels_start_right() {
    let _a = beside();
    let mut e = Engine::beside("channels", "{}");
    let video = |e: &mut Engine, who: u32, score: &str| {
        let mut p = pretend("loudlane-tube", &["--wait", "400ms", &format!("silence:500ms+{score}")]);
        let r = Recorder::of(p.pid());
        nap(300);
        e.tell(&format!("title loudlane-tube.exe {who}"));
        p.wait();
        r.stop()
    };
    // One session for the whole evening, as in a browser: here every video is a start of its own, so only the title helps.
    video(&mut e, 77, "noise:28s:-8lufs");
    video(&mut e, 78, "noise:28s:-22lufs");
    let mut off = vec![];
    for (who, l) in [(77, -8), (78, -22), (77, -8)] {
        let x = video(&mut e, who, &format!("noise:4s:{l}lufs"));
        let from = x.iter().position(|v| v.abs() > 1e-5).unwrap();
        // The recording misses the first tenth of a second.
        let first = loud::meter::whole(&x[from..from + 40_000]).unwrap();
        println!("channel {who}, a video at {l} LUFS: its first second came out at {first:.1}");
        off.push(first - (l as f32).min(-24.0));
    }
    let log = e.stop();
    assert!(off.iter().all(|o| o.abs() < 2.5), "{off:?}\n{log}");
}
/// Every way that moves the slider far at once: what is recorded in that moment must not be believed.
#[test]
#[ignore = "plays to the silent output"]
fn b_big_moves_teach_nothing_wrong() {
    let _a = beside();
    let mut e = Engine::beside("moves", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let mut p = [pretend("loudlane-move", &["tone:70s:-9lufs"]), pretend("loudlane-move2", &["tone:70s:-15lufs"])];
    let s: Vec<Sess> = p.iter().map(|p| session(p.pid())).collect();
    nap(5000);
    let db = |s: &Sess| loud::meter::to_db(s.get());
    let before: Vec<f32> = s.iter().map(db).collect();
    let mut worst = 0f32;
    for way in ["rest+resume", "compare on+compare off", "hush on+hush off", "itself"] {
        for c in way.split('+') {
            if c == "itself" {
                s.iter().for_each(|s| {
                    s.set(1.0);
                    nap(400);
                });
            } else {
                e.tell(c);
            }
            nap(1500);
        }
        nap(1500);
        let after: Vec<f32> = s.iter().map(db).collect();
        println!("{way}: {before:.2?} dB before, {after:.2?} after");
        worst = before.iter().zip(&after).fold(worst, |w, (a, b)| w.max((a - b).abs()));
    }
    assert!((before[0] + 15.0).abs() < 1.6 && (before[1] + 9.0).abs() < 1.6);
    assert!(worst < 0.8, "{worst}");
    p.iter_mut().for_each(|p| p.end());
    e.stop();
}

// ---------------------------------------------------------------- the guard

/// Blasts in the middle of a sound, at every place between two steps of Windows' sound engine.
fn blasts(e: &Engine, name: &str, n: usize) -> (Vec<f32>, f32) {
    let x = played(name, &["noise:1503.7ms:-30db+blast:300ms:-1db", "--times", &n.to_string()]);
    let len = x.src.len() as f32 / n as f32 / 48000.0;
    let (mut over, mut top) = (vec![], -99f32);
    for i in 1..n {
        let t = i as f32 * len + 1.5037;
        let (ms, peak) = x.over(t - 0.005, t + 0.3, CAP);
        over.push(ms as f32);
        top = top.max(peak);
    }
    let _ = e;
    (over, top)
}
#[test]
#[ignore = "plays to the silent output"]
fn c_blast_in_a_sound() {
    let _a = beside();
    let e = Engine::beside("blast", "{}");
    let (mut over, top) = blasts(&e, "loudlane-blast", 30);
    let (lo, mid, hi) = spread(&mut over);
    println!("time above the cap per blast: {mid} ms, from {lo} to {hi} (n {}), highest point {top:.1} dB\n{over:?}", over.len());
    assert!(hi <= 12.0);
    let log = e.stop();
    assert!(log.contains("Caught"), "{log}");
}
#[test]
#[ignore = "plays to the silent output"]
fn c_blast_out_of_silence() {
    let _a = beside();
    let e = Engine::beside("silence", "{}");
    // First a quiet sound, so that the program is known as a quiet one and its slider would be up.
    let mut score = "noise:4s:-28db".to_string();
    for i in 0..12 {
        score += &format!("+silence:{}ms+blast:300ms:-1db+silence:700ms+tone:400ms:-30db", 700 + i * 3);
    }
    let x = played("loudlane-silence", &[&score]);
    let (mut over, mut up, mut top) = (vec![], vec![], -99f32);
    let mut t = 4.0f32;
    for i in 0..12 {
        let blast = t + (700 + i * 3) as f32 / 1000.0;
        let (ms, peak) = x.over(blast - 0.01, blast + 0.3, CAP);
        over.push(ms as f32);
        top = top.max(peak);
        let quiet = blast + 0.3 + 0.7;
        let g = x.gains(quiet, quiet + 0.4);
        // Quiet as it is, nothing has to turn it down.
        up.push(g.iter().find(|g| g.1 > -1.5).map_or(999.0, |g| (g.0 - quiet) * 1000.0));
        t = quiet + 0.4;
    }
    println!("blasts out of silence: above the cap for {:?} ms, highest point {top:.1} dB; quiet sounds are at full level after {:?} ms", spread(&mut over), spread(&mut up));
    assert_eq!(spread(&mut over).2, 0.0);
    assert!(spread(&mut up).1 < 50.0);
    e.stop();
}
#[test]
#[ignore = "plays to the silent output"]
fn c_blast_from_the_first_sample() {
    let _a = alone();
    let blast = |name: &str| {
        let r = Everything::start();
        let mut p = pretend(name, &["tone:300ms:-1db:9000hz"]);
        p.wait();
        tone(&r.stop(), 9000.0)
    };
    let over = |x: &[f32]| (x.iter().filter(|v| **v > CAP + 0.4).count(), x.iter().copied().fold(-180.0, f32::max));
    // First without us, to see that the recording has every sample.
    let (ms, peak) = over(&blast("loudlane-bare"));
    println!("without us: above the cap for {ms} ms, highest point {peak:.1} dB");
    assert!((298..=302).contains(&ms));
    let e = Engine::new("newborn");
    let (mut worst, mut top) = (0, -99f32);
    for i in 0..12 {
        // Twelve programs that nobody has ever heard of.
        let x = blast(&format!("loudlane-new{i}"));
        let (ms, peak) = over(&x);
        let heard = x.iter().filter(|v| **v > -40.0).count();
        assert!(heard > 290, "only {heard} ms of the blast are in the recording");
        worst = worst.max(ms);
        top = top.max(peak);
    }
    println!("12 programs that blast from their first sample: above the cap for {worst} ms at most, highest point {top:.1} dB");
    assert_eq!(worst, 0);
    let log = e.stop();
    assert!(log.contains("FirstSound"), "{log}");
}
/// The fox has to know at once, also about a program nobody has heard before.
#[test]
#[ignore = "plays to the silent output"]
fn c_a_catch_is_told_at_once() {
    use windows::{Win32::Media::Audio::Endpoints::IAudioMeterInformation, core::Interface};
    let _a = beside();
    let mut e = Engine::beside("told", "{}");
    e.tell("every 0.01");
    let mut slow = vec![];
    // Brand-new programs, then a quiet one that blasts, first out of silence and then in the middle of a sound.
    for (name, score) in [
        ("loudlane-ad", "silence:1s+blast:400ms+silence:2s"),
        ("loudlane-ad2", "silence:1s+music:2s:-6lufs:by=0"),
        ("loudlane-ad3", "blast:400ms+silence:2s"),
        ("loudlane-ad4", "noise:4s:-28db+silence:1s+blast:300ms+silence:2s"),
        ("loudlane-ad5", "noise:4s:-28db+blast:300ms+silence:2s"),
    ] {
        let mut p = pretend(name, &[score]);
        let m: IAudioMeterInformation = session(p.pid()).ctl.cast().unwrap();
        let t = std::time::Instant::now();
        while unsafe { m.GetPeakValue() }.unwrap_or(0.0) < 0.3 {
            assert!(t.elapsed().as_secs() < 9);
            nap(1);
        }
        let t = std::time::Instant::now();
        while e.program(name)["caught"].is_null() && t.elapsed().as_millis() < 1500 {
            nap(1);
        }
        let ms = t.elapsed().as_millis();
        println!("{name}: in the view {ms} ms after its blast began");
        slow.push(ms);
        p.wait();
    }
    // What plays as always isn't a catch.
    let n = e.view()["caught"].as_u64().unwrap();
    let mut p = pretend("loudlane-normal", &["music:8s:-24lufs:by=0+silence:1500ms+music:4s:-24lufs:by=0"]);
    p.wait();
    let more = e.view()["caught"].as_u64().unwrap() - n;
    let log = e.stop();
    println!("{}", log.lines().filter(|l| l.contains("caught")).collect::<Vec<_>>().join("\n"));
    assert_eq!((n, more), (5, 0));
    // A full processor slows down the looking, too.
    assert!(slow.iter().all(|s| *s < 180) && slow.iter().sum::<u128>() < 500, "{slow:?}");
}
/// "Keep this list" is off: what's in it is gone, also from the disk, and nothing new gets in.
#[test]
#[ignore = "plays to the silent output"]
fn c_the_list_can_be_switched_off() {
    let _a = beside();
    let mut e = Engine::beside("list", "{}");
    let blast = |e: &Engine, n: u32| {
        let mut p = pretend(&format!("loudlane-list{n}"), &["blast:400ms+silence:600ms"]);
        p.wait();
        nap(300);
        (e.view()["caught"].as_u64().unwrap(), e.events("Caught(Caught { at"))
    };
    let on = blast(&e, 1);
    e.tell(r#"set {"loud":{"remember_caught":false}}"#);
    nap(700);
    let cleared = e.view()["caught"].as_u64().unwrap();
    let off = blast(&e, 2);
    let disk = std::fs::read_to_string(e.dir.join("learned.json")).unwrap_or_default();
    println!("(in the list, told): {on:?}, switched off {cleared}, then {off:?}");
    assert_eq!((on, cleared, off), ((1, 1), 0, (0, 2)));
    e.stop();
    let after = std::fs::read_to_string(folder_of("list").join("learned.json")).unwrap();
    assert!(!disk.contains("FirstSound") && !after.contains("FirstSound"), "{after}");
}
/// Somebody we leave alone blasts while music plays. The music must not be cut for it.
#[test]
#[ignore = "plays to the silent output"]
fn c_a_blast_of_somebody_else() {
    let _a = beside();
    let e = Engine::beside("else", r#"{"programs":{"loudlane-free.exe":{"exempt":true}}}"#);
    let mut m = pretend("loudlane-song", &["noise:16s:-14lufs"]);
    let s = session(m.pid());
    nap(6000);
    let mut free = pretend("loudlane-free", &["silence:300ms+blast:300ms:-1db+silence:700ms+blast:300ms:-1db+silence:700ms+blast:300ms:-1db+silence:500ms"]);
    let (mut lo, mut hi) = (9f32, 0f32);
    while free.child.try_wait().unwrap().is_none() {
        lo = lo.min(s.get());
        hi = hi.max(s.get());
        std::thread::sleep(std::time::Duration::from_micros(500));
    }
    println!("while somebody else blasts three times the slider of the music is between {lo:.3} and {hi:.3}");
    assert!(lo / hi > 0.9);
    m.end();
    e.stop();
}
/// Some games show nothing on their own meter while spatial sound is on. Then what comes out of the output has to do. The test
/// folder makes our meters of the game blind, everything else is real.
#[test]
#[ignore = "plays to the silent output"]
fn c_a_game_that_hides_its_level() {
    let _a = alone();
    let dir = folder("hides");
    std::fs::write(dir.join("spatial.txt"), "").unwrap();
    // A quiet game that we know, so its slider is all the way up and the guard has to cut.
    let known = format!(r#"{{"programs":{{"loudlane-atmos.exe":{{"lufs":-40.0,"seconds":100.0,"day":{}}}}}}}"#, loud::memory::today());
    std::fs::write(dir.join("learned.json"), known).unwrap();
    let e = Engine::again(dir, r#"{"programs":{"loudlane-atmos.exe":{"game":true}}}"#);
    let x = played("loudlane-atmos", &["noise:6s:-30db+blast:300ms:-1db+noise:4s:-30db+blast:300ms:-1db+noise:2s:-30db"]);
    let g = x.gains(4.0, 5.9);
    let quiet = g.iter().map(|g| g.1).sum::<f32>() / g.len() as f32;
    let (first, second) = (x.over(5.99, 6.3, CAP + 4.0), x.over(10.29, 10.6, CAP + 4.0));
    let v = e.view();
    println!("slider in the quiet part {quiet:.1} dB; blasts above the cap for {} and {} ms, highest points {:.1} and {:.1} dB; {} {}", first.0, second.0, first.1, second.1, v["notices"], e.program("loudlane-atmos"));
    assert!(quiet > -1.0 && first.0 <= 12 && second.0 <= 12);
    assert!(v["notices"].to_string().contains("SpatialSound"));
    let log = e.stop();
    assert!(log.contains("Caught"), "{log}");
}
/// Whoever starts the app while music plays must not read that something was caught.
#[test]
#[ignore = "plays to the silent output"]
fn c_programs_that_played_before_us_are_no_catch() {
    let _a = beside();
    let mut p = [pretend("spotify-loudlane", &["music:40s:-9lufs:part=5s"]), pretend("loudlane-before", &["speech:40s:-12lufs"]), pretend("loudlane-before2", &["tone:40s:-6lufs"])];
    p.iter().for_each(|p| drop(session(p.pid())));
    nap(1500);
    for _ in 0..4 {
        let e = Engine::beside("before", "{}");
        nap(3500);
        let (n, log) = (e.view()["caught"].as_u64().unwrap(), e.stop());
        println!("{n} catches");
        assert_eq!(n, 0, "{log}");
    }
    p.iter_mut().for_each(|p| p.end());
}
/// A blast that goes on is brought down to the one loudness, not only below the cap.
#[test]
#[ignore = "plays to the silent output"]
fn c_a_long_blast_counts_by_its_loudness() {
    let _a = beside();
    let e = Engine::beside("long", "{}");
    let x = played("loudlane-long", &["speech:12s:-24lufs+music:10s:-6lufs:by=0+speech:10s:-24lufs"]);
    let (ad, back) = (x.loud(12.5, 14.0), x.loud(24.5, 31.0) - (x.source(24.5, 31.0) + 24.0));
    println!("an ad 18 dB louder: {:.1} LUFS in its first half second, {ad:.1} from there on; the speech after it {back:.1}", x.loud(12.0, 12.5));
    assert!(ad < -21.5 && (back + 24.0).abs() < 2.5);
    e.stop();
}

// ---------------------------------------------------------------- what people hate

/// Verse and chorus are 10 dB apart. A music player keeps most of it, and nothing moves while a part lasts. In a browser nobody can tell the
/// first quiet verse from another song, so that one comes up. When the chorus has come back, it's a verse, and then most of it stays there, too.
#[test]
#[ignore = "plays to the silent output"]
fn d_no_pumping_in_music() {
    let _a = beside();
    let e = Engine::beside("music", "{}");
    for (name, keeps) in [("spotify-loudlane", 8.0), ("loudlane-browser", 5.0)] {
        let before = e.events("Caught(Caught { at");
        let x = played(name, &["music:96s:-14lufs:part=16s:by=10"]);
        let mut line = String::new();
        for i in if name == "loudlane-browser" { 2 } else { 1 }..3 {
            let t = i as f32 * 32.0;
            let (v, c) = (x.loud(t + 1.0, t + 15.0), x.loud(t + 17.0, t + 31.0));
            let mut g: Vec<f32> = x.gains(t + 1.0, t + 15.0).iter().map(|g| g.1).collect();
            let (lo, _, hi) = spread(&mut g);
            let mut h: Vec<f32> = x.gains(t + 18.0, t + 31.0).iter().map(|g| g.1).collect();
            let (lo2, _, hi2) = spread(&mut h);
            line += &format!(" verse {v:.1}, chorus {c:.1}: {:.1} of 10 dB left; the slider moves by {:.1} dB in the verse, {:.1} in the chorus.", c - v, hi - lo, hi2 - lo2);
            assert!(c - v > keeps, "{name}: verse {v} chorus {c}");
            let way: Vec<String> = x.gains(t + 18.0, t + 31.0).chunks(10).map(|g| format!("{:.1}", g.iter().map(|g| g.1).sum::<f32>() / g.len() as f32)).collect();
            assert!(hi2 - lo2 < 3.0, "{name}: the slider moves by {} within the chorus: {}", hi2 - lo2, way.join(" "));
        }
        println!("{name}:{line}");
        // In a browser each chorus that comes out of a verse at full level can as well be an ad, and that's told.
        let told = e.events("Caught(Caught { at") - before;
        assert!(told <= if name == "spotify-loudlane" { 0 } else { 3 }, "drums were taken for blasts: {}", e.log());
    }
    e.stop();
}
/// After a shot the next footsteps are as loud as before.
#[test]
#[ignore = "plays to the silent output"]
fn d_footsteps_after_a_shot() {
    let _a = beside();
    let e = Engine::beside("game", r#"{"programs":{"loudlane-game.exe":{"game":true}}}"#);
    let x = played("loudlane-game", &["game:60s:-1db:every=5s"]);
    let mut lost = vec![];
    for i in 4..11 {
        let t = i as f32 * 5.0;
        let mean = |a: f32, b: f32| {
            let g = x.gains(a, b);
            g.iter().map(|g| g.1).sum::<f32>() / g.len().max(1) as f32
        };
        lost.push(mean(t - 2.0, t - 0.1) - mean(t + 0.6, t + 1.2));
    }
    let g: Vec<f32> = x.gains(20.0, 59.0).iter().map(|g| g.1).collect();
    println!("half a second after a shot the steps are quieter by {:?} dB; slider between {:.1} and {:.1}", spread(&mut lost), g.iter().copied().fold(99.0, f32::min), g.iter().copied().fold(-99.0, f32::max));
    assert!(spread(&mut lost).2 < 1.5);
    e.stop();
}
/// Noise in a pause doesn't get louder.
#[test]
#[ignore = "plays to the silent output"]
fn d_noise_in_pauses() {
    let _a = beside();
    let e = Engine::beside("pauses", "{}");
    let x = played("loudlane-pauses", &["speech:12s:-12lufs+noise:3s:-46lufs+speech:4s:-12lufs+noise:12s:-46lufs"]);
    let g = |a: f32, b: f32| {
        let v = x.gains(a, b);
        v.iter().map(|v| v.1).sum::<f32>() / v.len() as f32
    };
    let (speech, short, long) = (g(10.0, 12.0), g(13.0, 15.0), g(26.0, 31.0));
    println!("slider during speech {speech:.1}, in a pause of 3 s {short:.1}, in one of 12 s {long:.1}");
    assert!(short - speech < 1.0 && long - speech < 2.0);
    e.stop();
}

// ---------------------------------------------------------------- everything back

#[test]
#[ignore = "plays to the silent output"]
fn e_sliders_back_after_stop() {
    let _a = beside();
    let mut p = pretend("loudlane-back", &["speech:20s:-10lufs", "noise:20s:-12lufs"]);
    // The person's own values, one of them at 20 % like FC 26 on this PC.
    let all = || sessions(&silent()).into_iter().filter(|s| s.file.contains("loudlane-back")).collect::<Vec<_>>();
    let t = std::time::Instant::now();
    while all().len() < 2 {
        assert!(t.elapsed().as_secs() < 10);
        nap(20);
    }
    let s = all();
    s[0].set(0.2);
    s[1].set(0.9);
    let before: Vec<f32> = s.iter().map(|s| s.get()).collect();
    let mut e = Engine::beside("back", "{}");
    nap(3000);
    let during: Vec<f32> = s.iter().map(|s| s.get()).collect();
    e.tell("mute loudlane on");
    nap(300);
    assert!(s.iter().all(|s| s.muted()));
    let log = e.stop();
    let after: Vec<f32> = s.iter().map(|s| s.get()).collect();
    println!("before {before:?}, with us {during:?}, after stop {after:?}");
    assert_eq!(before, after, "{log}");
    assert!(!s[0].muted() && !s[1].muted());
    p.end();
    let mut p = pretend("loudlane-back", &["silence:2s"]);
    let next = session(p.pid()).get();
    println!("its next start has {next}");
    assert!(before.contains(&next));
    p.end();
    for e in stored("loudlane-back") {
        println!("Windows' memory: {:?}", e.volume);
        assert!(e.volume.is_none_or(|v| before.contains(&v) || v == 1.0));
    }
}
#[test]
#[ignore = "plays to the silent output"]
fn e_sliders_back_after_a_kill() {
    let _a = beside();
    let mut p = pretend("loudlane-kill", &["speech:40s:-10lufs"]);
    let s = session(p.pid());
    s.set(0.8);
    let e = Engine::beside("kill", "{}");
    let dir = e.dir.clone();
    nap(3000);
    let low = s.get();
    e.kill();
    assert_eq!(s.get(), low);
    // The next run knows better than to take the low value for the person's.
    let e = Engine::again(dir.clone(), "{}");
    nap(2000);
    e.stop();
    println!("with us {low}, after a kill, a new start and a stop {}", s.get());
    assert_eq!(s.get(), 0.8);
    // And without a new start: what the uninstaller does.
    let e = Engine::again(dir.clone(), "{}");
    nap(2000);
    e.kill();
    let said = put_back(&dir);
    println!("after a kill `put_back` says: {} and the slider is at {}", said.trim(), s.get());
    assert_eq!(s.get(), 0.8);
    // A value the person set after our end stays.
    let e = Engine::again(dir.clone(), "{}");
    nap(2000);
    e.kill();
    s.set(0.55);
    put_back(&dir);
    assert_eq!(s.get(), 0.55);
    p.end();
}
/// Programs that are open but silent get their sliders back, too, and also after several crashes in a row.
#[test]
#[ignore = "plays to the silent output"]
fn e_silent_programs_get_their_sliders_back() {
    let _a = beside();
    let own = [0.8f32, 1.0, 0.35];
    for (what, score) in [("silent", "speech:3s:-10lufs+stop:60s"), ("playing", "speech:60s:-10lufs")] {
        let mut p: Vec<Pretend> = (0..3).map(|i| pretend(&format!("loudlane-{what}{i}"), &[score])).collect();
        let s: Vec<Sess> = p.iter().map(|p| session(p.pid())).collect();
        s.iter().zip(own).for_each(|(s, v)| s.set(v));
        let all = || s.iter().map(|s| s.get()).collect::<Vec<_>>();
        let e = Engine::beside(what, "{}");
        let dir = e.dir.clone();
        nap(4500);
        let low = all();
        e.kill();
        let said = put_back(&dir);
        println!("{what}: {low:?} with us, after a kill: {:?}, {}", all(), said.trim());
        assert_eq!(all(), own);
        for round in 0..4 {
            let e = Engine::again(dir.clone(), "{}");
            nap(400 + round * 700);
            e.kill();
        }
        let said = put_back(&dir);
        println!("{what}: after four more crashes in a row {:?}, {}", all(), said.trim());
        assert_eq!(all(), own);
        // Killed, begun again, and ended before it has seen anything.
        let e = Engine::again(dir.clone(), "{}");
        nap(1500);
        e.kill();
        assert!(all().iter().zip(own).all(|(s, o)| *s != o));
        ended_at_once(&dir);
        println!("{what}: killed, then an app that lives for a moment: {:?}", all());
        assert_eq!(all(), own);
        // The app runs again: then its sliders are nobody else's business.
        let e = Engine::again(dir.clone(), "{}");
        nap(1500);
        assert!(put_back(&dir).starts_with('0'));
        assert!(all().iter().zip(own).all(|(s, o)| *s != o));
        e.stop();
        assert_eq!(all(), own);
        p.iter_mut().for_each(|p| p.end());
    }
}
/// A short sound of a program we have never seen can be over before we have looked. Its slider goes back all the same.
#[test]
#[ignore = "plays to the silent output"]
fn e_over_before_we_looked() {
    let _a = beside();
    let next = |name: &str| {
        let mut p = pretend(name, &["silence:2s"]);
        let v = session(p.pid()).get();
        p.end();
        v
    };
    for (name, killed) in [("loudlane-short", false), ("loudlane-short2", true)] {
        let mut p = pretend(name, &["silence:2s"]);
        session(p.pid()).set(0.8);
        p.end();
        nap(300);
        let dir = folder("short");
        std::fs::write(dir.join("volume.txt"), "not ours").unwrap();
        std::fs::write(dir.join("slow.txt"), "").unwrap();
        let e = Engine::again(dir.clone(), "{}");
        nap(500);
        let mut p = pretend(name, &["tone:60ms:-1db"]);
        p.wait();
        nap(1500);
        if killed {
            e.kill();
            put_back(&dir);
        } else {
            e.stop();
        }
        let is = next(name);
        println!("over before we looked, then we {}: its next start has {is}", if killed { "were killed" } else { "ended" });
        assert_eq!(is, 0.8);
    }
}
/// Our mute stays ours, also when the program is restarted at once and Windows hands it on.
#[test]
#[ignore = "plays to the silent output"]
fn e_muted_here_and_restarted() {
    let _a = beside();
    let mut p = pretend("loudlane-mute", &["silence:2s"]);
    session(p.pid()).set(0.66);
    p.wait();
    let mut e = Engine::beside("mute", "{}");
    for pause in [0, 700, 0] {
        let mut p = pretend("loudlane-mute", &["speech:30s:-10lufs"]);
        nap(1500);
        e.tell("mute loudlane-mute on");
        nap(500);
        assert!(session(p.pid()).muted());
        p.end();
        nap(pause);
        p = pretend("loudlane-mute", &["speech:30s:-10lufs"]);
        nap(1200);
        println!("restarted after {pause} ms: muted {}", session(p.pid()).muted());
        assert!(session(p.pid()).muted(), "what is muted here stays muted while we run");
        e.tell("mute loudlane-mute off");
        nap(300);
        e.tell("mute loudlane-mute on");
        nap(300);
        p.end();
    }
    let mut p = pretend("loudlane-mute", &["speech:30s:-10lufs"]);
    nap(1200);
    e.stop();
    let s = session(p.pid());
    println!("after our end: muted {}, slider {}", s.muted(), s.get());
    assert!(!s.muted() && s.get() == 0.66);
    p.end();
    let mut p = pretend("loudlane-mute", &["silence:3s"]);
    let s = session(p.pid());
    assert!(!s.muted() && s.get() == 0.66);
    p.end();
}
/// Somebody listens to a program that we leave alone. Our end may make it quieter, but our start must not make it jump up.
#[test]
#[ignore = "plays to the silent output"]
fn e_a_program_left_alone_comes_up_slowly() {
    let _a = alone();
    let set = r#"{"programs":{"loudlane-free.exe":{"exempt":true}}}"#;
    let v = volume(&silent());
    v.set(0.8);
    let mut free = pretend("loudlane-free", &["noise:60s:-14lufs"]);
    // Open, heard before, and silent when we leave.
    let mut q = pretend("loudlane-quiet", &["noise:3s:-10lufs+silence:60s"]);
    let e = Engine::with("free", set);
    let dir = e.dir.clone();
    nap(6500);
    e.stop();
    let down = v.get();
    // How far it goes up within a tenth of a second, at most.
    let watch = |ms: u128| {
        let (t, mut all) = (std::time::Instant::now(), vec![]);
        while t.elapsed().as_millis() < ms {
            all.push((t.elapsed().as_secs_f32(), v.db()));
            nap(5);
        }
        all.iter().map(|a| all.iter().filter(|b| b.0 >= a.0 && b.0 < a.0 + 0.1).fold(0f32, |m, b| m.max(b.1 - a.1))).fold(0.0, f32::max)
    };
    let e = Engine::again(dir.clone(), set);
    let most = watch(3500);
    println!("down to {:.0} %, back to {:.0} %, by {most:.1} dB in a tenth of a second at most", down * 100.0, v.get() * 100.0);
    assert!(down < 0.5 && (v.get() - 0.8).abs() < 0.005 && most < 3.0);
    // A hand on the volume while it comes up wins.
    e.stop();
    let e = Engine::again(dir.clone(), set);
    std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
    let t = std::time::Instant::now();
    while v.get() < down + 0.05 && t.elapsed().as_secs() < 5 {
        nap(5);
    }
    v.set(0.35);
    nap(2500);
    println!("moved to 35 % on the way up: {:.0} %", v.get() * 100.0);
    assert!((v.get() - 0.35).abs() < 0.005);
    e.stop();
    free.end();
    q.end();
}
/// Hush and other things that are over in a moment must not stay in the volume of the output.
#[test]
#[ignore = "plays to the silent output"]
fn e_leaving_during_hush() {
    let _a = alone();
    let v = volume(&silent());
    let mut p = pretend("loudlane-shh", &["noise:80s:-10lufs"]);
    let s = session(p.pid());
    let mut ends = vec![];
    for (name, before) in [("nothing", ""), ("hush", "hush on"), ("lower", "lower loudlane 20"), ("killed", "hush on")] {
        v.set(0.8);
        let mut e = Engine::new("shh");
        let dir = e.dir.clone();
        nap(3000);
        e.tell(before);
        nap(700);
        let low = s.get();
        if name == "killed" {
            e.kill();
            put_back(&dir);
        } else {
            e.stop();
        }
        println!("{name}: slider at {low:.4}, afterwards {:.2} and the output at {:.0} %", s.get(), v.get() * 100.0);
        assert_eq!(s.get(), 1.0);
        ends.push(v.get());
    }
    assert!(ends.iter().all(|x| (x - ends[0]).abs() < 0.03 && *x > 0.2), "{ends:?}");
    p.end();
}
/// Browsers, Discord and Spotify restart themselves after an update, some of them before the old process is gone. Windows then
/// hands our value to the new one, and that must never be taken for the person's.
#[test]
#[ignore = "plays to the silent output"]
fn e_quick_restarts() {
    let _a = beside();
    let mut p = pretend("loudlane-quick", &["speech:60s:-10lufs"]);
    session(p.pid()).set(0.8);
    let e = Engine::beside("quick", "{}");
    let mut born = vec![];
    for i in 0..14 {
        nap([900, 2500, 6500, 1200][i % 4]);
        if i % 2 == 0 {
            p.end();
            p = pretend("loudlane-quick", &["speech:60s:-10lufs"]);
        } else {
            let new = pretend("loudlane-quick", &["speech:60s:-10lufs"]);
            session(new.pid());
            nap(300);
            p.end();
            p = new;
        }
        born.push(session(p.pid()).get());
    }
    nap(1500);
    let low = session(p.pid()).get();
    e.stop();
    println!("14 restarts, born with {born:.2?}; with us {low:.2}, after our end {}", session(p.pid()).get());
    assert_eq!(session(p.pid()).get(), 0.8);
    p.end();
    let mut p = pretend("loudlane-quick", &["silence:3s"]);
    assert_eq!(session(p.pid()).get(), 0.8);
    p.end();
}
/// A program that ends before us, and one that ends in the moment nobody is there.
#[test]
#[ignore = "plays to the silent output"]
fn e_sliders_back_when_the_program_ends_first() {
    let _a = beside();
    let e = Engine::beside("first", "{}");
    let dir = e.dir.clone();
    let mut p = pretend("loudlane-first", &["speech:20s:-8lufs"]);
    session(p.pid()).set(0.7);
    nap(300);
    let mut p2 = pretend("loudlane-first2", &["speech:20s:-8lufs"]);
    nap(7000);
    let low = session(p2.pid()).get();
    p.end();
    p2.end();
    nap(300);
    let mut p2 = pretend("loudlane-first2", &["silence:9s"]);
    // Our newborn rule may already have it in hand, so ask after our end.
    nap(200);
    e.stop();
    let now = session(p2.pid()).get();
    println!("ended at {low}, started again and we are gone: {now}");
    assert_eq!(now, 1.0);
    p2.end();
    // Killed while it runs, and it ends before anybody comes back.
    let e = Engine::again(dir.clone(), "{}");
    let mut p = pretend("loudlane-first3", &["speech:20s:-8lufs"]);
    nap(3000);
    let low = session(p.pid()).get();
    e.kill();
    p.end();
    let mut p = pretend("loudlane-first3", &["speech:20s:-8lufs"]);
    println!("killed, then it ended at {low}: its next start has {}", session(p.pid()).get());
    let e = Engine::again(dir, "{}");
    nap(1500);
    e.stop();
    println!("after our next run: {}", session(p.pid()).get());
    assert_eq!(session(p.pid()).get(), 1.0);
    p.end();
}
/// The registry never keeps anything of ours, so a restart of the PC finds the person's own values.
#[test]
#[ignore = "plays to the silent output"]
fn e_the_registry_keeps_the_person_s_value() {
    let _a = beside();
    let e = Engine::beside("registry", "{}");
    let mut p = pretend("loudlane-registry", &["tone:30s:-8lufs"]);
    nap(13_000);
    let low = session(p.pid()).get();
    let r: Vec<_> = stored("loudlane-registry").iter().map(|e| e.volume).collect();
    println!("slider at {low}, registry says {r:?}");
    assert!(low < 0.5 && r.iter().all(|v| v.is_none_or(|v| v == 1.0)));
    e.kill();
    p.end();
}
/// Everything comes back at once, and it doesn't get louder in anybody's ears.
#[test]
#[ignore = "plays to the silent output"]
fn e_no_jump_when_we_leave() {
    let _a = alone();
    let mut p = pretend("loudlane-leave", &["noise:14s:-10lufs"]);
    let e = Engine::new("leave");
    nap(5000);
    let (s, v) = (session(p.pid()), volume(&silent()));
    // What reaches the ear is the slider and the volume of the output together.
    let ear = || loud::meter::to_db(s.get()) + v.db();
    let (before, with) = (ear(), v.get());
    let done = Arc::new(AtomicBool::new(false));
    let d = done.clone();
    let (ready, wait) = std::sync::mpsc::channel();
    let look = std::thread::spawn(move || {
        base::win::com();
        let (s, v, mut top) = (session(s.pid), volume(&silent()), -99f32);
        let _ = ready.send(());
        while !d.load(Relaxed) {
            // The volume first: it goes down before the slider comes up.
            let a = v.db();
            top = top.max(a + loud::meter::to_db(s.get()));
        }
        top
    });
    wait.recv().unwrap();
    e.stop();
    done.store(true, Relaxed);
    let top = look.join().unwrap();
    let s = session(p.pid());
    let after = loud::meter::to_db(s.get()) + v.db();
    println!("output from {:.0} % to {:.0} %, slider at {:.2}. At the ear {before:.1} dB before, {after:.1} after, never above {top:.1}", with * 100.0, v.get() * 100.0, s.get());
    assert!((after - before).abs() < 1.0 && top < before + 1.0 && s.get() == 1.0);
    p.end();
}
/// The highest that reaches the ear while something is done: the slider and the volume of the output together, in dB.
fn at_the_ear(pid: u32, during: impl FnOnce()) -> f32 {
    let done = Arc::new(AtomicBool::new(false));
    let d = done.clone();
    let (ready, wait) = std::sync::mpsc::channel();
    let look = std::thread::spawn(move || {
        base::win::com();
        let (s, v, mut top) = (session(pid), volume(&silent()), -99f32);
        let _ = ready.send(());
        while !d.load(Relaxed) {
            // The volume first: it goes down before the slider comes up.
            let a = v.db();
            top = top.max(a + loud::meter::to_db(s.get()));
        }
        top
    });
    wait.recv().unwrap();
    during();
    done.store(true, Relaxed);
    look.join().unwrap()
}
/// No switch in the settings may make everything louder at once.
#[test]
#[ignore = "plays to the silent output"]
fn e_switches_do_not_make_it_louder() {
    let _a = alone();
    let v = volume(&silent());
    v.set(0.8);
    let mut p = pretend("loudlane-switches", &["noise:60s:-10lufs"]);
    let mut e = Engine::new("switches");
    nap(6000);
    let (pid, s) = (p.pid(), session(p.pid()));
    let ear = || loud::meter::to_db(s.get()) + v.db();
    let start = (ear(), v.get());
    // Each switch, and then the way back. After both everything is as it was.
    for (name, on, off) in [
        ("evening out", r#"{"loud":{"even":false}}"#, r#"{"loud":{"even":true}}"#),
        ("room for quiet programs", r#"{"loud":{"target":-16}}"#, r#"{"loud":{"target":-24}}"#),
        ("room for quiet programs", r#"{"loud":{"target":-30}}"#, r#"{"loud":{"target":-24}}"#),
        ("the guard and evening out", r#"{"loud":{"even":false,"guard":false}}"#, r#"{"loud":{"even":true,"guard":true}}"#),
    ] {
        let before = ear();
        let top = at_the_ear(pid, || {
            e.tell(&format!("set {on}"));
            nap(2500);
        });
        let (there, slider) = (ear(), s.get());
        let back = at_the_ear(pid, || {
            e.tell(&format!("set {off}"));
            nap(3000);
        });
        println!("{name}: {before:.1} dB at the ear before, {there:.1} after it (slider {slider:.2}), never above {top:.1}; and back again {:.1}, never above {back:.1}", ear());
        assert!(top < before + 1.0 && back < before + 1.0, "it jumped");
        assert!((there - before).abs() < 2.0 && (ear() - before).abs() < 1.6);
    }
    println!("the output at the start {:.0} %, now {:.0} %", start.1 * 100.0, v.get() * 100.0);
    assert!((v.get() - start.1).abs() < 0.02);
    e.stop();
    p.end();
}
/// Killed while programs are open but silent: whoever cleans up must not make their next sound louder than it was with us.
#[test]
#[ignore = "plays to the silent output"]
fn e_killed_in_silence() {
    let _a = alone();
    let v = volume(&silent());
    v.set(0.8);
    let mut p = pretend("loudlane-open", &["noise:5s:-10lufs+silence:40s"]);
    let e = Engine::new("open");
    let dir = e.dir.clone();
    nap(4000);
    let s = session(p.pid());
    let with = loud::meter::to_db(s.get()) + v.db();
    nap(3500);
    e.kill();
    put_back(&dir);
    let after = loud::meter::to_db(s.get()) + v.db();
    println!("its sound was at {with:.1} dB at the ear with us; killed in silence and cleaned up its next one would be at {after:.1} (slider {:.2}, output {:.0} %)", s.get(), v.get() * 100.0);
    assert!(s.get() == 1.0 && after < with + 1.5);
    p.end();
}
/// "Leave it alone" also counts for a program that starts after us, and for its very first start.
#[test]
#[ignore = "plays to the silent output"]
fn f_left_alone_from_its_first_start() {
    let _a = beside();
    let e = Engine::beside("alone", r#"{"programs":{"loudlane-free1.exe":{"exempt":true},"loudlane-free2.exe":{"exempt":true}}}"#);
    for (name, own) in [("loudlane-free1", 1.0f32), ("loudlane-free2", 0.62)] {
        let mut p = pretend(name, &["silence:1500ms+noise:3s:-10lufs"]);
        let s = session(p.pid());
        if own < 1.0 {
            nap(400);
            s.set(own);
        }
        nap(1200);
        let there = s.get();
        p.end();
        let mut p = pretend(name, &["noise:2s:-10lufs"]);
        let s = session(p.pid());
        nap(500);
        println!("{name}: {there} at its first start, {} at its next one", s.get());
        assert!((there - own).abs() < 0.002 && (s.get() - own).abs() < 0.002, "{}", e.log());
        p.end();
    }
    e.stop();
}
/// Whatever is decided while a program is paused counts from the first sample when it goes on.
#[test]
#[ignore = "plays to the silent output"]
fn h_decided_while_it_was_silent() {
    let _a = beside();
    let mut e = Engine::beside("paused", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let mut p = pretend("loudlane-paused", &["noise:4s:-10lufs+stop:60s"]);
    nap(6500);
    let s = session(p.pid());
    let low = s.get();
    // It sets itself to full in its pause, as some players do.
    s.set(1.0);
    nap(600);
    let itself = s.get();
    e.tell("rest");
    nap(500);
    let rest = s.get();
    e.tell("resume");
    nap(600);
    let resumed = s.get();
    e.tell("hush on");
    nap(600);
    let hushed = s.get();
    e.tell("hush off");
    nap(600);
    println!("paused at {low:.2}. It sets itself to 1.0: {itself:.2}. Rest: {rest:.2}, go on: {resumed:.2}. Hush: {hushed:.3}, and off: {:.2}", s.get());
    assert!(itself < 0.4 && rest == 1.0 && resumed < 0.4 && hushed < 0.02 && s.get() < 0.4);
    p.end();
    e.stop();
}
/// A small nudge while a program is lowered for a moment, by voices first or by the sleep timer, is a small nudge.
#[test]
#[ignore = "plays to the silent output"]
fn f_nudged_while_lowered() {
    let _a = beside();
    let mut e = Engine::beside("nudge", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let mut p = pretend("loudlane-nudge", &["noise:60s:-12lufs"]);
    let s = session(p.pid());
    let db = || loud::meter::to_db(s.get());
    nap(12_000);
    let normal = db();
    e.tell("lower loudlane-nudge 12");
    nap(1000);
    let lowered = db();
    std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
    s.set(loud::meter::from_db(lowered + 2.0));
    nap(1500);
    let nudged = db();
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    e.tell("lower loudlane-nudge off");
    nap(1500);
    println!("normally {normal:.1} dB, lowered {lowered:.1}, 2 dB up by hand {nudged:.1}, and not lowered any more {:.1}; offset {}", db(), e.program("loudlane-nudge")["offset"]);
    assert!((lowered - normal + 12.0).abs() < 0.5 && (nudged - lowered - 2.0).abs() < 0.5 && (db() - normal - 2.0).abs() < 0.8);
    e.stop();
    p.end();
}
/// We end in the middle of a sentence. The voice program gives back what it has noted, and that's our value. Whoever cleans up after
/// us knows that it has to come once more, and then it's the person's again. The same when we were killed.
#[test]
#[ignore = "plays to the silent output"]
fn e_quit_in_the_middle_of_a_sentence() {
    let _a = beside();
    for killed in [false, true] {
        let mut p = pretend("loudlane-talk", &["silence:2s"]);
        session(p.pid()).set(0.9);
        p.end();
        nap(300);
        let e = Engine::beside("talk", "{}");
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let dir = e.dir.clone();
        let mut p = pretend("loudlane-talk", &["noise:40s:-10lufs"]);
        nap(4000);
        let s = session(p.pid());
        let noted = s.get();
        s.set(noted * 0.25);
        nap(700);
        if killed {
            e.kill();
        } else {
            e.stop();
        }
        put_back(&dir);
        let (there, more) = (s.get(), still_held(&dir));
        s.set(noted);
        nap(100);
        put_back(&dir);
        println!("{} in the middle of a sentence: {there:.3} where the voice program holds it ({noted:.3} noted), come again: {more}; after it has let go {}, come again: {}", if killed { "killed" } else { "quit" }, s.get(), still_held(&dir));
        assert!((there / (noted * 0.25) - 1.0).abs() < 0.01 && more && s.get() == 0.9 && !still_held(&dir));
        p.end();
    }
}
/// We are ended by force in the middle of a sentence and started again, and the voice program lets go soon after that. It puts back a place
/// of our last life, and that's lower than where we have brought the slider by then.
#[test]
#[ignore = "plays to the silent output"]
fn e_killed_and_started_in_a_sentence() {
    let _a = beside();
    for wait in [300u64, 600, 1500, 3000] {
        let mut p = pretend("loudlane-again", &["silence:2s"]);
        session(p.pid()).set(0.9);
        p.end();
        nap(300);
        let e = Engine::beside("again", "{}");
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let mut p = pretend("loudlane-again", &["noise:40s:-10lufs"]);
        nap(4000);
        let s = session(p.pid());
        let ours = s.get();
        s.set(ours * 0.25);
        nap(700);
        let dir = e.dir.clone();
        e.kill();
        nap(300);
        let e = Engine::again(dir.clone(), "{}");
        nap(wait);
        let there = s.get();
        s.set(ours);
        nap(2500);
        let with = s.get();
        e.stop();
        println!("let go {wait} ms after the new start: from {there:.3} to {ours:.3}, 2.5 s later {with:.3}, after our end {}, come again: {}", s.get(), still_held(&dir));
        assert!((with / ours - 1.0).abs() < 0.12 && s.get() == 0.9 && !still_held(&dir));
        p.end();
        nap(2500);
    }
}
/// A rest that begins in the middle of a sentence, or the program is left alone from then on. When the voice program gives back our
/// place, the person's own is meant. Afterwards everything goes on as usual.
#[test]
#[ignore = "plays to the silent output"]
fn e_resting_in_the_middle_of_a_sentence() {
    let _a = beside();
    let (free, not) = (r#"set {"programs":{"loudlane-pause.exe":{"exempt":true}}}"#, r#"set {"programs":{"loudlane-pause.exe":{"exempt":false}}}"#);
    for (stop, go) in [("rest", "resume"), (free, not)] {
        let mut p = pretend("loudlane-pause", &["silence:2s"]);
        session(p.pid()).set(0.8);
        p.end();
        nap(300);
        let mut e = Engine::beside("pause", "{}");
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let mut p = pretend("loudlane-pause", &["noise:40s:-10lufs"]);
        nap(4000);
        let s = session(p.pid());
        let ours = s.get();
        s.set(ours * 0.25);
        nap(700);
        e.tell(stop);
        nap(700);
        let there = s.get();
        s.set(ours);
        nap(400);
        let rests = s.get();
        e.tell(go);
        nap(2500);
        let again = s.get();
        e.stop();
        println!("{}: held at {there:.3} (ours {ours:.3}), let go, and it stands at {rests}; afterwards {again:.3}, after our end {}", stop.split(' ').next().unwrap(), s.get());
        assert!((there / (ours * 0.25) - 1.0).abs() < 0.01 && rests == 0.8 && (again / ours - 1.0).abs() < 0.12 && s.get() == 0.8);
        p.end();
    }
}
/// We begin in the middle of a sentence. When the voice program lets go, at once or in small steps, that's where the program was
/// before, and no wish of the person who is busy in it. After our end it stands there again.
#[test]
#[ignore = "plays to the silent output"]
fn e_begun_in_the_middle_of_a_sentence() {
    let _a = beside();
    for (busy, steps) in [(true, 40u32), (false, 40), (true, 1), (false, 1)] {
        let mut p = pretend("loudlane-early", &["noise:40s:-20lufs"]);
        nap(500);
        let s = session(p.pid());
        s.set(0.18);
        nap(300);
        let dir = folder("early");
        std::fs::write(dir.join("volume.txt"), "not ours").unwrap();
        std::fs::write(dir.join("hand.txt"), if busy { "mouse itself idle=0" } else { "idle=99" }).unwrap();
        let e = Engine::again(dir, "{}");
        nap(2500);
        let with = s.get();
        for k in 1..=steps {
            s.set(0.18 + (0.9 - 0.18) * k as f32 / steps as f32);
            nap(if steps > 1 { 25 } else { 1 });
        }
        nap(2500);
        let (now, wishes) = (s.get(), e.events("Offset"));
        e.stop();
        println!("begun while it was held at 0.18{}, let go in {steps} steps to 0.9: {with:.2} before, {now:.2} afterwards, {wishes} wishes, after our end {}", if busy { ", the person busy in it" } else { "" }, s.get());
        assert!(wishes == 0 && (s.get() - 0.9).abs() < 1e-4);
        p.end();
        nap(2500);
    }
}
/// "Start over" forgets every program and channel, also on the disk, and nothing gets louder by it. And the app hears by how much
/// the output went down at the end.
#[test]
#[ignore = "plays to the silent output"]
fn e_start_over() {
    let _a = alone();
    volume(&silent()).set(0.8);
    let mut e = Engine::new("over");
    let mut p = pretend("loudlane-over", &["noise:60s:-8lufs"]);
    nap(800);
    e.tell("title loudlane-over.exe 5");
    nap(29_000);
    let on_disk = |e: &Engine| std::fs::read_to_string(e.dir.join("learned.json")).unwrap_or_default();
    let (pid, before) = (p.pid(), loud::meter::to_db(session(p.pid()).get()));
    let top = at_the_ear(pid, || {
        e.tell("forgetall");
        nap(1500);
    }) - volume(&silent()).db();
    let text = on_disk(&e);
    println!("slider {before:.1} dB before, never above {top:.1} while everything is forgotten; on the disk: {text}");
    // The list of loud moments has a command of its own.
    let there: serde_json::Value = serde_json::from_str(&text).unwrap();
    let empty = |k: &str| there[k].as_object().is_some_and(|o| o.is_empty());
    assert!(top < before + 3.0 && empty("programs") && empty("channels") && empty("days"));
    let down = volume(&silent()).db();
    let log = e.stop();
    let down = down - volume(&silent()).db();
    println!("the output went down by {down:.1} dB at the end");
    let said = log.lines().find(|l| l.contains("HandedBack")).unwrap_or("nothing").to_string();
    let n: f32 = said.split("down: ").nth(1).and_then(|x| x.split([' ', '}', ')']).next()?.parse().ok()).unwrap_or(0.0);
    assert!(down > 5.0 && (n - down).abs() < 0.5, "told: {said}");
    p.end();
}
/// Hush, and the person pulls one program up in Windows' mixer because they want to hear it. It stays there until Hush is over, and
/// then everything is as before.
#[test]
#[ignore = "plays to the silent output"]
fn f_pulled_up_during_hush() {
    let _a = beside();
    let mut e = Engine::beside("pulled", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let mut p = [pretend("loudlane-one", &["noise:60s:-14lufs"]), pretend("loudlane-two", &["noise:60s:-14lufs"])];
    let s: Vec<Sess> = p.iter().map(|p| session(p.pid())).collect();
    nap(12_000);
    let normal = s[0].get();
    e.tell("hush on");
    nap(700);
    std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
    s[0].set(0.5);
    let (mut lo, mut hi) = (9f32, 0f32);
    for _ in 0..150 {
        nap(10);
        lo = lo.min(s[0].get());
        hi = hi.max(s[0].get());
    }
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let other = s[1].get();
    e.tell("hush off");
    let mut top = 0f32;
    for _ in 0..150 {
        nap(10);
        top = top.max(s[0].get());
    }
    let after = [s[0].get(), s[1].get()];
    println!("pulled up to 0.5 during Hush: between {lo:.3} and {hi:.3}, the other at {other:.3}. After Hush {after:.3?} (before {normal:.3}), never above {top:.3}; {} wishes", e.events("Offset"));
    assert!(lo > 0.48 && hi < 0.52 && other < 0.01 && e.events("Offset") == 0);
    assert!((after[0] / normal - 1.0).abs() < 0.12 && top < 0.52);
    e.stop();
    println!("after our end {}", s[0].get());
    assert!((s[0].get() - 0.5).abs() < 1e-5);
    p.iter_mut().for_each(|p| p.end());
}
/// "Leave it alone": the output stays, and the program comes up to its own place by 6 dB a second, so that one can react. A hand on it wins,
/// and when it's taken away again the program goes down at once.
#[test]
#[ignore = "plays to the silent output"]
fn e_leave_it_alone_and_back() {
    let _a = alone();
    let v = volume(&silent());
    for hand in [false, true] {
        let mut e = Engine::new("tried");
        std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
        v.set(0.6);
        nap(300);
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let mut p = pretend("loudlane-tried", &["noise:40s:-10lufs"]);
        let s = session(p.pid());
        nap(8000);
        let before = s.get();
        e.tell(r#"set {"programs":{"loudlane-tried.exe":{"exempt":true}}}"#);
        // The steepest fifth of a second, and how long it takes.
        let (mut past, mut steep, t, mut there) = (std::collections::VecDeque::new(), 0f32, std::time::Instant::now(), 0);
        while t.elapsed().as_millis() < 4000 {
            nap(10);
            if hand && t.elapsed().as_millis() > 900 {
                std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
                s.set(0.45);
                nap(1500);
                break;
            }
            past.push_back((t.elapsed().as_millis(), loud::meter::to_db(s.get())));
            while past.back().unwrap().0 - past[0].0 > 200 {
                let old = past.pop_front().unwrap();
                steep = steep.max(past.back().unwrap().1 - old.1);
            }
            if there == 0 && s.get() == 1.0 {
                there = t.elapsed().as_millis();
            }
        }
        let alone = (s.get(), v.get());
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        e.tell(r#"set {"programs":{"loudlane-tried.exe":{"exempt":false}}}"#);
        nap(2500);
        println!("slider {before:.2}, left alone{} {:.2} after {there} ms, steepest fifth of a second {steep:.1} dB, output {:.2}; and back {:.2}, output {:.2}", if hand { " and put to 0.45 by hand:" } else { "" }, alone.0, alone.1, s.get(), v.get());
        assert!(steep < 1.9 && (alone.1 - 0.6).abs() < 0.01 && (v.get() - 0.6).abs() < 0.01);
        assert!((alone.0 - if hand { 0.45 } else { 1.0 }).abs() < 0.001 && (hand || there > 1500));
        assert!((s.get() / before - 1.0).abs() < 0.1);
        e.stop();
        assert!((s.get() - if hand { 0.45 } else { 1.0 }).abs() < 0.001);
        p.end();
        nap(2500);
    }
}
/// "I have the Windows volume at 100, but it won't go higher than 70 decibels. The quiet video is at 65 because I have the volume at 100, the
/// game which was at 80 is now at 70." Also at 20 %, and for a program nobody knows, from its first tenth of a second on.
#[test]
#[ignore = "plays to the silent output"]
fn g_the_owners_example() {
    let _a = alone();
    let v = volume(&silent());
    for (windows, limit) in [(1.0f32, 70.0f32), (1.0, 60.0), (0.5, 70.0), (0.2, 60.0)] {
        v.set(windows);
        let zero = 110.0 + v.db();
        let score = |by_itself: f32| format!("noise:60s:{:.1}lufs", (by_itself - zero).min(-8.0));
        let loud = (limit + 10.0).min(zero - 8.0);
        let mut e = Engine::new("example");
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let mut a = pretend("loudlane-video", &[&score(limit - 5.0)]);
        let mut b = pretend("loudlane-game", &[&score(loud)]);
        e.tell(&format!("loudness {limit}"));
        nap(12_000);
        let at = |p: &Pretend, by_itself: f32| by_itself + loud::meter::to_db(session(p.pid()).get());
        let (x, y) = (at(&a, limit - 5.0), at(&b, loud));
        let new = played("loudlane-stranger", &[&score(loud).replace("60s", "4s")]);
        let begins: Vec<f32> = (0..8).map(|i| new.loud(i as f32 * 0.1, i as f32 * 0.1 + 0.1) + zero).collect();
        let end = new.loud(2.0, 4.0) + zero;
        let view = &e.view();
        println!("Windows at {:.0} %, limit {limit}: a video that is {:.0} by itself is heard at {x:.1}, a game of {loud:.0} at {y:.1}, a new program at {end:.1}, its first tenths {begins:.0?}; Windows now {:.0} %, the view says {} of {}", windows * 100.0, limit - 5.0, v.get() * 100.0, view["loudness"], view["limit"]);
        assert!((x - (limit - 5.0)).abs() < 1.6 && (y - limit).abs() < 1.6 && (end - limit).abs() < 2.0, "{}", e.log());
        // Three programs play here at once, and then nobody knows exactly how loud the new one is until it has been recorded for a second.
        assert!(begins.iter().all(|x| *x < limit + 4.5) && (v.get() - windows).abs() < 0.001);
        a.end();
        b.end();
        e.stop();
        nap(2500);
    }
    v.set(1.0);
}
/// Windows' volume goes from 50 to 100 % in one jump, past everything the limit was reckoned from. How long is something above it? Down again
/// no slider moves, everything just gets quieter, and up again nothing moves either.
#[test]
#[ignore = "plays to the silent output"]
fn g_windows_jumps_up() {
    let _a = alone();
    let v = volume(&silent());
    let mut e = Engine::new("jumps");
    std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
    let mut p = pretend("loudlane-jumps", &["noise:70s:-10lufs"]);
    let s = session(p.pid());
    let says = |e: &Engine| e.view()["loudness"].as_f64().unwrap();
    nap(5000);
    // The time in ms above `limit`, watched for 400 ms after the volume has moved, and the highest.
    let watch = |to: f32, limit: f32| {
        v.set(to);
        let t = std::time::Instant::now();
        let (mut above, mut last, mut top) = (0.0, 0.0, -99f32);
        while t.elapsed().as_millis() < 400 {
            let x = v.db() + loud::meter::to_db(s.get());
            let now = t.elapsed().as_secs_f64() * 1000.0;
            if x > limit + 0.5 {
                above += now - last;
            }
            (last, top) = (now, top.max(x));
        }
        (above, top - limit)
    };
    let (mut first, mut again) = (vec![], vec![]);
    for _ in 0..12 {
        v.set(0.5);
        nap(150);
        e.tell("loudness 60");
        nap(700);
        let at = v.db() + loud::meter::to_db(s.get());
        let (ms, by) = watch(1.0, at);
        first.push(ms as f32);
        assert!(by < 11.0);
        let high = s.get();
        assert!((v.db() + loud::meter::to_db(high) - at).abs() < 0.6, "{}", e.log());
        // Down and up again.
        v.set(0.5);
        nap(300);
        assert!((s.get() - high).abs() < 0.001 && (says(&e) - 60.0 + 10.5).abs() < 0.5, "slider {high} -> {}, {}", s.get(), says(&e));
        let (ms, _) = watch(1.0, at);
        again.push(ms as f32);
        assert!((s.get() - high).abs() < 0.001);
    }
    println!("from 50 to 100 %: above the limit for {:.1?} ms (least, half of them, most); the second time {:.1?} ms", spread(&mut first), spread(&mut again));
    assert!(spread(&mut first).2 < 25.0 && spread(&mut again).2 < 1.0);
    e.stop();
    p.end();
}
/// With Windows at 100 % a slider can be 60 dB down and more. Is it exact there?
#[test]
#[ignore = "plays to the silent output"]
fn g_far_down_is_exact() {
    let _a = alone();
    volume(&silent()).set(1.0);
    let mut e = Engine::new("deep");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    for limit in [50.0f32, 40.0, 30.0] {
        e.tell(&format!("loudness {limit}"));
        nap(300);
        let x = played("loudlane-deep", &["noise:7s:-10lufs"]);
        // From what was recorded. A loudness meter calls everything below -70 LUFS silence.
        let g = x.gains(4.0, 7.0);
        let heard = 100.0 + g.iter().map(|g| g.1).sum::<f32>() / g.len() as f32;
        println!("limit {limit}: heard at {heard:.1}");
        assert!((heard - limit).abs() < 1.6);
        nap(2500);
    }
    e.stop();
}
/// We are killed with Windows at 100 % and everything far down. Nothing may be louder than before, also when no program is open just then, and
/// at the next start everything is as it was.
#[test]
#[ignore = "plays to the silent output"]
fn e_killed_at_100_percent() {
    let _a = alone();
    let v = volume(&silent());
    for open in [true, false] {
        v.set(1.0);
        let mut e = Engine::new("killed100");
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let mut p = open.then(|| pretend("loudlane-full", &["noise:40s:-10lufs"]));
        e.tell("loudness 60");
        nap(8000);
        let before = p.as_ref().map(|p| loud::meter::to_db(session(p.pid()).get()) + v.db());
        let dir = e.dir.clone();
        e.kill();
        let top = match &p {
            Some(p) => at_the_ear(p.pid(), || {
                put_back(&dir);
                nap(500);
            }),
            None => {
                put_back(&dir);
                -99.0
            }
        };
        let (without, own) = (v.db(), p.as_ref().map(|p| session(p.pid()).get()));
        let e = Engine::again(dir, "{}");
        nap(4000);
        println!("{}: heard at {before:.1?} before and at most {top:.1} after it, slider then {own:?}, Windows {without:.1} dB; after the next start {:.0} %, {}", if open { "a program plays" } else { "nothing is open" }, v.get() * 100.0, e.view()["loudness"]);
        assert!(top < before.unwrap_or(0.0) + 1.0 && own.is_none_or(|o| o == 1.0) && without < -25.0);
        assert!((v.get() - 1.0).abs() < 0.01 && (e.view()["loudness"].as_f64().unwrap() - 60.0).abs() < 0.5, "{}", e.log());
        e.stop();
        p.iter_mut().for_each(|p| p.end());
        nap(2500);
    }
    v.set(1.0);
}
/// A limit comes and goes, and Windows' volume never moves: 61, with a highest level of 55, and 61 again by a decibel a second. Also when we are
/// started again in between.
#[test]
#[ignore = "plays to the silent output"]
fn g_what_was_picked_outlives_a_limit() {
    let _a = alone();
    let id = id(&silent());
    let v = volume(&silent());
    let limit = |to: &str| format!(r#"set {{"outputs":{{"{id}":{{"ceiling":{to}}}}}}}"#);
    let says = |e: &Engine| e.view()["loudness"].as_f64().unwrap();
    for what in ["nothing else", "a new start in between"] {
        v.set(0.8);
        let mut e = Engine::new("picked");
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let mut p = pretend("loudlane-picked", &["noise:60s:-10lufs"]);
        let s = session(p.pid());
        e.tell("loudness 61");
        nap(7000);
        let at = || v.db() + loud::meter::to_db(s.get());
        let before = at();
        e.tell(&limit("55"));
        nap(1500);
        let (held, down) = (says(&e), at() - before);
        if what == "a new start in between" {
            let dir = e.dir.clone();
            e.stop();
            nap(500);
            e = Engine::again(dir, &format!(r#"{{"outputs":{{"{id}":{{"ceiling":55}}}}}}"#));
            nap(4000);
        }
        let low = at() - before;
        e.tell(&limit("null"));
        let (mut top, mut steep, mut past) = (-99f32, 0f32, std::collections::VecDeque::new());
        for _ in 0..90 {
            nap(100);
            let l = at() - before;
            top = top.max(l);
            past.push_back(l);
            if past.len() > 10 {
                steep = steep.max(l - past.pop_front().unwrap());
            }
        }
        println!("{what}: picked 61, held at {held:.1}, that is {down:+.1} dB ({low:+.1} before it goes), then {:.1}, {:+.1} dB, highest {top:+.1}, steepest second {steep:.1} dB; Windows {:.0} %", says(&e), at() - before, v.get() * 100.0);
        assert!((held - 55.0).abs() < 0.4 && (down + 6.0).abs() < 1.0 && steep < 1.6 && top < 0.8, "{}", e.log());
        assert!((says(&e) - 61.0).abs() < 0.4 && (at() - before).abs() < 0.8 && (v.get() - 0.8).abs() < 0.01, "{}", e.log());
        e.stop();
        p.end();
        nap(2500);
    }
    v.set(1.0);
}
/// "Quieter at night" ends by the clock, on a full minute. What was picked comes back by itself.
#[test]
#[ignore = "takes a minute, plays to the silent output"]
fn g_the_night_ends() {
    let _a = alone();
    let m = base::win::minute_of_day();
    // Not in the last seconds of a minute.
    let (from, to) = ((m + 1380) % 1440, (m + 1) % 1440);
    let mut e = Engine::new("night");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let says = |e: &Engine| e.view()["loudness"].as_f64().unwrap();
    e.tell("loudness 61");
    nap(500);
    e.tell(&format!(r#"set {{"loud":{{"night":{{"on":true,"from":{from},"to":{to},"ceiling":55}}}}}}"#));
    nap(1500);
    let night = says(&e);
    let t = std::time::Instant::now();
    while base::win::minute_of_day() == m && t.elapsed().as_secs() < 70 {
        nap(200);
    }
    let end = says(&e);
    nap(9000);
    println!("61 picked, {night:.1} at night, {end:.1} at its end, 9 s later {:.1}; Windows {:.0} %", says(&e), volume(&silent()).get() * 100.0);
    assert!((night - 55.0).abs() < 0.4 && (says(&e) - 61.0).abs() < 0.4 && volume(&silent()).get() == 1.0, "{}", e.log());
    e.stop();
}
/// The volume that went down at our end comes back at our next start, or every restart would make everything quieter.
#[test]
#[ignore = "plays to the silent output"]
fn e_the_volume_comes_back() {
    let _a = alone();
    let v = volume(&silent());
    v.set(0.8);
    let mut p = pretend("loudlane-volume", &["noise:110s:-10lufs"]);
    let s = session(p.pid());
    let mut e = Engine::new("volume");
    let dir = e.dir.clone();
    nap(3000);
    let low = s.get();
    e.tell("rest");
    nap(700);
    println!("with us: slider {low:.2}, output 80 %. Rest: slider {:.2}, output {:.0} %", s.get(), v.get() * 100.0);
    assert!(s.get() == 1.0 && v.get() < 0.5);
    e.tell("resume");
    nap(2700);
    println!("Resume: slider {:.2}, output {:.0} %", s.get(), v.get() * 100.0);
    assert!((v.get() - 0.8).abs() < 0.005 && (s.get() - low).abs() < 0.05);
    for round in 0..3 {
        e.stop();
        let down = v.get();
        e = Engine::again(dir.clone(), "{}");
        nap(2900);
        println!("restart {}: output {:.0} %, then {:.0} %", round + 1, down * 100.0, v.get() * 100.0);
        assert!(down < 0.5 && (v.get() - 0.8).abs() < 0.005);
    }
    // Ended again before it was back.
    e.stop();
    let down = v.get();
    let e = Engine::again(dir.clone(), "{}");
    e.stop();
    assert!((v.get() - down).abs() < 0.005);
    let e = Engine::again(dir.clone(), "{}");
    nap(2900);
    println!("two ends in a row: {:.0} %", v.get() * 100.0);
    assert!((v.get() - 0.8).abs() < 0.005);
    // After a crash that was cleaned up.
    e.kill();
    put_back(&dir);
    let down = v.get();
    let e = Engine::again(dir.clone(), "{}");
    nap(2900);
    println!("killed and cleaned up: {:.0} %, then {:.0} %", down * 100.0, v.get() * 100.0);
    assert!(down < 0.5 && (v.get() - 0.8).abs() < 0.005);
    // The person moved it in between.
    e.stop();
    v.set(0.3);
    let e = Engine::again(dir, "{}");
    nap(2900);
    println!("moved to 30 % in between: {:.0} %", v.get() * 100.0);
    assert!((v.get() - 0.3).abs() < 0.005);
    e.stop();
    p.end();
}

// ---------------------------------------------------------------- the person, and other programs

#[test]
#[ignore = "plays to the silent output"]
fn f_the_hand_wins() {
    let _a = beside();
    let mut e = Engine::beside("hand", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let mut p = pretend("loudlane-hand", &["noise:40s:-14lufs"]);
    nap(4000);
    let s = session(p.pid());
    let ours = s.get();
    // A program moves the slider up: ours comes back.
    s.set(1.0);
    nap(700);
    println!("ours {ours:.3}, a program set 1.0, 0.7 s later {:.3}", s.get());
    assert!((s.get() - ours).abs() < 0.03);
    assert_eq!(e.events("Offset"), 0);
    // The person drags it in Windows' mixer.
    std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
    for v in [0.3, 0.27, 0.24, 0.2, 0.16] {
        s.set(v);
        nap(60);
    }
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    // Until the program is well known it simply stays there, and then the app is told what that means.
    let t = std::time::Instant::now();
    while t.elapsed().as_millis() < 7500 {
        assert!((s.get() - 0.16).abs() < 0.02, "after {} ms it's at {}: {}", t.elapsed().as_millis(), s.get(), e.log());
        nap(20);
    }
    println!("the person set 0.16, 7 s later {:.3}; {}", s.get(), e.program("loudlane-hand")["offset"]);
    assert!(e.events("Offset") >= 1);
    // The settings come back from the app with the offset, and nothing moves.
    let offset = e.program("loudlane-hand")["offset"].as_f64().unwrap();
    e.tell(&format!(r#"set {{"programs":{{"loudlane-hand.exe":{{"offset":{offset}}}}}}}"#));
    nap(1000);
    assert!((s.get() - 0.16).abs() < 0.02);
    // Also after our end, and although we have moved the slider since then.
    e.tell("loudness 70");
    nap(800);
    e.stop();
    println!("after our end {:.3}", s.get());
    assert_eq!(s.get(), 0.16);
    p.end();
}
/// Dragging a slider in Windows' mixer sends many small steps. It has to stay under the mouse all the way, up and down.
#[test]
#[ignore = "plays to the silent output"]
fn f_dragged_by_hand() {
    let _a = beside();
    let e = Engine::beside("drag", "{}");
    let hand = |s: &str| std::fs::write(folder_of("drag").join("hand.txt"), s).unwrap();
    hand("idle=99");
    let mut p = pretend("loudlane-drag", &["noise:40s:-10lufs"]);
    let s = session(p.pid());
    // Once while we hardly know the program, and once when we do.
    for (wait, name) in [(2500, "hardly known"), (12_000, "well known")] {
        nap(wait);
        hand("mouse mixer idle=0");
        let (from, mut off) = (s.get(), vec![]);
        for i in 1..=40 {
            let v = from + (0.75 - from) * i as f32 / 40.0;
            s.set(v);
            nap(15);
            off.push((s.get() / v - 1.0).abs());
        }
        let worst = off.iter().copied().fold(0f32, f32::max);
        let (mut lo, mut hi) = (9f32, 0f32);
        for _ in 0..40 {
            nap(50);
            lo = lo.min(s.get());
            hi = hi.max(s.get());
        }
        println!("{name}: dragged from {from:.2} to 0.75, off by {:.0} % at most on the way; then between {lo:.2} and {hi:.2} for two seconds", worst * 100.0);
        assert!(worst < 0.02, "pulled away from under the hand: {off:?}");
        assert!(lo > 0.65 && hi < 0.86, "{} {}", e.program("loudlane-drag"), e.log());
        for i in 1..=30 {
            s.set(0.75 - 0.6 * i as f32 / 30.0);
            nap(15);
        }
        nap(1500);
        println!("{name}: and down to 0.15: {:.3}", s.get());
        assert!((s.get() / 0.15 - 1.0).abs() < 0.13);
        hand("idle=99");
    }
    e.stop();
    p.end();
}
/// In a rest the sliders belong to the person alone. Wherever they put them, that counts, however many steps it took.
#[test]
#[ignore = "plays to the silent output"]
fn f_moved_during_a_rest() {
    let _a = beside();
    let mut e = Engine::beside("resting", "{}");
    std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
    for (from, moves) in [(0.9, vec![0.7, 0.5, 0.3]), (0.9, vec![0.7, 0.9]), (0.3, vec![0.31, 0.32, 0.33, 0.34, 0.8]), (0.6, vec![])] {
        let mut p = pretend("loudlane-rest", &["noise:20s:-12lufs"]);
        let s = session(p.pid());
        nap(300);
        e.tell("rest");
        nap(400);
        s.set(from);
        nap(300);
        for m in &moves {
            s.set(*m);
            nap(250);
        }
        // Our own mute button works in a rest, too, and is the person's word like the one in Windows' mixer.
        e.tell("mute loudlane-rest on");
        nap(300);
        assert!(s.muted() && e.program("loudlane-rest")["muted"] == true);
        e.tell("mute loudlane-rest off");
        nap(300);
        assert!(!s.muted() && e.program("loudlane-rest")["muted"] == false);
        e.tell("resume");
        nap(1500);
        let with = s.get();
        e.tell("rest");
        nap(500);
        let last = moves.last().copied().unwrap_or(from);
        println!("at {from}, moved to {moves:?} in a rest: with us {with:.3}, and back at {}", s.get());
        assert!(with < 0.35 && s.get() == last);
        e.tell("resume");
        nap(300);
        p.end();
        nap(300);
    }
    e.stop();
}
/// The newest word about a mute counts, here or in Windows' mixer, and the view says what is true now.
#[test]
#[ignore = "plays to the silent output"]
fn f_muted_here_and_there() {
    let _a = beside();
    let mut e = Engine::beside("mutes", "{}");
    std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
    let mut p = pretend("loudlane-both", &["noise:40s:-12lufs"]);
    let s = session(p.pid());
    let there = |m: bool| unsafe { s.vol().SetMute(m, &windows::core::GUID::zeroed()).unwrap() };
    let shown = |e: &Engine| e.program("loudlane-both")["muted"].as_bool().unwrap();
    nap(3500);
    let slider = s.get();
    there(true);
    nap(500);
    println!("muted in Windows' mixer: shown {}", shown(&e));
    assert!(shown(&e) && s.muted());
    e.tell("mute loudlane-both off");
    nap(500);
    assert!(!shown(&e) && !s.muted(), "one click in our panel brings it back");
    e.tell("mute loudlane-both on");
    nap(500);
    assert!(shown(&e) && s.muted());
    there(false);
    nap(500);
    println!("muted here, brought back there: shown {}", shown(&e));
    assert!(!shown(&e) && !s.muted());
    nap(1500);
    assert!(!s.muted(), "we don't mute it again");
    assert!((s.get() - slider).abs() < 0.03 && e.events("Offset") == 0, "a mute is no new loudness: {} {}", s.get(), e.log());
    // Muted there: that's the person's, also after our end.
    there(true);
    nap(500);
    e.stop();
    assert!(s.muted() && s.get() == 1.0);
    there(false);
    p.end();
}
/// A game that starts sets its own slider to 100 %, while the person clicks and types in it. That's no hand, and it's back at once.
#[test]
#[ignore = "plays to the silent output"]
fn f_a_game_sets_itself_to_full() {
    let _a = beside();
    for (name, set) in [("loudlane-full", r#"{"programs":{"loudlane-full.exe":{"game":true}}}"#), ("loudlane-full2", "{}")] {
        let dir = folder("full");
        std::fs::write(dir.join("volume.txt"), "not ours").unwrap();
        std::fs::write(dir.join("learned.json"), format!(r#"{{"programs":{{"{name}.exe":{{"lufs":-10.0,"seconds":100.0,"day":{}}}}}}}"#, loud::memory::today())).unwrap();
        std::fs::write(dir.join("hand.txt"), "mouse itself idle=0").unwrap();
        let e = Engine::again(dir, set);
        let mut p = pretend(name, &["noise:14s:-10lufs"]);
        let s = session(p.pid());
        nap(3000);
        let ours = s.get();
        s.set(1.0);
        let t = std::time::Instant::now();
        let mut back = 9999;
        while t.elapsed().as_millis() < 4000 {
            if s.get() < ours * 1.12 {
                back = back.min(t.elapsed().as_millis());
            } else {
                back = 9999;
            }
            nap(5);
        }
        println!("{name}: ours {ours:.3}, it sets itself to 1.0 while the person clicks in it, and is back after {back} ms at {:.3}", s.get());
        assert!(back < 800, "{}", e.log());
        p.end();
        e.stop();
    }
}
/// A program that is too quiet stands at 100 %. What a hand means there counts from 100 %, and not from a place it can't reach.
#[test]
#[ignore = "plays to the silent output"]
fn f_a_quiet_program_by_hand() {
    let _a = beside();
    for (to, wish) in [(1.0f32, 0.0f32), (0.7, -3.1)] {
        let mut e = Engine::beside("soft", "{}");
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        let mut p = pretend("loudlane-soft", &["noise:30s:-34lufs"]);
        nap(12_000);
        let s = session(p.pid());
        let before = s.get();
        std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
        s.set(0.9);
        nap(40);
        s.set(to);
        nap(1500);
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        e.tell("watch on");
        nap(500);
        let offset = e.program("loudlane-soft")["offset"].as_f64().unwrap() as f32;
        println!("a quiet program at {before:.2}, by hand to {to}: it stands at {:.2}, wish {offset:+.1} dB", s.get());
        assert!(before > 0.99 && (s.get() - to).abs() < 0.02 && (offset - wish).abs() < 0.4, "{}", e.log());
        p.end();
        e.stop();
    }
}
/// Two processes of one program, and a mixer moves both. Both stay there after our end.
#[test]
#[ignore = "plays to the silent output"]
fn f_two_processes_in_one_hand() {
    let _a = beside();
    let e = Engine::beside("both", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let mut p = [pretend("loudlane-twice", &["noise:30s:-12lufs"]), pretend("loudlane-twice", &["noise:30s:-14lufs"])];
    nap(12_000);
    let s: Vec<Sess> = p.iter().map(|p| session(p.pid())).collect();
    std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
    for v in [0.25f32, 0.2] {
        s.iter().for_each(|s| s.set(v));
        nap(60);
    }
    nap(1000);
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    nap(1000);
    let with: Vec<f32> = s.iter().map(|s| s.get()).collect();
    e.stop();
    let after: Vec<f32> = s.iter().map(|s| s.get()).collect();
    println!("both by hand to 0.2: with us {with:.2?}, after our end {after:?}");
    assert!(after.iter().all(|v| (v - 0.2).abs() < 1e-5));
    p.iter_mut().for_each(|p| p.end());
}
/// One move after the other, by hand in Windows' mixer or in the player itself. Each of them stays, and the last one is there after our end.
#[test]
#[ignore = "plays to the silent output"]
fn f_one_move_after_the_other() {
    let _a = beside();
    // Also when the program has only just started and we hardly know it.
    for (who, hand, age) in [("in the mixer", "mouse mixer idle=0", 17_000), ("in the player", "mouse itself idle=0", 17_000), ("in the mixer, just started", "mouse mixer idle=0", 1500)] {
        for steps in [1u64, 6] {
            let e = Engine::beside("moves", "{}");
            std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
            let mut p = pretend("loudlane-moves", &["noise:60s:-11lufs"]);
            let s = session(p.pid());
            nap(age);
            std::fs::write(e.dir.join("hand.txt"), hand).unwrap();
            let mut said = vec![];
            let mut good = true;
            for to in [-24.0f32, -20.0, -10.3, -18.0, -16.0, -3.1, -30.0, -27.0] {
                let from = loud::meter::to_db(s.get());
                for k in 1..=steps {
                    s.set(10f32.powf((from + (to - from) * k as f32 / steps as f32) / 20.0));
                    nap(30);
                }
                nap(if age < 5000 { 3600 } else { 1600 });
                let is = loud::meter::to_db(s.get());
                good &= (is - to).abs() < 0.3;
                said.push(format!("{to}: {is:.1}"));
            }
            e.stop();
            let after = loud::meter::to_db(s.get());
            println!("{who}, {steps} step(s): {}; after our end {after:.1}", said.join(", "));
            assert!(good && (after + 27.0).abs() < 0.1);
            p.end();
        }
    }
}
/// Somebody who pulled a program down to 0 % wants it silent. We leave it there, until it's brought up again.
#[test]
#[ignore = "plays to the silent output"]
fn f_zero_percent_is_a_mute() {
    let _a = beside();
    let mut p = pretend("loudlane-zero", &["silence:2s"]);
    session(p.pid()).set(0.0);
    p.wait();
    let mut e = Engine::beside("zero", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    // Born at 0 %, and with a second sound that begins later.
    let mut p = pretend("loudlane-zero", &["speech:30s:-14lufs"]);
    let s = session(p.pid());
    let mut top = 0f32;
    for _ in 0..300 {
        top = top.max(s.get());
        nap(10);
    }
    println!("at 0 % for 3 s: never above {top}; {}", e.program("loudlane-zero"));
    assert_eq!(top, 0.0);
    assert_eq!(e.program("loudlane-zero")["muted"], true);
    // The person brings it up, and down to 0 again.
    std::fs::write(e.dir.join("hand.txt"), "mouse mixer idle=0").unwrap();
    s.set(0.3);
    nap(2000);
    let up = s.get();
    s.set(0.0);
    nap(2000);
    println!("up to 0.3 by hand: {up:.2}; down to 0 again: {}", s.get());
    assert!((up - 0.3).abs() < 0.05 && s.get() == 0.0);
    // In our panel it's shown as muted, and the button brings it back.
    e.tell("mute loudlane-zero off");
    nap(2500);
    println!("the button for it: {:.2}, {}", s.get(), e.program("loudlane-zero")["muted"]);
    assert!(s.get() > 0.05);
    e.tell("mute loudlane-zero on");
    nap(300);
    s.set(0.0);
    nap(300);
    e.stop();
    assert_eq!(s.get(), 0.0);
    p.end();
}
#[test]
#[ignore = "plays to the silent output"]
fn f_ducking_is_not_fought() {
    let _a = beside();
    let e = Engine::beside("duck", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let (a, b) = (pretend("loudlane-one", &["noise:24s:-14lufs"]), pretend("loudlane-two", &["noise:24s:-12lufs"]));
    nap(4000);
    let (sa, sb) = (session(a.pid()), session(b.pid()));
    let before = (sa.get(), sb.get());
    let mut d = pretend("loudlane-voice", &["silence:14s", "--duck", "1s..7s=0.2"]);
    nap(3000);
    let mut during = vec![];
    for _ in 0..30 {
        during.push((sa.get(), sb.get()));
        nap(100);
    }
    let notices = e.view()["notices"].to_string();
    nap(4000);
    let after = (sa.get(), sb.get());
    println!("before {before:?}, ducked {:?} to {:?}, after {after:?}\n{notices}", during[0], during[29]);
    assert!(during.iter().all(|x| (x.0 - before.0 * 0.2).abs() < 0.01 && (x.1 - before.1 * 0.2).abs() < 0.01), "{during:?}");
    assert!(notices.contains("Ducked"));
    assert!((after.0 / before.0 - 1.0).abs() < 0.2 && (after.1 / before.1 - 1.0).abs() < 0.2);
    assert_eq!(e.view()["notices"].as_array().unwrap().len(), 0);
    assert_eq!(e.events("Offset"), 0);
    d.wait();
    e.stop();
}
/// A call: with every sentence the voice program notes where the others are, turns them down, and puts back what it has noted,
/// at once or in small steps. After any number of sentences everybody is where they were.
#[test]
#[ignore = "plays to the silent output"]
fn f_many_sentences() {
    let _a = beside();
    let e = Engine::beside("sentences", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    let mut p = [pretend("loudlane-game", &["noise:60s:-12lufs"]), pretend("loudlane-song", &["noise:60s:-9lufs"])];
    nap(5000);
    let s: Vec<Sess> = p.iter().map(|p| session(p.pid())).collect();
    let db = |s: &Sess| loud::meter::to_db(s.get());
    let before: Vec<f32> = s.iter().map(db).collect();
    for steps in [1u64, 12, 80] {
        let mut worst = 0f32;
        for i in 0..6u64 {
            let noted: Vec<f32> = s.iter().map(|s| s.get()).collect();
            for k in 1..=steps {
                s.iter().zip(&noted).for_each(|(s, n)| s.set(n * 0.25f32.powf(k as f32 / steps as f32)));
                nap(if steps > 1 { 300 / steps + 8 } else { 1 });
            }
            nap(900 + i * 150);
            let low: Vec<f32> = s.iter().zip(&noted).map(|(s, n)| (s.get() / (n * 0.25) - 1.0).abs()).collect();
            assert!(low.iter().all(|l| *l < 0.02), "it isn't left where the voice program has put it: {low:?} {}", e.log());
            for k in 1..=steps {
                s.iter().zip(&noted).for_each(|(s, n)| s.set(n * 0.25f32.powf(1.0 - k as f32 / steps as f32)));
                nap(if steps > 1 { 300 / steps + 8 } else { 1 });
            }
            // A short breath, and the next sentence begins.
            nap(500);
            let off: Vec<f32> = s.iter().zip(&before).map(|(s, b)| db(s) - b).collect();
            worst = off.iter().fold(worst, |w, o| w.max(o.abs()));
        }
        println!("six sentences in {steps} steps: before {before:.1?} dB, half a second after each one off by {worst:.1} dB at most, at the end {:.1?}", s.iter().map(db).collect::<Vec<_>>());
        assert!(worst < 1.5, "{worst}");
    }
    nap(500);
    assert_eq!(e.events("Offset"), 0, "a voice program is no hand");
    e.stop();
    p.iter_mut().for_each(|p| p.end());
}
/// A blast begins while somebody talks and is still going on when the voice program lets go. It must not come up with the rest.
#[test]
#[ignore = "plays to the silent output"]
fn f_a_blast_when_the_ducking_ends() {
    let _a = beside();
    let e = Engine::beside("held", "{}");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    for slow in [false, true] {
        let mut p = pretend("loudlane-held", &["noise:6s:-30db+blast:6s:-1db"]);
        let mut other = pretend("loudlane-held2", &["noise:12s:-20lufs"]);
        nap(4500);
        let all = [session(p.pid()), session(other.pid())];
        let noted: Vec<f32> = all.iter().map(|s| s.get()).collect();
        all.iter().zip(&noted).for_each(|(s, n)| s.set(n * 0.25));
        nap(3500);
        let blast = all[0].get();
        let mut top = 0f32;
        let look = |top: &mut f32, ms: u128| {
            let t = std::time::Instant::now();
            while t.elapsed().as_millis() < ms {
                *top = top.max(all[0].get());
            }
        };
        let steps = if slow { 60 } else { 1 };
        let mut above = 0.0;
        for k in 1..=steps {
            all.iter().zip(&noted).for_each(|(s, n)| s.set(n * 0.25f32.powf(1.0 - k as f32 / steps as f32)));
            // How long it is above the cap: -10 dBFS for a blast of -1.
            let t = std::time::Instant::now();
            while t.elapsed().as_millis() < 12 {
                if all[0].get() > 0.40 {
                    above += 0.1;
                }
                std::thread::sleep(std::time::Duration::from_micros(100));
            }
        }
        look(&mut top, 1500);
        println!("{}: slider of the blast {blast:.2} while it's held, noted before it {:.2}; after the end above the cap for about {above:.0} ms, later never above {top:.2}", if slow { "slowly" } else { "at once" }, noted[0]);
        assert!(top < 0.40 && above < 12.0 * if slow { 3.0 } else { 1.0 });
        p.end();
        other.end();
        nap(600);
    }
    e.stop();
}
/// The most usual call: a game in front, keys and mouse are busy all the time, and a voice program turns the game down with every
/// sentence. That's no hand: nothing is learned from it, and after our end the game is where the person had it.
#[test]
#[ignore = "plays to the silent output"]
fn f_a_talk_while_playing() {
    let _a = beside();
    let mut p = pretend("loudlane-front", &["silence:2s"]);
    session(p.pid()).set(0.9);
    p.end();
    nap(300);
    let e = Engine::beside("front", "{}");
    std::fs::write(e.dir.join("hand.txt"), "mouse itself idle=0").unwrap();
    let mut p = pretend("loudlane-front", &["noise:60s:-10lufs"]);
    nap(9000);
    let s = session(p.pid());
    let before = s.get();
    let mut off = 0f32;
    for steps in [1u64, 12, 80] {
        for i in 0..4u64 {
            let noted = s.get();
            for k in 1..=steps {
                s.set(noted * 0.25f32.powf(k as f32 / steps as f32));
                nap(if steps > 1 { 300 / steps + 8 } else { 1 });
            }
            nap(700 + i * 200);
            for k in 1..=steps {
                s.set(noted * 0.25f32.powf(1.0 - k as f32 / steps as f32));
                nap(if steps > 1 { 300 / steps + 8 } else { 1 });
            }
            nap(500);
            off = off.max((s.get() / before - 1.0).abs());
        }
    }
    println!("a game in front at {before:.3}, eight sentences: off by {:.1} % at most, {} wishes learned", off * 100.0, e.events("Offset"));
    assert!(off < 0.1 && e.events("Offset") == 0, "{}", e.log());
    // Quit in the middle of the next sentence would leave it at the voice program's place. In a pause it's the person's again.
    e.stop();
    println!("after our end {}", s.get());
    assert_eq!(s.get(), 0.9);
    p.end();
}
/// While somebody talks in a call program the others go down, and come back in the pauses.
#[test]
#[ignore = "plays to the silent output"]
fn f_voices_first() {
    let _a = beside();
    let e = Engine::beside("voices", r#"{"loud":{"voices_first":12},"sound":{"call_programs":["loudlane-call.exe"]}}"#);
    let mut m = pretend("loudlane-song", &["noise:30s:-14lufs"]);
    nap(4000);
    let s = session(m.pid());
    let normal = loud::meter::to_db(s.get());
    let mut c = pretend("loudlane-call", &["silence:2s+speech:6s:-20lufs+silence:4s+noise:9s:-38lufs"]);
    let t = std::time::Instant::now();
    let mut seen = vec![];
    while c.child.try_wait().unwrap().is_none() {
        seen.push((t.elapsed().as_secs_f32(), loud::meter::to_db(s.get()) - normal));
        nap(10);
    }
    let start = seen.iter().find(|x| x.1 < -6.0).expect("nobody went down").0;
    let end = seen.iter().rev().find(|x| x.0 < 11.5 && x.1 < -6.0).unwrap().0;
    let (deep, pause, hum) = (session_low(&seen, start + 0.3, start + 5.0), session_low(&seen, 10.5, 11.8), session_low(&seen, 15.5, 20.5));
    println!("the song goes down by {deep:.1} dB from {start:.2} s to {end:.2} s, the call spoke from 2 to 8 s; {pause:.1} dB in the pause after it, {hum:.1} while a fan runs there");
    assert!((deep + 12.0).abs() < 1.5 && (4.5..9.0).contains(&(end - start)) && pause > -1.5);
    assert!(hum > -1.5, "a hum still holds the song down");
    m.end();
    e.stop();
}
fn session_low(x: &[(f32, f32)], from: f32, to: f32) -> f32 {
    x.iter().filter(|x| x.0 >= from && x.0 <= to).map(|x| x.1).fold(99.0, f32::min)
}
/// A highest level never moves Windows' volume. The programs come down, also when the volume goes up later.
#[test]
#[ignore = "plays to the silent output"]
fn g_the_ceiling_holds() {
    let _a = alone();
    let id = id(&silent());
    let v = volume(&silent());
    v.set(0.6);
    let e = Engine::with("ceiling", &format!(r#"{{"outputs":{{"{id}":{{"ceiling":70}}}}}}"#));
    std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
    let mut p = pretend("loudlane-ceiling", &["noise:30s:-10lufs"]);
    let s = session(p.pid());
    nap(7000);
    let mut said = vec![];
    for to in [0.6f32, 1.0, 0.1, 1.0] {
        v.set(to);
        nap(1500);
        let heard = 100.0 + v.db() + loud::meter::to_db(s.get());
        said.push(format!("Windows at {:.0} %: heard at {heard:.1}, the view says {:.1}", v.get() * 100.0, e.view()["loudness"].as_f64().unwrap()));
        assert!((v.get() - to).abs() < 0.001);
        assert!(heard < 71.6 && (to < 0.5 || heard > 68.4), "{said:?}");
    }
    println!("highest level 70. {}", said.join("; "));
    e.stop();
    p.end();
}
#[test]
#[ignore = "plays to the silent output"]
fn g_headphones_start_gently() {
    let _a = alone();
    let id = id(&silent());
    let v = volume(&silent());
    let half = |v: f32| (v - 0.5).abs() < 0.01;
    // Before the first run is done, during a rest, and for people who only want the half with the headphones, it's the same.
    let off = r#"set {"loud":{"even":false,"guard":false}}"#;
    for (name, first) in [("as usual", "watch off"), ("the first run isn't done", r#"set {"set_up":false}"#), ("evening out and guard off", off), ("a rest", "rest")] {
        v.set(1.0);
        let mut e = Engine::with("gentle", &format!(r#"{{"outputs":{{"{id}":{{"headphones":true}}}}}}"#));
        std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
        e.tell(first);
        nap(200);
        e.tell("arrived");
        nap(100);
        println!("{name}: headphones came at 100 %, now {:.0} %", v.get() * 100.0);
        assert!(half(v.get()), "{}", e.log());
        // Windows puts its own value back, twice.
        for _ in 0..2 {
            nap(300);
            v.set(0.93);
            nap(60);
            assert!(half(v.get()), "{}", v.get());
        }
        // Somebody has asked for less in the meantime. Then it's that.
        e.tell("arrived");
        e.tell("loudness 45");
        nap(200);
        let asked = v.get();
        v.set(0.93);
        nap(60);
        println!("   asked for 45 dB: {:.0} %, Windows puts back 93 %: {:.0} %", asked * 100.0, v.get() * 100.0);
        // Windows' volume only moves for that while nothing of ours is in place.
        assert!((asked < 0.4 || name != "a rest" && !name.contains("off") && half(asked)) && (v.get() - asked).abs() < 0.01, "{}", e.log());
        // The person wins.
        std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
        v.set(0.6);
        nap(500);
        assert!((v.get() - 0.6).abs() < 0.01);
        // Quieter than the limit stays quieter.
        v.set(0.2);
        nap(100);
        e.tell("arrived");
        nap(200);
        assert!((v.get() - 0.2).abs() < 0.01);
        e.stop();
    }
    v.set(1.0);
}
/// One careless answer to "how loud is this voice?" must not switch off the protection, and on headphones the common target isn't raised
/// when Windows' volume is at its end. An answer from before there was a limit counts as none.
#[test]
#[ignore = "plays to the silent output"]
fn g_the_ear_has_limits() {
    let _a = alone();
    let id = id(&silent());
    let v = volume(&silent());
    v.set(1.0);
    let headphones = format!(r#"{{"outputs":{{"{id}":{{"headphones":true}}}}}}"#);
    let dir = folder("ear");
    std::fs::write(dir.join("learned.json"), format!(r#"{{"outputs":{{"{id}":{{"raise":4.8,"correction":-20.8}}}}}}"#)).unwrap();
    let mut e = Engine::again(dir, &headphones);
    nap(500);
    let says = |e: &Engine| e.view()["loudness"].as_f64().unwrap();
    // They had picked 70 by it, and 70 it is.
    println!("an old answer of -20.8 dB, the target raised by 4.8, 100 %: now it says {:.1} dB at {:.0} %", says(&e), v.get() * 100.0);
    assert!((says(&e) - 70.0).abs() < 0.5, "{}", e.log());
    e.tell("loudness 120");
    nap(300);
    let full = says(&e);
    // Headphones end at 85 without being asked.
    assert!((full - 85.0).abs() < 0.3, "{}", e.log());
    e.tell("sounds 60");
    nap(300);
    let ear = says(&e);
    e.tell("loudness 120");
    nap(300);
    let down = v.db();
    println!("a voice at {full:.1} dB sounds like 60: it says {ear:.1}. As loud as it goes: {:.1}, volume {:.0} %", says(&e), v.get() * 100.0);
    // 100 % and nothing raised: 86 by the curve, whatever the panel says now.
    assert!((full - ear - 12.0).abs() < 0.3 && (says(&e) - 74.0).abs() < 0.3 && down > -0.1);
    // The same as speakers. Headphones on a jack often call themselves that, so the ear may do no more, and the target goes up a little.
    e.tell(&format!(r#"set {{"outputs":{{"{id}":{{"headphones":false}}}}}}"#));
    nap(300);
    e.tell("loudness 120");
    nap(300);
    println!("as speakers it goes up to {:.1}", says(&e));
    assert!((says(&e) - 78.0).abs() < 0.3);
    e.stop();
    // The volume that went down at the last end doesn't come back either, when it was picked by such an answer. They had picked 70.
    let dir = folder("ear");
    let old = format!(r#"{{"outputs":{{"{id}":{{"raise":4.8,"correction":-20.8,"handed_back":[1.0,0.76]}}}}}}"#);
    std::fs::write(dir.join("learned.json"), old).unwrap();
    v.set(0.76);
    let e = Engine::again(dir, &headphones);
    let mut top = 0f32;
    for _ in 0..400 {
        nap(10);
        top = top.max(v.get());
    }
    println!("ended at 76 % with such an answer: the new start never goes above {:.0} %, and it says {:.1} dB", top * 100.0, says(&e));
    assert!(top < 0.77 && (says(&e) - 70.0).abs() < 0.5, "{}", e.log());
    e.stop();
}
#[test]
#[ignore = "plays to the silent output"]
fn g_jumps_nobody_made_are_undone() {
    let _a = alone();
    let v = volume(&silent());
    v.set(0.4);
    let e = Engine::new("jump");
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    nap(300);
    v.set(0.9);
    nap(150);
    println!("40 % jumped to 90 %: now {:.0} %", v.get() * 100.0);
    assert!((v.get() - 0.4).abs() < 0.01);
    // Small steps are a swipe on the headphones.
    for s in [0.46, 0.52, 0.58] {
        nap(500);
        v.set(s);
    }
    nap(150);
    assert!((v.get() - 0.58).abs() < 0.01);
    // And with a key it may be a big one.
    std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
    v.set(0.9);
    nap(150);
    assert!((v.get() - 0.9).abs() < 0.01);
    let log = e.stop();
    assert!(log.contains("VolumeJump"), "{log}");
}
/// The highest level counts for every program we look after: with a plus of its own, without evening out, and "without me".
#[test]
#[ignore = "plays to the silent output"]
fn g_no_program_passes_the_ceiling() {
    let _a = alone();
    let id = id(&silent());
    let set = |more: &str| format!(r#"{{"outputs":{{"{id}":{{"ceiling":75}}}},"programs":{{"loudlane-plus.exe":{{"offset":12}}}}{more}}}"#);
    let v = volume(&silent());
    v.set_db(-8.0);
    let mut e = Engine::with("top", &set(""));
    std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
    let is = |e: &Engine, n: &str| e.program(n)["is"].as_f64().unwrap();
    let mut p = [pretend("loudlane-plus", &["noise:60s:-8lufs"]), pretend("loudlane-others", &["noise:60s:-10lufs"])];
    // Otherwise the view is only made anew when something happens.
    e.tell("watch on");
    e.tell("loudness 74");
    nap(4000);
    let (plus, others) = (is(&e, "loudlane-plus"), is(&e, "loudlane-others"));
    println!("loudness 74, highest 75, one with +12: it lands at {plus:.1}, the others at {others:.1}");
    assert!((plus - 75.0).abs() < 0.6 && (others - 74.0).abs() < 1.6);
    // Quieter with Windows' own volume: everything is, and up again it's as it was.
    let down = v.db();
    v.set_db(down - 6.0);
    nap(1500);
    let lower = is(&e, "loudlane-plus");
    v.set_db(down);
    nap(1500);
    println!("6 dB down it lands at {lower:.1}, and back up at {:.1}", is(&e, "loudlane-plus"));
    assert!((lower - 69.0).abs() < 0.6 && (is(&e, "loudlane-plus") - 75.0).abs() < 0.6);
    e.tell("compare on");
    nap(1000);
    let without = is(&e, "loudlane-others");
    e.tell("compare off");
    e.tell(&format!("set {}", r#"{"loud":{"even":false}}"#));
    nap(1500);
    // Now the highest level holds alone. That's 1 dB more, so Windows' volume goes down by that, and nothing gets louder.
    let uneven = (is(&e, "loudlane-plus"), is(&e, "loudlane-others"));
    let moved = v.db() - down;
    v.set_db(v.db() + 5.0);
    nap(1500);
    let up = (is(&e, "loudlane-plus"), is(&e, "loudlane-others"));
    println!("without me {without:.1}, without evening out {uneven:.1?} with Windows moved by {moved:.1} dB, and with Windows 5 dB up by hand {up:.1?}");
    assert!((without - 75.0).abs() < 0.6 && uneven.0 < 75.6 && uneven.1 < others + 0.6 && (moved + 1.0).abs() < 0.5);
    assert!((up.0 - 75.0).abs() < 0.6 && (up.1 - 75.0).abs() < 0.6);
    e.stop();
    p.iter_mut().for_each(|p| p.end());
}
/// Two people are signed in. The copy of the one who isn't there leaves the volume of the outputs alone.
#[test]
#[ignore = "plays to the silent output"]
fn g_the_other_person_turns_the_volume() {
    let _a = alone();
    let id = id(&silent());
    let v = volume(&silent());
    v.set(0.2);
    let mut e = Engine::with("away", &format!(r#"{{"outputs":{{"{id}":{{"ceiling":70,"headphones":true}}}}}}"#));
    std::fs::write(e.dir.join("hand.txt"), "idle=99").unwrap();
    std::fs::write(e.dir.join("away.txt"), "").unwrap();
    let mut p = pretend("loudlane-away", &["noise:12s:-10lufs"]);
    // A jump without a hand, above her highest level, and headphones that come.
    v.set(0.9);
    nap(300);
    e.tell("arrived");
    nap(600);
    println!("the other person set 90 %: {:.0} %", v.get() * 100.0);
    assert!((v.get() - 0.9).abs() < 0.005);
    // She is back: her highest level counts again with the next settings the app sends, and Windows' volume stays.
    std::fs::remove_file(e.dir.join("away.txt")).unwrap();
    e.tell("set {}");
    nap(400);
    println!("she is back: {:.0} %, {}", v.get() * 100.0, e.view()["loudness"]);
    assert!((v.get() - 0.9).abs() < 0.005 && e.view()["loudness"].as_f64().unwrap() < 70.5);
    let log = e.stop();
    assert!(!log.contains("Steam"), "the name of an output is in the log: {log}");
    p.end();
}
#[test]
#[ignore = "plays to the silent output"]
fn h_hush_and_without_me() {
    let _a = beside();
    let mut e = Engine::beside("hush", "{}");
    let mut p = pretend("loudlane-hush", &["noise:20s:-14lufs"]);
    let s = session(p.pid());
    nap(4000);
    let db = |s: &Sess| loud::meter::to_db(s.get());
    let normal = db(&s);
    let way = |e: &mut Engine, c: &str, want: f32| {
        e.tell(c);
        let t = std::time::Instant::now();
        while (db(&s) - want).abs() > 1.0 && t.elapsed().as_millis() < 3000 {
            nap(2);
        }
        t.elapsed().as_millis()
    };
    let a = way(&mut e, "hush on", normal - 40.0);
    let b = way(&mut e, "hush off", normal);
    let c = way(&mut e, "compare on", 0.0);
    let d = way(&mut e, "compare off", normal);
    println!("slider at {normal:.1} dB; hush after {a} ms, back after {b} ms; without me after {c} ms, with me again after {d} ms");
    assert!(a < 300 && b < 300 && c < 300 && d < 300);
    p.end();
    e.stop();
}

// ---------------------------------------------------------------- programs and outputs that come and go

/// Players give their stream back between two videos and open it again. Each time it has to be low before the first sample, known
/// from the first moment, and the person's own slider stays.
#[test]
#[ignore = "plays to the silent output"]
fn i_a_stream_closed_and_opened_again() {
    let _a = alone();
    let mut p = pretend("loudlane-reopen", &["silence:2s"]);
    session(p.pid()).set(0.9);
    p.wait();
    let e = Engine::new("reopen");
    let r = Everything::start();
    // Its first seconds teach the engine that it is quiet, so nothing but the caution keeps the slider down at a new stream.
    let mut score = "noise:5s:-26lufs".to_string();
    for i in 0..8 {
        score += &format!("+close:{}ms+tone:300ms:-1db:9000hz+silence:200ms+noise:1500ms:-26lufs", [200, 700, 4000, 40][i % 4]);
    }
    let mut p = pretend("loudlane-reopen", &[&score, "--hold", "3s"]);
    let mut seen: Vec<Vec<f32>> = vec![];
    // The highest place of the slider in each life of the stream.
    let mut lives = vec![0f32];
    while p.child.try_wait().unwrap().is_none() {
        let all = sessions(&silent());
        let s: Vec<&Sess> = all.iter().filter(|s| s.pid == p.pid()).collect();
        let on = s.iter().any(|s| unsafe { s.ctl.GetState() }.is_ok_and(|x| x == windows::Win32::Media::Audio::AudioSessionStateActive));
        match (on, lives.last_mut()) {
            (true, Some(l)) => *l = s.iter().fold(*l, |a, s| a.max(s.get())),
            (false, Some(l)) if *l > 0.0 => lives.push(0.0),
            _ => {}
        }
        seen.push(s.iter().map(|s| s.get()).collect());
        nap(5);
    }
    lives.retain(|l| *l > 0.0);
    let x = tone(&r.stop(), 9000.0);
    // The first 20 ms of each blast.
    let (mut starts, mut over, mut last) = (0, vec![], 0);
    for i in 0..x.len() {
        if x[i] > -22.0 && (last == 0 || i - last > 250) {
            starts += 1;
            // Others may play at the same time, so a dB is allowed.
            let loud: Vec<usize> = (0..300).filter(|k| x.get(i + k).is_some_and(|v| *v > CAP + 1.0)).collect();
            if let (Some(a), Some(b)) = (loud.first(), loud.last()) {
                let top = loud.iter().map(|k| x[i + k]).fold(-99.0, f32::max);
                println!("   life {starts}: above the cap from {a} to {b} ms after its first sample, {top:.1} dB at most");
            }
            over.push(loud.len() as f32);
        }
        if x[i] > -22.0 {
            last = i;
        }
    }
    println!("{starts} times opened again with a blast: above the cap for {:?} ms; most sessions at once {}", spread(&mut over.clone()), seen.iter().map(|s| s.len()).max().unwrap());
    e.stop();
    println!("each: {over:?}; highest slider in each life {lives:.2?}");
    assert_eq!(starts, 8);
    assert!(lives.len() >= 7 && lives.iter().all(|l| *l > 0.85), "a stream that was opened again stays low");
    // 40 ms are no silence. There it's a blast in the middle of a sound, and one step of Windows' sound engine may pass.
    for (i, ms) in over.iter().enumerate() {
        assert!(*ms <= if i % 4 == 3 { 12.0 } else { 0.0 }, "life {i}: {ms} ms");
    }
    let mut p = pretend("loudlane-reopen", &["silence:2s"]);
    let next = session(p.pid()).get();
    println!("its next start has {next}");
    assert_eq!(next, 0.9);
    p.end();
}
/// Half a minute after a program has ended, Windows remembers the person's slider again, and before that our end sees to it.
#[test]
#[ignore = "plays to the silent output"]
fn i_an_ended_program_gets_its_slider_back_later() {
    let _a = beside();
    let mut p = pretend("loudlane-later", &["silence:2s"]);
    session(p.pid()).set(0.7);
    p.wait();
    let e = Engine::beside("later", "{}");
    let dir = e.dir.clone();
    let mut p = pretend("loudlane-later", &["noise:4s:-10lufs"]);
    p.wait();
    nap(1000);
    e.stop();
    let mut p = pretend("loudlane-later", &["silence:2s"]);
    let soon = session(p.pid()).get();
    p.wait();
    let e = Engine::again(dir, "{}");
    let mut p = pretend("loudlane-later", &["noise:4s:-10lufs"]);
    p.wait();
    nap(32_000);
    // Killed, so nobody gives anything back any more.
    e.kill();
    let mut p = pretend("loudlane-later", &["silence:2s"]);
    let late = session(p.pid()).get();
    p.wait();
    println!("ended, then we ended: {soon}. Ended, and half a minute later we were killed: {late}");
    assert!(soon == 0.7 && late == 0.7);
}
/// Windows' sound service was restarted: everything we had open is dead, and it goes on without a restart of ours.
#[test]
#[ignore = "plays to the silent output"]
fn i_the_sound_service_restarts() {
    let _a = beside();
    let mut p = pretend("loudlane-service", &["noise:40s:-10lufs"]);
    let s = session(p.pid());
    s.set(0.9);
    let mut e = Engine::beside("service", "{}");
    nap(3500);
    let low = s.get();
    for _ in 0..5 {
        e.tell("service");
        nap(120);
    }
    nap(1500);
    let v = e.view();
    println!("before {low:.3}, after five restarts {:.3}; {}", s.get(), e.program("loudlane-service"));
    assert!((s.get() - low).abs() < 0.03 && v["programs"].as_array().unwrap().len() == 1);
    // New programs are still seen, and turned down.
    let mut q = pretend("loudlane-service2", &["noise:6s:-10lufs"]);
    nap(3000);
    println!("a new one: {}", e.program("loudlane-service2"));
    assert!(session(q.pid()).get() < 0.4);
    q.end();
    e.stop();
    assert_eq!(s.get(), 0.9);
    p.end();
}
/// Headphones connect while music plays, and both Windows and the program's slider stand at 100 %. The engine doesn't see the silent output for
/// a moment, everything else is real. The music is above the limit only until we have found out. Gliding is only for our own start.
#[test]
#[ignore = "plays to the silent output"]
fn i_headphones_connect_while_music_plays() {
    let _a = alone();
    let v = volume(&silent());
    v.set(1.0);
    let mut e = Engine::new("connect");
    let mut p = pretend("loudlane-music", &["tone:90s:-12db:1000hz"]);
    e.tell("loudness 70");
    nap(8000);
    let s = session(p.pid());
    let place = s.get();
    let mut all = vec![];
    for how in ["hide", "hide", "hide", "hide", "service", "service", "service"] {
        if how == "hide" {
            e.tell("hide on");
            nap(400);
        } else {
            e.tell("service");
            nap(60);
        }
        s.set(1.0);
        let r = Everything::start();
        let t = std::time::Instant::now();
        let ms = || t.elapsed().as_secs_f64() * 1000.0;
        if how == "hide" {
            e.tell("hide off");
        }
        while s.get() > 0.97 && ms() < 4000.0 {
            std::hint::spin_loop();
        }
        let began = ms();
        while s.get() > place * 1.122 && ms() < 5000.0 {
            std::hint::spin_loop();
        }
        let took = ms() - began;
        nap(700);
        let x = tone(&r.stop(), 1000.0);
        let end = x[x.len() - 300..].iter().sum::<f32>() / 300.0;
        let first = x.iter().position(|l| *l < end + 20.0 * (1.0 / place).log10() - 1.0).unwrap_or(0);
        let down = x.iter().skip(first).position(|l| *l < end + 1.0).unwrap_or(9999);
        all.push((how, began.round(), took.round(), down));
        nap(500);
    }
    println!("its place is {place:.3}, that's {:.1} dB down. It begins to go down after so many ms, is there after so many more, and in the recording it takes {all:?}; Windows at {:.0} %", -20.0 * place.log10(), v.get() * 100.0);
    assert!((s.get() / place - 1.0).abs() < 0.12 && v.get() == 1.0);
    assert!(all.iter().all(|a| (a.0 == "service" || a.1 < 400.0) && a.3 < 30), "it glides, or it takes too long");
    e.stop();
    p.end();
}

// ---------------------------------------------------------------- cost

/// Threads that keep every processor busy, but below everything the person does at this PC.
struct Load(Arc<AtomicBool>, Vec<std::thread::JoinHandle<()>>);
impl Load {
    fn new() -> Load {
        let on = Arc::new(AtomicBool::new(true));
        let n = std::thread::available_parallelism().map_or(6, |n| n.get());
        let all = (0..n)
            .map(|i| {
                let on = on.clone();
                std::thread::spawn(move || {
                    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
                    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
                    let mut x = i as f64;
                    while on.load(Relaxed) {
                        for _ in 0..10_000 {
                            x = (x * 1.0001 + 0.5).sin();
                        }
                    }
                    std::hint::black_box(x);
                })
            })
            .collect();
        Load(on, all)
    }
}
impl Drop for Load {
    fn drop(&mut self) {
        self.0.store(false, Relaxed);
        self.1.drain(..).for_each(|t| drop(t.join()));
    }
}
/// What it costs, in percent of one core, and what gets through, for each way to wake up.
#[test]
#[ignore = "takes five minutes"]
fn j_cost_and_leak() {
    let seconds = 15;
    println!("{:34} {:>9} {:>9} {:>9} {:>9} {:>9}   questions a second", "percent of one core", "at rest", "open", "1 plays", "3 play", "3 watched");
    let mut leaks = vec![];
    for beat in ["", "2", "5", "10"] {
        let _a = alone();
        // SAFETY: the tests run one after the other, and nothing else here reads the environment.
        unsafe { std::env::set_var("LOUD_BEAT", beat) };
        let name = if beat.is_empty() { "with Windows' sound engine".into() } else { format!("timer, {beat} ms") };
        let mut e = Engine::quiet("cost");
        let (mut line, mut asked) = (format!("{name:34}"), vec![]);
        let mut look = |e: &mut Engine, line: &mut String| {
            let (a, c) = (e.processor(), e.calls());
            nap(seconds * 1000);
            *line += &format!(" {:>9.2}", (e.processor() - a) / seconds as f64 * 100.0);
            asked.push((e.calls() - c) / seconds);
        };
        nap(1500);
        look(&mut e, &mut line);
        let p = pretend("loudlane-c1", &["silence:300s"]);
        nap(2500);
        look(&mut e, &mut line);
        drop(p);
        let score = "music:160s:-12lufs:part=20s";
        let mut p = vec![pretend("loudlane-c2", &[score])];
        nap(8000);
        look(&mut e, &mut line);
        p.push(pretend("loudlane-c3", &["speech:160s:-16lufs"]));
        p.push(pretend("loudlane-c4", &["game:160s:-1db"]));
        nap(8000);
        look(&mut e, &mut line);
        e.tell("watch on");
        nap(500);
        look(&mut e, &mut line);
        println!("{line}   {asked:?}");
        drop(p);
        e.stop();
        for full in [false, true] {
            let load = full.then(Load::new);
            let e = Engine::new("leak");
            let (mut over, top) = blasts(&e, "loudlane-leak", 16);
            let (lo, mid, hi) = spread(&mut over);
            leaks.push(format!("{name:34} processor {}: a blast is above the cap for {mid} ms, from {lo} to {hi}, highest point {top:.1} dB", if full { "full " } else { "as is" }));
            e.stop();
            drop(load);
        }
    }
    unsafe { std::env::remove_var("LOUD_BEAT") };
    println!("{}", leaks.join("\n"));
}

// ---------------------------------------------------------------- endurance

/// An hour with programs that come and go, restart, are ducked and killed, and an engine that is killed, too. `LOUD_MINUTES`
/// makes it shorter. It neither listens to the output nor moves its volume, so it can run beside other tests.
#[test]
#[ignore = "takes an hour"]
fn k_an_hour() {
    base::win::com();
    let minutes: f64 = std::env::var("LOUD_MINUTES").ok().and_then(|v| v.parse().ok()).unwrap_or(60.0);
    let mut x = 88_172_645_463_325_252u64;
    let mut dice = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    // Each name gets the person's own slider before we begin.
    let own: Vec<(String, f32)> = (0..10).map(|i| (format!("loudlane-h{i}"), [1.0, 0.2, 0.8, 1.0, 0.55, 1.0, 0.37, 1.0, 0.9, 0.66][i])).collect();
    for (n, v) in &own {
        let mut p = pretend(n, &["silence:20s"]);
        session(p.pid()).set(*v);
        nap(100);
        p.end();
    }
    let set = r#"{"loud":{"undo_jumps":false}}"#;
    let mut e = Engine::beside("hour", set);
    let dir = e.dir.clone();
    std::fs::write(dir.join("hand.txt"), "idle=99").unwrap();
    e.tell("every 2");
    let scores = [
        "speech:40s:-16lufs", "music:60s:-10lufs:part=8s", "blast:300ms+silence:5s+noise:20s:-30lufs", "game:60s:-1db", "speech:5s:-20lufs+close:2s+speech:5s:-9lufs+close:300ms+blast:200ms+silence:20s", "silence:50s",
        "tone:3s:-12lufs+stop:4s+tone:9s:-3lufs+stop:30s", "noise:200ms:-6lufs",
    ];
    let mut running: Vec<Pretend> = vec![];
    let (t0, mut next, mut lines, mut kills, mut starts, mut used) = (std::time::Instant::now(), 0.0, vec![], 0, 0, 0.0);
    let at = |t: std::time::Instant| t.elapsed().as_secs_f64() / 60.0;
    while at(t0) < minutes {
        running.retain_mut(|p| p.child.try_wait().unwrap().is_none());
        if owner_is_there() {
            running.drain(..).for_each(|mut p| p.end());
            wait_for_the_owner();
        }
        match dice(20) {
            0..=7 if running.len() < 6 => {
                let n = &own[dice(10) as usize].0;
                running.push(pretend(n, &[scores[dice(8) as usize]]));
                starts += 1;
            }
            8 | 9 if !running.is_empty() => {
                let i = dice(running.len() as u64) as usize;
                running.swap_remove(i).end();
            }
            10 if !running.is_empty() => {
                // A restart at once, sometimes before the old one is gone.
                let i = dice(running.len() as u64) as usize;
                let n = running[i].name.clone();
                let new = pretend(&n, &[scores[dice(8) as usize]]);
                nap(dice(600));
                running.swap_remove(i).end();
                running.push(new);
                starts += 1;
            }
            11 if running.len() > 1 => {
                let d = pretend("loudlane-duck", &["silence:9s", "--duck", "1s..4s=0.2"]);
                nap(9500);
                drop(d);
            }
            12 => {
                for c in ["hush on", "watch on", "hush off", "compare on", "compare off", "title loudlane-h3 77", "watch off"] {
                    e.tell(c);
                    nap(dice(900));
                }
            }
            13 if dice(3) == 0 => e.tell("service"),
            14 if dice(3) == 0 => {
                for c in ["rest", "resume"] {
                    e.tell(c);
                    nap(600 + dice(2000));
                }
            }
            15 if dice(12) == 0 => {
                used += e.processor();
                e.kill();
                kills += 1;
                nap(dice(4000));
                if dice(2) == 0 {
                    put_back(&dir);
                }
                e = Engine::again(dir.clone(), set);
                e.tell("every 2");
            }
            _ => nap(500 + dice(4000)),
        }
        if at(t0) >= next {
            next += (minutes / 12.0).max(1.0);
            let (private, all, handles) = e.size();
            lines.push(format!("{:5.1} min: {private:5.1} MB of its own, {all:5.1} MB in memory, {handles} handles, {} programs running, {starts} starts, {kills} kills", at(t0), running.len()));
            println!("{}", lines.last().unwrap());
        }
    }
    used += e.processor();
    println!("{:.2} % of one core on average", used / t0.elapsed().as_secs_f64() * 100.0);
    let turn = Turn::take();
    let v = volume(&silent());
    let before = v.get();
    e.stop();
    v.set(before);
    drop(turn);
    let wrong = |p: &Pretend| own.iter().find(|o| o.0 == p.name).is_some_and(|o| session(p.pid()).get() != o.1);
    let bad: Vec<String> = running.iter_mut().filter_map(|p| (p.child.try_wait().unwrap().is_none() && wrong(p)).then(|| format!("{} is at {}", p.name, session(p.pid()).get()))).collect();
    drop(running);
    nap(500);
    // And the next start of every program that took part.
    let mut later = vec![];
    for (n, v) in &own {
        let mut p = pretend(n, &["silence:5s"]);
        let is = session(p.pid()).get();
        if is != *v {
            later.push(format!("{n} starts at {is} instead of {v}"));
        }
        p.end();
    }
    println!("after the end: {bad:?}, next starts: {later:?}");
    assert!(bad.is_empty() && later.is_empty());
}

/// Runs last: the copies of the pretend program have left entries in the registry.
#[test]
#[ignore = "tidies up after the others"]
fn z_nothing_stays_behind() {
    let _a = alone();
    println!("{} entries of our own copies taken out of the registry", sweep());
    assert!(!loud::store::all().iter().any(|e| e.id.to_lowercase().contains(r"\why-is-this-so-loud\targets\loud\")));
}
/// `volume_moves_limit`: presses of the volume keys move the limit, and Windows' volume goes home right after the last one.
#[test]
#[ignore = "plays to the silent output"]
fn g_volume_keys_move_the_limit() {
    let _a = alone();
    let id = id(&silent());
    let v = volume(&silent());
    v.set(1.0);
    let mut e = Engine::with("keys", &format!(r#"{{"loud":{{"volume_moves_limit":true,"gentle":false}},"outputs":{{"{id}":{{"free":true}}}}}}"#));
    std::fs::write(e.dir.join("hand.txt"), "volume_key idle=0").unwrap();
    let mut p = pretend("loudlane-keys", &["noise:40s:-10lufs"]);
    let s = session(p.pid());
    e.tell("loudness 72");
    nap(6000);
    let home = v.get();
    let limit = |e: &Engine| e.view()["limit"].as_f64().unwrap() as f32;
    let at = || v.db() + loud::meter::to_db(s.get());
    println!("Windows waits at {:.1} %, limit {:.1}", home * 100.0, limit(&e));
    assert!((home - 0.94).abs() < 0.01 && (limit(&e) - 72.0).abs() < 0.1, "{}", e.log());
    for (presses, step, by) in [(1, -0.02f32, -1.0f32), (5, -0.02, -5.0), (3, 0.02, 3.0), (1, 0.02, 1.0)] {
        let (was, old) = (at(), limit(&e));
        let (mut top, mut back) = (-99f32, None);
        let mut look = |ms: u128, back: &mut Option<u128>| {
            let t = std::time::Instant::now();
            while t.elapsed().as_millis() < ms {
                top = top.max(at());
                if back.is_none() && (v.get() - home).abs() < 0.005 {
                    *back = Some(t.elapsed().as_millis());
                }
            }
        };
        for _ in 0..presses {
            v.set(v.get() + step);
            look(60, &mut Some(0));
        }
        look(1500, &mut back);
        let (new, is) = (limit(&e), at());
        println!("{presses} presses of {:+.0} %: limit {old:.1} -> {new:.1}, the program by {:+.1} dB, at most {:+.1} dB above the louder of both, Windows home after {back:?} ms", step * 100.0, is - was, top - was.max(is));
        assert!((new - old - by).abs() < 0.2 && (is - was - by).abs() < 0.6 && top < was.max(is) + 0.7 && back.is_some_and(|b| b < 600), "{}", e.log());
    }
    // Switched off, Windows' volume is Windows' volume again.
    e.tell(&format!("set {}", r#"{"loud":{"volume_moves_limit":false,"gentle":false}}"#));
    nap(500);
    let old = limit(&e);
    v.set(home - 0.06);
    nap(1500);
    assert!((v.get() - home + 0.06).abs() < 0.005 && limit(&e) == old, "{}", e.log());
    e.stop();
    p.end();
}
