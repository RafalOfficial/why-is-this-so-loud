//! When to pause, what to remember, and when going on is right. No Windows in here: the time comes from outside and what has to be
//! done goes out as [`Do`].
//!
//! We pause every player that plays and remember exactly those. We go on with exactly those, unless too much time has passed or the
//! person has started, stopped or skipped something meanwhile: then it's theirs again, all of it.
use std::time::Duration;

/// Time since the part started.
pub type At = Duration;
/// A player, by a number that is never used twice.
pub type Id = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Playing,
    /// Between two songs, or loading.
    Changing,
    Paused,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Pause(Id),
    Play(Id),
    /// Like `Play`, but its title has changed since our pause. That's fine for a radio station, which has no length. Look once more: if it
    /// has one now, it's something else, for example another tab.
    PlayStream(Id),
    /// Report: so many are paused by us right now and wait for us. Comes after every pause, also with 0, and again when a slow
    /// player joins later.
    DidPause(usize),
    /// Report: so many go on because of us.
    DidPlay(usize),
}

/// After our pause a player needs a moment: its state flickers, a song that was just changing arrives. What its state does in this
/// time isn't the person. A new title is, also now: somebody closes the page, and its controls move to another one.
const SETTLE: Duration = Duration::from_millis(2000);
/// Firefox closes its controls after a minute in pause, others say "stopped" before they quit. Only a player that is stopped and
/// still there after this time was stopped by the person.
const STOPPED: Duration = Duration::from_millis(1500);
/// A player that hasn't answered by then doesn't hold up the report. Frozen ones take 10 s to fail.
const ANSWER: Duration = Duration::from_millis(1000);

/// How long a player may take to carry out a pause that it has accepted.
const OWED: Duration = Duration::from_millis(5000);

/// The buds tell one to four seconds late that they are out. What has stopped since then stopped because of that.
const SQUEEZE: Duration = Duration::from_millis(5000);

/// The news that was held up by a frozen player needs a moment to arrive.
const STALE: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Pause,
    Play,
}

#[derive(Clone, Copy, Debug)]
struct Ours {
    /// When we asked. The minutes count from here.
    since: At,
    /// When it said yes.
    answer: At,
    /// It was seen not playing since then, so it did what we asked.
    obeyed: bool,
    /// The first moment is over, so from now on every "playing" is the person.
    settled: bool,
    /// What it played when we asked. `None` = it was just changing, or we didn't know yet, so this comes when it has settled.
    title: Option<u64>,
    /// It went from paused to stopped later on.
    stopped: Option<At>,
}

#[derive(Clone, Debug)]
struct One {
    id: Id,
    doing: Doing,
    /// The last thing it did that wasn't `Changing`.
    really: Doing,
    title: u64,
    live: bool,
    ours: Option<Ours>,
    /// A question that isn't answered yet, and when it was asked. A player gets the next one only after it has answered.
    asked: Option<(Ask, At)>,
    /// What it played when we last asked it to pause, see `Ours::title`.
    paused: Option<u64>,
    next: Option<Ask>,
    /// The person did something, so the answer to our pause doesn't make it ours any more.
    void: bool,
    /// It agreed to play at this time. Some players take a while until they also say that they do.
    agreed: Option<At>,
    /// We asked it to play before it had carried out our pause. Windows drops such a "play", so when the pause comes after all,
    /// ask once more. It can't be the person: the player hadn't paused yet.
    owes: Option<At>,
    /// It was paused at this time, and not by us.
    ended: Option<At>,
}
impl One {
    fn ask_to_pause(&mut self, now: At) {
        self.asked = Some((Ask::Pause, now));
        self.paused = (self.doing != Doing::Changing && self.title != 0).then_some(self.title);
    }
    fn sounds(&self, now: At) -> bool {
        self.doing == Doing::Playing || self.doing == Doing::Changing && self.really == Doing::Playing || self.agreed.is_some_and(|t| now.saturating_sub(t) < SETTLE)
    }
}

/// Counts the answers for one report.
#[derive(Clone, Debug)]
struct Round {
    what: Ask,
    waiting: Vec<Id>,
    ok: usize,
    until: At,
}

#[derive(Debug, Default)]
pub struct Rules {
    /// Until then a player that "still plays" may just not have been able to tell us.
    stale: At,
    all: Vec<One>,
    rounds: Vec<Round>,
    out: Vec<Do>,
}

