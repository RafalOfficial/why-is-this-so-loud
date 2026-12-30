//! Every program that plays is a balloon in its colour. It wants up, and the carpet holds it down. All in fine dots.
use kit::{Rgb, Sprite};
use std::{collections::HashMap, rc::Rc};

/// So many steps of light there are inside of one. They are so close together that one doesn't see a step.
pub const GLOWS: usize = 12;
/// They are this wide, and so high without the basket.
const SIZES: [(i32, i32); 4] = [(30, 32), (24, 26), (20, 22), (16, 18)];
/// How wide a balloon gets when each has so many dots of room.
pub fn wide(each: f32) -> i32 {
    SIZES.iter().map(|s| s.0).find(|w| *w as f32 + 6.0 <= each).unwrap_or(16)
}

/// The tones of the colours the programs have: deep shadow, shadow, the colour itself, the lighter strips, and where the light hits.
const TONES: [[u32; 5]; 8] = [
    [0x4A2F6B, 0x634586, 0x7D5A9E, 0x9A78BC, 0xD9BCE6],
    [0x245A6B, 0x2F7A82, 0x3F9E97, 0x63BBA6, 0xBDE8CA],
    [0x8F2F4A, 0xBE4148, 0xE8604C, 0xF5856A, 0xFFC6A6],
    [0xA8682F, 0xCF8A33, 0xF0B23E, 0xF9CB62, 0xFFEDB2],
    [0x36457F, 0x4560A0, 0x5A7FC0, 0x7FA3DA, 0xCBE0F7],
    [0x6E2C5C, 0x913F6D, 0xB4577F, 0xD17C9A, 0xF7C6D0],
    [0x3B5E48, 0x527C48, 0x6F9A4A, 0x97BA60, 0xDBE8A8],
    [0x7C4038, 0xA15A38, 0xC77A3F, 0xE09A58, 0xFFD6A0],
];
fn own(c: Rgb) -> [Rgb; 5] {
    TONES.iter().find(|t| t[2] == c.0).map(|t| t.map(Rgb)).unwrap_or([c.shade(-0.45), c.shade(-0.22), c, c.shade(0.2), c.shade(0.55)])
}
fn tones(c: Rgb, night: bool) -> [Rgb; 5] {
    let own = own(c);
    if !night {
        return own;
    }
    let dark = Rgb(0x1E1536);
    [own[0].mix(dark, 0.45), own[1].mix(dark, 0.38), own[2].mix(dark, 0.26), own[3].mix(dark, 0.24), own[4].mix(Rgb(0xB9A4DC), 0.30)]
}

/// One balloon: the cloth, and the basket that hangs below it and swings by itself.
pub struct Balloon {
    pub cloth: Sprite,
    pub basket: Sprite,
}
impl Balloon {
    fn new(c: Rgb, w: i32, glow: usize, night: bool) -> Balloon {
        let h = SIZES.iter().find(|s| s.0 == w).map_or(w * 16 / 15, |s| s.1);
        Balloon::of(c, w, h, glow, night)
    }
    /// In any size, for the clip: also wider and flatter, as when somebody lands on it.
    pub fn of(c: Rgb, w: i32, h: i32, glow: usize, night: bool) -> Balloon {
        let t = tones(c, night);
        let r = w as f32 / 2.0;
        // Where it is widest.
        let belly = r.min(h as f32 * 0.47);
        // A half ball, and below it narrower and narrower down to the mouth.
        let half = |y: i32| {
            let y = y as f32 + 0.5;
            let f = if y < belly { r * (1.0 - (1.0 - y / belly).powi(2)).sqrt() } else { r * (1.0 - 0.80 * ((y - belly) / (h as f32 - belly)).powf(1.85)) };
            (f.round() as i32).max(2)
        };
        let light = glow as f32 / (GLOWS - 1) as f32;
        // From inside it shines in its own colour, only warmer.
        let shine = own(c)[3].mix(own(c)[4], 0.35).mix(Rgb(0xFFC46A), 0.30);
        let mut s = Sprite::new(w, h);
        let mid = w / 2;
        for y in 0..h {
            let q = half(y);
            // The flame is at the mouth, so it's brightest there.
            let down = y as f32 / h as f32;
            let warm = if night { (0.10 + (down - 0.10).max(0.0).powf(1.25) * 1.02) * light } else { ((down - 0.5).max(0.0) / 0.5).powi(2) * 0.40 * light };
            for x in -q..q {
                let u = (x as f32 + 0.5) / q as f32;
                // Five strips of cloth. Every second one is lighter, and the left side lies in the shade.
                let mut c = match u {
                    u if u < -0.74 => t[1],
                    u if u < -0.28 => t[2],
                    u if u < 0.28 => t[3],
                    u if u < 0.74 => t[2],
                    _ => t[3],
                };
                if x == -q {
                    c = t[1].mix(t[0], 0.7);
                } else if x == -q + 1 && w > 20 {
                    c = t[1];
                } else {
                    // Where the sun or the moon looks at it.
                    let spot = ((u - 0.50) / 0.17).powi(2) + (((y as f32 + 0.5) / belly - 0.50) / 0.24).powi(2);
                    if spot < 1.0 {
                        c = if spot < 0.45 { t[4] } else { t[3].mix(t[4], 0.45) };
                    }
                }
                s.set(mid + x, y, c.mix(shine, warm));
            }
        }
        Balloon { cloth: s, basket: basket(w, light, night) }
    }
    /// Lays it into the picture, the middle of its top here. The basket hangs `lag` dots to the side.
    pub fn put(&self, s: &mut Sprite, x: i32, top: i32, lag: i32) {
        s.put(&self.basket, x - self.basket.w / 2 + lag, top + self.cloth.h);
        s.put(&self.cloth, x - self.cloth.w / 2, top);
    }
}
/// The flame, four ropes of which one sees two, and the basket.
fn basket(w: i32, light: f32, night: bool) -> Sprite {
    let rows: &[&str] = match w {
        28.. => &["r..ff..r", "r..FF..r", ".r....r.", ".r....r.", "aabbbbcc", "abbbbbbc", "aabbbbbc", "abbbbbbc", ".aabbbc."],
        24.. => &["r.ff.r", "r.FF.r", "r....r", "abbbcc", "aabbbc", "abbbbc", ".aabc."],
        20.. => &["r.ff.r", "r.FF.r", "abbbcc", "aabbbc", ".abbc."],
        _ => &["rffr", "r..r", "abbc", "aabc"],
    };
    let (rope, wood) = if night { (Rgb(0x7E627C), [Rgb(0x4A2C40), Rgb(0x7A4848), Rgb(0xB57E62)]) } else { (Rgb(0x7C4353), [Rgb(0x6B3A45), Rgb(0x9A5E4E), Rgb(0xD39A72)]) };
    let fire = if light > 0.12 { [Rgb(0xFFF3BE), Rgb(0xF9B04A)] } else { [rope, rope] };
    Sprite::read(rows, |k| {
        Some(match k {
            'r' => rope,
            'f' => fire[0],
            'F' => fire[1],
            'a' => wood[0],
            'b' => wood[1],
            'c' => wood[2],
            _ => return None,
        })
    })
}

