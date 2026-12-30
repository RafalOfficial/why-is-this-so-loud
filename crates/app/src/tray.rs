//! The icon by the clock.
use crate::{power, texts, world::World};
use base::{hub::AppView, say};
use face::{Face, Icon, pets::Who};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            HiDpi::*,
            Input::{KeyboardAndMouse::GetDoubleClickTime, *},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

/// What the icon and its tooltip say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    pub icon: Icon,
    pub tip: String,
}

pub fn looks(w: &World, a: &AppView, dark: bool) -> Looks {
    let look = &w.settings.look;
    let on = w.on();
    let connected = on.or_else(|| w.sound.headsets.iter().find(|h| h.connected).map(|h| h.address));
    let battery = connected.and_then(|c| w.battery(c));
    let resting = a.rest_until.is_some() || w.loud.resting;
    let out = w.loud.output.as_ref();
    let icon = Icon {
        dark,
        battery: battery.map(|b| b.0).filter(|_| look.icon_battery || look.icon_percent),
        charging: battery.is_some_and(|b| b.1),
        percent: look.icon_percent,
        muted: out.is_some_and(|o| o.muted),
        hush: w.loud.hush,
        resting,
        elsewhere: connected.is_some() && on.is_none(),
        who: if look.pigeon { Who::Pigeon } else { Who::Fox },
        glasses: look.pigeon && look.pigeon_glasses,
    };

    let mut lines = vec![];
    if resting {
        let clock = a.rest_until.filter(|t| crate::state::seconds(*t) < crate::state::FOREVER).map(crate::clock::text);
        lines.push(texts::resting(clock.as_deref()));
    } else if !w.settings.set_up {
        // Until then nothing is changed, and nobody should wonder why.
        lines.push(texts::pick_first());
    } else if icon.muted {
        lines.push(texts::muted());
    } else if icon.hush {
        lines.push(texts::hushed());
    } else if !w.settings.loud.even {
        // Nobody holds a limit, so none is named. As in the panel.
        lines.push(texts::switched_off());
    } else if let Some(o) = out {
        // The same number and word as in the panel.
        lines.push(o.limit.map_or_else(|| texts::about(o.loudness), texts::limit));
    }
    if let Some(c) = connected {
        let p = w.pair(c).filter(|p| p.sure > base::pods::Sure::Several);
        let text = match p {
            Some(p) if p.whole.is_none() => {
                let v = |b: Option<base::pods::Battery>| b.map(|b| b.percent);
                texts::battery_buds(v(p.left), v(p.right), v(p.case))
            }
            _ => battery.map(|b| texts::battery_whole(b.0)).unwrap_or_default(),
        };
        let name = w.name(c);
        lines.push(if text.is_empty() { name } else { format!("{name}: {text}") });
        if icon.elsewhere {
            if let Some(o) = w.output() {
                lines.push(texts::elsewhere(&o.device));
            }
        }
    }
    if lines.is_empty() {
        lines.push(base::APP_NAME.into());
    }
    Looks { icon, tip: lines.join("\n") }
}

/// What the person did on the icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did {
    Open,
    Menu(POINT),
    /// Steps of the wheel, up is louder.
    Wheel(i32),
    Mute,
}

const ID: u32 = 1;
const AGAIN: usize = 1;
/// Pauses between tries to add the icon, in seconds. At sign-in the taskbar can be minutes away.
const PAUSES: [u32; 9] = [1, 1, 2, 4, 8, 15, 30, 60, 300];

pub struct Tray {
    window: HWND,
    looks: RefCell<Looks>,
    size: Cell<u32>,
    handle: Cell<HICON>,
    there: Cell<bool>,
    fails: Cell<usize>,
    /// We hear every movement of the mouse, because it's over the icon.
    listening: Cell<bool>,
    wheel: Cell<i32>,
    muted_at: Cell<Option<Instant>>,
    clicked_at: Cell<Option<Instant>>,
    /// Where the icon was, and when we asked.
    was_at: Cell<Option<(Instant, Option<RECT>)>>,
    /// The taskbar hangs: leave it alone until then, or every change would make us wait for it.
    hangs: Cell<Option<Instant>>,
}

