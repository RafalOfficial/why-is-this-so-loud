//! The big card: the case opens, the buds come up, and there is one button.
use super::{
    Even,
    scene::{Cast, FLOAT, HIGH, SAND, Thing, places, play, scene, spring},
    words,
};
use crate::{
    art::{self, Light},
    panel::percent,
};
use base::{
    Cmd, Hub,
    hub::AppCmd,
    pods::{Battery, PairView, Shape as Form},
    sound::{Busy, SoundCmd},
    t,
};
use kit::{image::Image, ui::At, *};
use std::{
    cell::RefCell,
    f32::consts::PI,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::SystemTime,
};

/// Width in units; it's rounded to whole dots.
const WIDE: f32 = 316.0;
/// The words above the picture have this much room, in units. More of them push it down.
const WORDS: f32 = 72.0;
/// Free space left and right.
const SIDE: f32 = 14.0;
/// How long the bar below a number is.
const GAUGE: f32 = 68.0;

/// What the card is about.
#[derive(Clone, Debug, PartialEq)]
pub enum About {
    /// The case was opened.
    Case(u64),
    /// They came out of the case, or were switched on.
    Out(u64),
    /// Not set up on this PC yet: the model.
    New(String),
}
impl About {
    pub fn address(&self) -> Option<u64> {
        match self {
            About::Case(a) | About::Out(a) => Some(*a),
            About::New(_) => None,
        }
    }
}

/// How far the connection is. Times are seconds since the window was opened.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Off,
    /// Somebody asked for it, here or somewhere else. `seen`: when the sound part last said it's at it.
    Going { since: f64, seen: Option<f64> },
    /// `fresh`: it happened while the card was open.
    On { since: f64, fresh: bool },
    /// With the reason, if there is one.
    Failed(String),
}

/// What others tell an open card.
#[derive(Default)]
pub struct Mail {
    /// Why it didn't connect.
    pub failed: Option<String>,
    /// They were taken out of the open case.
    pub about: Option<About>,
}

/// The rules without any drawing: how the connection goes, and when the card leaves.
#[derive(Debug)]
pub struct Course {
    pub link: Link,
    /// Seconds left until it leaves by itself.
    pub left: f64,
    last: Option<f64>,
    /// The lid was seen open since the card came. Before that "shut" is only an old view: the news that it was opened can be
    /// quicker.
    open: bool,
    /// The person closed the case at this moment.
    pub shut: Option<f64>,
}
/// Longest time without any answer from the sound part.
const PATIENCE: f64 = 25.0;
/// How long the shutting lid is to be seen.
const SHUT: f64 = 0.24;

impl Course {
    pub fn new(secs: f64) -> Course {
        Course { link: Link::Off, left: secs, last: None, open: false, shut: None }
    }
    /// One look at the world. `on`: connected and ready. `busy`: it's being connected. Returns whether the card should go now.
    pub fn step(&mut self, now: f64, on: bool, busy: bool, lid_shut: bool, mouse: bool, secs: f64) -> bool {
        let first = self.last.is_none();
        let dt = self.last.map_or(0.0, |l| (now - l).max(0.0));
        self.last = Some(now);
        self.link = match std::mem::replace(&mut self.link, Link::Off) {
            Link::On { since, fresh } if on => Link::On { since, fresh },
            _ if on => {
                self.left = if first { secs } else { 2.8 };
                Link::On { since: now, fresh: !first }
            }
            Link::Going { since, .. } if busy => Link::Going { since, seen: Some(now) },
            _ if busy => Link::Going { since: now, seen: Some(now) },
            // It ended without a word: give the reason a moment to arrive.
            Link::Going { since, seen } if seen.map_or(now - since > PATIENCE, |s| now - s > 2.0) => {
                self.left = self.left.max(6.0);
                Link::Failed(String::new())
            }
            Link::On { .. } => Link::Off,
            l => l,
        };
        let going = matches!(self.link, Link::Going { .. });
        self.open |= !lid_shut || now > 2.0;
        if !lid_shut {
            self.shut = None;
        } else if self.open && self.shut.is_none() {
            self.shut = Some(now);
        }
        // Taking them out, pressing the button and closing the empty case is not "go away".
        let result = going || matches!(self.link, Link::On { fresh: true, .. } | Link::Failed(_));
        if self.shut.is_some_and(|s| now - s >= SHUT) && !result {
            return true;
        }
        if mouse || going {
            self.left = self.left.max(1.8);
        } else {
            self.left -= dt;
        }
        self.left <= 0.0
    }
    pub fn asked(&mut self, now: f64) {
        self.link = Link::Going { since: now, seen: None };
    }
    pub fn failed(&mut self, why: String) {
        self.link = Link::Failed(why);
        self.left = self.left.max(10.0);
    }
}

