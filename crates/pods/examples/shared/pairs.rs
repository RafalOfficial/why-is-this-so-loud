//! For trying things out without the part `sound`: the headphones that are set up on this PC, straight from Windows' device list.
use base::sound::Headset;
use windows::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::*},
        Foundation::*,
    },
    core::*,
};

const A2DP: &str = "{0000110B-0000-1000-8000-00805F9B34FB}";
const HFP: &str = "{0000111E-0000-1000-8000-00805F9B34FB}";

fn property(node: u32, key: DEVPROPKEY) -> Option<Vec<u8>> {
    let (mut kind, mut size) = (DEVPROPTYPE(0), 1024u32);
    let mut b = vec![0u8; size as usize];
    let r = unsafe { CM_Get_DevNode_PropertyW(node, &key, &mut kind, Some(b.as_mut_ptr()), &mut size, 0) };
    (r == CR_SUCCESS).then(|| {
        b.truncate(size as usize);
        b
    })
}

fn list(filter: &HSTRING) -> Vec<String> {
    unsafe {
        let mut n = 0u32;
        if CM_Get_Device_ID_List_SizeW(&mut n, filter, CM_GETIDLIST_FILTER_ENUMERATOR) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; n as usize + 1];
        if CM_Get_Device_ID_ListW(filter, &mut b, CM_GETIDLIST_FILTER_ENUMERATOR) != CR_SUCCESS {
            return vec![];
        }
        String::from_utf16_lossy(&b).split('\0').filter(|s| !s.is_empty()).map(String::from).collect()
    }
}

pub fn headsets() -> Vec<Headset> {
    let all = list(&HSTRING::from("BTHENUM"));
    let mut out: Vec<Headset> = vec![];
    for id in &all {
        let up = id.to_uppercase();
        if !(up.contains(A2DP) || up.contains(HFP)) {
            continue;
        }
        // BTHENUM\{service}_VID&0001004C_PID&2027\8&…&A1B2C3D4E5F6_C00000000
        let hex = |after: &str, n: usize| up.split(after).nth(1).and_then(|s| s.get(..n)).and_then(|s| u64::from_str_radix(s, 16).ok());
        let Some(address) = up.rsplit('&').next().and_then(|s| s.get(..12)).and_then(|s| u64::from_str_radix(s, 16).ok()).filter(|a| *a != 0) else { continue };
        if out.iter().any(|h| h.address == address) {
            continue;
        }
        let mut h = Headset { address, vendor: hex("VID&", 8).unwrap_or(0) as u16, product: hex("PID&", 4).unwrap_or(0) as u16, ..Default::default() };
        // The headset itself is another node: BTHENUM\DEV_A1B2C3D4E5F6\…
        if let Some(dev) = all.iter().find(|d| d.to_uppercase().starts_with(&format!("BTHENUM\\DEV_{address:012X}"))) {
            let mut node = 0u32;
            if unsafe { CM_Locate_DevNodeW(&mut node, &HSTRING::from(dev.as_str()), CM_LOCATE_DEVNODE_NORMAL) } == CR_SUCCESS {
                h.connected = property(node, DEVPROPKEY { fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29), pid: 15 }).is_some_and(|b| b.first().is_some_and(|b| *b != 0));
                h.name = property(node, DEVPKEY_Device_FriendlyName).map(|b| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).trim_end_matches('\0').to_string()).unwrap_or_default();
            }
        }
        out.push(h);
    }
    out
}
