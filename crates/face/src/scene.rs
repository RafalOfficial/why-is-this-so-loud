//! The desert: programs are balloons that want up, and the flying carpet above them is your loudness. The fox sits on it.
//! Drawn in fine dots; the window makes them bigger. Everything moves by the levels it's given, nothing here knows about sound.
use crate::{
    balloon::{self, Balloons, GLOWS},
    carpet,
    fox::{Mood, Wears},
    land::{self, Place, Tones, chance, tones},
    life::Life,
    pets::{self, Doing, Pose},
};
use base::loud::{LoudView, ProgramKey, ProgramView};
use kit::*;
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};

/// The scene at 100 %, in fine dots. At other scales it's a little smaller, see [`Scene::high`].
pub const WIDE: i32 = 186;
pub const HIGH: i32 = 126;
/// How big the scene is in the panel at this scale, in fine dots.
pub fn dots(ui: &Ui) -> (i32, i32) {
    let f = ui.fine_dot() as f32;
    // The panel is a whole number of the bigger dots wide. No gap may be left at its right edge.
    let w = (WIDE as f32 * 2.0 * ui.s / ui.dot as f32).round() * ui.dot as f32;
    ((w / f).ceil() as i32, (HIGH as f32 * 2.0 * ui.s / f).round() as i32)
}
/// So many programs fit. The rest is in the mixer.
pub const MOST: usize = 6;
/// So many dB are shown, on this part of the height.
const RANGE: f32 = 96.0;
const TALL: f32 = 76.0 / 84.0;
/// The lowest level, as long as the view doesn't pan.
const LOW: f32 = 28.0;
/// How wide and how high the animal is.
fn him() -> (i32, i32) {
    pets::size(pets::chosen().0)
}
/// How far it reaches to the left and to the right of its middle when it sits: the tail is on one side.
fn reach() -> (i32, i32) {
    let d = pets::draw(&Pose::default());
    (d.mid, d.pic.w - d.mid)
}

#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    v: f32,
    s: f32,
}
impl Spring {
    fn at(v: f32) -> Spring {
        Spring { v, s: 0.0 }
    }
    fn step(&mut self, to: f32, k: f32, d: f32, dt: f32) {
        let c = 2.0 * k.sqrt() * d;
        for _ in 0..4 {
            self.s += (-k * (self.v - to) - c * self.s) * dt / 4.0;
            self.v += self.s * dt / 4.0;
        }
    }
}

struct Bar {
    key: ProgramKey,
    /// Level in dB at the ear, moving: as it would be, and as it is.
    level: Spring,
    is: Spring,
    /// Left edge and width in dots. It glides to its place.
    x: f32,
    w: f32,
    colour: Rgb,
    /// 0 = nothing special, 1 = way too loud right now.
    heat: f32,
    caught: Option<Instant>,
    quiet: f32,
    /// Seconds since it came.
    age: f32,
    /// How bright it is inside, and in which step that is drawn.
    glow: f32,
    lamp: usize,
    /// 1 = it got out and is as high as it wants, 0 = the carpet holds it.
    out: Spring,
    /// So many dots he has pushed it down. It comes up again, bumps against the carpet from below, and never gets past it.
    dip: Spring,
    /// Its own time: no two of them sway in step.
    own: f32,
}

/// Where a program's balloon is, for the words below it.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub key: ProgramKey,
    pub x: f32,
    pub w: f32,
    /// Row of its upper end, with the part that was cut off.
    pub top: f32,
    pub colour: Rgb,
}

thread_local!(static MET: RefCell<Vec<ProgramKey>> = const { RefCell::new(vec![]) });
/// Every program has one colour, in the panel and on every page, in the order in which they were met.
pub fn colour_of(k: &ProgramKey) -> Rgb {
    MET.with_borrow_mut(|all| {
        let i = all.iter().position(|a| a == k).unwrap_or_else(|| {
            all.push(k.clone());
            all.len() - 1
        });
        COLOURS[i % COLOURS.len()]
    })
}

pub struct Scene {
    /// Rows of the picture. Whoever draws it says so before the first step.
    pub high: i32,
    bars: Vec<Bar>,
    plank: Spring,
    /// The left end of the carpet comes a little later than the right one, where the hand is.
    tail: Spring,
    bump: Spring,
    /// How deep the cloth is pressed where he sits, and how far something pushes it up from below, and where.
    dent: Spring,
    push: Spring,
    pushed: f32,
    /// What hangs on it swings.
    sway: Spring,
    /// 0 = it flies, 1 = it lies in the sand.
    down: f32,
    /// 1 = nothing plays, and one sees everything that is in the desert. 0 = only soft dunes behind the balloons.
    empty: f32,
    /// The lowest level that is shown.
    low: f32,
    /// The middle of him.
    x: f32,
    from: f32,
    to: f32,
    /// Seconds since a hop began. It lasts [`HOP`].
    hop: f32,
    /// He stomped at the end of this hop.
    stomp: bool,
    /// Seconds since the last sound.
    silence: f32,
    since_blast: f32,
    petted: f32,
    clock: f64,
    dragged: f32,
    wears: Wears,
    ready: bool,
    still: bool,
    asleep: f32,
    /// The number on the sign.
    number: i32,
    /// The sign at the right end can be pulled. 0 = it can, 1 = the mouse is on it, `None` = nothing to pull here.
    pub grip: Option<f32>,
    /// He is alone on the taskbar: no plank, no bars, and he stomps where he stands.
    pub alone: bool,
    /// He isn't on the carpet right now: somebody holds him, or he is on his way. Whoever says so draws him.
    pub away: bool,
    /// Something is worth looking at: left and right, up and down, -1 to 1.
    pub look: Option<(f32, f32)>,
    /// The row he stood on in the last picture, with all the waves in the cloth. 0 = there was none yet.
    stood: Cell<i32>,
    /// The pigeon, when it crosses the sky or sits down here.
    pub bird: Option<crate::flight::Bird>,
    /// What happens now and then.
    pub life: Life,
    /// What stays the same from picture to picture.
    kept: RefCell<Kept>,
}
#[derive(Default)]
struct Kept {
    /// The desert with everything in it, and the calm one.
    rich: Option<Place>,
    calm: Option<Place>,
    balloons: Balloons,
}

