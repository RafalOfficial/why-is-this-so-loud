//! The picture on the big card: the case, its buds and the fox next to it, and how all of them move. No words here.
use super::{back, big::Link};
use crate::{
    art::{self, Case, Light},
    fox::{Mood, Wears},
    pets::{self, Pose},
};
use kit::*;
use std::f32::consts::{PI, TAU};

/// Below the words the picture is this many fine dots high, and so many rows of sand are below what stands on it.
pub const HIGH: i32 = 66;
pub const SAND: i32 = 3;
/// Where a spring is after `t` seconds, when it's let go at 0 and comes to rest at 1.
pub fn spring(t: f32, swings: f32, damp: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = swings * TAU;
    let (a, b) = (damp * w, w * (1.0 - damp * damp).sqrt());
    1.0 - (-a * t).exp() * ((b * t).cos() + a / b * (b * t).sin())
}

/// What stands next to the fox.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing {
    Case,
    /// Headphones: with round cups for other makers.
    Phones { round: bool },
    /// The person's own picture. It isn't in dots, so it's laid on top afterwards.
    Photo,
}

/// Everything that moves, as numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    lid: f32,
    /// How far a bud is out of the case. `None` = it isn't in there.
    buds: [Option<f32>; 2],
    /// How far headphones or the own picture have come up out of the sand.
    rise: f32,
    /// On the way onto the fox's ears, 0 to 1.
    fly: [Option<f32>; 2],
    fox: Pose,
    hop: i32,
    /// The case jumps a little when its lid flies up.
    jolt: i32,
    /// Seconds since each bud arrived.
    there: [Option<f32>; 2],
    /// How far they have turned while they float.
    turn: [i32; 2],
    light: Light,
    glow: f32,
    /// A glint runs over the case, 0 to 1.
    glint: Option<f32>,
    /// Seconds until the next picture that differs. `None` = it stays like this.
    pub next: Option<f32>,
}

/// What the picture is made from.
pub struct Cast<'a> {
    pub link: &'a Link,
    pub shut: Option<f64>,
    pub thing: Thing,
    /// Which buds are in the case.
    pub inside: [bool; 2],
    /// They were taken out and float above the case: how high, 0 to [`FLOAT`].
    pub float: f32,
    pub light: Light,
    /// Its light goes up and down as calmly as the signs of the batteries.
    pub charging: bool,
    /// The light blinks, because the button on the case is held.
    pub pairing: bool,
}

const FLIGHT: f32 = 0.46;
pub const FLOAT: f32 = 0.62;
/// How long a spark shows that a bud has arrived.
const SPARK: f32 = 0.3;
/// One fine dot of a bud's way out of the case.
const DOT: f32 = 1.0 / 18.0;
/// When the glint runs over the case, and how long it takes.
const GLINT: (f32, f32) = (0.62, 0.42);

fn wears(t: Thing) -> Wears {
    if matches!(t, Thing::Phones { .. }) { Wears::Headphones } else { Wears::Buds }
}

