//! Clicks everything through the list of widgets, as a person or a screen reader would, and looks at what changed.
//! Other tests in this process switch the language, so nothing here compares English sentences.
use super::{stage::*, *};
use base::{
    loud::ProgramKey,
    settings::{Songs, address_key},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const PAIR: u64 = base::demo::PAIR;

fn text(s: &Settings) -> Value {
    serde_json::to_value(s).unwrap()
}
/// All fields that differ, as paths like `loud.night.on`.
fn differences(a: &Value, b: &Value, at: &str, out: &mut Vec<(String, Value)>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                let p = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
                differences(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &p, out);
            }
        }
        _ if a != b => out.push((at.into(), b.clone())),
        _ => {}
    }
}
fn robot(b: &mut Book) -> Robot<'_> {
    b.unfold();
    b.keep.windows_still = Some(true);
    let mut r = Robot::new(b, 868.0, 700.0);
    r.wait(0.1);
    r
}

struct Case {
    page: Page,
    id: String,
    /// What has to be set before this widget is there.
    first: fn(&mut Settings),
    field: String,
    value: Value,
}
fn case(page: Page, id: &str, field: &str, value: Value) -> Case {
    Case { page, id: id.into(), first: |_| {}, field: field.into(), value }
}
fn after(first: fn(&mut Settings), c: Case) -> Case {
    Case { first, ..c }
}

/// Every widget that changes a setting, with the one field it changes and its new value.
fn all_cases() -> Vec<Case> {
    use Page::*;
    let k = address_key(PAIR);
    let mut v = vec![
        case(Loudness, "even", "loud.even", json!(false)),
        case(Loudness, "guard/on", "loud.guard", json!(false)),
        case(Loudness, "gentle/on", "loud.gentle", json!(false)),
        after(|s| s.loud.songs = Songs::Steady, case(Loudness, "songs/0", "loud.songs", json!("even"))),
        after(|s| s.loud.songs = Songs::Even, case(Loudness, "songs/1", "loud.songs", json!("between"))),
        after(|s| s.loud.songs = Songs::Even, case(Loudness, "songs/2", "loud.songs", json!("steady"))),
        case(Loudness, "night/on", "loud.night.on", json!(true)),
        case(Loudness, "soft", "loud.soft_start", json!(false)),
        case(Loudness, "channels", "loud.learn_channels", json!(false)),
        case(Loudness, "games", "loud.games_keep_moments", json!(false)),
        after(|s| s.loud.night.on = true, case(Loudness, "calmer", "loud.night.calmer", json!(false))),
        case(Loudness, "pings/0", "loud.pings_lower", json!(0.0)),
        case(Loudness, "pings/2", "loud.pings_lower", json!(16.0)),
        case(Loudness, "voices/1", "loud.voices_first", json!(6.0)),
        case(Loudness, "voices/2", "loud.voices_first", json!(12.0)),
        case(Loudness, "jumps", "loud.undo_jumps", json!(false)),
        case(Caught, "remember", "loud.remember_caught", json!(false)),
        case(Headphones, "pause/0", "pods.pause", json!("Never")),
        case(Headphones, "pause/2", "pods.pause", json!("BothOut")),
        case(Headphones, "resume", "pods.resume_minutes", json!(0)),
        case(Headphones, "resume/minutes/3", "pods.resume_minutes", json!(60)),
        case(Headphones, "card", "pods.card", json!(false)),
        case(Headphones, "auto/connect/1", "pods.connect", json!("Ask")),
        case(Headphones, "auto/connect/2", "pods.connect", json!("Yes")),
        case(Headphones, "on-play", "pods.connect_on_play", json!(true)),
        case(Headphones, "give-back/1", "pods.give_back", json!(1)),
        case(Headphones, "give-back/3", "pods.give_back", json!(60)),
        case(Headphones, "on-disconnect", "pods.pause_on_disconnect", json!(false)),
        case(Headphones, "on-connect", "pods.play_on_connect", json!(true)),
        case(Headphones, "new-pair", "pods.new_pair_card", json!(true)),
        case(Headphones, "quieter", "pods.quieter_instead", json!(true)),
        after(|s| s.pods.quieter_instead = true, case(Headphones, "quieter/by/2", "pods.quieter_by", json!(35.0))),
        case(Headphones, "mute-games", "pods.mute_games", json!(true)),
        case(Headphones, "to-speakers", "pods.to_speakers", json!(true)),
        case(Headphones, "old-players", "pods.old_players", json!(true)),
        case(Headphones, "low/0", "pods.low", json!(null)),
        case(Headphones, "low/3", "pods.low", json!(30)),
        case(Headphones, "full", "pods.full", json!(true)),
        case(Headphones, "uneven", "pods.uneven", json!(true)),
        case(Headphones, "history", "pods.history", json!(true)),
        case(Headphones, "connected-note", "pods.connected_note", json!(false)),
        case(Headphones, "volume-bar", "pods.volume_bar", json!(false)),
        case(Headphones, "keep-awake", "pods.keep_awake", json!(true)),
        case(Headphones, "nearest/0", "pods.nearest", json!(-60)),
        case(Headphones, "nearest/2", "pods.nearest", json!(-90)),
        case(Sound, "follow/back", "sound.back", json!(false)),
        case(Sound, "follow/on", "sound.follow", json!(false)),
        case(Sound, "gentle", "sound.gentle_start", json!(null)),
        case(Sound, "mic/kind/1", "sound.my_mic", json!("Ask")),
        case(Sound, "mic/kind/2", "sound.my_mic", json!("Leave")),
        case(Sound, "call-mode/1", "sound.call_mode", json!("Off")),
        case(Sound, "call-mode/2", "sound.call_mode", json!("OnlyInCalls")),
        case(Sound, "quality-note", "sound.call_quality_note", json!(false)),
        case(Sound, "hold-mic", "sound.hold_mic_level", json!(true)),
        case(Sound, "output-note", "sound.output_note", json!(false)),
        case(Look, "floating", "look.floating_fox", json!(true)),
        after(|s| s.look.pigeon_found = true, case(Look, "who/is/1", "look.pigeon", json!(true))),
        after(|s| (s.look.pigeon_found, s.look.pigeon) = (true, true), case(Look, "who/glasses", "look.pigeon_glasses", json!(false))),
        case(Look, "theme/1", "look.theme", json!("Day")),
        case(Look, "theme/2", "look.theme", json!("Night")),
        case(Look, "moving/on", "look.move_anyway", json!(true)),
        case(Look, "icon/what/1", "look.icon_percent", json!(true)),
        case(Look, "icon/battery", "look.icon_battery", json!(false)),
        case(Look, "icon/wheel", "look.icon_wheel", json!(false)),
        case(Look, "taskbar", "look.taskbar_battery", json!(true)),
        case(Look, "card/size/0", "pods.card_size", json!("Small")),
        case(Look, "card/size/2", "pods.card_size", json!("Large")),
        case(Look, "card/place/0", "pods.card_place", json!("TopLeft")),
        case(Look, "card/place/6", "pods.card_place", json!("BottomRight")),
        case(About, "update/weekly", "app.updates", json!(false)),
    ];
    if !crate::roam::off() {
        let out: fn(&mut Settings) = |s| s.look.floating_fox = true;
        v.push(after(out, case(Look, "numbers/when/0", "look.fox_numbers", json!(true))));
        v.push(after(|s| (s.look.floating_fox, s.look.fox_numbers) = (true, Some(true)), case(Look, "numbers/when/1", "look.fox_numbers", json!(false))));
        v.push(after(out, case(Look, "place/where/1", "look.fox_at", json!({"y": 0.5}))));
    }
    if !base::held::VOLUME_MOVES_LIMIT {
        v.push(case(Loudness, "keys-move", "loud.volume_moves_limit", json!(true)));
    }
    // Two are held back for new people for now, so they are clicked from whatever they are.
    let now = Settings::default();
    v.push(case(Headphones, "leave", "pods.leave_with_phone", json!(!now.pods.leave_with_phone)));
    v.push(case(Sound, "hush-speakers", "sound.hush_speakers", json!(!now.sound.hush_speakers)));
    // One pair of headphones.
    v.push(case(Headphones, &format!("extra/{k}/start/2"), &format!("pairs.{k}"), json!({"start_volume": 35})));
    v.push(case(Headphones, &format!("extra/{k}/low/4"), &format!("pairs.{k}"), json!({"low": 40})));
    v.push(case(Headphones, &format!("extra/{k}/ignore"), &format!("pairs.{k}"), json!({"ignore": true})));
    v
}

#[test]
fn every_switch_changes_exactly_its_own_field() {
    for c in all_cases() {
        let hub = Stage::new();
        hub.change(&mut |s| (c.first)(s));
        let before = text(&hub.settings());
        let mut b = Book::new(hub.clone(), c.page);
        // At 72 dB there would be nothing to be gentle with.
        if c.id == "gentle/on" {
            hub.made.loudness.set(84.0);
        }
        assert!(robot(&mut b).click(&c.id), "{:?}: no widget {}", c.page, c.id);
        let mut d = vec![];
        differences(&before, &text(&hub.settings()), "", &mut d);
        assert_eq!(d.len(), 1, "{}: {d:?}", c.id);
        let (field, value) = &d[0];
        assert_eq!(*field, c.field, "{}", c.id);
        match &c.value {
            // A new entry: only the named field has to fit.
            Value::Object(o) => o.iter().for_each(|(k, v)| assert_eq!(&value[k], v, "{}: {k}", c.id)),
            v => assert_eq!(value, v, "{}", c.id),
        }
    }
}

