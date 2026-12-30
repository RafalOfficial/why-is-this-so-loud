//! What is remembered between two runs: how loud programs and channels are, the raised target of each output, and the week.
//! Only numbers and names of programs, and only on this PC.
use base::{
    Db,
    loud::{Caught, ProgramKey, Week},
    paths,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// Loudness before the slider.
    pub lufs: Db,
    /// Seconds of sound it was learned from.
    pub seconds: f32,
    pub day: i64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// What the common target gets on top at this output, or loses.
    pub raise: Db,
    /// What `LoudCmd::SoundsLike` added to the estimate.
    pub correction: Db,
    /// We turned the output down when we gave the sliders back: from and to.
    pub handed_back: Option<(f32, f32)>,
    /// The same, because the person has switched evening out off. It comes back with that, not at the next start.
    pub evened: Option<(f32, f32)>,
    /// What the person has picked here, in dB at the ear: nothing lands above it, wherever Windows' volume stands. `None` = the last number
    /// that was picked anywhere.
    pub limit: Option<Db>,
    /// How far Windows' volume was down at its highest since then, in dB. The limit is reckoned from there, see `ear::Reach`.
    pub high: Option<Db>,
    /// The highest level or the night, whichever counts, and the same for it.
    pub under: Option<(Db, Db)>,
    /// So far the limits take everything down right now, in dB. For whoever cleans up after a crash: that much too loud it would be.
    pub less: Db,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub stomps: BTreeMap<String, u32>,
    pub worst: Option<(String, Db)>,
    pub seconds: f64,
    /// Sum of the sound energy at the ear, to get the average from.
    pub energy: f64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub programs: BTreeMap<ProgramKey, Known>,
    /// Channels and artists, by a hash. Never by name.
    pub channels: BTreeMap<String, Known>,
    pub outputs: BTreeMap<String, Place>,
    /// The last number the person has picked on any output. It's dB at the ear, so it holds for all of them.
    pub limit: Option<Db>,
    /// By number of the day, only the last seven.
    pub days: BTreeMap<i64, Day>,
    pub caught: Vec<Caught>,
}
const MOST_CHANNELS: usize = 300;
const MOST_PROGRAMS: usize = 400;

/// Days since 1970 in local time.
pub fn today() -> i64 {
    day_of(&base::win::clock_text())
}
fn day_of(t: &str) -> i64 {
    let n = |r: std::ops::Range<usize>| t.get(r).and_then(|x| x.parse::<i64>().ok()).unwrap_or(1);
    let (y, m, d) = (n(0..4), n(5..7), n(8..10));
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let (era, y) = (y.div_euclid(400), y.rem_euclid(400));
    era * 146_097 + y * 365 + y / 4 - y / 100 + (153 * m + 2) / 5 + d - 1 - 719_468
}
fn oldest_first<K: Ord + Clone>(m: &mut BTreeMap<K, Known>, most: usize) {
    while m.len() > most {
        let Some(k) = m.iter().min_by_key(|x| x.1.day).map(|x| x.0.clone()) else { return };
        m.remove(&k);
    }
}

