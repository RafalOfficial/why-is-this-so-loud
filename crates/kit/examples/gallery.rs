//! All widgets. `gallery FOLDER` writes pictures of them, `gallery` opens a window.
use kit::*;

struct Gallery {
    on: [bool; 3],
    pick: usize,
    v: f32,
    text: String,
    mic: usize,
}
impl View for Gallery {
    fn name(&self) -> &'static str {
        "gallery"
    }
    fn draw(&mut self, ui: &mut Ui) {
        let l = ui.look;
        ui.c.fill(ui.px(Rect::new(0.0, 0.0, ui.w, ui.h)), l.pan);
        let all = Rect::new(0.0, 0.0, ui.w, ui.h);
        ui.scroll("page", all, |ui| {
            ui.at = ui::At { x: 28.0, y: ui.at.y + 24.0, w: ui.w - 56.0 };
            ui.title("Loudness");
            ui.space(14.0);
            ui.text("Every program lands on one loudness. Zażółć gęślą jaźń. 音楽プレーヤー", Style::new(15.0), l.soft);
            ui.space(16.0);
            ui.card("a", 16.0, |ui| {
                if let Some(v) = ui.switch("guard", "Cut sudden blasts", "Peaks are cut at once and come back slowly.", self.on[0]) {
                    self.on[0] = v;
                }
                ui.space(16.0);
                if let Some(v) = ui.switch("soft", "New programs start softly", "Until their first sound proves harmless.", self.on[1]) {
                    self.on[1] = v;
                }
                ui.space(16.0);
                ui.greyed(true, |ui| {
                    ui.switch("grey", "This one can't be used", "And it looks like it.", true);
                });
            });
            ui.space(16.0);
            ui.card("b", 16.0, |ui| {
                let said = format!("about {:.0} dB", self.v);
                if let Some(v) = ui.slider("ceil", "Highest level", "Nothing gets louder than this, not even with the volume keys.", &said, self.v, (50.0, 100.0, 1.0)) {
                    self.v = v;
                }
                ui.space(14.0);
                if let Some(i) = ui.choice("pause", "Pause when", "", &["Never", "One is out", "Both are out"], self.pick) {
                    self.pick = i;
                }
                ui.space(14.0);
                let mics = ["Desk Microphone".to_string(), "AirPods Pro".into(), "Realtek Audio".into()];
                if let Some(i) = ui.pick("mic", "Microphone", "It stays the default.", &mics, Some(self.mic)) {
                    self.mic = i;
                }
                ui.space(14.0);
                if let (Some(t), _) = ui.edit("name", "Name", "Name of your AirPods", &self.text, 30) {
                    self.text = t;
                }
            });
            ui.space(16.0);
            ui.buttons(&[("go", "Connect", Kind::Main), ("later", "Not now", Kind::Quiet), ("more", "More", Kind::Plain)]);
            ui.space(18.0);
            let (mut x, y) = (ui.at.x, ui.at.y);
            for (n, s) in signs::all() {
                if x > ui.w - 70.0 {
                    x = ui.at.x;
                    ui.at.y += 40.0;
                }
                let r = Rect::new(x, ui.at.y, 34.0, 34.0);
                ui.sign(s, r, l.ink);
                ui.say(n, r, Node::new(Role::Picture, n));
                x += 38.0;
            }
            let _ = y;
            ui.space(50.0);
            ui.dots("About 72 dB", ui.at.x, ui.at.y, 2, l.ink);
            ui.space(70.0);
        });
    }
}

fn main() {
    let mut g = Gallery { on: [true, false, true], pick: 1, v: 85.0, text: "Rafa's AirPods".into(), mic: 0 };
    if let Some(to) = std::env::args().nth(1) {
        let to = std::path::PathBuf::from(to);
        for (look, n) in [(&DAY, "day"), (&NIGHT, "night")] {
            for scale in [1.0, 1.5] {
                let t = std::time::Instant::now();
                let i = window::picture(&mut g, 520.0, 1010.0, scale, look, false);
                println!("{n} {scale}: {:?}", t.elapsed());
                image::write_png(&to.join(format!("gallery-{n}-{scale}.png")), i.w, i.h, &i.px).unwrap();
            }
        }
        return;
    }
    Window::open(Shape::Frame { title: "Gallery".into(), w: 520.0, h: 700.0, min: (380.0, 300.0) }, window::Spot::Tray(None), Box::new(g));
    run();
}
