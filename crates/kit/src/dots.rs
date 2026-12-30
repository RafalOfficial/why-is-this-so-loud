//! The big letters: Pixelify Sans as dots, so that one dot of a letter is exactly one dot of the fox.
use crate::canvas::{Canvas, Px, Rgb};
use std::{collections::HashMap, sync::OnceLock};

struct Glyph {
    w: i32,
    rows: [u16; 11],
}
/// Rows above the line. Capitals and digits are 7 high.
pub const ASCENT: i32 = 9;
pub const HEIGHT: i32 = 11;
/// Free rows above a capital.
pub const ABOVE: i32 = 2;

fn glyphs() -> &'static HashMap<char, Glyph> {
    static G: OnceLock<HashMap<char, Glyph>> = OnceLock::new();
    G.get_or_init(|| {
        include_str!("../../../assets/fonts/pixelify.dots")
            .lines()
            .filter_map(|l| {
                let c = l.chars().next()?;
                let mut n = l[c.len_utf8()..].split_ascii_whitespace();
                let w = n.next()?.parse().ok()?;
                let mut rows = [0u16; 11];
                for r in &mut rows {
                    *r = u16::from_str_radix(n.next()?, 16).ok()?;
                }
                Some((c, Glyph { w, rows }))
            })
            .collect()
    })
}

/// Width in dots, without the gap after the last letter.
pub fn width(t: &str) -> i32 {
    let g = glyphs();
    t.chars().map(|c| g.get(&c).map_or(3, |g| g.w)).sum::<i32>() - if t.is_empty() { 0 } else { 1 }
}

/// Draws `t` with the top of its capitals at `y`. Returns the width in real pixels.
pub fn draw(c: &mut Canvas, t: &str, x: i32, y: i32, dot: i32, ink: Rgb, a: u32) -> i32 {
    let g = glyphs();
    let mut at = x;
    for ch in t.chars() {
        let Some(l) = g.get(&ch) else {
            at += 3 * dot;
            continue;
        };
        for (j, r) in l.rows.iter().enumerate() {
            let mut i = 0;
            while i < 16 {
                if r >> i & 1 == 0 {
                    i += 1;
                    continue;
                }
                let from = i;
                while i < 16 && r >> i & 1 == 1 {
                    i += 1;
                }
                c.tint(Px::new(at + from * dot, y + (j as i32 - ABOVE) * dot, (i - from) * dot, dot), ink, a);
            }
        }
        at += l.w * dot;
    }
    at - x - dot
}

/// Can all of it be written in these letters?
pub fn knows(t: &str) -> bool {
    t.chars().all(|c| c == ' ' || glyphs().contains_key(&c))
}
