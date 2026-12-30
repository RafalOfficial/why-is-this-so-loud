//! The thread that watches the sound. It has real-time priority, sleeps while nothing plays and otherwise wakes up right after
//! each 10 ms step of Windows' sound engine. It is the only one that moves sliders while a program plays, and it never waits
//! for files, the registry or other threads.
use crate::{
    ear::Reach,
    hand::far_up,
    keep::{Own, SHUT, silenced},
    knob::{Knob, Moment, News, QUIET, Rules},
    learn::{Heard, Kind, Learner, SOFT_ENOUGH, Softer, Still},
    meter::{Meter, Weigh, from_db, lufs, to_db},
    record::{LAG, Tape},
    sys::{Mail, Output, Slider, now},
};
use base::{Db, settings::Songs};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        mpsc::SyncSender,
    },
};
use windows::{
    Win32::System::Threading::*,
    core::w,
};

/// A program's loudness is about this far below the average of its peaks. Used until a recording has shown the real distance.
const PEAKS_OVER: Db = 5.5;
/// The same for a steady tone. Nothing can be louder with such peaks.
const TONE: Db = 0.7;
/// Quieter than this at the meter counts as silence for the list of playing programs.
const SOUND: Db = -65.0;
/// A first sound is judged after so many ms, by the average of its peaks.
const FIRST: f64 = 25.0;
/// And it's worth telling when it's this far above where it belongs.
const TELL: Db = 8.0;
/// What plays may be this much louder than where it belongs for a moment, but not longer than about 50 ms. That's for as long as nobody knows
/// yet how loud it really is.
const GRACE: Db = 2.0;
/// The loudest music there is, in LUFS. In a silence every slider waits where this would be [`GRACE`] too loud at most.
const LOUDEST: Db = -5.0;

/// What the desk wants for one program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// `false` = the sliders are not ours: only look.
    pub on: bool,
    /// Not ours because the person wants this one left alone.
    pub alone: bool,
    pub kind: Kind,
    pub even: bool,
    pub guard: bool,
    pub soft: bool,
    /// The person's own plus or minus. A program that is too quiet to land with the others stands at 100 %, and there it counts as well.
    pub offset: Db,
    /// So far below all others it lands: Windows' own pings.
    pub under: Db,
    /// What is extremely loud by itself lands lower, but not by more than this, see [`Softer`]. 0 = switched off.
    pub softer: Db,
    /// How the parts of a song are held.
    pub songs: Songs,
    /// Songs are remembered until we end, and one that was heard before has its place at once. That only counts for "steady".
    pub known: bool,
    /// Peaks may be this far above that.
    pub room: Db,
    /// Lowered for a while, 0 or less.
    pub lower: Db,
    /// As it would be without us. Only the guard stays.
    pub plain: bool,
    /// What the person said in our panel. `None` = nothing, or somebody said something else since then.
    pub muted: Option<bool>,
    /// Somebody talks in this program.
    pub voice: bool,
    /// People talk to each other in it, whatever is lowered for that.
    pub calls: bool,
}

/// Does it look like the person's hand at first sight? The desk has the last word a moment later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    No,
    /// In a volume mixer.
    Mixer,
    /// In the program itself. In a call it's rather the voice program, when it goes down.
    Itself,
}

/// "Without me" may be this much louder than what the person has picked, so that one hears the difference and nobody gets hurt.
const WITHOUT_ME: Db = 10.0;
/// The most a program can be louder than the others by the person's own hand. When a limit takes everything far down, a slider could be pulled
/// up very far, and what the person has picked is still their limit: then a plus on top of that ends at 12 dB.
pub fn most_plus(r: &Reach) -> Db {
    24.0 - r.less().clamp(0.0, 12.0)
}
impl Plan {
    fn plus(&self, r: &Reach) -> Db {
        self.offset.min(most_plus(r))
    }
    /// Where it lands behind its slider at this output, in LUFS, with its plus or minus.
    pub fn land(&self, r: &Reach) -> Db {
        r.land() + self.plus(r) - self.under
    }
    /// It never lands above this, whatever its slider says. Evened out it's only the highest level, because a plus counts on top of the
    /// person's limit.
    pub fn top(&self, r: &Reach) -> Db {
        let own = match self {
            _ if self.alone => f32::INFINITY,
            _ if self.plain => r.limit() + WITHOUT_ME,
            _ if self.even => f32::INFINITY,
            _ => r.limit() + self.plus(r).max(0.0),
        };
        own.min(r.most())
    }
    /// Where the slider of a program this loud belongs, without the highest level.
    pub fn place(&self, level: Db, r: &Reach) -> Db {
        ((r.land() - self.under - level).min(0.0) + self.plus(r)).min(0.0)
    }
    /// The highest place for a hand.
    fn end(&self, level: Db, r: &Reach) -> Db {
        if self.even && !self.plain { (r.land() - self.under - level).min(0.0) + most_plus(r) } else { 0.0 }
    }
    /// In a longer silence the slider waits here: the loudest music there is may come next.
    pub fn rest(&self, r: &Reach) -> Db {
        if self.soft { self.aim(r) + GRACE - LOUDEST } else { f32::INFINITY }
    }
    /// Where what plays right now should land at most. When nothing is evened out, only the limits count.
    fn aim(&self, r: &Reach) -> Db {
        if self.even && !self.plain { self.land(r).min(self.top(r)) } else { self.top(r) }
    }
    /// Something loud has just been cut to this gain. A moment later it's lower still, and that is what people hear and what the list says.
    fn held(&self, raw: Db, gain: Db, r: &Reach) -> Db {
        if self.kind == Kind::Game { gain } else { gain.min(self.aim(r) + GRACE - raw) }
    }
    /// Where a program begins before anybody has heard it: low enough that even the loudest sound stays below the cap. `level` is how loud
    /// it was the last time.
    pub fn start(&self, level: Option<Db>, r: &Reach) -> Db {
        if self.alone {
            return (self.top(r) + self.room).min(0.0);
        }
        // A program nobody has heard yet is taken for a loud one.
        let l = level.unwrap_or(Kind::Other.guess());
        let known = if self.even { self.place(l, r) } else { 0.0 }.min(self.top(r) - l);
        let safe = if self.soft { r.land() + self.room.min(crate::desk::ROOM) } else { 0.0 };
        safe.min(self.rest(r)).min(known).min(0.0)
    }
}

pub enum Order {
    /// Forget everything without touching a slider: the desk begins again.
    Reset,
    Program { id: u32, plan: Plan, known: Option<Db>, live: Arc<Live> },
    /// `born`: Windows has just told us about it. Otherwise it was there before us, and may have been playing all along. `glide`: it was, when
    /// we began ourselves, so its slider goes down within a moment and not at once.
    Voice { id: String, program: u32, pid: u32, output: Arc<Output>, reach: Reach, slider: Arc<Slider>, playing: bool, born: bool, glide: bool },
    /// Where everything lands at this output from now on.
    Reach(String, Reach),
    /// Its volume was moved. This comes straight from Windows, because above a limit the sliders have to follow at once.
    Volume(String),
    Gone(String),
    Playing(String, bool),
    /// Somebody else moved the slider. Hands off for a moment. Then: whether it is muted now, and whose hand it looks like.
    Foreign(String, f32, bool, Hand),
    /// The person has put this program's sliders here. They stay for so many ms, whatever is learned. `None` = go on as always.
    Anchor(u32, Option<(Db, f64)>),
    /// The person has put this slider where it stands, and whatever comes next begins from there. `true`: what it goes back to at our end is
    /// another place, so the slider has to become ours.
    FromHere(String, bool),
    /// The person has put this program's slider here although everything is lowered for a moment, because they want to hear it. It stays
    /// exactly there until nothing is lowered any more.
    Place(u32, Db),
    /// Accept this gain until further notice (somebody ducks), or take over again.
    Hold(String, Option<Db>),
    Tape { program: u32, pid: u32, tape: Option<Tape> },
    Title { program: u32, known: Option<Db>, song: Option<u64> },
    Forget(u32),
    /// The volume of an output, as a factor, if Windows applies it before the recording of the output. 0 = can't be used. And
    /// whether spatial sound is on there.
    Level(String, f32, bool),
    OutputGone(String),
    Hush(bool),
    /// How much others go down while somebody talks. 0 = off.
    Voices(Db),
    Watch(bool),
    /// All sliders back to the person's own, then answer.
    GiveBack(SyncSender<usize>),
    /// The PC shuts down and we are back at the next start: leave everything as it is.
    Leave(SyncSender<usize>),
    Stop,
}
/// What the desk should know.
#[derive(Clone, Debug)]
pub enum Note {
    WantTape { program: u32, pid: u32 },
    /// It would have been this loud before its slider, and was kept at this gain.
    Blast { program: u32, raw: Db, kept: Db, first: bool },
    /// The slider hasn't moved for 5 s, so Windows has written it into the registry.
    Settled(String),
    Playing,
    /// Nothing plays any more.
    Rest,
    /// Something we had open doesn't answer any more.
    Broken,
    /// A program has this output for itself, past all sliders, or gave it back.
    Exclusive(String, bool),
}

