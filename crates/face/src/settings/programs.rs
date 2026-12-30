//! The mixer: who plays, how loud, and what the person wants differently for one of them.
use super::{
    Now, icons, marks,
    parts::{GAP, HINT, LABEL, PAD, between, climb, link, note, note_link, notices, push_in, push_wide, topic, waits_choice},
};
use base::{
    Cmd, Hub, Settings,
    hub::Page,
    loud::{LoudCmd, LoudNotice, LoudView, ProgramKey, ProgramView},
    settings::Program,
    sound::{SoundCmd, SoundView},
    t,
};
use kit::*;
use std::path::PathBuf;

/// What the slider of a program shows, in dB from the one loudness.
const LOW: f32 = -24.0;
const HIGH: f32 = 12.0;

/// Every program keeps its place and its colour while the page is open, so that nothing jumps away below the mouse.
#[derive(Default)]
pub struct Order {
    all: Vec<ProgramKey>,
}
impl Order {
    fn of<'a>(&mut self, now: &'a [ProgramView]) -> Vec<(&'a ProgramView, Rgb)> {
        for p in now {
            if !self.all.contains(&p.key) {
                self.all.push(p.key.clone());
            }
        }
        self.all.iter().filter_map(|k| Some((now.iter().find(|p| p.key == *k)?, crate::scene::colour_of(k)))).collect()
    }
    pub fn forget(&mut self) {
        self.all.clear();
    }
}

pub fn page(ui: &mut Ui, n: &mut Now) {
    let loud = n.loud.clone();
    notices(ui, n);
    if off(&n.set) && !loud.resting {
        topic(ui, "off", &signs::SPEAKER, |ui| {
            let ink = ui.look.ink;
            ui.text(t!("Switched off"), LABEL, ink);
            ui.space(1.0);
            let words = if n.set.loud.guard { t!("Every program is as loud as it wants.") } else { t!("Nothing protects your ears right now.") };
            if note_link(ui, "off/change", words, t!("Change it")) {
                n.keep.turn = Some(Page::Loudness);
                super::aim("even");
            }
        });
    }
    let all: Vec<(ProgramView, Rgb)> = n.keep.order.of(&loud.programs).into_iter().map(|(p, c)| (p.clone(), c)).collect();
    if all.is_empty() {
        ui.card("nobody", PAD, |ui| {
            ui.heading(t!("Nobody has made a sound yet"));
            ui.space(4.0);
            note(ui, t!("Start a song, a video or a game, and it shows up here."));
        });
        ui.space(GAP);
    }
    let loudness = loud.output.as_ref().map_or(60.0, |o| o.number());
    for (p, c) in &all {
        row(ui, n, p, *c, loudness);
    }
    if all.iter().any(|p| p.0.playing) && !ui.still {
        ui.later(PACE);
    } else {
        ui.later(0.25);
    }
    closed(ui, n);
}
/// So often the levels are drawn, and with them the whole page: they are made of dots, and nobody sees more pictures of those. Whatever
/// the hand moves goes with the screen.
pub const PACE: f32 = 1.0 / 30.0;

/// How loud a program would be, and how loud it plays with the fox. `None` when it wasn't heard yet, twice the same when he left it.
pub fn did(p: &ProgramView) -> Option<(i32, i32)> {
    let by_itself = p.would_be?.round();
    Some((by_itself as i32, (by_itself + p.turned.min(0.0).round()) as i32))
}
/// "87 → 72", or only "72" when nothing was done.
pub fn arrow((from, to): (i32, i32)) -> String {
    if from == to { to.to_string() } else { format!("{from} → {to}") }
}
/// The same in a sentence, for screen readers and for whoever wants to know.
pub fn story((from, to): (i32, i32)) -> String {
    if from == to { t!("It's about {} dB by itself, so he leaves it as it is.", to) } else { t!("Without the fox it would be about {} dB. With him it's about {}.", from, to) }
}

/// The person wants it louder than the rest, but it's quiet by itself, and there is nothing left to turn up.
pub fn at_its_end(p: &ProgramView, offset: f32, loudness: f32) -> bool {
    offset >= 1.0 && p.playing && p.turned > -0.5 && p.would_be.is_some_and(|w| w + 1.0 < loudness + offset)
}

