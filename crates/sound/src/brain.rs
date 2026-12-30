//! Decides. Nothing in here asks Windows anything or changes anything. It is told what is true right now ([`World`]), what somebody asked
//! for and what time it is, and answers with a list of things to do ([`Act`]). So every rule can be tested with made-up events and time.
//!
//! Windows' messages come late, twice, or in another order. So the rules compare what is true now with what was true before, and never
//! rely on a single message.
use crate::{
    ends::{End, Snapshot, Use},
    keep::Kept,
    nodes::{Half, Known, Want},
};
use base::{
    Settings, log,
    loud::ProgramKey,
    settings::{CallMode, MyMic, address_key},
    sound::*,
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
    time::SystemTime,
};

/// Milliseconds since the start of the app.
pub type Ms = u64;

/// Leave them alone for this long before asking a second time. Asking every 2.5 to 4.5 s kept AirPods from connecting at all.
pub const AGAIN: Ms = 8_000;
/// Then it's time for an honest sentence.
pub const GIVE_UP: Ms = 20_000;
/// They sometimes come after we have given up. Then it was still us.
const LATE: Ms = 15_000;
/// Whoever was sent away and comes back by itself within this time hasn't understood it.
const SENT_AWAY: Ms = 10_000;
/// Right after a goodbye they are still busy with it.
const GOODBYE: Ms = 1_500;
/// A connection that somebody wanted and that broke may come back by itself.
const BACK_AGAIN: Ms = 20_000;
/// Within this time after a headset came, it's Windows that makes its microphone the default. Later it's the person.
const NEW_MIC: Ms = 15_000;
/// The old output is gone and Windows has jumped to another one. If it's still there after this time, that's how it is now.
const SETTLE: Ms = 3_000;
/// So long the good output of a headset may be behind the one for calls (Windows 10).
const BETTER: Ms = 3_000;
/// Windows moves the sound off a headset that is leaving, and we may see that a moment before we see it leave. Nobody clicks so fast.
const JUMP: Ms = 120;
/// The speakers stay silent this much longer, until players have been paused or programs have moved.
const HUSH_MORE: Ms = 1_500;
/// Speakers are never silent for longer than this because of us, and while "Fix sound" sends the headphones away and back.
const HUSH_MOST: Ms = GIVE_UP + 3_000;
const HUSH_FIX: Ms = 45_000;
/// They have answered. If there is still no sound after this time, the room gets it back.
const HUSH_LINK: Ms = 8_000;
/// "Fix sound" always answers. If it doesn't after this, something hangs that isn't coming back.
const FIX_MOST: Ms = 90_000;
/// When it's clear how a connection ended.
const HOW_ENDED: Ms = 1_000;
/// A gap up to this long is one drop-out. If they aren't back by then, they are gone.
const GONE: Ms = 3_000;
const SAME_GAP: Ms = 30_000;
/// A link that is gone again so soon never worked.
const BLINK: Ms = 5_000;
/// Never touch call mode so soon after connecting: it can leave them without sound.
/// The link for calls comes up half a second before its program can be seen at the microphone (measured on AirPods Pro 3).
const NAME: Ms = 1_500;
const CALLS_AGAIN: Ms = 30_000;
const CALLS_CALM: Ms = 10_000;
/// A sound system that starts again needs less than this.
const HOW_LONG_DEAD: Ms = 2_500;
/// Call mode stays on for so long after a call (5.8).
const AFTER_CALL: Ms = 30_000;

/// What is true right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    /// Windows' sound system answers.
    pub alive: bool,
    pub ends: Snapshot,
    pub headsets: Vec<Known>,
    pub bluetooth: Option<bool>,
    /// Programs that play or record right now, without ourselves.
    pub uses: Vec<Use>,
    /// The person is in Windows' own sound or Bluetooth settings.
    pub settings_open: bool,
    /// The default microphone for calls is muted, and its level from 0 to 1.
    pub mic_muted: bool,
    pub mic_level: Option<(String, f32)>,
}
impl World {
    /// The output of a headset for good sound, if it is ready. Windows 10 also shows one only for calls.
    fn output_of(&self, k: &Known) -> Option<&End> {
        self.ends.outputs.iter().filter(|e| e.container == k.container && k.container != 0).min_by_key(|e| e.hands_free)
    }
    fn mic_of(&self, k: &Known) -> Option<&End> {
        self.ends.mics.iter().find(|e| e.container == k.container && k.container != 0)
    }
    /// Does this microphone belong to a Bluetooth headset?
    fn is_headset_mic(&self, id: &str) -> bool {
        self.ends.mics.iter().any(|m| m.id == id && m.container != 0 && self.headsets.iter().any(|k| k.container == m.container))
    }
    fn has_output(&self, id: &str) -> bool {
        self.ends.outputs.iter().any(|e| e.id == id)
    }
    /// Does this output belong to this headset? Windows 10 shows two for one.
    fn is_of(&self, id: &str, k: &Known) -> bool {
        self.ends.outputs.iter().any(|e| e.id == id && e.container == k.container && k.container != 0)
    }
    /// Or to any headset?
    fn is_headset(&self, id: &str) -> bool {
        self.headsets.iter().any(|k| self.is_of(id, k))
    }
    fn has_mic(&self, id: &str) -> bool {
        self.ends.mics.iter().any(|e| e.id == id)
    }
}

/// For programs, music, calls.
pub type Roles = [bool; 3];

/// Everything the gentle ways of "Fix sound" need to know.
#[derive(Clone, Debug, PartialEq)]
pub struct FixPlan {
    /// The headset, if the sound goes to one, or should.
    pub headset: Option<(u64, u128)>,
    /// Empty = the headset is connected and has no output, and we have never seen one. It will turn up under its container.
    pub output: String,
    /// Another output for a moment, silent meanwhile.
    pub detour: Option<String>,
    /// The program that uses its microphone right now.
    pub in_call: Option<String>,
    pub calls_wanted: bool,
    /// Pressed again within a minute: the gentle ways didn't help, so start with the strong one.
    pub again: bool,
}

/// Something to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Tell(SoundEvent),
    Output { id: String, roles: Roles },
    Mic { id: String, roles: Roles },
    /// Mute these outputs until `Unhush`.
    Hush(Vec<String>),
    Unhush,
    Ask { address: u64, container: u128, want: Want, halves: Vec<Half> },
    /// They didn't let go. Drop the whole link.
    Cut(u64),
    /// Didn't work. Windows' own log may know better why.
    Failed { address: u64, ago: Ms, text: &'static str },
    CallMode { address: u64, on: bool },
    Radio(bool),
    MuteMics { ids: Vec<String>, on: bool },
    MicLevel { id: String, level: f32 },
    ProgramOutput { key: ProgramKey, id: Option<String> },
    /// This program follows Windows again if it runs and still has one of these outputs.
    TakeBack { key: ProgramKey, ids: Vec<String> },
    Fix(FixPlan),
    /// Look whether the sound of this output keeps flowing, or stop looking.
    Watch(Option<String>),
    Keep(Kept),
}

/// What happened.
#[derive(Debug)]
pub enum In {
    World(World),
    Cmd(SoundCmd),
    /// A link came or went. `by_hand` = the person was in Windows' own settings at that moment.
    Link { address: u64, call: bool, up: bool, by_hand: bool },
    /// The sound stood still for so long and goes on now.
    Stall { id: String, ms: u32 },
    /// Windows answered a request about call mode. The error 5 means that it wants an administrator, and 0 that we only pretended.
    CallModeDone { address: u64, on: bool, result: Result<(), u32> },
    /// The test mode only said what it would do, so nothing will come.
    Pretended(u64),
    FixStep(u8),
    FixDone { step: u8, ok: bool },
    Tick,
}

// What a person reads when connecting didn't work.

pub fn asleep() -> &'static str {
    base::t!("They didn't answer. Take them out of the case, keep them near the PC and try again.")
}
pub fn no_sound() -> &'static str {
    base::t!("They are connected, but Windows gives them no sound. Try Fix sound.")
}
pub fn broken() -> &'static str {
    base::t!("The PC and the headphones don't recognise each other any more. Remove them in Windows' Bluetooth settings and pair them again.")
}
pub fn no_bluetooth() -> &'static str {
    base::t!("Bluetooth is off. Switch it on and try again.")
}
pub fn no_adapter() -> &'static str {
    base::t!("This PC has no Bluetooth right now. If it comes from a USB stick, plug it in again.")
}
pub fn not_set_up() -> &'static str {
    base::t!("These headphones aren't set up on this PC yet. Pair them in Windows' Bluetooth settings first.")
}

struct Lost {
    at: Ms,
    wall: SystemTime,
    asked: bool,
    by_hand: bool,
    /// Something was playing on it.
    playing: bool,
    /// What it was the default for, and where the sound was.
    was: Roles,
    on: [Option<String>; 3],
    told_how: bool,
    told_drop: bool,
}

#[derive(Default)]
struct Head {
    ready: bool,
    since: Ms,
    /// Its output, also while it isn't there.
    out: Option<String>,
    /// Its output for good sound has been there since it came. And since when there is only the one for calls.
    stereo: bool,
    only_calls: Option<Ms>,
    /// Somebody wanted this connection.
    wanted: bool,
    lost: Option<Lost>,
    /// The defaults before it came.
    before: [Option<String>; 3],
    /// Its microphone came at this moment, and how often we put the person's own one back since.
    mic_came: Option<Ms>,
    put_back: [u8; 3],
    /// Nothing to go back to, and we have said so.
    only_mic: bool,
    link_up: Option<Ms>,
    link_down: Option<Ms>,
    /// When it lost a link that never worked.
    blinks: Vec<Ms>,
    told_broken: Option<Ms>,
    /// The person was in Windows' settings when the link came up.
    by_hand: Option<Ms>,
    /// A connection until this moment still counts as ours.
    ours_until: Ms,
    /// The last moment that a program played on it.
    played: Option<Ms>,
    /// The last moment that a program used its microphone, and which one.
    mic_used: Option<(Ms, String)>,
    asked_half: bool,
    heard: Option<(Ms, Option<u8>, Option<i16>)>,
    /// Call mode: what the person asked for by hand, when Windows last refused, and how often in a row while they were connected.
    calls_wish: Option<bool>,
    calls_refused: Option<(Ms, u8)>,
}

