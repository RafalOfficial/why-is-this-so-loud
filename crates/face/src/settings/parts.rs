//! What the pages are put together from: cards with a sign, the part that folds open, sliders with their value next to them,
//! the stairs with the fox, the strip of night. And the few sentences more than one page needs.
use super::Now;
use crate::pets::{self, Doing, Mood, Pose};
use base::{Cmd, Db, hub::AppCmd, t};
use kit::*;
use windows::Win32::{Foundation::SYSTEMTIME, Globalization::*};

/// How fast anything here may get louder while it's pulled, in dB a second. Down goes at once, so a slip can't hurt.
pub const RISE: f32 = 45.0;
/// The same after the mouse let go: slow enough to stop it in time.
const ALONE: f32 = 15.0;

/// Where a loudness slider is on its way to, after a click far up on it: its id and the goal. The id has the output in it: when another
/// one takes over, nothing climbs on there.
pub type Way = Option<(String, f32)>;
/// Follows the hand on a loudness slider. `now` is where it stands, `wish` where the person wants it with this picture.
/// Down at once, up only so fast that a slip can't hurt. A click far up gets there too, slowly, and any other touch ends that.
pub fn climb(ui: &mut Ui, way: &mut Way, id: &str, now: f32, wish: Option<f32>) -> Option<f32> {
    let mouse = matches!(ui.input, Input::None | Input::Down | Input::Up);
    if let Some(w) = wish {
        *way = (mouse && w > now).then(|| (id.to_string(), w));
        ui.later(0.0);
        return Some(w.min(now + if mouse { RISE * ui.dt } else { 6.0 }));
    }
    let goal = way.as_ref().filter(|g| g.0 == id)?.1;
    // Held where it is, or something else was touched: it stays there.
    if !matches!(ui.input, Input::None | Input::Up) || ui.held() || now >= goal - 0.05 {
        *way = None;
        return None;
    }
    ui.later(0.0);
    Some(goal.min(now + ALONE * ui.dt))
}

/// Free space inside of a card, between cards, and between two things in a card.
pub const PAD: f32 = 20.0;
pub const GAP: f32 = 12.0;

pub const HINT: Style = Style::new(13.5);
pub const LABEL: Style = Style::new(15.0).medium();

// ---- sentences ----

/// "about 72 dB"
pub fn about(db: Db) -> String {
    t!("about {} dB", db.round())
}
/// From here on the WHO's hours are worth a sentence: somebody who listens all day uses them up.
pub const HOURS_FROM: Db = 75.0;
/// Minutes since midnight the way Windows writes a time here: 22:00, or 10:00 PM.
pub fn hour(minute: u32) -> String {
    let s = SYSTEMTIME { wYear: 2026, wMonth: 1, wDay: 5, wHour: (minute / 60 % 24) as u16, wMinute: (minute % 60) as u16, ..Default::default() };
    let mut b = [0u16; 40];
    let n = unsafe { GetTimeFormatEx(windows::core::PCWSTR::null(), TIME_NOSECONDS, Some(&s), None, Some(&mut b)) };
    if n > 1 { String::from_utf16_lossy(&b[..n as usize - 1]) } else { format!("{}:{:02}", minute / 60 % 24, minute % 60) }
}

