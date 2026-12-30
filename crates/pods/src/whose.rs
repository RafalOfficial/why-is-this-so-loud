//! Whose AirPods are these? The adverts carry no name, and every bud takes a new random address about every quarter of an hour,
//! so that nobody can follow them. This file follows them anyway, over their address changes, and says how sure it is.
//!
//! 1. Messages become *sources*: one source is one pair, even when both of its buds talk at the same time.
//! 2. A source is matched with the pairs that Windows knows. What decides, strongest first: the person's own keys; a state byte that
//!    followed this PC connecting or playing; the only pair of its model that is close enough.
//! 3. Whatever isn't clear is said ([`Sure::Several`]) and leads to nothing. A stranger's pair must never be taken for the person's.
use crate::advert::{Advert, about, links, sounding};
use base::pods::Sure;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Time since 1970, but it only ever goes forward.
pub type Time = Duration;
const fn s(n: u64) -> Time {
    Duration::from_secs(n)
}

/// A bud that is on air is heard about once a second, now and then only after 5 s.
const ALIVE: Time = s(6);
/// Silent this long, and somebody else goes on with the same values: it has a new address.
const QUIET: Time = s(3);
/// After this the new one could be anybody.
const FOLLOW: Time = s(30);
const FORGET: Time = s(120);
/// Others count for this long after their last message.
const RIVAL: Time = s(15);
/// Where strangers with the same model have just been, a newcomer isn't simply taken for the person's pair.
const CROWD: Time = s(600);
/// Within this time the state byte follows when this PC connects or plays.
const FOLLOWS: Time = s(8);
/// The AirPods can be quicker than Windows and the app. A change so shortly before counts, too.
const EARLIER: Time = s(6);
const SETTLED: Time = s(8);
/// Two buds that both lead, talking within this time of each other.
const AT_ONCE: Time = s(2);
/// When others show up this soon after a guess, the guess was only who happened to be heard first.
const COIN: Time = s(10);
const DAY: Time = s(86_400);

/// One bud, as long as it keeps its address.
#[derive(Clone, Debug)]
struct Voice {
    sender: u64,
    last: Time,
    advert: Advert,
}

#[derive(Clone, Copy, Debug)]
struct Proof {
    pair: u64,
    hits: u8,
    misses: u8,
    missed: Time,
}

/// Levels in percent, each with the time when it was heard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Levels {
    pub left: Option<(u8, Time)>,
    pub right: Option<(u8, Time)>,
    pub case: Option<(u8, Time)>,
}

/// One pair on air, the person's or a stranger's.
#[derive(Clone, Debug)]
struct Source {
    id: u32,
    model: u16,
    colour: u8,
    voices: Vec<Voice>,
    /// The voice before the last address change. If it talks again, the change was none.
    before: Option<Voice>,
    /// Messages of two leading buds at once. One pair has only one.
    clash: u32,
    first: Time,
    last: Time,
    heard: u32,
    signal: f32,
    levels: Levels,
    /// The state byte, the one before it, and when it changed.
    state: u8,
    was: Option<(u8, Time)>,
    /// Messages in a row that say "connected to nothing", and when it last said something else.
    free: u32,
    linked: Option<Time>,
    keyed: Option<u64>,
    /// Pairs whose key says no.
    refused: Vec<u64>,
    /// It looks much more like a neighbour's pair than like these.
    theirs: Vec<u64>,
    proof: Vec<Proof>,
}

/// Somebody else's pair that was on air here before. Only in memory, and forgotten after a day.
#[derive(Clone, Copy, Debug)]
struct Neighbour {
    model: u16,
    colour: u8,
    levels: Levels,
    shut: bool,
    signal: f32,
    last: Time,
}

/// A pair that is set up on this PC.
#[derive(Clone, Debug)]
struct Own {
    address: u64,
    model: u16,
    connected: bool,
    linked: Option<Time>,
    source: Option<u32>,
    /// Since when this source, what was known before, and did it fit well.
    since: Time,
    before: Memory,
    fitted: bool,
    /// Sources that were around then and can't be this pair.
    others: Vec<u32>,
    /// The guess was taken back, see [`Crowd::taken_back`].
    undone: bool,
    certain: bool,
    sure: Sure,
    memory: Memory,
}

/// What is worth keeping over a restart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub levels: Levels,
    /// How strong it usually is at this PC.
    pub signal: Option<f32>,
    /// It was last heard with everything in the case. Then it can't suddenly be worn: we would have heard the case open.
    pub shut: bool,
    /// It has been seen to tell that this PC is connected. Then a source that says "connected to nothing" is somebody else's.
    pub tells: bool,
    /// It has been seen to follow our own playing. Then a source that doesn't is somebody else's.
    pub follows: bool,
    /// The key fitted once, so it's the right one, and from then on only the key decides.
    pub key_works: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Want {
    Linked(bool),
    Playing(bool),
}
/// This PC did something that the right pair has to tell within seconds.
#[derive(Clone, Debug)]
struct Test {
    pair: u64,
    at: Time,
    want: Want,
    /// Source, its state byte before, messages since, already followed.
    watched: Vec<(u32, u8, u32, bool)>,
}
impl Want {
    /// The state byte before and now.
    fn done(self, before: u8, now: u8) -> bool {
        match self {
            Want::Linked(true) => links(now) > links(before),
            Want::Linked(false) => links(now) < links(before),
            Want::Playing(true) => sounding(now) && !sounding(before),
            Want::Playing(false) => !sounding(now) && sounding(before),
        }
    }
}

