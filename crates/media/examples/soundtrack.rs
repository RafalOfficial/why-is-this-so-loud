//! The sound of the short film for the launch, made of the same instruments as the clips. It plays nothing, it writes a WAV.
//!
//! `soundtrack OUT.wav` makes it for the film as it is below. Every moment can be moved, in seconds: `stomp=7.5 boom=10.4 out=15.0`.
//! `lufs=-16` is the loudness of the whole file, `parts=FOLDER` writes every part as a file of its own, too.
//!
//! Everything sits on the grid of the tune: 112 beats a minute. It tells of frights and must not be one: no 400 ms are more than 3 dB
//! louder than the music, and the program says so if they are.
#[path = "shared/wav.rs"]
mod wav;
use media::clips::{
    loudness::*,
    music::{MELODY, Note, PHRASE, phrase, room},
    synth::*,
};
use std::{
    f64::consts::{PI, TAU},
    path::PathBuf,
};

const BEAT: f64 = 60.0 / 112.0;
/// What happens in the picture, and when.
const FILM: &[(&str, f64)] = &[
    // Three beats of scraps: a game, a chat, a pop song. All of them are LOUD in the picture, and only there.
    ("game", 0.0),
    ("ping", BEAT),
    ("song", 2.0 * BEAT),
    // The carpet comes down on all of it.
    ("slam", 3.0 * BEAT),
    // The letters turn into signs, one after the other. The last one is a note, and with it the music begins.
    ("sign", 3.25 * BEAT),
    ("sign", 3.5 * BEAT),
    ("sign", 3.75 * BEAT),
    ("music", 4.0 * BEAT),
    // The next video is blown up like a balloon, in four pushes. He jumps out of the picture, comes down on it, and its air escapes.
    ("pump", 11.5 * BEAT),
    ("pump", 12.0 * BEAT),
    ("pump", 12.5 * BEAT),
    ("pump", 13.0 * BEAT),
    ("falls", 14.0 * BEAT - 0.28),
    ("stomp", 14.0 * BEAT),
    ("air", 14.0 * BEAT + 0.03),
    ("shh", 14.5 * BEAT),
    // A friend screams, as small as from a toy. He only puts a paw on his mouth.
    ("puff", 16.25 * BEAT),
    ("scream", 16.75 * BEAT),
    ("hush", 18.25 * BEAT),
    // A game explodes below the carpet.
    ("boom", 19.5 * BEAT),
    // The card for the AirPods comes up, and the lid opens.
    ("card", 22.0 * BEAT),
    ("lid", 22.0 * BEAT + 0.13),
    // Connect.
    ("tick", 23.6 * BEAT),
    // The buds land in his ears.
    ("pop", 25.75 * BEAT),
    ("pop", 25.75 * BEAT + 0.134),
    // He takes one out, and the music really stops. When it's back in, the music goes on where it was.
    ("out", 28.0 * BEAT),
    ("in", 31.0 * BEAT),
    // The name, on the last chord. It rings until the end.
    ("end", 35.0 * BEAT),
    ("length", 39.0 * BEAT),
];
/// The hand pulls the carpet up and down until it's right, and the music follows: second, and dB against its one loudness. Between the
/// points it moves softly.
const PULL: [(f64, f64); 4] = [(3.100, 0.0), (3.520, 2.5), (3.980, -10.0), (4.320, 0.0)];
/// The carpet follows the hand this much later.
const LAG: f64 = 0.09;
/// How loud each one is against the music, in dB, measured over its loudest tenth of a second.
const LEVEL: &[(&str, f64)] = &[("game", 0.0), ("ping", -7.0), ("song", 0.5), ("slam", 2.5), ("sign", -4.0), ("pump", -2.0), ("falls", -9.0), ("stomp", 2.5), ("air", -1.0), ("shh", -4.0), ("puff", -8.0), ("scream", -3.5), ("hush", -10.0), ("boom", 1.0), ("card", -8.0), ("lid", -7.0), ("tick", -12.0), ("pop", -2.0), ("out", -3.0), ("in", -3.0)];