/// Numbers for the view, written by this thread and read by anybody.
#[derive(Default)]
pub struct Live {
    heard: AtomicU32,
    pub known: AtomicBool,
    /// All there is right now is a whisper, and `heard` is how loud that is. It says nothing about the program.
    pub faint: AtomicBool,
    /// Where the slider belongs, without cuts.
    base: AtomicU32,
    /// Where it is.
    gain: AtomicU32,
    /// Loudness of this moment before the slider.
    raw: AtomicU32,
    /// How much it is lowered for a moment: hush, voices first, the sleep timer. 0 or less.
    lower: AtomicU32,
    /// How much lower it stands because it's extremely loud by itself. 0 or more.
    softer: AtomicU32,
    pub playing: AtomicBool,
    seconds: AtomicU32,
    pub calls: AtomicU64,
}
fn put(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Relaxed);
}
fn get(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Relaxed))
}
impl Live {
    pub fn heard(&self) -> Option<Db> {
        self.known.load(Relaxed).then(|| get(&self.heard))
    }
    pub fn base(&self) -> Db {
        get(&self.base)
    }
    pub fn gain(&self) -> Db {
        get(&self.gain)
    }
    pub fn raw(&self) -> Db {
        get(&self.raw)
    }
    pub fn lower(&self) -> Db {
        get(&self.lower)
    }
    pub fn softer(&self) -> Db {
        get(&self.softer)
    }
    pub fn seconds(&self) -> f32 {
        get(&self.seconds)
    }
}

struct Program {
    plan: Plan,
    learner: Learner,
    still: Still,
    softer: Softer,
    live: Arc<Live>,
    tape: Option<(u32, Tape)>,
    asked: f64,
    /// No recording before this time.
    not_before: f64,
    /// Until then nobody knows where the slider was when the recording was made.
    unsure: f64,
    /// When it last was muted or at 0 %. A recording has only silence then.
    unheard: f64,
    /// Where the person has just put it, and until when that counts.
    anchor: Option<(Db, f64)>,
    /// The person wants it here while everything is lowered.
    place: Option<Db>,
    meter: Meter,
    /// Peaks of the last 100 ms, for the estimate without a recording and as a check.
    powers: Vec<f32>,
    /// The highest point of the last second: nothing can be louder than its own peaks.
    tops: VecDeque<Db>,
    /// What the meter said in the last four tenths of a second.
    levels: [Db; 4],
    /// How far the loudness is below the average of the peaks.
    over: Db,
    /// The power of its peaks and of its loudness in the first two pieces of its own recording, and how many pieces there were, up to ten.
    first: (f64, f64, u32),
    /// Others play on the same output, and its own recording hasn't said anything yet. On a full PC that takes a second. Until then it's taken
    /// for a [`TONE`], because too quiet hurts nobody.
    waits: bool,
    /// It has learned something meanwhile, by its peaks.
    guessed: bool,
    /// How loud it is at this very moment.
    moment: Moment,
    piece_at: f64,
    /// A recording has delivered sound at this time.
    taped: f64,
    mute_for: f64,
    /// The loudest of its sessions in this step, and when that was.
    step: Db,
    stepped: f64,
    looked: f64,
    told: f64,
    /// In a call: something was cut then, the program was usually this loud, and it was its first sound. Whether that's worth a word is clear a moment later.
    maybe: Option<(f64, Db, bool)>,
    lower: Ramp,
    talk: Talk,
}

#[derive(Clone, Copy)]
struct First {
    since: f64,
    sum: f64,
    n: u32,
    /// How loud the program usually is, asked before this sound could teach us anything. `None` = nobody knows.
    usual: Option<Db>,
}

struct Voice {
    id: String,
    program: u32,
    pid: u32,
    out: usize,
    slider: Arc<Slider>,
    knob: Knob,
    playing: bool,
    /// When it stopped playing.
    since: f64,
    /// Until then its slider is on the way to a new place, although nothing plays.
    awake: f64,
    /// Slider positions and when they were set, for the recording that comes late.
    past: VecDeque<(f64, f32)>,
    set: Db,
    moved: f64,
    peak: Db,
    look: u32,
    hands_off: f64,
    hold: Option<Db>,
    /// A voice program has let go of it and may still be on the way up.
    let_go: bool,
    /// The person has put it here while everything is lowered, see [`Program::place`].
    placed: bool,
    /// The person wants it left alone from now on, so it goes up to its own place, and is here by now.
    leaving: Option<Db>,
    /// At this time the slider is written once more where it stands, so that it's one of ours. 0 = no need.
    mark: f64,
    muted: bool,
    /// Its stream runs and its own meter has shown nothing since then, although the output has sound that nobody else makes.
    hides: Option<f64>,
    /// It was cut before it was asked, because it had to be this loud at least.
    guess: Option<Db>,
    /// Seconds of sound so far, up to 1.
    proven: f32,
    /// Its first sound after a silence is being judged.
    first: Option<First>,
    quiet_since: f64,
    /// Nothing is told about it before this time: when we begin while it plays, turning it down is no catch.
    tells: f64,
    errors: u32,
}
/// A program that is left alone from now on comes up by this many dB a second.
const LEAVING: f32 = 6.0;
impl Voice {
    /// The slider is where the person had it, or where somebody has just put it.
    fn given_back(&mut self) {
        self.leaving = None;
        self.slider.give_back();
        let is = self.slider.now().map_or(1.0, |o| o.volume);
        self.set = to_db(is);
        self.knob.moved(self.set);
        self.past.push_back((now(), is));
        self.muted = false;
    }
    /// Its stream stopped. The next one can begin any moment, so the slider goes low now and not after the usual silence.
    fn stopped(&mut self, p: Option<&Program>, r: &Reach, t: f64) {
        let Some(p) = p.filter(|p| p.plan.on && p.plan.soft && p.plan.kind != Kind::Game) else { return };
        if self.hold.is_some() || self.slider.original().is_none_or(|o| silenced(o.volume)) {
            return;
        }
        let rest = p.plan.rest(r);
        let cap = p.cap(r).min(rest);
        self.knob.stopped(&Rules { base: cap, cap, guard: true, wary: true, rest, loud: f32::INFINITY, stays: false, game: false, talk: false, up: 0.0, down: 0.0, lower: 0.0 });
        if cap < self.set - 0.01 && self.slider.set(from_db(cap)) {
            self.set = cap;
            self.moved = t;
            self.past.push_back((t, from_db(cap)));
        }
    }
    /// Its sound gets past its slider.
    fn audible(&self) -> bool {
        !self.muted && self.set > SHUT
    }
    fn sleeps(&self, t: f64) -> bool {
        !self.playing && t - self.since > 400.0 && t > self.awake
    }
    /// Watches for a sound after at least half a second of silence. Gives its level once, a moment after it began, together with
    /// what was usual before.
    fn first_sound(&mut self, t: f64, peak: Option<Db>, usual: Option<Db>) -> Option<(Db, Option<Db>)> {
        let p = peak?;
        let power = 10f64.powf(p as f64 / 10.0);
        if let Some(f) = &mut self.first {
            f.sum += power;
            f.n += 1;
            if t - f.since >= FIRST {
                let level = 10.0 * (f.sum / f.n as f64).max(1e-12).log10();
                let usual = f.usual;
                self.first = None;
                self.quiet_since = f64::INFINITY;
                return Some((level as f32, usual));
            }
        } else if p < SOUND {
            self.quiet_since = self.quiet_since.min(t);
        } else if t - self.quiet_since > 500.0 {
            self.first = Some(First { since: t, sum: power, n: 1, usual });
        } else {
            self.quiet_since = f64::INFINITY;
        }
        None
    }
}

struct Out {
    dev: Arc<Output>,
    reach: Reach,
    tape: Option<Tape>,
    /// No new try before this time.
    retry: f64,
    factor: f32,
    /// The highest point of the last step, before the volume of the output. `None` = no news.
    peak: Option<Db>,
    /// How far the loudness of that step was below its highest point, and the loudness itself, before the volume of the output.
    crest: Option<Db>,
    loud: Option<Db>,
    ear: Weigh,
    last: f64,
    exclusive: bool,
    spatial: bool,
    /// Somebody plays there who isn't in our list, so until then nothing is guessed from what comes out.
    strangers: f64,
}

/// Where the slider was while a step of the recording was mixed. `past` has its places, each with its beginning. A change can fall
/// into this step or the next one, and then the higher place counts: 10 ms taken for too quiet do no harm, but the same taken for
/// 15 dB too loud would be believed.
fn slider_at(past: &VecDeque<(f64, f32)>, then: f64) -> f32 {
    let (from, to) = (then - 11.0, then + 6.0);
    let before = past.iter().rev().find(|x| x.0 <= from).or(past.front()).map_or(1.0, |x| x.1);
    past.iter().rev().take_while(|x| x.0 > from).filter(|x| x.0 <= to).fold(before, |g, x| g.max(x.1))
}

