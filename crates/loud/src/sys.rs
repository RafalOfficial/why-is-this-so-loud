//! The edge to Windows: outputs, sessions, sliders and what Windows tells about them. Everything that changes something outside
//! of this process is in here, in few places, and each of them asks the test switch first.
use crate::{
    hand::{Front, Signs, mixer},
    keep::{Keep, Own, Slot, recognizable, same},
};
use base::{lab::lab, win::taken};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, RwLock},
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::*,
        Foundation::*,
        Media::Audio::{Endpoints::*, *},
        System::{Com::*, Diagnostics::ToolHelp::*, Performance::*, SystemInformation::GetTickCount, Threading::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};
type Store = windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

/// Every change we make carries this, so we know our own changes when Windows reports them.
pub const OURS: GUID = GUID::from_u128(0x57_68_79_49_73_54_68_69_73_53_6f_4c_6f_75_64_3f);

/// Windows' clock for sound, in ms.
pub fn now() -> f64 {
    static F: OnceLock<f64> = OnceLock::new();
    let f = *F.get_or_init(|| {
        let mut f = 1i64;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut f);
        }
        f as f64 / 1000.0
    });
    let mut q = 0i64;
    unsafe {
        let _ = QueryPerformanceCounter(&mut q);
    }
    q as f64 / f
}

/// Wakes up one thread.
pub struct Signal(HANDLE);
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}
impl Signal {
    pub fn new() -> Signal {
        // Without this there is no way to talk to our threads, and it only fails when Windows has no memory left at all.
        Signal(unsafe { CreateEventW(None, false, false, None) }.expect("Windows gives us no event"))
    }
    pub fn set(&self) {
        unsafe {
            let _ = SetEvent(self.0);
        }
    }
    pub fn handle(&self) -> HANDLE {
        self.0
    }
}
impl Drop for Signal {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// A mailbox: anybody puts something in without waiting, one thread takes everything out.
pub struct Mail<T>(Mutex<VecDeque<T>>, Signal);
impl<T> Mail<T> {
    pub fn new() -> Arc<Mail<T>> {
        Arc::new(Mail(Mutex::new(VecDeque::new()), Signal::new()))
    }
    pub fn put(&self, t: T) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push_back(t);
        self.1.set();
    }
    /// Puts something back without waking anybody up.
    pub fn keep(&self, t: T) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push_back(t);
    }
    pub fn take(&self) -> VecDeque<T> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
    pub fn handle(&self) -> HANDLE {
        self.1.handle()
    }
}

/// What Windows reports. It comes on Windows' own threads, so it is only passed on.
#[derive(Clone, Debug)]
pub enum Said {
    /// Outputs came, left or changed, or another one is the default.
    Outputs,
    /// The volume of an output is different now.
    Volume { output: String, volume: f32, muted: bool, ours: bool, signs: Signs },
    /// A program opened a sound. The handle is in `born`.
    Born { output: String, session: Session },
    /// A session started (`true`) or stopped to play.
    Playing(String, bool),
    /// A session is over. `true` = because the sound service or the output went away.
    Over(String, bool),
    /// Windows' sound service stopped (`false`) or runs again. Everything we had open is dead then.
    Service(bool),
    /// Somebody else moved a program's slider.
    Moved { instance: String, volume: f32, muted: bool, signs: Signs },
    Woke,
}
pub type Hear = Arc<dyn Fn(Said) + Send + Sync>;

// ---------------------------------------------------------------- outputs

pub struct Output {
    pub id: String,
    /// "Słuchawki (AirPods Pro)", for the test switch and the log.
    pub full: String,
    /// "AirPods Pro". People put their names into it, so it never goes into the log. [`Output::sort`] does.
    pub name: String,
    /// What sort of output it is, for the log: "Bluetooth", "screen", "USB", "cable" or "software".
    pub sort: &'static str,
    pub headphones: bool,
    pub bluetooth: bool,
    /// It sets the volume itself.
    pub hardware: bool,
    /// Windows' lowest volume in dB.
    pub bottom: f32,
    /// What Windows calls it in the registry.
    pub part: String,
    /// The Bluetooth address of the headphones, when it belongs to some.
    pub address: Option<u64>,
    pub allowed: bool,
    dev: IMMDevice,
    vol: IAudioEndpointVolume,
    man: IAudioSessionManager2,
    met: IAudioMeterInformation,
    said: Mutex<Option<(IAudioEndpointVolumeCallback, IAudioSessionNotification)>>,
}
unsafe impl Send for Output {}
unsafe impl Sync for Output {}

