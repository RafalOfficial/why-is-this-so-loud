//! The person's own sliders, kept safe while ours are in place.
//!
//! Windows remembers a slider in three places: the running session, the sound service's memory for the next start of the
//! program, and the registry for after a restart of the PC. What is ours must never stay in any of them:
//!
//! - Before the first change the original goes into `sliders.now`, a file that is mapped into memory. Every change of ours is
//!   noted there first. That costs nothing, and Windows keeps the note even when we are killed in the same moment.
//! - `original-volumes.json` holds the same for people to read, written whole each time a program comes or goes.
//! - A session that ends gets its original back through the handle we still hold, so the next start of the program has it.
//! - Windows writes a slider into the registry 5 s after its last change. The original is written over it right after that.
use crate::store;
use base::paths;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    os::windows::io::AsRawHandle,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU32, Ordering::*},
    },
    time::{Duration, SystemTime},
};
use windows::Win32::{Foundation::*, System::Memory::*};

const SLOTS: usize = 128;
const SLOT: usize = 2048;
/// The numbers of a slot, with room for more. The name of the session follows, and at the end are the values we wrote lately.
const HEAD: usize = 128;
const PAST: usize = 60;
const TEXT: usize = SLOT - HEAD - PAST * 4;
const MAGIC: u32 = 0x3343_4C57;

/// A slider and whether it is muted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub volume: f32,
    pub mute: bool,
}

/// Somebody who pulls a slider down to 0 % wants silence, not another loudness. Such a slider stays where it is.
pub fn silenced(volume: f32) -> bool {
    volume < 0.001
}
/// Below this many dB a slider is shut. Ours can be far down when Windows' volume is high, and a voice program takes another 14 dB off:
/// that is still a place and no silence.
pub const SHUT: f32 = -94.0;
/// The lowest place of ours.
const LOWEST: f32 = 3e-5;
/// Two sliders are the same. Windows keeps them exactly.
pub fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}
/// Mixers know only these, and set them exactly.
fn whole_percent(v: f32) -> bool {
    (v * 100.0 - (v * 100.0).round()).abs() < 0.0005
}
/// The value we really write. People set whole percents, and 100 % is what every new program has. Ours are never a whole percent,
/// so that nobody's own choice can look like something we left behind. The difference is a few thousandths of a dB.
pub fn recognizable(v: f32) -> f32 {
    let v = v.clamp(0.0, 0.9996);
    let whole = (v * 100.0).round() / 100.0;
    if whole == 0.0 {
        // Exactly 0 is the only one down there that people know.
        v.max(LOWEST)
    } else if (v - whole).abs() >= 0.0002 {
        v
    } else if whole >= 1.0 || v < whole && whole > 0.0 {
        whole - 0.0004
    } else {
        whole + 0.0004
    }
}
/// The part of an instance name that Windows remembers the slider by: output, exe path and session number.
pub fn identity(instance: &str) -> &str {
    instance.rfind("|1%b").or(instance.rfind('|').filter(|i| instance[*i..].starts_with("|1"))).map(|i| &instance[..i]).unwrap_or(instance)
}
/// The exe path in there, as Windows' core writes it: `\Device\HarddiskVolume3\…\name.exe`.
pub fn exe_path(id: &str) -> &str {
    let from = id.find('|').map(|i| i + 1).unwrap_or(0);
    let rest = &id[from..];
    &rest[..rest.find("%b").unwrap_or(rest.len())]
}
fn output_of(id: &str) -> &str {
    id.split('|').next().unwrap_or(id)
}

/// A slot is free, in use, or its original is back. The last ones stay as knowledge until their place is needed: a program that
/// restarts at once can be born with our value, from Windows' memory, a moment after we have given the old session its own back.
const FREE: u32 = 0;
const USED: u32 = 1;
const BACK: u32 = 2;
/// Windows notes a slider for the next start of the program when it hasn't moved for 5 s, and when a session ends.
const NOTED: u32 = 4800;
/// Nobody talks for longer than this without a pause. What was held down before that has been forgotten, not let go.
const TALK: u32 = 600_000;
/// So long a voice program may take to bring the others up again.
const LET_GO: u32 = 2000;

#[repr(C)]
struct Raw {
    state: AtomicU32,
    volume: AtomicU32,
    mute: AtomicU32,
    /// The last two values we wrote, 0 = none yet. Two, because we can be killed between the note and the change.
    left: [AtomicU32; 2],
    /// 0 and 1 = we muted or unmuted it, 2 = we never touched that.
    left_mute: AtomicU32,
    len: AtomicU32,
    /// The program was gone before it could get its slider back.
    gone: AtomicU32,
    /// Where the loudness alone wants the slider, in dB: without a cut, hush or anything else that is over in a moment.
    place: AtomicU32,
    /// When it last moved, in ms since the start of the PC, and the values that stood long enough for Windows to note them. A
    /// second process of the program is born with the newest of them, also when the first one has moved on.
    moved: AtomicU32,
    noted: [AtomicU32; 4],
    /// Counts up, to find the oldest slot.
    turn: AtomicU32,
    /// How many values went into `Map::past`.
    count: AtomicU32,
    /// Where a voice program holds it down right now, 0 = nowhere, and when that began or ended.
    held: AtomicU32,
    held_at: AtomicU32,
}
const _: () = assert!(size_of::<Raw>() <= HEAD);

/// The mapped file. It is closed by Windows when we end, however that happens.
/// The file stays open so that nobody else can write to it: two of us would take each other's values for the person's.
struct Map(*mut u8, #[allow(dead_code)] std::fs::File);
unsafe impl Send for Map {}
unsafe impl Sync for Map {}
impl Map {
    fn open(path: &Path) -> Option<Map> {
        use std::os::windows::fs::OpenOptionsExt;
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(1).open(path).ok()?;
        let size = (SLOT * (SLOTS + 1)) as u64;
        if f.metadata().ok()?.len() != size {
            f.set_len(0).ok()?;
            f.set_len(size).ok()?;
        }
        unsafe {
            let m = CreateFileMappingW(HANDLE(f.as_raw_handle()), None, PAGE_READWRITE, 0, 0, None).ok()?;
            let p = MapViewOfFile(m, FILE_MAP_ALL_ACCESS, 0, 0, 0);
            let _ = CloseHandle(m);
            if p.Value.is_null() {
                return None;
            }
            let map = Map(p.Value as *mut u8, f);
            let magic = &*(map.0 as *const AtomicU32);
            if magic.load(Relaxed) != MAGIC {
                std::ptr::write_bytes(map.0, 0, size as usize);
                magic.store(MAGIC, Release);
            }
            Some(map)
        }
    }
    fn raw(&self, i: usize) -> &Raw {
        unsafe { &*(self.0.add(SLOT * (i + 1)) as *const Raw) }
    }
    /// The last values we wrote, in no order, 0 = none yet. A slider on its way writes a hundred in a second, and Windows gives the next
    /// process of the program the one from the moment in which a session ended. We hear of both a moment later.
    fn past(&self, i: usize) -> &[AtomicU32; PAST] {
        unsafe { &*(self.0.add(SLOT * (i + 2) - PAST * 4) as *const [AtomicU32; PAST]) }
    }
    fn text(&self, i: usize) -> String {
        let n = (self.raw(i).len.load(Acquire) as usize).min(TEXT);
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(self.0.add(SLOT * (i + 1) + HEAD), n)).to_string() }
    }
    fn set_text(&self, i: usize, t: &str) {
        let n = t.len().min(TEXT);
        unsafe { std::ptr::copy_nonoverlapping(t.as_ptr(), self.0.add(SLOT * (i + 1) + HEAD), n) };
        self.raw(i).len.store(n as u32, Release);
    }
}
impl Drop for Map {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.0 as *mut _ });
        }
    }
}

