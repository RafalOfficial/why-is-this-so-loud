//! The still pictures of the README and the one that is shown for a link. All windows in them are the real ones.
use crate::{Stage, acts::Acts, camera::*, framed, landscape, stage::Film, stage::World, theatre::*};
use base::{Hub, demo::PAIR, hub::*, loud::*, pods::*, settings::Perch, sound::*};
use face::{
    cards::{
        big::{About, Big},
        note::Note,
        queue::Queue,
    },
    land::Piece,
    panel::Panel,
    roam::Roam,
    settings::Book,
};
use kit::{
    image::Image,
    window::{Next, Screen},
    *,
};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    time::Instant,
};
use windows::Win32::Foundation::RECT;

/// A sheet with a landscape on it and stepped corners, so that it looks right on a white page and on a black one.
struct Sheet {
    w: i32,
    h: i32,
    px: Vec<u32>,
}
impl Sheet {
    fn new(w: i32, h: i32) -> Sheet {
        Sheet { w, h, px: vec![0xFF00_0000; (w * h) as usize] }
    }
    fn canvas(&mut self) -> Canvas<'_> {
        Canvas::new(self.w, self.h, &mut self.px)
    }
    /// Lays a picture with its upper left corner here, 1:1.
    fn put(&mut self, i: &Image, x: i32, y: i32) {
        let (w, h) = (self.w, self.h);
        Canvas::new(w, h, &mut self.px).picture(i.w, i.h, &i.px, Px::new(x, y, i.w, i.h));
    }
    /// A window with frame and shadow. `x`, `y` = the corner of the window itself.
    fn window(&mut self, i: &Image, dot: i32, x: i32, y: i32) {
        let m = crate::MARGIN * dot;
        self.put(&framed(i, dot, 1.0), x - m, y - m);
    }
    fn land(&mut self, i: &Image, dot: i32) {
        for y in 0..self.h {
            for x in 0..self.w {
                let (a, b) = ((x / dot).min(i.w - 1), (i.h - self.h / dot + y / dot).clamp(0, i.h - 1));
                self.px[(y * self.w + x) as usize] = i.px[(b * i.w + a) as usize];
            }
        }
    }
    fn save(mut self, to: &str, dot: i32) {
        for (row, cut) in LARGE.iter().enumerate() {
            for j in 0..dot {
                let k = row as i32 * dot + j;
                for y in [k, self.h - 1 - k] {
                    for x in 0..cut * dot {
                        self.px[(y * self.w + x) as usize] = 0;
                        self.px[(y * self.w + self.w - 1 - x) as usize] = 0;
                    }
                }
            }
        }
        image::write_png(Path::new(to), self.w, self.h, &self.px).unwrap();
    }
}

/// The same desert: evening on the left, and night on the right, behind the window that is dark. Even there it's lighter than the window.
fn evening_and_night() -> Image {
    let mut i = landscape();
    let night = Piece { ground: 119, dunes: 46, ..Piece::new(i.w, i.h) }.draw(true);
    let w = i.w as usize;
    for (n, (p, q)) in i.px.iter_mut().zip(&night.px).enumerate() {
        let k = smooth(part((n % w) as f32, 58.0, 106.0));
        *p = 0xFF00_0000 | Rgb(*p & 0xFF_FFFF).mix(Rgb(q & 0xFF_FFFF).mix(Rgb(0x8474B4), 0.30), k).0;
    }
    i
}

fn world(connected: bool) -> Rc<World> {
    let w = World::new(connected);
    w.heard(|s| {
        s.outputs[1].device = "Speakers".into();
        s.mics[0].device = "Desk Mic".into();
    });
    w
}
fn hub(w: Rc<World>) -> Rc<Stage> {
    Rc::new(Stage { world: w, t: Cell::new(1.3) })
}

