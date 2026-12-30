//! Language, day and night, what the fox may do, and where things appear.
use super::{
    Desert, Now, alive, marks,
    parts::{GAP, LABEL, PAD, bar, between, note, topic},
};
use crate::{
    icon::{self, Icon},
    land,
    pets::{self, Doing, Mood, Pose},
    roam,
};
use base::{
    settings::{Perch, Place, Size, Theme},
    t, words,
};
use kit::*;

/// The small pictures of this page, kept between two pictures of the window.
#[derive(Default)]
pub struct Views {
    day: Desert,
    night: Desert,
    out: Desert,
}

/// Does Windows ask programs to hold still?
fn windows_is_still() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut on = windows::core::BOOL(1);
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), Default::default()) };
    ok.is_ok() && !on.as_bool()
}

pub fn page(ui: &mut Ui, n: &mut Now) {
    out(ui, n);
    if n.set.look.floating_fox && !roam::off() {
        topic(ui, "numbers", &signs::EAR, |ui| numbers(ui, n));
    }
    if n.set.look.pigeon_found {
        topic(ui, "who", &signs::HEART, |ui| who(ui, n));
    }
    topic(ui, "language", &marks::CARD, |ui| language(ui, n));
    themes(ui, n);
    moving(ui, n);
    clock(ui, n);
    n.more(ui, "look", rest);
}

/// The fox on the taskbar. The picture shows what the switch does: he climbs out of his icon and stands there, or sits above it on his
/// carpet when that is his place.
fn out(ui: &mut Ui, n: &mut Now) {
    let on = n.set.look.floating_fox;
    let l = ui.look;
    let (d, f) = (ui.d(), ui.fine());
    let r = ui.take(57.0 * d);
    let (dots, high) = ((r.w / f).ceil() as i32, (r.h / f).round() as i32);
    let old = ui.c.clip(ui.px(r));
    (n.keep.views.out.sun, n.keep.views.out.ground) = (24, 16);
    let mut s = n.keep.views.out.get(dots, high, high + 40, 44, l.night).clone();
    let flies = on && !roam::off() && roam::seat(&n.set.look, &window::screens()).is_some_and(|s| !s.stands);
    let up = ui.spring("out/up", if flies { 1.0 } else { 0.0 }, 90.0, 1.0).clamp(0.0, 1.0);
    let bar = 18;
    let y = high - bar;
    let icon = (dots - 66, y + 1);
    let k = ui.spring("out/k", if on { 1.0 } else { 0.0 }, 70.0, 0.75).clamp(0.0, 1.1);
    if k > 0.02 {
        // In an arc from the icon to his place.
        let stand = (dots as f32 * 0.56, y as f32 - (up * 14.0).round());
        let from = (icon.0 as f32 + 8.0, y as f32 + 44.0);
        let way = k.min(1.0);
        let hop = (way * std::f32::consts::PI).sin() * 15.0;
        let at = (from.0 + (stand.0 - from.0) * k, from.1 + (stand.1 - from.1) * way.powf(0.6) - hop);
        let settled = (k - 1.0).abs() < 0.03;
        let t = alive(ui, 5.0);
        let him = if !settled {
            Pose { doing: Doing::Leap(way), mood: Mood::Wide, left: on, t, ..Default::default() }
        } else if n.loud.resting {
            // As he stands there then.
            Pose { mood: Mood::Cool, wears: n.wears(), t, ..Default::default() }
        } else if !n.loud.programs.iter().any(|p| p.playing) {
            Pose { mood: Mood::Asleep, t, ..Default::default() }
        } else {
            Pose { mood: Mood::Happy, wears: n.wears(), t, ..Default::default() }
        };
        if settled && up > 0.5 {
            let rug = land::rug(44 + ((up - 0.5) * 32.0) as i32 / 2 * 2, t, l.night);
            s.put(&rug, at.0.round() as i32 - rug.w / 2, at.1.round() as i32 - land::RUG_ABOVE);
        }
        pets::draw(&him).stand(&mut s, at.0.round() as i32, at.1.round() as i32);
    }
    // The taskbar comes last: what is still below its edge can't be seen.
    let (dark, edge, mark) = (Rgb(0x1E1826), Rgb(0x3A3046), Rgb(0x3F354C));
    s.fill(0, y, dots, bar, dark);
    s.fill(0, y, dots, 1, edge);
    for i in 0..5 {
        let x = dots / 2 - 45 + i * 16;
        s.fill(x + 1, y + 4, 8, 10, mark);
        s.fill(x, y + 5, 10, 8, mark);
        s.fill(x + 1, y + 4, 8, 1, mark.shade(0.12));
    }
    // His icon by the clock is always there.
    let own = icon::draw(16, Icon { dark: true, ..Default::default() });
    s.put(&Sprite { w: 16, h: 16, px: own }, icon.0, icon.1);
    let pale = Rgb(0xD9CFE2);
    s.fill(icon.0 + 30, y + 6, 18, 2, pale);
    s.fill(icon.0 + 34, y + 11, 14, 2, pale.mix(dark, 0.35));
    ui.sprite_fine(&s, r.x, r.y);
    ui.c.unclip(old);
    let q = ui.px(r);
    for (x, y) in [(q.x, q.y), (q.x + q.w - ui.dot, q.y)] {
        ui.c.fill(Px::new(x, y, ui.dot, ui.dot), l.pan);
    }
    ui.say("out/picture", r, Node::new(Role::Picture, if flies { t!("The fox sits on his carpet") } else if on { t!("The fox stands on the taskbar") } else { t!("The taskbar without the fox") }));
    ui.card("out", PAD, |ui| {
        let hint = if roam::off() {
            t!("He stands on your taskbar, nods to the music, sleeps when it's quiet and stomps when something blasts. Carry him along it to where you like him.")
        } else {
            t!("He nods to the music, sleeps when it's quiet and stomps when something blasts. Carry him to any place on any screen. A click on him opens the panel.")
        };
        n.flag(ui, "floating", t!("Let him out"), hint, on, |s, v| s.look.floating_fox = v);
    });
    ui.space(GAP);
}

