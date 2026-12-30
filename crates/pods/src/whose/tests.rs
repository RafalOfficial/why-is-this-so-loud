use super::*;
use crate::advert::tests::status;
use std::collections::HashMap;

const OURS: u64 = 0xA1;
const SECOND: u64 = 0xA2;
const PRO3: u16 = 0x2027;

/// Made-up time, made-up people.
struct Street {
    c: Crowd,
    now: Time,
    keys: HashMap<(u64, u64), bool>,
}
/// One bud on air: address, signal, and the message from the place byte on: `2B 88 8F 10 05`.
type Talk<'a> = (u64, i16, &'a str);

impl Street {
    fn new() -> Street {
        let mut s = Street { c: Crowd::new(-75), now: s(1_000_000), keys: HashMap::new() };
        s.linked(false);
        s
    }
    fn with(memory: Memory) -> Street {
        let mut s = Street { c: Crowd::new(-75), now: s(1_000_000), keys: HashMap::new() };
        s.c.pairs(s.now, &[(OURS, PRO3, false)], |_| memory);
        s
    }
    fn linked(&mut self, on: bool) {
        self.c.pairs(self.now, &[(OURS, PRO3, on)], |_| Memory::default());
    }
    fn hear(&mut self, (sender, signal, what): Talk) -> Option<u64> {
        let p: Vec<&str> = what.split(' ').collect();
        let a = status(&format!("07 19 01 27 20 {} {} {} {} 00 {}", p[0], p[1], p[2], p[3], p[4]));
        let k = &self.keys;
        self.c.hear(self.now, sender, signal, &a, &|pair, sender| k.get(&(pair, sender)).copied())
    }
    fn wait(&mut self, seconds: f32) {
        let end = self.now + Duration::from_secs_f32(seconds);
        while self.now < end {
            self.now = end.min(self.now + s(2));
            self.c.tick(self.now);
        }
    }
    /// Everybody talks about once a second. Gives, for each of them, how many messages were taken for one of our pairs.
    fn talk(&mut self, seconds: f32, all: &[Talk]) -> Vec<usize> {
        let (mut taken, mut left) = (vec![0; all.len()], (seconds / 1.2).ceil() as u32);
        while left > 0 {
            for (i, t) in all.iter().enumerate() {
                self.now += Duration::from_secs_f32(1.2 / all.len() as f32);
                taken[i] += self.hear(*t).is_some() as usize;
            }
            left -= 1;
        }
        taken
    }
    fn sure(&self) -> Sure {
        self.c.sure(OURS)
    }
}

const WORN: &str = "2B 88 8F 10 05";

#[test]
fn alone_and_close_enough() {
    let mut t = Street::new();
    assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::No, 0));
    assert_eq!(t.hear((1, -58, WORN)), None, "one message can be 10 dB off");
    assert_eq!(t.talk(2.0, &[(1, -58, WORN)]), [2]);
    assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::Likely, 1));
    // Right next to the PC the first message is enough.
    assert_eq!(Street::new().hear((1, -50, WORN)), Some(OURS));
    // Never heard here before: across the table isn't close enough. Connected to this PC it is.
    let mut t = Street::new();
    assert_eq!((t.talk(20.0, &[(1, -70, WORN)]), t.sure()), (vec![0], Sure::No));
    t.linked(true);
    assert!(t.talk(5.0, &[(1, -70, WORN)])[0] >= 4);
    // And from then on it is known how strong it usually is here.
    let mut t = Street::with(Memory { signal: Some(-70.0), ..Default::default() });
    assert!(t.talk(5.0, &[(1, -74, WORN)])[0] >= 3);
    // The other side of the street.
    let mut t = Street::new();
    assert_eq!((t.talk(20.0, &[(1, -82, WORN)]), t.sure()), (vec![0], Sure::No));
}

#[test]
fn another_model_is_never_ours() {
    let mut t = Street::new();
    let a = status("07 19 01 24 20 2B 88 8F 10 00 05");
    for _ in 0..20 {
        t.now += s(1);
        assert_eq!(t.c.hear(t.now, 7, -45, &a, &|_, _| None), None);
    }
    assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::No, 1));
}

