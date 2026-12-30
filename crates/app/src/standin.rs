//! Made-up parts: a PC with speakers, a microphone, one pair of AirPods, a player, a game and a browser. They make no sound and touch
//! nothing, but react like the real ones: connecting takes a moment, the output follows, a pause is remembered.
//! The test door moves them with [`poke`].
use crate::parts::Part;
use base::{Event, Settings, Tell, demo, loud::*, media::*, pods::*, sound::*};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

struct State {
    connected: bool,
    /// The person or a program picked the speakers although the headphones are there.
    speakers: bool,
    battery: (u8, u8, u8),
    ears: Ears,
    in_case: bool,
    lid_open: Option<bool>,
    doing: Doing,
    sure: Sure,
    radio: bool,
    loudness: f32,
    limit: f32,
    /// Windows' own, 0 to 1.
    volume: f32,
    muted: bool,
    hush: bool,
    resting: bool,
    mic_muted: bool,
    call: Option<String>,
    /// Spotify plays, we paused it, the game makes a sound.
    playing: bool,
    ours: bool,
    game: bool,
    quiet: BTreeMap<ProgramKey, (bool, f32)>,
    clip: Option<Clip>,
    awake: bool,
    /// The output goes down by this many dB when we quit.
    handed: f32,
    /// Until then a voice program holds a slider.
    held: Option<Instant>,
    /// The speakers are silent for a moment, because we muted them.
    hushed: bool,
}
struct Made {
    s: Mutex<State>,
    tell: Mutex<Option<Tell>>,
    began: Instant,
}
fn made() -> &'static Made {
    static M: OnceLock<Made> = OnceLock::new();
    M.get_or_init(|| Made {
        s: Mutex::new(State {
            connected: false,
            speakers: false,
            battery: (80, 70, 60),
            ears: Ears::default(),
            in_case: true,
            lid_open: Some(false),
            doing: Doing::Free,
            sure: Sure::Likely,
            radio: true,
            loudness: 72.0,
            limit: 72.0,
            volume: 0.62,
            muted: false,
            hush: false,
            resting: false,
            mic_muted: false,
            call: None,
            playing: true,
            ours: false,
            game: false,
            quiet: BTreeMap::new(),
            clip: None,
            awake: false,
            handed: 0.0,
            held: None,
            hushed: false,
        }),
        tell: Mutex::new(None),
        began: Instant::now(),
    })
}
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut made().s.lock().unwrap_or_else(|e| e.into_inner()))
}
fn tell(e: Event) {
    let t = made().tell.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(t) = t {
        t(e)
    }
}
fn known(t: Tell) {
    made().tell.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(t);
}
fn later(ms: u64, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("made up".into()).spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        f()
    });
}

pub struct Loud;
pub struct Pods;
pub struct Sound;
pub struct Media;
macro_rules! start {
    ($($n:ident)*) => { $(impl $n { pub fn start(_: Arc<Settings>, tell: Tell) -> $n { known(tell); $n } })* };
}
start!(Loud Pods Sound Media);

