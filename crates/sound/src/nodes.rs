//! Bluetooth headsets that are set up on this PC, read from Windows' list of devices, and the three things a normal program may ask of them:
//! connect, disconnect, call mode on or off. Everything goes by address and container, never by name.
use crate::ends;
use std::collections::BTreeMap;
use windows::{
    Win32::{
        Devices::{Bluetooth::*, DeviceAndDriverInstallation::*, Properties::*},
        Foundation::*,
        Media::{Audio::*, KernelStreaming::*},
        System::Com::CLSCTX_ALL,
    },
    core::*,
};

/// The part of a Bluetooth headset that is for calls.
pub const CALLS: GUID = GUID::from_u128(0x0000111E_0000_1000_8000_00805F9B34FB);
const HEADSET_OLD: u128 = 0x00001108_0000_1000_8000_00805F9B34FB;
const STEREO: u128 = 0x0000110B_0000_1000_8000_00805F9B34FB;

const CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29), pid: 15 };
pub const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
pub const CONNECTED_KEY: DEVPROPKEY = CONNECTED;

/// One headset, as Windows' device list knows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub address: u64,
    pub container: u128,
    pub name: String,
    pub vendor: u16,
    pub product: u16,
    /// There is a link. That doesn't mean yet that sound can play.
    pub connected: bool,
    pub battery: Option<u8>,
    pub call_mode: Option<bool>,
}

/// What the name of a device node says.
#[derive(Debug, PartialEq)]
enum Node {
    /// The device itself.
    Device(u64),
    /// One thing it can do.
    Service { address: u64, service: u128, vendor: u16, product: u16 },
}

/// `BTHENUM\DEV_AABBCCDDEEFF\…` or `BTHENUM\{service}_VID&0001004C_PID&2027\…&AABBCCDDEEFF_C00000000`.
fn parse(instance: &str) -> Option<Node> {
    let i = instance.to_ascii_uppercase();
    let rest = i.strip_prefix(r"BTHENUM\")?;
    let hex = |s: &str| u64::from_str_radix(s, 16).ok();
    if let Some(d) = rest.strip_prefix("DEV_") {
        return Some(Node::Device(hex(d.get(..12)?)?));
    }
    let (service, tail) = rest.strip_prefix('{')?.split_once('}')?;
    let service = u128::from_str_radix(&service.replace('-', ""), 16).ok()?;
    let address = hex(tail.rsplit_once('&')?.1.get(..12)?)?;
    let after = |k: &str, n: usize| tail.split_once(k).and_then(|(_, r)| r.get(..n)).and_then(hex).unwrap_or(0);
    // Four digits say whose list the vendor number is from: 1 is Bluetooth's, 2 is USB's. Apple stands in both.
    let vendor = match after("_VID&", 8) {
        0x0002_05AC => 0x004C,
        v => (v & 0xFFFF) as u16,
    };
    Some(Node::Service { address, service, vendor, product: after("_PID&", 4) as u16 })
}

fn instances(enumerator: PCWSTR, flags: u32) -> Vec<String> {
    let mut n = 0u32;
    unsafe {
        let f = CM_GETIDLIST_FILTER_ENUMERATOR | flags;
        // The list can grow between the two calls.
        for _ in 0..3 {
            if CM_Get_Device_ID_List_SizeW(&mut n, enumerator, f) != CR_SUCCESS {
                return vec![];
            }
            let mut b = vec![0u16; n as usize + 64];
            match CM_Get_Device_ID_ListW(enumerator, &mut b, f) {
                CR_SUCCESS => return b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect(),
                CR_BUFFER_SMALL => continue,
                _ => return vec![],
            }
        }
    }
    vec![]
}
fn node(instance: &str) -> Option<u32> {
    let (mut d, i) = (0u32, HSTRING::from(instance));
    unsafe { (CM_Locate_DevNodeW(&mut d, &i, CM_LOCATE_DEVNODE_PHANTOM) == CR_SUCCESS).then_some(d) }
}
fn property(node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let (mut t, mut n) = (DEVPROPTYPE::default(), 0u32);
    unsafe {
        let r = CM_Get_DevNode_PropertyW(node, key, &mut t, None, &mut n, 0);
        if r != CR_BUFFER_SMALL || n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        (CM_Get_DevNode_PropertyW(node, key, &mut t, Some(b.as_mut_ptr()), &mut n, 0) == CR_SUCCESS).then_some(b)
    }
}
fn text(node: u32, key: &DEVPROPKEY) -> Option<String> {
    let b = property(node, key)?;
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&w)).filter(|s| !s.trim().is_empty())
}

