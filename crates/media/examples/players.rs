//! What Windows knows about the players, one line whenever something changes. Changes nothing and shows no titles, only that they change.
//! `players [SECONDS]`
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant},
};
use windows::{
    Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status},
    Win32::System::SystemInformation::GetLocalTime,
};

fn title(s: &Session) -> u16 {
    let t = s.TryGetMediaPropertiesAsync().and_then(|p| p.join()).and_then(|p| p.Title()).map(|t| t.to_string()).unwrap_or_default();
    if t.is_empty() {
        return 0;
    }
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish() as u16 | 1
}
fn one(s: &Session) -> String {
    let app = s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default();
    let app = app.rsplit(['\\', '!']).next().unwrap_or_default().to_string();
    let Ok(p) = s.GetPlaybackInfo() else { return format!("{app} doesn't answer") };
    let status = match p.PlaybackStatus() {
        Ok(Status::Playing) => "plays",
        Ok(Status::Paused) => "paused",
        Ok(Status::Stopped) => "stopped",
        Ok(Status::Changing) => "changing",
        Ok(Status::Closed) => "closed",
        Ok(Status::Opened) => "opened",
        _ => "?",
    };
    let can = p.Controls().map(|c| [("play", c.IsPlayEnabled()), ("pause", c.IsPauseEnabled()), ("next", c.IsNextEnabled())].into_iter().filter(|c| c.1.as_ref().is_ok_and(|on| *on)).map(|c| c.0).collect::<Vec<_>>().join("+")).unwrap_or_default();
    format!("{app} {status}, can {can}, title {:04x}", title(s))
}
fn main() {
    let secs = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(600);
    let m = Manager::RequestAsync().and_then(|r| r.join()).expect("Windows' media controls");
    let (begin, mut last) = (Instant::now(), None);
    while begin.elapsed() < Duration::from_secs(secs) {
        let mut now: Vec<String> = m.GetSessions().map(|l| l.into_iter().map(|s| one(&s)).collect()).unwrap_or_default();
        now.sort();
        if last.as_ref() != Some(&now) {
            let t = unsafe { GetLocalTime() };
            println!("{:02}:{:02}:{:02}.{:03} {}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, if now.is_empty() { "nobody".into() } else { now.join(" | ") });
            last = Some(now);
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}
