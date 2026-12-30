//! Outputs, microphones and Bluetooth headsets: what exists, connect and disconnect, sound that follows, the microphone that stays, why
//! the sound stopped, and "Fix sound".
//!
//! - [`brain`] decides everything and doesn't know Windows. Its tests run against a pretend PC
//! - [`hear`]: everything Windows tells us by itself. [`ends`], [`nodes`], [`radio`]: asking it what is true
//! - [`hands`]: the only place that changes something. [`policy`]: the two undocumented calls. [`fix`], [`clock`]: Fix sound and drop-outs
//! - [`keep`]: what has to survive a crash
//!
//! One thread waits for messages. What takes long, such as asking a headset, runs next to it. At rest nothing runs at all.
pub mod brain;
#[cfg(test)]
mod brain_tests;
pub mod clock;
pub mod ends;
pub mod fix;
pub mod hands;
pub mod hear;
pub mod keep;
pub mod nodes;
pub mod policy;
pub mod radio;

use base::{Settings, Shared, Tell, Worker, lab::lab, say, sound::*, win};
use brain::{Act, Brain, In, Ms, World};
use hear::Note;
use keep::Keeper;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant, SystemTime},
};

pub struct Sound {
    tx: Sender<Note>,
    view: Arc<Shared<SoundView>>,
    done: Receiver<()>,
    _worker: Worker,
}

impl Sound {
    /// Returns at once.
    pub fn start(settings: Arc<Settings>, tell: Tell) -> Sound {
        let (tx, rx) = channel();
        let (over, done) = channel();
        let view = Arc::new(Shared::<SoundView>::default());
        let (own, shown, mut settings) = (tx.clone(), view.clone(), settings);
        let _worker = Worker::start("sound", move |_| run(&rx, &own, &mut settings, &tell, &shown, &over));
        Sound { tx, view, done, _worker }
    }
    /// Never waits.
    pub fn view(&self) -> Arc<SoundView> {
        self.view.get()
    }
    /// Never waits.
    pub fn send(&self, cmd: SoundCmd) {
        let _ = self.tx.send(Note::Cmd(cmd));
    }
    /// Returns when everything that was only for a moment is put back, after 3 s at most.
    pub fn stop(self) {
        let _ = self.tx.send(Note::Stop);
        let _ = self.done.recv_timeout(Duration::from_secs(3));
    }
}

/// For the small process that waits for our end: speakers that are silent only because of us get their sound back. It touches nothing else,
/// and with nothing to do it only reads one small file. Says how many it were.
pub fn give_sound_back() -> usize {
    win::com();
    Keeper::load().unhush()
}

/// For the uninstaller, without the rest of the app: speakers that are still silent because of us get their sound back, call mode is
/// switched on again where we switched it off, and programs with an output of their own from us follow Windows again, also closed ones.
/// The settings stay as they are. Says how many things were put back.
pub fn put_back() -> usize {
    win::com();
    let keeper = Keeper::load();
    let mut n = keeper.unhush();
    let mut kept = keeper.kept();
    kept.calls_off.retain(|k| {
        let back = u64::from_str_radix(k, 16).is_ok_and(|a| nodes::set_call_mode(a, true).is_ok());
        n += back as usize;
        !back
    });
    // The settings know them, too, in case our own file got lost.
    let mut given = std::mem::take(&mut kept.given);
    for (key, p) in Settings::load().0.programs {
        given.entry(key).or_default().extend(p.output);
    }
    let mut programs = ends::Programs::default();
    for (key, ids) in given.iter().filter(|g| !g.1.is_empty()) {
        n += hands::take_back(&mut programs, key, ids);
        n += ids.iter().map(|i| policy::forget_output(i, |exe| ends::is_exe_of(exe, key))).sum::<usize>();
    }
    keeper.keep(kept);
    n
}

/// Windows tells the same thing five times when something changes. So long we wait for the rest of it before we look.
const GATHER: Duration = Duration::from_millis(15);
const GATHER_MOST: Duration = Duration::from_millis(60);

