//! Times when nothing may appear by itself (3.3, 8.3). A game, a film or a presentation that fills the screen hides everything the
//! person didn't ask for. Windows' "do not disturb" only hides what comes by itself: whoever opens the case of their AirPods
//! wants to see something happen. The rule is [`quiet`]; [`look`] asks Windows what is going on.
use base::hub::Show;
use std::sync::Mutex;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Threading::GetCurrentProcessId},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// What is going on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// What Windows says about full screens and presentations.
    pub state: QUERY_USER_NOTIFICATION_STATE,
    /// Something without a frame fills the screen on which the note would appear. Windows only tells about the program in front,
    /// but a film can also run on this screen while the person works on the other one.
    pub covered: bool,
    /// Windows' own "do not disturb".
    pub disturb_not: bool,
}

impl Seen {
    /// Somebody plays, watches or presents something.
    pub fn full(&self) -> bool {
        self.covered || matches!(self.state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE | QUNS_APP)
    }
}

/// Is now a bad time for this? `asked`: the person pressed a key or a button for it and waits for the answer.
pub fn quiet(s: &Seen, what: &Show, asked: bool) -> bool {
    !asked && (s.full() || s.disturb_not && !answers(what))
}

/// Does it answer something the person just did with their hands? Everything else comes by itself.
fn answers(what: &Show) -> bool {
    match what {
        Show::Case(_) | Show::AskConnect(_) | Show::Connected(_) | Show::Disconnected(_) | Show::Moved(_) | Show::ConnectFailed(..) => true,
        Show::Volume { .. } | Show::OutputChanged { .. } | Show::MicMuted(_) | Show::Fixed { .. } | Show::Say(_) => true,
        // There is something to decide, and the sound is bad until then.
        Show::CallQuality { offer_mic, .. } => offer_mic.is_some(),
        Show::BatteryLow { .. } | Show::BatteryFull(_) | Show::Uneven { .. } | Show::Dropped(_) | Show::SoundSystemGone | Show::Caught(_) | Show::NewPair(_) | Show::Update(_) | Show::Several => false,
    }
}

/// A window, as far as it matters here.
#[derive(Clone, Copy, Debug, Default)]
struct Win {
    rect: RECT,
    /// Maximized, with a frame: an ordinary window, also when the taskbar hides itself.
    framed: bool,
    /// Clicks go through it: something that only paints on top of others.
    ghost: bool,
    /// The desktop, the task view and so on.
    shell: bool,
}
/// Does it fill this screen like a game or a film?
fn fills(w: &Win, screen: &RECT) -> bool {
    let r = &w.rect;
    let all = r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom;
    all && !w.framed && !w.ghost && !w.shell
}

/// Classes of windows that fill the screen and belong to Windows itself.
const SHELL: [&str; 7] = ["Progman", "WorkerW", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "ForegroundStaging", "Windows.UI.Core.CoreWindow", "Shell_TrayWnd"];

unsafe fn read(h: HWND) -> Option<Win> {
    if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
        return None;
    }
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
    if cloaked != 0 {
        return None;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == GetCurrentProcessId() {
        return None;
    }
    let mut w = Win::default();
    GetWindowRect(h, &mut w.rect).ok()?;
    let style = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
    let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
    w.framed = style.contains(WS_CAPTION) || style.contains(WS_THICKFRAME) && IsZoomed(h).as_bool();
    let mut alpha = 255u8;
    if ex.contains(WS_EX_LAYERED) {
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        let _ = GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags));
        if !flags.contains(LWA_ALPHA) {
            alpha = 255;
        }
    }
    w.ghost = ex.contains(WS_EX_TRANSPARENT) || alpha < 32;
    let mut b = [0u16; 64];
    let n = GetClassNameW(h, &mut b).max(0) as usize;
    let class = String::from_utf16_lossy(&b[..n]);
    w.shell = SHELL.contains(&class.as_str());
    Some(w)
}

/// Something fills the screen with this point, or the main screen: the uppermost window that covers its lower right corner,
/// where notes appear, or the window in front.
fn covered(at: Option<POINT>) -> bool {
    unsafe {
        let m = MonitorFromPoint(at.unwrap_or_default(), if at.is_some() { MONITOR_DEFAULTTONEAREST } else { MONITOR_DEFAULTTOPRIMARY });
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(m, &mut i).as_bool() {
            return false;
        }
        let screen = i.rcMonitor;
        if read(GetForegroundWindow()).is_some_and(|w| fills(&w, &screen)) {
            return true;
        }
        let (x, y) = (i.rcWork.right - 60, i.rcWork.bottom - 60);
        let mut h = GetTopWindow(None).unwrap_or_default();
        for _ in 0..400 {
            if h.is_invalid() {
                break;
            }
            if let Some(w) = read(h).filter(|w| !w.ghost && !w.shell) {
                let r = w.rect;
                if r.left <= x && x < r.right && r.top <= y && y < r.bottom {
                    return fills(&w, &screen);
                }
            }
            h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
        }
        false
    }
}

/// "Do not disturb" of Windows 11 and "Focus assist" of Windows 10. There is no official way to ask on both, so this reads the
/// value Windows' own notifications go by: 0 = off, 1 = only important ones, 2 = only alarms. No answer means off.
fn disturb_not() -> bool {
    const PROFILE: u64 = 0x0D83_063E_A3BF_1C75;
    type Query = unsafe extern "system" fn(*const u64, *const core::ffi::c_void, *const core::ffi::c_void, *mut u32, *mut core::ffi::c_void, *mut u32) -> i32;
    unsafe {
        let Some(f) = GetModuleHandleW(w!("ntdll.dll")).ok().and_then(|m| GetProcAddress(m, s!("NtQueryWnfStateData"))) else { return false };
        let f: Query = std::mem::transmute(f);
        let (mut stamp, mut value, mut size) = (0u32, 0u32, 4u32);
        f(&PROFILE, std::ptr::null(), std::ptr::null(), &mut stamp, &mut value as *mut _ as *mut _, &mut size) == 0 && size == 4 && value != 0
    }
}