/// Does somebody really talk? Between words and syllables a voice falls away again and again. A fan, a hum or a song doesn't.
#[derive(Clone, Copy)]
struct Talk {
    /// The lowest level in each fifth of a second, for the last two seconds.
    lows: [Db; 10],
    at: f64,
}
impl Talk {
    fn new(t: f64) -> Talk {
        Talk { lows: [-90.0; 10], at: t }
    }
    /// One look at the level of a call program, before its slider.
    fn heard(&mut self, t: f64, peak: Db) -> bool {
        let steps = ((t - self.at) / 200.0).max(0.0) as usize;
        self.at += steps as f64 * 200.0;
        for i in (0..steps.min(self.lows.len())).rev() {
            self.lows.rotate_right(1);
            // Nobody looked because nothing played, or it's the one that begins now.
            self.lows[0] = if i > 0 { -90.0 } else { 0.0 };
        }
        self.lows[0] = self.lows[0].min(peak.max(-90.0));
        let floor = self.lows.iter().copied().fold(0.0, f32::min);
        peak > -48.0 && peak > floor + 12.0
    }
}

/// Goes to a value in a straight line.
#[derive(Clone, Copy, Default)]
struct Ramp {
    now: Db,
    speed: Db,
    to: Db,
}
impl Ramp {
    fn go(&mut self, to: Db, seconds: f32) {
        if to != self.to {
            self.to = to;
            self.speed = (to - self.now).abs() / seconds;
        }
    }
    fn step(&mut self, dt: f32) -> Db {
        let d = self.speed * dt;
        self.now = if self.to < self.now { (self.now - d).max(self.to) } else { (self.now + d).min(self.to) };
        self.now
    }
}

/// How the thread wakes up. The first is the normal one, the others are for measuring and for outputs that can't be recorded.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Beat {
    /// With each step of Windows' sound engine, by a recording of the output.
    Step,
    Timer(u64),
}

pub struct Guard {
    orders: Arc<Mail<Order>>,
    tell: Box<dyn Fn(Note) + Send>,
    programs: HashMap<u32, Program>,
    voices: Vec<Voice>,
    outs: Vec<Out>,
    beat: Beat,
    hush: Ramp,
    voices_first: Db,
    talk: Ramp,
    talked: f64,
    watch: bool,
    turn: u32,
    last: f64,
    timer: base::win::Tick,
    /// Questions to the sound service, for measuring.
    pub calls: Arc<AtomicU64>,
    resting: bool,
    /// Sessions that began to play before the desk had told us about them.
    early: Vec<(String, bool)>,
    /// Sessions that ended a moment ago, see [`PARK`].
    parked: Vec<Parked>,
    /// The songs we have heard since we began. They're nowhere else, and gone when we end.
    songs: HashMap<u64, Heard>,
}
struct Parked {
    id: String,
    program: u32,
    slider: Arc<Slider>,
    until: f64,
    /// Then Windows may have written it into the registry. 0 = looked after.
    noted: f64,
}
/// In a call only what is so much louder than that program usually is gets into the list, and with that to the counter and to the pet. A shout gets
/// to 17 dB at most, and what howls or is distorted begins at 24.
const NEWS_IN_A_CALL: Db = 20.0;
/// So long a silent program stays awake after something was decided about it. In ms.
const WAKE: f64 = 400.0;
/// Players give their stream back between two videos, and a new one is born with the slider the last one had. So the slider stays
/// low for a moment after a session has ended, and only then gets the person's own value back. A later one is caught by
/// Windows' word about a new session. Not longer, because nobody could give it back if we were killed meanwhile. In ms.
const PARK: f64 = 2000.0;

