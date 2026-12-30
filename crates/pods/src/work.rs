//! Everything between a message and what the app sees: whose it is, what it means, what is remembered. No radio in here and no clock:
//! the time is given with every call, so days pass in a test within milliseconds.
use crate::{
    advert::{self, Message, about},
    history,
    keys::{Exact, Keys},
    seen::{Seen, SeenPair},
    state::{Pair, Said, Wishes},
    whose::{Crowd, Time},
};
use base::{
    Event, Settings, Tell,
    pods::{PairView, PodsEvent, PodsView, Radio, Sure},
    settings::address_key,
    sound::Headset,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

const APPLE: u16 = 0x004C;
/// Windows gives this strength when it hasn't heard a sender for a minute, together with the last message of that sender. It's an old
/// message, not a new one: taken seriously, it opens the card a minute after the case was shut, and brings back yesterday's battery.
const GONE: i16 = -127;
/// The disk is asked at most this often.
const SAVE: Time = Duration::from_secs(60);
const SILENT: Time = Duration::from_secs(120);
const UNSURE: Time = Duration::from_secs(10);
/// So long after connecting, whoever talks like ours is ours, or it would have been noticed.
const SETTLED: Time = Duration::from_secs(60);

/// One pair with its keys.
struct Mine {
    head: Headset,
    pair: Pair,
    keys: Keys,
    /// The keys as text, to see when they change.
    texts: (Option<String>, Option<String>),
    /// The last encrypted end from each sender. Only a new one says something new about the key.
    opened: HashMap<u64, [u8; 16]>,
    row: history::Row,
    /// Since when its messages come from the source that we follow now.
    met: Option<Time>,
    /// Connected to this PC since.
    linked: Option<Time>,
    /// This PC plays to them.
    playing: bool,
    /// Its case talked itself, and the key fitted.
    case: Option<Time>,
}

/// Where the files are. `None`: nothing is read or written, for tests.
#[derive(Clone, Debug, Default)]
pub struct Files {
    pub seen: Option<PathBuf>,
    pub history: Option<PathBuf>,
}

pub struct Work {
    settings: Arc<Settings>,
    tell: Tell,
    files: Files,
    crowd: Crowd,
    mine: BTreeMap<u64, Mine>,
    seen: Seen,
    /// Something is worth saving since.
    unsaved: Option<Time>,
    last_advert: Option<Time>,
    /// Pairing lights: model, first and last message, how many.
    flashing: Option<(u16, Time, Time, u32)>,
    pub radio: Radio,
    pub restarts: u32,
    shown: PodsView,
}

fn keys_of(settings: &Settings, address: u64) -> (Option<String>, Option<String>) {
    let p = settings.pair(address);
    (p.identity_key, p.battery_key)
}

impl Work {
    pub fn new(settings: Arc<Settings>, tell: Tell, files: Files) -> Work {
        let seen = files.seen.as_deref().map(Seen::load).unwrap_or_default();
        Work {
            crowd: Crowd::new(settings.pods.nearest),
            settings,
            tell,
            files,
            mine: BTreeMap::new(),
            seen,
            unsaved: None,
            last_advert: None,
            flashing: None,
            radio: Radio::Unknown,
            restarts: 0,
            shown: PodsView::default(),
        }
    }

    pub fn settings(&mut self, now: Time, s: Arc<Settings>) {
        self.settings = s;
        self.crowd.nearest = self.settings.pods.nearest;
        let mut changed = vec![];
        for (a, m) in &mut self.mine {
            let t = keys_of(&self.settings, *a);
            if t != m.texts {
                (m.keys, m.texts, m.opened) = (Keys::new(t.0.as_deref(), t.1.as_deref()), t, HashMap::new());
                changed.push(*a);
            }
        }
        if !changed.is_empty() {
            let mine = &self.mine;
            self.crowd.keys_changed(now, &changed, &|p, sender| mine.get(&p).and_then(|m| m.keys.mine(sender)));
        }
    }

    /// All headphones that are set up on this PC. Only Apple's and Beats' send adverts.
    pub fn headsets(&mut self, now: Time, all: &[Headset]) {
        let apple: Vec<&Headset> = all.iter().filter(|h| h.vendor == APPLE && h.address != 0).collect();
        self.keep_all();
        self.mine.retain(|a, _| apple.iter().any(|h| h.address == *a));
        for h in &apple {
            match self.mine.get_mut(&h.address) {
                Some(m) => {
                    m.head = (*h).clone();
                    m.linked = m.linked.or(Some(now)).filter(|_| h.connected);
                }
                None => {
                    let mut kept = self.seen.pairs.get(&address_key(h.address)).map(|s| s.kept.clone()).unwrap_or_default();
                    if kept.model != h.product {
                        kept = crate::state::Kept { model: h.product, ..Default::default() };
                    }
                    let texts = keys_of(&self.settings, h.address);
                    let pair = Pair::new(h.address, kept, now);
                    self.mine.insert(h.address, Mine { head: (*h).clone(), row: pair.row(), pair, keys: Keys::new(texts.0.as_deref(), texts.1.as_deref()), texts, opened: HashMap::new(), met: None, linked: h.connected.then_some(now), playing: false, case: None });
                }
            }
        }
        let list: Vec<_> = apple.iter().map(|h| (h.address, h.product, h.connected)).collect();
        let seen = &self.seen;
        self.crowd.pairs(now, &list, |a| seen.pairs.get(&address_key(a)).map(|s| s.memory).unwrap_or_default());
    }
    pub fn we_play(&mut self, now: Time, address: u64, playing: bool) {
        if let Some(m) = self.mine.get_mut(&address) {
            m.playing = playing;
        }
        self.crowd.we_play(now, address, playing);
    }

    /// One pair can have its own warning for a low battery.
    fn wishes(s: &Settings, address: u64) -> Wishes {
        Wishes { low: s.low(address), full: s.pods.full, uneven: s.pods.uneven }
    }

    pub fn advert(&mut self, now: Time, sender: u64, signal: i16, data: &[u8]) {
        if signal <= GONE {
            return self.crowd.gone(now, sender);
        }
        match advert::read(data) {
            Some(Message::Status(a)) => self.status(now, sender, signal, &a),
            Some(Message::Case(sealed)) => {
                let mut events = vec![];
                for (address, m) in &mut self.mine {
                    if let Some(c) = m.keys.open_case(&sealed) {
                        let w = Self::wishes(&self.settings, *address);
                        (self.last_advert, m.case) = (Some(now), Some(now));
                        m.pair.take_case(now, &c, &w, &mut events);
                        break;
                    }
                }
                self.send(events);
            }
            Some(Message::Pairing { model, address }) => self.pairing(now, signal, model, address),
            None => {}
        }
    }

    fn status(&mut self, now: Time, sender: u64, signal: i16, a: &advert::Advert) {
        self.last_advert = Some(now);
        self.try_keys(now, sender, a);
        let mine = &self.mine;
        let whose = self.crowd.hear(now, sender, signal, a, &|p, sender| mine.get(&p).and_then(|m| m.keys.mine(sender)));
        for p in self.crowd.taken_back() {
            if let Some(m) = self.mine.get_mut(&p) {
                base::say!("pods", "{}: another pair of this model is here, too, so nothing is taken for it", base::log::mask(p));
                m.pair.take_back();
            }
        }
        let Some(p) = whose else { return };
        let w = Self::wishes(&self.settings, p);
        let (sure, alone, ignored) = (self.crowd.sure(p), self.crowd.alone(p, now), self.settings.pair(p).ignore);
        let Some(m) = self.mine.get_mut(&p) else { return };
        let since = self.crowd.since(p);
        if m.met != since {
            m.met = since;
            base::say!("pods", "{}: heard, {sure:?}, {signal} dBm", base::log::mask(p));
            m.pair.meet(now);
        }
        let exact = a.sealed.filter(|_| m.keys.can_open()).and_then(|s| m.keys.open(&s)).filter(|e| agrees(e, a));
        let mut events = vec![];
        let said = Said { sender, advert: a, exact, sure: if ignored { Sure::No } else { sure }, linked: m.linked.is_some_and(|l| now.saturating_sub(l) >= SETTLED), alone };
        m.pair.take(now, said, &w, &mut events);
        self.send(events);
        self.note(now);
    }

    /// Changes of the battery go to the history and are remembered.
    fn note(&mut self, now: Time) {
        for (p, m) in &mut self.mine {
            let row = m.pair.row();
            // In the first seconds it can still turn out to be somebody else's.
            let settled = self.crowd.sure(*p) == Sure::Certain || self.crowd.since(*p).is_some_and(|t| now.saturating_sub(t) >= UNSURE);
            if row == m.row || !settled {
                continue;
            }
            m.row = row;
            self.unsaved.get_or_insert(now);
            if self.settings.pods.history && !self.settings.pair(*p).ignore
                && let Some(f) = &self.files.history
                && let Err(e) = history::add(f, &history::line(m.pair.heard().unwrap_or(now), *p, &row))
            {
                base::say!("pods", "the history couldn't be written: {e}");
            }
        }
    }

    /// A pair can have only the key for its battery. If that opens messages from a sender again and again, the sender is found, too.
    fn try_keys(&mut self, now: Time, sender: u64, a: &advert::Advert) {
        let Some(sealed) = a.sealed else { return };
        for (p, m) in self.mine.iter_mut().filter(|(_, m)| m.head.product == a.model && m.keys.can_open() && m.texts.0.is_none()) {
            if m.opened.len() > 50 {
                m.opened.clear();
            }
            if m.opened.insert(sender, sealed) != Some(sealed)
                && let Some(e) = m.keys.open(&sealed)
            {
                self.crowd.opened(now, sender, *p, agrees(&e, a));
            }
        }
    }

    /// AirPods whose light flashes want to be set up. A card for them only if they are close and really not known here (1.13).
    fn pairing(&mut self, now: Time, signal: i16, model: u16, address: Option<u64>) {
        let known = self.mine.iter().any(|(a, m)| match address {
            Some(x) => x == *a,
            None => m.head.product == model,
        });
        if known || !self.settings.pods.new_pair_card || signal < -60 {
            return;
        }
        let f = match self.flashing {
            Some((m, first, last, n)) if m == model && now.saturating_sub(last) <= Duration::from_secs(10) => (m, first, now, n + 1),
            _ => (model, now, now, 1),
        };
        self.flashing = Some(f);
        let day = |t: u64| t / 86_400;
        let asked = self.seen.offered.get(&model).is_some_and(|t| day(*t) == day(now.as_secs()));
        if f.3 >= 2 && !asked {
            self.seen.offered.insert(model, now.as_secs());
            self.unsaved.get_or_insert(now);
            self.send(vec![PodsEvent::NewPair(advert::model_name(model))]);
        }
    }

    /// What time alone changes. Says how long nothing will happen by itself, `None` = for ever.
    pub fn tick(&mut self, now: Time) -> Option<Duration> {
        self.crowd.tick(now);
        let mut next = (!self.crowd.idle()).then_some(now + Duration::from_secs(if self.crowd.nearby(now) > 0 { 2 } else { 15 }));
        let mut events = vec![];
        for (p, m) in &mut self.mine {
            let may = self.crowd.sure(*p) >= Sure::Likely && !self.settings.pair(*p).ignore;
            if let Some(t) = m.pair.tick(now, may, &mut events) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
            if m.pair.heard().is_some_and(|h| now.saturating_sub(h) >= SILENT) {
                m.pair.silent();
            }
        }
        self.send(events);
        self.note(now);
        if let Some(u) = self.unsaved {
            if now.saturating_sub(u) >= SAVE {
                self.save();
            } else {
                next = Some(next.map_or(u + SAVE, |n| n.min(u + SAVE)));
            }
        }
        next.map(|n| n.saturating_sub(now).max(Duration::from_millis(20)))
    }

    fn send(&self, events: Vec<PodsEvent>) {
        for e in events {
            base::say!("pods", "{}", said(&e));
            (self.tell)(Event::Pods(e));
        }
    }

    /// This PC plays to worn buds over such a weak connection that the music needs the radio more than we do. `now`: is it so already?
    /// Then it has to get clearly better first.
    pub fn needs_the_radio(&self, now: bool) -> bool {
        let weak = if now { -72 } else { -80 };
        self.mine.iter().any(|(p, m)| m.head.connected && m.playing && m.pair.worn() && self.crowd.signal(*p).is_some_and(|s| s < weak))
    }
    /// Is there anybody to listen for? Without AirPods or Beats on this PC the radio is left in peace, unless new ones are to be noticed.
    pub fn wanted(&self) -> bool {
        !self.mine.is_empty() || self.settings.pods.new_pair_card
    }
    /// Somebody of ours is connected here, so its messages have to arrive.
    pub fn expects(&self) -> bool {
        self.mine.values().any(|m| m.head.connected && about(m.head.product).tells)
    }

    fn keep_all(&mut self) {
        for (a, m) in &self.mine {
            self.seen.pairs.insert(address_key(*a), SeenPair { kept: m.pair.kept.clone(), memory: self.crowd.memory(*a) });
        }
    }
    pub fn save(&mut self) {
        self.unsaved = None;
        self.keep_all();
        if let Some(f) = &self.files.seen {
            self.seen.save(f);
        }
    }

    pub fn view(&self, now: Time) -> PodsView {
        let mut pairs: Vec<PairView> = self
            .mine
            .iter()
            .filter(|(a, _)| !self.settings.pair(**a).ignore)
            .map(|(a, m)| {
                let own = self.settings.pair(*a);
                let name = own.name.filter(|n| !n.trim().is_empty()).or(Some(m.head.name.clone()).filter(|n| !n.trim().is_empty())).unwrap_or(advert::model_name(m.head.product));
                let sure = if m.case.is_some_and(|c| now.saturating_sub(c) <= SILENT) { Sure::Certain } else { self.crowd.sure(*a) };
                let mut v = m.pair.view(name, own.colour, sure, self.crowd.signal(*a));
                v.minutes_left = v.minutes_left.filter(|_| self.settings.pods.history);
                v
            })
            .collect();
        // The one in use first.
        pairs.sort_by_key(|v| (!self.mine[&v.address].head.connected, std::cmp::Reverse(v.heard), v.address));
        PodsView { radio: self.radio, pairs, nearby: self.crowd.nearby(now), last_advert: self.last_advert.map(|t| UNIX_EPOCH + t), restarts: self.restarts }
    }
    /// The view, and whether somebody who looks at it sees something new.
    pub fn publish(&mut self, now: Time) -> (PodsView, bool) {
        let v = self.view(now);
        let new = seen_by_eye(&v) != self.shown;
        if new {
            self.shown = seen_by_eye(&v);
        }
        (v, new)
    }
    pub fn tell(&self, e: PodsEvent) {
        (self.tell)(Event::Pods(e));
    }
    pub fn describe(&self, now: Time) -> Vec<String> {
        self.crowd.describe(now)
    }
}

/// Times and signal change with every message. Nobody has to draw anything because of that.
fn seen_by_eye(v: &PodsView) -> PodsView {
    let mut v = v.clone();
    v.last_advert = None;
    for p in &mut v.pairs {
        (p.heard, p.signal) = (None, None);
        for b in [&mut p.left, &mut p.right, &mut p.case, &mut p.whole].into_iter().flatten() {
            b.at = UNIX_EPOCH;
        }
    }
    v
}

/// The exact values have to say the same as the open ones, or it was the wrong key.
fn agrees(e: &Exact, a: &advert::Advert) -> bool {
    let (talking, other) = if a.whole.is_some() { (a.whole, None) } else if a.from_left { (a.left.level, a.right.level) } else { (a.right.level, a.left.level) };
    let mut same = 0;
    for (x, y) in [(e.talking, talking), (e.other, other), (e.case, a.case)] {
        if let (Some(x), Some(y)) = (x, y) {
            if (x.0 / 10 * 10).abs_diff(y.0) > 10 {
                return false;
            }
            same += 1;
        }
    }
    same > 0
}

/// For the log: no addresses.
fn said(e: &PodsEvent) -> String {
    use base::log::mask;
    match e {
        PodsEvent::Changed => "changed".into(),
        PodsEvent::CaseOpened(a) => format!("{}: case opened", mask(*a)),
        PodsEvent::CaseClosed(a) => format!("{}: case closed", mask(*a)),
        PodsEvent::TakenOut(a) => format!("{}: taken out", mask(*a)),
        PodsEvent::Ears { address, before, now } => format!("{}: ears {:?} {:?}, before {:?} {:?}", mask(*address), now.left, now.right, before.left, before.right),
        PodsEvent::BatteryLow { address, parts } => format!("{}: battery low {parts:?}", mask(*address)),
        PodsEvent::BatteryFull(a) => format!("{}: full", mask(*a)),
        PodsEvent::Uneven { address, part } => format!("{}: {part:?} is weak or not seated", mask(*address)),
        PodsEvent::NewPair(m) => format!("{m} nearby that aren't set up here"),
    }
}

#[cfg(test)]
mod days;
#[cfg(test)]
mod tests;
