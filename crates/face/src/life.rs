//! Small things that happen in the desert now and then: one at a time, rarely, and never in front of him. In fine dots.
use crate::land::{Orb, chance, tones};
use kit::{Rgb, Sprite};

/// How long the longest of them takes, in seconds.
const LONGEST: f32 = 7.0;

/// When something happens, and what. It only counts: what one sees depends on day and night, and on whether programs play.
#[derive(Clone, Copy, Debug)]
pub struct Life {
    /// Seconds until the next one begins. Below 0 it's there, since so many seconds.
    wait: f32,
    count: i32,
}
impl Default for Life {
    fn default() -> Self {
        Life { wait: 14.0, count: 0 }
    }
}
impl Life {
    pub fn step(&mut self, dt: f32) {
        self.wait -= dt;
        if self.wait < -LONGEST {
            self.count += 1;
            self.wait = 30.0 + 45.0 * chance(self.count, 77);
        }
    }
    /// Seconds since something began, and its number.
    fn now(&self) -> Option<(f32, i32)> {
        (self.wait < 0.0).then_some((-self.wait, self.count))
    }
    /// For pictures: number `count`, so many seconds after it began.
    pub fn at(count: i32, since: f32) -> Life {
        Life { wait: -since, count }
    }

    /// What is in the sky, behind everything else.
    pub fn sky(&self, s: &mut Sprite, orb: Orb, horizon: i32, night: bool) {
        let Some((t, n)) = self.now() else { return };
        if night && n % 3 != 2 {
            shooting_star(s, t, n, horizon);
        } else if night {
            moth(s, t, orb);
        }
    }
    /// What is on the ground, when nobody plays anything.
    pub fn ground(&self, s: &mut Sprite, night: bool) {
        let Some((t, n)) = self.now().filter(|_| !night) else { return };
        match n % 3 {
            0 => tumbleweed(s, t, n),
            1 => lizard(s, t),
            _ => drift(s, t),
        }
    }
}

fn back(s: &Sprite, x: i32, y: i32) -> Rgb {
    Rgb(s.at(x, y) & 0xFF_FFFF)
}

/// It falls to the lower left, and its tail goes out behind it.
fn shooting_star(s: &mut Sprite, t: f32, n: i32, horizon: i32) {
    let k = t / 0.75;
    if k > 1.35 {
        return;
    }
    let from = (s.w as f32 * (0.34 + 0.30 * chance(n, 1)), 4.0 + horizon as f32 * 0.16 * chance(n, 2));
    let white = tones(true).light[2];
    for i in 0..26 {
        // The tail comes later, and is still there for a moment when the star has gone.
        let at = k - i as f32 * 0.016;
        if !(0.0..1.0).contains(&at) {
            continue;
        }
        let (x, y) = ((from.0 - at * 62.0).round() as i32, (from.1 + at * 27.0).round() as i32);
        let light = (1.0 - i as f32 / 26.0).powf(1.6) * (1.0 - (at - 0.55).max(0.0) * 1.6);
        let c = back(s, x, y).mix(white, light.clamp(0.0, 1.0));
        s.set(x, y, c);
        if i == 0 && k < 0.8 {
            for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let c = back(s, x + a, y + b).mix(white, 0.35);
                s.set(x + a, y + b, c);
            }
        }
    }
}

/// It comes from the right edge, flutters around the moon, and leaves again.
fn moth(s: &mut Sprite, t: f32, orb: Orb) {
    let k = (t / 6.5).min(1.0);
    if k >= 1.0 {
        return;
    }
    let near = (k * std::f32::consts::PI).sin().powf(0.6);
    let r = orb.r as f32;
    let (ax, ay) = (orb.x as f32 - r * 1.3 * (t * 1.15).cos(), orb.y as f32 + r * 0.9 + r * 0.6 * (t * 1.9).sin());
    let away = s.w as f32 + 6.0;
    let x = (away + (ax - away) * near + (t * 11.0).sin()).round() as i32;
    let y = (ay + (t * 9.0).cos() * 1.5).round() as i32;
    let open = (t * 9.0) as i32 % 2 == 0;
    let rows: &[&str] = if open { &["ww.ww", ".wbw.", "..b.."] } else { &[".w.w.", ".wbw.", "..b.."] };
    s.put(&Sprite::read(rows, |c| match c { 'w' => Some(Rgb(0xE9D6E6)), 'b' => Some(Rgb(0x8E7AA2)), _ => None }), x - 2, y - 1);
}