fn text(p: &Store, key: &PROPERTYKEY) -> String {
    unsafe { p.GetValue(key) }.map(|v| v.to_string()).unwrap_or_default()
}
impl Output {
    fn new(dev: IMMDevice) -> Result<Output> {
        unsafe {
            let id = taken(dev.GetId()?);
            let p = dev.OpenPropertyStore(STGM_READ)?;
            let full = text(&p, &PKEY_Device_FriendlyName);
            let name = text(&p, &PKEY_DeviceInterface_FriendlyName);
            let bus = text(&p, &PKEY_Device_EnumeratorName);
            let form = p.GetValue(&PKEY_AudioEndpoint_FormFactor).ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(0);
            let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
            let (mut lo, mut hi, mut step) = (-96.0, 0.0, 0.0);
            let _ = vol.GetVolumeRange(&mut lo, &mut hi, &mut step);
            let allowed = match (&lab().output, lab().on()) {
                (Some(o), _) => full.to_lowercase().contains(&o.to_lowercase()),
                (None, on) => !on,
            };
            let plug = plug_of(&dev).unwrap_or_default();
            Ok(Output {
                part: part_of(&plug),
                address: address_of(&plug),
                name: if name.is_empty() { full.clone() } else { name },
                headphones: [Headphones, Headset].contains(&EndpointFormFactor(form as i32)),
                sort: match bus.to_uppercase().as_str() {
                    b if b.starts_with("BTH") => "Bluetooth",
                    _ if EndpointFormFactor(form as i32) == DigitalAudioDisplayDevice => "screen",
                    "USB" => "USB",
                    "" | "ROOT" | "SWD" => "software",
                    // HDAUDIO, INTELAUDIO, SOUNDWIRE and whatever comes next.
                    _ => "cable",
                },
                bluetooth: bus.to_uppercase().starts_with("BTH"),
                hardware: vol.QueryHardwareSupport().unwrap_or(0) & ENDPOINT_HARDWARE_SUPPORT_VOLUME != 0,
                bottom: lo,
                man: dev.Activate(CLSCTX_ALL, None)?,
                met: dev.Activate(CLSCTX_ALL, None)?,
                said: Mutex::new(None),
                id,
                full,
                allowed,
                dev,
                vol,
            })
        }
    }
    /// Starts telling about its volume and about new programs.
    pub fn listen(&self, hear: &Hear, born: &Arc<dyn Fn(&str, &Session) + Send + Sync>) -> Result<()> {
        unsafe {
            let v: IAudioEndpointVolumeCallback = VolumeSaid { output: self.id.clone(), hear: hear.clone() }.into();
            let n: IAudioSessionNotification = BornSaid { output: self.id.clone(), full: self.full.clone(), hear: hear.clone(), first: born.clone() }.into();
            self.vol.RegisterControlChangeNotify(&v)?;
            *self.said.lock().unwrap_or_else(|e| e.into_inner()) = Some((v, n.clone()));
            self.man.RegisterSessionNotification(&n)?;
            // Windows only starts telling after somebody has asked for the list.
            self.man.GetSessionEnumerator()?.GetCount()?;
        }
        Ok(())
    }
    /// From 0 to 1, in Windows' decibels, and muted.
    pub fn volume(&self) -> Result<(f32, f32, bool)> {
        unsafe { Ok((self.vol.GetMasterVolumeLevelScalar()?, self.vol.GetMasterVolumeLevel()?, self.vol.GetMute()?.as_bool())) }
    }
    /// Tests that run beside others leave the volume of the shared output alone: `volume.txt` in the test folder says so.
    fn may_turn(&self) -> bool {
        self.allowed && !lab().dir.as_ref().is_some_and(|d| d.join("volume.txt").exists())
    }
    /// The only place that moves the volume of an output.
    pub fn set_volume(&self, v: f32) -> bool {
        self.may_turn() && unsafe { self.vol.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), &OURS) }.is_ok()
    }
    /// The same in Windows' own decibels, for outputs where they mean something.
    pub fn set_level(&self, db: f32) -> bool {
        self.may_turn() && unsafe { self.vol.SetMasterVolumeLevel(db.clamp(self.bottom, 0.0), &OURS) }.is_ok()
    }
    pub fn set_mute(&self, m: bool) -> bool {
        self.may_turn() && unsafe { self.vol.SetMute(m, &OURS) }.is_ok()
    }
    /// The level of everything together, before the volume of the output. 0 to 1.
    pub fn peak(&self) -> Result<f32> {
        unsafe { self.met.GetPeakValue() }
    }
    pub fn sessions(&self) -> Result<Vec<Session>> {
        unsafe {
            let e = self.man.GetSessionEnumerator()?;
            Ok((0..e.GetCount()?).filter_map(|i| Session::new(&e.GetSession(i).ok()?, &self.full).ok()).collect())
        }
    }
    /// Opens a recording of everything that comes out of it.
    pub fn record(&self) -> Result<crate::record::Tape> {
        crate::record::Tape::output(&self.dev)
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        if let Some((v, n)) = self.said.lock().unwrap_or_else(|e| e.into_inner()).take() {
            unsafe {
                let _ = self.vol.UnregisterControlChangeNotify(&v);
                let _ = self.man.UnregisterSessionNotification(&n);
            }
        }
    }
}
/// The device an output is plugged into: `{2}.\\?\usb#vid_0b0e&pid_24c8#7&12&0#{…}\global/00010002`.
fn plug_of(dev: &IMMDevice) -> Option<String> {
    unsafe {
        let t: IDeviceTopology = dev.Activate(CLSCTX_ALL, None).ok()?;
        Some(taken(t.GetConnector(0).ok()?.GetConnectorIdConnectedTo().ok()?))
    }
}
/// The same without the third part, which is how the registry has it.
fn part_of(plug: &str) -> String {
    let p: Vec<&str> = plug.splitn(4, '#').collect();
    if p.len() == 4 { format!("{}#{}#{}", p[0], p[1], p[3]) } else { plug.into() }
}
/// The third part of Bluetooth headphones ends with their address: `…&0&0011aabbccdd_c00000000`.
fn address_of(plug: &str) -> Option<u64> {
    let p: Vec<&str> = plug.splitn(4, '#').collect();
    if p.len() != 4 || !p[0].to_lowercase().ends_with("bthenum") {
        return None;
    }
    let a = p[2].rsplit('&').next()?.split('_').next()?;
    (a.len() == 12).then(|| u64::from_str_radix(a, 16).ok()).flatten().filter(|a| *a != 0)
}