/// How much there is around him while the mouse is somewhere else.
fn numbers(ui: &mut Ui, n: &mut Now) {
    let l = &n.set.look;
    let stands = roam::seat(l, &window::screens()).is_none_or(|s| s.stands);
    // On the taskbar there is nothing around him until the mouse comes, unless somebody wants everything. So nobody is offered the limit alone.
    let mut all = vec![(Some(true), t!("Everything, always")), (Some(false), t!("Only when the mouse is near"))];
    if !stands {
        all.insert(0, (None, t!("Only my limit")));
    }
    let now = all.iter().position(|a| a.0 == l.fox_numbers).unwrap_or(all.len() - 1);
    let names: Vec<&str> = all.iter().map(|a| a.1).collect();
    if let Some(i) = ui.choice("numbers/when", t!("The numbers around him"), t!("Your limit, what comes through right now, and the batteries. With the mouse near you always see all of it."), &names, now) {
        n.change(|s| s.look.fox_numbers = all[i].0);
    }
}

/// His place, for everybody who doesn't carry him with a mouse.
fn stands(ui: &mut Ui, n: &mut Now) {
    let all = window::screens();
    let Some(seat) = roam::seat(&n.set.look, &all) else { return };
    let s = &all[seat.screen];
    let part = |v: f32, lo: i32, hi: i32| ((v - lo as f32) / (hi - lo).max(1) as f32).clamp(0.0, 1.0);
    let now = Perch { screen: s.id.clone(), x: part(seat.foot.0, s.all.left, s.all.right), y: if seat.stands { 1.0 } else { part(seat.foot.1, s.all.top, s.all.bottom).min(0.999) } };
    let mut to = now.clone();
    let ink = ui.look.ink;
    ui.text(t!("His place"), LABEL, ink);
    ui.space(1.0);
    note(ui, t!("Or simply carry him there with the mouse."));
    ui.space(12.0);
    if all.len() > 1 {
        // The main one is the first, and the others follow from left to right, as they stand on the desk.
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by_key(|i| (!all[*i].main, all[*i].all.left, all[*i].all.top));
        let names: Vec<String> = (1..=order.len()).map(|i| t!("Screen {}", i)).collect();
        let at = order.iter().position(|i| *i == seat.screen).unwrap_or(0);
        if let Some(i) = ui.choice("place/screen", "", "", &names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), at) {
            to.screen = all[order[i]].id.clone();
        }
        ui.space(12.0);
    }
    if let Some(i) = ui.choice("place/where", "", "", &[t!("On the taskbar"), t!("Above it, on his carpet")], !seat.stands as usize) {
        to.y = if i == 0 { 1.0 } else { 0.5 };
    }
    ui.space(12.0);
    let percent = |v: f32| (v * 100.0).round();
    let line = |ui: &mut Ui, id: &str, name: &str, v: &mut f32, most: f32| {
        ui.text(name, LABEL, ink);
        if let Some(p) = bar(ui, id, name, &format!("{}%", percent(*v)), "100%", percent(*v), (0.0, most, 1.0)) {
            *v = p / 100.0;
        }
    };
    line(ui, "place/x", t!("From left to right"), &mut to.x, 100.0);
    if !seat.stands {
        ui.space(10.0);
        // All the way down would be the taskbar.
        line(ui, "place/y", t!("From top to bottom"), &mut to.y, 99.0);
    }
    if to != now {
        n.change(|s| s.look.fox_at = Some(to.clone()));
    }
}

