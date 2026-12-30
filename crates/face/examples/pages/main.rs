//! Draws the pages of the settings and the first run into pictures: `pages FOLDER [part of a name] [language]`.
//! `pages live FILE` opens them for real and measures, see `live.rs`.
#[cfg(test)]
mod long;
mod live;
mod stage;
use base::{
    Hub,
    hub::Page,
    pods::{Battery, Doing, Ears, Shape as Kind},
};
use face::settings::{Book, PAGES};
use kit::*;
use stage::{Robot, Stage};
use std::{
    path::PathBuf,
    rc::Rc,
    time::{Duration, SystemTime},
};

struct Studio {
    to: PathBuf,
    only: String,
}
impl Studio {
    fn wants(&self, name: &str) -> bool {
        name.contains(&self.only)
    }
    fn save(&self, name: &str, i: image::Image) {
        image::write_png(&self.to.join(format!("{name}.png")), i.w, i.h, &i.px).unwrap();
    }
    fn page(&self, name: &str, hub: Rc<Stage>, p: Page, (w, h, scale): (f32, f32, f32), look: &Look, more: bool) {
        if self.wants(name) {
            let mut b = Book::new(hub, p);
            if more {
                b.unfold();
                // Files and icons are read on threads: ask for them, and give them a moment.
                window::picture(&mut b, w, h, scale, look, false);
                std::thread::sleep(Duration::from_millis(120));
            }
            self.save(name, window::picture(&mut b, w, h, scale, look, false));
        }
    }
}
const FULL: (f32, f32, f32) = (868.0, 640.0, 1.0);

fn main() {
    // The same light in every photo.
    face::land::at_hour(Some(13.0));
    let mut a = std::env::args().skip(1);
    let to = PathBuf::from(a.next().expect("which folder?"));
    if to.as_os_str() == "live" {
        return live::run(a.next().expect("which file?").into());
    }
    let s = Studio { to, only: a.next().unwrap_or_default().to_lowercase() };
    if let Some(l) = a.next() {
        base::words::set(&l);
    }
    std::fs::create_dir_all(&s.to).unwrap();
    // Files of the app are read from here, never from the real one.
    base::lab::set(base::lab::Lab { dir: Some(s.to.join("app")), ..Default::default() });
    std::fs::write(base::paths::history(), battery()).unwrap();
    for p in PAGES {
        let n = format!("{p:?}").to_lowercase();
        let hub = || {
            let h = Stage::new();
            h.change(&mut |s| {
                s.loud.night.on = true;
                s.pods.history = true;
            });
            h
        };
        s.page(&format!("{n}-day"), hub(), p, FULL, &DAY, false);
        s.page(&format!("{n}-night"), hub(), p, FULL, &NIGHT, false);
        s.page(&format!("{n}-all"), hub(), p, (868.0, 2600.0, 1.0), &DAY, true);
        s.page(&format!("{n}-small"), hub(), p, (560.0, 460.0, 1.5), &DAY, false);
        s.page(&format!("{n}-smallall"), hub(), p, (560.0, 3000.0, 1.0), &NIGHT, true);
    }
    // The odd scales, where a dot isn't three pixels.
    for scale in [1.25, 1.5, 1.75, 2.0] {
        let hub = Stage::new();
        hub.change(&mut |s| s.loud.night.on = true);
        for (p, n) in [(Page::Loudness, "loudness"), (Page::Headphones, "headphones"), (Page::Programs, "programs")] {
            s.page(&format!("scale-{n}-{scale}"), hub.clone(), p, (868.0, 640.0, scale), if scale == 1.5 { &NIGHT } else { &DAY }, false);
        }
    }
    // The fox rests, nothing was picked yet, nothing plays, no output.
    for (n, p) in [("resting", Page::Programs), ("fresh", Page::Loudness), ("silent", Page::Programs), ("nowhere", Page::Loudness)] {
        let hub = Stage::new();
        hub.change(&mut |s| s.set_up = n != "fresh");
        *hub.loud.borrow_mut() = Some(Box::new(move |v| match n {
            "resting" => v.resting = true,
            "silent" => v.programs.clear(),
            "nowhere" => v.output = None,
            _ => {}
        }));
        *hub.app.borrow_mut() = Some(Box::new(|v| v.rest_until = SystemTime::now().checked_add(Duration::from_secs(1500))));
        s.page(&format!("state-{n}"), hub, p, FULL, &DAY, false);
    }
    if s.wants("week") {
        let week = Stage::new().loud().week.clone();
        s.save("week-day", face::settings::week_picture(&week, &DAY));
        s.save("week-night", face::settings::week_picture(&week, &NIGHT));
        s.save("week-none", face::settings::week_picture(&base::loud::Week::default(), &DAY));
        s.save("week-long", face::settings::week_picture(&base::loud::Week { worst: Some(("Call of Duty: Modern Warfare".into(), 23.4)), stomps: 1284, ..week }, &DAY));
    }
    moving(&s);
    rare(&s);
    pairs(&s);
    mixer(&s);
    others(&s);
    first(&s);
    pigeon(&s);
    other_makers(&s);
    two_screens(&s);
    switched_off(&s);
    songs(&s);
    in_the_way(&s);
}