/// For tests: `spatial.txt` in the test folder stands for an output with spatial sound, and for programs that hide their level.
fn pretend_spatial() -> bool {
    lab().dir.as_ref().is_some_and(|d| d.join("spatial.txt").exists())
}
/// The spatial sound that is on for this output, by its name: "Dolby Atmos". Some games hide their level from the meters then.
pub fn spatial(output: &str) -> Option<String> {
    use windows::Media::Audio::*;
    if pretend_spatial() {
        return Some("Windows Sonic".into());
    }
    let id = HSTRING::from(format!(r"\\?\SWD#MMDEVAPI#{output}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}"));
    let on = SpatialAudioDeviceConfiguration::GetForDeviceId(&id).ok()?.ActiveSpatialAudioFormat().ok()?.to_string_lossy().to_lowercase();
    if on.is_empty() || on.contains("00000000-0000-0000-0000-000000000000") {
        return None;
    }
    let is = |f: Result<HSTRING>| f.is_ok_and(|f| f.to_string_lossy().to_lowercase() == on);
    Some(
        if is(SpatialAudioFormatSubtype::WindowsSonic()) {
            "Windows Sonic"
        } else if is(SpatialAudioFormatSubtype::DolbyAtmosForHeadphones()) || is(SpatialAudioFormatSubtype::DolbyAtmosForHomeTheater()) || is(SpatialAudioFormatSubtype::DolbyAtmosForSpeakers()) {
            "Dolby Atmos"
        } else if is(SpatialAudioFormatSubtype::DTSHeadphoneX()) || is(SpatialAudioFormatSubtype::DTSXUltra()) || is(SpatialAudioFormatSubtype::DTSXForHomeTheater()) {
            "DTS"
        } else {
            return Some(base::t!("Spatial sound").to_string());
        }
        .into(),
    )
}

/// All outputs of the PC, and what happens to them.
pub struct Devices {
    en: IMMDeviceEnumerator,
    said: Option<IMMNotificationClient>,
}
unsafe impl Send for Devices {}
impl Devices {
    pub fn new() -> Result<Devices> {
        Ok(Devices { en: unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? }, said: None })
    }
    pub fn listen(&mut self, hear: &Hear) -> Result<()> {
        let c: IMMNotificationClient = OutputSaid(hear.clone()).into();
        unsafe { self.en.RegisterEndpointNotificationCallback(&c)? };
        self.said = Some(c);
        Ok(())
    }
    /// Ids of the active outputs.
    pub fn ids(&self) -> Result<Vec<String>> {
        unsafe {
            let c = self.en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            Ok((0..c.GetCount()?).filter_map(|i| c.Item(i).ok()?.GetId().ok().map(|p| taken(p))).collect())
        }
    }
    pub fn open(&self, id: &str) -> Result<Output> {
        Output::new(unsafe { self.en.GetDevice(&HSTRING::from(id))? })
    }
    /// The output programs play to when they don't choose one.
    pub fn default(&self) -> Option<String> {
        self.default_for(eMultimedia)
    }
    /// The one calls play to.
    pub fn for_calls(&self) -> Option<String> {
        self.default_for(eCommunications)
    }
    fn default_for(&self, what: ERole) -> Option<String> {
        unsafe { self.en.GetDefaultAudioEndpoint(eRender, what).ok()?.GetId().ok().map(|p| taken(p)) }
    }
}
impl Drop for Devices {
    fn drop(&mut self) {
        if let Some(c) = self.said.take() {
            unsafe {
                let _ = self.en.UnregisterEndpointNotificationCallback(&c);
            }
        }
    }
}

