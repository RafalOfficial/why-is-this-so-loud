//! The settings window: pages on the left in front of a desert, one calm column on the right. It keeps nothing by itself:
//! every picture reads the settings and views from the [`Hub`] again.
use crate::{
    fox,
    pets::{self, Mood, Pose},
};
use base::{Hub, Settings, hub::*, loud::*, media::{MediaCmd, MediaView}, pods::PodsView, sound::SoundView, t};
use kit::{
    window::{Spot, Window},
    *,
};
use pictures::Pictures;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

mod about;
mod caught;
mod checks;
mod desert;
mod headphones;
mod history;
mod icons;
mod look;
mod loudness;
mod marks;
mod pictures;
pub mod programs;
mod shortcuts;
mod sound;
pub mod parts;

pub use caught::week_picture;
pub use desert::{Desert, GROUND};

thread_local! {
    /// The page an open window should turn to.
    static TURN: Cell<Option<Page>> = const { Cell::new(None) };
    /// The setting that should be in sight there, by the name of its widget.
    static AIM: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// The page Loudness, which is opened or turned to right after this, shows that setting, wherever it is.
pub fn aim(id: &'static str) {
    AIM.set(Some(id));
}

/// Opens the settings on this page, or turns to it when they are open.
pub fn open(hub: Rc<dyn Hub>, page: Page) {
    TURN.set(Some(page));
    let shape = Shape::Frame { title: t!("Why Is This So Loud?").into(), w: 868.0, h: 640.0, min: (560.0, 460.0) };
    if let Some(w) = Window::open(shape, Spot::Tray(None), Box::new(Book::new(hub, page))) {
        w.redraw();
    }
}

/// The pages in their order, with their sign and name.
pub const PAGES: [Page; 9] = [Page::Loudness, Page::Programs, Page::Caught, Page::Headphones, Page::Sound, Page::Shortcuts, Page::Look, Page::Checks, Page::About];
fn sign(p: Page) -> &'static Sprite {
    match p {
        Page::Loudness => &signs::SPEAKER,
        Page::Programs => &signs::LIST,
        Page::Caught => &marks::WHAT,
        Page::Headphones => &signs::HEADPHONES,
        Page::Sound => &signs::MIC,
        Page::Shortcuts => &signs::KEYS,
        Page::Look => &signs::EYE,
        Page::Checks => &signs::CHECK,
        Page::About => &signs::HEART,
    }
}
pub fn name(p: Page) -> &'static str {
    match p {
        Page::Loudness => t!("Loudness"),
        Page::Programs => t!("Programs"),
        Page::Caught => t!("What was that?"),
        Page::Headphones => t!("Headphones"),
        Page::Sound => t!("Sound"),
        Page::Shortcuts => t!("Shortcuts"),
        Page::Look => t!("Look"),
        Page::Checks => t!("Checks"),
        Page::About => t!("About"),
    }
}
/// The one sentence below the title.
fn about_page(p: Page) -> &'static str {
    match p {
        Page::Loudness => t!("Pick it once. Nothing gets louder, wherever Windows' volume stands."),
        Page::Programs => t!("Loud ones come down to your limit by themselves. Move a slider only if one should be louder or quieter."),
        Page::Caught => t!("The last loud moments, and what the fox did about them."),
        Page::Headphones => t!("AirPods and other headphones, and what happens by itself."),
        Page::Sound => t!("Where the sound goes, and which microphone listens."),
        Page::Shortcuts => t!("Keys that work everywhere, also in games."),
        Page::Look => t!("What the fox may do, and how everything looks."),
        Page::Checks => t!("What works, what doesn't, and buttons that fix it."),
        Page::About => t!("Free, open, and nobody watches."),
    }
}

/// What a page needs to draw itself.
pub struct Now<'a> {
    pub hub: &'a dyn Hub,
    pub set: Arc<Settings>,
    pub loud: Arc<LoudView>,
    pub pods: Arc<PodsView>,
    pub sound: Arc<SoundView>,
    pub media: Arc<MediaView>,
    pub app: Arc<AppView>,
    pub keep: &'a mut Keep,
}
impl Now<'_> {
    pub fn change(&self, mut f: impl FnMut(&mut Settings)) {
        self.hub.change(&mut f);
    }
    /// A switch that belongs to one field.
    pub fn flag(&self, ui: &mut Ui, id: &str, label: &str, hint: &str, on: bool, f: impl Fn(&mut Settings, bool)) {
        if let Some(v) = ui.switch(id, label, hint, on) {
            self.change(|s| f(s, v));
        }
    }
    /// The part of a page that is folded away under "More".
    pub fn more(&mut self, ui: &mut Ui, id: &'static str, f: impl FnOnce(&mut Ui, &mut Self)) {
        let (was, mut open) = (self.keep.open.contains(id), self.keep.open.contains(id));
        parts::more(ui, &format!("{id}/more"), &mut open, |ui| f(ui, self));
        if open && !was {
            self.keep.open.insert(id);
        } else if was && !open {
            self.keep.open.remove(id);
        }
    }
    pub fn wears(&self) -> fox::Wears {
        match self.sound.headsets.iter().find(|h| h.connected) {
            Some(h) if self.pods.pairs.iter().any(|p| p.address == h.address && p.shape == base::pods::Shape::Buds) => fox::Wears::Buds,
            Some(_) => fox::Wears::Headphones,
            None => fox::Wears::Nothing,
        }
    }
}

