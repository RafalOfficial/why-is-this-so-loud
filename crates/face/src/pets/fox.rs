//! The fox: a fennec with ears too big for his head, a cream chest and a tail with its own mind.
use super::{Doing, Drawn, Mood, Pose, Wears, Who, dots::*, memory::Memory};
use kit::Sprite;
use std::{
    f32::consts::{PI, TAU},
    sync::LazyLock,
};

static BOOK: LazyLock<Book> = LazyLock::new(|| Book::read(concat!(include_str!("fox.txt"), include_str!("fox-habits.txt"))));

/// Where his head looks. From the front it's one picture for both sides.
#[derive(Clone, Copy, PartialEq)]
enum View {
    Front,
    Right,
    Left,
}
fn ahead(left: bool) -> View {
    if left { View::Left } else { View::Right }
}

/// His ears are numbers of pictures: 0 pricked up, 1 as he sits, then farther and farther out, 6 flat.
const UP: [usize; 2] = [0, 0];
const FLAT: [usize; 2] = [5, 5];
/// Blown back in the air: the near one and the far one.
const BLOWN: [usize; 2] = [5, 7];

/// Everything about his head.
struct Head {
    x: i32,
    y: i32,
    view: View,
    /// How far the face goes ahead of the head when he looks somewhere.
    face: (i32, i32),
    /// Left and right in the picture. When the head is turned: the near one and the far one.
    ears: [usize; 2],
    /// The ears are heavy: they come later than the head.
    ears_y: [i32; 2],
    eyes: &'static str,
    mouth: &'static str,
    glasses: bool,
    wears: Wears,
    /// Somebody holds him by the fur of his neck.
    scruff: bool,
}
impl Head {
    fn new(p: &Pose, view: View) -> Head {
        let mut h = Head { x: 0, y: 0, view, face: (0, 0), ears: [1, 1], ears_y: [0, 0], eyes: "calm", mouth: "mouth.calm", glasses: false, wears: p.wears, scruff: false };
        h.feel(p.mood);
        h
    }
    /// What a mood does to the face, without any movement.
    fn feel(&mut self, mood: Mood) {
        (self.eyes, self.mouth, self.ears) = match mood {
            Mood::Calm | Mood::Hush => ("calm", "mouth.calm", [1, 1]),
            Mood::Blink => ("blink", "mouth.calm", [1, 1]),
            Mood::Wide => ("wide", "mouth.open", UP),
            Mood::Angry => ("angry", "mouth.angry", FLAT),
            Mood::Happy => ("happy", "mouth.laugh", [2, 2]),
            Mood::Dozing => ("half", "mouth.calm", [3, 3]),
            Mood::Yawn => ("tight", "mouth.yawn", [4, 4]),
            Mood::Asleep => ("shut", "mouth.calm", [3, 3]),
            Mood::Cool => ("calm", "mouth.smile", [2, 2]),
        };
        self.glasses = mood == Mood::Cool;
    }
    /// Puts it on a body, at the place that belongs to this picture.
    fn on(mut self, b: &mut Board, body: &Pic) {
        (self.x, self.y) = (self.x + body.head.0, self.y + body.head.1);
        self.put(b);
    }
    fn put(&self, b: &mut Board) {
        let (l, front) = (self.view == View::Left, self.view == View::Front);
        let (x, y) = (self.x, self.y);
        if self.scruff {
            b.put(BOOK.one(l, "scruff", 0), x, y);
        }
        // The far one first.
        let ears = if front { ["ear.left", "ear.right"] } else { ["ear.near", "ear.far"] };
        for i in [1, 0] {
            b.put(BOOK.one(l, ears[i], self.ears[i]), x, y + self.ears_y[i]);
        }
        b.put(BOOK.one(l, if front { "front" } else { "turn" }, 0), x, y);
        let mut on = |name: &str, x: i32, y: i32| part(b, front, l, name, x, y);
        let (fx, fy) = (x + self.face.0, y + self.face.1);
        if self.wears == Wears::Headphones {
            on("phones", x, y);
        }
        match self.eyes {
            _ if self.glasses => on("glasses", fx, fy),
            "dizzier" => b.put(BOOK.one(l, "front.dizzy", 1), fx, fy),
            eyes => on(eyes, fx, fy),
        }
        let mut on = |name: &str, x: i32, y: i32| part(b, front, l, name, x, y);
        on(self.mouth, fx, fy);
        if self.wears == Wears::Buds {
            on("buds", x, y + self.ears_y[0].max(self.ears_y[1]));
        }
    }
}

