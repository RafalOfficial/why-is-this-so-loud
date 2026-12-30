//! Windows' media controls: who plays what, and the calls that pause and go on.
//!
//! One frozen player can stop all of it. Asking it something takes 10 s until Windows gives up. Worse: whenever *any* player's state
//! changes, Windows' code in our process refreshes all of them and holds its lock meanwhile, so for those 10 s even reading the list
//! hangs, and the news about the healthy ones is late. So the thread that decides never calls Windows itself. Every call is made by
//! one of its [`Hands`], and the answer comes back as [`In`]. While something hangs, everything shown stays as it was last.
use crate::{
    about::{About, about},
    hands::{Hands, hurry},
    old::{self, Old},
    rules::{At, Do, Doing, Id, Rules},
    who::{mark, same_thing, who},
};
use base::{
    Settings, Shared, Worker,
    lab::lab,
    media::{MediaEvent, Player},
    say, win,
};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    core::*,
};

pub enum Ask {
    Pause(&'static str),
    Resume,
    Forget,
    PlayPause,
    Skip(i32),
    Play,
}
/// What goes back to the rest of the part.
pub enum Out {
    Players(Vec<Player>),
    Event(MediaEvent),
}

enum In {
    Ask(Ask),
    Stop,
    Manager(Result<Manager>),
    /// Players came or went, or another one is the current one.
    Changed,
    /// The new list, and the number of the current one.
    List(Result<(Vec<Found>, Id)>),
    /// This player says that its state, or its title, has changed.
    Moved(Id),
    Titled(Id),
    State(Id, Option<State>),
    /// Title and artist. `None` = it didn't answer.
    Named(Id, Option<(String, String)>),
    /// To "play" (`true`) or "pause".
    Answer(Id, bool, Result<bool>),
    About(String, About),
    /// Players without media controls that can be heard, for the command with this number.
    Heard(u32, Vec<Old>),
    /// An old player comes back from being asked, and whether it did it.
    Old(Id, Old, bool),
    /// Can this old player be heard, although we hold it?
    Sounds(Id, bool),
}

pub struct Players {
    tx: Sender<In>,
    worker: Option<Worker>,
}
impl Drop for Players {
    fn drop(&mut self) {
        let _ = self.tx.send(In::Stop);
    }
}
impl Players {
    pub fn start(settings: Arc<Shared<Arc<Settings>>>, out: impl Fn(Out) + Send + 'static) -> Players {
        let (tx, rx) = channel();
        let to_me = tx.clone();
        let worker = Worker::start("media players", move |start| {
            win::com();
            hurry();
            let mut d = Desk {
                tx: to_me.clone(),
                hands: Hands::new(),
                out: &out,
                start: Instant::now(),
                settings: settings.clone(),
                manager: None,
                requested: None,
                failures: 0,
                again: None,
                looking: Job::default(),
                all: vec![],
                current: 0,
                // After a crash old news can still be on its way. It must not fit any new player.
                ids: Arc::new(AtomicU64::new(((start as u64) << 32) + 1)),
                rules: Rules::default(),
                about: HashMap::new(),
                told: HashMap::new(),
                paused_at: None,
                late: None,
                missed: false,
                olds: HashMap::new(),
                listen: None,
                round: 0,
            };
            d.request();
            d.run(&rx);
        });
        Players { tx, worker: Some(worker) }
    }
    pub fn send(&self, a: Ask) {
        let _ = self.tx.send(In::Ask(a));
    }
    pub fn stop(mut self) {
        let _ = self.tx.send(In::Stop);
        if let Some(w) = self.worker.take() {
            w.join();
        }
    }
}

/// For everything that takes a while, or could.
pub fn aside(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("media aside".into()).stack_size(256 * 1024).spawn(move || {
        win::com();
        f();
    });
}
const LOST: Duration = Duration::from_secs(30);
/// Something that is being asked at the side. Only one at a time, and once more if there was news meanwhile.
#[derive(Default)]
struct Job {
    since: Option<Instant>,
    again: bool,
}
impl Job {
    /// `true` = start it now.
    fn begin(&mut self) -> bool {
        // Windows gives up after 10 s, so an answer that isn't there after 30 s got lost.
        self.again = self.since.is_some_and(|t| t.elapsed() < LOST);
        if !self.again {
            self.since = Some(Instant::now());
        }
        !self.again
    }
    /// `true` = there was news, so begin again.
    fn end(&mut self) -> bool {
        self.since = None;
        std::mem::take(&mut self.again)
    }
    fn hangs(&self) -> bool {
        self.since.is_some_and(|t| t.elapsed() > Duration::from_millis(400))
    }
}

/// Our two listeners at a player.
struct Ears(Session, i64, i64);
impl Ears {
    fn at(s: &Session, id: Id, tx: &Sender<In>) -> Result<Ears> {
        let (a, b) = (tx.clone(), tx.clone());
        let a = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = a.send(In::Moved(id));
            Ok(())
        }))?;
        let b = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = b.send(In::Titled(id));
            Ok(())
        }))?;
        Ok(Ears(s.clone(), a, b))
    }
}
impl Drop for Ears {
    fn drop(&mut self) {
        let _ = self.0.RemovePlaybackInfoChanged(self.1);
        let _ = self.0.RemoveMediaPropertiesChanged(self.2);
    }
}

