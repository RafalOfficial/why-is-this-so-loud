//! Icons of programs as dots, so that they fit next to the fox. Read from their exe on a thread and kept while the window is open.
//! Until one is there, or when there is none, a tile with the first letter stands in for it.
use kit::*;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
};
use windows::{
    Win32::{
        Graphics::Gdi::*,
        UI::{Shell::SHDefExtractIconW, WindowsAndMessaging::*},
    },
    core::HSTRING,
};

/// Dots in a row, and rows.
pub const SIZE: i32 = 12;

type Slot = Arc<Mutex<Option<Option<Sprite>>>>;

#[derive(Default)]
pub struct Icons {
    all: HashMap<PathBuf, (Slot, Option<Rc<Sprite>>)>,
}
impl Icons {
    pub fn get(&mut self, exe: &Path) -> Option<Rc<Sprite>> {
        if exe.as_os_str().is_empty() {
            return None;
        }
        let e = self.all.entry(exe.to_path_buf()).or_insert_with(|| {
            let slot = Slot::default();
            let (to, exe) = (slot.clone(), exe.to_path_buf());
            // Reading an exe from a sleeping disk can take seconds, so never on the thread that draws.
            let _ = std::thread::Builder::new().name("icon".into()).spawn(move || {
                let i = read(&exe);
                *to.lock().unwrap_or_else(|e| e.into_inner()) = Some(i);
                kit::post(window::redraw_all);
            });
            (slot, None)
        });
        if e.1.is_none() {
            if let Some(Some(s)) = e.0.lock().unwrap_or_else(|e| e.into_inner()).take() {
                e.1 = Some(Rc::new(s));
            }
        }
        e.1.clone()
    }
    /// Draws it, 12 x 12 dots with the upper left corner here.
    pub fn draw(&mut self, ui: &mut Ui, exe: &Path, name: &str, colour: Rgb, x: f32, y: f32) {
        if let Some(s) = self.get(exe) {
            return ui.sprite(&s, x, y);
        }
        let d = ui.d();
        let r = Rect::new(x, y, SIZE as f32 * d, SIZE as f32 * d);
        ui.block(r, SMALL, colour, 255);
        ui.block(Rect::new(x + d, y + (SIZE - 1) as f32 * d, (SIZE - 2) as f32 * d, d), &[], colour.shade(-0.25), 255);
        let first = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or("?".into());
        let white = Rgb(0xFFFFFF);
        if dots::knows(&first) {
            let w = dots::width(&first);
            ui.dots(&first, x + ((SIZE - w) / 2) as f32 * d, y + 2.0 * d, 1, white);
        } else {
            ui.write_mid(&first, Style::new(17.0).bold().center().one_line(), white, r);
        }
    }
}

/// The icon of an exe as dots. Each dot is the average of what is below it.
pub fn read(exe: &Path) -> Option<Sprite> {
    const PX: i32 = 48;
    unsafe {
        let mut icon = HICON::default();
        SHDefExtractIconW(&HSTRING::from(exe), 0, 0, Some(&mut icon), None, PX as u32).ok().ok()?;
        if icon.is_invalid() {
            return None;
        }
        // Drawn once on black and once on white: the difference says how much can be seen through, also for old icons.
        let (a, b) = (paint(icon, PX, 0), paint(icon, PX, 0xFF));
        let _ = DestroyIcon(icon);
        let (a, b) = (a?, b?);
        let k = PX / SIZE;
        let mut s = Sprite::new(SIZE, SIZE);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let (mut sum, mut cover) = ([0u32; 3], 0u32);
                for j in 0..k {
                    for i in 0..k {
                        let at = ((y * k + j) * PX + x * k + i) as usize;
                        let (p, q) = (a[at], b[at]);
                        cover += 255 - (q >> 8 & 255).saturating_sub(p >> 8 & 255);
                        for (n, v) in sum.iter_mut().enumerate() {
                            *v += p >> (16 - 8 * n) & 255;
                        }
                    }
                }
                let all = (k * k) as u32 * 255;
                if cover * 100 >= all * 45 {
                    let c = sum.map(|v| (v * 255 / cover.max(1)).min(255));
                    s.set(x, y, Rgb(c[0] << 16 | c[1] << 8 | c[2]));
                }
            }
        }
        s.px.iter().any(|p| *p != 0).then_some(s)
    }
}
unsafe fn paint(icon: HICON, n: i32, back: u32) -> Option<Vec<u32>> {
    let dc = CreateCompatibleDC(None);
    let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    let out = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|b| {
        let old = SelectObject(dc, b.into());
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (n * n) as usize);
        px.fill(back * 0x01_0101);
        let ok = DrawIconEx(dc, 0, 0, icon, n, n, 0, None, DI_NORMAL).is_ok();
        let _ = GdiFlush();
        let v = ok.then(|| px.to_vec());
        SelectObject(dc, old);
        let _ = DeleteObject(b.into());
        v
    });
    let _ = DeleteDC(dc);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_an_icon_every_windows_has() {
        let explorer = Path::new(&std::env::var("WINDIR").unwrap()).join("explorer.exe");
        let s = read(&explorer).expect("explorer has an icon");
        assert_eq!((s.w, s.h), (SIZE, SIZE));
        let there = s.px.iter().filter(|p| **p != 0).count();
        assert!((40..=144).contains(&there), "{there} dots");
        assert!(read(Path::new("c:\\not there.exe")).is_none());
    }
}
