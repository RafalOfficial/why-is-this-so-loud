//! From Windows' volume to decibels at the ear and back. An estimate, always shown as "about".
//! Without a limit everything lands at `target + raise + FULL + how far the volume is down + correction`, see [`Reach`] for the rest.
use base::Db;

/// 100 dB for a signal of -10 dBFS at full volume: the most that headphones sold in the EU may do.
pub const FULL: Db = 110.0;
/// The lowest step of Windows' volume that isn't silence.
pub const LOWEST: f32 = 0.01;
/// The common target can be raised up to here when the volume is at its end.
pub const HIGHEST_TARGET: Db = -14.0;
/// And lowered by this much when even the lowest step is too loud.
pub const DEEPEST: Db = -36.0;

/// AirPods 3 on a Windows laptop, measured by headphonesaddict.com. Bluetooth headphones set the volume themselves, and
/// Windows' own decibels mean nothing there.
const CURVE: [(f32, Db); 11] = [
    (1.0, 0.0),
    (0.9, -5.0),
    (0.8, -10.0),
    (0.7, -16.0),
    (0.6, -22.0),
    (0.5, -28.0),
    (0.4, -35.0),
    (0.3, -42.0),
    (0.2, -51.0),
    (0.1, -61.0),
    (0.0, -75.0),
];

/// How far the person's ear may lower the estimate, in dB. A voice in headphones is easily judged too quiet, and then the highest level
/// would hold only where it hurts. Another model is a few dB off our curve, a careless answer is off by twenty. Speakers are no
/// exception, because headphones on a jack often call themselves speakers. Upwards it's free.
pub fn most_down(headphones: bool, curve: bool) -> Db {
    if headphones && curve { 6.0 } else { 12.0 }
}
/// The common target isn't raised above this, unless the person's highest level is above it. The curve alone counts here, without what
/// the ear has said: the target only goes up when Windows' volume is at its end, and nothing else would stop it there.
pub fn raised_top(headphones: bool) -> Db {
    if headphones { 85.0 } else { 90.0 }
}

/// One output: how its volume works and what the person's ear said about our estimate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ear {
    /// Bluetooth headphones that set the volume themselves.
    pub curve: bool,
    /// Windows' lowest value for this output in dB, for example -65.25.
    pub bottom: Db,
    pub correction: Db,
}
impl Default for Ear {
    fn default() -> Self {
        Ear { curve: false, bottom: -96.0, correction: 0.0 }
    }
}
impl Ear {
    /// How far a volume from 0 to 1 is below full.
    pub fn down(&self, volume: f32) -> Db {
        let v = volume.clamp(0.0, 1.0);
        if self.curve {
            let i = CURVE.iter().position(|c| v >= c.0).unwrap_or(CURVE.len() - 1).max(1);
            let ((a, da), (b, db)) = (CURVE[i], CURVE[i - 1]);
            da + (db - da) * (v - a) / (b - a)
        } else {
            // Windows' own bend: 50 % = -10.5 dB, 10 % = -34.8 dB. Measured on an output from -96 to 0 dB.
            (35.0 * v.max(1e-4).log10()).max(self.bottom)
        }
    }
    /// The volume that is this far down.
    pub fn volume(&self, down: Db) -> f32 {
        if down >= 0.0 {
            return 1.0;
        }
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let m = (lo + hi) / 2.0;
            if self.down(m) < down { lo = m } else { hi = m }
        }
        hi
    }
    /// What has to be added to LUFS to get dB at the ear.
    pub fn at_zero(&self, down: Db) -> Db {
        FULL + down + self.correction
    }
    /// How far the volume and the common target have to go so that a program at the target is this loud.
    pub fn aim(&self, loudness: Db, target: Db) -> Aim {
        let need = loudness - FULL - self.correction - target;
        let low = self.down(LOWEST);
        if need >= 0.0 {
            Aim { down: 0.0, volume: 1.0, raise: need.min((HIGHEST_TARGET - target).max(0.0)) }
        } else if need < low {
            Aim { down: low, volume: LOWEST, raise: (need - low).max(DEEPEST) }
        } else {
            Aim { down: need, volume: self.volume(need), raise: 0.0 }
        }
    }
    pub fn loudest(&self, target: Db) -> Db {
        target.max(HIGHEST_TARGET) + FULL + self.correction
    }
    /// The lowest step. If that is still loud, the target goes down further, but not below a whisper.
    pub fn quietest(&self, target: Db) -> Db {
        let step = target + self.at_zero(self.down(LOWEST));
        if step > 25.0 { (step + DEEPEST).max(25.0) } else { step }
    }
}