/// Headphones have a highest level without anybody asking for it. Switching it off is a word of its own.
#[test]
fn headphones_end_at_a_safe_level_until_somebody_switches_it_off() {
    let hub = Stage::new();
    hub.change(&mut |s| s.outputs.clear());
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = robot(&mut b);
    assert_eq!(r.node("ceiling").unwrap().on, Some(true));
    let now = |h: &Stage| h.settings().highest("demo-airpods", true);
    assert_eq!((now(&hub), hub.settings().outputs.len()), (Some(85.0), 0), "looking at it writes nothing");
    assert!(r.click("ceiling") && r.node("ceiling/level").is_none());
    assert_eq!(now(&hub), None);
    assert!(r.click("ceiling") && r.node("ceiling/level").is_some());
    let o = hub.settings().output("demo-airpods");
    assert_eq!((o.ceiling, o.free), (Some(85.0), false));
}

#[test]
fn every_switch_goes_back_with_a_second_click() {
    for c in all_cases().into_iter().filter(|c| !c.id.contains("/ignore")) {
        let hub = Stage::new();
        hub.change(&mut |s| (c.first)(s));
        if c.id == "gentle/on" {
            hub.made.loudness.set(84.0);
        }
        let mut b = Book::new(hub.clone(), c.page);
        let mut r = robot(&mut b);
        if r.node(&c.id).is_none_or(|n| n.role != Role::Switch) {
            continue;
        }
        let before = r.node(&c.id).unwrap().on;
        assert!(r.click(&c.id));
        assert_eq!(r.node(&c.id).unwrap().on, before.map(|b| !b), "{}", c.id);
        assert!(r.click(&c.id));
        assert_eq!(r.node(&c.id).unwrap().on, before, "{}", c.id);
    }
}

/// Fields that no widget of the settings changes, with the reason.
const ELSEWHERE: &[(&str, &str)] = &[
    ("loud.known", "for a listening test, only the file can say it"),
    ("version", "the file itself"),
    ("set_up", "the first run"),
    ("outputs", "tested below, by output"),
    ("programs", "tested below, by program"),
    ("pairs", "tested below, by pair"),
    ("keys.", "the app checks and writes them, tested below"),
    ("app.start_with_windows", "a command, tested below"),
    ("app.skip_version", "a command, tested below"),
    ("look.fox_stands", "he is carried"),
    ("look.fox_at", "he is carried"),
    ("look.fox_numbers", "only while he can be anywhere"),
    ("loud.night.from", "tested below, a slider"),
    ("loud.night.to", "tested below, a slider"),
    ("loud.night.ceiling", "tested below, a slider"),
    ("loud.target", "turning Windows up does the same since the number is a limit"),
    ("loud.volume_moves_limit", "held back until the volume part can do it"),
    ("pods.card_seconds", "tested below, a slider"),
    ("pods.speakers", "tested below, a list"),
    ("sound.mic", "tested below, a list"),
    ("app.language", "tested below, a list"),
    ("sound.call_programs", "tested below, a list"),
    ("sound.phone_private", "tested below, needs a phone"),
];

#[test]
fn no_setting_is_forgotten() {
    fn leaves(v: &Value, at: &str, out: &mut Vec<String>) {
        match v {
            Value::Object(o) if !o.is_empty() => o.iter().for_each(|(k, v)| leaves(v, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, out)),
            _ => out.push(at.into()),
        }
    }
    let mut all = vec![];
    leaves(&text(&Settings::default()), "", &mut all);
    let there: BTreeSet<String> = all_cases().into_iter().map(|c| c.field).collect();
    let missing: Vec<&String> = all.iter().filter(|f| !there.contains(*f) && !ELSEWHERE.iter().any(|(e, _)| f.as_str() == *e || e.ends_with('.') && f.starts_with(e))).collect();
    assert!(missing.is_empty(), "no page changes {missing:?}");
}

#[test]
fn sliders_change_their_number() {
    use Page::*;
    let cases: [(Page, &str, f32, fn(&Settings) -> f32); 6] = [
        (Loudness, "ceiling/level", 78.0, |s| s.outputs["demo-airpods"].ceiling.unwrap()),
        (Loudness, "night/level", 55.0, |s| s.loud.night.ceiling),
        (Loudness, "night/time/from", 44.0, |s| ((s.loud.night.from + 720) % 1440) as f32 / 15.0),
        (Loudness, "night/time/to", 70.0, |s| ((s.loud.night.to + 720) % 1440) as f32 / 15.0),
        (Sound, "gentle/level", 35.0, |s| s.sound.gentle_start.unwrap() as f32),
        (Look, "card/seconds", 15.0, |s| s.pods.card_seconds as f32),
    ];
    for (page, id, to, read) in cases {
        let hub = Stage::new();
        hub.change(&mut |s| s.loud.night.on = true);
        let mut b = Book::new(hub.clone(), page);
        let mut r = robot(&mut b);
        assert!(r.show(id), "{id}");
        r.slide(id, to);
        assert_eq!(read(&hub.settings()), to, "{id}");
        // One step with the arrow keys, and back.
        let before = read(&hub.settings());
        r.step(0.02, Input::Focus(id.into()));
        r.key(Key::Right);
        assert!(read(&hub.settings()) > before, "{id} with the keyboard");
        r.key(Key::Left);
        assert_eq!(read(&hub.settings()), before, "{id} and back");
    }
}

/// Whoever has no mouse puts him anywhere, too.
#[test]
fn his_place_can_be_picked_without_a_mouse() {
    crate::roam::hold_back(false);
    let screen = |id: &str, main, left: i32, w: i32, h: i32| window::Screen { id: id.into(), main, all: windows::Win32::Foundation::RECT { left, top: 0, right: left + w, bottom: h }, free: windows::Win32::Foundation::RECT { left, top: 0, right: left + w, bottom: h - 48 }, scale: 1.0 };
    window::pretend_screens(Some(vec![screen("main", true, 0, 1920, 1080), screen("left", false, -1280, 1280, 1024)]));
    let hub = Stage::new();
    hub.change(&mut |s| s.look.floating_fox = true);
    let at = |h: &Stage| h.settings().look.fox_at.clone();
    let mut b = Book::new(hub.clone(), Page::Look);
    let mut r = robot(&mut b);
    assert!(r.node("place/screen/0").is_some_and(|n| n.on == Some(true) && n.name == t!("Screen {}", 1)), "the main one is the first");
    assert!(r.click("place/screen/1"));
    assert_eq!(at(&hub).map(|p| (p.screen, p.y)), Some(("left".into(), 1.0)));
    assert!(r.node("place/y").is_none() && r.click("place/where/1") && r.node("place/y").is_some());
    r.slide("place/y", 30.0);
    r.slide("place/x", 80.0);
    let p = at(&hub).unwrap();
    assert!((p.x - 0.8).abs() < 0.001 && (p.y - 0.3).abs() < 0.001, "{p:?}");
    let s = crate::roam::seat(&hub.settings().look, &window::screens()).unwrap();
    assert!(!s.stands && (s.foot.0 + 256.0).abs() < 1.0 && (s.foot.1 - 307.0).abs() < 1.0, "{s:?}");
    assert!(r.click("place/where/0") && at(&hub).unwrap().y == 1.0);
    // Only looking at the page puts him nowhere.
    hub.change(&mut |s| s.look.fox_at = None);
    r.wait(0.5);
    assert_eq!(at(&hub), None);
}

#[test]
fn a_dragged_slider_follows_the_mouse() {
    let hub = Stage::new();
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = robot(&mut b);
    assert!(r.show("ceiling/level"));
    let n = r.node("ceiling/level").unwrap().seen;
    let at = |x: f32| Some((n.x + n.w * x, n.y + n.h / 2.0));
    r.mem.pointer = at(0.5);
    r.step(0.02, Input::None);
    r.step(0.02, Input::Down);
    for x in [0.6, 0.7, 0.8, 1.4] {
        r.mem.pointer = at(x);
        r.step(0.02, Input::None);
    }
    r.step(0.02, Input::Up);
    assert_eq!(hub.settings().outputs["demo-airpods"].ceiling, Some(100.0));
}

#[test]
fn the_fox_on_the_stairs_moves_the_loudness_and_never_too_fast() {
    let hub = Stage::new();
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = robot(&mut b);
    assert!(r.show("loudness"));
    let n = r.node("loudness").unwrap().seen;
    hub.made.loudness.set(45.0);
    r.mem.pointer = Some((n.x + n.w * 0.72, n.y + n.h / 2.0));
    r.step(0.02, Input::None);
    r.step(0.02, Input::Down);
    let mut last = hub.made.loudness.get();
    assert!(last < 46.0);
    for _ in 0..20 {
        r.step(0.02, Input::None);
        let now = hub.made.loudness.get();
        assert!(now - last <= 45.0 * 0.02 + 0.01, "from {last} to {now} in one picture");
        last = now;
    }
    assert!((55.0..66.0).contains(&last), "after 0.4 s: {last}");
    for _ in 0..60 {
        r.step(0.02, Input::None);
    }
    let there = hub.made.loudness.get();
    assert!((76.0..85.1).contains(&there), "in the end {there}");
    // Down at once.
    r.mem.pointer = Some((n.x + n.w * 0.2, n.y + n.h / 2.0));
    r.step(0.02, Input::None);
    r.step(0.02, Input::Up);
    assert!(hub.made.loudness.get() < 50.0);
}

