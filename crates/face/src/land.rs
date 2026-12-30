//! The desert itself: sky, sun and moon, table mountains, dunes, and what stands in the sand. All of it in fine dots.
//! Light comes from the upper right, so the right side of everything is lit, and shadows fall to the lower left.
//! Nothing here moves by itself: whoever shows it keeps the picture.
use kit::{Rgb, Sprite};
use std::cell::Cell;

/// The colours of the day or the night. Ramps go from the darkest to the lightest tone.
pub struct Tones {
    /// From the upper edge down to the horizon.
    pub sky: [Rgb; 9],
    /// Sun or moon: its shaded side, its middle, its brightest part.
    pub light: [Rgb; 3],
    pub glow: Rgb,
    pub cloud: [Rgb; 3],
    /// Table mountains far away, and the nearer ones.
    pub haze: [Rgb; 4],
    pub rock: [Rgb; 5],
    /// Sand far away, in the middle and near: deep shadow, shadow, sand, lit sand, crest.
    pub far: [Rgb; 5],
    pub mid: [Rgb; 5],
    pub near: [Rgb; 5],
    /// The dark sand right in front. It is the same as the strip with the names below it.
    pub front: [Rgb; 3],
    pub green: [Rgb; 5],
    pub grass: [Rgb; 3],
    pub bone: [Rgb; 3],
    pub clay: [Rgb; 4],
    pub edge: Rgb,
}

pub static DAY: Tones = Tones {
    sky: [Rgb(0xFFD9C2), Rgb(0xFED3BA), Rgb(0xFDCCB2), Rgb(0xFCC6AD), Rgb(0xFABDA4), Rgb(0xF8B49C), Rgb(0xF5AC95), Rgb(0xF2A38E), Rgb(0xEE9A88)],
    light: [Rgb(0xFFDFAE), Rgb(0xFFEDCB), Rgb(0xFFF9EA)],
    glow: Rgb(0xFFF0D2),
    cloud: [Rgb(0xF6B49F), Rgb(0xFFDCC4), Rgb(0xFFEEDC)],
    haze: [Rgb(0xDB8F88), Rgb(0xE59C8D), Rgb(0xEFAC95), Rgb(0xF8BF9F)],
    rock: [Rgb(0xC9807F), Rgb(0xD68E86), Rgb(0xE19B8C), Rgb(0xEDAE95), Rgb(0xFBC9A2)],
    far: [Rgb(0xBC747B), Rgb(0xCE857E), Rgb(0xE9A282), Rgb(0xF5B88C), Rgb(0xFFDBA8)],
    mid: [Rgb(0xA05E6B), Rgb(0xB8706E), Rgb(0xDD8F72), Rgb(0xEFA97B), Rgb(0xFFD096)],
    near: [Rgb(0x8A4C5C), Rgb(0xA35F62), Rgb(0xC77A65), Rgb(0xDE946C), Rgb(0xF6B67E)],
    front: [Rgb(0x7C4353), Rgb(0x945563), Rgb(0xC98268)],
    green: [Rgb(0x2F4A4E), Rgb(0x417063), Rgb(0x5F9A78), Rgb(0x8ABF7F), Rgb(0xC6DF97)],
    grass: [Rgb(0x8A5A4C), Rgb(0xC08A54), Rgb(0xEBC074)],
    bone: [Rgb(0xC08E8A), Rgb(0xF2D9C2), Rgb(0xFFF6E6)],
    clay: [Rgb(0x7A3F48), Rgb(0xA85A4C), Rgb(0xD07C55), Rgb(0xF3AE74)],
    edge: Rgb(0x4A2738),
};
pub static NIGHT: Tones = Tones {
    sky: [Rgb(0x241B38), Rgb(0x291F3F), Rgb(0x2E2346), Rgb(0x33284E), Rgb(0x3A2D56), Rgb(0x43345F), Rgb(0x4D3B69), Rgb(0x584373), Rgb(0x654C7D)],
    light: [Rgb(0xD9BFC6), Rgb(0xF3E0D0), Rgb(0xFFF6E2)],
    glow: Rgb(0xC9B0DC),
    cloud: [Rgb(0x3A2E58), Rgb(0x4B3C6C), Rgb(0x6A5689)],
    haze: [Rgb(0x4B3A68), Rgb(0x574475), Rgb(0x665184), Rgb(0x7D6699)],
    rock: [Rgb(0x3F3159), Rgb(0x493866), Rgb(0x554273), Rgb(0x685385), Rgb(0x8A73A2)],
    far: [Rgb(0x3B2D54), Rgb(0x483766), Rgb(0x5F4A7C), Rgb(0x7B6497), Rgb(0xB49DC6)],
    mid: [Rgb(0x30244A), Rgb(0x3B2D55), Rgb(0x51406F), Rgb(0x6B5587), Rgb(0xA38CB9)],
    near: [Rgb(0x271C3B), Rgb(0x312546), Rgb(0x43345E), Rgb(0x594672), Rgb(0x87719E)],
    front: [Rgb(0x1A1229), Rgb(0x2A1F3E), Rgb(0x5A477A)],
    green: [Rgb(0x1E2A3C), Rgb(0x2B4350), Rgb(0x3F6B66), Rgb(0x5E9080), Rgb(0x9CC3A2)],
    grass: [Rgb(0x32264A), Rgb(0x57456E), Rgb(0x907AA2)],
    bone: [Rgb(0x6C5985), Rgb(0xB6A2C4), Rgb(0xEDE0EA)],
    clay: [Rgb(0x33213E), Rgb(0x56354F), Rgb(0x855264), Rgb(0xBE8784)],
    edge: Rgb(0x1B1029),
};
pub fn tones(night: bool) -> &'static Tones {
    if night { &NIGHT } else { &DAY }
}

