//! Windows: the panel and small cards float with stepped corners and a shadow, the settings are an ordinary window.
//! A window belongs to a [`View`], which draws itself through [`Ui`]. Everything happens on the thread that runs [`crate::run`].
use crate::{
    access,
    canvas::{Canvas, Px, Rgb},
    image::{self, Image},
    look::{DAY, Look},
    run::clock,
    ui::{Clipboard, Input, Key, LARGE, Memory, Role, Ui},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::Path,
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*},
        UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Something that fills a window.
pub trait View {
    /// Short name for the test door and the log.
    fn name(&self) -> &'static str;
    /// Draws everything and reacts to what the person does. A floating window says how big it wants to be with `ui.want`.
    fn draw(&mut self, ui: &mut Ui);
    fn closed(&mut self) {}
    /// Everything in the window is this much bigger or smaller. Asked once, when it opens or the screen changes.
    fn zoom(&self) -> f32 {
        1.0
    }
    /// Only for [`Shape::Free`]: where the next picture goes. Called before every one, with the mouse in pixels of the whole desktop.
    /// `asked` = something happened, so it has to be drawn.
    fn next(&mut self, _now: f64, _mouse: (i32, i32), _asked: bool) -> Next {
        Next::Rest(1.0)
    }
}

/// What a window of [`Shape::Free`] does next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    /// It would look like the last picture: ask again in so many seconds.
    Rest(f32),
    /// Its upper left corner in pixels of the whole desktop, its size in units, and how many pixels a unit has there.
    Draw { at: (i32, i32), size: (f32, f32), scale: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Floats, takes the keyboard, closes when the person clicks somewhere else.
    Panel,
    /// Floats and never takes the keyboard.
    Note,
    /// Stands on the taskbar without any frame or background, and never takes the keyboard. Where it stands is up to the view.
    Pet,
    /// The same, anywhere on any screen: see [`View::next`].
    Free,
    /// An ordinary window. Sizes in units.
    Frame { title: String, w: f32, h: f32, min: (f32, f32) },
}

/// Where a floating window appears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// By the clock, over this icon if it's known.
    Tray(Option<RECT>),
    /// -1 left or top, 0 middle, 1 right or bottom. Of the main screen, or the one with this point.
    Corner(i32, i32, Option<POINT>),
}

/// One of the screens. Everything in pixels of the whole desktop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    /// The same when it was gone and comes back. It says nothing about the screen or the person.
    pub id: String,
    pub main: bool,
    /// All of it, and what the taskbar leaves free.
    pub all: RECT,
    pub free: RECT,
    /// Pixels per unit.
    pub scale: f32,
}

/// Memory that Windows can show without copying it to somewhere else first.
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}
impl Surface {
    fn new(w: i32, h: i32) -> Result<Surface> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let i = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = match CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let old = SelectObject(dc, bmp.into());
            Ok(Surface { dc, bmp, old, bits: bits as *mut u32, w, h })
        }
    }
    fn px(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct State {
    surface: Option<Surface>,
    /// The empty picture with only the shadow, for floating windows.
    shadow: Vec<u32>,
    scale: f32,
    /// Size of the content in units.
    size: (f32, f32),
    mem: Memory,
    opened: f64,
    last: f64,
    /// When it has to be drawn again.
    next: Option<f64>,
    /// 0 = not there, 1 = there.
    shown: f32,
    leaving: bool,
    spot: Spot,
    ever: bool,
    adapter: Option<accesskit_windows::Adapter>,
    told: Vec<crate::ui::Node>,
    /// Where a screen reader believes the keyboard is.
    told_focus: Option<String>,
    /// A screen reader needs a moment after its first question until it listens. Alerts wait for that.
    alerts_from: f64,
    tracking: bool,
    /// The view wants every key for itself, see [`Ui::raw`].
    raw: bool,
    slowest: f32,
    took: f32,
    /// Where a pet stands, in units from the left edge of the screen.
    stand: f32,
    /// The corner of something that goes anywhere, in pixels.
    stands: (i32, i32),
}

struct Inner {
    hwnd: Cell<HWND>,
    shape: Shape,
    name: &'static str,
    view: RefCell<Box<dyn View>>,
    st: RefCell<State>,
}

#[derive(Clone)]
pub struct Window(Rc<Inner>);

thread_local! {
    static ALL: RefCell<HashMap<isize, Rc<Inner>>> = RefCell::new(HashMap::new());
    static LOOK: Cell<&'static Look> = const { Cell::new(&DAY) };
    static STILL: Cell<bool> = const { Cell::new(false) };
    static LATER: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(vec![]) };
    static LEFT: RefCell<HashMap<&'static str, f64>> = RefCell::new(HashMap::new());
    /// The screens, and when they were looked at.
    static SCREENS: RefCell<Option<(f64, Rc<Vec<Screen>>)>> = const { RefCell::new(None) };
    /// Their names, by the handle Windows gives each one until something is plugged in or out. Asking for them takes a while.
    static NAMES: RefCell<HashMap<isize, String>> = RefCell::new(HashMap::new());
    /// When they were asked. A window that is open hears it when something is different, but there isn't always one.
    static NAMED: Cell<f64> = const { Cell::new(0.0) };
    static PRETEND: RefCell<Pretend> = const { RefCell::new(Pretend { screens: None, mouse: None }) };
    /// When the mouse clicked something that opens the panel, in ms of Windows' clock.
    static ONCE: Cell<Option<u32>> = const { Cell::new(None) };
    /// Where the panel opens instead of at the icon by the clock, and until when that counts.
    static ELSEWHERE: Cell<Option<(f64, RECT)>> = const { Cell::new(None) };
}
/// What was clicked just now opens the panel, and it looks like something for a double click. The second half isn't meant for the panel,
/// which can lie over it by then. It counts when the mouse did it: on a slow PC the panel takes longer to open than that, and the click waits.
pub fn once() {
    ONCE.set(Some(unsafe { GetMessageTime() } as u32));
}
fn second_half(first: Option<u32>, now: u32, long: f64) -> bool {
    first.is_some_and(|t| now.wrapping_sub(t) < (long * 1000.0) as u32)
}
/// The panel that opens in a moment goes into the corner of this screen, and not to the icon by the clock.
pub fn panel_on(s: &Screen) {
    let (x, y) = (s.all.right - 1, s.all.bottom - 1);
    ELSEWHERE.set(Some((clock() + 2.0, RECT { left: x, top: y, right: x, bottom: y })));
}
/// Where that is, once.
pub fn elsewhere() -> Option<RECT> {
    ELSEWHERE.take().filter(|e| clock() < e.0).map(|e| e.1)
}
/// For tests: other screens than the real ones, and a mouse that somebody else moves.
struct Pretend {
    screens: Option<Rc<Vec<Screen>>>,
    mouse: Option<(i32, i32)>,
}
/// For tests: from now on these are the screens. `None` = the real ones again.
pub fn pretend_screens(s: Option<Vec<Screen>>) {
    PRETEND.with_borrow_mut(|p| p.screens = s.map(Rc::new));
}
/// For tests: from now on the mouse is here. `None` = the real one again.
pub fn pretend_mouse(m: Option<(i32, i32)>) {
    PRETEND.with_borrow_mut(|p| p.mouse = m);
}
/// Where the mouse is, in pixels of the whole desktop.
pub fn mouse() -> Option<(i32, i32)> {
    PRETEND.with_borrow(|p| p.mouse).or_else(|| {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
    })
}
/// All screens. Windows is asked again after a second, or when it says that something is different.
pub fn screens() -> Rc<Vec<Screen>> {
    if let Some(s) = PRETEND.with_borrow(|p| p.screens.clone()) {
        return s;
    }
    if let Some((_, s)) = SCREENS.with_borrow(|s| s.clone()).filter(|s| clock() - s.0 < 1.0) {
        return s;
    }
    let s = Rc::new(look_at_screens());
    SCREENS.set(Some((clock(), s.clone())));
    s
}
/// Something about the screens is different: everything about them is asked again.
fn forget_screens() {
    SCREENS.set(None);
    NAMES.with_borrow_mut(|n| n.clear());
}
fn look_at_screens() -> Vec<Screen> {
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
        (*(all.0 as *mut Vec<HMONITOR>)).push(m);
        true.into()
    }
    let mut all: Vec<HMONITOR> = vec![];
    if clock() - NAMED.get() > 60.0 {
        NAMES.with_borrow_mut(|n| n.clear());
        NAMED.set(clock());
    }
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter()
        .filter_map(|m| unsafe {
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO).ok().ok()?;
            let id = NAMES.with_borrow_mut(|n| n.entry(m.0 as isize).or_insert_with(|| name_of(&i.szDevice)).clone());
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            Some(Screen { id, main: i.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0, all: i.monitorInfo.rcMonitor, free: i.monitorInfo.rcWork, scale: x.max(96) as f32 / 96.0 })
        })
        .collect()
}
/// The name of a screen. Its place at the graphics card can change, what it says about itself can't.
fn name_of(card: &[u16; 32]) -> String {
    let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    let known = unsafe { EnumDisplayDevicesW(PCWSTR(card.as_ptr()), 0, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool() && d.DeviceID[0] != 0;
    let name = if known { &d.DeviceID[..] } else { &card[..] };
    let id = name.iter().take_while(|c| **c != 0).fold(0xCBF2_9CE4_8422_2325u64, |h, c| (h ^ *c as u64).wrapping_mul(0x100_0000_01B3));
    format!("{id:016x}")
}

/// Free dots around a floating window, for its shadow.
const MARGIN: i32 = 5;
impl Shape {
    /// Real pixels around the content.
    fn margin(&self, dot: i32) -> i32 {
        if matches!(self, Shape::Panel | Shape::Note) { MARGIN * dot } else { 0 }
    }
}

/// Colours and "hold still" for every window, now and later.
pub fn style(look: &'static Look, still: bool) {
    LOOK.set(look);
    STILL.set(still);
    for w in all() {
        w.frame_colours();
        w.redraw();
    }
}
/// Something changed that any window may show.
pub fn redraw_all() {
    all().iter().for_each(|w| w.redraw());
}
pub fn look() -> &'static Look {
    LOOK.get()
}
/// So long after a click the second half of a double click can still come, in seconds. Never more than half a second.
pub fn twice() -> f64 {
    (unsafe { GetDoubleClickTime() } as f64 / 1000.0).clamp(0.2, 0.5)
}
/// Nothing may move by itself.
pub fn still() -> bool {
    STILL.get()
}

/// Runs `f` on this thread right after what is happening now, for example opening a window from inside of a view.
pub fn defer(f: impl FnOnce() + 'static) {
    LATER.with_borrow_mut(|l| l.push(Box::new(f)));
}

/// `WL_DEBUG=1` writes into the log what windows do.
fn debug(t: impl FnOnce() -> String) {
    thread_local!(static ON: bool = std::env::var_os("WL_DEBUG").is_some());
    if ON.with(|o| *o) {
        base::say!("window", "{}", t());
    }
}
fn all() -> Vec<Window> {
    ALL.with_borrow(|a| a.values().cloned().map(Window).collect())
}
/// The open window with this name.
pub fn find(name: &str) -> Option<Window> {
    ALL.with_borrow(|a| a.values().find(|w| w.name == name && !w.st.borrow().leaving).cloned()).map(Window)
}
/// Seconds since the window with this name began to close. A click on the icon by the clock closes the panel, because the
/// panel loses the keyboard, and then asks to open it: that must not open it again.
pub fn left(name: &str) -> f64 {
    LEFT.with_borrow(|l| l.get(name).map_or(f64::MAX, |t| clock() - t))
}
pub fn names() -> Vec<&'static str> {
    let mut v: Vec<_> = ALL.with_borrow(|a| a.values().filter(|w| !w.st.borrow().leaving).map(|w| w.name).collect());
    v.sort();
    v
}

