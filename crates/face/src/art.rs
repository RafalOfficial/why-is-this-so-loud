//! Things that more than one window shows: earbuds and their case, headphones, a phone, a microphone, batteries. In fine dots
//! (`Ui::fine`), with light from the upper right. Everything is drawn for this app; nothing is taken from a maker's pictures.
//! The dots themselves are in `art/*.txt`, as letters.
use base::pods::Battery;
use kit::*;
use std::{collections::HashMap, sync::LazyLock};

/// The line around everything.
pub const EDGE: Rgb = Rgb(0x43263F);
/// What is right, and what is wrong.
pub const GREEN: Rgb = Rgb(0x4FAE7A);
pub const RED: Rgb = Rgb(0xE8604C);
const AMBER: Rgb = Rgb(0xF0A02E);

/// Draws a line of dots around everything that is there, on the free dots next to it.
pub fn edged(s: &Sprite, c: Rgb) -> Sprite {
    let mut o = Sprite::new(s.w + 2, s.h + 2);
    for y in -1..=s.h {
        for x in -1..=s.w {
            if s.at(x, y) == 0 && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| s.at(x + a, y + b) != 0) {
                o.set(x + 1, y + 1, c);
            }
        }
    }
    o.put(s, 1, 1);
    o
}

// ---- pictures in letters ----

/// A picture in letters. Every letter is a material in a certain light and becomes a colour at the very end, so day and night, a
/// glint and a shadow are only other letters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dots {
    pub w: i32,
    pub h: i32,
    px: Vec<u8>,
}
const NONE: u8 = b'.';
impl Dots {
    pub fn new(w: i32, h: i32) -> Dots {
        Dots { w, h, px: vec![NONE; (w * h) as usize] }
    }
    pub fn read(rows: &[&str]) -> Dots {
        let mut d = Dots::new(rows.iter().map(|r| r.len()).max().unwrap_or(0) as i32, rows.len() as i32);
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.bytes().enumerate() {
                d.set(x as i32, y as i32, c);
            }
        }
        d
    }
    pub fn at(&self, x: i32, y: i32) -> u8 {
        if x >= 0 && y >= 0 && x < self.w && y < self.h { self.px[(y * self.w + x) as usize] } else { NONE }
    }
    pub fn set(&mut self, x: i32, y: i32, c: u8) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = c;
        }
    }
    /// Every dot that is there: its place and its letter.
    fn each(&self, mut f: impl FnMut(i32, i32, u8)) {
        for (i, c) in self.px.iter().enumerate().filter(|p| *p.1 != NONE) {
            f(i as i32 % self.w, i as i32 / self.w, *c);
        }
    }
    /// Lays another one on top.
    pub fn put(&mut self, o: &Dots, x: i32, y: i32) {
        o.each(|i, j, c| self.set(x + i, y + j, c));
    }
    pub fn paint(&self, night: bool) -> Sprite {
        let mut s = Sprite::new(self.w, self.h);
        self.each(|x, y, c| {
            if let Some(c) = ink(c, night) {
                s.set(x, y, c);
            }
        });
        s
    }
}