const HOP: f32 = 0.42;
/// So long he stands on what he has stomped down, before he sits again.
const STOMP: f32 = 0.55;
const COLOURS: [Rgb; 8] = [Rgb(0x7D5A9E), Rgb(0x3F9E97), Rgb(0xE8604C), Rgb(0xF0B23E), Rgb(0x5A7FC0), Rgb(0xB4577F), Rgb(0x6F9A4A), Rgb(0xC77A3F)];
/// How far the carpet stays away from both edges of the picture.
const EDGE: i32 = 4;

impl Default for Scene {
    fn default() -> Self {
        Scene {
            high: HIGH,
            bars: vec![],
            plank: Spring::at(72.0),
            tail: Spring::at(72.0),
            bump: Spring::default(),
            dent: Spring::at(2.0),
            push: Spring::default(),
            pushed: 0.0,
            sway: Spring::default(),
            down: 0.0,
            empty: 0.0,
            low: LOW,
            x: 0.0,
            from: 0.0,
            to: 0.0,
            hop: 9.0,
            stomp: false,
            silence: 0.0,
            since_blast: 99.0,
            petted: 99.0,
            clock: 0.0,
            dragged: 9.0,
            wears: Wears::Nothing,
            ready: false,
            still: false,
            asleep: 0.0,
            number: 72,
            grip: None,
            alone: false,
            away: false,
            look: None,
            stood: Cell::new(0),
            bird: None,
            life: Life::default(),
            kept: RefCell::default(),
        }
    }
}

impl Scene {
    /// One step of the clock. `wide` = width of the scene in dots. Returns whether something still moves by itself.
    pub fn step(&mut self, v: &LoudView, wears: Wears, wide: i32, dt: f32, still: bool) -> bool {
        // It begins again after ten hours: a small number type gets coarse, and he would move in jerks.
        self.clock = (self.clock + dt as f64) % 36_000.0;
        self.hop += dt;
        self.since_blast += dt;
        self.petted += dt;
        self.dragged += dt;
        self.wears = wears;
        self.still = still;
        // The carpet is the limit. What is quieter, because Windows is turned down, stays below it.
        let loudness = v.output.as_ref().map_or(60.0, |o| o.number());
        self.number = loudness.round() as i32;
        // It goes where the hand goes. Only at a whisper and at a concert the view pans, so that it stays in the picture, and he with it.
        let most = LOW + (self.high as f32 - him().1 as f32 - 5.0) / (self.high as f32 * TALL) * RANGE;
        let low = LOW + (loudness - 36.0).min(0.0) + (loudness - most.min(88.0)).max(0.0);
        let first = !self.ready;
        let calm = still || first;
        let free = v.resting || !v.on;
        if calm {
            self.low = low;
            (self.plank, self.tail) = (Spring::at(loudness), Spring::at(loudness));
            self.down = free as i32 as f32;
        } else {
            self.low += (low - self.low) * (1.0 - (-dt * 6.0).exp());
            self.plank.step(loudness, 260.0, 0.95, dt);
            self.tail.step(self.plank.v, 150.0, 0.62, dt);
            self.down = (self.down + if free { dt } else { -dt } / 0.55).clamp(0.0, 1.0);
        }
        if !still {
            self.life.step(dt);
        }
        self.programs(v, wide, dt, calm, still);
        let quiet = self.bars.is_empty() as i32 as f32;
        self.empty = if calm { quiet } else { (self.empty + (quiet * 2.0 - 1.0) * dt / 1.1).clamp(0.0, 1.0) };
        // The newest blast: hop over and stomp.
        let mut hit = None;
        for b in &mut self.bars {
            let now = v.programs.iter().find(|p| p.key == b.key).and_then(|p| p.caught);
            if now.is_some() && now != b.caught && now.is_some_and(|t| t.elapsed().as_secs_f32() < 1.5) {
                hit = Some(b.x + b.w / 2.0);
                b.heat = 1.0;
            }
            b.caught = now;
            b.heat = (b.heat - dt * 1.1).max(0.0);
        }
        if let Some(x) = hit {
            self.since_blast = 0.0;
            self.pushed = x;
            self.leap(if self.alone { self.x } else { x }, wide, true);
        }
        if first {
            (self.x, self.from, self.to) = (self.seat(wide), self.seat(wide), self.seat(wide));
            self.ready = true;
        }
        let k = ((self.hop / HOP - CROUCH) / (1.0 - CROUCH)).clamp(0.0, 1.0);
        self.x = self.from + (self.to - self.from) * k;
        if self.stomp && self.hop >= HOP {
            self.stomp = false;
            if !still {
                self.bump.s = 50.0;
                self.dent.s = 165.0;
                self.push.s = -90.0;
                self.sway.s = 60.0;
                // Down with it, as fast as he is.
                for b in self.bars.iter_mut().filter(|b| b.out.v > 0.05) {
                    (b.out, b.dip) = (Spring::default(), Spring { v: 0.0, s: 240.0 });
                }
            }
        }
        for b in &mut self.bars {
            // Something much too loud gets out behind the carpet, until he comes down on it.
            let wild = !still && b.heat > 0.0 && self.since_blast < HOP && !self.alone;
            if still {
                (b.out, b.dip) = Default::default();
            } else {
                b.out.step(wild as i32 as f32, 260.0, 0.95, dt);
                b.dip.step(0.0, 170.0, 0.30, dt);
                if b.dip.v < 0.0 {
                    // The carpet stops it, and feels that.
                    self.bump.s -= (-b.dip.s * 0.10).min(12.0);
                    b.dip = Spring { v: 0.0, s: if b.dip.s < -30.0 { -b.dip.s * 0.32 } else { 0.0 } };
                }
            }
        }
        if still {
            (self.bump, self.dent, self.push, self.sway) = (Spring::default(), Spring::at(2.0), Spring::default(), Spring::default());
        } else {
            self.bump.step(0.0, 240.0, 0.35, dt);
            // While he is in the air nothing presses the cloth down.
            let air = self.hop < HOP && self.hop > HOP * CROUCH;
            self.dent.step(if air || self.away { 0.0 } else { 2.0 }, 300.0, 0.32, dt);
            // Something much too loud wants out, until he comes down on it.
            let wild = self.since_blast < HOP && !self.alone;
            self.push.step(if wild { 3.0 } else { 0.0 }, 420.0, 0.70, dt);
            self.sway.step(0.0, 60.0, 0.16, dt);
            self.sway.s += (self.plank.s * 0.9).clamp(-60.0, 60.0) * dt * 6.0;
        }
        // Back to his favourite place after a while, and never outside of the picture.
        if self.hop > 6.0 && (self.x - self.seat(wide)).abs() > 1.0 && self.since_blast > 6.0 {
            self.leap(self.seat(wide), wide, false);
        }
        let sound = v.programs.iter().any(|p| p.playing);
        self.silence = if sound { 0.0 } else { self.silence + dt };
        let sleepy = self.silence > 20.0 && !v.compare;
        self.asleep = if sleepy { self.asleep + dt } else { 0.0 };
        !still
    }

