//! Drawing into memory. Pixels are premultiplied BGRA, as Windows wants them for windows with see-through parts.
//! Everything here works in real pixels. `dot` is the size of one dot of the pixel art in real pixels.

/// `0xRRGGBB`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u32);
impl Rgb {
    pub fn parts(self) -> (u32, u32, u32) {
        (self.0 >> 16 & 255, self.0 >> 8 & 255, self.0 & 255)
    }
    /// Goes towards `to`, `t` from 0 to 1.
    pub fn mix(self, to: Rgb, t: f32) -> Rgb {
        let t = (t.clamp(0.0, 1.0) * 256.0) as u32;
        let ((a, b, c), (x, y, z)) = (self.parts(), to.parts());
        let m = |a: u32, x: u32| (a * (256 - t) + x * t) >> 8;
        Rgb(m(a, x) << 16 | m(b, y) << 8 | m(c, z))
    }
    /// Below 0 darker, above 0 lighter.
    pub fn shade(self, by: f32) -> Rgb {
        self.mix(if by < 0.0 { Rgb(0) } else { Rgb(0xFFFFFF) }, by.abs())
    }
    /// Contrast against another colour as the accessibility rules measure it, 1 to 21.
    pub fn contrast(self, other: Rgb) -> f32 {
        let l = |c: Rgb| {
            let f = |v: u32| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            let (r, g, b) = c.parts();
            0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
        };
        let (a, b) = (l(self), l(other));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Px {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Px {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Px {
        Px { x, y, w, h }
    }
    pub fn cut(self, o: Px) -> Px {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        if r <= x || b <= y {
            // Nothing is left. Its place mustn't matter any more, it can lie outside of both.
            return Px { x: o.x, y: o.y, w: 0, h: 0 };
        }
        Px { x, y, w: r - x, h: b - y }
    }
    pub fn shrink(self, by: i32) -> Px {
        Px { x: self.x + by, y: self.y + by, w: (self.w - 2 * by).max(0), h: (self.h - 2 * by).max(0) }
    }
}

/// How much of each pixel is covered, 0 to 255: text.
#[derive(Clone, Debug, Default)]
pub struct Mask {
    pub w: i32,
    pub h: i32,
    pub a: Vec<u8>,
}

/// A picture in dots. Colours are `0xAARRGGBB` and either fully there or not at all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sprite {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}
impl Sprite {
    pub fn new(w: i32, h: i32) -> Sprite {
        Sprite { w, h, px: vec![0; (w * h) as usize] }
    }
    /// From rows of letters: every letter is a colour of `pal`, unknown letters are empty.
    pub fn read(rows: &[&str], pal: impl Fn(char) -> Option<Rgb>) -> Sprite {
        let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0) as i32;
        let mut s = Sprite::new(w, rows.len() as i32);
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                if let Some(c) = pal(c) {
                    s.set(x as i32, y as i32, c);
                }
            }
        }
        s
    }
    pub fn set(&mut self, x: i32, y: i32, c: Rgb) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = 0xFF00_0000 | c.0;
        }
    }
    pub fn clear(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = 0;
        }
    }
    pub fn at(&self, x: i32, y: i32) -> u32 {
        if x >= 0 && y >= 0 && x < self.w && y < self.h { self.px[(y * self.w + x) as usize] } else { 0 }
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        for j in y.max(0)..(y + h).min(self.h) {
            for i in x.max(0)..(x + w).min(self.w) {
                self.px[(j * self.w + i) as usize] = 0xFF00_0000 | c.0;
            }
        }
    }
    /// Lays another sprite on top.
    pub fn put(&mut self, o: &Sprite, x: i32, y: i32) {
        for j in 0..o.h {
            for i in 0..o.w {
                let c = o.at(i, j);
                if c != 0 {
                    self.set(x + i, y + j, Rgb(c & 0xFF_FFFF));
                }
            }
        }
    }
    pub fn mirrored(&self) -> Sprite {
        let mut s = Sprite::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                s.px[(y * self.w + self.w - 1 - x) as usize] = self.at(x, y);
            }
        }
        s
    }
}

pub struct Canvas<'a> {
    pub w: i32,
    pub h: i32,
    /// From one row to the next. More than `w` when the canvas is a part of something bigger.
    stride: i32,
    px: &'a mut [u32],
    clip: Px,
}