#[test]
fn a_stranger_walks_past() {
    let mut t = Street::new();
    t.talk(30.0, &[(1, -55, WORN)]);
    assert_eq!(t.sure(), Sure::Likely);
    // The same model, other batteries, for ten seconds.
    let taken = t.talk(10.0, &[(1, -55, WORN), (9, -65, "2B 33 8F 10 05")]);
    assert_eq!((taken[1], t.sure()), (0, Sure::Several), "nothing may happen by itself now");
    assert!(taken[0] >= 8, "what is followed is still shown");
    assert_eq!(t.c.memory(OURS).levels.left.unwrap().0, 80);
    t.talk(18.0, &[(1, -55, WORN)]);
    assert_eq!(t.sure(), Sure::Likely);
    // Too far away to matter.
    assert_eq!((t.talk(10.0, &[(1, -55, WORN), (8, -85, "2B 33 8F 10 05")])[1], t.sure()), (0, Sure::Likely));
}

/// As recorded on 29 December: the old address ended, 1.9 s later a new one went on with the same values.
#[test]
fn a_new_address_in_the_middle_of_music() {
    let mut t = Street::new();
    t.talk(60.0, &[(1, -58, "2B 11 8F 10 09")]);
    t.wait(1.9);
    let mut taken = 0;
    for _ in 0..6 {
        taken += t.talk(1.2, &[(2, -58, "2B 11 8F 10 09")])[0];
        assert_eq!(t.sure(), Sure::Likely, "no doubt in between");
    }
    assert!(taken >= 3, "{taken}");
    assert_eq!(t.c.nearby(t.now), 1);
    // Windows tells a minute later that the old one is gone, with its old message. That changes nothing.
    t.c.gone(t.now, 1);
    assert_eq!((t.talk(5.0, &[(2, -58, "2B 10 8F 10 09")]), t.sure()), (vec![5], Sure::Likely));
}

#[test]
fn new_addresses_with_a_twin_next_to_it() {
    let mut t = Street::new();
    t.linked(true);
    t.talk(10.0, &[(1, -55, WORN)]);
    // Same model, same battery, same everything, but already there before our address changes.
    t.talk(10.0, &[(1, -55, WORN), (9, -56, WORN)]);
    assert_eq!(t.sure(), Sure::Several);
    let taken = t.talk(12.0, &[(2, -55, WORN), (9, -56, WORN)]);
    assert_eq!(taken[1], 0, "the twin is not taken for the successor");
    assert!(taken[0] >= 5, "{taken:?}");
    // Both change at the same moment: nobody can tell any more, so nothing is taken.
    let taken = t.talk(20.0, &[(3, -55, WORN), (10, -56, WORN)]);
    assert_eq!((taken, t.sure()), (vec![0, 0], Sure::Several));
}

/// The first day: nobody knows yet how close ours usually is. A case that opens across the table is not a card worth.
#[test]
fn before_they_were_connected_here() {
    let open = "55 AA B6 32 00";
    let mut t = Street::new();
    assert_eq!((t.talk(10.0, &[(1, -60, open)]), t.sure()), (vec![0], Sure::No));
    assert!(Street::new().talk(5.0, &[(1, -45, open)])[0] >= 4);
    // The person wants to hear them from the next room.
    let mut t = Street::new();
    t.c.nearest = -85;
    assert!(t.talk(5.0, &[(1, -60, open)])[0] >= 3);
    // Usually they are at -66 here.
    let mut t = Street::with(Memory { signal: Some(-66.0), ..Default::default() });
    assert!(t.talk(5.0, &[(1, -64, open)])[0] >= 3);
}

#[test]
fn both_buds_talk_and_are_one_pair() {
    let mut t = Street::new();
    // The case is open: left leads, right talks, too.
    let taken = t.talk(10.0, &[(1, -50, "35 A6 B7 52 05"), (2, -52, "55 6A B7 51 05")]);
    assert_eq!((t.c.nearby(t.now), t.sure()), (1, Sure::Likely));
    assert!(taken.iter().all(|n| *n >= 8), "{taken:?}");
    // Two strangers' pairs in their cases look different: each has its own leading bud.
    let mut t = Street::new();
    t.talk(10.0, &[(1, -50, "35 A6 B7 52 05"), (2, -52, "15 6A B7 51 05")]);
    assert_eq!((t.c.nearby(t.now), t.sure()), (2, Sure::Several));
}

