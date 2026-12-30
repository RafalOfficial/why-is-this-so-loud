//! What holds everything together: the settings, the four parts, the rules and what the windows see. Any thread may use it.
//!
//! Three threads belong to it: the window thread (icon, shortcuts, windows), the one with the rules, and the pipe for the command line.
//! The rules have a thread of their own, so that taking an earbud out pauses the music at once, whatever the windows are busy with.
use crate::{
    brain::{self, Brain, From, In, Now, Out},
    files, keys, os,
    parts::{self, Slot},
    report,
    state::State,
    steps::step,
    store::Store,
    tray, ui, update,
    world::World,
};
use base::{
    Cmd, Event, Settings, Shared, Tell,
    hub::{AppCmd, AppView, Hub, Update},
    loud::*,
    media::*,
    pods::*,
    say,
    sound::*,
};
use face::cards::quiet;
use std::{
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        atomic::{AtomicBool, Ordering::*},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant, SystemTime},
};

pub struct Core {
    pub store: Store,
    pub loud: Slot<LoudView, LoudCmd>,
    pub pods: Slot<PodsView, PodsCmd>,
    pub sound: Slot<SoundView, SoundCmd>,
    pub media: Slot<MediaView, MediaCmd>,
    view: Mutex<AppView>,
    shown: Shared<AppView>,
    state: Mutex<State>,
    to_brain: Sender<In>,
    ear: Mutex<Option<Receiver<In>>>,
    redraw: AtomicBool,
    /// We are on our way out: whoever starts us now has to wait and start for real.
    pub leaving: AtomicBool,
    /// Windows wants everybody to end.
    pub session_over: AtomicBool,
    stopped: AtomicBool,
    /// Every part has put back what it had changed.
    clean: AtomicBool,
    began: Instant,
    marks: Mutex<Vec<(&'static str, f32)>>,
    /// Where the icon by the clock is: notes appear there, so that screen has to be free.
    pub corner: Mutex<Option<windows::Win32::Foundation::POINT>>,
    keys: Mutex<KeyTrouble>,
    /// The person has quit us by hand, so somebody reads a last word.
    by_hand: AtomicBool,
    /// By how much the volume part has turned the output down at the end.
    handed: Mutex<f32>,
    /// When we last looked at ourselves, and the processor time used until then.
    looked: Mutex<Option<(Instant, f64)>>,
    /// With the test door: everything that was sent to a part or shown, as text.
    #[cfg(feature = "lab")]
    pub sent: Mutex<std::collections::VecDeque<String>>,
    /// In tests no file dialog opens: this is what the person would have picked.
    #[cfg(feature = "lab")]
    pub file: Mutex<Option<std::path::PathBuf>>,
}

/// What is wrong with shortcuts.
#[derive(Default)]
struct KeyTrouble {
    /// Set, but they don't work, for example because another program has them.
    lasting: Vec<keys::Bad>,
    /// Refused a moment ago, so nothing is set. That's an answer to the person and no fault of the PC.
    tried: Vec<(keys::Bad, Instant)>,
    /// The settings window was open since then.
    seen: bool,
}
impl KeyTrouble {
    fn say(&self) -> Vec<(String, String)> {
        let tried = self.tried.iter().map(|t| &t.0);
        let lasting = self.lasting.iter().filter(|l| !self.tried.iter().any(|t| t.0.0 == l.0));
        tried.chain(lasting).map(|(f, p)| (f.to_string(), p.say())).collect()
    }
    /// The answer has been read, or whoever asked has left. `true` = none is left.
    fn forget(&mut self, now: Instant, settings_open: bool, most: Duration) -> bool {
        let left = std::mem::replace(&mut self.seen, settings_open) && !settings_open;
        self.tried.retain(|t| !left && now.duration_since(t.1) < most);
        self.tried.is_empty()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Core {
    pub fn new(settings: Settings, problem: Option<String>, began: Instant) -> Arc<Core> {
        let state = State::load();
        let copies = Arc::new(files::Copies::new(files::pictures(), &settings));
        Arc::new_cyclic(|me: &Weak<Core>| {
            let (to_brain, ear) = channel();
            let (told, failed, used) = (me.clone(), me.clone(), copies.clone());
            let view = AppView { version: crate::version().into(), settings_problem: problem, ..Default::default() };
            Core {
                store: Store::new(
                    settings,
                    move |s| {
                        used.changed(s);
                        if let Some(c) = told.upgrade() {
                            c.settings_changed(s)
                        }
                    },
                    move |s| {
                        s.save()?;
                        copies.saved(s);
                        Ok(())
                    },
                    move |text| {
                        if let Some(c) = failed.upgrade() {
                            c.edit(|v| v.settings_problem = text)
                        }
                    },
                ),
                loud: Slot::default(),
                pods: Slot::default(),
                sound: Slot::default(),
                media: Slot::default(),
                shown: Shared::new(view.clone()),
                view: Mutex::new(view),
                state: Mutex::new(state),
                to_brain,
                ear: Mutex::new(Some(ear)),
                redraw: AtomicBool::new(false),
                leaving: AtomicBool::new(false),
                session_over: AtomicBool::new(false),
                stopped: AtomicBool::new(false),
                clean: AtomicBool::new(false),
                began,
                marks: Mutex::default(),
                keys: Mutex::default(),
                by_hand: AtomicBool::new(false),
                handed: Mutex::default(),
                looked: Mutex::default(),
                corner: Mutex::default(),
                #[cfg(feature = "lab")]
                sent: Mutex::default(),
                #[cfg(feature = "lab")]
                file: Mutex::default(),
            }
        })
    }

    // ── what others read ────────────────────────────────────────────────────────────────────────────────────────────────────

    pub fn world(&self) -> World {
        World { loud: self.loud_view(), pods: self.pods.view(), sound: self.sound.view(), media: self.media.view(), settings: self.store.get() }
    }
    /// What the volume part sees, as everybody but the volume part should see it.
    pub fn loud_view(&self) -> Arc<LoudView> {
        crate::world::for_a_person(self.loud.view(), &self.sound.view())
    }
    pub fn app(&self) -> Arc<AppView> {
        self.shown.get()
    }
    /// Changes what the windows see of the app itself.
    pub fn edit(&self, f: impl FnOnce(&mut AppView)) {
        let mut v = lock(&self.view);
        f(&mut v);
        self.shown.set(v.clone());
        drop(v);
        self.changed();
    }
    /// Works out the checks page and what we cost. Only when somebody looks, and once a second at most.
    pub fn look_at_yourself(&self, now: bool) {
        let mut last = lock(&self.looked);
        let (since, before) = last.unwrap_or((self.began, 0.0));
        let gone = since.elapsed().as_secs_f64();
        if last.is_some() && !now && gone < 1.0 {
            return;
        }
        let (cpu, memory) = os::used();
        *last = Some((Instant::now(), cpu));
        drop(last);
        let keys = lock(&self.keys).lasting.first().map(|(f, p)| (*f, p.say()));
        let extra = report::Extra { keys, start_off_in_windows: crate::autostart::Entry::ours().switched_off(), crashes: report::crashes(&crate::keeper::ends(), SystemTime::now()), too_busy: crate::watchdog::TWICE.load(Relaxed) };
        let mut v = lock(&self.view);
        (v.cpu, v.memory) = (((cpu - before) / gone.max(0.001) * 100.0) as f32, memory);
        v.checks = report::checks(&self.world(), &v, extra);
        // Quietly: whoever asked is drawing right now.
        self.shown.set(v.clone());
    }
    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }
    /// Changes what we remember between two starts.
    pub fn remember(&self, f: impl FnOnce(&mut State)) {
        let mut s = lock(&self.state);
        let old = s.clone();
        f(&mut s);
        if *s != old {
            s.save();
        }
    }
    /// Notes how long something took since the start, for measuring.
    pub fn mark(&self, what: &'static str) {
        let ms = self.began.elapsed().as_secs_f32() * 1000.0;
        lock(&self.marks).push((what, ms));
        say!("app", "{what} after {ms:.0} ms");
    }
    #[cfg(feature = "lab")]
    pub fn marks(&self) -> Vec<(&'static str, f32)> {
        lock(&self.marks).clone()
    }
    #[cfg(feature = "lab")]
    pub fn note(&self, text: String) {
        let mut s = lock(&self.sent);
        if s.len() >= 1000 {
            s.pop_front();
        }
        s.push_back(text);
    }

    // ── events and changes ──────────────────────────────────────────────────────────────────────────────────────────────────

    fn tell(self: &Arc<Self>) -> Tell {
        let me = Arc::downgrade(self);
        Arc::new(move |e| {
            if let Some(c) = me.upgrade() {
                c.event(e)
            }
        })
    }
    pub fn event(&self, e: Event) {
        // A rest says this, too. For the last word counts only what comes while we are leaving.
        if let Event::Loud(LoudEvent::HandedBack { down }) = &e
            && self.leaving.load(Acquire)
        {
            *lock(&self.handed) = *down;
        }
        // Has to be asked in this moment: a short press of a key is over soon.
        let hands = matches!(e, Event::Loud(LoudEvent::Volume { .. })) && crate::power::hands_on_the_pc();
        #[cfg(feature = "lab")]
        if let Event::Sound(SoundEvent::WouldDo(t)) | Event::Media(MediaEvent::WouldDo(t)) = &e {
            self.note(format!("would {t}"));
        }
        self.think(In::Event(e, hands));
        self.changed();
    }
    pub fn think(&self, i: In) {
        let _ = self.to_brain.send(i);
    }
    /// Something that can be seen is different. Many of these in a row are drawn once.
    pub fn changed(&self) {
        if !self.redraw.swap(true, AcqRel) {
            ui::post(|u| {
                u.core.redraw.store(false, Release);
                u.changed();
            });
        }
    }
    fn settings_changed(&self, s: &Arc<Settings>) {
        base::words::pick(s.app.language.as_deref());
        self.say_keys();
        self.loud.send(LoudCmd::Settings(s.clone()));
        self.sound.send(SoundCmd::Settings(s.clone()));
        self.pods.send(PodsCmd::Settings(s.clone()));
        self.media.send(MediaCmd::Settings(s.clone()));
        self.think(In::Look);
        let s = s.clone();
        ui::post(move |u| u.settings(&s));
        self.changed();
    }

    // ── commands ────────────────────────────────────────────────────────────────────────────────────────────────────────────

    /// Somebody wants something: a window, the menu, a shortcut, a script. Returns at once.
    pub fn ask(self: &Arc<Self>, cmd: Cmd, from: From) {
        if matches!(cmd, Cmd::App(AppCmd::Quit)) {
            self.by_hand.store(from != From::Line, Release);
        }
        match cmd {
            c if brain::does(&c) => self.think(In::Asked(c, from)),
            Cmd::App(a) => self.app_cmd(a),
            c => {
                self.think(In::Asked(c.clone(), from));
                self.part(c);
            }
        }
    }
    /// Straight to the part.
    pub fn part(&self, cmd: Cmd) {
        #[cfg(feature = "lab")]
        if !matches!(cmd, Cmd::Loud(LoudCmd::Watch(_))) {
            self.note(crate::door::short(&cmd));
        }
        match cmd {
            Cmd::Loud(c) => self.loud.send(c),
            Cmd::Pods(c) => self.pods.send(c),
            Cmd::Sound(c) => self.sound.send(c),
            Cmd::Media(c) => self.media.send(c),
            Cmd::App(_) => {}
        }
    }
    fn app_cmd(self: &Arc<Self>, a: AppCmd) {
        if let Some(what) = files::What::of(&a) {
            return files::ask(self.clone(), what);
        }
        match a {
            AppCmd::Panel => ui::post(|u| u.panel()),
            AppCmd::Settings(p) => ui::post(move |u| u.face.settings(p)),
            AppCmd::FirstRun => ui::post(|u| u.face.first_run()),
            AppCmd::HoldKeys(on) => ui::post(move |u| u.hold_keys(on)),
            // Behind the `HoldKeys(false)` that came just before: that one looks at all shortcuts anew, and would wipe away why this
            // one was refused.
            AppCmd::SetKey(field, keys) => {
                let core = self.clone();
                ui::post(move |u| {
                    core.set_key(field, keys);
                    u.watch_keys();
                });
            }
            AppCmd::WindowsPage(p) if p.starts_with("ms-settings:") => {
                os::open(p);
            }
            AppCmd::Web(p) if p.starts_with("https://github.com/RafalOfficial/") => {
                os::open(p);
            }
            AppCmd::Folder => {
                os::open(&base::paths::data().to_string_lossy());
            }
            AppCmd::StartWithWindows(on) => {
                let entry = crate::autostart::Entry::ours();
                if let Err(e) = entry.set(on, &os::me()) {
                    say!("app", "the start entry can't be changed: {e}");
                }
                self.store.change(&mut |s| s.app.start_with_windows = Some(on));
                self.edit(|v| v.starts_with_windows = entry.on());
            }
            AppCmd::ResetSettings => {
                files::backup(self);
                // The first run isn't done any more, so the volume part lets go of every slider, and turns the output down before that.
                // Only then comes the rest: nothing it does now can be heard.
                self.store.change(&mut |s| *s = crate::store::fresh(s));
                [LoudCmd::Hush(false), LoudCmd::ClearCaught, LoudCmd::ForgetAll].into_iter().for_each(|c| self.part(Cmd::Loud(c)));
                [AppCmd::Resume, AppCmd::SleepTimer(None)].into_iter().for_each(|c| self.think(In::Asked(Cmd::App(c), From::Window)));
                ui::post(|u| {
                    u.face.close_all();
                    u.face.first_run();
                });
            }
            AppCmd::LookForUpdate => update::look(self, true),
            AppCmd::InstallUpdate => update::install(self),
            AppCmd::SkipUpdate => {
                if let Update::There { version, .. } = &self.app().update {
                    self.store.change(&mut |s| s.app.skip_version = Some(version.clone()));
                }
                self.edit(|v| v.update = Update::None);
            }
            AppCmd::Quit => ui::quit(),
            // They got their file dialog above.
            AppCmd::SaveReport | AppCmd::SaveSettings | AppCmd::LoadSettings | AppCmd::PickPicture(_) => {}
            // The rules do these, see `brain::does`. Anything else isn't a page we open.
            AppCmd::ToggleHeadphones(_) | AppCmd::Rest(_) | AppCmd::Resume | AppCmd::SleepTimer(_) | AppCmd::WindowsPage(_) | AppCmd::Web(_) => {}
        }
    }
    fn set_key(&self, field: &'static str, keys: Option<String>) {
        let layout = crate::keys::Real::now();
        let new = match keys.map(|k| crate::keys::check(&self.store.get().keys, field, &k, &layout)).transpose() {
            Ok(k) => k,
            Err(p) => {
                let mut k = lock(&self.keys);
                k.tried.retain(|t| t.0.0 != field);
                k.tried.push(((field, p), Instant::now()));
                drop(k);
                return self.say_keys();
            }
        };
        lock(&self.keys).tried.retain(|t| t.0.0 != field);
        self.say_keys();
        self.store.change(&mut |s| {
            if let Some(f) = crate::keys::field(&mut s.keys, field) {
                *f = new.clone();
            }
        });
    }

    /// Windows has the shortcuts now, except these.
    pub fn keys_checked(&self, bad: Vec<keys::Bad>) {
        lock(&self.keys).lasting = bad;
        self.say_keys();
    }
    /// `true` = no refused shortcut is left on the page.
    pub fn forget_keys(&self, settings_open: bool, most: Duration) -> bool {
        let over = lock(&self.keys).forget(Instant::now(), settings_open, most);
        self.say_keys();
        over
    }
    /// The sentences for the windows, in the language of this moment.
    fn say_keys(&self) {
        let new = lock(&self.keys).say();
        if self.app().key_problems != new {
            self.edit(|v| v.key_problems = new);
        }
    }

    // ── start, work, end ────────────────────────────────────────────────────────────────────────────────────────────────────

    /// Starts the parts. The one with the volume first: until it's there, nothing protects anybody's ears.
    pub fn start(self: &Arc<Self>, made_up: &[String]) {
        let (s, tell) = (self.store.get(), self.tell());
        let fake = |n: &str| made_up.iter().any(|m| m == n || m == "all");
        step("loud", || self.loud.put(parts::start_loud(s.clone(), tell.clone(), fake("loud"))));
        step("sound", || self.sound.put(parts::start_sound(s.clone(), tell.clone(), fake("sound"))));
        step("pods", || self.pods.put(parts::start_pods(s.clone(), tell.clone(), fake("pods"))));
        step("media", || self.media.put(parts::start_media(s, tell, fake("media"))));
        self.mark("parts");
        self.think(In::Look);
        self.changed();
    }

    /// The thread with the rules.
    pub fn work(self: &Arc<Self>) -> Option<base::Worker> {
        let ear = Mutex::new(lock(&self.ear).take()?);
        let me = Arc::downgrade(self);
        Some(base::Worker::start("rules", move |_| {
            unsafe {
                use windows::Win32::System::Threading::*;
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
            }
            let ear = lock(&ear);
            let Some(state) = me.upgrade().map(|c| c.state()) else { return };
            let since = crate::power::signed_in();
            // Tells how late Windows gets to its start entries, on any PC a report comes from.
            if let Some(t) = since.filter(|t| t.as_secs() < 900) {
                say!("app", "the person signed in {:.1} s ago", t.as_secs_f32());
            }
            let mut brain = Brain::new(Now::now(), &state, since);
            loop {
                let wait = brain.next().map(|t| t.saturating_duration_since(Instant::now()));
                let input = match wait.map_or_else(|| ear.recv().map_err(|_| RecvTimeoutError::Disconnected), |w| ear.recv_timeout(w)) {
                    Ok(In::End) | Err(RecvTimeoutError::Disconnected) => return,
                    Ok(i) => i,
                    Err(RecvTimeoutError::Timeout) => In::Look,
                };
                let Some(core) = me.upgrade() else { return };
                let world = core.world();
                for out in brain.step(Now::now(), &world, input, &|x, asked| quiet::quiet(&quiet::look(*lock(&core.corner)), x, asked)) {
                    core.carry_out(out);
                }
            }
        }))
    }
    fn carry_out(self: &Arc<Self>, out: Out) {
        match out {
            Out::Cmd(c) => self.part(c),
            Out::Show(s, asked) => {
                #[cfg(feature = "lab")]
                self.note(format!("show {s:?}"));
                ui::post(move |u| u.show(s, asked));
            }
            Out::Offset(key, name, by) => {
                self.store.change(&mut |s| {
                    let p = s.programs.entry(key.clone()).or_default();
                    (p.name, p.offset) = (name.clone(), by);
                });
            }
            Out::Rest(until) => {
                self.remember(|s| s.rest_until = until.map(crate::state::seconds));
                self.edit(|v| v.rest_until = until);
            }
            Out::SleepAt(at) => self.edit(|v| v.sleep_at = at),
            Out::CallMode(m) => {
                self.store.change(&mut |s| s.sound.call_mode = m);
            }
            Out::Pair(a) => self.remember(|s| s.pair = Some(a)),
        }
    }

    /// Ends the parts and saves everything. The volume part first: it gives every program its own slider back, and may take 3 s for it.
    /// `hurry` = Windows is going down and gives us about 5 s, so nobody waits for anybody.
    /// `false` = a part that has changed something on this PC didn't end in time, so somebody has to clean up behind us.
    pub fn stop(&self, hurry: bool) -> bool {
        if self.stopped.swap(true, AcqRel) {
            return self.clean.load(Acquire);
        }
        let _ = self.to_brain.send(In::End);
        self.store.flush();
        // Before a restart the volume part leaves the sliders low, because we come back with Windows. Whether we do is up to Windows'
        // own list: somebody may have switched us off in the Task Manager, or these settings come from another PC.
        let mut s = (*self.store.get()).clone();
        s.app.start_with_windows = Some(crate::autostart::Entry::ours().on());
        self.loud.send(LoudCmd::Settings(s.into()));
        let loud = || parts::end("loud", self.loud.take(), Duration::from_millis(3500));
        let early = !hurry && loud();
        let clean = std::thread::scope(|s| {
            const MOST: Duration = Duration::from_millis(2500);
            let late = hurry.then(|| s.spawn(loud));
            let sound = s.spawn(|| parts::end("sound", self.sound.take(), MOST));
            // These two change nothing that stays.
            s.spawn(|| parts::end("media", self.media.take(), MOST));
            s.spawn(|| parts::end("pods", self.pods.take(), MOST));
            let ok = |t: std::thread::ScopedJoinHandle<bool>| t.join().unwrap_or(false);
            late.map_or(early, ok) & ok(sound)
        });
        // What a part has reported in its last moment.
        self.store.flush();
        self.clean.store(clean, Release);
        say!("app", "{}", if clean { "everything is put back" } else { "the rest is for the keeper" });
        clean
    }

    /// What has to be said when everything is over and nobody of us is to be seen any more. Only to somebody who has just quit us.
    pub fn last_word(&self) -> Option<String> {
        let down = *lock(&self.handed);
        let say = self.by_hand.load(Acquire) && !self.session_over.load(Acquire) && down >= crate::texts::WORTH_A_WORD;
        say.then(|| {
            say!("app", "a last word: the output went down by {down:.1} dB");
            crate::texts::volume_went_down()
        })
    }

    pub fn icon(&self) -> tray::Looks {
        tray::looks(&self.world(), &self.app(), os::dark_taskbar())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::marker::PhantomData;

    /// A part that writes down what it hears, and takes its time to end.
    struct Note<V, C>(Arc<Mutex<Vec<C>>>, Duration, PhantomData<V>);
    impl<V: Default + Send, C: Send> parts::Part<V, C> for Note<V, C> {
        fn view(&self) -> Arc<V> {
            Arc::default()
        }
        fn send(&self, c: C) {
            lock(&self.0).push(c)
        }
        fn stop(self: Box<Self>) {
            std::thread::sleep(self.1)
        }
    }
    fn core(s: Settings) -> Arc<Core> {
        Core::new(s, None, Instant::now())
    }
    #[test]
    fn a_part_that_hangs_leaves_the_rest_to_the_keeper() {
        let c = core(Settings::default());
        c.sound.put(Box::new(Note::<SoundView, SoundCmd>(Arc::default(), Duration::from_secs(60), PhantomData)));
        assert!(!c.stop(false));
        assert!(!c.stop(false), "it's still not clean when somebody asks again");
        // Nothing was changed, so there is nothing to put back.
        let c = core(Settings::default());
        assert!(c.stop(false) && c.stop(true));
    }
    /// Nothing may get louder while everything is let go. The volume part hears first that the first run isn't done any more, and turns the
    /// output down. What it has to forget comes after that.
    #[test]
    fn starting_over_lets_go_before_it_forgets() {
        let heard = Arc::new(Mutex::new(vec![]));
        let c = core(Settings { set_up: true, ..Default::default() });
        c.loud.put(Box::new(Note::<LoudView, LoudCmd>(heard.clone(), Duration::ZERO, PhantomData)));
        lock(&heard).clear();
        c.ask(Cmd::App(AppCmd::ResetSettings), From::Window);
        let said: Vec<String> = lock(&heard).iter().map(|x| if let LoudCmd::Settings(s) = x { format!("set up {}", s.set_up) } else { format!("{x:?}") }).collect();
        assert_eq!(said, ["set up false", "Hush(false)", "ClearCaught", "ForgetAll"]);
        assert!(!c.store.get().set_up);
    }
    #[test]
    fn a_refused_shortcut_is_an_answer_and_no_fault() {
        use keys::Problem::*;
        let (t, most) = (Instant::now(), Duration::from_secs(20));
        let of = |k: &KeyTrouble| k.say().into_iter().map(|x| x.0).collect::<Vec<_>>();
        let mut k = KeyTrouble { lasting: vec![("hush", Taken("F9".into()))], tried: vec![(("card", Windows), t)], seen: false };
        assert_eq!(of(&k), ["card", "hush"]);
        // It goes away after a while, or as soon as the settings are shut. What Windows refuses stays.
        assert!(!k.forget(t + Duration::from_secs(19), true, most) && k.forget(t + Duration::from_secs(20), true, most));
        assert_eq!(of(&k), ["hush"]);
        k.tried.push((("card", Windows), t));
        assert!(!k.forget(t, true, most) && k.forget(t + Duration::from_secs(1), false, most));
        // Set by a script, without any window.
        k.tried.push((("card", Windows), t));
        assert!(!k.forget(t, false, most) && !k.forget(t + Duration::from_secs(1), false, most));
        // Other keys for the same field were refused: one sentence is enough.
        k.tried.push((("hush", F12), t));
        assert_eq!(of(&k), ["card", "hush"]);
    }
    #[test]
    fn a_last_word_only_for_somebody_who_has_quit_by_hand() {
        let c = core(Settings::default());
        // A rest, hours before.
        c.event(Event::Loud(LoudEvent::HandedBack { down: 14.0 }));
        c.by_hand.store(true, Release);
        c.leaving.store(true, Release);
        assert_eq!(c.last_word(), None, "nothing went down this time");
        c.by_hand.store(false, Release);
        c.event(Event::Loud(LoudEvent::HandedBack { down: 12.0 }));
        assert_eq!(c.last_word(), None, "an update, or the watchdog");
        c.by_hand.store(true, Release);
        assert!(c.last_word().is_some());
        c.event(Event::Loud(LoudEvent::HandedBack { down: 2.0 }));
        assert_eq!(c.last_word(), None, "nobody hears that");
        c.event(Event::Loud(LoudEvent::HandedBack { down: 12.0 }));
        c.session_over.store(true, Release);
        assert_eq!(c.last_word(), None, "nobody is there to read it");
    }
    #[test]
    fn the_volume_part_only_hears_that_we_come_back_when_we_do() {
        let mut s = Settings::default();
        s.app.start_with_windows = Some(true);
        let (c, heard) = (core(s), Arc::new(Mutex::new(vec![])));
        c.loud.put(Box::new(Note::<LoudView, LoudCmd>(heard.clone(), Duration::ZERO, PhantomData)));
        // Nobody starts us with Windows: there is no entry.
        assert!(!crate::autostart::Entry::ours().on());
        c.stop(true);
        assert!(matches!(&lock(&heard)[..], [LoudCmd::Settings(s)] if s.app.start_with_windows == Some(false)), "{:?}", lock(&heard).len());
        assert_eq!(c.store.get().app.start_with_windows, Some(true), "the person's own choice stays");
    }
}

/// What the windows see and what they can do.
pub struct Desk(pub Arc<Core>);
impl Hub for Desk {
    fn loud(&self) -> Arc<LoudView> {
        self.0.loud_view()
    }
    fn pods(&self) -> Arc<PodsView> {
        self.0.pods.view()
    }
    fn sound(&self) -> Arc<SoundView> {
        self.0.sound.view()
    }
    fn media(&self) -> Arc<MediaView> {
        self.0.media.view()
    }
    fn app(&self) -> Arc<AppView> {
        self.0.look_at_yourself(false);
        self.0.app()
    }
    fn settings(&self) -> Arc<Settings> {
        self.0.store.get()
    }
    fn change(&self, f: &mut dyn FnMut(&mut Settings)) {
        self.0.store.change(f);
    }
    fn send(&self, cmd: Cmd) {
        self.0.ask(cmd, From::Window)
    }
}

/// So that nobody has to think about which clock is meant.
impl Now {
    pub fn now() -> Now {
        Now { at: Instant::now(), wall: SystemTime::now() }
    }
}
