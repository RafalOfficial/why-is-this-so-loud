//! The flying carpet: it is the limit. The fox sits on it, and everything below it stays below it. In fine dots.
use kit::{Rgb, Sprite};

/// Rows above the one he stands on, and rows below it.
pub const ABOVE: i32 = 4;
pub const BELOW: i32 = 5;

/// The weave. Each letter is a colour, each row one row of the carpet, from the far edge to the near one.
const WEAVE: [&str; 9] = [
    "tttttttttttttttttttt",
    "rrrrrrrrrggrrrrrrrrr",
    "rrrbrrrggccggrrrbrrr",
    "rrbcbrggcqqcggrbcbrr",
    "rrrbrrrggccggrrrbrrr",
    "rrrrrrrrrggrrrrrrrrr",
    "TTTTTTTTTTTTTTTTTTTT",
    "dddddddddddddddddddd",
    "eeeeeeeeeeeeeeeeeeee",
];
/// How much further in the far edge begins: one looks at it from a little above.
const IN: [i32; 9] = [7, 6, 5, 4, 3, 2, 0, 0, 1];

/// Shade, colour and light of one thread.
type Thread = [Rgb; 3];
fn thread(k: u8, night: bool) -> Thread {
    let c = match (k, night) {
        (b't', false) => [0xB8733C, 0xD9984A, 0xF0BC68],
        (b'T', false) => [0xE0A048, 0xF8CC78, 0xFFE9B0],
        (b'r', false) => [0x8C2A40, 0xB03A47, 0xCB5450],
        (b'g', false) => [0xC98238, 0xEDAE4C, 0xFFD27A],
        (b'c', false) => [0xE0BFA0, 0xFFEFD2, 0xFFFAEC],
        (b'q', false) => [0x1F6E70, 0x2F9490, 0x58B8A8],
        (b'b', false) => [0xC96A4C, 0xEE935E, 0xFFB47C],
        (b'd', false) => [0x54193A, 0x6C2140, 0x842C48],
        (b'e', false) => [0x3E1C38, 0x4A2238, 0x5A2A40],
        (b't', true) => [0x8A5A4C, 0xB07C58, 0xD6A470],
        (b'T', true) => [0xC08A5C, 0xF0C27E, 0xFFE6B4],
        (b'r', true) => [0x5E1F42, 0x83304E, 0xA5465C],
        (b'g', true) => [0x9A6440, 0xCE9250, 0xF4C078],
        (b'c', true) => [0xB79CB0, 0xEAD6D2, 0xFFF3E4],
        (b'q', true) => [0x1C4C62, 0x2A7480, 0x4C9E9C],
        (b'b', true) => [0x9A5058, 0xCB7862, 0xEB9C7C],
        (b'd', true) => [0x32122E, 0x461A38, 0x5A2442],
        _ => [0x1B1029, 0x1F1230, 0x2A183A],
    };
    c.map(Rgb)
}

/// Lays the carpet from column `x0` to `x1`. `row` = the row he stands on in each column, `light` = -1 where the cloth
/// lies in a shadow, 0, or 1 where it turns towards the light.
pub fn lay(s: &mut Sprite, x0: i32, x1: i32, row: impl Fn(i32) -> i32, light: impl Fn(i32, i32) -> i32, night: bool) {
    // A short one is also less deep.
    let small = x1 - x0 < 80;
    let mid = (x0 + x1) as f32 / 2.0;
    let half = (x1 - x0) as f32 / 2.0;
    let threads: Vec<(u8, Thread)> = b"tTrgcqbde".iter().map(|k| (*k, thread(*k, night))).collect();
    let find = |k: u8| threads.iter().find(|t| t.0 == k).unwrap().1;
    for x in x0..=x1 {
        let y = row(x) - ABOVE;
        for (j, weave) in WEAVE.iter().enumerate() {
            let inner = if small { IN[j] * 4 / 7 } else { IN[j] };
            if x < x0 + inner || x > x1 - inner {
                continue;
            }
            // Further away the pattern is narrower, too.
            let u = ((x as f32 + 0.5 - mid) * half / (half - inner as f32)).floor() as i32 + 10;
            let k = weave.as_bytes()[u.rem_euclid(20) as usize];
            let edge = x < x0 + inner + 2 || x > x1 - inner - 2;
            let k = if edge && (1..6).contains(&j) { b't' } else { k };
            s.set(x, y + j as i32, find(k)[(1 + light(x, j as i32)).clamp(0, 2) as usize]);
        }
    }
}

