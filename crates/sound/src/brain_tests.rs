//! The rules against a pretend Windows. It does what the real one does: it moves defaults by itself when a headset comes or goes, takes
//! the headset's microphone a second later, and has programs that insist on their own way.
use crate::{brain::*, ends::*, keep::Kept, nodes::*};
use base::{
    Settings,
    loud::ProgramKey,
    settings::{CallMode, MyMic, Pair, Program as ProgramSettings, address_key},
    sound::*,
};
use std::{
    collections::BTreeSet,
    sync::Arc,
    time::{Duration, SystemTime},
};

const PODS: u64 = 0xA0;
const MAX: u64 = 0xB0;

type Later = Box<dyn FnOnce(&mut Pc)>;

struct Pc {
    w: World,
    now: Ms,
    b: Brain,
    told: Vec<SoundEvent>,
    did: Vec<(Ms, Act)>,
    later: Vec<(Ms, Later)>,
    muted: BTreeSet<String>,
    /// How long a headset needs after it was asked. `None` = it doesn't answer.
    answers_after: Option<Ms>,
    /// Windows makes a new headset the default output by itself.
    moves_output: bool,
    /// Which halves come up.
    calls_half: bool,
    /// A program that puts its own output or microphone back every time.
    insists: Option<(bool, String)>,
}

fn end(id: &str, container: u128) -> End {
    End { id: id.into(), name: id.into(), device: id.into(), container, ..Default::default() }
}
fn user(end: &str, exe: &str, pid: u32) -> Use {
    Use { end: end.into(), pid, program: Program { key: ProgramKey(exe.into()), name: exe.trim_end_matches(".exe").into() } }
}
fn start_wall() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

impl Pc {
    /// Speakers for programs and music, a monitor for calls, one real microphone, AirPods that are set up but not connected.
    fn new(change: impl FnOnce(&mut Settings)) -> Pc {
        let mut s = Settings::default();
        change(&mut s);
        Pc::with(s, Kept::default(), |_| {})
    }
    fn with(s: Settings, kept: Kept, change: impl FnOnce(&mut World)) -> Pc {
        let known = |address, container, name: &str| Known { address, container, name: name.into(), vendor: 0x4C, product: 0x2027, connected: false, battery: None, call_mode: Some(true) };
        let mut w = World {
            alive: true,
            bluetooth: Some(true),
            headsets: vec![known(PODS, 0xA, "Pods"), known(MAX, 0xB, "Max")],
            ends: Snapshot {
                outputs: vec![end("speakers", 1), end("monitor", 2), End { made_up: true, ..end("streaming", 3) }],
                mics: vec![end("my mic", 4)],
                output: ["speakers", "speakers", "monitor"].map(|s| Some(s.into())),
                mic: ["my mic"; 3].map(|s| Some(s.into())),
            },
            ..Default::default()
        };
        change(&mut w);
        let mut pc = Pc {
            w,
            now: 1_000,
            b: Brain::new(Arc::new(s), kept),
            told: vec![],
            did: vec![],
            later: vec![],
            muted: BTreeSet::new(),
            answers_after: Some(3_000),
            moves_output: true,
            calls_half: true,
            insists: None,
        };
        pc.look();
        pc.told.clear();
        pc
    }
    fn send(&mut self, i: In) {
        let acts = self.b.step(self.now, start_wall() + Duration::from_millis(self.now), i);
        for a in acts {
            self.did.push((self.now, a.clone()));
            self.carry_out(a);
        }
    }
    fn look(&mut self) {
        self.send(In::World(self.w.clone()));
    }
    fn cmd(&mut self, c: SoundCmd) {
        self.send(In::Cmd(c));
    }
    fn at(&mut self, after: Ms, f: impl FnOnce(&mut Pc) + 'static) {
        self.later.push((self.now + after, Box::new(f)));
    }
    /// Time goes by. Everything that was planned happens, and the brain is woken when it wants to be.
    fn run(&mut self, ms: Ms) {
        let end = self.now + ms;
        loop {
            let planned = self.later.iter().map(|l| l.0).min();
            let Some(t) = [planned, self.b.wake()].into_iter().flatten().min().filter(|t| *t <= end) else { break };
            self.now = t.max(self.now);
            if planned == Some(t) {
                let i = self.later.iter().position(|l| l.0 == t).unwrap();
                let f = self.later.remove(i).1;
                f(self);
            } else {
                self.send(In::Tick);
            }
        }
        self.now = end;
    }
    fn carry_out(&mut self, a: Act) {
        match a {
            Act::Tell(e) => self.told.push(e),
            Act::Output { id, roles } => self.at(20, move |p| p.set(true, &id, roles)),
            Act::Mic { id, roles } => self.at(20, move |p| p.set(false, &id, roles)),
            Act::Hush(ids) => self.muted.extend(ids),
            Act::Unhush => self.muted.clear(),
            Act::Ask { address, want: Want::Connect, halves, .. } => {
                if halves == [Half::Calls] {
                    self.at(200, move |p| p.mic_comes(address));
                } else if let Some(ms) = self.answers_after {
                    self.at(ms, move |p| p.comes(address));
                }
            }
            Act::Ask { address, want: Want::Disconnect, .. } => self.at(300, move |p| p.sound_goes(address, 2_000)),
            Act::Cut(address) => self.at(50, move |p| p.goes(address)),
            Act::Failed { address, text, .. } => self.told.push(SoundEvent::ConnectFailed(address, text.into())),
            _ => {}
        }
    }
    fn set(&mut self, output: bool, id: &str, roles: Roles) {
        let d = if output { &mut self.w.ends.output } else { &mut self.w.ends.mic };
        for r in 0..3 {
            if roles[r] {
                d[r] = Some(id.into());
            }
        }
        self.look();
        if let Some((_, own)) = self.insists.clone().filter(|(o, own)| *o == output && own != id) {
            self.at(400, move |p| p.set(output, &own, [true; 3]));
        }
    }
    fn part(&self, address: u64) -> (String, String, u128) {
        let k = self.w.headsets.iter().find(|k| k.address == address).unwrap();
        (k.name.clone(), format!("{} mic", k.name), k.container)
    }
    fn comes(&mut self, address: u64) {
        let (out, _, c) = self.part(address);
        if self.w.ends.outputs.iter().any(|e| e.id == out) {
            return;
        }
        self.send(In::Link { address, call: false, up: true, by_hand: false });
        self.w.headsets.iter_mut().find(|k| k.address == address).unwrap().connected = true;
        self.w.ends.outputs.insert(0, end(&out, c));
        self.look();
        if self.moves_output {
            self.at(50, move |p| {
                if p.w.ends.outputs.iter().any(|e| e.id == out) {
                    p.set(true, &out, [true; 3]);
                }
            });
        }
        if self.calls_half {
            self.at(600, move |p| p.mic_comes(address));
        }
    }
    fn mic_comes(&mut self, address: u64) {
        let (out, mic, c) = self.part(address);
        if !self.w.ends.outputs.iter().any(|e| e.id == out) || self.w.ends.mics.iter().any(|m| m.id == mic) {
            return;
        }
        self.w.ends.mics.push(end(&mic, c));
        self.look();
        self.at(400, move |p| {
            if p.w.ends.mics.iter().any(|m| m.id == mic) {
                p.set(false, &mic, [true; 3]);
            }
        });
    }
    /// The sound goes, the link a little later, as when somebody on this PC ends it.
    fn sound_goes(&mut self, address: u64, link_after: Ms) {
        let (out, mic, _) = self.part(address);
        self.w.uses.retain(|u| u.end != out && u.end != mic);
        self.w.ends.outputs.retain(|e| e.id != out);
        self.w.ends.mics.retain(|e| e.id != mic);
        let jump = |d: &mut [Option<String>; 3], gone: &str, to: Option<String>| d.iter_mut().filter(|x| x.as_deref() == Some(gone)).for_each(|x| *x = to.clone());
        // Windows jumps to whatever it likes, not to what was there before.
        jump(&mut self.w.ends.output, &out, self.w.ends.outputs.last().map(|e| e.id.clone()));
        jump(&mut self.w.ends.mic, &mic, self.w.ends.mics.first().map(|e| e.id.clone()));
        if link_after == 0 {
            self.link_goes(address);
        }
        self.look();
        if link_after > 0 {
            self.at(link_after, move |p| {
                p.link_goes(address);
                p.look();
            });
        }
    }
    fn link_goes(&mut self, address: u64) {
        self.w.headsets.iter_mut().find(|k| k.address == address).unwrap().connected = false;
        self.send(In::Link { address, call: false, up: false, by_hand: false });
    }
    /// They leave by themselves: everything goes at once.
    fn goes(&mut self, address: u64) {
        self.sound_goes(address, 0);
    }
    fn play(&mut self, on: &str, exe: &str, pid: u32) {
        self.w.uses.push(user(on, exe, pid));
        self.look();
    }
    fn quiet(&mut self, on: &str) {
        self.w.uses.retain(|u| u.end != on);
        self.look();
    }
    /// Connected some time ago, everything has settled.
    fn connected(mut self) -> Pc {
        self.cmd(SoundCmd::Connect(PODS));
        self.run(60_000);
        assert_eq!(self.outputs(), ["Pods"; 3]);
        self.told.clear();
        self.did.clear();
        self
    }
    fn outputs(&self) -> [&str; 3] {
        std::array::from_fn(|r| self.w.ends.output[r].as_deref().unwrap_or(""))
    }
    fn mics(&self) -> [&str; 3] {
        std::array::from_fn(|r| self.w.ends.mic[r].as_deref().unwrap_or(""))
    }
    fn count(&self, f: impl Fn(&Act) -> bool) -> usize {
        self.did.iter().filter(|a| f(&a.1)).count()
    }
    fn asked(&self) -> Vec<(Ms, Want, Vec<Half>)> {
        self.did.iter().filter_map(|(t, a)| if let Act::Ask { want, halves, .. } = a { Some((*t, *want, halves.clone())) } else { None }).collect()
    }
    fn has(&self, e: &SoundEvent) -> bool {
        self.told.contains(e)
    }
    fn drops(&self) -> Vec<(Why, Option<u32>)> {
        self.told.iter().filter_map(|e| if let SoundEvent::Dropped(d) = e { Some((d.why.clone(), d.ms)) } else { None }).collect()
    }
}
const BOTH: [Half; 2] = [Half::Stereo, Half::Calls];

// ---- connecting

#[test]
fn connecting_asks_both_halves_once_and_moves_everything() {
    let mut p = Pc::new(|_| {});
    p.moves_output = false;
    p.cmd(SoundCmd::Connect(PODS));
    assert!(matches!(p.b.view().busy, Some(Busy::Connecting { address: PODS, .. })));
    p.run(1_500);
    assert!(p.muted.is_empty(), "nobody has answered yet");
    p.send(In::Link { address: PODS, call: false, up: true, by_hand: false });
    assert_eq!(p.muted.iter().collect::<Vec<_>>(), ["speakers"], "the speakers are silent while it moves");
    p.run(1_400);
    assert!(!p.muted.is_empty());
    p.run(7_000);
    assert_eq!(p.asked(), [(1_000, Want::Connect, BOTH.to_vec())], "both halves at the same moment, and then they are left alone");
    assert_eq!(p.outputs(), ["Pods"; 3], "calls included");
    assert_eq!(p.mics(), ["my mic"; 3], "Windows took it, we put it back");
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: true }));
    assert!(p.has(&SoundEvent::OutputChanged { from: Some("speakers".into()), to: "Pods".into(), asked: true }));
    assert!(p.muted.is_empty() && p.b.view().busy.is_none());
    let h = &p.b.view().headsets[0];
    assert!(h.connected && h.ready);
}

