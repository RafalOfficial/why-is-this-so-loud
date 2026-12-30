//! What the messages of one pair mean: battery that holds still, buds in ears, the case opening once and not ten times, warnings that
//! come once. It only ever gets messages of a pair that [`crate::whose`] took for the person's.
use crate::{
    advert::{Advert, Bud, Level, about, links, sounding},
    drain::{self, Drain},
    history::Row,
    keys::{CaseSays, Exact},
    whose::Time,
};
use base::pods::{Battery, Doing, Ears, PairView, Part, PodsEvent, Sure};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const fn s(n: u64) -> Time {
    Duration::from_secs(n)
}
/// A bud in the other hand is out and back within 200 ms, and the messages come every 186 ms. Both of them could be heard.
const BLINK: Time = Duration::from_millis(250);
/// What a bud says about itself beats what the other one says about it, for this long.
const OWN_WORD: Time = s(3);
/// When a single message said "out", the next one can take it back at once if it comes this soon. Four of five do.
const SECOND_THOUGHT: Time = Duration::from_millis(1500);
/// After such a silence it isn't "just now" any more: the new state is taken over without a word.
const STALE: Time = s(20);
/// "Closed" is only believed when nobody says "open" for this long.
const SHUT: Time = s(1);
/// No bud inside has said anything for this long: it's shut, or they are out.
const NO_LID: Time = s(10);
/// Buds in an open case go on talking. After this long without a word it was shut, even if nobody heard it.
const SURELY_SHUT: Time = s(60);
const BETWEEN_CARDS: Time = s(5);

/// A value that is believed after several equal messages.
#[derive(Clone, Copy, Debug, Default)]
struct Settled<T> {
    now: T,
    next: Option<(T, u32, Time)>,
}
impl<T: PartialEq + Copy> Settled<T> {
    /// Gives the old value when a new one is believed.
    fn see(&mut self, v: T, t: Time, needed: u32, apart: Time) -> Option<T> {
        if v == self.now {
            self.next = None;
            return None;
        }
        let (n, since) = match self.next {
            Some((x, n, since)) if x == v => (n + 1, since),
            _ => (1, t),
        };
        if n >= needed && t.saturating_sub(since) >= apart {
            self.next = None;
            return Some(std::mem::replace(&mut self.now, v));
        }
        self.next = Some((v, n, since));
        None
    }
    fn set(&mut self, v: T) {
        *self = Settled { now: v, next: None };
    }
}

/// Nothing is new except that a bud left the ear. It may have got quiet with it, because that is what a phone does then.
fn only_out(was: &Advert, is: &Advert) -> bool {
    let out = |x: &Bud, y: &Bud| x.in_ear == Some(true) && y.in_ear == Some(false);
    let buds = [(&was.left, &is.left), (&was.right, &is.right)];
    let mut rest = Advert { sealed: is.sealed, ..was.clone() };
    (rest.left.in_ear, rest.right.in_ear) = (is.left.in_ear, is.right.in_ear);
    if links(was.state) == links(is.state) && !sounding(is.state) {
        rest.state = is.state;
    }
    rest == *is && buds.iter().any(|(x, y)| out(x, y)) && buds.iter().all(|(x, y)| x.in_ear == y.in_ear || out(x, y))
}

/// Which warnings were given since the last charge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Warned {
    pub buds: bool,
    pub case: bool,
    pub full: bool,
    pub uneven: Option<u64>,
}

/// What of a pair is kept on disk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub model: u16,
    pub left: Option<Battery>,
    pub right: Option<Battery>,
    pub case: Option<Battery>,
    pub whole: Option<Battery>,
    pub in_case: bool,
    pub warned: Warned,
    /// Left and right. Over-ear headphones use the left one.
    pub drain: [Drain; 2],
}

/// The switches that matter here.
#[derive(Clone, Copy, Debug)]
pub struct Wishes {
    pub low: Option<u8>,
    pub full: bool,
    pub uneven: bool,
}