/// Windows' sound system doesn't answer.
struct Dead {
    at: Ms,
    wall: SystemTime,
    /// Headsets that played something at that moment.
    playing: Vec<u64>,
    /// How everything was before.
    world: World,
    told: bool,
}

struct Attempt {
    address: u64,
    /// Can be a moment ahead, while they are still saying goodbye. Until then nobody has asked them.
    began: Ms,
    wall: SystemTime,
    asks: u8,
    /// The speakers are silent for it, or were.
    hushed: bool,
}
struct Parting {
    address: u64,
    began: Ms,
    cut: bool,
    /// They came although somebody had pressed Stop. Nobody was told that they are here, so nobody has to hear that they go.
    uninvited: bool,
}
struct Hush {
    ids: Vec<String>,
    began: Ms,
    /// Over at this moment, once it's known.
    until: Option<Ms>,
}
struct Fixing {
    address: Option<u64>,
    step: u8,
    began: Ms,
    /// The two outputs between which way 3 moves the sound.
    ways: [Option<String>; 2],
    /// We have sent them away at this moment, with the sound for these roles, and they aren't back yet. Nobody needs to hear about that
    /// unless they stay away.
    away: Option<(Ms, Roles)>,
}

/// Since when the sound of one role goes where it goes, whether that was us, and where it went before.
#[derive(Default)]
struct Place {
    at: Ms,
    ours: bool,
    from: Option<String>,
}

/// A default that we set ourselves.
struct Mine {
    id: String,
    role: usize,
    at: Ms,
}

pub struct Brain {
    s: Arc<Settings>,
    pub kept: Kept,
    w: World,
    now: Ms,
    wall: SystemTime,
    started: bool,
    dead: Option<Dead>,
    /// All outputs disappeared at once, and none is back yet.
    vanished: bool,
    /// Windows' sound system started again at this moment.
    restarted: Option<Ms>,
    /// The PC woke up at this moment.
    woke: Option<Ms>,
    heads: BTreeMap<u64, Head>,
    attempt: Option<Attempt>,
    /// Pairs that somebody has just sent away, or whose attempt was stopped, and until when that counts. What was asked can't be taken
    /// back, and some come back by themselves, so they may still turn up.
    stopped: BTreeMap<u64, Ms>,
    partings: Vec<Parting>,
    hush: Option<Hush>,
    fixing: Option<Fixing>,
    last_fix: Option<Ms>,
    places: [Place; 3],
    /// The person picked another output by hand at this moment. `maybe` = just now, if a headset doesn't turn out to be leaving.
    chose: [Option<Ms>; 3],
    maybe: [Option<Ms>; 3],
    /// Outputs came or went, or Windows moved a default by itself, and it isn't clear yet whether it stays that way.
    unsettled: Option<Ms>,
    /// Microphones came or went at this moment.
    mics_moved: Option<Ms>,
    mine: Vec<Mine>,
    call: Option<(u64, ProgramKey, String)>,
    /// The link that carries a voice is up for this one.
    voice: Option<u64>,
    voice_since: Ms,
    /// A program took the microphone while something played: the gap isn't measured yet.
    gap: Option<(Ms, SystemTime, u64, String)>,
    drops: VecDeque<Drop>,
    last_drop: Option<Ms>,
    listed_call: Option<Ms>,
    /// Windows was asked to switch call mode at this moment and hasn't answered yet.
    switching_calls: Option<Ms>,
    /// Windows doesn't let us switch it off, or on, and the person knows. So nobody tries again until they pick something else. And what
    /// the setting becomes because of that: that's not the person.
    calls_no: [bool; 2],
    calls_back: Option<CallMode>,
    mic_muted_by_us: bool,
    level: Option<(String, f32)>,
    level_moves: Vec<Ms>,
    given: BTreeMap<u32, String>,
    watching: Option<String>,
    alarms: BTreeSet<Ms>,
    acts: Vec<Act>,
}

impl Brain {
    pub fn new(s: Arc<Settings>, kept: Kept) -> Brain {
        Brain {
            s,
            kept,
            w: World::default(),
            now: 0,
            wall: SystemTime::now(),
            started: false,
            dead: None,
            vanished: false,
            restarted: None,
            woke: None,
            heads: BTreeMap::new(),
            attempt: None,
            stopped: BTreeMap::new(),
            partings: vec![],
            hush: None,
            fixing: None,
            last_fix: None,
            places: Default::default(),
            chose: [None; 3],
            maybe: [None; 3],
            unsettled: None,
            mics_moved: None,
            mine: vec![],
            call: None,
            voice: None,
            voice_since: 0,
            gap: None,
            drops: VecDeque::new(),
            last_drop: None,
            listed_call: None,
            switching_calls: None,
            calls_no: [false; 2],
            calls_back: None,
            mic_muted_by_us: false,
            level: None,
            level_moves: vec![],
            given: BTreeMap::new(),
            watching: None,
            alarms: BTreeSet::new(),
            acts: vec![],
        }
    }

    /// Takes in what happened and says what to do.
    pub fn step(&mut self, now: Ms, wall: SystemTime, input: In) -> Vec<Act> {
        (self.now, self.wall) = (now, wall);
        let kept = self.kept.clone();
        match input {
            In::World(w) => self.world(w),
            In::Cmd(c) => self.command(c),
            In::Link { address, call, up, by_hand } => self.link(address, call, up, by_hand),
            In::Stall { id, ms } => self.stall(&id, ms),
            In::CallModeDone { address, on, result } => self.call_mode_done(address, on, result),
            In::Pretended(address) => {
                self.attempt.take_if(|a| a.address == address);
                self.partings.retain(|p| p.address != address);
                self.fixing = None;
                self.unhush();
            }
            In::FixStep(step) => self.fix_step(step),
            In::FixDone { step, ok } => self.fix_done(step, ok),
            In::Tick => {}
        }
        self.alarms = self.alarms.split_off(&(now + 1));
        self.is_dead();
        if self.started && self.dead.is_none() {
            self.better_late();
            self.quality();
            self.chosen();
            self.settling();
            // In this order: whoever waits for a goodbye has to see that it's over.
            self.leaving();
            self.connecting();
            self.after_loss();
            self.missing_half();
            self.fix_hangs();
            self.hushing();
            self.unmeasured_gap();
            self.call_mode();
            self.watch();
        }
        if self.kept != kept {
            self.acts.push(Act::Keep(self.kept.clone()));
        }
        std::mem::take(&mut self.acts)
    }

    /// When it wants to be called again, even if nothing happens.
    pub fn wake(&self) -> Option<Ms> {
        self.alarms.first().copied()
    }
    /// Outputs are silent because of us right now, so nobody else gives them their sound back.
    pub fn hushes(&self) -> bool {
        self.hush.is_some() || self.fixing.is_some()
    }
    /// The output to which "Fix sound" sends the sound for a moment, silently (way 3).
    pub fn detour(&self) -> Option<&str> {
        self.fixing.as_ref().filter(|f| f.step == 3)?.ways[1].as_deref()
    }
    fn alarm(&mut self, at: Ms) {
        if at > self.now {
            self.alarms.insert(at);
        }
    }
    fn since(&self, t: Ms) -> Ms {
        self.now.saturating_sub(t)
    }
    fn tell(&mut self, e: SoundEvent) {
        self.acts.push(Act::Tell(e));
    }
    fn known(&self, address: u64) -> Option<Known> {
        self.w.headsets.iter().find(|k| k.address == address).cloned()
    }
    /// The output of a headset that counts. Windows 10 shows two, and the one for calls often comes first. That one only counts if no
    /// better one follows, and never once the better one has been there: then all it says is that the good sound is gone.
    fn sound_of(&mut self, k: &Known) -> Option<String> {
        let out = self.w.output_of(k).map(|e| (e.id.clone(), e.hands_free));
        let (now, h) = (self.now, self.heads.entry(k.address).or_default());
        let Some((id, calls)) = out else {
            (h.stereo, h.only_calls) = (false, None);
            return None;
        };
        if !calls {
            (h.stereo, h.only_calls) = (true, None);
            return Some(id);
        }
        let since = *h.only_calls.get_or_insert(now);
        if h.stereo {
            return None;
        }
        self.alarm(since + BETTER);
        (now >= since + BETTER).then_some(id)
    }
    /// The output of a headset, if its sound is ready.
    fn out(&self, k: &Known) -> Option<&End> {
        self.w.output_of(k).filter(|_| self.heads.get(&k.address).is_some_and(|h| h.ready))
    }
    /// They have come although somebody had sent them away, and they are leaving again. As if they weren't here.
    fn uninvited(&self, address: u64) -> bool {
        self.partings.iter().any(|p| p.address == address && p.uninvited)
    }
    fn name(&self, address: u64) -> String {
        let own = self.s.pair(address).name;
        own.or_else(|| self.known(address).map(|k| k.name)).filter(|n| !n.is_empty()).unwrap_or(base::t!("Headphones").into())
    }
    fn ignored(&self, address: u64) -> bool {
        self.s.pair(address).ignore
    }

    // ---- what is true now, against what was true before

