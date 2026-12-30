//! What is worth a card or a note. Few, short, never two at once, and never while a game, a film or a presentation fills the screen,
//! except what the person asked for with a key.
use super::{Ctx, From, In, Out, Times, link::Link, s};
use crate::texts::{self, Broken};
use base::{
    Cmd, Db, Event,
    hub::Show,
    loud::{By, LoudCmd, LoudEvent},
    media::MediaEvent,
    pods::{Part, PodsEvent, Sure},
    settings::{CallMode, MyMic},
    sound::{Drop, SoundCmd, SoundEvent, Why as Reason},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default)]
struct Bar {
    /// Windows' new volume, 0 to 1. The view may not know it yet.
    to: Option<f32>,
    /// What was asked for just now. The view may not know that either.
    mute: Option<bool>,
    /// Our own "louder" and "quieter" move the limit: so many steps, and where it was before them.
    step: Option<(i32, Option<Db>)>,
    /// Somebody turned Windows up.
    louder: bool,
    /// Windows shows this itself. It's only worth a word when nothing gets louder by it.
    if_in_vain: bool,
    asked: bool,
}

const DAY: Duration = s(24 * 3600);

#[derive(Default)]
pub struct Notes {
    /// What is on the screen, and until when.
    on: Option<(Show, Instant)>,
    /// Worth telling, but not now.
    held: Vec<(Show, Instant)>,
    again: Option<Instant>,
    /// When something was said the last time.
    said: BTreeMap<String, Instant>,
    began: Option<Instant>,
    /// Connected before we were there: no news.
    before_us: BTreeSet<u64>,
    lost: BTreeMap<u64, Instant>,
    /// A new output is told a moment later: when headphones came or went, their own note says enough.
    output: Option<(String, Instant)>,
    came_or_went: Option<Instant>,
    /// They stopped. In a moment it's known whether they moved to the phone or into the case.
    drop: Option<(Drop, Instant)>,
    /// The person's limit, as it was at the last look.
    limit: Option<Db>,
    /// A volume bar to show as soon as the view knows the new loudness, too, and at this moment at the latest.
    bar: Option<(Bar, Instant)>,
    output_by: Option<(From, Instant)>,
    /// What the sound went to when somebody pressed "Fix sound". Afterwards the headphones may be gone.
    broken: Broken,
    /// Headphones without adverts, warned about already.
    low: BTreeSet<u64>,
}

fn rank(x: &Show) -> u8 {
    match x {
        Show::SoundSystemGone => 9,
        Show::Case(_) | Show::AskConnect(_) | Show::Moved(_) | Show::ConnectFailed(..) | Show::CallQuality { offer_mic: Some(_), .. } => 7,
        Show::BatteryLow { .. } | Show::Dropped(_) | Show::Fixed { .. } | Show::Say(_) => 6,
        Show::CallQuality { .. } | Show::NewPair(_) | Show::MicMuted(_) => 5,
        Show::Connected(_) | Show::Disconnected(_) => 4,
        Show::OutputChanged { .. } => 2,
        Show::Volume { .. } => 1,
        _ => 3,
    }
}
fn about(x: &Show) -> Option<u64> {
    match x {
        Show::Case(a) | Show::AskConnect(a) | Show::Connected(a) | Show::Disconnected(a) | Show::Moved(a) | Show::ConnectFailed(a, _) | Show::BatteryFull(a) => Some(*a),
        Show::BatteryLow { address, .. } | Show::Uneven { address, .. } => Some(*address),
        _ => None,
    }
}
/// Roughly how long it stays.
fn lasts(x: &Show, card: u32) -> Duration {
    match x {
        Show::Case(_) | Show::AskConnect(_) | Show::NewPair(_) => s(card as u64),
        Show::Moved(_) | Show::CallQuality { offer_mic: Some(_), .. } | Show::Update(_) => s(10),
        Show::Volume { .. } => Duration::from_millis(1500),
        _ => s(5),
    }
}
/// Still worth it after the film.
fn can_wait(x: &Show) -> bool {
    matches!(x, Show::BatteryLow { .. } | Show::Update(_) | Show::CallQuality { .. })
}
/// And is it still true by then?
fn still(x: &Show, c: &Ctx) -> bool {
    match x {
        Show::BatteryLow { address, .. } => c.w.connected(*address) && !c.w.battery(*address).is_some_and(|b| b.1),
        Show::CallQuality { .. } => c.w.sound.in_call_quality.is_some(),
        _ => true,
    }
}

impl Notes {
    pub fn times(&self) -> Times {
        vec![self.again, self.output.as_ref().map(|o| o.1), self.drop.as_ref().map(|d| d.1), self.bar.map(|b| b.1)]
    }

