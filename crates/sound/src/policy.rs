#![allow(non_snake_case)] // the names are Windows' own
//! The two calls Windows doesn't document: which output and microphone are the default, and which output one program uses.
//! Everything else in this crate goes through here when it wants to change one of them.
use std::{ffi::c_void, path::Path};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{EDataFlow, ERole, WAVEFORMATEX, eCapture, eConsole, eMultimedia, eRender},
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, StructuredStorage::PROPVARIANT},
            Registry::*,
            WinRT::RoGetActivationFactory,
        },
    },
    core::*,
};

const POLICY_CONFIG: GUID = GUID::from_u128(0x870AF99C_171D_4F9E_AF0D_E63DF40C2BC9);

/// Twelve methods in this order. A list with eleven is also around and calls the wrong one.
#[windows_core::interface("F8679F50-850A-41CF-9C72-430F290290C8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut WAVEFORMATEX) -> HRESULT;
    unsafe fn GetDeviceFormat(&self, id: PCWSTR, default: BOOL, format: *mut *mut WAVEFORMATEX) -> HRESULT;
    unsafe fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    unsafe fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *mut WAVEFORMATEX, mix: *mut WAVEFORMATEX) -> HRESULT;
    unsafe fn GetProcessingPeriod(&self, id: PCWSTR, default: BOOL, usual: *mut i64, least: *mut i64) -> HRESULT;
    unsafe fn SetProcessingPeriod(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
    unsafe fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    unsafe fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    unsafe fn GetPropertyValue(&self, id: PCWSTR, effects: BOOL, key: *const PROPERTYKEY, value: *mut PROPVARIANT) -> HRESULT;
    unsafe fn SetPropertyValue(&self, id: PCWSTR, effects: BOOL, key: *const PROPERTYKEY, value: *mut PROPVARIANT) -> HRESULT;
    unsafe fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    unsafe fn SetEndpointVisibility(&self, id: PCWSTR, visible: BOOL) -> HRESULT;
}

/// Reads one property of an output through the undocumented interface. If the answer is right, the order of its methods is as we
/// think up to the ninth, and the one that sets the default is two further on. Changes nothing.
pub fn reads_through(id: &str, key: &PROPERTYKEY) -> Result<String> {
    unsafe {
        let p: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        let (id, mut v) = (HSTRING::from(id), PROPVARIANT::default());
        p.GetPropertyValue(PCWSTR(id.as_ptr()), false.into(), key, &mut v).ok()?;
        Ok(v.to_string())
    }
}

/// Makes an output or a microphone the default for one role. `Ok` means Windows took it.
pub fn set_default(id: &str, role: ERole) -> Result<()> {
    unsafe {
        let p: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        p.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok()
    }
}

/// One output or microphone for one program. The three of `IInspectable` and nineteen others come before the ones we need, so they
/// are only placeholders.
macro_rules! per_program {
    ($name:ident, $id:literal) => {
        #[windows_core::interface($id)]
        unsafe trait $name: IUnknown {
            unsafe fn iids(&self) -> HRESULT;
            unsafe fn class_name(&self) -> HRESULT;
            unsafe fn trust(&self) -> HRESULT;
            unsafe fn add_ctx_volume_change(&self) -> HRESULT;
            unsafe fn remove_ctx_volume_change(&self) -> HRESULT;
            unsafe fn add_ringer_changed(&self) -> HRESULT;
            unsafe fn remove_ringer_changed(&self) -> HRESULT;
            unsafe fn set_group_gain(&self) -> HRESULT;
            unsafe fn get_group_gain(&self) -> HRESULT;
            unsafe fn active_group(&self) -> HRESULT;
            unsafe fn groups(&self) -> HRESULT;
            unsafe fn current_context(&self) -> HRESULT;
            unsafe fn set_group_mute(&self) -> HRESULT;
            unsafe fn get_group_mute(&self) -> HRESULT;
            unsafe fn set_ringer(&self) -> HRESULT;
            unsafe fn get_ringer(&self) -> HRESULT;
            unsafe fn set_chat(&self) -> HRESULT;
            unsafe fn reset_chat(&self) -> HRESULT;
            unsafe fn get_chat(&self) -> HRESULT;
            unsafe fn current_chats(&self) -> HRESULT;
            unsafe fn add_chat_changed(&self) -> HRESULT;
            unsafe fn remove_chat_changed(&self) -> HRESULT;
            unsafe fn set_program_endpoint(&self, pid: u32, flow: EDataFlow, role: ERole, id: *mut c_void) -> HRESULT;
            unsafe fn get_program_endpoint(&self, pid: u32, flow: EDataFlow, role: ERole, id: *mut *mut c_void) -> HRESULT;
            unsafe fn clear_all(&self) -> HRESULT;
        }
    };
}
per_program!(ProgramNew, "ab3d4648-e242-459f-b02f-541c70306324");
per_program!(ProgramOld, "2a59116d-6c4f-45e0-a74f-707e3fef9258");

