//! Threads that talk to each other.
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};

/// One thread writes it, everybody reads the newest whole value without waiting.
pub struct Shared<T>(RwLock<Arc<T>>);
impl<T> Shared<T> {
    pub fn new(v: T) -> Self {
        Shared(RwLock::new(Arc::new(v)))
    }
    pub fn get(&self) -> Arc<T> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn set(&self, v: T) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(v);
    }
}
impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

/// A thread that is started again when it crashes. `f` gets the number of the start, beginning with 0, and ends the worker by returning.
pub struct Worker(Option<std::thread::JoinHandle<()>>);
impl Worker {
    pub fn start(name: &'static str, mut f: impl FnMut(u32) + Send + 'static) -> Worker {
        Worker(Some(
            std::thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    let mut n = 0;
                    loop {
                        let t = Instant::now();
                        match catch_unwind(AssertUnwindSafe(|| f(n))) {
                            Ok(()) => return,
                            Err(e) => {
                                let why = e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                                crate::say!(name, "crashed and starts again: {why}");
                                n += 1;
                                // Crashing at once every time must not eat the processor.
                                if t.elapsed() < Duration::from_secs(10) {
                                    std::thread::sleep(Duration::from_millis((200u64 << n.min(8)).min(30_000)));
                                }
                            }
                        }
                    }
                })
                .expect("Windows gives us no thread"),
        ))
    }
    /// Waits until the worker has ended by itself. Tell it to stop first.
    pub fn join(mut self) {
        if let Some(h) = self.0.take() {
            let _ = h.join();
        }
    }
}
