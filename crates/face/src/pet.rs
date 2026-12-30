//! The fox on the taskbar. He sleeps when nothing plays, nods to music, and stomps when something blasts.
//! A click opens the panel, stroking makes him happy, and he can be carried to another place.
use crate::{
    cards::quiet,
    pets,
    play::Eyes,
    roam::{self, Roam},
    scene::Scene,
};
use base::{Hub, hub::*, pods::Battery, t};
use kit::{window::Spot, *};
use std::{cell::Cell, rc::Rc};
use windows::Win32::Foundation::POINT;

/// Size of his window in fine dots: room for a hop, the bubble and the dust.
pub const WIDE: i32 = 100;
pub const HIGH: i32 = 76;

pub struct Pet {
    hub: Rc<dyn Hub>,
    scene: Scene,
    last: Option<f64>,
    /// Width of the screen he was placed on, and where on it.
    screen: (f32, f32),
    /// When he was clicked last: a double click is one click.
    tapped: f64,
    /// Where in his fur the mouse holds him, and whether he was carried or only clicked.
    held: Option<f32>,
    carried: bool,
    /// Path of the mouse over him without a button: back and forth is stroking.
    stroke: f32,
    mouse: Option<f32>,
    /// Seconds the mouse has been resting on him.
    rested: f32,
    wander: f64,
    eyes: Eyes,
}

impl Pet {
    pub fn new(hub: Rc<dyn Hub>) -> Pet {
        let mut scene = Scene::default();
        scene.alone = true;
        Pet { hub, scene, last: None, screen: (0.0, 0.0), tapped: -9.0, held: None, carried: false, stroke: 0.0, mouse: None, rested: 0.0, wander: 60.0, eyes: Eyes::default() }
    }
}

impl Pet {
    /// The panel opens, or closes when it's open.
    fn open(&mut self, now: f64) {
        if now - std::mem::replace(&mut self.tapped, now) > 0.5 {
            // The panel may open right over him, and the second half of a double click isn't meant for it.
            window::once();
            self.hub.send(Cmd::App(AppCmd::Panel));
        }
    }
}

/// The batteries of the pair that is connected, if the person wants to see them on the taskbar: left, right, or the only one.
fn battery(hub: &dyn Hub) -> Vec<Battery> {
    if hub.settings().look.taskbar_battery { battery_of(hub) } else { vec![] }
}
fn battery_of(hub: &dyn Hub) -> Vec<Battery> {
    let sound = hub.sound();
    let Some(h) = sound.headsets.iter().find(|h| h.connected) else { return vec![] };
    let pods = hub.pods();
    let heard: Vec<_> = pods.pairs.iter().filter(|p| p.address == h.address).flat_map(|b| b.left.iter().chain(&b.right).chain(&b.whole)).cloned().collect();
    if !heard.is_empty() {
        return heard;
    }
    // Other makers: Windows knows one number.
    h.battery.map(|percent| Battery { percent, charging: false, at: std::time::SystemTime::now(), exact: true }).into_iter().collect()
}

thread_local! {
    /// Nothing fills the screen, as far as we were told. `None` = everything is being closed.
    static FREE: Cell<Option<bool>> = const { Cell::new(None) };
    /// The window that is open is the one that goes anywhere.
    static ROAMS: Cell<bool> = const { Cell::new(false) };
}

