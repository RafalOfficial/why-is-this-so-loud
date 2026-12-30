//! Control from scripts and a Stream Deck (7.5). A second start hands its words to the copy that is running, prints the answer and ends.
use crate::{
    act::{self, Do},
    brain::{From, In},
    core::Core,
    os, pipe, state, texts,
    world::World,
};
use base::{
    Cmd,
    hub::{AppCmd, AppView, Page, Show},
    loud::LoudCmd,
    pods::{Battery, Doing, Sure},
    sound::SoundCmd,
};
use serde_json::{Value, json};
use std::{
    io::{ErrorKind, Write},
    sync::Arc,
    time::{Duration, Instant},
};

pub const HELP: &str = "\
why-is-this-so-loud.exe [what to do]

  --loudness 70        about 70 dB for everything
  --louder [steps]     --quieter [steps]
  --mute [on|off]      the output
  --hush [on|off]      all programs down, and back
  --connect [name]     --disconnect [name]
  --fix-sound          when the headphones are connected but silent
  --output name        --next-output
  --mute-mic [on|off]
  --rest [minutes]     stop everything for a while      --wake
  --sleep minutes|off  fade out and pause
  --card               show the battery
  --panel              --settings
  --status             everything as JSON
  --quit               --version              --help

Without anything it starts the app, or opens the panel when it's running already.
The code at the end is 0 when it worked, 1 when the app isn't running, 2 when it didn't understand.
";
/// Setup and removal: end in a friendly way, and the caller waits for it.
pub const CLOSE: &str = "--close";

pub fn name() -> String {
    format!(r"\\.\pipe\WhyIsThisSoLoud-{:016x}{}", os::hash(&os::person().unwrap_or_default()), os::copy_name())
}

/// What the words mean right now, and what is printed.
#[derive(Debug, Default)]
pub struct Plan {
    pub does: Vec<Do>,
    pub text: String,
}

fn on_off(v: Option<&str>, now: bool) -> Result<bool, String> {
    match v.map(str::to_lowercase).as_deref() {
        None | Some("toggle") => Ok(!now),
        Some("on" | "yes" | "1" | "true") => Ok(true),
        Some("off" | "no" | "0" | "false") => Ok(false),
        Some(x) => Err(format!("on or off, and not \"{x}\"")),
    }
}
fn number(v: Option<&str>, lo: f32, hi: f32) -> Result<f32, String> {
    let v = v.ok_or("a number is missing")?;
    let n: f32 = v.replace(',', ".").parse().map_err(|_| format!("\"{v}\" isn't a number"))?;
    if (lo..=hi).contains(&n) { Ok(n) } else { Err(format!("{v} is outside of {lo} to {hi}")) }
}

