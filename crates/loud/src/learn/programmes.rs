//! Random programmes on paper: talk, music, a voice over music, beats and short sounds in any order, with and without silence between them.
//! Nobody can say of every one what is right, so what counts is how seldom something is wrong.
use super::{Kind, Learner, Still, tests::play};
use crate::meter::average;
use base::Db;

const T: Db = -24.0;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % 100_000) as f32 / 100_000.0
    }
    fn from(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn pick<X: Copy>(&mut self, x: &[X]) -> X {
        x[(self.next() * x.len() as f32) as usize]
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Talk,
    TalkInANoisyRoom,
    Music,
    Beat,
    VoiceOverMusic,
    ShortSounds,
}
fn pieces(seconds: f32) -> usize {
    (seconds * 10.0).round() as usize
}
/// Something that goes on for 6 to 25 s, in pieces of 100 ms.
fn part(d: &mut Dice, what: What, level: Db) -> Vec<Db> {
    let (n, mut x) = (pieces(d.from(6.0, 25.0)), vec![]);
    // How long it is loud and how long it pauses, in seconds, how much it varies, and what is there in the pauses.
    let (loud, pause, vary, below) = match what {
        What::Talk => ((1.2, 3.5), (0.2, 0.9), 4.0, -120.0),
        What::TalkInANoisyRoom => ((1.2, 3.5), (0.2, 0.9), 4.0, d.from(-60.0, level - 18.0)),
        What::VoiceOverMusic => ((1.2, 4.0), (0.2, 2.0), 3.0, level - d.from(14.0, 26.0)),
        What::ShortSounds => (d.pick(&[(0.2, 0.2), (0.3, 0.3), (0.5, 0.8), (0.9, 1.5)]), d.pick(&[(0.3, 0.3), (0.5, 0.9), (1.0, 2.0)]), 1.0, -120.0),
        What::Music => ((9.0, 9.0), (0.0, 0.0), 2.5, level),
        What::Beat => ((0.1, 0.1), (0.3, 0.7), 1.0, level - 3.0),
    };
    let every = pieces(d.from(pause.0, pause.1));
    while x.len() < n {
        let on = level + if what == What::Beat { 5.0 } else { 0.0 };
        (0..pieces(d.from(loud.0, loud.1)).max(1)).for_each(|_| x.push(on + d.from(-vary, vary)));
        // A beat is regular, and falls away until the next one.
        let k = if what == What::Beat { every } else { pieces(d.from(pause.0, pause.1)) };
        (0..k).for_each(|i| x.push(below - if what == What::Beat { 1.5 * i as f32 } else { 0.0 } + d.from(-1.0, 1.0)));
    }
    x
}
#[test]
fn seldom_wrong() {
    let (mut parts, mut loud, mut quiet, mut swings) = (0, vec![], vec![], vec![]);
    for seed in 0..600u64 {
        let d = &mut Dice(seed.wrapping_mul(0x9E3779B97F4A7C15));
        let (mut l, mut s, mut g, mut was) = (Learner::new(Kind::Other, None), Still::default(), -10.0, String::new());
        for _ in 0..6 {
            let gap = d.pick(&[0.0, 0.0, 0.3, 0.6, 1.5]);
            play(&mut l, &mut s, &mut g, vec![-120.0; pieces(gap)]);
            let (what, level) = (d.pick(&[What::Talk, What::TalkInANoisyRoom, What::Music, What::Beat, What::VoiceOverMusic, What::ShortSounds]), d.from(-34.0, -5.0));
            let x = part(d, what, level);
            let o = play(&mut l, &mut s, &mut g, x.iter().copied());
            parts += 1;
            // The loud pieces of it from its fourth second on, or in its second half.
            let from = if what == What::ShortSounds { x.len() / 2 } else { 30 };
            let out = average(o.iter().zip(&x).skip(from).filter(|(_, p)| **p > level - 10.0).map(|(o, _)| o.0)).unwrap_or(T);
            let here = format!("seed {seed}, {gap} s after {was}: {what:?} at {level:.0}");
            if out > T + 3.5 {
                loud.push((out - T, here.clone()));
            }
            // After a silence it's right soon, and stays where it is. Sentences and songs may differ by 6 dB, that's no reason to move.
            if gap > 0.0 {
                if out < T.min(level) - 7.0 {
                    quiet.push((T.min(level) - out, here.clone()));
                }
                let (lo, hi) = o.iter().skip(50).fold((99.0f32, -99.0f32), |a, x| (a.0.min(x.1), a.1.max(x.1)));
                if hi - lo > 6.0 {
                    swings.push((hi - lo, here));
                }
            }
            was = format!("{what:?} at {level:.0}");
        }
    }
    for (name, all, most) in [("too loud", &mut loud, 0.008), ("too quiet", &mut quiet, 0.004), ("moving", &mut swings, 0.016)] {
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let share = all.len() as f32 / parts as f32;
        println!("{name}: {:.2} % of {parts} parts, the worst: {:?}", share * 100.0, &all[..all.len().min(4)]);
        assert!(share < most, "{name}: {} of {parts} parts, the worst: {:?}", all.len(), &all[..4]);
    }
}
