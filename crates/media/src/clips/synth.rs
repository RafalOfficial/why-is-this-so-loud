//! A few instruments made of nothing but sine waves and filtered noise.
use super::loudness::Sound;
use crate::out::RATE;
use std::f64::consts::{PI, TAU};

pub const SR: f64 = RATE as f64;

/// The same "random" numbers every time, so a clip always sounds the same.
pub struct Noise(u64);
impl Noise {
    pub fn new(seed: u64) -> Noise {
        Noise(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    /// -1 to 1
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
    /// from `a` to `b`
    pub fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * (self.next() * 0.5 + 0.5)
    }
}

/// A filter that can be moved while it runs: low, band and high at once.
#[derive(Clone, Copy, Default)]
pub struct Filter {
    a: f64,
    b: f64,
}
impl Filter {
    pub fn run(&mut self, x: f64, hz: f64, q: f64) -> (f64, f64, f64) {
        let g = (PI * (hz / SR).min(0.49)).tan();
        let k = 1.0 / q;
        let h = (x - (g + k) * self.a - self.b) / (1.0 + g * (g + k));
        let band = g * h + self.a;
        let low = g * band + self.b;
        self.a = g * h + band;
        self.b = g * band + low;
        (low, band * k, h)
    }
    pub fn low(&mut self, x: f64, hz: f64) -> f64 {
        self.run(x, hz, 0.7071).0
    }
    pub fn band(&mut self, x: f64, hz: f64, q: f64) -> f64 {
        self.run(x, hz, q).1
    }
    pub fn high(&mut self, x: f64, hz: f64) -> f64 {
        self.run(x, hz, 0.7071).2
    }
}

/// Where the parts of a clip come together.
pub struct Mix {
    pub dry: Vec<[f64; 2]>,
    /// What goes into the room.
    pub wet: Vec<[f64; 2]>,
}
impl Mix {
    pub fn new(secs: f64) -> Mix {
        let n = (secs * SR) as usize;
        Mix { dry: vec![[0.0; 2]; n], wet: vec![[0.0; 2]; n] }
    }
    /// `side`: -1 left to 1 right. `room`: how much of it goes into the room.
    pub fn add(&mut self, at: f64, x: &[f64], gain: f64, side: f64, room: f64) {
        let from = (at * SR).round() as usize;
        let a = (side + 1.0) * PI / 4.0;
        let (l, r) = (a.cos() * gain, a.sin() * gain);
        for (i, v) in x.iter().enumerate() {
            let Some(d) = self.dry.get_mut(from + i) else { break };
            *d = [d[0] + v * l, d[1] + v * r];
            let w = &mut self.wet[from + i];
            *w = [w[0] + v * l * room, w[1] + v * r * room];
        }
    }
    /// Adds the room and rounds the whole thing off: no rumble, no hiss, soft start and end.
    pub fn finish(self, room: Room, fade_in: f64, fade_out: f64) -> Sound {
        let (mut fl, mut fr, mut tl, mut tr) = Default::default();
        let echo = room.play(&self.wet);
        let n = self.dry.len();
        let mut out = Vec::with_capacity(n);
        for (i, (d, e)) in self.dry.iter().zip(&echo).enumerate() {
            let one = |x: f64, low: &mut Filter, high: &mut Filter| low.high(high.low(x, 15_000.0), 28.0);
            let v = [one(d[0] + e[0], &mut fl, &mut tl), one(d[1] + e[1], &mut fr, &mut tr)];
            let (t, left) = (i as f64 / SR, (n - 1 - i) as f64 / SR);
            let bend = |x: f64| 0.5 - 0.5 * (PI * x.clamp(0.0, 1.0)).cos();
            let g = bend(t / fade_in) * bend(left / fade_out);
            out.push([(v[0] * g) as f32, (v[1] * g) as f32]);
        }
        out
    }
}

/// A room made of eight echoes that feed each other. The highs die first, as between real walls.
pub struct Room {
    pub secs: f64,
    /// Above this the sound dies sooner.
    pub soft: f64,
    /// Nothing below this goes in: bass in a room is mud.
    pub from: f64,
    pub later: f64,
}
impl Room {
    fn play(&self, x: &[[f64; 2]]) -> Vec<[f64; 2]> {
        const LEN: [usize; 8] = [1117, 1373, 1637, 1931, 2239, 2579, 2953, 3307];
        let mut lines: Vec<(Vec<f64>, usize, f64)> = LEN.iter().map(|n| (vec![0.0; *n], 0, 0.0)).collect();
        let keep: Vec<f64> = LEN.iter().map(|n| 10f64.powf(-3.0 * *n as f64 / SR / self.secs)).collect();
        let damp = (-TAU * self.soft / SR).exp();
        let (mut hl, mut hr): (Filter, Filter) = Default::default();
        let wait = (self.later * SR) as usize;
        (0..x.len())
            .map(|i| {
                let v = if i >= wait { x[i - wait] } else { [0.0; 2] };
                let v = [hl.high(v[0], self.from), hr.high(v[1], self.from)];
                let mut o = [0.0; 8];
                for (k, (b, p, z)) in lines.iter_mut().enumerate() {
                    *z = b[*p] * (1.0 - damp) + *z * damp;
                    o[k] = *z * keep[k];
                }
                let sum = o.iter().sum::<f64>() / 4.0;
                for (k, (b, p, _)) in lines.iter_mut().enumerate() {
                    b[*p] = o[k] - sum + v[k % 2] * 0.5;
                    *p = (*p + 1) % b.len();
                }
                [o[0] - o[2] + o[4] - o[6], o[1] - o[3] + o[5] - o[7]].map(|v| v * 0.5)
            })
            .collect()
    }
}

/// A sine wave that is cheap to follow: turns by the same angle every step and fades.
struct Turn {
    re: f64,
    im: f64,
    c: f64,
    s: f64,
}
impl Turn {
    fn new(hz: f64, amp: f64, dies: f64) -> Turn {
        let k = (-1.0 / (dies * SR)).exp();
        let w = TAU * hz / SR;
        Turn { re: amp, im: 0.0, c: w.cos() * k, s: w.sin() * k }
    }
    fn next(&mut self) -> f64 {
        let v = self.im;
        (self.re, self.im) = (self.re * self.c - self.im * self.s, self.re * self.s + self.im * self.c);
        v
    }
    /// Adds itself to `out` for as long as anybody could hear it.
    fn onto(mut self, out: &mut [f64], amp: f64, dies: f64) {
        let n = (dies * SR * (amp / 1e-5).max(1.0).ln()) as usize;
        for o in out.iter_mut().take(n) {
            *o += self.next();
        }
    }
}

/// The frequency of a note, 69 = A4 = 440 Hz.
pub fn hz(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

/// A plucked string of a wooden lute: every note has two strings that are never perfectly in tune with each other.
pub fn pluck(note: f64, hard: f64, secs: f64, seed: u64) -> Vec<f64> {
    let mut r = Noise::new(seed);
    let n = (secs * SR) as usize;
    let mut out = vec![0.0; n];
    let place = 0.21 + r.next() * 0.015;
    for (cents, amp) in [(-2.2, 1.0), (2.4, 0.85)] {
        let f0 = hz(note + cents / 100.0);
        for k in 1..60 {
            let kf = k as f64;
            // Real strings are a little stiff, so their overtones are a little sharp.
            let f = f0 * kf * (1.0 + 0.00004 * kf * kf).sqrt();
            if f > 10_000.0 {
                break;
            }
            let shape = (PI * kf * place).sin().abs() / kf.powf(1.38 - 0.35 * hard);
            // Wood: warm below 1 kHz, mild above.
            let wood = 1.0 + 0.7 * (-((f - 210.0) / 90.0).powi(2)).exp() + 0.45 * (-((f - 480.0) / 160.0).powi(2)).exp();
            let soft = 1.0 / (1.0 + (f / 4600.0).powi(4)).sqrt();
            let dies = 0.62 * (330.0 / f0).powf(0.35) / (1.0 + 0.075 * kf + (f / 4600.0).powi(2));
            let a = amp * shape * wood * soft;
            for (f, a, dies) in [(f, a * 0.8, dies), (f * 1.0004, a * 0.2, dies * 2.6)] {
                Turn::new(f, a, dies).onto(&mut out, a, dies);
            }
        }
    }
    // The fingertip leaving the string, and the knock of the body.
    let (mut b, mut c) = (Filter::default(), Filter::default());
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f64 / SR;
        let tick = if t < 0.03 { b.band(r.next(), 2700.0, 0.7) * (-t / 0.004).exp() * 0.17 * hard } else { 0.0 };
        let knock = if t < 0.25 { c.band(if i == 0 { 1.0 } else { 0.0 }, 118.0, 5.0) * 9.0 * hard } else { 0.0 };
        *o += tick + knock;
        // No string starts within one sample.
        *o *= (t / 0.0025).min(1.0) * ((secs - t) / 0.03).clamp(0.0, 1.0);
    }
    out
}

/// The bass of old consoles was a triangle wave. This one is rounder.
pub fn bass(note: f64, hard: f64, secs: f64) -> Vec<f64> {
    let f0 = hz(note);
    let n = ((secs + 0.09) * SR) as usize;
    let mut out = vec![0.0; n];
    for (k, a) in [(1.0, 1.0), (2.0, 0.34), (3.0, 0.20), (4.0, 0.07), (5.0, 0.055), (7.0, 0.02)] {
        let dies = 0.9 / (1.0 + 0.35 * k);
        Turn::new(f0 * k, a, dies).onto(&mut out, a, dies);
    }
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f64 / SR;
        *o *= hard * (0.5 - 0.5 * (PI * (t / 0.008).min(1.0)).cos()) * (0.5 + 0.5 * (PI * ((t - secs) / 0.09).clamp(0.0, 1.0)).cos());
        *o = (*o * 1.2).tanh() / 1.2;
    }
    out
}