/// A pair's key, asked about an address: `None` = no key.
pub type Ask<'a> = &'a dyn Fn(u64, u64) -> Option<bool>;

#[derive(Debug)]
pub struct Crowd {
    /// Weakest signal that counts.
    pub nearest: i16,
    sources: Vec<Source>,
    own: Vec<Own>,
    tests: Vec<Test>,
    /// When a stranger's pair of a model was last around.
    strangers: Vec<(u16, Time)>,
    neighbours: Vec<Neighbour>,
    next: u32,
}

/// Both say the same about where the buds are.
fn same_places(a: &Advert, b: &Advert) -> bool {
    let ear = |x: Option<bool>, y: Option<bool>| x.is_none() || y.is_none() || x == y;
    [(a.left, b.left), (a.right, b.right)].iter().all(|(x, y)| x.in_case == y.in_case && ear(x.in_ear, y.in_ear))
}
fn close(a: Option<(u8, Time)>, b: Option<(u8, Time)>, by: u8) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.0.abs_diff(b.0) <= by,
        _ => true,
    }
}
impl Levels {
    /// One step of ten is normal: the two buds don't always know the same about each other.
    fn like(&self, o: &Levels) -> bool {
        close(self.left, o.left, 10) && close(self.right, o.right, 10) && close(self.case, o.case, 10)
    }
    fn some(&self) -> bool {
        self.left.is_some() || self.right.is_some()
    }
    /// Could these have become `now` in the time between? A bud loses at most 1 % a minute and gains 4 % (5 minutes in the case are an
    /// hour of music). After an hour nearly everything is possible, so this only helps for a while.
    fn could_become(&self, now: &Levels) -> bool {
        let ok = |a: Option<(u8, Time)>, b: Option<(u8, Time)>, down: f32, up: f32| {
            let (Some(a), Some(b)) = (a, b) else { return true };
            let minutes = b.1.saturating_sub(a.1).as_secs_f32() / 60.0;
            let d = b.0 as f32 - a.0 as f32;
            d >= -(10.0 + down * minutes) && d <= 10.0 + up * minutes
        };
        ok(self.left, now.left, 1.0, 4.0) && ok(self.right, now.right, 1.0, 4.0) && ok(self.case, now.case, 2.0, 2.0)
    }
}

impl Levels {
    /// How badly the values of a newcomer fit what was known of a pair, 0 = as expected, in points of percent and dB.
    /// In the case the buds only gain, and the case pays about half of it. Outside they lose, or they went into the case later.
    fn unlike(&self, shut: bool, signal: Option<f32>, x: &Source) -> f32 {
        let outside = |v: f32, low: f32, high: f32| (low - v).max(v - high).max(0.0);
        let minutes = |a: Time, b: Time| b.saturating_sub(a).as_secs_f32() / 60.0;
        let (mut bad, mut gained) = (0.0, 0.0);
        let empty = self.case.is_some_and(|c| c.0 <= 10);
        for (was, is) in [(self.left, x.levels.left), (self.right, x.levels.right)] {
            let (Some(was), Some(is)) = (was, is) else { continue };
            let (m, a, b) = (minutes(was.1, is.1), was.0 as f32, is.0 as f32);
            let (low, high) = if shut {
                // Apple's careful charging can stop at 80 %.
                (if empty { a } else { (a + 0.7 * m).min(80.0).max(a) }, a + 4.0 * m)
            } else {
                (a - m, a + 4.0 * (m - 5.0).max(0.0))
            };
            bad += outside(b, low - 10.0, high + 10.0);
            gained += (b - a).max(0.0);
        }
        if let (Some(was), Some(is)) = (self.case, x.levels.case) {
            let (m, a) = (minutes(was.1, is.1), was.0 as f32);
            let used = gained / 2.0 + if shut { 0.0 } else { 0.5 * m };
            bad += outside(is.0 as f32, a - used - 10.0, a + 2.0 * m + 10.0);
        }
        bad + signal.map(|s| ((x.signal - s).abs() - 6.0).max(0.0)).unwrap_or(0.0)
    }
}
impl Neighbour {
    fn unlike(&self, x: &Source) -> f32 {
        self.levels.unlike(self.shut, Some(self.signal), x)
    }
    fn is_like(&self, x: &Source) -> bool {
        self.model == x.model && self.colour == x.colour && self.unlike(x) <= 15.0
    }
}

