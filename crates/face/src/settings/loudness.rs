//! One loudness, the highest level, the blast guard and the night.
use super::{
    Now, marks,
    parts::{GAP, HOURS_FROM, LABEL, PAD, STAIRS, Stairs, between, climb, level, link, note, notices, push, stairs, stairs_numbers, topic, waits, waits_choice},
};
use crate::{
    panel::{hours_text, like},
    pets::{Mood, Pose},
};
use base::{
    Cmd,
    hub::{AppCmd, Page},
    loud::{LoudCmd, OutputView},
    media::{Clip, MediaCmd},
    settings::{Output, SAFE, Songs},
    t,
};
use kit::*;

pub fn page(ui: &mut Ui, n: &mut Now) {
    let loud = n.loud.clone();
    notices(ui, n);
    now(ui, n, loud.output.as_ref());
    guard(ui, n);
    gentle(ui, n, loud.output.as_ref());
    songs(ui, n);
    night(ui, n);
    n.more(ui, "loudness", rest);
}

/// What the other switches on this page can't do without. With both of these off the app only watches.
fn even_is_off(n: &Now) -> Option<String> {
    (!n.set.loud.even).then(|| t!("Works only while \"{}\" is on.", t!("Turn loud programs down to it")))
}
fn guard_is_off(n: &Now) -> Option<String> {
    (!n.set.loud.guard).then(|| t!("Works only while \"{}\" is on.", t!("Blast guard")))
}
fn both_are_off(n: &Now) -> Option<String> {
    (!n.set.loud.even && !n.set.loud.guard).then(|| t!("Works only while \"{}\" or \"{}\" is on.", t!("Turn loud programs down to it"), t!("Blast guard")))
}

/// The number, the stairs, and the switch for all of it.
fn now(ui: &mut Ui, n: &mut Now, o: Option<&OutputView>) {
    let l = ui.look;
    let set = n.set.clone();
    ui.card("now", PAD, |ui| {
        let Some(o) = o else {
            ui.heading(t!("No sound output right now"));
            ui.space(4.0);
            note(ui, t!("Plug in speakers or connect your headphones, and the fox takes over."));
            return;
        };
        // As in the panel.
        let off = !set.loud.even && set.set_up;
        let words = if o.muted {
            t!("Muted").to_string()
        } else if off {
            t!("Switched off").into()
        } else if !set.set_up {
            t!("No limit yet").into()
        } else {
            t!("Limit {} dB", o.number().round())
        };
        let d = ui.d();
        let r = ui.take(if ui.at.w > 380.0 { 14.0 } else { 7.0 } * d);
        let times = if r.h > 10.0 * d { 2 } else { 1 };
        if dots::knows(&words) && (dots::width(&words) * times) as f32 * d <= r.w {
            ui.dots(&words, r.x, r.y, times, l.ink);
        } else {
            ui.write(&words, Style::new(30.0).bold().one_line(), l.ink, r.x, r.y - 2.0, r.w);
        }
        ui.say("now/words", r, Node::new(Role::Heading, words));
        ui.space(10.0);
        let name = crate::panel::called(&n.sound, o);
        let below = if o.muted {
            t!("Everything on {} is off.", name)
        } else if off {
            if set.loud.guard { t!("Every program is as loud as it wants.") } else { t!("Nothing protects your ears right now.") }.into()
        } else if !set.set_up {
            t!("Every program is as loud as it wants.").into()
        } else if o.loudness < o.number() - 2.0 {
            t!("Now about {} dB.", o.loudness.round())
        } else {
            t!("{} Through {}.", like(o.number()), name)
        };
        ui.text(&below, Style::new(15.0), l.soft);
        if o.headphones && o.number() >= HOURS_FROM && !off && set.set_up {
            let h = n.loud.week.hours;
            note(ui, &if h >= 1.0 { t!("{} You had {} this week.", hours_text(o.number()), h.round()) } else { hours_text(o.number()) });
        }
        let mood = if n.loud.resting { Mood::Cool } else if o.number() > 88.0 && !off { Mood::Hush } else { Mood::Calm };
        let t = super::alive(ui, 4.0);
        let now = n.keep.pulled.unwrap_or(o.number());
        let s = Stairs { name: t!("Your limit"), value: now, ceiling: o.ceiling, range: (o.quietest.max(STAIRS.0), o.loudest.min(STAIRS.1)), him: Pose { mood, wears: n.wears(), t, ..Default::default() }, flag: false, off: off || !set.set_up || n.loud.resting };
        let wish = stairs(ui, "loudness", s);
        n.keep.pulled = climb(ui, &mut n.keep.way, &format!("loudness {}", o.id), now, wish);
        if let Some(v) = n.keep.pulled {
            n.hub.send(Cmd::Loud(LoudCmd::Loudness(v)));
        }
        ui.space(4.0);
        stairs_numbers(ui);
        between(ui);
        if !base::held::VOLUME_MOVES_LIMIT && set.loud.even {
            n.flag(ui, "keys-move", t!("Volume keys move the limit"), t!("Also a swipe on your AirPods. Windows' own volume goes back each time, to 94% at most."), set.loud.volume_moves_limit, |s, v| s.loud.volume_moves_limit = v);
            between(ui);
        }
        n.flag(ui, "even", t!("Turn loud programs down to it"), t!("Each one on its own, so quiet ones stay as loud as they can be."), set.loud.even, |s, v| s.loud.even = v);
    });
    ui.space(GAP);
}

