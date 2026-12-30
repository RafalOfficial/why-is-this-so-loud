//! The fox. Every picture of him is put together from parts: face, eyes, ears, tail, and what he wears.
use kit::{Rgb, Sprite};

/// How he feels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mood {
    #[default]
    Calm,
    /// Eyes shut for a moment.
    Blink,
    /// In the air, or startled.
    Wide,
    /// Right after a stomp.
    Angry,
    /// Being petted, or everything is just right.
    Happy,
    /// Sitting with his eyes falling shut.
    Dozing,
    Yawn,
    /// Curled up. A picture of its own, lower and wider.
    Asleep,
    /// Ears back, a paw on his mouth.
    Hush,
    /// Sunglasses.
    Cool,
}

/// What he wears on his ears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Wears {
    #[default]
    Nothing,
    Buds,
    Headphones,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pose {
    pub mood: Mood,
    /// Where he looks: -1 left, 0 ahead, 1 right.
    pub look: i8,
    /// The tail swings: 0, 1 or 2.
    pub tail: u8,
    /// One ear twitches: -1 left, 1 right.
    pub ear: i8,
    pub wears: Wears,
}

/// He is 26 dots wide without the tail and 24 high. The picture is a little wider, for the tail.
pub const WIDE: i32 = 31;
pub const HIGH: i32 = 24;

const OUT: Rgb = Rgb(0x4A2738);
const DARK: Rgb = Rgb(0x2A1526);
const WHITE: Rgb = Rgb(0xFFFFFF);
const GREY: Rgb = Rgb(0xD9D3DD);
const CREAM: Rgb = Rgb(0xFFF0D8);

fn colour(c: char) -> Option<Rgb> {
    Some(match c {
        'o' => OUT,
        't' => Rgb(0xF2A25C),
        'd' => Rgb(0xCF7440),
        'c' => CREAM,
        'p' => Rgb(0xEF8F8F),
        'k' => DARK,
        'w' => WHITE,
        _ => return None,
    })
}

// The left half; the right one is its mirror image.
const EARS: [&str; 10] = [".oo..........", "otto.........", "otpto........", "otppto.......", "otpppto......", ".otpppto.....", ".otppppoooooo", "..otppptttttt", "..ottpptttttt", "...ottttttttt"];
const EARS_BACK: [&str; 10] = [".............", ".............", ".............", "oooo.........", "ottttoo......", "otppppttoo...", ".otppppptoooo", "..ootpptttttt", "....otttttttt", "...ottttttttt"];
const FACE: [&str; 7] = ["...ottttttttt", "...ottttttttt", "...ottttttttt", "...occccccccc", "....occcccccc", ".....oocccccc", ".......oooooo"];
const BODY: [&str; 7] = ["......otttccc", ".....ottttccc", ".....ottttccc", ".....ottttccc", ".....otttttcc", ".....ottoccco", ".....oooooooo"];
const TAILS: [[&str; 10]; 3] = [
    ["...oooo.", "..otttdo", ".otttddo", ".ottttdo", "..otttto", "...ottto", "...ottto", "..otttto", ".otttto.", "ooooo..."],
    ["....oooo", "...ottto", "..otttdo", "..ottddo", "..otttdo", "...ottto", "...ottto", "..otttto", ".otttto.", "ooooo..."],
    ["........", "...oooo.", "..otttdo", ".otttddo", ".ottttdo", "..otttdo", "...ottto", "..otttto", ".otttto.", "ooooo..."],
];
const ASLEEP: [&str; 13] = [
    "oo..........oo................",
    "oto........oto................",
    "otpo......opto................",
    "otppooooooppto...ooooooo......",
    ".otttttttttttootttttttttoo....",
    ".ottttttttttttotttttttttttoo..",
    ".ottttttttttttottttttttttttto.",
    ".otktkttttktktotttttttttttttto",
    ".occkccccccckcottttttttttddtto",
    ".occccckkccccccotttttttddttcco",
    "..occcccccccccotttttdddtttccco",
    "...ooooooooooooccctttttttcccco",
    "..............oooooooooooooooo",
];
fn halves(s: &mut Sprite, rows: &[&str], x: i32, y: i32) {
    for (j, r) in rows.iter().enumerate() {
        for (i, c) in r.chars().take(13).enumerate() {
            if let Some(c) = colour(c) {
                s.set(x + i as i32, y + j as i32, c);
                s.set(x + 25 - i as i32, y + j as i32, c);
            }
        }
    }
}