fn run(rx: &Receiver<Note>, tx: &Sender<Note>, settings: &mut Arc<Settings>, tell: &Tell, view: &Shared<SoundView>, over: &Sender<()>) {
    win::com();
    let keeper = Arc::new(Keeper::load());
    let mut hands = hands::Hands::new(lab().real_sound(), tx.clone(), tell.clone(), keeper.clone());
    let mut eyes = Eyes::new(tx.clone());
    let mut brain = Brain::new(settings.clone(), keeper.kept());
    let seen = |b: &Brain| {
        // "Fix sound" mutes in its own thread. What it's about to mute is asked first, so that nothing is missed in between.
        let mut hushed = b.detour().map(|d| keeper.would_hush(&[d.to_string()])).unwrap_or_default();
        hushed.extend(keeper.hushed().into_iter().filter(|h| !hushed.contains(h)).collect::<Vec<_>>());
        SoundView { hushed, ..b.view() }
    };
    let begin = Instant::now();
    let now = || begin.elapsed().as_millis() as Ms;
    let (mut look, mut news) = (Look { everything: true, ..Default::default() }, vec![]);
    let (mut woken, mut told) = (Woken::default(), SoundView::default());
    loop {
        let everywhere = brain.hushes() || !brain.kept.given.is_empty() || settings.programs.values().any(|p| p.output.is_some());
        if everywhere != eyes.everywhere {
            (eyes.everywhere, look.ends) = (everywhere, true);
        }
        // What was heard comes first, and then what is true now.
        let looked = look.anything();
        if looked {
            news.push(In::World(eyes.read(std::mem::take(&mut look))));
        }
        for n in news.drain(..) {
            for act in brain.step(now(), SystemTime::now(), n) {
                if act == Act::Tell(SoundEvent::Changed) {
                    continue;
                }
                // Whoever is told about something looks at the view next, so that comes first. Also before speakers fall silent, or
                // everybody would think for a moment that the person has muted them.
                let mut is = seen(&brain);
                if let (Act::Hush(ids), true) = (&act, lab().real_sound()) {
                    is.hushed.extend(keeper.would_hush(ids));
                }
                view.set(is);
                hands.does(act, &view.get());
            }
        }
        // "Changed" is told once, and only when something that can be seen is different.
        let is = seen(&brain);
        if is != told {
            told = is.clone();
            view.set(is);
            hands.does(Act::Tell(SoundEvent::Changed), &told);
        }
        // Speakers that couldn't get their sound back earlier: we had crashed, or they were unplugged.
        if looked && !brain.hushes() {
            hands.owed();
        }

        // Sleep until something happens or somebody wants to look at the time.
        let wake = [brain.wake(), eyes.again.map(|t| t.saturating_duration_since(begin).as_millis() as Ms)].into_iter().flatten().min();
        let first = match wake {
            Some(at) => rx.recv_timeout(Duration::from_millis(at.saturating_sub(now()))),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let mut next = match first {
            Ok(n) => Some(n),
            Err(RecvTimeoutError::Timeout) => {
                look.everything = eyes.again.is_some_and(|t| t <= Instant::now());
                news.push(In::Tick);
                None
            }
            Err(RecvTimeoutError::Disconnected) => return hands.close(),
        };
        let since = Instant::now();
        woken.times += 1;
        while let Some(n) = next {
            woken.count(&n);
            match n {
                Note::Stop => {
                    say!("sound", "woken {} times in {:.0} s: {:?}", woken.times, begin.elapsed().as_secs_f32(), woken.by);
                    hands.close();
                    // Whoever waits for us can go on. Telling Windows that we no longer listen can take seconds on a busy PC.
                    let _ = over.send(());
                    return;
                }
                Note::Cmd(c) => {
                    match &c {
                        SoundCmd::Settings(s) => *settings = s.clone(),
                        // After sleep nothing we knew is certain.
                        SoundCmd::WakeUp => {
                            (look.everything, look.adapter) = (true, true);
                            eyes.listen();
                        }
                        _ => {}
                    }
                    news.push(In::Cmd(c));
                }
                Note::Brain(i) => news.push(i),
                Note::Link { address, call, up } => {
                    look.nodes = true;
                    news.push(In::Link { address, call, up, by_hand: hear::settings_open() });
                }
                Note::Ends => look.ends = true,
                Note::Renamed(id) => {
                    eyes.ends.forget(&id);
                    look.ends = true;
                }
                Note::Sessions(id) => _ = look.sessions.insert(id),
                Note::Level => look.level = true,
                Note::Nodes | Note::Switched => look.nodes = true,
                Note::Adapter => (look.adapter, look.nodes) = (true, true),
                Note::Radio(r) => (eyes.radio, look.nodes) = (r, true),
                // Something may have happened before Windows began to tell us, so look once more.
                Note::Listening(n) => {
                    look.ends = true;
                    if let Some(old) = std::mem::replace(&mut eyes.end_news, n) {
                        hands::aside(move || drop(old));
                    }
                }
                Note::Service => look.everything = true,
            }
            next = if news.is_empty() && since.elapsed() < GATHER_MOST { rx.recv_timeout(GATHER).ok() } else { rx.try_recv().ok() };
        }
    }
}

/// What wakes this part up, for finding out why it costs something at rest.
#[derive(Default)]
struct Woken {
    times: u64,
    by: std::collections::BTreeMap<&'static str, u64>,
}
impl Woken {
    fn count(&mut self, n: &Note) {
        let by = match n {
            Note::Cmd(_) => "commands",
            Note::Ends | Note::Renamed(_) => "outputs",
            Note::Sessions(_) => "programs",
            Note::Nodes | Note::Link { .. } => "headsets",
            Note::Adapter | Note::Switched | Note::Radio(_) => "radio",
            Note::Service | Note::Listening(_) => "service",
            Note::Level => "level",
            Note::Brain(_) => "own work",
            Note::Stop => return,
        };
        *self.by.entry(by).or_default() += 1;
    }
}

/// What has to be looked at again.
#[derive(Default)]
struct Look {
    everything: bool,
    ends: bool,
    nodes: bool,
    adapter: bool,
    level: bool,
    sessions: HashSet<Arc<str>>,
}
impl Look {
    fn anything(&self) -> bool {
        self.everything || self.ends || self.nodes || self.adapter || self.level || !self.sessions.is_empty()
    }
}

/// Everything that asks Windows, and what it said last.
struct Eyes {
    tx: Sender<Note>,
    ends: ends::Ends,
    programs: ends::Programs,
    world: World,
    /// Who uses each microphone and each output of a headset. The other outputs only while `everywhere`: Windows tells every listener
    /// about every slider that the volume half moves.
    uses: HashMap<String, (ends::Watch, Vec<ends::Use>)>,
    everywhere: bool,
    radio: Option<radio::Switch>,
    level: Option<hear::LevelNews>,
    services: hear::ServiceNews,
    end_news: Option<hear::EndNews>,
    _node_news: Option<hear::NodeNews>,
    link_news: Option<hear::LinkNews>,
    _adapter_news: Option<hear::AdapterNews>,
    /// Windows' sound system didn't answer. Look again at this moment, later each time.
    again: Option<Instant>,
    tries: u32,
}

impl Eyes {
    fn new(tx: Sender<Note>) -> Eyes {
        let eyes = Eyes {
            ends: Default::default(),
            programs: Default::default(),
            world: World::default(),
            uses: HashMap::new(),
            everywhere: false,
            radio: None,
            level: None,
            services: hear::ServiceNews::new(&tx),
            end_news: None,
            _node_news: hear::NodeNews::new(&tx).map_err(|e| say!("sound", "no news about Bluetooth devices: {:?}", e.code())).ok(),
            link_news: None,
            _adapter_news: hear::AdapterNews::new(&tx),
            again: None,
            tries: 0,
            tx,
        };
        eyes.listen();
        eyes.find_radio();
        eyes
    }

    // These two can take seconds while the processor is full, so nobody waits for them. The answer comes as a note.

    fn listen(&self) {
        let tx = self.tx.clone();
        hands::aside(move || _ = tx.send(Note::Listening(hear::EndNews::new(&tx).map_err(|e| say!("sound", "no news about outputs: {:?}", e.code())).ok())));
    }
    fn find_radio(&self) {
        let tx = self.tx.clone();
        hands::aside(move || _ = tx.send(Note::Radio(radio::Switch::find(&tx))));
    }

    fn read(&mut self, look: Look) -> World {
        let all = look.everything;
        if all || look.adapter {
            self.link_news = None;
            self.link_news = hear::LinkNews::new(&self.tx);
        }
        if look.adapter {
            // Another adapter has another switch.
            self.find_radio();
        }
        if all || look.nodes || look.adapter {
            // The switch is found a moment after the start. Until then a working adapter says that Bluetooth is on.
            self.world.bluetooth = self.radio.as_ref().and_then(|r| r.on()).or(hear::adapter().then_some(true));
            self.world.headsets = nodes::headsets(self.world.bluetooth == Some(true));
        }
        if all || look.ends {
            self.read_ends(all);
        }
        for id in &look.sessions {
            self.read_uses(id);
        }
        if all || look.ends || look.level {
            self.read_level();
        }
        self.world.uses = self.uses.values().flat_map(|u| u.1.iter().cloned()).collect();
        self.world.uses.sort_by(|a, b| (&a.end, a.pid).cmp(&(&b.end, b.pid)));
        self.world.uses.dedup();
        self.world.settings_open = hear::settings_open();
        self.world.clone()
    }

    fn read_ends(&mut self, all: bool) {
        let running = self.services.running();
        match self.ends.read() {
            Ok(s) if running => {
                if !self.world.alive && self.tries > 0 {
                    // A new sound system doesn't know who listened to the old one.
                    self.listen();
                }
                self.world.ends = s;
                self.world.alive = true;
                (self.again, self.tries) = (None, 0);
            }
            _ => {
                // The service tells us when it's back. This is only for the case that it doesn't.
                self.world.alive = false;
                self.uses.clear();
                self.level = None;
                self.again = Some(Instant::now() + Duration::from_millis((1_000u64 << self.tries.min(5)).min(30_000)));
                self.tries += 1;
                return;
            }
        }
        let ours = |e: &&ends::End| self.everywhere || self.world.headsets.iter().any(|k| k.container == e.container && k.container != 0);
        let here: Vec<String> = self.world.ends.outputs.iter().filter(ours).chain(&self.world.ends.mics).map(|e| e.id.clone()).collect();
        if all {
            self.uses.clear();
        }
        self.uses.retain(|id, _| here.contains(id));
        for id in here {
            if !self.uses.contains_key(&id) {
                if let Ok(w) = ends::Watch::new(&id, &self.tx) {
                    self.uses.insert(id.clone(), (w, vec![]));
                    self.read_uses(&id);
                }
            }
        }
    }

    fn read_uses(&mut self, id: &str) {
        let Some((w, uses)) = self.uses.get_mut(id) else { return };
        match w.read(id, &mut self.programs) {
            Ok(u) => *uses = u,
            // It's just leaving. Its own message says so in a moment.
            Err(_) => {
                self.uses.remove(id);
            }
        }
    }

    fn read_level(&mut self) {
        let mic = self.world.ends.mic[2].clone().filter(|_| self.world.alive);
        if self.level.as_ref().map(|l| &l.id) != mic.as_ref() {
            self.level = mic.and_then(|m| hear::LevelNews::new(&m, &self.tx).ok());
        }
        let is = self.level.as_ref().and_then(|l| Some((l.id.clone(), l.read().ok()?)));
        self.world.mic_muted = is.as_ref().is_some_and(|i| i.1.0);
        self.world.mic_level = is.map(|(id, (_, level))| (id, level));
    }
}
