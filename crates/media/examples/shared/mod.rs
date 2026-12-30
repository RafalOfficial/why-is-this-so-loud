//! For the examples: starts test players and records what one program really plays.
#![allow(dead_code)]
use base::win::{self, Own};
use media::out::RATE;
use std::{
    io::{BufRead, BufReader, Write},
    mem::ManuallyDrop,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, channel},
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

fn app_runs() -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Own) else { return false };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all.0, &mut p).is_ok();
        while more {
            let n = String::from_utf16_lossy(&p.szExeFile).to_lowercase();
            if n.starts_with("why-is-this") || n.contains("rel-lab") {
                return true;
            }
            more = Process32NextW(all.0, &mut p).is_ok();
        }
    }
    false
}

/// Whatever happens to a test, its players go with it: Windows ends everything in a job when the last handle to it closes.
fn tie(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    windows::core::link!("kernel32.dll" "system" fn CreateJobObjectW(security: *const u8, name: *const u16) -> isize);
    windows::core::link!("kernel32.dll" "system" fn SetInformationJobObject(job: isize, class: i32, info: *const u32, len: u32) -> i32);
    windows::core::link!("kernel32.dll" "system" fn AssignProcessToJobObject(job: isize, process: isize) -> i32);
    static JOB: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    unsafe {
        let job = *JOB.get_or_init(|| {
            let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            // JOBOBJECT_EXTENDED_LIMIT_INFORMATION, 144 bytes, with only JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE set.
            let mut l = [0u32; 36];
            l[4] = 0x2000;
            SetInformationJobObject(j, 9, l.as_ptr(), 144);
            j
        });
        AssignProcessToJobObject(job, child.as_raw_handle() as isize);
    }
}

/// A `pretend_player` with its lines and the time they came at.
pub struct Pretend {
    pub child: Child,
    pub id: String,
    lines: Receiver<String>,
    pub said: Vec<(u64, String)>,
}
impl Pretend {
    pub fn start(id: &str, more: &[&str]) -> Pretend {
        Pretend::named("pretend_player.exe", id, more)
    }
    /// With another name for the exe: a copy is made.
    pub fn named(file: &str, id: &str, more: &[&str]) -> Pretend {
        let original = std::env::current_exe().unwrap().with_file_name("pretend_player.exe");
        let mut exe = original.clone();
        if file != "pretend_player.exe" {
            exe = std::env::temp_dir().join("media-lab").join(file);
            let _ = std::fs::copy(&original, &exe);
        }
        let mut child = Command::new(exe).args(["--id", id]).args(more).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        tie(&child);
        let (tx, lines) = channel();
        let o = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for l in BufReader::new(o).lines().map_while(|l| l.ok()) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let mut p = Pretend { child, id: id.into(), lines, said: vec![] };
        assert!(p.wait("ready", 5000).is_some(), "{id} doesn't start");
        p
    }
    pub fn tell(&mut self, t: &str) {
        let i = self.child.stdin.as_mut().unwrap();
        let _ = writeln!(i, "{t}");
        let _ = i.flush();
    }
    fn hear(&mut self, l: String) {
        let (t, w) = l.split_once(' ').unwrap_or(("0", &l));
        self.said.push((t.parse().unwrap_or(0), w.to_string()));
    }
    /// Waits for a line that begins like this and says when it happened. Older lines are forgotten.
    pub fn wait(&mut self, begins: &str, ms: u64) -> Option<(u64, String)> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            if let Some(i) = self.said.iter().position(|(_, l)| l.starts_with(begins)) {
                let r = self.said[i].clone();
                self.said.drain(..=i);
                return Some(r);
            }
            let l = self.lines.recv_timeout(end.saturating_duration_since(Instant::now())).ok()?;
            self.hear(l);
        }
    }
    /// Everything it said since the last look.
    pub fn news(&mut self) -> Vec<String> {
        while let Ok(l) = self.lines.try_recv() {
            self.hear(l);
        }
        self.said.drain(..).map(|(_, l)| l).collect()
    }
    /// Stops all its threads, as if it had crashed into a wall. Meanwhile **no** program on this PC gets a new list of players from
    /// Windows, so this waits until no copy of the app is running. Only for seconds!
    pub fn freeze(&self, on: bool) {
        for _ in 0..600 {
            if !on || !app_runs() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(!on || !app_runs(), "a copy of the app is running, so nothing is frozen now");
        use std::os::windows::io::AsRawHandle;
        windows::core::link!("ntdll.dll" "system" fn NtSuspendProcess(h: isize) -> i32);
        windows::core::link!("ntdll.dll" "system" fn NtResumeProcess(h: isize) -> i32);
        let h = self.child.as_raw_handle() as isize;
        unsafe { if on { NtSuspendProcess(h) } else { NtResumeProcess(h) } };
    }
}
impl Drop for Pretend {
    fn drop(&mut self) {
        self.freeze(false);
        self.tell("quit");
        for _ in 0..100 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(HANDLE);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        unsafe { SetEvent(self.0) }
    }
}

