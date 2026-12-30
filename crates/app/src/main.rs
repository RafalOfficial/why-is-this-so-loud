#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Why Is This So Loud? The program around the parts: icon by the clock, shortcuts, settings, start and end, and the rules between them.
mod act;
mod autostart;
mod brain;
mod clock;
mod core;
mod crash;
#[cfg(feature = "lab")]
mod door;
mod files;
mod keeper;
mod keys;
mod leave;
mod line;
mod menu;
mod net;
mod os;
mod parts;
mod pipe;
mod power;
mod report;
mod standin;
mod state;
mod steps;
mod store;
mod texts;
mod tray;
mod ui;
mod update;
mod watchdog;
mod world;

use base::say;
use std::time::{Duration, Instant};
use windows::{
    Win32::{Foundation::*, System::Threading::*},
    core::HSTRING,
};

fn main() {
    let began = Instant::now();
    base::paths::this_is_the_app();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    std::process::exit(match test_switch(args) {
        Ok(rest) => run(rest, began),
        Err(why) => {
            eprintln!("{why}");
            2
        }
    });
}

/// The test switch only exists in test builds. Everywhere else it ends the program at once:
/// a copy that was meant for a test must never start for real.
fn test_switch(args: Vec<String>) -> Result<Vec<String>, String> {
    if cfg!(feature = "lab") {
        base::lab::from_args(args)
    } else if args.iter().any(|a| a.starts_with("--lab")) {
        Err("this build has no test switch".into())
    } else {
        base::lab::set(Default::default());
        Ok(args)
    }
}

/// Only one copy at a time for each person. Copies with the test switch count by their folder.
struct Alone(HANDLE);
impl Alone {
    fn name() -> HSTRING {
        HSTRING::from(format!("Local\\WhyIsThisSoLoud{}", os::copy_name()))
    }
    /// Is there a copy? Only looks, so it's in nobody's way.
    fn taken() -> bool {
        unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &Alone::name()) }.map(base::win::Own).is_ok()
    }
    fn new() -> Option<Alone> {
        unsafe {
            let h = CreateMutexW(None, false, &Alone::name()).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Alone(h))
        }
    }
}
impl Drop for Alone {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Everything that isn't the app itself: the keeper, setup's helpers, and words for the copy that is running.
fn other_work(args: &[String]) -> Option<i32> {
    let there = |word: &str| args.iter().position(|a| a == word);
    if let Some(i) = there(keeper::WORD) {
        return Some(keeper::run(&args[i + 1..]));
    }
    if ["--help", "-h", "/?"].iter().any(|w| there(w).is_some()) {
        line::print(line::HELP);
        return Some(0);
    }
    if there("--version").is_some() {
        line::print(version());
        return Some(0);
    }
    if there(line::CLOSE).is_some() {
        return Some(leave::close());
    }
    there(leave::CLEAN).map(|_| leave::clean(there(leave::DATA).is_some()))
}

/// The app runs already: it gets our words. `None` = it's gone now, so we start for real.
fn hand_over(args: &[String]) -> Option<i32> {
    unsafe {
        // It may come to the front, although the person has just clicked on us and not on it.
        let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(windows::Win32::UI::WindowsAndMessaging::ASFW_ANY);
    }
    match line::hand_over(args, Duration::from_secs(5)) {
        Some((line::LEAVING, _, pid)) => leave::wait_for(pid),
        // Whoever starts it by hand because nothing happens any more gets a new one.
        Some((line::HANGS, ..)) => {
            leave::close();
        }
        None if args.is_empty() => {
            leave::close();
        }
        // It ended before it answered.
        None if !Alone::taken() => {}
        Some((code, text, _)) => {
            line::print(&text);
            return Some(code);
        }
        None => {
            line::print("It's running but doesn't answer.");
            return Some(1);
        }
    }
    None
}

/// Our version. A test copy can pretend to be an older one, to rehearse an update.
pub fn version() -> &'static str {
    #[cfg(feature = "lab")]
    {
        static V: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        if let Some(v) = V.get_or_init(|| std::env::args().find_map(|a| a.strip_prefix("--pretend-version=").map(String::from))) {
            return v;
        }
    }
    env!("CARGO_PKG_VERSION")
}

/// The setup started us after an update.
pub const UPDATED: &str = "--updated";
/// After an update: the window that was open opens again, and one sentence says what happened.
fn came_back(core: &std::sync::Arc<core::Core>) {
    use base::hub::{AppCmd, Page, Show};
    let was = core.state();
    let new = was.version.as_deref().is_some_and(|v| v != version());
    update::clean_up();
    if new || was.reopen.is_some() {
        core.remember(|s| (s.reopen, s.version) = (None, None));
    }
    match was.reopen.as_deref().filter(|_| new) {
        Some("settings") => core.ask(base::Cmd::App(AppCmd::Settings(Page::About)), brain::From::Line),
        Some(_) => core.ask(base::Cmd::App(AppCmd::Panel), brain::From::Line),
        None => {}
    }
    if new {
        core.think(brain::In::Found(Show::Say(texts::updated(version()))));
    }
}

