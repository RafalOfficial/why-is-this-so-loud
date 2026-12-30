//! The test door: a named pipe with one JSON line in and one out. It sees everything and can do what a person can do, without a screen,
//! without a mouse and without Bluetooth. Only in builds with the feature `lab`, and only with `--lab-door NAME`.
use crate::{
    brain::{From, In},
    core::Core,
    menu, os, pipe,
    power::News,
    standin,
    tray::Did,
    ui,
    world::World,
};
use base::{Cmd, Settings, hub::*, loud::*, media::*, pods::*, sound::*};
use kit::ui::Input;
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Duration};

pub fn open(name: &str, core: Arc<Core>) -> std::io::Result<pipe::Server> {
    // On an invisible desktop Windows always says that something fills the screen, and then nothing would ever appear by itself.
    moment("free")?;
    pipe::serve(&format!(r"\\.\pipe\{name}"), Duration::from_secs(600), move |l| {
        let said = serde_json::from_str::<Value>(l).map_err(|e| e.to_string()).and_then(|v| answer(&core, &v));
        match said {
            Ok(mut v) => {
                if let Some(o) = v.as_object_mut() {
                    o.insert("ok".into(), true.into());
                }
                v.to_string()
            }
            Err(e) => json!({"ok": false, "error": e}).to_string(),
        }
    })
}

/// What seems to be on the screen: `free`, `calm` (do not disturb) or `full` (a game or a film).
fn moment(what: &str) -> std::io::Result<()> {
    use face::cards::quiet::{Seen, pretend};
    let free = Seen { state: windows::Win32::UI::Shell::QUNS_ACCEPTS_NOTIFICATIONS, ..Default::default() };
    pretend(Some(match what {
        "free" => free,
        "calm" => Seen { disturb_not: true, ..free },
        "full" => Seen { covered: true, ..free },
        _ => return Err(std::io::Error::other("free, calm or full")),
    }));
    Ok(())
}

const MOST: Duration = Duration::from_secs(10);
fn on_window<T: Send + 'static>(f: impl FnOnce(&ui::Ui) -> T + Send + 'static) -> Result<T, String> {
    ui::get(MOST, f).ok_or_else(|| "the window thread doesn't answer".into())
}

