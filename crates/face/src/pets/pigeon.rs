//! The pigeon: a street pigeon with attitude, sometimes with sunglasses.
use super::{Doing, Drawn, Mood, Pose, Wears, Who, dots::*, memory::Memory};
use kit::Sprite;
use std::{
    f32::consts::{PI, TAU},
    sync::LazyLock,
};

static BOOK: LazyLock<Book> = LazyLock::new(|| Book::read(concat!(include_str!("pigeon.txt"), include_str!("pigeon-habits.txt"))));
/// Pictures of the body by how far the neck reaches: 0 is far back, 8 far in front. This is how it stands.
const NECK: i32 = 3;
/// A long neck: what was that?
const TALL: i32 = 9;

struct Head {
    x: i32,
    y: i32,
    left: bool,
    eye: &'static str,
    open: bool,
    /// The beak points at the ground.
    down: bool,
    glasses: bool,
    wears: Wears,
}
impl Head {
    fn new(p: &Pose, glasses: bool) -> Head {
        let (eye, open) = match p.mood {
            Mood::Calm | Mood::Cool | Mood::Hush => ("eye.calm", false),
            Mood::Blink | Mood::Asleep => ("eye.shut", false),
            Mood::Wide => ("eye.wide", true),
            Mood::Angry => ("eye.angry", false),
            Mood::Happy => ("eye.happy", false),
            Mood::Dozing => ("eye.half", false),
            Mood::Yawn => ("eye.tight", true),
        };
        Head { x: 0, y: 0, left: p.left, eye, open, down: false, glasses: glasses || p.mood == Mood::Cool, wears: p.wears }
    }
    fn on(&self, b: &mut Board, body: &Pic, left: bool) {
        // It can look back over its shoulder: then the head is the one for the other side.
        let back = if self.left == left { 0 } else if left { -6 } else { 6 };
        let (x, y) = (self.x + body.head.0 + back, self.y + body.head.1);
        let mut on = |name: &str| b.put(BOOK.one(self.left, name, 0), x, y);
        on(if self.down { "head.down" } else { "head" });
        if self.open {
            on("open");
        }
        if !self.glasses {
            on(self.eye);
        }
        match self.wears {
            Wears::Headphones => on("phones"),
            Wears::Buds => on("buds"),
            Wears::Nothing => {}
        }
        if self.glasses {
            on("glasses");
        }
    }
}

pub fn draw(p: &Pose, glasses: bool) -> Drawn {
    let mut b = Board::new();
    let resting = matches!(p.doing, Doing::Quiet(_) | Doing::Sleep(_)) || matches!(p.mood, Mood::Dozing | Mood::Yawn | Mood::Asleep | Mood::Cool);
    let m = Memory::of(Who::Pigeon, p, resting && matches!(p.doing, Doing::Sit | Doing::Quiet(_) | Doing::Sleep(_)));
    let h = Head::new(p, glasses);
    match p.doing {
        Doing::Sleep(s) => sleep(&mut b, p, h, s),
        Doing::Sit if p.mood == Mood::Asleep => sleep(&mut b, p, h, if m.mood < 20.0 { m.mood } else { 99.0 }),
        Doing::Sit | Doing::Quiet(_) => stand(&mut b, p, h, &m),
        Doing::Leap(k) => leap(&mut b, p, h, k),
        Doing::Stomp(s) => stomp(&mut b, p, h, &m, s),
        Doing::Held(swing) => held(&mut b, p, h, swing),
        Doing::Fall(s) => fall(&mut b, p, h, s),
        Doing::Land(s) => land(&mut b, p, h, &m, s),
        Doing::Walk(k) => walk(&mut b, p, h, k),
        Doing::Habit(n, s) => habit(&mut b, p, h, &m, n, s),
    }
    b.done()
}