/// What a letter is: by day, and by night.
fn ink(c: u8, night: bool) -> Option<Rgb> {
    let (day, dark) = match c {
        // White plastic, from the window's light in it down to its darkest side.
        b'h' => (0xFFFFFF, 0xFFFFFF),
        b'w' => (0xFFF1E8, 0xECE3F5),
        b'm' => (0xF3D8D3, 0xCCBCE0),
        b's' => (0xDBB0B9, 0xA28CC1),
        b'd' => (0xAE7E9A, 0x745D99),
        b'D' => (0x7F5478, 0x4C396F),
        // The line around things, and where light falls on it.
        b'o' => (0x4A2738, 0x140B21),
        b'O' => (0x7E4660, 0x4B3870),
        // The lining of the case, from the lit side into the depth.
        b'i' => (0xDDB2B6, 0x8571A9),
        b'j' => (0xBA879C, 0x65508B),
        b'k' => (0x8D5C7A, 0x47366A),
        b'K' => (0x613753, 0x2F2147),
        b'x' => (0x3E1F39, 0x1A1030),
        // Metal.
        b'c' => (0xFBE9E4, 0xDCD0EA),
        b'g' => (0xC6ABB6, 0x9685B3),
        b'G' => (0x8A6A80, 0x5A4A7A),
        // Dark glass, the light in it, and a fine net.
        b'b' => (0x3A2036, 0x1A1030),
        b'B' => (0x5E3C58, 0x47366A),
        b't' => (0x8F7088, 0x65508B),
        // Silicone.
        b'u' => (0xF7E3DF, 0xDDD1EC),
        b'v' => (0xD9BCC4, 0xAE9BCB),
        b'V' => (0xB08FA3, 0x7C67A0),
        // Violet, red, amber, teal and green, each from light to dark.
        b'1' => (0xCDABDF, 0xBE9EDC),
        b'2' => (0xA581C6, 0x9271BE),
        b'3' => (0x7F5BA1, 0x6D4F99),
        b'4' => (0x5E4180, 0x4F3879),
        b'5' => (0x43305E, 0x35265A),
        b'6' => (0xFFA07C, 0xFF9A82),
        b'7' => (0xEA624D, 0xDD5A55),
        b'8' => (0xB53F49, 0xA23A52),
        b'9' => (0x7D2D43, 0x6B274A),
        b'a' => (0xFFE093, 0xFFD98C),
        b'e' => (0xF2B540, 0xE6A542),
        b'f' => (0xD08432, 0xBC7438),
        b'F' => (0x955230, 0x82463A),
        b'q' => (0x9ADCC8, 0x8FD4CC),
        b'r' => (0x50B0A3, 0x46A2A2),
        b'y' => (0x2F8580, 0x2A777F),
        b'Y' => (0x255B66, 0x235066),
        b'n' => (0xA2E3B3, 0x9BE0B8),
        b'N' => (0x4FAE7A, 0x49A67D),
        b'M' => (0x2E785B, 0x2B6D61),
        // Paper, and what is lit by itself.
        b'p' => (0xFFF8EE, 0xFFF3EA),
        b'P' => (0xF0D9C8, 0xD9C6DC),
        _ => return None,
    };
    Some(Rgb(if night { dark } else { day }))
}

