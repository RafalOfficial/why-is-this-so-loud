//! The panel by the clock: the scene, who plays, headphones, output, player, and five buttons.
use crate::{
    art,
    flight::{Flight, Place},
    fox::Wears,
    pets,
    play::{Does, Play, toward},
    roam,
    scene::{self, Scene},
    settings::{
        parts::{Way, climb},
        programs,
    },
};
use base::{Hub, hub::*, loud::*, media::*, pods::*, sound::*, t};
use kit::*;
use std::{
    rc::Rc,
    time::{Duration, SystemTime},
};

pub struct Panel {
    hub: Rc<dyn Hub>,
    scene: Scene,
    /// The loudness while the plank is being pulled: ours, so that it sticks to the mouse.
    pulled: Option<f32>,
    /// The program whose details are open, and when it was clicked.
    chosen: Option<ProgramKey>,
    chose: f64,
    more: bool,
    outputs: bool,
    last: Option<f64>,
    /// How loud it has been over the last seconds, as a power, and the number that is shown for it. It changes twice a second, or
    /// nobody could read it.
    power: f32,
    lately: Option<f32>,
    told: f64,
    comparing: bool,
    /// Where on the plank the mouse took hold of it, in dB, and the output this was about.
    grab: Option<f32>,
    on: String,
    /// The program whose balloon the mouse is on.
    warm: Option<ProgramKey>,
    /// "No fox": since when it is held, and until when it goes on by itself.
    held: Option<f64>,
    listen: Option<f64>,
    /// The slider of one program while it moves, and where a click on it leads.
    fader: Option<(ProgramKey, f32)>,
    way: Way,
    /// What can cross the sky.
    pub flight: Flight,
    /// What the hand does with the animal.
    play: Play,
}

/// So far beyond the edge, in units, he leaves the panel.
const EDGE: f32 = 12.0;

/// Short and the same on every start: the file name, or the whole key when two makers use the same one.
pub fn ident(v: &LoudView, k: &ProgramKey) -> String {
    if v.programs.iter().filter(|p| p.key.file() == k.file()).count() > 1 { k.0.clone() } else { k.file().to_string() }
}

/// An output by the same short name as in the lists. Windows calls two screens at one graphics card the same.
pub fn called(s: &SoundView, o: &OutputView) -> String {
    s.outputs.iter().find(|x| x.id == o.id).map_or(o.name.clone(), |x| crate::cards::words::short(x).to_string())
}

impl Panel {
    pub fn new(hub: Rc<dyn Hub>) -> Panel {
        hub.send(Cmd::Loud(LoudCmd::Watch(true)));
        Panel { hub, scene: Scene::default(), pulled: None, chosen: None, chose: f64::MIN, more: false, outputs: false, last: None, power: 0.0, lately: None, told: f64::MIN, comparing: false, grab: None, on: String::new(), warm: None, held: None, listen: None, fader: None, way: None, flight: Flight::default(), play: Play::default() }
    }
    fn app(&self, c: AppCmd) {
        self.hub.send(Cmd::App(c));
    }
    /// He was on the screen until now, and comes home.
    pub fn enter(&mut self) {
        self.play.enter();
    }
}

/// What a loudness is like, so that a number means something.
pub fn like(db: f32) -> &'static str {
    match db {
        d if d < 25.0 => t!("Like leaves in the wind."),
        d if d < 35.0 => t!("Like a whisper."),
        d if d < 50.0 => t!("Like a humming fridge."),
        d if d < 65.0 => t!("Like a normal talk."),
        d if d < 76.0 => t!("Like a washing machine."),
        d if d < 88.0 => t!("Like city traffic."),
        d if d < 98.0 => t!("Like a motorcycle."),
        _ => t!("Like a chainsaw."),
    }
}
/// Hours a week the WHO allows at this level: 40 at 80 dB, half for every 3 dB more.
pub fn hours(db: f32) -> f32 {
    40.0 * 2f32.powf((80.0 - db) / 3.0)
}
pub fn hours_text(db: f32) -> String {
    let h = hours(db);
    if h < 1.0 {
        t!("The WHO advises at most about {} minutes a week this loud.", ((h * 60.0 / 5.0).round() * 5.0).max(1.0))
    } else if h < 2.0 {
        t!("The WHO advises at most about an hour a week this loud.").into()
    } else {
        t!("The WHO advises at most about {} hours a week this loud.", h.round())
    }
}
/// The same for one line in the panel. It never says "safe": nobody knows that.
fn hours_short(db: f32) -> String {
    let h = hours(db);
    if h < 1.0 {
        t!("WHO: about {} minutes a week at most.", ((h * 60.0 / 5.0).round() * 5.0).max(1.0))
    } else if h < 2.0 {
        t!("WHO: about an hour a week at most.").into()
    } else {
        t!("WHO: about {} hours a week at most.", h.round())
    }
}
/// What the fox has on his ears: what the person has connected.
pub fn wears(pods: &PodsView, sound: &SoundView) -> Wears {
    match sound.headsets.iter().find(|h| h.ready || h.connected) {
        Some(h) if pods.pairs.iter().any(|p| p.address == h.address && p.shape == base::pods::Shape::Buds) => Wears::Buds,
        Some(_) => Wears::Headphones,
        None => Wears::Nothing,
    }
}
/// "80%". The buds only say full tens, so 0 means that less than 10 are left.
pub fn percent(b: &Battery) -> String {
    if b.percent == 0 && !b.exact { "<10%".into() } else { format!("{}%", b.percent) }
}
/// "2 min ago"
pub fn ago(t: SystemTime) -> String {
    match t.elapsed().unwrap_or_default().as_secs() {
        s if s < 60 => t!("just now").into(),
        s if s < 3600 => t!("{} min ago", s / 60),
        s if s < 86_400 => t!("{} h ago", s / 3600),
        s => t!("{} days ago", s / 86_400),
    }
}