/// It stands there and has seen everything already.
fn stand(b: &mut Board, p: &Pose, mut h: Head, m: &Memory) {
    let (t, l) = (p.t, p.left);
    let alive = t > 0.0;
    let one = |name: &str, n: usize| BOOK.one(l, name, n);
    let breath = alive && (t * TAU / 3.0).sin() > 0.35;
    let (mut neck, mut tail) = (NECK, 0);

    let calm = matches!(p.mood, Mood::Calm | Mood::Blink | Mood::Cool);
    if alive && calm {
        // A pigeon's head never glides: it's here, and then it's there.
        let n = (t / 0.85) as u32;
        neck += [0, 0, 1, 0, -1, 0, 1, 0][(chance(n, 61) * 8.0) as usize];
        h.y -= (chance(n, 62) > 0.8) as i32;
        if p.look == (0.0, 0.0) && chance((t / 3.4) as u32, 63) > 0.84 {
            h.left = !l;
        }
        if sometimes(t, 5.2, 0.4, 64).is_some_and(|s| (s * 8.0) as i32 % 2 == 0) {
            tail = -1;
        }
        if sometimes(t, 2.9, 0.12, 65).is_some() {
            h.eye = "eye.shut";
        }
    }
    let (x, y) = p.look;
    if x.abs() > 0.4 {
        h.left = x < 0.0;
        neck += if h.left == l { 1 } else { -1 };
    }
    if y.abs() > 0.4 {
        h.y += y.signum() as i32;
    }

    // Music: the whole neck goes with it, and the tail comes later.
    let forward = (p.nod * 3.6).round() as i32;
    neck += forward;
    h.y += (p.nod * 2.0).round() as i32;
    if m.music && m.nod(0.16) > 0.5 {
        tail = -1;
    }

    if m.settled > 0.0 {
        // Down on its feet, feathers a little up.
        let k = m.settled;
        let body = if k < 0.4 { one("crouch", 0) } else { one("rest", breath as usize) };
        b.put(body, 0, 0);
        if p.mood == Mood::Dozing && alive {
            let k = t % 4.2 / 4.2;
            h.y += if k < 0.86 { (k * 3.6) as i32 } else { 0 };
            h.eye = if (0.3..0.86).contains(&k) { "eye.shut" } else { "eye.half" };
        }
        if p.mood == Mood::Yawn && !(0.25..1.3).contains(&m.mood) && m.mood < 90.0 {
            (h.eye, h.open) = ("eye.half", false);
        }
        h.y += (p.nod * 0.6).round() as i32;
        return h.on(b, body, l);
    }

    match p.mood {
        Mood::Angry => {
            // Wings up: come here if you dare.
            let k = (t * 5.0) as i32;
            let body = one("threat", (k % 4 == 3) as usize);
            b.put(one("legs", 0), 0, 0);
            b.put(body, 0, 0);
            h.open = k % 4 < 2;
            h.y += (k % 4 == 0) as i32;
            return h.on(b, body, l);
        }
        Mood::Wide => neck = TALL,
        Mood::Happy => {
            // It coos: the neck swells, and it steps from one foot to the other.
            let k = (t * 5.2).sin();
            neck = NECK + (k * 1.3).round() as i32;
            h.y += (k.abs() > 0.8) as i32;
            tail = if (t * 5.2 - 1.0).sin() > 0.0 { -1 } else { 0 };
        }
        _ => {}
    }
    let body = if neck == NECK && breath { one("breath", 0) } else { one("body", if neck == TALL { TALL } else { neck.clamp(0, 8) } as usize) };
    b.put(one("tail", 0), 0, tail);
    b.put(one("legs", 0), 0, 0);
    b.put(body, 0, 0);
    h.on(b, body, l);
    if p.mood == Mood::Hush {
        let k = if m.mood < 1.0 { (m.mood * 5.0) as usize % 2 } else { 0 };
        b.put(one("hush", k), 0, 0);
    }
}

