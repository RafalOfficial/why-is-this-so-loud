//! Updates that ask first (10.8). Once a week and on request: is there a newer release on GitHub? A sentence and a button, nothing without
//! a yes. Then the setup is fetched, compared with the checksum of the release, and started silently.
//! This is the only thing that ever goes online by itself, and with `app.updates` off nothing does.
use crate::{
    core::Core,
    net::{self, Trouble},
    os, state, texts,
};
use base::{
    hub::{Show, Update},
    say,
};
use serde_json::Value;
use std::{
    io::Read,
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::*},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

const LATEST: &str = "https://api.github.com/repos/RafalOfficial/why-is-this-so-loud/releases/latest";
const FILES: &str = "https://github.com/RafalOfficial/why-is-this-so-loud/releases/download/";
pub const SETUP: &str = if cfg!(target_arch = "aarch64") { "Why-Is-This-So-Loud-setup-arm64.exe" } else { "Why-Is-This-So-Loud-setup.exe" };
const SUMS: &str = "SHA256SUMS.txt";
const WEEK: u64 = 7 * 24 * 3600;
/// Not in the first minutes: signing in is busy enough.
const FIRST: u64 = 180;
/// Without internet it tries again after a while, and doesn't say a word about it.
const LATER: u64 = 6 * 3600;

/// Where releases come from. Only a test build can be told to ask somebody else.
#[derive(Clone, Debug)]
pub struct Source {
    pub latest: String,
    pub files: String,
}
impl Source {
    pub fn ours() -> Option<Source> {
        #[cfg(feature = "lab")]
        if base::lab::lab().on() {
            // A test copy never asks the real one.
            let from = std::env::args().find_map(|a| a.strip_prefix("--updates-from=").map(String::from))?;
            return Some(Source { latest: format!("{from}latest"), files: from });
        }
        Some(Source { latest: LATEST.into(), files: FILES.into() })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub news: Vec<String>,
    setup: String,
    sums: String,
}

fn numbers(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split(['.', '-', '+']).map_while(|x| x.parse().ok()).collect()
}
pub fn newer(there: &str, here: &str) -> bool {
    let (a, b) = (numbers(there), numbers(here));
    !a.is_empty() && a > b
}
/// A release as GitHub describes it. Files from anywhere else don't count.
pub fn read(json: &str, files: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v["draft"] == true || v["prerelease"] == true {
        return None;
    }
    let file = |name: &str| {
        let f = v["assets"].as_array()?.iter().find(|a| a["name"] == name)?["browser_download_url"].as_str()?;
        (f.starts_with(files) && !f.contains("..")).then(|| f.to_string())
    };
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    if numbers(&version).len() < 2 || version.len() > 20 {
        return None;
    }
    Some(Release { version, news: news(v["body"].as_str().unwrap_or_default()), setup: file(SETUP)?, sums: file(SUMS)? })
}
/// What's new, as a few plain lines.
fn news(body: &str) -> Vec<String> {
    let plain = |l: &str| {
        let l = l.replace("**", "").replace('`', "");
        // [words](address) keeps the words.
        let mut out = String::new();
        let mut rest = l.as_str();
        while let Some((before, after)) = rest.split_once('[') {
            out.push_str(before);
            match after.split_once("](").and_then(|(t, r)| Some((t, r.split_once(')')?.1))) {
                Some((t, r)) => {
                    out.push_str(t);
                    rest = r;
                }
                None => {
                    out.push('[');
                    rest = after;
                }
            }
        }
        out + rest
    };
    let lines = body.lines().map(str::trim).filter_map(|l| l.strip_prefix("- ").or(l.strip_prefix("* ")));
    lines.map(plain).map(|l| if l.chars().count() > 160 { l.chars().take(157).collect::<String>() + "…" } else { l }).filter(|l| !l.is_empty()).take(8).collect()
}
/// The checksum of a file in a list as `sha256sum` writes it.
fn sum_of(list: &str, name: &str) -> Option<String> {
    list.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, n)| n.trim().trim_start_matches('*') == name).map(|(s, _)| s.trim().to_lowercase()).filter(|s| s.len() == 64)
}

/// Seconds until the next look by itself.
pub fn wait(looked: Option<u64>, now: u64) -> u64 {
    match looked {
        // A clock that was wrong once must not keep us from looking for years.
        Some(t) if t <= now => (t + WEEK).saturating_sub(now).max(FIRST),
        _ => FIRST,
    }
}

/// One thing at a time.
static BUSY: AtomicBool = AtomicBool::new(false);
fn work(core: &Arc<Core>, f: impl FnOnce(&Arc<Core>) + Send + 'static) {
    if BUSY.swap(true, AcqRel) {
        return;
    }
    let core = core.clone();
    let done = std::thread::Builder::new().name("update".into()).spawn(move || {
        f(&core);
        BUSY.store(false, Release);
    });
    if done.is_err() {
        BUSY.store(false, Release);
    }
}