fn highest(ui: &mut Ui, n: &mut Now, o: &OutputView) {
    let mine = n.set.highest(&o.id, o.headphones);
    let set = |n: &Now, v: Option<f32>| {
        n.change(|s| {
            let e = s.outputs.entry(o.id.clone()).or_insert_with(Output::default);
            e.name = o.name.clone();
            (e.ceiling, e.free) = (v, v.is_none());
        })
    };
    topic(ui, "highest", &marks::FLAG, |ui| {
        if let Some(why) = both_are_off(n) {
            return waits(ui, "ceiling", t!("Highest level"), mine.is_some(), &why);
        }
        if let Some(v) = ui.switch("ceiling", t!("Highest level"), &t!("You can't pick more than this on {}. It also holds for programs the fox leaves alone.", crate::panel::called(&n.sound, o)), mine.is_some()) {
            set(n, v.then_some(SAFE));
        }
        if let Some(c) = mine {
            ui.space(8.0);
            if let Some(v) = level(ui, "ceiling/level", t!("Highest level"), c, (50.0, 100.0, 1.0)) {
                set(n, Some(v));
            }
            if o.headphones && c >= HOURS_FROM {
                ui.space(4.0);
                note(ui, &hours_text(c));
            }
        }
    });
}

fn guard(ui: &mut Ui, n: &mut Now) {
    let set = n.set.clone();
    topic(ui, "guard", marks::paw(), |ui| {
        // The second sentence is for whoever wonders why loud things still come down without it.
        let more = if set.loud.even { t!("Without it your limit still holds, only slower.") } else { "" };
        n.flag(ui, "guard/on", t!("Blast guard"), format!("{} {more}", t!("Stomps a sudden bang down in about a hundredth of a second.")).trim_end(), set.loud.guard, |s, v| s.loud.guard = v);
        let k = n.loud.week.stomps;
        if set.loud.guard && k > 0 {
            ui.space(8.0);
            let words = if k == 1 { t!("Once this week. See what it was").to_string() } else { t!("{} times this week. See what it was", k) };
            if link(ui, "guard/list", &words) {
                n.keep.turn = Some(Page::Caught);
            }
        }
    });
}

/// Below this nothing is turned down any further only because it is so loud by itself, in dB at the ear.
const EASY: f32 = 75.0;
fn gentle(ui: &mut Ui, n: &mut Now, o: Option<&OutputView>) {
    let (on, name) = (n.set.loud.gentle, t!("Go easy on extremely loud music"));
    topic(ui, "gentle", &signs::EAR, |ui| {
        if let Some(why) = even_is_off(n) {
            waits(ui, "gentle/on", name, on, &why);
        } else if let Some(o) = o.filter(|o| o.number() <= EASY && n.set.set_up) {
            waits(ui, "gentle/on", name, on, &t!("Has nothing to do at your limit of {} dB.", o.number().round()));
        } else {
            n.flag(ui, "gentle/on", name, t!("Hardstyle or screaming is unpleasant even at your limit, so it lands a bit lower. Never below about 75 dB."), on, |s, v| s.loud.gentle = v);
        }
    });
}

