//! The whole chain with made-up time: messages in, events and view out.
use super::*;
use crate::advert::tests::bytes;
use base::pods::{Doing, Ears, Part};
use std::sync::Mutex;

const OURS: u64 = 0x0011_2233_4455;
const PRO3: u16 = 0x2027;
const fn s(n: u64) -> Time {
    Duration::from_secs(n)
}

struct Desk {
    w: Work,
    now: Time,
    told: Arc<Mutex<Vec<PodsEvent>>>,
}
impl Desk {
    fn new() -> Desk {
        Desk::with(Settings::default(), Files::default())
    }
    fn with(settings: Settings, files: Files) -> Desk {
        let told: Arc<Mutex<Vec<PodsEvent>>> = Default::default();
        let t = told.clone();
        let tell: Tell = Arc::new(move |e| {
            if let Event::Pods(e) = e {
                t.lock().unwrap().push(e);
            }
        });
        let mut d = Desk { w: Work::new(Arc::new(settings), tell, files), now: s(1_800_000_000), told };
        d.linked(false);
        // Past the first seconds, in which an open case isn't "just opened".
        d.wait(10.0);
        d
    }
    fn linked(&mut self, connected: bool) {
        self.w.headsets(self.now, &[Headset { address: OURS, name: "My AirPods".into(), vendor: APPLE, product: PRO3, connected, ..Default::default() }]);
    }
    /// Connected here for a while already.
    fn settled(&mut self) {
        self.linked(true);
        self.wait(SETTLED.as_secs_f32());
    }
    /// From the place byte on, as in `2B 88 8F 10 05`.
    fn hear(&mut self, sender: u64, signal: i16, what: &str) {
        self.hear_model(sender, signal, PRO3, what);
    }
    fn hear_model(&mut self, sender: u64, signal: i16, model: u16, what: &str) {
        let p: Vec<&str> = what.split(' ').collect();
        let mut b = bytes(&format!("07 19 01 {:02X} {:02X} {} {} {} {} 00 {}", model & 0xFF, model >> 8, p[0], p[1], p[2], p[3], p[4]));
        b.resize(27, 0xEE);
        self.w.advert(self.now, sender, signal, &b);
        self.w.tick(self.now);
    }
    /// Says it `n` times, once a second.
    fn say(&mut self, n: u32, sender: u64, what: &str) {
        for _ in 0..n {
            self.now += s(1);
            self.hear(sender, -55, what);
        }
    }
    /// Time passes, and the part wakes up only when it asked for it.
    fn wait(&mut self, seconds: f32) {
        let end = self.now + Duration::from_secs_f32(seconds);
        loop {
            match self.w.tick(self.now) {
                Some(d) if self.now + d < end => self.now += d,
                _ => break,
            }
        }
        self.now = end;
        self.w.tick(self.now);
    }
    fn events(&mut self) -> Vec<PodsEvent> {
        std::mem::take(&mut self.told.lock().unwrap())
    }
    fn view(&mut self) -> PairView {
        self.w.view(self.now).pairs.remove(0)
    }
    fn levels(&mut self) -> [Option<u8>; 3] {
        let v = self.view();
        [v.left, v.right, v.case].map(|b| b.map(|b| b.percent))
    }
}
use PodsEvent::*;
fn ears(left: bool, right: bool) -> Ears {
    Ears { left: Some(left), right: Some(right) }
}