    /// The clock of everything that moves by itself. For whoever wants stillness it stands at a good moment.
    fn time(&self) -> f32 {
        if self.still { 0.8 } else { self.clock as f32 }
    }
    /// In the middle, or a little to the left of it when his tail would touch the sign there. He can look both ways.
    fn seat(&self, wide: i32) -> f32 {
        let (left, right) = reach();
        (wide / 2).min(self.free(wide) - left.max(right) - 2).max(left + 2) as f32
    }
    /// Where he can stand. Further to the right the sign is.
    fn seats(&self, wide: i32) -> (f32, f32) {
        let (left, right) = reach();
        (left as f32 + 2.0, (self.free(wide) - right).max(left + 2) as f32)
    }
    /// So many dots are free on the carpet: from there on stands the sign.
    fn free(&self, wide: i32) -> i32 {
        if self.alone { wide } else { wide - carpet::sign_size(self.number).0 - 2 }
    }
    fn leap(&mut self, to: f32, wide: i32, stomp: bool) {
        self.from = self.x;
        let (first, last) = self.seats(wide);
        self.to = to.round().clamp(first, last);
        // Who wants stillness finds him there already.
        self.hop = if self.still { HOP } else { 0.0 };
        self.stomp = stomp;
        if self.still {
            self.x = self.to;
        }
    }
    /// Somebody strokes him.
    pub fn pet(&mut self) {
        self.petted = 0.0;
        self.asleep = 0.0;
        self.silence = self.silence.min(5.0);
    }
    /// He comes down here, `part` of the way from the left edge to the right one, and the carpet feels it.
    pub fn sit(&mut self, part: f32, wide: i32) {
        let (first, last) = self.seats(wide);
        let x = (part * wide as f32).clamp(first, last);
        (self.x, self.from, self.to, self.hop) = (x, x, x, HOP + 1.0);
        self.bump.s += 40.0;
        self.dent.s += 120.0;
        self.asleep = 0.0;
        self.silence = self.silence.min(5.0);
    }
    /// The plank is being pulled.
    pub fn pulled(&mut self) {
        self.dragged = 0.0;
        self.silence = self.silence.min(5.0);
    }

