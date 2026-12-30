//! The keeper: this same program once more, tiny and asleep, until the app ends. If the app said goodbye, so does the keeper.
//! If not, it gives every program its own slider back, because Windows would remember the lowered ones for good, and starts the app again.
use crate::{os, power, state};
use base::{lab::Lab, say, win::Own};
use serde::{Deserialize, Serialize};
use std::sync::{
    Mutex,
    atomic::{AtomicU32, Ordering::Relaxed},
};
use windows::{
    Win32::{Foundation::*, Security::SECURITY_ATTRIBUTES, System::Threading::*},
    core::{HSTRING, PWSTR},
};

pub const WORD: &str = "--keeper";
/// The app was started by the keeper.
pub const AGAIN: &str = "--again";
/// The app ends with this when a part hangs that still had something to put back. The keeper does it then.
pub const UNFINISHED: i32 = 12;
/// Windows ended the session, and everything was done for that. Whether the session really ends is another question.
pub const SESSION_OVER: i32 = 13;

/// Every app has a goodbye of its own, so a new one can't take away what the old one said.
fn goodbye_name(pid: u32) -> HSTRING {
    HSTRING::from(format!("Local\\WhyIsThisSoLoudGoodbye{}-{pid}", os::copy_name()))
}
/// Setup and removal hold this while they work: no keeper may start anything then.
fn stay_away_name() -> HSTRING {
    HSTRING::from(format!("Local\\WhyIsThisSoLoudStayAway{}", os::copy_name()))
}

// ── in the app ──────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// What we can tell the keeper: that nobody has to clean up behind us, and that we are meant to end. The events live as long as we do.
struct Signs {
    there: Option<Hired>,
    /// We are on our way out, so nobody has to be hired any more.
    over: bool,
}
struct Hired {
    bye: Own,
    meant: Own,
    /// Its process, which we watch as it watches us, and the number of that watch.
    process: Own,
    watch: usize,
}
impl Drop for Hired {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterWait(HANDLE(self.watch as *mut _));
        }
    }
}
static SIGNS: Mutex<Signs> = Mutex::new(Signs { there: None, over: false });
/// So many keepers have ended although we were still there.
static LOST: AtomicU32 = AtomicU32::new(0);
/// Its number, for measuring.
pub static PID: AtomicU32 = AtomicU32::new(0);

