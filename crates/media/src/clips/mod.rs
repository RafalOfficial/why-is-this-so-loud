//! The three clips of the first run and of "Hear it". Everything is made by code, nothing is shipped as a file.
pub mod game;
pub mod loudness;
pub mod music;
pub mod speech;
pub mod synth;

#[cfg(test)]
mod tests {
    use super::{loudness::*, *};
    use crate::out::RATE;

    fn all() -> [(&'static str, Sound); 3] {
        [("music", music::music()), ("game", game::game()), ("murmur", speech::murmur())]
    }

    #[test]
    fn every_clip_lands_exactly_on_the_target_and_hurts_nobody() {
        for (name, raw) in all() {
            for target in [-40.0, -24.0, -14.0] {
                let x = fit(&raw, target);
                assert!((loudness(&x) - target).abs() < 0.1, "{name} at {target}: {}", loudness(&x));
                assert!(peak(&x) < if target <= -24.0 { target + 21.0 } else { -0.5 }, "{name} at {target}: peak {}", peak(&x));
            }
        }
    }
    #[test]
    fn soft_start_soft_end_and_no_offset() {
        for (name, raw) in all() {
            let x = fit(&raw, -24.0);
            let secs = x.len() as f64 / RATE as f64;
            assert!((4.0..7.0).contains(&secs), "{name}: {secs} s");
            assert!(x[..48].iter().chain(&x[x.len() - 480..]).flatten().all(|v| v.abs() < 0.002), "{name} starts or ends hard");
            for c in 0..2 {
                assert!(x.iter().map(|f| f[c] as f64).sum::<f64>().abs() / (x.len() as f64) < 1e-4, "{name} has an offset");
            }
            // A click is a corner far sharper than everything around it.
            let bend: Vec<f64> = x.windows(4).map(|w| (w[3][0] - 3.0 * w[2][0] + 3.0 * w[1][0] - w[0][0]).abs() as f64).collect();
            for (i, w) in bend.chunks(960).enumerate() {
                let (top, mean) = (w.iter().fold(0.0f64, |a, b| a.max(*b)), w.iter().sum::<f64>() / w.len() as f64);
                assert!(top < 0.02 || top < mean * 30.0, "{name}: a click at {:.2} s", i as f64 * 0.02);
            }
        }
    }
    #[test]
    fn steps_stay_far_below_the_shots() {
        let m = moments(&fit(&game::game(), -24.0));
        let top = |from: f64, to: f64| m[(from * 10.0) as usize..(to * 10.0) as usize].iter().fold(-99.0f64, |a, b| a.max(*b));
        let (steps, shots) = (top(0.2, 2.1), top(3.5, 4.6));
        assert!(shots - steps > 11.0, "steps {steps:.1}, shots {shots:.1}");
        // But they can be heard above the wind.
        assert!(steps - top(5.0, 5.3) > 4.0, "steps {steps:.1}, wind {:.1}", top(5.0, 5.3));
    }
}
