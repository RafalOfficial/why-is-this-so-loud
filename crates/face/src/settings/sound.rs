//! Outputs, microphones and calls, and the button that repairs the sound.
use super::{
    Now, marks,
    parts::{GAP, HINT, LABEL, PAD, bar, between, note, push, push_in, push_wide, topic, when},
};
use base::{
    Cmd,
    hub::AppCmd,
    media::MediaCmd,
    settings::{CallMode, MyMic, Output},
    sound::{Busy, Endpoint, SoundCmd, Why},
    t,
};
use kit::*;

/// The short name of an output or microphone, without what Windows adds in its own language.
fn short(e: &Endpoint) -> &str {
    if e.device.is_empty() { &e.name } else { &e.device }
}

pub fn page(ui: &mut Ui, n: &mut Now) {
    phone_quality(ui, n);
    outputs(ui, n);
    follow(ui, n);
    microphone(ui, n);
    fix(ui, n);
    n.more(ui, "sound", rest);
}

/// A program uses the headphones' microphone right now, and that's why everything sounds like a phone call.
fn phone_quality(ui: &mut Ui, n: &mut Now) {
    let Some((address, _, program)) = n.sound.in_call_quality.clone() else { return };
    let other = n.sound.mics.iter().find(|m| m.address != Some(address)).cloned();
    topic(ui, "phone-quality", &signs::WARN, |ui| {
        let ink = ui.look.ink;
        ui.text(&t!("{} uses the microphone of your headphones", program), LABEL, ink);
        ui.space(1.0);
        note(ui, t!("That's why everything sounds like a phone call right now. With another microphone the good sound comes back."));
        if let Some(m) = other {
            ui.space(12.0);
            let label = t!("Use {}", short(&m));
            if push(ui, &[("phone-quality/mic", &label, Some(&signs::MIC), Kind::Main)]).is_some() {
                n.hub.send(Cmd::Sound(SoundCmd::Mic(m.id.clone())));
            }
        }
    });
}

/// As the volume part sees it: by the person's word, else by what Windows calls it.
fn is_headphones(n: &Now, e: &Endpoint) -> bool {
    n.set.output(&e.id).headphones.unwrap_or(e.headphones)
}

fn outputs(ui: &mut Ui, n: &mut Now) {
    let all = n.sound.outputs.clone();
    ui.card("outputs", PAD, |ui| {
        let l = ui.look;
        ui.text(t!("Everything plays on"), LABEL, l.ink);
        ui.space(8.0);
        if all.is_empty() {
            note(ui, t!("Windows has no output right now. Plug in speakers or connect your headphones."));
        }
        let mut focus = None;
        for (i, o) in all.iter().enumerate() {
            let r = ui.take(44.0);
            let id = format!("output/{i}");
            let t = ui.touch(&id, r, Node::new(Role::Radio, short(o)).hint(o.name.as_str()).on(o.default));
            let on = ui.ease(&format!("{id}/on"), if o.default { 1.0 } else if t.hover { 0.35 } else { 0.0 }, 0.14);
            if on > 0.01 {
                ui.block(r, SMALL, if o.default { l.air.mix(l.btn, on) } else { l.air.mix(l.lift, on * 2.0) }, 255);
            }
            let (ink, soft) = if o.default { (l.btn_ink, l.btn_ink.mix(l.btn, 0.25)) } else { (l.ink, l.soft) };
            ui.sign(if is_headphones(n, o) { &signs::HEADPHONES } else { &signs::SPEAKER }, Rect::new(r.x + 8.0, r.y, 32.0, r.h), ink);
            let x = r.x + 52.0;
            let end = r.right() - 44.0;
            let own = o.name != short(o);
            if own {
                ui.write(short(o), LABEL.one_line(), ink, x, r.y + 3.0, end - x);
                ui.write(&o.name, Style::new(12.5).one_line(), soft, x, r.y + 22.0, end - x);
            } else {
                ui.write_mid(short(o), LABEL.one_line(), ink, Rect::new(x, r.y, end - x, r.h));
            }
            if o.default {
                ui.sign(&signs::CHECK, Rect::new(r.right() - 38.0, r.y, 28.0, r.h), ink);
            }
            ui.ring(r.shrink(5.0, 5.0), t);
            if t.clicked && !o.default {
                n.hub.send(Cmd::Sound(SoundCmd::Output(o.id.clone())));
            }
            // The arrow keys only walk: nobody wants to hear every output on the way to the last one.
            if t.steps != 0 {
                focus = Some(format!("output/{}", (i as i32 - t.steps).rem_euclid(all.len() as i32)));
            }
            ui.space(4.0);
        }
        ui.space(-4.0);
        if focus.is_some() {
            ui.mem.focus = focus;
        }
    });
    ui.space(GAP);
}

