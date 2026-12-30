//! AirPods and other headphones: one card per pair, what happens by itself, and everything for people who want more.
use super::{
    Now, history, marks,
    parts::{GAP, LABEL, PAD, between, link, note, push, push_in, push_wide, topic, waits},
};
use crate::{
    art,
    cards::back,
    fox::{Mood, Wears},
    panel::{ago, percent},
    pets::{self, Pose},
};
use base::{
    Cmd,
    hub::AppCmd,
    media::MediaCmd,
    pods::{Battery, Doing, PairView, Radio, Shape as Kind0, Sure},
    settings::{AutoConnect, AutoPause, MyMic, Pair, address_key},
    sound::{Busy, Headset, SoundCmd},
    t,
};
use kit::*;
use std::time::SystemTime;

/// Where one learns how to get the keys.
pub const KEYS_PAGE: &str = "https://github.com/RafalOfficial/why-is-this-so-loud/blob/main/docs/keys-from-a-mac.md";

/// One pair, from what the adverts and Windows know about it.
#[derive(Clone)]
pub struct One {
    pub address: u64,
    pub name: String,
    pub model: String,
    pub shape: Kind0,
    pub heard: Option<PairView>,
    pub set: Option<Headset>,
}
impl One {
    pub fn connected(&self) -> bool {
        self.set.as_ref().is_some_and(|h| h.connected)
    }
    /// Its adverts were heard a moment ago.
    pub fn near(&self) -> bool {
        self.heard.as_ref().and_then(|p| p.heard).is_some_and(|t| secs(t) < 60)
    }
}
fn secs(t: SystemTime) -> u64 {
    SystemTime::now().duration_since(t).map_or(0, |d| d.as_secs())
}

/// All pairs that are set up on this PC, the connected one first.
pub fn all(n: &Now) -> Vec<One> {
    let mut v: Vec<One> = n
        .pods
        .pairs
        .iter()
        .map(|p| One { address: p.address, name: p.name.clone(), model: p.model.clone(), shape: p.shape, heard: Some(p.clone()), set: n.sound.headsets.iter().find(|h| h.address == p.address).cloned() })
        .collect();
    for h in &n.sound.headsets {
        if !v.iter().any(|o| o.address == h.address) {
            let own = n.set.pair(h.address).name;
            v.push(One { address: h.address, name: own.unwrap_or_else(|| h.name.clone()), model: String::new(), shape: Kind0::Other, heard: None, set: Some(h.clone()) });
        }
    }
    // No part speaks of a pair that is left alone. Only the settings still know it, and somebody may want it back.
    for (k, p) in n.set.pairs.iter().filter(|(_, p)| p.ignore) {
        let Ok(address) = u64::from_str_radix(k, 16) else { continue };
        if !v.iter().any(|o| o.address == address) {
            v.push(One { address, name: p.name.clone().unwrap_or_else(|| t!("Headphones").into()), model: String::new(), shape: Kind0::Other, heard: None, set: None });
        }
    }
    v.sort_by_key(|o| (!o.connected(), !o.near()));
    v
}
/// The fox has nothing to do with this pair any more. Afterwards nobody but the settings knows what it's called.
fn leave_alone(n: &Now, o: &One) {
    n.change(|s| {
        let e = s.pairs.entry(address_key(o.address)).or_default();
        e.ignore = true;
        e.name.get_or_insert_with(|| o.name.clone());
    });
}

pub fn page(ui: &mut Ui, n: &mut Now) {
    let pairs = all(n);
    let (left_alone, shown): (Vec<One>, Vec<One>) = pairs.into_iter().partition(|o| n.set.pair(o.address).ignore);
    if n.pods.radio == Radio::Off || n.sound.bluetooth_on == Some(false) {
        off(ui, n);
    } else if shown.is_empty() && left_alone.is_empty() {
        nobody(ui, n);
    }
    for (i, o) in shown.iter().enumerate() {
        // The first one always gets the big card, the others only when they are here.
        if i == 0 || o.connected() || o.near() {
            card(ui, n, o);
        } else {
            small(ui, n, o);
        }
    }
    for o in &left_alone {
        alone(ui, n, o);
    }
    // Only AirPods and Beats say when they are in an ear, in their case, or busy elsewhere. Whoever has none of them sees at once what
    // that means here. Without any headphones everything can be picked, for the ones that come.
    let mute = !shown.is_empty() && shown.iter().all(|o| o.heard.is_none());
    if mute {
        topic(ui, "others", &signs::INFO, |ui| note(ui, t!("Your headphones don't tell the PC when they are in your ears or in their case. What is pale here works only with AirPods and Beats.")));
    }
    ui.greyed(mute, |ui| {
        ears(ui, n, &shown);
        case(ui, n);
    });
    by_itself(ui, n, mute);
    let everyone: Vec<One> = shown.into_iter().chain(left_alone).collect();
    n.more(ui, "headphones", |ui, n| rest(ui, n, &everyone, mute));
}

// ---- the pairs ----

