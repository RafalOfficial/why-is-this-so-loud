//! Real windows: how quickly they come, what they cost while they are open, and what a screen reader gets to hear.
//! Meant for an invisible desktop, so that nobody sees them.
use crate::stage::World;
use base::{demo::PAIR, hub::*, pods::*};
use face::cards;
use kit::{clock, window};
use std::{cell::RefCell, fmt::Write, rc::Rc, time::Duration};
use windows::{
    Win32::{
        Foundation::{FILETIME, RECT},
        System::{Com::*, ProcessStatus::*, Threading::*},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::*,
};

fn cpu() -> f64 {
    unsafe {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        let _ = GetProcessTimes(GetCurrentProcess(), a, b, c, d);
        let f = |t: &FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
        f(&t[2]) + f(&t[3])
    }
}
fn memory() -> f64 {
    unsafe {
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut _, m.cb);
        m.PrivateWorkingSetSize as f64 / 1e6
    }
}

struct Run {
    hub: Rc<World>,
    out: String,
    mark: f64,
}
thread_local!(static RUN: RefCell<Option<Run>> = const { RefCell::new(None) });
/// Does something on the thread of the windows, and waits.
fn with(wait: u64, f: impl FnOnce(&mut Run) + Send + 'static) {
    kit::post(move || {
        // Not borrowed while windows open: they draw, and drawing looks at the hub only.
        let mut r = RUN.take().expect("no run");
        f(&mut r);
        RUN.set(Some(r));
    });
    std::thread::sleep(Duration::from_millis(wait));
}
fn value(w: &str, key: &str) -> f64 {
    window::find(w).and_then(|w| serde_json::from_str::<serde_json::Value>(&w.tree()).ok()).and_then(|v| v[key].as_f64()).unwrap_or(-1.0)
}
fn close() {
    window::names().into_iter().filter_map(window::find).for_each(|w| w.close());
}

/// From the moment another thread asks for it until it's drawn and shown, five times. Then how even the pictures came.
fn times(name: &'static str, what: fn() -> Show, window: &'static str) {
    for i in 0..5 {
        let asked = clock();
        with(1100, move |r| {
            r.hub.looked.borrow_mut().clear();
            let began = clock();
            cards::show_asked(r.hub.clone(), what(), None);
            let _ = write!(r.out, "{name} {}: {:.1} ms (waited {:.1}, opened {:.1})", i + 1, (clock() - asked) * 1000.0, (began - asked) * 1000.0, (clock() - began) * 1000.0);
        });
        with(400, move |r| {
            let v = r.hub.looked.borrow();
            let gaps: Vec<f64> = v.windows(2).map(|w| (w[1] - w[0]) * 1000.0).filter(|g| *g > 0.5).collect();
            let first: Vec<f64> = gaps.iter().copied().take(40).collect();
            let mean = first.iter().sum::<f64>() / first.len().max(1) as f64;
            let _ = writeln!(r.out, ", {} pictures in the first second, {mean:.1} ms apart, at most {:.1}, slowest to draw {:.1} ms", gaps.len() + 1, first.iter().fold(0.0f64, |a, b| a.max(*b)), value(window, "slowest_ms"));
            drop(v);
            close();
        });
    }
}

fn measure() {
    with(300, |r| {
        let (m, t) = (memory(), clock());
        kit::text::warm();
        let _ = writeln!(r.out, "memory before {m:.1} MB, with fonts {:.1} MB, loaded in {:.0} ms", memory(), (clock() - t) * 1000.0);
        window::style(&kit::DAY, false);
        base::Hub::change(&*r.hub, &mut |s| s.pods.card_seconds = 60);
    });
    times("card", || Show::Case(PAIR), "card");
    times("note", || Show::BatteryLow { address: PAIR, parts: vec![(Part::Left, 10)] }, "note");

    // What it costs. The card stays for a minute here.
    with(1500, |r| {
        r.mark = cpu();
        cards::show_asked(r.hub.clone(), Show::Case(PAIR), None);
    });
    let part = |name: &'static str, secs: f64| {
        with(0, move |r| {
            let _ = writeln!(r.out, "{name}: {:.1} % of one core over {secs} s, {} pictures, {:.1} MB", (cpu() - r.mark) / secs * 100.0, r.hub.looked.borrow().len(), memory());
            r.hub.looked.borrow_mut().clear();
            r.mark = cpu();
        });
    };
    part("card opening", 1.5);
    std::thread::sleep(Duration::from_secs(6));
    part("card at rest", 6.0);
    with(4000, |_| {
        window::find("card").map(|w| w.click("go"));
    });
    part("card connecting", 4.0);
    with(2000, |r| {
        r.hub.connected(true);
        window::redraw_all();
    });
    part("card connected", 2.0);
    with(1500, |r| {
        close();
        r.hub.connected(false);
    });
    with(3000, |r| {
        let _ = writeln!(r.out, "closed: {:.1} MB", memory());
        r.mark = cpu();
    });
    part("nothing open", 3.0);

    // The same with a full processor.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let busy: Vec<_> = (0..2 * std::thread::available_parallelism().map_or(6, |n| n.get()))
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut x = 1u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    x = std::hint::black_box(x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1));
                }
            })
        })
        .collect();
    times("full processor, card", || Show::Case(PAIR), "card");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    busy.into_iter().for_each(|b| b.join().unwrap());
}