impl Source {
    fn newest(&self) -> &Voice {
        self.voices.iter().max_by_key(|v| v.last).expect("a source has a voice")
    }
    fn links(&self) -> u8 {
        links(self.state)
    }
    fn proof(&self, pair: u64) -> (u8, u8) {
        self.proof.iter().find(|p| p.pair == pair).map(|p| (p.hits, p.misses)).unwrap_or((0, 0))
    }
    fn prove(&mut self, now: Time, pair: u64, hit: bool) {
        if !self.proof.iter().any(|p| p.pair == pair) {
            self.proof.push(Proof { pair, hits: 0, misses: 0, missed: now });
        }
        for p in self.proof.iter_mut().filter(|p| p.pair == pair) {
            if hit {
                // Not without end: after an address change the wrong one must not live on old merits.
                p.hits = (p.hits + 1).min(4);
            } else {
                (p.misses, p.missed) = (p.misses.saturating_add(1), now);
            }
        }
    }
    fn same_make(&self, o: &Source) -> bool {
        // A key that says yes to one and no to the other settles it.
        let apart = |x: &Source, y: &Source| x.keyed.is_some_and(|k| y.refused.contains(&k));
        self.id != o.id && self.model == o.model && self.colour == o.colour && !apart(self, o) && !apart(o, self)
    }
    /// Only the bud in the case has been heard, while the other one is out. Then that one leads, and it should turn up within seconds.
    /// With both inside, one of them can speak for both (older models).
    fn half(&self, now: Time) -> bool {
        self.voices.iter().all(|v| v.advert.second && !v.advert.all_in_case()) && now.saturating_sub(self.first) < ALIVE
    }
    /// The two buds of one pair, both talking: one leads and the other doesn't, they agree who leads, and on the batteries.
    /// Two people's pairs can't look like that, because each of them has its own leading bud.
    fn other_bud(&self, o: &Source, now: Time) -> bool {
        let (a, b) = (self.newest(), o.newest());
        // A bud has one address at a time.
        let free = |x: &Source, left: bool| !x.voices.iter().any(|v| v.advert.from_left == left && now.saturating_sub(v.last) < QUIET);
        self.same_make(o)
            && free(self, b.advert.from_left)
            && free(o, a.advert.from_left)
            && now.saturating_sub(a.last) <= ALIVE
            && now.saturating_sub(b.last) <= ALIVE
            && a.advert.from_left != b.advert.from_left
            && a.advert.second != b.advert.second
            && (self.signal - o.signal).abs() <= 20.0
            && self.levels.like(&o.levels)
    }
    /// Heard often enough, and this one silent long enough, to say that `o` is its new address.
    fn time_for(&self, o: &Source, now: Time) -> bool {
        let silent = now.saturating_sub(self.last);
        silent >= QUIET && (o.heard >= 3 || silent >= 2 * QUIET)
    }
    /// `o` could be this pair with a new address: it began after this one's last message, and goes on where this one ended.
    fn could_go_on_as(&self, o: &Source) -> bool {
        let (a, b) = (&self.newest().advert, &o.newest().advert);
        let gap = o.first.saturating_sub(self.last);
        // Buds that changed their place in the meantime.
        let moved = (a.left.in_case != b.left.in_case) as u32 + (a.right.in_case != b.right.in_case) as u32;
        self.same_make(o)
            && o.first + Duration::from_millis(300) >= self.last
            && gap <= FOLLOW
            && self.jump(o) <= 12.0
            && self.levels.like(&o.levels)
            // Each bud has its own counter.
            && (moved > 0 || a.from_left != b.from_left || a.lid_count == b.lid_count)
            && (moved <= 1 || gap >= QUIET)
            && (self.links() == 0 || o.links() > 0 || gap >= QUIET)
    }
    /// How much the strength changed, in dB. Nobody walks across the room in a few seconds: of 3,114 real messages only 0.5 % would have
    /// been more than 12 dB off. But when the other bud takes over, the head is suddenly in between.
    fn jump(&self, o: &Source) -> f32 {
        let head = if self.newest().advert.from_left == o.newest().advert.from_left { 0.0 } else { 8.0 };
        ((self.signal - o.signal).abs() - head).max(0.0)
    }
    /// How much is different, in points. An address change alone changes nothing but the encrypted end.
    fn changed(&self, o: &Source) -> f32 {
        let (a, b) = (Advert { sealed: None, ..self.newest().advert.clone() }, Advert { sealed: None, ..o.newest().advert.clone() });
        let step = |x: Option<(u8, Time)>, y: Option<(u8, Time)>| if close(x, y, 0) { 0.0 } else { 5.0 };
        self.jump(o)
            + step(self.levels.left, o.levels.left)
            + step(self.levels.right, o.levels.right)
            + step(self.levels.case, o.levels.case)
            + if self.state == o.state { 0.0 } else { 5.0 }
            + if a == b { 0.0 } else { 5.0 }
    }
    fn take_over(&mut self, o: Source) {
        let leading = |x: &Source| x.voices.iter().any(|v| !v.advert.second);
        // What the second bud says about playing can be old.
        if leading(&o) || !leading(self) {
            (self.state, self.was) = (o.state, o.was.or(self.was));
            (self.free, self.linked) = (o.free, o.linked.or(self.linked));
        }
        for n in o.voices {
            if let Some(i) = self.voices.iter().position(|v| v.advert.from_left == n.advert.from_left) {
                self.before = Some(self.voices.remove(i));
            }
            self.voices.push(n);
        }
        self.last = self.last.max(o.last);
        self.heard += o.heard;
        self.signal = o.signal;
        self.levels = Levels { left: o.levels.left.or(self.levels.left), right: o.levels.right.or(self.levels.right), case: o.levels.case.or(self.levels.case) };
        self.keyed = self.keyed.or(o.keyed);
        self.refused.extend(o.refused);
        for p in o.proof {
            match self.proof.iter_mut().find(|q| q.pair == p.pair) {
                Some(q) => (q.hits, q.misses, q.missed) = ((q.hits + p.hits).min(4), q.misses.saturating_add(p.misses), q.missed.max(p.missed)),
                None => self.proof.push(p),
            }
        }
    }
}

impl Crowd {
    pub fn new(nearest: i16) -> Crowd {
        Crowd { nearest, sources: vec![], own: vec![], tests: vec![], strangers: vec![], neighbours: vec![], next: 1 }
    }

