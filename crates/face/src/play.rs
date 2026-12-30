//! Playing with the animal in the panel. Its eyes follow the mouse, one can pick it up by the scruff and let it go again, and a double
//! click makes it do one of its habits. Whatever it does, the limit stays where it is.
use crate::{
    flight::{Place, dice},
    fox::{Mood, Wears},
    pets::{self, Doing, Pose, Who},
};
use kit::*;
use std::f32::consts::PI;

/// A hand may tremble this much, in units, and it's still a click.
const TREMBLE: f32 = 5.0;
/// Two clicks within so many seconds are a double click.
const TWICE: f64 = 0.45;
/// Units per second, every second.
const FALLS: f32 = 1700.0;
/// Whoever falls deeper than this is a little offended.
const DEEP: f32 = 75.0;
/// Back up from below.
const JUMPS: f32 = 0.45;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    /// Where it belongs. The scene draws it.
    #[default]
    Home,
    Held,
    /// Speed, and how far down it is from where it was let go.
    Falls(f32, f32),
    /// To its place, from where, since when.
    Jumps((f32, f32), f32),
    /// On its feet again, since when, and offended.
    Lands(f32, bool),
    Habit(u8, f32),
}

/// What the scene has to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// Somebody strokes it.
    Stroked,
    /// It came down here: a part of the way from the left edge of the scene to the right one.
    Sits(f32),
}

/// How something swings that hangs from a hand.
#[derive(Clone, Copy, Debug, Default)]
pub struct Swing {
    v: f32,
    speed: f32,
}
impl Swing {
    /// The hand moves with `pace` units per second. -1 to 1, and it hangs behind.
    pub fn step(&mut self, pace: f32, dt: f32) -> f32 {
        let to = (-pace / 520.0).clamp(-1.0, 1.0);
        for _ in 0..4 {
            self.speed += (120.0 * (to - self.v) - 6.0 * self.speed) * dt / 4.0;
            self.v += self.speed * dt / 4.0;
        }
        self.v = self.v.clamp(-1.2, 1.2);
        self.v.clamp(-1.0, 1.0)
    }
}

#[derive(Debug, Default)]
pub struct Play {
    state: State,
    /// The middle of its body and its feet, in units, while it isn't at home. It moves in the dots of the scene, from this corner on.
    at: (f32, f32),
    corner: (f32, f32),
    /// Where the button went down on it.
    press: Option<(f32, f32)>,
    /// Where the hand is, and how far away from it it still is after it was picked up.
    hand: (f32, f32),
    slack: (f32, f32),
    /// He was out on the screen, and now he comes home.
    enters: bool,
    swing: Swing,
    swings: f32,
    tapped: Option<f64>,
    last: Option<u8>,
    eyes: Eyes,
    #[cfg(test)]
    pub strokes: usize,
}

impl Play {
    #[cfg(test)]
    pub fn habit(&self) -> bool {
        matches!(self.state, State::Habit(..))
    }
    /// The scene leaves it out.
    pub fn away(&self) -> bool {
        self.enters || self.state != State::Home
    }
    /// It isn't here yet.
    pub fn enters(&self) -> bool {
        self.enters
    }
    pub fn held(&self) -> bool {
        self.state == State::Held
    }
    /// Where one can take hold of it. `him` is its place in the scene.
    pub fn around(&self, him: Rect) -> Rect {
        match self.state {
            State::Home | State::Habit(..) | State::Lands(..) => him,
            _ => Rect::new(self.at.0 - him.w / 2.0, self.at.1 - him.h, him.w, him.h),
        }
    }
    /// It was somewhere else, and jumps into the picture with the next step.
    pub fn enter(&mut self) {
        self.enters = true;
    }
    /// Another window has held it until now, and lets it go here.
    pub fn comes_back(&mut self, ui: &Ui, hand: (f32, f32)) {
        (self.hand, self.state, self.press) = (hand, State::Held, None);
        self.at = self.hangs(ui);
    }
    /// Everything is as if nobody had touched it.
    pub fn stop(&mut self) {
        (self.state, self.press) = (State::Home, None);
    }

    /// Where its eyes go: with the mouse.
    pub fn looks(&mut self, ui: &Ui, p: &Place) -> Option<(f32, f32)> {
        self.eyes.follow(ui.mem.pointer.filter(|_| !ui.still), p.him, p.dt)
    }