#[test]
fn a_second_try_comes_late_and_then_there_is_an_honest_sentence() {
    let mut p = Pc::new(|_| {});
    p.answers_after = None;
    p.cmd(SoundCmd::Connect(PODS));
    p.run(7_900);
    assert_eq!(p.asked().len(), 1, "asking again too soon keeps them from connecting");
    p.run(11_000);
    assert_eq!(p.asked().iter().map(|a| a.0).collect::<Vec<_>>(), [1_000, 1_000 + AGAIN]);
    assert_eq!(p.count(|a| matches!(a, Act::Hush(_))), 0, "nobody answers, so the music goes on");
    p.run(2_000);
    assert!(p.has(&SoundEvent::ConnectFailed(PODS, asleep().into())));
    assert!(p.muted.is_empty() && p.b.view().busy.is_none());
    // They come after all. It was still us.
    p.run(3_000);
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: true }));
    // Much later it wouldn't have been.
    let mut p = Pc::new(|_| {});
    p.answers_after = None;
    p.cmd(SoundCmd::Connect(PODS));
    p.run(60_000);
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: false }));
}

#[test]
fn says_why_it_cannot_connect() {
    let mut p = Pc::new(|_| {});
    p.w.bluetooth = Some(false);
    p.look();
    p.cmd(SoundCmd::Connect(PODS));
    assert!(p.has(&SoundEvent::ConnectFailed(PODS, no_bluetooth().into())) && p.asked().is_empty());
    let mut p = Pc::new(|_| {});
    p.w.bluetooth = None;
    p.look();
    p.cmd(SoundCmd::Connect(PODS));
    assert!(p.has(&SoundEvent::ConnectFailed(PODS, no_adapter().into())) && p.asked().is_empty());
    let mut p = Pc::new(|_| {});
    p.cmd(SoundCmd::Connect(0x77));
    assert!(p.has(&SoundEvent::ConnectFailed(0x77, not_set_up().into())) && p.asked().is_empty() && p.muted.is_empty());
    // The link is there, the sound isn't.
    let mut p = Pc::new(|_| {});
    p.answers_after = None;
    p.cmd(SoundCmd::Connect(PODS));
    p.run(2_000);
    p.send(In::Link { address: PODS, call: false, up: true, by_hand: false });
    p.run(20_000);
    assert!(p.has(&SoundEvent::ConnectFailed(PODS, no_sound().into())));
}

#[test]
fn a_broken_pairing_is_told_once() {
    let mut p = Pc::new(|_| {});
    p.answers_after = None;
    p.cmd(SoundCmd::Connect(PODS));
    for _ in 0..6 {
        p.run(1_500);
        p.send(In::Link { address: PODS, call: false, up: true, by_hand: false });
        p.run(700);
        p.send(In::Link { address: PODS, call: false, up: false, by_hand: false });
    }
    let n = p.told.iter().filter(|e| **e == SoundEvent::ConnectFailed(PODS, broken().into())).count();
    assert_eq!(n, 1);
    assert!(p.muted.is_empty() && p.b.view().busy.is_none());
}

#[test]
fn connect_while_connected_only_brings_the_sound_there() {
    let mut p = Pc::new(|_| {}).connected();
    p.set(true, "speakers", [true; 3]);
    p.run(10_000);
    p.cmd(SoundCmd::Connect(PODS));
    p.run(1_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    assert!(p.asked().is_empty() && p.b.view().busy.is_none());
}

#[test]
fn stop_stops_also_when_they_come_later() {
    // Stop after 1 s, and they come after 7. What was asked can't be taken back, but they can be sent away.
    let mut p = Pc::new(|_| {});
    p.answers_after = Some(7_000);
    p.cmd(SoundCmd::Connect(PODS));
    p.run(1_000);
    p.cmd(SoundCmd::Disconnect(PODS));
    p.run(60_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    assert!(!p.b.view().headsets[0].connected && p.b.view().busy.is_none() && p.muted.is_empty());
    assert!(!p.told.iter().any(|e| matches!(e, SoundEvent::Connected { .. } | SoundEvent::Disconnected { .. })), "{:?}", p.told);
    // Pressed in the second in which they happen to be away.
    let mut p = Pc::new(|_| {}).connected();
    p.goes(PODS);
    p.run(1_000);
    p.cmd(SoundCmd::Disconnect(PODS));
    p.run(2_000);
    p.comes(PODS);
    assert!(!p.b.view().headsets[0].connected, "nobody has to see them");
    p.run(20_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    // Two requests were on their way, and both are answered.
    let mut p = Pc::new(|_| {});
    p.answers_after = Some(9_500);
    p.cmd(SoundCmd::Connect(PODS));
    p.run(9_000);
    p.cmd(SoundCmd::Disconnect(PODS));
    p.run(60_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    assert!(!p.b.view().headsets[0].connected && p.muted.is_empty());
    // Much later they are welcome again.
    p.comes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    // Stopped, and then connected by hand in Windows: that counts.
    let mut p = Pc::new(|_| {});
    p.answers_after = None;
    p.cmd(SoundCmd::Connect(PODS));
    p.run(1_000);
    p.cmd(SoundCmd::Disconnect(PODS));
    p.run(9_000);
    p.w.settings_open = true;
    p.comes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
}

#[test]
fn the_pair_that_was_clicked_last_wins() {
    for (first, second) in [(6_000, 3_000), (2_000, 3_000), (9_000, 1_000)] {
        let mut p = Pc::new(|_| {});
        p.answers_after = Some(first);
        p.cmd(SoundCmd::Connect(MAX));
        p.run(1_000);
        p.answers_after = Some(second);
        p.cmd(SoundCmd::Connect(PODS));
        p.run(60_000);
        assert_eq!(p.outputs(), ["Pods"; 3], "the wrong pair came after {first} ms, the right one after {second}");
        assert!(!p.b.view().headsets[1].connected);
        assert!(p.b.view().busy.is_none() && p.muted.is_empty());
        p.goes(PODS);
        p.run(10_000);
        assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    }
}

#[test]
fn connect_while_they_are_on_their_way_out() {
    for ms in [0, 200, 290, 400] {
        let mut p = Pc::new(|_| {}).connected();
        p.cmd(SoundCmd::Disconnect(PODS));
        p.run(ms);
        p.cmd(SoundCmd::Connect(PODS));
        assert!(matches!(p.b.view().busy, Some(Busy::Connecting { address: PODS, .. })));
        p.run(60_000);
        assert_eq!(p.outputs(), ["Pods"; 3], "Connect {ms} ms after Disconnect");
        assert!(p.b.view().busy.is_none() && p.muted.is_empty());
    }
    // They don't let go at all. Then they are simply here.
    let mut p = Pc::new(|_| {}).connected();
    p.cmd(SoundCmd::Disconnect(PODS));
    p.later.clear();
    p.cmd(SoundCmd::Connect(PODS));
    for _ in 0..300 {
        p.later.clear();
        p.run(100);
    }
    assert!(p.b.view().busy.is_none() && p.b.view().headsets[0].ready && p.muted.is_empty());
}

#[test]
fn connecting_always_ends() {
    // Connect, Disconnect, Connect, and then the lid is closed, before or after the last Connect was really asked for.
    for awake in [100, 2_500, 5_000, 7_400, 9_000, 15_000] {
        for sleeps in [1_000, 5_000, 3_600_000] {
            let mut p = Pc::new(|_| {});
            p.answers_after = None;
            p.cmd(SoundCmd::Connect(PODS));
            p.run(200);
            p.cmd(SoundCmd::Disconnect(PODS));
            p.run(700);
            p.cmd(SoundCmd::Connect(PODS));
            p.run(awake);
            // Nothing runs while it sleeps, so all alarms are over at once.
            let slept = p.now;
            p.now += sleeps;
            p.cmd(SoundCmd::WakeUp);
            p.run(60_000);
            let connects: Vec<Ms> = p.asked().into_iter().filter(|a| a.1 == Want::Connect).map(|a| a.0).collect();
            if sleeps < 10_000 {
                assert!(connects.iter().any(|t| *t > 1_900), "the last click counts: {awake} ms awake, {sleeps} ms asleep, {connects:?}");
            } else {
                assert!(connects.iter().all(|t| *t <= slept), "nobody wants that any more an hour later: {awake} ms awake, {connects:?}");
            }
            assert!(p.b.view().busy.is_none(), "still connecting: {awake} ms awake, {sleeps} ms asleep");
            assert!(p.muted.is_empty());
            assert_eq!(p.told.iter().filter(|e| matches!(e, SoundEvent::ConnectFailed(..))).count(), 1, "{awake} ms awake, {sleeps} ms asleep");
        }
    }
}

#[test]
fn nobody_asks_for_a_missing_half_while_something_plays() {
    let mut p = Pc::new(|_| {});
    p.calls_half = false;
    p.cmd(SoundCmd::Connect(PODS));
    p.run(5_000);
    p.play("Pods", "spotify.exe", 7);
    for _ in 0..20 {
        p.run(1_000);
        p.look();
    }
    let halves = |p: &Pc| p.asked().iter().filter(|a| a.2 == [Half::Calls]).count();
    assert_eq!(halves(&p), 0, "the music would stop for it");
    // The song is over. Now it doesn't hurt anybody.
    p.quiet("Pods");
    p.run(100);
    assert_eq!(halves(&p), 1);
    p.run(60_000);
    assert_eq!(halves(&p), 1);
}

#[test]
fn asks_once_for_a_half_that_did_not_come() {
    let mut p = Pc::new(|_| {});
    p.calls_half = false;
    p.cmd(SoundCmd::Connect(PODS));
    p.run(30_000);
    let a = p.asked();
    assert_eq!((a.len(), a[1].2.clone()), (2, vec![Half::Calls]));
    assert_eq!(p.mics(), ["my mic"; 3]);
    // With call mode off there is no second half to miss.
    let mut p = Pc::new(|s| s.sound.call_mode = CallMode::Off);
    p.calls_half = false;
    p.w.headsets[0].call_mode = Some(false);
    p.look();
    p.cmd(SoundCmd::Connect(PODS));
    p.run(30_000);
    assert_eq!(p.asked().len(), 1);
}

#[test]
fn who_wanted_the_connection() {
    // They come by themselves, or the PC grabs them.
    let mut p = Pc::new(|_| {});
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: false }));
    // The person clicked in Windows' settings, and has closed them again when the sound is ready.
    let mut p = Pc::new(|_| {});
    p.send(In::Link { address: PODS, call: false, up: true, by_hand: true });
    p.run(2_000);
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: true }));
    // A wanted one that broke comes back by itself: still wanted. An unwanted one stays unwanted.
    let mut p = Pc::new(|_| {}).connected();
    p.goes(PODS);
    p.run(10_000);
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: true }));
    let mut p = Pc::new(|_| {});
    p.comes(PODS);
    p.run(30_000);
    p.goes(PODS);
    p.run(5_000);
    p.told.clear();
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: false }));
    // After our own Disconnect they are the phone's.
    let mut p = Pc::new(|_| {}).connected();
    p.cmd(SoundCmd::Disconnect(PODS));
    p.run(15_000);
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: false }));
}

// ---- disconnecting, and back to the old output