/// One line of `original-volumes.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Line {
    pub session: String,
    pub original: Own,
    /// What we left it at, when this was written.
    pub ours: [f32; 2],
    #[serde(default)]
    pub ours_mute: Option<bool>,
}
/// A slider of the same program in Windows' registry, as it was before we touched the program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    pub key: String,
    pub exe: String,
    pub own: Own,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    about: String,
    sessions: Vec<Line>,
    stored: Vec<Stored>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(usize);

#[derive(Default)]
struct Inner {
    /// Sessions of this run. The other used slots were left behind by a former one.
    live: Vec<bool>,
    stored: Vec<Stored>,
    /// Everything in Windows' registry with a slider, as it was when we started.
    before: Vec<store::Entry>,
    /// Where to find an entry in the registry, by the hash of its name.
    keys: HashMap<u64, String>,
}
/// Ms since the start of the PC. It wraps around after 49 days, which only means one note too many.
fn clock() -> u32 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount() }
}
fn hash(id: &str) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    id.to_lowercase().hash(&mut h);
    h.finish()
}
/// `{0.0.0.00000000}.{…}|\Device\…` becomes `{2}.\\?\usb#…|\Device\…`, the way the registry writes it.
fn registry_name(instance: &str, part: &str) -> String {
    let id = identity(instance);
    format!("{part}{}", id.find('|').map_or("", |i| &id[i..]))
}

pub struct Keep {
    map: Map,
    inner: Mutex<Inner>,
    started: SystemTime,
    /// The readable file is older than the slots.
    pub dirty: AtomicBool,
}

impl Keep {
    /// Opens the notes. What a former run left behind stays there until its program comes back or `put_back` has fixed it.
    /// `None` when somebody else has them open, after `wait`: a former run that is still ending, or the app itself.
    pub fn open(wait: Duration) -> Option<Arc<Keep>> {
        let t = std::time::Instant::now();
        let map = loop {
            if let Some(m) = Map::open(&now_file()) {
                break m;
            }
            if t.elapsed() >= wait {
                base::say!("loud", "the notes about sliders are in use");
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let k = Keep { map, inner: Mutex::new(Inner { live: vec![false; SLOTS], ..Default::default() }), started: SystemTime::now(), dirty: AtomicBool::new(false) };
        // After a power cut the mapped file may be older than the readable one.
        let book = book();
        k.lock().stored = book.stored;
        for l in book.sessions {
            if (0..SLOTS).all(|i| k.map.raw(i).state.load(Acquire) == FREE || k.map.text(i) != l.session) {
                let i = k.free(&k.lock());
                if let Some(i) = i {
                    k.fill(i, &l.session, l.original, if l.ours[0] > 0.0 { l.ours[0] } else { l.original.volume });
                    let r = k.map.raw(i);
                    r.left[0].store(l.ours[0].to_bits(), Relaxed);
                    r.left[1].store(l.ours[1].to_bits(), Relaxed);
                    r.left_mute.store(l.ours_mute.map_or(2, |m| m as u32), Relaxed);
                }
            }
        }
        Some(Arc::new(k))
    }
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn used(&self) -> impl Iterator<Item = usize> + '_ {
        (0..SLOTS).filter(|i| self.map.raw(*i).state.load(Acquire) == USED)
    }
    /// Also the ones that were given back.
    fn known(&self) -> impl Iterator<Item = usize> + '_ {
        (0..SLOTS).filter(|i| self.map.raw(*i).state.load(Acquire) != FREE)
    }
    /// A place for a new session: an empty one, else the oldest that isn't needed any more.
    fn free(&self, inner: &Inner) -> Option<usize> {
        let state = |i: &usize| self.map.raw(*i).state.load(Acquire);
        let turn = |i: &usize| self.map.raw(*i).turn.load(Relaxed);
        (0..SLOTS)
            .find(|i| state(i) == FREE)
            .or_else(|| (0..SLOTS).filter(|i| state(i) == BACK).min_by_key(turn))
            .or_else(|| (0..SLOTS).filter(|i| !inner.live[*i]).min_by_key(turn))
    }
    /// `now` is where the slider stands. When that isn't the person's own value, it's one of ours.
    fn fill(&self, i: usize, instance: &str, own: Own, now: f32) {
        let r = self.map.raw(i);
        let ours = if same(own.volume, now) { 0 } else { now.to_bits() };
        r.state.store(FREE, Release);
        r.volume.store(own.volume.to_bits(), Relaxed);
        r.mute.store(own.mute as u32, Relaxed);
        r.left.iter().chain(&r.noted).for_each(|l| l.store(ours, Relaxed));
        self.map.past(i).iter().chain([&r.count, &r.held, &r.held_at]).for_each(|l| l.store(0, Relaxed));
        r.left_mute.store(2, Relaxed);
        r.gone.store(0, Relaxed);
        r.place.store(now.to_bits(), Relaxed);
        r.moved.store(clock(), Relaxed);
        self.newest(i);
        self.map.set_text(i, instance);
        r.state.store(USED, Release);
    }
    fn newest(&self, i: usize) {
        self.map.raw(i).turn.store((0..SLOTS).map(|i| self.map.raw(i).turn.load(Relaxed)).max().unwrap_or(0).wrapping_add(1), Relaxed);
    }
    fn own(&self, i: usize) -> Own {
        let r = self.map.raw(i);
        Own { volume: f32::from_bits(r.volume.load(Relaxed)), mute: r.mute.load(Relaxed) == 1 }
    }
    /// Every value that is noted as ours.
    fn values(&self, i: usize) -> impl Iterator<Item = &AtomicU32> {
        let r = self.map.raw(i);
        r.left.iter().chain(&r.noted).chain(self.map.past(i))
    }
    /// Did we write this value? A whole percent is never ours, see [`recognizable`].
    fn ours(&self, i: usize, volume: f32) -> bool {
        !whole_percent(volume) && self.values(i).any(|l| (f32::from_bits(l.load(Relaxed)) - volume).abs() < 1e-6)
    }
    /// The same, also when an earlier session of the program knows it: a voice program can bring back what it has found before we came
    /// and went.
    fn ever_ours(&self, i: usize, volume: f32) -> bool {
        self.ours(i, volume) || self.known().any(|k| self.ours(k, volume) && identity(&self.map.text(k)) == identity(&self.map.text(i)))
    }
    /// A voice program holds it down and will give it back.
    fn holding(&self, i: usize) -> bool {
        let r = self.map.raw(i);
        r.held.load(Relaxed) != 0 && clock().wrapping_sub(r.held_at.load(Relaxed)) < TALK
    }
    /// It was here that a voice program held it down. A program that is closed meanwhile starts there the next time.
    fn held_here(&self, i: usize, volume: f32) -> bool {
        volume > 0.0 && same(f32::from_bits(self.map.raw(i).held.load(Relaxed)), volume)
    }
    fn line(&self, i: usize) -> Line {
        let r = self.map.raw(i);
        let m = r.left_mute.load(Relaxed);
        Line {
            session: self.map.text(i),
            original: self.own(i),
            ours: [f32::from_bits(r.left[0].load(Relaxed)), f32::from_bits(r.left[1].load(Relaxed))],
            ours_mute: (m < 2).then_some(m == 1),
        }
    }