#[test]
fn buttons_send_their_commands() {
    use Page::*;
    let k = address_key(PAIR);
    let cases: Vec<(Page, String, &str)> = vec![
        (Loudness, "sleep/30".into(), "App(SleepTimer(Some(30)))"),
        (Loudness, "ear/play".into(), "Media(Clip(Some(Speech)))"),
        (Loudness, "ear/first".into(), "App(FirstRun)"),
        (Programs, "fortnite.exe/mute".into(), "Loud(MuteProgram(ProgramKey(\"fortnite.exe\"), true))"),
        (Caught, "caught/clear".into(), "Loud(ClearCaught)"),
        (Headphones, format!("pair/{k}/connect"), "App(ToggleHeadphones(73588229205))"),
        (Headphones, format!("extra/{k}/picture"), "App(PickPicture(73588229205))"),
        (Headphones, format!("extra/{k}/how"), "App(Web(\"https://github.com/RafalOfficial/why-is-this-so-loud/blob/main/docs/keys-from-a-mac.md\"))"),
        (Sound, "output/1".into(), "Sound(Output(\"demo-speakers\"))"),
        (Sound, "fix/go".into(), "Sound(Fix)"),
        (Sound, "mic/mute".into(), "Sound(MuteMic(true))"),
        (Sound, "phone/pair".into(), "App(WindowsPage(\"ms-settings:bluetooth\"))"),
        (Checks, "report/save".into(), "App(SaveReport)"),
        (Checks, "check/0/fix".into(), "App(WindowsPage(\"ms-settings:sound\"))"),
        (About, "start/on".into(), "App(StartWithWindows(false))"),
        (About, "update/look".into(), "App(LookForUpdate)"),
        (About, "file/save".into(), "App(SaveSettings)"),
        (About, "file/load".into(), "App(LoadSettings)"),
        (About, "privacy/more".into(), "App(Web(\"https://github.com/RafalOfficial/why-is-this-so-loud/blob/main/PRIVACY.md\"))"),
        (About, "people/code".into(), "App(Web(\"https://github.com/RafalOfficial/why-is-this-so-loud\"))"),
        (About, "people/others".into(), "App(Web(\"https://github.com/RafalOfficial/why-is-this-so-loud/blob/main/THIRD-PARTY.md\"))"),
    ];
    for (page, id, want) in cases {
        let hub = Stage::new();
        let mut b = Book::new(hub.clone(), page);
        assert!(robot(&mut b).click(&id), "{page:?}: no button {id}");
        assert_eq!(hub.sent().last().map(String::as_str), Some(want), "{id}: {:?}", hub.sent());
    }
}

#[test]
fn starting_over_asks_first() {
    let hub = Stage::new();
    let mut b = Book::new(hub.clone(), Page::About);
    let mut r = robot(&mut b);
    let sent = |h: &Stage| h.sent().iter().any(|c| c.contains("ResetSettings"));
    assert!(r.click("file/reset") && !sent(&hub));
    assert!(r.click("file/no") && !sent(&hub));
    assert!(r.click("file/reset") && r.click("file/really") && sent(&hub));
}

#[test]
fn an_update_is_installed_only_with_a_yes() {
    for (id, want) in [("update/go", "App(InstallUpdate)"), ("update/skip", "App(SkipUpdate)")] {
        let hub = Stage::new();
        *hub.app.borrow_mut() = Some(Box::new(|v| v.update = Update::There { version: "1.1".into(), news: vec!["Something new".into()] }));
        let mut b = Book::new(hub.clone(), Page::About);
        assert!(robot(&mut b).click(id));
        assert_eq!(hub.sent().last().map(String::as_str), Some(want));
    }
}

#[test]
fn the_mixer_remembers_wishes_and_forgets_them() {
    let hub = Stage::new();
    let key = ProgramKey("discord.exe".into());
    let mine = |h: &Stage| h.settings().programs.get(&key).cloned();
    let k = key.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |_| {
        let _ = &k;
    }));
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    r.slide("discord.exe/offset", 5.0);
    assert_eq!(mine(&hub).map(|p| (p.offset, p.name)), Some((5.0, "Discord".into())));
    assert!(r.click("discord.exe/more"));
    assert!(r.click("discord.exe/like-the-rest"));
    assert_eq!(mine(&hub), None, "nothing special any more, so no entry");
    assert!(r.click("discord.exe/alone"));
    assert!(mine(&hub).unwrap().exempt);
    assert!(r.click("discord.exe/alone"));
    assert!(r.click("discord.exe/game/1"));
    assert_eq!(mine(&hub).unwrap().game, Some(true));
    assert!(r.click("discord.exe/game/0"));
    assert!(r.click("discord.exe/output") && r.click("discord.exe/output/2"));
    assert_eq!(mine(&hub).unwrap().output.as_deref(), Some("demo-speakers"));
    assert_eq!(hub.sent().last().unwrap(), "Sound(ProgramOutput(ProgramKey(\"discord.exe\"), Some(\"demo-speakers\")))");
    assert!(r.click("discord.exe/output") && r.click("discord.exe/output/0"));
    assert_eq!(mine(&hub), None);
    assert!(r.click("discord.exe/forget"));
    assert_eq!(hub.sent().last().unwrap(), "Loud(Forget(ProgramKey(\"discord.exe\")))");
}

#[test]
fn programs_that_are_gone_can_be_forgotten() {
    let hub = Stage::new();
    let key = ProgramKey("game.exe|somebody".into());
    hub.change(&mut |s| {
        s.programs.insert(key.clone(), base::settings::Program { name: "Game".into(), offset: -6.0, output: Some("x".into()), ..Default::default() });
    });
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    let said = r.node("closed/game.exe").unwrap().value.clone();
    assert!(said.contains("6 dB") && said.contains(", "), "{said}");
    assert!(r.click("closed/game.exe/forget"));
    assert!(hub.settings().programs.is_empty() && r.node("closed/game.exe").is_none());
    assert!(hub.sent().iter().any(|c| c.starts_with("Sound(ProgramOutput(")));
}

#[test]
fn nobody_jumps_away_in_the_mixer() {
    let hub = Stage::new();
    let turned = Rc::new(Cell::new(false));
    let t = turned.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |v| if t.get() { v.programs.reverse() }));
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    let order = |r: &Robot| r.mem.nodes.iter().filter(|n| n.id.ends_with("/offset")).map(|n| n.id.clone()).collect::<Vec<_>>();
    let before = order(&r);
    turned.set(true);
    r.wait(0.2);
    assert_eq!((before.len(), order(&r)), (4, before));
}

#[test]
fn what_was_that_gives_room_and_takes_it_back() {
    let hub = Stage::new();
    // The made-up moments get their time from now on every call: hold it.
    let caught = hub.made.loud().caught.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |v| v.caught = caught.clone()));
    let key = ProgramKey("firefox.exe".into());
    let mine = |h: &Stage| h.settings().programs.get(&key).map(|p| (p.offset, p.exempt));
    let mut b = Book::new(hub.clone(), Page::Caught);
    let mut r = robot(&mut b);
    assert!(r.click("caught/0/fine"));
    assert_eq!(mine(&hub), Some((3.0, false)));
    assert!(r.click("caught/0/undo"));
    assert_eq!(mine(&hub), None);
    // As loud as it was then, and the guard stays awake for more than that.
    assert!(r.click("caught/0/always"));
    let v = hub.loud();
    let then = (v.caught[0].would_be - v.output.as_ref().unwrap().loudness).round().clamp(3.0, 24.0);
    assert_eq!(mine(&hub), Some((then, false)));
    assert!(r.click("caught/0/undo"));
    assert_eq!(mine(&hub), None);
    // Another moment opens with a click, and the first one closes.
    assert!(r.node("caught/1/fine").is_none() && r.click("caught/1/open"));
    assert!(r.node("caught/1/fine").is_some() && r.node("caught/0/fine").is_none());
}

#[test]
fn headphones_get_a_new_name() {
    let hub = Stage::new();
    let k = address_key(PAIR);
    let mut b = Book::new(hub.clone(), Page::Headphones);
    let mut r = robot(&mut b);
    assert!(r.click(&format!("pair/{k}/rename")));
    let field = format!("pair/{k}/name");
    assert_eq!(r.node(&field).unwrap().value, "AirPods Pro");
    r.step(0.02, Input::Focus(field.clone()));
    r.key(Key::All);
    for c in "Moje".chars() {
        r.step(0.02, Input::Text(c.into()));
    }
    r.wait(0.05);
    assert_eq!(r.node(&field).unwrap().value, "Moje");
    r.key(Key::Enter);
    assert!(r.node(&field).is_none());
    assert_eq!(hub.settings().pairs[&k].name.as_deref(), Some("Moje"));
    // Esc changes nothing.
    assert!(r.click(&format!("pair/{k}/rename")));
    r.step(0.02, Input::Focus(field.clone()));
    r.step(0.02, Input::Text("x".into()));
    r.key(Key::Esc);
    assert!(r.node(&field).is_none());
    assert_eq!(hub.settings().pairs[&k].name.as_deref(), Some("Moje"));
}

#[test]
fn keys_from_a_mac_are_only_taken_when_they_are_keys() {
    let hub = Stage::new();
    let k = address_key(PAIR);
    let mut b = Book::new(hub.clone(), Page::Headphones);
    let mut r = robot(&mut b);
    let id = format!("extra/{k}/battery");
    assert!(r.show(&id));
    for c in "00112233445566778899AABBCCDDEE".chars() {
        r.step(0.01, Input::Text(c.into()));
    }
    assert!(hub.settings().pairs.get(&k).is_none_or(|p| p.battery_key.is_none()));
    assert!(r.mem.nodes.iter().any(|n| n.name.contains(" 32 ")), "it says what a key looks like");
    r.step(0.01, Input::Text("F".into()));
    r.step(0.01, Input::Text("F".into()));
    assert_eq!(hub.settings().pairs[&k].battery_key.as_deref(), Some("00112233445566778899aabbccddeeff"));
    assert!(hub.settings().pairs[&k].identity_key.is_none());
}

