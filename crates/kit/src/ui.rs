//! Widgets. A window is drawn from scratch every time something changes: the view says what is there, in order, and gets back
//! at once what the person did with it. What has to be remembered between two pictures (focus, scrolling, movements) is kept
//! here under the widget's id. The same list of widgets is what screen readers and the test door see.
//!
//! Lengths are in units of 1/96 inch. `at` is the place where the next thing goes: things are put below each other.
use crate::{
    canvas::{Canvas, Px, Rgb, Sprite},
    dots,
    look::Look,
    text::{self, Ready, Style},
};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn shrink(self, x: f32, y: f32) -> Rect {
        Rect { x: self.x + x, y: self.y + y, w: (self.w - 2.0 * x).max(0.0), h: (self.h - 2.0 * y).max(0.0) }
    }
    pub fn cut(self, o: Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Rect { x, y, w: ((self.x + self.w).min(o.x + o.w) - x).max(0.0), h: ((self.y + self.h).min(o.y + o.h) - y).max(0.0) }
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
}

/// The place where the next thing goes, and how wide it may be.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct At {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Text,
    Heading,
    Button,
    Switch,
    Slider,
    Radio,
    Tab,
    Link,
    Picture,
    Edit,
    Progress,
    /// Said aloud at once by a screen reader.
    Alert,
}

/// One widget as a screen reader and the test door see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub role: Role,
    pub name: String,
    /// What it says right now, for example "72 dB" or a hint below a switch.
    pub value: String,
    pub hint: String,
    pub on: Option<bool>,
    /// Number, lowest, highest, step.
    pub number: Option<(f32, f32, f32, f32)>,
    pub off: bool,
    pub focusable: bool,
    /// Only for the mouse: a second way to something that has its own button elsewhere. Keyboard and screen readers don't meet it.
    pub mouse: bool,
    /// The mouse pointer shows that it goes up and down.
    pub pull: bool,
    pub rect: Rect,
    /// The part that can be seen, for clicks.
    pub seen: Rect,
}
impl Node {
    pub fn new(role: Role, name: impl Into<String>) -> Node {
        Node {
            id: String::new(),
            role,
            name: name.into(),
            value: String::new(),
            hint: String::new(),
            on: None,
            number: None,
            off: false,
            focusable: !matches!(role, Role::Text | Role::Heading | Role::Picture | Role::Progress | Role::Alert),
            mouse: false,
            pull: false,
            rect: Rect::default(),
            seen: Rect::default(),
        }
    }
    pub fn mouse_only(mut self) -> Node {
        self.mouse = true;
        self
    }
    pub fn pull(mut self) -> Node {
        self.pull = true;
        self
    }
    pub fn value(mut self, v: impl Into<String>) -> Node {
        self.value = v.into();
        self
    }
    pub fn hint(mut self, v: impl Into<String>) -> Node {
        self.hint = v.into();
        self
    }
    pub fn on(mut self, v: bool) -> Node {
        self.on = Some(v);
        self
    }
    pub fn number(mut self, v: f32, lo: f32, hi: f32, step: f32) -> Node {
        self.number = Some((v, lo, hi, step));
        self
    }
    pub fn off(mut self, v: bool) -> Node {
        self.off = v;
        self.focusable &= !v;
        self
    }
}

/// What the person does with a widget in this picture.
#[derive(Clone, Copy, Debug, Default)]
pub struct Touch {
    pub hover: bool,
    /// The mouse button is down on it.
    pub down: bool,
    /// Mouse, space, enter, or a screen reader.
    pub clicked: bool,
    pub focus: bool,
    /// It has the focus and the person uses the keyboard: draw the ring.
    pub ring: bool,
    /// Where the mouse is, seen from the widget's corner, while the button is held on it.
    pub drag: Option<(f32, f32)>,
    /// Arrow keys and screen readers: how many steps up (+) or down (-).
    pub steps: i32,
    /// Page up and page down.
    pub pages: i32,
    /// Wheel over it, in notches.
    pub wheel: f32,
    /// The value a screen reader asked for.
    pub wish: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    BackTab,
    Enter,
    Space,
    Esc,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Back,
    Delete,
    All,
    Copy,
    Cut,
    Paste,
    /// With shift: selects.
    SelLeft,
    SelRight,
    SelHome,
    SelEnd,
}

/// One thing that happened. Every one gets a picture of its own, so nothing is lost when the PC is busy.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Input {
    #[default]
    None,
    Down,
    Up,
    /// The right button was clicked.
    Menu,
    Wheel(f32),
    Key(Key),
    Text(String),
    /// Any key at all, as Windows numbers them, while [`Ui::raw`] is set.
    Raw { key: u16, ctrl: bool, alt: bool, shift: bool, win: bool },
    /// From a screen reader or the test door: the id.
    Click(String),
    Focus(String),
    Steps(String, i32),
    Wish(String, f32),
}

#[derive(Default)]
struct Move {
    v: f32,
    speed: f32,
    seen: u32,
}
#[derive(Default)]
struct Scroll {
    at: f32,
    to: f32,
    inside: f32,
}
#[derive(Default, Clone)]
struct Edit {
    caret: usize,
    from: usize,
    shift: f32,
}

/// What stays between two pictures of a window.
#[derive(Default)]
pub struct Memory {
    pub focus: Option<String>,
    pub ring: bool,
    /// The widget that was pressed and still is.
    active: Option<String>,
    /// When and where a button was pressed last, for double clicks.
    pressed: Option<(f64, f32, f32)>,
    pub pointer: Option<(f32, f32)>,
    moves: HashMap<u64, Move>,
    scrolls: HashMap<String, Scroll>,
    heights: HashMap<String, f32>,
    edits: HashMap<String, Edit>,
    open: HashMap<String, bool>,
    pub nodes: Vec<Node>,
    round: u32,
    hover_since: Option<(String, f64)>,
}

// Texts that didn't fit, for the tests that want none.
#[cfg(debug_assertions)]
thread_local!(static CUT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) });
/// All texts that ended in "…" since the last time.
#[cfg(debug_assertions)]
pub fn cut_texts() -> Vec<String> {
    CUT.take()
}