    fn programs(&mut self, v: &LoudView, wide: i32, dt: f32, calm: bool, still: bool) {
        // Whoever plays gets a place, in the order in which they came, and keeps it for a while when they stop.
        for p in v.programs.iter().filter(|p| p.elsewhere.is_none()) {
            let room = self.bars.len() < MOST;
            match self.bars.iter_mut().find(|b| b.key == p.key) {
                Some(b) => b.quiet = if p.playing { 0.0 } else { b.quiet + dt },
                None if p.playing && room => {
                    // Its own colour, unless the ninth program meets the first one here.
                    let used: Vec<Rgb> = self.bars.iter().map(|b| b.colour).collect();
                    let mine = colour_of(&p.key);
                    let colour = [mine].into_iter().chain(COLOURS).find(|c| !used.contains(c)).unwrap_or(mine);
                    self.bars.push(Bar { key: p.key.clone(), level: Spring::at(self.low), is: Spring::at(self.low), x: -1.0, w: 0.0, colour, heat: 0.0, caught: p.caught.filter(|t| t.elapsed().as_secs_f32() > 1.5), quiet: 0.0, age: 0.0, glow: 0.0, lamp: 0, out: Spring::default(), dip: Spring::default(), own: self.bars.len() as f32 * 2.4 + 0.7 });
                }
                None => {}
            }
        }
        self.bars.retain(|b| b.quiet < 8.0 && v.programs.iter().any(|p| p.key == b.key && p.elsewhere.is_none()));
        let n = self.bars.len() as i32;
        if n == 0 {
            return;
        }
        // The sign needs a little room on the right, so that one sees the last balloon, too.
        let room = (wide - 17) as f32;
        let each = (room / n as f32).min(62.0);
        let w = balloon::wide(each);
        let left = ((wide as f32 - each * n as f32) / 2.0).min(room - each * n as f32) + (each - w as f32) / 2.0 + 1.0;
        let (low, limit) = (self.low, self.plank.v);
        for (i, b) in self.bars.iter_mut().enumerate() {
            let x = (left + i as f32 * each).round();
            b.x = if b.x < 0.0 || calm { x } else { b.x + b.w / 2.0 - w as f32 / 2.0 };
            b.w = w as f32;
            b.x += (x - b.x) * (1.0 - (-dt * 10.0).exp());
            let p = v.programs.iter().find(|p| p.key == b.key);
            b.age += dt;
            // Who wants stillness sees how loud each one is altogether, and not every beat of it.
            let of = |f: fn(&ProgramView, bool) -> f32| p.filter(|p| p.playing).map_or(low, |p| f(p, still)).max(low);
            let would = of(|p, still| p.would_be.filter(|_| still && p.live_raw > 0.0).unwrap_or(p.live_raw));
            let is = of(|p, still| p.is.filter(|_| still && p.live > 0.0).unwrap_or(p.live));
            for (s, to) in [(&mut b.level, would), (&mut b.is, is)] {
                if calm {
                    *s = Spring::at(to);
                } else {
                    // Up quickly, down calmly, and never further than it really is. One that has just come rises slowly out of the sand,
                    // and one that stops sinks back into it.
                    let k = if to > s.v { 14.0 + 406.0 * (b.age / 1.6).min(1.0).powi(3) } else if to <= low { 16.0 } else { 90.0 };
                    s.step(to, k, 1.0, dt);
                }
            }
            // The louder it is, the more light is in it. That follows slowly and doesn't tremble between two steps.
            let bright = ((b.is.v - limit + 24.0) / 24.0).clamp(0.0, 1.0) * (GLOWS - 1) as f32;
            b.glow = if calm { bright } else { b.glow + (bright - b.glow) * (1.0 - (-dt * if bright > b.glow { 3.0 } else { 1.1 }).exp()) };
            if calm || (b.glow - b.lamp as f32).abs() > 0.8 {
                b.lamp = b.glow.round() as usize;
            }
        }
    }

    /// Row of dots of a level.
    fn y(&self, db: f32) -> f32 {
        let high = self.high as f32;
        high - (db - self.low) / RANGE * high * TALL
    }
    /// The level at a row of dots, for pulling the plank.
    pub fn level_at(&self, y: f32) -> f32 {
        let high = self.high as f32;
        self.low + (high - y) / (high * TALL) * RANGE
    }
    /// The highest and the lowest row the carpet can have: his ears stay in the picture, and the sand stays below it.
    fn between(&self, y: f32) -> f32 {
        y.clamp(him().1 as f32 + 3.0, self.high as f32 - 7.0)
    }
    /// The row he stands on when the carpet lies in the sand.
    fn ground(&self) -> f32 {
        self.high as f32 - 7.0
    }
    /// The fox as a box in dots, for petting him.
    pub fn fox_box(&self) -> (f32, f32, f32, f32) {
        let (w, h) = him();
        let h = if self.asleep > 1.5 { h * 6 / 10 } else { h } as f32;
        let floor = if self.stood.get() > 0 { self.stood.get() as f32 } else if self.down > 0.5 { self.ground() } else { self.plank_row() };
        // Its middle is his: whoever picks him up goes by it.
        (self.x - w as f32 / 2.0, floor - h, w as f32, h)
    }
    /// His own clock. Whoever draws him while he is away goes by it, too, or his ears and his tail would jump.
    pub fn clock(&self) -> f32 {
        if self.still { 0.0 } else { self.clock as f32 }
    }
    /// Where a bird can sit down, in dots: at the left end of the carpet, there is always room.
    pub fn perch(&self) -> (f32, f32) {
        (17.0, if self.down > 0.5 { self.ground() - 4.0 } else { self.plank_row() })
    }
    /// The row where the plank is drawn.
    pub fn plank_row(&self) -> f32 {
        self.between(self.y(self.plank.v))
    }
    /// The sign one pulls, in dots: left, top, width, height.
    pub fn grip_box(&self, wide: i32) -> (f32, f32, f32, f32) {
        let (w, h) = carpet::sign_size(self.number);
        ((wide - w - 2) as f32, (self.plank_row() - h as f32 + 3.0).round(), w as f32, h as f32)
    }
    pub fn columns(&self) -> Vec<Column> {
        self.bars.iter().map(|b| Column { key: b.key.clone(), x: b.x, w: b.w, top: self.y(b.level.v.max(b.is.v)).max(0.0), colour: b.colour }).collect()
    }

    fn pose(&self, v: &LoudView) -> Pose {
        let since = self.hop - HOP;
        let t = self.clock as f32;
        let mut p = Pose { wears: self.wears, t: if self.still { 0.0 } else { t }, left: self.to < self.from && since < STOMP, ..Default::default() };
        p.mood = if self.hop < HOP || self.since_blast < 0.1 {
            Mood::Wide
        } else if self.since_blast < 2.0 {
            Mood::Angry
        } else if self.petted < 1.6 {
            Mood::Happy
        } else if v.hush {
            Mood::Hush
        } else if v.resting {
            Mood::Cool
        } else if self.asleep > 1.5 {
            Mood::Asleep
        } else if self.asleep > 0.0 {
            Mood::Yawn
        } else if self.silence > 14.0 {
            Mood::Dozing
        } else if !self.still && t % 4.3 < 0.13 {
            Mood::Blink
        } else {
            Mood::Calm
        };
        p.doing = if self.hop < HOP {
            Doing::Leap(self.hop / HOP)
        } else if since < STOMP && self.since_blast < 3.0 {
            Doing::Stomp(since)
        } else if since < 0.4 {
            Doing::Land(since)
        } else if p.mood == Mood::Asleep {
            Doing::Sleep(self.asleep - 1.5)
        } else {
            Doing::Sit
        };
        if matches!(p.mood, Mood::Calm | Mood::Blink) && !self.still {
            if let Some(l) = self.look {
                p.look = l;
            } else {
                // He looks around, at moments that never repeat exactly.
                let x = (t * 0.37).sin() * (t * 0.11 + 1.0).sin();
                p.look.0 = if x > 0.72 { 1.0 } else if x < -0.72 { -1.0 } else { 0.0 };
            }
            if self.silence == 0.0 {
                // His head goes with the music.
                p.nod = ((t * std::f32::consts::TAU * 0.9).sin() * 0.5 + 0.5).powi(2);
            }
        }
        p
    }

