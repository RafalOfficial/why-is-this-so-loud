//! Whole days among people who all have the same model in the same colour. Everybody follows a plan made by dice, the messages are made
//! as the real ones are, and at the end every card, every ear and every battery is compared with what really happened.
use super::*;
use base::pods::Ears;
use std::sync::Mutex;

const OURS: u64 = 0x0011_2233_4455;
const PRO3: u16 = 0x2027;
/// The world moves in steps of 0.2 s.
const STEP: Time = Duration::from_millis(200);

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn chance(&mut self, p: f32) -> bool {
        self.next() < p
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Shut,
    /// Lid open, both inside.
    Open,
    /// Lid just shut, still talking.
    Shutting,
    Worn,
    /// One bud out of the ear for a moment.
    OneOut,
    Desk,
}

struct Person {
    place: Place,
    until: Time,
    address: [u64; 2],
    new_address: Time,
    level: [f32; 2],
    case: f32,
    leads_left: bool,
    count: u8,
    links: u8,
    playing: bool,
    toggle: Time,
    /// Mean strength here. Far away = not heard at all.
    near: f32,
    here: bool,
    /// Address, last message, when. For Windows' repetition after a minute.
    old: Vec<(u64, Vec<u8>, Time)>,
    opened: Option<Time>,
    ears_changed: Option<Time>,
}

