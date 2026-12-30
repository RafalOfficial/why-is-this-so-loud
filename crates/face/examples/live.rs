//! Opens the real panel with a made-up app behind it, several times, inside of the real message loop, and measures:
//! `live SECONDS FILE`. Meant for an invisible desktop.
use base::demo::Made;
use std::{cell::RefCell, rc::Rc, time::Duration};
use windows::Win32::{Foundation::FILETIME, System::{ProcessStatus::*, Threading::*}};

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
thread_local!(static ALL: RefCell<Option<(Rc<face::Face>, String, f64)>> = const { RefCell::new(None) });
fn with(f: impl FnOnce(&face::Face, &mut String, &mut f64) + Send + 'static, wait: u64) {
    kit::post(move || ALL.with_borrow_mut(|a| if let Some((x, o, c)) = a { f(&x.clone(), o, c) }));
    std::thread::sleep(Duration::from_millis(wait));
}

fn main() {
    let secs: f32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5.0);
    let to = std::env::args().nth(2).unwrap_or("live.txt".into());
    let face = Rc::new(face::Face::new(Rc::new(Made::default())));
    let start = kit::clock();
    let before = memory();
    kit::text::warm();
    let first = format!("before the first window: {before:.1} MB, with fonts {:.1} MB, loading them took {:.0} ms\n", memory(), (kit::clock() - start) * 1000.0);
    ALL.set(Some((face, first, 0.0)));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        let value = |f: &face::Face| -> serde_json::Value { serde_json::from_str(&f.tree("panel").unwrap_or_default()).unwrap_or_default() };
        for i in 0..5 {
            with(|f, _, _| f.panel(None), 900);
            with(move |f, o, _| *o += &format!("opening the panel, time {}: {:.1} ms\n", i + 1, value(f)["opened_ms"].as_f64().unwrap_or(-1.0)), 10);
            if i < 4 {
                with(|f, _, _| f.close_all(), 700);
            }
        }
        with(|_, _, c| *c = cpu(), (secs * 1000.0) as u64);
        with(move |f, o, c| {
            let v = value(f);
            *o += &format!("open for {secs} s: {:.1} % of one core, {:.1} MB, slowest picture {:.1} ms, {} widgets\n", (cpu() - *c) / secs as f64 * 100.0, memory(), v["slowest_ms"].as_f64().unwrap_or(-1.0), v["widgets"].as_array().map_or(0, |a| a.len()));
            f.close_all();
        }, 1500);
        with(|_, _, c| *c = cpu(), 4000);
        with(|_, o, c| *o += &format!("after closing: {:.1} MB, {:.2} % of one core\n", memory(), (cpu() - *c) / 4.0 * 100.0), 10);
        kit::quit();
    });
    kit::run();
    ALL.with_borrow(|a| std::fs::write(to, &a.as_ref().unwrap().1)).unwrap();
}
