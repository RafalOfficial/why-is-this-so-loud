//! Every rule with made-up events and made-up time. One word stands for each thing the brain does, so a test reads like an evening.
use super::*;
use base::{Settings, demo::PAIR, loud::*, media::*, pods::*, settings::*, sound::*};
use face::cards::quiet::{Seen, quiet};
use std::sync::Arc;

struct T {
    b: Brain,
    w: World,
    now: Now,
    seen: Seen,
    /// Also what the parts are told about each other.
    all: bool,
}

/// `true` = only what one part has to know from another.
pub fn word(o: &Out) -> (String, bool) {
    let feed = |s: &str| (s.to_string(), true);
    let does = |s: String| (s, false);
    match o {
        Out::Cmd(Cmd::Media(m)) => match m {
            MediaCmd::Pause(_) => does("pause".into()),
            MediaCmd::Resume => does("go on".into()),
            MediaCmd::Forget => does("forget".into()),
            MediaCmd::Play => does("play".into()),
            MediaCmd::KeepAwake(id) => does(if id.is_some() { "awake" } else { "asleep" }.into()),
            MediaCmd::OwnLoudness(_) => feed("own loudness"),
            m => does(format!("{m:?}")),
        },
        Out::Cmd(Cmd::Loud(l)) => match l {
            LoudCmd::Lower(k, Some(_)) => does(format!("lower {}", k.0)),
            LoudCmd::Lower(k, None) => does(format!("raise {}", k.0)),
            LoudCmd::MuteProgram(k, m) => does(format!("{} {}", if *m { "mute" } else { "unmute" }, k.0)),
            l => does(format!("{l:?}").to_lowercase()),
        },
        Out::Cmd(Cmd::Sound(x)) => match x {
            SoundCmd::Connect(_) => does("connect".into()),
            SoundCmd::Disconnect(_) => does("disconnect".into()),
            SoundCmd::Output(id) => does(format!("to {id}")),
            SoundCmd::Heard { .. } => feed("heard"),
            x => does(format!("{x:?}")),
        },
        Out::Cmd(Cmd::Pods(p)) => match p {
            PodsCmd::WePlay { playing, .. } => feed(if *playing { "we play" } else { "we stop" }),
            PodsCmd::Headsets(_) => feed("headsets"),
            p => does(format!("{p:?}")),
        },
        Out::Cmd(c) => does(format!("{c:?}")),
        Out::Show(s, _) => does(format!("show {}", format!("{s:?}").split(|c: char| !c.is_alphanumeric()).next().unwrap())),
        Out::Offset(k, _, by) => does(format!("offset {} {by}", k.0)),
        Out::Rest(t) => does(if t.is_some() { "resting" } else { "rested" }.into()),
        Out::SleepAt(t) => does(if t.is_some() { "sleep soon" } else { "no sleep" }.into()),
        Out::CallMode(m) => does(format!("call mode {m:?}")),
        Out::Pair(_) => feed("pair"),
    }
}

impl T {
    fn new(connected: bool) -> T {
        T::with(connected, Some(s(7200)), State::default(), |_| {})
    }
    fn with(connected: bool, signed_in: Option<Duration>, state: State, set: impl FnOnce(&mut Settings)) -> T {
        let mut w = World::made_up(connected);
        set(Arc::make_mut(&mut w.settings));
        if signed_in.is_some_and(|d| d < s(180)) {
            // Nothing plays on this PC yet, and no advert was heard.
            (w.loud, w.media) = Default::default();
            Arc::make_mut(&mut w.pods).pairs[0].doing = Doing::Unknown;
        }
        let now = Now { at: Instant::now() + s(10), wall: SystemTime::now() };
        let mut t = T { b: Brain::new(now, &state, signed_in), w, now, seen: Seen::default(), all: false };
        if !connected {
            t.pair(|p| (p.ears, p.in_case, p.doing) = (Ears { left: Some(false), right: Some(false) }, true, Doing::Free));
        }
        t.go(In::Look);
        t
    }
    fn set(&mut self, f: impl FnOnce(&mut Settings)) -> &mut T {
        f(Arc::make_mut(&mut self.w.settings));
        self
    }
    fn pair(&mut self, f: impl FnOnce(&mut PairView)) -> &mut T {
        f(&mut Arc::make_mut(&mut self.w.pods).pairs[0]);
        self
    }
    fn go(&mut self, i: In) -> Vec<String> {
        let seen = self.seen;
        let out = self.b.step(self.now, &self.w, i, &|x, asked| quiet(&seen, x, asked));
        out.iter().map(word).filter(|(_, feed)| self.all || !feed).map(|x| x.0).collect()
    }
    /// Time passes, and the brain looks whenever it asked for it.
    fn wait(&mut self, seconds: f32) -> Vec<String> {
        let (from, end) = (self.now, self.now.at + Duration::from_secs_f32(seconds));
        let (mut out, mut looks) = (vec![], 0);
        while let Some(t) = self.b.next().filter(|t| *t <= end) {
            assert!(t > self.now.at, "it asked for a moment that is over");
            self.now = Now { at: t, wall: from.wall + (t - from.at) };
            out.extend(self.go(In::Look));
            looks += 1;
            assert!(looks < 500, "a busy loop");
        }
        self.now = Now { at: end, wall: from.wall + Duration::from_secs_f32(seconds) };
        out
    }

    fn sound(&mut self, e: SoundEvent) -> Vec<String> {
        self.go(In::Event(Event::Sound(e), false))
    }
    fn pods(&mut self, e: PodsEvent) -> Vec<String> {
        self.go(In::Event(Event::Pods(e), false))
    }
    fn ears(&mut self, left: Option<bool>, right: Option<bool>) -> Vec<String> {
        let now = Ears { left, right };
        let mut before = now;
        self.pair(|p| {
            before = std::mem::replace(&mut p.ears, now);
            p.in_case = false;
        });
        self.pods(PodsEvent::Ears { address: PAIR, before, now })
    }
    fn playing(&mut self, on: bool) -> &mut T {
        Arc::make_mut(&mut self.w.media).players[0].playing = on;
        for p in &mut Arc::make_mut(&mut self.w.loud).programs {
            p.playing = on && p.name == "Spotify";
        }
        self
    }
    fn program(&mut self, name: &str, on: bool) -> &mut T {
        Arc::make_mut(&mut self.w.loud).programs.iter_mut().filter(|p| p.name == name).for_each(|p| p.playing = on);
        self
    }
    /// The output goes away the way Windows does it: first the default output changes, then the connection ends.
    fn gone(&mut self, asked: bool) -> Vec<String> {
        self.w.sound = World::made_up(false).sound;
        let mut o = self.sound(SoundEvent::OutputChanged { from: Some("demo-airpods".into()), to: "demo-speakers".into(), asked: false });
        o.extend(self.sound(SoundEvent::Disconnected { address: PAIR, asked }));
        o
    }
    fn back(&mut self, asked: bool) -> Vec<String> {
        self.w.sound = World::made_up(true).sound;
        let mut o = self.sound(SoundEvent::Connected { address: PAIR, asked });
        o.extend(self.sound(SoundEvent::OutputChanged { from: Some("demo-speakers".into()), to: "demo-airpods".into(), asked: true }));
        o
    }
    fn ended(&mut self, how: Ended) -> Vec<String> {
        self.sound(SoundEvent::Ended { address: PAIR, how })
    }
    fn asked(&mut self, a: AppCmd, from: From) -> Vec<String> {
        self.go(In::Asked(Cmd::App(a), from))
    }
}
const IN: Option<bool> = Some(true);
const OUT: Option<bool> = Some(false);
const NOTHING: [&str; 0] = [];

// ── ears ────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

