//! A tune of about five seconds: a lute, a round bass, a hand drum and, far behind, notes from an old game console.
//! D minor, and before it comes home the step from C sharp to B flat that sounds like a desert evening.
use super::{loudness::Sound, synth::*};

/// Length of a sixteenth, at 112 beats a minute.
const STEP: f64 = 60.0 / 112.0 / 4.0;
/// Two bars.
pub const PHRASE: f64 = 32.0;

/// One note of the melody: step, note, how hard, how long in steps.
pub type Note = (f64, f64, f64, f64);

/// The clip: one phrase and the way home.
pub fn music() -> Sound {
    let mut m = Mix::new(PHRASE * STEP + 1.55);
    phrase(&mut m, &mut Noise::new(7), 0.02, STEP, &MELODY, PHRASE, 62.0, true);
    m.finish(room(), 0.012, 0.75)
}
pub fn room() -> Room {
    Room { secs: 1.25, soft: 3000.0, from: 190.0, later: 0.016 }
}

pub const MELODY: [Note; 17] = [
    (0.0, 69.0, 0.80, 5.0),
    (3.0, 74.0, 0.75, 5.0),
    (6.0, 76.0, 0.62, 3.0),
    (7.62, 76.0, 0.30, 0.5),
    (8.0, 77.0, 0.88, 5.0),
    (11.0, 76.0, 0.60, 2.0),
    (12.0, 74.0, 0.72, 4.0),
    (14.0, 69.0, 0.55, 4.0),
    (16.0, 70.0, 0.82, 5.0),
    (19.0, 74.0, 0.70, 5.0),
    (22.0, 73.0, 0.66, 3.0),
    (23.65, 69.0, 0.28, 0.5),
    (24.0, 70.0, 0.84, 4.0),
    (26.0, 69.0, 0.62, 3.0),
    (28.0, 67.0, 0.62, 2.0),
    (29.0, 65.0, 0.52, 2.0),
    (30.0, 64.0, 0.60, 3.0),
];