impl Memory {
    /// Nothing is held any more. Says whether something was.
    pub fn let_go(&mut self) -> bool {
        self.active.take().is_some()
    }
    /// The window has moved, and what was in the last picture is still where it was on the screen: a click finds it there.
    pub fn shift(&mut self, x: f32, y: f32) {
        for n in &mut self.nodes {
            for r in [&mut n.rect, &mut n.seen] {
                (r.x, r.y) = (r.x + x, r.y + y);
            }
        }
    }
    /// This widget is held from now on, as if the button had gone down on it.
    pub fn hold(&mut self, id: &str) {
        self.active = Some(id.into());
    }
    /// How high something was in the last picture, for things that have to know before they are drawn.
    pub fn height(&self, id: &str) -> Option<f32> {
        self.heights.get(id).copied()
    }
    pub fn set_height(&mut self, id: &str, h: f32) {
        self.heights.insert(id.into(), h);
    }
}

pub struct Ui<'a> {
    pub c: Canvas<'a>,
    pub look: &'a Look,
    /// Real pixels per unit.
    pub s: f32,
    /// Real pixels per dot of the pixel art.
    pub dot: i32,
    /// Seconds since the window was opened, and since the last picture.
    pub now: f64,
    pub dt: f32,
    /// Windows, or the person, asked for no animations.
    pub still: bool,
    pub at: At,
    /// Size of the window in units.
    pub w: f32,
    pub h: f32,
    pub mem: &'a mut Memory,
    pub input: Input,
    /// Something moves: seconds until the next picture. 0 = as soon as the screen can.
    pub again: Option<f32>,
    /// The layout wasn't known yet: draw once more before anybody sees it.
    pub redo: bool,
    /// A view sets this to be closed.
    pub close: bool,
    /// A view sets this while the person presses a new shortcut: every key arrives as [`Input::Raw`] and does nothing else.
    pub raw: bool,
    /// The size a floating window wants to have.
    pub want: Option<(f32, f32)>,
    /// The most height it can have on this screen.
    pub room: f32,
    /// Only for [`crate::Shape::Pet`]: how far from the left edge of the screen it stands, and how wide the screen is.
    pub stand: f32,
    pub screen: f32,
    /// Only for windows that stand somewhere by themselves: the mouse wherever it is, seen from their corner, in units.
    pub cursor: Option<(f32, f32)>,
    pub clipboard: &'a dyn Clipboard,
    nodes: Vec<Node>,
    hot: Option<String>,
    tip: Option<(Rect, String)>,
    grey: bool,
}

/// Text in and out of Windows' clipboard.
pub trait Clipboard {
    fn get(&self) -> Option<String>;
    fn set(&self, t: &str);
}

/// The corners: how many dots are missing in each row of dots.
pub const SMALL: &[i32] = &[1];
pub const ROUND: &[i32] = &[2, 1];
pub const LARGE: &[i32] = &[3, 2, 1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The one important thing.
    Main,
    Quiet,
    /// Only text until the mouse is on it.
    Plain,
}

