//! Draws the big card and every note into pictures, and strips of their movements:
//! `cards FOLDER [part of a name] [scale] [small|normal|large] [long]`. `long` makes every text about 40 % longer.
//! `cards --live measure|hear|places FILE` opens real windows instead, see `live.rs`. Only for a desktop nobody sees.
mod live;
#[path = "../../src/cards/stage.rs"]
mod stage;
use base::{demo::PAIR, hub::*, loud::*, pods::*, settings, sound::*};
use face::cards::{big::*, note::Note, queue::Queue};
use kit::{DAY, Input, Look, NIGHT, View, clock, image, image::Image, window};
use stage::{Film, World};
use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    time::{Duration, SystemTime},
};

/// Puts pictures next to each other, each at the bottom of its row.
fn sheet(pics: &[Image], cols: usize, to: &Path) {
    if pics.is_empty() {
        return;
    }
    let w = pics.iter().map(|p| p.w).max().unwrap() + 12;
    let rows: Vec<i32> = pics.chunks(cols).map(|r| r.iter().map(|p| p.h).max().unwrap() + 12).collect();
    let (sw, sh) = (w * cols.min(pics.len()) as i32, rows.iter().sum::<i32>());
    let mut px = vec![0xFF80_8080u32; (sw * sh) as usize];
    let mut top = 0;
    for (r, row) in pics.chunks(cols).enumerate() {
        for (i, p) in row.iter().enumerate() {
            let (x, y) = (i as i32 * w + 6, top + rows[r] - p.h - 6);
            for j in 0..p.h {
                for k in 0..p.w {
                    let c = p.px[(j * p.w + k) as usize];
                    if c >> 24 != 0 {
                        px[((y + j) * sw + x + k) as usize] = c | 0xFF00_0000;
                    }
                }
            }
        }
        top += rows[r];
    }
    image::write_png(to, sw, sh, &px).unwrap();
}

fn note(hub: &Rc<World>, what: Show) -> Note {
    let q = Rc::new(RefCell::new(Queue::default()));
    q.borrow_mut().offer(what, 20, clock());
    Note::new(hub.clone(), q)
}

fn notes() -> Vec<Show> {
    let low = |parts: &[(Part, u8)]| Show::BatteryLow { address: PAIR, parts: parts.to_vec() };
    let volume = |loudness, part, muted, ceiling| Show::Volume { loudness, part, muted, ceiling, asked: false };
    let drop = |why, ms| Show::Dropped(Drop { at: SystemTime::now(), address: 0, headset: "AirPods Pro".into(), why, ms });
    let caught = |kind, name: &str| Show::Caught(Caught { at: SystemTime::now(), program: ProgramKey("firefox.exe".into()), name: name.into(), kind, would_be: 104.0, kept_at: 72.0 });
    vec![
        Show::Connected(PAIR),
        Show::Disconnected(PAIR),
        Show::Moved(PAIR),
        Show::ConnectFailed(PAIR, "They didn't answer. Take them out of the case, keep them near the PC and try again.".into()),
        low(&[(Part::Left, 10)]),
        low(&[(Part::Left, 20), (Part::Right, 20)]),
        low(&[(Part::Case, 10)]),
        low(&[(Part::Whole, 15)]),
        Show::BatteryFull(PAIR),
        Show::Uneven { address: PAIR, part: Part::Right },
        Show::CallQuality { program: "Discord".into(), offer_mic: Some("Studio Mic".into()) },
        Show::CallQuality { program: "Discord".into(), offer_mic: None },
        drop(Why::Battery(5), Some(2100)),
        drop(Why::Microphone("Discord".into()), Some(1900)),
        drop(Why::WeakSignal(-90), Some(700)),
        drop(Why::Unknown, Some(3000)),
        drop(Why::Microphone("Discord".into()), None),
        Show::Fixed { ok: true, text: "The sound is back. A stuck call connection was the reason.".into() },
        Show::Fixed { ok: false, text: "That didn't help. Put them in the case for ten seconds, take them out and connect again.".into() },
        Show::SoundSystemGone,
        Show::OutputChanged { name: "Realtek Audio".into() },
        Show::OutputChanged { name: "AirPods Pro".into() },
        volume(72.0, 0.6, false, false),
        volume(85.0, 0.95, false, true),
        volume(72.0, 0.6, true, false),
        Show::MicMuted(true),
        Show::MicMuted(false),
        caught(CaughtKind::Blast, "Firefox"),
        caught(CaughtKind::VolumeJump, "Windows"),
        Show::Update("1.1.0".into()),
        Show::Several,
        Show::Say("Hush. Everything is quiet now.".into()),
        Show::Say("Bluetooth is off.".into()),
        Show::Say("No headphones are set up on this PC yet, and no phone is set up for music either.".into()),
    ]
}

