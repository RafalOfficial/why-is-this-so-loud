//! The real windows inside of the real message loop, with a made-up app behind them: `pages live FILE`. Measures how quickly they
//! open and what they cost. Meant for a desktop of its own, where nobody sees it.
use base::{demo::Made, hub::Page};
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};
use windows::Win32::{
    Foundation::FILETIME,
    System::{ProcessStatus::*, Threading::*},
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

struct All {
    face: face::Face,
    out: String,
    cpu: f64,
}
thread_local!(static ALL: RefCell<Option<All>> = const { RefCell::new(None) });
fn with(f: impl FnOnce(&mut All) + Send + 'static, wait: u64) {
    kit::post(move || {
        ALL.with_borrow_mut(|a| {
            if let Some(a) = a {
                f(a);
            }
        })
    });
    std::thread::sleep(Duration::from_millis(wait));
}

pub fn run(to: PathBuf) {
    base::lab::set(base::lab::Lab { dir: Some(to.with_file_name("app")), ..Default::default() });
    kit::text::warm();
    ALL.set(Some(All { face: face::Face::new(Rc::new(Made::default())), out: format!("before the first window: {:.1} MB\n", memory()), cpu: 0.0 }));
    let end = to.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        let value = |a: &All, w: &str| -> serde_json::Value { serde_json::from_str(&a.face.tree(w).unwrap_or_default()).unwrap_or_default() };
        for (page, name, secs) in [(Page::Loudness, "Loudness", 4u64), (Page::Programs, "Programs, four of them playing", 6), (Page::Headphones, "Headphones", 4), (Page::Look, "Look", 4), (Page::About, "About", 4)] {
            with(move |a| a.face.settings(page), 1200);
            with(|a| a.cpu = cpu(), secs * 1000);
            let shot = to.with_file_name(format!("live-{page:?}.png"));
            with(
                move |a| {
                    let v = value(a, "settings");
                    let used = (cpu() - a.cpu) / secs as f64 * 100.0;
                    a.out += &format!("{name}: {used:.1} % of one core, {:.1} MB, opened in {:.1} ms, slowest picture {:.1} ms\n", memory(), v["opened_ms"].as_f64().unwrap_or(-1.0), v["slowest_ms"].as_f64().unwrap_or(-1.0));
                    a.face.shot("settings", &shot);
                },
                100,
            );
        }
        with(|a| a.face.close_all(), 800);
        with(|a| a.face.first_run(), 1500);
        with(|a| a.cpu = cpu(), 4000);
        with(
            move |a| {
                let v = value(a, "first-run");
                let used = (cpu() - a.cpu) / 4.0 * 100.0;
                a.out += &format!("first run: {used:.1} % of one core, {:.1} MB, opened in {:.1} ms, slowest picture {:.1} ms\n", memory(), v["opened_ms"].as_f64().unwrap_or(-1.0), v["slowest_ms"].as_f64().unwrap_or(-1.0));
                a.face.close_all();
            },
            1500,
        );
        with(|a| a.cpu = cpu(), 3000);
        with(|a| a.out += &format!("everything closed: {:.2} % of one core, {:.1} MB\n", (cpu() - a.cpu) / 3.0 * 100.0, memory()), 50);
        kit::quit();
    });
    kit::run();
    ALL.with_borrow(|a| std::fs::write(end, &a.as_ref().unwrap().out)).unwrap();
}
