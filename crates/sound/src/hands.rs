//! Carries out what the brain decided. This is the only place that changes anything on this PC, and the only one that asks the test
//! switch: without `--lab-real sound` it only says what it would do.
use crate::{
    brain::{Act, FixPlan, In, Ms, Roles, broken},
    clock, ends, fix,
    hear::Note,
    keep::{Keeper, OURS},
    nodes::{self, Half, Want},
    policy, radio,
};
use base::{Event, Tell, log::mask, loud::ProgramKey, say, sound::*, win};
use windows::Win32::Media::Audio::eRender;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

pub struct Hands {
    real: bool,
    tx: Sender<Note>,
    tell: Tell,
    pub keeper: Arc<Keeper>,
    watch: Option<clock::Watch>,
    fixing: Option<JoinHandle<()>>,
    closing: Arc<AtomicBool>,
}

/// Runs something that can take a while next to everything else.
pub fn aside(f: impl FnOnce() + Send + 'static) -> Option<JoinHandle<()>> {
    let run = move || {
        win::com();
        f()
    };
    std::thread::Builder::new().name("sound-aside".into()).spawn(run).map_err(|e| say!("sound", "no thread: {e}")).ok()
}

impl Hands {
    pub fn new(real: bool, tx: Sender<Note>, tell: Tell, keeper: Arc<Keeper>) -> Hands {
        Hands { real, tx, tell, keeper, watch: None, fixing: None, closing: Default::default() }
    }

