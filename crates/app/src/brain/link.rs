//! Connections nobody clicked for: taken out of the case, given back to the phone, left with the phone, moved to another device.
//! The rule behind all of it: never take them away from anybody. Only the state "connected to nothing" counts as free. Music and films
//! may also have them from a device that has been quiet for a while, if the person wants it so.
use super::{Ctx, In, Now, Times, s};
use base::{
    Event,
    hub::Show,
    loud::ProgramView,
    pods::{Doing, PodsEvent, Sure},
    say,
    settings::AutoConnect,
    sound::{Ended, SoundEvent},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant, SystemTime},
};

/// Free for this long. After a lost link "free" also shows for a few seconds before the phone takes them back.
const FREE: Duration = s(5);
/// And if that doesn't happen within this time, the moment is over.
const PATIENCE: Duration = s(40);
/// Pauses before the second and the third try.
const PAUSES: [Duration; 2] = [s(6), s(14)];
/// After the person disconnected by hand, nothing connects by itself for a minute.
const HANDS_OFF: Duration = s(60);
/// "Really plays": longer than any ping.
const REALLY: Duration = s(3);
/// Something else has them, but nothing sounds there for this long: then music here may have them.
const QUIET_THERE: Duration = s(10);
/// Whoever takes them back this soon wants them. Then music leaves them alone for an hour.
const TAKEN_BACK: Duration = s(60);
const ALONE: Duration = s(3600);
/// After so much silence it's a new film, and not the next song.
const NEW_START: Duration = s(60);
/// Right after signing in or waking up, Windows takes headphones that nobody asked for.
const EARLY: Duration = s(180);
/// This long the state byte is watched after such a connection.
const WATCH: Duration = s(20);

pub enum Want {
    Connect(u64),
    /// Pause first, if something plays on them.
    Disconnect(u64),
    /// The pause has happened.
    Go(Then),
    Show(Show),
}
/// What would make the music blare from the speakers if the players weren't quiet first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Then {
    Disconnect(u64),
    BluetoothOff,
}

/// Why we want to connect without being asked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reason {
    /// They came out of the case, or went into an ear.
    Person,
    /// Something really plays on this PC (`connect_on_play`).
    Sound,
}
struct Auto {
    address: u64,
    reason: Reason,
    /// Then the moment is over.
    until: Instant,
    tries: usize,
    /// Not before this moment.
    after: Instant,
    /// Asked, and no answer yet.
    asked: bool,
}

pub struct Link {
    off_by_hand: BTreeMap<u64, Instant>,
    /// Somebody wanted this pair here at that moment, or a wanted one was still there.
    wanted: BTreeMap<u64, Instant>,
    /// Connected by a click, a key or a script, and no answer yet. Only then a failure is worth a word.
    clicked: BTreeMap<u64, Instant>,
    /// Free without a break since then.
    free: BTreeMap<u64, Instant>,
    /// Nothing sounds on them since then, whoever has them.
    quiet_there: BTreeMap<u64, Instant>,
    auto: Option<Auto>,
    /// Something really plays since then, on another output than headphones. And when that was over the last time.
    sounds: Option<Instant>,
    silent: Instant,
    /// Fetched because something played here.
    fetched: Option<(u64, Instant)>,
    /// Not before this moment because of music: the other device wanted them back.
    alone: BTreeMap<u64, Instant>,
    /// This pair has had its chance, by a question or by a try. The next one comes when it's taken out or put in again.
    done: BTreeMap<u64, Instant>,
    /// Nothing sounds on this pair any more. The moment when it has been quiet for long enough.
    quiet: Option<(u64, Instant)>,
    /// They left by themselves then. Is a bud still in an ear?
    left: Option<(u64, Instant, SystemTime)>,
    told_moved: BTreeMap<u64, Instant>,
    /// The PC may have taken them: until when we watch whether they are busy elsewhere.
    suspect: Option<(u64, Instant)>,
    /// Signing in or waking up is over at this moment.
    early: Instant,
    seen: bool,
    /// The PC sleeps, or woke up only a moment ago: whatever ends now, nobody did it by hand.
    asleep: bool,
    woke: Option<Instant>,
    /// Pausing takes a moment, then this happens.
    soon: Option<(Then, Instant)>,
}

