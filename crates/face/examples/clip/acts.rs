//! What happens in the close-ups, beat by beat. First four balloons spell LOUD, until the carpet brings them to one height and one sees
//! what they are. Then three frights from everyday life: he needs all he has for the first, one paw for the second, and doesn't look up
//! for the third. At last he takes a bud out, and the music stops. Every size and place hangs on a spring, so nothing jumps.
use crate::{camera::*, theatre::*};
use face::{
    carpet,
    land::chance,
    pets::{Doing, Mood, Pose, Wears},
    scene::HIGH,
};
use kit::Rgb;

/// Times in seconds. One beat of the music is 60/112 of a second, and everything happens on a beat.
pub const BEAT: f32 = 60.0 / 112.0;
pub const SLAM: f32 = 3.0 * BEAT;
/// The camera goes back until one sees the real panel, and how long it needs. Later it comes near again.
pub const CUT: f32 = 5.0 * BEAT;
pub const BACK: f32 = 0.84;
pub const FORTH: f32 = 9.9 * BEAT;
pub const NEARER: f32 = 0.62;
/// The next video: it's blown up in four pushes, and the stomp ends it.
const VIDEO: f32 = 11.5 * BEAT;
pub const STOMP: f32 = 14.0 * BEAT;
pub const SHH: f32 = 14.5 * BEAT;
/// A friend who screams, and the paw on it.
pub const CHAT: f32 = 16.0 * BEAT;
const SCREAM: f32 = 16.75 * BEAT;
const PAW: f32 = 18.25 * BEAT;
/// He stands up for it, and sits down again.
const RISES: f32 = 17.3 * BEAT;
const SITS: f32 = 18.9 * BEAT;
/// A game that explodes, and how long.
const GAME: f32 = 19.5 * BEAT;
const GAME_OVER: f32 = 21.2 * BEAT;
/// The card with the case, and the stage again.
pub const CARD: f32 = 22.0 * BEAT;
pub const OUT: f32 = 26.3 * BEAT;
/// Behind the card everything takes its new place.
pub const BEHIND: f32 = CARD + 0.6;
/// The bud is out of his ear, and the music stops. It's back, and the music goes on.
pub const STOP: f32 = 28.0 * BEAT;
pub const GOES_ON: f32 = 31.0 * BEAT;
pub const WORDS: f32 = 31.5 * BEAT;
pub const END: f32 = 35.0 * BEAT;
pub const ALL: f32 = 39.0 * BEAT;

/// The carpet comes in, he jumps onto it, and down it goes.
const COMES: f32 = SLAM - 0.86;
const JUMPS: f32 = SLAM - 0.62;
const DOWN: f32 = SLAM - 0.22;
/// Where it waits for him.
const WAITS: f32 = 61.0;
/// He gathers his strength, jumps out of the picture, and lands exactly on the beat.
const GATHERS: f32 = STOMP - 0.42;
const LEAP: f32 = STOMP - 0.30;
const DROP: f32 = STOMP - 0.10;

/// While they are letters they stand further apart, so that he hides none of them.
const LETTERS: [f32; 4] = [14.0, 53.0, 107.0, 156.0];
/// How wide a balloon is when it's as loud as it may be.
const FITS: f32 = 30.0;
/// How loud each one would be, as a row: the pale balloons above the carpet.
const WOULD: [Option<f32>; 4] = [Some(55.0), None, Some(68.0), Some(61.0)];
/// Where he sits, and where he lands.
const MIDDLE: f32 = 93.0;
const THERE: f32 = 107.0;
/// Where he sits when one sees him from near, and where his bud falls.
const CLOSE: f32 = 90.0;
const FLOOR: (f32, f32) = (36.0, SEAT - 7.0);
/// Far too loud, hardly to be heard, and then so loud that they push against the carpet. The last hit is only a nudge: more would make
/// the picture flash. Even when they are quiet one sees all of each letter.
const HITS: [(f32, [f32; 4]); 4] = [(0.0, [1.08, 1.57, 0.76, 1.74]), (BEAT, [0.58, 0.62, 0.50, 0.60]), (2.0 * BEAT, [1.40, 1.16, 0.92, 1.42]), (2.5 * BEAT, [1.40, 1.30, 0.92, 1.42])];
/// Whoever is blown up: when, how wide it gets, and which number that is.
const PUSHES: [(usize, f32, f32, f32); 7] = [(2, 11.5, 44.0, 80.0), (2, 12.0, 60.0, 88.0), (2, 12.5, 77.0, 96.0), (2, 13.0, 94.0, 104.0), (1, 16.25, 46.0, 86.0), (1, 16.75, 64.0, 98.0), (0, 19.5, 46.0, 101.0)];
/// When each of them is over.
const OVER: [f32; 4] = [GAME_OVER, PAW, STOMP, 0.0];