fn follow(ui: &mut Ui, n: &mut Now) {
    let s = n.set.sound.clone();
    topic(ui, "follow", &signs::HEADPHONES, |ui| {
        n.flag(ui, "follow/on", t!("The sound follows the headphones"), t!("When they connect, everything moves over to them, calls too."), s.follow, |s, v| s.sound.follow = v);
        if s.follow {
            ui.space(16.0);
            n.flag(ui, "follow/back", t!("And goes back when they leave"), t!("To where it was before."), s.back, |s, v| s.sound.back = v);
        }
        between(ui);
        if let Some(v) = ui.switch("gentle", t!("New headphones start gently"), t!("Only the first time. After that, your limit takes care of it."), s.gentle_start.is_some()) {
            n.change(|s| s.sound.gentle_start = v.then_some(50));
        }
        if let Some(g) = s.gentle_start {
            ui.space(6.0);
            if let Some(v) = bar(ui, "gentle/level", t!("Windows' volume at the start, at most"), &t!("at most {}%", g), &t!("at most {}%", 100), g as f32, (5.0, 100.0, 5.0)) {
                n.change(|s| s.sound.gentle_start = Some(v as u8));
            }
        }
    });
}

fn microphone(ui: &mut Ui, n: &mut Now) {
    let s = n.set.sound.clone();
    topic(ui, "mic", &signs::MIC, |ui| {
        let kinds = [MyMic::Keep, MyMic::Ask, MyMic::Leave];
        let now = kinds.iter().position(|k| *k == s.my_mic).unwrap_or(0);
        if let Some(i) = ui.choice("mic/kind", t!("My microphone stays"), t!("Windows likes to switch to the microphone in the headphones. Then all sound drops to the quality of a phone call."), &[t!("Always"), t!("Ask me"), t!("Windows decides")], now) {
            n.change(|s| s.sound.my_mic = kinds[i]);
        }
        if s.my_mic == MyMic::Keep {
            ui.space(12.0);
            let mics: Vec<Endpoint> = n.sound.mics.iter().filter(|m| m.address.is_none()).cloned().collect();
            let mut names: Vec<String> = vec![t!("The one I used before").into()];
            names.extend(mics.iter().map(|m| m.name.clone()));
            let at = s.mic.as_ref().and_then(|id| mics.iter().position(|m| m.id == *id)).map_or(0, |i| i + 1);
            let gone = s.mic.is_some() && at == 0;
            if let Some(i) = ui.pick("mic/which", "", "", &names, Some(at)) {
                let to = i.checked_sub(1).and_then(|i| mics.get(i)).map(|m| m.id.clone());
                n.change(|s| s.sound.mic = to.clone());
            }
            if gone {
                ui.space(6.0);
                note(ui, t!("The microphone you picked isn't there right now."));
            }
        }
        between(ui);
        let kinds = [CallMode::Normal, CallMode::Off, CallMode::OnlyInCalls];
        let now = kinds.iter().position(|k| *k == s.call_mode).unwrap_or(0);
        if let Some(i) = ui.choice("call-mode", t!("The microphone in the headphones"), t!("Switched off, they connect faster and no program can drop them to phone quality. The battery of other makers may not be seen then."), &[t!("On"), t!("Off"), t!("Only during calls")], now) {
            n.change(|s| s.sound.call_mode = kinds[i]);
        }
        if s.call_mode == CallMode::OnlyInCalls {
            ui.space(14.0);
            call_programs(ui, n);
        }
    });
}

