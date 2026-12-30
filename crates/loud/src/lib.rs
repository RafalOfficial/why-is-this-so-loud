//! The volume half: every program at one loudness, and nothing blasts anybody's ears.
//!
//! - `guard` watches the sound in real time and moves the sliders, by the rules in `knob` and `learn`
//! - `desk` knows outputs, programs and the person's wishes, and makes the view
//! - `clerk` does what is slow
//! - `keep` guards the person's own sliders, so that they come back whatever happens
//! - `sys`, `record` and `store` are the only places that talk to Windows
//!
//! The test switch (`base::lab`) is asked where something is written: `sys::Slider`, `sys::Output` and `keep`.
pub mod clerk;
pub mod desk;
pub mod ear;
pub mod guard;
pub mod hand;
pub mod keep;
pub mod kind;
pub mod knob;
pub mod learn;
pub mod memory;
pub mod meter;
pub mod record;
pub mod store;
pub mod sys;

use base::{Settings, Shared, Tell, Worker, loud::*, say};
use desk::{Desk, Gate, Post};
use guard::{Beat, Guard, Order};
use keep::Keep;
use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::sync_channel,
    },
    time::Duration,
};
use sys::Mail;

pub struct Loud {
    desk: Arc<Mail<Post>>,
    guard: Arc<Mail<Order>>,
    clerk: Arc<Mail<clerk::Job>>,
    view: Arc<Shared<LoudView>>,
    calls: Arc<AtomicU64>,
    workers: Vec<Worker>,
}

impl Loud {
    /// Returns at once, the work happens on its own threads.
    pub fn start(settings: Arc<Settings>, tell: Tell) -> Loud {
        let (desk, guard, clerk): (Arc<Mail<Post>>, Arc<Mail<Order>>, Arc<Mail<clerk::Job>>) = (Mail::new(), Mail::new(), Mail::new());
        let view = Arc::new(Shared::new(LoudView::default()));
        let calls = Arc::new(AtomicU64::new(0));
        // Windows tells about a new program on a thread of this process. When the processor is full, that thread must not wait
        // behind everybody else, or the first blast of a new program gets through. The whole app needs little, so it does no harm.
        unsafe {
            use windows::Win32::System::Threading::*;
            let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
        }
        // The notes about the person's sliders. The desk opens them, which can take a moment when a former run is still ending.
        let notes: Arc<OnceLock<Arc<Keep>>> = Arc::default();
        let mut workers = vec![];
        {
            let (orders, to, calls) = (guard.clone(), desk.clone(), calls.clone());
            workers.push(Worker::start("loud guard", move |again| {
                let to = to.clone();
                if again > 0 {
                    // It has lost its list of programs. The desk makes a new one.
                    to.put(Post::GuardAgain);
                }
                Guard::new(orders.clone(), beat(), calls.clone(), Box::new(move |n| to.put(Post::Note(n)))).run();
            }));
        }
        {
            let (jobs, guard, desk, notes) = (clerk.clone(), guard.clone(), desk.clone(), notes.clone());
            workers.push(Worker::start("loud clerk", move |_| clerk::run(&jobs, &guard, &desk, &notes)));
        }
        {
            let (mail, guard, clerk, view) = (desk.clone(), guard.clone(), clerk.clone(), view.clone());
            let newest = Arc::new(Shared::new((*settings).clone()));
            workers.push(Worker::start("loud desk", move |_| {
                base::win::com();
                let keep = loop {
                    if let Some(k) = notes.get() {
                        break k.clone();
                    }
                    // Without a safe place for the person's sliders none of them is touched.
                    if let Some(k) = Keep::open(Duration::ZERO) {
                        k.remember_registry(store::all());
                        break notes.get_or_init(|| k).clone();
                    }
                    if desk::ended_early(&mail, Duration::from_millis(300)) {
                        return;
                    }
                };
                // After a crash of the desk the watching thread still has the old list.
                guard.put(Order::Reset);
                Desk::new(newest.get(), tell.clone(), view.clone(), mail.clone(), guard.clone(), clerk.clone(), Arc::new(Gate::default()), keep, newest.clone()).run();
            }));
        }
        Loud { desk, guard, clerk, view, calls, workers }
    }
    /// Never waits.
    pub fn view(&self) -> Arc<LoudView> {
        self.view.get()
    }
    /// Never waits.
    pub fn send(&self, cmd: LoudCmd) {
        self.desk.put(Post::Cmd(cmd));
    }
    /// Gives every slider back. Returns when that is done, after 3 s at most.
    pub fn stop(mut self) {
        let (send, done) = sync_channel(1);
        self.desk.put(Post::Stop(send));
        let ok = done.recv_timeout(Duration::from_millis(2500)).is_ok();
        self.guard.put(Order::Stop);
        self.clerk.put(clerk::Job::Stop);
        if ok {
            for w in self.workers.drain(..) {
                w.join();
            }
        } else {
            say!("loud", "stopping took too long");
        }
    }
    /// How often the sound service was asked for a level or told a slider so far. For measuring.
    pub fn calls(&self) -> u64 {
        self.calls.load(Relaxed)
    }
    /// For tests: as if Windows' sound service had been restarted.
    #[doc(hidden)]
    pub fn service(&self) {
        self.desk.put(Post::Said(sys::Said::Service(false)));
        self.desk.put(Post::Said(sys::Said::Service(true)));
    }
    /// For tests: the output leaves, or comes back, as headphones do.
    #[doc(hidden)]
    pub fn hide(&self, on: bool) {
        self.desk.put(Post::Hide(on));
    }
    /// For tests: treat the output as if the headphones had just come.
    #[doc(hidden)]
    pub fn arrived(&self) {
        self.desk.put(Post::Arrived);
    }
}

