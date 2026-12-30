//! The message loop. Every window, the icon by the clock and the shortcuts live on this one thread.
use std::{
    cell::Cell,
    collections::VecDeque,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicIsize, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::DwmFlush,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

type Job = Box<dyn FnOnce() + Send>;
static JOBS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
/// A window without a place on the screen: messages to it also arrive while a menu is open or a window is being moved.
static EAR: AtomicIsize = AtomicIsize::new(0);
const WAKE: u32 = WM_APP + 0x3F0;

/// Seconds since the program started. All movements use this clock.
pub fn clock() -> f64 {
    static T: OnceLock<Instant> = OnceLock::new();
    T.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Runs `f` on the window thread as soon as it's free. From any thread, returns at once.
pub fn post(f: impl FnOnce() + Send + 'static) {
    JOBS.lock().unwrap_or_else(|e| e.into_inner()).push_back(Box::new(f));
    let ear = EAR.load(Ordering::Acquire);
    if ear != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(ear as *mut _)), WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Ends [`run`]. From any thread.
pub fn quit() {
    post(|| unsafe { PostQuitMessage(0) });
}

fn jobs() {
    while let Some(j) = { JOBS.lock().unwrap_or_else(|e| e.into_inner()).pop_front() } {
        j();
    }
}

unsafe extern "system" fn ear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WAKE {
        jobs();
        return LRESULT(0);
    }
    DefWindowProcW(h, m, w, l)
}

/// Runs until [`quit`]. Call it on the thread that made the windows.
pub fn run() {
    unsafe {
        let me = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(ear), hInstance: me.into(), lpszClassName: w!("wl-ear"), ..Default::default() };
        RegisterClassW(&class);
        if let Ok(h) = CreateWindowExW(Default::default(), w!("wl-ear"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(me.into()), None) {
            EAR.store(h.0 as isize, Ordering::Release);
        }
        // Smooth movements and a panel that opens at once also when the processor is full.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        jobs();
        let mut m = MSG::default();
        loop {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    EAR.store(0, Ordering::Release);
                    return;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            match crate::window::frames() {
                Some(t) if t <= 0.002 => beat(),
                Some(t) => {
                    MsgWaitForMultipleObjectsEx(None, (t * 1000.0).ceil().clamp(1.0, 60_000.0) as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                None => {
                    MsgWaitForMultipleObjectsEx(None, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
    }
}

/// Waits for the next picture of the screen.
fn beat() {
    thread_local!(static FAST: Cell<u32> = const { Cell::new(0) });
    let t = Instant::now();
    let ok = unsafe { DwmFlush() }.is_ok();
    // With the screen off or on an invisible desktop it returns at once: never spin.
    if !ok || t.elapsed() < Duration::from_micros(300) {
        FAST.set(FAST.get() + 1);
        if !ok || FAST.get() > 4 {
            unsafe { MsgWaitForMultipleObjectsEx(None, 8, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        }
    } else {
        FAST.set(0);
    }
}