fn answer(core: &Arc<Core>, v: &Value) -> Result<Value, String> {
    let text = |k: &str| v[k].as_str().map(String::from);
    let need = |k: &str| text(k).ok_or(format!("\"{k}\" is missing"));
    match v["do"].as_str().unwrap_or_default() {
        "windows" => Ok(json!({"windows": on_window(|u| u.face.open())?})),
        "tree" => {
            let w = need("window")?;
            let t = on_window(move |u| u.face.tree(&w))?.ok_or("no such window")?;
            Ok(json!({"tree": serde_json::from_str::<Value>(&t).unwrap_or(Value::String(t))}))
        }
        "click" => {
            let (w, id) = (need("window")?, need("id")?);
            on_window(move |u| u.face.click(&w, &id))?.then(|| json!({})).ok_or("nothing to click there".into())
        }
        // A hand that holds the mouse, in the units of the tree. Windows' own mouse is somewhere else, and on an invisible desktop it would
        // say "gone" after every movement.
        "mouse" => {
            let (w, does) = (need("window")?, need("does")?);
            let number = |k: &str| v[k].as_f64().map(|n| n as f32).ok_or(format!("\"{k}\" is missing"));
            let does = match does.as_str() {
                "down" => Some(Input::Down),
                "move" => Some(Input::None),
                "up" => Some(Input::Up),
                "away" => None,
                other => return Err(format!("\"{other}\"? down, move, up or away")),
            };
            let at = if does.is_some() { Some((number("x")?, number("y")?)) } else { None };
            let there = on_window(move |_| {
                let Some(w) = kit::window::find(&w) else { return false };
                w.point(at);
                if let Some(i) = does {
                    w.input(i);
                }
                true
            })?;
            there.then(|| json!({})).ok_or("no such window".into())
        }
        "key" => {
            let (w, k) = (need("window")?, need("key")?);
            on_window(move |u| u.face.key(&w, &k))?.then(|| json!({})).ok_or("that window doesn't take it".into())
        }
        "shot" => {
            let (w, to) = (need("window")?, PathBuf::from(need("to")?));
            on_window(move |u| u.face.shot(&w, &to))?.then(|| json!({})).ok_or("no picture".into())
        }
        "views" => {
            core.look_at_yourself(true);
            Ok(views(&core.world(), &core.app()))
        }
        "moment" => moment(&need("is")?).map(|()| json!({})).map_err(|e| e.to_string()),
        // The file somebody would pick in the next file dialog.
        "file" => {
            *core.file.lock().unwrap_or_else(|e| e.into_inner()) = Some(need("path")?.into());
            Ok(json!({}))
        }
        "settings" => {
            if v["change"].is_object() {
                let mut now = serde_json::to_value(&*core.store.get()).map_err(|e| e.to_string())?;
                merge(&mut now, &v["change"]);
                let new = Settings::from_text(&now.to_string())?;
                core.store.change(&mut |s| *s = new.clone());
            }
            Ok(json!({"settings": &*core.store.get()}))
        }
        // A command as a person gives it, by the names in `command`.
        "cmd" => {
            let c = command(&need("cmd")?, v)?;
            core.ask(c, if v["from"] == "key" { From::Key } else { From::Window });
            Ok(json!({}))
        }
        // A shortcut, without pressing keys.
        "press" => {
            let k = need("key")?;
            on_window(move |u| u.pressed(&k))?;
            Ok(json!({}))
        }
        "show" => {
            let s = show(&need("show")?, v)?;
            if v["asked"] == true {
                core.think(In::Show(s));
            } else {
                on_window(move |u| u.show(s, false))?;
            }
            Ok(json!({}))
        }
        "advert" => {
            let hex: String = need("data")?.chars().filter(|c| !c.is_whitespace()).collect();
            let data = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
            core.pods.send(PodsCmd::Advert { sender: v["sender"].as_u64().unwrap_or(1), signal: v["signal"].as_i64().unwrap_or(-50) as i16, data });
            Ok(json!({}))
        }
        "sent" => {
            let mut s = core.sent.lock().unwrap_or_else(|e| e.into_inner());
            let all: Vec<_> = if v["clear"] == true { s.drain(..).collect() } else { s.iter().cloned().collect() };
            Ok(json!({"sent": all}))
        }
        // Moves the made-up parts, see `standin::poke`.
        "poke" => standin::poke(&need("what")?).map(|()| json!({})),
        // What Windows would tell us.
        "news" => {
            let n = match need("what")?.as_str() {
                "sleep" => News::Sleep,
                "wake" => News::Wake,
                "lock" => News::Lock,
                "unlock" => News::Unlock,
                "front" => News::Front,
                "end" => News::End,
                "looks" => News::Looks,
                "taskbar" => News::Taskbar,
                "close" => News::Close,
                // As if the week was over.
                "update" => {
                    crate::update::look(core, false);
                    return Ok(json!({}));
                }
                other => return Err(format!("{other}?")),
            };
            on_window(move |u| u.news(n))?;
            Ok(json!({}))
        }
        "icon" => {
            if let Some(d) = text("did") {
                let d = match d.as_str() {
                    "open" => Did::Open,
                    "mute" => Did::Mute,
                    "up" => Did::Wheel(1),
                    "down" => Did::Wheel(-1),
                    other => return Err(format!("{other}?")),
                };
                on_window(move |u| u.did(d))?;
            }
            let to = text("to").map(PathBuf::from);
            on_window(move |u| {
                let (l, size) = u.tray.now();
                let drawn = to.is_none_or(|p| {
                    const N: i32 = 64;
                    kit::image::write_png(&p, N, N, &face::Face::icon(N as u32, l.icon)).is_ok()
                });
                json!({"there": u.tray.there(), "fails": u.tray.fails(), "listening": u.tray.listening(), "size": size, "tip": l.tip, "looks": format!("{:?}", l.icon), "drawn": drawn})
            })
        }
        "menu" => {
            let m = menu::menu(&core.world(), &core.app());
            if let Some(t) = text("choose") {
                let e = menu::find(&m, &t).ok_or("no such entry")?;
                core.ask(e.does.clone().ok_or("that entry does nothing")?, From::Menu);
            }
            Ok(json!({"menu": entries(&m)}))
        }
        "log" => Ok(json!({"log": base::log::recent()})),
        "times" => {
            let (cpu, memory) = os::used();
            Ok(json!({"marks": core.marks().iter().map(|(n, t)| json!([n, t])).collect::<Vec<_>>(), "cpu_seconds": cpu, "memory_mb": memory, "pid": std::process::id(), "keeper": crate::keeper::PID.load(std::sync::atomic::Ordering::Relaxed), "parts": crate::parts::real()}))
        }
        // For the tests of the keeper.
        "crash" => {
            base::say!("door", "crashes on purpose");
            unsafe { std::ptr::null_mut::<u8>().write_volatile(1) };
            Ok(json!({}))
        }
        // A thread of ours runs wild.
        "burn" => {
            let end = std::time::Instant::now() + Duration::from_secs_f64(v["seconds"].as_f64().unwrap_or(5.0));
            let _ = std::thread::Builder::new().name("burner".into()).spawn(move || while std::time::Instant::now() < end {});
            Ok(json!({}))
        }
        // A part that never ends, or the window thread never comes back.
        "hang" if v["part"] == "sound" => {
            standin::HANGS.store(true, std::sync::atomic::Ordering::Relaxed);
            Ok(json!({}))
        }
        "hang" => {
            ui::post(|_| loop {
                std::thread::sleep(MOST)
            });
            Ok(json!({}))
        }
        "quit" => {
            ui::quit();
            Ok(json!({}))
        }
        other => Err(format!("\"{other}\"? I know moment, burn, hang, file, windows, tree, click, mouse, key, shot, views, settings, cmd, press, show, advert, sent, poke, news, icon, menu, log, times, crash and quit")),
    }
}