impl View for Panel {
    fn name(&self) -> &'static str {
        "panel"
    }
    fn closed(&mut self) {
        self.flight.closed(&self.hub);
        let hub = self.hub.clone();
        window::defer(move || crate::pet::again(hub));
        if self.comparing {
            self.hub.send(Cmd::Loud(LoudCmd::Compare(false)));
        }
        // The mixer in the settings may still be watching.
        if window::find("settings").is_none() {
            self.hub.send(Cmd::Loud(LoudCmd::Watch(false)));
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        let (loud, pods, sound, media) = (self.hub.loud(), self.hub.pods(), self.hub.sound(), self.hub.media());
        let first = self.last.is_none();
        let dt = self.last.map_or(0.0, |l| (ui.now - l) as f32).clamp(0.0, 0.1);
        self.last = Some(ui.now);
        if first && ui.mem.focus.is_none() {
            ui.mem.focus = Some("loudness".into());
        }
        if roam::lingers() && matches!(ui.input, Input::Down | Input::Up) {
            // The second half of a double click on him, outside. It isn't meant for what has just opened over him.
            ui.mem.let_go();
            (ui.input, ui.mem.focus) = (Input::None, Some("loudness".into()));
        }
        if ui.key(Key::Esc) {
            if self.chosen.is_some() || self.more || self.outputs {
                (self.chosen, self.more, self.outputs) = (None, false, false);
                ui.redo = true;
            } else {
                ui.close = true;
            }
        }
        let l = ui.look;
        // The width is a whole number of dots, so that the scene fits exactly.
        let dots = (372.0 * ui.s / ui.dot as f32).round() as i32;
        let w = dots as f32 * ui.d();
        ui.block(Rect::new(0.0, 0.0, ui.w, ui.h), &[], l.pan, 255);
        ui.at = ui::At { x: 0.0, y: 0.0, w };

        self.listen_along(&loud, ui.now, dt);
        self.head(ui, &loud, &sound, w);
        self.picture(ui, &loud, &sound, w, dt);
        self.names(ui, &loud, w);
        // On a small screen the part below the scene scrolls.
        let top = ui.at.y;
        let full = ui.mem.height("panel/rest").unwrap_or(300.0);
        let high = full.min((ui.room - top).max(120.0));
        let mut end = 0.0;
        ui.scroll("rest", Rect::new(0.0, top, w, high), |ui| {
            let from = ui.at.y;
            ui.space(12.0);
            ui.at = ui::At { x: 12.0, y: ui.at.y, w: w - 24.0 };
            if !self.hub.settings().set_up {
                // The first run was closed before it was finished: without a loudness he can't do anything.
                let r = ui.take(48.0);
                if ui.button_in("pick", r, t!("Pick your limit"), None, Kind::Main) {
                    self.app(AppCmd::FirstRun);
                    ui.close = true;
                }
                ui.space(10.0);
            }
            self.what_was_that(ui, &loud);
            self.headphones(ui, &pods, &sound);
            self.player(ui, &media);
            self.buttons(ui, &loud, &media);
            ui.space(10.0);
            end = ui.at.y - from;
        });
        if (end - full).abs() > 0.4 {
            ui.mem.set_height("panel/rest", end);
            ui.redo = true;
        }
        // In a hand it is above everything else.
        self.play.show(ui, wears(&pods, &sound), self.scene.clock());
        ui.want = Some((w, top + high));
        // The levels move all the time: about 60 pictures a second are plenty for dots.
        if !ui.still {
            ui.later(1.0 / 61.0);
        } else {
            ui.later(0.1);
        }
    }
}

#[cfg(test)]
impl Panel {
    /// For tests: how often it was stroked, and whether it does one of its habits.
    pub fn strokes(&self) -> usize {
        self.play.strokes
    }
    pub fn habit(&self) -> bool {
        self.play.habit()
    }
}

impl Panel {
    /// What comes through right now: the loudest program, over about three seconds.
    fn listen_along(&mut self, v: &LoudView, now: f64, dt: f32) {
        let live = v.programs.iter().filter(|p| p.playing && p.elsewhere.is_none()).map(|p| p.live).fold(f32::MIN, f32::max);
        let power = if live > 0.0 { 10f32.powf(live / 10.0) } else { 0.0 };
        self.power += (power - self.power) * if self.power == 0.0 { 1.0 } else { 1.0 - (-dt / if power == 0.0 { 0.6 } else { 3.0 }).exp() };
        if now - self.told >= 0.5 {
            let db = 10.0 * self.power.max(1.0).log10();
            // What lands on the limit swings around it by a decibel or two.
            let limit = v.output.as_ref().and_then(|o| o.limit).filter(|l| db > *l && db < *l + 2.5);
            (self.told, self.lately) = (now, (db > 20.0).then_some(limit.unwrap_or(db)));
        }
    }

    /// The limit, what comes through right now, and where the sound goes.
    fn head(&mut self, ui: &mut Ui, v: &LoudView, s: &SoundView, w: f32) {
        let l = ui.look;
        let (x, y) = (20.0, 20.0);
        let (app, set) = (self.hub.app(), self.hub.settings());
        let even = v.on && set.loud.even;
        let caught = v.caught.first().filter(|c| c.at.elapsed().is_ok_and(|e| e < Duration::from_secs(7)));
        let (big, small, hot) = match &v.output {
            None => (t!("No sound").to_string(), t!("Windows has no output to play on.").to_string(), false),
            Some(o) if o.muted => (t!("Muted").into(), t!("Everything on {} is off.", called(s, o)), false),
            Some(_) if v.compare => (t!("Without the fox").into(), t!("Every program is as loud as it wants.").into(), false),
            Some(_) if v.resting && self.pulled.is_none() => {
                let until = app.rest_until.filter(|t| t.duration_since(SystemTime::now()).is_ok_and(|d| d.as_secs() < 2 * 86400));
                (t!("Resting").into(), until.map_or_else(|| t!("Every slider is as you left it.").to_string(), |t| t!("Until {}.", crate::settings::parts::clock(t))), false)
            }
            Some(_) if !even && set.set_up && self.pulled.is_none() => {
                // Without the guard, too, nobody is there who could hold anything.
                let nobody = !set.loud.even && !set.loud.guard;
                (t!("Switched off").into(), if nobody { t!("Nothing protects your ears right now.") } else { t!("Every program is as loud as it wants.") }.into(), nobody)
            }
            Some(_) if !set.set_up => (t!("No limit yet").into(), t!("Every program is as loud as it wants.").into(), false),
            Some(_) if v.hush => (t!("SHH").into(), t!("Press Hush again to bring it back.").into(), false),
            Some(o) => {
                let db = self.pulled.unwrap_or(o.number());
                let night = set.night_now(base::win::minute_of_day()) && o.ceiling.is_some_and(|c| c <= set.loud.night.ceiling + 0.5 && o.number() > c - 1.0);
                let text = if let Some(c) = caught {
                    t!("Caught {} at about {} dB.", c.name, c.would_be.round())
                } else if self.pulled.is_some() {
                    if db >= 76.0 && o.headphones { hours_short(db) } else { like(db).into() }
                } else if let Some(at) = app.sleep_at {
                    t!("Fades out at {}.", crate::settings::parts::clock(at))
                } else if night {
                    t!("Quieter until {}, it's night.", crate::settings::parts::hour(set.loud.night.to))
                } else if let Some(now) = self.lately {
                    t!("Now about {} dB.", now.round())
                } else {
                    t!("Nothing gets louder than this.").into()
                };
                (t!("Limit {} dB", db.round()), text, caught.is_some() || (db > 85.0 && o.headphones))
            }
        };
        let used = ui.headline(&big, x, y, w - 2.0 * x - 100.0);
        ui.write(&small, Style::new(15.5).one_line(), if hot { l.hot } else { l.soft }, x, y + 7.0 * ui.d() + 7.0, w - 2.0 * x);
        ui.say("sentence", Rect::new(x, y, used, 48.0), Node::new(Role::Heading, format!("{big}. {small}")));
        ui.at.y = 76.0;
        if s.outputs.is_empty() {
            return;
        }
        let short = |o: &Endpoint| if o.device.is_empty() { o.name.clone() } else { o.device.clone() };
        let now = s.outputs.iter().find(|o| o.default);
        let muted = v.output.as_ref().is_some_and(|o| o.muted);
        let st = Style::new(13.5).medium().one_line();
        let name = now.map(short).unwrap_or_default();
        let room = w - 12.0 - if muted { 36.0 } else { 0.0 } - (x + used + 8.0);
        let nw = (ui.wide(&name, st) + 1.0).min(room - 36.0).max(20.0);
        let r = Rect::new(w - 12.0 - nw - 36.0, 13.0, nw + 36.0, 34.0);
        let t = ui.touch("output", r, Node::new(Role::Button, t!("Where the sound goes")).value(name.as_str()).hint(if self.outputs { t!("Folds together.") } else { t!("Shows all outputs.") }));
        if t.hover || self.outputs {
            ui.block(r, SMALL, l.air, 255);
        }
        ui.write_mid(&name, st, l.ink, Rect::new(r.x + 8.0, r.y, nw, r.h));
        ui.sign(if self.outputs { &signs::UP } else { &signs::DOWN }, Rect::new(r.right() - 24.0, r.y, 20.0, r.h), l.soft);
        ui.ring(r.shrink(4.0, 4.0), t);
        if t.clicked {
            self.outputs = !self.outputs;
            // One of the two is enough on a small screen.
            self.chosen = None;
            ui.redo = true;
        }
        // Muted in Windows: here one gets out of it again. Silence itself is what Hush is for.
        if muted {
            let m = Rect::new(r.x - 36.0, r.y, 34.0, 34.0);
            if ui.button_in("mute-all", m, "", Some(&signs::SPEAKER_OFF), Kind::Plain) {
                self.hub.send(Cmd::Loud(LoudCmd::MuteOutput(false)));
            }
            ui.rename("mute-all", t!("Sound on"));
        }
        if self.outputs {
            // On a small screen the list scrolls, so that its arrow and the buttons stay in sight.
            let all = s.outputs.len() as f32 * 38.0;
            let others = 76.0 + scene::dots(ui).1 as f32 * ui.fine() + 52.0 + if self.chosen.is_some() { 96.0 } else { 0.0 } + 8.0 + 120.0;
            let high = all.min((ui.room - others).max(76.0));
            let place = Rect::new(0.0, ui.at.y, w, high);
            ui.scroll("outputs", place, |ui| {
            for (i, o) in s.outputs.iter().enumerate() {
                let r = Rect::new(12.0, ui.at.y, w - 24.0, 36.0);
                let t = ui.touch(&format!("output/{i}"), r, Node::new(Role::Radio, short(o)).hint(o.name.as_str()).on(o.default));
                if t.hover || o.default {
                    ui.block(r, SMALL, if o.default { l.air } else { l.pan.mix(l.air, 0.6) }, 255);
                }
                if o.default {
                    ui.sign(&signs::CHECK, Rect::new(r.x + 8.0, r.y, 24.0, r.h), l.ink);
                }
                ui.write_mid(&short(o), Style::new(14.5).one_line(), l.ink, Rect::new(r.x + 42.0, r.y, r.w - 52.0, r.h));
                ui.ring(r.shrink(6.0, 6.0), t);
                if t.clicked {
                    self.hub.send(Cmd::Sound(SoundCmd::Output(o.id.clone())));
                    self.outputs = false;
                    ui.redo = true;
                }
                ui.at.y += 38.0;
            }
            });
            ui.at.y = place.bottom() + 8.0;
        }
    }

