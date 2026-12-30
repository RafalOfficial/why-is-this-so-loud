//! What one slider does from moment to moment: glide to where the loudness wants it, cut blasts, and stay low in silence.
//! Pure rules with made-up time. All levels are dB, `peak` is the program's level before its slider.
use base::Db;

/// Quieter than this counts as silence.
pub const QUIET: Db = -80.0;
/// Silent for this long: something new may come.
const PAUSE: f64 = 0.2;
/// A first sound has to be harmless for this long before the slider comes up.
const PROOF: f64 = 0.022;
/// And then it comes up this fast, in dB per second.
const RISE: Db = 1000.0;
/// After a cut the slider stays down this long, and longer when cuts follow each other: a steady lower level is better than pumping.
const HOLD: f64 = 0.15;
const LONGEST_HOLD: f64 = 3.0;
/// Silent for this long, and what comes next may be another song: the slider goes down to [`Rules::rest`].
const LONG_PAUSE: f64 = 0.45;
/// When somebody talks, the next word is far more likely than a song, and it shouldn't begin as if somebody faded it in. So there the slider goes
/// down slowly, and it's at that place after this many seconds.
const NO_WORD: f64 = 2.0;
/// When something loud is over, the slider comes back up at this speed, in dB per second, until it's so close to its place. From there gently.
const EASE: Db = 130.0;
const NEARLY: Db = 3.0;
const GENTLY: Db = 15.0;
/// A word that was too loud holds the slider down for the rest of the sentence, in seconds.
const STAY: f64 = 2.0;
/// A cut that is deeper than [`NEARLY`] was a blast, and that is over after so many seconds without another one.
const OVER: f64 = 0.05;
/// Peaks closer together than this are drums. Further apart they are shots, and between those everything is as loud as before.
const BEAT: f64 = 1.5;
const RELEASE: Db = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// Where the slider belongs, by the loudness.
    pub base: Db,
    /// Peaks behind the slider stay below this, in dBFS.
    pub cap: Db,
    pub guard: bool,
    /// Low in silence, so that even the loudest first sound can't pass the cap.
    pub wary: bool,
    /// The place in a longer silence: there the loudest music of all lands where it should from its first moment on.
    pub rest: Db,
    /// Not higher than this, by how loud it is at this very moment. See [`Moment`].
    pub loud: Db,
    /// What is too loud now is only a little louder, so the slider doesn't come back between two words.
    pub stays: bool,
    /// A game. Shots follow each other there, and between them it stays down.
    pub game: bool,
    /// Somebody was talking before this silence.
    pub talk: bool,
    /// dB per second.
    pub up: Db,
    pub down: Db,
    /// Taken off on top of everything, at once: hush, voices first. 0 or less. It brings its own fade.
    pub lower: Db,
}

/// The guard had to cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub peak: Db,
    /// How far above the cap it would have been.
    pub over: Db,
    /// Loud from its first moment on.
    pub first: bool,
}