fn container_of(node: u32) -> Option<u128> {
    let b = property(node, &DEVPKEY_Device_ContainerId)?;
    let g = GUID::from_values(u32::from_le_bytes(b.get(..4)?.try_into().ok()?), u16::from_le_bytes(b.get(4..6)?.try_into().ok()?), u16::from_le_bytes(b.get(6..8)?.try_into().ok()?), b.get(8..16)?.try_into().ok()?);
    Some(g.to_u128())
}

/// All headsets that are set up on this PC. While Bluetooth is off, their nodes are only a memory of Windows: they still count, unconnected.
pub fn headsets(bluetooth_on: bool) -> Vec<Known> {
    let mut list = instances(w!("BTHENUM"), CM_GETIDLIST_FILTER_PRESENT);
    if list.is_empty() && !bluetooth_on {
        list = instances(w!("BTHENUM"), 0);
    }
    let mut found: BTreeMap<u64, (Known, bool)> = BTreeMap::new();
    for i in &list {
        let (Some(what), Some(n)) = (parse(i), node(i)) else { continue };
        let address = match what {
            Node::Device(a) | Node::Service { address: a, .. } => a,
        };
        let (k, sounds) = found.entry(address).or_insert_with(|| (Known { address, ..Default::default() }, false));
        if let Some(b) = property(n, &BATTERY).and_then(|b| b.first().copied()).filter(|b| *b <= 100) {
            k.battery = Some(b);
        }
        match what {
            Node::Device(_) => {
                k.name = text(n, &DEVPKEY_Device_FriendlyName).unwrap_or_default();
                k.connected = property(n, &CONNECTED).is_some_and(|b| b[0] != 0);
                k.container = container_of(n).unwrap_or(0);
            }
            Node::Service { service, vendor, product, .. } => {
                *sounds |= service == STEREO || service == HEADSET_OLD || service == CALLS.to_u128();
                if vendor != 0 {
                    (k.vendor, k.product) = (vendor, product);
                }
            }
        }
    }
    found
        .into_values()
        .filter(|(_, sounds)| *sounds)
        .map(|(mut k, _)| {
            if !bluetooth_on {
                k.connected = false;
            }
            k.call_mode = if bluetooth_on { call_mode(k.address) } else { None };
            k
        })
        .collect()
}

fn info(address: u64) -> BLUETOOTH_DEVICE_INFO {
    let mut i = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    i.Address.Anonymous.ullLong = address;
    i
}

/// Is call mode switched on in Windows for this headset? Reads only. `None` = Windows doesn't say.
pub fn call_mode(address: u64) -> Option<bool> {
    let (i, mut n) = (info(address), 0u32);
    unsafe {
        let r = BluetoothEnumerateInstalledServices(None, &i, &mut n, None);
        if r != ERROR_SUCCESS.0 && r != ERROR_MORE_DATA.0 {
            return None;
        }
        let mut v = vec![GUID::zeroed(); n as usize + 8];
        n = v.len() as u32;
        if BluetoothEnumerateInstalledServices(None, &i, &mut n, Some(v.as_mut_ptr())) != ERROR_SUCCESS.0 {
            return None;
        }
        Some(v[..n as usize].contains(&CALLS))
    }
}

