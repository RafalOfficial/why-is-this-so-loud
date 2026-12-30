//! Pictures as rows of letters, and the board on which a whole animal is put together from them. A letter is one dot, and the colour
//! of a letter is in [`COLOURS`]. A number after it says how many there are in a row: `oK3O` is `oKKKO`.
use super::Drawn;
use kit::Sprite;
use std::collections::HashMap;

/// One part of an animal. `x` and `y` say where its upper left dot is, seen from the point on the ground.
pub struct Pic {
    pub x: i32,
    pub y: i32,
    w: usize,
    /// Row after row. A point is empty.
    dots: Vec<u8>,
    /// Where the head goes with it.
    pub head: (i32, i32),
}
/// All parts of one animal, by name. Looking to the right and looking to the left are two pictures, because the light comes from the
/// right both times.
pub struct Book {
    right: HashMap<&'static str, Vec<Pic>>,
    left: HashMap<&'static str, Vec<Pic>>,
}

impl Book {
    /// A picture begins with `= side name x y`, and perhaps the place of the head. The side is `>`, `<` or `*` for both.
    pub fn read(text: &'static str) -> Book {
        let mut b = Book { right: HashMap::new(), left: HashMap::new() };
        for part in text.split("= ").skip(1) {
            let mut rows = part.lines();
            let mut first = rows.next().unwrap_or_default().split(' ');
            let (side, name) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
            let mut n = first.map(|n| n.parse().unwrap_or(0));
            let mut next = || n.next().unwrap_or(0);
            let (x, y, head) = (next(), next(), (next(), next()));
            let rows: Vec<Vec<u8>> = rows.map(long).collect();
            let w = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
            let dots: Vec<u8> = rows.into_iter().flat_map(|mut r| {
                r.resize(w, b'.');
                r
            }).collect();
            for (to, not) in [(&mut b.right, "<"), (&mut b.left, ">")] {
                if side != not {
                    to.entry(name).or_default().push(Pic { x, y, w, dots: dots.clone(), head });
                }
            }
        }
        b
    }
    /// All pictures with this name, one after the other.
    pub fn all(&self, left: bool, name: &str) -> &[Pic] {
        let of = if left { &self.left } else { &self.right };
        let found = of.get(name).map_or(&[][..], |v| v);
        debug_assert!(!found.is_empty(), "no picture {name}");
        found
    }
    /// Number `n` of them, or the last one.
    pub fn one(&self, left: bool, name: &str, n: usize) -> &Pic {
        static NONE: Pic = Pic { x: 0, y: 0, w: 1, dots: vec![], head: (0, 0) };
        let all = self.all(left, name);
        all.get(n).or(all.last()).unwrap_or(&NONE)
    }
}

/// `oK3O` -> `oKKKO`
fn long(row: &str) -> Vec<u8> {
    let (mut out, mut n) = (vec![], 0);
    let again = |out: &mut Vec<u8>, n: &mut usize| {
        if let (Some(&c), 2..) = (out.last(), *n) {
            out.resize(out.len() + *n - 1, c);
        }
        *n = 0;
    };
    for c in row.bytes() {
        if c.is_ascii_digit() {
            n = n * 10 + (c - b'0') as usize;
        } else {
            again(&mut out, &mut n);
            out.push(c);
        }
    }
    again(&mut out, &mut n);
    out
}

const W: i32 = 144;
const H: i32 = 120;
/// The point on the ground on the board.
const MID: i32 = 72;
const FOOT: i32 = 96;

pub struct Board {
    px: [u8; (W * H) as usize],
    /// Left, top, right and bottom of what is drawn.
    used: (i32, i32, i32, i32),
}
impl Board {
    pub fn new() -> Board {
        Board { px: [0; (W * H) as usize], used: (W, H, 0, 0) }
    }
    /// Lays a part on top, moved by whole dots.
    pub fn put(&mut self, p: &Pic, x: i32, y: i32) {
        let (x, y) = (MID + p.x + x, FOOT + p.y + y);
        for (j, row) in p.dots.chunks_exact(p.w).enumerate() {
            let y = y + j as i32;
            for (i, &c) in row.iter().enumerate() {
                let x = x + i as i32;
                if c == b'.' {
                    continue;
                }
                debug_assert!((0..W).contains(&x) && (0..H).contains(&y), "a dot falls off the board: {x}, {y}");
                if (0..W).contains(&x) && (0..H).contains(&y) {
                    let at = &mut self.px[(y * W + x) as usize];
                    *at = on_top(c, *at);
                    self.used = (self.used.0.min(x), self.used.1.min(y), self.used.2.max(x + 1), self.used.3.max(y + 1));
                }
            }
        }
    }
    /// One dot, for sand and feathers that fly.
    pub fn dot(&mut self, x: i32, y: i32, c: u8) {
        self.put(&Pic { x, y, w: 1, dots: vec![c], head: (0, 0) }, 0, 0);
    }
    pub fn done(&mut self) -> Drawn {
        self.close();
        let (l, t, r, b) = self.used;
        self.cut(l, t, r, b)
    }
    /// A part of it, always the same: from `x` and `y`, seen from the point on the ground.
    pub fn window(&mut self, x: i32, y: i32, w: i32, h: i32) -> Sprite {
        self.close();
        let (l, t) = (MID + x, FOOT + y);
        self.cut(l.max(0), t.max(0), (l + w).min(W), (t + h).min(H)).pic
    }
    /// He can stand on a white window: where fur or a soft line has come to the edge, it gets an outline after all.
    fn close(&mut self) {
        let (l, t, r, b) = self.used;
        for y in t.max(1)..b.min(H - 1) {
            for x in l.max(1)..r.min(W - 1) {
                let i = (y * W + x) as usize;
                if matches!(self.px[i], b'I'..=b'N' | b'a'..=b'd') {
                    let round = [i - 1, i + 1, i - W as usize, i + W as usize].iter().filter(|j| self.px[**j] != 0).count();
                    // A grain of sand has nobody next to it.
                    if round == 2 || round == 3 {
                        self.px[i] = b'o';
                    }
                }
            }
        }
    }
    fn cut(&self, l: i32, t: i32, r: i32, b: i32) -> Drawn {
        let mut pic = Sprite::new((r - l).max(1), (b - t).max(1));
        for y in t..b {
            let (from, to) = ((y * W + l) as usize, ((y - t) * pic.w) as usize);
            for (d, &c) in pic.px[to..to + (r - l).max(0) as usize].iter_mut().zip(&self.px[from..]) {
                *d = COLOURS[c as usize & 127];
            }
        }
        Drawn { pic, mid: MID - l, foot: FOOT - t }
    }
}