/// What this pair is doing, in one sentence.
pub fn doing(o: &One, busy: Option<&Busy>, mic: Option<&str>) -> String {
    match busy {
        Some(Busy::Connecting { address, .. }) if *address == o.address => return t!("One moment.").into(),
        Some(Busy::Disconnecting { address }) if *address == o.address => return t!("Letting them go.").into(),
        _ => {}
    }
    if o.connected() {
        let mut s = match o.heard.as_ref().and_then(|p| p.minutes_left) {
            Some(m) if m >= 90 => t!("Connected. About {} hours left.", (m as f32 / 60.0).round()),
            Some(m) => t!("Connected. About {} minutes left.", (m as f32 / 5.0).round() * 5.0),
            None => t!("Connected.").to_string(),
        };
        if let Some(m) = mic {
            s = format!("{s} {}", t!("{} stays your microphone.", m));
        }
        return s;
    }
    let Some(p) = o.heard.as_ref().filter(|_| o.near()) else {
        return if o.heard.is_some() { t!("Not here right now.") } else { t!("Not connected.") }.into();
    };
    if p.sure == Sure::Several {
        return t!("Several AirPods are close by, so nothing happens by itself.").into();
    }
    let worn = p.ears.left == Some(true) || p.ears.right == Some(true);
    match p.doing {
        Doing::Call => t!("In a call on another device."),
        Doing::Playing if worn => t!("Playing on another device."),
        Doing::Playing | Doing::Idle => t!("Connected to another device."),
        _ if p.in_case => t!("In the case, close by."),
        _ => t!("Close by and free."),
    }
    .into()
}

/// The button keeps its width, whatever it says.
fn wide(ui: &Ui, least: f32) -> f32 {
    let busy = push_wide(ui, t!("Connecting"), None) + 8.0 * ui.d() + 8.0;
    [push_wide(ui, t!("Connect"), None), push_wide(ui, t!("Disconnect"), None), busy].into_iter().fold(least, f32::max)
}
fn connecting(n: &Now, o: &One) -> bool {
    matches!(n.sound.busy, Some(Busy::Connecting { address, .. }) if address == o.address)
}

fn connect(ui: &mut Ui, n: &Now, o: &One, r: Rect, key: &str) {
    let id = format!("{key}/connect");
    let busy = connecting(n, o);
    let (label, kind) = if o.connected() { (t!("Disconnect"), Kind::Quiet) } else { (t!("Connect"), Kind::Main) };
    if push_in(ui, &id, r, if busy { "" } else { label }, None, if busy { Kind::Quiet } else { kind }) {
        n.hub.send(Cmd::App(AppCmd::ToggleHeadphones(o.address)));
    }
    if !busy {
        return;
    }
    // The word, and three dots behind it that take turns.
    let word = t!("Connecting");
    ui.rename(&id, word);
    let (l, d) = (ui.look, ui.d());
    let st = Style::new(14.5).medium().one_line();
    let dots = 8.0 * d;
    let w = ui.wide(word, st).min(r.w - dots - 18.0);
    let x = r.x + (r.w - w - 8.0 - dots) / 2.0;
    ui.write_mid(word, st, l.ink, Rect::new(x, r.y, w + 1.0, r.h));
    let now = (ui.now / 0.3) as i32 % 3;
    for i in 0..3 {
        let c = if i == now && !ui.still { l.ink } else { l.soft.mix(l.lift, 0.45) };
        ui.block(Rect::new(x + w + 8.0 + (i * 3) as f32 * d, r.y + r.h / 2.0 + 1.0, 2.0 * d, 2.0 * d), &[], c, 255);
    }
    if !ui.still {
        ui.later(0.1);
    }
}

/// Name with a pencil behind it, or the field to write a new one.
fn title(ui: &mut Ui, n: &mut Now, o: &One, key: &str) {
    if let Some((a, text)) = n.keep.rename.clone().filter(|r| r.0 == o.address) {
        let (new, done) = ui.edit(&format!("{key}/name"), t!("Name"), &o.model, &text, 32);
        let text = new.unwrap_or(text);
        ui.space(8.0);
        let hit = push(ui, &[(&format!("{key}/save"), t!("Save"), None, Kind::Main), (&format!("{key}/cancel"), t!("Cancel"), None, Kind::Quiet)]);
        if done || hit == Some(0) {
            let name = text.trim().to_string();
            n.change(|s| s.pairs.entry(address_key(a)).or_insert_with(Pair::default).name = (!name.is_empty()).then(|| name.clone()));
            n.keep.rename = None;
        } else if hit == Some(1) || ui.key(Key::Esc) {
            n.keep.rename = None;
        } else {
            n.keep.rename = Some((a, text));
        }
        ui.redo |= n.keep.rename.is_none();
        return;
    }
    let l = ui.look;
    let st = Style::new(20.0).bold().one_line();
    let r = ui.take(28.0);
    let w = ui.wide(&o.name, st).min(r.w - 40.0);
    ui.write(&o.name, st, l.ink, r.x, r.y, w + 1.0);
    ui.say(&format!("{key}/title"), Rect { w, ..r }, Node::new(Role::Heading, o.name.as_str()));
    let b = Rect::new(r.x + w + 6.0, r.y, 32.0, 28.0);
    let id = format!("{key}/rename");
    let t = ui.touch(&id, b, Node::new(Role::Button, t!("Rename")));
    let warm = ui.ease(&format!("{id}/warm"), if t.hover { 1.0 } else { 0.0 }, 0.12);
    if warm > 0.01 {
        ui.block(b, SMALL, l.air.mix(l.lift, warm), 255);
    }
    ui.sign(&marks::PENCIL, b, l.soft.mix(l.ink, warm));
    ui.tip(&id, b, t!("Rename"));
    ui.ring(b, t);
    if t.clicked {
        n.keep.rename = Some((o.address, o.name.clone()));
        ui.mem.focus = Some(format!("{key}/name"));
        ui.redo = true;
    }
}

