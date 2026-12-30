//! Every page in a made-up language whose words are about 40 % longer. In a process of its own, because the language is one for all:
//! `cargo test -p face --example pages`.
use super::stage::{Robot, Stage};
use base::{
    Hub,
    hub::{Check, Health, Page, Update},
    loud::{LoudNotice, ProgramKey},
    sound::{Drop, Headset, SoundCmd, Why},
};
use face::{
    first_run::FirstRun,
    settings::{Book, PAGES},
};
use kit::*;
use std::{
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, SystemTime},
};

/// Bent so that every part of every page shows up.
fn everything() -> Rc<Stage> {
    let h = Stage::new();
    h.change(&mut |s| {
        s.loud.night.on = true;
        s.sound.call_mode = base::settings::CallMode::OnlyInCalls;
        s.pods.to_speakers = true;
        s.pods.quieter_instead = true;
        s.pods.history = true;
        s.keys.connect = Some("Ctrl+Alt+Shift+PageDown".into());
        s.keys.louder = Some("Ctrl+Alt+PageUp".into());
        s.programs.insert(ProgramKey("game.exe|x".into()), base::settings::Program { name: "FC 26".into(), offset: -4.0, ..Default::default() });
    });
    *h.sound.borrow_mut() = Some(Box::new(|v| {
        v.in_call_quality = Some((base::demo::PAIR, ProgramKey("discord.exe".into()), "Discord".into()));
        v.headsets.push(Headset { address: 9, name: "WH-1000XM5".into(), battery: Some(70), ..Default::default() });
        for (t, why) in [(400, Why::Microphone("Discord".into())), (9000, Why::WeakSignal(-88)), (90_000, Why::Battery(5)), (200_000, Why::Unknown)] {
            v.drops.push(Drop { at: SystemTime::now() - Duration::from_secs(t), address: 0, headset: "AirPods Pro".into(), why, ms: Some(1900) });
        }
    }));
    *h.media.borrow_mut() = Some(Box::new(|v| v.phones = vec![("a".into(), "iPhone".into())]));
    *h.app.borrow_mut() = Some(Box::new(|v| {
        v.update = Update::There { version: "1.1".into(), news: vec!["1.1 1.1".into()] };
        v.checks = vec![Check { what: "Bluetooth".into(), health: Health::Bad, text: "0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9".into(), fix: Some((base::t!("Switch it on").into(), base::Cmd::Sound(SoundCmd::Bluetooth(true)))) }];
        v.key_problems = vec![("louder".into(), base::t!("Keys with the Windows key belong to Windows.").into())];
    }));
    *h.loud.borrow_mut() = Some(Box::new(|v| {
        v.resting = true;
        v.notices.push(LoudNotice::Exclusive(ProgramKey("spotify.exe".into()), "Spotify".into()));
    }));
    h
}

/// Two widgets on top of each other, or something outside of the window.
fn collisions(r: &Robot) -> Vec<String> {
    let mut bad = vec![];
    let solid: Vec<&Node> = r.mem.nodes.iter().filter(|n| n.role != Role::Picture && n.rect.w > 0.0 && n.rect.h > 0.0).collect();
    for (i, a) in solid.iter().enumerate() {
        if a.rect.x < -0.5 || a.rect.right() > r.size.0 + 0.5 {
            bad.push(format!("{} leaves the window: {:?}", a.id, a.rect));
        }
        for b in &solid[i + 1..] {
            let c = a.rect.cut(b.rect);
            if c.w > 1.5 && c.h > 1.5 {
                bad.push(format!("{} lies on {}: {:?} {:?}", a.id, b.id, a.rect, b.rect));
            }
        }
    }
    bad
}

/// Words that a person or a maker gave to something.
const NAMES: [&str; 22] = ["AirPods Pro", "AirPods Pro 3", "WH-1000XM5", "Discord", "Firefox", "Fortnite", "Spotify", "Steam", "FC 26", "iPhone", "Desk Mic 2", "Realtek Audio", "Bluetooth", "Windows", "Why Is This So Loud?", "English", "Polski", "Signal", "Skype", "Slack", "Teams", "Zoom"];
fn is_name(t: &str) -> bool {
    let mut rest = t.to_string();
    for n in NAMES.iter().chain(&["Ms teams", "Whatsapp", "Telegram", "Ctrl+", "Alt+", "Shift+", "PageDown", "PageUp", "Speakers", "Headphones", "Microphone", "dB", "MB"]) {
        rest = rest.replace(n, "");
    }
    // Words of one or two letters stay as they are in the made-up language.
    !rest.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() > 2)
}