    /// Him alone, for the taskbar: he stands on the lower edge, everything else is empty.
    pub fn draw_alone(&self, v: &LoudView, wide: i32, high: i32, night: bool) -> Sprite {
        let mut s = Sprite::new(wide, high);
        self.actor(&mut s, v, high, tones(night), night);
        s
    }
    /// Is he doing something that needs smooth pictures?
    pub fn busy(&self) -> bool {
        self.hop < HOP + 0.5 || self.since_blast < 2.1 || self.petted < 2.0
    }
    pub fn sleeps(&self) -> bool {
        self.asleep > 1.5
    }
    /// A little hop on the spot.
    pub fn hop(&mut self) {
        (self.from, self.to, self.hop) = (self.x, self.x, 0.0);
    }

    /// How high above the carpet he is: a short crouch first, then up quickly and down even faster. As high as there is room, so that
    /// his ears don't leave the picture. And how much of the way through the air is done.
    fn jump(&self, floor: i32) -> (f32, f32) {
        let k = ((self.hop / HOP - CROUCH) / (1.0 - CROUCH)).clamp(0.0, 1.0);
        // The pigeon has its wings up there.
        let wings = if pets::chosen().0 == pets::Who::Pigeon { 10 } else { 0 };
        let most = ((floor - him().1 - wings) as f32 + 4.0).clamp(8.0, 32.0);
        (if self.hop < HOP { most * (1.0 - (2.0 * k.powf(1.15) - 1.0).powi(2)) } else { 0.0 }, k)
    }
    /// The fox and what flies around him. `floor` = the row he stands on.
    fn actor(&self, s: &mut Sprite, v: &LoudView, floor: i32, t: &Tones, night: bool) {
        let wide = s.w;
        let p = self.pose(v);
        let since = self.hop - HOP;
        let (wide_him, high_him) = him();
        let jump = self.jump(floor).0;
        let (x, foot) = (self.x.round() as i32, floor - jump.round() as i32);
        if p.mood == Mood::Asleep && !self.away {
            // They come out from behind his ear.
            let a = if self.still { 1.7 } else { self.asleep % 3.2 };
            for i in 0..3 {
                let a = a - i as f32 * 0.7;
                if a > 0.0 && a < 2.4 {
                    let n = 3 + i.min(2);
                    zed(s, x + wide_him / 3 + i * 7 + ((a * 2.0).sin() * 1.4) as i32, floor - high_him * 11 / 20 - i * 8 - (a * 2.4) as i32, n, if night { Rgb(0xFFF3DC) } else { Rgb(0x7D5A6E) });
                }
            }
        }
        if !self.away {
            pets::draw(&p).stand(s, x, foot);
        }
        let head = foot - high_him;
        if (0.0..0.5).contains(&since) && self.since_blast < 3.0 && !self.still {
            dust(s, x, wide_him / 2 - 5, floor, since, t);
        }
        if self.away {
            return;
        }
        if since >= 0.10 && self.since_blast < 2.0 || p.mood == Mood::Hush {
            shh(s, (x + reach().1 + 1).clamp(2, wide - 33), (head + (high_him - 40).max(0) / 2 - 2).max(1));
        }
        if self.petted < 1.6 {
            for i in 0..3 {
                let a = self.petted - i as f32 * 0.25;
                if a > 0.0 {
                    let (hx, hy) = (x - 11 + i * 10 + ((a * 5.0 + i as f32).sin() * 2.0) as i32, head - 2 - (a * 14.0) as i32);
                    s.put(&Sprite::read(&HEART, |c| match c { 'r' => Some(Rgb(0xE8604C)), 'l' => Some(Rgb(0xFFB3A0)), 'd' => Some(Rgb(0xB83A48)), _ => None }), hx, hy);
                }
            }
        }
    }

    /// The row he would stand on in this column, with all the waves in the cloth.
    fn cloth(&self, x: f32, wide: i32, place: &Place) -> f32 {
        let f = x / wide as f32;
        let own = self.between(self.y(self.plank.v));
        let late = self.between(self.y(self.tail.v));
        let t = self.time();
        // A slow wave through all of it, never more than a dot or so.
        let wave = (x * 0.066 - t * 1.25).sin() * 0.75 + (x * 0.029 + t * 0.8).sin() * 0.45;
        let near = |at: f32, far: f32| (-((x - at) / far).powi(2)).exp();
        let fly = own + (late - own) * (1.0 - f).powi(2) + self.bump.v + wave + self.dent.v * near(self.x, him().0 as f32 * 0.48) - self.push.v * near(self.pushed, 15.0);
        if self.down <= 0.0 {
            return fly;
        }
        // It comes down like a leaf, and then it lies on the sand as the sand is.
        let k = self.down * self.down * (3.0 - 2.0 * self.down);
        let sand = place.ground[(x as usize).min(place.ground.len() - 1)] as f32 + 1.0;
        fly + (sand - fly) * k + (k * std::f32::consts::PI).sin() * (x * 0.11 + t * 6.0).sin() * 2.0
    }