/// Only for somebody who has found the pigeon.
fn who(ui: &mut Ui, n: &mut Now) {
    let k = n.set.look.clone();
    if let Some(i) = ui.choice("who/is", t!("Who looks after your ears"), "", &[pets::called(pets::Who::Fox), pets::called(pets::Who::Pigeon)], k.pigeon as usize) {
        n.change(|s| s.look.pigeon = i == 1);
    }
    if k.pigeon {
        ui.space(16.0);
        n.flag(ui, "who/glasses", t!("Sunglasses"), t!("It likes them a lot."), k.pigeon_glasses, |s, v| s.look.pigeon_glasses = v);
    }
}

fn language(ui: &mut Ui, n: &mut Now) {
    let names: Vec<String> = words::LANGUAGES.iter().map(|l| l.1.to_string()).collect();
    let now = n.set.app.language.as_deref().and_then(|c| words::LANGUAGES.iter().position(|l| l.0 == c)).unwrap_or_else(words::now);
    let label = t!("Language");
    let hit = if names.len() <= 4 { ui.choice("language", label, "", &names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), now) } else { ui.pick("language", label, "", &names, Some(now)) };
    if let Some(i) = hit {
        n.change(|s| s.app.language = Some(words::LANGUAGES[i].0.into()));
    }
}