#[test]
fn one_bud_out_pauses_and_back_in_goes_on() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    t.playing(false);
    assert_eq!(t.wait(100.0), NOTHING);
    assert_eq!(t.ears(IN, IN), ["go on"]);
    // Once is enough.
    assert_eq!(t.ears(IN, IN), NOTHING);
    // Out and in again within a moment.
    t.playing(true);
    assert_eq!(t.ears(IN, OUT), ["pause"]);
    t.playing(false).wait(0.2);
    assert_eq!(t.ears(IN, IN), ["go on"]);
}
#[test]
fn going_on_with_one_bud_and_then_that_one_comes_out() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    // The person presses play and listens with the right one for a while.
    t.playing(false).go(In::Look);
    t.wait(5.0);
    t.playing(true).go(In::Look);
    t.wait(1200.0);
    assert_eq!(t.ears(OUT, OUT), ["pause"]);
    t.playing(false);
    t.go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false));
    t.wait(10.0);
    assert_eq!(t.ears(OUT, IN), ["go on"]);
}
/// As it happened on 30 December: the right bud was in again, but nobody had said so. Then the left one came out, and one message told both.
#[test]
fn in_again_and_the_other_one_out_in_the_same_message() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.ears(IN, OUT), ["pause"]);
    t.playing(false);
    t.go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false));
    t.wait(15.0);
    assert_eq!(t.ears(OUT, IN), NOTHING);
    assert_eq!(t.wait(5.0), NOTHING);
    assert_eq!(t.ears(IN, IN), ["go on"]);
    // The person has gone on by hand meanwhile. Then it pauses, and that's all.
    t.playing(true);
    assert_eq!(t.ears(IN, OUT), ["pause"]);
    t.playing(false).go(In::Look);
    t.wait(5.0);
    t.playing(true).go(In::Look);
    t.wait(60.0);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    t.playing(false);
    assert_eq!(t.wait(5.0), NOTHING);
    assert_eq!(t.ears(IN, IN), ["go on"]);
}
#[test]
fn an_old_absence_does_not_spoil_the_next_pause() {
    // Headphones that don't say whether they are worn at first, back after an hour.
    let mut t = T::new(true);
    t.playing(true).pair(|p| p.ears = Ears::default());
    assert_eq!(t.gone(false), ["pause"]);
    t.playing(false).wait(3600.0);
    t.back(true);
    t.playing(true).pair(|p| p.ears = Ears { left: IN, right: IN });
    t.go(In::Look);
    t.wait(60.0);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    t.playing(false);
    assert_eq!(t.ears(IN, IN), ["go on"]);
}
#[test]
fn six_minutes_later_it_stays_quiet() {
    let mut t = T::new(true);
    t.playing(true).ears(OUT, IN);
    t.playing(false).wait(360.0);
    assert_eq!(t.ears(IN, IN), NOTHING);
    // Never go on, if the person wants it so.
    t.set(|s| s.pods.resume_minutes = 0).playing(true);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    t.playing(false);
    assert_eq!(t.ears(IN, IN), NOTHING);
}
#[test]
fn nothing_was_playing_so_nothing_goes_on() {
    let mut t = T::new(true);
    t.playing(false);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    t.go(In::Event(Event::Media(MediaEvent::PausedByUs(0)), false));
    assert_eq!(t.ears(IN, IN), NOTHING);
}
#[test]
fn a_strangers_ears_do_nothing() {
    for sure in [Sure::No, Sure::Several] {
        let mut t = T::new(true);
        t.playing(true).pair(|p| p.sure = sure);
        assert_eq!(t.ears(OUT, OUT), NOTHING, "{sure:?}");
    }
    // The only one of its model is enough while it's connected here, and not otherwise.
    let mut t = T::new(true);
    t.playing(true).pair(|p| p.sure = Sure::Likely);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    let mut t = T::new(false);
    t.playing(true).pair(|p| p.sure = Sure::Likely);
    t.ears(IN, IN);
    assert_eq!(t.ears(OUT, IN), NOTHING);
}
#[test]
fn only_while_the_sound_is_on_them() {
    let mut t = T::new(true);
    t.playing(true);
    let v = Arc::make_mut(&mut t.w.sound);
    (v.outputs[0].default, v.outputs[1].default) = (false, true);
    assert_eq!(t.ears(OUT, OUT), NOTHING);
    let mut t = T::new(true);
    t.playing(true).set(|s| s.pods.pause = AutoPause::Never);
    assert_eq!(t.ears(OUT, OUT), NOTHING);
}
#[test]
fn a_first_reading_is_not_a_bud_coming_out() {
    let mut t = T::new(true);
    t.playing(true).pair(|p| p.ears = Ears::default());
    assert_eq!(t.ears(OUT, None), NOTHING);
    assert_eq!(t.ears(None, IN), NOTHING);
}
#[test]
fn both_out_waits_for_the_second_one() {
    let mut t = T::new(true);
    t.playing(true).set(|s| s.pods.pause = AutoPause::BothOut);
    assert_eq!(t.ears(OUT, IN), NOTHING);
    assert_eq!(t.ears(OUT, OUT), ["pause"]);
    t.playing(false);
    assert_eq!(t.ears(OUT, IN), ["go on"]);

    // Newer models: only one bud reports. The other one may still be in.
    let mut t = T::new(true);
    t.playing(true).set(|s| s.pods.pause = AutoPause::BothOut).pair(|p| p.ears = Ears { left: IN, right: None });
    assert_eq!(t.ears(OUT, None), NOTHING);
    assert_eq!(t.ears(None, IN), NOTHING, "the other one takes over and is in");
    assert_eq!(t.wait(5.0), NOTHING);
    t.pair(|p| p.ears = Ears { left: IN, right: None });
    assert_eq!(t.ears(OUT, None), NOTHING);
    assert_eq!(t.wait(5.0), ["pause"], "nobody said it is in");
}
#[test]
fn the_other_bud_taking_over_is_not_back_in() {
    let mut t = T::new(true);
    t.playing(true).pair(|p| p.ears = Ears { left: IN, right: None });
    assert_eq!(t.ears(OUT, None), ["pause"]);
    t.playing(false);
    assert_eq!(t.ears(None, IN), NOTHING);
    assert_eq!(t.ears(IN, None), ["go on"], "the one that came out is back");
}
#[test]
fn quieter_instead_of_paused_leaves_calls_alone() {
    let mut t = T::new(true);
    t.set(|s| s.pods.quieter_instead = true).playing(true).program("Discord", true).program("Firefox", true);
    assert_eq!(t.ears(OUT, IN), ["lower firefox.exe", "lower spotify.exe"]);
    assert_eq!(t.ears(OUT, OUT), NOTHING);
    assert_eq!(t.ears(IN, OUT), ["raise firefox.exe", "raise spotify.exe"]);
    // The limit and the blast guard are both switched off, so nobody turns anything down. Then it's paused, or it would simply go on.
    t.ears(IN, IN);
    Arc::make_mut(&mut t.w.loud).on = false;
    assert_eq!(t.ears(OUT, IN), ["pause"]);
}
#[test]
fn a_game_is_muted_when_there_is_nothing_to_pause() {
    let mut t = T::new(true);
    t.set(|s| s.pods.mute_games = true).playing(false).program("Fortnite", true);
    assert_eq!(t.ears(OUT, IN), ["pause", "mute fortnite.exe"]);
    assert_eq!(t.ears(IN, IN), ["unmute fortnite.exe"]);
    // Music beside it is paused, and the game goes silent all the same.
    t.playing(true).program("Fortnite", true);
    assert_eq!(t.ears(OUT, IN), ["pause", "mute fortnite.exe"]);
    t.ears(IN, IN);
    // Muted by the person: hands off, also afterwards.
    t.playing(false).program("Fortnite", true);
    Arc::make_mut(&mut t.w.loud).programs[0].muted = true;
    assert_eq!(t.ears(OUT, IN), ["pause"]);
}
#[test]
fn a_muted_game_is_heard_again_on_the_speakers() {
    let mut t = T::new(true);
    t.set(|s| s.pods.mute_games = true).playing(false).program("Fortnite", true);
    t.ears(OUT, OUT);
    assert!(t.gone(false).contains(&"unmute fortnite.exe".into()));
}
#[test]
fn over_to_the_speakers_pauses_first() {
    let mut t = T::new(true);
    t.set(|s| s.pods.to_speakers = true).playing(true);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    t.playing(false);
    assert_eq!(t.ears(OUT, OUT), ["to demo-speakers"]);
    let v = Arc::make_mut(&mut t.w.sound);
    (v.outputs[0].default, v.outputs[1].default) = (false, true);
    assert_eq!(t.sound(SoundEvent::OutputChanged { from: Some("demo-airpods".into()), to: "demo-speakers".into(), asked: true }), NOTHING);
    // Back in: first the sound, then the music.
    assert_eq!(t.ears(IN, OUT), ["to demo-airpods"]);
    t.w.sound = World::made_up(true).sound;
    assert_eq!(t.sound(SoundEvent::OutputChanged { from: Some("demo-speakers".into()), to: "demo-airpods".into(), asked: true }), ["go on"]);
    // Both at once: the pause still comes first.
    t.playing(true);
    assert_eq!(t.ears(OUT, OUT), ["pause", "to demo-speakers"]);
}
/// Never paused, and over to the speakers when both are out: then the case is no reason to pause either.
#[test]
fn the_music_goes_on_where_the_person_wants_it() {
    let mut t = T::new(true);
    t.set(|s| (s.pods.to_speakers, s.pods.pause) = (true, AutoPause::Never)).playing(true).go(In::Look);
    assert_eq!(t.ears(OUT, OUT), ["to demo-speakers"]);
    let v = Arc::make_mut(&mut t.w.sound);
    (v.outputs[0].default, v.outputs[1].default) = (false, true);
    assert_eq!(t.sound(SoundEvent::OutputChanged { from: Some("demo-airpods".into()), to: "demo-speakers".into(), asked: true }), NOTHING);
    t.pair(|p| p.in_case = true);
    t.wait(1.5);
    t.w.sound = World::made_up(false).sound;
    assert_eq!(t.sound(SoundEvent::Disconnected { address: PAIR, asked: false }), NOTHING);
}
#[test]
fn to_the_speakers_the_person_picked() {
    let mut t = T::new(true);
    t.set(|s| (s.pods.to_speakers, s.pods.speakers) = (true, Some("monitor".into()))).playing(false);
    Arc::make_mut(&mut t.w.sound).outputs.push(Endpoint { id: "monitor".into(), ..Default::default() });
    assert!(t.ears(OUT, OUT).contains(&"to monitor".into()));
    // Unplugged by now: the ones from before.
    let mut t = T::new(true);
    t.set(|s| (s.pods.to_speakers, s.pods.speakers) = (true, Some("monitor".into()))).playing(false);
    assert!(t.ears(OUT, OUT).contains(&"to demo-speakers".into()));
}
#[test]
fn the_phones_music_stays_private() {
    let mut t = T::new(true);
    Arc::make_mut(&mut t.w.media).phone = Some("phone".into());
    t.go(In::Look);
    assert!(t.gone(false).contains(&"Phone(None)".into()));
    let mut t = T::new(true);
    t.set(|s| s.sound.phone_private = false);
    Arc::make_mut(&mut t.w.media).phone = Some("phone".into());
    t.go(In::Look);
    assert!(!t.gone(false).contains(&"Phone(None)".into()));
}
#[test]
fn headphones_gone_pauses_once() {
    let mut t = T::new(true);
    t.playing(true).wait(3000.0);
    assert_eq!(t.gone(false), ["pause"], "also when nothing happened for a long time before");
    t.playing(false);
    // Back within two minutes, still in the ears.
    t.wait(30.0);
    assert_eq!(t.back(false), ["go on"]);

    let mut t = T::new(true);
    t.playing(true).set(|s| s.pods.pause_on_disconnect = false);
    assert_eq!(t.gone(false), NOTHING);
}
/// Many headphones don't say whether they are worn. They come and go all day.
#[test]
fn the_second_time_they_leave_is_like_the_first() {
    let mut t = T::new(true);
    Arc::make_mut(&mut t.w.pods).pairs.clear();
    for _ in 0..3 {
        t.playing(true).go(In::Look);
        t.wait(1800.0);
        assert_eq!(t.gone(false), ["pause"]);
        t.playing(false).wait(3600.0);
        t.back(true);
    }
    // AirPods, back after an hour: at first nobody hears where they are, and then there is no event about it.
    let mut t = T::new(true);
    t.playing(true).go(In::Look);
    assert_eq!(t.gone(false), ["pause"]);
    t.playing(false).pair(|p| (p.ears, p.doing) = (Ears::default(), Doing::Unknown));
    t.wait(3600.0);
    t.back(true);
    t.pair(|p| p.ears = Ears { left: IN, right: IN });
    t.pods(PodsEvent::Changed);
    t.playing(true).wait(1800.0);
    assert_eq!(t.gone(false), ["pause"]);
}
#[test]
fn a_disconnect_that_fails_is_no_absence() {
    let mut t = T::new(true);
    t.playing(true).go(In::Look);
    assert_eq!(t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window), ["pause"]);
    t.playing(false);
    assert_eq!(t.go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false)), ["disconnect"]);
    t.wait(30.0);
    // They didn't let go. The person presses play and listens on, until the battery is empty.
    t.playing(true).go(In::Look);
    t.wait(1800.0);
    assert_eq!(t.gone(false), ["pause"]);
}
/// Old players and frozen ones aren't in the list. The meters hear them all the same.
#[test]
fn what_only_the_meters_hear_is_paused_every_time() {
    let mut t = T::new(true);
    Arc::make_mut(&mut t.w.media).players.clear();
    let sounds = |t: &mut T, on| {
        t.program("Spotify", on);
        t.go(In::Look)
    };
    sounds(&mut t, true);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    // Goes on with one bud, and then that one comes out, too.
    sounds(&mut t, false);
    t.wait(5.0);
    sounds(&mut t, true);
    t.wait(1200.0);
    assert_eq!(t.ears(OUT, OUT), ["pause"]);
    t.go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false));
    sounds(&mut t, false);
    t.wait(5.0);
    assert_eq!(t.ears(IN, OUT), ["go on"], "it was paused by us, although it isn't in the list");
    sounds(&mut t, true);
    t.wait(1200.0);
    assert_eq!(t.gone(false), ["pause"]);
}
#[test]
fn another_pair_has_an_absence_of_its_own() {
    let mut t = T::new(true);
    t.playing(true).ears(OUT, IN);
    t.playing(false).wait(60.0);
    // The other pair takes over, and the music goes on in it.
    const MAX: u64 = 0xB0;
    let s = Arc::make_mut(&mut t.w.sound);
    s.headsets.push(Headset { address: MAX, name: "Max".into(), connected: true, ready: true, ..Default::default() });
    s.outputs.iter_mut().for_each(|o| o.default = false);
    s.outputs.push(Endpoint { id: "max".into(), device: "Max".into(), address: Some(MAX), default: true, ..Default::default() });
    t.sound(SoundEvent::Connected { address: MAX, asked: true });
    t.playing(true).go(In::Look);
    t.wait(600.0);
    let s = Arc::make_mut(&mut t.w.sound);
    s.outputs.retain(|o| o.id != "max");
    s.outputs[1].default = true;
    assert_eq!(t.sound(SoundEvent::Disconnected { address: MAX, asked: false }), ["pause"]);
}
/// The last way of Fix sound sends them away for some seconds.
#[test]
fn fix_sound_pauses_and_goes_on() {
    let fixed = |ok| SoundEvent::Fixed { step: 4, ok };
    let paused = |t: &mut T| {
        t.playing(true).go(In::Look);
        assert_eq!(t.sound(SoundEvent::SentAway(PAIR)), ["pause"]);
        t.playing(false).go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false));
    };
    let mut t = T::new(true);
    paused(&mut t);
    assert_eq!(t.wait(12.0), NOTHING);
    assert_eq!(t.sound(fixed(true)), ["go on", "show Fixed"]);
    // And the next time they leave it's an absence like any other.
    t.playing(true).wait(600.0);
    assert_eq!(t.gone(false), ["pause"]);
    // They didn't come back: nothing goes on, unless they come after all.
    let mut t = T::new(true);
    paused(&mut t);
    t.gone(true);
    assert_eq!(t.sound(fixed(false)), ["show Fixed"]);
    t.wait(20.0);
    assert!(t.back(false).contains(&"go on".into()));
    // A bud came out meanwhile.
    let mut t = T::new(true);
    paused(&mut t);
    t.ears(OUT, IN);
    assert_eq!(t.sound(fixed(true)), ["show Fixed"]);
    assert_eq!(t.ears(IN, IN), ["go on"]);
    // Nothing played, or the person paused it before: it stays quiet.
    let mut t = T::new(true);
    t.playing(false).go(In::Look);
    assert_eq!((t.sound(SoundEvent::SentAway(PAIR)), t.sound(fixed(true))), (vec![], vec!["show Fixed".to_string()]));
}
/// Our own switch for Bluetooth, as a shortcut or on the command line.
#[test]
fn bluetooth_goes_off_after_the_players_are_quiet() {
    let off = |t: &mut T| t.go(In::Asked(Cmd::Sound(SoundCmd::Bluetooth(false)), From::Key));
    let mut t = T::new(true);
    t.playing(true).go(In::Look);
    assert_eq!(off(&mut t), ["pause"]);
    t.playing(false);
    assert_eq!(t.go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false)), ["Bluetooth(false)"]);
    assert_eq!(t.gone(false), NOTHING);
    // A player that doesn't answer doesn't hold it up, and on the speakers there is nothing to wait for.
    let mut t = T::new(true);
    t.playing(true).go(In::Look);
    off(&mut t);
    assert_eq!(t.wait(1.0), ["Bluetooth(false)"]);
    let mut t = T::new(false);
    t.playing(true).go(In::Look);
    assert_eq!(off(&mut t), ["Bluetooth(false)"]);
    // On again within the same moment: then it stays on.
    let mut t = T::new(true);
    t.playing(true).go(In::Look);
    off(&mut t);
    assert_eq!(t.go(In::Asked(Cmd::Sound(SoundCmd::Bluetooth(true)), From::Key)), ["Bluetooth(true)"]);
    assert_eq!(t.wait(5.0), NOTHING);
}
#[test]
fn into_the_case_and_out_again() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.ears(OUT, OUT), ["pause"]);
    t.playing(false).pair(|p| p.in_case = true);
    assert_eq!(t.gone(false), NOTHING, "it is paused already, and asking again would forget what");
    t.wait(100.0);
    t.pair(|p| p.in_case = false);
    assert_eq!(t.back(true), ["show Connected"], "not in the ears yet");
    assert_eq!(t.ears(IN, IN), ["go on"]);
}
#[test]
fn locking_never_pauses() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.go(In::Locked(true)), NOTHING);
    assert_eq!(t.wait(600.0), NOTHING);
    assert_eq!(t.go(In::Locked(false)), NOTHING);
    // But when they really go, the speakers stay quiet, locked or not.
    t.go(In::Locked(true));
    assert_eq!(t.gone(false), ["pause"]);
}
#[test]
fn sleep_pauses_and_nothing_starts_by_itself_afterwards() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.go(In::Sleep), ["pause"]);
    t.playing(false).pair(|p| p.doing = Doing::Idle);
    assert_eq!(t.go(In::Wake), ["forget"]);
    assert_eq!(t.go(In::Wake), NOTHING, "once is enough");
    t.go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false));
    t.gone(false);
    assert_eq!((t.back(false), t.wait(100.0)), (vec![], vec![]));
}
/// Windows' sound service starts again, and for a moment there is no output at all.
#[test]
fn a_moment_without_any_output_forgets_nothing() {
    let start = || {
        let mut t = T::new(true);
        t.playing(true).go(In::Look);
        let s = Arc::make_mut(&mut t.w.sound);
        (s.outputs, s.headsets[0].connected) = (vec![], false);
        assert_eq!(t.go(In::Look), NOTHING);
        t
    };
    // It takes its time, and then they are missing.
    let mut t = start();
    t.wait(20.0);
    assert_eq!(t.gone(false), ["pause"]);
    // The PC goes to sleep in the middle of it.
    let mut t = start();
    t.wait(0.5);
    assert_eq!(t.go(In::Sleep), ["pause"]);
}
/// Back in the ear, and the lid goes shut before a slow player has begun again.
#[test]
fn going_on_and_going_to_sleep_at_once() {
    let mut t = T::new(true);
    t.playing(true).ears(OUT, IN);
    t.playing(false).wait(10.0);
    assert_eq!(t.ears(IN, IN), ["go on"]);
    t.wait(0.5);
    assert_eq!(t.go(In::Sleep), ["pause"]);
    // Long after that nothing plays, so there is nothing to pause.
    let mut t = T::new(true);
    t.playing(true).ears(OUT, IN);
    t.playing(false).wait(10.0);
    t.ears(IN, IN);
    t.wait(60.0);
    assert_eq!(t.go(In::Sleep), NOTHING);
}
#[test]
fn another_output_by_hand_makes_our_pause_void() {
    let mut t = T::new(true);
    t.playing(true).ears(OUT, IN);
    let v = Arc::make_mut(&mut t.w.sound);
    (v.outputs[0].default, v.outputs[1].default) = (false, true);
    assert_eq!(t.sound(SoundEvent::OutputChanged { from: Some("demo-airpods".into()), to: "demo-speakers".into(), asked: false }), ["forget"]);
    assert_eq!(t.ears(IN, IN), NOTHING);
}
#[test]
fn play_on_connect_waits_for_the_sound() {
    let mut t = T::new(false);
    t.set(|s| s.pods.play_on_connect = true).playing(false);
    t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window);
    Arc::make_mut(&mut t.w.sound).headsets[0].connected = true;
    assert_eq!(t.sound(SoundEvent::Connected { address: PAIR, asked: true }), ["show Connected"]);
    t.w.sound = World::made_up(true).sound;
    assert_eq!(t.go(In::Look), ["play"]);
    // Nobody asked for this one, so no music.
    t.gone(false);
    t.wait(300.0);
    assert!(!t.back(false).contains(&"play".into()));
}
#[test]
fn our_own_button_pauses_before_it_disconnects() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window), ["pause"]);
    t.playing(false);
    assert_eq!(t.go(In::Event(Event::Media(MediaEvent::PausedByUs(1)), false)), ["disconnect"]);
    // A player that doesn't answer doesn't hold it up.
    let mut t = T::new(true);
    t.playing(true).asked(AppCmd::ToggleHeadphones(PAIR), From::Window);
    assert_eq!(t.wait(1.0), ["disconnect"]);
    // Windows doesn't list the player, because another one is frozen. But it can be heard.
    let mut t = T::new(true);
    t.playing(true);
    Arc::make_mut(&mut t.w.media).players.clear();
    assert_eq!(t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window), ["pause"]);
    // Nothing plays: at once.
    let mut t = T::new(true);
    t.playing(false);
    assert_eq!(t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window), ["disconnect"]);
}