    fn world(&mut self, w: World) {
        // Without anybody left at all, although there were several: that's not a plug, that's Windows' sound system.
        let crashed = w.alive && w.ends.outputs.is_empty() && (self.vanished || self.w.ends.outputs.len() >= 2);
        self.vanished = crashed;
        let mut old = std::mem::replace(&mut self.w, w);
        if !self.w.alive || crashed {
            if self.dead.is_none() {
                let playing = self.heads.iter().filter(|(_, h)| h.ready && h.played.is_some_and(|p| self.since(p) < 1_000)).map(|(a, _)| *a).collect();
                self.dead = Some(Dead { at: self.now, wall: self.wall, playing, world: old, told: false });
            }
            return;
        }
        if let Some(d) = self.dead.take() {
            if d.told {
                self.tell(SoundEvent::SoundSystemBack);
            }
            // Whoever is missing now has left, even if they come back in a second: until then the music would be in the room. And
            // whoever is new has come. What Windows has moved meanwhile was nobody's choice.
            old = d.world;
            (self.restarted, self.mics_moved, self.unsettled) = (Some(self.now), Some(self.now), Some(self.now));
            self.mine.clear();
            for h in self.heads.values_mut() {
                h.put_back = [0; 3];
            }
        }
        if !self.started {
            self.started = true;
            self.start();
            return;
        }
        if old.ends.outputs.iter().map(|e| &e.id).ne(self.w.ends.outputs.iter().map(|e| &e.id)) {
            self.unsettled = Some(self.now);
        }
        if old.ends.mics.iter().map(|e| &e.id).ne(self.w.ends.mics.iter().map(|e| &e.id)) {
            self.mics_moved = Some(self.now);
            for h in self.heads.values_mut() {
                h.put_back = [0; 3];
            }
        }
        self.playing(&old);
        self.headsets(&old);
        self.defaults(&old);
        self.chosen_mic(&old);
        self.microphones();
        self.quality();
        self.program_outputs();
        self.hold_level(&old);
        if self.w != old {
            self.tell(SoundEvent::Changed);
        }
    }

    /// Windows' sound system is gone, and that isn't only the moment in which it starts again or the PC wakes up.
    fn is_dead(&mut self) {
        let Some(d) = self.dead.as_ref().filter(|d| !d.told) else { return };
        let when = if self.slept() { self.woke.unwrap_or(0) + 15_000 } else { d.at + HOW_LONG_DEAD };
        if self.now < when {
            return self.alarm(when);
        }
        let (playing, wall) = (d.playing.clone(), d.wall);
        self.tell(SoundEvent::SoundSystemGone);
        for a in playing {
            self.dropped(a, Why::SoundSystem, None, wall);
        }
        if let Some(d) = &mut self.dead {
            d.told = true;
        }
    }

    /// The first look. What is connected now is simply how it is: nothing is moved, only the microphone counts as new, because Windows may
    /// have changed it before we were there.
    fn start(&mut self) {
        for k in self.w.headsets.clone() {
            let (out, mic) = (self.sound_of(&k), self.w.mic_of(&k).is_some());
            let before = self.kept.output.clone();
            let h = self.heads.entry(k.address).or_default();
            *h = Head { stereo: h.stereo, only_calls: h.only_calls, ready: out.is_some(), out, since: self.now, before, mic_came: mic.then_some(self.now), link_up: k.connected.then_some(self.now), ..Default::default() };
        }
        for r in 0..3 {
            self.stays(r);
        }
        self.unsettled = Some(self.now);
        self.own_mics();
        self.microphones();
        self.quality();
        self.tell(SoundEvent::Changed);
    }

    /// Notes who played last, before a vanished output takes that knowledge with it.
    fn playing(&mut self, old: &World) {
        for k in &self.w.headsets {
            let Some(h) = self.heads.get_mut(&k.address) else { continue };
            for w in [old, &self.w] {
                if w.output_of(k).is_some_and(|o| w.uses.iter().any(|u| u.end == o.id)) {
                    h.played = Some(self.now);
                }
                if let Some(u) = w.mic_of(k).and_then(|m| w.uses.iter().find(|u| u.end == m.id)) {
                    h.mic_used = Some((self.now, u.program.name.clone()));
                }
            }
        }
    }

    fn headsets(&mut self, old: &World) {
        let now: Vec<(Known, Option<String>, bool)> = self.w.headsets.clone().into_iter().map(|k| (k.clone(), self.sound_of(&k), self.w.mic_of(&k).is_some())).collect();
        for (k, out, mic) in &now {
            let h = self.heads.entry(k.address).or_default();
            // Its microphone can come seconds after its output.
            match (mic, h.mic_came) {
                (true, None) => (h.mic_came, h.put_back) = (Some(self.now), [0; 3]),
                (false, Some(_)) => (h.mic_came, h.only_mic) = (None, false),
                _ => {}
            }
            if k.connected && h.link_up.is_none() {
                h.link_up = Some(self.now);
            } else if !k.connected && out.is_none() && h.link_up.take().is_some() {
                h.link_down = Some(self.now);
            }
            match (out, h.ready) {
                (Some(o), false) => self.arrived(k, o, old),
                (None, true) => self.left(k.address, old),
                _ => {}
            }
        }
        // Removed in Windows while it was connected.
        let gone: Vec<u64> = self.heads.iter().filter(|(a, h)| h.ready && !now.iter().any(|n| n.0.address == **a)).map(|(a, _)| *a).collect();
        for a in gone {
            self.left(a, old);
        }
    }

    /// No better output came. Then the one for calls is all there is.
    fn better_late(&mut self) {
        if self.heads.values().any(|h| !h.ready && !h.stereo && h.only_calls.is_some_and(|t| self.since(t) >= BETTER)) {
            let w = self.w.clone();
            self.headsets(&w);
        }
    }

    fn arrived(&mut self, k: &Known, out: &str, old: &World) {
        let (now, open) = (self.now, self.w.settings_open);
        let fixing = self.fixing.as_mut().filter(|f| f.address == Some(k.address));
        // Sent away by "Fix sound", and here again: that's its own business. If they had no sound before, it's news.
        let ours = fixing.is_some();
        let sent = fixing.and_then(|f| f.away.take());
        let ours = ours || self.attempt.as_ref().is_some_and(|a| a.address == k.address);
        let (chose, stopped) = (self.chose, self.stopped.get(&k.address).is_some_and(|t| self.now < *t));
        let h = self.heads.entry(k.address).or_default();
        let lost = h.lost.take();
        let came_back = h.wanted && lost.as_ref().is_some_and(|l| !l.asked && now.saturating_sub(l.at) < BACK_AGAIN);
        let asked = ours || now < h.ours_until || open || h.by_hand.is_some_and(|t| now.saturating_sub(t) < GIVE_UP) || came_back;
        // After a gap everything is as it was before, also what the person had moved away from them. Whoever has picked another output
        // meanwhile keeps it.
        let gap = lost.as_ref().filter(|l| !ours && !l.asked && now.saturating_sub(l.at) < BACK_AGAIN);
        let there = |id: &Option<String>| id.as_ref().is_some_and(|i| self.w.has_output(i));
        let roles = gap.map_or([true; 3], |l| if chose.iter().flatten().any(|t| *t >= l.at) { [false; 3] } else { std::array::from_fn(|r| l.was[r] || !there(&l.on[r])) });
        (h.ready, h.since, h.wanted, h.asked_half, h.out, h.calls_refused) = (true, now, asked, false, Some(out.into()), None);
        h.blinks.clear();
        if let Some((at, was)) = sent {
            if !chose.iter().flatten().any(|t| *t >= at) {
                self.output_to(out, was);
            }
            return;
        }
        self.attempt.take_if(|a| a.address == k.address);
        if stopped && !asked {
            // Somebody has pressed Stop, or picked the other pair. They go again, and nothing moves to them.
            self.part(k, true);
            return;
        }
        self.tell(SoundEvent::Connected { address: k.address, asked });
        if let Some(l) = lost.filter(|l| l.playing && !l.asked && !self.slept()) {
            let ms = self.since(l.at);
            if l.told_drop {
                // Already told as gone. Now we know how long it was.
                if let Some(d) = self.drops.iter_mut().find(|d| d.address == k.address && d.ms.is_none()).filter(|_| ms < SAME_GAP) {
                    d.ms = Some(ms as u32);
                }
            } else {
                let why = self.why(k.address, false);
                self.dropped(k.address, why, Some(ms as u32), l.wall);
            }
        }
        // Somebody with a mixer like Sonar or Voicemeeter as the default knows why.
        let mixer = old.ends.output.iter().chain(&self.kept.output).flatten().any(|d| self.w.ends.outputs.iter().any(|e| e.id == *d && e.made_up));
        if self.s.sound.follow && !mixer && !self.ignored(k.address) {
            self.output_to(out, roles);
        }
        if let Some(h) = &mut self.hush {
            h.until = None;
        }
        self.alarm(now + HUSH_MORE);
        self.alarm(now + 3_000);
        self.alarm(now + CALLS_CALM);
    }

