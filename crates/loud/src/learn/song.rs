//! Songs. A program that plays music has to be held somewhere, and a song has quiet parts and loud ones. Three ways, see [`Songs`]:
//!
//! `Steady`: one place for the whole song, where its whole loudness belongs. In the beginning nobody knows that, so it's a guess: from what is
//! known about the artist or about songs in general, and the longer the song goes on, the more counts what was heard. It keeps its own ups and
//! downs, and the slider hardly moves.
//! `Even`: every part comes to the limit, a quiet one slowly. The same part is treated the same way each time.
//! `Between`: the last twenty seconds are at the limit. A short verse stays quieter, a song that goes on being calm comes up, and because twenty
//! seconds never change at once, the slider moves so slowly that hardly anybody hears it. Only a chorus is caught at once.
//!
//! In all of them nothing stays far above the limit, and a bang that is over in a moment changes nothing.
use super::PIECE;
use crate::meter::average;
use base::{Db, settings::Songs};
use std::collections::VecDeque;

/// How a song is held.
#[derive(Clone, Copy, Debug)]
pub struct Hands {
    /// So far above its place may be: three seconds of it, most of the last seven tenths, and all of the last three. What is louder goes down at
    /// once, as far as it has to. A chorus can swell faster than three seconds show, and a single hit is no reason to go down.
    over: [Db; 3],
    /// So many seconds that counts.
    hold: f32,
    /// How fast the slider goes up and down, in dB per second. Below 0.5 hardly anybody hears it.
    up: Db,
    down: Db,
    /// Nothing moves for less than this.
    dead: Db,
}
const STEADY: Hands = Hands { over: [2.0, 1.8, 2.3], hold: 10.0, up: 0.45, down: 0.4, dead: 0.0 };
const EVEN: Hands = Hands { over: [1.5, 1.0, 1.5], hold: 0.0, up: 1.0, down: 2.0, dead: 1.0 };
const BETWEEN: Hands = Hands { over: [1.5, 1.2, 1.7], hold: 5.0, up: 0.4, down: 0.4, dead: 0.0 };
/// In [`Songs::Between`] so many seconds count.
const WINDOW: f32 = 20.0;
/// Further below its place than this, a quiet part comes up faster, the further the faster.
const FAR: Db = 9.0;
/// Without titles, something that has been this much quieter for so many seconds is another song. It's the first of these two, until that was wrong once
/// and the loud part has come back: then it takes the second for a minute.
const OTHER: [(Db, f32); 2] = [(4.0, 1.5), (16.0, 5.0)];
/// "Steady" keeps quiet parts, so it waits a little longer before it believes that.
const OTHER_STEADY: (Db, f32) = (6.0, 3.0);
/// That comes up by so many dB a second.
const RISE: Db = 8.0;
fn hands(songs: Songs) -> Hands {
    match songs {
        Songs::Even => EVEN,
        Songs::Between => BETWEEN,
        _ => STEADY,
    }
}
/// A song we have heard before gets one place from its first note on, where its whole loudness belongs. Its loudest three seconds are this far above
/// the limit at most.
const KNOWN_OVER: Db = 5.0;
/// So many seconds of it have to be known for that.
const ENOUGH: f32 = 45.0;
/// What plays under the title of such a song can be something else, an advert for example. It is when in the last so many pieces half of them, and all of
/// them together, are louder than that song ever is for three seconds.
const LOOK: usize = 50;
/// And a song always begins in the same way. After so many seconds it's another one when half of it has been this much louder or quieter than the last
/// time. A title can come some seconds too late, so the first of these are generous. And a blast of a second changes nothing about that half.
const EARLY: [(f32, Db); 4] = [(3.0, 6.0), (6.0, 4.0), (12.0, 3.0), (24.0, 3.0)];
/// Unless that goes on for so many seconds. Then its player has been turned up or down, and that's how loud the song is now.
const STAYS: f32 = 90.0;
/// The usual song, in LUFS. What a program has played so far says more about its next one, so with every song this moves by so much towards it,
/// and nearly all the way when it's far off: then its own volume is turned down.
const USUAL: Db = -9.0;
const LEARNS: f32 = 0.4;
/// What is this far away from the guess is something else, or its own volume is turned down. Then the guess counts only half.
const STRANGE: Db = 10.0;
/// Something this much louder than what we believe may be a door or a blast. When it's over within so many seconds, it was one.
const BANG: Db = 4.0;
const SHORT: f32 = 2.5;
const ROW: f32 = 3.0;
/// Where nobody tells a title, one song can follow the other without a gap. So there only the last seconds count.
const UNTITLED: usize = 250;
/// How much louder a song gets than its beginning on average, after so many seconds, and how much what is known beforehand is worth against
/// what was heard: about the artist, and about songs in general. Reckoned with 20,000 made-up songs that are like the published ones.
const LIFT: [(f32, f32); 5] = [(0.0, 3.0), (5.0, 3.0), (20.0, 2.0), (60.0, 0.3), (120.0, 0.0)];
const ARTIST: [(f32, f32); 5] = [(1.0, 0.6), (5.0, 0.55), (20.0, 0.5), (60.0, 0.2), (120.0, 0.0)];
const ANYBODY: [(f32, f32); 5] = [(1.0, 0.5), (5.0, 0.5), (20.0, 0.35), (60.0, 0.1), (120.0, 0.0)];
fn at(line: &[(f32, f32); 5], t: f32) -> f32 {
    let i = line.iter().position(|p| t < p.0).unwrap_or(4).max(1);
    let ((a, x), (b, y)) = (line[i - 1], line[i]);
    x + (y - x) * ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// Its whole loudness so far, as broadcasters reckon it: what is 10 dB below the average doesn't count. In steps of half a decibel.
#[derive(Clone, Debug)]
struct Whole {
    power: [f64; 160],
    count: [u32; 160],
}
impl Whole {
    fn new() -> Whole {
        Whole { power: [0.0; 160], count: [0; 160] }
    }
    fn place(block: Db) -> usize {
        ((block + 70.0) * 2.0).clamp(0.0, 159.0) as usize
    }
    fn add(&mut self, block: Db) {
        let i = Whole::place(block);
        self.power[i] += 10f64.powf(block as f64 / 10.0);
        self.count[i] += 1;
    }
    fn take(&mut self, block: Db) {
        let i = Whole::place(block);
        self.count[i] = self.count[i].saturating_sub(1);
        self.power[i] = if self.count[i] == 0 { 0.0 } else { (self.power[i] - 10f64.powf(block as f64 / 10.0)).max(0.0) };
    }
    fn level(&self) -> Option<Db> {
        let mean = |from: usize| {
            let n: u32 = self.count[from..].iter().sum();
            (n > 0).then(|| (10.0 * (self.power[from..].iter().sum::<f64>() / n as f64).max(1e-12).log10()) as f32)
        };
        mean(Whole::place(mean(0)? - 9.5))
    }
}

/// What stays in memory of a song, until we end.
#[derive(Clone, Debug)]
pub struct Heard {
    whole: Whole,
    /// Its loudest three seconds, and its loudest twentieth of a second.
    top: Db,
    sharp: Db,
    seconds: f32,
    /// How loud its first seconds were, see [`EARLY`].
    early: Vec<Db>,
}
impl Heard {
    pub fn place(&self) -> Option<Db> {
        self.whole.level().filter(|_| self.seconds >= ENOUGH).map(|w| w.max(self.top - KNOWN_OVER))
    }
}

/// What we believed before it, seconds since it began, and the loudest fifth of a second of it.
#[derive(Clone, Copy, Debug)]
struct Bang {
    before: Db,
    age: f32,
    loudest: Db,
}

#[derive(Clone, Debug)]
pub struct Song {
    /// Its number, and what we know about it from before.
    id: Option<u64>,
    again: Option<Heard>,
    /// Then this is its place.
    place: Option<Db>,
    top: Db,
    sharp: Db,
    /// Seconds in which there were gaps in it, as when somebody talks.
    gaps: f32,
    whole: Whole,
    /// The last blocks of 0.4 s.
    blocks: VecDeque<Db>,
    /// Seconds of sound since it began.
    seconds: f32,
    /// What was known about it before its first sound: about the artist, and about the songs of this program.
    known: Option<Db>,
    usual: Db,
    titled: bool,
    /// Songs are to be known again.
    pub remember: bool,
    /// And the place we know counts. Only for "steady": the other ways treat a song the same every time.
    pub uses: bool,
    /// The lowest place that keeps everything near enough to the limit, for each of the last half seconds, and for this one so far.
    least: VecDeque<Db>,
    now: Db,
    tick: u32,
    /// Something much louder has begun, and may be over in a moment.
    bang: Option<Bang>,
    /// Within the last tenth of a second there was something that's no part of this song.
    foreign: bool,
    /// Its last pieces, also those, and whether all of it is something else.
    raw: VecDeque<Db>,
    impostor: bool,
    /// Its first seconds, when it was heard from its beginning.
    fresh: bool,
    first: Vec<Db>,
    early: Vec<Db>,
    /// How loud the last one was, and seconds since it was over.
    beat: Db,
    since: f32,
    moves: bool,
    /// Another song has begun without a word, much quieter, and it's on its way up.
    rises: bool,
    /// Seconds since that began, and since it turned out to be wrong.
    risen: f32,
    fooled: f32,
}
impl Default for Song {
    fn default() -> Song {
        Song { id: None, again: None, place: None, top: -200.0, sharp: -200.0, gaps: 0.0, whole: Whole::new(), blocks: VecDeque::new(), seconds: 0.0, known: None, usual: USUAL, titled: false, remember: false, uses: false, least: VecDeque::new(), now: -200.0, tick: 0, bang: None, foreign: false, raw: VecDeque::new(), impostor: false, fresh: false, first: Vec::new(), early: Vec::new(), beat: -200.0, since: 99.0, moves: false, rises: false, risen: 99.0, fooled: 99.0 }
    }
}
impl Song {
    /// Its player says that a new one begins. `known`: what was learned about the artist. `again`: we have heard this very song.
    pub fn title(&mut self, known: Option<Db>, id: Option<u64>, again: Option<Heard>) {
        self.begins(known, id, again, true);
    }
    /// `fresh`: from its first note on.
    fn begins(&mut self, known: Option<Db>, id: Option<u64>, again: Option<Heard>, fresh: bool) {
        *self = Song { known, fresh, usual: self.next(), titled: true, remember: self.remember, uses: self.uses, id, place: again.as_ref().and_then(|h| h.place()), ..Default::default() };
        if let Some(h) = &again {
            (self.whole, self.top, self.sharp, self.seconds) = (h.whole.clone(), h.top, h.sharp, h.seconds);
        }
        self.again = again;
    }
    /// How loud the next one will most likely be.
    fn next(&self) -> Db {
        self.whole.level().filter(|_| self.seconds > 20.0).map_or(self.usual, |w| self.usual + (w - self.usual) * ((w - self.usual).abs() / 15.0).clamp(LEARNS, 0.9))
    }
    /// What there is to remember about it.
    pub fn heard(&self) -> Option<(u64, Heard)> {
        if self.impostor && self.seconds < STAYS {
            // It says nothing about the song. What we knew stays as it was.
            return self.id.zip(self.again.clone());
        }
        let early = self.again.as_ref().filter(|h| !self.impostor && !h.early.is_empty()).map_or(&self.early, |h| &h.early).clone();
        self.id.filter(|_| self.seconds > 5.0).map(|id| (id, Heard { whole: self.whole.clone(), top: self.top, sharp: self.sharp, seconds: self.seconds, early }))
    }
    /// The loudness of the last twentieth of a second. In a song we know that's never louder than the last time, so what is louder is no part of
    /// it, and nobody has to wait whether it goes on. Says whether that's so.
    pub fn sharp(&mut self, now: Db) -> bool {
        let stranger = self.is_known() && self.again.as_ref().is_some_and(|h| h.sharp > -100.0 && now > h.sharp + 1.5);
        if stranger {
            self.foreign = true;
        } else {
            self.sharp = self.sharp.max(now);
        }
        stranger
    }
    /// `l`: the newest piece. Says whether what plays can't be the song we know under this title.
    fn is_other(&mut self, l: Db) -> bool {
        let Some(top) = self.again.as_ref().filter(|_| self.is_known()).map(|h| h.top) else { return false };
        self.raw.push_back(l);
        if self.raw.len() > LOOK {
            self.raw.pop_front();
        }
        self.raw.iter().filter(|x| **x > top + 1.0).count() >= LOOK / 2 && average(self.raw.iter().copied()).is_some_and(|m| m > top + 1.5)
    }
    /// The same for a song that begins in another way than the last time. Of one we don't know it only notes how it begins.
    fn begins_otherwise(&mut self, l: Db) -> bool {
        let Some((after, by)) = EARLY.get(self.early.len()).copied().filter(|_| self.fresh) else { return false };
        self.first.push(l);
        if self.first.len() < (after / PIECE) as usize {
            return false;
        }
        let mut x = self.first.clone();
        x.sort_by(f32::total_cmp);
        let now = x[x.len() / 2];
        self.early.push(now);
        self.is_known() && self.again.as_ref().and_then(|h| h.early.get(self.early.len() - 1)).is_some_and(|x| (x - now).abs() > by)
    }
    /// From here on it's held like a song nobody knows, and only its last seconds count.
    fn disown(&mut self, seg: &mut VecDeque<Db>) {
        let raw = std::mem::take(&mut self.raw);
        // What we know of the title is still worth a guess, and the further away it is, the less.
        *self = Song { known: self.place, usual: self.usual, titled: true, remember: self.remember, uses: self.uses, id: self.id, again: self.again.take(), impostor: true, fresh: self.fresh, first: std::mem::take(&mut self.first), early: std::mem::take(&mut self.early), seconds: raw.len() as f32 * PIECE, top: average(raw.iter().copied()).unwrap_or(-200.0), beat: 0.0, since: 0.0, ..Default::default() };
        for x in &raw {
            self.whole.add(*x);
            self.blocks.push_front(*x);
        }
        *seg = raw;
    }
    /// So far above its place it gets at its loudest, when we know it. What is louder than that is no part of it.
    pub fn highest(&self) -> Option<Db> {
        self.place.filter(|_| self.uses).map(|p| (self.top - p).clamp(0.0, KNOWN_OVER))
    }
    /// It has its place, and nobody has to find one.
    pub fn is_known(&self) -> bool {
        self.uses && self.place.is_some()
    }
    /// A stop, and there is sound again. Without titles that's the next song. With them it's a stop within the song, unless the title came a moment
    /// before its song did.
    pub fn stop(&mut self) {
        let before = self.again.as_ref().map_or(0.0, |h| h.seconds);
        if !self.titled {
            *self = Song { usual: self.next(), remember: self.remember, uses: self.uses, ..Default::default() };
        } else if self.impostor || self.seconds < before + 1.5 {
            // After an advert the song itself may begin. When the advert came in its middle, it goes on there.
            let (known, id, again) = (self.known, self.id, self.again.take());
            self.begins(known, id, again, !self.impostor || self.first.len() < 80);
        } else if self.remember && self.place.is_none() {
            // The same song once more, in a loop.
            self.again = self.heard().map(|h| h.1);
            self.place = self.again.as_ref().and_then(|h| h.place());
        }
    }
    /// What was believed before something much louder began that may be over in a moment.
    pub fn before(&self) -> Option<Db> {
        self.bang.map(|b| b.before)
    }
    /// Where the program is held from now on, in LUFS. `full`: without gaps, so it's no words. `seg` is what was heard since the last pause in pieces of 100 ms, `b` what we have believed so
    /// far, `young` for how many seconds it has been this song. `None`: too early to say.
    pub fn piece(&mut self, songs: Songs, full: bool, seg: &mut VecDeque<Db>, b: Db, young: f32) -> Option<Db> {
        let l = seg.back().copied().unwrap_or(-200.0);
        if self.is_other(l) | self.begins_otherwise(l) {
            self.disown(seg);
        }
        if std::mem::take(&mut self.foreign) {
            // It teaches nothing.
            seg.pop_back();
            return Some(b);
        }
        let h = hands(songs);
        let last = |n: usize| average(seg.iter().rev().take(n).copied()).unwrap_or(b);
        let parts = {
            // Quiet moments inside don't count.
            let mean = last(30);
            average(seg.iter().rev().take(30).copied().filter(|x| *x > mean - 10.0)).unwrap_or(mean)
        };
        if songs == Songs::Today {
            // The first way. It only listens, to know the song the next time.
            self.listen(full, last(4), parts);
            return None;
        }
        let most = {
            let mut x: Vec<Db> = seg.iter().rev().take(7).copied().collect();
            x.sort_by(f32::total_cmp);
            average(x[..x.len().saturating_sub(2)].iter().copied()).unwrap_or(-200.0)
        };
        let all = if seg.len() < 3 { -200.0 } else { seg.iter().rev().take(3).copied().fold(0.0, f32::min) };
        let (now, least) = (last(2), (parts - h.over[0]).max(most - h.over[1]).max(all - h.over[2]));
        // A bang: until it's clear that it goes on, nothing is learned from it. It's down within a moment anyway.
        let own = self.highest().unwrap_or(0.0);
        self.since += PIECE;
        // What comes again within some seconds is a beat, and no row of doors. Unless it's far louder than that.
        let begins = young > 1.0 && now - h.over[2] > b + BANG + own && (self.since > ROW || now > self.beat + 6.0);
        if let Some(x) = &mut self.bang {
            x.age += PIECE;
            x.loudest = x.loudest.max(now);
            if begins && x.age > 0.35 {
                // Much louder still: the one before was only a beat, or a door, and this may be a blast. It goes back to the same place.
                (x.age, x.loudest) = (0.0, now);
            }
            // Over is what has come back to where it was, or for three pieces has been far below the bang itself: the music may be a little louder than
            // before by now. A single gap between two beats is no end.
            let quiet = seg.iter().rev().take(3).copied().fold(-200.0, f32::max);
            let over = now < x.before + own + 1.0 || quiet < x.before + own + (x.loudest - x.before) * 0.4;
            if x.age > SHORT {
                self.bang = None;
            } else if over && x.age > 0.25 && seg.len() > 2 {
                // And it's no part of what was heard, either.
                let before = x.before;
                (self.beat, self.since) = (x.loudest, 0.0);
                self.bang = None;
                self.moves = false;
                seg.drain(..seg.len() - 2);
                return Some(before);
            }
        } else if begins {
            self.bang = Some(Bang { before: b, age: 0.0, loudest: now });
        }
        if self.bang.is_some() {
            return Some(least.max(b));
        }
        self.listen(full, last(4), parts);
        if let Some(place) = self.place.filter(|_| self.uses) {
            // Louder than the first time: we didn't know all of it.
            return Some(place.max(self.lately(parts - KNOWN_OVER, 10.0)));
        }
        if songs != Songs::Even && self.gaps > 3.0 && self.gaps > self.seconds * 0.6 {
            // Somebody talks. That has its own rules.
            return None;
        }
        self.fooled += PIECE;
        if self.another(songs) {
            // The end of the other one is no part of it.
            seg.drain(..seg.len().saturating_sub(self.blocks.len()));
            (self.rises, self.risen) = (true, 0.0);
            return Some(b);
        }
        self.risen += PIECE;
        if self.risen < 40.0 && least > b + 2.0 {
            // It was only a verse.
            (self.fooled, self.risen) = (0.0, 99.0);
        }
        if self.rises {
            let to = if songs == Songs::Steady { self.guess(parts) } else { parts };
            if least > b || b - to < 1.0 {
                self.rises = false;
            } else {
                return Some((b - RISE * PIECE).max(to));
            }
        }
        match songs {
            Songs::Even => self.even(h, parts, least, b, young),
            Songs::Between => Some(self.between(h, parts, least, b, young)),
            _ => Some(self.steady(h, parts, least, b, young)),
        }
    }
    /// 100 ms more of it. `block`: the last four tenths of a second.
    fn listen(&mut self, full: bool, block: Db, parts: Db) {
        self.seconds += PIECE;
        self.gaps += if full { 0.0 } else { PIECE };
        self.top = self.top.max(parts);
        if block <= -70.0 {
            return;
        }
        self.whole.add(block);
        self.blocks.push_front(block);
        if self.blocks.len() > UNTITLED
            && let Some(x) = self.blocks.pop_back()
            && !self.titled
        {
            self.whole.take(x);
        }
    }
    /// The same as [`Whole::level`], but only of the last seconds.
    fn recent(&self, seconds: f32) -> Option<Db> {
        let x = || self.blocks.iter().take((seconds / PIECE) as usize).copied();
        let mean = average(x())?;
        average(x().filter(|b| *b > mean - 10.0))
    }
    /// The highest of these values within the last seconds.
    fn lately(&mut self, least: Db, seconds: f32) -> Db {
        self.now = self.now.max(least);
        self.tick += 1;
        if self.tick % 5 == 0 {
            self.least.push_front(std::mem::replace(&mut self.now, -200.0));
            self.least.truncate((seconds * 2.0) as usize);
        }
        self.least.iter().copied().fold(self.now, f32::max)
    }
    /// Without titles one song can follow the other without a gap. What has been much quieter for some seconds is another one.
    fn another(&mut self, songs: Songs) -> bool {
        let (less, after) = if self.fooled < 60.0 { OTHER[1] } else if songs == Songs::Steady { OTHER_STEADY } else { OTHER[0] };
        let n = (after / PIECE) as usize;
        let (Some(now), Some(all)) = (self.recent(after), self.recent(UNTITLED as f32 * PIECE)) else { return false };
        if self.titled || self.blocks.len() < 40.max(2 * n) || now > all - less {
            return false;
        }
        // And it goes on like that. While it's still getting quieter, nobody knows how loud it will be.
        if !average(self.blocks.iter().take(n / 2).copied()).zip(average(self.blocks.iter().skip(n / 2).take(n / 2).copied())).is_some_and(|(a, b)| (a - b).abs() < 2.5) {
            return false;
        }
        self.usual = self.next();
        while self.blocks.len() > n
            && let Some(x) = self.blocks.pop_back()
        {
            self.whole.take(x);
        }
        self.least.clear();
        (self.now, self.seconds, self.gaps, self.top) = (-200.0, after, 0.0, now);
        true
    }
    /// How loud the whole song will be, as far as anybody can say by now.
    fn guess(&self, parts: Db) -> Db {
        // Without a title only the last seconds are known, but it has still been playing for that long, and won't get louder any more.
        let t = self.seconds;
        let heard = self.whole.level().unwrap_or(parts) + at(&LIFT, t);
        let (usual, w) = self.known.map_or((self.usual, at(&ANYBODY, t)), |k| (k, at(&ARTIST, t)));
        let w = w / (1.0 + ((heard - usual) / STRANGE).powi(2));
        w * usual + (1.0 - w) * heard
    }
    fn steady(&mut self, h: Hands, parts: Db, least: Db, b: Db, young: f32) -> Db {
        let least_lately = self.lately(least, h.hold);
        let goal = self.guess(parts).max(least_lately);
        if young < 1.0 {
            goal
        } else if least > b {
            least
        } else {
            // Something loud has pushed it down, and it's over: the further away it is, the faster it comes back.
            let up = h.up + (b - goal - 3.0).max(0.0) / 3.0;
            b + (goal - b).clamp(-up * PIECE, h.down * PIECE)
        }
    }
    fn between(&mut self, h: Hands, parts: Db, least: Db, b: Db, young: f32) -> Db {
        let goal = self.lately(least, h.hold).max(self.recent(WINDOW).unwrap_or(parts));
        if young < 1.0 {
            goal
        } else if least > b {
            least
        } else {
            // In its first seconds a song is still finding its place.
            let haste = if young < 3.0 { 4.0 } else { 1.0 };
            let up = h.up * haste + (b - goal - FAR).max(0.0) / 3.0;
            b + (goal - b).clamp(-up * PIECE, h.down * haste * PIECE)
        }
    }
    fn even(&mut self, h: Hands, parts: Db, least: Db, b: Db, young: f32) -> Option<Db> {
        if young < 0.5 {
            return None;
        }
        if least > b && young > 1.0 {
            self.moves = true;
            return Some(least);
        }
        let off = parts - b;
        if off.abs() > h.dead {
            self.moves = true;
        } else if off.abs() < 0.3 {
            self.moves = false;
        }
        // In its first seconds a song is still finding its place.
        let haste = if young < 3.0 { 8.0 } else { 1.0 };
        let up = h.up * haste + (-off - FAR).max(0.0) / 2.0;
        Some(if self.moves { b + off.clamp(-up * PIECE, h.down * haste * PIECE) } else { b })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Kind, Learner};
    use super::*;
    /// Plays pieces of 100 ms and gives what the program is held at after each of them.
    fn play(l: &mut Learner, pieces: impl IntoIterator<Item = Db>) -> Vec<Db> {
        pieces.into_iter().map(|p| (l.piece(p), l.level()).1).collect()
    }
    fn song(songs: Songs) -> Learner {
        let mut l = Learner::new(Kind::Other, Some(-9.0));
        l.songs = songs;
        l.title(None, Some(1), None);
        l
    }
    /// So many seconds at this loudness, with a little life in it.
    fn part(seconds: f32, level: Db) -> Vec<Db> {
        (0..(seconds * 10.0) as usize).map(|i| level + [0.6, -0.4, 0.3, -0.8][i % 4]).collect()
    }
    #[test]
    fn steady_keeps_its_place_through_a_quiet_verse() {
        let mut l = song(Songs::Steady);
        play(&mut l, part(40.0, -9.0));
        let before = l.level();
        let verse = play(&mut l, part(20.0, -17.0));
        assert!((before + 9.0).abs() < 1.0, "{before}");
        // 20 s of it belong to the song as well, and slowly it's a little quieter as a whole.
        assert!(verse.iter().all(|x| (x - before).abs() < 2.0) && verse.windows(2).all(|w| (w[0] - w[1]).abs() < 0.05), "from {before} to {:?}", verse.last());
    }
    #[test]
    fn even_brings_the_same_verse_up_in_the_same_way_every_time() {
        let mut l = song(Songs::Even);
        play(&mut l, part(20.0, -9.0));
        let first = play(&mut l, part(12.0, -16.0));
        play(&mut l, part(20.0, -9.0));
        let second = play(&mut l, part(12.0, -16.0));
        assert!(first.iter().zip(&second).all(|(a, b)| (a - b).abs() < 0.7), "{:?} {:?}", first.last(), second.last());
        // By a decibel a second, and all the way.
        assert!(first.windows(2).all(|w| w[0] - w[1] < 0.11) && (first.last().unwrap() + 16.0).abs() < 0.7, "{:?}", first.last());
    }
    #[test]
    fn between_leaves_a_short_verse_alone_and_brings_a_calm_song_up() {
        let mut l = song(Songs::Between);
        play(&mut l, part(30.0, -9.0));
        let before = l.level();
        let verse = play(&mut l, part(50.0, -15.0));
        assert!((before + 9.0).abs() < 0.7 && before - verse[80] < 2.0, "from {before} to {} after 8 s", verse[80]);
        assert!((verse.last().unwrap() + 15.0).abs() < 0.8, "it went on, and is at {:?}", verse.last());
        // And nobody hears the way there.
        assert!(verse.windows(11).all(|w| (w[0] - w[10]).abs() < 0.5));
    }
    #[test]
    fn another_song_without_a_title_comes_up() {
        for songs in [Songs::Steady, Songs::Even, Songs::Between] {
            let mut l = Learner::new(Kind::Other, Some(-9.0));
            l.songs = songs;
            play(&mut l, part(40.0, -6.0));
            let calm = play(&mut l, part(20.0, -24.0));
            // Most songs aren't that quiet, so "steady" doesn't believe all of it so soon.
            let there = if songs == Songs::Steady { -13.5 } else { -23.0 };
            assert!(calm[100] < there, "{songs:?} is at {} after 10 s", calm[100]);
            // With titles we would know, so it's a quiet part of the same one.
            let mut l = song(Songs::Between);
            play(&mut l, part(40.0, -6.0));
            assert!(play(&mut l, part(7.0, -24.0)).iter().all(|x| *x > -8.0));
        }
    }
    #[test]
    fn a_louder_part_never_stays_far_above() {
        for songs in [Songs::Steady, Songs::Even, Songs::Between] {
            let mut l = song(songs);
            play(&mut l, part(20.0, -18.0));
            let chorus = play(&mut l, part(10.0, -8.0));
            assert!(chorus[8..].iter().all(|x| -8.0 - x < 3.0), "{songs:?} {:?}", &chorus[..12]);
        }
    }
    #[test]
    fn a_bang_is_forgotten() {
        for songs in [Songs::Steady, Songs::Even, Songs::Between] {
            let mut l = song(songs);
            play(&mut l, part(20.0, -14.0));
            let before = l.level();
            play(&mut l, [-1.0; 10]);
            let after = play(&mut l, part(5.0, -14.0));
            assert!(after[4..].iter().all(|x| (x - before).abs() < 0.8), "{songs:?} from {before}: {after:?}");
        }
    }
    #[test]
    fn a_blast_right_after_a_loud_beat_is_forgotten_as_well() {
        for songs in [Songs::Steady, Songs::Even, Songs::Between] {
            let mut l = song(songs);
            play(&mut l, part(20.0, -33.0));
            let before = l.level();
            // A phrase of the music itself, a second later half a second of something else, and the music is a little louder than before.
            play(&mut l, [vec![-25.0; 3], part(1.0, -32.0), vec![-12.0, -3.0, -3.0, -3.0, -4.0]].concat());
            let after = play(&mut l, part(5.0, -31.5));
            assert!(after[5..].iter().all(|x| (x - before).abs() < 3.0), "{songs:?} from {before}: {after:?}");
        }
    }
    #[test]
    fn a_beat_with_gaps_is_no_row_of_bangs() {
        for songs in [Songs::Steady, Songs::Even, Songs::Between] {
            let mut l = song(songs);
            play(&mut l, part(20.0, -22.0));
            // The chorus: kicks every 400 ms, and far less between them.
            let x = play(&mut l, (0..60).map(|i| [-6.0, -8.0, -15.0, -16.0][i % 4]));
            assert!(x[12..].windows(2).all(|w| w[1] - w[0] > -0.5), "{songs:?} jumps up in the middle of it: {x:?}");
        }
    }
    #[test]
    fn a_song_that_was_heard_before_has_its_place_from_the_first_note_on() {
        let mut l = song(Songs::Steady);
        l.ways(Songs::Steady, true);
        let all = [part(15.0, -20.0), part(30.0, -10.0), part(15.0, -18.0)].concat();
        play(&mut l, all.iter().copied());
        let (id, h) = l.of_the_song().unwrap();
        let whole = crate::meter::integrated(&all).unwrap();
        l.title(None, Some(id), Some(h));
        let again = play(&mut l, all.iter().copied());
        assert!(l.is_known() && again.iter().all(|x| (x - whole).abs() < 0.6), "{whole} {:?}", &again[..5]);
        // The other ways don't care, also when somebody changes in the middle of it.
        for songs in [Songs::Today, Songs::Even, Songs::Between] {
            let twice: Vec<Vec<Db>> = [false, true]
                .into_iter()
                .map(|on| {
                    let mut l = song(songs);
                    l.ways(songs, on);
                    play(&mut l, all.iter().copied());
                    let (id, h) = l.of_the_song().unwrap();
                    l.title(None, Some(id), Some(h).filter(|_| on));
                    let x = play(&mut l, all.iter().copied());
                    assert!(!l.is_known());
                    l.ways(Songs::Steady, on);
                    assert!(l.is_known() == on && (!on || (play(&mut l, part(1.0, -18.0))[9] - whole).abs() < 0.6));
                    x
                })
                .collect();
            assert!(twice[0] == twice[1], "{songs:?}");
        }
        // What is louder than it ever was is no part of it, and it's known at once.
        assert!(!l.is_stranger(-6.0), "nobody has said yet how loud its loudest moment was");
        l.title(None, Some(3), None);
        play(&mut l, part(60.0, -10.0));
        assert!(!l.is_stranger(-4.0));
        let h = l.of_the_song().unwrap().1;
        l.title(None, Some(3), Some(h));
        assert!(l.is_stranger(-2.0) && !l.is_stranger(-3.5));
        // And it teaches nothing.
        play(&mut l, part(5.0, -10.0));
        let place = l.level();
        for _ in 0..10 {
            l.is_stranger(-1.0);
            play(&mut l, [-1.0]);
        }
        assert!(play(&mut l, part(3.0, -10.0)).iter().all(|x| (x - place).abs() < 0.3), "from {place} to {}", l.level());
        // Only a moment of it isn't enough.
        l.title(None, Some(2), None);
        play(&mut l, part(20.0, -10.0));
        let h = l.of_the_song().unwrap().1;
        l.title(None, Some(2), Some(h));
        assert!(!l.is_known());
    }
    #[test]
    fn something_else_under_a_known_title_is_heard_for_what_it_is() {
        let mut l = song(Songs::Steady);
        l.ways(Songs::Steady, true);
        let calm = [part(20.0, -20.0), part(30.0, -12.0), part(5.0, -9.0)].concat();
        play(&mut l, calm.iter().copied());
        let (id, h) = l.of_the_song().unwrap();
        let (place, whole) = (h.place().unwrap(), h.whole.level());
        // A loud advert.
        l.title(None, Some(id), Some(h));
        let advert = play(&mut l, part(20.0, -3.0));
        assert!(!l.is_known() && advert[45..].iter().all(|x| -3.0 - x < 3.0), "{:?}", &advert[..60]);
        assert!(l.of_the_song().unwrap().1.whole.level() == whole, "it has spoilt what we know of the song");
        // And then the song.
        play(&mut l, [-200.0; 12]);
        let again = play(&mut l, calm.iter().copied());
        assert!(l.is_known() && again[10..].iter().all(|x| (x - place).abs() < 0.6), "{place} {:?}", &again[..20]);
        // One that isn't louder than the song's own loudest part, but the song begins quietly.
        l.title(None, Some(id), l.of_the_song().map(|h| h.1));
        let advert = play(&mut l, part(20.0, -9.0));
        assert!(!l.is_known() && advert[70..].iter().all(|x| -9.0 - x < 2.5), "{:?}", &advert[..80]);
        // Its player has been turned down, and nobody has said a word.
        l.title(None, Some(id), l.of_the_song().map(|h| h.1));
        play(&mut l, calm.iter().map(|x| x - 9.0));
        assert!(!l.is_known());
        // A title that comes a second too late, or too early, changes nothing.
        for late in [0, 10] {
            l.title(None, Some(id), l.of_the_song().map(|h| h.1));
            play(&mut l, vec![-200.0; 10 - late]);
            play(&mut l, calm[late..].iter().copied());
            assert!(l.is_known() && (l.level() - place).abs() < 0.6);
        }
        // A blast in its first seconds.
        l.title(None, Some(id), l.of_the_song().map(|h| h.1));
        play(&mut l, calm[..50].iter().copied());
        for _ in 0..10 {
            l.is_stranger(0.0);
            play(&mut l, [0.0]);
        }
        play(&mut l, calm[60..400].iter().copied());
        assert!(l.is_known() && (l.level() - place).abs() < 0.6);
        // A blast in it isn't enough, and neither is its own loudest part.
        for x in [-1.0; 15] {
            l.is_stranger(x);
            play(&mut l, [x]);
        }
        play(&mut l, part(10.0, -12.0));
        assert!(l.is_known());
        // Its player has been turned up, and it stays like that: that's how loud it is from now on.
        l.title(None, Some(id), l.of_the_song().map(|h| h.1));
        play(&mut l, part(120.0, -4.0));
        assert!((l.of_the_song().unwrap().1.place().unwrap() + 4.0).abs() < 0.7);
    }
    #[test]
    fn a_calm_song_without_a_title_gets_where_it_belongs() {
        let mut l = Learner::new(Kind::Other, Some(-9.0));
        l.songs = Songs::Steady;
        play(&mut l, part(40.0, -8.0));
        // A second of silence, and then a song that's calmer than most.
        play(&mut l, [-200.0; 10]);
        let x = play(&mut l, part(90.0, -13.0));
        assert!((x[600] + 13.0).abs() < 1.2 && (x.last().unwrap() + 13.0).abs() < 0.7, "after a minute {}, at last {:?}", x[600], x.last());
    }
    #[test]
    fn a_player_that_is_turned_down_is_known_after_one_song() {
        let mut l = song(Songs::Steady);
        play(&mut l, part(60.0, -30.0));
        l.title(None, Some(2), None);
        let next = play(&mut l, part(5.0, -31.0));
        assert!((next[20] + 31.0).abs() < 4.0, "the next one begins at {}", next[20]);
    }
    #[test]
    fn somebody_who_talks_is_no_song() {
        // Words and short pauses, much quieter than songs are.
        let mut l = song(Songs::Steady);
        let talk = (0..600).map(|i| if i % 23 > 18 { -58.0 } else { -20.0 + [2.0, -3.0, 3.0][i % 3] });
        let x = play(&mut l, talk);
        assert!((x[100] + 19.0).abs() < 2.5, "{}", x[100]);
    }
}
