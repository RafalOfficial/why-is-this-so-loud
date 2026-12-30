//! The checks page (13.2): what works, what doesn't, in plain sentences with a button that fixes it. And the report for somebody who
//! helps (13.3): the same with more numbers, but without names, addresses and places on the disk.
use crate::{state, texts, world::World};
use base::{
    Cmd, Settings,
    hub::{AppCmd, AppView, Check, Health, Page, Update},
    loud::LoudNotice,
    pods::{Radio, Sure},
    sound::SoundCmd,
};
use serde_json::Value;
use std::time::{Duration, SystemTime};

/// What only the app itself knows.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// A shortcut that is set and doesn't work: its field and why.
    pub keys: Option<(&'static str, String)>,
    /// Start with Windows was switched off in the Task Manager.
    pub start_off_in_windows: bool,
    /// Crashes in the last seven days.
    pub crashes: usize,
    /// We used too much of the processor twice, see `watchdog`.
    pub too_busy: bool,
}

fn check(what: String, health: Health, text: String) -> Check {
    Check { what, health, text, fix: None }
}
fn with(c: Check, button: String, does: Cmd) -> Check {
    Check { fix: Some((button, does)), ..c }
}
fn page(p: Page) -> Cmd {
    Cmd::App(AppCmd::Settings(p))
}

