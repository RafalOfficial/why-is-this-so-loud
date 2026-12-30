//! The thread for everything slow: files, the registry, and opening recordings, which can hang on some Windows 10.
use crate::{
    desk::Post,
    guard::Order,
    keep::Keep,
    record::Tape,
    sys::Mail,
};
use base::{paths, say};
use std::sync::{Arc, OnceLock};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};

pub enum Job {
    /// Write the originals for people to read.
    Originals,
    /// Write what was learned.
    Learned(String),
    /// Does Windows do something of its own with the sound of this output?
    Look(String),
    /// Record this process.
    Tape { program: u32, pid: u32 },
    /// Windows has just written a slider of ours into the registry: the original goes over it.
    Settled { instance: String, part: String },
    /// The same for everything at the end. `low`: the PC shuts down and we come back with it, so our values stay.
    Registry { parts: Vec<(String, String)>, low: bool },
    Stop,
}

pub fn run(jobs: &Mail<Job>, guard: &Mail<Order>, desk: &Mail<Post>, notes: &OnceLock<Arc<Keep>>) {
    base::win::com();
    loop {
        for j in jobs.take() {
            // Nobody writes to us before the desk has them, except to end.
            let Some(keep) = notes.get().filter(|_| !matches!(j, Job::Stop)) else {
                if matches!(j, Job::Stop) { return } else { continue }
            };
            match j {
                Job::Originals => keep.save(),
                Job::Learned(t) => {
                    if let Err(e) = paths::write_whole(&paths::learned(), &t) {
                        say!("loud", "what was learned couldn't be written: {e}");
                    }
                }
                Job::Look(output) => {
                    let (spatial, equalizer) = (crate::sys::spatial(&output), crate::store::equalizer(&output));
                    desk.put(Post::Looked { output, spatial, equalizer });
                }
                Job::Tape { program, pid } => {
                    let tape = Tape::program(pid).map_err(|e| say!("loud", "process {pid} can't be recorded, its meter has to do: {e}")).ok();
                    desk.put(Post::Taped(tape.is_some()));
                    guard.put(Order::Tape { program, pid, tape });
                }
                Job::Settled { instance, part } => {
                    keep.settled(&instance, &part);
                }
                Job::Registry { parts, low } => {
                    if low {
                        keep.leave_low(&parts);
                    } else {
                        let n = keep.fix_registry(|o| parts.iter().find(|p| p.0 == o).map(|p| p.1.clone()));
                        if n > 0 {
                            say!("loud", "{n} sliders fixed in Windows' memory");
                        }
                    }
                }
                Job::Stop => {}
            }
        }
        unsafe { WaitForSingleObject(jobs.handle(), INFINITE) };
    }
}
