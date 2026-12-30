use super::{
    big::{About, Big, Course, Link, Mail},
    note::Note,
    queue::{Queue, Took, Weight, seconds, weight},
    stage::{Film, World},
    words,
};
use base::{Hub, demo::PAIR, hub::*, loud::*, pods::*, settings, sound::*};
use kit::{DAY, NIGHT, Role, ui::Input};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, SystemTime},
};

// ---- the rules of the big card ----

/// Lets the rules look at the world every 20 ms, until they want the card to go. Returns when that was.
fn until_gone(c: &mut Course, from: f64, most: f64, look: impl Fn(f64) -> (bool, bool, bool, bool)) -> Option<f64> {
    let mut t = from;
    while t < from + most {
        let (on, busy, shut, mouse) = look(t);
        if c.step(t, on, busy, shut, mouse, 8.0) {
            return Some(t);
        }
        t += 0.02;
    }
    None
}
const NOTHING: (bool, bool, bool, bool) = (false, false, false, false);

#[test]
fn the_card_leaves_by_itself_and_waits_for_the_mouse() {
    let mut c = Course::new(8.0);
    assert!((until_gone(&mut c, 0.0, 20.0, |_| NOTHING).unwrap() - 8.0).abs() < 0.1);
    // The mouse is on it from second 5 to second 30.
    let mut c = Course::new(8.0);
    let end = until_gone(&mut c, 0.0, 60.0, |t| (false, false, false, (5.0..30.0).contains(&t))).unwrap();
    assert!((30.0..34.0).contains(&end), "gone at {end}");
}
#[test]
fn shutting_the_case_takes_the_card_away_at_once() {
    let mut c = Course::new(8.0);
    let end = until_gone(&mut c, 0.0, 20.0, |t| (false, false, t > 3.0, true)).unwrap();
    assert!((3.0..3.4).contains(&end), "gone at {end}, also with the mouse on it");
    // Pressed the button, took them out, shut the empty case: the card stays and tells how it went.
    let mut c = Course::new(8.0);
    c.step(0.0, false, false, false, false, 8.0);
    c.asked(0.1);
    let end = until_gone(&mut c, 0.1, 60.0, |t| (t > 12.0, t < 12.0, t > 2.0, false)).unwrap();
    assert!((14.0..16.0).contains(&end), "gone at {end}");
    assert!(matches!(c.link, Link::On { fresh: true, .. }));
}
#[test]
fn an_old_view_does_not_shut_a_card_that_just_came() {
    // The news that the case was opened was quicker than the view: for a moment it still says "shut".
    let mut c = Course::new(8.0);
    let end = until_gone(&mut c, 0.0, 20.0, |t| (false, false, t < 0.7, false)).unwrap();
    assert!((end - 8.0).abs() < 0.1, "gone at {end}");
    // Opened and shut again before anybody looked.
    let mut c = Course::new(8.0);
    let end = until_gone(&mut c, 0.0, 20.0, |_| (false, false, true, false)).unwrap();
    assert!((2.0..2.5).contains(&end), "gone at {end}");
}
#[test]
fn it_comes_where_the_person_wants_it() {
    use settings::Place;
    let icon = windows::Win32::Foundation::RECT { left: 1700, top: 1040, right: 1724, bottom: 1064 };
    let spot = |p| {
        let mut s = base::Settings::default();
        s.pods.card_place = p;
        super::spot(&s, Some(icon))
    };
    assert_eq!(spot(Place::Tray), kit::window::Spot::Tray(Some(icon)));
    for (p, x, y) in [(Place::TopLeft, -1, -1), (Place::Top, 0, -1), (Place::BottomRight, 1, 1), (Place::Center, 0, 0)] {
        // On the screen with the icon, whichever that is.
        assert_eq!(spot(p), kit::window::Spot::Corner(x, y, Some(windows::Win32::Foundation::POINT { x: 1712, y: 1052 })));
    }
}
#[test]
fn connecting_never_ends_in_silence() {
    // Nobody ever answers.
    let mut c = Course::new(8.0);
    c.asked(0.0);
    let end = until_gone(&mut c, 0.0, 90.0, |_| NOTHING).unwrap();
    assert!(matches!(&c.link, Link::Failed(w) if w.is_empty()) && end > 28.0, "gone at {end}");
    // It was at it and gave up without a word.
    let mut c = Course::new(8.0);
    c.asked(0.0);
    until_gone(&mut c, 0.0, 9.0, |t| (false, t < 5.0, false, false));
    assert!(matches!(c.link, Link::Failed(_)));
    // The reason comes from outside and stays long enough to be read.
    let mut c = Course::new(8.0);
    c.asked(0.0);
    until_gone(&mut c, 0.0, 7.0, |_| (false, true, false, false));
    c.failed("Bluetooth is off.".into());
    let end = until_gone(&mut c, 7.0, 60.0, |_| NOTHING).unwrap();
    assert!(end - 7.0 >= 9.9, "only {} s to read it", end - 7.0);
}
#[test]
fn it_follows_what_happens_elsewhere() {
    let mut c = Course::new(8.0);
    c.step(0.0, true, false, false, false, 8.0);
    assert!(matches!(c.link, Link::On { fresh: false, .. }), "it was connected before: nothing to celebrate");
    c.step(1.0, false, false, false, false, 8.0);
    assert_eq!(c.link, Link::Off);
    c.step(2.0, false, true, false, false, 8.0);
    assert!(matches!(c.link, Link::Going { .. }), "somebody pressed the button in the panel");
    c.step(3.0, true, false, false, false, 8.0);
    assert!(matches!(c.link, Link::On { fresh: true, .. }));
}

