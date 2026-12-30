//! A pretend program. It plays made-up sounds to one silent output, so that the volume half can be tested without touching
//! real programs and without a sound in the room. `pretend --help` explains it.
#[allow(dead_code)]
#[path = "../../../loud/src/meter.rs"]
mod meter;

use meter::{RATE, from_db, to_db};
use std::{
    f32::consts::TAU,
    io::Write,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::*,
        System::{Com::*, Performance::*, Threading::*},
    },
    core::*,
};

const HELP: &str = r#"pretend: a program that plays made-up sounds to a silent output, for tests

    pretend --out "Steam Streaming Speakers" [options] SCORE [SCORE ...]

It refuses the default output and stops at once when its output becomes the default. Several copies under other names
(pretend-game.exe) behave the same. Every SCORE is one sound session, all of them play at the same time.

A SCORE is a list of pieces with + between them. A piece is a name and what belongs to it, in any order:

    tone:2s:-20db:1000hz        a sine. -20db is its highest point below full scale, -20lufs its loudness
    noise:2s:-30lufs            white noise
    blast:300ms                 a tone at -1db
    silence:1s                  silence while the program keeps its stream running
    stop:1s                     silence with the stream stopped, so Windows calls the session inactive
    close:1s                    the stream is given back and opened again afterwards, as players do between two videos
    speech:20s:-20lufs          sentences and pauses, about 18 dB between average and peaks
    music:64s:-14lufs:part=16s:by=10db    quiet verse and loud chorus in turns, 10 dB apart, with drums
    game:60s:-1db:every=5s      footsteps twice a second at -31db, a shot at -1db every 5 s, a little wind
    steps:10s:-30db             footsteps alone
    shots:10s:-1db:every=2s     shots alone
    file:C:\x.f32:-14lufs       raw 48 kHz floats, one channel. With `stereo` two channels

    seed=3 in a piece makes another speech, music or noise.

Options
    --times N         play the scores N times      --forever       until it is ended
    --wait 400ms      open the sound only then, so that somebody can start to record this process before
    --hold 5s         stay alive that long afterwards, with the stream stopped
    --slider 2s=0.3   at that time the program moves its own slider. May be given several times
    --duck 2s..6s=0.2 meanwhile it turns the other copies in its folder down to that share, like a voice program does with everybody
    --save FILE       write what is played as raw 48 kHz floats, one channel. Further scores go to FILE.2, FILE.3 ...
    --no-persist      Windows forgets the slider afterwards. Real programs don't do that, so only when a test needs it
    --buffer 40ms     size of the sound buffer

It prints one line when the sound starts: `started PID TIME opened TIME TIME`, when the stream started, and when opening it
began and ended. The times are in 100 ns steps of Windows' performance counter.
"#;

type Res<T> = std::result::Result<T, String>;
fn win<T>(what: &str, r: windows::core::Result<T>) -> Res<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

// ---------------------------------------------------------------- made-up sounds