/// The threads at both ends. `lag` = how far they stream to the left (below 0) or to the right.
pub fn fringe(s: &mut Sprite, x: i32, y: i32, left: bool, lag: f32, night: bool) {
    let c = thread(b'c', night);
    let way = if left { -1 } else { 1 };
    for j in 1..7 {
        let from = x - way * IN[j as usize] + way;
        let n = 3 + (j % 2);
        for k in 0..n {
            let droop = (k * k) as f32 / 6.0 + lag.abs() * k as f32 * 0.12;
            if j % 2 == 0 {
                s.set(from + way * k, y - ABOVE + j + droop.round() as i32, if k == n - 1 { c[0] } else { c[1] });
            }
        }
    }
}
/// A tassel that hangs here. Its threads come later than the carpet: `lag` = how far their ends are to the left or to the right.
pub fn tassel(s: &mut Sprite, x: i32, y: i32, lag: f32, night: bool) {
    const ROWS: [&str; 12] = ["..e..", "..e..", ".eTe.", ".gTe.", ".ege.", "erRre", "erRRe", "erRrRe", "eRrRre", "erRrRe", "e.R.re", ".....e"];
    let (e, g, t, r) = (thread(b'e', night), thread(b'g', night), thread(b'T', night), thread(b'r', night));
    for (j, row) in ROWS.iter().enumerate() {
        let k = (j as f32 / 11.0).powi(2);
        let at = x + (lag * k).round() as i32;
        for (i, c) in row.bytes().enumerate() {
            let c = match c {
                b'e' => e[1],
                b'g' => g[1],
                b'T' => t[1],
                b'r' => r[1],
                b'R' => r[2],
                _ => continue,
            };
            s.set(at + i as i32 - 2, y + j as i32, c);
        }
    }
}

/// A small piece of it, for when he sits somewhere on the screen: `wide` dots from edge to edge, 44 to 60 of them, with a dark line all
/// around, so that it can be seen on everything. He sits on row [`ABOVE`]. `t` moves it.
pub fn rug(wide: i32, t: f32, night: bool) -> Sprite {
    let mut s = Sprite::new(wide, 15);
    // The line around it takes a dot on every side.
    let (x0, x1) = (4, wide - 5);
    // A wave runs through it, small enough that he sits still.
    let row = |x: i32| ABOVE + 1 + ((x as f32 * 0.105 - t * 2.2).sin() * 0.9 + 0.5).round() as i32;
    let light = |x: i32, j: i32| {
        let q = x + (j - 4) * 2;
        (row(q + 2) - row(q - 2)).signum()
    };
    lay(&mut s, x0, x1, row, light, night);
    // The threads at its ends come a little later.
    let c = thread(b'c', night);
    for (x, way) in [(x0, -1), (x1, 1)] {
        for j in [2, 4, 6] {
            let (from, y) = (x - way * (IN[j as usize] * 4 / 7) + way, row(x) - ABOVE + j);
            for k in 0..3 {
                s.set(from + way * k, y + (k + ((t * 2.2 + j as f32).sin() > 0.3) as i32) / 2, if k == 2 { c[0] } else { c[1] });
            }
        }
    }
    let line = thread(b'e', night)[1];
    let solid = s.clone();
    for y in 0..s.h {
        for x in 0..s.w {
            if solid.at(x, y) == 0 && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| solid.at(x + a, y + b) != 0) {
                s.set(x, y, line);
            }
        }
    }
    s
}

