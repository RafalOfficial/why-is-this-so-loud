//! The settings have one owner: this. Everybody reads the newest ones, a change reaches every part at once and the file half a second later.
use crate::texts;
use base::Settings;
use std::{
    path::Path,
    sync::{Arc, Condvar, Mutex, RwLock},
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_millis(500);

type Told = Box<dyn Fn(&Arc<Settings>) + Send + Sync>;
struct Inner {
    now: RwLock<Arc<Settings>>,
    /// Changes one after the other, so that nobody hears of an older one last.
    order: Mutex<()>,
    told: Told,
    /// When the oldest thing that isn't in the file yet was last changed, and whether a thread is on it.
    due: Mutex<(Option<Instant>, bool)>,
    end: Condvar,
    /// One writes after the other, and each takes what is newest then. At the end of the program two of them can be at it.
    writing: Mutex<()>,
    save: Box<dyn Fn(&Settings) -> std::io::Result<()> + Send + Sync>,
    /// What is in the file.
    saved: Mutex<Arc<Settings>>,
    failed: Box<dyn Fn(Option<String>) + Send + Sync>,
}
pub struct Store(Arc<Inner>);

impl Store {
    /// `told` hears of every change. `failed` hears when the file can't be written, and `None` when it works again.
    pub fn new(
        s: Settings,
        told: impl Fn(&Arc<Settings>) + Send + Sync + 'static,
        save: impl Fn(&Settings) -> std::io::Result<()> + Send + Sync + 'static,
        failed: impl Fn(Option<String>) + Send + Sync + 'static,
    ) -> Store {
        let s = Arc::new(s);
        Store(Arc::new(Inner {
            saved: Mutex::new(s.clone()),
            now: RwLock::new(s),
            order: Mutex::default(),
            told: Box::new(told),
            due: Mutex::default(),
            end: Condvar::new(),
            writing: Mutex::default(),
            save: Box::new(save),
            failed: Box::new(failed),
        }))
    }
    pub fn get(&self) -> Arc<Settings> {
        self.0.now.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    /// `true` = something is different now.
    pub fn change(&self, f: &mut dyn FnMut(&mut Settings)) -> bool {
        let _one = self.0.order.lock().unwrap_or_else(|e| e.into_inner());
        let old = self.get();
        let mut new = (*old).clone();
        f(&mut new);
        let new = new.checked();
        if new == *old {
            return false;
        }
        let new = Arc::new(new);
        *self.0.now.write().unwrap_or_else(|e| e.into_inner()) = new.clone();
        (self.0.told)(&new);
        self.later();
        true
    }
    fn later(&self) {
        let mut due = self.0.due.lock().unwrap_or_else(|e| e.into_inner());
        due.0 = Some(Instant::now() + WAIT);
        if due.1 {
            return;
        }
        // The thread only lives until everything is written.
        let me = self.0.clone();
        due.1 = std::thread::Builder::new().name("settings".into()).stack_size(256 << 10).spawn(move || me.work()).is_ok();
    }
    /// Writes what isn't written yet, at once. For the end of the program.
    pub fn flush(&self) {
        let open = self.0.due.lock().unwrap_or_else(|e| e.into_inner()).0.take();
        if open.is_some() {
            self.0.write();
        }
        self.0.end.notify_all();
    }
}
impl Inner {
    fn write(&self) -> bool {
        let _one = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let s = self.now.read().unwrap_or_else(|e| e.into_inner()).clone();
        match (self.save)(&s) {
            Ok(()) => {
                let old = std::mem::replace(&mut *self.saved.lock().unwrap_or_else(|e| e.into_inner()), s.clone());
                let new = different(&old, &s);
                if !new.is_empty() {
                    base::say!("settings", "changed: {}", new.join(", "));
                }
                true
            }
            Err(e) => {
                base::say!("settings", "couldn't be saved: {e}");
                false
            }
        }
    }
    fn work(&self) {
        let mut fails = 0u32;
        let mut due = self.due.lock().unwrap_or_else(|e| e.into_inner());
        while let Some(at) = due.0 {
            let now = Instant::now();
            if at > now {
                due = self.end.wait_timeout(due, at - now).unwrap_or_else(|e| e.into_inner()).0;
                continue;
            }
            due.0 = None;
            drop(due);
            let ok = self.write();
            due = self.due.lock().unwrap_or_else(|e| e.into_inner());
            if ok {
                if std::mem::take(&mut fails) >= 3 {
                    (self.failed)(None);
                }
            } else {
                fails += 1;
                if fails == 3 {
                    (self.failed)(Some(texts::cant_save()));
                }
                // Something newer may be waiting already, with its own time.
                due.0.get_or_insert(Instant::now() + Duration::from_secs((1 << fails.min(6)) as u64));
            }
        }
        due.1 = false;
    }
}

/// Which settings are different, for the log. The value only of switches and numbers: the others hold names of devices and people.
fn different(old: &Settings, new: &Settings) -> Vec<String> {
    use serde_json::Value::{self, Bool, Null, Number, Object};
    let all = |s: &Settings| serde_json::to_value(s).unwrap_or_default();
    let (old, new) = (all(old), all(new));
    let mut v = vec![];
    let mut put = |name: String, x: &Value| {
        v.push(match x {
            Number(n) => format!("{name} {}", (n.as_f64().unwrap_or(0.0) * 100.0).round() / 100.0),
            Bool(_) | Null => format!("{name} {x}"),
            _ => name,
        })
    };
    for (k, x) in new.as_object().into_iter().flatten().filter(|(k, x)| old[*k] != **x) {
        match x {
            // By device, by headphones, by program: nothing more about these.
            Object(all) if !["outputs", "pairs", "programs"].contains(&k.as_str()) => all.iter().filter(|(n, y)| old[k][*n] != **y).for_each(|(n, y)| put(format!("{k}.{n}"), y)),
            _ => put(k.clone(), x),
        }
    }
    v
}

/// Checks a file before anything of it is taken over (10.5).
pub fn from_file(p: &Path) -> Result<Settings, String> {
    if std::fs::metadata(p).is_ok_and(|m| m.len() > 8_000_000) {
        return Err(texts::not_ours());
    }
    let t = std::fs::read_to_string(p).map_err(|_| texts::unreadable())?;
    // Any JSON would do for `Settings`, because missing things get their default. So it has to look like ours.
    let ours = serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).is_ok_and(|v| v.get("loud").is_some() && v.get("pods").is_some());
    if !ours {
        return Err(texts::not_ours());
    }
    Settings::from_text(&t).map_err(|e| {
        base::say!("settings", "a file wasn't taken over: {e}");
        texts::damaged()
    })
}

/// The settings for a file that people pass around: without the keys of the headphones, and without places on this disk.
pub fn to_share(s: &Settings) -> Settings {
    let mut s = s.clone();
    for p in s.pairs.values_mut() {
        (p.identity_key, p.battery_key, p.picture) = (None, None, None);
    }
    s
}
/// Settings from a file, on top of the ones in use: what such a file leaves out stays as it is here.
pub fn take_over(old: &Settings, mut new: Settings) -> Settings {
    // The limit isn't in such a file, because every output is loud in its own way. Whoever has picked one here doesn't have to do it again,
    // and nobody is done with it only because they were on another PC. What was found once stays found.
    new.set_up = old.set_up;
    new.look.pigeon_found |= old.look.pigeon_found;
    // A file can come from anybody. A picture is a place on a disk, or on somebody's server, so none is ever taken from it.
    new.pairs.values_mut().for_each(|p| p.picture = None);
    for (address, had) in &old.pairs {
        let p = new.pairs.entry(address.clone()).or_insert_with(|| had.clone());
        p.identity_key = p.identity_key.take().or_else(|| had.identity_key.clone());
        p.battery_key = p.battery_key.take().or_else(|| had.battery_key.clone());
        p.picture = had.picture.clone();
    }
    new
}

/// Everything as at the start, so the first run comes again. Only what isn't a switch stays: names, pictures and keys of the headphones,
/// what somebody has found, and whether we start with Windows, until the first run asks for it.
pub fn fresh(old: &Settings) -> Settings {
    let mut s = Settings { pairs: old.pairs.clone(), ..Settings::fresh() };
    s.app.start_with_windows = old.app.start_with_windows;
    (s.look.pigeon_found, s.look.pigeon, s.look.pigeon_glasses) = (old.look.pigeon_found, old.look.pigeon, old.look.pigeon_glasses);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    type Written = Arc<Mutex<Vec<f32>>>;
    fn store(fail: Arc<AtomicU32>) -> (Store, Written, Written, Arc<Mutex<Vec<Option<String>>>>) {
        let (told, saved, failed) = (Written::default(), Written::default(), Arc::new(Mutex::new(vec![])));
        let (a, b, c) = (told.clone(), saved.clone(), failed.clone());
        let s = Store::new(
            Settings::default(),
            move |s| a.lock().unwrap().push(s.loud.target),
            move |s| {
                if fail.load(SeqCst) > 0 {
                    fail.fetch_sub(1, SeqCst);
                    return Err(std::io::Error::other("full"));
                }
                b.lock().unwrap().push(s.loud.target);
                Ok(())
            },
            move |t| c.lock().unwrap().push(t),
        );
        (s, told, saved, failed)
    }
    /// Waits until it's true. A full processor makes everything late, but not wrong.
    fn soon(ok: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(20);
        while !ok() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        ok()
    }
    #[test]
    fn many_changes_are_told_at_once_and_saved_together() {
        let (s, told, saved, _) = store(Arc::default());
        for t in [-20.0, -21.0, -22.0] {
            assert!(s.change(&mut |s| s.loud.target = t));
        }
        assert!(!s.change(&mut |s| s.loud.target = -22.0), "nothing new");
        assert_eq!((told.lock().unwrap().clone(), saved.lock().unwrap().len()), (vec![-20.0, -21.0, -22.0], 0));
        assert!(soon(|| !saved.lock().unwrap().is_empty()));
        assert_eq!(saved.lock().unwrap().clone(), vec![-22.0]);
        // The thread is gone by then, and a new change starts a new one.
        s.change(&mut |s| s.loud.target = -23.0);
        s.flush();
        assert_eq!(saved.lock().unwrap().clone(), vec![-22.0, -23.0]);
        s.flush();
        assert_eq!(saved.lock().unwrap().len(), 2);
    }
    /// The program ends while the thread is still writing the change before the last one.
    #[test]
    fn the_newest_is_written_last() {
        let (busy, saved) = (Arc::new(AtomicU32::new(0)), Written::default());
        let (a, b) = (busy.clone(), saved.clone());
        let slow = move |s: &Settings| {
            if a.fetch_add(1, SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(400));
            }
            b.lock().unwrap().push(s.loud.target);
            Ok(())
        };
        let s = Store::new(Settings::default(), |_| {}, slow, |_| {});
        s.change(&mut |s| s.loud.target = -20.0);
        assert!(soon(|| busy.load(SeqCst) == 1));
        s.change(&mut |s| s.loud.target = -21.0);
        s.flush();
        assert!(soon(|| saved.lock().unwrap().len() == 2));
        assert_eq!(saved.lock().unwrap().clone(), vec![-20.0, -21.0]);
    }
    #[test]
    fn the_log_says_what_was_changed_and_no_names() {
        let old = Settings::default();
        let mut new = old.clone();
        (new.set_up, new.loud.target, new.sound.gentle_start, new.sound.mic) = (true, -21.55, None, Some("desk microphone".into()));
        new.pairs.insert("001122334455".into(), base::settings::Pair { name: Some("Mine alone".into()), ..Default::default() });
        new.loud.night.on = true;
        let mut said = different(&old, &new);
        said.sort();
        assert_eq!(said, ["loud.night", "loud.target -21.55", "pairs", "set_up true", "sound.gentle_start null", "sound.mic"]);
        assert!(different(&new, &new).is_empty());
    }
    #[test]
    fn what_is_out_of_range_is_put_right() {
        let (s, ..) = store(Arc::default());
        s.change(&mut |s| s.loud.target = -300.0);
        assert_eq!(s.get().loud.target, -40.0);
    }
    #[test]
    fn a_full_disk_is_tried_again() {
        let (s, _, saved, _) = store(Arc::new(AtomicU32::new(1)));
        let t = Instant::now();
        s.change(&mut |s| s.loud.target = -20.0);
        assert!(soon(|| !saved.lock().unwrap().is_empty()));
        assert_eq!(saved.lock().unwrap().clone(), vec![-20.0]);
        assert!(t.elapsed() > Duration::from_secs(2), "not without a pause");
    }
    #[test]
    fn only_our_own_files_are_loaded() {
        let d = std::env::temp_dir().join(format!("wits-store-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.json");
        for (text, ok) in [("{}", false), ("{\"version\": 3}", false), ("no", false), (r#"{"loud":{"target":-20},"pods":{}}"#, true), (r#"{"loud":{"target":"x","guard":false},"pods":{}}"#, true)] {
            std::fs::write(&p, text).unwrap();
            assert_eq!(from_file(&p).is_ok(), ok, "{text}");
        }
        assert!(from_file(&d.join("none.json")).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn a_shared_file_has_no_keys_and_loading_it_loses_none() {
        use base::settings::Pair;
        let mut mine = Settings { set_up: true, ..Default::default() };
        mine.loud.target = -18.0;
        mine.pairs.insert("A".into(), Pair { name: Some("Mine".into()), identity_key: Some("11".into()), battery_key: Some("22".into()), picture: Some("C:\\Users\\me\\a.png".into()), ..Default::default() });
        mine.pairs.insert("B".into(), Pair { identity_key: Some("33".into()), ..Default::default() });
        let mut shared = to_share(&mine);
        assert!(!shared.to_text().contains("11") && !shared.to_text().contains("22") && !shared.to_text().contains("Users"));
        assert_eq!((shared.loud.target, shared.pairs["A"].name.as_deref()), (-18.0, Some("Mine")));
        // Back again, with a new name and without the second pair.
        shared.set_up = false;
        shared.pairs.remove("B");
        shared.pairs.get_mut("A").unwrap().name = Some("New".into());
        let back = take_over(&mine, shared);
        assert_eq!(back.pairs["A"], Pair { name: Some("New".into()), ..mine.pairs["A"].clone() });
        assert!(back.set_up && back.pairs["B"] == mine.pairs["B"]);
        // On a new PC the file brings no limit, so it still has to be picked there.
        let new = take_over(&Settings::default(), to_share(&mine));
        assert!(!new.set_up && new.loud.target == -18.0);
        // A place on somebody's server would be opened with the next card, and Windows would offer it the person's sign-in.
        let mut evil = to_share(&mine);
        for a in ["A", "C"] {
            evil.pairs.entry(a.into()).or_default().picture = Some("\\\\server\\x.png".into());
        }
        let back = take_over(&mine, evil);
        assert_eq!((back.pairs["A"].picture.as_deref(), back.pairs["C"].picture.as_deref()), (Some(Path::new("C:\\Users\\me\\a.png")), None));
    }
    #[test]
    fn a_reset_keeps_what_belongs_to_the_person() {
        let mut s = Settings { set_up: true, ..Default::default() };
        (s.loud.target, s.app.start_with_windows) = (-18.0, Some(false));
        s.pairs.insert("A".into(), base::settings::Pair { name: Some("Mine".into()), ..Default::default() });
        (s.look.pigeon_found, s.look.pigeon, s.look.pigeon_glasses, s.look.floating_fox) = (true, true, false, true);
        let f = fresh(&s);
        assert!(!f.set_up && f.pairs.len() == 1 && f.loud.target == -24.0 && f.app.start_with_windows == Some(false));
        assert!(f.look.pigeon_found && f.look.pigeon && !f.look.pigeon_glasses && !f.look.floating_fox);
        // A file from before that day doesn't take it away.
        assert!(take_over(&s, Settings::default()).look.pigeon_found);
    }
}
