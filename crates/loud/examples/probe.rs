//! Measures how Windows behaves, on the silent output only. Not part of the app.
use std::{
    process::{Child, Command},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{Endpoints::*, *},
        System::{Com::*, Performance::*, Threading::*},
    },
    core::*,
};
const OUT: &str = "Steam Streaming Speakers";

fn now() -> f64 {
    let (mut q, mut f) = (0i64, 1i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut q);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    q as f64 * 1000.0 / f as f64
}
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn QueryThreadCycleTime(h: windows::Win32::Foundation::HANDLE, c: *mut u64) -> i32;
}
fn cpu() -> f64 {
    let mut c = 0u64;
    unsafe {
        let _ = QueryThreadCycleTime(GetCurrentThread(), &mut c);
    }
    c as f64
}
/// Processor steps per microsecond.
fn mhz() -> f64 {
    let (a, t) = (cpu(), Instant::now());
    while t.elapsed() < Duration::from_millis(100) {}
    (cpu() - a) / t.elapsed().as_micros() as f64
}
fn out() -> IMMDevice {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let c = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).unwrap();
        for i in 0..c.GetCount().unwrap() {
            let d = c.Item(i).unwrap();
            if d.OpenPropertyStore(STGM_READ).unwrap().GetValue(&PKEY_Device_FriendlyName).unwrap().to_string().contains(OUT) {
                return d;
            }
        }
    }
    panic!("no output")
}
fn pretend(name: &str, args: &[&str]) -> Child {
    let dir = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    let lab = dir.join("lab");
    std::fs::create_dir_all(&lab).unwrap();
    let to = lab.join(format!("{name}.exe"));
    let _ = std::fs::copy(dir.join("pretend.exe"), &to);
    Command::new(to).args(["--out", OUT]).args(args).stdout(std::process::Stdio::null()).spawn().unwrap()
}
fn session(d: &IMMDevice, pid: u32) -> IAudioSessionControl2 {
    let t = Instant::now();
    loop {
        unsafe {
            let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None).unwrap();
            let e = m.GetSessionEnumerator().unwrap();
            for i in 0..e.GetCount().unwrap() {
                let s: IAudioSessionControl2 = e.GetSession(i).unwrap().cast().unwrap();
                if s.GetProcessId().unwrap_or(0) == pid {
                    return s;
                }
            }
        }
        assert!(t.elapsed().as_secs() < 5, "no session");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn cost() {
    let d = out();
    let mut c = pretend("pretend-cost", &["noise:20s:-30db"]);
    let s = session(&d, c.id());
    std::thread::sleep(Duration::from_millis(300));
    let (met, vol): (IAudioMeterInformation, ISimpleAudioVolume) = (s.cast().unwrap(), s.cast().unwrap());
    let m = mhz();
    let try_it = |name: &str, n: u32, f: &mut dyn FnMut(u32)| {
        let (a, t) = (cpu(), Instant::now());
        for i in 0..n {
            f(i);
        }
        println!("{name:38} {:7.2} us of our processor time, {:7.2} us until it returns", (cpu() - a) / m / n as f64, t.elapsed().as_micros() as f64 / n as f64);
    };
    unsafe {
        println!("processor {m:.0} steps per us");
        let dm: IAudioMeterInformation = d.Activate(CLSCTX_ALL, None).unwrap();
        let ev: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).unwrap();
        try_it("meter of a program", 5000, &mut |_| drop(met.GetPeakValue()));
        try_it("meter of the output", 5000, &mut |_| drop(dm.GetPeakValue()));
        try_it("read a slider", 5000, &mut |_| drop(vol.GetMasterVolume()));
        try_it("move a slider", 2000, &mut |i| drop(vol.SetMasterVolume(0.5 + (i % 2) as f32 * 0.1, &GUID::zeroed())));
        try_it("slider to the same value", 2000, &mut |_| drop(vol.SetMasterVolume(0.5, &GUID::zeroed())));
        try_it("state of a session", 5000, &mut |_| drop(s.GetState()));
        try_it("read the output's volume", 5000, &mut |_| drop(ev.GetMasterVolumeLevelScalar()));
        println!("output says: hardware support {:x}, volume {:.2} = {:.1} dB", ev.QueryHardwareSupport().unwrap(), ev.GetMasterVolumeLevelScalar().unwrap(), ev.GetMasterVolumeLevel().unwrap());
        println!("session id  {}", base::win::taken(s.GetSessionIdentifier().unwrap()));
        println!("instance id {}", base::win::taken(s.GetSessionInstanceIdentifier().unwrap()));
        println!("output id   {}", base::win::taken(d.GetId().unwrap()));
        vol.SetMasterVolume(1.0, &GUID::zeroed()).unwrap();
        let t = Instant::now();
        let e = loud::store::all();
        println!("{} stored sliders read in {:?}", e.len(), t.elapsed());
        for e in e.iter().filter(|e| e.id.contains("pretend")) {
            println!("   {e:?}");
        }
    }
    let _ = c.kill();
    let _ = c.wait();
}
/// When does Windows write a slider down, and what counts at the next start?
fn registry() {
    let d = out();
    let entry = |name: &str| loud::store::all().into_iter().find(|e| e.id.contains(&format!("{name}.exe")));
    let name = "pretend-memory";
    let mut c = pretend(name, &["noise:60s:-30db"]);
    let vol: ISimpleAudioVolume = session(&d, c.id()).cast().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    println!("running, never touched: {:?}, slider {:?}", entry(name), unsafe { vol.GetMasterVolume() });
    let set = |v: f32| unsafe { vol.SetMasterVolume(v, &GUID::zeroed()).unwrap() };
    set(0.5);
    let t = Instant::now();
    let mut key = None;
    while key.is_none() && t.elapsed() < Duration::from_secs(10) {
        key = entry(name).filter(|e| e.volume == Some(0.5)).map(|e| e.key);
    }
    println!("slider at 0.5 was in the registry after at most {:?}: {key:?}", t.elapsed());
    let Some(key) = key else { return };
    for v in [0.4f32, 0.3, 0.2, 0.25] {
        set(v);
        let t = Instant::now();
        while loud::store::read(&key).and_then(|e| e.volume) != Some(v) && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_micros(200));
        }
        println!("slider at {v}: written after {:?}", t.elapsed());
    }
    // Many small steps, as the guard does them.
    let (mut seen, mut last, t) = (0, 0.0, Instant::now());
    for i in 0..200 {
        set(0.3 + (i % 50) as f32 * 0.001);
        std::thread::sleep(Duration::from_millis(5));
        let v = loud::store::read(&key).and_then(|e| e.volume).unwrap_or(0.0);
        if v != last {
            seen += 1;
            last = v;
        }
    }
    println!("200 steps in {:?}: {seen} different values seen in the registry", t.elapsed());
    set(0.25);
    std::thread::sleep(Duration::from_millis(300));
    println!("our own value while it runs: write {}, then registry {:?}, slider {:?}", loud::store::write(&key, 0.9, false), loud::store::read(&key).and_then(|e| e.volume), unsafe { vol.GetMasterVolume() });
    std::thread::sleep(Duration::from_millis(1500));
    println!("1.5 s later: registry {:?}, slider {:?}", loud::store::read(&key).and_then(|e| e.volume), unsafe { vol.GetMasterVolume() });
    let _ = c.kill();
    let _ = c.wait();
    for ms in [0, 50, 200, 1000, 3000] {
        std::thread::sleep(Duration::from_millis(ms));
        println!("{ms} ms after its end: registry {:?}", loud::store::read(&key).and_then(|e| e.volume));
    }
    let mut c = pretend(name, &["noise:60s:-30db"]);
    let vol2: ISimpleAudioVolume = session(&d, c.id()).cast().unwrap();
    println!("started again: slider {:?}", unsafe { vol2.GetMasterVolume() });
    unsafe { vol2.SetMasterVolume(0.1, &GUID::zeroed()).unwrap() };
    std::thread::sleep(Duration::from_millis(300));
    let _ = c.kill();
    let _ = c.wait();
    // The object of the ended session is still in our hands.
    println!("after its end the old handle says {:?}, setting it: {:?}", unsafe { vol2.GetMasterVolume() }, unsafe { vol2.SetMasterVolume(0.8, &GUID::zeroed()) });
    std::thread::sleep(Duration::from_millis(500));
    println!("registry {:?}", loud::store::read(&key).and_then(|e| e.volume));
    drop(vol2);
    let mut c = pretend(name, &["noise:60s:-30db"]);
    let vol3: ISimpleAudioVolume = session(&d, c.id()).cast().unwrap();
    println!("started again: slider {:?}", unsafe { vol3.GetMasterVolume() });
    unsafe { vol3.SetMasterVolume(0.1, &GUID::zeroed()).unwrap() };
    std::thread::sleep(Duration::from_millis(300));
    let _ = c.kill();
    let _ = c.wait();
    drop(vol3);
    std::thread::sleep(Duration::from_millis(500));
    println!("ended low: registry {:?}; written by us: {}", loud::store::read(&key).and_then(|e| e.volume), loud::store::write(&key, 1.0, false));
    std::thread::sleep(Duration::from_millis(500));
    let mut c = pretend(name, &["noise:2s:-30db"]);
    let vol4: ISimpleAudioVolume = session(&d, c.id()).cast().unwrap();
    println!("started again after writing 1.0: slider {:?}", unsafe { vol4.GetMasterVolume() });
    let _ = c.wait();
}
/// The same with every handle given back, as after a crash of ours, and who wins between registry and service.
fn memory() {
    let d = out();
    unsafe {
        let t: IDeviceTopology = d.Activate(CLSCTX_ALL, None).unwrap();
        let c = t.GetConnector(0).unwrap();
        println!("connected to connector {:?}", c.GetConnectorIdConnectedTo().map(|p| base::win::taken(p)));
        println!("connected to device    {:?}", c.GetDeviceIdConnectedTo().map(|p| base::win::taken(p)));
    }
    let name = "pretend-memory";
    let find = || loud::store::all().into_iter().find(|e| e.id.contains(&format!("{name}.exe")));
    let slider = |d: &IMMDevice, c: &Child| session(d, c.id()).cast::<ISimpleAudioVolume>().unwrap();
    let set = |v: &ISimpleAudioVolume, x: f32| unsafe { v.SetMasterVolume(x, &GUID::zeroed()).unwrap() };
    let get = |v: &ISimpleAudioVolume| unsafe { v.GetMasterVolume().unwrap() };
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    // 1. The value is changed, all handles are gone at once, the program goes on.
    let mut c = pretend(name, &["noise:60s:-30db"]);
    set(&slider(&d, &c), 0.41);
    let Some(e) = find() else { return println!("no entry") };
    let reg = || loud::store::read(&e.key).and_then(|e| e.volume);
    nap(6000);
    println!("1. set 0.41 and let go: registry after 6 s {:?}, slider {}", reg(), get(&slider(&d, &c)));
    // 2. The program ends within the 5 s, nobody holds a handle.
    set(&slider(&d, &c), 0.42);
    nap(500);
    let _ = c.kill();
    let _ = c.wait();
    for ms in [0, 100, 1000, 6000] {
        nap(ms);
        println!("2. set 0.42, ended 0.5 s later, {ms} ms on: registry {:?}", reg());
    }
    // 3. Program not running, registry written by us.
    println!("3. written while closed: {}", loud::store::write(&e.key, 0.73, false));
    let mut c = pretend(name, &["noise:60s:-30db"]);
    println!("3. its next start has {}", get(&slider(&d, &c)));
    // 4. Low while running and written down low; the original goes into the registry behind Windows' back; the program ends.
    set(&slider(&d, &c), 0.1);
    nap(6000);
    println!("4. low for 6 s: registry {:?}; original written: {}", reg(), loud::store::write(&e.key, 0.74, false));
    nap(1000);
    println!("4. slider still {}", get(&slider(&d, &c)));
    let _ = c.kill();
    let _ = c.wait();
    nap(6000);
    println!("4. 6 s after its end: registry {:?}", reg());
    let mut c = pretend(name, &["noise:60s:-30db"]);
    println!("4. next start has {}", get(&slider(&d, &c)));
    // 5. We hold the handle, the program ends, we set the original and let go at once.
    let v = slider(&d, &c);
    set(&v, 0.1);
    nap(6000);
    let _ = c.kill();
    let _ = c.wait();
    nap(30);
    set(&v, 0.75);
    drop(v);
    println!("5. set through the old handle, registry now {:?}", reg());
    let mut c = pretend(name, &["noise:60s:-30db"]);
    println!("5. next start has {}", get(&slider(&d, &c)));
    let _ = c.kill();
    let _ = c.wait();
    nap(7000);
    println!("5. later the registry says {:?}", reg());
    // 6. The same, but the old handle stays with us and the registry is written too.
    let mut c = pretend(name, &["noise:60s:-30db"]);
    let v = slider(&d, &c);
    set(&v, 0.1);
    nap(5500);
    let _ = c.kill();
    let _ = c.wait();
    set(&v, 0.76);
    nap(1000);
    println!("6. 1 s after setting it: registry {:?}", reg());
    nap(5000);
    println!("6. 6 s after setting it: registry {:?}", reg());
    drop(v);
    // 7. Two copies, as with a browser that opens a second process.
    let mut a = pretend(name, &["noise:20s:-30db"]);
    let va = slider(&d, &a);
    set(&va, 0.2);
    let mut b = pretend(name, &["noise:20s:-30db"]);
    let vb = slider(&d, &b);
    println!("7. first copy set to 0.2, second copy starts with {}", get(&vb));
    set(&vb, 0.6);
    println!("7. second set to 0.6: first {}, second {}", get(&va), get(&vb));
    let _ = (a.kill(), a.wait(), b.kill(), b.wait());
    let _ = loud::store::write(&e.key, 1.0, false);
}
/// Who writes the registry, and how long does the service remember?
fn memory2() {
    let d = out();
    let name = "pretend-memory2";
    let slider = |c: &Child| session(&d, c.id()).cast::<ISimpleAudioVolume>().unwrap();
    let set = |v: &ISimpleAudioVolume, x: f32| unsafe { v.SetMasterVolume(x, &GUID::zeroed()).unwrap() };
    let get = |v: &ISimpleAudioVolume| unsafe { v.GetMasterVolume().unwrap() };
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    let mut c = pretend(name, &["noise:300s:-30db"]);
    let v = slider(&c);
    set(&v, 0.9);
    nap(6000);
    let Some(e) = loud::store::all().into_iter().find(|e| e.id.contains(&format!("{name}.exe"))) else { return println!("no entry") };
    let reg = || loud::store::read(&e.key).and_then(|e| e.volume);
    println!("a. held for 6 s after 0.9: registry {:?}", reg());
    set(&v, 0.5);
    nap(3000);
    let v2 = slider(&c);
    drop(v);
    nap(4000);
    println!("a. 0.5, let go after 3 s while a new handle is open: registry {:?}", reg());
    let (t, mut seen) = (Instant::now(), vec![]);
    while t.elapsed() < Duration::from_secs(17) {
        set(&v2, 0.3 + (t.elapsed().as_millis() % 1000) as f32 * 1e-4);
        nap(100);
        let r = reg();
        if seen.last().map(|(_, x)| x) != Some(&r) {
            seen.push((t.elapsed().as_millis(), r));
        }
    }
    println!("b. moved every 100 ms for 17 s, registry changed at: {seen:?}");
    set(&v2, 0.33);
    let mut b = pretend(name, &["silence:3s"]);
    println!("d. first copy just set to 0.33, a second copy starts with {}", get(&slider(&b)));
    let _ = (b.kill(), b.wait());
    nap(6000);
    println!("d. registry {:?}", reg());
    let mut b = pretend(name, &["silence:3s"]);
    println!("d. first copy at 0.33 for 6 s, a second copy starts with {}", get(&slider(&b)));
    let _ = (b.kill(), b.wait());
    drop(v2);
    set(&slider(&c), 0.21);
    let _ = (c.kill(), c.wait());
    println!("c. ended at 0.21, written 0.8 into the registry: {}", loud::store::write(&e.key, 0.8, false));
    for s in [5, 60, 120] {
        nap(s * 1000);
        let mut b = pretend(name, &["silence:3s"]);
        println!("c. started after another {s} s: slider {}, registry {:?}", get(&slider(&b)), reg());
        let _ = (b.kill(), b.wait());
    }
    // Does muting get remembered the same way?
    let _ = loud::store::write(&e.key, 1.0, false);
}
struct Rec {
    ac: IAudioClient,
    cc: IAudioCaptureClient,
    ev: windows::Win32::Foundation::HANDLE,
}
fn fmt() -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 48000 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 }
}
/// The mix of the whole output.
fn mix(d: &IMMDevice, event: bool, ms: i64) -> Rec {
    unsafe {
        let ac: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
        let mut fl = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if event {
            fl |= AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        }
        ac.Initialize(AUDCLNT_SHAREMODE_SHARED, fl, ms * 10_000, 0, &fmt(), None).unwrap();
        let ev = CreateEventW(None, false, false, None).unwrap();
        if event {
            ac.SetEventHandle(ev).unwrap();
        }
        let cc = ac.GetService().unwrap();
        ac.Start().unwrap();
        Rec { ac, cc, ev }
    }
}
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(windows::Win32::Foundation::HANDLE);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _o: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        unsafe { SetEvent(self.0) }
    }
}
/// One program.
fn one(pid: u32, event: bool, ms: i64) -> Rec {
    use windows::Win32::System::{Com::StructuredStorage::*, Variant::VT_BLOB};
    unsafe {
        let ev = CreateEventW(None, false, false, None).unwrap();
        let h: IActivateAudioInterfaceCompletionHandler = Done(ev).into();
        let mut p = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } },
        };
        let mut pv: std::mem::ManuallyDrop<PROPVARIANT> = std::mem::ManuallyDrop::new(std::mem::zeroed());
        let inner = &mut *pv.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: size_of_val(&p) as u32, pBlobData: &mut p as *mut _ as *mut u8 };
        let t = Instant::now();
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*pv), &h).unwrap();
        WaitForSingleObject(ev, 5000);
        let (mut hr, mut un) = (HRESULT(0), None);
        op.GetActivateResult(&mut hr, &mut un).unwrap();
        hr.ok().unwrap();
        let ac: IAudioClient = un.unwrap().cast().unwrap();
        let mut fl = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if event {
            fl |= AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        }
        ac.Initialize(AUDCLNT_SHAREMODE_SHARED, fl, ms * 10_000, 0, &fmt(), None).unwrap();
        let e2 = CreateEventW(None, false, false, None).unwrap();
        if event {
            ac.SetEventHandle(e2).unwrap();
        }
        let cc = ac.GetService().unwrap();
        ac.Start().unwrap();
        println!("recording of one program: ready after {:?}, buffer {:?}, latency {:?}", t.elapsed(), ac.GetBufferSize(), ac.GetStreamLatency());
        Rec { ac, cc, ev: e2 }
    }
}
/// Hands over each packet: samples, flags, time of its first sample in ms.
fn drain(r: &Rec, mut f: impl FnMut(&[f32], u32, f64)) -> u32 {
    let mut k = 0;
    unsafe {
        while r.cc.GetNextPacketSize().unwrap_or(0) > 0 {
            let (mut p, mut n, mut fl, mut q) = (std::ptr::null_mut(), 0, 0, 0u64);
            if r.cc.GetBuffer(&mut p, &mut n, &mut fl, None, Some(&mut q)).is_err() {
                break;
            }
            f(std::slice::from_raw_parts(p as *const f32, n as usize * 2), fl, q as f64 / 1e4);
            let _ = r.cc.ReleaseBuffer(n);
            k += 1;
        }
    }
    k
}
fn total_cpu() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u);
    }
    let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e4;
    f(k) + f(u)
}
/// What does it cost to wake up in step with the sound?
fn ticks() {
    let d = out();
    let mut c = pretend("pretend-ticks", &["noise:120s:-30db"]);
    let s = session(&d, c.id());
    let met: IAudioMeterInformation = s.cast().unwrap();
    let m = mhz();
    let secs = 8.0;
    let run = |name: &str, f: &mut dyn FnMut()| {
        let (a, p, t, mut n) = (cpu(), total_cpu(), Instant::now(), 0);
        while t.elapsed().as_secs_f64() < secs {
            f();
            n += 1;
        }
        let s = t.elapsed().as_secs_f64();
        println!("{name:62} {:6.1} times a second, this thread {:5.3} %, whole process {:5.2} % of one core", n as f64 / s, (cpu() - a) / m / s / 1e4, (total_cpu() - p) / s / 10.0);
    };
    for ms in [2u64, 5, 10] {
        let t = base::win::Tick::new();
        run(&format!("timer, {ms} ms"), &mut || t.sleep(Duration::from_millis(ms)));
        run(&format!("timer, {ms} ms, one meter"), &mut || {
            t.sleep(Duration::from_millis(ms));
            let _ = unsafe { met.GetPeakValue() };
        });
    }
    {
        let r = mix(&d, true, 40);
        run("event of the output's recording, thrown away", &mut || {
            unsafe { WaitForSingleObject(r.ev, 100) };
            drain(&r, |_, _, _| {});
        });
        let mut top = 0f32;
        run("event of the output's recording, highest point looked up", &mut || {
            unsafe { WaitForSingleObject(r.ev, 100) };
            drain(&r, |x, _, _| top = x.iter().fold(0f32, |m, v| m.max(v.abs())));
        });
        run("the same and one meter", &mut || {
            unsafe { WaitForSingleObject(r.ev, 100) };
            drain(&r, |x, _, _| top = x.iter().fold(0f32, |m, v| m.max(v.abs())));
            let _ = unsafe { met.GetPeakValue() };
        });
        unsafe { r.ac.Stop().unwrap() };
    }
    {
        let r = one(c.id(), true, 20);
        run("event of a program's recording, thrown away", &mut || {
            unsafe { WaitForSingleObject(r.ev, 100) };
            drain(&r, |_, _, _| {});
        });
        unsafe { r.ac.Stop().unwrap() };
    }
    for ms in [200i64, 1000] {
        let r = one(c.id(), false, ms);
        let (t, mut n, mut most) = (base::win::Tick::new(), 0usize, 0);
        let (mut last, mut gaps) = (0.0, 0);
        run(&format!("a program's recording, buffer {ms} ms, fetched every 100 ms"), &mut || {
            t.sleep(Duration::from_millis(100));
            let k = drain(&r, |x, _, q| {
                n += x.len() / 2;
                if last > 0.0 && (q - last - 10.0f64).abs() > 0.5 {
                    gaps += 1;
                }
                last = q;
            });
            most = most.max(k);
        });
        println!("     {:.3} s of sound in {secs} s, at most {most} packets at once, {gaps} gaps", n as f64 / 48000.0);
        let mut meter = loud::meter::Meter::default();
        run("     the same with loudness measured", &mut || {
            t.sleep(Duration::from_millis(100));
            drain(&r, |x, _, _| {
                for c in x.chunks_exact(2) {
                    meter.push([c[0], c[1]]);
                }
            });
        });
        unsafe { r.ac.Stop().unwrap() };
    }
    let _ = (c.kill(), c.wait());
}
/// How long after moving a slider does the sound change, and where is that in the recordings?
fn lag() {
    let d = out();
    let mut c = pretend("pretend-lag", &["tone:60s:-20db"]);
    let s = session(&d, c.id());
    let vol: ISimpleAudioVolume = s.cast().unwrap();
    let met: IAudioMeterInformation = s.cast().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let (a, b) = (mix(&d, true, 200), one(c.id(), false, 1000));
    let (mut xa, mut xb): (Vec<(f64, f32)>, Vec<(f64, f32)>) = (vec![], vec![]);
    let mut sets = vec![];
    let t = base::win::Tick::new();
    let mut handed = (vec![], vec![]);
    for i in 0..60 {
        let v = if i % 2 == 0 { 0.1 } else { 1.0 };
        let at = now();
        unsafe { vol.SetMasterVolume(v, &GUID::zeroed()).unwrap() };
        sets.push((at, now(), v));
        for _ in 0..(20 + i % 7) {
            t.sleep(Duration::from_millis(5));
            for (r, x, h) in [(&a, &mut xa, &mut handed.0), (&b, &mut xb, &mut handed.1)] {
                drain(r, |p, _, q| {
                    h.push(now() - q);
                    // 1 kHz: every millisecond has its own highest point.
                    for (k, w) in p.chunks(96).enumerate() {
                        x.push((q + k as f64, w.iter().fold(0f32, |m, v| m.max(v.abs()))));
                    }
                });
            }
        }
    }
    let _ = unsafe { met.GetPeakValue() };
    for (name, x, h) in [("output", &xa, &mut handed.0), ("program", &xb, &mut handed.1)] {
        let (mut first, mut done) = (vec![], vec![]);
        for (at, _, v) in &sets[1..] {
            let (from, to) = (if *v < 0.5 { 0.1f32 } else { 0.01 }, 0.1 * v);
            let w: Vec<_> = x.iter().filter(|(t, _)| *t > at - 60.0 && *t < at + 90.0).collect();
            if let Some(i) = w.iter().position(|(_, p)| (p - from).abs() > 0.1 * from.max(to)) {
                first.push(w[i].0 - at);
                if let Some(j) = w[i..].iter().position(|(_, p)| (p - to).abs() < 0.02 * from.max(to)) {
                    done.push(w[i + j].0 - at);
                }
            }
        }
        for v in [&mut first, &mut done, h] {
            v.sort_by(|a, b| a.total_cmp(b));
        }
        let q = |v: &Vec<f64>| if v.is_empty() { "nothing".into() } else { format!("{:.1} / {:.1} / {:.1}", v[v.len() / 20], v[v.len() / 2], v[v.len() - 1 - v.len() / 20]) };
        println!("recording of the {name}: by its own clock the change begins {} ms after the call and is complete after {}; packets were handed over {} ms after their time stamp (5 % / median / 95 %, n {})", q(&first), q(&done), q(h), first.len());
    }
    let _ = (c.kill(), c.wait());
}
/// Volume of the silent output: percent against dB, and whether it shows in recordings and meters.
fn taper() {
    let d = out();
    let ev: IAudioEndpointVolume = unsafe { d.Activate(CLSCTX_ALL, None).unwrap() };
    let dm: IAudioMeterInformation = unsafe { d.Activate(CLSCTX_ALL, None).unwrap() };
    let was = unsafe { ev.GetMasterVolumeLevelScalar().unwrap() };
    let (mut lo, mut hi, mut st) = (0.0, 0.0, 0.0);
    unsafe { ev.GetVolumeRange(&mut lo, &mut hi, &mut st).unwrap() };
    println!("range {lo} to {hi} dB in steps of {st}");
    for p in [1.0, 0.95, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1, 0.05, 0.04, 0.03, 0.02, 0.01, 0.0f32] {
        unsafe { ev.SetMasterVolumeLevelScalar(p, &GUID::zeroed()).unwrap() };
        print!("{:.0}% {:.2}  ", p * 100.0, unsafe { ev.GetMasterVolumeLevel().unwrap() });
    }
    println!();
    unsafe { ev.SetMasterVolumeLevelScalar(1.0, &GUID::zeroed()).unwrap() };
    let mut c = pretend("pretend-taper", &["tone:20s:-20db"]);
    let s = session(&d, c.id());
    let met: IAudioMeterInformation = s.cast().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let (a, b) = (mix(&d, true, 200), one(c.id(), true, 20));
    for v in [1.0, 0.5, 0.1f32] {
        unsafe { ev.SetMasterVolumeLevelScalar(v, &GUID::zeroed()).unwrap() };
        std::thread::sleep(Duration::from_millis(200));
        let mut top = [0f32; 2];
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(10));
            for (r, t) in [(&a, 0), (&b, 1)] {
                drain(r, |x, _, _| top[t] = x.iter().fold(0f32, |m, v| m.max(v.abs())));
            }
        }
        unsafe { println!("output at {:.0} %: recording of the output {:.4}, of the program {:.4}, program's meter {:.4}, output's meter {:.4}", v * 100.0, top[0], top[1], met.GetPeakValue().unwrap(), dm.GetPeakValue().unwrap()) };
    }
    unsafe { ev.SetMasterVolumeLevelScalar(was, &GUID::zeroed()).unwrap() };
    unsafe {
        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None).unwrap();
        let e = m.GetSessionEnumerator().unwrap();
        for i in 0..e.GetCount().unwrap() {
            let s: IAudioSessionControl2 = e.GetSession(i).unwrap().cast().unwrap();
            println!("   session of {} (we are {}): state {:?}, pings {}", s.GetProcessId().unwrap_or(0), std::process::id(), s.GetState().unwrap().0, s.IsSystemSoundsSession().0 == 0);
        }
    }
    let _ = (c.kill(), c.wait());
}
/// Who has a sound session on the silent output right now, for a while.
fn who() {
    let d = out();
    let t = Instant::now();
    let mut seen: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
    while t.elapsed() < Duration::from_secs(std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(5)) {
        unsafe {
            let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None).unwrap();
            let e = m.GetSessionEnumerator().unwrap();
            for i in 0..e.GetCount().unwrap() {
                let s: IAudioSessionControl2 = e.GetSession(i).unwrap().cast().unwrap();
                let pid = s.GetProcessId().unwrap_or(0);
                let exe = base::win::exe_of(pid).map(|p| p.display().to_string()).unwrap_or_default();
                let x = seen.entry(format!("{pid} {exe}")).or_default();
                x.0 += 1;
                x.1 += (s.GetState().unwrap() == AudioSessionStateActive) as u32;
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    for (k, (n, a)) in seen {
        println!("seen {n} times, playing {a} times: {k}");
    }
}
#[implement(IAudioSessionNotification)]
struct First(std::sync::Arc<std::sync::Mutex<Vec<(f64, f64, f32)>>>, i32);
impl IAudioSessionNotification_Impl for First_Impl {
    fn OnSessionCreated(&self, s: Ref<IAudioSessionControl>) -> Result<()> {
        let a = now();
        let c: IAudioSessionControl2 = s.ok()?.cast()?;
        let pid = unsafe { c.GetProcessId()? };
        // Only our own copies.
        if !base::win::exe_of(pid).is_some_and(|e| e.to_string_lossy().contains("loudborn")) {
            return Ok(());
        }
        let v: ISimpleAudioVolume = c.cast()?;
        let was = unsafe { v.GetMasterVolume()? };
        // -1: only look, somebody else does the work.
        if self.1 < 0 {
            let (seen, s) = (self.0.clone(), s.ok()?.clone());
            struct Sendable(IAudioSessionControl);
            unsafe impl Send for Sendable {}
            let s = Sendable(s);
            std::thread::spawn(move || {
                base::win::com();
                let s = s;
                let v: ISimpleAudioVolume = s.0.cast().unwrap();
                let mut last = -1.0;
                while now() - a < 200.0 {
                    let is = unsafe { v.GetMasterVolume().unwrap_or(-2.0) };
                    if is != last {
                        seen.lock().unwrap().push((a, now(), is));
                        last = is;
                    }
                }
            });
            return Ok(());
        }
        unsafe { v.SetMasterVolume(0.316, &GUID::zeroed())? };
        self.0.lock().unwrap().push((a, now(), was));
        for _ in 0..self.1 {
            std::thread::sleep(Duration::from_millis(2));
            let is = unsafe { v.GetMasterVolume()? };
            unsafe { v.SetMasterVolume(0.316, &GUID::zeroed())? };
            self.0.lock().unwrap().push((a, now(), is));
        }
        Ok(())
    }
}
/// How long does Windows take to tell about a new program, and is the slider in time for its first sample?
fn born() {
    use std::io::Read;
    let d = out();
    let more: i32 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(0);
    let m: IAudioSessionManager2 = unsafe { d.Activate(CLSCTX_ALL, None).unwrap() };
    let _ = unsafe { m.GetSessionEnumerator().unwrap().GetCount() };
    let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let n: IAudioSessionNotification = First(seen.clone(), more).into();
    unsafe { m.RegisterSessionNotification(&n).unwrap() };
    unsafe { SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS).unwrap() };
    let dir = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    for i in 0..12 {
        seen.lock().unwrap().clear();
        // Every time a name that Windows has never seen.
        let to = dir.join("lab").join(format!("loudborn{}.exe", if more < 0 { std::process::id() * 100 + i } else { i }));
        let _ = std::fs::copy(dir.join("pretend.exe"), &to);
        let r = mix(&d, true, 200);
        let mut c = Command::new(&to).args(["--out", OUT, "tone:200ms:-1db:2000hz"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let (mut x, t0) = (vec![], Instant::now());
        while t0.elapsed() < Duration::from_millis(900) {
            unsafe { WaitForSingleObject(r.ev, 20) };
            drain(&r, |p, _, q| x.push((q, p.iter().fold(0f32, |m, v| m.max(v.abs())))));
        }
        let mut t = String::new();
        let _ = c.stdout.take().unwrap().read_to_string(&mut t);
        let _ = c.wait();
        let v: Vec<f64> = t.split_whitespace().filter_map(|x| x.parse::<f64>().ok()).skip(1).map(|x| x / 1e4).collect();
        let (started, opening, opened) = (v[0], v[1], v[2]);
        let s = seen.lock().unwrap().clone();
        let first: Vec<String> = x.iter().skip_while(|x| x.1 < 0.01).take(6).map(|p| format!("{:.2}", p.1)).collect();
        println!(
            "opened after {:4.1} ms, started {:4.1}; told {:4.1}, slider was {:?} and moved at {:?}; first steps {}",
            opened - opening,
            started - opening,
            s.first().map_or(-1.0, |x| x.0 - opening),
            s.iter().map(|x| x.2).collect::<Vec<_>>(),
            s.iter().map(|x| ((x.1 - opening) * 10.0).round() / 10.0).collect::<Vec<_>>(),
            first.join(" ")
        );
        std::thread::sleep(Duration::from_millis(100));
        if more < 0 {
            let _ = std::fs::remove_file(&to);
        }
    }
    unsafe { m.UnregisterSessionNotification(&n).unwrap() };
}
/// The first version of `born` moved every new session on the silent output to 0.316, not only our own copies. What still has
/// exactly this value? The engine never writes it (it writes 0.31622776). With `fix` those go back to 1.0.
fn traces() {
    let fix = std::env::args().nth(2).as_deref() == Some("fix");
    let mine = |v: f32| (v - 0.316).abs() < 1e-6;
    unsafe {
        let m: IAudioSessionManager2 = out().Activate(CLSCTX_ALL, None).unwrap();
        let e = m.GetSessionEnumerator().unwrap();
        for i in 0..e.GetCount().unwrap() {
            let s: IAudioSessionControl2 = e.GetSession(i).unwrap().cast().unwrap();
            let v: ISimpleAudioVolume = s.cast().unwrap();
            let (is, id) = (v.GetMasterVolume().unwrap(), base::win::taken(s.GetSessionIdentifier().unwrap()));
            println!("session at {is}{}: {}", if mine(is) { " <- by the probe" } else { "" }, id.split('|').skip(1).collect::<String>());
            if fix && mine(is) {
                v.SetMasterVolume(1.0, &GUID::zeroed()).unwrap();
                println!("   back to {}", v.GetMasterVolume().unwrap());
            }
        }
        for e in loud::store::all().iter().filter(|e| e.volume.is_some_and(mine)) {
            println!("stored at 0.316: {}", e.id);
        }
        if fix {
            // Windows writes it down 5 s later, while somebody holds the session.
            std::thread::sleep(Duration::from_secs(6));
        }
    }
}
/// Meters and recordings against the clock.
fn timing() {
    let d = out();
    unsafe {
        let ac: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
        let f = ac.GetMixFormat().unwrap();
        let (mut a, mut b) = (0, 0);
        ac.GetDevicePeriod(Some(&mut a), Some(&mut b)).unwrap();
        println!("output: {} Hz, {} channels, step {} ms", { (*f).nSamplesPerSec }, { (*f).nChannels }, a as f64 / 1e4);
    }
    let mut c = pretend("pretend-time", &["silence:1s+blast:200ms:-1db+silence:500ms+noise:300ms:-20db+silence:300ms", "--times", "6"]);
    let s = session(&d, c.id());
    let met: IAudioMeterInformation = s.cast().unwrap();
    let vol: ISimpleAudioVolume = s.cast().unwrap();
    let dm: IAudioMeterInformation = unsafe { d.Activate(CLSCTX_ALL, None).unwrap() };
    let rec = std::thread::spawn(|| {
        base::win::com();
        let d = out();
        let mut on = vec![];
        unsafe {
            let ac: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
            let f = ac.GetMixFormat().unwrap();
            ac.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 5_000_000, 0, f, None).unwrap();
            let cc: IAudioCaptureClient = ac.GetService().unwrap();
            ac.Start().unwrap();
            let (rate, ch) = ((*f).nSamplesPerSec as f64, (*f).nChannels as usize);
            let (t, mut loud) = (Instant::now(), false);
            let mut quiet = 0;
            while t.elapsed() < Duration::from_secs(14) {
                while cc.GetNextPacketSize().unwrap_or(0) > 0 {
                    let (mut p, mut n, mut fl, mut q) = (std::ptr::null_mut(), 0, 0, 0u64);
                    cc.GetBuffer(&mut p, &mut n, &mut fl, None, Some(&mut q)).unwrap();
                    let x = std::slice::from_raw_parts(p as *const f32, n as usize * ch);
                    for (i, v) in x.chunks_exact(ch).enumerate() {
                        let a = if fl & 2 != 0 { 0.0 } else { v[0].abs() };
                        let at = q as f64 / 1e4 + i as f64 * 1000.0 / rate;
                        if a > 0.003 {
                            if !loud {
                                on.push((at, now()));
                                loud = true;
                            }
                            quiet = 0;
                        } else {
                            quiet += 1;
                            if quiet > 4800 {
                                loud = false;
                            }
                        }
                    }
                    cc.ReleaseBuffer(n).unwrap();
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        on
    });
    let (mut a, mut b) = (vec![], vec![]); // when each meter first moved
    let (mut la, mut lb, mut fall) = (0.0f32, 0.0f32, vec![]);
    let (mut offa, t) = (0.0, Instant::now());
    let _ = &vol;
    while t.elapsed() < Duration::from_secs(13) {
        let (x, y) = unsafe { (met.GetPeakValue().unwrap_or(0.0), dm.GetPeakValue().unwrap_or(0.0)) };
        let n = now();
        if x > 0.003 && la <= 0.003 { a.push(n) }
        if y > 0.003 && lb <= 0.003 { b.push(n) }
        if x < la && la > 0.5 { offa = n }
        if x == 0.0 && la > 0.0 && offa > 0.0 { fall.push(n - offa); offa = 0.0 }
        la = x;
        lb = y;
        std::thread::sleep(Duration::from_micros(500));
    }
    let on = rec.join().unwrap();
    println!("start of each sound (ms): its place in the recording, then how much later (or earlier) things showed it");
    for (at, got) in &on {
        let near = |v: &Vec<f64>| v.iter().map(|x| x - at).min_by(|p, q| p.abs().total_cmp(&q.abs())).unwrap_or(f64::NAN);
        println!("  {at:12.1}   program's meter {:+6.1}   output's meter {:+6.1}   recording handed over {:+6.1}", near(&a), near(&b), got - at);
    }
    println!("from the first fall of a blast to zero on the program's meter: {fall:.1?} ms");
    let _ = c.kill();
    let _ = c.wait();
}
fn main() {
    base::win::com();
    unsafe {
        let mut i = 0;
        let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut i);
        windows::Win32::Media::timeBeginPeriod(1);
    }
    match std::env::args().nth(1).as_deref() {
        Some("cost") => cost(),
        Some("registry") => registry(),
        Some("timing") => timing(),
        Some("memory") => memory(),
        Some("born") => born(),
        Some("traces") => traces(),
        Some("who") => who(),
        Some("taper") => taper(),
        Some("ticks") => ticks(),
        Some("lag") => lag(),
        Some("memory2") => memory2(),
        _ => println!("cost | registry | timing | memory"),
    }
}