thread_local!(static HOUR: Cell<Option<f32>> = const { Cell::new(None) });
/// The hour of the day in every picture from now on, for photos and tests. `None` = what the clock says.
pub fn at_hour(h: Option<f32>) {
    HOUR.set(h);
}
/// In quarters of an hour: so often the light changes a little.
fn quarter() -> i32 {
    HOUR.get().map_or_else(|| base::win::minute_of_day() as i32 / 15, |h| (h * 4.0) as i32)
}
/// The sky at this time, and how low the sun is, 0 to 1. The upper edge always stays the same.
fn sky_at(night: bool, quarter: i32) -> ([Rgb; 9], f32) {
    let h = quarter as f32 / 4.0;
    // 1 at this hour, and nothing any more so many hours before and after it.
    let around = |hour: f32, far: f32| (1.0 - ((h - hour + 36.0) % 24.0 - 12.0).abs() / far).max(0.0);
    let [(a, early), (b, late)] = if night {
        // The first light, and the last.
        [(Rgb(0xD0807E), around(5.75, 1.75) * 0.50), (Rgb(0x9A4E78), around(20.0, 2.75) * 0.42)]
    } else {
        // A fresh morning, and a warm evening.
        [(Rgb(0xF8BCC4), around(6.5, 2.75) * 0.45), (Rgb(0xEC765C), around(18.75, 3.25) * 0.40)]
    };
    let (tint, much) = if early > late { (a, early) } else { (b, late) };
    let sky = &tones(night).sky;
    (std::array::from_fn(|i| sky[i].mix(tint, much * ((i as f32 - 2.0) / 6.0).max(0.0))), if night { 0.0 } else { much / 0.45 })
}

const GRID: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
/// Is this dot one of those that are on, when `part` of all of them are?
pub fn on(x: i32, y: i32, part: f32) -> bool {
    part * 16.0 > GRID[(y & 3) as usize][(x & 3) as usize] as f32 + 0.5
}
/// A tone between two others: mostly one or the other, and dots of both only where they meet.
fn step(ramp: &[Rgb], at: f32, x: i32, y: i32) -> Rgb {
    let at = at.clamp(0.0, (ramp.len() - 1) as f32);
    let i = at as usize;
    let f = (at - i as f32 - 0.5) * 1.4 + 0.5;
    ramp[(i + on(x, y, f) as usize).min(ramp.len() - 1)]
}
/// The same number for the same place, 0 to 1, without any order in it.
pub fn chance(a: i32, b: i32) -> f32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    ((h ^ h >> 15) & 0xFFFF) as f32 / 65535.0
}

/// Where sun or moon stand, and how big they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orb {
    pub x: i32,
    pub y: i32,
    pub r: i32,
}

/// The sky down to row `horizon`, with the light of the sun or the moon in it. Every row is a little different from the one above, too
/// little to see. Only the haze above the ground and the light around the moon are made of single dots.
pub fn sky(s: &mut Sprite, tones: &[Rgb; 9], horizon: i32, orb: Option<Orb>, night: bool) {
    sky_from(s, tones, 0.0, 1, horizon, orb, 0.55, night);
}
/// The same for a picture in the middle of a window: it begins with this tone of the sky, and row `calm` is where it starts to change.
/// `dots` = how much haze there is above the ground.
#[allow(clippy::too_many_arguments)]
fn sky_from(s: &mut Sprite, sky: &[Rgb; 9], tone: f32, calm: i32, horizon: i32, orb: Option<Orb>, dots: f32, night: bool) {
    let glow = tones(night).glow;
    let last = sky.len() - 1;
    // Rings of light, each a little weaker than the one inside of it.
    let rings: [(f32, f32); 4] = if night { [(1.35, 0.17), (1.85, 0.11), (2.55, 0.065), (3.5, 0.03)] } else { [(1.32, 0.46), (1.8, 0.30), (2.5, 0.17), (3.6, 0.075)] };
    for y in 0..s.h {
        // The upper edge is exactly the colour of what is above it.
        let down = ((y - calm) as f32 / (horizon - calm).max(1) as f32).clamp(0.0, 1.0);
        let at = tone + down.powf(1.15) * (last as f32 - tone);
        let i = (at as usize).min(last - 1);
        let row = sky[i].mix(sky[i + 1], at - i as f32);
        let haze = row.mix(sky[last], 0.35);
        let near = ((down - 0.72) / 0.28).max(0.0) * dots;
        for x in 0..s.w {
            let mut c = if on(x, y, near) { haze } else { row };
            if let Some(o) = orb {
                let far = (x as f32 + 0.5 - o.x as f32).hypot(y as f32 + 0.5 - o.y as f32) / o.r as f32;
                // Two rings melt into each other over a few dots.
                let blur = (GRID[(y & 3) as usize][(x & 3) as usize] as f32 / 15.0 - 0.5) * 0.22;
                if let Some((_, k)) = rings.iter().find(|r| far + blur < r.0) {
                    c = c.mix(glow, k * ((y - calm) as f32 / 8.0).clamp(0.0, 1.0));
                }
            }
            s.set(x, y, c);
        }
    }
}

