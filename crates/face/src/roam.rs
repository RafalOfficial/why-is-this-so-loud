//! The animal anywhere on any screen. Near the taskbar it stands on that, everywhere else it sits on a small carpet. Above it is the
//! limit with two small buttons, below it the batteries. A click opens the panel: there it's at home until that closes.
use crate::{
    land,
    panel::percent,
    pet::{HIGH, WIDE},
    pets::{self, Doing, Pose},
    play::{Eyes, Swing, another},
    scene::Scene,
};
use base::{
    Hub,
    hub::*,
    loud::*,
    pods::{Battery, Part},
    settings::{Look as Looks, Perch},
    t,
};
use kit::{
    window::{self, Next, Screen},
    *,
};
use std::{cell::Cell, f32::consts::PI, rc::Rc, sync::LazyLock};
use windows::Win32::Foundation::RECT;

// Lengths are in units, places on the desktop in pixels.

/// A hand may tremble this much, and it's still a click.
const TREMBLE: f32 = 5.0;
/// Let go this close above the taskbar, he lands on it.
const SNAP: f32 = 42.0;
/// With the mouse this close everything is there. Whoever only passes by doesn't wake it, and when it leaves it stays for a moment.
const NEAR: f32 = 28.0;
const WAITS: f32 = 0.2;
const STAYS: f32 = 0.7;
/// His carpet, in fine dots, and how much of it is below his feet. It comes out from under him, from a smaller piece.
const RUG: i32 = 60;
const RUG_ROLLED: i32 = 44;
const RUG_BELOW: i32 = 11;
/// Let go closer to the panel than this, in units, he goes back into it: a slip of the hand doesn't put him outside for good.
const SLIP: f32 = 40.0;
/// Units per second, every second.
const FALLS: f32 = 1700.0;
/// He is what counts here. So the plates are small, close to him, and hardly wider than his carpet. This high is the one with only the
/// limit, the one that says everything, and the one with the batteries, and so wide is a button.
const ONE: f32 = 18.0;
const TWO: f32 = 32.0;
const PODS: f32 = 20.0;
const SIDE: f32 = 22.0;
const GAP: f32 = 4.0;
/// The limit, and everything else.
const BIG: Style = Style::new(13.0).medium().one_line().digits();
const SMALLER: Style = Style::new(11.5).medium().one_line().digits();
/// Around the words of a plate, between a sign and its number, and to the next one.
const EDGE: f32 = 8.0;
const CLOSE: f32 = 2.0;
const NEXT: f32 = 6.0;
/// The batteries of headphones that have just arrived are there for so many seconds.
const HELLO: f64 = 8.0;
/// At this many percent or less a battery is seen without anybody asking.
const LOW: u8 = 20;
/// The battery next to him on the taskbar is as big as the one that stands there alone.
const PILL: f32 = 26.0;
const BESIDE: Style = Style::new(13.0).medium().one_line().digits();
/// The corners of a plate, in fine dots.
const ROUND: &[i32] = &[2, 1];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    /// He is where the person has put him.
    Rests,
    Held,
    /// So fast.
    Falls(f32),
    /// Up to his place: from where, since when.
    Jumps((f32, f32), f32),
    Lands(f32),
    Habit(u8, f32),
}

/// What somebody can do with the mouse here.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Over {
    Him,
    Quieter,
    Louder,
}

/// Where his feet belong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub foot: (f32, f32),
    /// On the taskbar, or on the lower edge of a screen that has none. Otherwise on his carpet.
    pub stands: bool,
    pub screen: usize,
}

/// Where everything is, seen from his feet.
#[derive(Clone, Debug, Default, PartialEq)]
struct Plan {
    scale: f32,
    /// The corner of the window, and its size.
    from: (f32, f32),
    size: (f32, f32),
    him: Rect,
    /// The plate with only the limit, and what it grows into.
    small: Rect,
    limit: Rect,
    quieter: Rect,
    louder: Rect,
    /// All batteries, and only those that are nearly empty.
    pods: Rect,
    low: Rect,
    /// The numbers next to him on the taskbar, when they are always there.
    pill: Rect,
}

/// The words around him.
#[derive(Clone, Debug, Default, PartialEq)]
struct Words {
    /// "72 dB", and "max 72 dB" as soon as there is room for it.
    short: String,
    limit: String,
    now: Option<String>,
    /// Something plays, so there will be a second line in a moment.
    plays: bool,
    /// The limit can be moved: what it is, the lowest and the highest one.
    number: Option<(f32, f32, f32)>,
    pods: Vec<Charge>,
}
/// One of the batteries.
#[derive(Clone, Debug, PartialEq)]
struct Charge {
    part: Part,
    battery: Battery,
    text: String,
    /// Not heard for a while: as in the panel it's paler then.
    old: bool,
}

/// Him and what flies around him.
#[derive(Clone, Debug, Default, PartialEq)]
struct Pic {
    s: Sprite,
    /// The column and the row of his feet.
    mid: i32,
    foot: i32,
}

/// How much of everything around him is there, each from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shows {
    /// The plate with the limit, how far it has grown, how much of its second line there is, and of the buttons next to it.
    limit: f32,
    full: f32,
    two: f32,
    hands: f32,
    /// The one with the batteries, and how far it has grown from the empty ones to all of them.
    power: f32,
    all: f32,
}
impl Shows {
    fn step(&mut self, to: Shows, dt: f32, still: bool) {
        let go = |v: &mut f32, to: f32| *v = if still { to } else { *v + (to - *v).clamp(-dt / 0.14, dt / 0.14) };
        go(&mut self.limit, to.limit);
        go(&mut self.full, to.full);
        go(&mut self.two, to.two);
        go(&mut self.hands, to.hands);
        go(&mut self.power, to.power);
        go(&mut self.all, to.all);
    }
}

/// Where a plate above him belongs, in fine dots from his feet: over the middle of his head, and how high he reaches, sitting and asleep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Head {
    mid: i32,
    top: i32,
    lies: i32,
}
impl Head {
    fn of() -> Head {
        let look = |doing, mood| {
            let d = pets::draw(&Pose { doing, mood, ..Default::default() });
            let (_, top, ..) = used(&d.pic).unwrap_or_default();
            let pic = &d.pic;
            let row = |y: i32| (0..pic.w).filter(move |x| pic.at(*x, y) != 0);
            // Between his ears, or in the middle of a round head.
            let all: Vec<i32> = (top..top + 8).flat_map(row).collect();
            let (a, b) = (all.iter().min().copied().unwrap_or(d.mid), all.iter().max().copied().unwrap_or(d.mid));
            ((a + b + 1) / 2 - d.mid, d.foot - top)
        };
        let (mid, top) = look(Doing::Sit, crate::fox::Mood::Happy);
        Head { mid, top, lies: look(Doing::Sleep(60.0), crate::fox::Mood::Asleep).1 }
    }
}

/// Everything that can be seen. As long as it stays the same nobody has to draw it again.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    corner: (i32, i32),
    plan: Plan,
    words: Words,
    pic: Pic,
    /// The carpet, and how far it is below or above its place right now.
    rug: Option<Rc<Sprite>>,
    bob: i32,
    shows: Shows,
    over: Option<Over>,
    night: bool,
}

pub struct Roam {
    hub: Rc<dyn Hub>,
    scene: Scene,
    does: Does,
    last: Option<f64>,
    now: f64,
    mouse: (f32, f32),
    foot: (f32, f32),
    /// How far away from the hand he still is after he was picked up.
    slack: (f32, f32),
    swing: Swing,
    swings: f32,
    eyes: Eyes,
    /// Where the button went down on him.
    press: Option<(f32, f32)>,
    /// He comes out of the panel in a hand: the window that gets the mouse isn't this one yet.
    waits: bool,
    from_panel: Option<bool>,
    /// He is back in the panel, and this window only fades away.
    gone: bool,
    /// When he was clicked last: a double click is one click.
    tapped: f64,
    lingers: bool,
    /// Seconds the mouse has been near, and seconds until it counts as gone.
    nears: f32,
    close: f32,
    shows: Shows,
    /// Where his head is, for the one who was asked last, and how high it is right now, in fine dots.
    head: Option<((pets::Who, bool), Head)>,
    high: f32,
    rug: f32,
    /// A button of the plate is held: which way, and when it counts again.
    holds: Option<(i32, f64)>,
    /// The limit somebody has just asked for, until the view has it, too.
    asked: Option<(f32, f64)>,
    level: Level,
    room: Room,
    /// The last carpet, how wide it was, when that was, and in which light.
    kept: Option<((i32, i32, bool), Rc<Sprite>)>,
    stroke: f32,
    wander: f32,
    habit: Option<u8>,
    seen: Seen,
    pause: f32,
}

thread_local! {
    static OFF: Cell<bool> = const { Cell::new(base::held::ANYWHERE) };
    /// He is in a hand that has pulled him out of the panel.
    static CARRIED: Cell<bool> = const { Cell::new(false) };
    /// He was brought back into the panel, and let go there, in its units.
    static BACK: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
    /// Until when he stays where somebody has clicked him.
    static LINGERS: Cell<f64> = const { Cell::new(f64::MIN) };
    /// The headphones that are connected, and since when he knows their batteries. `None` = nobody has looked yet.
    static GUEST: Cell<Option<(Option<u64>, Option<f64>)>> = const { Cell::new(None) };
}
/// Headphones have just arrived: their batteries are worth a look, also without the mouse. Not for those that were there before him.
fn hello(hub: &dyn Hub, known: bool) -> bool {
    let now = hub.sound().headsets.iter().find(|h| h.connected).map(|h| h.address);
    let since = match GUEST.get() {
        None => Some(f64::MIN),
        // Their batteries are heard some seconds after they are connected.
        Some((who, since)) => since.filter(|_| who == now).or(known.then(clock)),
    };
    GUEST.set(Some((now, since)));
    since.is_some_and(|t| clock() - t < HELLO)
}
/// He was clicked, and the panel is open already. But he looks like something for a double click: until its second half can't come any
/// more he stays where he is and catches it. Otherwise it would hit whatever is below him. Where the panel lies over him, the panel
/// doesn't hear it. Nothing changes its order for this: while the panel gets the keyboard, Windows can take two seconds for that.
pub fn lingers() -> bool {
    clock() < LINGERS.get()
}
/// All of this is held back, and he only stands on the taskbar: see [`base::held::ANYWHERE`].
pub fn off() -> bool {
    OFF.get()
}
/// For tests: held back from now on, or not.
pub fn hold_back(yes: bool) {
    OFF.set(yes);
}
/// The panel has to do without him right now: he hangs from the mouse outside of it.
pub fn carried() -> bool {
    CARRIED.get()
}
/// Where he comes back into the panel, once, and as soon as the window he hung in is gone.
pub fn back() -> Option<(f32, f32)> {
    if carried() { None } else { BACK.take() }
}

/// How big he is, sitting.
fn body(scale: f32) -> (f32, f32) {
    let (w, h) = pets::size(pets::chosen().0);
    (w as f32 * fine(scale), h as f32 * fine(scale))
}
/// How far he and his carpet reach to the left and to the right of his feet, in units: his tail is always on the same side.
pub fn reach(scale: f32) -> (f32, f32) {
    let left = if pets::chosen().0 == pets::Who::Fox { 40.0 } else { 30.0 };
    (left * fine(scale), 30.0 * fine(scale))
}
/// A fine dot in units, and an ordinary one. As in [`Ui`], for a window that isn't drawn yet.
fn fine(scale: f32) -> f32 {
    (2.0 * scale).round().max(1.0) / scale
}
fn dot(scale: f32) -> f32 {
    (3.0 * scale).round().max(1.0) / scale
}