/// Something on his face: there is one picture for the front, and one for each side.
fn part(b: &mut Board, front: bool, l: bool, name: &str, x: i32, y: i32) {
    let of = if front { "front." } else { "turn." };
    let mut full = [0; 32];
    let n = of.len() + name.len();
    full[..of.len()].copy_from_slice(of.as_bytes());
    full[of.len()..n].copy_from_slice(name.as_bytes());
    b.put(BOOK.one(l, std::str::from_utf8(&full[..n]).unwrap_or_default(), 0), x, y);
}

pub fn draw(p: &Pose) -> Drawn {
    let mut b = Board::new();
    let resting = matches!(p.doing, Doing::Quiet(_) | Doing::Sleep(_)) || matches!(p.mood, Mood::Dozing | Mood::Yawn | Mood::Asleep);
    let m = Memory::of(Who::Fox, p, resting && matches!(p.doing, Doing::Sit | Doing::Quiet(_) | Doing::Sleep(_)));
    match p.doing {
        Doing::Sleep(s) => sleep(&mut b, p, s),
        Doing::Sit if p.mood == Mood::Asleep => sleep(&mut b, p, if m.mood < 20.0 { m.mood } else { 99.0 }),
        Doing::Sit | Doing::Quiet(_) if m.awake < 0.3 => wakes(&mut b, p, m.awake),
        Doing::Sit | Doing::Quiet(_) => sit(&mut b, p, &m),
        Doing::Leap(k) => leap(&mut b, p, k),
        Doing::Stomp(s) => stomp(&mut b, p, &m, s),
        Doing::Held(swing) => held(&mut b, p, swing),
        Doing::Fall(s) => fall(&mut b, p, s),
        Doing::Land(s) => land(&mut b, p, &m, s),
        Doing::Walk(k) => walk(&mut b, p, k),
        Doing::Habit(n, s) => habit(&mut b, p, &m, n, s),
    }
    b.done()
}

/// Only his head.
pub fn face(mood: Mood) -> Sprite {
    let (mut b, mut h) = (Board::new(), Head::new(&Pose { mood, ..Default::default() }, View::Front));
    h.ears = h.ears.map(|e| e.min(3));
    h.put(&mut b);
    b.window(-18, -20, super::FACE.0, super::FACE.1)
}

/// The same in the size of an icon.
pub fn small_face(shut: bool) -> Sprite {
    let mut b = Board::new();
    Head::new(&Pose { mood: if shut { Mood::Blink } else { Mood::Calm }, ..Default::default() }, View::Front).put(&mut b);
    b.window(-16, -20, 32, 29)
}