/// Always the same numbers for the same seed.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn noise(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}
fn samples(s: f32) -> usize {
    (s * RATE as f32) as usize
}
/// Rings at one frequency, like the hollow of a mouth.
struct Ring(f32, f32, f32, f32);
impl Ring {
    fn new(hz: f32, width: f32) -> Self {
        let r = (-std::f32::consts::PI * width / RATE as f32).exp();
        Ring(2.0 * r * (TAU * hz / RATE as f32).cos(), r * r, 0.0, 0.0)
    }
    fn step(&mut self, x: f32) -> f32 {
        let y = x + self.0 * self.2 - self.1 * self.3;
        self.3 = self.2;
        self.2 = y;
        y
    }
}
fn speech(n: usize, d: &mut Dice) -> Vec<f32> {
    let vowels = [(730.0, 1090.0, 2440.0), (270.0, 2290.0, 3010.0), (300.0, 870.0, 2240.0), (530.0, 1840.0, 2480.0), (570.0, 840.0, 2410.0)];
    let mut x = Vec::with_capacity(n);
    while x.len() < n {
        let (end, loud) = (x.len() + samples(d.range(1.5, 3.5)), d.range(-3.0, 3.0));
        while x.len() < end {
            if d.next() < 0.4 {
                let (m, a) = (samples(d.range(0.04, 0.09)), from_db(loud - 14.0));
                let mut last = 0.0;
                for i in 0..m {
                    let v = d.noise();
                    x.push((v - last) * a * (i as f32 / m as f32 * TAU / 2.0).sin());
                    last = v;
                }
            }
            let (m, a) = (samples(d.range(0.12, 0.26)), from_db(loud + d.range(-5.0, 3.0)));
            let v = vowels[(d.next() * 4.99) as usize];
            let mut rings = [Ring::new(v.0, 80.0), Ring::new(v.1, 110.0), Ring::new(v.2, 160.0)];
            let (f0, mut phase) = (d.range(95.0, 150.0), 0.0f32);
            for i in 0..m {
                let t = i as f32 / m as f32;
                phase += f0 * (1.0 - 0.15 * t) / RATE as f32;
                let pulse = if phase >= 1.0 {
                    phase -= 1.0;
                    1.0
                } else {
                    0.0
                };
                let o = rings[0].step(pulse) + 0.5 * rings[1].step(pulse) + 0.25 * rings[2].step(pulse);
                x.push(0.05 * o * a * (t * TAU / 2.0).sin().powf(0.6));
            }
        }
        x.resize(x.len() + samples(d.range(0.3, 0.9)), 0.0);
    }
    x.truncate(n);
    x
}
/// Quiet and loud parts in turns, each `part` seconds long. The quiet one is `by` dB below the loud one.
fn music(n: usize, part: f32, by: f32, d: &mut Dice) -> Vec<f32> {
    let (beat, roots) = (samples(0.5), [110.0, 87.31, 130.81, 98.0]);
    let (mut verse, mut chorus) = (vec![0f32; n], vec![0f32; n]);
    let mut last = 0.0;
    for i in 0..n {
        let (b, k) = (i / beat, i % beat);
        let t = k as f32 / RATE as f32;
        let s = i as f32 / RATE as f32;
        let root = roots[b / 8 % 4];
        let swell = 0.8 + 0.2 * (s * 0.7 * TAU).sin();
        let pad: f32 = [1.0, 1.25, 1.5, 2.0].iter().map(|r| (s * root * 2.0 * r * TAU).sin() + 0.3 * (s * root * 4.0 * r * TAU).sin()).sum::<f32>() * 0.05 * swell;
        let bass = (s * root / 2.0 * TAU).sin() * 0.25 * (-t * 4.0).exp();
        let v = d.noise();
        let hiss = v - last;
        last = v;
        let half = (i % (beat / 2)) as f32 / RATE as f32;
        let hat = hiss * 0.08 * (-half * 60.0).exp();
        let kick = (TAU * (50.0 * t + 3.0 * (1.0 - (-t * 30.0).exp()))).sin() * 0.9 * (-t * 14.0).exp();
        let snare = if b % 2 == 1 { v * 0.5 * (-t * 22.0).exp() } else { 0.0 };
        verse[i] = pad + 0.6 * bass + 0.7 * hat + 0.15 * kick;
        chorus[i] = 1.6 * pad + bass + hat + kick + snare;
    }
    let (lv, lc) = (meter::whole(&verse).unwrap_or(-30.0), meter::whole(&chorus).unwrap_or(-20.0));
    let g = from_db(lc - by - lv);
    (0..n).map(|i| if (i as f32 / RATE as f32 / part) as usize % 2 == 0 { verse[i] * g } else { chorus[i] }).collect()
}
fn steps(n: usize, top: f32, d: &mut Dice) -> Vec<f32> {
    let mut x = vec![0f32; n];
    let mut at = samples(0.2);
    while at < n {
        let a = from_db(top + d.range(-2.0, 0.0));
        let (mut low, mut step) = (0.0f32, vec![0f32; samples(0.12)]);
        for (i, s) in step.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            low += 0.09 * (d.noise() - low);
            *s = low * (1.0 - (-t * 600.0).exp()) * (-t * 35.0).exp();
        }
        let top = step.iter().fold(1e-9f32, |m, v| m.max(v.abs()));
        for (i, s) in step.iter().enumerate() {
            if let Some(o) = x.get_mut(at + i) {
                *o += s / top * a;
            }
        }
        at += samples(d.range(0.42, 0.55));
    }
    x
}
fn shots(n: usize, top: f32, every: f32, d: &mut Dice) -> Vec<f32> {
    let mut x = vec![0f32; n];
    let mut at = samples(every);
    while at < n {
        for i in 0..samples(0.6) {
            let t = i as f32 / RATE as f32;
            let v = d.noise() * (1.0 - (-t * 4000.0).exp()) * (-t * 11.0).exp();
            if let Some(o) = x.get_mut(at + i) {
                *o += v * from_db(top);
            }
        }
        at += samples(every);
    }
    x
}

