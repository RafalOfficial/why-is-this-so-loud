//! The small notes: a piece of desert on the left, a line or two on the right, at most one button.
use super::{
    Even, back,
    big::{self, Course, Link},
    queue::{Item, Queue},
    scene::spring,
    words::{self, Act, Say, Way},
};
use crate::{
    art::{self, Dots, Light},
    balloon::{self, Balloons},
    carpet,
    fox::{Mood, Wears},
    panel::percent,
    pets::{self, Pose},
    settings::parts::{self, climb},
};
use base::{
    Cmd, Hub,
    hub::Show,
    loud::LoudCmd,
    pods::{Battery, Part, Shape as Form},
    settings::MyMic,
    sound::{Busy, SoundCmd},
    t,
};
use kit::*;
use std::{cell::RefCell, f32::consts::PI, rc::Rc, time::SystemTime};

/// Width in units, rounded to whole dots. A long word on the button makes it wider.
const WIDE: f32 = 360.0;
const WIDEST: f32 = 430.0;
/// The picture in units, and how many fine dots it has at least.
const PIC: (f32, i32) = (94.0, 42);
const LOW: (f32, i32) = (84.0, 40);
const PAD: f32 = 14.0;
/// The small batteries are so many fine dots high.
const ICONS: f32 = art::SMALL as f32;

/// The button was pressed and something is on its way.
struct Going {
    /// The note it belongs to, see [`Item::number`].
    number: u32,
    address: u64,
    course: Course,
}

pub struct Note {
    hub: Rc<dyn Hub>,
    queue: Rc<RefCell<Queue>>,
    /// The queue has a clock of its own, because notes come from outside of this window: the difference.
    base: Option<f64>,
    going: Option<Going>,
    /// The last volume and since when it's that.
    volume: (String, f64),
    /// The note this window was opened with, and the one it showed last.
    first: Option<u32>,
    last: Option<Item>,
    even: Even,
    /// The loudness while its slider is moved, and where a click on it leads.
    pulled: Option<f32>,
    way: parts::Way,
    balloons: RefCell<Balloons>,
}

/// What the picture on the left needs to know.
struct Shot<'a> {
    what: &'a Show,
    going: Option<f32>,
    /// Seconds since the note came.
    t: f32,
    /// How far up the plank is, 0 to 1.
    plank: f32,
    /// Its size in fine dots.
    w: i32,
    h: i32,
    look: &'a Look,
    still: bool,
}

impl Note {
    pub fn new(hub: Rc<dyn Hub>, queue: Rc<RefCell<Queue>>) -> Note {
        Note { hub, queue, base: None, going: None, volume: Default::default(), first: None, last: None, even: Even::default(), pulled: None, way: None, balloons: RefCell::default() }
    }

    /// What stands for the output that plays now.
    fn output(&self, name: &str, night: bool) -> Vec<Sprite> {
        let (sound, pods, loud) = (self.hub.sound(), self.hub.pods(), self.hub.loud());
        let end = sound.outputs.iter().find(|o| words::short(o) == name).or(sound.outputs.iter().find(|o| o.default));
        if let Some(a) = end.and_then(|e| e.address) {
            return match pods.pairs.iter().find(|p| p.address == a).map(|p| p.shape) {
                Some(Form::Buds) => [false, true].map(|right| art::one_bud(right).paint(night)).into(),
                shape => vec![art::headphones(shape != Some(Form::OverEar)).paint(night)],
            };
        }
        let on_ears = loud.output.as_ref().is_some_and(|o| o.headphones && end.is_none_or(|e| e.id == o.id));
        vec![if on_ears { art::headphones(true).paint(night) } else { art::speaker(night) }]
    }