    pub fn does(&mut self, act: Act, view: &SoundView) {
        if let Act::Tell(e) = act {
            return (self.tell)(Event::Sound(e));
        }
        if let Act::Keep(k) = act {
            return self.keeper.keep(k);
        }
        if !self.real {
            return self.only_say(act, view);
        }
        match act {
            Act::Tell(_) | Act::Keep(_) => {}
            Act::Output { id, roles } | Act::Mic { id, roles } => set_defaults(&id, roles),
            Act::Hush(ids) => self.keeper.hush(&ids),
            Act::Unhush => _ = self.keeper.unhush(),
            Act::Ask { address, container, want, halves } => {
                aside(move || {
                    let t = Instant::now();
                    let said = nodes::ask(container, want, &halves);
                    let said: Vec<String> = said.iter().map(|(h, r)| format!("{h:?} {}", r.as_ref().map_or_else(|e| format!("{:08x}", e.code().0), |_| "ok".into()))).collect();
                    say!("sound", "{want:?} {}: {} after {} ms", mask(address), if said.is_empty() { "nobody to ask".into() } else { said.join(", ") }, t.elapsed().as_millis());
                });
            }
            Act::Cut(address) => {
                aside(move || say!("sound", "cut the link to {}: {:?}", mask(address), nodes::cut(address).map_err(|e| e.code())));
            }
            Act::Failed { address, ago, text } => {
                let tell = self.tell.clone();
                aside(move || {
                    let text = if radio::refused(address, ago + 1_000) { broken() } else { text };
                    say!("sound", "{} didn't connect: {text}", mask(address));
                    tell(Event::Sound(SoundEvent::ConnectFailed(address, text.into())));
                });
            }
            Act::CallMode { address, on } => {
                let tx = self.tx.clone();
                aside(move || {
                    let t = Instant::now();
                    let mut result = nodes::set_call_mode(address, on);
                    // Windows also calls it an error when it's already so.
                    if result.is_err() && nodes::call_mode(address) == Some(on) {
                        result = Ok(());
                    }
                    say!("sound", "call mode of {} {}: {result:?} after {} ms", mask(address), if on { "on" } else { "off" }, t.elapsed().as_millis());
                    let _ = tx.send(Note::Brain(In::CallModeDone { address, on, result }));
                    let _ = tx.send(Note::Nodes);
                });
            }
            Act::Radio(on) => {
                aside(move || say!("sound", "Bluetooth {}: {:?}", if on { "on" } else { "off" }, radio::switch(on).map_err(|e| e.code())));
            }
            Act::MuteMics { ids, on } => {
                for i in ids {
                    if let Err(e) = ends::volume(&i).and_then(|v| unsafe { v.SetMute(on, &OURS) }) {
                        say!("sound", "can't mute a microphone: {:?}", e.code());
                    }
                }
            }
            Act::MicLevel { id, level } => {
                let _ = ends::volume(&id).and_then(|v| unsafe { v.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), &OURS) });
            }
            Act::ProgramOutput { key, id } => {
                aside(move || {
                    let all = ends::running(&mut ends::Programs::default(), &key);
                    let done = all.iter().filter(|p| policy::set_program_output(**p, id.as_deref()).is_ok()).count();
                    say!("sound", "own output for {}: {done} of {} processes", key.file(), all.len());
                });
            }
            Act::TakeBack { key, ids } => {
                aside(move || {
                    let n = take_back(&mut ends::Programs::default(), &key, &ids);
                    say!("sound", "{} follows Windows again: {n}", key.file());
                });
            }
            Act::Fix(plan) => {
                let mut b = Bench::new(plan, self.tx.clone(), self.keeper.clone(), self.closing.clone());
                self.fixing = aside(move || {
                    let t = Instant::now();
                    let (step, ok) = fix::run(&b.plan.clone(), &mut b);
                    say!("sound", "fix sound: way {step}, {} after {:.1} s", if ok { "sound flows" } else { "didn't help" }, t.elapsed().as_secs_f32());
                    let _ = b.tx.send(Note::Brain(In::FixDone { step, ok }));
                });
            }
            Act::Watch(id) => self.watch = id.and_then(|i| clock::Watch::new(i, self.tx.clone())),
        }
    }

    /// The test mode. These sentences are for whoever tests, so they stay English.
    fn only_say(&self, act: Act, view: &SoundView) {
        let end = |id: &str| view.outputs.iter().chain(&view.mics).find(|e| e.id == id).map_or("another output".into(), |e| e.device.clone());
        let pair = |a: u64| view.headsets.iter().find(|h| h.address == a).map_or("the headphones".into(), |h| h.name.clone());
        let switch = |on: bool| if on { "on" } else { "off" };
        let mut answer = None;
        let text = match act {
            Act::Output { id, .. } => format!("Would send the sound to {}.", end(&id)),
            Act::Mic { id, .. } => format!("Would make {} the microphone.", end(&id)),
            Act::Hush(ids) => format!("Would silence {} for a moment.", ids.iter().map(|i| end(i)).collect::<Vec<_>>().join(" and ")),
            Act::Unhush => "Would give the speakers their sound back.".into(),
            Act::Ask { address, want, halves, .. } => {
                if halves.len() > 1 {
                    answer = Some(In::Pretended(address));
                }
                format!("Would {} {}.", if want == Want::Connect { "connect" } else { "disconnect" }, pair(address))
            }
            Act::Cut(a) => format!("Would drop the link to {}.", pair(a)),
            Act::Failed { address, text, .. } => return (self.tell)(Event::Sound(SoundEvent::ConnectFailed(address, text.into()))),
            Act::CallMode { address, on } => {
                answer = Some(In::CallModeDone { address, on, result: Err(0) });
                format!("Would switch call mode of {} {}.", pair(address), switch(on))
            }
            Act::Radio(on) => format!("Would switch Bluetooth {}.", switch(on)),
            Act::MuteMics { on, .. } => format!("Would {} the microphone.", if on { "mute" } else { "unmute" }),
            Act::MicLevel { level, .. } => format!("Would set the microphone back to {:.0} %.", level * 100.0),
            Act::ProgramOutput { key, id } => format!("Would send {} to {}.", key.file(), id.map_or("the output of Windows".into(), |i| end(&i))),
            Act::TakeBack { key, .. } => format!("Would let {} follow Windows again.", key.file()),
            Act::Fix(p) => {
                answer = Some(In::Pretended(p.headset.map_or(0, |h| h.0)));
                format!("Would restart the sound of {}.", end(&p.output))
            }
            Act::Watch(_) | Act::Tell(_) | Act::Keep(_) => return,
        };
        (self.tell)(Event::Sound(SoundEvent::WouldDo(text)));
        if let Some(a) = answer {
            let _ = self.tx.send(Note::Brain(a));
        }
    }

    /// Outputs that we couldn't give their sound back earlier, because they weren't there, or because we crashed.
    pub fn owed(&self) {
        if self.real && self.keeper.owes() {
            self.keeper.unhush();
        }
    }

    /// The app closes: everything that is only for a moment is put back.
    pub fn close(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
        self.watch = None;
        // A detour of "Fix sound" brings the sound back by itself, it only needs its second.
        let until = Instant::now() + Duration::from_millis(2_000);
        while self.fixing.as_ref().is_some_and(|f| !f.is_finished()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        if self.real {
            self.keeper.unhush();
        }
    }
}