/// The sun, or at night a crescent whose dark side one can just see.
pub fn orb(s: &mut Sprite, o: Orb, night: bool) {
    let t = tones(night);
    let r = o.r as f32;
    for y in -o.r - 1..=o.r {
        for x in -o.r - 1..=o.r {
            let (a, b) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = a.hypot(b);
            if d > r + 0.15 {
                continue;
            }
            let (px, py) = (o.x + x, o.y + y);
            if !night {
                // White hot above, golden towards the horizon, and row by row a little more of it.
                let k = 2.0 - ((b / r + 0.35) / 1.35).max(0.0) * 1.75;
                let i = (k as usize).min(1);
                s.set(px, py, t.light[i].mix(t.light[i + 1], k - i as f32));
                continue;
            }
            let bite = (a - r * 0.42).hypot(b + r * 0.24) - r * 0.84;
            if bite < 0.0 {
                let c = Rgb(s.at(px, py) & 0xFF_FFFF);
                s.set(px, py, c.mix(t.glow, if on(px, py, 0.55 - d / r * 0.35) { 0.10 } else { 0.05 }));
            } else {
                let mut k = 2.2 - (1.0 - bite / (r * 0.35)).clamp(0.0, 1.0) * 1.3 - (-a / r - 0.2).max(0.0) * 0.4;
                // A few seas and craters.
                for (cx, cy, cr) in [(-0.72, 0.12, 0.15), (-0.46, 0.62, 0.19), (-0.62, -0.38, 0.10), (-0.02, 0.82, 0.12), (-0.86, -0.10, 0.07)] {
                    let q = (a / r - cx).hypot(b / r - cy) / cr;
                    if q < 1.0 {
                        k -= 1.15;
                    } else if q < 1.45 && a / r - cx < 0.0 && b / r > cy {
                        k += 0.5;
                    }
                }
                s.set(px, py, step(&t.light, k, px, py));
            }
        }
    }
}

/// A star: its place, and how big it is, 0 to 2.
pub type Star = (i32, i32, u8);
/// The stars of this sky, as far as nothing stands in front of them. The biggest first.
pub fn stars(wide: i32, horizon: i32) -> Vec<Star> {
    let mut all: Vec<Star> = vec![];
    let mut n = 0;
    let want = wide * horizon / 190;
    while (all.len() as i32) < want && n < 4000 {
        n += 1;
        let (a, b) = (chance(n, 1), chance(n, 2));
        let (x, y) = ((a * wide as f32) as i32, 2 + (b.powf(1.25) * (horizon - 8) as f32) as i32);
        // More of them along one slanted band: the Milky Way.
        let band = (y as f32 - (horizon as f32 * 0.86 - x as f32 * 0.42)).abs();
        if chance(n, 3) > 0.30 + 0.70 * (-band * band / 160.0).exp() {
            continue;
        }
        let size = if all.len() < 5 { 2 } else if all.len() < 16 { 1 } else { 0 };
        let room = [3, 7, 17][size as usize];
        if all.iter().any(|s| (s.0 - x).abs() + (s.1 - y).abs() < room) || size == 2 && (x < 5 || x > wide - 6 || y < 4) {
            continue;
        }
        all.push((x, y, size));
    }
    all
}
/// One star, `k` from 0 to 1 as bright as it can be.
pub fn star(s: &mut Sprite, (x, y, size): Star, k: f32) {
    let t = &NIGHT;
    let back = Rgb(s.at(x, y) & 0xFF_FFFF);
    let white = t.light[2];
    s.set(x, y, back.mix(white, [0.22, 0.45, 0.70][size as usize] + 0.30 * k));
    if size == 2 {
        for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            s.set(x + a, y + b, back.mix(white, 0.14 + 0.30 * k));
            if k > 0.80 {
                s.set(x + 2 * a, y + 2 * b, back.mix(white, 0.13));
            }
        }
    }
}

const CLOUDS: [&[&str]; 3] = [
    &[
        "................aaaaaa............................",
        "..........aaaabbbbbbbbbaaaaaaa....................",
        "......bbbbbbbbbbbbbbbbbbbbbbbbbbbbaaaaa...........",
        "..ccccccccccbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbaaa....",
        "..........ccccccccccccbbbbbbbbbbbbccccccc.........",
        "...................ccccccccccccc..................",
    ],
    &["...........aaaaa.............", "....aaabbbbbbbbbbbaaaaa......", "bbbbbbbbbbbbbbbbbbbbbbbbbbaaa", "....cccccccccbbbbbbccccc.....", "..........cccccc............."],
    &["......aaaa...........", "..bbbbbbbbbbaaaaa....", "ccccccbbbbbbbbbbbbbaa", ".......ccccccc......."],
];
/// A thin cloud with its upper left corner here.
pub fn cloud(s: &mut Sprite, which: usize, x: i32, y: i32, night: bool) {
    let c = &tones(night).cloud;
    for (j, row) in CLOUDS[which % CLOUDS.len()].iter().enumerate() {
        for (i, k) in row.bytes().enumerate() {
            let tone = match k {
                b'a' => c[2],
                b'b' => c[1],
                b'c' => c[0],
                _ => continue,
            };
            let (px, py) = (x + i as i32, y + j as i32);
            // Where the sun shines through, it is nearly as bright as the sun.
            let back = Rgb(s.at(px, py) & 0xFF_FFFF);
            s.set(px, py, tone.mix(back, if night { 0.25 } else { 0.35 }));
        }
    }
}

