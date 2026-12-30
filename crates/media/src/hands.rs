//! Threads for calls that can hang for seconds. A few always stand ready, with high priority: on a busy PC a new thread would first
//! wait for its turn, and pausing has to be quick while a game keeps every core busy. When all of them hang, another one starts.
use base::win;
use std::sync::{
    Arc, Mutex, Weak,
    mpsc::{Sender, channel},
};
use windows::Win32::System::Threading::*;

type Job = Box<dyn FnOnce() + Send>;
type Idle = Mutex<Vec<Sender<Job>>>;

/// They end when this is dropped, each as soon as its last call comes back.
pub struct Hands(Arc<Idle>);

const READY: usize = 3;

impl Hands {
    pub fn new() -> Hands {
        let h = Hands(Default::default());
        (0..READY).for_each(|_| h.more(None));
        h
    }
    /// Never waits.
    pub fn run(&self, f: impl FnOnce() + Send + 'static) {
        let mut job: Job = Box::new(f);
        while let Some(h) = lock(&self.0).pop() {
            match h.send(job) {
                Ok(()) => return,
                Err(e) => job = e.0,
            }
        }
        self.more(Some(job));
    }
    fn more(&self, first: Option<Job>) {
        let idle = Arc::downgrade(&self.0);
        let _ = std::thread::Builder::new().name("media hand".into()).stack_size(256 * 1024).spawn(move || work(idle, first));
    }
}
impl Default for Hands {
    fn default() -> Self {
        Self::new()
    }
}
fn lock(i: &Idle) -> std::sync::MutexGuard<'_, Vec<Sender<Job>>> {
    i.lock().unwrap_or_else(|e| e.into_inner())
}
fn work(idle: Weak<Idle>, first: Option<Job>) {
    win::com();
    hurry();
    if let Some(j) = first {
        j();
    }
    loop {
        let (tx, rx) = channel();
        {
            let Some(i) = idle.upgrade() else { return };
            let mut i = lock(&i);
            if i.len() >= READY {
                return;
            }
            i.push(tx);
        }
        match rx.recv() {
            Ok(j) => j(),
            Err(_) => return,
        }
    }
}
/// For threads that work for microseconds and then sleep.
pub fn hurry() {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn hanging_calls_don_t_hold_up_the_next_one() {
        let h = Hands::new();
        let (tx, rx) = channel();
        let (end, wait) = channel::<()>();
        let wait = Arc::new(Mutex::new(wait));
        for _ in 0..8 {
            let w = wait.clone();
            h.run(move || drop(w.lock().map(|w| w.recv())));
        }
        for i in 0..20 {
            let tx = tx.clone();
            h.run(move || {
                let _ = tx.send(i);
            });
        }
        let mut got: Vec<i32> = (0..20).map(|_| rx.recv_timeout(Duration::from_secs(10)).unwrap()).collect();
        got.sort();
        assert_eq!(got, (0..20).collect::<Vec<_>>());
        drop(end);
        std::thread::sleep(Duration::from_millis(300));
        assert!(lock(&h.0).len() <= READY);
    }
}
