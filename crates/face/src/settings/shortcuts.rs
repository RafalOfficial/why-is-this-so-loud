//! Shortcuts: click one, press the keys, done.
use super::{
    Now,
    parts::{GAP, LABEL, PAD, note, push, topic},
};
use base::{Cmd, hub::AppCmd, settings::Keys, t};
use kit::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyW};

/// The person presses new keys for this one.
#[derive(Clone, Debug, PartialEq)]
pub struct Pressing {
    pub field: &'static str,
    since: f64,
    /// What is held so far, for example "Ctrl+Shift+".
    held: String,
    /// Why the last try was no good.
    no: Option<&'static str>,
}

/// Fields in `settings::Keys` in the order of this page.
pub const FIELDS: [&str; 11] = ["panel", "connect", "hush", "louder", "quieter", "next_output", "mute_mic", "fix_sound", "card", "bluetooth", "phone_music"];

fn words(field: &str) -> (&'static str, &'static str) {
    match field {
        "panel" => (t!("Open the panel"), ""),
        "connect" => (t!("Connect or disconnect the headphones"), ""),
        "hush" => (t!("Hush"), t!("Everything goes quiet. Again, and it comes back.")),
        "louder" => (t!("A little louder"), ""),
        "quieter" => (t!("A little quieter"), t!("Moves your limit, not Windows' volume.")),
        "next_output" => (t!("Next output"), t!("From the speakers to the headphones and back.")),
        "mute_mic" => (t!("Mute my microphone"), ""),
        "fix_sound" => (t!("Fix the sound"), ""),
        "card" => (t!("Show the battery card"), ""),
        "bluetooth" => (t!("Bluetooth on and off"), ""),
        _ => (t!("The phone's music on and off"), ""),
    }
}
pub fn value<'a>(k: &'a Keys, field: &str) -> Option<&'a str> {
    match field {
        "panel" => &k.panel,
        "connect" => &k.connect,
        "hush" => &k.hush,
        "louder" => &k.louder,
        "quieter" => &k.quieter,
        "next_output" => &k.next_output,
        "mute_mic" => &k.mute_mic,
        "fix_sound" => &k.fix_sound,
        "card" => &k.card,
        "bluetooth" => &k.bluetooth,
        _ => &k.phone_music,
    }
    .as_deref()
}
/// Never Ctrl+Alt with a letter: that writes ą in Poland and @ in Germany.
const IDEAS: [(&str, &str); 2] = [("connect", "Ctrl+Shift+F9"), ("hush", "Ctrl+Shift+F10")];