/// What stays between two pictures.
#[derive(Default)]
pub struct Keep {
    /// The parts that are folded open.
    pub open: HashSet<&'static str>,
    /// A page this one wants to turn to.
    pub turn: Option<Page>,
    /// The pair that gets a new name, and what was typed so far.
    pub rename: Option<(u64, String)>,
    /// What was typed into other fields and isn't good enough to be saved yet.
    pub typed: HashMap<String, String>,
    pub pictures: Pictures,
    pub icons: icons::Icons,
    pub order: programs::Order,
    /// The program whose details are open.
    pub program: Option<ProgramKey>,
    /// The loud moment that is open, and what the person said about one.
    pub moment: Option<std::time::SystemTime>,
    pub said: Option<caught::Said>,
    pub week: Desert,
    pub hello: Desert,
    pub history: history::History,
    /// When the week was copied.
    pub copied: Option<f64>,
    /// The loudness while the fox on the stairs is held.
    pub pulled: Option<f32>,
    /// A loudness slider that was clicked far up and still climbs.
    pub way: parts::Way,
    /// The program whose slider is held, and where it has got to.
    pub fader: Option<(ProgramKey, f32)>,
    /// The loudness from before the voice across the table was played, as so many dB below the loudest the output can get, and which
    /// output that was.
    pub voice: Option<(String, f32)>,
    pub voice_is: loudness::Voice,
    pub pressing: Option<shortcuts::Pressing>,
    pub views: look::Views,
    /// Made up for pictures and tests: does Windows ask programs to hold still?
    pub windows_still: Option<bool>,
    /// "Start over" was clicked once.
    pub reset: bool,
}