/// The whole band, `from` this second on, with sixteenths of `len` seconds, for `steps` of them: [`PHRASE`] or half of it.
/// `next`: the note of the melody that follows. `last`: nothing else follows, so the last chord comes and rings.
#[allow(clippy::too_many_arguments)]
pub fn phrase(m: &mut Mix, r: &mut Noise, from: f64, len: f64, tune: &[Note], steps: f64, next: f64, last: bool) {
    // Nobody plays exactly on time. The off-beats lean back a little.
    let mut at = |step: f64| from + step * len + if step % 4.0 == 2.0 { 0.006 } else { 0.0 } + r.next() * 0.0035;

    for (i, (step, note, hard, long)) in tune.iter().enumerate() {
        let t = at(*step);
        let mut x = pluck(*note, *hard, (long * len + 0.55).min(1.4), i as u64 + 1);
        // A step up or down is played on the same string, so the note before it ends there. Bigger steps ring together.
        let (then, to) = tune.get(i + 1).map_or((steps, next), |n| (n.0, n.1));
        if f64::abs(to - note) < 2.5 {
            let end = (then - step) * len + 0.015;
            for (k, v) in x.iter_mut().enumerate() {
                *v *= (-((k as f64 / SR - end) / 0.022).max(0.0)).exp();
            }
        }
        m.add(t, &x, 0.62 * hard, -0.12, 0.34);
        // Two quiet echoes, one on each side.
        for (k, (g, side)) in [(0.13, 0.6), (0.06, -0.6)].iter().enumerate() {
            m.add(t + 3.0 * len * (k + 1) as f64, &x, 0.62 * hard * g, *side, 0.5);
        }
    }
    if last {
        // The last chord, strummed from below, and it rings.
        for (i, note) in [50.0, 57.0, 62.0, 65.0, 69.0, 76.0].iter().enumerate() {
            m.add(from + steps * len + i as f64 * 0.028, &pluck(*note, 0.60 - i as f64 * 0.03, 1.5, 40 + i as u64), 0.215, -0.30 + i as f64 * 0.12, 0.55);
        }
    }
    // A second lute, low and quiet, marks the chords.
    for (step, notes) in [(2.0, [57.0, 62.0, 65.0]), (6.0, [57.0, 62.0, 64.0]), (10.0, [58.0, 62.0, 65.0]), (14.0, [58.0, 62.0, 65.0]), (18.0, [58.0, 62.0, 67.0]), (22.0, [57.0, 61.0, 67.0]), (26.0, [57.0, 61.0, 67.0]), (30.0, [57.0, 61.0, 64.0])] {
        if step >= steps {
            continue;
        }
        for (i, n) in notes.iter().enumerate() {
            m.add(at(step) + i as f64 * 0.011, &pluck(*n, 0.42, 0.42, 60 + i as u64), 0.125, 0.48, 0.45);
        }
    }

    for (step, note, hard, long) in [(0.0, 38.0, 1.0, 5.2), (6.0, 38.0, 0.72, 1.6), (8.0, 34.0, 1.0, 4.6), (13.0, 34.0, 0.6, 0.9), (14.0, 41.0, 0.78, 1.7), (16.0, 43.0, 1.0, 5.2), (22.0, 33.0, 0.80, 1.6), (24.0, 33.0, 1.0, 4.4), (29.0, 33.0, 0.62, 0.8), (30.0, 37.0, 0.80, 1.7)] {
        if step < steps {
            m.add(at(step), &bass(note, hard, long * len), 0.40, 0.0, 0.05);
        }
    }
    if last {
        m.add(at(steps), &bass(38.0, 0.95, 8.0 * len), 0.40, 0.0, 0.05);
    }

    // Maqsum, the rhythm half of all songs between Cairo and Istanbul walk on.
    for bar in [0.0, 16.0].into_iter().filter(|b| *b < steps) {
        for (step, deep, hard) in [(0.0, true, 0.9), (2.0, false, 0.62), (6.0, false, 0.55), (8.0, true, 0.75), (12.0, false, 0.60), (14.0, false, 0.26), (15.0, false, 0.34)] {
            let (x, side) = if deep { (doum(hard, 3), 0.0) } else { (tek(hard, 90 + step as u64), 0.16) };
            m.add(at(bar + step), &x, if deep { 0.52 } else { 0.30 }, side, 0.18);
        }
    }
    if last {
        m.add(at(steps), &doum(0.8, 3), 0.42, 0.0, 0.2);
    }
    for i in 0..steps as u64 / 2 {
        let step = i as f64 * 2.0;
        m.add(at(step) - 0.012, &shaker(if i % 2 == 1 { 0.9 } else { 0.45 }, if i % 2 == 1 { 0.085 } else { 0.06 }, 200 + i), 0.135, -0.45, 0.15);
    }

    // The console fills the gaps the lute leaves.
    let chords = [[74.0, 77.0, 81.0], [74.0, 77.0, 82.0], [74.0, 79.0, 82.0], [73.0, 76.0, 81.0]];
    for step in 0..steps as usize {
        if [0, 3, 6].contains(&(step % 8)) {
            continue;
        }
        let note = chords[if step >= 22 { 3 } else { step / 8 }][[0, 1, 2, 1][step % 4]];
        let hard = [0.0, 0.7, 1.0, 0.0, 0.8, 0.6, 0.0, 0.7][step % 8];
        m.add(at(step as f64), &chip(note, 0.25, 0.055), 0.095 * hard, if step % 2 == 0 { 0.6 } else { -0.6 }, 0.6);
    }
    if last {
        // At the end it runs up a little staircase.
        for (i, note) in [74.0, 77.0, 81.0, 84.0, 88.0].iter().enumerate() {
            m.add(at(steps + 1.0 + i as f64), &chip(*note, 0.25, 0.09), 0.085 - i as f64 * 0.008, if i % 2 == 0 { 0.5 } else { -0.5 }, 1.0);
        }
    }

    let mut chords = vec![(0.0, [50.0, 57.0, 65.0, 72.0], 8.0), (8.0, [46.0, 58.0, 62.0, 69.0], 8.0), (16.0, [55.0, 58.0, 62.0, 65.0], 6.0), (22.0, [49.0, 57.0, 64.0, 67.0], 10.0)];
    chords.retain(|c| c.0 < steps);
    if last {
        chords.push((steps, [50.0, 57.0, 65.0, 69.0], 11.0));
    }
    for (step, notes, long) in chords {
        let [l, rr] = pad(&notes, long * len + 0.3, 300 + step as u64);
        m.add(at(step), &l, 0.16, -0.75, 0.5);
        m.add(at(step), &rr, 0.16, 0.75, 0.5);
    }
}
