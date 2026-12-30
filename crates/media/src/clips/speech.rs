//! A friendly sentence in Windows' own voice, in the language of the app or of Windows. If this Windows has no voice, somebody murmurs behind a door.
use super::{loudness::Sound, synth::*};
use crate::wait::within;
use base::{say, words};
use std::{
    f64::consts::PI,
    time::{Duration, Instant},
};
use windows::{
    Media::SpeechSynthesis::*,
    Storage::Streams::{DataReader, IRandomAccessStream},
    Win32::Foundation::E_NOTIMPL,
    core::*,
};

/// "Hi there! From now on, everything will be just this loud. Games, videos, music, all of it."
/// The longer key wins, so `pt-br` comes before `pt`.
const SENTENCES: &[(&str, &str)] = &[
    ("en", "Hi there! From now on, everything will be just this loud. Games, videos, music, all of it."),
    ("pl", "Cześć! Od teraz wszystko będzie grało właśnie tak głośno. Gry, filmy, muzyka, wszystko."),
    ("de", "Hallo! Ab jetzt ist alles genau so laut. Spiele, Videos, Musik, einfach alles."),
    ("fr", "Bonjour ! À partir de maintenant, tout aura exactement ce volume. Les jeux, les vidéos, la musique, tout."),
    ("es", "¡Hola! A partir de ahora, todo sonará así de fuerte. Los juegos, los vídeos, la música, todo."),
    ("it", "Ciao! Da adesso in poi tutto avrà questo volume. Giochi, video, musica, proprio tutto."),
    ("pt-br", "Olá! De agora em diante, tudo vai tocar neste volume. Jogos, vídeos, música, tudo mesmo."),
    ("pt", "Olá! A partir de agora, tudo vai tocar com este volume. Jogos, vídeos, música, tudo mesmo."),
    ("nl", "Hallo! Vanaf nu klinkt alles precies zo hard. Games, video's, muziek, echt alles."),
    ("sv", "Hej! Från och med nu låter allt precis så här högt. Spel, videor, musik, alltihop."),
    ("nb", "Hei! Fra nå av blir alt akkurat så høyt som dette. Spill, videoer, musikk, alt sammen."),
    ("da", "Hej! Fra nu af er alt præcis så højt som det her. Spil, videoer, musik, det hele."),
    ("fi", "Hei! Tästä lähtien kaikki kuuluu juuri näin kovaa. Pelit, videot, musiikki, ihan kaikki."),
    ("cs", "Ahoj! Od teď bude všechno hrát přesně takhle nahlas. Hry, videa, hudba, prostě všechno."),
    ("sk", "Ahoj! Odteraz bude všetko hrať presne takto nahlas. Hry, videá, hudba, jednoducho všetko."),
    ("hu", "Szia! Mostantól minden pontosan ilyen hangos lesz. Játékok, videók, zene, minden."),
    ("ro", "Bună! De acum înainte, totul va suna exact atât de tare. Jocuri, filme, muzică, absolut tot."),
    ("tr", "Merhaba! Bundan sonra her şey tam bu kadar yüksek sesle çalacak. Oyunlar, videolar, müzik, hepsi."),
    ("ru", "Привет! Теперь всё будет звучать именно так громко. Игры, видео, музыка, всё."),
    ("uk", "Привіт! Відтепер усе звучатиме саме так голосно. Ігри, відео, музика, усе."),
    ("bg", "Здравей! Отсега нататък всичко ще звучи точно толкова силно. Игри, видео, музика, всичко."),
    ("hr", "Bok! Od sada će sve zvučati točno ovako glasno. Igre, videozapisi, glazba, baš sve."),
    ("sl", "Živjo! Od zdaj naprej bo vse zvenelo točno tako glasno. Igre, videoposnetki, glasba, prav vse."),
    ("ca", "Hola! A partir d'ara, tot sonarà exactament així de fort. Jocs, vídeos, música, tot."),
    ("el", "Γεια σου! Από εδώ και πέρα όλα θα ακούγονται ακριβώς τόσο δυνατά. Παιχνίδια, βίντεο, μουσική, τα πάντα."),
    ("he", "היי! מעכשיו הכול יישמע בדיוק בעוצמה הזאת. משחקים, סרטונים, מוזיקה, הכול."),
    ("ar", "مرحبًا! من الآن فصاعدًا سيكون كل شيء بهذا المستوى من الصوت تمامًا. الألعاب والفيديوهات والموسيقى، كل شيء."),
    ("hi", "नमस्ते! अब से सब कुछ ठीक इतनी ही आवाज़ में सुनाई देगा। गेम, वीडियो, संगीत, सब कुछ।"),
    ("ja", "こんにちは。これからは、すべての音がこの大きさになります。ゲームも、動画も、音楽も、全部です。"),
    ("ko", "안녕하세요! 이제부터 모든 소리가 딱 이 크기로 들립니다. 게임도, 영상도, 음악도, 전부요."),
    ("zh-tw", "你好！從現在起，所有聲音都會是這個音量。遊戲、影片、音樂，全都一樣。"),
    ("zh-hk", "你好！從現在起，所有聲音都會是這個音量。遊戲、影片、音樂，全都一樣。"),
    ("zh", "你好！从现在起，所有声音都会是这个音量。游戏、视频、音乐，全都一样。"),
    ("vi", "Xin chào! Từ giờ trở đi, mọi thứ sẽ phát đúng với âm lượng này. Trò chơi, video, âm nhạc, tất cả."),
    ("th", "สวัสดี! ตั้งแต่นี้ไป ทุกอย่างจะดังเท่านี้พอดี ทั้งเกม วิดีโอ เพลง ทุกอย่างเลย"),
    ("id", "Halo! Mulai sekarang, semuanya akan terdengar persis sekeras ini. Gim, video, musik, semuanya."),
    ("ms", "Hai! Mulai sekarang, semuanya akan berbunyi sekuat ini. Permainan, video, muzik, semuanya."),
];