    fn left(&mut self, address: u64, old: &World) {
        let parting = self.partings.iter().position(|p| p.address == address).map(|i| self.partings.swap_remove(i));
        let (asked, uninvited) = (parting.is_some(), parting.is_some_and(|p| p.uninvited));
        // Way 4 of "Fix sound" sends them away for some seconds. In the ways before that they leave like always.
        let (now, was) = (self.now, self.was_here(address, old));
        let sent = self.fixing.as_mut().filter(|f| f.address == Some(address) && f.step >= 4).map(|f| f.away = Some((now, was))).is_some();
        let open = self.w.settings_open;
        let (hushing, back) = (self.s.sound.hush_speakers, self.s.sound.back);
        for r in (0..3).filter(|r| was[*r]) {
            self.maybe[r] = None;
        }
        self.voice = self.voice.filter(|v| *v != address);
        let Some(h) = self.heads.get_mut(&address) else { return };
        h.ready = false;
        let playing = h.played.is_some_and(|p| now.saturating_sub(p) < 1_000);
        h.lost = Some(Lost { at: now, wall: self.wall, asked, by_hand: open, playing, was, on: old.ends.output.clone(), told_how: asked, told_drop: false });
        if sent || uninvited {
            h.lost = None;
        } else {
            self.tell(SoundEvent::Disconnected { address, asked });
            if asked {
                self.tell(SoundEvent::Ended { address, how: Ended::Us });
            }
        }
        // Connect was pressed again while they were on their way out.
        if let Some(a) = self.attempt.as_mut().filter(|a| a.address == address && a.asks == 0) {
            a.began = now + GOODBYE;
            self.alarm(now + GOODBYE);
        }
        self.alarm(now + HOW_ENDED);
        self.alarm(now + GONE);

        let home: [Option<String>; 3] = std::array::from_fn(|r| self.home(address, r).filter(|_| was[r]));
        if back {
            let mut to: BTreeMap<String, Roles> = BTreeMap::new();
            for r in 0..3 {
                if let Some(i) = &home[r] {
                    to.entry(i.clone()).or_default()[r] = true;
                }
            }
            for (id, roles) in to {
                self.output_to(&id, roles);
            }
        }
        if sent || hushing && (asked || playing) && was[0] {
            // What the music would jump to: where Windows has just put it, and where we are sending it.
            let next = [0, 1].iter().flat_map(|r| [self.w.ends.output[*r].clone(), home[*r].clone()]).flatten().collect();
            self.hush_these(next, Some(now + HUSH_MORE).filter(|_| !sent));
        } else if let Some(h) = &mut self.hush {
            h.until = Some(now + HUSH_MORE);
        }
        self.alarm(now + HUSH_MORE);
    }
    /// For which roles the sound was on this headset when it left. Whatever went somewhere else before that, by hand or because another
    /// pair took over, stays where it is.
    fn was_here(&self, address: u64, old: &World) -> Roles {
        let Some(k) = old.headsets.iter().find(|k| k.address == address) else { return [false; 3] };
        std::array::from_fn(|r| {
            let on = |id: &Option<String>| id.as_ref().is_some_and(|i| old.is_of(i, k));
            let p = &self.places[r];
            on(&old.ends.output[r]) || on(&p.from) && !p.ours && self.since(p.at) <= JUMP
        })
    }
    /// The old output: another pair, if this one had taken over from it, otherwise the person's own. Where the sound was when this
    /// headset came is only the last resort, because the person may have moved it since, and an unplugged output may be back.
    fn home(&self, address: u64, role: usize) -> Option<String> {
        let before = self.heads.get(&address)?.before[role].as_ref();
        let theirs = |i: &&String| self.w.headsets.iter().any(|k| k.address == address && self.w.is_of(i, k));
        [before.filter(|i| self.w.is_headset(i)), self.kept.output[role].as_ref(), before].into_iter().flatten().find(|i| self.w.has_output(i) && !theirs(i)).cloned()
    }

    /// Makes something the default for those roles that aren't already there.
    fn output_to(&mut self, id: &str, mut roles: Roles) {
        for r in 0..3 {
            if roles[r] {
                roles[r] = self.w.ends.output[r].as_deref() != Some(id);
                if roles[r] {
                    self.mine.push(Mine { id: id.into(), role: r, at: self.now });
                }
            }
        }
        if roles.contains(&true) {
            self.acts.push(Act::Output { id: id.into(), roles });
        }
    }
    /// Picked in our own window: as good as by hand in Windows.
    fn picked(&mut self, id: &str) {
        self.output_to(id, [true; 3]);
        self.chose = [Some(self.now); 3];
        if !self.w.is_headset(id) {
            self.kept.output = [(); 3].map(|_| Some(id.into()));
            for h in self.heads.values_mut() {
                h.before = [(); 3].map(|_| Some(id.into()));
            }
        }
    }
    fn mic_to(&mut self, id: &str, mut roles: Roles) {
        for r in 0..3 {
            roles[r] &= self.w.ends.mic[r].as_deref() != Some(id);
        }
        if roles.contains(&true) {
            self.acts.push(Act::Mic { id: id.into(), roles });
        }
    }

    fn defaults(&mut self, old: &World) {
        let now = self.now;
        self.mine.retain(|m| now.saturating_sub(m.at) < 5_000);
        for r in 0..3 {
            let is = self.w.ends.output[r].clone();
            if is == old.ends.output[r] {
                continue;
            }
            let detour = self.fixing.as_ref().is_some_and(|f| f.step == 3 && is.is_some() && f.ways.contains(&is));
            let ours = detour || self.mine.iter().any(|m| m.role == r && Some(&m.id) == is.as_ref());
            // When the old output is gone, Windows jumps to another one. Everything else is somebody's choice: a click, or a plug that was
            // put in, and Windows moved the sound there because of that.
            let gone = old.ends.output[r].as_ref().is_none_or(|o| !self.w.has_output(o));
            // Two pairs that take turns: when this one leaves, the sound goes back to the other one.
            if let (Some(i), Some(o)) = (&is, old.ends.output[r].as_ref().filter(|_| !gone)) {
                if let Some(k) = self.w.headsets.iter().find(|k| self.w.is_of(i, k) && !self.w.is_of(o, k)) {
                    self.heads.entry(k.address).or_default().before[r] = Some(o.clone());
                }
            }
            self.places[r] = Place { at: now, ours, from: old.ends.output[r].clone() };
            // Something else came right after it, and nobody left: then it was a choice.
            if let (Some(at), Some(id)) = (self.maybe[r].take().filter(|_| !gone), old.ends.output[r].clone()) {
                self.chosen_for(r, at, id);
            }
            if !ours && !gone {
                self.maybe[r] = Some(now);
                self.alarm(now + JUMP + 1);
            } else if !ours {
                // Whether it stays there shows in a moment.
                self.unsettled = Some(now);
            }
            if let (0, Some(to), None) = (r, is, &self.fixing) {
                self.tell(SoundEvent::OutputChanged { from: old.ends.output[0].clone(), to, asked: ours });
            }
        }
        self.own_mics();
    }
    /// The person picked where the sound goes. That is the old output from now on, for every headset that is there.
    fn chosen(&mut self) {
        for role in 0..3 {
            if let Some(at) = self.maybe[role].take_if(|t| self.now.saturating_sub(*t) > JUMP) {
                if let Some(id) = self.w.ends.output[role].clone() {
                    self.chosen_for(role, at, id);
                }
            }
        }
    }
    fn chosen_for(&mut self, role: usize, at: Ms, id: String) {
        self.chose[role] = Some(at);
        if !self.w.has_output(&id) || self.w.is_headset(&id) {
            return;
        }
        for h in self.heads.values_mut() {
            h.before[role] = Some(id.clone());
        }
        self.kept.output[role] = Some(id);
    }
    /// The default is the person's own output, unless that one is only unplugged: then this is a stopgap, and the other one comes back.
    fn stays(&mut self, role: usize) {
        let is = self.w.ends.output[role].clone().filter(|i| self.w.has_output(i) && !self.w.is_headset(i));
        if is.is_some() && self.kept.output[role].as_ref().is_none_or(|o| self.w.has_output(o)) {
            self.kept.output[role] = is;
        }
    }
    /// Windows moved a default by itself, for example to headphones that were plugged in. After a moment it's simply how it is.
    fn settling(&mut self) {
        let Some(t) = self.unsettled.filter(|_| self.fixing.is_none()) else { return };
        if self.since(t) <= SETTLE {
            return self.alarm(t + SETTLE + 1);
        }
        self.unsettled = None;
        for r in 0..3 {
            self.stays(r);
        }
    }
    /// The person's own microphones, for when a headset takes over. Those of headsets never count.
    fn own_mics(&mut self) {
        for r in 0..3 {
            if let Some(id) = &self.w.ends.mic[r] {
                if !self.w.is_headset_mic(id) && self.w.has_mic(id) {
                    self.kept.mic[r] = Some(id.clone());
                }
            }
        }
    }

    // ---- the microphone stays (5.6)

    /// The microphone that should be the default for a role instead of a headset's.
    fn own_mic(&self, role: usize) -> Option<String> {
        let real = |id: &&String| self.w.has_mic(id) && !self.w.is_headset_mic(id);
        if let Some(id) = [&self.s.sound.mic, &self.kept.mic[role]].into_iter().flatten().find(real) {
            return Some(id.clone());
        }
        // Never seen one before. If there is exactly one real microphone, it's that one. Otherwise we would be guessing whom people hear.
        let mut all = self.w.ends.mics.iter().filter(|m| !m.made_up && !m.line && !self.w.is_headset_mic(&m.id));
        all.next().filter(|_| all.next().is_none()).map(|m| m.id.clone())
    }

    /// For a while after a microphone came or went, it's Windows that moves the default. Later it's the person.
    fn mics_settled(&self, came: Ms) -> bool {
        self.since(came.max(self.mics_moved.unwrap_or(0))) > NEW_MIC
    }
    /// Whoever picks a headset's microphone by hand wants it, also the next time. Until they pick another one.
    fn chosen_mic(&mut self, old: &World) {
        if self.s.sound.my_mic != MyMic::Keep || self.fixing.is_some() {
            return;
        }
        for k in &self.w.headsets {
            let (Some(mic), Some(came)) = (self.w.mic_of(k), self.heads.get(&k.address).and_then(|h| h.mic_came)) else { continue };
            let (was, is) = ([0, 2].map(|r| old.ends.mic[r].as_ref() == Some(&mic.id)), [0, 2].map(|r| self.w.ends.mic[r].as_ref() == Some(&mic.id)));
            if was == is || !self.mics_settled(came) {
                continue;
            }
            let key = address_key(k.address);
            if is == [true; 2] {
                self.kept.chosen_mic = Some(key);
            } else if is == [false; 2] && self.kept.chosen_mic.as_ref() == Some(&key) {
                self.kept.chosen_mic = None;
            }
        }
    }

