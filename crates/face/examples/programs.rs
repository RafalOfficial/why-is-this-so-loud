//! Other shapes the programs could have instead of balloons, each with one function, and what they look like: `programs FILE [dot]`.
//! From above: clay houses, clay pillars, cactus columns, quiet houses, hills of coloured sand, and the balloons as they are.
//! The last row has a wooden platform on ropes in place of the carpet.
use face::{
    balloon::{self, Balloons},
    carpet,
    land::{Place, chance, star},
    pets,
    scene::{HIGH, WIDE},
};
use kit::*;

/// So many steps of light there are in the windows.
const GLOWS: usize = 5;

/// One colour of paint in this light, from the deepest shadow to the lit edge, with the white of the lime around the windows.
struct Paint {
    deep: Rgb,
    low: Rgb,
    shade: Rgb,
    wall: Rgb,
    lit: Rgb,
    edge: Rgb,
    lime: Rgb,
    lime_low: Rgb,
}
fn paint(c: Rgb, night: bool) -> Paint {
    if night {
        let dark = Rgb(0x1D1432);
        Paint { deep: c.mix(dark, 0.78), low: c.mix(dark, 0.62), shade: c.mix(dark, 0.50), wall: c.mix(Rgb(0x2C2148), 0.28), lit: c.mix(Rgb(0xE6D4F2), 0.30), edge: Rgb(0x1B1029), lime: Rgb(0xDCC9DC).mix(c, 0.18), lime_low: Rgb(0x8E7AA2).mix(c, 0.25) }
    } else {
        let dark = Rgb(0x4A1F48);
        Paint { deep: c.mix(dark, 0.66), low: c.mix(dark, 0.46), shade: c.mix(dark, 0.32), wall: c.mix(Rgb(0xFFC68A), 0.06), lit: c.mix(Rgb(0xFFE7A8), 0.42), edge: Rgb(0x4A2738), lime: Rgb(0xFFF0D8), lime_low: Rgb(0xE3BFB0).mix(c, 0.2) }
    }
}
/// The light in a window: from an empty dark room to a lamp that is all the way up.
fn lamp(glow: usize, night: bool) -> [Rgb; 3] {
    let all = if night {
        [[0x140C22, 0x1B1230, 0x241838], [0x5A2B34, 0x7A3A38, 0x8C4A3E], [0xA8552F, 0xD07A3A, 0xE09450], [0xE08A34, 0xF8B650, 0xFFCE74], [0xF6A840, 0xFFD878, 0xFFF0B8]]
    } else {
        [[0x3A1A32, 0x4A2440, 0x56304A], [0x4A2236, 0x64303E, 0x74404A], [0x743A3A, 0x96503E, 0xA86448], [0xA85C3A, 0xD08444, 0xE09C58], [0xD88A3E, 0xF6B858, 0xFFD88A]]
    };
    all[glow.min(GLOWS - 1)].map(Rgb)
}

/// The houses are this wide. The walls, the windows and the battlements of each fit exactly.
const WIDTHS: [i32; 3] = [28, 22, 16];
/// How wide a house gets when each has so many dots of room.
fn wide(each: f32) -> i32 {
    WIDTHS.into_iter().find(|w| *w as f32 <= each * 0.72).unwrap_or(16)
}

/// Battlements, 4 dots wide, with 2 free dots between them. Each house has its own.
const BATTLEMENTS: [[&str; 4]; 4] = [[".bc.", "abbc", "abbc", "abbc"], ["abbc", "abbc", "abbc", "abbc"], [".bc.", ".bc.", "abbc", "abbc"], ["a..c", "abbc", "abbc", "abbc"]];
/// Windows with a frame of lime: arched, and with a cross in it. For the wide houses, and for the ones in between.
const WINDOWS: [[&str; 9]; 2] = [["..ww..", ".wbbw.", "wbbmmw", "wbmmmw", "wbmhmw", "wbmmmw", "wbbmmw", "wwwwww", ".aaaaa"], [".wwww.", "wbbbbw", "wbmbmw", "wbmbmw", "wbbbbw", "wbmbmw", "wbmbmw", "wwwwww", ".aaaaa"]];
const SMALL_WINDOWS: [[&str; 9]; 2] = [["..w..", ".wbw.", "wbmmw", "wbmmw", "wbmhw", "wbmmw", "wbbmw", "wwwww", ".aaaa"], [".www.", "wbbbw", "wmbmw", "wmbmw", "wbbbw", "wmbmw", "wmbmw", "wwwww", ".aaaa"]];