fn themes(ui: &mut Ui, n: &mut Now) {
    let now = n.set.look.theme;
    ui.card("theme", PAD, |ui| {
        let l = ui.look;
        ui.text(t!("Day or night"), LABEL, l.ink);
        ui.space(12.0);
        let all = [(Theme::Windows, t!("Like Windows")), (Theme::Day, t!("Day")), (Theme::Night, t!("Night"))];
        let d = ui.d();
        let gap = 12.0;
        let w = (((ui.at.w - 2.0 * gap) / 3.0) / d).floor();
        let (high, top) = (30.0, ui.at);
        // The names may need a second line in a narrow window.
        let st = Style::new(14.0).medium().center().lines(2);
        let foot = all.iter().map(|a| ui.measure(a.1, st, w * d - 8.0).h as f32 / ui.s).fold(0.0, f32::max) + 14.0;
        let mut focus = None;
        for (i, (kind, name)) in all.iter().enumerate() {
            let r = Rect::new(top.x + i as f32 * (w * d + gap), top.y, w * d, high * d + foot);
            let id = format!("theme/{i}");
            let on = now == *kind;
            let t = ui.touch(&id, r, Node::new(Role::Radio, *name).on(on));
            let warm = ui.ease(&format!("{id}/on"), if on { 1.0 } else if t.hover { 0.4 } else { 0.0 }, 0.14);
            ui.block(r, SMALL, l.lift.mix(l.btn, if on { warm } else { warm * 0.15 }), 255);
            // A little desert each. Windows' own is half and half.
            let pic = Rect::new(r.x + d, r.y + d, r.w - 2.0 * d, (high - 1.0) * d);
            let f = ui.fine();
            let (pw, ph) = ((pic.w / f).ceil() as i32, (pic.h / f).round() as i32);
            for (night, a, b) in [(false, 0.0, if *kind == Theme::Night { 0.0 } else if *kind == Theme::Day { 1.0 } else { 0.5 }), (true, if *kind == Theme::Night { 0.0 } else if *kind == Theme::Day { 1.0 } else { 0.5 }, 1.0)] {
                if a >= b {
                    continue;
                }
                let part = Rect::new(pic.x + (pic.w * a / d).round() * d, pic.y, ((b - a) * pic.w / d).round() * d, pic.h);
                let old = ui.c.clip(ui.px(part));
                let s = if night { n.keep.views.night.get(pw, ph, ph + 14, 22, true) } else { n.keep.views.day.get(pw, ph, ph + 14, 22, false) };
                ui.sprite_fine(s, pic.x, pic.y);
                ui.c.unclip(old);
            }
            ui.write_mid(name, st, if on { l.btn_ink } else { l.ink }, Rect::new(r.x + 4.0, pic.bottom(), r.w - 8.0, r.bottom() - pic.bottom()));
            ui.ring(r, t);
            if t.clicked && !on {
                n.change(|s| s.look.theme = *kind);
            }
            if t.steps != 0 {
                let k = (i as i32 - t.steps).rem_euclid(3) as usize;
                focus = Some(format!("theme/{k}"));
                n.change(|s| s.look.theme = all[k].0);
            }
        }
        ui.at.y = top.y + high * d + foot;
        if focus.is_some() {
            ui.mem.focus = focus;
        }
    });
    ui.space(GAP);
}

/// Nothing chosen: like Windows. The person's own word counts more, in both directions.
fn moving(ui: &mut Ui, n: &mut Now) {
    let quiet = n.keep.windows_still.unwrap_or_else(windows_is_still);
    let on = n.set.look.move_anyway.unwrap_or(!quiet);
    topic(ui, "moving", marks::paw(), |ui| {
        let hint = if quiet { t!("Windows is set to show no movement. With this he hops, blinks and nods anyway.") } else { t!("He hops, blinks and nods to the music. Without it everything here holds still.") };
        n.flag(ui, "moving/on", t!("The fox moves"), hint, on, |s, v| s.look.move_anyway = Some(v));
    });
}