#[test]
fn lists_on_the_sound_page() {
    let hub = Stage::new();
    hub.change(&mut |s| {
        s.sound.call_mode = base::settings::CallMode::OnlyInCalls;
        s.pods.to_speakers = true;
    });
    *hub.media.borrow_mut() = Some(Box::new(|v| v.phones = vec![("a".into(), "Phone".into())]));
    let mut b = Book::new(hub.clone(), Page::Sound);
    let mut r = robot(&mut b);
    assert!(r.click("mic/which") && r.click("mic/which/1"));
    assert_eq!(hub.settings().sound.mic.as_deref(), Some("demo-mic"));
    assert!(r.click("mic/which") && r.click("mic/which/0"));
    assert_eq!(hub.settings().sound.mic, None);
    assert!(r.click("call/zoom.exe"));
    assert!(!hub.settings().sound.call_programs.iter().any(|p| p == "zoom.exe"));
    assert!(r.show("call/new"));
    for c in "Viber".chars() {
        r.step(0.01, Input::Text(c.into()));
    }
    assert!(r.click("call/add"));
    assert_eq!(hub.settings().sound.call_programs.last().unwrap(), "viber.exe");
    assert!(r.click("which/1"));
    assert_eq!(hub.settings().outputs["demo-speakers"].headphones, Some(true));
    assert!(r.click("phone/0"));
    assert_eq!(hub.sent().last().unwrap(), "Media(Phone(Some(\"a\")))");
    assert!(r.click("phone/private"));
    assert!(!hub.settings().sound.phone_private);
    // And the speakers for "both are out", on the page before.
    let mut b = Book::new(hub.clone(), Page::Headphones);
    let mut r = robot(&mut b);
    assert!(r.click("to-speakers/which") && r.click("to-speakers/which/1"));
    assert_eq!(hub.settings().pods.speakers.as_deref(), Some("demo-speakers"));
}

#[test]
fn a_shortcut_is_pressed_changed_and_removed() {
    let hub = Stage::new();
    let raw = |key: u16, ctrl: bool, shift: bool| Input::Raw { key, ctrl, alt: false, shift, win: false };
    let mut b = Book::new(hub.clone(), Page::Shortcuts);
    let mut r = robot(&mut b);
    assert!(r.click("ideas/use"));
    assert_eq!(hub.sent()[hub.sent().len() - 2..], ["App(SetKey(\"connect\", Some(\"Ctrl+Shift+F9\")))", "App(SetKey(\"hush\", Some(\"Ctrl+Shift+F10\")))"]);
    assert!(r.click("add/panel"));
    assert_eq!(hub.sent().last().unwrap(), "App(HoldKeys(true))");
    assert!(r.raw && r.node("key/panel").is_some());
    r.step(0.02, raw(0x11, true, false));
    r.step(0.02, raw(0x10, true, true));
    assert!(r.raw, "Ctrl and Shift alone are not enough");
    r.step(0.02, raw(0x7A, true, true));
    assert_eq!(hub.sent()[hub.sent().len() - 2..], ["App(HoldKeys(false))", "App(SetKey(\"panel\", Some(\"Ctrl+Shift+F11\")))"]);
    assert!(!r.raw);
    // Esc leaves it, Backspace removes it.
    hub.change(&mut |s| s.keys.hush = Some("Ctrl+Shift+F10".into()));
    r.wait(0.1);
    assert!(r.click("key/hush"));
    r.step(0.02, raw(0x1B, false, false));
    assert_eq!(hub.sent().last().unwrap(), "App(HoldKeys(false))");
    assert!(r.click("key/hush"));
    r.step(0.02, raw(0x08, false, false));
    assert_eq!(hub.sent().last().unwrap(), "App(SetKey(\"hush\", None))");
    // Nobody presses anything: the old shortcuts come back by themselves.
    assert!(r.click("key/hush") && r.raw);
    r.wait(21.0);
    assert!(!r.raw);
    assert_eq!(hub.sent().last().unwrap(), "App(HoldKeys(false))");
    // The page is left in the middle.
    assert!(r.click("key/hush") && r.raw);
    r.click("list/Look");
    assert_eq!(hub.sent().last().unwrap(), "App(HoldKeys(false))");
}

#[test]
fn a_taken_shortcut_says_so() {
    let hub = Stage::new();
    hub.change(&mut |s| s.keys.hush = Some("Ctrl+Shift+F10".into()));
    *hub.app.borrow_mut() = Some(Box::new(|v| v.key_problems = vec![("hush".into(), "Another program has these keys.".into())]));
    let mut b = Book::new(hub, Page::Shortcuts);
    let r = robot(&mut b);
    assert!(r.mem.nodes.iter().any(|n| n.name == "Another program has these keys."));
}

#[test]
fn the_voice_across_the_table_corrects_the_estimate_and_gives_the_loudness_back() {
    let hub = Stage::new();
    // The volume part believes 4 of the 6 dB.
    let h = std::rc::Rc::downgrade(&hub);
    *hub.loud.borrow_mut() = Some(Box::new(move |v| {
        if h.upgrade().is_some_and(|h| h.sent().iter().any(|c| c.contains("SoundsLike"))) {
            v.output.as_mut().unwrap().loudest -= 4.0;
        }
    }));
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = robot(&mut b);
    assert!(r.click("ear/play"));
    let s = hub.sent();
    assert_eq!(s[s.len() - 2..], ["Loud(Loudness(50.0))", "Media(Clip(Some(Speech)))"], "quiet first");
    for _ in 0..4 {
        r.slide("ear/level", 66.0);
    }
    assert_eq!(hub.made.loudness.get(), 66.0);
    assert!(r.click("ear/fits"));
    let s = hub.sent();
    // It was 72 before, and all numbers are 4 lower now, so the same volume is called 68.
    assert_eq!(s[s.len() - 3..], ["Media(Clip(None))", "Loud(SoundsLike(60.0))", "Loud(Loudness(68.0))"]);
    // Closed in the middle: as it was.
    hub.made.loudness.set(70.0);
    assert!(r.click("ear/play"));
    r.slide("ear/level", 55.0);
    b.closed();
    let s = hub.sent();
    assert!(s.contains(&"Loud(Loudness(70.0))".to_string()) && s.contains(&"Media(Clip(None))".to_string()));
}

/// Headphones come while something on the page is still on its way. Nothing of it reaches them.
#[test]
fn what_was_meant_for_one_output_never_reaches_the_next() {
    let hub = Stage::new();
    let other = std::rc::Rc::new(std::cell::Cell::new(false));
    let o = other.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |v| {
        if o.get() {
            v.output.as_mut().unwrap().id = "another".into();
        }
    }));
    hub.made.loudness.set(50.0);
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = robot(&mut b);
    // A click far up: it climbs there by itself.
    r.wait(0.1);
    let n = r.node("loudness").unwrap().seen;
    r.mem.pointer = Some((n.x + n.w - 3.0, n.y + n.h / 2.0));
    for i in [Input::None, Input::Down, Input::Up] {
        r.step(0.02, i);
    }
    r.wait(0.2);
    let climbs = hub.sent().len();
    r.wait(0.1);
    assert!(hub.sent().len() > climbs, "it climbs: {:?}", hub.sent());
    let turned = |from: usize| hub.sent()[from..].iter().filter(|c| c.contains("Loudness(")).count();
    other.set(true);
    let before = hub.sent().len();
    r.wait(0.5);
    assert_eq!(turned(before), 0, "{:?}", &hub.sent()[before..]);
    // The same with the voice across the table: it ends, and the loudness from before was that of the other output.
    other.set(false);
    assert!(r.click("ear/play"));
    r.slide("ear/level", 55.0);
    other.set(true);
    let before = hub.sent().len();
    r.wait(0.2);
    assert_eq!(hub.sent()[before..], ["Media(Clip(None))"]);
    b.closed();
    assert_eq!(turned(before), 0, "{:?}", &hub.sent()[before..]);
}

#[test]
fn the_voice_never_shouts() {
    let hub = Stage::new();
    // The volume stays where it is, whatever is sent.
    *hub.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().loudness = 92.0));
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = robot(&mut b);
    assert!(r.click("ear/play"));
    r.wait(4.0);
    assert!(r.click("ear/play"));
    r.wait(4.0);
    assert!(!hub.sent().iter().any(|c| c.contains("Speech")), "{:?}", hub.sent());
}

#[test]
fn the_pages_can_be_turned_with_mouse_and_keys() {
    let hub = Stage::new();
    let mut b = Book::new(hub, Page::Loudness);
    let mut r = robot(&mut b);
    for p in PAGES {
        assert!(r.click(&format!("list/{p:?}")), "{p:?}");
        r.wait(0.3);
        assert_eq!(r.node(&format!("list/{p:?}")).unwrap().on, Some(true));
        assert!(r.mem.nodes.iter().any(|n| n.id.starts_with("title/")));
    }
    r.step(0.02, Input::Focus("list/About".into()));
    r.key(Key::Down);
    assert_eq!(r.node("list/Loudness").unwrap().on, Some(true), "round the corner");
    r.key(Key::Up);
    assert_eq!(r.node("list/About").unwrap().on, Some(true));
}

#[test]
fn the_window_says_when_nobody_looks_any_more() {
    let hub = Stage::new();
    let mut b = Book::new(hub.clone(), Page::Programs);
    assert_eq!(hub.sent(), ["Loud(Watch(true))"]);
    b.closed();
    assert_eq!(hub.sent().last().unwrap(), "Loud(Watch(false))");
}

