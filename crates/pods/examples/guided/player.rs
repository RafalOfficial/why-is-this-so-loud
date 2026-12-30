//! What the players do, through Windows' media controls. Only a number for each, no names and no titles. Has a thread of its own, because a
//! frozen player can hold up these calls for seconds.
use crate::note;
use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};

#[derive(Clone, Copy, Debug)]
pub enum Order {
    Pause,
    Play,
}
/// Our own one, see `nudge`.
pub const OURS: &str = "pods.guided.test";

static PLAYS: AtomicBool = AtomicBool::new(false);
static STOPPED: Mutex<Option<Instant>> = Mutex::new(None);
static ORDERS: OnceLock<Sender<Order>> = OnceLock::new();

pub fn plays() -> bool {
    PLAYS.load(Relaxed)
}
/// When the music last stopped.
pub fn stopped() -> Option<Instant> {
    *STOPPED.lock().unwrap_or_else(|e| e.into_inner())
}
/// Also used by the made-up player.
pub fn now_plays(on: bool) {
    if PLAYS.swap(on, Relaxed) && !on {
        *STOPPED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
}
pub fn order(o: Order) {
    note("player", &format!("is told: {o:?}"));
    match ORDERS.get() {
        Some(tx) => drop(tx.send(o)),
        None => crate::pretend::order(o),
    }
}
pub fn start() {
    let (tx, rx) = channel();
    let _ = ORDERS.set(tx);
    std::thread::spawn(move || run(&rx));
}

fn run(rx: &Receiver<Order>) {
    base::win::com();
    let m = loop {
        match Manager::RequestAsync().and_then(|r| r.join()) {
            Ok(m) => break m,
            Err(e) => note("broken", &format!("players: {}", e.message())),
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    // Every program that was seen, whether it plays, and the one that played last.
    let (mut known, mut mine): (Vec<(String, bool)>, Option<String>) = (vec![], None);
    loop {
        let all: Vec<(Session, String)> = m.GetSessions().map(|l| l.into_iter().filter_map(|s| s.SourceAppUserModelId().ok().map(|a| (s, a.to_string()))).filter(|(_, a)| a != OURS).collect()).unwrap_or_default();
        let playing: Vec<bool> = all.iter().map(|(s, _)| s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)).collect();
        for app in all.iter().map(|x| &x.1) {
            if !known.iter().any(|k| k.0 == *app) {
                known.push((app.clone(), false));
            }
        }
        for (n, k) in known.iter_mut().enumerate() {
            // One program can have several.
            let now = all.iter().zip(&playing).any(|((_, a), p)| *a == k.0 && *p);
            if now != k.1 {
                k.1 = now;
                note("player", &format!("{} {}", n + 1, if now { "plays" } else { "paused" }));
            }
            if now {
                mine = Some(k.0.clone());
            }
        }
        now_plays(playing.contains(&true));
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(o) => {
                for ((s, a), p) in all.iter().zip(&playing) {
                    let r = match o {
                        Order::Pause if *p => s.TryPauseAsync(),
                        Order::Play if !playing.contains(&true) && Some(a) == mine.as_ref() => s.TryPlayAsync(),
                        _ => continue,
                    };
                    note("player", &format!("said {:?}", r.and_then(|r| r.join()).map_err(|e| e.code().0)));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
