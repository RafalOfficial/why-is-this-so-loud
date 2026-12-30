//! Hears AirPods and Beats and works out what they are doing. It only listens: it never connects, never sends, never asks for a pairing.
//!
//! - [`advert`]: reading one message
//! - [`whose`]: whose they are, over all address changes
//! - [`state`]: what it means: battery, ears, case, warnings
//! - [`keys`]: certainty and exact battery with the person's own keys
//! - [`work`]: these four together, without radio and without a clock
//! - [`listen`] and [`Pods`]: the radio, the clock and the thread
pub mod advert;
mod drain;
mod health;
mod history;
pub mod keys;
mod listen;
mod seen;
pub mod state;
pub mod whose;
pub mod work;

use base::{
    Settings, Shared, Tell, Worker, lab, paths,
    pods::{PodsCmd, PodsEvent, PodsView, Radio},
};
use health::{Do, Health};
use listen::{AdapterWatch, AskRadio, Heard, Listener, RadioWatch};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use work::{Files, Work};

enum In {
    Cmd(PodsCmd),
    Heard(Heard),
    Describe(Sender<Vec<String>>),
    End,
}
impl From<Heard> for In {
    fn from(h: Heard) -> In {
        In::Heard(h)
    }
}

pub struct Pods {
    view: Arc<Shared<PodsView>>,
    to: Sender<In>,
    ended: Receiver<()>,
    worker: Option<Worker>,
}

impl Pods {
    /// Returns at once. Without `lab().real_bluetooth()` the radio is left alone and only [`PodsCmd::Advert`] counts.
    pub fn start(settings: Arc<Settings>, tell: Tell) -> Pods {
        let view = Arc::new(Shared::new(PodsView::default()));
        let (to, from) = channel();
        let (end, ended) = channel();
        let (v, tx, from, settings) = (view.clone(), to.clone(), Mutex::new(from), Mutex::new(settings));
        let heads = Mutex::new(vec![]);
        let worker = Worker::start("pods", move |_| {
            let from = from.lock().unwrap_or_else(|e| e.into_inner());
            run(&from, &tx, &v, &tell, &settings, &heads);
            let _ = end.send(());
        });
        Pods { view, to, ended, worker: Some(worker) }
    }
    pub fn view(&self) -> Arc<PodsView> {
        self.view.get()
    }
    pub fn send(&self, cmd: PodsCmd) {
        let _ = self.to.send(In::Cmd(cmd));
    }
    /// Remembers what it knows. Returns after 3 s at most, even when Windows doesn't answer.
    pub fn stop(mut self) {
        self.end();
    }
    fn end(&mut self) {
        let Some(w) = self.worker.take() else { return };
        let _ = self.to.send(In::End);
        if self.ended.recv_timeout(Duration::from_secs(3)).is_ok() {
            w.join();
        }
    }
    /// Who is on air, one line each, without addresses. For trying things out.
    pub fn describe(&self) -> Vec<String> {
        let (tx, rx) = channel();
        let _ = self.to.send(In::Describe(tx));
        rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default()
    }
}
impl Drop for Pods {
    fn drop(&mut self) {
        self.end();
    }
}

/// Never goes back, also when somebody sets the clock of the PC.
struct Clock(Duration, Instant);
impl Clock {
    fn now(&self) -> Duration {
        self.at(Instant::now())
    }
    fn at(&self, t: Instant) -> Duration {
        self.0 + t.saturating_duration_since(self.1)
    }
}

/// The times in a view, told by the clock of the PC as it is now. Ours began at the start and never jumps, so when Windows puts a wrong
/// clock right, "just now" would otherwise be an hour ago. What is older than this start was saved with the right time.
fn by_the_clock(mut v: PodsView, clock: &Clock, now: Duration) -> PodsView {
    let (began, wall) = (UNIX_EPOCH + clock.0, SystemTime::now());
    let right = |t: SystemTime| if t < began { t } else { wall - (UNIX_EPOCH + now).duration_since(t).unwrap_or_default() };
    v.last_advert = v.last_advert.map(right);
    for p in &mut v.pairs {
        p.heard = p.heard.map(right);
        for b in [&mut p.left, &mut p.right, &mut p.case, &mut p.whole].into_iter().flatten() {
            b.at = right(b.at);
        }
    }
    v
}