impl Rules {
    /// What has to be done now. Ask after every call.
    pub fn take(&mut self) -> Vec<Do> {
        std::mem::take(&mut self.out)
    }
    /// When [`Rules::tick`] has to be called next, even if nothing happens.
    pub fn wake(&self) -> Option<At> {
        self.rounds.iter().map(|r| r.until).min()
    }
    pub fn tick(&mut self, now: At) {
        self.settle(now);
        self.close_rounds(now);
    }
    /// Some player is frozen, and with it Windows' news about all the others. See `players`.
    pub fn stuck(&mut self, now: At) {
        self.stale = now + STALE;
    }
    /// How many players wait for us to go on.
    pub fn holding(&self) -> usize {
        self.all.iter().filter(|o| o.ours.is_some()).count()
    }

    /// Read afresh because of [`Rules::pause`], not told: the player plays although we thought it didn't. That is no news from the
    /// person, we just hadn't heard.
    pub fn correct(&mut self, now: At, id: Id) {
        if let Some(o) = self.all.iter_mut().find(|o| o.id == id && o.ours.is_none() && o.asked.is_none()) {
            (o.doing, o.really) = (Doing::Playing, Doing::Playing);
            self.pause_one(now, id);
        }
    }
    /// Makes a player known without taking it for news.
    pub fn see_first(&mut self, now: At, id: Id, title: u64, live: bool) {
        if !self.all.iter().any(|o| o.id == id) {
            self.see(now, id, Doing::Paused, title, live);
        }
    }
    /// Only its title has changed.
    pub fn titled(&mut self, now: At, id: Id, title: u64) {
        if let Some((d, l)) = self.all.iter().find(|o| o.id == id).map(|o| (o.doing, o.live)) {
            self.see(now, id, d, title, l);
        }
    }
    /// The newest state of a player. `title` stands for title and artist, 0 = not known yet. `live` = it has no length, like a radio station: its title
    /// changes by itself.
    pub fn see(&mut self, now: At, id: Id, doing: Doing, title: u64, live: bool) {
        self.settle(now);
        let holding = self.all.iter().any(|o| o.ours.is_some() || matches!(o.asked, Some((Ask::Pause, _))));
        let (one, new) = match self.all.iter().position(|o| o.id == id) {
            Some(i) => (&mut self.all[i], false),
            None => {
                self.all.push(One { id, doing, really: doing, title, live, ours: None, asked: None, paused: None, next: None, void: false, agreed: None, owes: None, ended: None });
                (self.all.last_mut().unwrap(), true)
            }
        };
        let (before, really) = (one.doing, one.really);
        (one.doing, one.title, one.live) = (doing, title, live);
        if doing != Doing::Changing {
            one.really = doing;
        }
        match doing {
            Doing::Playing => one.ended = None,
            Doing::Paused if really == Doing::Playing && one.ours.is_none() && one.asked.is_none() => one.ended = Some(now),
            _ => {}
        }
        if doing == Doing::Playing {
            // It has gone on. A pause that comes now is the person's.
            one.owes = None;
        }
        if matches!(doing, Doing::Paused | Doing::Stopped) && one.owes.take().is_some_and(|t| now.saturating_sub(t) < OWED) {
            if one.asked.is_some() {
                one.next = Some(Ask::Play);
            } else {
                one.asked = Some((Ask::Play, now));
                self.out.push(Do::Play(id));
            }
            return;
        }
        if !holding {
            return;
        }
        let started = doing == Doing::Playing && (new || really != Doing::Playing);
        let person = match &mut one.ours {
            Some(o) => {
                o.obeyed |= matches!(doing, Doing::Paused | Doing::Stopped);
                if o.settled {
                    match (before, doing) {
                        (Doing::Stopped, Doing::Stopped) => {}
                        (_, Doing::Stopped) => o.stopped = Some(now),
                        _ => o.stopped = None,
                    }
                }
                started && o.settled || !live && o.title.is_some_and(|t| t != title)
            }
            // One that goes on because of us is no person, even if another player still owes us an answer.
            None => started && one.asked.is_none() && !one.agreed.is_some_and(|t| now.saturating_sub(t) < SETTLE),
        };
        if person {
            self.forget();
        }
    }
    /// The player quit, or the page was closed. That says nothing about the others.
    pub fn gone(&mut self, now: At, id: Id) {
        self.settle(now);
        self.all.retain(|o| o.id != id);
        for r in &mut self.rounds {
            r.waiting.retain(|w| *w != id);
        }
        self.close_rounds(now);
    }

