//! The first run: pick a loudness by ear, and the two or three questions that matter. One thing at a time, below a big picture.
use crate::{
    fox,
    land::chance,
    panel::like,
    pets::{self, Mood, Pose},
    scene::{self, Scene},
    settings::{
        Desert,
        parts::{LABEL, Way, about, climb, push},
    },
};
use base::{
    Cmd, Hub,
    hub::AppCmd,
    loud::{LoudCmd, LoudView, OutputView, ProgramKey, ProgramView},
    media::{Clip, MediaCmd},
    pods::Shape as Kind0,
    settings::{CallMode, Output},
    t,
};
use kit::{
    window::{Spot, Window},
    *,
};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub fn open(hub: Rc<dyn Hub>) {
    let shape = Shape::Frame { title: t!("Why Is This So Loud?").into(), w: 560.0, h: 620.0, min: (480.0, 520.0) };
    Window::open(shape, Spot::Tray(None), Box::new(FirstRun::new(hub)));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Hello,
    /// A voice across the table. It comes before the pick, so that the number one picks is the number that stays.
    Voice,
    /// The loudness, by ear.
    Ear,
    /// Whether one talks into the AirPods here.
    Mic,
    Done,
}

/// It begins this quiet, whatever was set before.
const QUIET: f32 = 50.0;
/// How loud somebody across a table is.
const TABLE: f32 = 60.0;

/// Plays clips one after the other, and stops by itself when nobody does anything any more.
#[derive(Default)]
pub struct Round {
    list: Vec<Clip>,
    at: usize,
    on: bool,
    asked: f64,
    seen: bool,
    /// So many rounds are left.
    left: u32,
    /// Nothing came: no output, or the sound system is gone.
    pub silent: bool,
}
impl Round {
    fn start(&mut self, now: f64, list: &[Clip], at: usize) -> MediaCmd {
        *self = Round { list: list.to_vec(), at, on: true, asked: now, seen: false, left: 4, silent: false };
        MediaCmd::Clip(Some(list[at]))
    }
    fn stop(&mut self) -> MediaCmd {
        self.on = false;
        MediaCmd::Clip(None)
    }
    /// Somebody moved something, so they are still listening.
    fn stay(&mut self) {
        self.left = 4;
    }
    /// Call it with every picture. `playing` is what the view says. Returns what has to be sent.
    fn next(&mut self, now: f64, playing: Option<Clip>) -> Option<MediaCmd> {
        if !self.on {
            return None;
        }
        if playing == Some(self.list[self.at]) {
            self.seen = true;
            return None;
        }
        if !self.seen {
            if now - self.asked > 4.0 {
                (self.on, self.silent) = (false, true);
            }
            return None;
        }
        // It has ended. A short rest, then the next one.
        if self.asked < 0.0 {
            if now + self.asked < 0.45 {
                return None;
            }
            self.at = (self.at + 1) % self.list.len();
            if self.at == 0 {
                self.left -= 1;
            }
            if self.left == 0 {
                self.on = false;
                return None;
            }
            (self.asked, self.seen) = (now, false);
            return Some(MediaCmd::Clip(Some(self.list[self.at])));
        }
        self.asked = -now;
        None
    }
    fn now(&self) -> Option<Clip> {
        (self.on && self.asked >= 0.0).then(|| self.list[self.at])
    }
}

pub struct FirstRun {
    hub: Rc<dyn Hub>,
    steps: Vec<Step>,
    at: usize,
    scene: Scene,
    desert: Desert,
    last: Option<f64>,
    /// When this step began, in the time of the window.
    since: f64,
    /// The last step is done: starting with Windows was said once.
    finished: bool,
    began: Instant,
    round: Round,
    /// What plays in this step as soon as it's quiet enough, `None` when it does already.
    due: Option<Due>,
    /// The output that was turned down for the clips.
    quiet: Option<String>,
    /// The one that was turned down before there was none at all for a moment.
    left: Option<String>,
    /// And it was seen to be quiet. Before that nothing plays, whoever asks.
    calm: bool,
    /// How loud every output was before we touched it, to put it back when somebody leaves in the middle. As so many dB below the
    /// loudest it can get: the voice moves both numbers, by as much as the volume part believes it. And whether somebody had picked
    /// that.
    before: Vec<(String, f32, bool)>,
    /// How loud each output can get, as it was called last.
    loudest: Vec<(String, f32)>,
    /// What was picked by ear, and on which output. The same kind of number.
    picked: Option<(String, f32)>,
    /// The slider while it's held.
    pulled: Option<f32>,
    /// It was clicked far up and still climbs.
    way: Way,
    /// "Next" was clicked while it climbed. Then the climb comes first.
    hurry: bool,
    /// The voice was turned. Untouched, it says nothing about anybody's ears.
    turned: bool,
    /// Where the clips began, in dB.
    level: f32,
    /// Where Windows' volume stood in the last picture, and when we changed the loudness last: for the volume keys.
    keys: Option<(String, f32)>,
    sent: f64,
    mic: Option<bool>,
    start: bool,
}

struct Due {
    clips: &'static [Clip],
    first: usize,
    /// Not before the output is this quiet.
    level: f32,
    since: f64,
}
const BY_EAR: &[Clip] = &[Clip::Speech, Clip::Music, Clip::Game];

/// What there is to ask, as far as it's known right now.
fn plan(hub: &dyn Hub) -> Vec<Step> {
    let microphone = !base::held::CALL_MODE_QUESTION && hub.pods().pairs.iter().any(|p| p.shape == Kind0::Buds);
    let mut steps = vec![Step::Hello, Step::Voice, Step::Ear, Step::Mic, Step::Done];
    steps.retain(|s| *s != Step::Mic || microphone);
    steps
}

impl FirstRun {
    pub fn new(hub: Rc<dyn Hub>) -> FirstRun {
        let set = hub.settings();
        FirstRun {
            steps: plan(&*hub),
            at: 0,
            scene: Scene::default(),
            desert: Desert::default(),
            last: None,
            began: Instant::now(),
            since: 0.0,
            finished: false,
            round: Round::default(),
            due: None,
            quiet: None,
            left: None,
            calm: false,
            before: vec![],
            loudest: vec![],
            picked: None,
            pulled: None,
            way: None,
            hurry: false,
            turned: false,
            level: QUIET,
            keys: None,
            sent: 0.0,
            mic: None,
            start: set.app.start_with_windows.unwrap_or(true),
            hub,
        }
    }
    pub fn step(&self) -> Step {
        self.steps[self.at]
    }
    fn loud(&self, c: LoudCmd) {
        self.hub.send(Cmd::Loud(c));
    }
    fn media(&self, c: MediaCmd) {
        self.hub.send(Cmd::Media(c));
    }
    /// The output in use: its id and its loudness.
    fn output(&self) -> Option<(String, f32)> {
        self.hub.loud().output.as_ref().map(|o| (o.id.clone(), o.loudness))
    }
    /// What such a number from before is called now, on the output in use.
    fn called(&self, id: &str, below: Option<f32>) -> Option<f32> {
        let v = self.hub.loud();
        Some(v.output.as_ref().filter(|o| o.id == id)?.loudest - below?)
    }
    fn below(&self) -> f32 {
        self.hub.loud().output.as_ref().map_or(0.0, |o| o.loudest - o.loudness)
    }
    /// What was picked, if that was on this output.
    fn picked_on(&self, id: &str) -> Option<f32> {
        self.called(id, self.picked.as_ref().filter(|p| p.0 == id).map(|p| p.1))
    }
    fn before_on(&self, id: &str) -> Option<f32> {
        self.called(id, self.before.iter().find(|b| b.0 == id).map(|b| b.1))
    }