#[test]
fn disconnect_goes_back_to_the_old_outputs_of_each_role() {
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.cmd(SoundCmd::Disconnect(PODS));
    assert!(p.muted.contains("speakers"), "silent before the sound can jump there");
    p.run(1_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"], "as before, although Windows jumped somewhere else");
    assert!(p.has(&SoundEvent::Disconnected { address: PODS, asked: true }) && p.has(&SoundEvent::Ended { address: PODS, how: Ended::Us }));
    assert!(!p.muted.is_empty());
    p.run(3_000);
    assert!(p.muted.is_empty() && p.b.view().busy.is_none() && p.drops().is_empty());
    assert_eq!(p.told.iter().filter(|e| matches!(e, SoundEvent::Ended { .. })).count(), 1);
}

#[test]
fn a_headset_that_does_not_let_go_is_cut_off() {
    let mut p = Pc::new(|_| {}).connected();
    p.cmd(SoundCmd::Disconnect(PODS));
    p.later.clear();
    p.run(5_000);
    assert_eq!(p.count(|a| matches!(a, Act::Cut(PODS))), 1);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    // Not even that helps: nothing stays muted and nothing hangs.
    let mut p = Pc::new(|_| {}).connected();
    p.cmd(SoundCmd::Disconnect(PODS));
    for _ in 0..200 {
        p.later.clear();
        p.run(50);
    }
    assert!(p.muted.is_empty() && p.b.view().busy.is_none());
}

#[test]
fn tells_how_it_ended() {
    let how = |f: fn(&mut Pc)| {
        let mut p = Pc::new(|_| {}).connected();
        f(&mut p);
        p.run(5_000);
        assert!(p.has(&SoundEvent::Disconnected { address: PODS, asked: false }));
        assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
        p.told.iter().filter_map(|e| if let SoundEvent::Ended { how, .. } = e { Some(*how) } else { None }).collect::<Vec<_>>()
    };
    assert_eq!(how(|p| p.goes(PODS)), [Ended::Headset]);
    assert_eq!(how(|p| p.sound_goes(PODS, 2_500)), [Ended::Windows]);
    // The message about the link is late, but not too late.
    assert_eq!(how(|p| p.sound_goes(PODS, 600)), [Ended::Headset]);
}

#[test]
fn the_choice_of_the_person_wins() {
    let mut p = Pc::new(|_| {}).connected();
    p.set(true, "monitor", [true; 3]);
    p.run(30_000);
    assert_eq!(p.outputs(), ["monitor"; 3]);
    p.goes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["monitor"; 3], "they weren't the default any more, so nothing goes back");
    assert_eq!(p.count(|a| matches!(a, Act::Output { .. })), 0);
    // Next time the sound follows again, and goes back to the new choice.
    p.comes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    p.goes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["monitor"; 3]);
}

#[test]
fn a_pulled_plug_is_no_choice() {
    // The speakers are pulled out, Windows jumps to the monitor, the headphones come, the speakers are back.
    let mut p = Pc::new(|_| {});
    let plug = p.w.ends.outputs.remove(0);
    p.w.ends.output = ["monitor"; 3].map(|s| Some(s.into()));
    p.look();
    p.run(20_000);
    p.comes(PODS);
    p.run(20_000);
    p.w.ends.outputs.insert(0, plug);
    p.look();
    p.run(20_000);
    p.goes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    // Still pulled out when the headphones leave: then where Windows had jumped to is as good as it gets.
    let mut p = Pc::new(|_| {});
    p.w.ends.outputs.remove(0);
    p.w.ends.output = ["monitor"; 3].map(|s| Some(s.into()));
    p.look();
    p.run(20_000);
    p.comes(PODS);
    p.run(20_000);
    p.goes(PODS);
    p.run(5_000);
    assert!(p.w.ends.outputs.iter().any(|e| Some(&e.id) == p.w.ends.output[0].as_ref()));
}

/// Windows makes something the default that was just plugged in.
fn plugged_in(p: &mut Pc, id: &str) {
    p.w.ends.outputs.insert(0, end(id, 5));
    p.look();
    p.run(100);
    p.set(true, id, [true; 3]);
}

#[test]
fn what_windows_picked_and_what_stayed_is_the_old_output() {
    // Wired headphones are plugged in, and nobody ever clicks anything.
    let mut p = Pc::new(|_| {});
    p.run(3_600_000);
    plugged_in(&mut p, "wired");
    p.run(3 * 3_600_000);
    p.cmd(SoundCmd::Connect(PODS));
    p.run(60_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["wired"; 3], "not the loudspeakers from before");
    // Pulled out again: the loudspeakers, and they stay the ones to go back to.
    p.w.ends.outputs.retain(|e| e.id != "wired");
    p.w.ends.output = ["speakers", "speakers", "monitor"].map(|s| Some(s.into()));
    p.look();
    p.run(60_000);
    p.comes(PODS);
    p.run(60_000);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    // The app is there at sign-in before the sound card is.
    let mut p = Pc::new(|_| {});
    p.run(1_000);
    plugged_in(&mut p, "usb card");
    p.run(3_600_000);
    p.comes(PODS);
    p.run(60_000);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["usb card"; 3]);
}

#[test]
fn plugged_in_a_moment_before_they_come() {
    for ms in [0, 50, 200, 700, 2_900] {
        let mut p = Pc::new(|_| {});
        plugged_in(&mut p, "wired");
        p.run(ms);
        p.comes(PODS);
        p.run(700);
        p.goes(PODS);
        p.run(10_000);
        assert_eq!(p.outputs(), ["wired"; 3], "{ms} ms before");
    }
}

#[test]
fn two_pairs_take_turns() {
    // Both are connected, and the person switches between them. When one leaves, the sound goes to the one that was in use before.
    let mut p = Pc::new(|_| {});
    p.comes(MAX);
    p.run(30_000);
    p.comes(PODS);
    p.run(30_000);
    p.cmd(SoundCmd::Connect(MAX));
    p.run(30_000);
    assert_eq!(p.outputs(), ["Max"; 3]);
    p.goes(MAX);
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    // Bluetooth goes off and on. The sound was on one pair, and only the other one is back.
    let mut p = Pc::new(|_| {}).connected();
    p.comes(MAX);
    p.run(30_000);
    p.goes(PODS);
    p.goes(MAX);
    p.run(4_600);
    p.comes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
}

#[test]
fn a_choice_around_the_moment_they_leave_counts() {
    // Hears nothing, and picks the monitor two seconds after they left.
    let mut p = Pc::new(|_| {}).connected();
    p.goes(PODS);
    p.run(2_000);
    p.set(true, "monitor", [true; 3]);
    p.run(3_600_000);
    p.comes(PODS);
    p.run(60_000);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["monitor"; 3]);
    // Or just before.
    for ms in [150, 700] {
        let mut p = Pc::new(|_| {}).connected();
        p.set(true, "monitor", [true; 3]);
        p.run(ms);
        p.goes(PODS);
        p.run(10_000);
        assert_eq!(p.outputs(), ["monitor"; 3], "picked {ms} ms before");
    }
    // Windows moves the sound itself, and we see that a moment before we see them leave. That's no choice.
    let mut p = Pc::new(|_| {}).connected();
    p.set(true, "streaming", [true; 3]);
    p.run(40);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    // They come back by themselves after ten seconds, but the person has chosen something else meanwhile.
    let mut p = Pc::new(|_| {}).connected();
    p.moves_output = false;
    p.goes(PODS);
    p.run(5_000);
    p.set(true, "monitor", [true; 3]);
    p.run(5_000);
    p.comes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["monitor"; 3]);
}

#[test]
fn moved_away_and_back_while_they_stay_connected() {
    for by_our_button in [true, false] {
        let mut p = Pc::new(|_| {}).connected();
        p.set(true, "monitor", [true; 3]);
        p.run(3_600_000);
        if by_our_button {
            p.cmd(SoundCmd::Connect(PODS));
        } else {
            p.set(true, "Pods", [true; 3]);
        }
        p.run(3_600_000);
        assert_eq!(p.outputs(), ["Pods"; 3]);
        p.goes(PODS);
        p.run(10_000);
        assert_eq!(p.outputs(), ["monitor"; 3], "the last one that was in use, not the one from this morning");
    }
    // Picked in our own window.
    let mut p = Pc::new(|_| {}).connected();
    p.cmd(SoundCmd::Output("monitor".into()));
    p.run(60_000);
    p.cmd(SoundCmd::Output("Pods".into()));
    p.run(60_000);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["monitor"; 3]);
}

#[test]
fn one_pair_takes_over_and_the_other_leaves_at_once() {
    for ms in [0, 60, 400, 900, 5_000] {
        let mut p = Pc::new(|_| {}).connected();
        p.play("Pods", "spotify.exe", 7);
        p.comes(MAX);
        p.run(ms);
        p.goes(PODS);
        p.run(10_000);
        assert_eq!(p.outputs(), ["Max"; 3], "the first pair left {ms} ms later");
        // And back to the room when the second one leaves too, not to a pair that is gone.
        p.goes(MAX);
        p.run(10_000);
        assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    }
}

#[test]
fn nothing_moves_when_it_is_switched_off() {
    let mut p = Pc::new(|s| (s.sound.follow, s.sound.back) = (false, false));
    p.moves_output = false;
    p.comes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    p.set(true, "Pods", [true; 3]);
    p.run(5_000);
    p.goes(PODS);
    p.run(5_000);
    assert_eq!(p.count(|a| matches!(a, Act::Output { .. })), 0);
}

#[test]
fn a_gap_brings_back_what_was_there_and_no_more() {
    // The person had sent calls to the monitor while they were connected.
    let mut p = Pc::new(|_| {}).connected();
    p.moves_output = false;
    p.set(true, "monitor", [false, false, true]);
    p.run(30_000);
    p.goes(PODS);
    p.run(1_200);
    p.comes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods", "Pods", "monitor"]);
    // Pressing Connect is another thing: then everything goes there.
    p.goes(PODS);
    p.run(1_000);
    p.cmd(SoundCmd::Connect(PODS));
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
}

#[test]
fn speakers_are_silent_only_when_somebody_answers() {
    let link = |p: &mut Pc, up| p.send(In::Link { address: PODS, call: false, up, by_hand: false });
    let mut p = Pc::new(|_| {});
    p.answers_after = None;
    p.cmd(SoundCmd::Connect(PODS));
    p.run(2_000);
    // They answer, and it breaks off again: a phone doesn't let go.
    link(&mut p, true);
    assert!(p.muted.contains("speakers"));
    p.run(500);
    link(&mut p, false);
    p.run(1_600);
    assert!(p.muted.is_empty());
    // The second time the link stays, and no sound comes. The room doesn't wait for that until the end.
    p.run(4_000);
    link(&mut p, true);
    p.run(7_900);
    assert!(p.muted.contains("speakers"));
    p.run(200);
    assert!(p.muted.is_empty() && p.b.view().busy.is_some());
    p.run(30_000);
    assert_eq!(p.count(|a| matches!(a, Act::Hush(_))), 2);
    // It was linked all the time, only without sound. Then it isn't silent before they are really there.
    p.cmd(SoundCmd::Connect(PODS));
    p.run(3_000);
    assert!(p.muted.is_empty());
    p.comes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    // Not wanted.
    let mut p = Pc::new(|s| s.sound.hush_speakers = false);
    p.cmd(SoundCmd::Connect(PODS));
    p.run(1_000);
    link(&mut p, true);
    p.run(10_000);
    assert_eq!(p.count(|a| matches!(a, Act::Hush(_))), 0);
}

#[test]
fn never_fights_another_program_over_the_output() {
    let mut p = Pc::new(|_| {});
    p.insists = Some((true, "monitor".into()));
    p.cmd(SoundCmd::Connect(PODS));
    p.run(120_000);
    assert_eq!(p.count(|a| matches!(a, Act::Output { .. })), 1, "said once, then left alone");
    assert!(p.muted.is_empty());
}

