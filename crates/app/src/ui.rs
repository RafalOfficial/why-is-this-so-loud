//! The window thread: the icon by the clock, shortcuts and all windows live here and nowhere else.
use crate::{
    act::Do,
    brain::{From, In},
    core::{Core, Desk},
    keys::Keys,
    menu, os,
    power::{self, News},
    steps::step,
    tray::{Did, Tray},
};
use base::{Cmd, Settings, hub::Show, loud::LoudCmd, say, settings::Theme};
use face::{Face, cards::quiet};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::*},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::WindowsAndMessaging::{EndMenu, KillTimer, SetTimer},
};

pub struct Ui {
    pub core: Arc<Core>,
    pub face: Face,
    pub tray: Tray,
    pub window: HWND,
    keys: Keys,
    /// The shortcuts as they were last given to Windows.
    known: RefCell<Option<base::settings::Keys>>,
    menu_open: Cell<bool>,
    icon_at: Cell<Option<Instant>>,
    pet_there: Cell<bool>,
    /// Night, and holding still, as the windows were told last.
    styled: Cell<Option<(bool, bool)>>,
}

thread_local!(static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) });

fn with(f: impl FnOnce(&Ui)) {
    // The borrow ends before `f` runs: it may open a menu, and then more of these come in.
    let u = UI.with(|u| u.borrow().clone());
    if let Some(u) = u {
        f(&u)
    }
}
/// Runs `f` on the window thread. From any thread, returns at once.
pub fn post(f: impl FnOnce(&Ui) + Send + 'static) {
    kit::post(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| with(f))).is_err() {
            say!("app", "a mistake on the window thread");
        }
    });
}
/// Like [`post`], but waits for the answer. Never call it on the window thread.
pub fn get<T: Send + 'static>(most: Duration, f: impl FnOnce(&Ui) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    post(move |u| {
        let _ = tx.send(f(u));
    });
    rx.recv_timeout(most).ok()
}
pub fn quit() {
    LEAVING.store(true, Release);
    // An open menu would swallow the end, and we would simply go on. So it goes first.
    kit::post(|| unsafe {
        let _ = EndMenu();
    });
    kit::quit();
}
static LEAVING: AtomicBool = AtomicBool::new(false);
/// We are on our way out.
pub fn leaving() -> bool {
    LEAVING.load(Acquire)
}

const KEYS: usize = 2;
const LATE_ICON: usize = 3;
const PET: usize = 4;
const UPDATE: usize = 5;
const REFUSED_KEYS: usize = 6;
/// Why a shortcut was refused stays on the page for so long.
const REFUSED: Duration = Duration::from_secs(20);

pub struct LastWord(Rc<Ui>, Option<RECT>);
impl LastWord {
    /// Shows a note where the icon was, and comes back when it's gone, or when somebody needs our file.
    pub fn say(self, text: String, hurry: impl Fn() -> bool + 'static) {
        type Over = Box<dyn Fn() -> bool>;
        thread_local!(static OVER: RefCell<Option<Over>> = const { RefCell::new(None) });
        unsafe extern "system" fn look(_: HWND, _: u32, _: usize, _: u32) {
            // It leaves by itself or by a click.
            if OVER.with_borrow(|o| o.as_ref().is_none_or(|o| o())) || !kit::window::names().iter().any(|w| *w == "note") {
                quit();
            }
        }
        // Nothing may keep us for longer than that.
        let began = Instant::now();
        OVER.set(Some(Box::new(move || hurry() || began.elapsed() > Duration::from_secs(12))));
        self.0.face.show_asked(Show::Say(text), self.1);
        let t = unsafe { SetTimer(None, 0, 250, Some(look)) };
        kit::run();
        unsafe {
            let _ = KillTimer(None, t);
        }
    }
}

impl Ui {
    /// Makes the hidden window and the icon first, then what the windows need.
    pub fn start(core: Arc<Core>) -> windows::core::Result<()> {
        let window = step("the hidden window", || power::window(&crate::leave::window_name(), |n| with(|u| u.news(n))))?;
        step("dark menus", menu::follow_dark);
        let tray = Tray::new(window);
        let looks = step("what the icon says", || core.icon());
        step("the icon by the clock", || tray.show(looks));
        core.mark(if tray.there() { "icon" } else { "no taskbar" });
        let face = step("the windows", || Face::new(Rc::new(Desk(core.clone()))));
        let u = Rc::new(Ui { core: core.clone(), face, tray, window, keys: Keys::new(window), known: RefCell::default(), menu_open: Cell::new(false), icon_at: Cell::new(None), pet_there: Cell::new(false), styled: Cell::new(None) });
        UI.with(|x| *x.borrow_mut() = Some(u.clone()));
        step("settings and shortcuts", || u.settings(&core.store.get()));
        core.mark("windows");
        Ok(())
    }
    /// Takes everything down again. The icon goes at once, so that the person sees that it worked. What comes back can still say one
    /// last word.
    pub fn end() -> Option<LastWord> {
        let u = UI.with(|u| u.borrow_mut().take())?;
        let at = u.tray.place();
        u.tray.remove();
        u.face.close_all();
        power::close(u.window);
        Some(LastWord(u, at))
    }