/// Sitting, three quarters to one side. When it's quiet, with the tail around his feet.
fn sit(b: &mut Board, p: &Pose, m: &Memory) {
    let (t, l, mood) = (p.t, p.left, p.mood);
    let alive = t > 0.0;
    // In, a moment, and out again. The head follows the chest, and the ears follow the head.
    let long = 3.4 + 0.8 * m.settled;
    let breath = |late: f32| if alive { ((t - late) * TAU / long).sin() } else { -1.0 };
    let chest = if breath(0.0) > 0.55 { 2 } else if breath(0.0) > -0.05 { 1 } else { 0 };
    let up = |late: f32| (breath(late) > 0.3) as i32;
    let mut h = Head::new(p, View::Front);
    h.y = -up(0.28);
    h.ears_y = [up(0.28) - up(0.42); 2];
    let mut tail = ("tail", 0);
    let mut tip = 0;

    // One small thing at a time, at moments that never repeat.
    let calm = matches!(mood, Mood::Calm | Mood::Blink | Mood::Cool);
    let mut look = p.look;
    if alive && calm && m.awake > 1.2 {
        const SLOT: f32 = 2.7;
        let (n, since) = ((t / SLOT) as u32, t % SLOT - 0.35);
        let ear = |s: f32| [1, 3, 4, 2, 0, 2, 1][((s * 22.0) as usize).min(6)];
        match (chance(n, 11) * 12.0) as u32 {
            i @ (0 | 1) if since > 0.0 => h.ears[i as usize] = ear(since),
            // The same ear twice, as if a fly sat on it.
            2 if since > 0.0 => h.ears[(n % 2) as usize] = ear(since % 0.42),
            3..=5 if (0.0..1.3).contains(&since) => {
                tail = ("swish", (since * 10.0) as usize);
                tip = [0, 1, 2, 1, 0, 1, 2, 2, 1][((since * 9.0) as usize).min(8)];
            }
            6 if p.look == (0.0, 0.0) && (0.0..1.7).contains(&since) => {
                // A glance to the side: first the eyes, then the head.
                let side = if (chance(n, 5) > 0.35) != l { 1.0 } else { -1.0 };
                look.0 = if (0.14..1.56).contains(&since) { 0.7 } else { 0.4 } * side;
            }
            7 if (0.0..0.9).contains(&since) => {
                // He smells something.
                h.mouth = if (since * 9.0) as i32 % 2 == 0 { "mouth.small" } else { "mouth.calm" };
                h.y -= 1;
            }
            _ => {}
        }
        if blinks(t) {
            h.eyes = "blink";
        }
    }
    gaze(&mut h, look);

    match mood {
        Mood::Wide => {
            (h.y, h.ears_y) = (-1, [0, 0]);
            tail = ("lash", 0);
        }
        Mood::Angry => {
            h.y = 1;
            tail = ("lash", (t * 9.0) as usize % 8);
        }
        Mood::Happy => {
            // He leans into the hand, and the tail can't hold still.
            h.ears = [2 + ((t * 2.3).sin() > 0.2) as usize, 2 + ((t * 2.3 - 0.9).sin() > 0.2) as usize];
            h.x = ((t * 5.0).sin() * 1.2).round() as i32;
            h.y = -(((t * 5.0 + 0.8).cos() > 0.5) as i32);
            tail = ("wag", (t * 14.0) as usize % 8);
        }
        Mood::Dozing if alive => {
            // His head sinks lower and lower, until he notices it.
            let k = t % 4.6 / 4.6;
            h.y += if k < 0.86 { (k * 5.0) as i32 } else { ((1.0 - k) * 10.0) as i32 };
            h.eyes = if k < 0.3 || k > 0.86 { "half" } else { "shut" };
            if (0.86..0.93).contains(&k) {
                h.ears = [1, 1];
            }
        }
        Mood::Yawn => {
            let s = m.mood;
            if s < 0.25 {
                (h.eyes, h.mouth, h.ears) = ("half", "mouth.small", [2, 2]);
            } else if (1.25..90.0).contains(&s) {
                (h.eyes, h.mouth, h.ears) = ("half", "mouth.calm", [3, 3]);
            } else {
                h.y -= 1 + (s > 0.5) as i32;
            }
        }
        _ => {}
    }

    // Music: the head goes with it, the ears come later, and the tail last. One paw taps on the beat.
    let (nod, before, long_before) = (p.nod, m.nod(0.08), m.nod(0.17));
    let dots = |n: f32| (n * 2.2).round() as i32;
    h.y += dots(nod);
    let lag = (dots(before) - dots(nod)).clamp(-1, 1);
    h.ears_y = h.ears_y.map(|y| y + lag);
    if m.music && calm {
        if before > 0.55 {
            h.ears = h.ears.map(|e| if e < 3 { e + 1 } else { e });
        }
        if tail.0 == "tail" {
            tail = [("tail", 0), ("swish", 0), ("swish", 1)][(long_before * 2.0).round().clamp(0.0, 2.0) as usize];
        }
        // This part of the song is his favourite.
        if sometimes(t, 9.0, 3.2, 21).is_some() && !h.glasses {
            (h.eyes, h.mouth) = ("happy", "mouth.smile");
        }
    }

    if m.settled > 0.0 {
        // The tail comes round, and the paws stand close together.
        let k = m.settled;
        if k < 0.25 {
            b.put(BOOK.one(l, "drop", 0), 0, 0);
            let body = BOOK.one(l, "sit", chest);
            b.put(body, 0, 0);
            return h.on(b, body);
        }
        let body = BOOK.one(l, "quiet", chest);
        b.put(body, 0, 0);
        let round = if k < 0.4 { 0 } else if k < 0.55 { 1 } else if k < 0.7 { 2 } else if k < 0.85 { 5 } else if k < 1.0 { 4 } else { 3 + tip };
        b.put(BOOK.one(l, "round", round), 0, 0);
        return h.on(b, body);
    }
    if mood == Mood::Hush {
        b.put(BOOK.one(l, "tail", 0), 0, 0);
        let body = BOOK.one(l, "hush", 0);
        b.put(body, 0, 0);
        h.ears = FLAT;
        (h.y, h.ears_y) = (0, [0, 0]);
        h.on(b, body);
        // Twice to the mouth, then he holds it there.
        let k = if m.mood < 1.0 { (m.mood * 5.0) as usize % 2 } else { 0 };
        return b.put(BOOK.one(l, "arm", k), 0, 0);
    }
    b.put(BOOK.one(l, tail.0, tail.1), 0, 0);
    let body = BOOK.one(l, "sit", chest);
    b.put(body, 0, 0);
    if m.music && nod < 0.5 {
        b.put(BOOK.one(l, "tap", (nod < 0.2) as usize), 0, 0);
    }
    h.on(b, body);
}