    /// With every picture. At the very first start this window is there before anybody knows the output, and headphones can
    /// come or go in the middle. So whatever is in use now is turned down first, and only when it was seen to be quiet does
    /// anything play.
    fn follow(&mut self, ui: &mut Ui) {
        if !matches!(self.step(), Step::Mic | Step::Done) {
            // Only steps that are still ahead can come or go here.
            self.steps = plan(&*self.hub);
        }
        let now = self.output();
        let clips = match self.step() {
            Step::Ear => BY_EAR,
            Step::Voice => &BY_EAR[..1],
            _ => return,
        };
        if let Some(o) = &self.hub.loud().output {
            self.loudest.retain(|l| l.0 != o.id);
            self.loudest.push((o.id.clone(), o.loudest));
        }
        let Some((id, loudness)) = now else {
            // Nowhere to play. The next output is a new one for us, also when it's the same one again.
            if let Some(old) = self.quiet.take() {
                self.left = Some(old);
                self.calm = false;
                self.hush();
            }
            return ui.later(0.2);
        };
        if self.quiet.as_ref() != Some(&id) {
            if self.quiet.is_some() || self.round.on {
                self.hush();
            }
            let left = self.left.take();
            if let Some(old) = self.quiet.take().or(left).filter(|o| *o != id) {
                self.give_back(&old);
            }
            if self.before_on(&id).is_none() {
                let picked = self.hub.loud().output.as_ref().is_some_and(|o| o.limit.is_some());
                self.before.push((id.clone(), self.below(), picked));
            }
            // The voice begins quiet every time, the pick where one left it.
            let picked = self.picked_on(&id).filter(|_| self.step() == Step::Ear);
            let level = picked.unwrap_or(loudness.min(QUIET));
            // What was turned, and a way up that isn't over yet, were meant for the output before.
            (self.pulled, self.way, self.turned) = (None, None, false);
            self.quiet = Some(id);
            self.calm = false;
            self.ask(ui, clips, 0, level);
            return;
        }
        self.listen_to_keys(ui.now);
        if let Some(d) = &self.due {
            if loudness <= d.level + 2.0 {
                let c = self.round.start(ui.now, d.clips, d.first);
                (self.due, self.calm) = (None, true);
                self.media(c);
            } else if ui.now - d.since > 3.0 {
                // Something keeps it loud. Better no clip than a blast.
                self.due = None;
                self.round.silent = true;
            }
            ui.later(0.05);
        } else if self.calm && (loudness - self.level).abs() > 3.0 {
            // Not only our slider turns it: there are the volume keys, and headphones have their own.
            self.turned = true;
        }
    }
    /// Another output has taken over. The one from before was only quiet for the clips.
    fn give_back(&self, id: &str) {
        let picked = self.picked.as_ref().filter(|p| p.0 == id).map(|p| (p.1, true));
        let before = self.before.iter().find(|b| b.0 == id).map(|b| (b.1, b.2));
        if let (Some(loudest), Some((below, limit))) = (self.loudest.iter().find(|l| l.0 == id), picked.or(before)) {
            let db = loudest.1 - below;
            // Nobody had picked anything there: then no limit stays behind either.
            self.loud(if limit { LoudCmd::LoudnessOf(id.into(), db) } else { LoudCmd::NoLimit(id.into(), db) });
        }
    }
    /// The volume keys and the stem move Windows' volume, and nothing gets louder than the limit. Here they mean the limit.
    fn listen_to_keys(&mut self, now: f64) {
        let v = self.hub.loud();
        let Some(o) = &v.output else { return };
        let was = self.keys.replace((o.id.clone(), o.volume));
        let up = was.filter(|w| w.0 == o.id).map_or(0.0, |w| o.volume - w.1);
        // What we do ourselves can move Windows' volume, too.
        if self.calm && up > 0.004 && now - self.sent > 0.4 {
            let top = o.ceiling.unwrap_or(o.loudest).min(95.0);
            self.turned = true;
            self.round.stay();
            self.loud(LoudCmd::Loudness((o.loudness + (up / 0.02).clamp(1.0, 3.0)).min(top)));
        }
    }
    /// Turns it down. The clips start when it has come down.
    fn ask(&mut self, ui: &mut Ui, clips: &'static [Clip], first: usize, level: f32) {
        self.loud(LoudCmd::Loudness(level));
        (self.level, self.sent) = (level, ui.now);
        self.round.silent = false;
        self.due = Some(Due { clips, first, level, since: ui.now });
        ui.later(0.0);
    }
    fn hush(&mut self) {
        self.due = None;
        let c = self.round.stop();
        self.media(c);
    }

    /// Goes to another step and does what belongs to its beginning.
    fn go(&mut self, ui: &mut Ui, to: usize) {
        self.at = to.min(self.steps.len() - 1);
        self.since = ui.now;
        self.pulled = None;
        self.turned = false;
        self.way = None;
        self.hurry = false;
        self.hush();
        // `follow` turns the output down and starts the clips, now and whenever the output changes.
        (self.quiet, self.calm) = (None, false);
        ui.jump("first/in", 1.0);
        ui.jump("first/fox", 1.0);
        ui.redo = true;
        // The next thing to press is the important button again.
        if ui.mem.ring {
            ui.mem.focus = Some("next".into());
        }
    }
    fn next(&mut self, ui: &mut Ui) {
        match self.step() {
            Step::Ear => {
                // Turned down with the keys: what one hears is what one picks.
                if let Some(o) = self.hub.loud().output.as_ref().filter(|o| o.loudness < o.number() - 0.5) {
                    self.loud(LoudCmd::Loudness(o.loudness));
                }
                self.picked = self.output().map(|o| (o.0, self.below()));
                self.hub.change(&mut |s| s.set_up = true);
            }
            Step::Voice => {
                if self.turned && self.output().is_some() {
                    self.loud(LoudCmd::SoundsLike(TABLE));
                }
            }
            Step::Mic => {
                if let Some(m) = self.mic {
                    self.hub.change(&mut |s| s.sound.call_mode = if m { CallMode::Normal } else { CallMode::Off });
                }
            }
            Step::Done => {
                self.finish();
                ui.close = true;
                return;
            }
            Step::Hello => {}
        }
        self.go(ui, self.at + 1);
    }
    /// What the switch of the last step shows is what happens, also when the window is closed at its corner.
    fn finish(&mut self) {
        if !std::mem::replace(&mut self.finished, true) {
            self.hub.send(Cmd::App(AppCmd::StartWithWindows(self.start)));
        }
    }
    /// On without an answer.
    fn skip(&mut self, ui: &mut Ui) {
        match self.step() {
            // Not even the loudness: it stays as it is. Where the fox lives is still worth a look.
            Step::Hello => {
                self.hub.change(&mut |s| s.set_up = true);
                return self.go(ui, self.steps.len() - 1);
            }
            Step::Ear => {
                self.back_to_before();
                self.hub.change(&mut |s| s.set_up = true);
            }
            _ => {}
        }
        self.go(ui, self.at + 1);
    }
    /// As it was picked, or as it was before we touched it.
    fn back_to_before(&mut self) {
        self.hush();
        if let Some((id, _)) = self.output() {
            if let Some(l) = self.picked_on(&id) {
                self.loud(LoudCmd::Loudness(l));
            } else if let Some(l) = self.before_on(&id) {
                // Nobody had picked anything: then no limit stays behind either.
                let limit = self.before.iter().any(|b| b.0 == id && b.2);
                self.loud(if limit { LoudCmd::Loudness(l) } else { LoudCmd::NoLimit(id, l) });
            }
        }
    }
}

impl View for FirstRun {
    fn name(&self) -> &'static str {
        "first-run"
    }
    fn closed(&mut self) {
        match self.step() {
            Step::Ear | Step::Voice => self.back_to_before(),
            Step::Done => self.finish(),
            _ => self.hush(),
        }
    }
    fn draw(&mut self, ui: &mut Ui) {
        let l = ui.look;
        if self.last.is_none() {
            self.since = ui.now;
            if ui.mem.focus.is_none() {
                ui.mem.focus = Some("next".into());
            }
        }
        let dt = self.last.map_or(0.0, |t| (ui.now - t) as f32).clamp(0.0, 0.1);
        self.last = Some(ui.now);
        self.follow(ui);
        if let Some(c) = self.round.next(ui.now, self.hub.media().clip) {
            self.media(c);
        }
        if self.round.on {
            ui.later(0.1);
        }
        ui.block(Rect::new(0.0, 0.0, ui.w, ui.h), &[], l.pan, 255);
        let foot = 74.0;
        // The words get what they need, the picture what is left of the height.
        let need = ui.mem.height("first/words").unwrap_or(230.0);
        let (d, most) = (ui.fine(), scene::dots(ui).1 as f32 * ui.fine());
        let strip = if matches!(self.step(), Step::Hello | Step::Ear) { 40.0 } else { 0.0 };
        let high = ((ui.h - foot - need - strip).clamp(40.0 * d, most) / d).floor() * d;
        self.picture(ui, Rect::new(0.0, 0.0, ui.w, high), dt);
        if strip > 0.0 {
            self.names(ui, Rect::new(0.0, high, ui.w, strip));
        }
        let come = ui.ease("first/in", 0.0, 0.22);
        let side = (if ui.w < 520.0 { 24.0f32 } else { 40.0 }).max((ui.w - 560.0) / 2.0);
        let r = Rect::new(0.0, high + strip, ui.w, ui.h - foot - high - strip);
        // With room to spare the words stand a little lower.
        let lower = ((r.h - need) * 0.4).clamp(0.0, 80.0);
        let mut end = 0.0;
        ui.scroll(&format!("first/{:?}", self.step()), r, |ui| {
            let top = ui.at.y;
            ui.at = kit::ui::At { x: side, y: top + 22.0 + lower + come * 14.0, w: ui.w - 2.0 * side };
            match self.step() {
                Step::Hello => self.hello(ui),
                Step::Ear => self.ear(ui),
                Step::Voice => self.voice(ui),
                Step::Mic => self.microphone(ui),
                Step::Done => self.done(ui),
            }
            end = ui.at.y - top - lower - come * 14.0 + 8.0;
        });
        if (end - need).abs() > 0.5 {
            ui.mem.set_height("first/words", end);
            ui.redo = true;
        }
        if come > 0.01 {
            ui.block(r, &[], l.pan, (come * 255.0) as u32);
        }
        self.foot(ui, Rect::new(side, ui.h - foot, ui.w - 2.0 * side, foot));
    }
}