/// One bar to come in, walking down to where the melody begins.
const COME_IN: [Note; 6] = [(0.0, 74.0, 0.80, 5.0), (3.0, 69.0, 0.62, 4.0), (6.0, 74.0, 0.62, 3.0), (8.0, 74.0, 0.80, 5.0), (11.0, 72.0, 0.64, 3.0), (14.0, 70.0, 0.62, 3.0)];
/// The answer to the melody: the same steps, but it climbs.
const ANSWER: [Note; 16] = [
    (0.0, 77.0, 0.80, 5.0),
    (3.0, 76.0, 0.64, 3.0),
    (6.0, 74.0, 0.62, 3.0),
    (8.0, 74.0, 0.82, 5.0),
    (11.0, 77.0, 0.64, 2.0),
    (12.0, 81.0, 0.78, 4.0),
    (14.0, 79.0, 0.56, 3.0),
    (15.65, 81.0, 0.28, 0.5),
    (16.0, 82.0, 0.82, 5.0),
    (19.0, 81.0, 0.66, 3.0),
    (22.0, 79.0, 0.62, 3.0),
    (24.0, 76.0, 0.80, 4.0),
    (26.0, 73.0, 0.64, 3.0),
    (28.0, 76.0, 0.60, 2.0),
    (29.0, 74.0, 0.50, 2.0),
    (30.0, 73.0, 0.60, 3.0),
];

fn db(x: f64) -> f64 {
    10f64.powf(x / 20.0)
}
/// Rises, stays and falls without a corner.
fn swell(t: f64, up: f64, down: f64, secs: f64) -> f64 {
    let bend = |x: f64| 0.5 - 0.5 * (PI * x.clamp(0.0, 1.0)).cos();
    bend(t / up) * bend((secs - t) / down)
}

/// One push of breath into a balloon, and the rubber squeaks. Every push is higher than the one before.
fn pump(n: usize) -> Vec<f64> {
    const SECS: f64 = 0.27;
    let note = [69.0, 72.0, 74.0, 77.0][n % 4];
    let (mut r, mut a, mut b, mut p) = (Noise::new(50 + n as u64), Filter::default(), Filter::default(), 0.0);
    (0..(SECS * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let way = (t / 0.17).min(1.0);
            let breath = a.low(b.band(r.next(), 480.0 + 700.0 * way, 1.1), 2600.0) * swell(t, 0.03, 0.09, 0.19).max(0.0) * (t < 0.19) as u8 as f64;
            // The squeak slides up, and it stutters like rubber does.
            let s = t - 0.10;
            p += TAU * hz(note + 3.5 * (s / 0.13).clamp(0.0, 1.0).powf(0.7)) / SR;
            let stutter = 0.72 + 0.28 * (TAU * 46.0 * t).sin();
            let squeak = if s > 0.0 { (p.sin() + 0.28 * (2.0 * p).sin() + 0.10 * (3.0 * p).sin()) * stutter * swell(s, 0.025, 0.07, SECS - 0.10) * 0.34 } else { 0.0 };
            breath * 1.5 + squeak
        })
        .collect()
}
/// Somebody falls from very high, and it takes a quarter of a second.
fn falls() -> Vec<f64> {
    const SECS: f64 = 0.27;
    let mut p = 0.0;
    (0..(SECS * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * (1500.0 * (0.36f64).powf(t / SECS) + 14.0 * (TAU * 17.0 * t).sin()) / SR;
            (p.sin() + 0.12 * (2.0 * p).sin()) * swell(t, 0.05, 0.05, SECS) * (0.45 + 0.55 * t / SECS)
        })
        .collect()
}
/// All its air at once: it flutters, slower and slower, and gets lower. `much` = 1 for a big balloon, less for a small one.
fn air(much: f64) -> Vec<f64> {
    let secs = 0.20 + 0.42 * much;
    let (mut r, mut a, mut b, mut lips) = (Noise::new(23), Filter::default(), Filter::default(), 0.0);
    (0..(secs * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let k = t / secs;
            lips = (lips + (118.0 - 62.0 * k) * (1.0 + 0.10 * (TAU * 6.0 * t).sin()) / SR) % 1.0;
            let open = (PI * (lips / 0.55).min(1.0)).sin().powi(2);
            let hiss = a.band(r.next(), 1500.0 - 850.0 * k, 0.9);
            b.low(hiss * (0.30 + 1.1 * open) + (open - 0.36) * 0.22 * much, 2600.0) * swell(t, 0.006, secs * 0.6, secs)
        })
        .collect()
}
/// "Aaaah!" from a loudspeaker as big as a coin, until somebody lays a cushion on it after `long` seconds.
fn scream(long: f64) -> Vec<f64> {
    let secs = long + 0.16;
    let (mut f, mut low, mut high, mut turn, mut last) = ([Filter::default(); 3], Filter::default(), Filter::default(), 0.0, 0.0);
    let mut r = Noise::new(66);
    (0..(secs * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let shut = ((t - long) / 0.09).clamp(0.0, 1.0);
            let pitch = 560.0 * (1.0 + 0.10 * (t / 0.12).min(1.0) - 0.22 * shut) * (1.0 + 0.022 * (TAU * 7.5 * t).sin() * (t / 0.3).min(1.0));
            turn = (turn + pitch / SR) % 1.0;
            let throat = if turn < 0.4 { (PI * turn / 0.4).sin().powi(2) } else { 0.0 };
            let push = (throat - last) * 9.0 + r.next() * 0.03;
            last = throat;
            let mouth = [980.0 - 560.0 * shut, 1500.0 - 700.0 * shut, 2900.0 - 1500.0 * shut];
            let v: f64 = f.iter_mut().zip(mouth).zip([1.0, 0.8, 0.45]).map(|((f, hz), a)| f.band(push, hz, 5.0) * a).sum();
            high.high(low.low(v, 3300.0 - 2500.0 * shut), 620.0 - 300.0 * shut) * swell(t, 0.03, 0.13, secs) * (1.0 - 0.6 * shut)
        })
        .collect()
}
/// An explosion under a carpet: one hears that something was there, and then it bumps against the cloth. With enough of the middle in it
/// for the small loudspeaker of a phone.
fn boom() -> Vec<f64> {
    const SECS: f64 = 0.62;
    let (mut r, mut f, mut g, mut p, mut q) = (Noise::new(77), Filter::default(), Filter::default(), 0.0, 0.0);
    (0..(SECS * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * (46.0 + 34.0 * (-t / 0.05).exp()) / SR;
            let rumble = g.low(f.low(r.next(), 330.0 + 900.0 * (-t / 0.05).exp()), 950.0) * (-t / 0.15).exp() * 3.6;
            let s = t - 0.055;
            q += TAU * (96.0 + 70.0 * (-s.max(0.0) / 0.03).exp()) / SR;
            let bump = if s > 0.0 { (q.sin() + 0.5 * (2.0 * q).sin() + 0.35 * (4.0 * q).sin()) * (-s / 0.07).exp() * (s / 0.004).min(1.0) * 0.9 } else { 0.0 };
            ((p.sin() * (-t / 0.16).exp() * 0.8 + rumble + bump) * 0.8).tanh() * (t / 0.012).min(1.0) * ((SECS - t) / 0.15).min(1.0)
        })
        .collect()
}
/// A bud leaves an ear: a drop that falls.
fn plop() -> Vec<f64> {
    let mut p = 0.0;
    (0..(0.12 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * (250.0 + 560.0 * (-t / 0.020).exp()) / SR;
            p.sin() * (-(t - 0.006).max(0.0) / 0.024).exp() * (t / 0.002).min(1.0) * ((0.12 - t) / 0.02).min(1.0)
        })
        .collect()
}