    /// What somebody does with the animal, wherever it is right now.
    fn him(&self, ui: &mut Ui, seat: Rect) -> Touch {
        if roam::carried() || self.play.enters() {
            return Touch::default();
        }
        ui.touch("fox", self.play.around(seat), Node::new(Role::Button, pets::name()).hint(t!("He likes to be stroked.")))
    }

    fn picture(&mut self, ui: &mut Ui, v: &LoudView, sound: &SoundView, w: f32, dt: f32) {
        let (d, (dots, high)) = (ui.fine(), scene::dots(ui));
        let r = Rect::new(0.0, ui.at.y, w, high as f32 * d);
        self.scene.high = high;
        let wears = wears(&self.hub.pods(), sound);
        let set = self.hub.settings();
        // Also while one listens to it without him.
        let free = v.resting || !v.on || v.compare || !set.loud.even && set.set_up;
        let place = |x: f32, y: f32, w: f32, h: f32| Rect::new(x * d, r.y + y * d, w * d, h * d).cut(r);
        ui.say("scene", r, Node::new(Role::Picture, "").mouse_only());
        // A balloon is its program, like the name below it. It never changes how loud everything is.
        self.warm = None;
        for c in self.scene.columns() {
            let t = ui.touch(&format!("tower/{}", ident(v, &c.key)), place(c.x, c.top, c.w, high as f32 - c.top), Node::new(Role::Button, "").mouse_only());
            if t.hover {
                self.warm = Some(c.key.clone());
            }
            if t.clicked {
                self.choose(&c.key, ui.now);
                ui.redo = true;
            }
        }
        self.scene.grip = None;
        let touch;
        if let Some(o) = v.output.as_ref().filter(|o| !o.muted && !free) {
            if self.on != o.id {
                // Another output took over while the plank was held: what was meant for the old one doesn't reach it.
                if !std::mem::replace(&mut self.on, o.id.clone()).is_empty() {
                    ui.mem.let_go();
                    (self.grab, self.pulled) = (None, None);
                }
            }
            let now = self.pulled.unwrap_or(o.number());
            let top = o.ceiling.unwrap_or(o.loudest).min(o.loudest);
            // Only the carpet and the sign on it can be pulled.
            let (gx, gy, gw, gh) = self.scene.grip_box(dots);
            let grip = place(gx - 2.0, gy - 1.0, gw + 4.0, gh + 4.0);
            let zone = place(0.0, gy - 1.0, dots as f32, gh + 5.0);
            let t = ui.touch("loudness", zone, Node::new(Role::Slider, t!("Loudness")).value(t!("max {} dB", now.round())).number(now.round(), o.quietest.round(), top.round(), 1.0).pull());
            // The fox lies over it, and stroking him changes nothing.
            let (fx, fy, fw, fh) = self.scene.fox_box();
            touch = self.him(ui, place(fx, fy, fw, fh - 1.0));
            let warm = ui.ease("plank/warm", if t.hover || t.down { 1.0 } else { 0.0 }, 0.12);
            self.scene.grip = Some(warm);
            ui.tip("loudness", grip, t!("Pull it up or down. Nothing gets louder than this."));
            let mut to = None;
            if let Some((_, y)) = t.drag {
                let here = self.scene.level_at((zone.y + y - r.y) / d);
                let grab = *self.grab.get_or_insert(here - now);
                if self.pulled.is_some() || (here - grab - now).abs() > 0.6 {
                    to = Some(here - grab);
                    self.scene.pulled();
                }
            } else {
                self.grab = None;
            }
            // The wheel works over the whole picture.
            let wheel = match ui.input {
                Input::Wheel(k) if ui.mem.pointer.is_some_and(|(x, y)| r.has(x, y)) => k,
                _ => 0.0,
            };
            let turns = t.steps as f32 + 5.0 * t.pages as f32 + 1.5 * wheel;
            if turns != 0.0 {
                to = Some(now + turns);
                self.scene.pulled();
            }
            if let Some(x) = t.wish {
                to = Some(x);
            }
            if let Some(to) = to {
                // Down at once, up only so fast that a slip can't hurt.
                let up = if t.drag.is_some() { 45.0 * dt.max(1.0 / 120.0) } else { 6.0 };
                let to = to.clamp(o.quietest, top).min(now + up);
                self.pulled = Some(to);
                self.hub.send(Cmd::Loud(LoudCmd::Loudness(to)));
                ui.later(0.0);
            } else if self.pulled.is_some_and(|p| (p - o.number()).abs() < 1.0) || !t.down {
                // Let go, and the view has caught up.
                self.pulled = None;
            }
            if t.ring {
                ui.outline(zone, &[], ui.look.ink);
            }
        } else {
            let (fx, fy, fw, fh) = self.scene.fox_box();
            touch = self.him(ui, place(fx, fy, fw, fh));
        }
        let shown;
        let v = match (self.pulled, &v.output) {
            (Some(p), Some(o)) => {
                shown = LoudView { output: Some(OutputView { loudness: p, limit: Some(p), ..o.clone() }), ..v.clone() };
                &shown
            }
            _ => v,
        };
        let uncut;
        let v = if free && v.on {
            // Not evened out: the towers are as high as they are, and the plank lies in the sand.
            uncut = LoudView { on: false, ..v.clone() };
            &uncut
        } else {
            v
        };
        self.scene.step(v, wears, dots, dt, ui.still);
        let ((fx, fy, fw, fh), (bx, by)) = (self.scene.fox_box(), self.scene.perch());
        let (gx, gy, _, gh) = self.scene.grip_box(dots);
        let sign = gx * d;
        let plank = if free { Rect::default() } else { place(0.0, gy - 1.0, dots as f32, gh + 5.0) };
        let sky = Place { dt, clock: self.scene.clock(), scene: r, free: r.x + sign, him: Rect::new(r.x + fx * d, r.y + fy * d, fw * d, fh * d), plank, perch: (r.x + bx * d, r.y + by * d) };
        if let Some(hand) = roam::back() {
            self.play.comes_back(ui, hand);
        }
        if self.flight.busy() || roam::carried() {
            self.play.stop();
        } else {
            match self.play.step(ui, touch, &sky) {
                Some(Does::Stroked) => self.scene.pet(),
                Some(Does::Sits(part)) => self.scene.sit(part, dots),
                None => {}
            }
        }
        // Held beyond the edge he is on the screen from then on.
        let beyond = |(x, y): (f32, f32)| x < -EDGE || y < -EDGE || x > ui.w + EDGE || y > ui.h + EDGE;
        if self.play.held() && !roam::off() && ui.mem.pointer.is_some_and(beyond) {
            self.play.stop();
            ui.mem.let_go();
            roam::carry(self.hub.clone());
        }
        let bird = self.flight.seen_at(&sky);
        self.scene.look = bird.map(|b| toward(sky.him, b)).or(self.play.looks(ui, &sky));
        self.scene.away = self.play.away() || self.flight.busy() || roam::carried();
        let s = self.scene.draw(v, dots, high, ui.look.night);
        ui.sprite_fine(&s, r.x, r.y);
        self.flight.step(ui, &self.hub, &sky, wears);
        self.scene.bird = self.flight.bird.take();
        if ui.mem.ring && ui.mem.focus.as_deref() == Some("loudness") {
            ui.outline(r.shrink(d, d), &[], ui.look.ink);
        }
        ui.at.y = r.bottom();
    }

