//! Bluetooth on and off (1.14), and Windows' own log about headsets that were refused.
use crate::hear::Note;
use std::{ffi::c_void, sync::mpsc::Sender};
use windows::{
    Devices::Radios::*,
    Foundation::TypedEventHandler,
    core::*,
};

/// The Bluetooth radio of this PC and its switch. Asking for it takes a moment, so not on the main thread of this crate.
pub struct Switch(Radio, i64);
impl Switch {
    /// `None` = this PC has no Bluetooth.
    pub fn find(tx: &Sender<Note>) -> Option<Switch> {
        let radios = Radio::GetRadiosAsync().and_then(|r| r.join()).ok()?;
        let r = radios.into_iter().find(|r| r.Kind() == Ok(RadioKind::Bluetooth))?;
        let tx = tx.clone();
        let token = r
            .StateChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Note::Switched);
                Ok(())
            }))
            .ok()?;
        Some(Switch(r, token))
    }
    pub fn on(&self) -> Option<bool> {
        match self.0.State().ok()? {
            RadioState::On => Some(true),
            RadioState::Off | RadioState::Disabled => Some(false),
            _ => None,
        }
    }
}
impl Drop for Switch {
    fn drop(&mut self) {
        let _ = self.0.RemoveStateChanged(self.1);
    }
}

/// Would Windows let us switch it? Asks only.
pub fn may_switch() -> Result<bool> {
    Ok(Radio::RequestAccessAsync()?.join()? == RadioAccessStatus::Allowed)
}
/// Switches Bluetooth on or off. Windows may say no, for example in flight mode.
pub fn switch(on: bool) -> Result<bool> {
    if !may_switch()? {
        return Ok(false);
    }
    let radios = Radio::GetRadiosAsync()?.join()?;
    let Some(r) = radios.into_iter().find(|r| r.Kind() == Ok(RadioKind::Bluetooth)) else { return Ok(false) };
    Ok(r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()? == RadioAccessStatus::Allowed)
}

// Windows' event log isn't switched on in this workspace's `windows` crate, so the four calls are declared here.
windows_core::link!("wevtapi.dll" "system" fn EvtQuery(session: *mut c_void, path: PCWSTR, query: PCWSTR, flags: u32) -> *mut c_void);
windows_core::link!("wevtapi.dll" "system" fn EvtNext(set: *mut c_void, size: u32, events: *mut *mut c_void, timeout: u32, flags: u32, returned: *mut u32) -> BOOL);
windows_core::link!("wevtapi.dll" "system" fn EvtRender(context: *mut c_void, event: *mut c_void, flags: u32, size: u32, buffer: *mut c_void, used: *mut u32, count: *mut u32) -> BOOL);
windows_core::link!("wevtapi.dll" "system" fn EvtClose(object: *mut c_void) -> BOOL);

/// Did this headset and the PC refuse each other within the last `ms`? Windows writes that into its system log as event 16, with the
/// address. It means that the keys from the pairing don't fit any more.
pub fn refused(address: u64, ms: u64) -> bool {
    let query = HSTRING::from(format!("*[System[Provider[@Name='BTHUSB'] and EventID=16 and TimeCreated[timediff(@SystemTime) <= {ms}]]]"));
    let mut found = false;
    unsafe {
        const NEWEST_FIRST_IN_CHANNEL: u32 = 0x201;
        let set = EvtQuery(std::ptr::null_mut(), w!("System"), PCWSTR(query.as_ptr()), NEWEST_FIRST_IN_CHANNEL);
        if set.is_null() {
            return false;
        }
        let (mut e, mut n) = (std::ptr::null_mut(), 0);
        for _ in 0..20 {
            if found || !EvtNext(set, 1, &mut e, 1_000, 0, &mut n).as_bool() || n == 0 {
                break;
            }
            let (mut b, mut used, mut count) = (vec![0u16; 4_096], 0, 0);
            const AS_XML: u32 = 1;
            if EvtRender(std::ptr::null_mut(), e, AS_XML, b.len() as u32 * 2, b.as_mut_ptr() as *mut c_void, &mut used, &mut count).as_bool() {
                found = names(&String::from_utf16_lossy(&b[..used as usize / 2]), address);
            }
            let _ = EvtClose(e);
        }
        let _ = EvtClose(set);
    }
    found
}
/// Is this address in the text, however it is written?
fn names(text: &str, address: u64) -> bool {
    let plain: String = text.chars().filter(|c| !matches!(c, ':' | '-')).collect::<String>().to_ascii_lowercase();
    plain.contains(&format!("{address:012x}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_an_address_in_windows_log() {
        for t in ["<Data>00:11:aa:bb:cc:dd</Data>", "<Data>0011AABBCCDD</Data>", "x 00-11-AA-BB-CC-DD y"] {
            assert!(names(t, 0x0011_AABB_CCDD), "{t}");
        }
        assert!(!names("<Data>00:11:aa:bb:cc:de</Data>", 0x0011_AABB_CCDD) && !names("", 0x0011_AABB_CCDD));
        // The question itself is understood by Windows, and nobody was refused in the last millisecond.
        assert!(!refused(0x0011_AABB_CCDD, 1));
    }
}