const LONG: (f32, f32, f32) = (868.0, 2900.0, 1.0);

/// Every page while the pigeon looks after the ears.
fn pigeon(s: &Studio) {
    use face::pets::{Who, choose};
    choose(Who::Pigeon, true);
    for p in PAGES {
        let n = format!("{p:?}").to_lowercase();
        let hub = Stage::new();
        hub.change(&mut |s| {
            (s.look.pigeon_found, s.look.pigeon, s.look.floating_fox, s.loud.night.on) = (true, true, true, true);
        });
        s.page(&format!("pigeon-{n}-day"), hub.clone(), p, LONG, &DAY, true);
        s.page(&format!("pigeon-{n}-night"), hub.clone(), p, FULL, &NIGHT, false);
        *hub.loud.borrow_mut() = Some(Box::new(|v| (v.on, v.resting) = (false, true)));
        s.page(&format!("pigeon-{n}-resting"), hub, p, FULL, &DAY, false);
    }
    choose(Who::Fox, true);
}

/// Headphones of another maker, a pair that is left alone, and a speaker with a radio.
fn other_makers(s: &Studio) {
    use base::{settings::*, sound::Headset};
    let hub = Stage::new();
    hub.change(&mut |s| (s.pods.history, s.pods.quieter_instead) = (true, true));
    *hub.pods.borrow_mut() = Some(Box::new(|v| v.pairs.clear()));
    *hub.sound.borrow_mut() = Some(Box::new(|v| {
        v.headsets = vec![Headset { address: 9, name: "WH-1000XM5".into(), battery: Some(40), connected: true, ready: true, ..Default::default() }];
        (v.outputs[0].name, v.outputs[0].device, v.outputs[0].address) = ("Headphones (WH-1000XM5)".into(), "WH-1000XM5".into(), Some(9));
        let mut o = v.outputs[1].clone();
        (o.id, o.name, o.device, o.address, o.headphones) = ("jbl".into(), "Speakers (JBL Flip 6)".into(), "JBL Flip 6".into(), Some(10), false);
        v.outputs.push(o);
    }));
    for (p, n) in [(Page::Headphones, "headphones"), (Page::Look, "look"), (Page::Sound, "sound")] {
        s.page(&format!("maker-{n}"), hub.clone(), p, LONG, &DAY, true);
    }
    // Only a pair that is left alone: no part speaks of it.
    *hub.sound.borrow_mut() = Some(Box::new(|v| v.headsets.clear()));
    hub.change(&mut |s| {
        s.pairs.insert(address_key(base::demo::PAIR), Pair { name: Some("AirPods Pro".into()), ignore: true, ..Default::default() });
    });
    s.page("maker-alone", hub.clone(), Page::Headphones, FULL, &DAY, false);
    // Everything keeps playing.
    let hub = Stage::new();
    hub.change(&mut |s| (s.pods.pause, s.pods.quieter_instead, s.pods.to_speakers) = (AutoPause::Never, true, true));
    s.page("maker-plays-on", hub, Page::Headphones, LONG, &NIGHT, true);
}

/// The page Look with a second screen, as he stands and as he sits on his carpet.
fn two_screens(s: &Studio) {
    use windows::Win32::Foundation::RECT;
    if !s.wants("screens") {
        return;
    }
    let one = |id: &str, main, left: i32, w: i32, h: i32| window::Screen { id: id.into(), main, all: RECT { left, top: 0, right: left + w, bottom: h }, free: RECT { left, top: 0, right: left + w, bottom: h - 48 }, scale: 1.0 };
    window::pretend_screens(Some(vec![one("main", true, 0, 1920, 1080), one("left", false, -1280, 1280, 1024)]));
    for (n, at) in [("stands", None), ("floats", Some(base::settings::Perch { screen: "left".into(), x: 0.3, y: 0.4 }))] {
        let hub = Stage::new();
        hub.change(&mut |s| (s.look.floating_fox, s.look.fox_at, s.look.taskbar_battery) = (true, at.clone(), true));
        s.page(&format!("screens-{n}"), hub, Page::Look, LONG, &DAY, true);
    }
    window::pretend_screens(None);
}