/// What an output makes of its programs: where they land, and how far the limits take that down.
///
/// A limit is reckoned from the highest volume Windows has stood at since it counts, not from the volume of this moment. So when somebody
/// turns the volume down, everything gets quieter from the first press on, and no slider moves. When they turn it up again, everything
/// is at the limit again, and still no slider has to move. Only above that the sliders go down, and what is quiet by itself gets louder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub ear: Ear,
    /// Where everything lands without a limit, in LUFS: the common target, raised or lowered.
    pub common: Db,
    /// The person's number in dB at the ear, and how far the volume was down where it is reckoned from. Infinity = nothing was picked.
    pub limit: (Db, Db),
    /// The same for the highest level and the night. That one also holds for a program with a plus of its own, and for one that is left
    /// alone.
    pub most: (Db, Db),
    /// A limit is over, and everything comes back slowly. Nothing lands above this until then, in LUFS.
    pub slow: Db,
}
impl Reach {
    fn behind(&self, l: (Db, Db)) -> Db {
        l.0 - self.ear.at_zero(l.1)
    }
    /// What the person has picked, in LUFS behind the slider.
    pub fn limit(&self) -> Db {
        self.behind(self.limit).min(self.slow)
    }
    /// The highest level in LUFS behind the slider.
    pub fn most(&self) -> Db {
        self.behind(self.most)
    }
    /// Where everything lands, in LUFS behind the slider.
    pub fn land(&self) -> Db {
        self.common.min(self.limit()).min(self.most())
    }
    /// How far the limits take everything down.
    pub fn less(&self) -> Db {
        self.common - self.land()
    }
    /// Windows' volume stands here now, so many dB below full.
    pub fn stands(mut self, down: Db) -> Reach {
        self.limit.1 = self.limit.1.max(down);
        self.most.1 = self.most.1.max(down);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub down: Db,
    pub volume: f32,
    /// What the common target gets on top, or below 0 what it loses.
    pub raise: Db,
}

/// The person moved Windows' own volume from `a` to `b`: what is left of a target that somebody had lowered below the lowest step. Up
/// takes that away first, a little with each press, so every press can be heard.
pub fn raise_after(raise: Db, a: f32, b: f32) -> Db {
    let step = ((b - a).abs() * 100.0 / 2.0).max(1.0);
    if b > a && raise < 0.0 { (raise + 3.0 * step).min(0.0) } else { raise }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_curve_is_the_measured_one() {
        let e = Ear { curve: true, ..Default::default() };
        for (v, d) in [(1.0, 0.0), (0.8, -10.0), (0.6, -22.0), (0.5, -28.0), (0.3, -42.0), (0.55, -25.0)] {
            assert!((e.down(v) - d).abs() < 0.01, "{v}: {}", e.down(v));
            assert!((e.volume(d) - v).abs() < 0.001);
        }
        let w = Ear::default();
        assert!((w.down(0.5) + 10.5).abs() < 0.3 && (w.down(0.1) + 34.75).abs() < 0.5);
    }
    #[test]
    fn wanted_loudness_uses_the_volume_first_then_the_target() {
        let e = Ear { curve: true, ..Default::default() };
        let back = |l: Db| {
            let a = e.aim(l, -24.0);
            -24.0 + a.raise + e.at_zero(a.down)
        };
        for l in [40.0, 64.0, 72.0, 86.0, 92.0, 96.0] {
            assert!((back(l) - l).abs() < 0.01, "{l}: {}", back(l));
        }
        assert_eq!(e.aim(72.0, -24.0).raise, 0.0);
        assert_eq!(e.aim(90.0, -24.0), Aim { down: 0.0, volume: 1.0, raise: 4.0 });
        // -14 is the end, also when somebody asks for 120 dB.
        assert_eq!(e.aim(120.0, -24.0).raise, 10.0);
        // Quieter than the lowest step.
        let a = e.aim(5.0, -24.0);
        assert!(a.volume == LOWEST && a.raise < 0.0, "{a:?}");
    }
    #[test]
    fn the_owners_example() {
        // Windows at 100 %, 70 picked: a video that comes to 65 by itself stays there, a game at 80 comes to 70.
        let r = Reach { ear: Ear::default(), common: -24.0, limit: (70.0, 0.0), most: (f32::INFINITY, 0.0), slow: f32::INFINITY };
        let heard = |r: &Reach, by_itself: Db, down: Db| by_itself.min(r.land() + r.ear.at_zero(0.0)) + down;
        assert_eq!((heard(&r, 65.0, 0.0), heard(&r, 80.0, 0.0)), (65.0, 70.0));
        // The volume goes down: everything is quieter by as much, and nobody has moved a slider.
        let down = r.stands(-10.0);
        assert_eq!(down, r);
        assert_eq!((heard(&down, 65.0, -10.0), heard(&down, 80.0, -10.0)), (55.0, 60.0));
        // Picked at a lower volume, and then it goes above that: the limit holds.
        let r = Reach { limit: (70.0, -10.0), ..r };
        assert_eq!(r.land() + r.ear.at_zero(-10.0), 70.0);
        let up = r.stands(-2.0);
        assert!((up.land() + up.ear.at_zero(-2.0) - 70.0).abs() < 0.001 && (up.less() - 14.0).abs() < 0.001);
        // The highest level is another one, reckoned from its own volume.
        let both = Reach { most: (60.0, -10.0), limit: (70.0, 0.0), ..r };
        assert_eq!(both.land(), -40.0);
    }
    #[test]
    fn the_keys_take_a_lowered_target_away_first() {
        // Down is quieter anyway, and at the old volume everything is as it was.
        assert_eq!(raise_after(6.0, 1.0, 0.98), 6.0);
        assert_eq!(raise_after(-12.0, 0.01, 0.03), -9.0);
        assert_eq!(raise_after(0.0, 0.5, 0.6), 0.0);
        assert_eq!(raise_after(-12.0, 0.03, 0.01), -12.0);
    }
}