/// Draws the windows that need it. Returns the seconds until the next one does.
pub(crate) fn frames() -> Option<f32> {
    loop {
        let l = LATER.with_borrow_mut(std::mem::take);
        if l.is_empty() {
            break;
        }
        l.into_iter().for_each(|f| f());
    }
    let mut soonest: Option<f64> = None;
    for w in all() {
        let next = w.0.st.borrow().next;
        if next.is_some() && unsafe { IsIconic(w.0.hwnd.get()) }.as_bool() {
            // Nobody sees it. It's drawn again when it comes back.
            w.0.st.borrow_mut().next = None;
            continue;
        }
        if next.is_some_and(|t| t <= clock() + 0.001) {
            w.paint(Input::None);
        }
        if let Some(t) = w.0.st.borrow().next {
            soonest = Some(soonest.map_or(t, |s| s.min(t)));
        }
    }
    // What was put off while drawing, for example news for a screen reader, must not wait for the next message.
    if LATER.with_borrow(|l| !l.is_empty()) {
        return Some(0.0);
    }
    soonest.map(|t| (t - clock()).max(0.0) as f32)
}

struct Clip;
impl Clipboard for Clip {
    fn get(&self) -> Option<String> {
        unsafe {
            OpenClipboard(None).ok()?;
            let t = GetClipboardData(13).ok().and_then(|h| {
                let g = HGLOBAL(h.0);
                let p = GlobalLock(g) as *const u16;
                if p.is_null() {
                    return None;
                }
                let n = (0..GlobalSize(g) / 2).take_while(|i| *p.add(*i) != 0).count();
                let t = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                let _ = GlobalUnlock(g);
                Some(t)
            });
            let _ = CloseClipboard();
            t
        }
    }
    fn set(&self, t: &str) {
        let w: Vec<u16> = t.encode_utf16().chain([0]).collect();
        clip_out(&[(13, bytes_of(&w))]);
    }
}
fn bytes_of<T: Copy>(v: &[T]) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, size_of_val(v)).to_vec() }
}
fn clip_out(all: &[(u32, Vec<u8>)]) -> bool {
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let mut ok = EmptyClipboard().is_ok();
        for (kind, data) in all {
            let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else { continue };
            let p = GlobalLock(g) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                let _ = GlobalUnlock(g);
                ok &= SetClipboardData(*kind, Some(HANDLE(g.0))).is_ok();
            }
        }
        let _ = CloseClipboard();
        ok
    }
}
/// Puts a picture into the clipboard, for pasting it into a chat.
pub fn copy_picture(i: &Image) -> bool {
    let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: i.w, biHeight: i.h, biPlanes: 1, biBitCount: 32, biSizeImage: (i.w * i.h * 4) as u32, ..Default::default() };
    let mut dib = bytes_of(&[head]);
    for y in (0..i.h).rev() {
        dib.extend(bytes_of(&i.px[(y * i.w) as usize..((y + 1) * i.w) as usize]));
    }
    clip_out(&[(8, dib)])
}