/// Three ways to hold a song at the limit, and only taste says which one is right. Below stands what the picked one does.
fn songs(ui: &mut Ui, n: &mut Now) {
    let all = [Songs::Even, Songs::Between, Songs::Steady];
    let (name, words) = (t!("Quiet and loud parts of a song"), [t!("Every part equally loud"), t!("A bit of both"), t!("Keep the ups and downs")]);
    // The file may say something else, and then none of them is picked.
    let now = all.iter().position(|s| *s == n.set.loud.songs).unwrap_or(usize::MAX);
    topic(ui, "songs", &marks::NOTE, |ui| {
        if let Some(why) = even_is_off(n) {
            return waits_choice(ui, "songs", name, &words, now, &why);
        }
        if let Some(i) = ui.choice("songs", name, "", &words, now) {
            n.change(|s| s.loud.songs = all[i]);
        }
        let mut does = match n.set.loud.songs {
            Songs::Even => t!("Quiet parts come up to your limit, and loud ones come down to it.").to_string(),
            Songs::Between => t!("A short quiet part stays quieter, and a song that stays calm comes up.").to_string(),
            Songs::Steady => t!("The whole song sits at your limit, loud parts a little above it and quiet ones below.").to_string(),
            _ => return,
        };
        // Whether a song is known again is up to the file, too.
        if n.set.loud.songs == Songs::Steady && n.set.loud.known {
            does += " ";
            does += t!("Played again, it fits from the start.");
        }
        ui.space(8.0);
        note(ui, &does);
    });
}

fn night(ui: &mut Ui, n: &mut Now) {
    let q = n.set.loud.night.clone();
    topic(ui, "night", &signs::MOON, |ui| {
        if let Some(why) = both_are_off(n) {
            return waits(ui, "night/on", t!("Quieter at night"), q.on, &why);
        }
        let loudness = n.loud.output.as_ref().map(|o| o.loudness);
        n.flag(ui, "night/on", t!("Quieter at night"), t!("By the clock, for you and for the neighbours."), q.on, |s, v| {
            s.loud.night.on = v;
            // A level at which nothing would get quieter helps nobody.
            if let Some(l) = loudness.filter(|l| v && s.loud.night.ceiling > l - 3.0) {
                s.loud.night.ceiling = (l - 6.0).round().clamp(40.0, 65.0);
            }
        });
        if q.on {
            ui.space(12.0);
            if let Some((a, b)) = super::parts::night(ui, "night/time", q.from, q.to) {
                n.change(|s| (s.loud.night.from, s.loud.night.to) = (a, b));
            }
            ui.space(10.0);
            let c = ui.look.ink;
            ui.text(t!("Your limit at night"), LABEL, c);
            if let Some(v) = level(ui, "night/level", t!("Your limit at night"), q.ceiling, (40.0, 85.0, 1.0)) {
                n.change(|s| s.loud.night.ceiling = v);
            }
            ui.space(14.0);
            if let Some(why) = guard_is_off(n) {
                return waits(ui, "calmer", t!("Calmer at night"), q.calmer, &why);
            }
            n.flag(ui, "calmer", t!("Calmer at night"), t!("While it's night, the loud moments of games and films come closer to the quiet ones."), q.calmer, |s, v| s.loud.night.calmer = v);
        }
    });
}