/// One message of the pair, and what is known about it.
pub struct Said<'a> {
    pub sender: u64,
    pub advert: &'a Advert,
    /// Read with the person's key.
    pub exact: Option<Exact>,
    pub sure: Sure,
    /// Connected to this PC, and not just now.
    pub linked: bool,
    /// Nobody else with this model is around.
    pub alone: bool,
}

#[derive(Clone, Debug)]
pub struct Pair {
    pub kept: Kept,
    address: u64,
    heard: Option<Time>,
    /// The last message of each bud, with its sender: left, right.
    said: [Option<(u64, Time, Advert)>; 2],
    /// When the leading bud last talked.
    led: Option<Time>,
    ears: Settled<Ears>,
    /// A single message was enough for "out": its sender, when, and how it was before.
    hasty: Option<(u64, Time, Ears)>,
    inside: Settled<[bool; 2]>,
    /// The last message that a bud was in the case, for "just taken out".
    was_inside: Option<Time>,
    /// In the message before this one a bud was inside.
    were_inside: bool,
    last_out: Option<Time>,
    lid: Settled<Option<bool>>,
    lid_heard: Option<Time>,
    closing: Option<Time>,
    /// Each bud counts openings for itself, and they don't always agree. The number also moves when a bud goes in or out, and falls
    /// back after a while. So only a step up of a bud that stayed inside is another opening.
    counts: [Settled<Option<u8>>; 2],
    /// The next "open" is a new opening.
    was_shut: bool,
    card: Option<Time>,
    /// The case was opened again so soon that the card has to wait.
    card_waits: bool,
    doing: Doing,
    /// Low for how many messages: buds, case.
    low: [u32; 2],
    /// One bud charges and the other doesn't: how long already.
    loose: Option<(Part, Time, u32)>,
    pub minutes: Option<u32>,
    /// As it was before a guess, see [`crate::whose::Crowd::taken_back`].
    before: Option<Box<Pair>>,
    started: Time,
}

fn wall(t: Time) -> SystemTime {
    UNIX_EPOCH + t
}

impl Pair {
    pub fn new(address: u64, kept: Kept, now: Time) -> Pair {
        Pair {
            address,
            heard: None,
            said: [None, None],
            led: None,
            ears: Settled::default(),
            hasty: None,
            inside: Settled { now: [kept.in_case; 2], next: None },
            was_inside: None,
            were_inside: false,
            last_out: None,
            lid: Settled::default(),
            lid_heard: None,
            closing: None,
            counts: Default::default(),
            was_shut: true,
            card: None,
            card_waits: false,
            doing: Doing::Unknown,
            low: [0; 2],
            loose: None,
            minutes: None,
            before: None,
            started: now,
            kept,
        }
    }

    /// Percent of left, right, case, whole, for the history.
    pub fn row(&self) -> Row {
        [&self.kept.left, &self.kept.right, &self.kept.case, &self.kept.whole].map(|b| b.map(|b| b.percent))
    }
    pub fn worn(&self) -> bool {
        self.ears.now.left == Some(true) && self.ears.now.right != Some(false)
    }
    pub fn heard(&self) -> Option<Time> {
        self.heard
    }

    /// From here on the messages come from somebody new, and it's a guess that this is the pair. What the one before said about ears
    /// and places is no "before" for this one.
    pub fn meet(&mut self, t: Time) {
        self.before = None;
        self.before = Some(Box::new(self.clone()));
        // Not heard for a while. If the first thing we hear is an open case, it was opened just now.
        self.was_shut |= self.heard.is_none_or(|h| t.saturating_sub(h) >= SURELY_SHUT);
        (self.heard, self.was_inside, self.were_inside, self.said, self.led, self.hasty) = (None, None, false, [None, None], None, None);
        self.counts = Default::default();
    }
    /// The guess was wrong.
    pub fn take_back(&mut self) {
        if let Some(b) = self.before.take() {
            *self = *b;
        }
    }

