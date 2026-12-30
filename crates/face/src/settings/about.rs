//! Version and updates, saving and loading, what it knows, who is behind it, and how to get rid of it.
use super::{
    Now, SAND, alive,
    parts::{GAP, HINT, LABEL, between, link, note, push, topic},
};
use crate::pets::{self, Mood, Pose};
use base::{
    APP_NAME, Cmd,
    hub::{AppCmd, Update},
    t,
};
use kit::*;

pub const CODE: &str = "https://github.com/RafalOfficial/why-is-this-so-loud";
pub const OTHERS: &str = "https://github.com/RafalOfficial/why-is-this-so-loud/blob/main/THIRD-PARTY.md";
pub const PRIVACY: &str = "https://github.com/RafalOfficial/why-is-this-so-loud/blob/main/PRIVACY.md";

pub fn page(ui: &mut Ui, n: &mut Now) {
    hello(ui, n);
    update(ui, n);
    topic(ui, "start", &super::marks::CLOCK, |ui| {
        let on = n.app.starts_with_windows;
        if let Some(v) = ui.switch("start/on", t!("Start with Windows"), t!("Quietly, by the clock. No window opens."), on) {
            n.hub.send(Cmd::App(AppCmd::StartWithWindows(v)));
        }
        between(ui);
        note(ui, if n.loud.resting { t!("He rests, and every slider is as you left it.") } else { t!("While he rests or is gone, every slider is as you left it.") });
        ui.space(12.0);
        let mut all = if n.loud.resting { vec![("start/rest", t!("Wake him up"), None, Kind::Quiet)] } else { vec![("start/rest", t!("Let him rest"), None, Kind::Quiet), ("start/hour", t!("For an hour"), None, Kind::Quiet)] };
        all.push(("start/quit", t!("Quit"), None, Kind::Quiet));
        match push(ui, &all).map(|i| all[i].0) {
            Some("start/rest") => n.hub.send(Cmd::App(if n.loud.resting { AppCmd::Resume } else { AppCmd::Rest(None) })),
            Some("start/hour") => n.hub.send(Cmd::App(AppCmd::Rest(Some(60)))),
            Some(_) => n.hub.send(Cmd::App(AppCmd::Quit)),
            None => {}
        }
    });
    settings(ui, n);
    topic(ui, "privacy", &signs::EYE, |ui| {
        let ink = ui.look.ink;
        ui.text(t!("What it knows about you"), LABEL, ink);
        ui.space(1.0);
        note(ui, t!("It measures how loud programs are. No sound is saved, and none leaves this PC. The only thing that ever goes online is the question whether there is a new version."));
        ui.space(8.0);
        note(ui, t!("One folder holds what it remembers: your settings, how loud programs, channels and artists are, and the loud moments."));
        ui.space(12.0);
        if push(ui, &[("privacy/folder", t!("Open the folder"), Some(&signs::LIST), Kind::Quiet)]).is_some() {
            n.hub.send(Cmd::App(AppCmd::Folder));
        }
        ui.space(12.0);
        if link(ui, "privacy/more", t!("The longer answer")) {
            n.hub.send(Cmd::App(AppCmd::Web(PRIVACY)));
        }
    });
    topic(ui, "people", &signs::HEART, |ui| {
        let ink = ui.look.ink;
        ui.text(&t!("Made by {}", "RafalOfficial"), LABEL, ink);
        ui.space(1.0);
        note(ui, t!("Free for everybody, and everybody can read how it works. It stands on the work of others, and they are named."));
        ui.space(10.0);
        if link(ui, "people/code", t!("The code")) {
            n.hub.send(Cmd::App(AppCmd::Web(CODE)));
        }
        ui.space(8.0);
        if link(ui, "people/others", t!("Other people's work")) {
            n.hub.send(Cmd::App(AppCmd::Web(OTHERS)));
        }
    });
    remove(ui, n);
}