/// His eyes go first, and when that isn't enough, the head turns.
fn gaze(h: &mut Head, (x, y): (f32, f32)) {
    let (far, side) = (x.abs(), x.signum() as i32);
    if far > 0.55 {
        h.view = ahead(x < 0.0);
        if x < 0.0 {
            // The left one in the picture is the far one now.
            h.ears.swap(0, 1);
        }
        h.x += if far > 0.85 { side } else { 0 };
    } else if far > 0.2 {
        h.face.0 = side;
    }
    if y.abs() > 0.35 {
        h.face.1 = y.signum() as i32;
        if y.abs() > 0.75 {
            h.y += y.signum() as i32;
        }
    }
}

/// Every few seconds, sometimes twice.
fn blinks(t: f32) -> bool {
    let n = (t / 3.7) as u32;
    let s = t - n as f32 * 3.7 - 0.6 - chance(n, 3) * 2.4;
    (0.0..0.12).contains(&s) || chance(n, 4) > 0.7 && (0.24..0.34).contains(&s)
}

/// He lies down, curls up, and the tail comes to rest on his nose.
fn sleep(b: &mut Board, p: &Pose, s: f32) {
    let (l, t) = (p.left, p.t);
    if s < 0.5 {
        let low = (s * 7.0) as i32;
        let body = BOOK.one(l, "quiet", 0);
        b.put(body, 0, 0);
        b.put(BOOK.one(l, "round", 3), 0, 0);
        let mut h = Head::new(p, View::Front);
        (h.y, h.eyes, h.mouth, h.ears) = (low, "half", "mouth.calm", [3, 3]);
        return h.on(b, body);
    }
    if s < 1.4 {
        let body = BOOK.one(l, "lie", 0);
        b.put(body, 0, 0);
        let mut h = Head::new(p, ahead(l));
        let down = ease(s, 0.75, 1.25);
        (h.x, h.y) = (if l { -1 } else { 1 } * (down * 1.4) as i32, (down * 7.0).round() as i32);
        (h.eyes, h.mouth) = (if down > 0.4 { "shut" } else { "half" }, "mouth.calm");
        h.ears = if down > 0.6 { [4, 4] } else { [3, 3] };
        return h.on(b, body);
    }
    let alive = t > 0.0;
    let breath = |late: f32| if alive { ((t - late) * TAU / 4.4).sin() } else { -1.0 };
    let u = if breath(0.0) > 0.5 { 2 } else if breath(0.0) > -0.3 { 1 } else { 0 };
    let up = -((breath(0.35) > 0.2) as i32);
    let ears = -((breath(0.6) > 0.2) as i32);
    let body = BOOK.one(l, "curl", u);
    b.put(body, 0, 0);
    let (x, y) = (body.head.0, body.head.1 + up);
    // Now and then one ear hears something.
    let flick = sometimes(t, 6.3, 0.34, 31).map_or(0, |s| [1, 2, 1, 0, 1][((s * 15.0) as usize).min(4)]);
    let other = sometimes(t, 9.1, 0.3, 32).is_some() as usize;
    b.put(BOOK.one(l, "curl.back", other), x, body.head.1 + ears);
    b.put(BOOK.one(l, "curl.up", flick), x, body.head.1 + ears);
    b.put(BOOK.one(l, "curl.head", 0), x, y);
    let tail = if s < 1.55 { 3 } else if s < 1.7 { 2 } else if s < 1.8 { 1 } else { (breath(0.5) > 0.4) as usize };
    b.put(BOOK.one(l, "curl.tail", tail), 0, 0);
}

