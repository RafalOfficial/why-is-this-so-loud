//! Writes down how loud the songs are that somebody plays: numbers only, never a sound and never a title. Not part of the app.
//! It only looks: it moves no slider and no volume, and it only reads the app's files.
//!
//!     cargo run --profile fast -p loud --example diary -- FILE [--exe firefox.exe] [--files DIR] [--output "part of its name"] [--for SECONDS]
//!
//! `--files` is where the app keeps its things (`%APPDATA%\Why Is This So Loud` if not given), `--output` listens there and not where the
//! person listens. It ends after `--for`, or as soon as there is a file called FILE.stop. `--check` reckons with made-up sound and plays nothing.
//!
//! FILE begins with 8192 bytes of JSON that name the columns. After that every 10 ms of sound are one row of little endian f32:
//! what the program plays by itself, so before our slider and before Windows' volume, then what comes out of the output, the volume and the
//! limits. Where nothing plays, rows are missing.
use loud::{
    ear::Ear,
    memory::Memory,
    meter::{Weigh, lufs, to_db},
    record::LAG,
    sys::{Devices, Output, now},
};
use std::{
    collections::VecDeque,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, SystemTime},
};
use windows::{
    Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Players, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status},
    Win32::{
        Foundation::*,
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::{
            Com::{StructuredStorage::*, *},
            Threading::*,
            Variant::VT_BLOB,
        },
    },
    core::*,
};

/// Samples in one row.
const STEP: usize = 480;
const HEAD: usize = 8192;
/// Nothing.
const NONE: f32 = -200.0;
/// Rows wait so long before they are written, in ms: a new title is believed only when it stays.
const WAIT: f64 = 1000.0;
const FIRST: [&str; 22] = [
    "t", "song", "playing", "k", "peak", "slider", "meter", "out_k", "out_peak", "volume", "percent", "zero", "limit", "high", "raise", "correction", "most", "most_at", "even",
    "gentle", "guard", "output",
];
/// Thirds of an octave from 25 Hz to 16 kHz.
const BANDS: usize = 29;
const LANES: usize = 2 * BANDS;
const COLUMNS: usize = FIRST.len() + LANES;
const NAMES: [&str; BANDS] = [
    "25", "31", "40", "50", "63", "80", "100", "125", "160", "200", "250", "315", "400", "500", "630", "800", "1000", "1250", "1600", "2000", "2500", "3150", "4000", "5000", "6300",
    "8000", "10000", "12500", "16000",
];

fn db(power: f64) -> f32 {
    if power < 1e-20 { NONE } else { (10.0 * power.log10()) as f32 }
}

/// Third-order Butterworth band passes side by side, left and right. Neighbours meet at -3 dB, so their powers add up to the whole.
struct Bank {
    b: [[f64; LANES]; 3],
    a: [[[f64; LANES]; 2]; 3],
    z: [[[f64; LANES]; 2]; 3],
    sum: [f64; LANES],
}
type C = (f64, f64);
fn mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn div(a: C, b: C) -> C {
    let n = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / n, (a.1 * b.0 - a.0 * b.1) / n)
}
fn root(a: C) -> C {
    let r = a.0.hypot(a.1);
    let re = ((r + a.0) / 2.0).max(0.0).sqrt();
    (re, ((r - a.0) / 2.0).max(0.0).sqrt().copysign(a.1))
}
impl Bank {
    fn new() -> Bank {
        let mut k = Bank { b: [[0.0; LANES]; 3], a: [[[0.0; LANES]; 2]; 3], z: [[[0.0; LANES]; 2]; 3], sum: [0.0; LANES] };
        let rate = 2.0 * loud::meter::RATE as f64;
        for band in 0..BANDS {
            let mid = 1000.0 * 10f64.powf((band as f64 - 16.0) / 10.0);
            let edge = |x: f64| rate * (std::f64::consts::PI * mid * 10f64.powf(x) / loud::meter::RATE as f64).tan();
            let (lo, hi) = (edge(-0.05), edge(0.05));
            let (width, mid2) = (hi - lo, lo * hi);
            // Each pole of the low pass gives two of the band pass, and those three have a mirrored twin each.
            let mut poles = vec![];
            for (p, both) in [((-0.5, 0.75f64.sqrt()), true), ((-1.0, 0.0), false)] {
                let h = (p.0 * width / 2.0, p.1 * width / 2.0);
                let r = root((mul(h, h).0 - mid2, mul(h, h).1));
                poles.push((h.0 + r.0, h.1 + r.1));
                if both {
                    poles.push((h.0 - r.0, h.1 - r.1));
                }
            }
            let w = 2.0 * (mid2.sqrt() / rate).atan();
            // z^-1 and z^-2 at the middle of the band.
            let (z1, z2) = ((w.cos(), -w.sin()), ((2.0 * w).cos(), -(2.0 * w).sin()));
            let mut gain = 1.0;
            for (s, p) in poles.iter().enumerate() {
                let z = div((rate + p.0, p.1), (rate - p.0, -p.1));
                let (a1, a2) = (-2.0 * z.0, z.0 * z.0 + z.1 * z.1);
                let h = div((1.0 - z2.0, -z2.1), (1.0 + a1 * z1.0 + a2 * z2.0, a1 * z1.1 + a2 * z2.1));
                let g = h.0.hypot(h.1);
                gain *= g;
                for lane in [band, band + BANDS] {
                    (k.b[s][lane], k.a[s][0][lane], k.a[s][1][lane]) = (1.0 / g, a1, a2);
                }
            }
            debug_assert!(gain > 0.0);
        }
        k
    }
    fn push(&mut self, l: f32, r: f32) {
        let mut x = [l as f64; LANES];
        x[BANDS..].fill(r as f64);
        for s in 0..3 {
            let (b, [a1, a2], [z1, z2]) = (&self.b[s], &self.a[s], &mut self.z[s]);
            for i in 0..LANES {
                let v = b[i] * x[i];
                let y = v + z1[i];
                z1[i] = z2[i] - a1[i] * y;
                z2[i] = -v - a2[i] * y;
                x[i] = y;
            }
        }
        for i in 0..LANES {
            self.sum[i] += x[i] * x[i];
        }
    }
    /// The mean square of each band since the last time, in dBFS.
    fn take(&mut self, n: usize) -> [f32; LANES] {
        // Tiny leftovers would make the processor slow.
        self.z.iter_mut().flatten().flatten().filter(|z| z.abs() < 1e-25).for_each(|z| *z = 0.0);
        std::mem::replace(&mut self.sum, [0.0; LANES]).map(|s| db(s / n as f64))
    }
}