/// Four paws at once on a carpet with a balloon below it: dull and soft, and sand flies.
fn stomp() -> Vec<f64> {
    let (mut r, mut f, mut g, mut h, mut p, mut q) = (Noise::new(4), Filter::default(), Filter::default(), Filter::default(), 0.0, 0.0);
    (0..(0.7 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * (54.0 + 88.0 * (-t / 0.022).exp()) / SR;
            let body = p.sin() * (-t / 0.13).exp() * 1.25;
            let cloth = f.low(r.next(), 700.0) * (-t / 0.035).exp() * 1.6;
            let sand = g.band(r.next(), 2100.0, 0.7) * swell(t, 0.02, 0.33, 0.36).max(0.0) * 0.20 * (t < 0.36) as u8 as f64;
            // And a tiny "bonk" from the old console, because he is a fox made of pixels.
            q += TAU * hz([81.0, 74.0, 69.0, 62.0][((t / 0.028) as usize).min(3)]) / SR;
            let bonk = (q.sin() + (3.0 * q).sin() / 3.0) * 0.16 * (-t / 0.05).exp();
            h.low(body + cloth + sand + bonk, 2400.0) * (t / 0.004).min(1.0) * ((0.7 - t) / 0.1).min(1.0)
        })
        .collect()
}

fn shh() -> Vec<f64> {
    const SECS: f64 = 0.45;
    let (mut r, mut a, mut b, mut c, mut d) = (Noise::new(8), Filter::default(), Filter::default(), Filter::default(), Filter::default());
    (0..(SECS * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let x = r.next();
            let teeth = a.band(x, 3300.0 - 350.0 * (t / SECS), 1.5) + 0.45 * b.band(x, 5600.0, 1.2);
            let air = c.band(x, 1700.0, 0.9) * 0.16;
            d.low(teeth + air, 8200.0) * swell(t, 0.07, 0.24, SECS)
        })
        .collect()
}