    /// Nothing of ours is left anywhere.
    pub fn is_empty(&self) -> bool {
        self.used().next().is_none()
    }
    /// A voice program still holds one down that couldn't be given back.
    pub fn any_held(&self) -> bool {
        self.used().any(|i| self.holding(i))
    }
    /// Was this session left at this value by a former run, or born with it? Not while a voice program holds it exactly there.
    pub fn left_behind(&self, instance: &str, now: f32) -> bool {
        let id = identity(instance);
        let known: Vec<(usize, String)> = self.known().map(|i| (i, self.map.text(i))).collect();
        let held = known.iter().any(|(i, t)| t == instance && self.holding(*i) && self.held_here(*i, now));
        !held && known.iter().any(|(i, t)| identity(t) == id && self.ours(*i, now) && !same(self.own(*i).volume, now))
    }

    /// What Windows had stored before we changed anything. Read it once, before the first change.
    pub fn remember_registry(&self, all: Vec<store::Entry>) {
        let mut inner = self.lock();
        inner.keys = all.iter().map(|e| (hash(&e.id), e.key.clone())).collect();
        inner.before = all.into_iter().filter(|e| e.volume.is_some()).collect();
    }
    pub fn before(&self) -> Vec<store::Entry> {
        self.lock().before.clone()
    }

