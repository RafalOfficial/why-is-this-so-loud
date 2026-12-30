//! Outputs and microphones as Windows has them right now, and who uses them. Reads, and changes nothing by itself.
use base::{loud::ProgramKey, win};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, mpsc::Sender},
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::*,
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::{Com::*, Diagnostics::ToolHelp::*, Registry::*},
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
    core::*,
};

use crate::hear::Note;

/// The three things a default is for: programs, music, calls. In this order everywhere.
pub const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

/// One output or microphone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct End {
    pub id: String,
    /// "Headphones (AirPods Pro)", in the language of Windows. For showing only.
    pub name: String,
    /// The best short name, see [`short_names`]: "AirPods Pro", "MSI G255PF E2".
    pub device: String,
    /// Its own name, "Headphones" or "MSI G255PF E2", and the name of the device it belongs to.
    pub own: String,
    pub of: String,
    /// HDMI, DisplayPort or another digital output: behind it is something with a name of its own.
    pub digital: bool,
    /// The person gave it this name in Windows.
    pub renamed: bool,
    /// Everything that belongs to one thing a person can hold has the same one.
    pub container: u128,
    /// The output of a headset that is only for calls. Windows 11 hides it, Windows 10 shows it.
    pub hands_free: bool,
    /// Made by a program, not something with a plug: Sonar, Voicemeeter, a virtual cable, a streaming output.
    pub made_up: bool,
    /// A line input, not a microphone.
    pub line: bool,
    /// Windows calls it headphones or a headset.
    pub headphones: bool,
}

pub fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
pub fn device(id: &str) -> Result<IMMDevice> {
    unsafe { enumerator()?.GetDevice(&HSTRING::from(id)) }
}
pub fn id_of(d: &IMMDevice) -> Result<String> {
    unsafe { Ok(win::taken(d.GetId()?)) }
}

fn text(p: &IPropertyStore, k: &PROPERTYKEY) -> String {
    unsafe { p.GetValue(k).map(|v| v.to_string()).unwrap_or_default() }
}

/// Reads everything about one endpoint that stays the same.
fn describe(d: &IMMDevice, id: &str) -> Result<End> {
    let p = unsafe { d.OpenPropertyStore(STGM_READ)? };
    let container = unsafe { p.GetValue(&PKEY_Device_ContainerId) }.ok().and_then(|v| guid(&v)).unwrap_or(0);
    // "HDAUDIO", "USB", "BTHENUM" for things with a plug or a radio, "ROOT" or "SWD" for things that exist only as software.
    let maker = text(&p, &PKEY_Device_EnumeratorName).to_ascii_uppercase();
    let form = unsafe { p.GetValue(&PKEY_AudioEndpoint_FormFactor) }.ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(0) as i32;
    let own = text(&p, &PKEY_Device_DeviceDesc);
    let given = [standard_name(&text(&p, &PKEY_AudioEndpoint_JackSubType)), plug_name(d)];
    Ok(End {
        id: id.into(),
        name: text(&p, &PKEY_Device_FriendlyName),
        device: String::new(),
        of: text(&p, &PKEY_DeviceInterface_FriendlyName),
        digital: [UnknownDigitalPassthrough, SPDIF, DigitalAudioDisplayDevice].iter().any(|f| f.0 == form),
        // Only if we know what Windows or the driver would have called it.
        renamed: given.iter().any(Option::is_some) && !given.iter().flatten().any(|g| *g == own),
        own,
        container,
        hands_free: maker == "BTHHFENUM",
        made_up: matches!(maker.as_str(), "ROOT" | "SWD"),
        line: form == LineLevel.0,
        headphones: [Headphones, Headset].iter().any(|f| f.0 == form),
    })
}