/// Head up first. What was that?
fn wakes(b: &mut Board, p: &Pose, s: f32) {
    let l = p.left;
    let body = BOOK.one(l, "lie", 0);
    b.put(body, 0, 0);
    let mut h = Head::new(p, ahead(l));
    (h.eyes, h.mouth) = (if s < 0.18 { "half" } else { "blink" }, "mouth.calm");
    h.ears = if s < 0.1 { [3, 3] } else { UP };
    h.y = if s < 0.1 { 2 } else { 0 };
    h.on(b, body);
}

/// Crouch, take off, stretch, and all four feet together at the end.
fn leap(b: &mut Board, p: &Pose, k: f32) {
    let l = p.left;
    let mut h = Head::new(p, ahead(l));
    let (name, n) = if k < 0.07 { ("crouch", 0) } else { ("leap", [0.24, 0.56, 0.80].iter().filter(|a| k >= **a).count()) };
    let body = BOOK.one(l, name, n);
    b.put(body, 0, 0);
    h.ears = match (name, n) {
        ("crouch", _) => [3, 3],
        (_, 0 | 1) => BLOWN,
        _ => UP,
    };
    if name == "crouch" || n == 0 {
        // He has seen it.
        (h.eyes, h.mouth) = if h.eyes == "wide" { ("calm", "mouth.calm") } else { (h.eyes, h.mouth) };
    }
    h.on(b, body);
}

/// He hits the ground with everything he has, and then he tells it what he thinks of it.
fn stomp(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    let l = p.left;
    let mut h = Head::new(p, ahead(l));
    if s < 0.08 {
        let body = BOOK.one(l, "crouch", 0);
        b.put(body, 0, 0);
        (h.y, h.eyes, h.mouth, h.ears) = (2, "tight", "mouth.angry", UP);
        return h.on(b, body);
    }
    if s > 1.25 {
        return sit(b, &Pose { doing: Doing::Sit, mood: if matches!(p.mood, Mood::Calm | Mood::Blink | Mood::Wide) { Mood::Angry } else { p.mood }, ..*p }, m);
    }
    if matches!(p.mood, Mood::Calm | Mood::Blink | Mood::Wide) {
        h.feel(Mood::Angry);
    }
    // Paw up, and down, three times.
    let k = (s - 0.08) % 0.39 / 0.39;
    let n = if s < 0.16 { 2 } else if k < 0.22 { 1 } else if k < 0.55 { 0 } else { 2 };
    let body = BOOK.one(l, "stamp", n);
    b.put(body, 0, 0);
    if (0.55..0.7).contains(&k) {
        h.y = 1;
        h.ears = [4, 4];
    }
    h.on(b, body);
}

/// Somebody has him by the scruff. He knows it from his mother, and hangs still, more or less.
fn held(b: &mut Board, p: &Pose, swing: f32) {
    let n = ((swing.clamp(-1.0, 1.0) + 1.0) * 2.0).round() as usize;
    let body = BOOK.one(false, "held", n);
    b.put(body, 0, 0);
    let mut h = Head::new(p, View::Front);
    h.scruff = true;
    let lean = n as i32 - 2;
    // The ears hang against the swing.
    h.ears = [(4 + lean.signum()).clamp(3, 5) as usize, (4 - lean.signum()).clamp(3, 5) as usize];
    if matches!(p.mood, Mood::Calm | Mood::Blink | Mood::Wide) {
        h.mouth = "mouth.small";
        h.eyes = if sometimes(p.t, 2.1, 0.14, 41).is_some() { "blink" } else if p.mood == Mood::Wide { "wide" } else { "calm" };
    }
    gaze(&mut h, (p.look.0.clamp(-0.5, 0.5), p.look.1));
    h.on(b, body);
}