fn sentence(language: &str) -> Option<&'static str> {
    let l = language.to_lowercase();
    SENTENCES.iter().filter(|(k, _)| l == *k || l.starts_with(&format!("{k}-"))).max_by_key(|(k, _)| k.len()).map(|(_, s)| *s)
}
/// `pl-PL` and `pl` are the same language.
fn same_language(a: &str, b: &str) -> bool {
    let main = |s: &str| s.split('-').next().unwrap_or_default().to_lowercase();
    main(a) == main(b)
}
/// Which voice speaks: one in the language of Windows, best the one the person picked in Windows' settings. If there is none, the
/// person's own choice, else any voice we have a sentence for. Voices come as (language, it is the person's choice).
fn choose(windows: &str, voices: &[(String, bool)]) -> Option<usize> {
    let rank = |i: &usize| {
        let (l, mine) = &voices[*i];
        (!l.eq_ignore_ascii_case(windows) && !same_language(l, windows), !mine, !l.eq_ignore_ascii_case(windows), !same_language(l, "en"))
    };
    (0..voices.len()).filter(|i| sentence(&voices[*i].0).is_some()).min_by_key(rank)
}

/// The voice speaks what the person reads: the language they picked in the app. If the app has no table for the language of Windows,
/// it's in English, but the voice doesn't have to be. `app` is a code like `pl`, `windows` one like `pl-PL`.
fn wanted(app: &str, windows: &str, tables: &[&str]) -> String {
    let no_table = !tables.iter().any(|t| same_language(t, windows));
    if same_language(app, windows) || no_table && app == "en" { windows.into() } else { app.into() }
}