    /// Windows says which pairs exist: address, model number, connected to this PC. `memory` is asked once for every new one.
    pub fn pairs(&mut self, now: Time, list: &[(u64, u16, bool)], memory: impl Fn(u64) -> Memory) {
        self.own.retain(|o| list.iter().any(|l| (l.0, l.1) == (o.address, o.model)));
        for &(address, model, connected) in list {
            match self.own.iter_mut().find(|o| o.address == address) {
                None => self.own.push(Own {
                    address,
                    model,
                    connected,
                    linked: connected.then_some(now),
                    source: None,
                    since: now,
                    before: Memory::default(),
                    fitted: false,
                    others: vec![],
                    undone: false,
                    certain: false,
                    sure: Sure::No,
                    memory: memory(address),
                }),
                Some(o) if o.connected != connected => {
                    (o.connected, o.linked) = (connected, Some(now));
                    self.watch(now, address, Want::Linked(connected));
                }
                _ => {}
            }
        }
        self.judge(now);
    }
    /// This PC started or stopped playing to this pair.
    pub fn we_play(&mut self, now: Time, address: u64, playing: bool) {
        self.watch(now, address, Want::Playing(playing));
    }
    fn watch(&mut self, now: Time, pair: u64, want: Want) {
        let Some(model) = self.own.iter().find(|o| o.address == pair).map(|o| o.model) else { return };
        // Start, stop, start within seconds tells nothing about the earlier ones.
        self.tests.retain(|t| t.pair != pair || std::mem::discriminant(&t.want) != std::mem::discriminant(&want));
        let mut watched = vec![];
        for x in self.sources.iter_mut().filter(|x| x.model == model && now.saturating_sub(x.last) <= ALIVE) {
            let before = x.was.filter(|w| now.saturating_sub(w.1) <= EARLIER).map(|w| w.0).unwrap_or(x.state);
            let done = want.done(before, x.state);
            if done {
                x.prove(now, pair, true);
            }
            watched.push((x.id, before, 0, done));
        }
        self.tests.push(Test { pair, at: now, want, watched });
    }

    /// A message. Gives the address of the pair it belongs to, if it belongs to one of the person's.
    pub fn hear(&mut self, now: Time, sender: u64, signal: i16, a: &Advert, ask: Ask) -> Option<u64> {
        let id = match self.sources.iter().position(|x| x.voices.iter().any(|v| v.sender == sender)) {
            Some(i) => self.sources[i].id,
            None => self.newcomer(now, sender, signal, a, ask),
        };
        let x = self.sources.iter_mut().find(|x| x.id == id)?;
        x.voices.retain(|v| v.sender == sender || v.advert.from_left != a.from_left);
        if let Some(v) = x.voices.iter_mut().find(|v| v.sender == sender) {
            (v.last, v.advert) = (now, a.clone());
        }
        if let Some(o) = x.voices.iter().find(|v| v.sender != sender) {
            let both_lead = o.advert.second == a.second && now.saturating_sub(o.last) <= AT_ONCE;
            x.clash = if both_lead { x.clash + 1 } else { 0 };
        }
        if x.clash >= 3 && x.keyed.is_none() {
            self.split(now, id);
        }
        let x = self.sources.iter_mut().find(|x| x.voices.iter().any(|v| v.sender == sender))?;
        let id = x.id;
        (x.last, x.heard) = (now, x.heard + 1);
        x.signal += (signal as f32 - x.signal) * 0.25;
        // When both talk, the leading one knows best what they are doing. The other one can be late.
        let leads = !a.second || !x.voices.iter().any(|v| !v.advert.second && now.saturating_sub(v.last) <= ALIVE);
        if leads {
            if x.state != a.state {
                x.was = Some((std::mem::replace(&mut x.state, a.state), now));
            }
            (x.free, x.linked) = if links(a.state) == 0 { (x.free + 1, x.linked) } else { (0, Some(now)) };
        }
        for (to, level) in [(&mut x.levels.left, a.left.level.or(a.whole)), (&mut x.levels.right, a.right.level), (&mut x.levels.case, a.case)] {
            if let Some(l) = level {
                *to = Some((l.0, now));
            }
        }
        if leads {
            self.followed(now, id, a.state);
        }
        self.tick(now);
        // It may have become part of another one just now.
        let x = self.sources.iter().find(|x| x.voices.iter().any(|v| v.sender == sender))?;
        self.own.iter().find(|o| o.source == Some(x.id)).map(|o| o.address)
    }

    fn newcomer(&mut self, now: Time, sender: u64, signal: i16, a: &Advert, ask: Ask) -> u32 {
        let id = self.next;
        self.next += 1;
        let voice = Voice { sender, last: now, advert: a.clone() };
        // An address that we thought was given up talks again: whoever we took for its successor is somebody else.
        if let Some(x) = self.sources.iter_mut().find(|x| x.keyed.is_none() && x.before.as_ref().is_some_and(|b| b.sender == sender && now.saturating_sub(b.last) <= FORGET)) {
            let keep = x.id;
            // The successor is the voice that came last.
            self.split(now, keep);
            if let Some(x) = self.sources.iter_mut().find(|x| x.id == keep) {
                x.voices.retain(|v| v.advert.from_left != a.from_left);
                x.voices.push(voice);
            }
            return keep;
        }
        let answers: Vec<(u64, bool)> = self.own.iter().filter(|o| o.model == a.model).filter_map(|o| ask(o.address, sender).map(|y| (o.address, y))).collect();
        self.sources.push(Source {
            id,
            model: a.model,
            colour: a.colour,
            voices: vec![voice],
            before: None,
            clash: 0,
            first: now,
            last: now,
            heard: 0,
            signal: signal as f32,
            levels: Levels::default(),
            state: a.state,
            was: None,
            free: 0,
            linked: None,
            keyed: answers.iter().find(|x| x.1).map(|x| x.0),
            theirs: vec![],
            refused: answers.iter().filter(|x| !x.1).map(|x| x.0).collect(),
            proof: vec![],
        });
        id
    }