/// Down, feathers up, the neck away, and gone.
fn sleep(b: &mut Board, p: &Pose, mut h: Head, s: f32) {
    let (l, t) = (p.left, p.t);
    let breath = if t > 0.0 { (t * TAU / 4.0).sin() } else { -1.0 };
    let (name, n, eye) = if s < 0.35 {
        ("rest", 0, "eye.half")
    } else if s < 0.8 {
        ("rest", 1, "eye.shut")
    } else if s < 1.0 {
        ("ball", 2, "eye.shut")
    } else {
        ("ball", if breath > 0.5 { 2 } else if breath > -0.3 { 1 } else { 0 }, "eye.shut")
    };
    let body = BOOK.one(l, name, n);
    b.put(body, 0, 0);
    (h.eye, h.open) = (eye, false);
    if name == "rest" {
        h.y += (s * 5.0) as i32;
    } else {
        h.y -= ((t - 0.4) * TAU / 4.0).sin().max(0.0).round() as i32 * (t > 0.0) as i32;
        // One eye opens for a moment: is anybody there?
        if sometimes(t, 11.0, 0.7, 66).is_some() {
            h.eye = "eye.half";
        }
    }
    h.on(b, body, l);
}

fn leap(b: &mut Board, p: &Pose, mut h: Head, k: f32) {
    let l = p.left;
    let body = if k < 0.07 {
        BOOK.one(l, "crouch", 0)
    } else if k < 0.8 {
        // Two beats on the way.
        BOOK.one(l, "beat", ((k - 0.07) / 0.73 * 16.0) as usize % 8)
    } else {
        BOOK.one(l, "reach", 0)
    };
    b.put(body, 0, 0);
    if k < 0.07 && h.eye == "eye.wide" {
        (h.eye, h.open) = ("eye.calm", false);
    }
    h.on(b, body, l);
}

fn stomp(b: &mut Board, p: &Pose, mut h: Head, m: &Memory, s: f32) {
    let l = p.left;
    if matches!(p.mood, Mood::Calm | Mood::Blink | Mood::Wide) {
        h.eye = "eye.angry";
    }
    if s < 0.09 {
        let body = BOOK.one(l, "crouch", 0);
        b.put(body, 0, 0);
        (h.y, h.eye, h.open) = (1, "eye.tight", false);
        return h.on(b, body, l);
    }
    if s > 1.3 {
        let mood = if matches!(p.mood, Mood::Calm | Mood::Blink | Mood::Wide) { Mood::Angry } else { p.mood };
        return stand(b, &Pose { doing: Doing::Sit, mood, ..*p }, h, m);
    }
    // One foot after the other, as hard as pink feet can.
    let k = ((s - 0.09) * 11.0) as usize;
    b.put(BOOK.one(l, "step", [2, 0, 6, 4][k % 4]), 0, 0);
    let body = BOOK.one(l, "threat", k / 2 % 2);
    let y = [-1, 0][k % 2];
    b.put(body, 0, y);
    h.y += y + (k % 2) as i32;
    h.open = k % 2 == 1;
    h.on(b, body, l);
}

fn held(b: &mut Board, p: &Pose, mut h: Head, swing: f32) {
    let body = BOOK.one(p.left, "held", ((swing.clamp(-1.0, 1.0) + 1.0) * 2.0).round() as usize);
    b.put(body, 0, 0);
    if matches!(p.mood, Mood::Calm | Mood::Blink | Mood::Wide) {
        // It's more offended than afraid.
        h.open = sometimes(p.t, 1.7, 0.3, 67).is_some();
        h.eye = if sometimes(p.t, 2.3, 0.13, 68).is_some() { "eye.shut" } else if p.mood == Mood::Wide { "eye.wide" } else { "eye.half" };
    }
    h.on(b, body, p.left);
}

fn fall(b: &mut Board, p: &Pose, mut h: Head, s: f32) {
    let body = BOOK.one(p.left, "beat", (s.max(p.t) * 34.0) as usize % 8);
    b.put(body, 0, 0);
    if matches!(p.mood, Mood::Calm | Mood::Blink) {
        (h.eye, h.open) = ("eye.wide", true);
    }
    // It loses a feather or two.
    for i in 0..3 {
        let a = s - 0.12 * i as f32;
        if a > 0.0 {
            let x = -12 + 9 * i + ((a * 7.0 + i as f32).sin() * 3.0) as i32;
            for d in 0..2 {
                b.dot(x + d, -34 - (a * 26.0) as i32, b'i');
            }
        }
    }
    h.on(b, body, p.left);
}