/// Speaks into the memory. `language` is only for tests.
pub fn words(language: Option<&str>) -> Result<Sound> {
    let wanted = language.map(String::from).unwrap_or_else(|| {
        let tables: Vec<&str> = words::LANGUAGES.iter().map(|l| l.0).collect();
        wanted(tables[words::now()], &words::of_windows(), &tables)
    });
    let mine = SpeechSynthesizer::DefaultVoice().and_then(|v| v.Id()).unwrap_or_default();
    let all: Vec<VoiceInformation> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
    let known: Vec<(String, bool)> = all.iter().map(|v| (v.Language().unwrap_or_default().to_string(), v.Id().is_ok_and(|i| i == mine))).collect();
    let i = choose(&wanted, &known).ok_or_else(nothing)?;
    let text = sentence(&known[i].0).ok_or_else(nothing)?;
    let s = SpeechSynthesizer::new()?;
    s.SetVoice(&all[i])?;
    if let Ok(o) = s.Options() {
        let _ = o.SetSpeakingRate(1.04);
        let _ = o.SetAppendedSilence(SpeechAppendedSilence::Min);
    }
    let stream = speak(&s, &HSTRING::from(text))?;
    let size = stream.Size()? as u32;
    let r = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let load = r.LoadAsync(size)?;
    within(Duration::from_secs(5), |tx| load.when(move |r| drop(tx.send(r))))?;
    let mut b = vec![0u8; size as usize];
    r.ReadBytes(&mut b)?;
    let (rate, x) = read_wav(&b).ok_or_else(nothing)?;
    Ok(polish(&stretch(&x, rate)))
}

/// `SynthesizeTextToStreamAsync`. The `windows` crate only has it with the feature `Media_Core`, which nobody else here needs, so
/// this calls it by its place in the object's table.
fn speak(s: &SpeechSynthesizer, text: &HSTRING) -> Result<IRandomAccessStream> {
    type Raw = *mut std::ffi::c_void;
    const INFO: GUID = GUID::from_u128(0x00000036_0000_0000_c000_000000000046);
    unsafe fn at(o: Raw, place: usize) -> Raw {
        *(*(o as *const *const Raw)).add(place)
    }
    unsafe {
        let me: IInspectable = s.cast()?;
        let mut mine: Raw = std::ptr::null_mut();
        // ISpeechSynthesizer
        me.query(&GUID::from_u128(0xce9f7c76_97f4_4ced_ad68_d51c458e45c6), &mut mine).ok()?;
        let mine = IUnknown::from_raw(mine);
        let start: unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT = std::mem::transmute(at(mine.as_raw(), 6));
        let mut op: Raw = std::ptr::null_mut();
        start(mine.as_raw(), std::mem::transmute_copy(text), &mut op).ok()?;
        let op = IUnknown::from_raw(op);
        let mut info: Raw = std::ptr::null_mut();
        op.query(&INFO, &mut info).ok()?;
        let info = IUnknown::from_raw(info);
        let status: unsafe extern "system" fn(Raw, *mut i32) -> HRESULT = std::mem::transmute(at(info.as_raw(), 7));
        let since = Instant::now();
        loop {
            let mut now = 0;
            status(info.as_raw(), &mut now).ok()?;
            match now {
                1 => break,
                0 if since.elapsed() < Duration::from_secs(15) => std::thread::sleep(Duration::from_millis(5)),
                _ => return Err(nothing()),
            }
        }
        let results: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT = std::mem::transmute(at(op.as_raw(), 8));
        let mut stream: Raw = std::ptr::null_mut();
        results(op.as_raw(), &mut stream).ok()?;
        IUnknown::from_raw(stream).cast()
    }
}
fn nothing() -> Error {
    Error::from_hresult(E_NOTIMPL)
}