/// Outlines of far mountains: how far along, and how high there, both from 0 to 1. Slopes of rubble, a step, and a worn flat top.
const FLAT: [(f32, f32); 11] = [(0.0, 0.0), (0.08, 0.20), (0.17, 0.46), (0.20, 0.52), (0.235, 0.88), (0.30, 1.0), (0.66, 0.96), (0.72, 0.80), (0.765, 0.50), (0.86, 0.24), (1.0, 0.0)];
const LONG: [(f32, f32); 12] = [(0.0, 0.0), (0.07, 0.28), (0.12, 0.34), (0.145, 0.62), (0.34, 0.70), (0.37, 0.93), (0.44, 1.0), (0.70, 1.0), (0.735, 0.70), (0.79, 0.44), (0.88, 0.22), (1.0, 0.0)];
/// A mountain far away, `w` wide at its foot, standing on row `base`. It's clearly land: wide and low, and its layers lie flat.
fn mountain(s: &mut Sprite, x: i32, base: i32, w: i32, h: i32, form: &[(f32, f32)], ramp: &[Rgb], seed: i32) {
    let high = |i: i32| {
        let u = (i as f32 + 0.5) / w as f32;
        let k = form.iter().rposition(|p| p.0 <= u).unwrap_or(0).min(form.len() - 2);
        let ((a, p), (b, q)) = (form[k], form[k + 1]);
        ((p + (q - p) * (u - a) / (b - a)) * h as f32).round() as i32
    };
    for i in 0..w {
        let top = high(i);
        // What falls to the right lies in the light.
        let fall = high(i - 2) - high(i + 2);
        for j in 0..top {
            let up = j as f32 / h as f32;
            let mut k: f32 = if fall > 1 { 2.6 } else if fall < -1 { 0.4 } else { 1.3 };
            if j == top - 1 {
                k += 0.9;
            } else if fall.abs() <= 1 && [0.52, 0.80].iter().any(|l| (up - l).abs() * (h as f32) < 0.5) && chance((i + seed) / 7, (up * 9.0) as i32 + seed) < 0.7 {
                // A layer of harder stone.
                k -= 0.8;
            }
            let (px, py) = (x + i, base - 1 - j);
            // The air in between gets thicker towards the ground.
            let c = step(ramp, k.clamp(0.0, (ramp.len() - 1) as f32), px, py);
            let back = Rgb(s.at(px, py) & 0xFF_FFFF);
            s.set(px, py, c.mix(back, ((0.55 - up) * 1.1).clamp(0.0, 0.6)));
        }
    }
}
const ARCH: [&str; 17] = [
    "............cddde.............",
    ".........bbcccccdddee.........",
    ".......aabbbbcccccccdde.......",
    "......aabbbbbbccccccccdde.....",
    ".....aaabb........bbccccde....",
    "....aaabb............bbccde...",
    "....aabb..............bbccde..",
    "...aaabb...............bccde..",
    "...aabb................bbccde.",
    "...aabb................bbccde.",
    "..aaabb................bbcccde",
    "..aaabbb...............bbcccde",
    "..aaabbb...............bbbccde",
    ".aaaabbbb.............bbbbcccd",
    ".aaaabbbbb...........bbbbbcccd",
    "aaaaabbbbbbb.......bbbbbbbcccc",
    "aaaaabbbbbbbbb...bbbbbbbbbcccc",
];
/// A rock that the wind has made a gate of.
fn arch(s: &mut Sprite, x: i32, base: i32, ramp: &[Rgb; 5]) {
    let h = ARCH.len() as i32;
    for (j, r) in ARCH.iter().enumerate() {
        for (i, k) in r.bytes().enumerate().filter(|k| k.1 != b'.') {
            let (px, py) = (x + i as i32, base - h + j as i32);
            let back = Rgb(s.at(px, py) & 0xFF_FFFF);
            s.set(px, py, ramp[(k - b'a') as usize].mix(back, (j as f32 / h as f32 - 0.45).max(0.0) * 0.8));
        }
    }
}

