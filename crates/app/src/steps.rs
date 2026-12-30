//! What the start is busy with. If a step takes longer than two seconds, the log gets its name, also when it never ends.
use base::say;
use std::{
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

const LONG: Duration = Duration::from_secs(2);

/// Runs one step of the start on this thread.
pub fn step<T>(what: &'static str, f: impl FnOnce() -> T) -> T {
    // The witness only looks at the clock. It's gone as soon as the step is done.
    static WITNESS: Mutex<Option<mpsc::Sender<(&'static str, Instant, mpsc::Receiver<()>)>>> = Mutex::new(None);
    let (over, wait) = mpsc::channel::<()>();
    let mut w = WITNESS.lock().unwrap_or_else(|e| e.into_inner());
    let job = (what, Instant::now(), wait);
    let lost = match &*w {
        Some(tx) => tx.send(job).err().map(|e| e.0),
        None => Some(job),
    };
    if let Some(job) = lost {
        let (tx, rx) = mpsc::channel::<(&'static str, Instant, mpsc::Receiver<()>)>();
        let _ = tx.send(job);
        let spawned = std::thread::Builder::new().name("witness".into()).stack_size(128 << 10).spawn(move || {
            // Steps of two threads can overlap. Each gets its own patience, one after the other is good enough.
            while let Ok((what, began, over)) = rx.recv_timeout(Duration::from_secs(5)) {
                if over.recv_timeout(LONG.saturating_sub(began.elapsed())) == Err(mpsc::RecvTimeoutError::Timeout) {
                    say!("app", "the start hangs at: {what}");
                    let done = over.recv_timeout(Duration::from_secs(120)) != Err(mpsc::RecvTimeoutError::Timeout);
                    say!("app", "{what} {} {:.1} s", if done { "took" } else { "still isn't done after" }, began.elapsed().as_secs_f32());
                }
            }
        });
        *w = spawned.is_ok().then_some(tx);
    }
    drop(w);
    let r = f();
    drop(over);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_long_step_is_written_down_while_it_hangs() {
        let said = |t: &str| base::log::recent().iter().any(|l| l.contains(t));
        assert_eq!(step("something quick", || 5), 5);
        // On a busy PC the witness comes late, so wait for it as long as it takes.
        let soon = |t: &str| (0..600).any(|_| said(t) || { std::thread::sleep(Duration::from_millis(50)); false });
        let (go, on) = mpsc::channel::<()>();
        let t = std::thread::spawn(move || step("something slow", || on.recv().is_ok()));
        assert!(soon("hangs at: something slow") && !said("something slow took"));
        drop(go);
        t.join().unwrap();
        assert!(soon("something slow took") && !said("something quick"));
    }
}
