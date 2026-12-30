//! The desert behind the list of pages and in the first run. Drawn once per size and kept.
use crate::land::{Orb, Piece};
use kit::*;

/// Rows of dots from the lower edge up to the sand in front, where the fox sits.
pub const GROUND: i32 = 9;
/// The lowest dunes there can be. Below that only the ground is left, without sun or moon.
const LOW_DUNES: i32 = 12;

pub struct Desert {
    of: Option<(Piece, bool)>,
    pic: Sprite,
    /// Where the sun stands, in percent from the left.
    pub sun: i32,
    /// Stars only from here on, in percent from the left: none behind words.
    pub stars: i32,
    /// Rows from the lower edge up to the sand in front.
    pub ground: i32,
}
impl Default for Desert {
    fn default() -> Self {
        Desert { of: None, pic: Sprite::default(), sun: 70, stars: 0, ground: GROUND }
    }
}
impl Desert {
    /// In fine dots, where the sand in front is this many rows high.
    pub fn on(ground: i32) -> Desert {
        Desert { ground, ..Default::default() }
    }
    /// The picture, `w` x `h` dots. `room` is how many rows from below may be used for dunes, sun and stars, and the dunes are at most
    /// `dunes` rows high.
    pub fn get(&mut self, w: i32, h: i32, room: i32, dunes: i32, night: bool) -> &Sprite {
        let room = room.max(0);
        let ground = h - self.ground.min(room);
        // In a narrow picture they are lower, or they would be needles.
        let high = (room.min(dunes) - self.ground).min(w * 11 / 20).max(0);
        let dunes = if room.min(dunes) < LOW_DUNES { 0 } else { high };
        // Sun and moon stand low, half behind the dunes, when there is room for them.
        let r = if night || dunes < 21 { 9 } else { 13 }.max(dunes / 3).min(17);
        let y = ground - dunes - r * 2 / 5;
        let orb = (dunes > 0 && room >= self.ground + dunes + r).then_some(Orb { x: w * self.sun / 100, y, r });
        let p = Piece { wide: w, high: h, ground, dunes, orb, calm: (h - room).max(0), free: w * self.stars / 100, tone: 3.0, front: None };
        if self.of != Some((p, night)) {
            self.of = Some((p, night));
            self.pic = p.draw(night);
        }
        &self.pic
    }
}