/// Puts the fields of `new` into `old`, deep inside too. `null` is a value here and not a removal.
fn merge(old: &mut Value, new: &Value) {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => b.iter().for_each(|(k, v)| merge(a.entry(k.clone()).or_insert(Value::Null), v)),
        (a, b) => *a = b.clone(),
    }
}

fn entries(m: &[menu::Entry]) -> Value {
    m.iter().map(|e| json!({"text": e.text, "on": e.on.is_some(), "grey": e.does.is_none() && e.inside.is_empty() && !e.text.is_empty(), "inside": entries(&e.inside)})).collect()
}

fn address(v: &Value) -> u64 {
    v["address"].as_u64().unwrap_or(base::demo::PAIR)
}

/// `loudness` 70, `hush` true, `connect`, `panel`, `settings` "Headphones" and so on. The value is in `"with"`.
fn command(name: &str, v: &Value) -> Result<Cmd, String> {
    let w = &v["with"];
    let (on, n, t) = (w.as_bool().unwrap_or(true), w.as_f64().unwrap_or(0.0), w.as_str().unwrap_or_default().to_string());
    let program = || ProgramKey(t.clone());
    let minutes = w.as_u64().map(|m| m as u32);
    Ok(match name {
        "loudness" => Cmd::Loud(LoudCmd::Loudness(n as f32)),
        "step" => Cmd::Loud(LoudCmd::Step(n as i32)),
        "mute" => Cmd::Loud(LoudCmd::MuteOutput(on)),
        "hush" => Cmd::Loud(LoudCmd::Hush(on)),
        "compare" => Cmd::Loud(LoudCmd::Compare(on)),
        "watch" => Cmd::Loud(LoudCmd::Watch(on)),
        "forget" => Cmd::Loud(LoudCmd::Forget(program())),
        "clear-caught" => Cmd::Loud(LoudCmd::ClearCaught),
        "connect" => Cmd::Sound(SoundCmd::Connect(address(v))),
        "disconnect" => Cmd::Sound(SoundCmd::Disconnect(address(v))),
        "toggle" => Cmd::App(AppCmd::ToggleHeadphones(address(v))),
        "fix" => Cmd::Sound(SoundCmd::Fix),
        "output" => Cmd::Sound(SoundCmd::Output(t)),
        "next-output" => Cmd::Sound(SoundCmd::NextOutput),
        "mute-mic" => Cmd::Sound(SoundCmd::MuteMic(on)),
        "bluetooth" => Cmd::Sound(SoundCmd::Bluetooth(on)),
        "pause" => Cmd::Media(MediaCmd::Pause("door")),
        "resume-players" => Cmd::Media(MediaCmd::Resume),
        "play-pause" => Cmd::Media(MediaCmd::PlayPause),
        "panel" => Cmd::App(AppCmd::Panel),
        "settings" => Cmd::App(AppCmd::Settings(page(&t)?)),
        "first-run" => Cmd::App(AppCmd::FirstRun),
        "rest" => Cmd::App(AppCmd::Rest(minutes)),
        "resume" => Cmd::App(AppCmd::Resume),
        "sleep-timer" => Cmd::App(AppCmd::SleepTimer(minutes)),
        "start-with-windows" => Cmd::App(AppCmd::StartWithWindows(on)),
        "look-for-update" => Cmd::App(AppCmd::LookForUpdate),
        "install-update" => Cmd::App(AppCmd::InstallUpdate),
        "skip-update" => Cmd::App(AppCmd::SkipUpdate),
        "save-report" => Cmd::App(AppCmd::SaveReport),
        "save-settings" => Cmd::App(AppCmd::SaveSettings),
        "load-settings" => Cmd::App(AppCmd::LoadSettings),
        "reset-settings" => Cmd::App(AppCmd::ResetSettings),
        "hold-keys" => Cmd::App(AppCmd::HoldKeys(on)),
        "set-key" => {
            let f = crate::keys::FIELDS.iter().find(|f| Some(**f) == v["field"].as_str()).ok_or("\"field\" is missing or wrong")?;
            Cmd::App(AppCmd::SetKey(f, w.as_str().map(String::from)))
        }
        "pick-picture" => Cmd::App(AppCmd::PickPicture(address(v))),
        "folder" => Cmd::App(AppCmd::Folder),
        "quit" => Cmd::App(AppCmd::Quit),
        other => return Err(format!("no command \"{other}\"")),
    })
}
fn page(t: &str) -> Result<Page, String> {
    Ok(match t {
        "" | "Loudness" => Page::Loudness,
        "Programs" => Page::Programs,
        "Caught" => Page::Caught,
        "Headphones" => Page::Headphones,
        "Sound" => Page::Sound,
        "Shortcuts" => Page::Shortcuts,
        "Look" => Page::Look,
        "Checks" => Page::Checks,
        "About" => Page::About,
        other => return Err(format!("no page \"{other}\"")),
    })
}
fn show(name: &str, v: &Value) -> Result<Show, String> {
    let a = address(v);
    let t = v["with"].as_str().unwrap_or("Something").to_string();
    let on = v["with"].as_bool().unwrap_or(true);
    Ok(match name {
        "case" => Show::Case(a),
        "ask-connect" => Show::AskConnect(a),
        "connected" => Show::Connected(a),
        "disconnected" => Show::Disconnected(a),
        "moved" => Show::Moved(a),
        "connect-failed" => Show::ConnectFailed(a, t),
        "battery-low" => Show::BatteryLow { address: a, parts: vec![(Part::Left, 10)] },
        "battery-full" => Show::BatteryFull(a),
        "uneven" => Show::Uneven { address: a, part: Part::Right },
        "call-quality" => Show::CallQuality { program: t, offer_mic: on.then(|| "Desk Microphone".into()) },
        "dropped" => Show::Dropped(Drop { at: std::time::SystemTime::now(), address: base::demo::PAIR, headset: "AirPods Pro".into(), why: Why::WeakSignal(-90), ms: Some(900) }),
        "fixed" => Show::Fixed { ok: on, text: crate::texts::fixed(on, 1, crate::texts::Broken::Buds) },
        "sound-system-gone" => Show::SoundSystemGone,
        "output-changed" => Show::OutputChanged { name: t },
        "volume" => Show::Volume { loudness: 70.0, part: 0.6, muted: false, ceiling: false, asked: v["asked"] == true },
        "mic-muted" => Show::MicMuted(on),
        "new-pair" => Show::NewPair(t),
        "update" => Show::Update(t),
        "several" => Show::Several,
        "say" => Show::Say(t),
        other => return Err(format!("no show \"{other}\"")),
    })
}