fn fall(b: &mut Board, p: &Pose, s: f32) {
    let s = s.max(p.t);
    let body = BOOK.one(false, "fall", (s * 11.0) as usize % 2);
    b.put(body, 0, 0);
    let mut h = Head::new(p, View::Front);
    h.ears = UP;
    h.ears_y = [-((s * 11.0) as i32 % 2); 2];
    if matches!(p.mood, Mood::Calm | Mood::Blink) {
        h.feel(Mood::Wide);
    }
    h.on(b, body);
}

/// Down on all fours, up again, and a shake from head to tail.
fn land(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    let l = p.left;
    if s < 0.1 {
        let body = BOOK.one(l, "crouch", 0);
        b.put(body, 0, 0);
        let mut h = Head::new(p, ahead(l));
        (h.y, h.eyes, h.mouth, h.ears) = (1, "tight", "mouth.calm", [5, 5]);
        return h.on(b, body);
    }
    if s > 0.95 || p.t <= 0.0 {
        return sit(b, &Pose { doing: Doing::Sit, ..*p }, m);
    }
    let body = BOOK.one(l, "sit", (s < 0.2) as usize * 2);
    let mut h = Head::new(p, View::Front);
    let shake = (0.45..0.9).contains(&s);
    let n = ((s - 0.45) * 26.0) as i32;
    let tail = if s < 0.2 { ("lash", 1) } else if shake { ("wag", (n * 2) as usize % 8) } else { ("tail", 0) };
    if s < 0.2 {
        (h.y, h.ears) = (-2, [3, 3]);
    } else if s < 0.3 {
        (h.y, h.ears) = (1, UP);
    } else if shake {
        let one = n % 2 == 0;
        h.x = if one { 1 } else { -1 };
        h.ears = if one { [5, 2] } else { [2, 5] };
        h.eyes = "tight";
    }
    b.put(BOOK.one(l, tail.0, tail.1), 0, 0);
    b.put(body, 0, 0);
    h.on(b, body);
}

fn walk(b: &mut Board, p: &Pose, k: f32) {
    let l = p.left;
    let n = (k.rem_euclid(1.0) * 8.0) as usize % 8;
    let body = BOOK.one(l, "walk", n);
    b.put(body, 0, 0);
    let mut h = Head::new(p, ahead(l));
    // The ears bounce after every step.
    h.ears_y = [[0, 1, 0, -1][n % 4]; 2];
    if h.ears == [1, 1] {
        h.ears = [2, 2];
    }
    if p.mood == Mood::Calm && blinks(p.t) {
        h.eyes = "blink";
    }
    h.on(b, body);
}

/// How long each of his habits lasts: he stretches, scratches his ear, digs, pounces on nothing, and chases his tail.
pub const HABITS: [f32; 5] = [2.6, 2.4, 3.0, 3.2, 3.3];

fn habit(b: &mut Board, p: &Pose, m: &Memory, n: u8, s: f32) {
    if s < 0.0 || HABITS.get(n as usize).is_none_or(|long| s >= *long) {
        return sit(b, &Pose { doing: Doing::Sit, ..*p }, m);
    }
    match n {
        0 => stretch(b, p, m, s),
        1 => scratch(b, p, m, s),
        2 => dig(b, p, m, s),
        3 => pounce(b, p, m, s),
        _ => chase(b, p, m, s),
    }
}
/// A body of a habit with his head on it.
fn show(b: &mut Board, l: bool, body: (&str, usize), y: i32, mut h: Head) {
    let body = BOOK.one(l, body.0, body.1);
    b.put(body, 0, y);
    h.y += y;
    h.on(b, body);
}
/// Getting up goes through the knees.
fn rises(b: &mut Board, p: &Pose, l: bool) {
    let mut h = Head::new(p, ahead(l));
    h.ears = [2, 2];
    show(b, l, ("crouch", 0), 0, h);
}
/// Sitting down: a little too far, and back. `s` = since when.
fn settles(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    land(b, &Pose { t: p.t.max(0.1), ..*p }, m, 0.11 + s);
}
/// Sitting there with this face.
fn sits(b: &mut Board, p: &Pose, m: &Memory, mood: Mood, look: (f32, f32)) {
    sit(b, &Pose { doing: Doing::Sit, mood, look, ..*p }, m);
}

