//! What an iPhone plays (1.7), and play, pause and skip on it. It comes from Apple's "Media Service" over Bluetooth LE, the one an Apple
//! Watch uses: https://developer.apple.com/library/archive/documentation/CoreBluetooth/Reference/AppleMediaService_Reference
//!
//! Only for an iPhone that is paired with this PC. Without one there is nothing here but one quiet listener for new devices.
//! Titles go to the panel and nowhere else.
use crate::{
    devices::{self, Note},
    players::aside,
};
use base::{
    held::IPHONE as HELD,
    lab::{Lab, lab},
    media::Player,
    say,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    Devices::Bluetooth::GenericAttributeProfile::*,
    Foundation::TypedEventHandler,
    Storage::Streams::{DataReader, DataWriter, IBuffer},
    core::*,
};

// What the phone talks about, and which of its values we want.
const PLAYER: u8 = 0;
const TRACK: u8 = 2;
const NAME: u8 = 0;
const PLAYBACK: u8 = 1;
const ARTIST: u8 = 0;
const TITLE: u8 = 2;
/// Set in a message that was too long for the radio.
const CUT: u8 = 1;
// What we can ask for.
const PLAY: u8 = 0;
const PAUSE: u8 = 1;
const TOGGLE: u8 = 2;
const NEXT: u8 = 3;
const PREVIOUS: u8 = 4;
/// Podcasts jump some seconds instead.
const FORWARD: u8 = 9;
const BACK: u8 = 10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plays {
    app: String,
    title: String,
    artist: String,
    playing: bool,
    /// What the player on the phone can do right now.
    can: Vec<u8>,
}
impl Plays {
    /// A message from the phone. If its value was cut off, this says which one to ask for.
    pub fn hear(&mut self, m: &[u8]) -> Option<(u8, u8)> {
        let [of, what, flags, value @ ..] = m else { return None };
        let cut = flags & CUT != 0;
        let v = String::from_utf8_lossy(value);
        // It can end in the middle of a letter.
        self.set(*of, *what, &if cut { format!("{}…", v.trim_end_matches('\u{FFFD}')) } else { v.into_owned() });
        cut.then_some((*of, *what))
    }
    pub fn set(&mut self, of: u8, what: u8, value: &str) {
        match (of, what) {
            (PLAYER, NAME) => self.app = value.into(),
            // State, speed and seconds: "1,1.0,23.4". 0 is paused, 2 and 3 are winding.
            (PLAYER, PLAYBACK) => self.playing = matches!(value.split(',').next().map(str::trim), Some("1" | "2" | "3")),
            (TRACK, ARTIST) => self.artist = value.into(),
            (TRACK, TITLE) => self.title = value.into(),
            _ => {}
        }
    }
    pub fn can(&mut self, commands: &[u8]) {
        self.can = commands.to_vec();
    }
    pub fn play_pause(&self) -> u8 {
        if self.can.contains(&TOGGLE) {
            TOGGLE
        } else if self.playing {
            PAUSE
        } else {
            PLAY
        }
    }
    pub fn skip(&self, n: i32) -> Option<u8> {
        let want = if n < 0 { [PREVIOUS, BACK] } else { [NEXT, FORWARD] };
        want.into_iter().find(|c| self.can.contains(c))
    }
    /// `None` = nothing to show.
    pub fn view(&self) -> Option<Player> {
        (!self.title.is_empty() || self.playing).then(|| Player {
            app: "iphone".into(),
            name: if self.app.is_empty() { "iPhone".into() } else { self.app.clone() },
            title: self.title.clone(),
            artist: self.artist.clone(),
            playing: self.playing,
            can_skip: self.skip(1).is_some() || self.skip(-1).is_some(),
        })
    }
}

// From here on it's Windows.

const SERVICE: u128 = 0x89d3502b_0f36_433a_8ef4_c502ad55f8dc;
const COMMAND: GUID = GUID::from_u128(0x9b3c81d8_57b1_4a8a_b8df_0e56f7ca51c2);
const UPDATE: GUID = GUID::from_u128(0x2f7cabce_808d_411f_9a0c_bb92ba96c102);
const ATTRIBUTE: GUID = GUID::from_u128(0xc6b2f38c_23ab_46d8_a6ab_a3a870bbd5d7);
/// Services of Bluetooth LE devices, in the device manager.
const LE: GUID = GUID::from_u128(0x6e3bb679_4372_40c8_9eaa_4509df260cd8);

