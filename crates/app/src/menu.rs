//! The menu of the icon by the clock: what is in it, as plain data, and Windows' own menu to show it.
use crate::{texts, world::World};
use base::{
    Cmd,
    hub::{AppCmd, AppView, Page, Update},
    loud::LoudCmd,
    say,
    sound::{Busy, SoundCmd},
};
use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::*},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::*, Threading::GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCSTR, w},
};

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub text: String,
    /// What a click does. Without it the entry is grey, or a line when it has no text.
    pub does: Option<Cmd>,
    pub inside: Vec<Entry>,
    /// A check mark, or a dot in a list where only one can be on.
    pub on: Option<Mark>,
    /// What a left click on the icon does, too.
    pub first: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Check,
    Dot,
}
fn entry(text: String, does: Cmd) -> Entry {
    Entry { text, does: Some(does), ..Default::default() }
}
fn app(text: String, does: AppCmd) -> Entry {
    entry(text, Cmd::App(does))
}
fn group(text: String, inside: Vec<Entry>) -> Entry {
    Entry { text, inside, ..Default::default() }
}

pub fn menu(w: &World, a: &AppView) -> Vec<Entry> {
    let line = Entry::default;
    let mut m = vec![Entry { first: true, ..app(texts::menu_open(), AppCmd::Panel) }];
    if let Update::There { version, .. } = &a.update {
        m.push(app(texts::menu_update(version), AppCmd::InstallUpdate));
    }
    m.push(line());
    if a.rest_until.is_some() || w.loud.resting {
        m.push(app(texts::menu_wake(), AppCmd::Resume));
    } else {
        m.push(Entry { on: w.loud.hush.then_some(Mark::Check), ..entry(texts::menu_hush(), Cmd::Loud(LoudCmd::Hush(!w.loud.hush))) });
        let mut rest: Vec<_> = [10, 60].map(|t| app(texts::menu_rest_minutes(t), AppCmd::Rest(Some(t)))).into();
        rest.push(app(texts::menu_rest_long(), AppCmd::Rest(None)));
        m.push(group(texts::menu_rest(), rest));
    }
    let mut sleep: Vec<_> = [15, 30, 45, 60, 90].map(|t| app(texts::menu_sleep_minutes(t), AppCmd::SleepTimer(Some(t)))).into();
    if let Some(at) = a.sleep_at {
        sleep.insert(0, app(texts::menu_sleep_off(&crate::clock::text(at)), AppCmd::SleepTimer(None)));
    }
    m.push(Entry { on: a.sleep_at.map(|_| Mark::Check), ..group(texts::menu_sleep(), sleep) });
    m.push(line());

    // At most five: somebody with ten old headsets has the settings window for them. Connected ones first, then as Windows lists them.
    let mut heads: Vec<_> = w.sound.headsets.iter().filter(|h| !w.settings.pair(h.address).ignore).collect();
    heads.sort_by_key(|h| !h.connected);
    for h in heads.iter().take(5) {
        let name = w.name(h.address);
        let busy = matches!(w.sound.busy, Some(Busy::Connecting { address, .. }) if address == h.address);
        let text = if busy {
            texts::menu_connecting(&name)
        } else if h.connected {
            texts::menu_disconnect(&name)
        } else {
            texts::menu_connect(&name)
        };
        m.push(app(text, AppCmd::ToggleHeadphones(h.address)));
    }
    if heads.is_empty() {
        m.push(app(texts::menu_no_headphones(), AppCmd::WindowsPage("ms-settings:bluetooth")));
    }
    if w.sound.outputs.len() > 1 {
        let outs = w.sound.outputs.iter().map(|o| Entry { on: o.default.then_some(Mark::Dot), ..entry(o.name.clone(), Cmd::Sound(SoundCmd::Output(o.id.clone()))) }).collect();
        m.push(group(texts::menu_output(), outs));
    }
    m.extend([line(), app(texts::menu_settings(), AppCmd::Settings(Page::Loudness)), line(), app(texts::menu_quit(), AppCmd::Quit)]);
    m
}

/// The entry with this text, also inside of groups. For the test door.
#[cfg(any(test, feature = "lab"))]
pub fn find<'a>(m: &'a [Entry], text: &str) -> Option<&'a Entry> {
    m.iter().find_map(|e| if e.text == text { Some(e) } else { find(&e.inside, text) })
}