/// The pair as a small photo: worn by the fox while it's connected, else its case, or the person's own picture.
fn photo(ui: &mut Ui, n: &mut Now, o: &One, r: Rect, key: &str) {
    let l = ui.look;
    let old = ui.c.clip(ui.px(r));
    ui.block(r, SMALL, l.lift, 255);
    let own = n.keep.pictures.get(n.set.pair(o.address).picture.as_deref());
    if let Some(i) = own {
        // As big as fits, in the middle.
        let k = (r.w / i.w as f32).min(r.h / i.h as f32);
        let (pw, ph) = (i.w as f32 * k, i.h as f32 * k);
        let q = ui.px(Rect::new(r.x + (r.w - pw) / 2.0, r.y + (r.h - ph) / 2.0, pw, ph));
        ui.c.picture(i.w, i.h, &i.px, q);
    } else {
        let f = ui.fine();
        let (w, h) = ((r.w / f - 0.01).ceil() as i32, (r.h / f - 0.01).ceil() as i32);
        let (mut s, floor) = back::note(w, h, true, l.night);
        if o.connected() {
            let plays = o.heard.as_ref().is_some_and(|p| p.doing == Doing::Playing);
            // His head goes with the music.
            let nod = if plays && !ui.still { ((ui.now * 1.8 * std::f64::consts::PI).sin() as f32).max(0.0) } else { 0.0 };
            let wears = if o.shape == Kind0::Buds { Wears::Buds } else { Wears::Headphones };
            let him = pets::draw(&Pose { mood: if plays { Mood::Happy } else { Mood::Calm }, t: if ui.still { 0.0 } else { ui.now as f32 }, nod, wears, ..Default::default() });
            // With his tail he is in the middle. However he moves, his feet stay.
            let rest = pets::draw(&Pose::default());
            let x = (w - rest.pic.w) / 2;
            back::shadow(&mut s, x + 4, rest.pic.w - 8, floor, l.night);
            him.stand(&mut s, x + rest.mid, floor + 1);
            if !ui.still {
                ui.later(0.1);
            }
        } else if o.shape != Kind0::Buds {
            let pic = art::big_headphones(o.shape != Kind0::OverEar, l.night);
            back::shadow(&mut s, (w - pic.w) / 2, pic.w, floor, l.night);
            s.put(&pic, (w - pic.w) / 2, floor + 1 - pic.h);
        } else {
            let p = o.heard.as_ref();
            let lid = p.and_then(|p| p.lid_open) == Some(true);
            let open = ui.spring(&format!("{key}/lid"), if lid { 1.0 } else { 0.0 }, 90.0, 0.7);
            let there = |b: Option<&Battery>| p.is_none_or(|p| p.in_case || b.is_some_and(|b| b.charging));
            let up = |there: bool| there.then_some(((open - 0.4) / 0.6).max(0.0));
            let light = art::Light::of(p.filter(|_| o.near()).and_then(|p| p.case));
            let x = (w - art::CASE_W) / 2;
            back::shadow(&mut s, x + 6, art::CASE_W - 10, floor, l.night);
            art::put_case(&mut s, x, floor, &art::Case { lid: open, buds: [up(there(p.and_then(|p| p.left.as_ref()))), up(there(p.and_then(|p| p.right.as_ref())))], turn: [0; 2], light, glow: 1.0, glint: None }, l.night);
        }
        ui.sprite_fine(&s, r.x, r.y);
    }
    ui.c.unclip(old);
    // The corners of the box stay stepped, whatever is in it.
    let q = ui.px(r);
    for (x, y) in [(q.x, q.y), (q.x + q.w - ui.dot, q.y), (q.x, q.y + q.h - ui.dot), (q.x + q.w - ui.dot, q.y + q.h - ui.dot)] {
        ui.c.fill(Px::new(x, y, ui.dot, ui.dot), l.air);
    }
    ui.say(&format!("{key}/photo"), r, Node::new(Role::Picture, if o.connected() { t!("The fox wears them") } else { t!("Picture of this pair") }));
}