impl Link {
    pub fn new(now: Now, signed_in: Option<Duration>) -> Link {
        let early = signed_in.map_or(now.at, |d| now.at + EARLY.saturating_sub(d));
        Link {
            off_by_hand: BTreeMap::new(), wanted: BTreeMap::new(), clicked: BTreeMap::new(), free: BTreeMap::new(), quiet_there: BTreeMap::new(),
            auto: None, sounds: None, silent: now.at, fetched: None, alone: BTreeMap::new(), done: BTreeMap::new(),
            quiet: None, left: None, told_moved: BTreeMap::new(), suspect: None, early, seen: false, asleep: false, woke: None, soon: None,
        }
    }
    pub fn times(&self) -> Times {
        let mut t = vec![self.sounds.map(|t| t + REALLY), self.left.map(|l| l.1 + s(30)), self.suspect.map(|x| x.1), self.soon.map(|x| x.1), self.quiet.map(|q| q.1)];
        if let Some(a) = &self.auto {
            t.extend([Some(a.after), Some(a.until), self.free.get(&a.address).map(|t| *t + FREE), self.quiet_there.get(&a.address).map(|t| *t + QUIET_THERE)]);
        }
        t
    }

    /// The person wants it on or off.
    pub fn by_hand(&mut self, c: &Ctx, a: u64, on: bool) {
        self.auto = None;
        self.soon = None;
        self.suspect = None;
        self.left = None;
        self.fetched = None;
        self.alone.remove(&a);
        if on {
            self.off_by_hand.remove(&a);
            self.wanted.insert(a, c.at());
            self.clicked.insert(a, c.at());
        } else {
            self.off_by_hand.insert(a, c.at());
            self.wanted.remove(&a);
            self.clicked.remove(&a);
            self.done.insert(a, c.at());
        }
    }
    /// Players are being paused. They get a moment for it.
    pub fn soon(&mut self, c: &Ctx, what: Then) {
        self.soon = Some((what, c.at() + Duration::from_millis(400)));
    }
    /// The person has changed their mind within that moment.
    pub fn bluetooth_stays(&mut self) {
        self.soon.take_if(|x| x.0 == Then::BluetoothOff);
    }
    /// Did a click want this pair just now?
    pub fn was_clicked(&self, a: u64, at: Instant) -> bool {
        self.clicked.get(&a).is_some_and(|t| at - *t < s(90))
    }
    pub fn was_sent_away(&self, a: u64, at: Instant) -> bool {
        self.off_by_hand.get(&a).is_some_and(|t| at - *t < s(30))
    }
    /// Windows took them and we don't know yet whether they stay.
    pub fn suspicious(&self, a: u64) -> bool {
        self.suspect.is_some_and(|x| x.0 == a)
    }