/// All pictures of a file: a line with `# name`, then its rows.
fn pictures(all: &'static str) -> HashMap<&'static str, Dots> {
    all.split("# ").skip(1).filter_map(|p| p.split_once('\n')).map(|(name, rows)| (name.trim(), Dots::read(&rows.lines().collect::<Vec<_>>()))).collect()
}
static CASE: LazyLock<HashMap<&str, Dots>> = LazyLock::new(|| pictures(include_str!("art/case.txt")));
static THINGS: LazyLock<HashMap<&str, Dots>> = LazyLock::new(|| pictures(include_str!("art/things.txt")));

// ---- the case and its buds ----

/// The case with its line, from the front.
pub const CASE_W: i32 = 72;
/// Its lower part, from the front rim to the sand, and what there is above it at most: the lid, or buds that float.
pub const CASE_H: i32 = 27;
const ABOVE: i32 = 44;
/// The lid in these steps, from a gap to a little too far. This one is where it rests.
const LIDS: [i32; 13] = [5, 12, 21, 32, 45, 58, 70, 81, 91, 99, 106, 113, 120];
const OPEN: f32 = 106.0;
/// Below this angle the lid's front is still before the buds.
const BEFORE: i32 = 60;
/// Where the buds are in the case: the left edge of their pictures.
pub const BUD_X: [i32; 2] = [8, 41];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    Off,
    Green,
    Amber,
    Red,
}
impl Light {
    /// What the light on a case says: green = there is enough in it, amber = it's low or being filled, dark = nobody knows.
    pub fn of(case: Option<Battery>) -> Light {
        match case {
            Some(b) if b.charging && b.percent < 100 || !b.charging && b.percent <= 20 => Light::Amber,
            Some(_) => Light::Green,
            None => Light::Off,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// 0 = shut, 1 = open. A little more or less is fine: it swings.
    pub lid: f32,
    /// How far each bud has come out, 0 = down in its hole, 1 = up. `None` = not in there.
    pub buds: [Option<f32>; 2],
    /// So many steps each bud has turned, see [`turned_bud`]. 0 = it looks at us.
    pub turn: [i32; 2],
    pub light: Light,
    /// How bright the light is, 0 to 1.
    pub glow: f32,
    /// How far a glint has run over it, 0 to 1.
    pub glint: Option<f32>,
}

/// How many rows of a bud are above the front rim.
pub fn bud_up(out: f32) -> i32 {
    8 + (18.0 * out).round() as i32
}
/// One bud, 23 x 31 dots with its line. The left one looks to the right. It turns with `step` from its side (0) to us (3) and on (5).
pub fn turned_bud(right: bool, step: i32) -> &'static Dots {
    &CASE[format!("{} {}", if right { "right" } else { "left" }, step.clamp(0, 5)).as_str()]
}

/// The case with its buds. `x` is its left edge, `y` the row it stands on.
pub fn put_case(s: &mut Sprite, x: i32, y: i32, c: &Case, night: bool) {
    let angle = c.lid * OPEN;
    let mut all = Dots::new(CASE_W, ABOVE + CASE_H);
    let shut = angle < 3.5;
    if shut {
        let o = &CASE["shut"];
        all.put(o, 0, all.h - o.h);
    } else {
        let n = (0..LIDS.len()).min_by_key(|n| (LIDS[*n] as f32 * 10.0 - angle * 10.0).abs() as i32).unwrap_or(0);
        let back = &CASE[format!("open {}", n + 1).as_str()];
        all.put(back, 0, ABOVE - back.h);
        let empty = all.clone();
        let buds = [0, 1].map(|k| c.buds[k].map(|b| (turned_bud(k == 1, (b * 3.0).round().min(3.0) as i32 + c.turn[k]), BUD_X[k], ABOVE - bud_up(b))));
        for (o, x, y) in buds.into_iter().flatten() {
            // Its shadow falls to the lower left, onto the lining.
            o.each(|i, j, _| {
                let (x, y) = (x + i - 3, y + j + 2);
                if y < ABOVE {
                    all.set(x, y, darker(empty.at(x, y)));
                }
            });
        }
        for (o, x, y) in buds.into_iter().flatten() {
            o.each(|i, j, c| {
                let (x, y) = (x + i, y + j);
                if y < ABOVE && (LIDS[n] > BEFORE || b"ijkKxcgG".contains(&empty.at(x, y))) {
                    all.set(x, y, c);
                }
            });
        }
        all.put(&CASE["front"], 0, ABOVE);
    }
    if let Some(k) = c.glint {
        // A slanted band of light, a wide one and a thin one behind it.
        let at = k * (CASE_W + 34) as f32;
        for j in 0..all.h {
            for i in 0..all.w {
                let d = at - (i as f32 + j as f32 * 0.5 - 10.0);
                if (0.0..7.0).contains(&d) || (10.0..12.0).contains(&d) {
                    all.set(i, j, lighter(all.at(i, j)));
                }
            }
        }
    }
    let top = y + 1 - all.h;
    s.put(&all.paint(night), x, top);
    lamp_at(s, x + CASE_W / 2 - 1, top + ABOVE + 9, c.light, c.glow, night);
}
/// One step into the shadow.
fn darker(c: u8) -> u8 {
    match c {
        b'h' | b'w' => b'm',
        b'm' => b's',
        b's' => b'd',
        b'i' => b'j',
        b'j' => b'k',
        b'k' => b'K',
        b'K' => b'x',
        b'c' => b'g',
        b'g' => b'G',
        c => c,
    }
}
/// One step into the light.
fn lighter(c: u8) -> u8 {
    match c {
        b'w' => b'h',
        b'm' => b'w',
        b's' => b'm',
        b'd' => b's',
        b'j' => b'i',
        b'k' => b'j',
        b'K' => b'k',
        c => c,
    }
}
/// The small light, and what it throws on the plastic around it. `glow` = how bright, 0 to 1.
fn lamp_at(s: &mut Sprite, x: i32, y: i32, l: Light, glow: f32, night: bool) {
    if l == Light::Off {
        s.fill(x, y, 2, 2, ink(b'd', night).unwrap_or(EDGE));
        return s.fill(x, y + 1, 2, 1, ink(b's', night).unwrap_or(EDGE));
    }
    let c = lamp(l, night);
    let (near, wide) = if night { (0.62, 0.24) } else { (0.42, 0.16) };
    let (near, wide) = (near * (0.35 + 0.65 * glow), wide * glow);
    for (j, row) in ["..####..", ".#oooo#.", "#oo..oo#", "#o....o#", "#o....o#", "#oo..oo#", ".#oooo#.", "..####.."].iter().enumerate() {
        for (i, r) in row.bytes().enumerate() {
            let k = match r {
                b'o' => near,
                b'#' => wide,
                _ => continue,
            };
            let (i, j) = (x - 3 + i as i32, y - 3 + j as i32);
            s.set(i, j, Rgb(s.at(i, j) & 0xFF_FFFF).mix(c, k));
        }
    }
    s.fill(x - 1, y, 4, 2, c);
    s.fill(x, y - 1, 2, 4, c);
    s.fill(x, y, 2, 2, c.shade(0.55 * glow));
    s.set(x + 1, y, c.shade(0.3 + 0.7 * glow));
}

/// A bud on its way to an ear: `k` from 0 to 1. It turns, and gets smaller until it fits.
pub fn flying_bud(k: f32, right: bool, night: bool) -> Sprite {
    let side = if right { "right" } else { "left" };
    match k {
        ..0.42 => turned_bud(right, 3 + (k * 7.0) as i32).paint(night),
        ..0.72 => CASE[format!("{side} mid {}", (k > 0.57) as u8).as_str()].paint(night),
        _ => CASE[format!("{side} low {}", (k > 0.86) as u8).as_str()].paint(night),
    }
}

/// Lays a sprite on top, but nothing below the row `floor`.
pub fn put_cut(s: &mut Sprite, o: &Sprite, x: i32, y: i32, floor: i32) {
    for j in 0..o.h.min(floor - y) {
        for i in 0..o.w {
            let c = o.at(i, j);
            if c != 0 {
                s.set(x + i, y + j, Rgb(c & 0xFF_FFFF));
            }
        }
    }
}

// ---- one thing alone, for the notes ----

/// A telephone that plays something, 20 x 30 dots.
pub fn phone(night: bool) -> Sprite {
    THINGS["phone"].paint(night)
}
/// A microphone on its stand, 22 x 33 dots.
pub fn mic(night: bool) -> Sprite {
    THINGS["mic"].paint(night)
}
/// A speaker, 20 x 29 dots.
pub fn speaker(night: bool) -> Sprite {
    THINGS["speaker"].paint(night)
}
/// A parcel: a new version. 30 x 29 dots.
pub fn parcel(night: bool) -> Sprite {
    THINGS["parcel"].paint(night)
}
/// Headphones for over the ears, 34 x 33 dots: with square cups, or round ones for all other makers.
pub fn headphones(round: bool) -> &'static Dots {
    &THINGS[if round { "phones round" } else { "phones square" }]
}
/// The same for the big card, 64 x 61 dots.
pub fn big_headphones(round: bool, night: bool) -> Sprite {
    THINGS[if round { "phones round big" } else { "phones square big" }].paint(night)
}
/// Headphones on their way to a head: `k` from 0 to 1. They get smaller until they fit.
pub fn flying_headphones(k: f32, round: bool, night: bool) -> Sprite {
    match k {
        ..0.3 => big_headphones(round, night),
        ..0.6 => THINGS[if round { "phones round mid" } else { "phones square mid" }].paint(night),
        _ => headphones(round).paint(night),
    }
}
/// One bud, 18 x 26 dots, so that two of them fit next to each other. The left one looks to the right.
pub fn one_bud(right: bool) -> &'static Dots {
    &THINGS[if right { "right note" } else { "left note" }]
}
/// The shut case, 38 x 26 dots.
pub fn shut_case() -> &'static Dots {
    &THINGS["shut note"]
}
/// Puts the light on a shut case that stands here.
pub fn light(s: &mut Sprite, x: i32, y: i32, l: Light, night: bool) {
    lamp_at(s, x + 18, y + 17, l, 1.0, night);
}
fn lamp(l: Light, night: bool) -> Rgb {
    match l {
        Light::Off => ink(b's', night).unwrap_or(EDGE),
        Light::Green => GREEN,
        Light::Amber => AMBER,
        Light::Red => RED,
    }
}