    /// The voice that joined last isn't one of this pair.
    fn split(&mut self, now: Time, id: u32) {
        let next = self.next;
        let Some(x) = self.sources.iter_mut().find(|x| x.id == id) else { return };
        let Some(v) = x.voices.pop() else { return };
        let mut other = x.clone();
        (x.before, x.clash) = (None, 0);
        (other.id, other.voices, other.before, other.clash, other.proof, other.keyed) = (next, vec![v], None, 0, vec![], None);
        let model = x.model;
        self.next += 1;
        self.sources.push(other);
        self.stranger(now, model);
    }

    /// Windows hasn't heard this address for a minute.
    pub fn gone(&mut self, now: Time, sender: u64) {
        for x in &mut self.sources {
            if x.voices.len() > 1 {
                x.voices.retain(|v| v.sender != sender || now.saturating_sub(v.last) <= FOLLOW);
            }
        }
    }

    /// The encrypted end opened with the pair's own key, and it did or didn't make sense. Only for messages that differ from the last one.
    pub fn opened(&mut self, now: Time, sender: u64, pair: u64, fits: bool) {
        if let Some(x) = self.sources.iter_mut().find(|x| x.voices.iter().any(|v| v.sender == sender)) {
            x.prove(now, pair, fits);
        }
    }
    /// The person changed the keys: ask again.
    pub fn keys_changed(&mut self, now: Time, changed: &[u64], ask: Ask) {
        for o in self.own.iter_mut().filter(|o| changed.contains(&o.address)) {
            (o.memory.key_works, o.certain) = (false, false);
        }
        for x in &mut self.sources {
            let v = x.newest().sender;
            for &p in changed {
                x.refused.retain(|r| *r != p);
                x.keyed = x.keyed.filter(|k| *k != p);
                match self.own.iter().any(|o| o.address == p && o.model == x.model).then(|| ask(p, v)).flatten() {
                    Some(true) => x.keyed = Some(p),
                    Some(false) => x.refused.push(p),
                    None => {}
                }
            }
        }
        self.judge(now);
    }

    /// Did the state byte of this source follow what this PC did?
    fn followed(&mut self, now: Time, id: u32, state: u8) {
        let mut found = vec![];
        for t in self.tests.iter_mut().filter(|t| now.saturating_sub(t.at) <= FOLLOWS) {
            let Some(w) = t.watched.iter_mut().find(|w| w.0 == id && !w.3) else { continue };
            w.2 += 1;
            w.3 = t.want.done(w.1, state);
            if w.3 {
                found.push(t.pair);
                for o in self.own.iter_mut().filter(|o| o.address == t.pair && o.certain && o.source == Some(id)) {
                    o.memory.follows |= matches!(t.want, Want::Playing(_));
                }
            }
        }
        if let Some(x) = self.sources.iter_mut().find(|x| x.id == id) {
            found.into_iter().for_each(|p| x.prove(now, p, true));
        }
    }
    /// Time is up: who was heard and didn't follow?
    fn end_tests(&mut self, now: Time) {
        let (over, on) = std::mem::take(&mut self.tests).into_iter().partition(|t| now.saturating_sub(t.at) > FOLLOWS);
        self.tests = on;
        for t in over as Vec<Test> {
            for (id, before, heard, done) in t.watched {
                let Some(x) = self.sources.iter_mut().find(|x| x.id == id) else { continue };
                let Some(o) = self.own.iter().find(|o| o.address == t.pair) else { continue };
                // Only what the right pair can't help telling. With a second device connected, that one may have the sound. The PC can
                // take the place of a phone. And after a lost connection they can say "connected" for minutes.
                let must = match t.want {
                    Want::Playing(on) => on && o.memory.follows && !sounding(before) && links(before) < 2,
                    Want::Linked(on) => on && links(before) == 0 && (o.memory.tells || about(o.model).tells),
                };
                if !done && must && heard >= 3 {
                    x.prove(now, t.pair, false);
                }
            }
        }
    }

    pub fn tick(&mut self, now: Time) {
        self.end_tests(now);
        self.unite(now);
        self.forget(now);
        self.strangers.retain(|x| now.saturating_sub(x.1) <= CROWD);
        self.judge(now);
    }
    /// Those that fell silent. Strangers are remembered for a while, to know them again.
    fn forget(&mut self, now: Time) {
        let (gone, here): (Vec<_>, Vec<_>) = std::mem::take(&mut self.sources).into_iter().partition(|x| now.saturating_sub(x.last) > FORGET);
        self.sources = here;
        self.neighbours.retain(|n| now.saturating_sub(n.last) <= DAY);
        for x in gone {
            let ours = self.own.iter().any(|o| o.source == Some(x.id));
            // Somebody who only walked past isn't a neighbour.
            if ours || x.heard < 30 || !x.levels.some() {
                continue;
            }
            // Its own old entry is out of date now.
            let old = (0..self.neighbours.len()).filter(|i| self.neighbours[*i].is_like(&x)).min_by(|a, b| self.neighbours[*a].unlike(&x).total_cmp(&self.neighbours[*b].unlike(&x)));
            if let Some(i) = old {
                self.neighbours.remove(i);
            }
            if self.neighbours.len() >= 12 {
                self.neighbours.remove(0);
            }
            self.neighbours.push(Neighbour { model: x.model, colour: x.colour, levels: x.levels, shut: x.newest().advert.all_in_case(), signal: x.signal, last: x.last });
        }
    }
    /// Is this newcomer more likely this pair, or a neighbour's? `None`: can't tell.
    fn ours_or_theirs(&self, o: &Own, x: &Source) -> Option<bool> {
        let theirs = self.neighbours.iter().filter(|n| n.model == x.model && n.colour == x.colour).map(|n| n.unlike(x)).min_by(f32::total_cmp)?;
        // What was known before the current guess, because that could be the wrong one.
        let m = if o.source.is_some() && !o.certain { &o.before } else { &o.memory };
        let known = m.levels.some();
        let ours = if known { m.levels.unlike(m.shut, m.signal, x) } else { 12.0 };
        if theirs + 10.0 <= ours {
            Some(false)
        } else if known && ours <= 15.0 && ours + 10.0 <= theirs {
            Some(true)
        } else {
            None
        }
    }