/// The screen with this point, or the closest one.
fn on(all: &[Screen], p: (f32, f32)) -> usize {
    let far = |s: &Screen| {
        let d = |v: f32, lo: i32, hi: i32| (lo as f32 - v).max(v - hi as f32 + 1.0).max(0.0);
        d(p.0, s.all.left, s.all.right).hypot(d(p.1, s.all.top, s.all.bottom))
    };
    (0..all.len()).min_by(|a, b| far(&all[*a]).total_cmp(&far(&all[*b]))).unwrap_or(0)
}

/// Where he belongs on these screens. When his own one is gone, that's the taskbar of the main one until it comes back.
pub fn seat(l: &Looks, all: &[Screen]) -> Option<Seat> {
    let own = l.fox_at.as_ref().and_then(|p| all.iter().position(|s| s.id == p.screen).map(|i| (i, p)));
    let i = own.map(|o| o.0).or_else(|| all.iter().position(|s| s.main)).or_else(|| (!all.is_empty()).then_some(0))?;
    let (s, k) = (&all[i], all[i].scale);
    let (bh, sides) = (body(k).1, reach(k));
    let (left, right) = (s.free.left as f32 + sides.0 * k, s.free.right as f32 - sides.1 * k);
    let x = match own {
        Some((_, p)) => s.all.left as f32 + p.x * (s.all.right - s.all.left) as f32,
        // As he stands there without being carried anywhere else: his old window is a part of the way.
        None => {
            let room = WIDE as f32 * fine(k) * k;
            s.free.left as f32 + room / 2.0 + l.fox_stands * ((s.free.right - s.free.left) as f32 - room).max(0.0)
        }
    };
    let stands = own.is_none_or(|o| o.1.y >= 1.0);
    let floor = s.free.bottom as f32;
    let y = if stands { floor } else { (s.all.top as f32 + own.unwrap().1.y * (s.all.bottom - s.all.top) as f32).min(floor - SNAP * k).max(s.free.top as f32 + (bh + 4.0) * k) };
    Some(Seat { foot: (x.min(right).max(left), y), stands, screen: i })
}
/// Where in the panel he falls from, in its units, when a hand lets him go here. `None` = that is far enough outside. On the taskbar he
/// always is, also right below the panel: that's where he belongs.
fn into_panel(hand: (f32, f32), panel: &RECT, k: f32, all: &[Screen]) -> Option<(f32, f32)> {
    let f = all.get(on(all, hand))?.free;
    if !(f.left as f32..f.right as f32).contains(&hand.0) || !(f.top as f32..f.bottom as f32).contains(&hand.1) {
        return None;
    }
    let one = |v: f32, lo: i32, hi: i32| {
        let (at, long) = ((v - lo as f32) / k, (hi - lo) as f32 / k);
        (-SLIP..long + SLIP).contains(&at).then(|| at.min(long - 24.0).max(24.0))
    };
    Some((one(hand.0, panel.left, panel.right)?, one(hand.1, panel.top, panel.bottom)?))
}
/// The place for the settings when a hand lets him go, and his feet are here.
fn perch(hand: (f32, f32), foot: (f32, f32), all: &[Screen]) -> Option<Perch> {
    let s = all.get(on(all, hand))?;
    let part = |v: f32, lo: i32, hi: i32| ((v - lo as f32) / (hi - lo).max(1) as f32).clamp(0.0, 1.0);
    let lands = foot.1 > s.free.bottom as f32 - SNAP * s.scale;
    Some(Perch { screen: s.id.clone(), x: part(foot.0, s.all.left, s.all.right), y: if lands { 1.0 } else { part(foot.1, s.all.top, s.all.bottom).min(0.999) } })
}

/// The batteries of the pair that is connected: left, right, case, or the only one.
fn batteries(hub: &dyn Hub) -> Vec<(Part, Battery)> {
    let sound = hub.sound();
    let Some(h) = sound.headsets.iter().find(|h| h.connected) else { return vec![] };
    let pods = hub.pods();
    let heard: Vec<_> = pods
        .pairs
        .iter()
        .filter(|p| p.address == h.address)
        .flat_map(|p| [(Part::Left, p.left), (Part::Right, p.right), (Part::Case, p.case), (Part::Whole, p.whole)])
        .filter_map(|(k, b)| b.map(|b| (k, b)))
        .collect();
    if !heard.is_empty() {
        return heard;
    }
    // Other makers: Windows knows one number.
    h.battery.map(|percent| (Part::Whole, Battery { percent, charging: false, at: std::time::SystemTime::now(), exact: true })).into_iter().collect()
}

/// What comes through right now. The levels are only made new while somebody watches them, and that costs more than he may:
/// so he has a short look once a second.
#[derive(Debug, Default)]
struct Level {
    power: f32,
    db: Option<f32>,
    looked: f64,
    watches: Option<f64>,
    /// When something played last: between two songs the number stays.
    heard: f64,
}
impl Level {
    fn step(&mut self, hub: &dyn Hub, v: &LoudView, now: f64, wanted: bool) {
        let loudest = || v.programs.iter().filter(|p| p.playing && p.elsewhere.is_none()).map(|p| p.live).fold(f32::MIN, f32::max);
        let plays = loudest() > f32::MIN;
        if plays {
            self.heard = now;
        }
        if !wanted || !plays {
            (self.power, self.looked) = (0.0, f64::MIN);
            self.db = self.db.filter(|_| wanted && now - self.heard < 3.0);
            return self.stop(hub);
        }
        if self.watches.is_none() && now - self.looked >= 1.0 {
            self.watches = Some(now);
            if !others() {
                hub.send(Cmd::Loud(LoudCmd::Watch(true)));
            }
        } else if self.watches.is_some_and(|t| now - t >= 0.07) {
            self.stop(hub);
            self.looked = now;
            let power = 10f32.powf(loudest().max(0.0) / 10.0);
            self.power += (power - self.power) * if self.power == 0.0 { 1.0 } else { 0.4 };
            let db = 10.0 * self.power.max(1.0).log10();
            // What lands on the limit swings around it by a decibel or two.
            let limit = v.output.as_ref().and_then(|o| o.limit).filter(|l| db > *l && db < *l + 2.5);
            self.db = (db > 20.0).then_some(limit.unwrap_or(db));
        }
    }
    fn stop(&mut self, hub: &dyn Hub) {
        if self.watches.take().is_some() && !others() {
            hub.send(Cmd::Loud(LoudCmd::Watch(false)));
        }
    }
}
/// How much room his picture needs. That's a dot more or less with every nod, and a window that follows it jumps all the time. So it grows at
/// once, and gets smaller when he has needed less for some seconds.
#[derive(Default)]
struct Room {
    now: Option<Rect>,
    before: Option<Rect>,
    since: f64,
}
impl Room {
    fn needs(&mut self, r: Rect, now: f64) -> Rect {
        if now - self.since > 3.0 {
            (self.before, self.now, self.since) = (self.now, None, now);
        }
        let both = |a: Rect, b: Rect| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
        };
        let all = self.now.map_or(r, |a| both(a, r));
        self.now = Some(all);
        self.before.map_or(all, |b| both(b, all))
    }
}
/// The panel and the settings watch the levels as long as they are open.
fn others() -> bool {
    window::find("panel").is_some() || window::find("settings").is_some()
}

impl Roam {
    pub fn new(hub: Rc<dyn Hub>) -> Roam {
        let mut scene = Scene::default();
        scene.alone = true;
        Roam {
            hub,
            scene,
            does: Does::Rests,
            last: None,
            now: 0.0,
            mouse: (f32::MIN, f32::MIN),
            foot: (0.0, 0.0),
            slack: (0.0, 0.0),
            swing: Swing::default(),
            swings: 0.0,
            eyes: Eyes::default(),
            press: None,
            waits: false,
            from_panel: None,
            gone: false,
            tapped: -9.0,
            lingers: false,
            nears: 0.0,
            close: 0.0,
            shows: Shows::default(),
            head: None,
            high: 0.0,
            rug: 1.0,
            holds: None,
            asked: None,
            level: Level { looked: f64::MIN, ..Default::default() },
            room: Room::default(),
            kept: None,
            stroke: 0.0,
            wander: 60.0,
            habit: None,
            seen: Seen::default(),
            pause: 0.0,
        }
    }
    /// In the hand that has pulled him out of the panel. `was_out` = he belonged on the screen before that, too.
    fn in_hand(hub: Rc<dyn Hub>, was_out: bool) -> Roam {
        let mut r = Roam::new(hub);
        (r.does, r.waits, r.from_panel, r.rug) = (Does::Held, true, Some(was_out), 0.0);
        r
    }

    /// He moves by himself, or with the hand.
    fn moves(&mut self, dt: f32, look: &Looks, all: &[Screen], still: bool) -> Option<Seat> {
        let mut seat = seat(look, all)?;
        if self.does == Does::Held {
            seat.screen = on(all, self.mouse);
        }
        let k = all[seat.screen].scale;
        match &mut self.does {
            Does::Rests => self.foot = seat.foot,
            Does::Held => {
                let fade = (-dt * 16.0).exp();
                self.slack = (self.slack.0 * fade, self.slack.1 * fade);
                let hangs = (self.mouse.0, self.mouse.1 + pets::scruff(pets::chosen().0) as f32 * fine(k) * k);
                let old = std::mem::replace(&mut self.foot, (hangs.0 + self.slack.0, hangs.1 + self.slack.1));
                self.swings = self.swing.step(if dt > 0.0 && old != (0.0, 0.0) { (self.foot.0 - old.0) / dt / k } else { 0.0 }, dt);
            }
            Does::Falls(speed) => {
                *speed += FALLS * k * dt;
                self.foot.0 += (seat.foot.0 - self.foot.0) * (1.0 - (-dt * 14.0).exp());
                self.foot.1 += *speed * dt;
                if self.foot.1 >= seat.foot.1 {
                    (self.foot, self.does) = (seat.foot, Does::Lands(0.0));
                }
            }
            Does::Jumps(from, t) => {
                *t += dt;
                let p = (*t / 0.42).min(1.0);
                self.foot = (from.0 + (seat.foot.0 - from.0) * p, from.1 + (seat.foot.1 - from.1) * p - (p * PI).sin() * 34.0 * k);
                if p >= 1.0 {
                    self.does = Does::Lands(0.0);
                }
            }
            Does::Lands(t) => {
                *t += dt;
                self.foot = seat.foot;
                if *t > 0.35 {
                    self.does = Does::Rests;
                }
            }
            Does::Habit(n, t) => {
                *t += dt;
                self.foot = seat.foot;
                if pets::habit(pets::chosen().0, *n).is_none_or(|long| *t >= long) {
                    self.does = Does::Rests;
                }
            }
        }
        if still && !matches!(self.does, Does::Held) {
            (self.does, self.foot) = (Does::Rests, seat.foot);
        }
        Some(seat)
    }