/// Everything most people never need.
fn rest(ui: &mut Ui, n: &mut Now) {
    let (set, loud) = (n.set.clone(), n.loud.clone());
    let l = &set.loud;
    if let Some(o) = &loud.output {
        highest(ui, n, o);
    }
    topic(ui, "more/quiet", &signs::SPEAKER, |ui| {
        let ink = ui.look.ink;
        // Without a limit everything would get louder by that.
        if l.even {
            ui.text(t!("Something is too quiet?"), LABEL, ink);
            ui.space(1.0);
            // At its end that's no advice any more.
            let end = loud.output.as_ref().is_some_and(|o| o.volume > 0.995);
            note(ui, if end { t!("Windows' volume is at its end. Quiet programs can't get any louder.") } else { t!("Turn Windows' volume up. Quiet programs get louder then, and nothing gets louder than your limit.") });
            between(ui);
        }
        match guard_is_off(n) {
            Some(why) => waits(ui, "soft", t!("New programs start softly"), l.soft_start, &why),
            None => n.flag(ui, "soft", t!("New programs start softly"), t!("Until their first sound proves harmless."), l.soft_start, |s, v| s.loud.soft_start = v),
        }
        between(ui);
        match both_are_off(n) {
            Some(why) => waits(ui, "channels", t!("Remember channels and artists"), l.learn_channels, &why),
            None => n.flag(ui, "channels", t!("Remember channels and artists"), t!("The next video of a loud channel starts right. The names stay on this PC."), l.learn_channels, |s, v| s.loud.learn_channels = v),
        }
    });
    topic(ui, "more/games", &signs::GAME, |ui| match both_are_off(n) {
        Some(why) => waits(ui, "games", t!("Games keep their quiet and loud moments"), l.games_keep_moments, &why),
        None => n.flag(ui, "games", t!("Games keep their quiet and loud moments"), t!("Steps stay quiet and shots stay loud. Only painful peaks are cut."), l.games_keep_moments, |s, v| s.loud.games_keep_moments = v),
    });
    topic(ui, "more/pings", &marks::BELL, |ui| {
        let all = [0.0, 8.0, 16.0];
        let now = (0..3).min_by(|a, b| (all[*a] - l.pings_lower).abs().total_cmp(&(all[*b] - l.pings_lower).abs())).unwrap_or(1);
        let words = [t!("As loud"), t!("Quieter"), t!("Much quieter")];
        if let Some(why) = even_is_off(n) {
            waits_choice(ui, "pings", t!("Windows sounds"), &words, now, &why);
        } else if let Some(i) = ui.choice("pings", t!("Windows sounds"), t!("Compared with everything else."), &words, now) {
            n.change(|s| s.loud.pings_lower = all[i]);
        }
        between(ui);
        let all = [0.0, 6.0, 12.0];
        let now = (0..3).min_by(|a, b| (all[*a] - l.voices_first).abs().total_cmp(&(all[*b] - l.voices_first).abs())).unwrap_or(0);
        let words = [t!("Off"), t!("A little quieter"), t!("A lot quieter")];
        if let Some(why) = both_are_off(n) {
            return waits_choice(ui, "voices", t!("Voices first"), &words, now, &why);
        }
        if let Some(i) = ui.choice("voices", t!("Voices first"), t!("While somebody talks in a call, everything else gets quieter."), &words, now) {
            n.change(|s| s.loud.voices_first = all[i]);
        }
        if l.voices_first > 0.0 {
            // Only these count as calls, so somebody who uses another one has to find the list.
            ui.space(14.0);
            super::sound::call_programs(ui, n);
        }
    });
    topic(ui, "more/sleep", &marks::CLOCK, |ui| {
        let ink = ui.look.ink;
        let left = n.app.sleep_at.and_then(|t| t.duration_since(std::time::SystemTime::now()).ok());
        ui.text(t!("Sleep timer"), LABEL, ink);
        ui.space(1.0);
        note(ui, &match left {
            Some(d) => t!("Everything gets quieter and pauses in {} minutes.", d.as_secs().div_ceil(60)),
            None => t!("Everything gets quieter over a minute, and then it pauses.").into(),
        });
        ui.space(10.0);
        if left.is_some() {
            ui.later(5.0);
            if push(ui, &[("sleep/off", t!("Stay awake"), None, Kind::Quiet)]).is_some() {
                n.hub.send(Cmd::App(AppCmd::SleepTimer(None)));
            }
        } else {
            let all = [15u32, 30, 60, 90];
            let words = all.map(|m| t!("{} minutes", m));
            let ids = all.map(|m| format!("sleep/{m}"));
            let buttons: Vec<(&str, &str, Option<&Sprite>, Kind)> = (0..4).map(|i| (ids[i].as_str(), words[i].as_str(), None, Kind::Quiet)).collect();
            if let Some(i) = push(ui, &buttons) {
                n.hub.send(Cmd::App(AppCmd::SleepTimer(Some(all[i]))));
            }
        }
    });
    topic(ui, "more/jumps", &signs::HAND, |ui| {
        if let Some(why) = both_are_off(n) {
            return waits(ui, "jumps", t!("Undo sudden volume jumps"), l.undo_jumps, &why);
        }
        n.flag(ui, "jumps", t!("Undo sudden volume jumps"), t!("When Windows' volume leaps up and nobody touched it, it goes back."), l.undo_jumps, |s, v| s.loud.undo_jumps = v);
    });
    // Nothing can be heard without an output.
    let Some(o) = &loud.output else { return };
    topic(ui, "more/ear", &signs::EAR, |ui| {
        let ink = ui.look.ink;
        ui.text(&t!("Does \"about {} dB\" fit your ears?", o.loudness.round()), LABEL, ink);
        ui.space(1.0);
        note(ui, t!("Windows can't know how loud it really gets at your ears, so the numbers are an estimate. A voice helps: play it, and turn it until it sounds like somebody sitting across the table."));
        ui.space(12.0);
        ear(ui, n);
        ui.space(12.0);
        if link(ui, "ear/first", t!("Pick everything by ear again")) {
            n.hub.send(Cmd::App(AppCmd::FirstRun));
        }
    });
}

