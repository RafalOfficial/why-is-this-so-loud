//! Tools for the tests on the silent output: pretend programs, the engine in its own process, a recorder, and a look at
//! everything the engine must never touch.
#![allow(dead_code)]
use loud::meter::{self, RATE, to_db};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
    core::*,
};

pub const OUT: &str = "Steam Streaming Speakers";
/// Our copies of the pretend program have this in their name. Others test on the same output with `pretend`, and no engine but
/// ours may touch these.
pub const MINE: &str = "loudlane";
/// Peaks behind the slider, for everything that isn't a game: 14 dB above -24.
pub const CAP: f32 = -10.0;

/// All tests share one output, so they run one after the other.
pub struct Alone(#[allow(dead_code)] MutexGuard<'static, ()>);
impl Drop for Alone {
    fn drop(&mut self) {
        volume(&silent()).set(1.0);
    }
}
/// Several short tests share one turn, but after a minute and a half somebody else may go on.
static TURN: Mutex<Option<(Turn, Instant)>> = Mutex::new(None);
fn turn() {
    unsafe extern "C" {
        fn atexit(f: extern "C" fn()) -> i32;
    }
    extern "C" fn end() {
        drop(TURN.lock().unwrap_or_else(|e| e.into_inner()).take());
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        unsafe { atexit(end) };
    });
    let mut t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    if t.as_ref().is_some_and(|t| t.1.elapsed() > Duration::from_secs(90)) {
        *t = None;
        nap(400);
    }
    if t.is_none() {
        *t = Some((Turn::take(), Instant::now()));
    }
}
#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQueryInformationProcess(process: windows::Win32::Foundation::HANDLE, what: u32, data: *mut std::ffi::c_void, size: u32, needs: *mut u32) -> i32;
}
/// How a process was started. Empty when it can't be asked.
fn command_line(pid: u32) -> String {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        // A length in bytes, and a pointer to the text, which lies behind both.
        let (mut b, mut n) = (vec![0u64; 8200], 0);
        let ok = NtQueryInformationProcess(p, 60, b.as_mut_ptr().cast(), (b.len() * 8) as u32, &mut n) >= 0;
        let _ = CloseHandle(p);
        let (len, text) = ((b[0] & 0xFFFF) as usize / 2, b[1] as *const u16);
        if ok && !text.is_null() { String::from_utf16_lossy(std::slice::from_raw_parts(text, len)) } else { String::new() }
    }
}
/// The person at this PC uses the app: a copy runs that isn't a test copy. It sees every output, so our programs would fill its lists,
/// and it would move the sliders we measure.
pub fn owner_is_there() -> bool {
    use windows::Win32::{Foundation::CloseHandle, System::Diagnostics::ToolHelp::*};
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut more, mut found) = (Process32FirstW(all, &mut e).is_ok(), false);
        while more && !found {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case("why-is-this-so-loud.exe") {
                let c = command_line(e.th32ProcessID);
                found = !c.is_empty() && !c.contains("--lab-dir");
            }
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}
/// Nothing of ours plays until they are done, however long that takes.
pub fn wait_for_the_owner() -> bool {
    if !owner_is_there() {
        return false;
    }
    println!("{} the person at this PC uses the app, so nothing of ours plays until they are done", base::win::clock_text());
    while owner_is_there() {
        nap(5000);
    }
    println!("{} they are done", base::win::clock_text());
    true
}
/// All lanes share the one silent output and its volume. Whoever measures has this file.
pub struct Turn(PathBuf);
impl Turn {
    pub fn take() -> Turn {
        let p = build().parent().unwrap().parent().unwrap().join("sound.lock");
        let (mut t, mut looked) = (Instant::now(), Instant::now());
        wait_for_the_owner();
        loop {
            if looked.elapsed() > Duration::from_secs(2) {
                if wait_for_the_owner() {
                    t = Instant::now();
                }
                looked = Instant::now();
            }
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                let _ = writeln!(f, "loud {} pid {}", base::win::clock_text(), std::process::id());
                return Turn(p);
            }
            // Older than ten minutes, or older than five seconds and its process is gone: somebody forgot it.
            let old = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).unwrap_or_default();
            if old > Duration::from_secs(5) {
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                if old > Duration::from_secs(600) || holder(&text).is_some_and(|pid| base::win::exe_of(pid).is_none()) {
                    forgotten(&p, &text);
                }
            }
            assert!(t.elapsed() < Duration::from_secs(1800), "somebody else measures all the time");
            // Quick, because others take it again and again.
            nap(5);
        }
    }
    /// A long measurement says from time to time that it's still there.
    pub fn still(&self) {
        let _ = std::fs::write(&self.0, format!("loud {} pid {}\n", base::win::clock_text(), std::process::id()));
    }
}
/// Takes away a lock that was forgotten. Since we looked its place may have been taken by a new one of somebody else, so it's moved aside
/// first and looked at again there.
fn forgotten(p: &std::path::Path, text: &str) {
    let aside = p.with_extension(format!("aside-{}", std::process::id()));
    if std::fs::rename(p, &aside).is_ok() {
        if std::fs::read_to_string(&aside).is_ok_and(|t| t != text) {
            // Fails when yet another one is there already, and that's right.
            let _ = std::fs::hard_link(&aside, p);
        }
        let _ = std::fs::remove_file(&aside);
    }
}
/// Whose lock is it? The other lanes write `proof 1234 08:45:35`, we write `loud DATE TIME pid 1234`.
fn holder(text: &str) -> Option<u32> {
    let w: Vec<&str> = text.split_whitespace().collect();
    let at = w.iter().position(|w| *w == "pid").map_or(1, |i| i + 1);
    w.get(at)?.parse().ok()
}
impl Drop for Turn {
    fn drop(&mut self) {
        // While somebody who waits is just reading it, Windows can refuse. Then everybody would wait for ten minutes.
        for _ in 0..200 {
            let ours = std::fs::read_to_string(&self.0).is_ok_and(|t| holder(&t) == Some(std::process::id()));
            if !ours || std::fs::remove_file(&self.0).is_ok() {
                break;
            }
            nap(10);
        }
    }
}
/// For tests that only look at their own programs: others may use the output at the same time, and nobody touches its volume.
/// Engines made with this in hand must be started with [`Engine::beside`] or in a folder of one.
pub fn beside() -> MutexGuard<'static, ()> {
    base::win::com();
    wait_for_the_owner();
    let id = id(&silent());
    for r in [eConsole, eMultimedia, eCommunications] {
        let default = unsafe { devices().GetDefaultAudioEndpoint(eRender, r) }.map(|d| self::id(&d)).unwrap_or_default();
        assert_ne!(default, id, "the silent output is a default output, somebody could hear the tests");
    }
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}
static ONE: Mutex<()> = Mutex::new(());
pub fn alone() -> Alone {
    let g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    base::win::com();
    // Also when we still have our turn from the test before.
    wait_for_the_owner();
    turn();
    let d = silent();
    let id = id(&d);
    let en = devices();
    for r in [eConsole, eMultimedia, eCommunications] {
        let default = unsafe { en.GetDefaultAudioEndpoint(eRender, r) }.map(|d| self::id(&d)).unwrap_or_default();
        assert_ne!(default, id, "the silent output is a default output, somebody could hear the tests");
    }
    volume(&d).set(1.0);
    Alone(g)
}
pub fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
fn build() -> PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf()
}
pub fn folder_of(name: &str) -> PathBuf {
    build().join("lab").join(name)
}
pub fn folder(name: &str) -> PathBuf {
    let d = build().join("lab").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ---------------------------------------------------------------- Windows

pub fn devices() -> IMMDeviceEnumerator {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap() }
}
pub fn id(d: &IMMDevice) -> String {
    unsafe { base::win::taken(d.GetId().unwrap()) }
}
pub fn outputs() -> Vec<(IMMDevice, String)> {
    unsafe {
        let c = devices().EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).unwrap();
        (0..c.GetCount().unwrap())
            .filter_map(|i| {
                let d = c.Item(i).ok()?;
                let n = d.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()?.to_string();
                Some((d, n))
            })
            .collect()
    }
}
pub fn silent() -> IMMDevice {
    outputs().into_iter().find(|o| o.1.contains(OUT)).expect("the silent output isn't there").0
}
pub struct Volume(IAudioEndpointVolume);
impl Volume {
    pub fn get(&self) -> f32 {
        unsafe { self.0.GetMasterVolumeLevelScalar().unwrap() }
    }
    pub fn db(&self) -> f32 {
        unsafe { self.0.GetMasterVolumeLevel().unwrap() }
    }
    pub fn muted(&self) -> bool {
        unsafe { self.0.GetMute().unwrap().as_bool() }
    }
    /// As if somebody else did it. Only for the silent output.
    pub fn set(&self, v: f32) {
        unsafe { self.0.SetMasterVolumeLevelScalar(v, &GUID::zeroed()).unwrap() }
    }
    pub fn set_db(&self, db: f32) {
        unsafe { self.0.SetMasterVolumeLevel(db, &GUID::zeroed()).unwrap() }
    }
}
pub fn volume(d: &IMMDevice) -> Volume {
    Volume(unsafe { d.Activate(CLSCTX_ALL, None).unwrap() })
}
pub struct Sess {
    pub ctl: IAudioSessionControl2,
    pub pid: u32,
    pub instance: String,
    pub file: String,
}
impl Sess {
    pub fn vol(&self) -> ISimpleAudioVolume {
        self.ctl.cast().unwrap()
    }
    pub fn get(&self) -> f32 {
        unsafe { self.vol().GetMasterVolume().unwrap_or(-1.0) }
    }
    pub fn muted(&self) -> bool {
        unsafe { self.vol().GetMute().is_ok_and(|m| m.as_bool()) }
    }
    /// As if another program or the mixer did it.
    pub fn set(&self, v: f32) {
        unsafe { self.vol().SetMasterVolume(v, &GUID::zeroed()).unwrap() }
    }
}
pub fn sessions(d: &IMMDevice) -> Vec<Sess> {
    unsafe {
        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None).unwrap();
        let e = m.GetSessionEnumerator().unwrap();
        (0..e.GetCount().unwrap())
            .filter_map(|i| {
                let ctl: IAudioSessionControl2 = e.GetSession(i).ok()?.cast().ok()?;
                let pid = ctl.GetProcessId().unwrap_or(0);
                let instance = base::win::taken(ctl.GetSessionInstanceIdentifier().ok()?);
                let file = instance.split("%b").next().unwrap_or("").rsplit('\\').next().unwrap_or("").to_lowercase();
                Some(Sess { ctl, pid, instance, file })
            })
            .collect()
    }
}
/// The session of a process on the silent output. Waits until it's there.
pub fn session(pid: u32) -> Sess {
    let (t, d) = (Instant::now(), silent());
    loop {
        if let Some(s) = sessions(&d).into_iter().find(|s| s.pid == pid) {
            return s;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "the pretend program has no sound session");
        nap(5);
    }
}
/// What Windows has stored for a program on any output.
pub fn stored(file: &str) -> Vec<loud::store::Entry> {
    loud::store::all().into_iter().filter(|e| e.id.to_lowercase().contains(&format!("\\{file}.exe%b"))).collect()
}

