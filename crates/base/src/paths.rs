//! Where the app keeps its few files.
use crate::lab::lab;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

static APP: AtomicBool = AtomicBool::new(false);
/// Only the app itself says this, first thing. Tests, examples and tools get a folder of their own in the temporary files, so that
/// none of them ever writes into the person's real one, also when somebody forgets the test switch.
pub fn this_is_the_app() {
    APP.store(true, Ordering::Relaxed);
}
fn of_tests() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = exe.file_stem().and_then(|n| n.to_str()).unwrap_or("unknown");
    std::env::temp_dir().join("why-is-this-so-loud-tests").join(name.rsplit_once('-').map_or(name, |n| n.0))
}

/// `%APPDATA%\Why Is This So Loud`, or the folder of the test switch. It is created when it's missing.
pub fn data() -> PathBuf {
    let real = || std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(crate::FOLDER);
    let d = lab().dir.clone().unwrap_or_else(|| if APP.load(Ordering::Relaxed) { real() } else { of_tests() });
    let _ = std::fs::create_dir_all(&d);
    d
}
/// Every switch the person has.
pub fn settings() -> PathBuf {
    data().join("settings.json")
}
/// How loud each program was before we touched it. Written before the first change, see `loud`.
pub fn originals() -> PathBuf {
    data().join("original-volumes.json")
}
/// What the volume half has learned about programs.
pub fn learned() -> PathBuf {
    data().join("learned.json")
}
/// What the AirPods half remembers: last battery of the case and so on.
pub fn seen() -> PathBuf {
    data().join("headphones.json")
}
/// Battery over time, one line per change: `unix seconds;address key;left;right;case;whole` in percent, empty = not known.
pub fn history() -> PathBuf {
    data().join("battery.csv")
}
pub fn log() -> PathBuf {
    data().join("log.txt")
}

/// Writes a file so that a crash or a power cut leaves either the old one or the new one, never half of one.
pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use windows::{Win32::Storage::FileSystem::*, core::HSTRING};
    let new = path.with_extension("new");
    let mut f = std::fs::File::create(&new)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    unsafe { MoveFileExW(&HSTRING::from(new.as_path()), &HSTRING::from(path), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) }
        .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_never_uses_the_real_folder() {
        assert!(!super::data().starts_with(std::env::var("APPDATA").unwrap()));
    }
}