#[test]
fn a_normal_day() {
    let mut d = Desk::new();
    // The case is opened, both buds talk.
    for _ in 0..3 {
        d.say(1, 1, "55 78 B6 31 00");
        d.say(1, 2, "35 87 B6 31 00");
    }
    assert_eq!(d.events(), [CaseOpened(OURS)]);
    let v = d.view();
    assert_eq!((v.sure, v.doing, v.in_case, v.lid_open), (Sure::Likely, Doing::Free, true, Some(true)));
    assert_eq!(d.levels(), [Some(70), Some(80), Some(60)]);
    assert!(v.left.unwrap().charging && v.right.unwrap().charging && !v.case.unwrap().charging);
    // Out, into the ears, music from the phone. New addresses don't matter.
    d.say(3, 2, "21 87 8F 11 04");
    assert_eq!(d.events(), [TakenOut(OURS)]);
    d.say(4, 2, "2B 87 8F 11 05");
    assert_eq!(d.events(), [PodsEvent::Ears { address: OURS, before: ears(false, false), now: ears(true, true) }]);
    let v = d.view();
    assert_eq!((v.doing, v.ears, v.in_case, v.lid_open), (Doing::Playing, ears(true, true), false, None));
    // The case isn't on air any more. Its level stays, with the time.
    assert_eq!(d.levels(), [Some(70), Some(80), Some(60)]);
    d.wait(1.0);
    d.say(10, 3, "2B 87 8F 11 05");
    assert_eq!((d.view().sure, d.events()), (Sure::Likely, vec![]));
    // Back into the case, lid shut.
    d.say(3, 3, "35 87 B6 31 04");
    d.events();
    d.say(1, 3, "35 87 B6 39 04");
    d.wait(1.5);
    assert_eq!((d.events(), d.view().lid_open), (vec![CaseClosed(OURS)], Some(false)));
    // Hours later nothing has happened.
    d.wait(3.0 * 3600.0);
    let v = d.view();
    assert_eq!((d.events(), v.lid_open, v.ears, v.doing, v.sure), (vec![], None, Ears::default(), Doing::Unknown, Sure::No));
    assert_eq!(d.levels(), [Some(70), Some(80), Some(60)]);
}

#[test]
fn the_card_comes_once_per_opening() {
    let mut d = Desk::new();
    d.say(5, 1, "55 88 B6 31 04");
    assert_eq!(d.events(), [CaseOpened(OURS)]);
    // It stays open for minutes, the buds disagree for a moment, and nobody is heard for a while.
    for _ in 0..30 {
        d.say(1, 2, "35 88 B6 39 04");
        d.say(1, 1, "55 88 B6 31 04");
    }
    d.wait(8.0);
    d.say(5, 1, "55 88 B6 31 04");
    assert_eq!(d.events(), []);
    // Longer silence, as under full load. The app is told that it's over, but the same opening doesn't open the card again.
    d.wait(30.0);
    assert_eq!(d.events(), [CaseClosed(OURS)]);
    d.say(5, 1, "55 88 B6 31 04");
    assert_eq!(d.events(), []);
    // Shut and opened again: a new one.
    d.say(2, 1, "55 88 B6 39 04");
    d.say(3, 1, "55 88 B6 32 04");
    assert_eq!(d.events(), [CaseClosed(OURS), CaseOpened(OURS)]);
}

#[test]
fn opened_and_closed_quickly() {
    let mut d = Desk::new();
    let half = |d: &mut Desk, what: &str| {
        for _ in 0..2 {
            d.now += Duration::from_millis(400);
            d.hear(1, -50, what);
        }
    };
    let mut opened = vec![];
    for i in 1..=6 {
        half(&mut d, &format!("55 88 B6 {:02X} 00", 0x30 | i));
        half(&mut d, &format!("55 88 B6 {:02X} 00", 0x38 | i));
        d.wait(0.5);
        opened.extend(d.events().into_iter().filter(|e| *e == CaseOpened(OURS)).map(|_| d.now));
    }
    assert!((1..=3).contains(&opened.len()), "{opened:?}");
    assert!(opened.windows(2).all(|w| w[1] - w[0] >= s(4)));
    // Left open in the end: the card comes, a bit later.
    half(&mut d, "55 88 B6 37 00");
    half(&mut d, "55 88 B6 37 00");
    d.wait(1.0);
    half(&mut d, "55 88 B6 37 00");
    d.wait(5.0);
    let e = d.events();
    assert!(e.contains(&CaseOpened(OURS)), "{e:?} {opened:?} {:?}", d.view());
}

#[test]
fn putting_them_back_is_no_opening() {
    let mut d = Desk::new();
    d.say(4, 1, "55 88 B6 31 04");
    d.say(4, 1, "21 88 8F 11 04");
    assert_eq!(d.events(), [CaseOpened(OURS), TakenOut(OURS)]);
    // An hour of music, then back into the case that stood open all the time. The counter has moved.
    for _ in 0..60 {
        d.say(1, 1, "2B 88 8F 11 05");
        d.wait(59.0);
    }
    d.events();
    d.say(3, 1, "73 77 96 32 05");
    d.say(6, 1, "55 77 B6 33 04");
    let e = d.events();
    assert!(!e.contains(&CaseOpened(OURS)), "{e:?}");
    // Shut, and the messages about it got lost. The next opening is one.
    d.wait(600.0);
    d.events();
    d.say(3, 1, "55 88 B6 34 04");
    assert_eq!(d.events(), [CaseOpened(OURS)]);
}

