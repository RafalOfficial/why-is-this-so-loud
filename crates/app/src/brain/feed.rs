//! What one part has to know from another. Sent when it changes, never twice.
use super::{Ctx, In, Out, Times, s};
use base::{Cmd, Event, loud::LoudCmd, media::*, pods::*, sound::*};
use std::{collections::BTreeMap, time::Instant};

/// After this many quiet minutes the headphones may fall asleep, also when the person wants them kept awake:
/// the open stream would keep the phone from getting them.
const AWAKE: u64 = 10 * 60;

#[derive(Default)]
pub struct Feed {
    headsets: Vec<Headset>,
    plays: Option<u64>,
    awake: Option<String>,
    loudness: Option<f32>,
    heard: BTreeMap<u64, (Option<u8>, Option<i16>)>,
    /// The last moment something sounded on the headphones, or they came.
    sound: Option<(u64, Instant)>,
}

impl Feed {
    pub fn times(&self) -> Times {
        vec![self.awake.as_ref().and(self.sound).map(|(_, t)| t + s(AWAKE))]
    }
    pub fn step(&mut self, c: &Ctx, i: &In, out: &mut Vec<Out>) {
        let w = c.w;
        if let In::Event(Event::Media(MediaEvent::Title { app, who, song }), _) = i {
            out.push(Out::Cmd(Cmd::Loud(LoudCmd::Title { app: app.clone(), who: *who, song: *song })));
        }
        if self.headsets != w.sound.headsets {
            self.headsets = w.sound.headsets.clone();
            out.push(Out::Cmd(Cmd::Pods(PodsCmd::Headsets(self.headsets.clone()))));
        }
        // A target that nobody has filled in is 0: at that loudness our own clip would be the blast.
        let own = w.loud.output.as_ref().map(|o| o.target).filter(|t| (-60.0..=-10.0).contains(t)).unwrap_or(w.settings.loud.target);
        if self.loudness != Some(own) {
            self.loudness = Some(own);
            out.push(Out::Cmd(Cmd::Media(MediaCmd::OwnLoudness(own))));
        }

        // The silent stream counts, too: for the headphones it's a sound like any other.
        let on = w.on();
        let plays = on.filter(|_| w.playing() || w.media.awake);
        if plays != self.plays {
            if let Some(address) = self.plays {
                out.push(Out::Cmd(Cmd::Pods(PodsCmd::WePlay { address, playing: false })));
            }
            if let Some(address) = plays {
                out.push(Out::Cmd(Cmd::Pods(PodsCmd::WePlay { address, playing: true })));
            }
            self.plays = plays;
        }

        match on {
            Some(a) if w.playing() || self.sound.is_none_or(|(b, _)| a != b) => self.sound = Some((a, c.at())),
            None => self.sound = None,
            _ => {}
        }
        let recent = self.sound.is_some_and(|(_, t)| c.at() < t + s(AWAKE));
        let worn = |a: u64| c.worn(a) != Some(false);
        let awake = on.filter(|a| w.settings.pods.keep_awake && !c.resting && recent && worn(*a)).and_then(|a| w.output_of(a)).map(|o| o.id.clone());
        if awake != self.awake {
            self.awake = awake.clone();
            out.push(Out::Cmd(Cmd::Media(MediaCmd::KeepAwake(awake))));
        }

        for p in w.pods.pairs.iter().filter(|p| p.sure > Sure::Several) {
            let now = (p.lowest(), p.signal);
            if self.heard.insert(p.address, now) != Some(now) {
                out.push(Out::Cmd(Cmd::Sound(SoundCmd::Heard { address: p.address, battery: now.0, signal: now.1 })));
            }
        }
    }
}