/// A small round bubble. The second one is higher than the first.
fn pop(note: f64) -> Vec<f64> {
    let (mut p, mut r, mut f) = (0.0, Noise::new(note as u64), Filter::default());
    (0..(0.11 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * hz(note) * (0.55 + 0.75 * (t / 0.045).min(1.0).powf(1.4)) / SR;
            let lips = f.band(r.next(), 1500.0, 0.8) * (-t / 0.0035).exp() * 0.5;
            (p.sin() * (-(t - 0.010).max(0.0) / 0.019).exp() + 0.18 * (2.0 * p).sin() * (-t / 0.014).exp() + lips) * (t / 0.0025).min(1.0) * ((0.11 - t) / 0.02).min(1.0)
        })
        .collect()
}

/// Three scraps that have nothing to do with each other. A game: something explodes, and a laser from 1985.
fn game() -> Vec<f64> {
    let (mut r, mut f, mut g, mut p) = (Noise::new(13), Filter::default(), Filter::default(), 0.0);
    (0..(0.44 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += (240.0 + 1500.0 * (-t / 0.075).exp()) / SR;
            let laser = if p % 1.0 < 0.25 { 0.5 } else { -0.16 } * (-t / 0.13).exp();
            let bang = f.low(r.next(), 350.0 + 4200.0 * (-t / 0.05).exp()) * (-t / 0.11).exp() * 2.2;
            let ground = (TAU * (50.0 * t + 2.4 * (1.0 - (-t / 0.03).exp()))).sin() * (-t / 0.12).exp();
            g.low(((laser + bang + ground) * 1.7).tanh(), 7000.0) * swell(t, 0.004, 0.12, 0.44)
        })
        .collect()
}
/// A chat: two small bells.
fn ping() -> Vec<f64> {
    (0..(0.5 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let bell = |f: f64, t: f64| if t < 0.0 { 0.0 } else { ((TAU * f * t).sin() + 0.25 * (TAU * 2.76 * f * t).sin() * (-t / 0.03).exp()) * (-t / 0.10).exp() * (t / 0.003).min(1.0) };
            (bell(hz(86.0), t) + bell(hz(91.0), t - 0.09)) * swell(t, 0.001, 0.1, 0.5)
        })
        .collect()
}
/// A pop song that comes in with everything at once, in a key of its own.
fn song() -> Vec<f64> {
    let mut r = Noise::new(31);
    let secs = 0.56;
    let mut out = vec![0.0; (secs * SR) as usize];
    for (from, long) in [(0.0, 0.20), (BEAT / 2.0, 0.29)] {
        for note in [54.0, 66.0, 70.0, 73.0, 78.0, 82.0] {
            for cents in [-11.0, 0.0, 10.0] {
                let (f, turn) = (hz(note + cents / 100.0), r.between(0.0, TAU));
                for (i, o) in out.iter_mut().skip((from * SR) as usize).take((long * SR) as usize).enumerate() {
                    let t = i as f64 / SR;
                    let v: f64 = (1..=((7000.0 / f) as usize).min(10)).map(|h| (h as f64 * (TAU * f * t + turn)).sin() / h as f64).sum();
                    *o += v * 0.085 * swell(t, 0.004, 0.04, long);
                }
            }
        }
        let mut f = Filter::default();
        for (i, o) in out.iter_mut().skip((from * SR) as usize).take((0.2 * SR) as usize).enumerate() {
            let t = i as f64 / SR;
            let kick = (TAU * (48.0 * t + 3.2 * (1.0 - (-t / 0.02).exp()))).sin() * (-t / 0.09).exp() * 1.3;
            let clap = f.band(r.next(), 1900.0, 0.8) * (-t / 0.05).exp() * 1.4;
            *o += (kick + clap) * swell(t, 0.002, 0.06, 0.2);
        }
    }
    out.iter().map(|v| (v * 1.9).tanh()).collect()
}

/// A heavy carpet comes down on four balloons: air, cloth, and something soft below.
fn slam() -> Vec<f64> {
    let (mut r, mut f, mut g, mut p) = (Noise::new(17), Filter::default(), Filter::default(), 0.0);
    (0..(0.42 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            p += TAU * (62.0 + 70.0 * (-t / 0.03).exp()) / SR;
            let cloth = f.low(r.next(), 900.0) * (-t / 0.05).exp() * 1.5;
            // Its ends flap once more.
            let flap = g.band(r.next(), 520.0, 0.9) * swell((t - 0.09).max(0.0), 0.03, 0.10, 0.16).max(0.0) * (0.09..0.25).contains(&t) as u8 as f64 * 0.7;
            (p.sin() * (-t / 0.11).exp() * 1.2 + cloth + flap) * (t / 0.004).min(1.0) * ((0.42 - t) / 0.08).min(1.0)
        })
        .collect()
}