#[test]
fn one_bud_goes_into_the_case() {
    let mut t = Street::new();
    t.talk(20.0, &[(1, -55, "2B 88 8F 10 05")]);
    // Left into the open case. Now the right one leads and has an address nobody has heard before, and the left one still talks.
    let mut taken = 0;
    for _ in 0..5 {
        taken += t.talk(1.2, &[(1, -57, "73 88 98 31 05"), (2, -55, "13 88 A8 11 05")]).iter().sum::<usize>();
        assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::Likely, 1));
    }
    assert!(taken >= 9, "{taken}");
}

#[test]
fn the_buds_take_turns() {
    let mut t = Street::new();
    for i in 0..6 {
        let who = [(1, -55, "2B 88 8F 10 05"), (2, -56, "0B 88 8F 10 05")][i % 2];
        assert!(t.talk(15.0, &[who])[0] >= 8);
        assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::Likely, 1), "round {i}");
    }
    // Then both at once, and both lead: these are two pairs after all.
    t.talk(10.0, &[(1, -55, "2B 88 8F 10 05"), (2, -56, "0B 88 8F 10 05")]);
    assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::Several, 2));
}

#[test]
fn the_old_address_talks_again() {
    let mut t = Street::new();
    t.talk(20.0, &[(1, -55, WORN)]);
    // It was only out of hearing, and somebody else's twin came by at that moment.
    t.wait(1.0);
    assert!(t.talk(8.0, &[(9, -60, WORN)])[0] > 0);
    let taken = t.talk(10.0, &[(1, -55, WORN), (9, -60, WORN)]);
    assert!(taken[0] >= 8 && taken[1] == 0, "{taken:?}");
    assert_eq!(t.sure(), Sure::Several);
}

#[test]
fn our_playing_proves_it() {
    let mut t = Street::new();
    t.linked(true);
    let quiet = "2B 88 8F 10 04";
    let twins = |a, b| [(1, -60, a), (9, -50, b)];
    // Two twins, and the stranger is even closer.
    // Whoever is heard first is a guess for two seconds. It is taken back.
    let taken = t.talk(12.0, &twins(quiet, quiet));
    assert!(taken[0] + taken[1] <= 2, "{taken:?}");
    assert_eq!((t.sure(), t.c.taken_back(), t.c.taken_back()), (Sure::Several, vec![OURS], vec![]));
    assert_eq!(t.c.memory(OURS), Memory::default());
    t.c.we_play(t.now, OURS, true);
    t.talk(12.0, &twins(WORN, quiet));
    assert_eq!(t.sure(), Sure::Several, "once can be chance");
    t.c.we_play(t.now, OURS, false);
    let taken = t.talk(12.0, &twins(quiet, quiet));
    assert_eq!((taken[1], t.sure()), (0, Sure::Certain));
    assert!(taken[0] > 5);
    // It stays certain over a new address, whatever the twin does.
    let taken = t.talk(20.0, &[(2, -60, quiet), (9, -50, WORN)]);
    assert_eq!((taken[1], t.sure()), (0, Sure::Certain));
    assert!(taken[0] > 10);
    // Gone for a while. Whoever comes then has to prove it again.
    t.wait(200.0);
    assert_eq!(t.sure(), Sure::No);
    assert_ne!((t.talk(5.0, &[(9, -50, WORN)]), t.sure()), (vec![5], Sure::Certain));
}

#[test]
fn it_doesnt_follow_so_it_isnt_ours() {
    let mut t = Street::with(Memory { follows: true, ..Default::default() });
    t.linked(true);
    let quiet = "2B 88 8F 10 04";
    t.talk(10.0, &[(9, -50, quiet)]);
    assert_eq!(t.sure(), Sure::Likely);
    // We play, twice, and it says nothing about it.
    for _ in 0..2 {
        t.c.we_play(t.now, OURS, true);
        t.talk(12.0, &[(9, -50, quiet)]);
        t.c.we_play(t.now, OURS, false);
        t.talk(12.0, &[(9, -50, quiet)]);
    }
    assert_eq!((t.sure(), t.talk(20.0, &[(9, -50, quiet)])), (Sure::No, vec![0]));
}