/// The language counts for the whole program, so only one test at a time may switch it.
static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn everything_fits_with_long_words_and_nothing_stays_english() {
    let _alone = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let seen = |lang: &str| {
        base::words::set(lang);
        let mut all = BTreeSet::new();
        for page in PAGES {
            for (w, h, scale) in [(868.0, 640.0, 1.0), (560.0, 460.0, 1.0), (640.0, 480.0, 1.5)] {
                let mut b = Book::new(everything(), page);
                b.unfold();
                let mut r = Robot::new(&mut b, w, h);
                r.scale = scale;
                r.wait(0.2);
                if page == Page::Programs {
                    r.click("spotify.exe/more");
                }
                let bad = collisions(&r);
                assert!(bad.is_empty(), "{lang}, {page:?} at {w} x {h}, scale {scale}:\n{}", bad.join("\n"));
                all.extend(r.mem.nodes.iter().map(|n| (format!("{page:?}"), n.name.clone())));
            }
        }
        for (w, h) in [(560.0, 620.0), (480.0, 520.0)] {
            let mut f = FirstRun::new(everything());
            let mut r = Robot::new(&mut f, w, h);
            for i in 0..5 {
                r.wait(0.4);
                let bad = collisions(&r);
                assert!(bad.is_empty(), "{lang}, step {} of the first run at {w} x {h}:\n{}", i + 1, bad.join("\n"));
                all.extend(r.mem.nodes.iter().map(|n| (format!("first run {}", i + 1), n.name.clone())));
                r.click("next");
            }
        }
        all
    };
    for (code, ..) in base::words::LANGUAGES {
        seen(code);
    }
    let (long, english) = (seen("long"), seen("en"));
    let same: Vec<_> = long.intersection(&english).filter(|(_, t)| !is_name(t)).collect();
    assert!(same.is_empty(), "these don't go through t!: {same:#?}");
    assert!(english.len() > 250, "only {} texts were seen", english.len());
}

/// Everything a person reads in the panel, in every language. Names may be cut, words may not.
#[test]
fn no_word_is_cut_in_the_panel() {
    use base::{pods::Doing, sound::Busy};
    type Set = fn(&Stage);
    let states: [(&str, Set); 18] = [
        ("connected", |_| {}),
        ("not connected", |h| *h.sound.borrow_mut() = Some(Box::new(|s| s.headsets.iter_mut().for_each(|h| (h.connected, h.ready) = (false, false))))),
        ("connecting", |h| *h.sound.borrow_mut() = Some(Box::new(|s| s.busy = Some(Busy::Connecting { address: base::demo::PAIR, since: std::time::SystemTime::now() })))),
        ("elsewhere", |h| {
            *h.sound.borrow_mut() = Some(Box::new(|s| s.headsets.iter_mut().for_each(|h| (h.connected, h.ready) = (false, false))));
            *h.pods.borrow_mut() = Some(Box::new(|p| p.pairs.iter_mut().for_each(|p| (p.doing, p.heard) = (Doing::Playing, Some(std::time::SystemTime::now())))));
        }),
        ("a call elsewhere", |h| {
            *h.sound.borrow_mut() = Some(Box::new(|s| s.headsets.iter_mut().for_each(|h| (h.connected, h.ready) = (false, false))));
            *h.pods.borrow_mut() = Some(Box::new(|p| p.pairs.iter_mut().for_each(|p| (p.doing, p.heard) = (Doing::Call, Some(std::time::SystemTime::now())))));
        }),
        ("idle elsewhere", |h| {
            *h.sound.borrow_mut() = Some(Box::new(|s| s.headsets.iter_mut().for_each(|h| (h.connected, h.ready) = (false, false))));
            *h.pods.borrow_mut() = Some(Box::new(|p| p.pairs.iter_mut().for_each(|p| (p.doing, p.heard) = (Doing::Idle, Some(std::time::SystemTime::now())))));
        }),
        ("phone quality", |h| *h.sound.borrow_mut() = Some(Box::new(|s| s.in_call_quality = Some((base::demo::PAIR, base::loud::ProgramKey("discord.exe".into()), "Discord".into()))))),
        ("hush", |h| *h.loud.borrow_mut() = Some(Box::new(|v| v.hush = true))),
        ("rest", |h| *h.loud.borrow_mut() = Some(Box::new(|v| (v.on, v.resting) = (false, true)))),
        ("muted", |h| *h.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().muted = true))),
        ("not set up", |h| h.change(&mut |s| s.set_up = false)),
        ("switched off", |h| h.change(&mut |s| s.loud.even = false)),
        ("many programs", |h| {
            *h.loud.borrow_mut() = Some(Box::new(|v| {
                let one = v.programs[0].clone();
                v.programs = (0..9).map(|i| base::loud::ProgramView { key: base::loud::ProgramKey(format!("p{i}.exe")), name: format!("P{i}"), ..one.clone() }).collect();
            }))
        }),
        ("rest until", |h| {
            *h.loud.borrow_mut() = Some(Box::new(|v| (v.on, v.resting) = (false, true)));
            *h.app.borrow_mut() = Some(Box::new(|v| v.rest_until = Some(std::time::SystemTime::now() + std::time::Duration::from_secs(1500))));
        }),
        ("sleep timer", |h| *h.app.borrow_mut() = Some(Box::new(|v| v.sleep_at = Some(std::time::SystemTime::now() + std::time::Duration::from_secs(1500))))),
        ("night", |h| {
            h.change(&mut |s| (s.loud.night.on, s.loud.night.from, s.loud.night.to) = (true, 1, 0));
            *h.loud.borrow_mut() = Some(Box::new(|v| {
                let o = v.output.as_mut().unwrap();
                (o.ceiling, o.loudness) = (Some(65.0), 65.0);
            }));
        }),
        ("loud headphones", |h| *h.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().loudness = 84.0))),
        ("no battery yet", |h| {
            *h.sound.borrow_mut() = Some(Box::new(|s| s.headsets.iter_mut().for_each(|h| (h.connected, h.ready) = (false, false))));
            *h.pods.borrow_mut() = Some(Box::new(|p| p.pairs.iter_mut().for_each(|p| (p.left, p.right, p.case, p.heard) = (None, None, None, None))));
        }),
    ];
    let _alone = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let mut bad = BTreeSet::new();
    for (code, ..) in base::words::LANGUAGES {
        base::words::set(code);
        for (state, set) in &states {
            let hub = Stage::new();
            set(&hub);
            let mut p = face::panel::Panel::new(hub.clone());
            let mut r = Robot::new(&mut p, 372.0, 700.0);
            r.wait(0.1);
            kit::ui::cut_texts();
            r.step(0.03, Input::None);
            for t in kit::ui::cut_texts().into_iter().filter(|t| !t.contains("Desk Microphone")) {
                bad.insert(format!("{code}, {state}: {t}"));
            }
        }
    }
    base::words::set("en");
    assert!(bad.is_empty(), "{} are cut:\n{}", bad.len(), bad.into_iter().collect::<Vec<_>>().join("\n"));
}