/// A title in dots, in the middle.
fn title(ui: &mut Ui, t: &str) {
    let d = ui.d();
    let r = ui.take(9.0 * d);
    let w = dots::width(t) as f32 * d;
    if dots::knows(t) && w <= r.w {
        ui.dots(t, r.x + ((r.w - w) / 2.0 / d).round() * d, r.y, 1, ui.look.ink);
    } else {
        ui.write(t, Style::new(22.0).bold().center().lines(2), ui.look.ink, r.x, r.y - 4.0, r.w);
        ui.at.y = r.y - 4.0 + ui.measure(t, Style::new(22.0).bold().center().lines(2), r.w).h as f32 / ui.s;
    }
    ui.say("title", r, Node::new(Role::Heading, t));
    ui.space(8.0);
}
fn words(ui: &mut Ui, t: &str) {
    let c = ui.look.soft;
    ui.text(t, Style::new(15.0).center(), c);
}
fn small(ui: &mut Ui, t: &str) {
    let c = ui.look.soft;
    ui.text(t, Style::new(13.0).center(), c);
}

impl FirstRun {
    // ---- the five steps ----

    fn hello(&mut self, ui: &mut Ui) {
        title(ui, t!("Why Is This So Loud?"));
        words(ui, t!("Pick how loud it may get, and no game, video or song goes past it. Nothing blasts your ears, and AirPods finally behave."));
        ui.space(12.0);
        small(ui, t!("To do that, it measures how loud programs are. No sound is saved, and none leaves this PC."));
        let asked = self.hub.settings().look.move_anyway;
        if ui.still && asked != Some(false) {
            ui.space(14.0);
            ui.card("still", 14.0, |ui| {
                let ink = ui.look.ink;
                let labels = [t!("Yes, let him"), t!("No, hold still")];
                let buttons = [("still/move", labels[0], None, Kind::Quiet), ("still/hold", labels[1], None, Kind::Quiet)];
                let w: f32 = labels.iter().map(|l| crate::settings::parts::push_wide(ui, l, None)).sum::<f32>() + 9.0;
                let top = ui.at;
                let (st, words) = (Style::new(14.0).medium(), t!("Windows holds everything still. May the fox move anyway?"));
                let hit = if top.w - w > 150.0 {
                    // Question on the left, answers on the right.
                    let high = ui.measure(words, st, top.w - w - 14.0).h as f32 / ui.s;
                    let end = ui.inside(Rect::new(top.x, top.y, top.w - w - 14.0, 0.0), |ui| ui.text(words, st, ink));
                    let mut hit = None;
                    ui.inside(Rect::new(top.x + top.w - w, top.y + ((high - 38.0) / 2.0).max(0.0), w, 0.0), |ui| hit = push(ui, &buttons));
                    ui.at.y = end.max(top.y + 38.0);
                    hit
                } else {
                    ui.text(words, st.center(), ink);
                    ui.space(10.0);
                    ui.at.x += ((top.w - w) / 2.0).max(0.0);
                    push(ui, &buttons)
                };
                if let Some(i) = hit {
                    self.hub.change(&mut |s| s.look.move_anyway = Some(i == 0));
                }
            });
        }
    }

    fn ear(&mut self, ui: &mut Ui) {
        title(ui, t!("How loud may it get?"));
        words(ui, t!("You hear a voice, a song and a game. It starts quiet: turn it up until it feels right. Later nothing gets louder than that."));
        ui.space(16.0);
        self.slider(ui);
        self.nothing_to_hear(ui);
    }

    /// Speakers or headphones? With a cable Windows often can't tell, and headphones need more care. Bluetooth is sure.
    fn through(&mut self, ui: &mut Ui) {
        let (loud, sound) = (self.hub.loud(), self.hub.sound());
        let Some(o) = loud.output.as_ref().filter(|o| !sound.outputs.iter().any(|e| e.id == o.id && e.address.is_some())) else { return };
        ui.space(14.0);
        let now = self.hub.settings().output(&o.id).headphones.unwrap_or(o.headphones);
        if let Some(i) = ui.choice("through", t!("You hear this through"), "", &[t!("Speakers"), t!("Headphones")], now as usize) {
            self.hub.change(&mut |s| {
                let e = s.outputs.entry(o.id.clone()).or_insert_with(Output::default);
                (e.name, e.headphones) = (o.name.clone(), Some(i == 1));
            });
            // The same volume is called something else now. So the voice begins again, quietly, and nobody has turned it yet.
            self.hush();
            (self.quiet, self.calm, self.turned) = (None, false, false);
        }
    }

    /// Why it's silent, if it is.
    fn nothing_to_hear(&mut self, ui: &mut Ui) {
        if self.hub.loud().output.as_ref().is_some_and(|o| o.muted) {
            ui.space(8.0);
            small(ui, t!("The sound is switched off in Windows."));
            ui.space(8.0);
            let label = t!("Switch it on");
            ui.at.x += ((ui.at.w - crate::settings::parts::push_wide(ui, label, None)) / 2.0).max(0.0);
            if push(ui, &[("unmute", label, None, Kind::Quiet)]).is_some() {
                self.loud(LoudCmd::MuteOutput(false));
            }
        } else if self.round.silent {
            ui.space(6.0);
            small(ui, if self.step() == Step::Voice { t!("Nothing to hear? Then skip this.") } else { t!("Nothing to hear? You can also just pick with the slider.") });
        }
    }

    fn voice(&mut self, ui: &mut Ui) {
        title(ui, t!("A voice across the table"));
        words(ui, t!("Turn it until it sounds like somebody sitting across the table. Your own limit comes next."));
        ui.space(16.0);
        self.slider(ui);
        ui.space(8.0);
        small(ui, t!("Windows can't know how loud it really gets at your ears. This makes the numbers fit."));
        self.through(ui);
        self.nothing_to_hear(ui);
    }

    fn microphone(&mut self, ui: &mut Ui) {
        title(ui, t!("One more question"));
        let pods = self.hub.pods();
        let Some(p) = pods.pairs.iter().find(|p| p.shape == Kind0::Buds) else { return };
        ui.space(6.0);
        let all = [Some(false), Some(true), None];
        let now = all.iter().position(|m| *m == self.mic).unwrap_or(2);
        let hint = match self.mic {
            Some(false) => t!("Then they connect faster, and no program can make the sound drop out."),
            Some(true) => t!("Then everything stays as Windows does it."),
            None => t!("If not, they connect faster and the sound never drops out. You can decide later."),
        };
        if let Some(i) = ui.choice("mic", &t!("Do you talk into the {} on this PC?", p.name), hint, &[t!("No"), t!("Yes"), t!("I'll see")], now) {
            self.mic = all[i];
        }
    }

    fn done(&mut self, ui: &mut Ui) {
        title(ui, t!("The fox lives by the clock"));
        words(ui, t!("Click him, and you see who is loud. If he isn't there, Windows has put him under the little arrow: drag him out, and he stays."));
        ui.space(18.0);
        ui.card("start", 16.0, |ui| {
            if let Some(v) = ui.switch("start", t!("Start with Windows"), t!("So he is there before the first loud ad."), self.start) {
                self.start = v;
            }
        });
    }

    /// The one big slider of both steps by ear.
    fn slider(&mut self, ui: &mut Ui) {
        let l = ui.look;
        let d = ui.d();
        let view = self.hub.loud();
        let Some(o) = &view.output else {
            words(ui, t!("Windows has no output to play on right now. Connect your headphones or speakers, and go on here."));
            return;
        };
        let now = self.pulled.unwrap_or(o.loudness);
        // By ear means by ear: next to the voice there is no number that could mislead. It gets its meaning only here.
        let blind = self.step() == Step::Voice;
        // The number in dots, and what it's like, on one line.
        let big = t!("About {} dB", now.round());
        let r = if blind { Rect::default() } else { ui.take(9.0 * d) };
        let st = Style::new(15.0).one_line();
        let what = like(now);
        let (bw, lw) = (dots::width(&big) as f32 * d, ui.wide(what, st));
        let fits = dots::knows(&big) && bw + 14.0 + lw <= r.w;
        let x = r.x + (r.w - if fits { bw + 14.0 + lw } else { lw }) / 2.0;
        if blind {
        } else if fits {
            let x = (x / d).round() * d;
            ui.dots(&big, x, r.y, 1, l.ink);
            ui.write(what, st, l.soft, x + bw + 14.0, r.y + 1.0, lw + 2.0);
        } else {
            ui.write(&format!("{big}. {what}"), LABEL.center().one_line(), l.ink, r.x, r.y, r.w);
        }
        ui.space(if blind { 0.0 } else { 6.0 });
        let r = ui.take(44.0);
        let side = 30.0;
        ui.sign(&QUIETER, Rect::new(r.x, r.y, side, r.h), l.ink);
        ui.sign(&signs::SPEAKER, Rect::new(r.right() - side, r.y, side, r.h), l.ink);
        let top = o.ceiling.unwrap_or(o.loudest).min(o.loudest).min(95.0);
        let low = o.quietest.max(30.0).min(top - 1.0);
        let q = Rect::new(r.x + side + 10.0, r.y, r.w - 2.0 * (side + 10.0), r.h);
        let value = if blind { format!("{:.0}%", (now - low) / (top - low) * 100.0) } else { about(now) };
        let t = ui.touch("loudness", q, Node::new(Role::Slider, t!("Loudness")).value(value).number(now.round(), low.round(), top.round(), 1.0));
        let knob = 9.0 * d;
        let mut to = None;
        if let Some((x, _)) = t.drag {
            to = Some(low + ((x - knob / 2.0) / (q.w - knob)).clamp(0.0, 1.0) * (top - low));
        }
        let turns = t.steps as f32 + 5.0 * t.pages as f32;
        if turns != 0.0 {
            to = Some(now + turns);
        }
        to = t.wish.or(to).map(|to| to.clamp(low, top)).filter(|to| (to - now).abs() > 0.01);
        if to.is_some() {
            self.turned = true;
            self.round.stay();
        }
        if let Some(to) = climb(ui, &mut self.way, "loudness", now, to) {
            (self.pulled, self.sent) = (Some(to), ui.now);
            self.loud(LoudCmd::Loudness(to));
        } else if self.pulled.is_some_and(|p| (p - o.loudness).abs() < 1.0) || !t.down {
            self.pulled = None;
        }
        // The knob is where the hand is, or where it's going to. The dark part comes after it.
        let place = |v: f32| q.x + ((v - low) / (top - low)).clamp(0.0, 1.0) * (q.w - knob);
        let is = self.pulled.unwrap_or(now);
        let aim = to.or(self.way.as_ref().map(|w| w.1)).unwrap_or(is);
        let y = q.y + q.h / 2.0;
        ui.block(Rect::new(q.x, y - 1.5 * d, q.w, 3.0 * d), &[], l.lift, 255);
        let x = place(aim);
        ui.block(Rect::new(q.x, y - 1.5 * d, place(is) - q.x + knob / 2.0, 3.0 * d), &[], l.acc, 255);
        let b = Rect::new(x, y - 5.5 * d, knob, 11.0 * d);
        ui.block(b, ROUND, l.acc, 255);
        ui.block(b.shrink(d, d), SMALL, if t.down { l.white_shade } else { l.white }, 255);
        for k in [3.0, 5.0] {
            ui.block(Rect::new(x + k * d, y - 1.5 * d, d, 3.0 * d), &[], l.white_shade.shade(-0.12), 255);
        }
        ui.ring(b, t);
    }