/// How high a row of batteries is.
const HIGH: f32 = 52.0;
/// The battery of one part: its picture, the number, and a bar as long as it is full.
fn battery(ui: &mut Ui, r: Rect, pic: &Sprite, b: Option<&Battery>, name: &str, key: &str) {
    let (l, f) = (ui.look, ui.fine());
    ui.sprite_fine(pic, r.x, r.y + ((r.h - pic.h as f32 * f) / 2.0 / f).round() * f);
    let x = r.x + pic.w as f32 * f + 12.0;
    let w = r.right() - x;
    let st = Style::new(17.0).bold().digits().one_line();
    let said = b.map_or(t!("Not heard yet").to_string(), percent);
    let mut under = name.to_string();
    let beat = (!ui.still).then_some(ui.now as f32);
    if beat.is_some() && art::alive(b) {
        ui.later(0.05);
    }
    if let Some(b) = b {
        let low = b.percent <= 20 && !b.charging;
        ui.write(&said, st, if low { l.hot } else { l.ink }, x, r.y, w);
        if b.charging {
            let q = ui.wide(&said, st);
            ui.sprite_fine(&art::bolt(l, beat), x + q + 5.0, r.y - 1.0);
            under = t!("{}, charging", name);
        } else if secs(b.at) > 600 {
            under = t!("{}, {}", name, ago(b.at));
        }
    } else {
        ui.write("–", st, l.soft, x, r.y, w);
    }
    let long = (54.0 / f).round() as i32;
    ui.sprite_fine(&art::gauge(l, (long, 4), b, beat), x, r.y + 24.0);
    ui.write(&under, Style::new(13.0).lines(2), l.soft, x, r.y + 24.0 + 4.0 * f + 3.0, w);
    ui.say(key, r, Node::new(Role::Text, name).value(if b.is_some_and(|b| b.charging) { t!("{}, charging", said) } else { said }));
}
fn batteries(ui: &mut Ui, o: &One, key: &str) {
    let l = ui.look;
    let id = |p: &str| format!("{key}/battery/{p}");
    let Some(p) = o.heard.as_ref().filter(|p| p.whole.is_none()) else {
        let own = o.set.as_ref().and_then(|h| h.battery).map(|percent| Battery { percent, charging: false, at: SystemTime::now(), exact: true });
        let b = o.heard.as_ref().and_then(|p| p.whole).or(own);
        if let Some(b) = b {
            ui.space(18.0);
            let r = ui.take(HIGH);
            battery(ui, r, &art::over_ear(l.night), Some(&b), t!("Battery"), &id("whole"));
        }
        return;
    };
    ui.space(18.0);
    let r = ui.take(HIGH);
    let w = r.w / 3.0;
    let all = [(art::bud(false, l.night), p.left, t!("Left"), "left"), (art::bud(true, l.night), p.right, t!("Right"), "right"), (art::small_case(l.night), p.case, t!("Case"), "case")];
    for (i, (pic, b, name, part)) in all.iter().enumerate() {
        battery(ui, Rect::new(r.x + i as f32 * w, r.y, w - 10.0, r.h), pic, b.as_ref(), name, &id(part));
    }
    if all.iter().all(|a| a.1.is_none()) {
        ui.space(8.0);
        note(ui, t!("Open the case near the PC, and the battery shows up here."));
    }
}

fn card(ui: &mut Ui, n: &mut Now, o: &One) {
    let key = format!("pair/{}", address_key(o.address));
    let mic = (n.set.sound.my_mic == MyMic::Keep).then(|| n.sound.mics.iter().find(|m| m.default && m.address != Some(o.address))).flatten().map(|m| m.device.clone());
    ui.card(&key, PAD, |ui| {
        let d = ui.d();
        let top = ui.at;
        // Never narrower than the case is.
        let least = (art::CASE_W + 4) as f32 * ui.fine();
        let w = (if top.w > 480.0 { 54.0 * d } else { 48.0 * d }).max((least / d).ceil() * d);
        let pic = Rect::new(top.x, top.y, w, 50.0 * d);
        photo(ui, n, o, pic, &key);
        let x = pic.right() + 20.0;
        let end = ui.inside(Rect::new(x, top.y + 2.0, top.x + top.w - x, 0.0), |ui| {
            title(ui, n, o, &key);
            if n.keep.rename.as_ref().is_some_and(|r| r.0 == o.address) {
                return;
            }
            if !o.model.is_empty() && o.model != o.name {
                note(ui, &o.model);
            }
            ui.space(6.0);
            let c = ui.look.soft;
            ui.text(&doing(o, n.sound.busy.as_ref(), mic.as_deref()), Style::new(14.5), c);
            ui.space(12.0);
            let w = wide(ui, 132.0).min(ui.at.w);
            // The button stands on the lower edge of the picture when there is room.
            let r = ui.take(42.0);
            let y = r.y.max(pic.bottom() - 42.0);
            ui.at.y = y + 42.0;
            connect(ui, n, o, Rect::new(r.x, y, w, 42.0), &key);
        });
        ui.at.y = end.max(pic.bottom());
        batteries(ui, o, &key);
    });
    ui.space(GAP);
}

/// A pair that isn't here: one line.
fn small(ui: &mut Ui, n: &mut Now, o: &One) {
    let key = format!("pair/{}", address_key(o.address));
    ui.card(&key, 14.0, |ui| {
        let l = ui.look;
        let r = ui.take(38.0);
        ui.sign(if o.shape == Kind0::Buds { &signs::CASE } else { &signs::HEADPHONES }, Rect::new(r.x + 4.0, r.y, 30.0, r.h), l.ink);
        let w = wide(ui, 110.0);
        let x = r.x + 48.0;
        ui.write(&o.name, LABEL.one_line(), l.ink, x, r.y, r.right() - w - 14.0 - x);
        let state = doing(o, n.sound.busy.as_ref(), None);
        ui.write(&state, Style::new(13.0).one_line(), l.soft, x, r.y + 20.0, r.right() - w - 14.0 - x);
        ui.say(&format!("{key}/title"), Rect { w: r.w - w - 14.0, ..r }, Node::new(Role::Text, o.name.as_str()).value(state));
        connect(ui, n, o, Rect::new(r.right() - w, r.y, w, 38.0), &key);
    });
    ui.space(GAP);
}
fn alone(ui: &mut Ui, n: &mut Now, o: &One) {
    let key = format!("pair/{}", address_key(o.address));
    ui.card(&key, 14.0, |ui| {
        let l = ui.look;
        let label = t!("Use them again");
        let w = push_wide(ui, label, None);
        let r = ui.take(38.0);
        let text = t!("{}: the fox leaves them alone.", o.name);
        ui.write_mid(&text, Style::new(14.5).lines(2), l.soft, Rect::new(r.x + 4.0, r.y, r.w - w - 18.0, r.h));
        ui.say(&format!("{key}/title"), Rect { w: r.w - w - 14.0, ..r }, Node::new(Role::Text, text));
        if push_in(ui, &format!("{key}/back"), Rect::new(r.right() - w, r.y, w, 38.0), label, None, Kind::Quiet) {
            n.change(|s| s.pairs.entry(address_key(o.address)).or_insert_with(Pair::default).ignore = false);
        }
    });
    ui.space(GAP);
}