/// When something was: "2 min ago", "14:32", "yesterday, 14:32", "Monday, 14:32".
pub fn when(t: std::time::SystemTime) -> String {
    let unix = |t: std::time::SystemTime| t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let now = std::time::SystemTime::now();
    if t.elapsed().unwrap_or_default().as_secs() < 3600 {
        return crate::panel::ago(t);
    }
    moment(unix(now), unix(t), offset())
}
/// A moment that is still to come, as the clock on the wall will show it: "14:30".
pub fn clock(t: std::time::SystemTime) -> String {
    let unix = t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    hour((unix.div_euclid(60) + offset()).rem_euclid(1440) as u32)
}
/// Minutes that the clock on the wall is ahead of Greenwich.
fn offset() -> i64 {
    use windows::Win32::System::SystemInformation::*;
    let (l, u) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let day = (l.wYear, l.wMonth, l.wDay).cmp(&(u.wYear, u.wMonth, u.wDay)) as i64;
    day * 1440 + (l.wHour as i64 - u.wHour as i64) * 60 + l.wMinute as i64 - u.wMinute as i64
}
fn moment(now: i64, then: i64, offset: i64) -> String {
    let minutes = |t: i64| t.div_euclid(60) + offset;
    let (day, time) = (minutes(then).div_euclid(1440), hour(minutes(then).rem_euclid(1440) as u32));
    match minutes(now).div_euclid(1440) - day {
        ..=0 => time,
        1 => t!("yesterday, {}", time),
        // Day 0 was a Thursday.
        2..=6 => format!("{}, {time}", [t!("Thursday"), t!("Friday"), t!("Saturday"), t!("Sunday"), t!("Monday"), t!("Tuesday"), t!("Wednesday")][day.rem_euclid(7) as usize]),
        d => t!("{} days ago", d),
    }
}

// ---- cards ----

/// What has to be said on top of a page: the fox rests, or no loudness was picked yet.
pub fn notices(ui: &mut Ui, n: &mut Now) {
    if !n.set.set_up {
        topic(ui, "not-set-up", &signs::EAR, |ui| {
            let ink = ui.look.ink;
            ui.text(t!("You haven't picked a limit yet"), LABEL, ink);
            ui.space(1.0);
            note(ui, t!("Until then the fox leaves every program as it is. It takes a minute."));
            ui.space(12.0);
            if push(ui, &[("notice/first", t!("Pick my limit"), None, Kind::Main)]).is_some() {
                n.hub.send(Cmd::App(AppCmd::FirstRun));
            }
        });
    } else if n.loud.resting {
        topic(ui, "resting", &signs::MOON, |ui| {
            let ink = ui.look.ink;
            // Without an end it is stored as a moment far away.
            let until = n.app.rest_until.and_then(|t| t.duration_since(std::time::SystemTime::now()).ok()).filter(|d| d.as_secs() < 2 * 86400);
            let words = match until {
                Some(d) => t!("The fox rests until {}", hour((base::win::minute_of_day() + d.as_secs().div_ceil(60) as u32) % 1440)),
                None => t!("The fox rests until you wake him").into(),
            };
            ui.text(&words, LABEL, ink);
            ui.space(1.0);
            note(ui, t!("Every program is as loud as it wants."));
            ui.space(12.0);
            if push(ui, &[("notice/wake", t!("Wake him up"), None, Kind::Main)]).is_some() {
                n.hub.send(Cmd::App(AppCmd::Resume));
            }
        });
    }
}

/// How far the words of a card with a sign stand from its edge.
fn gutter(w: f32) -> f32 {
    if w >= 360.0 { 42.0 } else { 0.0 }
}
/// A card about one thing: its sign on the left, everything else in one column next to it.
pub fn topic(ui: &mut Ui, id: &str, sign: &Sprite, f: impl FnOnce(&mut Ui)) {
    ui.card(id, PAD, |ui| {
        let (top, g) = (ui.at, gutter(ui.at.w));
        if g > 0.0 {
            ui.sign(sign, Rect::new(top.x - 2.0, top.y, 30.0, 23.0), ui.look.ink);
        }
        ui.at.y = ui.inside(Rect::new(top.x + g, top.y, top.w - g, 0.0), f);
    });
    ui.space(GAP);
}
/// A line between two things in a card, only just there.
pub fn between(ui: &mut Ui) {
    ui.space(16.0);
    let r = ui.take(ui.d());
    ui.block(r, &[], faint(ui.look), 255);
    ui.space(16.0);
}
fn faint(l: &Look) -> Rgb {
    l.air.mix(l.lift, 0.6)
}
/// A small heading above a few cards.
pub fn group(ui: &mut Ui, t: &str) {
    ui.space(10.0);
    ui.heading(t);
    ui.space(10.0);
}
/// Text in the column that belongs to what is above it.
pub fn note(ui: &mut Ui, t: &str) {
    let c = ui.look.soft;
    ui.text(t, HINT, c);
}