fn hash(id: &str) -> u64 {
    // FNV-1a: short, and the same on every start.
    id.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

impl<'a> Ui<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(c: Canvas<'a>, look: &'a Look, s: f32, now: f64, dt: f32, still: bool, mem: &'a mut Memory, input: Input, clipboard: &'a dyn Clipboard) -> Ui<'a> {
        let (w, h) = (c.w as f32 / s, c.h as f32 / s);
        let hot = mem.pointer.and_then(|(x, y)| mem.nodes.iter().rev().find(|n| n.focusable && n.seen.has(x, y)).map(|n| n.id.clone()));
        let mut ui = Ui {
            c,
            look,
            s,
            dot: ((3.0 * s).round() as i32).max(1),
            now,
            dt,
            still,
            at: At { x: 0.0, y: 0.0, w },
            w,
            h,
            mem,
            input,
            again: None,
            redo: false,
            close: false,
            raw: false,
            want: None,
            room: f32::MAX,
            stand: 0.0,
            screen: w,
            cursor: None,
            clipboard,
            nodes: vec![],
            hot,
            tip: None,
            grey: false,
        };
        ui.begin();
        ui
    }

    fn begin(&mut self) {
        self.mem.round = self.mem.round.wrapping_add(1);
        match self.input.clone() {
            Input::Down => {
                self.mem.active = self.hot.clone();
                self.mem.focus = self.hot.clone();
                self.mem.ring = false;
                // Whoever clicks it knows it: no tip until the mouse has been somewhere else.
                self.mem.hover_since = self.hot.clone().map(|h| (h, f64::INFINITY));
            }
            Input::Key(k @ (Key::Tab | Key::BackTab)) => {
                let ids: Vec<&String> = self.mem.nodes.iter().filter(|n| n.focusable && !n.mouse).map(|n| &n.id).collect();
                if !ids.is_empty() {
                    let n = ids.len();
                    let i = self.mem.focus.as_ref().and_then(|f| ids.iter().position(|i| *i == f));
                    let next = match (i, k) {
                        (None, Key::Tab) => 0,
                        (None, _) => n - 1,
                        (Some(i), Key::Tab) => (i + 1) % n,
                        (Some(i), _) => (i + n - 1) % n,
                    };
                    self.mem.focus = Some(ids[next].clone());
                }
                self.mem.ring = true;
            }
            Input::Key(Key::Up | Key::Down | Key::Left | Key::Right | Key::Space | Key::Enter) => self.mem.ring = true,
            Input::Focus(id) => {
                self.mem.focus = Some(id);
                self.mem.ring = true;
            }
            _ => {}
        }
        if self.hot != self.mem.hover_since.as_ref().map(|h| h.0.clone()) {
            self.mem.hover_since = self.hot.clone().map(|h| (h, self.now));
        }
    }

    /// After the view has drawn everything.
    pub fn end(&mut self) {
        if self.input == Input::Up {
            self.mem.active = None;
        }
        if let Some((r, t)) = self.tip.take() {
            self.draw_tip(r, &t);
        }
        let r = self.mem.round;
        self.mem.moves.retain(|_, m| r.wrapping_sub(m.seen) < 600);
        // The focus was on something that is gone. With another picture right behind this one, it may only be there then.
        if let Some(f) = self.mem.focus.as_ref().filter(|_| !self.redo) {
            if !self.nodes.iter().any(|n| n.id == *f) {
                self.mem.focus = None;
            }
        }
        self.mem.nodes = std::mem::take(&mut self.nodes);
        text::tidy();
    }

    // ---- places ----

    pub fn px(&self, r: Rect) -> Px {
        let (x, y) = ((r.x * self.s).round() as i32, (r.y * self.s).round() as i32);
        Px { x, y, w: ((r.x + r.w) * self.s).round() as i32 - x, h: ((r.y + r.h) * self.s).round() as i32 - y }
    }
    /// One dot of the pixel art in units.
    pub fn d(&self) -> f32 {
        self.dot as f32 / self.s
    }
    /// One fine dot in pixels of the screen, and in units: for the animals and their desert, which have more in them than a sign.
    pub fn fine_dot(&self) -> i32 {
        ((2.0 * self.s).round() as i32).max(1)
    }
    pub fn fine(&self) -> f32 {
        self.fine_dot() as f32 / self.s
    }
    pub fn space(&mut self, h: f32) {
        self.at.y += h;
    }
    /// Takes the next `h` units of the column.
    pub fn take(&mut self, h: f32) -> Rect {
        let r = Rect::new(self.at.x, self.at.y, self.at.w, h);
        self.at.y += h;
        r
    }
    /// Draws somewhere else and comes back. Returns how far down it went.
    pub fn inside(&mut self, r: Rect, f: impl FnOnce(&mut Self)) -> f32 {
        let old = std::mem::replace(&mut self.at, At { x: r.x, y: r.y, w: r.w });
        f(self);
        let end = self.at.y;
        self.at = old;
        end
    }
    /// Columns of the given widths (a width of 0 or less shares what is left), `gap` between them. Goes on below the longest.
    pub fn columns(&mut self, widths: &[f32], gap: f32, mut f: impl FnMut(&mut Self, usize)) {
        let free = self.at.w - gap * (widths.len() as f32 - 1.0) - widths.iter().filter(|w| **w > 0.0).sum::<f32>();
        let share = free / widths.iter().filter(|w| **w <= 0.0).count().max(1) as f32;
        let (mut x, y, mut end) = (self.at.x, self.at.y, self.at.y);
        for (i, w) in widths.iter().enumerate() {
            let w = if *w > 0.0 { *w } else { share.max(0.0) };
            end = end.max(self.inside(Rect::new(x, y, w, 0.0), |ui| f(ui, i)));
            x += w + gap;
        }
        self.at.y = end;
    }
    /// Everything in `f` can't be used and looks like it.
    pub fn greyed(&mut self, off: bool, f: impl FnOnce(&mut Self)) {
        let old = self.grey;
        self.grey |= off;
        f(self);
        self.grey = old;
    }
    fn faded(&self, c: Rgb) -> Rgb {
        if self.grey { c.mix(self.look.pan, 0.55) } else { c }
    }
    /// A box behind everything in `f`, as high as it needs to be.
    pub fn card(&mut self, id: &str, pad: f32, f: impl FnOnce(&mut Self)) {
        let key = format!("card/{id}");
        let h = self.mem.heights.get(&key).copied();
        let top = self.at;
        if let Some(h) = h {
            self.block(Rect::new(top.x, top.y, top.w, h), SMALL, self.look.air, 255);
        }
        let end = self.inside(Rect::new(top.x + pad, top.y + pad, top.w - 2.0 * pad, 0.0), f);
        let now = end + pad - top.y;
        if h.is_none_or(|h| (h - now).abs() > 0.4) {
            self.mem.heights.insert(key, now);
            self.redo = true;
        }
        self.at.y = top.y + now;
    }
    /// A part that can be longer than its place. Scrolls with wheel, keys, touch pads and by dragging the bar.
    pub fn scroll(&mut self, id: &str, r: Rect, f: impl FnOnce(&mut Self)) {
        let sc = self.mem.scrolls.entry(id.to_string()).or_default();
        let most = (sc.inside - r.h).max(0.0);
        let over = self.mem.pointer.is_some_and(|(x, y)| r.has(x, y));
        // A slider keeps these keys for itself.
        let slider = self.mem.focus.as_ref().is_some_and(|f| self.mem.nodes.iter().any(|n| n.id == *f && n.role == Role::Slider));
        match self.input {
            Input::Wheel(n) if over => {
                sc.to -= n * 96.0;
                self.input = Input::None;
            }
            Input::Key(Key::PageDown) if !slider => sc.to += r.h * 0.85,
            Input::Key(Key::PageUp) if !slider => sc.to -= r.h * 0.85,
            _ => {}
        }
        sc.to = sc.to.clamp(0.0, most);
        let step = sc.to - sc.at;
        if self.still || step.abs() < 0.5 {
            sc.at = sc.to;
        } else {
            sc.at += step * (1.0 - (-self.dt * 16.0).exp());
            self.again = Some(0.0);
        }
        let shift = (sc.at * self.s).round() / self.s;
        let p = self.px(r);
        let old = self.c.clip(p);
        let (first, seen) = (self.nodes.len(), r);
        let end = self.inside(Rect::new(r.x, r.y - shift, r.w, 0.0), f);
        self.c.unclip(old);
        for n in &mut self.nodes[first..] {
            n.seen = n.seen.cut(seen);
        }
        let inside = end - (r.y - shift);
        // The focus went out of sight by keyboard: bring it back.
        let mut want = None;
        if matches!(self.input, Input::Key(Key::Tab | Key::BackTab) | Input::Focus(_)) {
            if let Some(n) = self.nodes[first..].iter().find(|n| Some(&n.id) == self.mem.focus.as_ref()) {
                let (a, b) = (n.rect.y - 24.0, n.rect.bottom() + 24.0);
                if a < r.y {
                    want = Some(shift + a - r.y);
                } else if b > r.bottom() {
                    want = Some(shift + b - r.bottom());
                }
            }
        }
        let sc = self.mem.scrolls.get_mut(id).unwrap();
        if (sc.inside - inside).abs() > 0.5 {
            sc.inside = inside;
            self.redo = true;
        }
        if let Some(w) = want {
            sc.to = w.clamp(0.0, (inside - r.h).max(0.0));
            self.again = Some(0.0);
        }
        let (at, most) = (sc.at, (inside - r.h).max(0.0));
        if most > 1.0 {
            let d = self.d();
            let track = Rect::new(r.right() - 2.0 * d - 2.0, r.y + 4.0, 2.0 * d, r.h - 8.0);
            let long = (track.h * r.h / inside).max(28.0);
            let y = track.y + (track.h - long) * at / most;
            let grab = Rect::new(track.x - 6.0, track.y, track.w + 8.0, track.h);
            let bar = format!("{id}/bar");
            let held = self.mem.active.as_deref() == Some(&bar);
            let near = self.mem.pointer.is_some_and(|(x, y)| grab.has(x, y));
            if self.input == Input::Down && near {
                self.mem.active = Some(bar.clone());
                self.mem.focus = None;
            }
            if held || (self.input == Input::Down && near) {
                if let Some((_, py)) = self.mem.pointer {
                    let to = ((py - track.y - long / 2.0) / (track.h - long).max(1.0)).clamp(0.0, 1.0) * most;
                    let sc = self.mem.scrolls.get_mut(id).unwrap();
                    (sc.to, sc.at) = (to, to);
                    self.again = Some(0.0);
                }
            }
            let c = if held || near { self.look.soft } else { self.look.line };
            self.block(Rect::new(track.x, y, track.w, long), &[], c, 255);
        }
    }
    /// Jumps back to the top, for example when another page is shown.
    pub fn scroll_to_top(&mut self, id: &str) {
        if let Some(s) = self.mem.scrolls.get_mut(id) {
            (s.at, s.to) = (0.0, 0.0);
        }
    }

    // ---- drawing ----

    pub fn block(&mut self, r: Rect, steps: &[i32], c: Rgb, a: u32) {
        let p = self.px(r);
        self.c.block(p, steps, self.dot, c, a);
    }
    pub fn outline(&mut self, r: Rect, steps: &[i32], c: Rgb) {
        let p = self.px(r);
        self.c.block_line(p, steps, self.dot, c, 255);
    }
    /// A sprite with its upper left corner here, in the size of the pixel art.
    pub fn sprite(&mut self, s: &Sprite, x: f32, y: f32) {
        let (x, y) = ((x * self.s).round() as i32, (y * self.s).round() as i32);
        self.c.sprite(s, x, y, self.dot, 255);
    }
    /// A picture made of fine dots.
    pub fn sprite_fine(&mut self, s: &Sprite, x: f32, y: f32) {
        let (x, y) = ((x * self.s).round() as i32, (y * self.s).round() as i32);
        self.c.sprite(s, x, y, self.fine_dot(), 255);
    }
    /// A sign: its shape in one colour, in fine dots, centred in `r`.
    pub fn sign(&mut self, s: &Sprite, r: Rect, c: Rgb) {
        let (p, dot) = (self.px(r), self.fine_dot());
        let c = self.faded(c);
        self.c.stencil(s, p.x + (p.w - s.w * dot) / 2, p.y + (p.h - s.h * dot) / 2, dot, c, 255);
    }
    pub fn measure(&self, t: &str, st: Style, w: f32) -> Rc<Ready> {
        text::ready(t, &st, self.s, (w * self.s).round() as i32)
    }
    /// Width of a text on one line.
    pub fn wide(&self, t: &str, st: Style) -> f32 {
        text::ready(t, &st, self.s, 0).w as f32 / self.s
    }
    /// Draws a text into a box and returns its height. It isn't told to screen readers: the widget it belongs to does that.
    pub fn write(&mut self, t: &str, st: Style, c: Rgb, x: f32, y: f32, w: f32) -> f32 {
        let r = self.measure(t, st, w);
        #[cfg(debug_assertions)]
        if r.cut {
            CUT.with_borrow_mut(|c| c.push(t.into()));
        }
        let c = self.faded(c);
        self.c.mask(&r.mask, (x * self.s).round() as i32 + r.dx, (y * self.s).round() as i32 + r.dy, c, 255);
        r.h as f32 / self.s
    }
    /// The same, in the middle of a box from top to bottom.
    pub fn write_mid(&mut self, t: &str, st: Style, c: Rgb, r: Rect) {
        let h = self.measure(t, st, r.w).h as f32 / self.s;
        self.write(t, st, c, r.x, r.y + (r.h - h) / 2.0, r.w);
    }
    /// Big letters made of dots. `times` = size of a dot, 1 = as the fox. Returns the width.
    pub fn dots(&mut self, t: &str, x: f32, y: f32, times: i32, c: Rgb) -> f32 {
        let c = self.faded(c);
        dots::draw(&mut self.c, t, (x * self.s).round() as i32, (y * self.s).round() as i32, self.dot * times, c, 255) as f32 / self.s
    }

    // ---- movement ----

    /// Goes to `to` smoothly, in about `secs` seconds.
    pub fn ease(&mut self, id: &str, to: f32, secs: f32) -> f32 {
        let (still, dt, round) = (self.still, self.dt, self.mem.round);
        let m = self.mem.moves.entry(hash(id)).or_insert(Move { v: to, speed: 0.0, seen: round });
        m.seen = round;
        if still || secs <= 0.0 || (m.v - to).abs() < 0.002 * (1.0 + to.abs()) {
            m.v = to;
        } else {
            m.v += (to - m.v) * (1.0 - (-dt * 4.0 / secs).exp());
            self.again = Some(0.0);
        }
        m.v
    }
    /// Like something on a spring: `k` = how stiff, `d` = 1 stops without swinging, less swings.
    pub fn spring(&mut self, id: &str, to: f32, k: f32, d: f32) -> f32 {
        let (still, dt, round) = (self.still, self.dt.min(0.05), self.mem.round);
        let m = self.mem.moves.entry(hash(id)).or_insert(Move { v: to, speed: 0.0, seen: round });
        m.seen = round;
        if still || ((m.v - to).abs() < 0.01 && m.speed.abs() < 0.05) {
            (m.v, m.speed) = (to, 0.0);
        } else {
            let damp = 2.0 * k.sqrt() * d;
            for _ in 0..4 {
                m.speed += (-k * (m.v - to) - damp * m.speed) * dt / 4.0;
                m.v += m.speed * dt / 4.0;
            }
            self.again = Some(0.0);
        }
        m.v
    }
    /// Sets a movement to a value at once.
    pub fn jump(&mut self, id: &str, to: f32) {
        let round = self.mem.round;
        self.mem.moves.insert(hash(id), Move { v: to, speed: 0.0, seen: round });
    }
    /// Draw again in this many seconds at the latest.
    pub fn later(&mut self, secs: f32) {
        self.again = Some(self.again.map_or(secs, |a| a.min(secs)));
    }

    // ---- what the person does ----

    /// Puts a widget into the list and says what the person does with it.
    pub fn touch(&mut self, id: &str, r: Rect, mut n: Node) -> Touch {
        n.id = id.to_string();
        n.rect = r;
        n.seen = r;
        if self.grey {
            n = n.off(true);
        }
        let mut t = Touch::default();
        if n.focusable {
            let me = |o: &Option<String>| o.as_deref() == Some(id);
            t.hover = me(&self.hot) && (self.mem.active.is_none() || me(&self.mem.active));
            t.down = me(&self.mem.active) && self.input != Input::Up;
            t.focus = me(&self.mem.focus);
            t.ring = t.focus && self.mem.ring;
            if t.down {
                t.drag = self.mem.pointer.map(|(x, y)| (x - r.x, y - r.y));
            }
            let slides = matches!(n.role, Role::Slider);
            match &self.input {
                Input::Up => t.clicked = me(&self.mem.active) && me(&self.hot),
                Input::Click(i) => t.clicked = i == id,
                Input::Steps(i, k) if i == id => t.steps = *k,
                Input::Wish(i, v) if i == id => t.wish = Some(*v),
                Input::Wheel(k) if t.hover => t.wheel = *k,
                Input::Key(k) if t.focus => match k {
                    Key::Enter | Key::Space if !slides && n.role != Role::Edit => t.clicked = true,
                    Key::Up | Key::Right => t.steps = 1,
                    Key::Down | Key::Left => t.steps = -1,
                    Key::PageUp if slides => t.pages = 1,
                    Key::PageDown if slides => t.pages = -1,
                    _ => {}
                },
                _ => {}
            }
            if t.clicked || t.steps != 0 || t.pages != 0 || t.wish.is_some() || t.wheel != 0.0 || t.drag.is_some() {
                // What it changes is drawn right after this picture.
                self.later(0.0);
            }
        }
        self.nodes.push(n);
        t
    }
    /// Text that only screen readers and the test door get, for things that are drawn by hand.
    pub fn say(&mut self, id: &str, r: Rect, n: Node) {
        self.touch(id, r, n);
    }
    /// Gives a widget that was just drawn another name, for buttons that show only a sign.
    pub fn rename(&mut self, id: &str, name: &str) {
        if let Some(n) = self.nodes.iter_mut().rev().find(|n| n.id == id) {
            n.name = name.into();
        }
    }
    pub fn key(&self, k: Key) -> bool {
        self.input == Input::Key(k)
    }
    /// The mouse holds something, whatever it is.
    pub fn held(&self) -> bool {
        self.mem.active.is_some() && self.input != Input::Up
    }
    /// The ring around what the keyboard is on.
    pub fn ring(&mut self, r: Rect, t: Touch) {
        if t.ring {
            let d = self.d();
            let c = self.look.ink;
            self.outline(Rect::new(r.x - 2.0 * d, r.y - 2.0 * d, r.w + 4.0 * d, r.h + 4.0 * d), ROUND, c);
        }
    }
    /// A short explanation when the mouse rests on a widget.
    pub fn tip(&mut self, id: &str, r: Rect, t: &str) {
        if let Some((h, since)) = &self.mem.hover_since {
            if h == id && since.is_finite() && !self.held() {
                let rest = 0.6 - (self.now - since) as f32;
                if rest <= 0.0 {
                    self.tip = Some((r, t.to_string()));
                } else {
                    self.later(rest);
                }
            }
        }
    }
    fn draw_tip(&mut self, r: Rect, t: &str) {
        let st = Style::new(13.0);
        let w = self.wide(t, st).min(260.0);
        let h = self.measure(t, st, w + 1.0).h as f32 / self.s;
        let b = Rect::new((r.x + r.w / 2.0 - w / 2.0 - 10.0).clamp(4.0, (self.w - w - 24.0).max(4.0)), if r.y > h + 24.0 { r.y - h - 18.0 } else { r.bottom() + 6.0 }, w + 20.0, h + 12.0);
        let (bg, ink) = (self.look.ink, self.look.pan);
        self.block(b, SMALL, bg, 255);
        self.write(t, st, ink, b.x + 10.0, b.y + 6.0, w + 1.0);
    }

    // ---- ready-made widgets ----

    /// Text in the column, also for screen readers.
    pub fn text(&mut self, t: &str, st: Style, c: Rgb) {
        let h = self.measure(t, st, self.at.w).h as f32 / self.s;
        let r = self.take(h);
        self.write(t, st, c, r.x, r.y, r.w);
        self.say(&format!("text/{:x}", hash(t)), r, Node::new(Role::Text, t));
    }
    pub fn heading(&mut self, t: &str) {
        let st = Style::new(17.0).bold();
        let h = self.measure(t, st, self.at.w).h as f32 / self.s;
        let r = self.take(h);
        self.write(t, st, self.look.ink, r.x, r.y, r.w);
        self.say(&format!("heading/{t}"), r, Node::new(Role::Heading, t));
    }
    /// A title in letters of dots.
    /// One line in the big letters, or in ordinary bold ones when they don't know all of it. Returns its width.
    pub fn headline(&mut self, t: &str, x: f32, y: f32, room: f32) -> f32 {
        if dots::knows(t) && dots::width(t) as f32 * self.d() <= room {
            return self.dots(t, x, y, 1, self.look.ink);
        }
        let st = Style::new(22.0).bold().one_line();
        self.write(t, st, self.look.ink, x, y - 4.0, room);
        self.wide(t, st).min(room)
    }
    pub fn title(&mut self, t: &str) {
        let r = self.take(9.0 * self.d());
        if dots::knows(t) && dots::width(t) as f32 * self.d() <= r.w {
            self.dots(t, r.x, r.y, 1, self.look.ink);
        } else {
            self.write(t, Style::new(22.0).bold().one_line(), self.look.ink, r.x, r.y - 4.0, r.w);
        }
        self.say(&format!("title/{t}"), r, Node::new(Role::Heading, t));
    }
    pub fn button_in(&mut self, id: &str, r: Rect, label: &str, icon: Option<&Sprite>, kind: Kind) -> bool {
        let mut t = self.touch(id, r, Node::new(Role::Button, label));
        // Many people double-click everything. The second half must not undo the first, as with Connect and Stop in one place.
        // Buttons that are only a sign may be pressed quickly, for example to skip three songs.
        if let (true, Input::Up, false, Some((x, y))) = (t.clicked, &self.input, label.is_empty(), self.mem.pointer) {
            let twice = self.mem.pressed.is_some_and(|(at, a, b)| self.now - at < 0.45 && (a - x).abs() < 6.0 && (b - y).abs() < 6.0);
            self.mem.pressed = (!twice).then_some((self.now, x, y));
            t.clicked = !twice;
        }
        let warm = self.ease(&format!("{id}/warm"), if t.hover { 1.0 } else { 0.0 }, 0.12);
        let l = self.look;
        let (bg, ink) = match kind {
            Kind::Main => (Some(l.btn.mix(l.hot, 0.18 * warm)), l.btn_ink),
            Kind::Quiet => (Some(l.air.mix(l.lift, 0.55 + 0.45 * warm)), l.ink),
            Kind::Plain => ((warm > 0.01).then(|| l.pan.mix(l.air, warm)), l.soft.mix(l.ink, warm)),
        };
        let d = self.d();
        let push = if t.down && t.hover { d } else { 0.0 };
        let b = Rect { y: r.y + push, ..r };
        if let Some(bg) = bg {
            let bg = self.faded(bg);
            self.block(b, SMALL, bg, 255);
            if kind != Kind::Plain && push == 0.0 {
                // A darker row of dots at the bottom: it looks like something you can press.
                self.block(Rect::new(b.x + d, b.bottom() - d, b.w - 2.0 * d, d), &[], bg.shade(-0.18), 255);
            }
        }
        let st = Style { weight: text::Weight::Medium, ..Style::new(if r.h >= 44.0 { 16.0 } else { 14.5 }) }.one_line();
        let pic = icon.map_or(0.0, |i| i.w as f32 * self.fine() + if label.is_empty() { 0.0 } else { 8.0 });
        let w = self.wide(label, st).min(r.w - pic - 12.0).max(0.0);
        let x = b.x + (b.w - w - pic) / 2.0;
        if let Some(i) = icon {
            self.sign(i, Rect::new(x, b.y, i.w as f32 * self.fine(), b.h), ink);
        }
        self.write_mid(label, st, ink, Rect::new(x + pic, b.y, w + 1.0, b.h));
        self.ring(r, t);
        t.clicked
    }
    /// A button in the column, as wide as its text.
    pub fn button(&mut self, id: &str, label: &str, kind: Kind) -> bool {
        let w = (self.wide(label, Style::new(14.5).medium()) + 34.0).min(self.at.w);
        let r = self.take(38.0);
        self.button_in(id, Rect { w, ..r }, label, None, kind)
    }
    /// Several small buttons next to each other. Returns the one that was clicked.
    pub fn buttons(&mut self, all: &[(&str, &str, Kind)]) -> Option<usize> {
        let (mut x, mut y, mut hit) = (self.at.x, self.at.y, None);
        for (i, (id, label, kind)) in all.iter().enumerate() {
            let w = (self.wide(label, Style::new(14.5).medium()) + 34.0).min(self.at.w);
            if x > self.at.x && x + w > self.at.x + self.at.w {
                (x, y) = (self.at.x, y + 46.0);
            }
            if self.button_in(id, Rect::new(x, y, w, 38.0), label, None, *kind) {
                hit = Some(i);
            }
            x += w + 8.0;
        }
        self.at.y = y + 38.0;
        hit
    }
    fn words(&mut self, label: &str, hint: &str, w: f32) -> f32 {
        let (x, y) = (self.at.x, self.at.y);
        let mut h = self.write(label, Style::new(15.0).medium(), self.look.ink, x, y, w);
        if !hint.is_empty() {
            h += self.write(hint, Style::new(13.5), self.look.soft, x, y + h + 1.0, w) + 1.0;
        }
        h
    }
    /// A switch with a label and a sentence. Returns the new value when it was clicked.
    pub fn switch(&mut self, id: &str, label: &str, hint: &str, on: bool) -> Option<bool> {
        let d = self.d();
        let (w, h) = (16.0 * d, 9.0 * d);
        let top = self.at;
        let th = self.words(label, hint, top.w - w - 20.0);
        let r = Rect::new(top.x, top.y, top.w, th.max(h));
        let t = self.touch(id, r, Node::new(Role::Switch, label).hint(hint).on(on));
        let k = self.ease(&format!("{id}/k"), if on { 1.0 } else { 0.0 }, 0.16);
        let b = Rect::new(top.x + top.w - w, top.y + ((th.min(24.0) - h) / 2.0).max(0.0), w, h);
        let l = self.look;
        let bg = self.faded(l.lift.mix(l.acc, k));
        self.block(b, ROUND, bg, 255);
        let knob = self.faded(l.white);
        let x = b.x + d + ((w - 9.0 * d) * k / d).round() * d;
        self.block(Rect::new(x, b.y + d, 7.0 * d, 7.0 * d), SMALL, knob, 255);
        let shade = self.faded(l.white_shade);
        self.block(Rect::new(x + d, b.y + 7.0 * d, 5.0 * d, d), &[], shade, 255);
        self.ring(b, t);
        self.at.y = r.bottom();
        t.clicked.then_some(!on)
    }
    /// A slider. Returns the new value while it moves.
    pub fn slider_in(&mut self, id: &str, r: Rect, name: &str, said: &str, v: f32, (lo, hi, step): (f32, f32, f32)) -> Option<f32> {
        let t = self.touch(id, r, Node::new(Role::Slider, name).value(said).number(v, lo, hi, step));
        let d = self.d();
        let knob = 5.0 * d;
        // Only a person changes a value. One that lies between two steps or outside of the range stays as it is until then, and a
        // single step from out there doesn't jump to the edge.
        let touched = t.drag.is_some() || t.wish.is_some() || t.steps != 0 || t.pages != 0 || t.wheel != 0.0;
        let (low, high) = if t.drag.is_some() || t.wish.is_some() { (lo, hi) } else { (lo.min(v), hi.max(v)) };
        let mut n = v;
        if let Some((x, _)) = t.drag {
            n = lo + ((x - knob / 2.0) / (r.w - knob)).clamp(0.0, 1.0) * (hi - lo);
        }
        n += (t.steps as f32 + t.wheel) * step + t.pages as f32 * step * 5.0;
        if let Some(w) = t.wish {
            n = w;
        }
        n = ((n / step).round() * step).clamp(low, high);
        let part = ((n - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
        let l = self.look;
        let y = r.y + r.h / 2.0;
        let (track, fill) = (self.faded(l.lift), self.faded(l.acc));
        self.block(Rect::new(r.x, y - d, r.w, 2.0 * d), &[], track, 255);
        let x = r.x + part * (r.w - knob);
        self.block(Rect::new(r.x, y - d, x - r.x + knob / 2.0, 2.0 * d), &[], fill, 255);
        let k = self.faded(l.white);
        let b = Rect::new(x, y - 3.5 * d, knob, 7.0 * d);
        self.block(b, SMALL, fill, 255);
        self.block(b.shrink(d, d), &[], if t.down { l.white_shade } else { k }, 255);
        self.ring(b, t);
        (touched && (n - v).abs() > step * 0.01).then_some(n)
    }
    /// A slider with a label on the left and its value on the right.
    pub fn slider(&mut self, id: &str, label: &str, hint: &str, said: &str, v: f32, range: (f32, f32, f32)) -> Option<f32> {
        let top = self.at;
        let w = self.wide(said, Style::new(15.0).digits());
        let h = self.words(label, hint, top.w - w - 16.0);
        self.write(said, Style::new(15.0).medium().digits().right().one_line(), self.look.ink, top.x + top.w - w - 4.0, top.y, w + 4.0);
        self.at.y = top.y + h + 4.0;
        let r = self.take(28.0);
        self.slider_in(id, r, label, said, v, range)
    }
    /// Pick one of a few. Returns the new one when it was clicked.
    pub fn choice(&mut self, id: &str, label: &str, hint: &str, all: &[&str], now: usize) -> Option<usize> {
        if !label.is_empty() {
            let h = self.words(label, hint, self.at.w);
            self.at.y += h + 8.0;
        }
        let st = Style::new(14.0).medium().one_line();
        let want: Vec<f32> = all.iter().map(|t| self.wide(t, st) + 24.0).collect();
        // As many in a row as fit, all rows filled evenly.
        let mut rows: Vec<(usize, usize)> = vec![];
        let (mut from, mut sum) = (0, 0.0);
        for (i, w) in want.iter().enumerate() {
            if sum + w > self.at.w && i > from {
                rows.push((from, i));
                (from, sum) = (i, 0.0);
            }
            sum += w;
        }
        rows.push((from, all.len()));
        let mut hit = None;
        let l = self.look;
        for (a, b) in rows {
            let r = self.take(36.0);
            let extra = ((r.w - want[a..b].iter().sum::<f32>()) / (b - a) as f32).min(48.0);
            let whole: f32 = want[a..b].iter().sum::<f32>() + extra * (b - a) as f32;
            let bg = self.faded(l.lift);
            self.block(Rect { w: whole, ..r }, SMALL, bg, 255);
            let mut x = r.x;
            for i in a..b {
                let w = want[i] + extra;
                let c = Rect::new(x, r.y, w, r.h);
                let key = format!("{id}/{i}");
                let t = self.touch(&key, c, Node::new(Role::Radio, all[i]).hint(label).on(i == now));
                let on = self.ease(&format!("{key}/on"), if i == now { 1.0 } else { 0.0 }, 0.14);
                if on > 0.01 {
                    let f = self.faded(l.btn);
                    let d = self.d();
                    self.block(c.shrink(d, d), SMALL, f, (on * 255.0) as u32);
                }
                let ink = if i == now { l.btn_ink } else if t.hover { l.ink } else { l.soft.mix(l.ink, 0.4) };
                self.write_mid(all[i], st.center(), ink, c);
                self.ring(c, t);
                if t.clicked && i != now {
                    hit = Some(i);
                }
                if t.steps != 0 {
                    let n = (now as i32 + t.steps).rem_euclid(all.len() as i32) as usize;
                    self.mem.focus = Some(format!("{id}/{n}"));
                    hit = Some(n);
                }
                x += w;
            }
            self.at.y += 4.0;
        }
        self.at.y -= 4.0;
        hit
    }
    /// Pick one of many (outputs, microphones): shows the current one and folds open.
    pub fn pick(&mut self, id: &str, label: &str, hint: &str, all: &[String], now: Option<usize>) -> Option<usize> {
        if !label.is_empty() {
            let h = self.words(label, hint, self.at.w);
            self.at.y += h + 8.0;
        }
        let l = self.look;
        let open = self.mem.open.get(id).copied().unwrap_or(false);
        let r = self.take(38.0);
        let text = now.and_then(|n| all.get(n)).map_or("-", |s| s.as_str());
        let t = self.touch(id, r, Node::new(Role::Button, if label.is_empty() { text } else { label }).value(text).hint(if open { base::t!("open") } else { base::t!("closed") }));
        let bg = self.faded(if t.hover { l.lift.shade(-0.05) } else { l.lift });
        self.block(r, SMALL, bg, 255);
        self.write_mid(text, Style::new(14.5).medium().one_line(), l.ink, Rect::new(r.x + 14.0, r.y, r.w - 50.0, r.h));
        self.sign(if open { &crate::signs::UP } else { &crate::signs::DOWN }, Rect::new(r.right() - 38.0, r.y, 38.0, r.h), l.ink);
        self.ring(r, t);
        let mut hit = None;
        if t.clicked {
            self.mem.open.insert(id.into(), !open);
            self.redo = true;
        }
        if open {
            for (i, name) in all.iter().enumerate() {
                let c = self.take(34.0);
                let key = format!("{id}/{i}");
                let t = self.touch(&key, c, Node::new(Role::Radio, name.as_str()).on(Some(i) == now));
                if t.hover {
                    let bg = self.faded(l.lift);
                    self.block(c, SMALL, bg, 255);
                }
                if Some(i) == now {
                    self.sign(&crate::signs::CHECK, Rect::new(c.x + 6.0, c.y, 24.0, c.h), l.ink);
                }
                self.write_mid(name, Style::new(14.5).one_line(), l.ink, Rect::new(c.x + 38.0, c.y, c.w - 48.0, c.h));
                self.ring(c, t);
                if t.clicked {
                    hit = Some(i);
                    self.mem.open.insert(id.into(), false);
                    self.redo = true;
                }
            }
        }
        hit
    }
    /// A line of text to type into. Returns the new text while the person types, and `true` when they pressed Enter.
    pub fn edit(&mut self, id: &str, name: &str, empty: &str, v: &str, most: usize) -> (Option<String>, bool) {
        let l = self.look;
        let r = self.take(38.0);
        let t = self.touch(id, r, Node::new(Role::Edit, name).value(v));
        let mut e = self.mem.edits.get(id).cloned().unwrap_or(Edit { caret: v.chars().count(), from: v.chars().count(), shift: 0.0 });
        let mut s: Vec<char> = v.chars().collect();
        (e.caret, e.from) = (e.caret.min(s.len()), e.from.min(s.len()));
        let st = Style::new(15.0).one_line();
        let inner = Rect::new(r.x + 12.0, r.y, r.w - 24.0, r.h);
        let upto = |ui: &Self, s: &[char], n: usize| {
            // A space at the end has no width of its own, so something is put behind it.
            let t: String = s[..n].iter().chain(&['.']).collect();
            ui.wide(&t, st) - ui.wide(".", st)
        };
        if let Some((x, _)) = t.drag {
            let x = x - 12.0 + e.shift;
            let i = (0..=s.len()).min_by(|a, b| (upto(self, &s, *a) - x).abs().total_cmp(&(upto(self, &s, *b) - x).abs())).unwrap_or(0);
            e.caret = i;
            if self.input == Input::Down {
                e.from = i;
            }
        }
        let (mut changed, mut done) = (false, false);
        if t.focus {
            let (a, b) = (e.caret.min(e.from), e.caret.max(e.from));
            let put = |s: &mut Vec<char>, e: &mut Edit, t: &str| {
                let n: Vec<char> = t.chars().filter(|c| !c.is_control()).take(most.saturating_sub(s.len() - (b - a))).collect();
                let k = n.len();
                s.splice(a..b, n);
                (e.caret, e.from) = (a + k, a + k);
            };
            let go = |e: &mut Edit, to: usize, select: bool| {
                e.caret = to;
                if !select {
                    e.from = to;
                }
            };
            match self.input.clone() {
                Input::Text(t) => {
                    put(&mut s, &mut e, &t);
                    changed = true;
                }
                Input::Key(k) => match k {
                    Key::Back | Key::Delete => {
                        if a == b {
                            if k == Key::Back && a > 0 {
                                s.remove(a - 1);
                                go(&mut e, a - 1, false);
                            } else if k == Key::Delete && a < s.len() {
                                s.remove(a);
                            }
                        } else {
                            put(&mut s, &mut e, "");
                        }
                        changed = true;
                    }
                    Key::Left => go(&mut e, if a == b { a.saturating_sub(1) } else { a }, false),
                    Key::Right => go(&mut e, if a == b { (b + 1).min(s.len()) } else { b }, false),
                    Key::SelLeft => { let to = e.caret.saturating_sub(1); go(&mut e, to, true) }
                    Key::SelRight => { let to = (e.caret + 1).min(s.len()); go(&mut e, to, true) }
                    Key::Home => go(&mut e, 0, false),
                    Key::End => go(&mut e, s.len(), false),
                    Key::SelHome => go(&mut e, 0, true),
                    Key::SelEnd => go(&mut e, s.len(), true),
                    Key::All => (e.from, e.caret) = (0, s.len()),
                    Key::Copy | Key::Cut if a < b => {
                        self.clipboard.set(&s[a..b].iter().collect::<String>());
                        if k == Key::Cut {
                            put(&mut s, &mut e, "");
                            changed = true;
                        }
                    }
                    Key::Paste => {
                        if let Some(t) = self.clipboard.get() {
                            put(&mut s, &mut e, t.trim());
                            changed = true;
                        }
                    }
                    Key::Enter => done = true,
                    _ => {}
                },
                _ => {}
            }
            self.later(0.5);
        }
        let caret = upto(self, &s, e.caret);
        e.shift = e.shift.clamp((caret - inner.w + 2.0).max(0.0), caret.max(0.0));
        let bg = self.faded(l.white);
        self.block(r, SMALL, if l.night { l.lift } else { bg }, 255);
        if t.focus {
            self.outline(r, SMALL, l.ink);
        }
        let p = self.px(inner);
        let old = self.c.clip(p);
        if t.focus && e.caret != e.from {
            let (a, b) = (upto(self, &s, e.caret.min(e.from)), upto(self, &s, e.caret.max(e.from)));
            self.block(Rect::new(inner.x + a - e.shift, r.y + 8.0, b - a, r.h - 16.0), &[], l.acc, 70);
        }
        let shown: String = s.iter().collect();
        if shown.is_empty() {
            self.write_mid(empty, st, l.soft, inner);
        } else {
            let h = self.measure(&shown, st, 0.0).h as f32 / self.s;
            self.write(&shown, st, l.ink, inner.x - e.shift, r.y + (r.h - h) / 2.0, 0.0);
        }
        if t.focus && (self.now * 2.0) as i64 % 2 == 0 {
            self.block(Rect::new(inner.x + caret - e.shift, r.y + 9.0, 2.0, r.h - 18.0), &[], l.ink, 255);
        }
        self.c.unclip(old);
        self.mem.edits.insert(id.into(), e);
        (changed.then_some(shown), done)
    }
    /// A thin line between two things.
    pub fn line(&mut self) {
        let r = self.take(self.d());
        self.block(r, &[], self.look.line, 255);
    }
}