    /// What the hand does with it, and one step of the clock. `f` is the touch on it.
    pub fn step(&mut self, ui: &Ui, f: Touch, p: &Place) -> Option<Does> {
        let (dt, ground, seat) = (p.dt, p.him.bottom(), p.him.x + p.him.w / 2.0);
        if self.enters && !crate::roam::lingers() {
            self.enters = false;
            if !ui.still {
                // From above, and nobody is offended by that.
                (self.at, self.state) = ((seat, p.scene.y), State::Falls(0.0, f32::MIN));
            }
        }
        let hand = ui.mem.pointer.unwrap_or(self.hand);
        let pace = if dt > 0.0 { (hand.0 - self.hand.0) / dt } else { 0.0 };
        (self.hand, self.corner) = (hand, (p.scene.x, p.scene.y));
        let mut does = None;
        if f.down {
            let from = *self.press.get_or_insert(hand);
            if self.state != State::Held && (hand.0 - from.0).hypot(hand.1 - from.1) > TREMBLE {
                if self.state == State::Home || matches!(self.state, State::Habit(..) | State::Lands(..)) {
                    self.at = (seat, ground);
                }
                let hangs = self.hangs(ui);
                self.slack = (self.at.0 - hangs.0, self.at.1 - hangs.1);
                (self.state, self.swing, self.tapped) = (State::Held, Swing::default(), None);
            }
        } else {
            self.press = None;
            if self.state == State::Held {
                let part = |x: f32| ((x - p.scene.x) / p.scene.w).clamp(0.0, 1.0);
                self.state = if ui.still {
                    does = Some(Does::Sits(part(self.at.0)));
                    State::Home
                } else if self.at.1 > ground + 3.0 {
                    // Below the plank nobody can fall onto it.
                    does = Some(Does::Sits(part(self.at.0)));
                    State::Jumps(self.at, 0.0)
                } else {
                    State::Falls(0.0, 0.0)
                };
            } else if f.clicked {
                let twice = self.tapped.take().is_some_and(|t| ui.now - t < TWICE);
                if let Some(n) = self.other().filter(|_| twice && !ui.still) {
                    (self.last, self.state) = (Some(n), State::Habit(n, 0.0));
                } else if !matches!(self.state, State::Habit(..)) {
                    does = Some(Does::Stroked);
                    #[cfg(test)]
                    {
                        self.strokes += 1;
                    }
                }
                self.tapped = (!twice).then_some(ui.now);
            }
        }
        match &mut self.state {
            State::Home => {}
            State::Held => {
                self.swings = self.swing.step(pace, dt);
                let k = (-dt * 16.0).exp();
                self.slack = (self.slack.0 * k, self.slack.1 * k);
                let hangs = self.hangs(ui);
                self.at = (hangs.0 + self.slack.0, hangs.1 + self.slack.1);
            }
            State::Falls(speed, deep) => {
                *speed += FALLS * dt;
                let step = (*speed * dt).min(ground - self.at.1).max(0.0);
                *deep += step;
                self.at.1 += step;
                // Never outside of the picture.
                self.at.0 = self.at.0.clamp(p.scene.x + 30.0, p.scene.right() - 30.0);
                if self.at.1 >= ground - 0.01 {
                    self.state = State::Lands(0.0, *deep > DEEP);
                    does = Some(Does::Sits((self.at.0 - p.scene.x) / p.scene.w));
                }
            }
            State::Jumps(from, t) => {
                *t += dt;
                let k = (*t / JUMPS).min(1.0);
                self.at = (from.0 + (seat - from.0) * k, from.1 + (ground - from.1) * k - (k * PI).sin() * 40.0);
                if k >= 1.0 {
                    self.state = State::Lands(0.0, false);
                }
            }
            State::Lands(t, cross) => {
                // There is no seat everywhere: then it hops to the next one.
                if *t == 0.0 && (seat - self.at.0).abs() > 8.0 {
                    self.state = State::Jumps((self.at.0, ground), 0.0);
                    return does;
                }
                *t += dt;
                self.at = (seat, ground);
                if *t > if *cross { 1.7 } else { 0.35 } {
                    if !*cross {
                        does = Some(Does::Stroked);
                    }
                    self.state = State::Home;
                }
            }
            State::Habit(n, t) => {
                *t += dt;
                self.at = (seat, ground);
                if ui.still || pets::habit(pets::chosen().0, *n).is_none_or(|long| *t >= long) {
                    self.state = State::Home;
                }
            }
        }
        does
    }
    /// Where it hangs, never outside of the window.
    fn hangs(&self, ui: &Ui) -> (f32, f32) {
        (self.hand.0.clamp(20.0, (ui.w - 20.0).max(20.0)), self.hand.1.clamp(6.0, (ui.h - 6.0).max(6.0)) + pets::scruff(pets::chosen().0) as f32 * ui.fine())
    }
    /// A habit, and never the one from last time.
    fn other(&self) -> Option<u8> {
        another(pets::chosen().0, self.last)
    }

