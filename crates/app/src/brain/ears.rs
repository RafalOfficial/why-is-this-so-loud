//! A bud comes out, or the headphones are gone: pause, and go on when they are back. Only what we paused ourselves, only on the output
//! the person was listening to, and never because the PC was locked.
use super::{Ctx, In, Out, Times, s};
use crate::world::World;
use base::{
    Cmd, Event,
    loud::{LoudCmd, ProgramKey},
    media::{MediaCmd, MediaEvent},
    pods::{Ears as InEar, PodsEvent},
    settings::AutoPause,
    sound::{SoundCmd, SoundEvent},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

/// With one bud silent about itself, this long until "the other one is out, too" is believed.
const BELIEVE: Duration = Duration::from_millis(1500);
/// Headphones that don't tell whether they are worn go on playing when they are back this soon.
const SHORT: Duration = s(120);

#[derive(Default)]
pub struct Ears {
    /// The headset the sound was on at the last look, and if it isn't any more, since when.
    was_on: Option<(u64, Option<Instant>)>,
    /// The last output that wasn't a headset.
    speakers: Option<String>,
    /// Outputs of headsets we have seen. When one vanishes, only this still knows whose it was.
    outputs: BTreeMap<String, u64>,
    away: Option<Away>,
    /// Both may be out, but only one of them says so.
    unsure: Option<(u64, Instant)>,
    /// Start playing as soon as the sound is there (4.10).
    play: Option<(u64, Instant)>,
    /// We asked players to go on at that moment. Some take a second until they are heard.
    started: Option<Instant>,
    /// The players were paused because the PC went to sleep.
    slept: bool,
    /// Paused because Fix sound sends this pair away for some seconds.
    fixing: Option<u64>,
}

/// The person isn't listening right now, and this is what we did about it.
struct Away {
    address: u64,
    since: Instant,
    /// Which buds came out: left, right.
    out: [bool; 2],
    /// The headphones themselves are gone, not only a bud.
    gone: bool,
    /// We asked the players to pause.
    asked: bool,
    /// One of them did, so there is something to go on with.
    paused: bool,
    lowered: Vec<ProgramKey>,
    muted: Vec<ProgramKey>,
    /// The sound was sent to the speakers.
    moved: bool,
    /// They are coming back: go on as soon as the sound is on this pair.
    back: Option<u64>,
}
impl Away {
    fn new(c: &Ctx, address: u64) -> Away {
        Away { address, since: c.at(), out: [false; 2], gone: false, asked: false, paused: false, lowered: vec![], muted: vec![], moved: false, back: None }
    }
    /// Asks the players to pause, and once more when something can be heard again: the person went on with one bud, or it was a player
    /// that only the meters know.
    fn pause(&mut self, c: &Ctx, why: &'static str, out: &mut Vec<Out>) {
        if !self.asked || sounds(c.w) {
            // The answer says how many it were. Until then, what was paused before still is.
            self.paused = c.w.players() || self.asked && self.paused;
            (self.asked, self.since) = (true, c.at());
            out.push(Out::Cmd(Cmd::Media(MediaCmd::Pause(why))));
        }
    }
}

/// Something may be heard. With a frozen player the list of players can be empty, but the meters still hear them.
fn sounds(w: &World) -> bool {
    w.players() || w.programs().next().is_some()
}
fn sides(e: InEar) -> [Option<bool>; 2] {
    [e.left, e.right]
}

impl Ears {
    pub fn times(&self) -> Times {
        vec![self.unsure.map(|u| u.1 + BELIEVE), self.play.map(|p| p.1)]
    }

    pub fn step(&mut self, c: &Ctx, i: &In, out: &mut Vec<Out>) {
        let w = c.w;
        for o in &w.sound.outputs {
            if let Some(a) = o.address {
                self.outputs.insert(o.id.clone(), a);
            }
        }
        match i {
            _ if c.resting => {}
            In::Event(Event::Pods(PodsEvent::Ears { address, before, now }), _) => self.moved(c, *address, *before, *now, out),
            In::Event(Event::Media(MediaEvent::PausedByUs(n)), _) => {
                if let Some(a) = self.away.as_mut().filter(|a| a.asked) {
                    a.paused = *n > 0;
                }
            }
            In::Event(Event::Sound(SoundEvent::Disconnected { address, .. }), _) => self.gone(c, *address, out),
            In::Event(Event::Sound(SoundEvent::OutputChanged { from, asked: true, .. }), _) => {
                // Sent somewhere else with a click here, or by us because both are out. When they leave afterwards, that's no loss.
                if from.as_ref().and_then(|f| self.outputs.get(f)).is_some_and(|a| w.output_of(*a).is_some()) {
                    self.was_on = None;
                }
            }
            In::Event(Event::Sound(SoundEvent::OutputChanged { from, asked: false, .. }), _) => {
                match from.as_ref().and_then(|f| self.outputs.get(f)).copied() {
                    // The headphones are still there: somebody wants the sound somewhere else. That's their choice, and our pause is void.
                    Some(a) if w.output_of(a).is_some() && self.away.is_some() => {
                        self.let_go(out);
                        out.push(Out::Cmd(Cmd::Media(MediaCmd::Forget)));
                    }
                    Some(a) if w.output_of(a).is_none() => self.gone(c, a, out),
                    _ => {}
                }
            }
            In::Event(Event::Sound(SoundEvent::Connected { address, asked }), _) => {
                let worn = c.worn(*address);
                match &mut self.away {
                    Some(a) if worn == Some(true) || worn.is_none() && a.gone && c.at() - a.since <= SHORT => a.back = Some(*address),
                    // Here again, but nobody knows whether in an ear. When they leave the next time, that's a new absence.
                    Some(a) if a.address == *address => a.gone = false,
                    Some(_) => {}
                    // Never when nobody wanted this connection: music that starts by itself is worse than one click.
                    None if *asked && w.settings.pods.play_on_connect && !w.players() => self.play = Some((*address, c.at() + s(15))),
                    None => {}
                }
            }
            In::Event(Event::Sound(SoundEvent::SentAway(a)), _) => {
                if self.leaving(c, *a, out) {
                    self.fixing = Some(*a);
                }
            }
            In::Event(Event::Sound(SoundEvent::Fixed { ok, .. }), _) => {
                // They are back, or they aren't and stay as gone as any others.
                if let (Some(a), true, Some(away)) = (self.fixing.take(), *ok, &mut self.away) {
                    away.back = Some(a);
                }
            }
            In::Sleep => {
                // After waking up, the players would go on, but on the speakers.
                let sounds = sounds(w) || self.started.is_some_and(|t| c.at() - t < s(3));
                if w.settings.pods.pause_on_disconnect && (w.on().is_some() || self.listened(c, None)) && sounds {
                    self.slept = true;
                    out.push(Out::Cmd(Cmd::Media(MediaCmd::Pause("the PC goes to sleep"))));
                }
                self.let_go(out);
            }
            // Not together with the pause: the media part would stop looking for players that Windows doesn't list.
            In::Wake if std::mem::take(&mut self.slept) => out.push(Out::Cmd(Cmd::Media(MediaCmd::Forget))),
            _ => {}
        }
        if let Some((a, t)) = self.unsure {
            if c.worn(a) == Some(true) {
                self.unsure = None;
            } else if c.at() >= t + BELIEVE {
                self.unsure = None;
                self.both_out(c, a, out);
            }
        }
        self.settle(c, out);

        match w.on() {
            Some(a) => self.was_on = Some((a, None)),
            None => {
                // Without any output Windows' sound service is just starting again, and nobody knows yet where the sound will be.
                let Some(o) = w.output() else { return };
                self.speakers = Some(o.id.clone());
                if let Some((_, end @ None)) = &mut self.was_on {
                    *end = Some(c.at());
                    // What the phone plays was for one pair of ears.
                    if w.media.phone.is_some() && w.settings.sound.phone_private {
                        out.push(Out::Cmd(Cmd::Media(MediaCmd::Phone(None))));
                    }
                }
            }
        }
    }

    /// What the buds say has changed.
    fn moved(&mut self, c: &Ctx, address: u64, before: InEar, now: InEar, out: &mut Vec<Out>) {
        let (b, n) = (sides(before), sides(now));
        let was_out = self.away.as_ref().filter(|a| a.address == address).map_or([false; 2], |a| a.out);
        let came_out = [0, 1].map(|i| b[i] == Some(true) && n[i] == Some(false));
        // A bud that never spoke before isn't "back in": the two take turns in reporting.
        let went_in = [0, 1].map(|i| n[i] == Some(true) && (b[i] == Some(false) || was_out[i]));
        if came_out.contains(&true) && self.fixing == Some(address) {
            // Taken out while they were being fixed: they go on when they are back in an ear, not before.
            self.fixing = None;
        }

        if came_out.contains(&true) && c.ours(address) && c.w.on() == Some(address) {
            // What was before belongs to a time when these were gone. The sound is on them now.
            if self.away.as_ref().is_some_and(|a| a.gone) {
                self.let_go(out);
            }
            let a = self.absence(c, address, out);
            (0..2).for_each(|i| a.out[i] |= came_out[i]);
            a.back = None;
            if c.w.settings.pods.pause == AutoPause::OneOut {
                self.quiet(c, out);
            }
            if !n.contains(&Some(true)) {
                if n.contains(&None) {
                    self.unsure = Some((address, c.at()));
                } else {
                    self.both_out(c, address, out);
                }
            }
        }
        if went_in.contains(&true) {
            self.unsure = None;
            if let Some(a) = &mut self.away {
                (0..2).for_each(|i| a.out[i] &= !went_in[i]);
                // Word about the silent bud can be old. So the very message in which one comes out can also say that the other one is in
                // again. Somebody is still without a bud then, and nothing starts.
                if !came_out.contains(&true) {
                    // It may also be another pair: the first one went empty, and the music goes on in the second.
                    a.back = Some(address);
                }
            }
        }
    }

    fn both_out(&mut self, c: &Ctx, address: u64, out: &mut Vec<Out>) {
        if c.w.on() != Some(address) || self.away.as_ref().is_none_or(|a| a.address != address) {
            return;
        }
        if c.w.settings.pods.pause == AutoPause::BothOut {
            self.quiet(c, out);
        }
        if c.w.settings.pods.to_speakers {
            let there = |id: &String| c.w.sound.outputs.iter().any(|o| o.id == *id && o.address.is_none());
            let to = c.w.settings.pods.speakers.clone().filter(there).or_else(|| self.speakers.clone().filter(there)).or_else(|| c.w.sound.outputs.iter().find(|o| o.address.is_none()).map(|o| o.id.clone()));
            if let (Some(to), Some(a)) = (to, &mut self.away) {
                a.moved = true;
                out.push(Out::Cmd(Cmd::Sound(SoundCmd::Output(to))));
            }
        }
    }

    /// Pauses, or whatever the person wants instead.
    fn quiet(&mut self, c: &Ctx, out: &mut Vec<Out>) {
        let set = &c.w.settings;
        let Some(a) = &mut self.away else { return };
        // Nobody can turn anything down while the volume part only watches: then a pause is what comes closest.
        if set.pods.quieter_instead && c.w.loud.on {
            for p in c.w.programs() {
                // Not the voices of a call.
                if !a.lowered.contains(&p.key) && !set.sound.call_programs.iter().any(|x| x.eq_ignore_ascii_case(p.key.file())) {
                    a.lowered.push(p.key.clone());
                    out.push(Out::Cmd(Cmd::Loud(LoudCmd::Lower(p.key.clone(), Some(set.pods.quieter_by)))));
                }
            }
        } else {
            a.pause(c, base::media::BUD_OUT, out);
        }
        // Also while music plays beside it: that is paused, and the game would go on in the other ear.
        if set.pods.mute_games {
            for p in c.w.programs().filter(|p| p.game && !p.muted && !p.exempt) {
                if !a.muted.contains(&p.key) {
                    a.muted.push(p.key.clone());
                    out.push(Out::Cmd(Cmd::Loud(LoudCmd::MuteProgram(p.key.clone(), true))));
                }
            }
        }
    }

    /// Was the sound on this pair, or on any, until a moment ago?
    fn listened(&self, c: &Ctx, address: Option<u64>) -> bool {
        self.was_on.is_some_and(|(a, end)| address.is_none_or(|x| x == a) && end.is_none_or(|t| c.at() - t <= s(3)))
    }
    /// The absence of this pair. One of another pair is over with it: the sound was on these.
    fn absence(&mut self, c: &Ctx, address: u64, out: &mut Vec<Out>) -> &mut Away {
        if self.away.as_ref().is_some_and(|a| a.address != address) {
            self.let_go(out);
        }
        self.away.get_or_insert_with(|| Away::new(c, address))
    }
    /// The headphones left. This can come twice, from the output and from the connection.
    fn gone(&mut self, c: &Ctx, address: u64, out: &mut Vec<Out>) {
        let listened = self.listened(c, Some(address)) || c.w.on() == Some(address);
        if self.away.as_ref().is_some_and(|a| a.gone && a.address == address) {
            return;
        }
        if let Some(a) = self.away.as_mut().filter(|a| a.address == address) {
            a.gone = true;
            // Whoever goes on with the speakers wants to hear their game.
            Self::loud_again(a, out);
        }
        if listened && c.w.settings.pods.pause_on_disconnect {
            let a = self.absence(c, address, out);
            a.gone = true;
            a.pause(c, "the headphones are gone", out);
        }
    }
    /// We are about to send this pair away ourselves. `true` = players are being paused, so wait a moment.
    /// They count as gone when they are: a disconnect can also fail.
    pub fn leaving(&mut self, c: &Ctx, address: u64, out: &mut Vec<Out>) -> bool {
        let pause = c.w.on() == Some(address) && sounds(c.w) && c.w.settings.pods.pause_on_disconnect && !c.resting;
        if pause {
            self.absence(c, address, out).pause(c, "we disconnect", out);
        }
        pause
    }

    /// Goes on when they are back and the sound is there, too.
    fn settle(&mut self, c: &Ctx, out: &mut Vec<Out>) {
        let w = c.w;
        let there = |a: u64| w.on() == Some(a) && w.output_of(a).is_some();
        if let Some(a) = &mut self.away {
            let minutes = w.settings.pods.resume_minutes;
            if c.at() - a.since > s(minutes as u64 * 60) || minutes == 0 {
                a.paused = false;
            }
            if let Some(back) = a.back {
                if there(back) {
                    if a.paused {
                        self.started = Some(c.at());
                        out.push(Out::Cmd(Cmd::Media(MediaCmd::Resume)));
                    }
                    Self::loud_again(a, out);
                    // One bud is in and the other one still out: the next one that goes in finds nothing left to do.
                    self.away = None;
                } else if std::mem::take(&mut a.moved) {
                    if let Some(o) = w.output_of(back) {
                        out.push(Out::Cmd(Cmd::Sound(SoundCmd::Output(o.id.clone()))));
                    }
                }
            }
        }
        if let Some((a, until)) = self.play {
            if there(a) {
                self.play = None;
                self.started = Some(c.at());
                out.push(Out::Cmd(Cmd::Media(MediaCmd::Play)));
            } else if c.at() >= until {
                self.play = None;
            }
        }
    }
    fn loud_again(a: &mut Away, out: &mut Vec<Out>) {
        out.extend(a.lowered.drain(..).map(|k| Out::Cmd(Cmd::Loud(LoudCmd::Lower(k, None)))));
        out.extend(a.muted.drain(..).map(|k| Out::Cmd(Cmd::Loud(LoudCmd::MuteProgram(k, false)))));
    }
    /// Forgets everything, and leaves nothing muted.
    pub fn let_go(&mut self, out: &mut Vec<Out>) {
        if let Some(mut a) = self.away.take() {
            Self::loud_again(&mut a, out);
        }
        (self.unsure, self.play, self.fixing) = (None, None, None);
    }
}
