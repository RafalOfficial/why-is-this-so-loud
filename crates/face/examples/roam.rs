//! The real windows with a made-up app, two made-up screens and a made-up mouse: he is carried around, clicked, pulled out of the panel
//! and brought back, and in between he only sits there while his use of the processor is measured: `roam FOLDER [SECONDS [PULLS]]`.
//! Meant for a desktop of its own, where nobody sees it.
use base::{Cmd, Hub, demo::Made, hub::AppCmd, loud::LoudCmd};
use kit::{
    NIGHT,
    window::{self, Screen},
};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, mpsc},
    time::Duration,
};
use windows::Win32::{
    Foundation::{HANDLE, HWND, LPARAM, RECT},
    System::Threading::*,
    UI::{Input::KeyboardAndMouse::{GetCapture, GetFocus}, WindowsAndMessaging::*},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
}
/// Seconds of one core that this program has used. Counted in cycles: Windows' own seconds come in steps of 16 ms.
fn cpu() -> f64 {
    static SPEED: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    let cycles = || {
        let mut n = 0u64;
        unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
        n as f64
    };
    // How many cycles a second has. The fastest of some short tries: in the others another program had the processor for a while.
    let speed = *SPEED.get_or_init(|| {
        let one = |_| {
            let mut own = [0u64; 2];
            let t = std::time::Instant::now();
            unsafe {
                QueryThreadCycleTime(GetCurrentThread(), &mut own[0]);
                while t.elapsed() < Duration::from_millis(10) {}
                QueryThreadCycleTime(GetCurrentThread(), &mut own[1]);
            }
            (own[1] - own[0]) as f64 / t.elapsed().as_secs_f64()
        };
        (0..15).map(one).fold(1.0, f64::max)
    });
    cycles() / speed
}

