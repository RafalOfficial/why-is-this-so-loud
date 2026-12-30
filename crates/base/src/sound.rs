//! What the part for outputs, microphones and connections shows, understands and reports. The work itself is in the crate `sound`.
use crate::loud::ProgramKey;
use std::time::SystemTime;

/// An output or a microphone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Endpoint {
    pub id: String,
    /// "Headphones (AirPods Pro)" in the language of Windows. Only for showing, never for deciding.
    pub name: String,
    /// The short part: "AirPods Pro".
    pub device: String,
    /// Bluetooth address, when it belongs to a headset.
    pub address: Option<u64>,
    /// Windows calls it headphones or a headset. A speaker with a radio has an address, too, and is none.
    pub headphones: bool,
    /// The default for programs, and the one for calls.
    pub default: bool,
    pub default_calls: bool,
}

/// Bluetooth headphones that are set up on this PC, AirPods or not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Headset {
    pub address: u64,
    pub name: String,
    /// Bluetooth vendor and product number: 0x004C is Apple.
    pub vendor: u16,
    pub product: u16,
    pub connected: bool,
    /// The sound output is ready.
    pub ready: bool,
    /// What Windows knows about the battery, for headphones without adverts (11.1).
    pub battery: Option<u8>,
    /// Call mode is switched on in Windows. `None` = could not be read.
    pub call_mode: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Busy {
    Connecting { address: u64, since: SystemTime },
    Disconnecting { address: u64 },
    /// Which of the ways is being tried, 1 to 4.
    Fixing { step: u8 },
}

/// Why the sound of a headset stopped or got worse (6.3, 6.5).
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    Battery(u8),
    /// A program opened the headset's microphone.
    Microphone(String),
    WeakSignal(i16),
    /// The headset left for another device, or was switched off.
    Gone,
    /// All outputs disappeared at once.
    SoundSystem,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drop {
    pub at: SystemTime,
    /// Which one, for looking it up. The name is only for showing: the person may have given it one of their own.
    pub address: u64,
    pub headset: String,
    pub why: Why,
    /// How long it was silent, if it came back.
    pub ms: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundView {
    pub outputs: Vec<Endpoint>,
    pub mics: Vec<Endpoint>,
    pub headsets: Vec<Headset>,
    pub busy: Option<Busy>,
    /// The program that uses a headset's microphone right now, so that everything is in call quality: its key and name.
    pub in_call_quality: Option<(u64, ProgramKey, String)>,
    pub mic_muted: bool,
    pub bluetooth_on: Option<bool>,
    /// Drop-outs with their reason, newest first, at most 30.
    pub drops: Vec<Drop>,
    /// Windows' sound system is gone (6.5).
    pub dead: bool,
    /// Outputs that are silent for a moment only because of us, while the sound moves (1.11), by id. One that the person has muted isn't
    /// in here.
    pub hushed: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum SoundCmd {
    Settings(std::sync::Arc<crate::Settings>),
    Connect(u64),
    Disconnect(u64),
    /// Tries the gentle ways first (6.4).
    Fix,
    /// Default output for everything, by id.
    Output(String),
    NextOutput,
    Mic(String),
    MuteMic(bool),
    /// A program's own output (5.11). `None` = follows Windows again.
    ProgramOutput(ProgramKey, Option<String>),
    /// Switch call mode of a headset on or off (5.7).
    CallMode(u64, bool),
    Bluetooth(bool),
    /// The PC woke up or was unlocked.
    WakeUp,
    /// What the adverts of a headset say, for the reason of a drop-out: the lower bud in percent, and the signal in dBm.
    /// The app sends it whenever the AirPods half reports something new.
    Heard { address: u64, battery: Option<u8>, signal: Option<i16> },
}

/// How a connection ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// We were told to.
    Us,
    /// Somebody did it on this PC, but not us: the person in Windows' settings, or another program.
    Windows,
    /// They left by themselves: another device took them, they were put away, or they are too far away.
    Headset,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SoundEvent {
    Changed,
    /// The sound of a headset is ready. `asked` = somebody wanted it: we were told to, or the person did it in Windows' own settings.
    /// Otherwise the PC took them by itself, or they came on their own.
    Connected { address: u64, asked: bool },
    /// Comes at once, so that players can be paused. `asked` = it was us.
    Disconnected { address: u64, asked: bool },
    /// About a second after `Disconnected`, when it can be seen how it ended.
    Ended { address: u64, how: Ended },
    /// Didn't work, with a sentence for the person.
    ConnectFailed(u64, String),
    /// The default output changed: old and new id. `asked` = it was us.
    OutputChanged { from: Option<String>, to: String, asked: bool },
    /// A program opened a headset's microphone: address and the program's name.
    CallQuality(u64, String),
    CallQualityOver(u64),
    /// Windows doesn't let us switch the microphone in the headphones (5.7), with a sentence for the person. `on` = it is on and stays on,
    /// and the setting has to say that again. Comes once, until the person picks something else.
    CallModeRefused { on: bool, text: String },
    Dropped(Drop),
    /// "Fix sound" is about to send this pair away for some seconds. Players have a second to be paused. After that comes either
    /// `Fixed { ok: true }`, and the sound is on them again, or `Disconnected { asked: true }` and `Fixed { ok: false }`.
    SentAway(u64),
    Fixed { step: u8, ok: bool },
    SoundSystemGone,
    SoundSystemBack,
    /// We are in the test mode, or something isn't allowed: what would have been done.
    WouldDo(String),
}