    /// One message. Events go to `out`.
    pub fn take(&mut self, t: Time, m: Said, w: &Wishes, out: &mut Vec<PodsEvent>) {
        let Said { sender, advert: a, exact, sure, linked, alone } = m;
        let gap = self.heard.map(|h| t.saturating_sub(h));
        let fresh = gap.is_none_or(|g| g > STALE);
        let known = about(a.model);
        if self.kept.model != a.model {
            self.kept = Kept { model: a.model, warned: self.kept.warned, ..Kept::default() };
        }
        let seconds = drain::seconds(self.heard, t);
        self.heard = Some(t);
        // When both talk, the leading one knows best.
        if !a.second {
            self.led = Some(t);
        }
        if !a.second || self.led.is_none_or(|l| t.saturating_sub(l) > OWN_WORD) {
            self.doing = a.doing();
        }

        // What each bud says about itself counts more than what the other one says about it. When they are apart, that is often old.
        let last = self.said[!a.from_left as usize].replace((sender, t, a.clone()));
        let listen = [true, false].map(|left| a.from_left == left || self.said[!left as usize].as_ref().is_none_or(|o| t.saturating_sub(o.1) > OWN_WORD));
        let exact_of = |left: bool| exact.and_then(|e| if a.from_left == left { e.talking } else { e.other });

        // Battery
        let step = |b: &Option<Battery>| if b.is_some_and(|b| b.exact) { 1 } else { 10 };
        for (i, bud) in [a.left, a.right].into_iter().enumerate() {
            let e = exact_of(i == 0);
            if let (true, Some(l)) = (listen[i], e.or(bud.level)) {
                let slot = if i == 0 { &mut self.kept.left } else { &mut self.kept.right };
                hold(slot, l, e.is_some(), t, fresh);
                let share = match (bud.in_case, self.doing) {
                    (true, _) => 0.0,
                    (_, Doing::Playing | Doing::Call) => 1.0,
                    // Awake and quiet they use less.
                    _ => 0.4,
                };
                self.kept.drain[i].see(slot.map(|b| b.percent).unwrap_or(l.0), step(slot), l.1, if fresh { 0.0 } else { seconds }, share);
            }
        }
        let e = exact.and_then(|e| e.case);
        if let Some(l) = e.or(a.case).filter(|_| !known.one_battery) {
            hold(&mut self.kept.case, l, e.is_some(), t, fresh);
        }
        let e = exact.and_then(|e| e.talking).filter(|_| known.one_battery);
        if let Some(l) = e.or(a.whole) {
            hold(&mut self.kept.whole, l, e.is_some(), t, fresh);
            let share = if self.doing == Doing::Playing { 1.0 } else { 0.4 };
            self.kept.drain[0].see(self.kept.whole.map(|b| b.percent).unwrap_or(l.0), step(&self.kept.whole), l.1, if fresh { 0.0 } else { seconds }, share);
        }

        // Ears and case
        let may = sure >= Sure::Likely;
        // Music waits for "out", so one message is enough if it can't be anybody else's: the pair is certain, or connected here for a while
        // and the only one of its model. (While some program keeps a stream open, no pair ever becomes certain: they always say "playing".)
        // The sender is the one we know, and nothing else is new. A message that got damaged on the way never arrives, because of its
        // checksum.
        let ours = sure == Sure::Certain || (sure == Sure::Likely && linked && alone);
        let clear = ours && last.is_some_and(|(s, at, was)| s == sender && t.saturating_sub(at) <= STALE && only_out(&was, a));
        let old = self.ears.now;
        let ears = Ears { left: if listen[0] { a.left.in_ear } else { old.left }, right: if listen[1] { a.right.in_ear } else { old.right } };
        let inside = [if listen[0] { a.left.in_case } else { self.inside.now[0] }, if listen[1] { a.right.in_case } else { self.inside.now[1] }];
        // This one says something new about the other bud, which said something else itself a moment ago. Who is right shows soon, and
        // until then "one in, one out" would be made up.
        let unclear = (!listen[0] && a.left.in_ear != ears.left) || (!listen[1] && a.right.in_ear != ears.right);
        if fresh {
            // Nobody saw it happen, so nothing is told. Except: it was in the case a minute ago, and now it isn't.
            self.ears.set(ears);
            let left_it = self.was_inside.is_some_and(|x| t.saturating_sub(x) <= s(60)) && (0..2).any(|i| self.inside.now[i] && !inside[i]);
            self.inside.set(inside);
            if left_it && may {
                self.taken_out(t, out);
            }
        } else {
            let back = self.hasty.take_if(|h| h.0 == sender).is_some_and(|h| t.saturating_sub(h.1) <= SECOND_THOUGHT && h.2 == ears);
            let (needed, apart) = if clear || back { (1, Duration::ZERO) } else { (2, BLINK) };
            if !unclear
                && let Some(before) = self.ears.see(ears, t, needed, apart)
                && may
            {
                self.hasty = clear.then_some((sender, t, before));
                out.push(PodsEvent::Ears { address: self.address, before, now: ears });
            }
            if let Some(before) = self.inside.see(inside, t, 2, BLINK)
                && may
                && (0..2).any(|i| before[i] && !inside[i])
            {
                self.taken_out(t, out);
            }
        }
        if inside != [false, false] {
            self.was_inside = Some(t);
        } else if self.inside.now == [false, false] {
            // Both are out. The next open case is the one they are put back into, and that needs no card.
            self.was_shut = false;
        }
        if inside != self.inside.now {
            self.counts = Default::default();
        }
        self.kept.in_case = a.all_in_case();

        if let Some(l) = a.lid {
            self.lid(t, Some(!a.from_left as usize), l.open, l.count, may, out);
        }
        self.were_inside = inside != [false, false];
        self.warn(t, sure == Sure::Certain || (may && linked), w, out);
        self.count_minutes();
        self.tick(t, may, out);
    }

