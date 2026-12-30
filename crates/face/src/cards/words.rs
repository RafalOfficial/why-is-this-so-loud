//! What cards and notes say. Short sentences, no jargon, no blame.
use super::big::{About, Link};
use base::{
    Cmd, Hub, Settings,
    hub::{AppCmd, Show, Update},
    loud::CaughtKind,
    pods::{Battery, Doing, PairView, Part, Shape as Form, Sure},
    settings::MyMic,
    sound::{Drop, Endpoint, SoundCmd, SoundView, Why},
    t,
};
use std::time::{Duration, SystemTime};

/// "3 h ago", when a value is older than a few minutes.
pub fn old(at: SystemTime, now: SystemTime) -> Option<String> {
    let m = now.duration_since(at).unwrap_or(Duration::ZERO).as_secs() / 60;
    match m {
        0..5 => None,
        5..60 => Some(t!("{} min ago", m)),
        60..1440 => Some(t!("{} h ago", m / 60)),
        1440..2880 => Some(t!("1 day ago").into()),
        _ => Some(t!("{} days ago", m / 1440)),
    }
}

/// A battery for screen readers.
pub fn battery(b: Option<&Battery>) -> String {
    match b {
        None => t!("not known").into(),
        Some(b) if b.percent == 0 && !b.exact => t!("under 10 percent").into(),
        Some(b) if b.charging => t!("about {} percent, charging", b.percent),
        Some(b) => t!("about {} percent", b.percent),
    }
}

/// The person's own microphone, if it stays theirs.
pub fn own_mic<'a>(sound: &'a SoundView, set: &Settings) -> Option<&'a Endpoint> {
    if set.sound.my_mic != MyMic::Keep {
        return None;
    }
    let picked = set.sound.mic.as_ref().and_then(|id| sound.mics.iter().find(|m| m.id == *id));
    picked.or_else(|| sound.mics.iter().find(|m| m.default && m.address.is_none()))
}
/// The short name of an output or microphone.
pub fn short(e: &Endpoint) -> &str {
    if e.device.trim().is_empty() { &e.name } else { &e.device }
}
/// What a pair is called, wherever its name can be found.
pub fn name(hub: &dyn Hub, address: u64) -> String {
    let (p, s) = (hub.pods(), hub.sound());
    // The person's own name comes first, also for headphones of other makers.
    if let Some(mine) = hub.settings().pair(address).name.filter(|n| !n.trim().is_empty()) {
        return mine;
    }
    let known = p.pairs.iter().find(|p| p.address == address).map(|p| p.name.clone());
    let known = known.or_else(|| s.headsets.iter().find(|h| h.address == address).map(|h| h.name.clone()));
    known.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| t!("Headphones").into())
}

// ---- the big card ----

/// The line below the name.
pub fn state(about: &About, link: &Link, pair: Option<&PairView>, sound: &SoundView, set: &Settings) -> String {
    match (about, link) {
        (About::New(_), _) => t!("New here. Use them on this PC?").into(),
        (_, Link::Failed(_)) => t!("That didn't work").into(),
        (_, Link::On { .. }) => match own_mic(sound, set) {
            Some(m) => t!("{} stays your microphone", short(m)),
            None => t!("Ready to play").into(),
        },
        (_, Link::Going { .. }) => t!("This takes a few seconds").into(),
        _ => {
            let Some(p) = pair else { return t!("Right next to you").into() };
            // Headphones have no case to be taken out of.
            let near = if matches!(about, About::Out(_)) && p.shape == Form::Buds { t!("Just taken out") } else { t!("Right next to you") };
            let worn = p.ears.left == Some(true) || p.ears.right == Some(true);
            match p.doing {
                _ if p.sure == Sure::Several => t!("Several pairs are close by").into(),
                Doing::Call => t!("In a call on another device").into(),
                // In the case the message says "playing" also when nothing plays.
                Doing::Playing if worn && !p.in_case => t!("Playing on another device").into(),
                Doing::Playing | Doing::Idle => t!("Connected to another device").into(),
                Doing::Free | Doing::Unknown => near.into(),
            }
        }
    }
}
/// How to set up a new pair.
pub fn steps() -> &'static str {
    t!("Hold the button on the case until its light blinks. Then pick them in the window of Windows that just opened.")
}

// ---- the small notes ----

/// What the button of a note does.
#[derive(Clone, Debug)]
pub enum Act {
    Send(Cmd),
    /// Connects this pair. The note stays and says how it goes.
    Connect(u64),
    /// This microphone, by its id, is the person's own, now and later.
    OwnMic(String),
}