/// Draws a view into a picture, without any window. For tests, the README and the fox's week.
pub fn picture(view: &mut dyn View, w: f32, h: f32, scale: f32, look: &Look, floats: bool) -> Image {
    let mut mem = Memory::default();
    let mut size = (w, h);
    let mut out = Image::default();
    for round in 0..8 {
        let (pw, ph) = ((size.0 * scale).round() as i32, (size.1 * scale).round() as i32);
        out = Image { w: pw, h: ph, px: vec![0; (pw * ph) as usize] };
        let mut ui = Ui::new(Canvas::new(pw, ph, &mut out.px), look, scale, 10.0, 0.0, true, &mut mem, Input::None, &Clip);
        view.draw(&mut ui);
        ui.end();
        let (redo, want) = (ui.redo, ui.want);
        let bigger = want.filter(|w| floats && ((w.0 - size.0).abs() > 0.3 || (w.1 - size.1).abs() > 0.3));
        if let Some(w) = bigger {
            size = w;
        }
        if !redo && bigger.is_none() && round > 0 {
            break;
        }
    }
    if floats {
        let dot = ((3.0 * scale).round() as i32).max(1);
        let empty = vec![0; out.px.len()];
        corners(&mut out.px, &empty, out.w, Px::new(0, 0, out.w, out.h), dot);
    }
    out
}

/// Draws a view without a window for some seconds, 60 pictures a second, and gives every `each`th of them. `pointer` is where
/// the mouse is and `input` what happens in a picture, by its number. For films and tests.
pub fn film(view: &mut dyn View, size: (f32, f32), scale: f32, look: &Look, secs: f32, each: usize, mut mouse: impl FnMut(usize) -> (Option<(f32, f32)>, Input)) -> Vec<Image> {
    let (mut mem, mut size, mut out) = (Memory::default(), size, vec![]);
    for n in 0..(secs * 60.0) as usize {
        let (p, mut input) = mouse(n);
        mem.pointer = p;
        for _ in 0..4 {
            let (w, h) = ((size.0 * scale).round() as i32, (size.1 * scale).round() as i32);
            let mut i = Image { w, h, px: vec![0; (w * h) as usize] };
            let mut ui = Ui::new(Canvas::new(w, h, &mut i.px), look, scale, n as f64 / 60.0, 1.0 / 60.0, false, &mut mem, std::mem::take(&mut input), &Clip);
            view.draw(&mut ui);
            ui.end();
            let (redo, want) = (ui.redo, ui.want.unwrap_or(size));
            let same = (want.0 - size.0).abs() < 0.3 && (want.1 - size.1).abs() < 0.3;
            size = want;
            if same && !redo {
                if n % each == 0 {
                    out.push(i);
                }
                break;
            }
        }
    }
    out
}

/// Draws a view without a window and clicks one widget in it. For tests and pictures. `false` = there is no such widget to click.
pub fn click_in(view: &mut dyn View, id: &str) -> bool {
    let mut mem = Memory::default();
    let mut size = (900.0, 1400.0);
    let mut there = false;
    for input in [Input::None, Input::None, Input::Click(id.into()), Input::None] {
        let (w, h) = (size.0 as i32, size.1 as i32);
        let mut px = vec![0; (w * h) as usize];
        let mut ui = Ui::new(Canvas::new(w, h, &mut px), LOOK.get(), 1.0, 10.0, 0.0, true, &mut mem, input, &Clip);
        view.draw(&mut ui);
        ui.end();
        size = ui.want.unwrap_or(size);
        there |= mem.nodes.iter().any(|n| n.id == id && n.focusable);
    }
    there
}

/// Cuts stepped corners: what was there before the window was drawn comes back.
fn corners(px: &mut [u32], under: &[u32], stride: i32, r: Px, dot: i32) {
    for (k, s) in LARGE.iter().enumerate() {
        for j in 0..dot {
            let k = k as i32 * dot + j;
            for y in [r.y + k, r.y + r.h - 1 - k] {
                for x in 0..s * dot {
                    for x in [r.x + x, r.x + r.w - 1 - x] {
                        let i = (y * stride + x) as usize;
                        px[i] = under[i];
                    }
                }
            }
        }
    }
}

