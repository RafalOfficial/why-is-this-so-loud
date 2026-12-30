//! The secret. Now and then a pigeon crosses the sky of the panel, and whoever catches it has it for good: from then on it looks after
//! the ears, if one likes. Until then nothing anywhere mentions it.
use crate::{
    cards,
    fox::{Mood, Wears},
    pets::{self, Doing, Pose, Who},
};
use base::{Hub, hub::Show, t};
use kit::*;
use std::{cell::Cell, f32::consts::PI, rc::Rc};

/// From one side of the sky to the other, in seconds.
const ACROSS: f32 = 6.5;
/// It comes and goes this far outside of the picture, in units.
const OUTSIDE: f32 = 34.0;
/// With the mouse this close, in units, it slows down and looks.
const NEAR: f32 = 80.0;
/// So much around its picture counts as caught, too.
const REACH: f32 = 8.0;
/// When nothing may move it sits there for so many seconds.
const SITS: f32 = 15.0;

/// Where things are in the window, in units: the scene, and him in it. And what time it is there.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// Seconds since the last picture, and his own clock, from the scene.
    pub dt: f32,
    pub clock: f32,
    pub scene: Rect,
    /// Further to the right the sign with the limit stands.
    pub free: f32,
    pub him: Rect,
    /// The carpet with the sign, which one pulls.
    pub plank: Rect,
    /// Where a bird can sit down.
    pub perch: (f32, f32),
}

#[derive(Debug, Default)]
enum State {
    /// It never comes: it was found long ago, or this is only a picture.
    #[default]
    Never,
    /// It comes in so many seconds.
    Waits(f32),
    Flies(Air),
    /// On its perch, since so many seconds.
    Sits(f32),
    /// Somebody has caught it.
    Comes(Act),
}
#[derive(Debug)]
struct Air {
    t: f32,
    /// How far below the upper edge it flies, in units. It stays there, also when he wakes up and gets taller meanwhile.
    low: f32,
    /// How much of the way is done, 0 to 1, and how fast it is: 1 = nobody bothers it.
    way: f32,
    pace: f32,
    /// It flies to the left, and it looks to the left.
    left: bool,
    faces: bool,
}
/// The two meet, and change places.
#[derive(Debug)]
struct Act {
    t: f32,
    /// Where it was caught, and which way it flew.
    from: (f32, f32),
    left: bool,
    /// The middle of the fox, and of the place next to him.
    fox: f32,
    beside: f32,
}
// The moments of it, in seconds.
const DOWN: f32 = 0.55;
const LANDS: f32 = 1.3;
const DRESSES: f32 = 2.6;
const DRESSED: f32 = 3.2;
const LEAVES: f32 = 4.1;
const GONE: f32 = 4.75;
const MOVES: f32 = 5.2;
const OVER: f32 = 5.5;

#[derive(Debug, Default)]
pub struct Flight {
    state: State,
    /// The note about it is still to come.
    news: bool,
    /// The bird in the sky or on the carpet, in the dots of the scene, which draws it with its next picture: far away it is behind him.
    pub bird: Option<Bird>,
}
#[derive(Clone, Debug)]
pub struct Bird {
    pub pic: Sprite,
    pub x: i32,
    pub y: i32,
    /// It sits on the carpet, and isn't far away.
    pub here: bool,
}

thread_local! {
    /// So often the panel was opened since it was seen last.
    static MISSED: Cell<u32> = const { Cell::new(0) };
}
/// 0 to 1, and nobody knows what comes next.
pub fn dice() -> f32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64 / 100;
    ((t.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f32 / (1u64 << 24) as f32).clamp(0.0, 0.9999)
}
/// It comes at one of three openings, at the third one for sure. Otherwise only whoever stays sees it.
fn soon(missed: u32, dice: f32) -> bool {
    missed >= 2 || dice < 1.0 / 3.0
}