// ---------------------------------------------------------------- everything that must stay as it is

#[derive(PartialEq, Debug, Clone)]
pub struct World {
    pub sliders: HashMap<String, (f32, bool)>,
    pub volumes: HashMap<String, (f32, bool)>,
    pub defaults: Vec<String>,
    pub registry: HashMap<String, (Option<f32>, Option<bool>)>,
}
/// Copies of the pretend program, by us or by the other lanes. Their engines mark their changes like ours, so what happens to
/// these says nothing. The decoy is one of ours that must not be touched, and is looked at by itself.
fn a_test(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains(MINE) || n.contains("pretend") || n.contains("prooflane") || n.contains("\\targets\\")
}
pub fn world() -> World {
    let mut w = World { sliders: HashMap::new(), volumes: HashMap::new(), defaults: vec![], registry: HashMap::new() };
    for (d, n) in outputs() {
        if !n.contains(OUT) {
            let v = volume(&d);
            w.volumes.insert(n.clone(), (v.get(), v.muted()));
        }
        for s in sessions(&d) {
            if !a_test(&s.instance) {
                w.sliders.insert(s.instance.clone(), (s.get(), s.muted()));
            }
        }
    }
    for r in [eConsole, eMultimedia, eCommunications] {
        w.defaults.push(unsafe { devices().GetDefaultAudioEndpoint(eRender, r) }.map(|d| id(&d)).unwrap_or_default());
    }
    for e in loud::store::all() {
        if !a_test(&e.id) && e.volume.is_some() {
            w.registry.insert(e.id, (e.volume, e.mute));
        }
    }
    w
}
/// What is different, in words. Programs that came or left don't count.
pub fn differences(a: &World, b: &World) -> Vec<String> {
    let mut out = vec![];
    for (k, v) in &a.sliders {
        if b.sliders.get(k).is_some_and(|w| w != v) {
            out.push(format!("slider of {k}: {v:?} to {:?}", b.sliders[k]));
        }
    }
    for (k, v) in &a.volumes {
        if b.volumes.get(k).is_some_and(|w| w != v) {
            out.push(format!("volume of {k}: {v:?} to {:?}", b.volumes[k]));
        }
    }
    if a.defaults != b.defaults {
        out.push("a default output".into());
    }
    for (k, v) in &a.registry {
        if b.registry.get(k) != Some(v) {
            out.push(format!("registry {k}: {v:?} to {:?}", b.registry.get(k)));
        }
    }
    out
}
/// Hears every change of every slider on every output, also the ones that are taken back at once.
#[implement(IAudioSessionEvents)]
struct Spy {
    who: String,
    seen: Arc<Mutex<Vec<(String, f32, bool)>>>,
}
impl IAudioSessionEvents_Impl for Spy_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, v: f32, _: BOOL, c: *const GUID) -> Result<()> {
        let ours = unsafe { c.as_ref() } == Some(&loud::sys::OURS);
        self.seen.lock().unwrap().push((self.who.clone(), v, ours));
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
#[implement(IAudioEndpointVolumeCallback)]
struct SpyVolume {
    who: String,
    seen: Arc<Mutex<Vec<(String, f32, bool)>>>,
}
impl IAudioEndpointVolumeCallback_Impl for SpyVolume_Impl {
    fn OnNotify(&self, d: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(d) = unsafe { d.as_ref() } {
            self.seen.lock().unwrap().push((self.who.clone(), d.fMasterVolume, d.guidEventContext == loud::sys::OURS));
        }
        Ok(())
    }
}
pub struct Spies {
    sessions: Vec<(IAudioSessionControl2, IAudioSessionEvents)>,
    outputs: Vec<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
    pub seen: Arc<Mutex<Vec<(String, f32, bool)>>>,
}
impl Spies {
    /// On everything but pretend programs and the silent output.
    pub fn start() -> Spies {
        let seen = Arc::new(Mutex::new(vec![]));
        let (mut s, mut o) = (vec![], vec![]);
        for (d, n) in outputs() {
            if !n.contains(OUT) {
                let v: IAudioEndpointVolume = unsafe { d.Activate(CLSCTX_ALL, None).unwrap() };
                let c: IAudioEndpointVolumeCallback = SpyVolume { who: n.clone(), seen: seen.clone() }.into();
                unsafe { v.RegisterControlChangeNotify(&c).unwrap() };
                o.push((v, c));
            }
            for x in sessions(&d).into_iter().filter(|x| x.file.contains("decoy") || !a_test(&x.instance)) {
                let e: IAudioSessionEvents = Spy { who: format!("{} on {n}", x.file), seen: seen.clone() }.into();
                if unsafe { x.ctl.RegisterAudioSessionNotification(&e) }.is_ok() {
                    s.push((x.ctl, e));
                }
            }
        }
        Spies { sessions: s, outputs: o, seen }
    }
    pub fn count(&self) -> (usize, usize) {
        (self.sessions.len(), self.outputs.len())
    }
}
impl Drop for Spies {
    fn drop(&mut self) {
        for (c, e) in &self.sessions {
            let _ = unsafe { c.UnregisterAudioSessionNotification(e) };
        }
        for (c, e) in &self.outputs {
            let _ = unsafe { c.UnregisterControlChangeNotify(e) };
        }
    }
}

// ---------------------------------------------------------------- pretend programs

/// Recordings are big. `LOUD_TAPES` puts them somewhere else than into the build folder, and only the newest one stays.
fn tapes() -> PathBuf {
    let d = std::env::var_os("LOUD_TAPES").map_or_else(|| build().join("lab"), PathBuf::from);
    let _ = std::fs::create_dir_all(&d);
    d
}
fn keep_tape(x: &[f32]) {
    let _ = std::fs::write(tapes().join("recorded.f32"), x.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
}
/// The copies of this run. Windows remembers sliders by path, so a new folder each time means programs it has never seen.
fn copies() -> PathBuf {
    build().join("lab").join(format!("run-{}", std::process::id()))
}
/// Takes away what the runs have left in Windows' registry: entries of copies in our own `lab` folder, and nothing else.
pub fn sweep() -> usize {
    use windows::Win32::System::Registry::*;
    const PLACE: PCWSTR = w!(r"Software\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore");
    let ours = r"\why-is-this-so-loud\targets\loud\";
    let mut n = 0;
    let mut k = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, PLACE, None, KEY_READ | KEY_WRITE, &mut k).is_err() {
            return 0;
        }
        for e in loud::store::all().iter().filter(|e| loud::keep::exe_path(&e.id).to_lowercase().contains(ours)) {
            n += RegDeleteTreeW(k, &HSTRING::from(&e.key)).is_ok() as usize;
        }
        let _ = RegCloseKey(k);
    }
    n
}
pub struct Pretend {
    pub child: Child,
    exe: PathBuf,
    pub name: String,
    /// What it plays, one channel.
    pub plays: PathBuf,
}
/// Starts a copy of the pretend program under this name.
pub fn pretend(name: &str, args: &[&str]) -> Pretend {
    let dir = copies();
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(format!("{name}.exe"));
    let from = build().join("pretend.exe");
    let fresh = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if fresh(&exe) < fresh(&from) {
        std::fs::copy(&from, &exe).expect("build it first: cargo build -p proof --bin pretend");
        // The virus scanner reads a new exe first, which can take a second. Then it knows it.
        base::win::program_details(&exe);
    }
    let plays = tapes().join(format!("{name}.f32"));
    let child = Command::new(&exe).args(["--out", OUT, "--save"]).arg(&plays).args(args).stdout(Stdio::null()).spawn().unwrap();
    Pretend { child, exe, name: name.into(), plays }
}
impl Pretend {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn wait(&mut self) {
        let _ = self.child.wait();
    }
    pub fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    pub fn source(&self) -> Vec<f32> {
        std::fs::read(&self.plays).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
    }
}
impl Drop for Pretend {
    fn drop(&mut self) {
        self.end();
        // Not when another copy of the same name still runs, then Windows says no.
        let gone = std::fs::remove_file(&self.exe).is_ok();
        let _ = std::fs::remove_dir(copies());
        if gone && std::env::var_os("LOUD_KEEP").is_none() {
            for f in [self.plays.clone(), self.plays.with_extension("f32.2"), self.plays.with_extension("f32.3")] {
                let _ = std::fs::remove_file(f);
            }
        }
    }
}