impl Window {
    /// Opens a window. If one with this name is open, it comes to the front instead.
    /// How long it took from here to the first picture is in the test door's `opened_ms`.
    pub fn open(shape: Shape, spot: Spot, view: Box<dyn View>) -> Option<Window> {
        let began = clock();
        if let Some(w) = find(view.name()) {
            w.front();
            return Some(w);
        }
        let spot = match shape {
            Shape::Panel => elsewhere().map_or(spot, |r| Spot::Tray(Some(r))),
            _ => spot,
        };
        unsafe {
            let me: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            let class = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: me, lpszClassName: w!("wl-window"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hIcon: LoadIconW(Some(me), PCWSTR(1 as *const u16)).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&class);
            let (title, style, ex) = match &shape {
                Shape::Panel => ("Why Is This So Loud?".to_string(), WS_POPUP, WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST),
                Shape::Note | Shape::Pet | Shape::Free => ("Why Is This So Loud?".to_string(), WS_POPUP, WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE),
                Shape::Frame { title, .. } => (title.clone(), WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0)),
            };
            let scale = scale_at(spot_point(&spot)) * view.zoom();
            let size = match &shape {
                Shape::Frame { w, h, .. } => (*w, *h),
                _ => (320.0, 200.0),
            };
            let inner = Rc::new(Inner {
                hwnd: Cell::new(HWND::default()),
                name: view.name(),
                view: RefCell::new(view),
                st: RefCell::new(State {
                    surface: None,
                    shadow: vec![],
                    scale,
                    size,
                    mem: Memory::default(),
                    opened: clock(),
                    last: clock(),
                    next: Some(0.0),
                    shown: 0.0,
                    leaving: false,
                    spot,
                    ever: false,
                    adapter: None,
                    told: vec![],
                    told_focus: None,
                    alerts_from: 0.0,
                    tracking: false,
                    raw: false,
                    slowest: 0.0,
                    took: 0.0,
                    stand: 0.0,
                    stands: (0, 0),
                }),
                shape,
            });
            let (mut x, mut y, mut w, mut h) = (0, 0, 10, 10);
            if let Shape::Frame { .. } = inner.shape {
                let mut r = RECT { left: 0, top: 0, right: (size.0 * scale) as i32, bottom: (size.1 * scale) as i32 };
                let _ = AdjustWindowRectExForDpi(&mut r, style, false, ex, (scale * 96.0) as u32);
                (w, h) = (r.right - r.left, r.bottom - r.top);
                let a = work_area(spot_point(&spot));
                (w, h) = (w.min(a.right - a.left), h.min(a.bottom - a.top));
                (x, y) = (a.left + (a.right - a.left - w) / 2, a.top + (a.bottom - a.top - h) / 2);
            }
            let hwnd = CreateWindowExW(ex, w!("wl-window"), &HSTRING::from(title), style, x, y, w, h, None, None, Some(me), None).ok()?;
            let made = clock();
            debug(|| format!("{} {hwnd:?}: opens", inner.name));
            inner.hwnd.set(hwnd);
            ALL.with_borrow_mut(|a| a.insert(hwnd.0 as isize, inner.clone()));
            let win = Window(inner);
            win.frame_colours();
            win.fit();
            win.paint(Input::None);
            let drawn = clock();
            match win.0.shape {
                Shape::Frame { .. } | Shape::Panel => {
                    let _ = ShowWindow(hwnd, SW_SHOWNA);
                    to_front(hwnd);
                }
                Shape::Note | Shape::Pet | Shape::Free => {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
            if let Ok(mut s) = win.0.st.try_borrow_mut() {
                s.took = ((clock() - began) * 1000.0) as f32;
                if s.took > 150.0 {
                    let ms = |a: f64, b: f64| ((b - a) * 1000.0).round();
                    base::say!("window", "{} opened slowly: made {} ms, drawn {} ms, shown {} ms", win.0.name, ms(began, made), ms(made, drawn), ms(drawn, clock()));
                }
            }
            Some(win)
        }
    }

    pub fn front(&self) {
        unsafe {
            let h = self.0.hwnd.get();
            if !matches!(self.0.shape, Shape::Note | Shape::Pet | Shape::Free) {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                to_front(h);
            }
        }
    }
    pub fn name(&self) -> &'static str {
        self.0.name
    }
    /// Where its content is, without the shadow, in pixels of the whole desktop.
    pub fn place(&self) -> Option<RECT> {
        let m = self.edge(self.0.st.try_borrow().ok()?.scale);
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.0.hwnd.get(), &mut r) }.ok()?;
        Some(RECT { left: r.left + m, top: r.top + m, right: r.right - m, bottom: r.bottom - m })
    }
    /// Pixels per unit.
    pub fn scale(&self) -> f32 {
        self.0.st.try_borrow().map_or(1.0, |s| s.scale)
    }
    /// Another window of ours lets go of something, and this one holds it from now on. `false` = the button is up already.
    pub fn hold(&self, id: &str) -> bool {
        // As far as the messages go that have been read: if it goes up after that, this window hears it.
        if PRETEND.with_borrow(|p| p.mouse.is_none()) && unsafe { GetKeyState(VK_LBUTTON.0 as i32) } >= 0 {
            return false;
        }
        if let Ok(mut s) = self.0.st.try_borrow_mut() {
            s.mem.hold(id);
            // It was there a moment ago, in the other window: so it doesn't have to fade in.
            (s.shown, s.next) = (1.0, Some(0.0));
        }
        unsafe {
            SetCapture(self.0.hwnd.get());
        }
        true
    }
    /// Something it shows has changed.
    pub fn redraw(&self) {
        if let Ok(mut s) = self.0.st.try_borrow_mut() {
            s.next = Some(0.0);
        }
    }
    /// Closes it at once, because what was in it is somewhere else now.
    pub fn close_now(&self) {
        self.gone();
    }
    /// Closes it. Floating ones fade away first.
    pub fn close(&self) {
        debug(|| format!("{} {:?}: asked to close", self.0.name, self.0.hwnd.get()));
        let float = !matches!(self.0.shape, Shape::Frame { .. });
        {
            let Ok(mut s) = self.0.st.try_borrow_mut() else { return };
            if float && !STILL.get() && s.shown > 0.0 {
                if !s.leaving {
                    LEFT.with_borrow_mut(|l| l.insert(self.0.name, clock()));
                    s.leaving = true;
                    s.next = Some(0.0);
                    s.last = clock();
                }
                return;
            }
        }
        self.gone();
    }
    fn gone(&self) {
        let h = self.0.hwnd.get();
        let had = ALL.with_borrow_mut(|a| a.remove(&(h.0 as isize)));
        if had.is_some() {
            debug(|| format!("{} {h:?}: gone", self.0.name));
            let t = clock();
            unsafe {
                let _ = DestroyWindow(h);
            }
            if clock() - t > 0.1 {
                base::say!("window", "{} took {:.0} ms to go away", self.0.name, (clock() - t) * 1000.0);
            }
            self.0.view.borrow_mut().closed();
            if ALL.with_borrow(|a| a.is_empty()) {
                crate::text::forget();
            }
        }
    }

    fn frame_colours(&self) {
        if let Shape::Frame { .. } = self.0.shape {
            let l = LOOK.get();
            let h = self.0.hwnd.get();
            let bgr = |c: Rgb| {
                let (r, g, b) = c.parts();
                b << 16 | g << 8 | r
            };
            unsafe {
                let dark = BOOL::from(l.night);
                let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
                // Windows 11 lets the title bar have our colours; Windows 10 says no, and that's fine.
                for (a, c) in [(DWMWA_CAPTION_COLOR, l.pan), (DWMWA_TEXT_COLOR, l.ink)] {
                    let c = bgr(c);
                    let _ = DwmSetWindowAttribute(h, a, &c as *const _ as *const _, 4);
                }
            }
        }
    }
    /// The size of an ordinary window, after it was moved, resized or shown on another screen.
    fn fit(&self) {
        if let Shape::Frame { .. } = self.0.shape {
            unsafe {
                let h = self.0.hwnd.get();
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                // Minimized there is no room at all. Coming back sends its size again.
                if IsIconic(h).as_bool() || r.right <= 0 || r.bottom <= 0 {
                    return;
                }
                if let Ok(mut s) = self.0.st.try_borrow_mut() {
                    s.scale = GetDpiForWindow(h).max(96) as f32 / 96.0;
                    s.size = (r.right as f32 / s.scale, r.bottom as f32 / s.scale);
                }
            }
        }
    }

    /// One picture, with one thing that happened.
    fn paint(&self, input: Input) {
        let t0 = clock();
        let float = !matches!(self.0.shape, Shape::Frame { .. });
        let (mut closes, mut gone) = (false, false);
        let mut show = None;
        // Where an open panel is, without its shadow.
        let panel = (self.0.shape == Shape::Note)
            .then(|| all().into_iter().find(|w| w.0.shape == Shape::Panel))
            .flatten()
            .and_then(|w| {
                let s = w.0.st.try_borrow().ok().filter(|s| !s.leaving)?;
                let m = MARGIN * ((3.0 * s.scale).round() as i32).max(1);
                let mut r = RECT::default();
                unsafe { GetWindowRect(w.0.hwnd.get(), &mut r) }.ok()?;
                Some(RECT { left: r.left + m, top: r.top + m, right: r.right - m, bottom: r.bottom - m })
            });
        // And the first run or the settings, which open in the same corner. They have their buttons there.
        let frames: Vec<RECT> = if self.0.shape == Shape::Note {
            let there = |w: &Window| {
                let mut r = RECT::default();
                (matches!(w.0.shape, Shape::Frame { .. }) && unsafe { GetWindowRect(w.0.hwnd.get(), &mut r) }.is_ok()).then_some(r)
            };
            all().iter().filter_map(there).collect()
        } else {
            vec![]
        };
        {
            let (Ok(mut s), Ok(mut v)) = (self.0.st.try_borrow_mut(), self.0.view.try_borrow_mut()) else {
                // Windows can come in here in the middle of something else.
                if input != Input::None {
                    base::say!("window", "{} was busy and didn't hear {input:?}", self.0.name);
                }
                return;
            };
            let s = &mut *s;
            let dt = ((t0 - s.last) as f32).clamp(0.0, 0.05);
            s.last = t0;
            let still = STILL.get();
            let mut input = input;
            let mut corner = None;
            if self.0.shape == Shape::Free {
                // The first ones and the last ones have to be drawn, it fades in and out. And whatever somebody does with it.
                let asked = input != Input::None || !s.ever || s.leaving || s.shown < 1.0;
                let at = mouse().unwrap_or((i32::MIN / 2, i32::MIN / 2));
                match v.next(t0 - s.opened, at, asked) {
                    Next::Rest(secs) => {
                        s.next = Some(t0 + secs as f64);
                        if !asked {
                            return self.tell(s);
                        }
                    }
                    Next::Draw { at: p, size, scale } => {
                        s.mem.shift((s.stands.0 - p.0) as f32 / scale, (s.stands.1 - p.1) as f32 / scale);
                        (s.scale, s.size, corner) = (scale, size, Some(POINT { x: p.0, y: p.1 }));
                        // It moves under the mouse, so what the last message said may not be true any more.
                        if s.tracking || unsafe { GetCapture() } == self.0.hwnd.get() {
                            s.mem.pointer = Some(((at.0 - p.0) as f32 / scale, (at.1 - p.1) as f32 / scale));
                        }
                        s.stands = (p.0, p.1);
                    }
                }
            }
            let a = free_area(&s.spot, s.scale);
            let room = (a.bottom - a.top) as f32 / s.scale - 24.0;
            let cursor = (self.0.shape == Shape::Pet).then(|| cursor_from(self.0.hwnd.get(), s.scale)).flatten();
            for round in 0..6 {
                let dot = ((3.0 * s.scale).round() as i32).max(1);
                let m = self.0.shape.margin(dot);
                let (cw, ch) = (((s.size.0 * s.scale).round() as i32).max(1), ((s.size.1 * s.scale).round() as i32).max(1));
                let (w, h) = (cw + 2 * m, ch + 2 * m);
                if s.surface.as_ref().is_none_or(|x| (x.w, x.h) != (w, h)) {
                    s.surface = None;
                    match Surface::new(w, h) {
                        Ok(x) => s.surface = Some(x),
                        Err(e) => {
                            base::say!("window", "no memory for a picture of {w} x {h}: {e}");
                            s.next = Some(clock() + 1.0);
                            return;
                        }
                    }
                    s.shadow = if m > 0 { shadow(w, h, m, dot) } else if float { vec![0; (w * h) as usize] } else { vec![] };
                }
                let px = s.surface.as_mut().unwrap().px();
                if float {
                    px.copy_from_slice(&s.shadow);
                }
                let c = Canvas::part(cw, ch, w, &mut px[(m * w + m) as usize..]);
                let mut ui = Ui::new(c, LOOK.get(), s.scale, t0 - s.opened, if round == 0 { dt } else { 0.0 }, still, &mut s.mem, std::mem::take(&mut input), &Clip);
                ui.room = room;
                (ui.stand, ui.screen, ui.cursor) = (s.stand, (a.right - a.left) as f32 / s.scale, cursor);
                v.draw(&mut ui);
                ui.end();
                let (again, redo, want) = (ui.again, ui.redo, ui.want);
                closes |= ui.close;
                s.raw = ui.raw;
                s.stand = ui.stand;
                if m > 0 {
                    corners(s.surface.as_mut().unwrap().px(), &s.shadow, w, Px::new(m, m, cw, ch), dot);
                }
                s.next = again.map(|a| if a <= 0.0 { 0.0 } else { t0 + a as f64 });
                let mut more = redo;
                if let Some(z) = want.filter(|z| float && ((z.0 - s.size.0).abs() > 0.3 || (z.1 - s.size.1).abs() > 0.3)) {
                    s.size = z;
                    more = true;
                }
                if !more {
                    break;
                }
            }
            if float {
                let to = if s.leaving { 0.0 } else { 1.0 };
                if still {
                    s.shown = to;
                } else {
                    let step = dt.max(if s.ever { 0.0 } else { 0.008 }) / if s.leaving { 0.11 } else { 0.17 };
                    s.shown = (s.shown + if s.leaving { -step } else { step }).clamp(0.0, 1.0);
                }
                s.ever = true;
                gone = s.leaving && s.shown <= 0.0;
                if s.shown != to {
                    s.next = Some(0.0);
                }
                let dot = ((3.0 * s.scale).round() as i32).max(1);
                let x = s.surface.as_ref().unwrap();
                let up = s.shown * (2.0 - s.shown); // quick at first, then calm
                let (mut p, from) = place(&s.spot, x.w, x.h, self.0.shape.margin(dot), s.scale);
                if self.0.shape == Shape::Pet {
                    p = POINT { x: a.left + (s.stand * s.scale).round() as i32, y: a.bottom - x.h };
                } else if self.0.shape == Shape::Free {
                    p = corner.unwrap_or(POINT { x: s.stands.0, y: s.stands.1 });
                }
                // The panel may also be on another screen. Then nothing is in the way here.
                let here = |r: &RECT| monitor(Some(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 })).1 == monitor(spot_point(&s.spot)).1;
                if let (Shape::Note, Spot::Tray(_), Some(r)) = (&self.0.shape, &s.spot, panel.filter(here)) {
                    // Next to the panel instead of over it: on its left, or on its right when there is no room.
                    let gap = (12.0 * s.scale) as i32;
                    let a = work_area(spot_point(&s.spot));
                    let left = r.left - gap - x.w + MARGIN * dot;
                    p.x = if left + MARGIN * dot >= a.left { left } else { r.right + gap - MARGIN * dot };
                } else if let (Shape::Note, Spot::Tray(_)) = (&self.0.shape, &s.spot) {
                    let (m, gap) = (MARGIN * dot, (12.0 * s.scale) as i32);
                    let free = work_area(spot_point(&s.spot));
                    let here = |p: &POINT| RECT { left: p.x + m, top: p.y + m, right: p.x + x.w - m, bottom: p.y + x.h - m };
                    frames.iter().for_each(|f| p.x = beside(here(&p), *f, free, gap) - m);
                }
                let slide = if self.0.shape == Shape::Free { 0 } else { ((1.0 - up) * 14.0 * s.scale) as i32 };
                show = Some((x.dc, POINT { x: p.x + from.0 * slide, y: p.y + from.1 * slide }, SIZE { cx: x.w, cy: x.h }, (up * 255.0) as u8));
            }
            let took = (clock() - t0) as f32 * 1000.0;
            s.slowest = s.slowest.max(took);
            self.tell(s);
        }
        let h = self.0.hwnd.get();
        unsafe {
            if let Some((dc, p, z, a)) = show {
                let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: a, AlphaFormat: AC_SRC_ALPHA as u8 };
                let _ = UpdateLayeredWindow(h, None, Some(&p), Some(&z), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
            } else {
                let dc = GetDC(Some(h));
                self.blit(dc);
                ReleaseDC(Some(h), dc);
            }
        }
        if gone {
            self.gone();
        } else if closes {
            self.close();
        }
    }
    fn blit(&self, dc: HDC) {
        if let Ok(s) = self.0.st.try_borrow() {
            if let Some(x) = &s.surface {
                unsafe {
                    let _ = BitBlt(dc, 0, 0, x.w, x.h, Some(x.dc), 0, 0, SRCCOPY);
                }
            }
        }
    }
    /// Tells a screen reader what is new, if one listens.
    fn tell(&self, s: &mut State) {
        if let Some(a) = &mut s.adapter {
            let early = clock() < s.alerts_from;
            if early {
                s.next = Some(s.next.map_or(s.alerts_from, |n| n.min(s.alerts_from)));
            }
            let nodes: Vec<_> = s.mem.nodes.iter().filter(|n| !early || n.role != Role::Alert).cloned().collect();
            if s.told != nodes || s.told_focus != s.mem.focus {
                let t = access::tree(self.title(), &nodes, s.mem.focus.as_deref(), s.scale, self.edge(s.scale));
                if let Some(e) = a.update_if_active(|| t) {
                    defer(move || e.raise());
                }
                (s.told, s.told_focus) = (nodes, s.mem.focus.clone());
            }
        }
    }
    /// Real pixels between the edge of the window and its content: the shadow.
    fn edge(&self, scale: f32) -> i32 {
        self.0.shape.margin(((3.0 * scale).round() as i32).max(1))
    }
    fn title(&self) -> &str {
        match &self.0.shape {
            Shape::Frame { title, .. } => title,
            _ => "Why Is This So Loud?",
        }
    }

    fn message(&self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let h = self.0.hwnd.get();
        let float = !matches!(self.0.shape, Shape::Frame { .. });
        let done = Some(LRESULT(0));
        let at = |l: LPARAM| {
            let (x, y) = (l.0 as i16 as f32, (l.0 >> 16) as i16 as f32);
            let s = self.0.st.try_borrow().ok()?;
            let m = self.edge(s.scale) as f32;
            Some(((x - m) / s.scale, (y - m) / s.scale))
        };
        let point = |p: Option<(f32, f32)>| {
            if let Ok(mut s) = self.0.st.try_borrow_mut() {
                if s.mem.pointer != p {
                    s.mem.pointer = p;
                    s.next = Some(0.0);
                }
            }
        };
        match m {
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                unsafe {
                    let dc = BeginPaint(h, &mut p);
                    if !float {
                        self.blit(dc);
                    }
                    let _ = EndPaint(h, &p);
                }
                return done;
            }
            WM_MOUSEMOVE => {
                point(at(l));
                if let Ok(mut s) = self.0.st.try_borrow_mut() {
                    if !s.tracking {
                        s.tracking = true;
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                        unsafe {
                            let _ = TrackMouseEvent(&mut t);
                        }
                    }
                }
                return done;
            }
            WM_MOUSELEAVE => {
                if let Ok(mut s) = self.0.st.try_borrow_mut() {
                    s.tracking = false;
                }
                // Whoever pulls something keeps it, also beyond the edge.
                if unsafe { GetCapture() } != h {
                    point(None);
                }
                return done;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if self.0.shape == Shape::Panel && second_half(ONCE.get(), unsafe { GetMessageTime() } as u32, twice()) => return done,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                point(at(l));
                unsafe { SetCapture(h) };
                self.paint(Input::Down);
                return done;
            }
            WM_LBUTTONUP => {
                point(at(l));
                self.paint(Input::Up);
                unsafe {
                    let _ = ReleaseCapture();
                }
                return done;
            }
            // Somebody else took the mouse away in the middle, for example Alt+Tab or a message box: whatever was held is let go,
            // and it doesn't count as a click.
            WM_CAPTURECHANGED => {
                if let Ok(mut s) = self.0.st.try_borrow_mut() {
                    if s.mem.let_go() {
                        s.mem.pointer = None;
                        s.next = Some(0.0);
                    }
                }
                return done;
            }
            WM_RBUTTONUP => {
                point(at(l));
                self.paint(Input::Menu);
                return done;
            }
            WM_MOUSEWHEEL => {
                self.paint(Input::Wheel((w.0 >> 16) as i16 as f32 / 120.0));
                return done;
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if self.0.st.try_borrow().is_ok_and(|s| s.raw) => {
                // The key that started this may still be held, and it's not the new shortcut.
                if l.0 >> 30 & 1 == 1 {
                    return done;
                }
                let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
                self.paint(Input::Raw { key: w.0 as u16, ctrl: held(VK_CONTROL), alt: held(VK_MENU), shift: held(VK_SHIFT), win: held(VK_LWIN) || held(VK_RWIN) });
                return done;
            }
            WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR if self.0.st.try_borrow().is_ok_and(|s| s.raw) => return done,
            WM_CHAR => {
                thread_local!(static HALF: Cell<u16> = const { Cell::new(0) });
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HALF.set(u);
                    return done;
                }
                let t = if (0xDC00..0xE000).contains(&u) { String::from_utf16_lossy(&[HALF.take(), u]) } else { String::from_utf16_lossy(&[u]) };
                if !t.chars().any(|c| c.is_control()) {
                    self.paint(Input::Text(t));
                }
                return done;
            }
            WM_KEYDOWN => {
                let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
                // AltGr comes as Ctrl and Alt: on a Polish keyboard AltGr+A is the letter "ą" and not "select all".
                if let Some(k) = key(VIRTUAL_KEY(w.0 as u16), held(VK_SHIFT), held(VK_CONTROL) && !held(VK_MENU)) {
                    // Holding the key down is one press.
                    let again = l.0 >> 30 & 1 == 1;
                    if !(again && matches!(k, Key::Space | Key::Enter)) {
                        self.paint(Input::Key(k));
                    }
                    return done;
                }
            }
            WM_SIZE if !float => {
                if w.0 as u32 != SIZE_MINIMIZED {
                    self.fit();
                    self.paint(Input::None);
                }
                return done;
            }
            WM_GETMINMAXINFO => {
                if let Shape::Frame { min, .. } = &self.0.shape {
                    unsafe {
                        let d = GetDpiForWindow(h).max(96);
                        let k = d as f32 / 96.0;
                        let mut r = RECT { left: 0, top: 0, right: (min.0 * k) as i32, bottom: (min.1 * k) as i32 };
                        let _ = AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, false, WINDOW_EX_STYLE(0), d);
                        (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: r.right - r.left, y: r.bottom - r.top };
                    }
                    return done;
                }
            }
            WM_DPICHANGED if !float => {
                unsafe {
                    let r = *(l.0 as *const RECT);
                    let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.fit();
                self.paint(Input::None);
                return done;
            }
            WM_DISPLAYCHANGE if !float => {
                forget_screens();
                self.fit();
                self.paint(Input::None);
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE if self.0.shape == Shape::Free => {
                // Another screen, another scale, or the taskbar has moved.
                forget_screens();
                self.redraw();
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                forget_screens();
                if let (Ok(mut s), Ok(v)) = (self.0.st.try_borrow_mut(), self.0.view.try_borrow()) {
                    s.scale = scale_at(spot_point(&s.spot)) * v.zoom();
                    s.next = Some(0.0);
                }
            }
            WM_ACTIVATE => {
                let on = w.0 as u32 & 0xFFFF != WA_INACTIVE;
                if let Ok(mut s) = self.0.st.try_borrow_mut() {
                    if !on {
                        s.mem.ring = false;
                    }
                    if let Some(e) = s.adapter.as_mut().and_then(|a| a.update_window_focus_state(on)) {
                        defer(move || e.raise());
                    }
                }
                debug(|| format!("{} {h:?}: active {on}, other {:?}, foreground {:?}, age {:.3}", self.0.name, l.0, unsafe { GetForegroundWindow() }, self.0.st.try_borrow().map_or(-1.0, |s| clock() - s.opened)));
                if !on && self.0.shape == Shape::Panel {
                    let me = self.clone();
                    defer(move || me.close());
                }
            }
            WM_MOUSEACTIVATE if matches!(self.0.shape, Shape::Note | Shape::Pet | Shape::Free) => return Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_CLOSE => {
                self.close();
                return done;
            }
            WM_SETCURSOR if l.0 as u32 & 0xFFFF == HTCLIENT => {
                let below = |s: &State| s.mem.pointer.and_then(|(x, y)| s.mem.nodes.iter().rev().find(|n| n.seen.has(x, y)).map(|n| (n.role == Role::Edit, n.pull)));
                let shape = match self.0.st.try_borrow().ok().and_then(|s| below(&s)) {
                    Some((true, _)) => IDC_IBEAM,
                    Some((_, true)) => IDC_SIZENS,
                    _ => IDC_ARROW,
                };
                unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
                return Some(LRESULT(1));
            }
            WM_GETOBJECT => {
                struct Now(Option<accesskit::TreeUpdate>);
                impl accesskit::ActivationHandler for Now {
                    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
                        self.0.take()
                    }
                }
                struct Ask(isize);
                impl accesskit::ActionHandler for Ask {
                    fn do_action(&mut self, r: accesskit::ActionRequest) {
                        let h = self.0;
                        crate::run::post(move || {
                            if let Some(w) = ALL.with_borrow(|a| a.get(&h).cloned()).map(Window) {
                                let i = w.0.st.try_borrow().ok().and_then(|s| access::asked(&r, &s.mem.nodes));
                                if let Some(i) = i {
                                    w.paint(i);
                                }
                            }
                        });
                    }
                }
                let mut s = self.0.st.try_borrow_mut().ok()?;
                let s = &mut *s;
                // Something that has to be said aloud only counts as new when it arrives after the first answer, and when the
                // screen reader listens by then.
                let first = s.adapter.is_none();
                let nodes: Vec<_> = s.mem.nodes.iter().filter(|n| !first || n.role != Role::Alert).cloned().collect();
                let t = access::tree(self.title(), &nodes, s.mem.focus.as_deref(), s.scale, self.edge(s.scale));
                if first {
                    (s.told, s.told_focus) = (nodes, s.mem.focus.clone());
                    s.alerts_from = clock() + 0.25;
                    s.next = Some(s.next.map_or(s.alerts_from, |n| n.min(s.alerts_from)));
                }
                let on = unsafe { GetForegroundWindow() } == h;
                let a = s.adapter.get_or_insert_with(|| accesskit_windows::Adapter::new(h, on, Ask(h.0 as isize)));
                let r = a.handle_wm_getobject(w, l, &mut Now(Some(t)))?;
                // Turning it into a result calls back into Windows, so nothing may be borrowed then.
                return Some(LateResult::from(r).0);
            }
            _ => {}
        }
        None
    }

    // ---- for the test door ----

    pub fn tree(&self) -> String {
        let s = self.0.st.borrow();
        let v: Vec<serde_json::Value> = s
            .mem
            .nodes
            .iter()
            .map(|n| {
                serde_json::json!({
                    "id": n.id, "role": format!("{:?}", n.role), "name": n.name, "value": n.value, "hint": n.hint, "on": n.on,
                    "number": n.number.map(|n| [n.0, n.1, n.2, n.3]), "off": n.off, "focused": s.mem.focus.as_ref() == Some(&n.id),
                    "rect": [n.rect.x, n.rect.y, n.rect.w, n.rect.h], "seen": n.seen.w > 0.0 && n.seen.h > 0.0,
                })
            })
            .collect();
        serde_json::json!({ "window": self.0.name, "size": [s.size.0, s.size.1], "scale": s.scale, "slowest_ms": s.slowest, "opened_ms": s.took, "widgets": v }).to_string()
    }
    /// Clicks a widget as the mouse would: only if it can be seen and nothing lies over it.
    pub fn click(&self, id: &str) -> bool {
        let p = {
            let s = self.0.st.borrow();
            let Some(n) = s.mem.nodes.iter().rev().find(|n| n.id == id && n.focusable && n.seen.w > 0.0 && n.seen.h > 0.0) else { return false };
            let p = n.seen.center();
            if s.mem.nodes.iter().rev().find(|n| n.focusable && n.seen.has(p.0, p.1)).map(|n| n.id.as_str()) != Some(id) {
                return false;
            }
            p
        };
        self.point(Some(p));
        self.paint(Input::Down);
        self.paint(Input::Up);
        self.point(None);
        true
    }
    /// Moves the mouse there, in units.
    pub fn point(&self, p: Option<(f32, f32)>) {
        self.0.st.borrow_mut().mem.pointer = p;
        self.paint(Input::None);
    }
    /// Sends one thing as if the person had done it.
    pub fn input(&self, i: Input) {
        self.paint(i);
    }
    pub fn press(&self, k: &str) -> bool {
        if let Some(t) = k.strip_prefix("text:") {
            t.chars().for_each(|c| self.paint(Input::Text(c.into())));
            return true;
        }
        let k = match k {
            "Tab" => Key::Tab,
            "BackTab" => Key::BackTab,
            "Enter" => Key::Enter,
            "Space" => Key::Space,
            "Esc" => Key::Esc,
            "Up" => Key::Up,
            "Down" => Key::Down,
            "Left" => Key::Left,
            "Right" => Key::Right,
            "PageUp" => Key::PageUp,
            "PageDown" => Key::PageDown,
            "Home" => Key::Home,
            "End" => Key::End,
            "Back" => Key::Back,
            "Delete" => Key::Delete,
            "All" => Key::All,
            _ => return false,
        };
        self.paint(Input::Key(k));
        true
    }
    /// The picture as it is right now, without the shadow.
    pub fn shot(&self) -> Option<Image> {
        let mut s = self.0.st.borrow_mut();
        let m = self.0.shape.margin(((3.0 * s.scale).round() as i32).max(1));
        let solid = matches!(self.0.shape, Shape::Frame { .. });
        let x = s.surface.as_mut()?;
        let (w, h) = (x.w, x.h);
        let px = x.px();
        let mut o = Image { w: w - 2 * m, h: h - 2 * m, px: vec![] };
        for y in m..h - m {
            o.px.extend(px[(y * w + m) as usize..(y * w + w - m) as usize].iter().map(|p| if solid { p | 0xFF00_0000 } else { *p }));
        }
        Some(o)
    }
    pub fn shot_to(&self, p: &Path) -> bool {
        self.shot().is_some_and(|i| image::write_png(p, i.w, i.h, &i.px).is_ok())
    }
}