fn eyes(s: &mut Sprite, mood: Mood, look: i32) {
    // Left and right eye by their inner corner; the right one is a mirror image.
    let mut put = |x: i32, y: i32, c: Rgb| {
        s.set(x + look, y, c);
        s.set(25 - x + look, y, c);
    };
    match mood {
        Mood::Calm | Mood::Hush => [(6, 11, DARK), (7, 11, WHITE), (6, 12, DARK), (7, 12, DARK), (6, 13, DARK), (7, 13, DARK)].map(|(x, y, c)| put(x, y, c)).len(),
        Mood::Blink => [(6, 12, OUT), (7, 12, OUT)].map(|(x, y, c)| put(x, y, c)).len(),
        Mood::Wide => {
            for y in 10..14 {
                for x in 6..9 {
                    put(x, y, WHITE);
                }
            }
            [(7, 11, DARK), (7, 12, DARK)].map(|(x, y, c)| put(x, y, c)).len()
        }
        Mood::Angry => [(5, 10, OUT), (6, 10, OUT), (6, 11, DARK), (7, 11, OUT), (8, 11, OUT), (6, 12, DARK), (7, 12, DARK), (6, 13, DARK), (7, 13, DARK)].map(|(x, y, c)| put(x, y, c)).len(),
        Mood::Happy => [(5, 12, DARK), (6, 11, DARK), (7, 11, DARK), (8, 12, DARK)].map(|(x, y, c)| put(x, y, c)).len(),
        Mood::Dozing | Mood::Yawn => [(5, 12, DARK), (6, 13, DARK), (7, 13, DARK), (8, 12, DARK)].map(|(x, y, c)| put(x, y, c)).len(),
        Mood::Cool | Mood::Asleep => 0,
    };
}

/// Draws him. The lower edge of the picture is what he sits on.
pub fn draw(p: Pose) -> Sprite {
    let mut s = Sprite::new(WIDE, HIGH);
    if p.mood == Mood::Asleep {
        let z = Sprite::read(&ASLEEP, colour);
        s.put(&z, 0, HIGH - z.h);
        if p.wears != Wears::Nothing {
            s.fill(1, HIGH - 13 + 5, 2, 2, WHITE);
            s.fill(12, HIGH - 13 + 5, 2, 2, WHITE);
        }
        return s;
    }
    let t = &TAILS[p.tail as usize % 3];
    s.put(&Sprite::read(t, colour), 21, 13);
    halves(&mut s, &FACE, 0, 10);
    halves(&mut s, &BODY, 0, 17);
    let ears = match p.mood {
        Mood::Angry | Mood::Hush => &EARS_BACK,
        _ => &EARS,
    };
    if p.ear != 0 && ears == &EARS {
        // One ear down: half a picture with these ears, half with those.
        let (mut up, mut down) = (Sprite::new(26, 10), Sprite::new(26, 10));
        halves(&mut up, &EARS, 0, 0);
        halves(&mut down, &EARS_BACK, 0, 0);
        for y in 0..10 {
            for x in 0..26 {
                let from = if (x < 13) == (p.ear < 0) { &down } else { &up };
                let c = from.at(x, y);
                if c != 0 {
                    s.set(x, y, Rgb(c & 0xFF_FFFF));
                }
            }
        }
    } else {
        halves(&mut s, ears, 0, 0);
    }
    eyes(&mut s, p.mood, p.look as i32);
    // Nose, and what the mouth does.
    s.fill(12, 14, 2, 1, DARK);
    match p.mood {
        Mood::Yawn => {
            s.fill(11, 14, 4, 1, DARK);
            s.fill(12, 13, 2, 1, DARK);
            s.fill(12, 15, 2, 1, Rgb(0xEF8F8F));
        }
        Mood::Wide => s.fill(12, 15, 2, 1, Rgb(0xEF8F8F)),
        Mood::Hush => {
            // A paw in front of the mouth.
            s.fill(11, 13, 4, 1, OUT);
            s.fill(10, 14, 1, 7, OUT);
            s.fill(15, 14, 1, 7, OUT);
            s.fill(11, 14, 4, 7, Rgb(0xF2A25C));
            s.fill(11, 14, 4, 2, CREAM);
        }
        Mood::Cool => {
            s.fill(4, 10, 18, 1, DARK);
            for x in [5, 14] {
                s.fill(x, 11, 7, 2, DARK);
                s.fill(x + 1, 13, 5, 1, DARK);
                s.fill(x + 1, 11, 2, 1, Rgb(0x8A6F9A));
            }
        }
        _ => {}
    }
    let down = if ears == &EARS { 0 } else { -3 };
    match p.wears {
        Wears::Buds => {
            for x in [5, 19] {
                s.fill(x, 9 + down.max(-1), 2, 2, WHITE);
                s.fill(x + if x < 10 { 0 } else { 1 }, 11 + down.max(-1), 1, 3, WHITE);
                s.set(x, 10 + down.max(-1), GREY);
            }
        }
        Wears::Headphones => {
            let band = Rgb(0x6F5A86);
            s.fill(7, 5, 12, 1, band);
            s.fill(5, 6, 3, 1, band);
            s.fill(18, 6, 3, 1, band);
            for x in [2, 21] {
                s.fill(x, 7, 3, 6, OUT);
                s.fill(x + if x < 10 { 0 } else { 1 }, 8, 2, 4, band);
            }
        }
        Wears::Nothing => {}
    }
    s
}

/// Only his face, 26 x 17 dots, for icons.
pub fn head(mood: Mood) -> Sprite {
    let whole = draw(Pose { mood, ..Default::default() });
    let mut s = Sprite::new(26, 17);
    for y in 0..17 {
        for x in 0..26 {
            let c = whole.at(x, y);
            // The tail looks out behind the cheek on the right: leave it out.
            if c != 0 && !(x > 21 && y > 13 || x > 23 && y > 12) {
                s.set(x, y, Rgb(c & 0xFF_FFFF));
            }
        }
    }
    s
}
