//! A player for tests. It shows up in Windows' media controls like a real one, plays a quiet tone to a silent output that nobody
//! hears, and can misbehave. Start it on a desktop of its own. `--help` says what it can do.
use base::{lab, win};
use media::out::{RATE, Stream, allowed, clock};
use std::{
    io::{BufRead, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::*,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::WaitForSingleObject, WinRT::ISystemMediaTransportControlsInterop},
        UI::{Shell::SetCurrentProcessExplicitAppUserModelID, WindowsAndMessaging::*},
    },
    core::*,
};

const HELP: &str = "pretend_player [--id pretend.1] [--out \"Steam Streaming Speakers\"] [--title T] [--artist A] [--paused] [--seconds 60]
               [--length SECS]  length of the song, 0 = a live stream
               [--slow MS]      answers a button only after this time
               [--deaf]         hears the buttons and does nothing
               [--sleepy N]     says yes to the first N \"play\" and does nothing, like a browser with its page in the background
               [--old]          no media controls at all, only a window that understands the keys for play and pause
               [--switch]       like --old, but it only knows the one key for both
               [--silent]       plays nothing, only says that it plays
Commands on standard input: play, pause, stop, changing, title TITLE|ARTIST, artist ARTIST, length SECS, skip, close, quit
It prints one line for everything that happens, with Windows' precise clock in units of 100 ns in front.";

fn tell(t: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{} {t}", clock());
    let _ = o.flush();
}

struct State {
    playing: AtomicBool,
}

fn tone(out: String, s: Arc<State>) {
    win::com();
    let Ok(id) = allowed(None).map_err(|e| tell(&format!("no sound: {e} ({out})"))) else { return };
    let (mut t, mut g) = (0u64, 0f32);
    while let Ok(p) = Stream::open(&id, Duration::from_millis(30), true) {
        while !s.playing.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut started = false;
        loop {
            let on = s.playing.load(Relaxed);
            let r = p.write(u32::MAX, |b| {
                for f in b.chunks_exact_mut(2) {
                    // 5 ms up and down, so that it doesn't click.
                    g = (g + if on { 1.0 } else { -1.0 } / 240.0).clamp(0.0, 1.0);
                    let v = g * 0.03 * (t as f32 * 440.0 / RATE as f32 * std::f32::consts::TAU).sin();
                    t = (t + 1) % RATE as u64;
                    f.fill(v);
                }
            });
            if r.is_err() {
                break;
            }
            if !started {
                let _ = p.start();
                started = true;
            }
            if !on && g == 0.0 {
                let left = p.queued().unwrap_or(0) as u64;
                std::thread::sleep(Duration::from_micros(left * 1_000_000 / RATE as u64));
                tell("silent");
                std::thread::sleep(Duration::from_millis(5));
                p.stop();
                break;
            }
            unsafe { WaitForSingleObject(p.ready(), 200) };
        }
    }
}

