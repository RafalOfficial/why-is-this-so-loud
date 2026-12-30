//! Every switch the person has, in one readable file. Unknown fields are ignored, missing ones and choices nobody knows get their default,
//! so an older or newer file always loads. Defaults are the "works well with nothing set" ones.
//! Numbers in brackets point to the feature list.
use crate::{Db, loud::ProgramKey, paths};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::atomic::Ordering::Relaxed};

macro_rules! settings {
    ($(#[$m:meta])* $name:ident { $($(#[$f:meta])* $field:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $name { $($(#[$f])* pub $field: $t),* }
        impl Default for $name { fn default() -> Self { $name { $($field: $d),* } } }
    };
}

settings!(Settings {
    version: u32 = 1,
    /// The person went through the first run and picked a loudness. Until then no slider is touched.
    set_up: bool = false,
    loud: Loud = Loud::default(),
    /// By endpoint id.
    outputs: BTreeMap<String, Output> = BTreeMap::new(),
    programs: BTreeMap<ProgramKey, Program> = BTreeMap::new(),
    pods: Pods = Pods::default(),
    /// By Bluetooth address, 12 hex digits, see [`address_key`].
    pairs: BTreeMap<String, Pair> = BTreeMap::new(),
    sound: Sound = Sound::default(),
    keys: Keys = Keys::default(),
    look: Look = Look::default(),
    app: App = App::default(),
});

/// How the quiet and loud parts of a song are held at the limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Songs {
    /// The first way there was, from before the release: loud parts at once, quiet ones in several ways. Voices in calls are still held like
    /// that. For songs no page offers it.
    #[default]
    Today,
    /// One place for the whole song. It keeps its own ups and downs.
    Steady,
    /// Every part at the limit, with calm hands.
    Even,
    /// The last quarter of a minute at the limit: a short verse stays quieter, a song that goes on being calm comes up.
    Between,
}

settings!(
    /// The volume half.
    Loud {
    /// Every program at one loudness (12.1).
    even: bool = true,
    /// Where every program lands, in LUFS. Sliders only go down, so it has to suit the quietest program.
    target: Db = -24.0,
    /// Sudden peaks are cut at once (12.3).
    guard: bool = true,
    /// A new program, or one that was silent, stays turned down until its first sound proves harmless (12.7).
    soft_start: bool = true,
    /// Full-screen games keep their quiet and loud moments (12.8).
    games_keep_moments: bool = true,
    /// Windows' own pings are quieter than everything else, by this much (12.10). 0 = like everything else.
    pings_lower: Db = 8.0,
    /// Undo jumps of the output volume that nobody made (12.20).
    undo_jumps: bool = true,
    /// What is extremely loud by itself stays uncomfortable at the limit, too: hardstyle, screaming. It lands below the limit, the further
    /// the louder it is, but never below 75 dB at the ear.
    gentle: bool = true,
    /// How the quiet and loud parts of a song are held.
    songs: Songs = Songs::Between,
    /// With "steady", a song that was heard before has its place at once. Only the file can switch it on: an advert under the title of such a song
    /// is still too loud for some seconds. It's remembered only until the app ends.
    known: bool = false,
    /// Volume keys and a swipe on the stem move the limit, and Windows' volume goes back to where it was.
    volume_moves_limit: bool = false,
    /// Voices first: while somebody talks in a call program, the others are this much lower. 0 = off (12.11).
    voices_first: Db = 0.0,
    /// Remember how loud a channel or an artist is, not only the program.
    learn_channels: bool = true,
    night: Night = Night::default(),
    /// Keep the "What was that?" list (12.15).
    remember_caught: bool = true,
});

settings!(
    /// Lower and calmer by the clock (12.12).
    Night {
    on: bool = false,
    /// Minutes since midnight, local time.
    from: u32 = 22 * 60,
    to: u32 = 7 * 60,
    /// The highest level at night, in dB at the ear.
    ceiling: Db = 65.0,
    /// Loud moments of games are held closer to the quiet ones, too.
    calmer: bool = true,
});

