//! Everything the parts say at one moment, and the few questions that several places ask about it.
use base::{Settings, loud::*, media::*, pods::*, sound::*};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct World {
    pub loud: Arc<LoudView>,
    pub pods: Arc<PodsView>,
    pub sound: Arc<SoundView>,
    pub media: Arc<MediaView>,
    pub settings: Arc<Settings>,
}

/// What a person should see of the volume part. While the sound moves to the headphones, the speakers are muted for one or two seconds.
/// That's us and nobody's wish, so it's no "Muted" anywhere: not on the icon, not in the panel, not in the first run.
pub fn for_a_person(l: Arc<LoudView>, s: &SoundView) -> Arc<LoudView> {
    if !l.output.as_ref().is_some_and(|o| o.muted && s.hushed.contains(&o.id)) {
        return l;
    }
    let mut l = (*l).clone();
    if let Some(o) = &mut l.output {
        o.muted = false;
    }
    l.into()
}

impl World {
    pub fn pair(&self, address: u64) -> Option<&PairView> {
        self.pods.pairs.iter().find(|p| p.address == address)
    }
    pub fn headset(&self, address: u64) -> Option<&Headset> {
        self.sound.headsets.iter().find(|h| h.address == address)
    }
    pub fn connected(&self, address: u64) -> bool {
        self.headset(address).is_some_and(|h| h.connected)
    }
    pub fn output(&self) -> Option<&Endpoint> {
        self.sound.outputs.iter().find(|o| o.default)
    }
    /// The headset the sound goes to right now.
    pub fn on(&self) -> Option<u64> {
        self.output().and_then(|o| o.address)
    }
    /// Its output, if it's there and ready.
    pub fn output_of(&self, address: u64) -> Option<&Endpoint> {
        self.sound.outputs.iter().find(|o| o.address == Some(address))
    }
    /// Does anything sound on the output the person hears? Windows' pings don't count, our own clips do.
    pub fn playing(&self) -> bool {
        self.programs().next().is_some() || self.media.clip.is_some() || self.media.phone.is_some()
    }
    /// The programs that sound there right now.
    pub fn programs(&self) -> impl Iterator<Item = &ProgramView> {
        self.loud.programs.iter().filter(|p| p.playing && p.elsewhere.is_none() && p.key.0 != ProgramKey::PINGS)
    }
    pub fn players(&self) -> bool {
        self.media.players.iter().any(|p| p.playing)
    }
    /// What the person calls it.
    pub fn name(&self, address: u64) -> String {
        let own = self.settings.pair(address).name.filter(|n| !n.trim().is_empty());
        own.or_else(|| self.pair(address).map(|p| p.name.clone())).or_else(|| self.headset(address).map(|h| h.name.clone())).unwrap_or_default()
    }
    /// The pair that "connect" means when nobody says which: the connected one, else the one from last time, else one that can be heard.
    pub fn pick(&self, last: Option<u64>) -> Option<u64> {
        let mine: Vec<u64> = self.sound.headsets.iter().map(|h| h.address).filter(|a| !self.settings.pair(*a).ignore).collect();
        let first = |f: &dyn Fn(u64) -> bool| mine.iter().copied().find(|a| f(*a));
        self.on()
            .filter(|a| mine.contains(a))
            .or_else(|| first(&|a| self.connected(a)))
            .or_else(|| last.filter(|a| mine.contains(a)))
            .or_else(|| first(&|a| self.pair(a).is_some_and(|p| p.heard.is_some() && !p.in_case)))
            .or_else(|| first(&|a| self.pair(a).is_some_and(|p| p.heard.is_some())))
            .or_else(|| mine.first().copied())
    }
    /// The lower bud in percent and whether it's charging, from the adverts or from Windows.
    pub fn battery(&self, address: u64) -> Option<(u8, bool)> {
        let heard = self.pair(address).filter(|p| p.sure > Sure::Several).and_then(|p| {
            let least = p.lowest()?;
            let charging = [p.left, p.right, p.whole].into_iter().flatten().filter(|b| b.percent == least).any(|b| b.charging);
            Some((least, charging))
        });
        heard.or_else(|| self.headset(address).and_then(|h| h.battery).map(|b| (b, false)))
    }

    #[cfg(test)]
    pub fn made_up(connected: bool) -> World {
        use base::demo;
        let mut sound = demo::sound(connected);
        if !connected {
            sound.outputs.remove(0);
        }
        World {
            loud: demo::loud(0.0, 72.0, None).into(),
            pods: demo::pods().into(),
            sound: sound.into(),
            media: demo::media().into(),
            settings: Settings { set_up: true, ..Default::default() }.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::demo::PAIR;

    #[test]
    fn which_pair_is_meant() {
        let mut w = World::made_up(true);
        assert_eq!((w.pick(None), w.on(), w.battery(PAIR)), (Some(PAIR), Some(PAIR), Some((70, false))));
        // Two more pairs: one that can't be heard, and one from last time.
        let mut s = (*World::made_up(false).sound).clone();
        for a in [1, 2] {
            s.headsets.insert(0, Headset { address: a, name: format!("{a}"), battery: Some(33), ..Default::default() });
        }
        w.sound = s.into();
        assert_eq!((w.pick(None), w.pick(Some(1)), w.pick(Some(99))), (Some(PAIR), Some(1), Some(PAIR)));
        assert_eq!((w.on(), w.battery(1), w.name(2)), (None, Some((33, false)), "2".into()));
        let mut set = Settings::default();
        set.pairs.insert(base::settings::address_key(PAIR), base::settings::Pair { ignore: true, name: Some("Mine".into()), ..Default::default() });
        w.settings = set.into();
        assert_eq!((w.pick(None), w.name(PAIR)), (Some(2), "Mine".into()));
    }
    #[test]
    fn speakers_that_are_silent_because_of_us_arent_muted() {
        use crate::tray::looks;
        let tip = |by_us: bool, muted: bool| {
            let mut w = World::made_up(false);
            let (mut l, mut s) = ((*w.loud).clone(), (*w.sound).clone());
            let o = l.output.as_mut().unwrap();
            (o.id, o.muted) = ("demo-speakers".into(), muted);
            s.hushed = by_us.then(|| "demo-speakers".to_string()).into_iter().collect();
            w.loud = for_a_person(l.into(), &s);
            let x = looks(&w, &Default::default(), true);
            (x.icon.muted, x.tip.starts_with("Muted"), w.loud.output.as_ref().unwrap().muted)
        };
        // They connect, and the speakers fall silent for a moment.
        assert_eq!(tip(true, true), (false, false, false));
        // The person had muted them before, so they aren't on the list.
        assert_eq!(tip(false, true), (true, true, true));
        assert_eq!(tip(false, false), (false, false, false));
        // Some other output is silent because of us, and the one in use was muted by the person.
        let mut w = World::made_up(false);
        let mut l = (*w.loud).clone();
        l.output.as_mut().unwrap().muted = true;
        w.loud = for_a_person(l.into(), &SoundView { hushed: vec!["another".into()], ..Default::default() });
        assert!(looks(&w, &Default::default(), true).icon.muted);
    }
    #[test]
    fn pings_are_not_playing() {
        let mut w = World::made_up(true);
        w.loud = LoudView { programs: vec![ProgramView { key: ProgramKey::pings(), playing: true, ..Default::default() }, ProgramView { key: ProgramKey("a.exe".into()), playing: true, elsewhere: Some("Monitor".into()), ..Default::default() }], ..Default::default() }.into();
        assert!(!w.playing());
    }
}
