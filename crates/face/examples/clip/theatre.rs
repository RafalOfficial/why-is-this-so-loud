//! The close-ups: the desert of the panel, seen from so near that a dot is as big as a finger. Loudness is size. Here is only how a moment
//! looks, put together from the parts that the app draws itself, in its own fine dots. What happens when is in `acts.rs`.
use face::{
    art,
    balloon::{self, Balloon},
    carpet,
    land::{Place, chance, tones},
    pets::{self, Pose, Wears},
    scene::{self, HIGH, WIDE},
};
use kit::{Canvas, Rgb, Sprite, dots};

/// The stage is bigger than the scene of the panel, because close-ups and the picture for links are wider. The scene begins at this dot.
pub const EDGE: i32 = 36;
/// The row he stands on at 72 dB, as in the panel.
pub const SEAT: f32 = 73.75;
/// The middle and the colour of each balloon, as in the panel: a game, a chat, a video, music.
pub const MIDS: [f32; 4] = [22.0, 64.0, 107.0, 149.0];
const COLOURS: [Rgb; 4] = [Rgb(0x7D5A9E), Rgb(0x3F9E97), Rgb(0xE8604C), Rgb(0xF0B23E)];
pub const PLUM: Rgb = Rgb(0x4A2738);
pub const CREAM: Rgb = Rgb(0xFFF3EA);
const RED: Rgb = Rgb(0xC9302E);

#[derive(Clone, Copy, Default)]
pub struct Ball {
    pub mid: f32,
    /// Its highest row, how wide and how high it is.
    pub top: f32,
    pub w: i32,
    pub h: i32,
    /// The basket hangs so far to one side.
    pub lag: f32,
    /// How big its letter and its sign are, against how they should be.
    pub letter: f32,
    pub mark: f32,
    /// Its sign has risen above the carpet, 0 to 1.
    pub risen: f32,
    /// The highest row of the pale one: how loud it would be.
    pub pale: Option<f32>,
    /// Somebody has flattened it, and somebody has mended it.
    pub plaster: bool,
}
#[derive(Clone, Default)]
pub struct Cloth {
    /// The row he sits on, and how far it still is to the side of its place.
    pub row: f32,
    pub aside: f32,
    /// How high its waves are.
    pub waves: f32,
    /// Where something pushes it down or up, how far, and how wide that is.
    pub bumps: Vec<(f32, f32, f32)>,
    /// What hangs from it streams to one side.
    pub lag: f32,
}
impl Cloth {
    pub fn at(&self, x: f32, clock: f32) -> f32 {
        let wave = (x * 0.066 - clock * 1.25).sin() * 0.75 + (x * 0.029 + clock * 0.8).sin() * 0.45;
        self.row + wave * self.waves + self.bumps.iter().map(|(at, deep, wide)| deep * (-((x - at) / wide).powi(2)).exp()).sum::<f32>()
    }
}
#[derive(Clone, Copy, Default)]
pub struct Him {
    pub x: f32,
    /// The row of his feet, or on the carpet when there is none, and so many dots above it.
    pub row: Option<f32>,
    pub up: f32,
    pub pose: Pose,
    /// The left bud isn't in his ear.
    pub out: bool,
}
/// The loudspeaker with its number.
#[derive(Clone, Copy)]
pub struct Gauge {
    pub db: i32,
    pub waves: i32,
    /// How far it's open, and how it trembles.
    pub open: f32,
    pub shake: i32,
}
#[derive(Clone, Copy)]
pub enum Says {
    Shh,
    Scream,
    Boom,
    /// The music stands still.
    Pause,
}
/// Something small that flies around, with its place in dots.
#[derive(Clone, Copy)]
pub enum Bit {
    /// A star of dust that opens, 0 to 1.
    Star(f32),
    /// A cloud, so many dots to each side, and what it's made of: sand, air or smoke.
    Puff(f32, u8),
    Dot(Rgb),
    /// Which one, and how many seconds it still has: at last it gets pale.
    Note(u32, f32),
    /// Three short lines next to something loud: which way they point.
    Rays(i32, f32),
    /// The bud on its way, and how far it has turned.
    Bud(f32),
}