pub struct Book {
    hub: Rc<dyn Hub>,
    page: Page,
    keep: Keep,
    desert: Desert,
    /// Somebody strokes the fox.
    petted: f64,
    /// The setting this page was opened for, and until when it's looked for.
    aim: Option<(&'static str, f64)>,
}
impl Book {
    pub fn new(hub: Rc<dyn Hub>, page: Page) -> Book {
        hub.send(base::Cmd::Loud(LoudCmd::Watch(true)));
        Book { hub, page, keep: Keep::default(), desert: Desert::on(SAND), petted: -9.0, aim: None }
    }
    pub fn page(&self) -> Page {
        self.page
    }
    /// For pictures and tests: everything that can be folded open is.
    pub fn unfold(&mut self) {
        self.keep.open.extend(["loudness", "headphones", "sound", "look", "checks"]);
    }
    /// Whatever was in the middle of something on this page ends.
    fn leave(&mut self) {
        if self.keep.pressing.take().is_some() {
            self.hub.send(base::Cmd::App(AppCmd::HoldKeys(false)));
        }
        if let Some((id, below)) = self.keep.voice.take() {
            self.hub.send(base::Cmd::Media(MediaCmd::Clip(None)));
            if let Some(o) = self.hub.loud().output.as_ref().filter(|o| o.id == id) {
                // An answer from a moment ago may not be in the numbers yet: then rather too quiet than too loud.
                let late = matches!(self.keep.voice_is, loudness::Voice::Told(_, was) if (o.loudest - was).abs() < 0.05);
                let l = o.loudest - below + if late { (60.0 - o.loudness).min(0.0) } else { 0.0 };
                self.hub.send(base::Cmd::Loud(LoudCmd::Loudness(l)));
            }
        }
        self.keep.rename = None;
        self.keep.reset = false;
    }
    fn turn(&mut self, ui: &mut Ui, p: Page) {
        if p != self.page {
            self.leave();
            self.page = p;
            self.keep.order.forget();
            ui.scroll_to_top(&format!("page/{p:?}"));
            ui.jump("page/in", 1.0);
            ui.redo = true;
        }
    }
    /// Somebody was sent here for one setting: it gets the keyboard and a ring around it, and the page goes there. What is folded away
    /// opens for it, and that takes a few pictures.
    fn aims(&mut self, ui: &mut Ui) {
        // All of them are on this page. Another one that is still open must not take it away on the way here.
        if self.page == Page::Loudness && let Some(id) = AIM.take() {
            self.aim = Some((id, ui.now + 0.6));
            if id.starts_with("ceiling") {
                self.keep.open.insert("loudness");
                ui.jump("loudness/more/open", 1.0);
            }
        }
        let Some((id, end)) = self.aim else { return };
        if ui.now > end || !matches!(ui.input, Input::None) {
            self.aim = None;
            return;
        }
        (ui.mem.focus, ui.mem.ring) = (Some(id.into()), true);
        ui.input = Input::Focus(id.into());
        ui.later(0.0);
    }
}

/// Below this width the pages are only signs.
const NARROW: f32 = 720.0;

impl View for Book {
    fn name(&self) -> &'static str {
        "settings"
    }
    fn closed(&mut self) {
        self.leave();
        // The panel shows live levels, too. Whoever closes last says that nobody looks any more.
        if window::find("panel").is_none() {
            self.hub.send(base::Cmd::Loud(LoudCmd::Watch(false)));
        }
    }
    fn draw(&mut self, ui: &mut Ui) {
        if let Some(p) = TURN.take() {
            self.turn(ui, p);
        }
        self.aims(ui);
        let l = ui.look;
        ui.block(Rect::new(0.0, 0.0, ui.w, ui.h), &[], l.pan, 255);
        let hub = self.hub.clone();
        let wide = self.list(ui, &*hub);
        let mut keep = std::mem::take(&mut self.keep);
        let mut now = Now { hub: &*hub, set: hub.settings(), loud: hub.loud(), pods: hub.pods(), sound: hub.sound(), media: hub.media(), app: hub.app(), keep: &mut keep };
        let page = self.page;
        let all = Rect::new(wide, 0.0, ui.w - wide, ui.h);
        ui.scroll(&format!("page/{page:?}"), all, |ui| {
            let side = if ui.w < NARROW { 20.0 } else { 32.0 };
            let w = (all.w - 2.0 * side).min(600.0);
            // On a very wide window the column stands in the middle of its half.
            let x = all.x + ((all.w - w) / 2.0).max(side);
            // A page that was just opened comes up a little.
            let come = ui.ease("page/in", 0.0, 0.2);
            ui.at = kit::ui::At { x, y: ui.at.y + 26.0 + come * 16.0, w };
            ui.title(name(page));
            ui.space(7.0);
            ui.text(about_page(page), Style::new(15.0), l.soft);
            ui.space(18.0);
            match page {
                Page::Loudness => loudness::page(ui, &mut now),
                Page::Programs => programs::page(ui, &mut now),
                Page::Caught => caught::page(ui, &mut now),
                Page::Headphones => headphones::page(ui, &mut now),
                Page::Sound => sound::page(ui, &mut now),
                Page::Shortcuts => shortcuts::page(ui, &mut now),
                Page::Look => look::page(ui, &mut now),
                Page::Checks => checks::page(ui, &mut now),
                Page::About => about::page(ui, &mut now),
            }
            ui.space(28.0);
        });
        // And out of the haze.
        let come = ui.ease("page/in", 0.0, 0.2);
        if come > 0.01 {
            ui.block(all, &[], l.pan, (come * 255.0) as u32);
        }
        self.keep = keep;
        if let Some(p) = self.keep.turn.take() {
            self.turn(ui, p);
        }
    }
}

