//! What the AirPods half shows, understands and reports. The work itself is in the crate `pods`: it listens to adverts and never connects.
use serde::{Deserialize, Serialize};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Part {
    Left,
    Right,
    Case,
    /// Over-ear headphones have only one battery.
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Battery {
    /// 0 to 100. Steps of 10 unless `exact`.
    pub percent: u8,
    pub charging: bool,
    /// When it was last heard. The case is only heard while it's open or holds a bud (2.3).
    pub at: SystemTime,
    /// Read with the person's own keys (2.9), so 1 % steps and certain.
    pub exact: bool,
}

/// What a pair is doing, from the state byte. It never says which device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doing {
    #[default]
    Unknown,
    /// Connected to nothing.
    Free,
    /// Connected to something and quiet.
    Idle,
    Playing,
    /// A call or a ringing phone. Never take them away now (1.4).
    Call,
}

/// How sure we are that an advert comes from the person's own pair (answer b).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Sure {
    /// Nothing heard yet.
    #[default]
    No,
    /// Several candidates are near: show it, do nothing by itself (4.4).
    Several,
    /// The only one of its model, close enough.
    Likely,
    /// Windows connected exactly this pair and its state followed, or the keys fit.
    Certain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ears {
    /// `None` = not known. On newer models only the bud that is broadcasting reports.
    pub left: Option<bool>,
    pub right: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// Stems: AirPods, AirPods Pro.
    Buds,
    OverEar,
    /// Beats and others: a neutral picture.
    Other,
}

/// One pair of AirPods or Beats that is set up on this PC.
#[derive(Clone, Debug, PartialEq)]
pub struct PairView {
    pub address: u64,
    /// The person's own name for it, else what Windows calls it, else the model.
    pub name: String,
    /// "AirPods Pro 3"
    pub model: String,
    pub shape: Shape,
    pub colour: Option<u8>,
    pub left: Option<Battery>,
    pub right: Option<Battery>,
    pub case: Option<Battery>,
    pub whole: Option<Battery>,
    pub ears: Ears,
    /// Both buds are in the case.
    pub in_case: bool,
    /// `None` = can't be known right now.
    pub lid_open: Option<bool>,
    pub doing: Doing,
    pub sure: Sure,
    /// The last advert that we took for this pair.
    pub heard: Option<SystemTime>,
    /// dBm
    pub signal: Option<i16>,
    /// Minutes of listening left (2.6). `None` = not known yet.
    pub minutes_left: Option<u32>,
}
impl PairView {
    /// The lower bud, or the only battery.
    pub fn lowest(&self) -> Option<u8> {
        self.whole.map(|b| b.percent).or(match (self.left, self.right) {
            (Some(l), Some(r)) => Some(l.percent.min(r.percent)),
            (a, b) => a.or(b).map(|b| b.percent),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Radio {
    #[default]
    Unknown,
    On,
    Off,
    /// No adapter, or one that can't hear adverts.
    Missing,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PodsView {
    pub radio: Radio,
    pub pairs: Vec<PairView>,
    /// Different senders of AirPods adverts within the last seconds, strangers included.
    pub nearby: usize,
    /// For the checks page: the last advert of anybody.
    pub last_advert: Option<SystemTime>,
    /// How often the listener had to be started again (13.1).
    pub restarts: u32,
}

#[derive(Clone, Debug)]
pub enum PodsCmd {
    Settings(std::sync::Arc<crate::Settings>),
    /// Windows says which pairs exist and which are connected. Comes from `sound` through the app.
    Headsets(Vec<crate::sound::Headset>),
    /// Our PC started or stopped playing to this pair. The right pair's state byte follows shortly after.
    WePlay { address: u64, playing: bool },
    /// The PC woke up or was unlocked: start the listener again.
    WakeUp,
    /// From the test door: an advert as hex, with its signal and a made-up sender.
    Advert { sender: u64, signal: i16, data: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum PodsEvent {
    Changed,
    /// Once per opening, only for a pair that is surely or likely the person's.
    CaseOpened(u64),
    CaseClosed(u64),
    /// At least one bud left the case.
    TakenOut(u64),
    Ears { address: u64, before: Ears, now: Ears },
    /// Once per charge.
    BatteryLow { address: u64, parts: Vec<(Part, u8)> },
    BatteryFull(u64),
    /// One bud drains much faster, or doesn't charge.
    Uneven { address: u64, part: Part },
    /// AirPods that aren't set up on this PC, very close (1.13). The text is the model.
    NewPair(String),
}