    /// Is there anything that changes by time alone?
    pub fn idle(&self) -> bool {
        self.sources.is_empty() && self.tests.is_empty() && self.strangers.is_empty()
    }

    fn unite(&mut self, now: Time) {
        let all = |n: usize| (0..n).flat_map(move |i| (i + 1..n).map(move |j| (i, j)));
        // The same key is the same pair. Later ones are further back.
        while let Some((i, j)) = all(self.sources.len()).find(|(i, j)| self.sources[*i].keyed.is_some() && self.sources[*i].keyed == self.sources[*j].keyed) {
            self.join(i, j, true);
        }
        // The two buds of one pair.
        while let Some((i, j)) = all(self.sources.len()).find(|(i, j)| {
            let (a, b) = (&self.sources[*i], &self.sources[*j]);
            a.other_bud(b, now) && same_places(&a.newest().advert, &b.newest().advert)
        }) {
            self.join(i, j, false);
        }
        // A new address. Only when it is clear who follows whom, also among those that have hardly been heard yet.
        loop {
            let n = self.sources.len();
            let pairs: Vec<(usize, usize, f32)> = (0..n)
                .flat_map(|i| (0..n).map(move |j| (i, j)))
                .filter(|(i, j)| self.sources[*i].could_go_on_as(&self.sources[*j]) && now.saturating_sub(self.sources[*i].last) <= FOLLOW + QUIET)
                .map(|(i, j)| (i, j, self.sources[i].changed(&self.sources[j])))
                .collect();
            let clear = |p: &&(usize, usize, f32)| {
                self.sources[p.0].time_for(&self.sources[p.1], now) && pairs.iter().all(|q| (q.0, q.1) == (p.0, p.1) || (q.0 != p.0 && q.1 != p.1) || q.2 >= p.2 + 8.0)
            };
            match pairs.iter().find(clear) {
                Some((i, j, _)) => self.join(*i, *j, true),
                None => break,
            }
        }
        // A second bud that has found no leading one that agrees with it. It belongs to the only one there is, but "both are in the
        // case" can't be about a pair that is worn.
        let alive = |x: &Source| now.saturating_sub(x.last) <= ALIVE;
        let lost = self.sources.iter().position(|x| alive(x) && x.voices.iter().all(|v| v.advert.second) && !x.half(now));
        if let Some(i) = lost {
            let model = self.sources[i].model;
            let others: Vec<usize> = (0..self.sources.len()).filter(|j| *j != i && self.sources[*j].model == model && alive(&self.sources[*j])).collect();
            let inside = |x: &Source| x.newest().advert.all_in_case();
            if let [j] = others[..]
                && self.sources[j].other_bud(&self.sources[i], now)
                && inside(&self.sources[i]) == inside(&self.sources[j])
            {
                self.join(j, i, false);
            }
        }
    }
    fn join(&mut self, i: usize, j: usize, new_address: bool) {
        // The one that is known for longer stays.
        let bound = |k: usize| self.own.iter().any(|o| o.source == Some(self.sources[k].id));
        let (stay, go) = if new_address || (bound(i), self.sources[j].first) >= (bound(j), self.sources[i].first) { (i, j) } else { (j, i) };
        let (stay, gone) = (self.sources[stay].id, self.sources.remove(go));
        for o in self.own.iter_mut().filter(|o| o.source == Some(gone.id)) {
            o.source = Some(stay);
        }
        for t in &mut self.tests {
            t.watched.iter_mut().filter(|w| w.0 == gone.id).for_each(|w| w.0 = stay);
        }
        if let Some(x) = self.sources.iter_mut().find(|x| x.id == stay) {
            x.take_over(gone);
        }
    }

    fn stranger(&mut self, now: Time, model: u16) {
        self.strangers.retain(|x| x.0 != model);
        self.strangers.push((model, now));
    }

    /// Can this source be the person's pair at all?
    fn possible(&self, o: &Own, x: &Source, now: Time) -> bool {
        let (hits, mut misses) = x.proof(o.address);
        if x.proof.iter().any(|p| p.pair == o.address && now.saturating_sub(p.missed) > CROWD) {
            misses = 0;
        }
        let taken = self.own.iter().any(|p| p.address != o.address && p.source == Some(x.id) && (p.certain || hits < 2));
        let linked_here = o.connected && o.linked.is_some_and(|t| now.saturating_sub(t) >= SETTLED);
        // When they go into the case or out of reach, they know it earlier than Windows does.
        let just_lost = o.source == Some(x.id) && x.linked.is_some_and(|t| now.saturating_sub(t) <= 2 * FOLLOW);
        x.model == o.model
            && !taken
            && x.keyed.is_none_or(|k| k == o.address)
            // The AirPods were reset and have a new key? Then only their behaviour can show it.
            && !(o.memory.key_works && x.refused.contains(&o.address) && hits < 3)
            && !(x.theirs.contains(&o.address) && hits == 0)
            && !(misses >= if o.certain && o.source == Some(x.id) { 3 } else { 2 } && hits <= misses)
            && !(linked_here && !just_lost && x.free >= 2 && (o.memory.tells || about(o.model).tells))
    }