#[test]
fn a_mixer_as_the_default_is_left_alone() {
    let mut p = Pc::new(|_| {});
    p.set(true, "streaming", [true, true, false]);
    p.run(10_000);
    for windows in [false, true] {
        p.moves_output = windows;
        p.comes(PODS);
        p.run(5_000);
        assert_eq!(p.count(|a| matches!(a, Act::Output { .. })), 0);
        p.goes(PODS);
        p.run(1_000);
        p.cmd(SoundCmd::Connect(PODS));
        assert!(p.muted.is_empty(), "the sound stays in the mixer, so it isn't silenced");
        p.run(20_000);
        p.goes(PODS);
        p.set(true, "streaming", [true, true, false]);
        p.run(10_000);
        p.did.clear();
    }
}

#[test]
fn two_headsets_hand_over_to_each_other() {
    let mut p = Pc::new(|_| {}).connected();
    p.comes(MAX);
    p.run(30_000);
    assert_eq!(p.outputs(), ["Max"; 3]);
    p.goes(MAX);
    p.run(5_000);
    assert_eq!(p.outputs(), ["Pods"; 3], "the old output was the other pair");
    p.goes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    assert_eq!(p.mics(), ["my mic"; 3]);
}

#[test]
fn started_while_they_are_connected() {
    let kept = Kept { output: ["speakers", "speakers", "monitor"].map(|s| Some(s.into())), mic: ["my mic"; 3].map(|s| Some(s.into())), ..Default::default() };
    let there = |w: &mut World| {
        w.headsets[0].connected = true;
        w.ends.outputs.insert(0, end("Pods", 0xA));
        w.ends.mics.push(end("Pods mic", 0xA));
        w.ends.output = ["Pods"; 3].map(|s| Some(s.into()));
        w.ends.mic = ["Pods mic"; 3].map(|s| Some(s.into()));
    };
    let mut p = Pc::with(Settings::default(), kept.clone(), there);
    p.run(1_000);
    assert_eq!(p.mics(), ["my mic"; 3], "Windows took it before we were there");
    assert!(!p.told.iter().any(|e| matches!(e, SoundEvent::Connected { .. })), "that's how it is, not news");
    assert_eq!(p.count(|a| matches!(a, Act::Output { .. })), 0);
    p.run(60_000);
    p.goes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"], "remembered from the last time");
    // Nothing remembered, but only one real microphone: that one.
    let mut p = Pc::with(Settings::default(), Kept::default(), there);
    p.run(1_000);
    assert_eq!(p.mics(), ["my mic"; 3]);
}

// ---- Windows 10: two outputs for one headset

fn calls_only() -> End {
    End { hands_free: true, ..end("Pods calls", 0xA) }
}

#[test]
fn the_output_for_calls_is_not_the_one_for_music() {
    // It comes first, and the good one is 0.4 or 2.5 s behind it.
    for behind in [400, 2_500] {
        for windows_moves_it in [false, true] {
            let mut p = Pc::new(|_| {});
            p.answers_after = None;
            p.cmd(SoundCmd::Connect(PODS));
            p.run(3_000);
            p.w.headsets[0].connected = true;
            p.w.ends.outputs.insert(0, calls_only());
            p.look();
            if windows_moves_it {
                p.set(true, "Pods calls", [true; 3]);
            }
            p.run(behind);
            assert!(!p.b.view().headsets[0].ready, "music would sound like a telephone");
            p.w.ends.outputs.insert(0, end("Pods", 0xA));
            p.look();
            p.run(30_000);
            assert_eq!(p.outputs(), ["Pods"; 3], "{behind} ms behind, Windows moved it: {windows_moves_it}");
            assert_eq!(p.told.iter().filter(|e| matches!(e, SoundEvent::Connected { .. })).count(), 1);
            p.w.ends.outputs.retain(|e| e.id != "Pods calls");
            p.goes(PODS);
            p.run(10_000);
            assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
        }
    }
    // An old headset that can do nothing better.
    let mut p = Pc::new(|_| {});
    p.w.ends.outputs.insert(0, calls_only());
    p.look();
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods calls"; 3]);
    assert!(p.b.view().headsets[0].ready);
}

