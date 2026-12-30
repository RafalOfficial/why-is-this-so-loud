//! What a shortcut or a word on the command line means right now.
use crate::{texts, world::World};
use base::{
    Cmd,
    hub::{AppCmd, Show},
    loud::LoudCmd,
    media::MediaCmd,
    sound::SoundCmd,
};

#[derive(Clone, Debug)]
pub enum Do {
    Cmd(Cmd),
    /// Something the person asked to see, so it's also shown in the middle of a game.
    Show(Show),
}
use Do::*;

/// `name` is the field in `settings::Keys`. `last` is the pair from last time.
pub fn shortcut(name: &str, w: &World, last: Option<u64>) -> Vec<Do> {
    let on_pair = |f: &dyn Fn(u64) -> Do| vec![w.pick(last).map_or_else(|| Show(base::hub::Show::Say(texts::no_headphones())), f)];
    match name {
        "connect" => on_pair(&|a| Cmd(base::Cmd::App(AppCmd::ToggleHeadphones(a)))),
        "card" => on_pair(&|a| Show(base::hub::Show::Case(a))),
        "hush" => {
            let on = !w.loud.hush;
            vec![Cmd(base::Cmd::Loud(LoudCmd::Hush(on))), Show(base::hub::Show::Say(if on { texts::hush_on() } else { texts::hush_off() }))]
        }
        "next_output" => vec![Cmd(base::Cmd::Sound(SoundCmd::NextOutput))],
        "fix_sound" => vec![Cmd(base::Cmd::Sound(SoundCmd::Fix))],
        "mute_mic" => {
            let on = !w.sound.mic_muted;
            vec![Cmd(base::Cmd::Sound(SoundCmd::MuteMic(on))), Show(base::hub::Show::MicMuted(on))]
        }
        "louder" => vec![Cmd(base::Cmd::Loud(LoudCmd::Step(1)))],
        "quieter" => vec![Cmd(base::Cmd::Loud(LoudCmd::Step(-1)))],
        "bluetooth" => {
            let on = !w.sound.bluetooth_on.unwrap_or(false);
            vec![Cmd(base::Cmd::Sound(SoundCmd::Bluetooth(on))), Show(base::hub::Show::Say(texts::bluetooth(on)))]
        }
        "phone_music" => match (&w.media.phone, w.media.phones.first()) {
            (Some(_), _) => vec![Cmd(base::Cmd::Media(MediaCmd::Phone(None)))],
            (None, Some((id, _))) => vec![Cmd(base::Cmd::Media(MediaCmd::Phone(Some(id.clone()))))],
            (None, None) => vec![Show(base::hub::Show::Say(texts::no_phone()))],
        },
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::demo::PAIR;

    #[test]
    fn every_shortcut_does_something() {
        let w = World::made_up(true);
        for f in crate::keys::FIELDS.iter().filter(|f| **f != "panel") {
            assert!(!shortcut(f, &w, None).is_empty(), "{f}");
        }
        assert!(matches!(shortcut("connect", &w, None)[..], [Cmd(base::Cmd::App(AppCmd::ToggleHeadphones(PAIR)))]));
        assert!(matches!(shortcut("hush", &w, None)[..], [Cmd(base::Cmd::Loud(LoudCmd::Hush(true))), Show(_)]));
    }
    #[test]
    fn without_headphones_it_says_so() {
        let mut w = World::made_up(false);
        w.sound = Default::default();
        assert!(matches!(&shortcut("connect", &w, Some(5))[..], [Show(base::hub::Show::Say(_))]));
    }
}
