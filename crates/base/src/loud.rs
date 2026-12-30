//! What the volume half shows, understands and reports. The work itself is in the crate `loud`.
//!
//! All levels meant for people are "dB at the ear": an estimate, always shown as "about". It is
//! `LUFS + ear_at_zero`, where `ear_at_zero` belongs to the output and its current volume.
use crate::Db;
use serde::{Deserialize, Serialize};
use std::time::{Instant, SystemTime};

/// A program: the file name of its exe and its maker, in small letters: `discord.exe|discord inc.`
/// Not the path: many programs live in a new folder after every update. All its processes and windows count as one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProgramKey(pub String);
impl ProgramKey {
    /// Windows' own pings.
    pub const PINGS: &str = "windows sounds";
    pub fn pings() -> Self {
        ProgramKey(Self::PINGS.into())
    }
    /// `maker` is `CompanyName` from the version details, empty if there is none, see `win::program_details`.
    pub fn new(exe: &std::path::Path, maker: &str) -> Self {
        let file = exe.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
        let maker = maker.trim().to_lowercase();
        ProgramKey(if maker.is_empty() { file } else { format!("{file}|{maker}") })
    }
    /// `discord.exe`
    pub fn file(&self) -> &str {
        self.0.split('|').next().unwrap_or(&self.0)
    }
}

/// Everything about the volume half that can be shown. Cheap to copy, made new about 60 times a second while somebody watches.
#[derive(Clone, Debug, Default)]
pub struct LoudView {
    /// `false` = every slider is as the person left it.
    pub on: bool,
    /// The output the person hears right now. `None` = the PC has none.
    pub output: Option<OutputView>,
    /// Programs that opened a sound on that output, playing ones first, then by name. Without ourselves.
    pub programs: Vec<ProgramView>,
    /// "What was that?", newest first, at most 50 (12.15).
    pub caught: Vec<Caught>,
    pub hush: bool,
    /// The person holds the button "without me": everything as it would be, only the guard and the ceiling stay.
    pub compare: bool,
    /// `Rest` was asked for: every slider is as the person left it until `Resume`.
    pub resting: bool,
    pub week: Week,
    pub notices: Vec<LoudNotice>,
}

