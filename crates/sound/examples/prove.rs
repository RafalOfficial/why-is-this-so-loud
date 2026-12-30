//! Three questions to this Windows that nobody could answer from reading. Each one changes the smallest thing there is and puts it back.
//!   cargo run -p sound --example prove -- look | default | switch [minutes to wait] | program | closed
use std::{sync::mpsc, time::{Duration, Instant}};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::*,
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::{Com::*, SystemInformation::GetTickCount},
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    },
    core::*,
};

const ROLES: [(ERole, &str); 3] = [(eConsole, "programs"), (eMultimedia, "music"), (eCommunications, "calls")];

fn en() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn id(d: &IMMDevice) -> Result<String> {
    unsafe { Ok(base::win::taken(d.GetId()?)) }
}
fn name(d: &IMMDevice) -> String {
    unsafe { d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default() }
}
fn all(flow: EDataFlow, state: DEVICE_STATE) -> Result<Vec<IMMDevice>> {
    unsafe {
        let c = en()?.EnumAudioEndpoints(flow, state)?;
        (0..c.GetCount()?).map(|i| c.Item(i)).collect()
    }
}
fn defaults() -> Vec<(EDataFlow, ERole, Option<String>)> {
    let e = en();
    [eRender, eCapture]
        .into_iter()
        .flat_map(|f| ROLES.map(|(r, _)| (f, r)))
        .map(|(f, r)| (f, r, e.as_ref().ok().and_then(|e| unsafe { e.GetDefaultAudioEndpoint(f, r).ok() }).and_then(|d| id(&d).ok())))
        .collect()
}
/// Programs that have a running stream on it: process number and file name.
fn active_on(d: &IMMDevice) -> Result<Vec<String>> {
    unsafe {
        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
        let e = m.GetSessionEnumerator()?;
        let mut v = vec![];
        for i in 0..e.GetCount()? {
            let s: IAudioSessionControl2 = e.GetSession(i)?.cast()?;
            if s.GetState()? == AudioSessionStateActive {
                let p = s.GetProcessId().unwrap_or(0);
                v.push(base::win::exe_of(p).and_then(|e| e.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or(format!("process {p}")));
            }
        }
        Ok(v)
    }
}

/// What Windows tells everybody when a default changes.
#[implement(IMMNotificationClient)]
struct Hear(mpsc::Sender<(Instant, i32, i32, String)>);
impl IMMNotificationClient_Impl for Hear_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDefaultDeviceChanged(&self, f: EDataFlow, r: ERole, id: &PCWSTR) -> Result<()> {
        let _ = self.0.send((Instant::now(), f.0, r.0, if id.is_null() { String::new() } else { unsafe { id.to_string().unwrap_or_default() } }));
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
}

/// Puts every default back, whatever happens in between.
struct Back(Vec<(EDataFlow, ERole, Option<String>)>);
impl Drop for Back {
    fn drop(&mut self) {
        for _ in 0..5 {
            let now = defaults();
            let wrong: Vec<_> = self.0.iter().zip(&now).filter(|(a, b)| a.2 != b.2).collect();
            if wrong.is_empty() {
                return;
            }
            for (a, _) in wrong {
                if let Some(i) = &a.2 {
                    println!("  putting role {} back: {:?}", a.1.0, sound::policy::set_default(i, a.1));
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        println!("!!! NOT everything is back: {:?}", defaults());
    }
}

/// The loudest moment of an output within some time, 0 to 1. Reads Windows' own meter, records nothing.
fn loudest(d: &IMMDevice, during: Duration) -> Result<f32> {
    let m: IAudioMeterInformation = unsafe { d.Activate(CLSCTX_ALL, None)? };
    let (t, mut top) = (Instant::now(), 0f32);
    while t.elapsed() < during {
        top = top.max(unsafe { m.GetPeakValue()? });
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(top)
}

fn look() -> Result<()> {
    for (f, fl) in [(eRender, "outputs"), (eCapture, "microphones")] {
        println!("{fl}:");
        let now = defaults();
        for d in all(f, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))? {
            let i = id(&d)?;
            let roles: Vec<&str> = now.iter().filter(|x| x.0 == f && x.2.as_ref() == Some(&i)).filter_map(|x| ROLES.iter().find(|r| r.0 == x.1).map(|r| r.1)).collect();
            let state = unsafe { d.GetState()? };
            println!(
                "  {} | {} | default for {roles:?} | playing or recording: {:?}",
                name(&d),
                if state == DEVICE_STATE_ACTIVE { "ready" } else { "not connected" },
                if state == DEVICE_STATE_ACTIVE { active_on(&d).unwrap_or_default() } else { vec![] }
            );
            if f == eRender && state == DEVICE_STATE_ACTIVE && !active_on(&d).unwrap_or_default().is_empty() {
                println!("    loudest moment in 3 s: {:?}", loudest(&d, Duration::from_secs(3)));
            }
        }
    }
    Ok(())
}

/// Ourselves a second time, as the program that gets its own output. It says on every line what it sees and never opens a real output.
fn child() -> Result<()> {
    let e = en()?;
    let (tx, rx) = mpsc::channel();
    let hear: IMMNotificationClient = Hear(tx).into();
    unsafe { e.RegisterEndpointNotificationCallback(&hear)? };
    let mine = || unsafe { e.GetDefaultAudioEndpoint(eRender, eConsole) };
    let mut line = String::new();
    println!("start {}", name(&mine()?));
    let mut playing = None;
    while std::io::stdin().read_line(&mut line).unwrap_or(0) > 0 {
        std::thread::sleep(Duration::from_millis(300));
        let told = rx.try_iter().filter(|x| x.1 == eRender.0).count();
        let d = mine()?;
        println!("{} {} told {told} times", line.trim(), name(&d));
        if line.trim() == "play" && name(&d).contains("Steam Streaming Speakers") {
            unsafe {
                let a: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
                let f = a.GetMixFormat()?;
                a.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, f, None)?;
                let r: IAudioRenderClient = a.GetService()?;
                let n = a.GetBufferSize()?;
                r.GetBuffer(n)?;
                r.ReleaseBuffer(n, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
                a.Start()?;
                playing = Some((a, r));
            }
        }
        if line.trim() == "stop" {
            playing = None;
        }
        line.clear();
    }
    drop(playing);
    Ok(())
}

/// Does a program's own output work? With a second copy of ourselves, never with a real program.
fn program() -> Result<()> {
    use std::io::{BufRead, Write};
    let silent = all(eRender, DEVICE_STATE_ACTIVE)?.into_iter().find(|d| name(d).contains("Steam Streaming Speakers")).expect("no silent output");
    // Windows remembers it by exe, so the copy has its own name.
    let exe = std::env::current_exe().unwrap().with_file_name("prove-child.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let mut c = std::process::Command::new(&exe).arg("child").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let (mut to, mut from) = (c.stdin.take().unwrap(), std::io::BufReader::new(c.stdout.take().unwrap()).lines());
    let pid = c.id();
    println!("child: {}", from.next().unwrap().unwrap());
    let mut ask = |w: &str| {
        writeln!(to, "{w}").unwrap();
        from.next().unwrap().unwrap()
    };
    println!("child: {}", ask("before"));
    println!("before: own output {:?}", sound::policy::program_output(pid));
    let t = Instant::now();
    println!("set: {:?} after {:.1} ms", sound::policy::set_program_output(pid, Some(&id(&silent)?)), t.elapsed().as_secs_f64() * 1000.0);
    println!("own output is the silent one: {}", sound::policy::program_output(pid)?.is_some_and(|o| o.eq_ignore_ascii_case(&id(&silent).unwrap())));
    println!("child: {}", ask("after"));
    println!("child: {}", ask("play"));
    std::thread::sleep(Duration::from_millis(300));
    println!("playing on the silent output: {:?}", active_on(&silent));
    println!("child: {}", ask("stop"));
    println!("back: {:?}", sound::policy::set_program_output(pid, None));
    println!("own output afterwards: {:?}", sound::policy::program_output(pid));
    println!("child: {}", ask("back to normal"));

    // The same once more the way the app does it: by the name of the program, through the whole part.
    let dir = std::env::temp_dir().join("why-prove");
    std::fs::create_dir_all(&dir).unwrap();
    base::lab::set(base::lab::Lab { dir: Some(dir), real: vec!["sound".into()], ..Default::default() });
    let s = sound::Sound::start(Default::default(), std::sync::Arc::new(|_| {}));
    let (_, maker) = base::win::program_details(&exe);
    let key = base::loud::ProgramKey::new(&exe, &maker);
    s.send(base::sound::SoundCmd::ProgramOutput(key.clone(), Some(id(&silent)?)));
    std::thread::sleep(Duration::from_millis(1500));
    println!("through the app, {}: {}", key.file(), sound::policy::program_output(pid)?.is_some_and(|o| o.eq_ignore_ascii_case(&id(&silent).unwrap())));
    println!("child: {}", ask("again"));
    s.send(base::sound::SoundCmd::ProgramOutput(key, None));
    std::thread::sleep(Duration::from_millis(1500));
    println!("and back: {:?}", sound::policy::program_output(pid));
    s.stop();
    println!("child: {}", ask("end"));
    println!("Bluetooth: Windows would let us switch it: {:?}. Nothing was switched", sound::radio::may_switch());
    drop(to);
    let _ = c.wait();
    Ok(())
}

/// Starts the copy, looks at it, and closes it again.
fn visit(exe: &std::path::Path, look: impl FnOnce(u32, &mut dyn FnMut(&str) -> String)) {
    use std::io::{BufRead, Write};
    let mut c = std::process::Command::new(exe).arg("child").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let (mut to, mut from) = (c.stdin.take().unwrap(), std::io::BufReader::new(c.stdout.take().unwrap()).lines());
    println!("  child: {}", from.next().unwrap().unwrap());
    look(c.id(), &mut |w| {
        writeln!(to, "{w}").unwrap();
        from.next().unwrap().unwrap()
    });
    drop(to);
    let _ = c.wait();
}

/// How to take an output back from a program that is closed? Only with a copy of ourselves.
fn closed() -> Result<()> {
    let silent = id(&all(eRender, DEVICE_STATE_ACTIVE)?.into_iter().find(|d| name(d).contains("Steam Streaming Speakers")).expect("no silent output"))?;
    let me = std::env::current_exe().unwrap();
    let exe = me.with_file_name("prove-child.exe");
    std::fs::copy(&me, &exe).unwrap();
    let (_, maker) = base::win::program_details(&exe);
    let key = base::loud::ProgramKey::new(&exe, &maker);
    let own = |pid| sound::policy::program_output(pid).map(|o| o.map(|o| if o.eq_ignore_ascii_case(&silent) { "the silent one" } else { "another one" }));
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));

    println!("Windows alone");
    visit(&exe, |pid, _| println!("  own output {:?}, set: {:?}", own(pid), sound::policy::set_program_output(pid, Some(&silent))));
    visit(&exe, |pid, _| {
        println!("  closed and started again, own output {:?}", own(pid));
        println!("  taken back while it runs: {}, own output {:?}", sound::hands::take_back(&mut Default::default(), &key, std::slice::from_ref(&silent)), own(pid));
    });
    visit(&exe, |pid, _| println!("  own output {:?}", own(pid)));

    println!("the way the app does it");
    let dir = std::env::temp_dir().join("why-prove-closed");
    std::fs::create_dir_all(&dir).unwrap();
    base::lab::set(base::lab::Lab { dir: Some(dir.clone()), real: vec!["sound".into()], ..Default::default() });
    let mut quiet = base::Settings::default();
    (quiet.sound.follow, quiet.sound.hush_speakers, quiet.sound.my_mic) = (false, false, base::settings::MyMic::Leave);
    let s = sound::Sound::start(quiet.into(), std::sync::Arc::new(|_| {}));
    visit(&exe, |pid, _| {
        s.send(base::sound::SoundCmd::ProgramOutput(key.clone(), Some(silent.clone())));
        wait(1500);
        println!("  given: {:?}", own(pid));
    });
    s.send(base::sound::SoundCmd::ProgramOutput(key.clone(), None));
    wait(1000);
    visit(&exe, |pid, ask| {
        println!("  no longer wished while it was closed, and started again: {:?}", own(pid));
        println!("  child: {}", ask("play"));
        wait(1500);
        println!("  it plays, so it's taken back: {:?}", own(pid));
        println!("  child: {}", ask("stop"));
    });
    s.stop();
    visit(&exe, |pid, _| println!("  own output {:?}", own(pid)));

    println!("the way the uninstaller does it");
    visit(&exe, |pid, _| {
        let _ = sound::policy::set_program_output(pid, Some(&silent));
        let keeper = sound::keep::Keeper::load();
        let mut kept = keeper.kept();
        kept.given.insert(key.clone(), vec![silent.clone()]);
        keeper.keep(kept);
        println!("  given: {:?}, put back: {}, and then {}: {:?}", own(pid), sound::put_back(), sound::put_back(), own(pid));
    });
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn main() -> Result<()> {
    base::win::com();
    let what = std::env::args().nth(1).unwrap_or_default();
    match what.as_str() {
        "child" => return child(),
        "program" => return program(),
        "closed" => return closed(),
        _ => {}
    }
    look()?;
    if what != "default" && what != "switch" {
        return Ok(());
    }
    println!("Windows build {}", base::win::build());
    let before = defaults();
    let main_out = before[0].2.clone().expect("no default output");
    // The same name through the undocumented way and through the documented one: then the methods are in the order we think.
    let d = unsafe { en()?.GetDevice(&HSTRING::from(&main_out))? };
    let through = sound::policy::reads_through(&main_out, &PKEY_Device_FriendlyName);
    println!("name read through the undocumented interface: {:?}, documented: {:?}", through, name(&d));
    if through.as_deref().ok() != Some(name(&d).as_str()) {
        println!("not the same, so nothing is set");
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    let hear: IMMNotificationClient = Hear(tx).into();
    let e = en()?;
    unsafe { e.RegisterEndpointNotificationCallback(&hear)? };
    if what == "default" {
        let back = Back(before.clone());
        for (f, r, i) in &before {
            if let Some(i) = i {
                let t = Instant::now();
                let got = sound::policy::set_default(i, *r);
                println!("{} role {}: set to what it already is: {got:?} after {:.1} ms", if *f == eRender { "output" } else { "microphone" }, r.0, t.elapsed().as_secs_f64() * 1000.0);
            }
        }
        std::thread::sleep(Duration::from_millis(800));
        println!("Windows told about {} changes", rx.try_iter().count());
        drop(back);
        println!("all six as before: {}", before.iter().zip(&defaults()).all(|(a, b)| a.2 == b.2));
    } else {
        // Wait until nobody has used sound, a microphone, the keyboard or the mouse for ten minutes. A pause between two videos is
        // not enough. Gives up after the given number of minutes.
        const QUIET: Duration = Duration::from_secs(600);
        let hands_off = || unsafe {
            let mut l = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            GetLastInputInfo(&mut l).as_bool() && GetTickCount().wrapping_sub(l.dwTime) as u128 > QUIET.as_millis()
        };
        let minutes: u64 = std::env::args().nth(2).and_then(|m| m.parse().ok()).unwrap_or(0);
        let (began, mut free) = (Instant::now(), None::<Instant>);
        loop {
            let busy: Vec<String> = defaults()[..3].iter().filter_map(|x| x.2.as_ref()).filter_map(|i| unsafe { en().ok()?.GetDevice(&HSTRING::from(i)).ok() }).flat_map(|d| active_on(&d).unwrap_or(vec!["?".into()])).collect();
            let mics: Vec<String> = all(eCapture, DEVICE_STATE_ACTIVE)?.iter().flat_map(|d| active_on(d).unwrap_or(vec!["?".into()])).collect();
            if busy.is_empty() && mics.is_empty() {
                if free.get_or_insert_with(Instant::now).elapsed() > QUIET && hands_off() {
                    println!("nobody uses the PC, after {:.0} s of waiting", began.elapsed().as_secs_f64());
                    break;
                }
            } else {
                free = None;
            }
            if began.elapsed() > Duration::from_secs(minutes * 60) {
                println!("never really quiet, last: playing on the default output {busy:?}, using a microphone {mics:?}. So nothing is switched");
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        // The person may have picked something else while we waited, so what counts is now.
        let before = defaults();
        while rx.try_recv().is_ok() {}
        let silent = all(eRender, DEVICE_STATE_ACTIVE)?.into_iter().find(|d| name(d).contains("Steam Streaming Speakers")).expect("no silent output");
        let silent = id(&silent)?;
        assert!(before.iter().all(|x| x.2.as_ref() != Some(&silent)), "the silent output is the default already");
        let back = Back(before.clone());
        let t = Instant::now();
        for (r, _) in ROLES {
            let s = Instant::now();
            println!("to the silent output, role {}: {:?} after {:.1} ms", r.0, sound::policy::set_default(&silent, r), s.elapsed().as_secs_f64() * 1000.0);
        }
        let there = defaults();
        println!("took it for all three roles: {}", there[..3].iter().all(|x| x.2.as_ref() == Some(&silent)));
        drop(back);
        println!("away for {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
        let start = t;
        std::thread::sleep(Duration::from_millis(800));
        while let Ok((at, f, r, i)) = rx.try_recv() {
            println!("  Windows told at {:6.1} ms: {} role {r} is now {}", at.duration_since(start).as_secs_f64() * 1000.0, if f == 0 { "output" } else { "microphone" }, if i == silent { "the silent one" } else if Some(&i) == before[(f * 3 + r) as usize].2.as_ref() { "as before" } else { "something else" });
        }
        let after = defaults();
        println!("all six as before: {}", before.iter().zip(&after).all(|(a, b)| a.2 == b.2));
    }
    unsafe { e.UnregisterEndpointNotificationCallback(&hear)? };
    Ok(())
}