/// A few bent views, so that every part of every page shows up at least once.
pub fn everything() -> Rc<Stage> {
    use base::{hub::Check, sound::*};
    let h = Stage::new();
    h.change(&mut |s| {
        s.loud.night.on = true;
        (s.look.floating_fox, s.look.pigeon_found, s.look.pigeon) = (true, true, true);
        s.look.fox_at = window::screens().first().map(|s| base::settings::Perch { screen: s.id.clone(), x: 0.4, y: 0.4 });
        s.sound.call_mode = base::settings::CallMode::OnlyInCalls;
        s.pods.to_speakers = true;
        s.pods.quieter_instead = true;
        s.pods.history = true;
        s.keys.connect = Some("Ctrl+Alt+Shift+PageDown".into());
        s.keys.louder = Some("Ctrl+Alt+PageUp".into());
        s.programs.insert(ProgramKey("game.exe|x".into()), base::settings::Program { name: "A game with quite a long name".into(), offset: -4.0, ..Default::default() });
    });
    *h.sound.borrow_mut() = Some(Box::new(|v| {
        v.in_call_quality = Some((PAIR, ProgramKey("discord.exe".into()), "Discord".into()));
        v.headsets.push(Headset { address: 9, name: "WH-1000XM5".into(), battery: Some(70), ..Default::default() });
        for (t, why) in [(400, Why::Microphone("Discord".into())), (9000, Why::WeakSignal(-88)), (90_000, Why::Battery(5)), (200_000, Why::Unknown)] {
            v.drops.push(base::sound::Drop { at: std::time::SystemTime::now() - std::time::Duration::from_secs(t), address: 0, headset: "AirPods Pro".into(), why, ms: Some(1900) });
        }
    }));
    *h.media.borrow_mut() = Some(Box::new(|v| v.phones = vec![("a".into(), "Phone".into()), ("b".into(), "Another phone with a long name".into())]));
    *h.app.borrow_mut() = Some(Box::new(|v| {
        v.update = Update::There { version: "1.1".into(), news: vec!["The fox can wear a hat.".into(), "Connecting takes half as long on some Bluetooth sticks, and this line is long.".into()] };
        v.checks.push(Check { what: "Bluetooth".into(), health: Health::Bad, text: "It's switched off, so the fox can't hear your AirPods.".into(), fix: Some(("Switch it on".into(), base::Cmd::Sound(SoundCmd::Bluetooth(true)))) });
        v.key_problems = vec![("louder".into(), "Another program already uses these keys. Please pick others.".into())];
    }));
    *h.loud.borrow_mut() = Some(Box::new(|v| {
        v.resting = true;
        v.notices.push(LoudNotice::Exclusive(ProgramKey("spotify.exe".into()), "Spotify".into()));
    }));
    h
}

/// Two widgets on top of each other, or something outside of the window.
pub fn collisions(r: &Robot) -> Vec<String> {
    let mut bad = vec![];
    let solid: Vec<&Node> = r.mem.nodes.iter().filter(|n| n.role != Role::Picture && n.rect.w > 0.0 && n.rect.h > 0.0).collect();
    for (i, a) in solid.iter().enumerate() {
        if a.rect.x < -0.5 || a.rect.right() > r.size.0 + 0.5 {
            bad.push(format!("{} leaves the window: {:?}", a.id, a.rect));
        }
        for b in &solid[i + 1..] {
            let c = a.rect.cut(b.rect);
            if c.w > 1.5 && c.h > 1.5 {
                bad.push(format!("{} lies on {}: {:?} {:?}", a.id, b.id, a.rect, b.rect));
            }
        }
    }
    bad
}

#[test]
fn nothing_overlaps_at_any_size() {
    for page in PAGES {
        for (w, h, scale) in [(868.0, 640.0, 1.0), (560.0, 460.0, 1.0), (560.0, 460.0, 1.25), (640.0, 500.0, 1.5), (720.0, 520.0, 2.0), (1500.0, 900.0, 1.0)] {
            let mut b = Book::new(everything(), page);
            b.unfold();
            if page == Page::Programs {
                b.keep.program = Some(ProgramKey("spotify.exe".into()));
            }
            let mut r = Robot::new(&mut b, w, h);
            r.scale = scale;
            r.wait(0.2);
            let bad = collisions(&r);
            assert!(bad.is_empty(), "{page:?} at {w} x {h}, scale {scale}:\n{}", bad.join("\n"));
        }
    }
}

#[test]
fn everything_can_be_reached_with_the_keyboard_and_has_a_name() {
    for page in PAGES {
        let mut b = Book::new(everything(), page);
        b.unfold();
        let mut r = Robot::new(&mut b, 700.0, 460.0);
        r.wait(0.2);
        let all: Vec<String> = r.mem.nodes.iter().filter(|n| n.focusable).map(|n| n.id.clone()).collect();
        for n in &r.mem.nodes {
            assert!(!n.name.trim().is_empty(), "{page:?}: {} has no name", n.id);
        }
        let mut once = all.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), all.len(), "{page:?}: two widgets with the same id");
        for id in &all {
            r.key(Key::Tab);
            r.wait(0.05);
            assert_eq!(r.mem.focus.as_ref(), Some(id), "{page:?}: the order of Tab");
            let n = r.node(id).unwrap();
            assert!(n.seen.w > 0.0 && n.seen.h >= n.rect.h.min(300.0) * 0.6, "{page:?}: {id} has the focus and can't be seen: {:?} of {:?}", n.seen, n.rect);
        }
        r.key(Key::Tab);
        assert_eq!(r.mem.focus.as_ref(), all.first(), "{page:?}: round the corner");
    }
}

#[test]
fn the_fox_moves_or_holds_still_as_the_person_says() {
    for windows_is_still in [false, true] {
        let hub = Stage::new();
        let mut b = Book::new(hub.clone(), Page::Look);
        b.keep.windows_still = Some(windows_is_still);
        let mut r = Robot::new(&mut b, 868.0, 700.0);
        let on = |r: &Robot| r.node("moving/on").unwrap().on;
        // Nothing said yet: like Windows.
        assert_eq!((hub.settings().look.move_anyway, on(&r)), (None, Some(!windows_is_still)));
        for _ in 0..2 {
            let want = !on(&r).unwrap();
            assert!(r.click("moving/on"));
            assert_eq!((hub.settings().look.move_anyway, on(&r)), (Some(want), Some(want)), "Windows is still: {windows_is_still}");
        }
    }
}

#[test]
fn a_program_gets_louder_only_slowly_and_quieter_at_once() {
    let hub = Stage::new();
    let key = ProgramKey("fortnite.exe".into());
    let wish = |h: &Stage| h.settings().program(&key).offset;
    hub.change(&mut |s| s.programs.entry(key.clone()).or_default().offset = -20.0);
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    let n = r.node("fortnite.exe/offset").unwrap().seen;
    r.mem.pointer = Some((n.x + n.w - 2.0, n.y + n.h / 2.0));
    r.step(0.02, Input::None);
    r.step(0.02, Input::Down);
    let from = wish(&hub);
    for i in 1..=10 {
        r.step(0.02, Input::None);
        // Written down in steps of half a dB.
        let most = from + super::parts::RISE * 0.02 * i as f32 + 0.5;
        assert!(wish(&hub) <= most, "{} after {} ms", wish(&hub), i * 20);
    }
    assert!(wish(&hub) > -14.0, "but it does get there: {}", wish(&hub));
    for _ in 0..60 {
        r.step(0.02, Input::None);
    }
    assert_eq!(wish(&hub), 12.0);
    r.mem.pointer = Some((n.x + 2.0, n.y + n.h / 2.0));
    r.step(0.02, Input::None);
    assert_eq!(wish(&hub), -24.0);
    r.step(0.02, Input::Up);
}

#[test]
fn a_language_is_picked_from_the_list() {
    let hub = Stage::new();
    let mut b = Book::new(hub.clone(), Page::Look);
    let mut r = robot(&mut b);
    assert!(r.click("language") && r.click("language/1"));
    assert_eq!(hub.settings().app.language.as_deref(), Some("pl"));
}

#[test]
fn a_new_name_can_be_typed_right_away() {
    let k = address_key(PAIR);
    let hub = Stage::new();
    let mut b = Book::new(hub.clone(), Page::Headphones);
    let mut r = robot(&mut b);
    r.show(&format!("pair/{k}/rename"));
    let p = r.node(&format!("pair/{k}/rename")).unwrap().seen.center();
    r.mem.pointer = Some(p);
    for i in [Input::None, Input::Down, Input::Up, Input::Key(Key::All), Input::Text("Moje ą".into()), Input::Key(Key::Enter)] {
        r.step(0.02, i);
    }
    assert_eq!(hub.settings().pair(PAIR).name.as_deref(), Some("Moje ą"));
}

#[test]
fn page_keys_belong_to_the_slider_that_has_the_keyboard() {
    let hub = Stage::new();
    let mut b = Book::new(hub.clone(), Page::Loudness);
    b.unfold();
    let mut r = Robot::new(&mut b, 868.0, 420.0);
    assert!(r.show("ceiling/level"), "{:?}", r.mem.nodes.iter().map(|n| &n.id).collect::<Vec<_>>());
    let (at, was) = (r.node("ceiling/level").unwrap().rect.y, hub.settings().output("demo-airpods").ceiling);
    r.key(Key::PageDown);
    r.wait(0.5);
    assert_eq!(r.node("ceiling/level").unwrap().rect.y, at);
    assert!(hub.settings().output("demo-airpods").ceiling < was);
}

#[test]
fn the_battery_stands_on_the_taskbar_without_the_fox() {
    let hub = Stage::new();
    hub.change(&mut |s| (s.look.floating_fox, s.look.taskbar_battery) = (false, true));
    let mut p = crate::pet::Pet::new(hub.clone());
    let r = Robot::new(&mut p, 180.0, 144.0);
    let n = r.node("fox").unwrap();
    assert!(n.value.contains("80%") && n.value.contains("70%"), "{:?}", n.value);
    assert!(n.rect.w < 120.0 && n.rect.h < 30.0, "only the numbers can be clicked: {:?}", n.rect);
}

