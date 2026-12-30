//! The card for the case and the small notes by the clock.
//!
//! [`show`] decides: does it belong on the big card, on a note, or is now a bad time? The card ([`big`]) and the notes ([`note`])
//! read the views themselves while they are open, so what they show is never older than what the panel shows.
pub(crate) mod back;
pub mod big;
pub mod note;
pub mod queue;
pub mod quiet;
mod scene;
pub mod words;
#[cfg(test)]
mod stage;
#[cfg(test)]
mod tests;

use base::{
    Hub, Settings,
    hub::Show,
    settings::{Place, Size},
};
use big::{About, Big, Mail};
use kit::{
    Shape, Style, Ui, Window,
    window::{self, Spot},
};
use note::Note;
use queue::{Queue, Took};
use std::{cell::RefCell, rc::Rc};
use windows::Win32::Foundation::{POINT, RECT};

/// What is on the screen right now. Everything here happens on the thread of the windows.
#[derive(Default)]
struct Desk {
    card: Option<Open>,
    notes: Rc<RefCell<Queue>>,
}
/// The big card, and what is needed when it has left.
#[derive(Clone)]
struct Open {
    about: About,
    mail: Rc<RefCell<Mail>>,
    hub: Rc<dyn Hub>,
    spot: Spot,
}
thread_local!(static DESK: RefCell<Desk> = RefCell::default());

/// Shows something for a moment. It decides itself whether now is a bad time.
pub fn show(hub: Rc<dyn Hub>, what: Show, icon: Option<RECT>) {
    // A volume that moves updates the open note many times a second: that needs no new question to Windows.
    let moves = matches!(what, Show::Volume { .. }) && window::find("note").is_some();
    let asked = matches!(what, Show::Volume { asked: true, .. });
    // A test copy runs on a desktop of its own, where Windows' answer means nothing. There only what the test pretends counts.
    if !moves && !asked && (!base::lab::lab().on() || quiet::pretended().is_some()) {
        let seen = quiet::look(middle(icon));
        if quiet::quiet(&seen, &what, false) {
            return base::say!("cards", "kept quiet: {seen:?}");
        }
    }
    show_asked(hub, what, icon);
}
/// The person asked for it with a key or a button: shown at any time, also over a game.
pub fn show_asked(hub: Rc<dyn Hub>, what: Show, icon: Option<RECT>) {
    let spot = spot(&hub.settings(), icon);
    match &what {
        Show::Case(a) => card(hub, About::Case(*a), spot),
        Show::AskConnect(a) => card(hub, About::Out(*a), spot),
        Show::NewPair(m) => card(hub, About::New(m.clone()), spot),
        _ => note(hub, what, spot),
    }
}

fn middle(icon: Option<RECT>) -> Option<POINT> {
    icon.map(|r| POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 })
}
fn spot(s: &Settings, icon: Option<RECT>) -> Spot {
    let (x, y) = match s.pods.card_place {
        Place::Tray => return Spot::Tray(icon),
        Place::TopLeft => (-1, -1),
        Place::Top => (0, -1),
        Place::TopRight => (1, -1),
        Place::BottomLeft => (-1, 1),
        Place::Bottom => (0, 1),
        Place::BottomRight => (1, 1),
        Place::Center => (0, 0),
    };
    Spot::Corner(x, y, middle(icon))
}

/// How much bigger or smaller the person wants card and notes. With 4/3 a dot is a whole number of pixels at every scale.
fn zoom(s: &Settings) -> f32 {
    match s.pods.card_size {
        Size::Small => 0.85,
        Size::Normal => 1.0,
        Size::Large => 4.0 / 3.0,
    }
}

// Texts that didn't fit, for the test that wants none.
#[cfg(test)]
thread_local!(static CUT: RefCell<Vec<String>> = const { RefCell::new(vec![]) });

