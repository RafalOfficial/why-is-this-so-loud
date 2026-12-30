//! A made-up app whose views can be bent for a picture or a test. On top of `base::demo::Made`.
use base::{
    Cmd, Hub, Settings,
    demo::Made,
    hub::AppView,
    loud::LoudView,
    media::{MediaCmd, MediaView},
    pods::PodsView,
    sound::SoundView,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

type Bend<T> = RefCell<Option<Box<dyn Fn(&mut T)>>>;

#[derive(Default)]
pub struct Stage {
    pub made: Made,
    pub loud: Bend<LoudView>,
    pub pods: Bend<PodsView>,
    pub sound: Bend<SoundView>,
    pub media: Bend<MediaView>,
    pub app: Bend<AppView>,
    pub clip: Cell<Option<base::media::Clip>>,
}
fn bent<T: Clone>(v: Arc<T>, b: &Bend<T>) -> Arc<T> {
    match &*b.borrow() {
        Some(f) => {
            let mut v = (*v).clone();
            f(&mut v);
            Arc::new(v)
        }
        None => v,
    }
}
impl Stage {
    pub fn new() -> Rc<Stage> {
        // Whoever asks for a file of the app gets one from here, never from the real folder. The first one who sets it wins.
        base::lab::set(base::lab::Lab { dir: Some(std::env::temp_dir().join("wl-face-tests")), ..Default::default() });
        let s = Stage::default();
        s.made.still.set(Some(1.3));
        Rc::new(s)
    }
    /// What was sent, newest last, as text.
    #[allow(dead_code)]
    pub fn sent(&self) -> Vec<String> {
        self.made.sent.borrow().iter().map(|c| format!("{c:?}")).collect()
    }
}
impl Hub for Stage {
    fn loud(&self) -> Arc<LoudView> {
        bent(self.made.loud(), &self.loud)
    }
    fn pods(&self) -> Arc<PodsView> {
        bent(self.made.pods(), &self.pods)
    }
    fn sound(&self) -> Arc<SoundView> {
        bent(self.made.sound(), &self.sound)
    }
    fn media(&self) -> Arc<MediaView> {
        let mut v = (*bent(self.made.media(), &self.media)).clone();
        v.clip = self.clip.get().or(v.clip);
        Arc::new(v)
    }
    fn app(&self) -> Arc<AppView> {
        bent(self.made.app(), &self.app)
    }
    fn settings(&self) -> Arc<Settings> {
        self.made.settings()
    }
    fn change(&self, f: &mut dyn FnMut(&mut Settings)) {
        self.made.change(f);
    }
    fn send(&self, cmd: Cmd) {
        if let Cmd::Media(MediaCmd::Clip(c)) = &cmd {
            self.clip.set(*c);
        }
        self.made.send(cmd);
    }
}

/// Uses a view like a person does, without a window: moves the mouse, clicks, presses keys, and lets time pass.
pub struct Robot<'a> {
    pub view: &'a mut dyn kit::View,
    pub mem: kit::ui::Memory,
    pub now: f64,
    pub size: (f32, f32),
    pub scale: f32,
    pub look: &'static kit::Look,
    pub still: bool,
    pub closed: bool,
    pub raw: bool,
    /// Seconds until the view wants its next picture. 0 = with the next one of the screen.
    pub again: Option<f32>,
    pub picture: kit::image::Image,
}
struct NoClipboard;
impl kit::ui::Clipboard for NoClipboard {
    fn get(&self) -> Option<String> {
        None
    }
    fn set(&self, _: &str) {}
}
#[allow(dead_code)]
impl<'a> Robot<'a> {
    pub fn new(view: &'a mut dyn kit::View, w: f32, h: f32) -> Robot<'a> {
        let mut r = Robot { view, mem: Default::default(), now: 10.0, size: (w, h), scale: 1.0, look: &kit::DAY, still: true, closed: false, raw: false, again: None, picture: Default::default() };
        r.step(0.0, kit::Input::None);
        r
    }
    /// One picture, `dt` seconds after the last one.
    pub fn step(&mut self, dt: f32, input: kit::Input) {
        use kit::*;
        self.now += dt as f64;
        let mut input = input;
        for round in 0..6 {
            let (w, h) = ((self.size.0 * self.scale).round() as i32, (self.size.1 * self.scale).round() as i32);
            self.picture = image::Image { w, h, px: vec![0; (w * h) as usize] };
            let mut ui = Ui::new(Canvas::new(w, h, &mut self.picture.px), self.look, self.scale, self.now, if round == 0 { dt } else { 0.0 }, self.still, &mut self.mem, std::mem::take(&mut input), &NoClipboard);
            self.view.draw(&mut ui);
            ui.end();
            self.closed |= ui.close;
            (self.raw, self.again) = (ui.raw, ui.again);
            if !ui.redo {
                break;
            }
        }
    }
    pub fn wait(&mut self, secs: f32) {
        let n = (secs * 30.0).ceil() as i32;
        for _ in 0..n {
            self.step(1.0 / 30.0, kit::Input::None);
        }
    }
    pub fn node(&self, id: &str) -> Option<&kit::Node> {
        self.mem.nodes.iter().find(|n| n.id == id)
    }
    /// Scrolls to a widget and clicks it, only if it can be seen and nothing lies over it.
    pub fn click(&mut self, id: &str) -> bool {
        if !self.show(id) {
            return false;
        }
        let Some(n) = self.mem.nodes.iter().rev().find(|n| n.id == id && n.focusable && n.seen.w > 0.0 && n.seen.h > 0.0) else { return false };
        let p = n.seen.center();
        if self.mem.nodes.iter().rev().find(|n| n.focusable && n.seen.has(p.0, p.1)).map(|n| n.id.as_str()) != Some(id) {
            return false;
        }
        self.mem.pointer = Some(p);
        for i in [kit::Input::None, kit::Input::Down, kit::Input::Up, kit::Input::None] {
            self.step(0.02, i);
        }
        self.mem.pointer = None;
        self.step(0.02, kit::Input::None);
        true
    }
    /// Scrolls until a widget can be seen.
    pub fn show(&mut self, id: &str) -> bool {
        if self.node(id).is_none() {
            return false;
        }
        self.step(0.02, kit::Input::Focus(id.into()));
        for _ in 0..40 {
            self.step(0.05, kit::Input::None);
        }
        true
    }
    pub fn key(&mut self, k: kit::Key) {
        self.step(0.02, kit::Input::Key(k));
        self.step(0.02, kit::Input::None);
    }
    /// Sets a slider, as a screen reader does.
    pub fn slide(&mut self, id: &str, v: f32) {
        self.step(0.02, kit::Input::Wish(id.into(), v));
        self.step(0.02, kit::Input::None);
    }
}
