//! How loud is a program really? Takes its loudness every 100 ms, before its slider, and says where the slider belongs.
//! Three kinds, three speeds. Pure rules, no Windows and no clock in here.
use crate::meter::average;
use base::{Db, settings::Songs};
use std::collections::VecDeque;

mod song;
pub use song::Heard;
use song::Song;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The average over minutes. A shot must not take the footsteps after it along.
    Game,
    /// The loud parts count, so a quiet verse stays quieter than the chorus.
    Music,
    /// Browsers, videos, voices: quick after a pause or when it gets much louder, calm in between.
    Other,
    /// Windows' own pings: too short for anything but a memory.
    Pings,
}
impl Kind {
    /// What a program of this kind is taken for until we heard it, in LUFS.
    pub fn guess(self) -> Db {
        match self {
            Kind::Game => -18.0,
            Kind::Music | Kind::Other => -14.0,
            Kind::Pings => -20.0,
        }
    }
}

/// Quieter than this is background noise. It never teaches anything, or noise in pauses would get louder.
const FLOOR: Db = -45.0;
/// So far below the usual level it's a pause.
const GAP: Db = 20.0;
/// Louder than this isn't the noise of a pause any more, if it goes on.
const CONTENT: Db = -38.0;
/// Quieter than this is nothing at all.
const NOTHING: Db = -60.0;
/// Longer than this many pieces, and a loud moment isn't a moment any more.
const LONG: u32 = 3;
/// So many seconds after a loud moment the next one belongs to it.
const SOON: f32 = 5.0;
/// What goes on for longer than this without a pause, in seconds, is no talk but music.
const WORDS: f32 = 4.0;
/// One piece is 100 ms.
const PIECE: f32 = 0.1;

/// A loud moment: a door, an ad, a shot, or the beginning of a chorus.
#[derive(Clone, Copy, Debug)]
struct Before {
    /// What we believed before it.
    level: Db,
    /// Seconds since it began.
    age: f32,
    /// For so many pieces it has sounded like before again.
    back: u32,
    /// Made of bangs with nothing but silence between them.
    bangs: bool,
    /// Pieces that were loud since the first of these moments, and pieces that sounded like before.
    loud: u32,
    calm: u32,
}
impl Before {
    fn count(&mut self, l: Db) {
        if l > self.level + 6.0 {
            self.loud += 1;
        } else if l > self.level - 8.0 && l < self.level + 3.0 {
            self.calm += 1;
        }
    }
    /// It's there for most of the time. A laugh or an explosion now and then isn't.
    fn is_the_programme(&self) -> bool {
        self.loud >= 15 && self.loud * 10 >= self.calm * 7
    }
    /// After a door everything goes on at once. When it has been loud for longer, the whole last second has to be like before:
    /// between two beats of a chorus it's quiet as well.
    fn is_over(&self, last: &[Db; 10]) -> bool {
        if self.bangs {
            return self.back >= 3;
        }
        if self.age < 1.5 {
            return self.back >= 2 + (self.age * 2.0) as u32;
        }
        // Most of it, or the way down into a pause would count.
        let like = last.iter().filter(|l| **l > self.level - 8.0 && **l < self.level + 3.0).count();
        like >= 6 && average(last.iter().copied()).is_some_and(|a| a < self.level + 2.0)
    }
}

#[derive(Clone, Debug)]
pub struct Learner {
    pub kind: Kind,
    /// How the parts of a song are held.
    pub songs: Songs,
    held: Song,
    /// The watching thread has found no gap in it for some seconds. Words have gaps, also when somebody talks without a pause.
    pub full: bool,
    /// Loudness before the slider in LUFS, as we believe it now. `None` = never heard.
    heard: Option<Db>,
    /// Seconds of sound that taught us something. What came from the disk counts as a minute.
    pub seconds: f32,
    /// Sound since the last pause, at most 10 s.
    seg: VecDeque<Db>,
    /// The power of everything in the first three seconds, and of how many pieces. After a pause a voice begins with one word, and that says less.
    all: (f64, u32),
    pause: f32,
    /// Seconds since the last pause.
    run: f32,
    /// So much of this pause was silence.
    silence: f32,
    /// Seconds of sound left in which something much quieter is taken for something new, because it came after a silence.
    new: f32,
    /// Seconds of sound left in which something new is learned quickly.
    fresh: f32,
    /// A title just began: also a small difference counts.
    title: bool,
    /// Seconds of sound since a new song began. What was before that says nothing about it, so it's learned as if nobody knew the program.
    young: f32,
    /// A title was told, or music has stopped for a moment and there is sound again. The next piece is the first one of that.
    told: bool,
    /// How loud it was before that.
    old: Db,
    /// Seconds without a gap or a silence. After ten of them it's surely no talk, and what comes after a silence is the next song.
    smooth: f32,
    /// That was so when this pause began.
    song: bool,
    /// The watching thread has seen a stop. For so many pieces this recording may still say the same.
    stop: u32,
    /// Seconds of sound since this title began.
    since_title: f32,
    /// It suddenly got much louder.
    before: Option<Before>,
    /// The last loud moment that was over, how loud it was, and seconds since then.
    over: Option<(Before, Db, f32)>,
    /// How loud the last bang between two silences was, and for how many pieces it has sounded like before it since then.
    bang: Option<(Db, u32)>,
    /// How long it has been clearly quieter than believed.
    low: f32,
    /// Something louder or quieter began, and the slider is on its way there.
    settling: bool,
    /// It was something quieter. Otherwise it may only correct itself a little in that direction.
    quieter: bool,
    /// For so many pieces it has been much louder than believed.
    loud: u32,
    /// Seconds in which the slider may come back fast, after a loud moment.
    quick: f32,
    /// The last second.
    last: [Db; 10],
    /// The loudest piece of the ping that is playing.
    ping: Option<Db>,
    /// Something so quiet that it may be only noise, but it's all there is, see [`Learner::whisper`].
    faint: Option<Db>,
    /// Since a silence, or since the program began, there was nothing louder. For so many seconds it was that quiet, and before that it was
    /// silent for so long.
    alone: bool,
    quiet: f32,
    still: f32,
    /// Seconds in which the slider may still go fast, because a whisper is over and what comes now is as loud as we know it.
    awake: f32,
    /// The loud part that something quieter has followed: how loud it was, seconds since then, and whether it has come back. Then the quieter
    /// part is a verse.
    chorus: Option<(Db, f32, bool)>,
    /// So many pieces still have the end of something loud in them, because the recording comes behind. They don't teach anything.
    late: u32,
    /// A sound after a silence began this loud, by its meter alone. That counts for so many seconds, until its first pieces say more.
    began: Option<(Db, f32)>,
}