/// **Clay houses**, with battlements, lime and lamps in the windows. A house of this colour, `w` wide. Its roof is the first row, and it goes on down to row `h`.
fn clay_house(c: Rgb, kind: usize, w: i32, h: i32, glow: usize, night: bool) -> Sprite {
    let p = paint(c, night);
    let l = lamp(glow, night);
    let mut s = Sprite::new(w, h);
    // One sees two of its walls: a narrow one in the shade on the left, and the front in the light.
    let side = w / 4;
    let line = p.edge.mix(p.deep, 0.35);
    const ROOF: i32 = 4;
    for y in ROOF..h {
        for x in 0..w {
            let shaded = x < side;
            // Clay that was smoothed by hand: here and there a stroke, a little darker or lighter.
            let stroke = chance((x + 5 * y) / 4, 13 * y + kind as i32);
            let t = if x == 0 {
                line
            } else if x == w - 1 {
                p.lit
            } else if x == side {
                p.wall.mix(p.lit, 0.4)
            } else if stroke < 0.05 {
                if shaded { p.low } else { p.wall.mix(p.shade, 0.3) }
            } else if stroke > 0.96 && !shaded {
                p.wall.mix(p.lit, 0.35)
            } else if shaded {
                p.shade
            } else {
                p.wall
            };
            s.set(x, y, t);
        }
    }
    for x in 0..w {
        let shaded = x < side;
        if let Some(k) = (x % 6 < 4).then_some((x % 6) as usize) {
            for (y, row) in BATTLEMENTS[kind % 4].iter().enumerate() {
                let t = match row.as_bytes()[k] {
                    b'a' => if x == 0 { line } else { p.shade },
                    b'b' => if shaded { p.shade } else { p.wall },
                    b'c' => if shaded { p.shade.mix(p.wall, 0.4) } else { p.lit },
                    _ => continue,
                };
                s.set(x, y as i32, t);
            }
        }
        // The edge of the roof is lime, with its shadow below.
        s.set(x, ROOF, if x == 0 { line } else if shaded { p.lime_low } else { p.lime });
        s.set(x, ROOF + 1, if x == 0 { line } else if shaded { p.deep } else { p.shade });
    }
    // Below it a band of lime: teeth, diamonds, or a row of dots.
    for x in side + 1..w - 1 {
        let k = (x - side) % if kind % 3 == 1 { 5 } else { 4 };
        let rows: &[i32] = match (kind % 3, k) {
            (0, 0) | (0, 2) => &[0, 1],
            (0, 1) => &[0, 1, 2],
            (0, _) => &[0],
            (1, 2) => &[0, 2],
            (1, 1) | (1, 3) => &[1],
            (2, 1) => &[1],
            _ => &[],
        };
        for j in rows {
            s.set(x, ROOF + 3 + j, p.lime);
        }
    }
    // Floors with windows: two next to each other, and in the narrowest house one.
    let floor = 17 + (kind as i32 % 3);
    let (shape, places): (&[[&str; 9]; 2], &[i32]) = match w {
        28 => (&WINDOWS, &[10, 19]),
        22 => (&SMALL_WINDOWS, &[7, 15]),
        _ => (&WINDOWS, &[7]),
    };
    let mut y = ROOF + 8;
    let mut n = kind;
    while y < h {
        for x in places {
            for (j, r) in shape[n % 2].iter().enumerate() {
                for (i, k) in r.bytes().enumerate() {
                    let t = match k {
                        b'w' => if i == 0 { p.lime_low } else { p.lime },
                        b'b' => l[0],
                        b'm' => l[1],
                        b'h' => l[2],
                        b'a' => p.shade,
                        _ => continue,
                    };
                    s.set(x + i as i32, y + j as i32, t);
                }
            }
        }
        // On the shaded side only a slit.
        let slit = if side > 5 { 2 } else { 1 };
        s.fill((side - slit + 1) / 2, y + 2, slit, 5, l[1.min(glow)]);
        s.fill((side - slit + 1) / 2, y + 1, slit, 1, p.lime_low);
        // The end of a floor: a ledge, the beams that carry it, and their shadow.
        let end = y + floor - 6;
        for x in 1..w - 1 {
            s.set(x, end, if x < side { p.shade.mix(p.wall, 0.35) } else { p.wall.mix(p.lit, 0.6) });
            s.set(x, end + 1, if x < side { p.low } else { p.shade });
        }
        let mut x = side + 2;
        while x < w - 3 {
            s.fill(x, end + 2, 2, 1, line);
            s.set(x - 1, end + 3, p.shade);
            x += 5;
        }
        y += floor;
        n += 1;
    }
    s
}