/// A player in the new list. `object` is there if Windows has a new object for it, or if it's a new player.
struct Found {
    id: Id,
    app: String,
    object: Option<(Session, Option<Ears>)>,
}
#[derive(Clone, Copy)]
struct State {
    /// `None` = it has closed its controls.
    doing: Option<Doing>,
    can_skip: bool,
    live: bool,
}

/// One player, as we know it.
struct One {
    id: Id,
    session: Session,
    app: String,
    ears: Option<Ears>,
    doing: Doing,
    live: bool,
    title: String,
    artist: String,
    /// Stands for what it plays. The same as long as only the wording of the title changes.
    mark: u64,
    can_skip: bool,
    played: Option<Instant>,
    state: Job,
    name: Job,
    asked: Option<Instant>,
    /// Counts what it was told, so that nobody repeats an old order.
    orders: Arc<AtomicU64>,
    /// It accepted our pause (`false`) or our play (`true`) at this moment, and Windows hasn't told its new state yet. The panel
    /// believes this meanwhile.
    agreed: Option<(bool, Instant)>,
}
impl One {
    /// What the person is told. While Windows' news is held up, everything stays as it was last.
    fn playing(&self) -> bool {
        self.agreed.map_or(self.doing == Doing::Playing, |(on, _)| on)
    }
    /// It is told something now. The answer says later whether that's still the newest order.
    fn ordered(&self) -> Still {
        let (all, mine) = (self.orders.clone(), self.orders.fetch_add(1, Relaxed) + 1);
        Box::new(move || all.load(Relaxed) == mine)
    }
}
type Still = Box<dyn Fn() -> bool + Send>;
/// After this time the state is read again, if there was no news about an accepted pause.
const CHECK: Duration = Duration::from_millis(1000);

struct Held {
    /// `None` = it's being asked right now.
    old: Option<Old>,
    since: Instant,
}
/// Nobody tells what an old player does, so while we hold one we listen this often whether the person plays on. Otherwise they would
/// pause it by hand, and we would start it again.
const LISTEN: Duration = Duration::from_secs(1);

struct Desk<'a> {
    tx: Sender<In>,
    hands: Hands,
    out: &'a dyn Fn(Out),
    start: Instant,
    settings: Arc<Shared<Arc<Settings>>>,
    manager: Option<Manager>,
    requested: Option<Instant>,
    failures: u32,
    /// Ask Windows for the list again at this time.
    again: Option<Instant>,
    looking: Job,
    all: Vec<One>,
    /// Windows' current session.
    current: Id,
    ids: Arc<AtomicU64>,
    rules: Rules,
    about: HashMap<String, Option<About>>,
    /// The last title that was reported for a program.
    told: HashMap<String, u64>,
    /// When the last command was "pause", for measuring.
    paused_at: Option<Instant>,
    /// Until then a player that turns out to play is paused, too: it did so before, and nobody had told us.
    late: Option<Instant>,
    /// The pause came while Windows had no list for us.
    missed: bool,
    /// Old players we paused.
    olds: HashMap<Id, Held>,
    /// Listen to them again at this time.
    listen: Option<Instant>,
    /// Changes with every command, so that what was found too late is left alone.
    round: u32,
}

/// In the test mode only players of the test exist. Titles of real ones must not end up in test pictures.
fn visible(app: &str) -> bool {
    let l = lab();
    match &l.only {
        Some(o) => app.to_lowercase().contains(&o.to_lowercase()),
        None => l.real_media(),
    }
}

// What follows runs at the side.