/// Where headphones end when nobody has said anything, in dB at the ear. The WHO calls it safe for 12 hours a week.
pub const SAFE: Db = 85.0;

settings!(
    /// One output: speakers, headphones, a monitor.
    Output {
    name: String = String::new(),
    /// Nothing gets louder than this, in dB at the ear, not even with the volume keys (12.4).
    ceiling: Option<Db> = None,
    /// The person has switched that off. Otherwise headphones end at [`SAFE`], also when nobody has ever asked about it.
    free: bool = false,
    /// What the person's own ear said about our estimate, in dB. Set by the voice at the first run.
    correction: Db = 0.0,
    /// Marked by hand (11.6). `None` = we decide.
    headphones: Option<bool> = None,
});

settings!(
    /// One program.
    Program {
    name: String = String::new(),
    /// The person wants this one louder (+) or quieter (-) than the rest (12.5, 12.6).
    offset: Db = 0.0,
    /// Leave it completely alone.
    exempt: bool = false,
    /// Programs for recording and for making music are left alone without anybody asking. When something else is said about one of them, its
    /// line has to say this, too, or it wouldn't be left alone any more.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    exempt_anyway: bool = false,
    /// Treat it as a game or not. `None` = we decide.
    game: Option<bool> = None,
    /// Its own output, by endpoint id (5.11). `None` = follows Windows.
    output: Option<String> = None,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoConnect {
    Off,
    /// A card asks (1.3).
    Ask,
    Yes,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoPause {
    Never,
    OneOut,
    BothOut,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// Next to the clock.
    Tray,
    TopLeft,
    Top,
    TopRight,
    BottomLeft,
    Bottom,
    BottomRight,
    Center,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    Small,
    Normal,
    Large,
}

settings!(
    /// AirPods and other headphones: what is shown and what happens by itself.
    Pods {
    /// The card when the case opens (3.1).
    card: bool = true,
    /// Seconds until it leaves by itself (3.2).
    card_seconds: u32 = 8,
    card_place: Place = Place::Tray,
    card_size: Size = Size::Normal,
    /// Weakest signal that counts, in dBm. Stronger = closer.
    nearest: i16 = -75,
    /// Connect when they come out of the case and nothing else uses them (1.3).
    connect: AutoConnect = AutoConnect::Off,
    /// Connect when something really plays on this PC while they are in the ears and nothing else uses them. Never for a ping.
    connect_on_play: bool = false,
    /// Windows sometimes takes them by itself right after it started or woke up. Give them back if they are busy with another device.
    leave_with_phone: bool = true,
    /// Let the phone have them back after this many quiet minutes (1.5).
    give_back: Option<u32> = None,
    /// A card for AirPods that aren't set up on this PC yet (1.13).
    new_pair_card: bool = false,
    /// A small note once they are connected (3.8).
    connected_note: bool = true,
    /// Warn once per charge below this percentage (8.1).
    low: Option<u8> = Some(20),
    /// Say when they are fully charged (8.2).
    full: bool = false,
    /// Say when one bud drains much faster or doesn't charge (2.8).
    uneven: bool = false,
    /// Remember the battery over time (2.7) and guess the time left (2.6).
    history: bool = false,
    pause: AutoPause = AutoPause::OneOut,
    /// Go on when they are back in, if we paused it and this many minutes haven't passed (4.3). 0 = never go on.
    resume_minutes: u32 = 5,
    /// Quieter instead of paused (4.6).
    quieter_instead: bool = false,
    /// By this many dB.
    quieter_by: Db = 20.0,
    /// Mute games, they have no pause for us (4.7).
    mute_games: bool = false,
    /// Over to the speakers when both are out (4.8).
    to_speakers: bool = false,
    /// To these speakers, by endpoint id. `None` = the output from before the headphones.
    speakers: Option<String> = None,
    pause_on_disconnect: bool = true,
    play_on_connect: bool = false,
    /// Also players that don't use Windows' media controls (4.11).
    old_players: bool = false,
    /// Keep an almost silent stream open, so the first second isn't cut off (6.1).
    keep_awake: bool = false,
    /// A volume bar when you swipe the stem (3.9).
    volume_bar: bool = true,
});

settings!(
    /// One pair of headphones.
    Pair {
    name: Option<String> = None,
    /// Colour code as in the advert. `None` = what the advert says (3.6).
    colour: Option<u8> = None,
    /// Own picture, a PNG file.
    picture: Option<std::path::PathBuf> = None,
    /// Keys pasted from a Mac (2.9), 32 hex digits each: who they are, and what they encrypt with.
    identity_key: Option<String> = None,
    battery_key: Option<String> = None,
    /// Loudest start in percent for this pair, instead of `sound.gentle_start`.
    start_volume: Option<u8> = None,
    /// Warn below this percentage for this pair, instead of `pods.low`.
    low: Option<u8> = None,
    /// Don't show it and leave it alone.
    ignore: bool = false,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MyMic {
    /// Ask at the first drop, then remember (5.6).
    Ask,
    /// The person's own microphone stays the default.
    Keep,
    /// Windows decides.
    Leave,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallMode {
    /// As Windows does it.
    Normal,
    /// Switched off completely (5.7).
    Off,
    /// On only while one of the call programs runs a call (5.8).
    OnlyInCalls,
}

settings!(
    /// Outputs, microphones and calls.
    Sound {
    /// Sound moves to the headphones when they connect, calls included (5.1).
    follow: bool = true,
    /// And back to the old output afterwards (5.3).
    back: bool = true,
    /// Not louder than this when headphones connect, in percent (5.4). `None` = as Windows remembers it.
    gentle_start: Option<u8> = Some(50),
    my_mic: MyMic = MyMic::Keep,
    /// Endpoint id of the microphone that stays. `None` = the one that was the default before the headphones came.
    mic: Option<String> = None,
    /// Tell which program switched to call quality (5.5).
    call_quality_note: bool = true,
    call_mode: CallMode = CallMode::Normal,
    /// File names, for example `discord.exe`.
    call_programs: Vec<String> = ["discord.exe", "ms-teams.exe", "teams.exe", "zoom.exe", "slack.exe", "skype.exe", "whatsapp.exe", "telegram.exe", "signal.exe"].map(String::from).to_vec(),
    /// The speakers stay silent while the sound moves over (1.11).
    hush_speakers: bool = true,
    /// A note with a volume slider when the output changes (3.10).
    output_note: bool = true,
    /// The phone's music through the PC goes silent when the sound moves to the speakers.
    phone_private: bool = true,
    /// Keep the microphone's level where it is (5.10).
    hold_mic_level: bool = false,
});

settings!(
    /// Shortcuts as text, for example `Ctrl+Alt+H`. `None` = not set.
    Keys {
    panel: Option<String> = None,
    /// Connect or disconnect.
    connect: Option<String> = None,
    hush: Option<String> = None,
    next_output: Option<String> = None,
    fix_sound: Option<String> = None,
    card: Option<String> = None,
    mute_mic: Option<String> = None,
    louder: Option<String> = None,
    quieter: Option<String> = None,
    bluetooth: Option<String> = None,
    phone_music: Option<String> = None,
});

settings!(
    /// A place on one of the screens.
    Perch {
    /// Which screen: the name it has in the crate `kit`, a number that says nothing about it.
    screen: String = String::new(),
    /// A part of the way from its left edge to the right one, and from the top down. 1 = on the taskbar, or on the lower edge.
    x: f32 = 0.5,
    y: f32 = 0.5,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    /// Like Windows: day in the desert for light, night for dark.
    Windows,
    Day,
    Night,
}

settings!(
    /// How it looks.
    Look {
    theme: Theme = Theme::Windows,
    /// `true` = everything moves although Windows says "no animations", `false` = it holds still although Windows allows them.
    /// `None` = like Windows.
    move_anyway: Option<bool> = None,
    /// Battery bar in the icon by the clock (9.1).
    icon_battery: bool = true,
    /// Percentage instead of the fox in the icon.
    icon_percent: bool = false,
    /// Wheel over the icon changes the loudness, middle click mutes (7.2).
    icon_wheel: bool = true,
    /// The fox stands on the taskbar (9.7).
    floating_fox: bool = false,
    /// Where he stands: 0 = left edge of the screen, 1 = right edge.
    fox_stands: f32 = 0.72,
    /// Where somebody has carried him. `None` = nowhere yet, or that screen is gone: then he stands on the taskbar of the main one.
    fox_at: Option<Perch> = None,
    /// The limit above him and the batteries below him are always there, or only while the mouse is near. `None` = always, and on the
    /// taskbar only while the mouse is near.
    fox_numbers: Option<bool> = None,
    /// The pigeon from the panel's sky was caught once: from then on one can choose who looks after the ears. Until then not even the
    /// file mentions it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pigeon_found: bool = false,
    /// The pigeon does it, and it wears its sunglasses.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pigeon: bool = false,
    #[serde(skip_serializing_if = "Clone::clone")]
    pigeon_glasses: bool = true,
    /// Battery on the taskbar itself (9.5): two little posts next to the fox. Needs `floating_fox`.
    taskbar_battery: bool = false,
});

settings!(App {
    /// `None` = not asked yet.
    start_with_windows: Option<bool> = None,
    /// Look for a new version once a week and ask before installing it (10.8).
    updates: bool = true,
    /// Language of the app, for example `pl`. `None` = English until the other tables are finished.
    language: Option<String> = None,
    /// A version the person doesn't want to be asked about again.
    skip_version: Option<String> = None,
});

/// The key of a Bluetooth address in [`Settings::pairs`].
pub fn address_key(address: u64) -> String {
    format!("{address:012X}")
}

/// `None` = there is no file. One that somebody else holds right now is not the same: it's tried again for half a second.
fn read(p: &std::path::Path) -> Result<Option<(Settings, Vec<String>)>, String> {
    let mut tries = 0;
    let bytes = loop {
        match std::fs::read(p) {
            Ok(b) => break b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) if tries >= 10 => return Err(e.to_string()),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
        tries += 1;
    };
    understand(&String::from_utf8_lossy(&bytes)).map(Some)
}

/// The settings in a text, and the places in it that mean nothing to this version, for example a choice that a newer one has.
/// Only those get their default, all the others count.
fn understand(t: &str) -> Result<(Settings, Vec<String>), String> {
    use serde_json::{Map, Value};
    let t = t.trim_start_matches('\u{feff}');
    let e = match serde_json::from_str::<Settings>(t) {
        // A list would do for serde, too.
        Ok(s) if t.trim_start().starts_with('{') => return Ok((s.checked().picked(), vec![])),
        Ok(_) => "not an object".into(),
        Err(e) => e.to_string(),
    };
    let Ok(Value::Object(all)) = serde_json::from_str(t) else { return Err(e) };
    let fits = |v: &Value| serde_json::from_value::<Settings>(v.clone()).is_ok();
    fn at<'a>(whole: &'a mut Value, path: &[String]) -> &'a mut Map<String, Value> {
        path.iter().fold(whole, |v, k| &mut v[k.as_str()]).as_object_mut().expect("only made of objects")
    }
    fn take(from: Map<String, Value>, path: &mut Vec<String>, good: &mut Value, odd: &mut Vec<String>, fits: &dyn Fn(&Value) -> bool) {
        for (k, v) in from {
            at(good, path).insert(k.clone(), v.clone());
            if fits(good) {
                continue;
            }
            path.push(k.clone());
            *at(good, &path[..path.len() - 1]).get_mut(&k).unwrap() = Value::Object(Map::new());
            match v {
                Value::Object(inner) if fits(good) => take(inner, path, good, odd, fits),
                _ => {
                    at(good, &path[..path.len() - 1]).remove(&k);
                    odd.push(path.join("."));
                }
            }
            path.pop();
        }
    }
    let (mut good, mut odd) = (Value::Object(Map::new()), vec![]);
    take(all, &mut vec![], &mut good, &mut odd, &fits);
    serde_json::from_value::<Settings>(good).map(|s| (s.checked().picked(), odd)).map_err(|_| e)
}

/// The folder of the app wasn't there when the settings were loaded.
static AWAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Settings {
    /// Loads the file. A damaged one is kept as `settings.broken.json`, the last good copy is used, and `Some(sentence)` says so (10.6).
    pub fn load() -> (Settings, Option<String>) {
        let p = paths::settings();
        let say = |s: &Settings| crate::words::pick(s.app.language.as_deref());
        let e = match read(&p) {
            Ok(None) => {
                // A folder on a network that isn't there yet looks the same as a new person.
                AWAY.store(!p.parent().is_some_and(|d| d.is_dir()), Relaxed);
                return (Settings::fresh(), None);
            }
            Ok(Some((s, odd))) => {
                if odd.is_empty() {
                    return (s, None);
                }
                // Without the addresses of headphones.
                let odd: Vec<_> = odd.iter().map(|o| if let Some((_, f)) = o.strip_prefix("pairs.").and_then(|r| r.split_once('.')) { format!("pairs.….{f}") } else if o.starts_with("pairs.") { "pairs.…".into() } else { o.clone() }).collect();
                crate::say!("settings", "means nothing to this version: {}", odd.join(", "));
                let _ = std::fs::copy(&p, p.with_extension("broken.json"));
                say(&s);
                return (s, Some(crate::t!("This version doesn't know everything in your settings file. What it doesn't know is back at its default: {}.", odd.join(", "))));
            }
            Err(e) => e,
        };
        crate::say!("settings", "damaged: {e}");
        let _ = std::fs::copy(&p, p.with_extension("broken.json"));
        match read(&p.with_extension("last.json")) {
            Ok(Some((s, _))) => {
                say(&s);
                (s, Some(crate::t!("Your settings file was damaged, so the last good copy is in use.").into()))
            }
            _ => (Settings::fresh(), Some(crate::t!("Your settings file was damaged, so everything is back to how it was at the start.").into())),
        }
    }
    /// What a new person starts with: the defaults, without what is still held back.
    pub fn fresh() -> Settings {
        let mut s = Settings::default();
        s.sound.hush_speakers &= !crate::held::HUSH_SPEAKERS;
        s.pods.leave_with_phone &= !crate::held::LEAVE_WITH_PHONE;
        s
    }
    /// Writes the file and keeps the one before as the last good copy.
    pub fn save(&self) -> std::io::Result<()> {
        let p = paths::settings();
        if AWAY.swap(false, Relaxed) && p.is_file() {
            crate::say!("settings", "the folder came late, so the file from before is kept as well");
            let _ = std::fs::copy(&p, p.with_extension("before.json"));
        }
        if std::fs::read(&p).is_ok_and(|b| serde_json::from_slice::<Settings>(&b).is_ok()) {
            let _ = std::fs::copy(&p, p.with_extension("last.json"));
        }
        paths::write_whole(&p, &self.to_text())
    }
    pub fn to_text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    /// For the button "Load settings": checks a file before anything is taken over (10.5).
    pub fn from_text(t: &str) -> Result<Settings, String> {
        understand(t).map(|s| s.0)
    }
    /// No page offers "today", so nobody has picked it. Only a listening test wrote it, and a file that says so gets what everybody gets.
    fn picked(mut self) -> Settings {
        if self.loud.songs == Songs::Today {
            self.loud.songs = Loud::default().songs;
        }
        self
    }
    /// Brings every number into its sensible range, so a file edited by hand can't do harm.
    pub fn checked(mut self) -> Settings {
        let num = |v: &mut f32, lo: f32, hi: f32, or: f32| *v = if v.is_finite() { v.clamp(lo, hi) } else { or };
        num(&mut self.loud.target, -40.0, -10.0, -24.0);
        num(&mut self.loud.pings_lower, 0.0, 40.0, 8.0);
        num(&mut self.loud.voices_first, 0.0, 30.0, 0.0);
        num(&mut self.loud.night.ceiling, 30.0, 110.0, 65.0);
        self.loud.night.from %= 1440;
        self.loud.night.to %= 1440;
        for o in self.outputs.values_mut() {
            num(&mut o.correction, -40.0, 40.0, 0.0);
            if let Some(c) = &mut o.ceiling {
                num(c, 30.0, 120.0, 85.0);
            }
        }
        for p in self.programs.values_mut() {
            num(&mut p.offset, -40.0, 24.0, 0.0);
        }
        num(&mut self.look.fox_stands, 0.0, 1.0, 0.72);
        if let Some(p) = &mut self.look.fox_at {
            num(&mut p.x, 0.0, 1.0, 0.5);
            num(&mut p.y, 0.0, 1.0, 1.0);
        }
        self.look.pigeon &= self.look.pigeon_found;
        self.pods.card_seconds = self.pods.card_seconds.clamp(2, 60);
        self.pods.nearest = self.pods.nearest.clamp(-100, -30);
        self.pods.low = self.pods.low.map(|v| v.clamp(5, 90));
        num(&mut self.pods.quieter_by, 3.0, 60.0, 20.0);
        for p in self.pairs.values_mut() {
            p.start_volume = p.start_volume.map(|v| v.clamp(2, 100));
            p.low = p.low.map(|v| v.clamp(5, 90));
        }
        self.sound.gentle_start = self.sound.gentle_start.map(|v| v.clamp(2, 100));
        self
    }
    /// Nothing gets louder than this on an output: the person's own level, else a safe one for headphones.
    pub fn highest(&self, id: &str, headphones: bool) -> Option<Db> {
        let o = self.output(id);
        o.ceiling.or((headphones && !o.free).then_some(SAFE))
    }
    pub fn output(&self, id: &str) -> Output {
        self.outputs.get(id).cloned().unwrap_or_default()
    }
    pub fn program(&self, key: &ProgramKey) -> Program {
        self.programs.get(key).cloned().unwrap_or_default()
    }
    /// Loudest start of this pair in percent, or of all headphones.
    pub fn start_volume(&self, address: Option<u64>) -> Option<u8> {
        address.and_then(|a| self.pair(a).start_volume).or(self.sound.gentle_start)
    }
    /// Below this percentage the person wants to be warned about this pair.
    pub fn low(&self, address: u64) -> Option<u8> {
        self.pods.low.map(|l| self.pair(address).low.unwrap_or(l))
    }
    pub fn pair(&self, address: u64) -> Pair {
        self.pairs.get(&address_key(address)).cloned().unwrap_or_default()
    }
    /// Is it night right now, by [`Night`]?
    pub fn night_now(&self, minute: u32) -> bool {
        let n = &self.loud.night;
        n.on && if n.from <= n.to { (n.from..n.to).contains(&minute) } else { minute >= n.from || minute < n.to }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_empty_or_strange_file_still_loads() {
        assert_eq!(Settings::from_text("{}").unwrap(), Settings::default());
        let s = Settings::from_text(r#"{"loud":{"target":-900,"nonsense":3},"pods":{"low":null},"future":[1,2]}"#).unwrap();
        assert_eq!((s.loud.target, s.pods.low, s.loud.guard), (-40.0, None, true));
        assert!(Settings::from_text("{ broken").is_err());
    }
    #[test]
    fn one_strange_choice_costs_only_itself() {
        let t = r#"{"set_up":true,"loud":{"target":-20,"guard":"perhaps","night":{"on":true,"from":"dusk"}},"pods":{"pause":"WhenIBlink","low":15},"outputs":{"a":{"ceiling":80},"b":{"ceiling":"high","correction":3}},"pairs":5}"#;
        let (s, odd) = understand(t).unwrap();
        assert_eq!((s.set_up, s.loud.target, s.loud.guard, s.loud.night.on, s.pods.low), (true, -20.0, true, true, Some(15)));
        assert_eq!((s.loud.night.from, s.pods.pause), (Night::default().from, Pods::default().pause));
        assert_eq!((s.outputs["a"].ceiling, s.outputs["b"].ceiling, s.outputs["b"].correction), (Some(80.0), None, 3.0));
        assert_eq!(odd, ["loud.guard", "loud.night.from", "outputs.b.ceiling", "pairs", "pods.pause"]);
        assert!(understand("[1]").is_err() && understand("7").is_err() && understand("").is_err());
    }
    #[test]
    fn nobody_is_left_with_what_only_a_listening_test_had() {
        let songs = |t: &str| Settings::from_text(t).unwrap().loud.songs;
        assert_eq!(songs(r#"{"loud":{"songs":"today"}}"#), Loud::default().songs);
        assert_eq!(songs(r#"{"loud":{"songs":"steady"}}"#), Songs::Steady);
        assert_eq!(songs(r#"{"loud":{"songs":"today","guard":"perhaps"}}"#), Loud::default().songs, "also in a file with something strange in it");
    }
    #[test]
    fn a_broken_file_never_replaces_the_good_copy() {
        let p = paths::settings();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let mut s = Settings { set_up: true, ..Default::default() };
        s.loud.target = -21.0;
        s.save().unwrap();
        s.save().unwrap();
        // Bytes that are no text, as a broken disk leaves them.
        std::fs::write(&p, [0xFF, 0xFE, 0x00, 0xC3, 0x28]).unwrap();
        let (l, problem) = Settings::load();
        assert!(l.set_up && l.loud.target == -21.0 && problem.is_some());
        l.save().unwrap();
        std::fs::write(&p, "{ broken").unwrap();
        l.save().unwrap();
        assert_eq!(Settings::load(), (l, None));
        assert!(Settings::from_text(&std::fs::read_to_string(p.with_extension("last.json")).unwrap()).unwrap().set_up);
        std::fs::remove_file(&p).unwrap();
        assert_eq!(Settings::load(), (Settings::fresh(), None));
    }
    #[test]
    fn what_is_saved_comes_back() {
        let mut s = Settings::default();
        s.programs.insert(ProgramKey("a.exe|somebody".into()), Program { offset: -3.0, ..Default::default() });
        s.pairs.insert(address_key(0xAABBCCDDEEFF), Pair { name: Some("Mine".into()), ..Default::default() });
        assert_eq!(Settings::from_text(&s.to_text()).unwrap(), s);
        assert_eq!(s.pair(0xAABBCCDDEEFF).name.as_deref(), Some("Mine"));
    }
    #[test]
    fn the_file_keeps_the_secret_until_somebody_has_found_it() {
        let mut s = Settings::default();
        assert!(!s.to_text().contains("pigeon"));
        (s.look.pigeon_found, s.look.pigeon, s.look.pigeon_glasses) = (true, true, false);
        assert_eq!(Settings::from_text(&s.to_text()).unwrap(), s);
        // Nobody gets it by hand who hasn't found it.
        assert!(!Settings::from_text(r#"{"look":{"pigeon":true}}"#).unwrap().look.pigeon);
    }
    #[test]
    fn headphones_end_somewhere_until_somebody_says_no() {
        let mut s = Settings::default();
        assert_eq!((s.highest("a", true), s.highest("a", false)), (Some(SAFE), None));
        s.outputs.insert("a".into(), Output { ceiling: Some(70.0), ..Default::default() });
        assert_eq!((s.highest("a", true), s.highest("a", false)), (Some(70.0), Some(70.0)));
        s.outputs.insert("a".into(), Output { free: true, ..Default::default() });
        assert_eq!((s.highest("a", true), s.highest("b", true)), (None, Some(SAFE)));
    }
    #[test]
    fn night_goes_over_midnight() {
        let mut s = Settings::default();
        s.loud.night.on = true;
        assert!(s.night_now(23 * 60) && s.night_now(60) && !s.night_now(12 * 60) && !s.night_now(7 * 60));
        s.loud.night = Night { on: true, from: 60, to: 120, ..Default::default() };
        assert!(s.night_now(60) && !s.night_now(120) && !s.night_now(0));
    }
}