// ---- which note is on the screen ----

/// Name of the microphone in the made-up app.
fn mic() -> String {
    base::demo::sound(true).mics[0].device.clone()
}
fn volume(part: f32) -> Show {
    Show::Volume { loudness: 72.0, part, muted: false, ceiling: false, asked: false }
}
fn low(address: u64) -> Show {
    Show::BatteryLow { address, parts: vec![(Part::Left, 10)] }
}
fn now(q: &Queue) -> &Show {
    &q.now.as_ref().expect("nothing on the screen").what
}

#[test]
fn a_newer_note_takes_the_place_unless_it_is_a_trifle() {
    let mut q = Queue::default();
    assert_eq!(q.offer(Show::Connected(1), 20, 0.0), Took::Shown);
    assert_eq!(q.offer(Show::Several, 20, 2.0), Took::Shown);
    assert_eq!(q.offer(Show::Moved(1), 20, 3.0), Took::Shown);
    assert_eq!(q.offer(volume(0.5), 11, 4.0), Took::Dropped);
    assert_eq!(q.offer(Show::Update("1.1".into()), 20, 4.5), Took::Waits);
    assert_eq!(*now(&q), Show::Moved(1));
    // It has had its ten seconds: the one that waited comes.
    assert!(q.step(13.1, false));
    assert_eq!(*now(&q), Show::Update("1.1".into()));
    assert!(q.step(13.2, false) && !q.step(24.0, false));
}
#[test]
fn a_moving_volume_updates_the_open_bar() {
    let mut q = Queue::default();
    q.offer(volume(0.5), 11, 0.0);
    let n = q.now.as_ref().unwrap().number;
    for i in 1..40 {
        let t = i as f64 * 0.1;
        assert_eq!(q.offer(volume(0.5 + i as f32 / 100.0), 11, t), Took::Updated);
        assert!(q.step(t + 0.05, false));
    }
    let i = q.now.as_ref().unwrap();
    assert!(i.number == n && i.since == 0.0, "it must not jump up again");
    assert!(q.step(3.9 + 1.4, false) && !q.step(3.9 + 1.6, false), "gone one and a half seconds after the last change");
}
#[test]
fn the_newest_word_about_a_connection_counts() {
    let mut q = Queue::default();
    q.offer(Show::Moved(1), 20, 0.0);
    // "Bring them back?" is answered, although "connected" matters less.
    assert_eq!(q.offer(Show::Connected(1), 20, 4.0), Took::Updated);
    assert_eq!(*now(&q), Show::Connected(1));
    q.offer(Show::Moved(1), 20, 5.0);
    assert_eq!(q.offer(Show::Connected(2), 20, 6.0), Took::Dropped, "that is another pair");
    // Also while it still waits.
    q.offer(low(1), 20, 7.0);
    q.offer(Show::ConnectFailed(3, String::new()), 20, 7.5);
    q.offer(low(1), 20, 8.0);
    assert_eq!(*now(&q), low(1));
}
#[test]
fn what_nobody_could_read_comes_back() {
    let mut q = Queue::default();
    q.offer(low(1), 20, 0.0);
    assert_eq!(q.offer(Show::Say("Hush".into()), 4, 0.4), Took::Shown);
    let mut t = 0.4;
    while *now(&q) != low(1) {
        t += 0.1;
        assert!(q.step(t, false) && t < 20.0);
    }
    // But old news is no news.
    let mut q = Queue::default();
    q.offer(Show::Moved(1), 20, 0.0);
    q.offer(Show::Several, 20, 1.0);
    q.offer(Show::Update("1".into()), 20, 1.0);
    assert!(!q.step(40.0, false) || *now(&q) == Show::Moved(1));
    assert!(!q.step(60.0, false));
}
#[test]
fn the_mouse_keeps_a_note_and_the_card_holds_all_of_them() {
    let mut q = Queue::default();
    q.offer(Show::Connected(1), 20, 0.0);
    for i in 0..300 {
        assert!(q.step(i as f64 * 0.1, true));
    }
    assert!(q.step(33.0, false) && !q.step(34.5, false), "it still has its four seconds");
    q.offer(low(1), 20, 40.0);
    q.pause(40.5);
    assert!(q.now.is_none());
    assert_eq!(q.offer(volume(0.4), 11, 41.0), Took::Dropped);
    assert_eq!(q.offer(Show::Fixed { ok: true, text: "Works.".into() }, 6, 42.0), Took::Waits);
    q.held = false;
    assert!(q.next(45.0));
    assert_eq!(*now(&q), low(1), "the older one first when both matter the same");
}
#[test]
fn there_is_time_to_read_and_time_to_decide() {
    assert_eq!(seconds(&volume(0.1), 200), 1.5);
    assert!(seconds(&Show::Moved(1), 10) >= 10.0);
    assert!((4.0..6.0).contains(&seconds(&Show::Connected(1), 21)));
    let long = seconds(&Show::Say("x".into()), 120);
    assert!((8.0..=12.0).contains(&long), "{long}");
    assert!(weight(&Show::MicMuted(true)) == Weight::Important && weight(&volume(0.1)) == Weight::Trifle);
}