#[derive(Clone, Copy, Default)]
pub struct Spring {
    pub v: f32,
    pub s: f32,
}
impl Spring {
    pub fn at(v: f32) -> Spring {
        Spring { v, s: 0.0 }
    }
    pub fn step(&mut self, to: f32, k: f32, d: f32, dt: f32) {
        let c = 2.0 * k.sqrt() * d;
        for _ in 0..4 {
            self.s += (-k * (self.v - to) - c * self.s) * dt / 4.0;
            self.v += self.s * dt / 4.0;
        }
    }
}

/// What flies around by itself.
#[derive(Clone, Copy)]
enum What {
    Star,
    /// So big at first, made of sand, air or smoke.
    Puff(f32, u8),
    Dot(Rgb),
    Note(u32),
    Rays(i32),
}
struct Flies {
    what: What,
    at: (f32, f32),
    by: (f32, f32),
    /// It falls so fast, and the air holds it back so much.
    falls: f32,
    drag: f32,
    age: f32,
    lives: f32,
}

pub struct Acts {
    t: f32,
    /// The clock of whatever sways. It stands still while the music does.
    clock: f32,
    loud: [Spring; 4],
    /// From the slam on: how wide each one is, how far it was pushed down, how far aside, and how much of its sign is there.
    size: [Spring; 4],
    dip: [Spring; 4],
    aside: [Spring; 4],
    mark: [Spring; 4],
    risen: [Spring; 4],
    pub plank: Spring,
    /// The carpet under him, and over each balloon.
    dent: Spring,
    bulge: [Spring; 4],
    x: Spring,
    /// The row of his feet as long as he isn't on the carpet, and how fast they are.
    y: f32,
    vy: f32,
    landed: f32,
    hopped: f32,
    db: Spring,
    open: Spring,
    says: [Spring; 4],
    flies: Vec<Flies>,
    notes: u32,
}
impl Default for Acts {
    fn default() -> Self {
        let mut a = Acts {
            t: 0.0,
            clock: 0.0,
            loud: HITS[0].1.map(Spring::at),
            size: [Spring::at(FITS); 4],
            dip: Default::default(),
            aside: Default::default(),
            mark: Default::default(),
            risen: Default::default(),
            plank: Spring::at(-60.0),
            dent: Spring::at(2.0),
            bulge: Default::default(),
            x: Spring::at(THERE),
            y: 0.0,
            vy: 0.0,
            landed: -9.0,
            hopped: -9.0,
            db: Spring::at(72.0),
            open: Spring::default(),
            says: Default::default(),
            flies: vec![],
            notes: 0,
        };
        a.y = a.high(2);
        a
    }
}

fn beat(n: f32) -> f32 {
    n * BEAT
}
/// The head goes with the music: 1 on the beat, and 0 soon after.
fn nod(t: f32) -> f32 {
    (1.0 - (t / BEAT).fract() * 2.4).max(0.0)
}