    /// The button went up, or somebody took the mouse away: this is his place from now on.
    fn let_go(&mut self) {
        self.waits = false;
        let all = window::screens();
        if let Some(was_out) = self.from_panel.take() {
            // He counts as carried until the windows have changed places. The app hears about the new settings before that, and looks
            // where he belongs: it would close this window as long as the panel is there.
            let hub = self.hub.clone();
            let panel = window::find("panel");
            if let Some(at) = panel.as_ref().and_then(|w| into_panel(self.mouse, &w.place()?, w.scale(), &all)) {
                // Brought back into the panel, or never really out of it: nothing has happened.
                BACK.set(Some(at));
                self.hub.change(&mut |s| s.look.floating_fox = was_out);
                self.gone = true;
                return window::defer(move || {
                    window::find("fox").into_iter().for_each(|w| w.close_now());
                    CARRIED.set(false);
                    crate::pet::again(hub);
                });
            }
            // He has moved out. The panel has done what it was opened for.
            window::defer(move || {
                window::find("panel").into_iter().for_each(|w| w.close());
                CARRIED.set(false);
                crate::pet::again(hub);
            });
        }
        // He sinks a little until his carpet is below him.
        let k = all.get(on(&all, self.mouse)).map_or(1.0, |s| s.scale);
        let Some(p) = perch(self.mouse, (self.foot.0, self.foot.1 + 9.0 * k), &all) else {
            self.does = Does::Rests;
            return;
        };
        self.hub.change(&mut |s| {
            s.look.fox_at = Some(p.clone());
            if p.y >= 1.0 && all.iter().any(|s| s.main && s.id == p.screen) {
                s.look.fox_stands = p.x;
            }
        });
        let goal = seat(&self.hub.settings().look, &all).map_or(self.foot, |s| s.foot);
        self.does = if self.foot.1 > goal.1 + 2.0 { Does::Jumps(self.foot, 0.0) } else { Does::Falls(0.0) };
    }

    /// The panel opens, and he goes home into it. He is only outside while there is none: a late second click, while he fades away
    /// already, must not shut it again.
    fn open(&mut self) {
        if self.now - std::mem::replace(&mut self.tapped, self.now) > 0.5 && window::find("panel").is_none() {
            LINGERS.set(clock() + window::twice());
            window::once();
            // It opens where he is, also when that isn't the screen with the clock.
            let all = window::screens();
            if let Some(s) = seat(&self.hub.settings().look, &all).map(|s| &all[s.screen]).filter(|s| !s.main) {
                window::panel_on(s);
            }
            self.lingers = true;
            self.hub.send(Cmd::App(AppCmd::Panel));
        }
    }
    /// The panel is there, and he waits a moment before he goes home. Then somebody has to look where he belongs.
    fn linger(&mut self) {
        if !lingers() {
            self.lingers = false;
            let hub = self.hub.clone();
            window::defer(move || crate::pet::again(hub));
        }
    }

    fn words(&self, v: &LoudView, set: &base::Settings) -> Words {
        // When it was heard would be something new all the time.
        let charge = |(part, b): (Part, Battery)| Charge { part, text: percent(&b), old: b.at.elapsed().is_ok_and(|e| e.as_secs() > 600), battery: Battery { at: std::time::UNIX_EPOCH, ..b } };
        let pods = batteries(&*self.hub).into_iter().map(charge).collect();
        let same = |t: &str| (t.to_string(), t.to_string(), None);
        let (short, limit, number) = match &v.output {
            None => same(t!("No sound")),
            Some(o) if o.muted => same(t!("Muted")),
            Some(_) if v.resting => same(t!("Resting")),
            Some(_) if !set.loud.even && set.set_up => same(t!("Switched off")),
            Some(o) => {
                let db = self.asked.filter(|a| self.now - a.1 < 1.5 && (a.0 - o.number()).abs() > 0.4).map_or(o.number(), |a| a.0).round();
                (t!("{} dB", db), t!("max {} dB", db), Some((db, o.quietest.ceil(), o.ceiling.unwrap_or(o.loudest).min(o.loudest).floor())))
            }
        };
        let heard = !v.hush && v.output.as_ref().is_some_and(|o| !o.muted);
        let now = self.level.db.filter(|_| heard).map(|db| t!("now {} dB", db.round()));
        let plays = heard && v.programs.iter().any(|p| p.playing && p.elsewhere.is_none());
        Words { short, limit, now, plays, number, pods }
    }

    /// Where everything goes around him, on this screen.
    fn plan(&self, w: &Words, seat: &Seat, screen: &Screen, set: &Looks, pic: Rect) -> Plan {
        let k = screen.scale;
        let bh = body(k).1;
        let low = if self.scene.sleeps() && self.does == Does::Rests { bh * 0.6 } else { bh };
        // With his tail: whoever takes him by that has him, too.
        let sides = reach(k);
        let mut p = Plan { scale: k, him: Rect::new(-sides.0, -low, sides.0 + sides.1, low), ..Default::default() };
        let wide = |t: &str, st: &Style| kit::text::ready(t, st, k, 0).w as f32 / k;
        // How much of this screen is around his feet.
        let (left, right) = ((screen.free.left as f32 - self.foot.0) / k + 3.0, (screen.free.right as f32 - self.foot.0) / k - 3.0);
        let (top, bottom) = ((screen.free.top as f32 - self.foot.1) / k, (screen.free.bottom as f32 - self.foot.1) / k);
        let below = if seat.stands { 0.0 } else { RUG_BELOW as f32 * fine(k) };

        let f = fine(k);
        let head = self.head.map(|h| h.1).unwrap_or_default();
        let (mid, high) = (head.mid as f32 * f, self.high.round() * f);
        // The plates lie on the same dots as he does.
        let snap = |r: Rect| {
            let g = |v: f32| (v / f).round() * f;
            Rect::new(g(r.x), g(r.y), g(r.right()) - g(r.x), g(r.bottom()) - g(r.y))
        };
        // As wide as it has to be, over the middle of his head, and nothing of it beyond the edge of the screen.
        let over = |wide: f32| (mid - wide / 2.0).min(right - wide).max(left);
        let words = wide(&w.limit, &BIG).max(w.now.as_deref().map_or(0.0, |n| wide(n, &SMALLER))) + 2.0 * EDGE;
        let tall = ONE + f + (TWO - ONE - f) * self.shows.two;
        let tiny = wide(&w.short, &BIG) + 2.0 * EDGE;
        // The plate keeps its place when the buttons come, so there is always room for them.
        let side = (SIDE / f).round() * f;
        let x = over(words + 2.0 * (side + f)) + side + f;
        let settled = !matches!(self.does, Does::Held | Does::Falls(_) | Does::Jumps(..));
        let pill = set.taskbar_battery && settled && !w.pods.is_empty() && seat.stands && screen.main;
        let has = !w.pods.is_empty() && !pill;
        // The limit is above him and the batteries are below him. At an edge of the screen both go to where there is room. How high he sits
        // decides about that, so that nothing changes sides when he lies down.
        let limit_up = -head.top as f32 * f - GAP - TWO > top;
        let y = |tall: f32| if limit_up { -high - GAP - tall } else { below + GAP };
        p.small = snap(Rect::new(over(tiny), y(ONE), tiny, ONE));
        p.limit = snap(Rect::new(x, y(tall), words, tall));
        p.quieter = Rect::new(p.limit.x - side - f, p.limit.y, side, p.limit.h);
        p.louder = Rect::new(p.limit.right() + f, p.limit.y, side, p.limit.h);
        if has {
            // At 125 % the dots are a little bigger, and the signs with them. They need a dot of room above and below.
            let thick = PODS.max((TINY[0].h + 2) as f32 * f);
            // As high as the plate with the limit is right now, when both are on the same side.
            let there = ONE + (tall - ONE) * calm(self.shows.full);
            let under = if limit_up { below + GAP } else { below + 2.0 * GAP + there };
            let y = if under + thick < bottom || !limit_up { under } else { -high - 2.0 * GAP - there - thick };
            let plate = |low: bool| {
                let row = row(&w.pods, low);
                let long = row.iter().map(|b| b.sign.w as f32 * f + CLOSE + wide(b.text, &SMALLER) + NEXT).sum::<f32>() - NEXT + 2.0 * EDGE;
                if row.is_empty() { Rect::default() } else { snap(Rect::new((-long / 2.0).min(right - long).max(left), y, long, thick)) }
            };
            (p.pods, p.low) = (plate(false), plate(true));
        }
        if pill {
            let wide: f32 = w.pods.iter().filter(|b| b.part != Part::Case).map(|b| wide(&b.text, &BESIDE) + 9.0).sum::<f32>() + 11.0;
            // Close to him: his ear reaches 22 dots to this side.
            let x = 22.0 * f + 8.0;
            p.pill = Rect::new(if x + wide > right { -sides.0 - 8.0 - wide } else { x }, -PILL - dot(k), wide, PILL);
        }

        // The window is as big as what is in it, in whole pixels.
        let mut all = vec![pic, Rect::new(-sides.0 - 8.0, -bh - 10.0, sides.0 + sides.1 + 16.0, bh + 10.0)];
        if self.rug > 0.0 && !seat.stands {
            let (w, up, down) = (RUG as f32 / 2.0 + 1.0, land::RUG_ABOVE as f32 + 2.0, RUG_BELOW as f32 + 2.0);
            all.push(Rect::new(-w * fine(k), -up * fine(k), 2.0 * w * fine(k), (up + down) * fine(k)));
        }
        if self.shows.limit > 0.0 {
            all.push(p.small);
        }
        if self.shows.full > 0.0 {
            all.extend([p.quieter, p.limit, p.louder]);
        }
        all.extend([p.pods, p.low, p.pill].into_iter().filter(|r| r.w > 0.0 && (*r == p.pill || self.shows.power > 0.0)));
        let down = |v: f32| (v * k).floor() / k;
        let up = |v: f32| (v * k).ceil() / k;
        p.from = (down(all.iter().map(|r| r.x).fold(f32::MAX, f32::min)), down(all.iter().map(|r| r.y).fold(f32::MAX, f32::min)));
        p.size = (up(all.iter().map(|r| r.right()).fold(f32::MIN, f32::max)) - p.from.0, up(all.iter().map(|r| r.bottom()).fold(f32::MIN, f32::max)) - p.from.1);
        p
    }

    /// Him as he is right now.
    fn pic(&self, v: &LoudView, wears: crate::fox::Wears, night: bool) -> Pic {
        let pose = Pose { wears, t: self.scene.clock(), ..Default::default() };
        let wide = crate::fox::Mood::Wide;
        let pose = match self.does {
            Does::Rests => {
                // The scene knows how he feels, and everything else that flies around him.
                return Pic { s: self.scene.draw_alone(v, WIDE, HIGH, night), mid: WIDE / 2, foot: HIGH };
            }
            Does::Held => Pose { doing: Doing::Held(self.swings), mood: wide, ..pose },
            Does::Falls(speed) => Pose { doing: Doing::Fall(speed / FALLS / self.seen.plan.scale.max(1.0)), mood: wide, ..pose },
            Does::Jumps(_, t) => Pose { doing: Doing::Leap((t / 0.42).min(1.0)), ..pose },
            Does::Lands(t) => Pose { doing: Doing::Land(t), ..pose },
            Does::Habit(n, t) => Pose { doing: Doing::Habit(n, t), ..pose },
        };
        let d = pets::draw(&pose);
        Pic { s: d.pic, mid: d.mid, foot: d.foot }
    }

    /// Asks for another limit. The view follows a moment later.
    fn ask(&mut self, to: f32, (now, low, high): (f32, f32, f32)) {
        let to = to.clamp(low, high.max(low));
        if to != now {
            self.asked = Some((to, self.now));
            self.hub.send(Cmd::Loud(LoudCmd::Loudness(to)));
        }
    }
}