    // ---- the picture ----

    fn picture(&mut self, ui: &mut Ui, r: Rect, dt: f32) {
        let d = ui.fine();
        let (wide, tall) = ((r.w / d).ceil() as i32, scene::dots(ui).1);
        self.scene.high = tall;
        let old = ui.c.clip(ui.px(r));
        // A lower box shows less of the sky, and when that isn't enough, less of the ground.
        let less = tall - (r.h / d).round() as i32;
        let above = match self.step() {
            Step::Hello | Step::Ear => self.scene.fox_box().1 as i32 - 4,
            Step::Voice => 14,
            _ => tall,
        };
        let top = r.y - less.min(above.max(0)) as f32 * d;
        match self.step() {
            Step::Hello | Step::Ear => {
                let t = if ui.still { 1.3 } else { ui.now as f32 };
                let v = if self.step() == Step::Hello { self.story(t) } else { self.clips(t) };
                self.scene.step(&v, self.wears(), wide, dt, ui.still);
                let s = self.scene.draw(&v, wide, tall, ui.look.night);
                ui.sprite_fine(&s, r.x, top);
                if !ui.still {
                    ui.later(1.0 / 61.0);
                }
            }
            Step::Voice => self.table(ui, wide, top),
            Step::Mic => self.table(ui, wide, top),
            Step::Done => self.clock(ui, wide, top),
        }
        ui.c.unclip(old);
        ui.say("picture", r, Node::new(Role::Picture, t!("The fox")));
    }

    /// The app in one picture: four programs, and now and then an ad that is much too loud.
    fn story(&self, t: f32) -> LoudView {
        let since = t % 7.0 - 2.0;
        let blast = (since >= 0.0 && t > 1.0).then_some(since);
        let mut v = base::demo::loud(t, 72.0, blast);
        for (p, n) in v.programs.iter_mut().zip([t!("A game"), t!("A friend"), t!("An ad"), t!("A song")]) {
            p.name = n.into();
        }
        if let Some(o) = &mut v.output {
            o.ceiling = None;
        }
        // The same blast must keep the same moment, or he would hop again and again.
        v.programs[2].caught = blast.and_then(|b| self.began.checked_add(Duration::from_secs_f32(((t - b).max(0.0) * 10.0).round() / 10.0))).filter(|_| blast.is_some_and(|b| b < 1.4));
        v
    }
    /// The three clips as programs. The one that plays pushes against the plank.
    fn clips(&self, t: f32) -> LoudView {
        let real = self.hub.loud();
        let loudness = self.pulled.or(real.output.as_ref().map(|o| o.loudness)).unwrap_or(QUIET);
        let playing = self.round.now();
        let one = |name: &str, c: Clip, over: f32, wave: f32| {
            let raw = loudness + over + wave;
            ProgramView {
                key: ProgramKey(format!("{c:?}")),
                name: name.into(),
                // All of them have a place, and only the one that can be heard has a bar.
                playing: true,
                live_raw: if playing == Some(c) { raw } else { 0.0 },
                live: if playing == Some(c) { (raw - over.max(0.0)).min(loudness + 0.5) } else { 0.0 },
                turned: -over.max(0.0),
                ..Default::default()
            }
        };
        let talk = 5.0 * (t * 9.0).sin() * (t * 2.3).sin().abs() - 3.0;
        let song = 3.0 * (t * std::f32::consts::TAU * 2.0).sin().abs() - 1.0;
        let game = if (t * 1.7).sin() > 0.4 { 6.0 * (t * 23.0).sin().abs() } else { -9.0 + 2.0 * (t * 5.0).sin() };
        LoudView {
            on: true,
            output: Some(OutputView { loudness, ..real.output.clone().unwrap_or_default() }),
            programs: vec![one(t!("Voice"), Clip::Speech, 2.0, talk), one(t!("Song"), Clip::Music, 13.0, song), one(t!("Game"), Clip::Game, 20.0, game)],
            ..Default::default()
        }
    }
    fn wears(&self) -> fox::Wears {
        let (s, p) = (self.hub.sound(), self.hub.pods());
        match s.headsets.iter().find(|h| h.connected) {
            Some(h) if p.pairs.iter().any(|p| p.address == h.address && p.shape == Kind0::Buds) => fox::Wears::Buds,
            Some(_) => fox::Wears::Headphones,
            None => fox::Wears::Nothing,
        }
    }

    /// The strip below the scene: who is who, and in the second step the clips to click on.
    fn names(&mut self, ui: &mut Ui, r: Rect) {
        let l = ui.look;
        ui.block(r, &[], l.strip, 255);
        let st = Style::new(14.0).medium().center().one_line();
        if self.step() == Step::Hello {
            let v = self.story(0.0);
            let (cols, f) = (self.scene.columns(), ui.fine());
            let apart = cols.windows(2).map(|p| (p[1].x + p[1].w / 2.0 - p[0].x - p[0].w / 2.0) * f).fold(r.w / 2.0, f32::min);
            for c in &cols {
                let Some(p) = v.programs.iter().find(|p| p.key == c.key) else { continue };
                let (mid, w) = ((c.x + c.w / 2.0) * f, apart - 6.0);
                ui.write_mid(&p.name, st, l.strip_ink, Rect::new(mid - w / 2.0, r.y, w, r.h));
            }
            return;
        }
        let all = [(Clip::Speech, t!("Voice")), (Clip::Music, t!("Song")), (Clip::Game, t!("Game"))];
        let places = self.scene.columns();
        let now = self.round.now();
        for (i, (c, name)) in all.iter().enumerate() {
            // Right below their bar.
            let Some(at) = places.get(i) else { continue };
            // As wide as its words, unless that would touch the next one.
            let f = ui.fine();
            let mid = |c: &scene::Column| (c.x + c.w / 2.0) * f;
            let apart = places.windows(2).map(|p| (mid(&p[1]) - mid(&p[0])).abs()).fold(f32::MAX, f32::min);
            let tw = ui.wide(name, st);
            let w = ((at.w + 6.0) * f).max((tw + 38.0).min(apart));
            let q = Rect::new(mid(at) - w / 2.0 + 1.0, r.y + 4.0, w - 2.0, r.h - 8.0);
            let id = format!("clip/{i}");
            let on = now == Some(*c);
            let t = ui.touch(&id, q, Node::new(Role::Button, *name).hint(if on { t!("Playing. Click to stop.") } else { t!("Plays this one.") }));
            let warm = ui.ease(&format!("{id}/warm"), if on { 1.0 } else if t.hover { 0.5 } else { 0.0 }, 0.14);
            if warm > 0.01 {
                ui.block(q, SMALL, l.strip.mix(l.strip_ink, warm * 0.24), 255);
            }
            let sign = if on { &*signs::PAUSE } else { &*signs::PLAY };
            let c1 = if on { l.strip_ink } else { l.strip_soft };
            // The sign, its room, and the words.
            let room = signs::PLAY.w as f32 * f + 8.0;
            if tw + room <= q.w - 2.0 {
                let x = q.x + (q.w - tw - room) / 2.0;
                ui.sign(sign, Rect::new(x, q.y, room - 8.0, q.h), c1);
                ui.write_mid(name, Style::new(14.0).medium().one_line(), c1, Rect::new(x + room, q.y, tw + 2.0, q.h));
            } else {
                ui.write_mid(name, st, c1, q);
            }
            if t.ring {
                ui.outline(q, SMALL, l.strip_ink);
            }
            if t.clicked && self.calm {
                let c = if on { self.round.stop() } else { self.round.start(ui.now, BY_EAR, i) };
                self.media(c);
            } else if t.clicked && self.quiet.is_some() {
                // It never came down so far: once more, and still nothing before it does.
                self.ask(ui, BY_EAR, i, QUIET);
            }
        }
    }