/// Without the limit, without the guard, and without both.
fn switched_off(s: &Studio) {
    for (n, even, guard) in [("limit", false, true), ("guard", true, false), ("both", false, false)] {
        let hub = Stage::new();
        hub.change(&mut |s| (s.loud.even, s.loud.guard, s.loud.night.on, s.loud.voices_first) = (even, guard, true, 6.0));
        *hub.loud.borrow_mut() = Some(Box::new(move |v| v.on = even || guard));
        s.page(&format!("off-{n}"), hub.clone(), Page::Loudness, LONG, &DAY, true);
        s.page(&format!("off-{n}-night"), hub.clone(), Page::Loudness, LONG, &NIGHT, true);
        for (p, k) in [(Page::Programs, "programs"), (Page::Caught, "caught")] {
            s.page(&format!("off-{n}-{k}"), hub.clone(), p, FULL, &DAY, false);
        }
        panel(s, &format!("off-{n}-panel"), hub.clone(), "");
        panel(s, &format!("off-{n}-program"), hub, "program/fortnite.exe");
    }
    let hub = Stage::new();
    hub.change(&mut |s| s.set_up = false);
    *hub.loud.borrow_mut() = Some(Box::new(|v| v.on = false));
    panel(s, "off-fresh-panel", hub, "");
}

/// The three ways to hold a song, none of them, and all of them waiting for the limit.
fn songs(s: &Studio) {
    use base::settings::Songs;
    for (n, way, even) in [("even", Songs::Even, true), ("between", Songs::Between, true), ("steady", Songs::Steady, true), ("none", Songs::Today, true), ("off", Songs::Between, false)] {
        let hub = Stage::new();
        hub.made.loudness.set(84.0);
        hub.change(&mut |s| (s.loud.songs, s.loud.even, s.loud.known) = (way, even, true));
        for (look, t, w, h) in [(&DAY, "day", 868.0, 1000.0), (&NIGHT, "night", 868.0, 1000.0), (&DAY, "small", 560.0, 1300.0)] {
            s.page(&format!("songs-{n}-{t}"), hub.clone(), Page::Loudness, (w, h, 1.0), look, false);
        }
    }
}

fn panel(s: &Studio, name: &str, hub: Rc<Stage>, click: &str) {
    if s.wants(name) {
        let mut p = face::panel::Panel::new(hub);
        let mut r = Robot::new(&mut p, 372.0, 700.0);
        r.wait(0.3);
        if !click.is_empty() {
            r.click(click);
            r.wait(0.3);
        }
        s.save(name, r.picture);
    }
}