/// A card slides up: a breath of air.
fn card() -> Vec<f64> {
    let (mut r, mut f, mut g) = (Noise::new(41), Filter::default(), Filter::default());
    const SECS: f64 = 0.36;
    (0..(SECS * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            let way = (PI * (t / SECS).powf(0.7)).sin();
            g.low(f.band(r.next(), 420.0 + 1500.0 * way, 1.3), 3200.0) * swell(t, 0.13, 0.20, SECS)
        })
        .collect()
}
/// Small hard plastic. `size`: 1 = the lid of a case, 2 = a mouse button, which clicks again when it's let go.
fn click(size: usize) -> Vec<f64> {
    let one = |t: f64, k: f64| if t < 0.0 { 0.0 } else { [(1650.0, 0.0050, 0.8), (2740.0, 0.0036, 1.0), (4390.0, 0.0022, 0.6)].iter().map(|(hz, d, a)| a * (TAU * hz * k * t).sin() * (-t / d).exp()).sum::<f64>() * (t / 0.0004).min(1.0) };
    (0..(0.13 * SR) as usize)
        .map(|i| {
            let t = i as f64 / SR;
            if size == 1 { one(t, 0.8) + 0.5 * one(t - 0.021, 0.62) } else { one(t, 1.0) + 0.6 * one(t - 0.078, 1.18) }
        })
        .collect()
}

/// The tune from `start` until the last chord at `end`: as many bars as fit at about 112 beats a minute. Also says how long a
/// sixteenth is.
fn tune(start: f64, end: f64, length: f64) -> (Sound, f64) {
    let bars = ((end - start) / (4.0 * BEAT)).round().max(2.0) as usize;
    let len = (end - start) / (bars as f64 * 16.0);
    let (mut m, mut r) = (Mix::new(length), Noise::new(7));
    let mut plan: Vec<(&[Note], f64)> = vec![];
    if bars % 2 == 1 {
        plan.push((&COME_IN, 16.0));
    }
    plan.extend((0..bars / 2).map(|i| if i % 2 == 0 { (&MELODY[..], PHRASE) } else { (&ANSWER[..], PHRASE) }));
    let mut at = start;
    for (i, (notes, steps)) in plan.iter().enumerate() {
        let next = plan.get(i + 1).map(|p| p.0[0].1);
        // The melody comes home to the low D, the answer to the high one.
        let home = if notes.last().unwrap().1 > 70.0 { 74.0 } else { 62.0 };
        phrase(&mut m, &mut r, at, len, notes, *steps, next.unwrap_or(home), next.is_none());
        at += steps * len;
        if next.is_none() && home == 74.0 {
            m.add(end, &pluck(74.0, 0.74, 1.7, 99), 0.42, -0.10, 0.5);
        }
    }
    // The chord of the clip rings for a second and a half. Here it has until the end of the film.
    let ring = length - end - 0.02;
    if ring > 1.6 {
        for (i, note) in [50.0, 57.0, 62.0, 69.0, 74.0, 81.0].iter().enumerate() {
            m.add(end + 0.012 + i as f64 * 0.028, &pluck(*note, 0.46, ring - 0.2, 120 + i as u64), 0.17, 0.32 - i as f64 * 0.13, 0.7);
        }
        let [l, r] = pad(&[50.0, 57.0, 62.0, 65.0, 69.0], ring, 330);
        m.add(end, &l, 0.17, -0.8, 0.6);
        m.add(end, &r, 0.17, 0.8, 0.6);
    }
    (m.finish(room(), 0.002, 0.9), len)
}

/// Loudness of a piece of 400 ms, for every hundredth of a second: how loud it is around that moment.
fn close(x: &[[f32; 2]]) -> Vec<f64> {
    const STEP: usize = 480;
    // moments() looks every 100 ms. Ten looks, each shifted a little, make a fine picture.
    let shifted: Vec<Vec<f64>> = (0..10).map(|k| moments(&x[(k * STEP).min(x.len())..])).collect();
    (0..x.len() / STEP).filter_map(|i| shifted[i % 10].get(i / 10).copied()).collect()
}

