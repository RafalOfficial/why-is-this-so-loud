//! Random evenings: the rules, the brain of the sound part and the rules of the media part together on a pretend PC. A person connects
//! and disconnects, takes buds out, presses play, plugs things in, shuts the lid, and does it in any order and at any moment. No single
//! step is checked here, only what has to be true whatever happened: music for headphones isn't heard in the room, nothing starts by
//! itself that was ended on purpose, nothing stays silent or busy because of us, and the sound is where it belongs.
//!
//! A few thousand evenings are played with every test, always the same ones. `EVENINGS=100000` plays more of them, and
//! `EVENING=1234 cargo test evenings -- --nocapture` plays that one alone and tells all of it.
use super::*;
use base::{
    Settings,
    demo::PAIR,
    hub::Show,
    loud::*,
    media::*,
    pods::*,
    settings::{AutoConnect, AutoPause},
    sound::*,
};
use media::rules::{Do, Doing as Is, Rules};
use sound::{
    brain::{Act, Brain as SoundBrain, FixPlan, In as Hears, Ms, Roles, World as Pc},
    ends::{End, Program, Snapshot, Use},
    fix,
    keep::Kept,
    nodes::{Half, Known, Want as Ask},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const MAX: u64 = 0xB0;
/// The player as the media part knows it: one that Windows lists, and an old one that is only found by its sound.
const LISTED: u64 = 1;
const OLD: u64 = 2;
/// The meters call a program quiet after this long.
const METERS: Ms = 1_100;

/// Always the same numbers for the same evening.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: u64) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n) as usize
    }
    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len() as u64)]
    }
}

type Then = Box<dyn FnOnce(&mut Evening)>;
struct Evening {
    // The three brains.
    sound: SoundBrain,
    rules: Brain,
    media: Rules,
    // What Windows knows, and what the parts say about it.
    pc: Pc,
    w: World,
    now: Ms,
    from: Instant,
    later: Vec<(Ms, u64, Then)>,
    count: u64,
    /// Outputs, the one that was chosen last first. Windows goes by this when one disappears.
    recent: Vec<String>,
    /// Silenced by us for a moment.
    hushed: BTreeSet<String>,
    /// The headphones answer after this long, or not at all.
    answer: Option<Ms>,
    /// Fix sound helps at this way. 9 = never.
    heals: u8,
    way: u8,
    plan: Option<FixPlan>,
    fixing: bool,
    /// Which roles the output had when Fix sound began.
    was: Roles,
    // A game that nobody can pause, and the player.
    game: bool,
    plays: bool,
    listed: bool,
    stopped: Ms,
    /// When we last asked it to pause.
    asked: Option<Ms>,
    /// It needs this long to do what it's told.
    slow: Ms,
    round: u32,
    // What the person wants.
    /// The music was started for headphones only.
    private: bool,
    /// Somebody ended the music on purpose: who.
    ended: Option<&'static str>,
    /// Music that was meant for headphones is heard in the room, this long now and at most.
    aloud: Ms,
    longest: Ms,
    wrong: BTreeSet<String>,
    /// Lowered or muted by the rules, and not back yet.
    lowered: BTreeSet<String>,
    left: Vec<Ms>,
    came: Vec<Ms>,
    log: Vec<String>,
}

fn end(id: &str, container: u128) -> End {
    End { id: id.into(), name: id.into(), device: id.into(), container, ..Default::default() }
}
fn all_three(id: &str) -> [Option<String>; 3] {
    [0; 3].map(|_| Some(id.into()))
}