/// Switches call mode on or off. Windows installs or removes a driver for it, which can take seconds. The error is Windows' own:
/// 5 = it wants an administrator.
pub fn set_call_mode(address: u64, on: bool) -> std::result::Result<(), u32> {
    let i = info(address);
    let r = unsafe { BluetoothSetServiceState(None, &i, &CALLS, if on { BLUETOOTH_SERVICE_ENABLE } else { BLUETOOTH_SERVICE_DISABLE }) };
    if r == ERROR_SUCCESS.0 { Ok(()) } else { Err(r) }
}

/// What is asked of a headset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Connect,
    Disconnect,
}

/// A headset has two halves with a filter each: sound in stereo, and the one for calls. Windows waits for the second one before it lets
/// sound through, so asking only for stereo takes 11 s where asking for both takes 2 (AirPods Pro 3, five rounds each). Without call mode
/// there is only one half, and it takes 1 s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Stereo,
    Calls,
}

/// The audio filters of a headset. Windows 11 doesn't show the output for calls, and some PCs have the stereo half under another name
/// than the device list says, so this looks at both.
pub fn filters(container: u128) -> Vec<(Half, String)> {
    let mut v: Vec<(Half, String)> = vec![];
    let mut add = |half, id: String| {
        if !id.is_empty() && !v.iter().any(|x| x.1.eq_ignore_ascii_case(&id)) {
            v.push((half, id));
        }
    };
    for (flow, half) in [(eRender, Half::Stereo), (eCapture, Half::Calls)] {
        for d in ends::of_container(container, flow).unwrap_or_default() {
            if let Ok(f) = behind(&d) {
                add(if f.to_ascii_lowercase().contains("bthhfenum") { Half::Calls } else { half }, f);
            }
        }
    }
    for (list, half) in [(w!("BTHENUM"), Half::Stereo), (w!("BTHHFENUM"), Half::Calls)] {
        for i in instances(list, CM_GETIDLIST_FILTER_PRESENT) {
            if half == Half::Stereo && !matches!(parse(&i), Some(Node::Service { service: STEREO, .. })) {
                continue;
            }
            if node(&i).and_then(|n| container_of(n)) == Some(container) {
                for path in interfaces(&i) {
                    add(half, format!("{{2}}.{path}"));
                }
            }
        }
    }
    v
}
/// The filter an output or microphone is plugged into.
fn behind(d: &IMMDevice) -> Result<String> {
    unsafe {
        let t: IDeviceTopology = d.Activate(CLSCTX_ALL, None)?;
        Ok(base::win::taken(t.GetConnector(0)?.GetDeviceIdConnectedTo()?))
    }
}
fn interfaces(instance: &str) -> Vec<String> {
    let (id, mut n) = (HSTRING::from(instance), 0u32);
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut n, &KSCATEGORY_AUDIO, &id, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; n as usize + 64];
        if CM_Get_Device_Interface_ListW(&KSCATEGORY_AUDIO, &id, &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// Is this half connected? Reads the plug of its filter, sends nothing. `None` = Windows doesn't say.
pub fn is_up(filter: &str) -> Option<bool> {
    unsafe {
        let t: IDeviceTopology = ends::device(filter).ok()?.Activate(CLSCTX_ALL, None).ok()?;
        let mut said = None;
        for i in 0..t.GetConnectorCount().ok()? {
            let Ok(part) = t.GetConnector(i).and_then(|c| c.cast::<IPart>()) else { continue };
            let mut raw = std::ptr::null_mut();
            if part.Activate(CLSCTX_ALL.0, &IKsJackDescription::IID, Some(&mut raw)).is_err() || raw.is_null() {
                continue;
            }
            let (jack, mut d) = (IKsJackDescription::from_raw(raw), KSJACK_DESCRIPTION::default());
            if jack.GetJackDescription(0, &mut d).is_ok() {
                said = Some(said.unwrap_or(false) || d.IsConnected.as_bool());
            }
        }
        said
    }
}
/// Which halves are connected.
pub fn halves_up(container: u128) -> (Option<bool>, Option<bool>) {
    let f = filters(container);
    let of = |h: Half| f.iter().filter(|x| x.0 == h).filter_map(|x| is_up(&x.1)).reduce(|a, b| a || b);
    (of(Half::Stereo), of(Half::Calls))
}

/// Sends the one-shot request to one or both halves, at the same moment, and says what the drivers answered. `Ok` only means that it was
/// asked: watch the output for the real answer. Can block for a moment, so not for the main thread of this crate.
pub fn ask(container: u128, want: Want, halves: &[Half]) -> Vec<(Half, Result<()>)> {
    let to: Vec<_> = filters(container).into_iter().filter(|f| halves.contains(&f.0)).collect();
    std::thread::scope(|s| {
        let asked: Vec<_> = to
            .iter()
            .map(|(half, filter)| {
                let h = s.spawn(move || {
                    base::win::com();
                    ask_one(filter, want)
                });
                (*half, h)
            })
            .collect();
        asked.into_iter().map(|(half, h)| (half, h.join().unwrap_or_else(|_| Err(E_FAIL.into())))).collect()
    })
}
fn ask_one(filter: &str, want: Want) -> Result<()> {
    unsafe {
        let k: IKsControl = ends::device(filter)?.Activate(CLSCTX_ALL, None)?;
        let p = KSIDENTIFIER {
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 {
                    Set: KSPROPSETID_BtAudio,
                    Id: if want == Want::Connect { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT }.0 as u32,
                    Flags: KSPROPERTY_TYPE_GET,
                },
            },
        };
        let mut n = 0u32;
        k.KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n)
    }
}

