//! Watches the clip while it's made. Pictures that flash more than three times a second can hurt people with epilepsy, so a clip
//! that does isn't finished. The rule is the one for web pages and TV: a flash is a jump in brightness of a tenth and back.
use crate::camera::{H, W};

const DOT: i32 = 20;
const COLS: usize = (W / DOT) as usize;
const ROWS: usize = (H / DOT) as usize;

pub struct Flicker {
    fps: usize,
    /// Brightness of each colour value in light, not in code.
    light: [f32; 256],
    /// For each place: the highest and lowest brightness since the last jump, and where that one went.
    places: Vec<(f32, f32, i8)>,
    /// For each picture: which places jumped.
    jumps: Vec<Vec<bool>>,
}
impl Flicker {
    pub fn new(fps: usize) -> Flicker {
        let light = std::array::from_fn(|i| {
            let v = i as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        Flicker { fps, light, places: vec![], jumps: vec![] }
    }
    pub fn see(&mut self, px: &[u32]) {
        let mut now = vec![0f32; COLS * ROWS];
        for (y, line) in px.chunks(W as usize).enumerate() {
            for (x, p) in line.iter().enumerate() {
                let l = |s: u32| self.light[(p >> s & 255) as usize];
                now[y / DOT as usize * COLS + x / DOT as usize] += 0.2126 * l(16) + 0.7152 * l(8) + 0.0722 * l(0);
            }
        }
        now.iter_mut().for_each(|v| *v /= (DOT * DOT) as f32);
        if self.places.is_empty() {
            self.places = now.iter().map(|v| (*v, *v, 0)).collect();
        }
        let jumps = self.places.iter_mut().zip(&now).map(|((top, low, way), v)| {
            let up = v - *low >= 0.1 && *low < 0.8 && *way <= 0;
            let down = !up && *top - v >= 0.1 && *v < 0.8 && *way >= 0;
            if up || down {
                (*top, *low, *way) = (*v, *v, if up { 1 } else { -1 });
            } else {
                (*top, *low) = (top.max(*v), low.min(*v));
            }
            up || down
        });
        self.jumps.push(jumps.collect());
    }
    /// For each picture: how much of it flashed more than three times within the second that ends there.
    fn parts(&self) -> Vec<f32> {
        let mut many = vec![0u32; COLS * ROWS];
        let mut parts = vec![];
        for (i, j) in self.jumps.iter().enumerate() {
            many.iter_mut().zip(j).for_each(|(m, j)| *m += *j as u32);
            if i >= self.fps {
                many.iter_mut().zip(&self.jumps[i - self.fps]).for_each(|(m, j)| *m -= *j as u32);
            }
            parts.push(many.iter().filter(|m| **m / 2 > 3).count() as f32 / many.len() as f32);
        }
        parts
    }
    /// The largest of these parts, and when that second begins.
    pub fn worst(&self) -> (f32, f32) {
        let (i, p) = self.parts().into_iter().enumerate().fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        (p, (i + 1).saturating_sub(self.fps) as f32 / self.fps as f32)
    }
    /// Where it flashes too often in the second that begins then: a line for every other row of places, and how many flashes each has.
    pub fn map(&self, from: f32) -> String {
        let mut many = vec![0u32; COLS * ROWS];
        for j in self.jumps.iter().skip((from * self.fps as f32) as usize).take(self.fps) {
            many.iter_mut().zip(j).for_each(|(m, j)| *m += *j as u32);
        }
        let sign = |m: &u32| if m / 2 > 3 { char::from_digit((m / 2).min(9), 10).unwrap() } else { '.' };
        many.chunks(COLS).step_by(2).map(|r| r.iter().map(sign).collect::<String>()).collect::<Vec<_>>().join("\n")
    }
    /// For the second that begins at each fifth of a second: when that is, and the part that flashes too often.
    pub fn course(&self) -> Vec<(f32, f32)> {
        let p = self.parts();
        let step = self.fps / 5;
        p.get(self.fps - 1..).unwrap_or_default().chunks(step).enumerate().map(|(i, c)| (i as f32 / 5.0, c.iter().copied().fold(0.0, f32::max))).collect()
    }
}