#[derive(Clone, Debug)]
pub struct Knob {
    /// Where the slider is.
    pub gain: Db,
    glide: Db,
    cut: Db,
    over_at: f64,
    /// How long this cut is held after the last peak.
    hold: f64,
    /// Since when there is sound. `None` = silence.
    sound: Option<f64>,
    heard_at: f64,
    /// In silence and right after it.
    lid: Db,
    /// While something is louder than we knew.
    loud: Db,
    /// Until then it doesn't come back.
    stay: f64,
    last: f64,
    fade: Option<(f64, Db)>,
}
impl Knob {
    /// `gain` is where the slider is right now.
    pub fn new(t: f64, gain: Db) -> Knob {
        Knob { gain, glide: gain, cut: f32::INFINITY, over_at: -99.0, hold: HOLD, sound: None, heard_at: -9.0, lid: f32::INFINITY, loud: f32::INFINITY, stay: 0.0, last: t, fade: None }
    }
    pub fn sounding(&self) -> bool {
        self.sound.is_some()
    }
    /// The slow part alone, without cuts.
    pub fn glide(&self) -> Db {
        self.glide
    }
    pub fn cutting(&self) -> bool {
        self.cut < self.glide
    }
    /// The slider can't go lower for a while without anybody noticing: something has to look at every step.
    pub fn alert(&self) -> bool {
        self.cutting() || self.lid < self.glide || self.loud < self.glide || self.fade.is_some()
    }
    /// Reach the wanted place in this many seconds, whatever the speeds say.
    pub fn fade(&mut self, t: f64, base: Db, seconds: f64) {
        self.fade = Some((t + seconds, (base - self.glide).abs() / seconds as f32));
    }
    /// Somebody else moved the slider and we accept that.
    pub fn moved(&mut self, gain: Db) {
        self.put(gain, 0.0);
    }
    /// The same, while it's lowered by this much for a moment. What was meant is the place without that.
    pub fn put(&mut self, gain: Db, lower: Db) {
        self.gain = gain;
        self.glide = gain - lower;
    }
    /// Windows' volume went up, and nothing may get louder by it: everything goes down by as much, at once.
    pub fn drop_by(&mut self, db: Db) {
        for x in [&mut self.gain, &mut self.glide, &mut self.cut, &mut self.lid, &mut self.loud] {
            *x -= db;
        }
    }
    /// It belongs down here from this moment on.
    pub fn sink(&mut self, base: Db) {
        self.glide = self.glide.min(base);
    }
    /// The stream has stopped, so whatever comes next is a first sound. Nobody has to wait whether the silence lasts.
    pub fn stopped(&mut self, r: &Rules) {
        self.sound = None;
        self.heard_at = f64::NEG_INFINITY;
        if r.wary {
            self.lid = r.cap.min(r.rest);
            self.gain = self.gain.min(self.lid);
        }
    }
    /// One step. `peak` is `None` when nobody looked at the meter this time.
    pub fn step(&mut self, t: f64, peak: Option<Db>, r: &Rules) -> Option<Cut> {
        let dt = (t - self.last).clamp(0.0, 0.5) as f32;
        self.last = t;
        let (mut up, mut down) = (r.up, r.down);
        if let Some((end, speed)) = self.fade {
            up = up.max(speed);
            down = down.max(speed);
            if t >= end {
                self.fade = None;
                self.glide = r.base;
            }
        }
        self.glide = if r.base < self.glide { (self.glide - down * dt).max(r.base) } else { (self.glide + up * dt).min(r.base) };
        let mut told = None;
        let safe = r.cap;
        if let Some(p) = peak {
            if p > QUIET {
                self.heard_at = t;
                self.sound.get_or_insert(t);
            } else if t - self.heard_at > PAUSE {
                self.sound = None;
            }
            let allowed = r.cap - p.max(QUIET);
            let place = self.glide + r.lower;
            if r.guard && p > QUIET && allowed < place {
                if !self.cutting() {
                    self.hold = if t - self.over_at < BEAT { (self.hold * 4.0).min(LONGEST_HOLD) } else { HOLD };
                }
                if allowed < self.cut {
                    // Also when it gets deeper: the first look may have seen only the beginning of a blast.
                    told = Some(Cut { peak: p, over: place - allowed, first: self.sound.is_some_and(|s| t - s < 0.05) });
                }
                self.cut = self.cut.min(allowed);
                self.over_at = t;
            }
            if self.cutting() {
                if t - self.over_at > self.hold {
                    self.cut += RELEASE * dt;
                } else if !r.game && t - self.over_at > OVER && self.cut < place - NEARLY {
                    self.cut = (self.cut + EASE * dt).min(place - NEARLY);
                }
                if r.guard && p > QUIET {
                    self.cut = self.cut.min(allowed);
                }
            }
        }
        if !self.cutting() || !r.guard {
            self.cut = f32::INFINITY;
        }
        if r.wary {
            match self.sound {
                None => {
                    let pause = t - self.heard_at;
                    let way = if r.talk { ((pause - LONG_PAUSE) / (NO_WORD - LONG_PAUSE)).clamp(0.0, 1.0) as f32 } else { 1.0 };
                    self.lid = if pause > LONG_PAUSE && r.rest < safe { safe - (safe - r.rest).min(200.0) * way } else { safe };
                }
                Some(since) if self.lid < self.glide => {
                    if t - since > PROOF {
                        self.lid += RISE * dt;
                    }
                }
                Some(_) => self.lid = f32::INFINITY,
            }
        } else {
            self.lid = f32::INFINITY;
        }
        // Down at once, up again without a jump. Above 0 dB it says nothing any more.
        let near = r.base.max(self.glide) + r.lower - NEARLY;
        if r.loud < self.loud {
            self.loud = r.loud;
            // Down in earnest, and not by the half decibel that nobody hears.
            self.stay = if r.stays && self.loud < self.glide + r.lower - 0.5 { t + STAY } else { 0.0 };
        } else if t > self.stay {
            self.loud = (self.loud + if self.loud < near { EASE } else { GENTLY } * dt).min(r.loud);
        }
        if self.loud > 0.0 {
            self.loud = f32::INFINITY;
        }
        self.gain = (self.glide + r.lower).min(self.cut).min(self.lid).min(self.loud).min(0.0);
        told
    }
}

