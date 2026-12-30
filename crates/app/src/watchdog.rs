//! Watches how much of the processor we use ourselves (13.5). We run with a high priority, so a mistake of ours could slow the whole PC
//! down, for hours, without anybody knowing who it is. Every half minute one look at our own clock, which costs nothing.
//!
//! Too much for half a minute while no window is open: the priority goes down, the log gets the names of the busy threads, and the
//! program starts anew, because a thread that runs wild can't be stopped. If it happens again, it stays at normal priority and says so.
use crate::{autostart, core::Core, keeper, os, ui};
use base::{say, win::Own};
use std::{
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering::*},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, Threading::*},
};

/// This part of one core is too much. With sound playing we need 2 %.
const MUCH: f64 = 0.3;
const EVERY: Duration = Duration::from_secs(30);
/// The program was started anew because of this.
pub const CALM: &str = "--calm";

/// It was too much twice. For the checks page.
pub static TWICE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Fine,
    First,
    Again,
}
/// The rule, with made-up time in tests.
#[derive(Default)]
pub struct Watch {
    last: Option<(f64, f64)>,
    before: bool,
}
impl Watch {
    pub fn new(before: bool) -> Watch {
        Watch { last: None, before }
    }
    /// `at` and `used` in seconds: the time that has passed, and the processor time until now. `busy` = a window is open, asked only when
    /// it matters: whoever moves pictures may use more.
    pub fn look(&mut self, at: f64, used: f64, busy: impl FnOnce() -> bool) -> Verdict {
        let Some((t, u)) = self.last.replace((at, used)) else { return Verdict::Fine };
        // A look that came much too early says nothing.
        if at - t < 1.0 || (used - u) / (at - t) < MUCH || busy() {
            return Verdict::Fine;
        }
        if std::mem::replace(&mut self.before, true) { Verdict::Again } else { Verdict::First }
    }
}

struct Dog {
    core: Arc<Core>,
    watch: Mutex<Watch>,
    began: Instant,
}
static DOG: OnceLock<Dog> = OnceLock::new();

pub fn start(core: &Arc<Core>, before: bool) {
    if DOG.set(Dog { core: core.clone(), watch: Mutex::new(Watch::new(before)), began: Instant::now() }).is_err() {
        return;
    }
    #[cfg(feature = "lab")]
    let every = if std::env::args().any(|a| a == "--impatient") { Duration::from_secs(2) } else { EVERY };
    #[cfg(not(feature = "lab"))]
    let every = EVERY;
    unsafe {
        let Ok(t) = CreateThreadpoolTimer(Some(tick), None, None) else { return };
        let due = -((every.as_nanos() / 100) as i64);
        let due = FILETIME { dwLowDateTime: due as u32, dwHighDateTime: (due >> 32) as u32 };
        // Windows may do it together with something else, so it never wakes the PC only for us.
        SetThreadpoolTimer(t, Some(&due), every.as_millis() as u32, Some(every.as_millis() as u32 / 4));
    }
}

unsafe extern "system" fn tick(_: PTP_CALLBACK_INSTANCE, _: *mut core::ffi::c_void, _: PTP_TIMER) {
    let Some(d) = DOG.get() else { return };
    let Ok(mut w) = d.watch.try_lock() else { return };
    // A window thread that doesn't answer is no excuse, it's rather the reason.
    let open = || ui::get(Duration::from_secs(1), |u| u.face.open().iter().any(|w| w != "fox")).unwrap_or(false);
    match w.look(d.began.elapsed().as_secs_f64(), os::used().0, open) {
        Verdict::Fine => {}
        Verdict::First => {
            calm_down();
            start_anew(&d.core);
        }
        Verdict::Again => {
            calm_down();
            if !TWICE.swap(true, Relaxed) {
                d.core.changed();
            }
        }
    }
}

