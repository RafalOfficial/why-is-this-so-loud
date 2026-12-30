//! The thread that decides: which outputs and programs there are, what the person wants, who moved what, and what is shown.
//! It sleeps until something happens. The fast work is done in `guard`, the slow work (files, registry) in `clerk`.
use crate::{
    clerk::Job,
    ear::{Aim, Ear, LOWEST, Reach, raise_after},
    guard::{Hand, Live, Note, Order, Plan, most_plus},
    hand::{Front, Moved, Signs, Who, judge, looks_like},
    keep::{Keep, SHUT, silenced},
    kind,
    learn::{Kind, SOFTER},
    memory::{Place, Known, Memory, today},
    meter::to_db,
    sys::{Devices, Hear, Mail, Output, Said, Service, Session, Sleep, Slider, full_screen, in_front, may_touch, now, processes},
};
use base::{
    Db, Event, Settings, Shared, Tell,
    loud::*,
    say,
    settings::Songs,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc::{SyncSender, sync_channel},
    },
    time::{Duration, Instant, SystemTime},
};
use windows::Win32::{
    Foundation::HANDLE,
    System::Threading::{INFINITE, WaitForMultipleObjects},
    UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN},
};

/// Peaks may be this far above the loudness everything lands on. Games keep more, they only lose what hurts.
pub const ROOM: Db = 14.0;
const ROOM_GAMES: Db = 18.0;
/// And at night, when it's meant to be calmer. A bang in a film then comes out about 6 dB above the talking. With less than this
/// the talking itself would be cut.
const ROOM_AT_NIGHT: Db = 10.0;
/// Headphones that just came: the limit holds this long, because Windows puts its own old volume back a moment later.
const ARRIVAL: f64 = 3000.0;
/// After so many seconds of sound we know how loud a program is.
const SURE: f32 = 10.0;

pub enum Post {
    Said(Said),
    Cmd(LoudCmd),
    Note(Note),
    /// A recording was tried: did it work?
    Taped(bool),
    /// What Windows does with the sound of this output on its own.
    Looked { output: String, spatial: Option<String>, equalizer: bool },
    /// The watching thread crashed and started again with an empty list.
    GuardAgain,
    /// For tests: treat this output as if it had just appeared.
    Arrived,
    /// For tests: the output leaves, or comes back, as headphones do.
    Hide(bool),
    Stop(SyncSender<()>),
}

/// Waits a moment for somebody who wants to end us before we have really begun. Everything else stays in the mail.
pub fn ended_early(mail: &Mail<Post>, wait: Duration) -> bool {
    unsafe { windows::Win32::System::Threading::WaitForSingleObject(mail.handle(), wait.as_millis() as u32) };
    let mut end = false;
    for p in mail.take() {
        if let Post::Stop(done) = p {
            let _ = done.try_send(());
            end = true;
        } else if !end {
            mail.keep(p);
        }
    }
    end
}

/// What Windows' threads need to know when a program opens its first sound. They can't wait for the desk.
#[derive(Default)]
pub struct Gate {
    pub on: AtomicBool,
    /// Everything is hushed by so many dB.
    pub hush: AtomicU32,
    /// By the full name of the output: where everything lands there.
    pub outs: RwLock<HashMap<String, Reach>>,
    /// By exe path in small letters: what the person wants for it, and how loud it was the last time.
    pub known: RwLock<HashMap<String, (Plan, Option<Db>)>>,
    /// For a program nobody knows yet.
    pub new: RwLock<Option<Plan>>,
}
impl Gate {
    pub fn first(&self, output: &str, s: &Session, keep: &Arc<Keep>) {
        if !self.on.load(Relaxed) || s.pid == std::process::id() {
            return;
        }
        let exe = s.exe();
        let known = self.known.read().unwrap_or_else(|e| e.into_inner()).get(&exe.to_string_lossy().to_lowercase()).copied();
        let new = || {
            let alone = kind::exempt(&exe);
            self.new.read().unwrap_or_else(|e| e.into_inner()).map(|p| (Plan { alone, even: p.even && !alone, ..p }, None))
        };
        let Some((plan, level)) = known.or_else(new) else { return };
        let Some(reach) = self.outs.read().unwrap_or_else(|e| e.into_inner()).get(output).copied() else { return };
        if !may_touch(output, &exe) {
            return;
        }
        let start = (plan.start(level, &reach) + f32::from_bits(self.hush.load(Relaxed))).min(0.0);
        if let Ok(x) = Slider::new(s.clone(), &exe, false, keep.clone()) {
            // One that isn't evened out keeps its own slider, unless even that is too loud.
            if !plan.even && x.now().is_ok_and(|o| to_db(o.volume) <= start) || x.original().is_some_and(|o| silenced(o.volume)) {
                return;
            }
            x.set(crate::meter::from_db(start));
            x.hand_over();
        }
    }
}

/// Two volumes of an output are the same.
fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0005
}
/// An output on its way up, as a share of the volume from 0 to 1. It gets louder evenly in decibels.
struct Up {
    id: String,
    begun: f64,
    from: Db,
    to: Db,
    /// Where the last step has put it. When it's somewhere else, somebody moved it, and then we let go.
    at: f32,
    /// Exactly there it ends. `None` = at `to`, in the decibels of the output itself.
    end: Option<f32>,
}
/// A voice program puts back what it had found, and that is close to where we had it last. On its way to its place a slider passes many
/// others, and a hand may hit one of those by chance.
const NEAR: Db = 3.0;
/// What counted before a move by hand: a plus or minus, or only a place, when the program was hardly known and we hadn't decided yet.
#[derive(Clone, Copy)]
enum Before {
    Wish(Db),
    Place(Db),
}
/// So long an output takes to come up, in ms.
const UP: f64 = 1500.0;
/// When a limit is over, everything comes back by so many dB a second, slowly enough to react.
const CLIMB: f32 = 1.0;
/// Sliders go back to the person's own. Why?
#[derive(Clone, Copy, PartialEq)]
enum Back {
    /// All of them: a rest, or the end.
    All,
    /// Evening out is switched off. The limits still hold.
    Evened,
    /// The PC shuts down. Ours stay low, but a program that nobody knows would begin at full volume before we are there again.
    Shutdown,
}
/// Somebody turns Windows' volume, and what they mean is the limit (`settings::Loud::volume_moves_limit`). Right after that the volume goes home.
#[derive(Clone, Copy)]
struct Swipe {
    home: f32,
    /// How loud everything landed before the first step, in dB at the ear, and how far all steps go from there.
    lands: Db,
    by: Db,
    /// When it goes on.
    at: f64,
    /// Whatever makes things quieter is done: the volume is home, or the new limit holds.
    half: bool,
}
/// The highest home. AirPods go in steps of about 6 %, and one of them has to be possible upwards.
const HOME: f32 = 0.94;
/// So many ms after the last step the volume goes home.
const CALM: f64 = 250.0;
/// So long after headphones came, in ms, whatever they or Windows say about their volume is no swipe.
const JUST_CAME: f64 = 5000.0;
struct Arrival {
    since: f64,
    limit: f32,
    /// The volume it came with, and Windows likes to put that back.
    came: f32,
}
struct Out {
    dev: Arc<Output>,
    volume: f32,
    /// How far down that is, in dB.
    down: Db,
    muted: bool,
    /// When Windows last told about a change of ours.
    ours: f64,
    arrival: Option<Arrival>,
    swipe: Option<Swipe>,
    /// Since when it's there.
    came: f64,
    /// Volume a moment ago, to see jumps that come in several steps, and from where the limits were reckoned then, see [`Place`].
    before: (f64, f32, Option<Db>, Option<(Db, Db)>),
    /// What the watching thread knows about it.
    sent: Option<Reach>,
    /// The highest level was raised or the night is over: where everything landed until then, in LUFS, and since when it comes back.
    slow: Option<(Db, f64)>,
    spatial: Option<String>,
    equalizer: bool,
    /// Somebody has it for himself.
    exclusive: Option<(ProgramKey, String)>,
    /// When we last asked what Windows does with it.
    looked: f64,
    /// When something was last heard there.
    played: f64,
}
struct Prog {
    id: u32,
    key: ProgramKey,
    name: String,
    exe: PathBuf,
    kind: Kind,
    /// It filled the screen while it played.
    full: bool,
    /// It has told a title. So it has Windows' media controls, and no game has those: what fills the screen there is a video.
    player: bool,
    live: Arc<Live>,
    lower: Option<Db>,
    /// What the person said in our panel, until somebody says something else.
    muted: Option<bool>,
    plan: Option<Plan>,
    caught: Option<Instant>,
    /// The person just moved it, and the settings don't know yet: the offset, and what the settings said then.
    offset: Option<(Db, Db)>,
    /// The person has pulled it up from where it stood because it's extremely loud by itself. From now on it's this much lower at most.
    softer: Option<Db>,
    /// The person put it here while we hardly knew the program. What that means for its loudness is decided at this time.
    chosen: Option<(Db, f64)>,
    /// The person has it in the hand: what counted before, where the slider was, and when it moved last.
    hand: Option<(Before, Db, f64)>,
    /// When the person has last turned it in the program itself.
    turned: f64,
    who: Option<u64>,
    who_from: f32,
}
/// Titles of players that haven't made a sound yet: what they call themselves, who it is by, and a number for the song.
type Titles = Vec<(String, Option<u64>, Option<u64>)>;
/// Somebody else turned a slider down, and until it comes back it stays there.
#[derive(Clone, Copy)]
struct Held {
    /// Where we had it.
    from: Db,
    /// The lowest place so far.
    low: Db,
    /// Its program was in front and the person busy. So it may have been the program's own volume control, and not a voice program.
    doubt: bool,
    /// It's coming up: where it is exactly, and when the last step came.
    up: Option<(f32, f64)>,
}
struct Sess {
    id: String,
    program: u32,
    output: String,
    slider: Arc<Slider>,
    playing: bool,
    muted: bool,
    born: f64,
    /// A voice program holds it down.
    held: Option<Held>,
    /// When a voice program let go of it, the place it was held at, and the one we had it at.
    let_go: (f64, Db, Db),
    /// Where somebody else has put it last.
    was: Db,
    /// Our own moves at that time, see `Slider::trace`. When there are more by now, we have moved it since.
    then: Option<(f32, u32)>,
    /// It was there when we began to look after it, and that was then: at our start, after a rest, or when the person took "leave it alone"
    /// away. Somebody may have been talking just then, and we don't know what it was before. Minus infinity = we know.
    since: f64,
    /// Where the person has put it, and where we had put it last at that time. As long as we haven't moved it since, it stands there.
    by_hand: Option<(Db, Option<(f32, u32)>)>,
    /// Where we left it when we stopped looking after it.
    left_at: Option<f32>,
    /// The person's own value before we took the way up of somebody who lets go for it, and when its last step was.
    before: Option<(f32, f64)>,
}
impl Sess {
    /// Whoever talked when we began to look after it lets go now: a move up is no wish then, but where it was before that.
    fn unsure(&self, t: f64) -> bool {
        t - self.since < 15_000.0
    }
    /// The person has put it here, and this is their own value from now on. Our last place is asked after that: it's struck out when
    /// it's the same.
    fn hand_put(&mut self, at: Db, own: Db) {
        self.slider.person_set(own);
        self.by_hand = Some((at, self.slider.trace()));
    }
    /// A step on that way. Where it ends is the person's own place, unless that turns out to be one of ours: then it's what we knew before.
    fn on_its_way(&mut self, to: Db, at: f64) {
        let own = self.before.filter(|b| at - b.1 < 1000.0).map(|b| b.0).or(self.slider.noted().map(|o| o.volume));
        self.before = own.map(|o| (o, at));
        self.slider.person_set(to);
    }
}

pub struct Desk {
    set: Arc<Settings>,
    tell: Tell,
    view: Arc<Shared<LoudView>>,
    mail: Arc<Mail<Post>>,
    guard: Arc<Mail<Order>>,
    clerk: Arc<Mail<Job>>,
    gate: Arc<Gate>,
    keep: Arc<Keep>,
    mem: Memory,
    mem_dirty: bool,
    /// What we have learned comes from a version that knew no limits.
    older: bool,
    saved: f64,
    /// At this time what was learned is written, because the person has picked something.
    soon: f64,
    devices: Option<Devices>,
    service: Option<Service>,
    /// Windows' sound service has stopped.
    stopped: bool,
    sleep: Option<Sleep>,
    outs: Vec<Out>,
    heard: Option<String>,
    /// The output calls play to.
    calls: Option<String>,
    programs: Vec<Prog>,
    titles: Titles,
    sessions: Vec<Sess>,
    games: Vec<String>,
    hush: bool,
    compare: bool,
    resting: bool,
    watch: bool,
    rescan: Option<f64>,
    /// For tests: no output is there.
    hidden: bool,
    /// We know which outputs there are. Whatever comes now has just come.
    scanned: bool,
    /// Our own start is over, and what we find from now on has just turned up, also when Windows' sound service has been away.
    started: bool,
    /// How often an output or the service didn't answer in a row.
    tries: u32,
    /// Who was moved, where to exactly, and its session.
    moved: Vec<(Moved, f32, Option<(f32, u32)>, String)>,
    /// When we began.
    begun: f64,
    listened: f64,
    looked: f64,
    changed: bool,
    failed: (u32, u32),
    minute: u32,
    /// Outputs that get back the volume they had before our last end: when, and which.
    raise_back: Vec<(f64, String)>,
    /// The ones on their way up.
    coming_up: Vec<Up>,
    /// Before this time nothing counts for the list: the person has just changed something that moves sliders.
    calm: f64,
    /// The settings a new desk begins with, if this one crashes.
    newest: Arc<Shared<Settings>>,
}

impl Desk {
    #[allow(clippy::too_many_arguments)]
    pub fn new(set: Arc<Settings>, tell: Tell, view: Arc<Shared<LoudView>>, mail: Arc<Mail<Post>>, guard: Arc<Mail<Order>>, clerk: Arc<Mail<Job>>, gate: Arc<Gate>, keep: Arc<Keep>, newest: Arc<Shared<Settings>>) -> Desk {
        let mut mem = Memory::load();
        if !set.loud.remember_caught {
            mem.caught.clear();
        }
        let older = mem.limit.is_none() && !mem.outputs.is_empty() && mem.outputs.values().all(|p| p.limit.is_none() && p.high.is_none());
        Desk {
            set,
            tell,
            view,
            mail,
            guard,
            clerk,
            gate,
            keep,
            mem,
            mem_dirty: false,
            older,
            saved: now(),
            soon: f64::INFINITY,
            devices: None,
            service: None,
            stopped: false,
            sleep: None,
            outs: vec![],
            heard: None,
            calls: None,
            programs: vec![],
            titles: vec![],
            sessions: vec![],
            games: crate::store::games(),
            hush: false,
            compare: false,
            resting: false,
            watch: false,
            rescan: Some(0.0),
            hidden: false,
            scanned: false,
            started: false,
            tries: 0,
            moved: vec![],
            begun: now(),
            listened: now(),
            looked: 0.0,
            changed: true,
            failed: (0, 0),
            minute: 0,
            raise_back: vec![],
            coming_up: vec![],
            calm: f64::NEG_INFINITY,
            newest,
        }
    }

