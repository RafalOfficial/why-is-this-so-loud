//! "What was that?": the last loud moments with what was done, and the fox's week as a card to show around.
use super::{
    Desert, Now, SAND, alive, icons,
    parts::{GAP, HINT, LABEL, PAD, link, note, push, topic, when},
};
use crate::{
    balloon,
    pets::{self, Mood, Pose},
};
use base::{
    Cmd,
    loud::{Caught, CaughtKind, LoudCmd, ProgramKey, Week},
    t,
};
use kit::*;
use std::time::SystemTime;

/// So many are shown at first.
const FIRST: usize = 4;
/// How much louder a program may be after "A little louder is fine", and at most.
const ROOM: f32 = 3.0;
const MOST: f32 = 24.0;
/// While a limit takes everything far down, the volume part gives a plus of 12 dB at most (`most_plus` there).
fn most(n: &Now) -> f32 {
    MOST - n.loud.output.as_ref().map_or(0.0, |o| (n.set.loud.target - o.target).clamp(0.0, 12.0))
}

/// What the person said about a moment, so that it can be taken back.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    at: SystemTime,
    program: ProgramKey,
    name: String,
    /// Offset and exemption from before.
    before: (f32, bool),
    text: String,
}

pub fn page(ui: &mut Ui, n: &mut Now) {
    let loud = n.loud.clone();
    let all = &loud.caught;
    if all.is_empty() {
        ui.card("nothing", PAD, |ui| {
            ui.heading(if n.set.loud.remember_caught { t!("Nothing so far") } else { t!("The list is switched off") });
            ui.space(4.0);
            let l = &n.set.loud;
            if !l.even && !l.guard {
                // Nobody stomps on anything then.
                note(ui, &t!("Works only while \"{}\" or \"{}\" is on.", t!("Turn loud programs down to it"), t!("Blast guard")));
            } else if l.remember_caught {
                note(ui, t!("When something gets much too loud, it shows up here with its name and the time."));
            } else if l.guard {
                note(ui, t!("The fox still stomps on whatever gets too loud. He just doesn't write it down."));
            }
        });
        ui.space(GAP);
    }
    // The one that was open may have dropped out of the list.
    n.keep.moment = n.keep.moment.filter(|t| all.iter().any(|c| c.at == *t));
    let many = if n.keep.open.contains("caught") { all.len() } else { FIRST };
    for (i, c) in all.iter().take(many).enumerate() {
        moment(ui, n, c, i);
    }
    if all.len() > FIRST {
        let open = n.keep.open.contains("caught");
        ui.space(2.0);
        let words = if open { t!("Only the newest").to_string() } else { t!("Show all {}", all.len()) };
        if link(ui, "caught/all", &words) {
            if open {
                n.keep.open.remove("caught");
            } else {
                n.keep.open.insert("caught");
            }
            ui.redo = true;
        }
        ui.space(GAP);
    }
    week(ui, n, &loud.week);
    topic(ui, "list", &signs::LIST, |ui| {
        let on = n.set.loud.remember_caught;
        n.flag(ui, "remember", t!("Keep this list"), t!("Only the name of the program, the time and how loud. It stays on this PC."), on, |s, v| s.loud.remember_caught = v);
        if !all.is_empty() {
            ui.space(12.0);
            if push(ui, &[("caught/clear", t!("Clear the list"), Some(&signs::TRASH), Kind::Quiet)]).is_some() {
                n.keep.said = None;
                n.hub.send(Cmd::Loud(LoudCmd::ClearCaught));
            }
        }
    });
}

fn sentence(c: &Caught) -> String {
    let (would, kept) = (c.would_be.round(), c.kept_at.round());
    match c.kind {
        CaughtKind::Blast => t!("Suddenly about {} dB. The fox held it at about {}.", would, kept),
        CaughtKind::FirstSound => t!("Loud from its first moment: about {} dB. The fox held it at about {}.", would, kept),
        CaughtKind::VolumeJump => t!("Windows' volume jumped to about {} dB and nobody touched it. The fox put it back.", would),
    }
}