/// What one program plays, after its slider, left channel and right channel.
pub struct Ear {
    stop: Arc<AtomicBool>,
    h: Option<std::thread::JoinHandle<Result<(u64, Vec<[f32; 2]>)>>>,
}
impl Ear {
    /// One program, and nothing else. Windows needs a moment to attach: the first tenth of a second of a new stream can be missing.
    pub fn on(pid: u32) -> Ear {
        Ear::start(move |s, started| listen(pid, s, started))
    }
    /// Everything on an output, also what others play there.
    pub fn output(id: String) -> Ear {
        Ear::start(move |s, started| listen_output(&id, s, started))
    }
    fn start(f: impl FnOnce(&AtomicBool, &dyn Fn()) -> Result<(u64, Vec<[f32; 2]>)> + Send + 'static) -> Ear {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let (tx, rx) = channel();
        let h = std::thread::spawn(move || {
            win::com();
            let _fast = media::out::Fast::new();
            let r = f(&s, &|| {
                let _ = tx.send(());
            });
            if let Err(e) = &r {
                println!("the recording failed: {e}");
            }
            r
        });
        let _ = rx.recv_timeout(Duration::from_secs(5));
        Ear { stop, h: Some(h) }
    }
    /// The time of the first frame, in units of 100 ns, and all frames without gaps.
    pub fn off(mut self) -> (u64, Vec<[f32; 2]>) {
        self.stop.store(true, Relaxed);
        self.h.take().unwrap().join().unwrap().unwrap_or_default()
    }
}

fn listen_output(id: &str, stop: &AtomicBool, started: &dyn Fn()) -> Result<(u64, Vec<[f32; 2]>)> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let ac: IAudioClient = e.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
        // A stream of plain silence keeps the output running, so that the recording has no gaps.
        let hold = media::out::Stream::open(id, Duration::from_millis(200), false)?;
        hold.write(u32::MAX, |b| b.fill(0.0))?;
        hold.start()?;
        collect(&ac, false, stop, started, || {
            let _ = hold.write(u32::MAX, |b| b.fill(0.0));
        })
    }
}
fn listen(pid: u32, stop: &AtomicBool, started: &dyn Fn()) -> Result<(u64, Vec<[f32; 2]>)> {
    unsafe {
        let ev = Own(CreateEventW(None, false, false, None)?);
        let h: IActivateAudioInterfaceCompletionHandler = Done(ev.0).into();
        let mut p = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } },
        };
        let mut pv: ManuallyDrop<PROPVARIANT> = ManuallyDrop::new(std::mem::zeroed());
        let inner = &mut *pv.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: size_of_val(&p) as u32, pBlobData: &mut p as *mut _ as *mut u8 };
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*pv), &h)?;
        WaitForSingleObject(ev.0, 5000);
        let (mut hr, mut un) = (HRESULT(0), None);
        op.GetActivateResult(&mut hr, &mut un)?;
        hr.ok()?;
        collect(&un.ok_or(E_FAIL)?.cast()?, true, stop, started, || {})
    }
}
fn collect(ac: &IAudioClient, wake: bool, stop: &AtomicBool, started: &dyn Fn(), mut also: impl FnMut()) -> Result<(u64, Vec<[f32; 2]>)> {
    unsafe {
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        ac.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | if wake { AUDCLNT_STREAMFLAGS_EVENTCALLBACK } else { 0 }, 5_000_000, 0, &f, None)?;
        let e = Own(CreateEventW(None, false, false, None)?);
        if wake {
            ac.SetEventHandle(e.0)?;
        }
        let cc: IAudioCaptureClient = ac.GetService()?;
        ac.Start()?;
        started();
        let (mut x, mut first) = (vec![], None);
        while !stop.load(Relaxed) {
            WaitForSingleObject(e.0, if wake { 100 } else { 10 });
            also();
            while cc.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut fl, mut qpc) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                cc.GetBuffer(&mut p, &mut n, &mut fl, None, Some(&mut qpc))?;
                let t0 = *first.get_or_insert(qpc);
                // Nothing comes while the program is silent, so the clock says how much is missing.
                let at = (qpc.saturating_sub(t0) as u128 * RATE as u128 / 10_000_000) as usize;
                if at > x.len() + 480 {
                    x.resize(at, [0.0; 2]);
                }
                if fl & 2 != 0 {
                    x.resize(x.len() + n as usize, [0.0; 2]);
                } else {
                    x.extend(std::slice::from_raw_parts(p as *const f32, n as usize * 2).chunks_exact(2).map(|c| [c[0], c[1]]));
                }
                cc.ReleaseBuffer(n)?;
            }
        }
        let _ = ac.Stop();
        Ok((first.unwrap_or(0), x))
    }
}

/// The switch every example needs, so that nothing real is touched and nothing can be heard.
pub fn lab(real: bool) {
    let dir = std::env::temp_dir().join("media-lab");
    let _ = std::fs::create_dir_all(&dir);
    base::lab::set(base::lab::Lab { dir: Some(dir), output: Some("Steam Streaming Speakers".into()), only: Some("pretend".into()), door: None, real: if real { vec!["media".into()] } else { vec![] } });
    win::com();
}

/// Processor time this program has used so far, in ms, and its private memory in MB.
pub fn cost() -> (f64, f64) {
    use windows::Win32::System::ProcessStatus::*;
    let (mut c, mut e, mut k, mut u) = Default::default();
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u);
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
    }
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e4;
    (t(k) + t(u), m.PrivateUsage as f64 / 1e6)
}

/// Whether this player plays, by Windows' own word. `None` = it isn't there.
#[allow(dead_code)]
pub fn state_of(id: &str) -> Option<bool> {
    use windows::Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
    let m = Manager::RequestAsync().ok()?.join().ok()?;
    let s = m.GetSessions().ok()?.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|a| a.to_string().contains(id)))?;
    Some(s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == Status::Playing)
}