/// An outline that lies on the animal itself is only a fold in its fur: it gets softer.
fn on_top(c: u8, under: u8) -> u8 {
    match (c, under) {
        (_, 0) | (_, b'x' | b'X') => c,
        (b'o' | b'O', b'o') => b'o',
        (b'o' | b'O', b'I' | b'J' | b'K') => b'I',
        (b'o' | b'O', _) => b'J',
        (b'x' | b'X', b'l' | b'm' | b's' | b't' | b'u' | b'v' | b'y' | b'z') => b'l',
        (b'x' | b'X', _) => b'e',
        _ => c,
    }
}

const COLOURS: [u32; 128] = {
    let mut t = [0; 128];
    let all: [(u8, u32); 51] = [
        // Outlines: in the shade, in the light. Eyes and nose.
        (b'o', 0x4A2738),
        (b'O', 0x7E3F38),
        (b'k', 0x2A1526),
        (b'n', 0x6E3B5C),
        (b'w', 0xFFFFFF),
        // Orange fur from dark to light.
        (b'I', 0x8C4038),
        (b'J', 0xB55B3C),
        (b'K', 0xCF7440),
        (b'L', 0xF2A25C),
        (b'M', 0xFFC078),
        (b'N', 0xFFDD9C),
        // Sand.
        (b'U', 0xCF7440),
        (b'V', 0xB55B3C),
        // Cream, and the pink in his ears.
        (b'a', 0xC98F80),
        (b'b', 0xEBC1A6),
        (b'c', 0xFFF0D8),
        (b'd', 0xFFFBF2),
        (b'q', 0xA94F66),
        (b'p', 0xD6707C),
        (b'P', 0xEF8F8F),
        (b'r', 0xFFB4A6),
        // The pigeon: outlines, grey, green, violet, feet, eye, beak.
        (b'x', 0x2E1F42),
        (b'T', 0x2E1F42),
        (b'X', 0x5B4B78),
        (b'e', 0x3F3A5E),
        (b'f', 0x5F628C),
        (b'g', 0x8389B0),
        (b'h', 0xA8B0CF),
        (b'i', 0xCDD5E6),
        (b'j', 0xEEF2F6),
        (b'l', 0x1F5B5E),
        (b'm', 0x2F8F7C),
        (b's', 0x5CCB9A),
        (b't', 0xB4F2B6),
        (b'u', 0x4A2A6C),
        (b'v', 0x7B439B),
        (b'y', 0xB667C2),
        (b'z', 0xEBA4DC),
        (b'Q', 0xA23F5C),
        (b'R', 0xD9607A),
        (b'S', 0xF58E9B),
        (b'Y', 0xF7A13A),
        (b'Z', 0xD9641E),
        (b'W', 0xFFD27A),
        (b'B', 0x4A4060),
        (b'C', 0x8F86A3),
        // What they wear: grey on white, and the headphones from dark to light.
        (b'G', 0xD5CEDC),
        (b'H', 0xA79DB4),
        (b'D', 0x4B3A63),
        (b'E', 0x7D6698),
        (b'F', 0xB9A3CF),
    ];
    let mut i = 0;
    while i < all.len() {
        t[all[i].0 as usize] = 0xFF00_0000 | all[i].1;
        i += 1;
    }
    t
};

/// A number from 0 to 1 that is always the same for the same two.
pub fn chance(n: u32, seed: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9E37_79B1) ^ seed.wrapping_mul(0x85EB_CA77);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    ((h ^ h >> 15) & 0xFFFF) as f32 / 65536.0
}
/// Something small that happens about once in `every` seconds and takes `long`: how much of it has passed, if it happens now.
pub fn sometimes(t: f32, every: f32, long: f32, seed: u32) -> Option<f32> {
    let n = (t / every).floor();
    let since = t - n * every - chance(n as u32, seed) * (every - long);
    (t > 0.0 && (0.0..long).contains(&since)).then_some(since)
}
/// 0 to 1 while `t` goes from `a` to `b`, slow at both ends.
pub fn ease(t: f32, a: f32, b: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}