/// What the fox did in the last seven days. Only numbers and names of programs, and only on this PC.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Week {
    pub stomps: u32,
    /// The worst one: name of the program and how many dB it was over.
    pub worst: Option<(String, Db)>,
    /// Hours with sound, and the average loudness at the ear over them.
    pub hours: f32,
    pub average: Option<Db>,
    /// Stomps per program, most first, at most 5.
    pub by_program: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputView {
    pub id: String,
    pub name: String,
    pub headphones: bool,
    /// Windows' own volume, 0 to 1.
    pub volume: f32,
    pub muted: bool,
    /// The one loudness, in dB at the ear: where every program lands. This is the big number.
    pub loudness: Db,
    /// Where programs land right now before Windows' own volume, in LUFS: the target of the settings, higher when Windows' volume is
    /// at its end, lower below its lowest step. Our own sounds are played at it.
    pub target: Db,
    /// Loudness at the lowest and at the highest volume.
    pub quietest: Db,
    pub loudest: Db,
    /// How far the plank may be pulled here: the highest level, or that of the night.
    pub ceiling: Option<Db>,
    /// What the person has picked, never above `ceiling`: nothing gets louder than this, wherever Windows' volume stands, except programs
    /// that are left alone. `None` = nobody has picked anything yet.
    pub limit: Option<Db>,
}
impl OutputView {
    /// The one number the person sees and pulls: their limit. Until there is one, how loud it is right now.
    pub fn number(&self) -> Db {
        self.limit.unwrap_or(self.loudness)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ProgramView {
    pub key: ProgramKey,
    /// "Firefox"
    pub name: String,
    /// Where its exe is, for the icon. Empty for Windows' pings.
    pub exe: std::path::PathBuf,
    /// It is making a sound right now.
    pub playing: bool,
    /// How loud it would be without us, in dB at the ear. `None` = not heard yet.
    pub would_be: Option<Db>,
    /// How loud it really is.
    pub is: Option<Db>,
    /// Live level for moving bars, in dB at the ear, before (`live_raw`) and after our work.
    pub live_raw: Db,
    pub live: Db,
    /// What we did to it: 0 or less.
    pub turned: Db,
    /// The person's own offset.
    pub offset: Db,
    pub exempt: bool,
    /// It lands below the person's limit right now, because it is extremely loud by itself (`settings::Loud::gentle`).
    pub gentle: bool,
    pub game: bool,
    /// The person muted it here.
    pub muted: bool,
    /// The guard caught a blast of it at this moment.
    pub caught: Option<Instant>,
    /// It plays on another output than the one in the view: that output's name.
    pub elsewhere: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaughtKind {
    /// Much louder than before, in the middle of a sound.
    Blast,
    /// Loud right from its first moment.
    FirstSound,
    /// The volume of the output jumped and nobody touched it.
    VolumeJump,
}

/// One line of "What was that?".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Caught {
    pub at: SystemTime,
    pub program: ProgramKey,
    pub name: String,
    pub kind: CaughtKind,
    /// How loud it would have been, and where it was kept, in dB at the ear.
    pub would_be: Db,
    pub kept_at: Db,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoudNotice {
    /// Dolby Atmos or Windows Sonic is on: some games hide their level then (12.9). The text is the format's name.
    SpatialSound(String),
    /// This program goes past every slider (12.18).
    Exclusive(ProgramKey, String),
    /// Something else, most likely Discord, keeps turning this program down (its own attenuation setting).
    Ducked(ProgramKey, String),
    /// Windows' own "Loudness Equalization" is on and pushes against us (12.19).
    WindowsEqualization,
    /// This Windows can't record single programs, so evening out is rougher.
    OldWindows,
    /// The quietest programs need more: Windows' volume is at its end and the target is already raised.
    NoRoom,
}

#[derive(Clone, Debug)]
pub enum LoudCmd {
    /// The settings changed. The part takes what it needs.
    Settings(std::sync::Arc<crate::Settings>),
    /// Drag the plank: this many dB at the ear.
    Loudness(Db),
    /// The same for an output that isn't in use right now, by its id. The first run gives the speakers their loudness back with it when
    /// headphones take over in the middle.
    LoudnessOf(String, Db),
    /// As if nobody had ever picked anything on this output: no limit, and Windows' volume where programs land at this many dB.
    NoLimit(String, Db),
    /// One step of a wheel or key: +1 or -1.
    Step(i32),
    MuteOutput(bool),
    /// All programs down, and back (12.13).
    Hush(bool),
    MuteProgram(ProgramKey, bool),
    /// Lower one program for a while without touching the person's offset, for "quieter instead of paused" (4.6). `None` = back.
    Lower(ProgramKey, Option<Db>),
    /// "What I hear right now is this loud." Corrects the estimate of the current output.
    SoundsLike(Db),
    /// Somebody looks at the levels: refresh the view about 60 times a second.
    Watch(bool),
    /// Learn this program from scratch.
    Forget(ProgramKey),
    /// "Start over": learn every program, artist and channel from scratch, forget what `SoundsLike` has corrected, and the numbers of
    /// the week, also on the disk. The list of loud moments has its own command.
    ForgetAll,
    /// A player or browser shows a new title: what comes now can be much louder or quieter, so learn quickly.
    /// `app` is the player as in `media::Player::app`. `who` stands for the artist or channel (a hash, never the name);
    /// what was learned about it before is used at once.
    /// `song` stands for the title itself, and only until we end.
    Title { app: String, who: Option<u64>, song: Option<u64> },
    /// "Hold to hear it without me."
    Compare(bool),
    ClearCaught,
    /// Sliders back, and leave everything alone until `Resume`.
    Rest,
    Resume,
}

#[derive(Clone, Debug)]
pub enum LoudEvent {
    /// Something other than live levels changed in the view.
    Changed,
    Caught(Caught),
    /// The volume of the output moved.
    Volume { from: f32, to: f32, by: By },
    /// The person moved this program's slider in Windows' own mixer, or in our panel, so the settings should remember it.
    Offset(ProgramKey, String, Db),
    /// At the end the sliders went back, and the output went down by so many dB first, so that nothing is suddenly loud. Comes once,
    /// right before `stop` returns, and only when it really went down. Not for a rest and not when the PC restarts.
    HandedBack { down: Db },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// Our own panel, wheel or key.
    Us,
    /// Volume keys, a swipe on the stem, Windows' slider.
    Person,
    /// Snapped back below the ceiling.
    Ceiling,
    /// Another program, and nobody touched anything.
    Unknown,
}