// ── connections ─────────────────────────────────────────────────────────────────────────────────────────────────────────────

fn taken_out(t: &mut T, doing: Doing) -> Vec<String> {
    t.pair(|p| (p.in_case, p.doing) = (false, doing));
    t.pods(PodsEvent::TakenOut(PAIR))
}
#[test]
fn out_of_the_case_connects_only_when_free_for_a_while() {
    let mut t = T::new(false);
    assert_eq!((taken_out(&mut t, Doing::Free), t.wait(60.0)), (vec![], vec![]), "off at first");
    let on = |t: &mut T| {
        t.set(|s| s.pods.connect = AutoConnect::Yes);
        t.pair(|p| (p.in_case, p.doing) = (true, Doing::Free));
        // In the case for an hour, and free all the time.
        t.go(In::Look);
        t.wait(3600.0);
    };
    on(&mut t);
    assert_eq!(taken_out(&mut t, Doing::Free), NOTHING);
    assert_eq!(t.wait(4.0), NOTHING, "the phone may still take them");
    assert_eq!(t.wait(2.0), ["connect"]);

    // The phone took them within these seconds: only a click may take them away.
    let mut t = T::new(false);
    on(&mut t);
    taken_out(&mut t, Doing::Free);
    t.wait(2.0);
    t.pair(|p| p.doing = Doing::Idle);
    assert_eq!(t.pods(PodsEvent::Changed), ["show AskConnect"]);
    assert_eq!(t.wait(60.0), NOTHING);

    for doing in [Doing::Playing, Doing::Call] {
        let mut t = T::new(false);
        on(&mut t);
        assert_eq!((taken_out(&mut t, doing), t.wait(60.0)), (vec![], vec![]), "{doing:?}");
    }
    // Back in the case before it happened.
    let mut t = T::new(false);
    on(&mut t);
    taken_out(&mut t, Doing::Free);
    t.pair(|p| p.in_case = true);
    assert_eq!(t.wait(60.0), NOTHING);
}
#[test]
fn an_event_may_be_quicker_than_the_view() {
    // The view still says "in the case" and "in the ear" when these come.
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Yes).pair(|p| (p.in_case, p.doing) = (true, Doing::Free));
    assert_eq!(t.pods(PodsEvent::TakenOut(PAIR)), NOTHING);
    t.pair(|p| p.in_case = false);
    assert_eq!(t.wait(10.0), ["connect"]);
    let mut t = T::new(true);
    t.playing(true).set(|s| s.pods.pause = AutoPause::BothOut).pair(|p| p.ears = Ears { left: IN, right: None });
    assert_eq!(t.pods(PodsEvent::Ears { address: PAIR, before: Ears { left: IN, right: None }, now: Ears { left: OUT, right: None } }), NOTHING);
    t.pair(|p| p.ears = Ears { left: OUT, right: None });
    assert_eq!(t.wait(5.0), ["pause"]);
}
#[test]
fn a_try_without_an_answer_ends() {
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Yes);
    taken_out(&mut t, Doing::Free);
    assert_eq!(t.wait(100.0), ["connect"]);
    t.wait(100.0);
    taken_out(&mut t, Doing::Free);
    assert_eq!(t.wait(10.0), ["connect"]);
}
#[test]
fn asking_comes_at_once_and_only_once() {
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Ask);
    assert_eq!(taken_out(&mut t, Doing::Free), ["show AskConnect"]);
    t.wait(3.0);
    assert_eq!(t.ears(IN, IN), NOTHING);
    t.wait(300.0);
    // Put in again while the phone has them: the person wants to hear the phone.
    t.ears(OUT, OUT);
    t.pair(|p| p.doing = Doing::Idle);
    assert_eq!(t.ears(IN, IN), NOTHING);
    t.ears(OUT, OUT);
    t.pair(|p| p.doing = Doing::Free);
    assert_eq!(t.ears(IN, IN), ["show AskConnect"]);
    // The card of the open case has the same button already.
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Ask);
    t.pods(PodsEvent::CaseOpened(PAIR));
    t.wait(2.0);
    assert_eq!(taken_out(&mut t, Doing::Free), NOTHING);
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Ask);
    assert_eq!(taken_out(&mut t, Doing::Playing), NOTHING, "in use on the phone");
}
#[test]
fn not_right_after_the_person_disconnected() {
    let mut t = T::new(true);
    t.set(|s| s.pods.connect = AutoConnect::Yes).playing(false);
    t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window);
    t.gone(true);
    t.wait(30.0);
    assert_eq!((taken_out(&mut t, Doing::Free), t.wait(20.0)), (vec![], vec![]));
    t.wait(20.0);
    taken_out(&mut t, Doing::Free);
    assert_eq!(t.wait(10.0), ["connect"]);
    // In Windows' own settings it counts the same.
    let mut t = T::new(true);
    t.set(|s| s.pods.connect = AutoConnect::Yes).playing(false);
    t.gone(false);
    t.ended(Ended::Windows);
    assert_eq!((taken_out(&mut t, Doing::Free), t.wait(20.0)), (vec![], vec![]));
}
/// Sleeping ends connections, too, and Windows says that it was itself. That's nobody's wish.
#[test]
fn after_waking_up_they_connect_as_always() {
    for told_late in [false, true] {
        let mut t = T::new(true);
        t.set(|s| s.pods.connect = AutoConnect::Yes).playing(false);
        t.go(In::Sleep);
        t.gone(false);
        if !told_late {
            t.ended(Ended::Windows);
        }
        t.now = Now { at: t.now.at + s(8 * 3600), wall: t.now.wall + s(8 * 3600) };
        t.go(In::Wake);
        if told_late {
            t.ended(Ended::Windows);
        }
        t.wait(10.0);
        taken_out(&mut t, Doing::Free);
        assert_eq!(t.wait(10.0), ["connect"], "{told_late}");
    }
}
#[test]
fn three_tries_and_no_word_about_it() {
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Yes);
    taken_out(&mut t, Doing::Free);
    let mut tries = 0;
    for _ in 0..5 {
        let o = t.wait(30.0);
        assert!(o.iter().all(|x| x == "connect") && o.len() <= 1, "{o:?}");
        tries += o.len();
        if !o.is_empty() {
            assert_eq!(t.sound(SoundEvent::ConnectFailed(PAIR, "no".into())), NOTHING);
        }
    }
    assert_eq!(tries, 3);
    // Asked for by a click it's worth a word.
    t.asked(AppCmd::ToggleHeadphones(PAIR), From::Menu);
    assert_eq!(t.sound(SoundEvent::ConnectFailed(PAIR, "no".into())), ["show ConnectFailed"]);
}
#[test]
fn a_locked_pc_waits_for_the_person() {
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Yes);
    t.go(In::Locked(true));
    taken_out(&mut t, Doing::Free);
    assert_eq!(t.wait(60.0), NOTHING);
    assert_eq!(t.go(In::Locked(false)), ["connect"]);
    t.sound(SoundEvent::ConnectFailed(PAIR, "no".into()));
    // Much later nobody expects it any more.
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Yes);
    t.go(In::Locked(true));
    taken_out(&mut t, Doing::Free);
    t.wait(600.0);
    assert_eq!((t.go(In::Locked(false)), t.wait(60.0)), (vec![], vec![]));
}
#[test]
fn several_pairs_nearby_do_nothing_by_themselves() {
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Yes).pair(|p| p.sure = Sure::Several);
    assert_eq!((taken_out(&mut t, Doing::Free), t.wait(60.0)), (vec![], vec![]));
    // Probably ours, but others are near and it isn't close.
    let mut t = T::new(false);
    t.set(|s| s.pods.connect = AutoConnect::Yes).pair(|p| (p.sure, p.signal) = (Sure::Likely, Some(-72)));
    Arc::make_mut(&mut t.w.pods).nearby = 3;
    assert_eq!((taken_out(&mut t, Doing::Free), t.wait(60.0)), (vec![], vec![]));
}
#[test]
fn real_sound_fetches_them_a_ping_does_not() {
    let start = || {
        let mut t = T::new(false);
        t.set(|s| s.pods.connect_on_play = true).playing(false);
        t.ears(IN, IN);
        t.pair(|p| p.doing = Doing::Free);
        t.wait(20.0);
        t
    };
    let mut t = start();
    t.playing(true).go(In::Look);
    t.wait(1.0);
    t.playing(false).go(In::Look);
    assert_eq!(t.wait(20.0), NOTHING, "a ping");
    t.playing(true).go(In::Look);
    assert_eq!(t.wait(20.0), ["connect"]);
    // The person sends them away while it still plays: that's an answer.
    t.back(true);
    t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window);
    t.gone(true);
    t.playing(true).pair(|p| p.doing = Doing::Free);
    assert_eq!(t.wait(600.0), NOTHING);

    // Lying on the table.
    let mut t = start();
    t.ears(OUT, OUT);
    t.playing(true).go(In::Look);
    assert_eq!(t.wait(60.0), NOTHING);
}
/// In the ears, something else has them, and nothing plays here yet.
fn held_by_the_phone(doing: Doing) -> T {
    let mut t = T::new(false);
    t.set(|s| s.pods.connect_on_play = true).playing(false);
    t.ears(IN, IN);
    t.pair(|p| p.doing = doing);
    t.pods(PodsEvent::Changed);
    t.wait(100.0);
    t
}
fn there(t: &mut T, doing: Doing) -> Vec<String> {
    t.pair(|p| p.doing = doing);
    t.pods(PodsEvent::Changed)
}
/// An iPhone nearby has them nearly always, and mostly it's quiet.
#[test]
fn music_fetches_them_from_a_quiet_phone() {
    let mut t = held_by_the_phone(Doing::Idle);
    t.playing(true).go(In::Look);
    assert_eq!(t.wait(2.0), NOTHING, "it could still be a ping");
    assert_eq!(t.wait(2.0), ["connect"]);

    for busy in [Doing::Playing, Doing::Call, Doing::Unknown] {
        // Something sounds there, or nobody knows: no question either.
        let mut t = held_by_the_phone(busy);
        t.playing(true).go(In::Look);
        assert_eq!(t.wait(300.0), NOTHING, "{busy:?}");
        // Then it's quiet there, but not for ten seconds without a break.
        assert_eq!((there(&mut t, Doing::Idle), t.wait(8.0)), (vec![], vec![]), "{busy:?}");
        assert_eq!((there(&mut t, busy), there(&mut t, Doing::Idle), t.wait(8.0)), (vec![], vec![], vec![]), "{busy:?}");
        assert_eq!(t.wait(3.0), ["connect"], "{busy:?}");
    }
    // The film is over before the ten seconds are.
    let mut t = held_by_the_phone(Doing::Playing);
    t.playing(true).go(In::Look);
    there(&mut t, Doing::Idle);
    t.wait(8.0);
    t.playing(false).go(In::Look);
    assert_eq!(t.wait(100.0), NOTHING);

    // Off, as it is for new people. Or lying on the table.
    let mut t = held_by_the_phone(Doing::Idle);
    t.set(|s| s.pods.connect_on_play = Settings::fresh().pods.connect_on_play).playing(true).go(In::Look);
    assert_eq!(t.wait(300.0), NOTHING);
    let mut t = held_by_the_phone(Doing::Idle);
    t.ears(OUT, OUT);
    t.playing(true).go(In::Look);
    assert_eq!(t.wait(300.0), NOTHING);
    // A game or somebody's voice is no film. The phone could need them, so ask.
    for name in ["Fortnite", "Discord"] {
        let mut t = held_by_the_phone(Doing::Idle);
        t.program(name, true).go(In::Look);
        assert_eq!(t.wait(300.0), ["show AskConnect"], "{name}");
    }
}
#[test]
fn whoever_takes_them_back_at_once_keeps_them_for_an_hour() {
    let film = |t: &mut T| {
        t.playing(true).go(In::Look);
        t.wait(10.0)
    };
    let fetched = || {
        let mut t = held_by_the_phone(Doing::Idle);
        assert_eq!(film(&mut t), ["connect"]);
        t.back(true);
        t
    };
    let mut t = fetched();
    t.wait(30.0);
    t.gone(false);
    t.playing(false);
    there(&mut t, Doing::Idle);
    // Neither the next film nor putting them in again changes that.
    t.wait(600.0);
    assert_eq!(film(&mut t), NOTHING);
    t.ears(OUT, OUT);
    t.ears(IN, IN);
    assert_eq!(t.wait(600.0), NOTHING);
    t.playing(false).go(In::Look);
    t.wait(3000.0);
    assert_eq!(film(&mut t), ["connect"], "an hour later it may try again");

    // They stayed for a while, and then came a call: the next film may have them again.
    let mut t = fetched();
    t.wait(1800.0);
    t.gone(false);
    t.playing(false);
    there(&mut t, Doing::Call);
    t.wait(200.0);
    there(&mut t, Doing::Idle);
    t.wait(20.0);
    assert_eq!(film(&mut t), ["connect"]);
    // Put into the case within the minute: nobody took them.
    let mut t = fetched();
    t.wait(20.0);
    t.ears(OUT, OUT);
    t.playing(false).gone(false);
    t.wait(100.0);
    t.ears(IN, IN);
    there(&mut t, Doing::Idle);
    t.wait(20.0);
    assert_eq!(film(&mut t), ["connect"]);
    // A click always counts.
    let mut t = fetched();
    t.gone(false);
    t.playing(false);
    assert_eq!(t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window), ["connect"]);
}
#[test]
fn the_phone_gets_them_back_when_it_is_quiet() {
    let mut t = T::new(true);
    t.playing(true).set(|s| s.pods.give_back = Some(10));
    t.go(In::Look);
    // A long film without any event, and then the end.
    assert_eq!(t.wait(7200.0), NOTHING);
    t.playing(false).go(In::Look);
    assert_eq!(t.wait(590.0), NOTHING);
    assert_eq!(t.wait(20.0), ["disconnect"]);
    // Off at first.
    let mut t = T::new(true);
    t.playing(false);
    assert_eq!(t.wait(7200.0), NOTHING);
    // A call in which nobody speaks isn't quiet.
    let mut t = T::new(true);
    t.playing(false).set(|s| s.pods.give_back = Some(1));
    Arc::make_mut(&mut t.w.sound).in_call_quality = Some((PAIR, ProgramKey("discord.exe".into()), "Discord".into()));
    t.go(In::Look);
    assert_eq!(t.wait(7200.0), NOTHING);
}
#[test]
fn windows_took_them_from_the_phone() {
    let quiet = |t: &mut T| {
        (t.w.loud, t.w.media) = Default::default();
        t.pair(|p| p.doing = Doing::Playing);
        t.pods(PodsEvent::Changed)
    };
    // Right after signing in, already connected, and the phone is playing.
    let mut t = T::with(true, Some(s(20)), State::default(), |_| {});
    assert_eq!(quiet(&mut t), ["disconnect"]);

    // Waking up counts, too. Nothing is known about them at first.
    let mut t = T::new(false);
    t.playing(false).pair(|p| p.doing = Doing::Unknown);
    t.go(In::Wake);
    assert_eq!(t.back(false), NOTHING, "no word until it's clear whether they stay");
    t.pair(|p| p.doing = Doing::Call);
    assert_eq!(t.pods(PodsEvent::Changed), ["disconnect"]);

    // Asked for: they stay.
    let mut t = T::new(false);
    t.go(In::Wake);
    t.asked(AppCmd::ToggleHeadphones(PAIR), From::Window);
    t.back(true);
    assert_eq!(quiet(&mut t), NOTHING);
    // In the middle of the day: they stay.
    let mut t = T::new(false);
    t.back(false);
    assert_eq!(quiet(&mut t), NOTHING);
    // We play on them ourselves, so "playing" means us.
    let mut t = T::with(true, Some(s(20)), State::default(), |_| {});
    (t.w.loud, t.w.media) = (World::made_up(true).loud, World::made_up(true).media);
    t.playing(true).pair(|p| p.doing = Doing::Playing);
    t.pods(PodsEvent::Changed);
    assert_eq!(quiet(&mut t), NOTHING);
    // The person doesn't want it.
    let mut t = T::with(true, Some(s(20)), State::default(), |s| s.pods.leave_with_phone = false);
    assert_eq!(quiet(&mut t), NOTHING);
}
#[test]
fn moved_to_the_phone() {
    let left = |t: &mut T, how, doing, ears| {
        t.playing(false).gone(false);
        t.wait(1.0);
        let (wall, mut o) = (t.now.wall, t.ended(how));
        t.wait(2.0);
        t.pair(|p| (p.doing, p.ears, p.heard) = (doing, ears, Some(wall + s(2))));
        o.extend(t.pods(PodsEvent::Changed));
        o
    };
    let (both, none) = (Ears { left: IN, right: IN }, Ears { left: OUT, right: OUT });
    assert_eq!(left(&mut T::new(true), Ended::Headset, Doing::Playing, both), ["show Moved"]);
    assert_eq!(left(&mut T::new(true), Ended::Headset, Doing::Playing, none), NOTHING, "put away");
    assert_eq!(left(&mut T::new(true), Ended::Headset, Doing::Free, both), NOTHING, "nobody has them");
    assert_eq!(left(&mut T::new(true), Ended::Us, Doing::Playing, both), NOTHING);
    assert_eq!(left(&mut T::new(true), Ended::Windows, Doing::Playing, both), NOTHING);
    // Old news from before they left doesn't count.
    let mut t = T::new(true);
    t.playing(false).gone(false);
    t.wait(1.0);
    t.ended(Ended::Headset);
    t.pair(|p| p.doing = Doing::Playing);
    let old = t.now.wall - s(5);
    t.pair(|p| p.heard = Some(old));
    assert_eq!(t.pods(PodsEvent::Changed), NOTHING);
    assert_eq!(t.wait(60.0), NOTHING);
}

