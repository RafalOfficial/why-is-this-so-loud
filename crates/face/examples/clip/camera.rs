//! A camera for dots: lays pictures into the frame at any size and place, also between two pixels, so that slow movements don't
//! tremble and the edges of dots stay sharp.
use kit::{Sprite, image::Image};

pub const W: i32 = 1920;
pub const H: i32 = 1080;

pub fn image(s: Sprite) -> Image {
    Image { w: s.w, h: s.h, px: s.px }
}

/// Which pixels of the source one pixel of the frame covers, and how much of each.
struct Span {
    from: usize,
    parts: Vec<f32>,
    all: f32,
}
fn spans(n: i32, at: f32, k: f32, size: i32) -> Vec<Option<Span>> {
    (0..n)
        .map(|i| {
            let (a, b) = (((i as f32 - at) / k).max(0.0), ((i as f32 + 1.0 - at) / k).min(size as f32));
            if b - a < 1e-4 {
                return None;
            }
            let from = a as usize;
            let to = (b.ceil() as usize).min(size as usize);
            let parts: Vec<f32> = (from..to).map(|p| ((b.min(p as f32 + 1.0) - a.max(p as f32)) * k).max(0.0)).collect();
            let all = parts.iter().sum();
            Some(Span { from, parts, all })
        })
        .collect()
}

/// Lays `i` into the frame, `k` times as big, with its upper left corner at (`x`, `y`). `a` = how solid, 0 to 1.
pub fn lay(frame: &mut [u32], i: &Image, x: f32, y: f32, k: f32, a: f32) {
    if a <= 0.0 || k <= 0.0 || i.w < 1 {
        return;
    }
    let (cols, rows) = (spans(W, x, k, i.w), spans(H, y, k, i.h));
    let threads = 3;
    let chunk = (H as usize).div_ceil(threads);
    std::thread::scope(|s| {
        for (n, part) in frame.chunks_mut(chunk * W as usize).enumerate() {
            let (cols, rows) = (&cols, &rows);
            s.spawn(move || {
                for (j, line) in part.chunks_mut(W as usize).enumerate() {
                    let Some(r) = &rows[n * chunk + j] else { continue };
                    for (d, c) in line.iter_mut().zip(cols) {
                        let Some(c) = c else { continue };
                        // One whole dot: nothing to mix.
                        if r.parts.len() == 1 && c.parts.len() == 1 && r.all > 0.999 && c.all > 0.999 && a >= 1.0 {
                            let p = i.px[r.from * i.w as usize + c.from];
                            if p >> 24 == 255 {
                                *d = p;
                                continue;
                            } else if p == 0 {
                                continue;
                            }
                        }
                        let mut t = [0f32; 4];
                        for (q, wy) in r.parts.iter().enumerate() {
                            let row = (r.from + q) * i.w as usize + c.from;
                            for (o, wx) in c.parts.iter().enumerate() {
                                let (p, w) = (i.px[row + o], wx * wy);
                                for (k, t) in t.iter_mut().enumerate() {
                                    *t += (p >> (8 * k) & 255) as f32 * w;
                                }
                            }
                        }
                        let n = 1.0 - t[3] * a / 255.0;
                        let f = |k: usize| ((t[k] * a + (*d >> (8 * k) & 255) as f32 * n + 0.5) as u32).min(255);
                        *d = 0xFF00_0000 | f(2) << 16 | f(1) << 8 | f(0);
                    }
                }
            });
        }
    });
}

// ---- movement ----

pub fn clamp(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}
/// From `a` to `b`: 0 before, 1 after.
pub fn part(t: f32, a: f32, b: f32) -> f32 {
    clamp((t - a) / (b - a))
}
pub fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
pub fn smooth(t: f32) -> f32 {
    let t = clamp(t);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
pub fn fast_then_calm(t: f32) -> f32 {
    1.0 - (1.0 - clamp(t)).powi(4)
}
pub fn calm_then_fast(t: f32) -> f32 {
    clamp(t).powi(3)
}
/// Goes a little too far and comes back.
pub fn spring(t: f32) -> f32 {
    if t <= 0.0 { 0.0 } else { 1.0 - (-8.0 * t).exp() * (14.0 * t).cos() }
}
/// Something heavy landed `t` seconds ago: how far the picture is pushed, in parts of its strength. One thud, down and back,
/// and never a rattle: over a bright picture that would flicker, and some people can't bear that.
pub fn shake(t: f32, side: f32) -> (f32, f32) {
    if !(0.0..0.5).contains(&t) {
        return (0.0, 0.0);
    }
    let e = (-t * 13.0).exp();
    (side * 0.5 * e * (t * 17.0).sin(), e * (t * 17.0).cos())
}