/// Lets Windows' menus be dark when Windows is. There is no official call for it: without these two they simply stay light.
pub fn follow_dark() {
    unsafe {
        let Ok(ux) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        // The numbers mean something else before Windows 10 1903.
        if base::win::build() < 18362 {
            return;
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
            // 1 = dark is fine when Windows is dark.
            std::mem::transmute::<_, unsafe extern "system" fn(i32) -> i32>(f)(1);
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
            std::mem::transmute::<_, unsafe extern "system" fn()>(f)();
        }
    }
}

unsafe fn build(m: HMENU, list: &[Entry], does: &mut Vec<Cmd>) {
    for e in list {
        if e.text.is_empty() {
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
            continue;
        }
        // "&" would underline the next letter.
        let text = HSTRING::from(e.text.replace('&', "&&"));
        let check = if e.on == Some(Mark::Check) { MF_CHECKED } else { MENU_ITEM_FLAGS(0) };
        if !e.inside.is_empty() {
            let Ok(sub) = CreatePopupMenu() else { continue };
            build(sub, &e.inside, does);
            let _ = AppendMenuW(m, MF_POPUP | MF_STRING | check, sub.0 as usize, &text);
            continue;
        }
        let id = match &e.does {
            Some(c) => {
                does.push(c.clone());
                does.len()
            }
            None => 0,
        };
        let _ = AppendMenuW(m, MF_STRING | check | if id == 0 { MF_GRAYED } else { MENU_ITEM_FLAGS(0) }, id, &text);
        if e.on == Some(Mark::Dot) {
            let _ = CheckMenuRadioItem(m, id as u32, id as u32, id as u32, MF_BYCOMMAND.0);
        }
        if e.first {
            let _ = SetMenuDefaultItem(m, id as u32, 0);
        }
    }
}

/// So soon nobody has read a menu, let alone closed it without touching anything.
const TOO_SOON: Duration = Duration::from_secs(1);
const TRIES: u32 = 5;

/// Shows the menu and waits until something is picked or it's closed. Everything else goes on meanwhile.
pub fn pop(window: HWND, list: &[Entry], at: POINT) -> Option<Cmd> {
    unsafe {
        let m = CreatePopupMenu().ok()?;
        let mut does = vec![];
        build(m, list, &mut does);
        let side = if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
        // Windows keeps it away from the taskbar, wherever that is.
        let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
        let near = (SHAppBarMessage(ABM_GETTASKBARPOS, &mut bar) != 0).then(|| TPMPARAMS { cbSize: size_of::<TPMPARAMS>() as u32, rcExclude: bar.rc });
        let near = near.as_ref().map(|p| p as *const _);
        let mut picked = 0;
        for n in 1..=TRIES {
            let Some(front) = come_to_front(window) else { break };
            let (hand, opened, late) = (Hand::watch(), Instant::now(), !front.load(Acquire));
            picked = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | side).0, at.x, at.y, window, near).0;
            // Something else can close it: the list behind the little arrow that shuts, a program that comes to the front, or our own
            // way to the front when that took too long. The person wants to read it, so it opens again.
            let there = opened.elapsed();
            let not_by_hand = there < TOO_SOON || late && front.load(Acquire);
            if picked != 0 || hand.pressed() || !not_by_hand || crate::ui::leaving() {
                break;
            }
            say!("tray", "the menu was closed after {} ms, and nobody had touched anything{}", there.as_millis(), if n < TRIES { ": it opens again" } else { "" });
        }
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(m);
        usize::try_from(picked - 1).ok().and_then(|i| does.get(i).cloned())
    }
}

