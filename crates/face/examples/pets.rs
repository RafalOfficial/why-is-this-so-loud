//! The animals on one sheet: `pets FILE WHAT [fox|pigeon|cool] [left]`. WHAT is `moods`, `flight`, or a movement as a strip of pictures.
//! `pets FOLDER film` draws all their habits as single pictures, 30 for a second.
use face::pets::*;
use kit::*;

const DAY: Rgb = Rgb(0xF3AB96);
const NIGHT: Rgb = Rgb(0x4A3663);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |w: &str| args.iter().any(|a| a == w);
    let (to, what) = (&args[0], args.get(1).map_or("moods", |s| s));
    if what == "film" {
        return film(std::path::Path::new(to));
    }
    let who = if has("pigeon") || has("cool") { Who::Pigeon } else { Who::Fox };
    let (glasses, left) = (has("cool"), has("left"));
    let base = Pose { left, ..Default::default() };
    let strip = |n: usize, f: &dyn Fn(f32) -> Pose| -> Vec<Drawn> { (0..n).map(|i| draw_as(who, glasses, &f(i as f32 / n as f32))).collect() };
    let moods = [Mood::Calm, Mood::Blink, Mood::Wide, Mood::Angry, Mood::Happy, Mood::Dozing, Mood::Yawn, Mood::Asleep, Mood::Hush, Mood::Cool];
    let all: Vec<Drawn> = match what {
        "flight" => (0..12).map(|i| flying(i as f32 / 12.0 * 7.0 / 4.2, left)).chain([perched(left), feather(0.0), feather(0.3), feather(1.3)]).collect(),
        "moods" => moods.iter().zip(1..).map(|(m, i)| draw_as(who, glasses, &Pose { mood: *m, t: 10.2 * i as f32, ..base })).collect(),
        "faces" => {
            choose(who, glasses);
            moods.iter().map(|m| face(*m)).map(|pic| Drawn { mid: pic.w / 2, foot: pic.h, pic }).collect()
        }
        "wears" => [Wears::Nothing, Wears::Buds, Wears::Headphones].iter().flat_map(|w| [Mood::Calm, Mood::Happy, Mood::Angry, Mood::Cool].map(|mood| draw_as(who, glasses, &Pose { wears: *w, mood, t: 0.01, ..base }))).collect(),
        "look" => [(0.0, 0.0), (-1.0, 0.0), (-0.4, 0.0), (0.4, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)].iter().map(|l| draw_as(who, glasses, &Pose { look: *l, t: 0.01, ..base })).collect(),
        "life" => strip(40, &|k| Pose { t: 0.01 + k * 10.0, ..base }),
        "happy" => strip(20, &|k| Pose { t: 0.01 + k * 2.0, mood: Mood::Happy, ..base }),
        "nod" => strip(16, &|k| Pose { t: 3.0 + k * 1.2, nod: ((k * 1.2 * std::f32::consts::TAU / 0.6).sin() * 0.5 + 0.5).powi(2), ..base }),
        "quiet" => strip(24, &|k| Pose { doing: if (0.1..0.7).contains(&k) { Doing::Quiet(k) } else { Doing::Sit }, t: 60.0 + k * 3.0, ..base }),
        "wake" => strip(16, &|k| Pose { doing: if k < 0.2 { Doing::Sleep(9.0) } else { Doing::Sit }, t: 80.0 + k * 1.6, ..base }),
        "yawn" => strip(16, &|k| Pose { mood: if k < 0.1 { Mood::Calm } else { Mood::Yawn }, t: 100.0 + k * 2.2, ..base }),
        "sleep" => strip(32, &|k| Pose { doing: Doing::Sleep(k * 6.0), t: 20.0 + k * 6.0, ..base }),
        "leap" => strip(12, &|k| Pose { doing: Doing::Leap(k), mood: Mood::Wide, t: 5.0 + k, ..base }),
        "stomp" => strip(24, &|k| Pose { doing: Doing::Stomp(k * 2.0), mood: Mood::Angry, t: 5.0 + k * 2.0, ..base }),
        "held" => strip(12, &|k| Pose { doing: Doing::Held((k * std::f32::consts::TAU).sin()), mood: Mood::Wide, t: 5.0 + k * 1.4, ..base }),
        "fall" => strip(8, &|k| Pose { doing: Doing::Fall(k * 0.6), mood: Mood::Wide, t: 5.0 + k * 0.6, ..base }),
        "land" => strip(12, &|k| Pose { doing: Doing::Land(k * 0.6), t: 5.0 + k * 0.6, ..base }),
        "walk" => strip(12, &|k| Pose { doing: Doing::Walk(k), t: 5.0 + k, ..base }),
        n => {
            let n: u8 = n.parse().expect("which movement?");
            let long = habit(who, n).expect("which habit?");
            strip(32, &|k| Pose { doing: Doing::Habit(n, k * long), t: 5.0 + k * long, ..base })
        }
    };
    sheet(to, &all);
}

