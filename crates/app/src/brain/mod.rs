//! The rules that connect ears with players and cases with connections. No Windows in here: events and views go in, commands and
//! things to show come out, and the time is made up in tests.
//!
//! - [`ears`]: a bud comes out, the headphones are gone: pause, go on, mute a game, over to the speakers
//! - [`link`]: connecting by itself, giving them back, leaving them with the phone, "moved to another device"
//! - [`notes`]: what is worth a card or a note, how often, and which one wins
//! - [`rest`]: taking a rest, and the sleep timer
//! - [`feed`]: what one part has to know from another
mod ears;
mod feed;
mod link;
mod notes;
mod rest;
#[cfg(all(test, feature = "sound", feature = "media"))]
mod evenings;
#[cfg(test)]
mod tests;

use crate::{state::State, world::World};
use base::{
    Cmd, Event,
    hub::{AppCmd, Show},
    loud::ProgramKey,
    pods::{PairView, PodsEvent, Sure},
    settings::CallMode,
    sound::{SoundCmd, SoundEvent},
};
use link::{Then, Want};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub at: Instant,
    pub wall: SystemTime,
}
/// Where a wish came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    /// One of our windows. It shows by itself what happened.
    Window,
    Menu,
    /// The wheel or the middle button over the icon.
    Icon,
    Key,
    /// The command line.
    Line,
}
#[derive(Clone, Debug)]
pub enum In {
    /// `true` = a volume key or the mouse was in use at this moment.
    Event(Event, bool),
    /// The person wants this. What [`does`] says is done here, everything else is already on its way.
    Asked(Cmd, From),
    /// The person wants to see this.
    Show(Show),
    /// Worth a note when it's a good moment, for example a new version.
    Found(Show),
    Locked(bool),
    Sleep,
    Wake,
    /// Time is up, or the settings changed.
    Look,
    End,
}
/// The rules do these: they have to know what the person wants, and some of it needs more than one step. Everything else is already on
/// its way when they hear of it.
pub fn does(cmd: &Cmd) -> bool {
    use {AppCmd::*, SoundCmd::*};
    matches!(cmd, Cmd::App(ToggleHeadphones(_) | Rest(_) | Resume | SleepTimer(_)) | Cmd::Sound(Connect(_) | Disconnect(_) | Bluetooth(_)))
}
/// Is now a bad moment for this? A game or a film fills the screen, or "do not disturb" is on. The rule is `face::cards::quiet`.
pub type Bad<'a> = &'a dyn Fn(&Show, bool) -> bool;
#[derive(Clone, Debug)]
pub enum Out {
    Cmd(Cmd),
    /// `true` = the person asked for it a moment ago, so it's also shown over a game.
    Show(Show, bool),
    /// The person's own offset for a program.
    Offset(ProgramKey, String, f32),
    Rest(Option<SystemTime>),
    SleepAt(Option<SystemTime>),
    /// The person's switch for the headphones' microphone, because Windows says it's different.
    CallMode(CallMode),
    /// This pair is the one from last time now.
    Pair(u64),
}

/// What every rule may look at.
struct Ctx<'a> {
    now: Now,
    w: &'a World,
    /// Asked only when there is something to show.
    bad: Bad<'a>,
    resting: bool,
    locked: bool,
}
impl Ctx<'_> {
    fn at(&self) -> Instant {
        self.now.at
    }
    /// Surely the person's own pair. While it's connected, "the only one of its model nearby" is enough.
    fn ours(&self, address: u64) -> bool {
        !self.w.settings.pair(address).ignore && self.w.pair(address).is_some_and(|p| p.sure == Sure::Certain || p.sure == Sure::Likely && self.w.connected(address))
    }
    /// In an ear. `None` = nobody knows, for example because these headphones don't say.
    fn worn(&self, address: u64) -> Option<bool> {
        let e = self.w.pair(address)?.ears;
        match (e.left, e.right) {
            (None, None) => None,
            (l, r) => Some(l == Some(true) || r == Some(true)),
        }
    }
}

/// A part may report something a moment before its view says so. What the event tells is newer.
fn with_news(w: &World, i: &In) -> World {
    let mut w = w.clone();
    let In::Event(Event::Pods(e), _) = i else { return w };
    let (address, change): (u64, &dyn Fn(&mut PairView)) = match e {
        PodsEvent::Ears { address, now, .. } => (*address, &|p| p.ears = *now),
        PodsEvent::TakenOut(a) => (*a, &|p| p.in_case = false),
        PodsEvent::CaseOpened(a) => (*a, &|p| p.lid_open = Some(true)),
        PodsEvent::CaseClosed(a) => (*a, &|p| p.lid_open = Some(false)),
        _ => return w,
    };
    if let Some(p) = std::sync::Arc::make_mut(&mut w.pods).pairs.iter_mut().find(|p| p.address == address) {
        change(p);
    }
    w
}

