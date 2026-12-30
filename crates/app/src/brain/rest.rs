//! Taking a rest, and the sleep timer.
use super::{Ctx, From, In, Now, Out, Times, s};
use crate::{
    state::{self, State},
    texts,
};
use base::{
    Cmd, Event,
    hub::{AppCmd, Show},
    loud::{By, LoudCmd, LoudEvent, ProgramKey},
    media::MediaCmd,
};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

const FADE: Duration = s(60);
/// How far down the fade goes, in dB. Then hardly anybody notices the pause.
const DOWN: f32 = 40.0;

pub struct Rest {
    /// Resting: `Some(None)` = until the person wakes us.
    until: Option<Option<Instant>>,
    /// Still has to be said to the parts after a new start.
    fresh: bool,
    /// Somebody who can read asked for a rest at this moment.
    asked: Option<Instant>,
    sleep: Option<Sleep>,
}
struct Sleep {
    at: Instant,
    fade: Duration,
    lowered: BTreeSet<ProgramKey>,
    tick: Instant,
    /// Paused. A moment later it's checked whether something still sounds.
    paused: bool,
}

impl Rest {
    pub fn new(now: Now, state: &State) -> Rest {
        let left = state.rest_until.map(|t| t.saturating_sub(state::seconds(now.wall)));
        let until = match (state.rest_until, left) {
            (Some(state::FOREVER..), _) => Some(None),
            (_, Some(n @ 1..)) => Some(Some(now.at + s(n))),
            _ => None,
        };
        Rest { until, fresh: state.rest_until.is_some(), asked: None, sleep: None }
    }
    pub fn on(&self) -> bool {
        self.until.is_some()
    }
    pub fn times(&self) -> Times {
        vec![self.until.flatten(), self.sleep.as_ref().map(|z| z.tick)]
    }
    /// `true` = a rest began just now.
    pub fn step(&mut self, c: &Ctx, i: &In, out: &mut Vec<Out>) -> bool {
        let loud = |x| Out::Cmd(Cmd::Loud(x));
        let mut began = false;
        if std::mem::take(&mut self.fresh) {
            // We were ended in the middle of a rest, or it ended while we weren't there.
            out.push(if self.on() { loud(LoudCmd::Rest) } else { Out::Rest(None) });
            if self.on() {
                out.push(Out::Rest(Some(self.wall(c))));
            }
        }
        match i {
            In::Asked(Cmd::App(AppCmd::Rest(minutes)), from) => {
                // Nobody sits in front of a script and reads.
                if !self.on() && !c.w.loud.resting && *from != From::Line {
                    self.asked = Some(c.at());
                }
                self.until = Some(minutes.map(|m| c.at() + s(m as u64 * 60)));
                self.stop_sleep(out);
                out.extend([loud(LoudCmd::Rest), Out::Rest(Some(self.wall(c)))]);
                began = true;
            }
            In::Asked(Cmd::App(AppCmd::Resume), from) if self.on() || c.w.loud.resting => {
                self.wake(out);
                if *from == From::Key {
                    out.push(Out::Show(Show::Say(texts::rest_over()), true));
                }
            }
            In::Asked(Cmd::App(AppCmd::SleepTimer(minutes)), from) => {
                let was = self.sleep.is_some();
                self.stop_sleep(out);
                if let Some(m) = minutes {
                    let all = s(*m as u64 * 60);
                    let fade = FADE.min(all);
                    self.sleep = Some(Sleep { at: c.at() + all, fade, lowered: BTreeSet::new(), tick: c.at() + all - fade, paused: false });
                    out.push(Out::SleepAt(Some(c.now.wall + all)));
                }
                if *from != From::Window && (was || minutes.is_some()) {
                    out.push(Out::Show(Show::Say(minutes.map_or_else(texts::sleep_stopped, texts::sleep_started)), true));
                }
            }
            // The sliders go back when a rest begins, so the output goes down first. Whoever hears less all of a sudden should know why.
            In::Event(Event::Loud(LoudEvent::HandedBack { down }), _) if self.asked.take().is_some_and(|t| c.at() - t < s(5)) && *down >= texts::WORTH_A_WORD => {
                out.push(Out::Show(Show::Say(texts::volume_went_down()), true));
            }
            // Whoever touches the volume while it fades is still awake.
            In::Asked(Cmd::Loud(LoudCmd::Step(_) | LoudCmd::Loudness(_)), _) | In::Event(Event::Loud(LoudEvent::Volume { by: By::Person, .. }), _) if self.sleep.as_ref().is_some_and(|z| !z.lowered.is_empty() && !z.paused) => {
                self.stop_sleep(out);
                out.push(Out::Show(Show::Say(texts::sleep_stopped()), true));
            }
            _ => {}
        }
        if self.until.flatten().is_some_and(|t| c.at() >= t) {
            self.wake(out);
        }
        self.fade(c, out);
        began
    }
    fn wall(&self, c: &Ctx) -> std::time::SystemTime {
        match self.until {
            Some(Some(t)) => c.now.wall + t.saturating_duration_since(c.at()),
            _ => state::moment(state::FOREVER),
        }
    }
    fn wake(&mut self, out: &mut Vec<Out>) {
        self.until = None;
        out.extend([Out::Cmd(Cmd::Loud(LoudCmd::Resume)), Out::Rest(None)]);
    }
    fn stop_sleep(&mut self, out: &mut Vec<Out>) {
        if let Some(z) = self.sleep.take() {
            out.extend(z.lowered.into_iter().map(|k| Out::Cmd(Cmd::Loud(LoudCmd::Lower(k, None)))));
            out.push(Out::SleepAt(None));
        }
    }
    fn fade(&mut self, c: &Ctx, out: &mut Vec<Out>) {
        let Some(z) = &mut self.sleep else { return };
        if c.at() < z.tick {
            return;
        }
        if z.paused {
            // A bud that falls out and is put in again doesn't start in the night what the timer has ended. Said now and not together
            // with the pause: by then the media part has also found the players that Windows doesn't list.
            out.push(Out::Cmd(Cmd::Media(MediaCmd::Forget)));
            // Games and pages without a pause button would come back at full loudness now.
            if c.w.programs().next().is_some() {
                out.push(Out::Cmd(Cmd::Loud(LoudCmd::Hush(true))));
            }
            return self.stop_sleep(out);
        }
        if c.at() >= z.at {
            z.paused = true;
            z.tick = c.at() + s(2);
            out.push(Out::Cmd(Cmd::Media(MediaCmd::Pause("sleep timer"))));
            return;
        }
        let gone = 1.0 - (z.at - c.at()).as_secs_f32() / z.fade.as_secs_f32().max(1.0);
        for p in c.w.programs() {
            z.lowered.insert(p.key.clone());
        }
        out.extend(z.lowered.iter().map(|k| Out::Cmd(Cmd::Loud(LoudCmd::Lower(k.clone(), Some((gone * DOWN).max(0.5)))))));
        z.tick = (c.at() + s(1)).min(z.at);
    }
}
