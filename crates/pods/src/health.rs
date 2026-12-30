//! When does the listener have to be started again (13.1)? Windows' own one stops when the radio goes off, sometimes stops at once, and
//! can go deaf without a word when the Bluetooth service restarts. Usually people are told to restart the program then.
use crate::whose::Time;
use base::pods::Radio;
use std::time::Duration;

const fn s(n: u64) -> Time {
    Duration::from_secs(n)
}
/// Somebody of ours is connected here and says nothing for this long: it's us.
const DEAF: Time = s(45);
/// Nobody has to be there. But a deaf listener wouldn't tell, so now and then a new one is worth it.
const QUIET: Time = s(600);
const LONGEST: Time = s(3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Nothing,
    /// A new listener, also when there is one already.
    Start,
    Stop,
}

#[derive(Clone, Debug)]
pub struct Health {
    pub radio: Radio,
    /// How often it had to be started again.
    pub restarts: u32,
    running: bool,
    began: Time,
    heard: Time,
    /// Starts in a row that didn't help: refused or ended by Windows, and silent.
    failed: u32,
    silent: u32,
    again: Option<Time>,
}

impl Health {
    pub fn new(now: Time) -> Health {
        Health { radio: Radio::Unknown, restarts: 0, running: false, began: now, heard: now, failed: 0, silent: 0, again: Some(now) }
    }
    pub fn started(&mut self, now: Time, ok: bool) {
        (self.running, self.began) = (ok, now);
        if !ok {
            self.fail(now);
        }
    }
    /// Windows ended it.
    pub fn ended(&mut self, now: Time) {
        self.running = false;
        // One that worked for a while and then stopped is no failure of ours.
        if now.saturating_sub(self.began) > s(60) {
            self.failed = 0;
        }
        self.fail(now);
    }
    fn fail(&mut self, now: Time) {
        self.again = Some(now + s(1 << self.failed.min(6)));
        self.failed += 1;
    }
    pub fn heard(&mut self, now: Time) {
        (self.heard, self.failed, self.silent) = (now, 0, 0);
    }
    pub fn radio(&mut self, now: Time, r: Radio) {
        if r != self.radio {
            // Off and on again: whatever was running before is worth nothing.
            if r == Radio::On && self.radio != Radio::Unknown {
                (self.failed, self.again) = (0, Some(now));
            }
            self.radio = r;
        }
    }
    /// The PC woke up.
    pub fn wake(&mut self, now: Time) {
        if now.saturating_sub(self.began) > s(5) || !self.running {
            (self.failed, self.silent, self.again) = (0, 0, Some(now));
        }
    }
    /// `expected`: a pair of ours is connected here, so somebody must be talking. Says what to do now and when to ask again.
    pub fn check(&mut self, now: Time, expected: bool) -> (Do, Option<Time>) {
        if matches!(self.radio, Radio::Off | Radio::Missing) {
            let stop = std::mem::take(&mut self.running);
            // The radio tells when it's back. In case that gets lost, a look every hour.
            return (if stop { Do::Stop } else { Do::Nothing }, None);
        }
        let quiet = if expected { DEAF } else { QUIET };
        let patience = quiet.saturating_mul(1 << self.silent.min(8)).min(LONGEST);
        let deaf_at = self.heard.max(self.began) + patience;
        if self.again.is_some_and(|a| now >= a) || (self.running && now >= deaf_at) {
            if self.running && self.again.is_none() {
                self.silent += 1;
            }
            self.again = None;
            // The first start isn't a repair.
            if self.began != self.heard || self.failed > 0 || self.running {
                self.restarts += 1;
            }
            return (Do::Start, Some(now + patience));
        }
        (Do::Nothing, self.again.or(self.running.then_some(deaf_at)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs for `seconds` and counts the starts. The next check is only made when it was asked for.
    fn run(h: &mut Health, from: Time, seconds: u64, expected: bool, works: bool) -> u32 {
        let (mut now, end, mut starts) = (from, from + s(seconds), 0);
        loop {
            let (what, next) = h.check(now, expected);
            if what == Do::Start {
                starts += 1;
                h.started(now, works);
                continue;
            }
            match next {
                Some(n) if n <= end => now = n.max(now + Duration::from_millis(1)),
                _ => return starts,
            }
        }
    }
    const T: Time = s(1_000_000);

    #[test]
    fn starts_once_and_leaves_it_alone() {
        let mut h = Health::new(T);
        assert_eq!((h.check(T, false).0, h.restarts), (Do::Start, 0));
        h.started(T, true);
        for i in 0..1000 {
            h.heard(T + s(i));
            assert_eq!(h.check(T + s(i), true).0, Do::Nothing);
        }
        assert_eq!(h.restarts, 0);
    }

    #[test]
    fn refused_every_time() {
        let mut h = Health::new(T);
        // An hour: quick at first, then about once a minute, never in a circle.
        let n = run(&mut h, T, 3600, false, false);
        assert!((50..70).contains(&n), "{n}");
    }

    #[test]
    fn deaf_while_ours_should_be_talking() {
        let mut h = Health::new(T);
        h.check(T, true);
        h.started(T, true);
        h.heard(T + s(1));
        assert_eq!(h.check(T + s(40), true).0, Do::Nothing);
        assert_eq!((h.check(T + s(47), true).0, h.restarts), (Do::Start, 1));
        h.started(T + s(47), true);
        // It doesn't help. The pauses grow.
        let n = run(&mut h, T + s(47), 3600, true, true);
        assert!((4..8).contains(&n), "{n}");
        // Silence is normal when nobody is connected here.
        let mut h = Health::new(T);
        let n = run(&mut h, T, 24 * 3600, false, true);
        assert!((20..32).contains(&n), "{n} in a day");
    }

    #[test]
    fn the_radio_goes_off_and_on() {
        let mut h = Health::new(T);
        h.radio(T, Radio::On);
        h.check(T, false);
        h.started(T, true);
        h.radio(T + s(100), Radio::Off);
        h.ended(T + s(100));
        assert_eq!(h.check(T + s(100), true), (Do::Nothing, None), "no use in trying");
        h.radio(T + s(5000), Radio::On);
        assert_eq!(h.check(T + s(5000), true).0, Do::Start);
        // Pulled out while it runs, without a word from the listener.
        h.started(T + s(5000), true);
        h.radio(T + s(5100), Radio::Missing);
        assert_eq!(h.check(T + s(5100), true).0, Do::Stop);
        assert_eq!(h.check(T + s(5100), true).0, Do::Nothing);
    }

    #[test]
    fn after_sleep_there_is_a_new_one() {
        let mut h = Health::new(T);
        h.check(T, false);
        h.started(T, true);
        h.heard(T + s(10));
        h.wake(T + s(9000));
        assert_eq!(h.check(T + s(9000), false).0, Do::Start);
        h.started(T + s(9000), true);
        // Waking up and unlocking come right after each other.
        h.wake(T + s(9002));
        assert_eq!(h.check(T + s(9002), false).0, Do::Nothing);
    }
}
