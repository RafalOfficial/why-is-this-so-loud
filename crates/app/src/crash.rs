//! When the program really crashes, one line in the log says where. No memory, no names, nothing is sent.
//! Windows' own crash window stays away, and the keeper starts us again at once.
use std::{
    ffi::c_void,
    io::Write,
    sync::OnceLock,
};
use windows::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    },
    core::PCWSTR,
};

#[repr(C)]
struct Record {
    code: u32,
    flags: u32,
    next: *const Record,
    address: *const c_void,
}
#[repr(C)]
struct Pointers {
    record: *const Record,
    context: *const c_void,
}
type Filter = Option<unsafe extern "system" fn(*const Pointers) -> i32>;
windows_core::link!("kernel32.dll" "system" fn SetUnhandledExceptionFilter(f: Filter) -> *const c_void);

/// Made while everything is fine: in a crash nothing can be trusted to work, least of all getting new memory.
static LOG: OnceLock<Vec<u16>> = OnceLock::new();

pub fn watch() {
    let _ = LOG.set(base::win::wide(&base::paths::log().display().to_string()));
    unsafe {
        SetUnhandledExceptionFilter(Some(last_words));
    }
}

unsafe extern "system" fn last_words(p: *const Pointers) -> i32 {
    let (code, at) = match p.as_ref().and_then(|p| p.record.as_ref()) {
        Some(r) => (r.code, r.address as usize),
        None => (0, 0),
    };
    let base = GetModuleHandleW(None).map(|m| m.0 as usize).unwrap_or(0);
    let t = windows::Win32::System::SystemInformation::GetLocalTime();
    let mut b = [0u8; 200];
    let mut c = std::io::Cursor::new(&mut b[..]);
    let _ = writeln!(c, "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.000 app: crashed with {code:#x} at +{:#x}, thread {}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, at.wrapping_sub(base), GetCurrentThreadId());
    let n = c.position() as usize;
    if let Some(l) = LOG.get() {
        if let Ok(f) = CreateFileW(PCWSTR(l.as_ptr()), FILE_APPEND_DATA.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, None) {
            let _ = WriteFile(f, Some(&b[..n]), None, None);
            let _ = CloseHandle(f);
        }
    }
    // End now, with the fault as the code. The keeper reads it.
    1
}