/// One without air, flat on the ground: `w` wide, and only a few dots high. Somebody has stomped on it.
pub fn flat(c: Rgb, w: i32, night: bool) -> Sprite {
    let t = tones(c, night);
    let mut s = Sprite::new(w, 7);
    for (y, cut) in [5, 2, 1, 0, 0, 1, 3].into_iter().enumerate() {
        for x in cut..w - cut {
            let u = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let strip = u.abs() < 0.24 || u.abs() > 0.68;
            let c = match y {
                0 => if u > -0.3 { t[4] } else { t[3] },
                1 => if strip { t[4].mix(t[3], 0.6) } else { t[3] },
                2 | 3 => if strip { t[3] } else { t[2] },
                4 => if strip { t[2] } else { t[1] },
                _ => t[1].mix(t[0], if y == 5 { 0.3 } else { 0.9 }),
            };
            s.set(x, y as i32, if x < cut + 2 { t[1] } else { c });
        }
    }
    s
}

type Key = (u32, i32, usize, bool);
/// Every balloon is drawn once in each light, and kept.
#[derive(Default)]
pub struct Balloons {
    all: HashMap<Key, Rc<Balloon>>,
}
impl Balloons {
    pub fn get(&mut self, c: Rgb, w: i32, glow: usize, night: bool) -> Rc<Balloon> {
        if self.all.len() > 200 {
            self.all.clear();
        }
        self.all.entry((c.0, w, glow, night)).or_insert_with(|| Rc::new(Balloon::new(c, w, glow, night))).clone()
    }
}

/// Where it would be without the fox: the same round shape, but pale, down to row `until`.
pub fn pale(s: &mut Sprite, of: &Balloon, c: Rgb, x: i32, top: i32, until: i32, night: bool) {
    let air = if night { Rgb(0x8E7CB4) } else { Rgb(0xFFE7D6) };
    let (cloth, rim) = (&of.cloth, air.mix(Rgb(0xFFFFFF), if night { 0.12 } else { 0.4 }));
    let mid = cloth.w / 2;
    for j in 0..(until - top).min(cloth.h) {
        for i in 0..cloth.w {
            if cloth.at(i, j) == 0 {
                continue;
            }
            let edge = cloth.at(i + 2, j) == 0 || cloth.at(i, j - 1) == 0;
            let strip = (i - mid).abs() < cloth.w * 14 / 100 || (i - mid).abs() > cloth.w * 36 / 100;
            s.set(x - mid + i, top + j, if edge { rim } else { air.mix(c, if strip { 0.07 } else { 0.24 }) });
        }
    }
}