/// A hub whose loudness can be bent for one picture.
struct Bent(Rc<Stage>, Box<dyn Fn(&mut LoudView)>);
impl Hub for Bent {
    fn loud(&self) -> std::sync::Arc<LoudView> {
        let mut v = (*self.0.loud()).clone();
        (self.1)(&mut v);
        std::sync::Arc::new(v)
    }
    fn pods(&self) -> std::sync::Arc<PodsView> {
        self.0.pods()
    }
    fn sound(&self) -> std::sync::Arc<SoundView> {
        self.0.sound()
    }
    fn media(&self) -> std::sync::Arc<base::media::MediaView> {
        self.0.media()
    }
    fn app(&self) -> std::sync::Arc<AppView> {
        self.0.app()
    }
    fn settings(&self) -> std::sync::Arc<base::Settings> {
        self.0.settings()
    }
    fn change(&self, f: &mut dyn FnMut(&mut base::Settings)) {
        self.0.change(f)
    }
    fn send(&self, c: base::Cmd) {
        self.0.send(c)
    }
}

/// The panel twice: by day in the moment after a stomp, and at night with AirPods.
pub fn panel(to: &str) {
    const DOT: i32 = 5;
    let mut s = Sheet::new(1640, 1100);
    s.land(&evening_and_night(), 10);
    // By day an ad was just stomped down.
    let when: Rc<Cell<Option<Instant>>> = Rc::default();
    let w2 = when.clone();
    let day = Rc::new(Bent(
        hub(world(false)),
        Box::new(move |v| {
            if let Some(t) = w2.get() {
                v.programs[2].caught = Some(t);
                v.programs[2].live_raw = 97.0;
            }
        }),
    ));
    day.0.world.made.loudness.set(72.0);
    let mut p = Panel::new(day.clone());
    let mut f = Film::new(&mut p, &DAY, DOT as f32 / 3.0);
    f.size = (372.0, 560.0);
    f.run(70, 70);
    when.set(Some(Instant::now()));
    f.run(52, 52);
    let i = f.next(1.0 / 60.0, Input::None);
    s.window(&i, DOT, (820 - i.w) / 2 + 10, (1100 - i.h) / 2);
    // At night everything is quieter, and he wears the buds.
    let calm = Rc::new(Bent(hub(world(true)), Box::new(|_| {})));
    calm.0.world.heard(|s| s.mics.clear());
    calm.0.world.made.loudness.set(58.0);
    let mut p = Panel::new(calm);
    let mut f = Film::new(&mut p, &NIGHT, DOT as f32 / 3.0);
    f.size = (372.0, 560.0);
    f.run(100, 100);
    let i = f.next(1.0 / 60.0, Input::None);
    s.window(&i, DOT, 820 + (820 - i.w) / 2 - 10, (1100 - i.h) / 2);
    s.save(to, 10);
}

/// The settings, the card for the case, and three notes.
pub fn cards(to: &str) {
    let mut s = Sheet::new(1840, 1120);
    s.land(&landscape(), 10);
    // Files of the app are never read from the real folder for a picture.
    base::lab::set(base::lab::Lab { dir: Some(std::env::temp_dir().join("wl-pictures")), ..Default::default() });
    let h = hub(world(true));
    let mut b = Book::new(h.clone(), Page::Headphones);
    let i = window::picture(&mut b, 868.0, 690.0, 4.0 / 3.0, &DAY, false);
    s.window(&i, 4, 60, (1120 - i.h) / 2);
    let right = 1840 - 60;
    let mut big = Big::new(hub(world(false)), About::Case(PAIR), Default::default());
    let i = window::picture(&mut big, 316.0, 300.0, 5.0 / 3.0, &DAY, true);
    let (x, y) = (right - i.w, 1120 - 60 - i.h);
    s.window(&i, 5, x, y);
    let mut y = 60;
    for what in [Show::Moved(PAIR), Show::CallQuality { program: "Discord".into(), offer_mic: Some("demo-mic".into()) }, Show::BatteryLow { address: PAIR, parts: vec![(Part::Left, 10)] }] {
        let q = Rc::new(RefCell::new(Queue::default()));
        q.borrow_mut().offer(what, 20, clock());
        let i = window::picture(&mut Note::new(h.clone(), q), 360.0, 90.0, 4.0 / 3.0, &NIGHT, true);
        if y + i.h > 1120 - 60 - 545 - 20 {
            break;
        }
        s.window(&i, 4, right - i.w, y);
        y += i.h + 24;
    }
    s.save(to, 10);
}