fn fix(ui: &mut Ui, n: &mut Now) {
    topic(ui, "fix", &signs::WRENCH, |ui| {
        let ink = ui.look.ink;
        let step = match n.sound.busy {
            Some(Busy::Fixing { step }) => Some(step),
            _ => None,
        };
        ui.text(if n.sound.dead { t!("Windows' sound system has stopped") } else { t!("Silent, choppy, or like an old phone?") }, LABEL, ink);
        ui.space(1.0);
        note(ui, &match step {
            Some(s) => t!("Trying way {} of 4. This takes a few seconds.", s),
            None if n.sound.dead => t!("All outputs are gone at once. Often it comes back when this is tried, otherwise the PC needs a restart.").into(),
            None => t!("The fox tries four ways, the gentlest first, and stops as soon as it sounds right.").into(),
        });
        ui.space(12.0);
        if let Some(s) = step {
            let d = ui.d();
            let r = ui.take(38.0);
            for i in 0..4 {
                let on = i < s as i32;
                let blink = i + 1 == s as i32 && !ui.still && (ui.now * 2.5) as i64 % 2 == 0;
                ui.block(Rect::new(r.x + (i * 16) as f32 * d, r.y + 13.0, 14.0 * d, 4.0 * d), SMALL, if on && !blink { ui.look.acc } else { ui.look.lift }, 255);
            }
            ui.say("fix/step", r, Node::new(Role::Progress, t!("Fixing the sound")).number(s as f32, 0.0, 4.0, 1.0));
            ui.later(0.2);
        } else if push(ui, &[("fix/go", t!("Fix the sound"), None, Kind::Main)]).is_some() {
            n.hub.send(Cmd::Sound(SoundCmd::Fix));
        }
    });
}

// ---- more ----

fn rest(ui: &mut Ui, n: &mut Now) {
    let s = n.set.sound.clone();
    topic(ui, "more/calls", &signs::PHONE, |ui| {
        n.flag(ui, "quality-note", t!("Say who switched to phone quality"), t!("A small note with the name of the program."), s.call_quality_note, |s, v| s.sound.call_quality_note = v);
    });
    topic(ui, "more/mic", &signs::MIC, |ui| {
        n.flag(ui, "hold-mic", t!("Keep my microphone's level"), t!("Some programs turn it up and down by themselves. The fox puts it back."), s.hold_mic_level, |s, v| s.sound.hold_mic_level = v);
        ui.space(12.0);
        let muted = n.sound.mic_muted;
        if push(ui, &[("mic/mute", if muted { t!("Microphone on again") } else { t!("Mute my microphone") }, Some(if muted { &signs::MIC } else { &signs::MIC_OFF }), Kind::Quiet)]).is_some() {
            n.hub.send(Cmd::Sound(SoundCmd::MuteMic(!muted)));
        }
    });
    topic(ui, "more/move", &signs::SPEAKER, |ui| {
        n.flag(ui, "hush-speakers", t!("Speakers stay silent while the sound moves"), t!("So your music isn't heard in the room for a second."), s.hush_speakers, |s, v| s.sound.hush_speakers = v);
        between(ui);
        n.flag(ui, "output-note", t!("A note when the output changes"), t!("With a slider for your limit."), s.output_note, |s, v| s.sound.output_note = v);
    });
    which(ui, n);
    phone(ui, n);
    drops(ui, n);
}