/// A battery that is told by the thing itself: everything below `level` (0 to 1) is full of red, or of green.
pub fn poured(d: &Dots, level: f32, green: bool) -> Dots {
    let mut d = d.clone();
    let from = d.h - 1 - (((d.h - 2) as f32 * level).round() as i32).max(2);
    let [hi, lit, low, deep] = if green { *b"nNMM" } else { *b"6789" };
    for y in from.max(0)..d.h {
        for x in 0..d.w {
            let c = match d.at(x, y) {
                b'h' => hi,
                b'w' | b'm' | b'u' | b'c' if y == from => hi,
                b'w' | b'u' | b'c' => lit,
                b'm' | b'v' | b'g' => if y < from + 2 { lit } else { low },
                b's' | b'V' | b'G' => low,
                b'd' | b'D' => deep,
                c => c,
            };
            d.set(x, y, c);
        }
    }
    d
}

/// A battery lying down, 34 x 19 dots, filled up to `level`. While it charges, light rises in it: `t` in seconds.
pub fn battery(level: f32, charging: bool, t: Option<f32>, night: bool) -> Sprite {
    let mut d = Dots::new(32, 17);
    let low = level <= 0.2 && !charging;
    let [hi, lit, dark] = if low { *b"678" } else { *b"nNM" };
    let full = ((level.clamp(0.0, 1.0) * 24.0).round() as i32).max(2);
    for y in 0..17 {
        let round = if y == 0 || y == 16 { 1 } else { 0 };
        for x in round..32 {
            let metal = if y < 6 { b'c' } else if y < 12 { b'g' } else { b'G' };
            let c = match x {
                0..3 | 27..30 => metal,
                30..32 if (5..12).contains(&y) => if y < 8 { b'c' } else { b'g' },
                30..32 => continue,
                _ if x - 3 < full => match y {
                    2..4 => hi,
                    ..11 => lit,
                    _ => dark,
                },
                _ => match y {
                    2..4 => b'j',
                    ..11 => b'k',
                    _ => b'K',
                },
            };
            // A groove between the metal and its knob.
            let c = if x == 29 && (4..13).contains(&y) { b'G' } else { c };
            d.set(x, y, if x == 29 && round == 1 { NONE } else if x - 3 == full - 1 && full < 24 && (3..27).contains(&x) && y > 3 { hi } else { c });
        }
    }
    if let Some(t) = t.filter(|_| charging) {
        // Small bubbles that rise in what is full already.
        for k in 0..5 {
            let p = (t * 0.7 + k as f32 * 0.37).fract();
            let x = 5 + (k * 5 + (t * 0.7 + k as f32 * 0.37) as i32 * 3) % 20;
            if x < full + 1 {
                d.set(x, 15 - (p * 11.0) as i32, hi);
            }
        }
    }
    let mut s = Dots::new(34, 19);
    for y in 0..19 {
        for x in 0..34 {
            if d.at(x - 1, y - 1) != NONE {
                s.set(x, y, d.at(x - 1, y - 1));
            } else if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| d.at(x - 1 + a, y - 1 + b) != NONE) {
                s.set(x, y, if y < 9 && x > 4 || x > 28 { b'O' } else { b'o' });
            }
        }
    }
    if charging {
        s.put(&Dots::read(&["......o...", ".....opo..", "....opo...", "...oppo...", "..opppooo.", ".oppppppo.", "..ooopppo.", "...opppo..", "...oppo...", "...opo....", "..opo.....", "...o......"]), 11, 3);
    } else if level > 0.99 {
        s.put(&Dots::read(&["..........oo.", ".........oppo", "........opppo", ".o.....opppo.", "opo...opppo..", "oppo.opppo...", "opppopppo....", ".opppppo.....", "..opppo......", "...opo.......", "....o........"]), 9, 4);
    }
    s.paint(night)
}

