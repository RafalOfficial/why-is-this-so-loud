//! Five minutes in which somebody only listens to music with both AirPods in. Nothing can be heard or seen. Every five seconds a silent
//! player of ours shows up in Windows' media controls for a moment, each time in another way, and we look whether the AirPods renew their
//! message because of it. It also says whom Windows takes for the current player meanwhile, because media keys and stems go to that one.
use crate::{
    air::{self, Said},
    note, nudge, player,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::TimeSpan,
    Media::{Control::GlobalSystemMediaTransportControlsSessionManager as Manager, MediaPlaybackStatus as Status, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsTimelineProperties},
    Win32::{
        Media::Audio::{AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender},
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
    },
    core::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// As in the guided test: plays for 0.2 s, paused for 0.5 s, gone. No title.
    Bare,
    /// The same with a title.
    Title,
    /// With a title, a length, a place in the song and all buttons.
    Full,
    /// Like `Title`, and it really sends something to the output: zeros.
    Stream,
    /// Like `Title`, but plays for a whole second.
    Long,
    /// Like `Title`, and it is paused for 1.5 s.
    Slow,
    /// Never plays, is only there and paused.
    Paused,
    /// Gone at once after "plays", never says "paused".
    Blink,
    /// Windows' volume, one step down and back. Only if the person said yes.
    Volume,
    /// Nothing at all, to see how often they renew it by themselves.
    Nothing,
}
use Way::*;

fn title(c: &SystemMediaTransportControls, on: bool) -> Result<()> {
    let d = c.DisplayUpdater()?;
    if !on {
        return d.ClearAll();
    }
    d.SetType(MediaPlaybackType::Music)?;
    d.MusicProperties()?.SetTitle(h!("AirPods"))?;
    d.Update()
}
fn place(c: &SystemMediaTransportControls, seconds: i64) -> Result<()> {
    let t = SystemMediaTransportControlsTimelineProperties::new()?;
    let s = |n: i64| TimeSpan { Duration: n * 10_000_000 };
    t.SetEndTime(s(180))?;
    t.SetMaxSeekTime(s(180))?;
    t.SetPosition(s(seconds))?;
    c.UpdateTimelineProperties(&t)
}
/// Zeros for as long as `on` says so. They go to the output that everything else goes to.
fn zeros(on: &AtomicBool) -> Result<()> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let c: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, f, None);
        CoTaskMemFree(Some(f as *const _));
        r?;
        let (size, out) = (c.GetBufferSize()?, c.GetService::<IAudioRenderClient>()?);
        let fill = || -> Result<()> {
            let n = size - c.GetCurrentPadding()?;
            if n > 0 {
                out.GetBuffer(n)?;
                out.ReleaseBuffer(n, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            }
            Ok(())
        };
        fill()?;
        c.Start()?;
        while on.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            fill()?;
        }
        c.Stop()
    }
}

fn go(c: &SystemMediaTransportControls, w: Way) -> Result<String> {
    let wait = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    let sending = Arc::new(AtomicBool::new(w == Stream));
    let mut said = String::new();
    match w {
        Nothing => return Ok(said),
        Volume => return nudge::volume(),
        _ => {}
    }
    title(c, w != Bare)?;
    if w == Stream {
        let on = sending.clone();
        std::thread::spawn(move || {
            base::win::com();
            if let Err(e) = zeros(&on) {
                note("broken", &format!("zeros: {}", e.message()));
            }
        });
        wait(60);
    }
    for b in [c.SetIsNextEnabled(w == Full), c.SetIsPreviousEnabled(w == Full), c.SetIsStopEnabled(w == Full)] {
        b?;
    }
    c.SetIsEnabled(true)?;
    if w == Full {
        place(c, 10)?;
    }
    if w != Paused {
        c.SetPlaybackStatus(Status::Playing)?;
        wait(if w == Long { 1000 } else { 200 });
    }
    if w != Blink {
        c.SetPlaybackStatus(Status::Paused)?;
        if w == Full {
            place(c, 11)?;
        }
        wait(if w == Slow { 1500 } else { 500 });
    }
    c.SetPlaybackStatus(Status::Closed)?;
    c.SetIsEnabled(false)?;
    sending.store(false, Relaxed);
    if w == Stream {
        said.push_str("with zeros");
    }
    Ok(said)
}

