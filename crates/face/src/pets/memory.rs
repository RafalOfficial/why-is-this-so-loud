//! What was a moment ago. Ears and tail come later than the head, and nobody jumps from one way to sit into another.
use super::{Doing, Mood, Pose, Wears, Who};
use std::{cell::RefCell, mem::discriminant};

const LONG: usize = 24;

/// Every animal on the screen has its own clock, and so its own memory.
struct Track {
    who: Who,
    t: f32,
    nods: [(f32, f32); LONG],
    at: usize,
    music: f32,
    doing: Doing,
    mood: Mood,
    /// Since when it does that and feels like that, and when it woke up.
    since: (f32, f32),
    woke: f32,
    settled: f32,
    wears: Wears,
    left: bool,
}
thread_local!(static ALL: RefCell<Vec<Track>> = const { RefCell::new(vec![]) });

pub struct Memory {
    nods: [(f32, f32); LONG],
    t: f32,
    nod: f32,
    /// Its head has gone with the music within the last second.
    pub music: bool,
    /// Seconds since the mood changed. Long ago, if nobody knows.
    pub mood: f32,
    /// Seconds since it woke up.
    pub awake: f32,
    /// 0 = it sits as always, 1 = it has made itself comfortable. On the way it's something in between.
    pub settled: f32,
}

impl Memory {
    /// `settle` = it's on its way to be comfortable.
    pub fn of(who: Who, p: &Pose, settle: bool) -> Memory {
        const EVER: f32 = -99.0;
        let to = settle as i32 as f32;
        ALL.with_borrow_mut(|all| {
            // Two of them can go by the same clock. The one that looks most like this one is the one.
            let other = |k: &Track| (discriminant(&k.doing) != discriminant(&p.doing)) as u8 + (k.mood != p.mood) as u8 + (k.wears != p.wears) as u8 * 2 + (k.left != p.left) as u8 * 2;
            let near = |k: &Track| k.who == who && (0.0..1.2).contains(&(p.t - k.t)) && (p.t > k.t || other(k) == 0);
            let i = (0..all.len()).filter(|i| near(&all[*i])).min_by(|a, b| other(&all[*a]).cmp(&other(&all[*b])).then(all[*b].t.total_cmp(&all[*a].t)));
            let i = i.unwrap_or_else(|| {
                if all.len() > 7 {
                    all.remove(0);
                }
                all.push(Track { who, t: p.t, nods: [(p.t, p.nod); LONG], at: 0, music: EVER, doing: p.doing, mood: p.mood, since: (EVER, EVER), woke: EVER, settled: to, wears: p.wears, left: p.left });
                all.len() - 1
            });
            let k = &mut all[i];
            let dt = p.t - k.t;
            if dt > 0.0 {
                k.at = (k.at + 1) % LONG;
                k.nods[k.at] = (p.t, p.nod);
            }
            k.t = p.t;
            if p.nod > 0.3 {
                k.music = p.t;
            }
            if discriminant(&k.doing) != discriminant(&p.doing) {
                if matches!(k.doing, Doing::Sleep(s) if s > 1.0) && matches!(p.doing, Doing::Sit | Doing::Quiet(_)) {
                    k.woke = p.t;
                }
                k.since.0 = p.t;
            }
            if k.mood != p.mood && !matches!((k.mood, p.mood), (Mood::Blink, Mood::Calm) | (Mood::Calm, Mood::Blink)) {
                k.since.1 = p.t;
            }
            (k.doing, k.mood, k.wears, k.left) = (p.doing, p.mood, p.wears, p.left);
            // It takes its time to settle, and it's up again quickly.
            k.settled = if p.t <= 0.0 { to } else if to > k.settled { (k.settled + dt / 1.1).min(to) } else { (k.settled - dt / 0.5).max(to) };
            Memory { nods: k.nods, t: p.t, nod: p.nod, music: p.t - k.music < 1.0, mood: p.t - k.since.1, awake: p.t - k.woke, settled: k.settled }
        })
    }
    /// How low the head was `ago` seconds before now.
    pub fn nod(&self, ago: f32) -> f32 {
        let when = self.t - ago;
        self.nods.iter().filter(|n| n.0 <= when).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(self.nod, |n| n.1)
    }
}