    /// Whose a newcomer looks like is decided once, when its strength is known a bit better.
    fn compare(&mut self) {
        for i in 0..self.sources.len() {
            let x = &self.sources[i];
            if (2..=6).contains(&x.heard) {
                let not: Vec<u64> = self.own.iter().filter(|o| o.model == x.model && o.source != Some(x.id) && self.ours_or_theirs(o, x) == Some(false)).map(|o| o.address).collect();
                self.sources[i].theirs = not;
            }
        }
    }
    fn judge(&mut self, now: Time) {
        self.compare();
        for i in 0..self.own.len() {
            let mut o = self.own[i].clone();
            self.judge_one(&mut o, now);
            self.own[i] = o;
        }
    }
    fn judge_one(&mut self, o: &mut Own, now: Time) {
        let mine: Vec<&Source> = self.sources.iter().filter(|x| x.model == o.model).collect();
        let find = |id: Option<u32>| mine.iter().find(|x| Some(x.id) == id).copied();
        let net = |y: &Source| y.proof(o.address).0 as i32 - 2 * y.proof(o.address).1 as i32;
        let best_other = |x: &Source| mine.iter().filter(|y| y.id != x.id).map(|y| net(y)).max().unwrap_or(0);
        let proven = |x: &&&Source| net(x) >= 2 && net(x) > best_other(x) && self.possible(o, x, now);
        if let Some(x) = mine.iter().find(|x| x.keyed == Some(o.address)).or(mine.iter().find(proven)) {
            if o.source != Some(x.id) {
                (o.since, o.before, o.others) = (now, o.memory, vec![]);
            }
            (o.source, o.certain) = (Some(x.id), true);
            o.memory.key_works = x.keyed.is_some() || (o.memory.key_works && !x.refused.contains(&o.address));
        }
        match find(o.source) {
            Some(x) if self.possible(o, x, now) => {
                // Somebody else's music can start together with ours by chance, even twice. Two that are proven equally well: nobody is.
                o.certain &= x.keyed == Some(o.address) || best_other(x) < net(x).max(2);
            }
            _ => (o.source, o.certain) = (None, false),
        }

        // Others of this model that are close enough. One that is known already may be a bit weaker without being dropped.
        let floor = self.nearest as f32;
        let near: Vec<&Source> = mine.iter().copied().filter(|x| now.saturating_sub(x.last) <= RIVAL && !x.half(now) && x.signal >= floor - if x.heard > 5 { 5.0 } else { 0.0 }).collect();
        let maybe: Vec<&Source> = near.iter().copied().filter(|x| self.possible(o, x, now)).collect();
        let other_own = |x: &Source| self.own.iter().any(|p| p.address != o.address && p.source == Some(x.id));
        let strangers = maybe.len() > 1 || near.iter().any(|x| !other_own(x) && !maybe.iter().any(|m| m.id == x.id));

        if let Some(x) = find(o.source) {
            // Somebody who began to talk only after this one's last message could be this one with a new address. That's clear soon.
            let rivals = maybe.iter().any(|y| y.id != x.id && !o.others.contains(&y.id) && y.heard >= 2 && (y.first < x.last || now.saturating_sub(x.last) >= 2 * QUIET));
            o.sure = if o.certain {
                Sure::Certain
            } else if rivals {
                Sure::Several
            } else {
                Sure::Likely
            };
            if rivals && !o.certain && !o.fitted && now.saturating_sub(o.since) < COIN {
                (o.source, o.memory, o.undone) = (None, o.before, true);
            } else if x.last == now {
                o.memory.levels = x.levels;
                o.memory.shut = x.newest().advert.all_in_case();
                if o.certain || o.connected {
                    let usual = o.memory.signal.unwrap_or(x.signal);
                    o.memory.signal = Some(usual + (x.signal - usual) * 0.01);
                }
                o.memory.tells |= o.certain && o.connected && x.links() > 0;
            }
        } else {
            o.sure = Sure::No;
            let crowded = self.strangers.iter().any(|x| x.0 == o.model && now.saturating_sub(x.1) <= CROWD);
            let opened: Vec<&&Source> = maybe.iter().filter(|x| self.just_opened(o, x)).collect();
            let choice = match (maybe.as_slice(), opened.as_slice()) {
                ([], _) => None,
                ([x], _) if !crowded || self.fits_well(o, x, now) || (o.connected && x.links() > 0) || self.ours_or_theirs(o, x) == Some(true) => Some(*x),
                // Others are around, but they are out and about, and ours was last heard in its shut case. This one is just being
                // opened, right here.
                (all, [x]) if all.iter().all(|y| y.id == x.id || !y.newest().advert.all_in_case()) => Some(**x),
                _ => {
                    o.sure = Sure::Several;
                    None
                }
            };
            // Alone, but not close enough, or it doesn't fit what we know: not a word about it.
            if let Some(x) = choice.filter(|x| self.believable(o, x, now)) {
                (o.source, o.sure, o.since, o.before, o.fitted) = (Some(x.id), Sure::Likely, now, o.memory, self.fits_well(o, x, now));
                o.others = maybe.iter().map(|y| y.id).filter(|y| *y != x.id).collect();
            }
        }
        if strangers {
            self.stranger(now, o.model);
        }
    }
    /// The levels of a short while ago, or nearly.
    fn fits_well(&self, o: &Own, x: &Source, now: Time) -> bool {
        let m = &o.memory.levels;
        x.levels.some() && m.like(&x.levels) && [m.left, m.right].iter().flatten().any(|l| now.saturating_sub(l.1) <= 3 * CROWD)
    }
    /// How strong a pair that isn't connected here has to be: about as strong as this one usually is. As long as nobody knows how strong
    /// that is, it has to be really close. A case that opens brings up a card, so with that one we are stricter: in front of the PC it
    /// has about -40, somebody's across the table less than -60.
    fn at_hand(&self, o: &Own, in_case: bool) -> f32 {
        let floor = self.nearest as f32;
        // The person wants to be heard from farther away than usual.
        let reach = (-75.0 - floor).max(0.0);
        let (known, unknown) = if in_case { (4.0, -56.0) } else { (12.0, -62.0) };
        floor.max(o.memory.signal.map(|usual| usual - known).unwrap_or(unknown) - reach)
    }
    /// The case opens right here, and ours was in its case, or was never heard before.
    fn just_opened(&self, o: &Own, x: &Source) -> bool {
        let a = &x.newest().advert;
        (o.memory.shut || !o.memory.levels.some()) && a.all_in_case() && a.lid.is_some_and(|l| l.open) && x.signal >= self.at_hand(o, true)
    }
    /// The only one of its model: is that enough to take it for the person's pair?
    fn believable(&self, o: &Own, x: &Source, now: Time) -> bool {
        let needed = if o.connected { self.nearest as f32 } else { self.at_hand(o, x.newest().advert.all_in_case()) };
        // One message can be 10 dB off.
        let close = now.saturating_sub(x.last) <= ALIVE && (x.signal >= needed + 10.0 || (x.heard >= 2 && x.signal >= needed));
        let linked = o.connected && x.links() > 0;
        // Last heard in a shut case, and now it's worn, although nobody heard the case open?
        let place = !o.memory.shut || linked || x.newest().advert.all_in_case() || self.fits_well(o, x, now);
        // Connected here, but it says "to nothing". Some models may not tell. Then ours would have been heard by now.
        let tells = !o.connected || x.links() > 0 || now.saturating_sub(x.first) >= FOLLOW;
        // Two pairs of this model are set up here. It has to be clear which one this is.
        let twins: Vec<&Own> = self.own.iter().filter(|p| p.address != o.address && p.model == o.model && p.source.is_none() && self.possible(p, x, now)).collect();
        let which = twins.is_empty()
            || (linked && !twins.iter().any(|p| p.connected))
            || (self.fits_well(o, x, now) && !twins.iter().any(|p| p.connected || self.fits_well(p, x, now)));
        close && place && tells && which && o.memory.levels.could_become(&x.levels)
    }