fn land(b: &mut Board, p: &Pose, mut h: Head, m: &Memory, s: f32) {
    let l = p.left;
    if s < 0.1 {
        let body = BOOK.one(l, "crouch", 0);
        b.put(body, 0, 0);
        h.y += 1;
        h.eye = "eye.shut";
        return h.on(b, body, l);
    }
    if s < 0.28 {
        // The wings need a moment to find their place.
        let body = BOOK.one(l, "threat", 1);
        b.put(BOOK.one(l, "legs", 0), 0, 0);
        b.put(body, 0, 0);
        return h.on(b, body, l);
    }
    if (0.4..0.85).contains(&s) && p.t > 0.0 {
        // A shake, and every feather lies right again.
        let k = ((s - 0.4) * 24.0) as i32 % 2;
        b.put(BOOK.one(l, "tail", 0), 0, -k);
        b.put(BOOK.one(l, "legs", 0), 0, 0);
        let body = if k == 0 { BOOK.one(l, "breath", 0) } else { BOOK.one(l, "body", 2) };
        b.put(body, 0, 0);
        h.eye = "eye.shut";
        return h.on(b, body, l);
    }
    stand(b, &Pose { doing: Doing::Sit, ..*p }, h, m);
}

/// The head stays where it is while the body walks on, and then it's in front again.
fn walk(b: &mut Board, p: &Pose, h: Head, k: f32) {
    let l = p.left;
    let k = k.rem_euclid(1.0);
    let u = (k * 2.0 + 0.1) % 1.0;
    let far = if u < 0.25 { -3.0 + u / 0.25 * 8.0 } else { 5.0 - (u - 0.25) / 0.75 * 8.0 };
    let body = BOOK.one(l, "body", (NECK + far.round() as i32).clamp(0, 8) as usize);
    let up = -(((k * 2.0) % 1.0 > 0.3 && (k * 2.0) % 1.0 < 0.75) as i32);
    b.put(BOOK.one(l, "tail", 0), 0, up + (u < 0.3) as i32);
    b.put(BOOK.one(l, "step", (k * 8.0) as usize % 8), 0, 0);
    b.put(body, 0, up);
    Head { y: h.y + up, ..h }.on(b, body, l);
}

/// Only its head, and a bit of the neck that shimmers so nicely.
pub fn face(mood: Mood, glasses: bool) -> Sprite {
    let (mut b, h) = (Board::new(), Head::new(&Pose { mood, ..Default::default() }, glasses));
    let bust = BOOK.one(false, "bust", 0);
    b.put(bust, 0, 0);
    h.on(&mut b, bust, false);
    b.window(-15, -50, super::FACE.0, super::FACE.1)
}

fn small(name: &str, n: usize, left: bool) -> Drawn {
    let mut b = Board::new();
    b.put(BOOK.one(left, name, n), 0, 0);
    b.done()
}
pub fn flying(t: f32, left: bool) -> Drawn {
    // A few beats, then it sails for a moment.
    let beat = t * 4.2;
    let mut d = small("fly", if beat % 7.0 > 5.6 { 8 } else { (beat * 8.0) as usize % 8 }, left);
    // Its feet are drawn in: they would be here.
    d.foot += 4;
    d
}
pub fn perched(left: bool) -> Drawn {
    small("perched", 0, left)
}
pub fn feather(t: f32) -> Drawn {
    small("feather", if t <= 0.0 { 0 } else { 1 + (t * 0.96 + 0.25) as usize % 2 }, false)
}

/// How long each of its habits lasts: it pecks, preens itself, puffs up, turns around for everybody to see, and walks backwards.
pub const HABITS: [f32; 5] = [2.3, 2.7, 2.3, 3.6, 3.5];