/// What stops a program that is meant to be louder than the rest. From there on its slider goes up, and nothing gets louder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    /// The highest level of the output, in dB at the ear.
    Highest(f32),
    /// The same by the clock.
    Night(f32),
    /// Its slider in Windows is at 100 %, and it isn't any louder by itself.
    Itself,
    /// So loud by itself that it has to stay below the limit. That one counts without any wish.
    Gentle,
}
/// Louder or quieter than the rest: that needs a limit the rest is held to. Without it nobody moves a program because of a wish.
pub fn off(set: &Settings) -> bool {
    set.set_up && !set.loud.even
}
/// `offset` is the person's wish, as in the settings or while the slider is held.
pub fn stop(p: &ProgramView, offset: f32, set: &Settings, v: &LoudView) -> Option<Stop> {
    let o = v.output.as_ref().filter(|_| v.on && !off(set) && !p.exempt && p.elsewhere.is_none())?;
    if p.gentle && p.is.zip(o.ceiling).is_none_or(|(is, top)| is < top - 1.0) {
        return Some(Stop::Gentle);
    }
    if offset < 0.5 {
        return None;
    }
    if at_its_end(p, offset, o.number()) {
        return Some(Stop::Itself);
    }
    let top = o.ceiling?;
    // Exactly there counts, too: any further up changes nothing.
    let gets_there = o.number() + offset - under(&p.key, set) > top - 0.5;
    // One that is quieter than that by itself never meets it. With Windows turned down everything is quieter, and the limits go along.
    let down = (o.number() - o.loudness).max(0.0);
    if !gets_there || p.would_be.is_some_and(|w| w + down < top - 0.5) {
        return None;
    }
    let night = set.night_now(base::win::minute_of_day()) && set.highest(&o.id, o.headphones).is_none_or(|h| set.loud.night.ceiling < h);
    Some(if night { Stop::Night(top) } else { Stop::Highest(top) })
}
impl Stop {
    pub fn words(self, v: &LoudView, s: &SoundView) -> String {
        let o = v.output.as_ref();
        match self {
            Stop::Highest(top) => t!("Stops at about {} dB: that's your highest level on {}.", top.round(), o.map_or(String::new(), |o| crate::panel::called(s, o))),
            Stop::Night(top) => t!("Stops at about {} dB: that's your limit at night.", top.round()),
            Stop::Itself => {
                let more = if o.is_some_and(|o| o.volume > 0.995) { t!("Windows' volume is at its end. Quiet programs can't get any louder.") } else { t!("Turn Windows' volume up. Quiet programs get louder then, and nothing gets louder than your limit.") };
                format!("{} {more}", t!("It plays as loud as it can."))
            }
            Stop::Gentle => t!("Extremely loud by itself, so it lands a bit below your limit.").into(),
        }
    }
    /// The same for one short line.
    pub fn short(self) -> String {
        match self {
            Stop::Highest(top) => format!("{}: {}", t!("Highest level"), t!("{} dB", top.round())),
            Stop::Night(top) => format!("{}: {}", t!("Your limit at night"), t!("{} dB", top.round())),
            Stop::Itself => t!("It plays as loud as it can.").into(),
            Stop::Gentle => t!("Extremely loud by itself").into(),
        }
    }
    /// Where on the page Loudness it can be changed.
    pub fn place(self) -> Option<&'static str> {
        match self {
            Stop::Highest(_) => Some("ceiling/level"),
            Stop::Night(_) => Some("night/level"),
            Stop::Gentle => Some("gentle/on"),
            Stop::Itself => None,
        }
    }
}
/// Windows' own pings land this far below the rest.
pub fn under(k: &ProgramKey, set: &Settings) -> f32 {
    if k.0 == ProgramKey::PINGS { set.loud.pings_lower } else { 0.0 }
}
/// Why the slider of a program changes nothing at all right now, wherever it stands.
fn idle(p: &ProgramView, set: &Settings, v: &LoudView) -> Option<String> {
    if p.exempt {
        Some(t!("It's left alone, so there is nothing to move here.").into())
    } else if off(set) {
        Some(t!("Works only while \"{}\" is on.", t!("Turn loud programs down to it")))
    } else if !v.on {
        Some(format!("{} {}", t!("Every program is as loud as it wants."), t!("This slider counts again later.")))
    } else if p.muted {
        Some(t!("It's muted, so you hear nothing of this slider yet.").into())
    } else {
        None
    }
}