/// Gives the window the keyboard. Windows can take two seconds for this when another program is stuck, so it happens beside:
/// the window is there and moves meanwhile.
fn to_front(h: HWND) {
    let h = h.0 as isize;
    std::thread::spawn(move || unsafe {
        let t = clock();
        let _ = SetForegroundWindow(HWND(h as *mut _));
        if clock() - t > 0.1 {
            base::say!("window", "Windows took {:.0} ms to bring a window to the front", (clock() - t) * 1000.0);
        }
    });
}

struct LateResult(LRESULT);
impl<T: Into<LRESULT>> From<T> for LateResult {
    fn from(t: T) -> Self {
        LateResult(t.into())
    }
}

/// Soft, but made of dots like everything else.
fn shadow(w: i32, h: i32, m: i32, dot: i32) -> Vec<u32> {
    let mut v = vec![0u32; (w * h) as usize];
    let mut c = Canvas::new(w, h, &mut v);
    let r = Px::new(m, m, w - 2 * m, h - 2 * m);
    for (grow, down, a) in [(3, 1, 14), (2, 1, 18), (1, 1, 26), (0, 1, 60)] {
        let g = grow * dot;
        c.block(Px::new(r.x - g, r.y - g + down * dot, r.w + 2 * g, r.h + 2 * g), LARGE, dot, Rgb(0x1A0A18), a);
    }
    v
}