    /// The picture, `wide` x `high` dots.
    pub fn draw(&self, v: &LoudView, wide: i32, high: i32, night: bool) -> Sprite {
        let mut kept = self.kept.borrow_mut();
        let Kept { rich, calm, balloons } = &mut *kept;
        for (place, quiet) in [(&mut *rich, false), (&mut *calm, true)] {
            let seen = if quiet { self.empty < 1.0 } else { self.empty > 0.0 };
            if seen && place.as_ref().is_none_or(|p| !p.fits(wide, high, night, quiet)) {
                *place = Some(Place::new(wide, high, night, quiet));
            }
        }
        let place = if self.empty > 0.5 { &*rich } else { &*calm }.as_ref().unwrap();
        let l = tones(night);
        let clock = self.time();
        let mut s = match (&*rich, &*calm) {
            // One turns into the other.
            (Some(a), Some(b)) if self.empty > 0.0 && self.empty < 1.0 => blend(&b.back, &a.back, self.empty),
            _ => place.back.clone(),
        };
        for (i, star) in place.stars.iter().enumerate().filter(|n| n.1.2 > 0) {
            // They twinkle slowly, one after the other.
            land::star(&mut s, *star, ((clock * 0.5 + i as f32 * 1.7).sin() + 1.0) / 2.0);
        }
        if !self.still {
            self.life.sky(&mut s, place.orb, place.horizon, night);
            if self.empty >= 1.0 {
                self.life.ground(&mut s, night);
            }
        }
        if let Some(b) = self.bird.as_ref().filter(|b| !b.here) {
            s.put(&b.pic, b.x, b.y);
        }
        let row: Vec<i32> = (0..wide).map(|x| self.cloth(x as f32, wide, place).round() as i32).collect();
        let free = v.resting || !v.on;
        // The loudest one last, so that nothing hides it when it gets out.
        let mut order: Vec<&Bar> = self.bars.iter().collect();
        order.sort_by_key(|b| b.out.v > 0.02);
        for b in order {
            let w = b.w as i32;
            let it = balloons.get(b.colour, w, b.lamp, night);
            let (raw, is) = (self.y(b.level.v).max(2.0), self.y(b.is.v));
            // It sways a little, and the basket comes later.
            let sway = |late: f32| ((clock * (0.50 + b.own * 0.021) + b.own * 1.9 - late).sin() * 1.3).round() as i32;
            let x = b.x.round() as i32 + w / 2 + sway(0.0);
            let over = &row[(x - w / 4).clamp(0, wide - 1) as usize..=(x + w / 4).clamp(0, wide - 1) as usize];
            let (back, front) = (*over.iter().min().unwrap() - carpet::ABOVE, *over.iter().max().unwrap() + carpet::BELOW);
            // The carpet lies on its top.
            let held = if v.compare { raw } else { is.max(front as f32 - 2.0) };
            let held = held + (raw - held) * if free { self.down } else { 0.0 };
            let mut top = held + b.dip.v + (raw - held) * b.out.v;
            if b.out.v > 0.0 && self.stomp {
                // On his way down he has it below his feet.
                let floor = row[self.x.clamp(0.0, (wide - 1) as f32) as usize] + 1;
                let (up, k) = self.jump(floor);
                let under = floor as f32 - up;
                top += (under - top).max(0.0) * ((k - 0.42) / 0.16).clamp(0.0, 1.0);
            }
            if !free && !v.compare && raw < back as f32 - 1.0 {
                balloon::pale(&mut s, &it, b.colour, x, raw.round() as i32, back + 2, night);
            }
            if top < high as f32 {
                it.put(&mut s, x, top.round() as i32, sway(0.9) - sway(0.0));
                // A thin shadow, where the carpet lies on it.
                if !free && b.out.v < 0.3 {
                    for i in x - w / 2..x + w / 2 {
                        let y = row[i.clamp(0, wide - 1) as usize] + carpet::BELOW;
                        for y in [y, y + 1].into_iter().filter(|y| *y >= top.round() as i32 && it.cloth.at(i - x + w / 2, *y - top.round() as i32) != 0) {
                            let c = Rgb(s.at(i, y) & 0xFF_FFFF);
                            s.set(i, y, c.mix(l.edge, 0.30));
                        }
                    }
                }
            }
        }
        s.put(&place.front, 0, high - place.front.h);
        // The highest level: a cord with small flags, when the carpet comes near.
        if let Some(c) = v.output.as_ref().and_then(|o| o.ceiling).filter(|c| *c - self.plank.v < 10.0 && !free) {
            let y = self.y(c).round() as i32 - carpet::ABOVE;
            if (1..high - 15).contains(&y) {
                flags(&mut s, y, self.plank.v > c - 1.0, night);
            }
        }
        self.carpet(&mut s, v, &row, l, night);
        s
    }