    /// He sits at the other end of a table and talks.
    fn table(&mut self, ui: &mut Ui, wide: i32, top: f32) {
        let (night, tall) = (ui.look.night, scene::dots(ui).1);
        let edge = tall * 6 / 10;
        (self.desert.ground, self.desert.sun, self.desert.stars) = (tall - edge - 6, 82, 0);
        let mut s = self.desert.get(wide, tall, tall + 60, tall - edge + 26, night).clone();
        let cx = wide / 2;
        let talks = self.round.now().is_some() || self.step() == Step::Mic;
        let t = if ui.still { 0.8 } else { ui.now as f32 };
        // How loud he speaks right now. His head goes with it a little.
        let voice = |t: f32| if talks { ((t * 7.0).sin() * (t * 2.9).sin()).abs() } else { 0.0 };
        let wears = if self.step() == Step::Mic { self.wears() } else { fox::Wears::Nothing };
        let him = Pose { wears, t: if ui.still { 0.0 } else { t + 70_000.0 }, nod: if ui.still { 0.0 } else { voice(t) * 0.6 }, ..Default::default() };
        pets::draw(&him).stand(&mut s, cx, edge + 11);
        table(&mut s, cx, edge, night);
        pot(&mut s, cx - 44, edge + 16, night);
        // His glass, and ours, which is nearer.
        glass(&mut s, cx + 24, edge + 9, false, t, night);
        glass(&mut s, cx + 48, edge + 31, true, t + 1.3, night);
        // What he says, as a voice looks.
        let (bx, by) = (cx + 24, edge - 56);
        crate::scene::paper(&mut s, bx, by, 50, 24);
        let ink = Rgb(0x4A2738);
        for i in 0..10 {
            let f = i as f32;
            let k = if talks && !ui.still { ((t * 8.0 + f * 1.3).sin() * (t * 3.1 + f * 0.7).sin()).abs() } else { [0.2, 0.7, 0.4, 0.9, 0.5, 0.75, 0.3, 0.6, 0.45, 0.2][i as usize] * if talks || ui.still { 1.0 } else { 0.25 } };
            let h = 1 + (k * 7.0).round() as i32;
            s.fill(bx + 6 + i * 4, by + 12 - h, 2, 2 * h, ink);
        }
        ui.sprite_fine(&s, 0.0, top);
        if !ui.still {
            ui.later(1.0 / 30.0);
        }
    }

    /// The corner of the screen where he lives, as if through a magnifying glass.
    fn clock(&mut self, ui: &mut Ui, wide: i32, top: f32) {
        let (night, f, tall) = (ui.look.night, ui.fine(), scene::dots(ui).1);
        let bar = 42;
        let y = tall - bar;
        (self.desert.ground, self.desert.sun, self.desert.stars) = (bar - 2, 30, 0);
        let mut s = self.desert.get(wide, tall, tall + 60, bar + 34, night).clone();
        let (dark, edge, mark) = (Rgb(0x1E1826), Rgb(0x3A3046), Rgb(0x3F354C));
        s.fill(0, y, wide, bar, dark);
        s.fill(0, y, wide, 1, edge);
        let face = pets::face(if ui.now % 4.4 < 0.13 && !ui.still { Mood::Blink } else { Mood::Calm });
        let fx = wide - face.w - 78;
        // Windows of other programs, only as marks.
        for i in (0..4).filter(|i| 28 + i * 23 < fx - 34) {
            let x = 12 + i * 23;
            s.fill(x + 1, y + 12, 15, 17, mark);
            s.fill(x, y + 13, 17, 15, mark);
            s.fill(x + 1, y + 12, 15, 1, mark.shade(0.12));
        }
        s.fill(fx - 6, y + 4, face.w + 12, bar - 8, edge);
        s.fill(fx - 5, y + 3, face.w + 10, bar - 6, edge);
        s.put(&face, fx, y + (bar - face.h) / 2);
        // Here he is.
        let up = if ui.still { 0 } else { ((ui.now * 4.2).sin() * 2.5).round() as i32 };
        let arrow = [".....ooooo.....", ".....oablo.....", ".....oablo.....", ".....oablo.....", ".....oablo.....", ".....oablo.....", "oooooooabloooooo", "oaaaaaaabllllllo", ".oaaaaaabllllo.", "..oaaaaabllo...", "...oaaaablo....", "....oaaabo.....", ".....oaao......", "......oo......."];
        let ramp = if night { [Rgb(0x1B1029), Rgb(0xE79A5C), Rgb(0xF7BE7C), Rgb(0xFFE3B0)] } else { [Rgb(0x4A2738), Rgb(0xA83244), Rgb(0xCB5450), Rgb(0xEE935E)] };
        let arrow = Sprite::read(&arrow, |c| Some(match c { 'o' => ramp[0], 'a' => ramp[1], 'b' => ramp[2], 'l' => ramp[3], _ => return None }));
        s.put(&arrow, fx + (face.w - arrow.w) / 2, y - 20 + up);
        ui.sprite_fine(&s, 0.0, top);
        // The signs and the time stand next to him, in the dots of all signs and in ordinary letters.
        let pale = Rgb(0xD9CFE2);
        let row = |from: i32, w: i32| Rect::new(from as f32 * f, top + y as f32 * f, w as f32 * f, bar as f32 * f);
        ui.sign(&signs::UP, row(fx - 26, 16), pale);
        ui.sign(&signs::SPEAKER, row(fx + face.w + 10, 20), pale);
        let q = row(fx + face.w + 32, wide - fx - face.w - 36);
        ui.write_mid(&crate::settings::parts::hour(base::win::minute_of_day()), Style::new(14.0).medium().center().one_line(), pale, q);
        if !ui.still {
            ui.later(1.0 / 20.0);
        }
    }

    // ---- the lowest row ----

    fn foot(&mut self, ui: &mut Ui, r: Rect) {
        let l = ui.look;
        let d = ui.d();
        let step = self.step();
        let y = r.y + (r.h - 44.0) / 2.0 - 2.0;
        let label = match step {
            Step::Hello => t!("Pick my limit"),
            Step::Ear => t!("Yes, this is it"),
            Step::Voice => t!("Sounds right"),
            Step::Mic => t!("Next"),
            Step::Done => t!("Done"),
        };
        let w = (push_wide(ui, label) + 20.0).max(132.0);
        let next = Rect::new(r.right() - w, y, w, 44.0);
        let mut x = r.x - 8.0;
        let mut back = false;
        if self.at > 0 {
            let w = push_wide(ui, t!("Back"));
            back = ui.button_in("back", Rect::new(x, y, w, 44.0), t!("Back"), None, Kind::Plain);
            x += w + 2.0;
        }
        let mut skip = false;
        if step != Step::Done {
            let w = push_wide(ui, t!("Skip"));
            skip = ui.button_in("skip", Rect::new(x, y, w, 44.0), t!("Skip"), None, Kind::Plain);
            x += w + 2.0;
        }
        // Where we are, if there is room: small squares, and a longer one for now.
        let n = self.steps.len() as f32;
        let all = (n * 4.0 + 3.0) * d;
        let free = next.x - x;
        if free > all + 16.0 {
            // In the middle of the window when nothing is in the way.
            let mut at = ((ui.w - all) / 2.0).clamp(x + 8.0, next.x - 8.0 - all);
            for i in 0..self.steps.len() {
                let k = ui.ease(&format!("dots/{i}"), if i == self.at { 1.0 } else { 0.0 }, 0.18);
                let w = (2.0 + (3.0 * k).round()) * d;
                ui.block(Rect::new(at, y + 22.0 - d, w, 2.0 * d), &[], l.line.mix(l.ink, k), 255);
                at += w + 2.0 * d;
            }
        }
        ui.say("where", Rect::new(x, y, 1.0, 44.0), Node::new(Role::Text, t!("Step {} of {}", self.at + 1, self.steps.len())));
        // The second half of a double click hits the button of the next step, which stands in the same place. It must not skip the
        // step where one picks the loudness.
        let hasty = ui.input == Input::Up && ui.now - self.since < 0.45;
        if ui.button_in("next", next, label, None, Kind::Main) {
            // What one has just clicked on the slider is what counts, not where it has got to.
            self.hurry = !hasty && self.way.is_some();
            if !hasty && !self.hurry {
                self.next(ui);
            }
        } else if self.hurry && self.way.is_none() && self.pulled.is_none() {
            self.next(ui);
        } else if hasty {
            // Back and Skip stand in one place, too, and Skip in the first step goes past all of it.
        } else if skip {
            self.skip(ui);
        } else if back {
            self.go(ui, self.at - 1);
        }
    }
}