fn off(ui: &mut Ui, n: &mut Now) {
    topic(ui, "bluetooth", &signs::BLUETOOTH, |ui| {
        let c = ui.look.ink;
        ui.text(t!("Bluetooth is off"), LABEL, c);
        ui.space(1.0);
        note(ui, t!("Switch it on, and your headphones show up here."));
        ui.space(12.0);
        if push(ui, &[("bluetooth/on", t!("Switch it on"), None, Kind::Main)]).is_some() {
            n.hub.send(Cmd::Sound(SoundCmd::Bluetooth(true)));
        }
    });
}

fn nobody(ui: &mut Ui, n: &mut Now) {
    ui.card("nobody", PAD, |ui| {
        let d = ui.d();
        let top = ui.at;
        let pic = Rect::new(top.x, top.y, 54.0 * d, 50.0 * d);
        let nobody = One { address: 0, name: String::new(), model: String::new(), shape: Kind0::Buds, heard: None, set: None };
        photo(ui, n, &nobody, pic, "nobody");
        let x = pic.right() + 20.0;
        let end = ui.inside(Rect::new(x, top.y + 2.0, top.x + top.w - x, 0.0), |ui| {
            let missing = n.pods.radio == Radio::Missing;
            ui.heading(if missing { t!("This PC has no Bluetooth") } else { t!("No headphones yet") });
            ui.space(4.0);
            note(ui, if missing { t!("A small USB stick for Bluetooth is enough. Everything about loudness works without it.") } else { t!("Open the case, hold its button until the light blinks white, and add them on Windows' Bluetooth page. The fox does the rest.") });
            ui.space(14.0);
            if push(ui, &[("nobody/add", t!("Open the Bluetooth page"), None, Kind::Main)]).is_some() {
                n.hub.send(Cmd::App(AppCmd::WindowsPage("ms-settings:bluetooth")));
            }
        });
        ui.at.y = end.max(pic.bottom());
    });
    ui.space(GAP);
}

// ---- what most people want ----

/// On these only the bud that is broadcasting reports, and the other one stays silent while music plays.
fn one_reports(model: &str) -> bool {
    ["AirPods 4", "AirPods 5", "Pro 2", "Pro 3"].iter().any(|m| model.contains(m))
}

fn ears(ui: &mut Ui, n: &mut Now, all: &[One]) {
    let p = n.set.pods.clone();
    topic(ui, "ears", &signs::EAR, |ui| {
        let kinds = [AutoPause::Never, AutoPause::OneOut, AutoPause::BothOut];
        let now = kinds.iter().position(|k| *k == p.pause).unwrap_or(1);
        if let Some(i) = ui.choice("pause", t!("When you take a bud out"), t!("For music and videos. Games have no pause button for us."), &[t!("Keep playing"), t!("Pause"), t!("Pause when both are out")], now) {
            n.change(|s| s.pods.pause = kinds[i]);
        }
        if p.pause != AutoPause::Never {
            ui.space(16.0);
            n.flag(ui, "resume", t!("Go on when it's back in"), &if p.resume_minutes > 0 { t!("If that takes no longer than {} minutes, and only what the fox has paused.", p.resume_minutes) } else { t!("Off: you press play yourself.").to_string() }, p.resume_minutes > 0, |s, v| s.pods.resume_minutes = if v { 5 } else { 0 });
        }
        if all.iter().any(|o| one_reports(&o.model)) {
            ui.space(12.0);
            note(ui, t!("Good to know: on the newer AirPods only one bud speaks at a time. When the silent one comes out, the PC may not notice. That's how Apple built them."));
        }
    });
}

fn case(ui: &mut Ui, n: &mut Now) {
    let p = n.set.pods.clone();
    topic(ui, "case", &signs::CASE, |ui| {
        n.flag(ui, "card", t!("Show a card when the case opens"), &t!("Battery and one big button, for {} seconds. Never over a game or a film.", p.card_seconds), p.card, |s, v| s.pods.card = v);
    });
}

fn by_itself(ui: &mut Ui, n: &mut Now, mute: bool) {
    let p = n.set.pods.clone();
    ui.greyed(mute, |ui| topic(ui, "auto", &signs::BLUETOOTH, |ui| {
        let kinds = [AutoConnect::Off, AutoConnect::Ask, AutoConnect::Yes];
        let now = kinds.iter().position(|k| *k == p.connect).unwrap_or(0);
        if let Some(i) = ui.choice("auto/connect", t!("Connect when they leave the case"), t!("Only when no other device is using them."), &[t!("No"), t!("Ask me"), t!("By itself")], now) {
            n.change(|s| s.pods.connect = kinds[i]);
        }
        between(ui);
        n.flag(ui, "on-play", t!("Connect when something plays"), t!("When music or a film starts here, they are in your ears, and your other device is quiet. Never during a call, never for a ping."), p.connect_on_play, |s, v| s.pods.connect_on_play = v);
    }));
    topic(ui, "awake", &signs::SPEAKER, |ui| {
        n.flag(ui, "keep-awake", t!("Don't swallow the first second"), t!("Some sounds start late or lose their beginning on Bluetooth. This keeps your headphones awake while they are in your ears. Uses a little battery."), p.keep_awake, |s, v| s.pods.keep_awake = v);
    });
}