/// So many steps of 10 ms belong to a moment.
const STEPS: usize = 40;
/// After so many steps we know how loud something new is.
const SECOND: usize = 100;
/// So many steps without a gap are no words any more.
const BREATH: usize = 250;
/// And after so many of them what follows a short silence is most likely the next song, and not the next sentence.
const SONG: usize = 400;
const WINDOWS: [usize; 4] = [5, 10, 20, 40];
/// More than this is never usual, for sound with gaps and without.
const MOST: [[Db; 4]; 2] = [[12.0, 10.0, 8.0, 6.5], [10.0, 8.0, 6.5, 5.0]];
/// Something new with gaps in it, like a word, has to be so far above what we know before anybody does anything.
const CLEARLY: Db = 6.0;
/// How loud a program is at this very moment, before its slider: the last four tenths of a second in steps of 10 ms. What is learned about a
/// program needs a second or more. This knows within some hundredths of a second that something much louder has begun.
#[derive(Clone, Debug)]
pub struct Moment {
    /// The power of each step, the newest first.
    steps: [f64; STEPS],
    /// So many steps since the sound began, or since it got much louder. Only these count then.
    since: usize,
    /// Their power, for a whole second.
    new: (f64, usize),
    /// It began after a silence, or it was far louder than everything before it.
    far: bool,
    /// How loud it was before that.
    from: Db,
    /// What we believe about the program, and whether that's more than a guess.
    known: Db,
    heard: bool,
    /// What we believed when this began. Within its first second the learner comes closer, step by step, and that's no reason to let go of it
    /// while the slider is still on its way.
    before: Db,
    /// The same, or the loudness of the last three seconds, if that's more.
    usual: Db,
    /// Steps since the last thing began.
    age: usize,
    /// Silent for so many steps, and how long the silence was before this sound.
    quiet: usize,
    /// So many steps since the last gap. A gap is 50 ms that are far quieter than what is around them. What begins after a longer silence
    /// counts as music until there's one. What begins after a short one is the next word, or after music the next song.
    whole: usize,
    /// The same, but nothing is taken for music before it has gone on for so long. And whether it was music before this silence.
    run: usize,
    music: bool,
    /// How far the loudest 50, 100, 200 and 400 ms of the last seconds were above what we believe. Every beat does that. The first for sound
    /// with gaps in it, like words, the second for sound without: what is usual for a voice would be far too loud for a song.
    beat: [[Db; 4]; 2],
    /// The same for the last three seconds, in steps of 100 ms.
    pieces: [f64; 30],
    /// And only what went on without a break.
    unbroken: [f64; 30],
    turn: usize,
}
/// What a moment has found out.
#[derive(Clone, Copy, Debug)]
pub enum News {
    /// Something has begun a second ago, and this loud it has been since then.
    Began(Db),
    /// Music has stopped for 150 ms or longer, and right now there is sound again.
    Again,
    /// Something loud that went on for a while is over, and what is there now is this loud.
    Ended(Db),
}
fn power(l: Db) -> f64 {
    10f64.powf(l as f64 / 10.0)
}
fn level(p: f64) -> Db {
    (10.0 * p.max(1e-12).log10()) as f32
}
impl Default for Moment {
    fn default() -> Moment {
        Moment { steps: [0.0; STEPS], since: 0, new: (0.0, 0), far: true, from: 0.0, known: 0.0, usual: 0.0, heard: false, before: 0.0, age: 0, quiet: 999, whole: BREATH, run: 0, music: false, beat: [[5.0, 4.0, 3.0, 2.5]; 2], pieces: [0.0; 30], unbroken: [0.0; 30], turn: 0 }
    }
}
impl Moment {
    fn mean(&self, n: usize) -> Db {
        level(self.steps[..n].iter().sum::<f64>() / n as f64)
    }
    /// No gap for some seconds, so it's no words. A vowel can be a fifth of a second long, and a sentence without a breath two seconds.
    pub fn full(&self) -> bool {
        self.whole >= BREATH
    }
    /// Nobody has looked for a while, because nothing played.
    pub fn slept(&mut self) {
        if self.quiet == 0 {
            self.music = self.run >= SONG;
        }
        (self.since, self.far, self.new, self.quiet) = (0, true, (0.0, 0), 999);
        self.steps = [0.0; STEPS];
        self.unbroken = [0.0; 30];
    }
    fn begins(&mut self, steps: usize) {
        self.before = if self.new.1 < SECOND && self.since > 0 { self.before.min(self.known) } else { self.known };
        (self.since, self.age) = (steps, steps);
        self.new = (self.steps[..steps].iter().sum(), steps);
    }
    /// So far it was only estimated how loud it is, and that was this much too loud.
    pub fn was_louder(&mut self, by: Db) {
        let less = power(-by);
        self.steps.iter_mut().chain(&mut self.pieces).chain(&mut self.unbroken).for_each(|p| *p *= less);
        self.new.0 *= less;
    }
    /// The loudness of the next 10 ms, what we believe about the program, and whether that's more than its first second. `sure`: nobody has to
    /// guess how loud it is. The first second isn't over before that.
    pub fn step(&mut self, l: Db, known: Db, heard: bool, sure: bool) -> Option<News> {
        (self.known, self.heard) = (known, heard);
        self.age += 1;
        self.steps.rotate_right(1);
        self.steps[0] = if l > QUIET { power(l) } else { 0.0 };
        self.turn += 1;
        if self.turn % 10 == 0 {
            self.pieces.rotate_right(1);
            self.pieces[0] = self.steps[..10].iter().sum::<f64>() / 10.0;
            self.unbroken.rotate_right(1);
            self.unbroken[0] = self.pieces[0];
        }
        let mut done = None;
        if l <= QUIET {
            if self.quiet == 0 {
                self.music = self.run >= SONG;
            }
            self.quiet += 1;
            if self.quiet > 20 {
                (self.since, self.far, self.new) = (0, true, (0.0, 0));
            }
        } else {
            if self.quiet > 20 {
                self.whole = if self.quiet >= 80 || self.music { BREATH } else { 0 };
                self.run = 0;
            }
            if self.quiet >= 15 && self.music {
                (self.run, self.music) = (0, false);
                (self.since, self.far, self.new) = (0, true, (0.0, 0));
                done = Some(News::Again);
            }
            self.quiet = 0;
        }
        if self.since > 0 || l > QUIET {
            if self.since == 0 {
                self.before = known;
            }
            self.since = (self.since + 1).min(STEPS);
            if self.new.1 < SECOND - !sure as usize {
                self.new = (self.new.0 + self.steps[0], self.new.1 + 1);
                if self.new.1 == SECOND {
                    done = Some(News::Began(level(self.new.0 / SECOND as f64)));
                }
            }
        }
        // Much louder than what we know, or than what has just begun, and louder than its usual beats: from here on it's something new.
        let now = self.mean(5);
        // Something that swells is no beat, and what we believe comes behind it.
        let usual = known.max(level(self.pieces.iter().sum::<f64>() / 30.0));
        self.usual = usual;
        (self.whole, self.run) = if self.since >= 10 && now < self.mean(self.since) - 12.0 { (0, 0) } else { (self.whole + 1, self.run + 1) };
        // What was there before the last steps.
        let like = |n: usize| {
            let old = level(self.steps[n..self.since.max(n + 1)].iter().sum::<f64>() / self.since.saturating_sub(n).max(1) as f64);
            if self.since < STEPS && self.full() { old } else { usual.max(old) }
        };
        let kind = self.full() as usize;
        // And it has to be louder than what we know, or it's a loud syllable after a soft one.
        let least = known + [9.0, 4.0][kind];
        // The longer it lasts, the less it takes. What is far louder than all that counts from its first moment on.
        let new = WINDOWS[..3].iter().zip([[13.0, 11.0, 9.0], [13.0, 5.0, 4.0]][kind]).zip(self.beat[kind]).any(|((n, more), b)| self.since >= *n + 5 && self.mean(*n) > (like(*n) + (b + 2.5).max(more)).max(least));
        // Far louder: that shows in the first steps, or a little later.
        let like = like(5);
        if self.new.1 <= 10 && now > self.from.max(known) + 13.0 {
            self.far = true;
        }
        if new {
            (self.from, self.far) = (like, now > like.max(known) + 13.0);
            self.begins(self.steps[..10].iter().position(|p| *p < power(like + 3.0)).unwrap_or(10).clamp(2, 10));
        }
        // And when it's over, it's over.
        if self.since >= 10 && now < self.mean(self.since) - 10.0 {
            // A drum fades away as well, but it hasn't lasted that long.
            if self.age >= STEPS && l > QUIET {
                done = Some(News::Ended(self.mean(3)));
            }
            self.begins(5);
            // Nothing new, it only goes on.
            (self.new.1, self.far) = (SECOND, false);
            self.unbroken = [power(self.mean(3)); 30];
        }
        for (i, n) in WINDOWS.into_iter().enumerate().filter(|x| self.since >= x.1) {
            let over = self.mean(n) - usual;
            if over > MOST[0][i] + 2.0 {
                // That's no beat.
                continue;
            }
            let b = &mut self.beat[kind][i];
            *b = (*b + (over - *b) * if over > *b { 0.12 } else { 0.0005 }).clamp(2.0, MOST[kind][i]);
        }
        done
    }
    pub fn far(&self) -> bool {
        self.far
    }
    /// It's silent right now, and before that somebody was talking.
    pub fn talk(&self) -> bool {
        (1..999).contains(&self.quiet) && !self.music
    }
    /// What is taken down now is a word or a drum, and not something far louder. It stays down for a while, or everything would breathe.
    pub fn stays(&self) -> bool {
        !self.far && (self.new.1 >= SECOND || !self.full())
    }
    /// So loud is it for the way down. A steady sound counts in full as soon as it has begun. After that, single beats may be louder than
    /// the average, and the shorter they are, the more.
    pub fn loud(&self) -> Db {
        if self.since < 2 {
            return -120.0;
        }
        let of = |n: usize, less: Db| if self.since >= n { self.mean(n) - less } else { -120.0 };
        // A drum is over before it's worth anything. But after a silence, or when it's far louder, nobody waits for that.
        let words = !self.full();
        let wait = if self.far { 0.0 } else if words && self.since < 10 { 99.0 } else { (10.0 - self.since as f32).clamp(0.0, 5.0) };
        let since = match self.new {
            // The longer it goes on, the surer. And after a silence there's no way back from too loud.
            (p, n) if n < SECOND => level(p / n.max(1) as f64) - wait + if self.far { 1.0 } else { ((n as f32 - 20.0) / 20.0).clamp(0.0, 1.0) },
            _ if self.since < STEPS => self.mean(self.since),
            _ => -120.0,
        };
        // The first words after a silence may be a little louder than the rest.
        let clearly = if words { CLEARLY } else if self.far && self.heard { CLEARLY / 2.0 } else { 0.0 };
        // And a drum that fades away again is no news at all.
        let fades = !self.far && self.since >= 5 && self.new.1 < 20 && self.mean(5) < since - 4.0;
        let known = if self.new.1 < SECOND { self.known.min(self.before) } else { self.known };
        let over = since - known;
        let since = if over < clearly || words && !self.far || fades {
            -120.0
        } else if words && self.new.1 < SECOND {
            // A syllable is louder than its voice, also in a laugh. What is far louder than any of them, or goes on, counts in full.
            since - CLEARLY * ((18.0 - over) / 6.0).clamp(0.0, 1.0) * ((30.0 - self.new.1 as f32) / 15.0).clamp(0.0, 1.0)
        } else {
            since
        };
        // A loud word hurts nobody, but a voice that breathes up and down is no pleasure.
        if words {
            return since.max(of(20, 7.0)).max(of(40, 6.0));
        }
        // Only what is louder than its usual beats counts, and one beat may be a little louder than the last.
        let more = (self.usual - self.known).clamp(0.0, 1.5);
        WINDOWS.into_iter().zip(self.beat[1]).skip(1).map(|(n, b)| of(n, (b + more + if n <= 10 { 2.0 } else { 1.0 } - 2.0).max(0.0))).fold(since, f32::max)
    }
    /// The loudness of the last four tenths of a second, as it is.
    pub fn now(&self) -> Db {
        self.mean(STEPS)
    }
    /// The loudness of the last twentieth of a second.
    pub fn short(&self) -> Db {
        self.mean(5)
    }
    /// For a game: shots and explosions may be loud, but not everything for seconds.
    pub fn long(&self) -> Db {
        level(self.unbroken.iter().sum::<f64>() / 30.0).max(self.mean(STEPS) - 5.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: Rules = Rules { base: 0.0, cap: -10.0, guard: true, wary: true, rest: f32::INFINITY, loud: f32::INFINITY, stays: false, game: false, talk: false, up: 20.0, down: 60.0, lower: 0.0 };
    /// Runs the steps Windows' sound engine makes, 10 ms each. `f` gives the peak of each step.
    fn run(k: &mut Knob, from: f64, seconds: f64, r: &Rules, mut f: impl FnMut(f64) -> Db) -> Vec<(f64, Db)> {
        (0..(seconds * 100.0) as usize)
            .map(|i| {
                let t = from + i as f64 * 0.01;
                k.step(t, Some(f(t)), r);
                (t, k.gain)
            })
            .collect()
    }
    #[test]
    fn silence_keeps_it_low_and_a_quiet_sound_brings_it_up_fast() {
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 0.5, &R, |_| -120.0);
        assert_eq!(k.gain, -10.0, "a full-scale blast lands at the cap");
        let g = run(&mut k, 0.51, 0.1, &R, |_| -30.0);
        let full = g.iter().find(|x| x.1 >= -0.1).unwrap().0 - 0.51;
        assert!(full < 0.036, "{full}");
    }
    #[test]
    fn a_blast_out_of_silence_never_passes() {
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 0.5, &R, |_| -120.0);
        for (_, g) in run(&mut k, 0.51, 0.5, &R, |_| -0.5) {
            assert!(g - 0.5 <= -10.0 + 0.01, "{g}");
        }
    }
    #[test]
    fn a_stream_that_stops_is_low_at_once() {
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 1.0, &R, |_| -30.0);
        assert_eq!(k.gain, 0.0);
        k.stopped(&R);
        assert_eq!(k.gain, -10.0);
        // 20 ms later the next one begins with a blast.
        for (_, g) in run(&mut k, 1.03, 0.3, &R, |_| -0.5) {
            assert!(g - 0.5 <= -10.0 + 0.01, "{g}");
        }
    }
    #[test]
    fn a_blast_in_a_sound_is_cut_at_the_next_step_and_let_go_soon_after() {
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 1.0, &R, |_| -30.0);
        assert_eq!(k.gain, 0.0);
        let g = run(&mut k, 1.01, 0.3, &R, |_| -1.0);
        assert!(g.iter().all(|x| x.1 <= -9.0));
        let g = run(&mut k, 1.31, 1.0, &R, |_| -30.0);
        let back = g.iter().find(|x| x.1 > -1.0).unwrap().0 - 1.31;
        assert!((0.1..0.4).contains(&back), "{back}");
    }
    #[test]
    fn drums_do_not_pump() {
        // A kick 3 dB above the cap twice a second.
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 0.5, &R, |_| -20.0);
        let g = run(&mut k, 0.51, 20.0, &R, |t| if t % 0.5 < 0.03 { -7.0 } else { -20.0 });
        let late: Vec<Db> = g.iter().filter(|x| x.0 > 5.0).map(|x| x.1).collect();
        let (lo, hi) = late.iter().fold((9f32, -99f32), |a, v| (a.0.min(*v), a.1.max(*v)));
        assert!(hi - lo < 0.5, "moves between {lo} and {hi}");
    }
    #[test]
    fn between_shots_everything_is_as_loud_as_before() {
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 0.5, &R, |_| -30.0);
        // One every two seconds, for a minute.
        let g = run(&mut k, 0.51, 60.0, &R, |t| if t % 2.0 < 0.3 { -1.0 } else { -30.0 });
        assert!(g.iter().filter(|x| x.0 > 3.0 && x.0 % 2.0 > 0.7).all(|x| x.1 > -0.1));
    }
    #[test]
    fn games_are_not_held_down_in_silence() {
        let r = Rules { wary: false, cap: -4.0, up: 0.5, down: 0.5, ..R };
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 5.0, &r, |_| -120.0);
        assert_eq!(k.gain, 0.0);
    }
    #[test]
    fn a_fade_arrives_on_time() {
        let mut k = Knob::new(0.0, 0.0);
        run(&mut k, 0.01, 1.0, &R, |_| -30.0);
        k.fade(1.0, -40.0, 0.15);
        let r = Rules { base: -40.0, up: 1.0, down: 1.0, ..R };
        let g = run(&mut k, 1.01, 0.3, &r, |_| -30.0);
        assert!((g[7].1 + 20.0).abs() < 4.0 && g[16].1 == -40.0, "{:?}", &g[..17]);
    }
    /// Steps of 10 ms: how loud each is, and what is believed. Gives the way down for each, and the news.
    fn hears(m: &mut Moment, known: Db, steps: impl IntoIterator<Item = Db>) -> (Vec<Db>, Vec<News>) {
        let mut news = vec![];
        let loud = steps
            .into_iter()
            .map(|l| {
                news.extend(m.step(l, known, true, true));
                m.loud()
            })
            .collect();
        (loud, news)
    }
    /// 150 beats a minute: a kick 5 dB above the average, and less between two of them.
    fn beat(level: Db, seconds: f32) -> Vec<Db> {
        (0..(seconds * 100.0) as usize).map(|i| level + [3.5, 0.3, -4.2, -5.2][i % 40 / 10]).collect()
    }
    #[test]
    fn something_far_louder_is_known_within_50_ms() {
        // Talking at -24, and right in the middle of it hard music at -8.
        let mut m = Moment::default();
        hears(&mut m, -24.0, (0..500).map(|i| if i % 30 < 6 { -50.0 } else { -22.0 }));
        let (loud, news) = hears(&mut m, -24.0, beat(-8.0, 1.5));
        assert!(loud[4] > -9.0, "after 50 ms it counts as {}", loud[4]);
        assert!(loud[4..95].iter().all(|l| *l > -11.0), "{loud:.0?}");
        // And after a second it's known how loud it is.
        let began: Vec<Db> = news.iter().filter_map(|n| if let News::Began(l) = n { Some(*l) } else { None }).collect();
        assert!(began.len() == 1 && (began[0] + 8.0).abs() < 1.0, "{began:?}");
    }
    #[test]
    fn a_beat_and_a_word_are_no_news() {
        let mut m = Moment::default();
        hears(&mut m, -8.0, beat(-8.0, 5.0));
        let (loud, news) = hears(&mut m, -8.0, beat(-8.0, 20.0));
        // 2 dB more than what is believed is what the slider may be too high, so up to there nothing moves.
        assert!(loud.iter().all(|l| *l < -8.0 + 2.0) && news.is_empty(), "{:?} {news:?}", loud.iter().copied().fold(-99.0, f32::max));
        // A voice: loud syllables after soft ones, with gaps between them.
        let mut m = Moment::default();
        let voice = |n: usize| (0..n).map(|i| if i % 37 > 30 { -60.0 } else { -24.0 + [5.0, -6.0, 8.0, -2.0][i / 37 % 4] }).collect::<Vec<_>>();
        hears(&mut m, -24.0, voice(500));
        let (loud, news) = hears(&mut m, -24.0, voice(3000));
        let began = news.iter().filter(|n| matches!(n, News::Began(_))).count();
        assert!(loud.iter().all(|l| *l < -24.0 + 2.0) && began == 0, "{:?}, {began} news", loud.iter().copied().fold(-99.0, f32::max));
    }
    #[test]
    fn when_a_blast_is_over_everybody_knows_it() {
        let mut m = Moment::default();
        hears(&mut m, -30.0, beat(-30.0, 5.0));
        let (loud, _) = hears(&mut m, -30.0, vec![-5.0; 60]);
        assert!(loud[4..].iter().all(|l| *l > -8.0));
        let (loud, news) = hears(&mut m, -30.0, beat(-30.0, 1.0));
        assert!(matches!(news[..], [News::Ended(l)] if l < -24.0), "{news:?}");
        assert!(loud[6..].iter().all(|l| *l < -24.0), "{loud:.0?}");
    }
    #[test]
    fn after_a_blast_there_is_no_hole() {
        // It comes back quickly to 3 dB below its place, and from there gently. A game keeps its shots down.
        for (game, most) in [(false, 0.3), (true, 0.7)] {
            let r = Rules { cap: -24.0, base: -8.0, wary: false, game, ..R };
            let mut k = Knob::new(0.0, -8.0);
            run(&mut k, 0.01, 1.0, &r, |_| -30.0);
            run(&mut k, 1.01, 0.5, &r, |_| 0.0);
            assert!(k.gain <= -24.0);
            let g = run(&mut k, 1.51, 2.0, &r, |_| -30.0);
            let back = g.iter().find(|x| x.1 > -8.0 - 3.2).unwrap().0 - 1.51;
            assert!(back < most, "game {game}: {back}");
        }
    }
    /// A new program that was taken for a steady tone, because nobody could hear it by itself. Then it turns out to be music.
    #[test]
    fn a_guess_is_put_right() {
        let mut m = Moment::default();
        for l in beat(-12.0, 1.5) {
            assert!(m.step(l, -20.0, false, false).is_none(), "nothing is known for sure yet");
        }
        assert!((m.loud() + 12.0).abs() < 2.0, "{}", m.loud());
        m.was_louder(8.0);
        let news = (0..5).find_map(|_| m.step(-20.0, -20.0, false, true));
        assert!(matches!(news, Some(News::Began(l)) if (l + 20.0).abs() < 1.0), "{news:?}");
    }
    /// The learner comes closer step by step within the first second, and the slider needs a moment for its way. Nothing lets go before that.
    #[test]
    fn it_does_not_let_go_while_the_learner_follows() {
        for talk in [true, false] {
            let mut m = Moment::default();
            hears(&mut m, -24.0, (0..500).map(|i| if talk && i % 30 < 6 { -50.0 } else { -22.0 }));
            let loud: Vec<Db> = beat(-8.0, 0.95)
                .into_iter()
                .enumerate()
                .map(|(i, l)| {
                    m.step(l, if i < 20 { -24.0 } else if i < 30 { -15.0 } else if i < 50 { -11.0 } else { -7.5 }, true, true);
                    m.loud()
                })
                .collect();
            assert!(loud[5..].iter().all(|l| *l > -11.0), "talk {talk}: {loud:.0?}");
        }
    }
    /// After a breath somebody laughs, 7 dB louder than they talk. That isn't pressed below the voice.
    #[test]
    fn a_laugh_is_not_swallowed() {
        let ha = |by: Db| (0..20).map(move |i| if i < 5 { -26.0 + by } else if i < 14 { -21.0 + by } else { -60.0 });
        let mut m = Moment::default();
        hears(&mut m, -24.0, (0..30).flat_map(|_| ha(0.0)));
        hears(&mut m, -24.0, vec![-120.0; 50]);
        assert!(m.talk());
        let (loud, _) = hears(&mut m, -24.0, (0..7).flat_map(|_| ha(7.0)));
        // 2 dB more than what is believed is allowed, and 7 dB further down the laugh is as loud as the voice.
        assert!(loud.iter().all(|l| *l < -24.0 + 2.0 + 5.0), "{loud:.0?}");
    }
    /// The first word after a pause begins nearly where the last one was. After a longer one it can be a song.
    #[test]
    fn a_pause_in_a_talk() {
        for (talk, pause, least, most) in [(true, 0.6, -15.0, -13.9), (true, 3.0, -19.1, -18.9), (false, 0.6, -19.1, -18.9)] {
            let r = Rules { cap: -14.0, base: -7.0, rest: -19.0, talk, ..R };
            let mut k = Knob::new(0.0, -7.0);
            run(&mut k, 0.01, 1.0, &r, |_| -20.0);
            run(&mut k, 1.01, pause, &r, |_| -120.0);
            assert!((least..most).contains(&k.gain), "talk {talk}, {pause} s: {}", k.gain);
        }
    }
}
