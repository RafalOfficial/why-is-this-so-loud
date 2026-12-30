//! Tools for the tests of the whole app that Python is too slow for.
//!
//!     proof listen 5s PID [PID ...]     records what these programs really play, behind their sliders, and prints for each of them one
//!                                       line of JSON: the loudness of every 100 ms, the highest point of every ms, and when it began
//!     proof busy 60s [threads]          keeps every core busy at the lowest priority, two minutes at most
//!
//! `listen` prints "listening" as soon as it hears all of them. Times are Windows' performance counter in ms.
#[allow(dead_code)]
#[path = "../../loud/src/meter.rs"]
mod meter;

use meter::{Meter, RATE, to_db};
use std::{
    io::Write,
    mem::ManuallyDrop,
    sync::{
        Arc, Barrier,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{
            Com::{StructuredStorage::*, *},
            Threading::*,
            Variant::VT_BLOB,
        },
    },
    core::*,
};

struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(Arc<Event>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        unsafe { SetEvent(self.0.0) }
    }
}
fn event() -> Result<Event> {
    Ok(Event(unsafe { CreateEventW(None, false, false, None)? }))
}

/// Opens a recording of one process and everything it started.
fn open(pid: u32) -> Result<IAudioClient> {
    unsafe {
        let done = Arc::new(event()?);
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
        if WaitForSingleObject(done.0, 5000) != WAIT_OBJECT_0 {
            return Err(Error::from_hresult(HRESULT::from_win32(ERROR_TIMEOUT.0)));
        }
        let (mut hr, mut got) = (HRESULT(0), None);
        op.GetActivateResult(&mut hr, &mut got)?;
        hr.ok()?;
        got.ok_or(Error::from_hresult(E_NOINTERFACE))?.cast()
    }
}

#[derive(Default)]
struct Heard {
    pieces: Vec<f32>,
    peaks: Vec<f32>,
    began: f64,
}
/// Records until `end`. Holes in the time are filled with silence, so every place in the lists has its moment.
fn hear(pid: u32, ready: &Barrier, end: &AtomicBool) -> Result<Heard> {
    base::win::com();
    let mut task = 0;
    let opened = (|| unsafe {
        let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task);
        let c = open(pid)?;
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2_000_000, 0, &f, None)?;
        let e = event()?;
        c.SetEventHandle(e.0)?;
        let r: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        Ok::<_, Error>((c, e, r))
    })();
    // Also when it failed, or the others would wait for ever.
    ready.wait();
    let (c, e, r) = opened?;
    let (mut m, mut h, mut top, mut n, mut next) = (Meter::default(), Heard::default(), 0f32, 0usize, 0f64);
    let mut push = |h: &mut Heard, x: [f32; 2]| {
        h.pieces.extend(m.push(x));
        top = top.max(x[0].abs()).max(x[1].abs());
        n += 1;
        if n == RATE / 1000 {
            h.peaks.push(to_db(top));
            (top, n) = (0.0, 0);
        }
    };
    while !end.load(Relaxed) {
        unsafe {
            WaitForSingleObject(e.0, 50);
            while r.GetNextPacketSize()? > 0 {
                let (mut p, mut k, mut flags, mut at) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                r.GetBuffer(&mut p, &mut k, &mut flags, None, Some(&mut at))?;
                let at = at as f64 / 1e4;
                if h.began == 0.0 {
                    h.began = at;
                } else if at - next > 1.5 {
                    (0..((at - next) * RATE as f64 / 1000.0).round() as usize).for_each(|_| push(&mut h, [0.0; 2]));
                }
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                for i in 0..k as usize {
                    push(&mut h, if silent { [0.0; 2] } else { *(p as *const [f32; 2]).add(i) });
                }
                next = at + k as f64 * 1000.0 / RATE as f64;
                r.ReleaseBuffer(k)?;
            }
        }
    }
    unsafe {
        let _ = c.Stop();
        let _ = CloseHandle(e.0);
    }
    Ok(h)
}

fn seconds(t: &str) -> Option<Duration> {
    t.strip_suffix('s')?.parse().ok().filter(|s| (0.0..=3600.0).contains(s)).map(Duration::from_secs_f32)
}
fn listen(time: Duration, pids: &[u32]) -> i32 {
    let (ready, end) = (Barrier::new(pids.len() + 1), AtomicBool::new(false));
    let mut failed = 0;
    std::thread::scope(|t| {
        let all: Vec<_> = pids.iter().map(|p| (p, t.spawn(|| hear(*p, &ready, &end)))).collect();
        ready.wait();
        println!("listening");
        let _ = std::io::stdout().flush();
        std::thread::sleep(time);
        end.store(true, Relaxed);
        for (p, t) in all {
            let round = |v: Vec<f32>| v.into_iter().map(|x| (x.max(-180.0) * 100.0).round() as i32).collect::<Vec<_>>();
            match t.join() {
                // Hundredths of a dB, as whole numbers.
                Ok(Ok(h)) => println!("{}", serde_json::json!({"pid": p, "began": h.began, "pieces": round(h.pieces), "peaks": round(h.peaks)})),
                other => {
                    failed += 1;
                    println!("{}", serde_json::json!({"pid": p, "error": other.map_or("crashed".into(), |r| r.err().map(|e| e.to_string()).unwrap_or_default())}));
                }
            }
        }
    });
    failed
}
fn busy(time: Duration, threads: usize) -> i32 {
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), IDLE_PRIORITY_CLASS);
    }
    let end = Instant::now() + time.min(Duration::from_secs(120));
    std::thread::scope(|t| {
        for i in 0..threads {
            t.spawn(move || {
                let mut x = i as u64 + 1;
                while Instant::now() < end {
                    (0..100_000).for_each(|_| x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407));
                    std::hint::black_box(x);
                }
            });
        }
    });
    0
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let time = a.get(1).and_then(|t| seconds(t));
    let numbers: Vec<u32> = a.iter().skip(2).filter_map(|p| p.parse().ok()).collect();
    std::process::exit(match (a.first().map(String::as_str), time) {
        (Some("listen"), Some(t)) if !numbers.is_empty() => listen(t, &numbers),
        (Some("busy"), Some(t)) => busy(t, numbers.first().map_or(std::thread::available_parallelism().map_or(4, |n| n.get()), |n| *n as usize)),
        _ => {
            eprintln!("proof listen 5s PID [PID ...]   or   proof busy 60s [threads]");
            2
        }
    });
}