/// The mouse, wherever it is, seen from the corner of this window, in units.
fn cursor_from(h: HWND, scale: f32) -> Option<(f32, f32)> {
    let (p, mut r) = (mouse()?, RECT::default());
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    Some(((p.0 - r.left) as f32 / scale, (p.1 - r.top) as f32 / scale))
}

fn spot_point(s: &Spot) -> Option<POINT> {
    match s {
        Spot::Tray(Some(r)) => Some(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }),
        Spot::Tray(None) => None,
        Spot::Corner(_, _, p) => *p,
    }
}
fn monitor(p: Option<POINT>) -> (MONITORINFO, HMONITOR) {
    unsafe {
        let m = MonitorFromPoint(p.unwrap_or_default(), if p.is_some() { MONITOR_DEFAULTTONEAREST } else { MONITOR_DEFAULTTOPRIMARY });
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        (i, m)
    }
}
fn work_area(p: Option<POINT>) -> RECT {
    monitor(p).0.rcWork
}
fn scale_at(p: Option<POINT>) -> f32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(monitor(p).1, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x.max(96) as f32 / 96.0
}
/// What is free on that screen: without the taskbar, also when it hides itself.
fn free_area(s: &Spot, scale: f32) -> RECT {
    let i = monitor(spot_point(s)).0;
    let (mut a, all) = (i.rcWork, i.rcMonitor);
    if let (Spot::Tray(Some(r)), true) = (s, a == all) {
        // A taskbar that hides itself leaves the whole screen free. The icon tells on which edge it is, and how thick.
        let far = [r.top - all.top, all.bottom - r.bottom, r.left - all.left, all.right - r.right];
        let (edge, d) = far.iter().enumerate().min_by_key(|f| *f.1).map(|(i, d)| (i, (*d).max(0))).unwrap();
        if d < (60.0 * scale) as i32 {
            match edge {
                0 => a.top = r.bottom + d,
                1 => a.bottom = r.top - d,
                2 => a.left = r.right + d,
                _ => a.right = r.left - d,
            }
        }
    }
    a
}
/// Upper left corner in screen pixels, and the direction it comes from.
fn place(s: &Spot, w: i32, h: i32, margin: i32, scale: f32) -> (POINT, (i32, i32)) {
    let (a, all) = (free_area(s, scale), monitor(spot_point(s)).0.rcMonitor);
    let gap = (12.0 * scale) as i32 - margin;
    let keep = |v: i32, lo: i32, hi: i32| v.max(lo).min(hi.max(lo));
    match s {
        Spot::Tray(r) => {
            // The edge with the taskbar is the one where the free area is smaller than the screen.
            let c = r.map(|r| ((r.left + r.right) / 2, (r.top + r.bottom) / 2)).unwrap_or((a.right, a.bottom));
            let (x, y) = (keep(c.0 - w / 2, a.left + gap, a.right - w - gap), keep(c.1 - h / 2, a.top + gap, a.bottom - h - gap));
            if a.top > all.top {
                (POINT { x, y: a.top + gap }, (0, -1))
            } else if a.left > all.left {
                (POINT { x: a.left + gap, y }, (-1, 0))
            } else if a.right < all.right {
                (POINT { x: a.right - w - gap, y }, (1, 0))
            } else {
                (POINT { x, y: a.bottom - h - gap }, (0, 1))
            }
        }
        Spot::Corner(x, y, _) => {
            let px = match x {
                -1 => a.left + gap,
                0 => a.left + (a.right - a.left - w) / 2,
                _ => a.right - w - gap,
            };
            let py = match y {
                -1 => a.top + gap,
                0 => a.top + (a.bottom - a.top - h) / 2,
                _ => a.bottom - h - gap,
            };
            (POINT { x: px, y: py }, (0, if *y < 0 { -1 } else { 1 }))
        }
    }
}