/// A dune: its peak, how far it reaches to the left and to the right, how high it is, and how far its crest swings.
#[derive(Clone, Copy)]
pub struct Dune {
    pub x: f32,
    pub y: f32,
    pub left: f32,
    pub right: f32,
    pub high: f32,
    pub swing: f32,
}
impl Dune {
    /// The row where the sand begins in this column.
    pub fn top(&self, x: f32) -> f32 {
        let (d, bow) = if x < self.x { ((self.x - x) / self.left, 1.55) } else { ((x - self.x) / self.right, 1.75) };
        self.y + self.high * (1.0 - (1.0 - d.min(1.0)).powf(bow))
    }
    /// The column where the lit side meets the shaded one, so many rows below the peak.
    fn crest(&self, down: f32) -> f32 {
        let v = (down / self.high).clamp(0.0, 1.6);
        self.x + self.swing * ((v * 3.4).sin() * 0.55 - v * v * 0.9)
    }
}
/// Sand from the dune down to row `until`. `lines` = how many rows apart the wind has drawn its lines, 0 = none.
pub fn dune(s: &mut Sprite, d: Dune, until: i32, ramp: &[Rgb; 5], lines: i32) {
    for x in 0..s.w {
        let top = d.top(x as f32 + 0.5);
        let from = top.round() as i32;
        for y in from.max(0)..until.min(s.h) {
            let down = y as f32 + 0.5 - d.y;
            let deep = (y - from) as f32;
            let away = x as f32 + 0.5 - d.crest(down);
            let c = if away < 0.0 {
                // In the shade: darkest right below the crest, and light from the ground further down.
                let k = 0.15 + (-away / 26.0).min(0.7) + (deep / d.high) * 0.55;
                step(&ramp[..2], k.min(1.0), x, y)
            } else if deep < 1.0 && away < d.right * 0.62 || away < 1.2 && down < d.high * 0.9 {
                ramp[4]
            } else {
                let mut k = 3.0 - (away / d.right).min(1.0) * 0.9 - (deep / d.high) * 0.75;
                if lines > 0 && deep > 3.0 {
                    // Lines of wind: long, broken, and flatter the lower they are.
                    let flat = (deep / (d.high * 1.6)).min(0.8);
                    let row = y as f32 - (top - d.y) * (1.0 - flat) + (x as f32 * 0.16).sin() * 0.9;
                    let n = (row / lines as f32).floor() as i32;
                    if (row.rem_euclid(lines as f32)) < 1.0 && chance((x + n * 5) / 9, n + 40) < 0.62 {
                        k -= 0.85;
                    }
                }
                step(ramp, k.clamp(1.6, 3.0), x, y)
            };
            s.set(x, y, c);
        }
    }
}

// ---- what stands in the sand ----

/// Rows of letters in these tones.
fn read(rows: &[&str], pal: impl Fn(char) -> Option<Rgb>) -> Sprite {
    Sprite::read(rows, pal)
}
/// Something on the ground: `x` = its middle, `ground` = the first row below it. With a shadow to the lower left.
fn stand(s: &mut Sprite, o: &Sprite, x: i32, ground: i32, shadow: i32) {
    let left = x - o.w / 2;
    if shadow > 0 {
        for j in 0..3 {
            for i in 0..shadow - j * 2 {
                let (px, py) = (left + o.w / 2 - i + j - 1, ground + j - 1);
                let c = s.at(px, py);
                if c != 0 {
                    s.set(px, py, Rgb(c & 0xFF_FFFF).mix(Rgb(0x3A1F3C), if j == 2 && !on(px, py, 0.5) { 0.0 } else { 0.32 }));
                }
            }
        }
    }
    s.put(o, left, ground - o.h);
}