// ---------------------------------------------------------------- the score

enum Part {
    /// Left and right are the same unless `stereo`.
    Sound(Vec<f32>),
    Stop(f32),
    Close(f32),
}
fn seconds(t: &str) -> Option<f32> {
    let (n, f) = t.strip_suffix("ms").map(|n| (n, 0.001)).or(t.strip_suffix('s').map(|n| (n, 1.0)))?;
    n.parse::<f32>().ok().map(|v| v * f).filter(|v| *v >= 0.0)
}
fn piece(text: &str) -> Res<Part> {
    let (name, rest) = text.split_once(':').unwrap_or((text, ""));
    let (mut len, mut peak, mut lufs, mut hz, mut part, mut by, mut every, mut seed, mut stereo) = (None, None, None, 1000.0, 16.0, 10.0, 5.0, 1u64, false);
    let mut file = String::new();
    let mut args = rest;
    if name == "file" {
        // A path has its own colon.
        let cut = rest.char_indices().skip(2).find(|(_, c)| *c == ':').map(|(i, _)| i).unwrap_or(rest.len());
        file = rest[..cut].into();
        args = rest.get(cut + 1..).unwrap_or("");
    }
    for a in args.split(':').filter(|a| !a.is_empty()) {
        let bad = || format!("I don't understand `{a}` in `{text}`");
        if a == "stereo" {
            stereo = true;
        } else if let Some(v) = a.strip_suffix("lufs") {
            lufs = Some(v.parse::<f32>().map_err(|_| bad())?);
        } else if let Some(v) = a.strip_prefix("by=") {
            by = v.trim_end_matches("db").parse().map_err(|_| bad())?;
        } else if let Some(v) = a.strip_prefix("part=") {
            part = seconds(v).ok_or_else(bad)?;
        } else if let Some(v) = a.strip_prefix("every=") {
            every = seconds(v).ok_or_else(bad)?;
        } else if let Some(v) = a.strip_prefix("seed=") {
            seed = v.parse().map_err(|_| bad())?;
        } else if let Some(v) = a.strip_suffix("db") {
            peak = Some(v.parse::<f32>().map_err(|_| bad())?);
        } else if let Some(v) = a.strip_suffix("hz") {
            hz = v.parse().map_err(|_| bad())?;
        } else {
            len = Some(seconds(a).ok_or_else(bad)?);
        }
    }
    match name {
        "stop" => return Ok(Part::Stop(len.unwrap_or(1.0))),
        "close" => return Ok(Part::Close(len.unwrap_or(1.0))),
        _ => {}
    }
    let n = samples(len.unwrap_or(if name == "blast" { 0.3 } else { 5.0 }));
    let mut d = Dice(seed);
    let mut x = match name {
        "silence" => return Ok(Part::Sound(vec![0.0; n])),
        "tone" | "blast" => (0..n).map(|i| (((i as f64 * hz as f64 / RATE as f64) % 1.0) as f32 * TAU).sin()).collect(),
        "noise" => (0..n).map(|_| d.noise()).collect(),
        "speech" => speech(n, &mut d),
        "music" => music(n, part.max(0.5), by, &mut d),
        "steps" => steps(n, peak.unwrap_or(-30.0), &mut d),
        "shots" => shots(n, peak.unwrap_or(-1.0), every.max(0.7), &mut d),
        "game" => {
            let top = peak.unwrap_or(-1.0);
            let (a, b) = (steps(n, top - 30.0, &mut d), shots(n, top, every.max(0.7), &mut d));
            let mut wind = 0.0f32;
            a.iter().zip(b).map(|(a, b)| {
                wind += 0.02 * (d.noise() - wind);
                a + b + wind * from_db(top - 42.0)
            }).collect()
        }
        "file" => {
            let raw = std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?;
            let x: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            if stereo { x.chunks_exact(2).map(|c| (c[0] + c[1]) / 2.0).collect() } else { x }
        }
        _ => return Err(format!("I don't know the sound `{name}`. Try --help")),
    };
    if let Some(l) = lufs {
        let g = from_db(l - meter::whole(&x).ok_or(format!("`{text}` is too quiet or too short to measure"))?);
        x.iter_mut().for_each(|v| *v *= g);
        let top = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        if top > 1.0 {
            // Real music at this loudness is squeezed as well. Round the tops off instead of cutting them.
            x.iter_mut().for_each(|v| *v = v.clamp(-3.0, 3.0));
            x.iter_mut().for_each(|v| *v = if v.abs() > 0.7 { v.signum() * (0.7 + 0.299 * ((v.abs() - 0.7) / 0.299).tanh()) } else { *v });
            eprintln!("`{text}`: peaks of {:.1} dB were rounded off", to_db(top));
        }
    } else if !matches!(name, "steps" | "shots" | "game") {
        let top = x.iter().fold(1e-9f32, |m, v| m.max(v.abs()));
        let want = match (peak, name) {
            (Some(p), _) => from_db(p),
            (None, "blast") => from_db(-1.0),
            (None, "file") => top,
            _ => from_db(-20.0),
        };
        x.iter_mut().for_each(|v| *v *= want / top);
    }
    Ok(Part::Sound(x))
}
/// Pieces that follow each other without a stop become one, so there is no gap between them.
fn score(text: &str) -> Res<Vec<Part>> {
    let mut all: Vec<Part> = vec![];
    for p in text.split('+').map(|p| piece(p.trim())) {
        match (all.last_mut(), p?) {
            (Some(Part::Sound(a)), Part::Sound(b)) => a.extend(b),
            (_, p) => all.push(p),
        }
    }
    Ok(all)
}