#[implement(IMMNotificationClient)]
struct OutputSaid(Hear);
impl IMMNotificationClient_Impl for OutputSaid_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        (self.0)(Said::Outputs);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        (self.0)(Said::Outputs);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        (self.0)(Said::Outputs);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender {
            (self.0)(Said::Outputs);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeSaid {
    output: String,
    hear: Hear,
}
impl IAudioEndpointVolumeCallback_Impl for VolumeSaid_Impl {
    fn OnNotify(&self, d: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(d) = unsafe { d.as_ref() } {
            let ours = d.guidEventContext == OURS;
            let signs = if ours { Signs::default() } else { signs(None) };
            (self.hear)(Said::Volume { output: self.output.clone(), volume: d.fMasterVolume, muted: d.bMuted.as_bool(), ours, signs });
        }
        Ok(())
    }
}
#[implement(IAudioSessionNotification)]
struct BornSaid {
    output: String,
    full: String,
    hear: Hear,
    /// Turns it down, still before its first sound.
    first: Arc<dyn Fn(&str, &Session) + Send + Sync>,
}
impl IAudioSessionNotification_Impl for BornSaid_Impl {
    fn OnSessionCreated(&self, s: Ref<IAudioSessionControl>) -> Result<()> {
        let s = Session::new(s.ok()?, &self.full)?;
        (self.first)(&self.full, &s);
        let said = Said::Born { output: self.output.clone(), session: s.clone() };
        let (exe, hear) = (s.exe(), self.hear.clone());
        if s.pid == std::process::id() || details_known(&exe) {
            hear(said);
        } else {
            // The first look into a new exe can take a second, because the virus scanner reads it first. Neither Windows nor
            // the desk should wait for that.
            let _ = std::thread::Builder::new().name("loud details".into()).spawn(move || {
                // For tests: a virus scanner that takes its time.
                if lab().dir.as_ref().is_some_and(|d| d.join("slow.txt").exists()) {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                }
                details(&exe);
                hear(said);
            });
        }
        Ok(())
    }
}

/// Tells when Windows' sound service stops or starts. Without this nobody would tell us about new programs after a restart of
/// it, when none was open at that moment.
pub struct Service {
    scm: isize,
    service: isize,
    watch: isize,
    #[allow(dead_code)]
    hear: Box<Hear>,
}
unsafe impl Send for Service {}
#[link(name = "advapi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn OpenSCManagerW(machine: PCWSTR, database: PCWSTR, access: u32) -> isize;
    fn OpenServiceW(scm: isize, name: PCWSTR, access: u32) -> isize;
    fn CloseServiceHandle(h: isize) -> BOOL;
}
#[link(name = "sechost", kind = "raw-dylib")]
unsafe extern "system" {
    fn SubscribeServiceChangeNotifications(service: isize, event: i32, call: unsafe extern "system" fn(u32, *mut std::ffi::c_void), context: *const std::ffi::c_void, watch: *mut isize) -> u32;
    fn UnsubscribeServiceChangeNotifications(watch: isize);
}
unsafe extern "system" fn service_said(what: u32, context: *mut std::ffi::c_void) {
    let hear = &*(context as *const Hear);
    match what {
        1 => hear(Said::Service(false)),
        8 => hear(Said::Service(true)),
        _ => {}
    }
}
impl Service {
    pub fn watch(hear: &Hear) -> Option<Service> {
        let mut s = Service { scm: 0, service: 0, watch: 0, hear: Box::new(hear.clone()) };
        unsafe {
            s.scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), 1);
            s.service = if s.scm != 0 { OpenServiceW(s.scm, w!("Audiosrv"), 4) } else { 0 };
            // 2 = tell when its state changes.
            if s.service == 0 || SubscribeServiceChangeNotifications(s.service, 2, service_said, &*s.hear as *const Hear as *const _, &mut s.watch) != 0 {
                return None;
            }
        }
        Some(s)
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        unsafe {
            // Waits until a call that is under way has ended.
            if self.watch != 0 {
                UnsubscribeServiceChangeNotifications(self.watch);
            }
            for h in [self.service, self.scm] {
                if h != 0 {
                    let _ = CloseServiceHandle(h);
                }
            }
        }
    }
}