/// The icon by the clock, with a picture of it as it is now.
fn clock(ui: &mut Ui, n: &mut Now) {
    let k = n.set.look.clone();
    topic(ui, "icon", &marks::CLOCK, |ui| {
        let ink = ui.look.ink;
        ui.text(t!("The icon by the clock"), LABEL, ink);
        ui.space(10.0);
        // The battery of the pair that is connected, as on the real icon. Without one it's an example.
        let on = n.sound.headsets.iter().find(|h| h.connected);
        let battery = on.and_then(|h| n.pods.pairs.iter().find(|p| p.address == h.address).and_then(|p| p.lowest()).or(h.battery));
        let (there, battery) = (battery.is_some(), battery.unwrap_or(70));
        let r = ui.take(48.0);
        // Two pieces of taskbar, dark and light, with him on them.
        let w = ((r.w - 10.0) / 2.0).min(200.0);
        for (i, dark) in [true, false].into_iter().enumerate() {
            let q = Rect::new(r.x + i as f32 * (w + 10.0), r.y, w, r.h);
            ui.block(q, SMALL, if dark { Rgb(0x1E1826) } else { Rgb(0xEDE8EE) }, 255);
            let pale = if dark { Rgb(0xD9CFE2) } else { Rgb(0x3B3044) };
            let px = (24.0 * ui.s).round() as i32;
            let what = Icon { dark, battery: k.icon_battery.then_some(battery).or(k.icon_percent.then_some(battery)), percent: k.icon_percent, ..Default::default() };
            let pic = icon::draw(px as u32, what);
            let at = ui.px(Rect::new(q.x + 54.0, q.y + 12.0, 24.0, 24.0));
            ui.c.picture(px, px, &pic, Px { w: px, h: px, ..at });
            ui.sign(&signs::UP, Rect::new(q.x + 16.0, q.y, 20.0, q.h), pale);
            if w > 150.0 {
                ui.sign(&signs::SPEAKER, Rect::new(q.x + 92.0, q.y, 30.0, q.h), pale);
                ui.write_mid(&super::parts::hour(base::win::minute_of_day()), Style::new(13.0).right().one_line(), pale, Rect::new(q.x + 124.0, q.y, w - 138.0, q.h));
            }
        }
        // Nothing is connected, so the real one has no battery to show right now.
        let example = (!there && (k.icon_battery || k.icon_percent)).then(|| t!("While headphones are connected.")).unwrap_or_default();
        ui.say("icon/picture", r, Node::new(Role::Picture, t!("How the icon looks now")).value(example));
        ui.space(14.0);
        if let Some(i) = ui.choice("icon/what", "", "", &[t!("The fox"), t!("The battery as a number")], k.icon_percent as usize) {
            n.change(|s| s.look.icon_percent = i == 1);
        }
        if k.icon_percent {
            ui.space(6.0);
            note(ui, t!("While headphones are connected."));
        } else {
            ui.space(16.0);
            n.flag(ui, "icon/battery", t!("A bar for the battery"), t!("While headphones are connected."), k.icon_battery, |s, v| s.look.icon_battery = v);
        }
        between(ui);
        n.flag(ui, "icon/wheel", t!("Turn the wheel over it"), t!("Moves your limit without opening anything. A click with the wheel mutes."), k.icon_wheel, |s, v| s.look.icon_wheel = v);
    });
}

fn rest(ui: &mut Ui, n: &mut Now) {
    let k = n.set.look.clone();
    if k.floating_fox && !roam::off() {
        topic(ui, "more/place", marks::paw(), |ui| stands(ui, n));
    }
    topic(ui, "more/battery", &marks::BATTERY, |ui| {
        // When he is out, the numbers are with him, wherever that is.
        let (name, hint) = if k.floating_fox && !roam::off() {
            (t!("The batteries always in sight"), t!("Next to him while headphones are connected, also when the other numbers aren't there."))
        } else {
            (t!("The battery on the taskbar"), t!("In sight while headphones are connected. You can drag it along the taskbar."))
        };
        n.flag(ui, "taskbar", name, hint, k.taskbar_battery, |s, v| s.look.taskbar_battery = v);
    });
    topic(ui, "more/card", &signs::CASE, |ui| {
        let p = n.set.pods.clone();
        let sizes = [Size::Small, Size::Normal, Size::Large];
        let now = sizes.iter().position(|s| *s == p.card_size).unwrap_or(1);
        if let Some(i) = ui.choice("card/size", t!("The card for the case, and small notes"), t!("How big they are."), &[t!("Small"), t!("Medium"), t!("Large")], now) {
            n.change(|s| s.pods.card_size = sizes[i]);
        }
        ui.space(16.0);
        let ink = ui.look.ink;
        ui.text(t!("The card stays for"), LABEL, ink);
        let secs = p.card_seconds;
        if let Some(v) = bar(ui, "card/seconds", t!("The card stays for"), &t!("{} seconds", secs), &t!("{} seconds", 30), secs as f32, (3.0, 30.0, 1.0)) {
            n.change(|s| s.pods.card_seconds = v as u32);
        }
        ui.space(14.0);
        ui.text(t!("Where they appear"), LABEL, ink);
        ui.space(10.0);
        if let Some(to) = place(ui, p.card_place) {
            n.change(|s| s.pods.card_place = to);
        }
    });
}

