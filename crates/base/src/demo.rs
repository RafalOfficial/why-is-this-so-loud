//! Made-up views, so that windows can be built, tested and photographed without sound and without AirPods.
use crate::{Cmd, Settings, hub::*, loud::*, media::*, pods::*, sound::*};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

/// Four programs at 72 dB, as in the agreed look. `t` is the time in seconds and moves the levels.
/// `blast` is how many seconds ago Firefox blasted.
pub fn loud(t: f32, loudness: f32, blast: Option<f32>) -> LoudView {
    let programs = [("Fortnite", 87.0, 5.0, 1.7, true), ("Discord", 66.0, 4.0, 2.6, false), ("Firefox", 78.0, 3.0, 2.1, false), ("Spotify", 82.0, 2.5, 3.1, false)]
        .iter()
        .enumerate()
        .map(|(i, (name, raw, wave, f, game))| {
            let on = i == 2 && blast.is_some_and(|b| b < 0.95);
            let raw = if on { 104.0 } else { *raw };
            let live_raw = raw + wave * (0.6 * (t * f + i as f32 * 2.0).sin() + 0.4 * (t * f * 2.7 + i as f32).sin());
            let turned = (loudness - raw).min(0.0);
            ProgramView {
                key: ProgramKey(format!("{}.exe", name.to_lowercase())),
                name: name.to_string(),
                playing: true,
                would_be: Some(raw),
                is: Some(raw + turned),
                live_raw,
                live: (live_raw + turned).min(loudness + 1.0),
                turned,
                game: *game,
                caught: (i == 2).then_some(blast).flatten().and_then(|b| Instant::now().checked_sub(Duration::from_secs_f32(b))),
                ..Default::default()
            }
        })
        .collect();
    LoudView {
        on: true,
        output: Some(OutputView {
            id: "demo-airpods".into(),
            name: "AirPods Pro".into(),
            headphones: true,
            volume: 0.62,
            loudness,
            target: -24.0,
            quietest: 21.0,
            loudest: 92.0,
            ceiling: Some(85.0),
            limit: Some(loudness),
            ..Default::default()
        }),
        programs,
        caught: [(CaughtKind::Blast, "Firefox", 104.0, 40), (CaughtKind::FirstSound, "Steam", 97.0, 3_900), (CaughtKind::Blast, "Discord", 91.0, 90_000)]
            .iter()
            .map(|(kind, name, would_be, ago)| Caught {
                at: SystemTime::now() - Duration::from_secs(*ago),
                program: ProgramKey(format!("{}.exe", name.to_lowercase())),
                name: name.to_string(),
                kind: *kind,
                would_be: *would_be,
                kept_at: loudness,
            })
            .collect(),
        week: Week { stomps: 43, worst: Some(("Firefox".into(), 17.0)), hours: 31.0, average: Some(71.0), by_program: vec![("Firefox".into(), 29), ("Fortnite".into(), 11), ("Discord".into(), 3)] },
        ..Default::default()
    }
}

pub const PAIR: u64 = 0x0011_2233_4455;

pub fn pods() -> PodsView {
    let b = |percent, charging| Some(Battery { percent, charging, at: SystemTime::now(), exact: false });
    PodsView {
        radio: Radio::On,
        pairs: vec![PairView {
            address: PAIR,
            name: "AirPods Pro".into(),
            model: "AirPods Pro 3".into(),
            shape: Shape::Buds,
            colour: Some(0),
            left: b(80, false),
            right: b(70, false),
            case: b(60, false),
            whole: None,
            ears: Ears { left: Some(true), right: Some(true) },
            in_case: false,
            lid_open: None,
            doing: Doing::Playing,
            sure: Sure::Certain,
            heard: Some(SystemTime::now()),
            signal: Some(-48),
            minutes_left: None,
        }],
        nearby: 1,
        last_advert: Some(SystemTime::now()),
        restarts: 0,
    }
}

pub fn sound(connected: bool) -> SoundView {
    let end = |id: &str, name: &str, device: &str, address, default| Endpoint { id: id.into(), name: name.into(), device: device.into(), address, headphones: address.is_some(), default, default_calls: default };
    SoundView {
        outputs: vec![end("demo-airpods", "Headphones (AirPods Pro)", "AirPods Pro", Some(PAIR), connected), end("demo-speakers", "Speakers (Realtek Audio)", "Realtek Audio", None, !connected)],
        mics: vec![end("demo-mic", "Microphone (Desk Microphone)", "Desk Microphone", None, true)],
        headsets: vec![Headset { address: PAIR, name: "AirPods Pro".into(), vendor: 0x004C, product: 0x2027, connected, ready: connected, battery: None, call_mode: Some(true) }],
        bluetooth_on: Some(true),
        ..Default::default()
    }
}