/// How the first line is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Title,
    /// In big letters of dots.
    Dots,
    /// A whole sentence in ordinary letters.
    Plain,
}

#[derive(Clone, Debug, Default)]
pub struct Say {
    pub title: String,
    pub body: String,
    pub way: Way,
    pub button: Option<(String, Act)>,
}
impl Say {
    fn new(title: impl Into<String>, body: impl Into<String>) -> Say {
        Say { title: title.into(), body: body.into(), ..Default::default() }
    }
    fn with(mut self, label: &str, a: Act) -> Say {
        self.button = Some((label.into(), a));
        self
    }
    fn dots(mut self) -> Say {
        self.way = Way::Dots;
        self
    }
    /// Sentences from elsewhere: the first one is what matters, the rest explains it.
    fn sentences(t: &str) -> Say {
        let t = t.trim();
        let (first, rest) = t.split_once(". ").unwrap_or((t, ""));
        // A dot at the end of a title looks like a mistake.
        let title = if rest.is_empty() { first.strip_suffix('.').unwrap_or(first) } else { first };
        if title.chars().count() > 54 { Say { way: Way::Plain, ..Say::new(t, "") } } else { Say::new(title, rest) }
    }
    /// All of it in one sentence for screen readers.
    pub fn aloud(&self) -> String {
        if self.body.is_empty() { self.title.clone() } else { format!("{}. {}", self.title.trim_end_matches('.'), self.body) }
    }
    pub fn letters(&self) -> usize {
        self.title.chars().count() + self.body.chars().count()
    }
}

fn low(parts: &[(Part, u8)]) -> String {
    // The buds only say full tens: 0 means that less than 10 are left.
    let p = |v: &u8| if *v == 0 { t!("under 10%").to_string() } else { format!("{v}%") };
    match parts {
        [(Part::Left, a), (Part::Right, b), ..] | [(Part::Right, b), (Part::Left, a), ..] if a == b => t!("Both buds: {} left", p(a)),
        [(Part::Left, a), (Part::Right, b), ..] | [(Part::Right, b), (Part::Left, a), ..] => t!("Left bud {}, right bud {}", p(a), p(b)),
        [(part, v), ..] => match part {
            Part::Left => t!("Left bud: {} left", p(v)),
            Part::Right => t!("Right bud: {} left", p(v)),
            Part::Case => t!("Case: {} left", p(v)),
            Part::Whole => t!("Battery: {} left", p(v)),
        },
        [] => t!("The battery is low").into(),
    }
}

fn dropped(d: &Drop) -> Say {
    let title = match d.ms {
        // It hasn't come back yet.
        None => t!("The sound stopped").into(),
        Some(ms) if ms >= 1000 => t!("The sound was gone for {} s", (ms as f32 / 1000.0).round() as u32),
        _ => t!("The sound was gone for a moment").to_string(),
    };
    let body = match &d.why {
        Why::Battery(0) => t!("The battery is almost empty.").into(),
        Why::Battery(p) => t!("The battery is at {}%.", p),
        Why::Microphone(who) => t!("{} opened the microphone of your headphones.", who),
        Why::WeakSignal(_) => t!("The signal is weak. Moving closer to the PC helps.").into(),
        Why::Gone => t!("{} went to another device or to sleep.", d.headset),
        Why::SoundSystem => t!("Windows' sound system stopped for a moment.").into(),
        Why::Unknown => t!("The reason isn't clear. If it happens again, Fix sound may help.").into(),
    };
    let s = Say::new(title, body);
    let help = d.why == Why::Unknown || d.ms.is_none() && matches!(d.why, Why::Microphone(_) | Why::WeakSignal(_) | Why::SoundSystem);
    if help { s.with(t!("Fix sound"), Act::Send(Cmd::Sound(SoundCmd::Fix))) } else { s }
}