impl Acts {
    /// The highest row of a letter.
    fn high(&self, i: usize) -> f32 {
        HIGH as f32 - self.loud[i].v * (HIGH as f32 - SEAT)
    }
    /// How wide a balloon is by now, always an even number.
    fn wide(&self, i: usize) -> i32 {
        let w = if self.t < SLAM { FITS * self.loud[i].v.max(0.05).powf(0.55) } else { self.size[i].v };
        (w / 2.0).round() as i32 * 2
    }
    fn cloth(&self) -> Cloth {
        let t = self.t;
        let come = fast_then_calm(part(t, COMES, COMES + 0.40));
        let mut bumps: Vec<(f32, f32, f32)> = self.bulge.iter().enumerate().map(|(i, b)| (MIDS[i], b.v, 15.0 + (self.size[i].v - FITS).max(0.0) * 0.4)).collect();
        if t >= SLAM {
            bumps.push((self.x.v, self.dent.v, 22.0));
        }
        Cloth { row: self.plank.v, aside: -46.0 * (1.0 - come), waves: 0.8 + 3.2 * (1.0 - come), bumps, lag: (self.plank.s * 0.014).clamp(-5.0, 5.0) + 6.0 * (1.0 - come) }
    }
    fn fly(&mut self, what: What, at: (f32, f32), by: (f32, f32), falls: f32, drag: f32, lives: f32) {
        self.flies.push(Flies { what, at, by, falls, drag, age: 0.0, lives });
    }
    /// Something heavy lands here: a star on each side, and sand that comes out of the cloth.
    fn thud(&mut self, x: f32, much: f32) {
        let y = SEAT - 3.0;
        for side in [-1.0, 1.0] {
            self.fly(What::Star, (x + side * 25.0, y - 1.0), (side * 26.0, -24.0), 0.0, 5.0, 0.5);
            for i in 0..3 {
                let r = |k: i32| chance(i + (side as i32 + 2) * 7 + (x as i32) * 3, k);
                self.fly(What::Puff(1.6 + 1.6 * r(1) * much, 0), (x + side * (14.0 + 5.0 * i as f32), y), (side * (24.0 + 34.0 * r(2)) * much, -(14.0 + 26.0 * r(3)) * much), 60.0, 3.0, 0.32 + 0.22 * r(4));
            }
        }
    }
    /// Air escapes from the mouth of a balloon.
    fn hiss(&mut self, x: f32, y: f32, n: i32, much: f32) {
        for i in 0..n {
            let r = |k: i32| chance(i * 5 + x as i32, k);
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            self.fly(What::Puff(2.0 + 2.6 * r(1) * much, 1), (x + side * (4.0 + 9.0 * r(6)), y + 5.0 * r(5)), (side * (46.0 + 90.0 * r(2)) * much, (r(3) - 0.62) * 44.0), 0.0, 3.4, 0.30 + 0.32 * r(4));
        }
    }

    pub fn step(&mut self, t: f32, dt: f32) {
        self.t = t;
        let first = |at: f32| t >= at && t - dt < at;
        let silent = (STOP..GOES_ON).contains(&t);
        // Something heavy lands: everything holds its breath for a moment.
        let breath = [(SLAM, 0.05), (STOMP, 0.066)].iter().any(|(at, long)| (*at..at + long).contains(&t));
        let dt = if breath { 0.0 } else { dt };
        if !silent {
            self.clock += dt;
        }
        for f in &mut self.flies {
            // What belongs to the music stands still with it.
            if silent && matches!(f.what, What::Note(_)) {
                continue;
            }
            f.age += dt;
            let hold = (-f.drag * dt).exp();
            f.by = (f.by.0 * hold, f.by.1 * hold + f.falls * dt);
            f.at = (f.at.0 + f.by.0 * dt, f.at.1 + f.by.1 * dt);
        }
        self.flies.retain(|f| f.age < f.lives);
        if t < SLAM {
            return self.letters(t, dt, &first);
        }
        if first(SLAM) {
            (self.plank, self.dent) = (Spring::at(SEAT + 1.5), Spring { v: 3.0, s: 90.0 });
            for i in 0..4 {
                self.size[i] = Spring::at(FITS * self.loud[i].v.powf(0.55));
                self.dip[i] = Spring { v: 0.0, s: [90.0, 60.0, 80.0, 90.0][i] };
            }
            (self.x, self.landed) = (Spring::at(MIDDLE), t);
            self.thud(MIDDLE, 0.8);
        }
        self.balloons(t, dt, &first);
        self.him(t, dt, &first);

        // The number and the words. They open and shut like an eye.
        let loudest = PUSHES.iter().filter(|p| t >= beat(p.1) && t < OVER[p.0]).last();
        self.db.step(loudest.map_or(72.0, |p| p.3), if loudest.is_some() { 260.0 } else { 700.0 }, 1.0, dt);
        let open = [(VIDEO, STOMP + 0.20), (beat(16.25), PAW + 0.42), (GAME, GAME_OVER + 0.06)].iter().any(|(a, b)| (*a..*b).contains(&t));
        self.open.step(open as i32 as f32, if open { 900.0 } else { 1600.0 }, if open { 0.5 } else { 1.0 }, dt);
        for (s, (from, to)) in self.says.iter_mut().zip([(SHH, CHAT), (SCREAM, PAW + 0.06), (GAME, GAME_OVER), (STOP + 0.24, GOES_ON - 0.27)]) {
            let there = (from..to).contains(&t);
            s.step(there as i32 as f32, if there { 640.0 } else { 1500.0 }, if there { 0.60 } else { 1.0 }, dt);
        }
        // Music comes out of the yellow one, and later out of his ears.
        let sings = [(beat(4.0), CUT), (beat(21.4), CARD), (OUT, STOP - 0.05), (GOES_ON, END)].iter().any(|(a, b)| (*a..*b).contains(&t));
        if first(WORDS) {
            // There the words are.
            self.flies.retain(|f| !matches!(f.what, What::Note(_)));
        }
        if sings && (t / BEAT) as i32 != ((t - dt) / BEAT) as i32 {
            self.notes += 1;
            let n = self.notes;
            let from = if t < CARD { (152.0, SEAT - 15.0) } else if t >= WORDS { (178.0, SEAT - 12.0) } else { (self.x.v + 29.0, SEAT - 32.0) };
            // It's gone before the picture changes.
            let lives = [CUT, CARD, END - 0.3].iter().map(|c| c - t - 0.04).find(|l| *l > 0.0).map_or(1.9, |l| l.min(1.9));
            self.fly(What::Note(n), from, ([3.0, 15.0, 8.0][n as usize % 3], -23.0), 0.0, 0.25, lives);
        }
    }