/// A table of old wood that gets wider towards us, with a woven cloth on it. `y` = its far edge.
fn table(s: &mut Sprite, cx: i32, y: i32, night: bool) {
    let wood = if night { [0x4A2C40, 0x6B4048, 0x87564E, 0xA9735C, 0xD9A47C] } else { [0x6B3A45, 0x8E4F4B, 0xA96552, 0xC4805C, 0xEDB67E] }.map(Rgb);
    let cloth = if night { [0x5E1F42, 0x83304E, 0xF0C27E] } else { [0x8C2A40, 0xB03A47, 0xF8CC78] }.map(Rgb);
    // A soft shadow of the table on the sand, then the top of it row by row.
    for j in 0..s.h - y {
        let half = 62.0 + j as f32 * 0.95;
        let (a, b) = (cx - half as i32, cx + half as i32);
        for x in a..b {
            let u = (x - cx) as f32 / half;
            // Five boards, and the gaps between them run towards us.
            let board = (u + 1.0) * 2.5;
            let gap = (board.fract() * half / 2.5) < 1.0 && board > 0.5;
            let mut c = if gap { wood[1] } else { wood[2 + ((board as i32 * 7 + 3) % 4 == 0) as usize] };
            // A few long lines in the wood, along the boards.
            let line = (board.fract() * 5.0) as i32;
            if !gap && chance(line + board as i32 * 9, 3) < 0.45 && chance(j / 9 + line * 5, board as i32 + 8) < 0.4 && (board.fract() * 5.0).fract() * half / 12.5 < 1.0 {
                c = wood[1].mix(wood[2], 0.6);
            }
            // The cloth lies across the middle, with a golden seam.
            let v = u.abs() * half / (14.0 + j as f32 * 0.24);
            if v < 1.0 {
                // Diamonds along its middle, the further away the smaller.
                let motif = [(7.0, 2.6), (17.0, 3.6), (30.0, 4.8), (47.0, 6.4)].iter().any(|(at, r)| {
                    let far = (x - cx).abs() as f32 / (r * 1.5) + (j as f32 - at).abs() / r;
                    far < 1.0 && far > 0.35
                });
                c = if v > 0.90 || motif { cloth[2] } else if v > 0.78 { cloth[0] } else { cloth[1] };
            }
            s.set(x, y + j, if j == 0 { c.mix(wood[4], 0.75) } else if x >= b - 2 { wood[4] } else if x < a + 2 { wood[1] } else { c });
        }
    }
}
/// A tea pot of brass, its foot on row `y`.
fn pot(s: &mut Sprite, x: i32, y: i32, night: bool) {
    const POT: [&str; 21] = [
        "...........ocb..........",
        "...........obb..........",
        "..........oabco.........",
        ".........oabbcco........",
        "........oabbbbcco.......",
        ".......oooooooooo..ooo..",
        ".......oaabbbbcco.occbo.",
        "ooo...oaabbbbbcccoob.obo",
        "obco..oaabbbbbccwco...bo",
        ".obcooaabbbbbbbcwcco..bo",
        "..obcoaabbbbbbbcwcco..bo",
        "...obaaabbbbbbbbcccco.bo",
        "...oaaaabbbbbbbbcccco.bo",
        "...oaaaabbbbbbbbbcccoobo",
        "...oaaaaabbbbbbbbcccobo.",
        "...oaaaaabbbbbbbbbccoo..",
        "....oaaaaabbbbbbbcco....",
        "....oaaaaaabbbbbbbco....",
        ".....oaaaaaabbbbbbo.....",
        "......oooooooooooo......",
        ".......oaaaabbbbo.......",
    ];
    let c = if night { [0x1B1029, 0x7A4A48, 0xB97F55, 0xEDBA7E, 0xFFF0CE] } else { [0x4A2738, 0xA8623E, 0xE09B4E, 0xF9CC78, 0xFFF6DC] }.map(Rgb);
    shade(s, x + 1, y, 13, 3);
    let pic = Sprite::read(&POT, |k| Some(c[match k { 'o' => 0, 'a' => 1, 'b' => 2, 'c' => 3, 'w' => 4, _ => return None }]));
    s.put(&pic, x - 12, y - pic.h);
}
/// A small glass of tea, steaming.
fn glass(s: &mut Sprite, x: i32, y: i32, near: bool, t: f32, night: bool) {
    let small: &[&str] = &["olllllllo", "olttttTwo", "oaaaabbwo", ".oaaabbo.", ".oggggGo.", "oaaaaabbo", "oaaaaabwo", "oaaaaabbo", ".ooooooo."];
    let big: &[&str] = &["ollllllllllllo", "olttttttttTTwo", "oaaaaaaaaabwwo", "oaaaaaaaaabbwo", ".oaaaaaaaabwo.", ".oaaaaaaaabbo.", ".oggggggggGGo.", "..oaaaaaabbo..", ".oggggggggGGo.", ".oaaaaaaaabbo.", "oaaaaaaaaabbwo", "oaaaaaaaaabbwo", "oaaaaaaaaaabbo", ".oaaaaaaaabbo.", "..oooooooooo.."];
    let c = |k: char| {
        let v = match (k, night) {
            ('o', false) => 0x4A2738,
            ('o', true) => 0x1B1029,
            ('l', false) => 0xFFF3DC,
            ('l', true) => 0xD9C3CE,
            ('t', _) => 0xA85A2C,
            ('T', _) => 0xD98A3E,
            ('a', false) => 0xC46F36,
            ('a', true) => 0x9A5638,
            ('b', false) => 0xE59A4C,
            ('b', true) => 0xC07C48,
            ('w', false) => 0xFFE9C0,
            ('w', true) => 0xE8C8A4,
            ('g', false) => 0xF0BC50,
            ('g', true) => 0xC69450,
            ('G', _) => 0xFFE49A,
            _ => return None,
        };
        Some(Rgb(v))
    };
    let pic = Sprite::read(if near { big } else { small }, c);
    shade(s, x + 1, y, pic.w / 2 + 2, if near { 3 } else { 2 });
    let (left, top) = (x - pic.w / 2, y - pic.h);
    s.put(&pic, left, top);
    // Two threads of steam that wind upwards.
    let ink = if night { Rgb(0x9C86B8) } else { Rgb(0xFFF3DC) };
    let long = if near { 11 } else { 7 };
    for i in 0..2 {
        for j in 0..long {
            let f = j as f32;
            let px = left + pic.w * (1 + 2 * i) / 4 + ((f * 0.55 - t * 2.2 + i as f32 * 2.0).sin() * (0.5 + f * 0.13)).round() as i32;
            if (j + (t * 5.0) as i32 + i * 3) % 6 != 5 {
                s.set(px, top - 2 - j, ink);
            }
        }
    }
}
/// The shadow of something that stands at column `x`: it falls to the lower left.
fn shade(s: &mut Sprite, x: i32, y: i32, half: i32, high: i32) {
    for j in 0..high {
        for i in -half - 3 + j..half - 1 - j * 2 {
            let (px, py) = (x + i - j, y - 1 + j);
            let c = s.at(px, py);
            if c != 0 {
                s.set(px, py, Rgb(c & 0xFF_FFFF).mix(Rgb(0x2E1630), 0.35));
            }
        }
    }
}