/// One moment.
#[derive(Clone, Default)]
pub struct Moment {
    /// The clock of whatever sways and waves.
    pub clock: f32,
    /// The question, below this row. What is above is wiped away already.
    pub question: Option<(i32, i32)>,
    pub cloth: Option<Cloth>,
    pub balls: [Ball; 4],
    pub him: Him,
    pub gauge: Option<Gauge>,
    pub bits: Vec<(f32, f32, Bit)>,
    /// What is said, how much of it is there, and where its tip is.
    pub says: Vec<(Says, f32, f32, f32)>,
    /// Lines of big words, and how much higher each word stands than it should: `None` = it isn't there yet.
    pub words: Vec<(&'static str, i32, i32, Option<i32>)>,
}

pub struct Theatre {
    back: Sprite,
    front: Sprite,
}
impl Default for Theatre {
    fn default() -> Self {
        let p = Place::new(WIDE, HIGH, false, true);
        let mut front = Sprite::new(WIDE, HIGH);
        front.put(&p.front, 0, HIGH - p.front.h);
        Theatre { back: stage(&p.back), front: stage(&front) }
    }
}
impl Theatre {
    pub fn draw(&self, m: &Moment) -> Sprite {
        let mut s = self.back.clone();
        if let Some((row, from)) = m.question {
            let q = big("Why is this so", 2, PLUM);
            for y in 0..q.h {
                for x in 0..q.w {
                    if q.at(x, y) != 0 && row + y > from {
                        s.set(EDGE + (WIDE - q.w) / 2 + x, EDGE + row + y, PLUM);
                    }
                }
            }
        }
        let cloth = m.cloth.clone().unwrap_or_default();
        let row = |x: i32| EDGE + cloth.at((x - EDGE) as f32 - cloth.aside, m.clock).round() as i32;
        for (b, c) in m.balls.iter().zip(COLOURS) {
            if let Some(p) = b.pale {
                let x = EDGE + b.mid.round() as i32;
                balloon::pale(&mut s, &Balloon::of(c, 30, 32, 6, false), c, x, EDGE + p.round() as i32, row(x) - 2, false);
            }
        }
        // The biggest one last, so that nothing hides it.
        let mut order = [0, 1, 2, 3];
        order.sort_by_key(|i| m.balls[*i].w);
        for i in order {
            let b = &m.balls[i];
            let (x, top) = (EDGE + b.mid.round() as i32, EDGE + b.top.round() as i32);
            Balloon::of(COLOURS[i], b.w.max(12), b.h.max(10), 9, false).put(&mut s, x, top, b.lag.round() as i32);
            if b.plaster {
                const STRIP: [&str; 7] = [".........ooo.", "......ooolcco", "...ooowwwclco", "ooolcwwwwoo..", "ocllcwwooo...", "ocloooo......", ".ooo........."];
                let colour = |c| match c { 'o' => Some(Rgb(0x9C3F48)), 'c' => Some(Rgb(0xF3B98C)), 'l' => Some(Rgb(0xFFD6AE)), 'w' => Some(Rgb(0xFFF6E8)), _ => None };
                s.put(&Sprite::read(&STRIP, colour), x - 13, top + b.h * 58 / 100);
            }
            if b.letter > 0.0 {
                letter(&mut s, i, x, top, b);
            }
            if b.mark > 0.0 {
                self.mark(&mut s, i, b, m.cloth.is_some().then(|| row(x) - carpet::ABOVE));
            }
        }
        s.put(&self.front, 0, 0);
        // The notes come out from behind the sign.
        for (x, y, b) in &m.bits {
            if let Bit::Note(n, left) = b {
                note(&mut s, EDGE + x.round() as i32, EDGE + y.round() as i32, *n, *left);
            }
        }
        if m.cloth.is_some() {
            self.carpet(&mut s, m, &cloth, &row);
        }
        let x = EDGE + m.him.x.round() as i32;
        let y = m.him.row.map_or(row(x), |r| EDGE + r.round() as i32) + 1 - m.him.up.round() as i32;
        fox(&mut s, &m.him, x, y);
        let small = |s: &mut Sprite, bud: bool| m.bits.iter().filter(|b| matches!(b.2, Bit::Bud(_)) == bud).for_each(|(x, y, b)| bit(s, EDGE + x.round() as i32, EDGE + y.round() as i32, *b));
        small(&mut s, false);
        if let Some(g) = m.gauge {
            gauge(&mut s, g, EDGE + 145, EDGE + 26);
        }
        for (what, k, x, y) in &m.says {
            say(&mut s, *what, *k, EDGE + x.round() as i32, EDGE + y.round() as i32);
        }
        small(&mut s, true);
        for (word, x, y, up) in &m.words {
            if let Some(up) = up {
                s.put(&big(word, 2, PLUM), EDGE + x, EDGE + y - up);
            }
        }
        s
    }
    /// Only the signs, for a moment in which the balloons themselves come from somewhere else.
    pub fn marks(&self, m: &Moment) -> Sprite {
        let mut s = Sprite::new(self.back.w, self.back.h);
        for (i, b) in m.balls.iter().enumerate().filter(|b| b.1.mark > 0.0) {
            self.mark(&mut s, i, b, None);
        }
        s
    }
    fn mark(&self, s: &mut Sprite, i: usize, b: &Ball, cloth: Option<i32>) {
        let whole = if b.w <= 34 { 13.0 } else { b.w.min(b.h) as f32 * 0.42 };
        let mut m = mark(i, (whole * b.mark).round() as i32, b.mark == 1.0 && b.w <= 34);
        let (x, top) = (EDGE + b.mid.round() as i32, EDGE + b.top.round() as i32);
        // Above the carpet it's only as big as there is room for it, or its corners would stick out of the balloon.
        let fits = cloth.map_or(1.0, |c| (c - top) as f32 * 0.7 / m.h.max(1) as f32);
        if b.w > 34 && b.risen > 0.0 && fits < 1.0 {
            m = mark(i, (whole * b.mark * (1.0 + (fits.max(0.2) - 1.0) * b.risen.min(1.0))).round() as i32, false);
        }
        // The carpet never lies over it: at first it stays below, and when there is enough room above it rises.
        let own = top + b.h * 45 / 100;
        let mid = cloth.map_or(own, |c| {
            let low = own.max(c + carpet::ABOVE + carpet::BELOW + 2 + m.h / 2);
            // Right after the stomp there is nothing of it above the carpet.
            let high = if c - top > m.h / 2 { own.min(top + (c - top) * 54 / 100) } else { own };
            low + ((high - low) as f32 * b.risen).round() as i32
        });
        // A triangle looks as if it was too far to the left.
        s.put(&m, x - m.w / 2 + (i == 2) as i32 * m.w / 14, mid - m.h / 2);
    }
    fn carpet(&self, s: &mut Sprite, m: &Moment, c: &Cloth, row: &impl Fn(i32) -> i32) {
        let aside = c.aside.round() as i32;
        let (x0, x1) = (EDGE + 4 + aside, EDGE + WIDE - 5 + aside);
        let him = EDGE + m.him.x.round() as i32;
        let on = m.him.row.is_none() && m.him.up < 4.0;
        let light = |x: i32, j: i32| {
            if on && (x - him + 3).abs() < 17 - (j - 4).abs() * 2 && (2..6).contains(&j) {
                return -1;
            }
            let q = x + (j - 4) * 2;
            (row(q + 5) - row(q - 5)).signum()
        };
        carpet::fringe(s, x0, row(x0), true, c.lag, false);
        carpet::lay(s, x0, x1, row, light, false);
        carpet::tassel(s, x0 + 3, row(x0 + 3) + carpet::BELOW - 1, c.lag + (m.clock * 1.7).sin() * 0.8, false);
        let (sw, sh) = carpet::sign_size(72);
        carpet::sign(s, 72, EDGE + WIDE - sw - 2 + aside, row(EDGE + WIDE - sw / 2 + aside) - sh + 3, 0.0, false);
    }
}

/// A picture of the scene with a few dots more on every side: beyond its edges the dunes go on as in a mirror, and the sky as it is there.
fn stage(p: &Sprite) -> Sprite {
    let mut s = Sprite::new(p.w + 2 * EDGE, p.h + 2 * EDGE);
    for y in 0..s.h {
        let row = (y - EDGE).clamp(0, p.h - 1);
        for x in 0..s.w {
            let a = (x - EDGE).abs();
            // Where the next dune would begin it stays as it is.
            let mirrored = if a >= p.w { (2 * p.w - 2 - a).max(p.w - 21) } else { a };
            let c = p.at(if row < p.h * 6 / 10 { (x - EDGE).clamp(0, p.w - 1) } else { mirrored }, row);
            if c != 0 {
                s.set(x, y, Rgb(c & 0xFF_FFFF));
            }
        }
    }
    s
}
/// A text in letters of dots, every dot `k` x `k`, with room below the line for a "y".
pub fn big(t: &str, k: i32, ink: Rgb) -> Sprite {
    let mut s = Sprite::new(dots::width(t) * k, 9 * k);
    dots::draw(&mut Canvas::new(s.w, s.h, &mut s.px), t, 0, 0, k, ink, 255);
    s
}

// ---- letters and signs ----

/// A line in a darker tone of the balloon keeps a letter or a sign apart from it.
fn line(i: usize) -> Rgb {
    COLOURS[i].mix(Rgb(0x4A1F48), 0.45)
}
/// One of the four letters, `w` x `h` dots and with strokes this thick, drawn for every size: is this dot a part of it?
fn stroke(n: usize, x: f32, y: f32, w: f32, h: f32, thick: f32) -> bool {
    if x < 0.0 || y < 0.0 || x > w || y > h {
        return false;
    }
    let round = |cx: f32, cy: f32, r: f32| (x - cx).hypot(y - cy) <= r;
    // A box with round corners where the letter has them: upper left, upper right, lower left, lower right.
    let body = |i: f32, r: f32, c: [bool; 4]| {
        let (l, t, rr, b) = (i, i, w - i, h - i);
        if x < l || y < t || x > rr || y > b {
            return false;
        }
        let r = r.max(0.1);
        match (x < l + r, x > rr - r, y < t + r, y > b - r) {
            (true, _, true, _) if c[0] => round(l + r, t + r, r),
            (_, true, true, _) if c[1] => round(rr - r, t + r, r),
            (true, _, _, true) if c[2] => round(l + r, b - r, r),
            (_, true, _, true) if c[3] => round(rr - r, b - r, r),
            _ => true,
        }
    };
    let r = w * 0.42;
    match n {
        0 => x < thick || y > h - thick,
        1 => body(0.0, r, [true; 4]) && !body(thick, r - thick, [true; 4]),
        2 => body(0.0, r, [false, false, true, true]) && !(body(thick, r - thick, [false, false, true, true]) || x > thick && x < w - thick && y < h * 0.5),
        _ => body(0.0, r, [false, true, false, true]) && !body(thick, r - thick, [false, true, false, true]),
    }
}
fn letter(s: &mut Sprite, i: usize, x: i32, top: i32, b: &Ball) {
    let k = b.letter.sqrt();
    let (w, h) = (b.w as f32 * 0.44 * k, b.h as f32 * 0.46 * k);
    let (l, t) = ((x as f32 - w / 2.0).round() as i32, (top as f32 + b.h as f32 * 0.46 - h / 2.0).round() as i32);
    let thick = (w * 0.30).max(1.6).round();
    for (edge, ink) in [(true, line(i)), (false, CREAM)] {
        for y in -1..=h as i32 + 1 {
            for x in -1..=w as i32 + 1 {
                let at = |a: i32, b: i32| stroke(i, (x + a) as f32 + 0.5, (y + b) as f32 + 0.5, w.round(), h.round(), thick);
                if if edge { [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| at(*a, *b)) } else { at(0, 0) } {
                    s.set(l + x, t + y, ink);
                }
            }
        }
    }
}

/// The signs for a balloon of the usual size: a game pad, a speech bubble, a play button, a note.
const SIGNS: [&[&str]; 4] = [
    &["..###########..", ".#############.", "###.########.##", "##...#####.####", "###.########.##", "###############", "###############", "####.......####", "###.........###", ".#...........#."],
    &[".############.", "##############", "##############", "##..##..##..##", "##..##..##..##", "##############", "##############", ".############.", "..####........", "..###.........", "..#..........."],
    &["##........", "####......", "######....", "########..", "##########", "##########", "########..", "######....", "####......", "##........"],
    &["....#########", "....#########", "....#########", "....##.....##", "....##.....##", "....##.....##", "....##.....##", ".#####..#####", "######.######", "######.######", ".####...####."],
];
/// The same for any size, drawn anew for it: is this dot a part of it?
fn ink(n: usize, x: f32, y: f32, w: f32, h: f32) -> bool {
    let (u, v) = (x / w, y / h);
    let oval = |cx: f32, cy: f32, rx: f32, ry: f32| ((u - cx) / rx).powi(2) + ((v - cy) / ry).powi(2) <= 1.0;
    let round = |l: f32, t: f32, r: f32, b: f32, c: f32| {
        let (dx, dy) = ((l + c - x).max(x - r + c).max(0.0), (t + c - y).max(y - b + c).max(0.0));
        x >= l && x <= r && y >= t && y <= b && dx.hypot(dy) <= c
    };
    let dot = |a: f32, b: f32, r: f32| (x - a * w).hypot(y - b * h) < r * w;
    match n {
        0 => {
            let body = round(w * 0.06, h * 0.06, w * 0.94, h * 0.70, h * 0.28) || oval(0.17, 0.62, 0.16, 0.37) || oval(0.83, 0.62, 0.16, 0.37);
            let (a, b) = ((x - 0.30 * w).abs(), (y - 0.38 * h).abs());
            let cross = a < 0.115 * w && b < 0.042 * w || a < 0.042 * w && b < 0.115 * w;
            body && !cross && !dot(0.66, 0.46, 0.05) && !dot(0.78, 0.29, 0.05)
        }
        1 => (round(0.0, 0.0, w, h * 0.77, h * 0.24) || v > 0.6 && u > 0.17 && u < 0.17 + (1.0 - v) * 0.75) && ![0.27, 0.5, 0.73].iter().any(|a| dot(*a, 0.385, 0.062)),
        2 => u >= 0.02 && (v - 0.5).abs() <= 0.5 * (1.0 - (u - 0.02) / 0.96),
        _ => {
            let bar = |l: f32, r: f32, t: f32, b: f32| u >= l && u <= r && v >= t && v <= b;
            let beam = u >= 0.30 && u <= 0.98 && v >= 0.13 - (u - 0.30) * 0.19 && v <= 0.33 - (u - 0.30) * 0.19;
            oval(0.20, 0.86, 0.20, 0.135) || oval(0.80, 0.75, 0.20, 0.135) || bar(0.30, 0.40, 0.13, 0.86) || bar(0.90, 0.99, 0.0, 0.75) || beam
        }
    }
}
fn mark(n: usize, w: i32, by_hand: bool) -> Sprite {
    let hand = SIGNS[n];
    let s = if by_hand {
        Sprite::read(hand, |c| (c == '#').then_some(CREAM))
    } else {
        let w = w.max(2);
        let h = (w * hand.len() as i32 / hand[0].len() as i32).max(2);
        let mut s = Sprite::new(w, h);
        for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
            if ink(n, x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32) {
                s.set(x, y, CREAM);
            }
        }
        s
    };
    art::edged(&s, line(n))
}