/// Starts the keeper. Without it everything works, only a crash would leave the sliders low until the next start.
pub fn start() {
    // Whoever quits right now waits until the keeper is there and can be told, or it's told before there is one.
    let mut s = SIGNS.lock().unwrap_or_else(|e| e.into_inner());
    if s.over {
        return;
    }
    match unsafe { hire() } {
        Ok((mut hired, pid)) => {
            let mut watch = HANDLE::default();
            match unsafe { RegisterWaitForSingleObject(&mut watch, hired.process.0, Some(lost), None, INFINITE, WT_EXECUTEONLYONCE | WT_EXECUTELONGFUNCTION) } {
                Ok(()) => hired.watch = watch.0 as usize,
                Err(e) => say!("keeper", "nobody watches it: {e}"),
            }
            s.there = Some(hired);
            PID.store(pid, Relaxed);
        }
        Err(e) => say!("keeper", "couldn't be started: {e}"),
    }
}
/// It has ended. When we are ending ourselves, that's how it should be. Otherwise somebody has cleared up in the Task Manager, and a
/// crash after that would leave every program low: a new one comes, but not for ever.
unsafe extern "system" fn lost(_: *mut core::ffi::c_void, _: bool) {
    if SIGNS.lock().is_ok_and(|s| s.over) {
        return;
    }
    let n = LOST.fetch_add(1, Relaxed) + 1;
    say!("keeper", "it was ended{}", if n > 5 { " again, so there is none any more" } else { ", a new one comes" });
    if n <= 5 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        start();
    }
}
/// It gets the three things it has to watch into its hands, and nothing else of ours. With names instead, an app that ends at once
/// would be gone before the keeper has found it.
unsafe fn hire() -> windows::core::Result<(Hired, u32)> {
    let handed_on = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    let bye = Own(CreateEventW(Some(&handed_on), true, false, &goodbye_name(std::process::id()))?);
    let meant = Own(CreateEventW(Some(&handed_on), true, false, None)?);
    let (us, mut app) = (GetCurrentProcess(), HANDLE::default());
    DuplicateHandle(us, us, us, &mut app, (PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION).0, true, DUPLICATE_HANDLE_OPTIONS(0))?;
    let app = Own(app);

    let mut n = 0;
    let _ = InitializeProcThreadAttributeList(None, 1, None, &mut n);
    let mut room = vec![0u64; n.div_ceil(8)];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
    InitializeProcThreadAttributeList(Some(list), 1, None, &mut n)?;
    let all = [bye.0, app.0, meant.0];
    UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(all.as_ptr().cast()), size_of_val(&all), None, None)?;

    let quoted = |a: &str| format!("\"{a}\"");
    let mut line = format!("{} {WORD} {} {} {}", quoted(&os::me().display().to_string()), bye.0.0 as usize, app.0.0 as usize, meant.0.0 as usize);
    for a in lab_args(base::lab::lab()) {
        line += &format!(" {}", quoted(&a));
    }
    let mut line = base::win::wide(&line);
    let mut start = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
    start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    let mut made = PROCESS_INFORMATION::default();
    let r = CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, true, CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT, None, None, &start.StartupInfo, &mut made);
    DeleteProcThreadAttributeList(list);
    r?;
    drop(Own(made.hThread));
    Ok((Hired { bye, meant, process: Own(made.hProcess), watch: 0 }, made.dwProcessId))
}
fn sign(which: impl Fn(&Hired) -> HANDLE) {
    let mut s = SIGNS.lock().unwrap_or_else(|e| e.into_inner());
    s.over = true;
    if let Some(there) = &s.there {
        unsafe {
            let _ = SetEvent(which(there));
        }
    }
}
/// The person wants us to end. Putting everything back takes a few seconds, and whatever happens to us in them is no reason to
/// come back.
pub fn meant_to_end() {
    sign(|h| h.meant.0);
}
/// From here on nobody has to clean up behind us.
pub fn goodbye() {
    sign(|h| h.bye.0);
}
/// Setup and removal: the keeper of this app leaves without a word.
pub fn dismiss(pid: u32) {
    unsafe {
        if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, &goodbye_name(pid)) {
            let e = Own(e);
            let _ = SetEvent(e.0);
        }
    }
}
/// As long as this lives, no keeper starts anything.
pub fn stay_away() -> Option<Own> {
    unsafe { CreateEventW(None, true, true, &stay_away_name()) }.ok().map(Own)
}

/// The test switch as arguments again, for a copy that has to work in the same folder.
pub fn lab_args(l: &Lab) -> Vec<String> {
    let mut a = vec![];
    let mut add = |name: &str, v: Option<String>| {
        if let Some(v) = v {
            a.extend([name.to_string(), v]);
        }
    };
    add("--lab-dir", l.dir.as_ref().map(|d| d.display().to_string()));
    add("--lab-output", l.output.clone());
    add("--lab-only", l.only.clone());
    add("--lab-door", l.door.clone());
    add("--lab-real", (!l.real.is_empty()).then(|| l.real.join(",")));
    a
}

// ── the keeper itself ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// How the app ended, for deciding whether to start it again.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum End {
    Crash,
    /// Somebody ended it on purpose, for example in the Task Manager.
    Killed,
}
fn end_of(code: u32) -> End {
    // A crash leaves the number of the fault. The Task Manager leaves 1, PowerShell -1.
    if code >= 0xC000_0000 && code != u32::MAX || code == 101 { End::Crash } else { End::Killed }
}

const SPAN: u64 = 10 * 60;
/// Three crashes in ten minutes, and it won't get better by trying. Whoever ends the app twice wants it gone.
pub fn again(before: &[(u64, End)], now: u64, end: End) -> bool {
    let recent = |e: End| before.iter().filter(|(t, x)| now.saturating_sub(*t) < SPAN && *x == e).count();
    match end {
        End::Crash => recent(End::Crash) < 3,
        End::Killed => recent(End::Killed) < 1,
    }
}

