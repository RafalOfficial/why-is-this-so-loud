//! Windows calls that more than one file here needs. Each of them can fail at any time, and then says so instead of crashing.
use base::win::{Own, wide};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertSidToStringSidW, *},
        System::{ProcessStatus::*, Registry::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

pub fn me() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// A short, stable number for a text, for names of locks and pipes.
pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// What tells this copy from others: nothing for the real one, the folder for one with the test switch.
pub fn copy_name() -> String {
    match &base::lab::lab().dir {
        None => String::new(),
        Some(d) => format!("-{:016x}", hash(&std::fs::canonicalize(d).unwrap_or(d.clone()).to_string_lossy().to_lowercase())),
    }
}

/// The person's security id as text, `S-1-5-21-…`.
pub fn person() -> Option<String> {
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        let t = Own(t);
        let mut b = [0u64; 32];
        let mut n = 0;
        GetTokenInformation(t.0, TokenUser, Some(b.as_mut_ptr().cast()), size_of_val(&b) as u32, &mut n).ok()?;
        sid((*(b.as_ptr() as *const TOKEN_USER)).User.Sid)
    }
}
/// A security id as text.
pub unsafe fn sid(s: PSID) -> Option<String> {
    let mut p = PWSTR::null();
    ConvertSidToStringSidW(s, &mut p).ok()?;
    let text = p.to_string().ok();
    LocalFree(Some(HLOCAL(p.0.cast())));
    text
}

// ── registry, only under HKEY_CURRENT_USER ──────────────────────────────────────────────────────────────────────────────────

fn read(key: &str, name: &str, kinds: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (k, v) = (HSTRING::from(key), HSTRING::from(name));
    unsafe {
        let mut n = 0u32;
        RegGetValueW(HKEY_CURRENT_USER, &k, &v, kinds, None, None, Some(&mut n)).ok().ok()?;
        let mut b = vec![0u8; n as usize + 2];
        n = b.len() as u32;
        RegGetValueW(HKEY_CURRENT_USER, &k, &v, kinds, None, Some(b.as_mut_ptr().cast()), Some(&mut n)).ok().ok()?;
        b.truncate(n as usize);
        Some(b)
    }
}
pub fn reg_text(key: &str, name: &str) -> Option<String> {
    let b = read(key, name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND)?;
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(String::from_utf16_lossy(&w).trim_end_matches('\0').to_string())
}
pub fn reg_number(key: &str, name: &str) -> Option<u32> {
    read(key, name, RRF_RT_REG_DWORD).and_then(|b| b.get(..4)?.try_into().ok()).map(u32::from_le_bytes)
}
pub fn reg_bytes(key: &str, name: &str) -> Option<Vec<u8>> {
    read(key, name, RRF_RT_REG_BINARY)
}
pub fn reg_set_text(key: &str, name: &str, text: &str) -> std::io::Result<()> {
    let t = wide(text);
    let e = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(t.as_ptr().cast()), t.len() as u32 * 2) };
    if e == ERROR_SUCCESS { Ok(()) } else { Err(std::io::Error::from_raw_os_error(e.0 as i32)) }
}
/// Also fine when there is nothing to remove.
pub fn reg_remove(key: &str, name: &str) -> std::io::Result<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        e => Err(std::io::Error::from_raw_os_error(e.0 as i32)),
    }
}

// ── how Windows looks ───────────────────────────────────────────────────────────────────────────────────────────────────────

const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
/// The taskbar is dark. Windows 10 had only a dark one at first and no value for it.
pub fn dark_taskbar() -> bool {
    reg_number(THEME, "SystemUsesLightTheme").unwrap_or(0) == 0
}

/// Windows' own windows are dark.
pub fn dark_apps() -> bool {
    reg_number(THEME, "AppsUseLightTheme").unwrap_or(1) == 0
}
/// Windows allows animations.
pub fn movement() -> bool {
    let mut on = windows::core::BOOL(1);
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default()) };
    ok.is_err() || on.as_bool()
}

/// Opens a page of Windows' settings, one of our web pages or our own folder. With the test switch it only says so.
pub fn open(what: &str) -> bool {
    if base::lab::lab().on() {
        base::say!("app", "would open {what}");
        return true;
    }
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL).0 as usize > 32 }
}

// ── ourselves ───────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// Processor time so far in seconds, and private memory in MB.
pub fn used() -> (f64, f32) {
    unsafe {
        let me = GetCurrentProcess();
        let (mut a, mut b, mut kernel, mut user) = Default::default();
        let _ = GetProcessTimes(me, &mut a, &mut b, &mut kernel, &mut user);
        let s = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        // Windows 10 before 22H2 doesn't know the newer size, and has no number for the private part.
        let mb = if K32GetProcessMemoryInfo(me, (&raw mut m).cast(), m.cb).as_bool() {
            m.PrivateWorkingSetSize
        } else {
            m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let _ = K32GetProcessMemoryInfo(me, (&raw mut m).cast(), m.cb);
            m.PrivateUsage
        };
        (s(kernel) + s(user), mb as f32 / 1_048_576.0)
    }
}

/// Starts a program of ours without a window of its own and without waiting for it. Returns its number.
pub fn launch(exe: &Path, args: &[String]) -> std::io::Result<u32> {
    use std::os::windows::process::CommandExt;
    let folder = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    std::process::Command::new(exe).args(args).current_dir(folder).creation_flags(CREATE_NO_WINDOW.0).spawn().map(|c| c.id())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_registry_gives_back_what_it_got() {
        // A key of our own, only for this test, and gone afterwards.
        let key = format!(r"Software\Why Is This So Loud Test\{}", std::process::id());
        assert_eq!(reg_text(&key, "a"), None);
        reg_set_text(&key, "a", "\"C:\\Ein Ordner\\ą.exe\" --quiet").unwrap();
        assert_eq!(reg_text(&key, "a").as_deref(), Some("\"C:\\Ein Ordner\\ą.exe\" --quiet"));
        reg_remove(&key, "a").unwrap();
        reg_remove(&key, "a").unwrap();
        assert_eq!(reg_text(&key, "a"), None);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&key));
            // Only goes away when no other test run is using it.
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, w!(r"Software\Why Is This So Loud Test"));
        }
    }
    /// Only a program that says so gets the person's real folder. Every test of the whole program has a folder of its own, so without
    /// this line all of them would still be green, and the real settings would end up among the temporary files.
    #[test]
    fn the_first_thing_we_say_is_who_we_are() {
        let first: Vec<&str> = include_str!("main.rs").lines().skip_while(|l| *l != "fn main() {").skip(1).take(2).map(str::trim).collect();
        assert_eq!(first, ["let began = Instant::now();", "base::paths::this_is_the_app();"]);
    }
    #[test]
    fn knows_who_and_what_we_are() {
        assert!(person().unwrap().starts_with("S-1-5-"));
        assert_ne!(hash("a"), hash("b"));
        let (seconds, mb) = used();
        assert!(seconds >= 0.0 && mb > 0.1 && mb < 2000.0, "{seconds} {mb}");
    }
}
