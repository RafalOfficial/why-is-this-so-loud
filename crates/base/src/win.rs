//! Small Windows helpers that more than one part needs.
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{Com::*, SystemInformation::*, Threading::*},
    },
    core::*,
};

/// Every thread that uses Windows' sound or Bluetooth calls does this first.
pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Reads a text that Windows allocated with `CoTaskMemAlloc`, and frees it.
///
/// # Safety
/// `p` must be null or come from a call that says "free it with CoTaskMemFree".
pub unsafe fn taken(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// The build number, for example 26220. The usual call lies to programs without a manifest, this one doesn't.
pub fn build() -> u32 {
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn RtlGetVersion(v: *mut OSVERSIONINFOW) -> i32;
    }
    static B: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *B.get_or_init(|| {
        let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
        unsafe { RtlGetVersion(&mut v) };
        v.dwBuildNumber
    })
}

/// Local time as `2026-12-29 04:55:01.123`.
pub fn clock_text() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}
/// Minutes since midnight, local time.
pub fn minute_of_day() -> u32 {
    let t = unsafe { GetLocalTime() };
    t.wHour as u32 * 60 + t.wMinute as u32
}

/// A handle that closes itself.
pub struct Own(pub HANDLE);
impl Drop for Own {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}
unsafe impl Send for Own {}
unsafe impl Sync for Own {}

/// Where a running program's exe is. Asks for nothing but the name (`PROCESS_QUERY_LIMITED_INFORMATION`), also for games.
pub fn exe_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = Own(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
    }
}

/// What the maker calls the program ("Firefox") and who the maker is ("Mozilla Corporation"), from the version details of its exe.
/// The name falls back to the file name, the maker to an empty text.
pub fn program_details(exe: &Path) -> (String, String) {
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut said = [const { String::new() }; 3];
    unsafe {
        let p = HSTRING::from(exe);
        let n = GetFileVersionInfoSizeW(&p, None);
        let mut b = vec![0u8; n as usize];
        if n > 0 && GetFileVersionInfoW(&p, None, n, b.as_mut_ptr() as *mut _).is_ok() {
            let (mut q, mut l) = (std::ptr::null_mut(), 0u32);
            if VerQueryValueW(b.as_ptr() as *const _, w!("\\VarFileInfo\\Translation"), &mut q, &mut l).as_bool() && l >= 4 {
                let t = [*(q as *const u16), *(q as *const u16).add(1)];
                for (field, to) in ["FileDescription", "ProductName", "CompanyName"].iter().zip(&mut said) {
                    let k = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\{field}", t[0], t[1]));
                    if VerQueryValueW(b.as_ptr() as *const _, &k, &mut q, &mut l).as_bool() && l > 1 {
                        *to = String::from_utf16_lossy(std::slice::from_raw_parts(q as *const u16, l as usize)).trim_matches(['\0', ' ']).to_string();
                    }
                }
            }
        }
    }
    let [about, product, maker] = said;
    // Some makers write a whole sentence, or the file name, where the name should be.
    let good = |s: &String| !s.is_empty() && s.chars().count() <= 40 && !s.to_lowercase().ends_with(".exe");
    let name = if good(&about) {
        about
    } else if good(&product) {
        product
    } else {
        let mut c = stem.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or(stem)
    };
    (name, maker)
}

/// Wakes up on time without asking the whole PC for a faster clock.
pub struct Tick(HANDLE);
unsafe impl Send for Tick {}
impl Tick {
    pub fn new() -> Tick {
        unsafe {
            let h = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
                .or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0))
                .expect("Windows gives us no timer");
            Tick(h)
        }
    }
    /// Arms the timer. Wait for [`Tick::handle`], alone or together with others.
    pub fn arm(&self, after: std::time::Duration) {
        let due = -((after.as_nanos() / 100).max(1) as i64);
        unsafe {
            let _ = SetWaitableTimer(self.0, &due, 0, None, None, false);
        }
    }
    pub fn handle(&self) -> HANDLE {
        self.0
    }
    pub fn sleep(&self, d: std::time::Duration) {
        self.arm(d);
        unsafe {
            WaitForSingleObject(self.0, INFINITE);
        }
    }
}
impl Default for Tick {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for Tick {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_this_windows_and_its_programs() {
        assert!(build() >= 10240);
        let explorer = Path::new(&std::env::var("WINDIR").unwrap()).join("explorer.exe");
        let (name, maker) = program_details(&explorer);
        assert!(!name.is_empty() && maker.contains("Microsoft"), "{name} {maker}");
        assert_eq!(program_details(Path::new("c:\\not there\\my game.exe")), ("My game".into(), String::new()));
        assert!(exe_of(std::process::id()).unwrap().exists());
        // The best of some, because a full PC wakes nobody up in time.
        let short = (0..20).map(|_| {
            let t = std::time::Instant::now();
            Tick::new().sleep(std::time::Duration::from_millis(3));
            t.elapsed().as_millis()
        });
        assert!(short.min().unwrap() < 200);
    }
}