/// What Windows calls every plug of this kind, in its own language: "Speakers".
fn standard_name(kind: &str) -> Option<String> {
    let key = HSTRING::from(format!(r"SYSTEM\CurrentControlSet\Control\MediaCategories\{kind}"));
    let (mut b, mut n) = ([0u16; 256], 512u32);
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("Name"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])).filter(|s| !s.is_empty())
}
/// What the driver calls this plug. For a monitor that's the monitor's own name.
fn plug_name(d: &IMMDevice) -> Option<String> {
    unsafe {
        let t: IDeviceTopology = d.Activate(CLSCTX_ALL, None).ok()?;
        let part: IPart = t.GetConnector(0).ok()?.GetConnectedTo().ok()?.cast().ok()?;
        part.GetName().ok().map(|n| win::taken(n)).filter(|n| !n.is_empty())
    }
}

/// Names without the small print: `Realtek(R) Audio` is `Realtek Audio`.
fn clean(name: &str) -> String {
    let mut s = name.to_string();
    for noise in ["(R)", "(r)", "(TM)", "(tm)", "(C)", "(WDM)", "®", "™", "©"] {
        s = s.replace(noise, " ");
    }
    // Windows numbers a second device of the same kind: "2- USB Audio".
    if let Some((n, rest)) = s.split_once("- ") {
        if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) {
            s = rest.into();
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Finds the best short name for each. Behind a digital output is a monitor or an amplifier with a name of its own, everything else is
/// best known by its device: nobody has "Speakers" twice, but many have "AirPods Pro". A name that the person typed always wins, and no
/// two are called the same.
fn short_names(all: &mut [End]) {
    let first = |names: [String; 3]| names.into_iter().find(|n| !n.is_empty()).unwrap_or_default();
    let mut names: Vec<String> = all
        .iter()
        .map(|e| {
            let (own, of, name) = (clean(&e.own), clean(&e.of), clean(&e.name));
            first(if e.digital || e.renamed { [own, of, name] } else { [of, own, name] })
        })
        .collect();
    let twice = |names: &[String], i: usize| names.iter().enumerate().any(|(j, n)| j != i && n.to_lowercase() == names[i].to_lowercase());
    for way in [|e: &End| clean(&e.own), |e: &End| e.name.clone()] {
        let clash: Vec<usize> = (0..names.len()).filter(|i| twice(&names, *i)).collect();
        for i in clash {
            if !way(&all[i]).is_empty() {
                names[i] = way(&all[i]);
            }
        }
    }
    for (e, n) in all.iter_mut().zip(names) {
        e.device = n;
    }
}

/// A container id out of a property. The one that means "part of this PC" counts as none.
fn guid(v: &StructuredStorage::PROPVARIANT) -> Option<u128> {
    unsafe {
        let i = &v.Anonymous.Anonymous;
        if i.vt.0 != 72 || i.Anonymous.puuid.is_null() {
            return None;
        }
        let g = (*i.Anonymous.puuid).to_u128();
        (g != 0 && g != 0x00000000_0000_0000_ffff_ffffffffffff).then_some(g)
    }
}

/// Is it there and ready?
pub fn active(id: &str) -> bool {
    device(id).and_then(|d| unsafe { d.GetState() }).is_ok_and(|s| s == DEVICE_STATE_ACTIVE)
}
pub fn default_of(flow: EDataFlow, role: ERole) -> Option<String> {
    unsafe { enumerator().ok()?.GetDefaultAudioEndpoint(flow, role) }.ok().and_then(|d| id_of(&d).ok())
}
/// Output or microphone? The id says it: `{0.0.0.…` or `{0.0.1.…`.
pub fn flow_of(id: &str) -> EDataFlow {
    if id.starts_with("{0.0.1.") { eCapture } else { eRender }
}

/// All active outputs or microphones, the default of each role, and what we already know about them.
#[derive(Default)]
pub struct Ends {
    known: HashMap<String, End>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub outputs: Vec<End>,
    pub mics: Vec<End>,
    /// By [`ROLES`].
    pub output: [Option<String>; 3],
    pub mic: [Option<String>; 3],
}

impl Ends {
    /// Asks Windows again. An error means that its sound system doesn't answer.
    pub fn read(&mut self) -> Result<Snapshot> {
        let en = enumerator()?;
        let mut s = Snapshot::default();
        for flow in [eRender, eCapture] {
            let c = unsafe { en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)? };
            let mut all = vec![];
            for i in 0..unsafe { c.GetCount()? } {
                // One that vanishes between two calls is simply not there any more.
                let Ok(d) = (unsafe { c.Item(i) }) else { continue };
                let Ok(id) = id_of(&d) else { continue };
                if !self.known.contains_key(&id) {
                    match describe(&d, &id) {
                        Ok(e) => self.known.insert(id.clone(), e),
                        Err(_) => continue,
                    };
                }
                all.push(self.known[&id].clone());
            }
            short_names(&mut all);
            let def = ROLES.map(|r| unsafe { en.GetDefaultAudioEndpoint(flow, r) }.ok().and_then(|d| id_of(&d).ok()));
            if flow == eRender {
                (s.outputs, s.output) = (all, def);
            } else {
                (s.mics, s.mic) = (all, def);
            }
        }
        Ok(s)
    }
    /// Its name or something else about it changed.
    pub fn forget(&mut self, id: &str) {
        self.known.remove(id);
    }
}

/// The outputs and microphones of one headset, connected or not.
pub fn of_container(container: u128, flow: EDataFlow) -> Result<Vec<IMMDevice>> {
    unsafe {
        let c = enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
        let mut v = vec![];
        for i in 0..c.GetCount()? {
            let Ok(d) = c.Item(i) else { continue };
            let its = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_ContainerId)).ok().and_then(|v| guid(&v));
            if its == Some(container) {
                v.push(d);
            }
        }
        Ok(v)
    }
}