pub fn checks(w: &World, a: &AppView, x: Extra) -> Vec<Check> {
    use Health::*;
    let (set, mut v) = (&w.settings, vec![]);
    let windows = |p| Cmd::App(AppCmd::WindowsPage(p));

    // ── the volume half ─────────────────────────────────────────────────────────────────────────────────────────────────────
    let what = texts::check_loudness;
    v.push(if w.sound.dead {
        check(texts::check_sound(), Bad, texts::sound_is_gone())
    } else if a.rest_until.is_some() || w.loud.resting {
        with(check(what(), Hint, texts::check_resting()), texts::menu_wake(), Cmd::App(AppCmd::Resume))
    } else if !set.set_up {
        with(check(what(), Hint, texts::check_first_run()), texts::fix_first_run(), Cmd::App(AppCmd::FirstRun))
    } else if !set.loud.even {
        with(check(what(), Hint, if set.loud.guard { texts::check_even_off() } else { texts::check_nobody() }), texts::fix_page(), page(Page::Loudness))
    } else {
        match &w.loud.output {
            None => check(what(), Bad, texts::check_no_output()),
            Some(o) if w.loud.on => check(what(), Good, texts::check_even(&o.name)),
            Some(_) => check(what(), Bad, texts::check_even_stuck()),
        }
    });
    if set.set_up {
        v.push(if set.loud.guard { check(texts::check_guard(), Good, texts::check_guard_on()) } else { with(check(texts::check_guard(), Hint, texts::check_guard_off()), texts::fix_page(), page(Page::Loudness)) });
    }
    for n in &w.loud.notices {
        v.push(match n {
            LoudNotice::SpatialSound(name) => with(check(texts::check_spatial(), Hint, texts::spatial_on(name)), texts::fix_windows(), windows("ms-settings:sound")),
            LoudNotice::WindowsEqualization => with(check(texts::check_equalization(), Hint, texts::equalization_on()), texts::fix_windows(), windows("ms-settings:sound")),
            LoudNotice::Exclusive(_, name) => with(check(name.clone(), Hint, texts::exclusive()), texts::fix_page(), page(Page::Programs)),
            LoudNotice::Ducked(_, name) => check(name.clone(), Hint, texts::ducked()),
            LoudNotice::OldWindows => check(what(), Hint, texts::old_windows()),
            LoudNotice::NoRoom => check(what(), Hint, texts::no_room()),
        });
    }

    // ── the headphones ──────────────────────────────────────────────────────────────────────────────────────────────────────
    let heads: Vec<_> = w.sound.headsets.iter().filter(|h| !set.pair(h.address).ignore).collect();
    let radio = match (w.pods.radio, w.sound.bluetooth_on) {
        (Radio::Unknown, Some(true)) => Radio::On,
        (Radio::Unknown, Some(false)) => Radio::Off,
        (r, _) => r,
    };
    let bluetooth = |h, t| check(texts::check_bluetooth(), h, t);
    v.push(match radio {
        Radio::Off => with(bluetooth(Hint, texts::bluetooth(false)), texts::fix_switch_on(), Cmd::Sound(SoundCmd::Bluetooth(true))),
        Radio::Missing => bluetooth(if heads.is_empty() { Good } else { Hint }, texts::no_radio()),
        _ if heads.is_empty() => with(bluetooth(Good, texts::no_headphones()), texts::fix_windows(), windows("ms-settings:bluetooth")),
        Radio::Unknown => bluetooth(Hint, texts::radio_unknown()),
        Radio::On => bluetooth(Good, texts::bluetooth(true)),
    });
    for h in heads.iter().filter(|_| radio == Radio::On) {
        let name = w.name(h.address);
        let line = |h, t| check(name.clone(), h, t);
        let output = w.output_of(h.address).map(|o| o.id.clone());
        let heard = w.pair(h.address);
        let recent = heard.and_then(|p| p.heard).is_some_and(|t| t.elapsed().is_ok_and(|d| d < Duration::from_secs(180)));
        v.push(match (h.connected, output) {
            (true, Some(id)) if w.on() != Some(h.address) => with(line(Hint, texts::connected_but_elsewhere(&w.output().map(|o| o.device.clone()).unwrap_or_default())), texts::fix_bring_sound(), Cmd::Sound(SoundCmd::Output(id))),
            (true, None) => with(line(Bad, texts::connected_without_sound()), texts::fix_sound(), Cmd::Sound(SoundCmd::Fix)),
            _ if heard.is_some_and(|p| p.sure == Sure::Several) => line(Hint, texts::several_nearby()),
            (true, _) => line(Good, texts::connected_fine()),
            (false, _) if recent => line(Good, texts::heard_nearby()),
            (false, _) => line(Good, texts::not_nearby()),
        });
    }
    if let Some((_, _, program)) = &w.sound.in_call_quality {
        let c = check(texts::check_microphone(), Hint, texts::call_quality(program));
        v.push(match w.sound.mics.iter().find(|m| m.address.is_none()) {
            Some(m) => with(c, texts::fix_use_mic(&m.device), Cmd::Sound(SoundCmd::Mic(m.id.clone()))),
            None => c,
        });
    }

    // ── the app itself ──────────────────────────────────────────────────────────────────────────────────────────────────────
    let any = crate::keys::all(&set.keys).iter().any(|k| k.1.is_some());
    v.push(match &x.keys {
        Some((field, text)) => with(check(texts::check_shortcuts(), Hint, format!("{}: {text}", texts::capital(texts::key_field(field)))), texts::fix_page(), page(Page::Shortcuts)),
        None if any => check(texts::check_shortcuts(), Good, texts::shortcuts_work()),
        None => with(check(texts::check_shortcuts(), Good, texts::shortcuts_none()), texts::fix_page(), page(Page::Shortcuts)),
    });
    v.push(if a.starts_with_windows {
        check(texts::check_start(), Good, texts::start_on())
    } else {
        with(check(texts::check_start(), Hint, if x.start_off_in_windows { texts::start_off_in_windows() } else { texts::start_off() }), texts::fix_switch_on(), Cmd::App(AppCmd::StartWithWindows(true)))
    });
    if x.crashes > 0 {
        v.push(with(check(texts::check_crashes(), Hint, texts::crashes(x.crashes)), texts::fix_report(), Cmd::App(AppCmd::SaveReport)));
    }
    if x.too_busy {
        v.push(with(check(texts::check_light(), Hint, texts::too_busy()), texts::fix_report(), Cmd::App(AppCmd::SaveReport)));
    }
    match &a.update {
        Update::There { version, .. } => v.push(with(check(texts::check_update(), Hint, texts::update_there(version)), texts::menu_update(version), Cmd::App(AppCmd::InstallUpdate))),
        Update::Failed(why) => v.push(check(texts::check_update(), Hint, why.clone())),
        _ => {}
    }
    v
}