impl Flight {
    /// The panel was opened, and somebody looks at its sky.
    pub fn opened() -> Flight {
        // The tests of the whole app look at every widget, and none may come by itself.
        if base::lab::lab().on() && std::env::var_os("WL_PIGEON").is_none() {
            return Flight::default();
        }
        Flight::next()
    }
    fn next() -> Flight {
        let missed = MISSED.get();
        let comes = soon(missed, dice());
        // Whoever closes the panel before it came hasn't seen it: then it comes the next time.
        MISSED.set(if comes { 2 } else { missed + 1 });
        Flight::after(if comes { 2.0 + 3.0 * dice() } else { 55.0 + 10.0 * dice() })
    }
    /// It comes in so many seconds.
    pub fn after(secs: f32) -> Flight {
        Flight { state: State::Waits(secs), ..Default::default() }
    }
    /// The window is gone. What the note says is said anyway.
    pub fn closed(&mut self, hub: &Rc<dyn Hub>) {
        self.state = State::Never;
        self.tell(hub);
    }
    fn tell(&mut self, hub: &Rc<dyn Hub>) {
        if std::mem::take(&mut self.news) {
            let hub = hub.clone();
            window::defer(move || cards::show_asked(hub, Show::Say(t!("The pigeon looks after your ears now. You can change that in the settings, under Look.").into()), crate::icon_place()));
        }
    }
    /// Somebody has caught it, and the two are changing places.
    pub fn busy(&self) -> bool {
        matches!(self.state, State::Comes(_))
    }
    /// Where it is worth a look, if it's in the sky.
    pub fn seen_at(&self, p: &Place) -> Option<(f32, f32)> {
        match &self.state {
            State::Flies(a) => Some(at(a, p)).filter(|q| q.0 > p.scene.x && q.0 < p.scene.right()),
            _ => None,
        }
    }

    /// One picture of it, over the scene. While it is [`Flight::busy`], he is part of what happens here.
    pub fn step(&mut self, ui: &mut Ui, hub: &Rc<dyn Hub>, p: &Place, wears: Wears) {
        let set = hub.settings();
        self.bird = None;
        if let State::Never = self.state {
            return;
        }
        if !matches!(self.state, State::Comes(_)) && (set.look.pigeon_found || !set.set_up || window::find("first-run").is_some()) {
            if set.look.pigeon_found {
                self.state = State::Never;
            }
            return;
        }
        let old = ui.c.clip(ui.px(p.scene));
        self.act(ui, hub, p, wears);
        ui.c.unclip(old);
    }