/// A switch that changes nothing as long as something else is off: pale, and instead of what it does it says why.
pub fn waits(ui: &mut Ui, id: &str, label: &str, on: bool, why: &str) {
    let (top, w) = (ui.at, ui.at.w - 16.0 * ui.d() - 20.0);
    ui.greyed(true, |ui| {
        ui.switch(id, label, "", on);
    });
    // The reason isn't pale: somebody has to read it. It stands where the sentence of a switch always is, next to the lower edge of the knob.
    let (y, low, c) = (top.y + ui.measure(label, LABEL, w).h as f32 / ui.s + 1.0, ui.at.y, ui.look.soft);
    let end = (y + ui.write(why, HINT, c, top.x, y, w)).max(low + 1.0);
    ui.say(&format!("{id}/why"), Rect::new(top.x, low, w, end - low), Node::new(Role::Text, why));
    ui.at.y = end;
}
/// The same for one of a few.
pub fn waits_choice(ui: &mut Ui, id: &str, label: &str, all: &[&str], now: usize, why: &str) {
    ui.greyed(true, |ui| {
        ui.choice(id, label, "", all, now);
    });
    ui.space(6.0);
    note(ui, why);
}

/// A `note` with a link behind it, or below it when there is no room. `true` = the link was clicked.
pub fn note_link(ui: &mut Ui, id: &str, t: &str, label: &str) -> bool {
    let top = ui.at;
    let (words, more) = (ui.wide(t, HINT), ui.wide(label, HINT.medium()) + 10.0 + signs::RIGHT.w as f32 * ui.fine());
    note(ui, t);
    if words + 14.0 + more > top.w {
        ui.space(4.0);
        return link(ui, id, label);
    }
    let end = ui.at.y;
    ui.at = kit::ui::At { x: top.x + words + 14.0, y: top.y - 1.0, w: top.w - words - 14.0 };
    let hit = link(ui, id, label);
    ui.at = kit::ui::At { y: end.max(ui.at.y), ..top };
    hit
}

/// "More": one quiet line, and everything in `f` folds open below it.
pub fn more(ui: &mut Ui, id: &str, open: &mut bool, f: impl FnOnce(&mut Ui)) {
    let l = ui.look;
    let label = if *open { t!("Less") } else { t!("More") };
    let r = ui.take(44.0);
    let t = ui.touch(id, r, Node::new(Role::Button, label).hint(if *open { t!("open") } else { t!("closed") }));
    let warm = ui.ease(&format!("{id}/warm"), if t.hover { 1.0 } else { 0.0 }, 0.12);
    if warm > 0.01 {
        ui.block(r, SMALL, l.pan.mix(l.air, warm), 255);
    }
    let ink = l.soft.mix(l.ink, warm);
    let w = ui.wide(label, LABEL);
    let x = r.x + (r.w - w - 26.0) / 2.0;
    // A line of dots on both sides, so it reads as "there is more below".
    let d = ui.d();
    for (a, b) in [(r.x + 14.0, x - 18.0), (x + w + 44.0, r.right() - 14.0)] {
        ui.block(Rect::new(a, r.y + r.h / 2.0 - d / 2.0, (b - a).max(0.0), d), &[], l.air.mix(l.lift, 0.4), 255);
    }
    ui.write_mid(label, LABEL.one_line(), ink, Rect::new(x, r.y, w + 1.0, r.h));
    ui.sign(if *open { &signs::UP } else { &signs::DOWN }, Rect::new(x + w + 8.0, r.y, 18.0, r.h), ink);
    ui.ring(r, t);
    if t.clicked {
        *open = !*open;
        ui.redo = true;
    }
    let k = ui.ease(&format!("{id}/open"), if *open { 1.0 } else { 0.0 }, 0.22);
    if k > 0.004 {
        ui.space(GAP * k);
        let top = ui.at;
        // While it opens, only the upper part shows, and what is below moves down with it.
        let whole = ui.px(Rect::new(0.0, top.y, ui.w, if k > 0.996 { 1e6 } else { ui.h * k * 1.2 }));
        let old = ui.c.clip(Px { h: whole.h.min(1 << 24), ..whole });
        let end = ui.inside(Rect::new(top.x, top.y, top.w, 0.0), f);
        ui.c.unclip(old);
        ui.at.y = top.y + if k > 0.996 { end - top.y } else { (end - top.y).min(ui.h * k * 1.2) };
    }
}

