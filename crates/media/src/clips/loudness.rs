//! How loud a finished clip is, the way broadcasters measure it (ITU-R BS.1770-4), and how it's brought to exactly the wanted loudness.
use crate::out::RATE;

pub type Sound = Vec<[f32; 2]>;

/// The two filters of BS.1770 at 48 kHz: what the head does, then less bass.
#[derive(Clone, Copy, Default)]
struct Ear([f64; 4]);
impl Ear {
    fn hear(&mut self, x: f64) -> f64 {
        let z = &mut self.0;
        let w = x + 1.69065929318241 * z[0] - 0.73248077421585 * z[1];
        let y = 1.53512485958697 * w - 2.69169618940638 * z[0] + 1.19839281085285 * z[1];
        (z[1], z[0]) = (z[0], w);
        let v = y + 1.99004745483398 * z[2] - 0.99007225036621 * z[3];
        let o = v - 2.0 * z[2] + z[3];
        (z[3], z[2]) = (z[2], v);
        o
    }
}
fn lufs(energy: f64) -> f64 {
    -0.691 + 10.0 * energy.max(1e-12).log10()
}

/// Energy of every 100 ms, both channels together.
fn pieces(x: &[[f32; 2]]) -> Vec<f64> {
    let mut e = [Ear::default(); 2];
    x.chunks(RATE as usize / 10)
        .map(|c| c.iter().map(|f| (0..2).map(|i| e[i].hear(f[i] as f64).powi(2)).sum::<f64>()).sum::<f64>() / (RATE as f64 / 10.0))
        .collect()
}
/// Loudness of the last 400 ms, ten times a second.
pub fn moments(x: &[[f32; 2]]) -> Vec<f64> {
    pieces(x).windows(4).map(|w| lufs(w.iter().sum::<f64>() / 4.0)).collect()
}
/// The loudness of the whole thing in LUFS. Silence and very quiet passages don't count, as in the standard.
pub fn loudness(x: &[[f32; 2]]) -> f64 {
    let blocks: Vec<f64> = pieces(x).windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect();
    let mean = |over: f64| {
        let v: Vec<f64> = blocks.iter().copied().filter(|e| lufs(*e) > over).collect();
        if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 }
    };
    lufs(mean(lufs(mean(-70.0)) - 10.0))
}
/// The highest point in dBFS, also between the samples (four times finer).
pub fn peak(x: &[[f32; 2]]) -> f64 {
    let mut top = 0f64;
    // A sinc over 16 samples with a soft edge, at a quarter, a half and three quarters of the way.
    let taps: Vec<[f64; 16]> = (1..4)
        .map(|q| {
            std::array::from_fn(|i| {
                let t = i as f64 - 7.0 - q as f64 / 4.0;
                let w = 0.5 + 0.5 * (std::f64::consts::PI * t / 8.5).cos();
                w * (std::f64::consts::PI * t).sin() / (std::f64::consts::PI * t)
            })
        })
        .collect();
    for c in 0..2 {
        for f in x {
            top = top.max(f[c].abs() as f64);
        }
        for w in x.windows(16) {
            // Only near high samples can something higher hide.
            if (w[7][c].abs() as f64).max(w[8][c].abs() as f64) > top * 0.7 {
                for t in &taps {
                    top = top.max(w.iter().zip(t).map(|(f, t)| f[c] as f64 * t).sum::<f64>().abs());
                }
            }
        }
    }
    20.0 * top.max(1e-9).log10()
}