    /// The picture on the left, and seconds until it changes.
    fn picture(&self, p: &Shot) -> (Sprite, Option<f32>) {
        let (night, t, w, h, what) = (p.look.night, p.t, p.w, p.h, p.what);
        // He looks out over the sand, with the sun or the moon behind him.
        let is_fox = p.going.is_none() && matches!(what, Show::Connected(_) | Show::ConnectFailed(..) | Show::Fixed { .. } | Show::MicMuted(true) | Show::Caught(_) | Show::Say(_) | Show::Case(_) | Show::AskConnect(_) | Show::NewPair(_));
        let (mut s, floor) = back::note(w, h, is_fox, night);
        let rise = if p.still { 1.0 } else { spring(t - 0.05, 2.1, if is_fox { 0.78 } else { 0.55 }) };
        let mut next: Option<f32> = (!p.still && t < 0.8).then_some(0.0);
        let mut soon = |s: f32| {
            if !p.still {
                next = Some(next.map_or(s, |n: f32| n.min(s)));
            }
        };
        let mid = |o: &Sprite| (w - o.w) / 2;
        // Things come up from behind the dune.
        let stand = |s: &mut Sprite, o: &Sprite, x: i32, rise: f32| {
            if rise > 0.5 {
                back::shadow(s, x, o.w, floor, night);
            }
            art::put_cut(s, o, x, floor + 1 - (o.h as f32 * rise).round() as i32, floor + 1);
        };
        // Two next to each other, the second one a moment later.
        let two = |s: &mut Sprite, a: &Dots, b: &Dots| {
            for (i, o) in [a, b].into_iter().enumerate() {
                let r = if p.still { 1.0 } else { spring(t - 0.05 - 0.08 * i as f32, 2.1, 0.55) };
                stand(s, &o.paint(night), if i == 0 { w / 2 - o.w - 1 } else { w / 2 + 1 }, r);
            }
        };

        if let Some(g) = p.going {
            // Two buds that can't wait, one after the other.
            for i in 0..2 {
                let k = (g * 1.7 + i as f32 * 0.5).fract();
                let up = if p.still { 0.0 } else { (k * PI).sin() * 6.0 };
                let b = art::flying_bud(0.5, i == 1, night);
                let x = w / 2 - b.w - 2 + i * (b.w + 4);
                back::shadow(&mut s, x + 1, b.w - (up / 2.0) as i32, floor, night);
                s.put(&b, x, floor + 1 - b.h - up.round() as i32);
            }
            soon(0.04);
            return (s, next);
        }
        let mut fox = |s: &mut Sprite, mut f: Pose, happy: f32| {
            f.t = if p.still { 0.0 } else { t };
            // With the tail around his feet he fits into the picture. For a hush he needs a paw.
            if f.mood != Mood::Hush {
                f.doing = pets::Doing::Quiet(99.0);
            }
            if t < happy || p.still && happy > 0.0 {
                f.mood = Mood::Happy;
                soon(0.06);
            } else {
                soon(0.1);
            }
            // As much of him as there is room for, from his ears down.
            let (_, high) = pets::size(pets::chosen().0);
            let ground = (high + 4).max(floor + 1);
            let mut him = pets::draw(&f);
            if ground > floor + 1 {
                // Only a tip of his tail would look out behind him.
                for y in 0..him.pic.h {
                    (0..him.mid - 18).for_each(|x| him.pic.clear(x, y));
                }
            }
            him.stand(s, w / 2, ground + ((1.0 - rise) * high as f32).round() as i32);
            back::front(s, floor - 2, night);
        };
        match what {
            Show::Volume { muted, ceiling, .. } => {
                // A balloon pushes against the carpet, and he looks over it.
                let y = h - 9 - (p.plank.clamp(0.0, 1.0) * (h - 37) as f32).round() as i32;
                if !*muted {
                    let glow = if *ceiling { balloon::GLOWS - 1 } else { balloon::GLOWS / 3 };
                    self.balloons.borrow_mut().get(Rgb(0x3F9E97), 30, glow, night).put(&mut s, w / 2, y + 4, 0);
                }
                let face = pets::face(if *muted { Mood::Blink } else if *ceiling { Mood::Angry } else { Mood::Calm });
                s.put(&face, mid(&face), y + 1 - face.h);
                carpet::lay(&mut s, 1, w - 2, |_| y + 1, |_, _| 0, night);
            }
            Show::Connected(a) => {
                let pods = self.hub.pods();
                let over = pods.pairs.iter().find(|p| p.address == *a).is_none_or(|p| p.shape != Form::Buds);
                fox(&mut s, Pose { wears: if over { Wears::Headphones } else { Wears::Buds }, ..Default::default() }, 1.6);
            }
            Show::ConnectFailed(..) => fox(&mut s, Pose { look: (-0.6, 0.6), ..Default::default() }, 0.0),
            Show::Fixed { ok, .. } => {
                if *ok {
                    fox(&mut s, Pose::default(), 1.6)
                } else {
                    fox(&mut s, Pose { look: (-1.0, 0.4), ..Default::default() }, 0.0)
                }
            }
            Show::MicMuted(true) => fox(&mut s, Pose { mood: Mood::Hush, ..Default::default() }, 0.0),
            Show::Caught(_) => {
                fox(&mut s, Pose { mood: Mood::Angry, ..Default::default() }, 0.0);
                if p.still || t > 0.22 {
                    let o = art::shh();
                    s.put(&o, w - o.w - 1, (h - 42).max(0) / 2 + if !p.still && t < 0.28 { 1 } else { 0 });
                }
            }
            Show::MicMuted(false) | Show::CallQuality { .. } => {
                let o = art::mic(night);
                stand(&mut s, &o, mid(&o), rise);
            }
            Show::Disconnected(_) => {
                let o = art::shut_case().paint(night);
                stand(&mut s, &o, mid(&o), rise);
                art::light(&mut s, mid(&o), floor + 1 - (o.h as f32 * rise).round() as i32, Light::Off, night);
            }
            Show::Moved(_) => {
                // One of them has just hopped over to the phone.
                let o = art::phone(night);
                let b = art::flying_bud(0.5, false, night);
                let left = (w - o.w - b.w - 2) / 2;
                stand(&mut s, &o, left + b.w + 2, 1.0);
                let k = if p.still { 1.0 } else { ((t - 0.15) / 0.5).clamp(0.0, 1.0) };
                let x = -b.w + ((left + b.w) as f32 * k).round() as i32;
                back::shadow(&mut s, x, b.w, floor, night);
                s.put(&b, x, floor + 1 - b.h - ((k * PI).sin() * 13.0).round() as i32);
            }
            Show::BatteryLow { parts, .. } => {
                let buds: Vec<_> = parts.iter().filter(|p| matches!(p.0, Part::Left | Part::Right)).collect();
                if buds.len() > 1 {
                    let of = |right| art::poured(art::one_bud(right), buds.iter().find(|b| (b.0 == Part::Right) == right).map_or(10, |b| b.1) as f32 / 100.0, false);
                    two(&mut s, &of(false), &of(true));
                } else {
                    let (part, v) = parts.first().copied().unwrap_or((Part::Whole, 10));
                    let o = match part {
                        Part::Left => art::turned_bud(false, 3),
                        Part::Right => art::turned_bud(true, 3),
                        Part::Case => art::shut_case(),
                        Part::Whole => art::headphones(false),
                    };
                    let o = art::poured(o, v as f32 / 100.0, false).paint(night);
                    stand(&mut s, &o, mid(&o), rise);
                    if part == Part::Case {
                        art::light(&mut s, mid(&o), floor + 1 - (o.h as f32 * rise).round() as i32, Light::Red, night);
                    }
                }
            }
            Show::BatteryFull(_) => {
                // It fills up to the edge.
                let k = if p.still { 1.0 } else { (0.5 + (t - 0.25) * 0.7).clamp(0.5, 1.0) };
                let o = art::battery(k, k < 1.0, Some(t), night);
                stand(&mut s, &o, mid(&o), rise);
                if k < 1.0 {
                    soon(0.04);
                }
            }
            Show::Uneven { part, .. } => {
                let of = |right| {
                    let weak = (*part == Part::Right) == right;
                    art::poured(art::one_bud(right), if weak { 0.2 } else { 0.8 }, !weak)
                };
                two(&mut s, &of(false), &of(true));
            }
            Show::Dropped(_) | Show::SoundSystemGone => {
                // The sound doesn't get far.
                let (o, up) = if let Show::Dropped(_) = what { (art::one_bud(false).paint(night), 25) } else { (art::speaker(night), 20) };
                let waves = art::waves(true, night);
                let x = (w - o.w - 1 - waves.w) / 2;
                stand(&mut s, &o, x, rise);
                if p.still || t > 0.3 {
                    s.put(&waves, x + o.w + 1, floor - up);
                }
            }
            Show::OutputChanged { name } => {
                let all = self.output(name, night);
                let wide: i32 = all.iter().map(|o| o.w).sum::<i32>() + 2 * (all.len() as i32 - 1);
                let mut x = (w - wide) / 2;
                for o in &all {
                    stand(&mut s, o, x, rise);
                    x += o.w + 2;
                }
            }
            Show::Update(_) => {
                // It falls from the sky.
                let o = art::parcel(night);
                let k = if p.still { 1.0 } else { spring(t - 0.05, 1.7, 0.6) };
                back::shadow(&mut s, mid(&o), (o.w as f32 * k.clamp(0.2, 1.0)) as i32, floor, night);
                art::put_cut(&mut s, &o, mid(&o), floor + 1 - o.h - ((1.0 - k) * 45.0).round() as i32, floor + 1);
            }
            Show::Several => {
                let o = art::small_case(night);
                for (i, (x, y)) in [(w / 2 - 9, 12), (w / 2 - 19, 0), (w / 2 + 1, 0)].into_iter().enumerate() {
                    let k = if p.still { 1.0 } else { spring(t - 0.05 - 0.07 * (2 - i) as f32, 2.1, 0.55) };
                    art::put_cut(&mut s, &o, x, floor + 1 - y - (o.h as f32 * k).round() as i32, floor + 1);
                }
            }
            Show::Say(_) | Show::Case(_) | Show::AskConnect(_) | Show::NewPair(_) => fox(&mut s, Pose::default(), 0.0),
        }
        (s, next)
    }