/// The big card in every situation.
fn cards(size: settings::Size, long: bool) -> Vec<(&'static str, Big)> {
    let case = About::Case(PAIR);
    let name = if long { "Rafał's wonderful AirPods Pro of the third generation" } else { "AirPods Pro" };
    let world = |on: bool, f: &dyn Fn(&World)| {
        World::new(on).with(|w| {
            w.made.change(&mut |s| s.pods.card_size = size);
            w.pair(|p| p.name = name.into());
            if long {
                w.heard(|s| s.mics[0].device = "Studio Microphone with a very long name".into());
            }
            f(w)
        })
    };
    let big = |w: Rc<World>, a: &About| Big::new(w, a.clone(), Default::default());
    let failed = |w: Rc<World>, why: &str| {
        let mail = Rc::new(RefCell::new(Mail { failed: Some(why.into()), ..Default::default() }));
        Big::new(w, case.clone(), mail)
    };
    let old = |h: u64| SystemTime::now() - Duration::from_secs(h * 3600);
    vec![
        ("free", big(world(false, &|_| {}), &case)),
        ("elsewhere", big(world(false, &|w| w.pair(|p| p.doing = Doing::Playing)), &case)),
        ("connecting", big(world(false, &|w| w.heard(|s| s.busy = Some(Busy::Connecting { address: PAIR, since: SystemTime::now() }))), &case)),
        ("connected", big(world(true, &|_| {}), &case)),
        ("failed", failed(world(false, &|_| {}), "The PC and the headphones don't recognise each other any more. Remove them in Windows' Bluetooth settings and pair them again.")),
        (
            "low",
            big(
                world(false, &|w| {
                    w.pair(|p| {
                        p.left.as_mut().unwrap().percent = 10;
                        p.right.as_mut().unwrap().charging = true;
                        let c = p.case.as_mut().unwrap();
                        (c.percent, c.at) = (20, old(3));
                    })
                }),
                &case,
            ),
        ),
        ("one bud", big(world(false, &|w| w.pair(|p| (p.in_case, p.ears.left, p.left) = (false, Some(true), None))), &case)),
        ("taken out", big(world(false, &|w| w.pair(|p| p.in_case = false)), &About::Out(PAIR))),
        ("new", big(world(false, &|_| {}), &About::New("AirPods Pro 3".into()))),
        (
            "over ear",
            big(world(false, &|w| w.pair(|p| (p.shape, p.whole, p.left, p.right, p.case, p.in_case) = (base::pods::Shape::OverEar, p.left, None, None, None, false))), &About::Out(PAIR)),
        ),
        ("others", big(world(true, &|w| w.pair(|p| (p.shape, p.left, p.right, p.case, p.whole) = (base::pods::Shape::Other, None, None, None, p.left))), &case)),
    ]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|a| a == "--live") {
        return live::run(&a[1..]);
    }
    let to = std::path::PathBuf::from(a.first().expect("which folder?"));
    let only = a.get(1).cloned().unwrap_or_default();
    let scale: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let size = match a.get(3).map(|s| s.as_str()) {
        Some("small") => settings::Size::Small,
        Some("large") => settings::Size::Large,
        _ => settings::Size::Normal,
    };
    let long = a.get(4).is_some_and(|s| s == "long");
    base::words::set(a.get(4).map_or("en", |s| s));
    std::fs::create_dir_all(&to).unwrap();
    let wanted = |n: &str| n.contains(&only);
    let picture = |v: &mut dyn View, l: &'static Look| {
        let k = scale * v.zoom();
        window::picture(v, 316.0, 300.0, k, l, true)
    };

    for (l, n) in [(&DAY, "day"), (&NIGHT, "night")] {
        if wanted("cards") {
            let pics: Vec<Image> = cards(size, long).iter_mut().map(|(_, v)| picture(v, l)).collect();
            sheet(&pics, 4, &to.join(format!("cards-{n}.png")));
        }
        if only == "states" {
            // The card at five moments, each as a picture of its own.
            for k in [1.0, 2.0] {
                let save = |f: &mut Film, name: &str| {
                    let i = f.next(0.0, Input::None);
                    image::write_png(&to.join(format!("{name}-{n}-{k}.png")), i.w, i.h, &i.px).unwrap();
                };
                let hub = World::new(false);
                let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
                let mut f = Film::new(&mut v, l, k);
                f.next(0.02, Input::None);
                save(&mut f, "shut");
                f.next(0.2, Input::None);
                save(&mut f, "half");
                f.wait(1.8);
                save(&mut f, "open");
                f.next(0.02, Input::Click("go".into()));
                f.wait(1.0);
                hub.connected(true);
                f.wait(1.3);
                save(&mut f, "connected");
                let hub = World::new(false).with(|w| {
                    w.pair(|p| {
                        for (b, n) in [(&mut p.left, 60), (&mut p.right, 60), (&mut p.case, 100)] {
                            let b = b.as_mut().unwrap();
                            (b.percent, b.charging) = (n, true);
                        }
                    })
                });
                let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
                let mut f = Film::new(&mut v, l, k);
                f.wait(2.9);
                save(&mut f, "charging");
            }
        }
        if wanted("notes") {
            let hub = World::new(true).with(|w| {
                w.made.change(&mut |s| s.pods.card_size = size);
                w.made.app.borrow_mut().update = Update::There { version: "1.1.0".into(), news: vec!["The fox can swim now.".into()] };
                if long {
                    w.pair(|p| p.name = "Rafał's wonderful AirPods Pro of the third generation".into());
                }
            });
            let pics: Vec<Image> = notes().into_iter().map(|s| picture(&mut note(&hub, s), l)).collect();
            sheet(&pics, 3, &to.join(format!("notes-{n}.png")));
        }
        if wanted("film-card") {
            let hub = World::new(false);
            let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
            let mut f = Film::new(&mut v, l, 1.0);
            sheet(&f.run(54, 3), 6, &to.join(format!("film-card-open-{n}.png")));
            f.next(0.02, Input::Click("go".into()));
            let mut pics = f.run(40, 8);
            hub.connected(true);
            pics.extend(f.run(76, 4));
            sheet(&pics, 6, &to.join(format!("film-card-connect-{n}.png")));
        }
        if only.starts_with("own=") {
            // The person's own picture: `own=FILE`. It's read on another thread, so it takes a moment.
            let file = std::path::PathBuf::from(&only[4..]);
            let hub = World::new(false).with(|w| {
                w.made.change(&mut |s| {
                    s.pairs.insert(settings::address_key(PAIR), settings::Pair { picture: Some(file.clone()), ..Default::default() });
                })
            });
            let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
            let mut f = Film::new(&mut v, l, 1.0);
            let mut pics = f.run(6, 6);
            std::thread::sleep(Duration::from_millis(400));
            pics.extend(f.run(40, 6));
            f.next(0.02, Input::Click("go".into()));
            hub.connected(true);
            pics.extend(f.run(60, 12));
            let name = file.file_stem().unwrap().to_string_lossy().to_string();
            sheet(&pics, 6, &to.join(format!("own-{name}-{n}.png")));
        }
        if wanted("film-out") {
            // The case is opened, and two seconds later they are taken out.
            let hub = World::new(false);
            let mail = Rc::<RefCell<Mail>>::default();
            let mut v = Big::new(hub.clone(), About::Case(PAIR), mail.clone());
            let mut f = Film::new(&mut v, l, 1.0);
            f.wait(2.0);
            mail.borrow_mut().about = Some(About::Out(PAIR));
            hub.pair(|p| (p.in_case, p.lid_open) = (false, None));
            sheet(&f.run(36, 3), 6, &to.join(format!("film-out-{n}.png")));
        }
        if wanted("film-change") {
            // One note takes the place of another: higher, then lower again.
            let hub = World::new(true);
            let q = Rc::new(RefCell::new(Queue::default()));
            q.borrow_mut().offer(Show::Connected(PAIR), 20, clock());
            let mut v = Note::new(hub.clone(), q.clone());
            let mut f = Film::new(&mut v, l, 1.0);
            f.next(0.0, Input::None);
            let base = clock();
            f.wait(1.5);
            q.borrow_mut().offer(Show::Moved(PAIR), 30, base + 1.5);
            let mut pics = f.run(30, 3);
            f.wait(1.5);
            q.borrow_mut().offer(Show::Say("Bluetooth is off.".into()), 20, base + 3.5);
            pics.extend(f.run(30, 3));
            sheet(&pics, 5, &to.join(format!("film-change-{n}.png")));
        }
        if wanted("film-notes") {
            // Every note as it comes up: eight moments of the first second, one row each.
            let hub = World::new(true);
            let mut pics = vec![];
            for s in [Show::Moved(PAIR), Show::Update("1.1.0".into()), Show::Several, Show::BatteryFull(PAIR), Show::Volume { loudness: 72.0, part: 0.6, muted: false, ceiling: false, asked: false }] {
                let mut v = note(&hub, s);
                pics.extend(Film::new(&mut v, l, 1.0).run(48, 8));
            }
            sheet(&pics, 6, &to.join(format!("film-notes-{n}.png")));
        }
    }
}