// ---- the words ----

#[test]
fn old_values_say_how_old_they_are() {
    let now = SystemTime::now();
    let ago = |m: u64| words::old(now - Duration::from_secs(m * 60), now);
    assert_eq!(ago(4), None);
    assert_eq!(ago(12).as_deref(), Some("12 min ago"));
    assert_eq!(ago(185).as_deref(), Some("3 h ago"));
    assert_eq!(ago(1500).as_deref(), Some("1 day ago"));
    assert_eq!(ago(9000).as_deref(), Some("6 days ago"));
    assert_eq!(words::old(now + Duration::from_secs(900), now), None, "the clock was set back");
}
#[test]
fn every_note_says_something_short_and_plain() {
    let hub = World::new(true);
    for what in every_note() {
        let say = words::note(&what, &*hub);
        assert!(!say.title.trim().is_empty(), "{what:?}");
        let all = format!("{} {} {}", say.title, say.body, say.button.map(|b| b.0).unwrap_or_default());
        assert!(!all.contains('!') && !all.contains("{}") && !all.to_lowercase().contains("safe"), "{all}");
        assert!(say.way == words::Way::Plain || !say.title.ends_with('.'), "{}", say.title);
        assert!(all.chars().count() < 170, "{} letters: {all}", all.chars().count());
    }
    let low = |parts: &[(Part, u8)]| words::note(&Show::BatteryLow { address: PAIR, parts: parts.to_vec() }, &*hub).title;
    assert_eq!(low(&[(Part::Left, 10)]), "Left bud: 10% left");
    assert_eq!(low(&[(Part::Case, 20)]), "Case: 20% left");
    assert_eq!(low(&[(Part::Right, 20), (Part::Left, 10)]), "Left bud 10%, right bud 20%");
    assert_eq!(low(&[(Part::Left, 20), (Part::Right, 20)]), "Both buds: 20% left");
    assert_eq!(low(&[(Part::Left, 0)]), "Left bud: under 10% left");
}