impl Part<LoudView, LoudCmd> for Loud {
    fn view(&self) -> Arc<LoudView> {
        with(|s| {
            let mut v = demo::loud(made().began.elapsed().as_secs_f32(), s.loudness, None);
            for p in &mut v.programs {
                p.playing = match p.name.as_str() {
                    "Spotify" => s.playing,
                    "Fortnite" => s.game,
                    _ => false,
                };
                if let Some((muted, lower)) = s.quiet.get(&p.key) {
                    p.muted = *muted;
                    p.turned -= lower;
                }
            }
            let headphones = s.connected && !s.speakers;
            if let Some(o) = &mut v.output {
                o.muted = s.muted || s.hushed && o.id == "demo-speakers";
                (o.volume, o.limit) = (s.volume, Some(s.limit));
                o.headphones = headphones;
                if !headphones {
                    (o.id, o.name) = ("demo-speakers".into(), "Speakers".into());
                }
            }
            v.hush = s.hush;
            v.resting = s.resting;
            v.on = !s.resting;
            Arc::new(v)
        })
    }
    fn send(&self, cmd: LoudCmd) {
        let down = with(|s| {
            let mut down = 0.0;
            match cmd {
                // The limit moves, and Windows' volume is always high enough here.
                LoudCmd::Loudness(l) => (s.limit, s.loudness) = (l.clamp(21.0, 85.0), l.clamp(21.0, 85.0)),
                LoudCmd::Step(n) => {
                    s.limit = (s.loudness + n as f32 * 2.0).clamp(21.0, 85.0);
                    s.loudness = s.limit;
                }
                LoudCmd::MuteOutput(m) => s.muted = m,
                LoudCmd::Hush(h) => s.hush = h,
                // The output goes down before the sliders go back, and up again afterwards.
                LoudCmd::Rest if !s.resting => {
                    down = s.handed;
                    (s.resting, s.loudness) = (true, s.loudness - down);
                }
                LoudCmd::Resume if s.resting => (s.resting, s.loudness) = (false, s.loudness + s.handed),
                LoudCmd::MuteProgram(k, m) => s.quiet.entry(k).or_default().0 = m,
                LoudCmd::Lower(k, by) => s.quiet.entry(k).or_default().1 = by.unwrap_or(0.0),
                _ => {}
            }
            down
        });
        if down > 0.5 {
            tell(Event::Loud(LoudEvent::HandedBack { down }));
        }
        tell(Event::Loud(LoudEvent::Changed));
    }
    fn stop(self: Box<Self>) {
        base::say!("made up", "every slider is back");
        let down = with(|s| s.handed);
        if down > 0.5 {
            tell(Event::Loud(LoudEvent::HandedBack { down }));
        }
    }
}

impl Part<PodsView, PodsCmd> for Pods {
    fn view(&self) -> Arc<PodsView> {
        with(|s| {
            let b = |percent| Some(Battery { percent, charging: s.in_case, at: SystemTime::now(), exact: false });
            let mut v = demo::pods();
            let p = &mut v.pairs[0];
            (p.left, p.right, p.case) = (b(s.battery.0), b(s.battery.1), b(s.battery.2));
            (p.ears, p.in_case, p.lid_open, p.doing, p.sure) = (s.ears, s.in_case, s.lid_open, s.doing, s.sure);
            v.radio = if s.radio { Radio::On } else { Radio::Off };
            Arc::new(v)
        })
    }
    fn send(&self, cmd: PodsCmd) {
        if let PodsCmd::WePlay { playing, .. } = cmd {
            with(|s| s.doing = if playing { Doing::Playing } else { Doing::Idle });
            tell(Event::Pods(PodsEvent::Changed));
        }
    }
    fn stop(self: Box<Self>) {}
}