// ── notes ───────────────────────────────────────────────────────────────────────────────────────────────────────────────────

#[test]
fn the_case_card() {
    let mut t = T::new(false);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), ["show Case"]);
    // Several pairs: say so, twice a day at most.
    t.pair(|p| p.sure = Sure::Several);
    t.wait(20.0);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), ["show Several"]);
    t.wait(20.0);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), NOTHING);
    // In use on this PC: only the small one.
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), ["show Connected"]);
    // Switched off, or a pair the person doesn't want to see.
    let mut t = T::new(false);
    t.set(|s| s.pods.card = false);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), NOTHING);
    t.set(|s| {
        s.pods.card = true;
        s.pairs.insert(address_key(PAIR), Pair { ignore: true, ..Default::default() });
    });
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), NOTHING);
}
#[test]
fn connected_is_said_once() {
    let mut t = T::new(false);
    t.playing(false);
    assert_eq!(t.back(false), ["show Connected"]);
    // A short drop-out isn't a new connection.
    t.wait(100.0);
    t.gone(false);
    t.wait(5.0);
    assert_eq!(t.back(false), NOTHING);
    // Connected before we started: no news.
    let mut t = T::new(true);
    assert_eq!(t.sound(SoundEvent::Connected { address: PAIR, asked: false }), NOTHING);
}
#[test]
fn nothing_in_the_middle_of_a_film() {
    let mut t = T::new(false);
    t.seen = Seen { covered: true, ..Default::default() };
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), NOTHING);
    assert_eq!(t.go(In::Show(Show::Case(PAIR))), ["show Case"], "asked for with a key");
    t.seen = Seen::default();
    t.wait(60.0);
    // A low battery is still worth knowing afterwards.
    let mut t = T::new(true);
    t.seen = Seen { covered: true, ..Default::default() };
    assert_eq!(t.pods(PodsEvent::BatteryLow { address: PAIR, parts: vec![(Part::Left, 10)] }), NOTHING);
    assert_eq!(t.wait(600.0), NOTHING);
    t.seen = Seen::default();
    assert_eq!(t.wait(40.0), ["show BatteryLow"]);
    assert_eq!(t.wait(600.0), NOTHING);
    // But not when they are charging by then.
    t.seen = Seen { covered: true, ..Default::default() };
    t.pods(PodsEvent::BatteryLow { address: PAIR, parts: vec![(Part::Left, 10)] });
    t.seen = Seen::default();
    t.pair(|p| (p.left.as_mut().unwrap().charging, p.right.as_mut().unwrap().charging) = (true, true));
    assert_eq!(t.wait(600.0), NOTHING);
}
#[test]
fn do_not_disturb_hides_only_what_comes_by_itself() {
    let mut t = T::new(true);
    t.seen = Seen { disturb_not: true, ..Default::default() };
    t.playing(false);
    assert_eq!(t.pods(PodsEvent::BatteryLow { address: PAIR, parts: vec![(Part::Left, 10)] }), NOTHING);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), ["show Case"]);
    t.wait(20.0);
    assert_eq!(t.go(In::Event(Event::Loud(LoudEvent::Volume { from: 0.4, to: 0.62, by: By::Person }), false)), ["show Volume"]);
    t.wait(20.0);
    t.gone(false);
    t.wait(100.0);
    assert_eq!(t.back(false), ["show Connected"]);
    // In a game not even these.
    t.seen = Seen { covered: true, ..Default::default() };
    t.wait(20.0);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), NOTHING);
}
#[test]
fn never_two_notes_at_once() {
    let mut t = T::new(true);
    t.playing(true);
    let low = || PodsEvent::BatteryLow { address: PAIR, parts: vec![(Part::Left, 10)] };
    assert_eq!(t.pods(low()), ["show BatteryLow"]);
    let swipe = In::Event(Event::Loud(LoudEvent::Volume { from: 0.4, to: 0.62, by: By::Person }), false);
    assert_eq!(t.go(swipe.clone()), NOTHING, "the warning is more important");
    assert_eq!(t.go(In::Show(Show::MicMuted(true))), ["show MicMuted"], "but not than an answer to a key");
    t.wait(10.0);
    assert_eq!(t.go(swipe), ["show Volume"]);
    assert_eq!(t.pods(low()), ["show BatteryLow"], "and it replaces a trifle");
}
#[test]
fn the_volume_bar_is_for_the_stem() {
    let volume = |by, hands| In::Event(Event::Loud(LoudEvent::Volume { from: 0.4, to: 0.62, by }), hands);
    let mut t = T::new(true);
    Arc::make_mut(&mut t.w.loud).output.as_mut().unwrap().limit = Some(80.0);
    assert_eq!(t.go(volume(By::Person, true)), NOTHING, "Windows shows its own bar for keys");
    assert_eq!(t.go(volume(By::Person, false)), ["show Volume"]);
    assert_eq!(t.go(volume(By::Us, false)), NOTHING, "dragged in the panel");
    t.wait(5.0);
    assert_eq!(t.go(volume(By::Unknown, false)), NOTHING);
    // Before the headphones leave, the speakers are muted for a moment, and the volume part sees that nobody touched a key.
    t.wait(5.0);
    assert_eq!(t.go(In::Event(Event::Loud(LoudEvent::Volume { from: 0.4, to: 0.4, by: By::Person }), false)), NOTHING);
    assert_eq!(t.wait(1.0), NOTHING);
    let mut t = T::new(false);
    Arc::make_mut(&mut t.w.loud).output.as_mut().unwrap().limit = Some(80.0);
    assert_eq!(t.go(volume(By::Person, false)), NOTHING, "speakers have no stem");
}
/// The person's loudness is a limit at the ear. Whoever turns Windows up there hears nothing of it and should know why.
#[test]
fn louder_in_vain_gets_an_answer() {
    let turn = |from, to, hands| In::Event(Event::Loud(LoudEvent::Volume { from, to, by: By::Person }), hands);
    // What the note says: the loudness, how full the bar is, whether it was in vain.
    let said = |t: &mut T, i: In| {
        let mut all = t.b.step(t.now, &t.w, i, &|_, _| false);
        t.now.at += Duration::from_millis(500);
        all.extend(t.b.step(t.now, &t.w, In::Look, &|_, _| false));
        all.into_iter().find_map(|o| if let Out::Show(Show::Volume { loudness, part, ceiling, .. }, _) = o { Some((loudness.round(), (part * 100.0).round(), ceiling)) } else { None })
    };
    let set = |t: &mut T, volume: f32, loudness: f32, limit: f32| {
        let o = Arc::make_mut(&mut t.w.loud).output.as_mut().unwrap();
        (o.volume, o.loudness, o.limit, o.quietest, o.loudest) = (volume, loudness, Some(limit), 20.0, 100.0);
    };
    for headphones in [true, false] {
        // At the limit, with the keys: Windows' bar goes up, and nothing gets louder.
        let mut t = T::new(headphones);
        set(&mut t, 0.7, 72.0, 72.0);
        assert_eq!(said(&mut t, turn(0.68, 0.7, true)), Some((72.0, 70.0, true)));
        assert_eq!(said(&mut t, turn(0.72, 0.7, true)), None, "quieter is what one hears");
        // Below the limit it gets louder, and Windows says so itself.
        set(&mut t, 0.5, 60.0, 72.0);
        assert_eq!(said(&mut t, turn(0.48, 0.5, true)), None);
    }
    // On the stem there's always a bar, and at the limit it says why.
    let mut t = T::new(true);
    set(&mut t, 0.5, 60.0, 72.0);
    assert_eq!(said(&mut t, turn(0.44, 0.5, false)), Some((60.0, 50.0, false)));
    set(&mut t, 0.7, 72.0, 72.0);
    assert_eq!(said(&mut t, turn(0.64, 0.7, false)), Some((72.0, 70.0, true)));
    assert_eq!(said(&mut t, turn(0.76, 0.7, false)), Some((72.0, 70.0, false)));
}
/// Our own "louder" and "quieter" move the limit. Windows' volume may stay where it is, so there's no event to wait for.
#[test]
fn a_step_shows_where_the_limit_is_now() {
    let limit = |t: &mut T, l: f32| {
        let o = Arc::make_mut(&mut t.w.loud).output.as_mut().unwrap();
        (o.loudness, o.limit, o.quietest, o.loudest, o.ceiling) = (l, Some(l), 20.0, 100.0, Some(85.0));
    };
    let step = |n, from| In::Asked(Cmd::Loud(LoudCmd::Step(n)), from);
    // What the note says: the number, how full the bar is, whether it's the end of the scale.
    let bar = |t: &mut T, i: In| t.b.step(t.now, &t.w, i, &|_, _| false).into_iter().find_map(|o| if let Out::Show(Show::Volume { loudness, part, ceiling, asked: true, .. }, true) = o { Some((loudness, (part * 100.0).round(), ceiling)) } else { None });
    let changed = || In::Event(Event::Loud(LoudEvent::Changed), false);
    let mut t = T::new(true);
    limit(&mut t, 72.0);
    t.go(In::Look);
    assert_eq!(bar(&mut t, step(1, From::Key)), None, "the volume part needs a moment");
    limit(&mut t, 74.0);
    assert_eq!(bar(&mut t, changed()), Some((74.0, 68.0, false)));
    // It was quicker than we were: the view has the new limit already when we hear of the step.
    limit(&mut t, 76.0);
    assert_eq!(bar(&mut t, step(1, From::Icon)), Some((76.0, 70.0, false)));
    // Three quick ones: all of them are done before we hear of the second. Nobody may read that it was in vain.
    limit(&mut t, 80.0);
    assert_eq!((bar(&mut t, step(1, From::Icon)), bar(&mut t, step(1, From::Icon))), (Some((80.0, 75.0, false)), None));
    t.now.at += Duration::from_millis(450);
    assert_eq!(bar(&mut t, In::Look), Some((80.0, 75.0, false)));
    // The end of the scale, reached now or before.
    limit(&mut t, 85.0);
    assert_eq!((bar(&mut t, step(1, From::Key)), bar(&mut t, step(1, From::Key))), (Some((85.0, 81.0, true)), Some((85.0, 81.0, true))));
    limit(&mut t, 20.0);
    assert_eq!((bar(&mut t, step(-1, From::Key)), bar(&mut t, step(-1, From::Key))), (Some((20.0, 0.0, false)), Some((20.0, 0.0, false))));
    // The panel shows it by itself.
    assert_eq!((t.go(step(1, From::Window)), t.wait(1.0)), (vec![], vec![]));
}
#[test]
fn the_volume_bar_waits_for_the_new_loudness() {
    let mut t = T::new(true);
    let swipe = |to| In::Event(Event::Loud(LoudEvent::Volume { from: 0.62, to, by: By::Person }), false);
    assert_eq!(t.go(swipe(0.7)), NOTHING, "the view still has the old loudness");
    let o = Arc::make_mut(&mut t.w.loud).output.as_mut().unwrap();
    (o.volume, o.loudness) = (0.7, 76.0);
    let out = t.b.step(t.now, &t.w, In::Event(Event::Loud(LoudEvent::Changed), false), &|_, _| false);
    assert!(out.iter().any(|o| matches!(o, Out::Show(Show::Volume { loudness: 76.0, part: 0.7, .. }, false))), "{out:?}");
    // It never comes: show what is known.
    assert_eq!(t.go(swipe(0.8)), NOTHING);
    assert_eq!(t.wait(0.5), ["show Volume"]);
}
#[test]
fn call_quality_offers_the_own_microphone_once() {
    let mut t = T::new(true);
    let call = || SoundEvent::CallQuality(PAIR, "Discord".into());
    assert_eq!(t.sound(call()), ["show CallQuality"]);
    t.wait(3600.0);
    assert_eq!(t.sound(call()), NOTHING);
    let offered = |t: &mut T| {
        let out = t.b.step(t.now, &t.w, In::Event(Event::Sound(call()), false), &|_, _| false);
        out.into_iter().find_map(|o| if let Out::Show(Show::CallQuality { offer_mic, .. }, _) = o { Some(offer_mic) } else { None })
    };
    t.set(|s| s.sound.my_mic = MyMic::Ask);
    assert_eq!(offered(&mut t), Some(Some("Desk Microphone".into())));
    t.wait(3600.0);
    assert_eq!(offered(&mut t), None);
}
/// Every call stops the sound for a second or two, and once more at its end. One note a day says it all.
#[test]
fn a_call_isnt_also_a_drop_out() {
    let call = || SoundEvent::CallQuality(PAIR, "Discord".into());
    let stop = |who: &str| SoundEvent::Dropped(Drop { at: SystemTime::now(), address: PAIR, headset: "AirPods Pro".into(), why: Why::Microphone(who.into()), ms: Some(1700) });
    let mut t = T::new(true);
    assert_eq!((t.sound(call()), t.wait(0.2), t.sound(stop("Discord")), t.wait(20.0)), (vec!["show CallQuality".to_string()], vec![], vec![], vec![]));
    t.wait(1200.0);
    assert_eq!((t.sound(call()), t.sound(stop("Discord")), t.wait(20.0)), (vec![], vec![], vec![]), "the second call today");
    // Whoever doesn't want to hear about call quality doesn't want it by another name.
    let mut t = T::new(true);
    t.set(|s| s.sound.call_quality_note = false);
    assert_eq!((t.sound(call()), t.sound(stop("Discord")), t.wait(20.0)), (vec![], vec![], vec![]));
}
#[test]
fn call_quality_in_a_game_is_told_afterwards() {
    let call = || SoundEvent::CallQuality(PAIR, "Discord".into());
    let talking = |t: &mut T, on: bool| Arc::make_mut(&mut t.w.sound).in_call_quality = on.then(|| (PAIR, ProgramKey("discord.exe".into()), "Discord".into()));
    let mut t = T::new(true);
    t.seen = Seen { covered: true, ..Default::default() };
    talking(&mut t, true);
    assert_eq!((t.sound(call()), t.wait(600.0)), (vec![], vec![]));
    t.seen = Seen::default();
    assert_eq!(t.wait(40.0), ["show CallQuality"]);
    // The call is over by then.
    let mut t = T::new(true);
    t.seen = Seen { covered: true, ..Default::default() };
    talking(&mut t, true);
    t.sound(call());
    talking(&mut t, false);
    t.seen = Seen::default();
    assert_eq!(t.wait(600.0), NOTHING);
    // And it hasn't used up its turn for today.
    assert_eq!(t.sound(call()), ["show CallQuality"]);
}
#[test]
fn a_drop_out_has_a_reason_and_is_not_repeated() {
    let drop = |why| SoundEvent::Dropped(Drop { at: SystemTime::now(), address: PAIR, headset: "AirPods Pro".into(), why, ms: Some(900) });
    let mut t = T::new(true);
    t.pair(|p| p.left.as_mut().unwrap().percent = 5);
    let out = t.b.step(t.now, &t.w, In::Event(Event::Sound(drop(Why::Unknown)), false), &|_, _| false);
    assert!(out.iter().any(|o| matches!(o, Out::Show(Show::Dropped(d), _) if d.why == Why::Battery(5))), "{out:?}");
    t.wait(300.0);
    assert_eq!((t.sound(drop(Why::Microphone("Discord".into()))), t.wait(20.0)), (vec![], vec![]));
    t.wait(400.0);
    assert_eq!(t.sound(drop(Why::Microphone("Discord".into()))), ["show Dropped"]);

    // Gone: wait whether they moved to the phone or into the case.
    let mut t = T::new(true);
    t.playing(false).gone(false);
    assert_eq!(t.sound(drop(Why::Gone)), NOTHING);
    t.pair(|p| p.ears = Ears { left: OUT, right: OUT });
    assert_eq!(t.wait(30.0), NOTHING, "put away");
    let mut t = T::new(true);
    t.playing(false).gone(false);
    t.sound(drop(Why::Gone));
    assert_eq!(t.wait(30.0), ["show Dropped"]);
    // The person calls them something else. They are still the same ones, and lie in their case.
    let mut t = T::new(true);
    t.set(|s| {
        s.pairs.insert(address_key(PAIR), Pair { name: Some("Mine".into()), ..Default::default() });
    });
    t.playing(false).gone(false);
    let SoundEvent::Dropped(d) = drop(Why::Gone) else { unreachable!() };
    t.sound(SoundEvent::Dropped(Drop { headset: "Mine".into(), ..d }));
    t.pair(|p| (p.ears, p.in_case) = (Ears { left: OUT, right: OUT }, true));
    assert_eq!(t.wait(30.0), NOTHING);
}
#[test]
fn a_switch_that_windows_refuses_goes_back() {
    let mut t = T::new(true);
    t.seen = Seen { covered: true, ..Default::default() };
    let mut refused = |on| t.sound(SoundEvent::CallModeRefused { on, text: "Windows said no.".into() });
    assert_eq!(refused(true), ["call mode Normal", "show Say"], "the person has just clicked, so it's also said in a game");
    assert_eq!(refused(false), ["call mode Off", "show Say"]);
}
#[test]
fn fix_sound_says_what_it_really_did() {
    let said = |t: &mut T, step, ok| {
        t.go(In::Asked(Cmd::Sound(SoundCmd::Fix), From::Window));
        let out = t.b.step(t.now, &t.w, In::Event(Event::Sound(SoundEvent::Fixed { step, ok }), false), &|_, _| false);
        out.into_iter().find_map(|o| if let Out::Show(Show::Fixed { text, .. }, true) = o { Some(text) } else { None }).unwrap()
    };
    let mut t = T::new(true);
    t.playing(false);
    let all = [1, 2, 3, 4].map(|n| said(&mut t, n, true));
    assert!(all[0] == all[2] && all[1].contains("call") && all[3].contains("connected again"), "{all:?}");
    assert!(said(&mut t, 4, false).contains("case"));
    // Headphones without a case, or not known at all.
    Arc::make_mut(&mut t.w.pods).pairs.clear();
    assert_eq!(said(&mut t, 4, false), "");
    // Speakers were never connected to anything.
    let mut t = T::new(false);
    assert_eq!((said(&mut t, 3, true), said(&mut t, 4, false)), (String::new(), String::new()));
    Arc::make_mut(&mut t.w.sound).dead = true;
    assert!(said(&mut t, 4, false).contains("Restart"));
}
#[test]
fn a_new_output_is_said_unless_something_else_said_it() {
    let to = |t: &mut T, asked| t.sound(SoundEvent::OutputChanged { from: Some("demo-airpods".into()), to: "demo-speakers".into(), asked });
    let mut t = T::new(true);
    t.go(In::Asked(Cmd::Sound(SoundCmd::NextOutput), From::Key));
    assert_eq!(to(&mut t, true), ["show OutputChanged"]);
    t.wait(20.0);
    t.go(In::Asked(Cmd::Sound(SoundCmd::NextOutput), From::Window));
    assert_eq!((to(&mut t, true), t.wait(5.0)), (vec![], vec![]));
    // In Windows' own list.
    assert_eq!((to(&mut t, false), t.wait(5.0)), (vec![], vec!["show OutputChanged".to_string()]));
    // Headphones came: their own note is enough, whatever comes first.
    let mut t = T::new(false);
    t.playing(false);
    t.sound(SoundEvent::OutputChanged { from: Some("demo-speakers".into()), to: "demo-speakers".into(), asked: false });
    assert_eq!(t.back(false), ["show Connected"]);
    assert_eq!(t.wait(5.0), NOTHING);
}
#[test]
fn headphones_without_adverts_are_watched_too() {
    let mut t = T::new(true);
    let battery = |t: &mut T, b| {
        Arc::make_mut(&mut t.w.pods).pairs.clear();
        Arc::make_mut(&mut t.w.sound).headsets[0].battery = Some(b);
        t.sound(SoundEvent::Changed)
    };
    assert_eq!(battery(&mut t, 40), NOTHING);
    assert_eq!(battery(&mut t, 20), ["show BatteryLow"]);
    t.wait(60.0);
    assert_eq!(battery(&mut t, 10), NOTHING, "once per charge");
    assert_eq!(battery(&mut t, 90), NOTHING);
    assert_eq!(battery(&mut t, 15), ["show BatteryLow"]);
    // This pair has a limit of its own.
    assert_eq!(battery(&mut t, 90), NOTHING);
    t.wait(60.0);
    t.set(|s| {
        s.pairs.insert(address_key(PAIR), Pair { low: Some(50), ..Default::default() });
    });
    assert_eq!(battery(&mut t, 45), ["show BatteryLow"]);
}