impl Evening {
    fn new(airpods: bool, set: Settings) -> Evening {
        let set = Arc::new(set);
        let known = |address, container, name: &str| Known { address, container, name: name.into(), vendor: 0x4C, product: 0x2027, connected: false, battery: None, call_mode: Some(true) };
        let ends = Snapshot { outputs: vec![end("speakers", 1), end("monitor", 2)], mics: vec![end("my mic", 4)], output: all_three("speakers"), mic: all_three("my mic") };
        let pc = Pc { alive: true, bluetooth: Some(true), headsets: vec![known(PAIR, 0xA, "Pods"), known(MAX, 0xB, "Max")], ends, ..Default::default() };
        let from = Instant::now() + s(100);
        let mut w = World::made_up(false);
        w.settings = set.clone();
        let m = Arc::make_mut(&mut w.media);
        m.players.truncate(1);
        m.players[0].playing = false;
        if airpods {
            Arc::make_mut(&mut w.pods).pairs[0].doing = Doing::Idle;
        } else {
            Arc::make_mut(&mut w.pods).pairs.clear();
        }
        let mut e = Evening {
            sound: SoundBrain::new(set, Kept::default()), rules: Brain::new(Now { at: from, wall: wall(0) }, &State::default(), Some(s(7200))), media: Rules::default(),
            pc, w, now: 0, from, later: vec![], count: 0, recent: vec!["speakers".into(), "monitor".into()], hushed: BTreeSet::new(),
            answer: Some(3_000), heals: 9, way: 0, plan: None, fixing: false, was: [false; 3],
            game: false, plays: false, listed: true, stopped: 0, asked: None, slow: 60, round: 0,
            private: false, ended: None, aloud: 0, longest: 0, wrong: BTreeSet::new(), lowered: BTreeSet::new(), left: vec![], came: vec![], log: vec![],
        };
        e.media.see(Duration::ZERO, LISTED, Is::Paused, 7, false);
        e.meters();
        e.look();
        e.run(1_000);
        e
    }

    // ── time ────────────────────────────────────────────────────────────────────────────────────────────────────────────────

    fn say(&mut self, t: String) {
        self.log.push(format!("{:9.2} s  {t}", self.now as f32 / 1000.0));
    }
    fn after(&mut self, ms: Ms, f: impl FnOnce(&mut Evening) + 'static) {
        self.count += 1;
        self.later.push((self.now + ms, self.count, Box::new(f)));
    }
    fn since_start(&self) -> Duration {
        Duration::from_millis(self.now)
    }
    fn pass(&mut self, to: Ms) {
        // Wired headphones are as good as any.
        let (p, gone) = (self.place(), to.saturating_sub(self.now));
        if self.plays && self.private && matches!(p.as_str(), "speakers" | "monitor") && !self.hushed.contains(&p) {
            self.aloud += gone;
            self.longest = self.longest.max(self.aloud);
        } else if gone > 0 {
            self.aloud = 0;
        }
        self.now = to.max(self.now);
    }
    fn run(&mut self, ms: Ms) {
        let end = self.now + ms;
        let mut same = (0, 0);
        loop {
            let planned = self.later.iter().map(|l| (l.0, l.1)).min();
            let up = |d: Duration| d.as_millis() as Ms + (d.subsec_nanos() % 1_000_000 != 0) as Ms;
            let (sound, media, rules) = (self.sound.wake(), self.media.wake().map(up), self.rules.next().map(|t| up(t.saturating_duration_since(self.from))));
            let Some(t) = [planned.map(|p| p.0), sound, media, rules].into_iter().flatten().min().filter(|t| *t <= end) else { break };
            self.pass(t);
            same = if same.0 == self.now { (same.0, same.1 + 1) } else { (self.now, 0) };
            assert!(same.1 < 3_000, "a busy loop\n{}", self.log.join("\n"));
            if planned.is_some_and(|p| p.0 <= t) {
                let i = self.later.iter().position(|l| Some((l.0, l.1)) == planned).unwrap();
                let f = self.later.remove(i).2;
                f(self);
            } else if sound.is_some_and(|w| w <= t) {
                self.hear(Hears::Tick);
            } else if media.is_some_and(|w| w <= t) {
                self.media.tick(self.since_start());
                self.answers();
            } else {
                self.think(In::Look);
            }
            if let Some(p) = self.plan.clone().filter(|_| !self.fixing) {
                self.fix(p);
            }
        }
        self.pass(end);
    }

    // ── what the brains hear and do ─────────────────────────────────────────────────────────────────────────────────────────