fn default_output(s: &State) -> &'static str {
    if s.connected && !s.speakers { "demo-airpods" } else { "demo-speakers" }
}
/// Does something to the outputs, and reports it the way Windows would.
fn move_output(asked: bool, f: impl FnOnce(&mut State)) {
    let (from, to) = with(|s| {
        let from = default_output(s);
        f(s);
        (from, default_output(s))
    });
    if from != to {
        tell(Event::Sound(SoundEvent::OutputChanged { from: Some(from.into()), to: to.into(), asked }));
    }
    tell(Event::Sound(SoundEvent::Changed));
    tell(Event::Loud(LoudEvent::Changed));
}
fn connect(asked: bool) {
    move_output(true, |s| (s.connected, s.speakers) = (true, false));
    tell(Event::Sound(SoundEvent::Connected { address: demo::PAIR, asked }));
}
fn disconnect(how: Ended) {
    move_output(false, |s| (s.connected, s.call) = (false, None));
    tell(Event::Sound(SoundEvent::Disconnected { address: demo::PAIR, asked: how == Ended::Us }));
    later(1000, move || tell(Event::Sound(SoundEvent::Ended { address: demo::PAIR, how })));
}
impl Part<SoundView, SoundCmd> for Sound {
    fn view(&self) -> Arc<SoundView> {
        with(|s| {
            let mut v = demo::sound(s.connected);
            if !s.connected {
                v.outputs.remove(0);
            }
            for o in &mut v.outputs {
                o.default = o.id == default_output(s);
                o.default_calls = o.default;
            }
            v.mic_muted = s.mic_muted;
            v.hushed = s.hushed.then(|| "demo-speakers".to_string()).into_iter().collect();
            v.bluetooth_on = Some(s.radio);
            v.in_call_quality = s.call.clone().map(|p| (demo::PAIR, ProgramKey(format!("{}.exe", p.to_lowercase())), p));
            Arc::new(v)
        })
    }
    fn send(&self, cmd: SoundCmd) {
        match cmd {
            SoundCmd::Connect(_) => later(300, || if with(|s| s.radio) { connect(true) } else { tell(Event::Sound(SoundEvent::ConnectFailed(demo::PAIR, "Bluetooth is off.".into()))) }),
            SoundCmd::Disconnect(_) => later(150, || disconnect(Ended::Us)),
            SoundCmd::Output(id) => move_output(true, |s| s.speakers = id == "demo-speakers"),
            SoundCmd::NextOutput => move_output(true, |s| s.speakers = !s.speakers),
            SoundCmd::MuteMic(m) => {
                with(|s| s.mic_muted = m);
                tell(Event::Sound(SoundEvent::Changed));
            }
            SoundCmd::Bluetooth(on) => {
                with(|s| s.radio = on);
                tell(Event::Sound(SoundEvent::Changed));
            }
            SoundCmd::Fix => later(400, || tell(Event::Sound(SoundEvent::Fixed { step: 1, ok: true }))),
            _ => {}
        }
    }
    fn stop(self: Box<Self>) {
        while HANGS.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}
/// For tests: the made-up sound part doesn't end any more.
pub static HANGS: AtomicBool = AtomicBool::new(false);
/// A made-up voice program still holds a slider, also after everything has ended.
#[cfg_attr(not(feature = "lab"), allow(dead_code))]
pub fn holds() -> bool {
    with(|s| s.held.is_some_and(|t| Instant::now() < t))
}

impl Part<MediaView, MediaCmd> for Media {
    fn view(&self) -> Arc<MediaView> {
        with(|s| {
            let mut v = demo::media();
            v.players[0].playing = s.playing;
            v.clip = s.clip;
            v.awake = s.awake;
            Arc::new(v)
        })
    }
    fn send(&self, cmd: MediaCmd) {
        let event = with(|s| match cmd {
            MediaCmd::Pause(_) => {
                let was = std::mem::replace(&mut s.playing, false);
                s.ours |= was;
                Some(MediaEvent::PausedByUs(was as usize))
            }
            MediaCmd::Resume => {
                let go = std::mem::take(&mut s.ours);
                s.playing |= go;
                Some(MediaEvent::ResumedByUs(go as usize))
            }
            MediaCmd::Forget => {
                s.ours = false;
                None
            }
            MediaCmd::PlayPause => {
                s.playing = !s.playing;
                s.ours = false;
                Some(MediaEvent::Changed)
            }
            MediaCmd::Play => {
                s.playing = true;
                Some(MediaEvent::Changed)
            }
            MediaCmd::Clip(c) => {
                s.clip = c;
                Some(MediaEvent::Changed)
            }
            MediaCmd::KeepAwake(id) => {
                s.awake = id.is_some();
                Some(MediaEvent::Changed)
            }
            _ => None,
        });
        if let Some(e) = event {
            tell(Event::Media(e));
            tell(Event::Loud(LoudEvent::Changed));
        }
    }
    fn stop(self: Box<Self>) {}
}

/// Moves the made-up PC: `case-open`, `out left`, `in both`, `gone`, `battery 10 20 60`, `playing off` and so on.
#[cfg_attr(not(feature = "lab"), allow(dead_code))]
pub fn poke(what: &str) -> Result<(), String> {
    let mut words = what.split_whitespace();
    let (verb, rest) = (words.next().unwrap_or_default(), words.collect::<Vec<_>>());
    let on = rest.first() != Some(&"off");
    let pods = |e| tell(Event::Pods(e));
    match verb {
        "case-open" => {
            with(|s| (s.in_case, s.lid_open) = (true, Some(true)));
            pods(PodsEvent::CaseOpened(demo::PAIR));
        }
        "case-close" => {
            with(|s| s.lid_open = Some(false));
            pods(PodsEvent::CaseClosed(demo::PAIR));
        }
        "taken-out" => {
            with(|s| s.in_case = false);
            pods(PodsEvent::TakenOut(demo::PAIR));
        }
        "in" | "out" => {
            let sides = rest.first().copied().unwrap_or("both");
            let (before, now) = with(|s| {
                let before = s.ears;
                let v = Some(verb == "in");
                if sides != "right" {
                    s.ears.left = v;
                }
                if sides != "left" {
                    s.ears.right = v;
                }
                s.in_case = false;
                (before, s.ears)
            });
            pods(PodsEvent::Ears { address: demo::PAIR, before, now });
        }
        "battery" => {
            let n: Vec<u8> = rest.iter().filter_map(|x| x.parse().ok()).collect();
            if let [l, r, c] = n[..] {
                with(|s| s.battery = (l, r, c));
                pods(PodsEvent::Changed);
            } else {
                return Err("battery LEFT RIGHT CASE".into());
            }
        }
        "low" => pods(PodsEvent::BatteryLow { address: demo::PAIR, parts: vec![(base::pods::Part::Left, 10)] }),
        "doing" => {
            let d = match rest.first().copied() {
                Some("free") => Doing::Free,
                Some("idle") => Doing::Idle,
                Some("playing") => Doing::Playing,
                Some("call") => Doing::Call,
                _ => Doing::Unknown,
            };
            with(|s| s.doing = d);
            pods(PodsEvent::Changed);
        }
        "sure" => {
            let v = match rest.first().copied() {
                Some("certain") => Sure::Certain,
                Some("likely") => Sure::Likely,
                Some("several") => Sure::Several,
                _ => Sure::No,
            };
            with(|s| s.sure = v);
            pods(PodsEvent::Changed);
        }
        "connected" => connect(on && rest.first() == Some(&"asked")),
        "gone" => disconnect(if rest.first() == Some(&"windows") { Ended::Windows } else { Ended::Headset }),
        "playing" => {
            with(|s| s.playing = on);
            tell(Event::Media(MediaEvent::Changed));
            tell(Event::Loud(LoudEvent::Changed));
        }
        "game" => {
            with(|s| s.game = on);
            tell(Event::Loud(LoudEvent::Changed));
        }
        "call" => {
            with(|s| s.call = on.then(|| "Discord".into()));
            tell(Event::Sound(if on { SoundEvent::CallQuality(demo::PAIR, "Discord".into()) } else { SoundEvent::CallQualityOver(demo::PAIR) }));
        }
        // The person turns Windows' own volume. At the limit nothing gets louder by it.
        "windows-volume" => {
            let to = rest.first().and_then(|n| n.parse().ok()).ok_or("to what?")?;
            let from = with(|s| std::mem::replace(&mut s.volume, to));
            tell(Event::Loud(LoudEvent::Volume { from, to, by: By::Person }));
            tell(Event::Loud(LoudEvent::Changed));
        }
        "volume" => tell(Event::Loud(LoudEvent::Volume { from: 0.5, to: 0.55, by: By::Person })),
        // As the real one: what the person has muted already isn't ours.
        "hush-speakers" => {
            with(|s| s.hushed = rest.first() == Some(&"on") && !s.muted);
            tell(Event::Loud(LoudEvent::Volume { from: 0.5, to: 0.5, by: By::Person }));
            tell(Event::Sound(SoundEvent::Changed));
        }
        "holds" => with(|s| s.held = rest.first().and_then(|n| n.parse().ok()).and_then(|n| Instant::now().checked_add(Duration::from_secs(n)))),
        "hands-back" => with(|s| s.handed = rest.first().and_then(|n| n.parse().ok()).unwrap_or(12.0)),
        _ => return Err(format!("{verb}?")),
    }
    Ok(())
}