/// The outputs that a running program got from us: Windows decides again. What the person has picked in Windows' own mixer since then
/// stays. Says how many processes it were.
pub fn take_back(programs: &mut ends::Programs, key: &ProgramKey, ids: &[String]) -> usize {
    let ours = |p: &u32| policy::program_output(*p).ok().flatten().is_some_and(|o| ids.iter().any(|i| i.eq_ignore_ascii_case(&o)));
    ends::running(programs, key).iter().filter(|p| ours(p) && policy::set_program_output(**p, None).is_ok()).count()
}

/// Makes something the default. Windows moves programs and music together, so the second of them is usually there already. Setting it
/// again would send every program looking for its output once more.
fn set_defaults(id: &str, roles: Roles) {
    let flow = ends::flow_of(id);
    for r in (0..3).filter(|r| roles[*r]) {
        let role = ends::ROLES[r];
        if ends::default_of(flow, role).as_deref() == Some(id) {
            continue;
        }
        if let Err(e) = policy::set_default(id, role) {
            say!("sound", "can't set a default: {:?}", e.code());
        }
    }
}

/// The real world of "Fix sound".
struct Bench {
    plan: FixPlan,
    tx: Sender<Note>,
    keeper: Arc<Keeper>,
    closing: Arc<AtomicBool>,
    /// What the output was the default for when it began.
    was: Roles,
}
impl Bench {
    fn new(mut plan: FixPlan, tx: Sender<Note>, keeper: Arc<Keeper>, closing: Arc<AtomicBool>) -> Bench {
        // Connected, and we have never seen an output of theirs. Windows knows it, also while it isn't there.
        if let (Some((_, container)), true) = (plan.headset, plan.output.is_empty()) {
            plan.output = ends::output_of(container).unwrap_or_default();
        }
        let was = ends::ROLES.map(|r| ends::default_of(eRender, r).as_ref() == Some(&plan.output));
        Bench { plan, tx, keeper, closing, was }
    }
}
impl fix::World for Bench {
    fn step(&mut self, n: u8) {
        let _ = self.tx.send(Note::Brain(In::FixStep(n)));
    }
    fn flows(&mut self) -> bool {
        clock::flows(&self.plan.output) == Some(true)
    }
    fn halves(&mut self) -> (Option<bool>, Option<bool>) {
        self.plan.headset.map_or((None, None), |h| nodes::halves_up(h.1))
    }
    fn ready(&mut self) -> bool {
        ends::active(&self.plan.output)
    }
    fn ask(&mut self, want: Want, halves: &[Half]) {
        if let Some((_, container)) = self.plan.headset {
            nodes::ask(container, want, halves);
        }
    }
    fn detour(&mut self, by: &str) {
        let still_on = |id: &str| fix::still_on(id, self.was, &ends::ROLES.map(|r| ends::default_of(eRender, r)));
        let there = still_on(&self.plan.output);
        if there == [false; 3] {
            return;
        }
        self.keeper.hush(&[by.to_string()]);
        set_defaults(by, there);
        std::thread::sleep(Duration::from_millis(800));
        set_defaults(&self.plan.output, still_on(by));
        std::thread::sleep(Duration::from_millis(400));
        self.keeper.unhush();
    }
    fn wait(&mut self, ms: Ms) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn stop(&mut self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }
}