    fn hear(&mut self, i: Hears) {
        let acts = self.sound.step(self.now, wall(self.now), i);
        let view = self.sound.view();
        if *self.w.sound != view {
            self.w.sound = view.into();
            self.after(0, |e| e.think(In::Event(Event::Sound(SoundEvent::Changed), false)));
        }
        for a in acts {
            if !matches!(a, Act::Tell(SoundEvent::Changed) | Act::Watch(_) | Act::Keep(_)) {
                self.say(format!("sound: {a:?}"));
            }
            match a {
                Act::Tell(SoundEvent::Changed) => {}
                Act::Tell(x) => self.after(0, move |e| e.think(In::Event(Event::Sound(x), false))),
                Act::Failed { address, text, .. } => self.after(30, move |e| e.think(In::Event(Event::Sound(SoundEvent::ConnectFailed(address, text.into())), false))),
                Act::Output { id, roles } => self.after(20, move |e| e.choose(true, &id, roles)),
                Act::Mic { id, roles } => self.after(20, move |e| e.choose(false, &id, roles)),
                Act::Hush(ids) => {
                    self.hushed.extend(ids);
                    self.muted();
                }
                Act::Unhush => {
                    self.hushed.clear();
                    self.muted();
                }
                Act::Ask { address, want, halves, .. } => self.asked(address, want, &halves),
                Act::Cut(a) => self.after(50, move |e| e.goes(a, 0)),
                Act::Radio(on) => self.after(100, move |e| {
                    e.pc.bluetooth = Some(on);
                    if !on {
                        e.goes(PAIR, 0);
                        e.goes(MAX, 0);
                    }
                    e.look();
                }),
                Act::Fix(p) => self.plan = Some(p),
                _ => {}
            }
        }
    }
    /// The volume part sees that an output was muted or not any more, and that no key was pressed for it.
    fn muted(&mut self) {
        self.after(20, |e| e.think(In::Event(Event::Loud(LoudEvent::Volume { from: 0.4, to: 0.4, by: By::Person }), false)));
    }
    fn think(&mut self, i: In) {
        let now = Now { at: self.from + self.since_start(), wall: wall(self.now) };
        for o in self.rules.step(now, &self.w, i, &|_, _| false) {
            let (word, feed) = super::tests::word(&o);
            if !feed {
                self.say(format!("rules: {word}"));
            }
            match o {
                Out::Cmd(Cmd::Sound(c)) => {
                    // Both buds are out, and the person wants to hear it from the speakers then.
                    self.private &= !matches!(c, SoundCmd::Output(_));
                    self.after(1, move |e| e.hear(Hears::Cmd(c)));
                }
                Out::Cmd(Cmd::Media(m)) => self.after(0, move |e| e.tell_media(m)),
                Out::Cmd(Cmd::Loud(LoudCmd::Lower(k, by))) => self.keep(k.0, by.is_some()),
                Out::Cmd(Cmd::Loud(LoudCmd::MuteProgram(k, on))) => self.keep(k.0, on),
                Out::Show(Show::Volume { .. }, _) => {
                    self.wrong.insert("a volume bar, and nobody has touched the volume".into());
                }
                _ => {}
            }
        }
    }
    fn keep(&mut self, k: String, low: bool) {
        if low {
            self.lowered.insert(k);
        } else {
            self.lowered.remove(&k);
        }
    }
    /// The person clicks something in our app: the same way as in `Core::ask`.
    fn ask(&mut self, c: Cmd) {
        self.say(format!("person: {c:?}"));
        self.think(In::Asked(c.clone(), From::Window));
        if let Cmd::Sound(x) = c.clone()
            && !does(&c)
        {
            self.hear(Hears::Cmd(x));
        }
    }

    // ── the player ──────────────────────────────────────────────────────────────────────────────────────────────────────────