#[test]
fn when_only_the_output_for_calls_is_left_they_are_gone() {
    let mut p = Pc::new(|_| {});
    p.w.headsets[0].connected = true;
    p.w.ends.outputs.insert(0, calls_only());
    p.w.ends.outputs.insert(0, end("Pods", 0xA));
    p.look();
    p.run(30_000);
    p.play("Pods", "firefox.exe", 7);
    p.run(30_000);
    p.told.clear();
    p.w.uses.clear();
    p.w.ends.outputs.retain(|e| e.id != "Pods");
    p.w.ends.output = ["streaming"; 3].map(|s| Some(s.into()));
    p.look();
    assert!(p.has(&SoundEvent::Disconnected { address: PODS, asked: false }), "the music is in the room");
    assert!(!p.muted.is_empty());
    p.run(60_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    assert!(!p.told.iter().any(|e| matches!(e, SoundEvent::Connected { .. })), "the rest of them is no new connection");
    // The good one is back.
    p.w.ends.outputs.insert(0, end("Pods", 0xA));
    p.look();
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
}

// ---- the microphone stays

#[test]
fn the_microphone_goes_back_to_the_one_that_was_there_or_that_was_picked() {
    let mut p = Pc::new(|s| s.sound.mic = Some("studio mic".into()));
    p.w.ends.mics.push(end("studio mic", 9));
    p.look();
    p.comes(PODS);
    p.run(5_000);
    assert_eq!(p.mics(), ["studio mic"; 3]);
    // The one that stays is the headset's own.
    let mut p = Pc::new(|s| s.sound.mic = Some("Pods mic".into()));
    p.comes(PODS);
    p.run(30_000);
    assert_eq!(p.mics(), ["Pods mic"; 3]);
    assert_eq!(p.count(|a| matches!(a, Act::Mic { .. })), 0);
    // Windows decides, or we only ask.
    for m in [MyMic::Leave, MyMic::Ask] {
        let mut p = Pc::new(|s| s.sound.my_mic = m);
        p.comes(PODS);
        p.run(5_000);
        assert_eq!(p.mics(), ["Pods mic"; 3]);
        assert_eq!(p.count(|a| matches!(a, Act::Mic { .. })), 0);
        // The person answers "keep mine": it happens at once, not at the next connection.
        let mut s = Settings::default();
        s.sound.my_mic = MyMic::Keep;
        p.run(60_000);
        p.cmd(SoundCmd::Settings(Arc::new(s)));
        p.run(100);
        assert_eq!(p.mics(), ["my mic"; 3]);
    }
}

#[test]
fn without_another_microphone_it_stays() {
    let mut p = Pc::with(Settings::default(), Kept::default(), |w| {
        w.ends.mics.clear();
        w.ends.mic = Default::default();
    });
    p.comes(PODS);
    p.run(5_000);
    assert_eq!(p.mics(), ["Pods mic"; 3]);
    assert_eq!(p.count(|a| matches!(a, Act::Mic { .. })), 0);
    // Two that could be it, and we have never seen which one is used: no guessing about who hears whom.
    let mut p = Pc::with(Settings::default(), Kept::default(), |w| {
        w.ends.mics = vec![end("one", 5), end("two", 6), End { line: true, ..end("line", 7) }];
        w.ends.mic = Default::default();
    });
    p.comes(PODS);
    p.run(5_000);
    assert_eq!(p.count(|a| matches!(a, Act::Mic { .. })), 0);
}

#[test]
fn a_microphone_picked_by_hand_stays_also_next_time() {
    let mut p = Pc::new(|_| {}).connected();
    p.set(false, "Pods mic", [true; 3]);
    p.run(30_000);
    assert_eq!(p.mics(), ["Pods mic"; 3]);
    p.goes(PODS);
    p.run(30_000);
    assert_eq!(p.mics(), ["my mic"; 3]);
    p.comes(PODS);
    p.run(30_000);
    assert_eq!(p.mics(), ["Pods mic"; 3], "that was a choice, not Windows");
    // And taken back by hand, it's over.
    p.set(false, "my mic", [true; 3]);
    p.run(30_000);
    p.goes(PODS);
    p.run(30_000);
    p.comes(PODS);
    p.run(30_000);
    assert_eq!(p.mics(), ["my mic"; 3]);
}

#[test]
fn a_microphone_that_loses_its_plug_is_no_choice() {
    let mut p = Pc::new(|_| {}).connected();
    let own = p.w.ends.mics.remove(0);
    p.w.ends.mic = ["Pods mic"; 3].map(|s| Some(s.into()));
    p.look();
    p.run(40_000);
    assert_eq!(p.mics(), ["Pods mic"; 3], "there is no other one");
    // It's plugged in again, and Windows doesn't bother.
    p.w.ends.mics.push(own);
    p.look();
    p.run(1_000);
    assert_eq!(p.mics(), ["my mic"; 3]);
    p.run(60_000);
    p.goes(PODS);
    p.run(5_000);
    p.comes(PODS);
    p.run(30_000);
    assert_eq!(p.mics(), ["my mic"; 3], "and it stays the one next time");
}

#[test]
fn never_fights_over_the_microphone() {
    let mut p = Pc::new(|_| {});
    p.insists = Some((false, "Pods mic".into()));
    p.comes(PODS);
    p.run(120_000);
    assert!(p.count(|a| matches!(a, Act::Mic { .. })) <= 2);
}

#[test]
fn muted_means_muted() {
    let mut p = Pc::new(|_| {});
    p.cmd(SoundCmd::MuteMic(true));
    p.w.mic_muted = true;
    p.look();
    // Another microphone becomes the default. It isn't muted yet.
    p.w.ends.mics.push(end("webcam", 8));
    p.w.ends.mic = ["webcam"; 3].map(|s| Some(s.into()));
    p.w.mic_muted = false;
    p.look();
    let last = |p: &Pc| p.did.iter().rev().find_map(|(_, a)| if let Act::MuteMics { ids, on } = a { Some((ids.clone(), *on)) } else { None });
    assert_eq!(last(&p), Some((vec!["webcam".into()], true)));
    p.cmd(SoundCmd::MuteMic(false));
    assert_eq!(last(&p), Some((vec!["my mic".into(), "webcam".into()], false)), "both get their voice back");
    // Somebody unmutes in Windows: that's theirs to decide.
    let mut p = Pc::new(|_| {});
    p.cmd(SoundCmd::MuteMic(true));
    p.w.mic_muted = true;
    p.look();
    p.did.clear();
    p.w.mic_muted = false;
    p.look();
    assert_eq!(last(&p), None);
}

#[test]
fn holds_the_level_but_not_against_the_person() {
    let mut p = Pc::new(|s| s.sound.hold_mic_level = true);
    let level = |p: &mut Pc, l: f32| {
        p.w.mic_level = Some(("my mic".into(), l));
        p.look();
        p.did.iter().filter_map(|(_, a)| if let Act::MicLevel { level, .. } = a { Some(*level) } else { None }).collect::<Vec<_>>()
    };
    assert!(level(&mut p, 0.8).is_empty());
    assert_eq!(level(&mut p, 0.4), [0.8]);
    p.did.clear();
    assert!(level(&mut p, 0.8).is_empty());
    p.w.settings_open = true;
    assert!(level(&mut p, 0.6).is_empty());
    p.w.settings_open = false;
    p.look();
    assert_eq!(level(&mut p, 0.9), [0.6], "the new level is the one the person set");
    // A program that never gives up.
    p.did.clear();
    for i in 0..100 {
        level(&mut p, 0.1 + i as f32 * 0.001);
    }
    assert!(p.count(|a| matches!(a, Act::MicLevel { .. })) <= 5);
}

// ---- why the sound stopped

#[test]
fn a_short_gap_is_a_drop_out_with_a_reason() {
    let gap = |heard: Option<(Option<u8>, Option<i16>)>, away: Ms| {
        let mut p = Pc::new(|_| {}).connected();
        p.play("Pods", "firefox.exe", 7);
        if let Some((battery, signal)) = heard {
            p.cmd(SoundCmd::Heard { address: PODS, battery, signal });
        }
        p.run(20_000);
        p.told.clear();
        p.goes(PODS);
        assert_eq!(p.outputs()[0], "streaming");
        assert!(!p.muted.is_empty(), "nothing blares from the speakers");
        p.run(away);
        p.comes(PODS);
        p.run(5_000);
        assert_eq!(p.outputs(), ["Pods"; 3]);
        assert!(p.muted.is_empty());
        (p.drops(), p.b.view().drops[0].clone(), p.has(&SoundEvent::Ended { address: PODS, how: Ended::Headset }))
    };
    assert_eq!(gap(Some((Some(5), None)), 700).0, [(Why::Battery(5), Some(700))]);
    assert_eq!(gap(Some((Some(60), Some(-88))), 700).0, [(Why::WeakSignal(-88), Some(700))]);
    assert_eq!(gap(None, 700).0, [(Why::Unknown, Some(700))]);
    assert!(!gap(None, 700).2, "a gap is no goodbye");
    // Longer: told after 3 s without knowing, and the length is filled in later.
    let (told, shown, _) = gap(None, 8_000);
    assert_eq!(told, [(Why::Gone, None)]);
    assert_eq!(shown.ms, Some(8_000));
}

#[test]
fn a_drop_out_says_whose_it_is_whatever_they_are_called() {
    let mut p = Pc::new(|s| _ = s.pairs.insert(address_key(PODS), Pair { name: Some("Kasia's".into()), ..Default::default() })).connected();
    p.play("Pods", "firefox.exe", 7);
    p.goes(PODS);
    p.run(8_000);
    p.comes(PODS);
    p.run(5_000);
    let d = &p.b.view().drops[0];
    assert_eq!((d.address, d.headset.as_str(), d.ms), (PODS, "Kasia's", Some(8_000)));
}

#[test]
fn silence_or_goodbye_is_no_drop_out() {
    // Nothing was playing.
    let mut p = Pc::new(|_| {}).connected();
    p.goes(PODS);
    p.run(10_000);
    assert!(p.drops().is_empty() && p.muted.is_empty());
    // The PC slept in the middle of a song. It wakes up before or after we see that they are gone.
    for (before, away) in [(true, 4_000), (false, 4_000), (true, 700)] {
        let mut p = Pc::new(|_| {}).connected();
        p.play("Pods", "firefox.exe", 7);
        p.run(3_600_000);
        if before {
            p.cmd(SoundCmd::WakeUp);
        }
        p.goes(PODS);
        if !before {
            p.cmd(SoundCmd::WakeUp);
        }
        p.run(away);
        p.comes(PODS);
        p.run(10_000);
        assert!(p.drops().is_empty());
        assert_eq!(p.has(&SoundEvent::Ended { address: PODS, how: Ended::Windows }), away > 1_000);
    }
    // Bluetooth was switched off. Whoever did that knows why it's quiet.
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.w.bluetooth = Some(false);
    p.goes(PODS);
    p.run(10_000);
    assert!(p.drops().is_empty() && p.has(&SoundEvent::Ended { address: PODS, how: Ended::Windows }));
    // We ended it ourselves in the middle of a song.
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.cmd(SoundCmd::Disconnect(PODS));
    p.run(10_000);
    assert!(p.drops().is_empty());
}

#[test]
fn a_program_at_the_microphone_is_named() {
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.play("Pods mic", "discord.exe", 8);
    assert!(p.has(&SoundEvent::CallQuality(PODS, "discord".into())));
    assert_eq!(p.b.view().in_call_quality.as_ref().map(|c| c.2.as_str()), Some("discord"));
    // The clock stood still for 1.9 s, and the watch tells when it goes on.
    p.run(1_900);
    p.send(In::Stall { id: "Pods".into(), ms: 1_900 });
    assert_eq!(p.drops(), [(Why::Microphone("discord".into()), Some(1_900))]);
    p.run(60_000);
    p.quiet("Pods mic");
    assert!(p.has(&SoundEvent::CallQualityOver(PODS)));
    // And once more 5 s after it was closed.
    p.run(5_000);
    p.send(In::Stall { id: "Pods".into(), ms: 700 });
    assert_eq!(p.drops()[1], (Why::Microphone("discord".into()), Some(700)));
    p.run(60_000);
    p.send(In::Stall { id: "Pods".into(), ms: 400 });
    assert_eq!(p.drops()[2], (Why::Unknown, Some(400)));
    // Without a clock it's told anyway, only without its length.
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.play("Pods mic", "discord.exe", 8);
    p.run(10_000);
    assert_eq!(p.drops(), [(Why::Microphone("discord".into()), None)]);
}

#[test]
fn a_stream_for_calls_is_found_too() {
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.play("Pods", "discord.exe", 8);
    p.send(In::Link { address: PODS, call: true, up: true, by_hand: false });
    p.run(1_600);
    assert!(p.has(&SoundEvent::CallQuality(PODS, "discord".into())), "of those that play, the one that is made for calls");
    p.send(In::Link { address: PODS, call: true, up: false, by_hand: false });
    assert!(p.has(&SoundEvent::CallQualityOver(PODS)));
    // They vanish in the middle of a call, without a word about the voice. The next connection starts clean.
    for link_after in [0, 60_000] {
        p.send(In::Link { address: PODS, call: true, up: true, by_hand: false });
        p.run(1_600);
        assert!(p.b.view().in_call_quality.is_some());
        p.sound_goes(PODS, link_after);
        p.run(5_000);
        p.comes(PODS);
        p.run(5_000);
        assert_eq!(p.b.view().in_call_quality, None);
    }
    // Two that could be it: no accusation.
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.play("Pods", "game.exe", 8);
    p.send(In::Link { address: PODS, call: true, up: true, by_hand: false });
    p.run(1_600);
    assert!(p.has(&SoundEvent::CallQuality(PODS, "A program".into())));
}

/// As it was on the real AirPods: the link after 1.3 s, the program half a second later, and the link stays 5 s longer than the program.
#[test]
fn call_quality_is_told_once_with_the_right_name() {
    let voice = |p: &mut Pc, up| p.send(In::Link { address: PODS, call: true, up, by_hand: false });
    let named = |p: &Pc| p.told.iter().filter_map(|e| if let SoundEvent::CallQuality(_, n) = e { Some(n.clone()) } else { None }).collect::<Vec<_>>();
    let mut p = Pc::new(|_| {}).connected();
    // Discord only plays its sounds on them, and has nothing to do with it.
    p.play("Pods", "firefox.exe", 7);
    p.play("Pods", "discord.exe", 8);
    voice(&mut p, true);
    p.run(520);
    assert!(named(&p).is_empty() && p.b.view().in_call_quality.is_none(), "nobody can know it yet");
    p.play("Pods mic", "recorder.exe", 9);
    assert_eq!(named(&p), ["recorder"]);
    p.run(200);
    p.send(In::Stall { id: "Pods".into(), ms: 1_740 });
    p.run(6_000);
    p.quiet("Pods mic");
    p.run(700);
    p.look();
    p.run(4_500);
    assert_eq!(named(&p), ["recorder"], "it has let go, and nobody else is to blame");
    assert_eq!(p.b.view().in_call_quality.as_ref().map(|c| c.2.as_str()), Some("recorder"));
    assert!(!p.has(&SoundEvent::CallQualityOver(PODS)));
    voice(&mut p, false);
    assert!(p.has(&SoundEvent::CallQualityOver(PODS)));
    p.send(In::Stall { id: "Pods".into(), ms: 406 });
    p.run(20_000);
    assert_eq!(named(&p), ["recorder"]);
    assert!(p.drops().iter().all(|d| d.0 == Why::Microphone("recorder".into())), "{:?}", p.drops());
    assert_eq!(p.b.view().in_call_quality, None);
    // Another program takes the microphone while the link is still up. That's news.
    p.play("Pods", "firefox.exe", 7);
    voice(&mut p, true);
    p.play("Pods mic", "recorder.exe", 9);
    p.quiet("Pods mic");
    p.play("Pods mic", "teams.exe", 10);
    assert_eq!(named(&p), ["recorder", "recorder", "teams"]);
    voice(&mut p, false);
    p.quiet("Pods mic");
    p.run(10_000);
    // The gap is over before anybody can be seen at the microphone. It still gets the right reason.
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    voice(&mut p, true);
    p.run(300);
    p.send(In::Stall { id: "Pods".into(), ms: 300 });
    assert_eq!(p.drops(), [(Why::Microphone("A program".into()), Some(300))]);
}

#[test]
fn choppy_sound_is_one_entry() {
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.run(20_000);
    for _ in 0..20 {
        p.send(In::Stall { id: "Pods".into(), ms: 500 });
        p.run(1_000);
    }
    assert_eq!(p.drops().len(), 1);
    assert_eq!(p.b.view().drops.len(), 1);
    assert_eq!(p.b.view().drops[0].ms, Some(10_000));
}

#[test]
fn windows_sound_system_goes_and_comes_back() {
    for all_at_once in [false, true] {
        let mut p = Pc::new(|_| {}).connected();
        p.play("Pods", "firefox.exe", 7);
        let before = p.w.clone();
        p.w.alive = all_at_once;
        p.w.ends = Snapshot::default();
        p.w.uses.clear();
        p.look();
        p.look();
        assert!(!p.b.view().dead, "maybe it only starts again");
        p.run(3_000);
        assert_eq!(p.told.iter().filter(|e| **e == SoundEvent::SoundSystemGone).count(), 1);
        assert!(p.b.view().dead);
        assert_eq!(p.drops(), [(Why::SoundSystem, None)]);
        assert!(!p.told.iter().any(|e| matches!(e, SoundEvent::Disconnected { .. })), "it's not the headset");
        p.run(5_000);
        p.cmd(SoundCmd::Fix);
        p.did.clear();
        p.w = before;
        p.look();
        p.run(5_000);
        assert!(p.has(&SoundEvent::SoundSystemBack) && !p.b.view().dead);
        assert!(!p.told.iter().any(|e| matches!(e, SoundEvent::Connected { .. })));
        assert_eq!(p.count(|a| matches!(a, Act::Output { .. } | Act::Mic { .. } | Act::Ask { .. } | Act::Fix(_))), 0, "everything is as it was, so nothing is moved");
    }
    // It was gone already when we started.
    let mut b = Brain::new(Arc::new(Settings::default()), Kept::default());
    b.step(1, start_wall(), In::World(World::default()));
    let gone = b.step(b.wake().unwrap(), start_wall(), In::Tick);
    assert!(gone.contains(&Act::Tell(SoundEvent::SoundSystemGone)) && b.view().dead);
    let back = b.step(9_000, start_wall(), In::World(World { alive: true, ..Default::default() }));
    assert!(back.contains(&Act::Tell(SoundEvent::SoundSystemBack)) && !b.view().dead);
    // It started again within a second, or the PC woke up and needed ten: nobody has to know, and nothing is moved.
    for (woke, away) in [(false, 1_000), (true, 10_000)] {
        let mut p = Pc::new(|_| {}).connected();
        p.play("Pods", "firefox.exe", 7);
        let before = p.w.clone();
        if woke {
            p.cmd(SoundCmd::WakeUp);
        }
        p.told.clear();
        p.w.ends = Snapshot::default();
        p.look();
        p.run(away);
        p.w = before;
        p.look();
        p.run(20_000);
        assert!(p.told.iter().all(|e| *e == SoundEvent::Changed), "{:?}", p.told);
        assert_eq!(p.count(|a| matches!(a, Act::Output { .. } | Act::Mic { .. })), 0);
    }
    // The only output of a PC was a headset, and it left. That's no crash.
    let mut p = Pc::with(Settings::default(), Kept::default(), |w| {
        w.ends.outputs.clear();
        w.ends.output = Default::default();
    });
    p.comes(PODS);
    p.run(20_000);
    p.goes(PODS);
    p.run(5_000);
    assert!(!p.has(&SoundEvent::SoundSystemGone));
}

/// Windows' sound system starts again. `back` changes how the world looks afterwards.
fn restarts(p: &mut Pc, back: impl FnOnce(&mut World)) {
    let mut after = p.w.clone();
    p.w.alive = false;
    p.w.ends = Snapshot::default();
    p.w.uses.clear();
    p.look();
    p.run(1_500);
    after.uses.clear();
    back(&mut after);
    p.w = after;
    p.look();
}

#[test]
fn after_a_restart_of_the_sound_system_whoever_is_missing_has_left() {
    // The speakers are there again, they aren't yet. The music would be in the room.
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "spotify.exe", 7);
    restarts(&mut p, |w| {
        w.ends.outputs.retain(|e| e.id != "Pods");
        w.ends.mics.retain(|e| e.id != "Pods mic");
        w.ends.output = ["streaming"; 3].map(|s| Some(s.into()));
        w.ends.mic = ["my mic"; 3].map(|s| Some(s.into()));
    });
    assert!(p.has(&SoundEvent::Disconnected { address: PODS, asked: false }));
    assert!(!p.muted.is_empty());
    p.run(600);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    // Two seconds later they are back, and everything is as before.
    p.run(1_400);
    p.comes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: true }));
    assert_eq!(p.drops(), [(Why::SoundSystem, Some(2_000))]);
    // They stay away.
    p.goes(PODS);
    p.run(60_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"], "the old output is still known");
}

