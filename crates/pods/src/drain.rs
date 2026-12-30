//! How long will it last (2.6), and is one bud getting weak (2.8)? Both from the pair's own past, nothing from tables.
//!
//! The adverts give the battery in tens, rounded down: 80 means 80 to 89. Only the moment of a drop is exact: when 80 becomes 70, it's 80.
//! So everything is measured from drop to drop, in seconds of use.
use crate::whose::Time;
use serde::{Deserialize, Serialize};

/// One bud, or the only battery of over-ear headphones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Drain {
    /// Seconds of use for 1 %, learned over all days. 0 = not known yet.
    pub per_percent: f32,
    /// Seconds of use since the last charge.
    used: f32,
    /// The first and the last drop since the last charge: what was left at that moment, and `used` then.
    first: Option<(f32, f32)>,
    last: Option<(f32, f32)>,
    /// What the last message said.
    percent: Option<u8>,
}

impl Drain {
    /// `step`: 10 for the open part of the adverts, 1 with the person's keys. `share`: how much this counts as listening.
    pub fn see(&mut self, percent: u8, step: u8, charging: bool, seconds: f32, share: f32) {
        let Some(old) = self.percent.replace(percent) else { return };
        if charging || percent > old {
            *self = Drain { per_percent: self.per_percent, percent: Some(percent), ..Default::default() };
            return;
        }
        self.used += seconds.clamp(0.0, 15.0) * share;
        if percent < old {
            let edge = (percent as f32 + step as f32, self.used);
            self.last = Some(edge);
            let first = *self.first.get_or_insert(edge);
            let (lost, took) = (first.0 - edge.0, edge.1 - first.1);
            // 3 % and 20 minutes at least, or it jumps around.
            if lost >= 3.0 && took >= 1200.0 {
                let now = took / lost;
                self.per_percent = if self.per_percent > 0.0 { self.per_percent * 0.6 + now * 0.4 } else { now };
            }
        }
    }
    /// Minutes of listening left.
    pub fn minutes(&self, step: u8) -> Option<f32> {
        let shown = self.percent? as f32;
        if self.per_percent <= 0.0 {
            return None;
        }
        let left = match self.last {
            Some((percent, used)) => percent - (self.used - used) / self.per_percent,
            // In the middle of the step.
            None => shown + step as f32 / 2.0,
        };
        Some(left.clamp(shown, (shown + step as f32).min(100.0)) * self.per_percent / 60.0)
    }
    /// Lost since the last charge, from drop to drop, and in how much use.
    fn lost(&self) -> (f32, f32) {
        match (self.first, self.last) {
            (Some(a), Some(b)) => (a.0 - b.0, b.1 - a.1),
            _ => (0.0, 0.0),
        }
    }
}

/// The left bud loses much more than the right one in the same time of use (`Some(true)`), or the other way round.
/// The bud whose microphone is in use always loses a bit more. That is normal.
pub fn faster(left: &Drain, right: &Drain) -> Option<bool> {
    let ((l, lt), (r, rt)) = (left.lost(), right.lost());
    if lt.max(rt) < 2400.0 {
        return None;
    }
    // Percent per hour. A bud that hasn't dropped twice yet has lost less than a step in all its use.
    let pace = |d: &Drain, lost: f32, took: f32| if took > 0.0 { lost / took * 3600.0 } else if d.used > 0.0 { 10.0 / d.used * 3600.0 } else { f32::NAN };
    let (pl, pr) = (pace(left, l, lt), pace(right, r, rt));
    if l >= 30.0 && pl > pr * 1.8 {
        Some(true)
    } else if r >= 30.0 && pr > pl * 1.8 {
        Some(false)
    } else {
        None
    }
}

/// Rounded, so that it doesn't tick: to 5 minutes below an hour, to 10 above.
pub fn round(minutes: f32) -> u32 {
    let step = if minutes < 60.0 { 5.0 } else { 10.0 };
    ((minutes / step).round() * step) as u32
}

/// Seconds between two messages that count as use.
pub fn seconds(last: Option<Time>, now: Time) -> f32 {
    last.map(|l| now.saturating_sub(l).as_secs_f32()).filter(|s| *s <= 60.0).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays for `minutes`, losing 1 % every `per` seconds from `from` on. A message every ten seconds.
    fn play(d: &mut Drain, from: f32, per: f32, minutes: u32, step: u8) -> f32 {
        let mut level = from;
        for _ in 0..minutes * 6 {
            level = (level - 10.0 / per).max(0.0);
            d.see((level / step as f32) as u8 * step, step, false, 10.0, 1.0);
        }
        level
    }

    #[test]
    fn learns_how_long_it_lasts() {
        // Eight hours for 100 % are 288 s for 1 %.
        let mut d = Drain::default();
        let level = play(&mut d, 97.0, 288.0, 60, 10);
        assert_eq!(d.minutes(10), None, "one drop says nothing");
        let level = play(&mut d, level, 288.0, 60, 10);
        let truth = level * 288.0 / 60.0;
        let said = d.minutes(10).unwrap();
        assert!((said - truth).abs() < 12.0, "{said} instead of {truth}");
        // It goes down with every message, not in jumps of an hour.
        let mut before = said;
        let mut level = level;
        for _ in 0..200 {
            level = play(&mut d, level, 288.0, 1, 10);
            let now = d.minutes(10).unwrap();
            assert!(now <= before + 3.0 && before - now < 20.0, "{before} {now}");
            before = now;
        }
        // The next day it knows from the start.
        d.see(100, 10, true, 0.0, 1.0);
        d.see(90, 10, false, 10.0, 1.0);
        assert!((d.minutes(10).unwrap() - 0.95 * 480.0).abs() < 40.0, "{:?}", d.minutes(10));
    }

    #[test]
    fn exact_values_are_faster() {
        let mut d = Drain::default();
        let level = play(&mut d, 80.4, 288.0, 35, 1);
        let truth = level * 288.0 / 60.0;
        assert!((d.minutes(1).unwrap() - truth).abs() < 15.0, "{:?} instead of {truth}", d.minutes(1));
    }

    #[test]
    fn one_bud_gets_weak() {
        let (mut l, mut r) = (Drain::default(), Drain::default());
        play(&mut l, 99.0, 100.0, 90, 10);
        play(&mut r, 99.0, 288.0, 90, 10);
        assert_eq!((faster(&l, &r), faster(&r, &l)), (Some(true), Some(false)));
        // The bud with the microphone: a bit faster is normal.
        let (mut l, mut r) = (Drain::default(), Drain::default());
        play(&mut l, 99.0, 220.0, 240, 10);
        play(&mut r, 99.0, 288.0, 240, 10);
        assert_eq!(faster(&l, &r), None);
        // Only one was used at all.
        let mut l = Drain::default();
        play(&mut l, 99.0, 100.0, 90, 10);
        assert_eq!(faster(&l, &Drain::default()), None);
    }

    #[test]
    fn rounding() {
        assert_eq!([3.0, 33.0, 58.0, 64.0, 247.0].map(round), [5, 35, 60, 60, 250]);
        let s = std::time::Duration::from_secs;
        assert_eq!((seconds(None, s(9)), seconds(Some(s(8)), s(9)), seconds(Some(s(8)), s(900))), (0.0, 1.0, 0.0));
    }
}
