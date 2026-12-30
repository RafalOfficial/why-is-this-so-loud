//! The phone's music through the PC (5.12): Windows plays the loudspeaker for a phone that is set up on this PC.
use crate::{
    devices::{self, Note},
    players::aside,
    rules::At,
};
use base::{
    lab::lab,
    log::mask,
    media::{MediaEvent, MediaView},
    say, t,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Audio::*,
    core::*,
};

/// Why it didn't work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    NoAnswer,
    /// Windows said no.
    Denied,
    Broken,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tell {
    NoAnswer,
    Denied,
    Broken,
    /// It did play, and we couldn't get it back.
    Stopped,
}
impl Tell {
    pub fn text(self) -> &'static str {
        match self {
            Tell::NoAnswer => t!("Your phone didn't answer. Is Bluetooth on there, and is it near?"),
            Tell::Denied => t!("Windows doesn't allow it right now. Maybe another program plays the phone's music already."),
            Tell::Broken => t!("That didn't work. Play something on the phone and try again."),
            Tell::Stopped => t!("Your phone's music stopped coming through."),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    /// The number tells this try from older ones.
    Open(String, u32),
    Close,
    Tell(Tell),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Off,
    Opening,
    Open(At),
    /// Try again at this time.
    Wait(At),
    /// The phone is out of the list, for example because Bluetooth is off. Wait for it until then.
    Away(At),
}

/// After a break: soon, then with growing patience. Phones come back from a tunnel, a PC from its sleep.
const AGAIN: [u64; 4] = [2, 6, 15, 30];
/// A connection that we got back and that ends again this soon was ended by somebody.
const SHORT: Duration = Duration::from_secs(30);
const AWAY: Duration = Duration::from_secs(120);

/// Decides about the one connection. No Windows in here.
#[derive(Debug, Default)]
pub struct Line {
    want: Option<String>,
    state: State,
    /// Tries since it last worked, or since the person asked.
    tries: usize,
    /// It has played since the person asked.
    played: bool,
    number: u32,
    out: Vec<Do>,
}
impl Line {
    pub fn take(&mut self) -> Vec<Do> {
        std::mem::take(&mut self.out)
    }
    pub fn wake(&self) -> Option<At> {
        match self.state {
            State::Wait(t) | State::Away(t) => Some(t),
            _ => None,
        }
    }
    /// The phone the person sees as switched on. Also while it's being connected or comes back.
    pub fn on(&self) -> Option<&String> {
        self.want.as_ref()
    }
    /// The person's button. The same phone again means "it sounds bad, start over".
    pub fn ask(&mut self, now: At, phone: Option<String>) {
        let was = self.state;
        if self.state != State::Off {
            self.out.push(Do::Close);
        }
        self.number += 1;
        let same = phone.is_some() && phone == self.want && matches!(was, State::Open(_));
        (self.want, self.state, self.tries, self.played) = (phone, State::Off, 0, false);
        if same {
            // Windows needs a breath between two connections with the same phone.
            self.state = State::Wait(now + Duration::from_millis(700));
        } else if self.want.is_some() {
            self.open();
        }
    }
    fn open(&mut self) {
        if let Some(id) = &self.want {
            self.number += 1;
            self.tries += 1;
            self.state = State::Opening;
            self.out.push(Do::Open(id.clone(), self.number));
        }
    }
    fn give_up(&mut self, why: Tell) {
        (self.want, self.state) = (None, State::Off);
        self.number += 1;
        self.out.extend([Do::Close, Do::Tell(why)]);
    }
    pub fn opened(&mut self, now: At, number: u32) {
        if number == self.number && self.state == State::Opening {
            self.state = State::Open(now);
            self.played = true;
        }
    }
    pub fn failed(&mut self, now: At, number: u32, why: Ended) {
        if number != self.number || self.state != State::Opening {
            return;
        }
        if self.played {
            return self.again(now);
        }
        // The person is looking at the button: two quick tries, then say it.
        match why {
            Ended::Denied => self.give_up(Tell::Denied),
            _ if self.tries < 2 => self.state = State::Wait(now + Duration::from_millis(1500)),
            Ended::NoAnswer => self.give_up(Tell::NoAnswer),
            Ended::Broken => self.give_up(Tell::Broken),
        }
    }
    /// It ended, and we didn't end it.
    pub fn closed(&mut self, now: At, number: u32) {
        let State::Open(since) = self.state else { return };
        if number != self.number {
            return;
        }
        if now.saturating_sub(since) < SHORT && self.tries > 1 {
            return self.give_up(Tell::Stopped);
        }
        if now.saturating_sub(since) >= SHORT {
            self.tries = 1;
        }
        self.again(now);
    }
    fn again(&mut self, now: At) {
        match AGAIN.get(self.tries.saturating_sub(1)) {
            Some(s) => {
                self.out.push(Do::Close);
                self.state = State::Wait(now + Duration::from_secs(*s));
            }
            None => self.give_up(Tell::Stopped),
        }
    }
    /// The phones that are there now.
    pub fn there(&mut self, now: At, phones: &[(String, String)]) {
        let Some(id) = &self.want else { return };
        match (phones.iter().any(|p| p.0 == *id), self.state) {
            (false, State::Away(_)) | (true, State::Opening | State::Open(_) | State::Wait(_)) => {}
            (false, _) if self.played => {
                self.number += 1;
                self.out.push(Do::Close);
                self.state = State::Away(now + AWAY);
            }
            (false, _) => {}
            (true, _) => {
                self.tries = 1;
                self.state = State::Wait(now + Duration::from_millis(1500));
            }
        }
    }
    pub fn tick(&mut self, now: At) {
        match self.state {
            State::Wait(t) if now >= t => self.open(),
            State::Away(t) if now >= t => self.give_up(Tell::Stopped),
            _ => {}
        }
    }
}

// From here on it's Windows.

pub enum In {
    /// Some Bluetooth sound device came or went.
    Changed,
    List(Vec<(String, String)>),
    Opened(u32, std::result::Result<AudioPlaybackConnection, Ended>),
    Closed(u32),
}
type Post = Arc<dyn Fn(In) + Send + Sync>;

pub struct Phones {
    post: Post,
    start: Instant,
    line: Line,
    list: Vec<(String, String)>,
    open: Option<AudioPlaybackConnection>,
    #[allow(dead_code)]
    note: Option<Note>,
    /// Look at the list again at this time: devices come in several pieces.
    look: Option<Instant>,
    events: Vec<MediaEvent>,
}
impl Phones {
    pub fn new(post: impl Fn(In) + Send + Sync + 'static) -> Phones {
        let post: Post = Arc::new(post);
        let real = lab().real_bluetooth();
        let mut p = Phones { note: real.then(|| Note::new(AUDIO, { let post = post.clone(); move || post(In::Changed) })).flatten(), post, start: Instant::now(), line: Line::default(), list: vec![], open: None, look: None, events: vec![] };
        if real {
            p.look();
        }
        p
    }
    fn look(&mut self) {
        self.look = None;
        let post = self.post.clone();
        aside(move || post(In::List(phones())));
    }
    pub fn ask(&mut self, phone: Option<String>) {
        if !lab().real_bluetooth() {
            return self.events.push(MediaEvent::WouldDo(if phone.is_some() { "play the phone's music through the PC" } else { "stop the phone's music" }.into()));
        }
        self.line.ask(self.start.elapsed(), phone);
        self.work();
    }
    pub fn hear(&mut self, i: In) {
        let now = self.start.elapsed();
        match i {
            In::Changed => self.look = Some(Instant::now() + Duration::from_millis(600)),
            In::List(l) => {
                if l.len() != self.list.len() {
                    say!("media", "{} phones could play through the PC", l.len());
                }
                self.list = l;
                self.line.there(now, &self.list);
            }
            In::Opened(n, Ok(c)) => {
                if n == self.line.number {
                    say!("media", "the phone's music comes through the PC");
                    self.open = Some(c);
                    self.line.opened(now, n);
                } else {
                    // The person has changed their mind meanwhile.
                    aside(move || drop(c.Close()));
                }
            }
            In::Opened(n, Err(why)) => {
                say!("media", "the phone can't be connected: {why:?}");
                self.line.failed(now, n, why);
            }
            In::Closed(n) => self.line.closed(now, n),
        }
        self.work();
    }
    pub fn next(&self) -> Option<Instant> {
        [self.look, self.line.wake().map(|t| self.start + t)].into_iter().flatten().min()
    }
    pub fn tick(&mut self) {
        if self.look.is_some_and(|t| Instant::now() >= t) {
            self.look();
        }
        self.line.tick(self.start.elapsed());
        self.work();
    }
    fn work(&mut self) {
        for d in self.line.take() {
            match d {
                Do::Open(id, n) => {
                    let post = self.post.clone();
                    aside(move || {
                        let r = open(&id, n, &post);
                        post(In::Opened(n, r));
                    });
                }
                Do::Close => {
                    if let Some(c) = self.open.take() {
                        aside(move || drop(c.Close()));
                    }
                }
                Do::Tell(w) => self.events.push(MediaEvent::PhoneFailed(w.text().into())),
            }
        }
    }
    pub fn show(&mut self, v: &mut MediaView) -> Vec<MediaEvent> {
        v.phone = self.line.on().cloned();
        if v.phones != self.list {
            v.phones = self.list.clone();
        }
        std::mem::take(&mut self.events)
    }
    pub fn stop(self) {
        if let Some(c) = self.open {
            // Otherwise the phone would go on playing into nothing.
            let _ = c.Close();
        }
    }
}

fn open(id: &str, n: u32, post: &Post) -> std::result::Result<AudioPlaybackConnection, Ended> {
    let r = (|| {
        let c = AudioPlaybackConnection::TryCreateFromId(&HSTRING::from(id))?;
        let p = post.clone();
        c.StateChanged(&TypedEventHandler::new(move |c: Ref<AudioPlaybackConnection>, _| {
            if c.ok()?.State()? == AudioPlaybackConnectionState::Closed {
                p(In::Closed(n));
            }
            Ok(())
        }))?;
        c.StartAsync()?.join()?;
        let r = c.OpenAsync()?.join()?;
        Ok::<_, Error>((c, r.Status()?, r.ExtendedError().unwrap_or_default()))
    })();
    match r {
        Ok((c, AudioPlaybackConnectionOpenResultStatus::Success, _)) => Ok(c),
        Ok((c, s, e)) => {
            say!("media", "opening the phone's music gave {} {:08X}", s.0, e.0);
            let _ = c.Close();
            Err(match s {
                AudioPlaybackConnectionOpenResultStatus::RequestTimedOut => Ended::NoAnswer,
                AudioPlaybackConnectionOpenResultStatus::DeniedBySystem => Ended::Denied,
                _ => Ended::Broken,
            })
        }
        Err(e) => {
            say!("media", "opening the phone's music failed: {:08X}", e.code().0);
            Err(Ended::Broken)
        }
    }
}

/// Everything that makes or takes sound, in the device manager.
const AUDIO: GUID = GUID::from_u128(0x6994ad04_93ef_11d0_a3cc_00a0c9223196);
/// The Bluetooth service of something that *has* music, like a phone. Headphones have 110B.
const SOURCE: u128 = 0x0000110a_0000_1000_8000_00805f9b34fb;

/// Phones that are set up on this PC, as `AudioPlaybackConnection` wants them: id and name.
fn phones() -> Vec<(String, String)> {
    devices::with_service(&AUDIO, SOURCE)
        .into_iter()
        .map(|p| {
            let address = devices::address(&p);
            let name = address.and_then(devices::name_of).unwrap_or_else(|| {
                say!("media", "a phone without a name: {}", address.map(mask).unwrap_or_default());
                t!("Phone").into()
            });
            (p, name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(n: u64) -> At {
        Duration::from_secs(n)
    }
    fn id() -> Option<String> {
        Some("phone".into())
    }
    fn list() -> Vec<(String, String)> {
        vec![("phone".into(), "My phone".into())]
    }
    /// Asked for at 0 s and open at 3 s.
    fn playing() -> Line {
        let mut l = Line::default();
        l.ask(s(0), id());
        assert_eq!(l.take(), [Do::Open("phone".into(), 2)]);
        l.opened(s(3), 2);
        assert_eq!((l.on(), l.wake()), (id().as_ref(), None));
        l
    }
    fn opened(l: &mut Line) -> u32 {
        match l.take().last() {
            Some(Do::Open(_, n)) => *n,
            x => panic!("{x:?}"),
        }
    }

    #[test]
    fn on_and_off() {
        let mut l = playing();
        l.ask(s(10), None);
        assert_eq!((l.take(), l.on(), l.wake()), (vec![Do::Close], None, None));
        // The end of it comes a moment later and is no surprise.
        l.closed(s(10), 2);
        assert_eq!(l.take(), []);
    }
    #[test]
    fn a_phone_that_doesn_t_answer() {
        let mut l = Line::default();
        l.ask(s(0), id());
        let n = opened(&mut l);
        l.failed(s(5), n, Ended::NoAnswer);
        assert!(l.take().is_empty() && l.on().is_some());
        l.tick(s(7));
        let n = opened(&mut l);
        l.failed(s(12), n, Ended::NoAnswer);
        assert_eq!((l.take(), l.on()), (vec![Do::Close, Do::Tell(Tell::NoAnswer)], None));
        // Windows says no: asking again doesn't help.
        l.ask(s(20), id());
        let n = opened(&mut l);
        l.failed(s(20), n, Ended::Denied);
        assert_eq!(l.take(), [Do::Close, Do::Tell(Tell::Denied)]);
    }
    #[test]
    fn changed_their_mind_while_it_was_connecting() {
        let mut l = Line::default();
        l.ask(s(0), id());
        let n = opened(&mut l);
        l.ask(s(1), None);
        l.take();
        l.opened(s(4), n);
        l.failed(s(4), n, Ended::Broken);
        assert_eq!((l.take(), l.on(), l.wake()), (vec![], None, None));
    }
    #[test]
    fn it_breaks_off_and_comes_back() {
        let mut l = playing();
        l.closed(s(500), 2);
        assert_eq!((l.take(), l.wake(), l.on()), (vec![Do::Close], Some(s(502)), id().as_ref()));
        l.tick(s(502));
        let n = opened(&mut l);
        l.failed(s(507), n, Ended::NoAnswer);
        l.take();
        l.tick(s(513));
        let n = opened(&mut l);
        l.opened(s(514), n);
        // An hour later it all starts from the beginning.
        l.closed(s(4000), n);
        assert_eq!(l.wake(), Some(s(4002)));
    }
    #[test]
    fn it_never_comes_back() {
        let mut l = playing();
        l.closed(s(500), 2);
        let (mut now, mut tries) = (500, 0);
        while let Some(t) = l.wake() {
            now = t.as_secs();
            l.take();
            l.tick(s(now));
            let n = opened(&mut l);
            tries += 1;
            l.failed(s(now + 5), n, Ended::Broken);
        }
        assert_eq!((l.take(), l.on(), tries), (vec![Do::Close, Do::Tell(Tell::Stopped)], None, 4));
        assert!(now < 600);
    }
    #[test]
    fn somebody_ends_it_on_the_phone_and_means_it() {
        let mut l = playing();
        l.closed(s(500), 2);
        l.take();
        l.tick(s(502));
        let n = opened(&mut l);
        l.opened(s(503), n);
        l.closed(s(508), n);
        assert_eq!((l.take(), l.on()), (vec![Do::Close, Do::Tell(Tell::Stopped)], None));
    }
    #[test]
    fn bluetooth_goes_off_and_on() {
        let mut l = playing();
        l.there(s(100), &[]);
        l.closed(s(100), 2);
        assert_eq!((l.take(), l.on(), l.wake()), (vec![Do::Close], id().as_ref(), Some(s(220))));
        l.there(s(150), &list());
        l.tick(s(152));
        let n = opened(&mut l);
        l.opened(s(155), n);
        assert!(l.on().is_some());
        // And once it stays away.
        l.there(s(200), &[]);
        l.take();
        l.tick(s(321));
        assert_eq!((l.take(), l.on()), (vec![Do::Close, Do::Tell(Tell::Stopped)], None));
    }
    #[test]
    fn it_stutters_so_they_press_it_again() {
        let mut l = playing();
        l.ask(s(50), id());
        assert_eq!((l.take(), l.on()), (vec![Do::Close], id().as_ref()));
        l.tick(s(51));
        let n = opened(&mut l);
        // The end of the old one arrives late.
        l.closed(s(51), 2);
        assert!(l.take().is_empty());
        l.opened(s(53), n);
        assert_eq!(l.wake(), None);
    }
    #[test]
    fn this_pc_can_be_asked() {
        // Whatever is set up here: no crash, and every phone has a name.
        assert!(phones().iter().all(|(i, n)| i.starts_with("\\\\?\\") && !n.is_empty()));
    }
}