impl Tray {
    pub fn new(window: HWND) -> Tray {
        Tray { window, looks: RefCell::default(), size: Cell::new(0), handle: Cell::default(), there: Cell::new(false), fails: Cell::new(0), listening: Cell::new(false), wheel: Cell::new(0), muted_at: Cell::new(None), clicked_at: Cell::new(None), was_at: Cell::new(None), hangs: Cell::new(None) }
    }
    pub fn there(&self) -> bool {
        self.there.get()
    }
    // Only the test door asks for these three.
    #[cfg_attr(not(feature = "lab"), allow(dead_code))]
    pub fn fails(&self) -> usize {
        self.fails.get()
    }
    #[cfg_attr(not(feature = "lab"), allow(dead_code))]
    pub fn now(&self) -> (Looks, u32) {
        (self.looks.borrow().clone(), self.size.get())
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.window, uID: ID, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, uCallbackMessage: power::ICON, hIcon: self.handle.get(), ..Default::default() };
        let mut tip = [0u16; 128];
        let text: Vec<u16> = self.looks.borrow().tip.encode_utf16().collect();
        let mut n = text.len().min(127);
        // Not in the middle of a sign that needs two.
        if n > 0 && n < text.len() && (0xD800..0xDC00).contains(&text[n - 1]) {
            n -= 1;
        }
        tip[..n].copy_from_slice(&text[..n]);
        d.szTip = tip;
        d
    }

    /// Shows this. Does nothing when it already looks like that.
    pub fn show(&self, l: Looks) {
        let size = size();
        let same = *self.looks.borrow() == l;
        if same && size == self.size.get() && self.there.get() {
            return;
        }
        let new = self.looks.borrow().icon != l.icon || size != self.size.get() || self.handle.get().is_invalid();
        let old = if new { self.handle.replace(icon(&Face::icon(size, l.icon), size)) } else { HICON::default() };
        self.size.set(size);
        *self.looks.borrow_mut() = l;
        // Without a taskbar only the timer tries again, not every change.
        if (self.there.get() || self.fails.get() == 0) && self.hangs.get().is_none_or(|t| Instant::now() >= t) {
            let t = Instant::now();
            self.bring();
            let hangs = t.elapsed().as_millis() > 800;
            self.hangs.set(hangs.then(|| Instant::now() + Duration::from_secs(20)));
            if hangs {
                say!("tray", "the taskbar took {} ms to answer", t.elapsed().as_millis());
                power::timer(self.window, AGAIN, 21_000);
            }
        }
        drop_icon(old);
    }
    fn bring(&self) {
        let d = self.data();
        unsafe {
            if self.there.get() && Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() {
                return;
            }
            // Adding can fail although the icon is there, when the taskbar answers too late. Changing it tells.
            let ok = Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool();
            if ok {
                let mut v = d;
                v.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &v);
                if self.fails.replace(0) > 0 {
                    say!("tray", "the icon is there");
                }
                power::no_timer(self.window, AGAIN);
            } else {
                let n = self.fails.get();
                if n == 0 {
                    say!("tray", "no taskbar yet, trying again");
                }
                self.fails.set(n + 1);
                power::timer(self.window, AGAIN, PAUSES[n.min(PAUSES.len() - 1)] * 1000);
            }
            self.there.set(ok);
        }
    }
    /// The taskbar is new, or it may have lost us while the PC slept.
    pub fn again(&self) {
        self.there.set(false);
        self.fails.set(0);
        self.listen(false);
        self.bring();
    }
    /// `true` = the timer was ours.
    pub fn timer(&self, id: usize) -> bool {
        if id == AGAIN {
            power::no_timer(self.window, AGAIN);
            // Either it isn't there yet, or it's behind because the taskbar was hanging.
            if !self.there.get() || self.hangs.take().is_some() {
                self.bring();
            }
        }
        id == AGAIN
    }
    pub fn remove(&self) {
        self.listen(false);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
        }
        self.there.set(false);
        drop_icon(self.handle.take());
    }

    /// Where the icon is on the screen. Nothing while Windows hides it behind the arrow.
    pub fn place(&self) -> Option<RECT> {
        if !self.there.get() {
            return None;
        }
        // A mouse can move a thousand times a second.
        if let Some((_, r)) = self.was_at.get().filter(|w| w.0.elapsed() < Duration::from_millis(400)) {
            return r;
        }
        let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: self.window, uID: ID, ..Default::default() };
        let r = unsafe { Shell_NotifyIconGetRect(&id) }.ok().filter(|r| r.right > r.left && r.bottom > r.top);
        self.was_at.set(Some((Instant::now(), r)));
        r
    }

    /// A message of the icon. `wheel` = the wheel over the icon counts, and with it a click with the wheel.
    pub fn message(&self, what: u32, at: POINT, wheel: bool) -> Option<Did> {
        // Enter on the icon comes as one more than a click.
        const KEY: u32 = NIN_SELECT + 1;
        match what {
            NIN_SELECT => self.clicked(),
            KEY => Some(Did::Open),
            WM_CONTEXTMENU => Some(Did::Menu(at)),
            WM_MBUTTONUP if wheel => self.mute(),
            WM_MOUSEMOVE | NIN_POPUPOPEN => {
                if wheel {
                    self.listen(true);
                }
                None
            }
            _ => None,
        }
    }
    /// A double click can arrive as two clicks, and the second one would shut what the first one has opened.
    fn clicked(&self) -> Option<Did> {
        let (now, gap) = (Instant::now(), Duration::from_millis(unsafe { GetDoubleClickTime() } as u64));
        if self.clicked_at.get().is_some_and(|t| now.duration_since(t) < gap) {
            return None;
        }
        self.clicked_at.set(Some(now));
        Some(Did::Open)
    }
    /// The middle button arrives over two ways, depending on the Windows. Once is enough.
    fn mute(&self) -> Option<Did> {
        let now = Instant::now();
        let twice = self.muted_at.replace(Some(now)).is_some_and(|t| now.duration_since(t).as_millis() < 300);
        (!twice).then_some(Did::Mute)
    }
    fn listen(&self, on: bool) {
        if self.listening.replace(on) == on {
            return;
        }
        self.wheel.set(0);
        let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { self.window } else { HWND::default() } };
        if unsafe { RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32) }.is_err() {
            self.listening.set(false);
        }
    }
    #[cfg_attr(not(feature = "lab"), allow(dead_code))]
    pub fn listening(&self) -> bool {
        self.listening.get()
    }
    /// The mouse did something. As soon as it isn't over the icon any more, or the person has switched the wheel off, we stop listening.
    pub fn mouse(&self, l: LPARAM, wheel: bool) -> Option<Did> {
        let mut p = POINT::default();
        let over = wheel && unsafe { GetCursorPos(&mut p) }.is_ok() && self.place().is_some_and(|r| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom);
        if !over {
            self.listen(false);
            return None;
        }
        let mut r = RAWINPUT::default();
        let mut n = size_of::<RAWINPUT>() as u32;
        let got = unsafe { GetRawInputData(HRAWINPUT(l.0 as *mut _), RID_INPUT, Some((&raw mut r).cast()), &mut n, size_of::<RAWINPUTHEADER>() as u32) };
        if got == u32::MAX || r.header.dwType != RIM_TYPEMOUSE.0 {
            return None;
        }
        let b = unsafe { r.data.mouse.Anonymous.Anonymous };
        if b.usButtonFlags as u32 & RI_MOUSE_WHEEL != 0 {
            return self.turned(b.usButtonData as i16 as i32).map(Did::Wheel);
        }
        if b.usButtonFlags as u32 & RI_MOUSE_MIDDLE_BUTTON_UP != 0 {
            return self.mute();
        }
        None
    }
    /// Fine wheels send many small turns. 120 of them are one step.
    fn turned(&self, by: i32) -> Option<i32> {
        let sum = if (self.wheel.get() ^ by) < 0 { by } else { self.wheel.get() + by };
        self.wheel.set(sum % WHEEL_DELTA as i32);
        Some(sum / WHEEL_DELTA as i32).filter(|n| *n != 0)
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}

