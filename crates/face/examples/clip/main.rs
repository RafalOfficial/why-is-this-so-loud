//! The clip for posting and for the README, about 20 seconds. Loudness is size: what is too loud is too big, and he makes it small.
//! The panel and the card are the app's own windows with a made-up app behind them; the close-ups are drawn with the app's own dots.
//!
//! `clip OUT.mp4 FFMPEG [SOUND.wav]` writes it, and `clip OUT.webp FFMPEG` the one for the README, which moves by itself.
//! `clip --sheet OUT.png FROM TO STEP COLUMNS [WIDTH]` puts moments on one sheet, and
//! `clip --moment OUT.png TIME` writes one picture in full size.
//! `clip --flicker [FROM] [UNTIL]` says how much of the picture flashes too often, when and where.
//! `clip --panel|--cards|--social|--pet OUT.png` draws the still pictures.
mod acts;
mod camera;
mod flicker;
mod pictures;
#[path = "../../src/cards/stage.rs"]
mod stage;
mod theatre;

use base::{Cmd, Hub, Settings, demo::*, hub::*, loud::*, media::*, pods::*, sound::*};
use acts::*;
use camera::*;
use face::{
    cards::big::{About, Big},
    land::{self, Orb, Piece},
    panel::Panel,
    pets::{self, Doing, Mood, Pose, Wears},
};
use kit::{image::Image, *};
use stage::{Film, World};
use std::{cell::Cell, io::Write, path::Path, process::*, rc::Rc, sync::Arc, time::SystemTime};
use theatre::*;

const FPS: usize = 60;
const CLICK: f32 = 23.6 * BEAT;
/// Connected. The first bud needs 0.46 s to his ear, and lands there on a sixteenth of the music.
const ON: f32 = 25.75 * BEAT - 0.46;
/// Pixels per fine dot: close-up, his face, and the panel, where a fine dot is two units wide. Whole numbers, and wherever the camera
/// rests it rests completely: then every dot is sharp, and the small clip for the README stays small and clean. There the first two are
/// whole numbers, too: 3 and 6.
const NEAR: f32 = 8.0;
const FACE: f32 = 16.0;
const PANEL: f32 = 5.0;
const PANEL_SCALE: f32 = 2.5;
/// Pixels per dot of the windows: panel, card as it's drawn, card in the picture and close to it.
const PANEL_DOT: i32 = 8;
/// Where the panel lies in the picture. Its lower edge is outside, but nothing that one reads is cut off.
const PANEL_AT: (f32, f32) = (930.0, 132.0);
const CARD_DRAWN: f32 = 12.0;
const CARD_WIDE: f32 = 9.0;
const CARD_NEAR: f32 = 12.0;

/// A quarter of the picture is where it gets dangerous. Moving edges alone make a few percent.
const MOST_FLICKER: f32 = 0.10;
const ORANGE: Rgb = Rgb(0xF6AE6A);
/// Where the hand holds the sign: fine dots from the left, and above the row he stands on.
const HAND: (f32, f32) = (180.0, 8.0);

/// The made-up app, living by the clock of the film.
struct Stage {
    world: Rc<World>,
    t: Cell<f32>,
}
impl Hub for Stage {
    fn loud(&self) -> Arc<LoudView> {
        self.world.made.still.set(Some(self.t.get()));
        let mut v = (*self.world.loud()).clone();
        v.caught.clear();
        // On every beat another program wants to be louder, and stays under the plank.
        let t = self.t.get();
        if (SLAM..FORTH + NEARER).contains(&t) {
            let (beat, k) = (((t - SLAM) / BEAT) as usize, ((t - SLAM) / BEAT).fract());
            for (i, p) in v.programs.iter_mut().enumerate() {
                for (late, much) in [(0, 1.0), (1, 0.16)] {
                    if beat >= late && [0, 2, 3, 1][(beat - late) % 4] == i {
                        p.live_raw += much * if i == 1 { 17.0 } else { 13.0 } * (-3.2 * k).exp();
                    }
                }
                p.live = p.live_raw.min(self.world.made.loudness.get());
            }
        }
        if let Some(o) = &mut v.output {
            o.ceiling = None;
            o.headphones = self.world.sound.borrow().headsets[0].connected;
            o.name = if o.headphones { "AirPods Pro" } else { "Speakers" }.into();
        }
        Arc::new(v)
    }
    fn pods(&self) -> Arc<PodsView> {
        // Drawing takes longer than the film: nothing may look old because of that.
        let mut p = (*self.world.pods()).clone();
        let now = SystemTime::now();
        for x in &mut p.pairs {
            x.heard = Some(now);
            for b in [&mut x.left, &mut x.right, &mut x.case] {
                b.iter_mut().for_each(|b| b.at = now);
            }
        }
        Arc::new(p)
    }
    fn sound(&self) -> Arc<SoundView> {
        self.world.sound()
    }
    fn media(&self) -> Arc<MediaView> {
        Arc::new(MediaView::default())
    }
    fn app(&self) -> Arc<AppView> {
        self.world.app()
    }
    fn settings(&self) -> Arc<Settings> {
        self.world.settings()
    }
    fn change(&self, f: &mut dyn FnMut(&mut Settings)) {
        self.world.change(f)
    }
    fn send(&self, c: Cmd) {
        // Whoever pulls the plank changes the limit, as in the app.
        if let Cmd::Loud(LoudCmd::Loudness(l)) = c {
            self.world.made.loudness.set(l);
        }
        self.world.send(c);
    }
}

