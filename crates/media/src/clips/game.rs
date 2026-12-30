//! A moment from a game: wind over sand, four steps, a door, and then two shots that echo from the rocks.
//! The steps have to stay far below the shots, because that is what the app promises for games.
use super::{loudness::Sound, synth::*};
use std::f64::consts::{PI, TAU};

fn hump(t: f64, from: f64, top: f64, to: f64) -> f64 {
    if t < from || t > to {
        0.0
    } else if t < top {
        0.5 - 0.5 * (PI * (t - from) / (top - from)).cos()
    } else {
        0.5 + 0.5 * (PI * (t - top) / (to - top)).cos()
    }
}

/// One side of the wind. Both sides share the gusts but not the grain.
fn wind(secs: f64, seed: u64) -> Vec<f64> {
    let (mut r, mut a, mut b, mut c, mut l) = (Noise::new(seed), Filter::default(), Filter::default(), Filter::default(), Filter::default());
    let lean = r.next();
    (0..(secs * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let gust = 0.55 + 0.27 * (TAU * 0.23 * t + 0.6).sin() + 0.18 * (TAU * 0.61 * t + 2.1 + 0.3 * lean).sin();
            let x = r.next();
            let howl = a.band(x, 330.0 + 190.0 * gust + 25.0 * (TAU * 0.9 * t + lean).sin(), 2.2) * 0.55;
            let body = l.low(b.high(x, 90.0), 420.0) * 0.55;
            let sand = c.band(x, 2300.0 + 900.0 * gust, 0.8) * 0.13 * gust;
            (howl + body + sand) * gust
        })
        .collect()
}

/// A shoe in dry sand: first the heel sinks in, then the ball of the foot pushes off. Thousands of grains, no hard edge.
fn step(hard: f64, seed: u64) -> Vec<f64> {
    let (mut r, mut f, mut g, mut h, mut l) = (Noise::new(seed), Filter::default(), Filter::default(), Filter::default(), Filter::default());
    let tune = 1.0 + 0.10 * r.next();
    let (mut grain, mut goal) = (0.0, 0.0);
    (0..(0.34 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            if i % 26 == 0 {
                goal = r.next().abs().powi(3) * 2.2;
            }
            grain += (goal - grain) * 0.10;
            let (heel, ball) = (hump(t, 0.0, 0.022, 0.13), hump(t, 0.09, 0.165, 0.32));
            let n = r.next() * (0.30 + grain);
            let crunch = l.low(f.band(n, 640.0 * tune, 0.8) * heel * 1.35 + g.band(n, 1350.0 * tune, 0.8) * ball * 0.72, 2900.0 * tune);
            let weight = h.low(r.next(), 170.0) * hump(t, 0.0, 0.018, 0.09) * 1.6;
            hard * (crunch + weight)
        })
        .collect()
}

/// An old wooden door: the latch, dry hinges, and the thud against the wall.
fn door() -> Vec<f64> {
    let mut r = Noise::new(77);
    let mut out = vec![0.0; (1.0 * SR) as usize];
    // The hinge sticks and slips. Every slip knocks on the wood, first slowly, then faster, then slowly again.
    let mut wood: [(Filter, f64, f64); 5] = [(330.0, 1.0), (560.0, 0.75), (905.0, 0.55), (1420.0, 0.30), (2150.0, 0.12)].map(|(f, a)| (Filter::default(), f, a));
    let (mut next, mut slip, mut since) = (0.10, 0.0, 1.0);
    for i in 0..out.len() {
        let t = i as f64 / SR;
        let way = ((t - 0.10) / 0.52).clamp(0.0, 1.0);
        since += 1.0 / SR;
        // A slip takes about a millisecond. Shorter would click.
        let knock = slip * hump(since, 0.0, 0.0005, 0.0011) * 0.045;
        if t >= next && t < 0.62 {
            (slip, since) = ((0.6 + 0.4 * r.next().abs()) * hump(way, -0.05, 0.45, 1.05), 0.0);
            next = t + (1.0 + 0.16 * r.next()) / (24.0 + 58.0 * (PI * way).sin());
        }
        let glide = 1.0 + 0.10 * (PI * way).sin();
        out[i] += wood.iter_mut().map(|(f, hz, a)| f.band(knock, *hz * glide, 13.0) * *a * 26.0).sum::<f64>();
    }
    // Latch: two small pieces of iron.
    for (at, a) in [(0.012, 0.6), (0.058, 1.0)] {
        for (hz, dies, b) in [(1180.0, 0.011, 1.0), (1930.0, 0.008, 0.6), (2870.0, 0.006, 0.35)] {
            for i in 0..(0.06 * SR) as usize {
                let t = i as f64 / SR;
                out[(at * SR) as usize + i] += 0.16 * a * b * (TAU * hz * t).sin() * (-t / dies).exp() * (t / 0.0008).min(1.0);
            }
        }
    }
    // The wall.
    let mut f = Filter::default();
    for i in 0..(0.33 * SR) as usize {
        let t = i as f64 / SR;
        let thud: f64 = [(86.0, 0.085, 1.0), (139.0, 0.065, 0.6), (214.0, 0.045, 0.35), (333.0, 0.03, 0.2)].iter().map(|(hz, d, a)| a * (TAU * hz * t).sin() * (-t / d).exp()).sum();
        out[(0.66 * SR) as usize + i] += (thud * 0.33 + f.low(r.next(), 520.0) * (-t / 0.018).exp() * 0.4) * (t / 0.002).min(1.0);
    }
    out
}

