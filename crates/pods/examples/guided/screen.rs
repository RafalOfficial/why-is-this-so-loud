//! The screen: letters as big as a hand, one colour for "out" and one for "in". Drawn on a thread of its own, so that a window that somebody
//! holds with the mouse never holds up the test.
use crate::Side;
use std::{
    fmt::Write as _,
    io::Write as _,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Console::*,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const W: usize = 100;
const H: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Back {
    #[default]
    Calm,
    Out,
    In,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub back: Back,
    /// Its word stands on its side of the screen, in its colour.
    pub side: Option<Side>,
    pub top: String,
    pub under: String,
    pub list: Vec<(bool, String)>,
    pub say: Vec<String>,
    pub bar: Option<f32>,
    pub head: String,
    pub foot: String,
}

static NEW: Mutex<Option<Scene>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
static SPACE: AtomicBool = AtomicBool::new(false);
static ESC: AtomicBool = AtomicBool::new(false);

pub fn show(s: Scene) {
    *NEW.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
}
/// The person pressed the space bar since the last look.
pub fn space() -> bool {
    SPACE.swap(false, Relaxed)
}
/// The person pressed Esc since the last look.
pub fn ended() -> bool {
    ESC.swap(false, Relaxed)
}
pub fn stop() {
    STOP.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(150));
    print!("\x1b[0m\x1b[2J\x1b[H\x1b[?25h\x1b[?7h");
    let _ = std::io::stdout().flush();
}

/// Five by seven dots. The highest of the five bits is on the left.
fn dots(c: char) -> [u8; 7] {
    match c {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        _ => [0; 7],
    }
}

/// A sign and its colour for every place.
struct Page(Vec<(char, u8)>);
impl Page {
    fn text(&mut self, x: usize, y: usize, s: &str, ink: u8) {
        for (i, c) in s.chars().enumerate().filter(|(i, _)| x + i < W && y < H) {
            self.0[y * W + x + i] = (c, ink);
        }
    }
    fn middle(&mut self, y: usize, s: &str, ink: u8) {
        self.text(W.saturating_sub(s.chars().count()) / 2, y, s, ink);
    }
    /// Every dot is two places wide, so that it's square.
    fn big(&mut self, y: usize, s: &str, ink: u8, side: Option<Side>) {
        let wide = (s.chars().count() * 12).saturating_sub(2);
        let x = match side {
            Some(Side::Left) => 4,
            Some(Side::Right) => W.saturating_sub(wide + 4),
            None => W.saturating_sub(wide) / 2,
        };
        for (n, c) in s.chars().enumerate() {
            for (row, bits) in dots(c).into_iter().enumerate() {
                for dot in (0..5).filter(|d| bits >> (4 - d) & 1 == 1) {
                    self.text(x + n * 12 + dot * 2, y + row, "██", ink);
                }
            }
        }
    }
}

/// The colour of the paper, and the page.
fn draw(s: &Scene) -> (u8, Page) {
    // Of the 256 colours of a console: nearly black, orange, green.
    let (paper, ink, soft) = match s.back {
        Back::Calm => (233, 231, 250),
        Back::Out => (208, 16, 16),
        Back::In => (40, 16, 16),
    };
    let word = match (s.back, s.side) {
        (Back::Calm, Some(Side::Left)) => 51,
        (Back::Calm, Some(Side::Right)) => 226,
        _ => ink,
    };
    let mut p = Page(vec![(' ', ink); W * H]);
    p.text(2, 0, &s.head, soft);
    p.big(3, &s.top, word, s.side);
    p.big(12, &s.under, ink, None);
    for (i, (done, t)) in s.list.iter().enumerate() {
        p.text(24, 13 + 2 * i, if *done { "[X]" } else { "[ ]" }, if *done { 40 } else { 208 });
        p.text(29, 13 + 2 * i, t, ink);
    }
    for (i, t) in s.say.iter().enumerate() {
        p.middle(21 + 2 * i, t, ink);
    }
    if let Some(b) = s.bar {
        let n = (b.clamp(0.0, 1.0) * 80.0) as usize;
        p.text(10, 26, &"█".repeat(n), word);
        p.text(10 + n, 26, &"░".repeat(80 - n), soft);
    }
    p.middle(28, &s.foot, soft);
    (paper, p)
}

fn paint(s: &Scene, last_paper: &mut u8) -> String {
    let (paper, p) = draw(s);
    let mut o = String::with_capacity(8192);
    let _ = write!(o, "\x1b[48;5;{paper}m");
    if *last_paper != paper {
        // Also what is outside of our hundred by thirty.
        o.push_str("\x1b[2J");
        *last_paper = paper;
    }
    for (y, row) in p.0.chunks(W).enumerate() {
        let _ = write!(o, "\x1b[{};1H", y + 1);
        let mut ink = 0;
        for (c, i) in row {
            if *i != ink {
                ink = *i;
                let _ = write!(o, "\x1b[38;5;{ink}m");
            }
            o.push(*c);
        }
    }
    o
}
fn plain(s: &Scene) -> String {
    let rows: Vec<String> = draw(s).1.0.chunks(W).map(|r| r.iter().map(|c| c.0).collect::<String>().trim_end().to_string()).collect();
    format!("===== {:?}\n{}\n", s.back, rows.join("\n"))
}