/// What is said behind the name.
pub fn state(p: &ProgramView, on: bool) -> (String, bool) {
    if p.muted {
        (t!("muted").into(), false)
    } else if p.exempt {
        // Nobody holds it, so it says how loud it really is.
        (did(p).map_or_else(|| t!("left alone").to_string(), |d| t!("{} dB, left alone", d.1)), false)
    } else if p.caught.is_some_and(|c| c.elapsed().as_secs_f32() < 2.5) {
        (t!("caught!").into(), true)
    } else if let Some(o) = &p.elsewhere {
        (t!("on {}", o), false)
    } else if on && p.would_be.is_none() && p.playing {
        (t!("the fox is listening").into(), false)
    } else if !p.playing {
        (t!("quiet").into(), false)
    } else if let Some(d) = did(p).filter(|_| on) {
        (t!("{} dB", arrow(d)), false)
    } else {
        (t!("as it is").into(), false)
    }
}
/// More than what arrives of it.
fn wanted(offset: f32) -> String {
    t!("You want it {} dB louder than the rest.", offset.round())
}
/// The person's own wish for a program, in words.
pub fn wish(offset: f32) -> String {
    match offset.round() {
        o if o > 0.0 => t!("{} dB louder than the rest", o),
        o if o < 0.0 => t!("{} dB quieter than the rest", -o),
        _ => t!("As loud as the rest").into(),
    }
}

/// Is it left alone? What the person has said counts at once. About a program they have said nothing about, only the volume part knows.
pub fn alone(hub: &dyn Hub, k: &ProgramKey) -> bool {
    hub.settings().programs.get(k).map_or_else(|| hub.loud().programs.iter().any(|p| p.key == *k && p.exempt), |p| p.exempt)
}
/// Changes what the person wants for one program.
pub fn change(hub: &dyn Hub, k: &ProgramKey, name: &str, f: impl Fn(&mut Program)) {
    let alone = alone(hub, k);
    hub.change(&mut |s| {
        let e = s.programs.entry(k.clone()).or_insert_with(|| Program { exempt: alone, exempt_anyway: alone, ..Default::default() });
        e.name = name.to_string();
        f(e);
        // Nothing special any more: no line in the settings file.
        if *e == (Program { name: name.to_string(), exempt: e.exempt_anyway, exempt_anyway: e.exempt_anyway, ..Default::default() }) {
            s.programs.remove(k);
        }
    });
}

fn row(ui: &mut Ui, n: &mut Now, p: &ProgramView, colour: Rgb, loudness: f32) {
    let k = crate::panel::ident(&n.loud, &p.key);
    let open = n.keep.program.as_ref() == Some(&p.key);
    ui.card(&format!("program/{k}"), 14.0, |ui| {
        let l = ui.look;
        let d = ui.d();
        let r = ui.take(48.0);
        let icon = icons::SIZE as f32 * d;
        let iy = r.y + ((r.h - icon) / 2.0).max(0.0);
        if p.key.0 == ProgramKey::PINGS {
            ui.block(Rect::new(r.x, iy, icon, icon), SMALL, l.lift, 255);
            ui.sign(&marks::BELL, Rect::new(r.x, iy, icon, icon), l.ink);
        } else {
            n.keep.icons.draw(ui, &p.exe, &p.name, colour, r.x, iy);
        }
        let x = r.x + icon + 16.0;
        let end = r.right() - 78.0;
        // Name on the left, what the fox did on the right.
        let (say, hot) = state(p, n.loud.on);
        let sw = (ui.wide(&say, HINT.digits()) + 2.0).min((end - x) * 0.5);
        ui.write(&p.name, LABEL.one_line(), l.ink, x, r.y - 1.0, end - x - sw - 12.0);
        ui.write(&say, HINT.digits().right().one_line(), if hot { l.hot } else { l.soft }, end - sw - 1.0, r.y, sw + 1.0);
        ui.say(&format!("{k}/name"), Rect::new(x, r.y, end - x, 20.0), Node::new(Role::Text, p.name.as_str()).value(say));
        let track = Rect::new(x, r.y + 21.0, end - x, 28.0);
        let stop = stop(p, n.keep.fader.as_ref().filter(|f| f.0 == p.key).map_or(n.set.program(&p.key).offset, |f| f.1), &n.set, &n.loud);
        fader(ui, n, p, colour, loudness, track, &k, stop);
        // Mute, and the rest of it.
        let b = Rect::new(r.right() - 66.0, r.y + 7.0, 32.0, 34.0);
        let id = format!("{k}/mute");
        let label = if p.muted { t!("Sound on") } else { t!("Sound off") };
        if tool(ui, &id, b, if p.muted { &signs::SPEAKER_OFF } else { &signs::SPEAKER }, label, p.muted) {
            n.hub.send(Cmd::Loud(LoudCmd::MuteProgram(p.key.clone(), !p.muted)));
        }
        let b = Rect { x: r.right() - 32.0, ..b };
        if tool(ui, &format!("{k}/more"), b, if open { &signs::UP } else { &signs::DOWN }, if open { t!("Less") } else { t!("More about this program") }, false) {
            n.keep.program = (!open).then(|| p.key.clone());
            ui.redo = true;
        }
        // Right below the slider, also while the rest is folded together: that's where somebody wonders.
        if let Some(s) = stop {
            ui.space(6.0);
            ui.inside_column(x, |ui| stopped(ui, n, s, &k));
        }
        warnings(ui, n, p, x);
        if open {
            ui.space(12.0);
            ui.inside_column(x, |ui| details(ui, n, p, &k, stop));
        }
    });
    ui.space(8.0);
}