/// A floating window with its stepped corners and its shadow, as the toolkit shows it. `MARGIN` dots are added on every side. `shade` = how
/// much of the shadow is there.
fn framed(i: &Image, dot: i32, shade: f32) -> Image {
    let m = MARGIN * dot;
    let (w, h) = (i.w + 2 * m, i.h + 2 * m);
    let mut o = Image { w, h, px: vec![0; (w * h) as usize] };
    let mut c = Canvas::new(w, h, &mut o.px);
    for (g, a) in [(3, 16u32), (2, 20), (1, 30), (0, 80)] {
        c.block(Px::new(m - g * dot, m - g * dot + dot, i.w + 2 * g * dot, i.h + 2 * g * dot), LARGE, dot, Rgb(0x1A0A18), (a as f32 * shade) as u32);
    }
    for y in 0..i.h {
        let row = y.min(i.h - 1 - y) / dot;
        let cut = LARGE.get(row as usize).map_or(0, |s| s * dot);
        let (from, to) = ((y * i.w + cut) as usize, ((y + 1) * i.w - cut) as usize);
        let at = ((y + m) * w + m + cut) as usize;
        o.px[at..at + to - from].copy_from_slice(&i.px[from..to]);
    }
    o
}
const MARGIN: i32 = 5;

/// The evening behind the windows, without a moon: it would look out behind them.
fn landscape() -> Image {
    let p = Piece { ground: 119, dunes: 46, ..Piece::new(220, 130) };
    let (mut s, plain) = (p.draw(true), Piece { free: 220, ..p }.draw(true));
    let (w, h) = (s.w, s.h);
    // No stars behind the words.
    for y in 44..86 {
        for x in 28..114 {
            s.set(x, y, Rgb(plain.at(x, y) & 0xFF_FFFF));
        }
    }
    for y in 0..h {
        // The last light of the day above the dunes, and all of it a little lighter than the night in the app.
        let glow = (y as f32 / 80.0).min(1.0).powi(2) * 0.34;
        for x in 0..w {
            let c = Rgb(s.at(x, y) & 0xFF_FFFF);
            s.set(x, y, c.mix(Rgb(0x9A4E78), if y < 119 { glow } else { 0.0 }).mix(Rgb(0x9A6A9C), 0.12));
        }
    }
    image(s)
}

/// Between two places a curtain of dots: the new picture spreads from one point over the old one. `k` = how far it is, 0 to 1.
fn spread(new: &mut [u32], old: &[u32], k: f32, (x, y): (f32, f32)) {
    const B: i32 = 40;
    let most = [0.0, W as f32].iter().flat_map(|a| [0.0, H as f32].map(|b| (a - x).hypot(b - y))).fold(0.0, f32::max);
    for by in 0..=H / B {
        for bx in 0..=W / B {
            // The corners go together: one last square by itself would look forgotten.
            let far = ((bx * B) as f32 - x).hypot((by * B) as f32 - y).min(most * 0.84) / 1900.0;
            if k * 1.15 < far {
                for j in by * B..((by + 1) * B).min(H) {
                    let r = (j * W + bx * B) as usize..(j * W + ((bx + 1) * B).min(W)) as usize;
                    new[r.clone()].copy_from_slice(&old[r]);
                }
            }
        }
    }
}