    /// Call this before the first change of a session. `now` is its slider at this moment. Gives back the person's own value:
    /// that is `now`, unless `now` is something we left there, in this run or in one that crashed.
    pub fn adopt(&self, instance: &str, now: Own) -> Option<(Slot, Own)> {
        let mut inner = self.lock();
        let id = identity(instance);
        let known: Vec<(usize, String)> = self.known().map(|i| (i, self.map.text(i))).collect();
        let used = |i: usize| self.map.raw(i).state.load(Relaxed) == USED;
        let turn = |i: usize| self.map.raw(i).turn.load(Relaxed);
        // Neither the person nor the program has put a slider here.
        let strange = |i: usize| self.ours(i, now.volume) || self.held_here(i, now.volume);
        // What the person had last with this program, first of all on this output. An older note can know a value of ours, too, but what
        // it says about theirs may be over.
        let exe = exe_path(id);
        let newest = known.iter().filter(|(_, t)| exe_path(t) == exe).max_by_key(|(i, t)| (output_of(t) == output_of(id), turn(*i))).map(|(i, _)| self.own(*i));
        // The same session, or an earlier start of the same program that ended with our value, or that we never moved.
        let rest = |fits: &dyn Fn(usize) -> bool| known.iter().filter(|(i, t)| used(*i) && !inner.live[*i] && identity(t) == id && fits(*i)).max_by_key(|(i, _)| turn(*i)).map(|x| x.0);
        let it = known.iter().find(|(i, t)| used(*i) && t == instance).map(|x| x.0);
        let found = it.or_else(|| rest(&strange)).or_else(|| rest(&|i| same(self.own(i).volume, now.volume)));
        if let Some(i) = found {
            let r = self.map.raw(i);
            let was = Own { volume: newest.filter(|_| it.is_none()).unwrap_or(self.own(i)).volume, ..self.own(i) };
            // Not our value and not the person's: they have moved it while we weren't there. Or a voice program held it down when we were
            // ended, and still does, or is on its way.
            let way = self.holding(i) && now.volume < f32::from_bits(r.left[0].load(Relaxed)) && !whole_percent(now.volume);
            let held = way || self.held_here(i, now.volume);
            let theirs = !held && !self.ever_ours(i, now.volume);
            let mine = r.left_mute.load(Relaxed);
            let own = Own { volume: if theirs { now.volume } else { was.volume }, mute: if mine < 2 && (mine == 1) == now.mute { was.mute } else { now.mute } };
            self.owns(i, own.volume);
            r.mute.store(own.mute as u32, Relaxed);
            // It stays muted by us until somebody changes that.
            r.left_mute.store(if own.mute != now.mute { now.mute as u32 } else { 2 }, Release);
            r.gone.store(0, Relaxed);
            // If somebody still holds it down, the steps on its way back up mean nothing, see `somebody_set`.
            let held = r.held.swap(0, Relaxed);
            if held != 0 {
                self.stood(i, held);
                r.held_at.store(clock(), Relaxed);
            }
            r.moved.store(clock(), Relaxed);
            self.map.set_text(i, instance);
            inner.live[i] = true;
            self.dirty.store(true, Release);
            return Some((Slot(i), own));
        }
        // Born with one of our values: a second process of the program, a quick restart, or Windows took the slider over to
        // another output. Then it isn't the person's.
        let ours = known.iter().any(|(i, t)| exe_path(t) == exe && strange(*i));
        // The mute is looked at by itself: it can be ours while the slider isn't. Only a yes or no, so it counts for a minute after
        // it was given back. Later somebody else may have muted the program.
        let muted_by_us = |i: usize| {
            let r = self.map.raw(i);
            let fresh = r.state.load(Relaxed) == USED || clock().wrapping_sub(r.moved.load(Relaxed)) < 60_000;
            fresh && r.left_mute.load(Relaxed) == now.mute as u32 && self.own(i).mute != now.mute
        };
        let mute = known.iter().filter(|(i, t)| exe_path(t) == exe && muted_by_us(*i)).max_by_key(|(i, t)| (output_of(t) == output_of(id), turn(*i))).map(|(i, _)| self.own(*i).mute);
        let own = Own { volume: newest.filter(|_| ours).map_or(now.volume, |o| o.volume), mute: mute.unwrap_or(now.mute) };
        let i = self.free(&inner)?;
        self.fill(i, instance, own, now.volume);
        if own.mute != now.mute {
            self.map.raw(i).left_mute.store(now.mute as u32, Release);
        }
        inner.live[i] = true;
        let file = exe.rsplit('\\').next().unwrap_or(exe).to_lowercase();
        // Before a restart of the PC our values stay in the registry, see `leave_low`. They aren't the person's there either.
        let theirs = |e: &store::Entry, v: f32| known.iter().find(|(i, t)| exe_path(t) == exe_path(&e.id) && self.ours(*i, v)).map_or(v, |(i, _)| self.own(*i).volume);
        let more: Vec<Stored> = inner
            .before
            .iter()
            .filter(|e| exe_path(&e.id).rsplit('\\').next().is_some_and(|f| f.to_lowercase() == file))
            .filter(|e| !inner.stored.iter().any(|s| s.key == e.key))
            .map(|e| Stored { key: e.key.clone(), exe: exe_path(&e.id).into(), own: Own { volume: theirs(e, e.volume.unwrap_or(1.0)), mute: e.mute.unwrap_or(false) } })
            .collect();
        inner.stored.extend(more);
        self.dirty.store(true, Release);
        Some((Slot(i), own))
    }
    /// Where the loudness alone wants the slider, 0 to 1. Noted for the one who cleans up after us, see `rise`.
    pub fn placed(&self, s: Slot, volume: f32) {
        let p = &self.map.raw(s.0).place;
        // Writing the same again and again would make Windows write the file to the disk every few seconds.
        if (f32::from_bits(p.load(Relaxed)) / volume.max(1e-5) - 1.0).abs() > 0.02 {
            p.store(volume.to_bits(), Relaxed);
        }
    }
    /// How much louder this session gets, as a factor, when its original comes back. Hush, a cut or the caution after a silence
    /// may hold it lower at this moment, but they don't count: nobody has turned up the output because of them.
    pub fn rise(&self, s: Slot) -> f32 {
        self.own(s.0).volume / f32::from_bits(self.map.raw(s.0).place.load(Relaxed)).max(LOWEST)
    }
    /// Windows has noted this value: the next process of the program begins there.
    fn stood(&self, i: usize, value: u32) {
        let n = &self.map.raw(i).noted;
        if value != 0 && value != n[0].load(Relaxed) {
            for k in (1..n.len()).rev() {
                n[k].store(n[k - 1].load(Relaxed), Relaxed);
            }
            n[0].store(value, Relaxed);
        }
    }
    /// Call this right before each change.
    pub fn moving(&self, s: Slot, volume: f32) {
        let r = self.map.raw(s.0);
        let (last, t) = (r.left[0].load(Relaxed), clock());
        if t.wrapping_sub(r.moved.load(Relaxed)) >= NOTED {
            self.stood(s.0, last);
        }
        r.moved.store(t, Relaxed);
        r.left[1].store(last, Relaxed);
        r.left[0].store(volume.to_bits(), Release);
        // A voice program gives back what it has found. That must not be forgotten, however often we move something while it talks.
        if !self.holding(s.0) {
            self.remember(s.0, volume);
        }
    }
    fn remember(&self, i: usize, volume: f32) {
        let r = self.map.raw(i);
        let n = r.count.load(Relaxed);
        self.map.past(i)[n as usize % PAST].store(volume.to_bits(), Relaxed);
        r.count.store(n.wrapping_add(1), Relaxed);
    }
    pub fn muting(&self, s: Slot, mute: bool) {
        self.map.raw(s.0).left_mute.store(mute as u32, Release);
    }
    fn owns(&self, i: usize, volume: f32) {
        // What they had before is given up. If it stood among ours and they went back to it, it would be taken for something we left behind.
        let old = self.own(i).volume;
        self.values(i).filter(|l| same(f32::from_bits(l.load(Relaxed)), old)).for_each(|l| l.store(0, Relaxed));
        self.map.raw(i).volume.store(volume.to_bits(), Release);
        self.newest(i);
    }
    /// The person moved the slider: that is their own value from now on.
    pub fn person_set(&self, s: Slot, volume: f32) {
        self.owns(s.0, volume);
        self.dirty.store(true, Release);
    }
    /// Somebody else moved it, and it wasn't the person's hand: a player that brings back its own remembered volume, or a voice program
    /// that lets go of what it had held down before we came. Without us the slider would stand there now, so it's what it goes back to.
    /// Gives that value, or nothing: ours was only handed back, and lower than ours is somebody who holds it down for a while.
    pub fn somebody_set(&self, s: Slot, volume: f32) -> Option<f32> {
        let r = self.map.raw(s.0);
        let talk = self.holding(s.0) || r.held_at.load(Relaxed) != 0 && clock().wrapping_sub(r.held_at.load(Relaxed)) < LET_GO;
        let new = !talk && !self.ever_ours(s.0, volume) && volume > f32::from_bits(r.left[0].load(Relaxed)) && !same(volume, self.own(s.0).volume);
        new.then(|| {
            self.person_set(s, volume);
            volume
        })
    }
    /// A voice program holds the slider down here, or has let it go.
    pub fn held(&self, s: Slot, at: Option<f32>) {
        let (r, at, t) = (self.map.raw(s.0), at.unwrap_or(0.0).to_bits(), clock());
        let was = r.held.swap(at, AcqRel);
        if was != at {
            if t.wrapping_sub(r.held_at.load(Relaxed)) >= NOTED {
                self.stood(s.0, was);
            }
            r.held_at.store(t, Relaxed);
            // What we wrote last while it was held down, or on its way up, is where it stands now. That's what the next sentence finds and gives back.
            let last = r.left[0].load(Relaxed);
            if at == 0 && f32::from_bits(last) > 0.0 && !self.map.past(s.0).iter().any(|p| p.load(Relaxed) == last) {
                self.remember(s.0, f32::from_bits(last));
            }
        }
    }
    /// Then it isn't finished with this slider: later it will give back our value. So the note has to stay, see [`Keep::gone`].
    pub fn is_held(&self, s: Slot) -> bool {
        self.holding(s.0)
    }
    fn key(&self, name: &str) -> Option<String> {
        let h = hash(name);
        if let Some(k) = self.lock().keys.get(&h) {
            return Some(k.clone());
        }
        let new = store::since(self.started - Duration::from_secs(5));
        let mut inner = self.lock();
        inner.keys.extend(new.iter().map(|e| (hash(&e.id), e.key.clone())));
        inner.keys.get(&h).cloned()
    }
    /// Windows has just written our value of this session into the registry. The person's own goes over it, so that a restart of
    /// the PC, or a crash, finds nothing of ours. The running program doesn't notice.
    pub fn settled(&self, instance: &str, part: &str) -> bool {
        let name = registry_name(instance, part);
        let Some(key) = self.key(&name).filter(|_| may_write(&name)) else { return false };
        let Some(v) = store::read(&key).and_then(|e| e.volume) else { return false };
        let id = identity(instance);
        let Some(i) = self.used().find(|i| identity(&self.map.text(*i)) == id && self.ours(*i, v) && !same(self.own(*i).volume, v)) else { return false };
        let own = self.own(i);
        store::write(&key, own.volume, own.mute)
    }
    /// The PC shuts down and we come back with it: our values stay, so that nothing starts loud before we are there.
    pub fn leave_low(&self, parts: &[(String, String)]) {
        for i in self.used().collect::<Vec<_>>() {
            let l = self.line(i);
            let Some((_, part)) = parts.iter().find(|p| p.0 == output_of(&l.session)) else { continue };
            let name = registry_name(&l.session, part);
            // 0 = we never moved it.
            if let Some(key) = self.key(&name).filter(|_| l.ours[0] > 0.0 && may_write(&name)) {
                store::write(&key, l.ours[0], l.original.mute);
            }
        }
    }
    /// The person muted it or brought it back, here or in Windows' mixer: that is their own word from now on.
    pub fn person_muted(&self, s: Slot, mute: bool) {
        let r = self.map.raw(s.0);
        r.mute.store(mute as u32, Relaxed);
        r.left_mute.store(2, Release);
        self.dirty.store(true, Release);
    }
    /// Is this slider one of our last values? Not while a voice program holds it exactly there.
    pub fn is_ours(&self, s: Slot, volume: f32) -> bool {
        self.ever_ours(s.0, volume) && !(self.is_held(s) && self.held_here(s.0, volume))
    }
    /// Where we have put it last. 0 = we haven't moved it yet.
    pub fn last(&self, s: Slot) -> f32 {
        f32::from_bits(self.map.raw(s.0).left[0].load(Acquire))
    }
    /// The same, and how many moves of ours there have been. We can come back to exactly the same place, and that's another move.
    pub fn trace(&self, s: Slot) -> (f32, u32) {
        (self.last(s), self.map.raw(s.0).count.load(Acquire))
    }
    /// Whoever held it down has brought it back: to a value of ours, or to the person's own when we hadn't moved it yet. Anything else is
    /// a new wish. Ask when it stands still, because it can come back in small steps.
    pub fn is_back(&self, s: Slot, volume: f32) -> bool {
        self.ever_ours(s.0, volume) || same(self.own(s.0).volume, volume)
    }
    /// The person's mute to go back to, if we changed it.
    pub fn mute_to_restore(&self, s: Slot, now: bool) -> Option<bool> {
        let m = self.map.raw(s.0).left_mute.load(Acquire);
        (m < 2 && (m == 1) == now && self.own(s.0).mute != now).then(|| self.own(s.0).mute)
    }
    /// The original is back.
    pub fn done(&self, s: Slot) {
        self.lock().live[s.0] = false;
        self.map.raw(s.0).moved.store(clock(), Relaxed);
        self.map.raw(s.0).state.store(BACK, Release);
        self.dirty.store(true, Release);
    }
    /// The session is gone and couldn't get its slider back. When the program comes back with our value, we know what it was.
    pub fn gone(&self, s: Slot) {
        if self.map.raw(s.0).state.load(Acquire) != USED {
            return;
        }
        self.lock().live[s.0] = false;
        self.map.raw(s.0).gone.store(1, Release);
        self.dirty.store(true, Release);
    }
    /// Writes the readable file, if something changed. Slow, so not from the thread that watches the sound.
    pub fn save(&self) {
        if !self.dirty.swap(false, AcqRel) {
            return;
        }
        let sessions: Vec<Line> = self.used().map(|i| self.line(i)).collect();
        let stored = if sessions.is_empty() { vec![] } else { self.lock().stored.clone() };
        let b = Book { about: "How loud each program was before Why Is This So Loud? turned it down. It goes back to this.".into(), sessions, stored };
        if let Err(e) = paths::write_whole(&paths::originals(), &serde_json::to_string_pretty(&b).unwrap_or_default()) {
            base::say!("loud", "the originals couldn't be written: {e}");
            self.dirty.store(true, Release);
        }
    }