/// The person's own picture for this pair, read on a thread of its own: a slow disk must not hold up the card.
struct Photo {
    from: Arc<Mutex<Option<Option<Image>>>>,
    /// Ready in the size it's shown in.
    ready: Option<Image>,
    broken: bool,
}
impl Photo {
    fn load(p: PathBuf) -> Photo {
        let from = Arc::new(Mutex::new(None));
        let to = from.clone();
        std::thread::spawn(move || {
            let i = image::read(&p, 640).ok().and_then(trimmed);
            *to.lock().unwrap_or_else(|e| e.into_inner()) = Some(i);
            kit::post(window::redraw_all);
        });
        Photo { from, ready: None, broken: false }
    }
    /// The picture, at most `w` x `h` pixels. A photo without see-through parts gets stepped corners in dots.
    fn get(&mut self, w: i32, h: i32, dot: i32) -> Option<&Image> {
        if let Some(i) = self.from.lock().unwrap_or_else(|e| e.into_inner()).take() {
            match i {
                Some(i) => {
                    let k = (w as f32 / i.w as f32).min(h as f32 / i.h as f32);
                    let (nw, nh) = (((i.w as f32 * k) as i32).max(1), ((i.h as f32 * k) as i32).max(1));
                    let mut o = Image { w: nw, h: nh, px: vec![0; (nw * nh) as usize] };
                    Canvas::new(nw, nh, &mut o.px).picture(i.w, i.h, &i.px, Px::new(0, 0, nw, nh));
                    if o.px.iter().all(|p| p >> 24 > 250) {
                        for y in 0..nh {
                            let row = (y.min(nh - 1 - y) / dot) as usize;
                            let gone = ROUND.get(row).map_or(0, |s| s * dot).min(nw / 2);
                            for x in 0..gone {
                                o.px[(y * nw + x) as usize] = 0;
                                o.px[(y * nw + nw - 1 - x) as usize] = 0;
                            }
                        }
                    }
                    self.ready = Some(o);
                }
                None => self.broken = true,
            }
        }
        self.ready.as_ref()
    }
}
/// Without the empty margins, so that it stands on the sand. `None` = there is nothing to be seen on it.
fn trimmed(i: Image) -> Option<Image> {
    let there = |x: i32, y: i32| i.px[(y * i.w + x) as usize] >> 24 > 12;
    let rows: Vec<i32> = (0..i.h).filter(|y| (0..i.w).any(|x| there(x, *y))).collect();
    let cols: Vec<i32> = (0..i.w).filter(|x| (0..i.h).any(|y| there(*x, y))).collect();
    let (top, low, left, right) = (*rows.first()?, *rows.last()?, *cols.first()?, *cols.last()?);
    let (w, h) = (right - left + 1, low - top + 1);
    let px = (top..=low).flat_map(|y| i.px[(y * i.w + left) as usize..=(y * i.w + right) as usize].iter().copied()).collect();
    Some(Image { w, h, px })
}

pub struct Big {
    hub: Rc<dyn Hub>,
    about: About,
    mail: Rc<RefCell<Mail>>,
    course: Course,
    gone: Option<Box<dyn FnOnce()>>,
    photo: Option<Photo>,
    /// Since when the own picture is there.
    shown: Option<f64>,
    /// The first thing a screen reader says: name and batteries, as they were when the card came.
    hello: Option<String>,
    /// The steps for a new pair are on the card.
    helping: bool,
    /// The lid was seen open while the card is there. Only then shutting it sends the card away: who asks for the battery with a
    /// shortcut has the case shut.
    was_open: bool,
    even: Even,
}

impl Big {
    pub fn new(hub: Rc<dyn Hub>, about: About, mail: Rc<RefCell<Mail>>) -> Big {
        let set = hub.settings();
        let photo = about.address().and_then(|a| set.pair(a).picture).map(Photo::load);
        Big { hub, about, mail, course: Course::new(set.pods.card_seconds as f64), gone: None, photo, shown: None, hello: None, helping: false, was_open: false, even: Even::default() }
    }
    /// What happens after the card has left.
    pub fn when_gone(mut self, f: impl FnOnce() + 'static) -> Big {
        self.gone = Some(Box::new(f));
        self
    }