#[test]
fn put_away_elsewhere_and_opened_here() {
    let mut d = Desk::new();
    d.linked(true);
    d.say(30, 1, "2B 88 8F 10 05");
    d.linked(false);
    // Went out with them, shut them in the case somewhere, came back.
    d.wait(4000.0);
    d.events();
    d.say(3, 2, "35 77 B6 33 00");
    assert_eq!(d.events(), [CaseOpened(OURS)]);
}

/// Windows repeats the last message of a sender when it hasn't heard it for a minute, with the strength -127. Here that is "open".
#[test]
fn a_minute_after_shutting_it_nothing_pops_up() {
    let mut d = Desk::new();
    d.say(4, 1, "55 88 B6 31 04");
    d.say(1, 2, "35 88 B6 31 04");
    d.say(3, 1, "55 88 B6 39 04");
    d.wait(60.0);
    d.events();
    for _ in 0..3 {
        d.hear(2, -127, "35 88 B6 31 04");
        d.wait(1.0);
    }
    assert_eq!((d.events(), d.view().lid_open), (vec![], None));
}

#[test]
fn a_bud_in_the_other_hand() {
    let mut d = Desk::new();
    d.linked(true);
    d.say(10, 1, "2B 88 8F 10 05");
    assert_eq!(d.events(), []);
    // Out and back within 200 ms: two messages at most, and nothing happens.
    d.now += s(1);
    d.hear(1, -55, "29 88 8F 10 05");
    d.now += Duration::from_millis(186);
    d.hear(1, -55, "29 88 8F 10 05");
    d.say(5, 1, "2B 88 8F 10 05");
    assert_eq!((d.events(), d.view().ears), (vec![], ears(true, true)));
    // One strange message never counts.
    for _ in 0..10 {
        d.say(1, 1, "20 88 8F 10 05");
        d.say(3, 1, "2B 88 8F 10 05");
    }
    assert_eq!(d.events(), []);
    // Really out: the second message counts while it's only likely ours.
    d.say(1, 1, "29 88 8F 10 05");
    assert_eq!(d.events(), []);
    d.say(1, 1, "29 88 8F 10 05");
    assert_eq!(d.events(), [told((true, true), (false, true))]);
}

/// With the key it's certain whose they are, from the first message on.
fn with_key() -> (Desk, impl Fn(u16) -> u64) {
    let key = "ec0234a357c8ad05341010a60a397d9b";
    let mut d = Desk::new();
    let mut st = Settings::default();
    st.pairs.insert(address_key(OURS), base::settings::Pair { identity_key: Some(key.into()), ..Default::default() });
    d.w.settings(d.now, Arc::new(st));
    let k = Keys::new(Some(key), None);
    (d, move |n| k.an_address(n))
}
fn told(before: (bool, bool), now: (bool, bool)) -> PodsEvent {
    PodsEvent::Ears { address: OURS, before: ears(before.0, before.1), now: ears(now.0, now.1) }
}

/// Somebody waits for the music to stop.
#[test]
fn one_message_is_enough_for_out() {
    let (mut d, address) = with_key();
    let (a, b) = (address(1), address(2));
    let (both, out, back) = ("2B 88 8F 10 05", told((true, true), (true, false)), told((true, false), (true, true)));
    let ms = Duration::from_millis;
    d.say(5, a, both);
    assert_eq!(d.view().sure, Sure::Certain);
    // Really out, and in again. Music that starts by mistake would be worse, so "in" needs two.
    d.say(1, a, "23 88 8F 10 05");
    assert_eq!(d.events(), [out.clone()]);
    d.say(4, a, "23 88 8F 10 05");
    d.say(1, a, both);
    assert_eq!(d.events(), []);
    d.say(1, a, both);
    assert_eq!(d.events(), [back.clone()]);
    // A touch: the very next message takes it back.
    d.say(1, a, "23 88 8F 10 05");
    d.now += ms(1300);
    d.hear(a, -55, both);
    assert_eq!(d.events(), [out.clone(), back.clone()]);
    // The phone stops its music in the same moment, and the message says that, too.
    d.say(3, a, both);
    d.say(1, a, "23 88 8F 10 04");
    assert_eq!(d.events(), [out.clone()]);
    d.say(2, a, both);
    d.events();
    // Too late for a second thought: "in" needs two messages again.
    d.say(3, a, both);
    d.say(1, a, "23 88 8F 10 05");
    d.now += ms(1600);
    d.hear(a, -55, both);
    assert_eq!(d.events(), [out.clone()]);
    d.say(1, a, both);
    assert_eq!(d.events(), [back.clone()]);
    // Something else is new as well: the battery, music that starts, another address. Then a second message has to say the same.
    for (sender, what) in [(a, "23 78 8F 10 05"), (a, "23 88 8F 10 09"), (b, "23 88 8F 10 05")] {
        d.say(5, a, both);
        d.events();
        d.say(1, sender, what);
        assert_eq!(d.events(), [], "{what}");
        d.say(1, sender, what);
        assert_eq!(d.events(), [out.clone()], "{what}");
        d.say(3, sender, both);
    }
}