/// How high it would be without the fox: the same house, but pale and in stripes, from its roof down to row `until`.
fn ghost(s: &mut Sprite, of: &Sprite, x: i32, top: i32, until: i32, air: Rgb, much: f32) {
    for y in top.max(0)..until.min(s.h) {
        let j = y - top;
        let pale = if j > 5 && (j - 6) % 4 < 2 { much + (1.0 - much) * 0.5 } else { much };
        for i in 0..of.w {
            let c = of.at(i, j);
            if c != 0 {
                s.set(x + i, y, Rgb(c & 0xFF_FFFF).mix(air, pale));
            }
        }
    }
}

/// Five tones of one colour for the simple shapes: the dark edge, two shadows, the colour, and two lights.
fn simple(c: Rgb, night: bool) -> [Rgb; 6] {
    if night {
        let d = Rgb(0x1D1432);
        [c.mix(d, 0.72), c.mix(d, 0.56), c.mix(d, 0.42), c.mix(Rgb(0x2C2148), 0.22), c.mix(Rgb(0xE6D4F2), 0.18), c.mix(Rgb(0xF2E4F8), 0.42)]
    } else {
        let d = Rgb(0x4A1F48);
        [c.mix(d, 0.55), c.mix(d, 0.36), c.mix(d, 0.22), c, c.mix(Rgb(0xFFE7A8), 0.28), c.mix(Rgb(0xFFF0C4), 0.55)]
    }
}

/// **Clay pillars**: a round top, one lit edge, a soft shadow, and nothing else.
fn pillar(c: Rgb, w: i32, h: i32, night: bool) -> Sprite {
    let p = simple(c, night);
    let mut s = Sprite::new(w, h);
    let r = 7.0f32;
    for y in 0..h {
        let k = if (y as f32) < r { (r - (r * r - (r - y as f32 - 0.5).powi(2)).sqrt()).round() as i32 } else { 0 };
        for x in k..w - k {
            let (a, b) = (x - k, w - 1 - k - x);
            s.set(x, y, p[if a == 0 { 0 } else if a < 4 { 1 } else if a < 8 { 2 } else if b < 3 || y < 2 && b < w / 2 { 5 } else if b < 6 { 4 } else { 3 }]);
        }
    }
    s
}

/// **Cactus columns** in the colour of the program, with three ribs, and now and then a flower on top.
fn cactus(c: Rgb, w: i32, h: i32, night: bool, flower: bool) -> Sprite {
    let p = simple(c, night);
    let up = if flower { 5 } else { 0 };
    let mut s = Sprite::new(w, h);
    let r = w as f32 / 2.0;
    for y in 0..h - up {
        let v = ((y as f32 + 0.5) / (r * 0.9)).min(1.0);
        let half = r * (1.0 - (1.0 - v).powi(2)).sqrt();
        let (a, b) = ((r - half).round() as i32, (r + half).round() as i32);
        // The ribs run together at the top.
        let ribs = [-0.56f32, -0.02, 0.50].map(|k| (k * half + r).floor() as i32);
        for x in a..b {
            let u = (x as f32 + 0.5 - r) / half;
            let k = if x == a {
                0
            } else if ribs.contains(&x) {
                if u < -0.3 { 0 } else { 1 }
            } else if ribs.contains(&(x - 1)) {
                if u < -0.3 { 3 } else { 5 }
            } else if u < -0.5 {
                2
            } else if u > 0.62 {
                4
            } else {
                3
            };
            s.set(x, y + up, p[k]);
        }
    }
    if flower {
        let bloom = Sprite::read(&["..p.p.p..", ".pPpPpPp.", "..pPyPp..", "...PyP...", "...pPp..."], |k| match k {
            'p' => Some(Rgb(0xFFC2BC)),
            'P' => Some(Rgb(0xF08A94)),
            'y' => Some(Rgb(0xFFE08A)),
            _ => None,
        });
        s.put(&bloom, w / 2 - 4, 0);
    }
    s
}