#[test]
fn two_programs_with_one_file_name_are_two() {
    let hub = Stage::new();
    *hub.loud.borrow_mut() = Some(Box::new(|v| {
        v.programs.truncate(2);
        (v.programs[0].key, v.programs[1].key) = (ProgramKey("launcher.exe|one".into()), ProgramKey("launcher.exe|two".into()));
    }));
    let mut b = Book::new(hub.clone(), Page::Programs);
    let r = robot(&mut b);
    let ids: Vec<_> = r.mem.nodes.iter().map(|n| n.id.clone()).collect();
    assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len(), "{ids:?}");
}

#[test]
fn muted_is_said_everywhere() {
    let hub = Stage::new();
    *hub.loud.borrow_mut() = Some(Box::new(|v| v.output.as_mut().unwrap().muted = true));
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let r = robot(&mut b);
    assert!(!r.node("now/words").unwrap().name.contains("72"));
}

#[test]
fn looking_changes_nothing() {
    let odd = || {
        let hub = Stage::new();
        let key = hub.loud().programs[0].key.clone();
        hub.change(&mut |s| {
            s.loud.target = -23.7;
            s.loud.pings_lower = 7.3;
            s.loud.night.on = true;
            s.loud.night.ceiling = 34.4;
            s.sound.gentle_start = Some(3);
            s.pods.card_seconds = 41;
            s.pods.nearest = -61;
            s.pods.low = Some(17);
            s.pods.quieter_instead = true;
            s.pods.quieter_by = 11.5;
            for o in ["demo-airpods", "demo-speakers"] {
                s.outputs.entry(o.into()).or_default().ceiling = Some(118.6);
            }
            // Pulled to nothing in Windows' mixer.
            s.programs.entry(key.clone()).or_default().offset = -40.0;
        });
        hub
    };
    for page in PAGES {
        let hub = odd();
        let (before, sent) = (text(&hub.settings()), hub.sent().len());
        let mut b = Book::new(hub.clone(), page);
        let mut r = robot(&mut b);
        r.wait(0.5);
        let mut d = vec![];
        differences(&before, &text(&hub.settings()), "", &mut d);
        assert!(d.is_empty(), "{page:?}: {d:?}");
        // The levels of the programs are only sent while somebody looks at them.
        let asked: Vec<_> = hub.sent()[sent..].iter().filter(|c| !c.contains("Watch(")).cloned().collect();
        assert!(asked.is_empty(), "{page:?}: {asked:?}");
    }
}

#[test]
fn below_ten_percent_is_never_called_zero() {
    let said = super::sound::why(&base::sound::Why::Battery(0));
    assert!(said.contains("10%") && !said.contains(" 0%"), "{said}");
}

// ---- a wish that meets something

/// The limit is 72 and the highest level 82, as a person has it who wonders why nothing gets louder.
fn with_a_highest_level(top: f32) -> Rc<Stage> {
    let hub = Stage::new();
    hub.change(&mut |s| s.outputs.get_mut("demo-airpods").unwrap().ceiling = Some(top));
    *hub.loud.borrow_mut() = Some(Box::new(move |v| v.output.as_mut().unwrap().ceiling = Some(top)));
    hub
}
fn wish(hub: &Stage, k: &str, offset: f32) {
    hub.change(&mut |s| s.programs.entry(ProgramKey(k.into())).or_default().offset = offset);
}
/// All texts that stand between these two heights.
fn between(r: &Robot, top: f32, bottom: f32) -> String {
    r.mem.nodes.iter().filter(|n| n.role == Role::Text && n.rect.y >= top && n.rect.y < bottom).map(|n| n.name.clone()).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_wish_that_meets_the_highest_level_says_so_and_leads_there() {
    let hub = with_a_highest_level(82.0);
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = Robot::new(&mut b, 868.0, 640.0);
    // Between this slider and the next program, with everything folded together.
    let below = |r: &Robot| between(r, r.node("fortnite.exe/offset").unwrap().rect.bottom() - 1.0, r.node("discord.exe/offset").unwrap().rect.y - 24.0);
    for quiet in [0.0, 5.0, 9.0] {
        wish(&hub, "fortnite.exe", quiet);
        r.wait(0.1);
        assert!(r.node("fortnite.exe/stop").is_none() && below(&r).is_empty(), "with {quiet}: {}", below(&r));
    }
    // 72 and 10 is exactly there: any further up changes nothing.
    for much in [10.0, 12.0, 15.0] {
        wish(&hub, "fortnite.exe", much);
        r.wait(0.1);
        assert!(below(&r).contains("82"), "with {much}: {}", below(&r));
        let said = &r.node("fortnite.exe/offset").unwrap().value;
        assert!(said.contains("82") && said.contains(&format!("{much}")), "a screen reader hears it, too: {said}");
    }
    assert!(r.click("fortnite.exe/stop"));
    r.wait(0.9);
    assert_eq!(r.node("list/Loudness").unwrap().on, Some(true));
    let n = r.node("ceiling/level").expect("the part under More is open");
    assert!(n.seen.h > 0.9 * n.rect.h && n.seen.w > 0.0, "it's in sight: {:?} of {:?}", n.seen, n.rect);
    assert_eq!(r.mem.focus.as_deref(), Some("ceiling/level"), "and has the keyboard");
    // From then on the page is the person's again.
    r.step(0.02, Input::Focus("even".into()));
    r.wait(0.3);
    assert_eq!(r.mem.focus.as_deref(), Some("even"));
}

#[test]
fn a_program_says_why_its_slider_does_nothing() {
    use super::programs::{Stop, stop};
    let hub = with_a_highest_level(82.0);
    let find = |v: &LoudView, k: &str| v.programs.iter().find(|p| p.key.0 == k).unwrap().clone();
    let v = (*hub.loud()).clone();
    let set = |f: &dyn Fn(&mut Settings)| {
        let mut s = (*hub.settings()).clone();
        f(&mut s);
        s
    };
    let usual = set(&|_| {});
    // Discord comes to 66 by itself, and its slider in Windows is at 100 % already.
    let discord = find(&v, "discord.exe");
    assert_eq!((stop(&discord, 0.0, &usual, &v), stop(&discord, 12.0, &usual, &v)), (None, Some(Stop::Itself)));
    let game = find(&v, "fortnite.exe");
    assert_eq!((stop(&game, 5.0, &usual, &v), stop(&game, 15.0, &usual, &v)), (None, Some(Stop::Highest(82.0))));
    // Windows is turned down by 10 dB: everything is quieter by that, and the highest level is in the way all the same.
    let mut quiet = v.clone();
    quiet.output.as_mut().unwrap().loudness = 62.0;
    let now = ProgramView { would_be: Some(77.0), is: Some(72.0), turned: -5.0, ..game.clone() };
    assert_eq!((stop(&now, 5.0, &usual, &quiet), stop(&now, 15.0, &usual, &quiet)), (None, Some(Stop::Highest(82.0))));
    // At night it's another limit, and another place where that can be changed.
    let night = set(&|s| (s.loud.night.on, s.loud.night.from, s.loud.night.to, s.loud.night.ceiling) = (true, 1, 0, 65.0));
    let mut dark = v.clone();
    let o = dark.output.as_mut().unwrap();
    (o.ceiling, o.limit) = (Some(65.0), Some(65.0));
    assert_eq!(stop(&game, 1.0, &night, &dark), Some(Stop::Night(65.0)));
    assert_eq!((Stop::Night(65.0).place(), Stop::Highest(82.0).place(), Stop::Itself.place()), (Some("night/level"), Some("ceiling/level"), None));
    // Nobody holds it, it's somewhere else, or it's quiet by itself and only silent right now: none of these numbers are about it.
    for f in [(|v: &mut LoudView, _: &mut ProgramView| v.on = false) as fn(&mut LoudView, &mut ProgramView), |_, p| p.exempt = true, |_, p| p.elsewhere = Some("Monitor".into()), |_, p| (p.playing, p.would_be) = (false, Some(70.0))] {
        let (mut w, mut p) = (v.clone(), game.clone());
        f(&mut w, &mut p);
        assert_eq!(stop(&p, 15.0, &usual, &w), None);
    }
    // Extremely loud by itself: that has its line without any wish. With the highest level right there, that one says more.
    let loud = ProgramView { gentle: true, is: Some(76.0), ..game.clone() };
    assert_eq!((stop(&loud, 0.0, &usual, &v), stop(&loud, 15.0, &usual, &v)), (Some(Stop::Gentle), Some(Stop::Gentle)));
    assert_eq!(stop(&ProgramView { is: Some(82.0), ..loud }, 15.0, &usual, &v), Some(Stop::Highest(82.0)));
}

#[test]
fn the_page_says_why_nothing_happens_with_a_slider() {
    // Folded open, and then muted, left alone, and with nobody who holds anything.
    let bends: [fn(&mut LoudView); 4] = [|_| {}, |v| v.programs[0].muted = true, |v| v.programs[0].exempt = true, |v| (v.on, v.resting) = (false, true)];
    let mut said = vec![];
    for f in bends {
        let hub = Stage::new();
        *hub.loud.borrow_mut() = Some(Box::new(f));
        wish(&hub, "fortnite.exe", 6.0);
        let mut b = Book::new(hub.clone(), Page::Programs);
        let mut r = robot(&mut b);
        assert!(r.click("fortnite.exe/more"));
        said.push(between(&r, r.node("fortnite.exe/offset").unwrap().rect.bottom(), r.node("fortnite.exe/alone").unwrap().rect.y));
    }
    let all: BTreeSet<&String> = said.iter().collect();
    assert!(all.len() == 4 && said.iter().all(|s| !s.is_empty()), "each of them has words of its own: {said:#?}");
    assert!(said[0].contains("87") && said[1..].iter().all(|s| !s.contains("87")), "and nobody says how loud it would be when that isn't so: {said:#?}");
}

/// Programs for recording are left alone without anybody asking. The switch has to say so, and it has to work.
#[test]
fn a_recorder_is_left_alone_until_somebody_says_otherwise() {
    let hub = Stage::new();
    let key = ProgramKey("fortnite.exe".into());
    // As the volume part does it: a line in the settings counts, and without one its own list.
    let h = Rc::downgrade(&hub);
    let k = key.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |v| {
        let line = h.upgrade().and_then(|h| h.settings().programs.get(&k).map(|p| p.exempt));
        v.programs[0].exempt = line.unwrap_or(true);
    }));
    let is = |h: &Stage| h.loud().programs[0].exempt;
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    assert!(r.click("fortnite.exe/more"));
    let on = |r: &Robot| r.node("fortnite.exe/alone").unwrap().on;
    assert_eq!((on(&r), is(&hub)), (Some(true), true));
    // Another output for it takes nothing away from that.
    assert!(r.click("fortnite.exe/output") && r.click("fortnite.exe/output/2"));
    assert_eq!((on(&r), is(&hub)), (Some(true), true), "{:?}", hub.settings().programs);
    assert!(r.click("fortnite.exe/output") && r.click("fortnite.exe/output/0"));
    assert_eq!((on(&r), is(&hub), hub.settings().programs.len()), (Some(true), true, 0));
    // Off, and it stays off, also when something else about it changes and goes back.
    assert!(r.click("fortnite.exe/alone"));
    assert_eq!((on(&r), is(&hub)), (Some(false), false));
    r.slide("fortnite.exe/offset", 3.0);
    assert!(r.click("fortnite.exe/like-the-rest"));
    assert_eq!((on(&r), is(&hub), hub.settings().program(&key).offset), (Some(false), false, 0.0));
    assert_eq!(base::Settings::from_text(&hub.settings().to_text()).unwrap(), *hub.settings(), "also after a new start");
    assert!(r.click("fortnite.exe/alone"));
    assert_eq!((on(&r), is(&hub), hub.settings().programs.len()), (Some(true), true, 0));
}