/// `t` = seconds since the card was opened, `now` = the same as the window has it, for the times in `c`.
pub fn play(t: f32, now: f64, c: &Cast, still: bool) -> Play {
    let (up, out) = (1.0 + c.float, c.float > 0.0);
    let gone = [false; 2];
    // He sits next to it and looks at it.
    let fox = Pose { t: if still { 0.0 } else { t }, look: (-1.0, -0.2), left: true, ..Default::default() };
    let mut p = Play { lid: 1.0, buds: c.inside.map(|i| i.then_some(up)), rise: 1.0, fly: [None; 2], fox, hop: 0, jolt: 0, there: [None; 2], turn: [0; 2], light: c.light, glow: 1.0, glint: None, next: None };
    let on = matches!(c.link, Link::On { .. });
    let fresh = matches!(c.link, Link::On { fresh: true, .. });
    // On his ears: they are connected and not in the case.
    if on && (fresh || c.inside == gone || out || c.thing != Thing::Case) && (still || !fresh) {
        p.fox.wears = wears(c.thing);
        p.fox.look = (0.0, 0.0);
        p.buds = [None; 2];
        if still {
            p.fox.mood = Mood::Happy;
        }
    }
    if still {
        return p;
    }
    let ago = |s: f64| (now - s) as f32;
    // He breathes, and so do the buds.
    let mut soon = {
        p.next = Some(0.1);
        |s: f32| p.next = Some(p.next.map_or(s, |n: f32| n.min(s)))
    };
    // Opening: the lid swings up, then one bud after the other.
    if t < 1.1 {
        p.lid = spring(t - 0.10, 1.9, 0.52);
        p.rise = spring(t - 0.12, 1.9, 0.55);
        for (i, b) in p.buds.iter_mut().enumerate() {
            *b = b.map(|b| b * spring(t - 0.24 - 0.07 * i as f32, 2.1, 0.5));
        }
        soon(0.0);
        // His eyes go up with the lid.
        p.fox.look = (-1.0, 0.6 - 1.2 * p.lid.clamp(0.0, 1.0));
        p.jolt = match t {
            0.30..0.34 | 0.42..0.46 => 1,
            0.34..0.42 => 2,
            _ => 0,
        };
        // He starts a little later.
        if (0.40..0.56).contains(&t) {
            p.hop = 1 + (0.44..0.52).contains(&t) as i32;
        }
    } else {
        for (i, b) in p.buds.iter_mut().enumerate() {
            *b = b.map(|b| b + ((t * 1.9 - i as f32 * 0.9).sin() * if out { 2.0 } else { 1.2 }).round() * DOT);
            if out {
                // In the air they turn a little, each at its own time.
                p.turn[i] = ((t * 1.1 - i as f32 * 1.7).sin() * 1.3).round() as i32;
            }
        }
    }
    if c.thing == Thing::Case {
        let k = (t - GLINT.0) / GLINT.1;
        if (0.0..1.0).contains(&k) {
            p.glint = Some(k);
            soon(0.0);
        }
    }
    if c.charging {
        p.glow = art::glow(Some(t));
    }
    if c.pairing {
        p.light = if (t * 1.6).fract() < 0.55 { Light::Amber } else { Light::Off };
    }
    match c.link {
        Link::Going { since, .. } => {
            // They bob up and down in turn, and the light blinks.
            let k = (ago(*since) * 4.0) as i32;
            for (i, b) in p.buds.iter_mut().enumerate() {
                let up = (ago(*since) * 2.0 * TAU + i as f32 * PI).sin();
                *b = b.map(|b| b + (2.0 + 2.0 * up).round() * DOT);
            }
            if c.thing != Thing::Case {
                p.rise += if k % 2 == 0 { 0.03 } else { 0.0 };
            }
            p.light = if k % 2 == 0 { Light::Amber } else { Light::Off };
            soon(0.08);
        }
        Link::On { since, fresh: true } => {
            let a = ago(*since);
            match c.thing {
                Thing::Case => {
                    for i in 0..2 {
                        // The one next to the fox goes first.
                        let k = (a - 0.09 * (1 - i) as f32) / FLIGHT;
                        if k > 0.0 && c.inside[i] {
                            p.buds[i] = None;
                            p.fly[i] = (k < 1.0).then_some(k);
                            p.there[i] = (k >= 1.0).then_some((k - 1.0) * FLIGHT).filter(|s| *s < SPARK);
                        }
                    }
                }
                Thing::Phones { .. } => {
                    p.fly[0] = (a > 0.0 && a < FLIGHT).then_some(a / FLIGHT);
                    p.rise = 0.0;
                }
                Thing::Photo => {}
            }
            let there = a - FLIGHT - 0.09;
            if there < 0.0 {
                p.fox.mood = Mood::Wide;
                soon(0.0);
            } else {
                p.fox.wears = wears(c.thing);
                p.fox.look = (0.0, 0.0);
                p.hop = if there < 0.16 { ((there / 0.16 * PI).sin() * 6.0).round() as i32 } else { 0 };
                if there < 1.5 {
                    p.fox.mood = Mood::Happy;
                    soon(0.05);
                }
                // It falls shut and bounces once.
                p.lid = (1.0 - spring(there - 0.1, 2.2, 0.5)).abs();
                if there < 0.7 {
                    soon(0.0);
                }
            }
        }
        _ => {}
    }
    if let Some(s) = c.shut {
        // The person closed the real one: this one snaps shut, too.
        let k = (ago(s) / 0.16).clamp(0.0, 1.0);
        p.lid *= 1.0 - k * k;
        p.buds = p.buds.map(|b| b.map(|b| b * (1.0 - k)));
        if k < 1.0 {
            soon(0.0);
        }
    }
    p
}