// ---- him ----

fn fox(s: &mut Sprite, h: &Him, x: i32, y: i32) {
    let d = pets::draw(&h.pose);
    if !h.out {
        return d.stand(s, x, y);
    }
    let mut pic = d.pic.clone();
    for (x, y, c) in left_bud(&h.pose) {
        match c {
            0 => pic.clear(x, y),
            c => pic.set(x, y, Rgb(c & 0xFF_FFFF)),
        }
    }
    s.put(&pic, x - d.mid, y - d.foot);
}
/// Whatever is different without buds is a bud. The dots of the left one in his picture, and what is behind each of them.
fn left_bud(p: &Pose) -> Vec<(i32, i32, u32)> {
    let (with, bare) = (pets::draw(p), pets::draw(&Pose { wears: Wears::Nothing, ..*p }));
    let behind = |x: i32, y: i32| bare.pic.at(x - with.mid + bare.mid, y - with.foot + bare.foot);
    let all: Vec<(i32, i32)> = (0..with.pic.h).flat_map(|y| (0..with.pic.w).map(move |x| (x, y))).filter(|(x, y)| with.pic.at(*x, *y) != behind(*x, *y)).collect();
    let mid = all.iter().map(|b| b.0).sum::<i32>() / all.len().max(1) as i32;
    all.into_iter().filter(|b| b.0 <= mid).map(|(x, y)| (x, y, behind(x, y))).collect()
}
/// Where the left bud is in his ear, seen from his feet.
pub fn ear(p: &Pose) -> (f32, f32) {
    let (d, all) = (pets::draw(p), left_bud(p));
    let n = all.len().max(1) as f32;
    (all.iter().map(|b| b.0 as f32).sum::<f32>() / n - d.mid as f32, all.iter().map(|b| b.1 as f32).sum::<f32>() / n - d.foot as f32)
}

