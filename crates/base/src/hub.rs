//! Between the app and its windows. The windows (`face`) only see a [`Hub`]: they read views, change settings and send commands,
//! and never touch sound or Bluetooth. That's why they can be built and tested with made-up views (`demo::Hub`).
use crate::{Db, Settings, loud::*, media::*, pods::*, sound::*};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug)]
pub enum Cmd {
    Loud(LoudCmd),
    Pods(PodsCmd),
    Sound(SoundCmd),
    Media(MediaCmd),
    App(AppCmd),
}

/// The pages of the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    /// Loudness, guard, ceiling, night.
    Loudness,
    /// The mixer: every program with its level, offset, exceptions, own output.
    Programs,
    /// "What was that?" and the fox's week.
    Caught,
    /// AirPods and other headphones.
    Headphones,
    /// Outputs, microphone, calls.
    Sound,
    Shortcuts,
    Look,
    /// What works and what doesn't, with buttons that fix it.
    Checks,
    About,
}

#[derive(Clone, Debug)]
pub enum AppCmd {
    /// Open or close the panel by the clock.
    Panel,
    Settings(Page),
    /// The first run again.
    FirstRun,
    /// Connect or disconnect, with everything that belongs to it.
    ToggleHeadphones(u64),
    /// Stop everything for this many minutes, `None` = until it's switched on again.
    Rest(Option<u32>),
    Resume,
    /// Fade out and pause after this many minutes (12.14). `None` = no, stay awake.
    SleepTimer(Option<u32>),
    StartWithWindows(bool),
    LookForUpdate,
    InstallUpdate,
    SkipUpdate,
    /// A report without private data, as a file the person picks (13.3).
    SaveReport,
    SaveSettings,
    LoadSettings,
    ResetSettings,
    /// The person presses new keys for a shortcut: the name of the field in `settings::Keys`, and the keys, or `None` to remove them.
    SetKey(&'static str, Option<String>),
    /// While the person presses new keys, the old shortcuts must not react.
    HoldKeys(bool),
    /// A page of Windows' settings, for example `ms-settings:bluetooth`.
    WindowsPage(&'static str),
    /// A web page of ours.
    Web(&'static str),
    /// Open the folder with everything the app remembers.
    Folder,
    /// Pick a picture for a pair, also when there is one already.
    PickPicture(u64),
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    #[default]
    None,
    Looking,
    /// Version and what's new, as plain lines.
    There { version: String, news: Vec<String> },
    Loading(u8),
    Failed(String),
    /// Looked, and this is the newest one.
    Newest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Health {
    Good,
    /// Works, but the person should know.
    Hint,
    Bad,
}

/// One line of the checks page (13.2).
#[derive(Clone, Debug)]
pub struct Check {
    pub what: String,
    pub health: Health,
    pub text: String,
    /// Text of the button and what it does.
    pub fix: Option<(String, Cmd)>,
}

#[derive(Clone, Debug, Default)]
pub struct AppView {
    pub version: String,
    pub update: Update,
    pub starts_with_windows: bool,
    /// Shortcuts that another program has: field in `settings::Keys` and a sentence.
    pub key_problems: Vec<(String, String)>,
    pub checks: Vec<Check>,
    /// Something was wrong with the settings file (10.6).
    pub settings_problem: Option<String>,
    /// Resting until this moment, see `AppCmd::Rest`.
    pub rest_until: Option<std::time::SystemTime>,
    /// The sleep timer pauses everything at this moment, see `AppCmd::SleepTimer`.
    pub sleep_at: Option<std::time::SystemTime>,
    /// Own processor use in percent of one core, and memory in MB. For the checks page.
    pub cpu: f32,
    pub memory: f32,
}

/// Something the app wants to show for a moment without being asked. `face` draws it as a card or a small note by the clock.
/// It never takes the keyboard, never makes a sound, and stays away while a game, film or presentation fills the screen (3.3, 8.3).
#[derive(Clone, Debug, PartialEq)]
pub enum Show {
    /// The case was opened: the big card with battery and one button (3.1).
    Case(u64),
    /// They came out of the case: "Connect?" (1.3).
    AskConnect(u64),
    /// Small: "Connected", with battery (3.8).
    Connected(u64),
    Disconnected(u64),
    /// The link ended without us and a bud is still in an ear: another device took them. "Bring them back?"
    Moved(u64),
    ConnectFailed(u64, String),
    BatteryLow { address: u64, parts: Vec<(Part, u8)> },
    BatteryFull(u64),
    Uneven { address: u64, part: Part },
    /// This program switched the headphones to call quality (5.5), and whether we can offer another microphone.
    CallQuality { program: String, offer_mic: Option<String> },
    /// The sound dropped, and why (6.3).
    Dropped(Drop),
    Fixed { ok: bool, text: String },
    SoundSystemGone,
    OutputChanged { name: String },
    /// Volume moved on the stem or with a key: loudness in dB and 0 to 1 (3.9). `asked` = by one of our own shortcuts or the
    /// wheel over the icon, so it may also be shown over a game.
    Volume { loudness: Db, part: f32, muted: bool, ceiling: bool, asked: bool },
    MicMuted(bool),
    Caught(Caught),
    NewPair(String),
    Update(String),
    /// Several AirPods are near, so nothing happens by itself (4.4).
    Several,
    /// Any other short sentence.
    Say(String),
}

/// What the windows see and what they can do. All of it returns at once and is called from the thread of the windows.
pub trait Hub {
    fn loud(&self) -> Arc<LoudView>;
    fn pods(&self) -> Arc<PodsView>;
    fn sound(&self) -> Arc<SoundView>;
    fn media(&self) -> Arc<MediaView>;
    fn app(&self) -> Arc<AppView>;
    fn settings(&self) -> Arc<Settings>;
    /// Changes the settings, saves them a moment later and tells every part.
    fn change(&self, f: &mut dyn FnMut(&mut Settings));
    fn send(&self, cmd: Cmd);
}

/// The person's picture for a pair, if there is one.
pub fn picture(s: &Settings, address: u64) -> Option<PathBuf> {
    s.pair(address).picture.filter(|p| p.exists())
}