impl Guard {
    pub fn new(orders: Arc<Mail<Order>>, beat: Beat, calls: Arc<AtomicU64>, tell: Box<dyn Fn(Note) + Send>) -> Guard {
        Guard {
            orders,
            tell,
            programs: HashMap::new(),
            voices: vec![],
            outs: vec![],
            beat,
            hush: Ramp::default(),
            voices_first: 0.0,
            talk: Ramp::default(),
            talked: 0.0,
            watch: false,
            turn: 0,
            last: now(),
            timer: base::win::Tick::new(),
            calls,
            resting: true,
            early: vec![],
            parked: vec![],
            songs: HashMap::new(),
        }
    }
    /// Runs until `Order::Stop`.
    pub fn run(&mut self) {
        base::win::com();
        unsafe {
            let mut task = 0;
            if AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task).is_err() {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            }
        }
        loop {
            for o in self.orders.take() {
                if matches!(o, Order::Stop) {
                    return;
                }
                self.order(o);
            }
            let t = now();
            if self.voices.iter().all(|v| v.sleeps(t)) {
                self.rest(t);
                continue;
            }
            self.resting = false;
            self.wait(t);
            self.step(now());
        }
    }

    /// Nothing plays: close all recordings and sleep until somebody writes.
    fn rest(&mut self, t: f64) {
        if !self.resting {
            self.resting = true;
            for o in &mut self.outs {
                o.tape = None;
            }
            for p in self.programs.values_mut() {
                p.tape = None;
                p.asked = 0.0;
                if p.live.playing.swap(false, Relaxed) {
                    put(&p.live.raw, -120.0);
                }
            }
            (self.tell)(Note::Rest);
        }
        self.settle(t);
        let pending = self.voices.iter().filter(|v| v.moved > 0.0).map(|v| v.moved + 5500.0 - t).fold(f64::INFINITY, f64::min);
        let pending = self.parked.iter().map(|p| if p.noted > 0.0 { p.noted.min(p.until) - t } else { p.until - t }).fold(pending, f64::min);
        let ms = if pending.is_finite() { pending.max(10.0) as u32 } else { INFINITE };
        unsafe { WaitForSingleObject(self.orders.handle(), ms) };
        self.last = now();
    }
    fn settle(&mut self, t: f64) {
        for p in self.parked.iter_mut().filter(|p| p.noted > 0.0 && t >= p.noted) {
            p.noted = 0.0;
            (self.tell)(Note::Settled(p.id.clone()));
        }
        self.parked.retain(|p| {
            if t >= p.until {
                p.slider.give_back();
            }
            t < p.until
        });
        for v in self.voices.iter_mut().filter(|v| v.moved > 0.0 && t - v.moved > 5400.0) {
            v.moved = 0.0;
            (self.tell)(Note::Settled(v.id.clone()));
        }
    }

    /// Sleeps until the next step of the sound engine.
    fn wait(&mut self, t: f64) {
        let mut h = [self.orders.handle(); 16];
        let mut n = 1;
        let mut timer = None;
        for (i, o) in self.outs.iter_mut().enumerate() {
            if !self.voices.iter().any(|v| v.out == i && !v.sleeps(t)) {
                o.tape = None;
                continue;
            }
            if !self.voices.iter().any(|v| v.out == i && (v.playing || t - v.since <= 400.0)) {
                // Only sliders to move, nothing to hear.
                timer = Some(timer.map_or(10, |ms: u64| ms.min(10)));
                continue;
            }
            if self.beat == Beat::Step && o.tape.is_none() && t >= o.retry {
                match o.dev.record() {
                    Ok(x) => {
                        o.tape = Some(x);
                        if std::mem::take(&mut o.exclusive) {
                            (self.tell)(Note::Exclusive(o.dev.id.clone(), false));
                        }
                    }
                    Err(e) => {
                        o.retry = t + 5000.0;
                        if e.code() == windows::Win32::Media::Audio::AUDCLNT_E_DEVICE_IN_USE {
                            if !std::mem::replace(&mut o.exclusive, true) {
                                (self.tell)(Note::Exclusive(o.dev.id.clone(), true));
                            }
                        } else {
                            base::say!("loud", "this output can't be listened to, asking its meters instead: {e}");
                        }
                    }
                }
                o.last = t;
            }
            match &o.tape {
                // It should have been here long ago.
                Some(_) if t - o.last > 200.0 => {
                    o.tape = None;
                    o.retry = t + 5000.0;
                    timer = Some(5);
                }
                Some(x) if n < h.len() - 1 => {
                    h[n] = x.ready();
                    n += 1;
                    // Between two sounds the recording can stand still.
                    timer = timer.or(Some(25));
                }
                _ => timer = Some(5),
            }
        }
        let ms = match self.beat {
            Beat::Timer(ms) => ms,
            Beat::Step => timer.unwrap_or(25),
        };
        self.timer.arm(std::time::Duration::from_millis(ms));
        h[n] = self.timer.handle();
        unsafe { WaitForMultipleObjects(&h[..n + 1], false, 200) };
    }

    fn step(&mut self, t: f64) {
        let dt = ((t - self.last) / 1000.0).clamp(0.0, 0.5) as f32;
        self.last = t;
        self.turn = self.turn.wrapping_add(1);
        let slow = self.turn % 8 == 0;
        let playing: Vec<usize> = (0..self.outs.len()).map(|i| self.voices.iter().filter(|v| v.out == i && v.playing).count()).collect();
        for (o, playing) in self.outs.iter_mut().zip(&playing) {
            // A recording says nothing while nothing plays. That's no reason to do without it when the next song begins.
            if *playing == 0 {
                o.last = t;
            }
            (o.peak, o.crest, o.loud) = (None, None, None);
            let Some(x) = &o.tape else { continue };
            let (mut top, mut sum, mut n) = (-1.0f32, 0f64, 0usize);
            let ear = &mut o.ear;
            let ok = x.read(|s, k, _| {
                top = top.max(s.map_or(0.0, |s| s.iter().fold(0f32, |m, v| m.max(v.abs()))));
                sum += s.map_or(0.0, |s| s.chunks_exact(2).map(|c| ear.push([c[0], c[1]])).sum::<f64>());
                n += k;
            });
            ear.tidy();
            if top > 1e-5 && n > 0 {
                let l = lufs(sum / n as f64);
                (o.crest, o.loud) = (Some(to_db(top) - l), (o.factor > 0.0).then(|| l - to_db(o.factor)));
            }
            if ok.is_err() {
                o.tape = None;
                o.retry = t + 500.0;
            } else if top >= 0.0 {
                o.last = t;
                if o.factor > 0.0 {
                    o.peak = Some(to_db(top / o.factor));
                }
            }
        }
        for (id, p) in &mut self.programs {
            let others = self.voices.iter().any(|v| v.program == *id && v.playing && playing[v.out] > 1 && self.outs[v.out].tape.is_some());
            let waits = others && p.first.2 < 2 && t >= p.not_before && p.plan.on && p.plan.guard;
            if std::mem::replace(&mut p.waits, waits) && !waits {
                p.moment.was_louder(p.below() - TONE);
            }
        }
        // What was heard in the last step counts now, for each program once.
        for p in self.programs.values_mut().filter(|p| p.stepped > 0.0) {
            let l = if t - p.stepped < 60.0 { p.step } else { -120.0 };
            if t - std::mem::replace(&mut p.looked, t) > 300.0 {
                p.moment.slept();
            }
            let known = p.learner.level();
            // While others play it's only an estimate how loud each of them is, and a new one learns that quickly by its own recording.
            let new = (1..10).contains(&p.first.2) && p.learner.seconds < 3.0;
            match p.moment.step(l, known, p.learner.young() > 1.0, !p.waits).filter(|_| p.plan.kind != Kind::Game && !(p.guessed || new)) {
                Some(News::Began(l)) if p.moment.far() || p.moment.full() => p.learner.believe(l, p.moment.full()),
                Some(News::Ended(l)) => p.learner.ends(l),
                Some(News::Again) => p.learner.again(),
                _ => {}
            }
        }
        let hush = self.hush.step(dt);
        let talk = self.talk.step(dt);
        let mut talking = false;

        // The lowest cap on each output: below it nobody has to be asked.
        let lowest: Vec<Db> = (0..self.outs.len())
            .map(|i| self.voices.iter().filter(|v| v.out == i && !v.sleeps(t)).filter_map(|v| self.programs.get(&v.program)).filter(|p| p.plan.on && p.plan.guard).map(|p| p.cap(&self.outs[i].reach)).fold(0.0, f32::min))
            .collect();

        // With spatial sound on, some games show nothing on their own meter. What the output has on top of all others is theirs.
        let others: Vec<Db> = (0..self.outs.len())
            .map(|i| {
                let all = self.voices.iter().filter(|v| self.outs[i].spatial && v.out == i && v.playing && v.hides.is_none());
                to_db(all.map(|v| from_db(v.peak + v.set).powi(2)).sum::<f32>().sqrt())
            })
            .collect();

        let mut over = vec![];
        for (id, p) in &mut self.programs {
            p.lower.step(dt);
            if p.anchor.is_some_and(|a| t > a.1) {
                over.push(*id);
            }
        }
        over.into_iter().for_each(|id| self.no_anchor(id, t));
        self.cut_at_once(t);
        for v in &mut self.voices {
            if v.sleeps(t) {
                continue;
            }
            let Some(p) = self.programs.get_mut(&v.program) else { continue };
            let Some(reach) = self.outs.get(v.out).map(|o| o.reach) else { continue };
            let mix = self.outs[v.out].peak;
            // Silence in the mix means silence in the program only as far as its slider lets it through. A program that is muted
            // or at 0 % may be playing at full level, and its loudness has to be right when somebody brings it back.
            // A slider can be so low that this says nothing any more, but nothing at all is nothing.
            let (set, open) = (if v.muted { -120.0 } else { v.set }, v.audible());
            let silent = |m: Db| m < QUIET + set || m < -119.0 && open;
            v.look += 1;
            // Alone on its output, and its slider hasn't just moved: then the recording says how loud it is, and nobody has to be asked.
            let told = self.outs[v.out].loud.filter(|_| playing[v.out] == 1 && t - v.moved > 45.0 && v.audible()).map(|l| l - v.set);
            let ask = match mix {
                _ if !v.playing => false,
                // The recording of the output says that everything is quiet or below every cap.
                Some(m) if silent(m) => false,
                Some(m) => {
                    // Without a recording the meter alone says how loud it is, and that needs every step.
                    let only = p.plan.on && (p.tape.is_none() || t - p.taped > 400.0);
                    let half = self.turn % 2 == 0 && (only || self.watch || v.peak < SOUND);
                    told.is_none() && p.plan.on && p.plan.guard || m > lowest[v.out] - 0.5 || v.knob.alert() || slow || v.first.is_some() || half || only && v.audible()
                }
                None => true,
            };
            let mut peak = None;
            if ask {
                self.calls.fetch_add(1, Relaxed);
                match v.slider.peak() {
                    Ok(x) => {
                        let hidden = mix.filter(|m| x == 0.0 && v.playing && self.outs[v.out].spatial && p.plan.kind == Kind::Game && !v.muted && *m > others[v.out].max(SOUND) + 6.0);
                        if x > 0.0 {
                            v.hides = None;
                        } else if hidden.is_some() {
                            v.hides.get_or_insert(t);
                        }
                        let x = hidden.filter(|_| v.hides.is_some_and(|h| t - h > 1000.0)).map_or(x, |m| from_db(m - v.set));
                        v.peak = to_db(x);
                        peak = Some(v.peak);
                        if v.guess.take().is_some_and(|g| v.peak < g - 6.0) {
                            self.outs[v.out].strangers = t + 600_000.0;
                        }
                        v.errors = 0;
                        p.powers.push(x);
                        if let Some(top) = p.tops.front_mut() {
                            *top = top.max(v.peak);
                        }
                    }
                    Err(_) => v.errors += 1,
                }
            } else if !v.playing || mix.is_some_and(silent) {
                v.peak = -120.0;
                peak = Some(-120.0);
                if v.playing {
                    p.powers.push(0.0);
                }
            }
            if p.plan.voice && v.playing && peak.is_some_and(|x| p.talk.heard(t, x)) {
                talking = true;
            }
            if let Some(gain) = &mut v.leaving {
                // Slowly, so that one can react. It can be 15 dB louder there. After a moment without processor time it doesn't hurry either.
                let own = v.slider.noted().map_or(0.0, |o| to_db(o.volume));
                *gain += LEAVING * dt.min(0.05);
                let gain = *gain;
                if gain >= own || !v.playing {
                    v.given_back();
                } else if gain - v.set > 0.2 && v.slider.set(from_db(gain)) {
                    v.set = gain;
                    v.past.push_back((t, from_db(gain)));
                }
                put(&p.live.gain, v.set);
                put(&p.live.base, v.set);
                continue;
            }
            if !p.plan.on || !v.slider.allowed() {
                if slow && (self.watch || self.turn % 128 == 0) {
                    let own = v.slider.now().map_or(0.0, |o| to_db(o.volume));
                    put(&p.live.gain, own);
                    put(&p.live.base, own);
                }
                continue;
            }
            // The first change also puts the person's own value away.
            let Some(own) = v.slider.original() else { continue };
            if silenced(own.volume) {
                put(&p.live.gain, -120.0);
                put(&p.live.base, -120.0);
                continue;
            }
            let own = to_db(own.volume);
            if let Some(m) = p.plan.muted.filter(|m| *m != v.muted) {
                v.muted = m;
                v.slider.mute(m);
            }
            if let Some((level, usual)) = v.first_sound(t, peak, p.learner.heard()) {
                // Loud from its first moment. Our slider was low already, so the guard may have had nothing to do.
                let raw = level - p.over;
                // How far a limit takes everything down doesn't make a normal sound a loud one.
                if raw + own > p.plan.land(&reach) + reach.less() + TELL && usual.is_none_or(|u| raw > u + TELL) && t - p.told > 1000.0 && t > v.tells {
                    if p.plan.calls {
                        p.maybe.get_or_insert((t, p.learner.level(), true));
                    } else {
                        p.told = t;
                        (self.tell)(Note::Blast { program: v.program, raw, kept: p.plan.held(raw, v.set, &reach), first: true });
                    }
                }
                if p.plan.even && !p.plan.plain && p.anchor.is_none() && p.learner.begins(raw) {
                    v.knob.sink(p.base(own, &reach));
                }
            }
            // How loud it is in this step. The recording of the output says how far below its peak, and the meter is before the slider.
            let below = if p.waits { TONE } else { self.outs[v.out].crest.unwrap_or(p.over) };
            if let Some(l) = peak.map(|x| x - below).or(told) {
                if p.stepped != t || l > p.step {
                    (p.stepped, p.step) = (t, l);
                }
            }
            let base = p.base(own, &reach);
            let (up, down) = p.learner.speed();
            let up = if p.plan.alone { LEAVING } else { up };
            let lower = hush + p.lower.now + if p.plan.voice { 0.0 } else { talk };
            if v.peak > SOUND && v.proven < 1.0 {
                v.proven += dt;
            }
            // Games are only held low until their very first sound, or the next steps would fade in after every silence.
            // While the person has it in the hand, it stays there also in silence.
            let wary = p.plan.soft && (p.plan.kind != Kind::Game || v.proven < 1.0) && p.anchor.is_none() && p.place.is_none();
            if self.hush.to + p.lower.to + if p.plan.voice { 0.0 } else { self.talk.to } > -0.5 {
                p.place = None;
            }
            // It stays where it is, whatever is taken off. But the limits count for it, too.
            let most = (p.plan.top(&reach) - p.learner.level()).min(p.plan.end(p.learner.level(), &reach));
            let base = p.place.map_or(base, |at| at.min(most) - lower);
            if p.place.is_some() {
                v.placed = true;
                v.knob.put(v.knob.gain, lower);
            } else if std::mem::take(&mut v.placed) {
                // Over, and its own place counts at once. On a slow way there it would be at 100 % for a moment.
                v.knob.put(v.knob.gain, v.knob.gain - base);
            }
            // Something that is no part of a song we know. It isn't a loud word of it either, so nothing stays down when it's over.
            let mut stranger = false;
            let loud = if !p.plan.guard || p.anchor.is_some() || p.place.is_some() {
                f32::INFINITY
            } else {
                let now = p.moment.short();
                stranger = p.plan.known && p.learner.is_stranger(now);
                if stranger { p.plan.aim(&reach) + GRACE - now } else { p.plan.aim(&reach) + p.grace() - if p.plan.kind == Kind::Game { p.moment.long() } else { p.moment.loud() } }
            };
            let r = Rules { base, cap: p.cap_for(own, &reach), guard: p.plan.guard, wary, rest: p.plan.rest(&reach), loud, stays: p.plan.kind != Kind::Game && !stranger && p.moment.stays(), game: p.plan.kind == Kind::Game, talk: p.moment.talk(), up, down, lower };
            // A little later than the desk, which may find out that it was the person after all.
            if v.let_go && t > v.hands_off + 250.0 {
                // It stands still now, where the voice program has put it. When that was too low, it comes up from there without a jump.
                v.let_go = false;
                if v.knob.glide() > v.set + 1.0 {
                    v.knob.moved(v.set);
                    v.knob.fade(t / 1000.0, r.base, 0.3);
                }
            }
            let cut = v.knob.step(t / 1000.0, peak, &r);
            if let Some(c) = cut {
                // A drum isn't worth a line in the list.
                // The first chorus after a quiet verse isn't either, so a music player needs more.
                let much = if p.plan.kind == Kind::Music { 10.0 } else { 6.0 };
                if c.over > much && t - p.told > 1000.0 && t > v.tells {
                    let raw = c.peak - p.over;
                    if p.plan.calls {
                        p.maybe.get_or_insert((t, p.learner.level(), c.first));
                    } else {
                        p.told = t;
                        (self.tell)(Note::Blast { program: v.program, raw, kept: p.plan.held(raw, v.knob.gain, &reach), first: c.first });
                    }
                }
            }
            // Friends laugh and shout. That's held like everything else, but it's no news. When something howls, or somebody plays a clip into the call
            // that is far louder than any voice, it is. By a peak alone nobody can tell, so what counts is how loud it gets within its first moments.
            if let Some((since, usual, first)) = p.maybe {
                let raw = p.moment.now();
                if raw > usual + NEWS_IN_A_CALL {
                    (p.maybe, p.told) = (None, t);
                    (self.tell)(Note::Blast { program: v.program, raw, kept: p.plan.held(raw, v.knob.gain, &reach), first });
                } else if t - since > 1500.0 {
                    p.maybe = None;
                }
            }
            // While it's held, its place is the voice program's business, and only a cut goes below that.
            let gain = if v.hold.is_some() { v.knob.gain.min(v.set) } else { v.knob.gain };
            let off = (gain - v.set).abs();
            // Small steps are saved up, except when it's the end of a way.
            let mark = v.mark > 0.0 && t > v.mark;
            if (mark || off > 0.2 || off > 0.01 && !v.knob.alert() && (gain - r.base - lower).abs() < 0.01) && (t > v.hands_off && !v.let_go || gain < v.set) {
                v.mark = 0.0;
                v.slider.set(from_db(gain));
                self.calls.fetch_add(1, Relaxed);
                v.set = gain;
                v.moved = t;
                v.past.push_back((t, from_db(gain)));
                while v.past.len() > 400 {
                    v.past.pop_front();
                }
            }
            put(&p.live.gain, gain);
            put(&p.live.softer, if p.plan.even && !p.plan.plain { p.softer(&reach) } else { 0.0 });
            put(&p.live.base, base + lower);
            put(&p.live.lower, lower);
            v.slider.placed(base);
        }
        for v in self.voices.iter_mut().filter(|v| v.errors >= 50) {
            base::say!("loud", "a session doesn't answer any more ({})", v.pid);
            v.errors = 0;
            v.playing = false;
            v.since = t;
            (self.tell)(Note::Broken);
        }

        // Voices first: 150 ms down, wait 400 ms, 800 ms up.
        if talking {
            self.talked = t;
        }
        if self.voices_first > 0.0 && t - self.talked < 400.0 && self.talked > 0.0 {
            self.talk.go(-self.voices_first, 0.15);
        } else {
            self.talk.go(0.0, 0.8);
        }
        self.listen(t);
        if slow {
            self.settle(t);
        }
    }

    /// When only one program plays on an output and it is suddenly too loud there, it must be this one. So its slider goes down
    /// before anybody is asked: with a full processor every question can take another 10 ms. It's asked right after. If somebody
    /// else made the noise, a sound of our own for example, the slider is back before the next step, and that noise is far louder.
    fn cut_at_once(&mut self, t: f64) {
        for (i, o) in self.outs.iter().enumerate() {
            let Some(mix) = o.peak.filter(|_| t > o.strangers) else { continue };
            let mut playing = self.voices.iter_mut().filter(|v| v.out == i && v.playing);
            let (Some(v), None) = (playing.next(), playing.next()) else { continue };
            let Some(p) = self.programs.get(&v.program).filter(|p| p.plan.on && p.plan.guard && p.plan.even && !p.plan.plain) else { continue };
            let gain = p.cap(&o.reach) - (mix - v.set);
            if gain > v.set - 1.0 || !v.audible() || v.hold.is_some() || t <= v.hands_off || v.slider.noted().is_none() {
                continue;
            }
            self.calls.fetch_add(1, Relaxed);
            if v.slider.set(from_db(gain)) {
                v.guess = Some(mix - v.set);
                v.set = gain;
                v.moved = t;
                v.past.push_back((t, from_db(gain)));
            }
        }
    }

    /// The loudness of each program, every 100 ms: from its recording, or by its peaks.
    fn listen(&mut self, t: f64) {
        for (id, p) in &mut self.programs {
            let mut pieces = vec![];
            let main = self.voices.iter().filter(|v| v.program == *id && v.playing).max_by(|a, b| a.peak.total_cmp(&b.peak));
            let held = main.is_some_and(|v| v.hold.is_some());
            // What makes dB at the ear of LUFS, with Windows where the limit is reckoned from.
            let zero = main.map_or(crate::ear::FULL, |v| self.outs[v.out].reach.ear.at_zero(self.outs[v.out].reach.limit.1));
            if let Some((pid, x)) = &p.tape {
                let past = self.voices.iter().filter(|v| v.program == *id && v.pid == *pid).max_by(|a, b| a.peak.total_cmp(&b.peak)).map(|v| &v.past);
                let (meter, mut heard) = (&mut p.meter, false);
                let ok = x.read(|s, n, at| {
                    // The recording comes behind the slider, so undo the slider that was active then.
                    let g = past.map_or(1.0, |p| slider_at(p, at - LAG));
                    let undo = 1.0 / g.max(1e-5);
                    match s {
                        Some(s) => {
                            for c in s.chunks_exact(2) {
                                heard |= c[0] != 0.0;
                                pieces.extend(meter.push([c[0] * undo, c[1] * undo]));
                            }
                        }
                        None => (0..n).for_each(|_| pieces.extend(meter.push([0.0; 2]))),
                    }
                });
                if heard {
                    p.taped = t;
                }
                let wrong = main.is_none_or(|v| v.pid != *pid);
                if ok.is_err() || wrong && t - p.taped > 1000.0 {
                    p.tape = None;
                    p.asked = 0.0;
                }
                if t < p.unsure {
                    pieces.clear();
                    // The piece that is under way has sound from that moment in it, too.
                    p.meter = Meter::default();
                }
            }
            let taped = p.tape.is_some() && t - p.taped < 400.0;
            let audible = main.is_some_and(|v| v.audible());
            if !audible {
                p.unheard = t;
            }
            if t - p.piece_at >= 100.0 {
                p.piece_at = if t - p.piece_at > 200.0 { t } else { p.piece_at + 100.0 };
                let sum: f64 = p.powers.iter().map(|x| (*x as f64).powi(2)).sum();
                let level = if p.powers.is_empty() { -120.0 } else { (10.0 * (sum / p.powers.len() as f64).max(1e-12).log10()) as f32 };
                p.powers.clear();
                p.levels.rotate_right(1);
                p.levels[0] = level;
                p.tops.push_front(-120.0);
                p.tops.truncate(12);
                let guess = level - p.over;
                put(&p.live.raw, guess);
                let playing = main.is_some() && level > SOUND;
                if playing != p.live.playing.load(Relaxed) && (playing || p.mute_for > 1000.0) {
                    p.live.playing.store(playing, Relaxed);
                    (self.tell)(Note::Playing);
                }
                p.mute_for = if level > SOUND { 0.0 } else { p.mute_for + 100.0 };
                if p.mute_for > 5000.0 {
                    p.tape = None;
                    p.asked = 0.0;
                }
                if !taped {
                    // What is known about it is better than a guess by its peaks.
                    if !held && !(p.waits && p.learner.seconds > 5.0) {
                        p.guessed |= p.waits;
                        p.piece(if main.is_some() && level > SOUND { guess } else { -120.0 }, zero);
                    }
                    if p.tape.is_some() {
                        if !audible && t - p.taped.max(p.asked) > 5000.0 {
                            p.tape = None;
                            p.asked = 0.0;
                        } else if p.mute_for == 0.0 && t - p.taped.max(p.asked).max(p.unheard) > 3000.0 {
                            // The meter moves and the recording stays silent: it can't be recorded.
                            p.tape = None;
                            p.not_before = t + 600_000.0;
                        }
                    } else if let Some(v) = main.filter(|v| v.pid != 0 && level > SOUND) {
                        if audible && t >= p.not_before && t - p.asked > 5000.0 && p.plan.on {
                            p.asked = t;
                            (self.tell)(Note::WantTape { program: *id, pid: v.pid });
                        }
                    }
                }
            }
            if taped && !held {
                let top = p.tops.iter().copied().fold(-120.0, f32::max);
                for l in pieces {
                    // A sound can't be louder than its own peaks. If it is, the recording has another program in it. And the meter
                    // reads before the slider: when it says much less, the slider was somewhere else than we thought.
                    let meter = p.levels.iter().copied().fold(-120.0, f32::max) - p.over + 6.0;
                    let l = l.min(top + 3.0).min(meter);
                    if l > -50.0 && top > -60.0 {
                        let far = (top - l).clamp(0.0, 14.0) - 3.0;
                        p.over += (far.max(0.0) - p.over) * 0.02;
                        p.compare(l);
                        if std::mem::take(&mut p.guessed) && p.learner.seconds < 5.0 {
                            // Now it can be heard, and that begins anew.
                            p.learner = Learner::new(p.plan.kind, None);
                        }
                    }
                    p.piece(l, zero);
                }
            }
            if let (Some(h), faint) = p.learner.now() {
                put(&p.live.heard, h);
                p.live.known.store(true, Relaxed);
                p.live.faint.store(faint, Relaxed);
            }
            put(&p.live.seconds, p.learner.seconds);
        }
    }

    /// A new voice starts where it belongs. When it was playing before we began, it goes there within a moment. Music that moves to headphones
    /// that have just come is something else: there it has only just begun, and it may be far too loud.
    fn settle_in(&mut self, t: f64, glide: bool) {
        let Some(v) = self.voices.last_mut() else { return };
        let Some(p) = self.programs.get_mut(&v.program).filter(|p| p.plan.on) else { return };
        let Some(own) = v.slider.original() else { return };
        let base = p.base(to_db(own.volume), &self.outs[v.out].reach);
        if v.playing && p.plan.alone && base > v.set {
            // At its own speed.
        } else if v.playing && (glide || base > v.set) {
            v.knob.fade(t / 1000.0, base, 0.2);
        } else {
            v.knob = Knob::new(t / 1000.0, base);
        }
    }

    /// The slider needn't stay where somebody has put it any more. Its own place counts again, and it gets there quickly: a game that has
    /// set itself to 100 % would take half a minute at its usual speed.
    fn no_anchor(&mut self, id: u32, t: f64) {
        let Some(p) = self.programs.get_mut(&id) else { return };
        let was = p.anchor.take().is_some();
        p.still = Still::default();
        for v in self.voices.iter_mut().filter(|v| v.program == id) {
            v.awake = t + WAKE;
            if let Some(own) = v.slider.noted().filter(|_| was && p.plan.on) {
                let base = p.base(to_db(own.volume), &self.outs[v.out].reach);
                v.knob.fade(t / 1000.0, base, 0.1);
            }
        }
    }
    /// Everything lands somewhere else at this output from now on. Down it goes at once: Windows' volume may have been turned up, and that is
    /// heard already. Up it takes a moment, and a program that is left alone goes at its own speed.
    fn reach(&mut self, i: usize, new: Reach, t: f64) {
        let old = std::mem::replace(&mut self.outs[i].reach, new);
        if old == new {
            return;
        }
        let by = new.land() - old.land();
        let mut done: Vec<u32> = vec![];
        for v in self.voices.iter_mut().filter(|v| v.out == i) {
            let Some(p) = self.programs.get_mut(&v.program).filter(|p| p.plan.on) else { continue };
            let Some(own) = v.slider.original().filter(|o| !silenced(o.volume)) else { continue };
            v.awake = t + WAKE;
            let own = to_db(own.volume);
            let was = p.base(own, &old);
            if !done.contains(&v.program) {
                done.push(v.program);
                // Where the person has just put it was meant beside all the others.
                if p.plan.even && let Some(a) = &mut p.anchor {
                    a.0 = (a.0 + by).min(0.0);
                }
                p.place = p.place.map(|at| (at + by).min(0.0));
            }
            let base = p.base(own, &new);
            if base < was {
                v.knob.drop_by(was - base);
            } else if base > was && !p.plan.alone {
                v.knob.fade(t / 1000.0, base, 0.15);
            }
        }
    }
    fn order(&mut self, o: Order) {
        let t = now();
        match o {
            Order::Reset => {
                self.voices.clear();
                self.programs.clear();
                self.outs.clear();
                self.early.clear();
            }
            Order::Program { id, plan, known, live } => match self.programs.get_mut(&id) {
                Some(p) => {
                    self.voices.iter_mut().filter(|v| v.program == id).for_each(|v| v.awake = t + WAKE);
                    let of = |p: &Plan| (p.plain, p.on, p.alone, p.even, p.offset, p.under, p.softer);
                    let fast = of(&p.plan) != of(&plan);
                    if p.plan.kind != plan.kind {
                        p.learner = Learner::new(plan.kind, p.learner.heard());
                    }
                    p.plan = plan;
                    p.lower.go(plan.lower, 0.3);
                    if !plan.on {
                        for x in self.parked.iter().filter(|x| x.program == id) {
                            x.slider.give_back();
                        }
                        self.parked.retain(|x| x.program != id);
                    }
                    if fast {
                        for v in self.voices.iter_mut().filter(|v| v.program == id) {
                            if let Some(own) = p.plan.on.then(|| v.slider.original()).flatten() {
                                v.leaving = None;
                                let base = p.base(to_db(own.volume), &self.outs[v.out].reach);
                                if !p.plan.alone || base < v.set {
                                    v.knob.fade(t / 1000.0, base, 0.15);
                                }
                            } else if p.plan.alone && v.audible() && v.hold.is_none() && v.slider.noted().is_some() {
                                v.leaving = Some(v.set);
                            } else {
                                v.given_back();
                            }
                        }
                    }
                }
                None => {
                    let (learner, softer) = (Learner::new(plan.kind, known), Softer::new(known));
                    self.programs.insert(
                        id,
                        Program {
                            plan,
                            learner,
                            still: Still::default(),
                            softer,
                            live,
                            tape: None,
                            asked: 0.0,
                            not_before: 0.0,
                            unsure: 0.0,
                            unheard: 0.0,
                            anchor: None,
                            place: None,
                            meter: Meter::default(),
                            powers: vec![],
                            tops: VecDeque::from([-120.0]),
                            levels: [-120.0; 4],
                            over: PEAKS_OVER,
                            first: (0.0, 0.0, 0),
                            waits: false,
                            guessed: false,
                            moment: Moment::default(),
                            step: -120.0,
                            stepped: 0.0,
                            looked: t,
                            piece_at: t,
                            taped: 0.0,
                            mute_for: 9999.0,
                            told: 0.0,
                            maybe: None,
                            talk: Talk::new(t),
                            lower: Ramp { now: plan.lower, speed: 0.0, to: plan.lower },
                        },
                    );
                }
            },
            Order::Reach(id, reach) => {
                if let Some(i) = self.outs.iter().position(|o| o.dev.id == id) {
                    self.reach(i, reach, t);
                }
            }
            Order::Volume(id) => {
                let Some(i) = self.outs.iter().position(|o| o.dev.id == id) else { return };
                let o = &mut self.outs[i];
                let Ok((v, db, muted)) = o.dev.volume() else { return };
                let (ear, hardware) = (o.reach.ear, o.dev.hardware);
                // What was recorded a moment ago still had the old volume, so nothing is guessed from it.
                o.strangers = o.strangers.max(t + 60.0);
                o.factor = if muted { 0.0 } else if hardware { 1.0 } else { Some(from_db(db)).filter(|f| *f >= 1e-5).unwrap_or(0.0) };
                let new = o.reach.stands(if ear.curve { ear.down(v) } else { db });
                self.reach(i, new, t);
            }
            Order::Voice { id, program, pid, output, reach, slider, playing, born, glide } => {
                let out = match self.outs.iter().position(|o| o.dev.id == output.id) {
                    Some(i) => i,
                    None => {
                        self.outs.push(Out { dev: output, reach, tape: None, retry: 0.0, factor: 1.0, peak: None, crest: None, loud: None, ear: Weigh::default(), last: t, exclusive: false, spatial: false, strangers: 0.0 });
                        self.outs.len() - 1
                    }
                };
                let is = slider.now().unwrap_or(Own { volume: 1.0, mute: false });
                let set = to_db(is.volume);
                self.voices.retain(|v| v.id != id);
                // It lives again, or a new one has its number: the new handle goes on with the same notes.
                self.parked.retain(|p| {
                    if p.id == id {
                        p.slider.hand_over();
                    }
                    p.id != id
                });
                let playing = self.early.iter().rev().find(|e| e.0 == id).map_or(playing, |e| e.1);
                self.early.retain(|e| e.0 != id);
                self.voices.push(Voice {
                    id,
                    program,
                    pid,
                    out,
                    knob: Knob::new(t / 1000.0, set),
                    playing,
                    since: t,
                    awake: 0.0,
                    past: VecDeque::from([(t, from_db(set))]),
                    set,
                    moved: 0.0,
                    peak: -120.0,
                    look: 0,
                    hands_off: 0.0,
                    hold: None,
                    let_go: false,
                    placed: false,
                    leaving: None,
                    mark: 0.0,
                    muted: is.mute,
                    hides: None,
                    guess: None,
                    proven: 0.0,
                    first: None,
                    quiet_since: if born { 0.0 } else if playing { f64::INFINITY } else { t },
                    tells: if born || !playing { 0.0 } else { t + 2000.0 },
                    errors: 0,
                    slider,
                });
                self.settle_in(t, glide);
            }
            Order::Gone(id) => {
                while let Some(i) = self.voices.iter().position(|v| v.id == id) {
                    let v = self.voices.remove(i);
                    let safe = self.programs.get(&v.program).filter(|p| p.plan.on && p.plan.soft).map(|p| p.cap(&self.outs[v.out].reach));
                    // The old handle still reaches it, and what we set counts for the next session of the program.
                    if safe.is_some_and(|safe| v.slider.set(from_db(v.set.min(safe)))) {
                        self.parked.push(Parked { id: v.id, program: v.program, slider: v.slider, until: t + PARK, noted: t + 5500.0 });
                    } else {
                        v.slider.give_back();
                    }
                }
            }
            Order::Playing(id, on) => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == id) {
                    v.playing = on;
                    v.since = t;
                    if !on && v.leaving.is_some() {
                        v.given_back();
                    } else if !on {
                        v.stopped(self.programs.get(&v.program), &self.outs[v.out].reach, t);
                    }
                } else {
                    self.early.push((id, on));
                    if self.early.len() > 32 {
                        self.early.remove(0);
                    }
                }
            }
            Order::Place(id, at) => {
                self.voices.iter_mut().filter(|v| v.program == id).for_each(|v| v.awake = t + WAKE);
                if let Some(p) = self.programs.get_mut(&id) {
                    (p.anchor, p.place) = (None, Some(at));
                }
            }
            Order::Anchor(id, None) => self.no_anchor(id, t),
            Order::Anchor(id, Some((at, ms))) => {
                let mut end = 0.0;
                for v in self.voices.iter_mut().filter(|v| v.program == id) {
                    v.awake = t + WAKE;
                    end = self.programs.get(&id).map_or(0.0, |p| p.plan.end(p.learner.level(), &self.outs[v.out].reach));
                }
                if let Some(p) = self.programs.get_mut(&id) {
                    p.anchor = Some((at.min(end), t + ms));
                    p.still = Still::default();
                }
            }
            Order::Foreign(id, volume, muted, hand) => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == id) {
                    v.awake = t + WAKE;
                    if v.muted != muted {
                        // The slider didn't move, what comes with it is where it was.
                        v.muted = muted;
                        v.slider.person_muted(muted);
                        // Theirs is the newest word. The desk says the same in a moment, but until then ours would come right back.
                        if let Some(p) = self.programs.get_mut(&v.program) {
                            p.plan.muted = None;
                        }
                        return;
                    }
                    v.hands_off = t + 250.0;
                    v.mark = 0.0;
                    // A change of ours may have come right after theirs, and then it stands where we put it. Anywhere else, and they have moved
                    // it on in the meantime: the message about that is on its way.
                    let (there, really) = (to_db(volume), v.slider.now().map_or(volume, |n| n.volume));
                    let over = (there - to_db(really)).abs() > 0.2 && v.slider.last().is_some_and(|l| (l - to_db(really)).abs() < 0.01);
                    let really = if over { really } else { volume };
                    if v.leaving.is_some() {
                        // It's where they want it, and nobody of us looks after it any more. A voice program that has lost to a step of ours
                        // gets its next chance with the next word.
                        if hand != Hand::No {
                            v.slider.person_set(there);
                        } else if over {
                            return;
                        }
                        return v.given_back();
                    }
                    v.set = to_db(really);
                    let sure = hand == Hand::Mixer;
                    let hand = sure || hand == Hand::Itself && v.hold.is_none() && !v.let_go && there > v.knob.gain + 0.5 && !far_up(v.knob.gain, there);
                    if let Some(p) = self.programs.get_mut(&v.program).filter(|_| hand && there > SHUT) {
                        // It would be pulled back from under the mouse otherwise. In a moment the desk says what it means. While it's
                        // lowered for a moment, the place without that is meant.
                        let lower = self.hush.now + p.lower.now + if p.plan.voice { 0.0 } else { self.talk.now };
                        // Not further up than a plus can go. That's about what is heard, also while everything is lowered.
                        let there = there.min(p.plan.end(p.learner.level(), &self.outs[v.out].reach));
                        p.anchor = Some((there - lower, t + 400.0));
                        v.knob.put(there, lower);
                        if over && sure {
                            // Then it goes back to theirs, as soon as the desk has seen where it came from. In the program itself it may
                            // have been the program, and the desk knows more in a moment.
                            v.hands_off = t + 30.0;
                        }
                    }
                    if v.hold.is_some_and(|h| there > h + 0.5) {
                        // Whoever held it down lets go. The desk finds out a moment later, and until then nobody may push it down again.
                        v.hold = None;
                        v.let_go = true;
                    }
                    // It was at 0 % and somebody brought it up: from there on it's looked after like the others.
                    if there > SHUT && v.slider.noted().is_some_and(|o| silenced(o.volume)) {
                        v.slider.person_set(there);
                    }
                    v.past.push_back((t, really));
                    // Nobody tells when exactly it moved, so what is recorded around now doesn't teach.
                    if let Some(p) = self.programs.get_mut(&v.program) {
                        p.unsure = t + 300.0;
                    }
                }
            }
            Order::FromHere(id, mark) => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == id && v.set > SHUT) {
                    if mark {
                        v.awake = v.awake.max(t + 2000.0);
                        v.mark = t + 1500.0;
                    }
                    let lower = self.programs.get(&v.program).map_or(0.0, |p| self.hush.now + p.lower.now + if p.plan.voice { 0.0 } else { self.talk.now });
                    v.knob.put(v.set, lower);
                }
            }
            Order::Hold(id, gain) => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == id) {
                    v.awake = t + WAKE;
                    // It may be on its way further down while this order was under way.
                    v.hold = gain.map(|g| g.min(v.set));
                    v.let_go = gain.is_none();
                    if let Some(p) = self.programs.get_mut(&v.program) {
                        p.unsure = p.unsure.max(t + 200.0);
                    }
                }
            }
            Order::Tape { program, pid, tape } => {
                if let Some(p) = self.programs.get_mut(&program) {
                    match tape {
                        Some(x) if !self.resting => {
                            p.meter = Meter::default();
                            p.taped = 0.0;
                            p.tape = Some((pid, x));
                        }
                        Some(_) => p.asked = 0.0,
                        None => p.not_before = t + 600_000.0,
                    }
                }
            }
            Order::Title { program, known, song } => {
                if let Some(p) = self.programs.get_mut(&program) {
                    if let Some((id, h)) = p.learner.of_the_song() {
                        // Nobody hears that many songs without a break.
                        if self.songs.len() >= 1000 {
                            self.songs.clear();
                        }
                        self.songs.insert(id, h);
                    }
                    let again = song.filter(|_| p.plan.known).and_then(|s| self.songs.get(&s)).cloned();
                    p.learner.ways(p.plan.songs, p.plan.known);
                    p.learner.title(known, song, again);
                }
            }
            Order::Forget(id) => {
                if let Some(p) = self.programs.get_mut(&id) {
                    p.learner = Learner::new(p.plan.kind, None);
                    p.live.known.store(false, Relaxed);
                }
            }
            Order::Level(id, f, spatial) => {
                if let Some(o) = self.outs.iter_mut().find(|o| o.dev.id == id) {
                    o.spatial = spatial;
                    o.factor = f;
                }
            }
            Order::OutputGone(id) => {
                if let Some(i) = self.outs.iter().position(|o| o.dev.id == id) {
                    self.voices.retain(|v| v.out != i);
                    self.outs.remove(i);
                    self.voices.iter_mut().filter(|v| v.out > i).for_each(|v| v.out -= 1);
                }
            }
            Order::Hush(on) => {
                self.hush.go(if on { -40.0 } else { 0.0 }, 0.15);
                self.voices.iter_mut().for_each(|v| v.awake = t + WAKE);
            }
            Order::Voices(db) => self.voices_first = db,
            Order::Watch(on) => self.watch = on,
            Order::GiveBack(done) => {
                let n = self.voices.iter().map(|v| &v.slider).chain(self.parked.iter().map(|p| &p.slider)).filter(|s| s.give_back()).count();
                self.parked.clear();
                self.voices.clear();
                let _ = done.try_send(n);
            }
            Order::Leave(done) => {
                self.voices.clear();
                let _ = done.try_send(0);
            }
            Order::Stop => {}
        }
    }
}
impl Program {
    /// The loudness of the next 100 ms.
    fn piece(&mut self, l: Db, zero: Db) {
        self.learner.full = self.moment.full();
        self.learner.ways(self.plan.songs, self.plan.known);
        self.learner.piece(l);
        if self.plan.songs != Songs::Today || self.learner.is_known() {
            if let Some(level) = self.learner.heard().filter(|_| l > -50.0) {
                self.softer.song(level + zero, self.learner.young(), self.learner.is_bang());
            }
            return;
        }
        // For the first second of a song the limit alone is enough.
        let young = self.learner.young();
        if young < 0.15 {
            self.softer = Softer::default();
        } else if let Some(level) = self.learner.heard().filter(|_| l > -50.0 && young > 1.0) {
            self.softer.piece(level);
        }
    }
    fn grace(&self) -> Db {
        self.learner.grace(self.moment.loud()).unwrap_or(GRACE)
    }
    /// So much lower it lands here, because it's extremely loud by itself.
    fn softer(&self, r: &Reach) -> Db {
        // At the ear, with Windows where the limits are reckoned from. So nothing moves when somebody turns that down.
        let lands = self.plan.aim(r) + r.ear.at_zero(r.limit.1);
        self.softer.by().min(self.plan.softer).min((lands - SOFT_ENOUGH).max(0.0))
    }
    /// 100 ms of its own recording are this loud, and its meter knows the peaks of that time.
    fn compare(&mut self, l: Db) {
        if self.first.2 < 2 {
            self.first.0 += self.levels[..2].iter().map(|x| from_db(*x).powi(2)).sum::<f32>() as f64 / 2.0;
            self.first.1 += (from_db(l) as f64).powi(2);
        }
        self.first.2 = (self.first.2 + 1).min(10);
    }
    /// So far below its peaks its loudness is, by its own recording.
    fn below(&self) -> Db {
        // Two pieces can be off by some dB, and too quiet hurts nobody.
        if self.first.1 > 0.0 { (10.0 * (self.first.0 / self.first.1).max(1e-6).log10() as f32 - 1.0).clamp(TONE, 14.0) } else { self.over }
    }
    fn cap(&self, r: &Reach) -> Db {
        if self.plan.alone {
            // Only the highest level holds for it, and where there is none, nothing is cut.
            return self.plan.top(r) + self.plan.room;
        }
        // Whoever makes a program louder by hand gets its peaks louder, too.
        let land = self.plan.land(r);
        let level = self.learner.level();
        let land = self.anchor.map_or(land, |a| land.max(level + a.0.min(self.plan.end(level, r))));
        (land.min(self.plan.top(r)) + self.plan.room).min(-1.0)
    }
    /// Without evening out, the cap follows how loud the program normally is.
    fn cap_for(&self, own: Db, r: &Reach) -> Db {
        if self.plan.alone || self.plan.even && !self.plan.plain {
            return self.cap(r);
        }
        self.cap(r).max(((self.learner.level() + own).min(self.plan.top(r)) + self.plan.room).min(-1.0))
    }
    /// Where the slider belongs at an output. `own` is where the person had it.
    fn base(&mut self, own: Db, r: &Reach) -> Db {
        // The highest level counts in every mode, and there nothing is left as it is because it's nearly right.
        let level = self.learner.level();
        let most = self.plan.top(r) - level;
        if let Some((at, _)) = self.anchor.filter(|_| !self.plan.plain) {
            return at.min(most);
        }
        if self.plan.plain || !self.plan.even {
            self.still = Still::default();
            return own.min(most);
        }
        // Small changes of what we believe about its loudness don't move the slider. A limit does, at once.
        let level = -self.still.step(-level, self.learner.slack());
        (self.plan.place(level, r) - self.softer(r)).min(most)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_recording_is_undone_with_the_slider_of_its_time() {
        let p = VecDeque::from([(1000.0, 1.0), (2000.0, 0.2), (3000.0, 0.5)]);
        assert_eq!(slider_at(&p, 1500.0), 1.0);
        assert_eq!(slider_at(&p, 2500.0), 0.2);
        assert_eq!(slider_at(&p, 4000.0), 0.5);
        assert_eq!(slider_at(&p, 500.0), 1.0, "before the first known place");
        // Around a change the higher place counts, on the way down and on the way up.
        for t in [1995.0, 2000.0, 2010.0] {
            assert_eq!(slider_at(&p, t), 1.0, "{t}");
        }
        assert_eq!(slider_at(&p, 2012.0), 0.2);
        assert_eq!(slider_at(&p, 2995.0), 0.5);
        assert_eq!(slider_at(&VecDeque::new(), 1.0), 1.0);
    }
    #[test]
    fn a_voice_is_told_from_a_hum() {
        let mut k = Talk::new(0.0);
        let mut share = |from: f64, seconds: f64, f: &dyn Fn(f64) -> Db| {
            let n = (seconds * 100.0) as usize;
            (0..n).filter(|i| k.heard(from + *i as f64 * 10.0, f(*i as f64 / 100.0))).count() as f32 / n as f32
        };
        assert_eq!(share(0.0, 3.0, &|_| -90.0), 0.0);
        // Words with short gaps between them.
        let word = |t: f64| if t % 0.5 < 0.4 { -20.0 } else { -60.0 };
        assert!(share(3000.0, 10.0, &word) > 0.7);
        // A fan that is switched on: for two seconds it may be taken for a voice, not longer.
        share(13_000.0, 2.3, &|_| -35.0);
        assert_eq!(share(15_300.0, 22.7, &|_| -35.0), 0.0);
        // And somebody who talks over it is heard again.
        assert!(share(38_000.0, 5.0, &|t| if t % 0.5 < 0.4 { -12.0 } else { -35.0 }) > 0.5);
    }
    #[test]
    fn a_ramp_arrives_on_time() {
        let mut r = Ramp::default();
        r.go(-40.0, 0.15);
        for _ in 0..16 {
            r.step(0.01);
        }
        assert_eq!(r.now, -40.0);
    }
}