/// Waves going to the right, 20 x 17 dots. `cut`: the last one is missing, and a small cross stands there.
pub fn waves(cut: bool, night: bool) -> Sprite {
    let ink = if night { Rgb(0xFFF3DC) } else { EDGE };
    let mut s = Sprite::new(20, 17);
    for (n, r) in [5.0f32, 10.0, 15.0].into_iter().enumerate() {
        if cut && n == 2 {
            break;
        }
        for y in 0..17 {
            for x in 0..20 {
                let (a, b) = (x as f32 + 1.5, y as f32 - 8.0);
                if (a.hypot(b) - r).abs() < 0.85 && b.abs() < a * 0.9 {
                    s.set(x, y, ink);
                }
            }
        }
    }
    if cut {
        s.put(&Sprite::read(&["rr...rr", "rrr.rrr", ".rrrrr.", "..rrr..", ".rrrrr.", "rrr.rrr", "rr...rr"], |c| (c == 'r').then_some(RED)), 13, 5);
    }
    s
}
/// What the fox says, the same bubble as in the panel: 31 x 19 dots, its tip on the lower left.
pub fn shh() -> Sprite {
    let (o, w, g) = (Rgb(0x4A2738), Rgb(0xFFFFFF), Rgb(0xE6D3DC));
    let mut s = Sprite::new(31, 19);
    for (grow, c) in [(1, o), (0, w)] {
        s.fill(2 - grow, 2 - grow, 27 + 2 * grow, 14 + 2 * grow, c);
        s.fill(1 - grow, 3 - grow, 29 + 2 * grow, 12 + 2 * grow, c);
        for (j, n) in [(15, 6), (16, 4), (17, 2)] {
            s.fill(1 - grow, j, n + 2 * grow - (grow * (j - 15)).min(1), 1 + grow, c);
        }
    }
    s.fill(7, 15, 21, 1, g);
    s.fill(1, 14, 1, 1, g);
    s.put(&Sprite::read(&[".####.##..##.##..##", "##..#.##..##.##..##", "##....##..##.##..##", ".###..######.######", "...##.##..##.##..##", "#..##.##..##.##..##", "####..##..##.##..##"], |c| (c == '#').then_some(o)), 6, 5);
    s
}