/// Big letters, in front of everything, and a click into the window doesn't stop it.
fn window() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (Ok(out), Ok(keys)) = (GetStdHandle(STD_OUTPUT_HANDLE), GetStdHandle(STD_INPUT_HANDLE)) else { return };
        let mut m = CONSOLE_MODE::default();
        let _ = GetConsoleMode(out, &mut m);
        let _ = SetConsoleMode(out, m | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        let _ = SetConsoleMode(keys, ENABLE_EXTENDED_FLAGS);
        let _ = SetConsoleTitleW(w!("AirPods test"));
        let (wide, high) = (GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32);
        // The letters of this font are a bit more than half as wide as they are high.
        let size = (high * 0.78 / H as f32).min(wide * 0.86 / W as f32 / 0.55).max(12.0);
        let mut f = CONSOLE_FONT_INFOEX { cbSize: size_of::<CONSOLE_FONT_INFOEX>() as u32, dwFontSize: COORD { X: 0, Y: size as i16 }, FontFamily: 54, FontWeight: 400, ..Default::default() };
        for (to, c) in f.FaceName.iter_mut().zip("Consolas".encode_utf16()) {
            *to = c;
        }
        // Small first, because the window must never be larger than what is behind it.
        let _ = SetConsoleWindowInfo(out, true, &SMALL_RECT { Left: 0, Top: 0, Right: 0, Bottom: 0 });
        let _ = SetCurrentConsoleFontEx(out, false, &f);
        let _ = SetConsoleScreenBufferSize(out, COORD { X: W as i16, Y: H as i16 });
        let _ = SetConsoleWindowInfo(out, true, &SMALL_RECT { Left: 0, Top: 0, Right: W as i16 - 1, Bottom: H as i16 - 1 });
        let h = GetConsoleWindow().0 as isize;
        // Windows takes its time to make it as large as it should be, and coming to the front can hang for two seconds.
        std::thread::spawn(move || {
            let h = HWND(h as *mut _);
            for i in 0..15 {
                let mut r = RECT::default();
                if IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() {
                    let (x, y) = ((wide as i32 - (r.right - r.left)) / 2, (high as i32 - (r.bottom - r.top)) / 3);
                    if (r.left, r.top) != (x.max(0), y.max(0)) || i == 0 {
                        let _ = SetWindowPos(h, Some(HWND_TOPMOST), x.max(0), y.max(0), 0, 0, SWP_NOSIZE | SWP_SHOWWINDOW);
                    }
                }
                if i == 3 {
                    let _ = SetForegroundWindow(h);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }
}

fn keys() {
    unsafe {
        let Ok(h) = GetStdHandle(STD_INPUT_HANDLE) else { return };
        let (mut r, mut n) = ([INPUT_RECORD::default(); 8], 0);
        while ReadConsoleInputW(h, &mut r, &mut n).is_ok() {
            for e in r[..n as usize].iter().filter(|e| e.EventType as u32 == KEY_EVENT) {
                let k = e.Event.KeyEvent;
                match k.wVirtualKeyCode {
                    0x20 if k.bKeyDown.as_bool() => SPACE.store(true, Relaxed),
                    0x1B if k.bKeyDown.as_bool() => ESC.store(true, Relaxed),
                    _ => {}
                }
            }
        }
    }
}

/// With a file, every new picture goes there as text and no window is touched.
pub fn start(pictures: Option<PathBuf>) {
    if pictures.is_none() {
        window();
        std::thread::spawn(keys);
        print!("\x1b[?25l\x1b[?7l");
    }
    std::thread::spawn(move || {
        let (mut last, mut paper, mut kept) = (Scene::default(), 0, String::new());
        while !STOP.load(Relaxed) {
            let new = NEW.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|s| *s != last);
            if let Some(s) = new {
                match &pictures {
                    None => {
                        let mut o = std::io::stdout().lock();
                        let _ = o.write_all(paint(&s, &mut paper).as_bytes());
                        let _ = o.flush();
                    }
                    // The bar and the foot change all the time.
                    Some(f) if (&s.top, &s.under, &s.say, &s.list) != (&last.top, &last.under, &last.say, &last.list) => {
                        kept.push_str(&plain(&s));
                        let _ = std::fs::write(f, &kept);
                    }
                    Some(_) => {}
                }
                last = s;
            }
            std::thread::sleep(Duration::from_millis(if pictures.is_some() { 5 } else { 40 }));
        }
    });
}