pub enum In {
    /// Some Bluetooth LE device came or went.
    Changed,
    /// The service of a paired iPhone.
    Found(Option<String>),
    Linked(u32, Result<Link>),
    /// The phone is in reach, or not any more.
    Near(u32, bool),
    /// It will tell us everything from now on, or it won't.
    Ready(u32, bool),
    Told(u32, Vec<u8>),
    Can(u32, Vec<u8>),
    /// The whole of a value that had been cut off.
    Whole(u32, u8, u8, String),
}
type Post = Arc<dyn Fn(In) + Send + Sync>;

#[derive(Clone)]
pub struct Link {
    service: GattDeviceService,
    session: GattSession,
    command: GattCharacteristic,
    update: GattCharacteristic,
    /// Missing on some phones. Then long titles stay cut off.
    attribute: Option<GattCharacteristic>,
}

/// Written after Apple's description, but nobody has seen it with a real iPhone yet, and it would talk to one by itself. While it's
/// held back it runs only in the test mode, with `--lab-real bluetooth,iphone`. Otherwise it touches nothing at all.
fn allowed(held: bool, lab: &Lab) -> bool {
    lab.real_bluetooth() && (!held || lab.on() && lab.real.iter().any(|r| r == "iphone"))
}

pub struct Iphone {
    post: Post,
    path: Option<String>,
    link: Option<Link>,
    /// Tells news of this link from news of older ones.
    number: u32,
    plays: Plays,
    tries: u32,
    look: Option<Instant>,
    again: Option<Instant>,
    #[allow(dead_code)]
    note: Option<Note>,
}
impl Iphone {
    pub fn new(post: impl Fn(In) + Send + Sync + 'static) -> Iphone {
        Iphone::with(allowed(HELD, lab()), post)
    }
    fn with(on: bool, post: impl Fn(In) + Send + Sync + 'static) -> Iphone {
        let post: Post = Arc::new(post);
        let note = on
            .then(|| {
                let post = post.clone();
                Note::new(LE, move || post(In::Changed))
            })
            .flatten();
        let mut p = Iphone { post, path: None, link: None, number: 0, plays: Plays::default(), tries: 0, look: None, again: None, note };
        if on {
            p.look();
        }
        p
    }
    fn look(&mut self) {
        self.look = None;
        let post = self.post.clone();
        aside(move || post(In::Found(devices::with_service(&LE, SERVICE).into_iter().next())));
    }
    pub fn view(&self) -> Option<Player> {
        self.plays.view()
    }
    pub fn play_pause(&mut self) {
        self.tell_phone(self.plays.play_pause());
    }
    pub fn skip(&mut self, n: i32) {
        if let Some(c) = self.plays.skip(n) {
            self.tell_phone(c);
        }
    }
    fn tell_phone(&self, command: u8) {
        if let Some(l) = self.link.clone() {
            aside(move || {
                if let Err(e) = write(&l.command, &[command]) {
                    say!("media", "the iPhone didn't take the command: {:08X}", e.code().0);
                }
            });
        }
    }
    pub fn next(&self) -> Option<Instant> {
        [self.look, self.again].into_iter().flatten().min()
    }
    pub fn tick(&mut self) {
        let now = Instant::now();
        if self.look.is_some_and(|t| now >= t) {
            self.look();
        }
        if self.again.is_some_and(|t| now >= t) {
            self.again = None;
            self.go_on();
        }
    }
    /// The next step on the way to hearing from the phone.
    fn go_on(&mut self) {
        let (post, n) = (self.post.clone(), self.number);
        match (&self.link, self.path.clone()) {
            (Some(l), _) => {
                let l = l.clone();
                aside(move || {
                    let r = subscribe(&l);
                    if let Err(e) = &r {
                        say!("media", "the iPhone doesn't tell what it plays: {:08X}", e.code().0);
                    }
                    post(In::Ready(n, r.is_ok()));
                });
            }
            (None, Some(path)) => aside(move || {
                let r = link(&path, n, &post);
                post(In::Linked(n, r));
            }),
            _ => {}
        }
    }
    /// Later and later, and then not until it comes near again.
    fn later(&mut self) {
        self.tries += 1;
        self.again = (self.tries <= 5).then(|| Instant::now() + Duration::from_secs(5 << self.tries.min(5)));
    }
    pub fn hear(&mut self, i: In) {
        match i {
            // The services of one phone arrive one after the other.
            In::Changed => self.look = Some(Instant::now() + Duration::from_secs(2)),
            In::Found(p) => {
                if p == self.path {
                    return;
                }
                self.let_go();
                if p.is_some() {
                    say!("media", "an iPhone is paired with this PC");
                }
                self.path = p;
                self.go_on();
            }
            In::Linked(n, r) if n == self.number => match r {
                Ok(l) => {
                    let near = l.session.SessionStatus().is_ok_and(|s| s == GattSessionStatus::Active);
                    self.link = Some(l);
                    if near {
                        self.go_on();
                    }
                }
                Err(e) => {
                    say!("media", "the iPhone's media service can't be opened: {:08X}", e.code().0);
                    self.later();
                }
            },
            In::Linked(_, r) => {
                if let Ok(l) = r {
                    aside(move || release(l));
                }
            }
            In::Near(n, near) if n == self.number => {
                (self.tries, self.again) = (0, None);
                if near {
                    self.go_on();
                } else {
                    self.plays = Plays::default();
                }
            }
            In::Ready(n, ok) if n == self.number => {
                if ok {
                    self.tries = 0;
                } else {
                    self.later();
                }
            }
            In::Told(n, m) if n == self.number => {
                if let Some((of, what)) = self.plays.hear(&m)
                    && let Some(l) = self.link.clone()
                {
                    let post = self.post.clone();
                    aside(move || {
                        if let Ok(v) = whole(&l, of, what) {
                            post(In::Whole(n, of, what, v));
                        }
                    });
                }
            }
            In::Whole(n, of, what, v) if n == self.number => self.plays.set(of, what, &v),
            In::Can(n, c) if n == self.number => self.plays.can(&c),
            _ => {}
        }
    }
    fn let_go(&mut self) {
        self.number += 1;
        (self.plays, self.tries, self.again) = (Plays::default(), 0, None);
        if let Some(l) = self.link.take() {
            aside(move || release(l));
        }
    }
    pub fn stop(mut self) {
        self.let_go();
    }
}