const fn s(n: u64) -> Duration {
    Duration::from_secs(n)
}
/// The moments at which a rule wants to look again.
type Times = Vec<Option<Instant>>;

pub struct Brain {
    ears: ears::Ears,
    link: link::Link,
    notes: notes::Notes,
    rest: rest::Rest,
    feed: feed::Feed,
    locked: bool,
    last: Instant,
}
impl Brain {
    /// `signed_in` = how long ago the person signed in to Windows.
    pub fn new(now: Now, state: &State, signed_in: Option<Duration>) -> Brain {
        Brain { ears: Default::default(), link: link::Link::new(now, signed_in), notes: Default::default(), rest: rest::Rest::new(now, state), feed: Default::default(), locked: false, last: now.at }
    }
    /// When it wants to look again although nothing happened. Never while everything is quiet.
    /// A moment that was there at the last look is done with, whatever the rule made of it. So this can't turn into a busy loop.
    pub fn next(&self) -> Option<Instant> {
        [self.ears.times(), self.link.times(), self.notes.times(), self.rest.times(), self.feed.times()].into_iter().flatten().flatten().filter(|t| *t > self.last).min()
    }
    pub fn step(&mut self, now: Now, w: &World, i: In, bad: Bad) -> Vec<Out> {
        let w = &with_news(w, &i);
        let mut out = vec![];
        self.last = now.at;
        if let In::Locked(l) = i {
            self.locked = l;
        }
        let c = Ctx { now, w, bad, resting: self.rest.on(), locked: self.locked };
        if self.rest.step(&c, &i, &mut out) {
            // A rest means everything: nothing stays muted or paused because of us.
            self.ears.let_go(&mut out);
        }
        let c = Ctx { resting: self.rest.on(), ..c };

        match &i {
            In::Event(Event::Sound(SoundEvent::Connected { address, .. }), _) => out.push(Out::Pair(*address)),
            In::Event(Event::Loud(base::loud::LoudEvent::Offset(k, name, by)), _) => out.push(Out::Offset(k.clone(), name.clone(), *by)),
            In::Asked(Cmd::App(AppCmd::ToggleHeadphones(a)), _) => {
                let going = matches!(w.sound.busy, Some(base::sound::Busy::Connecting { address, .. }) if address == *a);
                self.wish(&c, *a, !(w.connected(*a) || going), &mut out);
            }
            In::Asked(Cmd::Sound(SoundCmd::Connect(a)), _) => self.wish(&c, *a, true, &mut out),
            In::Asked(Cmd::Sound(SoundCmd::Disconnect(a)), _) => self.wish(&c, *a, false, &mut out),
            In::Asked(Cmd::Sound(SoundCmd::Bluetooth(on)), _) => {
                self.link.bluetooth_stays();
                if !on && w.on().is_some_and(|a| self.ears.leaving(&c, a, &mut out)) {
                    self.link.soon(&c, Then::BluetoothOff);
                } else {
                    out.push(Out::Cmd(Cmd::Sound(SoundCmd::Bluetooth(*on))));
                }
            }
            _ => {}
        }
        for want in self.link.step(&c, &i) {
            match want {
                Want::Connect(a) => out.push(Out::Cmd(Cmd::Sound(SoundCmd::Connect(a)))),
                Want::Disconnect(a) => self.disconnect(&c, a, &mut out),
                Want::Go(Then::Disconnect(a)) => out.push(Out::Cmd(Cmd::Sound(SoundCmd::Disconnect(a)))),
                Want::Go(Then::BluetoothOff) => out.push(Out::Cmd(Cmd::Sound(SoundCmd::Bluetooth(false)))),
                Want::Show(s) => self.notes.want(&c, s, false, &mut out),
            }
        }
        self.ears.step(&c, &i, &mut out);
        self.notes.step(&c, &i, &self.link, &mut out);
        self.feed.step(&c, &i, &mut out);
        out
    }
    /// The person says connect or disconnect.
    fn wish(&mut self, c: &Ctx, a: u64, on: bool, out: &mut Vec<Out>) {
        self.link.by_hand(c, a, on);
        if on {
            out.push(Out::Cmd(Cmd::Sound(SoundCmd::Connect(a))));
        } else {
            self.disconnect(c, a, out);
        }
    }
    /// Players first, so that nothing blares from the speakers. The connection follows when they are quiet.
    fn disconnect(&mut self, c: &Ctx, a: u64, out: &mut Vec<Out>) {
        if self.ears.leaving(c, a, out) {
            self.link.soon(c, Then::Disconnect(a));
        } else {
            out.push(Out::Cmd(Cmd::Sound(SoundCmd::Disconnect(a))));
        }
    }
}