#[test]
fn connected_to_nothing_cant_be_the_one_connected_here() {
    let mut t = Street::new();
    t.linked(true);
    t.wait(20.0);
    let taken = t.talk(12.0, &[(1, -60, "2B 88 8F 10 04"), (9, -45, "2B 88 8F 10 00")]);
    assert_eq!((taken[1], t.sure()), (0, Sure::Likely));
    assert!(taken[0] > 5);
    // Connecting and disconnecting are proof, too.
    let mut t = Street::new();
    t.talk(10.0, &[(1, -60, "2B 88 8F 10 00"), (9, -50, "2B 88 8F 10 00")]);
    assert_eq!(t.sure(), Sure::Several);
    t.linked(true);
    t.talk(10.0, &[(1, -60, "2B 88 8F 10 04"), (9, -50, "2B 88 8F 10 00")]);
    t.linked(false);
    t.talk(10.0, &[(1, -60, "2B 88 8F 10 00"), (9, -50, "2B 88 8F 10 00")]);
    assert_eq!(t.sure(), Sure::Certain);
}

#[test]
fn with_the_key_nothing_is_guessed() {
    let mut t = Street::new();
    t.keys = [((OURS, 1), true), ((OURS, 2), true), ((OURS, 9), false)].into();
    assert_eq!((t.hear((9, -45, WORN)), t.sure()), (Some(OURS), Sure::Likely), "the key has never fitted, so it could be a wrong one");
    t.now += s(1);
    assert_eq!((t.hear((1, -85, WORN)), t.sure()), (Some(OURS), Sure::Certain), "far away, but certain");
    let taken = t.talk(10.0, &[(9, -45, WORN), (2, -80, WORN)]);
    assert_eq!((taken[0], t.sure()), (0, Sure::Certain));
    assert!(taken[1] > 5 && t.c.memory(OURS).key_works);
    // From now on a stranger alone is nobody, also after a restart.
    let mut t2 = Street::with(t.c.memory(OURS));
    t2.keys = t.keys;
    assert_eq!((t2.talk(20.0, &[(9, -45, WORN)]), t2.sure()), (vec![0], Sure::No));
}

#[test]
fn a_shut_case_doesnt_walk_around() {
    let mut t = Street::new();
    t.talk(10.0, &[(1, -55, "55 88 B7 31 04")]);
    t.talk(4.0, &[(1, -55, "55 88 B7 39 04")]);
    t.wait(300.0);
    assert!(t.c.idle());
    // Somebody's worn pair, close by, with other batteries. Ours are in the case.
    assert_eq!((t.talk(30.0, &[(9, -52, "2B 44 8F 10 05")]), t.sure()), (vec![0], Sure::No));
    t.wait(900.0);
    // Ours, opened again after an hour: charged in the meantime, new address.
    t.wait(3600.0);
    assert!(t.talk(4.0, &[(2, -56, "55 AA B6 32 00")])[0] >= 3);
    assert_eq!(t.sure(), Sure::Likely);
}

#[test]
fn values_that_cant_be_true() {
    let now = s(1_000_000);
    let l = |p, ago| Some((p, now - s(ago)));
    let m = Memory { levels: Levels { left: l(10, 120), right: l(10, 120), case: l(40, 120) }, ..Default::default() };
    let mut t = Street::with(m);
    assert_eq!((t.talk(20.0, &[(9, -52, "2B AA 8F 10 05")]), t.sure()), (vec![0], Sure::No), "from 10 to 100 % in two minutes");
    let mut t = Street::with(m);
    assert_eq!(t.talk(3.0, &[(1, -52, "2B 11 8F 10 05")]), [3]);
    // Usually it is much stronger here.
    let mut t = Street::with(Memory { signal: Some(-50.0), ..Default::default() });
    assert_eq!((t.talk(20.0, &[(9, -70, WORN)]), t.sure()), (vec![0], Sure::No));
}