    fn due(&self, what: &str, at: Instant, gap: Duration) -> bool {
        self.said.get(what).is_none_or(|t| at - *t >= gap)
    }
    /// Shows the same thing at most once in this time. What nobody could see doesn't count.
    fn once(&mut self, c: &Ctx, what: &str, gap: Duration, x: Show, out: &mut Vec<Out>) {
        if self.due(what, c.at(), gap) && self.shown(c, x, false, out) {
            self.said.insert(what.into(), c.at());
        }
    }

    /// `asked` = with a key, a click or a script, a moment ago: that is always answered.
    pub fn want(&mut self, c: &Ctx, x: Show, asked: bool, out: &mut Vec<Out>) {
        self.shown(c, x, asked, out);
    }
    /// `true` = it's on the screen now.
    fn shown(&mut self, c: &Ctx, x: Show, asked: bool, out: &mut Vec<Out>) -> bool {
        let now = c.at();
        if !asked {
            if c.resting {
                return false;
            }
            // Two answers about the same pair: the newer one is the better one.
            let on = self.on.as_ref().filter(|(_, until)| now < *until);
            let below = on.is_some_and(|(o, _)| rank(&x) < rank(o) && (about(o).is_none() || about(o) != about(&x)));
            // The card of the open case has the same button.
            if on.is_some_and(|(o, until)| matches!((&x, o), (Show::AskConnect(a), Show::Case(b)) if a == b) && *until > now + s(2)) {
                return false;
            }
            if below || c.locked || (c.bad)(&x, false) {
                if can_wait(&x) {
                    self.held.retain(|(h, _)| std::mem::discriminant(h) != std::mem::discriminant(&x));
                    self.held.push((x, now));
                    self.again = Some(now + s(30));
                }
                return false;
            }
        }
        self.on = Some((x.clone(), now + lasts(&x, c.w.settings.pods.card_seconds)));
        out.push(Out::Show(x, asked));
        true
    }

    pub fn step(&mut self, c: &Ctx, i: &In, link: &Link, out: &mut Vec<Out>) {
        let (w, now) = (c.w, c.at());
        if self.began.is_none() && !w.sound.headsets.is_empty() {
            self.began = Some(now);
            self.before_us = w.sound.headsets.iter().filter(|h| h.connected).map(|h| h.address).collect();
        }
        match i {
            In::Show(x) => self.want(c, x.clone(), true, out),
            In::Found(x) => self.want(c, x.clone(), false, out),
            // Windows' volume may stay where it is, so no event tells when it's done, only the view. It can be done by now, so what counts is
            // the limit that we saw last.
            In::Asked(Cmd::Loud(LoudCmd::Step(n)), From::Key | From::Icon | From::Line) => {
                self.bar = Some((Bar { step: Some((*n, self.limit)), asked: true, ..Default::default() }, now + Duration::from_millis(400)));
            }
            In::Asked(Cmd::Loud(LoudCmd::MuteOutput(m)), From::Icon | From::Line) => self.bar = Some((Bar { mute: Some(*m), asked: true, ..Default::default() }, now)),
            In::Asked(Cmd::Sound(SoundCmd::Output(_) | SoundCmd::NextOutput), from) => self.output_by = Some((*from, now)),
            In::Asked(Cmd::Sound(SoundCmd::Fix), _) => {
                let a = w.on().or_else(|| w.sound.headsets.iter().find(|h| h.connected).map(|h| h.address));
                self.broken = match a {
                    _ if w.sound.dead => Broken::Windows,
                    None => Broken::Speakers,
                    Some(a) if w.pair(a).is_some_and(|p| p.whole.is_none()) => Broken::Buds,
                    Some(_) => Broken::Headphones,
                };
            }
            In::Locked(false) => self.again = Some(now),
            In::Event(e, hands) => self.event(c, e, *hands, link, out),
            _ => {}
        }

        self.volume_bar(c, out);
        self.limit = w.loud.output.as_ref().and_then(|o| o.limit);
        if let Some((name, _)) = self.output.take_if(|o| now >= o.1) {
            self.want(c, Show::OutputChanged { name }, false, out);
        }
        if let Some((d, _)) = self.drop.take_if(|d| now >= d.1) {
            // In the case, or lying on the table: they were put away.
            let put_away = c.worn(d.address) == Some(false) || w.pair(d.address).is_some_and(|p| p.in_case);
            if !put_away {
                self.once(c, "dropped", s(600), Show::Dropped(d), out);
            }
        }
        self.windows_battery(c, out);

        if self.again.is_some_and(|t| now >= t) {
            self.again = None;
            self.held.retain(|(x, since)| now - *since < s(2 * 3600) && still(x, c));
            for (x, since) in std::mem::take(&mut self.held) {
                let n = self.held.len();
                self.want(c, x, false, out);
                if self.held.len() > n {
                    self.held[n].1 = since;
                }
            }
        }
    }