    pub fn step(&mut self, c: &Ctx, i: &In) -> Vec<Want> {
        let (w, now) = (c.w, c.at());
        let mut want = vec![];
        for p in &w.pods.pairs {
            let free = p.doing == Doing::Free;
            for (map, on) in [(&mut self.free, free), (&mut self.quiet_there, free || p.doing == Doing::Idle)] {
                if on && p.sure > Sure::Several {
                    map.entry(p.address).or_insert(now);
                } else {
                    map.remove(&p.address);
                }
            }
        }
        for h in w.sound.headsets.iter().filter(|h| h.connected) {
            // A wanted connection stays wanted while it's there.
            if let Some(t) = self.wanted.get_mut(&h.address) {
                *t = now;
            }
        }
        // Already connected when we start, right after signing in: nobody can have asked for it.
        if !self.seen && !w.sound.headsets.is_empty() {
            self.seen = true;
            if let Some(h) = w.sound.headsets.iter().find(|h| h.connected) {
                self.taken_by_windows(c, h.address);
            }
        }
        match i {
            In::Event(Event::Pods(PodsEvent::TakenOut(a)), _) => {
                self.done.remove(a);
                self.consider(c, *a, Reason::Person);
            }
            In::Event(Event::Pods(PodsEvent::Ears { address, before, now: n }), _) => {
                let worn = |e: &base::pods::Ears| e.left == Some(true) || e.right == Some(true);
                // Out of the case and into the ear is one thing and not two.
                if worn(n) && !worn(before) && self.done.get(address).is_none_or(|t| now - *t > s(60)) {
                    self.done.remove(address);
                    // Whoever puts them in while the phone has them wants to hear the phone.
                    let free = w.pair(*address).is_some_and(|p| p.doing == Doing::Free);
                    if free && self.auto.as_ref().is_none_or(|a| a.address != *address) {
                        self.consider(c, *address, Reason::Person);
                    }
                }
            }
            In::Event(Event::Sound(SoundEvent::Connected { address, asked }), _) => {
                let ours = self.auto.as_ref().filter(|a| a.address == *address && a.asked).map(|a| a.reason);
                self.fetched = (ours == Some(Reason::Sound)).then_some((*address, now));
                let wanted = *asked || ours.is_some() || self.wanted.get(address).is_some_and(|t| now - *t < s(20));
                self.auto = None;
                self.left = None;
                self.quiet = None;
                if wanted {
                    self.wanted.insert(*address, now);
                } else {
                    self.taken_by_windows(c, *address);
                }
            }
            In::Event(Event::Sound(SoundEvent::ConnectFailed(address, _)), _) => {
                if let Some(a) = self.auto.as_mut().filter(|a| a.address == *address && a.asked) {
                    a.asked = false;
                    match PAUSES.get(a.tries - 1) {
                        Some(p) => (a.after, a.until) = (now + *p, now + *p + PATIENCE),
                        None => {
                            say!("rules", "three tries were enough");
                            self.auto = None;
                        }
                    }
                }
            }
            In::Event(Event::Sound(SoundEvent::Disconnected { address, asked }), _) => {
                let soon = self.fetched.take_if(|f| f.0 == *address).is_some_and(|f| now - f.1 < TAKEN_BACK);
                if soon && !asked && c.worn(*address) != Some(false) {
                    say!("rules", "fetched for music and taken back at once: music leaves them alone for an hour");
                    self.alone.insert(*address, now + ALONE);
                }
                if self.suspicious(*address) {
                    self.suspect = None;
                }
                if self.quiet.is_some_and(|q| q.0 == *address) {
                    self.quiet = None;
                }
            }
            In::Event(Event::Sound(SoundEvent::Ended { address, how }), _) => match how {
                Ended::Headset if !w.connected(*address) => self.left = Some((*address, now, c.now.wall - s(1))),
                // In Windows' own settings it's as good as with us. But the PC also ends connections when it goes to sleep.
                Ended::Windows if !self.asleep && self.woke.is_none_or(|t| now - t > s(20)) => {
                    self.off_by_hand.insert(*address, now);
                    self.done.insert(*address, now);
                }
                _ => {}
            },
            In::Sleep => (self.asleep, self.fetched) = (true, None),
            In::Wake => {
                self.early = now + EARLY;
                (self.left, self.quiet) = (None, None);
                (self.asleep, self.woke) = (false, Some(now));
            }
            // The players are quiet: now nothing can blare.
            In::Event(Event::Media(base::media::MediaEvent::PausedByUs(_)), _) => {
                if let Some(x) = &mut self.soon {
                    x.1 = now;
                }
            }
            _ => {}
        }

        if let Some((what, _)) = self.soon.take_if(|x| now >= x.1) {
            if !matches!(what, Then::Disconnect(a) if !w.connected(a)) {
                want.push(Want::Go(what));
            }
        }
        if c.resting {
            (self.auto, self.suspect, self.sounds) = (None, None, None);
            return want;
        }
        self.leave_with_phone(c, &mut want);
        self.has_moved(c, &mut want);
        self.really_plays(c);
        self.connect(c, &mut want);
        self.give_back(c, &mut want);
        want
    }