    /// Before the slam: loudness throws the letters up and down, and him with them.
    fn letters(&mut self, t: f32, dt: f32, first: &dyn Fn(f32) -> bool) {
        if first(HITS[1].0) {
            // Where they were nothing sounds any more.
            self.flies.retain(|f| !matches!(f.what, What::Rays(_)));
        }
        let now = HITS.iter().rposition(|h| t >= h.0).unwrap_or(0);
        let (at, to) = HITS[now];
        for i in 0..4 {
            // At first one letter after the other gives a small hop, so that the word is read as a word.
            let hop = 0.10 + 0.09 * i as f32;
            if first(hop) {
                self.loud[i].s += if i == 2 { 1.1 } else { 3.0 };
            }
            if first(hop + 0.03) || first(2.0 * BEAT + 0.13) {
                for side in [-1, 1] {
                    let (x, y) = (LETTERS[i] + (side * (self.wide(i) / 2 + 1)) as f32, self.high(i) + self.wide(i) as f32 * 0.4);
                    self.fly(What::Rays(side), (x, y), (0.0, 0.0), 0.0, 0.0, 0.24);
                }
            }
            let h = &mut self.loud[i];
            if now > 0 && first(at) {
                h.s += (to[i] - h.v) * if now == 1 { 2.0 } else { 10.0 };
            }
            h.step(to[i], if now == 1 { 700.0 } else { 420.0 }, 0.85, dt);
        }
        // It flies in from the left, waits for him, and falls with him.
        self.plank.v = match t {
            t if t < COMES => -60.0,
            t if t < DOWN => mix(-26.0, WAITS, fast_then_calm(part(t, COMES, COMES + 0.36))),
            t => mix(WAITS, SEAT, part(t, DOWN, SLAM).powi(2)),
        };
        let top = self.high(2);
        if t < JUMPS {
            // He stands on the U, and it throws him about.
            self.vy += 500.0 * dt;
            self.y += self.vy * dt;
            if self.y > top {
                if self.vy > 70.0 {
                    self.landed = t;
                    self.loud[2].s -= 1.6;
                }
                self.y = top;
                self.vy = (-self.loud[2].s * (HIGH as f32 - SEAT)).clamp(-95.0, 0.0);
            }
        } else if t < DOWN {
            let k = part(t, JUMPS, DOWN);
            self.x.v = mix(THERE, MIDDLE, smooth(k));
            self.y = mix(HIGH as f32 - 0.92 * (HIGH as f32 - SEAT), WAITS, smooth(k)) - 9.0 * (k * std::f32::consts::PI).sin();
        } else {
            (self.x.v, self.y) = (MIDDLE, self.plank.v);
        }
    }