const DIGITS: [[&str; 8]; 10] = [
    [".####.", "##..##", "##..##", "##..##", "##..##", "##..##", "##..##", ".####."],
    ["..##..", ".###..", "..##..", "..##..", "..##..", "..##..", "..##..", ".####."],
    [".####.", "##..##", "....##", "...##.", "..##..", ".##...", "##....", "######"],
    [".####.", "##..##", "....##", "..###.", "....##", "....##", "##..##", ".####."],
    ["...##.", "..###.", ".####.", "##.##.", "######", "...##.", "...##.", "...##."],
    ["######", "##....", "#####.", "....##", "....##", "....##", "##..##", ".####."],
    ["..###.", ".##...", "##....", "#####.", "##..##", "##..##", "##..##", ".####."],
    ["######", "....##", "....##", "...##.", "...##.", "..##..", "..##..", "..##.."],
    [".####.", "##..##", "##..##", ".####.", "##..##", "##..##", "##..##", ".####."],
    [".####.", "##..##", "##..##", "##..##", ".#####", "....##", "...##.", ".###.."],
];
const MAX: [&str; 5] = ["#...#..##..#...#", "##.##.#..#..#.#.", "#.#.#.####...#..", "#...#.#..#..#.#.", "#...#.#..#.#...#"];
const DB: [&str; 8] = ["...#.###.", "...#.#..#", ".###.#..#", "#..#.###.", "#..#.#..#", "#..#.#..#", "#..#.#..#", ".###.###."];

/// How big the sign with this number is.
pub fn sign_size(n: i32) -> (i32, i32) {
    (n.to_string().len() as i32 * 7 + 23, 22)
}
fn print(s: &mut Sprite, rows: &[&str], x: i32, y: i32, c: Rgb) {
    for (j, r) in rows.iter().enumerate() {
        for (i, k) in r.bytes().enumerate() {
            if k == b'#' {
                s.set(x + i as i32, y + j as i32, c);
            }
        }
    }
}
/// So many decibels in the digits of the sign, 8 dots high.
pub fn number(s: &mut Sprite, n: i32, x: i32, y: i32, ink: Rgb) {
    let digits = n.to_string();
    for (i, d) in digits.bytes().filter(|b| b.is_ascii_digit()).enumerate() {
        print(s, &DIGITS[(d - b'0') as usize], x + i as i32 * 7, y, ink);
    }
    print(s, &DB, x + 1 + digits.len() as i32 * 7, y, ink);
}
/// The sign at the right end of the carpet, its upper left corner here: the limit as a number, what it means, and two arrows, because
/// here one pulls. `warm` from 0 to 1 = the mouse is on it.
pub fn sign(s: &mut Sprite, n: i32, x: i32, y: i32, warm: f32, night: bool) {
    let (w, h) = sign_size(n);
    let (edge, wood, lit, low, ink) = if night { (Rgb(0x1B1029), Rgb(0xEBC9A4), Rgb(0xFFE8C6), Rgb(0xB98F82), Rgb(0x2A1526)) } else { (Rgb(0x4A2738), Rgb(0xFFE6BE), Rgb(0xFFF6DE), Rgb(0xE3AF86), Rgb(0x4A2738)) };
    let (wood, red) = (wood.mix(Rgb(0xFFF8EA), warm * 0.8), if night { Rgb(0x8E2F4A) } else { Rgb(0xA83244) });
    s.fill(x + 1, y, w - 2, h, edge);
    s.fill(x, y + 1, w, h - 2, edge);
    s.fill(x + 1, y + 1, w - 2, h - 2, wood);
    // The part with the arrows is made of brass.
    let at = x + w - 8;
    let brass = [Rgb(0xC07A40), Rgb(0xF0A850), Rgb(0xFFD68C)].map(|c| if night { c.mix(Rgb(0x6A3C58), 0.12) } else { c }.mix(Rgb(0xFFE2A8), warm * 0.55));
    s.fill(at, y + 1, 7, h - 2, brass[1]);
    s.fill(at - 1, y + 1, 1, h - 2, edge);
    s.fill(x + 1, y + 1, w - 10, 1, lit);
    s.fill(at, y + 1, 7, 1, brass[2]);
    s.fill(x + w - 2, y + 1, 1, h - 2, brass[2]);
    s.fill(x + 1, y + h - 2, w - 10, 1, low);
    s.fill(at, y + h - 2, 7, 1, brass[0]);
    s.fill(x + 1, y + 2, 1, h - 3, low);
    print(s, &MAX, x + 3, y + 3, red);
    number(s, n, x + 3, y + 11, ink);
    // They move apart under the mouse.
    let out = (warm > 0.5) as i32;
    for j in 0..3 {
        s.fill(at + 3 - j, y + 5 + j - out, 2 * j + 1, 1, ink);
        s.fill(at + 3 - j, y + h - 6 - j + out, 2 * j + 1, 1, ink);
    }
}