// ── the report ──────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// What must not be in a report, and what stands there instead.
pub type Secrets = Vec<(String, String)>;

pub fn secrets(w: &World) -> Secrets {
    let mut s: Secrets = vec![];
    let models: Vec<String> = w.pods.pairs.iter().map(|p| p.model.to_lowercase()).collect();
    let mut add = |real: &str, instead: String| {
        // One or two letters would tear holes into every sentence. "AirPods Pro" is a model and no secret, "Ann's AirPods Pro" is one.
        if real.trim().chars().count() > 2 && !models.iter().any(|m| m.contains(&real.trim().to_lowercase())) {
            s.push((real.trim().to_string(), instead));
        }
    };
    for (i, h) in w.sound.headsets.iter().enumerate() {
        add(&h.name, format!("[headphones {}]", i + 1));
        add(&w.name(h.address), format!("[headphones {}]", i + 1));
        add(&base::settings::address_key(h.address), format!("[headphones {}]", i + 1));
    }
    for (i, o) in w.sound.outputs.iter().enumerate() {
        [&o.name, &o.device, &o.id].iter().for_each(|x| add(x, format!("[output {}]", i + 1)));
    }
    for (i, o) in w.sound.mics.iter().enumerate() {
        [&o.name, &o.device, &o.id].iter().for_each(|x| add(x, format!("[microphone {}]", i + 1)));
    }
    let mut keys: Vec<_> = w.loud.programs.iter().map(|p| (p.key.clone(), p.name.clone())).collect();
    keys.extend(w.settings.programs.iter().map(|(k, p)| (k.clone(), p.name.clone())));
    keys.extend(w.loud.caught.iter().map(|c| (c.program.clone(), c.name.clone())));
    keys.extend(w.media.players.iter().map(|p| (base::loud::ProgramKey(p.app.to_lowercase()), p.name.clone())));
    let mut seen: Vec<String> = vec![];
    for (k, name) in keys {
        let i = seen.iter().position(|x| *x == k.file()).unwrap_or_else(|| {
            seen.push(k.file().to_string());
            seen.len() - 1
        });
        [k.0.as_str(), k.file(), k.file().trim_end_matches(".exe"), &name].iter().for_each(|x| add(x, format!("[program {}]", i + 1)));
    }
    for p in &w.media.players {
        add(&p.title, "[title]".into());
        add(&p.artist, "[artist]".into());
    }
    for (var, instead) in [("USERPROFILE", "[home]"), ("USERNAME", "[person]"), ("COMPUTERNAME", "[pc]"), ("USERDOMAIN", "[pc]")] {
        if let Ok(v) = std::env::var(var) {
            add(&v, instead.into());
        }
    }
    // Long ones first: "AirPods Pro of Ann" before "AirPods Pro".
    s.sort_by_key(|x| std::cmp::Reverse(x.0.chars().count()));
    s
}