const CACTUS: [&str; 34] = [
    "..........pp..p........",
    ".........pyPppp........",
    "..........Ppyp.........",
    "..........oooo.........",
    ".........oGglho........",
    "........oGgGglho.......",
    "........oGgGglho.......",
    "........oGgGglho.......",
    "........oDgGglho..oo...",
    "........oGgGglho.oglo..",
    "........oGgGglwo.oGlho.",
    "........oGgGglho.oGlho.",
    "..oo....oGgDglho.oGlho.",
    ".oglo...oGgGglho.oDlho.",
    ".oGlho..oGgGglho.oGlho.",
    ".oGlho..oGgGglho.oGlwo.",
    ".oGlho..oGgGglho.oGlho.",
    ".oDlho..oGgGglhooDglho.",
    ".oGlho..oDgGglhDGgglo..",
    ".oGlwo..oGgGglhglllo...",
    ".oGglhooooGgGglhDooo....",
    "..oGgllhhDgGglho.......",
    "...oGggllDgGgDho.......",
    "....oooooDgGglho.......",
    "........oGgGglho.......",
    "........oGgGglho.......",
    "........oGgDglho.......",
    "........oGgGglwo.......",
    "........oGgGglho.......",
    "........oDgGglho.......",
    "........oGgGglho.......",
    "........oGgGglho.......",
    "........oDGGgglo.......",
    ".......oDDGGGglgo......",
];
pub fn cactus(night: bool) -> Sprite {
    let t = tones(night);
    let g = &t.green;
    read(&CACTUS, |c| {
        Some(match c {
            'o' => g[0],
            'D' => g[0].mix(g[1], 0.5),
            'G' => g[1],
            'g' => g[2],
            'l' => g[3],
            'h' => g[3].mix(g[4], 0.45),
            'w' => g[4],
            'p' => if night { Rgb(0xD77F9C) } else { Rgb(0xF7A3A0) },
            'P' => if night { Rgb(0xA4557F) } else { Rgb(0xE0566A) },
            'y' => Rgb(0xFFD98A),
            _ => return None,
        })
    })
}
/// A small round one.
pub fn barrel(night: bool) -> Sprite {
    let g = &tones(night).green;
    read(
        &["....pP.....", "...pypP....", "..ooPpoo...", ".oGgGglho..", "oDgGgGglwo.", "oGgGgGglho.", "oGgGgGglho.", "oDgGgGgglo.", ".oDGgGglo.."],
        |c| {
            Some(match c {
                'o' => g[0],
                'D' => g[0].mix(g[1], 0.5),
                'G' => g[1],
                'g' => g[2],
                'l' => g[3],
                'h' => g[3].mix(g[4], 0.45),
                'w' => g[4],
                'p' => if night { Rgb(0xD77F9C) } else { Rgb(0xF7A3A0) },
                'P' => if night { Rgb(0xA4557F) } else { Rgb(0xE0566A) },
                'y' => Rgb(0xFFD98A),
                _ => return None,
            })
        },
    )
}
/// A clay pot, half sunk into the sand.
pub fn pot(night: bool) -> Sprite {
    let t = tones(night);
    let c = &t.clay;
    read(&["...ooooooo...", "..oBCDDDDDo..", "...oAABBCo...", "..oABBCCDDo..", ".oABBCCCDDDo.", "oABwBwCwDwDDo", "oAwBwBwCwDwDo", "oABBBCCCDDDDo", ".oABBBCCCCDo.", "..oAABBBCCo.."], |k| {
        Some(match k {
            'o' => t.edge,
            'A' => c[0],
            'B' => c[1],
            'C' => c[2],
            'D' => c[3],
            'w' => t.bone[1].mix(c[2], 0.25),
            _ => return None,
        })
    })
}
/// The skull of an ox that has been here for a long time.
pub fn skull(night: bool) -> Sprite {
    let t = tones(night);
    let b = &t.bone;
    read(
        &[
            "ow................ow",
            "obw..............ob.",
            ".obw............obw.",
            "..obbw..oooo..oobw..",
            "...oobbobwwwoobbo...",
            ".....oobbbwwwboo....",
            ".......obkbwkwo.....",
            ".......obkbwkwo.....",
            "........obbwwo......",
            "........oabbwo......",
            ".........okbko......",
            ".........obbwo......",
        ],
        |k| {
            Some(match k {
                'o' => b[0].mix(t.edge, 0.35),
                'a' => b[0],
                'b' => b[1],
                'w' => b[2],
                'k' => t.edge,
                _ => return None,
            })
        },
    )
}
const STONES: [&[&str]; 3] = [&["...oooo...", ".ooCDDDoo.", "oBBCCCDDDo", "oABBCCCCDo", "AABBBBCCCB"], &["..ooo..", ".oCDDo.", "oBBCDDo", "ABBBCCB"], &[".oo.", "oCDo", "ABCB"]];
pub fn stone(which: usize, night: bool) -> Sprite {
    let t = tones(night);
    let r = if night { [Rgb(0x2B2040), Rgb(0x3D2F56), Rgb(0x584670), Rgb(0x917BA6)] } else { [Rgb(0x7B4659), Rgb(0x9C6068), Rgb(0xC58B7C), Rgb(0xF5C79B)] };
    read(STONES[which % 3], |k| {
        Some(match k {
            'o' => t.edge.mix(r[1], if night { 0.2 } else { 0.35 }),
            'A' => r[0],
            'B' => r[1],
            'C' => r[2],
            'D' => r[3],
            _ => return None,
        })
    })
}
/// Dry grass: a few stalks that lean with the wind.
pub fn tuft(s: &mut Sprite, x: i32, ground: i32, high: i32, seed: i32, ramp: &[Rgb; 3], lean: f32) {
    let n = 4 + (chance(seed, 5) * 3.0) as i32;
    for i in 0..n {
        let f = i as f32 - (n - 1) as f32 / 2.0;
        let h = (high as f32 * (1.0 - f.abs() * 0.16) * (0.75 + 0.35 * chance(seed, i + 10))).round() as i32;
        for j in 0..h {
            let up = j as f32 / high as f32;
            let px = x as f32 + f * (0.7 + up * 1.7) + (up * up) * (lean + f * 0.4);
            let c = if j < h / 3 { ramp[0] } else if j < h - 1 && i % 2 == 0 { ramp[1] } else if j < h - 2 { ramp[0].mix(ramp[1], 0.5) } else { ramp[2] };
            s.set(px.round() as i32, ground - 1 - j, c);
        }
    }
}

// ---- all of it together ----