// ---- small ones, next to a number: which battery it is ----

/// One bud, 11 x 14 dots. The left one looks to the right.
pub fn bud(right: bool, night: bool) -> Sprite {
    let s = THINGS["small bud"].paint(night);
    if right { s.mirrored() } else { s }
}
/// The case, 18 x 13 dots.
pub fn small_case(night: bool) -> Sprite {
    THINGS["small case"].paint(night)
}
/// Headphones for over the ears, 17 x 14 dots.
pub fn over_ear(night: bool) -> Sprite {
    THINGS["small phones"].paint(night)
}
/// The highest of them.
pub const SMALL: i32 = 14;

/// How calmly something glows, 0 to 1, in steps. `t` = the clock in seconds. `None` = it holds still.
pub fn glow(t: Option<f32>) -> f32 {
    t.map_or(1.0, |t| ((0.5 - 0.5 * (t * 2.6).cos()) * 4.0).round() / 4.0)
}
/// Does anything about this battery move? What charges does, and what is nearly empty.
pub fn alive(b: Option<&Battery>) -> bool {
    b.is_some_and(|b| b.charging || b.percent <= 20)
}
/// Lightning in fine dots, 9 x 13: it's charging, and it glows.
pub fn bolt(l: &Look, t: Option<f32>) -> Sprite {
    let c = l.pan.mix(l.good, 0.62 + 0.38 * glow(t));
    let (hi, low) = (c.mix(l.white, if l.night { 0.45 } else { 0.35 }), c.shade(-0.22));
    Sprite::read(&["....#hh..", "...#hh...", "..#hh....", ".#hh.....", "#hhhhhh..", "####hhh..", "...#hh...", "..#hh....", "..#hL....", ".#hL.....", ".#L......", "#L.......", "L........"], |c| match c {
        'h' => Some(hi),
        '#' | 'L' => Some(low),
        _ => None,
    })
}
/// How full a battery is: a bar in fine dots, `w` x `h`. While it charges, a light runs through it, and when it's low, it glows.
/// Without a battery it's empty.
pub fn gauge(l: &Look, (w, h): (i32, i32), b: Option<&Battery>, t: Option<f32>) -> Sprite {
    let mut s = Sprite::new(w, h);
    let c = match b {
        Some(b) if b.charging => l.good,
        Some(b) if b.percent <= 20 => l.hot.mix(l.white, 0.35 * (1.0 - glow(t))),
        _ => l.acc,
    };
    // At least three dots, so that 5 % doesn't look like nothing.
    let full = b.map_or(0, |b| ((b.percent as f32 / 100.0 * w as f32).round() as i32).clamp(3, w));
    // The light runs through and rests a moment.
    let run = t.filter(|_| b.is_some_and(|b| b.charging)).map(|t| t % 2.4 / 1.5).filter(|k| *k < 1.0);
    for y in 0..h {
        let edge = h > 3 && (y == 0 || y == h - 1);
        for x in edge as i32..w - edge as i32 {
            let round = x == full - 1 && full < w && edge;
            let mut k = match y {
                _ if x >= full || round => if y == 0 { l.lift.shade(-0.10) } else { l.lift },
                0 => c.mix(l.white, 0.30),
                y if y == h - 1 => c.shade(-0.18),
                1 if h > 4 => c.mix(l.white, 0.12),
                _ => c,
            };
            if x < full && run.is_some_and(|r| (0.0..6.0).contains(&(r * (full + 14) as f32 - (x + 6 - y) as f32))) {
                k = k.mix(l.white, 0.4);
            }
            s.set(x, y, k);
        }
    }
    s
}