/// Our hidden window has to be the active one before a menu opens. Otherwise the menu stays when somebody clicks next to it. And when
/// it only becomes the active one afterwards, Windows closes the menu again: with another window of ours open that happened every time.
/// A stuck program can hold this up for two seconds, so it happens beside. But Windows can only finish it when this thread looks at its
/// messages, so it does that while it waits. The answer turns `true` when it's done. `None` = the program ends.
unsafe fn come_to_front(window: HWND) -> Option<Arc<AtomicBool>> {
    let (h, done, began) = (window.0 as isize, Arc::new(AtomicBool::new(false)), Instant::now());
    let d = done.clone();
    let _ = std::thread::Builder::new().name("front".into()).stack_size(256 << 10).spawn(move || {
        let w = HWND(h as *mut _);
        let _ = SetForegroundWindow(w);
        d.store(true, Release);
        let _ = PostMessageW(Some(w), WM_NULL, WPARAM(0), LPARAM(0));
    });
    let mut since = None;
    loop {
        let mut m = MSG::default();
        while began.elapsed() < Duration::from_millis(300) && PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT {
                PostQuitMessage(m.wParam.0 as i32);
                return None;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if done.load(Acquire) && since.is_none() {
            since = Some(Instant::now());
        }
        // Windows can also say no. Then the menu opens all the same.
        let there = GetActiveWindow() == window && GetForegroundWindow() == window;
        if since.is_some_and(|t| there || t.elapsed() > Duration::from_millis(60)) || began.elapsed() >= Duration::from_millis(300) {
            return Some(done);
        }
        MsgWaitForMultipleObjectsEx(None, 10, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

/// Did somebody press anything while the menu was open? The menu hears of its own keys and clicks, and Windows knows about those that
/// went to another program.
struct Hand {
    hook: Option<HHOOK>,
    /// These were held before.
    held: Vec<i32>,
}
thread_local!(static PRESSED: Cell<bool> = const { Cell::new(false) });
unsafe extern "system" fn heard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    const DOWN: [u32; 9] = [WM_KEYDOWN, WM_SYSKEYDOWN, WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN, WM_XBUTTONDOWN, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_POINTERDOWN];
    if code == MSGF_MENU as i32 && DOWN.contains(&(*(l.0 as *const MSG)).message) {
        PRESSED.set(true);
    }
    CallNextHookEx(None, code, w, l)
}
impl Hand {
    unsafe fn watch() -> Hand {
        PRESSED.set(false);
        // Every key has to be asked once: the answer also contains "pressed since you last asked".
        let _ = Hand::keys(|k| k != 0);
        Hand { hook: SetWindowsHookExW(WH_MSGFILTER, Some(heard), None, GetCurrentThreadId()).ok(), held: Hand::keys(|k| k < 0) }
    }
    unsafe fn keys(which: fn(i16) -> bool) -> Vec<i32> {
        (1..255).filter(|k| which(GetAsyncKeyState(*k))).collect()
    }
    unsafe fn pressed(&self) -> bool {
        let now = Hand::keys(|k| k != 0);
        PRESSED.get() || now.iter().any(|k| !self.held.contains(k))
    }
}
impl Drop for Hand {
    fn drop(&mut self) {
        if let Some(h) = self.hook {
            unsafe {
                let _ = UnhookWindowsHookEx(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::demo;

    fn texts(m: &[Entry]) -> Vec<String> {
        m.iter().map(|e| if e.text.is_empty() { "-".into() } else { e.text.clone() }).collect()
    }
    #[test]
    fn a_normal_evening() {
        let w = World::made_up(true);
        let m = menu(&w, &AppView::default());
        assert_eq!(texts(&m), ["Open", "-", "Hush", "Let him rest", "Sleep timer", "-", "Disconnect AirPods Pro", "Sound comes from", "-", "Settings", "-", "Quit"]);
        assert!(m[0].first && m[2].on.is_none());
        assert!(matches!(find(&m, "For an hour").unwrap().does, Some(Cmd::App(AppCmd::Rest(Some(60))))));
        assert!(matches!(find(&m, "Until I say so").unwrap().does, Some(Cmd::App(AppCmd::Rest(None)))));
        let outs = &m[7].inside;
        assert_eq!(outs.iter().map(|e| e.on).collect::<Vec<_>>(), [Some(Mark::Dot), None]);
    }
    #[test]
    fn what_is_on_can_be_switched_off() {
        let mut w = World::made_up(false);
        let mut l = demo::loud(0.0, 72.0, None);
        l.hush = true;
        w.loud = l.into();
        let a = AppView { sleep_at: Some(std::time::SystemTime::now()), update: Update::There { version: "1.2.0".into(), news: vec![] }, ..Default::default() };
        let m = menu(&w, &a);
        assert!(matches!(find(&m, "Hush").unwrap(), Entry { on: Some(Mark::Check), does: Some(Cmd::Loud(LoudCmd::Hush(false))), .. }));
        assert!(find(&m, "Update to 1.2.0").is_some() && find(&m, "Connect AirPods Pro").is_some());
        assert!(matches!(find(&m, "Sleep timer").unwrap().inside[0].does, Some(Cmd::App(AppCmd::SleepTimer(None)))));
        let a = AppView { rest_until: Some(std::time::SystemTime::now()), ..a };
        let m = menu(&w, &a);
        assert!(find(&m, "Wake him up").is_some() && find(&m, "Let him rest").is_none() && find(&m, "Hush").is_none());
    }
    #[test]
    fn no_headphones_at_all() {
        let mut w = World::made_up(false);
        let mut s = demo::sound(false);
        s.headsets.clear();
        s.outputs.truncate(1);
        w.sound = s.into();
        let m = menu(&w, &AppView::default());
        assert!(find(&m, "Set up headphones in Windows …").is_some() && find(&m, "Sound comes from").is_none());
    }
}