#[test]
fn connect_and_disconnect_while_the_sound_system_is_gone() {
    // Connected all along, and the person had moved the sound to the monitor. The click means: bring it over.
    for answers in [None, Some(3_000)] {
        let mut p = Pc::new(|_| {}).connected();
        p.set(true, "monitor", [true; 3]);
        p.run(30_000);
        p.told.clear();
        p.answers_after = answers;
        let after = p.w.clone();
        (p.w.alive, p.w.ends) = (false, Snapshot::default());
        p.look();
        p.run(700);
        p.cmd(SoundCmd::Connect(PODS));
        p.run(800);
        p.w = after;
        p.look();
        p.run(100);
        assert_eq!(p.outputs(), ["Pods"; 3], "at once");
        p.run(40_000);
        assert_eq!(p.outputs(), ["Pods"; 3]);
        assert!(p.b.view().busy.is_none() && p.muted.is_empty());
        assert!(!p.told.iter().any(|e| matches!(e, SoundEvent::ConnectFailed(..) | SoundEvent::Disconnected { .. })), "{:?}", p.told);
    }
    // And the other way round.
    let mut p = Pc::new(|_| {}).connected();
    let after = p.w.clone();
    (p.w.alive, p.w.ends) = (false, Snapshot::default());
    p.look();
    p.run(700);
    p.cmd(SoundCmd::Disconnect(PODS));
    assert_eq!(p.asked().last().map(|a| a.1), Some(Want::Disconnect));
    p.w = after;
    p.look();
    p.run(20_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    assert!(!p.b.view().headsets[0].connected && p.b.view().busy.is_none() && p.muted.is_empty());
}

#[test]
fn a_restart_of_the_sound_system_in_the_middle_of_connecting() {
    for windows_moved_it in [false, true] {
        let mut p = Pc::new(|_| {});
        (p.moves_output, p.answers_after) = (false, None);
        p.cmd(SoundCmd::Connect(PODS));
        p.run(2_000);
        restarts(&mut p, |w| {
            w.headsets[0].connected = true;
            w.ends.outputs.insert(0, end("Pods", 0xA));
            if windows_moved_it {
                w.ends.output = ["Pods"; 3].map(|s| Some(s.into()));
            }
        });
        p.run(40_000);
        assert_eq!(p.outputs(), ["Pods"; 3]);
        assert!(p.has(&SoundEvent::Connected { address: PODS, asked: true }));
        assert!(!p.told.iter().any(|e| matches!(e, SoundEvent::ConnectFailed(..))));
        assert!(p.muted.is_empty() && p.b.view().busy.is_none());
        p.goes(PODS);
        p.run(10_000);
        assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
    }
}

// ---- Fix sound

#[test]
fn fix_sound_runs_alone_and_quietly() {
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.told.clear();
    p.cmd(SoundCmd::Fix);
    p.cmd(SoundCmd::Fix);
    p.cmd(SoundCmd::Connect(MAX));
    p.cmd(SoundCmd::Disconnect(PODS));
    let plans: Vec<_> = p.did.iter().filter_map(|a| if let Act::Fix(f) = &a.1 { Some(f.clone()) } else { None }).collect();
    assert_eq!(plans, [FixPlan { headset: Some((PODS, 0xA)), output: "Pods".into(), detour: Some("speakers".into()), in_call: None, calls_wanted: true, again: false }]);
    assert!(p.asked().is_empty());
    p.send(In::FixStep(4));
    assert_eq!(p.b.view().busy, Some(Busy::Fixing { step: 4 }));
    // The strongest way takes them off and on. Nobody needs to hear about that, only the players have to know before.
    p.run(1_000);
    p.goes(PODS);
    p.run(3_000);
    p.comes(PODS);
    p.run(2_000);
    p.send(In::FixDone { step: 4, ok: true });
    p.run(20_000);
    assert_eq!(p.told.iter().filter(|e| !matches!(e, SoundEvent::Changed)).collect::<Vec<_>>(), [&SoundEvent::SentAway(PODS), &SoundEvent::Fixed { step: 4, ok: true }]);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    assert_eq!(p.mics(), ["my mic"; 3], "Windows took it once more, we put it back once more");
    // Pressed again soon after: the gentle ways are skipped.
    p.cmd(SoundCmd::Fix);
    assert!(p.did.iter().any(|a| matches!(&a.1, Act::Fix(f) if f.again)));
    // Afterwards everything works as before, and the old output is still known.
    p.send(In::FixDone { step: 4, ok: true });
    p.run(20_000);
    p.goes(PODS);
    p.run(5_000);
    assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
}

fn news(p: &Pc) -> Vec<&SoundEvent> {
    p.told.iter().filter(|e| !matches!(e, SoundEvent::Changed | SoundEvent::OutputChanged { .. })).collect()
}

#[test]
fn fix_sound_is_never_heard_in_the_room() {
    for (away, back) in [(3_000, true), (20_000, true), (22_000, false)] {
        let mut p = Pc::new(|s| s.sound.hush_speakers = false).connected();
        p.play("Pods", "spotify.exe", 7);
        p.told.clear();
        p.cmd(SoundCmd::Fix);
        p.run(5_000);
        assert!(p.muted.is_empty() && news(&p).is_empty());
        p.send(In::FixStep(4));
        assert_eq!(news(&p), [&SoundEvent::SentAway(PODS)], "a second before they go, so that players can pause");
        assert!(p.muted.contains("speakers"));
        p.run(1_000);
        p.goes(PODS);
        assert!(p.muted.contains(p.outputs()[0]), "also where Windows has thrown it: {:?}", p.muted);
        p.run(100);
        assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
        p.run(away);
        assert!(p.muted.contains("speakers"), "all the time");
        if back {
            p.comes(PODS);
            p.run(1_500);
            p.send(In::FixDone { step: 4, ok: true });
            p.run(5_000);
            assert_eq!(p.outputs(), ["Pods"; 3]);
            assert_eq!(news(&p), [&SoundEvent::SentAway(PODS), &SoundEvent::Fixed { step: 4, ok: true }]);
        } else {
            p.send(In::FixDone { step: 4, ok: false });
            assert!(!p.muted.is_empty(), "a moment longer, until everybody has heard it");
            p.run(5_000);
            assert_eq!(p.outputs(), ["speakers", "speakers", "monitor"]);
            assert_eq!(news(&p), [&SoundEvent::SentAway(PODS), &SoundEvent::Disconnected { address: PODS, asked: true }, &SoundEvent::Ended { address: PODS, how: Ended::Us }, &SoundEvent::Fixed { step: 4, ok: false }]);
        }
        assert!(p.muted.is_empty() && p.b.view().busy.is_none());
        p.run(120_000);
        assert_eq!(p.b.wake(), None);
    }
}

#[test]
fn a_detour_of_fix_sound_leaves_no_traces() {
    // `comes`: so long after the detour has begun, or before.
    let detour = |p: &mut Pc, comes: Option<i64>| {
        p.cmd(SoundCmd::Fix);
        p.run(1_000);
        if comes.is_some_and(|c| c < 0) {
            p.comes(PODS);
        }
        p.run(600);
        assert_eq!(p.b.detour(), None);
        p.send(In::FixStep(3));
        assert_eq!(p.b.detour(), Some("monitor"), "whoever looks knows that this one is silent because of us");
        // As `hands` does it.
        let there = crate::fix::still_on("speakers", [true; 3], &p.w.ends.output);
        p.set(true, "monitor", there);
        p.run(400);
        if comes.is_some_and(|c| c >= 0) {
            p.comes(PODS);
        }
        p.run(400);
        let still = crate::fix::still_on("monitor", [true; 3], &p.w.ends.output);
        p.set(true, "speakers", still);
        p.run(2_000);
        p.send(In::FixDone { step: 3, ok: true });
        assert_eq!(p.b.detour(), None);
        p.run(60_000);
    };
    // Nobody has picked the monitor.
    let mut p = Pc::new(|_| {});
    p.set(true, "speakers", [true; 3]);
    p.run(60_000);
    detour(&mut p, None);
    p.comes(PODS);
    p.run(60_000);
    p.goes(PODS);
    p.run(10_000);
    assert_eq!(p.outputs(), ["speakers"; 3]);
    // Headphones come shortly before it, or in the middle. It doesn't take the sound off them, neither on the way there nor back.
    for (comes, windows_moves_it) in [(-600, false), (-600, true), (400, false), (400, true)] {
        let mut p = Pc::new(|_| {});
        p.moves_output = windows_moves_it;
        p.set(true, "speakers", [true; 3]);
        p.run(60_000);
        detour(&mut p, Some(comes));
        assert_eq!(p.outputs(), ["Pods"; 3], "{comes} ms");
        p.goes(PODS);
        p.run(10_000);
        assert_eq!(p.outputs(), ["speakers"; 3]);
    }
}

#[test]
fn picked_by_hand_while_fix_sound_has_sent_them_away() {
    let mut p = Pc::new(|_| {}).connected();
    p.moves_output = false;
    p.cmd(SoundCmd::Fix);
    p.send(In::FixStep(4));
    p.run(1_000);
    p.goes(PODS);
    p.run(6_000);
    // Hears nothing for a while, and takes the monitor.
    p.set(true, "monitor", [true; 3]);
    p.run(5_000);
    p.comes(PODS);
    p.run(1_000);
    p.send(In::FixDone { step: 4, ok: true });
    p.run(10_000);
    assert_eq!(p.outputs(), ["monitor"; 3]);
    assert!(p.muted.is_empty());
}

#[test]
fn they_leave_by_themselves_while_fix_sound_works() {
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "spotify.exe", 7);
    p.told.clear();
    p.cmd(SoundCmd::Fix);
    p.run(1_000);
    p.goes(PODS);
    assert!(p.has(&SoundEvent::Disconnected { address: PODS, asked: false }), "at once, not after half a minute");
    assert!(!p.muted.is_empty());
    p.run(3_000);
    p.send(In::FixStep(4));
    assert!(!p.has(&SoundEvent::SentAway(PODS)), "there is nobody to send away");
    // It brings them back.
    p.run(5_000);
    p.comes(PODS);
    assert!(p.has(&SoundEvent::Connected { address: PODS, asked: true }));
    p.run(2_000);
    p.send(In::FixDone { step: 4, ok: true });
    p.run(20_000);
    assert_eq!(p.outputs(), ["Pods"; 3]);
    assert!(p.muted.is_empty());
}

