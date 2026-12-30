//! Tests against the real Windows that nobody can hear: only pure silence, and only on outputs made for streaming, never on a default one.
//!   cargo run -p sound --example silent -- flows | watch SECONDS | uses | hush | leak ROUNDS
use sound::{ends, hear::Note, keep::Keeper};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::channel,
    time::{Duration, Instant},
};
use windows::Win32::{
    Media::Audio::*,
    System::{Com::CLSCTX_ALL, ProcessStatus::*, Threading::*},
};

/// An output by a part of its name. Refuses every default.
fn quiet_output(name: &str) -> String {
    let s = ends::Ends::default().read().expect("no sound system");
    let e = s.outputs.iter().find(|e| e.name.contains(name)).expect("no such output");
    assert!(e.made_up && !s.output.contains(&Some(e.id.clone())), "that one is in use");
    e.id.clone()
}
const SPEAKERS: &str = "Steam Streaming Speakers";
/// Nobody else tests with this one, so muting it for a moment disturbs nobody.
const SPARE: &str = "(Steam Streaming Microphone)";

/// Processor time of this process in ms, handles and memory in KB.
fn cost() -> (f64, u32, usize) {
    unsafe {
        let (p, mut c, mut e, mut k, mut u) = (GetCurrentProcess(), Default::default(), Default::default(), Default::default(), Default::default());
        let _ = GetProcessTimes(p, &mut c, &mut e, &mut k, &mut u);
        let ms = |t: windows::Win32::Foundation::FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e4;
        let (mut h, mut m) = (0, PROCESS_MEMORY_COUNTERS_EX::default());
        let _ = GetProcessHandleCount(p, &mut h);
        let _ = GetProcessMemoryInfo(p, &mut m as *mut _ as *mut _, size_of_val(&m) as u32);
        (ms(k) + ms(u), h, m.PrivateUsage / 1024)
    }
}

fn cycles() -> u64 {
    windows_core::link!("kernel32.dll" "system" fn QueryProcessCycleTime(process: windows::Win32::Foundation::HANDLE, cycles: *mut u64) -> windows::core::BOOL);
    let mut c = 0;
    let _ = unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut c) };
    c
}