fn release(l: Link) {
    let _ = l.session.SetMaintainConnection(false);
    let _ = l.service.Close();
}
fn link(path: &str, n: u32, post: &Post) -> Result<Link> {
    let service = GattDeviceService::FromIdAsync(&HSTRING::from(path))?.join()?;
    let find = |id: GUID| -> Result<GattCharacteristic> {
        let r = service.GetCharacteristicsForUuidAsync(id)?.join()?;
        r.Characteristics()?.GetAt(0)
    };
    let (command, update, attribute) = (find(COMMAND)?, find(UPDATE)?, find(ATTRIBUTE).ok());
    let told = |what: fn(u32, Vec<u8>) -> In| {
        let post = post.clone();
        TypedEventHandler::new(move |_, e: Ref<GattValueChangedEventArgs>| {
            post(what(n, bytes(&e.ok()?.CharacteristicValue()?)?));
            Ok(())
        })
    };
    command.ValueChanged(&told(In::Can))?;
    update.ValueChanged(&told(In::Told))?;
    let session = service.Session()?;
    let p = post.clone();
    session.SessionStatusChanged(&TypedEventHandler::new(move |_, e: Ref<GattSessionStatusChangedEventArgs>| {
        p(In::Near(n, e.ok()?.Status()? == GattSessionStatus::Active));
        Ok(())
    }))?;
    // Windows connects by itself whenever the phone is in reach. No asking again and again.
    session.SetMaintainConnection(true)?;
    Ok(Link { service, session, command, update, attribute })
}
/// Has to be done again after every connection.
fn subscribe(l: &Link) -> Result<()> {
    for c in [&l.update, &l.command] {
        done(c.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue::Notify)?.join()?)?;
    }
    write(&l.update, &[PLAYER, NAME, PLAYBACK])?;
    write(&l.update, &[TRACK, ARTIST, TITLE])
}
fn whole(l: &Link, of: u8, what: u8) -> Result<String> {
    let c = l.attribute.as_ref().ok_or(Error::empty())?;
    write(c, &[of, what])?;
    let r = c.ReadValueWithCacheModeAsync(windows::Devices::Bluetooth::BluetoothCacheMode::Uncached)?.join()?;
    done(r.Status()?)?;
    Ok(String::from_utf8_lossy(&bytes(&r.Value()?)?).into_owned())
}
fn write(c: &GattCharacteristic, v: &[u8]) -> Result<()> {
    let w = DataWriter::new()?;
    w.WriteBytes(v)?;
    done(c.WriteValueWithOptionAsync(&w.DetachBuffer()?, GattWriteOption::WriteWithResponse)?.join()?)
}
fn done(s: GattCommunicationStatus) -> Result<()> {
    if s == GattCommunicationStatus::Success { Ok(()) } else { Err(Error::from_hresult(HRESULT(0x8007_0000u32 as i32 | s.0))) }
}
fn bytes(b: &IBuffer) -> Result<Vec<u8>> {
    let mut v = vec![0u8; b.Length()? as usize];
    DataReader::FromBuffer(b)?.ReadBytes(&mut v)?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn says(of: u8, what: u8, flags: u8, value: &str) -> Vec<u8> {
        [&[of, what, flags], value.as_bytes()].concat()
    }
    #[test]
    fn a_song_on_the_phone() {
        let mut p = Plays::default();
        assert_eq!(p.view(), None);
        p.can(&[PLAY, PAUSE, TOGGLE, NEXT, PREVIOUS, 5, 6]);
        for m in [says(PLAYER, NAME, 0, "Music"), says(PLAYER, PLAYBACK, 0, "1,1.0,12.345"), says(TRACK, ARTIST, 0, "Zażółć"), says(TRACK, TITLE, 0, "Gęślą jaźń")] {
            assert_eq!(p.hear(&m), None);
        }
        assert_eq!(p.view(), Some(Player { app: "iphone".into(), name: "Music".into(), title: "Gęślą jaźń".into(), artist: "Zażółć".into(), playing: true, can_skip: true }));
        assert_eq!((p.play_pause(), p.skip(1), p.skip(-1)), (TOGGLE, Some(NEXT), Some(PREVIOUS)));
        p.hear(&says(PLAYER, PLAYBACK, 0, "0,0.0,13.0"));
        assert!(!p.view().unwrap().playing);
    }
    #[test]
    fn a_long_title_comes_in_two_steps() {
        let mut p = Plays::default();
        // Cut off in the middle of the "ż".
        let mut m = says(TRACK, TITLE, CUT, "Bardzo długi tytuł, że");
        let at = m.len() - 2;
        m.truncate(at);
        assert_eq!(p.hear(&m), Some((TRACK, TITLE)));
        assert_eq!(p.view().unwrap().title, "Bardzo długi tytuł, …");
        p.set(TRACK, TITLE, "Bardzo długi tytuł, że hej");
        assert_eq!(p.view().unwrap().title, "Bardzo długi tytuł, że hej");
    }
    #[test]
    fn podcasts_jump_and_some_players_know_little() {
        let mut p = Plays::default();
        p.can(&[PLAY, PAUSE, FORWARD, BACK]);
        p.hear(&says(PLAYER, PLAYBACK, 0, "1,1.5,100"));
        assert_eq!((p.skip(1), p.skip(-1), p.play_pause()), (Some(FORWARD), Some(BACK), PAUSE));
        p.hear(&says(PLAYER, PLAYBACK, 0, "0,0,100"));
        assert_eq!(p.play_pause(), PLAY);
        p.can(&[]);
        assert_eq!((p.skip(1), p.play_pause()), (None, PLAY));
    }
    #[test]
    fn held_back_means_that_nothing_happens() {
        let lab = |on: bool, real: &[&str]| Lab { dir: on.then(|| "x".into()), real: real.iter().map(|r| r.to_string()).collect(), ..Default::default() };
        // The person's app, and test copies.
        assert!(!allowed(true, &lab(false, &[])) && !allowed(true, &lab(true, &[])) && !allowed(true, &lab(true, &["bluetooth"])) && !allowed(true, &lab(true, &["iphone"])));
        assert!(allowed(true, &lab(true, &["bluetooth", "iphone"])));
        assert!(allowed(false, &lab(false, &[])) && !allowed(false, &lab(true, &[])));
        // Off: no listener, nothing to wait for, and the buttons lead nowhere.
        let (tx, rx) = std::sync::mpsc::channel();
        let mut p = Iphone::with(false, move |_| tx.send(()).unwrap());
        p.play_pause();
        p.skip(1);
        p.tick();
        assert!(p.note.is_none() && p.next().is_none() && p.view().is_none() && p.link.is_none());
        p.stop();
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }
    #[test]
    fn nonsense_does_no_harm() {
        let mut p = Plays::default();
        for m in [&[][..], &[0], &[0, 1], &[9, 9, 9, 9], &[0, 1, 0], &[0, 1, 0, 0xFF, 0xFE], &[2, 2, 1]] {
            p.hear(m);
        }
        assert_eq!(p.view().map(|v| v.playing), Some(false));
        // The player on the phone was closed: everything comes back empty.
        for (of, what) in [(PLAYER, NAME), (PLAYER, PLAYBACK), (TRACK, ARTIST), (TRACK, TITLE)] {
            p.hear(&says(of, what, 0, ""));
        }
        assert_eq!(p.view(), None);
    }
    #[test]
    fn windows_lists_the_service_where_we_look() {
        base::win::com();
        let s = GattDeviceService::GetDeviceSelectorFromUuid(GUID::from_u128(SERVICE)).unwrap().to_string().to_uppercase();
        assert!(s.contains("6E3BB679-4372-40C8-9EAA-4509DF260CD8") && s.contains("89D3502B-0F36-433A-8EF4-C502AD55F8DC"), "{s}");
    }
}