    fn balloons(&mut self, t: f32, dt: f32, first: &dyn Fn(f32) -> bool) {
        for (i, at, wide, _) in PUSHES {
            if first(beat(at)) {
                self.size[i].s += (wide - self.size[i].v) * 9.0;
                self.hopped = if i == 2 { t } else { self.hopped };
            }
            // By now it's as big as it gets.
            if first(beat(at) + 0.07) && i > 0 && wide < 70.0 {
                for side in [-1, 1] {
                    let high = SEAT + 26.0 - wide * 0.55;
                    self.fly(What::Rays(side), (MIDS[i] + side as f32 * (wide / 2.0 + 2.0), high), (0.0, 0.0), 0.0, 0.0, 0.22);
                }
            }
        }
        if first(STOMP) {
            (self.size[2], self.risen[2]) = (Spring::at(FITS), Spring::default());
            self.dip[2] = Spring { v: 6.0, s: 330.0 };
            self.hiss(THERE, SEAT + 9.0, 14, 1.0);
        }
        if first(PAW) {
            self.dip[1] = Spring { v: 0.0, s: 120.0 };
            self.hiss(MIDS[1], SEAT + 12.0, 6, 0.6);
        }
        if first(GAME_OVER) {
            // That was all: a little smoke creeps out from under the carpet.
            for i in 0..5 {
                let r = |k: i32| chance(i * 3, k);
                // Each of them is a big one and two smaller ones.
                for (size, a, b) in [(1.0, 0.0, 0.0), (0.72, 3.4, -1.0), (0.6, -3.0, 0.6)] {
                    let at = (MIDS[0] - 20.0 + 9.0 * i as f32 + a, SEAT + 6.0 + 4.0 * r(2) + b);
                    self.fly(What::Puff((2.4 + 2.0 * r(1)) * size, 2), at, ((i as f32 - 2.0) * 9.0, -(15.0 + 13.0 * r(3))), 0.0, 1.2, 0.7 + 0.5 * r(4));
                }
            }
        }
        for i in 0..4 {
            let to = PUSHES.iter().filter(|p| p.0 == i && t >= beat(p.1) && t < OVER[i]).last().map_or(FITS, |p| p.2);
            let grows = to > FITS;
            self.size[i].step(to, if grows { 420.0 } else { 260.0 }, if grows { 0.5 } else { 1.0 }, dt);
            let d = &mut self.dip[i];
            d.step(0.0, 170.0, 0.6, dt);
            if d.v < 0.0 {
                // The carpet stops it from below.
                *d = Spring { v: 0.0, s: if d.s < -30.0 { -d.s * 0.3 } else { 0.0 } };
            }
            // Its sign comes when it's no letter any more, and stays away as long as one sees the names in the panel.
            let there = t >= SLAM + (0.25 + 0.25 * i as f32) * BEAT && !(CUT - 0.05..FORTH + 0.40 + 0.04 * i as f32).contains(&t);
            let high = [(1, SCREAM + 0.05, PAW + 0.06), (2, beat(12.0) + 0.05, STOMP)].iter().any(|(n, a, b)| *n == i && (*a..*b).contains(&t));
            self.risen[i].step(high as i32 as f32, 900.0, 0.8, dt);
            self.mark[i].step(there as i32 as f32, if there { 620.0 } else { 1500.0 }, if there { 0.48 } else { 1.0 }, dt);
        }
        // Whoever swells pushes the others aside, the next ones most of all.
        for i in 0..4usize {
            let to: f32 = (0..4).filter(|j| *j != i).map(|j| (self.size[j].v - FITS).max(0.0) * [0.0, 0.17, 0.07, 0.04][i.abs_diff(j)] * if i > j { 1.0 } else { -1.0 }).sum();
            self.aside[i].step(to, 130.0, 0.36, dt);
            let up = match i {
                2 if (VIDEO..STOMP).contains(&t) => -4.0 * part(self.size[2].v, 34.0, 94.0),
                1 if t < PAW => -3.0 * part(self.size[1].v, 34.0, 64.0),
                0 => -5.5 * part(self.size[0].v, FITS, 46.0),
                _ => 0.0,
            };
            self.bulge[i].step(up, 340.0, 0.42, dt);
        }
        // The hand moves the real one meanwhile: here it's always at the same place.
        let lifted = (VIDEO..STOMP).contains(&t);
        self.plank.step(SEAT - 5.0 * lifted as i32 as f32 * part(self.size[2].v, 34.0, 94.0), 400.0, if lifted { 0.7 } else { 0.9 }, dt);
        self.dent.step(2.0, 300.0, 0.6, dt);
    }