/// A pulse wave like in an 8-bit game, but without the parts that would hurt: built from its overtones up to 5 kHz.
pub fn chip(note: f64, duty: f64, dies: f64) -> Vec<f64> {
    let f0 = hz(note);
    let n = (dies * 6.0 * SR) as usize;
    let mut out = vec![0.0; n];
    for k in 1..40 {
        let f = f0 * k as f64;
        if f > 7000.0 {
            break;
        }
        let a = (PI * k as f64 * duty).sin() / k as f64 / (1.0 + (f / 3000.0).powi(2));
        let dies = dies / (1.0 + 0.12 * k as f64);
        Turn::new(f, a, dies).onto(&mut out, a.abs(), dies);
    }
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f64 / SR;
        *o *= (t / 0.003).min(1.0);
    }
    out
}

/// Slow warm chords in the background.
pub fn pad(notes: &[f64], secs: f64, seed: u64) -> [Vec<f64>; 2] {
    let mut r = Noise::new(seed);
    let n = (secs * SR) as usize;
    let mut out = [vec![0.0; n], vec![0.0; n]];
    for note in notes {
        for side in out.iter_mut() {
            let (cents, turn, slow) = (r.between(-5.0, 5.0), r.between(0.0, TAU), r.between(0.25, 0.5));
            let mut p = r.between(0.0, TAU);
            let f = hz(note + cents / 100.0);
            for (i, o) in side.iter_mut().enumerate() {
                let t = i as f64 / SR;
                p += TAU * f / SR * (1.0 + 0.0009 * (TAU * slow * t + turn).sin());
                *o += p.sin() + 0.28 * (2.0 * p).sin() + 0.12 * (3.0 * p).sin();
            }
        }
    }
    for side in out.iter_mut() {
        for (i, o) in side.iter_mut().enumerate() {
            let t = i as f64 / SR;
            *o *= (0.5 - 0.5 * (PI * (t / 0.28).min(1.0)).cos()) * (0.5 - 0.5 * (PI * ((secs - t) / 0.35).clamp(0.0, 1.0)).cos()) / notes.len() as f64;
        }
    }
    out
}