/// A program shall be louder than the rest, and something is in the way: the highest level, the night, itself, or it is far too loud.
fn in_the_way(s: &Studio) {
    use base::loud::*;
    type Bend = fn(&mut LoudView);
    let states: [(&str, f32, Bend); 8] = [
        ("highest", 15.0, |v| (v.programs[0].is, v.programs[0].turned, v.programs[0].live) = (Some(82.0), -5.0, 82.6)),
        ("exactly", 10.0, |v| (v.programs[0].is, v.programs[0].turned, v.programs[0].live) = (Some(82.0), -5.0, 82.6)),
        ("free", 5.0, |v| (v.programs[0].is, v.programs[0].turned, v.programs[0].live) = (Some(77.0), -10.0, 77.6)),
        ("itself", 8.0, |v| v.programs.swap(0, 1)),
        ("gentle", 0.0, |v| (v.programs[0].is, v.programs[0].turned, v.programs[0].would_be, v.programs[0].live, v.programs[0].gentle) = (Some(76.0), -32.0, Some(108.0), 76.5, true)),
        ("muted", 6.0, |v| v.programs[0].muted = true),
        ("alone", 0.0, |v| v.programs[0].exempt = true),
        ("resting", 6.0, |v| (v.on, v.resting) = (false, true)),
    ];
    for (n, offset, f) in states {
        let hub = Stage::new();
        let key = if n == "itself" { "discord.exe" } else { "fortnite.exe" };
        hub.change(&mut |s| {
            s.outputs.get_mut("demo-airpods").unwrap().ceiling = Some(82.0);
            let p = s.programs.entry(ProgramKey(key.into())).or_default();
            (p.offset, p.exempt) = (offset, n == "alone");
        });
        *hub.loud.borrow_mut() = Some(Box::new(move |v| {
            v.output.as_mut().unwrap().ceiling = Some(82.0);
            v.programs.iter_mut().find(|p| p.key.0 == key).unwrap().offset = offset;
            f(v);
        }));
        for (look, t, w) in [(&NIGHT, "", 868.0), (&DAY, "-day", 868.0), (&DAY, "-small", 560.0)] {
            let name = format!("way-{n}{t}");
            if s.wants(&name) {
                let mut b = Book::new(hub.clone(), Page::Programs);
                let mut r = Robot::new(&mut b, w, 760.0);
                r.look = look;
                r.click(&format!("{key}/more"));
                r.wait(0.2);
                s.save(&name, r.picture);
            }
        }
        panel(s, &format!("way-{n}-panel"), hub.clone(), &format!("program/{key}"));
        if n == "highest" && s.wants("way-there") {
            // Where the link leads.
            let mut b = Book::new(hub, Page::Programs);
            let mut r = Robot::new(&mut b, FULL.0, FULL.1);
            r.click(&format!("{key}/stop"));
            r.wait(0.9);
            s.save("way-there", r.picture);
        }
    }
}

/// Three made-up days of battery: worn, charged, and a night without a word.
fn battery() -> String {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let mut out = String::new();
    let (mut bud, mut case) = (100i32, 90i32);
    for i in 0..200u64 {
        let ago = (200 - i) * 1300;
        let hour = (now - ago) / 3600 % 24;
        if (1..8).contains(&hour) {
            continue;
        }
        if hour % 6 < 4 {
            bud = (bud - 6).max(8);
        } else if bud < 100 {
            bud = (bud + 25).min(100);
            case = if case < 15 { 100 } else { case - 5 };
        }
        out += &format!("{};{};{};{};{};\n", now - ago, base::settings::address_key(base::demo::PAIR), bud / 10 * 10, (bud - 4).max(0) / 10 * 10, case / 10 * 10);
    }
    out
}

/// States of the other pages that don't show up by themselves.
fn others(s: &Studio) {
    use base::{hub::*, sound::*};
    let ago = |s: u64| SystemTime::now() - Duration::from_secs(s);
    // He sits on his carpet, somewhere on a screen.
    let out = Stage::new();
    out.change(&mut |s| {
        s.look.floating_fox = true;
        s.look.fox_at = window::screens().first().map(|w| base::settings::Perch { screen: w.id.clone(), x: 0.4, y: 0.4 });
    });
    s.page("other-look-carpet", out.clone(), Page::Look, FULL, &NIGHT, false);
    s.page("other-look-carpet-day", out, Page::Look, FULL, &DAY, false);
    let h = Stage::new();
    h.change(&mut |s| {
        s.sound.call_mode = base::settings::CallMode::OnlyInCalls;
        s.pods.to_speakers = true;
        s.pods.quieter_instead = true;
        s.look.floating_fox = true;
        s.keys.connect = Some("Ctrl+Shift+F9".into());
        s.keys.hush = Some("Ctrl+Shift+F10".into());
        s.keys.louder = Some("Ctrl+Alt+PageUp".into());
    });
    *h.sound.borrow_mut() = Some(Box::new(move |v| {
        v.busy = Some(Busy::Fixing { step: 2 });
        v.in_call_quality = Some((base::demo::PAIR, base::loud::ProgramKey("discord.exe".into()), "Discord".into()));
        v.mics.push(Endpoint { id: "pods-mic".into(), name: "Headset (AirPods Pro)".into(), device: "AirPods Pro".into(), address: Some(base::demo::PAIR), ..Default::default() });
        for (t, why, ms) in [(400, Why::Microphone("Discord".into()), Some(1900)), (9000, Why::WeakSignal(-88), Some(400)), (90_000, Why::Battery(5), None), (200_000, Why::Unknown, Some(3100))] {
            v.drops.push(Drop { at: ago(t), address: 0, headset: "AirPods Pro".into(), why, ms });
        }
    }));
    *h.media.borrow_mut() = Some(Box::new(|v| {
        v.phones = vec![("a".into(), "Rafa's iPhone".into()), ("b".into(), "An old phone with a long name".into())];
        v.phone = Some("a".into());
    }));
    *h.app.borrow_mut() = Some(Box::new(|v| {
        v.update = Update::There { version: "1.1".into(), news: vec!["The fox can wear a hat.".into(), "Connecting takes half as long on some Bluetooth sticks, and a very long line has to wrap nicely, too.".into()] };
        v.checks[1] = Check { what: "Bluetooth".into(), health: Health::Bad, text: "It's switched off, so the fox can't hear your AirPods.".into(), fix: Some(("Switch it on".into(), base::Cmd::Sound(SoundCmd::Bluetooth(true)))) };
        v.key_problems = vec![("louder".into(), "Another program already uses Ctrl+Alt+PageUp. Please pick other keys.".into())];
        v.cpu = 0.37;
    }));
    for (p, n) in [(Page::Sound, "sound"), (Page::Shortcuts, "shortcuts"), (Page::Look, "look"), (Page::Checks, "checks"), (Page::About, "about"), (Page::Headphones, "headphones")] {
        s.page(&format!("other-{n}-day"), h.clone(), p, (868.0, 2700.0, 1.0), &DAY, true);
        s.page(&format!("other-{n}-night"), h.clone(), p, (868.0, 640.0, 1.0), &NIGHT, false);
    }
    if s.wants("other-press") {
        let mut b = Book::new(h.clone(), Page::Shortcuts);
        let mut r = Robot::new(&mut b, 868.0, 640.0);
        r.click("add/panel");
        r.step(0.1, Input::Raw { key: 0x10, ctrl: true, alt: false, shift: true, win: false });
        r.step(0.1, Input::None);
        s.save("other-press", r.picture);
    }
}

