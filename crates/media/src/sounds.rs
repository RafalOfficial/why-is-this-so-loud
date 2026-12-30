//! Plays our own few sounds: the clips, the chime for a lost bud, and the silent stream that keeps headphones awake.
//! Each has a thread of its own that exists only while it plays.
use crate::{
    clips::{
        self,
        loudness::{Sound, fit},
        synth,
    },
    out::{Fast, RATE, Stream, allowed, is_bluetooth, meter},
};
use base::{Db, lab::lab, media::Clip, say, win};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{
            AtomicBool, AtomicU32,
            Ordering::{Relaxed, SeqCst},
        },
        mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        System::{SystemInformation::GetTickCount, Threading::*},
        UI::Input::KeyboardAndMouse::*,
    },
    core::Result,
};

pub enum Said {
    /// This one plays now. `None` = it's over. The number says which click it belongs to: the end of a clip that was replaced by
    /// another one comes a moment after the new one has begun.
    Clip(u32, Option<Clip>),
    Awake(bool),
    Would(String),
}
type Say = Arc<dyn Fn(Said) + Send + Sync>;

/// A thread that makes a sound. It ends softly when this is dropped.
struct Voice {
    stop: Option<Sender<()>>,
    /// It can be heard right now.
    heard: Arc<AtomicBool>,
}
impl Voice {
    fn start(f: impl FnOnce(Receiver<()>, &AtomicBool) + Send + 'static) -> Voice {
        let (tx, rx) = channel();
        let heard = Arc::new(AtomicBool::new(false));
        let mine = heard.clone();
        let _ = std::thread::Builder::new().name("media sound".into()).spawn(move || {
            win::com();
            f(rx, &mine);
            mine.store(false, SeqCst);
        });
        Voice { stop: Some(tx), heard }
    }
    /// Waits until nothing can be heard any more. A clip that is still being made isn't waited for.
    fn silent(&self) {
        let since = Instant::now();
        while self.heard.load(SeqCst) && since.elapsed() < Duration::from_millis(600) {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}
fn ended(rx: &Receiver<()>) -> bool {
    rx.try_recv() == Err(TryRecvError::Disconnected)
}

/// Clips as they came out of the workshop, before they were brought to a loudness.
#[derive(Default)]
struct Shelf {
    made: Mutex<HashMap<Clip, Arc<Sound>>>,
    closed: AtomicBool,
}
impl Shelf {
    fn made(&self) -> std::sync::MutexGuard<'_, HashMap<Clip, Arc<Sound>>> {
        self.made.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn get(&self, c: Clip) -> Arc<Sound> {
        if let Some(x) = self.made().get(&c) {
            return x.clone();
        }
        let x = Arc::new(match c {
            Clip::Music => clips::music::music(),
            Clip::Game => clips::game::game(),
            _ => clips::speech::speech(),
        });
        self.made().entry(c).or_insert(x).clone()
    }
}
/// They are kept this long after the last one was heard, about 7 MB.
const KEEP: Duration = Duration::from_secs(60);

pub struct Sounds {
    say: Say,
    loudness: Arc<AtomicU32>,
    shelf: Arc<Shelf>,
    clip: Option<Voice>,
    turn: u32,
    /// Throw the finished clips away at this time.
    tidy: Option<Instant>,
    chime: Option<Voice>,
    awake: Option<(String, Voice)>,
}

impl Sounds {
    pub fn new(loudness: Db, say: impl Fn(Said) + Send + Sync + 'static) -> Sounds {
        Sounds { say: Arc::new(say), loudness: Arc::new(AtomicU32::new(loudness.to_bits())), shelf: Default::default(), clip: None, turn: 0, tidy: None, chime: None, awake: None }
    }
    /// Takes effect at once, also in the middle of a clip.
    pub fn loudness(&self, l: Db) {
        if l.is_finite() {
            self.loudness.store(l.clamp(-100.0, -8.0).to_bits(), Relaxed);
        }
    }
    pub fn clip(&mut self, c: Option<Clip>) {
        self.clip = None;
        let Some(c) = c else { return };
        self.tidy = None;
        self.turn += 1;
        let (say, turn, loudness, shelf) = (self.say.clone(), self.turn, self.loudness.clone(), self.shelf.clone());
        self.clip = Some(Voice::start(move |stop, heard| play_clips(c, &move |s| say(s), turn, &loudness, &shelf, &stop, heard)));
    }
    /// Does this news belong to the last click? If so and the clip is over, the finished clips are thrown away soon.
    pub fn counts(&mut self, turn: u32, over: bool) -> bool {
        if turn == self.turn && over {
            self.tidy = Some(Instant::now() + KEEP);
        }
        turn == self.turn
    }
    /// When [`Sounds::tidy`] wants to be called.
    pub fn next(&self) -> Option<Instant> {
        self.tidy
    }
    pub fn tidy(&mut self) {
        if self.tidy.is_some_and(|t| Instant::now() >= t) {
            self.tidy = None;
            self.shelf.made().clear();
        }
    }
    pub fn chime(&mut self, id: Option<String>) {
        self.chime = None;
        let Some(id) = id else { return };
        match allowed(Some(&id)) {
            Ok(id) => self.chime = Some(Voice::start(move |stop, heard| chime(&id, &stop, heard))),
            Err(why) => (self.say)(Said::Would(format!("chime to find a lost bud, but {why}"))),
        }
    }
    pub fn awake(&mut self, id: Option<String>) {
        if self.awake.as_ref().map(|a| &a.0) == id.as_ref() {
            return;
        }
        self.awake = None;
        let Some(id) = id else { return };
        match allowed(Some(&id)) {
            Ok(id) => {
                let (say, to) = (self.say.clone(), id.clone());
                self.awake = Some((id, Voice::start(move |stop, _| stay_awake(&to, &say, &stop))));
            }
            Err(why) => (self.say)(Said::Would(format!("keep an output awake, but {why}"))),
        }
    }
    /// Everything ends softly. Comes back when it's silent.
    pub fn stop(mut self) {
        self.shelf.closed.store(true, Relaxed);
        self.awake = None;
        for mut v in [self.clip.take(), self.chime.take()].into_iter().flatten() {
            v.stop = None;
            v.silent();
        }
    }
}

fn play_clips(which: Clip, say: &dyn Fn(Said), turn: u32, loudness: &AtomicU32, shelf: &Arc<Shelf>, stop: &Receiver<()>, heard: &AtomicBool) {
    let list = if which == Clip::All { vec![Clip::Speech, Clip::Music, Clip::Game] } else { vec![which] };
    say(Said::Clip(turn, Some(list[0])));
    let opened = Instant::now();
    let mut lead = Duration::from_millis(60);
    // The stream opens first and stays silent while the clip is made. By then the output is awake and nothing of it gets lost.
    let stream = allowed(None).and_then(|id| {
        if is_bluetooth(&id) {
            lead = Duration::from_millis(900);
        }
        let s = Stream::open(&id, Duration::from_millis(60), true).map_err(|e| e.message())?;
        s.write(u32::MAX, |b| b.fill(0.0)).and_then(|_| s.start()).map_err(|e| e.message())?;
        s.full_volume();
        Ok(s)
    });
    if let Err(why) = &stream {
        say!("media", "no sound for the clips: {why}");
        if lab().on() {
            say(Said::Would(format!("play the clip {which:?}")));
        }
    }
    let first = shelf.get(list[0]);
    // While the first one plays, the others are made, so the next click is answered at once.
    let others = shelf.clone();
    let _ = std::thread::Builder::new().name("media clips".into()).spawn(move || {
        win::com();
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        for c in [Clip::Speech, Clip::Music, Clip::Game] {
            if !others.closed.load(Relaxed) {
                others.get(c);
            }
        }
    });
    let fast = Fast::new();
    heard.store(true, SeqCst);
    let mut whole = stop.recv_timeout(lead.saturating_sub(opened.elapsed())) == Err(RecvTimeoutError::Timeout);
    for (i, c) in list.iter().enumerate() {
        if !whole {
            break;
        }
        let x = if i == 0 { first.clone() } else { shelf.get(*c) };
        say(Said::Clip(turn, Some(*c)));
        let ok = match &stream {
            Ok(s) => play(s, &x, loudness, stop).unwrap_or(false),
            Err(_) if !lab().on() => false,
            // In the test mode it takes just as long without an output, so that everything around it can be tested.
            Err(_) => stop.recv_timeout(Duration::from_secs_f64(x.len() as f64 / RATE as f64)) == Err(RecvTimeoutError::Timeout),
        };
        if !ok || i + 1 < list.len() && stop.recv_timeout(Duration::from_millis(350)) != Err(RecvTimeoutError::Timeout) {
            whole = false;
        }
    }
    if let Ok(s) = &stream {
        s.finish();
    }
    heard.store(false, SeqCst);
    drop((stream, fast, first));
    say(Said::Clip(turn, None));
}

fn now(l: &AtomicU32) -> f64 {
    f32::from_bits(l.load(Relaxed)) as f64
}

/// Plays one clip. `false` = it was stopped before its end.
fn play(s: &Stream, raw: &Sound, loudness: &AtomicU32, stop: &Receiver<()>) -> Result<bool> {
    const CROSS: usize = RATE as usize / 25;
    let mut level = now(loudness);
    let mut x = fit(raw, level);
    let mut old: Option<(Sound, usize)> = None;
    let (mut i, mut g) = (0usize, 1f32);
    // An output that stands still would keep us here forever.
    let latest = Instant::now() + Duration::from_secs_f64(raw.len() as f64 / RATE as f64 + 4.0);
    loop {
        let stopping = ended(stop);
        if (now(loudness) - level).abs() > 0.05 {
            level = now(loudness);
            old = Some((std::mem::replace(&mut x, fit(raw, level)), 0));
        }
        s.write(u32::MAX, |b| {
            for f in b.chunks_exact_mut(2) {
                let mut v = x.get(i).copied().unwrap_or_default();
                if let Some((o, n)) = &mut old {
                    let (k, o) = (*n as f32 / CROSS as f32, o.get(i).copied().unwrap_or_default());
                    v = [o[0] + (v[0] - o[0]) * k, o[1] + (v[1] - o[1]) * k];
                    *n += 1;
                    if *n >= CROSS {
                        old = None;
                    }
                }
                if stopping {
                    g = (g - 1.0 / 1920.0).max(0.0);
                }
                f.copy_from_slice(&[v[0] * g, v[1] * g]);
                i += 1;
            }
        })?;
        if g == 0.0 || i > x.len() + s.size as usize || Instant::now() > latest {
            break;
        }
        unsafe { WaitForSingleObject(s.ready(), 200) };
    }
    Ok(g > 0.0)
}

/// How loud the chime is after this many seconds, in dBFS at its peaks. From a whisper to as loud as one bud can be heard across a
/// room. Somebody who still wears them has time to take them out or to press stop.
pub fn chime_level(t: f64) -> f64 {
    -56.0 + 50.0 * (t / 22.0).clamp(0.0, 1.0)
}
const CHIME: f64 = 30.0;
/// Three small bells, high enough for tiny speakers and with a soft knock in front, so that ears can tell where it comes from.
pub fn chime_once() -> Vec<f32> {
    let mut x = vec![0f64; (1.7 * synth::SR) as usize];
    let mut r = synth::Noise::new(21);
    for (at, note) in [(0.0, 88.0), (0.17, 95.0), (0.34, 100.0)] {
        for (k, a, dies) in [(1.0, 1.0, 0.30), (2.0, 0.42, 0.17), (3.01, 0.20, 0.09), (4.17, 0.09, 0.05)] {
            let w = std::f64::consts::TAU * synth::hz(note) * k;
            for (i, v) in x.iter_mut().skip((at * synth::SR) as usize).enumerate() {
                let t = i as f64 / synth::SR;
                *v += a * (w * t).sin() * (-t / dies).exp() * (t / 0.002).min(1.0);
            }
        }
        let mut f = synth::Filter::default();
        for (i, v) in x.iter_mut().skip((at * synth::SR) as usize).take(1500).enumerate() {
            let t = i as f64 / synth::SR;
            *v += f.band(r.next(), 4200.0, 0.8) * (-t / 0.006).exp() * (t / 0.001).min(1.0) * 0.5;
        }
    }
    let top = x.iter().fold(0f64, |a, b| a.max(b.abs()));
    let n = x.len();
    x.iter().enumerate().map(|(i, v)| (v / top * ((n - i) as f64 / 2400.0).min(1.0)) as f32).collect()
}
fn chime(id: &str, stop: &Receiver<()>, heard: &AtomicBool) {
    heard.store(true, SeqCst);
    let r = (|| -> Result<()> {
        let s = Stream::open(id, Duration::from_millis(80), true)?;
        let (x, _fast) = (chime_once(), Fast::new());
        let (mut i, mut g, mut started) = (0usize, 1f32, false);
        s.full_volume();
        while g > 0.0 {
            let t = i as f64 / RATE as f64;
            let over = ended(stop) || t > CHIME;
            let level = 10f64.powf(chime_level(t) / 20.0) as f32;
            s.write(u32::MAX, |b| {
                for f in b.chunks_exact_mut(2) {
                    if over {
                        g = (g - 1.0 / 2400.0).max(0.0);
                    }
                    f.fill(x[i % x.len()] * level * g);
                    i += 1;
                }
            })?;
            if !started {
                s.start()?;
                started = true;
            }
            unsafe { WaitForSingleObject(s.ready(), 200) };
        }
        s.finish();
        Ok(())
    })();
    if let Err(e) = r {
        say!("media", "the chime broke off: {:08X}", e.code().0);
    }
}

/// A tenth of a second that repeats without a seam: a tone at 18.5 kHz, 70 dB below full scale, and noise as small as the last bit
/// of a CD. Nobody hears either, but it isn't digital silence, which makes some headphones hiss.
pub fn nearly_nothing() -> Vec<[f32; 2]> {
    let mut r = synth::Noise::new(9);
    (0..RATE as usize / 10)
        .map(|i| {
            let tone = 3.2e-4 * (std::f64::consts::TAU * 18_500.0 * i as f64 / RATE as f64).sin();
            let mut grain = || (tone + (r.next() + r.next()) * 1.5e-5) as f32;
            [grain(), grain()]
        })
        .collect()
}
/// Nobody touched the PC and nothing played for this long: let the PC and the headphones sleep.
const REST: Duration = Duration::from_secs(5 * 60);
fn untouched() -> Duration {
    let mut l = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut l);
        Duration::from_millis(GetTickCount().wrapping_sub(l.dwTime) as u64)
    }
}