/// Draws in the rest of the width from `x` on, below what is there.
trait Column {
    fn inside_column(&mut self, x: f32, f: impl FnOnce(&mut Self));
}
impl Column for Ui<'_> {
    fn inside_column(&mut self, x: f32, f: impl FnOnce(&mut Self)) {
        let at = self.at;
        self.at.y = self.inside(Rect::new(x, at.y, at.x + at.w - x, 0.0), f);
    }
}

/// A small button that is only a sign.
fn tool(ui: &mut Ui, id: &str, r: Rect, sign: &Sprite, name: &str, on: bool) -> bool {
    let l = ui.look;
    let t = ui.touch(id, r, Node::new(Role::Button, name));
    let warm = ui.ease(&format!("{id}/warm"), if t.hover || on { 1.0 } else { 0.0 }, 0.12);
    if warm > 0.01 {
        ui.block(r, SMALL, l.air.mix(l.lift, warm), 255);
    }
    ui.sign(sign, r, if on { l.hot } else { l.soft.mix(l.ink, warm) });
    ui.tip(id, r, name);
    ui.ring(r.shrink(2.0, 2.0), t);
    t.clicked
}

/// What is in the way of its slider, and where that can be changed.
fn stopped(ui: &mut Ui, n: &mut Now, s: Stop, k: &str) {
    let (at, ink) = (ui.at, ui.look.ink);
    let sign: &Sprite = match s {
        Stop::Highest(_) => &marks::FLAG,
        Stop::Night(_) => &signs::MOON,
        Stop::Itself => &signs::SPEAKER,
        Stop::Gentle => &signs::EAR,
    };
    ui.sign(sign, Rect::new(at.x - 2.0, at.y, 24.0, 20.0), ink);
    let words = s.words(&n.loud, &n.sound);
    ui.inside_column(at.x + 32.0, |ui| match s.place() {
        Some(place) => {
            if note_link(ui, &format!("{k}/stop"), &words, t!("Change it")) {
                n.keep.turn = Some(Page::Loudness);
                super::aim(place);
            }
        }
        None => note(ui, &words),
    });
}