/// 10 ms of sound.
struct Ten {
    at: f64,
    k: f32,
    peak: f32,
    slider: f32,
    bands: Option<Box<[f32; LANES]>>,
}
/// Makes rows of 10 ms from whatever the recording hands over.
struct Weights {
    ear: Weigh,
    bank: Option<Bank>,
    sum: f64,
    peak: f32,
    n: usize,
    at: f64,
}
impl Weights {
    fn new(bands: bool) -> Weights {
        Weights { ear: Weigh::default(), bank: bands.then(Bank::new), sum: 0.0, peak: 0.0, n: 0, at: 0.0 }
    }
    /// `gain` is where the slider was in this packet, 0 to 1. `None` in `x` = silence.
    fn add(&mut self, x: Option<&[f32]>, n: usize, at: f64, gain: f32, out: &mut VecDeque<Ten>) {
        let undo = 1.0 / gain.max(1e-5);
        for i in 0..n {
            if self.n == 0 {
                self.at = at + i as f64 / 48.0;
            }
            let (l, r) = x.map_or((0.0, 0.0), |x| (x[2 * i] * undo, x[2 * i + 1] * undo));
            self.sum += self.ear.push([l, r]);
            self.peak = self.peak.max(l.abs()).max(r.abs());
            if let Some(b) = &mut self.bank {
                b.push(l, r);
            }
            self.n += 1;
            if self.n == STEP {
                self.ear.tidy();
                let k = self.sum / STEP as f64;
                out.push_back(Ten {
                    at: self.at,
                    k: if k < 1e-20 { NONE } else { lufs(k) },
                    peak: if self.peak < 1e-9 { NONE } else { to_db(self.peak) },
                    slider: gain,
                    bands: self.bank.as_mut().map(|b| Box::new(b.take(STEP))),
                });
                (self.sum, self.peak, self.n) = (0.0, 0.0, 0);
            }
        }
    }
}