fn habit(b: &mut Board, p: &Pose, h: Head, m: &Memory, n: u8, s: f32) {
    let still = Pose { doing: Doing::Sit, ..*p };
    if s < 0.0 || HABITS.get(n as usize).is_none_or(|long| s >= *long) {
        return stand(b, &still, h, m);
    }
    match n {
        0 => peck(b, &still, h, m, s),
        1 => preen(b, &still, h, m, s),
        2 => puff(b, &still, h, s),
        3 => turn(b, &still, h, s),
        _ => backwards(b, &still, h, s),
    }
}

fn peck(b: &mut Board, p: &Pose, mut h: Head, m: &Memory, s: f32) {
    let l = p.left;
    // Down, three times on the same crumb, and up again.
    let k = if s < 0.15 { 0 } else if s < 0.28 { 1 } else if s < 1.6 { [2, 2, 1, 2, 2, 1, 1, 1][((s - 0.28) * 14.0) as usize % 8] } else if s < 1.75 { 1 } else if s < 1.9 { 0 } else { 9 };
    if k == 9 {
        // It goes down.
        h.y = if s < 2.05 { -1 } else { 0 };
        return stand(b, p, h, m);
    }
    let body = BOOK.one(l, "peck", k);
    b.put(body, 0, 0);
    let way = if l { -1 } else { 1 };
    if (0.4..1.7).contains(&s) {
        for i in 0..3 {
            let a = (s - 0.35 - i as f32 * 0.05) % 0.57 / 0.4;
            if a < 1.0 {
                b.dot(way * (20 + i + (a * 5.0) as i32), -1 - ((a * PI).sin() * (4 + i) as f32) as i32, if i == 1 { b'b' } else { b'c' });
            }
        }
    }
    // The tip of the beak touches the ground, and doesn't go through it.
    (h.down, h.y) = (k > 0, -((k == 2) as i32));
    if k == 2 && s % 0.57 > 0.4 {
        h.eye = "eye.shut";
    }
    h.on(b, body, l);
}

/// One feather lies wrong, somewhere on its back.
fn preen(b: &mut Board, p: &Pose, mut h: Head, m: &Memory, s: f32) {
    let l = p.left;
    if s < 0.24 {
        // It looks back, and the neck goes with it.
        h.left = !l;
        let body = BOOK.one(l, "body", if s < 0.14 { NECK as usize } else { 0 });
        b.put(BOOK.one(l, "tail", 0), 0, 0);
        b.put(BOOK.one(l, "legs", 0), 0, 0);
        b.put(body, 0, 0);
        h.y += 2 * (s >= 0.14) as i32;
        return h.on(b, body, l);
    }
    if s < 1.75 {
        let body = BOOK.one(l, "preen", 0);
        b.put(body, 0, 0);
        h.left = !l;
        let k = (s * 11.0) as i32;
        h.y += [0, 1, 0, 1, 1, 2, 1, 0][k as usize % 8];
        h.x += if l { 1 } else { -1 } * [0, 0, 1, 1, 2, 1, 0, 0][k as usize % 8];
        h.eye = "eye.half";
        return h.on(b, body, l);
    }
    // There it goes.
    let a = s - 1.75;
    let way = if l { 1 } else { -1 };
    let (x, y) = (way * (10 + (a * 16.0) as i32) + ((a * 9.0).sin() * 2.0) as i32, -30 - ((a * 3.0).min(TAU / 4.0).sin() * 8.0 - a * a * 9.0) as i32);
    for d in 0..3 {
        b.dot(x + d, y - (d == 2) as i32, if d == 0 { b'h' } else { b'i' });
    }
    land(b, p, h, m, 0.4 + (s - 1.75) * 0.6);
}