impl Learner {
    pub fn new(kind: Kind, known: Option<Db>) -> Learner {
        Learner {
            kind,
            songs: Songs::Today,
            held: Song::default(),
            full: true,
            heard: known,
            seconds: if known.is_some() { 60.0 } else { 0.0 },
            seg: VecDeque::new(),
            all: (0.0, 0),
            pause: 1.0,
            run: 0.0,
            silence: 1.0,
            new: 3.0,
            fresh: 0.0,
            title: false,
            young: if known.is_some() { 60.0 } else { 0.0 },
            told: false,
            old: 0.0,
            smooth: 0.0,
            song: false,
            stop: 0,
            since_title: f32::INFINITY,
            before: None,
            over: None,
            bang: None,
            low: 0.0,
            settling: false,
            quieter: false,
            loud: 0,
            quick: 0.0,
            last: [-120.0; 10],
            ping: None,
            faint: None,
            alone: true,
            quiet: 0.0,
            still: 0.0,
            awake: 0.0,
            chorus: None,
            late: 0,
            began: None,
        }
    }
    /// How loud the program is.
    pub fn heard(&self) -> Option<Db> {
        self.heard
    }
    /// The same, or how loud it is right now, if all there is is a whisper. That says nothing about the program.
    pub fn now(&self) -> (Option<Db>, bool) {
        (self.faint.or(self.heard), self.faint.is_some())
    }
    fn believed(&self) -> Db {
        self.heard.unwrap_or(self.kind.guess())
    }
    /// What the slider is set by.
    pub fn level(&self) -> Db {
        let l = self.faint.unwrap_or(self.believed());
        // After something loud it takes a second to be sure that it's over. Until then what goes on is 3 dB lower than before at most.
        let l = match self.before.filter(|_| self.faint.is_none()) {
            Some(o) if l > o.level + 3.0 && o.age < 3.0 => {
                // Between two beats it's quiet for longer than between two words.
                let n = if self.kind == Kind::Music { 3 } else { 2 };
                let now = self.last[..n].iter().copied().fold(-120.0, f32::max);
                // Fading out is something else.
                if now > o.level - 8.0 && self.last[0] > self.last[1] - 3.0 { l.min(now.max(o.level) + 3.0) } else { l }
            }
            _ => l,
        };
        self.began.map_or(l, |b| b.0.max(l))
    }
    /// A sound began after a silence, and its first moment was this loud. Much louder than anything we know of the program, and it counts at
    /// once: the guard alone would only hold its peaks. The first beat of a song or a hard consonant isn't that.
    pub fn begins(&mut self, l: Db) -> bool {
        let much = self.kind != Kind::Game && l > self.level() + 12.0;
        if much {
            self.began = Some((l, 0.5));
        }
        much
    }
    /// Something has begun a second ago, out of a silence or much louder than before, and this is how loud it has been since then.
    /// `full`: without gaps, so it's no words.
    pub fn believe(&mut self, l: Db, full: bool) {
        let b = self.believed();
        if self.faint.is_some() || self.heard.is_none() || l < CONTENT || self.kind == Kind::Pings {
            return;
        }
        if l > b + if full { 3.0 } else { 6.0 } {
            if l > b + 5.0 {
                self.louder(b);
            }
            (self.settling, self.quieter) = (true, false);
        } else if l < b - 6.0 && self.kind == Kind::Other && self.before.is_none() {
            (self.settling, self.awake, self.low) = (false, 1.0, 0.0);
        } else {
            return;
        }
        self.recent(10);
        self.returns(b, l);
        self.heard = Some(l);
    }
    /// Something far louder is over that hasn't been there for long, and this is how loud it is now. When that's like before, it's as before.
    /// A voice over music isn't that much louder, and there the music mustn't swell with every breath.
    pub fn ends(&mut self, now: Db) {
        let b = self.believed();
        if let Some(o) = self.before.filter(|o| o.age < 5.0 && b > o.level + 20.0 && now > o.level - 8.0 && now < o.level + 6.0) {
            self.heard = Some(o.level);
            (self.over, self.before) = (None, None);
            (self.loud, self.settling, self.quick, self.low, self.late) = (0, false, 0.6, 0.0, 2);
            self.seg.clear();
        }
    }
    /// The loud part is there again, so what was quieter was a verse.
    fn returns(&mut self, b: Db, to: Db) {
        if let Some(c) = self.chorus.as_mut().filter(|c| b < c.0 - 2.0 && to > c.0 - 2.0) {
            *c = (to, 0.0, c.1 < 60.0);
        }
    }
    /// Leave the slider alone when it's off by less than this.
    pub fn slack(&self) -> Db {
        if self.sings() {
            return 0.2;
        }
        if (self.faint.is_some() || self.settling || self.title || self.young < 4.0) && self.kind != Kind::Game { 0.5 } else if self.kind != Kind::Game && self.run > WORDS { 1.0 } else { 1.5 }
    }
    /// Speeds of the slider, up and down, in dB per second.
    pub fn speed(&self) -> (Db, Db) {
        match self.kind {
            _ if self.faint.is_some() || self.awake > 0.0 => (25.0, 60.0),
            Kind::Game => (0.5, 0.5),
            // A song that is held in one of the new ways moves its place in small steps by itself, and when a bang is over, it's back at once.
            _ if self.quick > 0.0 || self.before.is_some() || self.sings() => (130.0, 60.0),
            Kind::Music => (if self.fresh > 0.0 { 6.0 } else { 1.0 }, 30.0),
            // What begins after a silence begins low, so it has some way to go.
            Kind::Other | Kind::Pings if self.fresh > 0.0 && self.run < 1.0 => (80.0, 60.0),
            Kind::Other | Kind::Pings => (if self.fresh > 0.0 || self.settling { 25.0 } else { 3.0 }, 60.0),
        }
    }
    /// Somebody talks: there was a pause in it, and since then it hasn't gone on for long.
    fn words(&self) -> bool {
        self.run < WORDS && self.run + 0.15 < self.young
    }
    /// Quieter than this is a pause. A quiet verse after something hard, or the song after a blast, isn't one: it goes on.
    fn gap(&self, b: Db) -> Db {
        let b = if self.songs == Songs::Today && !self.held.is_known() { b } else { b.min(self.held.before().unwrap_or(b)).min(average(self.last.iter().copied()).unwrap_or(b)) };
        b - GAP
    }
    /// Music, and it's held in one of the two new ways.
    pub fn sings(&self) -> bool {
        self.kind != Kind::Game && (self.held.is_known() || self.songs != Songs::Today && !self.words())
    }
    /// This song is held at the place we know from the last time.
    pub fn is_known(&self) -> bool {
        self.held.is_known()
    }
    /// What plays may be so much louder than the limit for a moment. The loud parts of a song that keeps its own ups and downs get a little more, and
    /// one we know gets what it had the last time. `loud` is how loud it is right now. A blast is something else: `None`.
    pub fn grace(&self, loud: Db) -> Option<Db> {
        // What may be a bang is measured against what was there before it.
        let over = loud - self.held.before().unwrap_or(self.level());
        match self.held.highest() {
            Some(h) => (over < h + 1.5).then_some(h + 1.5),
            // Its loud parts, and not its beginning: after a silence nobody expects anything.
            None => (self.sings() && self.young > 1.0 && over < 8.0).then_some(3.5),
        }
    }
    /// See [`Song::sharp`].
    pub fn is_stranger(&mut self, now: Db) -> bool {
        self.held.sharp(now)
    }
    /// Something much louder has begun that may be over in a moment.
    pub fn is_bang(&self) -> bool {
        self.held.before().is_some()
    }
    /// What there is to remember about the song that plays.
    pub fn of_the_song(&self) -> Option<(u64, Heard)> {
        self.held.heard()
    }
    /// How songs are held, and whether they are to be known again. That only counts for "steady".
    pub fn ways(&mut self, songs: Songs, known: bool) {
        self.songs = songs;
        (self.held.remember, self.held.uses) = (known, known && songs == Songs::Steady);
    }
    /// Something new begins. `known` is what was learned about its channel or artist before.
    /// `song` is its number, and `again` what we remember of it.
    pub fn title(&mut self, known: Option<Db>, song: Option<u64>, again: Option<Heard>) {
        if self.kind == Kind::Game {
            return;
        }
        if let Some(k) = again.as_ref().and_then(|h| h.place()).filter(|_| self.held.uses).or(known) {
            self.heard = Some(k);
        }
        self.seg.clear();
        (self.before, self.over, self.bang) = (None, None, None);
        (self.faint, self.alone, self.quiet) = (None, true, 0.0);
        self.chorus = None;
        self.low = 0.0;
        self.fresh = if self.kind == Kind::Music { 8.0 } else { 3.0 };
        self.title = true;
        self.held.title(known, song, again);
        self.since_title = 0.0;
        self.told = true;
    }
    /// A new song has begun, with a new title or after a silence, and it counts for nothing how loud the one before was. Its first tenths of a
    /// second decide, and the slider is there at once. When it gets far louder after a quiet beginning, the watching thread takes care of that.
    fn starts(&mut self) {
        (self.old, self.young, self.told, self.all) = (self.believed(), 0.0, false, (0.0, 0));
        (self.before, self.over, self.bang, self.chorus) = (None, None, None, None);
        (self.settling, self.quieter, self.loud, self.low, self.late) = (false, false, 0, 0.0, 0);
        self.faint = None;
        self.seg.clear();
        self.held.stop();
        self.quick = 1.0;
    }
    /// Seconds since a new song began.
    pub fn young(&self) -> f32 {
        self.young
    }
    /// Music has stopped, and here is sound again: most likely the next song. On a full PC it only looks like that sometimes.
    pub fn again(&mut self) {
        self.stop = if matches!(self.kind, Kind::Other | Kind::Music) { 4 } else { 0 };
    }