// ---- the desert behind them ----

/// Colours of the sky and the sand, the same as behind the plank in the panel.
pub struct Land {
    pub sky: [Rgb; 3],
    pub sun: Rgb,
    pub far: Rgb,
    pub near: Rgb,
    /// The sand in front, which is also what a card is made of, its lit edge, and a shadow on it.
    pub sand: Rgb,
    pub crest: Rgb,
    pub shadow: Rgb,
    pub plank: [Rgb; 2],
}
static DAY_LAND: Land = Land {
    sky: [Rgb(0xFFD9C2), Rgb(0xFCC6AD), Rgb(0xF3AB96)],
    sun: Rgb(0xFFF3DC),
    far: Rgb(0xDD927F),
    near: Rgb(0xBF706C),
    sand: Rgb(0xFFD9C2),
    crest: Rgb(0xFFECDD),
    shadow: Rgb(0xF0B8A0),
    plank: [Rgb(0x6B3A45), Rgb(0xA5685C)],
};
static NIGHT_LAND: Land = Land {
    sky: [Rgb(0x241B38), Rgb(0x32274C), Rgb(0x4A3663)],
    sun: Rgb(0xFFF3DC),
    far: Rgb(0x5B4270),
    near: Rgb(0x3E2C52),
    sand: Rgb(0x241B38),
    crest: Rgb(0x4A3A66),
    shadow: Rgb(0x180F28),
    plank: [Rgb(0x8A5148), Rgb(0xC98A6B)],
};
pub fn land(night: bool) -> &'static Land {
    if night { &NIGHT_LAND } else { &DAY_LAND }
}