/// As the owner's Pro 3 said it on 30 December: seconds, and the message. The left bud is on air and comes out at 0, is back in at 11, and
/// comes out again at 21. A program keeps a stream open, so they always say "playing", and it never becomes certain whose they are.
#[test]
fn one_message_is_enough_for_the_only_one_that_is_connected_here() {
    let (both, out) = ("2B 88 8F 10 05", "29 88 8F 10 05");
    let real = [(-2.13, both), (0.09, both), (0.46, both), (2.03, out), (3.32, out), (4.10, out), (8.47, out), (11.08, out), (14.67, both), (15.60, both), (18.38, both), (19.87, both), (22.11, out), (23.43, out)];
    let hear = |d: &mut Desk| -> Vec<(f32, bool)> {
        d.say(10, 1, both);
        d.events();
        let begin = d.now + s(3);
        let mut told = vec![];
        for (at, what) in real {
            let at_ = if at < 0.0 { begin - Duration::from_secs_f32(-at) } else { begin + Duration::from_secs_f32(at) };
            d.wait((at_ - d.now).as_secs_f32());
            d.hear(1, -56, what);
            told.extend(d.events().iter().map(|e| if let PodsEvent::Ears { now, .. } = e { (at, now.left == Some(true)) } else { panic!("{e:?}") }));
        }
        assert_eq!(d.view().sure, Sure::Likely);
        told
    };
    let mut d = Desk::new();
    d.settled();
    // "In" still needs two, because music that starts by mistake would be worse.
    assert_eq!(hear(&mut d), [(2.03, false), (15.60, true), (22.11, false)]);
    // Somebody else has this model, too, even far away: then it has to be said twice, as before.
    let mut d = Desk::new();
    d.settled();
    for _ in 0..40 {
        d.say(1, 1, both);
        d.hear(9, -88, "2B 33 8F 10 05");
    }
    assert_eq!(hear(&mut d), [(3.32, false), (15.60, true), (23.43, false)]);
}

#[test]
fn sure_is_quicker() {
    let (mut d, _) = with_key();
    // The address of the example in the Bluetooth specification.
    d.say(1, 0x7081_940D_FBAA, "2B 88 8F 10 05");
    assert_eq!(d.view().sure, Sure::Certain);
    d.say(5, 0x7081_940D_FBAA, "2B 88 8F 10 05");
    d.say(2, 0x7081_940D_FBAA, "23 88 8F 10 05");
    assert_eq!(d.events(), [told((true, true), (true, false))]);
    // A stranger next to it, with everything: opened case, flat battery, buds in and out. Nothing.
    for what in ["55 11 91 31 04", "35 11 91 31 04", "2B 11 8F 11 05", "20 11 8F 11 05"] {
        for _ in 0..5 {
            d.say(1, 0x7081_940D_FBAA, "23 88 8F 10 05");
            d.say(1, 0x4999_1111_2222, what);
        }
    }
    assert_eq!((d.events(), d.levels(), d.view().sure), (vec![], [Some(80), Some(80), None], Sure::Certain));
}

/// The most common complaint about programs like this one.
#[test]
fn strangers_change_nothing() {
    let mut d = Desk::new();
    d.linked(true);
    d.say(30, 1, "2B 88 8F 10 05");
    d.events();
    for round in 0..5u64 {
        for what in ["55 11 91 31 04", "55 11 91 39 04", "2B 11 8F 11 05", "20 11 8F 11 04", "2B 11 8F 11 05"] {
            for _ in 0..4 {
                d.say(1, 1, "2B 88 8F 10 05");
                d.say(1, 900 + round, what);
            }
        }
        d.say(20, 1, "2B 88 8F 10 05");
        d.wait(100.0);
    }
    assert_eq!((d.events(), d.levels()), (vec![], [Some(80), Some(80), None]));
}