/// The same as `record::Tape`, only with half a second of patience: on a full PC everybody is held up now and then, and here nothing may be
/// missing.
struct Tape {
    client: IAudioClient,
    data: IAudioCaptureClient,
    ready: HANDLE,
}
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(Arc<loud::sys::Signal>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        self.0.set();
        Ok(())
    }
}
impl Tape {
    fn start(client: IAudioClient) -> Result<Tape> {
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 48000 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        unsafe {
            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 5_000_000, 0, &f, None)?;
            let t = Tape { data: client.GetService()?, client, ready: CreateEventW(None, false, false, None)? };
            t.client.SetEventHandle(t.ready)?;
            t.client.Start()?;
            Ok(t)
        }
    }
    fn output(d: &IMMDevice) -> Result<Tape> {
        Tape::start(unsafe { d.Activate(CLSCTX_ALL, None)? })
    }
    fn program(pid: u32) -> Result<Tape> {
        unsafe {
            let done = Arc::new(loud::sys::Signal::new());
            let handler: IActivateAudioInterfaceCompletionHandler = Done(done.clone()).into();
            let mut p = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
                },
            };
            let mut v: ManuallyDrop<PROPVARIANT> = ManuallyDrop::new(std::mem::zeroed());
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob = BLOB { cbSize: size_of_val(&p) as u32, pBlobData: &mut p as *mut _ as *mut u8 };
            let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*v), &handler)?;
            if WaitForSingleObject(done.handle(), 3000) != WAIT_OBJECT_0 {
                return Err(Error::from_hresult(HRESULT::from_win32(ERROR_TIMEOUT.0)));
            }
            let (mut hr, mut got) = (HRESULT(0), None);
            op.GetActivateResult(&mut hr, &mut got)?;
            hr.ok()?;
            Tape::start(got.ok_or(Error::from_hresult(E_NOINTERFACE))?.cast()?)
        }
    }
    /// Everything new: samples of two channels or `None` for silence, how many, and the time of the first one in ms.
    fn read(&self, mut f: impl FnMut(Option<&[f32]>, usize, f64)) -> Result<()> {
        unsafe {
            for _ in 0..100 {
                if self.data.GetNextPacketSize()? == 0 {
                    break;
                }
                let (mut p, mut n, mut flags, mut at) = (std::ptr::null_mut(), 0, 0, 0u64);
                self.data.GetBuffer(&mut p, &mut n, &mut flags, None, Some(&mut at))?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                f((!silent).then(|| std::slice::from_raw_parts(p as *const f32, n as usize * 2)), n as usize, at as f64 / 1e4);
                self.data.ReleaseBuffer(n)?;
            }
        }
        Ok(())
    }
}
impl Drop for Tape {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}

/// Where the slider stood, and since when.
type Past = Arc<Mutex<VecDeque<(f64, f32)>>>;
/// A change waits for Windows' next 10 ms, and the recording shows it [`LAG`] later. So in this packet it's the last one before that.
fn slider_at(past: &VecDeque<(f64, f32)>, at: f64) -> f32 {
    past.iter().rev().find(|x| x.0 <= at - LAG).or(past.front()).map_or(1.0, |x| x.1)
}
#[implement(IAudioSessionEvents)]
struct Moves(Past);
impl IAudioSessionEvents_Impl for Moves_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, volume: f32, mute: BOOL, _: *const GUID) -> Result<()> {
        self.0.lock().unwrap().push_back((now(), if mute.as_bool() { 0.0 } else { volume }));
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        Ok(())
    }
}

/// The program that is listened to.
struct Source {
    pid: u32,
    ctl: IAudioSessionControl2,
    vol: ISimpleAudioVolume,
    met: IAudioMeterInformation,
    said: IAudioSessionEvents,
    past: Past,
    tape: Option<Tape>,
    retry: f64,
}
impl Source {
    /// The loudest session of this program on this output.
    fn find(d: &IMMDevice, exe: &str) -> Result<Option<Source>> {
        unsafe {
            let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
            let e = m.GetSessionEnumerator()?;
            let mut best: Option<(f32, IAudioSessionControl2, u32)> = None;
            for i in 0..e.GetCount()? {
                let Ok(c) = e.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                let pid = c.GetProcessId().unwrap_or(0);
                let file = base::win::exe_of(pid).and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_lowercase()));
                if file.as_deref() != Some(exe) || c.GetState()? == AudioSessionStateExpired {
                    continue;
                }
                let plays = c.GetState()? == AudioSessionStateActive;
                let loud = plays as u8 as f32 + c.cast::<IAudioMeterInformation>()?.GetPeakValue().unwrap_or(0.0);
                if best.as_ref().is_none_or(|b| loud > b.0) {
                    best = Some((loud, c, pid));
                }
            }
            let Some((_, ctl, pid)) = best else { return Ok(None) };
            let past = Past::default();
            let said: IAudioSessionEvents = Moves(past.clone()).into();
            ctl.RegisterAudioSessionNotification(&said)?;
            let vol: ISimpleAudioVolume = ctl.cast()?;
            past.lock().unwrap().push_front((0.0, if vol.GetMute()?.as_bool() { 0.0 } else { vol.GetMasterVolume()? }));
            Ok(Some(Source { pid, met: ctl.cast()?, vol, ctl, said, past, tape: None, retry: 0.0 }))
        }
    }
    /// Its slider, also when Windows forgot to tell us.
    fn look(&self, t: f64) {
        let Ok(is) = (unsafe { self.vol.GetMute().and_then(|m| Ok(if m.as_bool() { 0.0 } else { self.vol.GetMasterVolume()? })) }) else { return };
        let mut p = self.past.lock().unwrap();
        if p.back().is_some_and(|x| (x.1 - is).abs() > 1e-6 && t - x.0 > 30.0) {
            p.push_back((t, is));
        }
        while p.len() > 2 && p[1].0 < t - 3000.0 {
            p.pop_front();
        }
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        unsafe {
            let _ = self.ctl.UnregisterAudioSessionNotification(&self.said);
        }
    }
}