/// One channel out of a WAV file with 16 or 32 bits.
fn read_wav(b: &[u8]) -> Option<(f64, Vec<f64>)> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut format) = (12, None);
    while at + 8 <= b.len() {
        // A stream that isn't finished has nonsense in its length.
        let len = (u32_at(at + 4)? as usize).min(b.len() - at - 8);
        let body = at + 8;
        match &b[at..at + 4] {
            b"fmt " => format = Some((u16_at(body)?, u16_at(body + 2)? as usize, u32_at(body + 4)? as f64, u16_at(body + 14)?)),
            b"data" => {
                let (kind, channels, rate, bits) = format?;
                let d = &b[body..body + len];
                let x: Vec<f64> = match (kind, bits) {
                    (1 | 0xFFFE, 16) => d.chunks_exact(2 * channels).map(|c| i16::from_le_bytes([c[0], c[1]]) as f64 / 32768.0).collect(),
                    (3 | 0xFFFE, 32) => d.chunks_exact(4 * channels).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64).collect(),
                    _ => return None,
                };
                return (rate >= 8000.0).then_some((rate, x));
            }
            _ => {}
        }
        at = body + len + (len & 1);
    }
    None
}

/// From any rate to 48 kHz, without the mirror images a simple way would leave in the highs.
fn stretch(x: &[f64], rate: f64) -> Vec<f64> {
    if rate == SR {
        return x.to_vec();
    }
    let step = rate / SR;
    let cut = (1.0 / step).min(1.0) * 0.96;
    let half = (24.0 / cut).ceil() as isize;
    (0..(x.len() as f64 / step) as usize)
        .map(|i| {
            let at = i as f64 * step;
            let mid = at.floor() as isize;
            (mid - half + 1..=mid + half)
                .filter_map(|k| {
                    let v = x.get(usize::try_from(k).ok()?)?;
                    let d = at - k as f64;
                    let s = if d.abs() < 1e-9 { cut } else { (PI * d * cut).sin() / (PI * d) };
                    Some(v * s * (0.5 + 0.5 * (PI * d / half as f64).cos()))
                })
                .sum()
        })
        .collect()
}

/// Windows' voices stop for almost a second after every sentence. Somebody friendly doesn't.
fn breathe(x: &[f64], quiet: f64) -> Vec<f64> {
    let keep = (0.20 * SR) as usize;
    let mut out: Vec<f64> = Vec::with_capacity(x.len());
    let mut from = 0;
    while from < x.len() {
        let long = x[from..].iter().take_while(|v| v.abs() <= quiet).count();
        if long == 0 {
            let loud = x[from..].iter().take_while(|v| v.abs() > quiet).count();
            out.extend(&x[from..from + loud]);
            from += loud;
            continue;
        }
        // Long pauses stay a little longer than short ones.
        let new = if long > keep { keep + (long - keep) / 6 } else { long };
        let half = new / 2;
        out.extend(&x[from..from + half]);
        out.extend(&x[from + long - (new - half)..from + long]);
        if new < long {
            // Even silence has a little noise in it, so the two halves meet at zero.
            let (seam, soft) = (out.len() - (new - half), 240.min(half));
            for k in 0..soft {
                let g = k as f64 / soft as f64;
                out[seam - 1 - k] *= g;
                out[seam + k] *= g;
            }
        }
        from += long;
    }
    out
}

/// Cuts the silence off, takes the rumble out and puts the voice into a small room, so that it doesn't sit inside the head.
fn polish(x: &[f64]) -> Sound {
    let top = x.iter().fold(0f64, |a, b| a.max(b.abs()));
    let (first, last) = (x.iter().position(|v| v.abs() > top * 0.01).unwrap_or(0), x.iter().rposition(|v| v.abs() > top * 0.01).unwrap_or(0));
    let x = breathe(&x[first.saturating_sub((0.03 * SR) as usize)..(last + (0.05 * SR) as usize).min(x.len())], top * 0.01);
    let mut f = Filter::default();
    let x: Vec<f64> = x.iter().map(|v| f.high(*v, 75.0)).collect();
    let mut m = Mix::new(x.len() as f64 / SR + 0.45);
    m.add(0.08, &x, 1.0, 0.0, 0.11);
    m.finish(Room { secs: 0.35, soft: 3500.0, from: 250.0, later: 0.007 }, 0.03, 0.2)
}

