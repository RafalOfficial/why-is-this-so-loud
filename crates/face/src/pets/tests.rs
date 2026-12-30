//! Whatever anybody asks of them: there is always a whole animal, and it stands on its feet. A dot that falls off the board is
//! already a mistake in [`super::dots`].
use super::*;

const MOODS: [Mood; 10] = [Mood::Calm, Mood::Blink, Mood::Wide, Mood::Angry, Mood::Happy, Mood::Dozing, Mood::Yawn, Mood::Asleep, Mood::Hush, Mood::Cool];
const WHO: [(Who, bool); 3] = [(Who::Fox, false), (Who::Pigeon, false), (Who::Pigeon, true)];

/// Every movement at `k`, how far it has come from 0 to 1, and whether the feet are on the ground.
fn all(who: Who, k: f32) -> Vec<(Doing, bool)> {
    let mut all = vec![
        (Doing::Sit, true),
        (Doing::Quiet(k * 3.0), true),
        (Doing::Sleep(k * 4.0), true),
        (Doing::Leap(k), false),
        (Doing::Stomp(k * 2.0), true),
        (Doing::Held(k * 2.0 - 1.0), false),
        (Doing::Fall(k), false),
        (Doing::Land(k), true),
        (Doing::Walk(k), true),
    ];
    all.extend((0..32).map_while(|n| habit(who, n).map(|long| (Doing::Habit(n, k * long), n != 3))));
    all
}
fn dots(d: &Drawn) -> usize {
    d.pic.px.iter().filter(|p| **p != 0).count()
}

#[test]
fn there_is_always_a_whole_animal_on_its_feet() {
    let mut t = 5.0;
    for (who, glasses) in WHO {
        for i in 0..=24 {
            for (doing, stands) in all(who, i as f32 / 24.0) {
                for (j, mood) in MOODS.iter().enumerate() {
                    // The clock runs on, sometimes by a little and sometimes by a lot.
                    t += [0.033, 0.4, 7.3][(i as usize + j) % 3];
                    let look = [(0.0, 0.0), (-1.0, 0.4), (0.4, -1.0), (1.0, 1.0)][(i as usize + j) % 4];
                    let wears = [Wears::Nothing, Wears::Buds, Wears::Headphones][(i as usize + j / 3) % 3];
                    let p = Pose { doing, mood: *mood, t, look, nod: (j % 3) as f32 / 2.0, wears, left: (i as usize + j) % 2 == 0 };
                    let d = draw_as(who, glasses, &p);
                    assert!(dots(&d) > 500, "{who:?} {p:?}: only {} dots", dots(&d));
                    assert!(d.pic.w < 100 && d.pic.h < 90, "{who:?} {p:?}: {} x {}", d.pic.w, d.pic.h);
                    assert!((0..d.pic.w).contains(&d.mid), "{who:?} {p:?}: the middle is outside");
                    if stands {
                        assert_eq!(d.pic.h, d.foot, "{who:?} {p:?}: it doesn't stand on its feet");
                    }
                }
            }
        }
    }
}

#[test]
fn it_can_hold_still() {
    for (who, glasses) in WHO {
        for mood in MOODS {
            let p = Pose { mood, ..Default::default() };
            let (a, b) = (draw_as(who, glasses, &p), draw_as(who, glasses, &p));
            assert_eq!(a.pic, b.pic, "{who:?} {mood:?} moves");
        }
        let d = draw_as(who, glasses, &Pose::default());
        let (w, h) = size(who);
        assert!((d.pic.w - w).abs() < 3 && (d.pic.h - h).abs() < 3, "{who:?} is {} x {}", d.pic.w, d.pic.h);
    }
}

#[test]
fn only_the_glasses_are_different() {
    for i in 0..40 {
        let p = Pose { t: 3.0 + i as f32 * 0.7, mood: if i % 2 == 0 { Mood::Calm } else { Mood::Happy }, left: i % 3 == 0, ..Default::default() };
        let (a, b) = (draw_as(Who::Pigeon, false, &p), draw_as(Who::Pigeon, true, &p));
        assert_eq!((a.pic.w, a.pic.h, a.mid, a.foot), (b.pic.w, b.pic.h, b.mid, b.foot));
        let other = a.pic.px.iter().zip(&b.pic.px).filter(|(a, b)| a != b).count();
        assert!((20..90).contains(&other), "{other} dots are different");
    }
}