    fn act(&mut self, ui: &mut Ui, hub: &Rc<dyn Hub>, p: &Place, wears: Wears) {
        let (dt, corner) = (p.dt, (p.scene.x, p.scene.y));
        match &mut self.state {
            State::Never => {}
            State::Waits(rest) => {
                *rest -= dt;
                if *rest <= 0.0 {
                    MISSED.set(0);
                    let left = dice() < 0.5;
                    self.state = if ui.still { State::Sits(0.0) } else { State::Flies(Air { t: 0.0, low: (p.scene.h * 0.28).min((p.him.y - p.scene.y - 16.0).max(34.0)), way: 0.0, pace: 1.0, left, faces: left }) };
                }
            }
            State::Sits(t) => {
                *t += dt;
                let over = *t > SITS || !ui.still;
                let bird = pets::perched(false);
                self.bird = Some(in_scene(ui, &bird, p.perch, corner, true));
                if touched(ui, p, &bird, p.perch, 0.0) {
                    // Nothing moves, so it is simply there.
                    self.catch(hub);
                    self.state = State::Never;
                    self.tell(hub);
                } else if over {
                    self.state = State::Waits(50.0 + 20.0 * dice());
                }
            }
            State::Flies(a) => {
                let here = at(a, p);
                let mouse = ui.mem.pointer.filter(|m| !ui.held() && p.scene.has(m.0, m.1));
                let near = mouse.is_some_and(|m| (m.0 - here.0).hypot(m.1 - here.1) < NEAR);
                a.pace += (if near { 0.3 } else { 1.0 } - a.pace) * (1.0 - (-dt * 7.0).exp());
                a.t += dt;
                a.way += dt / ACROSS * a.pace;
                // It looks at the mouse, and doesn't turn around for every trembling of a hand.
                match mouse.filter(|m| near && (m.0 - here.0).abs() > 9.0) {
                    Some(m) => a.faces = m.0 < here.0,
                    None if !near => a.faces = a.left,
                    None => {}
                }
                let (here, left, over) = (at(a, p), a.left, a.way >= 1.0 || ui.still);
                let bird = pets::flying(a.t, a.faces);
                self.bird = Some(in_scene(ui, &bird, here, corner, false));
                // He and the carpet are nearer: whoever wants to stroke him or to pull the sign gets what they want.
                let taken = ui.mem.pointer.is_some_and(|m| p.him.has(m.0, m.1) || p.plank.has(m.0, m.1));
                if !taken && touched(ui, p, &bird, here, REACH) {
                    self.catch(hub);
                    // Next to him, where there is more room.
                    let fox = p.him.x + p.him.w / 2.0;
                    let away = (pets::size(Who::Fox).0 + pets::size(Who::Pigeon).0) as f32 / 2.0 * ui.fine() + 4.0;
                    let beside = if p.free - fox > fox - p.scene.x { fox + away } else { fox - away };
                    self.state = if ui.still { State::Never } else { State::Comes(Act { t: 0.0, from: here, left, fox, beside }) };
                    if ui.still {
                        self.tell(hub);
                    }
                } else if over {
                    self.state = State::Waits(50.0 + 20.0 * dice());
                }
            }
            State::Comes(a) => {
                a.t += dt;
                let (t, over) = (a.t, a.t >= OVER || ui.still);
                meet(ui, a, p, wears);
                if t > DRESSED || over {
                    self.tell(hub);
                }
                if over {
                    self.state = State::Never;
                }
            }
        }
    }

    fn catch(&mut self, hub: &Rc<dyn Hub>) {
        hub.change(&mut |s| (s.look.pigeon_found, s.look.pigeon, s.look.pigeon_glasses) = (true, true, true));
        self.news = true;
    }
}

/// The same picture for the scene to draw.
fn in_scene(ui: &Ui, bird: &pets::Drawn, at: (f32, f32), corner: (f32, f32), here: bool) -> Bird {
    let f = ui.fine();
    let dot = |a: f32, from: f32| ((a - from) / f).round() as i32;
    Bird { pic: bird.pic.clone(), x: dot(at.0, corner.0) - bird.mid, y: dot(at.1, corner.1) - bird.foot, here }
}
/// Its place on the way across the sky: gently up and down, in front of the sun or the moon, and above his ears where there is room.
fn at(a: &Air, p: &Place) -> (f32, f32) {
    let s = p.scene;
    let x = s.x - OUTSIDE + (s.w + 2.0 * OUTSIDE) * a.way;
    (if a.left { 2.0 * s.x + s.w - x } else { x }, s.y + a.low + (a.t * 2.0).sin() * 9.0 + (a.t * 5.0).sin() * 2.0)
}
/// Somebody has caught it: with the mouse as soon as the button is down, because it doesn't wait.
fn touched(ui: &mut Ui, p: &Place, bird: &pets::Drawn, at: (f32, f32), reach: f32) -> bool {
    let f = ui.fine();
    let r = Rect::new(at.0 - bird.mid as f32 * f, at.1 - bird.foot as f32 * f, bird.pic.w as f32 * f, bird.pic.h as f32 * f);
    let r = Rect::new(r.x - reach, r.y - reach, r.w + 2.0 * reach, r.h + 2.0 * reach).cut(p.scene);
    if r.w <= 0.0 {
        return false;
    }
    let t = ui.touch("pigeon", r, Node::new(Role::Button, t!("A pigeon")));
    let hit = t.clicked || t.down;
    if hit {
        ui.mem.let_go();
    }
    hit
}

