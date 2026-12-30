//! A made-up app and a made-up clock, for the tests and for `examples/cards.rs`.
use base::{Cmd, Hub, Settings, demo::*, hub::*, loud::*, media::*, pods::*, sound::*};
use kit::{image::Image, ui::*, *};
use std::{cell::RefCell, rc::Rc, sync::Arc, time::SystemTime};

/// The made-up app, with views that can be changed.
pub struct World {
    pub made: Made,
    pub pods: RefCell<PodsView>,
    pub sound: RefCell<SoundView>,
    pub sent: RefCell<Vec<Cmd>>,
    /// When somebody looked at the views: a card does it once for every picture.
    pub looked: RefCell<Vec<f64>>,
}
#[allow(dead_code)]
impl World {
    /// Connected and in the ears, or: the case was just opened next to the PC.
    pub fn new(connected: bool) -> Rc<World> {
        let w = World { made: Made::default(), pods: RefCell::new(pods()), sound: RefCell::new(sound(connected)), sent: RefCell::default(), looked: RefCell::default() };
        if !connected {
            w.pair(|p| {
                (p.in_case, p.lid_open, p.doing) = (true, Some(true), Doing::Free);
                p.ears = Ears { left: Some(false), right: Some(false) };
            });
        }
        Rc::new(w)
    }
    pub fn with(self: Rc<World>, f: impl Fn(&World)) -> Rc<World> {
        f(&self);
        self
    }
    pub fn pair(&self, f: impl Fn(&mut PairView)) {
        f(&mut self.pods.borrow_mut().pairs[0]);
    }
    pub fn heard(&self, f: impl Fn(&mut SoundView)) {
        f(&mut self.sound.borrow_mut());
    }
    /// The connection that was asked for has ended.
    pub fn connected(&self, ok: bool) {
        self.heard(|s| {
            s.busy = None;
            (s.headsets[0].connected, s.headsets[0].ready) = (ok, ok);
        });
    }
    /// What was sent since the last time, as text.
    pub fn sent(&self) -> Vec<String> {
        self.sent.borrow_mut().drain(..).map(|c| format!("{c:?}")).collect()
    }
}
impl Hub for World {
    fn loud(&self) -> Arc<LoudView> {
        self.made.loud()
    }
    fn pods(&self) -> Arc<PodsView> {
        self.looked.borrow_mut().push(kit::clock());
        Arc::new(self.pods.borrow().clone())
    }
    fn sound(&self) -> Arc<SoundView> {
        Arc::new(self.sound.borrow().clone())
    }
    fn media(&self) -> Arc<MediaView> {
        self.made.media()
    }
    fn app(&self) -> Arc<AppView> {
        self.made.app()
    }
    fn settings(&self) -> Arc<Settings> {
        self.made.settings()
    }
    fn change(&self, f: &mut dyn FnMut(&mut Settings)) {
        self.made.change(f)
    }
    fn send(&self, cmd: Cmd) {
        if let Cmd::Sound(SoundCmd::Connect(address)) = cmd {
            self.sound.borrow_mut().busy = Some(Busy::Connecting { address, since: SystemTime::now() });
        }
        self.sent.borrow_mut().push(cmd);
    }
}

struct NoClip;
impl Clipboard for NoClip {
    fn get(&self) -> Option<String> {
        None
    }
    fn set(&self, _: &str) {}
}

/// Draws one picture after the other with a made-up clock, as a window would.
pub struct Film<'a> {
    pub mem: Memory,
    pub now: f64,
    pub size: (f32, f32),
    pub view: &'a mut dyn View,
    pub look: &'static Look,
    pub scale: f32,
    pub still: bool,
    /// The view wants to go.
    pub closed: bool,
    /// Seconds until it wants to be drawn again.
    pub again: Option<f32>,
}
#[allow(dead_code)]
impl<'a> Film<'a> {
    pub fn new(view: &'a mut dyn View, look: &'static Look, scale: f32) -> Film<'a> {
        Film { mem: Memory::default(), now: 0.0, size: (316.0, 200.0), scale: scale * view.zoom(), view, look, still: false, closed: false, again: None }
    }
    pub fn next(&mut self, dt: f64, mut input: Input) -> Image {
        self.now += dt;
        let mut dt = dt as f32;
        loop {
            let (w, h) = ((self.size.0 * self.scale).round() as i32, (self.size.1 * self.scale).round() as i32);
            let mut px = vec![0u32; (w * h) as usize];
            let mut ui = Ui::new(Canvas::new(w, h, &mut px), self.look, self.scale, self.now, std::mem::take(&mut dt), self.still, &mut self.mem, std::mem::take(&mut input), &NoClip);
            self.view.draw(&mut ui);
            ui.end();
            let (redo, want) = (ui.redo, ui.want);
            self.closed |= ui.close;
            self.again = ui.again;
            drop(ui);
            let grown = want.filter(|z| (z.0 - self.size.0).abs() > 0.3 || (z.1 - self.size.1).abs() > 0.3);
            if let Some(z) = grown {
                self.size = z;
            } else if !redo {
                return Image { w, h, px };
            }
        }
    }
    /// So many pictures at 60 a second, and one of `every` is kept.
    pub fn run(&mut self, n: usize, every: usize) -> Vec<Image> {
        (0..n).map(|_| self.next(1.0 / 60.0, Input::None)).step_by(every).collect()
    }
    /// Lets time pass, with a picture whenever the view asked for one, and says how many that were.
    pub fn wait(&mut self, secs: f64) -> usize {
        // What changed before is seen at once: the app redraws whenever a view changes.
        self.next(0.0, Input::None);
        let (end, mut n) = (self.now + secs, 1);
        while self.now < end && !self.closed {
            let dt = self.again.map_or(end - self.now, |a| (a as f64).max(1.0 / 60.0)).min(end - self.now);
            self.next(dt, Input::None);
            n += 1;
        }
        n
    }
    /// The widget with this id, as screen readers see it.
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.mem.nodes.iter().find(|n| n.id == id)
    }
    /// Clicks with the mouse, as a person would. `false` = there is nothing to click.
    pub fn click(&mut self, id: &str) -> bool {
        let Some(n) = self.node(id).filter(|n| n.focusable) else { return false };
        self.mem.pointer = Some(n.rect.center());
        self.next(0.02, Input::None);
        self.next(0.02, Input::Down);
        self.next(0.06, Input::Up);
        self.mem.pointer = None;
        self.next(0.02, Input::None);
        true
    }
}