/// The left edge for a note that would lie on this window of ours: next to it, on its left, or on its right. A window that somebody has
/// moved out of the corner is left alone, and so is one without any room beside it. Both without their shadows.
fn beside(note: RECT, other: RECT, free: RECT, gap: i32) -> i32 {
    let over = note.left < other.right && note.right > other.left && note.top < other.bottom && note.bottom > other.top;
    let corner = (other.right - free.right).abs() <= 3 * gap || (other.left - free.left).abs() <= 3 * gap;
    let w = note.right - note.left;
    match over && corner {
        true if other.left - gap - w >= free.left => other.left - gap - w,
        true if other.right + gap + w <= free.right => other.right + gap,
        _ => note.left,
    }
}

fn key(k: VIRTUAL_KEY, shift: bool, ctrl: bool) -> Option<Key> {
    Some(match k {
        VK_TAB if shift => Key::BackTab,
        VK_TAB => Key::Tab,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_ESCAPE => Key::Esc,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_LEFT if shift => Key::SelLeft,
        VK_LEFT => Key::Left,
        VK_RIGHT if shift => Key::SelRight,
        VK_RIGHT => Key::Right,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_HOME if shift => Key::SelHome,
        VK_HOME => Key::Home,
        VK_END if shift => Key::SelEnd,
        VK_END => Key::End,
        VK_BACK => Key::Back,
        VK_DELETE => Key::Delete,
        VK_INSERT if shift => Key::Paste,
        VK_INSERT if ctrl => Key::Copy,
        VK_A if ctrl => Key::All,
        VK_C if ctrl => Key::Copy,
        VK_X if ctrl => Key::Cut,
        VK_V if ctrl => Key::Paste,
        _ => return None,
    })
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let win = ALL.try_with(|a| a.try_borrow().ok().and_then(|a| a.get(&(h.0 as isize)).cloned())).ok().flatten().map(Window);
    if let Some(win) = win {
        // A crash in a view must not leave a window that can't be closed.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| win.message(m, w, l)));
        match r {
            Ok(Some(r)) => return r,
            Ok(None) => {}
            Err(_) => {
                base::say!("window", "{} crashed and closes", win.name());
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| win.gone()));
            }
        }
    }
    DefWindowProcW(h, m, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_quick_second_click_is_a_second_half() {
        assert!(!second_half(None, 5, 0.5));
        assert!(second_half(Some(1000), 1000, 0.5) && second_half(Some(1000), 1499, 0.5) && !second_half(Some(1000), 1500, 0.5));
        // Windows' clock starts again after 49 days.
        assert!(second_half(Some(u32::MAX - 100), 99, 0.5) && !second_half(Some(u32::MAX - 100), 500, 0.5));
    }
    #[test]
    fn the_panel_goes_to_another_screen_only_once() {
        let r = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        panel_on(&Screen { id: "two".into(), main: false, all: r, free: r, scale: 1.0 });
        assert_eq!(elsewhere().map(|r| (r.left, r.top)), Some((-1, 1079)));
        assert!(elsewhere().is_none());
        ELSEWHERE.set(Some((clock() - 0.1, r)));
        assert!(elsewhere().is_none(), "that was too long ago");
    }
    #[test]
    fn every_screen_has_a_name_of_its_own_that_stays() {
        let (a, b) = (look_at_screens(), look_at_screens());
        assert_eq!(a, b);
        for (i, s) in a.iter().enumerate() {
            assert!(s.id.len() == 16 && s.scale >= 1.0 && s.all.right > s.all.left && s.free.bottom <= s.all.bottom, "{s:?}");
            assert!(!a[..i].iter().any(|o| o.id == s.id), "two with one name");
        }
        assert!(a.is_empty() || a.iter().filter(|s| s.main).count() == 1);
    }
    #[test]
    fn a_note_goes_next_to_a_window_of_ours_in_the_same_corner() {
        let at = |left, top, right, bottom| RECT { left, top, right, bottom };
        let (free, note) = (at(0, 0, 1920, 1032), at(1540, 700, 1856, 1020));
        // The first run by the clock: on its left.
        assert_eq!(beside(note, at(1348, 370, 1908, 1020), free, 12), 1348 - 12 - 316);
        // Moved somewhere else, or not in the way: the note stays by the clock.
        assert_eq!(beside(note, at(900, 300, 1700, 900), free, 12), 1540);
        assert_eq!(beside(note, at(1348, 10, 1908, 660), free, 12), 1540);
        // A taskbar on the left: everything is on that side, and there is room on the right.
        assert_eq!(beside(at(60, 700, 376, 1020), at(60, 370, 620, 1020), at(48, 0, 1920, 1080), 12), 632);
        // As wide as the screen: then it has to.
        assert_eq!(beside(note, at(0, 0, 1920, 1032), free, 12), 1540);
    }
}