// ---------------------------------------------------------------- the engine

pub struct Engine {
    child: Child,
    input: ChildStdin,
    pub dir: PathBuf,
    lines: Arc<Mutex<Vec<(Instant, String)>>>,
}
impl Engine {
    /// A new one with an empty folder.
    pub fn new(test: &str) -> Engine {
        Engine::with(test, "{}")
    }
    /// One that leaves the volume of the output alone, see [`beside`]. Others move it, and that's no jump to undo.
    pub fn beside(test: &str, set: &str) -> Engine {
        let d = folder(test);
        std::fs::write(d.join("volume.txt"), "not ours").unwrap();
        let mut s: serde_json::Value = serde_json::from_str(set).unwrap();
        s["loud"]["undo_jumps"] = false.into();
        std::fs::write(d.join("settings.json"), s.to_string()).unwrap();
        Engine::again(d, "{}")
    }
    /// The same with other settings.
    pub fn with(test: &str, set: &str) -> Engine {
        Engine::again(folder(test), set)
    }
    /// One that prints nothing, so that only the engine costs something.
    pub fn quiet(test: &str) -> Engine {
        Engine::open(folder(test), "{}", &["--quiet"])
    }
    /// In the folder a former one has left.
    pub fn again(dir: PathBuf, set: &str) -> Engine {
        Engine::open(dir, set, &[])
    }
    fn open(dir: PathBuf, set: &str, more: &[&str]) -> Engine {
        let exe = build().join("examples").join("watch.exe");
        let mut child = Command::new(exe)
            .args(["--lab-output", OUT, "--lab-only", MINE, "--json", "--set", set, "--lab-dir"])
            .arg(&dir)
            .args(more)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("build it first: cargo build -p loud --example watch");
        let lines = Arc::new(Mutex::new(vec![]));
        for r in [Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>, Box::new(child.stderr.take().unwrap())] {
            let l = lines.clone();
            std::thread::spawn(move || {
                for x in BufReader::new(r).lines().map_while(std::result::Result::ok) {
                    l.lock().unwrap().push((Instant::now(), x));
                }
            });
        }
        let e = Engine { input: child.stdin.take().unwrap(), child, dir, lines };
        let t = Instant::now();
        while e.view()["on"] != true && more.is_empty() {
            assert!(t.elapsed() < Duration::from_secs(8), "the engine doesn't start: {}", e.log());
            nap(10);
        }
        e
    }
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn tell(&mut self, c: &str) {
        writeln!(self.input, "{c}").unwrap();
    }
    /// The newest view.
    pub fn view(&self) -> serde_json::Value {
        self.lines.lock().unwrap().iter().rev().find(|l| l.1.starts_with('{')).and_then(|l| serde_json::from_str(&l.1).ok()).unwrap_or_default()
    }
    pub fn program(&self, name: &str) -> serde_json::Value {
        self.view()["programs"].as_array().and_then(|p| p.iter().find(|p| p["key"].as_str().is_some_and(|k| k.contains(name)))).cloned().unwrap_or_default()
    }
    /// Everything it printed that isn't a view: events and log.
    pub fn log(&self) -> String {
        self.lines.lock().unwrap().iter().filter(|l| !l.1.starts_with('{')).map(|l| l.1.clone()).collect::<Vec<_>>().join("\n")
    }
    pub fn events(&self, with: &str) -> usize {
        self.lines.lock().unwrap().iter().filter(|l| l.1.starts_with("event") && l.1.contains(with)).count()
    }
    /// Ends it properly.
    pub fn stop(mut self) -> String {
        self.tell("quit");
        let t = Instant::now();
        while self.child.try_wait().unwrap().is_none() {
            assert!(t.elapsed() < Duration::from_secs(5), "it doesn't stop: {}", self.log());
            nap(5);
        }
        nap(50);
        self.log()
    }
    /// As if it crashed.
    pub fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    /// Seconds of processor time it has used, by counting the processor's steps. Windows' own times jump by 15 ms.
    pub fn processor(&self) -> f64 {
        use windows::Win32::System::Threading::*;
        #[link(name = "kernel32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn QueryProcessCycleTime(h: windows::Win32::Foundation::HANDLE, c: *mut u64) -> i32;
        }
        static SPEED: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        let steps = |h| {
            let mut c = 0u64;
            unsafe { QueryProcessCycleTime(h, &mut c) };
            c as f64
        };
        let speed = *SPEED.get_or_init(|| unsafe {
            // Steps per second, against the clock.
            let time = || std::arch::x86_64::_rdtsc() as f64;
            let (a, t) = (time(), Instant::now());
            nap(300);
            (time() - a) / t.elapsed().as_secs_f64()
        });
        let h = base::win::Own(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, self.pid()).unwrap() });
        steps(h.0) / speed
    }
    /// How often it has asked the sound service so far.
    pub fn calls(&mut self) -> u64 {
        self.tell("calls");
        nap(100);
        self.lines.lock().unwrap().iter().rev().find_map(|l| l.1.strip_prefix("calls ")?.parse().ok()).unwrap_or(0)
    }
    /// Memory in MB: what only this process has, and all it uses. And its open handles.
    pub fn size(&self) -> (f64, f64, u32) {
        use windows::Win32::System::{ProcessStatus::*, Threading::*};
        unsafe {
            let h = base::win::Own(OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, self.pid()).unwrap());
            let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
            K32GetProcessMemoryInfo(h.0, &mut m as *mut _ as *mut _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).unwrap();
            let mut n = 0;
            let _ = GetProcessHandleCount(h.0, &mut n);
            (m.PrivateUsage as f64 / 1e6, m.WorkingSetSize as f64 / 1e6, n)
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        // A test that failed: at least the sliders go back.
        if self.child.try_wait().is_ok_and(|x| x.is_none()) {
            let _ = writeln!(self.input, "quit");
            nap(1500);
            let _ = self.child.kill();
        }
    }
}
pub fn put_back(dir: &std::path::Path) -> String {
    let o = Command::new(build().join("examples").join("watch.exe")).args(["--lab-output", OUT, "--lab-only", MINE, "--put-back", "--lab-dir"]).arg(dir).output().unwrap();
    String::from_utf8_lossy(&o.stdout).to_string()
}