/// The made-up app, but its programs can be quiet, and the panel really opens and closes.
struct App {
    made: Made,
    quiet: std::cell::Cell<bool>,
}
impl Hub for App {
    fn loud(&self) -> Arc<base::loud::LoudView> {
        let v = self.made.loud();
        if !self.quiet.get() {
            return v;
        }
        let mut v = (*v).clone();
        v.programs.iter_mut().for_each(|p| p.playing = false);
        Arc::new(v)
    }
    fn pods(&self) -> Arc<base::pods::PodsView> {
        self.made.pods()
    }
    fn sound(&self) -> Arc<base::sound::SoundView> {
        self.made.sound()
    }
    fn media(&self) -> Arc<base::media::MediaView> {
        self.made.media()
    }
    fn app(&self) -> Arc<base::hub::AppView> {
        self.made.app()
    }
    fn settings(&self) -> Arc<base::Settings> {
        self.made.settings()
    }
    fn change(&self, f: &mut dyn FnMut(&mut base::Settings)) {
        self.made.change(f);
        // The app tells its windows a moment later, and looks where he belongs now.
        kit::post(|| {
            with(|a| {
                a.face.pet(true);
                a.face.changed();
            })
        });
    }
    fn send(&self, c: Cmd) {
        if let Cmd::App(AppCmd::Panel) = &c {
            kit::post(|| with(|a| a.face.panel(None)));
        }
        self.made.send(c);
    }
}
struct All {
    face: face::Face,
    hub: Rc<App>,
}
thread_local!(static ALL: RefCell<Option<Rc<All>>> = const { RefCell::new(None) });
fn with(f: impl FnOnce(&All)) {
    if let Some(a) = ALL.with_borrow(|a| a.clone()) {
        f(&a);
    }
}
/// What the walk has seen so far, also when it ends too early.
static NOTES: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
fn note(t: String) {
    *NOTES.lock().unwrap() += &(t + "\n");
}
/// The longest time the windows stood still, in ms: everything that is asked here has to wait for that.
static STOOD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Does something on the thread of the windows and waits for the answer.
fn get<T: Send + 'static>(f: impl FnOnce(&All) -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    let since = std::time::Instant::now();
    kit::post(move || {
        with(|a| {
            let _ = tx.send(f(a));
        })
    });
    let answer = rx.recv_timeout(Duration::from_secs(10)).expect("the windows don't answer");
    STOOD.fetch_max(since.elapsed().as_millis() as u64, std::sync::atomic::Ordering::Relaxed);
    answer
}
fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
/// Our visible windows, the uppermost one first, as Windows knows them.
fn ours() -> Vec<(HWND, RECT)> {
    let mut all = vec![];
    unsafe {
        let mut h = GetTopWindow(None).unwrap_or_default();
        while !h.is_invalid() {
            let (mut pid, mut r) = (0, RECT::default());
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == std::process::id() && IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() {
                all.push((h, r));
            }
            h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
        }
    }
    all
}
/// What the mouse does, as Windows tells it: to the window that has caught the mouse, or the one below it.
fn tell(message: u32) {
    let (x, y) = window::mouse().unwrap();
    let to = match unsafe { GetCapture() } {
        h if !h.is_invalid() => Some(h),
        _ => ours().into_iter().find(|(_, r)| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)).map(|w| w.0),
    };
    let Some(h) = to else { return };
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
        let at = ((y - r.top) as i16 as u16 as u32) << 16 | (x - r.left) as i16 as u16 as u32;
        SendMessageW(h, message, None, Some(LPARAM(at as i32 as isize)));
    }
}
fn mouse(x: i32, y: i32) {
    get(move |_| {
        window::pretend_mouse(Some((x, y)));
        tell(WM_MOUSEMOVE);
    });
}
/// Goes there in a straight line, as a hand does.
fn moves(from: (i32, i32), to: (i32, i32), ms: u64) {
    let n = (ms / 12).max(1) as i32;
    for i in 1..=n {
        mouse(from.0 + (to.0 - from.0) * i / n, from.1 + (to.1 - from.1) * i / n);
        wait(12);
    }
}
/// The button, wherever the mouse is.
fn button(down: bool) {
    get(move |_| tell(if down { WM_LBUTTONDOWN } else { WM_LBUTTONUP }));
    wait(30);
}
fn open(name: &'static str) -> bool {
    get(move |_| window::find(name).is_some())
}
/// The panel is open or not, and he is outside or not: now, or as soon as the windows move again. On an invisible desktop Windows looks
/// for its own text input when the panel gets the keyboard, and gives up after two seconds. Nothing moves meanwhile.
fn soon(panel: bool, fox: bool, what: String) {
    let since = std::time::Instant::now();
    while (open("panel"), open("fox")) != (panel, fox) {
        assert!(since.elapsed() < Duration::from_secs(6), "{what}: the panel is open: {}, he is outside: {}", open("panel"), open("fox"));
        wait(30);
    }
}
/// His feet and the scale he has there, from the list of widgets.
fn him() -> ((f32, f32), f32, (f32, f32)) {
    get(|_| {
        let w = window::find("fox").expect("he isn't there");
        let v: serde_json::Value = serde_json::from_str(&w.tree()).unwrap();
        let r = v["widgets"].as_array().unwrap().iter().find(|x| x["id"] == "fox").unwrap()["rect"].clone();
        let n = |i: usize| r[i].as_f64().unwrap() as f32;
        let (p, k) = (w.place().unwrap(), w.scale());
        // His tail is on the left: there are 40 dots of him, and 30 on the right.
        ((p.left as f32 + (n(0) + n(2) * 4.0 / 7.0) * k, p.top as f32 + (n(1) + n(3)) * k), k, (n(2), n(3)))
    })
}
/// The window he is in, as a number.
fn his() -> isize {
    get(|_| {
        let r = window::find("fox").expect("he isn't there").place().unwrap();
        ours().into_iter().find(|w| w.1 == r).map_or(0, |w| w.0.0 as isize)
    })
}
fn near(a: (f32, f32), b: (f32, f32), by: f32) -> bool {
    (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by
}

fn main() {
    let to = PathBuf::from(std::env::args().nth(1).expect("which folder?"));
    let secs: f64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let pulls = std::env::args().nth(3).and_then(|s| s.parse().ok());
    std::fs::create_dir_all(&to).unwrap();
    base::lab::set(base::lab::Lab { dir: Some(to.join("app")), ..Default::default() });
    face::cards::quiet::pretend(Some(Default::default()));
    let screen = |id: &str, main, l, t, w, h, scale: f32| Screen { id: id.into(), main, all: RECT { left: l, top: t, right: l + w, bottom: t + h }, free: RECT { left: l, top: t, right: l + w, bottom: t + h - (48.0 * scale) as i32 }, scale };
    // A big one at 150 %, and a smaller one at 100 % on its left, a little lower.
    let both = vec![screen("one", true, 0, 0, 2560, 1440, 1.5), screen("two", false, -1920, 200, 1920, 1080, 1.0)];
    kit::text::warm();
    let hub = Rc::new(App { made: Made::default(), quiet: Default::default() });
    hub.change(&mut |s| s.look.floating_fox = true);
    window::pretend_screens(Some(both.clone()));
    window::pretend_mouse(Some((1200, 300)));
    window::style(&NIGHT, false);
    ALL.set(Some(Rc::new(All { face: face::Face::new(hub.clone()), hub })));
    let end = to.join("roam.txt");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(|| walk(&to, secs, pulls, both));
        if let Err(e) = r {
            note(format!("FAILED: {}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()));
        }
        let _ = tx.send(());
        kit::quit();
    });
    kit::run();
    rx.recv().unwrap();
    std::fs::write(end, &*NOTES.lock().unwrap()).unwrap();
}

/// With `pulls` only the way out of the panel and back into it, so many times.
fn walk(to: &std::path::Path, secs: f64, pulls: Option<usize>, both: Vec<Screen>) {
    let shot = |name: &str| {
        let p = to.join(format!("{name}.png"));
        get(move |_| window::find("fox").is_some_and(|w| w.shot_to(&p)));
    };
    wait(300);
    get(|a| a.face.pet(true));
    wait(500);
    let home = him();
    assert!((home.0.1 - 1368.0).abs() < 2.0 && home.1 == 1.5, "he stands on the taskbar: {home:?}");
    shot("taskbar");

    // Out of the panel in one movement. First to the middle of the screen, then back into the panel.
    let pull = |to: Option<(i32, i32)>, beyond: i32| {
        get(|a| a.face.panel(None));
        wait(600);
        soon(true, false, "before he is pulled out".into());
        let seat = || {
            get(|_| {
                let w = window::find("panel").unwrap();
                let v: serde_json::Value = serde_json::from_str(&w.tree()).unwrap();
                let r = v["widgets"].as_array().unwrap().iter().find(|x| x["id"] == "fox").unwrap()["rect"].clone();
                let (p, k) = (w.place().unwrap(), w.scale() as f64);
                let n = |i: usize| r[i].as_f64().unwrap();
                ((p.left as f64 + (n(0) + n(2) / 2.0) * k) as i32, (p.top as f64 + (n(1) + n(3) / 2.0) * k) as i32)
            })
        };
        // Right after it opens the carpet is on its way to its place, and he with it. A hand takes him when he sits there.
        let mut from = seat();
        for _ in 0..40 {
            if std::env::var_os("WL_HASTY").is_some() {
                break;
            }
            wait(120);
            let was = std::mem::replace(&mut from, seat());
            if (was.0 - from.0).abs() <= 6 && (was.1 - from.1).abs() <= 6 {
                break;
            }
        }
        // When the panel gets the keyboard while somebody holds him in it already, Windows takes the mouse away. A hand takes him once more.
        let holds = || get(|_| !unsafe { GetCapture() }.is_invalid());
        let mut p = from;
        for time in 1.. {
            mouse(from.0, from.1);
            button(true);
            while !get(|_| face::roam::carried()) && holds() && p.0 > from.0 - 1500 {
                p.0 -= 24;
                mouse(p.0, p.1);
                wait(12);
            }
            if get(|_| face::roam::carried()) {
                break;
            }
            let (held, keyboard) = (holds(), get(|_| !unsafe { GetFocus() }.is_invalid()));
            button(false);
            assert!(!held && time < 3, "he never leaves the panel, time {time}. The mouse is still held: {held}, the panel has the keyboard: {keyboard}. He was taken at {from:?} and is at {:?}. The last wishes: {:?}", seat(), get(|a| a.hub.made.sent.borrow().iter().rev().take(4).map(|c| format!("{c:?}")).collect::<Vec<_>>()));
            note(format!("Windows took the mouse away while he was held in the panel, {} units on the way. The panel has the keyboard: {keyboard}", from.0 - p.0));
            p = from;
            wait(300);
        }
        wait(200);
        assert!(open("fox") && open("panel"), "he is on the screen, and the panel is still there");
        // Back into the panel, or only so many units over its edge.
        let edge = get(|_| window::find("panel").map(|w| (w.place().unwrap().left, w.scale())).unwrap());
        let goal = to.unwrap_or(if beyond > 0 { (edge.0 - (beyond as f32 * edge.1) as i32, from.1 - 40) } else { (from.0, from.1 - 40) });
        moves(p, goal, 300);
        assert!((him().0.0 - goal.0 as f32).abs() < 30.0, "he hangs from the hand: {:?}", him());
        let (window, out) = (his(), to.is_some());
        button(false);
        // He doesn't blink: it's the same window all the time, or it's gone at once.
        for i in 0..60 {
            if out {
                assert_eq!(his(), window, "{} ms after the button went up he is in another window", i * 15);
            } else {
                assert!(!open("fox") && !get(move |_| ours().iter().any(|w| w.0.0 as isize == window)), "he is there twice");
            }
            wait(15);
        }
    };
    if let Some(n) = pulls {
        for _ in 0..n {
            // First he is at home and only slips over the edge, then he is outside and comes in with the panel.
            get(|a| a.hub.change(&mut |s| s.look.floating_fox = false));
            wait(400);
            for (to, beyond) in [(None, 25), (Some((1300, 600)), 0), (None, 0)] {
                pull(to, beyond);
                if to.is_none() {
                    get(|_| window::find("panel").unwrap().close());
                    wait(700);
                }
            }
        }
        return note(format!("out of the panel, and back into it: {n} times"));
    }

    // It never takes the keyboard, and lies above everything else.
    let style = get(|_| ours().first().map_or(0, |w| unsafe { GetWindowLongPtrW(w.0, GWL_EXSTYLE) } as u32));
    assert!(style & WS_EX_NOACTIVATE.0 != 0 && style & WS_EX_TOPMOST.0 != 0, "{style:x}");

    // A click opens the panel, and he goes home into it. When that closes, he is back in his place.
    let at = (home.0.0 as i32, home.0.1 as i32 - 50);
    for round in 0..6 {
        moves((1200, 300), at, 60);
        button(true);
        button(false);
        wait(900);
        soon(true, false, format!("round {round}, he went home"));
        get(move |a| if round % 2 == 0 { a.face.panel(None) } else { window::find("panel").unwrap().close() });
        wait(700);
        soon(false, true, format!("round {round}, he is back"));
        assert!(near(him().0, home.0, 2.0), "round {round}: in the same place, {:?}", him());
    }
    note("a click, the panel, and back again: 6 times".into());

    // Many people double-click everything. He stands by the clock, where the panel opens over him, and somewhere else. The second click
    // hits him or the panel, which doesn't hear it, and never the program below.
    for (part, x) in [(0.93, 2560.0 * 0.93), (0.4, 2560.0 * 0.4)] {
        get(move |a| a.hub.change(&mut |s| s.look.fox_at = Some(base::settings::Perch { screen: "one".into(), x: part, y: 1.0 })));
        wait(500);
        let at = him();
        assert!((at.0.0 - x).abs() < 3.0, "{at:?}");
        // Later than half a second it's a click of its own. Only over there: by the clock it's meant for the panel.
        for between in [90, 200, 330, 440, 500, 540].into_iter().filter(|b| *b < 500 || part < 0.9) {
            let before = get(|a| a.hub.made.sent.borrow().len());
            moves((1200, 300), (at.0.0 as i32, at.0.1 as i32 - 60), 60);
            wait(120);
            button(true);
            button(false);
            wait(between - 60);
            let ours = get(move |_| {
                let (x, y) = window::mouse().unwrap();
                let fox = window::find("fox").and_then(|w| w.place());
                let top = ours().into_iter().find(|w| (w.1.left..w.1.right).contains(&x) && (w.1.top..w.1.bottom).contains(&y));
                top.is_some_and(|w| Some(w.1) == fox || part > 0.9)
            });
            assert!(ours || between >= 500, "{between} ms after the first click another program gets the second one at {part}");
            button(true);
            button(false);
            wait(1000);
            let sent = get(move |a| a.hub.made.sent.borrow()[before..].iter().map(|c| format!("{c:?}")).filter(|c| !c.contains("Watch(")).collect::<Vec<_>>());
            assert_eq!(sent, ["App(Panel)"], "a double click with {between} ms at {part}");
            soon(true, false, format!("a double click with {between} ms at {part}, he went home"));
            get(|a| a.face.panel(None));
            wait(700);
            soon(false, true, format!("a double click with {between} ms at {part}, he is back"));
        }
    }
    get(|a| a.hub.change(&mut |s| s.look.fox_at = None));
    wait(400);
    note("a double click, slow and quick, by the clock and elsewhere: 10 times".into());

    // Carried into the middle of the other screen, which has another scale. He stays as big as he is.
    let drag = |from: (i32, i32), to: (i32, i32), ms: u64| {
        mouse(from.0, from.1);
        wait(60);
        button(true);
        moves(from, to, ms);
        wait(80);
        button(false);
        wait(700);
    };
    let grab = || {
        let h = him();
        (h.0.0 as i32, (h.0.1 - 40.0 * h.1) as i32)
    };
    drag(grab(), (-900, 700), 500);
    let there = him();
    assert!(there.1 == 1.0 && there.0.0 < -850.0 && there.0.0 > -950.0 && (770.0..820.0).contains(&there.0.1), "{there:?}");
    assert!((there.2.0 - home.2.0).abs() < 1.5 && (there.2.1 - home.2.1).abs() < 1.5, "as big as before: {:?} {:?}", there.2, home.2);
    assert!(!open("panel"), "carrying isn't a click");
    shot("second-screen");
    note(format!("carried to the second screen: {there:?}"));

    // The screen is gone, and comes back.
    let one = both[..1].to_vec();
    get(move |a| {
        window::pretend_screens(Some(one));
        a.face.pet(true);
        a.face.changed();
    });
    wait(400);
    assert!(near(him().0, home.0, 200.0) && him().1 == 1.5, "back on the taskbar of the main one: {:?}", him());
    let all = both.clone();
    get(move |a| {
        window::pretend_screens(Some(all));
        a.face.changed();
    });
    wait(400);
    assert!(near(him().0, there.0, 2.0), "and there again: {:?}", him());
    note("the second screen went and came back".into());

    // Two small buttons above him, one decibel at a time.
    let h = him();
    mouse(h.0.0 as i32, h.0.1 as i32 - 30);
    wait(500);
    wait(400);
    shot("near");
    let place = |id: &'static str| {
        get(move |_| {
            let w = window::find("fox").unwrap();
            let v: serde_json::Value = serde_json::from_str(&w.tree()).unwrap();
            let r = v["widgets"].as_array().unwrap().iter().find(|x| x["id"] == id).unwrap_or_else(|| panic!("no {id}"))["rect"].clone();
            let (p, k) = (w.place().unwrap(), w.scale() as f64);
            let n = |i: usize| r[i].as_f64().unwrap();
            ((p.left as f64 + (n(0) + n(2) / 2.0) * k) as i32, (p.top as f64 + (n(1) + n(3) / 2.0) * k) as i32)
        })
    };
    let before = get(|a| a.hub.made.loudness.get());
    for (id, n) in [("quieter", 3), ("louder", 1)] {
        let p = place(id);
        moves((h.0.0 as i32, h.0.1 as i32 - 30), p, 60);
        for _ in 0..n {
            button(true);
            button(false);
        }
    }
    let after = get(|a| a.hub.made.loudness.get());
    assert_eq!(after, before - 2.0, "three down and one up");
    assert!(near(him().0, there.0, 2.0) && !open("panel"), "the buttons are no clicks on him");
    note(format!("the limit: {before} to {after} dB"));

    // Something fills his screen, and only the other one.
    get(|a| {
        face::cards::quiet::pretend(Some(face::cards::quiet::Seen { covered: true, ..Default::default() }));
        a.face.pet(false);
    });
    wait(400);
    assert!(!open("fox"), "a film fills the screen");
    get(|a| {
        face::cards::quiet::pretend(Some(Default::default()));
        a.face.pet(false);
    });
    wait(400);
    assert!(open("fox"), "a game on the main screen doesn't matter on the other one");
    get(|a| a.face.pet(true));

    // How much of the processor he needs while he only sits there.
    let measure = |what: &str| {
        wait(1500);
        let from = cpu();
        std::thread::sleep(Duration::from_secs_f64(secs));
        format!("{what}: {:.2} % of one core", (cpu() - from) / secs * 100.0)
    };
    mouse(1200, 300);
    note(measure("with music and the limit"));
    get(|a| a.hub.change(&mut |s| s.look.fox_numbers = Some(true)));
    note(measure("with music and everything"));
    get(|a| a.hub.change(&mut |s| s.look.fox_numbers = None));
    get(|a| a.hub.quiet.set(true));
    wait(25_000);
    note(measure("asleep"));
    shot("asleep");
    get(|a| {
        a.hub.quiet.set(false);
        a.hub.change(&mut |s| s.look.fox_numbers = None);
        window::style(&NIGHT, true);
    });
    note(measure("holding still"));
    get(|_| window::style(&NIGHT, false));
    wait(300);

    // Onto the taskbar of the second screen, and home onto the first one.
    drag(grab(), (-300, 1180), 300);
    let edge = him();
    assert!((edge.0.1 - 1232.0).abs() < 2.0, "he stands on the edge of the taskbar: {edge:?}");
    drag(grab(), (1100, 1300), 300);
    assert!((him().0.1 - 1368.0).abs() < 2.0 && (him().0.0 - 1100.0).abs() < 4.0, "{:?}", him());

    // A slip of the hand: a little over the edge, and let go there. Nothing has happened, also in the settings.
    get(|a| a.hub.change(&mut |s| (s.look.floating_fox, s.look.fox_at) = (false, None)));
    wait(400);
    soon(false, false, "he is at home".into());
    pull(None, 25);
    assert!(!open("fox") && open("panel"), "he fell back into the panel");
    get(|a| assert!(!a.hub.settings().look.floating_fox && a.hub.settings().look.fox_at.is_none(), "nobody has let him out"));
    get(|_| window::find("panel").unwrap().close());
    wait(700);
    assert!(!open("fox"), "and he stays at home");
    get(|a| a.hub.change(&mut |s| s.look.floating_fox = true));
    wait(400);
    soon(false, true, "he is outside again".into());

    pull(Some((1300, 600)), 0);
    assert!(open("fox") && !open("panel") && near(him().0, (1300.0, 700.0), 60.0), "he moved out: {:?}", him());
    shot("pulled-out");
    pull(None, 0);
    assert!(!open("fox") && open("panel"), "brought back: he is at home, and the panel stays");
    get(|_| window::find("panel").unwrap().close());
    wait(700);
    assert!(open("fox") && near(him().0, (1300.0, 700.0), 60.0), "his place is the old one: {:?}", him());
    note("out of the panel, and back into it".into());

    // Called back in the settings, and everything closes.
    get(|a| {
        a.hub.change(&mut |s| s.look.floating_fox = false);
        a.face.pet(true);
    });
    wait(400);
    assert!(!open("fox"));
    get(|a| {
        a.hub.change(&mut |s| s.look.floating_fox = true);
        a.face.pet(true);
    });
    wait(400);
    assert!(open("fox"));
    get(|a| a.face.panel(None));
    wait(400);
    get(|a| a.face.close_all());
    wait(900);
    assert!(get(|_| window::names()).is_empty(), "nothing comes back by itself: {:?}", get(|_| window::names()));
    note(format!("the windows answered after {} ms at the latest", STOOD.load(std::sync::atomic::Ordering::Relaxed)));
    let watching: Vec<bool> = get(|a| a.hub.made.sent.borrow().iter().filter_map(|c| if let Cmd::Loud(LoudCmd::Watch(on)) = c { Some(*on) } else { None }).collect());
    assert_eq!(watching.last(), Some(&false), "nobody watches the levels any more");
    note("everything closed".into());
}