    fn microphones(&mut self) {
        if self.s.sound.my_mic != MyMic::Keep {
            return;
        }
        let new: Vec<(u64, Ms, String)> = self.w.headsets.iter().filter_map(|k| Some((k.address, self.heads.get(&k.address)?.mic_came?, self.w.mic_of(k)?.id.clone()))).collect();
        for (address, came, mic) in new {
            let chosen = self.kept.chosen_mic.as_deref() == Some(&address_key(address)) || self.s.sound.mic.as_ref() == Some(&mic);
            if chosen || self.ignored(address) || self.mics_settled(came) {
                continue;
            }
            let mut to: BTreeMap<String, Roles> = BTreeMap::new();
            for r in (0..3).filter(|r| self.w.ends.mic[*r].as_ref() == Some(&mic)) {
                let own = self.own_mic(r);
                let Some(h) = self.heads.get_mut(&address) else { break };
                let Some(own) = own else {
                    if !std::mem::replace(&mut h.only_mic, true) {
                        log::line("sound", "the headset's microphone is the default, and there is no other one to go back to");
                    }
                    break;
                };
                // Twice is enough. If something keeps taking it, that is stronger than we want to be.
                if h.put_back[r] < 2 {
                    h.put_back[r] += 1;
                    to.entry(own).or_default()[r] = true;
                }
            }
            for (id, roles) in to {
                self.mic_to(&id, roles);
            }
        }
        // Muted means muted, also when another microphone becomes the default.
        if self.mic_muted_by_us && !self.w.mic_muted {
            let ids = self.default_mics();
            if ids.iter().any(|i| !self.kept.muted_mics.contains(i)) {
                self.mute(true);
            }
        }
    }
    fn default_mics(&self) -> Vec<String> {
        let mut v: Vec<String> = self.w.ends.mic.iter().flatten().cloned().collect();
        v.sort();
        v.dedup();
        v
    }
    fn mute(&mut self, on: bool) {
        let mut ids = self.default_mics();
        if on {
            for i in &ids {
                if !self.kept.muted_mics.contains(i) {
                    self.kept.muted_mics.push(i.clone());
                }
            }
        } else {
            ids.extend(self.kept.muted_mics.drain(..));
            ids.sort();
            ids.dedup();
        }
        self.mic_muted_by_us = on;
        if !ids.is_empty() {
            self.acts.push(Act::MuteMics { ids, on });
        }
    }

    /// Holds the level of the microphone where the person left it (5.10).
    fn hold_level(&mut self, old: &World) {
        let Some((id, level)) = self.w.mic_level.clone() else { return };
        let same = self.level.as_ref().filter(|l| l.0 == id).map(|l| l.1);
        let Some(hold) = same.filter(|_| self.s.sound.hold_mic_level && !self.w.settings_open) else {
            self.level = Some((id, level));
            return;
        };
        if (hold - level).abs() < 0.01 || old.mic_level == self.w.mic_level {
            return;
        }
        let now = self.now;
        self.level_moves.retain(|t| now.saturating_sub(*t) < 10_000);
        // Something that keeps moving it is stronger. Don't fight.
        if self.level_moves.len() < 5 {
            self.level_moves.push(now);
            self.acts.push(Act::MicLevel { id, level: hold });
        }
    }

    // ---- who switched to call quality (5.5)

    fn quality(&mut self) {
        let mut now: Option<(u64, ProgramKey, String)> = None;
        let mut soon = None;
        for k in self.w.headsets.iter().filter(|k| !self.ignored(k.address)) {
            let find = |id: Option<&End>| id.map(|e| self.w.uses.iter().filter(|u| u.end == e.id).collect::<Vec<_>>()).unwrap_or_default();
            if let Some(u) = find(self.w.mic_of(k)).first() {
                now = Some((k.address, u.program.key.clone(), u.program.name.clone()));
                break;
            }
            if self.voice == Some(k.address) {
                // Whoever was at the microphone has let go, and Windows keeps the link for five more seconds. That's nobody else's doing.
                if let Some(c) = self.call.as_ref().filter(|c| c.0 == k.address) {
                    now = Some(c.clone());
                    continue;
                }
                if self.since(self.voice_since) < NAME {
                    soon = Some(self.voice_since + NAME);
                    continue;
                }
                // Still nobody at the microphone: a program plays a stream for calls. Then it's one of those that play.
                let playing = find(self.w.output_of(k));
                let who = playing.iter().find(|u| self.is_call_program(&u.program.key)).or(playing.first().filter(|_| playing.len() == 1));
                now = Some(who.map(|u| (k.address, u.program.key.clone(), u.program.name.clone())).unwrap_or((k.address, ProgramKey::default(), base::t!("A program").into())));
            }
        }
        if let Some(at) = soon {
            self.alarm(at);
        }
        if now == self.call {
            return;
        }
        let before = std::mem::replace(&mut self.call, now.clone());
        if self.fixing.is_some() {
            return;
        }
        match (before, now) {
            (was, Some((address, key, name))) => {
                // The same headset with another program first in the list is no news.
                if was.as_ref().is_some_and(|w| w.0 == address && w.1 == key) {
                    return;
                }
                let first = was.is_none_or(|w| w.0 != address);
                self.tell(SoundEvent::CallQuality(address, name.clone()));
                let played = self.heads.get(&address).and_then(|h| h.played).is_some_and(|p| self.since(p) < 1_000);
                if first && played {
                    self.gap = Some((self.now, self.wall, address, name));
                    self.alarm(self.now + GONE);
                }
            }
            (Some((address, ..)), None) => self.tell(SoundEvent::CallQualityOver(address)),
            (None, None) => {}
        }
    }
    fn is_call_program(&self, key: &ProgramKey) -> bool {
        self.s.sound.call_programs.iter().any(|p| p.eq_ignore_ascii_case(key.file()))
    }

    // ---- links

    fn link(&mut self, address: u64, call: bool, up: bool, by_hand: bool) {
        let now = self.now;
        if !self.w.headsets.iter().any(|k| k.address == address) {
            return;
        }
        if call {
            self.voice = if up { Some(address) } else { self.voice.filter(|v| *v != address) };
            self.voice_since = now;
            self.quality();
            return;
        }
        let parting = self.partings.iter().any(|p| p.address == address);
        let trying = self.attempt.as_ref().is_some_and(|a| a.address == address);
        let h = self.heads.entry(address).or_default();
        if up {
            (h.link_up, h.link_down) = (Some(now), None);
            if by_hand {
                h.by_hand = Some(now);
            }
            return;
        }
        let was = h.link_up.take();
        h.link_down = Some(now);
        self.voice = self.voice.filter(|v| *v != address);
        // They don't come after all.
        if let Some(a) = self.attempt.as_mut().filter(|a| a.address == address) {
            a.hushed = false;
            if let Some(x) = self.hush.as_mut().filter(|x| was.is_some_and(|t| x.began >= t)) {
                x.until = Some(x.until.unwrap_or(Ms::MAX).min(now + HUSH_MORE));
                self.alarm(now + HUSH_MORE);
            }
        }
        let h = self.heads.entry(address).or_default();
        if h.ready || parting || !was.is_some_and(|t| now.saturating_sub(t) < BLINK) || h.lost.as_ref().is_some_and(|l| now.saturating_sub(l.at) < BLINK) {
            return;
        }
        h.blinks.retain(|t| now.saturating_sub(*t) < 60_000);
        h.blinks.push(now);
        // Up and gone again three times in a minute: the keys don't fit any more (1.10).
        if h.blinks.len() >= 3 && h.told_broken.is_none_or(|t| now.saturating_sub(t) > 3_600_000) {
            h.told_broken = Some(now);
            h.blinks.clear();
            if trying {
                self.attempt = None;
                self.unhush();
            }
            self.tell(SoundEvent::ConnectFailed(address, broken().into()));
        }
    }

    // ---- connect and disconnect (1.1)

