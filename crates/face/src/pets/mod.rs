//! The animal that looks after your ears: the fox, or the pigeon that somebody has found. Everything here is drawn in fine dots
//! (`Ui::fine`, two thirds of a normal one), and placed by the point on the ground below the middle of its body, so that no picture
//! has to know how big another one is.
pub use crate::fox::{Mood, Wears};
use base::t;
use kit::{Sprite, Ui};
use std::cell::Cell;

mod dots;
mod fox;
pub mod icons;
mod memory;
mod pigeon;
#[cfg(test)]
mod tests;

/// Which one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Who {
    #[default]
    Fox,
    Pigeon,
}

/// What the body does. A number is the time in seconds since it began, unless it says something else.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Doing {
    #[default]
    Sit,
    /// It has been quiet for a while: it makes itself comfortable and stays like that. The fox lays his tail around his feet.
    Quiet(f32),
    /// Lies down, curls up and sleeps.
    Sleep(f32),
    /// Through the air to another place: how much of the way is done, 0 to 1.
    Leap(f32),
    /// Back on the ground after a leap that hit something loud.
    Stomp(f32),
    /// Somebody holds it up. How it swings: -1 left, 0 still, 1 right. The hand is [`scruff`] dots above `foot`, at `mid`.
    Held(f32),
    /// Let go above the ground.
    Fall(f32),
    /// Back on its feet.
    Land(f32),
    /// Step by step: 0 to 1 is two steps, then it begins again.
    Walk(f32),
    /// A little habit when nothing else happens: which one, and since when. [`habit`] says how long each lasts.
    Habit(u8, f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub doing: Doing,
    /// How it feels, for the face. `Mood::Asleep` is the same as `Doing::Sleep`.
    pub mood: Mood,
    /// Its own clock in seconds. Breathing, blinking, the tail and the ears follow from it. 0 = holds still.
    pub t: f32,
    /// Where it looks, -1 to 1: left and right, up and down.
    pub look: (f32, f32),
    /// The head goes with the music: 0 up, 1 down.
    pub nod: f32,
    pub wears: Wears,
    /// It faces left. Otherwise right.
    pub left: bool,
}

/// A picture, and where in it the point on the ground is: `mid` = column, `foot` = first row below its feet.
pub struct Drawn {
    pub pic: Sprite,
    pub mid: i32,
    pub foot: i32,
}
impl Drawn {
    /// Puts it into another picture, standing at column `x` on row `ground`.
    pub fn stand(&self, on: &mut Sprite, x: i32, ground: i32) {
        on.put(&self.pic, x - self.mid, ground - self.foot);
    }
    /// Puts it into a window, in units: the middle of its body at `at.0`, its feet on the line `at.1`. It moves in whole dots, counted
    /// from `corner`.
    pub fn show(&self, ui: &mut Ui, at: (f32, f32), corner: (f32, f32)) {
        let f = ui.fine();
        let whole = |v: f32, from: f32| from + ((v - from) / f).round() * f;
        ui.sprite_fine(&self.pic, whole(at.0, corner.0) - self.mid as f32 * f, whole(at.1, corner.1) - self.foot as f32 * f);
    }
}

thread_local!(static NOW: Cell<(Who, bool)> = const { Cell::new((Who::Fox, false)) });
/// Who is shown everywhere from now on, and whether with sunglasses.
pub fn choose(who: Who, glasses: bool) {
    NOW.set((who, glasses));
    base::words::pigeon(who == Who::Pigeon);
}
pub fn chosen() -> (Who, bool) {
    NOW.get()
}
/// What it's called.
pub fn name() -> &'static str {
    called(chosen().0)
}
/// What this one is called, whoever is chosen.
pub fn called(who: Who) -> &'static str {
    base::words::literally(|| match who {
        Who::Fox => t!("The fox"),
        Who::Pigeon => t!("The pigeon"),
    })
}

/// Sitting, from the ground to the highest tip, and from the left edge to the right one.
pub fn size(who: Who) -> (i32, i32) {
    match who {
        Who::Fox => (53, 46),
        Who::Pigeon => (42, 41),
    }
}
/// How many dots above its feet the hand is that holds it up.
pub fn scruff(who: Who) -> i32 {
    match who {
        Who::Fox => 45,
        Who::Pigeon => 43,
    }
}
/// How long habit number `n` lasts. `None` = there is no such habit.
pub fn habit(who: Who, n: u8) -> Option<f32> {
    let all = if who == Who::Fox { &fox::HABITS } else { &pigeon::HABITS };
    all.get(n as usize).copied()
}

/// The one that is chosen.
pub fn draw(p: &Pose) -> Drawn {
    let (who, glasses) = chosen();
    draw_as(who, glasses, p)
}
pub fn draw_as(who: Who, glasses: bool, p: &Pose) -> Drawn {
    match who {
        Who::Fox => fox::draw(p),
        Who::Pigeon => pigeon::draw(p, glasses),
    }
}
/// Size of [`face`].
pub const FACE: (i32, i32) = (36, 29);
/// Only the face of the one that is chosen, for notes. The head is always at the same place, and its chin on the lowest row.
pub fn face(mood: Mood) -> Sprite {
    match chosen() {
        (Who::Fox, _) => fox::face(mood),
        (Who::Pigeon, glasses) => pigeon::face(mood, glasses),
    }
}

// The secret pigeon, small and far away.

/// It flies across the sky. Its wings follow from the clock `t`, `left` = it flies to the left.
pub fn flying(t: f32, left: bool) -> Drawn {
    pigeon::flying(t, left)
}
/// It sits on something and folds its wings.
pub fn perched(left: bool) -> Drawn {
    pigeon::perched(left)
}
/// A feather on its way down: `t` in seconds. At 0 it lies on the ground.
pub fn feather(t: f32) -> Drawn {
    pigeon::feather(t)
}
