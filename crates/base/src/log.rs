//! A small log for finding faults. It stays on this PC, is at most about 1 MB, and has no private data:
//! use [`mask`] for addresses and never write what a window or a song is called.
use std::{
    collections::VecDeque,
    io::Write,
    sync::Mutex,
};

static LINES: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static FILE: Mutex<Option<(std::fs::File, u64)>> = Mutex::new(None);
const KEEP: usize = 400;
const MOST: u64 = 500_000;

/// Use the macro [`crate::say!`].
pub fn line(part: &str, text: &str) {
    let l = format!("{} {part}: {text}", crate::win::clock_text());
    if cfg!(debug_assertions) || crate::lab::lab().on() {
        eprintln!("{l}");
    }
    if let Ok(mut f) = FILE.lock() {
        if f.is_none() {
            let p = crate::paths::log();
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if size > MOST {
                let _ = std::fs::rename(&p, p.with_extension("old.txt"));
            }
            *f = std::fs::OpenOptions::new().create(true).append(true).open(&p).ok().map(|x| (x, if size > MOST { 0 } else { size }));
        }
        if let Some((x, n)) = f.as_mut() {
            let _ = writeln!(x, "{l}");
            *n += l.len() as u64 + 1;
            if *n > MOST {
                *f = None;
            }
        }
    }
    if let Ok(mut v) = LINES.lock() {
        if v.len() >= KEEP {
            v.pop_front();
        }
        v.push_back(l);
    }
}

/// The newest lines, oldest first.
pub fn recent() -> Vec<String> {
    LINES.lock().map(|v| v.iter().cloned().collect()).unwrap_or_default()
}

/// `AA:BB:CC:DD:EE:FF` becomes `..:EE:FF`.
pub fn mask(address: u64) -> String {
    format!("..:{:02X}:{:02X}", address >> 8 & 0xFF, address & 0xFF)
}

/// `say!("loud", "{} programs", n)`
#[macro_export]
macro_rules! say {
    ($part:expr, $($t:tt)*) => { $crate::log::line($part, &format!($($t)*)) };
}