/// Both parts are silent about a pair that is left alone. The page has to offer it all the same, or nobody gets it back.
#[test]
fn a_pair_that_is_left_alone_can_be_used_again() {
    let hub = Stage::new();
    let h = Rc::downgrade(&hub);
    let alone = move || h.upgrade().is_some_and(|h| h.settings().pair(PAIR).ignore);
    let a = alone.clone();
    *hub.pods.borrow_mut() = Some(Box::new(move |v| if a() { v.pairs.clear() }));
    *hub.sound.borrow_mut() = Some(Box::new(move |v| if alone() { v.headsets.clear() }));
    let k = address_key(PAIR);
    let mut b = Book::new(hub.clone(), Page::Headphones);
    let mut r = robot(&mut b);
    assert!(r.click(&format!("extra/{k}/ignore")) && hub.settings().pair(PAIR).ignore);
    r.wait(0.1);
    let line = r.node(&format!("pair/{k}/title")).expect("a line about it").name.clone();
    assert!(line.contains("AirPods Pro"), "{line}");
    assert!(r.node("nobody/add").is_none(), "there are headphones");
    assert!(r.click(&format!("pair/{k}/back")) && !hub.settings().pair(PAIR).ignore);
    r.wait(0.1);
    assert!(r.node(&format!("pair/{k}/connect")).is_some());
}

/// With both switches off the app only watches. Whatever can't hold then is pale and says why.
#[test]
fn what_needs_another_switch_is_pale_without_it() {
    const BOTH: [&str; 7] = ["night/on", "ceiling", "channels", "games", "voices/1", "jumps", "soft"];
    let pale = |even: bool, guard: bool| {
        let hub = Stage::new();
        hub.made.loudness.set(84.0);
        hub.change(&mut |s| (s.loud.even, s.loud.guard) = (even, guard));
        let mut b = Book::new(hub.clone(), Page::Loudness);
        let r = robot(&mut b);
        let off: BTreeSet<String> = r.mem.nodes.iter().filter(|n| n.off).map(|n| n.id.clone()).collect();
        (off, r.node("now/words").unwrap().name.clone(), hub.settings())
    };
    let has = |s: &BTreeSet<String>, id: &str| s.contains(id);
    let (off, words, _) = pale(true, true);
    assert!(off.is_empty() && words.contains("84"), "{words}: {off:?}");
    // Without the guard only what the guard does.
    let (off, words, _) = pale(true, false);
    assert!(has(&off, "soft") && off.len() == 1 && words.contains("84"), "{words}: {off:?}");
    // Without the limit it isn't called one, and can't be moved.
    let (off, words, _) = pale(false, true);
    assert!(["loudness", "gentle/on", "songs/0", "songs/1", "songs/2", "pings/0"].iter().all(|i| has(&off, i)) && !has(&off, "night/on") && !has(&off, "ceiling") && !words.contains("84"), "{words}: {off:?}");
    let (off, words, set) = pale(false, false);
    assert!(BOTH.iter().all(|i| has(&off, i)) && !words.contains("84"), "{words}: {off:?}");
    assert!(!has(&off, "even") && !has(&off, "guard/on"), "these two bring it back");
    assert!(set.loud.night == base::settings::Night::default() && set.loud.soft_start && set.loud.undo_jumps, "nothing is forgotten by that");
}

#[test]
fn the_panel_gives_the_same_reason_and_leads_to_the_same_place() {
    let hub = with_a_highest_level(82.0);
    wish(&hub, "fortnite.exe", 5.0);
    let mut p = crate::panel::Panel::new(hub.clone());
    let mut r = Robot::new(&mut p, 372.0, 700.0);
    r.wait(0.2);
    assert!(r.click("program/fortnite.exe") && r.node("offset").is_some());
    assert!(r.node("stop").is_none());
    wish(&hub, "fortnite.exe", 15.0);
    r.wait(0.1);
    assert!(r.node("stop").unwrap().name.contains("82") && r.node("offset").unwrap().value.contains("82"));
    assert!(r.click("stop"));
    assert_eq!(hub.sent().last().unwrap(), "App(Settings(Loudness))");
    // The window that opens now.
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = Robot::new(&mut b, 868.0, 640.0);
    r.wait(0.9);
    let n = r.node("ceiling/level").expect("the part under More is open");
    assert!(r.mem.focus.as_deref() == Some("ceiling/level") && n.seen.h > 0.9 * n.rect.h, "{:?} of {:?}", n.seen, n.rect);
    // A line of the settings that says nothing special is gone, also when it was the panel that made it.
    let mut p = crate::panel::Panel::new(hub.clone());
    let mut r = Robot::new(&mut p, 372.0, 700.0);
    r.wait(0.2);
    assert!(r.click("program/fortnite.exe"));
    for _ in 0..4 {
        r.slide("offset", 0.0);
    }
    assert_eq!(hub.settings().programs.len(), 0);
}

/// The levels never stand still. They are made of dots, so nobody needs a new page for every picture of the screen.
#[test]
fn the_levels_go_at_a_pace_of_their_own() {
    let hub = Stage::new();
    let low = Rc::new(Cell::new(false));
    let l = low.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |v| if l.get() { v.programs.iter_mut().for_each(|p| (p.live, p.live_raw) = (52.0, 52.0)) }));
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    r.still = false;
    r.wait(1.0);
    low.set(true);
    for _ in 0..6 {
        r.step(1.0 / 60.0, Input::None);
        assert!(r.again.is_some_and(|a| a >= super::programs::PACE - 0.001), "the next picture in {:?} s", r.again);
    }
    // Whatever the hand moves goes with the screen.
    let c = r.node("fortnite.exe/offset").unwrap().seen.center();
    r.mem.pointer = Some(c);
    r.step(1.0 / 60.0, Input::None);
    r.step(1.0 / 60.0, Input::Down);
    r.step(1.0 / 60.0, Input::None);
    assert_eq!(r.again, Some(0.0));
}

/// Another maker's headphones say nothing about ears and cases. What needs that is pale, and everything else isn't.
#[test]
fn what_only_airpods_can_do_is_pale_with_other_headphones() {
    let off = |f: &dyn Fn(&Stage)| {
        let hub = Stage::new();
        f(&hub);
        let mut b = Book::new(hub.clone(), Page::Headphones);
        let r = robot(&mut b);
        // The chime for a lost bud is a story of its own: it's pale while one is in an ear.
        r.mem.nodes.iter().filter(|n| n.off && !n.id.starts_with("extra/")).map(|n| n.id.clone()).collect::<BTreeSet<String>>()
    };
    let none = |h: &Stage| {
        *h.pods.borrow_mut() = Some(Box::new(|v| v.pairs.clear()));
        *h.sound.borrow_mut() = Some(Box::new(|v| v.headsets.clear()));
    };
    let other = |h: &Stage| {
        *h.pods.borrow_mut() = Some(Box::new(|v| v.pairs.clear()));
        *h.sound.borrow_mut() = Some(Box::new(|v| v.headsets = vec![base::sound::Headset { address: 9, name: "WH-1000XM5".into(), connected: true, ready: true, battery: Some(40), ..Default::default() }]));
    };
    assert!(off(&|_| {}).is_empty(), "AirPods can do all of it");
    assert!(off(&none).is_empty(), "without any, everything can be picked for the ones that come");
    let pale = off(&other);
    for id in ["pause/1", "resume", "resume/minutes/1", "card", "auto/connect/0", "on-play", "leave", "quieter", "mute-games", "to-speakers", "full", "uneven", "history", "nearest/1"] {
        assert!(pale.contains(id), "{id} can't have an effect: {pale:?}");
    }
    for id in ["keep-awake", "give-back/0", "on-disconnect", "on-connect", "new-pair", "old-players", "low/2", "connected-note", "volume-bar"] {
        assert!(!pale.contains(id), "{id} works with these, too");
    }
    // Nothing is paused, so nothing is lowered or muted instead.
    let plays_on = off(&|h: &Stage| h.change(&mut |s| s.pods.pause = base::settings::AutoPause::Never));
    assert_eq!(plays_on.into_iter().collect::<Vec<_>>(), ["mute-games", "quieter"]);
}