fn file() -> std::path::PathBuf {
    base::paths::data().join("restarts.json")
}
/// When the app had to be started again, for the checks page.
pub fn ends() -> Vec<(u64, End)> {
    std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Installers and Windows itself ask every program to end, one after the other, and then somebody says "Cancel". If the session is
/// still there after this time, it goes on.
const STILL_THERE: std::time::Duration = std::time::Duration::from_secs(30);

/// The whole life of a keeper. It was given what [`hire`] hands over.
pub fn run(handles: &[String]) -> i32 {
    let handle = |i: usize| handles.get(i).and_then(|h| h.parse::<usize>().ok()).map(|h| Own(HANDLE(h as *mut _)));
    let (Some(bye), Some(app), Some(meant)) = (handle(0), handle(1), handle(2)) else { return 2 };
    let set = |e: &Own| unsafe { WaitForSingleObject(e.0, 0) } == WAIT_OBJECT_0;
    unsafe {
        // Asleep from here on: Windows may take back nearly all of our memory.
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        let first = WaitForMultipleObjects(&[bye.0, app.0], false, INFINITE);
        if first == WAIT_FAILED {
            return 2;
        }
        if first == WAIT_OBJECT_0 || set(&bye) {
            return 0;
        }
        let mut code = 0;
        let _ = GetExitCodeProcess(app.0, &mut code);
        say!("keeper", "the app ended with {code:#x} and without a goodbye");
        let over = code == SESSION_OVER as u32;
        if !over {
            say!("keeper", "{} things put back", put_back());
        }
        let setup = || OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &stay_away_name()).map(Own).is_ok();
        if set(&meant) || setup() {
            return 0;
        }
        if over || power::ending() {
            // If the session really ends, so does this process.
            std::thread::sleep(if base::lab::lab().on() { STILL_THERE / 10 } else { STILL_THERE });
            while power::ending() {
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
            if setup() || crate::Alone::taken() {
                return 0;
            }
            say!("keeper", "the session goes on: {} things put back", put_back());
        } else {
            let (mut all, now, end) = (ends(), state::seconds(std::time::SystemTime::now()), end_of(code));
            let go = again(&all, now, end);
            all.retain(|(t, _)| now.saturating_sub(*t) < 7 * 24 * 3600);
            all.push((now, end));
            let noted = base::paths::write_whole(&file(), &serde_json::to_string(&all).unwrap_or_default()).is_ok();
            // Without the list nobody would know that it was once too often.
            if !go || !noted && !lived_long(app.0) {
                say!("keeper", "that was once too often, so it stays off");
                return 0;
            }
        }
        let mut args = vec![AGAIN.to_string(), crate::autostart::QUIET.to_string()];
        args.extend(lab_args(base::lab::lab()));
        match os::launch(&os::me(), &args) {
            Ok(_) => 0,
            Err(e) => {
                say!("keeper", "couldn't start it again: {e}");
                1
            }
        }
    }
}

/// Did it run for longer than the time in which crashes count?
fn lived_long(app: HANDLE) -> bool {
    let (mut born, mut died, mut a, mut b) = Default::default();
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    unsafe { GetProcessTimes(app, &mut born, &mut died, &mut a, &mut b) }.is_ok() && ticks(died).saturating_sub(ticks(born)) > SPAN * 10_000_000
}

/// Everything the parts may have left behind that somebody would hear, without the parts. What the person has switched off on purpose
/// stays as it is: the app comes back.
pub fn put_back() -> usize {
    let mut n = 0;
    #[cfg(feature = "loud")]
    {
        n += loud::put_back();
    }
    #[cfg(feature = "sound")]
    {
        n += sound::give_sound_back();
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn three_times_and_then_it_stays_off() {
        use End::*;
        assert!(again(&[], 1000, Crash) && again(&[], 1000, Killed));
        assert!(again(&[(900, Crash), (950, Crash)], 1000, Crash));
        assert!(!again(&[(900, Crash), (950, Crash), (990, Crash)], 1000, Crash));
        assert!(again(&[(100, Crash), (950, Crash), (990, Crash)], 1000, Crash), "the first one is long ago");
        assert!(!again(&[(900, Killed)], 1000, Killed), "whoever ends it twice means it");
        assert!(again(&[(900, Killed)], 1000, Crash) && again(&[(300, Killed)], 1000, Killed));
    }
    #[test]
    fn a_short_life_is_noticed() {
        assert!(!lived_long(unsafe { GetCurrentProcess() }));
    }
    #[test]
    fn how_it_ended() {
        assert_eq!([0xC000_0005, 101, 1, u32::MAX, 0].map(end_of), [End::Crash, End::Crash, End::Killed, End::Killed, End::Killed]);
    }
    #[test]
    fn the_test_switch_is_handed_on() {
        let l = Lab { dir: Some("C:\\x y".into()), only: Some("pretend".into()), real: vec!["sound".into(), "media".into()], ..Default::default() };
        assert_eq!(lab_args(&l), ["--lab-dir", "C:\\x y", "--lab-only", "pretend", "--lab-real", "sound,media"]);
        assert!(lab_args(&Lab::default()).is_empty());
    }
}