    /// Runs until `Post::Stop`.
    pub fn run(&mut self) {
        base::win::com();
        self.service = Service::watch(&self.hear());
        self.sleep = Sleep::watch(&self.hear());
        if self.service.is_none() || self.sleep.is_none() {
            say!("loud", "Windows doesn't tell us about its sound service or about sleep");
        }
        let tick = base::win::Tick::new();
        loop {
            for p in self.mail.take() {
                if let Post::Stop(done) = p {
                    self.stop();
                    let _ = done.try_send(());
                    return;
                }
                self.post(p);
            }
            let t = now();
            let next = self.duties(t);
            if self.changed {
                self.changed = false;
                self.show();
                (self.tell)(Event::Loud(LoudEvent::Changed));
            } else if self.watch {
                self.show();
            }
            let next = if self.watch { next.min(t + 16.0) } else { next };
            unsafe {
                if next.is_finite() {
                    tick.arm(Duration::from_secs_f64((next - now()).max(0.5) / 1000.0));
                    WaitForMultipleObjects(&[self.mail.handle(), tick.handle()] as &[HANDLE], false, INFINITE);
                } else {
                    WaitForMultipleObjects(&[self.mail.handle()] as &[HANDLE], false, INFINITE);
                }
            }
        }
    }

    fn on(&self) -> bool {
        self.set.set_up && !self.resting && (self.set.loud.even || self.set.loud.guard || self.hush)
    }
    fn playing(&self) -> bool {
        self.programs.iter().any(|p| p.live.playing.load(Relaxed))
    }