/// Lets him out, or calls him back, as the settings say. `free` = nothing fills the screen.
/// The battery on the taskbar lives in the same window, also when he is at home.
pub fn follow(hub: Rc<dyn Hub>, free: bool) {
    FREE.set(Some(free));
    again(hub);
}
/// The same once more, because the panel opens or closes: while it's open, he is in there.
pub fn again(hub: Rc<dyn Hub>) {
    let Some(free) = FREE.get().filter(|_| !roam::carried()) else { return };
    if roams() && roam::lingers() && window::find("panel").is_some() {
        return;
    }
    let out = hub.settings().look.floating_fox;
    let roams = out && !roam::off();
    let want = if roams { window::find("panel").is_none() && uncovered(&*hub, free) } else { (out || !battery(&*hub).is_empty()) && free };
    let open = window::find("fox").filter(|w| {
        let right = want && ROAMS.get() == roams;
        if !right {
            w.close();
        }
        right
    });
    if want && open.is_none() {
        if roams { replace(Box::new(Roam::new(hub))) } else { window(Box::new(Pet::new(hub)), false) };
    }
}
/// He is somewhere on a screen right now.
pub fn roams() -> bool {
    ROAMS.get() && window::find("fox").is_some()
}
/// Everything closes, and he doesn't come back by himself.
pub fn stop() {
    FREE.set(None);
}
/// Opens the window that goes anywhere, instead of what is there.
pub fn replace(r: Box<Roam>) -> Option<Window> {
    window::find("fox").into_iter().for_each(|w| w.close());
    window(r, true)
}
fn window(v: Box<dyn View>, roams: bool) -> Option<Window> {
    ROAMS.set(roams);
    Window::open(if roams { Shape::Free } else { Shape::Pet }, Spot::Tray(None), v)
}
/// No game and no film fills the screen he is on. `free` = the main one, as the app sees it.
fn uncovered(hub: &dyn Hub, free: bool) -> bool {
    let all = window::screens();
    match roam::seat(&hub.settings().look, &all).map(|s| &all[s.screen]) {
        Some(s) if !s.main => !quiet::look(Some(POINT { x: (s.all.left + s.all.right) / 2, y: (s.all.top + s.all.bottom) / 2 })).covered,
        _ => free,
    }
}

