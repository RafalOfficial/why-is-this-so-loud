//! `icons FOLDER` draws the icon by the clock in all states and sizes. `icons FOLDER ico` also writes icon.ico and icon.png.
use face::Icon;
use kit::*;
use std::path::Path;

fn main() {
    let to = std::env::args().nth(1).expect("which folder?");
    let to = Path::new(&to);
    let b = |battery| Icon { battery: Some(battery), ..Default::default() };
    let all = [Icon::default(), b(80), b(15), Icon { charging: true, ..b(40) }, Icon { percent: true, ..b(65) }, Icon { percent: true, ..b(9) }, Icon { percent: true, ..b(100) }, Icon { muted: true, ..b(80) }, Icon { hush: true, ..b(80) }, Icon { resting: true, ..Default::default() }, Icon { elsewhere: true, ..b(80) }];
    let sizes = [16, 20, 24, 28, 32, 40, 48];
    let (w, h) = (all.len() as i32 * 64 * 2, 64 * sizes.len() as i32);
    let mut px = vec![0u32; (w * h) as usize];
    let mut c = Canvas::new(w, h, &mut px);
    c.fill(Px::new(0, 0, w / 2, h), Rgb(0xEEF1F6));
    c.fill(Px::new(w / 2, 0, w / 2, h), Rgb(0x1C1F26));
    for (i, what) in all.iter().enumerate() {
        for (j, n) in sizes.iter().enumerate() {
            for dark in [false, true] {
                let i = face::icon::draw(*n, Icon { dark, ..*what });
                let x = (if dark { w / 2 } else { 0 }) + 64 * all.iter().position(|a| a == what).unwrap() as i32 + 8;
                c.picture(*n as i32, *n as i32, &i, Px::new(x, j as i32 * 64 + 8, *n as i32, *n as i32));
            }
        }
        let _ = i;
    }
    image::write_png(&to.join("icons.png"), w, h, &px).unwrap();
    if std::env::args().nth(2).as_deref() == Some("ico") {
        let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
        let mut parts = vec![];
        for n in sizes {
            let px = face::icon::draw(n, Icon::default());
            if n == 256 {
                let f = to.join("icon.png");
                image::write_png(&f, 256, 256, &px).unwrap();
                parts.push(std::fs::read(f).unwrap());
                continue;
            }
            let mut d = vec![];
            for v in [40u32, n, n * 2, 1 | 32 << 16, 0, n * n * 4, 0, 0, 0, 0] {
                d.extend(v.to_le_bytes());
            }
            for y in (0..n).rev() {
                for x in 0..n {
                    d.extend(px[(y * n + x) as usize].to_le_bytes());
                }
            }
            // The old mask of one bit per pixel, empty: the picture has its own transparency.
            d.extend(vec![0u8; (n.div_ceil(32) * 4 * n) as usize]);
            parts.push(d);
        }
        let mut f = vec![0, 0, 1, 0, sizes.len() as u8, 0];
        let mut at = 6 + 16 * sizes.len() as u32;
        for (n, d) in sizes.iter().zip(&parts) {
            f.extend([*n as u8, *n as u8, 0, 0, 1, 0, 32, 0]);
            f.extend((d.len() as u32).to_le_bytes());
            f.extend(at.to_le_bytes());
            at += d.len() as u32;
        }
        parts.iter().for_each(|d| f.extend(d));
        std::fs::write(to.join("icon.ico"), f).unwrap();
    }
}