// ---- more ----

fn rest(ui: &mut Ui, n: &mut Now, all: &[One], mute: bool) {
    let p = n.set.pods.clone();
    topic(ui, "more/connect", &signs::PHONE, |ui| {
        ui.greyed(mute, |ui| n.flag(ui, "leave", t!("Leave them with your phone when the PC starts"), t!("Windows likes to grab them when it wakes up. The fox gives them back if they are busy."), p.leave_with_phone, |s, v| s.pods.leave_with_phone = v));
        between(ui);
        let times = [None, Some(1), Some(5), Some(60)];
        let now = times.iter().position(|t| *t == p.give_back).unwrap_or(if p.give_back.is_some() { 2 } else { 0 });
        if let Some(i) = ui.choice("give-back", t!("Give them back when the PC is quiet"), t!("Then your phone can have them again."), &[t!("Never"), t!("After a minute"), t!("After 5 minutes"), t!("After an hour")], now) {
            n.change(|s| s.pods.give_back = times[i]);
        }
        between(ui);
        n.flag(ui, "on-disconnect", t!("Pause when they disconnect"), t!("So nothing goes on aloud through the speakers."), p.pause_on_disconnect, |s, v| s.pods.pause_on_disconnect = v);
        between(ui);
        n.flag(ui, "on-connect", t!("Play when they connect"), t!("Goes on with what you heard last."), p.play_on_connect, |s, v| s.pods.play_on_connect = v);
        between(ui);
        n.flag(ui, "new-pair", t!("Notice new AirPods"), t!("A card when a pair that isn't set up on this PC is held very close."), p.new_pair_card, |s, v| s.pods.new_pair_card = v);
    });
    // While everything keeps playing nothing is lowered or muted either.
    let plays_on = (p.pause == AutoPause::Never).then(|| t!("Has no effect while \"{}\" is picked.", t!("Keep playing")));
    topic(ui, "more/ears", &signs::EAR, |ui| {
        ui.greyed(mute, |ui| {
            if p.pause != AutoPause::Never && p.resume_minutes > 0 {
                let times = [1, 5, 15, 60];
                let now = times.iter().position(|t| *t == p.resume_minutes).unwrap_or(1);
                if let Some(i) = ui.choice("resume/minutes", t!("Go on if you're back within"), "", &[t!("1 minute"), t!("5 minutes"), t!("15 minutes"), t!("an hour")], now) {
                    n.change(|s| s.pods.resume_minutes = times[i]);
                }
                between(ui);
            }
            match &plays_on {
                Some(why) => waits(ui, "quieter", t!("Quieter instead of paused"), p.quieter_instead, why),
                None => n.flag(ui, "quieter", t!("Quieter instead of paused"), t!("The music goes on softly while a bud is out."), p.quieter_instead, |s, v| s.pods.quieter_instead = v),
            }
            if p.quieter_instead && plays_on.is_none() {
                ui.space(12.0);
                let steps = [10.0, 20.0, 35.0];
                let now = (0..3).min_by(|a, b| (steps[*a] - p.quieter_by).abs().total_cmp(&(steps[*b] - p.quieter_by).abs())).unwrap_or(1);
                if let Some(i) = ui.choice("quieter/by", "", "", &[t!("A little"), t!("A lot"), t!("Almost silent")], now) {
                    n.change(|s| s.pods.quieter_by = steps[i]);
                }
            }
            between(ui);
            match &plays_on {
                Some(why) => waits(ui, "mute-games", t!("Mute games"), p.mute_games, why),
                None => n.flag(ui, "mute-games", t!("Mute games"), t!("They can't be paused from outside, so they go silent while a bud is out."), p.mute_games, |s, v| s.pods.mute_games = v),
            }
            between(ui);
            let paused = p.pause != AutoPause::Never && !p.quieter_instead;
            n.flag(ui, "to-speakers", t!("Over to the speakers when both are out"), if paused { t!("Whatever plays is paused first, so nothing suddenly blares.") } else { t!("Whatever plays goes on there.") }, p.to_speakers, |s, v| s.pods.to_speakers = v);
            if p.to_speakers {
                ui.space(12.0);
                let outs: Vec<_> = n.sound.outputs.iter().filter(|o| o.address.is_none()).cloned().collect();
                let mut names: Vec<String> = vec![t!("The ones I used before").into()];
                names.extend(outs.iter().map(|o| o.name.clone()));
                let at = p.speakers.as_ref().and_then(|id| outs.iter().position(|o| o.id == *id)).map_or(0, |i| i + 1);
                if let Some(i) = ui.pick("to-speakers/which", "", "", &names, Some(at)) {
                    n.change(|s| s.pods.speakers = i.checked_sub(1).and_then(|i| outs.get(i)).map(|o| o.id.clone()));
                }
            }
        });
        between(ui);
        n.flag(ui, "old-players", t!("Also players that don't listen to Windows"), t!("Winamp, some versions of VLC and others get the play key pressed for them. Rarely, that starts music."), p.old_players, |s, v| s.pods.old_players = v);
    });
    topic(ui, "more/battery", &marks::BATTERY, |ui| {
        let steps = [None, Some(10), Some(20), Some(30)];
        let now = steps.iter().position(|t| *t == p.low).unwrap_or(2);
        if let Some(i) = ui.choice("low", t!("Say when the battery is low"), t!("Once per charge, without a sound."), &[t!("Never"), t!("At 10%"), t!("At 20%"), t!("At 30%")], now) {
            n.change(|s| s.pods.low = steps[i]);
        }
        ui.greyed(mute, |ui| {
            between(ui);
            n.flag(ui, "full", t!("Say when they are full"), "", p.full, |s, v| s.pods.full = v);
            between(ui);
            n.flag(ui, "uneven", t!("Say when one bud drains much faster"), t!("Or when it doesn't charge."), p.uneven, |s, v| s.pods.uneven = v);
            between(ui);
            n.flag(ui, "history", t!("Remember the battery"), t!("Shows how it went and guesses how long it lasts. Stays on this PC."), p.history, |s, v| s.pods.history = v);
        });
        if p.history {
            for o in all.iter().filter(|o| o.heard.is_some()) {
                ui.space(16.0);
                if all.len() > 1 {
                    let ink = ui.look.ink;
                    ui.text(&o.name, Style::new(14.0).medium(), ink);
                    ui.space(8.0);
                }
                history::chart(ui, &mut n.keep.history, &address_key(o.address), &o.name);
            }
        }
    });
    topic(ui, "more/notes", &marks::CARD, |ui| {
        n.flag(ui, "connected-note", t!("A small note when they are connected"), t!("With the battery, for a moment."), p.connected_note, |s, v| s.pods.connected_note = v);
        between(ui);
        n.flag(ui, "volume-bar", t!("Show the loudness when you swipe the stem"), "", p.volume_bar, |s, v| s.pods.volume_bar = v);
    });
    ui.greyed(mute, |ui| topic(ui, "more/radio", &signs::EYE, |ui| {
        let far = [-60, -75, -90];
        let now = (0..3).min_by_key(|i| (far[*i] - p.nearest as i32).abs()).unwrap_or(1);
        if let Some(i) = ui.choice("nearest", t!("How close they have to be"), t!("Before the fox reacts to them."), &[t!("On the desk"), t!("In this room"), t!("As far as possible")], now) {
            n.change(|s| s.pods.nearest = far[i] as i16);
        }
    }));
    for o in all {
        extras(ui, n, o);
    }
}