static OLD_KEYS: AtomicU8 = AtomicU8::new(0);
static SWITCH: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_APPCOMMAND && OLD_KEYS.load(Relaxed) == 1 {
        let cmd = ((l.0 >> 16) & 0x0FFF) as u32;
        tell(&format!("key {cmd}"));
        // Never to DefWindowProc: Windows would hand it on to a real player.
        if cmd != 14 && (SWITCH.load(Relaxed) || ![46, 47].contains(&cmd)) {
            return LRESULT(0);
        }
        OLD_KEYS.store(10 + cmd as u8, Relaxed);
        return LRESULT(1);
    }
    if m == WM_DESTROY {
        PostQuitMessage(0);
    }
    DefWindowProcW(h, m, w, l)
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let flag = |n: &str| a.iter().any(|x| x == n);
    let val = |n: &str, or: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned().unwrap_or(or.into());
    if flag("--help") {
        println!("{HELP}");
        return Ok(());
    }
    let out = val("--out", "Steam Streaming Speakers");
    let dir = std::env::temp_dir().join("pretend_player");
    lab::set(lab::Lab { dir: Some(dir), output: Some(out.clone()), ..Default::default() });
    win::com();
    let id = val("--id", "pretend.1");
    assert!(id.contains("pretend"), "the name has to contain `pretend`, so that tests can tell it from real players");
    let num = |n: &str, or: u64| val(n, "").parse().unwrap_or(or);
    let (slow, deaf, old) = (num("--slow", 0), flag("--deaf"), flag("--old") || flag("--switch"));
    let sleepy = Arc::new(AtomicU64::new(num("--sleepy", 0)));
    SWITCH.store(flag("--switch"), Relaxed);
    let s = Arc::new(State { playing: AtomicBool::new(!flag("--paused")) });
    if !flag("--silent") {
        let s = s.clone();
        std::thread::spawn(move || tone(out, s));
    }
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(&id))?;
        let c = WNDCLASSW { lpfnWndProc: Some(window), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: w!("PretendPlayer"), ..Default::default() };
        RegisterClassW(&c);
        let title = HSTRING::from(val("--title", "Song one"));
        let h = CreateWindowExW(Default::default(), w!("PretendPlayer"), &title, WS_OVERLAPPEDWINDOW, 0, 0, 200, 100, None, None, Some(c.hInstance), None)?;
        let hwnd = h.0 as isize;
        let controls = if old {
            OLD_KEYS.store(1, Relaxed);
            None
        } else {
            let make: ISystemMediaTransportControlsInterop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
            let c: SystemMediaTransportControls = make.GetForWindow(h)?;
            c.SetIsPlayEnabled(true)?;
            c.SetIsPauseEnabled(true)?;
            c.SetIsStopEnabled(true)?;
            c.SetIsNextEnabled(true)?;
            c.SetIsPreviousEnabled(true)?;
            c.SetIsEnabled(true)?;
            Some(c)
        };
        let names = Arc::new(Mutex::new((title.to_string(), val("--artist", "Somebody"))));
        let length = Arc::new(AtomicU64::new(num("--length", 180)));
        let show = {
            let (c, names, length) = (controls.clone(), names.clone(), length.clone());
            move || -> Result<()> {
                let length = length.load(Relaxed);
                let Some(c) = &c else { return Ok(()) };
                let n = names.lock().unwrap().clone();
                let d = c.DisplayUpdater()?;
                d.SetType(MediaPlaybackType::Music)?;
                d.MusicProperties()?.SetTitle(&HSTRING::from(n.0))?;
                d.MusicProperties()?.SetArtist(&HSTRING::from(n.1))?;
                d.Update()?;
                let t = SystemMediaTransportControlsTimelineProperties::new()?;
                t.SetEndTime(TimeSpan { Duration: length as i64 * 10_000_000 })?;
                t.SetMaxSeekTime(TimeSpan { Duration: length as i64 * 10_000_000 })?;
                c.UpdateTimelineProperties(&t)
            }
        };
        show()?;
        let set = {
            let (c, s) = (controls.clone(), s.clone());
            move |on: bool| {
                s.playing.store(on, Relaxed);
                if let Some(c) = &c {
                    let _ = c.SetPlaybackStatus(if on { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused });
                }
                tell(if on { "plays" } else { "paused" });
            }
        };
        set(s.playing.load(Relaxed));
        let next = {
            let (names, show) = (names.clone(), show.clone());
            move |by: i32| {
                let mut n = names.lock().unwrap();
                n.0 = format!("{} {}", n.0.split(" #").next().unwrap_or_default(), if by > 0 { "#next" } else { "#previous" });
                drop(n);
                let _ = show();
            }
        };
        if let Some(c) = &controls {
            let (set, next) = (set.clone(), next.clone());
            c.ButtonPressed(&TypedEventHandler::new(move |_, e: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                let b = e.ok()?.Button()?;
                tell(&format!("button {}", b.0));
                if slow > 0 {
                    std::thread::sleep(Duration::from_millis(slow));
                }
                match b {
                    _ if deaf => {}
                    SystemMediaTransportControlsButton::Play if sleepy.fetch_update(Relaxed, Relaxed, |n| n.checked_sub(1)).is_ok() => tell("asleep"),
                    SystemMediaTransportControlsButton::Play => set(true),
                    SystemMediaTransportControlsButton::Pause | SystemMediaTransportControlsButton::Stop => set(false),
                    SystemMediaTransportControlsButton::Next => next(1),
                    SystemMediaTransportControlsButton::Previous => next(-1),
                    _ => {}
                }
                Ok(())
            }))?;
        }
        if old {
            let (set, s) = (set.clone(), s.clone());
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(2));
                    match OLD_KEYS.load(Relaxed) {
                        24 => set(!s.playing.load(Relaxed)),
                        56 => set(true),
                        57 => set(false),
                        _ => continue,
                    }
                    OLD_KEYS.store(1, Relaxed);
                }
            });
        }
        let quit = move || {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        };
        std::thread::spawn({
            let c = controls.clone();
            move || {
                for l in std::io::stdin().lock().lines().map_while(|l| l.ok()) {
                    let (w, rest) = l.trim().split_once(' ').unwrap_or((l.trim(), ""));
                    match (w, &c) {
                        ("play", _) => set(true),
                        ("pause", _) => set(false),
                        ("skip", _) => next(1),
                        ("stop", Some(c)) => {
                            set(false);
                            let _ = c.SetPlaybackStatus(MediaPlaybackStatus::Stopped);
                        }
                        ("changing", Some(c)) => {
                            let _ = c.SetPlaybackStatus(MediaPlaybackStatus::Changing);
                        }
                        ("close", Some(c)) => {
                            set(false);
                            let _ = c.SetIsEnabled(false);
                        }
                        ("title", _) => {
                            let (t, a) = rest.split_once('|').unwrap_or((rest, ""));
                            *names.lock().unwrap() = (t.into(), a.into());
                            let _ = show();
                        }
                        // Counts from the next title on.
                        ("length", _) => length.store(rest.parse().unwrap_or(0), Relaxed),
                        ("artist", _) => {
                            names.lock().unwrap().1 = rest.into();
                            let _ = show();
                        }
                        ("quit", _) => return quit(),
                        _ => tell("what?"),
                    }
                }
            }
        });
        let seconds = num("--seconds", 60);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            quit();
        });
        tell("ready");
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
    s.playing.store(false, Relaxed);
    std::thread::sleep(Duration::from_millis(60));
    tell("bye");
    Ok(())
}