/// Somebody behind a door: the melody and the rhythm of speech without a single word.
pub fn murmur() -> Sound {
    // The two or three tones that make a vowel.
    const A: [f64; 3] = [690.0, 1150.0, 2450.0];
    const E: [f64; 3] = [500.0, 1750.0, 2500.0];
    const I: [f64; 3] = [320.0, 2050.0, 2800.0];
    const O: [f64; 3] = [500.0, 900.0, 2400.0];
    const U: [f64; 3] = [340.0, 800.0, 2250.0];
    // Vowel, length in seconds, accent. A pause has no vowel.
    let talk: [(Option<[f64; 3]>, f64, f64); 22] = [
        (Some(E), 0.17, 0.4), (Some(O), 0.26, 1.0), (None, 0.20, 0.0),
        (Some(O), 0.17, 0.5), (Some(A), 0.21, 0.9), (Some(U), 0.14, 0.3), (Some(E), 0.17, 0.6), (Some(I), 0.15, 0.3), (Some(A), 0.24, 1.0), (Some(O), 0.15, 0.4), (Some(E), 0.16, 0.5), (Some(U), 0.25, 0.7), (None, 0.24, 0.0),
        (Some(A), 0.20, 0.8), (Some(I), 0.15, 0.4), (None, 0.10, 0.0),
        (Some(O), 0.18, 0.7), (Some(E), 0.16, 0.4), (Some(U), 0.14, 0.4), (Some(A), 0.24, 0.8), (Some(O), 0.32, 0.5), (None, 0.15, 0.0),
    ];
    let long: f64 = talk.iter().map(|t| t.1).sum();
    let (mut r, mut f, mut shut, mut air) = (Noise::new(3), [Filter::default(); 3], Filter::default(), Filter::default());
    let (mut vowel, mut open, mut tone, mut turn, mut last) = (O, 0.0, 0.0, 0.0, 0.0);
    let mut x = Vec::with_capacity((long * SR) as usize);
    let mut from = 0.0;
    for (v, secs, accent) in talk {
        for i in 0..(secs * SR) as usize {
            let t = i as f64 / SR;
            let all = (from + t) / long;
            let slow = 1.0 - (-1.0 / (0.022 * SR)).exp();
            for k in 0..3 {
                vowel[k] += (v.unwrap_or(vowel)[k] - vowel[k]) * slow;
            }
            // Between two syllables the lips almost close.
            let want = if v.is_some() { 0.10 + 0.90 * (PI * (t / secs)).sin().powf(0.7) * (0.65 + 0.35 * accent) } else { 0.0 };
            open += (want - open) * slow * 1.6;
            tone += (accent * (PI * t / secs).sin() - tone) * slow * 0.5;
            let hz = 158.0 * (1.10 - 0.24 * all + 0.17 * tone) * (1.0 + 0.006 * (31.0 * (from + t)).sin() + 0.004 * r.next());
            turn = (turn + hz / SR) % 1.0;
            let throat = if turn < 0.42 { 0.5 - 0.5 * (PI * turn / 0.42).cos() } else if turn < 0.62 { (PI / 2.0 * (turn - 0.42) / 0.20).cos() } else { 0.0 };
            let push = (throat - last) * 9.0 + air.high(r.next(), 1500.0) * 0.006;
            last = throat;
            let mouth: f64 = f.iter_mut().zip(vowel).zip([1.0, 0.7, 0.3]).zip([7.0, 11.0, 15.0]).map(|(((f, hz), a), q)| f.band(push, hz, q) * a).sum();
            x.push(shut.low(mouth, 500.0 + 2800.0 * open) * open);
        }
        from += secs;
    }
    polish(&x)
}

