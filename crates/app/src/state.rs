//! What the app itself remembers between two starts. Not a setting: nobody has to see it, and it may get lost.
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Seconds since 1970. Resting until then, see `AppCmd::Rest`.
    pub rest_until: Option<u64>,
    /// When we last looked for an update.
    pub looked: Option<u64>,
    /// The update the person was already told about.
    pub told: Option<String>,
    /// The pair that was connected last. The key "connect" means this one.
    pub pair: Option<u64>,
    /// A window that has to open again after an update.
    pub reopen: Option<String>,
    /// The version that ran last.
    pub version: Option<String>,
}

fn path() -> std::path::PathBuf {
    base::paths::data().join("app.json")
}
impl State {
    pub fn load() -> State {
        std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Err(e) = base::paths::write_whole(&path(), &serde_json::to_string_pretty(self).unwrap_or_default()) {
            base::say!("app", "what we remember couldn't be saved: {e}");
        }
    }
}

pub fn seconds(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
pub fn moment(s: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(s.min(FOREVER))
}
/// "Until I say so": the year 2100. Windows and the panel only have to compare with it.
pub const FOREVER: u64 = 4_102_444_800;