/// How to get rid of it again. Nobody should have to search for that.
fn remove(ui: &mut Ui, n: &mut Now) {
    topic(ui, "remove", &signs::TRASH, |ui| {
        let ink = ui.look.ink;
        ui.text(t!("Remove the app"), LABEL, ink);
        ui.space(1.0);
        // The single file isn't in Windows' list.
        if !std::env::current_exe().is_ok_and(|e| e.with_file_name("uninstall.exe").is_file()) {
            return note(ui, t!("This is only one file. Switch off its start with Windows, quit, and delete the file and the folder."));
        }
        note(ui, t!("In Windows' list of apps. Every program gets its own volume back, and it asks whether your settings go too."));
        ui.space(10.0);
        if link(ui, "remove/list", t!("Open Windows' list of apps")) {
            n.hub.send(Cmd::App(AppCmd::WindowsPage("ms-settings:appsfeatures")));
        }
    });
}

/// The fox, his name and his version.
fn hello(ui: &mut Ui, n: &mut Now) {
    let l = ui.look;
    let (d, f) = (ui.d(), ui.fine());
    let r = ui.take(48.0 * d);
    let (w, h) = ((r.w / f).ceil() as i32, (r.h / f).round() as i32);
    let old = ui.c.clip(ui.px(r));
    (n.keep.hello.sun, n.keep.hello.stars, n.keep.hello.ground) = (91, 74, SAND - 2);
    let pic = n.keep.hello.get(w, h, h + 30, 34, l.night).clone();
    ui.sprite_fine(&pic, r.x, r.y);
    let (pw, ph) = pets::size(pets::chosen().0);
    let x = r.x + 14.0 * d;
    let at = (r.x + (pw * 4 / 5) as f32 * f, r.bottom() - (SAND - 2) as f32 * f);
    let near = Rect::new(at.0 - pw as f32 / 2.0 * f, at.1 - ph as f32 * f, pw as f32 * f, ph as f32 * f);
    let petted = ui.mem.pointer.is_some_and(|(px, py)| near.has(px, py));
    let mood = if petted { Mood::Happy } else if n.loud.resting { Mood::Asleep } else { Mood::Calm };
    pets::draw(&Pose { mood, wears: n.wears(), t: alive(ui, 2.0), ..Default::default() }).show(ui, at, (r.x, r.y));
    ui.c.unclip(old);
    let q = ui.px(r);
    for (x, y) in [(q.x, q.y), (q.x + q.w - ui.dot, q.y), (q.x, q.y + q.h - ui.dot), (q.x + q.w - ui.dot, q.y + q.h - ui.dot)] {
        ui.c.fill(Px::new(x, y, ui.dot, ui.dot), l.pan);
    }
    let tx = x + 34.0 * d;
    let tw = r.right() - tx - 16.0;
    let wide = dots::width(APP_NAME) as f32 * d;
    let y = r.y + 34.0;
    if wide <= tw {
        ui.dots(APP_NAME, tx, y, 1, l.ink);
    } else {
        ui.write(APP_NAME, Style::new(18.0).bold().lines(2), l.ink, tx, y - 8.0, tw);
    }
    let version = t!("Version {}", n.app.version);
    ui.write(&version, Style::new(14.0), l.ink, tx, y + 36.0, tw);
    ui.say("hello", r, Node::new(Role::Heading, APP_NAME).value(version));
    ui.space(GAP);
}