/// Tells when the PC wakes up. Outputs often come back with new insides then.
pub struct Sleep(*mut std::ffi::c_void, #[allow(dead_code)] Box<Hear>);
unsafe impl Send for Sleep {}
unsafe extern "system" fn sleep_said(context: *const std::ffi::c_void, what: u32, _: *const std::ffi::c_void) -> u32 {
    if matches!(what, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) {
        (*(context as *const Hear))(Said::Woke);
    }
    0
}
impl Sleep {
    pub fn watch(hear: &Hear) -> Option<Sleep> {
        use windows::Win32::System::Power::*;
        let hear = Box::new(hear.clone());
        let how = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(sleep_said), Context: &*hear as *const Hear as *mut _ };
        let mut h = std::ptr::null_mut();
        let r = unsafe { PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, HANDLE(&how as *const _ as *mut _), &mut h) };
        (r == ERROR_SUCCESS).then_some(Sleep(h, hear))
    }
}
impl Drop for Sleep {
    fn drop(&mut self) {
        use windows::Win32::System::Power::*;
        unsafe {
            let _ = PowerUnregisterSuspendResumeNotification(HPOWERNOTIFY(self.0 as isize));
        }
    }
}

// ---------------------------------------------------------------- sessions

/// One sound of one process on one output, as Windows lists it.
#[derive(Clone)]
pub struct Session {
    ctl: IAudioSessionControl2,
    pub instance: String,
    /// 0 for Windows' own pings.
    pub pid: u32,
    pub pings: bool,
    pub output: String,
}
unsafe impl Send for Session {}
unsafe impl Sync for Session {}
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "session of {}", self.pid)
    }
}
impl Session {
    fn new(c: &IAudioSessionControl, output: &str) -> Result<Session> {
        let ctl: IAudioSessionControl2 = c.cast()?;
        unsafe {
            Ok(Session {
                instance: taken(ctl.GetSessionInstanceIdentifier()?),
                pid: ctl.GetProcessId().unwrap_or(0),
                pings: ctl.IsSystemSoundsSession() == S_OK,
                output: output.into(),
                ctl,
            })
        }
    }
    pub fn active(&self) -> bool {
        unsafe { self.ctl.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)
    }
    /// It has ended.
    pub fn over(&self) -> bool {
        unsafe { self.ctl.GetState() }.is_ok_and(|s| s == AudioSessionStateExpired)
    }
    /// Where the exe is. If Windows doesn't let us ask the process, the path in the name of the session has to do.
    pub fn exe(&self) -> PathBuf {
        base::win::exe_of(self.pid).unwrap_or_else(|| crate::keep::exe_path(crate::keep::identity(&self.instance)).into())
    }
}

static DETAILS: RwLock<BTreeMap<PathBuf, (String, String)>> = RwLock::new(BTreeMap::new());
fn details_known(exe: &std::path::Path) -> bool {
    DETAILS.read().unwrap_or_else(|e| e.into_inner()).contains_key(exe)
}
/// Name and maker of a program. Slow only the first time.
pub fn details(exe: &std::path::Path) -> (String, String) {
    if let Some(d) = DETAILS.read().unwrap_or_else(|e| e.into_inner()).get(exe) {
        return d.clone();
    }
    let d = base::win::program_details(exe);
    let mut all = DETAILS.write().unwrap_or_else(|e| e.into_inner());
    // An update of a program can bring the same path with other details, so nothing is kept for ever.
    if all.len() > 200 {
        all.clear();
    }
    all.insert(exe.into(), d.clone());
    d
}

