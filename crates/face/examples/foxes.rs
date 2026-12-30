//! Draws every mood of the fox on one sheet: `foxes FILE`.
use face::fox::*;
use kit::*;

fn main() {
    let to = std::env::args().nth(1).expect("which file?");
    let dot = 6;
    let all = [Mood::Calm, Mood::Blink, Mood::Wide, Mood::Angry, Mood::Happy, Mood::Dozing, Mood::Yawn, Mood::Asleep, Mood::Hush, Mood::Cool];
    let mut poses: Vec<Pose> = all.iter().map(|m| Pose { mood: *m, ..Default::default() }).collect();
    poses.extend([-1, 1].map(|l| Pose { look: l, tail: 1, ear: l, ..Default::default() }));
    poses.push(Pose { tail: 2, wears: Wears::Buds, ..Default::default() });
    poses.push(Pose { wears: Wears::Headphones, mood: Mood::Happy, ..Default::default() });
    poses.push(Pose { wears: Wears::Buds, mood: Mood::Angry, ..Default::default() });
    let (w, h) = (5 * 34 * dot, poses.len().div_ceil(5) as i32 * 27 * dot);
    let mut px = vec![0u32; (w * h) as usize];
    let mut c = Canvas::new(w, h, &mut px);
    c.fill(Px::new(0, 0, w, h), Rgb(0xFCC6AD));
    for (i, p) in poses.iter().enumerate() {
        let i = i as i32;
        c.sprite(&draw(*p), (i % 5 * 34 + 2) * dot, (i / 5 * 27 + 2) * dot, dot, 255);
    }
    image::write_png(std::path::Path::new(&to), w, h, &px).unwrap();
}