fn read(rows: &[&str]) -> Sprite {
    Sprite::read(rows, |c| (c == '#').then_some(Rgb(0)))
}
/// Quieter and louder.
static HANDS: LazyLock<[Sprite; 2]> = LazyLock::new(|| [read(&["######", "######"]), read(&["..##..", "..##..", "######", "######", "..##..", "..##.."])]);
/// Which battery it is, smaller than everywhere else: a bud, the case, and headphones for over the ears. The left bud looks to the right.
static TINY: LazyLock<[Sprite; 3]> = LazyLock::new(|| {
    [
        read(&["..###.", ".#####", "######", "######", "#####.", ".##...", ".##...", ".##..."]),
        read(&[".#######.", "#########", ".........", "#########", "####.####", "#########", ".#######."]),
        read(&["..#####..", ".##...##.", "##.....##", "##.....##", "###...###", "###...###", "###...###", ".#.....#."]),
    ]
});
/// One thing on the plate with the batteries.
struct Item<'a> {
    sign: Sprite,
    text: &'a str,
    of: &'a Charge,
}
/// What stands on that plate: all of them, or only those that are nearly empty. Two buds that are equally full are one thing. The last one
/// has the percent sign for the whole row: without any, a number next to a bud could be decibels.
fn row(all: &[Charge], low: bool) -> Vec<Item<'_>> {
    let sign = |p: Part| match p {
        Part::Left => TINY[0].clone(),
        Part::Right => TINY[0].mirrored(),
        Part::Case => TINY[1].clone(),
        Part::Whole => TINY[2].clone(),
    };
    let mut out: Vec<Item> = vec![];
    // The case only says something when it's open. What it said long ago is no reason to show up by itself.
    for b in all.iter().filter(|b| !low || b.battery.percent <= LOW && !b.battery.charging && !b.old) {
        let like = |a: &Charge| a.part == Part::Left && b.part == Part::Right && (&a.text, a.battery.charging, a.old) == (&b.text, b.battery.charging, b.old);
        if let Some(a) = out.last_mut().filter(|a| like(a.of)) {
            let one = std::mem::replace(&mut a.sign, Sprite::new(TINY[0].w * 2 + 1, TINY[0].h));
            a.sign.put(&one, 0, 0);
            a.sign.put(&sign(b.part), one.w + 1, 0);
        } else {
            out.push(Item { sign: sign(b.part), text: b.text.trim_end_matches('%'), of: b });
        }
    }
    if let Some(a) = out.last_mut() {
        a.text = &a.of.text;
    }
    out
}
/// The part of a picture that isn't empty: left, top, right, bottom.
fn used(s: &Sprite) -> Option<(i32, i32, i32, i32)> {
    let (mut a, mut any) = ((s.w, s.h, 0, 0), false);
    for y in 0..s.h {
        let row = &s.px[(y * s.w) as usize..((y + 1) * s.w) as usize];
        if let Some(l) = row.iter().position(|c| *c != 0) {
            let r = row.iter().rposition(|c| *c != 0).unwrap_or(l);
            a = (a.0.min(l as i32), a.1.min(y), a.2.max(r as i32 + 1), y + 1);
            any = true;
        }
    }
    any.then_some(a)
}

impl View for Roam {
    fn name(&self) -> &'static str {
        "fox"
    }
    fn closed(&mut self) {
        self.level.stop(&*self.hub);
        if self.from_panel.take().is_some() {
            CARRIED.set(false);
        }
    }

    fn next(&mut self, now: f64, mouse: (i32, i32), asked: bool) -> Next {
        if self.gone {
            return Next::Rest(1.0);
        }
        if self.lingers {
            self.linger();
        }
        let dt = self.last.replace(now).map_or(0.0, |l| (now - l) as f32).clamp(0.0, 0.25);
        self.now = now;
        let all = window::screens();
        // While Windows asks for a password nobody knows where the mouse is. Then it's where it was. If he came out of the panel in that
        // very moment, nobody ever knew: then he hangs in the middle of the main screen, and not somewhere below all of them.
        let mouse = match mouse {
            (x, y) if x > i32::MIN / 4 => (x as f32, y as f32),
            _ if self.mouse.0 > f32::MIN || self.does != Does::Held => self.mouse,
            _ => all.iter().find(|s| s.main).or(all.first()).map_or((0.0, 0.0), |s| ((s.free.left + s.free.right) as f32 / 2.0, (s.free.top + s.free.bottom) as f32 / 2.0)),
        };
        let old = std::mem::replace(&mut self.mouse, mouse);
        // A button that is held counts again.
        let asked = asked || self.holds.is_some_and(|h| now >= h.1);
        let (still, night) = (window::still(), window::look().night);
        let (set, v) = (self.hub.settings(), self.hub.loud());
        let Some(seat) = self.moves(dt, &set.look, &all, still) else { return Next::Rest(1.0) };
        let screen = &all[seat.screen];
        let k = screen.scale;
        let wears = crate::panel::wears(&self.hub.pods(), &self.hub.sound());

        // The mouse as he sees it.
        let m = ((self.mouse.0 - self.foot.0) / k, (self.mouse.1 - self.foot.1) / k);
        let settled = matches!(self.does, Does::Rests | Does::Lands(_) | Does::Habit(..));
        let p = &self.seen.plan;
        let around = |r: Rect, by: f32| Rect::new(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by).has(m.0, m.1);
        // As long as everything is there, all of it counts, otherwise he and the small plate do.
        let there = match self.shows {
            s if s.full > 0.0 => vec![p.limit, p.quieter, p.louder, p.pods],
            s => [(s.limit, p.small), (s.power, if s.all > 0.0 { p.pods } else { p.low })].into_iter().filter(|r| r.0 > 0.0).map(|r| r.1).collect(),
        };
        let near = settled && (around(p.him, NEAR) || there.iter().any(|r| r.w > 0.0 && around(*r, NEAR / 2.0)));
        self.nears = if near { self.nears + dt } else { 0.0 };
        self.close = if !settled { 0.0 } else if near && (self.nears >= WAITS || self.close > 0.0) { STAYS } else { (self.close - dt).max(0.0) };
        let near = self.close > 0.0;
        let over = |r: Rect| r.w > 0.0 && r.has(m.0, m.1);
        let over = if !settled { None } else if near && over(p.quieter) { Some(Over::Quieter) } else if near && over(p.louder) { Some(Over::Louder) } else { over(p.him).then_some(Over::Him) };

        // Stroking: back and forth over him without a button. The way to him doesn't count.
        let was = ((old.0 - self.foot.0) / k, (old.1 - self.foot.1) / k);
        if over == Some(Over::Him) && self.press.is_none() && self.seen.plan.him.has(was.0, was.1) {
            self.stroke += ((self.mouse.0 - old.0) / k).abs();
        }
        self.stroke = (self.stroke - 60.0 * dt).max(0.0);
        if self.stroke > 140.0 {
            self.stroke = 0.0;
            self.scene.pet();
        }
        let (bw, bh) = body(k);
        self.scene.look = self.eyes.follow(Some(m).filter(|_| !still), Rect::new(-bw / 2.0, -bh, bw, bh), dt);
        self.scene.step(&v, wears, WIDE, dt, still);
        // Now and then he stretches his legs, or does what he does when nobody looks.
        self.wander -= dt;
        if self.wander < 0.0 {
            self.wander = 90.0 + crate::flight::dice() * 120.0;
            if self.does == Does::Rests && !still && !self.scene.sleeps() && !self.scene.busy() {
                match another(pets::chosen().0, self.habit).filter(|_| crate::flight::dice() < 0.7) {
                    Some(n) => (self.habit, self.does) = (Some(n), Does::Habit(n, 0.0)),
                    None => self.scene.hop(),
                }
            }
        }

        // Without the mouse there is only the limit, and on the taskbar nothing, until somebody says something else. The batteries show up when
        // one is nearly empty, and when the headphones have just arrived.
        let words = self.words(&v, &set);
        let some = !words.pods.is_empty();
        let hello = hello(&*self.hub, some);
        let full = settled && (near || set.look.fox_numbers == Some(true));
        let rests = settled && set.look.fox_numbers.is_none() && !seat.stands;
        let always = set.look.taskbar_battery && settled;
        let all = some && (full || always || rests && hello);
        let low = rests && !row(&words.pods, true).is_empty();
        let on = |b: bool| b as i32 as f32;
        let wants = Shows { limit: on(full || rests), full: on(full), two: on(words.plays || words.now.is_some()), hands: on(near && words.number.is_some()), power: on(all || low), all: on(all) };
        // What isn't there can't grow: it comes as it is meant to be.
        if self.shows.full == 0.0 {
            self.shows.two = wants.two;
        }
        if self.shows.power == 0.0 {
            self.shows.all = wants.all;
        }
        self.shows.step(wants, dt, still);
        // The plate comes down to him when he lies there and sleeps.
        let who = pets::chosen();
        let head = match self.head {
            Some((w, h)) if w == who => h,
            _ => self.head.insert((who, Head::of())).1,
        };
        let high = if self.scene.sleeps() && self.does == Does::Rests { head.lies } else { head.top } as f32;
        self.high = if still || self.high == 0.0 { high } else { self.high + (high - self.high).clamp(-dt * 60.0, dt * 60.0) };
        let there = matches!(self.does, Does::Rests | Does::Lands(_) | Does::Habit(..)) && !seat.stands;
        self.rug = if !there { 0.0 } else if still { 1.0 } else { (self.rug + dt / 0.2).min(1.0) };
        self.level.step(&*self.hub, &v, now, full);

        let pic = self.pic(&v, wears, night);
        let size = fine(k);
        let busy = self.scene.busy() || !matches!(self.does, Does::Rests);
        let part = used(&pic.s).unwrap_or_default();
        let part = Rect::new((part.0 - pic.mid) as f32 * size, (part.1 - pic.foot) as f32 * size, (part.2 - part.0) as f32 * size, (part.3 - part.1) as f32 * size);
        let part = if busy || self.scene.sleeps() { Rect::new(-pic.mid as f32 * size, -pic.foot as f32 * size, pic.s.w as f32 * size, pic.s.h as f32 * size) } else { part };
        let part = self.room.needs(part, now);
        let plan = self.plan(&words, &seat, screen, &set.look, part);
        // The carpet moves a little less often than he does: it's drawn anew only then.
        let beat = if still { 0 } else { (now * 5.0) as i32 };
        let t = beat as f32 / 5.0;
        let rug = (self.rug > 0.0 && there).then(|| {
            let of = (RUG_ROLLED + ((RUG - RUG_ROLLED) as f32 * self.rug) as i32 / 2 * 2, beat, night);
            match &self.kept {
                Some((k, s)) if *k == of => s.clone(),
                _ => self.kept.insert((of, Rc::new(land::rug(of.0, t, night)))).1.clone(),
            }
        });
        let bob = if still || !there { 0 } else { (t * 1.4).sin().round() as i32 };
        let corner = ((self.foot.0.round() + plan.from.0 * k).round() as i32, (self.foot.1.round() + plan.from.1 * k).round() as i32);
        let seen = Seen { corner, plan, words, pic, rug, bob, shows: self.shows, over, night };

        let eases = self.shows != wants || self.high != high || there && self.rug < 1.0;
        self.pause = if self.lingers { 0.02 } else if self.holds.is_some() { 0.03 } else if still { if self.does == Does::Held { 1.0 / 60.0 } else { 0.5 } } else if busy || eases { 1.0 / 60.0 } else if near { 0.05 } else if self.scene.sleeps() { 0.25 } else { 0.1 };
        let new = seen != self.seen;
        let next = Next::Draw { at: seen.corner, size: seen.plan.size, scale: k };
        self.seen = seen;
        if new || asked { next } else { Next::Rest(self.pause) }
    }

    fn draw(&mut self, ui: &mut Ui) {
        if self.seen.plan.scale > 0.0 {
            let seen = std::mem::take(&mut self.seen);
            self.paint(ui, &seen);
            self.seen = seen;
        }
    }
}