/// A shot in open land, heard by the one who fires: a short crack, then the blast rolls away and gets darker. No tone in it, or it
/// would be a drum.
fn shot(seed: u64) -> Vec<f64> {
    let (mut r, mut a, mut b, mut c, mut d, mut e) = (Noise::new(seed), Filter::default(), Filter::default(), Filter::default(), Filter::default(), Filter::default());
    let mut p = 0.0;
    (0..(1.3 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * (58.0 + 95.0 * (-t / 0.018).exp()) / SR;
            let x = r.next();
            let crack = a.low(b.high(x, 800.0), 3300.0) * (-t / 0.008).exp() * 1.2;
            let blast = c.low(x, 260.0 + 2700.0 * (-t / 0.045).exp()) * (-t / 0.062).exp() * 1.9;
            let roll = e.high(d.low(r.next(), 240.0 + 900.0 * (-t / 0.16).exp()), 70.0) * (t / 0.03).min(1.0) * (-t / 0.30).exp() * 0.85;
            let thump = p.sin() * (-t / 0.055).exp() * 0.65;
            ((crack + blast + roll + thump) * 2.1).tanh() * 0.72 * (t / 0.0010).min(1.0) * ((1.3 - t) / 0.3).min(1.0)
        })
        .collect()
}
/// The same shot after a long way through warm air.
fn far(x: &[f64], hz: f64) -> Vec<f64> {
    let (mut a, mut b) = (Filter::default(), Filter::default());
    x.iter().map(|v| b.low(a.low(*v, hz), hz * 1.3)).collect()
}

pub fn game() -> Sound {
    let secs = 5.9;
    let mut m = Mix::new(secs);
    m.add(0.0, &wind(secs, 5), 0.26, -0.8, 0.0);
    m.add(0.0, &wind(secs, 6), 0.26, 0.8, 0.0);
    for (i, (at, hard)) in [(0.42, 0.92), (0.95, 1.0), (1.47, 0.90), (2.00, 0.97)].iter().enumerate() {
        m.add(*at, &step(*hard, 11 + i as u64), 0.34, if i % 2 == 0 { -0.16 } else { 0.16 }, 0.03);
    }
    m.add(2.52, &door(), 0.36, 0.22, 0.10);
    for (at, seed, side) in [(3.72, 31, 0.0), (4.24, 32, 0.04)] {
        let x = shot(seed);
        m.add(at, &x, 0.80, side, 0.20);
        for (later, hz, g, side) in [(0.173, 1500.0, 0.16, -0.8), (0.291, 1050.0, 0.115, 0.7), (0.47, 760.0, 0.07, -0.5), (0.71, 540.0, 0.04, 0.4)] {
            m.add(at + later, &far(&x, hz), 0.80 * g, side, 0.35);
        }
    }
    m.finish(Room { secs: 1.5, soft: 1500.0, from: 110.0, later: 0.045 }, 0.35, 0.8)
}
