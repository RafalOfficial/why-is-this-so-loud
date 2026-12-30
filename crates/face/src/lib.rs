//! Everything a person sees: the panel with the fox, cards and notes, settings, the first run and the icon by the clock.
//! It only knows a [`base::Hub`] and never touches sound or Bluetooth.
//!
//! `cargo run -p face --example shots -- FOLDER` draws all of it into pictures, with a made-up app behind it.
use base::{Hub, hub::*};
use kit::window::{self, Spot, Window};
use std::{cell::Cell, rc::Rc};
use windows::Win32::Foundation::RECT;

pub mod art;
pub mod balloon;
pub mod cards;
pub mod carpet;
pub mod first_run;
pub mod flight;
pub mod fox;
pub mod icon;
pub mod land;
pub mod life;
pub mod panel;
pub mod pets;
pub mod pet;
pub mod play;
pub mod roam;
pub mod scene;
pub mod settings;

pub use icon::Icon;

// Where the icon by the clock was when the panel opened over it.
thread_local!(static ICON: Cell<Option<RECT>> = const { Cell::new(None) });
pub(crate) fn icon_place() -> Option<RECT> {
    ICON.get()
}

/// All windows. Make it on the thread that calls `kit::run`, and use it only there.
pub struct Face {
    hub: Rc<dyn Hub>,
}

impl Face {
    pub fn new(hub: Rc<dyn Hub>) -> Face {
        let f = Face { hub };
        f.who();
        f
    }
    /// Everything that is drawn from now on shows the one that looks after the ears.
    fn who(&self) {
        let s = self.hub.settings();
        pets::choose(if s.look.pigeon { pets::Who::Pigeon } else { pets::Who::Fox }, s.look.pigeon_glasses);
    }
    /// Opens the panel, or closes it. `icon` is where the icon by the clock is, in screen pixels.
    pub fn panel(&self, icon: Option<RECT>) {
        if let Some(w) = window::find("panel") {
            w.close();
            pet::again(self.hub.clone());
        } else if window::left("panel") > 0.3 {
            ICON.set(icon);
            let mut p = panel::Panel::new(self.hub.clone());
            p.flight = flight::Flight::opened();
            if pet::roams() {
                p.enter();
            }
            Window::open(kit::Shape::Panel, Spot::Tray(icon), Box::new(p));
            // Whoever stands on the screen goes home into it.
            pet::again(self.hub.clone());
        }
    }
    pub fn settings(&self, page: Page) {
        settings::open(self.hub.clone(), page);
    }
    pub fn first_run(&self) {
        first_run::open(self.hub.clone());
    }
    /// Shows something for a moment without being asked. It keeps quiet by itself while a game or film fills the screen.
    pub fn show(&self, what: Show, icon: Option<RECT>) {
        cards::show(self.hub.clone(), what, icon);
    }
    /// The same for something the person asked for a moment ago, with a key or a click: it's shown over a game, too.
    pub fn show_asked(&self, what: Show, icon: Option<RECT>) {
        cards::show_asked(self.hub.clone(), what, icon);
    }
    /// A view or a setting changed: draw again what is open.
    pub fn changed(&self) {
        self.who();
        window::redraw_all();
    }
    /// The fox on the taskbar comes and goes as the settings say. `free` = no game or film fills the screen. Call it when the
    /// settings change and about once a second while he is wanted.
    pub fn pet(&self, free: bool) {
        pet::follow(self.hub.clone(), free);
    }
    pub fn close_all(&self) {
        pet::stop();
        window::names().into_iter().filter_map(window::find).for_each(|w| w.close());
    }
    /// The icon by the clock, `size` pixels wide and high, as premultiplied BGRA.
    pub fn icon(size: u32, what: Icon) -> Vec<u32> {
        icon::draw(size, what)
    }

    // For the test door. Windows are called "panel", "settings", "card", "note" and "first-run".
    /// Which windows are open.
    pub fn open(&self) -> Vec<String> {
        window::names().into_iter().map(String::from).collect()
    }
    /// What a screen reader sees in this window, as JSON.
    pub fn tree(&self, w: &str) -> Option<String> {
        window::find(w).map(|w| w.tree())
    }
    /// Clicks the widget with this id, as if with the mouse.
    pub fn click(&self, w: &str, id: &str) -> bool {
        window::find(w).is_some_and(|w| w.click(id))
    }
    /// Presses a key in this window, for example `Tab`, `Enter`, `Up`, or types a text with `text:hello`.
    pub fn key(&self, w: &str, key: &str) -> bool {
        window::find(w).is_some_and(|w| w.press(key))
    }
    /// Writes a picture of the window as a PNG file.
    pub fn shot(&self, w: &str, to: &std::path::Path) -> bool {
        window::find(w).is_some_and(|w| w.shot_to(to))
    }
}