/// The clip: words if Windows has a voice, else the murmur.
pub fn speech() -> Sound {
    match words(None) {
        Ok(x) if x.len() > SR as usize => x,
        r => {
            say!("media", "Windows has no voice for us ({:?}), so somebody murmurs", r.err().map(|e| e.code()));
            murmur()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_language_finds_its_sentence() {
        assert!(sentence("pl-PL").unwrap().starts_with("Cześć"));
        assert_ne!(sentence("pt-BR"), sentence("pt-PT"));
        assert_ne!(sentence("zh-TW"), sentence("zh-CN"));
        assert_eq!(sentence("en-GB"), sentence("en"));
        assert_eq!((sentence("xx-YY"), sentence("e")), (None, None));
    }
    #[test]
    fn the_voice_speaks_the_language_of_windows() {
        let v = |l: &[(&str, bool)]| l.iter().map(|(a, b)| (a.to_string(), *b)).collect::<Vec<_>>();
        let here = v(&[("en-US", false), ("pl-PL", false), ("pl-PL", true), ("en-US", false)]);
        assert_eq!(choose("pl-PL", &here), Some(2));
        // English Windows, but the person picked a Polish voice: the sentence is still in the language they read.
        assert_eq!(choose("en-GB", &here), Some(0));
        // No voice for this language: the person's own choice.
        assert_eq!(choose("lt-LT", &here), Some(2));
        assert_eq!(choose("lt-LT", &v(&[("lt-LT", true), ("de-DE", false), ("en-US", false)])), Some(2));
        assert_eq!(choose("lt-LT", &v(&[("lt-LT", true)])), None);
        assert_eq!(choose("pt-BR", &v(&[("pt-PT", false), ("pt-BR", false)])), Some(1));
        assert_eq!(choose("en-US", &[]), None);
    }
    #[test]
    fn the_voice_speaks_what_the_person_reads() {
        let t = ["en", "pl", "pt"];
        assert_eq!(wanted("pl", "pl-PL", &t), "pl-PL");
        assert_eq!(wanted("pt", "pt-BR", &t), "pt-BR");
        // Picked by hand.
        assert_eq!(wanted("pl", "en-US", &t), "pl");
        assert_eq!(wanted("en", "pl-PL", &t), "en");
        // No table for Swedish yet, so the app is in English. The voice still knows Swedish.
        assert_eq!(wanted("en", "sv-SE", &t), "sv-SE");
        assert_eq!(wanted("pl", "sv-SE", &t), "pl");
    }
    #[test]
    fn a_tone_survives_the_change_of_rate() {
        let x: Vec<f64> = (0..16_000).map(|i| (i as f64 * 1000.0 / 16_000.0 * std::f64::consts::TAU).sin()).collect();
        let y = stretch(&x, 16_000.0);
        assert_eq!(y.len(), 48_000);
        let off = y[4800..43_200].iter().enumerate().map(|(i, v)| (v - ((i + 4800) as f64 * 1000.0 / 48_000.0 * std::f64::consts::TAU).sin()).abs()).fold(0.0, f64::max);
        assert!(off < 0.003, "{off}");
    }
    #[test]
    fn long_pauses_get_shorter_and_words_stay() {
        let (word, pause) = (vec![0.5; 4800], vec![0.0; 43_200]);
        let x = [word.clone(), pause, word.clone(), vec![0.0; 960], word].concat();
        let y = breathe(&x, 0.01);
        assert_eq!(y.iter().filter(|v| **v > 0.0).count(), 3 * 4800);
        assert_eq!(y.len(), 3 * 4800 + 9600 + (43_200 - 9600) / 6 + 960);
        assert_eq!(breathe(&[], 0.01), Vec::<f64>::new());
    }
    #[test]
    fn broken_files_are_refused() {
        assert!(read_wav(b"").is_none() && read_wav(b"RIFF1234WAVEdata").is_none() && read_wav(&[0u8; 100]).is_none());
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        b.extend(16_000u32.to_le_bytes());
        b.extend([0, 125, 0, 0, 2, 0, 16, 0]);
        b.extend(b"data\xff\xff\xff\xff\0\x40\0\xc0");
        assert_eq!(read_wav(&b), Some((16_000.0, vec![0.5, -0.5])));
    }
}