/// Breaks a text evenly, so that no word stands alone in the last line. Remembers what it found.
#[derive(Default)]
struct Even(Vec<(String, (u32, u32, u32), f32)>);
impl Even {
    /// The narrowest width that doesn't need more lines than `w`.
    fn width(&mut self, ui: &Ui, t: &str, st: Style, w: f32) -> f32 {
        // A space that sticks out at the end of a line counts as "cut", too. Only a full last line is.
        let lines = |w: f32| {
            let m = ui.measure(t, st, w);
            (m.lines, m.cut && m.lines >= st.lines)
        };
        #[cfg(test)]
        if lines(w).1 {
            CUT.with_borrow_mut(|c| c.push(t.into()));
        }
        let key = (w.to_bits(), st.size.to_bits(), ui.s.to_bits());
        if let Some(i) = self.0.iter().find(|i| i.0 == t && i.1 == key) {
            return i.2;
        }
        let all = lines(w);
        let mut best = w;
        if (2..=4).contains(&all.0) && !all.1 {
            // Never so narrow that a word would be torn apart.
            let word = t.split_whitespace().map(|x| ui.wide(x, st)).fold(0.0, f32::max) + 2.0;
            let mut low = word.max(w * 0.5).min(w);
            for _ in 0..5 {
                let mid = (low + best) / 2.0;
                if lines(mid) == all { best = mid } else { low = mid }
            }
            best = best.ceil().min(w);
        }
        if self.0.len() > 12 {
            self.0.clear();
        }
        self.0.push((t.into(), key, best));
        best
    }
}

/// The card that is open.
fn open_card() -> Option<Open> {
    window::find("card")?;
    DESK.with_borrow(|d| d.card.clone())
}

fn card(hub: Rc<dyn Hub>, about: About, spot: Spot) {
    if let Some(open) = open_card() {
        if open.about == about {
            return;
        }
        if about.address().is_some() && open.about.address() == about.address() {
            // The same pair: first the case was opened, then they were taken out. The open card tells that, too.
            open.mail.borrow_mut().about = Some(about.clone());
            DESK.with_borrow_mut(|d| {
                if let Some(c) = &mut d.card {
                    c.about = about;
                }
            });
            return window::redraw_all();
        }
        // Another pair: that card goes, this one comes.
        window::find("card").into_iter().for_each(|w| w.close());
    }
    let mail = Rc::<RefCell<Mail>>::default();
    let notes = DESK.with_borrow_mut(|d| {
        d.card = Some(Open { about: about.clone(), mail: mail.clone(), hub: hub.clone(), spot });
        d.notes.clone()
    });
    // The card says all that a small note could say. Notes wait until it's gone.
    notes.borrow_mut().pause(kit::clock());
    window::find("note").into_iter().for_each(|w| w.close());
    let view = Big::new(hub, about, mail).when_gone(|| kit::post(card_gone));
    Window::open(Shape::Note, spot, Box::new(view));
}
/// The notes that had to wait for the card come now.
fn card_gone() {
    if window::find("card").is_some() {
        // Another one has taken its place.
        return;
    }
    let Some((card, notes)) = DESK.with_borrow_mut(|d| d.card.take().map(|c| (c, d.notes.clone()))) else { return };
    let next = {
        let mut q = notes.borrow_mut();
        q.held = false;
        q.next(kit::clock())
    };
    if next {
        open_note(card.hub, notes, card.spot);
    }
}

fn note(hub: Rc<dyn Hub>, what: Show, spot: Spot) {
    if let Some(open) = open_card() {
        // The card is open and shows this itself.
        let mine = open.about.address();
        match &what {
            Show::ConnectFailed(a, why) if Some(*a) == mine => {
                open.mail.borrow_mut().failed = Some(why.clone());
                return window::redraw_all();
            }
            Show::Connected(a) | Show::Disconnected(a) | Show::Moved(a) | Show::BatteryFull(a) if Some(*a) == mine => return,
            Show::BatteryLow { address, .. } if Some(*address) == mine => return,
            _ => {}
        }
    }
    let notes = DESK.with_borrow(|d| d.notes.clone());
    if window::find("note").is_none() {
        // Its window was closed from outside.
        notes.borrow_mut().now = None;
    }
    let letters = words::note(&what, &*hub).letters();
    let took = notes.borrow_mut().offer(what, letters, kit::clock());
    if matches!(took, Took::Shown | Took::Updated) {
        open_note(hub, notes, spot);
    }
}
/// Opens the window for the notes, or lets the open one draw the new note.
fn open_note(hub: Rc<dyn Hub>, notes: Rc<RefCell<Queue>>, spot: Spot) {
    match window::find("note") {
        Some(w) => w.redraw(),
        None => {
            Window::open(Shape::Note, spot, Box::new(Note::new(hub, notes)));
        }
    }
}
