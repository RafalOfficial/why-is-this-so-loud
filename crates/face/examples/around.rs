//! What is around him on the screen, in all the cases that matter, side by side: `around FILE [day|night [SCALE]]`.
use base::{Hub, pods::Battery};
use face::{pets, roam::Roam};
use kit::{
    window::{self, Next, Screen},
    *,
};
use stage::Stage;
use std::rc::Rc;
use windows::Win32::Foundation::RECT;

#[path = "pages/stage.rs"]
mod stage;

/// One case, in units.
const ROOM: (f32, f32) = (200.0, 236.0);
const GAP: i32 = 8;
const NAME: i32 = 34;

struct NoClipboard;
impl kit::ui::Clipboard for NoClipboard {
    fn get(&self) -> Option<String> {
        None
    }
    fn set(&self, _: &str) {}
}

/// One case: what is different, where he is, how long it takes until the mouse comes, and how long after that the picture is taken.
struct Case {
    name: &'static str,
    set: Box<dyn Fn(&Stage)>,
    at: (f32, f32),
    before: f32,
    near: Option<f32>,
}
fn case(name: &'static str, near: Option<f32>, set: impl Fn(&Stage) + 'static) -> Case {
    Case { name, set: Box::new(set), at: (0.5, 0.72), before: 3.0, near }
}
fn charge(h: &Stage, all: [(u8, bool); 3]) {
    *h.pods.borrow_mut() = Some(Box::new(move |v| {
        for p in &mut v.pairs {
            for (b, (percent, charging)) in [&mut p.left, &mut p.right, &mut p.case].into_iter().zip(all) {
                if let Some(b) = b {
                    *b = Battery { percent, charging, ..b.clone() };
                }
            }
        }
    }));
}

