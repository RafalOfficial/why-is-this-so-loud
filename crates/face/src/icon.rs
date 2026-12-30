//! The icon by the clock and of the program: the face of the one that looks after the ears.
use crate::pets::{self, Who, icons};
use kit::{Canvas, Px, Rgb, dots};

/// What the icon by the clock shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Icon {
    /// Windows' taskbar is dark.
    pub dark: bool,
    /// Battery of the lower bud, while headphones are connected.
    pub battery: Option<u8>,
    pub charging: bool,
    /// The number instead of the fox.
    pub percent: bool,
    pub muted: bool,
    pub hush: bool,
    pub resting: bool,
    /// Headphones are connected, but the sound is somewhere else: the icon goes faint.
    pub elsewhere: bool,
    /// Who looks after the ears, and whether it wears sunglasses.
    pub who: Who,
    pub glasses: bool,
}
impl Default for Icon {
    /// The one that is chosen, wide awake.
    fn default() -> Icon {
        let (who, glasses) = pets::chosen();
        Icon { dark: false, battery: None, charging: false, percent: false, muted: false, hush: false, resting: false, elsewhere: false, who, glasses }
    }
}

/// How thick the bar and the line are in an icon of this size.
fn thick(size: i32) -> i32 {
    let fills = |n: &i32| size / n * n;
    let n = [16, 20, 24].into_iter().rev().max_by_key(fills).unwrap_or(16);
    (size / n).max(1)
}

/// `size` pixels wide and high, premultiplied BGRA.
pub fn draw(size: u32, what: Icon) -> Vec<u32> {
    let n = size as i32;
    let mut px = vec![0u32; (n * n) as usize];
    let (drawing, dot) = icons::fit(what.who, n);
    let unit = thick(n);
    let mut c = Canvas::new(n, n, &mut px);
    let bar = what.battery.map(|b| b.min(100));
    // Asleep, or a finger on the lips: its eyes are shut.
    let s = icons::face(what.who, what.glasses, drawing, what.hush || what.resting || what.muted);
    let wide = drawing * dot;
    let low = bar.is_some_and(|b| b <= 20) && !what.charging;
    let ink = if what.dark { Rgb(0xFFE9DA) } else { Rgb(0x43263F) };
    let fill = if low { Rgb(0xE8604C) } else if what.charging { Rgb(0x57B884) } else { Rgb(0xF2A25C) };
    let left = (n - wide) / 2;
    if let (true, Some(b)) = (what.percent, bar) {
        // Two digits as big as they get. 100 is "OK": three digits can't be read at this size.
        let t = if b >= 100 { "OK".to_string() } else { b.to_string() };
        let k = (n / (dots::width(&t) + 1).max(1)).min(n / 10).max(1);
        let (w, h) = (dots::width(&t) * k, 7 * k);
        dots::draw(&mut c, &t, (n - w + k) / 2, (n - h - 3 * unit) / 2, k, if low { fill } else { ink }, 255);
    } else {
        let extra = if bar.is_some() { 3 * unit } else { 0 };
        let (x, y) = ((n - s.w * dot) / 2, (n - s.h * dot - extra).max(0) / 2);
        c.sprite(&s, x, y, dot, 255);
        if what.muted {
            let high = s.h * dot / unit;
            for i in 0..high {
                c.fill(Px::new(left + wide - (3 + i) * unit, y + i * unit, 2 * unit, unit), Rgb(0xE8604C));
            }
        }
    }
    if let Some(b) = bar {
        let y = n - 2 * unit - (n - wide).min(2) / 2;
        c.tint(Px::new(left, y, wide, 2 * unit), ink, 90);
        let w = (wide / unit * b as i32 / 100).max(1) * unit;
        c.fill(Px::new(left, y, w, 2 * unit), fill);
    }
    if what.elsewhere || what.resting {
        px.iter_mut().for_each(|p| {
            let f = |s: u32| (*p >> s & 255) * 130 / 255 << s;
            *p = f(24) | f(16) | f(8) | f(0);
        });
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_size_is_filled_and_nothing_is_cut() {
        for n in [16, 20, 24, 28, 32, 36, 40, 48, 64, 128, 256] {
            let px = draw(n, Icon { battery: Some(60), ..Default::default() });
            let on = px.iter().filter(|p| **p >> 24 > 0).count() as f32 / (n * n) as f32;
            assert!(on > 0.27, "{n}: only {on}");
        }
        // In whole dots, and nearly as big as there is room.
        for who in [Who::Fox, Who::Pigeon] {
            for n in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
                let (drawing, dot) = icons::fit(who, n);
                assert!(drawing * dot <= n && drawing * dot * 10 >= n * 9, "{who:?} {n}: {drawing} x {dot}");
                let s = icons::face(who, false, drawing, false);
                assert!(s.w <= drawing && s.w * 5 >= drawing * 4 && s.h <= drawing, "{who:?} {n}: {} x {}", s.w, s.h);
            }
        }
        assert_eq!([16, 20, 24, 32, 40, 48, 64, 256].map(|n| icons::fit(Who::Fox, n).0), [16, 20, 24, 32, 40, 48, 64, 64]);
    }
}
