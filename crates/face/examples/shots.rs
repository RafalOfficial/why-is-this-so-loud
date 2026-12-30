//! Draws every window into pictures with a made-up app behind it: `shots FOLDER [part of a name] [language]`.
use base::{Hub, demo::Made};
use kit::*;
use std::{path::PathBuf, rc::Rc};

fn main() {
    // The same light in every photo.
    face::land::at_hour(Some(13.0));
    let mut a = std::env::args().skip(1);
    let to = PathBuf::from(a.next().expect("which folder?"));
    let only = a.next().unwrap_or_default();
    base::words::set(&a.next().unwrap_or_default());
    std::fs::create_dir_all(&to).unwrap();
    let shot = |name: &str, v: &mut dyn View, w: f32, h: f32, floats: bool| {
        if !name.contains(&only) {
            return;
        }
        for (l, n) in [(&DAY, "day"), (&NIGHT, "night")] {
            for s in [1.0, 1.5] {
                let i = window::picture(v, w, h, s, l, floats);
                image::write_png(&to.join(format!("{name}-{n}-{s}.png")), i.w, i.h, &i.px).unwrap();
            }
        }
    };
    if "pet".contains(&only) {
        for (name, fox, look) in [("pet", true, &DAY), ("pet-night", true, &NIGHT), ("pet-numbers", false, &DAY)] {
            let hub = Rc::new(Made::default());
            hub.change(&mut |s| (s.look.floating_fox, s.look.taskbar_battery) = (fox, true));
            let mut p = face::pet::Pet::new(hub);
            let f = window::film(&mut p, (300.0, 144.0), 2.0, look, 1.6, 95, |_| (Some((90.0, 120.0)), Input::None));
            let i = f.last().unwrap();
            image::write_png(&to.join(format!("{name}.png")), i.w, i.h, &i.px).unwrap();
        }
    }
    let hub = Rc::new(Made::default());
    hub.still.set(Some(1.3));
    shot("panel", &mut face::panel::Panel::new(hub.clone()), 372.0, 520.0, true);
    // Clicked open: details of a program, headphones, outputs.
    let mut p = face::panel::Panel::new(hub.clone());
    window::click_in(&mut p, "program/firefox.exe");
    window::click_in(&mut p, "headphones");
    shot("panel-open", &mut p, 372.0, 520.0, true);
    let mut p = face::panel::Panel::new(hub.clone());
    window::click_in(&mut p, "output");
    hub.connected.set(false);
    shot("panel-outputs", &mut p, 372.0, 520.0, true);
}
