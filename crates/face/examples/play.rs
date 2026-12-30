//! Plays with the animal like a person does and lays the moments side by side: `play FOLDER [night]`.
use base::{Hub, hub::Page};
use face::{flight::Flight, panel::Panel, settings::Book};
use kit::{image::Image, *};
use stage::{Robot, Stage};
use std::path::Path;

#[path = "pages/stage.rs"]
mod stage;

/// Part of a picture, in units.
fn cut(i: &Image, scale: f32, r: Rect) -> Image {
    let p = |v: f32| (v * scale).round() as i32;
    let (x, y, w, h) = (p(r.x).max(0), p(r.y).max(0), p(r.w).min(i.w), p(r.h).min(i.h));
    let px = (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))).map(|(x, y)| if x < i.w && y < i.h { i.px[(y * i.w + x) as usize] } else { 0 }).collect();
    Image { w, h, px }
}
/// Several pictures of one size on one sheet.
fn sheet(to: &Path, all: &[Image], columns: usize) {
    let (w, h, gap) = (all[0].w, all[0].h, 8);
    let rows = all.len().div_ceil(columns) as i32;
    let size = ((w + gap) * columns as i32 - gap, (h + gap) * rows - gap);
    let mut px = vec![0xFF80_7888u32; (size.0 * size.1) as usize];
    for (n, i) in all.iter().enumerate() {
        let (x, y) = ((n % columns) as i32 * (w + gap), (n / columns) as i32 * (h + gap));
        for j in 0..h.min(i.h) {
            let at = ((y + j) * size.0 + x) as usize;
            px[at..at + w.min(i.w) as usize].copy_from_slice(&i.px[(j * i.w) as usize..(j * i.w + w.min(i.w)) as usize]);
        }
    }
    image::write_png(to, size.0, size.1, &px).unwrap();
}

fn main() {
    let to = std::path::PathBuf::from(std::env::args().nth(1).expect("which folder?"));
    let look = if std::env::args().nth(2).is_some() { &NIGHT } else { &DAY };
    std::fs::create_dir_all(&to).unwrap();
    pigeon(&to, look);
    held(&to, look);
    out(&to, look);
}

/// The settings of somebody who has let him out, with two screens.
fn out(to: &Path, look: &'static Look) {
    use kit::window::{Screen, pretend_screens};
    use windows::Win32::Foundation::RECT;
    let screen = |id: &str, main, left: i32, w: i32, h: i32| Screen { id: id.into(), main, all: RECT { left, top: 0, right: left + w, bottom: h }, free: RECT { left, top: 0, right: left + w, bottom: h - 48 }, scale: 1.0 };
    pretend_screens(Some(vec![screen("one", true, 0, 2560, 1440), screen("two", false, 2560, 1920, 1080)]));
    let hub = Stage::new();
    hub.change(&mut |s| (s.look.floating_fox, s.look.fox_at) = (true, Some(base::settings::Perch { screen: "two".into(), x: 0.62, y: 0.35 })));
    let mut b = Book::new(hub.clone(), Page::Look);
    b.unfold();
    let mut r = Robot::new(&mut b, 868.0, 1900.0);
    r.look = look;
    r.wait(0.3);
    image::write_png(&to.join(if look.night { "settings-out-night.png" } else { "settings-out.png" }), r.picture.w, r.picture.h, &r.picture.px).unwrap();
}

/// Picked up, swung, let go, and a habit.
fn held(to: &Path, look: &'static Look) {
    let hub = Stage::new();
    let mut p = Panel::new(hub.clone());
    let mut r = Robot::new(&mut p, 372.0, 720.0);
    (r.still, r.look) = (false, look);
    r.wait(1.0);
    let part = Rect::new(0.0, 0.0, 372.0, 470.0);
    let at = r.node("fox").unwrap().seen.center();
    let mut all = vec![];
    // His eyes first: left, right.
    for x in [30.0, 350.0] {
        r.mem.pointer = Some((x, 130.0));
        r.wait(0.1);
        all.push(cut(&r.picture, 1.0, part));
    }
    r.mem.pointer = Some(at);
    r.step(0.02, Input::None);
    r.step(0.02, Input::Down);
    let way = |n: f32| (at.0 - 120.0 * (n * 0.09).sin(), at.1 - 50.0 * (1.0 - (-n * 0.06).exp()));
    for n in 0..60 {
        r.mem.pointer = Some(way(n as f32));
        r.step(1.0 / 60.0, Input::None);
        if [3, 14, 34, 52].contains(&n) {
            all.push(cut(&r.picture, 1.0, part));
        }
    }
    r.step(0.01, Input::Up);
    r.mem.pointer = None;
    for secs in [0.08, 0.1, 0.12, 0.3] {
        for _ in 0..(secs * 60.0) as i32 {
            r.step(1.0 / 60.0, Input::None);
        }
        all.push(cut(&r.picture, 1.0, part));
    }
    sheet(&to.join(if look.night { "held-night.png" } else { "held.png" }), &all, 5);
}

fn pigeon(to: &Path, look: &'static Look) {
    let hub = Stage::new();
    let mut p = Panel::new(hub.clone());
    p.flight = Flight::after(0.2);
    let mut r = Robot::new(&mut p, 372.0, 720.0);
    (r.still, r.look) = (false, look);
    let scene = r.node("scene").unwrap().seen;
    let mut all = vec![];
    for secs in [1.0, 2.0, 1.0] {
        r.wait(secs);
        all.push(cut(&r.picture, 1.0, scene));
    }
    // The mouse comes, and it can be caught.
    let b = r.node("pigeon").unwrap().seen.center();
    r.mem.pointer = Some((b.0 + 16.0, b.1 + 20.0));
    r.wait(0.5);
    all.push(cut(&r.picture, 1.0, scene));
    r.mem.pointer = r.node("pigeon").map(|n| n.seen.center());
    for i in [Input::None, Input::Down, Input::Up] {
        r.step(0.02, i);
    }
    assert!(hub.settings().look.pigeon);
    let mut last = 0.0;
    for t in [0.15, 0.4, 0.75, 1.0, 1.4, 2.2, 2.75, 2.95, 3.1, 3.6, 4.3, 4.55, 4.95, 5.8] {
        r.wait(t - last);
        last = t;
        all.push(cut(&r.picture, 1.0, scene));
        if t > 5.0 {
            face::pets::choose(face::pets::Who::Pigeon, true);
        }
    }
    r.wait(1.0);
    all.push(cut(&r.picture, 1.0, scene));
    sheet(&to.join(if look.night { "pigeon-night.png" } else { "pigeon.png" }), &all, 4);
    face::pets::choose(face::pets::Who::Fox, true);
    let mut b = Book::new(hub.clone(), Page::Look);
    let mut r = Robot::new(&mut b, 868.0, 640.0);
    r.look = look;
    r.wait(0.3);
    image::write_png(&to.join(if look.night { "settings-night.png" } else { "settings.png" }), r.picture.w, r.picture.h, &r.picture.px).unwrap();
}