/// The slider of one session. The person's own value is put away before the first change and comes back with [`Slider::give_back`].
pub struct Slider {
    pub session: Session,
    vol: ISimpleAudioVolume,
    met: IAudioMeterInformation,
    /// May it be touched at all? Not when the test switch says no, and not for programs the person wants left alone.
    allowed: bool,
    /// For tests: its meter shows nothing, like that of some games with spatial sound.
    hides: bool,
    keep: Arc<Keep>,
    slot: Mutex<Option<(Slot, Own)>>,
    said: Mutex<Option<IAudioSessionEvents>>,
}
unsafe impl Send for Slider {}
unsafe impl Sync for Slider {}
/// The test switch, asked for a session: right output and right program?
pub fn may_touch(output_full: &str, exe: &std::path::Path) -> bool {
    let l = lab();
    if !l.on() {
        return true;
    }
    let file = exe.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    l.output.as_ref().is_some_and(|o| output_full.to_lowercase().contains(&o.to_lowercase())) && l.may_touch(&file)
}
impl Slider {
    pub fn new(session: Session, exe: &std::path::Path, leave: bool, keep: Arc<Keep>) -> Result<Slider> {
        Ok(Slider {
            vol: session.ctl.cast()?,
            met: session.ctl.cast()?,
            allowed: !leave && session.pid != std::process::id() && may_touch(&session.output, exe),
            hides: pretend_spatial(),
            slot: Mutex::new(None),
            said: Mutex::new(None),
            keep,
            session,
        })
    }
    pub fn allowed(&self) -> bool {
        self.allowed
    }
    pub fn listen(&self, hear: &Hear) -> Result<()> {
        let e: IAudioSessionEvents = SessionSaid { instance: self.session.instance.clone(), pid: self.session.pid, hear: hear.clone() }.into();
        unsafe { self.session.ctl.RegisterAudioSessionNotification(&e)? };
        *self.said.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
        Ok(())
    }
    /// The level before the slider, 0 to 1. Asks the sound service, which costs about 10 us of processor time.
    pub fn peak(&self) -> Result<f32> {
        unsafe { self.met.GetPeakValue() }.map(|p| if self.hides { 0.0 } else { p })
    }
    pub fn now(&self) -> Result<Own> {
        unsafe { Ok(Own { volume: self.vol.GetMasterVolume()?, mute: self.vol.GetMute()?.as_bool() }) }
    }
    /// Is this exactly where we had put it, or where the person had it? A voice program puts back what it has found.
    pub fn is_back(&self, volume: f32) -> bool {
        self.slot.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|(slot, _)| self.keep.is_back(slot, volume))
    }
    /// Somebody else moved it, and it wasn't the person. In dB.
    pub fn somebody_set(&self, db: f32) {
        if let Some((slot, own)) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
            && let Some(v) = self.keep.somebody_set(*slot, crate::meter::from_db(db))
        {
            own.volume = v;
        }
    }
    /// A voice program holds it down here, or has let it go. In dB.
    pub fn held(&self, at: Option<f32>) {
        if let Some((slot, _)) = *self.slot.lock().unwrap_or_else(|e| e.into_inner()) {
            self.keep.held(slot, at.map(crate::meter::from_db));
        }
    }
    /// Where we have put it last, in dB. Whoever moves it since then doesn't change that. `None` = we haven't moved it yet.
    pub fn last(&self) -> Option<f32> {
        let v = self.slot.lock().unwrap_or_else(|e| e.into_inner()).map(|x| self.keep.last(x.0))?;
        (v > 0.0).then(|| crate::meter::to_db(v))
    }
    /// As long as this is the same, we haven't moved it.
    pub fn trace(&self) -> Option<(f32, u32)> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner()).map(|x| self.keep.trace(x.0))
    }
    /// The person's own value, only if we have put it away before. While we leave a program alone there is none, and asking must
    /// not make one: nobody would keep it up to date.
    pub fn noted(&self) -> Option<Own> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner()).map(|x| x.1)
    }
    /// The person's own value. Also puts it away, if that hasn't happened yet.
    pub fn original(&self) -> Option<Own> {
        self.adopted().map(|x| x.1)
    }
    fn adopted(&self) -> Option<(Slot, Own)> {
        let mut s = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if s.is_none() && self.allowed {
            *s = self.keep.adopt(&self.session.instance, self.now().ok()?);
        }
        *s
    }
    /// The only place that moves a program's slider.
    pub fn set(&self, v: f32) -> bool {
        let Some((slot, _)) = self.adopted() else { return false };
        let v = recognizable(v);
        self.keep.moving(slot, v);
        unsafe { self.vol.SetMasterVolume(v, &OURS) }.is_ok()
    }
    /// A former run of ours left it at this value.
    pub fn left_behind(&self) -> bool {
        self.allowed && self.now().is_ok_and(|n| self.keep.left_behind(&self.session.instance, n.volume))
    }
    /// How much louder it gets when it is given back, in dB. Without hush and everything else that is only for a moment.
    pub fn rise(&self) -> Option<f32> {
        self.adopted().map(|x| crate::meter::to_db(self.keep.rise(x.0)))
    }
    /// Where the loudness alone wants it, in dB.
    pub fn placed(&self, db: f32) {
        if let Some((slot, _)) = *self.slot.lock().unwrap_or_else(|e| e.into_inner()) {
            self.keep.placed(slot, crate::meter::from_db(db));
        }
    }
    /// Somebody else has the same session open and goes on with the same notes.
    pub fn hand_over(&self) {
        self.slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
    /// The person moved it, and that is their own value now. In dB.
    pub fn person_set(&self, db: f32) {
        if let Some((slot, own)) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let v = crate::meter::from_db(db).clamp(0.0, 1.0);
            // 0 % is exactly 0.
            own.volume = if crate::keep::silenced(v) { 0.0 } else { v };
            self.keep.person_set(*slot, own.volume);
        }
    }
    /// The only place that mutes a program. A mute made here is over when we end, or somebody would sit before a silent program
    /// and nothing could explain it. Bringing a program back is for good.
    pub fn mute(&self, m: bool) -> bool {
        let Some((slot, _)) = self.adopted() else { return false };
        self.keep.muting(slot, m);
        let ok = unsafe { self.vol.SetMute(m, &OURS) }.is_ok();
        if ok && !m {
            self.person_muted(false);
        }
        ok
    }
    /// The person mutes a program in our panel that we leave alone. That is like doing it in Windows' mixer.
    pub fn mute_for_person(&self, m: bool) -> bool {
        self.allowed && unsafe { self.vol.SetMute(m, &OURS) }.is_ok()
    }
    /// Somebody else muted it or brought it back.
    pub fn person_muted(&self, m: bool) {
        if let Some((slot, own)) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            own.mute = m;
            self.keep.person_muted(*slot, m);
        }
    }
    /// Everything as the person left it. A value that isn't ours stays. Works also when the program has just ended, and then it
    /// counts for the program's next start.
    pub fn give_back(&self) -> bool {
        let Some((slot, own)) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
        let Ok(now) = self.now() else {
            self.keep.gone(slot);
            return false;
        };
        let mut ok = true;
        if let Some(m) = self.keep.mute_to_restore(slot, now.mute) {
            ok &= unsafe { self.vol.SetMute(m, &OURS) }.is_ok();
        }
        if self.keep.is_ours(slot, now.volume) && !same(now.volume, own.volume) {
            ok &= unsafe { self.vol.SetMasterVolume(own.volume, &OURS) }.is_ok();
        } else if self.keep.is_held(slot) {
            // Our value comes back when nobody talks any more, so the note stays.
            ok = false;
        }
        if ok { self.keep.done(slot) } else { self.keep.gone(slot) }
        ok
    }
}
impl Drop for Slider {
    fn drop(&mut self) {
        // Whoever drops a slider without giving it back couldn't reach it any more. The notes stay for the program's next start.
        if let Some((slot, _)) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.keep.gone(slot);
        }
        if let Some(e) = self.said.lock().unwrap_or_else(|e| e.into_inner()).take() {
            unsafe {
                let _ = self.session.ctl.UnregisterAudioSessionNotification(&e);
            }
        }
    }
}