/// What belongs to one pair and is rarely needed.
fn extras(ui: &mut Ui, n: &mut Now, o: &One) {
    let k = address_key(o.address);
    let mine = n.set.pair(o.address);
    topic(ui, &format!("extra/{k}"), &marks::FRAME, |ui| {
        let c = ui.look.ink;
        ui.text(&o.name, LABEL, c);
        if mine.ignore {
            ui.space(1.0);
            note(ui, t!("The fox leaves them alone."));
            ui.space(10.0);
            if push(ui, &[(&format!("extra/{k}/ignore"), t!("Use them again"), None, Kind::Quiet)]).is_some() {
                n.change(|s| s.pairs.entry(k.clone()).or_default().ignore = false);
            }
            return;
        }
        ui.space(10.0);
        let mut all = vec![(format!("extra/{k}/picture"), t!("Your own picture"))];
        if mine.picture.is_some() {
            all.push((format!("extra/{k}/no-picture"), t!("Back to the drawing")));
        }
        all.push((format!("extra/{k}/ignore"), t!("Leave this pair alone")));
        let buttons: Vec<(&str, &str, Option<&Sprite>, Kind)> = all.iter().map(|(a, b)| (a.as_str(), *b, None, Kind::Quiet)).collect();
        if let Some(i) = push(ui, &buttons) {
            match all[i].0.rsplit('/').next() {
                Some("picture") => n.hub.send(Cmd::App(AppCmd::PickPicture(o.address))),
                Some("no-picture") => n.change(|s| s.pairs.entry(k.clone()).or_default().picture = None),
                _ => leave_alone(n, o),
            }
        }
        between(ui);
        // What is different for this pair. The first answer is always what counts for all of them. Most people have only one.
        let first = t!("As for all headphones").to_string();
        let steps = [None, Some(20), Some(35), Some(50), Some(75)];
        let words: Vec<String> = steps.iter().map(|s| s.map_or(first.clone(), |v| format!("{v}%"))).collect();
        let now = steps.iter().position(|s| *s == mine.start_volume).unwrap_or(0);
        if let Some(i) = ui.choice(&format!("extra/{k}/start"), t!("Windows' volume at the start, at most"), "", &words.iter().map(|w| w.as_str()).collect::<Vec<_>>(), now) {
            n.change(|s| s.pairs.entry(k.clone()).or_default().start_volume = steps[i]);
        }
        if let Some(low) = n.set.pods.low {
            ui.space(14.0);
            let first = t!("As for all headphones, {}%", low);
            let steps = [None, Some(10), Some(20), Some(30), Some(40)];
            let words: Vec<String> = steps.iter().map(|s| s.map_or(first.clone(), |v| format!("{v}%"))).collect();
            let now = steps.iter().position(|s| *s == mine.low).unwrap_or(0);
            if let Some(i) = ui.choice(&format!("extra/{k}/low"), t!("Say when the battery is low"), "", &words.iter().map(|w| w.as_str()).collect::<Vec<_>>(), now) {
                n.change(|s| s.pairs.entry(k.clone()).or_default().low = steps[i]);
            }
        }
        if o.heard.is_some() {
            between(ui);
            lost(ui, n, o, &k);
            between(ui);
            keys(ui, n, &k, &mine);
        }
    });
}

