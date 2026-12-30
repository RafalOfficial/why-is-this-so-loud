//! The desert behind the card and behind the small notes: the same as in the panel, only calmer.
use crate::land::{self, Dune, Orb};
use kit::{Look, Rgb, Sprite};
use std::cell::RefCell;

/// Which picture: how much of it is for words (or -1), its size, whether somebody looks out of it, and by night.
type Key = (i32, i32, i32, bool, bool);
thread_local!(static KEPT: RefCell<Vec<(Key, Sprite)>> = const { RefCell::new(vec![]) });
/// Nothing in these pictures moves, so the last few are kept.
fn kept(key: Key, paint: impl FnOnce() -> Sprite) -> Sprite {
    KEPT.with_borrow_mut(|all| {
        if let Some(k) = all.iter().find(|k| k.0 == key) {
            return k.1.clone();
        }
        let s = paint();
        if all.len() > 5 {
            all.remove(0);
        }
        all.push((key, s.clone()));
        s
    })
}

/// Sky from row `from` on, down to row `horizon`. Above it stays plain, because words stand there. `orb` = sun or moon, `disc` = with
/// itself and not only its light.
fn sky(s: &mut Sprite, from: i32, horizon: i32, orb: Orb, disc: bool, night: bool) {
    let t = land::tones(night);
    s.fill(0, 0, s.w, from, t.sky[0]);
    let mut o = Sprite::new(s.w, s.h - from);
    let at = Orb { y: orb.y - from, ..orb };
    land::sky(&mut o, &t.sky, horizon - from, Some(at), night);
    if night {
        for n in land::stars(s.w, horizon - from) {
            // Not where the moon is.
            if (n.0 - at.x).pow(2) + (n.1 - at.y).pow(2) > (at.r + 4).pow(2) || !disc {
                land::star(&mut o, n, land::chance(n.0, n.1) * 0.8);
            }
        }
    }
    if disc {
        land::orb(&mut o, at, night);
    }
    s.put(&o, 0, from);
}

/// Behind the big card: `sky` rows with words on them, then `high` more. The sand in front has the colour of the card itself.
pub fn card(wide: i32, words: i32, high: i32, l: &Look) -> Sprite {
    kept((words, wide, high, false, l.night), || paint_card(wide, words, high, l))
}
fn paint_card(wide: i32, words: i32, high: i32, l: &Look) -> Sprite {
    let (t, night) = (land::tones(l.night), l.night);
    let mut s = Sprite::new(wide, words + high);
    let w = wide as f32;
    // Sun and moon stand on the right, clear of his ears and of the words.
    let r = if wide < 145 { 8 } else { 10 };
    sky(&mut s, words - 6, words + 38, Orb { x: wide - r - 5, y: words + r + 1, r }, true, night);
    let row = |y: i32| (words + y) as f32;
    let until = s.h;
    for d in [Dune { x: w * 0.92, y: row(31), left: 70.0, right: 40.0, high: 14.0, swing: 10.0 }, Dune { x: w * 0.12, y: row(33), left: 30.0, right: 76.0, high: 14.0, swing: 11.0 }] {
        land::dune(&mut s, d, until, &t.far, 0);
    }
    land::dune(&mut s, Dune { x: w * 0.62, y: row(41), left: 96.0, right: 80.0, high: 14.0, swing: 14.0 }, until, &t.mid, 0);
    let crest = l.pan.mix(if night { t.near[3] } else { t.light[2] }, if night { 0.62 } else { 0.55 });
    for x in 0..wide {
        let y = words + 54 + (1.8 * (x as f32 / 26.0 + 4.0).sin()).round() as i32;
        s.fill(x, y, 1, s.h, l.pan);
        s.set(x, y, crest);
    }
    s
}

/// Behind a note. Returns the row on which things stand, too. `face`: somebody looks out in front of it, with a light behind him.
pub fn note(w: i32, h: i32, face: bool, night: bool) -> (Sprite, i32) {
    (kept((-1, w, h, face, night), || paint_note(w, h, face, night)), h - 4)
}
fn paint_note(w: i32, h: i32, face: bool, night: bool) -> Sprite {
    let t = land::tones(night);
    let mut s = Sprite::new(w, h);
    // Where the note is high enough there is room for sun or moon. Otherwise only their light is to be seen.
    let room = h >= 56 && !face;
    let orb = if face { Orb { x: w / 2, y: h - 24, r: 14 } } else if room { Orb { x: w - 9, y: 10, r: 6 } } else { Orb { x: w * 3 / 4, y: h / 3, r: 9 } };
    sky(&mut s, 0, h - 10, orb, room, night);
    let f = w as f32;
    land::dune(&mut s, Dune { x: f * 0.80, y: (h - 17) as f32, left: 44.0, right: 24.0, high: 10.0, swing: 7.0 }, h, &t.far, 0);
    land::dune(&mut s, Dune { x: f * 0.16, y: (h - 12) as f32, left: 20.0, right: 52.0, high: 8.0, swing: 8.0 }, h, &t.mid, 0);
    s
}
/// The sand right in front, from row `y` on: whoever stands behind it looks over it.
pub fn front(s: &mut Sprite, y: i32, night: bool) {
    let t = land::tones(night);
    let d = Dune { x: s.w as f32 * 0.72, y: y as f32 - 1.0, left: 70.0, right: 40.0, high: 7.0, swing: 6.0 };
    let h = s.h;
    land::dune(s, d, h, &t.near, 0);
}
/// A shadow on the ground, below something that is there from `x` to `x + w`.
pub fn shadow(s: &mut Sprite, x: i32, w: i32, floor: i32, night: bool) {
    let c: Rgb = land::tones(night).near[if night { 0 } else { 1 }];
    s.fill(x - 3, floor, w, 1, c);
    s.fill(x - 1, floor + 1, w - 5, 1, c);
}