/// Windows 10 21H2 and later, or before.
enum PerProgram {
    New(ProgramNew),
    Old(ProgramOld),
}
impl PerProgram {
    fn get() -> Result<PerProgram> {
        let class = h!("Windows.Media.Internal.AudioPolicyConfig");
        unsafe {
            match RoGetActivationFactory::<ProgramNew>(class) {
                Ok(f) => Ok(PerProgram::New(f)),
                Err(_) => RoGetActivationFactory::<ProgramOld>(class).map(PerProgram::Old),
            }
        }
    }
}

/// Windows wants the long form of an id here: `\\?\SWD#MMDEVAPI#{0.0.0.00000000}.{…}#{…}`.
fn long_id(id: &str, flow: EDataFlow) -> String {
    let class = if flow == eCapture { "{2eef81be-33fa-4800-9670-1cd474972c3f}" } else { "{e6327cad-dcec-4949-ae8a-991e976a79d2}" };
    format!(r"\\?\SWD#MMDEVAPI#{id}#{class}")
}
/// And back.
fn short_id(long: &str) -> Option<String> {
    let s = long.get(..17).filter(|p| p.eq_ignore_ascii_case(r"\\?\SWD#MMDEVAPI#")).map(|_| &long[17..]).unwrap_or(long);
    let s = s.rsplit_once('#').map(|p| p.0).unwrap_or(s);
    (!s.is_empty()).then(|| s.to_string())
}

/// Gives a running program its own output (5.11), or with `None` lets it follow Windows again. Windows remembers it for the exe, also
/// for its next start.
pub fn set_program_output(pid: u32, id: Option<&str>) -> Result<()> {
    let p = PerProgram::get()?;
    let long = id.map(|i| HSTRING::from(long_id(i, eRender)));
    let raw: *mut c_void = long.as_ref().map(|h| unsafe { std::mem::transmute_copy(h) }).unwrap_or(std::ptr::null_mut());
    for role in [eMultimedia, eConsole] {
        unsafe {
            match &p {
                PerProgram::New(f) => f.set_program_endpoint(pid, eRender, role, raw),
                PerProgram::Old(f) => f.set_program_endpoint(pid, eRender, role, raw),
            }
            .ok()?
        }
    }
    Ok(())
}

/// The output that a running program was given. `None` = it follows Windows.
pub fn program_output(pid: u32) -> Result<Option<String>> {
    let p = PerProgram::get()?;
    let mut raw: *mut c_void = std::ptr::null_mut();
    unsafe {
        match &p {
            PerProgram::New(f) => f.get_program_endpoint(pid, eRender, eMultimedia, &mut raw),
            PerProgram::Old(f) => f.get_program_endpoint(pid, eRender, eMultimedia, &mut raw),
        }
        .ok()?;
        let h: HSTRING = std::mem::transmute(raw);
        Ok(short_id(&h.to_string_lossy()))
    }
}

/// Windows' own list of these programs, one key for each exe. The value without a name is the path of the exe, `001_000` is the output for
/// role 1 in direction 0, and `001_000_p` belongs to it. Its sound service writes every change down at once. Whether it notices when
/// somebody else changes the list, or only reads it at its next start, isn't known. So this list is only for removal, and everything else
/// goes through a running program.
const LIST: &str = r"Software\Microsoft\Multimedia\Audio\DefaultEndpoint";