/// When the player last told where it is in the song, and how long the song is. Tells two players of one program apart.
fn stamp(s: &Session) -> Option<(i64, i64)> {
    s.GetTimelineProperties().and_then(|t| Ok((t.LastUpdatedTime()?.UniversalTime, t.EndTime()?.Duration))).ok()
}
/// What tells one player from another.
struct Face {
    app: String,
    object: usize,
    stamp: Option<(i64, i64)>,
}
/// Whenever a player comes or goes, Windows makes new objects for all of them. So look for each new one: the same object, then the same
/// program at the same place in its song, then just the same program. Says which of the known ones it is, and only without any doubt:
/// if we took one for the other, we would start something that the person had paused.
fn recognise(known: &[Face], new: &[Face]) -> Vec<Option<usize>> {
    let mut who = vec![None; new.len()];
    let same: [fn(&Face, &Face) -> bool; 3] = [|a, b| a.object == b.object, |a, b| a.stamp.is_some() && a.stamp == b.stamp, |_, _| true];
    for same in same {
        let fits = |k: usize, n: usize| !who.contains(&Some(k)) && who[n].is_none() && known[k].app == new[n].app && same(&known[k], &new[n]);
        let only = |v: Vec<usize>| if v.len() == 1 { Some(v[0]) } else { None };
        let pairs: Vec<(usize, usize)> = (0..new.len())
            .filter_map(|n| {
                let k = only((0..known.len()).filter(|k| fits(*k, n)).collect())?;
                only((0..new.len()).filter(|n| fits(k, *n)).collect())?;
                Some((k, n))
            })
            .collect();
        for (k, n) in pairs {
            who[n] = Some(k);
        }
    }
    who
}
fn look(m: &Manager, known: Vec<(Id, Session, String)>, ids: &AtomicU64, tx: &Sender<In>) -> Result<(Vec<Found>, Id)> {
    let current = m.GetCurrentSession().ok().map(|s| s.as_raw());
    let new: Vec<(Session, String)> = m.GetSessions()?.into_iter().filter_map(|s| s.SourceAppUserModelId().ok().map(|a| (s, a.to_string()))).filter(|(_, a)| visible(a)).collect();
    let face = |s: &Session, app: &str| Face { app: app.into(), object: s.as_raw() as usize, stamp: stamp(s) };
    let who = recognise(&known.iter().map(|(_, s, a)| face(s, a)).collect::<Vec<_>>(), &new.iter().map(|(s, a)| face(s, a)).collect::<Vec<_>>());
    let (mut found, mut now) = (vec![], 0);
    let mut add = |id: Id, s: Session, app: String, fresh: bool| {
        if current == Some(s.as_raw()) {
            now = id;
        }
        let ears = if fresh { Ears::at(&s, id, tx).ok() } else { None };
        found.push(Found { id, app, object: fresh.then_some((s, ears)) });
    };
    for ((s, a), k) in new.into_iter().zip(who) {
        match k.map(|k| &known[k]) {
            Some((id, old, _)) => {
                let fresh = s.as_raw() != old.as_raw();
                add(*id, s, a, fresh);
            }
            None => add(ids.fetch_add(1, Relaxed), s, a, true),
        }
    }
    Ok((found, now))
}
fn read_state(s: &Session) -> Result<State> {
    let p = s.GetPlaybackInfo()?;
    Ok(State {
        doing: match p.PlaybackStatus()? {
            Status::Playing => Some(Doing::Playing),
            Status::Changing => Some(Doing::Changing),
            Status::Paused => Some(Doing::Paused),
            Status::Closed => None,
            _ => Some(Doing::Stopped),
        },
        can_skip: p.Controls().is_ok_and(|c| c.IsNextEnabled().unwrap_or(false) || c.IsPreviousEnabled().unwrap_or(false)),
        live: endless(s).unwrap_or(true),
    })
}
fn endless(s: &Session) -> Result<bool> {
    s.GetTimelineProperties().and_then(|t| Ok(t.EndTime()?.Duration <= t.StartTime()?.Duration))
}
fn read_title(s: &Session) -> Result<(String, String)> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let artist = p.Artist()?;
    Ok((p.Title()?.to_string(), if artist.is_empty() { p.AlbumArtist()? } else { artist }.to_string()))
}
/// Some players know only one button for both, and web radios only "stop".
fn pause(s: &Session, doing: Doing) -> Result<bool> {
    let (mut pause, mut toggle, mut stop) = (true, false, false);
    if let Ok(c) = s.GetPlaybackInfo().and_then(|p| p.Controls()) {
        pause = c.IsPauseEnabled().unwrap_or(true);
        toggle = c.IsPlayPauseToggleEnabled().unwrap_or(false) && doing == Doing::Playing;
        stop = c.IsStopEnabled().unwrap_or(false);
    }
    if !pause && toggle {
        s.TryTogglePlayPauseAsync()?.join()
    } else if !pause && stop {
        s.TryStopAsync()?.join()
    } else {
        s.TryPauseAsync()?.join()
    }
}
/// `stream`: it was one without an end, and its title has changed. With an end it isn't the same any more.
fn play(s: &Session, doing: Doing, stream: bool) -> Result<bool> {
    if stream && !endless(s)? {
        return Ok(false);
    }
    let toggle = s.GetPlaybackInfo().and_then(|p| p.Controls()).is_ok_and(|c| !c.IsPlayEnabled().unwrap_or(true) && c.IsPlayPauseToggleEnabled().unwrap_or(false));
    if toggle && doing == Doing::Paused { s.TryTogglePlayPauseAsync()?.join() } else { s.TryPlayAsync()?.join() }
}