    pub fn changed(&self) {
        self.face.changed();
        // The tooltip follows a slider that's being dragged, but not a hundred times a second.
        match self.icon_at.get() {
            Some(t) if t.elapsed() < Duration::from_millis(200) => power::timer(self.window, LATE_ICON, 220),
            _ => self.icon(),
        }
    }
    fn icon(&self) {
        self.icon_at.set(Some(Instant::now()));
        self.tray.show(self.core.icon());
        // Only the first time: later it's asked when something may have moved.
        if self.core.corner.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            self.corner();
        }
    }
    /// Day or night, and whether anything may move, for all windows.
    fn style(&self) {
        let look = self.core.store.get().look.clone();
        let night = match look.theme {
            Theme::Windows => os::dark_apps(),
            Theme::Night => true,
            Theme::Day => false,
        };
        let still = !look.move_anyway.unwrap_or_else(os::movement);
        if self.styled.replace(Some((night, still))) != Some((night, still)) {
            kit::window::style(if night { &kit::NIGHT } else { &kit::DAY }, still);
        }
    }
    /// The next look for an update by itself. One timer a week, and none at all when the person doesn't want it.
    pub fn plan_update(&self) {
        if self.core.store.get().app.updates {
            let now = crate::state::seconds(std::time::SystemTime::now());
            power::timer(self.window, UPDATE, (crate::update::wait(self.core.state().looked, now) * 1000).min(i32::MAX as u64) as u32);
        } else {
            power::no_timer(self.window, UPDATE);
        }
    }
    /// The fox on the taskbar needs a look once a second, but only while he is wanted.
    fn pet(&self) {
        let look = self.core.store.get().look.clone();
        let wanted = look.floating_fox || look.taskbar_battery;
        if wanted != self.pet_there.replace(wanted) {
            if wanted { power::timer(self.window, PET, 1000) } else { power::no_timer(self.window, PET) }
            self.face.pet(self.free());
        } else if wanted {
            self.face.pet(self.free());
        }
    }
    fn free(&self) -> bool {
        !quiet::look(*self.core.corner.lock().unwrap_or_else(|e| e.into_inner())).full()
    }
    pub fn settings(&self, s: &Settings) {
        self.style();
        self.pet();
        self.plan_update();
        if self.known.borrow().as_ref() == Some(&s.keys) {
            return;
        }
        *self.known.borrow_mut() = Some(s.keys.clone());
        self.core.keys_checked(self.keys.set(&s.keys));
    }
    /// With another keyboard layout Ctrl+Alt+E may write a letter by now.
    fn layouts(&self) {
        if let Some(bad) = self.keys.again() {
            self.core.keys_checked(bad);
        }
    }
    /// A refused shortcut stays on the page for a while. As long as there is one, somebody looks once a second.
    pub fn watch_keys(&self) {
        #[cfg(feature = "lab")]
        let most = if std::env::args().any(|a| a == "--impatient") { REFUSED / 10 } else { REFUSED };
        #[cfg(not(feature = "lab"))]
        let most = REFUSED;
        if self.core.forget_keys(self.face.open().iter().any(|w| w == "settings"), most) {
            power::no_timer(self.window, REFUSED_KEYS);
        } else {
            power::timer(self.window, REFUSED_KEYS, 1000);
        }
    }
    pub fn hold_keys(&self, on: bool) {
        let bad = self.keys.hold(on);
        if on {
            // Whoever forgets to let go of them would switch all shortcuts off for good.
            power::timer(self.window, KEYS, 60_000);
        } else {
            power::no_timer(self.window, KEYS);
            self.core.keys_checked(bad);
        }
    }

    /// Notes appear at the icon. Whether they may depends on what is on that screen.
    fn corner(&self) {
        let at = self.tray.place().map(|r| POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
        *self.core.corner.lock().unwrap_or_else(|e| e.into_inner()) = at;
    }
    pub fn show(&self, s: Show, asked: bool) {
        // The open panel shows these by itself, and a note next to it would only say it twice.
        let twice = matches!(s, Show::Connected(_) | Show::Disconnected(_) | Show::OutputChanged { .. } | Show::Volume { .. });
        if twice && self.face.open().iter().any(|w| w == "panel") {
            return;
        }
        let at = self.tray.place();
        if asked { self.face.show_asked(s, at) } else { self.face.show(s, at) }
    }
    pub fn panel(&self) {
        if self.core.store.get().set_up {
            self.face.panel(self.tray.place());
        } else {
            self.face.first_run();
        }
    }
    fn menu(&self, at: POINT) {
        if self.menu_open.replace(true) {
            return;
        }
        let list = menu::menu(&self.core.world(), &self.core.app());
        let picked = menu::pop(self.window, &list, at);
        self.menu_open.set(false);
        if leaving() {
            return kit::quit();
        }
        if let Some(c) = picked {
            self.core.ask(c, From::Menu);
        }
    }
    /// What the person does on the icon.
    pub fn did(&self, d: Did) {
        match d {
            Did::Open => self.panel(),
            Did::Menu(at) => self.menu(at),
            Did::Wheel(n) => self.core.ask(Cmd::Loud(LoudCmd::Step(n)), From::Icon),
            Did::Mute => {
                let muted = self.core.loud_view().output.as_ref().is_some_and(|o| o.muted);
                self.core.ask(Cmd::Loud(LoudCmd::MuteOutput(!muted)), From::Icon);
            }
        }
    }

    pub fn news(&self, n: News) {
        let core = &self.core;
        match n {
            News::Icon { what, at } => {
                let wheel = core.store.get().look.icon_wheel;
                if let Some(d) = self.tray.message(what, at, wheel) {
                    self.did(d);
                }
            }
            News::Mouse(l) => {
                let wheel = core.store.get().look.icon_wheel;
                if let Some(d) = self.tray.mouse(l, wheel) {
                    self.did(d);
                }
            }
            News::Key(id) => {
                self.layouts();
                if let Some(name) = self.keys.name(id) {
                    self.pressed(name);
                }
            }
            News::Timer(KEYS) => self.hold_keys(false),
            News::Timer(REFUSED_KEYS) => self.watch_keys(),
            News::Timer(PET) => self.pet(),
            News::Timer(UPDATE) => {
                power::no_timer(self.window, UPDATE);
                crate::update::look(core, false);
            }
            News::Timer(LATE_ICON) => {
                power::no_timer(self.window, LATE_ICON);
                self.icon();
            }
            News::Timer(id) => {
                self.tray.timer(id);
            }
            News::Taskbar => {
                say!("app", "the taskbar is new");
                self.tray.again();
                // It may be on another screen now, with another scale.
                self.tray.show(core.icon());
                self.corner();
            }
            News::Looks => {
                self.layouts();
                self.style();
                self.tray.show(core.icon());
                self.corner();
                self.face.changed();
            }
            News::Sleep => {
                say!("app", "the PC goes to sleep");
                core.think(In::Sleep);
            }
            News::Wake => {
                say!("app", "the PC woke up");
                self.wake();
                core.think(In::Wake);
                self.tray.again();
            }
            News::Lock => core.think(In::Locked(true)),
            News::Unlock => {
                self.wake();
                self.front();
                core.think(In::Locked(false));
            }
            News::Front => self.front(),
            News::End => {
                say!("app", "Windows ends the session");
                core.session_over.store(true, std::sync::atomic::Ordering::Release);
                core.stop(true);
                // Nothing of us works any more now, so it's over for real. If somebody says "Cancel", the keeper brings us back.
                quit();
            }
            News::Close => quit(),
        }
    }
    /// This person is in front of the PC again. Somebody else may have changed the volume meanwhile, so the volume part looks at it now.
    fn front(&self) {
        self.core.part(Cmd::Loud(LoudCmd::Settings(self.core.store.get())));
    }
    fn wake(&self) {
        // Its timer didn't run while the PC slept.
        self.plan_update();
        self.core.part(Cmd::Sound(base::sound::SoundCmd::WakeUp));
        self.core.part(Cmd::Pods(base::pods::PodsCmd::WakeUp));
    }

    /// A shortcut, by the name of its field in the settings.
    pub fn pressed(&self, name: &str) {
        let (core, w) = (&self.core, self.core.world());
        match name {
            "panel" => self.panel(),
            _ => {
                for d in crate::act::shortcut(name, &w, core.state().pair) {
                    match d {
                        Do::Cmd(c) => core.ask(c, From::Key),
                        Do::Show(s) => core.think(In::Show(s)),
                    }
                }
            }
        }
    }
}