// ---- things to move ----

/// A slider with its value next to it. `widest` is the longest thing the value can be, so that the slider keeps its length.
pub fn bar(ui: &mut Ui, id: &str, name: &str, said: &str, widest: &str, v: f32, range: (f32, f32, f32)) -> Option<f32> {
    let st = LABEL.digits().one_line();
    let w = ui.wide(widest, st).max(ui.wide(said, st)) + 4.0;
    let r = ui.take(30.0);
    let ink = ui.look.ink;
    ui.write_mid(said, st.right(), ink, Rect::new(r.right() - w, r.y, w, r.h));
    ui.slider_in(id, Rect { w: (r.w - w - 18.0).max(60.0), ..r }, name, said, v, range)
}
/// The same with dB, from quiet to loud.
pub fn level(ui: &mut Ui, id: &str, name: &str, v: Db, range: (f32, f32, f32)) -> Option<f32> {
    bar(ui, id, name, &about(v), &about(100.0), v, range)
}

/// A button that stands on a card. The important one is dark, like everywhere.
pub fn push_in(ui: &mut Ui, id: &str, r: Rect, label: &str, icon: Option<&Sprite>, kind: Kind) -> bool {
    if kind != Kind::Quiet {
        return ui.button_in(id, r, label, icon, kind);
    }
    let l = ui.look;
    let d = ui.d();
    let t = ui.touch(id, r, Node::new(Role::Button, label));
    let warm = ui.ease(&format!("{id}/warm"), if t.hover { 1.0 } else { 0.0 }, 0.12);
    let bg = l.lift.mix(l.line, warm);
    let push = if t.down && t.hover { d } else { 0.0 };
    let b = Rect { y: r.y + push, ..r };
    ui.block(b, SMALL, bg, 255);
    if push == 0.0 {
        ui.block(Rect::new(b.x + d, b.bottom() - d, b.w - 2.0 * d, d), &[], bg.shade(-0.14), 255);
    }
    let st = Style::new(14.5).medium().one_line();
    let pic = icon.map_or(0.0, |i| i.w as f32 * ui.fine() + if label.is_empty() { 0.0 } else { 9.0 });
    let w = ui.wide(label, st).min(r.w - pic - 12.0).max(0.0);
    let x = b.x + (b.w - w - pic) / 2.0;
    if let Some(i) = icon {
        ui.sign(i, Rect::new(x, b.y, i.w as f32 * ui.fine(), b.h), l.ink);
    }
    ui.write_mid(label, st, l.ink, Rect::new(x + pic, b.y, w + 1.0, b.h));
    ui.ring(r, t);
    t.clicked
}
/// How wide a button gets with these words.
pub fn push_wide(ui: &Ui, label: &str, icon: Option<&Sprite>) -> f32 {
    ui.wide(label, Style::new(14.5).medium()) + 34.0 + icon.map_or(0.0, |i| i.w as f32 * ui.fine() + 9.0)
}
/// Buttons next to each other on a card, in as many rows as they need. Returns the one that was clicked.
pub fn push(ui: &mut Ui, all: &[(&str, &str, Option<&Sprite>, Kind)]) -> Option<usize> {
    let (mut x, mut y, mut hit) = (ui.at.x, ui.at.y, None);
    for (i, (id, label, icon, kind)) in all.iter().enumerate() {
        let w = push_wide(ui, label, *icon).min(ui.at.w);
        if x > ui.at.x && x + w > ui.at.x + ui.at.w {
            (x, y) = (ui.at.x, y + 46.0);
        }
        if push_in(ui, id, Rect::new(x, y, w, 38.0), label, *icon, *kind) {
            hit = Some(i);
        }
        x += w + 8.0;
    }
    ui.at.y = y + 38.0;
    hit
}