    fn command(&mut self, c: SoundCmd) {
        match c {
            SoundCmd::Settings(s) => {
                let keep = s.sound.my_mic == MyMic::Keep && (self.s.sound.my_mic != MyMic::Keep || self.s.sound.mic != s.sound.mic);
                let wanted_outputs = s.programs.iter().any(|(k, p)| self.s.program(k).output != p.output);
                // No wish any more, maybe because everything was reset. What was wished until now was also given, maybe by an older version.
                for (key, old) in &self.s.programs {
                    if let (Some(id), None) = (&old.output, s.program(key).output) {
                        let ids = self.kept.given.entry(key.clone()).or_default();
                        if !ids.contains(id) {
                            ids.push(id.clone());
                        }
                        self.acts.push(Act::TakeBack { key: key.clone(), ids: ids.clone() });
                    }
                }
                let calls = s.sound.call_mode != self.s.sound.call_mode && self.calls_back.take() != Some(s.sound.call_mode);
                self.s = s;
                if keep {
                    // From now on. A headset that is connected counts as new, and what was chosen by hand before is void.
                    self.kept.chosen_mic = None;
                    let now = self.now;
                    for h in self.heads.values_mut().filter(|h| h.mic_came.is_some()) {
                        (h.mic_came, h.put_back) = (Some(now), [0; 3]);
                    }
                    self.microphones();
                }
                if wanted_outputs {
                    self.given.clear();
                    self.program_outputs();
                }
                if calls {
                    self.calls_no = [false; 2];
                    for h in self.heads.values_mut() {
                        h.calls_refused = None;
                    }
                }
            }
            SoundCmd::Connect(a) => self.connect(a),
            SoundCmd::Disconnect(a) => self.disconnect(a),
            SoundCmd::Fix => self.fix(),
            SoundCmd::Output(id) => {
                if self.w.has_output(&id) {
                    self.picked(&id);
                }
            }
            SoundCmd::NextOutput => {
                if let Some(id) = next_output(&self.w.ends.outputs, self.w.ends.output[0].as_deref()) {
                    self.picked(&id);
                }
            }
            SoundCmd::Mic(id) => {
                if self.w.has_mic(&id) {
                    // Picked by hand in our own window, so it stays, whosever it is.
                    let of = self.w.headsets.iter().find(|k| self.w.mic_of(k).is_some_and(|m| m.id == id)).map(|k| address_key(k.address));
                    self.kept.chosen_mic = of;
                    self.mic_to(&id, [true; 3]);
                }
            }
            SoundCmd::MuteMic(on) => self.mute(on),
            SoundCmd::ProgramOutput(key, id) => self.program_output(key, id),
            SoundCmd::CallMode(a, on) => {
                let h = self.heads.entry(a).or_default();
                (h.calls_wish, h.calls_refused) = (Some(on), None);
                self.calls_no = [false; 2];
            }
            SoundCmd::Bluetooth(on) => self.acts.push(Act::Radio(on)),
            SoundCmd::WakeUp => self.woke = Some(self.now),
            SoundCmd::Heard { address, battery, signal } => self.heads.entry(address).or_default().heard = Some((self.now, battery, signal)),
        }
    }

    fn connect(&mut self, address: u64) {
        if self.w.bluetooth != Some(true) {
            let text = if self.w.bluetooth.is_none() { no_adapter() } else { no_bluetooth() };
            return self.tell(SoundEvent::ConnectFailed(address, text.into()));
        }
        let Some(k) = self.known(address) else {
            return self.tell(SoundEvent::ConnectFailed(address, not_set_up().into()));
        };
        self.stopped.remove(&address);
        if self.fixing.is_some() || self.attempt.as_ref().is_some_and(|a| a.address == address) {
            return;
        }
        let leaving = self.partings.iter().any(|p| p.address == address);
        // Already there: whoever presses Connect wants to hear something in them.
        if let Some(out) = self.out(&k).map(|e| e.id.clone()).filter(|_| !leaving) {
            return self.output_to(&out, [true; 3]);
        }
        // Another pair was clicked before, by mistake or not. It may still come.
        if let Some(a) = self.attempt.take() {
            self.stopped.insert(a.address, self.now + GIVE_UP + LATE);
        }
        self.attempt = Some(Attempt { address, began: self.now, wall: self.wall, asks: !leaving as u8, hushed: false });
        let h = self.heads.entry(address).or_default();
        h.blinks.clear();
        h.ours_until = 0;
        if !leaving {
            self.ask(&k, Want::Connect, vec![Half::Stereo, Half::Calls]);
        }
        self.alarm(self.now + AGAIN);
        self.alarm(self.now + GIVE_UP);
    }
    fn ask(&mut self, k: &Known, want: Want, halves: Vec<Half>) {
        self.acts.push(Act::Ask { address: k.address, container: k.container, want, halves });
    }

    fn connecting(&mut self) {
        let Some(a) = &mut self.attempt else { return };
        let (address, took) = (a.address, self.now.saturating_sub(a.began));
        // They have answered, so the sound moves in a moment, and nobody needs it in the room until then. Not before that: when they are
        // asleep, or a phone doesn't let go of them, the music would stop for nothing.
        let answered = self.heads.get(&address).and_then(|h| h.link_up).is_some_and(|t| t >= a.began);
        if answered && a.asks > 0 && !std::mem::replace(&mut a.hushed, true) && self.s.sound.hush_speakers {
            // Never a mixer: the sound stays in there.
            let mixer = |i: &String| self.w.ends.outputs.iter().any(|e| e.id == *i && e.made_up);
            let ids = [0, 1].iter().filter_map(|r| self.w.ends.output[*r].clone()).filter(|i| !mixer(i)).collect();
            self.hush_these(ids, Some(self.now + HUSH_LINK));
        }
        // They are simply there. The click came while Windows' sound system was gone, and nobody could see them.
        if self.attempt.as_ref().is_some_and(|a| a.asks > 0) {
            if let Some(out) = self.known(address).and_then(|k| Some(self.out(&k)?.id.clone())) {
                self.attempt = None;
                return self.output_to(&out, [true; 3]);
            }
        }
        let Some(a) = &mut self.attempt else { return };
        if a.asks == 0 && took < GIVE_UP {
            // They are still leaving. If they don't, they are simply here.
            let leaving = self.partings.iter().any(|p| p.address == address);
            if leaving || self.now < a.began {
                return;
            }
            (a.asks, a.began) = (1, self.now);
            self.alarm(self.now + AGAIN);
            self.alarm(self.now + GIVE_UP);
            let Some(k) = self.known(address) else { return };
            if let Some(out) = self.out(&k).map(|e| e.id.clone()) {
                self.attempt = None;
                return self.output_to(&out, [true; 3]);
            }
            self.ask(&k, Want::Connect, vec![Half::Stereo, Half::Calls]);
        } else if took >= GIVE_UP {
            self.attempt = None;
            let bluetooth = self.w.bluetooth;
            let h = self.heads.entry(address).or_default();
            h.ours_until = self.now + LATE;
            let text = if bluetooth.is_none() {
                no_adapter()
            } else if bluetooth == Some(false) {
                no_bluetooth()
            } else if h.link_up.is_some() {
                no_sound()
            } else {
                asleep()
            };
            self.acts.push(Act::Failed { address, ago: took, text });
            self.unhush();
        } else if took >= AGAIN && a.asks < 2 {
            a.asks = 2;
            if let Some(k) = self.known(address) {
                self.ask(&k, Want::Connect, vec![Half::Stereo, Half::Calls]);
            }
        }
    }

    fn disconnect(&mut self, address: u64) {
        let Some(k) = self.known(address) else { return };
        let trying = self.attempt.take_if(|a| a.address == address).is_some();
        let there = self.w.output_of(&k).is_some() || k.connected || self.heads.get(&address).is_some_and(|h| h.link_up.is_some());
        self.stopped.insert(address, self.now + if there && !trying { SENT_AWAY } else { GIVE_UP + LATE });
        let h = self.heads.entry(address).or_default();
        (h.wanted, h.ours_until) = (false, 0);
        if !there && !trying || self.fixing.is_some() {
            return;
        }
        self.unhush();
        if self.s.sound.hush_speakers && self.w.ends.output[0].as_ref().is_some_and(|d| self.w.is_of(d, &k)) {
            let ids = [0, 1].iter().filter_map(|r| self.home(address, *r)).collect();
            self.hush_these(ids, None);
        }
        self.part(&k, false);
    }
    /// Asks them to go.
    fn part(&mut self, k: &Known, uninvited: bool) {
        self.partings.retain(|p| p.address != k.address);
        self.partings.push(Parting { address: k.address, began: self.now, cut: false, uninvited });
        self.ask(k, Want::Disconnect, vec![Half::Stereo, Half::Calls]);
        self.alarm(self.now + 3_000);
        self.alarm(self.now + 8_000);
    }
    /// They were asked to go and haven't.
    fn leaving(&mut self) {
        let now = self.now;
        let mut cut = vec![];
        for p in &mut self.partings {
            if now.saturating_sub(p.began) >= 3_000 && !p.cut {
                p.cut = true;
                cut.push(Act::Cut(p.address));
            }
        }
        self.acts.append(&mut cut);
        let before = self.partings.len();
        self.partings.retain(|p| now.saturating_sub(p.began) < 8_000);
        if self.partings.len() < before && self.partings.is_empty() && self.attempt.is_none() {
            self.unhush();
        }
    }

    /// Only one half came up. Without the one for calls, Windows can hold the sound back for 20 s, or for good. But when it comes up later,
    /// the good output disappears for a quarter of a second (measured on AirPods Pro 3), and music would stop, or play in the room for that
    /// moment. So nobody asks for it while something plays on them.
    fn missing_half(&mut self) {
        let missing: Vec<Known> = self
            .w
            .headsets
            .iter()
            .filter(|k| k.call_mode == Some(true) && !self.ignored(k.address) && self.w.mic_of(k).is_none() && self.fixing.is_none() && self.partings.is_empty())
            .filter(|k| self.heads.get(&k.address).is_some_and(|h| h.ready && !h.asked_half && self.since(h.since) >= 3_000))
            .filter(|k| !self.w.output_of(k).is_some_and(|o| self.w.uses.iter().any(|u| u.end == o.id)))
            .cloned()
            .collect();
        for k in missing {
            if let Some(h) = self.heads.get_mut(&k.address) {
                h.asked_half = true;
            }
            self.ask(&k, Want::Connect, vec![Half::Calls]);
        }
    }

    // ---- speakers silent while the sound moves (1.11)