/// Ourselves again, as another program that plays silence when it is told to.
struct Player(Child, BufReader<std::process::ChildStdout>);
impl Player {
    fn new(id: &str) -> Player {
        let mut c = Command::new(std::env::current_exe().unwrap()).args(["player", id]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let o = BufReader::new(c.stdout.take().unwrap());
        Player(c, o)
    }
    fn tell(&mut self, w: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{w}").unwrap();
        let mut l = String::new();
        self.1.read_line(&mut l).unwrap();
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}
fn player(id: &str) {
    let mut a: Option<IAudioClient> = None;
    for l in std::io::stdin().lines().map_while(Result::ok) {
        match l.as_str() {
            "play" => unsafe {
                let c: IAudioClient = ends::device(id).unwrap().Activate(CLSCTX_ALL, None).unwrap();
                let f = c.GetMixFormat().unwrap();
                c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_NOPERSIST, 10_000_000, 0, f, None).unwrap();
                c.Start().unwrap();
                a = Some(c);
            },
            _ => {
                if let Some(c) = a.take() {
                    let _ = unsafe { c.Stop() };
                }
            }
        }
        println!("ok");
    }
}

/// Listens and says nothing.
#[windows::core::implement(IAudioSessionEvents)]
struct Quiet;
impl IAudioSessionEvents_Impl for Quiet_Impl {
    fn OnDisplayNameChanged(&self, _: &windows::core::PCWSTR, _: *const windows::core::GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &windows::core::PCWSTR, _: *const windows::core::GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: windows::core::BOOL, _: *const windows::core::GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const windows::core::GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const windows::core::GUID, _: *const windows::core::GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> windows::core::Result<()> {
        Ok(())
    }
}

fn main() {
    base::win::com();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n = |or: u64| args.get(1).and_then(|a| a.parse().ok()).unwrap_or(or);
    match args.first().map(String::as_str) {
        Some("player") => player(&args[1]),
        Some("flows") => {
            let id = quiet_output(SPEAKERS);
            for _ in 0..5 {
                let t = Instant::now();
                println!("silence flows: {:?} after {:.2} s", sound::clock::flows(&id), t.elapsed().as_secs_f64());
            }
        }
        // Does the watch report gaps that aren't there, and what does it cost?
        Some("watch") => {
            let (tx, rx) = channel();
            let w = sound::clock::Watch::new(quiet_output(SPEAKERS), tx).unwrap();
            std::thread::sleep(Duration::from_secs(3));
            let (t, c) = (Instant::now(), cost());
            std::thread::sleep(Duration::from_secs(n(60)));
            let d = cost();
            println!("{:.3} % of one core over {:.0} s, gaps reported: {:?}", (d.0 - c.0) / t.elapsed().as_secs_f64() / 10.0, t.elapsed().as_secs_f64(), rx.try_iter().map(|n| if let Note::Brain(i) = n { format!("{i:?}") } else { "?".into() }).collect::<Vec<_>>());
            drop(w);
        }
        // How long until we know that a program plays?
        Some("uses") => {
            let id = quiet_output(SPEAKERS);
            let (tx, rx) = channel();
            let (mut w, mut p) = (ends::Watch::new(&id, &tx).unwrap(), ends::Programs::default());
            let mine = |w: &mut ends::Watch, p: &mut ends::Programs| w.read(&id, p).unwrap().into_iter().any(|u| u.program.key.file() == "silent.exe");
            println!("before: {}", mine(&mut w, &mut p));
            let mut other = Player::new(&id);
            for (what, want) in [("play", true), ("stop", false), ("play", true), ("stop", false)] {
                other.tell(what);
                let t = Instant::now();
                loop {
                    let told = rx.recv_timeout(Duration::from_secs(3)).is_ok();
                    if mine(&mut w, &mut p) == want {
                        println!("{what}: known after {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
                        break;
                    }
                    assert!(told, "{what}: nobody told us");
                }
            }
        }
        // Speakers that are silent because of us get their sound back, also after a crash.
        Some("hush") => {
            let dir = std::env::temp_dir().join("why-silent");
            std::fs::create_dir_all(&dir).unwrap();
            base::lab::set(base::lab::Lab { dir: Some(dir.clone()), real: vec!["sound".into()], ..Default::default() });
            let (id, file) = (quiet_output(SPARE), dir.join("sound.json"));
            let muted = || unsafe { ends::volume(&id).unwrap().GetMute().unwrap().as_bool() };
            assert!(!muted(), "it is muted already");
            let _ = std::fs::remove_file(&file);
            let k = Keeper::load();
            let list = |k: &Keeper| format!("silent {}, would be silenced {}, on the list {}", muted(), k.would_hush(&[id.clone()]).len(), k.hushed().len());
            println!("before: {}", list(&k));
            let t = Instant::now();
            k.hush(&[id.clone()]);
            println!("during: {}", list(&k));
            println!("muted {} after {:.1} ms, on disk: {}", muted(), t.elapsed().as_secs_f64() * 1e3, std::fs::read_to_string(&file).unwrap().contains(&id));
            // As after a crash: somebody new only has the file.
            drop(k);
            let k = Keeper::load();
            println!("the next start knows about it: {}", k.owes());
            println!("the keeper gives back {}, and then {}", sound::give_sound_back(), sound::give_sound_back());
            println!("silent afterwards: {}, still on the list: {}", muted(), Keeper::load().owes());
            let k = Keeper::load();
            println!("afterwards: {}", list(&k));
            // The person had muted it: not our business.
            unsafe { ends::volume(&id).unwrap().SetMute(true, std::ptr::null()).unwrap() };
            println!("muted by hand: {}", list(&k));
            k.hush(&[id.clone()]);
            println!("and then by us: {}", list(&k));
            k.unhush();
            println!("what the person muted stays muted: {}", muted());
            unsafe { ends::volume(&id).unwrap().SetMute(false, std::ptr::null()).unwrap() };
            let _ = std::fs::remove_file(&file);
        }
        // EarTrumpet lost 10 GB to headphones that came and went. A headset that comes and goes many times must cost nothing.
        Some("leak") => {
            let id = quiet_output(SPEAKERS);
            let (tx, rx) = channel();
            let mut p = ends::Programs::default();
            let mut other = Player::new(&id);
            for what in ["sessions", "links", "nodes", "ends", "adapters", "services", "level", "clock", "snapshot", "headsets"] {
                let (mut half, all) = (None, n(200));
                let mut keep = ends::Ends::default();
                for i in 0..all {
                    match what {
                        "sessions" => {
                            let mut w = ends::Watch::new(&id, &tx).unwrap();
                            if i % 4 == 0 {
                                other.tell("play");
                                w.read(&id, &mut p).unwrap();
                                other.tell("stop");
                            }
                            w.read(&id, &mut p).unwrap();
                        }
                        "links" => drop(sound::hear::LinkNews::new(&tx)),
                        "nodes" => drop(sound::hear::NodeNews::new(&tx)),
                        "ends" => drop(sound::hear::EndNews::new(&tx)),
                        "adapters" => drop(sound::hear::AdapterNews::new(&tx)),
                        "services" => drop(sound::hear::ServiceNews::new(&tx)),
                        "level" => drop(sound::hear::LevelNews::new(&id, &tx)),
                        "clock" if i < all / 10 => _ = sound::clock::flows(&id),
                        "snapshot" => _ = keep.read(),
                        "headsets" => _ = sound::nodes::headsets(true),
                        _ => {}
                    }
                    rx.try_iter().count();
                    if i == all / 2 || what == "clock" && i == all / 20 {
                        half = Some(cost());
                    }
                }
                let (a, b) = (half.unwrap_or_default(), cost());
                let rounds = if what == "clock" { all / 20 } else { all / 2 };
                println!("{what:>10}: second half of {all}: {:+} handles, {:+} KB, {:.2} ms each", b.1 as i64 - a.1 as i64, b.2 as i64 - a.2 as i64, (b.0 - a.0) / rounds as f64);
            }
        }
        // A browser that opens and closes sounds all day, and one watch that sees all of it. Then the same with less and less looking,
        // to see what keeps something.
        Some("browser") => {
            use windows::core::Interface;
            let id = quiet_output(SPEAKERS);
            let mut other = Player::new(&id);
            for (step, what) in ["our watch", "our watch in a hurry", "only listening for new ones", "a manager, nothing else"].iter().enumerate() {
                let (tx, rx) = channel();
                let mut p = ends::Programs::default();
                let mut w = (step < 2).then(|| ends::Watch::new(&id, &tx).unwrap());
                let _only = (step == 2).then(|| ends::Watch::new(&id, &tx).unwrap());
                let _manager: Option<IAudioSessionManager2> = (step == 3).then(|| unsafe { ends::device(&id).unwrap().Activate(CLSCTX_ALL, None).unwrap() });
                if let Some(m) = &_manager {
                    let _ = unsafe { m.GetSessionEnumerator().and_then(|e| e.GetCount()) };
                    let _ = m.as_raw();
                }
                let (mut half, all) = (None, n(200));
                for i in 0..all {
                    for order in ["play", "stop"] {
                        other.tell(order);
                        let told = if step == 1 {
                            rx.recv_timeout(Duration::from_millis(100)).is_ok() as usize
                        } else {
                            std::thread::sleep(Duration::from_millis(15));
                            rx.try_iter().count()
                        };
                        if let Some(w) = w.as_mut().filter(|_| told > 0) {
                            w.read(&id, &mut p).unwrap();
                        }
                    }
                    if i == all / 2 {
                        half = Some(cost());
                    }
                }
                let (a, b) = (half.unwrap(), cost());
                println!("{what:>30}, {} sounds: {:+} handles, {:+.2} KB and {:.2} ms each", all / 2, b.1 as i64 - a.1 as i64, (b.2 as f64 - a.2 as f64) / (all / 2) as f64, (b.0 - a.0) / (all / 2) as f64);
            }
        }
        // Asking in the very moment in which another program opens a sound: which call makes us wait, and how long?
        Some("hurry") => unsafe {
            use windows::core::Interface;
            let id = quiet_output(SPEAKERS);
            let (tx, rx) = channel();
            let mut other = Player::new(&id);
            let _w = ends::Watch::new(&id, &tx).unwrap();
            let m: IAudioSessionManager2 = ends::device(&id).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let _ = m.GetSessionEnumerator().and_then(|e| e.GetCount());
            let names = ["wait for the message", "GetSessionEnumerator", "GetSession", "GetState", "its name", "register", "process", "unregister", "tell the player"];
            let mut all: Vec<Vec<f64>> = vec![vec![]; names.len()];
            let mut take = |i: usize, t: Instant| all[i].push(t.elapsed().as_secs_f64() * 1e3);
            let told: IAudioSessionEvents = Quiet.into();
            for _ in 0..n(60) {
                for order in ["play", "stop"] {
                    let t = Instant::now();
                    other.tell(order);
                    take(8, t);
                    let t = Instant::now();
                    let _ = rx.recv_timeout(Duration::from_millis(100));
                    rx.try_iter().count();
                    take(0, t);
                    let t = Instant::now();
                    let e = m.GetSessionEnumerator().unwrap();
                    let count = e.GetCount().unwrap();
                    take(1, t);
                    for i in 0..count {
                        let t = Instant::now();
                        let Ok(s) = e.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                        take(2, t);
                        let t = Instant::now();
                        let _ = s.GetState();
                        take(3, t);
                        let t = Instant::now();
                        let _ = s.GetSessionInstanceIdentifier().map(|p| base::win::taken(p));
                        take(4, t);
                        let t = Instant::now();
                        let _ = s.RegisterAudioSessionNotification(&told);
                        take(5, t);
                        let t = Instant::now();
                        let _ = s.GetProcessId();
                        take(6, t);
                        let t = Instant::now();
                        let _ = s.UnregisterAudioSessionNotification(&told);
                        take(7, t);
                    }
                }
            }
            for (name, v) in names.iter().zip(&mut all) {
                v.sort_by(f64::total_cmp);
                if let Some(last) = v.last() {
                    println!("{name:>22}: median {:8.3} ms, worst {last:8.1} ms, together {:7.0} ms of {} calls", v[v.len() / 2], v.iter().sum::<f64>(), v.len());
                }
            }
        },
        // The volume half moves sliders many times a second. What does that cost somebody who only listens for "plays or not"?
        Some("sliders") => unsafe {
            use windows::core::Interface;
            let id = quiet_output(SPEAKERS);
            let mut other = Player::new(&id);
            other.tell("play");
            let m: IAudioSessionManager2 = ends::device(&id).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let e = m.GetSessionEnumerator().unwrap();
            let s = (0..e.GetCount().unwrap()).filter_map(|i| e.GetSession(i).ok()?.cast::<IAudioSessionControl2>().ok()).find(|s| s.GetProcessId() == Ok(other.0.id())).unwrap();
            let volume: ISimpleAudioVolume = s.cast().unwrap();
            let (tx, _rx) = channel();
            for listeners in 0..3 {
                let mut w: Vec<ends::Watch> = (0..listeners).map(|_| ends::Watch::new(&id, &tx).unwrap()).collect();
                w.iter_mut().for_each(|w| _ = w.read(&id, &mut ends::Programs::default()).unwrap());
                std::thread::sleep(Duration::from_millis(500));
                let c = cycles();
                for i in 0..2_000 {
                    volume.SetMasterVolume(0.5 + (i % 100) as f32 / 250.0, std::ptr::null()).unwrap();
                    std::thread::sleep(Duration::from_millis(1));
                }
                std::thread::sleep(Duration::from_millis(300));
                println!("{listeners} listeners: {:.1} thousand cycles for each move", (cycles() - c) as f64 / 2_000.0 / 1e3);
            }
            volume.SetMasterVolume(1.0, std::ptr::null()).unwrap();
        },
        // Starting to listen and stopping again: does one of them ever make us wait?
        Some("teardown") => {
            use sound::hear::*;
            let id = quiet_output(SPEAKERS);
            let (tx, rx) = channel();
            let (mut times, names) = (vec![vec![]; 14], ["outputs", "nodes", "links", "adapters", "services", "level", "Bluetooth switch"]);
            for _ in 0..n(100) {
                let mut time = |i: usize, t: Instant| times[i].push(t.elapsed().as_secs_f64() * 1e3);
                macro_rules! round {
                    ($i:expr, $new:expr) => {{
                        let t = Instant::now();
                        let it = $new;
                        time($i * 2, t);
                        std::thread::sleep(Duration::from_millis(5));
                        let t = Instant::now();
                        drop(it);
                        time($i * 2 + 1, t);
                    }};
                }
                round!(0, EndNews::new(&tx));
                round!(1, NodeNews::new(&tx));
                round!(2, LinkNews::new(&tx));
                round!(3, AdapterNews::new(&tx));
                round!(4, ServiceNews::new(&tx));
                round!(5, LevelNews::new(&id, &tx));
                round!(6, sound::radio::Switch::find(&tx));
                rx.try_iter().count();
            }
            for (i, name) in names.iter().enumerate() {
                let mut worst = |k: usize| {
                    times[k].sort_by(f64::total_cmp);
                    (times[k][times[k].len() / 2], *times[k].last().unwrap())
                };
                let (a, b) = (worst(i * 2), worst(i * 2 + 1));
                println!("{name:>17}: begin median {:7.2} worst {:7.1} ms, end median {:7.2} worst {:7.1} ms", a.0, a.1, b.0, b.1);
            }
        }
        // Which step of watching programs keeps something? One step more each time.
        Some("dissect") => unsafe {
            use windows::core::Interface;
            let id = quiet_output(SPEAKERS);
            let _other = {
                let mut o = Player::new(&id);
                o.tell("play");
                o
            };
            let (tx, rx) = channel::<Note>();
            for step in 0..6 {
                let mut half = None;
                for i in 0..n(1000) {
                    let d = ends::device(&id).unwrap();
                    if step >= 1 {
                        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None).unwrap();
                        if step == 2 || step == 3 {
                            let e = m.GetSessionEnumerator().unwrap();
                            for k in 0..e.GetCount().unwrap() {
                                let s: IAudioSessionControl2 = e.GetSession(k).unwrap().cast().unwrap();
                                if step == 3 {
                                    base::win::taken(s.GetSessionInstanceIdentifier().unwrap());
                                }
                            }
                        }
                    }
                    if step == 4 {
                        drop(ends::Watch::new(&id, &tx));
                    }
                    if step == 5 {
                        let mut w = ends::Watch::new(&id, &tx).unwrap();
                        w.read(&id, &mut ends::Programs::default()).unwrap();
                    }
                    rx.try_iter().count();
                    if i == n(1000) / 2 {
                        half = Some(cost());
                    }
                }
                let (a, b) = (half.unwrap(), cost());
                let what = ["the output", "+ its manager", "+ counting sessions", "+ their names", "a watch", "a watch that has looked"][step];
                println!("{what:>24}: {:+} handles, {:+.2} KB each", b.1 as i64 - a.1 as i64, (b.2 as f64 - a.2 as f64) / (n(1000) / 2) as f64);
            }
        },
        _ => println!("flows | watch SECONDS | uses | hush | leak ROUNDS"),
    }
}
