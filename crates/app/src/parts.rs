//! The four parts behind one small trait, so that a made-up one can take the place of each.
use base::{Settings, Tell, loud::*, media::*, pods::*, sound::*};
use std::{
    sync::{Arc, Mutex, MutexGuard, mpsc},
    time::Duration,
};

pub trait Part<V, C>: Send {
    fn view(&self) -> Arc<V>;
    fn send(&self, cmd: C);
    fn stop(self: Box<Self>);
}

enum Now<V, C> {
    /// Not started yet: what is sent meanwhile isn't lost.
    Waiting(Vec<C>),
    Here(Box<dyn Part<V, C>>),
    Gone,
}
/// The place of one part. It can be asked at any time, also before the part is there and after it has ended.
/// Every call into a part returns at once, so nobody waits long for the lock.
pub struct Slot<V, C>(Mutex<Now<V, C>>);
impl<V: Default, C> Default for Slot<V, C> {
    fn default() -> Self {
        Slot(Mutex::new(Now::Waiting(vec![])))
    }
}
impl<V: Default, C> Slot<V, C> {
    fn lock(&self) -> MutexGuard<'_, Now<V, C>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn view(&self) -> Arc<V> {
        match &*self.lock() {
            Now::Here(p) => p.view(),
            _ => Arc::default(),
        }
    }
    pub fn send(&self, cmd: C) {
        match &mut *self.lock() {
            Now::Waiting(w) => w.push(cmd),
            Now::Here(p) => p.send(cmd),
            Now::Gone => {}
        }
    }
    pub fn put(&self, part: Box<dyn Part<V, C>>) {
        let mut now = self.lock();
        match std::mem::replace(&mut *now, Now::Gone) {
            Now::Waiting(w) => {
                w.into_iter().for_each(|c| part.send(c));
                *now = Now::Here(part);
            }
            // We are already ending.
            Now::Here(_) | Now::Gone => part.stop(),
        }
    }
    /// Takes the part out. End it with [`end`].
    pub fn take(&self) -> Option<Box<dyn Part<V, C>>> {
        match std::mem::replace(&mut *self.lock(), Now::Gone) {
            Now::Here(p) => Some(p),
            _ => None,
        }
    }
}

/// Ends a part on a thread of its own, so that one that hangs can't keep us from ending. `false` = it didn't make it in time.
pub fn end<V: 'static, C: 'static>(name: &'static str, part: Option<Box<dyn Part<V, C>>>, most: Duration) -> bool {
    let Some(p) = part else { return true };
    let (done, wait) = mpsc::channel();
    let t = std::thread::Builder::new().name(format!("end {name}")).spawn(move || {
        p.stop();
        let _ = done.send(());
    });
    let ok = t.is_ok() && wait.recv_timeout(most).is_ok();
    if !ok {
        base::say!("app", "{name} didn't end in time");
    }
    ok
}

macro_rules! real {
    ($feature:literal, $name:path, $view:ty, $cmd:ty) => {
        #[cfg(feature = $feature)]
        impl Part<$view, $cmd> for $name {
            fn view(&self) -> Arc<$view> {
                <$name>::view(self)
            }
            fn send(&self, cmd: $cmd) {
                <$name>::send(self, cmd)
            }
            fn stop(self: Box<Self>) {
                <$name>::stop(*self)
            }
        }
    };
}
real!("loud", loud::Loud, LoudView, LoudCmd);
real!("pods", pods::Pods, PodsView, PodsCmd);
real!("sound", sound::Sound, SoundView, SoundCmd);
real!("media", media::Media, MediaView, MediaCmd);

macro_rules! start {
    ($f:ident, $feature:literal, $real:path, $made:path, $view:ty, $cmd:ty) => {
        pub fn $f(settings: Arc<Settings>, tell: Tell, made_up: bool) -> Box<dyn Part<$view, $cmd>> {
            #[cfg(feature = $feature)]
            if !made_up {
                return Box::new(<$real>::start(settings, tell));
            }
            let _ = made_up;
            Box::new(<$made>::start(settings, tell))
        }
    };
}
start!(start_loud, "loud", loud::Loud, crate::standin::Loud, LoudView, LoudCmd);
start!(start_pods, "pods", pods::Pods, crate::standin::Pods, PodsView, PodsCmd);
start!(start_sound, "sound", sound::Sound, crate::standin::Sound, SoundView, SoundCmd);
start!(start_media, "media", media::Media, crate::standin::Media, MediaView, MediaCmd);

/// Which parts are the real ones in this build. For the report and the log.
pub fn real() -> Vec<&'static str> {
    [("loud", cfg!(feature = "loud")), ("pods", cfg!(feature = "pods")), ("sound", cfg!(feature = "sound")), ("media", cfg!(feature = "media"))]
        .into_iter()
        .filter_map(|(n, there)| there.then_some(n))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Note(Arc<Mutex<Vec<i32>>>);
    impl Part<u8, i32> for Note {
        fn view(&self) -> Arc<u8> {
            Arc::new(7)
        }
        fn send(&self, cmd: i32) {
            self.0.lock().unwrap().push(cmd)
        }
        fn stop(self: Box<Self>) {
            self.0.lock().unwrap().push(-1)
        }
    }
    #[test]
    fn nothing_is_lost_before_a_part_is_there() {
        let (got, s) = (Arc::new(Mutex::new(vec![])), Slot::<u8, i32>::default());
        s.send(1);
        assert_eq!(*s.view(), 0);
        s.put(Box::new(Note(got.clone())));
        s.send(2);
        assert_eq!((*s.view(), got.lock().unwrap().clone()), (7, vec![1, 2]));
        // On a full PC its thread may not get a turn for seconds.
        assert!(end("note", s.take(), Duration::from_secs(60)));
        s.send(3);
        s.put(Box::new(Note(got.clone())));
        assert_eq!((*s.view(), got.lock().unwrap().clone()), (0, vec![1, 2, -1, -1]));
    }
    #[test]
    fn a_part_that_hangs_does_not_keep_us() {
        struct Hangs;
        impl Part<u8, i32> for Hangs {
            fn view(&self) -> Arc<u8> {
                Arc::new(0)
            }
            fn send(&self, _: i32) {}
            fn stop(self: Box<Self>) {
                std::thread::sleep(Duration::from_secs(60))
            }
        }
        let t = std::time::Instant::now();
        assert!(!end::<u8, i32>("hangs", Some(Box::new(Hangs)), Duration::from_millis(100)));
        assert!(t.elapsed() < Duration::from_secs(30), "it waited for the part");
    }
}