#[test]
fn there_is_nothing_to_be_gentle_with_at_a_low_limit() {
    for (limit, pale) in [(72.0, true), (75.0, true), (76.0, false), (85.0, false)] {
        let hub = Stage::new();
        hub.made.loudness.set(limit);
        let mut b = Book::new(hub.clone(), Page::Loudness);
        let r = robot(&mut b);
        assert_eq!(r.node("gentle/on").unwrap().off, pale, "at {limit} dB");
        let why = r.node("gentle/on/why").map(|n| n.name.clone());
        assert_eq!(why.is_some_and(|w| w.contains(&format!("{limit}"))), pale, "at {limit} dB");
    }
}

/// The switch says what the volume part thinks: a speaker with a radio is none, and a headset on a cable is one.
#[test]
fn headphones_are_what_windows_calls_so_until_somebody_says_otherwise() {
    let hub = Stage::new();
    *hub.sound.borrow_mut() = Some(Box::new(|v| {
        let one = |id: &str, address, headphones| base::sound::Endpoint { id: id.into(), name: id.into(), device: id.into(), address, headphones, ..Default::default() };
        v.outputs.extend([one("a speaker with a radio", Some(7), false), one("a headset with a cable", None, true)]);
    }));
    let mut b = Book::new(hub.clone(), Page::Sound);
    let mut r = robot(&mut b);
    let on = |r: &Robot| (0..4).map(|i| r.node(&format!("which/{i}")).unwrap().on.unwrap()).collect::<Vec<_>>();
    assert_eq!(on(&r), [true, false, false, true]);
    assert!(r.click("which/3"));
    r.wait(0.1);
    assert_eq!((on(&r), hub.settings().outputs["a headset with a cable"].headphones), (vec![true, false, false, false], Some(false)));
}

/// While a limit takes everything far down, a program gets 12 dB more at most. Then nobody promises more.
#[test]
fn as_loud_as_that_is_only_promised_when_it_can_be() {
    let hub = Stage::new();
    let caught = hub.made.loud().caught.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |v| {
        v.caught = caught.clone();
        let o = v.output.as_mut().unwrap();
        (o.ceiling, o.target) = (None, -40.0);
    }));
    let mut b = Book::new(hub.clone(), Page::Caught);
    let mut r = robot(&mut b);
    assert!(r.click("caught/0/always"));
    assert_eq!(hub.settings().programs[&ProgramKey("firefox.exe".into())].offset, 12.0);
    r.wait(0.1);
    assert!(r.mem.nodes.iter().any(|n| n.role == Role::Text && n.name.contains("12 dB")), "it says how much it is");
}

/// Before the first run is done, and with everything switched off, no limit is named that nobody holds.
#[test]
fn a_limit_that_nobody_holds_is_never_named() {
    let words = |f: &dyn Fn(&mut Settings), on: bool| {
        let hub = Stage::new();
        hub.change(&mut |s| f(s));
        *hub.loud.borrow_mut() = Some(Box::new(move |v| v.on = on));
        let mut p = crate::panel::Panel::new(hub.clone());
        let r = Robot::new(&mut p, 372.0, 700.0);
        let panel = r.node("sentence").unwrap().name.clone();
        let mut b = Book::new(hub, Page::Loudness);
        let r = robot(&mut b);
        (panel, r.node("now/words").unwrap().name.clone(), r.node("loudness").unwrap().off)
    };
    let usual = words(&|_| {}, true);
    assert!(usual.0.contains("72") && usual.1.contains("72") && !usual.2);
    let (fresh, off, both) = (words(&|s| s.set_up = false, false), words(&|s| s.loud.even = false, true), words(&|s| (s.loud.even, s.loud.guard) = (false, false), false));
    for w in [&fresh, &off, &both] {
        assert!(!w.0.contains("72") && !w.1.contains("72") && w.2, "{w:?}");
    }
    assert!(both.0 != off.0, "without the guard, too, it's more serious: {both:?}");
}

/// Louder or quieter than the rest means nothing without a limit for the rest. Every place that offers it says so, and none of them
/// changes anything quietly.
#[test]
fn without_the_limit_no_wish_for_a_program_pretends_to_work() {
    let hub = Stage::new();
    // The blast guard is still there, so somebody holds something.
    hub.change(&mut |s| s.loud.even = false);
    let caught = hub.made.loud().caught.clone();
    *hub.loud.borrow_mut() = Some(Box::new(move |v| (v.on, v.caught) = (true, caught.clone())));
    wish(&hub, "fortnite.exe", 6.0);
    let before = hub.settings();
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    assert!(r.node("fortnite.exe/offset").unwrap().off);
    r.slide("fortnite.exe/offset", 1.0);
    assert!(r.click("fortnite.exe/more"));
    let texts = |r: &Robot| {
        let (from, to) = (r.node("fortnite.exe/offset").unwrap().rect.bottom(), r.node("fortnite.exe/alone").unwrap().rect.y);
        r.mem.nodes.iter().filter(|n| n.role == Role::Text && n.rect.y >= from && n.rect.y < to).map(|n| n.name.clone()).collect::<Vec<_>>()
    };
    let said = texts(&r);
    assert!(said.len() == 2 && said[1].contains('6'), "the reason, and what was wished for: {said:?}");
    let mut p = crate::panel::Panel::new(hub.clone());
    let mut r = Robot::new(&mut p, 372.0, 700.0);
    r.wait(0.2);
    assert!(r.click("program/fortnite.exe") && r.node("offset").unwrap().off);
    r.slide("offset", 1.0);
    let mut b = Book::new(hub.clone(), Page::Caught);
    let mut r = robot(&mut b);
    assert!(r.node("caught/0/fine").unwrap().off && r.node("caught/0/always").unwrap().off);
    r.click("caught/0/fine");
    r.click("caught/0/always");
    assert_eq!(hub.settings(), before);
    // The way back is one click away.
    let mut b = Book::new(hub.clone(), Page::Programs);
    let mut r = robot(&mut b);
    assert!(r.click("off/change"));
    r.wait(0.3);
    assert_eq!(r.mem.focus.as_deref(), Some("even"));
    assert!(r.click("even"));
    let mut b = Book::new(hub.clone(), Page::Programs);
    let r = robot(&mut b);
    assert!(r.node("off/change").is_none() && !r.node("fortnite.exe/offset").unwrap().off);
}

/// The link in the panel while the window is open on another page, on a PC that is so busy that the page turns late.
#[test]
fn a_window_that_is_open_already_still_finds_the_setting() {
    let hub = with_a_highest_level(82.0);
    let mut b = Book::new(hub, Page::Programs);
    let mut r = Robot::new(&mut b, 868.0, 640.0);
    r.wait(0.2);
    aim("ceiling/level");
    r.wait(1.5);
    assert_ne!(r.mem.focus.as_deref(), Some("ceiling/level"));
    TURN.set(Some(Page::Loudness));
    r.wait(0.9);
    let n = r.node("ceiling/level").expect("the part under More is open");
    assert!(r.mem.focus.as_deref() == Some("ceiling/level") && n.seen.h > 0.9 * n.rect.h, "{:?} of {:?}", n.seen, n.rect);
}

/// A file can say "today", as long as nobody has picked anything. Then the page shows just that, and every way is one click or one key away.
#[test]
fn a_song_is_held_in_one_of_three_ways_or_in_none_of_them() {
    let on = |r: &Robot| [0, 1, 2].map(|i| r.node(&format!("songs/{i}")).unwrap().on.unwrap());
    let hub = Stage::new();
    hub.change(&mut |s| s.loud.songs = Songs::Today);
    let mut b = Book::new(hub.clone(), Page::Loudness);
    let mut r = robot(&mut b);
    // Between the choice and the night: what the picked one does, and nothing when none is.
    let below = |r: &Robot| between(r, r.node("songs/2").unwrap().rect.bottom(), r.node("night/on").unwrap().rect.y - 14.0);
    assert!(on(&r) == [false; 3] && below(&r).is_empty() && !r.node("songs/0").unwrap().off, "{:?} {}", on(&r), below(&r));
    let mut said = vec![];
    for (i, way) in [Songs::Even, Songs::Between, Songs::Steady].into_iter().enumerate() {
        assert!(r.click(&format!("songs/{i}")));
        assert_eq!((on(&r), hub.settings().loud.songs), ([0, 1, 2].map(|x| x == i), way));
        said.push(below(&r));
    }
    assert!(said.iter().all(|s| !s.is_empty()) && said.iter().collect::<BTreeSet<_>>().len() == 3, "each has words of its own: {said:?}");
    // That a song is known the next time is only said when it is, and only of the way that uses it.
    hub.change(&mut |s| s.loud.known = true);
    r.wait(0.1);
    assert_ne!(below(&r), said[2]);
    // With the keyboard, from none of them and from one to the other.
    hub.change(&mut |s| s.loud.songs = Songs::Today);
    r.step(0.02, Input::Focus("songs/0".into()));
    for way in [Songs::Even, Songs::Between, Songs::Steady, Songs::Even] {
        r.key(Key::Right);
        assert_eq!(hub.settings().loud.songs, way);
    }
}