/// Which programs are calls. "Only during calls" and "Voices first" go by this list.
pub fn call_programs(ui: &mut Ui, n: &mut Now) {
    let all = n.set.sound.call_programs.clone();
    note(ui, t!("These programs count as calls. Click one to take it off the list:"));
    ui.space(6.0);
    let ids: Vec<String> = all.iter().map(|p| format!("call/{p}")).collect();
    let names: Vec<String> = all.iter().map(|p| nice(p)).collect();
    let chips: Vec<(&str, &str, Option<&Sprite>, Kind)> = ids.iter().zip(&names).map(|(i, n)| (i.as_str(), n.as_str(), Some(&*signs::CLOSE), Kind::Quiet)).collect();
    if let Some(i) = push(ui, &chips) {
        n.change(|s| s.sound.call_programs.retain(|p| *p != all[i]));
    }
    ui.space(12.0);
    let id = "call/new";
    let shown = n.keep.typed.get(id).cloned().unwrap_or_default();
    let (typed, enter) = ui.edit(id, t!("Another program"), t!("Another one, for example viber.exe"), &shown, 60);
    let now = typed.clone().unwrap_or(shown);
    let good = exe_name(&now);
    if let Some(t) = typed {
        n.keep.typed.insert(id.into(), t);
    }
    if good.is_some() {
        ui.space(8.0);
        if push(ui, &[("call/add", t!("Add"), Some(&signs::PLUS), Kind::Quiet)]).is_some() || enter {
            let e = good.unwrap_or_default();
            n.change(|s| {
                if !s.sound.call_programs.contains(&e) {
                    s.sound.call_programs.push(e.clone());
                }
            });
            n.keep.typed.remove(id);
            ui.redo = true;
        }
    }
}
/// `discord.exe` as people say it.
fn nice(exe: &str) -> String {
    let s = exe.trim_end_matches(".exe").replace(['-', '_'], " ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or(s)
}
/// What somebody typed, as the name of a program's file. `None` = that can't be one.
pub fn exe_name(t: &str) -> Option<String> {
    let t = t.trim().trim_matches('"').to_lowercase();
    let t = t.rsplit(['\\', '/']).next().unwrap_or_default().trim().to_string();
    if t.is_empty() || t.chars().any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')) || t == ".exe" {
        return None;
    }
    Some(if t.ends_with(".exe") { t } else { format!("{t}.exe") })
}

/// Which outputs are headphones. Windows can't tell wired ones from speakers.
fn which(ui: &mut Ui, n: &mut Now) {
    let all = n.sound.outputs.clone();
    if all.is_empty() {
        return;
    }
    topic(ui, "more/which", &signs::EAR, |ui| {
        let ink = ui.look.ink;
        ui.text(t!("Which of these are headphones?"), LABEL, ink);
        ui.space(1.0);
        note(ui, t!("With a cable Windows can't tell them from speakers. With headphones the fox is more careful: they get a highest level."));
        for (i, o) in all.iter().enumerate() {
            ui.space(14.0);
            let on = is_headphones(n, o);
            if let Some(v) = ui.switch(&format!("which/{i}"), short(o), "", on) {
                n.change(|s| {
                    let e = s.outputs.entry(o.id.clone()).or_insert_with(Output::default);
                    (e.name, e.headphones) = (o.name.clone(), Some(v));
                });
            }
        }
    });
}

