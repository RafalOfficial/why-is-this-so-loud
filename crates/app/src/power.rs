//! A window nobody sees. Windows tells it everything that isn't about our own windows: the icon by the clock, shortcuts, sleep,
//! lock, the end of the session, a new screen or theme, and that the taskbar was made again.
//! It can't be one of those windows that only get messages from us: Windows wouldn't tell it about the session and the taskbar.
use base::say;
use std::cell::{Cell, OnceCell};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, w},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// Something happened on the icon by the clock: which message, and where on the screen.
    Icon { what: u32, at: POINT },
    /// The number of a shortcut.
    Key(i32),
    /// The mouse did something while we listen to it, see `tray`.
    Mouse(LPARAM),
    Timer(usize),
    /// The taskbar is there again, without our icon.
    Taskbar,
    Sleep,
    Wake,
    Lock,
    Unlock,
    /// Two people are signed in, and this one is in front of the PC again.
    Front,
    /// Windows ends the session, or says so.
    End,
    /// Colours, animations, screens or their scale changed. Comes once when it's over.
    Looks,
    /// Somebody asks us in a friendly way to end.
    Close,
}

/// Messages of the icon by the clock.
pub const ICON: u32 = WM_APP + 1;
const LOOKS: usize = 90;

thread_local! {
    static HEAR: Cell<Option<fn(News)>> = const { Cell::new(None) };
    static TASKBAR: OnceCell<u32> = const { OnceCell::new() };
}

/// Makes the window. `hear` is called on this thread for everything that happens, also while a menu is open.
pub fn window(name: &str, hear: fn(News)) -> windows::core::Result<HWND> {
    unsafe {
        let me = GetModuleHandleW(None)?;
        let class = HSTRING::from(name);
        let c = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() };
        RegisterClassExW(&c);
        let _ = TASKBAR.with(|t| t.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        HEAR.set(Some(hear));
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, &class, &HSTRING::from(base::APP_NAME), WS_POPUP, 0, 0, 0, 0, None, None, Some(me.into()), None)?;
        if let Err(e) = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION) {
            say!("app", "Windows won't tell us about locking: {e}");
        }
        Ok(h)
    }
}

/// Nobody finds us by this window any more.
pub fn close(h: HWND) {
    unsafe {
        let _ = WTSUnRegisterSessionNotification(h);
        let _ = DestroyWindow(h);
    }
}

pub fn timer(h: HWND, id: usize, ms: u32) {
    unsafe { SetTimer(Some(h), id, ms, None) };
}
pub fn no_timer(h: HWND, id: usize) {
    unsafe {
        let _ = KillTimer(Some(h), id);
    }
}

fn tell(n: News) {
    if let Some(f) = HEAR.get() {
        // A mistake of ours must not end the program from inside a call of Windows.
        if std::panic::catch_unwind(|| f(n)).is_err() {
            say!("app", "a mistake while handling {n:?}");
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        ICON => {
            let at = POINT { x: (w.0 & 0xFFFF) as i16 as i32, y: (w.0 >> 16 & 0xFFFF) as i16 as i32 };
            tell(News::Icon { what: (l.0 & 0xFFFF) as u32, at });
        }
        WM_HOTKEY => tell(News::Key(w.0 as i32)),
        WM_INPUT => {
            tell(News::Mouse(l));
            return DefWindowProcW(h, m, w, l);
        }
        WM_TIMER if w.0 == LOOKS => {
            no_timer(h, LOOKS);
            tell(News::Looks);
        }
        WM_TIMER => tell(News::Timer(w.0)),
        WM_POWERBROADCAST => {
            match w.0 as u32 {
                PBT_APMSUSPEND => tell(News::Sleep),
                // Windows sends this one always, and a second one only when somebody is there.
                PBT_APMRESUMEAUTOMATIC => tell(News::Wake),
                _ => {}
            }
            return LRESULT(1);
        }
        WM_WTSSESSION_CHANGE => match w.0 as u32 {
            WTS_SESSION_LOCK => tell(News::Lock),
            WTS_SESSION_UNLOCK => tell(News::Unlock),
            // Two people are signed in, and now it's this one's turn.
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => tell(News::Front),
            _ => {}
        },
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            if w.0 != 0 {
                tell(News::End);
            }
        }
        // They come in bunches, so wait until it's quiet.
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => timer(h, LOOKS, 300),
        WM_CLOSE => tell(News::Close),
        _ if TASKBAR.with(|t| t.get() == Some(&m)) => tell(News::Taskbar),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

/// Was the volume moved with a key or the mouse just now? Windows shows its own bar then. A swipe on the headphones touches neither.
pub fn hands_on_the_pc() -> bool {
    let pressed = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } != 0;
    // Every key has to be asked: the answer also contains "pressed since you last asked".
    let keys = [VK_VOLUME_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE].map(pressed);
    keys.contains(&true) || unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0
}

/// How long ago the person signed in to Windows.
pub fn signed_in() -> Option<std::time::Duration> {
    unsafe {
        let (mut p, mut n) = (windows::core::PWSTR::null(), 0u32);
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfo, &mut p, &mut n).ok()?;
        let i = (n as usize >= size_of::<WTSINFOW>()).then(|| (p.0 as *const WTSINFOW).read_unaligned());
        WTSFreeMemory(p.0.cast());
        let i = i?;
        (i.LogonTime > 0 && i.CurrentTime >= i.LogonTime).then(|| std::time::Duration::from_nanos((i.CurrentTime - i.LogonTime) as u64 * 100))
    }
}

/// Windows is on its way down.
pub fn ending() -> bool {
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_answers() {
        // Where tests run as a service, nobody has signed in.
        assert!(super::signed_in().is_none_or(|t| t.as_secs() > 0));
        assert!(!super::ending());
        super::hands_on_the_pc();
    }
}