    /// Who plays, right below the bars, and the details of the one that was clicked.
    fn names(&mut self, ui: &mut Ui, v: &LoudView, w: f32) {
        let l = ui.look;
        let (d, f) = (ui.d(), ui.fine());
        let cols = self.scene.columns();
        let top = ui.at.y;
        let high = 52.0;
        let open = self.chosen.as_ref().and_then(|k| v.programs.iter().find(|p| p.key == *k));
        let whole = high + if open.is_some() { 96.0 } else { 0.0 };
        ui.block(Rect::new(0.0, top, w, whole), &[], l.strip, 255);
        if cols.is_empty() {
            ui.write_mid(t!("Nothing is playing."), Style::new(14.5).center().one_line(), l.strip_soft, Rect::new(12.0, top, w - 24.0, high));
            ui.say("nobody", Rect::new(0.0, top, w, high), Node::new(Role::Text, t!("Nothing is playing.")));
        }
        let n = cols.len();
        for (i, c) in cols.iter().enumerate() {
            let Some(p) = v.programs.iter().find(|p| p.key == c.key) else { continue };
            let left = if i == 0 { 4.0 } else { (cols[i - 1].x + cols[i - 1].w + c.x) / 2.0 * f };
            let right = if i + 1 == n { w - 4.0 } else { (c.x + c.w + cols[i + 1].x) / 2.0 * f };
            // With one or two programs there is room to spare, but the words stay below their bar.
            let mid = (c.x + c.w / 2.0) * f;
            let half = (right - mid).min(mid - left).min(80.0);
            let r = Rect::new(mid - half, top + 3.0, 2.0 * half, high - 6.0);
            let hit = p.caught.is_some_and(|t| t.elapsed().as_secs_f32() < 2.2);
            let did = programs::did(p);
            let say = if p.muted {
                t!("muted").to_string()
            } else if hit {
                t!("caught!").into()
            } else if p.exempt {
                // Nobody holds it, so it says how loud it really is.
                did.map_or_else(|| t!("left alone").to_string(), |d| t!("{} dB", d.1))
            } else if v.resting || !v.on {
                t!("as it is").into()
            } else if let Some(d) = did.filter(|_| v.compare) {
                t!("{} dB", d.0)
            } else if let Some(d) = did {
                // From how loud to how loud: below the number at the top it explains itself, in every language.
                if n > 4 { programs::arrow(d) } else { t!("{} dB", programs::arrow(d)) }
            } else {
                t!("as it is").into()
            };
            let story = match did.filter(|_| !p.muted && !hit) {
                Some(d) if p.exempt => Some(t!("{} dB, left alone", d.1)),
                d => d.filter(|_| !v.resting && v.on && !v.compare).map(programs::story),
            };
            let over = p.exempt && did.is_some_and(|d| v.output.as_ref().is_some_and(|o| o.headphones && d.1 as f32 > o.ceiling.unwrap_or(base::settings::SAFE)));
            let chosen = self.chosen.as_ref() == Some(&p.key);
            let warm = self.warm.as_ref() == Some(&p.key);
            let id = format!("program/{}", ident(v, &p.key));
            let t = ui.touch(&id, r, Node::new(Role::Button, p.name.as_str()).value(story.as_deref().unwrap_or(&say)).hint(t!("Shows more about this program.")));
            if t.hover || chosen || warm {
                ui.block(r, SMALL, l.strip.mix(l.strip_ink, if chosen { 0.2 } else { 0.1 }), 255);
            }
            let size = if n > 4 { 13.0 } else { 14.5 };
            ui.write(&p.name, Style::new(size).medium().center().one_line(), l.strip_ink, r.x + 2.0, r.y + 4.0, r.w - 4.0);
            ui.write(&say, Style::new(12.5).center().one_line().digits(), if over { NIGHT.hot } else if hit { l.strip_ink } else { l.strip_soft }, r.x + 1.0, r.y + 23.0, r.w - 2.0);
            ui.ring(r.shrink(2.0 * d, 2.0 * d), t);
            if t.clicked {
                self.choose(&p.key, ui.now);
                ui.redo = true;
            }
        }
        if let Some(p) = open {
            self.details(ui, p, Rect::new(18.0, top + high, w - 36.0, 96.0));
        }
        if self.chosen.as_ref().is_some_and(|k| !v.programs.iter().any(|p| p.key == *k)) {
            self.chosen = None;
        }
        ui.at.y = top + whole;
        // Six fit. The others are said, and one click away.
        let hidden = v.programs.iter().filter(|p| p.playing && p.elsewhere.is_none() && !cols.iter().any(|c| c.key == p.key)).count();
        if hidden > 0 {
            let r = Rect::new(0.0, ui.at.y, w, 30.0);
            ui.block(r, &[], l.strip, 255);
            let words = if hidden == 1 { t!("One more is playing").to_string() } else { t!("{} more are playing", hidden) };
            let t = ui.touch("hidden", r, Node::new(Role::Button, words.as_str()));
            ui.write_mid(&words, Style::new(13.0).medium().center().one_line(), if t.hover { l.strip_ink } else { l.strip_soft }, Rect::new(12.0, r.y - 3.0, w - 24.0, r.h));
            ui.ring(r.shrink(8.0, 4.0), t);
            if t.clicked {
                self.app(AppCmd::Settings(Page::Programs));
                ui.close = true;
            }
            ui.at.y = r.bottom();
        }
    }
    /// Opens the details of a program, or folds them together again. Many people double-click everything: the second half of that
    /// doesn't undo the first.
    fn choose(&mut self, k: &ProgramKey, now: f64) {
        let again = self.chosen.as_ref() == Some(k);
        if again && now - self.chose < 0.45 {
            return;
        }
        self.chose = now;
        self.chosen = (!again).then(|| k.clone());
        self.outputs = false;
    }