// ---- cards and notes, clicked through the widget list ----

fn every_note() -> Vec<Show> {
    let drop = |why, ms| Show::Dropped(Drop { at: SystemTime::now(), address: 0, headset: "AirPods Pro".into(), why, ms });
    let caught = |kind| Show::Caught(Caught { at: SystemTime::now(), program: ProgramKey("firefox.exe".into()), name: "Firefox".into(), kind, would_be: 104.0, kept_at: 72.0 });
    let low = |parts: &[(Part, u8)]| Show::BatteryLow { address: PAIR, parts: parts.to_vec() };
    vec![
        Show::Connected(PAIR),
        Show::Disconnected(PAIR),
        Show::Moved(PAIR),
        Show::ConnectFailed(PAIR, "They didn't answer. Take them out of the case, keep them near the PC and try again.".into()),
        Show::ConnectFailed(PAIR, String::new()),
        low(&[(Part::Left, 10)]),
        low(&[(Part::Left, 20), (Part::Right, 10)]),
        low(&[(Part::Case, 10)]),
        low(&[(Part::Whole, 15)]),
        low(&[]),
        Show::BatteryFull(PAIR),
        Show::Uneven { address: PAIR, part: Part::Left },
        Show::Uneven { address: PAIR, part: Part::Right },
        Show::CallQuality { program: "Discord".into(), offer_mic: Some("Studio Mic".into()) },
        Show::CallQuality { program: "Discord".into(), offer_mic: None },
        drop(Why::Battery(5), Some(2100)),
        drop(Why::Microphone("Discord".into()), Some(1900)),
        drop(Why::WeakSignal(-90), Some(700)),
        drop(Why::Gone, None),
        drop(Why::SoundSystem, None),
        drop(Why::Unknown, None),
        Show::Fixed { ok: true, text: "The sound is back. A stuck call connection was the reason.".into() },
        Show::Fixed { ok: false, text: String::new() },
        Show::SoundSystemGone,
        Show::OutputChanged { name: "Realtek Audio".into() },
        Show::OutputChanged { name: "AirPods Pro".into() },
        volume(0.6),
        Show::Volume { loudness: 85.0, part: 0.95, muted: false, ceiling: true, asked: true },
        Show::Volume { loudness: 40.0, part: 0.0, muted: true, ceiling: false, asked: true },
        Show::MicMuted(true),
        Show::MicMuted(false),
        caught(CaughtKind::Blast),
        caught(CaughtKind::FirstSound),
        caught(CaughtKind::VolumeJump),
        Show::Update("1.1.0".into()),
        Show::Several,
        Show::Say("Bluetooth is off.".into()),
        Show::Say("No headphones are set up on this PC yet, and no phone is set up for music either.".into()),
    ]
}
fn note(hub: &Rc<World>, what: Show) -> (Note, Rc<RefCell<Queue>>) {
    let q = Rc::new(RefCell::new(Queue::default()));
    let letters = words::note(&what, &**hub).letters();
    q.borrow_mut().offer(what, letters, kit::clock());
    (Note::new(hub.clone(), q.clone()), q)
}
/// Opens a note, clicks its button and returns what was sent.
fn press(hub: &Rc<World>, what: Show) -> Vec<String> {
    let (mut v, _q) = note(hub, what);
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.next(0.0, Input::None);
    assert!(f.click("go"), "no button");
    hub.sent()
}

