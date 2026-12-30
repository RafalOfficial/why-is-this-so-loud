//! Somebody else moved a program's slider. Was it the person? Windows doesn't say, so this looks at what else happened at that
//! moment. The idea comes from LoudLock (MIT): a mouse button or a volume key, and a mixer in front.
use base::Db;

/// What was going on at the moment of the change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signs {
    /// A mouse button is down or was let go a moment ago.
    pub mouse: bool,
    /// A volume key is down or was a moment ago.
    pub volume_key: bool,
    /// Seconds since any key, mouse or touch.
    pub idle: f32,
    pub front: Front,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Front {
    /// Windows' mixer, its settings, its quick settings, EarTrumpet, or our own panel.
    Mixer,
    /// The program whose slider moved.
    Itself,
    #[default]
    Else,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub at: f64,
    pub program: u32,
    /// In dB.
    pub from: Db,
    pub to: Db,
    pub signs: Signs,
    /// How long its sound has been there, in ms.
    pub age: f64,
}
/// So long after its start a program is taken to set its slider by itself. Players bring back the volume they remember.
const STARTS: f64 = 1500.0;
/// And for so long it is when it goes to 100 %. Some games do that when their first screen is there.
const LOADS: f64 = 8000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Person,
    /// A voice program turns the others down. Accept it until it's taken back.
    Ducked,
    /// The program itself, or nobody knows: put ours back.
    Unknown,
}

/// Does it look like the person's hand at first sight? [`judge`] has the last word a moment later.
pub fn looks_like(s: &Signs) -> bool {
    match s.front {
        Front::Mixer => s.mouse || s.volume_key || s.idle < 0.7,
        Front::Itself => s.mouse || s.idle < 0.7,
        Front::Else => false,
    }
}
/// More than 15 dB up in one go, in the program itself: that's a player or a game that sets the volume it remembers, although the mouse is busy
/// just then. Whoever pulls there by hand comes past other places. The difference is big when Windows' volume is high and a limit takes
/// everything down, and nobody's ears should find out who it was.
pub fn far_up(from: Db, to: Db) -> bool {
    to - from > 15.0
}
fn person(m: &Moved) -> bool {
    let by_itself = m.signs.front == Front::Itself && (m.age < STARTS || m.age < LOADS && m.to > -0.1 || far_up(m.from, m.to));
    looks_like(&m.signs) && !by_itself
}

/// Judges the changes that came within a tenth of a second or so. Each of them is the whole way of one slider, however many steps that took: a
/// program can have several sliders, and they needn't stand at the same place.
pub fn judge(all: &[Moved]) -> Who {
    let Some(last) = all.last() else { return Who::Unknown };
    let several = all.iter().any(|m| m.program != last.program);
    let down = all.iter().all(|m| m.to < m.from - 0.5);
    if several {
        // Nobody moves two sliders at once.
        return if down { Who::Ducked } else { Who::Unknown };
    }
    if person(last) {
        Who::Person
    } else if down {
        Who::Ducked
    } else {
        Who::Unknown
    }
}

/// Is this window's program a place where the person moves sliders? `exe` is a file name in small letters.
pub fn mixer(exe: &str, class: &str) -> bool {
    matches!(exe, "sndvol.exe" | "systemsettings.exe" | "eartrumpet.exe" | "shellexperiencehost.exe" | "shellhost.exe" | "gamebar.exe" | "gamebarftserver.exe" | "volumectrl.exe")
        || exe == "explorer.exe" && matches!(class, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland" | "XamlExplorerHostIslandWindow" | "ControlCenterWindow")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn moved(program: u32, from: Db, to: Db, signs: Signs) -> Moved {
        Moved { at: 0.0, program, from, to, signs, age: 60_000.0 }
    }
    #[test]
    fn tells_a_hand_from_a_program() {
        let drag = Signs { mouse: true, idle: 0.0, front: Front::Mixer, ..Default::default() };
        assert_eq!(judge(&[moved(1, -10.0, -4.0, drag)]), Who::Person);
        // The same, but in front is something else: a program did it while the person plays.
        let play = Signs { mouse: true, idle: 0.0, ..Default::default() };
        assert_eq!(judge(&[moved(1, -10.0, -4.0, play)]), Who::Unknown);
        assert_eq!(judge(&[moved(1, -10.0, -24.0, play)]), Who::Ducked);
        // VLC's own volume control is its slider in Windows.
        let vlc = Signs { idle: 0.1, front: Front::Itself, ..Default::default() };
        assert_eq!(judge(&[moved(1, -10.0, -14.0, vlc)]), Who::Person);
    }
    /// Most people reach for the volume in the first seconds of a video.
    #[test]
    fn the_first_seconds_of_a_program() {
        let vlc = Signs { mouse: true, idle: 0.1, front: Front::Itself, ..Default::default() };
        let at = |age: f64, to: Db| judge(&[Moved { age, ..moved(1, -10.0, to, vlc) }]);
        // It brings back what it remembers, and a game goes to 100 % when its first screen is there. Down it can also be a voice program.
        assert_eq!([at(200.0, -7.0), at(3000.0, 0.0), at(200.0, -14.0)], [Who::Unknown, Who::Unknown, Who::Ducked]);
        assert_eq!([at(3000.0, -7.0), at(3000.0, -14.0), at(9000.0, 0.0)], [Who::Person; 3]);
        // From far down it's the program at any time, and only a smaller way up is a hand.
        let far = |to: Db| judge(&[moved(1, -30.0, to, vlc)]);
        assert_eq!([far(0.0), far(-6.0), far(-16.0)], [Who::Unknown, Who::Unknown, Who::Person]);
        // In Windows' mixer it's always the person.
        let mixer = Signs { front: Front::Mixer, ..vlc };
        assert_eq!(judge(&[Moved { age: 200.0, ..moved(1, -10.0, 0.0, mixer) }]), Who::Person);
    }
    #[test]
    fn several_at_once_is_a_voice_program() {
        let drag = Signs { mouse: true, idle: 0.0, front: Front::Mixer, ..Default::default() };
        assert_eq!(judge(&[moved(1, -10.0, -24.0, drag), moved(2, -6.0, -20.0, drag)]), Who::Ducked);
        assert_eq!(judge(&[moved(1, -24.0, -10.0, drag), moved(2, -20.0, -6.0, drag)]), Who::Unknown);
    }
    /// 14 dB down in 0.8 s, and what of it falls into one look. A browser has two sliders, and the one that is silent waits further down.
    #[test]
    fn a_fade_is_a_voice_program_too() {
        let nobody = Signs { idle: 99.0, ..Default::default() };
        let (down, up) = (|program: u32, from: Db| moved(program, from, from - 2.3, nobody), |program: u32, from: Db| moved(program, from, from + 2.3, nobody));
        assert_eq!(judge(&[down(1, -10.0)]), Who::Ducked);
        assert_eq!(judge(&[down(1, -10.0), down(2, -4.0)]), Who::Ducked);
        assert_eq!(judge(&[down(1, -24.0), down(1, -10.0), down(2, -4.0)]), Who::Ducked);
        assert_eq!([judge(&[up(1, -10.0)]), judge(&[down(1, -10.0), up(2, -10.0)])], [Who::Unknown; 2]);
    }
    #[test]
    fn knows_mixers() {
        assert!(mixer("sndvol.exe", "") && mixer("explorer.exe", "Shell_TrayWnd") && !mixer("explorer.exe", "CabinetWClass") && !mixer("firefox.exe", ""));
    }
}
