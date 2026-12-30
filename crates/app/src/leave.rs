//! What setup and removal ask the app to do. They know nothing about sliders, keepers and start entries.
use crate::{autostart, keeper, line, os};
use base::{say, win::Own};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId},
    },
    core::HSTRING,
};

/// Give everything back and take the start entry away.
pub const CLEAN: &str = "--clean";
/// Together with it: the settings, too.
pub const DATA: &str = "--data";

/// The name of our hidden window, by which a copy that doesn't answer any more can still be found.
pub fn window_name() -> String {
    format!("WhyIsThisSoLoud{}", os::copy_name())
}
fn by_window() -> Option<u32> {
    unsafe {
        let w = FindWindowW(&HSTRING::from(window_name()), None).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        (pid != 0).then_some(pid)
    }
}

/// Waits until a copy that is on its way out is gone, or has nothing left to do.
pub fn wait_for(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).map(Own) {
            let end = Instant::now() + Duration::from_secs(12);
            while WaitForSingleObject(p.0, 50) != WAIT_OBJECT_0 && Instant::now() < end && !LastMoments::there(&hurry_name()) {}
        }
    }
}

// ── the last moments ────────────────────────────────────────────────────────────────────────────────────────────────────────

/// Everything is over, a new copy may start, and this process is only still there for a sentence or for a voice program. Whoever needs
/// its file, like the setup, can tell it to hurry.
pub struct LastMoments(Option<Own>);
fn hurry_name() -> HSTRING {
    HSTRING::from(format!("Local\\WhyIsThisSoLoudHurry{}", os::copy_name()))
}
impl LastMoments {
    pub fn begin() -> LastMoments {
        LastMoments::named(&hurry_name())
    }
    fn named(name: &HSTRING) -> LastMoments {
        LastMoments(unsafe { CreateEventW(None, true, false, name) }.ok().map(Own))
    }
    fn there(name: &HSTRING) -> bool {
        unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, name) }.map(Own).is_ok()
    }
    /// Tells such a copy to hurry. `true` = there is one.
    fn hurry(name: &HSTRING) -> bool {
        unsafe { OpenEventW(EVENT_MODIFY_STATE, false, name).map(Own).is_ok_and(|e| SetEvent(e.0).is_ok()) }
    }
    /// Has somebody told us to hurry? Waits for it for so long.
    pub fn hurried(&self, wait: Duration) -> bool {
        match &self.0 {
            Some(e) => unsafe { WaitForSingleObject(e.0, wait.as_millis() as u32) == WAIT_OBJECT_0 },
            None => {
                std::thread::sleep(wait);
                false
            }
        }
    }
    /// While somebody talks, a voice program holds down its own slider or those of others, and brings our last value back when it lets
    /// go. So somebody has to stay until then. `held` ends by itself after ten minutes. A new copy of us (`another`) takes care of it
    /// itself, and we go at once.
    pub fn wait_for_voices(&self, held: impl Fn() -> bool, put_back: impl Fn(), another: impl Fn() -> bool) {
        if !held() {
            return;
        }
        say!("app", "a voice program still holds a slider, so somebody stays until it lets go");
        loop {
            let (mut hurry, since) = (false, Instant::now());
            while !hurry && since.elapsed() < Duration::from_secs(3) {
                if another() {
                    return say!("app", "a new copy is there, so nobody has to stay");
                }
                hurry = self.hurried(Duration::from_millis(200));
            }
            // Asked before, so that one that lets go in this very moment is put back, too.
            let more = !hurry && held();
            put_back();
            if !more {
                return say!("app", "nobody has to stay any longer");
            }
        }
    }
}
/// A copy in its last moments leaves at once, and its file is free.
fn hurry_out() {
    let (name, end) = (hurry_name(), Instant::now() + Duration::from_secs(5));
    while LastMoments::hurry(&name) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
}
pub fn voices_hold() -> bool {
    #[cfg(feature = "lab")]
    if crate::standin::holds() {
        return true;
    }
    #[cfg(feature = "loud")]
    return loud::still_held();
    #[cfg(not(feature = "loud"))]
    false
}
pub fn put_sliders_back() {
    #[cfg(feature = "loud")]
    loud::put_back();
}