pub fn understand(args: &[String], w: &World, a: &AppView, last: Option<u64>) -> Result<Plan, String> {
    let mut p = Plan::default();
    let mut args = args.iter().map(String::as_str).peekable();
    let cmd = |c| Do::Cmd(c);
    if args.peek().is_none() {
        p.does.push(cmd(Cmd::App(AppCmd::Panel)));
    }
    while let Some(word) = args.next() {
        let v = args.next_if(|x| !x.starts_with("--"));
        let which = || match v {
            None => w.pick(last).ok_or_else(texts::no_headphones),
            Some(n) => w.sound.headsets.iter().map(|h| h.address).find(|x| w.name(*x).to_lowercase().contains(&n.to_lowercase())).ok_or(format!("no headphones called \"{n}\"")),
        };
        match word {
            "--loudness" => p.does.push(cmd(Cmd::Loud(LoudCmd::Loudness(number(v, 0.0, 120.0)?)))),
            "--louder" | "--quieter" => {
                let n = if v.is_some() { number(v, 1.0, 50.0)? as i32 } else { 1 };
                p.does.push(cmd(Cmd::Loud(LoudCmd::Step(if word == "--louder" { n } else { -n }))));
            }
            "--mute" => p.does.push(cmd(Cmd::Loud(LoudCmd::MuteOutput(on_off(v, w.loud.output.as_ref().is_some_and(|o| o.muted))?)))),
            "--hush" => p.does.push(cmd(Cmd::Loud(LoudCmd::Hush(on_off(v, w.loud.hush)?)))),
            "--connect" => p.does.push(cmd(Cmd::Sound(SoundCmd::Connect(which()?)))),
            "--disconnect" => p.does.push(cmd(Cmd::Sound(SoundCmd::Disconnect(which()?)))),
            "--fix-sound" => p.does.extend(act::shortcut("fix_sound", w, last)),
            "--next-output" => p.does.extend(act::shortcut("next_output", w, last)),
            "--output" => {
                let n = v.ok_or("which output?")?.to_lowercase();
                let o = w.sound.outputs.iter().find(|o| o.name.to_lowercase().contains(&n)).ok_or(format!("no output called \"{}\"", v.unwrap_or_default()))?;
                p.does.push(cmd(Cmd::Sound(SoundCmd::Output(o.id.clone()))));
            }
            "--mute-mic" => {
                let on = on_off(v, w.sound.mic_muted)?;
                p.does.extend([cmd(Cmd::Sound(SoundCmd::MuteMic(on))), Do::Show(Show::MicMuted(on))]);
            }
            "--rest" => p.does.push(cmd(Cmd::App(AppCmd::Rest(if v.is_some() { Some(number(v, 1.0, 1440.0)? as u32) } else { None })))),
            "--wake" => p.does.push(cmd(Cmd::App(AppCmd::Resume))),
            "--sleep" => p.does.push(cmd(Cmd::App(AppCmd::SleepTimer(if v.is_some_and(|v| v.eq_ignore_ascii_case("off")) { None } else { Some(number(v, 1.0, 600.0)? as u32) })))),
            "--card" => p.does.extend(act::shortcut("card", w, last)),
            "--panel" => p.does.push(cmd(Cmd::App(AppCmd::Panel))),
            "--settings" => p.does.push(cmd(Cmd::App(AppCmd::Settings(Page::Loudness)))),
            "--status" => p.text = status(w, a).to_string(),
            "--quit" | CLOSE => p.does.push(cmd(Cmd::App(AppCmd::Quit))),
            // Windows starts us although we run already.
            crate::autostart::QUIET | crate::keeper::AGAIN | crate::UPDATED | crate::watchdog::CALM => {}
            other => return Err(format!("I don't know \"{other}\". Try --help.")),
        }
    }
    Ok(p)
}

/// Short and stable names, because scripts depend on them.
pub fn status(w: &World, a: &AppView) -> Value {
    let b = |b: Option<Battery>| b.map(|b| b.percent);
    let round = |x: f32| (x * 10.0).round() / 10.0;
    let heads: Vec<_> = w.sound.headsets.iter().map(|h| {
        let p = w.pair(h.address).filter(|p| p.sure > Sure::Several);
        json!({
            "name": w.name(h.address), "connected": h.connected, "battery": w.battery(h.address).map(|b| b.0),
            "left": p.and_then(|p| b(p.left)), "right": p.and_then(|p| b(p.right)), "case": p.and_then(|p| b(p.case)),
            "charging": w.battery(h.address).is_some_and(|b| b.1),
            "busy_elsewhere": !h.connected && p.is_some_and(|p| matches!(p.doing, Doing::Playing | Doing::Call)),
        })
    }).collect();
    json!({
        "version": a.version,
        "loudness": w.loud.output.as_ref().map(|o| round(o.loudness)), "limit": w.loud.output.as_ref().and_then(|o| o.limit).map(round), "volume": w.loud.output.as_ref().map(|o| (o.volume * 100.0).round()), "muted": w.loud.output.as_ref().is_some_and(|o| o.muted),
        "output": w.output().map(|o| &o.name), "hush": w.loud.hush, "resting": a.rest_until.is_some(), "sleep_at": a.sleep_at.map(state::seconds), "microphone_muted": w.sound.mic_muted,
        "headphones": heads,
        "programs": w.loud.programs.iter().map(|p| json!({"name": p.name, "playing": p.playing, "loudness": p.is.map(round), "turned_down": round(-p.turned), "muted": p.muted})).collect::<Vec<_>>(),
    })
}

/// It's just ending. Wait for it, and start for real.
pub const LEAVING: i32 = 3;
/// Its windows don't move any more. Whoever double-clicks us wants one that works.
pub const HANGS: i32 = 4;