/// The song as a number, and whether it plays. Titles stay in here, and only as a number nobody can read.
fn titles(song: Arc<Mutex<VecDeque<(f64, u32, f32)>>>, test: Option<PathBuf>) {
    std::thread::spawn(move || {
        base::win::com();
        let mut players = None;
        let (mut known, mut maybe, mut n) = (0u64, (0u64, 0.0f64), 0u32);
        loop {
            let t = now();
            let mut look = || -> Result<(u64, f32)> {
                if let Some(f) = &test {
                    let s = std::fs::read_to_string(f).unwrap_or_default();
                    let mut h = DefaultHasher::new();
                    s.hash(&mut h);
                    return Ok((if s.is_empty() { 0 } else { h.finish() | 1 }, 1.0));
                }
                if players.is_none() {
                    players = Some(Players::RequestAsync()?.join()?);
                }
                let m = players.as_ref().unwrap();
                let all: Vec<_> = m.GetSessions()?.into_iter().collect();
                let plays = |s: &windows::Media::Control::GlobalSystemMediaTransportControlsSession| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|x| x == Status::Playing || x == Status::Changing);
                let Some(s) = all.iter().find(|s| plays(s)).cloned().or_else(|| m.GetCurrentSession().ok()) else { return Ok((0, -1.0)) };
                let p = s.TryGetMediaPropertiesAsync()?.join()?;
                let (title, artist) = (p.Title()?.to_string(), p.Artist()?.to_string());
                let mut h = DefaultHasher::new();
                (&title, &artist).hash(&mut h);
                Ok((if title.is_empty() { 0 } else { h.finish() | 1 }, plays(&s) as u8 as f32))
            };
            let (is, plays) = look().unwrap_or_else(|_| {
                players = None;
                (0, -1.0)
            });
            let mut song = song.lock().unwrap();
            if is != 0 && is != known {
                if maybe.0 != is {
                    maybe = (is, t);
                } else if t - maybe.1 >= 350.0 {
                    // It stays, so it's the next song, and it has been since it was first seen. Those rows aren't written yet.
                    (known, n) = (is, n + 1);
                    song.iter_mut().filter(|s| s.0 >= maybe.1).for_each(|s| s.1 = n);
                }
            } else {
                maybe = (0, 0.0);
            }
            song.push_back((t, n, plays));
            drop(song);
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}

/// What the app says about this output. Read again when a file has changed.
#[derive(Clone, Copy)]
struct Limits {
    limit: f32,
    high: f32,
    raise: f32,
    correction: f32,
    most: (f32, f32),
    switches: [f32; 3],
}
struct Files {
    dir: PathBuf,
    seen: [Option<SystemTime>; 2],
    mem: Memory,
    set: base::Settings,
}
impl Files {
    fn look(&mut self) {
        for (i, name) in ["learned.json", "settings.json"].into_iter().enumerate() {
            let p = self.dir.join(name);
            let at = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            if at.is_none() || at == self.seen[i] {
                continue;
            }
            // It may be in the middle of being replaced. Then the next look finds it.
            let Ok(t) = std::fs::read_to_string(&p) else { continue };
            let before = std::mem::take(&mut self.mem.channels);
            let ok = if i == 0 { serde_json::from_str(&t).map(|m| self.mem = m).is_ok() } else { serde_json::from_str(&t).map(|s| self.set = s).is_ok() };
            if i == 1 || !ok {
                self.mem.channels = before;
            } else if self.seen[0].is_some() {
                for (k, v) in &self.mem.channels {
                    let was = before.get(k);
                    if was.is_none_or(|w| (w.lufs - v.lufs).abs() > 0.01 || w.seconds != v.seconds) {
                        println!("{:12.1} ms: the app knows an artist at {:.2} LUFS after {:.0} s, before that {}", now(), v.lufs, v.seconds, was.map_or("nothing".into(), |w| format!("{:.2} after {:.0} s", w.lufs, w.seconds)));
                    }
                }
            }
            if ok {
                self.seen[i] = at;
            }
        }
    }
    /// Looks at the files from now on, and whether somebody wants us to stop. The disk may take its time for that.
    fn watch(mut self, of: Arc<Mutex<(String, Option<Limits>)>>, stop: PathBuf, over: Arc<AtomicBool>) {
        std::thread::spawn(move || {
            loop {
                self.look();
                if stop.exists() {
                    over.store(true, Relaxed);
                }
                let id = of.lock().unwrap().0.clone();
                let l = self.limits(&id);
                of.lock().unwrap().1 = Some(l);
                std::thread::sleep(Duration::from_millis(150));
            }
        });
    }
    fn limits(&self, id: &str) -> Limits {
        let p = self.mem.outputs.get(id).copied().unwrap_or_default();
        let l = &self.set.loud;
        Limits {
            limit: p.limit.or(self.mem.limit).unwrap_or(NONE),
            high: p.high.unwrap_or(NONE),
            raise: p.raise,
            correction: p.correction + self.set.output(id).correction,
            most: p.under.unwrap_or((NONE, NONE)),
            switches: [l.even, l.gentle, l.guard].map(|b| b as u8 as f32),
        }
    }
}

/// What goes to the disk.
enum Paper {
    Row(Vec<u8>),
    Line(String),
}

fn wide(x: f32) -> f32 {
    if x <= 0.0 { NONE } else { to_db(x) }
}
/// Processor time of this program so far, in ms.
fn cost() -> f64 {
    let mut t = [FILETIME::default(); 4];
    let [a, b, k, u] = &mut t;
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), a, b, k, u);
    }
    [t[2], t[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e4).sum()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--check") {
        return check();
    }
    let after = |a: &str| args.iter().position(|x| x == a).and_then(|i| args.get(i + 1)).cloned();
    let Some(file) = args.first().filter(|a| !a.starts_with("--")).map(PathBuf::from) else { return eprintln!("where to? The file comes first") };
    if file.exists() {
        return eprintln!("{} is there already", file.display());
    }
    let exe = after("--exe").unwrap_or("firefox.exe".into()).to_lowercase();
    let end = after("--for").and_then(|v| v.parse::<f64>().ok()).unwrap_or(f64::INFINITY) * 1000.0;
    let dir = after("--files").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Why Is This So Loud"));
    if let Err(e) = run(&file, &exe, &dir, after("--output"), end, after("--titles").map(PathBuf::from)) {
        eprintln!("it ended: {e}");
        std::process::exit(1);
    }
}

