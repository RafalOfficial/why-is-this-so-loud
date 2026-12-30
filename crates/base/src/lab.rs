//! The test switch.
//!
//! An invisible desktop hides windows, not sound and not Bluetooth. A second copy of the app would take over every program on
//! the PC and save lowered sliders as the originals. So a copy for tests is started with these, and every part asks here first:
//!
//! | Argument | What it does |
//! |---|---|
//! | `--lab-dir FOLDER` | own settings, own state, own log, own single-instance lock. Needed for all the others |
//! | `--lab-output NAME` | `loud` works only on the output whose name contains this, and treats it as the one the person hears |
//! | `--lab-only NAME` | `loud` touches only programs whose exe name contains this, for example `pretend` |
//! | `--lab-door NAME` | opens the pipe `\\.\pipe\NAME` for clicking, reading and taking pictures |
//! | `--lab-real sound,bluetooth,media` | what may be touched for real. Without it `sound` and `pods` only say what they would do |
//!
//! With `--lab-dir` and nothing else, nothing outside that folder is changed.
use std::{path::PathBuf, sync::OnceLock};

#[derive(Clone, Debug, Default)]
pub struct Lab {
    pub dir: Option<PathBuf>,
    pub output: Option<String>,
    pub only: Option<String>,
    pub door: Option<String>,
    pub real: Vec<String>,
}

static LAB: OnceLock<Lab> = OnceLock::new();

/// The active test switch. Everything is empty in normal use.
pub fn lab() -> &'static Lab {
    LAB.get_or_init(Lab::default)
}

impl Lab {
    pub fn on(&self) -> bool {
        self.dir.is_some()
    }
    /// May default outputs, microphones, volumes of outputs and connections be changed for real?
    pub fn real_sound(&self) -> bool {
        !self.on() || self.real.iter().any(|r| r == "sound")
    }
    /// May the real Bluetooth radio be used? If not, only adverts from the test door count.
    pub fn real_bluetooth(&self) -> bool {
        !self.on() || self.real.iter().any(|r| r == "bluetooth")
    }
    /// May real players be paused?
    pub fn real_media(&self) -> bool {
        !self.on() || self.real.iter().any(|r| r == "media")
    }
    /// May this program's slider be touched? `exe` is the file name or the whole path.
    pub fn may_touch(&self, exe: &str) -> bool {
        match &self.only {
            Some(o) => exe.to_lowercase().contains(&o.to_lowercase()),
            None => !self.on() || self.output.is_some(),
        }
    }
}

/// Reads the `--lab-…` arguments. Call it once, first thing. Returns the arguments that are left.
/// Without `--lab-dir` the other switches are refused, so a typing error can't let a test copy loose on the real settings.
pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Vec<String>, String> {
    let (mut lab, mut rest, mut it) = (Lab::default(), vec![], args.into_iter());
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--lab-dir" => lab.dir = Some(value()?.into()),
            "--lab-output" => lab.output = Some(value()?),
            "--lab-only" => lab.only = Some(value()?),
            "--lab-door" => lab.door = Some(value()?),
            "--lab-real" => lab.real = value()?.split(',').map(|s| s.trim().to_string()).collect(),
            _ => rest.push(a),
        }
    }
    if lab.dir.is_none() && (lab.output.is_some() || lab.only.is_some() || lab.door.is_some() || !lab.real.is_empty()) {
        return Err("the test switches need --lab-dir".into());
    }
    if let Some(d) = &lab.dir {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    LAB.set(lab).map_err(|_| "the test switch was already set".to_string())?;
    Ok(rest)
}

/// For unit tests inside a crate: sets the switch directly. Only the first call counts.
pub fn set(lab: Lab) {
    let _ = LAB.set(lab);
}