fn moment(ui: &mut Ui, n: &mut Now, c: &Caught, i: usize) {
    let id = format!("caught/{i}");
    // The newest one is open, unless another one was clicked.
    let open = n.keep.moment.map_or(i == 0, |t| t == c.at);
    ui.card(&id, 14.0, |ui| {
        let l = ui.look;
        let d = ui.d();
        let top = ui.at;
        let icon = icons::SIZE as f32 * d;
        let x = top.x + icon + 16.0;
        let time = when(c.at);
        let tw = ui.wide(&time, HINT) + 2.0;
        let words = sentence(c);
        let w = top.x + top.w - x;
        let h = 22.0 + ui.measure(&words, HINT, w).h as f32 / ui.s;
        let r = Rect::new(top.x, top.y, top.w, h.max(icon));
        if !open {
            let t = ui.touch(&format!("{id}/open"), r, Node::new(Role::Button, c.name.as_str()).value(format!("{time}. {words}")).hint(t!("Shows what can be done about it.")));
            if t.hover {
                ui.block(r.shrink(-7.0, -7.0), SMALL, l.air.mix(l.lift, 0.45), 255);
            }
            ui.ring(r.shrink(-3.0, -3.0), t);
            if t.clicked {
                n.keep.moment = Some(c.at);
                ui.redo = true;
            }
        } else {
            ui.say(&format!("{id}/name"), r, Node::new(Role::Text, c.name.as_str()).value(format!("{time}. {words}")));
        }
        if c.kind == CaughtKind::VolumeJump {
            ui.block(Rect::new(top.x, top.y, icon, icon), SMALL, l.lift, 255);
            ui.sign(&signs::SPEAKER, Rect::new(top.x, top.y, icon, icon), l.ink);
        } else {
            let exe = n.loud.programs.iter().find(|p| p.key == c.program).map(|p| p.exe.clone()).unwrap_or_default();
            let colour = crate::scene::colour_of(&c.program);
            n.keep.icons.draw(ui, &exe, &c.name, colour, top.x, top.y);
        }
        let name = if c.kind == CaughtKind::VolumeJump { t!("Windows' volume") } else { c.name.as_str() };
        ui.write(name, LABEL.one_line(), l.ink, x, top.y, w - tw - 12.0);
        ui.write(&time, HINT.right().one_line(), l.soft, top.x + top.w - tw - 1.0, top.y, tw + 1.0);
        ui.write(&words, HINT, l.soft, x, top.y + 22.0, w);
        ui.at.y = r.bottom();
        if open {
            ui.space(10.0);
            ui.at.y = ui.inside(Rect::new(x, ui.at.y, w, 0.0), |ui| {
                bars(ui, c);
                ui.space(12.0);
                answers(ui, n, c, &id);
            });
        }
    });
    ui.space(8.0);
}

/// How loud it was kept, and in stripes how loud it would have been.
fn bars(ui: &mut Ui, c: &Caught) {
    let l = ui.look;
    let d = ui.d();
    let r = ui.take(4.0 * d);
    let n = ((r.w / d) as i32 + 1) / 3;
    let at = |i: i32| 30.0 + (110.0 - 30.0) * (i as f32 + 0.5) / n as f32;
    for i in 0..n {
        let x = r.x + (i * 3) as f32 * d;
        if at(i) <= c.kept_at {
            ui.block(Rect::new(x, r.y, 2.0 * d, 4.0 * d), &[], l.acc, 255);
        } else if at(i) <= c.would_be {
            ui.block(Rect::new(x, r.y, 2.0 * d, d), &[], l.hot, 255);
            ui.block(Rect::new(x, r.y + 2.0 * d, 2.0 * d, d), &[], l.hot, 255);
        } else {
            ui.block(Rect::new(x, r.y, 2.0 * d, 4.0 * d), &[], l.lift, 255);
        }
    }
}