fn calm_down() {
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
    }
    let a = threads();
    std::thread::sleep(Duration::from_secs(1));
    let mut busy: Vec<(f64, String)> = threads().into_iter().map(|(id, name, used)| (used - a.iter().find(|x| x.0 == id).map_or(0.0, |x| x.2), name)).filter(|x| x.0 > 0.02).collect();
    busy.sort_by(|a, b| b.0.total_cmp(&a.0));
    let list: Vec<_> = busy.iter().take(5).map(|(p, n)| format!("{n} {:.0} %", p * 100.0)).collect();
    say!("app", "we use too much of the processor: {}", if list.is_empty() { "it's over already".into() } else { list.join(", ") });
}

/// Our threads: number, name, processor time in seconds.
fn threads() -> Vec<(u32, String, f64)> {
    let mut all = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).map(Own) else { return all };
        let mut e = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut more = Thread32First(s.0, &mut e).is_ok();
        while more {
            if e.th32OwnerProcessID == std::process::id() {
                if let Ok(h) = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, e.th32ThreadID).map(Own) {
                    let name = GetThreadDescription(h.0).map(|p| {
                        let t = p.to_string().unwrap_or_default();
                        LocalFree(Some(HLOCAL(p.0.cast())));
                        t
                    }).unwrap_or_default();
                    let (mut a, mut b, mut kernel, mut user) = Default::default();
                    let _ = GetThreadTimes(h.0, &mut a, &mut b, &mut kernel, &mut user);
                    let s = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
                    all.push((e.th32ThreadID, if name.is_empty() { format!("thread {}", e.th32ThreadID) } else { name }, s(kernel) + s(user)));
                }
            }
            more = Thread32Next(s.0, &mut e).is_ok();
        }
    }
    all
}

/// The new copy waits until we are gone, see `line::LEAVING`.
fn start_anew(core: &Arc<Core>) {
    say!("app", "starting anew because of that");
    core.leaving.store(true, Release);
    let mut args = vec![keeper::AGAIN.to_string(), autostart::QUIET.to_string(), CALM.to_string()];
    args.extend(keeper::lab_args(base::lab::lab()));
    if let Err(e) = os::launch(&os::me(), &args) {
        core.leaving.store(false, Release);
        return say!("app", "that didn't work: {e}");
    }
    ui::quit();
    std::thread::sleep(Duration::from_secs(12));
    // The window thread itself runs wild. The keeper cleans up behind us.
    say!("app", "it doesn't end by itself");
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0xC000_0120);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_a_minute_of_too_much() {
        let mut w = Watch::new(false);
        let mut at = |t: f64, used: f64, open: bool| w.look(t, used, || open);
        assert_eq!(at(0.0, 1.0, false), Verdict::Fine);
        assert_eq!(at(30.0, 1.6, false), Verdict::Fine, "2 % is what we need while sound plays");
        assert_eq!(at(60.0, 13.0, true), Verdict::Fine, "a window is open");
        assert_eq!(at(90.0, 25.0, false), Verdict::First);
        assert_eq!(at(90.2, 25.2, false), Verdict::Fine, "too early to say");
        assert_eq!(at(120.0, 37.0, false), Verdict::Again);
        // The PC slept for hours in between.
        assert_eq!(at(9000.0, 50.0, false), Verdict::Fine);
        assert_eq!(Watch::new(true).look(0.0, 0.0, || false), Verdict::Fine);
    }
    #[test]
    fn it_knows_who_is_busy() {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let t = std::thread::Builder::new().name("wild one".into()).spawn(move || while !s.load(Relaxed) {}).unwrap();
        // On a busy PC it can take a while until it gets its turn.
        let busy = |all: &[_]| all.iter().any(|x: &(u32, String, f64)| x.1 == "wild one" && x.2 > 0.01);
        let mut all = threads();
        for _ in 0..200 {
            if busy(&all) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            all = threads();
        }
        stop.store(true, Relaxed);
        t.join().unwrap();
        assert!(busy(&all), "{all:?}");
    }
}