#[test]
fn where_strangers_are_a_newcomer_has_to_fit() {
    let mut t = Street::new();
    t.talk(20.0, &[(1, -55, "2B 77 8F 10 05"), (8, -60, WORN), (9, -60, "2B 33 8F 10 05")]);
    assert_eq!(t.sure(), Sure::Several);
    // All gone, one of them comes back.
    t.wait(130.0);
    assert_eq!(t.talk(10.0, &[(18, -55, WORN)]), [0]);
    assert_eq!(t.sure(), Sure::Several, "it says that it doesn't know");
    // Much later nobody is around any more.
    t.wait(900.0);
    assert!(t.talk(5.0, &[(28, -55, WORN)])[0] > 0);
    // And if ours was followed before, the one that fits is taken at once.
    let mut t = Street::new();
    t.talk(10.0, &[(1, -55, "2B 77 8F 10 05")]);
    t.talk(10.0, &[(1, -55, "2B 77 8F 10 05"), (9, -60, "2B 33 8F 10 05")]);
    t.wait(130.0);
    assert_eq!((t.talk(5.0, &[(19, -55, "2B 33 8F 10 05")]), t.sure()), (vec![0], Sure::Several));
    t.wait(130.0);
    assert!(t.talk(5.0, &[(2, -55, "2B 76 8F 10 05")])[0] > 0);
}

#[test]
fn two_pairs_of_one_model_at_home() {
    let mut t = Street::new();
    let both = |t: &mut Street, a, b| t.c.pairs(t.now, &[(OURS, PRO3, a), (SECOND, PRO3, b)], |_| Memory::default());
    both(&mut t, false, false);
    t.talk(10.0, &[(1, -55, WORN)]);
    assert_eq!((t.sure(), t.c.sure(SECOND)), (Sure::No, Sure::No), "it could be either");
    // One of them is connected here, and the only one on air says it's connected.
    both(&mut t, false, true);
    t.talk(12.0, &[(1, -55, WORN)]);
    assert_eq!((t.sure(), t.c.sure(SECOND)), (Sure::No, Sure::Likely));
}

#[test]
fn a_pair_that_was_removed_is_forgotten() {
    let mut t = Street::new();
    t.talk(5.0, &[(1, -55, WORN)]);
    t.c.pairs(t.now, &[], |_| Memory::default());
    assert_eq!((t.talk(5.0, &[(1, -55, WORN)]), t.sure()), (vec![0], Sure::No));
}

#[test]
fn nothing_is_left_after_everybody_went() {
    let mut t = Street::new();
    for i in 0..500 {
        t.talk(1.2, &[(1000 + i, -70, WORN)]);
    }
    assert!(t.c.sources.len() < 120, "{}", t.c.sources.len());
    t.wait(800.0);
    assert!(t.c.idle());
}

/// The case shuts: they say "connected to nothing" at once, and Windows needs some seconds more.
#[test]
fn ours_loses_the_connection_first() {
    let mut t = Street::new();
    t.linked(true);
    t.talk(20.0, &[(1, -55, "2B 88 8F 10 04")]);
    let taken = t.talk(10.0, &[(1, -55, "55 88 B7 39 00")]);
    assert_eq!((taken[0] >= 8, t.sure()), (true, Sure::Likely));
    t.linked(false);
    // Twenty minutes later it has charged, and nobody else was around.
    t.wait(1200.0);
    assert!(t.talk(3.0, &[(2, -55, "55 AA B6 32 00")])[0] >= 2);
}