#[implement(IAudioSessionEvents)]
struct SessionSaid {
    instance: String,
    pid: u32,
    hear: Hear,
}
impl IAudioSessionEvents_Impl for SessionSaid_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, volume: f32, mute: BOOL, context: *const GUID) -> Result<()> {
        if unsafe { context.as_ref() } != Some(&OURS) {
            (self.hear)(Said::Moved { instance: self.instance.clone(), volume, muted: mute.as_bool(), signs: signs(Some(self.pid)) });
        }
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, s: AudioSessionState) -> Result<()> {
        (self.hear)(if s == AudioSessionStateExpired { Said::Over(self.instance.clone(), false) } else { Said::Playing(self.instance.clone(), s == AudioSessionStateActive) });
        Ok(())
    }
    fn OnSessionDisconnected(&self, why: AudioSessionDisconnectReason) -> Result<()> {
        (self.hear)(Said::Over(self.instance.clone(), why == DisconnectReasonServerShutdown || why == DisconnectReasonDeviceRemoval));
        Ok(())
    }
}

// ---------------------------------------------------------------- the person

/// Is this person in front of the PC? When two are signed in, the copy of the other one runs on in the background, and then the
/// volume of the outputs is none of its business. Being locked still counts as in front.
pub fn in_front() -> bool {
    use windows::Win32::System::RemoteDesktop::*;
    // For tests: nobody can switch the person of this PC.
    if lab().dir.as_ref().is_some_and(|d| d.join("away.txt").exists()) {
        return false;
    }
    let (mut p, mut n) = (PWSTR::null(), 0);
    unsafe {
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSConnectState, &mut p, &mut n).is_err() || p.is_null() || n < 4 {
            return true;
        }
        let state = *(p.0 as *const i32);
        WTSFreeMemory(p.0 as *mut _);
        state == WTSActive.0
    }
}