/// How big the taskbar wants the icon, in real pixels.
fn size() -> u32 {
    unsafe {
        let dpi = FindWindowW(w!("Shell_TrayWnd"), None).map(|h| GetDpiForWindow(h)).ok().filter(|d| *d > 0).unwrap_or_else(|| GetDpiForSystem());
        GetSystemMetricsForDpi(SM_CXSMICON, dpi).clamp(16, 256) as u32
    }
}

fn drop_icon(i: HICON) {
    if !i.is_invalid() {
        unsafe {
            let _ = DestroyIcon(i);
        }
    }
}

/// Windows wants the colours of an icon as they are, not already multiplied with how solid they are.
fn icon(px: &[u32], size: u32) -> HICON {
    let straight = |p: u32| {
        let a = p >> 24;
        if a == 0 {
            return 0;
        }
        let c = |s: u32| ((p >> s & 0xFF) * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) << s;
        a << 24 | c(16) | c(8) | c(0)
    };
    if px.len() != (size * size) as usize {
        return HICON::default();
    }
    unsafe {
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size as i32, biHeight: -(size as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(colour) = CreateDIBSection(None, &head, DIB_RGB_COLORS, &mut bits, None, 0) else { return HICON::default() };
        for (i, p) in px.iter().enumerate() {
            *(bits as *mut u32).add(i) = straight(*p);
        }
        // Rows of a mask are whole words of 16 pixels.
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, Some(vec![0u8; (size.div_ceil(16) * 2 * size) as usize].as_ptr().cast()));
        let i = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: colour, ..Default::default() });
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(colour.into());
        i.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{demo, sound::Headset};
    use std::{sync::Arc, time::SystemTime};

    #[test]
    fn what_the_icon_says() {
        let a = AppView::default();
        let mut w = World::made_up(true);
        let l = looks(&w, &a, true);
        assert_eq!(l.tip, "Limit 72 dB\nAirPods Pro: left 80 %, right 70 %, case 60 %");
        assert_eq!(l.icon, Icon { dark: true, battery: Some(70), ..Default::default() });

        // The person's limit is the number, also when Windows' volume is far below it.
        let mut quiet = World::made_up(true);
        let o = Arc::make_mut(&mut quiet.loud).output.as_mut().unwrap();
        (o.loudness, o.limit) = (51.0, Some(72.0));
        assert!(looks(&quiet, &a, true).tip.starts_with("Limit 72 dB\n"));
        // Nobody has picked one yet.
        Arc::make_mut(&mut quiet.loud).output.as_mut().unwrap().limit = None;
        assert!(looks(&quiet, &a, true).tip.starts_with("About 51 dB\n"));

        // Connected, but the sound is on the speakers.
        let mut s = demo::sound(true);
        (s.outputs[0].default, s.outputs[1].default) = (false, true);
        w.sound = s.into();
        let l = looks(&w, &a, false);
        assert!(l.icon.elsewhere && l.tip.ends_with("The sound comes from: Realtek Audio"), "{}", l.tip);

        // Several AirPods are near: no battery that could be a stranger's.
        let mut p = demo::pods();
        p.pairs[0].sure = base::pods::Sure::Several;
        w.pods = p.into();
        let l = looks(&w, &a, false);
        assert!(l.icon.battery.is_none() && !l.tip.contains('%'), "{}", l.tip);

        w = World::made_up(false);
        assert_eq!(looks(&w, &a, false).tip, "Limit 72 dB");
        let soon = AppView { rest_until: Some(SystemTime::now() + Duration::from_secs(600)), ..Default::default() };
        assert!(looks(&w, &soon, false).tip.starts_with("Resting until ") && looks(&w, &soon, false).icon.resting);
        let long = AppView { rest_until: Some(crate::state::moment(crate::state::FOREVER)), ..Default::default() };
        assert_eq!(looks(&w, &long, false).tip, "Resting until you wake me");
        w.settings = Default::default();
        assert_eq!(looks(&w, &a, false).tip, "Click to pick your limit");
        // A limit that nobody holds isn't named.
        w.settings = World::made_up(false).settings;
        Arc::make_mut(&mut w.settings).loud.even = false;
        assert_eq!(looks(&w, &a, false).tip, "Switched off");
        // No output, no headphones: only who we are.
        let bare = World { settings: World::made_up(false).settings, ..Default::default() };
        assert_eq!(looks(&bare, &a, false).tip, base::APP_NAME);
    }
    #[test]
    fn other_headphones_have_one_number() {
        let mut w = World::made_up(true);
        let mut s = demo::sound(true);
        s.headsets[0] = Headset { address: 5, name: "WH-1000".into(), connected: true, ready: true, battery: Some(40), ..Default::default() };
        s.outputs[0].address = Some(5);
        w.sound = s.into();
        let l = looks(&w, &AppView::default(), true);
        assert_eq!((l.tip.as_str(), l.icon.battery), ("Limit 72 dB\nWH-1000: 40 %", Some(40)));
    }
    #[test]
    fn small_turns_add_up() {
        let t = Tray::new(HWND::default());
        assert_eq!([40, 40, 40, 240, -30, -90].map(|n| t.turned(n)), [None, None, Some(1), Some(2), None, Some(-1)]);
    }
    /// "Turn the wheel over it" stands for both, the turn and the click with the wheel, and the click arrives over two ways.
    #[test]
    fn a_wheel_that_is_switched_off_does_not_mute() {
        let (t, at) = (Tray::new(HWND::default()), POINT::default());
        assert_eq!(t.message(WM_MBUTTONUP, at, false), None);
        assert_eq!(t.message(WM_MOUSEMOVE, at, false), None);
        assert!(!t.listening());
        // Switched off while the mouse stands on the icon: the next thing it does isn't for us any more.
        t.listening.set(true);
        assert_eq!(t.mouse(LPARAM(0), false), None);
        assert!(!t.listening());
        // The other buttons don't care, and with the switch on it mutes.
        assert_eq!([NIN_SELECT, WM_CONTEXTMENU].map(|m| t.message(m, at, false)), [Some(Did::Open), Some(Did::Menu(at))]);
        assert_eq!(t.message(WM_MBUTTONUP, at, true), Some(Did::Mute));
    }
    #[test]
    fn a_double_click_opens_and_does_not_shut() {
        let (t, at) = (Tray::new(HWND::default()), POINT::default());
        let click = || t.message(NIN_SELECT, at, true);
        assert_eq!([click(), click(), click()], [Some(Did::Open), None, None]);
        t.clicked_at.set(Instant::now().checked_sub(Duration::from_secs(6)));
        assert_eq!(click(), Some(Did::Open));
        // Enter on the icon is no mouse.
        assert_eq!([0, 1].map(|_| t.message(NIN_SELECT + 1, at, true)), [Some(Did::Open); 2]);
    }
    /// Draws icons on black and compares: half see-through white has to be grey, not dark grey.
    #[test]
    fn windows_draws_our_colours() {
        unsafe {
            let n = 16u32;
            let i = icon(&vec![0x8080_8080u32; 256], n);
            assert!(!i.is_invalid());
            let dc = CreateCompatibleDC(None);
            let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: 16, biHeight: -16, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let b = CreateDIBSection(Some(dc), &head, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, b.into());
            DrawIconEx(dc, 0, 0, i, 16, 16, 0, None, DI_NORMAL).unwrap();
            let _ = GdiFlush();
            let got = *(bits as *const u32) & 0xFF;
            SelectObject(dc, old);
            let _ = (DeleteObject(b.into()), DeleteDC(dc));
            drop_icon(i);
            assert!((0x7E..=0x82).contains(&got), "{got:#x}");
        }
    }
}