#[test]
fn the_buttons_of_the_notes_do_what_they_say() {
    let hub = World::new(true);
    assert_eq!(press(&hub, Show::Moved(PAIR)), [format!("Sound(Connect({PAIR}))")]);
    assert_eq!(press(&hub, Show::ConnectFailed(PAIR, String::new())), [format!("Sound(Connect({PAIR}))")]);
    assert_eq!(press(&hub, Show::Update("1.1.0".into())), ["App(InstallUpdate)"]);
    assert_eq!(press(&hub, Show::Dropped(Drop { at: SystemTime::now(), address: 0, headset: "x".into(), why: Why::Unknown, ms: None })), ["Sound(Fix)"]);
    // By name or by id, and the answer is remembered.
    hub.made.change(&mut |s| s.sound.my_mic = settings::MyMic::Ask);
    for offer in [mic().as_str(), "demo-mic"] {
        assert_eq!(press(&hub, Show::CallQuality { program: "Discord".into(), offer_mic: Some(offer.into()) }), ["Sound(Mic(\"demo-mic\"))"]);
        assert_eq!(hub.settings().sound.my_mic, settings::MyMic::Keep);
    }
    // At most one button, and none where there is nothing to decide.
    for what in [Show::Connected(PAIR), low(PAIR), Show::Several, volume(0.5)] {
        let (mut v, _q) = note(&hub, what);
        let mut f = Film::new(&mut v, &DAY, 1.0);
        f.next(0.0, Input::None);
        assert!(f.node("go").is_none());
    }
}
#[test]
fn bring_them_back_stays_until_they_are_there() {
    let hub = World::new(false);
    let (mut v, q) = note(&hub, Show::Moved(PAIR));
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.next(0.0, Input::None);
    assert!(f.click("go"));
    f.wait(14.0);
    assert!(!f.closed && f.node("go").is_some_and(|n| n.off && n.name == "Connecting"), "it takes longer than the note would have stayed");
    hub.connected(true);
    f.wait(0.5);
    assert_eq!(*now(&q.borrow()), Show::Connected(PAIR));
    assert_eq!(f.node("alert").unwrap().name, "AirPods Pro connected");
    f.wait(9.0);
    assert!(f.closed);
    // And when it doesn't work, it says so and offers to try again.
    let hub = World::new(false);
    let (mut v, _q) = note(&hub, Show::Moved(PAIR));
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.next(0.0, Input::None);
    f.click("go");
    f.wait(3.0);
    hub.connected(false);
    f.wait(2.6);
    assert_eq!(f.node("alert").unwrap().name, "AirPods Pro didn't connect. They didn't answer this time.");
    assert_eq!(f.node("go").unwrap().name, "Try again");
}
#[test]
fn the_slider_of_a_new_output_moves_the_loudness() {
    let hub = World::new(true);
    let (mut v, _q) = note(&hub, Show::OutputChanged { name: "Realtek Audio".into() });
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.next(0.0, Input::None);
    let n = f.node("loudness").unwrap();
    assert_eq!((n.role, n.number.unwrap().2), (Role::Slider, 85.0), "it ends at the highest level the person picked");
    f.next(0.1, Input::Wish("loudness".into(), 60.0));
    assert_eq!(hub.sent(), ["Loud(Loudness(60.0))"]);
    f.next(0.1, Input::Steps("loudness".into(), -1));
    assert_eq!(hub.sent().len(), 1);
}
#[test]
fn a_note_that_is_no_longer_true_goes() {
    let hub = World::new(false);
    let (mut v, _q) = note(&hub, Show::Moved(PAIR));
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(3.0);
    assert!(!f.closed);
    hub.connected(true);
    f.next(0.1, Input::None);
    assert!(f.closed, "they came back by themselves");
    let hub = World::new(true);
    let (mut v, _q) = note(&hub, low(PAIR));
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(2.5);
    hub.pair(|p| p.left.as_mut().unwrap().charging = true);
    f.next(0.1, Input::None);
    assert!(f.closed, "it's being charged");
}
#[test]
fn every_note_can_be_closed_and_leaves_by_itself() {
    let hub = World::new(true).with(|w| w.heard(|s| s.in_call_quality = Some((PAIR, ProgramKey::default(), "Discord".into()))));
    for what in every_note() {
        let (mut v, _q) = note(&hub, what.clone());
        let mut f = Film::new(&mut v, &DAY, 1.0);
        f.next(0.0, Input::None);
        assert!(f.click("close") && f.closed, "{what:?}");
        let (mut v, _q) = note(&hub, what.clone());
        let mut f = Film::new(&mut v, &DAY, 1.0);
        f.wait(12.5);
        assert!(f.closed, "{what:?} is still there");
        // The window fades away for a moment and is drawn meanwhile.
        let last = f.next(0.03, Input::None);
        assert!(last.px.iter().all(|p| p >> 24 == 255), "{what:?} is empty while it fades away");
        assert!(f.node("alert").is_some());
        assert!(f.now > 1.4, "{what:?} was gone after {} s", f.now);
    }
}