    /// A bud came out. Whoever pulls it out easily squeezes its stem, and that's a pause button. So what has just been paused counts as
    /// paused by us, or it would stay silent when the bud is back in. Comes right before [`Rules::pause`].
    pub fn squeezed(&mut self, now: At) {
        self.settle(now);
        for o in self.all.iter_mut().filter(|o| o.really == Doing::Paused && o.ours.is_none() && o.asked.is_none()) {
            if o.ended.is_some_and(|t| now.saturating_sub(t) < SQUEEZE) {
                o.ours = Some(Ours { since: now, answer: now, obeyed: true, settled: true, title: (o.title != 0).then_some(o.title), stopped: None });
            }
        }
    }
    /// Pause everything that plays.
    pub fn pause(&mut self, now: At) {
        self.settle(now);
        let mut waiting = vec![];
        for o in &mut self.all {
            (o.void, o.owes) = (false, None);
            match o.asked {
                // It is about to go on because of us: pause it right after its answer.
                Some((Ask::Play, _)) => {
                    o.next = Some(Ask::Pause);
                    waiting.push(o.id);
                }
                Some((Ask::Pause, _)) => o.next = None,
                None if o.sounds(now) => {
                    o.ask_to_pause(now);
                    waiting.push(o.id);
                    self.out.push(Do::Pause(o.id));
                }
                None => {}
            }
        }
        if waiting.is_empty() && !self.rounds.iter().any(|r| r.what == Ask::Pause) {
            self.out.push(Do::DidPause(self.holding()));
        }
        self.open_round(now, Ask::Pause, waiting);
    }
    /// One that was found a moment after [`Rules::pause`].
    pub fn pause_one(&mut self, now: At, id: Id) {
        if let Some(o) = self.all.iter_mut().find(|o| o.id == id && o.asked.is_none()) {
            (o.void, o.owes) = (false, None);
            o.ask_to_pause(now);
            self.out.push(Do::Pause(id));
            self.open_round(now, Ask::Pause, vec![id]);
        }
    }
    /// An old player can be heard although we hold it. Nobody tells us anything about those, so this is how we notice that the person
    /// plays on.
    pub fn heard(&mut self, id: Id) {
        if self.holds(id) {
            self.forget();
        }
    }
    pub fn holds(&self, id: Id) -> bool {
        self.all.iter().any(|o| o.id == id && o.ours.is_some())
    }
    /// It has been asked to pause and hasn't answered yet.
    pub fn pausing(&self, id: Id) -> bool {
        self.all.iter().any(|o| o.id == id && matches!(o.asked, Some((Ask::Pause, _))))
    }
    /// Go on with what we paused, at most `limit` after we did.
    pub fn resume(&mut self, now: At, limit: Duration) {
        self.settle(now);
        let mut waiting = vec![];
        for o in &mut self.all {
            if o.asked.is_some_and(|(a, _)| a == Ask::Pause) && !o.void && !limit.is_zero() {
                o.next = Some(Ask::Play);
            } else if let Some(p) = o.ours.take()
                && !limit.is_zero()
                && now.saturating_sub(p.since) <= limit
            {
                o.asked = Some((Ask::Play, now));
                o.owes = (!p.obeyed).then_some(now);
                waiting.push(o.id);
                self.out.push(if p.title.is_some_and(|t| t != o.title) { Do::PlayStream(o.id) } else { Do::Play(o.id) });
            }
        }
        self.open_round(now, Ask::Play, waiting);
    }
    /// Our pause isn't ours any more: the person used a button, the sound goes somewhere else, …
    pub fn forget(&mut self) {
        for o in &mut self.all {
            (o.ours, o.owes) = (None, None);
            o.void = o.asked.is_some_and(|(a, _)| a == Ask::Pause);
            if o.next == Some(Ask::Play) {
                o.next = None;
            }
        }
    }
    /// A player answered the last question, or Windows gave up on it.
    pub fn answered(&mut self, now: At, id: Id, ok: bool) {
        self.settle(now);
        let Some(o) = self.all.iter_mut().find(|o| o.id == id) else { return };
        let Some((what, since)) = o.asked.take() else { return };
        let next = o.next.take();
        // Between the question and the answer it may have moved on to something else.
        let other = !o.live && o.paused.is_some_and(|t| t != o.title);
        if ok && what == Ask::Pause && !o.void && !other {
            o.ours = Some(Ours { since, answer: now, obeyed: matches!(o.doing, Doing::Paused | Doing::Stopped), settled: false, title: o.paused, stopped: None });
        }
        o.void = false;
        o.agreed = (ok && what == Ask::Play).then_some(now);
        match next {
            Some(Ask::Play) if what == Ask::Play => {
                o.asked = Some((Ask::Play, now));
                self.out.push(Do::Play(id));
            }
            Some(Ask::Play) => {
                if let Some(p) = o.ours.take() {
                    o.asked = Some((Ask::Play, now));
                    o.owes = (!p.obeyed).then_some(now);
                    self.out.push(Do::Play(id));
                    self.open_round(now, Ask::Play, vec![id]);
                }
            }
            Some(Ask::Pause) if o.sounds(now) => {
                o.ask_to_pause(now);
                self.out.push(Do::Pause(id));
            }
            // It didn't start after all, so there is nothing to pause.
            Some(Ask::Pause) => self.rounds.iter_mut().filter(|r| r.what == Ask::Pause).for_each(|r| r.waiting.retain(|w| *w != id)),
            None => {}
        }
        let mut counted = false;
        for r in self.rounds.iter_mut().filter(|r| r.what == what) {
            let n = r.waiting.len();
            r.waiting.retain(|w| *w != id);
            r.ok += (ok && r.waiting.len() < n) as usize;
            counted |= r.waiting.len() < n;
        }
        if !counted && what == Ask::Pause && self.all.iter().any(|o| o.id == id && o.ours.is_some()) {
            self.out.push(Do::DidPause(self.holding()));
        }
        self.close_rounds(now);
    }