fn main() {
    let to = std::env::args().nth(1).expect("which file?");
    let look = if std::env::args().nth(2).is_some_and(|l| l == "night") { &NIGHT } else { &DAY };
    let scale: f32 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(1.5);
    let cell = ((ROOM.0 * scale) as i32, (ROOM.1 * scale) as i32);
    let bar = (48.0 * scale) as i32;
    let quiet = |h: &Stage| *h.loud.borrow_mut() = Some(Box::new(|v| v.programs.iter_mut().for_each(|p| p.playing = false)));
    let all = [
        case("at rest", None, |_| {}),
        case("0.04 s after the mouse", Some(0.24), |_| {}),
        case("0.07 s", Some(0.27), |_| {}),
        case("0.10 s", Some(0.30), |_| {}),
        case("0.13 s", Some(0.33), |_| {}),
        case("near", Some(2.0), |_| {}),
        case("one bud is low", None, |h| charge(h, [(80, false), (10, false), (60, false)])),
        case("one bud is low, near", Some(2.0), |h| charge(h, [(80, false), (10, false), (60, false)])),
        case("both alike, case charges", Some(2.0), |h| charge(h, [(80, false), (80, false), (60, true)])),
        Case { before: 40.0, ..case("asleep", None, quiet) },
        Case { before: 40.0, ..case("asleep, near", Some(2.0), quiet) },
        case("muted", None, |h| *h.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().muted = true))),
        Case { at: (0.5, 0.0), ..case("at the upper edge", None, |_| {}) },
        Case { at: (0.5, 0.0), ..case("at the upper edge, near", Some(2.0), |_| {}) },
        Case { at: (1.0, 0.72), ..case("at the right edge, near", Some(2.0), |_| {}) },
        case("everything, always", None, |h| h.change(&mut |s| s.look.fox_numbers = Some(true))),
        case("only near", None, |h| h.change(&mut |s| s.look.fox_numbers = Some(false))),
        Case { at: (0.5, 1.0), ..case("on the taskbar, near", Some(2.0), |_| {}) },
        Case { at: (0.5, 1.0), ..case("battery on the taskbar", None, |h| h.change(&mut |s| s.look.taskbar_battery = true)) },
        case("just arrived", None, |h| {
            h.made.connected.set(false);
        }),
        case("the pigeon", None, |_| pets::choose(pets::Who::Pigeon, true)),
        case("the pigeon, near", Some(2.0), |_| pets::choose(pets::Who::Pigeon, true)),
        Case { before: 40.0, ..case("the pigeon asleep", None, |h| {
            pets::choose(pets::Who::Pigeon, true);
            *h.loud.borrow_mut() = Some(Box::new(|v| v.programs.iter_mut().for_each(|p| p.playing = false)));
        }) },
        case("no headphones, near", Some(2.0), |h| h.made.connected.set(false)),
    ];
    let columns = 8;
    let rows = all.len().div_ceil(columns) as i32;
    let (w, h) = (GAP + columns as i32 * (cell.0 + GAP), rows * (cell.1 + NAME + GAP));
    let mut px = vec![0xFF6E_6678u32; (w * h) as usize];
    for (n, c) in all.iter().enumerate() {
        pets::choose(pets::Who::Fox, false);
        window::style(look, false);
        let screen = RECT { left: 0, top: 0, right: cell.0, bottom: cell.1 };
        window::pretend_screens(Some(vec![Screen { id: "one".into(), main: true, all: screen, free: RECT { bottom: cell.1 - if c.at.1 >= 1.0 { bar } else { 0 }, ..screen }, scale }]));
        let hub: Rc<Stage> = Stage::new();
        hub.change(&mut |s| (s.look.floating_fox, s.look.fox_at) = (true, Some(base::settings::Perch { screen: "one".into(), x: c.at.0, y: c.at.1 })));
        (c.set)(&hub);
        let (mut it, mut last) = (Roam::new(hub.clone()), ((0, 0), (0.0, 0.0)));
        let count = ((c.before + c.near.unwrap_or(0.0)) * 60.0) as i32;
        for i in 0..=count {
            let now = i as f64 / 60.0;
            if c.name == "just arrived" && i == 60 {
                hub.made.connected.set(true);
            }
            let mouse = if c.near.is_some() && now >= c.before as f64 { ((last.0.0 + (last.1.0 * scale) as i32 / 2), last.0.1 + (last.1.1 * scale) as i32 / 2) } else { (-900, -900) };
            if let Next::Draw { at, size, .. } = it.next(now, mouse, i == count) {
                last = (at, size);
            }
        }
        let i = window::picture(&mut it, last.1.0, last.1.1, scale, look, false);
        let (x0, y0) = (GAP + (n % columns) as i32 * (cell.0 + GAP), NAME + (n / columns) as i32 * (cell.1 + NAME + GAP));
        for y in 0..cell.1 {
            for x in 0..cell.0 {
                let long = [230, 180, 250, 205, 150, 240, 190, 225, 170, 245, 200][(y / 27 % 11) as usize];
                let on = y % 27 >= 9 && y % 27 < 17 && x >= 16 && x < 16 + long;
                let low = c.at.1 >= 1.0 && y >= cell.1 - bar;
                let mut q = if low { 0xFF24212Cu32 } else if on { 0xFFD5D8DE } else { 0xFFFAFAFC };
                let (ix, iy) = (x - last.0.0, y - last.0.1);
                if ix >= 0 && iy >= 0 && ix < i.w && iy < i.h {
                    let p = i.px[(iy * i.w + ix) as usize];
                    let rest = 255 - (p >> 24);
                    let one = |s: u32| ((p >> s & 255) + (q >> s & 255) * rest / 255).min(255) << s;
                    q = 0xFF00_0000 | one(0) | one(8) | one(16);
                }
                px[((y0 + y) * w + x0 + x) as usize] = q;
            }
        }
    }
    let mut mem = kit::ui::Memory::default();
    let mut ui = Ui::new(Canvas::new(w, h, &mut px), &NIGHT, 1.5, 0.0, 0.0, true, &mut mem, Input::None, &NoClipboard);
    for (n, c) in all.iter().enumerate() {
        let (x, y) = (GAP + (n % columns) as i32 * (cell.0 + GAP), (n / columns) as i32 * (cell.1 + NAME + GAP));
        ui.write(c.name, Style::new(14.0).medium().one_line(), Rgb(0xFFFFFF), x as f32 / 1.5, y as f32 / 1.5 + 3.0, 200.0);
    }
    ui.end();
    image::write_png(std::path::Path::new(&to), w, h, &px).unwrap();
}