/// Drops the whole link to a headset at the adapter. Only for when the polite way didn't work.
pub fn cut(address: u64) -> Result<()> {
    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41000C;
    unsafe {
        let (p, mut h) = (BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 }, HANDLE::default());
        let _ = BluetoothFindRadioClose(BluetoothFindFirstRadio(&p, &mut h)?);
        let h = base::win::Own(h);
        let mut n = 0;
        windows::Win32::System::IO::DeviceIoControl(h.0, IOCTL_BTH_DISCONNECT_DEVICE, Some(&address as *const u64 as *const _), 8, None, 0, Some(&mut n), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_names_of_device_nodes() {
        assert_eq!(parse(r"BTHENUM\Dev_0011AABBCCDD\7&1bd47d76&0&BluetoothDevice_0011AABBCCDD"), Some(Node::Device(0x0011_AABB_CCDD)));
        let s = parse(r"BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}_VID&0001004c_PID&2027\7&1bd47d76&0&0011AABBCCDD_C00000000");
        assert_eq!(s, Some(Node::Service { address: 0x0011_AABB_CCDD, service: CALLS.to_u128(), vendor: 0x4C, product: 0x2027 }));
        // Some old headphones give Apple's number from the list of USB.
        let s = parse(r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&000205AC_PID&200E\7&1&0&0011AABBCCDD_C00000000");
        assert_eq!(s, Some(Node::Service { address: 0x0011_AABB_CCDD, service: STEREO, vendor: 0x4C, product: 0x200E }));
        // No vendor at all, and names of other kinds.
        let s = parse(r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_LOCALMFG&000A\7&1&0&0011AABBCCDD_C00000000");
        assert_eq!(s, Some(Node::Service { address: 0x0011_AABB_CCDD, service: STEREO, vendor: 0, product: 0 }));
        for bad in [r"BTHENUM\MS_BTHBRB\6&1&0&1", r"BTHENUM\DEV_12", r"USB\VID_1", r"BTHENUM\{xyz}_VID&1\2", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