/// The mixer with one program open, warnings, and programs that aren't running. Real icons where this PC has the programs.
fn mixer(s: &Studio) {
    let exe = |n: &str| {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let roaming = std::env::var("APPDATA").unwrap_or_default();
        match n {
            "Firefox" => PathBuf::from("C:/Program Files/Mozilla Firefox/firefox.exe"),
            "Spotify" => PathBuf::from(roaming).join("Spotify/Spotify.exe"),
            "Discord" => std::fs::read_dir(PathBuf::from(local).join("Discord")).ok().and_then(|d| d.flatten().map(|e| e.path().join("Discord.exe")).find(|p| p.exists())).unwrap_or_default(),
            _ => PathBuf::from("C:/Windows/explorer.exe"),
        }
    };
    let hub = Stage::new();
    hub.change(&mut |s| {
        s.programs.insert(base::loud::ProgramKey("fc26.exe|electronic arts".into()), base::settings::Program { name: "FC 26".into(), offset: -4.0, ..Default::default() });
        s.programs.insert(base::loud::ProgramKey("reaper.exe|cockos".into()), base::settings::Program { name: "REAPER".into(), exempt: true, ..Default::default() });
        s.programs.insert(base::loud::ProgramKey("firefox.exe".into()), base::settings::Program { name: "Firefox".into(), offset: 4.0, ..Default::default() });
    });
    *hub.loud.borrow_mut() = Some(Box::new(move |v| {
        for p in &mut v.programs {
            p.exe = exe(&p.name);
        }
        v.programs[2].offset = 4.0;
        v.programs[3].muted = true;
        let mut pings = v.programs[1].clone();
        (pings.key, pings.name, pings.playing) = (base::loud::ProgramKey::pings(), "Windows sounds".into(), false);
        v.programs.push(pings);
        let mut vlc = v.programs[1].clone();
        (vlc.key, vlc.name, vlc.exempt) = (base::loud::ProgramKey("vlc.exe|videolan".into()), "VLC media player".into(), true);
        v.notices.push(base::loud::LoudNotice::Exclusive(vlc.key.clone(), vlc.name.clone()));
        v.programs.push(vlc);
    }));
    for (name, look, w) in [("mixer-day", &DAY, 868.0), ("mixer-night", &NIGHT, 868.0), ("mixer-small", &DAY, 560.0)] {
        if s.wants(name) {
            let mut b = Book::new(hub.clone(), Page::Programs);
            let mut r = Robot::new(&mut b, w, 1240.0);
            r.look = look;
            r.click("firefox.exe/more");
            std::thread::sleep(Duration::from_millis(700));
            r.wait(0.2);
            s.save(name, r.picture);
        }
    }
}