/// A few words that can be clicked, with an arrow behind them.
pub fn link(ui: &mut Ui, id: &str, label: &str) -> bool {
    let l = ui.look;
    let st = Style::new(13.5).medium();
    let (d, sw) = (ui.d(), signs::RIGHT.w as f32 * ui.fine());
    let w = (ui.wide(label, st) + 10.0 + sw).min(ui.at.w);
    let h = ui.measure(label, st, w - 9.0 - sw).h as f32 / ui.s;
    let r = ui.take(h.max(22.0));
    let r = Rect { w, ..r };
    let t = ui.touch(id, r, Node::new(Role::Link, label));
    let warm = ui.ease(&format!("{id}/warm"), if t.hover { 1.0 } else { 0.0 }, 0.12);
    let ink = l.ink;
    ui.write_mid(label, st, ink, Rect { w: w - 9.0 - sw, ..r });
    // The line below it, as wide as the words.
    ui.block(Rect::new(r.x, r.bottom() - 1.0, w - 10.0 - sw, 1.0), &[], l.line.mix(l.ink, warm), 255);
    ui.sign(&signs::RIGHT, Rect::new(r.right() - sw + warm * d, r.y, sw, r.h), ink);
    ui.ring(r.shrink(-3.0, -1.0), t);
    t.clicked
}

// ---- the stairs ----

/// The lowest and the highest step.
pub const STAIRS: (Db, Db) = (30.0, 100.0);
/// How high the highest step is, in dots.
const HIGHEST: i32 = 17;

pub struct Stairs<'a> {
    pub name: &'a str,
    pub value: Db,
    /// Nothing gets louder than this. The stairs end there.
    pub ceiling: Option<Db>,
    /// The person can move it between these.
    pub range: (Db, Db),
    pub him: Pose,
    /// The flag is moved and not the fox.
    pub flag: bool,
    /// Nobody holds this limit right now, and it can't be moved either.
    pub off: bool,
}