// ---- what is said, and how loud ----

/// A loudspeaker, waves that come out of it, and a number in the digits of the sign. In red, because it's far too much. It opens like an
/// eye, and only then there is something on it.
fn gauge(s: &mut Sprite, g: Gauge, x: i32, y: i32) {
    let w = 40 + g.db.to_string().len() as i32 * 7;
    let h = (16.0 * g.open.clamp(0.0, 1.15)).round() as i32;
    if h < 2 {
        return;
    }
    let (x, top) = (x + g.shake, y + 8 - h / 2);
    for (d, c) in [(0, RED), (1, Rgb(0xFFF7E8))] {
        s.fill(x + 1 + d, top + d, w - 2 - 2 * d, h - 2 * d, c);
        s.fill(x + d, top + 1 + d, w - 2 * d, h - 2 - 2 * d, c);
    }
    if h < 14 {
        return;
    }
    s.fill(x + 2, top + h - 2, w - 4, 1, Rgb(0xF3CDB4));
    const BOX: [&str; 10] = ["....##", "...###", "..####", "######", "######", "######", "######", "..####", "...###", "....##"];
    s.put(&Sprite::read(&BOX, |c| (c == '#').then_some(RED)), x + 4, y + 3);
    // The waves are parts of rings.
    for n in 0..g.waves {
        let r = 3.6 + n as f32 * 3.4;
        for (j, i) in (-8..=7).flat_map(|j| (0..12).map(move |i| (j, i))) {
            let (a, b) = (i as f32 + 0.5, j as f32 + 0.5);
            if (a.hypot(b) - r).abs() < 0.72 && b.abs() < a * 0.95 {
                s.set(x + 10 + i, y + 8 + j, RED);
            }
        }
    }
    carpet::number(s, g.db, x + 24, y + 4, RED);
}
/// A burst as in a comic.
fn burst(s: &mut Sprite, x: i32, y: i32, (rx, ry): (f32, f32), points: i32, inside: Rgb, edge: Rgb) {
    let there = |i: i32, j: i32| {
        let (a, b) = (i as f32 / rx, j as f32 / ry);
        let turn = (b.atan2(a) / std::f32::consts::TAU + 0.5) * points as f32;
        let spike = 1.0 - (turn.fract() - 0.5).abs() * 2.0;
        a.hypot(b) <= 0.72 + 0.28 * (0.75 + 0.25 * chance(turn as i32 % points, 41)) * spike
    };
    for (j, i) in (-ry as i32 - 2..=ry as i32 + 2).flat_map(|j| (-rx as i32 - 2..=rx as i32 + 2).map(move |i| (j, i))) {
        if there(i, j) {
            s.set(x + i, y + j, inside);
        } else if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| there(i + a, j + b)) {
            s.set(x + i, y + j, edge);
        }
    }
}
/// `k` = how much of it is there. It grows a little too big at first, and it has words only when they have room.
fn say(s: &mut Sprite, what: Says, k: f32, x: i32, y: i32) {
    let there = k > 0.86;
    let word = |s: &mut Sprite, t: &str, x: i32, y: i32, c: Rgb| {
        let w = big(t, 2, c);
        s.put(&w, x - w.w / 2, y - 7);
    };
    match what {
        Says::Shh | Says::Pause => {
            let (w, h) = if matches!(what, Says::Shh) { (31.0, 16.0) } else { (30.0, 26.0) };
            let (w, h) = if there && k < 1.12 { (w as i32, h as i32) } else { ((w * k).round() as i32, (h * k).round() as i32) };
            if w < 12 || h < 9 {
                return;
            }
            match what {
                Says::Shh if there && k < 1.12 => scene::shh(s, x, y - h),
                _ => scene::paper(s, x, y - h, w, h),
            }
            if matches!(what, Says::Pause) && there {
                for i in 0..2 {
                    s.fill(x + w / 2 - 7 + i * 8, y - h + 6, 6, h - 12, PLUM);
                }
            }
        }
        Says::Scream => {
            // Its tail points at whoever says it. It has one when it's big enough to reach it.
            let long = if k > 0.7 { 18 } else { 0 };
            let white = Rgb(0xFFFFFF);
            for (d, c) in [(1, PLUM), (0, white)] {
                for j in 0..long {
                    s.fill(x - 11 + j - d, y - 18 + j, (18 - j) / 2 + 2 * d, 1 + d, c);
                }
            }
            burst(s, x - 8, y - 32, (47.0 * k, 20.0 * k), 17, white, PLUM);
            if there {
                s.fill(x - 10, y - 20, 10, 6, white);
                word(s, "AAAAH!", x - 8, y - 31, PLUM);
            }
        }
        Says::Boom => {
            burst(s, x, y, (42.0 * k, 21.0 * k), 15, Rgb(0xFFE27A), Rgb(0xB4262A));
            if there {
                word(s, "BOOM!", x, y + 1, Rgb(0xB4262A));
            }
        }
    }
}