/// **Quiet houses**: flat fronts, one or two windows that light up at night, nothing else.
fn quiet_house(c: Rgb, n: usize, w: i32, h: i32, night: bool) -> Sprite {
    let p = simple(c, night);
    let mut s = Sprite::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let k = match (x, y) {
                (_, 2) => 2,
                (_, 0..2) => if x > w - 4 { 5 } else { 4 },
                (x, _) if x == 0 || x == w - 1 => continue,
                (1, _) => 1,
                (2..5, _) => 2,
                (x, _) if x > w - 4 => 4,
                _ => 3,
            };
            s.set(x, y, p[k]);
        }
    }
    // Never two next to each other, or they look like eyes.
    let all: &[(i32, i32)] = [&[(14, 9), (8, 24)][..], &[(11, 9)], &[(9, 9), (15, 24)], &[(12, 9)]][n % 4];
    let (dark, light) = if night { (Rgb(0xF6B04C), Rgb(0xFFDC86)) } else { (p[0], p[0]) };
    for (x, y) in all {
        s.fill(x + 1, *y, 2, 1, dark);
        s.fill(*x, y + 1, 4, 6, dark);
        s.fill(x + 1, y + 3, 2, 4, light);
    }
    s
}

/// **Hills of coloured sand**. What is above the carpet stays pale: the peak that was cut off.
fn hill(s: &mut Sprite, cx: i32, top: i32, floor: i32, c: Rgb, carpet: i32, night: bool) {
    let p = simple(c, night);
    let air = if night { Rgb(0x8E7CB4) } else { Rgb(0xFFE7D6) };
    let high = (floor - top) as f32;
    for x in 0..s.w {
        let d = (x - cx) as f32;
        let (reach, bow) = if d < 0.0 { (24.0 + high * 0.22, 1.7) } else { (27.0 + high * 0.24, 1.8) };
        let k = d.abs() / reach;
        if k >= 1.0 {
            continue;
        }
        let from = top as f32 + high * (1.0 - (1.0 - k.powf(1.35)).powf(bow));
        for y in (from.round() as i32).max(0)..floor + 14 {
            let v = (y - top) as f32 / high;
            let crest = cx as f32 + 7.0 * (v * 3.2).sin() - 9.0 * v * v;
            let shaded = (x as f32) < crest;
            let c = if y < carpet - 4 {
                air.mix(c, if shaded { 0.22 } else { 0.10 })
            } else {
                p[if shaded { 2 } else if y as f32 - from < 1.5 { 5 } else if (x as f32) < crest + 1.0 { 4 } else { 3 }]
            };
            s.set(x, y, c);
        }
    }
}