/// The slider of a program and its level in one: the knob is the plank for this program, the level pushes against it, and pale
/// marks behind it show how loud it would be.
#[allow(clippy::too_many_arguments)]
fn fader(ui: &mut Ui, n: &mut Now, p: &ProgramView, colour: Rgb, loudness: f32, r: Rect, k: &str, stop: Option<Stop>) {
    let l = ui.look;
    let d = ui.d();
    let id = format!("{k}/offset");
    let off = p.exempt || off(&n.set);
    // The settings know what the person wants at once, the volume part a moment later.
    let mine = n.set.program(&p.key).offset;
    let now = n.keep.fader.as_ref().filter(|f| f.0 == p.key).map_or(mine, |f| f.1);
    let said = match stop {
        _ if p.exempt => t!("left alone").to_string(),
        _ if off => t!("Switched off").to_string(),
        Some(s) if mine >= 0.5 => format!("{} {}", wanted(mine), s.words(&n.loud, &n.sound)),
        Some(s) => format!("{}. {}", wish(mine - under(&p.key, &n.set)), s.words(&n.loud, &n.sound)),
        None => wish(mine - under(&p.key, &n.set)),
    };
    let node = Node::new(Role::Slider, t!("{}: louder or quieter than the rest", p.name)).value(said).number(mine.round(), LOW, HIGH, 1.0).off(off);
    let t = ui.touch(&id, r, node);
    let knob = 5.0 * d;
    let free = r.w - knob;
    let at = |v: f32| ((v - LOW) / (HIGH - LOW)).clamp(0.0, 1.0) * free;
    let mut to = now;
    if let Some((x, _)) = t.drag {
        to = LOW + ((x - knob / 2.0) / free).clamp(0.0, 1.0) * (HIGH - LOW);
        // The middle holds on a little.
        if to.abs() < 0.8 {
            to = 0.0;
        }
    }
    let up = climb(ui, &mut n.keep.way, &id, now, t.drag.is_some().then_some(to).filter(|to| *to != now));
    if let Some(v) = up {
        to = v;
        n.keep.fader = Some((p.key.clone(), to));
    } else if t.drag.is_none() && n.keep.fader.as_ref().is_some_and(|f| f.0 == p.key) {
        n.keep.fader = None;
    }
    to += t.steps as f32 + t.pages as f32 * 3.0;
    // Looking at it changes nothing, also when somebody has pulled the program far below this range in Windows' mixer.
    let touched = t.drag.is_some() || up.is_some() || t.wish.is_some() || t.steps != 0 || t.pages != 0;
    to = t.wish.map_or(to, |w| w.min(now + 6.0)).clamp(LOW.min(now), HIGH.max(now));
    let v = (to * 2.0).round() / 2.0;
    if touched && (v - mine).abs() > 0.05 {
        change(n.hub, &p.key, &p.name, |e| e.offset = v);
        ui.later(0.0);
    }
    let y = ((r.y + r.h / 2.0 - 1.5 * d) / d).round() * d;
    let end = if off { free + knob } else { at(to) + knob / 2.0 };
    let muted = p.muted || !p.playing;
    // Without a knob there is no plank it could push against: only what really comes through.
    let (live, raw) = if muted { (LOW, LOW) } else { (p.live - loudness, if off { p.live } else { p.live_raw } - loudness) };
    // Up at once, down calmly. A level never stands still, so `ease` would have a new picture every time the screen is ready for one.
    let calm = |ui: &mut Ui, what: &str, v: f32| {
        let key = format!("{id}/{what}");
        let again = ui.again.take();
        let was = ui.ease(&key, v, 0.35);
        let moves = std::mem::replace(&mut ui.again, again).is_some();
        if moves {
            ui.later(PACE);
        }
        if v > was {
            ui.jump(&key, v);
            v
        } else {
            was
        }
    };
    let (live, raw) = (calm(ui, "live", live), calm(ui, "raw", raw));
    let n_marks = ((r.w / d) as i32 + 1) / 3;
    let hot = p.caught.is_some_and(|c| c.elapsed().as_secs_f32() < 1.2);
    for i in 0..n_marks {
        let x = (i * 3) as f32 * d;
        let db = LOW + (x + d) / free * (HIGH - LOW);
        let c = if off && db <= raw || !off && x + d < end && db <= live {
            colour
        } else if !off && x > end + knob / 2.0 - d && db <= raw {
            if hot { l.hot } else { l.air.mix(colour, 0.45) }
        } else {
            l.lift
        };
        let thin = !off && x > end + knob / 2.0 - d && db <= raw;
        let (dy, h) = if thin { (d, d) } else { (0.0, 3.0 * d) };
        ui.block(Rect::new(r.x + x, y + dy, 2.0 * d, h), &[], c, 255);
    }
    if off {
        return;
    }
    let middle = |db: f32| r.x + ((at(db) + knob / 2.0) / d).round() * d;
    // Where the rest is.
    let mid = middle(0.0);
    if (to - 0.0).abs() > 0.6 {
        ui.block(Rect::new(mid - d / 2.0, y - 3.0 * d, d, 2.0 * d), &[], l.soft, 255);
    }
    if let Some(Stop::Highest(top) | Stop::Night(top)) = stop {
        // Here it ends, however far the knob goes: the flag from the stairs, only smaller.
        let x = middle(top - loudness);
        ui.block(Rect::new(x, y - 4.0 * d, d, 7.0 * d), &[], l.ink, 255);
        for (k, w) in [3.0, 4.0, 3.0].into_iter().enumerate() {
            ui.block(Rect::new(x + d, y + (k as f32 - 4.0) * d, w * d, d), &[], l.hot, 255);
        }
    }
    let b = Rect::new(r.x + (at(to) / d).round() * d, y - 2.0 * d, knob, 7.0 * d);
    ui.block(b, SMALL, l.acc, 255);
    ui.block(b.shrink(d, d), &[], if t.down { l.white_shade } else { l.white }, 255);
    ui.ring(b, t);
    if t.down {
        ui.later(0.0);
    }
}