#[test]
fn several_say_so_and_do_nothing() {
    let mut d = Desk::new();
    d.linked(true);
    // Two of the same model from the first second on.
    for _ in 0..10 {
        d.say(1, 1, "2B 88 8F 10 05");
        d.say(1, 2, "2B 33 8F 10 05");
    }
    let v = d.view();
    assert_eq!((v.sure, d.w.view(d.now).nearby), (Sure::Several, 2));
    assert_eq!((d.levels(), v.ears), ([None; 3], Ears::default()), "the guess of the first second is forgotten");
    for _ in 0..10 {
        d.say(1, 1, "20 88 8F 10 04");
        d.say(1, 2, "20 33 8F 10 04");
    }
    assert_eq!(d.events(), []);
    // Our own playing tells which one it is.
    for playing in [true, false, true] {
        d.w.we_play(d.now, OURS, playing);
        for _ in 0..10 {
            d.say(1, 1, if playing { "2B 88 8F 10 05" } else { "2B 88 8F 10 04" });
            d.say(1, 2, "2B 33 8F 10 04");
        }
    }
    assert_eq!((d.view().sure, d.levels()), (Sure::Certain, [Some(80), Some(80), None]));
}

#[test]
fn low_battery_once_per_charge() {
    // Just connected and already low: it takes a minute until we are sure enough to say so, and then it's said once.
    let mut d = Desk::new();
    d.linked(true);
    d.say(55, 1, "2B 22 8F 10 05");
    assert_eq!(d.events(), []);
    d.say(60, 1, "2B 22 8F 10 05");
    assert_eq!(d.events(), [BatteryLow { address: OURS, parts: vec![(Part::Left, 20), (Part::Right, 20)] }]);

    let mut d = Desk::new();
    d.settled();
    d.say(5, 1, "2B 33 8F 10 05");
    assert_eq!(d.events(), []);
    d.say(1, 1, "2B 32 8F 10 05");
    assert_eq!(d.events(), [], "one message is not enough");
    d.say(3, 1, "2B 32 8F 10 05");
    assert_eq!(d.events(), [BatteryLow { address: OURS, parts: vec![(Part::Left, 20)] }]);
    // Up and down at the edge, the other bud, an hour of music.
    for _ in 0..20 {
        d.say(1, 1, "2B 33 8F 10 05");
        d.say(1, 1, "2B 32 8F 10 05");
    }
    d.say(5, 1, "2B 22 8F 10 05");
    assert_eq!((d.events(), d.levels()), (vec![], [Some(20), Some(20), None]));
    // A short charge isn't enough to be warned again, a real one is.
    d.say(5, 1, "35 33 B6 31 04");
    d.say(5, 1, "2B 22 8F 10 05");
    assert!(!d.events().iter().any(|e| matches!(e, BatteryLow { .. })));
    d.say(5, 1, "35 88 B6 31 04");
    d.say(5, 1, "2B 88 8F 10 05");
    d.events();
    d.say(4, 1, "2B 18 8F 10 05");
    assert_eq!(d.events(), [BatteryLow { address: OURS, parts: vec![(Part::Right, 10)] }]);
    // The case is another story, and it's named.
    d.say(4, 1, "35 88 B1 31 04");
    assert!(d.events().contains(&BatteryLow { address: OURS, parts: vec![(Part::Case, 10)] }));
}

#[test]
fn one_pair_can_have_its_own_warning() {
    let mut set = Settings::default();
    set.pairs.insert(address_key(OURS), base::settings::Pair { low: Some(50), ..Default::default() });
    let mut d = Desk::with(set, Files::default());
    d.settled();
    d.say(5, 1, "2B 66 8F 10 05");
    assert_eq!(d.events(), []);
    d.say(5, 1, "2B 65 8F 10 05");
    assert_eq!(d.events(), [BatteryLow { address: OURS, parts: vec![(Part::Left, 50)] }]);
}

#[test]
fn no_warning_for_a_pair_that_is_only_likely_and_elsewhere() {
    let mut d = Desk::new();
    d.say(20, 1, "2B 11 8F 10 05");
    assert_eq!((d.view().sure, d.events()), (Sure::Likely, vec![]));
}

