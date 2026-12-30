//! "Fix sound" (6.4): the gentle ways first, and after each one a look whether it helped.
//!
//! 1. Ask for the half that is missing. With only the stereo half up, headphones can be connected and silent.
//! 2. A program holds the microphone: end only the link for calls.
//! 3. Send the sound to another output for a moment and back. That gives the headset a new stream.
//! 4. Disconnect and connect. Players are paused first, and the loudspeakers are silent until it's over.
use crate::{
    brain::{AGAIN, FixPlan, GIVE_UP, Roles},
    nodes::{Half, Want},
};

/// What the ways need from the world. The real one is in `hands`, the tests have a pretend one.
pub trait World {
    /// Says which way is being tried.
    fn step(&mut self, n: u8);
    /// Plays silence for a second: does the clock of the output run steadily?
    fn flows(&mut self) -> bool;
    /// Which halves are up: stereo, calls. `None` = Windows doesn't say.
    fn halves(&mut self) -> (Option<bool>, Option<bool>);
    fn ready(&mut self) -> bool;
    fn ask(&mut self, want: Want, halves: &[Half]);
    /// The sound goes to this output, muted meanwhile, and comes back, unless somebody has sent it somewhere else in that moment.
    fn detour(&mut self, by: &str);
    fn wait(&mut self, ms: u64);
    /// The app is closing.
    fn stop(&mut self) -> bool;
}

/// For which roles may a detour send the sound away from this output, or bring it back from there? Only where it still is. Headphones may
/// have come since it all began, or somebody has picked another output, and that stays.
pub fn still_on(id: &str, was: Roles, now: &[Option<String>; 3]) -> Roles {
    std::array::from_fn(|r| was[r] && now[r].as_deref() == Some(id))
}

/// So long before the headphones are sent away, players are told to pause.
const PAUSE_FIRST: u64 = 1_000;

/// Tries the ways and says which one was the last, and whether sound flows now.
pub fn run(plan: &FixPlan, w: &mut impl World) -> (u8, bool) {
    if !plan.again {
        w.step(1);
        // Headphones can also be connected without any output. Then this is only about getting one.
        let there = plan.headset.is_none() || w.ready();
        let flowing = there && w.flows();
        if plan.headset.is_some() {
            let (stereo, calls) = w.halves();
            let mut missing = vec![];
            if stereo == Some(false) || !there {
                missing.push(Half::Stereo);
            }
            if calls == Some(false) && plan.calls_wanted {
                missing.push(Half::Calls);
            }
            if !missing.is_empty() {
                w.ask(Want::Connect, &missing);
                until(w, 6_000, |w| {
                    let (s, c) = w.halves();
                    (s != Some(false) || !missing.contains(&Half::Stereo)) && (c != Some(false) || !missing.contains(&Half::Calls)) && w.ready()
                });
                if w.stop() {
                    return (1, false);
                }
                if w.ready() && w.flows() {
                    return (1, true);
                }
            }
            if plan.in_call.is_some() && !flowing && !w.stop() {
                w.step(2);
                w.ask(Want::Disconnect, &[Half::Calls]);
                w.wait(1_500);
                if w.flows() {
                    return (2, true);
                }
            }
        }
        let there = plan.headset.is_none() || w.ready();
        if let (Some(by), true, false) = (&plan.detour, there, w.stop()) {
            w.step(3);
            w.detour(by);
            if w.flows() {
                return (3, true);
            }
        }
    }
    if plan.headset.is_none() || w.stop() {
        return (4, false);
    }
    w.step(4);
    const BOTH: [Half; 2] = [Half::Stereo, Half::Calls];
    w.wait(PAUSE_FIRST);
    w.ask(Want::Disconnect, &BOTH);
    until(w, 6_000, |w| !w.ready());
    // Right away the headset is still busy with saying goodbye.
    w.wait(2_000);
    w.ask(Want::Connect, &BOTH);
    if !until(w, AGAIN, |w| w.ready()) {
        w.ask(Want::Connect, &BOTH);
        if !until(w, GIVE_UP - AGAIN, |w| w.ready()) {
            return (4, false);
        }
    }
    // The brain sends the sound there again as soon as it sees them.
    w.wait(1_000);
    (4, w.flows())
}