/// Where card and note really are, for every place and size.
fn places() {
    use base::settings::{Place, Size};
    with(100, |r| {
        kit::text::warm();
        window::style(&kit::DAY, true);
        let mut a = RECT::default();
        let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut a as *mut _ as *mut _), Default::default()) };
        let _ = writeln!(r.out, "free part of the screen: {} {} {} {}", a.left, a.top, a.right, a.bottom);
    });
    for size in [Size::Small, Size::Normal, Size::Large] {
        for place in [Place::Tray, Place::TopLeft, Place::Top, Place::TopRight, Place::BottomLeft, Place::Bottom, Place::BottomRight, Place::Center] {
            for what in [Show::Case(PAIR), Show::Say("Bluetooth is off.".into())] {
                with(120, move |r| {
                    base::Hub::change(&*r.hub, &mut |s| (s.pods.card_place, s.pods.card_size) = (place, size));
                    cards::show_asked(r.hub.clone(), what, None);
                    let mut w = RECT::default();
                    let h = unsafe { FindWindowExW(None, None, w!("wl-window"), None) }.unwrap_or_default();
                    let mut pid = 0;
                    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
                    let mine = pid == std::process::id();
                    let _ = unsafe { GetWindowRect(h, &mut w) };
                    let _ = writeln!(r.out, "{size:?} {place:?} {:?}: {} {} to {} {}{}", window::names(), w.left, w.top, w.right, w.bottom, if mine { "" } else { " (somebody else's window)" });
                    close();
                });
            }
        }
    }
}

/// Opens cards and notes while another process listens as a screen reader would.
fn hear(file: &str) {
    let heard = format!("{file}.heard");
    let _ = std::fs::remove_file(&heard);
    let me = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(me).args(["--live", "listen", &heard]).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(2500));
    let say = |what: &'static str, wait: u64, f: fn(&mut Run)| {
        with(wait, move |r| {
            let _ = writeln!(r.out, "{:.2} {what}", clock());
            f(r);
        })
    };
    with(100, |_| {
        kit::text::warm();
        window::style(&kit::DAY, false);
    });
    // A screen reader has been running for a while. This one just started, so it gets something to warm up with.
    say("something to warm up with", 4000, |r| cards::show_asked(r.hub.clone(), Show::Several, None));
    with(1500, |_| close());
    say("the case opens", 2500, |r| cards::show_asked(r.hub.clone(), Show::Case(PAIR), None));
    say("Connect is pressed", 1500, |_| {
        window::find("card").map(|w| w.click("go"));
    });
    say("connected", 5000, |r| {
        r.hub.connected(true);
        window::redraw_all();
    });
    say("a note: low battery", 2500, |r| cards::show_asked(r.hub.clone(), Show::BatteryLow { address: PAIR, parts: vec![(Part::Left, 10)] }, None));
    say("another note takes its place", 7000, |r| cards::show_asked(r.hub.clone(), Show::Say("Bluetooth is off.".into()), None));
    for i in 0..10 {
        with(80, move |r| cards::show_asked(r.hub.clone(), Show::Volume { loudness: 60.0 + i as f32, part: 0.3 + i as f32 / 30.0, muted: false, ceiling: false, asked: true }, None));
    }
    std::thread::sleep(Duration::from_millis(2500));
    let _ = child.wait();
    let t = std::fs::read_to_string(&heard).unwrap_or_default();
    with(0, move |r| {
        let _ = writeln!(r.out, "\nheard by the other process:\n{t}");
    });
}

#[implement(IUIAutomationEventHandler)]
struct Ears(std::sync::Arc<std::sync::Mutex<String>>, String);
impl IUIAutomationEventHandler_Impl for Ears_Impl {
    fn HandleAutomationEvent(&self, e: Ref<IUIAutomationElement>, id: UIA_EVENT_ID) -> Result<()> {
        let name = unsafe { e.ok()?.CachedName() }.map(|n| n.to_string()).unwrap_or_default();
        let what = if id == UIA_LiveRegionChangedEventId { "says" } else { "event" };
        let mut t = self.0.lock().unwrap();
        let _ = writeln!(t, "{:.2} {what}: {name}", clock());
        let _ = std::fs::write(&self.1, &*t);
        Ok(())
    }
}
/// A screen reader listens to the whole desktop, but Windows refuses that on an invisible one. So this looks for our windows
/// and listens to each of them as soon as it's there.
fn listen(file: &str) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let text = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let h: IUIAutomationEventHandler = Ears(text.clone(), file.into()).into();
        let mut known: Vec<isize> = vec![];
        let end = clock() + 30.0;
        while clock() < end {
            let mut w = FindWindowExW(None, None, w!("wl-window"), None).unwrap_or_default();
            while !w.is_invalid() {
                if !known.contains(&(w.0 as isize)) {
                    known.push(w.0 as isize);
                    let t = clock();
                    let e = a.ElementFromHandle(w);
                    let asked = clock();
                    let r = e.and_then(|e| {
                        // The name comes along with the event, so nobody has to ask the window for it.
                        let c = a.CreateCacheRequest()?;
                        c.AddProperty(UIA_NamePropertyId)?;
                        a.AddAutomationEventHandler(UIA_LiveRegionChangedEventId, &e, TreeScope_Subtree, &c, &h)
                    });
                    let _ = writeln!(text.lock().unwrap(), "{t:.2} a window: answered after {:.0} ms, listening after {:.0} ms, {r:?}", (asked - t) * 1000.0, (clock() - t) * 1000.0);
                }
                w = FindWindowExW(None, Some(w), w!("wl-window"), None).unwrap_or_default();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = std::fs::write(file, &*text.lock().unwrap());
    }
}

pub fn run(a: &[String]) {
    let (mode, file) = (a[0].clone(), a[1].clone());
    if mode == "listen" {
        return listen(&file);
    }
    RUN.set(Some(Run { hub: World::new(false), out: String::new(), mark: 0.0 }));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        match mode.as_str() {
            "hear" => hear(&file),
            "places" => places(),
            _ => measure(),
        }
        with(0, move |r| std::fs::write(file, &r.out).unwrap());
        kit::quit();
    });
    kit::run();
}