fn run(file: &Path, exe: &str, dir: &Path, name: Option<String>, end: f64, test: Option<PathBuf>) -> std::result::Result<(), Box<dyn std::error::Error>> {
    base::win::com();
    unsafe {
        // Whoever comes too late misses sound. This needs about 1 % of a core.
        let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    let devices = Devices::new()?;
    let en: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let wanted = name.map(|n| devices.ids().unwrap_or_default().into_iter().find(|i| devices.open(i).is_ok_and(|o| o.full.to_lowercase().contains(&n.to_lowercase()))));
    if wanted.as_ref().is_some_and(|w| w.is_none()) {
        return Err("there is no such output".into());
    }
    let which = || wanted.clone().unwrap_or_else(|| devices.default());
    let mut files = Files { dir: dir.into(), seen: [None; 2], mem: Memory::default(), set: base::Settings::default() };
    files.look();
    let song: Arc<Mutex<VecDeque<(f64, u32, f32)>>> = Arc::default();
    titles(song.clone(), test);
    let known = files.mem.programs.iter().find(|(k, _)| k.file().eq_ignore_ascii_case(exe)).map(|(_, v)| (v.lufs, v.seconds));
    let mut columns: Vec<String> = FIRST.iter().map(|s| s.to_string()).collect();
    columns.extend(["L", "R"].iter().flat_map(|s| NAMES.iter().map(move |n| format!("{s}{n}"))));
    let head = serde_json::json!({
        "what": "loudness of songs, one row for every 10 ms", "version": 1, "columns": columns, "step_ms": 10, "nothing": NONE,
        "middle_hz": (0..BANDS).map(|n| 1000.0 * 10f64.powf((n as f64 - 16.0) / 10.0)).collect::<Vec<_>>(),
        "bands": "third-order Butterworth, edges at -3 dB, mean square in dBFS", "known_lufs_and_seconds": known, "settings_found": files.seen[1].is_some(), "limits_found": files.seen[0].is_some(),
    });
    let mut w = std::io::BufWriter::with_capacity(1 << 16, std::fs::File::create(file)?);
    let mut h = serde_json::to_vec(&head)?;
    assert!(h.len() < HEAD);
    h.resize(HEAD, 0);
    w.write_all(&h)?;
    w.flush()?;
    let (paper, papers) = mpsc::channel::<Paper>();
    let writer = std::thread::spawn(move || -> std::io::Result<()> {
        let mut flushed = std::time::Instant::now();
        while let Ok(p) = papers.recv() {
            match p {
                Paper::Row(b) => w.write_all(&b)?,
                Paper::Line(l) => println!("{l}"),
            }
            if flushed.elapsed().as_millis() > 1000 {
                flushed = std::time::Instant::now();
                w.flush()?;
            }
        }
        w.flush()
    });
    let say = |l: String| {
        let _ = paper.send(Paper::Line(l));
    };

    let stop = PathBuf::from(format!("{}.stop", file.display()));
    let _ = std::fs::remove_file(&stop);
    let (limits, stopped) = (Arc::new(Mutex::new((String::new(), None))), Arc::new(AtomicBool::new(false)));
    let found_limits = files.seen[0].is_some();
    files.watch(limits.clone(), stop.clone(), stopped.clone());
    let start = now();
    let (mut out, mut source): (Option<(Output, IMMDevice, Option<Tape>)>, Option<Source>) = (None, None);
    let (mut mine, mut all) = (Weights::new(true), Weights::new(false));
    let (mut tens, mut outs): (VecDeque<Ten>, VecDeque<Ten>) = Default::default();
    let mut meters: VecDeque<(f64, f32)> = VecDeque::new();
    // Everything that changes slowly, and since when it's so.
    let mut slow: VecDeque<(f64, Limits, (f32, f32, bool), f32, f32)> = VecDeque::new();
    let (mut looked, mut found, mut shown, mut rows, mut number, mut gaps, mut lost, mut slowest) = (0.0, 0.0, start, 0u64, 0u32, 0u32, 0.0f64, 0.0f64);
    let mut before = start;
    let mut last: Option<f64> = None;
    let mut heard: VecDeque<f32> = VecDeque::new();
    say(format!("{start:12.1} ms is second 0. Writing to {}. {}", file.display(), if found_limits { "The app's limits are there." } else { "No limits found!" }));
    loop {
        let t = now();
        slowest = slowest.max(t - std::mem::replace(&mut before, t));
        if t - looked > 200.0 {
            looked = t;
            if t - start > end || stopped.load(Relaxed) {
                break;
            }
            // Another output, or this one is gone: begin again there. The rest goes on.
            let id = which();
            if out.as_ref().is_none_or(|o| Some(&o.0.id) != id.as_ref() || o.0.volume().is_err()) {
                source = None;
                out = id.and_then(|id| {
                    let o = devices.open(&id).ok()?;
                    let d = unsafe { en.GetDevice(&HSTRING::from(id.as_str())) }.ok()?;
                    Some((o, d, None))
                });
                if let Some(o) = &out {
                    number += 1;
                    say(format!("{:6.1} s: output {number} ({}{}{})", (t - start) / 1000.0, o.0.sort, if o.0.headphones { ", headphones" } else { "" }, if o.0.hardware { ", sets its volume itself" } else { "" }));
                    *limits.lock().unwrap() = (o.0.id.clone(), None);
                }
            }
            if let Some((o, d, tape)) = &mut out {
                if tape.is_none() {
                    *tape = Tape::output(d).ok();
                }
                let l = limits.lock().unwrap().1;
                if let (Ok((v, level, mute)), Some(l)) = (o.volume(), l) {
                    let ear = Ear { curve: o.bluetooth && o.hardware, bottom: o.bottom, correction: l.correction };
                    let down = if ear.curve { ear.down(v) } else { level };
                    slow.push_back((t, l, (v, down, mute), ear.at_zero(down), number as f32));
                }
                let over = source.as_ref().is_some_and(|s| unsafe { s.ctl.GetState() }.map_or(true, |x| x == AudioSessionStateExpired));
                // While it's silent, another process of it may have begun to play.
                let silent = source.is_none() || tens.is_empty() && last.is_none_or(|l| t - l > 1500.0);
                if over || silent && t - found > 1000.0 {
                    found = t;
                    if let Ok(new) = Source::find(d, exe) {
                        if over || new.as_ref().is_some_and(|n| source.as_ref().is_none_or(|s| s.pid != n.pid)) {
                            if let Some(n) = &new {
                                say(format!("{:6.1} s: listening to process {}", (t - start) / 1000.0, n.pid));
                            }
                            source = new;
                            mine = Weights::new(true);
                        }
                    }
                }
            }
        }
        if let Some(s) = &mut source {
            s.look(t);
            meters.push_back((t, unsafe { s.met.GetPeakValue() }.unwrap_or(0.0)));
            if s.tape.is_none() && t >= s.retry {
                s.tape = Tape::program(s.pid).map_err(|e| say(format!("{:6.1} s: it can't be recorded: {e}", (t - start) / 1000.0))).ok();
                s.retry = t + 3000.0;
            }
            if let Some(x) = &s.tape {
                let past = s.past.lock().unwrap().clone();
                if x.read(|x, n, at| mine.add(x, n, at, slider_at(&past, at), &mut tens)).is_err() {
                    s.tape = None;
                }
            }
        }
        if let Some((_, _, tape)) = &mut out
            && let Some(x) = tape
            && x.read(|x, n, at| all.add(x, n, at, 1.0, &mut outs)).is_err()
        {
            *tape = None;
        }
        while tens.front().is_some_and(|x| t - x.at > WAIT) {
            let x = tens.pop_front().unwrap();
            // The same 10 ms, as the whole output has them. Both recordings use the same clock.
            while outs.len() > 1 && outs[1].at <= x.at + 5.0 {
                outs.pop_front();
            }
            let o = outs.front().filter(|o| (o.at - x.at).abs() < 7.0);
            while meters.len() > 1 && meters[1].0 <= x.at {
                meters.pop_front();
            }
            while slow.len() > 1 && slow[1].0 <= x.at {
                slow.pop_front();
            }
            let (n, plays) = {
                let mut s = song.lock().unwrap();
                while s.len() > 1 && s[1].0 <= x.at {
                    s.pop_front();
                }
                s.front().map_or((0, -1.0), |s| (s.1, s.2))
            };
            if let Some(l) = last.filter(|l| x.at - l > 12.0 && x.at - l < 1500.0) {
                (gaps, lost) = (gaps + 1, lost + x.at - l - 10.0);
            }
            last = Some(x.at);
            let muted = x.slider <= 0.0;
            let mut row = Vec::with_capacity(COLUMNS);
            row.extend([((x.at - start) / 1000.0) as f32, n as f32, plays]);
            row.extend(if muted { [NONE, NONE, NONE] } else { [x.k, x.peak, wide(x.slider)] });
            row.push(meters.front().map_or(NONE, |m| wide(m.1)));
            row.extend(o.map_or([NONE; 2], |o| [o.k, o.peak]));
            let (l, v, zero, number) = slow.front().map_or((None, (0.0, NONE, false), NONE, 0.0), |s| (Some(s.1), s.2, s.3, s.4));
            row.extend([if v.2 { NONE } else { v.1 }, v.0 * 100.0, zero]);
            row.extend(l.map_or([NONE; 9], |l| [l.limit, l.high, l.raise, l.correction, l.most.0, l.most.1, l.switches[0], l.switches[1], l.switches[2]]));
            row.push(number);
            match &x.bands {
                Some(b) if !muted => row.extend(b.iter()),
                _ => row.extend([NONE; LANES]),
            }
            debug_assert_eq!(row.len(), COLUMNS);
            let _ = paper.send(Paper::Row(row.iter().flat_map(|v| v.to_le_bytes()).collect()));
            rows += 1;
            heard.push_back(x.k);
            if heard.len() > 300 {
                heard.pop_front();
            }
            if t - shown > 10_000.0 {
                shown = t;
                let three = 10.0 * (heard.iter().map(|k| 10f64.powf(*k as f64 / 10.0)).sum::<f64>() / heard.len().max(1) as f64).max(1e-20).log10();
                say(format!(
                    "{:6.0} s: song {n}, by itself {three:6.1} LUFS = {:.0} dB, slider {:5.1} dB, limit {:.0} dB, {gaps} gaps with {lost:.0} ms, {:.1} % of a core",
                    (t - start) / 1000.0,
                    three as f32 + zero,
                    wide(x.slider),
                    l.map_or(0.0, |l| l.limit),
                    cost() / (t - start) * 100.0
                ));
            }
        }
        // While nothing plays, nobody takes them away.
        while outs.len() > 400 {
            outs.pop_front();
        }
        while meters.len() > 2000 {
            meters.pop_front();
        }
        let mut wait: Vec<HANDLE> = vec![];
        wait.extend(source.as_ref().and_then(|s| s.tape.as_ref()).map(|x| x.ready));
        wait.extend(out.as_ref().and_then(|o| o.2.as_ref()).map(|x| x.ready));
        if wait.is_empty() {
            std::thread::sleep(Duration::from_millis(50));
        } else {
            unsafe { WaitForMultipleObjects(&wait, false, 50) };
        }
    }
    say(format!(
        "done: {rows} rows in {:.0} s, {} songs, {gaps} gaps with {lost:.0} ms, longest wait {slowest:.0} ms, {:.2} % of a core",
        (now() - start) / 1000.0,
        song.lock().unwrap().back().map_or(0, |s| s.1),
        cost() / (now() - start) * 100.0
    ));
    drop(paper);
    writer.join().map_err(|_| "the writer crashed")??;
    let _ = std::fs::remove_file(&stop);
    Ok(())
}

/// The arithmetic with made-up sound.
fn check() {
    let mut seed = 1u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 8388608.0 - 1.0
    };
    let mean = |x: &[f32]| 10.0 * (x.iter().map(|v| 10f64.powf(*v as f64 / 10.0)).sum::<f64>() / x.len() as f64).log10();
    let run = |f: &mut dyn FnMut(usize) -> [f32; 2], gain: &dyn Fn(usize) -> f32| {
        let (mut w, mut out) = (Weights::new(true), VecDeque::new());
        for p in 0..500 {
            let g = gain(p);
            let x: Vec<f32> = (0..STEP).flat_map(|i| f(p * STEP + i).map(|v| v * g)).collect();
            w.add(Some(&x), STEP, p as f64 * 10.0, g, &mut out);
        }
        out.into_iter().skip(200).collect::<Vec<_>>()
    };
    let tone = |hz: f32, level: f32| move |i: usize| [10f32.powf(level / 20.0) * (i as f32 % 48000.0 * hz / 48000.0 * std::f32::consts::TAU).sin(); 2];
    println!("a tone of 997 Hz at -20 dBFS on both sides is -20 LUFS: {:.2}", mean(&run(&mut tone(997.0, -20.0), &|_| 1.0).iter().map(|x| x.k).collect::<Vec<_>>()));
    for (n, name) in NAMES.iter().enumerate() {
        let hz = 1000.0 * 10f32.powf((n as f32 - 16.0) / 10.0);
        let r = run(&mut tone(hz.round(), -10.0), &|_| 1.0);
        let b = |k: usize| mean(&r.iter().map(|x| x.bands.as_ref().unwrap()[k]).collect::<Vec<_>>());
        if n % 4 == 0 {
            println!("  {name} Hz at -10 dBFS (mean square -13.0): its band {:.2}, the one below {:.1}, above {:.1}", b(n), if n > 0 { b(n - 1) } else { -99.0 }, if n + 1 < BANDS { b(n + 1) } else { -99.0 });
        }
    }
    // Noise has power everywhere, so the bands have to add up. Above 18 and below 22 Hz there are none, so that is left out by hand.
    let mut pink = [0f32; 7];
    let mut p = |_| {
        let w = noise();
        for (x, (a, b)) in pink.iter_mut().zip([(0.99886, 0.0555179), (0.99332, 0.0750759), (0.969, 0.153852), (0.8665, 0.3104856), (0.55, 0.5329522), (-0.7616, -0.016898), (0.0, 0.115926)]) {
            *x = a * *x + b * w;
        }
        [(pink.iter().sum::<f32>() + w * 0.5362) * 0.05; 2]
    };
    let (mut total, mut n) = (0f64, 0usize);
    let r = run(
        &mut |i| {
            let x = p(i);
            if i >= 200 * STEP {
                (total, n) = (total + (x[0] as f64).powi(2), n + 1);
            }
            x
        },
        &|_| 1.0,
    );
    let sum = r.iter().map(|x| x.bands.as_ref().unwrap()[..BANDS].iter().map(|b| 10f64.powf(*b as f64 / 10.0)).sum::<f64>()).sum::<f64>() / r.len() as f64;
    println!("pink noise: all bands of one side together {:.2} dB, the sound itself {:.2} dB", 10.0 * sum.log10(), 10.0 * (total / n as f64).log10());
    // A slider that moves all the time makes no difference.
    let moves = |p: usize| 10f32.powf(-((p % 37) as f32) / 20.0);
    let (a, b) = (run(&mut tone(440.0, -14.0), &|_| 1.0), run(&mut tone(440.0, -14.0), &moves));
    let off = a.iter().zip(&b).map(|(a, b)| (a.k - b.k).abs().max((a.peak - b.peak).abs())).fold(0.0, f32::max);
    println!("with a slider that moves by up to 36 dB: {off:.4} dB off at most");
    let (t, mut w, mut out) = (std::time::Instant::now(), Weights::new(true), VecDeque::new());
    let x: Vec<f32> = (0..STEP * 2).map(|i| (i as f32 * 0.05).sin() * 0.2).collect();
    for i in 0..1000 {
        w.add(Some(&x), STEP, i as f64 * 10.0, 0.5, &mut out);
    }
    println!("10 s of sound take {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
}