fn phone(ui: &mut Ui, n: &mut Now) {
    let m = n.media.clone();
    topic(ui, "more/phone", &signs::PHONE, |ui| {
        let l = ui.look;
        ui.text(t!("Your phone's music through this PC"), LABEL, l.ink);
        ui.space(1.0);
        note(ui, if m.phones.is_empty() { t!("Pair the phone with Windows once, then it shows up here.") } else { t!("Then phone and PC play into the same headphones, at the same loudness.") });
        for (i, (id, name)) in m.phones.iter().enumerate() {
            ui.space(10.0);
            let on = m.phone.as_ref() == Some(id);
            let label = if on { t!("Stop") } else { t!("Play here") };
            let r = ui.take(38.0);
            let w = push_wide(ui, label, None);
            ui.write_mid(name, Style::new(14.5).one_line(), l.ink, Rect { w: r.w - w - 14.0, ..r });
            ui.say(&format!("phone/{i}/name"), Rect { w: r.w - w - 14.0, ..r }, Node::new(Role::Text, name.as_str()));
            if push_in(ui, &format!("phone/{i}"), Rect::new(r.right() - w, r.y, w, 38.0), label, None, Kind::Quiet) {
                n.hub.send(Cmd::Media(MediaCmd::Phone((!on).then(|| id.clone()))));
            }
        }
        if !m.phones.is_empty() {
            ui.space(16.0);
            n.flag(ui, "phone/private", t!("Silent when the sound moves to the speakers"), t!("So nobody else hears what you listen to on your phone."), n.set.sound.phone_private, |s, v| s.sound.phone_private = v);
        }
        if m.phones.is_empty() {
            ui.space(12.0);
            if push(ui, &[("phone/pair", t!("Open the Bluetooth page"), None, Kind::Quiet)]).is_some() {
                n.hub.send(Cmd::App(AppCmd::WindowsPage("ms-settings:bluetooth")));
            }
        }
    });
}

/// Why the sound dropped, in words.
pub fn why(w: &Why) -> String {
    match w {
        // Without the keys from a Mac, 0 means "less than 10".
        Why::Battery(0) => t!("The battery was below 10%.").into(),
        Why::Battery(p) => t!("The battery was at {}%.", p),
        Why::Microphone(p) => t!("{} opened their microphone.", p),
        Why::WeakSignal(_) => t!("They were too far away.").into(),
        Why::Gone => t!("They left for another device, or were switched off.").into(),
        Why::SoundSystem => t!("Windows' sound system stopped.").into(),
        Why::Unknown => t!("No reason to be seen. Most likely the radio.").into(),
    }
}

fn drops(ui: &mut Ui, n: &mut Now) {
    let all = n.sound.drops.clone();
    topic(ui, "more/drops", &marks::BROKEN, |ui| {
        let l = ui.look;
        ui.text(t!("When the sound dropped"), LABEL, l.ink);
        ui.space(1.0);
        if all.is_empty() {
            note(ui, t!("Not once in the last days."));
            return;
        }
        note(ui, t!("The last times, and why."));
        for (i, x) in all.iter().take(6).enumerate() {
            ui.space(10.0);
            let time = when(x.at);
            let tw = ui.wide(&time, HINT) + 2.0;
            let top = ui.at;
            let long = match x.ms {
                Some(ms) if ms < 950 => t!("{}, for a moment", x.headset),
                Some(ms) => t!("{}, {} s", x.headset, (ms as f32 / 1000.0).round()),
                None => x.headset.clone(),
            };
            ui.write(&long, Style::new(14.0).medium().one_line(), l.ink, top.x, top.y, top.w - tw - 12.0);
            ui.write(&time, HINT.right().one_line(), l.soft, top.x + top.w - tw, top.y, tw);
            let reason = why(&x.why);
            let h = ui.write(&reason, HINT, l.soft, top.x, top.y + 20.0, top.w);
            let r = ui.take(20.0 + h);
            ui.say(&format!("drop/{i}"), r, Node::new(Role::Text, long).value(format!("{time}. {reason}")));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn program_names_are_understood() {
        for (t, e) in [("viber", "viber.exe"), (" Viber.EXE ", "viber.exe"), ("\"C:\\Program Files\\Zoom\\Zoom.exe\"", "zoom.exe")] {
            assert_eq!(exe_name(t).as_deref(), Some(e), "{t}");
        }
        assert!(["", "  ", ".exe", "a?b"].iter().all(|t| exe_name(t).is_none()));
        assert_eq!(nice("ms-teams.exe"), "Ms teams");
    }
}