// ---------------------------------------------------------------- Windows

#[derive(Clone, Default)]
struct Opts {
    out: String,
    times: u32,
    forever: bool,
    wait: f32,
    hold: f32,
    sliders: Vec<(f32, f32)>,
    duck: Option<(f32, f32, f32)>,
    save: Option<String>,
    no_persist: bool,
    buffer: f32,
}
static END: AtomicBool = AtomicBool::new(false);

fn now() -> i64 {
    let (mut q, mut f) = (0i64, 1i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut q);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (q as i128 * 10_000_000 / f as i128) as i64
}
fn id(d: &IMMDevice) -> String {
    unsafe { d.GetId().map(|p| base::win::taken(p)).unwrap_or_default() }
}
fn devices() -> Res<IMMDeviceEnumerator> {
    win("sound devices", unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
}
/// Is this output what the person hears, for any kind of sound?
fn is_default(en: &IMMDeviceEnumerator, want: &str) -> bool {
    [eConsole, eMultimedia, eCommunications].iter().any(|r| unsafe { en.GetDefaultAudioEndpoint(eRender, *r) }.is_ok_and(|d| id(&d) == want))
}
fn find(name: &str) -> Res<IMMDevice> {
    let en = devices()?;
    unsafe {
        let all = win("outputs", en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE))?;
        for i in 0..win("outputs", all.GetCount())? {
            let Ok(d) = all.Item(i) else { continue };
            let n = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
            if n.to_lowercase().contains(&name.to_lowercase()) {
                if is_default(&en, &id(&d)) {
                    return Err(format!("`{n}` is a default output. Somebody could hear this, so I don't play."));
                }
                return Ok(d);
            }
        }
    }
    Err(format!("there is no active output with `{name}` in its name"))
}
fn format() -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 }
}
/// The first session is the one Windows gives every program. The others get fixed numbers, so the registry doesn't fill up.
fn session_id(i: usize) -> GUID {
    if i == 0 { GUID::zeroed() } else { GUID::from_u128(0x5e55_0000_7072_6574_656e_6400_0000_0000 + i as u128) }
}

/// An open sound stream.
struct Stream {
    ac: IAudioClient,
    rc: IAudioRenderClient,
    slider: ISimpleAudioVolume,
    ev: base::win::Own,
    size: u32,
    running: bool,
    opened: (i64, i64),
}
impl Stream {
    fn open(i: usize, d: &IMMDevice, o: &Opts) -> Res<Stream> {
        unsafe {
            let ac: IAudioClient = win("open the output", d.Activate(CLSCTX_ALL, None))?;
            let mut flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            if o.no_persist {
                flags |= AUDCLNT_STREAMFLAGS_NOPERSIST;
            }
            let opening = now();
            win("open a stream", ac.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, (o.buffer * 1e7) as i64, 0, &format(), Some(&session_id(i))))?;
            let opened = (opening, now());
            let ev = base::win::Own(win("event", CreateEventW(None, false, false, None))?);
            win("event", ac.SetEventHandle(ev.0))?;
            Ok(Stream { rc: win("stream", ac.GetService())?, size: win("stream", ac.GetBufferSize())?, slider: win("slider", ac.GetService())?, ac, ev, running: false, opened })
        }
    }
    /// Waits until everything has been played.
    fn drained(&self) {
        let t = Instant::now();
        while unsafe { self.ac.GetCurrentPadding() }.unwrap_or(0) > 0 && t.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn stop(&mut self) {
        self.drained();
        let _ = unsafe { self.ac.Stop() };
        self.running = false;
    }
}