/// A browser whose page is in the background sometimes takes the order, says yes and does nothing. So there is a look, and the order again
/// after half a second, after another one and after two more. Not when it was done once: whatever comes after that is the person. And not
/// when it has been told something else since. `wait` rests for a moment and says how long that was.
fn until_done(look: impl Fn() -> Option<Doing>, again: impl Fn() -> bool, go: bool, still: impl Fn() -> bool, mut wait: impl FnMut() -> Duration) -> usize {
    let mut asked = 0;
    for patience in [500, 1000, 2000].map(Duration::from_millis) {
        let mut waited = Duration::ZERO;
        loop {
            waited += wait();
            let now = look();
            if now.is_none() || matches!(now, Some(Doing::Playing)) == go && now != Some(Doing::Changing) || !still() {
                return asked;
            }
            // On its way to the next song it hears nothing. Then it gets the time.
            if waited >= patience && now != Some(Doing::Changing) || waited >= patience * 4 {
                break;
            }
        }
        asked += 1;
        if !again() {
            break;
        }
    }
    asked
}
/// The same for a real player. Comes after an order that it has accepted.
fn see_to_it(s: &Session, go: bool, still: impl Fn() -> bool) {
    const STEP: Duration = Duration::from_millis(60);
    let look = || read_state(s).ok().and_then(|s| s.doing);
    // Never the button for both: a slow player that has begun in the meantime would stop again.
    let again = || {
        say!("media", "it didn't {}, once more", if go { "play" } else { "pause" });
        let r = if go { s.TryPlayAsync().and_then(|r| r.join()) } else { s.TryPauseAsync().and_then(|r| r.join()) };
        r.unwrap_or(false)
    };
    let wait = || {
        std::thread::sleep(STEP);
        STEP
    };
    until_done(look, again, go, still, wait);
}

// And this is the thread that decides.