    /// Things that are due by the clock. Gives the time of the next one, in ms.
    fn duties(&mut self, t: f64) -> f64 {
        let mut next = f64::INFINITY;
        if let Some(at) = self.rescan {
            if t >= at {
                self.rescan = None;
                if let Err(e) = self.scan() {
                    if self.tries == 0 {
                        say!("loud", "the sound service doesn't answer: {e}");
                    }
                    self.lost();
                    self.try_again();
                }
            }
            next = next.min(self.rescan.unwrap_or(f64::INFINITY));
        }
        if let Some(first) = self.moved.first().map(|m| m.0.at) {
            if t - first >= 130.0 {
                self.somebody_moved();
            } else {
                next = next.min(first + 130.0);
            }
        }
        for i in 0..self.sessions.len() {
            let s = &mut self.sessions[i];
            let Some(h) = s.held else { continue };
            let Some((exact, at)) = h.up else { continue };
            if t < at + 300.0 {
                next = next.min(at + 300.0);
                continue;
            }
            // It came up and stands still. Exactly where we had it: it was a voice program. Somewhere else: the person, in the program.
            let to = to_db(exact);
            let (id, program, back) = (s.id.clone(), s.program, s.slider.is_back(exact) && (s.unsure(t) || (to - h.from).abs() < NEAR));
            s.slider.held(None);
            (s.held, s.let_go) = (None, (at, h.low, h.from));
            self.guard.put(Order::Hold(id.clone(), None));
            self.changed = true;
            if !back && self.sessions[i].unsure(t) {
                // Somebody talked when we began. This is where it was before that, and no wish.
                self.sessions[i].slider.person_set(to);
            } else if !back {
                let signs = Signs { mouse: true, volume_key: false, idle: 0.0, front: Front::Itself };
                self.by_hand(Moved { at, program, from: h.from, to, signs, age: f64::INFINITY }, id);
            }
        }
        // After the loop above, because that can decide about a hand.
        for i in 0..self.programs.len() {
            let p = &self.programs[i];
            if let Some((to, at)) = p.chosen {
                if t >= at || p.live.seconds() >= SURE {
                    self.chosen(i, to);
                } else {
                    next = next.min(at);
                }
            }
        }
        while let Some(i) = self.raise_back.iter().position(|r| t >= r.0) {
            let (_, id) = self.raise_back.swap_remove(i);
            self.volume_back(&id);
        }
        next = self.raise_back.iter().fold(next, |n, r| n.min(r.0));
        if self.set.loud.volume_moves_limit {
            next = next.min(self.swipes(t));
        }
        if !self.coming_up.is_empty() {
            self.come_up(t);
            if !self.coming_up.is_empty() {
                next = next.min(t + 50.0);
            }
        }
        for o in &mut self.outs {
            if let Some(a) = &o.arrival {
                if t - a.since > ARRIVAL { o.arrival = None } else { next = next.min(a.since + ARRIVAL + 1.0) }
            }
        }
        if self.outs.iter().any(|o| o.slow.is_some()) {
            self.plans();
            if self.outs.iter().any(|o| o.slow.is_some()) {
                next = next.min(t + 250.0);
            }
        }
        if self.playing() {
            if t - self.listened >= 1000.0 {
                self.second((t - self.listened).min(5000.0) / 1000.0, t);
                self.listened = t;
            }
            next = next.min(self.listened + 1000.0);
        } else {
            self.listened = t;
        }
        if self.set.loud.night.on {
            // Night begins and ends on a full minute.
            let m = base::win::minute_of_day();
            if m != self.minute {
                self.minute = m;
                self.plans();
                self.changed = true;
                next = next.min(t + 250.0);
            }
            let past = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() % 60_000);
            next = next.min(t + 60_050.0 - past as f64);
        }
        // What was learned is worth a few minutes, not more: it is written at the end, too.
        if self.mem_dirty && (t - self.saved > 300_000.0 || t >= self.soon) {
            self.save();
        } else if self.mem_dirty {
            next = next.min(self.saved + 300_100.0).min(self.soon);
        }
        if self.keep.dirty.load(Relaxed) {
            self.clerk.put(Job::Originals);
        }
        next
    }

    /// Once a second while something plays.
    fn second(&mut self, seconds: f64, t: f64) {
        let zero = self.zero(self.heard.as_deref());
        let here: Vec<u32> = self.sessions.iter().filter(|s| Some(&s.output) == self.heard.as_ref()).map(|s| s.program).collect();
        let e: f64 = self
            .programs
            .iter()
            .filter(|p| here.contains(&p.id) && p.live.playing.load(Relaxed))
            .filter_map(|p| Some(10f64.powf((p.live.heard()? + p.live.gain() + zero) as f64 / 10.0)))
            .sum();
        if e > 0.0 {
            self.mem.listened(seconds, (10.0 * e.log10()) as f32);
            self.mem_dirty = true;
        }
        for i in 0..self.outs.len() {
            if self.sounds(&self.outs[i]) {
                self.outs[i].played = t;
            }
        }
        for p in &self.programs {
            if let Some(h) = p.live.heard().filter(|_| !p.live.faint.load(Relaxed) && p.live.seconds() >= 5.0 && p.live.playing.load(Relaxed)) {
                self.mem.programs.insert(p.key.clone(), Known { lufs: h, seconds: p.live.seconds(), day: today() });
                if let Some(k) = self.gate.known.write().unwrap_or_else(|e| e.into_inner()).get_mut(&p.exe.to_string_lossy().to_lowercase()) {
                    k.1 = Some(h);
                }
            }
        }
        if self.set.loud.learn_channels {
            for p in &mut self.programs {
                if let (Some(who), Some(h)) = (p.who, p.live.heard()) {
                    // Every 20 s of a title count.
                    if p.live.seconds() - p.who_from >= 20.0 {
                        p.who_from = p.live.seconds();
                        self.mem.learn_channel(who, h, 20.0);
                    }
                }
            }
        }
        // A session that plays and nobody told us: it must never go unwatched.
        for s in self.sessions.iter_mut().filter(|s| !s.playing) {
            if s.slider.session.active() {
                say!("loud", "a session plays and Windows didn't say so");
                s.playing = true;
                self.guard.put(Order::Playing(s.id.clone(), true));
            }
        }
        // Is one of them a game that fills the screen?
        if t - self.looked > 5000.0 {
            self.looked = t;
            if let Some(exe) = full_screen().and_then(base::win::exe_of) {
                self.fills(&exe);
            }
        }
    }
    /// This program fills the screen.
    fn fills(&mut self, exe: &std::path::Path) {
        if let Some(p) = self.programs.iter_mut().find(|p| p.exe == exe && !p.full && !p.player && p.kind != Kind::Game && kind::may_be_game(&p.exe)) {
            say!("loud", "{} fills the screen, so it's a game", p.name);
            p.full = true;
            self.changed = true;
            self.plans();
        }
    }

    /// Something plays there right now.
    fn sounds(&self, o: &Out) -> bool {
        self.sessions.iter().any(|s| s.output == o.dev.id && s.playing && self.programs.iter().any(|p| p.id == s.program && p.live.playing.load(Relaxed)))
    }
    /// The person hears it, or somebody has played there a moment ago. On all others nobody notices when the sliders go back, and their
    /// volume is none of our business.
    fn in_use(&self, o: &Out) -> bool {
        Some(&o.dev.id) == self.heard.as_ref() || now() - o.played < 60_000.0 || self.sounds(o)
    }
    fn save(&mut self) {
        self.mem_dirty = false;
        self.saved = now();
        self.soon = f64::INFINITY;
        let text = self.mem.text();
        self.clerk.put(Job::Learned(text));
    }

    // ------------------------------------------------------------ outputs and programs

    /// Something didn't answer: again after 2 s, then less and less often, up to once a minute.
    fn try_again(&mut self) {
        let wait = 2000.0 * 2f64.powi(self.tries.min(5) as i32);
        self.tries += 1;
        self.rescan = Some(self.rescan.unwrap_or(f64::INFINITY).min(now() + wait));
    }
    /// The sound service is gone, or an output can't be reached: forget everything that belongs to it and begin again.
    fn lost(&mut self) {
        for o in self.outs.drain(..) {
            self.guard.put(Order::OutputGone(o.dev.id.clone()));
        }
        self.sessions.clear();
        self.devices = None;
        // The outputs we find next haven't just come.
        self.scanned = false;
        self.heard = None;
        self.moved.clear();
        self.changed = true;
    }
    fn hear(&self) -> Hear {
        let (mail, guard) = (self.mail.clone(), self.guard.clone());
        Arc::new(move |s: Said| {
            // The watching thread hears these at once, everything else can wait for the desk.
            match &s {
                Said::Volume { output, .. } => guard.put(Order::Volume(output.clone())),
                Said::Playing(id, on) => guard.put(Order::Playing(id.clone(), *on)),
                Said::Over(id, _) => guard.put(Order::Gone(id.clone())),
                Said::Moved { instance, volume, muted, signs } => {
                    let hand = match signs.front {
                        _ if !looks_like(signs) => Hand::No,
                        Front::Itself => Hand::Itself,
                        _ => Hand::Mixer,
                    };
                    guard.put(Order::Foreign(instance.clone(), *volume, *muted, hand));
                }
                _ => {}
            }
            mail.put(Post::Said(s));
        })
    }
    fn scan(&mut self) -> windows::core::Result<()> {
        if self.devices.is_none() {
            let mut d = Devices::new()?;
            d.listen(&self.hear())?;
            self.devices = Some(d);
        }
        let Some(devices) = &self.devices else { return Ok(()) };
        let ids = if self.hidden { vec![] } else { devices.ids()? };
        let first = !self.scanned;
        // Outputs that left, and those that don't answer any more, as after a sleep. The latter are opened again below.
        let gone: Vec<String> = self.outs.iter().filter(|o| !ids.contains(&o.dev.id) || o.dev.volume().is_err()).map(|o| o.dev.id.clone()).collect();
        let dead: Vec<String> = gone.iter().filter(|i| ids.contains(i)).cloned().collect();
        let (mut new, mut again) = (vec![], false);
        for id in ids.iter().filter(|i| !self.outs.iter().any(|o| o.dev.id == **i) || dead.contains(i)) {
            match devices.open(id) {
                Ok(o) if o.allowed => new.push(Arc::new(o)),
                Ok(_) => {}
                Err(e) => {
                    // It may have left already, or it isn't ready yet.
                    if self.tries == 0 {
                        say!("loud", "an output can't be opened: {e}");
                    }
                    again = true;
                }
            }
        }
        // In the test mode the named output is the one the person hears.
        let calls = devices.for_calls();
        let default = if base::lab::lab().output.is_some() { None } else { devices.default() };
        for id in gone {
            self.guard.put(Order::OutputGone(id.clone()));
            self.sessions.retain(|s| s.output != id);
            self.outs.retain(|o| o.dev.id != id);
            self.changed = true;
        }
        for dev in new {
            // One output that doesn't work must not take the others along.
            if let Err(e) = self.add_output(dev.clone(), !first && !dead.contains(&dev.id)) {
                if self.tries == 0 {
                    say!("loud", "an output ({}) doesn't work right now: {e}", dev.sort);
                }
                self.guard.put(Order::OutputGone(dev.id.clone()));
                self.sessions.retain(|s| s.output != dev.id);
                self.outs.retain(|o| o.dev.id != dev.id);
                again = true;
            }
        }
        (self.scanned, self.started) = (true, true);
        if again {
            self.try_again();
        } else {
            self.tries = 0;
        }
        self.calls = calls;
        let heard = default.filter(|d| self.outs.iter().any(|o| o.dev.id == *d)).or_else(|| if base::lab::lab().output.is_some() { self.outs.first().map(|o| o.dev.id.clone()) } else { None });
        if heard != self.heard {
            self.heard = heard;
            self.changed = true;
            self.heard_in_a_rest();
        }
        if self.older && self.mem.limit.is_none() {
            self.mem.limit = self.heard.as_ref().and_then(|h| self.mem.outputs.get(h)).and_then(|p| p.limit);
        }
        self.look();
        self.plans();
        Ok(())
    }
    /// At a rest only the outputs in use have gone down. When somebody goes to another one, no limit holds anything there, so it goes down
    /// now. It comes back with the end of the rest, like the others.
    fn heard_in_a_rest(&mut self) {
        let Some(id) = self.heard.clone().filter(|_| self.resting && self.set.set_up && in_front()) else { return };
        if self.mem.outputs.get(&id).is_none_or(|p| p.handed_back.is_none()) {
            self.give_volume_of(&id, Back::All);
        }
    }
    fn add_output(&mut self, dev: Arc<Output>, arrived: bool) -> windows::core::Result<()> {
        let (volume, db, muted) = dev.volume()?;
        let id = dev.id.clone();
        say!("loud", "an output ({}{}) at {:.0} %{}", dev.sort, if dev.headphones { ", headphones" } else { "" }, volume * 100.0, if dev.hardware { ", sets its volume itself" } else { "" });
        let mut o = Out { volume, down: 0.0, muted, ours: f64::NEG_INFINITY, arrival: None, swipe: None, came: now(), before: (now(), volume, None, None), sent: None, slow: None, spatial: None, equalizer: false, exclusive: None, looked: f64::NEG_INFINITY, played: f64::NEG_INFINITY, dev: dev.clone() };
        o.down = self.ear(&o).curve.then(|| self.ear(&o).down(volume)).unwrap_or(db);
        self.outs.push(o);
        self.limit_correction(&id);
        let known = self.mem.outputs.get(&id).copied();
        // Before there was a limit, a volume that went down with evening out was noted like the one of our end.
        let evening = self.evening();
        if let Some(p) = self.mem.outputs.get_mut(&id).filter(|p| p.high.is_none() && !evening) {
            p.evened = p.evened.or(p.handed_back.take());
        }
        if arrived {
            self.arrived(&id, false);
        }
        // Moved while we were away: then our way back is over, and the limits count from where it is now.
        let ours = |p: &Place| p.handed_back.is_some_and(|x| (volume - x.1).abs() > 0.015);
        let down = self.outs.last().map_or(0.0, |o| o.down);
        if self.on() && in_front() && let Some(p) = self.mem.outputs.get_mut(&id).filter(|p| ours(p)) {
            say!("loud", "the volume was moved while we were away, it stays at {:.0} %", volume * 100.0);
            (p.handed_back, p.high, p.under) = (None, Some(down), None);
        }
        let _ = self.settle_raise(&id);
        self.first_limit(&id, known);
        // The gate has to know it before the first program begins there. What came back slowly before, nobody has heard yet.
        self.plans();
        if let Some(o) = self.outs.iter_mut().find(|o| o.dev.id == id) {
            o.slow = None;
        }
        let (gate, keep) = (self.gate.clone(), self.keep.clone());
        let born = Arc::new(move |full: &str, s: &Session| gate.first(full, s, &keep)) as Arc<dyn Fn(&str, &Session) + Send + Sync>;
        dev.listen(&self.hear(), &born)?;
        if let Some(i) = self.outs.iter().position(|o| o.dev.id == id) {
            // It may have been moved in the meantime.
            self.read_volume(i);
            let p = self.mem.outputs.get(&id).copied().unwrap_or_default();
            self.outs[i].before = (now(), self.outs[i].volume, p.high, p.under);
        }
        self.level(&id);
        self.plans();
        for s in dev.sessions()? {
            self.add_session(&id, s, false);
        }
        self.take_volume_back(&id);
        self.changed = true;
        Ok(())
    }
    /// Somebody has used a version that knew no limits, and has never picked a number since then. Where everything landed on this output is
    /// what they had picked: at the volume that is about to come back, or at the one of now.
    /// `known`: what was noted about it before it came.
    fn first_limit(&mut self, id: &str, known: Option<Place>) {
        let Some(o) = self.outs.iter().find(|o| o.dev.id == id).filter(|_| self.set.set_up) else { return };
        if !known.map_or(self.older && self.mem.limit.is_none(), |p| p.limit.is_none() && p.high.is_none()) {
            return;
        }
        let p = self.mem.outputs.get(id).copied().unwrap_or_default();
        let ear = self.ear(o);
        let down = p.handed_back.map_or(o.down, |(from, _)| ear.down(from));
        let ceiling = self.ceiling(o);
        let limit = (self.set.loud.target + self.raise(id) + ear.at_zero(down)).min(ceiling.unwrap_or(f32::INFINITY));
        say!("loud", "no number was picked for an output ({}) since there are limits, so it's {limit:.0} dB, where everything landed before", o.dev.sort);
        let p = self.mem.outputs.entry(id.into()).or_default();
        (p.limit, p.high, p.under) = (Some(limit), Some(down), ceiling.map(|c| (c, down)));
        self.keep_soon();
    }
    /// Asks from time to time whether Windows has an effect of its own on the output the person hears.
    fn look(&mut self) {
        let t = now();
        if let Some(o) = self.outs.iter_mut().find(|o| Some(&o.dev.id) == self.heard.as_ref() && t - o.looked > 60_000.0) {
            o.looked = t;
            self.clerk.put(Job::Look(o.dev.id.clone()));
        }
    }
    /// The recording of an output comes behind its volume, unless the output sets the volume itself.
    fn level(&self, id: &str) {
        if let Some(o) = self.outs.iter().find(|o| o.dev.id == id) {
            let f = if o.muted {
                0.0
            } else if o.dev.hardware {
                1.0
            } else {
                crate::meter::from_db(o.down)
            };
            self.guard.put(Order::Level(id.into(), if f < 1e-5 { 0.0 } else { f }, o.spatial.is_some()));
        }
    }
    fn add_session(&mut self, output: &str, s: Session, born: bool) {
        if s.pid == std::process::id() || self.sessions.iter().any(|x| x.id == s.instance) {
            return;
        }
        let exe = s.exe();
        let Some(full) = self.outs.iter().find(|o| o.dev.id == output).map(|o| o.dev.full.clone()) else { return };
        // The test mode doesn't even show other programs.
        if !may_touch(&full, &exe) {
            return;
        }
        let program = self.program(&s, &exe);
        let (id, pid) = (s.instance.clone(), s.pid);
        let slider = match Slider::new(s, &exe, false, self.keep.clone()) {
            Ok(x) => Arc::new(x),
            Err(e) => return say!("loud", "a session can't be opened: {e}"),
        };
        if let Err(e) = slider.listen(&self.hear()) {
            return say!("loud", "a session can't be listened to: {e}");
        }
        // Asked after listening has begun, so no change can fall in between. A short sound may be over before we got here. Its
        // slider was put low when it began, and what it has now counts for the program's next start.
        if slider.session.over() {
            slider.original();
            slider.give_back();
            return;
        }
        let playing = slider.session.active();
        let wish = self.programs.iter().find(|p| p.id == program).and_then(|p| p.muted);
        let title = self.programs.iter().position(|p| p.id == program).and_then(|i| Some((i, self.titles.iter().position(|t| goes_by(&self.programs[i], &t.0))?)));
        self.sessions.push(Sess { id: id.clone(), program, output: output.into(), slider: slider.clone(), playing, muted: wish.unwrap_or_else(|| slider.now().is_ok_and(|o| o.mute)), born: now(), held: None, let_go: (f64::NEG_INFINITY, 0.0, 0.0), was: 0.0, then: None, since: if born { f64::NEG_INFINITY } else { self.begun }, by_hand: None, left_at: None, before: None });
        self.plans();
        if !self.programs.iter().any(|p| p.id == program && p.plan.is_some_and(|x| x.on)) {
            // It was put low when it was born, because nobody knew it yet. But it's to be left alone.
            slider.original();
            slider.give_back();
        }
        if let Some(o) = self.outs.iter().find(|o| o.dev.id == output) {
            self.guard.put(Order::Voice { id, program, pid, output: o.dev.clone(), reach: self.reach(o), slider, playing, born, glide: !born && !self.started });
        }
        if let Some((i, t)) = title {
            let (_, who, song) = self.titles.remove(t);
            self.title(i, who, song);
        }
        self.level(output);
        self.changed = true;
    }
    /// A session plays that isn't in our list. One that had ended can live again without being called new.
    fn missed(&mut self) {
        let outs: Vec<Arc<Output>> = self.outs.iter().map(|o| o.dev.clone()).collect();
        for o in outs {
            for s in o.sessions().unwrap_or_default().into_iter().filter(|s| s.active()) {
                self.add_session(&o.id, s, true);
            }
        }
    }
    /// The program a session belongs to. All its processes and copies are one.
    fn program(&mut self, s: &Session, exe: &Path) -> u32 {
        let file = exe.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        let pings = s.pings || file == "shellexperiencehost.exe";
        // A helper plays for the program that started it: Teams' sound belongs to a web view.
        let exe = if !pings && kind::helper(exe) { host(s.pid).unwrap_or(exe.into()) } else { exe.to_path_buf() };
        if let Some(p) = self.programs.iter().find(|p| !pings && p.exe == exe) {
            return p.id;
        }
        let (key, name, exe, k) = if pings {
            (ProgramKey::pings(), base::t!("Windows sounds").to_string(), PathBuf::new(), Kind::Pings)
        } else {
            let (name, maker) = crate::sys::details(&exe);
            let k = kind::kind(&exe, &self.games);
            (ProgramKey::new(&exe, &maker), name, exe, k)
        };
        if let Some(p) = self.programs.iter_mut().find(|p| p.key == key) {
            p.exe = exe;
            return p.id;
        }
        let id = self.programs.iter().map(|p| p.id + 1).max().unwrap_or(1);
        say!("loud", "new program {} ({k:?})", key.file());
        self.programs.push(Prog { id, key, name, exe, kind: k, full: false, player: false, live: Arc::default(), lower: None, muted: None, plan: None, caught: None, offset: None, softer: None, chosen: None, hand: None, turned: f64::NEG_INFINITY, who: None, who_from: 0.0 });
        id
    }

    // ------------------------------------------------------------ what everybody should do

    fn ear(&self, o: &Out) -> Ear {
        let by_ear = self.set.output(&o.dev.id).correction + self.mem.outputs.get(&o.dev.id).map_or(0.0, |p| p.correction);
        // Further down than anybody can be right: then the answer was wrong altogether.
        let correction = if by_ear < self.least_correction(o) - 0.01 { 0.0 } else { by_ear };
        Ear { curve: o.dev.bluetooth && o.dev.hardware, bottom: o.dev.bottom, correction }
    }
    fn headphones(&self, o: &Out) -> bool {
        self.set.output(&o.dev.id).headphones.unwrap_or(o.dev.headphones)
    }
    fn least_correction(&self, o: &Out) -> Db {
        -crate::ear::most_down(self.headphones(o), o.dev.bluetooth && o.dev.hardware)
    }
    /// An answer from before there was a limit is thrown away, and with it whatever was picked while it counted: how far the target was
    /// raised, and the volume that would come back at our start. The number the person had picked by that reckoning is their limit now.
    fn limit_correction(&mut self, id: &str) {
        let Some(o) = self.outs.iter().find(|o| o.dev.id == id) else { return };
        let (least, sort, down, ear) = (self.least_correction(o), o.dev.sort, o.down, self.ear(o));
        let (set, target) = (self.set.output(id).correction, self.set.loud.target);
        let Some(p) = self.mem.outputs.get_mut(id).filter(|p| set + p.correction < least - 0.01) else { return };
        let by_ear = set + p.correction;
        // At our last end the volume went down from where they had it.
        let picked = target + p.raise + crate::ear::FULL + p.handed_back.map_or(down, |(from, _)| ear.down(from)) + by_ear;
        let picked = p.limit.map_or(picked, |l| l.min(picked)).clamp(0.0, 140.0);
        say!("loud", "the ear had lowered the estimate of an output ({sort}) by {:.0} dB, {:.0} is the most, so that answer doesn't count. {picked:.0} dB was picked, and nothing gets above that", -by_ear, -least);
        (p.correction, p.raise, p.handed_back, p.limit, p.high) = (-set, 0.0, None, Some(picked), Some(down));
        self.mem_dirty = true;
    }
    /// How far the common target may go up at this output while its volume is this far down.
    fn most_raise(&self, o: &Out, down: Db) -> Db {
        let target = self.set.loud.target;
        let top = self.ceiling(o).unwrap_or(0.0).max(crate::ear::raised_top(self.headphones(o)));
        (top - target - crate::ear::FULL - down).clamp(0.0, (crate::ear::HIGHEST_TARGET - target).max(0.0))
    }
    /// What is over that is forgotten, or it would come back when somebody turns the volume down. Whoever calls this makes new plans
    /// afterwards when it says yes, or the watching thread goes on with the old target.
    #[must_use]
    fn settle_raise(&mut self, id: &str) -> bool {
        let may = self.raise(id);
        let Some(p) = self.mem.outputs.get_mut(id).filter(|p| p.raise > may + 0.01) else { return false };
        say!("loud", "the common target was raised by {:.1} dB, {may:.1} is the most at this volume", p.raise);
        p.raise = may;
        self.mem_dirty = true;
        self.changed = true;
        true
    }
    /// The loudest everything can land here.
    fn loudest(&self, o: &Out) -> Db {
        self.set.loud.target + self.most_raise(o, 0.0) + self.ear(o).at_zero(0.0)
    }
    fn raise(&self, output: &str) -> Db {
        let raise = self.mem.outputs.get(output).map_or(0.0, |p| p.raise);
        match self.outs.iter().find(|o| o.dev.id == output) {
            Some(o) if raise > 0.0 => raise.min(self.most_raise(o, o.down)),
            _ => raise,
        }
    }
    /// What to add to LUFS for dB at the ear at this output.
    fn zero(&self, output: Option<&str>) -> Db {
        self.outs.iter().find(|o| Some(o.dev.id.as_str()) == output).map_or(crate::ear::FULL, |o| self.ear(o).at_zero(o.down))
    }
    fn exempt(&self, p: &Prog) -> bool {
        self.set.programs.get(&p.key).map_or_else(|| kind::exempt(&p.exe), |s| s.exempt)
    }
    fn game(&self, p: &Prog) -> bool {
        self.set.program(&p.key).game.unwrap_or(p.kind == Kind::Game || p.full)
    }
    fn offset(&self, p: &Prog) -> Db {
        p.offset.map_or_else(|| self.set.program(&p.key).offset, |o| o.0)
    }
    fn night(&self) -> bool {
        self.set.night_now(base::win::minute_of_day())
    }
    /// People talk to each other in it.
    fn calls(&self, p: &Prog) -> bool {
        self.set.sound.call_programs.iter().any(|c| c.eq_ignore_ascii_case(p.key.file()))
    }
    fn plan(&self, p: &Prog) -> Plan {
        let l = &self.set.loud;
        let game = self.game(p);
        let kind = match p.kind {
            Kind::Pings => Kind::Pings,
            _ if game && l.games_keep_moments => Kind::Game,
            Kind::Game => Kind::Other,
            k => k,
        };
        let room = match kind {
            _ if l.night.calmer && self.night() => ROOM_AT_NIGHT,
            Kind::Game => ROOM_GAMES,
            _ => ROOM,
        };
        let calls = self.calls(p);
        let voice = l.voices_first > 0.0 && calls;
        // How the quiet and loud parts of a song are held is no question for a friend's voice.
        let (songs, known) = if calls { (Songs::Today, false) } else { (l.songs, l.known) };
        // The highest level also holds for a program that is left alone. Where there is none, nobody touches it.
        let alone = self.exempt(p);
        let most = |s: &&Sess| self.outs.iter().any(|o| o.dev.id == s.output && self.ceiling(o).is_some());
        let held = !alone || self.sessions.iter().filter(|s| s.program == p.id).any(|s| most(&s));
        Plan {
            on: self.on() && held,
            alone: self.on() && alone,
            kind,
            even: l.even && !alone,
            guard: l.guard,
            soft: l.soft_start && l.guard,
            offset: self.offset(p),
            under: if kind == Kind::Pings { l.pings_lower } else { 0.0 },
            softer: if l.gentle && l.even && !alone { p.softer.unwrap_or(SOFTER) } else { 0.0 },
            songs,
            known,
            room,
            lower: p.lower.map_or(0.0, |d| -d.abs()),
            plain: self.compare,
            muted: p.muted,
            voice,
            calls,
        }
    }
    /// Where everything lands at an output, and how far the limits take that down. Evening out is what holds the number the person has picked.
    /// While that's off, every program is as loud as it wants, and only the highest level and the night count.
    fn reach(&self, o: &Out) -> Reach {
        let r = self.picked(o);
        Reach { limit: (if self.set.loud.even { r.limit.0 } else { f32::INFINITY }, r.limit.1), ..r }
    }
    /// The same with that number, also while nothing holds it.
    fn picked(&self, o: &Out) -> Reach {
        let (p, none) = (self.mem.outputs.get(&o.dev.id).copied().unwrap_or_default(), f32::INFINITY);
        Reach {
            ear: self.ear(o),
            common: self.set.loud.target + self.raise(&o.dev.id),
            limit: (p.limit.or(self.mem.limit).unwrap_or(none), p.high.unwrap_or(o.down)),
            most: p.under.unwrap_or((none, o.down)),
            slow: o.slow.map_or(none, |(from, since)| from + CLIMB * ((now() - since).max(0.0) / 1000.0) as f32),
        }
    }
    /// Keeps up from which volume the limits of an output are reckoned: the highest it has stood at since they count. When the highest level
    /// is raised or the night is over, everything comes back slowly.
    fn reckon(&mut self, i: usize) {
        let (was, down, ceiling) = (self.reach(&self.outs[i]), self.outs[i].down, self.ceiling(&self.outs[i]));
        let p = self.mem.outputs.entry(self.outs[i].dev.id.clone()).or_default();
        let old = (p.high, p.under);
        p.high = Some(p.high.map_or(down, |h| h.max(down)));
        p.under = ceiling.map(|c| p.under.filter(|u| (u.0 - c).abs() < 0.01).map_or((c, down), |u| (u.0, u.1.max(down))));
        let new = (p.high, p.under);
        if new != old {
            self.keep_soon();
        }
        let is = self.reach(&self.outs[i]);
        let free = Reach { slow: f32::INFINITY, ..is }.land();
        if is.slow + 0.01 < free {
            return;
        }
        self.outs[i].slow = None;
        if old.1.is_some() && old.1.map(|u| u.0) != new.1.map(|u| u.0) && free > was.land() + 0.5 {
            say!("loud", "a limit is over or higher now, so everything comes back up by {:.0} dB, {CLIMB:.0} a second", free - was.land());
            self.outs[i].slow = Some((was.land(), now()));
        }
    }
    /// What was learned is written in a moment, because it's about a limit.
    fn keep_soon(&mut self) {
        self.mem_dirty = true;
        self.soon = self.soon.min(now() + 1000.0);
    }
    /// Tells the watching thread and the gate where everything lands from now on.
    fn reaches(&mut self) {
        let mut gate = HashMap::new();
        for i in 0..self.outs.len() {
            let r = self.reach(&self.outs[i]);
            let (id, old) = (self.outs[i].dev.id.clone(), self.outs[i].sent);
            gate.insert(self.outs[i].dev.full.clone(), r);
            if old == Some(r) {
                continue;
            }
            self.outs[i].sent = Some(r);
            self.guard.put(Order::Reach(id.clone(), r));
            self.changed = true;
            // What the person has just put somewhere by hand was meant beside all the others.
            let by = old.map_or(0.0, |o| r.land() - o.land());
            let here = |p: &&mut Prog| (p.chosen.is_some() || p.hand.is_some()) && self.sessions.iter().any(|s| s.program == p.id && s.output == id);
            for p in self.programs.iter_mut().filter(here).filter(|_| by.abs() > 0.01) {
                p.chosen = p.chosen.map(|c| (c.0 + by, c.1));
                p.hand = p.hand.map(|(before, from, at)| (if let Before::Place(x) = before { Before::Place(x + by) } else { before }, from + by, at));
            }
        }
        *self.gate.outs.write().unwrap_or_else(|e| e.into_inner()) = gate;
        let on = self.on();
        let less: Vec<(String, Db)> = self.outs.iter().map(|o| (o.dev.id.clone(), o.sent.filter(|_| on && self.in_use(o)).map_or(0.0, |r| r.less()))).collect();
        for (id, less) in less {
            let Some(p) = self.mem.outputs.get_mut(&id) else { continue };
            if (p.less - less).abs() > 0.3 || less == 0.0 && p.less != 0.0 {
                p.less = less;
                self.keep_soon();
            }
        }
    }
    /// The limits of this output are reckoned from the volume it has right now.
    fn from_here(&mut self, i: usize) {
        let (down, ceiling) = (self.outs[i].down, self.ceiling(&self.outs[i]));
        self.outs[i].slow = None;
        let p = self.mem.outputs.entry(self.outs[i].dev.id.clone()).or_default();
        (p.high, p.under) = (Some(down), ceiling.map(|c| (c, down)));
        self.keep_soon();
    }
    /// Tells the watching thread whatever is different now.
    fn plans(&mut self) {
        (0..self.outs.len()).for_each(|i| self.reckon(i));
        self.reaches();
        let mut known = HashMap::new();
        for i in 0..self.programs.len() {
            let plan = self.plan(&self.programs[i]);
            let p = &mut self.programs[i];
            let level = p.live.heard().filter(|_| !p.live.faint.load(Relaxed)).or_else(|| self.mem.programs.get(&p.key).map(|k| k.lufs));
            known.insert(p.exe.to_string_lossy().to_lowercase(), (plan, level));
            if p.plan != Some(plan) {
                for s in self.sessions.iter_mut().filter(|s| s.program == p.id) {
                    match (p.plan.map(|x| x.on), plan.on) {
                        (Some(true), false) => s.left_at = s.slider.noted().map(|o| o.volume),
                        // Lower than we left it: the person did that in the meantime, or somebody is talking and holds it down.
                        (Some(false), true) if s.slider.now().is_ok_and(|n| s.left_at.is_none_or(|l| n.volume < l * 0.95)) => s.since = now(),
                        _ => {}
                    }
                }
                p.plan = Some(plan);
                let known = self.mem.programs.get(&p.key).map(|k| k.lufs);
                self.guard.put(Order::Program { id: p.id, plan, known, live: p.live.clone() });
                self.changed = true;
            }
        }
        // Programs that were here before, too, so that their next start is right from the first moment.
        *self.gate.known.write().unwrap_or_else(|e| e.into_inner()) = known;
        let l = &self.set.loud;
        let room = if l.night.calmer && self.night() { ROOM_AT_NIGHT } else { ROOM };
        let new = Plan { on: self.on(), alone: false, kind: Kind::Other, even: l.even, guard: l.guard, soft: l.soft_start && l.guard, offset: 0.0, under: 0.0, softer: 0.0, songs: l.songs, known: l.known, room, lower: 0.0, plain: self.compare, muted: None, voice: false, calls: false };
        *self.gate.new.write().unwrap_or_else(|e| e.into_inner()) = Some(new);
        let hush: Db = if self.hush { -40.0 } else { 0.0 };
        self.gate.hush.store(hush.to_bits(), Relaxed);
        self.gate.on.store(self.on(), Relaxed);
        self.guard.put(Order::Voices(l.voices_first));
    }

    // ------------------------------------------------------------ the volume of the output

    /// The highest allowed volume, by the person's ceiling and the night's. Headphones have one also when nobody has set it.
    fn ceiling(&self, o: &Out) -> Option<Db> {
        let c = self.set.highest(&o.dev.id, self.headphones(o));
        let n = self.night().then_some(self.set.loud.night.ceiling);
        match (c, n) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
    /// Does anything keep to the limits? Before the first run is done nobody's slider is ours, but our own clips do.
    fn holds(&self) -> bool {
        self.on() || !self.set.set_up
    }
    /// How loud everything lands here right now, in dB at the ear.
    fn lands(&self, o: &Out) -> Db {
        let r = self.reach(o);
        (if self.holds() { r.land() } else { r.common }) + r.ear.at_zero(o.down)
    }
    /// The person has picked this many dB here, and nothing lands above that from now on. Windows' volume is theirs: it only goes up, and
    /// only when it couldn't be reached otherwise.
    fn wanted(&mut self, i: usize, db: Db) {
        if !db.is_finite() {
            return;
        }
        let o = &self.outs[i];
        let (id, from) = (o.dev.id.clone(), o.volume);
        let db = db.min(self.ceiling(o).unwrap_or(f32::INFINITY)).min(self.loudest(o)).max(0.0);
        let ear = self.ear(o);
        let mut aim = ear.aim(db, self.set.loud.target);
        if self.set.loud.volume_moves_limit && self.evening() && aim.volume > HOME.max(o.volume) {
            // Not higher than home. The common target makes up for what's missing there.
            let volume = HOME.max(o.volume);
            aim = Aim { volume, down: ear.down(volume), raise: aim.raise + aim.down - ear.down(volume) };
        }
        // Our own way back up may still be to come, and that's far enough then.
        let back = self.coming_up.iter().find(|u| u.id == id).and_then(|u| u.end).or(self.mem.outputs.get(&id).and_then(|p| p.handed_back).map(|x| x.0));
        let up = aim.down > back.filter(|_| self.on()).map_or(o.down, |v| ear.down(v).max(o.down)) + 0.05;
        let raise = aim.raise.clamp(0.0, self.most_raise(o, aim.down));
        let nobody = self.set.set_up && !self.evening();
        self.from_here(i);
        self.mem.limit = Some(db);
        let p = self.mem.outputs.entry(id.clone()).or_default();
        p.limit = Some(db);
        if nobody {
            // Nothing holds the number, so Windows' volume is the only thing that can follow.
            self.loudness(i, db);
        } else {
            p.raise = raise;
            if up {
                // First the limit, as it will be reckoned up there. Then the volume.
                (p.high, p.under) = (Some(aim.down), p.under.map(|u| (u.0, aim.down)));
                self.plans();
                self.turn(i, aim);
            }
        }
        self.from_here(i);
        self.plans();
        self.changed = true;
        let to = self.outs[i].volume;
        // The event is about the output the person hears.
        if !same(from, to) && Some(&id) == self.heard.as_ref() {
            (self.tell)(Event::Loud(LoudEvent::Volume { from, to, by: By::Us }));
        }
    }
    /// "A little louder" while every program is as loud as it wants: only Windows' volume can follow. The number that was picked stays.
    fn by_volume(&mut self, i: usize, by: Db) {
        let o = &self.outs[i];
        let (id, from, ear, raise) = (o.dev.id.clone(), o.volume, self.ear(o), self.raise(&o.dev.id));
        let down = (o.down + by).clamp(ear.down(LOWEST), 0.0);
        self.turn(i, Aim { down, volume: ear.volume(down), raise });
        let to = self.outs[i].volume;
        if !same(from, to) && Some(&id) == self.heard.as_ref() {
            (self.tell)(Event::Loud(LoudEvent::Volume { from, to, by: By::Us }));
        }
    }
    /// As if nobody had ever picked anything here, and Windows' volume where everything lands at this many dB.
    fn no_limit(&mut self, i: usize, db: Db) {
        self.mem.limit = None;
        self.mem.outputs.entry(self.outs[i].dev.id.clone()).or_default().limit = None;
        self.from_here(i);
        if db.is_finite() && (self.lands(&self.outs[i]) - db).abs() > 0.3 {
            let top = self.ceiling(&self.outs[i]).unwrap_or(f32::INFINITY);
            self.loudness(i, db.min(top));
            self.from_here(i);
        }
        self.plans();
        self.changed = true;
    }
    fn turn(&mut self, i: usize, aim: Aim) {
        let o = &self.outs[i];
        if self.ear(o).curve { o.dev.set_volume(aim.volume) } else { o.dev.set_level(aim.down) };
        self.read_volume(i);
    }
    /// Somebody else has set a volume, and it's taken back. The limits are reckoned as if it had never been there.
    fn back_to(&mut self, i: usize, volume: f32) {
        self.outs[i].dev.set_volume(volume);
        let (_, _, high, under) = self.outs[i].before;
        let p = self.mem.outputs.entry(self.outs[i].dev.id.clone()).or_default();
        (p.high, p.under) = (high, under);
        self.read_volume(i);
    }
    /// Sets volume and target of an output so that programs land at this many dB at the ear.
    fn loudness(&mut self, i: usize, db: Db) {
        let o = &self.outs[i];
        let ear = self.ear(o);
        let aim = ear.aim(db, self.set.loud.target);
        let id = o.dev.id.clone();
        self.turn(i, aim);
        let raise = aim.raise.min(self.most_raise(&self.outs[i], self.outs[i].down));
        let place = self.mem.outputs.entry(id).or_default();
        if place.raise != raise {
            place.raise = raise;
            self.mem_dirty = true;
        }
        self.plans();
        self.changed = true;
    }
    fn read_volume(&mut self, i: usize) {
        let Ok((v, db, m)) = self.outs[i].dev.volume() else { return };
        let ear = self.ear(&self.outs[i]);
        let o = &mut self.outs[i];
        (o.volume, o.muted) = (v, m);
        o.down = if ear.curve { ear.down(v) } else { db };
        let id = o.dev.id.clone();
        let other = self.settle_raise(&id);
        self.level(&id);
        self.reckon(i);
        if other || self.outs[i].sent != Some(self.reach(&self.outs[i])) {
            self.plans();
        }
    }
    fn volume_said(&mut self, output: &str, volume: f32, muted: bool, ours: bool, signs: Signs) {
        let t = now();
        let Some(i) = self.outs.iter().position(|o| o.dev.id == output) else { return };
        let from = self.outs[i].volume;
        if t - self.outs[i].before.0 > 400.0 {
            let p = self.mem.outputs.get(output).copied().unwrap_or_default();
            self.outs[i].before = (t, from, p.high, p.under);
        }
        let start = self.outs[i].before.1;
        let lands = self.set.loud.volume_moves_limit.then(|| self.lands(&self.outs[i]));
        self.read_volume(i);
        self.changed = true;
        if ours {
            self.outs[i].ours = t;
        }
        if ours || !in_front() {
            return;
        }
        let hand = signs.volume_key || signs.front == Front::Mixer && (signs.mouse || signs.idle < 0.7);
        // Also when nothing else of ours is on. Headphones round to steps of their own, up to three percent. Below the limit it's the person
        // or their headphones, unless it's exactly what they came with.
        let up = |a: &&Arrival| volume > a.limit.min(from) + 0.035 && (volume > a.limit + 0.035 || (volume - a.came).abs() < 0.02);
        if let Some(limit) = self.outs[i].arrival.as_ref().filter(up).map(|a| a.limit) {
            // Somebody may have asked for less in the meantime.
            let back = limit.min(from);
            let (now, most) = (volume * 100.0, back * 100.0);
            if !hand {
                say!("loud", "the headphones went up to {now:.0} % by themselves right after they came, so down to {most:.0} % again");
                return self.back_to(i, back);
            }
            say!("loud", "the headphones have just come and are turned up to {now:.0} % by hand, so that's right");
            self.outs[i].arrival = None;
        }
        if same(from, volume) && self.outs[i].muted == muted {
            return;
        }
        // Headphones with a radio answer our number with their own next step. That's nobody's change.
        if self.outs[i].dev.bluetooth && !hand && t - self.outs[i].ours < 1500.0 && (volume - from).abs() < 0.035 {
            return;
        }
        if self.on() {
            // Headphones have keys of their own, and a swipe there leaves no trace in Windows. Others have a wheel, which makes many small
            // steps. A jump is one big one.
            let could_be = self.outs[i].dev.bluetooth || volume - from < 0.149;
            if self.set.loud.undo_jumps && volume - start >= 0.149 && signs.idle > 2.0 && !hand && !could_be {
                let would = self.lands(&self.outs[i]);
                self.back_to(i, start);
                let kept = self.lands(&self.outs[i]);
                say!("loud", "the volume jumped from {:.0} % to {:.0} % and nobody touched it, so it goes back", start * 100.0, volume * 100.0);
                if self.is_for_ears(output) && would > kept + 3.0 {
                    self.caught(Caught { at: SystemTime::now(), program: ProgramKey::default(), name: self.outs[i].dev.name.clone(), kind: CaughtKind::VolumeJump, would_be: would, kept_at: kept });
                }
                (self.tell)(Event::Loud(LoudEvent::Volume { from: start, to: volume, by: By::Unknown }));
                return;
            }
            let raise = self.raise(output);
            let left = raise_after(raise, from, volume);
            if left != raise {
                self.mem.outputs.entry(output.into()).or_default().raise = left;
                self.mem_dirty = true;
                self.plans();
            }
        }
        // A swipe on the headphones comes without any key or mouse.
        let by = if hand || signs.idle < 2.0 || self.outs[i].dev.bluetooth || (volume - start).abs() < 0.149 { By::Person } else { By::Unknown };
        (self.tell)(Event::Loud(LoudEvent::Volume { from, to: volume, by }));
        if let Some(lands) = lands.filter(|_| by == By::Person && self.evening() && Some(i) == self.heard_out()) {
            self.swiped(i, from, volume, hand, lands);
        }
    }
    /// One press of a volume key is 2 % of Windows' volume, and that's one dB. A swipe on the stem is 6 %, and that's two.
    /// `lands` is how loud everything was before it.
    fn swiped(&mut self, i: usize, from: f32, to: f32, hand: bool, lands: Db) {
        let (t, o) = (now(), &self.outs[i]);
        // Somebody who pulls it down to 0 % wants silence. And headphones that have just come only say where they stand.
        if to < 0.005 || from < 0.005 || !hand && (o.arrival.is_some() || t - o.came < JUST_CAME) {
            self.outs[i].swipe = None;
            return;
        }
        let way = (to - from).abs();
        let by = if way < 0.035 { 1.0 } else { (way / 0.03).round() } * (to - from).signum();
        let old = o.swipe.unwrap_or(Swipe { home: from.min(HOME), lands, by: 0.0, at: t, half: false });
        self.outs[i].swipe = Some(Swipe { by: old.by + by, at: t + CALM, half: false, ..old });
    }
    /// Volumes that are on their way home. Also one that is too high for a swipe upwards. Tells when it wants to be asked again.
    fn swipes(&mut self, t: f64) -> f64 {
        let Some(i) = self.heard_out().filter(|_| self.evening()) else {
            self.outs.iter_mut().for_each(|o| o.swipe = None);
            return f64::INFINITY;
        };
        for (k, o) in self.outs.iter_mut().enumerate() {
            o.swipe = o.swipe.filter(|_| k == i);
        }
        let o = &self.outs[i];
        if o.swipe.is_none() && o.volume > HOME + 0.01 && o.arrival.is_none() && self.coming_up.is_empty() && self.raise_back.is_empty() && self.picked(o).limit.0.is_finite() {
            let calm = o.before.0.max(o.came).max(o.ours) + 1000.0;
            if t < calm {
                return calm;
            }
            self.outs[i].swipe = Some(Swipe { home: HOME, lands: self.lands(o), by: 0.0, at: t, half: false });
        }
        let Some(s) = self.outs[i].swipe else { return f64::INFINITY };
        if t < s.at {
            return s.at;
        }
        let o = &self.outs[i];
        let (id, ear, ceiling, up, bluetooth) = (o.dev.id.clone(), self.ear(o), self.ceiling(o), s.home > o.volume + 0.004, o.dev.bluetooth);
        let db = (s.lands + s.by).max(ear.quietest(self.set.loud.target)).min(ceiling.unwrap_or(f32::INFINITY));
        if !s.half {
            if up {
                // First everything goes down to the new limit, as it's reckoned when the volume is home.
                let down = ear.down(s.home);
                self.mem.limit = Some(db);
                let p = self.mem.outputs.entry(id).or_default();
                (p.limit, p.high, p.under) = (Some(db), Some(down), ceiling.map(|c| (c, down)));
                self.plans();
            } else if o.volume > s.home + 0.004 {
                o.dev.set_volume(s.home);
                self.read_volume(i);
            }
            let at = t + if !up && bluetooth { 300.0 } else { 40.0 };
            self.outs[i].swipe = Some(Swipe { half: true, at, ..s });
            return at;
        }
        self.outs[i].swipe = None;
        if up {
            self.outs[i].dev.set_volume(s.home);
            self.read_volume(i);
        }
        self.wanted(i, db);
        say!("loud", "the volume was turned by hand, and that moves the limit by {:+.0} dB to {db:.0}", s.by);
        f64::INFINITY
    }
    /// Headphones came: not louder than the person allows, and that for a moment. Also before the first run is done, during a rest and with
    /// everything else switched off: it only ever turns down. A pair for which somebody has picked a number stays where Windows has it,
    /// because the limit takes care of it, unless they have also set a start volume for this one pair by hand. But a limit only holds while
    /// we do anything at all. `first`: for tests, as if nobody had picked anything.
    fn arrived(&mut self, id: &str, first: bool) {
        let Some(i) = self.outs.iter().position(|o| o.dev.id == id) else { return };
        let at = self.outs[i].volume * 100.0;
        if !self.headphones(&self.outs[i]) {
            return say!("loud", "it came at {at:.0} % and is left as it is: no headphones");
        }
        let address = self.outs[i].dev.address;
        let held = !first && self.mem.outputs.get(id).is_some_and(|p| p.limit.is_some()) && address.is_none_or(|a| self.set.pair(a).start_volume.is_none());
        if held && self.evening() {
            return say!("loud", "headphones came at {at:.0} %, left as they are: they have a limit of their own");
        }
        let Some(limit) = self.set.start_volume(address).map(f32::from) else {
            return say!("loud", "headphones came at {at:.0} %, left as they are: the gentle start is off");
        };
        if !in_front() {
            return say!("loud", "headphones came at {at:.0} %, left as they are: somebody else is at this PC");
        }
        self.outs[i].arrival = Some(Arrival { since: now(), limit: limit / 100.0, came: self.outs[i].volume });
        if at <= limit + 0.5 {
            return say!("loud", "headphones came at {at:.0} %, left as they are: {limit:.0} % is allowed");
        }
        let done = self.outs[i].dev.set_volume(limit / 100.0);
        say!("loud", "headphones came at {at:.0} %, they start at {limit:.0} %{}", if done { "" } else { ", but Windows didn't take it" });
        self.read_volume(i);
        if held {
            // Only because no limit holds just now. As soon as it does, the volume goes back to where Windows had it.
            let (note, on) = (Some((at / 100.0, self.outs[i].volume)), self.on());
            let p = self.mem.outputs.entry(id.into()).or_default();
            if on { p.evened = note } else { p.handed_back = note }
            self.keep_soon();
        }
    }

    // ------------------------------------------------------------ sliders back

    /// Are the sliders lower than the person had them, so that everything lands at one loudness?
    fn evening(&self) -> bool {
        self.on() && self.set.loud.even
    }
    /// Giving the sliders back makes everything louder at once. So each output goes down first, by as much as the loudest
    /// program that plays there will rise.
    fn give_volume(&mut self, why: Back) {
        if !in_front() {
            return;
        }
        let ids: Vec<String> = self.outs.iter().filter(|o| self.in_use(o)).map(|o| o.dev.id.clone()).collect();
        let down: Vec<bool> = ids.iter().filter_map(|id| self.give_volume_of(id, why)).collect();
        self.wait_for_volume(&down);
    }
    /// Everything goes back to the person's own in a moment. Also tells by how much the output they hear went down for it.
    fn give_all(&mut self) {
        let was = self.heard_out().map(|i| self.outs[i].down);
        self.give_volume(Back::All);
        let down = was.zip(self.heard_out()).map_or(0.0, |(was, i)| was - self.outs[i].down);
        if down > 0.5 {
            (self.tell)(Event::Loud(LoudEvent::HandedBack { down }));
        }
    }
    /// Until the new volume counts. Headphones get it by radio. `down` says for each output that was changed whether it's one of those.
    fn wait_for_volume(&self, down: &[bool]) {
        if !down.is_empty() {
            std::thread::sleep(Duration::from_millis(if down.contains(&true) { 300 } else { 25 }));
        }
    }
    /// One output. `None` = it stays, `Some(true)` = it went down, and it's a pair of headphones with a radio.
    fn give_volume_of(&mut self, id: &str, why: Back) -> Option<bool> {
        let id = id.to_string();
        let i = self.outs.iter().position(|o| o.dev.id == id)?;
        let at = self.outs[i].volume;
        let p = self.mem.outputs.entry(id.clone()).or_default();
        // We have only just begun and the output is still where our last end left it: then it's right already.
        let there = |x: &(f32, f32)| (at - x.1).abs() <= 0.015;
        if why == Back::Evened {
            p.evened = p.evened.or(p.handed_back.take_if(|x| there(x)));
        }
        if (if why == Back::Evened { p.evened } else { p.handed_back }).is_some_and(|x| there(&x)) {
            return None;
        }
        let r = self.reach(&self.outs[i]);
        // What held until now, and what holds from now on.
        let was = self.outs[i].sent.unwrap_or(r);
        let rise = |playing: bool| {
            self.sessions
                .iter()
                .filter(|s| s.output == id)
                .filter_map(|s| {
                    // Also one that is on its way up because it's left alone from now on: it would be there at once.
                    let p = self.programs.iter().find(|p| p.id == s.program && p.plan.is_some_and(|x| x.on || x.alone && s.slider.noted().is_some()))?;
                    let level = p.live.heard()?;
                    (!playing || p.live.playing.load(Relaxed)).then_some(())?;
                    let rise = s.slider.rise()?;
                    // With only evening out switched off, the highest level still holds it.
                    let held = if why == Back::Evened { to_db(s.slider.noted()?.volume) - (self.plan(p).top(&r) - level) } else { 0.0 };
                    Some(rise - held.max(0.0))
                })
                .reduce(f32::max)
        };
        // When nothing of ours plays, the programs that are open count: one of them will play next. A program that is left alone gets
        // quieter then, too, and that's the harmless direction.
        let sliders = if why == Back::Shutdown { 0.0 } else { rise(true).or_else(|| rise(false)).unwrap_or(0.0) };
        // And whoever comes later finds no limit any more.
        let rise = sliders.max(if why == Back::Evened { r.land() - was.land() } else { was.less() });
        if rise < 0.5 {
            return None;
        }
        let end = self.coming_up.iter().position(|u| u.id == id).and_then(|u| self.coming_up.remove(u).end);
        let o = &self.outs[i];
        let (from, ear) = (o.volume, self.ear(o));
        if ear.curve { o.dev.set_volume(ear.volume(o.down - rise)) } else { o.dev.set_level(o.down - rise) };
        let bluetooth = o.dev.bluetooth;
        self.read_volume(i);
        let to = self.outs[i].volume;
        self.raise_back.retain(|r| r.1 != id);
        let (p, note) = (self.mem.outputs.entry(id).or_default(), Some((end.unwrap_or(from), to)));
        if why == Back::Evened { p.evened = note } else { p.handed_back = note }
        self.save();
        say!("loud", "sliders go back, so the output goes down by {rise:.1} dB first: {:.0} % to {:.0} %", from * 100.0, to * 100.0);
        (self.tell)(Event::Loud(LoudEvent::Volume { from, to, by: By::Us }));
        Some(bluetooth)
    }
    /// Every program lands somewhere else from now on, but nothing gets louder or quieter by it: the output takes the difference.
    /// `was` is how loud each output was.
    fn keep_loudness(&mut self, was: &[(String, Db)]) {
        if !in_front() {
            return self.plans();
        }
        let (mut down, mut up) = (vec![], vec![]);
        for (id, db) in was {
            let Some(i) = self.outs.iter().position(|o| o.dev.id == *id) else { continue };
            let (o, ear) = (&self.outs[i], self.ear(&self.outs[i]));
            // A limit may hold everything where it was, whatever the target is.
            if (self.lands(o) - db).abs() <= 0.3 {
                continue;
            }
            let aim = ear.aim(*db, self.set.loud.target);
            let (from, by_radio) = (o.volume, o.dev.bluetooth);
            let by = aim.down - o.down;
            if by.abs() > 0.3 {
                say!("loud", "all programs land somewhere else from now on, so the output goes {} by {:.1} dB{}", if by < 0.0 { "down" } else { "up" }, by.abs(), if by < 0.0 { " first" } else { " afterwards" });
            }
            if aim.down < o.down - 0.3 {
                if ear.curve { o.dev.set_volume(aim.volume) } else { o.dev.set_level(aim.down) };
                self.read_volume(i);
                (self.tell)(Event::Loud(LoudEvent::Volume { from, to: self.outs[i].volume, by: By::Us }));
                down.push(by_radio);
            } else if aim.down > o.down + 0.3 {
                // First the programs go down, then the output comes up.
                up.push(Up { id: id.clone(), begun: now() + 250.0, from: o.down, to: aim.down, at: from, end: None });
            }
            let raise = aim.raise.min(self.most_raise(&self.outs[i], aim.down));
            let place = self.mem.outputs.entry(id.clone()).or_default();
            if place.raise != raise {
                place.raise = raise;
                self.mem_dirty = true;
            }
        }
        self.wait_for_volume(&down);
        self.plans();
        for u in up {
            self.coming_up.retain(|x| x.id != u.id);
            self.coming_up.push(u);
        }
    }
    /// The other way round: the programs are turned down again, so the output gets back the volume the person had picked with
    /// us. Otherwise every restart would make everything quieter. A moment later, when all sliders are where they belong.
    fn take_volume_back(&mut self, id: &str) {
        let Some(p) = self.mem.outputs.get(id) else { return };
        if (self.on() && p.handed_back.is_some() || self.evening() && p.evened.is_some()) && !self.raise_back.iter().any(|r| r.1 == id) {
            self.raise_back.push((now() + 700.0, id.into()));
        }
    }
    fn volumes_back(&mut self) {
        let all: Vec<String> = self.outs.iter().map(|o| o.dev.id.clone()).collect();
        all.iter().for_each(|id| self.take_volume_back(id));
    }
    fn volume_back(&mut self, id: &str) {
        if !self.on() {
            return;
        }
        if !in_front() {
            // Later, when this person is back.
            return self.raise_back.push((now() + 60_000.0, id.into()));
        }
        let Some(i) = self.outs.iter().position(|o| o.dev.id == id) else { return };
        let evening = self.evening();
        let Some(p) = self.mem.outputs.get_mut(id) else { return };
        let rest = p.handed_back.is_some();
        let note = match (p.handed_back.take(), p.evened.filter(|_| evening)) {
            // One after the other: evening out was off before the rest, and is on since then.
            (Some((from, to)), Some((more, at))) if (from - at).abs() <= 0.015 => {
                p.evened = None;
                Some((more, to))
            }
            (Some(x), _) => Some(x),
            (None, x) => {
                p.evened = p.evened.filter(|_| x.is_none());
                x
            }
        };
        let Some((from, to)) = note else { return };
        self.save();
        let o = &self.outs[i];
        // Headphones round to their own steps. More than that, and the person moved it in the meantime: then it stays, and the limits count
        // from there. Reckoned from where it was before our own way down, everything would be much too quiet.
        if (o.volume - to).abs() > 0.015 {
            say!("loud", "the volume was moved while we were away, it stays at {:.0} %", o.volume * 100.0);
            if rest {
                self.from_here(i);
            } else if let Some(l) = self.mem.outputs.get(id).and_then(|p| p.limit).or(self.mem.limit) {
                // Evening out was off, and nobody held the number. Now it counts as if it had just been picked.
                return self.wanted(i, l);
            } else {
                // The highest level held all the time, and it still counts from where it did.
                let down = self.outs[i].down;
                self.mem.outputs.entry(id.into()).or_default().high = Some(down);
                self.keep_soon();
            }
            return self.plans();
        }
        // Headphones that just came start gently, whatever they had.
        let from = o.arrival.as_ref().map_or(from, |a| from.min(a.limit));
        if from > o.volume {
            say!("loud", "the programs are turned down again, so the output goes back from {:.0} % to {:.0} %", o.volume * 100.0, from * 100.0);
            let ear = self.ear(o);
            // Slowly, when anything can be heard there: a program that is left alone would jump otherwise. At once when nothing plays.
            let begun = if o.dev.peak().is_ok_and(|p| p > 1e-4) { now() } else { f64::NEG_INFINITY };
            let up = Up { id: id.into(), begun, from: ear.down(o.volume), to: ear.down(from), at: o.volume, end: Some(from) };
            (self.tell)(Event::Loud(LoudEvent::Volume { from: o.volume, to: from, by: By::Us }));
            self.coming_up.retain(|u| u.id != id);
            self.coming_up.push(up);
        }
    }
    /// The next small step of the outputs that are on their way up.
    fn come_up(&mut self, t: f64) {
        for mut u in std::mem::take(&mut self.coming_up) {
            let Some(i) = self.outs.iter().position(|o| o.dev.id == u.id) else { continue };
            // Headphones round to their own steps.
            if (self.outs[i].volume - u.at).abs() > 0.015 {
                continue;
            }
            if !self.on() || !in_front() {
                // Cut off by a rest. After that it goes on to the same place.
                if let Some(end) = u.end {
                    self.mem.outputs.entry(u.id.clone()).or_default().handed_back = Some((end, self.outs[i].volume));
                    self.mem_dirty = true;
                }
                continue;
            }
            let k = ((t - u.begun) / UP).min(1.0) as f32;
            if k <= 0.0 {
                self.coming_up.push(u);
                continue;
            }
            let ear = self.ear(&self.outs[i]);
            let down = u.from + (u.to - u.from) * k;
            match u.end {
                Some(end) if k >= 1.0 => self.outs[i].dev.set_volume(end),
                Some(end) => self.outs[i].dev.set_volume(ear.volume(down).clamp(u.at.min(end), end)),
                None if ear.curve => self.outs[i].dev.set_volume(ear.volume(down)),
                None => self.outs[i].dev.set_level(down),
            };
            self.read_volume(i);
            u.at = self.outs[i].volume;
            self.changed = true;
            if k < 1.0 {
                self.coming_up.push(u);
            }
        }
    }
    /// Whatever somebody has just moved is judged now. The sliders are let go in a moment, and what a voice program holds down has to be
    /// known until then, or its place would be taken for the person's.
    fn judge_now(&mut self) {
        if !self.moved.is_empty() {
            self.somebody_moved();
        }
        for s in &mut self.sessions {
            // Back where we had it: over. Anywhere else on the way up: it stays held, and so does the note.
            if s.held.and_then(|h| h.up).is_some_and(|(exact, _)| s.slider.is_back(exact)) {
                s.slider.held(None);
                s.held = None;
            }
        }
    }
    fn stop(&mut self) {
        // Everything here waits for Windows' sound service. With a full processor that can take seconds, and then the log should say where.
        let mut t = now();
        let mut slow = |what: &str| {
            let ms = now() - std::mem::replace(&mut t, now());
            if ms > 400.0 {
                say!("loud", "{what} took {ms:.0} ms");
            }
        };
        self.judge_now();
        let restart = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0 && self.set.app.start_with_windows == Some(true) && self.on();
        self.gate.on.store(false, Relaxed);
        let (send, wait) = sync_channel(1);
        if restart {
            self.give_volume(Back::Shutdown);
            self.guard.put(Order::Leave(send));
        } else {
            if self.on() {
                self.give_all();
            }
            self.guard.put(Order::GiveBack(send));
        }
        slow("turning the outputs down before the end");
        // From here on nobody has to clean up after us.
        self.mem.outputs.values_mut().for_each(|p| p.less = 0.0);
        let n = wait.recv_timeout(Duration::from_millis(1500)).unwrap_or(0);
        slow("giving the sliders back");
        // Whatever the watching thread didn't have.
        if !restart {
            for s in &self.sessions {
                s.slider.give_back();
            }
        }
        // What a former run has left low and we haven't even seen yet, because the end came too soon after the beginning.
        let n = n + if restart { 0 } else { crate::left_behind(&self.keep, &mut self.mem) };
        slow("looking for sliders that were left low");
        say!("loud", "stopped, {n} sliders are back{}", if restart { ", the others stay low until we are back with Windows" } else { "" });
        let parts: Vec<(String, String)> = self.outs.iter().map(|o| (o.dev.id.clone(), o.dev.part.clone())).collect();
        self.clerk.put(Job::Registry { parts, low: restart });
        self.clerk.put(Job::Originals);
        self.save();
        self.sessions.clear();
        self.outs.clear();
        self.devices = None;
    }

    // ------------------------------------------------------------ messages

    fn post(&mut self, p: Post) {
        match p {
            Post::Cmd(c) => self.cmd(c),
            Post::Said(s) => self.said(s),
            Post::Note(n) => self.note(n),
            Post::GuardAgain => {
                for p in &mut self.programs {
                    p.plan = None;
                }
                self.plans();
                for s in &self.sessions {
                    if let Some(o) = self.outs.iter().find(|o| o.dev.id == s.output) {
                        let (id, pid) = (s.id.clone(), s.slider.session.pid);
                        self.guard.put(Order::Voice { id, program: s.program, pid, output: o.dev.clone(), reach: self.reach(o), slider: s.slider.clone(), playing: s.playing, born: false, glide: false });
                    }
                }
                self.outs.iter().for_each(|o| self.level(&o.dev.id));
                self.guard.put(Order::Hush(self.hush));
                self.guard.put(Order::Watch(self.watch));
            }
            Post::Looked { output, spatial, equalizer } => {
                if let Some(o) = self.outs.iter_mut().find(|o| o.dev.id == output) {
                    if (&o.spatial, o.equalizer) != (&spatial, equalizer) {
                        say!("loud", "Windows' own effects on this output: {}{}", spatial.as_deref().unwrap_or("no spatial sound"), if equalizer { ", loudness equalization" } else { "" });
                        (o.spatial, o.equalizer) = (spatial, equalizer);
                        self.changed = true;
                        self.level(&output);
                    }
                }
            }
            Post::Taped(true) => self.failed.1 += 1,
            Post::Taped(false) => {
                self.failed.0 += 1;
                self.changed = true;
            }
            Post::Hide(on) => {
                self.hidden = on;
                self.said(Said::Outputs);
            }
            Post::Arrived => {
                if let Some(id) = self.heard.clone() {
                    self.arrived(&id, true);
                }
            }
            Post::Stop(_) => {}
        }
    }
    fn said(&mut self, s: Said) {
        let t = now();
        match s {
            Said::Outputs => {
                self.tries = 0;
                self.rescan = Some(t + 40.0);
            }
            Said::Woke => {
                self.tries = 0;
                self.rescan = Some(t + 1500.0);
            }
            // Windows also tells right at the beginning that it runs.
            Said::Service(true) if !self.stopped => {}
            Said::Service(runs) => {
                self.stopped = !runs;
                say!("loud", "Windows' sound service {}", if runs { "runs again" } else { "stopped" });
                self.lost();
                self.tries = 0;
                self.rescan = runs.then_some(t + 300.0);
            }
            Said::Volume { output, volume, muted, ours, signs } => self.volume_said(&output, volume, muted, ours, signs),
            Said::Born { output, session } => self.add_session(&output, session, true),
            Said::Playing(id, on) => {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
                    s.playing = on;
                    self.changed = true;
                } else if on {
                    self.missed();
                }
            }
            Said::Over(id, service) => {
                self.guard.put(Order::Gone(id.clone()));
                self.sessions.retain(|s| s.id != id);
                self.changed = true;
                if service && self.rescan.is_none() {
                    // An output left, or the service itself.
                    self.rescan = Some(t + 300.0);
                }
            }
            Said::Moved { instance, volume, muted, signs } => {
                let Some(s) = self.sessions.iter_mut().find(|s| s.id == instance) else { return };
                let Some(p) = self.programs.iter_mut().find(|p| p.id == s.program) else { return };
                if s.muted != muted {
                    // The newest word counts, whoever said it. The slider didn't move, what comes with it is where it was.
                    s.muted = muted;
                    p.muted = None;
                    self.changed = true;
                    let id = p.id;
                    return self.again(id);
                }
                if p.plan.is_some_and(|x| !x.on) {
                    // Nobody looks after it right now. But when a voice program gives back a place of ours, the person's own is meant. Not when
                    // it's a hand in a mixer: a step of ours on its way up may have come right after that.
                    if !(signs.front == Front::Mixer && looks_like(&signs)) && s.slider.left_behind() {
                        s.slider.original();
                        s.slider.give_back();
                        // The guard reckons with where the slider stands, and it isn't told about our own changes.
                        if let Ok(n) = s.slider.now() {
                            self.guard.put(Order::Foreign(instance.clone(), n.volume, n.mute, Hand::No));
                        }
                    }
                    (s.was, s.then) = (to_db(volume), s.slider.trace());
                    if s.held.is_some_and(|h| s.was > h.low + 0.5) {
                        s.held = None;
                        self.guard.put(Order::Hold(instance, None));
                    }
                    self.changed = true;
                    return;
                }
                // Where we had it. The watching thread may have followed already, and a slow fade is hundreds of tiny steps.
                let last = s.slider.last();
                let from = s.by_hand.filter(|h| h.1 == s.slider.trace()).map_or(last.unwrap_or(p.live.gain()), |h| h.0);
                let to = to_db(volume);
                let trace = s.slider.trace();
                self.moved.push((Moved { at: t, program: s.program, from, to, signs, age: t - s.born }, volume, trace, instance));
            }
        }
    }
    /// Tells the watching thread this program's plan again.
    fn again(&mut self, id: u32) {
        if let Some(p) = self.programs.iter_mut().find(|p| p.id == id) {
            p.plan = None;
        }
        self.plans();
    }
    /// The person has put a slider here. What is that without us? `lower` is what everything is lowered by for a moment.
    fn own_place(&self, session: &str, from: Db, to: Db, lower: Db) -> Db {
        let Some(s) = self.sessions.iter().find(|s| s.id == session).filter(|_| !silence(from, to)) else { return to };
        let at = if lower < -0.5 && to > lower { to } else { (to - lower).min(0.0) };
        let (Some(p), Some(r)) = (self.programs.iter().find(|p| p.id == s.program), self.outs.iter().find(|o| o.dev.id == s.output).map(|o| self.reach(o))) else { return at };
        let theirs = s.slider.noted().map_or(at, |o| to_db(o.volume));
        match p.plan {
            // A limit takes everything far down when Windows' volume is high. At our end that goes down instead, and a place from now would be
            // much too quiet then. So it's reckoned as if there was no limit.
            // A little is no reason: then it's exactly where they have put it.
            Some(x) if x.on && x.even && !x.plain => if r.less() > 3.0 { (at + r.less()).min(0.0) } else { at },
            // Up, but a limit holds it. Then their own place is up there already.
            Some(x) if x.on && to > from + 0.1 && p.live.heard().is_some_and(|l| x.top(&r) - l < theirs - 0.5) => at.max(theirs),
            _ => at,
        }
    }
    /// Somebody else moved one slider or several, a tenth of a second ago.
    fn somebody_moved(&mut self) {
        let t = now();
        let mut rest: Vec<(Moved, String)> = vec![];
        for (m, exact, trace, id) in std::mem::take(&mut self.moved) {
            let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) else { continue };
            // In a call keys and the mouse are busy all the time. While a voice program is at work, only a volume mixer is a hand.
            let mixer = looks_like(&m.signs) && m.signs.front == Front::Mixer;
            let unsure = s.unsure(t);
            // Whoever has just turned it in the program itself turns it again there, also when that hits one of our old places.
            let turns = looks_like(&m.signs) && m.signs.front == Front::Itself && self.programs.iter().any(|p| p.id == m.program && t - p.turned < 5000.0);
            // From where it stood right before this step. That's where somebody else had put it, unless we have moved it up since.
            let rising = m.to > if trace == s.then { s.was } else { s.was.max(m.from) };
            (s.was, s.then) = (m.to, trace);
            match &mut s.held {
                Some(h) if !mixer && m.to <= h.low + 0.5 => {
                    // Still down, or on its way there.
                    (h.low, h.up) = (h.low.min(m.to), None);
                    s.slider.held(Some(m.to));
                    self.guard.put(Order::Hold(id, Some(m.to)));
                    self.changed = true;
                }
                Some(h) if !mixer && h.doubt => h.up = Some((exact, m.at)),
                Some(h) if !mixer => {
                    // It comes up again: over.
                    s.slider.held(None);
                    (s.let_go, s.held) = ((m.at, h.low, h.from), None);
                    self.guard.put(Order::Hold(id, None));
                    self.changed = true;
                }
                // The rest of its way up, in small steps, not further than we had it.
                None if !mixer && rising && m.at - s.let_go.0 < 1000.0 && m.to > s.let_go.1 + 0.5 && m.to < s.let_go.2 + 0.1 => s.let_go.0 = m.at,
                // Exactly a place of ours or the person's: a voice program that had noted it puts it back. While we're unsure it may be one of
                // our last life, and lower than where we are by now.
                None if !mixer && !turns && (unsure || m.to > m.from - 0.1 && m.to < m.from + NEAR) && s.slider.is_back(exact) => {
                    if let Some((own, _)) = s.before.take().filter(|b| m.at - b.1 < 1000.0) {
                        s.slider.person_set(to_db(own));
                    }
                }
                // Every step up. The guard may have followed the ones before.
                None if unsure && m.signs.front == Front::Itself && (rising || m.to > m.from + 0.1) => {
                    s.on_its_way(m.to, m.at);
                    self.guard.put(Order::Anchor(m.program, None));
                }
                _ => match rest.iter_mut().find(|r| r.1 == id) {
                    // All steps of one slider within a moment are one move.
                    Some((one, _)) => {
                        (one.at, one.to) = (m.at, m.to);
                        if looks_like(&m.signs) {
                            one.signs = m.signs;
                        }
                    }
                    None => rest.push((m, id)),
                },
            }
        }
        // Whoever has just turned it in the program itself turns it again there.
        let turning = |m: &Moved| looks_like(&m.signs) && m.signs.front == Front::Itself && self.programs.iter().any(|p| p.id == m.program && t - p.turned < 5000.0);
        // Too little to say anything yet. The guard waits as long as steps keep coming. Only in a mixer every small step is a wish, and for
        // somebody who is turning it already: the last step of a long way can be a small one.
        rest.retain(|(m, _)| looks_like(&m.signs) && m.signs.front == Front::Mixer || turning(m) || (m.to - m.from).abs() > 0.5);
        if rest.is_empty() {
            return;
        }
        let mut who = judge(&rest.iter().map(|r| r.0).collect::<Vec<_>>());
        // The program in front goes down while the person is busy. In a call that's the voice program, with every sentence.
        let doubt = who == Who::Person && rest.iter().all(|(m, _)| m.signs.front == Front::Itself && m.to < m.from - 0.5 && !turning(m));
        if doubt {
            who = Who::Ducked;
        }
        if who != Who::Person {
            rest.iter().for_each(|(m, _)| self.guard.put(Order::Anchor(m.program, None)));
        }
        match who {
            // Ours comes back by itself after a moment, but it may be where the slider would stand without us.
            Who::Unknown => {
                for (m, id) in rest {
                    let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) else { continue };
                    if self.programs.iter().any(|p| p.id == m.program && p.plan.is_some_and(|x| x.alone)) {
                        // Whatever it does with its own slider is its own business.
                        s.slider.person_set(m.to);
                    } else if s.unsure(t) && m.to > m.from + 0.5 {
                        // Somebody talked when we began and lets go now. This is where it was before that.
                        s.on_its_way(m.to, m.at);
                    } else {
                        s.slider.somebody_set(m.to);
                    }
                }
            }
            Who::Ducked => {
                for (m, id) in rest {
                    if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
                        s.held = Some(Held { from: m.from, low: m.to, doubt, up: None });
                        s.slider.held(Some(m.to));
                        self.guard.put(Order::Hold(id, Some(m.to)));
                        self.changed = true;
                    }
                }
            }
            Who::Person => {
                let Some((m, id)) = rest.pop() else { return };
                // A mixer moves all processes of a program together. Each of them stays where the person has put it, also after our end.
                for (o, other) in rest.iter().filter(|(o, _)| o.program == m.program) {
                    let lower = self.programs.iter().find(|p| p.id == o.program).map_or(0.0, |p| p.live.lower());
                    let own = self.own_place(other, o.from, o.to, lower);
                    if let Some(s) = self.sessions.iter_mut().find(|s| s.id == *other) {
                        self.guard.put(Order::FromHere(other.clone(), (own - o.to).abs() > 0.05));
                        s.hand_put(o.to, own);
                        if s.held.take().is_some() {
                            s.slider.held(None);
                            self.guard.put(Order::Hold(other.clone(), None));
                        }
                    }
                }
                self.by_hand(m, id);
            }
        }
    }
    /// The person has put a slider here.
    fn by_hand(&mut self, m: Moved, id: String) {
        // The person's word is above that of a voice program.
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            if s.held.take().is_some() {
                s.slider.held(None);
                self.guard.put(Order::Hold(id.clone(), None));
            }
        }
        // What the person sets by hand is their own value from now on, also after our end. While the program is lowered for a
        // moment, the place without that is meant.
        let lower = self.programs.iter().find(|p| p.id == m.program).map_or(0.0, |p| p.live.lower());
        let own = self.own_place(&id, m.from, m.to, lower);
        if lower < -0.5 && m.to > lower {
            // There is no such place: they want to hear it although everything is quiet. It stays there until that's over, and that is no
            // wish for later.
            if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
                s.hand_put(m.to, own);
            }
            self.changed = true;
            return self.guard.put(Order::Place(m.program, m.to));
        }
        let to = if silence(m.from, m.to) { m.to } else { (m.to - lower).min(0.0) };
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.hand_put(m.to, own);
            self.guard.put(Order::FromHere(id, (own - m.to).abs() > 0.05 && !silence(m.from, m.to)));
        }
        self.changed = true;
        let Some(i) = self.programs.iter().position(|p| p.id == m.program) else { return };
        let (t, offset) = (now(), self.offset(&self.programs[i]));
        let p = &mut self.programs[i];
        if m.signs.front == Front::Itself {
            p.turned = t;
        }
        let before = p.chosen.take().map_or(Before::Wish(offset), |c| Before::Place(c.0));
        p.hand = match p.hand {
            // Still the same movement.
            Some((old, from, last)) if t - last < 3000.0 => Some((old, from, t)),
            _ => Some((before, m.from - lower, t)),
        };
        // Down to 0 % is silence, not an offset.
        if silence(m.from, m.to) || !p.plan.is_some_and(|p| p.on && p.even) {
            return self.guard.put(Order::Anchor(m.program, None));
        }
        if p.live.seconds() >= SURE {
            return self.chosen(i, to);
        }
        // What we believe about it still changes from one sentence to the next, and the slider would follow. So it stays
        // exactly there for a while.
        let ms = ((SURE - p.live.seconds()) as f64 * 1000.0).min(6000.0);
        p.chosen = Some((to, now() + ms));
        self.guard.put(Order::Anchor(m.program, Some((to, ms + 500.0))));
    }
    /// The person put this program's slider here. That is its distance from where everything else lands, from now on.
    fn chosen(&mut self, i: usize, to: Db) {
        self.programs[i].chosen = None;
        let p = &self.programs[i];
        self.guard.put(Order::Anchor(p.id, None));
        let Some(plan) = p.plan.filter(|p| p.on && p.even) else { return };
        let level = p.live.heard().unwrap_or(plan.kind.guess());
        let mut mine = self.sessions.iter().filter(|s| s.program == p.id);
        let Some(out) = mine.clone().find(|s| Some(&s.output) == self.heard.as_ref()).or(mine.next()).map(|s| &s.output) else { return };
        let Some(r) = self.outs.iter().find(|o| o.dev.id == *out).map(|o| self.reach(o)) else { return };
        // It stood lower than the others because it's extremely loud. Whoever pulls it up from there takes that back, as far as they pull.
        let (softer, from) = (p.live.softer(), p.hand.map_or(p.live.base(), |h| h.1));
        let left = if softer > 0.0 && to > from + 0.1 { (softer - (to - from)).max(0.0) } else { softer };
        let to_it = to;
        let to = (to + left).min(0.0);
        // From where its loudness alone would put it, and that is never above 100 %.
        let wish = |to: Db| (to - (r.land() - plan.under - level).min(0.0)).clamp(-40.0, most_plus(&r));
        let mut offset = wish(to);
        // It didn't have to stand there: in silence it rests lower. But whoever moves it up never means quieter, and the other way round.
        if let Some((old, from, _)) = p.hand {
            let old = match old {
                Before::Wish(o) => o,
                Before::Place(at) => wish(at),
            };
            offset = if to_it > from + 0.1 { offset.max(old) } else if to_it < from - 0.1 { offset.min(old) } else { offset };
        }
        let old = self.set.program(&p.key).offset;
        let (key, name) = (p.key.clone(), p.name.clone());
        say!("loud", "{} was moved by hand: {offset:+.1} dB from now on", key.file());
        if left < softer {
            self.programs[i].softer = Some(left);
        }
        self.programs[i].offset = Some((offset, old));
        self.plans();
        self.changed = true;
        (self.tell)(Event::Loud(LoudEvent::Offset(key, name, offset)));
    }
    fn note(&mut self, n: Note) {
        match n {
            Note::Playing => {
                self.changed = true;
                self.listened = now();
                self.look();
            }
            Note::Exclusive(output, on) => {
                // It plays, and its meter shows nothing.
                let who = self.sessions.iter().filter(|s| s.output == output && s.playing).find_map(|s| self.programs.iter().find(|p| p.id == s.program && p.live.raw() < -100.0));
                let who = who.map_or((ProgramKey::default(), base::t!("A program").to_string()), |p| (p.key.clone(), p.name.clone()));
                say!("loud", "{} {} this output for itself", who.0.file(), if on { "has" } else { "had" });
                if let Some(o) = self.outs.iter_mut().find(|o| o.dev.id == output) {
                    o.exclusive = on.then_some(who);
                }
                self.changed = true;
            }
            Note::Rest => self.changed = true,
            Note::Broken => self.rescan = self.rescan.or(Some(now() + 500.0)),
            Note::WantTape { program, pid } => self.clerk.put(Job::Tape { program, pid }),
            Note::Settled(id) => {
                // The session may be over already, but its name begins with the output.
                if let Some(o) = self.outs.iter().find(|o| id.starts_with(&o.dev.id)) {
                    self.clerk.put(Job::Settled { instance: id, part: o.dev.part.clone() });
                }
            }
            Note::Blast { program, raw, kept, first } => {
                let Some(p) = self.programs.iter().find(|p| p.id == program) else { return };
                let s = self.sessions.iter().find(|s| s.program == program && s.playing).or(self.sessions.iter().find(|s| s.program == program));
                let (Some(s), Some(plan)) = (s, p.plan) else { return };
                // The person has just changed something, and what that looks like isn't a loud moment. The guard held it all the same.
                if !self.is_for_ears(&s.output) || now() < self.calm {
                    return;
                }
                let zero = self.zero(Some(&s.output));
                let own = s.slider.original().map_or(0.0, |o| to_db(o.volume));
                let would_be = raw + own + zero;
                // Only what is clearly louder than programs normally are. That a limit takes all of them down makes nobody a danger.
                let Some(r) = self.outs.iter().find(|o| o.dev.id == s.output).map(|o| self.reach(o)) else { return };
                if would_be < plan.land(&r) + r.less() + zero + 6.0 {
                    return;
                }
                let c = Caught {
                    at: SystemTime::now(),
                    program: p.key.clone(),
                    name: p.name.clone(),
                    kind: if first { CaughtKind::FirstSound } else { CaughtKind::Blast },
                    would_be,
                    kept_at: (raw + kept + zero).min(would_be),
                };
                self.caught(c);
            }
        }
    }
    /// Can somebody hear this output? A virtual one can be anything, a recording or the headphones of a mixer like Sonar. The latter are
    /// made the default output, or the one for calls. We even everything out everywhere, but the list tells what somebody was spared.
    fn is_for_ears(&self, output: &str) -> bool {
        let real = |o: &Out| o.dev.id == output && o.dev.sort != "software";
        [&self.heard, &self.calls].iter().any(|d| d.as_deref() == Some(output)) || self.outs.iter().any(real)
    }
    fn caught(&mut self, c: Caught) {
        if let Some(p) = self.programs.iter_mut().find(|p| p.key == c.program) {
            if p.caught.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
                return;
            }
            p.caught = Some(Instant::now());
        }
        say!("loud", "caught {} ({:?}): about {:.0} dB, kept at {:.0}", c.program.file(), c.kind, c.would_be, c.kept_at);
        self.mem.stomp(&c.name, c.would_be - c.kept_at);
        self.mem_dirty = true;
        if self.set.loud.remember_caught {
            self.mem.caught.insert(0, c.clone());
            self.mem.caught.truncate(50);
        }
        self.changed = true;
        (self.tell)(Event::Loud(LoudEvent::Caught(c)));
    }
    fn heard_out(&self) -> Option<usize> {
        self.outs.iter().position(|o| Some(&o.dev.id) == self.heard.as_ref())
    }
    fn cmd(&mut self, c: LoudCmd) {
        // Everything that moves a slider.
        let look = |s: &Self| {
            let lands: Vec<Option<Db>> = s.outs.iter().map(|o| o.sent.map(|r| r.land())).collect();
            ((s.hush, lands), s.programs.iter().map(|p| (p.id, p.plan.map(|x| (x.on, x.even, x.guard, x.offset, x.lower, x.plain, x.muted, x.room)))).collect::<Vec<_>>())
        };
        let before = look(self);
        self.obey(c);
        let after = look(self);
        if after.0 != before.0 || after.1.iter().any(|a| before.1.iter().any(|b| b.0 == a.0 && b.1 != a.1)) {
            self.calm = now() + 5000.0;
        }
    }
    fn obey(&mut self, c: LoudCmd) {
        self.changed = true;
        let by_key = |s: &Self, k: &ProgramKey| s.programs.iter().position(|p| p.key == *k);
        match c {
            LoudCmd::Settings(s) => {
                self.judge_now();
                let (was_on, was, even) = (self.on(), self.evening(), self.set.loud.even);
                let loudness: Vec<(String, Db)> = self.outs.iter().map(|o| (o.dev.id.clone(), self.lands(o))).collect();
                let target = self.set.loud.target;
                for p in &mut self.programs {
                    // The app has saved the offset, or the person has chosen another one.
                    if p.offset.is_some_and(|(mine, old)| s.program(&p.key).offset != old || s.program(&p.key).offset == mine) {
                        p.offset = None;
                    }
                }
                self.newest.set((*s).clone());
                self.set = s;
                if !self.set.loud.remember_caught && !self.mem.caught.is_empty() {
                    self.mem.caught.clear();
                    self.save();
                }
                if !was_on && even && !self.set.loud.even {
                    // Switched off during a rest. When that's over nobody turns the programs down again, so the volume stays down, too.
                    for p in self.mem.outputs.values_mut().filter(|p| p.handed_back.is_some()) {
                        p.evened = p.handed_back.take();
                    }
                    self.save();
                }
                // What gets louder by the new settings must not jump at the person. All this still with the plans of before.
                if was_on && !self.on() {
                    self.give_volume(Back::All);
                } else if was && !self.evening() {
                    self.give_volume(Back::Evened);
                } else if was && self.set.loud.target != target {
                    self.keep_loudness(&loudness);
                }
                self.plans();
                if !was_on && self.on() || !was && self.evening() {
                    self.volumes_back();
                }
                for i in 0..self.outs.len() {
                    self.read_volume(i);
                }
            }
            LoudCmd::Loudness(db) => {
                if let Some(i) = self.heard_out() {
                    self.wanted(i, db);
                }
            }
            LoudCmd::LoudnessOf(id, db) => {
                if let Some(i) = self.outs.iter().position(|o| o.dev.id == id) {
                    self.wanted(i, db);
                }
            }
            LoudCmd::NoLimit(id, db) => {
                if let Some(i) = self.outs.iter().position(|o| o.dev.id == id) {
                    self.no_limit(i, db);
                }
            }
            LoudCmd::Step(n) => {
                // From what is heard: with Windows turned down that's less than the limit, and every press has to do something.
                if let Some(i) = self.heard_out() {
                    let by = 2.0 * n as f32;
                    if self.on() && !self.evening() { self.by_volume(i, by) } else { self.wanted(i, self.lands(&self.outs[i]) + by) }
                }
            }
            LoudCmd::MuteOutput(m) => {
                if let Some(i) = self.heard_out() {
                    self.outs[i].dev.set_mute(m);
                    self.read_volume(i);
                }
            }
            LoudCmd::Hush(on) => {
                self.hush = on;
                self.plans();
                self.guard.put(Order::Hush(on));
            }
            LoudCmd::MuteProgram(k, m) => {
                if let Some(i) = by_key(self, &k) {
                    self.programs[i].muted = Some(m);
                    // The way back from a slider at 0 %.
                    let id = self.programs[i].id;
                    self.sessions.iter_mut().filter(|s| s.program == id).for_each(|s| s.muted = m);
                    let ours = self.programs[i].plan.is_some_and(|p| p.on);
                    for s in self.sessions.iter().filter(|s| s.program == id) {
                        if !ours {
                            s.slider.mute_for_person(m);
                        } else if !m && s.slider.noted().is_some_and(|o| silenced(o.volume)) {
                            s.slider.person_set(0.0);
                        }
                    }
                    self.plans();
                }
            }
            LoudCmd::Lower(k, d) => {
                if let Some(i) = by_key(self, &k) {
                    self.programs[i].lower = d;
                    self.plans();
                }
            }
            LoudCmd::SoundsLike(db) => {
                if let Some(i) = self.heard_out().filter(|_| db.is_finite()) {
                    let o = &self.outs[i];
                    let id = o.dev.id.clone();
                    let (ear, least) = (self.ear(o), self.least_correction(o));
                    // It's about the voice of our own that plays now, and that is as loud as everything lands.
                    let is = self.lands(o);
                    let wish = ear.correction + db - is;
                    let new = wish.clamp(least, 40.0);
                    say!("loud", "by ear the estimate of this output is {wish:+.0} dB off, and {new:+.0} dB of that count");
                    let by = new - ear.correction;
                    let place = self.mem.outputs.entry(id.clone()).or_default();
                    // The number they have picked here moves with it, so nothing gets louder or quieter by an answer.
                    place.limit = place.limit.or(self.mem.limit).map(|l| l + by);
                    place.correction = new - self.set.output(&id).correction;
                    self.keep_soon();
                    self.plans();
                }
            }
            LoudCmd::Watch(on) => {
                self.watch = on;
                self.guard.put(Order::Watch(on));
            }
            LoudCmd::Forget(k) => {
                self.mem.programs.remove(&k);
                self.mem_dirty = true;
                if let Some(i) = by_key(self, &k) {
                    self.guard.put(Order::Forget(self.programs[i].id));
                }
            }
            LoudCmd::ForgetAll => {
                self.mem.programs.clear();
                self.mem.channels.clear();
                self.mem.days.clear();
                // Without a limit everything would be as loud as Windows' volume lets it. Usually the sliders are back by now, and the volume
                // went down with that. Otherwise it goes down here. How far the common target is raised stays: it belongs to the volume, and
                // nothing may get louder here.
                if self.on() {
                    self.give_volume(Back::Shutdown);
                }
                // The way back is a debt and nothing we have learned. But it ends where everything is as loud as it was with the limit.
                let back = |o: &Out| {
                    let ((from, to), ear) = (self.mem.outputs.get(&o.dev.id)?.handed_back?, self.ear(o));
                    Some((o.dev.id.clone(), (ear.volume(ear.down(from) - self.reach(o).less()).max(to), to)))
                };
                let mut back: HashMap<String, (f32, f32)> = self.outs.iter().filter_map(back).collect();
                self.mem.limit = None;
                self.mem.outputs.iter_mut().for_each(|(id, o)| *o = Place { raise: o.raise, handed_back: back.remove(id), ..Default::default() });
                self.outs.iter_mut().for_each(|o| o.slow = None);
                self.titles.clear();
                for p in &mut self.programs {
                    p.who = None;
                    self.guard.put(Order::Forget(p.id));
                }
                self.plans();
                self.save();
            }
            LoudCmd::Title { app, who, song } => {
                // A player calls itself `Spotify.exe`, a browser sometimes only by a number, a Store app by its package.
                let app = app.to_lowercase();
                match self.programs.iter().position(|p| goes_by(p, &app)) {
                    Some(i) => self.title(i, who, song),
                    None => {
                        // It's just starting. The title waits until we know it.
                        self.titles.retain(|t| t.0 != app);
                        self.titles.push((app, who, song));
                        if self.titles.len() > 16 {
                            self.titles.remove(0);
                        }
                    }
                }
            }
            LoudCmd::Compare(on) => {
                self.compare = on;
                self.plans();
            }
            LoudCmd::ClearCaught => {
                self.mem.caught.clear();
                self.mem_dirty = true;
            }
            LoudCmd::Rest => {
                if !self.resting {
                    self.judge_now();
                    if self.on() {
                        self.give_all();
                    }
                    self.resting = true;
                    self.plans();
                }
            }
            LoudCmd::Resume => {
                if self.resting {
                    self.resting = false;
                    self.plans();
                    self.volumes_back();
                }
            }
        }
    }
    /// Something new begins in this program, by somebody we may have heard before.
    fn title(&mut self, i: usize, who: Option<u64>, song: Option<u64>) {
        let known = who.filter(|_| self.set.loud.learn_channels).and_then(|w| self.mem.channel(w)).map(|k| k.lufs);
        let p = &mut self.programs[i];
        p.player = true;
        if std::mem::take(&mut p.full) {
            say!("loud", "{} tells what it plays, so it's no game after all", p.name);
            self.changed = true;
            self.plans();
        }
        let p = &mut self.programs[i];
        p.who = who;
        p.who_from = p.live.seconds() + 5.0;
        self.guard.put(Order::Title { program: p.id, known, song });
    }

    // ------------------------------------------------------------ the view

    fn show(&mut self) {
        let heard = self.heard_out();
        let target = self.set.loud.target;
        let output = heard.map(|i| {
            let o = &self.outs[i];
            let (ear, r, ceiling) = (self.ear(o), self.reach(o), self.ceiling(o));
            OutputView {
                id: o.dev.id.clone(),
                name: o.dev.name.clone(),
                headphones: self.set.output(&o.dev.id).headphones.unwrap_or(o.dev.headphones),
                volume: o.volume,
                muted: o.muted,
                loudness: self.lands(o),
                target: if self.holds() { r.land() } else { r.common },
                quietest: ear.quietest(target),
                loudest: self.loudest(o),
                ceiling,
                limit: Some(self.picked(o).limit.0).filter(|l| l.is_finite()).map(|l| l.min(ceiling.unwrap_or(l))),
            }
        });
        let mut programs: Vec<ProgramView> = self
            .programs
            .iter()
            .filter_map(|p| {
                let mine: Vec<&Sess> = self.sessions.iter().filter(|s| s.program == p.id).collect();
                let here = mine.iter().find(|s| Some(&s.output) == self.heard.as_ref());
                let s = here.or(mine.first())?;
                let zero = self.zero(Some(&s.output));
                let own = if p.plan.is_some_and(|p| p.on) { s.slider.original().map_or(0.0, |o| to_db(o.volume)) } else { p.live.gain() };
                let (base, gain) = (p.live.base(), p.live.gain());
                let muted = mine.iter().all(|s| s.muted || p.plan.is_some_and(|p| p.on) && s.slider.original().is_some_and(|o| silenced(o.volume)));
                // The meter doesn't know about a mute, but nothing is heard.
                let raw = if muted { -300.0 } else { p.live.raw() };
                Some(ProgramView {
                    key: p.key.clone(),
                    name: self.set.programs.get(&p.key).map(|s| s.name.clone()).filter(|n| !n.is_empty()).unwrap_or(p.name.clone()),
                    exe: p.exe.clone(),
                    playing: p.live.playing.load(Relaxed),
                    would_be: p.live.heard().map(|h| (h + own + zero).max(0.0)),
                    is: p.live.heard().map(|h| (h + base + zero).max(0.0)),
                    live_raw: (raw + own + zero).max(0.0),
                    live: (raw + gain + zero).max(0.0),
                    turned: (base - own).min(0.0),
                    offset: self.offset(p),
                    exempt: self.exempt(p),
                    gentle: p.plan.is_some_and(|p| p.on) && p.live.softer() > 0.5 && p.chosen.is_none(),
                    game: self.game(p),
                    muted,
                    caught: p.caught,
                    elsewhere: if here.is_some() { None } else { self.outs.iter().find(|o| o.dev.id == s.output).map(|o| o.dev.name.clone()) },
                })
            })
            .collect();
        programs.sort_by(|a, b| b.playing.cmp(&a.playing).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        let mut notices: Vec<LoudNotice> = vec![];
        // Only when it's surely a voice program. It may have been the person, in the program's own volume control.
        for s in self.sessions.iter().filter(|s| s.held.is_some_and(|h| !h.doubt)) {
            if let Some(p) = self.programs.iter().find(|p| p.id == s.program) {
                let n = LoudNotice::Ducked(p.key.clone(), p.name.clone());
                if !notices.contains(&n) {
                    notices.push(n);
                }
            }
        }
        if self.failed.0 >= 2 && self.failed.1 == 0 {
            notices.push(LoudNotice::OldWindows);
        }
        if let Some(o) = heard.map(|i| &self.outs[i]) {
            if let Some(s) = &o.spatial {
                notices.push(LoudNotice::SpatialSound(s.clone()));
            }
            if o.equalizer {
                notices.push(LoudNotice::WindowsEqualization);
            }
            if let Some((k, n)) = &o.exclusive {
                notices.push(LoudNotice::Exclusive(k.clone(), n.clone()));
            }
            // Everything is at its end, and something that plays still doesn't reach the others.
            let land = self.reach(o).land();
            let behind = |p: &Prog| p.live.playing.load(Relaxed) && p.live.heard().is_some_and(|h| h < land - 3.0) && p.kind != Kind::Pings;
            if self.evening() && o.volume > 0.995 && land >= target + self.most_raise(o, 0.0) - 0.1 && self.programs.iter().any(behind) {
                notices.push(LoudNotice::NoRoom);
            }
        }
        self.view.set(LoudView {
            on: self.on(),
            output,
            programs,
            caught: self.mem.caught.clone(),
            hush: self.hush,
            compare: self.compare,
            resting: self.resting,
            week: self.mem.week(),
            notices,
        });
    }
}

/// The person has pulled a slider down so far that they want silence and not another loudness. Somebody else takes a few dB off, also
/// when it's far down already.
fn silence(from: Db, to: Db) -> bool {
    to < SHUT || to < -60.0 && to < from - 30.0
}
/// Does this player call itself `app` (in small letters)?
fn goes_by(p: &Prog, app: &str) -> bool {
    let (f, a) = (p.key.file().trim_end_matches(".exe"), app.trim_end_matches(".exe"));
    !f.is_empty() && (f == a || a.contains(f))
}
/// The program behind a helper: the first of its parents that isn't a helper itself.
fn host(pid: u32) -> Option<PathBuf> {
    let all = processes();
    let mut p = pid;
    for _ in 0..8 {
        let (_, parent, _) = all.iter().find(|x| x.0 == p)?;
        let exe = base::win::exe_of(*parent)?;
        let file = exe.file_name()?.to_string_lossy().to_lowercase();
        if matches!(file.as_str(), "explorer.exe" | "svchost.exe" | "services.exe" | "sihost.exe" | "runtimebroker.exe") {
            return None;
        }
        if !kind::helper(&exe) {
            return Some(exe);
        }
        p = *parent;
    }
    None
}