/// Words that come one by one, each with a small jump, and leave together.
struct Caption {
    lines: &'static [(&'static str, Rgb)],
    /// When each word comes.
    at: &'static [f32],
    until: f32,
    dot: i32,
    y: i32,
}
fn caption(c: &mut Canvas, k: &Caption, x: i32, t: f32) {
    if t < k.at[0] || t > k.until + 0.16 {
        return;
    }
    let gone = calm_then_fast((t - k.until) / 0.16);
    let mut n = 0;
    for (i, (line, ink)) in k.lines.iter().enumerate() {
        let mut at = x - (gone * 900.0) as i32;
        for word in line.split(' ') {
            let from = k.at.get(n).copied().unwrap_or(*k.at.last().unwrap());
            n += 1;
            let up = spring((t - from) * 1.5);
            if t >= from {
                let y = k.y + i as i32 * 12 * k.dot + ((1.0 - up) * 3.0 * k.dot as f32) as i32;
                // A shadow of one dot: readable on everything.
                dots::draw(c, word, at + k.dot / 2, y + k.dot / 2, k.dot, Rgb(0x2E1630), 150);
                dots::draw(c, word, at, y, k.dot, *ink, 255);
            }
            at += (dots::width(word) + 4) * k.dot;
        }
    }
}

const LINES: [Caption; 3] = [
    Caption { lines: &[("Pick your", CREAM), ("limit.", ORANGE)], at: &[5.75 * BEAT, 6.0 * BEAT, 6.25 * BEAT], until: 8.05 * BEAT, dot: 11, y: 380 },
    Caption { lines: &[("Nothing goes", CREAM), ("past it.", ORANGE)], at: &[8.25 * BEAT, 8.5 * BEAT, 8.75 * BEAT, 9.0 * BEAT], until: FORTH - 0.04, dot: 11, y: 380 },
    Caption { lines: &[("AirPods?", CREAM), ("Open", ORANGE), ("the case.", ORANGE)], at: &[22.35 * BEAT, 22.8 * BEAT, 23.05 * BEAT, 23.3 * BEAT], until: 24.62 * BEAT, dot: 13, y: 300 },
];

fn arrow() -> Image {
    image(Sprite::read(
        &["k..........", "kk.........", "kwk........", "kwwk.......", "kwwwk......", "kwwwwk.....", "kwwwwwk....", "kwwwwwwk...", "kwwwwwwwk..", "kwwwwwkkkk.", "kwwkwwk....", "kwk.kwwk...", "kk..kwwk...", ".....kwwk..", ".....kkk..."],
        |c| match c {
            'k' => Some(Rgb(0x2A1526)),
            'w' => Some(Rgb(0xFFFFFF)),
            _ => None,
        },
    ))
}

/// The hand comes, pulls the plank up and down, and lets go when it's right: the limit it pulls to.
const PULL: [(f32, f32); 4] = [(3.10, 72.0), (3.52, 77.0), (3.98, 62.0), (4.32, 72.0)];
const LET_GO: f32 = 4.37;
/// The hand is there.
const TAKES: f32 = 3.02;
fn hand(t: f32) -> f32 {
    let mut v = PULL[0].1;
    for p in PULL.windows(2) {
        let k = part(t, p[0].0, p[1].0);
        v = if k > 0.0 { mix(p[0].1, p[1].1, k * k * (3.0 - 2.0 * k)) } else { v };
    }
    v
}
/// Row of fine dots of a loudness in the panel's picture.
fn row(db: f32) -> f32 {
    let high = face::scene::HIGH as f32;
    high - (db - 28.0) / 96.0 * high * 76.0 / 84.0
}

struct Clip<'a> {
    hub: Rc<Stage>,
    theatre: Theatre,
    acts: Acts,
    panel: Film<'a>,
    card: Film<'a>,
    /// The pictures of the windows for this moment.
    shown: (Option<Image>, Option<Image>),
    land: Image,
    arrow: Image,
    /// Where the scene begins in the panel, in fine dots.
    top: f32,
    /// Where the plank is in the panel: it follows the hand like in the app.
    grip: Spring,
}