/// For measuring: `LOUD_BEAT=5` wakes up every 5 ms by a timer instead of with Windows' sound engine. Only in the test mode.
fn beat() -> Beat {
    let v = std::env::var("LOUD_BEAT").ok().filter(|_| base::lab::lab().on()).and_then(|v| v.parse().ok());
    v.map_or(Beat::Step, Beat::Timer)
}

/// Gives back every slider a former run has left behind, without the rest of the app: for the uninstaller, and for the small
/// process that waits for our end. Only where the slider still has our value. Returns how many were given back.
pub fn put_back() -> usize {
    base::win::com();
    // While the app runs, the sliders are its business.
    let Some(keep) = Keep::open(Duration::from_secs(1)) else { return 0 };
    let mut m = memory::Memory::load();
    let before = m.text();
    let n = left_behind(&keep, &mut m);
    let text = m.text();
    if text != before {
        let _ = base::paths::write_whole(&base::paths::learned(), &text);
    }
    keep.save();
    say!("loud", "{n} sliders given back");
    n
}
/// Does a voice program still hold down a slider that we couldn't give back at our end? When it lets go, our last value stands there
/// again. So whoever cleans up after us asks this, and as long as it's true calls [`put_back`] again every few seconds. It ends by
/// itself after ten minutes. Only reads our notes, and says no while the app runs.
pub fn still_held() -> bool {
    Keep::open(Duration::ZERO).is_some_and(|k| k.any_held())
}
/// The work of [`put_back`], also for an end that comes before we have seen all programs.
fn left_behind(keep: &Arc<Keep>, m: &mut memory::Memory) -> usize {
    if keep.is_empty() && m.outputs.values().all(|p| p.less < 0.5) {
        return 0;
    }
    let mut n = 0;
    let mut parts = vec![];
    if let Ok(d) = sys::Devices::new() {
        let outs: Vec<sys::Output> = d.ids().unwrap_or_default().iter().filter_map(|i| d.open(i).ok()).filter(|o| o.allowed).collect();
        let mut sliders = vec![];
        for o in &outs {
            parts.push((o.id.clone(), o.part.clone()));
            for s in o.sessions().unwrap_or_default() {
                let exe = s.exe();
                if let Ok(x) = sys::Slider::new(s, &exe, false, keep.clone()) {
                    // Every one that still has our value, also when its program is silent or its stream stopped.
                    if x.left_behind() && x.original().is_some() {
                        sliders.push((o, x));
                    }
                }
            }
        }
        // The same as when we end normally: first the output down, by what the loudest playing program will rise. Only where somebody hears it.
        let default = if base::lab::lab().output.is_some() { None } else { d.default() };
        for o in &outs {
            let Ok((v, db, _)) = o.volume() else { continue };
            if m.outputs.get(&o.id).and_then(|p| p.handed_back).is_some_and(|(_, to)| (v - to).abs() <= 0.015) {
                continue;
            }
            // When nothing plays there, the programs that are open count: one of them will play next.
            let here = || sliders.iter().filter(|(p, _)| p.id == o.id).map(|(_, x)| x);
            let sounds = |x: &&sys::Slider| x.session.active() && x.peak().is_ok_and(|p| p > 0.0005);
            let rise = here().filter(sounds).filter_map(|x| x.rise()).reduce(f32::max).or_else(|| here().filter_map(|x| x.rise()).reduce(f32::max)).unwrap_or(0.0);
            let less = m.outputs.get(&o.id).map_or(0.0, |p| p.less);
            if less < 0.5 && default.as_ref().is_some_and(|d| *d != o.id) && here().filter(sounds).next().is_none() {
                continue;
            }
            // And whoever begins to play later finds no limit any more.
            let rise = rise.max(less);
            if rise > 0.5 {
                let e = ear::Ear { curve: o.bluetooth && o.hardware, bottom: o.bottom, correction: 0.0 };
                if e.curve { o.set_volume(e.volume(e.down(v) - rise)) } else { o.set_level(db - rise) };
                std::thread::sleep(Duration::from_millis(if o.bluetooth { 300 } else { 25 }));
                let to = o.volume().map_or(v, |x| x.0);
                m.outputs.entry(o.id.clone()).or_default().handed_back = Some((v, to));
            }
        }
        m.outputs.values_mut().for_each(|p| p.less = 0.0);
        n = sliders.iter().filter(|(_, x)| x.give_back()).count();
    }
    n + keep.fix_registry(|o| parts.iter().find(|p| p.0 == o).map(|p| p.1.clone()))
}