    /// Mutes outputs until the sound has moved. Never those of a headset.
    fn hush_these(&mut self, ids: Vec<String>, until: Option<Ms>) {
        let mut new: Vec<String> = vec![];
        for i in ids {
            let plain = self.w.ends.outputs.iter().any(|e| e.id == i && !self.w.headsets.iter().any(|k| k.container == e.container && k.container != 0));
            if plain && !new.contains(&i) && !self.hush.as_ref().is_some_and(|h| h.ids.contains(&i)) {
                new.push(i);
            }
        }
        let now = self.now;
        let h = self.hush.get_or_insert(Hush { ids: vec![], began: now, until });
        h.until = until;
        h.ids.extend(new.iter().cloned());
        if h.ids.is_empty() {
            self.hush = None;
            return;
        }
        self.alarm(until.unwrap_or(now + HUSH_MOST));
        self.alarm(now + HUSH_MOST);
        self.alarm(now + HUSH_FIX);
        if !new.is_empty() {
            self.acts.push(Act::Hush(new));
        }
    }
    fn unhush(&mut self) {
        if self.hush.take().is_some() {
            self.acts.push(Act::Unhush);
        }
    }
    fn hushing(&mut self) {
        let Some(h) = &self.hush else { return };
        let most = if self.fixing.is_some() { HUSH_FIX } else { HUSH_MOST };
        if self.now >= h.until.unwrap_or(h.began + most) {
            return self.unhush();
        }
        if h.until.is_some() || self.attempt.is_some() || !self.partings.is_empty() || self.fixing.is_some() {
            return;
        }
        // The headset is there. Programs that haven't moved yet would be loud in the room.
        let moved = self.w.ends.output[0].as_ref().is_some_and(|d| !h.ids.contains(d));
        let still = self.w.uses.iter().any(|u| h.ids.contains(&u.end));
        let ready = self.heads.values().filter(|x| x.ready).map(|x| x.since).max().unwrap_or(0);
        if moved && !still && self.since(ready) >= 300 || self.since(ready) >= HUSH_MORE {
            self.unhush();
        } else {
            self.alarm(self.now + 100);
        }
    }

    // ---- why the sound stopped (6.3 to 6.5)

    /// The PC has just woken up. What broke off then broke off because of that.
    fn slept(&self) -> bool {
        self.woke.is_some_and(|t| self.since(t) < 15_000)
    }

    fn after_loss(&mut self) {
        let (now, live) = (self.now, self.w.headsets.clone());
        let (slept, off) = (self.slept(), self.w.bluetooth == Some(false));
        let mut how = vec![];
        let mut gone = vec![];
        for (a, h) in &mut self.heads {
            let Some(l) = &mut h.lost else { continue };
            let took = now.saturating_sub(l.at);
            if took >= HOW_ENDED && !l.told_how {
                l.told_how = true;
                // When a program on this PC ends the sound, the link stays a little longer. When the headset leaves, both go at once.
                let link = h.link_up.is_some() || live.iter().any(|k| k.address == *a && k.connected);
                how.push((*a, if l.by_hand || link || off || slept { Ended::Windows } else { Ended::Headset }));
            }
            if took >= GONE && l.playing && !l.asked && !l.told_drop {
                l.told_drop = true;
                if slept || off {
                    continue;
                }
                gone.push((*a, l.wall, link_gone(h.link_up, &live, *a)));
            }
            if took >= SAME_GAP.max(BACK_AGAIN) {
                h.lost = None;
            }
        }
        for (address, how) in how {
            self.tell(SoundEvent::Ended { address, how });
        }
        for (address, wall, link_gone) in gone {
            let why = self.why(address, link_gone);
            self.dropped(address, why, None, wall);
        }
    }

    /// The likeliest reason, from what was true at that moment.
    fn why(&self, address: u64, link_gone: bool) -> Why {
        if self.restarted.is_some_and(|t| self.since(t) < 10_000) {
            return Why::SoundSystem;
        }
        let Some(h) = self.heads.get(&address) else { return Why::Unknown };
        if let Some((t, name)) = &h.mic_used {
            // Closing the microphone cuts the sound once more, about 5 s later.
            if self.since(*t) < 7_000 {
                return Why::Microphone(name.clone());
            }
        }
        if let Some((t, battery, signal)) = h.heard {
            if let Some(b) = battery.filter(|b| *b <= 10 && self.since(t) < 600_000) {
                return Why::Battery(b);
            }
            if let Some(s) = signal.filter(|s| *s <= -80 && self.since(t) < 30_000) {
                return Why::WeakSignal(s);
            }
        }
        // The link for calls has just come up, so some program is at the microphone, only its name isn't known yet.
        if self.voice == Some(address) && self.call.is_none() {
            return Why::Microphone(base::t!("A program").into());
        }
        if link_gone { Why::Gone } else { Why::Unknown }
    }
    fn dropped(&mut self, address: u64, why: Why, ms: Option<u32>, at: SystemTime) {
        let d = Drop { at, address, headset: self.name(address), why, ms };
        // Sound that comes and goes is one thing to know, not twenty.
        let again = self.last_drop.replace(self.now).is_some_and(|t| self.since(t) < 10_000);
        if let Some(last) = self.drops.front_mut().filter(|l| again && l.why == d.why && l.address == address) {
            last.ms = match (last.ms, d.ms) {
                (Some(a), Some(b)) => Some(a.saturating_add(b)),
                (a, b) => a.or(b),
            };
            return self.tell(SoundEvent::Changed);
        }
        self.drops.push_front(d.clone());
        self.drops.truncate(30);
        self.tell(SoundEvent::Dropped(d));
    }
    fn stall(&mut self, id: &str, ms: u32) {
        let Some(k) = self.w.headsets.iter().find(|k| self.w.output_of(k).is_some_and(|o| o.id == id)).cloned() else { return };
        if self.fixing.is_some() || self.attempt.is_some() {
            return;
        }
        if let Some((_, wall, _, name)) = self.gap.take_if(|g| g.2 == k.address) {
            return self.dropped(k.address, Why::Microphone(name), Some(ms), wall);
        }
        let why = self.why(k.address, false);
        self.dropped(k.address, why, Some(ms), self.wall);
    }
    /// The microphone was opened and nobody could say how long the sound was away.
    fn unmeasured_gap(&mut self) {
        let now = self.now;
        if let Some((_, wall, address, name)) = self.gap.take_if(|g| now.saturating_sub(g.0) >= GONE) {
            self.dropped(address, Why::Microphone(name), None, wall);
        }
    }

    /// While a program plays on a headset, its clock is watched.
    fn watch(&mut self) {
        let calm = self.fixing.is_none() && self.attempt.is_none() && self.partings.is_empty();
        let to = self.w.headsets.iter().filter(|k| calm && !self.ignored(k.address)).filter_map(|k| self.out(k)).find(|o| self.w.uses.iter().any(|u| u.end == o.id)).map(|o| o.id.clone());
        if to != self.watching {
            self.watching = to.clone();
            self.acts.push(Act::Watch(to));
        }
    }

    // ---- Fix sound (6.4)

    fn fix(&mut self) {
        if self.dead.is_some() {
            return self.tell(SoundEvent::Fixed { step: 4, ok: false });
        }
        // Never more than one thing at a time.
        if self.fixing.is_some() || self.attempt.is_some() || !self.partings.is_empty() {
            return;
        }
        let default = self.w.ends.output[0].clone();
        let mine = |k: &&Known| !self.ignored(k.address);
        let ready: Vec<(Known, String)> = self.w.headsets.iter().filter(mine).filter_map(|k| Some((k.clone(), self.out(k)?.id.clone()))).collect();
        // Connected, but Windows gives them no sound. That's where this button is recommended. Not those that somebody has just sent away:
        // their link lives on for a moment.
        let sent_away = |k: &&Known| self.stopped.get(&k.address).is_some_and(|t| self.now < *t);
        let silent = self.w.headsets.iter().filter(mine).filter(|k| self.out(k).is_none() && !sent_away(k)).filter_map(|k| {
            let h = self.heads.get(&k.address)?;
            (k.connected || h.link_up.is_some()).then(|| (h.link_up, k.clone(), h.out.clone().unwrap_or_default()))
        });
        let silent = silent.max_by_key(|s| s.0).map(|s| (s.1, s.2));
        let plays = |h: &&(Known, String)| self.w.uses.iter().any(|u| u.end == h.1);
        let head = ready.iter().find(|h| Some(&h.1) == default.as_ref()).or(ready.iter().find(plays)).cloned().or(silent).or(ready.first().cloned());
        let Some(output) = head.as_ref().map(|h| h.1.clone()).or(default) else {
            return self.tell(SoundEvent::Fixed { step: 4, ok: false });
        };
        let home = head.as_ref().and_then(|h| self.home(h.0.address, 0));
        let others = self.w.ends.outputs.iter().filter(|e| e.id != output);
        let detour = home.or(others.clone().find(|e| !e.made_up).or(others.clone().next()).map(|e| e.id.clone()));
        let plan = FixPlan {
            headset: head.as_ref().map(|h| (h.0.address, h.0.container)),
            output,
            detour,
            in_call: self.call.as_ref().filter(|c| head.as_ref().is_some_and(|h| h.0.address == c.0)).map(|c| c.2.clone()),
            calls_wanted: head.as_ref().is_some_and(|h| h.0.call_mode == Some(true)),
            again: self.last_fix.is_some_and(|t| self.since(t) < 60_000),
        };
        self.fixing = Some(Fixing { address: plan.headset.map(|h| h.0), step: 1, began: self.now, ways: [Some(plan.output.clone()), plan.detour.clone()], away: None });
        self.alarm(self.now + FIX_MOST);
        self.acts.push(Act::Fix(plan));
    }
    fn fix_step(&mut self, step: u8) {
        let Some(f) = &mut self.fixing else { return };
        f.step = step;
        let Some(a) = f.address.filter(|a| step == 4 && self.heads.get(a).is_some_and(|h| h.ready)) else { return };
        // They go in a second. Players are paused until then, and whatever can't be paused is not heard in the room. This doesn't ask the
        // setting for silent speakers: the person didn't ask for music in the room either.
        self.tell(SoundEvent::SentAway(a));
        let next = [0, 1].iter().filter_map(|r| self.home(a, *r)).collect();
        self.hush_these(next, None);
    }
    fn fix_hangs(&mut self) {
        if self.fixing.as_ref().is_some_and(|f| self.since(f.began) >= FIX_MOST) {
            log::line("sound", "fix sound never answered");
            self.fix_done(4, false);
        }
    }
    fn fix_done(&mut self, step: u8, ok: bool) {
        let Some(f) = self.fixing.take() else { return };
        let now = self.now;
        self.last_fix = Some(now);
        self.unsettled = Some(now);
        if let Some(h) = f.address.and_then(|a| self.heads.get_mut(&a)) {
            // Its microphone may be new again.
            h.put_back = [0; 3];
            h.mic_came = h.mic_came.map(|_| now);
            if h.ready {
                h.since = now;
            }
            // Way 2 has ended the link for calls because a program held it. Asking for it again would undo that.
            h.asked_half |= step == 2;
        }
        if let Some(address) = f.address.filter(|_| f.away.is_some()) {
            // They didn't come back. Now it's a goodbye like any other of ours.
            self.tell(SoundEvent::Disconnected { address, asked: true });
            self.tell(SoundEvent::Ended { address, how: Ended::Us });
            if let Some(h) = &mut self.hush {
                h.until = Some(now + HUSH_MORE);
            }
            self.alarm(now + HUSH_MORE);
        }
        self.microphones();
        self.tell(SoundEvent::Fixed { step, ok });
    }

