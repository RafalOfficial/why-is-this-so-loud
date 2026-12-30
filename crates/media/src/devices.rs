//! Finds Bluetooth devices by the service they offer, straight from the device manager. Windows' own device watcher does the same,
//! but costs 5 MB and a second of work only to stand by.
use std::ffi::c_void;
use windows::{
    Win32::{
        Devices::{Bluetooth::*, DeviceAndDriverInstallation::*, Properties::*},
        Foundation::DEVPROPKEY,
    },
    core::*,
};

const BLUETOOTH: GUID = GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a);

/// The devices of this class that are there and offer this Bluetooth service, as Windows' newer calls want them.
pub fn with_service(class: &GUID, service: u128) -> Vec<String> {
    let mut b = vec![];
    unsafe {
        let mut n = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut n, class, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) == CR_SUCCESS {
            // Something can arrive between the two calls.
            b.resize(n as usize + 1024, 0u16);
            if CM_Get_Device_Interface_ListW(class, None, &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                b.clear();
            }
        }
    }
    b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).filter(|p| read(p, 2).and_then(|v| guid(&v)) == Some(service)).collect()
}
fn guid(v: &[u8]) -> Option<u128> {
    let v: &[u8; 16] = v.try_into().ok()?;
    let g = GUID::from_values(u32::from_le_bytes([v[0], v[1], v[2], v[3]]), u16::from_le_bytes([v[4], v[5]]), u16::from_le_bytes([v[6], v[7]]), [v[8], v[9], v[10], v[11], v[12], v[13], v[14], v[15]]);
    Some(g.to_u128())
}
/// A Bluetooth property of a device: 1 = address, 2 = service.
fn read(path: &str, pid: u32) -> Option<Vec<u8>> {
    unsafe {
        let (p, k) = (HSTRING::from(path), DEVPROPKEY { fmtid: BLUETOOTH, pid });
        let (mut kind, mut b, mut n) = (DEVPROPTYPE(0), [0u8; 256], 256u32);
        (CM_Get_Device_Interface_PropertyW(&p, &k, &mut kind, Some(b.as_mut_ptr()), &mut n, 0) == CR_SUCCESS).then(|| b[..n as usize].to_vec())
    }
}
pub fn address(path: &str) -> Option<u64> {
    let v = read(path, 1)?;
    let t: Vec<u16> = v.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    u64::from_str_radix(&String::from_utf16_lossy(&t), 16).ok()
}
/// What the person calls it.
pub fn name_of(address: u64) -> Option<String> {
    let mut d = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    d.Address.Anonymous.ullLong = address;
    let ok = unsafe { BluetoothGetDeviceInfo(None, &mut d) } == 0;
    let n = String::from_utf16_lossy(&d.szName).split('\0').next().unwrap_or_default().trim().to_string();
    (ok && !n.is_empty()).then_some(n)
}

type Call = Box<dyn Fn() + Send + Sync>;
/// Windows tells when a device of this class comes or goes, for as long as this lives.
pub struct Note(HCMNOTIFICATION, *mut Call);
unsafe impl Send for Note {}
impl Note {
    pub fn new(class: GUID, f: impl Fn() + Send + Sync + 'static) -> Option<Note> {
        unsafe extern "system" fn heard(_: HCMNOTIFICATION, to: *const c_void, what: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
            if what == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL || what == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL {
                (*(to as *const Call))();
            }
            0
        }
        let mut filter = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, ..Default::default() };
        filter.u.DeviceInterface = CM_NOTIFY_FILTER_0_0 { ClassGuid: class };
        let to = Box::into_raw(Box::new(Box::new(f) as Call));
        let mut h = HCMNOTIFICATION::default();
        if unsafe { CM_Register_Notification(&filter, Some(to as *const c_void), Some(heard), &mut h) } == CR_SUCCESS {
            Some(Note(h, to))
        } else {
            drop(unsafe { Box::from_raw(to) });
            None
        }
    }
}
impl Drop for Note {
    fn drop(&mut self) {
        // This waits for a call that is just running, so the box isn't used any more afterwards.
        unsafe {
            CM_Unregister_Notification(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}