/// Looks for a new version. `asked` = the person wants to know, so every answer is shown.
/// Returns when to look again, in seconds, through the core.
pub fn look(core: &Arc<Core>, asked: bool) {
    if !asked && !core.store.get().app.updates {
        return;
    }
    work(core, move |core| {
        let before = core.app().update.clone();
        if asked {
            core.edit(|v| v.update = Update::Looking);
        }
        let Some(from) = Source::ours() else {
            return core.edit(|v| v.update = if asked { Update::Newest } else { before });
        };
        let got = net::fetch(&from.latest, "application/vnd.github+json", 1 << 20, &mut |_, _| true);
        let now = state::seconds(SystemTime::now());
        let answer = match got {
            Ok(b) => {
                core.remember(|s| s.looked = Some(now));
                match read(&String::from_utf8_lossy(&b), &from.files) {
                    Some(r) if newer(&r.version, crate::version()) => {
                        let skip = core.store.get().app.skip_version.as_deref() == Some(&r.version);
                        if skip && !asked {
                            Update::None
                        } else {
                            if !asked && core.state().told.as_deref() != Some(&r.version) {
                                core.remember(|s| s.told = Some(r.version.clone()));
                                core.think(crate::brain::In::Found(Show::Update(r.version.clone())));
                            }
                            Update::There { version: r.version, news: r.news }
                        }
                    }
                    _ => Update::Newest,
                }
            }
            // No release yet.
            Err(Trouble::Status(404)) => {
                core.remember(|s| s.looked = Some(now));
                Update::Newest
            }
            Err(e) => {
                say!("update", "couldn't look: {e:?}");
                // As if the last look was nearly a week ago.
                core.remember(|s| s.looked = Some(now.saturating_sub(WEEK - LATER)));
                Update::Failed(texts::update_offline())
            }
        };
        let quiet = matches!(answer, Update::Newest | Update::Failed(_) | Update::None);
        core.edit(|v| v.update = if quiet && !asked { before } else { answer });
        crate::ui::post(|u| u.plan_update());
    });
}