    // ---- call mode off, or only during calls (5.7, 5.8)

    fn call_mode(&mut self) {
        let now = self.now;
        if self.w.uses.iter().any(|u| self.is_call_program(&u.program.key) && self.w.has_mic(&u.end)) {
            self.listed_call = Some(now);
        }
        let in_call = self.listed_call.is_some_and(|t| self.since(t) < AFTER_CALL);
        if in_call && self.s.sound.call_mode == CallMode::OnlyInCalls {
            self.alarm(self.listed_call.unwrap_or(now) + AFTER_CALL);
        }
        if self.switching_calls.is_some_and(|t| self.since(t) < 120_000) || self.w.bluetooth != Some(true) || self.fixing.is_some() || self.attempt.is_some() || !self.partings.is_empty() {
            return;
        }
        for k in self.w.headsets.clone() {
            let Some(is) = k.call_mode.filter(|_| !self.ignored(k.address)) else { continue };
            let off_by_us = self.kept.calls_off.contains(&address_key(k.address));
            let Some(h) = self.heads.get(&k.address) else { continue };
            let rule = match self.s.sound.call_mode {
                CallMode::Off => Some(false),
                CallMode::OnlyInCalls => Some(in_call),
                CallMode::Normal => off_by_us.then_some(true),
            };
            let Some(want) = h.calls_wish.or(rule) else { continue };
            if want == is {
                self.heads.entry(k.address).or_default().calls_wish = None;
                continue;
            }
            if h.ready && self.since(h.since) < CALLS_CALM {
                self.alarm(h.since + CALLS_CALM);
                continue;
            }
            // Linked, and the sound isn't there yet: they are just connecting, maybe out of Windows' own settings.
            if let Some(t) = h.link_up.filter(|t| !h.ready && self.since(*t) < GIVE_UP) {
                self.alarm(t + GIVE_UP);
                continue;
            }
            // Never while somebody speaks through it.
            if !want && self.w.mic_of(&k).is_some_and(|m| self.w.uses.iter().any(|u| u.end == m.id)) {
                continue;
            }
            if self.calls_no[want as usize] {
                continue;
            }
            // Windows refused. It may only have been busy, so it gets another chance. For headphones that aren't there that's the next time
            // they connect.
            if let Some((t, _)) = h.calls_refused {
                if h.ready && self.since(t) < CALLS_AGAIN {
                    self.alarm(t + CALLS_AGAIN);
                    continue;
                }
                if !h.ready && self.since(t) < 600_000 {
                    continue;
                }
            }
            self.switching_calls = Some(now);
            self.acts.push(Act::CallMode { address: k.address, on: want });
            return;
        }
    }
    fn call_mode_done(&mut self, address: u64, on: bool, result: Result<(), u32>) {
        self.switching_calls = None;
        let (now, key) = (self.now, address_key(address));
        let h = self.heads.entry(address).or_default();
        h.calls_wish = None;
        match result {
            Ok(()) => {
                h.calls_refused = None;
                self.kept.calls_off.retain(|k| *k != key);
                if !on {
                    self.kept.calls_off.push(key);
                }
                if let Some(k) = self.w.headsets.iter_mut().find(|k| k.address == address) {
                    k.call_mode = Some(on);
                }
                self.tell(SoundEvent::Changed);
            }
            // The test mode. Said once is enough.
            Err(0) => self.calls_no[on as usize] = true,
            Err(e) => {
                let times = h.calls_refused.map_or(0, |r| r.1) + h.ready as u8;
                h.calls_refused = Some((now, times));
                // Not without an administrator, and that won't be different in a minute. Or it was the second time.
                if e == 5 || times >= 2 {
                    self.calls_no[on as usize] = true;
                    self.calls_back = Some(if on { CallMode::Off } else { CallMode::Normal });
                    let text = if on {
                        base::t!("Windows doesn't let me switch on the microphone in the headphones, so it stays off.")
                    } else {
                        base::t!("Windows doesn't let me switch off the microphone in the headphones, so it stays on.")
                    };
                    self.tell(SoundEvent::CallModeRefused { on: !on, text: text.into() });
                }
            }
        }
    }

    // ---- every program on its own output (5.11)

    /// Windows remembers it by the path of the exe, and many programs live somewhere else after every update.
    fn program_outputs(&mut self) {
        let (mut give, mut back) = (vec![], vec![]);
        for u in &self.w.uses {
            let Some(id) = self.s.program(&u.program.key).output else {
                back.push(u.program.key.clone());
                continue;
            };
            if u.end != id && self.w.has_output(&id) && self.w.has_output(&u.end) && self.given.get(&u.pid) != Some(&id) {
                give.push((u.pid, u.program.key.clone(), id));
            }
        }
        // Without a wish, and closed until now. Windows only forgets the output of a program that runs.
        for key in back {
            if let Some(ids) = self.kept.given.remove(&key) {
                self.acts.push(Act::TakeBack { key, ids });
            }
        }
        for (pid, key, id) in give {
            if self.given.len() > 500 {
                self.given.clear();
            }
            self.given.insert(pid, id.clone());
            self.program_output(key, Some(id));
        }
    }
    fn program_output(&mut self, key: ProgramKey, id: Option<String>) {
        if let Some(id) = &id {
            let given = self.kept.given.entry(key.clone()).or_default();
            if !given.contains(id) {
                given.push(id.clone());
            }
        }
        self.acts.push(Act::ProgramOutput { key, id });
    }

    // ---- what is shown

    pub fn view(&self) -> SoundView {
        let end = |e: &End, d: &[Option<String>; 3]| Endpoint {
            id: e.id.clone(),
            name: e.name.clone(),
            device: e.device.clone(),
            address: self.w.headsets.iter().find(|k| k.container == e.container && k.container != 0).map(|k| k.address),
            headphones: e.headphones,
            default: d[0].as_ref() == Some(&e.id),
            default_calls: d[2].as_ref() == Some(&e.id),
        };
        SoundView {
            outputs: self.w.ends.outputs.iter().map(|e| end(e, &self.w.ends.output)).collect(),
            mics: self.w.ends.mics.iter().map(|e| end(e, &self.w.ends.mic)).collect(),
            headsets: self
                .w
                .headsets
                .iter()
                .filter(|k| !self.ignored(k.address))
                .map(|k| {
                    let here = !self.uninvited(k.address);
                    let ready = here && self.out(k).is_some();
                    let link = here && self.heads.get(&k.address).is_some_and(|h| h.link_up.is_some());
                    Headset { address: k.address, name: k.name.clone(), vendor: k.vendor, product: k.product, connected: here && k.connected || link || ready, ready, battery: k.battery, call_mode: k.call_mode }
                })
                .collect(),
            busy: if let Some(f) = &self.fixing {
                Some(Busy::Fixing { step: f.step })
            } else if let Some(a) = &self.attempt {
                Some(Busy::Connecting { address: a.address, since: a.wall })
            } else {
                self.partings.iter().find(|p| !p.uninvited).map(|p| Busy::Disconnecting { address: p.address })
            },
            in_call_quality: self.call.clone(),
            mic_muted: self.w.mic_muted,
            bluetooth_on: self.w.bluetooth,
            drops: self.drops.iter().cloned().collect(),
            dead: self.dead.as_ref().is_some_and(|d| d.told),
            // Only the keeper knows them: what the person had muted already isn't ours.
            hushed: vec![],
        }
    }
}

fn link_gone(up: Option<Ms>, live: &[Known], address: u64) -> bool {
    up.is_none() && !live.iter().any(|k| k.address == address && k.connected)
}

/// The output after this one. Those that only exist as software stay out: nobody wants to land on a silent streaming output.
pub fn next_output(all: &[End], now: Option<&str>) -> Option<String> {
    let real: Vec<&End> = all.iter().filter(|e| !e.made_up || Some(e.id.as_str()) == now).filter(|e| !e.hands_free).collect();
    let at = real.iter().position(|e| Some(e.id.as_str()) == now);
    let next = real.get(at.map_or(0, |i| (i + 1) % real.len().max(1)))?;
    (Some(next.id.as_str()) != now).then(|| next.id.clone())
}