/// Things that stand in the fox's way with this program.
fn warnings(ui: &mut Ui, n: &Now, p: &ProgramView, x: f32) {
    for w in &n.loud.notices {
        let text = match w {
            LoudNotice::Exclusive(k, _) if *k == p.key => t!("It takes the output for itself and goes past every slider. Look for \"exclusive mode\" in its settings and switch it off."),
            LoudNotice::Ducked(k, _) if *k == p.key => t!("Another program keeps turning it down, most likely Discord. There it's called \"attenuation\"."),
            _ => continue,
        };
        ui.space(8.0);
        ui.inside_column(x, |ui| {
            let ink = ui.look.ink;
            let r = ui.at;
            ui.sign(&signs::WARN, Rect::new(r.x - 2.0, r.y, 24.0, 20.0), ink);
            ui.inside_column(r.x + 32.0, |ui| note(ui, text));
        });
    }
}

fn details(ui: &mut Ui, n: &mut Now, p: &ProgramView, k: &str, stop: Option<Stop>) {
    let mine = n.set.program(&p.key);
    let l = ui.look;
    let why = idle(p, &n.set, &n.loud);
    if let Some(why) = &why {
        note(ui, why);
        ui.space(if p.exempt { 14.0 } else { 8.0 });
    }
    if !p.exempt {
        if let Some(d) = did(p).filter(|_| why.is_none()) {
            note(ui, &story(d));
            ui.space(8.0);
        }
        let (own, louder) = (mine.offset - under(&p.key, &n.set), mine.offset.round() > 0.0);
        // What is too loud by itself doesn't land with the rest, and that has been said already.
        if stop != Some(Stop::Gentle) || mine.offset.round() != 0.0 {
            ui.text(&if louder && (stop.is_some() || why.is_some()) { wanted(mine.offset) } else { wish(own) }, Style::new(14.5).medium(), l.ink);
        }
        if mine.offset != 0.0 {
            ui.space(4.0);
            if link(ui, &format!("{k}/like-the-rest"), if own == mine.offset { t!("Like the rest again") } else { t!("Take it back") }) {
                change(n.hub, &p.key, &p.name, |e| e.offset = 0.0);
            }
        }
        between(ui);
    }
    let o = n.loud.output.as_ref().filter(|o| o.headphones);
    // Somebody has switched the highest level off, or everything is off.
    let mut hint = t!("Then it may be louder than your limit.").to_string();
    if n.loud.on && o.is_none_or(|o| o.ceiling.is_some()) {
        hint += " ";
        hint += &t!("On headphones it still ends at about {} dB.", o.and_then(|o| o.ceiling).unwrap_or(base::settings::SAFE).round());
    }
    if let Some(v) = ui.switch(&format!("{k}/alone"), t!("Leave it alone"), &hint, alone(n.hub, &p.key)) {
        change(n.hub, &p.key, &p.name, |e| e.exempt = v);
    }
    if p.key.0 == ProgramKey::PINGS {
        return;
    }
    between(ui);
    let kinds = [None, Some(true), Some(false)];
    let now = kinds.iter().position(|g| *g == mine.game).unwrap_or(0);
    let fox = if p.game { t!("The fox says: yes") } else { t!("The fox says: no") };
    if !n.set.loud.games_keep_moments && !n.set.pods.mute_games {
        // Nobody asks for it then.
        waits_choice(ui, &format!("{k}/game"), t!("Is it a game?"), &[fox, t!("Yes"), t!("No")], now, &t!("Works only while \"{}\" is on.", t!("Games keep their quiet and loud moments")));
    } else if let Some(i) = ui.choice(&format!("{k}/game"), t!("Is it a game?"), t!("Games keep their quiet and loud moments apart."), &[fox, t!("Yes"), t!("No")], now) {
        change(n.hub, &p.key, &p.name, |e| e.game = kinds[i]);
    }
    between(ui);
    let mut outs: Vec<String> = vec![t!("Like everything else").into()];
    outs.extend(n.sound.outputs.iter().map(|o| o.name.clone()));
    let at = mine.output.as_ref().and_then(|id| n.sound.outputs.iter().position(|o| o.id == *id)).map_or(0, |i| i + 1);
    let gone = mine.output.is_some() && at == 0;
    if let Some(i) = ui.pick(&format!("{k}/output"), t!("Plays on"), if gone { t!("Its own output isn't there right now, so it follows the others.") } else { "" }, &outs, Some(at)) {
        let to = i.checked_sub(1).and_then(|i| n.sound.outputs.get(i)).map(|o| o.id.clone());
        change(n.hub, &p.key, &p.name, |e| e.output = to.clone());
        n.hub.send(Cmd::Sound(SoundCmd::ProgramOutput(p.key.clone(), to)));
    }
    ui.space(16.0);
    if link(ui, &format!("{k}/forget"), t!("Learn its loudness again")) {
        n.hub.send(Cmd::Loud(LoudCmd::Forget(p.key.clone())));
    }
}