    /// The loudness of the next 100 ms.
    pub fn piece(&mut self, l: Db) {
        self.began = self.began.map(|b| (b.0, b.1 - PIECE)).filter(|b| b.1 > 0.0);
        self.awake = (self.awake - PIECE).max(0.0);
        if let Some(c) = &mut self.chorus {
            c.1 += PIECE;
        }
        if self.late > 0 {
            self.late -= 1;
            return;
        }
        match self.kind {
            Kind::Pings => self.pings(l),
            Kind::Game => self.game(l),
            _ => self.program(l),
        }
    }
    /// What is so quiet may be only the noise of a room, and that teaches nothing: it would get louder in every pause. But when it begins
    /// after a silence and goes on, and nothing else comes, it's what is playing, a whispering video for example. Then it counts for as long
    /// as that's so. The first louder sound ends it, and what we knew about the program is still there.
    fn whisper(&mut self, l: Db) -> bool {
        let known = self.seconds > 0.0;
        if l < NOTHING {
            self.still += PIECE;
            if self.still >= 0.5 {
                (self.faint, self.alone, self.quiet) = (None, true, 0.0);
            }
            return false;
        }
        self.still = 0.0;
        if if known { l >= CONTENT || l >= self.believed() - GAP } else { l >= FLOOR } {
            if self.faint.is_some() {
                self.awake = 1.0;
            }
            (self.faint, self.alone, self.quiet) = (None, false, 0.0);
            return false;
        }
        // A game is quiet between two fights, too, and there the steps count as much as the shots.
        if !self.alone || known && self.kind == Kind::Game {
            return false;
        }
        self.quiet += PIECE;
        if self.quiet < 3.0 {
            return false;
        }
        let now = average(self.last.iter().copied().filter(|x| *x > NOTHING)).unwrap_or(l);
        self.faint = Some(self.faint.map_or(now, |f| f + (now - f) * 0.1));
        true
    }
    fn pings(&mut self, l: Db) {
        if l > FLOOR {
            self.ping = Some(self.ping.map_or(l, |p| p.max(l)));
        } else if let Some(p) = self.ping.take() {
            let b = self.believed();
            self.heard = Some(b + (p - b) * if self.heard.is_none() { 1.0 } else if p > b { 0.5 } else { 0.25 });
            self.seconds += 1.0;
        }
    }
    fn game(&mut self, l: Db) {
        self.last.rotate_right(1);
        self.last[0] = l;
        if self.whisper(l) || l < FLOOR || l < self.believed() - GAP - 5.0 {
            return;
        }
        self.seconds += PIECE;
        // The guess, or what we remember, weighs like some seconds of sound. Later it's an average over about two minutes.
        let weight = (PIECE / (self.seconds + 8.0)).max(PIECE / 120.0);
        let p = |x: Db| 10f64.powf(x as f64 / 10.0);
        let b = p(self.believed());
        self.heard = Some((10.0 * (b + (p(l) - b) * weight as f64).log10()) as f32);
    }
    fn program(&mut self, l: Db) {
        let mut b = self.believed();
        self.last.rotate_right(1);
        self.last[0] = l;
        if self.whisper(l) {
            return;
        }
        if let Some((o, _, since)) = &mut self.over {
            *since += PIECE;
            o.count(l);
        }
        if let Some(o) = &mut self.before {
            o.age += PIECE;
            o.count(l);
            // Gaps between words say nothing.
            o.back = if l >= o.level + 3.0 { o.back.saturating_sub(2) } else { o.back + (l > o.level - 8.0) as u32 };
            if o.is_over(&self.last) || o.age >= 1.5 && self.last[..5].iter().all(|x| *x < b - 18.0 && *x > o.level - 8.0) && self.last[0] > self.last[2] - 3.0 {
                // The loud moment is over and it goes on as before.
                self.heard = Some(o.level);
                self.over = Some((*o, b, 0.0));
                b = o.level;
                self.before = None;
                self.loud = 0;
                self.settling = false;
                self.quick = 0.6;
                self.low = 0.0;
                self.seg.clear();
                // A silence that begins right here has to count from here.
                if l > NOTHING {
                    return;
                }
            } else if o.age > if self.kind == Kind::Music { 4.0 } else { 12.0 } {
                self.before = None;
            }
        }
        if l < NOTHING || l < self.gap(b) && self.seconds > 0.0 {
            if self.pause == 0.0 {
                (self.song, self.smooth) = (self.smooth >= 10.0, 0.0);
            }
            self.pause += PIECE;
            // Between two videos there is silence, or the hiss of a room so far down that nobody hears it.
            if l < NOTHING.max(b - 35.0) {
                self.silence += PIECE;
                // Within a song there are short ones, too.
                if self.silence >= 1.0 || self.kind == Kind::Other && self.silence >= 0.2 {
                    self.new = 3.0;
                }
                if self.silence >= 0.8 {
                    self.chorus = None;
                }
            }
            if self.pause >= 0.3
                && let Some(o) = self.before.filter(|o| o.age < 1.3 && !o.bangs)
            {
                // It was loud for less than a second, and now it's silent: only a bang. What comes next is as before.
                self.bang = average(self.seg.iter().copied().filter(|x| *x > o.level + 3.0)).map(|loud| (loud, 0));
                self.before = None;
                self.heard = Some(o.level);
                self.settling = false;
                self.loud = 0;
                self.quick = 0.6;
                return;
            }
            if l < FLOOR {
                return;
            }
            let content = average(self.last[..3].iter().copied()).is_some_and(|m| m > CONTENT);
            if !content && !self.title && self.seconds >= 3.0 && self.kind == Kind::Other {
                // The noise of a room, or a very quiet film.
                self.low += PIECE;
                if self.low > 8.0 {
                    self.heard = Some(b - 0.05);
                }
                return;
            }
            // Something much quieter that goes on and on is no pause, it's something else. But if there was no silence before it, it has
            // been there all along, like the music under a voice that takes a breath, or it's a soft passage. Then there's no hurry.
            if self.new == 0.0 && !self.title && self.seconds >= 3.0 {
                self.heard = Some(self.quieter(b, l, l));
                return;
            }
            self.new = (self.new - PIECE).max(0.0);
            self.low += PIECE;
            // Three pieces of this pause, and nothing from before it.
            if self.low > 0.6 && self.pause >= 0.3 && content {
                self.heard = Some(l);
                self.fresh = 2.0;
                (self.settling, self.quieter) = (true, true);
                self.seg.clear();
            } else if self.low > 4.0 {
                self.heard = Some(b - 0.1);
            }
            return;
        }
        // The watching thread tells about a stop in music at once. On a full PC it can miss one, and this recording can't.
        let heard = self.last[1..5].iter().any(|x| *x < b - 15.0);
        self.told |= self.silence >= 0.15 && self.song || self.stop > 0 && heard;
        self.stop = if self.told { 0 } else { self.stop.saturating_sub(1) };
        self.song = false;
        self.smooth = if l < b - 12.0 { 0.0 } else { self.smooth + PIECE };
        if self.told {
            self.starts();
        }
        // The title was there before its song, without a silence between the two: for half a second everything is far quieter than so far.
        if self.young < 3.0 && self.since_title < 3.0 && self.seg.len() >= 5 && self.last[..5].iter().all(|x| *x < b - 4.0) {
            self.starts();
        }
        self.run += PIECE;
        if self.pause >= 0.3 {
            self.run = 0.0;
            self.seg.clear();
            if self.silence > 0.0 || average(self.last[1..4].iter().copied()).is_none_or(|p| l > p + 8.0) {
                self.fresh = self.fresh.max(2.0);
            } else {
                // Hardly louder than the pause itself was: nothing begins here, the pause goes on.
                self.settling = false;
            }
            // Quiet beats and quiet words with pauses between them are still something quieter.
            if l > b - 8.0 {
                self.low = 0.0;
            }
        }
        self.silence = 0.0;
        self.pause = 0.0;
        // The same loud sound again, and it fills most of the time: somebody talks over music. Then that is what is playing, and not the
        // music that comes up whenever they take a breath.
        if l > b + 6.0
            && let Some((o, loud, since)) = self.over
            && l > loud - 8.0
            && since < SOON
            && (o.level - b).abs() < 3.0
            && o.is_the_programme()
        {
            (self.over, self.bang) = (None, None);
            b = loud;
            self.heard = Some(b);
        }
        if let Some((loud, like)) = &mut self.bang {
            if l > b + 3.0 {
                // Another one, and nothing as before between them. So it's no bang but what is playing: an alarm, a telephone.
                let loud = *loud;
                self.bang = None;
                self.louder(b);
                self.before.iter_mut().for_each(|o| o.bangs = true);
                b = loud;
                self.heard = Some(b);
            } else {
                *like += (l > b - 8.0) as u32;
                if *like >= 3 {
                    self.bang = None;
                }
            }
        }
        self.new = (self.new - PIECE).max(0.0);
        if l < FLOOR {
            return;
        }
        self.seg.push_back(l);
        if self.seg.len() > 100 {
            self.seg.pop_front();
        }
        let whole = |all: (f64, u32)| (10.0 * (all.0 / all.1.max(1) as f64).max(1e-12).log10()) as f32;
        if self.young < 3.0 && l > whole(self.all) - 10.0 {
            self.all = (self.all.0 + 10f64.powf(l as f64 / 10.0), self.all.1 + 1);
        }
        let all = whole(self.all);
        self.young += PIECE;
        self.seconds += PIECE;
        self.since_title += PIECE;
        let last = |n: usize| {
            let a = average(self.seg.iter().rev().take(n).copied()).unwrap_or(l);
            // Quiet moments inside don't count.
            average(self.seg.iter().rev().take(n).copied().filter(|x| *x > a - 10.0)).unwrap_or(a)
        };
        let (n, now, wide, short, long) = (self.seg.len(), last(2), last(10), last(30), last(100).min(average(self.seg.iter().map(|x| x.min(b + 6.0))).unwrap_or(l)));
        // Nearly the whole last second was louder. With a strong beat two pieces alone don't show that.
        let many = wide > b + 6.0 && self.seg.iter().rev().take(10).filter(|x| **x > b + 3.0).count() >= 7;
        // Sentences of one voice differ by some dB. That's no reason to move.
        let (up, down) = if self.title { (1.5, 1.5) } else { (4.0, 6.0) };
        if self.fresh > 0.0 && n >= 2 && short > b + up {
            // It may still be only a door, and then everything goes on as before.
            if self.kind == Kind::Other && self.young >= 1.0 {
                self.louder(b);
            }
            (self.settling, self.quieter) = (true, false);
        } else if self.fresh > 0.0 && short < b - down && self.kind == Kind::Other && (n >= 8 || self.low >= 0.8 && self.new > 0.0) {
            // Nearly a second of it, or as much in short words with silence between them.
            (self.settling, self.quieter) = (true, true);
        }
        // One loud moment in three seconds says nothing about the rest. A beat is more than one.
        let calm = {
            let last = || self.seg.iter().rev().take(30);
            let (first, end) = (last().position(|x| *x > b + 8.0), last().rposition(|x| *x > b + 8.0));
            match first.zip(end) {
                Some((a, z)) if z - a < 9 && n >= 20 => average(last().copied().filter(|x| *x <= b + 8.0)).unwrap_or(short),
                _ => short,
            }
        };
        // The chorus goes on.
        if let Some(c) = self.chorus.as_mut().filter(|c| wide > c.0 - 2.5) {
            (c.0, c.1) = (c.0.max(b), 0.0);
        }
        // Until the average has seen three seconds of it.
        if (short - b).abs() < 0.3 && n >= 30 {
            self.settling = false;
        }
        let held = (self.heard.is_some() && (self.held.is_known() || !self.words())).then(|| self.held.piece(self.songs, self.full, &mut self.seg, b, self.young)).flatten();
        let to = if let Some(to) = held {
            (self.before, self.over, self.bang, self.chorus) = (None, None, None, None);
            (self.settling, self.low) = (false, 0.0);
            to
        } else if self.heard.is_none() {
            l
        } else if self.young < 0.35 && (short - self.old).abs() < 3.5 {
            // About as loud as before. So it may only have been a stop in the same song.
            self.old
        } else if self.young < 0.5 {
            short
        } else if self.settling && short > b {
            b + (short - b) * 0.6
        } else if many || now > b + 6.0 && self.kind == Kind::Other {
            // Suddenly much louder. The guard keeps its peaks down at once. If it goes on, it isn't a shot or a door but
            // something new, and then its loudness counts, too.
            self.louder(b);
            self.loud += 1;
            if self.loud > LONG || many {
                (self.settling, self.quieter) = (true, false);
                b + (wide - b) * 0.9
            } else {
                b
            }
        } else if self.young < 3.0 {
            if (short - all).abs() < 8.0 { all } else { short }
        } else if let Some(l) = self.another(b) {
            // It's not a verse of the same song, as far as anybody can know.
            if self.chorus.is_none() {
                self.chorus = Some((b, 0.0, false));
            }
            (self.settling, self.awake, self.low) = (false, 1.0, 0.0);
            self.recent(14);
            l
        } else if self.settling && (self.quieter || short > b - down) {
            b + (short - b) * 0.4
        } else if self.run > WORDS && wide > b + 1.5 && self.seg.iter().rev().take(10).all(|x| *x > wide - 7.5) {
            // Music that swells, without a gap in it. There one second says enough.
            b + (wide - b) * 0.3
        } else if calm > b + 1.0 {
            b + (calm - b) * 0.06
        } else {
            self.quieter(b, short, long)
        };
        if l < b + 6.0 {
            self.loud = self.loud.saturating_sub(1);
        }
        self.quick = (self.quick - PIECE).max(0.0);
        self.fresh = (self.fresh - PIECE).max(0.0);
        if self.fresh == 0.0 {
            self.title = false;
        }
        self.returns(b, to);
        self.heard = Some(to);
    }
    /// Something else is playing for more than a second now, without a gap in it, and it's quieter: how loud that is. Words and films have gaps.
    /// When the loud part comes back within a minute, it was the chorus, and from then on the verse stays quieter.
    fn another(&self, b: Db) -> Option<Db> {
        let n = match self.kind {
            Kind::Other => 7,
            // A player tells when a title begins, and within a title nothing is dragged up.
            _ => return None,
        };
        // What is far quieter is the music under a voice, or a pause. But a normal song is one, also after an extremely loud one.
        self.steady(n).filter(|l| *l < b - 1.2 && *l > (b - 10.5).min(-17.0) && !self.verse(b) && self.run > WORDS)
    }
    /// What is quieter than this now is a verse: the chorus has come back once, and that wasn't long ago.
    fn verse(&self, b: Db) -> bool {
        self.chorus.is_some_and(|c| c.2 && c.1 < 60.0 && (c.0 - b).abs() < 3.0)
    }
    /// Twice as many pieces as this without a gap, and the first half as loud as the second: how loud. Beats average out in that.
    fn steady(&self, n: usize) -> Option<Db> {
        if self.seg.len() < 2 * n {
            return None;
        }
        let of = |from: usize| average(self.seg.iter().rev().skip(from).take(n).copied()).unwrap_or(-120.0);
        // Three looks at it, so that a drum in only one of them shows.
        let (new, mid, old) = (of(0), of(n / 2), of(n));
        let whole = average([new, old])?;
        let same = [new, mid, old].iter().all(|x| (x - whole).abs() < 1.3);
        (same && self.seg.iter().rev().take(2 * n).all(|x| *x > whole - 7.5)).then_some(whole)
    }
    /// What was before these pieces was something else.
    fn recent(&mut self, n: usize) {
        self.seg.drain(..self.seg.len().saturating_sub(n));
    }
    /// It got much louder than `b`.
    fn louder(&mut self, b: Db) {
        if self.before.is_none() {
            let same = |loud: Db| (self.last[0] - loud).abs() < 8.0;
            let again = self.over.take().filter(|(o, loud, since)| (o.level - b).abs() < 3.0 && (*since < 1.0 || *since < SOON && same(*loud)));
            let new = Before { level: b, age: 0.0, back: 0, bangs: false, loud: 0, calm: 0 };
            self.before = Some(match again {
                // The next beat of the same loud part.
                Some((o, _, since)) if since < 1.0 => Before { age: o.age + since, back: 0, ..o },
                Some((o, ..)) => Before { loud: o.loud, calm: o.calm, ..new },
                None => new,
            });
        }
    }
    /// It has become quieter without a pause. That can be a quiet scene or a verse, so don't hurry.
    fn quieter(&mut self, b: Db, short: Db, long: Db) -> Db {
        if short > b - 2.0 {
            self.low = 0.0;
            // Small differences: drift.
            return b + (long - b) * 0.01;
        }
        self.low += PIECE;
        let (wait, near, far) = match self.kind {
            // A new song may simply be quieter than the last one. Its first seconds don't say that yet.
            Kind::Music if self.since_title < 60.0 => (8.0, 0.02, 0.02),
            Kind::Music => (20.0, 0.004, 0.02),
            _ => (5.0, 0.01, 0.06),
        };
        if self.low < wait {
            b
        } else if short < b - GAP && self.kind == Kind::Other {
            b - 0.3
        } else if short < b - 10.0 && !self.verse(b) {
            b - far
        } else {
            b - near
        }
    }
}