/// The voice begins this quiet, whatever Windows' volume is.
const CALM: f32 = 50.0;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Voice {
    #[default]
    TooLoud,
    /// It's being turned down, since this moment.
    Asked(f64),
    Heard,
    /// It fits, said at this moment, when the loudest was still called this.
    Told(f64, f32),
}
fn quietly(ui: &mut Ui, n: &mut Now, now: f32) {
    n.hub.send(Cmd::Loud(LoudCmd::Loudness(now.min(CALM))));
    n.keep.voice_is = Voice::Asked(ui.now);
    ui.redo = true;
}

/// The voice across the table once more, with a slider next to it while it plays.
fn ear(ui: &mut Ui, n: &mut Now) {
    let Some((id, now, loudest)) = n.loud.output.as_ref().map(|o| (o.id.clone(), o.loudness, o.loudest)) else { return };
    // Another output took over in the middle. The voice and the loudness from before belong to the old one.
    if n.keep.voice.as_ref().is_some_and(|v| v.0 != id) {
        n.keep.voice = None;
        n.hub.send(Cmd::Media(MediaCmd::Clip(None)));
    }
    let play = [("ear/play", t!("Play the voice"), Some(&*signs::PLAY), Kind::Quiet)];
    let Some(below) = n.keep.voice.as_ref().map(|v| v.1) else {
        if push(ui, &play).is_some() {
            n.keep.voice = Some((id, loudest - now));
            quietly(ui, n, now);
        }
        return;
    };
    if let Voice::Told(since, was) = n.keep.voice_is {
        push(ui, &play);
        // All numbers move by as much as the volume part believes. Then the loudness from before comes back, whatever it's called now.
        if (loudest - was).abs() > 0.05 || ui.now - since > 0.5 {
            n.hub.send(Cmd::Loud(LoudCmd::Loudness(loudest - below)));
            n.keep.voice = None;
        }
        return ui.later(0.03);
    }
    if let Voice::Asked(since) = n.keep.voice_is {
        // Only when it was seen to be quiet. If that never happens, better no voice than a shout.
        if now <= CALM + 2.0 {
            n.keep.voice_is = Voice::Heard;
            n.hub.send(Cmd::Media(MediaCmd::Clip(Some(Clip::Speech))));
        } else if ui.now - since > 3.0 {
            n.keep.voice_is = Voice::TooLoud;
        }
        ui.later(0.05);
    }
    let shown = n.keep.pulled.unwrap_or(now);
    let wish = level(ui, "ear/level", t!("How loud the voice is"), shown, (STAIRS.0, 90.0, 1.0));
    n.keep.pulled = climb(ui, &mut n.keep.way, &format!("ear/level {id}"), shown, wish);
    if let Some(v) = n.keep.pulled {
        n.hub.send(Cmd::Loud(LoudCmd::Loudness(v)));
    }
    ui.space(10.0);
    let Some(i) = push(ui, &[("ear/fits", t!("Sounds right"), Some(&signs::CHECK), Kind::Main), ("ear/stop", t!("Stop"), None, Kind::Quiet), ("ear/play", t!("Once more"), Some(&signs::PLAY), Kind::Quiet)]) else { return };
    match i {
        // This is a voice across a table now.
        0 => {
            n.hub.send(Cmd::Media(MediaCmd::Clip(None)));
            n.hub.send(Cmd::Loud(LoudCmd::SoundsLike(60.0)));
            n.keep.voice_is = Voice::Told(ui.now, loudest);
            ui.redo = true;
            return;
        }
        1 => n.hub.send(Cmd::Loud(LoudCmd::Loudness(loudest - below))),
        _ if n.keep.voice_is == Voice::Heard => return n.hub.send(Cmd::Media(MediaCmd::Clip(Some(Clip::Speech)))),
        _ => return quietly(ui, n, now),
    }
    n.keep.voice = None;
    n.hub.send(Cmd::Media(MediaCmd::Clip(None)));
    ui.redo = true;
}