impl Desk<'_> {
    fn run(&mut self, rx: &Receiver<In>) {
        loop {
            // While something hangs, look every half second whether it still does: until then old news proves nothing.
            let hangs = self.looking.hangs() || self.all.iter().any(|o| o.state.hangs() || o.name.hangs() || o.asked.is_some_and(|t| t.elapsed() > Duration::from_millis(400)));
            if hangs {
                self.rules.stuck(self.now());
            }
            let waits = hangs || self.rules.holding() > 0 && (self.looking.since.is_some() || self.all.iter().any(|o| o.asked.is_some() || o.state.since.is_some()));
            let check = self.all.iter().filter(|o| o.state.since.is_none()).filter_map(|o| o.agreed).map(|(_, t)| t + CHECK).min();
            let next = [self.again, self.listen, check, self.rules.wake().map(|t| self.start + t), waits.then(|| Instant::now() + Duration::from_millis(500))].into_iter().flatten().min();
            let m = match next {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
            };
            match m {
                Ok(In::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(m) => self.hear(m),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.again.is_some_and(|t| Instant::now() >= t) {
                self.again = None;
                self.request();
            }
            if self.listen.is_some_and(|t| Instant::now() >= t) {
                self.listen();
            }
            for i in 0..self.all.len() {
                if self.all[i].asked.is_some_and(|t| t.elapsed() > LOST) {
                    self.all[i].asked = None;
                    self.rules.answered(self.now(), self.all[i].id, false);
                }
            }
            for id in self.all.iter().filter(|o| o.agreed.is_some_and(|(_, t)| t.elapsed() >= CHECK)).map(|o| o.id).collect::<Vec<_>>() {
                if self.at(id).is_some_and(|i| self.all[i].state.since.is_none()) {
                    self.state(id);
                }
            }
            self.rules.tick(self.now());
            self.work();
        }
        // Letting go can hang, too, and nobody has to wait for it.
        let (all, manager) = (std::mem::take(&mut self.all), self.manager.take());
        aside(move || drop((all, manager)));
    }
    fn now(&self) -> At {
        self.start.elapsed()
    }
    fn at(&self, id: Id) -> Option<usize> {
        self.all.iter().position(|o| o.id == id)
    }

    fn hear(&mut self, m: In) {
        let now = self.now();
        match m {
            In::Ask(a) => self.ask(a),
            In::Manager(m) => self.got_manager(m),
            In::Changed => self.look(),
            In::List(l) => self.list(l),
            In::Moved(id) => self.state(id),
            In::Titled(id) => self.title(id),
            In::State(id, s) => self.is(id, s),
            In::Named(id, n) => self.named(id, n),
            In::Answer(id, play, r) => {
                if let Some(i) = self.at(id) {
                    let o = &mut self.all[i];
                    o.asked = None;
                    if matches!(r, Ok(true)) {
                        o.agreed = (play != (o.doing == Doing::Playing)).then(|| (play, Instant::now()));
                        self.show();
                    }
                }
                if let Err(e) = &r {
                    say!("media", "a player didn't answer: {:08X}", e.code().0);
                    // It has quit, or the service behind Windows' media controls was started again and all we hold is dead.
                    if e.code().0 as u32 == 0x800706BA && self.at(id).is_some() {
                        self.request();
                    }
                }
                self.rules.answered(now, id, matches!(r, Ok(true)));
            }
            In::About(app, a) => {
                self.about.insert(app.clone(), Some(a));
                for i in 0..self.all.len() {
                    if self.all[i].app == app {
                        self.tell_title(i);
                    }
                }
                self.show();
            }
            In::Heard(round, found) => {
                if round == self.round {
                    for o in found {
                        let id = self.ids.fetch_add(1, Relaxed);
                        self.rules.see(now, id, Doing::Playing, 0, true);
                        self.olds.insert(id, Held { old: Some(o), since: Instant::now() });
                        self.rules.pause_one(now, id);
                    }
                }
            }
            In::Old(id, o, ok) => {
                let paused = self.rules.pausing(id);
                self.rules.answered(now, id, ok);
                if paused && ok {
                    self.rules.see(now, id, Doing::Paused, 0, true);
                    if let Some(h) = self.olds.get_mut(&id) {
                        h.old = Some(o);
                    }
                    self.listen = Some(Instant::now() + LISTEN);
                } else {
                    // It goes on, or never listened: nothing more to do with it.
                    self.olds.remove(&id);
                    self.rules.gone(now, id);
                }
            }
            In::Sounds(id, yes) => {
                if yes && self.rules.holds(id) {
                    say!("media", "an old player plays on by hand");
                    self.rules.heard(id);
                    self.let_olds_go();
                }
            }
            In::Stop => {}
        }
    }

    /// Old players that aren't ours any more.
    fn let_olds_go(&mut self) {
        let now = self.now();
        for id in self.olds.iter().filter(|(id, h)| h.old.is_some() && !self.rules.holds(**id)).map(|(id, _)| *id).collect::<Vec<_>>() {
            self.olds.remove(&id);
            self.rules.gone(now, id);
        }
    }
    fn listen(&mut self) {
        self.listen = None;
        let limit = Duration::from_secs(self.settings.get().pods.resume_minutes as u64 * 60);
        for (id, h) in &self.olds {
            // Later than that we wouldn't start it anyway.
            if let Some(o) = h.old.as_ref().filter(|_| h.since.elapsed() <= limit && self.rules.holds(*id)) {
                let (tx, m, id) = (self.tx.clone(), o.meters.clone(), *id);
                self.hands.run(move || drop(tx.send(In::Sounds(id, m.sound(60)))));
                self.listen = Some(Instant::now() + LISTEN);
            }
        }
    }

    fn ask(&mut self, a: Ask) {
        let would = |t: String| (self.out)(Out::Event(MediaEvent::WouldDo(t)));
        if !lab().real_media() {
            match a {
                Ask::Pause(why) => return would(format!("pause everything that plays ({why})")),
                Ask::Resume => return would("go on with what was paused".into()),
                Ask::PlayPause => return would("play or pause".into()),
                Ask::Skip(n) => return would(format!("skip {n}")),
                Ask::Play => return would("start playing".into()),
                Ask::Forget => {}
            }
        }
        let now = self.now();
        self.round += 1;
        (self.paused_at, self.late, self.missed) = (None, None, false);
        self.let_olds_go();
        match a {
            Ask::Pause(why) => {
                say!("media", "pause what plays: {why}");
                self.paused_at = Some(Instant::now());
                if why == base::media::BUD_OUT {
                    self.rules.squeezed(now);
                }
                self.rules.pause(now);
                // Windows doesn't always tell everything. Whoever turns out to play is paused a moment later.
                self.late = Some(Instant::now() + Duration::from_millis(700));
                self.missed = self.manager.is_none();
                self.look();
                for id in self.all.iter().filter(|o| o.doing != Doing::Playing).map(|o| o.id).collect::<Vec<_>>() {
                    self.state(id);
                }
                // Without a list, everybody is an old player.
                if self.settings.get().pods.old_players || self.missed {
                    let modern = self.about.values().flatten().filter_map(|a| a.file.clone()).collect::<Vec<_>>();
                    let (tx, round, all) = (self.tx.clone(), self.round, self.missed);
                    aside(move || drop(tx.send(In::Heard(round, old::heard(&modern, all)))));
                }
            }
            Ask::Resume => self.rules.resume(now, Duration::from_secs(self.settings.get().pods.resume_minutes as u64 * 60)),
            Ask::Forget => self.rules.forget(),
            Ask::PlayPause => {
                self.rules.forget();
                let on = self.order().first().is_some_and(|i| self.all[*i].playing());
                self.with_front(move |s, d, still| {
                    let ok = if on { pause(s, d)? } else { play(s, d, false)? };
                    see_to_it(s, !on, still);
                    Ok(ok)
                });
            }
            Ask::Skip(n) => {
                self.rules.forget();
                let asked = Instant::now();
                self.with_front(move |s, _, _| {
                    let ok = if n < 0 { s.TrySkipPreviousAsync()?.join() } else { s.TrySkipNextAsync()?.join() };
                    let how = match &ok {
                        Ok(true) => "taken".to_string(),
                        Ok(false) => "refused".to_string(),
                        Err(e) => format!("{:08X}", e.code().0),
                    };
                    say!("media", "skip: {how} after {:.1} ms", asked.elapsed().as_secs_f64() * 1000.0);
                    ok
                });
            }
            Ask::Play => {
                self.rules.forget();
                if !self.all.iter().any(|o| o.playing()) {
                    self.with_front(|s, d, still| {
                        let ok = play(s, d, false)?;
                        see_to_it(s, true, still);
                        Ok(ok)
                    });
                }
            }
        }
    }
    /// The buttons in the panel are for the first player in the view.
    fn with_front(&self, f: impl FnOnce(&Session, Doing, Still) -> Result<bool> + Send + 'static) {
        if let Some(i) = self.order().first() {
            let o = &self.all[*i];
            let (s, d, still) = (o.session.clone(), o.doing, o.ordered());
            self.hands.run(move || drop(f(&s, d, still)));
        }
    }

    /// Does what the rules decided.
    fn work(&mut self) {
        for d in self.rules.take() {
            match d {
                Do::Pause(id) | Do::Play(id) | Do::PlayStream(id) if self.olds.contains_key(&id) => {
                    let Some(mut o) = self.olds.get_mut(&id).and_then(|h| h.old.take()) else { continue };
                    let (tx, go) = (self.tx.clone(), !matches!(d, Do::Pause(_)));
                    let alone = self.all.is_empty();
                    aside(move || {
                        let ok = if go { o.play() } else { o.pause(alone) };
                        let _ = tx.send(In::Old(id, o, ok));
                    });
                }
                Do::Pause(id) | Do::Play(id) | Do::PlayStream(id) => {
                    let Some(i) = self.at(id) else { continue };
                    let o = &mut self.all[i];
                    o.asked = Some(Instant::now());
                    let (tx, s, doing, go, stream) = (self.tx.clone(), o.session.clone(), o.doing, !matches!(d, Do::Pause(_)), matches!(d, Do::PlayStream(_)));
                    let still = o.ordered();
                    self.hands.run(move || {
                        let r = if go { play(&s, doing, stream) } else { pause(&s, doing) };
                        let accepted = matches!(r, Ok(true));
                        let _ = tx.send(In::Answer(id, go, r));
                        if accepted {
                            see_to_it(&s, go, still);
                        }
                    });
                }
                Do::DidPause(n) => {
                    let ms = self.paused_at.map_or(0.0, |t| t.elapsed().as_secs_f32() * 1000.0);
                    say!("media", "{n} paused by us, {ms:.1} ms after the command");
                    if n == 0 {
                        // Something may have been playing all the same. Then this tells what Windows knew about it.
                        let file = |o: &One| self.about.get(&o.app).and_then(|a| a.as_ref()?.file.clone()).unwrap_or("?".into());
                        let all = self.all.iter().map(|o| format!("{} {:?}", file(o), o.doing)).collect::<Vec<_>>();
                        say!("media", "Windows knows {} players: {}", all.len(), all.join(", "));
                    }
                    (self.out)(Out::Event(MediaEvent::PausedByUs(n)));
                }
                Do::DidPlay(n) => {
                    say!("media", "{n} go on");
                    (self.out)(Out::Event(MediaEvent::ResumedByUs(n)));
                }
            }
        }
    }

    fn request(&mut self) {
        if self.requested.is_some() {
            return;
        }
        self.requested = Some(Instant::now());
        let tx = self.tx.clone();
        aside(move || {
            let m = Manager::RequestAsync().and_then(|r| r.join()).and_then(|m| {
                let (a, b) = (tx.clone(), tx.clone());
                m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = a.send(In::Changed);
                    Ok(())
                }))?;
                m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                    let _ = b.send(In::Changed);
                    Ok(())
                }))?;
                Ok(m)
            });
            let _ = tx.send(In::Manager(m));
        });
    }
    fn got_manager(&mut self, m: Result<Manager>) {
        self.requested = None;
        match m {
            Ok(m) => {
                if let Some(old) = self.manager.replace(m) {
                    aside(move || drop(old));
                }
                self.failures = 0;
                self.look();
            }
            Err(e) => {
                self.failures += 1;
                if self.failures <= 3 || self.failures % 20 == 0 {
                    say!("media", "Windows' media controls aren't there (try {}): {:08X}", self.failures, e.code().0);
                }
                // 80010002: some player is frozen, and Windows waited 10 s for it. As soon as it's gone, the list is there again.
                let frozen = e.code().0 as u32 == 0x80010002;
                self.again = Some(Instant::now() + Duration::from_secs(if frozen { 2 } else { (1u64 << self.failures.min(6)).min(60) }));
            }
        }
    }

    fn look(&mut self) {
        let Some(m) = self.manager.clone() else { return };
        if self.looking.begin() {
            let known = self.all.iter().map(|o| (o.id, o.session.clone(), o.app.clone())).collect();
            let (tx, ids) = (self.tx.clone(), self.ids.clone());
            self.hands.run(move || drop(tx.send(In::List(look(&m, known, &ids, &tx)))));
        }
    }
    fn list(&mut self, l: Result<(Vec<Found>, Id)>) {
        let again = self.looking.end();
        match l {
            Ok((found, current)) => {
                // Somebody asked for silence while there was no list. If they still want it, what plays now is paused now.
                if std::mem::take(&mut self.missed) && self.paused_at.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
                    self.late = Some(Instant::now() + Duration::from_secs(2));
                }
                self.current = current;
                let now = self.now();
                let gone: Vec<One> = self.all.extract_if(.., |o| !found.iter().any(|f| f.id == o.id)).collect();
                for o in &gone {
                    self.rules.gone(now, o.id);
                }
                let mut old = vec![];
                for f in found {
                    let Some((session, ears)) = f.object else { continue };
                    match self.at(f.id) {
                        Some(i) => {
                            let o = &mut self.all[i];
                            old.push((std::mem::replace(&mut o.session, session), std::mem::replace(&mut o.ears, ears)));
                        }
                        None => {
                            self.find_out_about(&f.app);
                            self.all.push(One { id: f.id, session, app: f.app, ears, doing: Doing::Stopped, live: true, title: String::new(), artist: String::new(), mark: 0, can_skip: false, played: None, state: Job::default(), name: Job::default(), asked: None, orders: Default::default(), agreed: None });
                        }
                    }
                    self.state(f.id);
                    self.title(f.id);
                }
                aside(move || drop((gone, old)));
                self.show();
            }
            Err(e) => {
                say!("media", "the list of players can't be read: {:08X}", e.code().0);
                self.request();
            }
        }
        if again {
            self.look();
        }
    }
    fn find_out_about(&mut self, app: &str) {
        if !self.about.contains_key(app) {
            self.about.insert(app.into(), None);
            let (tx, app) = (self.tx.clone(), app.to_string());
            aside(move || {
                let a = about(&app);
                let _ = tx.send(In::About(app, a));
            });
        }
    }

    fn state(&mut self, id: Id) {
        let Some(i) = self.at(id) else { return };
        let o = &mut self.all[i];
        if o.state.begin() {
            let (tx, s) = (self.tx.clone(), o.session.clone());
            self.hands.run(move || drop(tx.send(In::State(id, read_state(&s).ok()))));
        }
    }
    fn is(&mut self, id: Id, s: Option<State>) {
        let now = self.now();
        let Some(i) = self.at(id) else { return };
        let again = self.all[i].state.end();
        if s.is_none() {
            // It can't be read, so there is nothing to check an accepted pause against. Asking on and on wouldn't change that.
            self.all[i].agreed = None;
        }
        if let Some(s) = s {
            let o = &mut self.all[i];
            let started = s.doing == Some(Doing::Playing) && o.doing != Doing::Playing;
            // Old news that was on its way before our pause doesn't make the panel flicker.
            if o.agreed.is_some_and(|(on, t)| on == (s.doing == Some(Doing::Playing)) || t.elapsed() >= CHECK) {
                o.agreed = None;
            }
            (o.can_skip, o.live, o.doing) = (s.can_skip, s.live, s.doing.unwrap_or(Doing::Stopped));
            if o.doing == Doing::Playing {
                o.played = Some(Instant::now());
            }
            match s.doing {
                Some(Doing::Playing) if started && self.late.is_some_and(|t| Instant::now() < t) => {
                    self.rules.see_first(now, id, o.mark, s.live);
                    self.rules.correct(now, id);
                }
                Some(d) => self.rules.see(now, id, d, o.mark, s.live),
                None => self.rules.gone(now, id),
            }
            if started {
                self.tell_title(i);
            }
            self.show();
        }
        if again {
            self.state(id);
        }
    }

    fn title(&mut self, id: Id) {
        let Some(i) = self.at(id) else { return };
        let o = &mut self.all[i];
        if o.name.begin() {
            let (tx, s) = (self.tx.clone(), o.session.clone());
            self.hands.run(move || drop(tx.send(In::Named(id, read_title(&s).ok()))));
        }
    }
    fn named(&mut self, id: Id, n: Option<(String, String)>) {
        let now = self.now();
        let Some(i) = self.at(id) else { return };
        let o = &mut self.all[i];
        let again = o.name.end();
        if let Some((title, artist)) = n
            && (&title, &artist) != (&o.title, &o.artist)
        {
            if !same_thing((&o.title, &o.artist), (&title, &artist)) {
                o.mark = mark(&title, &artist);
            }
            (o.title, o.artist) = (title, artist);
            self.rules.titled(now, id, o.mark);
            self.tell_title(i);
            self.show();
            // The controls can have moved to another page, so what it does and how long it is are read again, too.
            self.state(id);
        }
        if again {
            self.title(id);
        }
    }
    /// Tells the volume half that something new plays, once per title and program.
    fn tell_title(&mut self, i: usize) {
        let o = &self.all[i];
        // Without the program's name the volume half can't tell whose title it is. It comes in a moment.
        let Some(Some(about)) = self.about.get(&o.app) else { return };
        if o.title.is_empty() && o.artist.is_empty() {
            return;
        }
        let m = mark(&o.title, &o.artist);
        // Two tabs of one browser: only the one that plays counts.
        if self.told.get(&o.app) == Some(&m) || o.doing != Doing::Playing && self.all.iter().any(|x| x.app == o.app && x.id != o.id && x.doing == Doing::Playing) {
            return;
        }
        self.told.insert(o.app.clone(), m);
        let app = about.file.clone().unwrap_or_else(|| o.app.clone());
        (self.out)(Out::Event(MediaEvent::Title { app, who: who(&o.artist), song: (!o.title.is_empty()).then_some(m) }));
    }

    /// Playing ones first, then the ones that played last: whoever presses play wants that one back. Then the one Windows thinks is current.
    fn order(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.all.len()).collect();
        v.sort_by_key(|i| {
            let o = &self.all[*i];
            (!o.playing(), std::cmp::Reverse(o.played), o.id != self.current)
        });
        v
    }
    fn show(&self) {
        let v = self
            .order()
            .into_iter()
            .map(|i| {
                let o = &self.all[i];
                let a = self.about.get(&o.app).cloned().flatten();
                Player {
                    name: a.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
                    app: a.and_then(|a| a.file).unwrap_or_else(|| o.app.clone()),
                    title: o.title.clone(),
                    artist: o.artist.clone(),
                    playing: o.playing(),
                    can_skip: o.can_skip,
                }
            })
            .collect();
        (self.out)(Out::Players(v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn face(app: &str, object: usize, stamp: Option<(i64, i64)>) -> Face {
        Face { app: app.into(), object, stamp }
    }
    /// A made-up player that hears only the order number `hears`, and does it 300 ms later. `says` can say something else at this time.
    fn asked_again(hears: usize, go: bool, until: u64, says: impl Fn(u64) -> Option<Doing>) -> (usize, u64) {
        use std::cell::Cell;
        let (t, orders) = (Cell::new(0u64), Cell::new(vec![0u64]));
        let given = || {
            let v = orders.take();
            let at = v.get(hears - 1).copied();
            orders.set(v);
            at
        };
        let look = || says(t.get()).or_else(|| Some(if given().is_some_and(|at| t.get() >= at + 300) == go { Doing::Playing } else { Doing::Paused }));
        let again = || {
            let mut v = orders.take();
            v.push(t.get());
            orders.set(v);
            true
        };
        let n = until_done(look, again, go, || t.get() < until, || {
            t.set(t.get() + 60);
            Duration::from_millis(60)
        });
        (n, t.get())
    }
    #[test]
    fn a_player_that_says_yes_and_does_nothing_is_asked_again() {
        const NOBODY: fn(u64) -> Option<Doing> = |_| None;
        for go in [true, false] {
            assert_eq!(asked_again(1, go, 9999, NOBODY), (0, 300));
            // Seen with Firefox: a page in the background that hears nothing at first.
            let (n, ms) = asked_again(2, go, 9999, NOBODY);
            assert!(n == 1 && ms < 900, "{n} {ms}");
            assert_eq!(asked_again(4, go, 99_999, NOBODY).0, 3);
            // One that never does it isn't asked for ever.
            let (n, ms) = asked_again(99, go, 99_999, NOBODY);
            assert!(n == 3 && ms < 4000, "{n} {ms}");
        }
        // Told something else in the meantime.
        assert_eq!(asked_again(2, true, 200, NOBODY).0, 0);
        // It plays, and then somebody pauses it: that stays.
        assert_eq!(asked_again(99, true, 9999, |t| (240..400).contains(&t).then_some(Doing::Playing)).0, 0);
        // Between two songs it hears nothing, and that's no reason to hurry.
        assert_eq!(asked_again(1, true, 9999, |t| (t < 1500).then_some(Doing::Changing)).0, 0);
    }
    #[test]
    fn players_are_recognised_after_the_list_was_made_anew() {
        let known = [face("a", 1, Some((5, 100))), face("a", 2, Some((7, 200))), face("b", 3, None)];
        // The same objects, in another order.
        assert_eq!(recognise(&known, &[face("b", 3, None), face("a", 2, Some((9, 200))), face("a", 1, Some((5, 100)))]), [Some(2), Some(1), Some(0)]);
        // New objects for all: by the place in the song. The one that is alone in its program doesn't need that.
        assert_eq!(recognise(&known, &[face("a", 12, Some((7, 200))), face("b", 13, Some((1, 1))), face("a", 11, Some((5, 100)))]), [Some(1), Some(2), Some(0)]);
        // One of two windows is closed, and the other one is still recognised.
        assert_eq!(recognise(&known, &[face("a", 12, Some((7, 200))), face("c", 14, None)]), [Some(1), None]);
    }
    #[test]
    fn in_doubt_it_s_somebody_new() {
        // Two windows of one program that tell nothing about their songs, and one of them is closed. Which one?
        let known = [face("a", 1, Some((0, 0))), face("a", 2, Some((0, 0)))];
        assert_eq!(recognise(&known, &[face("a", 11, Some((0, 0)))]), [None]);
        assert_eq!(recognise(&known, &[face("a", 11, None), face("a", 12, None)]), [None, None]);
        assert_eq!(recognise(&known, &[face("a", 11, Some((3, 9)))]), [None]);
        assert_eq!(recognise(&[], &[face("a", 1, None)]), [None]);
    }
}