/// Left edge of what stands on the sand, and the point below the fox's body. Together they are in the middle.
pub fn places(wide: i32) -> (i32, i32) {
    let him = pets::draw(&Pose { left: true, ..Default::default() });
    // Where it's narrow, his ear is in front of the case.
    let gap = if wide < 144 { -3 } else { 4 };
    let left = (wide - art::CASE_W - gap - him.pic.w) / 2;
    (left, left + art::CASE_W + gap + him.mid)
}

/// The desert with everything in it. `sky` = rows above the scene, for the words.
pub fn scene(wide: i32, sky: i32, p: &Play, thing: Thing, l: &Look) -> Sprite {
    let night = l.night;
    let (left, fx) = places(wide);
    let mut s = back::card(wide, sky, HIGH, l);
    let floor = sky + HIGH - 1 - SAND;
    // Shadows fall to the left, away from the sun.
    let [soft, deep] = if night { [Rgb(0x1A1229), Rgb(0x120A1E)] } else { [Rgb(0xF3C0A8), Rgb(0xDD9C8E)] };
    // Row, first and last column of each line of it, and which of them are the ground right below.
    let (wide_shadow, below): (&[(i32, i32, i32)], &[(i32, i32, i32)]) = match thing {
        // One cup stands further back than the other.
        Thing::Phones { .. } => (&[(-5, 2, 20), (-4, -4, 24), (-3, -2, 18), (-1, 38, 58), (0, 32, 62), (1, 34, 56)], &[(-4, 7, 23), (0, 42, 62)]),
        _ => (&[(-3, 1, 30), (-2, -5, 50), (-1, -8, 58), (0, -9, 56), (1, -7, 50), (2, -2, 40)], &[(0, 6, 62), (1, 10, 54)]),
    };
    if thing == Thing::Case || p.rise > 0.3 {
        for (y, a, b) in wide_shadow {
            s.fill(left + a, floor + y, b - a, 1, soft);
        }
        for (y, a, b) in below.iter().filter(|_| p.jolt == 0) {
            s.fill(left + a, floor + y, b - a, 1, deep);
        }
    }
    let (fw, fh) = pets::size(pets::chosen().0);
    for (y, a, b) in [(-1, 0, 20), (0, -4, fw - 4), (1, -2, fw - 10)] {
        s.fill(fx - 18 + a, floor + y, b - a, 1, if y == 0 && p.hop == 0 { deep } else { soft });
    }
    match thing {
        Thing::Case => art::put_case(&mut s, left, floor - p.jolt, &Case { lid: p.lid, buds: p.buds, turn: p.turn, light: p.light, glow: p.glow, glint: p.glint }, night),
        Thing::Phones { round } => {
            let o = art::big_headphones(round, night);
            art::put_cut(&mut s, &o, left + (art::CASE_W - o.w) / 2, floor + 1 - (o.h as f32 * p.rise).round() as i32, floor + 1);
        }
        Thing::Photo => {}
    }
    let light = if night { Rgb(0xFFF6E2) } else { Rgb(0xFFFFFF) };
    pets::draw(&p.fox).stand(&mut s, fx, floor + 1 - p.hop);
    if p.fly.iter().chain(&p.there).all(|k| k.is_none()) {
        return s;
    }
    for (i, ear) in ears().into_iter().enumerate() {
        let ear = (fx + ear.0, floor + 1 - p.hop + ear.1);
        if let Some(t) = p.there[i] {
            spark(&mut s, ear, t / SPARK, light);
        }
        let Some(k) = p.fly[i] else { continue };
        let (from, to) = match thing {
            Thing::Phones { .. } => ((left + CASE_MID, floor - 24), (fx, floor - fh + 10)),
            _ => ((left + art::BUD_X[i] + 11, floor + 1 - art::CASE_H - art::bud_up(1.0) + 15), ear),
        };
        // First it dips, then it goes up out of the case, and only then over.
        let at = |k: f32| {
            let dip = (k / 0.16).min(1.0) * PI;
            let k = ((k - 0.10) / 0.90).clamp(0.0, 1.0);
            let x = from.0 as f32 + (to.0 - from.0) as f32 * k.powf(1.5);
            let y = from.1 as f32 + (to.1 - from.1) as f32 * k * k - (k * PI).sin() * 17.0 + dip.sin() * 2.0;
            (x.round() as i32, y.round() as i32)
        };
        for (n, late) in [0.10, 0.17, 0.25].into_iter().enumerate() {
            if k > late + 0.12 {
                let (x, y) = at(k - late);
                let big = 2 - (n as i32 + 1) / 2;
                s.fill(x, y + 5, big, big, light.mix(l.lift, n as f32 * 0.25));
            }
        }
        let o = match thing {
            Thing::Phones { round } => art::flying_headphones(k, round, night),
            _ => art::flying_bud(k, i == 1, night),
        };
        let (x, y) = at(k);
        // As long as it's in the case, the front of the case is before it.
        let low = if thing == Thing::Case && k < 0.35 { floor + 1 - art::CASE_H } else { s.h };
        art::put_cut(&mut s, &o, x - o.w / 2, y - o.h / 2, low);
    }
    s
}
const CASE_MID: i32 = art::CASE_W / 2;

