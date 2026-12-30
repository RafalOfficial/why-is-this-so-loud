//! Does the sound of an output keep flowing? A drop-out can't be seen from outside: the output stays "ready" and programs keep playing.
//! But the clock of the output stands still. So while a program plays on a headset, a stream of plain silence runs along, and its clock
//! is compared with real time four times a second.
use crate::{brain::In, ends, hear::Note};
use base::win;
use std::{
    sync::{Arc, mpsc::Sender},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{Com::*, Threading::*},
    },
    core::*,
};

/// Shorter gaps are nobody's business: the headset has a buffer of its own.
const GAP: f64 = 150.0;
/// Gaps shorter than that are forgotten again within about this time, in ms. The clock of an output is also never quite right by itself.
/// Many small ones in a row still add up: that's the crackling.
const FORGET: f64 = 900.0;

/// Finds the gaps. It only looks at how far the clock lags behind real time, so it can look rarely and still measures a gap exactly.
#[derive(Default)]
pub struct Gaps {
    last: Option<(f64, f64)>,
    usual: f64,
}
impl Gaps {
    /// `time` is real time and `played` the clock of the output, both in ms. Answers with the length of a gap once it's over.
    pub fn look(&mut self, time: f64, played: f64) -> Option<u32> {
        let lag = time - played;
        let Some((t, p)) = self.last.replace((time, played)) else {
            self.usual = lag;
            return None;
        };
        let (passed, moved) = (time - t, played - p);
        if passed <= 0.0 {
            return None;
        }
        let gap = lag - self.usual;
        if gap < 0.0 {
            self.usual = lag;
        } else if moved < passed * 0.8 {
            // Standing still, or only just moving again: wait until its whole length is known.
        } else if gap >= GAP {
            self.usual = lag;
            return Some(gap.round() as u32);
        } else {
            self.usual += gap * (1.0 - (-passed / FORGET).exp());
        }
        None
    }
    /// We looked too late ourselves, so the last look means nothing.
    pub fn forget(&mut self) {
        self.last = None;
    }
}

/// A stream of silence. It doesn't show up in Windows' mixer.
struct Silence {
    client: IAudioClient,
    render: IAudioRenderClient,
    clock: IAudioClock,
    frames: u32,
    rate: f64,
}
const LENGTH: Duration = Duration::from_millis(1_000);
/// A session of our own, apart from the sounds that the app plays.
const SESSION: GUID = GUID::from_u128(0x6b1f4c5e_2a57_4d0c_9a3e_5d1f0c7be201);

impl Silence {
    fn open(id: &str) -> Result<Silence> {
        unsafe {
            let client: IAudioClient = ends::device(id)?.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            let flags = AUDCLNT_STREAMFLAGS_NOPERSIST | AUDCLNT_SESSIONFLAGS_DISPLAY_HIDE | AUDCLNT_SESSIONFLAGS_EXPIREWHENUNOWNED;
            let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, LENGTH.as_nanos() as i64 / 100, 0, format, Some(&SESSION));
            CoTaskMemFree(Some(format as *const _));
            r?;
            let clock: IAudioClock = client.GetService()?;
            let s = Silence { render: client.GetService()?, frames: client.GetBufferSize()?, rate: clock.GetFrequency()? as f64 / 1000.0, clock, client };
            s.fill()?;
            s.client.Start()?;
            Ok(s)
        }
    }
    fn fill(&self) -> Result<()> {
        unsafe {
            let n = self.frames.saturating_sub(self.client.GetCurrentPadding()?);
            if n > 0 {
                self.render.GetBuffer(n)?;
                self.render.ReleaseBuffer(n, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            }
            Ok(())
        }
    }
    /// Real time and the clock of the output, in ms.
    fn read(&self) -> Result<(f64, f64)> {
        let (mut p, mut q) = (0u64, 0u64);
        unsafe { self.clock.GetPosition(&mut p, Some(&mut q))? };
        Ok((q as f64 / 1e4, p as f64 / self.rate))
    }
}
impl Drop for Silence {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Watches one output until it's dropped.
pub struct Watch {
    stop: Arc<win::Own>,
    thread: Option<JoinHandle<()>>,
}
impl Watch {
    pub fn new(id: String, tx: Sender<Note>) -> Option<Watch> {
        let stop = Arc::new(win::Own(unsafe { CreateEventW(None, true, false, None) }.ok()?));
        let theirs = stop.clone();
        let thread = std::thread::Builder::new().name("sound-clock".into()).spawn(move || watch(&id, &tx, &theirs)).ok()?;
        Some(Watch { stop, thread: Some(thread) })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.stop.0);
        }
        // Closing a stream on a headset that is just leaving can take seconds. Nobody has to wait for that.
        drop(self.thread.take());
    }
}
fn watch(id: &str, tx: &Sender<Note>, stop: &win::Own) {
    win::com();
    const LOOK: u32 = 250;
    let stopped = |ms: u32| unsafe { WaitForSingleObject(stop.0, ms) != WAIT_TIMEOUT };
    // The first moments of a stream on a headset are always bumpy.
    if stopped(1_000) {
        return;
    }
    // An output that breaks the stream again and again is somebody else's problem.
    for _ in 0..5 {
        let Ok(s) = Silence::open(id) else { return };
        if stopped(1_500) {
            return;
        }
        let (mut gaps, mut last) = (Gaps::default(), Instant::now());
        loop {
            let late = last.elapsed() > LENGTH.mul_f32(0.8);
            last = Instant::now();
            let Ok((time, played)) = s.read().and_then(|r| s.fill().map(|_| r)) else { break };
            if late {
                gaps.forget();
            }
            if let Some(ms) = gaps.look(time, played) {
                let _ = tx.send(Note::Brain(In::Stall { id: id.into(), ms }));
            }
            if stopped(LOOK) {
                return;
            }
        }
        if stopped(1_000) {
            return;
        }
    }
}