#[test]
fn fix_sound_helps_headphones_that_have_no_sound() {
    for known in [false, true] {
        let mut p = Pc::new(|_| {});
        if known {
            p = p.connected();
            p.goes(PODS);
            p.run(60_000);
        }
        p.answers_after = None;
        p.cmd(SoundCmd::Connect(PODS));
        p.run(2_000);
        p.send(In::Link { address: PODS, call: false, up: true, by_hand: false });
        p.w.headsets[0].connected = true;
        p.look();
        p.run(20_000);
        assert!(p.has(&SoundEvent::ConnectFailed(PODS, no_sound().into())), "this sentence says: try Fix sound");
        p.told.clear();
        p.cmd(SoundCmd::Fix);
        let plan = p.did.iter().rev().find_map(|a| if let Act::Fix(f) = &a.1 { Some(f.clone()) } else { None }).unwrap();
        assert_eq!((plan.headset, plan.output.as_str()), (Some((PODS, 0xA)), if known { "Pods" } else { "" }));
        // It works. The sound goes there, as after every Connect.
        p.moves_output = false;
        p.run(2_000);
        p.comes(PODS);
        p.run(2_000);
        p.send(In::FixDone { step: 1, ok: true });
        p.run(5_000);
        assert_eq!(p.outputs(), ["Pods"; 3]);
        assert_eq!(news(&p), [&SoundEvent::Connected { address: PODS, asked: true }, &SoundEvent::Fixed { step: 1, ok: true }]);
        assert!(p.muted.is_empty());
    }
}

#[test]
fn fix_sound_does_not_bring_back_whoever_was_sent_away() {
    // The sound is gone, and the link lives on for two more seconds. That isn't "connected without sound".
    let mut p = Pc::new(|_| {}).connected();
    p.cmd(SoundCmd::Disconnect(PODS));
    p.run(1_000);
    assert!(p.w.headsets[0].connected);
    p.cmd(SoundCmd::Fix);
    assert!(p.did.iter().any(|a| matches!(&a.1, Act::Fix(f) if f.headset.is_none() && f.output == "speakers")));
}

#[test]
fn fix_sound_always_answers() {
    // Windows' sound system is gone, and the page about it has this button.
    let mut p = Pc::new(|_| {}).connected();
    p.w.alive = false;
    p.w.ends = Snapshot::default();
    p.look();
    p.run(5_000);
    p.told.clear();
    p.cmd(SoundCmd::Fix);
    assert_eq!(news(&p), [&SoundEvent::Fixed { step: 4, ok: false }]);
    // Something hangs in the middle of it, while they are away.
    let mut p = Pc::new(|_| {}).connected();
    p.told.clear();
    p.cmd(SoundCmd::Fix);
    p.send(In::FixStep(4));
    p.run(1_000);
    p.goes(PODS);
    p.run(50_000);
    assert!(p.muted.is_empty(), "speakers don't stay silent for that");
    p.run(50_000);
    assert_eq!(news(&p).last(), Some(&&SoundEvent::Fixed { step: 4, ok: false }));
    assert!(p.has(&SoundEvent::Disconnected { address: PODS, asked: true }) && p.b.view().busy.is_none());
    p.send(In::FixDone { step: 4, ok: true });
    assert_eq!(p.told.iter().filter(|e| matches!(e, SoundEvent::Fixed { .. })).count(), 1, "too late");
}

#[test]
fn way_two_of_fix_sound_is_not_undone() {
    let mut p = Pc::new(|_| {}).connected();
    p.play("Pods", "firefox.exe", 7);
    p.play("Pods mic", "discord.exe", 8);
    p.run(30_000);
    p.did.clear();
    p.cmd(SoundCmd::Fix);
    p.send(In::FixStep(2));
    p.w.uses.retain(|u| u.end != "Pods mic");
    p.w.ends.mics.retain(|m| m.id != "Pods mic");
    p.look();
    p.run(3_000);
    p.send(In::FixDone { step: 2, ok: true });
    for _ in 0..20 {
        p.run(1_000);
        p.look();
    }
    assert!(p.asked().is_empty(), "the call link was the trouble, so it isn't asked for again");
}

#[test]
fn fix_sound_without_a_headset() {
    let mut p = Pc::new(|_| {});
    p.cmd(SoundCmd::Fix);
    assert!(p.did.iter().any(|a| matches!(&a.1, Act::Fix(f) if f.headset.is_none() && f.output == "speakers" && f.detour.as_deref() == Some("monitor"))));
    let mut p = Pc::with(Settings::default(), Kept::default(), |w| {
        w.ends.outputs.clear();
        w.ends.output = Default::default();
    });
    p.cmd(SoundCmd::Fix);
    assert!(p.has(&SoundEvent::Fixed { step: 4, ok: false }));
}

// ---- call mode

#[test]
fn call_mode_off_stays_off() {
    let modes = |p: &Pc| p.did.iter().filter_map(|(t, a)| if let Act::CallMode { on, .. } = a { Some((*t, *on)) } else { None }).collect::<Vec<_>>();
    let mut s = Settings::default();
    s.sound.call_mode = CallMode::Off;
    let mut p = Pc::with(s, Kept::default(), |w| w.headsets.truncate(1));
    // It was still on when the app started: off, and that's all.
    assert_eq!(modes(&p), [(1_000, false)]);
    p.send(In::CallModeDone { address: PODS, on: false, result: Ok(()) });
    p.w.headsets[0].call_mode = Some(false);
    p.look();
    p.run(60_000);
    assert_eq!(modes(&p).len(), 1);
    assert_eq!(p.b.kept.calls_off, [address_key(PODS)]);
    // Connecting switched it on again. Not within the first 10 s, or they stay silent.
    p.did.clear();
    p.comes(PODS);
    p.w.headsets[0].call_mode = Some(true);
    p.look();
    p.run(9_900);
    assert!(modes(&p).is_empty());
    // And not while somebody speaks.
    p.play("Pods mic", "discord.exe", 8);
    p.run(60_000);
    assert!(modes(&p).is_empty());
    p.quiet("Pods mic");
    assert_eq!(modes(&p).len(), 1);
    // An answer that never comes doesn't stop everything for good.
    p.did.clear();
    p.run(100_000);
    p.look();
    assert!(modes(&p).is_empty());
    p.run(30_000);
    p.look();
    assert_eq!(modes(&p).len(), 1);
}

/// What the person was told about the microphone in the headphones: is it on?
fn refusals(p: &Pc) -> Vec<bool> {
    p.told.iter().filter_map(|e| if let SoundEvent::CallModeRefused { on, .. } = e { Some(*on) } else { None }).collect()
}
fn set_call_mode(p: &mut Pc, to: CallMode) {
    let mut s = Settings::default();
    s.sound.call_mode = to;
    p.cmd(SoundCmd::Settings(s.into()));
}

#[test]
fn windows_wants_an_administrator_for_call_mode() {
    let asked = |p: &Pc| p.count(|a| matches!(a, Act::CallMode { .. }));
    let mut p = Pc::new(|_| {}).connected();
    p.run(60_000);
    for n in 1..=3 {
        set_call_mode(&mut p, CallMode::Off);
        assert_eq!((asked(&p), refusals(&p).len()), (n, n - 1));
        p.send(In::CallModeDone { address: PODS, on: false, result: Err(5) });
        // Said once, and the other pair isn't even tried.
        assert_eq!(refusals(&p), vec![true; n]);
        assert_eq!(asked(&p), n);
        // The app puts the switch back. Other settings change, too, and time goes by.
        for _ in 0..5 {
            set_call_mode(&mut p, CallMode::Normal);
            p.run(700_000);
            p.look();
        }
        assert_eq!((asked(&p), refusals(&p).len()), (n, n), "whoever clicks again gets an answer again, and nobody else");
    }
    // An app that doesn't put it back isn't told all the time either.
    set_call_mode(&mut p, CallMode::Off);
    p.send(In::CallModeDone { address: PODS, on: false, result: Err(5) });
    p.goes(PODS);
    p.run(60_000);
    p.comes(PODS);
    p.run(3_600_000);
    assert_eq!((asked(&p), refusals(&p).len()), (4, 4));
}

#[test]
fn windows_may_only_be_busy() {
    let asked = |p: &Pc| p.count(|a| matches!(a, Act::CallMode { .. }));
    let off = || {
        let mut s = Settings::default();
        s.sound.call_mode = CallMode::Off;
        let mut p = Pc::with(s, Kept::default(), |w| w.headsets.truncate(1));
        p.send(In::CallModeDone { address: PODS, on: false, result: Err(1167) });
        p
    };
    // They are in their case, and Windows can't do it now. That's no reason for a message, and connecting is a new chance.
    let mut p = off();
    p.run(500_000);
    assert_eq!((asked(&p), refusals(&p).len()), (1, 0));
    p.comes(PODS);
    p.run(11_000);
    assert_eq!(asked(&p), 2);
    // Connected, and it fails: once more, half a minute later.
    p.send(In::CallModeDone { address: PODS, on: false, result: Err(87) });
    p.run(29_000);
    assert_eq!((asked(&p), refusals(&p).len()), (2, 0));
    p.run(2_000);
    assert_eq!(asked(&p), 3);
    // Then it works, or the person hears about it.
    p.send(In::CallModeDone { address: PODS, on: false, result: Err(87) });
    assert_eq!(refusals(&p), [true]);
    p.run(3_600_000);
    assert_eq!((asked(&p), refusals(&p).len()), (3, 1));
    // Never connected: tried again now and then, and nobody hears about it.
    let mut p = off();
    for _ in 0..10 {
        p.run(700_000);
        p.look();
        p.send(In::CallModeDone { address: PODS, on: false, result: Err(1167) });
    }
    assert!(asked(&p) > 5 && refusals(&p).is_empty());
    // The test mode says once what it would do.
    let mut p = off();
    p.comes(PODS);
    p.run(11_000);
    p.send(In::CallModeDone { address: PODS, on: false, result: Err(0) });
    p.run(3_600_000);
    assert_eq!((asked(&p), refusals(&p).len()), (2, 0));
}

#[test]
fn the_switch_for_call_mode_does_not_go_back_and_forth() {
    // One pair is off because of us, the other one is new. Suddenly Windows refuses everything.
    let kept = Kept { calls_off: vec![address_key(PODS)], ..Default::default() };
    let mut s = Settings::default();
    s.sound.call_mode = CallMode::Off;
    let mut p = Pc::with(s, kept, |w| w.headsets[0].call_mode = Some(false));
    let mut answered = 0;
    for _ in 0..20 {
        let asked: Vec<(u64, bool)> = p.did.iter().filter_map(|a| if let Act::CallMode { address, on } = a.1 { Some((address, on)) } else { None }).collect();
        for (address, on) in asked.into_iter().skip(answered) {
            answered += 1;
            p.send(In::CallModeDone { address, on, result: Err(5) });
            // As the app does it.
            let on = *refusals(&p).last().unwrap();
            set_call_mode(&mut p, if on { CallMode::Normal } else { CallMode::Off });
        }
        p.run(60_000);
    }
    assert_eq!((refusals(&p), answered), (vec![true, false], 2));
}