/// **A wooden platform** on two ropes, in place of the carpet. `y` = the row he stands on.
fn platform(s: &mut Sprite, y: i32, night: bool) {
    let [light, wood, dark, edge] = if night { [0xD9A47C, 0x9A6250, 0x6B3F42, 0x1B1029] } else { [0xF0BE84, 0xB87650, 0x8A4F44, 0x4A2738] }.map(Rgb);
    for x in [22, s.w - 23] {
        for j in 0..y {
            s.set(x, j, if j % 3 == 0 { dark } else { light });
            s.set(x + 1, j, if j % 3 == 1 { dark } else { wood });
        }
        for j in 2..9 {
            for i in -3..5 {
                let far = (i as f32 - 0.5).hypot(j as f32 - 5.5);
                if far < 4.0 {
                    s.set(x + i, j, if far < 1.3 { edge } else { wood });
                }
            }
        }
    }
    for x in 5..s.w - 5 {
        let k = (x - 5) % 22;
        for j in 0..8 {
            let c = match j {
                7 => edge,
                _ if k == 21 => edge,
                0 => light,
                1 => wood.mix(light, 0.5),
                6 => dark,
                _ if (x * 7 + j * 13) % 11 == 0 => dark,
                _ => wood,
            };
            s.set(x, y - 1 + j, c);
        }
        if k == 2 || k == 18 {
            s.set(x, y + 2, edge);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Idea {
    ClayHouses,
    Pillars,
    Cacti,
    QuietHouses,
    Hills,
    Balloon,
    Platform,
}
use Idea::*;

/// Four programs at 72 dB: how loud each would be without the app, and how loud it is.
const PROGRAMS: [(Rgb, f32, f32); 4] = [(Rgb(0x7D5A9E), 87.0, 72.0), (Rgb(0x3F9E97), 66.0, 66.0), (Rgb(0xE8604C), 78.0, 72.0), (Rgb(0xF0B23E), 82.0, 72.0)];

/// The same moment with each of them.
fn moment(kind: Idea, night: bool) -> Sprite {
    let place = Place::new(WIDE, HIGH, night, kind != ClayHouses);
    let mut s = place.back.clone();
    for (i, n) in place.stars.iter().enumerate().filter(|n| n.1.2 > 0) {
        star(&mut s, *n, chance(i as i32, 1));
    }
    let y = |db: f32| HIGH as f32 - (db - 28.0) / 96.0 * HIGH as f32 * 76.0 / 84.0;
    let seat = y(72.0) as i32;
    let row = |x: i32| {
        let f = x as f32;
        seat + if kind == Platform { 0 } else { ((f * 0.066 - 1.1).sin() * 0.75 + 2.0 * (-((f - WIDE as f32 / 2.0) / 22.0).powi(2)).exp()).round() as i32 }
    };
    let each = (WIDE - 17) as f32 / 4.0;
    let w = match kind { ClayHouses => wide(each), Cacti => 24, Balloon | Platform => balloon::wide(each), _ => 26 };
    let air = if night { Rgb(0x9C8AC0) } else { Rgb(0xFFE9D8) };
    let mut kept = Balloons::default();
    for i in if kind == Hills { [1, 3, 0, 2] } else { [0, 1, 2, 3] } {
        let (c, raw, is) = PROGRAMS[i];
        let mid = (each * i as f32 + each / 2.0 + 1.0) as i32;
        let (x, raw) = (mid - w / 2, y(raw).round() as i32);
        let under = (x..x + w).map(row).max().unwrap() + carpet::BELOW;
        let top = (y(is).round() as i32).max(under);
        let pic = match kind {
            ClayHouses => clay_house(c, i, w, HIGH, [4, 2, 3, 4][i], night),
            Pillars => pillar(c, w, HIGH, night),
            Cacti => cactus(c, w, HIGH, night, i % 2 == 0),
            QuietHouses => quiet_house(c, i, w, HIGH, night),
            Hills => {
                hill(&mut s, mid, raw, HIGH - 4, c, seat, night);
                continue;
            }
            Balloon | Platform => {
                let b = kept.get(c, w, 9, night);
                if raw < seat - 6 {
                    balloon::pale(&mut s, &b, c, mid, raw, seat, night);
                }
                b.put(&mut s, mid, top - 2, 0);
                continue;
            }
        };
        if raw < seat - 6 {
            ghost(&mut s, &pic, x, raw, under, air, if kind == ClayHouses { 0.56 } else { 0.8 });
        }
        s.put(&pic, x, top);
    }
    s.put(&place.front, 0, HIGH - place.front.h);
    if kind == Platform {
        platform(&mut s, seat, night);
    } else {
        let light = |x: i32, j: i32| (row(x + (j - 4) * 2 + 5) - row(x + (j - 4) * 2 - 5)).signum();
        carpet::lay(&mut s, 4, WIDE - 5, row, light, night);
    }
    pets::draw(&pets::Pose { t: 1.0, ..Default::default() }).stand(&mut s, WIDE / 2, row(WIDE / 2) + 1);
    let (sw, sh) = carpet::sign_size(72);
    carpet::sign(&mut s, 72, WIDE - sw - 2, row(WIDE - 20) - sh + 3, 0.0, night);
    s
}

fn main() {
    // The same light in every photo.
    face::land::at_hour(Some(13.0));
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dot: i32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let all = [ClayHouses, Pillars, Cacti, QuietHouses, Hills, Balloon, Platform];
    let (gw, gh) = ((WIDE + 4) * dot, (HIGH + 4) * dot);
    let (w, h) = (2 * gw, all.len() as i32 * gh);
    let mut px = vec![0xFF2B_2B33u32; (w * h) as usize];
    let mut c = Canvas::new(w, h, &mut px);
    for (j, kind) in all.into_iter().enumerate() {
        for (i, night) in [false, true].into_iter().enumerate() {
            c.sprite(&moment(kind, night), i as i32 * gw + 2 * dot, j as i32 * gh + 2 * dot, dot, 255);
        }
    }
    image::write_png(std::path::Path::new(&a[0]), w, h, &px).unwrap();
}