/// Keeps the slider still while it's nearly right.
#[derive(Clone, Copy, Debug, Default)]
pub struct Still {
    at: Option<Db>,
    moving: bool,
}
impl Still {
    pub fn step(&mut self, want: Db, slack: Db) -> Db {
        let at = self.at.unwrap_or(want);
        let off = (want - at).abs();
        if self.at.is_none() || off > slack {
            self.moving = true;
        }
        if self.moving {
            self.at = Some(want);
            // It moves until it hardly moves any more.
            self.moving = off > 0.05;
        }
        self.at.unwrap_or(want)
    }
}

/// What is this loud, in LUFS, isn't pleasant at the person's limit either: hardstyle, screaming, everything that was driven into a limiter as far
/// as it goes. By itself that's 105 dB with Windows at 100 %. It lands below the limit, by [`EACH`] dB for each dB more.
const HARD: Db = -5.0;
const EACH: Db = 1.0;
/// But so far at most, and never below this at the ear.
pub const SOFTER: Db = 5.0;
pub const SOFT_ENOUGH: Db = 75.0;
fn softer(level: Db) -> Db {
    ((level - HARD) * EACH).clamp(0.0, SOFTER)
}
/// The same for the new ways to hold a song, from its loudness in dB at the ear.
const HARD_AT_THE_EAR: Db = 105.0;
fn softly(ear: Db) -> Db {
    ((ear - HARD_AT_THE_EAR) * EACH).clamp(0.0, SOFTER)
}
/// So far below the limit a program lands because of that. A song gets its place and keeps it: this goes by what was learned over seconds, and
/// a part that is a little louder or quieter changes nothing.
#[derive(Clone, Debug, Default)]
pub struct Softer {
    /// Where it is, and where it's going.
    by: Db,
    to: Db,
    /// For so many seconds it should be somewhere else.
    other: f32,
    bang: bool,
}
impl Softer {
    pub fn new(known: Option<Db>) -> Softer {
        let by = known.map_or(0.0, softer);
        Softer { by, to: by, other: 0.0, bang: false }
    }
    pub fn by(&self) -> Db {
        self.by
    }
    /// 100 ms with sound. `level` is how loud the program is by all that is known about it.
    pub fn piece(&mut self, level: Db) {
        self.goes(softer(level), level < HARD - 1.5);
    }
    /// `ear`: how loud it is by itself, in dB at the ear. `bang`: that may be over in a moment. It goes down together with the song's place, because
    /// a second later the song would seem to turn itself down. On the way back nobody hears it, unless it was only a bang.
    pub fn song(&mut self, ear: Db, young: f32, bang: bool) {
        let want = softly(ear);
        self.by = if young < 1.05 || want > self.by || self.bang && !bang { want } else { (self.by - 0.02).max(want) };
        (self.to, self.other, self.bang) = (self.by, 0.0, bang);
    }
    /// `over`: something else is playing, that's more than a quieter part.
    fn goes(&mut self, want: Db, over: bool) {
        self.other = if (want - self.to).abs() > if over { 0.0 } else { 1.5 } { self.other + PIECE } else { 0.0 };
        if self.other > if over { 0.15 } else if want > self.to { 0.95 } else { 10.0 } {
            (self.to, self.other) = (want, 0.0);
        }
        self.by = if self.by < self.to { (self.by + 1.0).min(self.to) } else { (self.by - 2.0).max(self.to) };
    }
}