/// From quiet to loud as stairs, and the fox sits on the step you picked. Returns the new value while he, or the flag, is moved.
pub fn stairs(ui: &mut Ui, id: &str, s: Stairs) -> Option<Db> {
    let l = ui.look;
    let d = ui.d();
    let (f, (wide_him, high_him)) = (ui.fine(), pets::size(pets::chosen().0));
    // He sits on the highest step, too, and his ears stay below what is above.
    let r = ui.take(((HIGHEST as f32 * d + (high_him + 2) as f32 * f) / d).ceil() * d);
    let dots = (r.w / d).floor() as i32;
    let n = ((dots + 1) / 5).max(8);
    let wide = (n * 5 - 1) as f32 * d;
    let x0 = r.x + ((r.w - wide) / 2.0 / d).floor() * d;
    let (lo, hi) = STAIRS;
    let step = |v: Db| ((v - lo) / (hi - lo) * (n - 1) as f32).clamp(0.0, (n - 1) as f32);
    let held = if s.flag { s.ceiling.unwrap_or(hi) } else { s.value };
    let t = ui.touch(id, r, Node::new(Role::Slider, s.name).value(about(held)).number(held.round(), s.range.0.round(), s.range.1.round(), 1.0).off(s.off));
    let pale = |c: Rgb| if s.off { c.mix(l.lift, 0.75) } else { c };
    let mut v = held;
    if let Some((x, _)) = t.drag {
        v = lo + ((r.x + x - x0 - 2.0 * d) / (wide - 5.0 * d)).clamp(0.0, 1.0) * (hi - lo);
    }
    v += t.steps as f32 + t.pages as f32 * 5.0;
    if let Some(w) = t.wish {
        v = w;
    }
    let most = if s.flag { s.range.1 } else { s.range.1.min(s.ceiling.unwrap_or(f32::MAX)) };
    let v = if v == held { v } else { v.round().clamp(s.range.0, most.max(s.range.0)) };
    let high = |i: i32| 3 + (i * 14 + (n - 1) / 2) / (n - 1);
    let floor = r.bottom();
    let (sits_at, ends_at) = if s.flag { (s.value, s.ceiling.map(|_| v)) } else { (v, s.ceiling) };
    let here = step(sits_at).round() as i32;
    // This output may not even get that far.
    let end = ends_at.map_or(n, |c| step(c).round() as i32 + 1).min(if s.flag { n } else { step(s.range.1).round() as i32 + 1 });
    for i in 0..n {
        let db = lo + (hi - lo) * i as f32 / (n - 1) as f32;
        let (h, c) = if i >= end {
            (1, l.lift)
        } else if i <= here {
            (high(i), if db > 80.0 { l.acc.mix(l.hot, ((db - 80.0) / 8.0).clamp(0.3, 1.0)) } else { l.acc })
        } else {
            (high(i), l.lift)
        };
        let c = pale(c);
        let x = x0 + (i * 5) as f32 * d;
        ui.block(Rect::new(x, floor - h as f32 * d, 4.0 * d, h as f32 * d), &[], c, 255);
        if i < end && i <= here {
            // A lighter edge on top, as on the bars in the panel.
            ui.block(Rect::new(x, floor - h as f32 * d, 4.0 * d, d), &[], c.mix(l.pan, 0.35), 255);
        }
    }
    if ends_at.is_some() && end < n {
        // A little flag where it ends.
        let x = x0 + (end * 5) as f32 * d;
        let top = floor - (high(end) + 9) as f32 * d;
        ui.block(Rect::new(x, top, d, floor - top), &[], l.ink, 255);
        for (k, w) in [5, 7, 7, 5].into_iter().enumerate() {
            ui.block(Rect::new(x + d, top + k as f32 * d, w as f32 * d, d), &[], l.hot, 255);
        }
    }
    // He sits on the lowest step under his feet, so that he never floats.
    let half = wide_him as f32 * f / 2.0;
    let to = (here as f32 * 5.0 + 2.0) * d;
    let to = to.clamp(half.min(wide / 2.0), (wide - half).max(wide / 2.0));
    let at = ui.spring(&format!("{id}/fox"), to, 260.0, 0.78);
    let away = (at - to).abs() / d;
    let paws = wide_him as f32 * f * 0.24;
    let sits = high((((at - paws) / d) / 5.0).floor().max(0.0) as i32);
    let up = ui.ease(&format!("{id}/sits"), sits as f32, 0.08).max(sits as f32 - 1.0) * d + (away * 0.7).min(9.0) * d;
    let him = if away > 2.5 { Pose { doing: Doing::Leap(0.5), mood: Mood::Wide, left: to < at, ..s.him } } else { s.him };
    let foot = (x0 + at, floor - up);
    let pic = pets::draw(&him);
    pic.show(ui, foot, (x0, floor));
    // The keyboard is on whatever moves: him, or the flag.
    if s.flag && end < n {
        let x = x0 + (end * 5) as f32 * d;
        ui.ring(Rect::new(x, floor - (high(end) + 9) as f32 * d, 8.0 * d, (high(end) + 9) as f32 * d), t);
    } else {
        // Around all of him, with the tail.
        ui.ring(Rect::new(foot.0 - pic.mid as f32 * f, foot.1 - pic.foot as f32 * f, pic.pic.w as f32 * f, pic.foot as f32 * f), t);
    }
    (v != held).then_some(v)
}
/// The numbers below the stairs.
pub fn stairs_numbers(ui: &mut Ui) {
    let (l, d) = (ui.look, ui.d());
    let r = ui.take(18.0);
    let n = (((r.w / d).floor() as i32 + 1) / 5).max(8);
    let wide = (n * 5 - 1) as f32 * d;
    let x0 = r.x + ((r.w - wide) / 2.0 / d).floor() * d;
    for v in [40, 60, 80, 100] {
        let i = ((v as f32 - STAIRS.0) / (STAIRS.1 - STAIRS.0) * (n - 1) as f32).round();
        let x = x0 + (i * 5.0 + 2.0) * d;
        ui.write(&v.to_string(), Style::new(12.5).digits().center().one_line(), l.soft, (x - 20.0).min(r.right() - 34.0), r.y, 40.0);
    }
}