static PRETEND: Mutex<Option<Seen>> = Mutex::new(None);
/// For tests of the whole app: what [`look`] sees from now on, for everybody who asks. `None` = it asks Windows again.
/// Counts only in a test copy. On an invisible desktop Windows always says that something fills the screen.
pub fn pretend(seen: Option<Seen>) {
    *PRETEND.lock().unwrap_or_else(|e| e.into_inner()) = seen;
}
/// What a test wants to be seen, if there is one.
pub fn pretended() -> Option<Seen> {
    base::lab::lab().on().then(|| *PRETEND.lock().unwrap_or_else(|e| e.into_inner())).flatten()
}

/// Asks Windows. `at`: a point on the screen where the note would appear, `None` = the main screen.
pub fn look(at: Option<POINT>) -> Seen {
    if let Some(seen) = pretended() {
        return seen;
    }
    Seen { state: unsafe { SHQueryUserNotificationState() }.unwrap_or_default(), covered: covered(at), disturb_not: disturb_not() }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
    fn win(l: i32, t: i32, r: i32, b: i32) -> Win {
        Win { rect: RECT { left: l, top: t, right: r, bottom: b }, ..Default::default() }
    }

    const CASE: Show = Show::Case(1);
    fn low() -> Show {
        Show::BatteryLow { address: 1, parts: vec![] }
    }

    #[test]
    fn games_films_and_presentations_are_left_alone() {
        let on = |state| quiet(&Seen { state, ..Default::default() }, &CASE, false);
        assert_eq!([1, 2, 3, 4, 5, 6, 7].map(|s| on(QUERY_USER_NOTIFICATION_STATE(s))), [false, true, true, true, false, false, true]);
        assert!(!on(QUERY_USER_NOTIFICATION_STATE(0)), "no answer from Windows is no reason to hide a warning");
        let film = Seen { covered: true, state: QUNS_ACCEPTS_NOTIFICATIONS, ..Default::default() };
        assert!(quiet(&film, &CASE, false) && quiet(&film, &low(), false));
        assert!(!quiet(&film, &CASE, true), "asked for with a key");
    }
    #[test]
    fn do_not_disturb_only_hides_what_comes_by_itself() {
        let s = Seen { disturb_not: true, state: QUNS_ACCEPTS_NOTIFICATIONS, ..Default::default() };
        let volume = Show::Volume { loudness: 72.0, part: 0.5, muted: false, ceiling: false, asked: false };
        for hands in [CASE, Show::AskConnect(1), Show::Connected(1), Show::Moved(1), volume, Show::OutputChanged { name: "Speakers".into() }] {
            assert!(!quiet(&s, &hands, false), "{hands:?}");
        }
        for itself in [low(), Show::BatteryFull(1), Show::Update("1.1".into()), Show::Several, Show::SoundSystemGone, Show::NewPair("AirPods 4".into())] {
            assert!(quiet(&s, &itself, false), "{itself:?}");
            assert!(!quiet(&s, &itself, true), "{itself:?}, asked for");
        }
        let call = |offer: Option<&str>| Show::CallQuality { program: "Discord".into(), offer_mic: offer.map(String::from) };
        assert!(quiet(&s, &call(None), false) && !quiet(&s, &call(Some("Studio Mic")), false));
        // A game on top of it hides the rest as well.
        assert!(quiet(&Seen { covered: true, ..s }, &CASE, false));
    }
    #[test]
    fn only_something_without_a_frame_fills_the_screen() {
        assert!(fills(&win(0, 0, 1920, 1080), &SCREEN), "a game in a window without a frame");
        assert!(fills(&win(-1, -1, 1921, 1081), &SCREEN));
        assert!(!fills(&Win { framed: true, ..win(-8, -8, 1928, 1088) }, &SCREEN), "maximized while the taskbar hides itself");
        assert!(!fills(&win(0, 0, 1920, 1040), &SCREEN), "the taskbar is still there");
        assert!(!fills(&win(1920, 0, 3840, 1080), &SCREEN), "a film on the other screen");
        assert!(!fills(&Win { ghost: true, ..win(0, 0, 1920, 1080) }, &SCREEN), "an overlay that only paints");
        assert!(!fills(&Win { shell: true, ..win(0, 0, 1920, 1080) }, &SCREEN), "the desktop itself");
    }
    #[test]
    fn pretending_only_counts_in_a_test_copy() {
        let full = Seen { covered: true, disturb_not: true, state: QUNS_PRESENTATION_MODE };
        if std::env::var_os("WL_PRETEND").is_some() {
            // The switch for test copies counts for the whole process, so this half runs in one of its own.
            base::lab::set(base::lab::Lab { dir: Some(std::env::temp_dir()), ..Default::default() });
            pretend(Some(full));
            assert_eq!(look(None), full);
            pretend(Some(Seen::default()));
            assert_eq!(look(None), Seen::default());
            pretend(None);
            return assert_eq!(pretended(), None);
        }
        pretend(Some(full));
        assert_eq!(pretended(), None, "never in the real app");
        pretend(None);
        let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "cards::quiet::tests::pretending_only_counts_in_a_test_copy"]).env("WL_PRETEND", "1").output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
    }
    #[test]
    fn windows_answers_quickly() {
        let t = std::time::Instant::now();
        let s = look(None);
        println!("{s:?} in {:?}", t.elapsed());
        assert!(t.elapsed().as_millis() < 500);
    }
}