    /// Fixes Windows' registry: wherever one of our values stands, the original goes back. `part` turns an output's id into the
    /// name Windows uses in the registry. Gives the number of fixed entries.
    pub fn fix_registry(&self, part: impl Fn(&str) -> Option<String>) -> usize {
        fix(&self.lines(), &self.lock().stored.clone(), store::all, part, store::write)
    }
    /// The newest first. Also of sessions that have their own back: Windows can have written our value down a moment before.
    fn lines(&self) -> Vec<(Line, Vec<f32>)> {
        let values = |i: usize| self.values(i).chain([&self.map.raw(i).held]).map(|v| f32::from_bits(v.load(Relaxed)));
        let mut all: Vec<usize> = self.known().collect();
        all.sort_by_key(|i| std::cmp::Reverse(self.map.raw(*i).turn.load(Relaxed)));
        all.into_iter().map(|i| (self.line(i), values(i).filter(|v| *v > 0.0).collect())).collect()
    }
}

/// Registry entries that hold one of our values get the original back.
fn fix(lines: &[(Line, Vec<f32>)], stored: &[Stored], all: impl FnOnce() -> Vec<store::Entry>, part: impl Fn(&str) -> Option<String>, mut write: impl FnMut(&str, f32, bool) -> bool) -> usize {
    if lines.is_empty() && stored.is_empty() {
        return 0;
    }
    let mut n = 0;
    for e in all() {
        let Some(v) = e.volume.filter(|v| !whole_percent(*v)) else { continue };
        let exe = exe_path(&e.id);
        if !may_write(&e.id) {
            continue;
        }
        let of_it = || lines.iter().filter(|(l, _)| exe_path(&l.session) == exe);
        if !of_it().any(|(_, values)| values.iter().any(|o| same(*o, v))) {
            continue;
        }
        // What the person had last on this output, then what stood here before we came, then what they had elsewhere.
        let here = |l: &&(Line, Vec<f32>)| part(output_of(&l.0.session)).is_some_and(|p| p.eq_ignore_ascii_case(output_of(&e.id)));
        let was = of_it().find(here).map(|l| l.0.original).or(stored.iter().find(|s| s.key == e.key).map(|s| s.own)).or(of_it().next().map(|l| l.0.original));
        if let Some(w) = was.filter(|w| !same(w.volume, v)) {
            n += write(&e.key, w.volume, w.mute) as usize;
        }
    }
    n
}
/// The test switch also counts for the registry.
fn may_write(id: &str) -> bool {
    base::lab::lab().may_touch(exe_path(id).rsplit('\\').next().unwrap_or(""))
}