#[test]
fn two_of_them_go_by_one_clock() {
    // The pigeon rests with its sunglasses on, and the fox next to it sits as always.
    for i in 0..200 {
        let t = 5000.0 + i as f32 / 30.0;
        let fox = draw_as(Who::Fox, false, &Pose { t, ..Default::default() });
        let pigeon = draw_as(Who::Pigeon, true, &Pose { t, mood: Mood::Cool, ..Default::default() });
        assert!(fox.pic.w > 45, "at {i} he lays the tail around his feet");
        assert!(pigeon.pic.h < 36, "at {i} it stands up");
    }
}

#[test]
fn after_a_habit_it_sits_there_again() {
    for (who, glasses) in WHO {
        for n in 0..32 {
            let Some(long) = habit(who, n) else { break };
            let at = |s: f32| draw_as(who, glasses, &Pose { doing: Doing::Habit(n, s), t: 900.0 + n as f32 * 50.0 + s, ..Default::default() });
            let (d, (w, h)) = (at(long - 0.01), size(who));
            assert!((d.pic.w - w).abs() < 9 && (d.pic.h - h).abs() < 9, "{who:?} {n}: {} x {}", d.pic.w, d.pic.h);
        }
    }
}

#[test]
fn the_faces_have_one_size() {
    for (who, glasses) in WHO {
        choose(who, glasses);
        for mood in MOODS {
            let f = face(mood);
            assert_eq!((f.w, f.h), FACE);
            // Something is on the lowest row, and nothing is cut off at the sides.
            assert!((0..f.w).any(|x| f.at(x, f.h - 1) != 0), "{who:?} {mood:?} floats");
        }
    }
    choose(Who::Fox, false);
}

#[test]
fn it_costs_next_to_nothing() {
    // The first one reads the book.
    for (who, glasses) in WHO {
        draw_as(who, glasses, &Pose::default());
    }
    // The best of many rounds: other programs on a full PC can only make a round slower.
    let mut each = f64::MAX;
    for i in 0..400 {
        let (t, mut n) = (std::time::Instant::now(), 0);
        for (who, glasses) in WHO {
            for (doing, _) in all(who, i as f32 / 400.0) {
                std::hint::black_box(draw_as(who, glasses, &Pose { doing, t: 2.0 + i as f32 / 60.0, wears: Wears::Headphones, ..Default::default() }));
                n += 1;
            }
        }
        each = each.min(t.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    assert!(each < if cfg!(debug_assertions) { 600.0 } else { 50.0 }, "{each:.1} microseconds");
}

/// Who looks after the ears has the name everywhere, and the fox is only spoken of where one can choose between them.
#[test]
fn with_the_pigeon_no_page_speaks_of_the_fox() {
    use crate::settings::{
        Book, PAGES,
        stage::{Robot, Stage},
    };
    use base::Hub;
    choose(Who::Pigeon, true);
    let hub = Stage::new();
    hub.change(&mut |s| (s.look.pigeon_found, s.look.pigeon, s.look.floating_fox) = (true, true, true));
    let speaks = |r: &Robot| {
        let of = |n: &kit::ui::Node| [&n.name, &n.value, &n.hint].iter().any(|t| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == "fox"));
        r.mem.nodes.iter().filter(|n| of(n)).map(|n| format!("{}: {} {} {}", n.id, n.name, n.value, n.hint)).collect::<Vec<_>>()
    };
    for p in PAGES {
        let mut b = Book::new(hub.clone(), p);
        b.unfold();
        let mut r = Robot::new(&mut b, 868.0, 3400.0);
        r.wait(0.5);
        let mut fox = speaks(&r);
        // What the checks say comes from the app, and here that's made up in one language.
        fox.retain(|t| !t.starts_with("who/is") && !t.starts_with("check/"));
        assert!(fox.is_empty(), "{p:?}: {fox:#?}");
        if p == base::hub::Page::Look {
            let name = |id: &str| r.node(id).map(|n| n.name.clone()).unwrap_or_default();
            assert_eq!((name("icon/what/0"), name("who/is/0"), name("who/is/1")), ("The pigeon".into(), "The fox".into(), "The pigeon".into()));
        }
    }
    let mut p = crate::panel::Panel::new(hub.clone());
    let mut r = Robot::new(&mut p, 372.0, 900.0);
    r.wait(0.5);
    assert!(speaks(&r).is_empty(), "{:#?}", speaks(&r));
    assert_eq!(r.node("without").map(|n| n.name.clone()), Some("No pigeon".into()));
    choose(Who::Fox, false);
}