impl Roam {
    fn paint(&mut self, ui: &mut Ui, seen: &Seen) {
        let Seen { plan: p, words: w, pic, rug, bob, shows, .. } = seen;
        let (bob, shows) = (*bob, *shows);
        let here = |r: Rect| Rect::new(r.x - p.from.0, r.y - p.from.1, r.w, r.h);
        let foot = (-p.from.0, -p.from.1 + bob as f32 * ui.fine());

        // What a screen reader hears, also while the numbers aren't there. Then they lie below him, so that the mouse only finds him.
        let place = |r: Rect| if shows.full > 0.0 { here(r) } else { here(p.him) };
        let part = |k: Part| match k {
            Part::Left => t!("left"),
            Part::Right => t!("right"),
            Part::Case => t!("case"),
            Part::Whole => t!("battery"),
        };
        let charge = w.pods.iter().map(|b| format!("{} {}", part(b.part), b.text)).collect::<Vec<_>>().join(", ");
        let all = [Some(w.limit.clone()), w.now.clone(), (!charge.is_empty()).then(|| charge.clone())].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let mut wish = None;
        if let Some((db, low, high)) = w.number {
            let t = ui.touch("limit", if shows.full > 0.0 || shows.limit == 0.0 { place(p.limit) } else { here(p.small) }, Node::new(Role::Slider, t!("Loudness")).value(w.limit.as_str()).number(db, low, high, 1.0));
            if t.steps != 0 || t.pages != 0 {
                wish = Some(db + (t.steps + 5 * t.pages) as f32);
            }
            // Up only so fast that a slip can't hurt.
            wish = t.wish.map(|v| v.round().min(db + 6.0)).or(wish);
            let mut held = None;
            for (id, name, r, way) in [("quieter", t!("quieter"), p.quieter, -1), ("louder", t!("louder"), p.louder, 1)] {
                let t = ui.touch(id, place(r), Node::new(Role::Button, name).value(w.limit.as_str()));
                if t.down && t.hover {
                    held = Some(way);
                } else if t.clicked && self.holds.is_none() {
                    wish = Some(db + way as f32);
                }
            }
            // One step at once, and more of them while it's held down.
            match (held, self.holds) {
                (Some(way), None) => (self.holds, wish) = (Some((way, self.now + 0.45)), Some(db + way as f32)),
                (Some(way), Some((_, at))) if self.now >= at => (self.holds, wish) = (Some((way, self.now + 0.12)), Some(db + way as f32)),
                (None, _) => self.holds = None,
                _ => {}
            }
            if let Some(to) = wish {
                self.ask(to, (db, low, high));
                ui.later(0.0);
            }
        }
        if !charge.is_empty() {
            let r = if p.pill.w > 0.0 { here(p.pill) } else if shows.power > 0.0 { here(if shows.all > 0.0 { p.pods } else { p.low }) } else { here(p.him) };
            ui.say("batteries", r, Node::new(Role::Text, charge.as_str()));
        }

        if self.lingers {
            // Nobody sees this, but Windows does: the mouse finds him here also between his ears.
            ui.block(here(Rect::new(p.him.x - 8.0, p.him.y - 8.0, p.him.w + 16.0, p.him.h + 8.0)), &[], Rgb(0), 1);
        }
        // The plates come out from behind him. Then they are in front of everything that flies around him, so that one can read them, and only
        // he himself jumps past in front of them.
        let f = ui.fine();
        let air = !(pic.foot - 3..pic.foot).any(|y| (pic.mid - 16..pic.mid + 16).any(|x| x >= 0 && x < pic.s.w && y >= 0 && pic.s.at(x, y) != 0));
        let (limit, power) = (shows.limit < 1.0 || air, shows.power < 1.0 || air);
        if limit {
            seen.limit(ui);
        }
        if power {
            seen.power(ui);
        }
        // His carpet, and him on it.
        if let Some(s) = rug {
            ui.sprite_fine(s, foot.0 - s.w as f32 / 2.0 * f, foot.1 - land::RUG_ABOVE as f32 * f);
        }
        ui.sprite_fine(&pic.s, foot.0 - pic.mid as f32 * f, foot.1 - pic.foot as f32 * f);
        if !limit {
            seen.limit(ui);
        }
        if !power {
            seen.power(ui);
        }
        let t = ui.touch("fox", here(p.him), Node::new(Role::Button, pets::name()).value(all).hint(t!("Opens the panel.")));
        if self.gone {
            return;
        }
        if self.lingers {
            // He is on his way home. Nobody picks him up any more.
            return ui.later(self.pause);
        }
        if t.down {
            self.waits = false;
            let from = *self.press.get_or_insert(self.mouse);
            if self.does != Does::Held && (self.mouse.0 - from.0).hypot(self.mouse.1 - from.1) > TREMBLE * p.scale {
                let hangs = self.mouse.1 + pets::scruff(pets::chosen().0) as f32 * f * p.scale;
                self.slack = (self.foot.0 - self.mouse.0, self.foot.1 - hangs);
                (self.does, self.swing) = (Does::Held, Swing::default());
            }
        } else if !self.waits || ui.input == Input::Up {
            self.press = None;
            if self.does == Does::Held {
                self.let_go();
                ui.later(0.0);
            } else if t.clicked {
                self.open();
            }
        }
        if ui.input == Input::Menu {
            self.hub.send(Cmd::App(AppCmd::Settings(Page::Look)));
        }
        ui.later(self.pause);
    }
}

fn calm(k: f32) -> f32 {
    k * (2.0 - k)
}
/// A colour on a plate that isn't all there yet.
fn fade(l: &Look, c: Rgb, k: f32) -> Rgb {
    c.mix(l.ink, 1.0 - k.clamp(0.0, 1.0))
}
/// One plate. Its corners are made of fine dots, like him.
fn plate(ui: &mut Ui, r: Rect, c: Rgb) {
    let (p, dot) = (ui.px(r), ui.fine_dot());
    ui.c.block(p, ROUND, dot, c, 255);
}
/// How full it is, in a colour: green while it charges, red when it's nearly empty, and paler when it wasn't heard for a while.
fn colour(l: &Look, b: &Charge) -> Rgb {
    let (red, green) = if l.night { (Rgb(0xB5301F), Rgb(0x1F7A4D)) } else { (Rgb(0xFF9C88), Rgb(0x8BDDB0)) };
    let c = if b.battery.charging { green } else if b.battery.percent <= LOW { red } else { l.pan };
    if b.old { c.mix(l.ink, 0.45) } else { c }
}
impl Seen {
    /// A plate on its way from one place to another, in whole dots. `k` of it has come out from behind him.
    fn grown(&self, f: f32, a: Rect, b: Rect, by: f32, k: f32) -> Rect {
        let whole = |v: f32| (v / f).round() * f;
        let (a, by) = (if a.w > 0.0 { a } else { b }, calm(by));
        let at = |a: f32, b: f32| whole(a + (b - a) * by);
        let down = whole((1.0 - calm(k)) * 14.0 * if b.y < 0.0 { 1.0 } else { -1.0 });
        let (x, y) = (at(a.x, b.x), at(a.y, b.y) + down);
        Rect::new(x - self.plan.from.0, y - self.plan.from.1, at(a.right(), b.right()) - x, at(a.bottom(), b.bottom()) + down - y)
    }
    /// The limit, and with the mouse near the buttons and what comes through right now.
    fn limit(&self, ui: &mut Ui) {
        let (p, w, k, l, f) = (&self.plan, &self.words, self.shows, ui.look, ui.fine());
        if k.limit == 0.0 {
            return;
        }
        let r = self.grown(f, p.small, p.limit, k.full, k.limit);
        if k.hands > 0.0 && k.full > 0.0 {
            // The buttons come out from behind the plate.
            let side = p.louder.w;
            let back = ((1.0 - calm(k.hands)) * side / f).round() * f;
            for (x, mine) in [(r.x - f - side + back, Over::Quieter), (r.right() + f - back, Over::Louder)] {
                let b = Rect::new(x, r.y, side, r.h);
                plate(ui, b, if self.over == Some(mine) { l.ink.mix(l.pan, 0.28) } else { l.ink });
                ui.sign(&HANDS[(mine == Over::Louder) as usize], b, l.pan);
            }
        }
        plate(ui, r, l.ink);
        // The first line keeps its place, and the second one comes below it.
        let line = Rect { h: r.h.min(ONE + f - f * k.two * k.full), ..r };
        let come = k.full * 2.0 - 1.0;
        let (short, long) = (ui.wide(&w.short, BIG), ui.wide(&w.limit, BIG));
        if let Some(more) = w.limit.strip_suffix(&w.short) {
            // "72 dB" only moves aside, and "max" appears next to it.
            let end = r.x + (r.w + short + (long - short) * calm(k.full)) / 2.0;
            ui.write_mid(&w.short, BIG, l.pan, Rect { x: end - short, w: short + 1.0, ..line });
            if come > 0.0 {
                ui.write_mid(more, BIG, fade(l, l.pan, come), Rect { x: end - long, w: long, ..line });
            }
        } else if come < 0.0 {
            ui.write_mid(&w.short, BIG.center(), fade(l, l.pan, -come), line);
        } else {
            ui.write_mid(&w.limit, BIG.center(), fade(l, l.pan, come), line);
        }
        if let Some(n) = w.now.as_ref().filter(|_| come > 0.0 && k.two > 0.5) {
            let soft = l.ink.mix(l.pan, 0.78);
            ui.write_mid(n, SMALLER.center(), fade(l, soft, come.min(k.two * 2.0 - 1.0)), Rect { y: r.y + ONE - 3.0, h: TWO - ONE + 1.0, ..r });
        }
    }
    /// The batteries below him, and the ones next to him on the taskbar.
    fn power(&self, ui: &mut Ui) {
        let (p, w, k, l, f) = (&self.plan, &self.words, self.shows, ui.look, ui.fine());
        if k.power > 0.0 && p.pods.w > 0.0 {
            let r = self.grown(f, p.low, p.pods, k.all, k.power);
            plate(ui, r, l.ink);
            let grows = p.low.w > 0.0;
            let there = if grows { (k.all * 2.0 - 1.0).abs() } else { 1.0 };
            let mut x = r.x + EDGE;
            for b in row(&w.pods, grows && k.all < 0.5) {
                let (c, long) = (fade(l, colour(l, b.of), there), b.sign.w as f32 * f);
                ui.sign(&b.sign, Rect { x, w: long, ..r }, c);
                let tw = ui.wide(b.text, SMALLER);
                ui.write_mid(b.text, SMALLER, c, Rect::new(x + long + CLOSE, r.y, tw + 1.0, r.h));
                x += long + CLOSE + tw + NEXT;
            }
        }
        if p.pill.w > 0.0 {
            let r = Rect::new(p.pill.x - p.from.0, p.pill.y - p.from.1, p.pill.w, p.pill.h);
            ui.block(r, SMALL, l.ink, 255);
            let mut x = r.x + 10.0;
            for b in w.pods.iter().filter(|b| b.part != Part::Case) {
                let tw = ui.wide(&b.text, BESIDE);
                ui.write_mid(&b.text, BESIDE, colour(l, b), Rect::new(x, r.y, tw + 1.0, r.h));
                x += tw + 9.0;
            }
        }
    }
}

