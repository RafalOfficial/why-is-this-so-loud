//! What the part for players and our own few sounds shows, understands and reports. The work itself is in the crate `media`.
use crate::Db;

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// Windows' id for it, for example `Spotify.exe`.
    pub app: String,
    pub name: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_skip: bool,
}

/// The three short clips of the first run and of "Hear it".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Clip {
    /// A voice in the language of Windows, at the target loudness.
    Speech,
    Music,
    Game,
    /// One after the other.
    All,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaView {
    /// Players that use Windows' media controls, playing ones first.
    pub players: Vec<Player>,
    /// Which clip is playing.
    pub clip: Option<Clip>,
    /// The phone whose music comes through the PC (5.12), and the phones that could: id and name.
    pub phone: Option<String>,
    pub phones: Vec<(String, String)>,
    /// What an iPhone that is paired with this PC plays (1.7): title, artist, playing.
    pub iphone: Option<Player>,
    /// The silent stream is open (6.1).
    pub awake: bool,
}

/// The reason for a pause that may have been there a moment earlier: a hand that pulls out a bud squeezes its stem.
pub const BUD_OUT: &str = "a bud is out";

#[derive(Clone, Debug)]
pub enum MediaCmd {
    Settings(std::sync::Arc<crate::Settings>),
    /// Pause everything that plays, and remember exactly what (4.1). The text says why, for the log.
    Pause(&'static str),
    /// Go on with what we paused, if it's still ours to continue (4.3).
    Resume,
    /// Something changed that makes our pause void, for example another output.
    Forget,
    /// The buttons in the panel.
    PlayPause,
    Skip(i32),
    /// Start playing on connect (4.10).
    Play,
    Clip(Option<Clip>),
    /// A gentle chime only into this output, to find a lost bud (13.4): endpoint id.
    Chime(Option<String>),
    /// Keep this output awake with an almost silent stream (6.1): endpoint id. `None` = stop.
    KeepAwake(Option<String>),
    /// Loudness our own sounds are played at, in LUFS. Comes from the volume half.
    OwnLoudness(Db),
    /// Phone's music through the PC, by device id. `None` = stop.
    Phone(Option<String>),
    /// Play, pause or skip on the iPhone.
    IphonePlayPause,
    IphoneSkip(i32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MediaEvent {
    Changed,
    /// A player shows something new. `who` is a hash of the artist or channel. Titles and names never leave this part, except for the view.
    /// `song` is a number for the title itself, good for this run only.
    Title { app: String, who: Option<u64>, song: Option<u64> },
    PausedByUs(usize),
    ResumedByUs(usize),
    ClipEnded,
    /// The phone's music stopped or couldn't start, with a sentence for the person.
    PhoneFailed(String),
    /// Test mode: what would have been done.
    WouldDo(String),
}