fn answers(ui: &mut Ui, n: &mut Now, c: &Caught, id: &str) {
    if let Some(s) = n.keep.said.clone().filter(|s| s.at == c.at) {
        let ink = ui.look.ink;
        ui.text(&s.text, Style::new(14.0).medium(), ink);
        ui.space(6.0);
        if link(ui, &format!("{id}/undo"), t!("Take it back")) {
            set(n, &s.program, &s.name, s.before.0, s.before.1);
            n.keep.said = None;
        }
        return;
    }
    if c.kind == CaughtKind::VolumeJump {
        if n.set.loud.undo_jumps && link(ui, &format!("{id}/jumps"), t!("Stop putting it back")) {
            n.change(|s| s.loud.undo_jumps = false);
        }
        return;
    }
    let mine = n.set.program(&c.program);
    if super::programs::alone(n.hub, &c.program) {
        note(ui, t!("The fox leaves this program alone by now."));
        return;
    }
    let most = most(n);
    if mine.offset >= most {
        note(ui, t!("It is as loud as you want it."));
        return;
    }
    let (fine, always, off) = (format!("{id}/fine"), format!("{id}/always"), super::programs::off(&n.set));
    let mut hit = None;
    ui.greyed(off, |ui| hit = push(ui, &[(&fine, t!("A little louder is fine"), None, Kind::Quiet), (&always, t!("Always let it be this loud"), None, Kind::Quiet)]));
    if off {
        ui.space(6.0);
        note(ui, &t!("Works only while \"{}\" is on.", t!("Turn loud programs down to it")));
    }
    if let Some(i) = hit {
        // As loud as it was then, compared with everything else now. The guard stays awake for whatever goes past that.
        let loudness = n.loud.output.as_ref().map_or(c.kept_at, |o| o.number());
        let top = n.loud.output.as_ref().and_then(|o| o.ceiling).unwrap_or(f32::MAX);
        let then = (c.would_be - loudness).round().clamp((mine.offset + ROOM).min(most), most);
        let offset = if i == 0 { (mine.offset + ROOM).min(most) } else { then };
        let text = if i == 1 && top < c.would_be {
            t!("{} may be louder from now on, up to your highest level.", c.name)
        } else if i == 1 && loudness + offset >= c.would_be - 1.0 {
            t!("{} may be as loud as that from now on.", c.name)
        } else {
            t!("{} may be {} dB louder from now on.", c.name, (offset - mine.offset).round())
        };
        n.keep.said = Some(Said { at: c.at, program: c.program.clone(), name: c.name.clone(), before: (mine.offset, mine.exempt), text });
        n.keep.moment = Some(c.at);
        set(n, &c.program, &c.name, offset, false);
        ui.redo = true;
    }
}
fn set(n: &Now, k: &ProgramKey, name: &str, offset: f32, exempt: bool) {
    super::programs::change(n.hub, k, name, |e| (e.offset, e.exempt) = (offset, exempt));
}

// ---- the fox's week ----

fn week(ui: &mut Ui, n: &mut Now, w: &Week) {
    let d = ui.d();
    let r = ui.take(WEEK_HIGH as f32 * d);
    postcard(ui, &mut n.keep.week, w, r);
    ui.space(10.0);
    let done = n.keep.copied.is_some_and(|t| ui.now - t < 2.5);
    let label = if done { t!("Copied. Paste it anywhere") } else { t!("Copy as a picture") };
    if push(ui, &[("week/copy", label, Some(if done { &signs::CHECK } else { &signs::COPY }), Kind::Quiet)]).is_some() {
        if window::copy_picture(&week_picture(w, ui.look)) {
            n.keep.copied = Some(ui.now);
            ui.redo = true;
        }
    }
    if done {
        ui.later(0.5);
    }
    ui.space(GAP + 6.0);
}

const WEEK_HIGH: i32 = 74;

/// The card of the week on its own, big enough for a chat.
pub fn week_picture(w: &Week, look: &Look) -> kit::image::Image {
    window::picture(&mut Postcard(w.clone(), Desert::default()), 600.0, WEEK_HIGH as f32 * 3.0, 2.0, look, false)
}
struct Postcard(Week, Desert);
impl View for Postcard {
    fn name(&self) -> &'static str {
        "week"
    }
    fn draw(&mut self, ui: &mut Ui) {
        let r = Rect::new(0.0, 0.0, ui.w, ui.h);
        let Postcard(w, back) = self;
        postcard(ui, back, w, r);
    }
}