    /// The case of newer models, read with the person's own key. That is certain.
    pub fn take_case(&mut self, t: Time, c: &CaseSays, w: &Wishes, out: &mut Vec<PodsEvent>) {
        for (slot, l) in [(&mut self.kept.case, c.case), (&mut self.kept.left, c.left), (&mut self.kept.right, c.right)] {
            if let Some(l) = l {
                hold(slot, l, true, t, true);
            }
        }
        // An empty case that opens is only waiting for its buds.
        self.lid(t, None, c.open, c.count, c.left.is_some() || c.right.is_some(), out);
        let inside = [c.left.is_some(), c.right.is_some()];
        self.inside.set(inside);
        self.kept.in_case = inside == [true, true];
        for (ear, inside) in [(&mut self.ears.now.left, inside[0]), (&mut self.ears.now.right, inside[1])] {
            if inside {
                *ear = Some(false);
            }
        }
        self.warn(t, true, w, out);
    }

    fn taken_out(&mut self, t: Time, out: &mut Vec<PodsEvent>) {
        // The second bud follows the first one. That's one story.
        if self.last_out.is_none_or(|l| t.saturating_sub(l) > s(10)) {
            out.push(PodsEvent::TakenOut(self.address));
        }
        self.last_out = Some(t);
    }

    /// Only from inside the case. The two buds can disagree for a moment, and then nothing changes.
    fn lid(&mut self, t: Time, bud: Option<usize>, open: bool, count: u8, may: bool, out: &mut Vec<PodsEvent>) {
        let silent = self.lid_heard.replace(t).is_some_and(|h| t.saturating_sub(h) >= SURELY_SHUT) && self.were_inside;
        if !open {
            if self.lid.now == Some(true) {
                self.closing.get_or_insert(t);
            } else {
                self.lid.set(Some(false));
                self.was_shut = true;
            }
            self.lid.next = None;
            return;
        }
        self.closing = None;
        let before = bud.and_then(|b| self.counts[b].see(Some(count), t, 2, Duration::ZERO)).flatten();
        self.was_shut |= silent || before.is_some_and(|c| (1..=3).contains(&(count.wrapping_sub(c) & 7)));
        self.lid.see(Some(true), t, 2, Duration::ZERO);
        if self.was_shut && self.lid.now == Some(true) {
            self.was_shut = false;
            // Standing open since before we listened is not "opened".
            self.card_waits = t.saturating_sub(self.started) > s(5);
        }
        self.show_card(t, may, out);
    }
    fn show_card(&mut self, t: Time, may: bool, out: &mut Vec<PodsEvent>) {
        if self.card_waits && self.lid.now == Some(true) && self.card.is_none_or(|c| t.saturating_sub(c) >= BETWEEN_CARDS) {
            self.card_waits = false;
            if may {
                self.card = Some(t);
                out.push(PodsEvent::CaseOpened(self.address));
            }
        }
    }

