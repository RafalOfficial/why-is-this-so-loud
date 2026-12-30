//! Draws moments of the scene on one sheet, by day on the left and by night on the right: `scenes FILE [dot] [wide] [high] [moments]`.
//! A moment is a name from the list below, and after `@` the seconds to draw, for a strip: `blast@1.0,1.1,1.2`.
//! `scenes --time` says how long one picture takes.
use base::{demo, loud::*};
use face::{fox::Wears, scene::*};
use kit::*;
use std::time::Instant;

const ALL: [&str; 12] = ["four", "blast@1.24,1.62", "quiet", "one", "two", "six", "hush", "rest", "compare", "low", "high", "loud"];

/// What the app says at this moment.
fn view(kind: &str, t: f32, t0: Instant) -> LoudView {
    let level = match kind { "low" => 38.0, "high" => 84.0, "loud" => 104.0, _ => 72.0 };
    let mut v = demo::loud(t, level, None);
    match kind {
        "one" => v.programs.truncate(1),
        "two" => v.programs.truncate(2),
        "three" => v.programs.truncate(3),
        "five" | "six" => {
            for i in 0..if kind == "six" { 2 } else { 1 } {
                let mut p = v.programs[i].clone();
                (p.key, p.live_raw) = (ProgramKey(format!("more{i}.exe")), p.live_raw - 4.0);
                v.programs.push(p);
            }
        }
        "quiet" => v.programs.clear(),
        // Nothing, then all of them come, and later they stop.
        "come" if t < 1.0 => v.programs.clear(),
        "come" if t > 5.0 => v.programs.iter_mut().for_each(|p| p.playing = false),
        "hush" => v.hush = true,
        "rest" => (v.resting, v.on) = (t > 0.3, t <= 0.3),
        "compare" => v.compare = true,
        "blast" if t > 1.0 => {
            v.programs[2].caught = Some(t0);
            if t < 1.9 {
                v.programs[2].live_raw = 104.0;
            }
        }
        "loud" => v.output.as_mut().unwrap().ceiling = None,
        _ => {}
    }
    v
}

/// Lets the scene run and draws it at these moments.
fn film(moment: &str, (wide, high): (i32, i32), night: bool) -> Vec<Sprite> {
    let (kind, at) = moment.split_once('@').unwrap_or((moment, if moment == "quiet" { "26" } else { "1.3" }));
    let (mut s, t0, mut t) = (Scene::default(), Instant::now(), 0.0);
    (s.high, s.grip) = (high, Some(0.0));
    at.split(',')
        .map(|stop| {
            while t < stop.parse::<f32>().expect("seconds") {
                s.step(&view(kind, t, t0), Wears::Buds, wide, 1.0 / 60.0, false);
                t += 1.0 / 60.0;
            }
            s.draw(&view(kind, t, t0), wide, high, night)
        })
        .collect()
}

fn main() {
    // The same light in every photo.
    face::land::at_hour(Some(13.0));
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|a| a == "--time") {
        return time();
    }
    let num = |i: usize, or: i32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(or);
    let (dot, wide, high) = (num(1, 2), num(2, WIDE), num(3, HIGH));
    let moments: Vec<&str> = if a.len() > 4 { a[4..].iter().map(|s| s.as_str()).collect() } else { ALL.to_vec() };
    let rows: Vec<Vec<Sprite>> = moments.iter().map(|m| [false, true].iter().flat_map(|n| film(m, (wide, high), *n)).collect()).collect();
    let (gw, gh) = ((wide + 3) * dot, (high + 3) * dot);
    let (w, h) = (rows.iter().map(|r| r.len()).max().unwrap() as i32 * gw, rows.len() as i32 * gh);
    let mut px = vec![0xFF80_8080u32; (w * h) as usize];
    let mut c = Canvas::new(w, h, &mut px);
    for (j, r) in rows.iter().enumerate() {
        for (i, p) in r.iter().enumerate() {
            c.sprite(p, i as i32 * gw, j as i32 * gh, dot, 255);
        }
    }
    image::write_png(std::path::Path::new(&a[0]), w, h, &px).unwrap();
}

/// The time of one step and one picture, in the middle of a blast and with six programs.
fn time() {
    for kind in ["four", "six", "blast", "quiet"] {
        let (mut s, t0) = (Scene::default(), Instant::now());
        s.grip = Some(0.0);
        let first = Instant::now();
        s.step(&view(kind, 0.0, t0), Wears::Buds, WIDE, 1.0 / 60.0, false);
        s.draw(&view(kind, 0.0, t0), WIDE, HIGH, true);
        let first = first.elapsed();
        let views: Vec<LoudView> = (0..600).map(|i| view(kind, i as f32 / 60.0, t0)).collect();
        let mut all: Vec<f64> = views
            .iter()
            .map(|v| {
                let t = Instant::now();
                s.step(v, Wears::Buds, WIDE, 1.0 / 60.0, false);
                std::hint::black_box(s.draw(v, WIDE, HIGH, true));
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        all.sort_by(f64::total_cmp);
        println!("{kind}: {:.3} ms in the middle, {:.3} ms at worst, the very first {:.2} ms", all[300], all[599], first.as_secs_f64() * 1000.0);
    }
}