/// For links on GitHub, X and everywhere else: 1280 x 640, and it has to work when it's as small as a stamp.
pub fn social(to: &str) {
    const D: i32 = 5;
    const LOW: i32 = 24;
    // The first picture of the clip, with room for two lines below it.
    let i = image(Theatre::default().draw(&Acts::poster([0.98, 1.30, 0.66, 1.52], 28)));
    let mut s = Sheet::new(1280, 640);
    let (left, top) = (EDGE + face::scene::WIDE / 2 - 1280 / D / 2, EDGE + face::scene::HIGH + LOW - 640 / D);
    for y in 0..640 {
        for x in 0..1280 {
            let (a, b) = ((left + x / D).clamp(0, i.w - 1), (top + y / D).clamp(0, i.h - 1));
            s.px[(y * 1280 + x) as usize] = i.px[(b * i.w + a) as usize];
        }
    }
    let c = &mut s.canvas();
    for (n, (line, ink)) in [("One limit for everything on Windows.", CREAM), ("And AirPods that finally behave.", crate::ORANGE)].iter().enumerate() {
        dots::draw(c, line, (1280 - dots::width(line) * 5) / 2, 640 - LOW * D + 16 + n as i32 * 50, 5, *ink, 255);
    }
    image::write_png(Path::new(to), 1280, 640, &s.px).unwrap();
}

/// A screen in a thin frame, on its stand: the light and the dark one. No real programs, only a hint of windows.
struct Monitor {
    x: i32,
    night: bool,
}
impl Monitor {
    const TOP: i32 = 40;
    const W: i32 = 740;
    const H: i32 = 560;
    const FRAME: i32 = 10;
    /// The taskbar, in pixels: 40 units of a screen at 200 %.
    const BAR: i32 = 80;
    const DOT: i32 = 5;