impl Clip<'_> {
    /// Everything moves on by one picture.
    fn step(&mut self, n: usize, look: bool) {
        let (t, dt) = (n as f32 / FPS as f32, 1.0 / FPS as f32);
        self.hub.t.set(t);
        self.acts.step(t, dt);
        self.shown = (None, None);
        // The panel begins a second before it's seen, so that everything in it has come to rest by then.
        if (0.9..FORTH + NEARER + 0.1).contains(&t) {
            // It's the panel's own plank that is being pulled, with a mouse like a person's.
            // Units of the window in a fine dot.
            let d = 2.0;
            let mut input = Input::None;
            self.panel.mem.pointer = None;
            if (TAKES - 0.05..LET_GO + 0.02).contains(&t) {
                self.panel.mem.pointer = Some((HAND.0 * d, (self.top + row(hand(t)) - HAND.1) * d));
                let at = |f: f32| n == (f * FPS as f32).round() as usize;
                input = if at(TAKES) { Input::Down } else if at(LET_GO) { Input::Up } else { Input::None };
            }
            self.grip.step(row(hand(t)), 260.0, 0.95, dt);
            let i = self.panel.next(dt as f64, input);
            if let Some(n) = self.panel.node("scene") {
                self.top = n.rect.y / d;
            }
            if look && t >= CUT {
                self.shown.0 = Some(i);
            }
        }
        if t >= CARD {
            let at = |f: f32| n == (f * FPS as f32).round() as usize;
            let b = self.card.node("go").map(|n| n.rect.center());
            let mut input = Input::None;
            if t > CLICK - 0.12 && t < CLICK + 0.35 {
                self.card.mem.pointer = b;
            } else {
                self.card.mem.pointer = None;
            }
            if at(CLICK) {
                input = Input::Down;
            }
            if at(CLICK + 0.1) {
                input = Input::Up;
            }
            if at(ON) {
                self.hub.world.connected(true);
            }
            let i = self.card.next(dt as f64, input);
            if look {
                self.shown.1 = Some(framed(&i, CARD_DRAWN as i32, 1.0));
            }
        }
    }

    /// The dot in the middle of the close-ups. From here one sees everything that happens, so the camera can stay where it is: if it ran
    /// along, every edge would sweep over the picture.
    fn eye() -> (f32, f32) {
        (face::scene::WIDE as f32 / 2.0, face::scene::HIGH as f32 - H as f32 / 2.0 / NEAR)
    }
    /// Camera of the close-ups: pixels per dot, and the dot in the middle. To his face it cuts, exactly on a beat: running there would let
    /// every edge sweep over the picture.
    fn near(&self, t: f32) -> (f32, f32, f32) {
        let (x, y) = Self::eye();
        match t {
            t if (SHH..CHAT).contains(&t) => (FACE, 125.0, 48.0),
            t if (BEHIND..WORDS).contains(&t) => (FACE, 84.0, 52.0),
            // The words need room above his ears.
            t if t >= WORDS => (NEAR, x, y - 2.0),
            _ => (NEAR, x, y),
        }
    }
    fn push(t: f32) -> (f32, f32) {
        let mut p = (0.0, 0.0);
        // The first picture is the one that stands still wherever the clip doesn't play.
        if t < 0.01 {
            return p;
        }
        for (at, much) in [(SLAM, 5.0), (STOMP, 14.0)] {
            let s = shake(t - at, 1.0);
            p = (p.0 + s.0 * much, p.1 + s.1 * much);
        }
        p
    }

    fn close_up(&self, px: &mut [u32], t: f32) {
        let (z, cx, cy) = self.near(t);
        let p = Self::push(t);
        let s = image(self.theatre.draw(&self.acts.moment()));
        lay(px, &s, W as f32 / 2.0 - (cx + EDGE as f32) * z + p.0, H as f32 / 2.0 - (cy + EDGE as f32) * z + p.1, z, 1.0);
    }
    /// The hand that pulls the plank, in dots of the scene. It comes from the lower right, and goes away there when it's done.
    fn mouse(&self, px: &mut [u32], t: f32, place: impl Fn(f32, f32) -> (f32, f32), z: f32) {
        if t > TAKES - 0.42 && t < LET_GO + 0.7 {
            let k = (1.0 - fast_then_calm((t - TAKES + 0.42) / 0.36)).max(smooth((t - LET_GO - 0.05) / 0.6));
            let (x, y) = place(HAND.0 + 45.0 * k, self.grip.v - HAND.1 + 70.0 * k * k);
            lay(px, &self.arrow, x, y, z * 1.25, 1.0);
        }
    }

    /// The panel as far as it's open: its scene, and so much of what is above and below it. At first that's plain paper, and the words come
    /// when there is room for all of them, `words` from 0 to 1, those above and those below. So nobody ever sees half a letter.
    fn window(&self, i: &Image, open: f32, room: f32, words: (f32, f32)) -> (Image, i32) {
        let top = (self.top * PANEL).round() as i32;
        let end = top + face::scene::HIGH * PANEL as i32;
        // Its upper edge never leaves the picture: there is only so much room above the scene.
        let (a, b) = ((top as f32 * open).min(room).max(0.0).round() as i32, ((i.h - end) as f32 * open).round() as i32);
        let row = |y: i32| {
            let r = &i.px[(y * i.w) as usize..((y + 1) * i.w) as usize];
            let ink = if y < top { words.0 } else { words.1 };
            // The first dots of a row are paper.
            let (paper, plain) = (Rgb(r[2] & 0xFF_FFFF), (top..end).contains(&y) || ink >= 1.0);
            r.iter().map(move |c| if plain { *c } else { 0xFF00_0000 | paper.mix(Rgb(c & 0xFF_FFFF), ink).0 })
        };
        let px = (top - a..end + b).flat_map(row).collect();
        (Image { w: i.w, h: a + end - top + b, px }, a)
    }
    fn wide(&self, px: &mut [u32], t: f32) {
        // The camera goes back from the scene until the whole window is there, and later it comes near again.
        let k = smooth((t - CUT) / BACK) * (1.0 - smooth((t - FORTH) / NEARER));
        let z = NEAR * (PANEL / NEAR).powf(k);
        let m = (z - NEAR) / (PANEL - NEAR);
        let (cx, cy) = Self::eye();
        // Upper left corner of the scene on the screen, near and far.
        let (x0, y0) = (W as f32 / 2.0 - cx * NEAR, H as f32 / 2.0 - cy * NEAR);
        let (x1, y1) = (PANEL_AT.0, PANEL_AT.1 + self.top * PANEL);
        let (x, y) = (mix(x0, x1, m), mix(y0, y1, m));
        let back = 11.0 * (1.0 + 0.35 * (1.0 - m));
        lay(px, &self.land, W as f32 / 2.0 - 110.0 * back - 40.0 * m, H as f32 / 2.0 - 66.0 * back, back, 1.0);
        // The desert of the close-up goes on beside the window, until the evening has spread from behind it.
        let evening = part(t, CUT, CUT + 0.36).min(1.0 - part(t, FORTH + 0.14, FORTH + NEARER - 0.04));
        let moment = self.acts.moment();
        if evening < 1.0 {
            let mut old = px.to_vec();
            let s = image(self.theatre.draw(&moment));
            let (from, to) = (x - EDGE as f32 * z, x + (s.w - EDGE) as f32 * z);
            lay(&mut old, &s, from, y - EDGE as f32 * z, z, 1.0);
            // Farther out than the stage reaches the desert goes on as it is at its edge.
            let (from, to) = ((from.ceil().max(0.0) as usize).min(W as usize - 1), (to as usize).clamp(1, W as usize));
            for line in old.chunks_mut(W as usize) {
                let (a, b) = (line[from], line[to - 1]);
                line[..from].fill(a);
                line[to..].fill(b);
            }
            spread(px, &old, evening, (x + 93.0 * z, 540.0));
        }
        if let Some(i) = &self.shown.0 {
            let k = z / PANEL;
            let open = smooth(part(t, CUT + 0.10, CUT + 0.46)).min(1.0 - smooth(part(t, FORTH + 0.08, FORTH + 0.36)));
            // The names wait until the lower edge of the picture doesn't cut them any more.
            let gone = part(t, FORTH, FORTH + 0.10);
            let words = (part(t, CUT + 0.44, CUT + 0.56).min(1.0 - gone), part(t, CUT + 0.60, CUT + 0.72).min(1.0 - gone));
            let (i, above) = self.window(i, open, (y - 18.0) / k, words);
            let edge = (MARGIN * PANEL_DOT) as f32 * k;
            let shade = part(t, CUT, CUT + 0.30).min(1.0 - part(t, FORTH + 0.34, FORTH + NEARER));
            lay(px, &framed(&i, PANEL_DOT, shade), x - edge, y - above as f32 * k - edge, k, 1.0);
        }
        // The signs leave the balloons when the names come, and the other way round.
        if moment.balls.iter().any(|b| b.mark > 0.0) {
            lay(px, &image(self.theatre.marks(&moment)), x - EDGE as f32 * z, y - EDGE as f32 * z, z, 1.0);
        }
        self.mouse(px, t, |a, b| (x + a * z, y + b * z), z);
        let c = &mut Canvas::new(W, H, px);
        for l in &LINES[..2] {
            caption(c, l, 76, t);
        }
    }

    fn airpods(&self, px: &mut [u32], t: f32) {
        let since = t - CARD;
        let near = smooth((t - ON + 0.55) / 0.62);
        let z = CARD_WIDE * (CARD_NEAR / CARD_WIDE).powf(near);
        let m = (z - CARD_WIDE) / (CARD_NEAR - CARD_WIDE);
        let back = mix(11.0, 12.0, m);
        lay(px, &self.land, W as f32 / 2.0 - 110.0 * back - 40.0 - 60.0 * m, H as f32 / 2.0 - 66.0 * back, back, 1.0);
        if let Some(i) = &self.shown.1 {
            let up = 1.0 - (-11.0 * since).exp() * (6.0 * since).cos();
            let (x, y) = (mix(905.0, 1944.0 - i.w as f32 / CARD_DRAWN * CARD_NEAR + 2.0 * MARGIN as f32 * CARD_NEAR, m), mix(48.0 + (1.0 - up) * 1000.0, -14.0, m));
            let edge = MARGIN as f32 * z;
            lay(px, i, x - edge, y - edge, z / CARD_DRAWN, 1.0);
            // The mouse comes for the button and goes again.
            if (CLICK - 0.75..CLICK + 0.7).contains(&t) {
                if let Some(b) = self.card.node("go").map(|n| n.rect.center()) {
                    let d = self.card.scale / CARD_DRAWN;
                    let come = smooth((t - CLICK + 0.7) / 0.58);
                    let go = smooth((t - CLICK - 0.22) / 0.45);
                    let (bx, by) = (b.0 * d + 6.0 + 30.0 * (1.0 - come) + 40.0 * go, b.1 * d + 24.0 * (1.0 - come) + 26.0 * go);
                    let press = if (CLICK..CLICK + 0.1).contains(&t) { 0.7 } else { 0.0 };
                    lay(px, &self.arrow, x + bx * z, y + (by + press) * z, z * 0.95, 1.0);
                }
            }
        }
        let c = &mut Canvas::new(W, H, px);
        for l in &LINES[2..] {
            caption(c, l, 92, t);
        }
    }

    /// Night. The same words as at the beginning, and now all of them are the same size.
    fn end(&self, px: &mut [u32], t: f32) {
        const D: i32 = 8;
        let (w, h, sand) = (W / D + 8, H / D + 6, 97);
        let orb = Orb { x: 196, y: 34, r: 20 };
        let mut s = Piece { ground: sand, dunes: 34, orb: Some(orb), ..Piece::new(w, h) }.draw(true);
        let l = land::tones(true);
        // The words come up out of the sand on the last chord, and he comes with them.
        let name = "Why Is This So Loud?";
        let since = t - END;
        let up = spring(since * 1.3);
        let rise = (up * 20.0).round() as i32;
        let mut n = Sprite::new(dots::width(name) * 2, 18);
        dots::draw(&mut Canvas::new(n.w, n.h, &mut n.px), name, 0, 0, 2, CREAM, 255);
        let x = (W / D - n.w) / 2;
        if since >= 0.0 {
            face::art::put_cut(&mut s, &n, x, sand - rise + 1, sand);
        }
        let happy = since > 0.30;
        // While the last chord fades away: a paw on his mouth. Then the film may start again, and be LOUD.
        let hush = since > 2.5 * BEAT;
        // He stays where he was while it gets night around him, and the words come from below and lift him up.
        let foot = (sand - rise + 1).min(86);
        let doing = if since < 0.10 { Doing::Fall(0.3) } else { Doing::Sit };
        let mood = if hush { Mood::Hush } else if happy { Mood::Happy } else { Mood::Wide };
        // His head goes with the music.
        let nod = if !hush && since > 0.9 { (1.0 - (since / BEAT).fract() * 2.5).max(0.0) } else { 0.0 };
        let him = pets::draw(&Pose { doing, mood, nod, wears: Wears::Buds, t: t + 900.0, ..Default::default() });
        him.stand(&mut s, W / D / 2, foot);
        // The sand is in front of whatever still comes out of it.
        s.fill(0, sand + 1, w, h, l.front[0]);
        lay(px, &image(s), 0.0, 0.0, D as f32, 1.0);
        let c = &mut Canvas::new(W, H, px);
        let mut line = |t: &str, y: i32, dot: i32, ink: Rgb, from: f32| {
            let k = part(since, from, from + 0.14);
            if k > 0.0 {
                dots::draw(c, t, (W - dots::width(t) * dot) / 2, y + ((1.0 - fast_then_calm(k)) * 30.0) as i32, dot, ink, (k * 255.0) as u32);
            }
        };
        line("Free. Open source. Windows 10 and 11.", 836, 9, ORANGE, 0.22);
        line("github.com/RafalOfficial/why-is-this-so-loud", 955, 7, Rgb(0xC3AECD), 0.40);
        if hush {
            // Quiet is small.
            let k = part(since, 2.5 * BEAT, 2.5 * BEAT + 0.12);
            dots::draw(c, "shh", 1184, 372 + ((1.0 - k) * 12.0) as i32, 8, Rgb(0xD9C8E0), (k * 255.0) as u32);
        }
    }

    fn draw(&self, px: &mut Vec<u32>, n: usize) {
        let t = n as f32 / FPS as f32;
        match t {
            _ if (CUT..FORTH + NEARER).contains(&t) => self.wide(px, t),
            _ if (CARD..OUT).contains(&t) => self.airpods(px, t),
            _ if t < END - 0.30 => self.close_up(px, t),
            _ => self.end(px, t),
        }
        let turns: [(f32, f32, (f32, f32)); 3] = [(CARD, 0.26, (1500.0, 1000.0)), (OUT, 0.30, (1560.0, 620.0)), (END - 0.30, 0.30, (960.0, 640.0))];
        for (at, long, (x, y)) in turns {
            if (at..at + long).contains(&t) {
                let mut old = vec![0u32; px.len()];
                if at == OUT { self.airpods(&mut old, t) } else { self.close_up(&mut old, t) }
                spread(px, &old, (t - at) / long, (x, y));
            }
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // The same light in every picture, whenever it's made.
    land::at_hour(Some(13.0));
    match a[0].as_str() {
        "--panel" => return pictures::panel(&a[1]),
        "--cards" => return pictures::cards(&a[1]),
        "--social" => return pictures::social(&a[1]),
        "--pet" => return pictures::pet(&a[1]),
        _ => {}
    }
    let world = World::new(false);
    world.made.loudness.set(72.0);
    world.heard(|s| {
        s.outputs[1].device = "Speakers".into();
        s.mics[0].device = "Desk Mic".into();
    });
    let hub = Rc::new(Stage { world: world.clone(), t: Cell::new(0.0) });
    let dynamic: Rc<dyn Hub> = hub.clone();
    let mut panel = Panel::new(dynamic.clone());
    let mut big = Big::new(dynamic, About::Case(PAIR), Default::default());
    let mut film = Film::new(&mut panel, &DAY, PANEL_SCALE);
    film.size = (372.0, 560.0);
    let card = Film::new(&mut big, &DAY, CARD_DRAWN / 3.0);
    let mut clip = Clip { hub, theatre: Theatre::default(), acts: Acts::default(), panel: film, card, shown: (None, None), land: landscape(), arrow: arrow(), top: 0.0, grip: Spring { v: row(72.0), s: 0.0 } };
    let mut px = vec![0xFF00_0000u32; (W * H) as usize];
    let all = (ALL * FPS as f32).round() as usize;
    let num = |i: usize, or: f32| a.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(or);

    // Only the measure, of every single picture, and nothing written.
    if a[0] == "--flicker" {
        let (from, to) = (num(1, 0.0), num(2, ALL));
        let mut f = flicker::Flicker::new(FPS);
        for n in 0..all.min((to * FPS as f32) as usize) {
            let look = n as f32 >= from * FPS as f32;
            clip.step(n, look);
            if look {
                clip.draw(&mut px, n);
                f.see(&px);
            }
        }
        let (part, when) = f.worst();
        println!("More than three flashes a second: at most {:.0} % of the picture, in the second from {:.1} s.", part * 100.0, from + when);
        println!("{}", f.map(when));
        println!("Seconds that begin at: {}", f.course().iter().map(|(t, p)| format!("{:.1}: {:.0} %", from + t, p * 100.0)).collect::<Vec<_>>().join("  "));
        return;
    }
    if a[0] == "--sheet" || a[0] == "--moment" {
        let one = a[0] == "--moment";
        let (from, to, step, cols, wide) = if one { (num(2, 0.0), num(2, 0.0) + 0.001, 1.0, 1, W) } else { (num(2, 0.0), num(3, ALL), num(4, 0.1), num(5, 6.0) as usize, num(6, 480.0) as i32) };
        let want: Vec<usize> = (0..).map(|i| ((from + i as f32 * step) * FPS as f32).round() as usize).take_while(|n| *n < all && *n as f32 / (FPS as f32) < to.max(from + 0.01)).collect();
        let (cw, ch) = (wide, wide * H / W);
        let gap = if one { 0 } else { 6 };
        let (sw, sh) = ((cw + gap) * cols as i32, (ch + gap) * want.len().div_ceil(cols) as i32);
        let mut out = vec![0xFF20_2020u32; (sw * sh) as usize];
        for n in 0..=want.last().copied().unwrap_or(0) {
            let look = want.contains(&n);
            clip.step(n, look);
            if look {
                clip.draw(&mut px, n);
                let i = want.iter().position(|w| *w == n).unwrap() as i32;
                let big = Image { w: W, h: H, px: px.clone() };
                Canvas::new(sw, sh, &mut out).picture(W, H, &big.px, Px::new(i % cols as i32 * (cw + gap) + gap / 2, i / cols as i32 * (ch + gap) + gap / 2, cw, ch));
            }
        }
        image::write_png(Path::new(&a[1]), sw, sh, &out).unwrap();
        return;
    }

    // `WL_DRAFT` makes a quick one. That and the one for the README are smaller, with every second picture.
    let webp = a[0].ends_with(".webp");
    let draft = std::env::var_os("WL_DRAFT").is_some() || webp;
    let (every, size) = if webp { (2, "720:405") } else if draft { (2, "960:540") } else { (1, "1920:1080") };
    // A webp forgets small changes from one picture to the next, so a camera that comes to rest leaves traces. That's why it is made in
    // parts, one for every shot and every rest, and each begins with a whole picture.
    let parts: &[f32] = if webp { &[0.0, CUT + BACK, FORTH + NEARER, SHH, CHAT, CARD + 0.8, ON + 0.1, OUT + 0.3, WORDS, END] } else { &[0.0] };
    let name = |i: usize| if webp { format!("{}.{i}.webp", a[0]) } else { a[0].clone() };
    let ffmpeg = |to: String| {
        let mut ff = Command::new(&a[1]);
        ff.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", &format!("{W}x{H}"), "-r", if draft { "30" } else { "60" }, "-i", "-"]);
        if webp {
            // Straight from the clean pictures: made from the finished film it would carry the film's noise along, and wrong colours.
            ff.args(["-vf", &format!("scale={size}:flags=area"), "-c:v", "libwebp_anim", "-quality", "58", "-compression_level", "6", "-loop", "0", &to]);
        } else {
            if let Some(s) = a.get(2) {
                ff.args(["-i", s, "-c:a", "aac", "-b:a", "256k"]);
            }
            ff.args(["-vf", &format!("scale={size}:in_range=pc:out_range=tv:out_color_matrix=bt709:flags=area+accurate_rnd+full_chroma_int,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709")]);
            // A level that every phone can play.
            ff.args(["-c:v", "libx264", "-preset", if draft { "veryfast" } else { "slow" }, "-crf", "13", "-tune", "animation", "-profile:v", "high", "-level", "4.2", "-refs", "4", "-bf", "3"]);
            ff.args(["-colorspace", "bt709", "-movflags", "+faststart", "-t", &format!("{ALL}"), &to]);
        }
        ff.stdin(Stdio::piped()).spawn().expect("ffmpeg")
    };
    let start = std::time::Instant::now();
    let mut flicker = flicker::Flicker::new(FPS / every);
    let mut makes: Vec<Child> = vec![];
    for n in 0..all {
        let look = n % every == 0;
        clip.step(n, look);
        if !look {
            continue;
        }
        if parts.get(makes.len()).is_some_and(|p| n as f32 / FPS as f32 >= *p) {
            // The one before gets no more pictures and finishes by itself.
            makes.last_mut().map(|m| m.stdin.take());
            makes.push(ffmpeg(name(makes.len())));
        }
        clip.draw(&mut px, n);
        flicker.see(&px);
        let pipe = makes.last_mut().and_then(|m| m.stdin.as_mut()).unwrap();
        pipe.write_all(unsafe { std::slice::from_raw_parts(px.as_ptr() as *const u8, px.len() * 4) }).unwrap();
    }
    for m in &mut makes {
        m.stdin.take();
        assert!(m.wait().unwrap().success());
    }
    if webp {
        let files: Vec<String> = (0..parts.len()).map(name).collect();
        std::fs::write(&a[0], join(&files)).unwrap();
        files.iter().for_each(|f| std::fs::remove_file(f).unwrap());
    }
    println!("{}: {} KB, {:.0} s of work", a[0], std::fs::metadata(&a[0]).unwrap().len() / 1000, start.elapsed().as_secs_f32());
    let (part, when) = flicker.worst();
    println!("More than three flashes a second: at most {:.0} % of the picture, in the second from {when:.1} s.", part * 100.0);
    if part > MOST_FLICKER {
        println!("That's too much for people who react to flicker. Calm it down before anybody sees it.");
        std::process::exit(1);
    }
}

/// Several webp animations of the same size as one: the head of the first, and the pictures of all of them.
fn join(files: &[String]) -> Vec<u8> {
    let (mut head, mut pictures) = (vec![], vec![]);
    for f in files {
        let b = std::fs::read(f).unwrap();
        // After "RIFF", its size and "WEBP" come blocks: a name, a size, and that many bytes, always an even number of them.
        let mut at = 12;
        while at + 8 <= b.len() {
            let size = u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
            let end = (at + 8 + size + size % 2).min(b.len());
            match &b[at..at + 4] {
                b"ANMF" => pictures.extend(&b[at..end]),
                b"VP8X" | b"ANIM" if f == &files[0] => head.extend(&b[at..end]),
                // Whether there is anything to see through is one bit, and it has to be right for all.
                b"VP8X" => head[8] |= b[at + 8],
                _ => {}
            }
            at = end;
        }
    }
    let size = 4 + head.len() + pictures.len();
    [&b"RIFF"[..], &(size as u32).to_le_bytes(), b"WEBP", &head, &pictures].concat()
}