/// A small screen with all the places a card can have.
fn place(ui: &mut Ui, now: Place) -> Option<Place> {
    let l = ui.look;
    let d = ui.d();
    let all = [
        (Place::TopLeft, 0, 0, t!("Upper left")),
        (Place::Top, 1, 0, t!("Top")),
        (Place::TopRight, 2, 0, t!("Upper right")),
        (Place::Center, 1, 1, t!("In the middle")),
        (Place::BottomLeft, 0, 2, t!("Lower left")),
        (Place::Bottom, 1, 2, t!("Bottom")),
        (Place::BottomRight, 2, 2, t!("Lower right")),
        (Place::Tray, 3, 2, t!("Next to the clock")),
    ];
    let (cw, ch) = (17.0 * d, 11.0 * d);
    let (w, h) = (84.0 * d, 50.0 * d);
    let r = ui.take(h + 4.0 * d);
    let screen = Rect::new(r.x, r.y, w, h);
    ui.block(screen, ROUND, l.ink, 255);
    let inside = screen.shrink(2.0 * d, 2.0 * d);
    ui.block(inside, SMALL, l.pan, 255);
    let task = Rect::new(inside.x, inside.bottom() - 5.0 * d, inside.w, 5.0 * d);
    ui.block(task, SMALL, l.strip, 255);
    ui.block(Rect::new(task.right() - 9.0 * d, task.y + 2.0 * d, 6.0 * d, d), &[], l.strip_soft, 255);
    // The foot of the screen.
    ui.block(Rect::new(screen.x + w / 2.0 - 10.0 * d, screen.bottom(), 20.0 * d, 2.0 * d), &[], l.ink, 255);
    ui.block(Rect::new(screen.x + w / 2.0 - 16.0 * d, screen.bottom() + 2.0 * d, 32.0 * d, 2.0 * d), &[], l.ink, 255);
    let free = Rect::new(inside.x + 2.0 * d, inside.y + 2.0 * d, inside.w - 4.0 * d, inside.h - 5.0 * d - 4.0 * d);
    let (mut hit, mut focus) = (None, None);
    let mut name = "";
    for (i, (p, x, y, n)) in all.iter().enumerate() {
        let q = if *p == Place::Tray {
            // Right above the clock, a little narrower, so that both corners can be clicked.
            Rect::new(free.right() - 14.0 * d, free.bottom() - ch, 14.0 * d, ch)
        } else {
            let right = if *y == 2 { free.right() - 16.0 * d } else { free.right() };
            Rect::new(free.x + ((right - free.x - cw) / 2.0 * *x as f32 / d).round() * d, free.y + ((free.h - ch) / 2.0 * *y as f32 / d).round() * d, cw, ch)
        };
        let on = now == *p;
        if on {
            name = n;
        }
        let id = format!("card/place/{i}");
        let t = ui.touch(&id, q, Node::new(Role::Radio, *n).on(on));
        let k = ui.ease(&format!("{id}/on"), if on { 1.0 } else if t.hover { 0.4 } else { 0.0 }, 0.14);
        ui.block(q, SMALL, l.lift.mix(l.btn, k), 255);
        if on {
            ui.sign(&signs::CASE, q, l.btn_ink);
        }
        ui.ring(q, t);
        if t.clicked && !on {
            hit = Some(*p);
        }
        if t.steps != 0 {
            let k = (i as i32 - t.steps).rem_euclid(all.len() as i32) as usize;
            focus = Some(format!("card/place/{k}"));
            hit = Some(all[k].0);
        }
    }
    if focus.is_some() {
        ui.mem.focus = focus;
    }
    let x = screen.right() + 18.0;
    if r.right() - x > 80.0 {
        ui.write_mid(name, Style::new(14.5).medium(), l.ink, Rect::new(x, r.y, r.right() - x, h));
    } else {
        ui.space(4.0);
        note(ui, name);
    }
    hit
}