/// The deep stroke of a hand drum, in the middle of the skin.
pub fn doum(hard: f64, seed: u64) -> Vec<f64> {
    let (mut r, mut f, mut p) = (Noise::new(seed), Filter::default(), 0.0);
    (0..(0.55 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * (74.0 + 46.0 * (-t / 0.028).exp()) / SR;
            let skin = p.sin() * (-t / 0.17).exp() + 0.30 * (p * 1.59).sin() * (-t / 0.07).exp() + 0.16 * (p * 2.14).sin() * (-t / 0.05).exp();
            let hand = f.low(r.next(), 700.0) * (-t / 0.009).exp() * 0.35;
            hard * (skin + hand) * (t / 0.0025).min(1.0) * ((0.55 - t) / 0.05).min(1.0)
        })
        .collect()
}
/// The light stroke at its edge.
pub fn tek(hard: f64, seed: u64) -> Vec<f64> {
    let mut r = Noise::new(seed);
    let tune = 1.0 + r.next() * 0.015;
    let mut skin: Vec<Turn> = [(372.0, 1.0, 0.052), (590.0, 0.62, 0.040), (842.0, 0.36, 0.028), (1190.0, 0.22, 0.020), (1610.0, 0.12, 0.014)].iter().map(|(f, a, d)| Turn::new(f * tune, *a, *d)).collect();
    let mut f = Filter::default();
    (0..(0.3 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let hand = f.band(r.next(), 3300.0, 0.6) * (-t / 0.011).exp() * 0.95;
            hard * (skin.iter_mut().map(|s| s.next()).sum::<f64>() * 0.6 + hand) * (t / 0.0015).min(1.0)
        })
        .collect()
}
/// Seeds in a dried gourd.
pub fn shaker(hard: f64, secs: f64, seed: u64) -> Vec<f64> {
    let (mut r, mut f, mut g) = (Noise::new(seed), Filter::default(), Filter::default());
    (0..(secs * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let e = (PI * (t / secs).clamp(0.0, 1.0).powf(0.55)).sin().powi(2);
            hard * g.low(f.band(r.next(), 7000.0, 0.9), 11_000.0) * e
        })
        .collect()
}