    fn event(&mut self, c: &Ctx, e: &Event, hands: bool, link: &Link, out: &mut Vec<Out>) {
        let (w, now, set) = (c.w, c.at(), &c.w.settings);
        let known = |a: &u64| !set.pair(*a).ignore;
        match e {
            Event::Pods(PodsEvent::CaseOpened(a)) if set.pods.card && known(a) => {
                if w.pair(*a).is_none_or(|p| p.sure <= Sure::Several) {
                    if w.pair(*a).is_some_and(|p| p.sure == Sure::Several) {
                        self.once(c, "several", s(12 * 3600), Show::Several, out);
                    }
                } else if w.on() == Some(*a) && w.playing() {
                    // They are in use here: no question to ask.
                    self.want(c, Show::Connected(*a), false, out);
                } else {
                    self.want(c, Show::Case(*a), false, out);
                }
            }
            Event::Pods(PodsEvent::BatteryLow { address, parts }) if set.pods.low.is_some() && known(address) => self.want(c, Show::BatteryLow { address: *address, parts: parts.clone() }, false, out),
            Event::Pods(PodsEvent::BatteryFull(a)) if set.pods.full && known(a) => self.want(c, Show::BatteryFull(*a), false, out),
            Event::Pods(PodsEvent::Uneven { address, part }) if set.pods.uneven && known(address) => self.want(c, Show::Uneven { address: *address, part: *part }, false, out),
            Event::Pods(PodsEvent::NewPair(model)) if set.pods.new_pair_card => self.once(c, "new pair", s(24 * 3600), Show::NewPair(model.clone()), out),

            Event::Sound(SoundEvent::Connected { address: a, .. }) => {
                self.came_or_went = Some(now);
                (self.output, self.drop) = (None, None);
                let at_start = self.before_us.remove(a) && self.began.is_some_and(|t| now - t < s(10));
                let short = self.lost.get(a).is_some_and(|t| now - *t < s(60));
                let clicked = link.was_clicked(*a, now);
                if set.pods.connected_note && known(a) && !at_start && (!short || clicked) && !link.suspicious(*a) {
                    self.want(c, Show::Connected(*a), clicked, out);
                }
            }
            Event::Sound(SoundEvent::Disconnected { address: a, .. }) => {
                self.came_or_went = Some(now);
                self.output = None;
                self.before_us.remove(a);
                self.lost.insert(*a, now);
                if link.was_sent_away(*a, now) {
                    self.want(c, Show::Disconnected(*a), true, out);
                }
            }
            Event::Sound(SoundEvent::ConnectFailed(a, why)) if link.was_clicked(*a, now) => self.want(c, Show::ConnectFailed(*a, why.clone()), true, out),
            Event::Sound(SoundEvent::CallQuality(_, program)) => {
                // Offered once a day at most. Without the offer, once a day for each program. Remembered in `told_of_calls`.
                let own = w.sound.mics.iter().find(|m| m.address.is_none()).map(|m| m.device.clone()).filter(|_| set.sound.my_mic == MyMic::Ask);
                let offer_mic = own.filter(|_| self.due("offer mic", now, DAY));
                let what = if offer_mic.is_some() { "offer mic".into() } else { format!("call {program}") };
                if offer_mic.is_some() || set.sound.call_quality_note {
                    self.once(c, &what, DAY, Show::CallQuality { program: program.clone(), offer_mic }, out);
                }
            }
            Event::Sound(SoundEvent::Dropped(d)) => {
                if link.was_sent_away(d.address, now) || !known(&d.address) {
                    return;
                }
                // Whenever a program opens their microphone, the sound stops for a second or two. The note about call quality says the
                // same, or the person doesn't want to hear about it. The list keeps every one.
                if let Reason::Microphone(program) = &d.why
                    && (!set.sound.call_quality_note || self.told_of_calls(program, now))
                {
                    return;
                }
                let mut d = d.clone();
                if d.why == Reason::Unknown {
                    if let Some((b, _)) = w.battery(d.address).filter(|b| b.0 <= 10) {
                        d.why = Reason::Battery(b);
                    } else if let Some(x) = w.pair(d.address).and_then(|p| p.signal).filter(|x| *x <= -80) {
                        d.why = Reason::WeakSignal(x);
                    }
                }
                let wait = if d.why == Reason::Gone { s(4) } else { Duration::ZERO };
                self.drop = Some((d, now + wait));
            }
            Event::Sound(SoundEvent::Fixed { step, ok }) => self.want(c, Show::Fixed { ok: *ok, text: texts::fixed(*ok, *step, self.broken) }, true, out),
            Event::Sound(SoundEvent::CallModeRefused { on, text }) => {
                // The switch shows what is true, and somebody says why.
                out.push(Out::CallMode(if *on { CallMode::Normal } else { CallMode::Off }));
                self.want(c, Show::Say(text.clone()), true, out);
            }
            Event::Sound(SoundEvent::SoundSystemGone) => self.once(c, "sound system", s(600), Show::SoundSystemGone, out),
            Event::Sound(SoundEvent::SoundSystemBack) if self.said.contains_key("sound system") => self.want(c, Show::Fixed { ok: true, text: texts::sound_back() }, false, out),
            Event::Sound(SoundEvent::OutputChanged { from, to, asked }) => {
                let recent = |x: Option<(From, Instant)>| x.filter(|x| now - x.1 < s(3)).map(|x| x.0);
                let name = w.sound.outputs.iter().find(|o| o.id == *to).map(|o| if o.device.is_empty() { o.name.clone() } else { o.device.clone() });
                let Some(name) = name.filter(|_| from.is_some()) else { return };
                match recent(self.output_by.take()) {
                    // The window or the menu has just shown it.
                    Some(From::Window | From::Menu) => {}
                    Some(_) => self.want(c, Show::OutputChanged { name }, true, out),
                    None if *asked || self.came_or_went.is_some_and(|t| now - t < s(3)) => {}
                    None if set.sound.output_note => self.output = Some((name, now + Duration::from_millis(1200))),
                    None => {}
                }
            }

            // Only muted is no turn: that's us, when the speakers stay silent while the sound moves.
            Event::Loud(LoudEvent::Volume { by: By::Person, from: before, to }) if before != to => {
                // Windows shows its own bar for keys, but nothing for a swipe on the stem.
                let (stem, louder) = (!hands && set.pods.volume_bar && w.on().is_some(), to > before);
                if stem || louder {
                    self.bar = Some((Bar { to: Some(*to), louder, if_in_vain: !stem, ..Default::default() }, now + Duration::from_millis(80)));
                }
            }
            Event::Media(MediaEvent::PhoneFailed(why)) => self.want(c, Show::Say(why.clone()), true, out),
            _ => {}
        }
    }