/// The first run, step by step, by pressing the buttons.
fn first(s: &Studio) {
    use face::first_run::FirstRun;
    for (t, look, w, h, scale, still) in [("day", &DAY, 560.0, 620.0, 1.0, false), ("night", &NIGHT, 560.0, 620.0, 1.0, false), ("small", &DAY, 480.0, 520.0, 1.5, true), ("big", &DAY, 900.0, 800.0, 1.0, false)] {
        if !s.wants(&format!("first-{t}")) {
            continue;
        }
        let mut f = FirstRun::new(Stage::new());
        let mut r = Robot::new(&mut f, w, h);
        (r.look, r.scale, r.still) = (look, scale, still);
        r.wait(if still { 0.1 } else { 2.75 });
        for i in 1..=5 {
            s.save(&format!("first-{t}-{i}"), r.picture.clone());
            r.click("next");
            if i == 1 {
                r.slide("loudness", 64.0);
                r.click("clip/1");
            }
            r.wait(1.3);
        }
    }
}

/// States that need something to happen first: connecting, a chart under the mouse, a picture of one's own, no checks yet.
fn rare(s: &Studio) {
    use base::sound::Busy;
    let pair = base::demo::PAIR;
    for (n, t) in [("rare-connecting", 0.0), ("rare-connecting-later", 0.4)] {
        if s.wants(n) {
            let h = Stage::new();
            h.made.connected.set(false);
            *h.sound.borrow_mut() = Some(Box::new(move |v| v.busy = Some(Busy::Connecting { address: pair, since: SystemTime::now() })));
            let mut b = Book::new(h, Page::Headphones);
            let mut r = Robot::new(&mut b, 868.0, 640.0);
            r.still = false;
            r.wait(0.1 + t);
            s.save(n, r.picture);
        }
    }
    if s.wants("rare-chart") {
        let h = Stage::new();
        h.change(&mut |s| s.pods.history = true);
        let mut b = Book::new(h, Page::Headphones);
        b.unfold();
        let mut r = Robot::new(&mut b, 868.0, 640.0);
        std::thread::sleep(Duration::from_millis(200));
        let id = format!("history/{}", base::settings::address_key(pair));
        // Scrolls to the switch above it, and then the mouse goes to the middle of the chart.
        r.show("history");
        let c = r.node(&id).map(|n| n.rect.center());
        r.mem.pointer = c;
        r.wait(0.2);
        s.save("rare-chart", r.picture);
    }
    if s.wants("rare-picture") {
        // Something smooth and not square, as people have it.
        let (w, h) = (300, 180);
        let px: Vec<u32> = (0..w * h).map(|i| { let (x, y) = (i % w, i / w); 0xFF00_0000 | (x as u32 * 255 / w as u32) << 16 | (y as u32 * 255 / h as u32) << 8 | 0x80 }).collect();
        let file = s.to.join("own.png");
        image::write_png(&file, w, h, &px).unwrap();
        let hub = Stage::new();
        hub.change(&mut |s| s.pairs.entry(base::settings::address_key(pair)).or_default().picture = Some(file.clone()));
        let mut b = Book::new(hub, Page::Headphones);
        let mut r = Robot::new(&mut b, 868.0, 640.0);
        std::thread::sleep(Duration::from_millis(400));
        r.wait(0.1);
        s.save("rare-picture", r.picture);
    }
    let h = Stage::new();
    *h.app.borrow_mut() = Some(Box::new(|v| v.checks.clear()));
    s.page("rare-checks", h, Page::Checks, FULL, &DAY, false);
}