    /// Three numbers next to each other, or one for headphones.
    fn numbers(&self, p: Option<&PairView>, windows: Option<u8>) -> Vec<(&'static str, Option<Battery>)> {
        match p {
            Some(p) if p.whole.is_some() => vec![(t!("Battery"), p.whole)],
            Some(p) if p.shape == Form::Buds || p.left.is_some() || p.right.is_some() => vec![(t!("Left"), p.left), (t!("Right"), p.right), (t!("Case"), p.case)],
            _ => windows.map(|percent| (t!("Battery"), Some(Battery { percent, charging: false, at: SystemTime::now(), exact: true }))).into_iter().collect(),
        }
    }
    fn batteries(&self, ui: &mut Ui, all: &[(&'static str, Option<Battery>)]) {
        let l = ui.look;
        let top = ui.at;
        let col = top.w / all.len().max(1) as f32;
        let mut low = top.y;
        let beat = (!ui.still).then_some(ui.now as f32);
        if beat.is_some() && all.iter().any(|b| art::alive(b.1.as_ref())) {
            ui.later(0.04);
        }
        let under = 29.0 + 6.0 * ui.fine() + 3.0;
        for (i, (name, b)) in all.iter().enumerate() {
            let x = top.x + i as f32 * col;
            let num = Style::new(20.0).bold().digits().center().one_line();
            let (text, old) = match b {
                Some(b) => (percent(b), words::old(b.at, SystemTime::now())),
                None => ("–".to_string(), None),
            };
            let empty = b.is_some_and(|b| b.percent <= 20 && !b.charging);
            let ink = if b.is_none() || old.is_some() { l.soft } else if empty { l.hot } else { l.ink };
            let w = ui.wide(&text, num);
            ui.write(&text, num, ink, x, top.y, col);
            if b.is_some_and(|b| b.charging) {
                ui.sprite_fine(&art::bolt(l, beat), x + col / 2.0 + w / 2.0 + 3.0, top.y + 1.0);
            }
            let long = (GAUGE / ui.fine()).round() as i32;
            ui.sprite_fine(&art::gauge(l, (long, 6), b.as_ref(), beat), x + (col - long as f32 * ui.fine()) / 2.0, top.y + 29.0);
            let below = match &old {
                Some(o) => format!("{name}, {o}"),
                None => name.to_string(),
            };
            let h = ui.write(&below, Style { leading: 1.25, ..Style::new(13.5) }.center().lines(2), l.soft, x + 2.0, top.y + under, col - 4.0);
            low = low.max(top.y + under + h);
            let r = Rect::new(x, top.y, col, under + h);
            ui.say(&format!("battery/{i}"), r, Node::new(Role::Text, below).value(words::battery(b.as_ref())));
        }
        ui.at = At { y: low, ..top };
    }

    fn button(&mut self, ui: &mut Ui, r: Rect, a: Option<u64>) {
        match (&self.course.link, a) {
            (_, None) if self.helping => {
                if ui.button_in("go", r, t!("Done"), None, Kind::Quiet) {
                    ui.close = true;
                }
            }
            (_, None) => {
                if ui.button_in("go", r, t!("Set them up"), None, Kind::Main) {
                    self.hub.send(Cmd::App(AppCmd::WindowsPage("ms-settings:bluetooth")));
                    self.helping = true;
                    self.course.left = 60.0;
                    ui.later(0.0);
                }
            }
            (Link::Going { since, .. }, _) => connecting(ui, "go", r, (ui.now - since) as f32),
            (Link::On { .. }, _) => {
                // Says how it is. A click takes the card away, nothing else.
                if ui.button_in("go", r, t!("Connected"), Some(&signs::CHECK), Kind::Quiet) {
                    ui.close = true;
                }
            }
            (k, Some(a)) => {
                let text = if matches!(k, Link::Failed(_)) { t!("Try again") } else { t!("Connect") };
                if ui.button_in("go", r, text, None, Kind::Main) {
                    self.hub.send(Cmd::Sound(SoundCmd::Connect(a)));
                    self.course.asked(ui.now);
                    ui.later(0.0);
                }
            }
        }
    }
}

/// A button that is at work: it says what happens, and three dots hop as long as it does.
pub fn connecting(ui: &mut Ui, id: &str, r: Rect, since: f32) {
    let (l, d) = (ui.look, ui.d());
    ui.block(r, SMALL, l.btn, 255);
    let st = Style::new(if r.h >= 44.0 { 16.0 } else { 14.5 }).medium().one_line();
    let text = t!("Connecting");
    let w = ui.wide(text, st).min(r.w - 14.0 * d);
    let x = r.x + (r.w - w - 12.0 * d) / 2.0;
    ui.write_mid(text, st, l.btn_ink, Rect::new(x, r.y, w + 1.0, r.h));
    for i in 0..3 {
        let k = (since * 1.6 - i as f32 * 0.16).rem_euclid(1.0);
        let up = if ui.still || k > 0.4 { 0.0 } else { ((k / 0.4 * PI).sin() * 2.0).round() };
        ui.block(Rect::new(x + w + (3.0 + 3.0 * i as f32) * d, r.y + r.h / 2.0 + (1.0 - up) * d, 2.0 * d, 2.0 * d), &[], l.btn_ink, 255);
    }
    ui.say(id, r, Node::new(Role::Button, text).off(true));
    if !ui.still {
        ui.later(0.04);
    }
}

impl View for Big {
    fn name(&self) -> &'static str {
        "card"
    }
    fn zoom(&self) -> f32 {
        super::zoom(&self.hub.settings())
    }
    fn closed(&mut self) {
        if let Some(f) = self.gone.take() {
            window::defer(f);
        }
    }
    fn draw(&mut self, ui: &mut Ui) {
        let (hub, l, d) = (self.hub.clone(), ui.look, ui.d());
        let (pods, sound, set) = (hub.pods(), hub.sound(), hub.settings());
        let a = self.about.address();
        let pair = a.and_then(|a| pods.pairs.iter().find(|p| p.address == a));
        let head = a.and_then(|a| sound.headsets.iter().find(|h| h.address == a));
        let on = head.is_some_and(|h| h.connected && h.ready);
        let busy = a.is_some() && matches!(&sound.busy, Some(Busy::Connecting { address, .. }) if Some(*address) == a);
        if let Some(why) = self.mail.borrow_mut().failed.take() {
            self.course.failed(why);
        }
        if let Some(about) = self.mail.borrow_mut().about.take() {
            self.about = about;
            self.course.left = self.course.left.max(set.pods.card_seconds as f64);
        }
        self.was_open |= pair.is_some_and(|p| p.lid_open == Some(true));
        let lid_shut = self.was_open && matches!(self.about, About::Case(_)) && pair.is_some_and(|p| p.lid_open == Some(false));
        let over = ui.mem.pointer.is_some_and(|(x, y)| x >= 0.0 && y >= 0.0 && x < ui.w && y < ui.h);
        if self.course.step(ui.now, on, busy, lid_shut, over, set.pods.card_seconds as f64) {
            ui.close = true;
        }

        let w = (WIDE / d).round() * d;
        let f = ui.fine();
        let wide = (w / f - 0.01).ceil() as i32;
        ui.block(Rect::new(0.0, 0.0, ui.w, ui.h), &[], l.pan, 255);

        // The words above the picture, measured first: long ones push it down.
        let name = match (&self.about, pair, head) {
            (About::New(m), ..) => m.clone(),
            _ => a.map_or_else(|| t!("Headphones").to_string(), |a| words::name(&*hub, a)),
        };
        let room = w - 88.0;
        let big = Style::new(20.0).bold().center().one_line();
        let st = [big, Style { size: 17.0, ..big }].into_iter().find(|s| ui.wide(&name, *s) <= room).unwrap_or(Style { size: 15.5, lines: 2, leading: 1.2, ..big });
        let nh = ui.measure(&name, st, room).h as f32 / ui.s;
        let ny = if st.lines > 1 { 9.0 } else { 26.0 - nh / 2.0 };
        let line = words::state(&self.about, &self.course.link, pair, &sound, &set);
        let sw = w - 2.0 * SIDE;
        let ls = Style { leading: 1.3, ..Style::new(15.0) }.center().lines(3);
        let ls = if ui.measure(&line, ls, sw).lines > 1 { Style { size: 13.5, ..ls } } else { ls };
        let ly = (ny + nh).max(38.0);
        // Even lines, and still in the middle.
        let lw = self.even.width(ui, &line, ls, sw);
        let lh = ui.measure(&line, ls, lw).h as f32 / ui.s;
        let sky = ((ly + lh).max(WORDS) / f - 0.01).ceil() as i32;

        // The picture.
        let shape = pair.map(|p| p.shape);
        let own = self.photo.as_mut().is_some_and(|p| !p.broken);
        let thing = match (shape, &self.about) {
            _ if own => Thing::Photo,
            (Some(Form::OverEar), _) => Thing::Phones { round: false },
            (Some(Form::Other), _) => Thing::Phones { round: true },
            // Headphones that send no adverts are only known to Windows.
            (None, About::Case(_) | About::Out(_)) => Thing::Phones { round: true },
            _ => Thing::Case,
        };
        let out = matches!(self.about, About::Out(_));
        let inside = match pair {
            Some(p) if !out => [p.in_case || p.ears.left != Some(true), p.in_case || p.ears.right != Some(true)],
            _ => [true; 2],
        };
        let light = Light::of(pair.and_then(|p| p.case));
        let charging = light == Light::Amber && pair.and_then(|p| p.case).is_some_and(|b| b.charging);
        let float = ui.ease("float", if out { FLOAT } else { 0.0 }, 0.3);
        let cast = Cast { link: &self.course.link, shut: self.course.shut, thing, inside, float, light, charging, pairing: self.helping };
        let p = play(ui.now as f32, ui.now, &cast, ui.still);
        ui.sprite_fine(&scene(wide, sky, &p, thing, l), 0.0, 0.0);
        if thing == Thing::Photo {
            self.lay_photo(ui, wide, sky);
        }
        if let Some(n) = p.next {
            ui.later(n);
        }
        ui.write(&name, st, l.ink, 44.0, ny, room);
        ui.say("name", Rect::new(44.0, ny, room, nh), Node::new(Role::Heading, name.as_str()));
        let failed = matches!(self.course.link, Link::Failed(_));
        ui.write(&line, ls, if failed { l.hot } else { l.soft }, (w - lw) / 2.0, ly, lw);

        let x = Rect::new(w - 44.0, 0.0, 44.0, 44.0);
        let tx = ui.touch("close", x, Node::new(Role::Button, t!("Close")));
        ui.sign(&signs::CLOSE, x, if tx.hover { l.ink } else { l.soft });
        ui.ring(x.shrink(9.0, 9.0), tx);
        if tx.clicked || ui.key(Key::Esc) {
            ui.close = true;
        }

        // Below the picture: the batteries, or what to do.
        ui.at = At { x: SIDE, y: (sky + HIGH) as f32 * f + 5.0, w: sw };
        let all = self.numbers(pair, head.and_then(|h| h.battery));
        let tell = match &self.course.link {
            Link::Failed(why) if !why.trim().is_empty() => why.as_str(),
            _ if self.helping => words::steps(),
            _ => "",
        };
        if !tell.is_empty() {
            let st = Style { leading: 1.36, ..Style::new(14.0) }.center();
            let tw = self.even.width(ui, tell, st, sw);
            ui.at = At { x: (w - tw) / 2.0, w: tw, ..ui.at };
            ui.text(tell, st, l.ink);
            ui.space(12.0);
        } else if !all.is_empty() {
            self.batteries(ui, &all);
            ui.space(12.0);
        } else {
            ui.space(6.0);
        }
        // Said aloud: once who it is and how full, then every change.
        let hello = self.hello.get_or_insert_with(|| {
            let full: Vec<String> = all.iter().filter_map(|(n, b)| b.map(|b| format!("{n} {}", percent(&b)))).collect();
            if full.is_empty() { name.clone() } else { format!("{name}. {}", full.join(", ")) }
        });
        ui.say("hello", Rect::new(0.0, 0.0, w, ly), Node::new(Role::Alert, hello.as_str()));
        let now = match &self.course.link {
            Link::Going { .. } => format!("{}. {line}", t!("Connecting")),
            Link::On { .. } => format!("{}. {line}", t!("Connected")),
            _ if !tell.is_empty() => format!("{line}. {tell}"),
            _ => line,
        };
        ui.say("state", Rect::new(SIDE, ly, sw, lh), Node::new(Role::Alert, now));

        let r = Rect::new(SIDE, ui.at.y, sw, 48.0);
        self.button(ui, r, a);
        ui.want = Some((w, r.bottom() + SIDE));
        ui.later(self.course.left.max(0.0) as f32 + 0.01);
    }
}

impl Big {
    /// The own picture stands where the case would, and comes up out of the sand like everything else.
    fn lay_photo(&mut self, ui: &mut Ui, wide: i32, sky: i32) {
        let (dot, fine, now, still) = (ui.dot, ui.fine_dot(), ui.now, ui.still);
        let most = art::CASE_W * fine;
        let Some(i) = self.photo.as_mut().and_then(|p| p.get(most, 62 * fine, dot)) else { return };
        let since = *self.shown.get_or_insert(now);
        let t = (now - since) as f32;
        let up = if still { 1.0 } else { spring(t - 0.02, 1.9, 0.6) };
        let floor = (sky + HIGH - SAND) * fine;
        let x = places(wide).0 * fine + (most - i.w) / 2;
        let old = ui.c.clip(Px::new(0, 0, ui.c.w, floor));
        ui.c.picture(i.w, i.h, &i.px, Px::new(x, floor - (i.h as f32 * up).round() as i32, i.w, i.h));
        ui.c.unclip(old);
        if !still && t < 1.0 {
            ui.later(0.0);
        }
    }
}
