//! Which program is behind the id a player has in Windows' media controls. Firefox, for example, calls itself 308046B0AF4A39CB.
use base::win::{Own, exe_of, program_details, taken};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        System::{Diagnostics::ToolHelp::*, Threading::*},
        UI::Shell::*,
    },
    core::*,
};

#[derive(Clone, Debug, PartialEq)]
pub struct About {
    pub name: String,
    /// The file name of its exe, `firefox.exe`.
    pub file: Option<String>,
}

const LINK_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };

/// Asks the start menu and the running programs. Takes some milliseconds, so not on a thread that somebody waits for.
pub fn about(app: &str) -> About {
    let (mut name, mut exe) = from_start_menu(app);
    let file = app.rsplit(['\\', '/']).next().unwrap_or(app);
    if exe.is_none() {
        exe = running(app, file);
    }
    if name.is_empty()
        && let Some(e) = &exe
    {
        name = program_details(e).0;
    }
    if name.is_empty() {
        name = tidy(app);
    }
    About { name, file: exe.as_deref().and_then(Path::file_name).map(|f| f.to_string_lossy().to_string()).or(is_exe(file).then(|| file.to_string())) }
}

fn is_exe(f: &str) -> bool {
    f.to_lowercase().ends_with(".exe")
}

/// The entry in the start menu with this id: its name, and the program it starts.
fn from_start_menu(app: &str) -> (String, Option<PathBuf>) {
    unsafe {
        let Ok(i) = SHCreateItemInKnownFolder::<_, IShellItem2>(&FOLDERID_AppsFolder, KF_FLAG_DONT_VERIFY, &HSTRING::from(app)) else { return Default::default() };
        let name = i.GetDisplayName(SIGDN_NORMALDISPLAY).map(|s| taken(s)).unwrap_or_default();
        let exe = i.GetString(&LINK_TARGET).map(|s| taken(s)).ok().filter(|s| is_exe(s)).map(PathBuf::from);
        (if name == app { String::new() } else { name }, exe)
    }
}

/// A running program with this file name, or one from the Store with this id.
fn running(app: &str, file: &str) -> Option<PathBuf> {
    let store = app.contains('!');
    if !store && !is_exe(file) {
        return None;
    }
    unsafe {
        let all = Own(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all.0, &mut p).is_ok();
        while more {
            let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            let fits = if store { store_id(p.th32ProcessID).is_some_and(|i| i.eq_ignore_ascii_case(app)) } else { String::from_utf16_lossy(&p.szExeFile[..n]).eq_ignore_ascii_case(file) };
            if fits && let Some(e) = exe_of(p.th32ProcessID) {
                return Some(e);
            }
            more = Process32NextW(all.0, &mut p).is_ok();
        }
    }
    None
}
fn store_id(pid: u32) -> Option<String> {
    windows_core::link!("kernel32.dll" "system" fn GetApplicationUserModelId(process: HANDLE, len: *mut u32, id: PWSTR) -> u32);
    unsafe {
        let h = Own(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let (mut b, mut n) = ([0u16; 256], 256u32);
        (GetApplicationUserModelId(h.0, &mut n, PWSTR(b.as_mut_ptr())) == 0).then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]))
    }
}

/// Something readable out of the id alone.
fn tidy(app: &str) -> String {
    let file = app.rsplit(['\\', '/']).next().unwrap_or(app);
    let base = file.split('!').next().unwrap_or(file).split('_').next().unwrap_or(file);
    let base = if is_exe(base) { &base[..base.len() - 4] } else { base.rsplit('.').next().unwrap_or(base) };
    let mut c = base.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readable_without_help() {
        assert_eq!(tidy("Spotify.exe"), "Spotify");
        assert_eq!(tidy("{6D809377-6AF0-444B-8957-A3773F02200E}\\VideoLAN\\VLC\\vlc.exe"), "Vlc");
        assert_eq!(tidy("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "SpotifyMusic");
        assert_eq!(tidy(""), "");
    }
    #[test]
    fn finds_a_running_program_by_its_file_name() {
        base::win::com();
        let me = std::env::current_exe().unwrap();
        let file = me.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(about(&file).file.as_deref(), Some(file.as_str()));
        assert_eq!(about("not-there-at-all"), About { name: "Not-there-at-all".into(), file: None });
    }
}
