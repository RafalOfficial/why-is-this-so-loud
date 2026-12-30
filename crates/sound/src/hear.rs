//! Everything Windows tells us by itself. Each callback only puts a note in the queue and returns: Windows calls some of them while it
//! holds its own locks, and asking it something in there can hang the whole sound system.
use base::sound::SoundCmd;
use std::{
    ffi::c_void,
    sync::{Arc, Mutex, mpsc::Sender},
};
use windows::{
    Win32::{
        Devices::{Bluetooth::*, DeviceAndDriverInstallation::*, FunctionDiscovery::*, Properties::*},
        Foundation::*,
        Media::Audio::*,
        UI::WindowsAndMessaging::{FindWindowExW, GetForegroundWindow, GetWindowThreadProcessId},
    },
    core::*,
};

use crate::{ends, nodes};

pub enum Note {
    Cmd(SoundCmd),
    Stop,
    /// An output or microphone came, went or changed, or a default did.
    Ends,
    /// It has a new name.
    Renamed(Arc<str>),
    /// Something about who uses this output or microphone changed.
    Sessions(Arc<str>),
    /// The list of Bluetooth devices, a link or a battery changed.
    Nodes,
    /// A link to a Bluetooth device came or went. `call` = the one that carries the voice, so everything is in call quality.
    Link { address: u64, call: bool, up: bool },
    /// The Bluetooth adapter came or went.
    Adapter,
    /// Bluetooth was switched on or off.
    Switched,
    /// The switch of the Bluetooth radio was found.
    Radio(Option<crate::radio::Switch>),
    /// Windows' sound service started or stopped.
    Service,
    /// From now on Windows tells us about outputs.
    Listening(Option<EndNews>),
    /// Somebody moved the level or the mute switch of the microphone.
    Level,
    /// Something on another thread has news for the brain.
    Brain(crate::brain::In),
}

#[implement(IMMNotificationClient)]
struct Ears(Sender<Note>);
impl IMMNotificationClient_Impl for Ears_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(Note::Ends);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Note::Ends);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Note::Ends);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Note::Ends);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, id: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        // Windows calls this dozens of times for every device that comes. Only a new name matters.
        if (*key == PKEY_Device_FriendlyName || *key == PKEY_DeviceInterface_FriendlyName) && !id.is_null() {
            let _ = self.0.send(Note::Renamed(unsafe { id.to_string() }.unwrap_or_default().into()));
        }
        Ok(())
    }
}

/// Outputs, microphones and defaults.
pub struct EndNews(IMMDeviceEnumerator, IMMNotificationClient);
// All threads of this crate are of the kind that may share such objects (`win::com`).
unsafe impl Send for EndNews {}
impl EndNews {
    pub fn new(tx: &Sender<Note>) -> Result<EndNews> {
        let (e, n) = (ends::enumerator()?, IMMNotificationClient::from(Ears(tx.clone())));
        unsafe { e.RegisterEndpointNotificationCallback(&n)? };
        Ok(EndNews(e, n))
    }
}
impl Drop for EndNews {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.UnregisterEndpointNotificationCallback(&self.1);
        }
    }
}

// `DeviceQuery` of the `windows` crate isn't switched on in this workspace, so the two calls are declared here.
#[repr(C)]
struct Filter {
    operator: u32,
    property: DEVPROPERTY,
}
type OnQuery = unsafe extern "system" fn(*mut c_void, *const c_void, *const c_void);
windows_core::link!("api-ms-win-devices-query-l1-1-0.dll" "system" fn DevCreateObjectQuery(kind: i32, flags: u32, count: u32, properties: *const DEVPROPCOMPKEY, filters: u32, filter: *const Filter, callback: OnQuery, context: *const c_void, query: *mut *mut c_void) -> HRESULT);
windows_core::link!("api-ms-win-devices-query-l1-1-0.dll" "system" fn DevCloseObjectQuery(query: *mut c_void) -> ());

unsafe extern "system" fn on_query(_: *mut c_void, context: *const c_void, _: *const c_void) {
    let tx = &*(context as *const Sender<Note>);
    let _ = tx.send(Note::Nodes);
}