impl View for Pet {
    fn name(&self) -> &'static str {
        "fox"
    }
    fn draw(&mut self, ui: &mut Ui) {
        let (v, s) = (self.hub.loud(), self.hub.settings());
        let (d, f) = (ui.d(), ui.fine());
        let (w, h) = (WIDE as f32 * f, HIGH as f32 * f);
        // The batteries stand next to him in numbers, or alone when he is at home.
        let (out, all) = (s.look.floating_fox, battery(&*self.hub));
        let st = Style::new(13.0).medium().one_line().digits();
        let (red, green) = if ui.look.night { (Rgb(0xB5301F), Rgb(0x1F7A4D)) } else { (Rgb(0xFF9C88), Rgb(0x8BDDB0)) };
        let words: Vec<(String, Rgb)> = all.iter().map(|b| (crate::panel::percent(b), if b.charging { green } else if b.percent <= 20 { red } else { ui.look.pan })).collect();
        let pill = if words.is_empty() { 0.0 } else { words.iter().map(|t| ui.wide(&t.0, st) + 9.0).sum::<f32>() + 11.0 };
        // Close to him: his ear reaches 22 dots to this side.
        let left = if out { w / 2.0 + 22.0 * f + 8.0 } else { 0.0 };
        let full = left + if pill > 0.0 { pill + 2.0 * d } else { 0.0 };
        ui.want = Some((full.max(w), h));
        let full = full.max(w);
        let dt = self.last.map_or(0.0, |l| (ui.now - l) as f32).clamp(0.0, 0.25);
        let first = self.last.is_none();
        self.last = Some(ui.now);
        // He is in the middle of his window, and the middle is where he stands.
        let range = (ui.screen - full).max(1.0);
        if (first || self.screen != (ui.screen, s.look.fox_stands)) && self.held.is_none() {
            // Another scale, another screen, or other settings: his place is a part of the width.
            (ui.stand, self.screen) = (s.look.fox_stands * range, (ui.screen, s.look.fox_stands));
        }
        let sound = self.hub.sound();
        let wears = crate::panel::wears(&self.hub.pods(), &sound);
        self.scene.step(&v, wears, WIDE, dt, ui.still);

        let low = self.scene.sleeps() || !out;
        let (bw, bh) = pets::size(pets::chosen().0);
        let (bw, bh) = (bw as f32 * f, bh as f32 * f * if low { 0.6 } else { 1.0 });
        let body = if out {
            Rect::new((w - bw) / 2.0, h - bh, bw, bh)
        } else {
            Rect::new(0.0, h - 26.0 - d, pill, 26.0)
        };
        // With his tail, which is on the left: whoever takes or strokes that has him, too.
        let sides = roam::reach(ui.s);
        let fur = if out { Rect::new(w / 2.0 - sides.0, h - bh, sides.0 + sides.1, bh) } else { body };
        let node = if out {
            let text = v.output.as_ref().map(|o| if o.muted { t!("Muted").into() } else { t!("max {} dB", o.number().round()) }).unwrap_or_default();
            Node::new(Role::Button, pets::name()).value(text)
        } else {
            Node::new(Role::Button, t!("Battery")).value(all.iter().map(crate::panel::percent).collect::<Vec<_>>().join(", "))
        };
        let t = ui.touch("fox", fur, node.hint(t!("Opens the panel.")));
        if let Some((x, _)) = t.drag {
            let grab = *self.held.get_or_insert(x);
            if (x - grab).abs() > 4.0 || self.carried {
                self.carried = true;
                ui.stand = (ui.stand + x - grab).clamp(0.0, range);
            }
        } else if self.held.take().is_some() {
            if std::mem::take(&mut self.carried) {
                let at = ui.stand / range;
                self.hub.change(&mut |s| s.look.fox_stands = at);
                self.scene.hop();
            } else if t.clicked {
                self.open(ui.now);
            }
        } else if t.clicked {
            self.open(ui.now);
        }
        if ui.input == Input::Menu {
            self.hub.send(Cmd::App(AppCmd::Settings(Page::Look)));
        }
        // Stroking: the mouse goes back and forth over him.
        match (ui.mem.pointer.filter(|p| fur.has(p.0, p.1) && !t.down), self.mouse) {
            (Some((x, _)), Some(old)) => {
                self.stroke += (x - old).abs();
                self.mouse = Some(x);
            }
            (p, _) => self.mouse = p.map(|p| p.0),
        }
        self.stroke = (self.stroke - 60.0 * dt).max(0.0);
        if self.stroke > 140.0 {
            self.stroke = 0.0;
            self.scene.pet();
        }
        // Now and then he stretches his legs, but only while there is sound and nobody asked for stillness.
        self.wander -= dt as f64;
        if self.wander < 0.0 {
            self.wander = 90.0 + (ui.now * 7.3) % 120.0;
            if !low && !ui.still && self.held.is_none() {
                self.scene.hop();
            }
        }
        self.scene.look = self.eyes.follow(ui.cursor.filter(|_| !ui.still), body, dt);
        let p = if out { self.scene.draw_alone(&v, WIDE, HIGH, ui.look.night) } else { Sprite::new(WIDE, HIGH) };
        ui.sprite_fine(&p, 0.0, 0.0);
        if pill > 0.0 {
            // Left, right, or the only one. A low one is red, one that charges is green.
            let r = Rect::new(left, h - 26.0 - d, pill, 26.0);
            ui.block(r, SMALL, ui.look.ink, 255);
            let mut x = r.x + 10.0;
            for (t, c) in &words {
                let tw = ui.wide(t, st);
                ui.write_mid(t, st, *c, Rect::new(x, r.y, tw + 1.0, r.h));
                x += tw + 9.0;
            }
        }
        // The mouse rests on him: he says how loud it is, and how much battery is left.
        let still = ui.mem.pointer.is_some_and(|p| fur.has(p.0, p.1)) && !t.down && self.stroke < 40.0 && !self.scene.busy();
        self.rested = if still { self.rested + dt } else { 0.0 };
        if self.rested > 0.45 && out {
            let mut say = v.output.as_ref().map(|o| if o.muted { t!("Muted").into() } else { t!("max {} dB", o.number().round()) }).unwrap_or_default();
            for b in battery_of(&*self.hub).iter().filter(|_| all.is_empty()) {
                say += &format!("  {}", crate::panel::percent(b));
            }
            let say = say.trim_start().to_string();
            let st = Style::new(13.0).medium().center().one_line().digits();
            let tw = (ui.wide(&say, st) + 20.0).min(w);
            let b = Rect::new((w - tw) / 2.0, h - bh - 4.0 * d - 24.0, tw, 26.0);
            let l = ui.look;
            ui.block(b, SMALL, l.ink, 255);
            ui.write_mid(&say, st, l.pan, b);
        }
        if !out && self.held.is_none() {
            // Only numbers, and they change every few minutes.
            return ui.later(2.0);
        }
        // Smooth when he moves, hardly any work when he only sits there.
        ui.later(if ui.still { 1.0 } else if self.scene.busy() || self.carried { 1.0 / 60.0 } else if low { 0.25 } else { 0.1 });
    }
}