    /// The part that shines, as a screen of its own.
    fn screen(&self) -> Screen {
        let (w, h) = (Self::W - 2 * Self::FRAME, Self::H - 2 * Self::FRAME);
        let all = RECT { left: 0, top: 0, right: w, bottom: h };
        Screen { id: "one".into(), main: true, all, free: RECT { bottom: h - Self::BAR, ..all }, scale: 2.0 }
    }
    fn draw(&self, c: &mut Canvas) {
        const D: i32 = Monitor::DOT;
        let day_or_night = |a: u32, b: u32| Rgb(if self.night { b } else { a });
        let (x, y, w, h) = (self.x, Self::TOP, Self::W, Self::H);
        // Stand and frame.
        let (dark, edge) = (Rgb(0x2B1D33), Rgb(0x5C4767));
        c.block(Px::new(x + w / 2 - 55, y + h, 110, 35), &[], D, Rgb(0x231729), 255);
        c.block(Px::new(x + w / 2 - 130, y + h + 30, 260, 15), SMALL, D, dark, 255);
        c.block(Px::new(x + w / 2 - 125, y + h + 30, 250, 5), &[], D, edge, 255);
        for (g, a) in [(3, 16u32), (2, 20), (1, 30)] {
            c.block(Px::new(x - g * D, y - g * D + D, w + 2 * g * D, h + 2 * g * D), LARGE, D, Rgb(0x1A0A18), a);
        }
        c.block(Px::new(x, y, w, h), LARGE, D, dark, 255);
        c.block(Px::new(x + 3 * D, y, w - 6 * D, D), &[], D, edge, 255);
        // What shines: a plain sky, two windows and a taskbar.
        let (x, y, w, h) = (x + Self::FRAME, y + Self::FRAME, w - 2 * Self::FRAME, h - 2 * Self::FRAME);
        let (above, below) = (day_or_night(0xBBD3E8, 0x20233C), day_or_night(0xE3DDEE, 0x3A3459));
        for j in 0..h / D {
            c.block(Px::new(x, y + j * D, w, D), &[], D, above.mix(below, j as f32 / (h / D) as f32), 255);
        }
        let (sheet, title, line) = (day_or_night(0xFBF7FB, 0x2A2941), day_or_night(0xECE4EF, 0x36334F), day_or_night(0xDDD3E2, 0x47435F));
        let windows: [(i32, i32, i32, i32, &[i32]); 2] = [(395, 45, 285, 300, &[150, 200, 110, 185, 160]), (40, 80, 430, 320, &[260, 330, 300, 180, 345, 290, 230])];
        for (wx, wy, ww, wh, lines) in windows {
            let r = Px::new(x + wx, y + wy, ww, wh);
            c.block(Px::new(r.x - D, r.y, r.w + 2 * D, r.h + D), SMALL, D, Rgb(0x2B1D33), 26);
            c.block(r, SMALL, D, sheet, 255);
            c.block(Px::new(r.x, r.y + D, r.w, 30), &[], D, title, 255);
            for (i, long) in lines.iter().enumerate() {
                c.block(Px::new(r.x + 35, r.y + 70 + i as i32 * 35, *long, 10), &[], D, line, 255);
            }
        }
        let bar = Px::new(x, y + h - Self::BAR, w, Self::BAR);
        c.block(bar, &[], D, day_or_night(0xF2ECF4, 0x191827), 255);
        c.block(Px::new(bar.x, bar.y, bar.w, D), &[], D, day_or_night(0xDCD2E3, 0x2D2B42), 255);
        let pale = day_or_night(0xD8CEDF, 0x35334B);
        for i in 0..5 {
            c.block(Px::new(bar.x + bar.w / 2 - 170 + i * 70, bar.y + 25, 40, 40), SMALL, D, pale, 255);
        }
        for (i, long) in [60, 45].iter().enumerate() {
            c.block(Px::new(bar.x + bar.w - 25 - long, bar.y + 30 + i as i32 * 20, *long, 10), &[], D, pale, 255);
        }
    }
    /// Him out there: his own window as the app draws it, after so many seconds with the mouse here.
    fn him(&self, on: &mut Sheet, hub: Rc<dyn Hub>, mouse: (i32, i32), secs: i32) {
        let (look, screen) = (if self.night { &NIGHT } else { &DAY }, self.screen());
        window::style(look, false);
        let k = screen.scale;
        window::pretend_screens(Some(vec![screen]));
        let (mut him, mut last) = (Roam::new(hub), ((0, 0), (0.0, 0.0)));
        for n in 0..=secs * 60 {
            if let Next::Draw { at, size, .. } = him.next(n as f64 / 60.0, mouse, n == secs * 60) {
                last = (at, size);
            }
        }
        let i = window::picture(&mut him, last.1.0, last.1.1, k, look, false);
        on.put(&i, self.x + Self::FRAME + last.0.0, Self::TOP + Self::FRAME + last.0.1);
    }
}

/// He is out of the panel: asleep on the taskbar of one screen while nothing plays, and over another one on his carpet, with everything
/// that he shows when the mouse comes near.
pub fn pet(to: &str) {
    let mut s = Sheet::new(1640, 700);
    s.land(&evening_and_night(), 10);
    let (left, right) = (Monitor { x: 50, night: false }, Monitor { x: 850, night: true });
    left.draw(&mut s.canvas());
    right.draw(&mut s.canvas());
    let quiet = Rc::new(Bent(hub(world(false)), Box::new(|v| v.programs.clear())));
    quiet.change(&mut |s| s.look.fox_stands = 0.78);
    left.him(&mut s, quiet, (0, 0), 35);
    let loud = hub(world(true));
    loud.world.made.loudness.set(72.0);
    loud.change(&mut |s| s.look.fox_at = Some(Perch { screen: "one".into(), x: 0.5, y: 0.57 }));
    right.him(&mut s, loud, (250, 260), 4);
    s.save(to, 10);
}