/// What the person is doing at this moment. `pid` is the program whose slider moved.
pub fn signs(pid: Option<u32>) -> Signs {
    if let Some(s) = test_signs() {
        return s;
    }
    let down = |k: VIRTUAL_KEY| {
        let s = unsafe { GetAsyncKeyState(k.0 as i32) } as u16;
        s & 0x8001 != 0
    };
    Signs {
        mouse: down(VK_LBUTTON) | down(VK_RBUTTON),
        volume_key: down(VK_VOLUME_UP) | down(VK_VOLUME_DOWN) | down(VK_VOLUME_MUTE),
        idle: idle(),
        front: front(pid),
    }
}
/// Seconds since the last key, click, touch or movement of the mouse.
pub fn idle() -> f32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut i).as_bool() {
            return 0.0;
        }
        GetTickCount().wrapping_sub(i.dwTime) as f32 / 1000.0
    }
}
/// The process a window belongs to. Windows' settings with the volume mixer and all Store apps live in a frame that belongs to
/// somebody else, and then the window inside counts.
fn owner(w: HWND) -> u32 {
    let mut p = 0;
    unsafe {
        let inside = FindWindowExW(Some(w), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null()).ok();
        GetWindowThreadProcessId(inside.filter(|i| !i.is_invalid()).unwrap_or(w), Some(&mut p));
    }
    p
}
fn front(pid: Option<u32>) -> Front {
    unsafe {
        let w = GetForegroundWindow();
        if w.is_invalid() {
            return Front::Else;
        }
        let p = owner(w);
        let exe = base::win::exe_of(p).unwrap_or_default();
        let file = |e: &std::path::Path| e.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut c = [0u16; 128];
        let n = GetClassNameW(w, &mut c) as usize;
        if p == std::process::id() || mixer(&file(&exe), &String::from_utf16_lossy(&c[..n])) {
            return Front::Mixer;
        }
        // Programs have many processes. The same exe is close enough.
        match pid {
            Some(q) if q == p || q != 0 && base::win::exe_of(q).is_some_and(|e| e == exe) => Front::Itself,
            _ => Front::Else,
        }
    }
}
/// The window in front fills its whole screen: the process it belongs to.
pub fn full_screen() -> Option<u32> {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let w = GetForegroundWindow();
        if w.is_invalid() || w == GetShellWindow() {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return None;
        }
        let s = m.rcMonitor;
        let p = owner(w);
        (r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom && p != 0).then_some(p)
    }
}
/// Tests have no hands. In the test mode a file in the test folder says what the person does: `mouse volume_key idle=0.1 mixer`.
fn test_signs() -> Option<Signs> {
    let t = std::fs::read_to_string(lab().dir.as_ref()?.join("hand.txt")).ok()?;
    let has = |w: &str| t.split_whitespace().any(|x| x == w);
    let idle = t.split_whitespace().find_map(|x| x.strip_prefix("idle=")?.parse().ok()).unwrap_or(99.0);
    let front = if has("mixer") { Front::Mixer } else if has("itself") { Front::Itself } else { Front::Else };
    Some(Signs { mouse: has("mouse"), volume_key: has("volume_key"), idle, front })
}

/// Who started whom: process, its parent, its file name.
pub fn processes() -> Vec<(u32, u32, String)> {
    let mut all = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let s = base::win::Own(s);
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s.0, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            all.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
            ok = Process32NextW(s.0, &mut e).is_ok();
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_output_knows_its_headphones() {
        let pods = r"{2}.\\?\bthenum#{0000110b-0000-1000-8000-00805f9b34fb}_vid&0001004c_pid&2027#7&1bd47d76&0&0011aabbccdd_c00000000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\src/00010001";
        assert_eq!(address_of(pods), Some(0x0011_AABB_CCDD));
        assert_eq!(part_of(pods), r"{2}.\\?\bthenum#{0000110b-0000-1000-8000-00805f9b34fb}_vid&0001004c_pid&2027#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\src/00010001");
        // Speakers with twelve letters in the same place are no headphones.
        for other in [r"{2}.\\?\usb#vid_0b0e&pid_24c8#7&1&0&0011aabbccdd_c0#{6994ad04}\global/00010002", r"{2}.\\?\root#steamstreamingspeakers#0000#{6994ad04}\topology/00010002", r"{2}.\\?\bthhfenum#bthhfpaudio#8&1&0&97#{6994ad04}\topo/1", ""] {
            assert_eq!(address_of(other), None, "{other}");
        }
        let mut s = base::Settings::default();
        s.pairs.insert(base::settings::address_key(0x0011_AABB_CCDD), base::settings::Pair { start_volume: Some(30), ..Default::default() });
        assert_eq!((s.start_volume(address_of(pods)), s.start_volume(None)), (Some(30), s.sound.gentle_start));
    }
}