/// Somebody else at home has the same model, and wears it most of the day.
#[test]
fn a_partner_with_the_same_model() {
    let opening = "55 99 B6 32 00";
    let mut t = Street::with(Memory { signal: Some(-55.0), shut: true, ..Default::default() });
    let partner = (9, -66, "2B 44 8F 10 05");
    assert_eq!((t.talk(60.0, &[partner]), t.sure()), (vec![0], Sure::No));
    // Ours is opened on the desk.
    let taken = t.talk(10.0, &[partner, (1, -54, opening)]);
    assert_eq!((taken[0], t.sure()), (0, Sure::Likely));
    assert!(taken[1] >= 7, "{taken:?}");
    // The partner opens the other case across the room, while ours is shut.
    let mut t = Street::with(Memory { signal: Some(-55.0), shut: true, ..Default::default() });
    t.talk(60.0, &[partner, (8, -70, "2B 22 8F 10 05")]);
    assert_eq!((t.talk(10.0, &[(10, -66, opening)]), t.sure()), (vec![0], Sure::Several));
}

/// Both are worn, and the other bud takes the lead. Its lid counter is another one.
#[test]
fn the_other_bud_counts_differently() {
    let mut t = Street::new();
    t.talk(20.0, &[(1, -55, "2B 88 8F 11 05")]);
    assert!(t.talk(10.0, &[(2, -56, "0B 88 8F 12 05")])[0] >= 5);
    assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::Likely, 1));
}

/// The state byte changes when the connection comes up. Windows and the app need up to some seconds to say the same.
#[test]
fn the_airpods_are_quicker_than_windows() {
    let mut t = Street::new();
    let (free, linked) = ("2B 88 8F 10 00", "2B 88 8F 10 04");
    for round in 0..3 {
        t.talk(12.0, &[(1, -55, free)]);
        t.talk(3.0, &[(1, -55, linked)]);
        t.linked(true);
        t.talk(12.0, &[(1, -55, linked)]);
        assert_eq!(t.sure(), if round == 0 { Sure::Likely } else { Sure::Certain });
        t.talk(3.0, &[(1, -55, free)]);
        t.linked(false);
    }
    // One that was already connected to a phone, which then has to leave: the number stays the same. No proof, but nothing against it.
    let mut t = Street::new();
    for _ in 0..5 {
        t.talk(12.0, &[(1, -55, linked)]);
        t.linked(true);
        t.talk(12.0, &[(1, -55, linked)]);
        t.linked(false);
    }
    assert_eq!(t.sure(), Sure::Likely);
}

/// Nobody knows whether every model tells about Windows. One that doesn't isn't thrown out for it.
#[test]
fn a_pair_that_never_tells() {
    let mut t = Street::new();
    t.linked(true);
    for _ in 0..5 {
        t.c.we_play(t.now, OURS, true);
        t.talk(12.0, &[(1, -55, "2B 88 8F 10 04")]);
        t.c.we_play(t.now, OURS, false);
        t.talk(12.0, &[(1, -55, "2B 88 8F 10 04")]);
    }
    assert_eq!(t.sure(), Sure::Likely);
    // Beats Flex always say 0.
    let mut c = Crowd::new(-75);
    let (mut now, a) = (s(1_000_000), status("07 19 01 10 20 0A F4 8F 00 01 00"));
    c.pairs(now, &[(OURS, 0x2010, true)], |_| Memory::default());
    let taken = (0..60).filter(|_| {
        now += s(1);
        c.hear(now, 5, -55, &a, &|_, _| None).is_some()
    });
    assert!(taken.count() >= 25);
    assert_eq!(c.sure(OURS), Sure::Likely);
}

/// One in the ear, one in the open case. The one in the case still says what was true a while ago.
#[test]
fn an_old_state_from_the_second_bud_proves_nothing() {
    let mut t = Street::new();
    t.linked(true);
    let both = [(1, -55, "13 88 A8 11 04"), (2, -57, "73 88 98 31 05")];
    t.talk(10.0, &both);
    for _ in 0..4 {
        t.c.we_play(t.now, OURS, true);
        t.talk(10.0, &both);
        t.c.we_play(t.now, OURS, false);
        t.talk(10.0, &both);
    }
    assert_eq!((t.sure(), t.c.nearby(t.now)), (Sure::Likely, 1));
}