    fn tell_media(&mut self, m: MediaCmd) {
        let now = self.since_start();
        self.round += 1;
        match m {
            MediaCmd::Pause(why) => {
                if why == "sleep timer" || why.contains("sleep") && self.plays {
                    self.ended = Some(why);
                }
                self.asked = Some(self.now);
                if why == base::media::BUD_OUT {
                    self.media.squeezed(now);
                }
                self.media.pause(now);
                // An old player is found by its sound, and that takes a moment. A newer command ends the search.
                let round = self.round;
                self.after(150, move |e| {
                    if !e.listed && e.plays && e.round == round {
                        e.media.see(e.since_start(), OLD, Is::Playing, 0, true);
                        e.media.pause_one(e.since_start(), OLD);
                        e.answers();
                    }
                });
            }
            MediaCmd::Resume => self.media.resume(now, s(self.w.settings.pods.resume_minutes as u64 * 60)),
            MediaCmd::Forget => self.media.forget(),
            // Only when the person has just clicked on Connect, and wants music then.
            MediaCmd::Play => {
                self.ended = None;
                self.media.forget();
                self.after(self.slow, |e| e.player(true));
            }
            _ => self.round -= 1,
        }
        self.answers();
    }
    /// What the media part wants from the player, and what it reports.
    fn answers(&mut self) {
        for d in self.media.take() {
            match d {
                Do::Pause(id) | Do::Play(id) | Do::PlayStream(id) => {
                    let on = !matches!(d, Do::Pause(_));
                    self.after(self.slow, move |e| {
                        if on && let Some(who) = e.ended {
                            e.wrong.insert(format!("music starts by itself, although it was ended on purpose ({who})"));
                        }
                        e.say(format!("the player {}", if on { "goes on" } else { "pauses" }));
                        e.media.answered(e.since_start(), id, true);
                        e.player(on);
                        if id == OLD && on {
                            e.media.gone(e.since_start(), OLD);
                        }
                        e.answers();
                    });
                }
                Do::DidPause(n) => self.after(0, move |e| e.think(In::Event(Event::Media(MediaEvent::PausedByUs(n)), false))),
                Do::DidPlay(_) => {}
            }
        }
    }
    /// The player starts or stops, whoever wanted it.
    fn player(&mut self, on: bool) {
        self.plays = on;
        let (now, is) = (self.since_start(), if on { Is::Playing } else { Is::Paused });
        if self.listed {
            self.media.see(now, LISTED, is, 7, false);
        } else if self.media.holds(OLD) && !on {
            self.media.see(now, OLD, is, 0, true);
        } else if self.media.holds(OLD) {
            // Nobody tells anything about old players. The media part listens to those it holds.
            self.after(1_500, |e| {
                if e.plays && e.media.holds(OLD) {
                    e.media.heard(OLD);
                    e.media.gone(e.since_start(), OLD);
                    e.answers();
                }
            });
        }
        self.answers();
        let m = Arc::make_mut(&mut self.w.media);
        m.players[0].playing = on && self.listed;
        self.think(In::Event(Event::Media(MediaEvent::Changed), false));
        if on {
            self.meters();
        } else {
            self.stopped = self.now;
            self.after(METERS, |e| e.meters());
        }
        self.look();
    }
    fn meters(&mut self) {
        let (player, game) = (self.plays || self.stopped > 0 && self.now < self.stopped + METERS, self.game);
        for p in &mut Arc::make_mut(&mut self.w.loud).programs {
            p.playing = player && p.name == "Spotify" || game && p.name == "Fortnite";
        }
        self.think(In::Event(Event::Loud(LoudEvent::Changed), false));
    }
    fn person_plays(&mut self, on: bool) {
        if on == self.plays {
            return;
        }
        self.say(format!("person: {}", if on { "play" } else { "pause" }));
        // If our own pause is just on its way, nobody can tell whose it was.
        let ours = self.asked.is_some_and(|t| self.now < t + 1_200);
        self.ended = (!on && !ours).then_some("the person");
        // Whoever starts it while it comes from the speakers wants to hear it there.
        self.private = on && self.headset(&self.place());
        self.player(on);
    }

    // ── Windows ─────────────────────────────────────────────────────────────────────────────────────────────────────────────