/// Movements as strips of pictures, 40 ms apart, and what the mouse and the keyboard show.
fn moving(s: &Studio) {
    let strip = |name: &str, page: Page, crop: (i32, i32, i32, i32), steps: usize, look: &'static Look, begin: &dyn Fn(&mut Robot)| {
        if !s.wants(name) {
            return;
        }
        let mut b = Book::new(Stage::new(), page);
        let mut r = Robot::new(&mut b, FULL.0, FULL.1);
        (r.still, r.look) = (false, look);
        r.wait(0.5);
        begin(&mut r);
        let (x, y, w, h) = crop;
        let cols = 4;
        let rows = steps.div_ceil(cols) as i32;
        let mut out = image::Image { w: cols as i32 * (w + 8), h: rows * (h + 8), px: vec![0xFF80_8080; (cols as i32 * (w + 8) * rows * (h + 8)) as usize] };
        for i in 0..steps {
            let (ox, oy) = ((i % cols) as i32 * (w + 8), (i / cols) as i32 * (h + 8));
            for row in 0..h {
                let (from, to) = (((y + row) * r.picture.w + x) as usize, ((oy + row) * out.w + ox) as usize);
                out.px[to..to + w as usize].copy_from_slice(&r.picture.px[from..from + w as usize]);
            }
            r.step(0.04, Input::None);
        }
        s.save(name, out);
    };
    strip("move-stairs", Page::Loudness, (232, 170, 600, 180), 12, &DAY, &|r| r.slide("loudness", 50.0));
    strip("move-more", Page::Caught, (232, 0, 600, 640), 4, &DAY, &|r| {
        r.click("caught/1/open");
    });
    strip("move-page", Page::Loudness, (0, 0, 868, 640), 8, &NIGHT, &|r| {
        r.mem.pointer = Some((60.0, 153.0));
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        r.step(0.02, Input::Up);
    });
    strip("move-out", Page::Look, (232, 90, 600, 260), 16, &DAY, &|r| {
        r.mem.pointer = Some((790.0, 276.0));
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        r.step(0.02, Input::Up);
    });
    if s.wants("move-ring") {
        for (n, w, id) in [("nav", 868.0, "list/Headphones"), ("switch", 868.0, "even"), ("stairs", 868.0, "loudness"), ("choice", 868.0, "target/1"), ("tip", 560.0, "")] {
            let mut b = Book::new(Stage::new(), Page::Loudness);
            b.unfold();
            let mut r = Robot::new(&mut b, w, 640.0);
            if id.is_empty() {
                r.mem.pointer = Some((30.0, 153.0));
                r.wait(0.9);
            } else {
                r.show(id);
            }
            s.save(&format!("move-ring-{n}"), r.picture);
        }
    }
}

/// Headphones in every state worth a look.
fn pairs(s: &Studio) {
    let away = |lid: Option<bool>, doing: Doing, in_case: bool| {
        let h = Stage::new();
        h.made.connected.set(false);
        *h.pods.borrow_mut() = Some(Box::new(move |v| {
            let p = &mut v.pairs[0];
            (p.lid_open, p.doing, p.in_case) = (lid, doing, in_case);
            p.ears = Ears { left: Some(!in_case), right: Some(!in_case) };
        }));
        h
    };
    s.page("pairs-open", away(Some(true), Doing::Free, true), Page::Headphones, FULL, &DAY, false);
    s.page("pairs-shut", away(Some(false), Doing::Free, true), Page::Headphones, FULL, &NIGHT, false);
    s.page("pairs-elsewhere", away(None, Doing::Playing, false), Page::Headphones, FULL, &DAY, false);
    let h = Stage::new();
    *h.pods.borrow_mut() = Some(Box::new(|v| {
        let first = &mut v.pairs[0];
        first.case = first.case.map(|b| Battery { at: SystemTime::now() - Duration::from_secs(3 * 3600), ..b });
        first.right = first.right.map(|b| Battery { charging: true, percent: 10, ..b });
        first.left = first.left.map(|b| Battery { percent: 10, ..b });
        first.minutes_left = Some(35);
        let mut max = v.pairs[0].clone();
        (max.address, max.name, max.model, max.shape) = (7, "The big ones".into(), "AirPods Max".into(), Kind::OverEar);
        (max.whole, max.left, max.right, max.case) = (Some(Battery { percent: 90, charging: false, at: SystemTime::now(), exact: false }), None, None, None);
        max.doing = Doing::Idle;
        v.pairs.push(max);
    }));
    *h.sound.borrow_mut() = Some(Box::new(|v| {
        v.headsets.push(base::sound::Headset { address: 9, name: "WH-1000XM5".into(), battery: Some(70), ..Default::default() });
    }));
    s.page("pairs-three", h, Page::Headphones, (868.0, 900.0, 1.0), &DAY, false);
    let h = Stage::new();
    *h.pods.borrow_mut() = Some(Box::new(|v| v.pairs.clear()));
    *h.sound.borrow_mut() = Some(Box::new(|v| v.headsets.clear()));
    s.page("pairs-none", h, Page::Headphones, FULL, &DAY, false);
}