/// The buffer holds two seconds and is filled up once a second, so this costs nothing. An open stream also keeps the PC from falling
/// asleep and may keep the phone from taking the headphones back. So it rests while the person is away and nothing plays.
fn stay_awake(id: &str, say: &Say, stop: &Receiver<()>) {
    let x = nearly_nothing();
    let mut failures = 0u32;
    // `true` = we were told to stop.
    let nap = |d: Duration| stop.recv_timeout(d) != Err(RecvTimeoutError::Timeout);
    loop {
        let r = (|| -> Result<bool> {
            let s = Stream::open(id, Duration::from_secs(2), false)?;
            let meter = meter(id)?;
            let (mut i, mut g) = (0usize, 0f32);
            let mut fill = |up: bool| {
                s.write(u32::MAX, |b| {
                    for f in b.chunks_exact_mut(2) {
                        g = (g + if up { 1.0 / 12_000.0 } else { -1.0 / 480.0 }).clamp(0.0, 1.0);
                        let v = x[i % x.len()];
                        f.copy_from_slice(&[v[0] * g, v[1] * g]);
                        i += 1;
                    }
                })
            };
            fill(true)?;
            s.start()?;
            say(Said::Awake(true));
            let mut quiet = Instant::now();
            loop {
                if nap(Duration::from_millis(1000)) {
                    s.stop();
                    return Ok(true);
                }
                fill(true)?;
                if meter.now() > 0.003 {
                    quiet = Instant::now();
                }
                if quiet.elapsed() > REST && untouched() > REST {
                    s.stop();
                    return Ok(false);
                }
            }
        })();
        match r {
            Ok(true) => return say(Said::Awake(false)),
            Ok(false) => {
                say(Said::Awake(false));
                failures = 0;
                loop {
                    if nap(Duration::from_secs(2)) {
                        return;
                    }
                    if untouched() < Duration::from_secs(5) {
                        break;
                    }
                }
            }
            Err(e) => {
                say(Said::Awake(false));
                failures += 1;
                if failures == 1 {
                    say!("media", "the silent stream broke off: {:08X}", e.code().0);
                }
                // The headphones left, or the sound service restarted. Whoever asked for this will also tell us to stop.
                if nap(Duration::from_secs((1u64 << failures.min(6)).min(60))) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_chime_starts_as_a_whisper_and_never_jumps() {
        assert!(chime_level(0.0) <= -55.0 && chime_level(30.0) <= -6.0);
        assert!((0..300).all(|i| chime_level(i as f64 / 10.0 + 0.1) - chime_level(i as f64 / 10.0) < 0.3));
        let x = chime_once();
        assert!(x[0] == 0.0 && x.last().unwrap().abs() < 1e-3 && x.iter().all(|v| v.abs() <= 1.0));
    }
    #[test]
    fn the_silent_stream_is_neither_silent_nor_heard() {
        let x = nearly_nothing();
        let top = x.iter().flatten().fold(0f32, |a, b| a.max(b.abs()));
        assert!(top > 2e-4 && top < 5e-4, "{top}");
        // Below 16 kHz there is only noise far below anything a person can hear.
        let below = |hz: f64| {
            let (mut a, mut b) = (0.0, 0.0);
            for (i, v) in x.iter().enumerate() {
                let p = std::f64::consts::TAU * hz * i as f64 / RATE as f64;
                (a, b) = (a + v[0] as f64 * p.cos(), b + v[0] as f64 * p.sin());
            }
            20.0 * ((a * a + b * b).sqrt() * 2.0 / x.len() as f64).log10()
        };
        assert!((100..1600).step_by(10).all(|h| below(h as f64 * 10.0) < -105.0));
        // The seam: the tone goes on where it was.
        assert!((18_500.0f64 / 10.0).fract() == 0.0);
    }
}