impl Person {
    fn new(d: &mut Dice, now: Time, near: f32) -> Person {
        Person {
            place: Place::Shut,
            until: now + Duration::from_secs_f32(d.between(10.0, 3000.0)),
            address: [Self::address(d), Self::address(d)],
            new_address: now,
            level: [d.between(40.0, 100.0), d.between(40.0, 100.0)],
            case: d.between(20.0, 100.0),
            leads_left: d.chance(0.5),
            count: 0,
            links: 0,
            playing: false,
            toggle: now,
            near,
            here: true,
            old: vec![],
            opened: None,
            ears_changed: None,
        }
    }
    fn address(d: &mut Dice) -> u64 {
        0x4000_0000_0000 | ((d.next() * 1e6) as u64) << 24 | (d.next() * 16e6) as u64
    }
    fn ears(&self) -> [bool; 2] {
        match self.place {
            Place::Worn => [true, true],
            Place::OneOut => [!self.leads_left, self.leads_left],
            _ => [false, false],
        }
    }
    /// What a bud says, if it is on air.
    fn says(&self, left: bool) -> Option<Vec<u8>> {
        let leads = left == self.leads_left;
        let inside = matches!(self.place, Place::Open | Place::Shutting);
        if self.place == Place::Shut || (!leads && !inside) {
            return None;
        }
        let e = self.ears();
        let (lead, second) = if self.leads_left { (e[0], e[1]) } else { (e[1], e[0]) };
        let place = 1 | (lead as u8) << 1 | (inside as u8) << 2 | (second as u8) << 3 | (inside as u8) << 4 | (left as u8) << 5 | (!leads as u8) << 6;
        let half = |i: usize| (self.level[i] / 10.0) as u8;
        let (me, other) = (half(!left as usize), half(left as usize));
        let case = if inside { 0x30 | (self.case / 10.0) as u8 } else { 0x0F } | 0x80;
        let lid = if inside { 0x30 } else { 0x10 } | (self.place == Place::Shutting) as u8 * 8 | self.count & 7;
        let state = if self.links == 0 { 0 } else { self.links * 4 + self.playing as u8 };
        let mut b = vec![0x07, 0x19, 0x01, 0x27, 0x20, place, other << 4 | me, case, lid, 0, state];
        b.resize(27, 0xEE);
        Some(b)
    }
    /// The plan of the day.
    fn live(&mut self, d: &mut Dice, now: Time, opens_a_lot: bool) {
        let hours = STEP.as_secs_f32() / 3600.0;
        for l in &mut self.level {
            *l = (*l + match self.place {
                Place::Shut | Place::Open | Place::Shutting => 100.0 * hours,
                _ => -14.0 * hours,
            })
            .clamp(1.0, 100.0);
        }
        self.case = (self.case + if self.place == Place::Shut { 3.0 * hours } else { 0.0 }).clamp(5.0, 100.0);
        if now >= self.new_address {
            self.address = [Self::address(d), Self::address(d)];
            self.new_address = now + Duration::from_secs_f32(d.between(600.0, 1000.0));
        }
        if now >= self.toggle {
            self.playing = !self.playing && self.links > 0;
            self.toggle = now + Duration::from_secs_f32(d.between(20.0, 900.0));
        }
        if now < self.until {
            return;
        }
        let before = self.ears();
        let (next, seconds) = match self.place {
            Place::Shut => {
                self.count = 1;
                self.address = [Self::address(d), Self::address(d)];
                self.opened = Some(now);
                (Place::Open, d.between(3.0, 15.0))
            }
            Place::Open if d.chance(0.8) => {
                self.links = 1 + d.chance(0.4) as u8;
                self.leads_left = d.chance(0.5);
                (Place::Worn, d.between(60.0, 5000.0))
            }
            Place::Open => (Place::Shutting, d.between(2.0, 6.0)),
            Place::Shutting => {
                (self.links, self.playing) = (0, false);
                (Place::Shut, if opens_a_lot { d.between(30.0, 1500.0) } else { d.between(300.0, 9000.0) })
            }
            Place::Worn if d.chance(0.6) => (Place::OneOut, d.between(3.0, 60.0)),
            Place::Worn if d.chance(0.5) => (Place::Desk, d.between(30.0, 1200.0)),
            Place::Worn => {
                self.count = 2;
                (Place::Open, d.between(2.0, 6.0))
            }
            Place::OneOut | Place::Desk => (Place::Worn, d.between(60.0, 4000.0)),
        };
        (self.place, self.until) = (next, now + Duration::from_secs_f32(seconds));
        if self.ears() != before {
            self.ears_changed = Some(now);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Count {
    /// Our own openings next to the PC, and how many of them got a card within 8 s.
    openings: u32,
    cards: u32,
    false_cards: u32,
    /// Ears of our pair that really changed while it was connected here, and how many were told within 12 s.
    ears: u32,
    ears_told: u32,
    false_ears: u32,
    false_low: u32,
    /// Looks at the view, once in 10 s: ours on air, and recognised; and a battery that isn't ours, shown as ours.
    looks: u32,
    known: u32,
    several: u32,
    wrong: u32,
    /// The same for the part of the day in which something may happen by itself.
    certain: u32,
}

/// `others`: how strong each stranger is here. `at_desk`: ours is used at this PC, otherwise it stays shut in the pocket.
/// Gives two counts: before ours was connected to this PC for the first time, and after that.
fn day(seed: u64, hours: f32, others: &[f32], at_desk: bool, coming_and_going: bool) -> [Count; 2] {
    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut now = Duration::from_secs(1_800_000_000);
    let told: Arc<Mutex<Vec<PodsEvent>>> = Default::default();
    let t = told.clone();
    let tell: Tell = Arc::new(move |e| {
        if let Event::Pods(e) = e {
            t.lock().unwrap().push(e);
        }
    });
    let mut w = Work::new(Arc::new(Settings::default()), tell, Files::default());
    let head = |connected| [Headset { address: OURS, name: "Ours".into(), vendor: APPLE, product: PRO3, connected, ..Default::default() }];
    w.headsets(now, &head(false));
    let mut all: Vec<Person> = std::iter::once(-55.0).chain(others.iter().copied()).map(|n| Person::new(&mut d, now, n)).collect();
    let end = now + Duration::from_secs_f32(hours * 3600.0);
    let (mut connected, mut playing, mut counts, mut next_look, mut known_here) = (false, false, [Count::default(); 2], now, false);
    let mut alarm = now;
    let mut pending_open: Option<Time> = None;
    let mut pending_ears: Option<Time> = None;
    // What Windows and the app tell comes a bit late.
    let mut later: Vec<(Time, u8, bool)> = vec![];
    while now < end {
        now += STEP;
        for (i, p) in all.iter_mut().enumerate() {
            if i == 0 && !at_desk {
                continue;
            }
            p.live(&mut d, now, i > 0 && others.len() > 3);
            if i > 0 && coming_and_going && d.chance(1.0 / 9000.0) {
                p.here = !p.here;
            }
        }
        let c = &mut counts[known_here as usize];
        // Ours belongs to this PC while it's worn.
        let me = &all[0];
        let on = at_desk && matches!(me.place, Place::Worn | Place::OneOut | Place::Desk);
        if on != connected {
            connected = on;
            later.push((now + Duration::from_secs_f32(d.between(0.3, 4.0)), 0, on));
        }
        if (on && me.playing) != playing {
            playing = on && me.playing;
            later.push((now + Duration::from_secs_f32(d.between(0.1, 1.5)), 1, playing));
        }
        // Like the real loop: it looks when something came in, or when its alarm rings.
        let mut awake = now >= alarm;
        later.retain(|(t, what, on)| {
            if now < *t {
                return true;
            }
            awake = true;
            match what {
                0 => {
                    known_here |= *on;
                    w.headsets(now, &head(*on));
                }
                _ => w.we_play(now, OURS, *on),
            }
            false
        });
        for p in all.iter_mut() {
            for left in [true, false] {
                let Some(b) = p.says(left).filter(|_| p.here) else { continue };
                let address = p.address[left as usize];
                let signal = p.near + d.between(-6.0, 6.0);
                // Heard about once in 1.2 s, weak ones less often.
                if d.chance(0.17 * ((signal + 100.0) / 30.0).clamp(0.05, 1.0)) {
                    w.advert(now, address, signal as i16, &b);
                    awake = true;
                    p.old.retain(|o| o.0 != address);
                    p.old.push((address, b, now));
                }
            }
            let gone: Vec<_> = p.old.iter().filter(|o| now - o.2 > Duration::from_secs(60)).cloned().collect();
            p.old.retain(|o| now - o.2 <= Duration::from_secs(60));
            for (a, b, _) in gone {
                w.advert(now, a, -127, &b);
                awake = true;
            }
        }
        if awake {
            alarm = w.tick(now).map_or(end, |d| now + d);
        }

        let me = &all[0];
        if pending_open.is_some_and(|t| now - t > Duration::from_secs(8)) {
            pending_open = None;
            note(now, &format!("NO CARD, ours is {:?} {:.0?}", me.place, me.level), &w, &all);
        }
        if me.opened == Some(now) && at_desk {
            c.openings += 1;
            pending_open = Some(now);
        }
        if me.ears_changed == Some(now) && connected {
            c.ears += 1;
            pending_ears = Some(now);
        }
        for e in std::mem::take(&mut *told.lock().unwrap()) {
            match e {
                PodsEvent::CaseOpened(_) => match pending_open.take() {
                    Some(t) if now - t <= Duration::from_secs(8) => c.cards += 1,
                    // Opened to put them back: no card is needed, but it isn't a stranger's either.
                    _ if me.place == Place::Open => {}
                    _ => {
                        c.false_cards += 1;
                        note(now, &format!("FALSE CARD, ours is {:?} since {:.0} s", me.place, me.opened.map(|t| (now - t).as_secs_f32()).unwrap_or(-1.0)), &w, &all);
                    }
                },
                PodsEvent::Ears { now: e, .. } => {
                    let truth = me.ears();
                    let same = e == (Ears { left: Some(truth[0]), right: Some(truth[1]) });
                    if same && me.ears_changed.is_some_and(|t| now - t <= Duration::from_secs(15)) {
                        c.ears_told += pending_ears.take().is_some() as u32;
                    } else if connected {
                        // Without a connection to this PC nothing is paused.
                        c.false_ears += 1;
                        note(now, &format!("FALSE EARS {e:?}, ours is {:?}, really {truth:?} since {:.1} s", me.place, me.ears_changed.map(|t| (now - t).as_secs_f32()).unwrap_or(-1.0)), &w, &all);
                    }
                }
                PodsEvent::BatteryLow { ref parts, .. } => {
                    let mine = [me.level[0], me.level[1], me.case];
                    if !parts.iter().any(|p| mine.iter().any(|m| (m - p.1 as f32).abs() <= 12.0)) {
                        c.false_low += 1;
                        note(now, &format!("FALSE LOW {parts:?}, ours is {:?} {mine:?}", me.place), &w, &all);
                    }
                }
                _ => {}
            }
        }
        if now >= next_look {
            next_look = now + Duration::from_secs(10);
            let v = &w.view(now).pairs[0];
            let on_air = me.says(me.leads_left).is_some() && me.here && at_desk;
            c.looks += on_air as u32;
            c.known += (on_air && v.sure >= Sure::Likely) as u32;
            c.certain += (on_air && v.sure == Sure::Certain) as u32;
            c.several += (v.sure == Sure::Several) as u32;
            let off = |b: Option<base::pods::Battery>, truth: f32| b.is_some_and(|b| b.at + Duration::from_secs(15) >= UNIX_EPOCH + now && (b.percent as f32 + 5.0 - truth).abs() > 16.0);
            let wrong = off(v.left, me.level[0]) || off(v.right, me.level[1]);
            if wrong && c.wrong % 100 == 0 {
                note(now, &format!("WRONG BATTERY {:?} {:?}, ours is {:?} {:?}", v.left.map(|b| b.percent), v.right.map(|b| b.percent), me.place, me.level), &w, &all);
            }
            c.wrong += wrong as u32;
        }
    }
    counts
}

/// With `TELL=1`: what the world looked like when something went wrong.
fn note(now: Time, what: &str, w: &Work, all: &[Person]) {
    if std::env::var("TELL").is_ok() {
        println!("{:.1} h  {what}", (now.as_secs() - 1_800_000_000) as f32 / 3600.0);
        w.describe(now).iter().for_each(|l| println!("        {l}"));
        for (i, p) in all.iter().enumerate().filter(|(_, p)| p.here && p.says(p.leads_left).is_some()) {
            println!("        person {i}: {:?}, {:.0} dBm, levels {:.0?} case {:.0}, links {} playing {}", p.place, p.near, p.level, p.case, p.links, p.playing);
        }
    }
}

fn days(name: &str, n: u64, hours: f32, others: &[f32], at_desk: bool, moving: bool) -> [Count; 2] {
    let mut sum = [Count::default(); 2];
    for seed in 1..=n {
        for (s, c) in sum.iter_mut().zip(day(seed, hours, others, at_desk, moving)) {
            for (a, b) in [
                (&mut s.openings, c.openings),
                (&mut s.cards, c.cards),
                (&mut s.false_cards, c.false_cards),
                (&mut s.ears, c.ears),
                (&mut s.ears_told, c.ears_told),
                (&mut s.false_ears, c.false_ears),
                (&mut s.false_low, c.false_low),
                (&mut s.looks, c.looks),
                (&mut s.known, c.known),
                (&mut s.several, c.several),
                (&mut s.wrong, c.wrong),
                (&mut s.certain, c.certain),
            ] {
                *a += b;
            }
        }
    }
    for (when, s) in ["before the first connection", "after it"].iter().zip(&sum) {
        println!("{name}, {n} days of {hours} h, {when}: {s:?}");
    }
    sum
}

/// How many days: a few in every test run, more with `DAYS=50`.
fn many(few: u64) -> u64 {
    std::env::var("DAYS").ok().and_then(|d| d.parse().ok()).unwrap_or(few)
}

/// Nothing false may happen, whatever else does.
fn quiet(all: &[Count; 2]) {
    for c in all {
        assert_eq!((c.false_cards, c.false_ears, c.false_low), (0, 0, 0), "{all:?}");
    }
}

#[test]
fn alone_at_home() {
    let all = days("alone", many(2), 8.0, &[], true, false);
    quiet(&all);
    let c = all[1];
    assert_eq!((c.wrong, c.several), (0, 0));
    assert!(c.cards * 100 >= c.openings * 90 && c.ears_told * 100 >= c.ears * 90 && c.known * 100 >= c.looks * 97, "{c:?}");
}

#[test]
fn with_a_partner() {
    quiet(&days("partner", many(2), 8.0, &[-66.0], true, false));
}

#[test]
fn in_the_office() {
    quiet(&days("office", many(1), 8.0, &[-64.0, -70.0, -72.0, -78.0, -80.0, -85.0], true, true));
}

/// A teacher with the same model as the pupils (MP#439), and ours stays in the bag.
#[test]
fn in_the_classroom() {
    quiet(&days("classroom", many(1), 6.0, &[-66.0, -68.0, -70.0, -72.0, -74.0, -76.0, -78.0, -80.0], false, true));
}