fn until<W: World>(w: &mut W, ms: u64, mut done: impl FnMut(&mut W) -> bool) -> bool {
    for _ in 0..ms / 100 {
        if done(w) {
            return true;
        }
        if w.stop() {
            return false;
        }
        w.wait(100);
    }
    done(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headphones with one thing wrong, and a list of what was done to them.
    struct Sick {
        heals_at: u8,
        now: u8,
        halves: (Option<bool>, Option<bool>),
        up: bool,
        comes_back: bool,
        time: u64,
        /// When the way was told that is being tried.
        told: u64,
        did: Vec<String>,
        closing: bool,
    }
    impl World for Sick {
        fn step(&mut self, n: u8) {
            assert!(n > self.now);
            (self.now, self.told) = (n, self.time);
        }
        fn flows(&mut self) -> bool {
            assert!(self.up, "there is nothing to play on");
            self.time += 1_500;
            // Healed by the way that was tried, not by the one that has only begun.
            self.up && self.did.iter().any(|d| d.starts_with(&self.heals_at.to_string())) || self.heals_at == 0 && self.up
        }
        fn halves(&mut self) -> (Option<bool>, Option<bool>) {
            self.halves
        }
        fn ready(&mut self) -> bool {
            self.up
        }
        fn ask(&mut self, want: Want, halves: &[Half]) {
            self.did.push(format!("{} {want:?} {halves:?}", self.now));
            match want {
                Want::Connect if halves == [Half::Calls] => self.halves.1 = Some(true),
                Want::Connect if self.now == 1 && self.heals_at != 1 => {}
                Want::Connect => self.up = self.comes_back,
                Want::Disconnect if halves.len() == 2 => {
                    assert!(self.time >= self.told + PAUSE_FIRST, "nobody had time to pause");
                    self.up = false;
                }
                Want::Disconnect => {}
            }
        }
        fn detour(&mut self, by: &str) {
            self.did.push(format!("{} by {by}", self.now));
        }
        fn wait(&mut self, ms: u64) {
            self.time += ms;
        }
        fn stop(&mut self) -> bool {
            self.closing
        }
    }
    fn sick(heals_at: u8) -> Sick {
        Sick { heals_at, now: 0, halves: (Some(true), Some(true)), up: true, comes_back: true, time: 0, told: 0, did: vec![], closing: false }
    }
    fn plan() -> FixPlan {
        FixPlan { headset: Some((1, 2)), output: "pods".into(), detour: Some("speakers".into()), in_call: None, calls_wanted: true, again: false }
    }

    #[test]
    fn asks_only_for_the_missing_half() {
        let mut w = Sick { halves: (Some(true), Some(false)), ..sick(1) };
        assert_eq!(run(&plan(), &mut w), (1, true));
        assert_eq!(w.did, ["1 Connect [Calls]"]);
        // With call mode off nothing is missing.
        let mut w = Sick { halves: (Some(true), Some(false)), ..sick(3) };
        assert_eq!(run(&FixPlan { calls_wanted: false, ..plan() }, &mut w), (3, true));
        assert_eq!(w.did, ["3 by speakers"]);
    }
    #[test]
    fn a_call_is_only_touched_when_the_sound_is_really_stuck() {
        let in_call = FixPlan { in_call: Some("Discord".into()), ..plan() };
        let mut w = sick(2);
        assert_eq!(run(&in_call, &mut w), (2, true));
        assert_eq!(w.did, ["2 Disconnect [Calls]"]);
        let mut w = sick(0);
        assert_eq!(run(&in_call, &mut w), (3, true));
        assert_eq!(w.did, ["3 by speakers"], "it flowed, so the call goes on");
    }
    /// "They are connected, but Windows gives them no sound."
    #[test]
    fn headphones_without_an_output() {
        let silent = |heals_at| Sick { up: false, halves: (Some(false), Some(false)), ..sick(heals_at) };
        let mut w = silent(1);
        assert_eq!(run(&plan(), &mut w), (1, true));
        assert_eq!(w.did, ["1 Connect [Stereo, Calls]"]);
        // That wasn't enough. Another output for a moment can't help, there is nothing to come back to.
        let mut w = silent(4);
        assert_eq!(run(&plan(), &mut w), (4, true));
        assert_eq!(w.did, ["1 Connect [Stereo, Calls]", "4 Disconnect [Stereo, Calls]", "4 Connect [Stereo, Calls]"]);
        // Even if Windows says that both halves are there.
        let mut w = Sick { up: false, ..sick(1) };
        assert_eq!(run(&plan(), &mut w), (1, true));
    }
    #[test]
    fn the_strong_way_comes_last() {
        let mut w = sick(4);
        assert_eq!(run(&plan(), &mut w), (4, true));
        assert_eq!(w.did, ["3 by speakers", "4 Disconnect [Stereo, Calls]", "4 Connect [Stereo, Calls]"]);
        // Pressed again: straight to it.
        let mut w = sick(4);
        assert_eq!(run(&FixPlan { again: true, ..plan() }, &mut w), (4, true));
        assert_eq!(w.did.len(), 2);
        // No other output to go by.
        let mut w = sick(4);
        assert_eq!(run(&FixPlan { detour: None, ..plan() }, &mut w), (4, true));
    }
    #[test]
    fn gives_up_honestly_and_in_time() {
        let mut w = Sick { comes_back: false, ..sick(9) };
        assert_eq!(run(&plan(), &mut w), (4, false));
        assert_eq!(w.did.iter().filter(|d| d.starts_with("4 Connect")).count(), 2);
        assert!(w.time < 40_000, "{} ms", w.time);
        // Speakers: there is nothing to connect.
        let mut w = sick(9);
        assert_eq!(run(&FixPlan { headset: None, ..plan() }, &mut w), (4, false));
        assert_eq!(w.did, ["3 by speakers"]);
        // The app is closing: nothing more is started.
        let mut w = Sick { closing: true, ..sick(9) };
        assert_eq!(run(&plan(), &mut w), (4, false));
        assert!(w.did.is_empty());
    }
}