impl Book {
    /// The pages on the left. Returns how wide that is.
    fn list(&mut self, ui: &mut Ui, hub: &dyn Hub) -> f32 {
        let l = ui.look;
        let st = Style::new(15.0).medium().one_line();
        let small = ui.w < NARROW;
        let longest = PAGES.iter().map(|p| ui.wide(name(*p), st)).fold(0.0, f32::max);
        let (d, f) = (ui.d(), ui.fine());
        let wide = if small { 62.0 } else { (longest + 78.0).clamp(196.0, 290.0) };
        let wide = (wide / d).round() * d;
        let row = 40.0;
        let end = 14.0 + PAGES.len() as f32 * row;
        let (w, h) = ((wide / f).ceil() as i32, (ui.h / f).ceil() as i32);
        let room = ((ui.h - end - 6.0) / f) as i32;
        // The lowest row of dots ends exactly at the lower edge, and nothing goes past the right one.
        let old = ui.c.clip(ui.px(Rect::new(0.0, 0.0, wide, ui.h)));
        let pic = self.desert.get(w, h, room.max(0), 58, l.night);
        ui.sprite_fine(pic, 0.0, ui.h - h as f32 * f);
        self.resident(ui, hub, wide, room);
        ui.c.unclip(old);

        let target = PAGES.iter().position(|p| *p == self.page).unwrap_or(0) as f32;
        let at = ui.spring("list/at", target, 340.0, 0.82);
        let mark = Rect::new(9.0, 14.0 + at * row, wide - 18.0, row - 2.0);
        ui.block(mark, SMALL, l.btn, 255);
        let (mut to, mut focus) = (None, None);
        for (i, p) in PAGES.iter().enumerate() {
            let r = Rect::new(9.0, 14.0 + i as f32 * row, wide - 18.0, row - 2.0);
            let id = format!("list/{p:?}");
            let t = ui.touch(&id, r, Node::new(Role::Tab, name(*p)).on(*p == self.page));
            let warm = ui.ease(&format!("{id}/warm"), if t.hover && *p != self.page { 1.0 } else { 0.0 }, 0.12);
            if warm > 0.01 {
                ui.block(r, SMALL, l.ink, (warm * 26.0) as u32);
            }
            // The words change their colour while the mark slides over them.
            let over = (1.0 - (at - i as f32).abs() * 1.3).clamp(0.0, 1.0);
            let ink = l.ink.mix(l.btn_ink, over);
            ui.sign(sign(*p), Rect::new(r.x, r.y, 44.0, r.h), ink);
            if small {
                ui.tip(&id, r, name(*p));
            } else {
                ui.write_mid(name(*p), st, ink, Rect::new(r.x + 46.0, r.y, r.w - 54.0, r.h));
            }
            ui.ring(r.shrink(6.0, 6.0), t);
            if t.clicked {
                to = Some(i);
            } else if t.steps != 0 {
                let n = (i as i32 - t.steps).rem_euclid(PAGES.len() as i32) as usize;
                to = Some(n);
                focus = Some(format!("list/{:?}", PAGES[n]));
            }
        }
        // Only now: a widget that comes later in this picture must not see the same key again.
        if focus.is_some() {
            ui.mem.focus = focus;
        }
        if let Some(i) = to {
            self.turn(ui, PAGES[i]);
        }
        wide
    }

    /// The fox lives below the list, except where a page has him already: there is only one fox. `room` = free rows of fine dots.
    fn resident(&mut self, ui: &mut Ui, hub: &dyn Hub, wide: f32, room: i32) {
        let f = ui.fine();
        let (w, h) = pets::size(pets::chosen().0);
        let connected = hub.sound().headsets.iter().any(|h| h.connected);
        if room < h + SAND + 3 || wide < (w + 24) as f32 * f || matches!(self.page, Page::Loudness | Page::Caught | Page::Look | Page::Checks | Page::About) || self.page == Page::Headphones && connected {
            return;
        }
        let v = hub.loud();
        let at = ((wide * 0.36).max((w * 3 / 4) as f32 * f), ui.h - SAND as f32 * f);
        let r = Rect::new(at.0 - w as f32 / 2.0 * f, at.1 - h as f32 * f, w as f32 * f, h as f32 * f);
        if ui.mem.pointer.is_some_and(|(px, py)| r.has(px, py)) {
            self.petted = ui.now;
        }
        let mood = if ui.now - self.petted < 1.0 {
            Mood::Happy
        } else if v.hush {
            Mood::Hush
        } else if v.resting {
            Mood::Asleep
        } else {
            Mood::Calm
        };
        let wears = crate::panel::wears(&hub.pods(), &hub.sound());
        pets::draw(&Pose { mood, wears, t: alive(ui, 1.0), ..Default::default() }).show(ui, at, (0.0, ui.h));
        ui.say("list/fox", r, Node::new(Role::Picture, pets::name()));
    }
}

/// Rows of fine dots from the lower edge up to the sand he sits on.
pub const SAND: i32 = 13;
/// The clock of an animal on a page, or 0 for whoever wants stillness. Each of them has its own, `which` tells them apart.
pub fn alive(ui: &mut Ui, which: f32) -> f32 {
    if ui.still {
        return 0.0;
    }
    ui.later(1.0 / 15.0);
    ui.now as f32 + which * 10_000.0
}

#[cfg(test)]
#[path = "../../examples/pages/stage.rs"]
pub(crate) mod stage;
#[cfg(test)]
mod tests;