    /// A guess was wrong or worth nothing: whatever came from these pairs since it was made has to be forgotten.
    pub fn taken_back(&mut self) -> Vec<u64> {
        self.own.iter_mut().filter_map(|o| std::mem::take(&mut o.undone).then_some(o.address)).collect()
    }
    pub fn sure(&self, pair: u64) -> Sure {
        self.own.iter().find(|o| o.address == pair).map(|o| o.sure).unwrap_or_default()
    }
    /// Since when its messages are taken for this pair.
    pub fn since(&self, pair: u64) -> Option<Time> {
        self.own.iter().find(|o| o.address == pair && o.source.is_some()).map(|o| o.since)
    }
    pub fn memory(&self, pair: u64) -> Memory {
        self.own.iter().find(|o| o.address == pair).map(|o| o.memory).unwrap_or_default()
    }
    pub fn signal(&self, pair: u64) -> Option<i16> {
        let id = self.own.iter().find(|o| o.address == pair)?.source?;
        self.sources.iter().find(|x| x.id == id).map(|x| x.signal.round() as i16)
    }
    /// Nobody else with the model of this pair has been around lately.
    pub fn alone(&self, pair: u64, now: Time) -> bool {
        let Some(o) = self.own.iter().find(|o| o.address == pair) else { return false };
        o.source.is_some()
            && self.sources.iter().all(|x| x.model != o.model || Some(x.id) == o.source)
            && self.neighbours.iter().all(|n| n.model != o.model || now.saturating_sub(n.last) > CROWD)
    }
    /// Pairs on air within the last seconds, strangers included.
    pub fn nearby(&self, now: Time) -> usize {
        self.sources.iter().filter(|x| now.saturating_sub(x.last) <= RIVAL).count()
    }
    /// The sources, one line each, for trying things out. No addresses.
    pub fn describe(&self, now: Time) -> Vec<String> {
        self.sources
            .iter()
            .map(|x| {
                let who = self.own.iter().find(|o| o.source == Some(x.id)).map(|o| format!("{} {:?}", base::log::mask(o.address), o.sure)).unwrap_or("nobody of ours".into());
                format!(
                    "#{} {} voices, {} messages, {:.0} dBm, silent {:.1} s, since {:.0} s, proof {:?}: {who}",
                    x.id,
                    x.voices.len(),
                    x.heard,
                    x.signal,
                    now.saturating_sub(x.last).as_secs_f32(),
                    now.saturating_sub(x.first).as_secs_f32(),
                    x.proof.iter().map(|p| (p.hits, p.misses)).collect::<Vec<_>>()
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