    /// Draws it wherever it is, over everything else. At home the scene does that.
    /// `clock` is its own one, from the scene.
    pub fn show(&self, ui: &mut Ui, wears: Wears, clock: f32) {
        if self.state == State::Home {
            return;
        }
        let pose = Pose { wears, t: clock, ..Default::default() };
        let pose = match self.state {
            State::Held => Pose { doing: Doing::Held(self.swings), mood: Mood::Wide, ..pose },
            State::Falls(speed, _) => Pose { doing: Doing::Fall(speed / FALLS), mood: Mood::Wide, ..pose },
            State::Jumps(from, t) => Pose { doing: Doing::Leap((t / JUMPS).min(1.0)), left: self.at.0 < from.0, ..pose },
            State::Lands(t, cross) => Pose { doing: if t < 0.35 { Doing::Land(t) } else { Doing::Sit }, mood: if cross { Mood::Angry } else { Mood::Happy }, ..pose },
            State::Habit(n, t) => Pose { doing: Doing::Habit(n, t), ..pose },
            State::Home => pose,
        };
        pets::draw(&pose).show(ui, self.at, self.corner);
    }
}

/// Its eyes go with the mouse, until that rests for a while.
#[derive(Clone, Copy, Debug, Default)]
pub struct Eyes {
    mouse: Option<(f32, f32)>,
    rests: f32,
}
impl Eyes {
    /// `him` is where it is, seen from the same corner as the mouse.
    pub fn follow(&mut self, mouse: Option<(f32, f32)>, him: Rect, dt: f32) -> Option<(f32, f32)> {
        let m = mouse?;
        if self.mouse.replace(m).is_none_or(|old| (old.0 - m.0).abs() + (old.1 - m.1).abs() > 0.5) {
            self.rests = 0.0;
        }
        self.rests += dt;
        (self.rests < 6.0).then(|| toward(him, m))
    }
}
/// Which way the eyes go when something is at `m`. -1 to 1 in both directions.
pub fn toward(him: Rect, m: (f32, f32)) -> (f32, f32) {
    (((m.0 - him.x - him.w / 2.0) / 80.0).clamp(-1.0, 1.0), ((m.1 - him.y - him.h * 0.4) / 60.0).clamp(-1.0, 1.0))
}
/// Any habit but the last one.
pub fn another(who: Who, last: Option<u8>) -> Option<u8> {
    let all: Vec<u8> = (0..32).take_while(|n| pets::habit(who, *n).is_some()).filter(|n| Some(*n) != last).collect();
    all.get((dice() * all.len() as f32) as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        panel::Panel,
        settings::stage::{Robot, Stage},
    };

    fn set(h: &Stage) -> usize {
        h.sent().iter().filter(|c| c.contains("Loudness(")).count()
    }
    fn him(r: &Robot) -> Rect {
        r.node("fox").unwrap().seen
    }
    fn press(r: &mut Robot, at: (f32, f32)) {
        r.mem.pointer = Some(at);
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
    }
    fn moves(r: &mut Robot, to: (f32, f32)) {
        let from = r.mem.pointer.unwrap();
        for i in 1..=10 {
            let k = i as f32 / 10.0;
            r.mem.pointer = Some((from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k));
            r.step(1.0 / 60.0, Input::None);
        }
    }
    /// How the animal moved while nobody did anything.
    fn path(r: &mut Robot, secs: f32) -> Vec<Rect> {
        (0..(secs * 60.0) as i32).map(|_| { r.step(1.0 / 60.0, Input::None); him(r) }).collect()
    }

    #[test]
    fn it_is_picked_up_and_lands_on_the_plank_again() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(1.0);
        let home = him(&r);
        press(&mut r, home.center());
        moves(&mut r, (home.x - 50.0, home.y - 60.0));
        r.wait(0.5);
        let up = him(&r);
        assert!((up.x + up.w / 2.0 - (home.x - 50.0)).abs() < 3.0 && up.bottom() < home.bottom() - 20.0, "{home:?} {up:?}");
        r.step(0.02, Input::Up);
        r.mem.pointer = None;
        let way = path(&mut r, 1.0);
        assert!(way.windows(2).all(|w| (w[1].bottom() - w[0].bottom()).abs() < 32.0 && (w[1].x - w[0].x).abs() < 14.0), "no jumps on the way");
        let down = him(&r);
        assert!((down.bottom() - home.bottom()).abs() < 4.0 && (down.x - up.x).abs() < 5.0, "{up:?} {down:?}");
        // After a while it goes back to its favourite place, and the limit is where it was.
        r.wait(9.0);
        assert!((him(&r).x - home.x).abs() < 4.0);
        assert_eq!(set(&hub), 0, "{:?}", hub.sent());
    }

    #[test]
    fn a_click_strokes_and_a_trembling_hand_does_too() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(1.0);
        let home = him(&r);
        press(&mut r, home.center());
        moves(&mut r, (home.center().0 + 3.0, home.center().1 - 3.0));
        r.step(0.02, Input::Up);
        assert!(path(&mut r, 0.5).iter().all(|h| (h.x - home.x).abs() < 1.0 && (h.bottom() - home.bottom()).abs() < 4.0), "it stays where it is");
        assert_eq!(p.strokes(), 1);
    }

    #[test]
    fn the_plank_next_to_it_can_still_be_pulled() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(1.0);
        let (home, plank) = (him(&r), r.node("loudness").unwrap().seen);
        press(&mut r, (home.x - 12.0, plank.y + 12.0));
        moves(&mut r, (home.x + 20.0, plank.y + 50.0));
        assert!(set(&hub) > 0);
        let there = him(&r);
        assert!((there.x - home.x).abs() < 1.0, "it sits where it sat");
        r.step(0.02, Input::Up);
        // And the other way round: whoever carries it over the plank doesn't pull that.
        r.wait(1.0);
        let n = set(&hub);
        let at = him(&r).center();
        press(&mut r, at);
        moves(&mut r, (360.0, at.1 + 160.0));
        r.step(0.02, Input::Up);
        r.mem.pointer = None;
        path(&mut r, 1.5);
        assert_eq!(set(&hub), n);
        let (now, plank) = (him(&r), r.node("loudness").unwrap().seen);
        assert!(now.bottom() < plank.bottom() && now.bottom() > plank.y && now.right() < 372.0, "back up on the plank: {now:?} {plank:?}");
    }

    #[test]
    fn a_double_click_is_a_habit_and_never_the_same_twice() {
        for who in [Who::Fox, Who::Pigeon] {
            let mut last = None;
            for _ in 0..200 {
                let n = another(who, last);
                assert!(n.is_none() && last.is_none() || n != last, "{n:?} after {last:?}");
                last = n;
            }
        }
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(1.0);
        let at = him(&r).center();
        for _ in 0..2 {
            press(&mut r, at);
            r.step(0.05, Input::Up);
        }
        r.wait(0.1);
        assert_eq!((p.strokes(), p.habit()), (1, pets::habit(Who::Fox, 0).is_some()));
    }

    #[test]
    fn whoever_loses_the_mouse_lets_it_go() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.still = false;
        r.wait(1.0);
        let home = him(&r);
        press(&mut r, home.center());
        moves(&mut r, (home.x - 40.0, home.y - 40.0));
        // As a message box or Alt+Tab does it.
        r.mem.let_go();
        r.mem.pointer = None;
        path(&mut r, 1.2);
        assert!((him(&r).bottom() - home.bottom()).abs() < 4.0);
    }

    #[test]
    fn without_movement_it_only_goes_where_the_hand_goes() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(1.0);
        let home = him(&r);
        press(&mut r, home.center());
        moves(&mut r, (home.x - 50.0, home.y - 30.0));
        assert!(him(&r).bottom() < home.bottom());
        r.step(0.02, Input::Up);
        r.step(0.1, Input::None);
        r.step(0.1, Input::None);
        let now = him(&r);
        assert!((now.bottom() - home.bottom()).abs() < 5.0 && now.x < home.x - 30.0, "at once: {now:?}");
        // No habits either: they are nothing but movement.
        for _ in 0..2 {
            press(&mut r, now.center());
            r.step(0.05, Input::Up);
        }
        assert!(!p.habit());
    }

    #[test]
    fn its_eyes_follow_the_mouse() {
        let him = Rect::new(100.0, 100.0, 80.0, 70.0);
        let (x, y) = toward(him, (400.0, 0.0));
        assert_eq!((x, y), (1.0, -1.0));
        let (x, y) = toward(him, (100.0, 128.0));
        assert!((-0.6..-0.4).contains(&x) && y.abs() < 0.1);
        // Until that rests for a while. Then it has its own thoughts again.
        let mut e = Eyes::default();
        assert!((0..50).all(|_| e.follow(Some((400.0, 0.0)), him, 0.1).is_some()));
        assert!((0..50).any(|_| e.follow(Some((400.0, 0.0)), him, 0.1).is_none()));
        assert!(e.follow(Some((390.0, 0.0)), him, 0.1).is_some() && e.follow(None, him, 0.1).is_none());
    }
}