/// Whom Windows takes for the current player, whenever that changes: seconds, and whether it's ours. `None` = nobody.
type Turns = Arc<Mutex<Vec<(Instant, Option<bool>)>>>;
fn watch(turns: &Turns) {
    let turns = turns.clone();
    std::thread::spawn(move || {
        base::win::com();
        let Ok(m) = Manager::RequestAsync().and_then(|r| r.join()) else { return note("broken", "Windows' media controls") };
        let mut last = Some(None);
        loop {
            let now = m.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).ok().map(|a| a == player::OURS);
            if last != Some(now) {
                last = Some(now);
                turns.lock().unwrap().push((Instant::now(), now));
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    });
}

#[derive(Default)]
struct Sum {
    tries: u32,
    heard: u32,
    renewed: Vec<f32>,
    /// How long ours was the current one, in seconds. 0 = never.
    ours: Vec<f32>,
}

pub fn run(minutes: f32, volume: bool) {
    let turns: Turns = Arc::default();
    watch(&turns);
    std::thread::sleep(Duration::from_millis(900));
    let Some(c) = nudge::controls() else { return note("broken", "no media controls of our own") };
    let mut ways = vec![Bare, Title, Full, Stream, Long, Slow, Paused, Blink, Nothing];
    if volume {
        ways.push(Volume);
    }
    let mut sums: Vec<Sum> = ways.iter().map(|_| Sum::default()).collect();
    let current = |from: Instant| turns.lock().unwrap().iter().rev().find(|t| t.0 <= from).and_then(|t| t.1);
    note("begin", &format!("only listening, {} ways, heard {}, music {}, the current player is ours: {:?}", ways.len(), air::last().is_some(), player::plays(), current(Instant::now())));

    let (begin, mut dice) = (Instant::now(), 12345u32);
    while begin.elapsed().as_secs_f32() < minutes * 60.0 {
        // Every way once, each time in another order, so that none of them always comes after the same one.
        let mut order: Vec<usize> = (0..ways.len()).collect();
        for i in (1..order.len()).rev() {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            order.swap(i, (dice >> 8) as usize % (i + 1));
        }
        for k in order {
            let (t, before) = (Instant::now(), air::last());
            // Without music, or with one of them out, it would be another question.
            let fine = player::plays() && before.as_ref().is_some_and(|b| b.at.elapsed().as_secs_f32() < 5.0);
            let r = go(c, ways[k]);
            std::thread::sleep((t + Duration::from_millis(4900)).saturating_duration_since(Instant::now()));
            let after: Vec<Said> = air::since(t).into_iter().filter(|s| s.at.duration_since(t).as_secs_f32() <= 3.5).collect();
            let new: Vec<f32> = after.iter().scan(before.as_ref().map(|b| b.sum), |last, s| Some((std::mem::replace(last, Some(s.sum)) != Some(s.sum), s))).filter(|x| x.0).map(|x| x.1.at.duration_since(t).as_secs_f32()).collect();
            let mine: Vec<(f32, Option<bool>)> = turns.lock().unwrap().iter().filter(|x| x.0 >= t).map(|x| (x.0.duration_since(t).as_secs_f32(), x.1)).collect();
            let ours: f32 = mine.iter().enumerate().filter(|(_, x)| x.1 == Some(true)).map(|(i, x)| mine.get(i + 1).map_or(4.9, |n| n.0) - x.0).sum();
            let list = |v: &[f32]| v.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(" ");
            let who = mine.iter().map(|(s, w)| format!("{s:.2} {}", match w { Some(true) => "ours", Some(false) => "theirs", None => "nobody" })).collect::<Vec<_>>().join(", ");
            note("try", &format!("{:?}{}: heard {}, renewed at [{}], current: [{who}] {}", ways[k], if fine { "" } else { " (doesn't count)" }, after.len(), list(&new), r.unwrap_or_else(|e| e.message())));
            if fine && !after.is_empty() {
                let s = &mut sums[k];
                s.tries += 1;
                s.heard += after.len() as u32;
                s.renewed.extend(new.first());
                s.ours.push(ours);
            }
        }
    }
    println!("way       renewed   after (s)        ours was the current player");
    for (w, s) in ways.iter().zip(&mut sums) {
        s.renewed.sort_by(f32::total_cmp);
        let was = s.ours.iter().filter(|o| **o > 0.0).count();
        let l = format!("{:9} {} of {}   {:16} {was} times, for {:.2} s", format!("{w:?}"), s.renewed.len(), s.tries, s.renewed.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" "), s.ours.iter().sum::<f32>() / was.max(1) as f32);
        note("sum", &l);
        println!("{l}");
    }
    note("end", &format!("the current player is ours: {:?}, music {}", current(Instant::now()), player::plays()));
}