impl Memory {
    /// A missing or damaged file is no reason to stop: then everything is learned again.
    pub fn load() -> Memory {
        let t = std::fs::read_to_string(paths::learned()).unwrap_or_default();
        let mut m: Memory = serde_json::from_str(&t).unwrap_or_default();
        let ok = |k: &Known| k.lufs.is_finite() && (-80.0..=20.0).contains(&k.lufs);
        m.programs.retain(|_, k| ok(k));
        m.channels.retain(|_, k| ok(k));
        m.outputs.retain(|_, p| p.raise.is_finite() && p.correction.is_finite());
        let (number, down) = (|l: &Db| (0.0..=140.0).contains(l), |h: &Db| (-200.0..=0.0).contains(h));
        m.limit = m.limit.filter(number);
        for p in m.outputs.values_mut() {
            (p.limit, p.high) = (p.limit.filter(number), p.high.filter(down));
            p.under = p.under.filter(|u| number(&u.0) && down(&u.1));
            p.less = if p.less.is_finite() { p.less.clamp(0.0, 100.0) } else { 0.0 };
        }
        m
    }
    pub fn text(&mut self) -> String {
        oldest_first(&mut self.programs, MOST_PROGRAMS);
        oldest_first(&mut self.channels, MOST_CHANNELS);
        let t = today();
        self.days.retain(|d, _| *d > t - 7 && *d <= t);
        serde_json::to_string(self).unwrap_or_default()
    }
    pub fn channel(&self, who: u64) -> Option<Known> {
        self.channels.get(&format!("{who:016x}")).copied()
    }
    pub fn learn_channel(&mut self, who: u64, lufs: Db, seconds: f32) {
        let k = self.channels.entry(format!("{who:016x}")).or_insert(Known { lufs, seconds: 0.0, day: 0 });
        // Later videos of a channel count as much as the first ones, up to a limit.
        let old = k.seconds.min(600.0);
        k.lufs = (k.lufs * old + lufs * seconds) / (old + seconds).max(1.0);
        k.seconds = old + seconds;
        k.day = today();
    }
    pub fn stomp(&mut self, name: &str, over: Db) {
        let d = self.days.entry(today()).or_default();
        *d.stomps.entry(name.into()).or_default() += 1;
        if d.worst.as_ref().is_none_or(|w| over > w.1) {
            d.worst = Some((name.into(), over));
        }
    }
    /// So many seconds of sound at this loudness.
    pub fn listened(&mut self, seconds: f64, at_ear: Db) {
        let d = self.days.entry(today()).or_default();
        d.seconds += seconds;
        d.energy += seconds * 10f64.powf(at_ear as f64 / 10.0);
    }
    pub fn week(&self) -> Week {
        let t = today();
        let days: Vec<&Day> = self.days.range(t - 6..=t).map(|x| x.1).collect();
        let mut by: BTreeMap<&str, u32> = BTreeMap::new();
        for d in &days {
            for (k, n) in &d.stomps {
                *by.entry(k).or_default() += n;
            }
        }
        let mut by: Vec<(String, u32)> = by.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let (s, e) = days.iter().fold((0.0, 0.0), |a, d| (a.0 + d.seconds, a.1 + d.energy));
        Week {
            stomps: by.iter().map(|b| b.1).sum(),
            worst: days.iter().filter_map(|d| d.worst.clone()).max_by(|a, b| a.1.total_cmp(&b.1)),
            hours: (s / 3600.0) as f32,
            average: (s > 60.0).then(|| (10.0 * (e / s).log10()) as f32),
            by_program: by.into_iter().take(5).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_are_counted_right() {
        assert_eq!(day_of("1970-01-01 "), 0);
        assert_eq!(day_of("2026-12-29 05:00"), 20816);
        assert_eq!(day_of("2024-03-01") - day_of("2024-02-28"), 2);
    }
    #[test]
    fn the_week_adds_up_and_old_days_leave() {
        let mut m = Memory::default();
        let t = today();
        m.days.insert(t - 9, Day { stomps: [("Old".to_string(), 50)].into(), ..Default::default() });
        m.days.insert(t - 2, Day { stomps: [("A".to_string(), 3)].into(), worst: Some(("A".into(), 9.0)), seconds: 3600.0, energy: 3600.0 * 1e7 });
        m.stomp("B", 17.0);
        m.listened(3600.0, 70.0);
        let w = m.week();
        assert_eq!((w.stomps, w.worst, w.by_program.len()), (4, Some(("B".into(), 17.0)), 2));
        assert!((w.hours - 2.0).abs() < 0.01 && (w.average.unwrap() - 70.0).abs() < 0.1);
        assert!(!m.text().contains("Old"));
    }
    #[test]
    fn channels_have_a_limit() {
        let mut m = Memory::default();
        for i in 0..400 {
            m.learn_channel(i, -14.0, 60.0);
        }
        m.text();
        assert_eq!(m.channels.len(), MOST_CHANNELS);
        m.learn_channel(399, -20.0, 60.0);
        assert!((m.channel(399).unwrap().lufs + 17.0).abs() < 0.1);
    }
}