/// Turns down before a peak arrives and comes back slowly, so nothing passes `ceiling` and nothing crackles.
pub fn limit(x: &mut [[f32; 2]], ceiling: f64) {
    let (cap, ahead) = (10f64.powf(ceiling / 20.0), RATE as usize / 200);
    let need: Vec<f64> = x.iter().map(|f| (cap / f[0].abs().max(f[1].abs()).max(1e-9) as f64).min(1.0)).collect();
    if need.iter().all(|n| *n >= 1.0) {
        return;
    }
    // The lowest gain needed within the next 5 ms, released over about 120 ms, then smoothed over the same 5 ms.
    let (mut held, mut low) = (1f64, Vec::with_capacity(x.len()));
    let mut q: std::collections::VecDeque<usize> = Default::default();
    for i in 0..x.len() + ahead {
        if i < x.len() {
            while q.back().is_some_and(|b| need[*b] >= need[i]) {
                q.pop_back();
            }
            q.push_back(i);
        }
        if i >= ahead {
            let at = i - ahead;
            while q.front().is_some_and(|f| *f < at) {
                q.pop_front();
            }
            let n = q.front().map_or(1.0, |f| need[*f]);
            held = n.min(held + (1.0 - held) * (1.0 / (0.12 * RATE as f64)));
            low.push(held);
        }
    }
    let mut sum: f64 = (0..ahead).map(|_| low[0]).sum();
    for i in 0..x.len() {
        sum += low[i] - if i >= ahead { low[i - ahead] } else { low[0] };
        let g = (sum / ahead as f64) as f32;
        x[i] = [x[i][0] * g, x[i][1] * g];
    }
}

/// Brings a clip to exactly this loudness. Peaks stay 20 dB above it at most, and always below -1 dBFS.
pub fn fit(x: &[[f32; 2]], target: f64) -> Sound {
    let ceiling = (target + 20.0).min(-1.0);
    let (mut gain, mut best) = (target - loudness(x), vec![]);
    for _ in 0..12 {
        let g = 10f64.powf(gain / 20.0) as f32;
        best = x.iter().map(|f| [f[0] * g, f[1] * g]).collect::<Sound>();
        limit(&mut best, ceiling);
        let off = target - loudness(&best);
        if off.abs() < 0.02 {
            break;
        }
        gain += off;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(hz: f64, db: f64, secs: f64, both: bool) -> Sound {
        let a = 10f64.powf(db / 20.0);
        (0..(secs * RATE as f64) as usize)
            .map(|i| {
                let v = (a * (i as f64 * hz / RATE as f64 * std::f64::consts::TAU).sin()) as f32;
                [v, if both { v } else { 0.0 }]
            })
            .collect()
    }
    #[test]
    fn measures_like_the_standard_says() {
        // BS.1770: a 997 Hz sine at full scale in one channel reads -3.01.
        assert!((loudness(&sine(997.0, 0.0, 5.0, false)) + 3.01).abs() < 0.05);
        // EBU Tech 3341, test 1 and 2: 1 kHz in both channels at -23 and -33 dBFS.
        assert!((loudness(&sine(1000.0, -23.0, 20.0, true)) + 23.0).abs() < 0.1);
        assert!((loudness(&sine(1000.0, -33.0, 20.0, true)) + 33.0).abs() < 0.1);
        // Test 3: quiet parts don't pull it down.
        let mut x = sine(1000.0, -36.0, 10.0, true);
        x.extend(sine(1000.0, -23.0, 60.0, true));
        x.extend(sine(1000.0, -36.0, 10.0, true));
        assert!((loudness(&x) + 23.0).abs() < 0.1, "{}", loudness(&x));
    }
    #[test]
    fn finds_peaks_between_the_samples() {
        // A quarter of the sample rate, shifted by 45 degrees: every sample is at 0.707, the wave itself reaches 1.
        let x: Sound = (0..4800).map(|i| [((i as f64 * 0.25 + 0.125) * std::f64::consts::TAU).sin() as f32; 2]).collect();
        assert!(peak(&x).abs() < 0.2, "{}", peak(&x));
        assert!((peak(&sine(997.0, -6.0, 0.2, true)) + 6.0).abs() < 0.05);
    }
    #[test]
    fn hits_the_target_also_when_peaks_are_in_the_way() {
        // Short blips far above the rest.
        let blip = |i: usize| if i % 12000 < 400 { (i as f32 * 0.13).sin() * ((i % 12000) as f32 / 400.0 * std::f32::consts::PI).sin().powi(2) } else { 0.0 };
        let x: Sound = (0..RATE as usize * 4).map(|i| [blip(i) + 0.02 * (i as f32 * 0.05).sin(); 2]).collect();
        for t in [-40.0, -24.0, -14.0] {
            let y = fit(&x, t);
            assert!((loudness(&y) - t).abs() < 0.1, "{t}: {}", loudness(&y));
            assert!(peak(&y) < (t + 20.0).min(-1.0) + 0.3, "{t}: {}", peak(&y));
        }
    }
}
