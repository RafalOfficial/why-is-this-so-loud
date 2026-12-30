//! Writes the clips to files, for looking at them and measuring them: `render FOLDER [LUFS]`. It plays nothing.
#[path = "shared/wav.rs"]
mod wav;
use media::clips::{loudness::*, *};

fn main() {
    base::win::com();
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[1]);
    let target: f64 = a.get(2).and_then(|t| t.parse().ok()).unwrap_or(-24.0);
    let show = |name: &str, make: &dyn Fn() -> Sound| {
        let t = std::time::Instant::now();
        let raw = make();
        let made = t.elapsed();
        let x = fit(&raw, target);
        let m = moments(&x);
        println!(
            "{name}: {:.2} s long, made in {:.0} ms, fitted in {:.0} ms, {:.2} LUFS, peak {:.1} dBFS (before limiting {:.1}), loudest 400 ms {:.1}, end {:?}",
            x.len() as f64 / 48000.0,
            made.as_secs_f64() * 1e3,
            (t.elapsed() - made).as_secs_f64() * 1e3,
            loudness(&x),
            peak(&x),
            peak(&raw) + target - loudness(&raw),
            m.iter().fold(-99.0f64, |a, b| a.max(*b)),
            x.last()
        );
        wav::save(&dir.join(format!("{name}.wav")), &x).unwrap();
    };
    show("music", &music::music);
    show("game", &game::game);
    show("speech", &|| speech::words(None).unwrap());
    show("speech-pl", &|| speech::words(Some("pl-PL")).unwrap());
    show("murmur", &speech::murmur);
}
