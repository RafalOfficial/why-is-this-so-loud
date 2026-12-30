//! Random evenings on paper: programs, processes, crashes, hands and voice programs, against a small model of what Windows does with
//! sliders. In the morning every slider has to be where its person had it.
use super::{tests::*, *};

#[test]
fn random_evenings_on_paper() {
    let _one = alone();
    for seed in 0..std::env::var("EVENINGS").ok().and_then(|e| e.parse().ok()).unwrap_or(400) {
        if let Err(e) = Paper::evening(seed) {
            panic!("evening {seed}: {e}");
        }
    }
}
struct Dice(u64);
impl Dice {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
    fn pick<T: Copy>(&mut self, x: &[T]) -> T {
        x[self.next(x.len())]
    }
}
/// One process with a sound.
struct Proc {
    exe: usize,
    id: String,
    now: f32,
    /// Ms since it last moved.
    stood: u32,
    ours: Option<(Slot, Own)>,
    /// What the voice program has found here, and gives back later.
    found: Option<f32>,
}
struct Paper {
    dice: Dice,
    keep: Option<Arc<Keep>>,
    all: Vec<Proc>,
    /// By program: what the person has, all they ever had, and what Windows gives the next process.
    own: [f32; 3],
    had: [Vec<f32>; 3],
    next: [f32; 3],
    pid: u32,
    held: bool,
    /// Somebody talked, or we were killed. Then a program that was closed is right only when it has run beside us once more.
    rough: bool,
    did: Vec<String>,
}
impl Paper {
    fn evening(seed: u64) -> Result<(), String> {
        let mut dice = Dice(seed.wrapping_mul(0x9E3779B97F4A7C15));
        let own = [0; 3].map(|_| dice.pick(&[1.0, 0.8, 0.35, 0.614125]));
        let mut p = Paper { dice, keep: None, all: vec![], own, had: own.map(|o| vec![o]), next: own, pid: 0, held: false, rough: false, did: vec![] };
        drop(keep());
        let _ = std::fs::remove_file(now_file());
        for _ in 0..40 {
            p.step();
        }
        let bad = p.morning();
        if bad.is_empty() { Ok(()) } else { Err(format!("{} (it was: {})", bad.join("; "), p.did.join(", "))) }
    }
    fn say(&mut self, what: String) {
        self.did.push(what);
    }
    /// Time goes by for Windows and for the notes.
    fn wait(&mut self, ms: u32) {
        for p in &mut self.all {
            p.stood += ms;
            if p.stood >= 5000 {
                self.next[p.exe] = p.now;
            }
        }
        if let Some(k) = &self.keep {
            for r in (0..SLOTS).map(|i| k.map.raw(i)).filter(|r| r.state.load(Relaxed) != FREE) {
                r.moved.fetch_sub(ms, Relaxed);
                r.held_at.fetch_sub(ms, Relaxed);
            }
        }
    }
    /// We move it, as `Slider::set` does.
    fn set(&mut self, i: usize, v: f32) {
        let p = &mut self.all[i];
        if let (Some(k), Some((s, _))) = (&self.keep, p.ours) {
            k.moving(s, recognizable(v));
            (p.now, p.stood) = (recognizable(v), 0);
        }
    }
    /// On its way to a new place it makes many steps.
    fn glide(&mut self, i: usize) {
        let (from, to) = (self.all[i].now, self.dice.pick(&[0.08, 0.17, 0.2, 0.3162, 0.45, 0.71, 0.0032]));
        let steps = self.dice.pick(&[1, 4, 25]);
        for n in 1..=steps {
            self.set(i, from + (to - from) * n as f32 / steps as f32);
        }
    }
    fn adopt(&mut self, i: usize) {
        let (Some(k), p) = (&self.keep, &mut self.all[i]) else { return };
        p.ours = k.adopt(&p.id, own(p.now));
        self.glide(i);
    }
    /// As `Slider::give_back` does it.
    fn give_back(k: &Keep, p: &mut Proc) {
        let Some((s, own)) = p.ours.take() else { return };
        if k.is_ours(s, p.now) {
            (p.now, p.stood) = (own.volume, 0);
        } else if k.is_held(s) {
            return k.gone(s);
        }
        k.done(s);
    }
    fn start(&mut self, exe: usize) {
        self.pid += 1;
        let id = name("one", &format!("pretend-{exe}.exe"), self.pid);
        self.say(format!("start {exe} at {}", self.next[exe]));
        self.all.push(Proc { exe, id, now: self.next[exe], stood: 0, ours: None, found: None });
        self.adopt(self.all.len() - 1);
    }
    fn end(&mut self, i: usize) {
        let mut p = self.all.remove(i);
        self.say(format!("end {}", p.exe));
        self.next[p.exe] = p.now;
        if let Some(k) = self.keep.clone() {
            Self::give_back(&k, &mut p);
            self.next[p.exe] = p.now;
        }
        // The voice program still has it open, and what it writes counts.
        if let Some(f) = p.found.filter(|_| self.dice.next(2) == 0) {
            self.next[p.exe] = f;
        }
    }
    fn begin(&mut self) {
        self.say("we begin".into());
        self.keep = Some(keep());
        (0..self.all.len()).for_each(|i| self.adopt(i));
    }
    fn quit(&mut self) {
        self.say("we quit".into());
        if let Some(k) = self.keep.take() {
            self.all.iter_mut().for_each(|p| Self::give_back(&k, p));
        }
    }
    /// Sometimes between the note and the change. Then the one who cleans up comes, or not.
    fn kill(&mut self) {
        self.say("we are killed".into());
        self.rough = true;
        if self.dice.next(3) == 0
            && let (Some(k), Some((s, _))) = (&self.keep, self.all.first().and_then(|p| p.ours))
        {
            k.moving(s, recognizable(0.1234));
        }
        self.keep = None;
        self.all.iter_mut().for_each(|p| p.ours = None);
        if self.dice.next(2) == 0 {
            self.clean_up();
        }
    }
    /// As `put_back` does it, right after a crash or while a voice program still holds something.
    fn clean_up(&mut self) {
        self.say("somebody cleans up".into());
        let k = keep();
        for p in &mut self.all {
            if k.left_behind(&p.id, p.now) {
                p.ours = k.adopt(&p.id, own(p.now));
                Self::give_back(&k, p);
            }
        }
    }
    /// The person moves a slider in a mixer, to somewhere new or back to where it was.
    fn hand(&mut self, i: usize) {
        let exe = self.all[i].exe;
        let v = if self.dice.next(2) == 0 {
            let h = self.had[exe].clone();
            self.dice.pick(&h)
        } else {
            (15 + self.dice.next(80)) as f32 / 100.0
        };
        self.say(format!("hand {exe} to {v}"));
        self.own[exe] = v;
        self.had[exe].push(v);
        // Both processes have one slider in a mixer.
        for p in self.all.iter_mut().filter(|p| p.exe == exe) {
            (p.now, p.stood) = (v, 0);
            if let (Some(k), Some((s, own))) = (&self.keep, &mut p.ours) {
                own.volume = v;
                k.person_set(*s, v);
            }
        }
        self.wait(6000);
    }
    fn talk(&mut self) {
        (self.held, self.rough) = (!self.held, true);
        let share = self.dice.pick(&[0.1, 0.2, 0.5]);
        // Nobody could tell a whole percent from a hand.
        let down = |v: f32| v * share + if whole_percent(v * share) { 0.0003 } else { 0.0 };
        self.say(if self.held { format!("somebody talks, down to {share}") } else { "they stop".into() });
        for p in &mut self.all {
            let to = if self.held {
                down(p.now)
            } else if let Some(f) = p.found {
                f
            } else {
                continue;
            };
            p.found = self.held.then_some(p.now);
            (p.now, p.stood) = (to, 0);
            if let (Some(k), Some((s, own))) = (&self.keep, &mut p.ours) {
                if self.held {
                    k.held(*s, Some(to));
                } else if k.is_held(*s) {
                    k.held(*s, None);
                } else if let Some(v) = k.somebody_set(*s, to) {
                    own.volume = v;
                }
            }
        }
    }
    fn step(&mut self) {
        let i = if self.all.is_empty() { 0 } else { self.dice.next(self.all.len()) };
        let (some, on) = (!self.all.is_empty(), self.keep.is_some());
        match self.dice.next(16) {
            0..4 if self.all.len() < 5 => {
                let exe = self.dice.next(3);
                self.start(exe);
            }
            4 | 5 if some => self.end(i),
            6 if some && !self.held => self.hand(i),
            7 | 8 if !on => self.begin(),
            7 if on => self.quit(),
            8 if on => self.kill(),
            9 | 10 if some && on && !self.held => self.glide(i),
            9 if !on => self.clean_up(),
            // What a voice program does to programs that come and go while we aren't there, nobody can know.
            11 | 12 if some && on || self.held => self.talk(),
            _ => {
                // Nobody talks for ten minutes without a pause.
                let ms = self.dice.pick(&[50, 1000, 3000, 6000, 700_000]);
                self.wait(if self.held { ms.min(6000) } else { ms });
            }
        }
    }
    fn morning(&mut self) -> Vec<String> {
        if self.held {
            self.talk();
        }
        if self.keep.is_none() {
            self.begin();
        }
        if self.rough {
            (0..3).for_each(|exe| self.start(exe));
        }
        self.wait(3000);
        self.quit();
        let mut bad: Vec<String> = self.all.iter().filter(|p| !same(p.now, self.own[p.exe])).map(|p| format!("{} is left at {} instead of {}", p.exe, p.now, self.own[p.exe])).collect();
        while !self.all.is_empty() {
            self.end(0);
        }
        bad.extend((0..3).filter(|e| !same(self.next[*e], self.own[*e])).map(|e| format!("{e} starts next at {} instead of {}", self.next[e], self.own[e])));
        bad
    }
}