/// Programs that aren't here right now, but have a wish of the person.
fn closed(ui: &mut Ui, n: &mut Now) {
    // A line that says nothing special may still be in the file.
    let special = |p: &Program| *p != Program { name: p.name.clone(), ..Default::default() };
    let all: Vec<(ProgramKey, Program)> = n.set.programs.iter().filter(|(k, p)| special(p) && !n.loud.programs.iter().any(|p| p.key == **k)).map(|(k, p)| (k.clone(), p.clone())).collect();
    if all.is_empty() {
        return;
    }
    super::parts::group(ui, t!("Not running, but you changed them"));
    ui.card("closed", 14.0, |ui| {
        for (i, (key, p)) in all.iter().enumerate() {
            if i > 0 {
                ui.space(10.0);
            }
            let l = ui.look;
            let file = key.file();
            let twice = all.iter().filter(|(k, _)| k.file() == file).count() > 1 || n.loud.programs.iter().any(|p| p.key.file() == file);
            let k = if twice { key.0.clone() } else { file.to_string() };
            let name = if p.name.is_empty() { file.to_string() } else { p.name.clone() };
            let label = t!("Forget");
            let w = push_wide(ui, label, None);
            let r = ui.take(38.0);
            let colour = crate::scene::colour_of(key);
            n.keep.icons.draw(ui, &PathBuf::new(), &name, colour, r.x, r.y);
            let mut said = vec![];
            if p.exempt {
                said.push(t!("Left alone").to_string());
            } else if p.offset != 0.0 || p.exempt_anyway {
                said.push(wish(p.offset));
            }
            if let Some(id) = &p.output {
                let o = n.sound.outputs.iter().find(|o| o.id == *id).map(|o| o.device.clone()).or_else(|| n.set.outputs.get(id).map(|o| o.name.clone()));
                said.push(o.map_or(t!("own output").into(), |o| t!("plays on {}", o)));
            }
            if let Some(g) = p.game {
                said.push(if g { t!("a game") } else { t!("not a game") }.into());
            }
            let said = said.join(", ");
            let x = r.x + icons::SIZE as f32 * ui.d() + 16.0;
            let end = r.right() - w - 14.0;
            ui.write(&name, LABEL.one_line(), l.ink, x, r.y - 1.0, end - x);
            ui.write(&said, Style::new(13.0).one_line(), l.soft, x, r.y + 19.0, end - x);
            ui.say(&format!("closed/{k}"), Rect::new(x, r.y, end - x, r.h), Node::new(Role::Text, name).value(said));
            if push_in(ui, &format!("closed/{k}/forget"), Rect::new(r.right() - w, r.y, w, 36.0), label, None, Kind::Quiet) {
                n.change(|s| {
                    s.programs.remove(key);
                });
                n.hub.send(Cmd::Loud(LoudCmd::Forget(key.clone())));
                if p.output.is_some() {
                    n.hub.send(Cmd::Sound(SoundCmd::ProgramOutput(key.clone(), None)));
                }
            }
        }
    });
    ui.space(GAP);
}