    /// Where the music comes out.
    fn place(&self) -> String {
        self.pc.ends.output[1].clone().unwrap_or_default()
    }
    fn there(&self, id: &str) -> bool {
        self.pc.ends.outputs.iter().any(|e| e.id == id)
    }
    fn headset(&self, id: &str) -> bool {
        matches!(id, "Pods" | "Max")
    }
    /// Windows tells the sound part how everything is now.
    fn look(&mut self) {
        let place = self.place();
        self.pc.uses.retain(|u| u.program.name != "Spotify");
        if self.plays {
            self.private |= self.headset(&place);
            self.pc.uses.push(Use { end: place, pid: 7, program: Program { key: ProgramKey("spotify.exe".into()), name: "Spotify".into() } });
        }
        self.hear(Hears::World(self.pc.clone()));
    }
    fn choose(&mut self, output: bool, id: &str, roles: Roles) {
        let (all, d) = if output { (&self.pc.ends.outputs, &mut self.pc.ends.output) } else { (&self.pc.ends.mics, &mut self.pc.ends.mic) };
        if !all.iter().any(|e| e.id == id) {
            return;
        }
        (0..3).filter(|r| roles[*r]).for_each(|r| d[r] = Some(id.into()));
        if output && roles[0] {
            self.recent.retain(|x| x != id);
            self.recent.insert(0, id.into());
        }
        self.look();
    }
    fn pair(&self, address: u64) -> (String, String, u128) {
        let k = self.pc.headsets.iter().find(|k| k.address == address).unwrap();
        (k.name.clone(), format!("{} mic", k.name), k.container)
    }
    fn link(&mut self, address: u64, up: bool) {
        self.pc.headsets.iter_mut().find(|k| k.address == address).unwrap().connected = up;
        self.hear(Hears::Link { address, call: false, up, by_hand: false });
    }
    /// The headphones are asked for something. One answer is enough, however often they were asked before it came.
    fn asked(&mut self, address: u64, want: Ask, halves: &[Half]) {
        match want {
            Ask::Connect if halves == [Half::Calls] => self.after(200, move |e| e.mic_comes(address)),
            Ask::Connect => {
                if let Some(ms) = self.answer {
                    let times = self.left.len();
                    self.after(ms, move |e| {
                        if e.left.len() == times {
                            e.comes(address)
                        }
                    });
                }
            }
            Ask::Disconnect if halves.len() == 2 => self.after(300, move |e| e.goes(address, 2_000)),
            Ask::Disconnect => {}
        }
    }
    fn comes(&mut self, address: u64) {
        let (out, _, c) = self.pair(address);
        if !self.pc.alive || self.there(&out) || self.pc.bluetooth != Some(true) {
            return;
        }
        self.say(format!("Windows: {out} is there"));
        self.came.push(self.now);
        self.near(address, Doing::Idle);
        self.link(address, true);
        self.pc.ends.outputs.insert(0, end(&out, c));
        self.look();
        self.after(600, move |e| e.mic_comes(address));
    }
    fn mic_comes(&mut self, address: u64) {
        let (out, mic, c) = self.pair(address);
        if !self.there(&out) || self.pc.ends.mics.iter().any(|m| m.id == mic) {
            return;
        }
        self.pc.ends.mics.push(end(&mic, c));
        self.look();
        self.after(400, move |e| e.choose(false, &mic, [true; 3]));
    }
    /// The output goes, and the link so much later.
    fn goes(&mut self, address: u64, link: Ms) {
        let (out, mic, _) = self.pair(address);
        if self.there(&out) {
            self.say(format!("Windows: {out} is gone"));
            self.left.push(self.now);
            self.near(address, Doing::Free);
        }
        self.pc.ends.outputs.retain(|e| e.id != out);
        self.pc.ends.mics.retain(|e| e.id != mic);
        let to = self.recent.iter().find(|r| self.there(r)).cloned();
        self.pc.ends.output.iter_mut().filter(|d| d.as_deref() == Some(&out)).for_each(|d| *d = to.clone());
        self.pc.ends.mic.iter_mut().filter(|d| d.as_deref() == Some(&mic)).for_each(|d| *d = Some("my mic".into()));
        if link == 0 {
            self.link(address, false);
        } else {
            self.after(link, move |e| {
                if !e.there(&out) {
                    e.link(address, false);
                    e.look();
                }
            });
        }
        self.look();
    }
    /// Windows' sound service starts again. The headphones are back with it, or later.
    fn restarts(&mut self, back_after: Option<Ms>) {
        self.say("Windows' sound service stops".into());
        let ends = std::mem::take(&mut self.pc.ends);
        self.pc.alive = false;
        self.look();
        self.after(1_500, move |e| {
            e.say("Windows' sound service is back".into());
            (e.pc.alive, e.pc.ends) = (true, ends);
            match back_after {
                Some(ms) if e.there("Pods") => {
                    e.goes(PAIR, 0);
                    e.after(ms, |e| e.comes(PAIR));
                }
                _ => e.look(),
            }
        });
    }
    /// What the AirPods part hears of them from the air.
    fn near(&mut self, address: u64, doing: Doing) {
        if let Some(p) = Arc::make_mut(&mut self.w.pods).pairs.iter_mut().find(|p| p.address == address) {
            p.doing = doing;
            self.after(300, |e| e.think(In::Event(Event::Pods(PodsEvent::Changed), false)));
        }
    }
    fn case(&mut self, inside: bool) {
        self.say(if inside { "into the case" } else { "out of the case" }.into());
        if inside {
            self.ears(false, false);
        }
        Arc::make_mut(&mut self.w.pods).pairs[0].in_case = inside;
        if inside {
            self.after(2_500, |e| e.goes(PAIR, 0));
        } else {
            self.think(In::Event(Event::Pods(PodsEvent::TakenOut(PAIR)), false));
            self.after(1_500, |e| e.ears(true, true));
        }
    }
    /// What the buds say, as the AirPods part tells it.
    fn ears(&mut self, left: bool, right: bool) {
        let now = Ears { left: Some(left), right: Some(right) };
        let Some(p) = Arc::make_mut(&mut self.w.pods).pairs.first_mut() else { return };
        let before = std::mem::replace(&mut p.ears, now);
        p.in_case = false;
        if before != now {
            self.say(format!("ears: {left} {right}"));
            self.think(In::Event(Event::Pods(PodsEvent::Ears { address: PAIR, before, now }), false));
        }
    }