/// What the app does, in small: turns the music up and down, slowly and by a few dB, until every 400 ms are equally loud. `with` plays
/// at the same time and counts, too. From `to` on, where the last chord rings, the hand stays still.
fn level(music: &mut Sound, with: &[[f32; 2]], from: f64, to: f64, target: f64) {
    const STEP: usize = 480;
    let mut g = vec![0f64; music.len() / STEP + 2];
    let original = music.clone();
    for round in 0..60 {
        for (i, f) in music.iter_mut().enumerate() {
            let (k, w) = (i / STEP, (i % STEP) as f64 / STEP as f64);
            let v = db(g[k] * (1.0 - w) + g[k + 1] * w) as f32;
            *f = [original[i][0] * v, original[i][1] * v];
        }
        if round == 59 {
            break;
        }
        let both: Sound = music.iter().zip(with).map(|(a, b)| [a[0] + b[0], a[1] + b[1]]).collect();
        let all = close(&both);
        let off: Vec<Option<f64>> = (0..all.len())
            .map(|i| {
                let t = i as f64 * 0.01;
                (t >= from && t <= to).then(|| target - all[i])
            })
            .collect();
        // Every moment is part of up to forty pieces. It moves by what they need on average.
        let last = g.len() - 1;
        let mut need: Vec<f64> = (0..g.len())
            .map(|k| {
                let v: Vec<f64> = (k.saturating_sub(40)..=k).filter_map(|i| off.get(i).copied().flatten()).collect();
                if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 }
            })
            .collect();
        let (a, b) = (need.iter().position(|v| v.is_finite()).unwrap_or(0), ((to / 0.01) as usize + 1).min(last));
        for k in 0..=last {
            need[k] = need[k.clamp(a, b)];
        }
        for k in 0..=last {
            g[k] += need[k] * 0.8;
        }
    }
}

/// The hand on the carpet, in dB.
fn pull(t: f64) -> f64 {
    let t = t - LAG;
    let i = PULL.iter().rposition(|p| p.0 <= t);
    match (i, i.and_then(|i| PULL.get(i + 1))) {
        (Some(i), Some(b)) => {
            let (a, k) = (PULL[i], ((t - PULL[i].0) / (b.0 - PULL[i].0)).clamp(0.0, 1.0));
            a.1 + (b.1 - a.1) * k * k * (3.0 - 2.0 * k)
        }
        _ => 0.0,
    }
}