/// Plays silence for about a second and says whether it flowed: `Some(true)` = steadily, `Some(false)` = not at all or with gaps.
/// `None` = the output can't even be opened. Blocks for 1 to 4 s.
pub fn flows(id: &str) -> Option<bool> {
    let s = Silence::open(id).ok()?;
    let began = Instant::now();
    // A headset that slept needs a moment until its clock runs.
    loop {
        std::thread::sleep(Duration::from_millis(50));
        if s.read().ok()?.1 > 0.0 {
            break;
        }
        if began.elapsed() > Duration::from_millis(2_500) {
            return Some(false);
        }
    }
    std::thread::sleep(Duration::from_millis(400));
    let (from, mut gaps, mut good) = (s.read().ok()?, Gaps::default(), true);
    for _ in 0..12 {
        let (t, p) = s.read().ok()?;
        good &= gaps.look(t, p).is_none();
        s.fill().ok()?;
        std::thread::sleep(Duration::from_millis(100));
    }
    let to = s.read().ok()?;
    Some(good && to.1 - from.1 > (to.0 - from.0) * 0.85)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock that starts and stops as told, looked at every 250 ms, a little off each time.
    fn heard(stops: &[(f64, f64)], speed: f64, seconds: f64) -> Vec<u32> {
        let (mut g, mut out, mut t) = (Gaps::default(), vec![], 0.0);
        while t < seconds * 1000.0 {
            let lost: f64 = stops.iter().map(|(at, len)| (t - at).clamp(0.0, *len)).sum();
            // The clock moves in steps of 10 ms.
            let played = ((t - lost) * speed / 10.0).floor() * 10.0;
            out.extend(g.look(t, played));
            t += 250.0 + (t as u64 * 7 % 23) as f64;
        }
        out
    }
    #[test]
    fn measures_gaps_and_nothing_else() {
        assert_eq!(heard(&[], 1.0, 600.0), Vec::<u32>::new());
        // A clock that is a little fast or slow is no gap, not even after an hour.
        assert_eq!(heard(&[], 0.9995, 3_600.0), Vec::<u32>::new());
        assert_eq!(heard(&[], 1.0005, 3_600.0), Vec::<u32>::new());
        for len in [200.0, 500.0, 700.0, 1_900.0, 6_000.0] {
            let h = heard(&[(20_130.0, len)], 1.0, 60.0);
            assert!(h.len() == 1 && (h[0] as f64 - len).abs() <= 25.0, "{len}: {h:?}");
        }
        assert_eq!(heard(&[(5_000.0, 90.0), (15_000.0, 100.0)], 1.0, 60.0), Vec::<u32>::new(), "too short to hear");
        assert_eq!(heard(&[(10_000.0, 500.0), (12_000.0, 500.0), (14_000.0, 500.0)], 1.0, 60.0).len(), 3);
        // 80 ms away in every half second, for 10 s: each one is too short, together they are awful.
        let crackle: Vec<(f64, f64)> = (0..20).map(|i| (20_000.0 + i as f64 * 500.0, 80.0)).collect();
        assert!(heard(&crackle, 1.0, 60.0).len() >= 3);
    }
    #[test]
    fn a_late_look_is_not_a_gap() {
        let mut g = Gaps::default();
        g.look(0.0, 0.0);
        g.look(250.0, 250.0);
        // We slept for 3 s and our own stream ran dry after one.
        g.forget();
        assert_eq!(g.look(3_250.0, 1_250.0), None);
        assert_eq!(g.look(3_500.0, 1_500.0), None);
    }
}