const NAMED: &[(u16, &str)] = &[
    (0x24, "Home"), (0x23, "End"), (0x21, "PageUp"), (0x22, "PageDown"), (0x2D, "Insert"), (0x2E, "Delete"),
    (0x25, "Left"), (0x26, "Up"), (0x27, "Right"), (0x28, "Down"), (0x20, "Space"), (0x0D, "Enter"), (0x09, "Tab"), (0x08, "Backspace"), (0x1B, "Esc"),
    (0x13, "Pause"), (0x91, "ScrollLock"), (0x2C, "PrintScreen"), (0x5D, "Menu"),
    (0x60, "Num0"), (0x61, "Num1"), (0x62, "Num2"), (0x63, "Num3"), (0x64, "Num4"), (0x65, "Num5"), (0x66, "Num6"), (0x67, "Num7"), (0x68, "Num8"), (0x69, "Num9"),
    (0x6A, "NumMultiply"), (0x6B, "NumPlus"), (0x6D, "NumMinus"), (0x6E, "NumComma"), (0x6F, "NumDivide"),
    (0xAD, "VolumeMute"), (0xAE, "VolumeDown"), (0xAF, "VolumeUp"), (0xB0, "NextTrack"), (0xB1, "PreviousTrack"), (0xB2, "StopMedia"), (0xB3, "PlayPause"),
    (0xB4, "Mail"), (0xB5, "MediaSelect"), (0xB6, "Launch1"), (0xB7, "Launch2"), (0xAC, "BrowserHome"),
];
/// The keys the way the app writes them: `Ctrl+Shift+F9`. `None` = only Ctrl, Alt or Shift so far.
pub fn text(key: u16, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    if matches!(key, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0x90 | 0xA0..=0xA5) {
        return None;
    }
    let name = match key {
        0x30..=0x39 | 0x41..=0x5A => (key as u8 as char).to_string(),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        _ => match NAMED.iter().find(|n| n.0 == key) {
            Some(n) => n.1.to_string(),
            None => {
                let c = unsafe { MapVirtualKeyW(key as u32, MAPVK_VK_TO_CHAR) } & 0xFFFF;
                char::from_u32(c).filter(|c| !c.is_control() && !c.is_whitespace()).map(|c| c.to_uppercase().to_string())?
            }
        },
    };
    Some(held(ctrl, alt, shift) + &name)
}
fn held(ctrl: bool, alt: bool, shift: bool) -> String {
    [(ctrl, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+")].iter().filter(|m| m.0).map(|m| m.1).collect()
}

/// Back to normal, whatever happened. Also called when the page or the window goes away.
pub fn stop(n: &mut Now) {
    if n.keep.pressing.take().is_some() {
        n.hub.send(Cmd::App(AppCmd::HoldKeys(false)));
    }
}

pub fn page(ui: &mut Ui, n: &mut Now) {
    listen(ui, n);
    let keys = n.set.keys.clone();
    if FIELDS.iter().all(|f| value(&keys, f).is_none()) && n.keep.pressing.is_none() {
        topic(ui, "ideas", &signs::KEYS, |ui| {
            let ink = ui.look.ink;
            ui.text(t!("Two to begin with"), LABEL, ink);
            ui.space(8.0);
            for (f, k) in IDEAS {
                let r = ui.take(34.0);
                let w = caps(ui, k, r.x, r.y + 2.0, true);
                ui.write_mid(words(f).0, Style::new(14.0).lines(2), ui.look.soft, Rect::new(r.x + w + 14.0, r.y, r.w - w - 14.0, r.h));
                ui.say(&format!("idea/{f}"), r, Node::new(Role::Text, words(f).0).value(k));
                ui.space(4.0);
            }
            ui.space(8.0);
            if push(ui, &[("ideas/use", t!("Use these two"), None, Kind::Main)]).is_some() {
                for (f, k) in IDEAS {
                    n.hub.send(Cmd::App(AppCmd::SetKey(f, Some(k.into()))));
                }
            }
        });
    }
    // Only what is there, or on its way, gets a line. The rest waits behind small buttons, so the page stays calm.
    let here = |n: &Now, f: &str| value(&keys, f).is_some() || n.keep.pressing.as_ref().is_some_and(|p| p.field == f) || n.app.key_problems.iter().any(|p| p.0 == f);
    let set: Vec<&'static str> = FIELDS.into_iter().filter(|f| here(n, f)).collect();
    let open: Vec<&'static str> = FIELDS.into_iter().filter(|f| !here(n, f)).collect();
    if !set.is_empty() {
        ui.card("keys", PAD, |ui| {
            for (i, f) in set.iter().enumerate() {
                if i > 0 {
                    ui.space(8.0);
                }
                row(ui, n, f, value(&keys, f));
            }
            ui.space(12.0);
            note(ui, t!("Click a field and press the keys. Backspace removes them, Esc leaves them as they are."));
        });
        ui.space(GAP);
    }
    if !open.is_empty() {
        ui.card("add", PAD, |ui| {
            let ink = ui.look.ink;
            ui.text(if set.is_empty() { t!("Or pick your own") } else { t!("Add another one") }, LABEL, ink);
            ui.space(1.0);
            note(ui, t!("Click what the keys should do, then press them."));
            ui.space(12.0);
            let ids: Vec<String> = open.iter().map(|f| format!("add/{f}")).collect();
            let all: Vec<(&str, &str, Option<&Sprite>, Kind)> = open.iter().zip(&ids).map(|(f, id)| (id.as_str(), words(f).0, Some(&*signs::PLUS), Kind::Quiet)).collect();
            if let Some(i) = push(ui, &all) {
                begin(ui, n, open[i]);
            }
        });
        ui.space(GAP);
    }
}

fn begin(ui: &mut Ui, n: &mut Now, f: &'static str) {
    if n.keep.pressing.is_none() {
        n.hub.send(Cmd::App(AppCmd::HoldKeys(true)));
    }
    n.keep.pressing = Some(Pressing { field: f, since: ui.now, held: String::new(), no: None });
    // The keyboard goes to the field that waits for the keys.
    ui.mem.focus = Some(format!("key/{f}"));
    ui.raw = true;
    ui.redo = true;
}

/// While somebody presses keys, all of them come here.
fn listen(ui: &mut Ui, n: &mut Now) {
    let Some(p) = n.keep.pressing.clone() else { return };
    ui.raw = true;
    // Nobody is there any more: the old shortcuts must not stay switched off.
    if ui.now - p.since > 20.0 {
        return stop(n);
    }
    ui.later(1.0);
    let Input::Raw { key, ctrl, alt, shift, win } = ui.input else { return };
    let plain = !ctrl && !alt && !shift;
    if plain && key == 0x1B {
        stop(n);
    } else if plain && matches!(key, 0x08 | 0x2E) {
        stop(n);
        n.hub.send(Cmd::App(AppCmd::SetKey(p.field, None)));
    } else if win {
        n.keep.pressing = Some(Pressing { no: Some(t!("Keys with the Windows key belong to Windows.")), since: ui.now, ..p });
    } else if let Some(t) = text(key, ctrl, alt, shift) {
        stop(n);
        n.hub.send(Cmd::App(AppCmd::SetKey(p.field, Some(t))));
    } else {
        n.keep.pressing = Some(Pressing { held: held(ctrl, alt, shift), since: ui.now, ..p });
    }
    ui.raw = n.keep.pressing.is_some();
    ui.redo = true;
}

fn row(ui: &mut Ui, n: &mut Now, f: &'static str, now: Option<&str>) {
    let l = ui.look;
    let (name, hint) = words(f);
    let problem = n.app.key_problems.iter().find(|p| p.0 == f).map(|p| p.1.clone());
    let mine = n.keep.pressing.clone().filter(|p| p.field == f);
    let top = ui.at;
    let field = (top.w * 0.44).clamp(168.0, 250.0);
    let tw = top.w - field - 16.0;
    let h = ui.measure(name, LABEL, tw).h as f32 / ui.s;
    let high = h + if hint.is_empty() { 0.0 } else { ui.measure(hint, Style::new(13.0), tw).h as f32 / ui.s };
    let r = Rect::new(top.x + top.w - field, top.y, field, 40.0);
    let y = top.y + ((40.0 - high) / 2.0).max(0.0);
    ui.write(name, LABEL, l.ink, top.x, y, tw);
    if !hint.is_empty() {
        ui.write(hint, Style::new(13.0), l.soft, top.x, y + h, tw);
    }
    let said = match (&mine, now) {
        (Some(_), _) => t!("Press the keys now"),
        (None, Some(k)) => k,
        (None, None) => t!("not set"),
    };
    let id = format!("key/{f}");
    let t = ui.touch(&id, r, Node::new(Role::Button, name).value(said).hint(t!("Click, then press the new keys.")));
    let warm = ui.ease(&format!("{id}/warm"), if t.hover || mine.is_some() { 1.0 } else { 0.0 }, 0.12);
    ui.block(r, SMALL, l.air.mix(l.lift, 0.45 + 0.55 * warm), 255);
    let inner = r.shrink(8.0, 5.0);
    if let Some(p) = &mine {
        let d = ui.d();
        ui.outline(r, SMALL, l.ink);
        if p.held.is_empty() {
            ui.write_mid(t!("Press the keys now"), Style::new(14.0).center().one_line(), l.ink, inner);
        } else {
            let w = caps_wide(ui, &p.held);
            let x = r.x + (r.w - w - 6.0 * d) / 2.0;
            caps(ui, p.held.trim_end_matches('+'), x, inner.y, true);
            if ui.still || (ui.now * 2.0) as i64 % 2 == 0 {
                ui.block(Rect::new(x + w + 3.0 * d, inner.bottom() - 4.0 * d, 3.0 * d, d), &[], l.ink, 255);
            }
            ui.later(0.5);
        }
    } else if let Some(k) = now {
        let w = caps_wide(ui, k);
        if w <= inner.w {
            caps(ui, k, r.x + (r.w - w) / 2.0, inner.y, problem.is_none());
        } else {
            ui.write_mid(k, Style::new(13.5).medium().center().one_line(), l.ink, inner);
        }
    } else {
        ui.write_mid(t!("not set"), Style::new(14.0).center().one_line(), l.soft, inner);
    }
    ui.ring(r, t);
    ui.at.y = (top.y + high).max(r.bottom());
    if let Some(p) = mine.as_ref().and_then(|m| m.no.map(String::from)).or(problem.filter(|_| mine.is_none())) {
        ui.space(3.0);
        let at = ui.at;
        ui.sign(&signs::WARN, Rect::new(at.x - 2.0, at.y - 1.0, 24.0, 22.0), l.hot);
        let end = ui.inside(Rect::new(at.x + 30.0, at.y, at.w - 30.0, 0.0), |ui| ui.text(&p, Style::new(13.0), l.hot));
        ui.at.y = end + 4.0;
    }
    if t.clicked {
        if mine.is_some() {
            stop(n);
        } else {
            begin(ui, n, f);
        }
        ui.redo = true;
    } else if mine.is_some() && ui.input == Input::Down && !t.down {
        // A click somewhere else.
        stop(n);
        ui.redo = true;
    }
}

const CAP: Style = Style::new(13.0).medium().one_line();
fn parts(keys: &str) -> Vec<&str> {
    // The key itself can be "+".
    let k = keys.trim_end_matches('+');
    let mut v: Vec<&str> = k.split('+').filter(|p| !p.is_empty()).collect();
    if keys.ends_with("++") {
        v.push("+");
    }
    v
}
fn cap_wide(ui: &Ui, t: &str) -> f32 {
    (ui.wide(t, CAP) + 14.0).max(30.0)
}
fn caps_wide(ui: &Ui, keys: &str) -> f32 {
    parts(keys).iter().map(|p| cap_wide(ui, p) + 4.0).sum::<f32>() - 4.0
}
/// Keys as little keys, 30 units high. Returns how wide they are.
fn caps(ui: &mut Ui, keys: &str, x: f32, y: f32, good: bool) -> f32 {
    let l = ui.look;
    let d = ui.d();
    let mut at = x;
    for p in parts(keys) {
        let w = cap_wide(ui, p);
        let r = Rect::new(at, y, w, 30.0);
        let (top, low, ink) = if l.night { (Rgb(0x6A578C), Rgb(0x1A1229), l.ink) } else { (l.white, l.soft, l.ink) };
        ui.block(r, SMALL, low, 255);
        ui.block(Rect { h: 30.0 - d, ..r }, SMALL, top, 255);
        ui.write_mid(p, CAP.center(), if good { ink } else { l.hot }, Rect { h: 30.0 - d, ..r });
        at += w + 4.0;
    }
    at - x - 4.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_written_as_the_app_reads_them() {
        assert_eq!(text(0x78, true, false, true).as_deref(), Some("Ctrl+Shift+F9"));
        assert_eq!(text(0x41, true, true, false).as_deref(), Some("Ctrl+Alt+A"));
        assert_eq!(text(0x21, false, true, false).as_deref(), Some("Alt+PageUp"));
        assert_eq!(text(0xB3, false, false, false).as_deref(), Some("PlayPause"));
        assert_eq!(text(0x10, false, false, true), None);
        assert_eq!(parts("Ctrl+Shift+F9"), ["Ctrl", "Shift", "F9"]);
        assert_eq!(parts("Ctrl++"), ["Ctrl", "+"]);
    }
    #[test]
    fn every_field_of_the_settings_is_here() {
        let v = serde_json::to_value(Keys::default()).unwrap();
        let mut all: Vec<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        let mut here = FIELDS.to_vec();
        all.sort();
        here.sort();
        assert_eq!(all, here);
    }
}