#[inline]
fn over(d: u32, r: u32, g: u32, b: u32, a: u32) -> u32 {
    // `a` from 0 to 255. Colour isn't premultiplied yet.
    let n = 255 - a;
    let f = |s: u32, d: u32| (s * a + d * n + 127) / 255;
    let da = d >> 24;
    (a + (da * n + 127) / 255) << 24 | f(r, d >> 16 & 255) << 16 | f(g, d >> 8 & 255) << 8 | f(b, d & 255)
}

impl<'a> Canvas<'a> {
    pub fn new(w: i32, h: i32, px: &'a mut [u32]) -> Canvas<'a> {
        Self::part(w, h, w, px)
    }
    /// A canvas inside of a bigger picture: `px` begins at its upper left corner.
    pub fn part(w: i32, h: i32, stride: i32, px: &'a mut [u32]) -> Canvas<'a> {
        assert!(w <= stride && (h == 0 || px.len() >= ((h - 1) * stride + w) as usize));
        Canvas { w, h, stride, px, clip: Px::new(0, 0, w, h) }
    }
    /// Only this part is drawn from now on. Returns the part before, for putting it back.
    pub fn clip(&mut self, r: Px) -> Px {
        let old = self.clip;
        self.clip = old.cut(r);
        old
    }
    pub fn unclip(&mut self, old: Px) {
        self.clip = old;
    }
    pub fn clipped(&self) -> Px {
        self.clip
    }
    pub fn fill(&mut self, r: Px, c: Rgb) {
        let r = r.cut(self.clip);
        let v = 0xFF00_0000 | c.0;
        for y in r.y..r.y + r.h {
            let i = (y * self.stride + r.x) as usize;
            self.px[i..i + r.w as usize].fill(v);
        }
    }
    /// `a` from 0 to 255.
    pub fn tint(&mut self, r: Px, c: Rgb, a: u32) {
        if a >= 255 {
            return self.fill(r, c);
        }
        let r = r.cut(self.clip);
        let (cr, cg, cb) = c.parts();
        for y in r.y..r.y + r.h {
            let i = (y * self.stride + r.x) as usize;
            for p in &mut self.px[i..i + r.w as usize] {
                *p = over(*p, cr, cg, cb, a);
            }
        }
    }
    /// A box with stepped corners. `steps` says how many dots are missing in each row of dots, from the edge inwards: `[2, 1]`.
    pub fn block(&mut self, r: Px, steps: &[i32], dot: i32, c: Rgb, a: u32) {
        let n = steps.len() as i32 * dot;
        for (k, s) in steps.iter().enumerate() {
            let (k, s) = (k as i32 * dot, s * dot);
            self.tint(Px::new(r.x + s, r.y + k, r.w - 2 * s, dot.min(r.h)), c, a);
            if r.h > dot {
                self.tint(Px::new(r.x + s, r.y + r.h - k - dot, r.w - 2 * s, dot), c, a);
            }
        }
        self.tint(Px::new(r.x, r.y + n, r.w, r.h - 2 * n), c, a);
    }
    /// The outline of [`Canvas::block`], one dot wide and inside of `r`.
    pub fn block_line(&mut self, r: Px, steps: &[i32], dot: i32, c: Rgb, a: u32) {
        let n = steps.len() as i32;
        let mut inner = 0;
        for (k, s) in steps.iter().enumerate() {
            let k = k as i32;
            // How far this row reaches sideways: up to where the row before began.
            let reach = if k == 0 { r.w / dot - 2 * s } else { (inner - s).max(1) };
            for y in [r.y + k * dot, r.y + r.h - (k + 1) * dot] {
                if k == 0 {
                    self.tint(Px::new(r.x + s * dot, y, r.w - 2 * s * dot, dot), c, a);
                } else {
                    self.tint(Px::new(r.x + s * dot, y, reach * dot, dot), c, a);
                    self.tint(Px::new(r.x + r.w - (s + reach) * dot, y, reach * dot, dot), c, a);
                }
            }
            inner = *s;
        }
        let side = Px::new(r.x, r.y + n * dot, dot, r.h - 2 * n * dot);
        if n == 0 {
            self.tint(Px::new(r.x, r.y, r.w, dot), c, a);
            self.tint(Px::new(r.x, r.y + r.h - dot, r.w, dot), c, a);
            let side = Px::new(r.x, r.y + dot, dot, r.h - 2 * dot);
            self.tint(side, c, a);
            self.tint(Px { x: r.x + r.w - dot, ..side }, c, a);
        } else {
            self.tint(side, c, a);
            self.tint(Px { x: r.x + r.w - dot, ..side }, c, a);
        }
    }
    pub fn mask(&mut self, m: &Mask, x: i32, y: i32, c: Rgb, a: u32) {
        let (cr, cg, cb) = c.parts();
        let r = Px::new(x, y, m.w, m.h).cut(self.clip);
        for j in r.y..r.y + r.h {
            let i = (j * self.stride + r.x) as usize;
            let k = ((j - y) * m.w + r.x - x) as usize;
            for (p, &v) in self.px[i..i + r.w as usize].iter_mut().zip(&m.a[k..k + r.w as usize]) {
                if v != 0 {
                    *p = over(*p, cr, cg, cb, if a >= 255 { v as u32 } else { v as u32 * a / 255 });
                }
            }
        }
    }
    /// Dots become squares of `dot` pixels.
    pub fn sprite(&mut self, s: &Sprite, x: i32, y: i32, dot: i32, a: u32) {
        for j in 0..s.h {
            let mut i = 0;
            while i < s.w {
                let c = s.px[(j * s.w + i) as usize];
                let from = i;
                while i < s.w && s.px[(j * s.w + i) as usize] == c {
                    i += 1;
                }
                if c != 0 {
                    self.tint(Px::new(x + from * dot, y + j * dot, (i - from) * dot, dot), Rgb(c & 0xFF_FFFF), a);
                }
            }
        }
    }
    /// The shape of a sprite in one colour.
    pub fn stencil(&mut self, s: &Sprite, x: i32, y: i32, dot: i32, c: Rgb, a: u32) {
        for j in 0..s.h {
            let mut i = 0;
            while i < s.w {
                let on = s.px[(j * s.w + i) as usize] != 0;
                let from = i;
                while i < s.w && (s.px[(j * s.w + i) as usize] != 0) == on {
                    i += 1;
                }
                if on {
                    self.tint(Px::new(x + from * dot, y + j * dot, (i - from) * dot, dot), c, a);
                }
            }
        }
    }
    /// Any picture (premultiplied BGRA), scaled into `r` smoothly.
    pub fn picture(&mut self, w: i32, h: i32, px: &[u32], r: Px) {
        let v = r.cut(self.clip);
        if w < 1 || h < 1 || r.w < 1 || r.h < 1 {
            return;
        }
        if (w, h) == (r.w, r.h) {
            // As it is: no need to count parts of pixels.
            for y in v.y..v.y + v.h {
                let i = (y * self.stride + v.x) as usize;
                let k = ((y - r.y) * w + v.x - r.x) as usize;
                for (d, c) in self.px[i..i + v.w as usize].iter_mut().zip(&px[k..k + v.w as usize]) {
                    let m = 255 - (c >> 24);
                    if m == 0 {
                        *d = *c;
                    } else if m < 255 {
                        let f = |s: u32| ((c >> s & 255) + ((*d >> s & 255) * m + 127) / 255).min(255) << s;
                        *d = f(24) | f(16) | f(8) | f(0);
                    }
                }
            }
            return;
        }
        let (sx, sy) = (w as f32 / r.w as f32, h as f32 / r.h as f32);
        for y in v.y..v.y + v.h {
            for x in v.x..v.x + v.w {
                // The average of all pixels this one stands for: sharp when small, without stairs.
                let (x0, y0) = ((x - r.x) as f32 * sx, (y - r.y) as f32 * sy);
                let (x1, y1) = ((x0 + sx).min(w as f32), (y0 + sy).min(h as f32));
                let (mut t, mut n) = ([0f32; 4], 0f32);
                let mut j = y0 as i32;
                while (j as f32) < y1 && j < h {
                    let wy = (y1.min(j as f32 + 1.0) - y0.max(j as f32)).max(0.0);
                    let mut i = x0 as i32;
                    while (i as f32) < x1 && i < w {
                        let q = wy * (x1.min(i as f32 + 1.0) - x0.max(i as f32)).max(0.0);
                        let c = px[(j * w + i) as usize];
                        for (k, t) in t.iter_mut().enumerate() {
                            *t += q * (c >> (8 * k) & 255) as f32;
                        }
                        n += q;
                        i += 1;
                    }
                    j += 1;
                }
                if n > 0.0 {
                    let g = |k: usize| (t[k] / n + 0.5) as u32;
                    let (a, d) = (g(3), &mut self.px[(y * self.stride + x) as usize]);
                    let m = 255 - a;
                    let f = |s: u32, d: u32| (s + (d * m + 127) / 255).min(255);
                    *d = f(a, *d >> 24) << 24 | f(g(2), *d >> 16 & 255) << 16 | f(g(1), *d >> 8 & 255) << 8 | f(g(0), *d & 255);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stepped_corners_and_clipping() {
        let mut b = vec![0u32; 100];
        let mut c = Canvas::new(10, 10, &mut b);
        c.block(Px::new(0, 0, 10, 10), &[2, 1], 1, Rgb(0xFFFFFF), 255);
        let on = |b: &[u32], y: usize| (0..10).filter(|x| b[y * 10 + x] != 0).count();
        assert_eq!([0, 1, 2, 7, 8, 9].map(|y| on(&b, y)), [6, 8, 10, 10, 8, 6]);
        let mut b = vec![0u32; 100];
        let mut c = Canvas::new(10, 10, &mut b);
        c.block_line(Px::new(0, 0, 10, 10), &[2, 1], 1, Rgb(0xFFFFFF), 255);
        assert_eq!([0, 1, 2, 5, 8, 9].map(|y| on(&b, y)), [6, 2, 2, 2, 2, 6]);
        let mut b = vec![0u32; 100];
        let mut c = Canvas::new(10, 10, &mut b);
        let old = c.clip(Px::new(8, 8, 50, 50));
        c.fill(Px::new(-5, -5, 500, 500), Rgb(1));
        c.unclip(old);
        assert_eq!(b.iter().filter(|p| **p != 0).count(), 4);
    }
    #[test]
    fn anything_may_be_drawn_anywhere() {
        let mut m = Mask { w: 3, h: 3, a: vec![255; 9] };
        let sprite = Sprite { w: 3, h: 3, px: vec![0xFF112233; 9] };
        for x in -8..18 {
            for y in -8..18 {
                for (w, h) in [(0, 0), (0, 5), (5, 0), (-3, 4), (4, -3), (1, 1), (30, 30)] {
                    let mut b = vec![0u32; 100];
                    let mut c = Canvas::new(10, 10, &mut b);
                    let r = Px::new(x, y, w, h);
                    c.fill(r, Rgb(1));
                    c.tint(r, Rgb(2), 100);
                    c.block(r, &[2, 1], 2, Rgb(3), 200);
                    c.block_line(r, &[3, 2, 1], 1, Rgb(3), 200);
                    c.sprite(&sprite, x, y, 2, 255);
                    c.stencil(&sprite, x, y, 3, Rgb(4), 90);
                    c.mask(&m, x, y, Rgb(5), 255);
                    c.picture(3, 3, &sprite.px, r);
                    let old = c.clip(r);
                    c.fill(Px::new(0, 0, 10, 10), Rgb(6));
                    c.mask(&m, x, y, Rgb(5), 255);
                    c.unclip(old);
                }
            }
        }
        m.a.clear();
        (m.w, m.h) = (0, 0);
        let mut b = vec![0u32; 4];
        Canvas::new(2, 2, &mut b).mask(&m, 1, 1, Rgb(1), 255);
    }
    #[test]
    fn blending_keeps_see_through_windows_right() {
        let mut b = vec![0u32; 1];
        let mut c = Canvas::new(1, 1, &mut b);
        c.tint(Px::new(0, 0, 1, 1), Rgb(0xFFFFFF), 128);
        assert_eq!(b[0], 0x8080_8080);
        assert_eq!(over(0xFF00_0000, 255, 255, 255, 255), 0xFFFF_FFFF);
        assert!(Rgb(0).contrast(Rgb(0xFFFFFF)) > 20.9);
    }
}