    fn details(&mut self, ui: &mut Ui, p: &ProgramView, r: Rect) {
        // The strip is dark by day too, so everything on it takes the colours of the night.
        let old = std::mem::replace(&mut ui.look, &NIGHT);
        let l = ui.look;
        let (set, v) = (self.hub.settings(), self.hub.loud());
        let shown = self.fader.as_ref().filter(|f| f.0 == p.key).map_or_else(|| set.program(&p.key).offset, |f| f.1);
        let stop = programs::stop(p, shown, &set, &v).filter(|_| !p.muted);
        let off = programs::off(&set);
        let say = if p.exempt {
            t!("Left alone").to_string()
        } else if off {
            t!("Switched off").into()
        } else if !v.on {
            t!("as it is").into()
        } else if p.muted {
            t!("muted").into()
        } else if let Some(s) = stop {
            s.short()
        } else {
            programs::wish(shown - programs::under(&p.key, &set))
        };
        let (name, mut nw) = (Style::new(14.5).medium().one_line(), r.w * 0.5 - 6.0);
        if let Some(place) = stop.and_then(|s| s.place()) {
            // What is in the way of the slider. A click leads to where it can be changed. When both don't fit, the name gets shorter.
            let (st, sw) = (Style::new(13.0).medium().one_line(), signs::RIGHT.w as f32 * ui.fine() + 6.0);
            let tw = ui.wide(&say, st) + 1.0;
            nw = nw.min(ui.wide(&p.name, name) + 1.0).min((r.w - tw - sw - 12.0).max(r.w * 0.36));
            let tw = tw.min(r.w - nw - sw - 12.0);
            let q = Rect::new(r.right() - tw - sw, r.y, tw + sw, 22.0);
            let t = ui.touch("stop", q, Node::new(Role::Link, say.as_str()).hint(t!("Change it")));
            let warm = ui.ease("stop/warm", if t.hover { 1.0 } else { 0.0 }, 0.12);
            ui.write_mid(&say, st, l.ink, Rect { w: tw, ..q });
            ui.block(Rect::new(q.x, q.bottom() - 1.0, tw, 1.0), &[], l.line.mix(l.ink, warm), 255);
            ui.sign(&signs::RIGHT, Rect::new(q.right() - sw + 6.0, q.y, sw - 6.0, q.h), l.ink);
            ui.tip("stop", q, t!("Change it"));
            ui.ring(q.shrink(-2.0, 1.0), t);
            if t.clicked {
                crate::settings::aim(place);
                self.app(AppCmd::Settings(Page::Loudness));
            }
        } else {
            ui.write(&say, Style::new(13.0).right().one_line(), l.soft, r.x + r.w * 0.4, r.y + 3.0, r.w * 0.6);
        }
        ui.write(&p.name, name, l.ink, r.x, r.y + 2.0, nw);
        let y = r.y + 24.0;
        if ui.button_in("mute", Rect::new(r.x, y, 42.0, 32.0), "", Some(if p.muted { &signs::SPEAKER_OFF } else { &signs::SPEAKER }), Kind::Quiet) {
            self.hub.send(Cmd::Loud(LoudCmd::MuteProgram(p.key.clone(), !p.muted)));
        }
        ui.rename("mute", if p.muted { t!("Sound on") } else { t!("Sound off") });
        let mut wish = None;
        ui.greyed(p.exempt || off, |ui| wish = ui.slider_in("offset", Rect::new(r.x + 52.0, y, r.w - 52.0, 32.0), t!("Louder or quieter than the rest"), &say, shown, (-15.0, 12.0, 1.0)));
        self.fader = climb(ui, &mut self.way, "offset", shown, wish).map(|o| (p.key.clone(), o));
        if let Some((key, o)) = &self.fader {
            programs::change(&*self.hub, key, &p.name, |e| e.offset = *o);
        }
        let y = y + 36.0;
        let half = (r.w - 8.0) / 2.0;
        if ui.button_in("alone", Rect::new(r.x, y, half, 30.0), if p.exempt { t!("Look after it again") } else { t!("Leave it alone") }, None, Kind::Quiet) {
            programs::change(&*self.hub, &p.key, &p.name, |e| e.exempt = !p.exempt);
        }
        if ui.button_in("mixer", Rect::new(r.x + half + 8.0, y, half, 30.0), t!("All programs"), None, Kind::Quiet) {
            self.app(AppCmd::Settings(Page::Programs));
        }
        ui.look = old;
    }

    /// Only while it's fresh. It stays when something new is caught, so that the buttons below don't jump.
    fn what_was_that(&mut self, ui: &mut Ui, v: &LoudView) {
        let Some(c) = v.caught.first().filter(|c| c.at.elapsed().is_ok_and(|e| e.as_secs() < 1800)) else { return };
        let l = ui.look;
        let r = ui.take(34.0);
        let text = t!("{}, {}, {} dB", c.name, ago(c.at), c.would_be.round());
        let t = ui.touch("caught", r, Node::new(Role::Button, t!("What was that?")).value(text.as_str()));
        if t.hover {
            ui.block(r, SMALL, l.air, 255);
        }
        let first = Style::new(14.0).medium().one_line();
        let w = ui.wide(t!("What was that?"), first);
        ui.write_mid(t!("What was that?"), first, l.ink, Rect::new(r.x + 8.0, r.y, w + 2.0, r.h));
        ui.write_mid(&text, Style::new(13.0).one_line(), l.soft, Rect::new(r.x + w + 16.0, r.y, r.w - w - 40.0, r.h));
        ui.sign(&signs::RIGHT, Rect::new(r.right() - 22.0, r.y, 18.0, r.h), l.soft);
        ui.ring(r, t);
        if t.clicked {
            self.app(AppCmd::Settings(Page::Caught));
        }
        ui.space(6.0);
    }