fn play(i: usize, parts: &[Part], o: &Opts, said: &AtomicBool) -> Res<()> {
    let d = find(&o.out)?;
    unsafe {
        let mut task = 0;
        let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task);
    }
    let mut s = Some(Stream::open(i, &d, o)?);
    let mut moves = if i == 0 { o.sliders.clone() } else { vec![] };
    moves.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut round, t0) = (0, Instant::now());
    let mut tick = |s: &Stream| {
        while moves.last().is_some_and(|m| t0.elapsed().as_secs_f32() >= m.0) {
            if let Some((_, v)) = moves.pop() {
                let _ = unsafe { s.slider.SetMasterVolume(v, &GUID::zeroed()) };
            }
        }
    };
    let rest = |s: Option<&Stream>, seconds: f32, tick: &mut dyn FnMut(&Stream)| {
        let t = Instant::now();
        while t.elapsed().as_secs_f32() < seconds && !END.load(Ordering::Relaxed) {
            if let Some(s) = s {
                tick(s);
            }
            std::thread::sleep(Duration::from_millis(10).min(Duration::from_secs_f32(seconds)));
        }
    };
    while !END.load(Ordering::Relaxed) && (o.forever || round < o.times) {
        round += 1;
        for p in parts {
            match p {
                Part::Sound(x) => {
                    if s.is_none() {
                        s = Some(Stream::open(i, &d, o)?);
                    }
                    let Some(s) = s.as_mut() else { continue };
                    let mut at = 0;
                    while at < x.len() && !END.load(Ordering::Relaxed) {
                        let free = s.size - win("stream", unsafe { s.ac.GetCurrentPadding() })?;
                        let k = (free as usize).min(x.len() - at);
                        if k > 0 {
                            let b = unsafe { std::slice::from_raw_parts_mut(win("buffer", s.rc.GetBuffer(k as u32))? as *mut f32, k * 2) };
                            for (o, v) in b.chunks_exact_mut(2).zip(&x[at..]) {
                                o.fill(*v);
                            }
                            win("buffer", unsafe { s.rc.ReleaseBuffer(k as u32, 0) })?;
                            at += k;
                        }
                        if !s.running {
                            win("start", unsafe { s.ac.Start() })?;
                            s.running = true;
                            if !said.swap(true, Ordering::Relaxed) {
                                println!("started {} {} opened {} {}", std::process::id(), now(), s.opened.0, s.opened.1);
                                let _ = std::io::stdout().flush();
                            }
                        }
                        tick(s);
                        unsafe { WaitForSingleObject(s.ev.0, 200) };
                    }
                }
                Part::Stop(t) => {
                    if let Some(s) = &mut s {
                        s.stop();
                    }
                    rest(s.as_ref(), *t, &mut tick);
                }
                Part::Close(t) => {
                    if let Some(mut s) = s.take() {
                        s.stop();
                    }
                    rest(None, *t, &mut tick);
                }
            }
        }
    }
    if let Some(s) = &mut s {
        s.drained();
        if o.hold > 0.0 {
            s.stop();
            rest(Some(s), o.hold, &mut tick);
        }
    }
    Ok(())
}

/// What a voice program does: everybody else down, and later back to where they were. Only copies of this program next to it.
fn duck(out: &str, (from, to, share): (f32, f32, f32), t0: Instant) -> Res<()> {
    let d = find(out)?;
    let wait = |s: f32| {
        while t0.elapsed().as_secs_f32() < s && !END.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait(from);
    let mut old: Vec<(ISimpleAudioVolume, f32)> = vec![];
    unsafe {
        let m: IAudioSessionManager2 = win("sessions", d.Activate(CLSCTX_ALL, None))?;
        let e = win("sessions", m.GetSessionEnumerator())?;
        for i in 0..e.GetCount().unwrap_or(0) {
            let Some(s) = e.GetSession(i).ok().and_then(|s| s.cast::<IAudioSessionControl2>().ok()) else { continue };
            let pid = s.GetProcessId().unwrap_or(0);
            let here = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()));
            let ours = here.is_some() && base::win::exe_of(pid).is_some_and(|p| p.parent().map(|p| p.to_path_buf()) == here);
            if pid == std::process::id() || !ours {
                continue;
            }
            if let Ok(v) = s.cast::<ISimpleAudioVolume>() {
                let was = v.GetMasterVolume().unwrap_or(1.0);
                let _ = v.SetMasterVolume(was * share, &GUID::zeroed());
                old.push((v, was));
            }
        }
    }
    println!("ducked {} {}", old.len(), now());
    wait(to);
    for (v, was) in &old {
        unsafe {
            let _ = v.SetMasterVolume(*was, &GUID::zeroed());
        }
    }
    println!("unducked {} {}", old.len(), now());
    Ok(())
}