fn puff(b: &mut Board, p: &Pose, mut h: Head, s: f32) {
    let l = p.left;
    let n = if s < 0.12 || (1.5..1.62).contains(&s) { 0 } else if s < 1.5 { 1 } else { 2 };
    if n == 2 {
        // And now as thin as it can be, as if nothing had happened.
        h.eye = if s < 1.95 { "eye.wide" } else { "eye.calm" };
        let body = BOOK.one(l, "body", if s < 1.95 { TALL as usize } else { NECK as usize });
        b.put(BOOK.one(l, "tail", 0), 0, 0);
        b.put(BOOK.one(l, "legs", 0), 0, 0);
        b.put(body, 0, 0);
        return h.on(b, body, l);
    }
    let shake = (0.55..1.25).contains(&s);
    let x = if shake { [-1, 1][(s * 24.0) as usize % 2] } else { 0 };
    let body = BOOK.one(l, "puff", n);
    b.put(body, x, 0);
    if shake {
        h.eye = "eye.shut";
        for i in 0..5 {
            let a = s - 0.55 - i as f32 * 0.12;
            if a > 0.0 {
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let (x, y) = ((side * (12.0 + a * 24.0)) as i32, (-24.0 - a * 20.0 + a * a * 44.0) as i32);
                b.dot(x, y, b'i');
                b.dot(x + 1, y, b'h');
            }
        }
    }
    h.x += x;
    h.on(b, body, l);
}

/// It turns around slowly, so that everybody can see everything. In the middle it looks at you.
fn turn(b: &mut Board, p: &Pose, mut h: Head, s: f32) {
    let front = (0.75..1.2).contains(&s) || (1.95..2.85).contains(&s);
    if front {
        b.put(BOOK.one(false, "turned", 0), 0, 0);
        let y = (s * 3.0) as i32 % 2;
        b.put(BOOK.one(false, "turned.head", 0), 0, y * (s < 1.5) as i32);
        let y = y * (s < 1.5) as i32;
        let shut = (0.92..1.02).contains(&s) || (2.3..2.42).contains(&s) || (2.54..2.62).contains(&s);
        return b.put(BOOK.one(false, if h.glasses { "turned.glasses" } else if shut { "turned.shut" } else { "turned.open" }, 0), 0, y);
    }
    let l = p.left != (1.2..1.95).contains(&s);
    // Every step is a bow.
    let k = (s * 9.0) as usize % 4;
    let body = BOOK.one(l, "body", if s > 3.2 { TALL as usize } else { [4, 5, 7, 5][k] });
    b.put(BOOK.one(l, "tail", 0), 0, [0, 0, -1, -1][k]);
    b.put(BOOK.one(l, "step", if s > 3.2 { 0 } else { (s * 9.0) as usize % 8 }), 0, 0);
    b.put(body, 0, 0);
    h.left = l;
    h.y += [0, 1, 2, 1][k] * (s < 3.2) as i32;
    if k == 2 && s < 3.2 {
        h.eye = "eye.happy";
    }
    h.on(b, body, l);
}

/// The feet walk to the front, and it goes to the back. Nobody knows how it does that.
fn backwards(b: &mut Board, p: &Pose, mut h: Head, s: f32) {
    let l = p.left;
    let way = if l { 1 } else { -1 };
    let (x, k, neck) = if s < 0.2 {
        (0.0, 0.0, 0.0)
    } else if s < 2.0 {
        let k = (s - 0.2) * 1.45;
        (k * 5.4, k, ((k * 2.0 * TAU).sin() * 2.4).round())
    } else if s < 2.35 {
        (14.1, 0.0, 6.0)
    } else {
        let u = (s - 2.35) / 1.15;
        let k = u * 2.0;
        (14.1 * (1.0 - u), k, 2.0 - ((k * 2.0) % 1.0) * 5.0)
    };
    let x = way * x.round() as i32;
    let body = BOOK.one(l, "body", if neck > 5.0 { TALL as usize } else { (NECK + neck as i32).clamp(0, 8) as usize });
    let up = -(((k * 2.0) % 1.0 > 0.5) as i32);
    b.put(BOOK.one(l, "tail", 0), x, up);
    b.put(BOOK.one(l, "step", (k * 8.0) as usize % 8), x, 0);
    b.put(body, x, up);
    h.x += x;
    h.y += up;
    if s < 2.0 && s > 0.2 {
        h.eye = "eye.half";
    }
    h.on(b, body, l);
}