/// Loudest tenth of a second, measured like loudness but without waiting 400 ms.
fn blast(x: &[[f32; 2]]) -> f64 {
    moments(&x.chunks(4800).flat_map(|c| [c; 4].concat()).collect::<Vec<_>>()).iter().fold(-99.0, |a: f64, b| a.max(*b))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let Some(out) = a.first().filter(|f| !f.contains('=')).map(PathBuf::from) else {
        println!("soundtrack OUT.wav [{}] [lufs=-16] [parts=FOLDER]", FILM.iter().map(|(k, t)| format!("{k}={t:.3}")).collect::<Vec<_>>().join(" "));
        return;
    };
    let (mut given, mut parts, mut lufs): (Vec<(&str, f64)>, _, f64) = (vec![], None, -16.0);
    for x in &a[1..] {
        let (k, v) = x.split_once('=').unwrap_or_else(|| panic!("`{x}` should look like `stomp=7.0`"));
        let known = FILM.iter().find(|(n, _)| *n == k).map(|(n, _)| *n);
        match (k, known, v.parse::<f64>()) {
            ("parts", ..) => parts = Some(PathBuf::from(v)),
            ("lufs", _, Ok(v)) if (-40.0..-8.0).contains(&v) => lufs = v,
            (_, Some(k), Ok(v)) if (0.0..600.0).contains(&v) => given.push((k, v)),
            _ => panic!("don't know what `{x}` means"),
        }
    }
    // A moment from the command line replaces all of the same name in the film.
    let film: Vec<(&str, f64)> = FILM.iter().copied().filter(|(k, _)| !given.iter().any(|(g, _)| g == k)).chain(given.iter().copied()).collect();
    let all = |k: &str| {
        let mut v: Vec<f64> = film.iter().filter(|(n, _)| *n == k).map(|(_, t)| *t).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let one = |k: &str| all(k)[0];
    let (length, end, slams, start) = (one("length"), one("end"), one("slam"), one("music"));
    let (out_of_ear, back_in) = (one("out"), one("in"));
    let pause = back_in - out_of_ear;

    // Everything is weighed against the music at this loudness. The whole film is brought to its own loudness at the end.
    const MUSIC: f64 = -20.0;
    let layer = |name: &str, list: Vec<(f64, Vec<f64>, f64)>, walls: f64| -> Sound {
        let mut m = Mix::new(length);
        for (at, x, side) in &list {
            m.add(*at, x, 1.0, *side, walls);
        }
        let s = m.finish(Room { secs: 0.8, soft: 2600.0, from: 220.0, later: 0.012 }, 0.001, 0.05);
        let g = db(MUSIC + LEVEL.iter().find(|l| l.0 == name).map_or(0.0, |l| l.1) - blast(&s)) as f32;
        if list.is_empty() { s } else { s.iter().map(|f| [f[0] * g, f[1] * g]).collect() }
    };
    let each = |name: &str, make: &dyn Fn(usize) -> (Vec<f64>, f64)| all(name).into_iter().enumerate().map(|(i, t)| (t, make(i).0, make(i).1)).collect::<Vec<_>>();
    let cut = |t: f64, mut x: Vec<f64>| {
        // The carpet ends everything that came before it.
        for (i, v) in x.iter_mut().enumerate() {
            *v *= 1.0 - ((t + i as f64 / SR - slams + 0.004) / 0.006).clamp(0.0, 1.0);
        }
        x
    };
    let quiet_after = one("hush") - one("scream");
    let mut layers = vec![
        ("game", layer("game", all("game").iter().map(|t| (*t, cut(*t, game()), -0.1)).collect(), 0.05)),
        ("ping", layer("ping", all("ping").iter().map(|t| (*t, cut(*t, ping()), 0.35)).collect(), 0.10)),
        ("song", layer("song", all("song").iter().map(|t| (*t, cut(*t, song()), 0.0)).collect(), 0.02)),
        ("slam", layer("slam", each("slam", &|_| (slam(), 0.0)), 0.04)),
        ("sign", layer("sign", each("sign", &|i| (pop([74.0, 77.0, 81.0][i % 3]), [-0.6, -0.2, 0.2][i % 3])), 0.16)),
        ("pump", layer("pump", each("pump", &|i| (pump(i), 0.15)), 0.06)),
        ("falls", layer("falls", each("falls", &|_| (falls(), 0.15)), 0.12)),
        ("stomp", layer("stomp", each("stomp", &|_| (stomp(), 0.1)), 0.06)),
        ("air", layer("air", each("air", &|_| (air(1.0), 0.15)), 0.06)),
        ("puff", layer("puff", each("puff", &|_| (pump(1), -0.3)), 0.06)),
        ("scream", layer("scream", each("scream", &|_| (scream(quiet_after), -0.3)), 0.04)),
        ("hush", layer("hush", each("hush", &|_| (air(0.15), -0.3)), 0.06)),
        ("boom", layer("boom", each("boom", &|_| (boom(), -0.5)), 0.03)),
        ("out", layer("out", each("out", &|_| (plop(), -0.3)), 0.0)),
        ("in", layer("in", each("in", &|_| (pop(81.0), -0.3)), 0.10)),
        ("shh", layer("shh", each("shh", &|_| (shh(), 0.0)), 0.10)),
        ("card", layer("card", each("card", &|_| (card(), 0.0)), 0.20)),
        ("lid", layer("lid", each("lid", &|_| (click(1), 0.05)), 0.12)),
        ("tick", layer("tick", each("tick", &|_| (click(2), 0.0)), 0.05)),
        ("pop", layer("pop", each("pop", &|i| (pop([74.0, 81.0][i % 2]), [-0.5, 0.5][i % 2])), 0.22)),
    ];
    let sum = |v: &[(&str, Sound)], names: &[&str]| -> Sound { (0..v[0].1.len()).map(|i| v.iter().filter(|l| names.is_empty() || names.contains(&l.0)).fold([0.0; 2], |a, (_, s)| [a[0] + s[i][0], a[1] + s[i][1]])).collect() };
    // The music makes room for whatever else sounds, so that the sum stays where it is. That's what the app does, too, and one hears the
    // small sounds all the better.
    let others = sum(&layers, &[]);
    // The tune knows nothing of the pause: it's made in one piece, and cut there.
    let (from, gap) = ((out_of_ear * SR) as usize, (pause * SR) as usize);
    let without: Sound = others[..from].iter().chain(&others[from + gap..]).copied().collect();
    let (mut tuned, len) = tune(start, end - pause, length - pause);
    tuned.resize(without.len(), [0.0; 2]);
    level(&mut tuned, &without, start, end - pause, MUSIC);
    for (i, f) in tuned.iter_mut().enumerate() {
        let t = i as f64 / SR;
        // Silence within 14 ms, and back within 25.
        let edge = if t < out_of_ear { ((out_of_ear - t) / 0.014).min(1.0) } else { ((t - out_of_ear) / 0.025).min(1.0) };
        *f = f.map(|v| v * (db(pull(t)) * edge) as f32);
    }
    let mut music = tuned[..from].to_vec();
    music.resize(from + gap, [0.0; 2]);
    music.extend(&tuned[from..]);
    layers.insert(0, ("music", music));

    // The whole film to its loudness, with nothing above -1 dBFS, not even between two samples.
    let mix = sum(&layers, &[]);
    let (mut gain, mut ceiling) = (lufs - loudness(&mix), -1.1);
    let mut x = mix.clone();
    for _ in 0..12 {
        x = mix.iter().map(|f| f.map(|v| v * db(gain) as f32)).collect();
        limit(&mut x, ceiling);
        let (off, over) = (lufs - loudness(&x), peak(&x) + 1.05);
        if off.abs() < 0.02 && over <= 0.0 {
            break;
        }
        gain += off;
        ceiling -= over.max(0.0) + if over > 0.0 { 0.02 } else { 0.0 };
    }
    wav::save16(&out, &x).expect("the file can't be written");
    if let Some(d) = parts {
        let _ = std::fs::create_dir_all(&d);
        for (name, s) in &layers {
            wav::save(&d.join(format!("{name}.wav")), &s.iter().map(|f| f.map(|v| v * db(gain) as f32)).collect::<Vec<_>>()).expect("a part can't be written");
        }
    }

    println!("{}: {:.3} s, {:.2} LUFS, highest point {:.2} dBFS, first and last sample {:?} {:?}", out.display(), x.len() as f64 / SR, loudness(&x), peak(&x), x[0], x[x.len() - 1]);
    println!("{:.1} beats a minute, music at {:.2} LUFS", 15.0 / len, MUSIC + gain);
    let (whole, alone) = (close(&x), close(&layers[0].1));
    let range = |v: &[f64], from: f64, to: f64| {
        let v: Vec<f64> = (0..v.len()).filter(|i| *i as f64 * 0.01 >= from && *i as f64 * 0.01 + 0.4 <= to).map(|i| v[i]).collect();
        format!("{:.2} to {:.2}", v.iter().fold(9.0f64, |a, b| a.min(*b)), v.iter().fold(-99.0f64, |a, b| a.max(*b)))
    };
    let still = PULL[3].0 + LAG;
    // Nobody may be frightened by a film about that.
    let (at, most) = whole.iter().enumerate().fold((0, -99.0f64), |a, (i, v)| if *v > a.1 { (i, *v) } else { a });
    let over = most - (MUSIC + gain);
    println!("loudest 400 ms: {over:+.1} dB against the music, from {:.2} s", at as f64 * 0.01);
    println!("every 400 ms, one look each 10 ms, whole film: before the carpet {} | from the first note to the hand {} | from the hand to the leap {} | from the leap to the pause {} | from the pause to the last chord {}", range(&whole, 0.0, slams), range(&whole, start + 0.1, PULL[0].0 + LAG), range(&whole, still, one("stomp") - 0.4), range(&whole, one("stomp") - 0.4, out_of_ear), range(&whole, back_in + 0.05, end));
    let tenths = |t: f64| alone[(t * 100.0) as usize] - alone[((still + 0.5) * 100.0) as usize];
    println!("the hand, music of the 400 ms around each moment against its one loudness: {}", [2.9, 3.2, 3.4, 3.6, 3.8, 4.0, 4.07, 4.2, 4.41, 4.6].iter().map(|t| format!("{t:.2} s {:+.1}", tenths(t - 0.2))).collect::<Vec<_>>().join(", "));
    println!("loudness of the 400 ms that begin at each moment, whole film | music alone:");
    for i in (0..whole.len()).step_by(20) {
        print!("{:.1}: {:.1} | {:.1}   {}", i as f64 * 0.01, whole[i], alone[i] + gain, if i % 100 == 80 { "\n" } else { "" });
    }
    println!("\nloudest tenth of a second against the music: {}", layers[1..].iter().map(|(n, s)| format!("{n} {:+.1}", blast(s) - MUSIC)).collect::<Vec<_>>().join(", "));
    assert!(over <= 3.0, "{over:+.1} dB, that's a fright, and it must not be one");
}