/// In the copy that runs: listens for others.
pub fn listen(core: Arc<Core>) -> std::io::Result<pipe::Server> {
    pipe::serve(&name(), Duration::from_secs(3), move |l| {
        let args: Vec<String> = serde_json::from_str(l).unwrap_or_default();
        if core.leaving.load(std::sync::atomic::Ordering::Acquire) {
            return json!({"code": LEAVING}).to_string();
        }
        // Only where it matters: somebody wants to see something, or setup wants us to end.
        if (args.is_empty() || args.iter().any(|a| a == CLOSE)) && crate::ui::get(Duration::from_secs(3), |_| ()).is_none() {
            return json!({"code": HANGS}).to_string();
        }
        let plan = understand(&args, &core.world(), &core.app(), core.state().pair);
        match plan {
            Ok(p) => {
                for d in p.does {
                    match d {
                        Do::Cmd(c) => core.ask(c, From::Line),
                        Do::Show(s) => core.think(In::Show(s)),
                    }
                }
                json!({"code": 0, "text": p.text})
            }
            Err(e) => json!({"code": 2, "text": e}),
        }
        .to_string()
    })
}

/// In the second copy: hands the words over. The last number is the process that has them now. `None` = nobody is there.
pub fn hand_over(args: &[String], most: Duration) -> Option<(i32, String, u32)> {
    let until = Instant::now() + most;
    loop {
        match pipe::ask(&name(), &json!(args).to_string(), Duration::from_secs(5)) {
            Ok((a, pid)) => {
                let v: Value = serde_json::from_str(&a).unwrap_or_default();
                return Some((v["code"].as_i64().unwrap_or(1) as i32, v["text"].as_str().unwrap_or_default().into(), pid));
            }
            // It's just starting or just ending.
            Err(e) if e.kind() == ErrorKind::NotFound && Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
}

/// Prints for whoever started us: into a file or pipe, or into the console that a program like ours doesn't have by itself.
pub fn print(text: &str) {
    use windows::Win32::System::Console::*;
    if text.is_empty() {
        return;
    }
    let text = format!("{}\n", text.trim_end());
    unsafe {
        let there = GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| !h.is_invalid() && !h.0.is_null());
        if there && std::io::stdout().write_all(text.as_bytes()).is_ok() {
            let _ = std::io::stdout().flush();
        } else if AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
            if let Ok(mut c) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
                let _ = c.write_all(format!("\n{text}").as_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::demo::PAIR;

    fn plan(line: &str) -> Result<Plan, String> {
        understand(&line.split_whitespace().map(String::from).collect::<Vec<_>>(), &World::made_up(true), &AppView::default(), None)
    }
    fn does(line: &str) -> String {
        format!("{:?}", plan(line).unwrap().does)
    }
    #[test]
    fn words_become_commands() {
        for (line, want) in [
            ("--loudness 70", "[Cmd(Loud(Loudness(70.0)))]"),
            ("--loudness 62,5", "[Cmd(Loud(Loudness(62.5)))]"),
            ("--louder", "[Cmd(Loud(Step(1)))]"),
            ("--quieter 3", "[Cmd(Loud(Step(-3)))]"),
            ("--hush", "[Cmd(Loud(Hush(true)))]"),
            ("--hush off", "[Cmd(Loud(Hush(false)))]"),
            ("--output realtek", "[Cmd(Sound(Output(\"demo-speakers\")))]"),
            ("--rest 10", "[Cmd(App(Rest(Some(10))))]"),
            ("--rest", "[Cmd(App(Rest(None)))]"),
            ("--sleep off", "[Cmd(App(SleepTimer(None)))]"),
            ("", "[Cmd(App(Panel))]"),
            ("--quiet", "[]"),
            ("--close", "[Cmd(App(Quit))]"),
        ] {
            assert_eq!(does(line), want, "{line}");
        }
        assert_eq!(does("--connect"), format!("[Cmd(Sound(Connect({PAIR})))]"));
        assert_eq!(does("--disconnect airpods"), format!("[Cmd(Sound(Disconnect({PAIR})))]"));
        // Several in one line, in order.
        assert_eq!(does("--next-output --louder 2"), "[Cmd(Sound(NextOutput)), Cmd(Loud(Step(2)))]");
    }
    #[test]
    fn nonsense_does_nothing_at_all() {
        for line in ["--loudness", "--loudness loud", "--loudness 900", "--hush maybe", "--connect sony", "--explode", "--louder 2 --explode", "--output nowhere"] {
            assert!(plan(line).is_err(), "{line}");
        }
    }
    #[test]
    fn the_status_is_json() {
        let v: Value = serde_json::from_str(&plan("--status").unwrap().text).unwrap();
        assert_eq!((v["loudness"].as_f64(), v["headphones"][0]["left"].as_u64(), v["headphones"][0]["connected"].as_bool()), (Some(72.0), Some(80), Some(true)));
        assert_eq!(v["programs"].as_array().unwrap().len(), 4);
    }
}