fn update(ui: &mut Ui, n: &mut Now) {
    let u = n.app.update.clone();
    topic(ui, "update", &super::marks::BELL, |ui| {
        let l = ui.look;
        let send = |c: AppCmd| n.hub.send(Cmd::App(c));
        match &u {
            Update::There { version, news } => {
                ui.text(&t!("Version {} is there", version), LABEL, l.ink);
                ui.space(6.0);
                for line in news.iter().take(6) {
                    let at = ui.at;
                    let d = ui.d();
                    ui.block(Rect::new(at.x + d, at.y + 7.0, 2.0 * d, 2.0 * d), &[], l.soft, 255);
                    ui.at.y = ui.inside(Rect::new(at.x + 18.0, at.y, at.w - 18.0, 0.0), |ui| ui.text(line, HINT, l.soft)) + 4.0;
                }
                ui.space(10.0);
                match push(ui, &[("update/go", t!("Install it"), None, Kind::Main), ("update/skip", t!("Not this one"), None, Kind::Quiet)]) {
                    Some(0) => send(AppCmd::InstallUpdate),
                    Some(_) => send(AppCmd::SkipUpdate),
                    None => {}
                }
            }
            Update::Loading(p) => {
                ui.text(t!("The new version is on its way"), LABEL, l.ink);
                ui.space(10.0);
                let r = ui.take(12.0);
                ui.block(r, SMALL, l.lift, 255);
                let part = ui.ease("update/part", *p as f32 / 100.0, 0.3);
                ui.block(Rect { w: (r.w * part).max(12.0), ..r }, SMALL, l.acc, 255);
                ui.say("update/part", r, Node::new(Role::Progress, t!("Loading")).value(format!("{p}%")).number(*p as f32, 0.0, 100.0, 1.0));
                ui.space(6.0);
                note(ui, t!("Then the fox is gone for a moment and comes right back."));
            }
            other => {
                let (title, hint) = match other {
                    Update::Looking => (t!("Looking for a new version"), String::new()),
                    Update::Newest => (t!("This is the newest version"), String::new()),
                    Update::Failed(why) => (t!("Looking for a new version didn't work"), why.clone()),
                    _ => (t!("New versions"), t!("They are installed only when you say yes.").to_string()),
                };
                ui.text(title, LABEL, l.ink);
                if !hint.is_empty() {
                    ui.space(1.0);
                    note(ui, &hint);
                }
                if *other != Update::Looking {
                    ui.space(12.0);
                    if push(ui, &[("update/look", t!("Look now"), None, Kind::Quiet)]).is_some() {
                        send(AppCmd::LookForUpdate);
                    }
                }
            }
        }
        between(ui);
        n.flag(ui, "update/weekly", t!("Look by itself once a week"), t!("Off, and this app never goes online at all."), n.set.app.updates, |s, v| s.app.updates = v);
    });
}

fn settings(ui: &mut Ui, n: &mut Now) {
    topic(ui, "file", &signs::GEAR, |ui| {
        let ink = ui.look.ink;
        ui.text(t!("Your settings"), LABEL, ink);
        ui.space(1.0);
        if n.keep.reset {
            note(ui, t!("Everything goes back to how it was at the start, and you pick your limit again. Your headphones keep their names. Really?"));
            ui.space(12.0);
            match push(ui, &[("file/really", t!("Yes, start over"), None, Kind::Main), ("file/no", t!("No, keep them"), None, Kind::Quiet)]) {
                Some(i) => {
                    n.keep.reset = false;
                    ui.redo = true;
                    if i == 0 {
                        n.hub.send(Cmd::App(AppCmd::ResetSettings));
                    }
                }
                None if ui.key(Key::Esc) => {
                    n.keep.reset = false;
                    ui.redo = true;
                }
                None => {}
            }
            return;
        }
        note(ui, t!("One readable file, for a new PC or just in case. Only your limit isn't in it: you pick that on each PC."));
        ui.space(12.0);
        match push(ui, &[("file/save", t!("Save"), None, Kind::Quiet), ("file/load", t!("Load"), None, Kind::Quiet), ("file/reset", t!("Start over"), None, Kind::Quiet)]) {
            Some(0) => n.hub.send(Cmd::App(AppCmd::SaveSettings)),
            Some(1) => n.hub.send(Cmd::App(AppCmd::LoadSettings)),
            Some(_) => {
                n.keep.reset = true;
                ui.redo = true;
            }
            None => {}
        }
    });
}