    // ── Fix sound, with the real order of its ways ──────────────────────────────────────────────────────────────────────────

    fn fix(&mut self, p: FixPlan) {
        (self.fixing, self.way) = (true, 0);
        self.was = std::array::from_fn(|r| self.pc.ends.output[r].as_ref() == Some(&p.output));
        let (step, ok) = fix::run(&p, self);
        (self.fixing, self.plan) = (false, None);
        self.say(format!("Fix sound is done: way {step}, {ok}"));
        self.hear(Hears::FixDone { step, ok });
        self.look();
    }
    fn target(&self) -> String {
        self.plan.as_ref().map(|p| p.output.clone()).unwrap_or_default()
    }
}
impl fix::World for Evening {
    fn step(&mut self, n: u8) {
        self.way = n;
        self.say(format!("Fix sound tries way {n}"));
        self.hear(Hears::FixStep(n));
    }
    fn flows(&mut self) -> bool {
        self.run(1_600);
        self.heals <= self.way && fix::World::ready(self)
    }
    fn halves(&mut self) -> (Option<bool>, Option<bool>) {
        (Some(true), Some(true))
    }
    fn ready(&mut self) -> bool {
        // They can be connected and have no output yet. Then only the headset is known.
        match (self.target(), self.plan.as_ref().and_then(|p| p.headset)) {
            (t, Some((a, _))) if t.is_empty() => self.there(&self.pair(a).0),
            (t, _) => self.there(&t),
        }
    }
    fn ask(&mut self, want: Ask, halves: &[Half]) {
        if let Some((a, _)) = self.plan.as_ref().and_then(|p| p.headset) {
            self.asked(a, want, halves);
        }
    }
    fn detour(&mut self, by: &str) {
        let id = self.target();
        // As the real one does it: only what is still there goes to the detour, and only what is still on the detour goes back. Meanwhile
        // somebody may have picked something else, or headphones came.
        let there = fix::still_on(&id, self.was, &self.pc.ends.output);
        if there == [false; 3] {
            return;
        }
        self.hushed.insert(by.into());
        self.choose(true, by, there);
        self.run(800);
        let still = fix::still_on(by, self.was, &self.pc.ends.output);
        self.choose(true, &id, still);
        self.run(400);
        self.hushed.clear();
    }
    fn wait(&mut self, ms: u64) {
        self.run(ms);
    }
    fn stop(&mut self) -> bool {
        false
    }
}
fn wall(ms: Ms) -> SystemTime {
    SystemTime::UNIX_EPOCH + s(1_800_000_000) + Duration::from_millis(ms)
}