/// One life of the worker. After a crash it begins again with what is on disk, the last settings and the last list of headphones.
fn run(from: &Receiver<In>, to: &Sender<In>, view: &Shared<PodsView>, tell: &Tell, settings: &Mutex<Arc<Settings>>, heads: &Mutex<Vec<base::sound::Headset>>) {
    base::win::com();
    let clock = Clock(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default(), Instant::now());
    let start = settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut work = Work::new(start, tell.clone(), Files { seen: Some(paths::seen()), history: Some(paths::history()) });
    work.headsets(clock.now(), &heads.lock().unwrap_or_else(|e| e.into_inner()));

    let real = lab::lab().real_bluetooth();
    let mut health = Health::new(clock.now());
    let (mut listener, mut radio_watch): (Option<Listener>, Option<RadioWatch>) = (None, None);
    let (mut number, mut changed) = (0, Duration::ZERO);
    // When to ask about the radio. An adapter that was just plugged in needs some seconds until it answers.
    let (mut radio, mut ask_at): (AskRadio, Vec<Duration>) = (AskRadio::default(), vec![]);
    let soon = |now: Duration| [0, 2, 6, 15].map(|s| now + Duration::from_secs(s)).to_vec();
    let _adapters = if real {
        ask_at.push(clock.now());
        let tx = to.clone();
        AdapterWatch::start(move || {
            let _ = tx.send(In::Heard(Heard::RadioChanged));
        })
    } else {
        work.radio = Radio::On;
        None
    };

    loop {
        let now = clock.now();
        let mut wait = work.tick(now);
        if real {
            if ask_at.first().is_some_and(|t| now >= *t) {
                if radio.ask(to.clone()) {
                    ask_at.remove(0);
                } else {
                    ask_at[0] = now + Duration::from_secs(3);
                }
            }
            if let Some(t) = ask_at.first() {
                let t = t.saturating_sub(now).max(Duration::from_millis(20));
                wait = Some(wait.map_or(t, |w| w.min(t)));
            }
            if !work.wanted() {
                if listener.take().is_some() {
                    base::say!("pods", "nobody to listen for");
                }
                let radio = health.radio;
                health = Health::new(now);
                health.radio = radio;
            }
            let (what, again) = if work.wanted() { health.check(now, work.expects()) } else { (Do::Nothing, None) };
            let gentle = work.needs_the_radio(listener.as_ref().is_some_and(|l| l.gentle));
            let other_way = listener.as_ref().is_some_and(|l| l.gentle != gentle) && now >= changed + Duration::from_secs(60);
            match what {
                Do::Start => {
                    listener = None;
                    number += 1;
                    match Listener::start(number, gentle, to.clone()) {
                        Ok(l) => {
                            listener = Some(l);
                            health.started(now, true);
                        }
                        Err(e) => {
                            base::say!("pods", "the listener doesn't start: {}", e.message());
                            health.started(now, false);
                        }
                    }
                    continue;
                }
                Do::Stop => listener = None,
                Do::Nothing if other_way && listener.is_some() => {
                    changed = now;
                    number += 1;
                    if let Ok(l) = Listener::start(number, gentle, to.clone()) {
                        listener = Some(l);
                    }
                }
                Do::Nothing => {}
            }
            (work.radio, work.restarts) = (health.radio, health.restarts);
            if let Some(a) = again {
                let a = a.saturating_sub(now).max(Duration::from_millis(20));
                wait = Some(wait.map_or(a, |w| w.min(a)));
            }
        }
        let now = clock.now();
        let (v, new) = work.publish(now);
        view.set(by_the_clock(v, &clock, now));
        if new {
            work.tell(PodsEvent::Changed);
        }

        let first = match wait {
            Some(w) => match from.recv_timeout(w) {
                Ok(x) => x,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match from.recv() {
                Ok(x) => x,
                Err(_) => break,
            },
        };
        // Whatever else has come in is done in one go.
        let mut end = false;
        for x in std::iter::once(first).chain(from.try_iter()) {
            let now = clock.now();
            match x {
                In::Cmd(PodsCmd::Settings(s)) => {
                    *settings.lock().unwrap_or_else(|e| e.into_inner()) = s.clone();
                    work.settings(now, s);
                }
                In::Cmd(PodsCmd::Headsets(h)) => {
                    work.headsets(now, &h);
                    *heads.lock().unwrap_or_else(|e| e.into_inner()) = h;
                }
                In::Cmd(PodsCmd::WePlay { address, playing }) => work.we_play(now, address, playing),
                In::Cmd(PodsCmd::WakeUp) => {
                    health.wake(now);
                    ask_at = soon(now);
                }
                In::Cmd(PodsCmd::Advert { sender, signal, data }) => work.advert(now, sender, signal, &data),
                In::Heard(Heard::Advert { sender, signal, data, at }) => {
                    health.heard(now);
                    work.advert(clock.at(at), sender, signal, &data);
                }
                In::Heard(Heard::Ended { id, why }) => {
                    if listener.as_ref().is_some_and(|l| l.id == id) {
                        base::say!("pods", "Windows ended the listener: {}", why.0);
                        listener = None;
                        health.ended(now);
                        ask_at = soon(now);
                    }
                }
                In::Heard(Heard::RadioChanged) => ask_at = soon(now),
                In::Heard(Heard::RadioIs(r, w)) => {
                    if r != health.radio {
                        base::say!("pods", "radio: {r:?}");
                    }
                    if r == Radio::On {
                        ask_at.clear();
                    }
                    radio_watch = w;
                    health.radio(now, r);
                }
                In::Describe(tx) => {
                    let _ = tx.send(work.describe(now));
                }
                In::End => end = true,
            }
            if end {
                break;
            }
        }
        if end {
            break;
        }
    }
    drop((listener, radio_watch));
    work.save();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_was_just_heard_is_not_from_the_future() {
        // The clock was two hours ahead at the start, and two hours behind.
        let wall = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        for start in [wall + Duration::from_secs(7200), wall - Duration::from_secs(7200)] {
            let clock = Clock(start, Instant::now());
            let mut w = Work::new(Arc::default(), Arc::new(|_: base::Event| {}), Files::default());
            w.advert(clock.now(), 1, -50, &[7, 9, 1, 0x27, 0x20, 0x2B, 0xA6, 0x8F, 0x11, 0, 5]);
            let now = clock.now();
            let heard = by_the_clock(w.publish(now).0, &clock, now).last_advert.unwrap();
            assert!(heard.elapsed().is_ok_and(|e| e < Duration::from_secs(5)), "{heard:?}");
        }
    }
}