fn listed(key: &HSTRING, name: &str) -> Option<String> {
    let (mut b, mut n) = ([0u16; 1024], 2048u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}

/// For programs that are closed when we are removed: takes this output away from every exe in the list for which `is_it` says yes, which
/// counts from the next start of Windows on at the latest. An exe with another output has got that one in Windows' own mixer, and keeps
/// it. Says how many it were.
pub fn forget_output(id: &str, is_it: impl Fn(&Path) -> bool) -> usize {
    forget_in(LIST, id, is_it)
}
fn forget_in(place: &str, id: &str, is_it: impl Fn(&Path) -> bool) -> usize {
    let mut names = vec![];
    unsafe {
        let mut list = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(place), None, KEY_READ, &mut list).is_err() {
            return 0;
        }
        for i in 0.. {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(list, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            names.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(list);
    }
    let taken = |name: &String| {
        let key = HSTRING::from(format!(r"{place}\{name}"));
        // The two roles that `set_program_output` sets.
        let ours: Vec<String> = [eMultimedia, eConsole].iter().map(|r| format!("{:03}_{:03}", r.0, eRender.0)).filter(|v| listed(&key, v).and_then(|l| short_id(&l)).is_some_and(|o| o.eq_ignore_ascii_case(id))).collect();
        if ours.is_empty() || !listed(&key, "").is_some_and(|exe| is_it(Path::new(&exe))) {
            return false;
        }
        ours.iter().filter(|v| unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(format!("{v}_p")));
            RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(v.as_str())).is_ok()
        }).count() > 0
    };
    names.iter().filter(|n| taken(n)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_go_there_and_back() {
        let id = "{0.0.0.00000000}.{7d8ad4ee-1111-2222-3333-444455556666}";
        let long = long_id(id, eRender);
        assert_eq!(long, format!(r"\\?\SWD#MMDEVAPI#{id}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}"));
        assert_eq!(short_id(&long).as_deref(), Some(id));
        assert_eq!(short_id(&long.to_lowercase()).as_deref(), Some(id));
        assert_eq!(short_id(""), None);
        assert!(long_id(id, eCapture).ends_with("#{2eef81be-33fa-4800-9670-1cd474972c3f}"));
    }
    /// With a list of our own, which is gone afterwards.
    #[test]
    fn only_our_outputs_are_taken_out_of_the_list() {
        let place = format!(r"Software\Why-Is-This-So-Loud test {}", std::process::id());
        let set = |key: &str, name: &str, text: &str| unsafe {
            let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{place}\{key}")), &HSTRING::from(name), REG_SZ.0, Some(w.as_ptr() as *const _), w.len() as u32 * 2).ok().unwrap();
        };
        let (ours, theirs) = ("{0.0.0.00000000}.{aaaaaaaa-0000-0000-0000-000000000000}", "{0.0.0.00000000}.{bbbbbbbb-0000-0000-0000-000000000000}");
        let all = ["", "000_000", "000_000_p", "001_000", "001_000_p", "002_000", "001_001"];
        for (key, exe, output) in [("1_0", "discord.exe", ours), ("2_0", "discord.exe", theirs), ("3_0", "spotify.exe", ours)] {
            set(key, "", &format!(r"\Device\HarddiskVolume3\{key}\{exe}"));
            for v in &all[1..] {
                set(key, v, &if v.ends_with('p') { "{x}".into() } else { long_id(output, eRender).to_uppercase() });
            }
        }
        let left = |key: &str| all.iter().filter(|v| listed(&HSTRING::from(format!(r"{place}\{key}")), v).is_some()).copied().collect::<Vec<_>>();
        let taken = forget_in(&place, ours, |exe| exe.ends_with("discord.exe"));
        let again = forget_in(&place, ours, |exe| exe.ends_with("discord.exe"));
        let kept = [left("1_0"), left("2_0"), left("3_0")];
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&place)) }.ok().unwrap();
        assert_eq!((taken, again), (1, 0));
        // The one for calls and the microphone aren't from us.
        assert_eq!(kept, [vec!["", "002_000", "001_001"], all.to_vec(), all.to_vec()]);
        assert_eq!(forget_in(&place, ours, |_| true), 0, "no list at all");
    }
}