#[cfg(test)]
mod programmes;
#[cfg(test)]
pub mod tests {
    use super::*;
    const T: Db = -24.0;
    /// Plays loudness pieces and gives what comes out behind the slider, together with the slider.
    pub fn play(l: &mut Learner, still: &mut Still, gain: &mut Db, pieces: impl IntoIterator<Item = Db>) -> Vec<(Db, Db)> {
        pieces
            .into_iter()
            .map(|p| {
                let out = (p + *gain, *gain);
                l.piece(p);
                let base = still.step((T - l.level()).min(0.0), l.slack());
                let (up, down) = l.speed();
                *gain = if base < *gain { (*gain - down * PIECE).max(base) } else { (*gain + up * PIECE).min(base) };
                out
            })
            .collect()
    }
    /// Numbers that go up and down like speech: about 3 dB around the level.
    fn alive(level: Db, seconds: f32, seed: u32) -> Vec<Db> {
        let mut x = seed.wrapping_mul(2654435761) | 1;
        (0..(seconds * 10.0) as usize)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                level + ((x % 1000) as f32 / 1000.0 - 0.5) * 5.0 + (i as f32 * 0.7).sin() * 1.5
            })
            .collect()
    }
    fn quiet(seconds: f32) -> Vec<Db> {
        vec![-120.0; (seconds * 10.0) as usize]
    }
    fn mean(x: &[(Db, Db)]) -> Db {
        average(x.iter().map(|v| v.0)).unwrap()
    }
    fn swing(x: &[(Db, Db)]) -> Db {
        let (lo, hi) = x.iter().fold((99f32, -99f32), |a, v| (a.0.min(v.1), a.1.max(v.1)));
        hi - lo
    }
    fn start(kind: Kind, known: Option<Db>) -> (Learner, Still, Db) {
        let l = Learner::new(kind, known);
        let g = (T - l.level()).min(0.0);
        (l, Still::default(), g)
    }

    #[test]
    fn four_clips_far_apart_come_out_even() {
        for order in [[-32.0, -12.0, -24.0, -10.0], [-10.0, -32.0, -12.0, -24.0]] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            for (i, c) in order.into_iter().enumerate() {
                // A program below the target can't be raised.
                let want = T.min(c);
                play(&mut l, &mut s, &mut g, quiet(0.6));
                let o = play(&mut l, &mut s, &mut g, alive(c, 10.0, i as u32 + 1));
                let m = mean(&o[20..]);
                assert!((m - want).abs() < 1.0, "clip at {c} came out at {m} after 2 s");
            }
        }
    }
    #[test]
    fn speech_with_pauses_is_left_alone() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        play(&mut l, &mut s, &mut g, alive(-18.0, 8.0, 1));
        let mut all = vec![];
        for i in 0..20 {
            // Sentences 3 dB louder and quieter, with a little noise between them.
            all.extend(play(&mut l, &mut s, &mut g, vec![-52.0; 5]));
            all.extend(play(&mut l, &mut s, &mut g, alive(-18.0 + [0.0, 2.0, -3.0, 1.0][i % 4], 2.5, i as u32 + 7)));
        }
        let trace: Vec<String> = all.iter().step_by(5).map(|x| format!("{:.1}", x.1)).collect();
        assert!(swing(&all) < 3.0, "the slider moved by {}: {}", swing(&all), trace.join(" "));
    }
    /// Words with short gaps, and between them the noise of a room, after a silence.
    #[test]
    fn a_noisy_room_between_words() {
        for noise in [-50.0, -46.0, -42.0, -39.0] {
            for gap in [0.1, 0.2, 0.3, 0.8] {
                let (mut l, mut s, mut g) = start(Kind::Other, None);
                play(&mut l, &mut s, &mut g, alive(-18.0, 8.0, 1));
                let mut all = vec![];
                for i in 0..40 {
                    if i % 10 == 0 {
                        all.extend(play(&mut l, &mut s, &mut g, quiet(0.5)));
                    }
                    all.extend(play(&mut l, &mut s, &mut g, alive(-18.0, 0.6, i + 7)));
                    all.extend(play(&mut l, &mut s, &mut g, alive(noise, gap, i + 60)));
                }
                assert!(swing(&all) < 3.0, "noise {noise}, {gap} s: the slider moves by {}", swing(&all));
            }
        }
    }
    #[test]
    fn noise_in_pauses_does_not_get_louder() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        play(&mut l, &mut s, &mut g, alive(-12.0, 10.0, 1));
        let before = g;
        play(&mut l, &mut s, &mut g, vec![-48.0; 600]);
        assert!(g - before < 0.5, "a minute of noise raised it by {}", g - before);
        // Also when it's sometimes a little louder than that.
        for noise in [-46.0, -44.0] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            for seconds in [3.0, 12.0] {
                play(&mut l, &mut s, &mut g, alive(-12.0, 8.0, 1));
                let before = g;
                play(&mut l, &mut s, &mut g, alive(noise, seconds, 2));
                assert!(g - before < 2.0, "{seconds} s of noise at {noise} raised it by {}", g - before);
            }
        }
    }
    /// Also when it began quietly, so that the noise could pass for "as before".
    #[test]
    fn a_pause_is_no_end_of_a_loud_part() {
        for quiet_first in [-20.0, -24.0, -28.0] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            play(&mut l, &mut s, &mut g, alive(quiet_first, 1.0, 1));
            play(&mut l, &mut s, &mut g, alive(-12.0, 9.0, 2));
            let before = g;
            assert!(before < -10.0);
            play(&mut l, &mut s, &mut g, (0..8).map(|i| -14.0 - 4.0 * i as f32));
            play(&mut l, &mut s, &mut g, vec![-47.0; 100]);
            assert!(g - before < 1.0, "after {quiet_first} dB at first the noise in the pause got {} dB louder", g - before);
        }
    }
    /// A bang, silence, and something quiet: it's as loud as before the bang.
    #[test]
    fn a_bang_between_silences_teaches_nothing() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        play(&mut l, &mut s, &mut g, alive(-34.0, 4.0, 1));
        for long in [2, 3, 4, 6] {
            play(&mut l, &mut s, &mut g, quiet(0.7));
            play(&mut l, &mut s, &mut g, vec![-5.0; long]);
            play(&mut l, &mut s, &mut g, quiet(0.7));
            let o = play(&mut l, &mut s, &mut g, alive(-36.0, 0.6, 2));
            assert!(o[1].1 > -1.0, "0.{long} s of a bang hold the next sound down by {} dB", o[1].1);
        }
        // A new loud video is no bang.
        play(&mut l, &mut s, &mut g, quiet(0.7));
        let o = play(&mut l, &mut s, &mut g, alive(-8.0, 5.0, 3));
        assert!((mean(&o[8..]) - T).abs() < 1.5, "{}", mean(&o[8..]));
    }
    #[test]
    fn verse_and_chorus_stay_apart() {
        for (kind, keeps) in [(Kind::Music, 8.0), (Kind::Other, 6.0)] {
            let (mut l, mut s, mut g) = start(kind, None);
            let (mut v, mut c) = (vec![], vec![]);
            for i in 0..6 {
                v.push(mean(&play(&mut l, &mut s, &mut g, alive(-22.0, 16.0, i * 2 + 1))));
                c.push(mean(&play(&mut l, &mut s, &mut g, alive(-12.0, 16.0, i * 2 + 2))));
            }
            // In a browser nobody can tell the first quiet verse from another song. When the chorus has come back, it's a verse.
            for i in if kind == Kind::Music { 1 } else { 2 }..6 {
                assert!(c[i] - v[i] > keeps, "{kind:?}: chorus {} verse {}", c[i], v[i]);
                assert!((c[i] - T).abs() < 2.5, "{kind:?}: chorus {}", c[i]);
            }
        }
    }
    #[test]
    fn a_loud_moment_is_over_quickly() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        play(&mut l, &mut s, &mut g, alive(-26.0, 10.0, 1));
        // A door: the guard cuts it, the slider for the loudness doesn't even move.
        let o = play(&mut l, &mut s, &mut g, vec![-2.0; 3]);
        assert!(o[2].1 > -1.0, "{}", o[2].1);
        let o = play(&mut l, &mut s, &mut g, alive(-26.0, 3.0, 2));
        assert!(mean(&o[3..]) > -27.0, "still held down: {}", mean(&o[3..]));
        // A long one is brought down, and afterwards everything is as before within half a second.
        let o = play(&mut l, &mut s, &mut g, vec![-2.0; 12]);
        assert!(o[9].0 < T + 4.0, "after 0.9 s it's still at {}", o[9].0);
        let o = play(&mut l, &mut s, &mut g, alive(-26.0, 3.0, 3));
        assert!(mean(&o[5..]) > -27.5, "still held down: {}", mean(&o[5..]));
    }
    /// A chorus with a strong beat comes down like any other loud part, and isn't taken for a row of doors.
    #[test]
    fn a_beat_is_no_row_of_doors() {
        for beat in [4, 5, 6, 8] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            play(&mut l, &mut s, &mut g, alive(-22.0, 16.0, 1));
            let chorus: Vec<Db> = (0..160).map(|i| if i % beat == 0 { -5.0 } else { -15.0 - (i % beat) as f32 }).collect();
            let o = play(&mut l, &mut s, &mut g, chorus);
            let loud = |x: &[(Db, Db)]| average(x.iter().map(|x| x.0)).unwrap();
            assert!(loud(&o[40..]) < T + 3.0, "one beat every {beat} pieces: the chorus comes out at {}", loud(&o[40..]));
        }
    }
    /// But bangs two seconds apart are doors, and what is between them stays as loud as it was.
    #[test]
    fn bangs_far_apart_leave_the_rest_alone() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        play(&mut l, &mut s, &mut g, alive(-26.0, 10.0, 1));
        for i in 0..8 {
            play(&mut l, &mut s, &mut g, vec![-2.0; 3]);
            let o = play(&mut l, &mut s, &mut g, alive(-26.0, 1.7, i + 2));
            assert!(o[8..].iter().all(|x| x.1 > -1.0), "after bang {i} the slider is at {:?}", o[8..].iter().map(|x| x.1).fold(0.0, f32::min));
        }
    }
    /// Loud, silent, loud, silent: the second time it's no bang any more but what is playing. And when it's over, all is as before.
    #[test]
    fn beeps_a_telephone_and_shouted_words() {
        for (what, level, on, off) in [("alarm", -6.0, 0.5, 0.5), ("short beeps", -6.0, 0.1, 0.4), ("telephone", -8.0, 0.9, 2.0), ("shouted words", -10.0, 0.6, 0.4), ("a door every 5 s", -4.0, 0.3, 5.0)] {
            for calm in [-20.0, -26.0] {
                let (mut l, mut s, mut g) = start(Kind::Other, None);
                play(&mut l, &mut s, &mut g, alive(calm, 10.0, 1));
                let mut loud = vec![];
                for i in 0..20 {
                    play(&mut l, &mut s, &mut g, quiet(off));
                    let o = play(&mut l, &mut s, &mut g, alive(level, on, i + 2));
                    if i > 1 {
                        loud.extend(o);
                    }
                }
                assert!(mean(&loud) < T + 1.5, "{what} after {calm} dB: at {} instead of {T}", mean(&loud));
                play(&mut l, &mut s, &mut g, quiet(0.6));
                let o = play(&mut l, &mut s, &mut g, alive(calm, 4.0, 30));
                assert!((mean(&o[13..]) - calm.min(T)).abs() < 2.0, "{what}: then it goes on at {} instead of {}", mean(&o[13..]), calm.min(T));
            }
        }
    }
    /// The whole map: loud bursts of every length with silence of every length between them come down like anything else that is loud.
    #[test]
    fn loud_bursts_come_down_whatever_their_length() {
        for level in [-8.0, -14.0] {
            for burst in [1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 14, 18, 25] {
                for gap in [1, 2, 3, 4, 5, 7, 10, 20, 30] {
                    let (mut l, mut s, mut g) = start(Kind::Other, None);
                    play(&mut l, &mut s, &mut g, alive(-24.0, 10.0, 1));
                    play(&mut l, &mut s, &mut g, quiet(1.0));
                    // 30 s. The bursts of the last ten count.
                    let o = play(&mut l, &mut s, &mut g, (0..300).map(|i| if i % (burst + gap) < burst { level } else { -120.0 }));
                    let loud: Vec<_> = o[200..].iter().copied().filter(|x| x.0 > -90.0).collect();
                    assert!(mean(&loud) < T + 3.0, "0.1 s x {burst} at {level} with gaps of 0.1 s x {gap}: at {} instead of {T}", mean(&loud));
                }
            }
        }
    }
    /// Somebody knocks twice, and then they talk. That's at once as loud as before.
    #[test]
    fn two_knocks_and_talk() {
        for (between, knock) in [(0.3, 1), (0.4, 2), (0.8, 3), (1.5, 1)] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            play(&mut l, &mut s, &mut g, alive(-26.0, 8.0, 1));
            for _ in 0..2 {
                play(&mut l, &mut s, &mut g, quiet(between));
                play(&mut l, &mut s, &mut g, vec![-4.0; knock]);
            }
            play(&mut l, &mut s, &mut g, quiet(0.5));
            let o = play(&mut l, &mut s, &mut g, alive(-26.0, 3.0, 2));
            let late = o.iter().position(|x| x.1 > -2.0).unwrap_or(99);
            assert!(late <= 5, "0.{knock} s, {between} s between them: the talk is down for {late} pieces");
        }
    }
    #[test]
    fn an_ad_and_back() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        play(&mut l, &mut s, &mut g, alive(-22.0, 30.0, 1));
        play(&mut l, &mut s, &mut g, quiet(0.4));
        let o = play(&mut l, &mut s, &mut g, alive(-8.0, 20.0, 2));
        assert!(mean(&o[5..]) < T + 2.0, "ad at {}", mean(&o[5..]));
        play(&mut l, &mut s, &mut g, quiet(0.4));
        let o = play(&mut l, &mut s, &mut g, alive(-22.0, 20.0, 3));
        assert!((mean(&o[20..40]) - T).abs() < 1.5, "video at {}", mean(&o[20..40]));
    }
    /// The music under a voice doesn't swell whenever it takes a breath, however long.
    #[test]
    fn a_breath_over_music() {
        for (voice, music) in [(-14.0, -36.0), (-14.0, -33.0), (-17.0, -38.0), (-10.0, -32.0)] {
            for breath in [0.7, 1.0, 1.5, 3.0] {
                let (mut l, mut s, mut g) = start(Kind::Other, Some(voice));
                let mut all = vec![];
                for i in 0..12 {
                    all.extend(play(&mut l, &mut s, &mut g, alive(voice, [4.0, 1.5, 6.0][i % 3], i as u32 + 1)));
                    all.extend(play(&mut l, &mut s, &mut g, alive(music, breath, i as u32 + 50)));
                }
                assert!(swing(&all) < 3.0, "voice {voice}, music {music}, {breath} s: the slider moves by {}", swing(&all));
            }
        }
    }
    /// The music under a voice has a strong beat, and the voice has just become louder. The next kick in the pause is nothing new.
    #[test]
    fn a_breath_over_a_beat() {
        for beat in [4, 6, 9] {
            let (mut l, mut s, mut g) = start(Kind::Other, Some(-14.0));
            let mut all = vec![];
            for i in 0..8 {
                play(&mut l, &mut s, &mut g, alive(-18.0, 2.0, i));
                all.extend(play(&mut l, &mut s, &mut g, alive(-11.0, 1.5, i + 10)).split_off(5));
                all.extend(play(&mut l, &mut s, &mut g, (1..=18).map(|k| if k % beat == 0 { -29.5 } else { -40.0 })));
            }
            assert!(swing(&all) < 5.0, "a beat every 0.{beat} s: the slider moves by {}", swing(&all));
        }
    }
    /// A video begins with its music alone, and then somebody talks over it. From the third sentence on none begins too loud, and the music
    /// doesn't swell between them.
    #[test]
    fn a_voice_that_begins_over_music() {
        for (voice, music) in [(-14.0, -34.0), (-14.0, -28.0), (-10.0, -30.0), (-18.0, -34.0)] {
            for pause in [0.5, 1.0, 1.5, 2.5, 3.5] {
                let (mut l, mut s, mut g) = start(Kind::Other, None);
                play(&mut l, &mut s, &mut g, alive(music, 6.0, 1));
                let (mut begins, mut all) = (vec![], vec![]);
                for i in 0..10 {
                    let o = play(&mut l, &mut s, &mut g, alive(voice, 3.0, i + 2));
                    let m = play(&mut l, &mut s, &mut g, alive(music, pause, i + 20));
                    if i >= 2 {
                        begins.extend_from_slice(&o[..3]);
                        all.extend(o.into_iter().chain(m));
                    }
                }
                assert!(mean(&begins) < T + 3.0, "voice {voice}, music {music}, pauses of {pause} s: a sentence begins at {}", mean(&begins));
                assert!(swing(&all) < 4.0, "voice {voice}, music {music}, pauses of {pause} s: the slider moves by {}", swing(&all));
            }
        }
    }
    /// Quiet talk, and every few seconds a loud laugh or an explosion of 2 s: these are only moments, and the talk stays as loud as it was.
    #[test]
    fn loud_moments_between_quiet_talk() {
        for (loud, long, between) in [(-10.0, 2.0, 6.0), (-6.0, 1.5, 5.0), (-14.0, 2.5, 9.0)] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            play(&mut l, &mut s, &mut g, alive(-26.0, 10.0, 1));
            for i in 0..8 {
                play(&mut l, &mut s, &mut g, alive(loud, long, i + 2));
                let o = play(&mut l, &mut s, &mut g, alive(-26.0, between, i + 20));
                assert!(mean(&o[13..]) > -27.5, "after {long} s at {loud}, time {i}, they talk at {}", mean(&o[13..]));
            }
        }
    }
    #[test]
    fn a_soft_passage_stays_soft() {
        for soft in [-24.0, -28.0, -31.0, -34.0] {
            let (mut l, mut s, mut g) = start(Kind::Music, None);
            play(&mut l, &mut s, &mut g, alive(-9.0, 40.0, 1));
            let before = g;
            play(&mut l, &mut s, &mut g, alive(soft, 20.0, 2));
            assert!((g - before).abs() < 1.5, "{soft}: the slider moves by {}", g - before);
            let o = play(&mut l, &mut s, &mut g, alive(-9.0, 2.0, 3));
            assert!(mean(&o[..3]) < T + 3.0, "{soft}: then it's loud again, at {}", mean(&o[..3]));
        }
    }
    /// A jingle, and somebody begins to talk, with the noise of a room between the words.
    #[test]
    fn a_voice_after_a_loud_beginning() {
        for voice in [-20.0, -24.0, -28.0, -31.0] {
            for (room, gap, within) in [(-120.0, 0.4, 1.5), (-55.0, 0.4, 1.5), (-48.0, 0.4, 1.5), (-50.0, 0.0, 4.5)] {
                let (mut l, mut s, mut g) = start(Kind::Other, None);
                play(&mut l, &mut s, &mut g, alive(-10.0, 15.0, 1));
                play(&mut l, &mut s, &mut g, alive(room, gap, 2));
                let mut o = vec![];
                for i in 0..8 {
                    o.extend(play(&mut l, &mut s, &mut g, alive(voice, 2.2, i + 3)));
                    o.extend(play(&mut l, &mut s, &mut g, alive(room, 0.5, i + 30)));
                }
                let at = o.iter().rposition(|x| (x.1 - (T - voice).min(0.0)).abs() > 3.0).map_or(0.0, |i| (i + 1) as f32 * PIECE);
                assert!(at < within, "voice {voice}, room {room}, after {gap} s: right after {at} s");
            }
        }
    }
    /// After something loud: quiet music with a strong beat, and short quiet sounds with silence between them.
    #[test]
    fn quiet_beats_and_words_after_something_loud() {
        for (level, on, off, between) in [(-28.0, 1, 4, -40.0), (-24.0, 2, 4, -35.0), (-26.0, 3, 5, -120.0), (-25.0, 5, 8, -120.0), (-24.0, 1, 5, -120.0)] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            play(&mut l, &mut s, &mut g, alive(-8.0, 15.0, 1));
            play(&mut l, &mut s, &mut g, quiet(0.5));
            let o = play(&mut l, &mut s, &mut g, (0..200).map(|i| if i % (on + off) < on { level } else { between }));
            let late: Vec<_> = o[80..].iter().copied().filter(|x| x.0 - x.1 > level - 1.0).collect();
            assert!(mean(&late) > level.min(T) - 4.0, "0.{on} s at {level}, then 0.{off} s at {between}: after 8 s they come out at {}", mean(&late));
        }
    }
    #[test]
    fn talk_after_a_loud_and_a_quiet_scene() {
        for quiet in [-38.0, -44.0, -50.0] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            for (level, seconds) in [(-27.0, 30.0), (-12.0, 20.0), (quiet, 20.0)] {
                play(&mut l, &mut s, &mut g, alive(level, seconds, 3));
            }
            let o = play(&mut l, &mut s, &mut g, alive(-27.0, 10.0, 4));
            assert!(mean(&o[10..]) > -28.0, "after a scene at {quiet} they talk at {}", mean(&o[10..]));
        }
    }
    #[test]
    fn a_game_moves_slowly_and_shots_do_not_take_the_steps_along() {
        let (mut l, mut s, mut g) = start(Kind::Game, None);
        let mut slider = vec![];
        for i in 0..120 {
            // Steps at -38, and every fifth second a shot.
            let mut second = alive(-38.0, 1.0, i + 1);
            if i % 5 == 4 {
                second[0] = -8.0;
                second[1] = -14.0;
            }
            slider.extend(play(&mut l, &mut s, &mut g, second));
        }
        let moves: Vec<Db> = slider.windows(11).map(|w| (w[10].1 - w[0].1).abs()).collect();
        assert!(moves.iter().all(|m| *m < 0.56), "faster than half a dB per second");
        let late = &slider[600..];
        assert!(swing(late) < 2.0, "moves by {} in the second minute", swing(late));
    }
    #[test]
    fn a_known_channel_starts_right() {
        let (mut l, mut s, mut g) = start(Kind::Other, Some(-20.0));
        play(&mut l, &mut s, &mut g, alive(-20.0, 5.0, 1));
        l.title(Some(-9.0), None, None);
        play(&mut l, &mut s, &mut g, quiet(0.5));
        let o = play(&mut l, &mut s, &mut g, alive(-9.0, 5.0, 2));
        assert!(mean(&o[..5]) < T + 1.5, "first half second at {}", mean(&o[..5]));
    }
    /// It's known from yesterday, and today it begins with something much quieter.
    #[test]
    fn a_quiet_beginning_of_a_known_program() {
        for quiet in [-29.0, -34.0] {
            let (mut l, mut s, mut g) = start(Kind::Other, Some(-12.0));
            let o = play(&mut l, &mut s, &mut g, alive(quiet, 10.0, 1));
            assert!(mean(&o[20..]) > quiet - 1.0, "{quiet} comes out at {}", mean(&o[20..]));
        }
    }
    #[test]
    fn a_whispering_video_is_no_noise() {
        let say = |l: &mut Learner, seconds: f32, f: &dyn Fn(usize) -> Db| (0..(seconds * 10.0) as usize).for_each(|i| l.piece(f(i)));
        for known in [None, Some(-14.0)] {
            let mut l = Learner::new(Kind::Other, known);
            // Talk, the video ends, and a very quiet one begins.
            say(&mut l, 20.0, &|i| -16.0 + (i % 5) as f32);
            let talk = l.level();
            say(&mut l, 1.0, &|_| -120.0);
            say(&mut l, 2.0, &|_| -51.0);
            assert!((l.level() - talk).abs() < 1.5, "too soon: {}", l.level());
            say(&mut l, 3.0, &|_| -51.0);
            assert!((l.level() + 51.0).abs() < 1.0, "{}", l.level());
            // What is remembered about the program is something else.
            assert!((l.heard().unwrap() - talk).abs() < 3.0);
            // Somebody begins to talk. That counts from the first piece on, and the noise in the pauses doesn't bring the whisper back.
            say(&mut l, 0.1, &|_| -16.0);
            assert!(l.level() > -22.0, "{}", l.level());
            for _ in 0..20 {
                say(&mut l, 1.5, &|i| -16.0 + (i % 5) as f32);
                say(&mut l, 1.0, &|_| -51.0);
                assert!(l.level() > -22.0, "{}", l.level());
            }
            // A long pause with the noise of the room, right after a word.
            say(&mut l, 7.0, &|_| -51.0);
            assert!(l.level() > -24.0, "{}", l.level());
        }
        // The very first sound of a program nobody knows.
        let mut l = Learner::new(Kind::Game, None);
        say(&mut l, 4.0, &|_| -52.0);
        assert!((l.level() + 52.0).abs() < 1.0);
        say(&mut l, 0.1, &|_| -20.0);
        // Its slider was at 100 % for the whisper, and a game's own speed would take a minute from there.
        assert!(l.level() > -22.0 && l.speed().1 > 50.0);
        say(&mut l, 2.0, &|_| -20.0);
        assert!(l.speed().1 < 1.0);
        // A game that is known: quiet between two fights is just that.
        let mut l = Learner::new(Kind::Game, Some(-20.0));
        say(&mut l, 1.0, &|_| -120.0);
        say(&mut l, 30.0, &|_| -50.0);
        assert!(l.level() > -21.0);
    }
    #[test]
    fn pings_are_remembered() {
        let mut l = Learner::new(Kind::Pings, None);
        for _ in 0..4 {
            for p in [-12.0, -20.0, -120.0, -120.0] {
                l.piece(p);
            }
        }
        assert!((l.level() + 12.0).abs() < 1.0);
    }
    /// A song that is quieter than the one before, without a pause between them, is as loud as that after two seconds.
    #[test]
    fn a_quieter_song_comes_up() {
        for (first, then) in [(-5.0, -14.0), (-7.0, -14.0), (-8.0, -11.0)] {
            let (mut l, mut s, mut g) = start(Kind::Other, None);
            play(&mut l, &mut s, &mut g, alive(first, 35.0, 1));
            let o = play(&mut l, &mut s, &mut g, alive(then, 20.0, 2));
            assert!((mean(&o[20..30]) - T).abs() < 1.5 && (mean(&o[30..]) - T).abs() < 1.0, "{then} after {first}: {} and {}", mean(&o[20..30]), mean(&o[30..]));
        }
    }
    /// What the watching thread has found out counts at once, and what was there before is still known.
    #[test]
    fn it_believes_the_moment() {
        for kind in [Kind::Other, Kind::Music] {
            let (mut l, mut s, mut g) = start(kind, None);
            play(&mut l, &mut s, &mut g, alive(-30.0, 10.0, 1));
            play(&mut l, &mut s, &mut g, vec![-5.0; 9]);
            l.believe(-5.0, true);
            assert!((l.level() + 5.0).abs() < 1.5, "{kind:?}: {}", l.level());
            play(&mut l, &mut s, &mut g, vec![-5.0; 5]);
            // It's over, and the recording comes a little behind that.
            l.ends(-29.0);
            assert!((l.level() + 30.0).abs() < 2.0, "{}", l.level());
            let o = play(&mut l, &mut s, &mut g, [-5.0, -15.0].into_iter().chain(alive(-30.0, 3.0, 2)));
            assert!((mean(&o[8..]) + 30.0).abs() < 2.0, "{kind:?}: {}", mean(&o[8..]));
        }
    }
    /// Songs from -14 to -1 LUFS one after the other, with a short silence between them, or with a title and none. After three tenths of a second
    /// each of them is where it belongs, whatever was before it.
    #[test]
    fn every_song_begins_anew() {
        for (kind, title, gap) in [(Kind::Other, true, 4), (Kind::Other, false, 4), (Kind::Other, false, 2), (Kind::Music, true, 4), (Kind::Music, true, 0), (Kind::Other, true, 0)] {
            let (mut l, mut s, mut g) = start(kind, None);
            for (i, level) in [-1.0, -14.0, -5.0, -11.0, -7.0, -13.0, -3.0, -9.0, -6.0, -8.0, -20.0, -4.0].into_iter().enumerate() {
                if title {
                    l.title(None, None, None);
                } else {
                    l.again();
                }
                play(&mut l, &mut s, &mut g, vec![-120.0; gap]);
                let o = play(&mut l, &mut s, &mut g, alive(level, 25.0, i as u32 + 1));
                let first = mean(&o[3..10]);
                assert!((first - T).abs() < 2.5, "{kind:?}, title {title}, gap {gap}: {level} is at {first} from its third tenth on");
                assert!((mean(&o[10..]) - T).abs() < 1.2, "{kind:?}, title {title}, gap {gap}: {level} is at {}", mean(&o[10..]));
            }
        }
    }
    /// A voice takes a breath, and its next word is quiet. That's no new song, so the slider stays.
    #[test]
    fn a_breath_is_no_new_song() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        let talk = |quiet: Db| (0..60).map(move |i| if i % 20 > 15 { -120.0 } else { -22.0 + quiet + [2.0, -3.0, 1.0, -6.0][i % 4] });
        for _ in 0..4 {
            play(&mut l, &mut s, &mut g, talk(0.0));
        }
        let before = g;
        let o = play(&mut l, &mut s, &mut g, talk(-7.0).take(15));
        assert!(o.iter().all(|x| (x.1 - before).abs() < 2.0), "{:?}", o.iter().map(|x| x.1).collect::<Vec<_>>());
    }
    /// Hard music at -3 LUFS gets its place within two seconds, 4 dB below the limit, and keeps it. A quieter song after it is at the limit again.
    #[test]
    fn what_is_extremely_loud_lands_lower() {
        for kind in [Kind::Other, Kind::Music] {
            for (level, by) in [(-6.0, 0.0), (-4.0, 1.0), (-3.0, 2.0), (-2.0, 3.0), (-1.0, 4.0), (1.0, 5.0)] {
                let (mut l, mut s) = (Learner::new(kind, None), Softer::default());
                let mut hear = |l: &mut Learner, pieces: Vec<Db>| -> Vec<Db> {
                    pieces
                        .into_iter()
                        .map(|p| {
                            l.piece(p);
                            if l.young() < 0.15 {
                                s = Softer::default();
                            } else if l.young() > 1.0 {
                                s.piece(l.heard().unwrap());
                            }
                            s.by()
                        })
                        .collect()
                };
                // A beat, and parts that are 1 dB louder and quieter.
                let song: Vec<Db> = (0..900).map(|i| level + [0.8, -0.4, 0.3, -0.8][i % 4] + [0.0, 0.7, -0.7][i / 100 % 3]).collect();
                let got = hear(&mut l, song);
                assert!(got[..10].iter().all(|x| *x == 0.0), "for the first second the limit alone counts");
                let later = &got[35..];
                let (lo, hi) = (later.iter().copied().fold(99.0, f32::min), later.iter().copied().fold(-99.0, f32::max));
                assert!(hi - lo < 0.1 && (lo - by).abs() <= 1.6, "{kind:?} at {level}: {lo} to {hi}, and {by} is right");
                // The next one is a normal one. A music player tells when it begins.
                if kind == Kind::Music {
                    l.title(None, None, None);
                }
                let got = hear(&mut l, vec![-120.0; 12].into_iter().chain((0..300).map(|i| -14.0 + [1.0, -1.0][i % 2])).collect());
                assert!(got[45..].iter().all(|x| *x == 0.0), "{kind:?} at {level}: {:.1?}", &got[..70]);
            }
        }
    }
    /// The hard part begins, and it lands lower together with its place. A blast in between leaves nothing behind.
    #[test]
    fn a_hard_part_does_not_turn_itself_down_a_moment_later() {
        let mut s = Softer::default();
        let mut hear = |ear: Db, n: usize, bang: bool| -> Vec<Db> { (0..n).map(|_| (s.song(ear, 20.0, bang), s.by()).1).collect() };
        assert!(hear(101.0, 20, false).iter().all(|x| *x == 0.0));
        assert!(hear(109.0, 30, false).iter().all(|x| (x - 4.0).abs() < 0.01), "at once, and then it stays");
        // A quieter part: up again so slowly that nobody hears it.
        let up = hear(100.0, 50, false);
        assert!(up.windows(2).all(|w| w[0] - w[1] < 0.05) && up[49] > 2.5, "{up:.1?}");
        hear(100.0, 300, false);
        assert!(hear(113.0, 8, true)[7] == 5.0 && hear(101.0, 1, false)[0] == 0.0, "a blast, and it's over");
    }
    /// On a full PC nobody tells about the stop between two songs. The recording of the program knows it all the same.
    #[test]
    fn it_hears_a_stop_by_itself() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        for (i, level) in [-1.0, -14.0, -5.0, -11.0].into_iter().enumerate() {
            play(&mut l, &mut s, &mut g, vec![-120.0; 3]);
            let o = play(&mut l, &mut s, &mut g, alive(level, 12.0, i as u32 + 1));
            assert!((mean(&o[3..10]) - T).abs() < 2.5, "{level} is at {}", mean(&o[3..10]));
        }
    }
    /// The watching thread had no processor for a moment and takes that for a stop. The song goes on, and so does everything about it.
    #[test]
    fn a_stop_nobody_else_has_heard() {
        let (mut l, mut s, mut g) = start(Kind::Other, None);
        play(&mut l, &mut s, &mut g, alive(-12.0, 20.0, 1));
        let before = g;
        for _ in 0..5 {
            l.again();
            let o = play(&mut l, &mut s, &mut g, alive(-12.0, 2.0, 2));
            assert!(o.iter().all(|x| (x.1 - before).abs() < 1.6), "{:?}", o.iter().map(|x| x.1).collect::<Vec<_>>());
        }
    }
}