/// Where the buds are in his ears, the left one first, seen from the point below his body.
fn ears() -> [(i32, i32); 2] {
    let sit = |wears| pets::draw(&Pose { left: true, wears, ..Default::default() });
    let (with, bare) = (sit(Wears::Buds), sit(Wears::Nothing));
    // Whatever is different in the two pictures is a bud.
    let buds: Vec<(i32, i32)> = (0..with.pic.h)
        .flat_map(|y| (0..with.pic.w).map(move |x| (x, y)))
        .filter(|(x, y)| with.pic.at(*x, *y) != bare.pic.at(x - with.mid + bare.mid, y - with.foot + bare.foot))
        .map(|(x, y)| (x - with.mid, y - with.foot))
        .collect();
    let mean = |all: Vec<(i32, i32)>| {
        let n = all.len().max(1) as i32;
        (all.iter().map(|b| b.0).sum::<i32>() / n, all.iter().map(|b| b.1).sum::<i32>() / n)
    };
    let mid = mean(buds.clone()).0;
    let (a, b) = buds.into_iter().partition(|b| b.0 <= mid);
    [mean(a), mean(b)]
}

/// Four rays that fly apart: `k` from 0 to 1.
fn spark(s: &mut Sprite, (x, y): (i32, i32), k: f32, c: Rgb) {
    let (from, to) = match (k * 4.0) as i32 {
        0 => (0, 2),
        1 => (2, 5),
        2 => (5, 8),
        _ => (8, 9),
    };
    for r in from..to {
        for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            s.set(x + a * r, y + b * r, c);
        }
        if r > 1 && r < 7 && r % 2 == 0 {
            for (a, b) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                s.set(x + a * r * 2 / 3, y + b * r * 2 / 3, c);
            }
        }
    }
}
