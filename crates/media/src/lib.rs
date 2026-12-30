//! Pauses players and lets them go on, plays our own few sounds, and brings in the phone. Types: `base::media`.
use base::{
    Event, Settings, Shared, Tell, Worker,
    media::{MediaCmd, MediaEvent, MediaView},
};
use std::{
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

pub mod about;
pub mod clips;
pub mod devices;
pub mod hands;
pub mod iphone;
pub mod old;
pub mod out;
pub mod phone;
pub mod players;
pub mod rules;
pub mod sounds;
pub mod wait;
pub mod who;

use iphone::Iphone;
use phone::Phones;
use players::{Ask, Out, Players};
use sounds::{Said, Sounds};

pub struct Media {
    tx: Sender<Msg>,
    view: Arc<Shared<MediaView>>,
    done: Receiver<()>,
}

enum Msg {
    Cmd(MediaCmd),
    Players(Out),
    Sound(Said),
    Phone(phone::In),
    Iphone(iphone::In),
    Stop,
}

impl Media {
    pub fn start(settings: Arc<Settings>, tell: Tell) -> Media {
        let (tx, rx) = channel();
        let (end, done) = channel();
        let view: Arc<Shared<MediaView>> = Default::default();
        let (me, shown) = (tx.clone(), view.clone());
        // Kept outside, so that a start after a crash has the newest ones.
        let settings = Arc::new(Shared::new(settings));
        Worker::start("media", move |_| {
            run(&rx, &me, &settings, &shown, &tell);
            let _ = end.send(());
        });
        Media { tx, view, done }
    }
    pub fn view(&self) -> Arc<MediaView> {
        self.view.get()
    }
    pub fn send(&self, cmd: MediaCmd) {
        let _ = self.tx.send(Msg::Cmd(cmd));
    }
    /// Our sounds end softly and the phone is let go. What we paused stays paused.
    pub fn stop(self) {
        let _ = self.tx.send(Msg::Stop);
        let _ = self.done.recv_timeout(Duration::from_millis(2800));
    }
}

fn run(rx: &Receiver<Msg>, me: &Sender<Msg>, settings: &Arc<Shared<Arc<Settings>>>, shown: &Shared<MediaView>, tell: &Tell) {
    let tell = |e| tell(Event::Media(e));
    let mut view = MediaView::default();
    let mut sounds = Sounds::new(settings.get().loud.target, {
        let me = me.clone();
        move |s| {
            let _ = me.send(Msg::Sound(s));
        }
    });
    let mut phones = Phones::new({
        let me = me.clone();
        move |i| {
            let _ = me.send(Msg::Phone(i));
        }
    });
    let mut iphone = Iphone::new({
        let me = me.clone();
        move |i| {
            let _ = me.send(Msg::Iphone(i));
        }
    });
    let players = Players::start(settings.clone(), {
        let me = me.clone();
        move |o| {
            let _ = me.send(Msg::Players(o));
        }
    });
    loop {
        let m = match [sounds.next(), phones.next(), iphone.next()].into_iter().flatten().min() {
            Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        sounds.tidy();
        phones.tick();
        iphone.tick();
        let mut new = view.clone();
        match m {
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Msg::Players(Out::Players(p))) => new.players = p,
            Ok(Msg::Players(Out::Event(e))) => tell(e),
            Ok(Msg::Phone(i)) => phones.hear(i),
            Ok(Msg::Iphone(i)) => iphone.hear(i),
            Ok(Msg::Sound(Said::Awake(on))) => new.awake = on,
            Ok(Msg::Sound(Said::Would(t))) => tell(MediaEvent::WouldDo(t)),
            Ok(Msg::Sound(Said::Clip(turn, c))) => {
                if sounds.counts(turn, c.is_none()) {
                    new.clip = c;
                    if c.is_none() {
                        tell(MediaEvent::ClipEnded);
                    }
                }
            }
            Ok(Msg::Cmd(c)) => match c {
                MediaCmd::Settings(s) => settings.set(s),
                MediaCmd::Pause(why) => players.send(Ask::Pause(why)),
                MediaCmd::Resume => players.send(Ask::Resume),
                MediaCmd::Forget => players.send(Ask::Forget),
                MediaCmd::PlayPause => players.send(Ask::PlayPause),
                MediaCmd::Skip(n) => players.send(Ask::Skip(n)),
                MediaCmd::Play => players.send(Ask::Play),
                MediaCmd::Clip(c) => sounds.clip(c),
                MediaCmd::Chime(id) => sounds.chime(id),
                MediaCmd::KeepAwake(id) => sounds.awake(id),
                MediaCmd::OwnLoudness(l) => sounds.loudness(l),
                MediaCmd::Phone(id) => phones.ask(id),
                MediaCmd::IphonePlayPause => iphone.play_pause(),
                MediaCmd::IphoneSkip(n) => iphone.skip(n),
            },
        }
        phones.show(&mut new).into_iter().for_each(tell);
        new.iphone = iphone.view();
        if new != view {
            view = new;
            shown.set(view.clone());
            tell(MediaEvent::Changed);
        }
    }
    sounds.stop();
    phones.stop();
    iphone.stop();
    players.stop();
}