    fn headphones(&mut self, ui: &mut Ui, pods: &PodsView, sound: &SoundView) {
        let l = ui.look;
        // The connected pair, else the one that was heard last.
        let mut all: Vec<&Headset> = sound.headsets.iter().filter(|h| !self.hub.settings().pair(h.address).ignore).collect();
        let heard = |h: &Headset| pods.pairs.iter().find(|p| p.address == h.address).and_then(|p| p.heard);
        all.sort_by_key(|h| (!h.connected, std::cmp::Reverse(heard(h))));
        let Some(h) = all.first() else { return };
        let p = pods.pairs.iter().find(|p| p.address == h.address);
        let name = &crate::cards::words::name(&*self.hub, h.address);
        let busy = matches!(sound.busy, Some(Busy::Connecting { address, .. }) if address == h.address);
        let leaving = matches!(sound.busy, Some(Busy::Disconnecting { address }) if address == h.address);
        let fixing = matches!(sound.busy, Some(Busy::Fixing { .. }));
        let mic = sound.mics.iter().find(|m| m.default && m.address.is_none());
        let say = if fixing {
            t!("Fixing the sound").to_string()
        } else if busy {
            t!("Connecting").into()
        } else if leaving {
            t!("Disconnecting").into()
        } else if let Some((a, _, who)) = sound.in_call_quality.as_ref().filter(|c| c.0 == h.address) {
            let _ = a;
            t!("Call quality: {}", who)
        } else if h.connected {
            match mic {
                Some(m) => t!("Mic: {}", m.device),
                None => t!("Connected").into(),
            }
        } else {
            match p.filter(|p| p.sure >= Sure::Several && p.heard.is_some_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 60))) {
                Some(p) if p.sure == Sure::Several => t!("Several are nearby").into(),
                Some(p) if p.doing == Doing::Call => t!("In a call elsewhere").into(),
                Some(p) if p.doing == Doing::Playing => t!("Playing elsewhere").into(),
                Some(p) if p.doing == Doing::Idle => t!("On another device").into(),
                Some(_) => t!("Right next to you").into(),
                None if p.is_some_and(|p| p.shape == base::pods::Shape::Buds && p.left.is_none() && p.right.is_none() && p.case.is_none()) => t!("Open the case near the PC").into(),
                None => t!("Not connected").into(),
            }
        };
        let open = self.more;
        let r = Rect::new(ui.at.x, ui.at.y, ui.at.w, if open { 118.0 } else { 70.0 });
        ui.block(r, SMALL, l.air, 255);
        // Batteries on the right, as wide as they need to be.
        let mut x = r.right() - 14.0;
        let mut batteries = vec![];
        if let Some(p) = p {
            let old = |b: &Battery| b.at.elapsed().is_ok_and(|e| e.as_secs() > 600);
            for (part, b) in [(Part::Case, &p.case), (Part::Right, &p.right), (Part::Left, &p.left), (Part::Whole, &p.whole)] {
                let Some(b) = b else { continue };
                let s = match part {
                    Part::Left => art::bud(false, l.night),
                    Part::Right => art::bud(true, l.night),
                    Part::Case => art::small_case(l.night),
                    Part::Whole => art::over_ear(l.night),
                };
                let f = ui.fine();
                let w = (s.w as f32 * f).max(36.0);
                x -= w;
                let c = Rect::new(x, r.y + 6.0, w, 58.0);
                // All of them stand on one line, with the number and how full it is below.
                let px = |v: f32| (v * ui.s).round() as i32;
                let (sx, sy) = (px(c.x + (w - s.w as f32 * f) / 2.0), px(c.y + (art::SMALL - s.h) as f32 * f));
                ui.c.sprite(&s, sx, sy, ui.fine_dot(), if old(b) { 130 } else { 255 });
                let beat = (!ui.still).then_some(ui.now as f32);
                let long = (32.0 / f).round() as i32;
                ui.sprite_fine(&art::gauge(l, (long, 3), Some(b), beat), c.x + (w - long as f32 * f) / 2.0, r.y + 58.0);
                if b.charging {
                    ui.sprite_fine(&art::bolt(l, beat), c.x + w - 7.0 * f, c.y - f);
                }
                ui.write(&percent(b), Style::new(12.5).center().one_line().digits(), if b.percent <= 20 && !b.charging { l.hot } else { l.ink }, c.x - 4.0, r.y + 40.0, w + 8.0);
                x -= 8.0;
                // The case has no voice of its own: a bud that sits in it tells how full it is, and whether it charges.
                if matches!(part, Part::Case) && b.at.elapsed().is_ok_and(|e| e.as_secs() > 90) {
                    ui.touch("case", c, Node::new(Role::Picture, "").mouse_only());
                    ui.tip("case", c, &t!("{}. The case can only tell while a bud sits in it.", ago(b.at)));
                }
                let what = match part {
                    Part::Left => t!("left"),
                    Part::Right => t!("right"),
                    Part::Case => t!("case"),
                    Part::Whole => t!("battery"),
                };
                batteries.push(format!("{what} {}", percent(b)));
            }
        } else if let Some(b) = h.battery {
            batteries.push(format!("{b}%"));
            x -= 44.0;
            ui.write(&format!("{b}%"), Style::new(16.0).medium().right().one_line(), l.ink, x, r.y + 23.0, 44.0);
        }
        batteries.reverse();
        // Words on the left. Without a connection the button is the important thing.
        let left = Rect::new(r.x, r.y, (x - r.x - 4.0).max(120.0), 70.0);
        let t = ui.touch("headphones", left, Node::new(Role::Button, name).value(format!("{say}. {}", batteries.join(", "))).hint(if open { t!("Folds together.") } else { t!("Shows more.") }));
        ui.write(name, Style::new(15.5).medium().one_line(), l.ink, r.x + 14.0, r.y + 14.0, left.w - 16.0);
        ui.write(&say, Style::new(13.5).one_line(), l.soft, r.x + 14.0, r.y + 36.0, left.w - 16.0);
        ui.ring(left.shrink(6.0, 6.0), t);
        if t.clicked {
            self.more = !open;
            ui.redo = true;
        }
        if open {
            let (y, half) = (r.y + 72.0, (r.w - 36.0) / 2.0);
            let label = if busy { t!("Stop") } else if h.connected { t!("Disconnect") } else { t!("Connect") };
            if ui.button_in("connect", Rect::new(r.x + 14.0, y, half, 36.0), label, None, if h.connected { Kind::Quiet } else { Kind::Main }) {
                self.app(AppCmd::ToggleHeadphones(h.address));
            }
            if h.connected {
                if ui.button_in("fix", Rect::new(r.x + 22.0 + half, y, half, 36.0), t!("Fix sound"), None, Kind::Quiet) {
                    self.hub.send(Cmd::Sound(SoundCmd::Fix));
                }
            } else if ui.button_in("headphone-settings", Rect::new(r.x + 22.0 + half, y, half, 36.0), t!("Settings"), None, Kind::Quiet) {
                self.app(AppCmd::Settings(Page::Headphones));
            }
        }
        ui.at.y = r.bottom() + 8.0;
        if !open && !h.connected && !busy {
            let r = ui.take(42.0);
            if ui.button_in("connect", r, &t!("Connect {}", name), None, Kind::Main) {
                self.app(AppCmd::ToggleHeadphones(h.address));
            }
            ui.space(8.0);
        }
    }

    fn player(&mut self, ui: &mut Ui, m: &MediaView) {
        let phone = m.iphone.as_ref().filter(|p| p.playing);
        let Some(p) = m.players.iter().find(|p| p.playing).or(phone).or(m.players.first()) else { return };
        if p.title.is_empty() && !p.playing {
            return;
        }
        let of_phone = m.iphone.as_ref() == Some(p);
        let l = ui.look;
        let r = ui.take(44.0);
        let bw = 38.0;
        let words = r.w - 3.0 * bw - 12.0;
        let title = if p.title.is_empty() { &p.name } else { &p.title };
        ui.write(title, Style::new(14.0).medium().one_line(), l.ink, r.x + 4.0, r.y + 3.0, words);
        ui.write(if p.artist.is_empty() { &p.name } else { &p.artist }, Style::new(13.0).one_line(), l.soft, r.x + 4.0, r.y + 22.0, words);
        ui.say("playing", Rect::new(r.x, r.y, words, r.h), Node::new(Role::Text, format!("{title}, {}", p.artist)));
        let x = r.right() - 3.0 * bw;
        let send = |c: MediaCmd| self.hub.send(Cmd::Media(c));
        // Many websites have nothing to skip to, and then a click there would do nothing.
        let skip = |ui: &mut Ui, id: &str, x: f32, sign: &Sprite, way: i32| {
            let mut hit = false;
            ui.greyed(!p.can_skip, |ui| hit = ui.button_in(id, Rect::new(x, r.y + 4.0, bw, 36.0), "", Some(sign), Kind::Plain));
            if hit {
                send(if of_phone { MediaCmd::IphoneSkip(way) } else { MediaCmd::Skip(way) });
            }
        };
        skip(ui, "back", x, &signs::BACK, -1);
        if ui.button_in("play", Rect::new(x + bw, r.y + 4.0, bw, 36.0), "", Some(if p.playing { &signs::PAUSE } else { &signs::PLAY }), Kind::Plain) {
            send(if of_phone { MediaCmd::IphonePlayPause } else { MediaCmd::PlayPause });
        }
        skip(ui, "next", x + 2.0 * bw, &signs::NEXT, 1);
        ui.rename("back", t!("Back"));
        ui.rename("play", if p.playing { t!("Pause") } else { t!("Play") });
        ui.rename("next", t!("Next"));
        ui.space(6.0);
    }

    fn buttons(&mut self, ui: &mut Ui, v: &LoudView, m: &MediaView) {
        let r = ui.take(56.0);
        let playing = m.clip.is_some();
        let l = ui.look;
        let all: [(&str, &str, &str, &Sprite, bool); 5] = [
            ("hear", t!("Try it"), t!("Plays a voice, music and a game at this loudness."), if playing { &signs::PAUSE } else { &signs::EAR }, playing),
            ("without", t!("No fox"), t!("Four seconds without the fox. He only turns things down, the sound itself stays the same. Hold it for longer."), &signs::HAND, v.compare),
            ("hush", t!("Hush"), t!("Everything down, and back."), &signs::SPEAKER_OFF, v.hush),
            ("rest", if v.resting { t!("Wake him up") } else { t!("Let him rest") }, if v.resting { t!("Every slider is as you left it.") } else { t!("For an hour. Every slider goes back to how you left it.") }, if v.resting { &signs::PLAY } else { &signs::PAUSE }, v.resting),
            ("settings", t!("Settings"), t!("Opens the settings."), &signs::GEAR, false),
        ];
        // Each as wide as its word needs, and what is left goes to all of them. "Wake him up" and "Let him rest" take turns in one place.
        let st = Style::new(12.0).center().one_line();
        let need: Vec<f32> = all.iter().map(|b| if b.0 == "rest" { ui.wide(t!("Wake him up"), st).max(ui.wide(t!("Let him rest"), st)) } else { ui.wide(b.1, st) } + 6.0).collect();
        let sum: f32 = need.iter().sum();
        let (much, more) = if sum > r.w { (r.w / sum, 0.0) } else { (1.0, (r.w - sum) / all.len() as f32) };
        let mut x = r.x;
        for (i, (id, label, hint, sign, on)) in all.into_iter().enumerate() {
            let w = need[i] * much + more;
            let c = Rect::new(x, r.y, w, r.h);
            x += w;
            let mut n = Node::new(Role::Button, label).hint(hint);
            if id != "settings" {
                n = n.on(on);
            }
            let t = ui.touch(id, c, n);
            let warm = ui.ease(&format!("{id}/warm"), if t.hover || on { 1.0 } else { 0.0 }, 0.12);
            if warm > 0.01 {
                ui.block(c.shrink(1.0, 0.0), SMALL, if on { l.lift } else { l.air }, (warm * 255.0) as u32);
            }
            let ink = l.soft.mix(l.ink, warm);
            let push = if t.down && t.hover { ui.d() } else { 0.0 };
            ui.sign(sign, Rect::new(c.x, c.y + 6.0 + push, c.w, 26.0), ink);
            ui.write(label, st, ink, c.x + 1.0, c.y + 35.0 + push, c.w - 2.0);
            ui.ring(c.shrink(7.0, 7.0), t);
            ui.tip(id, c, hint);
            match id {
                "without" => {
                    // Held for as long as one likes, or clicked: four seconds, so that one hears a difference. A second click ends it.
                    let now = ui.now;
                    if t.down {
                        if self.held.is_none() {
                            let ends = self.listen.take().is_some_and(|t| t > now);
                            self.held = Some(if ends { f64::MIN } else { now });
                        }
                    } else if let Some(from) = self.held.take() {
                        self.listen = (t.clicked && now - from < 0.35).then_some(now + 4.0);
                    } else if t.clicked {
                        self.listen = if self.comparing { None } else { Some(now + 4.0) };
                    }
                    let want = t.down || self.listen.is_some_and(|t| t > now);
                    if let Some(t) = self.listen.filter(|t| *t > now) {
                        ui.later((t - now) as f32 + 0.01);
                    }
                    if want != self.comparing {
                        self.comparing = want;
                        self.hub.send(Cmd::Loud(LoudCmd::Compare(want)));
                    }
                }
                "hear" if t.clicked => self.hub.send(Cmd::Media(MediaCmd::Clip((!playing).then_some(Clip::All)))),
                "hush" if t.clicked => self.hub.send(Cmd::Loud(LoudCmd::Hush(!v.hush))),
                "rest" if t.clicked => self.app(if v.resting { AppCmd::Resume } else { AppCmd::Rest(Some(60)) }),
                "settings" if t.clicked => {
                    self.app(AppCmd::Settings(Page::Loudness));
                    ui.close = true;
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::stage::{Robot, Stage};
    use base::Hub;

    fn press(r: &mut Robot, p: (f32, f32)) {
        r.mem.pointer = Some(p);
        for i in [Input::None, Input::Down, Input::Up, Input::None] {
            r.step(0.02, i);
        }
    }
    fn loudness_was_set(h: &Stage) -> usize {
        h.sent().iter().filter(|c| c.contains("Loudness(")).count()
    }
    /// The foot of a tower, where neither the plank nor the fox is.
    fn foot(r: &Robot, i: usize) -> (String, (f32, f32)) {
        let all: Vec<_> = r.mem.nodes.iter().filter(|n| n.id.starts_with("tower/")).collect();
        let n = all[i];
        (n.id.replace("tower/", "program/"), (n.seen.x + n.seen.w / 2.0, n.seen.bottom() - 6.0))
    }

    #[test]
    fn a_click_on_the_picture_never_changes_the_loudness() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(2.0);
        let plank = r.node("loudness").unwrap().seen;
        // The sky above it, on both sides.
        for x in [6.0, 180.0, 366.0] {
            press(&mut r, (x, plank.y - 12.0));
        }
        // Every tower opens its program, and a second click folds it together.
        for i in 0..4 {
            let (_, at) = foot(&r, i);
            press(&mut r, at);
            press(&mut r, at);
            assert!(r.node("mixer").is_some(), "tower {i}, also after a double click");
            r.wait(0.5);
            press(&mut r, at);
            assert!(r.node("mixer").is_none(), "tower {i}");
        }
        // And a click on the plank without pulling it.
        press(&mut r, (plank.x + 30.0, plank.y + plank.h / 2.0));
        press(&mut r, (plank.right() - 12.0, plank.y + 4.0));
        assert_eq!(loudness_was_set(&hub), 0, "{:?}", hub.sent());
    }

    #[test]
    fn the_grip_goes_where_the_hand_goes() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(2.0);
        let was = hub.loud().output.as_ref().unwrap().loudness;
        let plank = r.node("loudness").unwrap().seen;
        // Taken at its upper edge, and pulled down by 40 pixels: 13 dots of 3 pixels, and each is a dB and a quarter.
        let (x, y) = (plank.right() - 14.0, plank.y + 5.0);
        r.mem.pointer = Some((x, y));
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        for i in 1..=20 {
            r.mem.pointer = Some((x, y + 2.0 * i as f32));
            r.step(0.02, Input::None);
        }
        r.step(0.02, Input::Up);
        r.mem.pointer = None;
        let now = hub.made.loudness.get();
        assert!((was - 18.5..was - 15.0).contains(&now), "{was} to {now}");
        // The plank stands where the hand left it.
        r.wait(2.0);
        let there = r.node("loudness").unwrap().seen;
        assert!((there.y - plank.y - 40.0).abs() <= 6.0, "{} to {}", plank.y, there.y);
    }

    #[test]
    fn headphones_that_take_over_are_not_pulled_up_by_a_hand_that_holds_the_old_plank() {
        let hub = Stage::new();
        let other = std::rc::Rc::new(std::cell::Cell::new(false));
        let o = other.clone();
        *hub.loud.borrow_mut() = Some(Box::new(move |v| {
            if o.get() {
                let o = v.output.as_mut().unwrap();
                (o.id, o.loudness) = ("another".into(), 50.0);
            }
        }));
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(2.0);
        let plank = r.node("loudness").unwrap().seen;
        let (x, y) = (plank.right() - 14.0, plank.y + 8.0);
        r.mem.pointer = Some((x, y));
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        r.mem.pointer = Some((x, y - 12.0));
        r.step(0.02, Input::None);
        assert!(loudness_was_set(&hub) > 0);
        other.set(true);
        let before = loudness_was_set(&hub);
        for i in 0..20 {
            r.mem.pointer = Some((x, y - 12.0 - i as f32));
            r.step(0.02, Input::None);
        }
        assert_eq!(loudness_was_set(&hub), before, "{:?}", hub.sent());
    }

    #[test]
    fn a_click_on_no_fox_lasts_long_enough_to_hear_it() {
        let hub = Stage::new();
        let compares = |h: &Stage| h.sent().iter().filter(|c| c.contains("Compare")).cloned().collect::<Vec<_>>();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        assert!(r.click("without"));
        r.wait(3.0);
        assert_eq!(compares(&hub), ["Loud(Compare(true))"]);
        r.wait(1.5);
        assert_eq!(compares(&hub), ["Loud(Compare(true))", "Loud(Compare(false))"]);
        // A second click ends it at once.
        assert!(r.click("without") && r.click("without"));
        assert_eq!(compares(&hub).len(), 4);
        // Held for longer: until it's let go, and not a moment more.
        r.mem.pointer = Some(r.node("without").unwrap().seen.center());
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        r.wait(6.0);
        assert_eq!(compares(&hub).len(), 5);
        r.step(0.02, Input::Up);
        r.step(0.02, Input::None);
        assert_eq!(compares(&hub).len(), 6);
    }

    #[test]
    fn switched_off_there_is_no_number_and_nothing_to_pull() {
        let hub = Stage::new();
        hub.change(&mut |s| s.loud.even = false);
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(1.0);
        assert!(r.node("loudness").is_none());
        assert!(!r.node("sentence").unwrap().name.contains("dB"), "{:?}", r.node("sentence"));
        // The programs are still there, as loud as they are.
        let (id, at) = foot(&r, 0);
        press(&mut r, at);
        assert!(r.node(&id).is_some() && r.node("mixer").is_some());
        assert_eq!(loudness_was_set(&hub), 0);
    }

    #[test]
    fn with_nothing_to_skip_to_the_buttons_are_pale_and_do_nothing() {
        let hub = Stage::new();
        let count = |h: &Stage, what: &str| h.sent().iter().filter(|c| c.contains(what)).count();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(0.5);
        assert!(r.click("next") && r.click("back"));
        assert_eq!(count(&hub, "Skip("), 2);
        // A website with one video on it.
        *hub.media.borrow_mut() = Some(Box::new(|v| v.players.iter_mut().for_each(|p| p.can_skip = false)));
        r.wait(0.5);
        r.click("next");
        r.click("back");
        assert_eq!(count(&hub, "Skip("), 2, "{:?}", hub.sent());
        assert!(r.node("next").unwrap().off && r.node("back").unwrap().off, "a screen reader knows it, too");
        assert!(r.click("play"));
        assert_eq!(count(&hub, "PlayPause"), 1);
    }

    #[test]
    fn a_rest_says_how_long_it_is() {
        let hub = Stage::new();
        let until = SystemTime::now() + Duration::from_secs(1500);
        *hub.app.borrow_mut() = Some(Box::new(move |v| v.rest_until = Some(until)));
        *hub.loud.borrow_mut() = Some(Box::new(|v| v.resting = true));
        let mut p = Panel::new(hub.clone());
        let r = Robot::new(&mut p, 372.0, 720.0);
        let clock = crate::settings::parts::clock(until);
        assert!(r.mem.nodes.iter().any(|n| n.name.contains(&clock) || n.value.contains(&clock)), "{clock}");
    }

    #[test]
    fn one_program_comes_up_slowly_after_a_click_far_right() {
        let hub = Stage::new();
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 720.0);
        r.wait(2.0);
        let (_, at) = foot(&r, 1);
        press(&mut r, at);
        let wish = |h: &Stage| h.settings().programs.values().map(|p| p.offset).fold(0.0, f32::max);
        let n = r.node("offset").unwrap().seen;
        press(&mut r, (n.right() - 4.0, n.y + n.h / 2.0));
        let early = wish(&hub);
        assert!(early > 0.0 && early < 3.0, "{early}");
        r.mem.pointer = None;
        r.wait(1.5);
        assert_eq!(wish(&hub), 12.0, "and it gets there");
    }

    #[test]
    fn more_than_six_are_one_click_away() {
        let hub = Stage::new();
        *hub.loud.borrow_mut() = Some(Box::new(|v| {
            let one = v.programs[0].clone();
            v.programs = (0..9).map(|i| ProgramView { key: ProgramKey(format!("p{i}.exe")), name: format!("P{i}"), playing: true, elsewhere: None, ..one.clone() }).collect();
        }));
        let mut p = Panel::new(hub.clone());
        let mut r = Robot::new(&mut p, 372.0, 760.0);
        r.wait(2.0);
        assert_eq!(r.mem.nodes.iter().filter(|n| n.id.starts_with("tower/")).count(), 6);
        assert!(r.click("hidden") && r.closed);
        assert!(hub.sent().contains(&"App(Settings(Programs))".to_string()), "{:?}", hub.sent());
    }
}