/// Bluetooth devices: added, removed, link up or down, battery. Windows sends the whole list once at the beginning.
pub struct NodeNews(*mut c_void, *mut Sender<Note>);
unsafe impl Send for NodeNews {}
impl NodeNews {
    pub fn new(tx: &Sender<Note>) -> Result<NodeNews> {
        const DEVICE: i32 = 3;
        const KEEP_TELLING: u32 = 1;
        const EQUALS_IGNORE_CASE: u32 = 0x20002;
        let want = [nodes::CONNECTED_KEY, nodes::BATTERY, DEVPKEY_Device_FriendlyName].map(|k| DEVPROPCOMPKEY { Key: k, Store: DEVPROP_STORE_SYSTEM, LocaleName: PCWSTR::null() });
        let mut name = base::win::wide("BTHENUM");
        let filter = Filter {
            operator: EQUALS_IGNORE_CASE,
            property: DEVPROPERTY {
                CompKey: DEVPROPCOMPKEY { Key: DEVPKEY_Device_EnumeratorName, Store: DEVPROP_STORE_SYSTEM, LocaleName: PCWSTR::null() },
                Type: DEVPROP_TYPE_STRING,
                BufferSize: name.len() as u32 * 2,
                Buffer: name.as_mut_ptr() as *mut c_void,
            },
        };
        let (own, mut q) = (Box::into_raw(Box::new(tx.clone())), std::ptr::null_mut());
        unsafe {
            if let Err(e) = DevCreateObjectQuery(DEVICE, KEEP_TELLING, want.len() as u32, want.as_ptr(), 1, &filter, on_query, own as *const c_void, &mut q).ok() {
                drop(Box::from_raw(own));
                return Err(e);
            }
        }
        Ok(NodeNews(q, own))
    }
}
impl Drop for NodeNews {
    fn drop(&mut self) {
        unsafe {
            // Waits until no callback is running any more.
            DevCloseObjectQuery(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}

/// The adapter's own messages: links that come and go, with the address, quicker than anything else. While it is open, the adapter
/// can't be removed, so it is closed the moment Windows asks for that.
struct Radio {
    tx: Sender<Note>,
    handle: Mutex<Option<base::win::Own>>,
}
pub struct LinkNews(HCMNOTIFICATION, *const Radio);
unsafe impl Send for LinkNews {}

unsafe extern "system" fn on_radio(_: HCMNOTIFICATION, context: *const c_void, action: CM_NOTIFY_ACTION, data: *const CM_NOTIFY_EVENT_DATA, size: u32) -> u32 {
    let r = &*(context as *const Radio);
    match action {
        CM_NOTIFY_ACTION_DEVICECUSTOMEVENT => {
            let e = &(*data).u.DeviceHandle;
            let start = std::mem::offset_of!(CM_NOTIFY_EVENT_DATA, u) + std::mem::offset_of!(CM_NOTIFY_EVENT_DATA_0_1, Data);
            if e.EventGuid == GUID_BLUETOOTH_HCI_EVENT && size as usize >= start + size_of::<BTH_HCI_EVENT_INFO>() {
                let i = std::ptr::read_unaligned((data as *const u8).add(start) as *const BTH_HCI_EVENT_INFO);
                let _ = r.tx.send(Note::Link { address: i.bthAddress, call: i.connectionType == HCI_CONNECTION_TYPE_SCO as u8, up: i.connected != 0 });
            }
        }
        CM_NOTIFY_ACTION_DEVICEQUERYREMOVE | CM_NOTIFY_ACTION_DEVICEREMOVEPENDING | CM_NOTIFY_ACTION_DEVICEREMOVECOMPLETE => {
            if let Ok(mut h) = r.handle.lock() {
                *h = None;
            }
            let _ = r.tx.send(Note::Adapter);
        }
        _ => {}
    }
    ERROR_SUCCESS.0
}
impl LinkNews {
    /// `None` = there is no adapter, or it is off.
    pub fn new(tx: &Sender<Note>) -> Option<LinkNews> {
        unsafe {
            let (p, mut h) = (BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 }, HANDLE::default());
            let f = BluetoothFindFirstRadio(&p, &mut h).ok()?;
            let _ = BluetoothFindRadioClose(f);
            let own = Box::into_raw(Box::new(Radio { tx: tx.clone(), handle: Mutex::new(Some(base::win::Own(h))) }));
            let mut filter = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEHANDLE, ..Default::default() };
            filter.u.DeviceHandle.hTarget = h;
            let mut n = HCMNOTIFICATION::default();
            if CM_Register_Notification(&filter, Some(own as *const c_void), Some(on_radio), &mut n) != CR_SUCCESS {
                drop(Box::from_raw(own));
                return None;
            }
            Some(LinkNews(n, own))
        }
    }
}
impl Drop for LinkNews {
    fn drop(&mut self) {
        unsafe {
            // Waits until no callback is running any more.
            let _ = CM_Unregister_Notification(self.0);
            drop(Box::from_raw(self.1 as *mut Radio));
        }
    }
}

/// A Bluetooth adapter was plugged in, pulled out, or switched on or off.
pub struct AdapterNews(HCMNOTIFICATION, *mut Sender<Note>);
unsafe impl Send for AdapterNews {}
unsafe extern "system" fn on_adapter(_: HCMNOTIFICATION, context: *const c_void, _: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
    let _ = (*(context as *const Sender<Note>)).send(Note::Adapter);
    ERROR_SUCCESS.0
}
impl AdapterNews {
    pub fn new(tx: &Sender<Note>) -> Option<AdapterNews> {
        unsafe {
            let own = Box::into_raw(Box::new(tx.clone()));
            let mut filter = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, ..Default::default() };
            filter.u.DeviceInterface.ClassGuid = GUID_BTHPORT_DEVICE_INTERFACE;
            let mut n = HCMNOTIFICATION::default();
            if CM_Register_Notification(&filter, Some(own as *const c_void), Some(on_adapter), &mut n) != CR_SUCCESS {
                drop(Box::from_raw(own));
                return None;
            }
            Some(AdapterNews(n, own))
        }
    }
}
impl Drop for AdapterNews {
    fn drop(&mut self) {
        unsafe {
            let _ = CM_Unregister_Notification(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}

// `Services` of the `windows` crate isn't switched on in this workspace either.
windows_core::link!("advapi32.dll" "system" fn OpenSCManagerW(machine: PCWSTR, database: PCWSTR, access: u32) -> *mut c_void);
windows_core::link!("advapi32.dll" "system" fn OpenServiceW(manager: *mut c_void, name: PCWSTR, access: u32) -> *mut c_void);
windows_core::link!("advapi32.dll" "system" fn CloseServiceHandle(object: *mut c_void) -> BOOL);
windows_core::link!("advapi32.dll" "system" fn QueryServiceStatus(service: *mut c_void, status: *mut [u32; 7]) -> BOOL);
type OnService = unsafe extern "system" fn(u32, *const c_void);
windows_core::link!("sechost.dll" "system" fn SubscribeServiceChangeNotifications(service: *mut c_void, kind: i32, callback: OnService, context: *const c_void, subscription: *mut *mut c_void) -> u32);
windows_core::link!("sechost.dll" "system" fn UnsubscribeServiceChangeNotifications(subscription: *mut c_void) -> ());

/// The two services that are Windows' sound system: one knows the outputs, the other one plays.
pub struct ServiceNews {
    services: Vec<(*mut c_void, *mut c_void)>,
    own: *mut Sender<Note>,
}
unsafe impl Send for ServiceNews {}
unsafe extern "system" fn on_service(_: u32, context: *const c_void) {
    let _ = (*(context as *const Sender<Note>)).send(Note::Service);
}
impl ServiceNews {
    pub fn new(tx: &Sender<Note>) -> ServiceNews {
        const CONNECT: u32 = 1;
        const QUERY_STATUS: u32 = 4;
        const STATUS_CHANGE: i32 = 2;
        let own = Box::into_raw(Box::new(tx.clone()));
        let mut services = vec![];
        unsafe {
            let manager = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), CONNECT);
            if !manager.is_null() {
                for name in [w!("AudioEndpointBuilder"), w!("Audiosrv")] {
                    let s = OpenServiceW(manager, name, QUERY_STATUS);
                    if s.is_null() {
                        continue;
                    }
                    let mut sub = std::ptr::null_mut();
                    if SubscribeServiceChangeNotifications(s, STATUS_CHANGE, on_service, own as *const c_void, &mut sub) != 0 {
                        sub = std::ptr::null_mut();
                    }
                    services.push((s, sub));
                }
                let _ = CloseServiceHandle(manager);
            }
        }
        ServiceNews { services, own }
    }
    /// If Windows doesn't let us ask, we assume the best.
    pub fn running(&self) -> bool {
        const RUNNING: u32 = 4;
        self.services.iter().all(|(s, _)| {
            let mut status = [0u32; 7];
            unsafe { !QueryServiceStatus(*s, &mut status).as_bool() || status[1] == RUNNING }
        })
    }
}
impl Drop for ServiceNews {
    fn drop(&mut self) {
        unsafe {
            for (s, sub) in &self.services {
                if !sub.is_null() {
                    // Waits until no callback is running any more.
                    UnsubscribeServiceChangeNotifications(*sub);
                }
                let _ = CloseServiceHandle(*s);
            }
            drop(Box::from_raw(self.own));
        }
    }
}

/// The level and the mute switch of one microphone.
pub struct LevelNews {
    pub id: String,
    volume: Endpoints::IAudioEndpointVolume,
    told: Endpoints::IAudioEndpointVolumeCallback,
}
#[implement(Endpoints::IAudioEndpointVolumeCallback)]
struct LevelTold(Sender<Note>);
impl Endpoints::IAudioEndpointVolumeCallback_Impl for LevelTold_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Note::Level);
        Ok(())
    }
}
impl LevelNews {
    pub fn new(id: &str, tx: &Sender<Note>) -> Result<LevelNews> {
        let (volume, told) = (ends::volume(id)?, Endpoints::IAudioEndpointVolumeCallback::from(LevelTold(tx.clone())));
        unsafe { volume.RegisterControlChangeNotify(&told)? };
        Ok(LevelNews { id: id.into(), volume, told })
    }
    /// Muted, and the level from 0 to 1.
    pub fn read(&self) -> Result<(bool, f32)> {
        unsafe { Ok((self.volume.GetMute()?.as_bool(), self.volume.GetMasterVolumeLevelScalar()?)) }
    }
}
impl Drop for LevelNews {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.told);
        }
    }
}