fn sheet(to: &str, all: &[Drawn]) {
    let (dot, cols) = (5, 8.min(all.len()) as i32);
    let left = all.iter().map(|d| d.mid).max().unwrap() + 2;
    let up = all.iter().map(|d| d.foot).max().unwrap() + 2;
    let (cw, ch) = (left + all.iter().map(|d| d.pic.w - d.mid).max().unwrap() + 2, up + all.iter().map(|d| d.pic.h - d.foot).max().unwrap() + 3);
    let rows = (all.len() as i32 + cols - 1) / cols;
    let (w, h) = (cw * cols * dot, ch * rows * dot * 2);
    let mut px = vec![0u32; (w * h) as usize];
    let mut c = Canvas::new(w, h, &mut px);
    for (n, sky) in [DAY, NIGHT].iter().enumerate() {
        let top = n as i32 * ch * rows * dot;
        c.fill(Px::new(0, top, w, ch * rows * dot), *sky);
        for (i, d) in all.iter().enumerate() {
            let (x, y) = (i as i32 % cols * cw, i as i32 / cols * ch);
            c.fill(Px::new(x * dot, top + (y + up) * dot, cw * dot - 2, dot), sky.mix(Rgb(0x4A2738), 0.25));
            c.sprite(&d.pic, (x + left - d.mid) * dot, top + (y + up - d.foot) * dot, dot, 255);
            c.sprite(&d.pic, x * dot + 4, top + y * dot + 4, 1, 255);
        }
    }
    image::write_png(std::path::Path::new(to), w, h, &px).unwrap();
}

/// All habits one after the other, first his, then the pigeon's, by night.
fn film(to: &std::path::Path) {
    const DOT: i32 = 6;
    let (w, h, ground) = (160, 90, 80);
    let mut frame = 0;
    for (who, glasses, begin) in [(Who::Fox, false, 40.0), (Who::Pigeon, true, 340.0)] {
        let mut t = begin;
        let mut scenes: Vec<(Option<u8>, f32)> = (0..).map_while(|n| habit(who, n).map(|long| (Some(n), long))).flat_map(|s| [s, (None, 0.3)]).collect();
        scenes.insert(0, (None, 0.4));
        for (n, long) in scenes {
            for i in 0..(long * 30.0) as i32 {
                let s = i as f32 / 30.0;
                t += 1.0 / 30.0;
                let d = draw_as(who, glasses, &Pose { doing: n.map_or(Doing::Sit, |n| Doing::Habit(n, s)), t, ..Default::default() });
                let mut p = Sprite::new(w, h);
                for (from, c) in [(0, 0x241B38), (26, 0x32274C), (52, 0x4A3663), (ground - 4, 0x5B4270)] {
                    p.fill(0, from, w, h, Rgb(c));
                }
                for (x, y) in [(12, 9), (31, 22), (47, 6), (66, 15), (88, 8), (103, 24), (121, 12), (146, 19), (139, 36), (20, 38)] {
                    p.set(x, y, Rgb(0xC9B8D8));
                }
                p.fill(w / 2 - 30, ground, 56, 2, Rgb(0x3E2C52));
                d.stand(&mut p, w / 2 + 2, ground + 1);
                let mut px = vec![0u32; (w * h * DOT * DOT) as usize];
                Canvas::new(w * DOT, h * DOT, &mut px).sprite(&p, 0, 0, DOT, 255);
                image::write_png(&to.join(format!("{frame:04}.png")), w * DOT, h * DOT, &px).unwrap();
                frame += 1;
            }
        }
    }
    println!("{frame} pictures");
}