#[test]
fn the_card_connects_and_tells_how_it_went() {
    let hub = World::new(false);
    let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(1.5);
    assert_eq!(f.node("go").unwrap().name, "Connect");
    assert_eq!(f.node("hello").unwrap().name, "AirPods Pro. Left 80%, Right 70%, Case 60%");
    assert_eq!(f.node("state").unwrap().name, "Right next to you");
    assert!(f.click("go"));
    assert_eq!(hub.sent(), [format!("Sound(Connect({PAIR}))")]);
    f.wait(12.0);
    let n = f.node("go").unwrap();
    assert!(n.name == "Connecting" && n.off && !f.closed);
    assert!(!f.click("go"), "pressing it again does nothing");
    hub.connected(true);
    f.wait(0.6);
    assert_eq!(f.node("go").unwrap().name, "Connected");
    assert_eq!(f.node("state").unwrap().name, format!("Connected. {} stays your microphone", mic()));
    f.wait(4.0);
    assert!(f.closed && hub.sent().is_empty());
}
#[test]
fn the_card_gives_the_reason_when_it_did_not_work() {
    let hub = World::new(false);
    let mail = Rc::<RefCell<Mail>>::default();
    let mut v = Big::new(hub.clone(), About::Case(PAIR), mail.clone());
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(1.0);
    f.click("go");
    f.wait(2.0);
    hub.connected(false);
    mail.borrow_mut().failed = Some("Bluetooth is off. Switch it on and try again.".into());
    f.next(0.1, Input::None);
    assert_eq!(f.node("state").unwrap().name, "That didn't work. Bluetooth is off. Switch it on and try again.");
    hub.sent();
    assert_eq!(f.node("go").unwrap().name, "Try again");
    assert!(f.click("go"));
    assert_eq!(hub.sent().len(), 1);
}
#[test]
fn the_card_goes_with_the_x_and_with_the_case() {
    let hub = World::new(false);
    let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(1.0);
    assert!(f.click("close") && f.closed);
    let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(2.0);
    hub.pair(|p| p.lid_open = Some(false));
    f.wait(0.4);
    assert!(f.closed);
    assert!(f.next(0.03, Input::None).px.iter().all(|p| p >> 24 == 255), "it's still drawn while it fades away");
    // Connected all along: the button only says so.
    let hub = World::new(true);
    let mut v = Big::new(hub.clone(), About::Case(PAIR), Default::default());
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(1.0);
    assert_eq!(f.node("go").unwrap().name, "Connected");
    assert!(f.click("go") && f.closed && hub.sent().is_empty());
}
#[test]
fn taking_them_out_changes_the_open_card() {
    let hub = World::new(false);
    let mail = Rc::<RefCell<Mail>>::default();
    let mut v = Big::new(hub.clone(), About::Case(PAIR), mail.clone());
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(6.0);
    mail.borrow_mut().about = Some(About::Out(PAIR));
    hub.pair(|p| (p.in_case, p.lid_open) = (false, None));
    f.wait(1.0);
    assert_eq!(f.node("state").unwrap().name, "Just taken out");
    // The empty case may be shut now, and there is time for the question.
    hub.pair(|p| p.lid_open = Some(false));
    f.wait(5.0);
    assert!(!f.closed);
    f.wait(3.0);
    assert!(f.closed);
}
#[test]
fn a_new_pair_gets_help_with_the_first_steps() {
    let hub = World::new(false);
    let mut v = Big::new(hub.clone(), About::New("AirPods Pro 3".into()), Default::default());
    let mut f = Film::new(&mut v, &DAY, 1.0);
    f.wait(1.0);
    assert_eq!((f.node("name").unwrap().name.as_str(), f.node("go").unwrap().name.as_str()), ("AirPods Pro 3", "Set them up"));
    f.click("go");
    assert_eq!(hub.sent(), ["App(WindowsPage(\"ms-settings:bluetooth\"))"]);
    f.wait(20.0);
    assert!(!f.closed && f.node("state").unwrap().name.contains("Hold the button"));
    assert!(f.click("go") && f.closed);
}
#[test]
fn the_own_picture_takes_the_place_of_the_drawing() {
    let file = std::env::temp_dir().join(format!("wl-own-{}.png", std::process::id()));
    let picture = |ok: bool| {
        if ok {
            // A green square with empty margins.
            let px: Vec<u32> = (0..400).map(|i| if (5..15).contains(&(i / 20)) && (5..15).contains(&(i % 20)) { 0xFF00_FF00 } else { 0 }).collect();
            kit::image::write_png(&file, 20, 20, &px).unwrap();
        } else {
            std::fs::write(&file, "no picture").unwrap();
        }
        let hub = World::new(false).with(|w| {
            w.made.change(&mut |s| {
                s.pairs.insert(settings::address_key(PAIR), settings::Pair { picture: Some(file.clone()), ..Default::default() });
            })
        });
        let mut v = Big::new(hub, About::Case(PAIR), Default::default());
        let mut f = Film::new(&mut v, &DAY, 1.0);
        // Another thread reads the file, and on a full PC that takes a while. The card's own clock goes slowly meanwhile: after eight of
        // its seconds it leaves, and then no picture comes any more. A broken file gets its second, too.
        for n in 0..3000 {
            std::thread::sleep(Duration::from_millis(5));
            let i = f.next(0.002, Input::None);
            if n >= 200 && (!ok || i.px.contains(&0xFF00_FF00)) {
                break;
            }
        }
        // Until it has come up out of the sand.
        for _ in 0..75 {
            f.next(0.02, Input::None);
        }
        let i = f.next(0.02, Input::None);
        let green = i.px.iter().filter(|p| **p == 0xFF00_FF00).count();
        // Whatever stands on the sand reaches down to the row of the fox's feet.
        let lowest = (0..i.h).rev().find(|y| (0..i.w).any(|x| i.px[(y * i.w + x) as usize] == 0xFF00_FF00));
        (green, lowest)
    };
    let (green, lowest) = picture(true);
    assert!(green > 10_000 && lowest == Some(66 * 3 - 1), "{green} green dots, down to {lowest:?}");
    assert_eq!(picture(false).0, 0, "a broken file: our drawing");
    let _ = std::fs::remove_file(&file);
}
#[test]
fn what_they_do_elsewhere_is_told_honestly() {
    let say = |f: &dyn Fn(&mut PairView)| {
        let hub = World::new(false);
        hub.pair(f);
        let (p, s, set) = (hub.pods(), hub.sound(), hub.settings());
        words::state(&About::Case(PAIR), &Link::Off, p.pairs.first(), &s, &set)
    };
    assert_eq!(say(&|p| p.doing = Doing::Playing), "Connected to another device", "in the case nobody can know whether they play");
    assert_eq!(say(&|p| (p.doing, p.in_case, p.ears.left) = (Doing::Playing, false, Some(true))), "Playing on another device");
    assert_eq!(say(&|p| p.doing = Doing::Call), "In a call on another device");
    assert_eq!(say(&|p| p.doing = Doing::Free), "Right next to you");
    assert_eq!(say(&|p| p.sure = Sure::Several), "Several pairs are close by");
}