    /// Looks at players whose settling time is over, before anything new counts.
    fn settle(&mut self, now: At) {
        let (mut person, stale) = (false, now < self.stale);
        for o in &mut self.all {
            let Some(p) = &mut o.ours else { continue };
            if !p.settled && now.saturating_sub(p.answer) >= SETTLE {
                if o.really == Doing::Playing && stale {
                    continue;
                }
                if o.really == Doing::Playing {
                    // Either it never listened, then only this one isn't ours. Or it was paused and somebody pressed play.
                    person |= p.obeyed;
                    o.ours = None;
                } else {
                    p.settled = true;
                    p.title.get_or_insert(o.title);
                }
            } else if p.stopped.is_some_and(|t| now.saturating_sub(t) >= STOPPED) {
                person = true;
            }
        }
        if person {
            self.forget();
        }
    }
    fn open_round(&mut self, now: At, what: Ask, waiting: Vec<Id>) {
        if !waiting.is_empty() {
            self.rounds.push(Round { what, waiting, ok: 0, until: now + ANSWER });
        }
    }
    fn close_rounds(&mut self, now: At) {
        let (holding, out) = (self.holding(), &mut self.out);
        self.rounds.retain(|r| {
            let over = r.waiting.is_empty() || now >= r.until;
            match r.what {
                Ask::Pause if over => out.push(Do::DidPause(holding)),
                Ask::Play if over && r.ok > 0 => out.push(Do::DidPlay(r.ok)),
                _ => {}
            }
            !over
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Do::*, Doing::*, *};
    const FIVE: Duration = Duration::from_secs(300);
    fn ms(n: u64) -> At {
        Duration::from_millis(n)
    }
    /// Made-up players that do what they are told, unless a test says otherwise. Their title is their number.
    #[derive(Default)]
    struct World {
        r: Rules,
        now: u64,
        done: Vec<Do>,
    }
    impl World {
        fn with(players: &[(Id, Doing)]) -> World {
            let mut w = World::default();
            for (id, d) in players {
                w.r.see(ms(0), *id, *d, *id, false);
            }
            w.at(1000)
        }
        fn at(mut self, t: u64) -> World {
            self.now = t;
            self.r.tick(ms(t));
            self.done.extend(self.r.take());
            self
        }
        fn is(mut self, id: Id, d: Doing) -> World {
            let title = self.r.all.iter().find(|o| o.id == id).map_or(id, |o| o.title);
            self.r.see(ms(self.now), id, d, title, false);
            self
        }
        /// Asked for something, these players answer at once and do it. The others never answer.
        fn obey(mut self, who: &[Id]) -> World {
            loop {
                let new = self.r.take();
                if new.is_empty() {
                    return self;
                }
                for d in new {
                    self.done.push(d);
                    match d {
                        Pause(id) | Play(id) | PlayStream(id) if who.contains(&id) => {
                            self.r.answered(ms(self.now), id, true);
                            self = self.is(id, if matches!(d, Pause(_)) { Paused } else { Playing });
                        }
                        _ => {}
                    }
                }
            }
        }
        fn pause(mut self, who: &[Id]) -> World {
            self.r.pause(ms(self.now));
            self.obey(who)
        }
        fn resume(mut self, who: &[Id]) -> World {
            self.r.resume(ms(self.now), FIVE);
            self.obey(who)
        }
        /// What happened since the last look.
        #[track_caller]
        fn did(mut self, want: &[Do]) -> World {
            self.done.extend(self.r.take());
            assert_eq!(std::mem::take(&mut self.done), want);
            self
        }
    }

    #[test]
    fn two_players_at_once_and_only_those_go_on() {
        World::with(&[(1, Playing), (2, Paused), (3, Playing), (4, Stopped)])
            .pause(&[1, 3])
            .did(&[Pause(1), Pause(3), DidPause(2)])
            .at(30_000)
            .resume(&[1, 3])
            .did(&[Play(1), Play(3), DidPlay(2)])
            .at(40_000)
            .resume(&[1, 3])
            .did(&[]);
    }
    #[test]
    fn a_squeezed_stem_pauses_before_we_know_that_the_bud_is_out() {
        // As measured with AirPods Pro 3: paused 1.7 s before the bud said that it is out, another time 3.4 s.
        let out = |mut w: World| {
            w.r.squeezed(ms(w.now));
            w.pause(&[1])
        };
        let paused = || World::with(&[(1, Playing), (2, Paused)]).at(5000).is(1, Paused);
        out(paused().at(6700)).did(&[DidPause(1)]).at(30_000).resume(&[1]).did(&[Play(1), DidPlay(1)]);
        // Paused long before, or for another reason than a bud: that was the person.
        out(paused().at(10_100)).did(&[DidPause(0)]).at(30_000).resume(&[1]).did(&[]);
        paused().at(6700).pause(&[1]).did(&[DidPause(0)]).at(30_000).resume(&[1]).did(&[]);
        // Somebody plays on with one bud, and stops later: theirs again.
        out(paused().at(6700)).did(&[DidPause(1)]).at(10_000).is(1, Playing).at(20_000).is(1, Paused).at(30_000).resume(&[1]).did(&[]);
        // Too late, or another song meanwhile.
        out(paused().at(6700)).did(&[DidPause(1)]).at(400_000).resume(&[1]).did(&[]);
    }
    #[test]
    fn the_person_presses_play_in_between() {
        let w = World::with(&[(1, Playing), (3, Playing)]).pause(&[1, 3]).did(&[Pause(1), Pause(3), DidPause(2)]).at(10_000).is(1, Playing);
        assert_eq!(w.r.holding(), 0);
        w.at(20_000).resume(&[1, 3]).did(&[]);
    }
    #[test]
    fn the_person_starts_something_else() {
        World::with(&[(1, Playing), (2, Paused)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(10_000).is(2, Playing).at(11_000).is(2, Paused).resume(&[1, 2]).did(&[]);
        // The same with a player that wasn't there before, right after our pause.
        World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(1200).is(9, Playing).at(10_000).resume(&[1]).did(&[]);
    }
    #[test]
    fn a_paused_player_that_appears_or_moves_nothing_changes_nothing() {
        World::with(&[(1, Playing), (2, Paused)])
            .pause(&[1])
            .did(&[Pause(1), DidPause(1)])
            .at(10_000)
            .is(7, Paused)
            .is(2, Changing)
            .is(2, Paused)
            .is(1, Paused)
            .resume(&[1])
            .did(&[Play(1), DidPlay(1)]);
    }
    #[test]
    fn a_player_quits() {
        let mut w = World::with(&[(1, Playing), (3, Playing)]).pause(&[1, 3]).did(&[Pause(1), Pause(3), DidPause(2)]).at(60_000);
        w.r.gone(ms(60_000), 1);
        w.resume(&[1, 3]).did(&[Play(3), DidPlay(1)]);
    }
    #[test]
    fn a_player_never_answers() {
        // Nobody waits for 3: the report comes after a second, and only 1 goes on.
        let mut w = World::with(&[(1, Playing), (3, Playing)]).pause(&[1]).did(&[Pause(1), Pause(3)]);
        assert_eq!(w.r.wake(), Some(ms(2000)));
        w = w.at(2000).did(&[DidPause(1)]);
        assert_eq!(w.r.wake(), None);
        w = w.at(8_000).resume(&[1]).did(&[Play(1), DidPlay(1)]);
        // Windows gives up on it after 10 s.
        w.r.answered(ms(11_000), 3, false);
        w.did(&[]);
    }
    #[test]
    fn a_player_that_wakes_up_late_isn_t_left_paused() {
        // The bud is back in before the frozen player has answered our pause. When it does, it goes on at once.
        let mut w = World::with(&[(3, Playing)]).pause(&[]).did(&[Pause(3)]).at(4_000).resume(&[]).did(&[DidPause(0)]);
        w.now = 7_000;
        w.r.answered(ms(7_000), 3, true);
        w.obey(&[3]).did(&[Play(3), DidPlay(1)]);
    }
    #[test]
    fn nothing_plays_or_one_joins_late() {
        // Whoever waits for silence hears at once that there is nothing to wait for.
        World::with(&[(1, Paused)]).pause(&[]).did(&[DidPause(0)]).at(9_000).resume(&[1]).did(&[]);
        // One answers after the report: it counts after all.
        let mut w = World::with(&[(1, Playing), (3, Playing)]).pause(&[1]).did(&[Pause(1), Pause(3)]).at(2_000).did(&[DidPause(1)]);
        w.now = 3_000;
        w.r.answered(ms(3_000), 3, true);
        w.is(3, Paused).did(&[DidPause(2)]).at(9_000).resume(&[1, 3]).did(&[Play(1), Play(3), DidPlay(2)]);
    }
    #[test]
    fn a_slow_player_pauses_after_we_asked_it_to_go_on() {
        // It accepts both at once and needs half a second for the pause. Windows has dropped the "play" by then.
        let mut w = World::with(&[(1, Playing)]);
        w.r.pause(ms(1000));
        w.r.answered(ms(1001), 1, true);
        w.r.resume(ms(1200), FIVE);
        w.r.answered(ms(1201), 1, true);
        let mut w = w.did(&[Pause(1), DidPause(1), Play(1), DidPlay(1)]).at(1500).is(1, Paused).did(&[Play(1)]);
        w.r.answered(ms(1501), 1, true);
        // And only once: this one is the person.
        w.at(1600).is(1, Playing).at(2500).is(1, Paused).did(&[]);
    }
    #[test]
    fn paused_by_hand_soon_after_a_quick_out_and_in() {
        let mut w = World::with(&[(1, Playing)]);
        w.r.pause(ms(1000));
        w.r.answered(ms(1010), 1, true);
        w.r.resume(ms(1600), FIVE);
        w.r.answered(ms(1610), 1, true);
        let w = w.did(&[Pause(1), DidPause(1), Play(1), DidPlay(1)]).at(1700).is(1, Playing);
        w.at(4700).is(1, Paused).did(&[]);
    }
    #[test]
    fn the_person_pauses_right_after_we_went_on() {
        World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(9_000).resume(&[1]).did(&[Play(1), DidPlay(1)]).at(9_300).is(1, Paused).did(&[]).at(12_000).resume(&[1]).did(&[]);
    }
    #[test]
    fn a_frozen_player_and_one_that_goes_on_because_of_us() {
        let mut w = World::with(&[(1, Playing), (3, Playing)]).pause(&[1]).did(&[Pause(1), Pause(3)]).at(2500).resume(&[1]).did(&[DidPause(1), Play(1), DidPlay(1)]);
        w.now = 3_000;
        w.r.answered(ms(3_000), 3, true);
        let mut w = w.did(&[Play(3)]).is(3, Paused).did(&[]);
        w.r.answered(ms(3_001), 3, true);
        w.did(&[Play(3), DidPlay(1)]);
    }
    #[test]
    fn a_frozen_player_holds_up_the_news_about_the_others() {
        // 1 pauses, but Windows can't tell us because 3 is frozen: for ten seconds it seems to play on.
        let mut w = World::with(&[(1, Playing), (3, Playing)]);
        w.r.pause(ms(1000));
        w.r.answered(ms(1001), 1, true);
        let mut w = w.did(&[Pause(1), Pause(3)]).at(2000).did(&[DidPause(1)]);
        for t in (2000..11_000).step_by(500) {
            w.r.stuck(ms(t));
            w = w.at(t);
        }
        w.r.answered(ms(11_000), 3, false);
        let w = w.at(11_100).is(1, Paused);
        assert_eq!(w.r.holding(), 1);
        w.at(12_500).resume(&[1]).did(&[Play(1), DidPlay(1)]);
    }
    #[test]
    fn a_player_we_had_not_heard_of_playing() {
        // Windows forgot to tell us that 2 plays. Reading it again at the pause shows it, and that isn't the person.
        let mut w = World::with(&[(1, Playing), (2, Paused)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(1_020);
        w.r.correct(ms(1_020), 2);
        w = w.obey(&[2]).did(&[Pause(2), DidPause(2)]);
        w.at(9_000).resume(&[1, 2]).did(&[Play(1), Play(2), DidPlay(2)]);
    }
    #[test]
    fn six_minutes_later() {
        let w = World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(1000 + 360_000).resume(&[1]).did(&[]);
        w.at(370_000).resume(&[1]).did(&[]);
        World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(1000 + 300_000).resume(&[1]).did(&[Play(1), DidPlay(1)]);
    }
    #[test]
    fn never_go_on() {
        let mut w = World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(5_000);
        w.r.resume(ms(5_000), Duration::ZERO);
        w.did(&[]).resume(&[1]).did(&[]);
    }
    #[test]
    fn out_and_in_faster_than_the_player() {
        // Out, in, out, in within a few milliseconds, the player answers only afterwards. In the end it plays.
        let mut w = World::with(&[(1, Playing)]);
        for t in [1000, 1020] {
            w.r.pause(ms(t));
            w.r.resume(ms(t + 10), FIVE);
        }
        w = w.did(&[Pause(1)]).at(1050);
        w.r.answered(ms(1050), 1, true);
        w = w.obey(&[1]).did(&[Play(1), DidPause(0), DidPlay(1)]);
        // Out, in, out: in the end it's paused, and still ours.
        w.now = 5000;
        w.r.pause(ms(5000));
        w.r.answered(ms(5001), 1, true);
        w = w.is(1, Paused);
        w.r.resume(ms(5010), FIVE);
        w.r.pause(ms(5020));
        w = w.did(&[Pause(1), DidPause(1), Play(1)]);
        w.r.answered(ms(5030), 1, true);
        w = w.obey(&[1]).did(&[Pause(1), DidPlay(1), DidPause(1)]);
        w.at(20_000).resume(&[1]).did(&[Play(1), DidPlay(1)]);
    }
    #[test]
    fn out_again_before_the_player_says_that_it_plays() {
        let mut w = World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(5_000);
        w.r.resume(ms(5_000), FIVE);
        w.r.answered(ms(5_001), 1, true);
        // It still says "paused", but in a moment it will play.
        let w = w.at(5_100).pause(&[1]).did(&[Play(1), DidPlay(1), Pause(1), DidPause(1)]);
        let w = w.at(5_200).is(1, Playing).at(5_300).is(1, Paused);
        w.at(20_000).resume(&[1]).did(&[Play(1), DidPlay(1)]);
    }
    #[test]
    fn skipped_while_paused() {
        let mut w = World::with(&[(1, Playing), (3, Playing)]).pause(&[1, 3]).did(&[Pause(1), Pause(3), DidPause(2)]).at(9_000);
        w.r.see(ms(9_000), 1, Paused, 77, false);
        w.resume(&[1, 3]).did(&[]);
    }
    #[test]
    fn a_title_that_changes_by_itself() {
        // A song that was just changing when we came, and later on a radio station.
        let mut w = World::with(&[(1, Playing), (3, Playing)]).is(1, Changing).pause(&[1, 3]).did(&[Pause(1), Pause(3), DidPause(2)]).at(1_500);
        w.r.see(ms(1_500), 1, Paused, 77, false);
        w.r.see(ms(50_000), 3, Paused, 88, true);
        w.r.see(ms(60_000), 1, Paused, 77, false);
        w.at(61_000).resume(&[1, 3]).did(&[Play(1), PlayStream(3), DidPlay(2)]);
    }
    #[test]
    fn another_tab_after_a_livestream() {
        let mut r = Rules::default();
        r.see(ms(0), 1, Playing, 5, true);
        r.pause(ms(1000));
        r.answered(ms(1001), 1, true);
        r.see(ms(1010), 1, Paused, 5, true);
        r.titled(ms(20_000), 1, 77);
        r.see(ms(20_020), 1, Paused, 77, false);
        r.resume(ms(30_000), FIVE);
        let done = r.take();
        assert!(!done.contains(&Play(1)) && !done.contains(&PlayStream(1)), "{done:?}");
    }
    #[test]
    fn the_page_is_closed_right_after_our_pause() {
        // Half a second after it, the controls belong to another tab with a video that the person paused long ago.
        let mut w = World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(1_500);
        w.r.titled(ms(1_500), 1, 77);
        w.at(9_000).resume(&[1]).did(&[]);
        // Or even before the player has answered.
        let mut w = World::with(&[(1, Playing)]);
        w.r.pause(ms(1000));
        w.r.see(ms(1005), 1, Paused, 77, false);
        w.r.answered(ms(1010), 1, true);
        w.did(&[Pause(1), DidPause(0)]).at(9_000).resume(&[1]).did(&[]);
    }
    #[test]
    fn a_player_we_have_just_met() {
        // Paused before we even knew what it plays. Its first title isn't a new one.
        let mut r = Rules::default();
        r.see(ms(1000), 1, Playing, 0, false);
        r.pause(ms(1000));
        r.answered(ms(1002), 1, true);
        r.titled(ms(1040), 1, 5);
        r.see(ms(1050), 1, Paused, 5, false);
        assert_eq!((r.take(), r.holding()), (vec![Pause(1), DidPause(1)], 1));
        r.resume(ms(9000), FIVE);
        assert_eq!(r.take(), [Play(1)]);
    }
    #[test]
    fn an_old_player_that_the_person_plays_on() {
        let mut w = World::with(&[]);
        w.r.see(ms(1000), 7, Playing, 0, true);
        w.r.pause_one(ms(1000), 7);
        w.r.answered(ms(1300), 7, true);
        w.r.see(ms(1300), 7, Paused, 0, true);
        let mut w = w.did(&[Pause(7), DidPause(1)]).at(5_000);
        // It can be heard again, then they pause it by hand. Nobody tells us that either.
        w.r.heard(7);
        w.at(20_000).resume(&[7]).did(&[]);
        // One we don't hold says nothing about the others.
        let mut w = World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(5_000);
        w.r.heard(9);
        w.resume(&[1]).did(&[Play(1), DidPlay(1)]);
    }
    #[test]
    fn stopped_by_the_person_or_as_an_answer() {
        World::with(&[(1, Playing), (3, Playing)]).pause(&[1, 3]).did(&[Pause(1), Pause(3), DidPause(2)]).at(9_000).is(1, Stopped).at(12_000).resume(&[1, 3]).did(&[]);
        // A web radio stops instead of pausing. That was us.
        World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(1_100).is(1, Stopped).at(9_000).is(1, Stopped).resume(&[1]).did(&[Play(1), DidPlay(1)]);
    }
    #[test]
    fn firefox_closes_its_controls_after_a_minute() {
        // First "stopped", then gone. That wasn't the person, so the other player goes on.
        let mut w = World::with(&[(1, Playing), (3, Playing)]).pause(&[1, 3]).did(&[Pause(1), Pause(3), DidPause(2)]).at(61_000).is(1, Stopped);
        w.r.gone(ms(61_100), 1);
        w.at(90_000).resume(&[3]).did(&[Play(3), DidPlay(1)]);
    }
    #[test]
    fn a_player_that_flickers_or_ignores_us() {
        // Paused, playing, paused within the first second: that's the player.
        World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(1_200).is(1, Playing).at(1_300).is(1, Paused).at(9_000).resume(&[1]).did(&[Play(1), DidPlay(1)]);
        // It said yes and plays on: not ours, but the other one still is.
        let mut w = World::with(&[(1, Playing), (3, Playing)]);
        w.r.pause(ms(1000));
        w.r.answered(ms(1001), 1, true);
        w.r.answered(ms(1001), 3, true);
        w = w.is(3, Paused).did(&[Pause(1), Pause(3), DidPause(2)]).at(9_000);
        assert_eq!(w.r.holding(), 1);
        w.resume(&[1, 3]).did(&[Play(3), DidPlay(1)]);
    }
    #[test]
    fn play_pressed_within_the_first_second() {
        World::with(&[(1, Playing), (3, Playing)]).pause(&[1, 3]).did(&[Pause(1), Pause(3), DidPause(2)]).at(1_500).is(1, Playing).at(9_000).is(3, Paused).resume(&[1, 3]).did(&[]);
    }
    #[test]
    fn between_two_songs() {
        // The next song would start a moment later although the bud is out.
        World::with(&[(1, Playing), (2, Paused)]).is(1, Changing).is(2, Changing).pause(&[1]).did(&[Pause(1), DidPause(1)]);
        // A player we can't pause changes songs: nobody started anything.
        let mut w = World::with(&[(1, Playing), (3, Playing)]);
        w.r.pause(ms(1000));
        w.r.answered(ms(1001), 1, false);
        w.r.answered(ms(1001), 3, true);
        w = w.is(3, Paused).did(&[Pause(1), Pause(3), DidPause(1)]).at(9_000).is(1, Changing).is(1, Playing);
        w.resume(&[3]).did(&[Play(3), DidPlay(1)]);
    }
    #[test]
    fn a_button_in_our_panel_makes_it_theirs() {
        let mut w = World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(5_000);
        w.r.forget();
        w.resume(&[1]).did(&[]);
        // Also while the player hasn't answered yet.
        let mut w = World::with(&[(1, Playing)]).pause(&[]).did(&[Pause(1)]);
        w.r.forget();
        w.r.answered(ms(1100), 1, true);
        w.did(&[DidPause(0)]).at(5_000).resume(&[1]).did(&[]);
    }
    #[test]
    fn paused_twice_counts_from_the_first_time() {
        World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(200_000).pause(&[1]).did(&[DidPause(1)]).at(250_000).resume(&[1]).did(&[Play(1), DidPlay(1)]);
        World::with(&[(1, Playing)]).pause(&[1]).did(&[Pause(1), DidPause(1)]).at(200_000).pause(&[1]).did(&[DidPause(1)]).at(310_000).resume(&[1]).did(&[]);
    }
}