    /// The carpet, him on it, and what hangs at its ends.
    fn carpet(&self, s: &mut Sprite, v: &LoudView, row: &[i32], l: &Tones, night: bool) {
        let wide = s.w;
        let edge = EDGE + (self.down * 14.0) as i32;
        let (x0, x1) = (edge, wide - 1 - edge);
        let at = |x: i32| row[x.clamp(0, wide - 1) as usize];
        let seat = self.x.round() as i32;
        let shadow = if self.away { 0 } else if self.hop < HOP { 8 } else { him().0 * 7 / 20 };
        let light = |x: i32, j: i32| {
            if (x - seat + 3).abs() < shadow - (j - 4).abs() * 2 && (2..6).contains(&j) {
                return -1;
            }
            let q = x + (j - 4) * 2;
            (at(q + 5) - at(q - 5)).signum()
        };
        let sway = self.sway.v.clamp(-5.0, 5.0);
        carpet::fringe(s, x0, at(x0), true, sway, night);
        carpet::fringe(s, x1, at(x1), false, sway, night);
        carpet::lay(s, x0, x1, at, light, night);
        carpet::tassel(s, x0 + 3, at(x0 + 3) + carpet::BELOW - 1, sway, night);
        self.stood.set(at(seat) + 1);
        if let Some(b) = self.bird.as_ref().filter(|b| b.here) {
            s.put(&b.pic, b.x, b.y);
        }
        self.actor(s, v, at(seat) + 1, l, night);
        // The limit as a number, at the end where one pulls it.
        if v.output.is_some() && self.down < 0.02 {
            let (w, h) = carpet::sign_size(self.number);
            carpet::sign(s, self.number, wide - w - 2, at(wide - w / 2) - h + 3, self.grip.unwrap_or(0.0), night);
        }
    }
}
/// From one picture to another of the same size.
fn blend(a: &Sprite, b: &Sprite, k: f32) -> Sprite {
    let k = (k * k * (3.0 - 2.0 * k) * 256.0) as u32;
    let mix = |p: &u32, q: &u32| {
        // Two colours at once, and the third.
        let two = ((p & 0xFF_00FF) * (256 - k) + (q & 0xFF_00FF) * k) >> 8 & 0xFF_00FF;
        0xFF00_0000 | two | ((p & 0xFF00) * (256 - k) + (q & 0xFF00) * k) >> 8 & 0xFF00
    };
    Sprite { w: a.w, h: a.h, px: a.px.iter().zip(&b.px).map(|(p, q)| mix(p, q)).collect() }
}
/// The first part of a hop, in which he only crouches.
const CROUCH: f32 = 0.16;

const HEART: [&str; 7] = [".rr.rr.", "rllrrrr", "rlrrrrd", "rrrrrrd", ".rrrrd.", "..rrd..", "...d..."];