    /// The person has read today that this program switches to call quality.
    fn told_of_calls(&self, program: &str, now: Instant) -> bool {
        !self.due("offer mic", now, DAY) || !self.due(&format!("call {program}"), now, DAY)
    }

    fn volume_bar(&mut self, c: &Ctx, out: &mut Vec<Out>) {
        let Some(o) = &c.w.loud.output else { return self.bar = None };
        // The ends of our own scale: further than that no step goes.
        let (top, bottom) = (o.ceiling.map_or(o.loudest, |c| c.min(o.loudest)), o.quietest);
        let at_end = |n: i32| if n > 0 { o.number() >= top - 0.1 } else { o.number() <= bottom + 0.1 };
        let there = |b: &Bar| b.to.is_none_or(|to| (to - o.volume).abs() < 0.004) && b.step.is_none_or(|(n, was)| o.limit != was || at_end(n));
        let Some((b, _)) = self.bar.take_if(|(b, latest)| there(b) || c.at() >= *latest) else { return };
        let ceiling = match b.step {
            // Our own "louder" takes the limit along, up to the end of the scale.
            Some((n, _)) => n > 0 && at_end(n),
            None => b.louder && o.limit.is_some_and(|l| o.loudness >= l - 0.1),
        };
        if b.if_in_vain && !ceiling {
            return;
        }
        let (loudness, part) = match (b.step, o.limit) {
            // Windows' volume has nothing to do with this, so the bar shows where the limit stands on our own scale.
            (Some(_), Some(l)) => (l, ((l - o.quietest) / (o.loudest - o.quietest).max(1.0)).clamp(0.0, 1.0)),
            _ => (o.loudness, b.to.unwrap_or(o.volume)),
        };
        self.want(c, Show::Volume { loudness, part, muted: b.mute.unwrap_or(o.muted), ceiling, asked: b.asked }, b.asked, out);
    }

    /// Headphones that send no adverts: Windows knows their battery, but warns nobody.
    fn windows_battery(&mut self, c: &Ctx, out: &mut Vec<Out>) {
        for h in &c.w.sound.headsets {
            let Some(low) = c.w.settings.low(h.address) else { continue };
            let Some(b) = h.battery.filter(|_| c.w.pair(h.address).is_none_or(|p| p.lowest().is_none()) && !c.w.settings.pair(h.address).ignore) else { continue };
            if b > low.saturating_add(9) {
                self.low.remove(&h.address);
            } else if b <= low && h.connected && self.low.insert(h.address) {
                self.want(c, Show::BatteryLow { address: h.address, parts: vec![(Part::Whole, b)] }, false, out);
            }
        }
    }
}