    // ── connect by itself (1.3, 1.4, 1.12) ──────────────────────────────────────────────────────────────────────────────────

    fn consider(&mut self, c: &Ctx, address: u64, reason: Reason) {
        let set = &c.w.settings.pods;
        let wanted = match reason {
            Reason::Person => set.connect != AutoConnect::Off,
            Reason::Sound => set.connect_on_play && self.alone.get(&address).is_none_or(|t| c.at() >= *t),
        };
        let hands = self.off_by_hand.get(&address).is_some_and(|t| c.at() - *t < HANDS_OFF);
        if wanted && !hands && !c.w.connected(address) && c.w.headset(address).is_some() && !c.w.settings.pair(address).ignore {
            // Nobody sits at a locked PC. It goes on when they are there again, if that isn't much later.
            let until = c.at() + if c.locked { s(120) } else { PATIENCE };
            // In the case they are always free. What counts is whether the phone takes them now that they are out.
            let after = c.at() + if reason == Reason::Person { FREE } else { Duration::ZERO };
            self.auto = Some(Auto { address, reason, until, tries: 0, after, asked: false });
        }
    }
    fn connect(&mut self, c: &Ctx, want: &mut Vec<Want>) {
        let (w, now) = (c.w, c.at());
        let Some(a) = &mut self.auto else { return };
        if a.asked {
            // The answer never came.
            if now >= a.until {
                self.auto = None;
            }
            return;
        }
        let address = a.address;
        let Some(p) = w.pair(address) else { return self.auto = None };
        let busy = matches!(p.doing, Doing::Playing | Doing::Call);
        if w.connected(address) || w.sound.busy.is_some() || busy || p.in_case || p.sure <= Sure::Several || now >= a.until {
            return self.auto = None;
        }
        if c.locked {
            return;
        }
        if a.reason == Reason::Sound && self.sounds.is_none() {
            // It has stopped before they came.
            return self.auto = None;
        }
        let ask = a.reason == Reason::Person && w.settings.pods.connect == AutoConnect::Ask;
        // Something else has them, quietly. Taking them could end a call that doesn't show, so only a click may do that, or music and films
        // when the person has switched that on.
        let held = p.doing == Doing::Idle;
        let calls = |p: &ProgramView| w.settings.sound.call_programs.iter().any(|x| x.eq_ignore_ascii_case(p.key.file()));
        let music = a.reason == Reason::Sound && (w.players() || w.programs().any(|p| !p.game && !calls(p)));
        if ask || held && !music {
            self.auto = None;
            self.done.insert(address, now);
            want.push(Want::Show(Show::AskConnect(address)));
            return;
        }
        if now < a.after {
            return;
        }
        // Another pair is in use on this PC: leave it alone.
        let other = w.sound.headsets.iter().any(|h| h.connected && h.address != address);
        // Without a proof, "the only one of its model" has to be close by, and alone.
        let sure = p.sure == Sure::Certain || w.pods.nearby <= 1 || p.signal.is_some_and(|s| s >= -60);
        if other || !sure {
            return self.auto = None;
        }
        let for_long = |map: &BTreeMap<u64, Instant>, least| map.get(&address).is_some_and(|t| now >= *t + least);
        if for_long(&self.free, FREE) || music && for_long(&self.quiet_there, QUIET_THERE) {
            a.asked = true;
            a.until = now + s(60);
            a.tries += 1;
            self.done.insert(address, now);
            self.wanted.insert(address, now);
            want.push(Want::Connect(address));
        }
    }
    /// Something plays on the speakers while they are in the ears (`connect_on_play`).
    fn really_plays(&mut self, c: &Ctx) {
        let w = c.w;
        if !w.settings.pods.connect_on_play || w.on().is_some() || w.programs().next().is_none() {
            if self.sounds.take().is_some() {
                self.silent = c.at();
            }
            return;
        }
        if self.sounds.is_none() && c.at() - self.silent >= NEW_START {
            // Whatever happened to them during the last one, this is a new one.
            self.done.retain(|_, t| c.at() - *t < HANDS_OFF);
        }
        let since = *self.sounds.get_or_insert(c.at());
        if c.at() < since + REALLY || self.auto.is_some() {
            return;
        }
        let worn = w.pods.pairs.iter().find(|p| p.sure > Sure::Several && c.worn(p.address) == Some(true) && !self.done.contains_key(&p.address)).map(|p| p.address);
        if let Some(a) = worn {
            self.consider(c, a, Reason::Sound);
        }
    }