/// Takes everything private out of a text, whoever wrote it.
pub fn scrub(text: &str, secrets: &Secrets) -> String {
    let mut out = text.to_string();
    for (real, instead) in secrets {
        out = replace_words(&out, real, instead);
    }
    hide_numbers(&out)
}
/// Whatever the case of the letters, but only whole words.
fn replace_words(text: &str, real: &str, instead: &str) -> String {
    let (hay, want): (Vec<char>, Vec<char>) = (text.chars().collect(), real.chars().collect());
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    while i < hay.len() {
        let fits = hay.len() - i >= want.len() && hay[i..].iter().zip(&want).all(|(a, b)| same(*a, *b));
        let edge = |at: usize, inner: char| !inner.is_alphanumeric() || !word(hay.get(at));
        if fits && (i == 0 || edge(i - 1, want[0])) && edge(i + want.len(), want[want.len() - 1]) {
            out.push_str(instead);
            i += want.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}
/// Bluetooth addresses (`AA:BB:CC:DD:EE:FF` or twelve digits in a row) and Windows' long numbers in braces.
fn hide_numbers(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let hex = |i: usize| c.get(i).is_some_and(|c| c.is_ascii_hexdigit());
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    while i < c.len() {
        let begins = i == 0 || !c[i - 1].is_ascii_alphanumeric();
        if begins && (0..6).all(|n| hex(i + n * 3) && hex(i + n * 3 + 1) && (n == 5 || matches!(c.get(i + n * 3 + 2), Some(':' | '-' | '_')))) {
            out.push_str("[address]");
            i += 17;
        } else if begins && (0..12).all(|n| hex(i + n)) && !hex(i + 12) && c[i..i + 12].iter().any(|c| c.is_ascii_alphabetic()) {
            out.push_str("[address]");
            i += 12;
        } else if c[i] == '{' && c.get(i + 9) == Some(&'-') && c.get(i + 37) == Some(&'}') {
            out.push_str("{…}");
            i += 38;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

fn settings(s: &Settings) -> Value {
    let mut v = serde_json::to_value(s).unwrap_or_default();
    // Lists by name become lists by number, and what somebody typed or picked only says that it's there.
    for (list, one) in [("outputs", "output"), ("programs", "program"), ("pairs", "headphones")] {
        let Some(m) = v[list].as_object().cloned() else { continue };
        v[list] = m.into_iter().enumerate().map(|(i, (_, mut x))| {
            for f in ["name", "picture", "identity_key", "battery_key", "output"] {
                if x.get(f).is_some_and(|f| !f.is_null() && f != "") {
                    x[f] = "set".into();
                }
            }
            (format!("{one} {}", i + 1), x)
        }).collect::<serde_json::Map<_, _>>().into();
    }
    for (part, f) in [("sound", "mic"), ("pods", "speakers")] {
        if v[part].get(f).is_some_and(|x| !x.is_null()) {
            v[part][f] = "set".into();
        }
    }
    v
}

pub fn report(w: &World, a: &AppView, log: &[String]) -> String {
    let ago = |t: Option<SystemTime>| t.and_then(|t| t.elapsed().ok()).map_or("never".into(), |d| format!("{} s ago", d.as_secs()));
    let head = [
        format!("Why Is This So Loud? {}", a.version),
        format!("Windows build {}, {} processors, language {}", base::win::build(), std::thread::available_parallelism().map_or(0, |n| n.get()), base::words::of_windows()),
        format!("Written at {}. Names, addresses and folders are replaced. Have a look yourself before you give it to somebody.", base::win::clock_text()),
        format!("Processor {:.1} % of one core, memory {:.0} MB", a.cpu, a.memory),
    ];
    let mut r = vec![String::new(), "CHECKS".to_string()];
    r.extend(a.checks.iter().map(|c| format!("{:?}: {}: {}", c.health, c.what, c.text)));
    r.extend([String::new(), "VOLUME".into(), format!("on {}, hush {}, resting {}, notices {:?}", w.loud.on, w.loud.hush, w.loud.resting, w.loud.notices)]);
    if let Some(o) = &w.loud.output {
        r.push(format!("output: headphones {}, volume {:.2}, muted {}, loudness {:.0} ({:.0} to {:.0}), limit {:?}, highest {:?}", o.headphones, o.volume, o.muted, o.loudness, o.quietest, o.loudest, o.limit, o.ceiling));
    }
    r.extend(w.loud.programs.iter().map(|p| format!("{}: playing {}, would be {:?}, is {:?}, turned {:.1}, offset {:.1}, game {}, left alone {}, muted {}, elsewhere {}", p.name, p.playing, p.would_be, p.is, p.turned, p.offset, p.game, p.exempt, p.muted, p.elsewhere.is_some())));
    r.extend(w.loud.caught.iter().take(10).map(|c| format!("caught {}: {:?} {}, would be {:.0}, kept at {:.0}", c.name, c.kind, ago(Some(c.at)), c.would_be, c.kept_at)));
    r.extend([String::new(), "HEADPHONES".into(), format!("radio {:?}, {} nearby, last advert {}, listener started again {} times", w.pods.radio, w.pods.nearby, ago(w.pods.last_advert), w.pods.restarts)]);
    r.extend(w.pods.pairs.iter().map(|p| format!("{}: {} sure {:?}, doing {:?}, lowest {:?}, ears {:?} {:?}, in case {}, signal {:?}, heard {}", w.name(p.address), p.model, p.sure, p.doing, p.lowest(), p.ears.left, p.ears.right, p.in_case, p.signal, ago(p.heard))));
    r.extend(w.sound.headsets.iter().map(|h| format!("{}: {:04X}:{:04X} connected {}, ready {}, battery {:?}, call mode {:?}", w.name(h.address), h.vendor, h.product, h.connected, h.ready, h.battery, h.call_mode)));
    r.extend([String::new(), "SOUND".into(), format!("busy {:?}, call quality {}, microphone muted {}, Windows' sound gone {}", w.sound.busy.is_some(), w.sound.in_call_quality.is_some(), w.sound.mic_muted, w.sound.dead)]);
    r.extend(w.sound.outputs.iter().map(|o| format!("{}: headphones {}, default {}, for calls {}", o.name, o.address.is_some(), o.default, o.default_calls)));
    r.extend(w.sound.mics.iter().map(|o| format!("{}: headphones {}, default {}, for calls {}", o.name, o.address.is_some(), o.default, o.default_calls)));
    r.extend(w.sound.drops.iter().take(10).map(|d| format!("drop-out {}: {:?}, {:?} ms", ago(Some(d.at)), d.why, d.ms)));
    r.extend([String::new(), "PLAYERS".into(), format!("{} players, {} playing, clip {:?}, kept awake {}, phone {}", w.media.players.len(), w.media.players.iter().filter(|p| p.playing).count(), w.media.clip, w.media.awake, w.media.phone.is_some())]);
    r.extend([String::new(), "SETTINGS".into(), serde_json::to_string_pretty(&settings(&w.settings)).unwrap_or_default()]);
    r.extend([String::new(), "LOG".into()]);
    r.extend(log.iter().cloned());
    let s = secrets(w);
    head.into_iter().chain(r.iter().map(|l| scrub(l, &s))).collect::<Vec<_>>().join("\r\n") + "\r\n"
}
/// A name for the file, with the date.
pub fn file_name() -> String {
    format!("why-is-this-so-loud report {}.txt", &base::win::clock_text()[..10])
}

pub fn crashes(ends: &[(u64, crate::keeper::End)], now: SystemTime) -> usize {
    ends.iter().filter(|(t, e)| *e == crate::keeper::End::Crash && state::seconds(now).saturating_sub(*t) < 7 * 24 * 3600).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{demo, demo::PAIR, loud::*};
    use std::sync::Arc;

    fn find<'a>(v: &'a [Check], what: &str) -> &'a Check {
        v.iter().find(|c| c.what == what).unwrap_or_else(|| panic!("no {what} in {v:#?}"))
    }
    #[test]
    fn everything_works() {
        let a = AppView { starts_with_windows: true, ..Default::default() };
        for connected in [true, false] {
            let v = checks(&World::made_up(connected), &a, Extra::default());
            assert!(v.iter().all(|c| c.health == Health::Good), "{v:#?}");
        }
    }
    #[test]
    fn what_is_wrong_has_a_sentence_and_a_button() {
        let mut w = World::made_up(true);
        let mut l = demo::loud(0.0, 72.0, None);
        l.notices = vec![LoudNotice::SpatialSound("Dolby Atmos".into()), LoudNotice::Exclusive(ProgramKey("a.exe".into()), "Player".into())];
        w.loud = l.into();
        let s = Arc::make_mut(&mut w.sound);
        (s.outputs[0].default, s.outputs[1].default) = (false, true);
        s.in_call_quality = Some((PAIR, ProgramKey("discord.exe".into()), "Discord".into()));
        // Refused a moment ago is no fault. It's only said on the page itself.
        let a = AppView { key_problems: vec![("card".into(), "F12 alone belongs to Windows.".into())], ..Default::default() };
        assert!(find(&checks(&w, &a, Extra::default()), "Shortcuts").health == Health::Good);
        let v = checks(&w, &a, Extra { keys: Some(("hush", "Another program already uses F9.".into())), start_off_in_windows: true, crashes: 2, too_busy: true });
        assert!(find(&v, "Spatial sound").text.contains("Dolby Atmos"));
        assert!(matches!(&find(&v, "AirPods Pro").fix, Some((_, Cmd::Sound(SoundCmd::Output(o)))) if o == "demo-airpods"));
        assert!(matches!(&find(&v, "Microphone").fix, Some((t, Cmd::Sound(SoundCmd::Mic(_)))) if t.contains("Desk Microphone")));
        assert!(find(&v, "Shortcuts").text.starts_with("Hush: Another"));
        assert!(find(&v, "Start with Windows").text.contains("Task Manager"));
        assert!(v.iter().filter(|c| c.health != Health::Good).all(|c| !c.text.is_empty()));
    }
    #[test]
    fn with_both_switches_off_it_says_that_nothing_protects_the_ears() {
        let said = |even: bool, guard: bool| {
            let mut w = World::made_up(true);
            let s = Arc::make_mut(&mut w.settings);
            (s.loud.even, s.loud.guard) = (even, guard);
            let v = checks(&w, &AppView::default(), Extra::default());
            let c = find(&v, "Your limit");
            (c.health, c.text.contains("Nothing protects your ears"), matches!(c.fix, Some((_, Cmd::App(AppCmd::Settings(Page::Loudness))))))
        };
        assert_eq!(said(true, true), (Health::Good, false, false));
        assert_eq!(said(true, false), (Health::Good, false, false));
        assert_eq!(said(false, true), (Health::Hint, false, true));
        assert_eq!(said(false, false), (Health::Hint, true, true));
    }
    #[test]
    fn a_report_tells_nothing_about_the_person() {
        let mut w = World::made_up(true);
        let set = Arc::make_mut(&mut w.settings);
        set.pairs.insert(base::settings::address_key(0xAABBCCDDEEFF), base::settings::Pair { name: Some("Ann's best ones".into()), identity_key: Some("00112233445566778899AABBCCDDEEFF".into()), picture: Some("C:\\Users\\Ann\\x.png".into()), ..Default::default() });
        set.programs.insert(ProgramKey("secret.exe|secret inc.".into()), base::settings::Program { name: "Secret Diary".into(), offset: -3.0, ..Default::default() });
        set.sound.mic = Some("{0.0.1.00000000}.{11111111-2222-3333-4444-555555555555}".into());
        let s = Arc::make_mut(&mut w.sound);
        s.headsets[0].name = "Ann's AirPods Pro".into();
        s.outputs[0].id = "{0.0.0.00000000}.{aaaaaaaa-2222-3333-4444-555555555555}".into();
        let home = std::env::var("USERPROFILE").unwrap();
        let log = ["loud: fortnite.exe turned down".to_string(), format!("app: file {home}\\Desktop\\x.txt"), "sound: 11:22:33:AA:BB:CC and AABBCCDDEEFF ok".into(), "media: FIREFOX and firefoxes".into()];
        let r = report(&w, &AppView::default(), &log);
        let low = r.to_lowercase();
        for bad in ["ann's", "airpods pro of", "secret", "00112233", "11111111-", "aaaaaaaa-", "11:22:33", "aabbccddeeff", "fortnite", "spotify", "discord inc", "a song", "somebody else", "desk microphone", "realtek", &home.to_lowercase()] {
            assert!(!low.contains(bad), "{bad} is in the report:\n{r}");
        }
        assert!(r.contains("[program 1] turned down") && r.contains("firefoxes") && r.contains("[home]\\Desktop") && r.contains("AirPods Pro 3"), "{r}");
        assert!(r.contains("\"offset\": -3.0") && r.contains("\"identity_key\": \"set\""));
    }
}