/// One evening. Gives back what was wrong in the end, the steps, and the whole story.
fn evening(seed: u64) -> (Vec<String>, String) {
    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1234_5678);
    let airpods = d.roll(2) == 0;
    let mut set = Settings { set_up: true, ..Settings::fresh() };
    set.sound.hush_speakers = d.roll(2) == 0;
    set.pods.pause = d.of(&[AutoPause::OneOut, AutoPause::OneOut, AutoPause::BothOut, AutoPause::Never]);
    set.pods.quieter_instead = d.roll(6) == 0;
    (set.pods.mute_games, set.pods.play_on_connect, set.pods.to_speakers) = (d.roll(3) == 0, d.roll(4) == 0, d.roll(8) == 0);
    // Connections nobody clicked for.
    set.pods.connect = d.of(&[AutoConnect::Off, AutoConnect::Off, AutoConnect::Ask, AutoConnect::Yes]);
    (set.pods.connect_on_play, set.pods.give_back) = (d.roll(6) == 0, d.of(&[None, None, None, Some(5)]));
    let (alone, stays) = (set.pods.connect != AutoConnect::Yes && !set.pods.connect_on_play, !set.pods.to_speakers);
    let mut e = Evening::new(airpods, set);
    (e.listed, e.slow) = (d.roll(4) != 0, d.of(&[60, 300, 900]));
    let two = d.roll(3) == 0;

    let mut steps = vec![];
    let (mut own, mut wish) = ("speakers", None);
    // The person moved the sound away from the headphones themselves, or did so while they came or left: then there is no right place.
    let (mut moved, mut picked) = (false, None);
    for _ in 0..3 + d.roll(6) {
        e.answer = d.of(&[Some(1_500), Some(4_000), Some(9_000), None]);
        e.heals = d.of(&[1, 3, 4, 9]);
        let (there, in_room) = (e.there("Pods"), !e.headset(&e.place()));
        let step = match d.roll(if two { 25 } else { 22 }) {
            0 | 1 => {
                e.ask(Cmd::Sound(SoundCmd::Connect(PAIR)));
                (wish, moved) = (Some(true), false);
                "connect"
            }
            2 => {
                e.ask(Cmd::Sound(SoundCmd::Disconnect(PAIR)));
                wish = Some(false);
                "disconnect"
            }
            3 => {
                e.goes(PAIR, 0);
                wish = None;
                "they leave"
            }
            4 => {
                if !there && e.pc.alive {
                    // After a short gap everything is as before, also what was moved away by hand.
                    (wish, moved) = (None, moved && e.left.last().is_some_and(|l| e.now - l < 25_000));
                    e.comes(PAIR);
                }
                "they come"
            }
            5 | 6 => {
                e.person_plays(true);
                "play"
            }
            7 => {
                e.person_plays(false);
                "pause"
            }
            8 | 9 if airpods => {
                let both = d.of(&[(false, true), (true, false), (false, false)]);
                e.ears(both.0, both.1);
                "a bud out"
            }
            8 | 9 => "nothing",
            10 | 11 => {
                e.ears(true, true);
                "both in"
            }
            12 if e.pc.alive => {
                e.say("person: picks the monitor in Windows".into());
                e.choose(true, "monitor", [true; 3]);
                (own, moved, picked, e.private) = ("monitor", true, Some(e.now), false);
                "picks the monitor"
            }
            13 => {
                e.ask(Cmd::Sound(SoundCmd::Fix));
                // It may connect the pair that has just been there.
                wish = None;
                "fix sound"
            }
            14 if e.pc.alive && !e.fixing => {
                e.restarts(d.of(&[None, Some(3_000)]));
                "the sound service starts again"
            }
            15 => {
                e.say("the PC sleeps".into());
                e.think(In::Sleep);
                e.run(500);
                e.goes(PAIR, 0);
                e.goes(MAX, 0);
                // Nothing sounds in the meantime, whatever plays.
                e.now += d.of(&[60_000, 3_600_000]);
                e.say("the PC wakes up".into());
                e.hear(Hears::Cmd(SoundCmd::WakeUp));
                e.think(In::Wake);
                wish = None;
                "sleep and wake"
            }
            16 if e.pc.alive && !e.there("wired") => {
                e.say("wired headphones are plugged in".into());
                e.pc.ends.outputs.push(end("wired", 5));
                e.look();
                if in_room {
                    // Also when the pair was only away for a moment: whoever plugs them in wants to hear them.
                    (own, moved, picked, e.private) = ("wired", true, Some(e.now), false);
                    e.after(100, |e| e.choose(true, "wired", [true; 3]));
                }
                "wired headphones"
            }
            17 => {
                e.ask(Cmd::Sound(SoundCmd::Bluetooth(false)));
                e.run(4_000);
                e.ask(Cmd::Sound(SoundCmd::Bluetooth(true)));
                wish = None;
                "Bluetooth off and on"
            }
            18 => {
                e.ask(Cmd::App(AppCmd::SleepTimer(Some(5))));
                "sleep timer"
            }
            19 if airpods => {
                let inside = e.w.pods.pairs[0].in_case;
                e.case(!inside);
                "into the case or out of it"
            }
            20 if airpods && !there => {
                e.near(PAIR, d.of(&[Doing::Playing, Doing::Idle, Doing::Free]));
                "the phone takes them or lets them go"
            }
            21 => {
                e.game = !e.game;
                e.meters();
                "a game"
            }
            22 => {
                e.comes(MAX);
                "the other pair comes"
            }
            23 => {
                e.goes(MAX, 0);
                "the other pair leaves"
            }
            24 => {
                e.ask(Cmd::Sound(if d.roll(2) == 0 { SoundCmd::Connect(MAX) } else { SoundCmd::Disconnect(MAX) }));
                "connect or disconnect the other pair"
            }
            _ => "nothing",
        };
        steps.push(step);
        e.run(d.of(&[200, 700, 2_500, 8_000, 30_000, 400_000]));
    }
    e.ask(Cmd::App(AppCmd::SleepTimer(None)));
    // Long enough for three tries to connect by itself.
    e.answer = None;
    e.run(150_000);
    if !e.hushed.is_empty() || e.sound.view().busy.is_some() {
        // Something has begun in the last moment.
        e.run(40_000);
    }

    let (there, place) = (e.there("Pods"), e.place());
    let quick = picked.is_some_and(|p| e.left.iter().chain(&e.came).any(|t| t.abs_diff(p) < 3_200));
    let mut wrong: Vec<String> = e.wrong.iter().cloned().collect();
    let mut say = |bad: bool, what: String| if bad { wrong.push(what) };
    // The slowest player, and one that has to be found first, needs about a second.
    say(e.longest > 1_500 && stays, "music for headphones in the room".into());
    say(!e.hushed.is_empty(), "an output stays silent because of us".into());
    say(e.sound.view().busy.is_some(), "still busy".into());
    say(wish == Some(false) && there && alone, "connected, although the last click was Disconnect".into());
    let bud_out = e.w.pair(PAIR).is_some_and(|p| p.ears != Ears { left: Some(true), right: Some(true) });
    say(!e.lowered.is_empty() && !bud_out, "a program stays low because of us".into());
    if !quick && stays {
        let max = e.there("Max");
        say(there && !moved && !max && place != "Pods", "connected, but the sound isn't there".into());
        say(!there && !max && place != own, format!("gone, and the sound is on {place} and not on {own}"));
        say(!e.there(&place), "the sound goes nowhere".into());
    }
    let story = format!("evening {seed}, {}: {steps:?}\n{}", if airpods { "AirPods" } else { "headphones without adverts" }, e.log.join("\n"));
    (wrong, story)
}

#[test]
fn every_evening_ends_well() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    if let Some(seed) = number("EVENING") {
        let (wrong, story) = evening(seed);
        println!("{story}");
        assert!(wrong.is_empty(), "{wrong:?}");
        return;
    }
    // Every kind of trouble once, with its shortest story.
    let mut found: BTreeMap<String, (u32, String)> = BTreeMap::new();
    let all = number("EVENINGS").unwrap_or(4_000);
    for seed in 0..all {
        let (wrong, story) = evening(seed);
        for w in wrong {
            let f = found.entry(w).or_insert((0, story.clone()));
            f.0 += 1;
            if story.len() < f.1.len() {
                f.1 = story.clone();
            }
        }
    }
    let text: Vec<_> = found.iter().map(|(what, (n, story))| format!("── {what}: {n} of {all}\n{story}\n")).collect();
    assert!(found.is_empty(), "{} kinds of trouble\n\n{}", found.len(), text.join("\n"));
}