fn push_wide(ui: &Ui, label: &str) -> f32 {
    ui.wide(label, Style::new(16.0).medium()) + 26.0
}
/// The speaker without its waves.
static QUIETER: std::sync::LazyLock<Sprite> = std::sync::LazyLock::new(|| {
    let mut s = Sprite::new(7, signs::SPEAKER.h);
    s.put(&signs::SPEAKER, 0, 0);
    s
});

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clips_follow_each_other_and_end_by_themselves() {
        let mut r = Round::default();
        let all = [Clip::Speech, Clip::Music, Clip::Game];
        assert!(matches!(r.start(0.0, &all, 0), MediaCmd::Clip(Some(Clip::Speech))));
        // Every clip takes a second. What the view says comes a little later.
        let (mut heard, mut t, mut playing, mut until) = (vec![Clip::Speech], 0.0, Some(Clip::Speech), 1.0);
        while t < 60.0 {
            t += 0.05;
            if t > until {
                playing = None;
            }
            if let Some(MediaCmd::Clip(Some(c))) = r.next(t, playing) {
                heard.push(c);
                (playing, until) = (Some(c), t + 1.0);
            }
        }
        assert_eq!(heard.len(), 12, "{heard:?}");
        assert_eq!(heard[..4], [Clip::Speech, Clip::Music, Clip::Game, Clip::Speech]);
        assert!(!r.on && !r.silent);
    }
    #[test]
    fn no_output_is_noticed() {
        let mut r = Round::default();
        r.start(10.0, &[Clip::Speech], 0);
        assert!(r.next(12.0, None).is_none() && r.on);
        assert!(r.next(14.5, None).is_none() && !r.on && r.silent);
    }

    use crate::settings::{parts::RISE, stage::{Robot, Stage}};
    use base::Hub;
    fn tail(h: &Stage, n: usize) -> Vec<String> {
        let s = h.sent();
        s[s.len().saturating_sub(n)..].to_vec()
    }

    #[test]
    fn a_double_click_doesnt_skip_the_step_where_one_picks() {
        let hub = Stage::new();
        hub.change(&mut |s| s.set_up = false);
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        r.wait(0.6);
        r.mem.pointer = Some(r.node("next").unwrap().seen.center());
        for i in [Input::None, Input::Down, Input::Up, Input::Down, Input::Up] {
            r.step(0.03, i);
        }
        drop(r);
        assert!(f.step() == Step::Voice && !hub.settings().set_up);
    }
    #[test]
    fn closed_at_the_last_step_the_switch_still_counts() {
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        f.at = f.steps.len() - 1;
        f.closed();
        f.closed();
        assert_eq!(hub.sent().iter().filter(|s| s.contains("StartWithWindows(true)")).count(), 1);
    }

    #[test]
    fn the_whole_way_with_the_keyboard_alone() {
        let hub = Stage::new();
        hub.change(&mut |s| {
            s.set_up = false;
            s.outputs.clear();
        });
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        r.wait(0.1);
        assert_eq!(r.mem.focus.as_deref(), Some("next"), "Enter goes on at once");
        r.key(Key::Enter);
        // Quiet first, then the voice.
        assert_eq!(tail(&hub, 2), ["Loud(Loudness(50.0))", "Media(Clip(Some(Speech)))"]);
        r.wait(0.3);
        // It sounds like somebody across the table at what we call 70.
        r.step(0.02, Input::Focus("loudness".into()));
        for _ in 0..4 {
            r.key(Key::PageUp);
        }
        assert_eq!(hub.made.loudness.get(), 70.0);
        r.step(0.02, Input::Focus("next".into()));
        r.key(Key::Enter);
        assert!(hub.sent().contains(&"Loud(SoundsLike(60.0))".to_string()) && !hub.settings().set_up);
        // The pick begins quiet again, and what is picked stays, with its number.
        r.wait(0.3);
        assert_eq!(tail(&hub, 2), ["Loud(Loudness(50.0))", "Media(Clip(Some(Speech)))"]);
        r.step(0.02, Input::Focus("loudness".into()));
        for _ in 0..3 {
            r.key(Key::PageUp);
        }
        r.step(0.02, Input::Focus("next".into()));
        r.key(Key::Enter);
        assert!(hub.settings().set_up);
        assert_eq!(tail(&hub, 2), ["Loud(Loudness(65.0))", "Media(Clip(None))"]);
        assert_eq!(hub.sent().iter().filter(|s| s.contains("SoundsLike")).count(), 1);
        r.step(0.02, Input::Focus("next".into()));
        r.key(Key::Enter);
        assert_eq!(hub.settings().sound.call_mode, CallMode::Normal);
        r.step(0.02, Input::Focus("next".into()));
        r.key(Key::Enter);
        assert!(r.closed);
        assert_eq!(tail(&hub, 1), ["App(StartWithWindows(true))"]);
    }

    #[test]
    fn whoever_never_talks_into_them_connects_faster() {
        let hub = Stage::new();
        hub.change(&mut |s| s.sound.call_mode = CallMode::Normal);
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("next") && r.click("next"));
        // Not answered: nothing changes.
        assert!(r.node("mic/0").is_some_and(|n| n.name == t!("No")));
        assert!(r.click("mic/0") && r.click("next"));
        assert_eq!(hub.settings().sound.call_mode, CallMode::Off);
    }

    #[test]
    fn whoever_had_no_limit_has_none_after_skip() {
        let hub = Stage::new();
        *hub.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().limit = None));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("skip") && r.click("skip"));
        assert!(hub.sent().contains(&"Loud(NoLimit(\"demo-airpods\", 72.0))".to_string()), "{:?}", hub.sent());
    }

    /// Nothing gets louder than the limit by them, so here they have to move the limit.
    #[test]
    fn the_volume_keys_turn_the_voice_too() {
        let hub = Stage::new();
        let volume = Rc::new(std::cell::Cell::new(0.5f32));
        let v = volume.clone();
        *hub.loud.borrow_mut() = Some(Box::new(move |l| l.output.as_mut().unwrap().volume = v.get()));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        r.wait(0.6);
        for _ in 0..4 {
            volume.set(volume.get() + 0.02);
            r.wait(0.1);
        }
        assert_eq!(hub.made.loudness.get(), 54.0);
        // Down with a key moves nothing here: it's quieter already.
        volume.set(volume.get() - 0.04);
        r.wait(0.1);
        assert_eq!(hub.made.loudness.get(), 54.0);
        assert!(r.click("next") && hub.sent().contains(&"Loud(SoundsLike(60.0))".to_string()));
    }

    #[test]
    fn skipping_leaves_good_defaults() {
        let hub = Stage::new();
        hub.change(&mut |s| s.set_up = false);
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        // Past all of it, but where the fox lives is still said.
        assert!(r.click("skip") && !r.closed && r.node("start").is_some());
        assert!(hub.settings().set_up && !hub.sent().iter().any(|c| c.starts_with("Loud")), "nothing was changed: {:?}", hub.sent());
        assert!(r.click("next") && r.closed);
        assert_eq!(tail(&hub, 1), ["App(StartWithWindows(true))"]);

        // Skipping only the loudness puts back what was there before.
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("skip"));
        assert_eq!(hub.made.loudness.get(), 50.0);
        r.slide("loudness", 55.0);
        assert!(r.click("skip"));
        assert_eq!(hub.made.loudness.get(), 72.0);
        assert!(!hub.sent().iter().any(|c| c.contains("SoundsLike")));
    }

    #[test]
    fn a_voice_nobody_turned_says_nothing_about_their_ears() {
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("next"));
        assert!(!hub.sent().iter().any(|c| c.contains("SoundsLike")), "{:?}", hub.sent());
        // No number at the voice, because there it would mislead.
        assert!(r.click("back"));
        r.wait(0.1);
        assert!(r.node("loudness").unwrap().value.ends_with('%'));
    }

    /// With the volume keys, or on the stem of the AirPods: that is turning it, too.
    #[test]
    fn a_voice_turned_somewhere_else_counts() {
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        r.wait(0.3);
        hub.made.loudness.set(62.0);
        r.wait(0.1);
        assert!(r.click("next"));
        assert!(hub.sent().contains(&"Loud(SoundsLike(60.0))".to_string()), "{:?}", hub.sent());
    }

    #[test]
    fn leaving_in_the_middle_puts_everything_back() {
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        r.slide("loudness", 55.0);
        f.closed();
        assert_eq!(tail(&hub, 2), ["Media(Clip(None))", "Loud(Loudness(72.0))"]);

        // The voice was a table's at 56, so every number moves by 4, and what was called 72 is called 76 now.
        let hub = Stage::new();
        let h = Rc::downgrade(&hub);
        *hub.loud.borrow_mut() = Some(Box::new(move |v| {
            if h.upgrade().is_some_and(|h| h.sent().iter().any(|c| c.contains("SoundsLike"))) {
                v.output.as_mut().unwrap().loudest += 4.0;
            }
        }));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        r.slide("loudness", 56.0);
        assert!(r.click("next"));
        f.closed();
        assert_eq!(tail(&hub, 2), ["Media(Clip(None))", "Loud(Loudness(76.0))"]);

        // Picked, back to the voice, and closed there: the picked one stays.
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("next"));
        r.slide("loudness", 55.0);
        assert!(r.click("next") && r.click("back") && r.click("back"));
        r.wait(0.1);
        assert_eq!(hub.made.loudness.get(), 50.0, "a voice begins quiet every time");
        f.closed();
        assert_eq!(hub.made.loudness.get(), 55.0);
        assert!(hub.settings().set_up);
    }

    #[test]
    fn a_slip_of_the_mouse_cant_blast_anybody() {
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        let n = r.node("loudness").unwrap().seen;
        r.mem.pointer = Some((n.x + n.w - 2.0, n.y + n.h / 2.0));
        r.step(0.02, Input::None);
        r.step(0.02, Input::Down);
        let mut last = hub.made.loudness.get();
        assert!(last < 52.0);
        for _ in 0..25 {
            r.step(0.02, Input::None);
            let now = hub.made.loudness.get();
            assert!(now - last <= RISE * 0.02 + 0.01, "{last} to {now} in 20 ms");
            last = now;
        }
        r.step(0.02, Input::Up);
        assert!((66.0..=76.0).contains(&last), "half a second later: {last}");
        // Let go: it still arrives where one clicked, but slowly enough to stop it.
        last = hub.made.loudness.get();
        for _ in 0..25 {
            r.step(0.02, Input::None);
            let now = hub.made.loudness.get();
            assert!(now > last && now - last <= 0.35, "{last} to {now} in 20 ms");
            last = now;
        }
        r.key(Key::Left);
        let last = hub.made.loudness.get();
        r.wait(0.5);
        assert_eq!(hub.made.loudness.get(), last, "any key stops it");
    }

    #[test]
    fn the_fox_asks_before_he_moves() {
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("still/move"));
        assert_eq!(hub.settings().look.move_anyway, Some(true));
        assert!(r.click("still/hold"));
        assert_eq!(hub.settings().look.move_anyway, Some(false));
        assert!(r.node("still/move").is_none(), "asked and answered");
        // Windows allows movement: no question.
        let mut f = FirstRun::new(Stage::new());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        r.still = false;
        r.wait(0.1);
        assert!(r.node("still/move").is_none());
    }

    #[test]
    fn a_clip_can_be_heard_again_and_stopped() {
        let hub = Stage::new();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("next"));
        assert!(r.click("clip/2"));
        assert_eq!(tail(&hub, 1), ["Media(Clip(Some(Game)))"]);
        assert!(r.click("clip/2"));
        assert_eq!(tail(&hub, 1), ["Media(Clip(None))"]);
    }

    #[test]
    fn headphones_on_a_cable_can_say_so() {
        let hub = Stage::new();
        *hub.sound.borrow_mut() = Some(Box::new(|v| v.outputs.iter_mut().for_each(|e| e.address = None)));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("through/0"));
        assert_eq!(hub.settings().outputs["demo-airpods"].headphones, Some(false));
        assert!(r.click("through/1"));
        r.wait(0.3);
        assert_eq!(hub.settings().outputs["demo-airpods"].headphones, Some(true));
        assert_eq!(tail(&hub, 2), ["Loud(Loudness(50.0))", "Media(Clip(Some(Speech)))"], "the voice begins again, quietly");
        // Bluetooth is sure: nobody is asked.
        let mut f = FirstRun::new(Stage::new());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.node("through/0").is_none());
    }

    #[test]
    fn without_headphones_there_is_no_question_about_them() {
        let hub = Stage::new();
        *hub.pods.borrow_mut() = Some(Box::new(|v| v.pairs.clear()));
        *hub.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().headphones = false));
        assert_eq!(FirstRun::new(hub).steps, [Step::Hello, Step::Voice, Step::Ear, Step::Done]);
        // And without any output it still goes through.
        let hub = Stage::new();
        *hub.loud.borrow_mut() = Some(Box::new(|v| v.output = None));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        for _ in 0..6 {
            r.click("next");
            r.wait(0.1);
        }
        assert!(r.closed && hub.settings().set_up);
        assert!(!hub.sent().iter().any(|c| c.contains("Loudness(")), "{:?}", hub.sent());
    }

    /// An app whose volume part isn't there yet, or slow, as at the very first start: `None` = no output known.
    fn late() -> (Rc<Stage>, Rc<std::cell::Cell<Option<(&'static str, f32)>>>) {
        let hub = Stage::new();
        let real: Rc<std::cell::Cell<Option<(&'static str, f32)>>> = Rc::default();
        let r = real.clone();
        *hub.loud.borrow_mut() = Some(Box::new(move |v| match r.get() {
            Some((id, l)) => {
                let o = v.output.as_mut().unwrap();
                (o.id, o.loudness, o.limit, o.headphones) = (id.into(), l, Some(l), true);
            }
            None => v.output = None,
        }));
        (hub, real)
    }
    fn clips(h: &Stage) -> usize {
        h.sent().iter().filter(|c| c.starts_with("Media(Clip(Some")).count()
    }

    #[test]
    fn the_output_may_be_known_only_after_the_window_is_open() {
        let (hub, real) = late();
        *hub.pods.borrow_mut() = Some(Box::new(|v| v.pairs.clear()));
        let mut f = FirstRun::new(hub.clone());
        assert_eq!(f.steps.len(), 4, "nothing is known yet");
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        real.set(Some(("pods", 92.0)));
        r.wait(0.1);
        assert!(r.click("next"));
        assert_eq!(tail(&hub, 1), ["Loud(Loudness(50.0))"]);
        real.set(Some(("pods", 50.0)));
        r.wait(0.2);
        assert_eq!(tail(&hub, 1), ["Media(Clip(Some(Speech)))"]);
        assert!(r.click("skip"));
        r.wait(0.2);
        assert_eq!(clips(&hub), 2, "the pick begins with the voice as well");
        assert!(r.click("skip"));
        assert!(tail(&hub, 2).contains(&"Loud(Loudness(92.0))".to_string()), "{:?}", hub.sent());
        assert_eq!(clips(&hub), 2, "and no voice at the loudness from before");
    }

    #[test]
    fn nothing_plays_before_it_was_seen_to_be_quiet() {
        let (hub, real) = late();
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        // Faster than the volume part: there is no output at all yet.
        assert!(r.click("next") && r.click("skip"));
        r.wait(1.0);
        r.click("clip/0");
        assert_eq!(clips(&hub), 0, "{:?}", hub.sent());
        // It comes at full volume, and turning it down takes a while.
        real.set(Some(("pods", 98.0)));
        r.wait(1.0);
        assert!(hub.sent().contains(&"Loud(Loudness(50.0))".to_string()));
        r.wait(4.0);
        assert!(r.click("clip/1"), "it has given up, and somebody asks for the song");
        assert_eq!(clips(&hub), 0, "still at 98 dB: {:?}", hub.sent());
        real.set(Some(("pods", 50.5)));
        r.wait(0.2);
        assert_eq!((clips(&hub), tail(&hub, 1)), (1, vec!["Media(Clip(Some(Music)))".to_string()]));
        // Another output takes over in the middle, loud as well: silence first. The old one was at 98 and gets that back.
        real.set(Some(("speakers", 90.0)));
        r.wait(0.5);
        assert_eq!(tail(&hub, 3), ["Media(Clip(None))", "Loud(LoudnessOf(\"pods\", 98.0))", "Loud(Loudness(50.0))"]);
        real.set(Some(("speakers", 50.0)));
        r.wait(0.2);
        assert_eq!(clips(&hub), 2);
        // Closed now: this output gets its own loudness back, not that of the other one.
        f.closed();
        assert_eq!(tail(&hub, 2), ["Media(Clip(None))", "Loud(Loudness(90.0))"]);
    }

    /// Somebody begins with the speakers, and in the middle of it the AirPods come.
    #[test]
    fn headphones_that_come_in_the_middle_begin_from_nothing() {
        let (hub, real) = late();
        real.set(Some(("speakers", 50.0)));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        r.wait(0.2);
        r.step(0.02, Input::Focus("loudness".into()));
        r.key(Key::PageUp);
        real.set(Some(("pods", 88.0)));
        r.wait(0.2);
        real.set(Some(("pods", 50.0)));
        r.wait(0.2);
        // Turned was the voice on the speakers. About these nobody has said anything.
        assert!(r.click("next"));
        assert!(!hub.sent().iter().any(|c| c.contains("SoundsLike")), "{:?}", hub.sent());
    }
    /// Windows changes over, and for a moment nobody knows the new output yet.
    #[test]
    fn the_speakers_get_their_loudness_back_after_a_moment_without_any_output() {
        let (hub, real) = late();
        real.set(Some(("speakers", 72.0)));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        real.set(Some(("speakers", 50.0)));
        r.wait(0.2);
        real.set(None);
        r.wait(0.1);
        real.set(Some(("pods", 88.0)));
        r.wait(0.2);
        let back = |h: &Stage| h.sent().iter().filter(|c| **c == "Loud(LoudnessOf(\"speakers\", 72.0))").count();
        assert_eq!(back(&hub), 1, "{:?}", hub.sent());
        // The same one is back after a moment: nothing to give back, it's still needed quiet.
        real.set(None);
        r.wait(0.1);
        real.set(Some(("pods", 50.0)));
        r.wait(0.2);
        assert!(!hub.sent().iter().any(|c| c.contains("LoudnessOf(\"pods\"")), "{:?}", hub.sent());
    }
    #[test]
    fn a_click_far_up_was_meant_for_the_old_output() {
        let (hub, real) = late();
        real.set(Some(("speakers", 50.0)));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        r.wait(0.2);
        let n = r.node("loudness").unwrap().seen;
        r.mem.pointer = Some((n.x + n.w - 2.0, n.y + n.h / 2.0));
        for i in [Input::None, Input::Down, Input::Up] {
            r.step(0.02, i);
        }
        r.wait(0.2);
        // Below the highest level, so that the way up would still be open.
        real.set(Some(("pods", 70.0)));
        let before = hub.sent().len();
        r.wait(0.5);
        let asked: Vec<String> = hub.sent()[before..].iter().filter(|c| c.contains("Loudness(")).cloned().collect();
        assert_eq!(asked, ["Loud(Loudness(50.0))"], "they are turned down, and nothing turns them up again");
    }

    #[test]
    fn an_output_that_stays_loud_stays_silent() {
        let (hub, real) = late();
        real.set(Some(("pods", 95.0)));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next"));
        r.wait(5.0);
        assert_eq!(clips(&hub), 0, "{:?}", hub.sent());
        assert!(f.round.silent, "and it says so");
    }

    #[test]
    fn sound_that_is_switched_off_can_be_switched_on() {
        let hub = Stage::new();
        *hub.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().muted = true));
        let mut f = FirstRun::new(hub.clone());
        let mut r = Robot::new(&mut f, 560.0, 620.0);
        assert!(r.click("next") && r.click("unmute"));
        assert_eq!(tail(&hub, 1), ["Loud(MuteOutput(false))"]);
    }
}