fn stretch(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    let l = p.left;
    let mut h = Head::new(p, ahead(l));
    if s < 0.07 {
        return rises(b, p, l);
    }
    if s < 0.2 || (1.35..1.5).contains(&s) || (2.05..2.2).contains(&s) {
        h.eyes = if s > 2.0 { "happy" } else { "half" };
        return show(b, l, ("stand", 0), 0, h);
    }
    if s < 1.35 {
        // As long as he gets, and a yawn in the middle of it.
        let wide = (0.35..1.15).contains(&s);
        (h.eyes, h.mouth) = ("tight", if wide { "mouth.yawn" } else { "mouth.small" });
        h.ears = if wide { [4, 4] } else { [3, 3] };
        h.y = -((0.6..0.95).contains(&s) as i32);
        let way = s < 0.28 || s > 1.27;
        return show(b, l, ("bow", if way { 2 } else { (s * 5.0) as usize % 2 }), 0, h);
    }
    if s < 2.05 {
        (h.eyes, h.ears) = ("shut", [3, 3]);
        h.y = -((1.65..1.95).contains(&s) as i32);
        return show(b, l, ("forward", 0), 0, h);
    }
    if s < 2.38 {
        return settles(b, p, m, s - 2.2);
    }
    sits(b, p, m, Mood::Happy, (0.0, 0.0));
}

fn scratch(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    let l = p.left;
    if s < 0.3 {
        // Something itches.
        let body = BOOK.one(l, "sit", 0);
        b.put(BOOK.one(l, "tail", 0), 0, 0);
        b.put(body, 0, 0);
        let mut h = Head::new(p, View::Front);
        h.ears[l as usize] = [1, 4, 2][(s * 10.0) as usize % 3];
        if s > 0.2 {
            // The head comes down to where a hind leg can reach it.
            (h.x, h.y, h.eyes) = (if l { 1 } else { -1 }, 3, "half");
        }
        return h.on(b, body);
    }
    if s < 1.75 {
        let k = (s * 22.0) as usize % 2;
        b.put(BOOK.one(l, "wag", (s * 9.0) as usize % 8), 0, 0);
        let body = BOOK.one(l, "sit", 0);
        b.put(body, 0, 0);
        let mut h = Head::new(p, View::Front);
        (h.x, h.y) = (if l { 2 } else { -2 }, 5 + k as i32);
        (h.eyes, h.mouth) = ("happy", if (s * 3.0) as i32 % 2 == 0 { "mouth.smile" } else { "mouth.laugh" });
        h.ears[l as usize] = [6, 5][k];
        h.on(b, body);
        return b.put(BOOK.one(l, "scratch", k), 0, 0);
    }
    // And a shake.
    land(b, &Pose { t: p.t.max(0.1), ..*p }, m, 0.45 + (s - 1.75) * 0.7);
}

fn dig(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    let l = p.left;
    let back = if l { 1 } else { -1 };
    let mut h = Head::new(p, ahead(l));
    h.ears = UP;
    // What he has dug out lies behind him.
    let heap = ((s - 0.7) * 5.0).clamp(0.0, 6.0) as i32;
    for i in 0..heap {
        for j in 0..=(heap - i) / 3 {
            b.dot(back * (17 + i), -2 - j, if j == 0 { b'V' } else { b'U' });
        }
    }
    if s < 0.07 {
        return rises(b, p, l);
    }
    if s < 0.35 {
        h.y = 3;
        h.face.1 = 1;
        return show(b, l, ("stand", 0), 0, h);
    }
    if s < 2.05 {
        for i in 0..14 {
            let a = s - 0.4 - i as f32 * 0.036;
            if a > 0.0 && s - a % 0.5 < 1.95 {
                let (n, a) = ((a / 0.5) as u32 * 16 + i, a % 0.5);
                let x = 4.0 - a * (44.0 + 36.0 * chance(n, 71));
                let y = -3.0 - (a / 0.5 * PI).sin() * (6.0 + 13.0 * chance(n, 72));
                for d in 0..=(i % 3 > 0) as i32 {
                    b.dot(-back * x as i32 + d, y as i32, [b'c', b'U', b'V'][i as usize % 3]);
                }
            }
        }
        let k = (s * 15.0) as usize % 4;
        h.eyes = if (s * 1.5) as i32 % 2 == 0 { "calm" } else { "happy" };
        return show(b, l, ("dig", k), 0, h);
    }
    if s < 2.45 {
        // Is it there?
        (h.y, h.face.1) = (3, 1);
        h.ears = [2, 0];
        return show(b, l, ("dig", 3), 0, h);
    }
    if s < 2.65 {
        return settles(b, p, m, s - 2.45);
    }
    sits(b, p, m, if s < 2.75 { Mood::Blink } else { Mood::Calm }, (0.0, 0.0));
}