    fn him(&mut self, t: f32, dt: f32, first: &dyn Fn(f32) -> bool) {
        // He makes room for what gets so big next to him.
        let to = match t {
            t if t < GATHERS && t >= VIDEO => PUSHES.iter().filter(|p| p.0 == 2 && t >= beat(p.1)).last().map_or(MIDDLE, |p| (MIDS[2] - p.2 / 2.0 - 20.0).min(MIDDLE)),
            t if t < VIDEO => MIDDLE,
            t if t < DROP => self.x.v,
            t if t < RISES => THERE,
            t if t < BEHIND => 101.0,
            t if t < WORDS => CLOSE,
            _ => MIDDLE,
        };
        if first(DROP) || first(BEHIND) || first(WORDS) {
            self.x = Spring::at(to);
        }
        self.x.step(to, 260.0, 0.9, dt);
        if (LEAP..DROP).contains(&t) {
            // Straight up and out of the picture.
            self.y = SEAT - 5.0 - 900.0 * (t - LEAP);
        } else if (DROP..STOMP).contains(&t) {
            self.y = mix(-46.0, SEAT, part(t, DROP, STOMP).powf(1.25));
        }
        if first(STOMP) {
            self.landed = t;
            (self.plank, self.dent) = (Spring { v: SEAT + 4.0, s: 210.0 }, Spring { v: 5.0, s: 220.0 });
            self.thud(THERE, 1.3);
            for i in [0, 1, 3] {
                self.dip[i].s += 70.0;
            }
        }
        if first(PAW) {
            (self.plank.s, self.dent.s) = (24.0, 60.0);
        }
        if first(GAME) {
            // The wave runs through the carpet and arrives where he sits.
            self.dent.s -= 40.0;
        }
        if first(GOES_ON) {
            let (x, y) = self.bud_home();
            for (a, b) in [(-1.0, -0.6), (-0.6, -1.0), (0.4, -1.1), (-1.1, 0.2)] {
                self.fly(What::Dot(Rgb(0xFFFFFF)), (x, y), (a * 60.0, b * 60.0), 0.0, 5.0, 0.35);
            }
        }
    }

    fn pose(&self) -> Pose {
        let (t, since) = (self.t, self.t - self.landed);
        let mut p = Pose { t: t + 500.0, ..Default::default() };
        let stomp = |s: f32| Doing::Stomp(s);
        if t < SLAM {
            let air = self.y < self.high(2) - 2.0;
            match t {
                t if t < JUMPS => {
                    p.mood = Mood::Wide;
                    if air && t > BEAT {
                        p.doing = Doing::Fall(0.3);
                    } else if t > JUMPS - 0.10 {
                        p.doing = Doing::Leap(0.06);
                    } else if since < 0.09 {
                        p.doing = Doing::Land(since);
                    }
                }
                t if t < DOWN => (p.doing, p.mood, p.left) = (Doing::Leap(0.16 + 0.80 * part(t, JUMPS, DOWN)), Mood::Wide, true),
                _ => (p.doing, p.mood, p.left) = (Doing::Leap(0.97), Mood::Angry, true),
            }
            return p;
        }
        match t {
            // The slam.
            t if t < SLAM + 0.47 => (p.doing, p.mood, p.left) = (stomp(t - SLAM), Mood::Angry, true),
            t if t < SLAM + 0.69 => p.doing = Doing::Land(0.11 + t - SLAM - 0.47),
            t if t < VIDEO => p.look = (0.3, 0.2),
            // The next video.
            t if t < VIDEO + 0.12 => p.look = (1.0, 0.0),
            t if t < beat(13.2) => (p.mood, p.look) = (Mood::Wide, (0.6, -0.3)),
            t if t < GATHERS => (p.mood, p.look) = (Mood::Angry, (0.6, 0.0)),
            t if t < LEAP => (p.doing, p.mood) = (Doing::Leap(0.08), Mood::Angry),
            t if t < DROP => (p.doing, p.mood) = (Doing::Leap(0.22), Mood::Angry),
            t if t < STOMP => (p.doing, p.mood) = (Doing::Leap(0.93), Mood::Angry),
            t if t < CHAT => {
                p.mood = Mood::Angry;
                if since < 0.47 {
                    p.doing = stomp(since);
                }
            }
            // The scream. He looks at it, stands up, lifts a paw, and puts it down.
            t if t < RISES => p.look = if t < beat(16.3) { (0.0, 0.0) } else { (-1.0, -0.2) },
            t if t < RISES + 0.08 => (p.doing, p.left) = (Doing::Leap(0.06), true),
            t if t < PAW => (p.doing, p.mood, p.left) = (stomp(0.24), Mood::Happy, true),
            t if t < SITS => (p.doing, p.mood, p.left) = (stomp(if t < PAW + 0.08 { 0.31 } else { 0.40 }), Mood::Happy, true),
            t if t < SITS + 0.22 => (p.doing, p.mood) = (Doing::Land(0.11 + t - SITS), Mood::Happy),
            // The game: he only nods to the music.
            t if t < BEHIND => (p.mood, p.nod) = (Mood::Happy, nod(t)),
            _ => {
                p.wears = Wears::Buds;
                let itches = STOP - 0.42;
                match t {
                    t if t < itches => (p.mood, p.nod) = (Mood::Happy, nod(t)),
                    t if t < STOP + 0.34 => p.doing = Doing::Habit(1, (t - itches).min(0.44)),
                    t if t < beat(29.5) => p.look = (-1.0, 0.9),
                    t if t < beat(30.1) => p.look = (0.0, 0.0),
                    t if t < GOES_ON - 0.26 => p.look = (-1.0, 0.9),
                    // His tail throws it back up.
                    t if t < GOES_ON - 0.12 => p.doing = Doing::Land(0.15),
                    t if t < GOES_ON => p.look = (-1.0, -0.8),
                    t => (p.mood, p.nod) = (Mood::Happy, nod(t)),
                }
            }
        }
        p
    }
    /// Where the bud is when it's in his ear.
    fn bud_home(&self) -> (f32, f32) {
        let e = ear(&Pose { wears: Wears::Buds, ..Default::default() });
        (self.x.v + e.0, SEAT + e.1)
    }
    /// The bud on its way out, on the carpet, or on its way back, and how far it's turned.
    fn bud(&self) -> Option<(f32, f32, f32)> {
        let t = self.t;
        let home = self.bud_home();
        let arc = |a: (f32, f32), b: (f32, f32), k: f32, high: f32| (mix(a.0, b.0, k), mix(a.1, b.1, k) - (k * std::f32::consts::PI).sin() * high);
        match t {
            t if t < STOP || t >= GOES_ON => None,
            t if t < STOP + 0.36 => {
                let k = part(t, STOP, STOP + 0.36);
                let p = arc(home, FLOOR, k, 15.0);
                Some((p.0, p.1, 0.86 - 0.40 * k))
            }
            t if t < GOES_ON - 0.24 => {
                // It bounces once.
                let k = part(t, STOP + 0.36, STOP + 0.54);
                Some((FLOOR.0, FLOOR.1 - (k * std::f32::consts::PI).sin() * 4.0, 0.46))
            }
            t => {
                let k = part(t, GOES_ON - 0.24, GOES_ON);
                let p = arc(FLOOR, home, k, 17.0);
                Some((p.0, p.1, 0.46 + 0.50 * k))
            }
        }
    }