pub fn note(what: &Show, hub: &dyn Hub) -> Say {
    match what {
        Show::Connected(a) => Say::new(t!("{} connected", name(hub, *a)), ""),
        Show::Disconnected(a) => {
            let s = hub.sound();
            let now = s.outputs.iter().find(|o| o.default && o.address != Some(*a)).map(|o| t!("The sound plays on {} now.", short(o)));
            Say::new(t!("{} disconnected", name(hub, *a)), now.unwrap_or_default())
        }
        Show::Moved(a) => Say::new(t!("{} moved to another device", name(hub, *a)), "").with(t!("Bring them back"), Act::Connect(*a)),
        Show::ConnectFailed(a, why) => {
            let why = if why.trim().is_empty() { t!("They didn't answer this time.") } else { why };
            Say::new(t!("{} didn't connect", name(hub, *a)), why).with(t!("Try again"), Act::Connect(*a))
        }
        Show::BatteryLow { address, parts } => Say::new(low(parts), name(hub, *address)),
        Show::BatteryFull(a) => Say::new(t!("Fully charged"), name(hub, *a)),
        Show::Uneven { part, .. } => {
            let which = match part {
                Part::Left => t!("The left bud runs down faster"),
                Part::Right => t!("The right bud runs down faster"),
                _ => t!("One battery runs down faster"),
            };
            Say::new(which, t!("Maybe it doesn't charge well. Wiping its metal contacts often helps."))
        }
        Show::CallQuality { program, offer_mic } => {
            let s = Say::new(t!("{} switched to call quality", program), t!("It's using the microphone of your headphones."));
            let sound = hub.sound();
            // The offer can be an id or a name.
            let own = offer_mic.as_ref().and_then(|o| sound.mics.iter().find(|m| m.id == *o).or(sound.mics.iter().find(|m| m.device == *o || m.name == *o)));
            match own {
                Some(m) => s.with(t!("Use my own microphone"), Act::OwnMic(m.id.clone())),
                None => s,
            }
        }
        Show::Dropped(d) => dropped(d),
        Show::Fixed { text, ok } if text.trim().is_empty() => Say::new(if *ok { t!("The sound is back") } else { t!("That didn't help") }, ""),
        Show::Fixed { text, .. } => Say::sentences(text),
        Show::SoundSystemGone => Say::new(t!("Windows' sound system stopped"), t!("All outputs are gone. Restart the PC if they don't come back.")),
        Show::OutputChanged { name } => Say::new(name.as_str(), ""),
        Show::Volume { loudness, muted, ceiling, asked, .. } => match (muted, ceiling) {
            (true, _) => Say::new(t!("Muted"), "").dots(),
            // Our own "louder" is at the end of the scale. Windows' volume only lets the quiet ones come up.
            (_, true) if *asked => Say::new(t!("Limit {} dB", loudness.round() as i32), t!("That's your highest level.")).dots(),
            (_, true) => Say::new(t!("Limit {} dB", loudness.round() as i32), t!("Quiet programs still get louder.")).dots(),
            _ if *asked => Say::new(t!("Limit {} dB", loudness.round() as i32), "").dots(),
            _ => Say::new(t!("About {} dB", loudness.round() as i32), "").dots(),
        },
        Show::MicMuted(off) => {
            let sound = hub.sound();
            let which = sound.mics.iter().find(|m| m.default).map(|m| short(m).to_string()).unwrap_or_default();
            Say::new(if *off { t!("Microphone muted") } else { t!("Microphone on") }, which)
        }
        Show::Caught(c) => {
            let (was, now) = (c.would_be.round() as i32, c.kept_at.round() as i32);
            let kept = || t!("It would have hit about {} dB. It stayed at about {}.", was, now);
            match c.kind {
                CaughtKind::Blast => Say::new(t!("{} got too loud", c.name), kept()),
                CaughtKind::FirstSound => Say::new(t!("{} started too loud", c.name), kept()),
                CaughtKind::VolumeJump => Say::new(t!("The volume jumped by itself"), t!("It's back at about {} dB.", now)),
            }
        }
        Show::Update(v) => {
            let news = match &hub.app().update {
                Update::There { news, .. } => news.first().cloned().unwrap_or_default(),
                _ => String::new(),
            };
            Say::new(t!("Version {} is ready", v), news).with(t!("Install"), Act::Send(Cmd::App(AppCmd::InstallUpdate)))
        }
        Show::Several => Say::new(t!("Several AirPods nearby"), t!("Nobody can tell which are yours, so nothing happens by itself.")),
        Show::Say(s) => Say::sentences(s),
        // These have the big card.
        Show::Case(a) | Show::AskConnect(a) => Say::new(name(hub, *a), ""),
        Show::NewPair(m) => Say::new(m.as_str(), ""),
    }
}
/// While the button of a note connects.
pub fn connecting(hub: &dyn Hub, a: u64) -> Say {
    Say::new(name(hub, a), t!("This takes a few seconds"))
}
