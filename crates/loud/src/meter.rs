//! Loudness the way broadcasters measure it: ITU-R BS.1770 at 48 kHz, two channels, in pieces of 100 ms.
//! No Windows in here. The pretend program uses this file too.

pub const RATE: usize = 48_000;
/// Samples in one piece.
pub const PIECE: usize = RATE / 10;
/// Quieter than this counts as silence.
pub const SILENCE: f32 = -70.0;

pub fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}
pub fn from_db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}
/// The loudness of a mean square, already weighted.
pub fn lufs(mean_square: f64) -> f32 {
    (-0.691 + 10.0 * mean_square.max(1e-15).log10()) as f32
}
fn power(lufs: f32) -> f64 {
    10f64.powf((lufs as f64 + 0.691) / 10.0)
}

/// Weighs the sound as the ear does, sample by sample.
#[derive(Clone, Default)]
pub struct Weigh {
    z: [[f64; 4]; 2],
}
impl Weigh {
    /// The weighted power of one sample of both channels.
    pub fn push(&mut self, x: [f32; 2]) -> f64 {
        let mut sum = 0.0;
        for (z, x) in self.z.iter_mut().zip(x) {
            // A sample that is no number would stay in the filter for good, and one of 1e30 in the average of a game for hours.
            let x = if x.is_nan() { 0.0 } else { x.clamp(-16.0, 16.0) as f64 };
            // The outer ear lifts the treble a little, then everything below about 40 Hz is taken away.
            let w = x + 1.69065929318241 * z[0] - 0.73248077421585 * z[1];
            let y = 1.53512485958697 * w - 2.69169618940638 * z[0] + 1.19839281085285 * z[1];
            z[1] = z[0];
            z[0] = w;
            let v = y + 1.99004745483398 * z[2] - 0.99007225036621 * z[3];
            let o = v - 2.0 * z[2] + z[3];
            z[3] = z[2];
            z[2] = v;
            sum += o * o;
        }
        sum
    }
    /// Tiny leftovers in the filter would make the processor slow (denormal numbers).
    pub fn tidy(&mut self) {
        for z in self.z.iter_mut().flatten() {
            if z.abs() < 1e-20 {
                *z = 0.0;
            }
        }
    }
}

/// Takes the sound sample by sample and gives the loudness of every 100 ms.
#[derive(Clone, Default)]
pub struct Meter {
    ear: Weigh,
    sum: f64,
    n: usize,
}
impl Meter {
    pub fn push(&mut self, x: [f32; 2]) -> Option<f32> {
        self.sum += self.ear.push(x);
        self.n += 1;
        if self.n < PIECE {
            return None;
        }
        let l = lufs(self.sum / PIECE as f64);
        (self.sum, self.n) = (0.0, 0);
        self.ear.tidy();
        Some(l)
    }
    /// 100 ms of silence without calculating it.
    pub fn silence(&mut self) {
        *self = Meter::default();
    }
}

/// The average of loudness values, by energy.
pub fn average(pieces: impl IntoIterator<Item = f32>) -> Option<f32> {
    let (mut s, mut n) = (0f64, 0u32);
    for p in pieces {
        s += power(p);
        n += 1;
    }
    (n > 0).then(|| lufs(s / n as f64))
}

/// The loudness of a whole recording: blocks of 400 ms, silence doesn't count, and neither does what is 10 dB below the average.
pub fn integrated(pieces: &[f32]) -> Option<f32> {
    let blocks: Vec<f32> = pieces.windows(4).filter_map(|w| average(w.iter().copied())).filter(|b| *b > SILENCE).collect();
    let gate = average(blocks.iter().copied())? - 10.0;
    average(blocks.into_iter().filter(|b| *b > gate))
}

/// The loudness of one channel that is played on both sides.
pub fn whole(x: &[f32]) -> Option<f32> {
    let mut m = Meter::default();
    let p: Vec<f32> = x.iter().filter_map(|v| m.push([*v, *v])).collect();
    if p.len() < 4 { average(p) } else { integrated(&p) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(db: f32, hz: f32, seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize).map(|i| from_db(db) * (i as f32 * hz / RATE as f32 * std::f32::consts::TAU).sin()).collect()
    }
    #[test]
    fn a_tone_measures_what_the_standard_says() {
        // 997 Hz at 0 dBFS in one channel is -3.01 LUFS, in both channels 0.
        let l = whole(&sine(-20.0, 997.0, 2.0)).unwrap();
        assert!((l + 20.0).abs() < 0.1, "{l}");
    }
    #[test]
    fn a_sample_that_is_no_number_does_no_harm() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30] {
            let mut m = Meter::default();
            let x = sine(-20.0, 997.0, 1.0);
            let l: Vec<f32> = [bad].iter().chain(&x).filter_map(|v| m.push([*v, 0.1 * *v])).collect();
            assert!(l[0] < 0.0 && (l[8] + 23.0).abs() < 0.2, "{bad}: {l:?}");
        }
    }
    #[test]
    fn pauses_do_not_count() {
        let mut x = sine(-20.0, 997.0, 5.0);
        x.extend(vec![0.0; RATE * 20]);
        let l = whole(&x).unwrap();
        assert!((l + 20.0).abs() < 0.3, "{l}");
        assert_eq!(whole(&vec![0.0; RATE]), None);
    }
}