fn now_file() -> std::path::PathBuf {
    paths::data().join("sliders.now")
}
fn book() -> Book {
    std::fs::read_to_string(paths::originals()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

#[cfg(test)]
mod paper;
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Once;
    /// They share the files, so one after the other.
    pub fn alone() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn keep() -> Arc<Keep> {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let d = std::env::temp_dir().join(format!("loud-keep-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            base::lab::set(base::lab::Lab { dir: Some(d), output: Some("nothing".into()), only: Some("pretend".into()), ..Default::default() });
        });
        Keep::open(Duration::ZERO).unwrap()
    }
    pub fn name(out: &str, exe: &str, pid: u32) -> String {
        format!("{{0.0.0.00000000}}.{{{out}}}|\\Device\\HarddiskVolume3\\x\\{exe}%b{{00000000-0000-0000-0000-000000000000}}|1%b{pid}")
    }
    pub const fn own(volume: f32) -> Own {
        Own { volume, mute: false }
    }

    #[test]
    fn our_values_are_never_whole_percents() {
        for i in 0..=100_000 {
            let v = recognizable(i as f32 / 100_000.0);
            let p = (v * 100.0).round() / 100.0;
            assert!(!same(v, p) && v > 0.0 && v < 1.0, "{v}");
            assert!((v - i as f32 / 100_000.0).abs() < 0.00065, "{v} {i}");
        }
    }
    #[test]
    fn names_are_taken_apart() {
        let n = name("a", "pretend.exe", 12);
        assert_eq!(identity(&n), &n[..n.len() - "|1%b12".len()]);
        assert_eq!(exe_path(&n), r"\Device\HarddiskVolume3\x\pretend.exe");
    }
    #[test]
    fn the_person_s_own_value_survives_everything() {
        let _one = alone();
        // A normal start: what we find is the person's.
        let k = keep();
        let a = name("one", "pretend.exe", 1);
        let (s, o) = k.adopt(&a, own(0.2)).unwrap();
        assert_eq!(o, own(0.2));
        k.moving(s, 0.1007);
        k.moving(s, 0.0513);
        k.save();
        drop(k);
        // We were killed. The next run finds our value and knows better, also between the note and the change.
        for left in [0.0513, 0.1007] {
            let k = keep();
            assert!(Keep::open(Duration::ZERO).is_none(), "two at once would take each other's values for the person's");
            assert_eq!(k.adopt(&a, own(left)).unwrap().1, own(0.2));
            let s = k.adopt(&a, own(left)).unwrap().0;
            k.moving(s, 0.1007);
            k.moving(s, 0.0513);
        }
        // The person moved it in between: that counts from now on.
        let k = keep();
        let (s, o) = k.adopt(&a, own(0.6)).unwrap();
        assert_eq!(o, own(0.6));
        k.moving(s, 0.3017);
        // The program quit before we could give it back. Its next start has our value and another number.
        k.gone(s);
        let b = name("one", "pretend.exe", 2);
        assert_eq!(k.adopt(&b, own(0.3017)).unwrap().1, own(0.6));
        // Windows takes a slider over to another output.
        let (s, _) = k.adopt(&b, own(0.3017)).unwrap();
        k.moving(s, 0.3123);
        let c = name("two", "pretend.exe", 2);
        assert_eq!(k.adopt(&c, own(0.3123)).unwrap().1, own(0.6));
        // But a value of its own stays its own.
        let d = name("three", "pretend.exe", 2);
        assert_eq!(k.adopt(&d, own(0.8)).unwrap().1, own(0.8));
        // Another program with the same number is another program.
        assert_eq!(k.adopt(&name("one", "other.exe", 3), own(0.3123)).unwrap().1, own(0.3123));
        // Everything given back: nothing is left to write down.
        for i in 0..SLOTS {
            k.done(Slot(i));
        }
        k.save();
        assert!(book().sessions.is_empty());
        // A quick restart: the old session has its own back, and the new one is born with our value a moment later.
        let e = name("one", "pretend-quick.exe", 10);
        let (s, _) = k.adopt(&e, own(0.8)).unwrap();
        k.moving(s, 0.2483);
        k.moving(s, 0.2311);
        k.done(s);
        let (s, o) = k.adopt(&name("one", "pretend-quick.exe", 11), own(0.2311)).unwrap();
        assert_eq!(o, own(0.8));
        // A second process is born with what stood 5 s, although the first one has moved on since then.
        k.map.raw(s.0).moved.store(clock().wrapping_sub(6000), Relaxed);
        for v in [0.2107, 0.2007, 0.1907] {
            k.moving(s, v);
        }
        let (z, o) = k.adopt(&name("one", "pretend-quick.exe", 12), own(0.2311)).unwrap();
        assert_eq!(o, own(0.8));
        // And many starts later it's still the person's.
        let mut last = z;
        for i in 0..300 {
            let v = recognizable(0.3 + (i % 50) as f32 * 0.01);
            k.moving(last, v);
            k.done(last);
            let (s, o) = k.adopt(&name("one", "pretend-quick.exe", 100 + i), own(v)).unwrap();
            assert_eq!(o, own(0.8), "start {i}");
            last = s;
        }
        // Muted by us, and restarted at once: Windows hands our mute on, with or without our slider.
        let m = |volume: f32, mute: bool| Own { volume, mute };
        let q = name("one", "pretend-muted.exe", 1);
        for back in [false, true] {
            for slider in [0.3123, 0.66] {
                let (s, o) = k.adopt(&q, own(0.66)).unwrap();
                assert_eq!(o, own(0.66));
                k.moving(s, 0.3123);
                k.muting(s, true);
                if back {
                    k.done(s);
                }
                let (z, o) = k.adopt(&name("one", "pretend-muted.exe", 2), m(slider, true)).unwrap();
                assert_eq!(o, own(0.66), "given back {back}, born at {slider}");
                assert_eq!(k.mute_to_restore(z, true), Some(false));
                k.done(z);
                k.done(s);
            }
        }
        // Two minutes later it's the person who muted it.
        for i in 0..SLOTS {
            k.map.raw(i).moved.store(clock().wrapping_sub(120_000), Relaxed);
        }
        let (z, o) = k.adopt(&name("one", "pretend-muted.exe", 3), m(0.66, true)).unwrap();
        assert_eq!((o, k.mute_to_restore(z, true)), (m(0.66, true), None));
        k.done(z);
        // What the person sets while the program is closed counts.
        k.done(last);
        assert_eq!(k.adopt(&name("one", "pretend-quick.exe", 999), own(0.66)).unwrap().1, own(0.66));
        for i in 0..SLOTS {
            k.done(Slot(i));
        }
        // Only the readable file survived a power cut.
        let (s, _) = k.adopt(&a, own(0.9)).unwrap();
        k.moving(s, 0.2507);
        k.save();
        drop(k);
        std::fs::remove_file(now_file()).unwrap();
        assert_eq!(keep().adopt(&a, own(0.2507)).unwrap().1, own(0.9));
    }
    /// It comes up again after a sentence, and we move it before anybody has said that it's over. There it stands then, there the next sentence
    /// finds it, and there it gives it back, whatever we do meanwhile.
    #[test]
    fn what_we_write_while_it_comes_up_again_is_ours() {
        let _one = alone();
        let k = keep();
        let (s, _) = k.adopt(&name("phones", "pretend-sentence.exe", 1), own(1.0)).unwrap();
        k.moving(s, 0.3711);
        k.held(s, Some(0.0928));
        for v in [0.3123, 0.2923, 0.3517] {
            k.moving(s, v);
        }
        k.held(s, None);
        for v in [0.1612, 0.1589, 0.1601] {
            k.moving(s, v);
        }
        assert!(k.is_back(s, 0.3517), "where it stood");
        assert!(k.is_back(s, 0.3711), "and what it had found before");
        assert!(!k.is_back(s, 0.3333));
        k.done(s);
    }
    /// The person has moved it, we have moved it since, and now it's at the very same place as before: that isn't "as they left it".
    #[test]
    fn coming_back_to_the_same_place_is_another_move() {
        let _one = alone();
        let k = keep();
        let (s, _) = k.adopt(&name("phones", "pretend-same.exe", 1), own(1.0)).unwrap();
        k.moving(s, 0.1571);
        k.person_set(s, 0.0531);
        let then = k.trace(s);
        assert_eq!(k.trace(s), then, "nobody has moved it");
        k.moving(s, 0.0911);
        k.moving(s, 0.1571);
        assert!(k.last(s) == then.0 && k.trace(s) != then);
        k.done(s);
    }
    /// The person moves a slider by hand while we run, and later back to where it always was.
    #[test]
    fn what_somebody_goes_back_to_is_theirs() {
        let _one = alone();
        // In whole percents as a mixer does it, and with a program that has numbers of its own.
        for (always, by_hand) in [(1.0, 0.4), (0.2, 1.0), (0.3, 1.0), (0.5, 0.05), (0.3512, 0.8)] {
            let exe = format!("pretend-back{}.exe", (always * 100.0) as i32);
            let k = keep();
            let (s, _) = k.adopt(&name("phones", &exe, 1), own(always)).unwrap();
            for v in [0.3123, 0.2923, 0.3017] {
                k.moving(s, v);
            }
            k.person_set(s, by_hand);
            k.moving(s, recognizable(by_hand));
            // At another output it stands where it always did.
            let (z, o) = k.adopt(&name("speakers", &exe, 1), own(always)).unwrap();
            assert_eq!(o, own(always), "on the other output, after {by_hand} by hand");
            k.done(z);
            k.done(s);
            drop(k);
            // They put it back while we aren't there.
            let k = keep();
            assert!(!k.left_behind(&name("phones", &exe, 1), always));
            let (s, o) = k.adopt(&name("phones", &exe, 2), own(always)).unwrap();
            assert_eq!(o, own(always), "at our next start, after {by_hand} by hand");
            assert!(!k.is_ours(s, always));
            k.done(s);
        }
        // And when the program is closed, nobody touches what stands in the registry.
        let k = keep();
        let a = name("one", "pretend-closed.exe", 1);
        let (s, _) = k.adopt(&a, own(1.0)).unwrap();
        k.moving(s, 0.3123);
        k.person_set(s, 0.4);
        k.done(s);
        let would = |v: f32| {
            let (mut n, entry) = (0, store::Entry { key: "none".into(), id: format!("part|{}%b{{0}}", exe_path(&a)), volume: Some(v), mute: Some(false), written: std::time::UNIX_EPOCH });
            fix(&k.lines(), &[], || vec![entry], |_| None, |_, to, _| {
                n += 1;
                to == 0.4
            });
            n
        };
        assert_eq!((would(1.0), would(0.3123)), (0, 1));
    }
    /// A slider on its way makes a hundred small steps in a second. Whoever begins in the middle of it has one of them.
    #[test]
    fn a_step_on_the_way_is_known_as_ours() {
        let _one = alone();
        let k = keep();
        let way = |i: i32| recognizable(0.6 - i as f32 * 0.0083);
        let (s, _) = k.adopt(&name("one", "pretend-way.exe", 1), own(0.62)).unwrap();
        (0..60).for_each(|i| k.moving(s, way(i)));
        for (pid, i) in [(2, 0), (3, 31), (4, 58)] {
            let (z, o) = k.adopt(&name("one", "pretend-way.exe", pid), own(way(i))).unwrap();
            assert_eq!(o, own(0.62), "born with step {i}");
            k.done(z);
        }
        k.done(s);
    }
    /// A voice program turns the others down while somebody talks, and gives back what it had found: a value of ours.
    #[test]
    fn held_down_when_we_come_or_go() {
        let _one = alone();
        let a = name("one", "pretend-held.exe", 1);
        let mut k = keep();
        let (mut s, _) = k.adopt(&a, own(1.0)).unwrap();
        // It can also have found what the person has, before we moved anything.
        k.held(s, Some(0.2));
        assert!(k.is_back(s, 1.0) && !k.is_back(s, 0.55));
        k.held(s, None);
        k.moving(s, 0.3123);
        k.moving(s, 0.3017);
        k.held(s, Some(0.0603));
        // Many cuts while they talk: what the voice program gives back isn't forgotten.
        (0..200).for_each(|i| k.moving(s, recognizable(0.05 - i as f32 * 0.0001)));
        assert!(k.is_back(s, 0.3017) && k.somebody_set(s, 0.3017).is_none());
        // We crash, and they still talk when we come back. It stands where they put it, or somewhere on the way there.
        for now in [0.0603, 0.0711] {
            k.moving(s, 0.3017);
            k.held(s, Some(0.0603));
            drop(k);
            k = keep();
            let (z, o) = k.adopt(&a, own(now)).unwrap();
            assert_eq!(o, own(1.0), "held down at {now}");
            assert!(!k.is_held(z));
            s = z;
        }
        // We quit in the middle of it. The note stays, because our value comes back.
        k.moving(s, 0.3017);
        k.held(s, Some(0.0603));
        assert!(k.is_held(s));
        k.gone(s);
        assert!(k.left_behind(&a, 0.3017) && !k.left_behind(&a, 0.0603));
        // The program is closed while they talk, and starts there the next day. So does a second process of it.
        k.map.raw(s.0).held_at.store(clock().wrapping_sub(TALK * 9), Relaxed);
        let (s, o) = k.adopt(&name("one", "pretend-held.exe", 2), own(0.0603)).unwrap();
        assert_eq!(o, own(1.0));
        k.moving(s, 0.2777);
        k.held(s, Some(0.0555));
        let (z, o) = k.adopt(&name("one", "pretend-held.exe", 3), own(0.0555)).unwrap();
        assert_eq!(o, own(1.0));
        k.done(z);
        // They have talked for longer than 5 s. A process that begins right after that starts there, too.
        k.map.raw(s.0).held_at.store(clock().wrapping_sub(NOTED + 100), Relaxed);
        k.held(s, None);
        let (z, o) = k.adopt(&name("one", "pretend-held.exe", 4), own(0.0555)).unwrap();
        assert_eq!(o, own(1.0));
        k.done(z);
        k.done(s);
        // Nobody held it: then it was the person.
        let b = name("one", "pretend-hand.exe", 1);
        let (s, _) = k.adopt(&b, own(1.0)).unwrap();
        k.moving(s, 0.3123);
        drop(k);
        let k = keep();
        assert_eq!(k.adopt(&b, own(0.06)).unwrap().1, own(0.06));
        for i in 0..SLOTS {
            k.done(Slot(i));
        }
    }
    #[test]
    fn a_program_that_sets_its_own_slider_gets_that_back() {
        let _one = alone();
        let k = keep();
        let a = name("one", "pretend-player.exe", 1);
        let (s, _) = k.adopt(&a, own(1.0)).unwrap();
        k.moving(s, 0.3123);
        // Whoever turned it down first hands it over. Nobody held it, so nobody lets it go.
        let (s, _) = k.adopt(&a, own(0.3123)).unwrap();
        k.held(s, None);
        // VLC sets what it remembers, 40 %. Or a program fades itself in.
        assert_eq!([0.4, 0.5512, 0.7, 0.9].map(|v| k.somebody_set(s, v)), [Some(0.4), Some(0.5512), Some(0.7), Some(0.9)]);
        // Ours is no news, and neither is what it has already. Lower than ours is somebody who holds it down.
        assert_eq!([0.3123, 0.9, 0.2].map(|v| k.somebody_set(s, v)), [None; 3]);
        assert_eq!(k.own(s.0), own(0.9));
        // While a voice program brings it up again in small steps, these mean nothing.
        k.held(s, Some(0.0511));
        k.held(s, None);
        assert_eq!([0.0533, 0.0601, 0.4].map(|v| k.somebody_set(s, v)), [None; 3]);
        k.done(s);
    }
    /// A slot can hold the person's own value among ours, and nothing in the newer fields.
    #[test]
    fn older_notes_are_understood() {
        let _one = alone();
        let k = keep();
        let a = name("one", "pretend-old.exe", 1);
        let (s, _) = k.adopt(&a, own(0.8)).unwrap();
        let r = k.map.raw(s.0);
        r.left[0].store(0.3123f32.to_bits(), Relaxed);
        r.left[1].store(0.2923f32.to_bits(), Relaxed);
        r.noted.iter().for_each(|n| n.store(0.8f32.to_bits(), Relaxed));
        r.volume.store(0.4f32.to_bits(), Relaxed);
        drop(k);
        let k = keep();
        assert_eq!(k.adopt(&a, own(0.2923)).unwrap().1, own(0.4), "it was killed: what it left behind is ours");
        assert_eq!(k.adopt(&name("one", "pretend-old.exe", 2), own(0.8)).unwrap().1, own(0.8), "and 80 % is the person's");
        for i in 0..SLOTS {
            k.done(Slot(i));
        }
    }
    /// Before a restart of the PC our values stay in the registry.
    #[test]
    fn the_registry_after_a_restart_is_not_the_person_s_word() {
        let _one = alone();
        let k = keep();
        let a = name("one", "pretend-low.exe", 1);
        let (s, _) = k.adopt(&a, own(0.7)).unwrap();
        k.moving(s, 0.3123);
        let entry = |key: &str, v: f32| store::Entry { key: key.into(), id: format!("{key}|{}%b{{0}}", exe_path(&a)), volume: Some(v), mute: None, written: std::time::UNIX_EPOCH };
        k.remember_registry(vec![entry("here", 0.3123), entry("there", 0.55)]);
        k.adopt(&name("two", "pretend-low.exe", 2), own(1.0)).unwrap();
        let stored = |key: &str| k.lock().stored.iter().find(|s| s.key == key).unwrap().own.volume;
        assert_eq!((stored("here"), stored("there")), (0.7, 0.55));
        for i in 0..SLOTS {
            k.done(Slot(i));
        }
    }
    /// From 80 to 40 % by hand while we ran, and then we were killed: 40 % goes back, not what stood there before we came. On another output
    /// nobody touched it.
    #[test]
    fn the_registry_gets_what_they_had_last() {
        let line = (Line { session: name("one", "pretend.exe", 1), original: own(0.4), ours: [0.3123; 2], ours_mute: None }, vec![0.3123]);
        let entry = |out: &str| store::Entry { key: out.into(), id: format!("{out}|{}%b{{0}}", exe_path(&line.0.session)), volume: Some(0.3123), mute: None, written: std::time::UNIX_EPOCH };
        let all = || vec![entry("here"), entry("there")];
        let before = ["here", "there"].map(|k| Stored { key: k.into(), exe: String::new(), own: own(0.8) });
        let mut fixed = vec![];
        fix(std::slice::from_ref(&line), &before, all, |o| o.contains("one").then(|| "here".into()), |key, v, _| {
            fixed.push((key.to_string(), v));
            true
        });
        assert_eq!(fixed, [("here".to_string(), 0.4), ("there".to_string(), 0.8)]);
    }
    #[test]
    fn only_our_values_are_fixed() {
        let line = |v: f32, ours: f32| (Line { session: name("one", "pretend.exe", 1), original: own(v), ours: [ours, ours], ours_mute: None }, vec![ours]);
        let entry = |key: &str, exe: &str, v: Option<f32>| store::Entry { key: key.into(), id: format!("part|\\Device\\HarddiskVolume3\\x\\{exe}%b{{0}}"), volume: v, mute: Some(false), written: std::time::UNIX_EPOCH };
        let mut fixed = vec![];
        let all = || vec![entry("a", "pretend.exe", Some(0.7)), entry("b", "firefox.exe", Some(0.3123)), entry("c", "pretend.exe", Some(0.3123)), entry("d", "pretend.exe", None)];
        let n = fix(&[line(1.0, 0.3123)], &[], all, |_| None, |key, v, _| {
            fixed.push((key.to_string(), v));
            true
        });
        assert_eq!((n, fixed), (1, vec![("c".to_string(), 1.0)]));
    }
}
