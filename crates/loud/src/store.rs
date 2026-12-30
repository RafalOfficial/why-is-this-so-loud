//! Windows' own memory of the sliders in its volume mixer: one entry per output, exe path and session number, in the registry
//! of the person. It is the only way to reach the slider of a program that isn't running. Only `keep` writes here.
use std::time::{Duration, SystemTime};
use windows::{
    Win32::{
        Foundation::*,
        System::Registry::*,
    },
    core::*,
};

const PLACE: PCWSTR = w!(r"Software\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore");
const VALUES: PCWSTR = w!("{219ED5A0-9CBF-4F3A-B927-37C9E5C5F14F}");

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Name of the key: a number Windows makes from `id`.
    pub key: String,
    /// `output|\Device\HarddiskVolume3\…\name.exe%b{session number}`. The same text as `IAudioSessionControl2::GetSessionIdentifier`.
    pub id: String,
    /// `None` = never stored, which means 100 % and not muted.
    pub volume: Option<f32>,
    pub mute: Option<bool>,
    pub written: SystemTime,
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
fn open(parent: HKEY, name: PCWSTR, rights: REG_SAM_FLAGS) -> Option<Key> {
    let mut k = HKEY::default();
    unsafe { RegOpenKeyExW(parent, name, None, rights, &mut k) }.ok().ok()?;
    Some(Key(k))
}
fn bytes(k: &Key, name: PCWSTR) -> Option<Vec<u8>> {
    let mut b = [0u8; 2048];
    let mut n = b.len() as u32;
    unsafe { RegQueryValueExW(k.0, name, None, None, Some(b.as_mut_ptr()), Some(&mut n)) }.ok().ok()?;
    Some(b[..n as usize].to_vec())
}
fn text(k: &Key, name: PCWSTR) -> Option<String> {
    let b = bytes(k, name)?;
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&w))
}
fn when(t: FILETIME) -> SystemTime {
    let n = (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    SystemTime::UNIX_EPOCH + Duration::from_nanos(n.saturating_sub(116_444_736_000_000_000) * 100)
}
fn load(place: &Key, key: &str) -> Option<Entry> {
    let k = open(place.0, PCWSTR(HSTRING::from(key).as_ptr()), KEY_READ)?;
    let id = text(&k, PCWSTR::null())?;
    let mut e = Entry { key: key.into(), id, volume: None, mute: None, written: SystemTime::UNIX_EPOCH };
    if let Some(v) = open(k.0, VALUES, KEY_READ) {
        // Each value is a small Windows variant: its kind in the first two bytes, the content from byte 8.
        e.volume = bytes(&v, w!("3")).filter(|b| b.len() >= 12 && b[0] == 4 && b[1] == 0).map(|b| f32::from_le_bytes([b[8], b[9], b[10], b[11]])).filter(|v| (0.0..=1.0).contains(v));
        e.mute = bytes(&v, w!("5")).filter(|b| b.len() >= 10 && b[0] == 11).map(|b| b[8] != 0 || b[9] != 0);
        let mut t = FILETIME::default();
        if unsafe { RegQueryInfoKeyW(v.0, None, None, None, None, None, None, None, None, None, None, Some(&mut t)) }.is_ok() {
            e.written = when(t);
        }
    }
    Some(e)
}

/// All entries. With thousands of them this costs about a tenth of a second of processor time, so not often.
pub fn all() -> Vec<Entry> {
    let Some(place) = open(HKEY_CURRENT_USER, PLACE, KEY_READ) else { return vec![] };
    let mut out = vec![];
    for i in 0.. {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if unsafe { RegEnumKeyExW(place.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() {
            break;
        }
        out.extend(load(&place, &String::from_utf16_lossy(&b[..n as usize])));
    }
    out
}
/// Entries that were made or got their first slider since then. Asks only for the dates, so it's ten times cheaper than [`all`].
pub fn since(t: SystemTime) -> Vec<Entry> {
    let Some(place) = open(HKEY_CURRENT_USER, PLACE, KEY_READ) else { return vec![] };
    let mut out = vec![];
    for i in 0.. {
        let (mut b, mut n, mut at) = ([0u16; 256], 256u32, FILETIME::default());
        if unsafe { RegEnumKeyExW(place.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, Some(&mut at)) }.is_err() {
            break;
        }
        if when(at) >= t {
            out.extend(load(&place, &String::from_utf16_lossy(&b[..n as usize])));
        }
    }
    out
}
/// The programs Windows itself takes for games, as exe paths in small letters.
pub fn games() -> Vec<String> {
    let Some(place) = open(HKEY_CURRENT_USER, w!(r"System\GameConfigStore\Children"), KEY_READ) else { return vec![] };
    let mut out = vec![];
    for i in 0.. {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if unsafe { RegEnumKeyExW(place.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() {
            break;
        }
        if let Some(p) = open(place.0, PCWSTR(b.as_ptr()), KEY_READ).and_then(|k| text(&k, w!("MatchedExeFullPath"))) {
            out.push(p.to_lowercase());
        }
    }
    out
}
/// Is Windows' own "Loudness Equalization" switched on for this output? It lifts everything we turn down.
pub fn equalizer(output: &str) -> bool {
    let Some(i) = output.rfind('{') else { return false };
    let place = HSTRING::from(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\{}\FxProperties", &output[i..]));
    let on = |b: Vec<u8>| b.len() >= 10 && b[0] == 11 && b[8] != 0;
    open(HKEY_LOCAL_MACHINE, PCWSTR(place.as_ptr()), KEY_READ).and_then(|k| bytes(&k, w!("{fc52a749-4be9-4510-896e-966ba6525980},3"))).is_some_and(on)
}
/// One entry again.
pub fn read(key: &str) -> Option<Entry> {
    load(&open(HKEY_CURRENT_USER, PLACE, KEY_READ)?, key)
}
/// Changes a slider that is already stored. Only for programs that aren't running: Windows overwrites it otherwise.
pub fn write(key: &str, volume: f32, mute: bool) -> bool {
    let Some(place) = open(HKEY_CURRENT_USER, PLACE, KEY_READ) else { return false };
    let Some(k) = open(place.0, PCWSTR(HSTRING::from(key).as_ptr()), KEY_READ) else { return false };
    let Some(v) = open(k.0, VALUES, KEY_READ | KEY_SET_VALUE) else { return false };
    let mut b = [0u8; 24];
    b[0] = 4;
    b[8..12].copy_from_slice(&volume.clamp(0.0, 1.0).to_le_bytes());
    let mut m = [0u8; 24];
    m[0] = 11;
    if mute {
        m[8..10].copy_from_slice(&[0xFF, 0xFF]);
    }
    unsafe { RegSetValueExW(v.0, w!("3"), None, REG_BINARY, Some(&b)).is_ok() && RegSetValueExW(v.0, w!("5"), None, REG_BINARY, Some(&m)).is_ok() }
}