// ── rest, sleep timer, and what the parts tell each other ───────────────────────────────────────────────────────────────────

#[test]
fn a_rest_stops_everything_and_ends_by_itself() {
    let mut t = T::new(true);
    t.set(|s| s.pods.mute_games = true).playing(false).program("Fortnite", true);
    t.ears(OUT, IN);
    let o = t.asked(AppCmd::Rest(Some(10)), From::Menu);
    assert!(["rest", "resting", "unmute fortnite.exe"].iter().all(|x| o.contains(&x.to_string())), "{o:?}");
    t.playing(true);
    assert_eq!(t.ears(OUT, OUT), NOTHING);
    assert_eq!(t.pods(PodsEvent::CaseOpened(PAIR)), NOTHING);
    assert_eq!(t.go(In::Show(Show::Case(PAIR))), ["show Case"]);
    assert_eq!(t.wait(590.0), NOTHING);
    assert_eq!(t.wait(20.0), ["resume", "rested"]);
    t.ears(IN, IN);
    assert_eq!(t.ears(OUT, IN), ["pause"]);
    // Until I say so.
    t.asked(AppCmd::Rest(None), From::Menu);
    assert_eq!(t.wait(1e6), NOTHING);
    assert_eq!(t.asked(AppCmd::Resume, From::Menu), ["resume", "rested"]);
}
#[test]
fn a_rest_that_turns_the_volume_down_says_so() {
    let rests = |t: &mut T, down: f32| {
        Arc::make_mut(&mut t.w.loud).resting = true;
        t.go(In::Event(Event::Loud(LoudEvent::HandedBack { down }), false))
    };
    let mut t = T::new(true);
    assert_eq!(rests(&mut t, 14.0), NOTHING, "nobody asked for a rest");
    let mut t = T::new(true);
    assert_eq!(t.asked(AppCmd::Rest(Some(10)), From::Menu), ["rest", "resting"]);
    assert_eq!((rests(&mut t, 14.0), rests(&mut t, 14.0)), (vec!["show Say".to_string()], vec![]), "once is enough");
    // Another length while it rests already.
    assert_eq!((t.asked(AppCmd::Rest(Some(60)), From::Menu), rests(&mut t, 9.0)), (vec!["rest".to_string(), "resting".into()], vec![]));
    // So little that nobody hears it.
    let mut t = T::new(true);
    t.asked(AppCmd::Rest(None), From::Key);
    assert_eq!((rests(&mut t, 2.0), rests(&mut t, 5.0)), (vec![], vec![]));
    // A script reads nothing.
    let mut t = T::new(true);
    t.asked(AppCmd::Rest(None), From::Line);
    assert_eq!(rests(&mut t, 14.0), NOTHING);
    // Much later it's about something else.
    let mut t = T::new(true);
    t.asked(AppCmd::Rest(None), From::Menu);
    t.wait(6.0);
    assert_eq!(rests(&mut t, 14.0), NOTHING);
}
#[test]
fn a_rest_survives_a_new_start() {
    let now = crate::state::seconds(SystemTime::now());
    let mut t = T { b: Brain::new(Now { at: Instant::now(), wall: SystemTime::now() }, &State { rest_until: Some(now + 600), ..Default::default() }, None), ..T::new(false) };
    t.now = Now { at: Instant::now(), wall: SystemTime::now() };
    assert_eq!(t.go(In::Look), ["rest", "resting"]);
    assert_eq!(t.wait(700.0), ["resume", "rested"]);
    // Over while we weren't there.
    t.b = Brain::new(t.now, &State { rest_until: Some(5), ..Default::default() }, None);
    assert_eq!(t.go(In::Look), ["rested"]);
    t.b = Brain::new(t.now, &State { rest_until: Some(crate::state::FOREVER), ..Default::default() }, None);
    assert_eq!((t.go(In::Look), t.wait(1e6)), (vec!["rest".to_string(), "resting".into()], vec![]));
}
#[test]
fn the_sleep_timer_fades_and_pauses() {
    let mut t = T::new(true);
    t.playing(true);
    assert_eq!(t.asked(AppCmd::SleepTimer(Some(30)), From::Menu), ["sleep soon", "show Say"]);
    assert_eq!(t.wait(29.0 * 60.0 - 1.0), NOTHING);
    let fade = t.wait(59.5);
    assert!(fade.len() > 50 && fade.iter().all(|x| x == "lower spotify.exe"), "{fade:?}");
    assert_eq!(t.wait(1.0).last().unwrap(), &"lower spotify.exe".to_string());
    assert_eq!(t.wait(1.0), ["pause"]);
    t.playing(false);
    // Forgotten, or a bud that falls out and is put in again would start it in the night.
    assert_eq!(t.wait(5.0), ["forget", "raise spotify.exe", "no sleep"]);
    assert_eq!(t.b.next(), None);

    // A game can't be paused: it must not come back at full loudness.
    t.program("Fortnite", true);
    t.asked(AppCmd::SleepTimer(Some(1)), From::Window);
    let o = t.wait(120.0);
    assert_eq!(o[o.len() - 5..], ["pause", "forget", "hush(true)", "raise fortnite.exe", "no sleep"]);
}
#[test]
fn whoever_turns_it_up_is_still_awake() {
    let mut t = T::new(true);
    t.playing(true).asked(AppCmd::SleepTimer(Some(10)), From::Window);
    t.wait(570.0);
    assert_eq!(t.go(In::Asked(Cmd::Loud(LoudCmd::Step(1)), From::Key)), ["raise spotify.exe", "no sleep", "show Say"]);
    assert_eq!(t.wait(600.0), ["show Volume"], "only what the step has done");
    // Before the fade the volume may be changed as usual.
    t.asked(AppCmd::SleepTimer(Some(10)), From::Window);
    assert_eq!(t.go(In::Asked(Cmd::Loud(LoudCmd::Step(1)), From::Key)), NOTHING);
    assert_eq!(t.asked(AppCmd::SleepTimer(None), From::Window), ["no sleep"]);
}
#[test]
fn the_parts_hear_from_each_other() {
    let mut t = T::new(false);
    t.all = true;
    t.playing(false);
    t.go(In::Look);
    assert_eq!(t.go(In::Look), NOTHING, "nothing twice");
    t.w.sound = World::made_up(true).sound;
    assert_eq!(t.go(In::Look), ["headsets"]);
    t.playing(true);
    assert_eq!(t.go(In::Look), ["we play"]);
    t.playing(false);
    assert_eq!(t.go(In::Look), ["we stop"]);
    t.pair(|p| p.signal = Some(-70));
    assert_eq!(t.pods(PodsEvent::Changed), ["heard"]);
    t.pair(|p| (p.sure, p.signal) = (Sure::Several, Some(-40)));
    assert_eq!(t.pods(PodsEvent::Changed), NOTHING, "that could be anybody's");
    let title = In::Event(Event::Media(MediaEvent::Title { app: "Spotify.exe".into(), who: Some(5), song: None }), false);
    assert!(t.go(title)[0].starts_with("title"));
    Arc::make_mut(&mut t.w.loud).output.as_mut().unwrap().target = -20.0;
    assert_eq!(t.go(In::Look), ["own loudness"]);
    assert_eq!(t.go(In::Event(Event::Loud(LoudEvent::Offset(ProgramKey("a.exe".into()), "A".into(), -3.0)), false)), ["offset a.exe -3"]);
}
#[test]
fn our_own_sounds_are_as_loud_as_the_programs_really_are() {
    let own = |t: &mut T| -> Vec<f32> {
        let out = t.b.step(t.now, &t.w, In::Look, &|_, _| false);
        out.into_iter().filter_map(|o| if let Out::Cmd(Cmd::Media(MediaCmd::OwnLoudness(l))) = o { Some(l) } else { None }).collect()
    };
    const NONE: [f32; 0] = [];
    let mut t = T::new(true);
    assert_eq!(own(&mut t), NONE, "it was said at the start");
    // Windows' volume is at its end, so the volume half raises the target.
    Arc::make_mut(&mut t.w.loud).output.as_mut().unwrap().target = -14.0;
    assert_eq!(own(&mut t), [-14.0]);
    assert_eq!(own(&mut t), NONE, "once is enough");
    // What counts is where the programs land, not what the settings ask for.
    t.set(|s| s.loud.target = -20.0);
    assert_eq!(own(&mut t), NONE);
    // No output: only the settings are left.
    Arc::make_mut(&mut t.w.loud).output = None;
    assert_eq!(own(&mut t), [-20.0]);
    // An output that doesn't say its target is no reason for a blast.
    Arc::make_mut(&mut t.w.loud).output = Some(OutputView::default());
    assert_eq!(own(&mut t), NONE);
}
#[test]
fn kept_awake_only_while_worn_and_not_forever() {
    let mut t = T::new(true);
    t.playing(true).set(|s| s.pods.keep_awake = true);
    assert_eq!(t.go(In::Look), ["awake"]);
    t.playing(false).set(|s| s.pods.pause = AutoPause::Never);
    t.go(In::Look);
    assert_eq!(t.ears(OUT, OUT), ["asleep"]);
    assert_eq!(t.ears(IN, IN), ["awake"]);
    assert_eq!(t.wait(500.0), NOTHING);
    assert_eq!(t.wait(200.0), ["asleep"], "quiet for ten minutes: the phone may want them");
    t.playing(true);
    assert_eq!(t.go(In::Look), ["awake"]);
}
#[test]
fn a_quiet_day_needs_no_look_at_all() {
    let mut t = T::new(true);
    t.playing(true).go(In::Look);
    t.wait(100.0);
    assert_eq!(t.b.next(), None);
}