/// Does whoever cleans up after us have to come again?
pub fn still_held(dir: &std::path::Path) -> bool {
    let o = Command::new(build().join("examples").join("watch.exe")).args(["--lab-output", OUT, "--lab-only", MINE, "--still-held", "--lab-dir"]).arg(dir).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim() == "true"
}
/// An engine that is told to end in the same moment it begins.
pub fn ended_at_once(dir: &std::path::Path) {
    let mut c = Command::new(build().join("examples").join("watch.exe"))
        .args(["--lab-output", OUT, "--lab-only", MINE, "--json", "--lab-dir"])
        .arg(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _ = c.stdin.take().unwrap().write_all(b"quit\n");
    let _ = c.wait();
}

// ---------------------------------------------------------------- the recorder

/// Records what one process plays, behind its slider, one channel, without gaps. Others on the same output don't disturb it.
pub struct Recorder {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Vec<f32>>>,
}
impl Recorder {
    pub fn of(pid: u32) -> Recorder {
        let stop = Arc::new(AtomicBool::new(false));
        let (s, (tx, rx)) = (stop.clone(), std::sync::mpsc::channel());
        let thread = std::thread::spawn(move || {
            base::win::com();
            unsafe {
                let mut task = 0;
                let _ = windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task);
            }
            let tape = loud::record::Tape::program(pid).expect("the pretend program can't be recorded");
            let (mut x, mut next): (Vec<f32>, f64) = (Vec::with_capacity(RATE * 60), 0.0);
            let _ = tx.send(());
            while !s.load(Ordering::Relaxed) {
                unsafe { windows::Win32::System::Threading::WaitForSingleObject(tape.ready(), 50) };
                let _ = tape.read(|p, n, at| {
                    // A hole in the time is silence.
                    if next > 0.0 && at - next > 2.0 {
                        x.resize(x.len() + ((at - next) * 48.0).round() as usize, 0.0);
                    }
                    match p {
                        Some(p) => x.extend(p.chunks_exact(2).map(|c| c[0])),
                        None => x.resize(x.len() + n, 0.0),
                    }
                    next = at + n as f64 / 48.0;
                });
            }
            x
        });
        rx.recv().unwrap();
        Recorder { stop, thread: Some(thread) }
    }
    pub fn stop(mut self) -> Vec<f32> {
        nap(150);
        self.stop.store(true, Ordering::Relaxed);
        let x = self.thread.take().unwrap().join().unwrap();
        keep_tape(&x);
        x
    }
}
fn format() -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 48000 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 }
}
/// Everything that comes out of the silent output, from the first sample on. Windows' recording of one program misses the first
/// tenth of a second of every new stream, this one doesn't. But others may be in it, so look for a tone of your own with [`tone`].
pub struct Everything {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Vec<f32>>>,
}
impl Everything {
    pub fn start() -> Everything {
        let stop = Arc::new(AtomicBool::new(false));
        let (s, (tx, rx)) = (stop.clone(), std::sync::mpsc::channel());
        let thread = std::thread::spawn(move || {
            base::win::com();
            unsafe {
                let mut task = 0;
                let _ = windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task);
                let d = silent();
                let conv = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                // A silent stream keeps the output running, so that the recording has no holes.
                let hold: IAudioClient = d.Activate(CLSCTX_ALL, None).unwrap();
                hold.Initialize(AUDCLNT_SHAREMODE_SHARED, conv | AUDCLNT_STREAMFLAGS_NOPERSIST, 2_000_000, 0, &format(), None).unwrap();
                let (size, rc): (u32, IAudioRenderClient) = (hold.GetBufferSize().unwrap(), hold.GetService().unwrap());
                let fill = || {
                    let n = size - hold.GetCurrentPadding().unwrap_or(size);
                    if n > 0 && rc.GetBuffer(n).is_ok() {
                        let _ = rc.ReleaseBuffer(n, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
                    }
                };
                fill();
                hold.Start().unwrap();
                let tape = loud::record::Tape::output(&d).expect("the silent output can't be recorded");
                let mut x: Vec<f32> = Vec::with_capacity(RATE * 10);
                let _ = tx.send(());
                while !s.load(Ordering::Relaxed) {
                    fill();
                    windows::Win32::System::Threading::WaitForSingleObject(tape.ready(), 20);
                    let _ = tape.read(|p, n, _| match p {
                        Some(p) => x.extend(p.chunks_exact(2).map(|c| c[0])),
                        None => x.resize(x.len() + n, 0.0),
                    });
                }
                x
            }
        });
        rx.recv().unwrap();
        nap(200);
        Everything { stop, thread: Some(thread) }
    }
    pub fn stop(mut self) -> Vec<f32> {
        nap(150);
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap()
    }
}
/// How strong a tone of this frequency is in each millisecond, in dBFS, whatever else plays. Looks at 2 ms at a time, so the
/// frequency has to be a multiple of 500 Hz.
pub fn tone(x: &[f32], hz: f32) -> Vec<f32> {
    let w = 96;
    (0..x.len().saturating_sub(w) / 48)
        .map(|i| {
            let (mut a, mut b) = (0f32, 0f32);
            for (k, v) in x[i * 48..i * 48 + w].iter().enumerate() {
                let f = k as f32 * hz / RATE as f32 * std::f32::consts::TAU;
                a += v * f.sin();
                b += v * f.cos();
            }
            to_db((a * a + b * b).sqrt() * 2.0 / w as f32)
        })
        .collect()
}
/// Plays this from beginning to end and records it. The first tenth of a second is missing.
pub fn played(name: &str, args: &[&str]) -> Pair {
    let mut all = vec!["--wait", "400ms"];
    all.extend(args);
    let mut p = pretend(name, &all);
    let r = Recorder::of(p.pid());
    p.wait();
    let times = args.iter().position(|a| *a == "--times").and_then(|i| args.get(i + 1)?.parse().ok()).unwrap_or(1);
    let one = p.source();
    pair((0..times).flat_map(|_| one.iter().copied()).collect(), &r.stop())
}