/// The id of a headset's output for good sound, connected or not.
pub fn output_of(container: u128) -> Option<String> {
    let all = of_container(container, eRender).ok()?;
    let calls = |d: &IMMDevice| unsafe { d.OpenPropertyStore(STGM_READ) }.is_ok_and(|p| text(&p, &PKEY_Device_EnumeratorName).eq_ignore_ascii_case("BTHHFENUM"));
    all.iter().find(|d| !calls(d)).or(all.first()).and_then(|d| id_of(d).ok())
}

/// A program behind a sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub key: ProgramKey,
    pub name: String,
}

/// Knows programs by their process number, without asking for more than their name.
#[derive(Default)]
pub struct Programs {
    seen: HashMap<PathBuf, Program>,
}
impl Programs {
    pub fn of(&mut self, pid: u32) -> Option<Program> {
        let mut exe = win::exe_of(pid)?;
        // Teams and others play through this helper of Windows. The program is the one that started it.
        let mut p = pid;
        for _ in 0..6 {
            if !exe.file_name().is_some_and(|f| f.eq_ignore_ascii_case("msedgewebview2.exe")) {
                break;
            }
            let Some((parent, path)) = parent(p).and_then(|q| Some((q, win::exe_of(q)?))) else { break };
            (p, exe) = (parent, path);
        }
        Some(self.at(&exe))
    }
    pub fn at(&mut self, exe: &Path) -> Program {
        if let Some(p) = self.seen.get(exe) {
            return p.clone();
        }
        let (name, maker) = win::program_details(exe);
        let p = Program { key: ProgramKey::new(exe, &maker), name };
        if self.seen.len() > 300 {
            self.seen.clear();
        }
        self.seen.insert(exe.into(), p.clone());
        p
    }
}