// ---- everything fits ----

/// Every size, scale and light, with short and with long texts: nothing leaves the window, nothing lies on something else.
#[test]
fn nothing_overlaps_and_nothing_is_cut() {
    everything_fits(false);
    // The language counts for the whole process, and other tests read their sentences at the same time. So the long words get
    // a process of their own.
    let me = std::env::current_exe().unwrap();
    let out = std::process::Command::new(me).args(["--exact", "cards::tests::long_words"]).env("WL_LONG_WORDS", "1").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
}
/// Does nothing unless the test above started it.
#[test]
fn long_words() {
    if std::env::var_os("WL_LONG_WORDS").is_some() {
        base::words::set("long");
        everything_fits(true);
    }
}
fn everything_fits(long: bool) {
    let mut worst = 0.0f32;
    for size in [settings::Size::Small, settings::Size::Normal, settings::Size::Large] {
        let hub = World::new(false).with(|w| {
            w.made.change(&mut |s| s.pods.card_size = size);
            if long {
                w.pair(|p| p.name = "Rafał's wonderful AirPods Pro of the third generation".into());
                w.heard(|s| s.mics[0].device = "Studio Microphone with a very long name".into());
            }
        });
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for (look, still) in [(&DAY, false), (&NIGHT, true)] {
                for what in every_note() {
                    let (mut v, _q) = note(&hub, what.clone());
                    worst = worst.max(fits(&mut v, look, scale, still, &format!("{what:?} {size:?} {scale} long {long}")));
                }
                for about in [About::Case(PAIR), About::Out(PAIR), About::New("AirPods Pro 3".into())] {
                    for failed in [None, Some("The PC and the headphones don't recognise each other any more. Remove them in Windows' Bluetooth settings and pair them again.".to_string())] {
                        let mail = Rc::new(RefCell::new(Mail { failed, ..Default::default() }));
                        let mut v = Big::new(hub.clone(), about.clone(), mail);
                        fits(&mut v, look, scale, still, &format!("{about:?} {size:?} {scale} long {long}"));
                    }
                }
            }
        }
    }
    assert!(worst < 300.0, "a note is {worst} units high");
}
/// Returns how high it is.
fn fits(v: &mut dyn kit::View, look: &'static kit::Look, scale: f32, still: bool, what: &str) -> f32 {
    super::CUT.take();
    let mut f = Film::new(v, look, scale);
    f.still = still;
    let i = f.next(0.0, Input::None);
    f.next(0.4, Input::None);
    assert!(i.px.iter().all(|p| p >> 24 == 255), "{what}: a hole in the picture");
    let cut = super::CUT.take();
    assert!(cut.is_empty(), "{what}: cut off: {cut:?}");
    let all: Vec<_> = f.mem.nodes.iter().filter(|n| n.role != Role::Alert && !n.mouse).collect();
    for (i, a) in all.iter().enumerate() {
        let r = a.rect;
        assert!(r.x >= -0.5 && r.y >= -0.5 && r.right() <= f.size.0 + 0.5 && r.bottom() <= f.size.1 + 0.5, "{what}: {} leaves the window: {r:?} in {:?}", a.id, f.size);
        for b in &all[i + 1..] {
            let c = r.cut(b.rect);
            assert!(c.w <= 1.0 || c.h <= 1.0, "{what}: {} and {} overlap by {c:?}", a.id, b.id);
        }
    }
    f.size.1
}