// ---------------------------------------------------------------- looking at the result

/// Cuts a recording so that it begins with the first sound, like `source` from its first sound on.
pub struct Pair {
    pub src: Vec<f32>,
    pub out: Vec<f32>,
}
pub fn pair(src: Vec<f32>, out: &[f32]) -> Pair {
    let a = src.iter().position(|v| v.abs() > 1e-5).expect("nothing was played");
    let b = out.iter().position(|v| v.abs() > 1e-7).expect("nothing was recorded");
    // The recording of one program begins late, so look for the best match with half a second from a bit further on.
    let from = if src.len() > RATE { (a + RATE / 4).min(src.len() - RATE / 2) } else { a };
    let probe: Vec<f32> = src[from..(from + RATE / 2).min(src.len())].iter().map(|v| v.signum() * v.abs().powf(0.3)).collect();
    let score = |s: i64, step: usize| -> f64 {
        probe.iter().step_by(step).enumerate().map(|(i, v)| *v as f64 * out.get((s + (i * step) as i64).max(0) as usize).map_or(0.0, |o| o.signum() * o.abs().powf(0.3)) as f64).sum()
    };
    let guess = b as i64 + (from - a) as i64;
    let best = (guess - 24_000..guess + 24_000).max_by(|x, y| score(*x, 7).total_cmp(&score(*y, 7))).unwrap_or(guess);
    let best = (best - 8..best + 9).max_by(|x, y| score(*x, 1).total_cmp(&score(*y, 1))).unwrap_or(best) - (from - a) as i64;
    let start = best - a as i64;
    let n = src.len();
    let out = (0..n).map(|i| usize::try_from(i as i64 + start).ok().and_then(|i| out.get(i)).copied().unwrap_or(0.0)).collect();
    Pair { src, out }
}
fn range(from: f32, to: f32) -> std::ops::Range<usize> {
    (from * RATE as f32) as usize..(to * RATE as f32) as usize
}
impl Pair {
    /// Loudness of what came out between two times, in seconds.
    pub fn loud(&self, from: f32, to: f32) -> f32 {
        let r = range(from, to);
        meter::whole(&self.out[r.start.min(self.out.len())..r.end.min(self.out.len())]).unwrap_or(-120.0)
    }
    pub fn source(&self, from: f32, to: f32) -> f32 {
        let r = range(from, to);
        meter::whole(&self.src[r.start.min(self.src.len())..r.end.min(self.src.len())]).unwrap_or(-120.0)
    }
    /// How long the output is above this peak level between two times, in ms, and its highest point.
    pub fn over(&self, from: f32, to: f32, cap: f32) -> (usize, f32) {
        let r = range(from, to);
        let ms: Vec<f32> = self.out[r.start.min(self.out.len())..r.end.min(self.out.len())].chunks(48).map(|c| to_db(c.iter().fold(0f32, |m, v| m.max(v.abs())))).collect();
        (ms.iter().filter(|v| **v > cap + 0.4).count(), ms.iter().copied().fold(-180.0, f32::max))
    }
    /// The slider's way in dB, one value per 10 ms, where the source is loud enough to tell.
    pub fn gains(&self, from: f32, to: f32) -> Vec<(f32, f32)> {
        let r = range(from, to);
        (r.start / 480..r.end / 480)
            .filter_map(|i| {
                let z = i * 480..((i + 1) * 480).min(self.src.len());
                if z.start >= z.end {
                    return None;
                }
                let e = |x: &[f32]| x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64;
                let (a, b) = (e(&self.src[z.clone()]), e(&self.out[z]));
                (a > 1e-7).then(|| (i as f32 / 100.0, (10.0 * (b.max(1e-15) / a).log10()) as f32))
            })
            .collect()
    }
}
/// Lowest, middle and highest.
pub fn spread(v: &mut [f32]) -> (f32, f32, f32) {
    v.sort_by(|a, b| a.total_cmp(b));
    (v[0], v[v.len() / 2], v[v.len() - 1])
}