fn run(args: Vec<String>, began: Instant) -> i32 {
    if let Some(code) = other_work(&args) {
        return code;
    }
    // Words for a running copy don't start one, and a script that asks may not stand in the way of one that's just starting.
    let starts = |a: &String| [autostart::QUIET, keeper::AGAIN, UPDATED, watchdog::CALM].contains(&a.as_str()) || cfg!(feature = "lab") && ["--made-up=", "--updates-from=", "--pretend-version=", "--impatient"].iter().any(|p| a.starts_with(p));
    let words = args.iter().any(|a| !starts(a));
    let mut tries = 0;
    let alone = loop {
        if words && !Alone::taken() {
            line::print("It isn't running.");
            return 1;
        }
        if let Some(a) = (!words).then(Alone::new).flatten() {
            break a;
        }
        tries += 1;
        match hand_over(&args) {
            Some(code) => return code,
            None if tries > 3 => return 1,
            None => {}
        }
    };
    unsafe {
        // Hardly ever at work, but then it has to be quick, also while a game takes everything: adverts would come 10 s late.
        let _ = SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
    std::panic::set_hook(Box::new(|p| {
        // Only where it happened. The text could contain anything.
        let at = p.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        say!("app", "a mistake at {at}");
    }));
    crash::watch();
    say!("app", "{} starts on Windows build {}, real parts: {}", version(), base::win::build(), parts::real().join(" "));
    base::win::com();

    let (settings, problem) = base::Settings::load();
    if !settings.set_up {
        say!("app", "the first run isn't done yet");
    }
    base::words::pick(settings.app.language.as_deref());
    let core = core::Core::new(settings, problem, began);

    // Rules and parts start beside this thread. The icon needs an answer from Windows' taskbar, and that can hang: nobody's ears
    // should wait for it.
    let _rules = core.work();
    #[cfg(feature = "lab")]
    let door = base::lab::lab().door.as_ref().map(|n| door::open(n, core.clone()).unwrap_or_else(|e| panic!("the test door {n}: {e}")));
    let made_up: Vec<String> = args.iter().filter(|_| cfg!(feature = "lab")).find_map(|a| a.strip_prefix("--made-up=")).map(|l| l.split(',').map(String::from).collect()).unwrap_or_default();
    let there = |word: &str| args.iter().any(|a| a == word);
    let (starter, quiet, calm) = (core.clone(), there(autostart::QUIET), there(watchdog::CALM));
    let _ = std::thread::Builder::new().name("start".into()).spawn(move || {
        starter.start(&made_up);
        keeper::start();
        let entry = autostart::Entry::ours();
        entry.repair(&os::me());
        starter.edit(|v| v.starts_with_windows = entry.on());
        // Somebody who starts it by hand sees it: the first run at first, then the panel. With Windows it comes quietly.
        if !quiet {
            starter.ask(base::Cmd::App(base::hub::AppCmd::Panel), brain::From::Line);
        }
        came_back(&starter);
        // Whoever finds their settings changed should know why. It also stays on the checks page.
        if let Some(why) = &starter.app().settings_problem {
            starter.think(brain::In::Found(base::hub::Show::Say(why.clone())));
        }
        watchdog::start(&starter, calm);
    });
    let line = line::listen(core.clone()).inspect_err(|e| say!("app", "no pipe for the command line: {e}"));

    let shown = ui::Ui::start(core.clone());
    match &shown {
        Ok(()) => kit::run(),
        Err(e) => say!("app", "no window: {e}"),
    }

    let over = core.session_over.load(std::sync::atomic::Ordering::Acquire);
    if !over {
        keeper::meant_to_end();
    }
    core.leaving.store(true, std::sync::atomic::Ordering::Release);
    let last = ui::Ui::end();
    let clean = core.stop(false);
    say!("app", "goodbye");
    match (clean, over) {
        (false, _) => return keeper::UNFINISHED,
        (true, true) => return keeper::SESSION_OVER,
        (true, false) => keeper::goodbye(),
    }
    // From here on a new copy may start, also while the last word is still there to be read.
    drop((line, alone));
    #[cfg(feature = "lab")]
    drop(door);
    let moments = std::rc::Rc::new(leave::LastMoments::begin());
    if let (Some(last), Some(text)) = (last, core.last_word()) {
        let m = moments.clone();
        last.say(text, move || m.hurried(std::time::Duration::ZERO));
    }
    moments.wait_for_voices(leave::voices_hold, leave::put_sliders_back, Alone::taken);
    shown.is_err() as i32
}