fn zed(s: &mut Sprite, x: i32, y: i32, n: i32, c: Rgb) {
    s.fill(x, y, n, 1, c);
    for r in 1..n - 1 {
        s.set(x + n - 1 - r, y + r, c);
    }
    s.fill(x, y + n - 1, n, 1, c);
}
/// What a stomp throws up: a little star on each side, and a few grains of sand.
fn dust(s: &mut Sprite, x: i32, from: i32, floor: i32, since: f32, l: &Tones) {
    let k = since / 0.5;
    if k >= 1.0 {
        return;
    }
    let out = 1.0 - (1.0 - k).powi(3);
    for side in [-1, 1] {
        let px = x + side * (from + 4 + (out * 11.0) as i32);
        let py = floor - 4 - (out * 9.0) as i32 - (side + 1) / 2;
        // It opens, and then only its tips are left.
        let (inner, outer) = match k {
            k if k < 0.25 => (0, 2),
            k if k < 0.60 => (0, 4),
            k if k < 0.82 => (2, 5),
            _ => (4, 5),
        };
        for r in inner..outer {
            let c = if r < 2 { l.light[2] } else { l.light[1] };
            for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                s.set(px + a * r, py + b * r, c);
            }
            if r == 1 {
                for (a, b) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                    s.set(px + a, py + b, l.light[0]);
                }
            }
        }
        for i in 0..3 {
            let far = 3.0 + i as f32 * 4.0 + 15.0 * out * (0.6 + 0.4 * chance(i, side + 4));
            let up = (k * std::f32::consts::PI).sin() * (2.0 + 5.0 * chance(i, side + 9));
            let n = if k < 0.55 { 2 } else { 1 };
            s.fill(x + side * (from + far as i32), floor - n - up as i32, n, n, l.bone[1]);
        }
    }
}
/// What he says.
pub fn shh(s: &mut Sprite, x: i32, y: i32) {
    paper(s, x, y, 31, 16);
    const LETTERS: [&str; 7] = [".####.##..##.##..##", "##..#.##..##.##..##", "##....##..##.##..##", ".###..######.######", "...##.##..##.##..##", "#..##.##..##.##..##", "####..##..##.##..##"];
    s.put(&Sprite::read(&LETTERS, |c| (c == '#').then_some(Rgb(0x4A2738))), x + 6, y + 5);
}
/// A white bubble for something that is said, with its tip at the lower left. Its line is inside of `w` x `h`, the tip below.
pub fn paper(s: &mut Sprite, x: i32, y: i32, w: i32, h: i32) {
    let (line, white, low) = (Rgb(0x4A2738), Rgb(0xFFFFFF), Rgb(0xE6D3DC));
    for (cut, inside, c) in [(1, 0, line), (1, 1, white)] {
        let (x, y, w, h) = (x + inside, y + inside, w - 2 * inside, h - 2 * inside);
        s.fill(x + cut + 1, y, w - 2 * cut - 2, h, c);
        s.fill(x + 1, y + 1, w - 2, h - 2, c);
        s.fill(x, y + cut + 1, w, h - 2 * cut - 2, c);
    }
    s.fill(x + 8, y + h - 2, w - 10, 1, low);
    // The tip.
    for (j, n) in [(0, 6), (1, 5), (2, 3), (3, 2)] {
        s.fill(x + 1, y + h - 2 + j, n + 1, 1, line);
        s.fill(x + 2, y + h - 2 + j, n - 1, 1, white);
    }
    s.fill(x + 1, y + h - 3, 1, 1, line);
    s.set(x, y + h - 3, line);
}
/// A cord across the picture with small flags on it: here is the end.
fn flags(s: &mut Sprite, y: i32, there: bool, night: bool) {
    let (cord, a, b) = match (there, night) {
        (true, _) => (Rgb(0x8A2A38), Rgb(0xE8604C), Rgb(0xFFB08A)),
        (false, false) => (Rgb(0x8A5A5C), Rgb(0xB4577F), Rgb(0xFFF0D8)),
        (false, true) => (Rgb(0x7A6796), Rgb(0x9A5A8E), Rgb(0xDCC9DC)),
    };
    for x in 0..s.w {
        let sag = ((x % 31) as f32 / 31.0 * std::f32::consts::PI).sin();
        let row = y + (sag * 2.4).round() as i32;
        s.set(x, row, cord);
        let k = x % 31;
        for (n, from) in [3, 13, 23].into_iter().enumerate() {
            let i = k - from;
            if (0..5).contains(&i) {
                let c = if (x / 31 * 3 + n as i32) % 2 == 0 { a } else { b };
                s.fill(x, row + 1, 1, 5 - (i - 2).abs() * 2, if i > 2 { c.mix(Rgb(0xFFF3DC), 0.25) } else { c });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::demo;
    fn run(s: &mut Scene, secs: f32, at: impl Fn(f32) -> LoudView) {
        let n = (secs * 60.0) as i32;
        for i in 0..n {
            s.step(&at(i as f32 / 60.0), Wears::Buds, WIDE, 1.0 / 60.0, false);
        }
    }
    #[test]
    fn he_hops_to_the_blast_and_comes_back() {
        let mut s = Scene::default();
        run(&mut s, 1.0, |t| demo::loud(t, 72.0, None));
        let home = s.x;
        let t0 = Instant::now();
        let blast = |t: f32| {
            let mut v = demo::loud(t, 72.0, None);
            v.programs[0].caught = Some(t0);
            v
        };
        run(&mut s, 0.6, blast);
        assert!(s.x < home - 22.0, "he is at {} and home is {home}", s.x);
        assert!(s.since_blast < 1.0);
        run(&mut s, 8.0, blast);
        assert!((s.x - home).abs() < 1.5);
    }
    #[test]
    fn he_sleeps_when_nothing_plays_and_wakes_up() {
        let mut s = Scene::default();
        let quiet = |t: f32| {
            let mut v = demo::loud(t, 72.0, None);
            v.programs.iter_mut().for_each(|p| p.playing = false);
            v
        };
        run(&mut s, 25.0, quiet);
        assert_eq!(s.pose(&quiet(0.0)).mood, Mood::Asleep);
        assert!(s.bars.is_empty());
        run(&mut s, 0.5, |t| demo::loud(t, 72.0, None));
        assert_ne!(s.pose(&quiet(0.0)).mood, Mood::Asleep);
        assert_eq!(s.bars.len(), 4);
    }
    #[test]
    fn nothing_leaves_the_picture() {
        for (wide, high) in [(155, 105), (163, 110), (WIDE, HIGH), (280, HIGH)] {
            for l in [15.0, 45.0, 72.0, 100.0, 118.0] {
                for n in 0..=MOST {
                    let mut v = demo::loud(0.0, l, None);
                    v.programs = (0..n).map(|i| ProgramView { key: ProgramKey(format!("{i}")), ..v.programs[i % 4].clone() }).collect();
                    let mut s = Scene { high, ..Default::default() };
                    (0..60).for_each(|_| _ = s.step(&v, Wears::Buds, wide, 1.0 / 60.0, false));
                    let p = s.plank_row();
                    assert!((him().1 as f32..high as f32 - 6.0).contains(&p), "{l} dB on {high} rows: row {p}");
                    assert!((s.level_at(p) - l).abs() < 0.5);
                    let (x, y, w, h) = s.grip_box(wide);
                    assert!(x > wide as f32 / 2.0 && x + w <= wide as f32 && y > 0.0 && y + h <= high as f32, "{l} dB on {wide} x {high}: the sign is at {x}, {y}");
                    let (x, y, w, _) = s.fox_box();
                    assert!(x >= 0.0 && x + w <= wide as f32 && y >= 0.0);
                    let all = s.columns();
                    assert_eq!(all.len(), n);
                    assert!(all.iter().all(|c| c.x >= 0.0 && c.x + c.w < wide as f32));
                    assert!(all.windows(2).all(|c| c[0].x + c[0].w + 3.0 < c[1].x), "{n} balloons in {wide} dots are too close");
                    s.draw(&v, wide, high, false);
                }
            }
        }
    }
    #[test]
    fn a_balloon_never_jumps_further_than_its_program() {
        let mut s = Scene::default();
        let at = |db: f32| {
            let mut v = demo::loud(0.0, 90.0, None);
            v.programs.truncate(1);
            (v.programs[0].live, v.programs[0].live_raw) = (db, db);
            v
        };
        run(&mut s, 1.0, |_| at(50.0));
        let mut was = s.bars[0].is.v;
        for (to, up) in [(74.0, true), (50.0, false)] {
            for _ in 0..180 {
                s.step(&at(to), Wears::Buds, WIDE, 1.0 / 60.0, false);
                let now = s.bars[0].is.v;
                assert!(if up { now >= was - 0.01 && now <= to + 0.05 } else { now <= was + 0.01 && now >= to - 0.05 }, "from {was} to {now} on the way to {to}");
                was = now;
            }
            assert!((was - to).abs() < 0.5);
        }
    }
    #[test]
    fn who_wants_stillness_gets_the_same_picture_again() {
        for night in [false, true] {
            let mut s = Scene::default();
            let mut draw = |t: f32| {
                let v = demo::loud(t, 72.0, None);
                s.step(&v, Wears::Buds, WIDE, 0.1, true);
                s.draw(&v, WIDE, HIGH, night)
            };
            let first = draw(0.0);
            for i in 1..60 {
                assert!(draw(i as f32 / 10.0) == first, "something moved after {} s", i as f32 / 10.0);
            }
        }
    }
    #[test]
    fn the_sky_goes_on_where_the_panel_ends() {
        for (night, look) in [(false, &DAY), (true, &NIGHT)] {
            let s = Scene::default().draw(&LoudView::default(), WIDE, HIGH, night);
            assert!((0..WIDE).all(|x| s.at(x, 0) == 0xFF00_0000 | look.pan.0));
            assert!((0..WIDE).all(|x| s.at(x, HIGH - 1) == 0xFF00_0000 | look.strip.0));
        }
    }
}