/// Every running process: number, parent, file name.
fn processes() -> Vec<(u32, u32, String)> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let s = win::Own(s);
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s.0, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            v.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
            more = Process32NextW(s.0, &mut e).is_ok();
        }
    }
    v
}
fn parent(pid: u32) -> Option<u32> {
    processes().into_iter().find(|p| p.0 == pid).map(|p| p.1).filter(|p| *p != 0 && *p != pid)
}
/// Does a program with this in its file name run?
pub fn runs(part: &str) -> bool {
    processes().iter().any(|p| p.2.to_lowercase().contains(part))
}
/// The running processes of a program.
pub fn running(programs: &mut Programs, key: &ProgramKey) -> Vec<u32> {
    processes()
        .into_iter()
        .filter(|(pid, _, file)| file.eq_ignore_ascii_case(key.file()) && win::exe_of(*pid).is_some_and(|e| programs.at(&e).key == *key))
        .map(|p| p.0)
        .collect()
}

/// Does an exe from one of Windows' lists belong to this program? They name it with its drive: `\Device\HarddiskVolume3\…`. If it's gone,
/// its name has to do: many programs live in a new folder after every update.
pub fn is_exe_of(listed: &Path, key: &ProgramKey) -> bool {
    let exe = PathBuf::from(format!(r"\\?\GLOBALROOT{}", listed.display()));
    let (_, maker) = win::program_details(&exe);
    let is = ProgramKey::new(&exe, &maker);
    is == *key || maker.is_empty() && is.file() == key.file()
}

/// A program that plays or records right now.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    /// The output or microphone.
    pub end: String,
    pub pid: u32,
    pub program: Program,
}

/// Something about a session changed: only says where. Windows calls it on its own threads, so nothing else happens here.
#[implement(IAudioSessionEvents, IAudioSessionNotification)]
struct Told {
    end: Arc<str>,
    tx: Sender<Note>,
}
impl Told {
    fn say(&self) -> Result<()> {
        let _ = self.tx.send(Note::Sessions(self.end.clone()));
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Told_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.say()
    }
}
impl IAudioSessionEvents_Impl for Told_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.say()
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.say()
    }
}

/// Watches who uses one output or microphone, as long as it exists.
pub struct Watch {
    manager: IAudioSessionManager2,
    notify: IAudioSessionNotification,
    events: IAudioSessionEvents,
    sessions: Vec<(String, IAudioSessionControl2)>,
}
impl Watch {
    pub fn new(id: &str, tx: &Sender<Note>) -> Result<Watch> {
        unsafe {
            let manager: IAudioSessionManager2 = device(id)?.Activate(CLSCTX_ALL, None)?;
            let told: IAudioSessionEvents = Told { end: id.into(), tx: tx.clone() }.into();
            let notify: IAudioSessionNotification = told.cast()?;
            manager.RegisterSessionNotification(&notify)?;
            Ok(Watch { manager, notify, events: told, sessions: vec![] })
        }
    }
    /// Who uses it right now. Also starts to listen to sessions that are new, and lets go of those that ended.
    pub fn read(&mut self, id: &str, programs: &mut Programs) -> Result<Vec<Use>> {
        let mut uses = vec![];
        unsafe {
            // Windows only tells about new sessions after somebody has counted them.
            let e = self.manager.GetSessionEnumerator()?;
            let mut now = Vec::with_capacity(e.GetCount()?.max(0) as usize);
            for i in 0..e.GetCount()? {
                let Ok(s) = e.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                let Ok(state) = s.GetState() else { continue };
                if state == AudioSessionStateExpired {
                    continue;
                }
                let name = s.GetSessionInstanceIdentifier().map(|p| win::taken(p)).unwrap_or_default();
                let kept = match self.sessions.iter().position(|k| k.0 == name) {
                    Some(k) => self.sessions.swap_remove(k),
                    None => {
                        if s.RegisterAudioSessionNotification(&self.events).is_err() {
                            continue;
                        }
                        (name, s)
                    }
                };
                if state == AudioSessionStateActive {
                    let pid = kept.1.GetProcessId().unwrap_or(0);
                    if pid != 0 && pid != std::process::id() {
                        // A program Windows won't tell us about still counts, only without its name.
                        let program = programs.of(pid).unwrap_or(Program { key: ProgramKey(String::new()), name: base::t!("A program").into() });
                        uses.push(Use { end: id.into(), pid, program });
                    }
                }
                now.push(kept);
            }
            for (_, gone) in self.sessions.drain(..) {
                let _ = gone.UnregisterAudioSessionNotification(&self.events);
            }
            self.sessions = now;
        }
        Ok(uses)
    }
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.sessions.len()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            for (_, s) in self.sessions.drain(..) {
                let _ = s.UnregisterAudioSessionNotification(&self.events);
            }
            let _ = self.manager.UnregisterSessionNotification(&self.notify);
        }
    }
}