/// The person said yes.
pub fn install(core: &Arc<Core>) {
    // Whoever uses the single file has it in a place of their own, and the setup would put a second one somewhere else. They get the
    // page with the new file.
    if !base::lab::lab().on() && !os::me().with_file_name("uninstall.exe").is_file() {
        os::open("https://github.com/RafalOfficial/why-is-this-so-loud/releases/latest");
        return;
    }
    work(core, |core| {
        core.edit(|v| v.update = Update::Loading(0));
        let done = fetch_setup(core).and_then(|setup| start_setup(core, &setup));
        if let Err(why) = done {
            core.edit(|v| v.update = Update::Failed(why));
        }
    });
}
fn fetch_setup(core: &Arc<Core>) -> Result<Vec<u8>, String> {
    let from = Source::ours().ok_or_else(texts::update_offline)?;
    let trouble = |e: Trouble| {
        say!("update", "couldn't load: {e:?}");
        texts::update_not_loaded()
    };
    // Asked again: what was there an hour ago may have been replaced.
    let r = net::fetch(&from.latest, "application/vnd.github+json", 1 << 20, &mut |_, _| true).map_err(trouble)?;
    let r = read(&String::from_utf8_lossy(&r), &from.files).ok_or_else(texts::update_not_loaded)?;
    let sums = net::fetch(&r.sums, "application/octet-stream", 1 << 20, &mut |_, _| true).map_err(trouble)?;
    let want = sum_of(&String::from_utf8_lossy(&sums), SETUP).ok_or_else(texts::update_not_loaded)?;
    let mut shown = 0;
    let setup = net::fetch(&r.setup, "application/octet-stream", 64 << 20, &mut |n, all| {
        let p = all.map_or(0, |a| (n * 100 / a.max(1)) as u8);
        if p >= shown + 5 {
            shown = p;
            core.edit(|v| v.update = Update::Loading(p));
        }
        true
    })
    .map_err(trouble)?;
    if net::sha256(&setup).as_deref() != Some(&want) {
        say!("update", "the setup isn't what the release says");
        return Err(texts::update_wrong_sum());
    }
    Ok(setup)
}
fn start_setup(core: &Arc<Core>, setup: &[u8]) -> Result<(), String> {
    let fail = |e: std::io::Error| {
        say!("update", "couldn't start the setup: {e}");
        texts::update_not_started()
    };
    let dir = base::paths::data().join("update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let exe = dir.join(SETUP);
    std::fs::write(&exe, setup).map_err(fail)?;
    // The new version comes back the way this one looks now.
    let open = crate::ui::get(Duration::from_secs(2), |u| u.face.open()).unwrap_or_default();
    core.remember(|s| (s.reopen, s.version) = (open.iter().find(|w| *w == "panel" || *w == "settings").cloned(), Some(crate::version().into())));
    // From here on nobody can put another file in its place: it's open, others may only read it, and it's still what was checked.
    let mut held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&exe).map_err(fail)?;
    let mut there = vec![];
    held.read_to_end(&mut there).map_err(fail)?;
    if there != setup {
        say!("update", "the setup was changed on the disk");
        return Err(texts::update_wrong_sum());
    }
    // It ends us in a friendly way, puts the new files there and starts them.
    let mut child = std::process::Command::new(&exe).args(["/S", "/UPDATE"]).current_dir(&dir).creation_flags(0x0800_0000).spawn().map_err(fail)?;
    // Still here when it's through? Then it has given up: the disk is full, or something didn't let it work.
    let end = child.wait();
    drop(held);
    std::thread::sleep(Duration::from_secs(4));
    say!("update", "the setup ended and we are still here: {end:?}");
    Err(texts::update_not_started())
}
/// After an update the setup isn't needed any more. It has started us and may still be closing, and Windows deletes no program that runs.
/// So this goes on for a while, and every later start looks again.
pub fn clean_up() {
    throw_away(base::paths::data().join("update"));
}
fn throw_away(dir: PathBuf) -> Option<JoinHandle<()>> {
    if !dir.exists() {
        return None;
    }
    let work = move || {
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            // The next update uses the same folder.
            if !BUSY.load(Acquire) {
                let _ = std::fs::remove_dir_all(&dir);
                if !dir.exists() {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        say!("update", "something still holds the old setup, the next start tries again");
    };
    std::thread::Builder::new().name("old setup".into()).spawn(work).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, host: &str) -> String {
        serde_json::json!({"tag_name": tag, "draft": false, "prerelease": false, "body": "## New\r\n- **Even** quieter `pings`\r\n* See [the page](https://x.y/z) for more\r\nplain text\r\n- ", "assets": [
            {"name": SETUP, "browser_download_url": format!("{host}{tag}/{SETUP}")},
            {"name": "SHA256SUMS.txt", "browser_download_url": format!("{host}{tag}/SHA256SUMS.txt")},
        ]}).to_string()
    }
    #[test]
    fn a_setup_that_is_still_closing_is_deleted_later() {
        let dir = std::env::temp_dir().join(format!("wits-old-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Held like a program that runs: others may read it, and nobody may delete it.
        let held = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(1).open(dir.join(SETUP)).unwrap();
        let t = throw_away(dir.clone()).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        assert!(dir.join(SETUP).exists() && !t.is_finished());
        drop(held);
        t.join().unwrap();
        assert!(!dir.exists());
        assert!(throw_away(dir).is_none(), "nothing there, nothing to do");
    }
    #[test]
    fn a_release_is_understood() {
        let r = read(&release("v1.2.0", FILES), FILES).unwrap();
        assert_eq!((r.version.as_str(), r.news), ("1.2.0", vec!["Even quieter pings".to_string(), "See the page for more".into()]));
        assert!(read(&release("v1.2.0", "https://evil.example/"), FILES).is_none(), "files from somewhere else");
        assert!(read(&release("v1.2.0", FILES).replace("\"draft\":false", "\"draft\":true"), FILES).is_none());
        assert!(read(&release("nonsense", FILES), FILES).is_none());
        assert!(read("no", FILES).is_none() && read("{}", FILES).is_none());
    }
    #[test]
    fn which_one_is_newer() {
        for (there, here, yes) in [("1.0.1", "1.0.0", true), ("v1.10.0", "1.9.9", true), ("1.0.0", "1.0.0", false), ("0.9", "1.0.0", false), ("2.0", "1.9.9", true), ("", "1.0.0", false)] {
            assert_eq!(newer(there, here), yes, "{there} {here}");
        }
    }
    #[test]
    fn the_right_line_of_the_sums() {
        let s = "A".repeat(64);
        let list = format!("{}  other.exe\n{s} *{SETUP}\n", "b".repeat(64));
        assert_eq!(sum_of(&list, SETUP), Some("a".repeat(64)));
        assert_eq!(sum_of(&format!("abc  {SETUP}"), SETUP), None);
    }
    #[test]
    fn once_a_week() {
        const NOW: u64 = 1_800_000_000;
        assert_eq!((wait(None, NOW), wait(Some(NOW), NOW), wait(Some(NOW - WEEK - 5), NOW)), (FIRST, WEEK, FIRST));
        assert_eq!(wait(Some(NOW + 1_000_000), NOW), FIRST, "the clock was wrong once");
        assert_eq!(wait(Some(NOW - (WEEK - LATER)), NOW), LATER);
    }
}