/// A ball of dry twigs that the wind rolls through the picture.
fn tumbleweed(s: &mut Sprite, t: f32, n: i32) {
    let g = &tones(false).grass;
    let r = 5.6;
    let at = -10.0 + t * 36.0;
    if at > s.w as f32 + 10.0 {
        return;
    }
    // Every hop is a little different, and it turns as fast as it rolls.
    let hop = (t * 3.3 + chance(n, 3) * 3.0).sin().abs() * (3.0 + 3.0 * (t * 0.9).sin().abs());
    let floor = s.h as f32 * 0.925;
    let turn = (at / r / 0.4).round() * 0.4;
    let (cx, cy) = (at.round() as i32, (floor - r - hop).round() as i32);
    for i in -4..5 {
        let (x, y) = (cx + i - 3, floor as i32);
        let c = back(s, x, y).mix(Rgb(0x3A1F3C), if hop < 2.5 { 0.30 } else { 0.18 });
        s.set(x, y, c);
    }
    for y in -6..=6 {
        for x in -6..=6 {
            let (a, b) = (x as f32, y as f32);
            let far = a.hypot(b);
            // Curls that run from the middle outwards.
            let curl = (b.atan2(a) - turn + far * 0.55) * 2.5 / std::f32::consts::PI;
            let other = (b.atan2(a) - turn - far * 0.75) * 1.5 / std::f32::consts::PI;
            if far < r + 0.3 && (curl.rem_euclid(1.0) < 0.34 || other.rem_euclid(1.0) < 0.24 || far > r - 0.9 && (x + y) % 2 == 0) {
                let k = if a - b > 2.5 { 2 } else if a - b > -3.0 { 1 } else { 0 };
                s.set(cx + x, cy + y, g[k]);
            }
        }
    }
}

/// It runs out from behind the stone, looks around, and is gone again.
fn lizard(s: &mut Sprite, t: f32) {
    if t > 5.2 {
        return;
    }
    let home = s.w as f32 * 0.92;
    // Out, a stop, a little further, a long look, and back at once.
    let way = match t {
        t if t < 0.35 => t / 0.35 * 13.0,
        t if t < 1.5 => 13.0,
        t if t < 1.7 => 13.0 + (t - 1.5) / 0.2 * 8.0,
        t if t < 4.7 => 21.0,
        t => 21.0 - (t - 4.7) / 0.4 * 24.0,
    };
    let (runs, home_again) = (t < 0.35 || (1.5..1.7).contains(&t) || t > 4.7, t > 4.7);
    let up = !runs && (t * 1.3).fract() < 0.35;
    let rows: &[&str] = match (runs && (t * 22.0) as i32 % 2 == 0, up) {
        (_, true) => &["ghg...........", "kgggg.........", "..gggddddd....", "..l.dd.l.ddtt."],
        (true, _) => &["..............", "gkg.ggddd.....", ".ggggddddddtt.", "..l..d.l......"],
        _ => &["..............", "gkg.ggddd...t.", ".ggggddddddt..", ".l.d...l.d...."],
    };
    let c = [Rgb(0x4E7A5C), Rgb(0x7FA86A), Rgb(0xB9CE86), Rgb(0x3A3A48)];
    let pic = Sprite::read(rows, |k| match k { 'd' => Some(c[0]), 'g' => Some(c[1]), 'h' => Some(c[2]), 'k' => Some(c[3]), 'l' | 't' => Some(c[0].mix(c[3], 0.3)), _ => None });
    let pic = if home_again { pic.mirrored() } else { pic };
    let (x, y) = ((home - way).round() as i32 - 7, (s.h as f32 * 0.90) as i32 - pic.h);
    for i in 0..pic.w {
        // Behind the stone nobody sees it.
        for j in 0..pic.h {
            let c = pic.at(i, j);
            if c != 0 && x + i < home as i32 - 4 {
                s.set(x + i, y + j, Rgb(c & 0xFF_FFFF));
            }
        }
    }
}

/// The wind takes sand from the crest of a dune: a veil that blows over the slope, gets thinner and sinks.
fn drift(s: &mut Sprite, t: f32) {
    use std::f32::consts::PI;
    let much = ((t / 6.0).min(1.0) * PI).sin().max(0.0).sqrt();
    let (px, py) = (s.w as f32 * 0.70, s.h as f32 * 0.655);
    let light = tones(false).light;
    for i in 0..120 {
        if chance(i, 6) > much {
            continue;
        }
        // Each grain flies for about a second, and then the next one follows it.
        let age = (t * (0.7 + 0.35 * chance(i, 4)) + chance(i, 5)).fract();
        let from = chance(i, 9) - 0.6;
        let x = px + 8.0 * from + age * (26.0 + 26.0 * chance(i, 7));
        let y = py + 2.5 * from.abs() - (age * PI).sin() * (1.0 + 4.0 * chance(i, 8)) + age * age * 7.0;
        let (x, y) = (x.round() as i32, y.round() as i32);
        let c = back(s, x, y).mix(light[(i % 2) as usize], 0.95 * (1.0 - age).powf(0.7));
        s.set(x, y, c);
    }
}