fn pounce(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    let l = p.left;
    let way = if l { -1 } else { 1 };
    if s < 0.45 {
        return sits(b, p, m, Mood::Calm, (0.7 * way as f32, 0.6));
    }
    let mut h = Head::new(p, ahead(l));
    h.ears = UP;
    if s < 1.05 {
        // The hind part can hardly wait.
        let body = BOOK.one(l, "crouch", 0);
        b.put(body, ((s * 18.0) as i32 % 2) * way, 0);
        (h.y, h.face.1) = (2, 1);
        return h.on(b, body);
    }
    if s < 1.65 {
        // Up, a moment of stretching, and then nose first and faster and faster.
        let u = (s - 1.05) / 0.6;
        if u < 0.4 {
            h.ears = BLOWN;
            let up = if u < 0.2 { u * 30.0 } else { 4.0 + (u - 0.2) * 40.0 };
            return show(b, l, ("leap", (u >= 0.2) as usize), -up as i32, h);
        }
        let v = (u - 0.4) / 0.6;
        h.face.1 = 1;
        return show(b, l, ("dive", 0), (v * v * 14.0 - 12.0) as i32, h);
    }
    if s < 1.8 {
        let a = (s - 1.65) * 60.0;
        for i in 0..4 {
            for side in [-1, 1] {
                b.dot(way * 12 + side * (5 + a as i32 + i * 2), -1 - i % 3, if i % 2 == 0 { b'b' } else { b'c' });
            }
        }
        (h.y, h.eyes) = (3, "tight");
        return show(b, l, ("crouch", 0), 0, h);
    }
    if s < 2.35 {
        // Under this paw? Under that one?
        (h.y, h.face.1) = (3, 1);
        h.face.0 = if s < 2.08 { -1 } else { 1 };
        h.ears = [2, 1];
        return show(b, l, ("crouch", 0), 0, h);
    }
    if s < 2.55 {
        return settles(b, p, m, s - 2.35);
    }
    sits(b, p, m, if (2.75..2.87).contains(&s) { Mood::Blink } else { Mood::Calm }, (0.0, 0.0));
}

fn chase(b: &mut Board, p: &Pose, m: &Memory, s: f32) {
    let l = p.left;
    if s < 0.35 {
        // Somebody is there behind him.
        return sits(b, p, m, Mood::Calm, (if l { 0.7 } else { -0.7 }, 0.3));
    }
    if s < 2.05 {
        // Round and round. From the side he bends, from behind there is only fur.
        let k = ((s - 0.35) * 13.0) as usize % 4;
        let side = if k == 0 { l } else { !l };
        let mut h = Head::new(p, if k == 1 || k == 3 { View::Front } else { ahead(!side) });
        (h.mouth, h.ears) = ("mouth.open", [3, 3]);
        return match k {
            1 => show(b, l, ("turned.front", 0), 0, h),
            3 => {
                let body = BOOK.one(l, "turned.back", 0);
                b.put(body, 0, 0);
                b.put(BOOK.one(l, "head.back", 0), body.head.0, body.head.1);
            }
            _ => show(b, side, ("bend", 0), 0, h),
        };
    }
    if s < 2.85 {
        // The desert goes on turning.
        let a = (s - 2.05) * 9.0;
        let mut h = Head::new(p, View::Front);
        (h.x, h.y) = ((a.sin() * 1.6).round() as i32, (a.cos() * 1.2).round() as i32);
        (h.eyes, h.mouth) = (if (s * 10.0) as i32 % 2 == 0 { "dizzy" } else { "dizzier" }, "mouth.small");
        h.ears = if a.sin() > 0.0 { [2, 4] } else { [4, 2] };
        b.put(BOOK.one(l, "tail", 0), 0, 0);
        return show(b, l, ("sit", 0), 0, h);
    }
    land(b, &Pose { t: p.t.max(0.1), ..*p }, m, 0.45 + (s - 2.85));
}