/// Is the person in Windows' own settings, or in the small panel by the clock, right now? Then what happens to headsets and outputs is
/// their doing.
pub fn settings_open() -> bool {
    unsafe {
        let front = GetForegroundWindow();
        let is = |w: HWND| {
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            let exe = base::win::exe_of(pid).and_then(|e| e.file_name().map(|f| f.to_string_lossy().to_ascii_lowercase())).unwrap_or_default();
            (exe == "applicationframehost.exe", matches!(exe.as_str(), "systemsettings.exe" | "shellhost.exe" | "shellexperiencehost.exe" | "sndvol.exe" | "rundll32.exe" | "control.exe"))
        };
        match is(front) {
            (_, true) => true,
            // The frame around apps from the Store. What counts is who is inside.
            (true, _) => FindWindowExW(Some(front), None, w!("Windows.UI.Core.CoreWindow"), None).is_ok_and(|w| is(w).1),
            _ => false,
        }
    }
}

/// Is there a working adapter right now?
pub fn adapter() -> bool {
    unsafe {
        let (p, mut h) = (BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 }, HANDLE::default());
        let Ok(f) = BluetoothFindFirstRadio(&p, &mut h) else { return false };
        let _ = BluetoothFindRadioClose(f);
        drop(base::win::Own(h));
        true
    }
}