/// Ends the running copy, in a friendly way if it listens. 0 = it's gone, 10 = there was none, 1 = it's still there.
pub fn close() -> i32 {
    let _no_keeper = keeper::stay_away();
    // It says goodbye to its keeper by itself.
    let asked = line::hand_over(&[line::CLOSE.into()], Duration::from_millis(300));
    let Some(pid) = asked.as_ref().map(|a| a.2).filter(|p| *p != 0).or_else(by_window) else {
        hurry_out();
        return 10;
    };
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid).map(Own) else { return 0 };
        // Giving every slider back may take 3 s, and a few more on a busy PC. One whose windows are dead would never get there.
        let listens = asked.is_some_and(|a| a.0 != line::HANGS);
        let (name, end) = (hurry_name(), Instant::now() + Duration::from_secs(15));
        while listens && Instant::now() < end {
            if WaitForSingleObject(p.0, 100) == WAIT_OBJECT_0 {
                return 0;
            }
            LastMoments::hurry(&name);
        }
        say!("setup", "the running copy doesn't end by itself");
        keeper::dismiss(pid);
        let _ = TerminateProcess(p.0, 1);
        let gone = WaitForSingleObject(p.0, 5_000) == WAIT_OBJECT_0;
        // It couldn't do this any more.
        keeper::put_back();
        if gone { 0 } else { 1 }
    }
}

/// Before the program is removed: every slider back, also of programs that are closed, no start entry, and the settings only when asked.
pub fn clean(data: bool) -> i32 {
    let _no_keeper = keeper::stay_away();
    #[allow(unused_mut)]
    let mut n = keeper::put_back();
    #[cfg(feature = "sound")]
    {
        // Also call mode, which was off only because of us.
        n += sound::put_back();
    }
    say!("setup", "removal: {n} things put back");
    if let Err(e) = autostart::Entry::ours().set(false, &os::me()) {
        say!("setup", "the start entry stays: {e}");
    }
    if data {
        let d = base::paths::data();
        // The log is open in here, but may be deleted. Only a folder that is surely ours goes.
        let ours = d.file_name().is_some_and(|n| n == base::FOLDER) || base::lab::lab().on();
        if ours && let Err(e) = std::fs::remove_dir_all(&d) {
            eprintln!("the settings stay: {e}");
            return 1;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn somebody_stays_until_the_voice_program_lets_go() {
        let name = HSTRING::from(format!("Local\\wits-hurry-{}", std::process::id()));
        assert!(!LastMoments::hurry(&name) && !LastMoments::there(&name));
        let m = LastMoments::named(&name);
        assert!(LastMoments::there(&name) && !m.hurried(Duration::ZERO));
        // Nobody holds anything: over at once.
        let back = Cell::new(0);
        m.wait_for_voices(|| false, || back.set(back.get() + 1), || false);
        assert_eq!(back.get(), 0);
        // We were started again: the new copy does it.
        let t = Instant::now();
        m.wait_for_voices(|| true, || back.set(back.get() + 1), || true);
        assert!(back.get() == 0 && t.elapsed() < Duration::from_secs(2));
        // Somebody needs our file: once more, and out. Whatever is still held.
        assert!(LastMoments::hurry(&name) && m.hurried(Duration::ZERO));
        let t = Instant::now();
        m.wait_for_voices(|| true, || back.set(back.get() + 1), || false);
        assert!(back.get() == 1 && t.elapsed() < Duration::from_secs(2));
        drop(m);
        assert!(!LastMoments::hurry(&name));
        // It lets go after a while. Our last value stands there then, so it's put back once more after that.
        let (m, asked) = (LastMoments(None), Cell::new(0));
        let held = || {
            asked.set(asked.get() + 1);
            asked.get() < 2
        };
        m.wait_for_voices(held, || back.set(back.get() + 1), || false);
        assert_eq!((asked.get(), back.get()), (2, 2));
    }
}