/// The volume and the mute switch of an output or microphone.
pub fn volume(id: &str) -> Result<IAudioEndpointVolume> {
    unsafe { device(id)?.Activate(CLSCTX_ALL, None) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names(all: &[(&str, &str, bool, bool)]) -> Vec<String> {
        let mut v: Vec<End> = all.iter().map(|(own, of, digital, renamed)| End { name: format!("{own} ({of})"), own: own.to_string(), of: of.to_string(), digital: *digital, renamed: *renamed, ..Default::default() }).collect();
        short_names(&mut v);
        v.into_iter().map(|e| e.device).collect()
    }
    #[test]
    fn short_names_say_what_it_is() {
        // As on the PC this was made on, in Polish.
        let pc = [
            ("Słuchawki", "AirPods Pro", false, false),
            ("Realtek Digital Output", "Realtek(R) Audio", true, false),
            ("C27F390", "NVIDIA High Definition Audio", true, false),
            ("Głośniki", "Voice Changer Virtual Audio Device (WDM)", false, false),
            ("MSI G255PF E2", "NVIDIA High Definition Audio", true, false),
        ];
        assert_eq!(names(&pc), ["AirPods Pro", "Realtek Digital Output", "C27F390", "Voice Changer Virtual Audio Device", "MSI G255PF E2"]);
        assert_eq!(names(&[("Speakers", "Realtek(R) Audio", false, false)]), ["Realtek Audio"]);
        assert_eq!(names(&[("Desk", "Realtek(R) Audio", false, true), ("Headphones", "Realtek(R) Audio", false, false)]), ["Desk", "Realtek Audio"], "typed by the person");
        assert_eq!(names(&[("", "", false, false), ("Speakers", "", false, false)]), ["()", "Speakers"]);
    }
    #[test]
    fn no_two_have_the_same_name() {
        assert_eq!(names(&[("Speakers", "Realtek(R) Audio", false, false), ("Headphones", "Realtek(R) Audio", false, false)]), ["Speakers", "Headphones"]);
        // Two of the same kind: only the long name tells them apart.
        assert_eq!(names(&[("Speakers", "USB Audio", false, false), ("Speakers", "2- USB Audio", false, false)]), ["Speakers (USB Audio)", "Speakers (2- USB Audio)"]);
        assert_eq!(names(&[("Speakers", "2- USB Audio", false, false)]), ["USB Audio"]);
        // Two monitors of the same kind on one graphics card can't be told apart by anybody.
        assert_eq!(names(&[("DELL", "NVIDIA", true, false), ("DELL", "NVIDIA", true, false)]), ["DELL (NVIDIA)", "DELL (NVIDIA)"]);
    }
    #[test]
    fn small_print_goes() {
        for (a, b) in [("Realtek(R) Audio", "Realtek Audio"), ("Intel(R) Smart Sound(TM)", "Intel Smart Sound"), ("Cable (WDM)", "Cable"), ("WH-1000XM4", "WH-1000XM4"), ("2- Desk Mic 2", "Desk Mic 2"), ("Mix - Main", "Mix - Main")] {
            assert_eq!(clean(a), b);
        }
    }
}