/// A command as short text, without the whole settings in it.
pub fn short(c: &Cmd) -> String {
    match c {
        Cmd::Loud(LoudCmd::Settings(_)) => "loud Settings".into(),
        Cmd::Sound(SoundCmd::Settings(_)) => "sound Settings".into(),
        Cmd::Pods(PodsCmd::Settings(_)) => "pods Settings".into(),
        Cmd::Media(MediaCmd::Settings(_)) => "media Settings".into(),
        Cmd::Pods(PodsCmd::Headsets(h)) => format!("pods Headsets({})", h.len()),
        Cmd::Loud(c) => format!("loud {c:?}"),
        Cmd::Sound(c) => format!("sound {c:?}"),
        Cmd::Pods(c) => format!("pods {c:?}"),
        Cmd::Media(c) => format!("media {c:?}"),
        Cmd::App(c) => format!("app {c:?}"),
    }
}

/// Everything the parts say, as JSON. Titles of songs stay out.
pub fn views(w: &World, a: &AppView) -> Value {
    let ago = |t: std::time::SystemTime| t.elapsed().map(|d| d.as_secs()).unwrap_or(0);
    let b = |b: &Option<Battery>| b.as_ref().map(|b| json!({"percent": b.percent, "charging": b.charging, "ago": ago(b.at), "exact": b.exact}));
    let end = |e: &Endpoint| json!({"id": e.id, "name": e.name, "device": e.device, "address": e.address, "default": e.default, "default_calls": e.default_calls});
    json!({
        "loud": {
            "on": w.loud.on, "hush": w.loud.hush, "compare": w.loud.compare, "resting": w.loud.resting,
            "output": w.loud.output.as_ref().map(|o| json!({"id": o.id, "name": o.name, "headphones": o.headphones, "volume": o.volume, "muted": o.muted, "loudness": o.loudness, "quietest": o.quietest, "loudest": o.loudest, "ceiling": o.ceiling, "limit": o.limit})),
            "programs": w.loud.programs.iter().map(|p| json!({"key": p.key.0, "name": p.name, "playing": p.playing, "would_be": p.would_be, "is": p.is, "turned": p.turned, "offset": p.offset, "exempt": p.exempt, "game": p.game, "muted": p.muted, "elsewhere": p.elsewhere})).collect::<Vec<_>>(),
            "caught": w.loud.caught.iter().map(|c| json!({"name": c.name, "kind": format!("{:?}", c.kind), "would_be": c.would_be, "kept_at": c.kept_at, "ago": ago(c.at)})).collect::<Vec<_>>(),
            "week": w.loud.week, "notices": w.loud.notices.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>(),
        },
        "pods": {
            "radio": format!("{:?}", w.pods.radio), "nearby": w.pods.nearby, "restarts": w.pods.restarts, "last_advert_ago": w.pods.last_advert.map(ago),
            "pairs": w.pods.pairs.iter().map(|p| json!({"address": p.address, "name": p.name, "model": p.model, "left": b(&p.left), "right": b(&p.right), "case": b(&p.case), "whole": b(&p.whole), "ears": [p.ears.left, p.ears.right], "in_case": p.in_case, "lid_open": p.lid_open, "doing": format!("{:?}", p.doing), "sure": format!("{:?}", p.sure), "signal": p.signal, "minutes_left": p.minutes_left, "heard_ago": p.heard.map(ago)})).collect::<Vec<_>>(),
        },
        "sound": {
            "outputs": w.sound.outputs.iter().map(end).collect::<Vec<_>>(), "mics": w.sound.mics.iter().map(end).collect::<Vec<_>>(),
            "headsets": w.sound.headsets.iter().map(|h| json!({"address": h.address, "name": h.name, "vendor": h.vendor, "product": h.product, "connected": h.connected, "ready": h.ready, "battery": h.battery, "call_mode": h.call_mode})).collect::<Vec<_>>(),
            "busy": w.sound.busy.as_ref().map(|b| format!("{b:?}")), "in_call_quality": w.sound.in_call_quality.as_ref().map(|c| &c.2), "mic_muted": w.sound.mic_muted, "bluetooth_on": w.sound.bluetooth_on, "dead": w.sound.dead,
            "drops": w.sound.drops.iter().map(|d| json!({"why": format!("{:?}", d.why), "ms": d.ms, "ago": ago(d.at)})).collect::<Vec<_>>(),
        },
        "media": {
            "players": w.media.players.iter().map(|p| json!({"app": p.app, "name": p.name, "playing": p.playing, "can_skip": p.can_skip})).collect::<Vec<_>>(),
            "clip": w.media.clip.map(|c| format!("{c:?}")), "awake": w.media.awake, "phone": w.media.phone.is_some(), "phones": w.media.phones.len(), "iphone": w.media.iphone.as_ref().map(|p| p.playing),
        },
        "app": {
            "version": a.version, "update": format!("{:?}", a.update), "starts_with_windows": a.starts_with_windows, "key_problems": a.key_problems, "settings_problem": a.settings_problem,
            "rest_until": a.rest_until.map(crate::state::seconds), "sleep_at": a.sleep_at.map(crate::state::seconds), "cpu": a.cpu, "memory": a.memory,
            "checks": a.checks.iter().map(|c| json!({"what": c.what, "health": format!("{:?}", c.health), "text": c.text, "fix": c.fix.as_ref().map(|f| &f.0)})).collect::<Vec<_>>(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_change_deep_inside_leaves_the_rest_alone() {
        let mut v = json!({"a": {"b": 1, "c": 2}, "d": [1]});
        merge(&mut v, &json!({"a": {"b": null, "e": {"f": 1}}, "d": [2, 3]}));
        assert_eq!(v, json!({"a": {"b": null, "c": 2, "e": {"f": 1}}, "d": [2, 3]}));
    }
}