// ---- small things ----

/// One note of the music, on its way up.
fn note(s: &mut Sprite, x: i32, y: i32, n: u32, left: f32) {
    let rows: &[&str] = if n % 2 == 0 { &["..##..", "..###.", "..#.##", "..#..#", "..#...", "###...", "###...", ".#...."] } else { &["..#####", "..#...#", "..#...#", "..#...#", "###.###", "###.###", ".#...#."] };
    let ink = PLUM.mix(Rgb(0xF9BFA6), (1.0 - left / 0.22).clamp(0.0, 0.9));
    s.put(&Sprite::read(rows, |c| (c == '#').then_some(ink)), x - 3, y - 4);
}
fn bit(s: &mut Sprite, x: i32, y: i32, b: Bit) {
    let l = tones(false);
    match b {
        Bit::Note(..) => {}
        Bit::Dot(c) => s.set(x, y, c),
        Bit::Star(k) => {
            // It opens, until only its tips are left.
            let (from, to) = match k {
                k if k < 0.25 => (0, 3),
                k if k < 0.60 => (0, 5),
                k if k < 0.82 => (2, 6),
                _ => (4, 6),
            };
            for r in from..to {
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    s.set(x + a * r, y + b * r, l.light[if r < 2 { 2 } else { 1 }]);
                }
            }
        }
        Bit::Puff(r, of) => {
            let c = [[0xFFE3BC, 0xF6C99A, 0xDDA079], [0xFFFFFF, 0xFFF0E2, 0xF2CDB8], [0xC9A9B4, 0xA98598, 0x86637C]][of as usize].map(Rgb);
            let n = r.ceil() as i32;
            for (j, i) in (-n..=n).flat_map(|j| (-n..=n).map(move |i| (j, i))) {
                let (a, b) = (i as f32, j as f32);
                if a.hypot(b) <= r {
                    // The light comes from the upper right.
                    let k = if a - b > r * 0.5 { 0 } else if a - b > -r * 0.7 { 1 } else { 2 };
                    s.set(x + i, y + j, c[k]);
                }
            }
        }
        Bit::Rays(way, k) => {
            for (dy, long) in [(-5, 4), (0, 5), (5, 4)] {
                let from = 2.0 + 5.0 * k;
                for r in 0..(long as f32 * (1.0 - k)).ceil() as i32 {
                    let far = from as i32 + r;
                    s.fill(x + way * far, y + dy + dy.signum() * far / 3, 1, 1, PLUM);
                }
            }
        }
        Bit::Bud(k) => {
            let b = art::flying_bud(k, false, false);
            s.put(&b, x - b.w / 2, y - b.h / 2);
        }
    }
}
