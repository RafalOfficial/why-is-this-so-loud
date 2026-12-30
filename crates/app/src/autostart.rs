//! Start with Windows: one entry under the person's own `Run` key. Whoever switched it off in the Task Manager stays the boss:
//! Windows keeps that in a second place, and an entry alone would then claim something that isn't true.
use crate::os;
use std::{
    io::Result,
    path::{Path, PathBuf},
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Quietly: only the icon, no window.
pub const QUIET: &str = "--quiet";

pub enum Entry {
    Registry { run: String, approved: String },
    /// A test copy must never write the real entry.
    File(PathBuf),
}
impl Entry {
    pub fn ours() -> Entry {
        // Neither a test copy nor a unit test may ever reach the real entry, whatever it does.
        if base::lab::lab().on() || cfg!(test) { Entry::File(base::paths::data().join("run-entry.txt")) } else { Entry::Registry { run: RUN.into(), approved: APPROVED.into() } }
    }
    fn command(&self) -> Option<String> {
        match self {
            Entry::Registry { run, .. } => os::reg_text(run, base::FOLDER),
            Entry::File(p) => std::fs::read_to_string(p).ok(),
        }
    }
    /// Switched off in the Task Manager or in Windows' settings.
    pub fn switched_off(&self) -> bool {
        match self {
            Entry::Registry { approved, .. } => os::reg_bytes(approved, base::FOLDER).and_then(|b| b.first().copied()).is_some_and(|b| b & 1 == 1),
            Entry::File(_) => false,
        }
    }
    /// Will Windows really start us?
    pub fn on(&self) -> bool {
        self.command().is_some_and(|c| exe_of(&c).is_file()) && !self.switched_off()
    }
    /// Only ever called because the person wants it.
    pub fn set(&self, on: bool, exe: &Path) -> Result<()> {
        let command = format!("\"{}\" {QUIET}", exe.display());
        match self {
            Entry::Registry { run, approved } => {
                if on {
                    os::reg_set_text(run, base::FOLDER, &command)?;
                } else {
                    os::reg_remove(run, base::FOLDER)?;
                }
                // Without this second entry Windows takes it as switched on.
                os::reg_remove(approved, base::FOLDER)
            }
            Entry::File(p) if on => std::fs::write(p, command),
            Entry::File(p) => std::fs::remove_file(p).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
        }
    }
    /// The program was moved to another folder since: the entry follows it. One that still works is left alone, unless we are the
    /// installed copy and it points to one that was only tried out before.
    pub fn repair(&self, exe: &Path) {
        let installed = |p: &Path| p.with_file_name("uninstall.exe").is_file();
        let wrong = |old: &Path| !old.is_file() || installed(exe) && !installed(old);
        if self.command().is_some_and(|c| wrong(&exe_of(&c))) && !self.switched_off() {
            base::say!("app", "the start entry pointed to an old place: {:?}", self.set(true, exe).is_ok());
        }
    }
}
fn exe_of(command: &str) -> PathBuf {
    let c = command.trim();
    match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest).into(),
        None => c.split(" --").next().unwrap_or(c).trim().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{Win32::System::Registry::*, core::HSTRING};

    /// Works on a key of its own. The real one is never opened here.
    #[test]
    fn the_task_manager_has_the_last_word() {
        let key = format!(r"Software\Why Is This So Loud Test\start-{}", std::process::id());
        let e = Entry::Registry { run: format!(r"{key}\Run"), approved: format!(r"{key}\Approved") };
        let exe = os::me();
        assert!(!e.on());
        e.set(true, &exe).unwrap();
        assert!(e.on() && e.command().unwrap().ends_with("\" --quiet"));
        let say = |b: u8| unsafe {
            let v = [b, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
            RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{key}\Approved")), &HSTRING::from(base::FOLDER), REG_BINARY.0, Some(v.as_ptr().cast()), 12).ok().unwrap()
        };
        say(3);
        assert!(e.switched_off() && !e.on());
        say(2);
        assert!(e.on());
        // The person wants it again, in our own window.
        say(3);
        e.set(true, &exe).unwrap();
        assert!(e.on());
        // Moved away: the entry follows, but only when the old place is empty.
        e.set(true, Path::new(r"C:\not there\a.exe")).unwrap();
        assert!(!e.on());
        e.repair(&exe);
        assert!(e.on());
        e.set(false, &exe).unwrap();
        e.set(false, &exe).unwrap();
        assert!(!e.on() && e.command().is_none());
        e.repair(&exe);
        assert!(!e.on(), "nobody asked for it");
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&key));
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, windows::core::w!(r"Software\Why Is This So Loud Test"));
        }
    }
    #[test]
    fn no_test_ever_gets_the_real_entry() {
        assert!(matches!(Entry::ours(), Entry::File(_)));
    }
    #[test]
    fn the_program_in_a_command() {
        assert_eq!(exe_of(r#""C:\a b\c.exe" --quiet"#), Path::new(r"C:\a b\c.exe"));
        assert_eq!(exe_of(r"C:\a b\c.exe --quiet"), Path::new(r"C:\a b\c.exe"));
    }
}