    pub fn moment(&self) -> Moment {
        let (t, cloth) = (self.t, self.cloth());
        let mut m = Moment { clock: self.clock, ..Default::default() };
        if t < SLAM {
            m.question = Some((16, self.plank.v.round() as i32 + carpet::BELOW));
        }
        for i in 0..4 {
            let w = self.wide(i);
            let sway = (self.clock * (0.5 + i as f32 * 0.05) + i as f32 * 1.9).sin() * 1.3 * part(t, SLAM + 0.2, SLAM + 0.6);
            let home = mix(LETTERS[i], MIDS[i], smooth(part(t, DOWN, SLAM + 0.2)));
            let mid = home + sway + self.aside[i].v;
            let below = cloth.at(home, self.clock) + (carpet::BELOW - 2) as f32;
            let mut b = Ball { mid, w, h: w * 16 / 15, lag: (-self.aside[i].s * 0.05 + (self.clock * 1.9 + i as f32).sin() * 0.6).clamp(-4.0, 4.0), ..Default::default() };
            if t < SLAM {
                b.letter = 1.0;
                b.top = if t < COMES { self.high(i) } else { self.high(i).max(below) };
                m.balls[i] = b;
                continue;
            }
            b.letter = 1.0 - part(t, SLAM + 0.02, SLAM + 0.20);
            b.risen = self.risen[i].v;
            let k = self.mark[i];
            b.mark = if (k.v - 1.0).abs() < 0.05 && k.s.abs() < 1.0 { 1.0 } else if k.v < 0.12 { 0.0 } else { k.v };
            // The game never gets above the carpet. The others do, behind it.
            let swells = if i == 0 { 0.0 } else { part(w as f32, FITS, FITS + 10.0) };
            // The chat is quieter than it may be. When the camera leaves it's up at the carpet, as it is in the panel then.
            // While one sees his face from near it stays below the picture.
            let less = if (BEHIND..WORDS).contains(&t) { 13.0 } else { 8.0 };
            let quiet = if i == 1 { (less + 2.0 * (self.clock * 2.6).sin()) * (1.0 - smooth(part(t, CUT - 0.34, CUT)) * (t < FORTH) as i32 as f32) } else { 0.0 };
            let foot = SEAT + 35.0 - 9.0 * part(w as f32, FITS, 94.0);
            // For a moment it's flat.
            let flat = 1.0 - part(t, if i == 2 && t >= STOMP { STOMP } else { SLAM }, if i == 2 && t >= STOMP { STOMP + 0.18 } else { SLAM + 0.16 });
            b.h = (b.h as f32 * (1.0 - 0.28 * flat)) as i32;
            b.w = (w as f32 * (1.0 + 0.24 * flat)) as i32 / 2 * 2;
            b.top = mix(below + self.dip[i].v + quiet, foot - b.h as f32, swells);
            if i == 2 && (DROP..STOMP).contains(&t) {
                // He is on it, and it gets wide.
                let top = b.top.max(self.y);
                let less = (top - b.top) as i32;
                (b.top, b.h, b.w) = (top, (b.h - less).max(14), (b.w + less / 4 * 2).min(130));
            }
            // What it would have been: the pale one above the carpet. As long as the video is blown up nobody needs it.
            let up = if t < CHAT { fast_then_calm(part(t, SLAM + 0.15, SLAM + 0.45)) * (1.0 - smooth(part(t, VIDEO - 0.12, VIDEO + 0.20))) } else { 1.0 };
            if up > 0.02 {
                b.pale = WOULD[i].map(|p| mix(SEAT, p + 1.5 * (self.clock * (3.0 + i as f32)).sin(), up));
            }
            b.plaster = i == 2 && t > STOMP + 0.2 && b.mark > 0.0;
            m.balls[i] = b;
        }
        let hop = part(t, self.hopped, self.hopped + 0.20);
        let up = if hop > 0.0 && hop < 1.0 { (hop * std::f32::consts::PI).sin() * 5.0 } else { 0.0 };
        let flies = t < SLAM || (LEAP..STOMP).contains(&t);
        let bud = self.bud();
        m.him = Him { x: self.x.v, row: flies.then_some(self.y), up, pose: self.pose(), out: bud.is_some() };
        if self.open.v > 0.10 && !(SHH..CHAT).contains(&t) {
            let db = self.db.v.round() as i32;
            m.gauge = Some(Gauge { db, waves: 1 + (t * 9.0) as i32 % 3, open: if (self.open.v - 1.0).abs() < 0.07 { 1.0 } else { self.open.v }, shake: if db > 92 { ((t * 47.0).sin() * 1.3).round() as i32 } else { 0 } });
        }
        m.cloth = (t >= COMES).then_some(cloth);
        for f in &self.flies {
            let k = f.age / f.lives;
            let b = match f.what {
                What::Star => Bit::Star(k),
                What::Puff(r, of) => Bit::Puff(r * (k * std::f32::consts::PI * 0.85 + 0.45).sin().max(0.0), of),
                What::Dot(c) => Bit::Dot(c),
                What::Note(n) => Bit::Note(n, f.lives - f.age),
                What::Rays(way) => Bit::Rays(way, k),
            };
            m.bits.push((f.at.0, f.at.1, b));
        }
        if let Some((x, y, turn)) = bud {
            m.bits.push((x, y, Bit::Bud(turn)));
        }
        let near = if (SHH..CHAT).contains(&t) { (self.x.v + 21.0, SEAT - 28.0) } else { (0.0, 0.0) };
        for (s, (what, x, y)) in self.says.iter().zip([(Says::Shh, near.0, near.1), (Says::Scream, 35.0, 50.0), (Says::Boom, 26.0, 44.0), (Says::Pause, FLOOR.0 - 6.0, FLOOR.1 - 13.0)]) {
            if s.v > 0.15 && !(matches!(what, Says::Shh) && t >= CHAT) {
                m.says.push((what, s.v, x, y));
            }
        }
        if t >= WORDS {
            // Two lines above him, word by word, each with a small jump.
            let mut n = 0;
            for (line, row, jump) in [("AirPods that", -7, 5.0), ("finally behave.", 10, 3.0)] {
                let whole = big(line, 2, PLUM).w;
                let mut x = MIDDLE as i32 - whole / 2;
                for word in line.split(' ') {
                    let k = spring((t - WORDS - n as f32 * 0.5 * BEAT) * 1.5);
                    m.words.push((word, x, row, (t >= WORDS + n as f32 * 0.5 * BEAT).then_some(-((1.0 - k) * jump).round() as i32)));
                    x += big(word, 2, PLUM).w + 8;
                    n += 1;
                }
            }
        }
        m
    }
    /// A still picture of the letters for links: how loud each of them is, and the row of the question.
    pub fn poster(loud: [f32; 4], question: i32) -> Moment {
        let mut a = Acts { loud: loud.map(Spring::at), ..Default::default() };
        a.y = a.high(2);
        Moment { question: Some((question, -99)), ..a.moment() }
    }
}
