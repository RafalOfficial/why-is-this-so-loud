//! The little that has to survive a crash or a restart, and the outputs that are silent only because of us.
use crate::ends;
use base::{loud::ProgramKey, paths, say};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};
use windows::{Win32::Media::Audio::Endpoints::IAudioEndpointVolume, core::GUID};

/// Marks changes of volumes and mute switches as ours.
pub const OURS: GUID = GUID::from_u128(0x2f0a7f6e_93c5_4f0e_8a55_0d2b6e3c9d11);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The person's own output and microphone for programs, music and calls: the last ones that didn't belong to a headset.
    pub output: [Option<String>; 3],
    pub mic: [Option<String>; 3],
    /// The person picked the microphone of this headset by hand, so it isn't put back.
    pub chosen_mic: Option<String>,
    /// Headsets whose call mode is off because of us.
    pub calls_off: Vec<String>,
    /// Microphones that are muted because the person muted them here.
    pub muted_mics: Vec<String>,
    /// Programs with an output of their own because of us, and every output that we gave them. Windows remembers it for good, so nobody
    /// else would ever take it back. They stay here until they have been seen running without a wish.
    pub given: BTreeMap<ProgramKey, Vec<String>>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Disk {
    /// Outputs that are silent only because of us.
    hushed: Vec<String>,
    #[serde(flatten)]
    kept: Kept,
}

/// Owns the file. Can be used from every thread.
pub struct Keeper(Mutex<Disk>);

fn file() -> PathBuf {
    paths::data().join("sound.json")
}
fn write(text: String) {
    if let Err(e) = paths::write_whole(&file(), &text) {
        say!("sound", "can't write what I have to remember: {e}");
    }
}

impl Keeper {
    /// A damaged file is as good as none: it only holds memories.
    pub fn load() -> Keeper {
        let disk = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Keeper(Mutex::new(disk))
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Disk> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn kept(&self) -> Kept {
        self.lock().kept.clone()
    }
    pub fn keep(&self, kept: Kept) {
        let mut d = self.lock();
        d.kept = kept;
        write(text(&d));
    }

    /// Outputs that are silent only because of us right now.
    pub fn hushed(&self) -> Vec<String> {
        self.lock().hushed.clone()
    }
    /// Those of them that [`Keeper::hush`] would mute, for telling it before it happens. One that the person has muted stays theirs.
    pub fn would_hush(&self, ids: &[String]) -> Vec<String> {
        loud(&self.lock(), ids).into_iter().map(|l| l.0).collect()
    }
    /// Mutes outputs until [`Keeper::unhush`].
    pub fn hush(&self, ids: &[String]) {
        let mut d = self.lock();
        let loud = loud(&d, ids);
        if loud.is_empty() {
            return;
        }
        d.hushed.extend(loud.iter().map(|l| l.0.clone()));
        // The list has to be on disk in case we crash, but music may be blaring right now. So both at the same time.
        let t = text(&d);
        std::thread::scope(|s| {
            s.spawn(|| write(t));
            for (_, v) in &loud {
                let _ = unsafe { v.SetMute(true, &OURS) };
            }
        });
    }
    /// Gives them their sound back, and says how many it were. One that isn't there right now, because somebody pulled the plug, stays
    /// on the list for later: Windows remembers that it's muted.
    pub fn unhush(&self) -> usize {
        let mut d = self.lock();
        if d.hushed.is_empty() {
            return 0;
        }
        let before = d.hushed.len();
        d.hushed.retain(|i| {
            let back = ends::active(i) && ends::volume(i).and_then(|v| unsafe { v.SetMute(false, &OURS) }).is_ok();
            !back
        });
        if d.hushed.len() != before {
            write(text(&d));
        }
        before - d.hushed.len()
    }
    pub fn owes(&self) -> bool {
        !self.lock().hushed.is_empty()
    }
}
/// The ones that aren't muted, neither by us nor by the person.
fn loud(d: &Disk, ids: &[String]) -> Vec<(String, IAudioEndpointVolume)> {
    ids.iter().filter(|i| !d.hushed.contains(i)).filter_map(|i| Some((i.clone(), ends::volume(i).ok()?))).filter(|(_, v)| unsafe { v.GetMute() }.is_ok_and(|m| !m.as_bool())).collect()
}
fn text(d: &Disk) -> String {
    serde_json::to_string_pretty(d).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_file_comes_back_whole_and_an_old_one_still_loads() {
        let d = Disk { hushed: vec!["a".into()], kept: Kept { mic: [Some("m".into()), None, None], calls_off: vec!["00".into()], given: BTreeMap::from([(ProgramKey("discord.exe|discord inc.".into()), vec!["b".into()])]), ..Default::default() } };
        let back: Disk = serde_json::from_str(&text(&d)).unwrap();
        assert_eq!((back.hushed, back.kept), (d.hushed, d.kept));
        let old: Disk = serde_json::from_str(r#"{"hushed":["x"],"future":1}"#).unwrap();
        assert_eq!((old.hushed, old.kept), (vec!["x".to_string()], Kept::default()));
    }
}