fn part(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}
/// It comes down next to him, they look at each other, it puts its sunglasses on, and he leaves his place to it.
fn meet(ui: &mut Ui, a: &Act, p: &Place, wears: Wears) {
    let (t, f) = (a.t, ui.fine());
    let corner = (p.scene.x, p.scene.y);
    let ground = p.him.bottom();
    let home = p.him.x + p.him.w / 2.0;
    let to_left = a.beside < a.fox;

    // The fox: he looks up, then at it, is happy with it, and hops away.
    let pose = Pose { t: p.clock, wears, left: to_left, ..Default::default() };
    if t < LEAVES {
        let bird = if t < DOWN { (a.from.0, a.from.1 - 200.0 * t) } else { (a.beside, ground - 40.0 - 160.0 * (1.0 - part(t, DOWN, LANDS))) };
        let look = (((bird.0 - a.fox) / 90.0).clamp(-1.0, 1.0), ((bird.1 - ground + 45.0) / 60.0).clamp(-1.0, 1.0));
        let mood = if t < 0.35 { Mood::Wide } else if t > DRESSED { Mood::Happy } else { Mood::Calm };
        pets::draw_as(Who::Fox, false, &Pose { mood, look, ..pose }).show(ui, (a.fox, ground), corner);
    } else if t < GONE {
        let k = part(t, LEAVES, GONE);
        let edge = if to_left { p.scene.right() + 60.0 } else { p.scene.x - 60.0 };
        let y = ground - (k * PI).sin() * 46.0 + k * k * 30.0;
        pets::draw_as(Who::Fox, false, &Pose { doing: Doing::Leap(k), mood: Mood::Happy, left: !to_left, ..pose }).show(ui, (a.fox + (edge - a.fox) * k, y), corner);
    }

    // The pigeon: up and out of the picture, and down again, close now and as big as he is.
    if t < DOWN {
        let k = part(t, 0.0, DOWN);
        let x = a.from.0 + if a.left { -1.0 } else { 1.0 } * 40.0 * k;
        pets::flying(t * 1.8, a.left).show(ui, (x, a.from.1 + 14.0 * (k * PI * 2.0).sin() - (a.from.1 - p.scene.y + 40.0) * k * k), corner);
    } else {
        // Every animal has its own clock.
        let pose = Pose { t: p.clock + 500.0, left: !to_left, ..Default::default() };
        let (x, y, doing, left) = if t < LANDS {
            let k = part(t, DOWN, LANDS);
            let out = 1.0 - (1.0 - k) * (1.0 - k);
            let from = a.beside + if to_left { -70.0 } else { 70.0 };
            (from + (a.beside - from) * out, p.scene.y - 20.0 + (ground - p.scene.y + 20.0) * out, Doing::Leap(k), !to_left)
        } else if t < GONE {
            (a.beside, ground, if t < LANDS + 0.35 { Doing::Land(t - LANDS) } else { Doing::Sit }, !to_left)
        } else if t < MOVES {
            let k = part(t, GONE, MOVES);
            (a.beside + (home - a.beside) * k, ground - (k * PI).sin() * 34.0, Doing::Leap(k), !to_left)
        } else {
            (home, ground, Doing::Land(t - MOVES), false)
        };
        let mood = if t > DRESSED && t < LEAVES { Mood::Happy } else { Mood::Calm };
        let pose = Pose { doing, mood, left, wears: if t < GONE { Wears::Nothing } else { wears }, look: if t < GONE { (if to_left { 1.0 } else { -1.0 }, 0.0) } else { (0.0, 0.0) }, ..pose };
        let bird = pets::draw_as(Who::Pigeon, t >= DRESSED, &pose);
        bird.show(ui, (x, y), corner);
        if (DRESSES..DRESSED).contains(&t) {
            // Only the glasses: what is different with them on. They slide down from above.
            let k = part(t, DRESSES, DRESSED);
            let with = pets::draw_as(Who::Pigeon, true, &pose);
            let up = ((1.0 - k * k) * 34.0).round() * f;
            glasses(&bird, &with).show(ui, (x, y - up), corner);
        }
    }

    // The feather takes its time, and stays where it lands.
    let fall = (t - 0.1).max(0.0);
    let down = (a.from.1 + 34.0 * fall).min(ground);
    let sway = if down < ground { (fall * 3.0).sin() * 13.0 } else { 0.0 };
    pets::feather(if down < ground { fall } else { 0.0 }).show(ui, (a.from.0 + sway, down), corner);
}
fn glasses(without: &pets::Drawn, with: &pets::Drawn) -> pets::Drawn {
    let mut s = with.pic.clone();
    let (dx, dy) = (without.mid - with.mid, without.foot - with.foot);
    for y in 0..s.h {
        for x in 0..s.w {
            if without.pic.at(x + dx, y + dy) == s.at(x, y) {
                s.clear(x, y);
            }
        }
    }
    pets::Drawn { pic: s, mid: with.mid, foot: with.foot }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        panel::Panel,
        settings::stage::{Robot, Stage},
    };

    /// A panel with a sky in which it comes after a moment. Everything moves.
    fn panel(hub: &Rc<Stage>) -> Panel {
        let mut p = Panel::new(hub.clone());
        p.flight = Flight::after(0.5);
        p
    }
    fn bird(r: &Robot) -> Option<(f32, f32)> {
        r.node("pigeon").map(|n| n.seen.center())
    }
    /// Lets it come until it is well inside of the picture.
    fn comes(r: &mut Robot) -> (f32, f32) {
        for _ in 0..120 {
            r.wait(1.0 / 30.0);
            if let Some(b) = bird(r).filter(|b| b.0 > 90.0 && b.0 < 280.0) {
                return b;
            }
        }
        panic!("it never came");
    }
    fn press(r: &mut Robot, at: (f32, f32)) {
        r.mem.pointer = Some(at);
        for i in [Input::None, Input::Down, Input::Up, Input::None] {
            r.step(0.02, i);
        }
    }

    #[test]
    fn the_third_opening_at_the_latest() {
        assert!(soon(0, 0.2) && !soon(0, 0.5) && !soon(1, 0.9) && soon(2, 0.99));
        MISSED.set(0);
        for _ in 0..60 {
            let mut empty = 0;
            // Nobody waits long enough here to see it, so from the first one on that has it, every opening has it.
            while let State::Waits(t) = Flight::next().state {
                if t < 6.0 {
                    assert!(t >= 2.0);
                    break;
                }
                assert!((55.0..65.0).contains(&t));
                empty += 1;
                assert!(empty <= 2);
            }
            assert!(matches!(Flight::next().state, State::Waits(t) if t < 5.1));
            MISSED.set(0);
        }
        let n = (0..3000).map(|_| dice()).filter(|d| (0.0..1.0).contains(d)).count();
        assert_eq!(n, 3000);
    }

    #[test]
    fn it_can_be_caught_and_stays() {
        let hub = Stage::new();
        let mut p = panel(&hub);
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        assert!(bird(&r).is_none());
        let at = comes(&mut r);
        press(&mut r, at);
        let l = hub.settings().look.clone();
        assert!(l.pigeon_found && l.pigeon && l.pigeon_glasses);
        // Nobody else gets the click, and it doesn't come a second time.
        assert!(!hub.sent().iter().any(|c| c.contains("Loudness(")), "{:?}", hub.sent());
        r.mem.pointer = None;
        for _ in 0..70 {
            r.wait(1.0);
            assert!(bird(&r).is_none());
        }
        assert!(r.node("fox").is_some());
    }

    /// It is far away, behind him and the carpet: whoever strokes him strokes him, also when it flies by there.
    #[test]
    fn whoever_strokes_him_doesnt_catch_it() {
        for limit in [72.0, 92.0] {
            let hub = Stage::new();
            hub.made.loudness.set(limit);
            let mut p = panel(&hub);
            let mut r = Robot::new(&mut p, 372.0, 720.0);
            r.still = false;
            let mut met = 0;
            for _ in 0..260 {
                r.wait(1.0 / 30.0);
                let him = r.node("fox").unwrap().seen;
                if let Some(b) = bird(&r).filter(|b| (b.0 - him.center().0).abs() < 30.0) {
                    met += 1;
                    let at = (b.0.clamp(him.x + 4.0, him.right() - 4.0), him.y + 6.0);
                    press(&mut r, at);
                    r.mem.pointer = None;
                }
            }
            assert!(met > 0 && !hub.settings().look.pigeon_found, "at {limit} dB, met {met} times");
        }
    }

    #[test]
    fn the_mouse_makes_it_curious() {
        let hub = Stage::new();
        let mut p = panel(&hub);
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        let way = |r: &mut Robot, near: bool| {
            let from = comes(r);
            for _ in 0..30 {
                r.mem.pointer = bird(r).filter(|_| near).map(|b| (b.0 + 20.0, b.1 + 30.0));
                r.wait(1.0 / 30.0);
            }
            // With the mouse over him or the carpet nobody can catch it there.
            r.mem.pointer = None;
            r.wait(1.0 / 30.0);
            (bird(r).unwrap().0 - from.0).abs()
        };
        let slow = way(&mut r, true);
        let mut p = panel(&hub);
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        let fast = way(&mut r, false);
        assert!((55.0..80.0).contains(&fast) && slow < fast * 0.6, "{slow} and {fast} units in a second");
        // Whoever only looks leaves it alone.
        assert!(!hub.settings().look.pigeon_found);
    }

    #[test]
    fn it_needs_about_six_seconds_and_comes_again_after_a_minute() {
        let hub = Stage::new();
        let mut p = panel(&hub);
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        let (mut there, mut gone, mut high) = (0.0, 0.0, (f32::MAX, f32::MIN));
        let scene = r.node("scene").unwrap().seen;
        while there == 0.0 || bird(&r).is_some() {
            r.wait(1.0 / 30.0);
            if let Some(n) = r.node("pigeon") {
                there += 1.0 / 30.0;
                high = (high.0.min(n.rect.y), high.1.max(n.rect.bottom()));
            }
            assert!(there < 9.0);
        }
        assert!((5.5..7.2).contains(&there), "{there} s");
        assert!(high.0 > scene.y - 1.0 && high.1 < scene.y + scene.h * 0.62, "{high:?} in {scene:?}");
        while bird(&r).is_none() {
            r.wait(0.25);
            gone += 0.25;
            assert!(gone < 75.0);
        }
        assert!(gone > 45.0, "again after {gone} s");
    }

    #[test]
    fn it_never_comes_when_it_is_known_or_nobody_is_set_up() {
        for found in [true, false] {
            let hub = Stage::new();
            hub.change(&mut |s| (s.look.pigeon_found, s.set_up) = (found, found));
            let mut p = panel(&hub);
            let mut r = Robot::new(&mut p, 372.0, 760.0);
            r.still = false;
            for _ in 0..100 {
                r.wait(0.1);
                assert!(bird(&r).is_none(), "found: {found}");
            }
        }
    }

    #[test]
    fn without_movement_it_sits_and_waits() {
        let hub = Stage::new();
        let mut p = panel(&hub);
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(1.0);
        let at = bird(&r).unwrap();
        r.wait(3.0);
        assert_eq!(bird(&r), Some(at), "it doesn't move");
        r.wait(14.0);
        assert_eq!(bird(&r), None, "and it leaves again");
        let mut p = panel(&hub);
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(1.0);
        press(&mut r, at);
        assert!(hub.settings().look.pigeon);
        r.wait(1.0);
        assert!(bird(&r).is_none() && r.node("fox").is_some());
    }

    #[test]
    fn a_hand_on_the_plank_catches_nothing() {
        let hub = Stage::new();
        let mut p = panel(&hub);
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(0.3);
        let plank = r.node("loudness").unwrap().seen;
        r.mem.pointer = Some((plank.right() - 14.0, plank.y + 6.0));
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        for _ in 0..200 {
            if let Some(b) = bird(&r) {
                r.mem.pointer = Some(b);
            }
            r.step(1.0 / 30.0, Input::None);
        }
        r.step(0.02, Input::Up);
        assert!(!hub.settings().look.pigeon_found);
    }
}
