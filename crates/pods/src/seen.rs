//! What is remembered over a restart: the last battery of every pair and when it was heard, which warnings were given, and what helps
//! to recognise the pair again. No messages, and nothing about strangers.
use crate::{state::Kept, whose::Memory};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeenPair {
    pub kept: Kept,
    pub memory: Memory,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    /// By address, written as in the settings.
    pub pairs: BTreeMap<String, SeenPair>,
    /// Models that aren't set up here, and when their card was last asked for (1.13).
    pub offered: BTreeMap<u16, u64>,
}

impl Seen {
    /// A missing or damaged file only means that nothing is known yet.
    pub fn load(path: &Path) -> Seen {
        let Ok(text) = std::fs::read_to_string(path) else { return Seen::default() };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            base::say!("pods", "what was remembered is damaged, starting again: {e}");
            Seen::default()
        })
    }
    pub fn save(&self, path: &Path) {
        let r = serde_json::to_string(self).map_err(std::io::Error::other).and_then(|t| base::paths::write_whole(path, &t));
        if let Err(e) = r {
            base::say!("pods", "couldn't remember: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::pods::Battery;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn comes_back_and_survives_damage() {
        let p = std::env::temp_dir().join(format!("pods-seen-{}.json", std::process::id()));
        let mut s = Seen::default();
        let case = Some(Battery { percent: 70, charging: false, at: UNIX_EPOCH + Duration::from_secs(1_798_500_000), exact: false });
        s.pairs.insert("00AABBCCDDEE".into(), SeenPair { kept: Kept { model: 0x2027, case, ..Default::default() }, memory: Memory { signal: Some(-55.5), shut: true, ..Default::default() } });
        s.offered.insert(0x2019, 5);
        s.save(&p);
        assert_eq!(Seen::load(&p), s);
        // An older or newer file.
        std::fs::write(&p, r#"{"pairs":{"00AABBCCDDEE":{"kept":{"model":8231,"something":1}}},"new":[1]}"#).unwrap();
        assert_eq!(Seen::load(&p).pairs["00AABBCCDDEE"].kept.model, 0x2027);
        std::fs::write(&p, "{ half").unwrap();
        assert_eq!(Seen::load(&p), Seen::default());
        std::fs::remove_file(&p).unwrap();
        assert_eq!(Seen::load(&p), Seen::default());
    }
}