/// The desert behind the scene, and what of it is drawn again and again.
pub struct Place {
    of: (i32, i32, bool, bool, i32),
    pub back: Sprite,
    pub stars: Vec<Star>,
    pub orb: Orb,
    /// The row where the sky ends.
    pub horizon: i32,
    /// The dark sand in front of everything, on the last rows, and the row where it begins in each column.
    pub front: Sprite,
    pub ground: Vec<i32>,
}
/// The dark sand in front. It has the colour of what is below the picture. With grass on it when it isn't `calm`.
fn front(wide: i32, high: i32, night: bool, calm: bool) -> (Sprite, Vec<i32>) {
    let t = tones(night);
    let mut s = Sprite::new(wide, high);
    let w = wide as f32;
    let row = |x: i32| {
        let f = x as f32 / w;
        let hill = |at: f32, far: f32| (-((f - at) / far).powi(2)).exp();
        high as f32 * if calm { 0.80 - 0.30 * hill(-0.03, 0.17) - 0.36 * hill(1.05, 0.21) - 0.10 * hill(0.47, 0.16) } else { 0.80 - 0.52 * hill(-0.03, 0.17) - 0.60 * hill(1.05, 0.21) - 0.16 * hill(0.47, 0.16) }
    };
    if !calm {
        for (x, up, seed) in [(0.03, 9, 2), (0.075, 6, 5), (0.485, 6, 7), (0.945, 8, 12), (0.975, 10, 14)] {
            let x = (w * x) as i32;
            tuft(&mut s, x, row(x).round() as i32 + 1, up, seed, &[t.front[0], t.front[1], t.front[2]], 2.5);
        }
    }
    for x in 0..wide {
        let y = row(x).round() as i32;
        s.fill(x, y, 1, high - y, t.front[0]);
        // Light on what faces it.
        let down = row(x + 3) - row(x - 3);
        if calm {
            if down > 0.35 {
                s.set(x, y, t.front[1]);
            }
        } else if down > 0.35 {
            s.set(x, y, t.front[2]);
            if on(x, y + 1, (down * 0.4).min(0.8)) {
                s.set(x, y + 1, t.front[1]);
            }
        } else if down > -0.3 {
            s.set(x, y, t.front[1]);
        }
    }
    (s, (0..wide).map(|x| row(x).round() as i32).collect())
}
/// Three soft dunes in two tones each, for when something else is worth looking at: from row `top` down, `high` rows in all.
fn soft_dunes(s: &mut Sprite, top: f32, high: f32, night: bool) {
    let t = tones(night);
    let wide = s.w as f32 / 186.0;
    // Where the peak is, how far it reaches to both sides, how high it is, how its crest swings, the sand and its shaded side.
    for (x, y, left, right, up, swing, sand, shade) in [
        (0.34, 0.0, 90.0, 130.0, 0.35, 8.0, t.far[2].mix(t.sky[8], 0.25), t.far[1].mix(t.far[2], 0.66)),
        (0.86, 0.13, 120.0, 90.0, 0.58, 10.0, t.mid[2].mix(t.far[2], 0.45), t.mid[1].mix(t.mid[2], 0.66)),
        (0.29, 0.48, 90.0, 170.0, 0.47, 12.0, t.mid[2].mix(t.near[2], 0.35), t.mid[1].mix(t.near[2], 0.66)),
    ] {
        let d = Dune { x: s.w as f32 * x, y: top + high * y, left: left * wide, right: right * wide, high: high * up, swing: (swing * wide.clamp(0.6, 1.4)).min(high * up * 0.34) };
        for x in 0..s.w {
            let from = d.top(x as f32 + 0.5).round() as i32;
            for y in from.max(0)..s.h {
                s.set(x, y, if (x as f32 + 0.5) < d.crest(y as f32 + 0.5 - d.y) { shade } else { sand });
            }
        }
    }
}
impl Place {
    /// Is this still the right one?
    pub fn fits(&self, wide: i32, high: i32, night: bool, calm: bool) -> bool {
        self.of == (wide, high, night, calm, quarter())
    }
    /// `calm` = programs stand in front of it: then it's only sky and a few soft dunes.
    pub fn new(wide: i32, high: i32, night: bool, calm: bool) -> Place {
        let t = tones(night);
        let (w, h) = (wide as f32, high as f32);
        let k = h / 126.0;
        let horizon = (h * 0.62) as i32;
        let time = quarter();
        let (air, low) = sky_at(night, time);
        let orb_at = Orb { x: wide - (38.0 * k) as i32, y: (h * (0.235 + 0.055 * low)) as i32, r: ((if night { 15.0 } else { 16.0 }) * k).round() as i32 };
        let mut s = Sprite::new(wide, high);
        sky(&mut s, &air, horizon, Some(orb_at), night);
        let mut free = s.clone();
        orb(&mut s, orb_at, night);
        // Thin clouds. One of them passes in front of the sun.
        for (n, x, y) in [(0, w * 0.10, h * 0.20), (1, w - 66.0 * k, h * 0.30), (2, w * 0.42, h * 0.105), (1, w * 0.36, h * 0.40)] {
            if !night || n != 1 || x < w * 0.5 {
                cloud(&mut s, n, x as i32, y as i32, night);
            }
        }
        let row = |f: f32| h * f;
        if calm {
            soft_dunes(&mut s, row(0.61), h * 0.35, night);
        } else {
            // Far mountains, in the colours of the haze.
            let base = horizon + 4;
            for (x, mw, mh, form, seed) in [(-0.10, 84, 9, &LONG[..], 3), (0.52, 96, 10, &FLAT[..], 8)] {
                mountain(&mut s, (w * x) as i32, base, mw, (mh as f32 * k) as i32, form, &t.haze, seed);
            }
            mountain(&mut s, (w * 0.135) as i32, base + 1, 78, (15.0 * k) as i32, &FLAT, &t.rock, 11);
            arch(&mut s, (w * 0.665) as i32, base + 2, &t.rock);
            // Dunes, from far to near.
            for d in [
                Dune { x: w * 0.90, y: row(0.615), left: 46.0, right: 60.0, high: 12.0 * k, swing: 9.0 },
                Dune { x: w * 0.40, y: row(0.60), left: 40.0, right: 70.0, high: 14.0 * k, swing: 10.0 },
                Dune { x: w * 0.06, y: row(0.625), left: 40.0, right: 60.0, high: 12.0 * k, swing: 8.0 },
            ] {
                dune(&mut s, d, high, &t.far, 0);
            }
            for d in [
                Dune { x: w * 0.70, y: row(0.655), left: 62.0, right: 80.0, high: 24.0 * k, swing: 18.0 },
                Dune { x: w * 0.17, y: row(0.69), left: 50.0, right: 88.0, high: 24.0 * k, swing: 16.0 },
            ] {
                dune(&mut s, d, high, &t.mid, 5);
            }
            dune(&mut s, Dune { x: w * 0.52, y: row(0.80), left: 90.0, right: 110.0, high: 20.0 * k, swing: 30.0 }, high, &t.near, 5);
            // What tells a story.
            let floor = |f: f32| (h * f) as i32;
            stand(&mut s, &cactus(night), (w * 0.085) as i32, floor(0.915), 16);
            stand(&mut s, &barrel(night), (w * 0.175) as i32, floor(0.945), 7);
            stand(&mut s, &skull(night), (w * 0.455) as i32, floor(0.925), 9);
            stand(&mut s, &pot(night), (w * 0.80) as i32, floor(0.90), 9);
            stand(&mut s, &stone(0, night), (w * 0.92) as i32, floor(0.90), 7);
            stand(&mut s, &stone(1, night), (w * 0.955) as i32, floor(0.91), 5);
            stand(&mut s, &stone(2, night), (w * 0.60) as i32, floor(0.90), 3);
            tuft(&mut s, (w * 0.70) as i32, floor(0.915), 8, 3, &t.grass, 2.0);
            tuft(&mut s, (w * 0.30) as i32, floor(0.90), 7, 8, &t.grass, 1.5);
        }
        for (a, b) in free.px.iter_mut().zip(&s.px) {
            *a = (*a == *b) as u32;
        }
        let stars = if night { stars(wide, horizon).into_iter().filter(|(x, y, _)| free.at(*x, *y) == 1).collect() } else { vec![] };
        for n in &stars {
            if n.2 == 0 {
                star(&mut s, *n, chance(n.0, n.1));
            }
        }
        let (front, ground) = front(wide, (22.0 * k) as i32, night, calm);
        let ground = ground.into_iter().map(|y| y + high - front.h).collect();
        Place { of: (wide, high, night, calm, time), back: s, stars, orb: orb_at, horizon, front, ground }
    }
}