/// The desert, the fox on what he stomped flat, and the numbers of the week.
fn postcard(ui: &mut Ui, back: &mut Desert, w: &Week, r: Rect) {
    let l = ui.look;
    let (d, f) = (ui.d(), ui.fine());
    let (dw, dh) = ((r.w / f).ceil() as i32, (r.h / f).round() as i32);
    let old = ui.c.clip(ui.px(r));
    (back.stars, back.ground) = (60, SAND);
    let mut s = back.get(dw, dh, dh + 34, 40, l.night).clone();
    // Flat, but still in their colours: all the balloons he let the air out of.
    let heap = [(0, 60, Rgb(0x7D5A9E)), (4, 52, Rgb(0xE8604C)), (-3, 54, Rgb(0x3F9E97)), (2, 44, Rgb(0xF0B23E))];
    let many = match w.stomps {
        0 => 0,
        1..=3 => 1,
        4..=14 => 2,
        15..=39 => 3,
        _ => 4,
    };
    let (mid, floor) = (dw - 44, dh - SAND + 2);
    for (k, (x, wide, c)) in heap.iter().take(many).enumerate() {
        let flat = balloon::flat(*c, *wide, l.night);
        s.put(&flat, mid + x - wide / 2, floor - k as i32 * 5 - flat.h);
    }
    let mood = if w.stomps == 0 { Mood::Asleep } else { Mood::Cool };
    let him = pets::draw(&Pose { mood, t: alive(ui, 3.0), ..Default::default() });
    him.stand(&mut s, mid + 6, floor - many as i32 * 5 + if many > 0 { 1 } else { -1 });
    ui.sprite_fine(&s, r.x, r.y);
    ui.c.unclip(old);
    // Stepped corners, like every other card.
    let q = ui.px(r);
    if r.x > 0.0 {
        for (x, y) in [(q.x, q.y), (q.x + q.w - ui.dot, q.y), (q.x, q.y + q.h - ui.dot), (q.x + q.w - ui.dot, q.y + q.h - ui.dot)] {
            ui.c.fill(Px::new(x, y, ui.dot, ui.dot), l.pan);
        }
    }
    let x = r.x + 20.0;
    let wide = r.w - 20.0 - 58.0 * d;
    let small = Style::new(14.5).medium();
    ui.write(t!("The fox's week"), small.one_line(), l.ink, x, r.y + 14.0, wide);
    let big = if w.stomps == 1 { t!("1 stomp").to_string() } else { t!("{} stomps", w.stomps) };
    let y = r.y + 42.0;
    let fits = |t: i32| dots::knows(&big) && (dots::width(&big) * t) as f32 * d <= wide;
    let mut h = 14.0 * d;
    if fits(2) {
        ui.dots(&big, x, y, 2, l.ink);
    } else if fits(1) {
        ui.dots(&big, x, y, 1, l.ink);
        h = 7.0 * d;
    } else {
        ui.write(&big, Style::new(30.0).bold().one_line(), l.ink, x, y - 6.0, wide);
    }
    let mut lines = vec![];
    if let Some((name, over)) = &w.worst {
        lines.push(t!("Worst: {}, {} dB too loud.", name, over.round()));
    }
    if let (Some(a), true) = (w.average, w.hours >= 1.0) {
        lines.push(t!("{} hours of sound, about {} dB on average.", w.hours.round(), a.round()));
    }
    if w.stomps == 0 {
        lines.insert(0, t!("A quiet week. He slept well.").into());
    }
    let words = lines.join("\n");
    let st = Style::new(14.0).lines(4);
    ui.write(&words, st, l.ink, x, y + h + 10.0, wide);
    // Who made it, for the ones who see it in a chat.
    let own = Style::new(12.5).one_line();
    let foot = Rgb(if l.night { 0xC3AECD } else { 0xFFE9DA });
    ui.write("Why Is This So Loud?", own, foot, x, r.bottom() - 6.0 - 12.5 * 1.4, wide);
    ui.say("week/card", r, Node::new(Role::Picture, t!("The fox's week")).value(format!("{big}. {words}")));
}