/// The AirPods were reset, so the old key fits nobody any more. That may not hide them for ever.
#[test]
fn an_old_key_gives_way() {
    let mut t = Street::with(Memory { key_works: true, ..Default::default() });
    t.keys = [((OURS, 1), false)].into();
    t.linked(true);
    let (quiet, music) = ("2B 88 8F 10 04", "2B 88 8F 10 05");
    assert_eq!((t.talk(10.0, &[(1, -55, quiet)]), t.sure()), (vec![0], Sure::No));
    for playing in [true, false, true, false] {
        t.c.we_play(t.now, OURS, playing);
        t.talk(10.0, &[(1, -55, if playing { music } else { quiet })]);
    }
    assert_eq!((t.sure(), t.c.memory(OURS).key_works), (Sure::Certain, false));
}

/// With a key nobody has to wait until the old address is silent, and nobody else's bud can slip in.
#[test]
fn a_new_address_with_a_key() {
    let mut t = Street::with(Memory { key_works: true, ..Default::default() });
    t.keys = [((OURS, 1), true), ((OURS, 2), true), ((OURS, 3), true), ((OURS, 9), false)].into();
    t.talk(5.0, &[(1, -55, WORN)]);
    assert_eq!(t.hear((2, -55, WORN)), Some(OURS), "from the first message on");
    // The old one comes late once more. Still the same pair.
    assert_eq!((t.hear((1, -55, WORN)), t.hear((2, -55, WORN)), t.sure()), (Some(OURS), Some(OURS), Sure::Certain));
    // Back into the case: both talk. And somebody else's second bud that looks just like ours is not taken for it.
    let (left, right) = ("35 88 B6 32 00", "55 88 B6 32 00");
    assert_eq!((t.hear((2, -55, left)), t.hear((9, -55, right)), t.hear((3, -55, right))), (Some(OURS), None, Some(OURS)));
    for _ in 0..10 {
        assert_eq!((t.talk(1.0, &[(2, -55, left), (9, -55, right), (3, -55, right)])[1], t.sure()), (0, Sure::Certain));
    }
}

/// Somebody's music starts and stops together with ours, by chance, twice. Then nobody is certain until one of them misses a step.
#[test]
fn two_that_are_proven_equally_well() {
    let mut t = Street::new();
    t.linked(true);
    let (quiet, music) = ("2B 88 8F 10 04", "2B 88 8F 10 05");
    let (quiet2, music2) = ("2B 86 8F 10 04", "2B 86 8F 10 05");
    let both = |t: &mut Street, playing: bool, theirs: bool| {
        t.c.we_play(t.now, OURS, playing);
        t.talk(10.0, &[(1, -55, if playing { music } else { quiet }), (9, -60, if theirs { music2 } else { quiet2 })]);
        t.sure()
    };
    both(&mut t, false, false);
    both(&mut t, true, true);
    assert_eq!(both(&mut t, false, false), Sure::Several);
    // Ours goes on alone.
    both(&mut t, true, false);
    assert_eq!(both(&mut t, false, false), Sure::Certain);
}

/// Somebody opens a case with the same batteries, and only the second bud of it is heard at first. Ours are worn.
#[test]
fn a_second_bud_out_of_somebody_elses_case() {
    let mut t = Street::new();
    t.linked(true);
    t.talk(20.0, &[(1, -55, WORN)]);
    for _ in 0..8 {
        assert_eq!(t.talk(1.0, &[(1, -55, WORN), (9, -60, "55 88 B6 32 00")])[1], 0);
    }
    assert_eq!(t.c.nearby(t.now), 2);
}

#[test]
fn nobody_else_with_this_model_is_around() {
    let mut t = Street::new();
    t.linked(true);
    assert!(!t.c.alone(OURS, t.now), "not even ours has been heard");
    t.talk(20.0, &[(1, -55, WORN)]);
    assert!(t.c.alone(OURS, t.now));
    // Across the street, too weak to matter for anything else.
    t.talk(60.0, &[(1, -55, WORN), (9, -88, "2B 33 8F 10 05")]);
    assert_eq!((t.sure(), t.c.alone(OURS, t.now)), (Sure::Likely, false));
    // It went away, and for ten minutes it could still come back.
    t.talk(200.0, &[(1, -55, WORN)]);
    assert!(!t.c.alone(OURS, t.now));
    t.talk(600.0, &[(1, -55, WORN)]);
    assert!(t.c.alone(OURS, t.now));
}