#[test]
fn call_mode_waits_while_somebody_connects() {
    let mut s = Settings::default();
    s.sound.call_mode = CallMode::Off;
    let mut p = Pc::with(s, Kept::default(), |w| {
        w.headsets.truncate(1);
        w.headsets[0].call_mode = Some(false);
    });
    p.run(60_000);
    let from = p.now;
    // Clicked in Windows' own settings. Windows switches call mode on again with the first link, as it does.
    p.send(In::Link { address: PODS, call: false, up: true, by_hand: true });
    (p.w.headsets[0].connected, p.w.headsets[0].call_mode) = (true, Some(true));
    p.look();
    p.run(1_500);
    p.calls_half = false;
    p.w.ends.outputs.insert(0, end("Pods", 0xA));
    p.look();
    p.run(30_000);
    let when: Vec<Ms> = p.did.iter().filter(|a| matches!(a.1, Act::CallMode { on: false, .. })).map(|a| a.0 - from).collect();
    assert_eq!(when, [11_500], "10 s after the sound, not in the middle");
    // The link came, and the sound never did. Then it doesn't wait for good.
    let mut s = Settings::default();
    s.sound.call_mode = CallMode::Off;
    let mut p = Pc::with(s, Kept::default(), |w| {
        w.headsets.truncate(1);
        w.headsets[0].call_mode = Some(false);
    });
    p.send(In::Link { address: PODS, call: false, up: true, by_hand: false });
    (p.w.headsets[0].connected, p.w.headsets[0].call_mode) = (true, Some(true));
    p.look();
    p.run(60_000);
    assert_eq!(p.count(|a| matches!(a, Act::CallMode { on: false, .. })), 1);
}

#[test]
fn call_mode_comes_back_when_the_setting_does() {
    let kept = Kept { calls_off: vec![address_key(PODS)], ..Default::default() };
    let mut p = Pc::with(Settings::default(), kept, |w| {
        w.headsets[0].call_mode = Some(false);
        w.headsets[1].call_mode = Some(false);
    });
    let on: Vec<_> = p.did.iter().filter(|a| matches!(a.1, Act::CallMode { on: true, .. })).collect();
    assert!(matches!(on[..], [(_, Act::CallMode { address: PODS, .. })]), "only what we switched off ourselves");
    p.send(In::CallModeDone { address: PODS, on: true, result: Ok(()) });
    assert!(p.b.kept.calls_off.is_empty());
}

#[test]
fn call_mode_only_during_calls() {
    let mut p = Pc::with(
        {
            let mut s = Settings::default();
            s.sound.call_mode = CallMode::OnlyInCalls;
            s
        },
        Kept::default(),
        |w| {
            w.headsets.truncate(1);
            w.headsets[0].call_mode = Some(false);
        },
    );
    let modes = |p: &Pc| p.did.iter().filter_map(|(_, a)| if let Act::CallMode { on, .. } = a { Some(*on) } else { None }).collect::<Vec<_>>();
    let done = |p: &mut Pc, on| {
        p.send(In::CallModeDone { address: PODS, on, result: Ok(()) });
        p.w.headsets[0].call_mode = Some(on);
        p.look();
    };
    // A recorder isn't a call.
    p.play("my mic", "recorder.exe", 3);
    assert!(modes(&p).is_empty());
    p.play("my mic", "discord.exe", 4);
    assert_eq!(modes(&p), [true]);
    done(&mut p, true);
    p.run(600_000);
    assert_eq!(modes(&p), [true], "the call goes on");
    p.quiet("my mic");
    p.run(20_000);
    assert_eq!(modes(&p), [true], "maybe they call back");
    p.run(15_000);
    assert_eq!(modes(&p), [true, false]);
}

// ---- the rest

#[test]
fn a_program_gets_its_own_output_once() {
    let mut p = Pc::new(|s| {
        s.programs.insert(ProgramKey("game.exe".into()), ProgramSettings { output: Some("monitor".into()), ..Default::default() });
        s.programs.insert(ProgramKey("lost.exe".into()), ProgramSettings { output: Some("unplugged".into()), ..Default::default() });
    });
    p.play("speakers", "game.exe", 5);
    p.play("speakers", "lost.exe", 6);
    p.play("speakers", "other.exe", 7);
    p.look();
    p.run(60_000);
    assert_eq!(p.count(|a| matches!(a, Act::ProgramOutput { .. })), 1, "it may refuse, and then it's left alone");
    p.play("speakers", "game.exe", 99);
    assert_eq!(p.count(|a| matches!(a, Act::ProgramOutput { .. })), 2, "started again, maybe from a new folder");
}

#[test]
fn an_output_that_a_program_got_from_us_is_taken_back() {
    let discord = ProgramKey("discord.exe".into());
    let back = |p: &Pc| p.did.iter().filter_map(|a| if let Act::TakeBack { key, ids } = &a.1 { Some(format!("{} {}", key.0, ids.join(" "))) } else { None }).collect::<Vec<_>>();
    let mut p = Pc::new(|s| {
        for (k, output) in [("discord.exe", Some("monitor")), ("spotify.exe", Some("streaming")), ("game.exe", None)] {
            s.programs.insert(ProgramKey(k.into()), base::settings::Program { output: output.map(String::from), exempt: true, ..Default::default() });
        }
    });
    p.play("speakers", "discord.exe", 7);
    p.cmd(SoundCmd::ProgramOutput(discord.clone(), Some("streaming".into())));
    p.quiet("speakers");
    // It's closed, and everything is reset. Windows gives it the last output again at its next start, so that's not the end of it.
    p.cmd(SoundCmd::Settings(Settings::default().into()));
    let all = ["discord.exe monitor streaming", "spotify.exe streaming"];
    assert_eq!(back(&p), all, "also what was given before this start");
    p.run(60_000);
    p.play("my mic", "obs.exe", 3);
    p.play("speakers", "game.exe", 4);
    assert_eq!(back(&p).len(), 2, "programs that never had one");
    p.play("streaming", "discord.exe", 9);
    assert_eq!(back(&p), [all[0], all[1], all[0]]);
    // Whatever somebody picks for it in Windows' own mixer from now on is theirs.
    p.quiet("streaming");
    p.play("monitor", "discord.exe", 10);
    p.cmd(SoundCmd::Settings(Settings::default().into()));
    assert_eq!(back(&p).len(), 3);
    assert_eq!(p.b.kept.given.len(), 1, "only spotify.exe hasn't run yet");
    // "As Windows decides", clicked while it's closed.
    p.quiet("monitor");
    p.cmd(SoundCmd::ProgramOutput(discord.clone(), Some("monitor".into())));
    p.cmd(SoundCmd::ProgramOutput(discord.clone(), None));
    assert!(p.b.kept.given.contains_key(&discord));
    p.play("monitor", "discord.exe", 11);
    assert_eq!(back(&p).last().unwrap(), "discord.exe monitor");
    p.play("speakers", "spotify.exe", 12);
    assert!(p.b.kept.given.is_empty());
}

#[test]
fn the_next_output_is_one_that_can_be_heard() {
    let all = [end("a", 1), End { made_up: true, ..end("cable", 2) }, end("b", 3), End { hands_free: true, ..end("calls only", 4) }];
    assert_eq!(next_output(&all, Some("a")).as_deref(), Some("b"));
    assert_eq!(next_output(&all, Some("b")).as_deref(), Some("a"));
    assert_eq!(next_output(&all, Some("cable")).as_deref(), Some("b"));
    assert_eq!(next_output(&all, None).as_deref(), Some("a"));
    assert_eq!(next_output(&all[..1], Some("a")), None);
    assert_eq!(next_output(&[], None), None);
}

#[test]
fn a_pair_that_is_to_be_ignored_is_left_alone() {
    let mut p = Pc::new(|s| {
        s.pairs.insert(address_key(PODS), Pair { ignore: true, ..Default::default() });
        s.sound.call_mode = CallMode::Off;
    });
    p.w.headsets.truncate(1);
    p.did.clear();
    p.calls_half = false;
    p.comes(PODS);
    p.run(30_000);
    p.play("Pods", "firefox.exe", 7);
    p.send(In::Link { address: PODS, call: true, up: true, by_hand: false });
    p.run(10_000);
    assert_eq!(p.count(|a| matches!(a, Act::Output { .. } | Act::Mic { .. } | Act::CallMode { .. } | Act::Ask { .. })), 0);
    assert!(p.b.view().headsets.is_empty() && p.b.view().in_call_quality.is_none());
}

#[test]
fn at_rest_nothing_wakes_it() {
    let mut p = Pc::new(|_| {}).connected();
    assert_eq!(p.b.wake(), None, "connected and quiet");
    p.goes(PODS);
    p.run(120_000);
    assert_eq!(p.b.wake(), None, "and gone");
    p.play("speakers", "firefox.exe", 7);
    p.run(120_000);
    assert_eq!(p.b.wake(), None);
}

/// Everything in any order, thousands of times: nothing may stay muted, nothing may hang, and it has to come to rest.
#[test]
fn survives_whatever_happens() {
    let mut seed = 42u64;
    let mut dice = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for round in 0..400 {
        let mut p = Pc::new(|s| {
            s.sound.call_mode = [CallMode::Normal, CallMode::Off, CallMode::OnlyInCalls][round % 3];
            s.sound.hold_mic_level = round % 2 == 0;
        });
        for _ in 0..60 {
            let who = if dice(3) == 0 { MAX } else { PODS };
            match dice(22) {
                0 | 1 => p.cmd(SoundCmd::Connect(who)),
                2 | 3 => p.cmd(SoundCmd::Disconnect(who)),
                4 => p.comes(who),
                5 => p.goes(who),
                6 => p.sound_goes(who, 1 + dice(3_000)),
                7 => p.set(true, ["speakers", "monitor", "streaming"][dice(3) as usize], [true; 3]),
                8 => p.set(false, "my mic", [true; 3]),
                9 => {
                    let on = p.w.ends.output[0].clone().unwrap_or("speakers".into());
                    p.play(&on, "firefox.exe", 7);
                }
                10 => p.quiet("speakers"),
                11 if !p.w.ends.mics.is_empty() => p.play("Pods mic", "discord.exe", 8),
                12 => p.quiet("Pods mic"),
                13 => p.answers_after = [None, Some(300), Some(4_000), Some(13_000)][dice(4) as usize],
                14 => p.moves_output = dice(2) == 0,
                15 => p.cmd(SoundCmd::Fix),
                16 => p.send(if dice(2) == 0 { In::FixStep(1 + dice(4) as u8) } else { In::FixDone { step: 2, ok: dice(2) == 0 } }),
                17 => p.send(In::Stall { id: "Pods".into(), ms: 300 }),
                18 => p.send(In::Link { address: who, call: dice(2) == 0, up: dice(2) == 0, by_hand: false }),
                19 => p.cmd(SoundCmd::NextOutput),
                20 => p.send(In::CallModeDone { address: who, on: dice(2) == 0, result: [Ok(()), Err(5), Err(87)][dice(3) as usize] }),
                _ => {
                    p.w.bluetooth = Some(dice(4) != 0);
                    p.look();
                }
            }
            p.run(dice(3_000));
        }
        p.answers_after = None;
        p.send(In::FixDone { step: 4, ok: false });
        p.send(In::CallModeDone { address: PODS, on: false, result: Ok(()) });
        p.w.uses.clear();
        p.look();
        p.run(200_000);
        assert!(p.muted.is_empty(), "round {round}: still muted");
        assert_eq!(p.b.view().busy, None, "round {round}: still busy");
        assert_eq!(p.b.wake(), None, "round {round}: still awake");
        assert!(p.did.len() < 2_000, "round {round}: {} things done", p.did.len());
    }
}