    /// Batteries as small pictures that are filled, with their numbers. The case isn't heard once they are out of it.
    fn batteries(&self, address: u64, l: &Look) -> Vec<(&'static str, Sprite, Battery)> {
        let (pods, sound) = (self.hub.pods(), self.hub.sound());
        let mut v = vec![];
        if let Some(p) = pods.pairs.iter().find(|p| p.address == address) {
            if let Some(b) = p.whole {
                v.push((t!("Battery"), art::over_ear(l.night), b));
            } else {
                for (name, b, right) in [(t!("Left"), p.left, false), (t!("Right"), p.right, true)] {
                    if let Some(b) = b {
                        v.push((name, art::bud(right, l.night), b));
                    }
                }
            }
        }
        if v.is_empty() {
            if let Some(percent) = sound.headsets.iter().find(|h| h.address == address).and_then(|h| h.battery) {
                let b = Battery { percent, charging: false, at: SystemTime::now(), exact: true };
                v.push((t!("Battery"), art::over_ear(l.night), b));
            }
        }
        v
    }
    fn draw_batteries(&self, ui: &mut Ui, all: &[(&'static str, Sprite, Battery)], x: f32, y: f32) -> f32 {
        let (l, f) = (ui.look, ui.fine());
        let h = ICONS * f;
        let beat = (!ui.still).then_some(ui.now as f32);
        let mut at = x;
        for (name, pic, b) in all {
            let n = percent(b);
            let r = Rect::new(at, y, pic.w as f32 * f, h);
            ui.sprite_fine(pic, r.x, r.y);
            // The number, and a bar below it that is as long as the longest one.
            let st = Style::new(15.0).medium().digits().one_line();
            let (tx, w, long) = (r.right() + 7.0, ui.wide(&n, st), (ui.wide("100%", st) / f).round() as i32);
            let low = b.percent <= 20 && !b.charging;
            ui.write(&n, st, if low { l.hot } else { l.ink }, tx, y - 3.0, w + 1.0);
            ui.sprite_fine(&art::gauge(l, (long, 4), Some(b), beat), tx, r.bottom() - 4.0 * f);
            if b.charging {
                ui.sprite_fine(&art::bolt(l, beat), tx + long as f32 * f + 3.0, y);
            }
            if beat.is_some() && art::alive(Some(b)) {
                ui.later(0.04);
            }
            at = tx + long as f32 * f + if b.charging { 9.0 * f + 3.0 } else { 0.0 };
            ui.say(&format!("battery/{name}"), Rect::new(r.x, y, at - r.x, h), Node::new(Role::Text, *name).value(words::battery(Some(b))));
            at += 18.0;
        }
        h
    }

    /// Is this note still true? The views may be a moment behind, so nobody asks in the first seconds.
    fn over(&self, i: &Item, now: f64) -> bool {
        if now - i.since < 2.0 {
            return false;
        }
        let (sound, pods) = (self.hub.sound(), self.hub.pods());
        let on = |a: &u64| sound.headsets.iter().any(|h| h.address == *a && h.connected);
        match &i.what {
            Show::Moved(a) | Show::ConnectFailed(a, _) => on(a),
            Show::CallQuality { .. } => sound.in_call_quality.is_none(),
            Show::BatteryLow { address, parts } => pods.pairs.iter().find(|p| p.address == *address).is_some_and(|p| {
                parts.iter().all(|(part, _)| {
                    let b = match part {
                        Part::Left => p.left,
                        Part::Right => p.right,
                        Part::Case => p.case,
                        Part::Whole => p.whole,
                    };
                    b.is_some_and(|b| b.charging)
                })
            }),
            _ => false,
        }
    }

    fn act(&mut self, a: &Act, number: u32, now: f64) {
        match a {
            Act::Send(c) => self.hub.send(c.clone()),
            Act::Connect(a) => {
                let mut course = Course::new(8.0);
                course.asked(now);
                self.going = Some(Going { number, address: *a, course });
                self.hub.send(Cmd::Sound(SoundCmd::Connect(*a)));
                return;
            }
            Act::OwnMic(id) => {
                // The answer to the question is remembered (5.6).
                if self.hub.settings().sound.my_mic == MyMic::Ask {
                    self.hub.change(&mut |s| s.sound.my_mic = MyMic::Keep);
                }
                self.hub.send(Cmd::Sound(SoundCmd::Mic(id.clone())));
            }
        }
        self.queue.borrow_mut().away(now);
    }

    /// Follows a connection that was asked for here, until it has ended.
    fn follow(&mut self, now: f64, over: bool) {
        let number = self.queue.borrow().now.as_ref().map(|i| i.number);
        let Some(g) = self.going.as_mut().filter(|g| Some(g.number) == number) else {
            self.going = None;
            return;
        };
        let sound = self.hub.sound();
        let on = sound.headsets.iter().any(|h| h.address == g.address && h.connected && h.ready);
        let busy = matches!(&sound.busy, Some(Busy::Connecting { address, .. }) if *address == g.address);
        g.course.step(now, on, busy, false, over, 8.0);
        let end = match &g.course.link {
            Link::On { .. } => Show::Connected(g.address),
            Link::Failed(why) => Show::ConnectFailed(g.address, why.clone()),
            _ => return self.queue.borrow_mut().hold(2.0),
        };
        self.going = None;
        let letters = words::note(&end, &*self.hub).letters();
        self.queue.borrow_mut().offer(end, letters, now);
    }

    fn slider(&mut self, ui: &mut Ui, r: Rect) {
        let v = self.hub.loud();
        let Some(o) = &v.output else { return };
        let top = o.ceiling.map_or(o.loudest, |c| c.min(o.loudest)).max(o.quietest + 1.0);
        let now = self.pulled.unwrap_or(o.number());
        let db = now.round() as i32;
        let st = Style::new(14.0).medium().digits().one_line();
        let short = t!("{} dB", db);
        let w = ui.wide(&t!("{} dB", 100), st);
        let wish = ui.slider_in("loudness", Rect { w: r.w - w - 10.0, ..r }, t!("Loudness"), &t!("about {} dB", db), now, (o.quietest, top, 1.0));
        self.pulled = climb(ui, &mut self.way, &format!("loudness {}", o.id), now, wish);
        if let Some(n) = self.pulled {
            self.hub.send(Cmd::Loud(LoudCmd::Loudness(n)));
            // Also while the mouse has slipped off the note.
            self.queue.borrow_mut().hold(2.0);
        }
        ui.write_mid(&short, st.right(), ui.look.ink, Rect::new(r.right() - w - 1.0, r.y, w + 1.0, r.h));
    }
    /// The bar below the number, with a plank for a knob.
    fn bar(&self, ui: &mut Ui, what: &Show, said: &str, b: Rect) {
        let Show::Volume { part, muted, ceiling, .. } = what else { return };
        let (l, d) = (ui.look, ui.d());
        let k = ui.spring("bar", if *muted { 0.0 } else { *part }, 420.0, 0.9).clamp(0.0, 1.0);
        ui.block(b, SMALL, l.lift, 255);
        let full = ((b.w * k / d).round() * d).max(0.0);
        if full >= 2.0 * d {
            ui.block(Rect { w: full, ..b }, SMALL, if *ceiling { l.hot } else { l.acc }, 255);
        }
        ui.say("volume", b, Node::new(Role::Progress, t!("Loudness")).value(said).number((*part * 100.0).round(), 0.0, 100.0, 1.0));
    }
}

impl View for Note {
    fn name(&self) -> &'static str {
        "note"
    }
    fn zoom(&self) -> f32 {
        super::zoom(&self.hub.settings())
    }
    fn draw(&mut self, ui: &mut Ui) {
        let (l, d) = (ui.look, ui.d());
        let now = *self.base.get_or_insert(kit::clock() - ui.now) + ui.now;
        let over = ui.mem.pointer.is_some_and(|(x, y)| x >= 0.0 && y >= 0.0 && x < ui.w && y < ui.h);
        self.follow(now, over);
        let there = self.queue.borrow_mut().step(now, over);
        let mut item = self.queue.borrow().now.clone().filter(|_| there);
        if item.as_ref().is_some_and(|i| self.going.is_none() && self.over(i, now)) {
            self.queue.borrow_mut().away(now);
            item = self.queue.borrow().now.clone();
        }
        // While the window fades away it still shows the last one.
        ui.close = item.is_none();
        let Some(item) = item.or(self.last.take()) else { return };
        self.last = Some(item.clone());
        let t = if ui.still { 99.0 } else { (now - item.since) as f32 };
        let going = self.going.as_ref().and_then(|g| if let Link::Going { since, .. } = g.course.link { Some(((now - since) as f32, g.address)) } else { None });
        let say = match going {
            Some((_, a)) => words::connecting(&*self.hub, a),
            None => words::note(&item.what, &*self.hub),
        };

        // How wide: the button must fit.
        let label = if going.is_some() { Some(t!("Connecting").to_string()) } else { say.button.as_ref().map(|b| b.0.clone()) };
        let need = label.as_ref().map_or(0.0, |b| ui.wide(b, Style::new(14.5).medium().one_line()) + if going.is_some() { 34.0 + 12.0 * d } else { 34.0 });
        let f = ui.fine();
        let wide = ((PIC.0 / f).round() as i32).max(PIC.1);
        let tile = wide as f32 * f;
        let w = (WIDE.max(tile + 2.0 * PAD + need).min(WIDEST) / d).round() * d;
        let col = Rect::new(tile + PAD, 0.0, w - tile - 2.0 * PAD, 0.0);

        // How high: measured first, so that everything can sit in the middle.
        let ts = match say.way {
            Way::Plain => Style { leading: 1.36, ..Style::new(15.0) }.lines(9),
            Way::Title => Style { leading: 1.3, ..Style::new(15.0) }.bold().lines(6),
            // Only when the dots don't fit.
            Way::Dots => Style { leading: 1.2, ..Style::new(19.0) }.bold().lines(3),
        };
        let bs = Style { leading: 1.36, ..Style::new(14.0) }.lines(9);
        // The corner belongs to the X. The volume is gone before anybody could reach for one.
        let volume = matches!(item.what, Show::Volume { .. });
        let tw = if volume { col.w } else { col.w - 12.0 };
        let dots = say.way == Way::Dots && kit::dots::knows(&say.title) && kit::dots::width(&say.title) as f32 * d <= tw;
        let tw = if dots { tw } else { self.even.width(ui, &say.title, ts, tw) };
        let bw = self.even.width(ui, &say.body, bs, col.w);
        let th = if dots { 7.0 * d } else { ui.measure(&say.title, ts, tw).h as f32 / ui.s };
        let bh = if say.body.is_empty() { 0.0 } else { ui.measure(&say.body, bs, bw).h as f32 / ui.s + if dots { 8.0 } else { 2.0 } };
        let slider = matches!(item.what, Show::OutputChanged { .. }) && self.hub.loud().output.is_some();
        let icons = if let (Show::Connected(a), None) = (&item.what, going) { self.batteries(*a, l) } else { vec![] };
        let extra = if volume { 12.0 + 5.0 * d } else if slider { 32.0 } else if !icons.is_empty() { 8.0 + ICONS * f } else { 0.0 };
        let button = if label.is_some() { 48.0 } else { 0.0 };
        let inside = th + bh + extra + button;
        let full = ((inside + 24.0).max(LOW.0).max(LOW.1 as f32 * f) / d).ceil() * d;
        // Another note can be higher: the window grows and shrinks to it instead of jumping.
        let h = (ui.ease("height", full, 0.13) / d).round() * d;
        ui.want = Some((w, h));

        ui.block(Rect::new(0.0, 0.0, ui.w, ui.h), &[], l.pan, 255);
        // A note with nothing to press goes away with a click anywhere on it.
        if label.is_none() && !slider && !volume && ui.touch("anywhere", Rect::new(0.0, 0.0, ui.w, ui.h), Node::new(Role::Button, "").mouse_only()).clicked {
            self.queue.borrow_mut().away(now);
            ui.later(0.0);
        }
        let plank = if let Show::Volume { part, muted, .. } = &item.what { ui.spring("plank", if *muted { 0.0 } else { *part }, 420.0, 0.8) } else { 0.0 };
        let (pic, next) = self.picture(&Shot { what: &item.what, going: going.map(|g| g.0), t, plank, w: wide, h: (h / f - 0.01).ceil() as i32, look: l, still: ui.still });
        ui.sprite_fine(&pic, 0.0, 0.0);
        if let Some(n) = next {
            ui.later(n);
        }

        // Words that take the place of others come in softly. The first ones come with the window.
        let k = if *self.first.get_or_insert(item.number) == item.number { 1.0 } else { (t / 0.14).clamp(0.0, 1.0) };
        if k < 1.0 {
            ui.later(0.0);
        }
        let (ink, soft) = (l.pan.mix(l.ink, k), l.pan.mix(l.soft, k));
        let mut y = ((full - inside) / 2.0).max(12.0);
        self.tell(ui, &say, volume, now, Rect::new(col.x, y, col.w, inside));
        if dots {
            ui.dots(&say.title, col.x, y, 1, ink);
        } else {
            ui.write(&say.title, ts, ink, col.x, y, tw);
        }
        y += th;
        if volume {
            self.bar(ui, &item.what, &say.title, Rect::new(col.x, y + 12.0, col.w, 5.0 * d));
            y += extra;
        }
        if !say.body.is_empty() {
            ui.write(&say.body, bs, soft, col.x, y + if dots { 8.0 } else { 2.0 }, bw);
            y += bh;
        }
        if !icons.is_empty() {
            self.draw_batteries(ui, &icons, col.x, y + 8.0);
        }
        if slider {
            self.slider(ui, Rect::new(col.x, y + 6.0, col.w, 26.0));
        }
        if let Some(label) = &label {
            let r = Rect::new(col.x, y + extra * if volume { 0.0 } else { 1.0 } + 10.0, need.min(col.w), 38.0);
            match (going, &say.button) {
                (Some((since, _)), _) => big::connecting(ui, "go", r, since),
                (None, Some((_, a))) if ui.button_in("go", r, label, None, Kind::Main) => {
                    self.act(a, item.number, now);
                    ui.later(0.0);
                }
                _ => {}
            }
        }

        // The X shows itself when the mouse is there. Screen readers always find it.
        let x = Rect::new(w - 34.0, 0.0, 34.0, 34.0);
        let tx = ui.touch("close", x, Node::new(Role::Button, t!("Close")));
        if (over || tx.focus) && !volume {
            ui.sign(&signs::CLOSE, x, if tx.hover { l.ink } else { l.soft });
        }
        if tx.clicked {
            self.queue.borrow_mut().away(now);
            ui.later(0.0);
        }
        let left = self.queue.borrow().now.as_ref().map_or(0.0, |i| i.left);
        ui.later(left.max(0.0) as f32 + 0.01);
    }
}

impl Note {
    /// What a screen reader says at once. A volume that still moves is only told when it has come to rest.
    fn tell(&mut self, ui: &mut Ui, say: &Say, volume: bool, now: f64, r: Rect) {
        let all = say.aloud();
        if volume && self.volume.0 != all {
            self.volume = (all.clone(), now);
        }
        let rest = if volume && !ui.still { 0.35 - (now - self.volume.1) } else { 0.0 };
        if rest > 0.0 {
            ui.later(rest as f32 + 0.01);
        } else {
            ui.say("alert", r, Node::new(Role::Alert, all));
        }
    }
}