    /// What time alone changes. Returns when to look again.
    pub fn tick(&mut self, t: Time, may: bool, out: &mut Vec<PodsEvent>) -> Option<Time> {
        if self.lid.now == Some(true) {
            let shut = self.closing.is_some_and(|c| t.saturating_sub(c) >= SHUT);
            let silent = self.lid_heard.is_some_and(|h| t.saturating_sub(h) >= NO_LID);
            if shut || silent {
                self.lid.set(shut.then_some(false));
                self.was_shut |= shut;
                (self.closing, self.card_waits) = (None, false);
                // With both buds outside nobody can tell about the lid.
                if may && (shut || self.inside.now != [false, false]) {
                    out.push(PodsEvent::CaseClosed(self.address));
                }
            } else {
                self.show_card(t, may, out);
            }
        } else if self.lid.now.is_some() && self.lid_heard.is_some_and(|h| t.saturating_sub(h) >= NO_LID) {
            self.lid.set(None);
        }
        let from = |x: Option<Time>, d: Time| x.map(|x| x + d);
        [
            from(self.closing, SHUT),
            self.lid.now.and(from(self.lid_heard, NO_LID)),
            self.card_waits.then_some(self.card).flatten().map(|c| c + BETWEEN_CARDS),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn warn(&mut self, t: Time, may: bool, w: &Wishes, out: &mut Vec<PodsEvent>) {
        let k = &mut self.kept;
        let part = |b: &Option<Battery>, p| b.filter(|b| wall(t) <= b.at + s(5)).map(|b| (p, b.percent, b.charging));
        let buds: Vec<_> = [part(&k.left, Part::Left), part(&k.right, Part::Right), part(&k.whole, Part::Whole)].into_iter().flatten().collect();
        let case: Vec<_> = part(&k.case, Part::Case).into_iter().collect();
        if let Some(low) = w.low {
            for (i, (parts, warned)) in [(&buds, &mut k.warned.buds), (&case, &mut k.warned.case)].into_iter().enumerate() {
                let is_low = |p: &(Part, u8, bool)| p.1 <= low && !p.2;
                if !parts.is_empty() && parts.iter().all(|p| p.1 >= low.saturating_add(20).min(100)) {
                    *warned = false;
                }
                self.low[i] = if parts.iter().any(is_low) { self.low[i] + 1 } else { 0 };
                if may && !*warned && self.low[i] >= 2 {
                    *warned = true;
                    out.push(PodsEvent::BatteryLow { address: self.address, parts: parts.iter().filter(|p| is_low(p)).map(|p| (p.0, p.1)).collect() });
                }
            }
        }
        if buds.iter().any(|p| p.1 <= 80) {
            k.warned.full = false;
        }
        let all = buds.len() == 2 || buds.iter().any(|p| p.0 == Part::Whole);
        if all && !k.warned.full && buds.iter().all(|p| p.1 >= 100) {
            k.warned.full = true;
            if may && w.full && (k.in_case || buds.iter().any(|p| p.2)) {
                out.push(PodsEvent::BatteryFull(self.address));
            }
        }
        // One bud isn't seated right: the other one charges and it doesn't. Above 70 % it can be Apple's careful charging.
        let loose = match (buds.as_slice(), &case) {
            ([l, r], c) if self.inside.now == [true, true] && c.first().is_none_or(|c| c.1 > 0) => match (l.2 || l.1 >= 100, r.2 || r.1 >= 100) {
                (true, false) if r.1 <= 70 => Some(r.0),
                (false, true) if l.1 <= 70 => Some(l.0),
                _ => None,
            },
            _ => None,
        };
        self.loose = loose.map(|p| match self.loose {
            Some((q, since, n)) if p == q => (p, since, n + 1),
            _ => (p, t, 1),
        });
        let weak = drain::faster(&k.drain[0], &k.drain[1]).map(|left| if left { Part::Left } else { Part::Right });
        let found = self.loose.filter(|l| l.2 >= 5 && t.saturating_sub(l.1) >= s(4)).map(|l| l.0).or(weak);
        // Once in three days is enough.
        if let Some(part) = found
            && may
            && w.uneven
            && k.warned.uneven.is_none_or(|u| t.as_secs().saturating_sub(u) > 3 * 86_400)
        {
            k.warned.uneven = Some(t.as_secs());
            out.push(PodsEvent::Uneven { address: self.address, part });
        }
    }

    fn count_minutes(&mut self) {
        let step = |b: &Option<Battery>| if b.is_some_and(|b| b.exact) { 1 } else { 10 };
        let k = &self.kept;
        let of = |i: usize, b: &Option<Battery>| b.filter(|b| !b.charging).and_then(|_| k.drain[i].minutes(step(b)));
        self.minutes = match (of(0, if k.whole.is_some() { &k.whole } else { &k.left }), of(1, &k.right)) {
            (Some(a), Some(b)) => Some(drain::round(a.min(b))),
            (a, b) if k.whole.is_some() || k.left.is_none() || k.right.is_none() => a.or(b).map(drain::round),
            _ => None,
        };
    }

    pub fn view(&self, name: String, colour: Option<u8>, sure: Sure, signal: Option<i16>) -> PairView {
        let k = &self.kept;
        let known = about(k.model);
        PairView {
            address: self.address,
            name,
            model: crate::advert::model_name(k.model),
            shape: known.shape,
            colour,
            left: k.left,
            right: k.right,
            case: k.case,
            whole: k.whole,
            ears: self.ears.now,
            in_case: k.in_case,
            lid_open: self.lid.now.filter(|_| self.inside.now != [false, false]),
            doing: self.doing,
            sure,
            heard: self.heard.map(wall),
            signal,
            minutes_left: self.minutes,
        }
    }
    /// Nobody of this pair has been on air for a while: battery stays, the rest isn't known any more.
    pub fn silent(&mut self) {
        self.ears.set(Ears::default());
        self.doing = Doing::Unknown;
        self.minutes = None;
    }
}

/// Keeps a value and lets it go down, not up and down: at the edge of a step the buds say 20, 30, 20 for a while.
fn hold(slot: &mut Option<Battery>, l: Level, exact: bool, t: Time, fresh: bool) {
    let new = Battery { percent: l.0, charging: l.1, at: wall(t), exact };
    if let Some(old) = slot {
        // Now and then a message can't be opened. That doesn't make the exact value of a moment ago worse.
        if old.exact && !exact && !fresh && old.charging == l.1 && (old.percent / 10 * 10).abs_diff(l.0) <= 10 {
            old.at = new.at;
            return;
        }
        let step = if exact { 2 } else { 10 };
        let bounce = !fresh && old.exact == exact && !l.1 && !old.charging && l.0 > old.percent && l.0 - old.percent <= step;
        if bounce {
            (old.at, old.charging) = (new.at, new.charging);
            return;
        }
    }
    *slot = Some(new);
}