// ---- the night ----

/// A day from noon to noon as a strip of sky, with the night in it. Both ends can be moved. Minutes since midnight.
pub fn night(ui: &mut Ui, id: &str, from: u32, to: u32) -> Option<(u32, u32)> {
    let l = ui.look;
    let d = ui.d();
    let r = ui.take(14.0 * d);
    let sky = Rect::new(r.x, r.y + 2.0 * d, r.w, 10.0 * d);
    let (day, dark) = if l.night { (Rgb(0xDE9A6C), Rgb(0x150E22)) } else { (Rgb(0xFFEBD2), Rgb(0x43263F)) };
    let knob = 5.0 * d;
    let free = r.w - knob;
    let place = |m: u32| (m + 720) % 1440;
    let at = |m: u32| r.x + place(m) as f32 / 1440.0 * free;
    let (mut a, mut b) = (from, to);
    let mut hit = false;
    let mut held = [Touch::default(); 2];
    for (k, name) in [t!("The night begins"), t!("The night ends")].into_iter().enumerate() {
        let m = if k == 0 { from } else { to };
        let key = format!("{id}/{}", if k == 0 { "from" } else { "to" });
        let t = ui.touch(&key, Rect::new(at(m) - 6.0, r.y, knob + 12.0, r.h), Node::new(Role::Slider, name).value(hour(m)).number(place(m) as f32 / 15.0, 0.0, 95.0, 1.0));
        let mut p = place(m) as i32;
        if let Some((x, _)) = t.drag {
            p = (((at(m) - 6.0 + x - knob / 2.0 - r.x) / free * 96.0).round() as i32 * 15).clamp(0, 1425);
        }
        p += t.steps * 15 + t.pages * 60;
        if let Some(w) = t.wish {
            p = w.round() as i32 * 15;
        }
        let n = (p.rem_euclid(1440) as u32 + 720) % 1440;
        // Two ends at the same place would be no night at all.
        if n != m && n != if k == 0 { b } else { a } {
            hit = true;
            if k == 0 { a = n } else { b = n }
        }
        held[k] = t;
    }
    let is_night = |m: u32| if a <= b { (a..b).contains(&m) } else { m >= a || m < b };
    ui.block(sky, SMALL, day, 255);
    // The night in one or two pieces, on the grid of dots.
    let cells = (sky.w / d).round() as i32;
    let minute = |i: i32| ((((i as f32 * d - knob / 2.0) / free).clamp(0.0, 0.9999) * 1440.0) as u32 + 720) % 1440;
    let mut i = 0;
    let mut longest = (0, 0);
    let mut lightest = (0, 0);
    while i < cells {
        let n = is_night(minute(i));
        let first = i;
        while i < cells && is_night(minute(i)) == n {
            i += 1;
        }
        if n {
            let q = Rect::new(sky.x + first as f32 * d, sky.y, (i - first) as f32 * d, sky.h);
            let whole = first == 0 || i == cells;
            ui.block(q, if whole { SMALL } else { &[] }, dark, 255);
            if i - first > longest.1 - longest.0 {
                longest = (first, i);
            }
        } else if i - first > lightest.1 - lightest.0 {
            lightest = (first, i);
        }
    }
    if longest.1 - longest.0 > 16 {
        let mid = sky.x + ((longest.0 + longest.1) / 2) as f32 * d;
        ui.sign(&signs::MOON, Rect::new(mid - 4.0 * d, sky.y, 7.0 * d, sky.h), Rgb(0xFFE9DA));
        for (x, y) in [(-9, 3), (7, 2), (11, 6), (-13, 7)] {
            if longest.1 - longest.0 > 34 {
                ui.block(Rect::new(mid + x as f32 * d, sky.y + y as f32 * d, d, d), &[], Rgb(0xB79BC4), 255);
            }
        }
    }
    if lightest.1 - lightest.0 > 14 {
        let mid = sky.x + ((lightest.0 + lightest.1) / 2) as f32 * d;
        ui.sign(&signs::SUN, Rect::new(mid - 4.0 * d, sky.y, 7.0 * d, sky.h), if l.night { Rgb(0xFFF3DC) } else { Rgb(0xE8903C) });
    }
    for (k, m) in [(0, a), (1, b)] {
        let q = Rect::new(((at(m) - r.x) / d).round() * d + r.x, r.y, knob, r.h);
        ui.block(q, SMALL, l.acc, 255);
        ui.block(q.shrink(d, d), &[], if held[k].down { l.white_shade } else { l.white }, 255);
        ui.ring(q, held[k]);
    }
    // The times below, never on top of each other.
    let st = LABEL.digits().one_line();
    let t = ui.take(24.0);
    let (ta, tb) = (hour(a), hour(b));
    let (wa, wb) = (ui.wide(&ta, st) + 2.0, ui.wide(&tb, st) + 2.0);
    let fit = |x: f32, w: f32| (x + knob / 2.0 - w / 2.0).clamp(r.x, r.right() - w);
    let (mut xa, mut xb) = (fit(at(a), wa), fit(at(b), wb));
    let (left, right) = if xa <= xb { (&mut xa, &mut xb) } else { (&mut xb, &mut xa) };
    let need = if at(a) <= at(b) { wa } else { wb } + 10.0;
    if *right - *left < need {
        let mid = (*left + *right) / 2.0;
        (*left, *right) = ((mid - need / 2.0).max(r.x), (mid - need / 2.0).max(r.x) + need);
    }
    ui.write(&ta, st, l.ink, xa, t.y + 3.0, wa);
    ui.write(&tb, st, l.ink, xb, t.y + 3.0, wb);
    hit.then_some((a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};
    #[test]
    fn moments_are_said_like_people_do() {
        assert!(when(SystemTime::now() - Duration::from_secs(125)).starts_with("2 "));
        // Tuesday, 29 December 2026, 04:00 in Greenwich and 05:00 in Poland.
        let now = 1_798_502_400 + 4 * 3600;
        let at = |hours: i64, offset: i64| moment(now, now - hours * 3600, offset);
        assert_eq!(at(3, 60), hour(2 * 60));
        assert_eq!(at(6, 60), t!("yesterday, {}", hour(23 * 60)));
        assert_eq!(at(48, 60), format!("{}, {}", t!("Sunday"), hour(5 * 60)));
        // The same moment is another day in New York and in New Zealand.
        assert_eq!(at(0, -300), hour(23 * 60));
        assert_eq!(at(24, -300), t!("yesterday, {}", hour(23 * 60)));
        assert_eq!(at(72, 780), format!("{}, {}", t!("Saturday"), hour(17 * 60)));
        assert_eq!(at(240, 60), t!("{} days ago", 10));
        assert!((-720..=840).contains(&offset()));
    }
}