/// The same with a program that was clicked: what is in the way of its slider stands in one line next to its name.
#[test]
fn no_word_is_cut_next_to_a_program_in_the_panel() {
    use base::loud::*;
    type Bend = fn(&mut LoudView);
    let states: [(&str, f32, Bend); 9] = [
        ("as the rest", 0.0, |_| {}),
        ("louder", 11.0, |v| v.output.as_mut().unwrap().ceiling = None),
        ("quieter", -14.0, |_| {}),
        ("highest", 15.0, |_| {}),
        ("night", 6.0, |v| {
            let o = v.output.as_mut().unwrap();
            (o.ceiling, o.limit) = (Some(65.0), Some(65.0));
        }),
        ("itself", 12.0, |v| (v.programs[0].would_be, v.programs[0].turned) = (Some(60.0), 0.0)),
        ("gentle", 0.0, |v| (v.programs[0].gentle, v.programs[0].is) = (true, Some(70.0))),
        ("muted", 3.0, |v| v.programs[0].muted = true),
        ("resting", 3.0, |v| (v.on, v.resting) = (false, true)),
    ];
    let _alone = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    let mut bad = BTreeSet::new();
    for (code, ..) in base::words::LANGUAGES {
        base::words::set(code);
        for (state, offset, f) in states {
            let hub = Stage::new();
            hub.change(&mut |s| {
                s.programs.entry(ProgramKey("fortnite.exe".into())).or_default().offset = offset;
                if state == "night" {
                    (s.loud.night.on, s.loud.night.from, s.loud.night.to) = (true, 1, 0);
                }
            });
            *hub.loud.borrow_mut() = Some(Box::new(f));
            let mut p = face::panel::Panel::new(hub.clone());
            let mut r = Robot::new(&mut p, 372.0, 700.0);
            r.wait(0.1);
            r.click("program/fortnite.exe");
            kit::ui::cut_texts();
            r.step(0.03, Input::None);
            for t in kit::ui::cut_texts().into_iter().filter(|t| !t.contains("Desk Microphone")) {
                bad.insert(format!("{code}, {state}: {t}"));
            }
        }
    }
    base::words::set("en");
    assert!(bad.is_empty(), "{} are cut:\n{}", bad.len(), bad.into_iter().collect::<Vec<_>>().join("\n"));
}