/// "Warmer, colder", and a chime while they are connected.
fn lost(ui: &mut Ui, n: &mut Now, o: &One, k: &str) {
    let l = ui.look;
    ui.text(t!("Find a lost bud"), LABEL, l.ink);
    ui.space(1.0);
    let worn = o.heard.as_ref().is_some_and(|p| p.ears.left == Some(true) || p.ears.right == Some(true));
    note(ui, if !o.connected() { t!("Walk around with the PC: more bars mean closer. Once they are connected, they can also chime.") } else if worn { t!("One of them is in an ear, so there is no chime now.") } else { t!("They play a soft chime that slowly gets louder. Keep them out of your ears.") });
    ui.space(10.0);
    let near = o.heard.as_ref().filter(|_| o.near()).and_then(|p| p.signal);
    let bars = near.map_or(0, |s| ((s as i32 + 95) / 6).clamp(1, 9));
    let d = ui.d();
    let r = ui.take(11.0 * d);
    for i in 0..9 {
        let h = (3 + i) as f32 * d;
        ui.block(Rect::new(r.x + (i * 5) as f32 * d, r.bottom() - h, 4.0 * d, h), &[], if i < bars { l.acc } else { l.lift }, 255);
    }
    let words = match bars {
        0 => t!("Not heard"),
        1..=3 => t!("Far away"),
        4..=6 => t!("Getting warmer"),
        _ => t!("Very close"),
    };
    let x = r.x + 47.0 * d;
    ui.write_mid(words, Style::new(14.5).one_line(), l.soft, Rect::new(x, r.y, r.right() - x, r.h));
    ui.say(&format!("extra/{k}/signal"), r, Node::new(Role::Progress, t!("Signal")).value(words));
    if o.connected() {
        ui.space(12.0);
        let id = n.sound.outputs.iter().find(|e| e.address == Some(o.address)).map(|e| e.id.clone());
        let mut hit = None;
        let (play, stop) = (format!("extra/{k}/chime"), format!("extra/{k}/chime-stop"));
        ui.greyed(worn || id.is_none(), |ui| hit = push(ui, &[(&play, t!("Chime"), Some(&marks::BELL), Kind::Quiet), (&stop, t!("Stop"), None, Kind::Quiet)]));
        match hit {
            Some(0) => n.hub.send(Cmd::Media(MediaCmd::Chime(id))),
            Some(_) => n.hub.send(Cmd::Media(MediaCmd::Chime(None))),
            None => {}
        }
    }
}

/// 32 hex digits, however they were copied. `None` = that isn't a key.
pub fn hex(t: &str) -> Option<String> {
    let s: String = t.trim().trim_start_matches("0x").chars().filter(|c| !matches!(c, ' ' | ':' | '-' | '<' | '>')).collect();
    (s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| s.to_lowercase())
}

fn keys(ui: &mut Ui, n: &mut Now, k: &str, mine: &Pair) {
    let l = ui.look;
    ui.text(t!("Exact battery, with keys from a Mac"), LABEL, l.ink);
    ui.space(1.0);
    note(ui, t!("If these AirPods also belong to a Mac, it knows two keys. With them the battery is exact to 1%, and nobody else's AirPods can ever be taken for yours."));
    ui.space(6.0);
    if link(ui, &format!("extra/{k}/how"), t!("How to get them")) {
        n.hub.send(Cmd::App(AppCmd::Web(KEYS_PAGE)));
    }
    for (which, name, now) in [("identity", t!("Key that says who they are"), &mine.identity_key), ("battery", t!("Key for the battery"), &mine.battery_key)] {
        ui.space(12.0);
        note(ui, name);
        ui.space(4.0);
        let id = format!("extra/{k}/{which}");
        let shown = n.keep.typed.get(&id).cloned().or(now.clone()).unwrap_or_default();
        if let (Some(t), _) = ui.edit(&id, name, t!("32 letters and digits"), &shown, 60) {
            let good = hex(&t);
            if good.is_some() || t.trim().is_empty() {
                n.change(|s| {
                    let e = s.pairs.entry(k.to_string()).or_default();
                    *if which == "identity" { &mut e.identity_key } else { &mut e.battery_key } = good.clone();
                });
            }
            n.keep.typed.insert(id.clone(), t);
        }
        if n.keep.typed.get(&id).is_some_and(|t| !t.trim().is_empty() && hex(t).is_none()) {
            ui.space(4.0);
            ui.text(t!("A key has 32 digits from 0 to 9 and letters from a to f."), Style::new(13.0), l.hot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_read_however_they_were_copied() {
        let k = "00112233445566778899aabbccddeeff";
        for t in [k, "00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF", " 0x00112233 44556677 8899aabb ccddeeff ", "<00112233 44556677 8899aabb ccddeeff>"] {
            assert_eq!(hex(t).as_deref(), Some(k), "{t}");
        }
        assert!([&k[1..], "", "00112233445566778899aabbccddeefg"].iter().all(|t| hex(t).is_none()));
    }
}