    // ── give them back (1.5) ────────────────────────────────────────────────────────────────────────────────────────────────

    fn give_back(&mut self, c: &Ctx, want: &mut Vec<Want>) {
        let w = c.w;
        let there = w.settings.pods.give_back.and_then(|m| Some((w.sound.headsets.iter().find(|h| h.connected)?.address, m)));
        let Some((a, minutes)) = there else { return self.quiet = None };
        let used = w.on() == Some(a) && w.playing() || w.sound.in_call_quality.as_ref().is_some_and(|q| q.0 == a);
        if used {
            self.quiet = None;
        } else if self.quiet.is_none_or(|q| q.0 != a) {
            self.quiet = Some((a, c.at() + s(minutes.max(1) as u64 * 60)));
        } else if self.quiet.is_some_and(|q| c.at() >= q.1) {
            self.quiet = None;
            self.wanted.remove(&a);
            self.done.insert(a, c.at());
            say!("rules", "quiet for {minutes} minutes: the phone may have them");
            want.push(Want::Disconnect(a));
        }
    }

    // ── left with the phone, moved to the phone ─────────────────────────────────────────────────────────────────────────────

    fn taken_by_windows(&mut self, c: &Ctx, a: u64) {
        if c.w.settings.pods.leave_with_phone && c.at() < self.early {
            self.suspect = Some((a, c.at() + WATCH));
        }
    }
    fn leave_with_phone(&mut self, c: &Ctx, want: &mut Vec<Want>) {
        let Some((a, until)) = self.suspect else { return };
        let ours = c.w.on() == Some(a) && (c.w.playing() || c.w.media.awake);
        if c.at() >= until || ours || !c.w.connected(a) {
            // Whatever plays on them from now on may be us.
            self.suspect = None;
        } else if c.w.pair(a).is_some_and(|p| p.sure > Sure::Several && matches!(p.doing, Doing::Playing | Doing::Call)) {
            self.suspect = None;
            say!("rules", "Windows took the headphones while they were busy with another device: back to it");
            want.push(Want::Disconnect(a));
        }
    }
    fn has_moved(&mut self, c: &Ctx, want: &mut Vec<Want>) {
        let Some((a, since, wall)) = self.left else { return };
        if c.at() - since >= s(30) || c.w.connected(a) {
            return self.left = None;
        }
        // Heard after they left, in an ear, and something else has them.
        let moved = c.w.pair(a).is_some_and(|p| p.sure > Sure::Several && p.heard.is_some_and(|h| h > wall) && c.worn(a) == Some(true) && matches!(p.doing, Doing::Idle | Doing::Playing | Doing::Call));
        if moved {
            self.left = None;
            let often = self.told_moved.insert(a, c.at()).is_some_and(|t| c.at() - t < s(120));
            if !often {
                want.push(Want::Show(Show::Moved(a)));
            }
        }
    }
}