pub fn media() -> MediaView {
    MediaView {
        players: vec![Player { app: "Spotify.exe".into(), name: "Spotify".into(), title: "A song".into(), artist: "Somebody".into(), playing: true, can_skip: true }],
        ..Default::default()
    }
}

/// A made-up app behind the windows. Commands are remembered in `sent`, and the few that change what one sees also do that.
pub struct Made {
    pub start: Instant,
    pub loudness: Cell<f32>,
    pub blast: Cell<Option<Instant>>,
    pub connected: Cell<bool>,
    pub settings: RefCell<Arc<Settings>>,
    pub app: RefCell<AppView>,
    pub sent: RefCell<Vec<Cmd>>,
    /// Stops the clock of the levels, for pictures that are the same every time.
    pub still: Cell<Option<f32>>,
}
impl Default for Made {
    fn default() -> Self {
        let mut s = Settings { set_up: true, ..Default::default() };
        s.outputs.insert("demo-airpods".into(), crate::settings::Output { name: "AirPods Pro".into(), ceiling: Some(85.0), ..Default::default() });
        Made {
            start: Instant::now(),
            loudness: Cell::new(72.0),
            blast: Cell::new(None),
            connected: Cell::new(true),
            settings: RefCell::new(Arc::new(s)),
            app: RefCell::new(AppView { version: "1.0.0".into(), starts_with_windows: true, checks: checks(), cpu: 0.4, memory: 14.0, ..Default::default() }),
            sent: RefCell::new(vec![]),
            still: Cell::new(None),
        }
    }
}
fn checks() -> Vec<Check> {
    let c = |what: &str, health, text: &str| Check { what: what.into(), health, text: text.into(), fix: None };
    vec![
        c("Your limit", Health::Good, "Works on this output: AirPods Pro."),
        c("Bluetooth", Health::Good, "On, and it hears your AirPods."),
        Check { fix: Some(("Open Windows' page".into(), Cmd::App(AppCmd::WindowsPage("ms-settings:sound")))), ..c("Spatial sound", Health::Hint, "Dolby Atmos is on. Some games hide their level then, and the fox can't hear them.") },
        c("Shortcuts", Health::Good, "All of them work."),
    ]
}
impl Hub for Made {
    fn loud(&self) -> Arc<LoudView> {
        let t = self.still.get().unwrap_or(self.start.elapsed().as_secs_f32());
        let mut v = loud(t, self.loudness.get(), self.blast.get().map(|b| b.elapsed().as_secs_f32()));
        // Exactly the same moment in every view, as in the real app: a new one means a new blast.
        v.programs[2].caught = self.blast.get();
        Arc::new(v)
    }
    fn pods(&self) -> Arc<PodsView> {
        Arc::new(pods())
    }
    fn sound(&self) -> Arc<SoundView> {
        Arc::new(sound(self.connected.get()))
    }
    fn media(&self) -> Arc<MediaView> {
        Arc::new(media())
    }
    fn app(&self) -> Arc<AppView> {
        Arc::new(self.app.borrow().clone())
    }
    fn settings(&self) -> Arc<Settings> {
        self.settings.borrow().clone()
    }
    fn change(&self, f: &mut dyn FnMut(&mut Settings)) {
        let mut s = (**self.settings.borrow()).clone();
        f(&mut s);
        *self.settings.borrow_mut() = Arc::new(s.checked());
    }
    fn send(&self, cmd: Cmd) {
        match &cmd {
            Cmd::Loud(LoudCmd::Loudness(l)) => self.loudness.set(l.clamp(21.0, 85.0)),
            Cmd::Loud(LoudCmd::Step(n)) => self.loudness.set((self.loudness.get() + *n as f32 * 1.5).clamp(21.0, 85.0)),
            Cmd::Sound(SoundCmd::Connect(_)) => self.connected.set(true),
            Cmd::Sound(SoundCmd::Disconnect(_)) => self.connected.set(false),
            Cmd::App(AppCmd::ToggleHeadphones(_)) => self.connected.set(!self.connected.get()),
            _ => {}
        }
        self.sent.borrow_mut().push(cmd);
    }
}