// ---- pieces of it for other pictures ----

/// A piece of desert behind words: a calm sky, soft dunes in two tones, and nothing on the ground. All rows are counted from above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub wide: i32,
    pub high: i32,
    /// The sand in front begins here. Whatever is in the picture stands on it.
    pub ground: i32,
    /// So far above that the dunes reach. 0 = only sky and the ground.
    pub dunes: i32,
    pub orb: Option<Orb>,
    /// The sky doesn't change above this row.
    pub calm: i32,
    /// Stars and clouds only from this column on.
    pub free: i32,
    /// The colour of the sky at the top, 0 to 8 in [`Tones::sky`]: 0 is what the panel is made of, 3 what its boxes are made of.
    pub tone: f32,
    /// The sand in front, and its lit edge. `None` = as dark as the strip below the scene.
    pub front: Option<(Rgb, Rgb)>,
}
impl Piece {
    pub fn new(wide: i32, high: i32) -> Piece {
        Piece { wide, high, ground: high - 12, dunes: high * 3 / 10, orb: None, calm: 1, free: 0, tone: 0.0, front: None }
    }
    pub fn draw(&self, night: bool) -> Sprite {
        let t = tones(night);
        let mut s = Sprite::new(self.wide, self.high);
        let w = self.wide as f32;
        let horizon = (self.ground - self.dunes * 7 / 10).max(self.calm + 1);
        sky_from(&mut s, &t.sky, self.tone, self.calm, horizon, self.orb, 0.0, night);
        let plain = s.clone();
        if let Some(o) = self.orb {
            orb(&mut s, o, night);
        }
        for (n, x, y) in [(1, 0.70, 0.40), (2, 0.24, 0.62)] {
            let (x, y) = ((w * x) as i32, self.calm + ((horizon - self.calm) as f32 * y) as i32);
            // The sun shines through a cloud, but a crescent would only look broken.
            let hides = night && self.orb.is_some_and(|o| (x + 14 - o.x).abs() < o.r + 18 && (y + 2 - o.y).abs() < o.r + 5);
            if self.dunes > 0 && x >= self.free && horizon - self.calm > 40 && !hides {
                cloud(&mut s, n, x, y, night);
            }
        }
        if night {
            for n in stars(self.wide, horizon.max(9)).into_iter().filter(|n| n.0 >= self.free && n.1 > self.calm) {
                if s.at(n.0, n.1) == plain.at(n.0, n.1) {
                    star(&mut s, n, chance(n.0, n.1));
                }
            }
        }
        if self.dunes > 0 {
            soft_dunes(&mut s, (self.ground - self.dunes) as f32, self.dunes as f32, night);
        }
        let (body, crest) = self.front.unwrap_or((t.front[0], t.front[1]));
        for x in 0..self.wide {
            let y = self.ground + ((x as f32 / 41.0 + 1.2).sin() * 1.2).round() as i32;
            s.fill(x, y, 1, self.high - y, body);
            s.set(x, y, crest);
        }
        s
    }
}

pub use crate::carpet::{ABOVE as RUG_ABOVE, rug};