const MOON: [&str; 18] = [
    ".......###........",
    ".....####.........",
    "....####..........",
    "...####...........",
    "..####............",
    ".#####............",
    ".####.............",
    "#####.............",
    "#####.............",
    "#####.............",
    "######............",
    "######..........#.",
    "#######........##.",
    ".########....###..",
    ".###############..",
    "..#############...",
    "....#########.....",
    "......#####.......",
];
/// The sun around this point, or at night a crescent.
pub fn sun(s: &mut Sprite, x: i32, y: i32, r: i32, night: bool) {
    let c = land(night).sun;
    if night {
        return s.put(&Sprite::read(&MOON, |m| (m == '#').then_some(c)), x - 9, y - 9);
    }
    for j in -r..r {
        for i in -r..r {
            if (i as f32 + 0.5).hypot(j as f32 + 0.5) < r as f32 + 0.1 {
                s.set(x + i, y + j, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_picture_is_there_and_every_letter_has_a_colour() {
        for (name, d) in CASE.iter().chain(THINGS.iter()) {
            assert!(d.w > 0 && d.h > 0, "{name} is empty");
            d.each(|x, y, c| assert!(ink(c, false).is_some() && ink(c, true).is_some(), "{name}: '{}' at {x}, {y}", c as char));
        }
        // Whatever is asked for by its name, in every step.
        for (night, other) in [(false, false), (false, true), (true, false), (true, true)] {
            for k in 0..=40 {
                let k = k as f32 / 40.0;
                flying_bud(k, other, night);
                flying_headphones(k, other, night);
                battery(k, other, Some(k), night);
                let mut s = Sprite::new(90, 90);
                let c = Case { lid: k * 1.3, buds: [Some(k), Some(1.6 * k)], turn: [-2, 2], light: Light::Amber, glow: k, glint: Some(k) };
                put_case(&mut s, 5, 80, &c, night);
            }
            for d in [one_bud(other), headphones(other), shut_case()] {
                poured(d, 0.1, other).paint(night);
            }
            for s in [phone(night), mic(night), speaker(night), parcel(night), big_headphones(other, night), bud(other, night), small_case(night), over_ear(night), waves(other, night), shh()] {
                assert!(s.px.iter().any(|p| *p != 0));
            }
        }
    }
    #[test]
    fn the_lid_opens_without_a_jump() {
        let top = |lid: f32| {
            let mut s = Sprite::new(CASE_W, 90);
            put_case(&mut s, 0, 89, &Case { lid, buds: [None; 2], turn: [0; 2], light: Light::Off, glow: 1.0, glint: None }, false);
            (0..s.h).find(|y| (0..s.w).any(|x| s.at(x, *y) != 0)).unwrap()
        };
        let all: Vec<i32> = (0..=115).map(|k| top(k as f32 / 100.0)).collect();
        assert!(all.windows(2).all(|p| (p[0] - p[1]).abs() <= 3), "{all:?}");
        assert!(all[0] - all[100] > 8, "it isn't open");
    }
}