fn run() -> Res<()> {
    let mut o = Opts { times: 1, buffer: 0.04, ..Default::default() };
    let mut scores = vec![];
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or(format!("{a} needs a value"));
        let time = |t: &str| seconds(t).ok_or(format!("`{t}` isn't a time like 2s or 300ms"));
        match a.as_str() {
            "--help" | "-h" | "/?" => {
                println!("{HELP}");
                return Ok(());
            }
            "--out" => o.out = value()?,
            "--times" => o.times = value()?.parse().map_err(|_| "--times needs a number")?,
            "--forever" => o.forever = true,
            "--wait" => o.wait = time(&value()?)?,
            "--hold" => o.hold = time(&value()?)?,
            "--buffer" => o.buffer = time(&value()?)?,
            "--no-persist" => o.no_persist = true,
            "--save" => o.save = Some(value()?),
            "--slider" => {
                let v = value()?;
                let (t, s) = v.split_once('=').ok_or("--slider looks like 2s=0.3")?;
                o.sliders.push((time(t)?, s.parse().map_err(|_| "--slider looks like 2s=0.3")?));
            }
            "--duck" => {
                let v = value()?;
                let bad = "--duck looks like 2s..6s=0.2";
                let (t, s) = v.split_once('=').ok_or(bad)?;
                let (a, b) = t.split_once("..").ok_or(bad)?;
                o.duck = Some((time(a)?, time(b)?, s.parse().map_err(|_| bad)?));
            }
            a if a.starts_with("--") => return Err(format!("I don't know {a}. Try --help")),
            _ => scores.push(a),
        }
    }
    if o.out.is_empty() || scores.is_empty() {
        return Err("tell me --out OUTPUT and at least one SCORE. Try --help".into());
    }
    let scores = scores.iter().map(|s| score(s)).collect::<Res<Vec<_>>>()?;
    if let Some(f) = &o.save {
        for (i, s) in scores.iter().enumerate() {
            let mut b: Vec<u8> = vec![];
            for p in s {
                match p {
                    Part::Sound(x) => b.extend(x.iter().flat_map(|v| v.to_le_bytes())),
                    Part::Stop(t) | Part::Close(t) => b.resize(b.len() + samples(*t) * 4, 0),
                }
            }
            let f = if i == 0 { f.clone() } else { format!("{f}.{}", i + 1) };
            std::fs::write(&f, b).map_err(|e| format!("{f}: {e}"))?;
        }
    }
    base::win::com();
    std::thread::sleep(Duration::from_secs_f32(o.wait));
    let (mine, en, t0) = (id(&find(&o.out)?), devices()?, Instant::now());
    let said = AtomicBool::new(false);
    std::thread::scope(|t| {
        let (o, said) = (&o, &said);
        let players: Vec<_> = scores
            .iter()
            .enumerate()
            .map(|(i, s)| {
                t.spawn(move || {
                    base::win::com();
                    play(i, s, o, said)
                })
            })
            .collect();
        if let Some(k) = o.duck {
            t.spawn(move || {
                base::win::com();
                if let Err(e) = duck(&o.out, k, t0) {
                    eprintln!("{e}");
                }
            });
        }
        let mut refused = false;
        while players.iter().any(|p| !p.is_finished()) {
            if is_default(&en, &mine) {
                refused = true;
                END.store(true, Ordering::Relaxed);
                break;
            }
            for _ in 0..25 {
                if players.iter().all(|p| p.is_finished()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let mut result = Ok(());
        for p in players {
            result = result.and(p.join().unwrap_or(Err("a player crashed".into())));
        }
        END.store(true, Ordering::Relaxed);
        if refused { Err("the output became a default output, so I stopped".into()) } else { result }
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pretend: {e}");
            ExitCode::FAILURE
        }
    }
}