/// Somebody has pulled him over the edge of the panel: from now on he hangs from the mouse on the screen, in the same movement.
pub fn carry(hub: Rc<dyn Hub>) {
    if CARRIED.replace(true) {
        return;
    }
    let was_out = hub.settings().look.floating_fox;
    hub.change(&mut |s| s.look.floating_fox = true);
    window::defer(move || {
        let w = crate::pet::replace(Box::new(Roam::in_hand(hub, was_out)));
        // The button may be up again by now. Then he falls where he is.
        match w {
            Some(w) if w.hold("fox") => {}
            Some(w) => w.input(Input::Up),
            None => CARRIED.set(false),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::stage::Stage;

    struct NoClipboard;
    impl kit::ui::Clipboard for NoClipboard {
        fn get(&self) -> Option<String> {
            None
        }
        fn set(&self, _: &str) {}
    }
    /// A desktop without Windows: made-up screens, a mouse, and the one window that goes anywhere.
    struct Desk {
        view: Roam,
        mem: kit::ui::Memory,
        now: f64,
        mouse: (i32, i32),
        at: (i32, i32),
        size: (f32, f32),
        scale: f32,
        picture: kit::image::Image,
        due: f64,
        drawn: usize,
        held: bool,
    }
    impl Desk {
        fn new(hub: &Rc<Stage>) -> Desk {
            hub.change(&mut |s| s.look.floating_fox = true);
            window::style(&DAY, false);
            let mut d = Desk { view: Roam::new(hub.clone()), mem: Default::default(), now: 0.0, mouse: (5000, 5000), at: (0, 0), size: (1.0, 1.0), scale: 1.0, picture: Default::default(), due: 0.0, drawn: 0, held: false };
            d.wait(0.5);
            d
        }
        /// One turn of the loop, as the window does it.
        fn paint(&mut self, input: Input) {
            let asked = input != Input::None;
            match self.view.next(self.now, self.mouse, asked) {
                Next::Rest(s) if !asked => {
                    self.due = self.now + s as f64;
                    return;
                }
                Next::Rest(_) => {}
                Next::Draw { at, size, scale } => {
                    self.mem.shift((self.at.0 - at.0) as f32 / scale, (self.at.1 - at.1) as f32 / scale);
                    (self.at, self.size, self.scale) = (at, size, scale);
                }
            }
            self.drawn += 1;
            let p = ((self.mouse.0 - self.at.0) as f32 / self.scale, (self.mouse.1 - self.at.1) as f32 / self.scale);
            // Only where something is drawn does the window hear the mouse.
            let (x, y) = (self.mouse.0 - self.at.0, self.mouse.1 - self.at.1);
            let there = x >= 0 && y >= 0 && x < self.picture.w && y < self.picture.h && self.picture.px[(y * self.picture.w + x) as usize] >> 24 != 0;
            self.mem.pointer = (there || self.held).then_some(p);
            let (w, h) = ((self.size.0 * self.scale).round() as i32, (self.size.1 * self.scale).round() as i32);
            self.picture = kit::image::Image { w, h, px: vec![0; (w * h) as usize] };
            let mut ui = Ui::new(Canvas::new(w, h, &mut self.picture.px), window::look(), self.scale, self.now, 0.02, window::still(), &mut self.mem, input, &NoClipboard);
            self.view.draw(&mut ui);
            ui.end();
            self.due = ui.again.map_or(f64::MAX, |a| self.now + a as f64);
        }
        /// Time passes, and it's drawn when it wants to be.
        fn wait(&mut self, secs: f32) {
            let end = self.now + secs as f64;
            while self.now < end {
                self.now += 1.0 / 60.0;
                if self.due <= self.now {
                    self.paint(Input::None);
                }
            }
        }
        fn go(&mut self, to: (i32, i32), secs: f32) {
            let (from, n) = (self.mouse, (secs * 60.0).max(1.0) as i32);
            for i in 1..=n {
                self.mouse = (from.0 + (to.0 - from.0) * i / n, from.1 + (to.1 - from.1) * i / n);
                self.now += 1.0 / 60.0;
                self.paint(Input::None);
            }
        }
        fn down(&mut self) {
            self.paint(Input::None);
            self.held = self.mem.pointer.is_some();
            self.paint(Input::Down);
        }
        fn up(&mut self) {
            self.now += 0.02;
            self.paint(Input::Up);
            self.held = false;
            self.paint(Input::None);
        }
        fn node(&self, id: &str) -> Option<&Node> {
            self.mem.nodes.iter().find(|n| n.id == id)
        }
        /// The middle of a widget on the desktop.
        fn middle(&self, id: &str) -> (i32, i32) {
            let c = self.node(id).unwrap().rect.center();
            (self.at.0 + (c.0 * self.scale) as i32, self.at.1 + (c.1 * self.scale) as i32)
        }
        fn foot(&self) -> (f32, f32) {
            let (r, k) = (self.node("fox").unwrap().rect, self.scale);
            (self.at.0 as f32 + (r.x + reach(k).0) * k, self.at.1 as f32 + r.bottom() * k)
        }
        /// Takes him with the mouse and lets him go with the hand at this point.
        fn carry(&mut self, to: (i32, i32)) {
            self.mouse = self.middle("fox");
            self.down();
            self.go(to, 0.5);
            self.wait(0.3);
            self.up();
            self.wait(1.2);
        }
    }
    fn screen(id: &str, main: bool, (l, t, w, h): (i32, i32, i32, i32), scale: f32) -> Screen {
        Screen { id: id.into(), main, all: RECT { left: l, top: t, right: l + w, bottom: t + h }, free: RECT { left: l, top: t, right: l + w, bottom: t + h - (48.0 * scale) as i32 }, scale }
    }
    /// The main one at 150 %, and one at 100 % on its left.
    fn two() -> Vec<Screen> {
        vec![screen("one", true, (0, 0, 2560, 1440), 1.5), screen("two", false, (-1920, 200, 1920, 1080), 1.0)]
    }
    fn near(a: (f32, f32), b: (f32, f32), by: f32) -> bool {
        (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by
    }
    /// Where his feet come to rest when a hand lets him go here, on a screen with this scale.
    fn below(hand: (i32, i32), k: f32) -> (f32, f32) {
        (hand.0 as f32, hand.1 as f32 + (pets::scruff(pets::chosen().0) as f32 * fine(k) + 9.0) * k)
    }
    fn asked(h: &Stage) -> Vec<f32> {
        h.made.sent.borrow().iter().filter_map(|c| if let Cmd::Loud(LoudCmd::Loudness(l)) = c { Some(*l) } else { None }).collect()
    }
    fn opened(h: &Stage) -> usize {
        h.sent().iter().filter(|c| c.contains("App(Panel)")).count()
    }

    #[test]
    fn a_click_is_no_carrying_and_carrying_is_no_click() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        let home = d.foot();
        assert!((home.1 - 1368.0).abs() < 1.5, "he stands on the taskbar: {home:?}");
        // A hand that trembles.
        d.mouse = d.middle("fox");
        d.down();
        d.go((d.mouse.0 + 4, d.mouse.1 - 4), 0.1);
        d.up();
        assert_eq!((opened(&hub), hub.settings().look.fox_at.clone()), (1, None));
        // The second half of a double click doesn't shut it again, and he doesn't hang from it either.
        assert!(lingers() && d.view.lingers);
        d.down();
        d.go((d.mouse.0 + 60, d.mouse.1 - 60), 0.1);
        assert!(d.view.does != Does::Held);
        d.up();
        assert_eq!((opened(&hub), hub.settings().look.fox_at.clone()), (1, None));
        LINGERS.set(f64::MIN);
        d.wait(1.0);
        assert!(!d.view.lingers);
        assert!(near(d.foot(), home, 1.5));
        d.carry((1300, 500));
        assert_eq!(opened(&hub), 1);
        let at = d.foot();
        assert!(near(at, below((1300, 500), 1.5), 5.0), "{at:?}");
        d.wait(5.0);
        assert!(near(d.foot(), at, 4.0), "there he stays");
    }

    #[test]
    fn pulled_out_while_windows_hides_the_mouse_he_is_on_the_main_screen() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        d.view = Roam::in_hand(hub.clone(), false);
        d.mouse = (i32::MIN / 2, i32::MIN / 2);
        d.paint(Input::Down);
        d.wait(0.5);
        let on_main = |f: (f32, f32)| (0.0..2560.0).contains(&f.0) && (0.0..1440.0).contains(&f.1);
        assert!(d.view.does == Does::Held && on_main(d.foot()), "{:?}", d.foot());
        d.paint(Input::Up);
        d.wait(2.0);
        assert!(d.view.does != Does::Held && on_main(d.foot()), "{:?}", d.foot());
        assert_eq!(hub.settings().look.fox_at.as_ref().map(|p| p.screen.clone()).as_deref(), Some("one"));
    }

    #[test]
    fn the_panel_that_opens_over_him_doesnt_hear_the_second_half_of_a_double_click() {
        let hub = Stage::new();
        let mut p = crate::panel::Panel::new(hub.clone());
        let mut r = crate::settings::stage::Robot::new(&mut p, 372.0, 720.0);
        r.wait(1.0);
        let at = r.node("settings").unwrap().seen.center();
        let asked = || hub.sent().iter().filter(|c| c.contains("Settings(")).count();
        let press = |r: &mut crate::settings::stage::Robot, until: (f64, f64)| {
            r.mem.pointer = Some(at);
            r.step(0.02, Input::None);
            LINGERS.set(until.0);
            r.step(0.02, Input::Down);
            LINGERS.set(until.1);
            r.step(0.02, Input::Up);
            r.step(0.02, Input::None);
        };
        let (still, over) = (clock() + 60.0, f64::MIN);
        press(&mut r, (still, still));
        // Also when the time ends with the button down.
        press(&mut r, (still, over));
        assert_eq!((asked(), r.mem.focus.as_deref()), (0, Some("loudness")));
        press(&mut r, (over, over));
        assert_eq!(asked(), 1);
    }

    #[test]
    fn his_window_doesnt_jump_with_every_nod() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        // In the corner everything is below him, and the upper edge of the window is his.
        d.carry((5, 5));
        d.wait(8.0);
        let (mut was, mut window, mut picture) = ((d.at, d.size, None), 0, 0);
        for _ in 0..100 {
            d.wait(0.1);
            let now = (d.at, d.size, used(&d.view.seen.pic.s));
            window += ((was.0, was.1) != (now.0, now.1)) as i32;
            picture += (was.2 != now.2) as i32;
            was = now;
        }
        assert!(picture > 10 && window <= 4, "in ten seconds he needed another room {picture} times, and his window jumped {window} times");
    }

    #[test]
    fn a_slip_over_the_edge_of_the_panel_puts_him_nowhere() {
        // 372 x 600 units at 150 %.
        let r = RECT { left: 1000, top: 300, right: 1558, bottom: 1200 };
        let at = |x: f32, y: f32| into_panel((x, y), &r, 1.5, &two());
        assert_eq!(at(1150.0, 600.0), Some((100.0, 200.0)));
        // 39 units beyond every edge he falls from inside of it, and two more are far enough.
        for (x, y) in [(1000.0 - 58.0, 600.0), (1558.0 + 58.0, 600.0), (1150.0, 300.0 - 58.0), (1150.0, 1200.0 + 58.0)] {
            let p = at(x, y).unwrap();
            assert!((24.0..=348.0).contains(&p.0) && (24.0..=576.0).contains(&p.1), "{p:?}");
        }
        for (x, y) in [(1000.0 - 62.0, 600.0), (1558.0 + 62.0, 600.0), (1150.0, 300.0 - 62.0), (1150.0, 1200.0 + 62.0)] {
            assert_eq!(at(x, y), None);
        }
        // Down there, where the panel really is, the taskbar begins 12 units below it.
        let low = |y: f32| into_panel((1150.0, y), &RECT { bottom: 1350, ..r }, 1.5, &two());
        assert!(low(1360.0).is_some() && low(1375.0).is_none());
    }

    #[test]
    fn a_click_on_him_opens_the_panel_where_he_is() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        let click = |d: &mut Desk| {
            d.mouse = d.middle("fox");
            d.down();
            d.up();
            LINGERS.set(f64::MIN);
            d.wait(1.0);
            window::elsewhere().map(|r| (r.left, r.top))
        };
        assert_eq!(click(&mut d), None, "on the main one it's by the clock");
        d.carry((-1000, 600));
        assert_eq!(click(&mut d), Some((-1, 1279)));
        assert_eq!(opened(&hub), 2);
    }

    #[test]
    fn he_goes_to_the_other_screen_and_stays_as_big_as_he_is() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        let big = d.node("fox").unwrap().rect;
        d.carry((-1000, 600));
        assert_eq!(d.scale, 1.0);
        let small = d.node("fox").unwrap().rect;
        assert!((big.w - small.w).abs() < 1.5 && (big.h - small.h).abs() < 1.5, "{big:?} {small:?}");
        let p = hub.settings().look.fox_at.clone().unwrap();
        assert_eq!(p.screen, "two");
        // The same part of the screen when that gets another size.
        let was = d.foot();
        window::pretend_screens(Some(vec![two()[0].clone(), screen("two", false, (-960, 200, 960, 540), 1.0)]));
        d.wait(0.6);
        let now = d.foot();
        assert!(near(((now.0 + 960.0) * 2.0 - 1920.0, (now.1 - 200.0) * 2.0 + 200.0), was, 6.0), "{was:?} {now:?}");
    }

    #[test]
    fn a_screen_that_is_gone_sends_him_home_until_it_comes_back() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        d.carry((-1500, 500));
        let (there, place) = (d.foot(), hub.settings().look.fox_at.clone());
        window::pretend_screens(Some(two()[..1].to_vec()));
        d.wait(0.6);
        let home = d.foot();
        assert!((home.1 - 1368.0).abs() < 1.5 && home.0 > 0.0 && d.scale == 1.5, "on the taskbar of the main one: {home:?}");
        assert_eq!(hub.settings().look.fox_at, place, "his place isn't forgotten");
        window::pretend_screens(Some(two()));
        d.wait(0.6);
        assert!(near(d.foot(), there, 3.0), "{there:?} {:?}", d.foot());
        // No screen at all, for example while the PC is locked: nothing happens.
        window::pretend_screens(Some(vec![]));
        d.wait(2.0);
        window::pretend_screens(Some(two()));
        d.wait(1.5);
        assert!(near(d.foot(), there, 3.0));
    }

    #[test]
    fn near_the_taskbar_he_lands_on_it() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        d.carry((900, 700));
        assert!(!seat(&hub.settings().look, &two()).unwrap().stands);
        // A little above it, and with his feet far below its edge.
        for y in [1368 - 180, 1368 - 110, 1400] {
            d.carry((700, y));
            assert!(near(d.foot(), (700.0, 1368.0), 4.0), "let go at {y}: {:?}", d.foot());
            assert_eq!(hub.settings().look.fox_at.as_ref().unwrap().y, 1.0);
        }
        // The other screen has a taskbar, too.
        d.carry((-1000, 1230));
        assert!(near(d.foot(), (-1000.0, 1232.0), 4.0), "{:?}", d.foot());
    }

    #[test]
    fn he_is_always_inside_of_his_screen() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        for to in [(-1919, 200), (0, 0), (2559, 0), (2559, 1439), (-1919, 1279), (-20, 700), (2540, 700), (1200, 10)] {
            d.carry(to);
            let (f, s) = (d.foot(), &two()[on(&two(), d.foot())]);
            // Every dot of him, not only the box around him.
            let seen = |x: i32| (0..d.picture.h).any(|y| d.picture.px[(y * d.picture.w + x) as usize] >> 24 != 0);
            let (l, r) = ((0..d.picture.w).find(|x| seen(*x)).unwrap(), (0..d.picture.w).rfind(|x| seen(*x)).unwrap());
            assert!(d.at.0 + l >= s.all.left && d.at.0 + r < s.all.right, "{to:?}: from {} to {} on {s:?}", d.at.0 + l, d.at.0 + r);
            assert!(f.1 - d.node("fox").unwrap().rect.h * d.scale >= s.all.top as f32 && f.1 <= s.free.bottom as f32 + 1.0, "{to:?}: {f:?}");
            // The numbers, too.
            d.mouse = (f.0 as i32, f.1 as i32 - 30);
            d.wait(1.0);
            for id in ["limit", "quieter", "louder", "batteries"] {
                let r = d.node(id).unwrap().rect;
                let (l, t) = (d.at.0 as f32 + r.x * d.scale, d.at.1 as f32 + r.y * d.scale);
                assert!(l >= s.all.left as f32 && l + r.w * d.scale <= s.all.right as f32 && t >= s.all.top as f32 && t + r.h * d.scale <= s.all.bottom as f32, "{to:?}: {id} at {l}, {t}: {r:?}");
            }
            let all: Vec<_> = d.mem.nodes.iter().map(|n| (&n.id, n.rect)).collect();
            for (i, a) in all.iter().enumerate() {
                assert!(a.1.x > -0.5 && a.1.y > -0.5 && a.1.right() < d.size.0 + 0.5 && a.1.bottom() < d.size.1 + 0.5, "{to:?}: {} leaves the window", a.0);
                for b in &all[i + 1..] {
                    let c = a.1.cut(b.1);
                    assert!(c.w < 1.0 || c.h < 1.0, "{to:?}: {} lies on {}: {:?} {:?}", a.0, b.0, a.1, b.1);
                }
            }
        }
    }

    #[test]
    fn one_decibel_at_a_time_and_never_over_the_highest_level() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        d.carry((1300, 600));
        d.mouse = d.middle("fox");
        d.wait(0.5);
        let was = hub.made.loudness.get();
        for (id, n, want) in [("quieter", 2, was - 2.0), ("louder", 1, was - 1.0)] {
            d.go(d.middle(id), 0.1);
            for _ in 0..n {
                d.down();
                d.up();
                d.wait(0.1);
            }
            assert_eq!(hub.made.loudness.get(), want, "{id}");
        }
        // Whoever slips off the button stops it, also with the mouse still down.
        d.down();
        d.go((d.mouse.0 + 150, d.mouse.1 - 80), 0.05);
        let n = asked(&hub).len();
        d.wait(1.0);
        assert_eq!(asked(&hub).len(), n);
        d.up();
        d.paint(Input::Click("quieter".into()));
        // By now only the limit is there. The mouse comes back, and the button with it.
        assert_eq!(d.view.shows.full, 0.0);
        d.mouse = d.middle("fox");
        d.wait(0.5);
        d.go(d.middle("louder"), 0.1);
        d.wait(0.5);
        // Held down it goes on, slowly, and stops at the end.
        let n = asked(&hub).len();
        d.down();
        d.wait(1.0);
        let more = asked(&hub).len() - n;
        assert!((3..8).contains(&more), "{more} steps in a second");
        d.wait(5.0);
        d.up();
        assert_eq!(hub.made.loudness.get(), 85.0);
        assert!(asked(&hub).windows(2).all(|w| (w[1] - w[0]).abs() == 1.0), "{:?}", asked(&hub));
        assert_eq!(opened(&hub), 0, "a button is no click on him");
        // Without a mouse: as a screen reader does it.
        d.paint(Input::Steps("limit".into(), -1));
        d.paint(Input::Click("quieter".into()));
        assert_eq!(hub.made.loudness.get(), 83.0);
        d.paint(Input::Click("fox".into()));
        assert_eq!(opened(&hub), 1);
    }

    /// So many percent in the left bud, in the right one and in the case.
    fn charged(hub: &Stage, all: [u8; 3]) {
        *hub.pods.borrow_mut() = Some(Box::new(move |v| {
            for p in &mut v.pairs {
                for (b, percent) in [&mut p.left, &mut p.right, &mut p.case].into_iter().zip(all) {
                    b.iter_mut().for_each(|b| b.percent = percent);
                }
            }
        }));
    }

    #[test]
    fn numbers_when_they_are_wanted() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        let far = (100, 100);
        // What is there with the mouse here: the plate above him, whether it says everything, and the batteries.
        let there = |d: &mut Desk, m: (i32, i32)| {
            d.mouse = m;
            d.wait(1.5);
            let s = d.view.shows;
            assert!([s.limit, s.full, s.power, s.all].iter().all(|v| *v == 0.0 || *v == 1.0), "nothing is half there: {s:?}");
            (s.limit > 0.0, s.full > 0.0, s.power > 0.0)
        };
        let (nothing, limit, everything) = ((false, false, false), (true, false, false), (true, true, true));
        // On the taskbar nothing until the mouse is near, and elsewhere only the limit. Until somebody says something else.
        let him = d.middle("fox");
        assert_eq!([there(&mut d, far), there(&mut d, him), there(&mut d, far)], [nothing, everything, nothing]);
        d.carry((1300, 600));
        let him = d.middle("fox");
        assert_eq!([there(&mut d, far), there(&mut d, him), there(&mut d, far)], [limit, everything, limit]);
        for (wish, rest) in [(Some(false), nothing), (Some(true), everything), (None, limit)] {
            hub.change(&mut |s| s.look.fox_numbers = wish);
            assert_eq!([there(&mut d, far), there(&mut d, him)], [rest, everything], "{wish:?}");
        }
        // What a screen reader hears is always the same.
        there(&mut d, far);
        let n = d.node("fox").unwrap();
        assert!(["max 72", "80%", "70%", "60%"].iter().all(|t| n.value.contains(t)), "{}", n.value);
        assert!(d.node("limit").is_some_and(|n| n.role == Role::Slider && n.number.is_some() && n.value.contains("max 72")) && d.node("batteries").is_some());
        // Whoever wants the battery on the taskbar at any time has it below him at any time, too.
        hub.change(&mut |s| s.look.taskbar_battery = true);
        assert_eq!(there(&mut d, far), (true, false, true));
        assert!(d.node("batteries").unwrap().rect.y > d.node("fox").unwrap().rect.bottom());
        // Without headphones there is nothing below him.
        hub.made.connected.set(false);
        assert!(there(&mut d, far) == limit && d.node("batteries").is_none());
    }

    #[test]
    fn he_is_what_counts_and_the_rest_is_small() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            window::pretend_screens(Some(vec![screen("one", true, (0, 0, 2560, 1440), scale)]));
            let hub = Stage::new();
            let mut d = Desk::new(&hub);
            d.carry((1300, 600));
            d.mouse = (100, 100);
            d.wait(2.0);
            let (p, f) = (d.view.seen.plan.clone(), fine(scale));
            // Without the mouse: one line, not wider than his ears are apart, right above them, and nothing below his carpet.
            assert!(p.small.w <= 28.0 * f && p.small.h <= 20.0 && (p.small.bottom() + d.view.high * f).abs() <= 3.0 * f, "{scale}: {:?}", p.small);
            assert!(p.from.1 + p.size.1 <= (RUG_BELOW + 3) as f32 * f, "{scale}: {:?} {:?}", p.from, p.size);
            // With it, nothing is much wider than his carpet, and every sign has room on its plate.
            d.mouse = d.middle("fox");
            d.wait(2.0);
            let (p, rug) = (d.view.seen.plan.clone(), RUG as f32 * f);
            assert!(p.louder.right() - p.quieter.x <= rug + 24.0 && p.pods.w <= rug + 24.0, "{scale}: {} and {} of {rug}", p.louder.right() - p.quieter.x, p.pods.w);
            assert!(p.limit.h <= 34.0 && p.pods.h <= 25.0 && p.pods.h > 9.9 * f, "{scale}: {:?} {:?}", p.limit, p.pods);
        }
    }

    #[test]
    fn he_doesnt_move_by_a_dot_when_the_plates_come_and_go() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            window::pretend_screens(Some(vec![screen("one", true, (0, 0, 2560, 1440), scale)]));
            let hub = Stage::new();
            let mut d = Desk::new(&hub);
            for to in [(1301, 603), (3, 2), (2550, 800)] {
                d.carry(to);
                d.mouse = (1000, 1430);
                d.wait(2.0);
                let foot = |d: &Desk| (d.at.0 as f32 - d.view.seen.plan.from.0 * scale, d.at.1 as f32 - d.view.seen.plan.from.1 * scale);
                let was = foot(&d);
                assert!(near((was.0.round(), was.1.round()), was, 0.02), "he stands on whole pixels: {was:?}");
                let (him, mut sizes) = (d.middle("fox"), vec![]);
                for mouse in [him, (1000, 1430), him, (1000, 1430)] {
                    d.mouse = mouse;
                    for _ in 0..60 {
                        d.wait(0.02);
                        assert!(near(foot(&d), was, 0.02), "{to:?} at {scale}: {was:?} {:?}", foot(&d));
                        sizes.push(d.size);
                    }
                }
                assert!(sizes.iter().any(|s| *s != sizes[0]), "something came and went");
            }
        }
    }

    #[test]
    fn a_battery_shows_up_by_itself_when_it_matters() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        d.carry((1300, 600));
        let texts = |d: &Desk, low| row(&d.view.seen.words.pods, low).iter().map(|b| b.text.to_string()).collect::<Vec<_>>();
        let rest = |d: &mut Desk| {
            d.mouse = (100, 100);
            d.wait(1.5);
            (d.view.shows.power, d.view.shows.all)
        };
        // They were there before him, and that stays so when their batteries are only heard a little later.
        GUEST.set(None);
        *hub.pods.borrow_mut() = Some(Box::new(|v| v.pairs.clear()));
        assert_eq!(rest(&mut d).0, 0.0);
        hub.pods.take();
        assert_eq!((rest(&mut d), texts(&d, false)), ((0.0, 0.0), vec!["80".into(), "70".into(), "60%".into()]));
        // One is nearly empty: it, and only it.
        charged(&hub, [80, 20, 60]);
        assert_eq!((rest(&mut d), texts(&d, true)), ((1.0, 0.0), vec!["20%".to_string()]));
        assert!(d.view.seen.plan.low.w < d.view.seen.plan.pods.w * 0.6);
        d.mouse = d.middle("fox");
        d.wait(1.0);
        assert_eq!((d.view.shows.power, d.view.shows.all), (1.0, 1.0));
        // Not when somebody wants to see nothing without the mouse, and not on the taskbar.
        hub.change(&mut |s| s.look.fox_numbers = Some(false));
        assert_eq!(rest(&mut d).0, 0.0);
        hub.change(&mut |s| s.look.fox_numbers = None);
        d.carry((1300, 1430));
        assert_eq!(rest(&mut d).0, 0.0);
        d.carry((1300, 600));
        // The case said something half an hour ago, before it was closed. Nobody has to see that all day.
        *hub.pods.borrow_mut() = Some(Box::new(|v| v.pairs.iter_mut().filter_map(|p| p.case.as_mut()).for_each(|b| (b.percent, b.at) = (10, std::time::SystemTime::now() - std::time::Duration::from_secs(1800)))));
        assert_eq!((rest(&mut d).0, texts(&d, false).last().cloned()), (0.0, Some("10%".into())));
        // Two that are equally full are one thing, and with 21 % nobody has to know.
        charged(&hub, [50, 50, 21]);
        assert_eq!((rest(&mut d), texts(&d, false)), ((0.0, 0.0), vec!["50".to_string(), "21%".to_string()]));
        // The headphones go and come back: for some seconds all of them are there.
        hub.made.connected.set(false);
        assert_eq!(rest(&mut d).0, 0.0);
        hub.made.connected.set(true);
        assert_eq!(rest(&mut d), (1.0, 1.0));
        GUEST.set(GUEST.get().map(|g| (g.0, g.1.map(|t| t - HELLO))));
        assert_eq!(rest(&mut d).0, 0.0);
    }

    #[test]
    fn the_plate_comes_down_to_him_when_he_sleeps() {
        window::pretend_screens(Some(two()));
        for who in [pets::Who::Fox, pets::Who::Pigeon] {
            pets::choose(who, false);
            let hub = Stage::new();
            let mut d = Desk::new(&hub);
            d.carry((1300, 600));
            d.mouse = (100, 100);
            d.wait(2.0);
            let awake = d.view.seen.plan.small.bottom();
            *hub.loud.borrow_mut() = Some(Box::new(|v| v.programs.clear()));
            d.wait(40.0);
            let p = &d.view.seen.plan;
            let lies = used(&pets::draw(&Pose { doing: Doing::Sleep(60.0), mood: crate::fox::Mood::Asleep, ..Default::default() }).pic).unwrap();
            assert!(p.small.bottom() > awake + 8.0 && lies.3 > lies.1, "{who:?}: from {awake} to {}", p.small.bottom());
            // It doesn't lie on him either.
            assert!(p.small.bottom() <= -d.view.high * fine(p.scale) + 0.1);
            // At the upper edge it's below him, and stays there.
            hub.loud.take();
            d.carry((1300, 5));
            d.mouse = (100, 900);
            d.wait(2.0);
            let side = d.view.seen.plan.small.y;
            *hub.loud.borrow_mut() = Some(Box::new(|v| v.programs.clear()));
            d.wait(40.0);
            assert!(side > 0.0 && d.view.scene.sleeps() && d.view.seen.plan.small.y == side, "{who:?}: {side} {:?}", d.view.seen.plan.small);
        }
        pets::choose(pets::Who::Fox, false);
    }

    #[test]
    fn every_answer_in_the_settings_does_what_it_says() {
        use crate::settings::{Book, stage::Robot};
        hold_back(false);
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        hub.change(&mut |s| s.look.floating_fox = true);
        let mut b = Book::new(hub.clone(), Page::Look);
        let mut r = Robot::new(&mut b, 868.0, 1900.0);
        r.wait(0.3);
        let on = |r: &Robot| (0..4).filter(|i| r.node(&format!("numbers/when/{i}")).is_some_and(|n| n.on == Some(true))).collect::<Vec<_>>();
        // On the taskbar he shows nothing until the mouse is near, or everything.
        assert!(r.node("numbers/when/1").is_some() && r.node("numbers/when/2").is_none());
        assert_eq!(on(&r), [1]);
        // On his carpet there is the limit alone as well, and that's how it begins.
        hub.change(&mut |s| s.look.fox_at = Some(Perch { screen: "one".into(), x: 0.5, y: 0.5 }));
        r.wait(0.3);
        assert_eq!(on(&r), [0]);
        for (i, want) in [(1, Some(true)), (2, Some(false)), (0, None)] {
            assert!(r.click(&format!("numbers/when/{i}")));
            r.wait(0.1);
            assert_eq!((hub.settings().look.fox_numbers, on(&r)), (want, vec![i]));
        }
    }

    #[test]
    fn he_only_costs_something_when_something_happens() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        *hub.loud.borrow_mut() = Some(Box::new(|v| v.programs.iter_mut().for_each(|p| p.playing = false)));
        let mut d = Desk::new(&hub);
        d.wait(40.0);
        assert!(d.view.scene.sleeps());
        let n = d.drawn;
        d.wait(20.0);
        assert!(d.drawn - n < 20 * 5, "asleep: {} pictures in 20 s", d.drawn - n);
        // Nothing moves, nothing is drawn.
        window::style(&DAY, true);
        d.wait(3.0);
        let n = d.drawn;
        d.wait(60.0);
        assert!(d.drawn - n <= 1, "still: {} pictures in a minute", d.drawn - n);
        // But he can be carried, and is there at once.
        d.mouse = d.middle("fox");
        d.down();
        d.go((1000, 500), 0.3);
        d.up();
        let at = d.foot();
        d.wait(2.0);
        assert!(near(d.foot(), at, 1.0) && near(at, below((1000, 500), 1.5), 5.0), "{at:?}");
    }

    #[test]
    fn whoever_loses_the_mouse_leaves_him_there() {
        window::pretend_screens(Some(two()));
        let hub = Stage::new();
        let mut d = Desk::new(&hub);
        d.mouse = d.middle("fox");
        d.down();
        d.go((1000, 600), 0.3);
        // As Alt+Tab does it.
        d.mem.let_go();
        d.held = false;
        d.wait(1.5);
        assert!(near(d.foot(), below((1000, 600), 1.5), 5.0), "{:?}", d.foot());
        d.go((200, 200), 0.3);
        d.wait(0.5);
        assert!(near(d.foot(), below((1000, 600), 1.5), 5.0), "he doesn't follow a mouse that has let him go");
    }

    #[test]
    fn over_the_edge_of_the_panel_he_is_out() {
        use crate::{panel::Panel, settings::stage::Robot};
        hold_back(false);
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(1.0);
        let at = r.node("fox").unwrap().seen.center();
        r.mem.pointer = Some(at);
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        let mut x = at.0;
        while x > -10.0 {
            x -= 8.0;
            r.mem.pointer = Some((x, at.1));
            r.step(1.0 / 60.0, Input::None);
            assert!(!carried() || x < -EDGE_OF_PANEL);
        }
        r.mem.pointer = Some((-30.0, at.1));
        r.step(1.0 / 60.0, Input::None);
        assert!(carried() && hub.settings().look.floating_fox);
        r.step(1.0 / 60.0, Input::None);
        assert!(r.node("fox").is_none(), "there is only one");
        // Brought back: he falls onto the plank as if nothing had happened.
        CARRIED.set(false);
        BACK.set(Some((120.0, 70.0)));
        r.mem.let_go();
        r.mem.pointer = None;
        r.step(1.0 / 60.0, Input::None);
        let up = r.node("fox").unwrap().seen;
        r.wait(1.5);
        let down = r.node("fox").unwrap().seen;
        assert!((down.x + down.w / 2.0 - 120.0).abs() < 8.0 && down.bottom() > up.bottom(), "{up:?} {down:?}");
    }
    const EDGE_OF_PANEL: f32 = 10.0;

    #[test]
    fn held_back_everything_is_as_before() {
        use crate::{panel::Panel, settings::{Book, stage::Robot}};
        hold_back(true);
        let hub = Stage::new();
        hub.change(&mut |s| s.look.floating_fox = true);
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(1.0);
        let at = r.node("fox").unwrap().seen.center();
        r.mem.pointer = Some(at);
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        for x in [100.0, 0.0, -80.0, -300.0] {
            r.mem.pointer = Some((x, at.1));
            r.wait(0.2);
            let n = r.node("fox").unwrap().seen;
            assert!(!carried() && n.x + n.w / 2.0 > 0.0, "the panel keeps him: {n:?}");
        }
        r.step(0.02, Input::Up);
        r.mem.pointer = None;
        r.wait(2.0);
        assert!(r.node("fox").unwrap().seen.x >= 0.0);
        // And nobody hears about it in the settings.
        let mut b = Book::new(hub.clone(), Page::Look);
        b.unfold();
        let mut r = Robot::new(&mut b, 868.0, 700.0);
        r.wait(0.2);
        assert!(r.node("floating").is_some());
        assert!(!r.mem.nodes.iter().any(|n| n.id.starts_with("numbers/") || n.id.starts_with("place/")));
        assert_eq!(hub.settings().look.fox_at, None);
    }

    #[test]
    fn a_place_is_the_same_after_it_was_saved() {
        let all = two();
        for x in (-1900..2500).step_by(170) {
            for y in (210..1270).step_by(90) {
                let of = |f: (f32, f32)| perch((f.0, f.1 - 60.0), f, &all);
                let mut l = Looks { fox_at: of((x as f32, y as f32)), ..Default::default() };
                let a = seat(&l, &all).unwrap();
                l.fox_at = of(a.foot);
                let b = seat(&l, &all).unwrap();
                assert!(near(a.foot, b.foot, 1.0) && a.stands == b.stands && a.screen == b.screen, "{x} {y}: {a:?} {b:?}");
            }
        }
    }
}