#[test]
fn a_restart_with_the_case_shut() {
    let dir = std::env::temp_dir().join(format!("pods-restart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = Files { seen: Some(dir.join("seen.json")), history: Some(dir.join("battery.csv")) };
    let mut st = Settings::default();
    st.pods.history = true;
    let mut d = Desk::with(st.clone(), files.clone());
    d.linked(true);
    d.say(5, 1, "55 28 B7 31 04");
    d.say(4, 1, "55 28 B7 39 04");
    let then = d.view().case.unwrap().at;
    d.wait(20.0);
    d.w.save();

    // Two hours later, the app starts, and nothing is on air.
    let mut e = Desk::with(st, files.clone());
    e.now = d.now + s(7200);
    e.linked(false);
    e.wait(3600.0);
    let v = e.view();
    assert_eq!((e.levels(), v.sure, v.lid_open, e.events()), ([Some(20), Some(80), Some(70)], Sure::No, None, vec![]));
    assert_eq!((v.case.unwrap().at, v.in_case), (then, true), "with the time when it was really heard");
    // Opened: the card, once, with today's values.
    e.say(5, 77, "55 88 B6 32 00");
    assert_eq!((e.events(), e.levels()), (vec![CaseOpened(OURS)], [Some(80), Some(80), Some(60)]));
    // The history has one line per change, written when it's clear that it was ours.
    e.wait(20.0);
    let h = std::fs::read_to_string(files.history.unwrap()).unwrap();
    assert_eq!(h.lines().map(|l| l.split(';').skip(1).collect::<Vec<_>>().join(";")).collect::<Vec<_>>(), ["001122334455;20;80;70;", "001122334455;80;80;60;"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn warned_before_the_restart_is_enough() {
    let dir = std::env::temp_dir().join(format!("pods-warned-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = Files { seen: Some(dir.join("seen.json")), history: None };
    let mut d = Desk::with(Settings::default(), files.clone());
    d.settled();
    d.say(5, 1, "2B 11 8F 10 05");
    assert_eq!(d.events().len(), 1);
    d.w.save();
    let mut e = Desk::with(Settings::default(), files);
    e.now = d.now + s(60);
    e.settled();
    e.say(10, 2, "2B 11 8F 10 05");
    assert_eq!((e.view().sure, e.events()), (Sure::Likely, vec![]));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_rest_of_the_warnings_are_off_until_wanted() {
    for on in [false, true] {
        let mut st = Settings::default();
        (st.pods.full, st.pods.uneven) = (on, on);
        let mut d = Desk::with(st, Files::default());
        d.settled();
        d.say(5, 1, "35 97 B6 31 04");
        d.say(5, 1, "35 AA B6 31 04");
        assert_eq!(d.events().contains(&BatteryFull(OURS)), on);
        // The right one isn't seated: the left one charges, the right one doesn't.
        d.say(10, 1, "35 48 96 31 04");
        assert_eq!(d.events().contains(&Uneven { address: OURS, part: Part::Right }), on);
        d.say(60, 1, "35 48 96 31 04");
        assert_eq!(d.events(), [], "once is enough");
    }
}

#[test]
fn after_a_break_nothing_is_made_up() {
    let mut d = Desk::new();
    d.linked(true);
    d.say(10, 1, "2B 88 8F 10 05");
    // Out of reach for a minute. Meanwhile both came out.
    d.wait(60.0);
    d.say(5, 1, "20 88 8F 10 04");
    assert_eq!((d.events(), d.view().ears), (vec![], ears(false, false)));
}

#[test]
fn the_person_leaves_a_pair_alone_or_names_it() {
    let mut d = Desk::new();
    assert_eq!(d.view().name, "My AirPods");
    let mut st = Settings::default();
    st.pairs.insert(address_key(OURS), base::settings::Pair { name: Some("Bed".into()), colour: Some(3), ..Default::default() });
    d.w.settings(d.now, Arc::new(st.clone()));
    let v = d.view();
    assert_eq!((v.name.as_str(), v.model.as_str(), v.colour), ("Bed", "AirPods Pro 3", Some(3)));
    st.pairs.get_mut(&address_key(OURS)).unwrap().ignore = true;
    d.w.settings(d.now, Arc::new(st));
    d.linked(true);
    d.say(10, 1, "55 11 B1 31 04");
    assert_eq!((d.w.view(d.now).pairs.len(), d.events()), (0, vec![]));
}

#[test]
fn a_new_pair_only_when_its_light_flashes() {
    let flash = bytes("07 19 00 19 20 70 11 22 33 44 56 20 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
    let mut st = Settings::default();
    let mut d = Desk::with(st.clone(), Files::default());
    for _ in 0..10 {
        d.now += s(1);
        d.w.advert(d.now, 5, -40, &flash);
    }
    assert_eq!(d.events(), [], "off at first");
    st.pods.new_pair_card = true;
    d.w.settings(d.now, Arc::new(st));
    // A stranger's opened case, close by, is no reason.
    for _ in 0..10 {
        d.now += s(1);
        d.hear_model(6, -40, 0x2019, "55 88 B6 31 04");
    }
    assert_eq!(d.events(), []);
    for _ in 0..10 {
        d.now += s(1);
        d.w.advert(d.now, 5, -40, &flash);
    }
    assert_eq!(d.events(), [NewPair("AirPods 4".into())]);
    d.wait(7200.0);
    d.w.advert(d.now, 5, -40, &flash);
    d.now += s(1);
    d.w.advert(d.now, 5, -40, &flash);
    assert_eq!(d.events(), [], "once a day");
    // Our own ones, being paired with a phone: the address is in the message.
    let own = bytes("07 19 00 27 20 00 11 22 33 44 55 20 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
    for _ in 0..5 {
        d.now += s(1);
        d.w.advert(d.now, 7, -40, &own);
    }
    assert_eq!(d.events(), []);
}

#[test]
fn over_ear_headphones() {
    let mut d = Desk::new();
    d.w.headsets(d.now, &[Headset { address: OURS, vendor: APPLE, product: 0x202D, connected: true, ..Default::default() }, Headset { address: 7, vendor: 0x0075, product: 1, ..Default::default() }]);
    for _ in 0..5 {
        d.now += s(1);
        d.hear_model(1, -50, 0x202D, "2B F6 8F 03 05");
    }
    let v = d.view();
    assert_eq!((v.name.as_str(), v.whole.map(|b| b.percent), v.left, v.right, v.case, v.lowest()), ("AirPods Max 2", Some(60), None, None, None, Some(60)));
    d.events();
    for _ in 0..4 {
        d.now += s(1);
        d.hear_model(1, -50, 0x202D, "21 F6 8F 03 04");
    }
    assert_eq!(d.events(), [PodsEvent::Ears { address: OURS, before: ears(true, true), now: ears(false, false) }]);
    assert_eq!(d.w.view(d.now).pairs.len(), 1, "other makers' headphones send no adverts");
}

/// The case of a Pro 3 talks by itself, also when it's shut. Sealed with OpenSSL and a made-up key.
#[test]
fn the_case_talks_and_the_key_fits() {
    let mut d = Desk::new();
    let case = |sealed: &str| [vec![0x07, 0x11, 0x06], bytes(sealed)].concat();
    let shut = case("3f 67 ba 83 df e4 33 3f 45 d2 b7 8b a9 65 e6 ee");
    let open = case("38 81 e8 88 e2 9a aa 08 18 bd f5 b0 82 28 43 2e");
    d.w.advert(d.now, 7, -50, &shut);
    assert_eq!((d.levels(), d.view().sure), ([None; 3], Sure::No), "without the key nobody can say whose it is");
    let mut st = Settings::default();
    st.pairs.insert(address_key(OURS), base::settings::Pair { battery_key: Some("0f1e2d3c4b5a69788796a5b4c3d2e1f0".into()), ..Default::default() });
    d.w.settings(d.now, Arc::new(st));
    for _ in 0..3 {
        d.now += s(1);
        d.w.advert(d.now, 7, -50, &shut);
    }
    let v = d.view();
    assert_eq!((d.levels(), v.sure, v.case.unwrap().exact), ([Some(94), Some(93), Some(61)], Sure::Certain, true));
    assert_eq!((d.events(), v.lid_open), (vec![], Some(false)));
    for _ in 0..3 {
        d.now += s(1);
        d.w.advert(d.now, 7, -50, &open);
    }
    assert_eq!(d.events(), [CaseOpened(OURS)]);
}

#[test]
fn it_sleeps_when_nobody_is_there() {
    let mut d = Desk::new();
    assert_eq!(d.w.tick(d.now), None);
    d.say(20, 1, "2B 88 8F 10 05");
    d.w.advert(d.now, 2, -70, &[0xFF; 3]);
    assert!(d.w.tick(d.now).is_some());
    d.wait(1000.0);
    assert_eq!(d.w.tick(d.now), None);
}

/// Many messages, arriving late and at once, as under full load.
#[test]
fn late_messages_count_from_when_they_were_sent() {
    let mut d = Desk::new();
    d.linked(true);
    d.say(10, 1, "2B 88 8F 10 05");
    let sent = d.now;
    d.wait(11.0);
    let arrived = d.now;
    for i in 1..=6u64 {
        d.now = sent + s(i);
        d.hear(1, -55, "29 88 8F 10 05");
    }
    d.now = arrived;
    d.w.tick(d.now);
    assert_eq!(d.events(), [PodsEvent::Ears { address: OURS, before: ears(true, true), now: ears(false, true) }]);
}

/// Pieces of a real night with real AirPods, see the comments in the file. Gives what was told about ears, with the second in the
/// file, and everything else that was told.
#[allow(clippy::type_complexity)]
fn a_real_night(mut d: Desk, sender: impl Fn(u16) -> u64) -> (Vec<(f64, Option<bool>, Option<bool>)>, Vec<PodsEvent>) {
    // They were close to the PC at first.
    d.say(4, sender(b'A' as u16), "2B 11 8F 10 09");
    let (begin, mut told, mut rest) = (d.now, vec![], vec![]);
    let mut keep = |at: f64, d: &mut Desk| {
        for e in d.events() {
            match e {
                PodsEvent::Ears { now, .. } => told.push((at, now.left, now.right)),
                e => rest.push(e),
            }
        }
    };
    for l in include_str!("recorded.txt").lines().filter(|l| !l.starts_with('#')) {
        let p: Vec<&str> = l.splitn(4, ' ').collect();
        let at: f64 = p[0].parse().unwrap();
        d.wait((begin + Duration::from_secs_f64(at)).saturating_sub(d.now).as_secs_f32());
        d.hear(sender(p[1].as_bytes()[0] as u16), p[2].parse().unwrap(), &p[3].replace(" 00 0", " 0"));
        keep(at, &mut d);
        assert!(d.view().sure >= Sure::Likely, "{l}");
    }
    d.wait(30.0);
    keep(0.0, &mut d);
    let v = d.view();
    assert_eq!((d.levels(), v.in_case, v.left.unwrap().charging), ([Some(0), Some(0), Some(10)], true, true));
    (told, rest)
}

#[test]
fn a_real_night_likely() {
    let (yes, no) = (Some(true), Some(false));
    let (told, rest) = a_real_night(Desk::new(), |n| n as u64);
    assert_eq!(
        told,
        [
            (107.13, yes, no),
            (112.23, yes, yes),
            // The left one is flat.
            (157.31, None, yes),
            (181.57, None, no),
            (189.40, None, yes),
            (203.72, None, no),
            (206.70, None, yes),
            (212.50, None, no),
            (230.34, no, no),
        ]
    );
    assert_eq!(rest, [CaseClosed(OURS)]);
}

#[test]
fn a_real_night_certain() {
    let (yes, no) = (Some(true), Some(false));
    let (d, address) = with_key();
    let (told, rest) = a_real_night(d, address);
    assert_eq!(
        told,
        [
            // Told with the first message, 1 to 4 s sooner than above.
            (106.08, yes, no),
            (112.23, yes, yes),
            // Only one message said "out". Taken back with the next one.
            (127.98, yes, no),
            (129.36, yes, yes),
            (157.31, None, yes),
            (177.16, None, no),
            (189.40, None, yes),
            (201.48, None, no),
            (206.70, None, yes),
            (211.56, None, no),
            (230.34, no, no),
        ]
    );
    assert!(matches!(&rest[..], [PodsEvent::BatteryLow { .. }, PodsEvent::BatteryLow { .. }, CaseClosed(OURS)]), "{rest:?}");
}

/// Both play, and which one is ours turns out in the middle of it. That the right one is in the ears is no news then.
#[test]
fn finding_the_right_one_is_no_event() {
    let mut d = Desk::new();
    let (quiet, music, out) = ("2B 88 8F 10 04", "2B 88 8F 10 05", "20 87 8F 10 08");
    // A stranger's pair lies on the table and is taken for ours, until ours comes along and follows what this PC does.
    d.say(20, 1, out);
    assert_eq!(d.view().sure, Sure::Likely);
    d.linked(true);
    for playing in [true, false, true, false] {
        // They are quicker than the app, so its word is the proof, and the next message after it is a stranger's.
        d.say(2, 2, if playing { music } else { quiet });
        d.w.we_play(d.now, OURS, playing);
        for _ in 0..5 {
            d.say(1, 1, out);
            d.say(1, 2, if playing { music } else { quiet });
        }
    }
    assert_eq!((d.view().sure, d.view().ears, d.events()), (Sure::Certain, ears(true, true), vec![]));
}
