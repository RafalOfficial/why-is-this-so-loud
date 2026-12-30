//! Windows' own file dialog, for the report, the settings and a picture. Each has a thread of its own, so nothing waits for it.
use crate::{core::Core, report, store, texts};
use base::{
    Settings,
    hub::{AppCmd, Show},
    say,
    settings::address_key,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::*},
    },
};
use windows::{
    Win32::{
        Foundation::ERROR_CANCELLED,
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, *},
    },
    core::{HSTRING, Interface, PCWSTR},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Report,
    SaveSettings,
    LoadSettings,
    Picture(u64),
}
impl What {
    /// The commands that ask the person for a file. What is set already doesn't matter: whoever has a picture wants another one.
    pub fn of(a: &AppCmd) -> Option<What> {
        match a {
            AppCmd::SaveReport => Some(What::Report),
            AppCmd::SaveSettings => Some(What::SaveSettings),
            AppCmd::LoadSettings => Some(What::LoadSettings),
            AppCmd::PickPicture(address) => Some(What::Picture(*address)),
            _ => None,
        }
    }
}

/// One dialog at a time is enough.
static OPEN: AtomicBool = AtomicBool::new(false);

pub fn ask(core: Arc<Core>, what: What) {
    if OPEN.swap(true, AcqRel) {
        return;
    }
    let work = move || {
        #[cfg(feature = "lab")]
        let picked = if base::lab::lab().on() { core.file.lock().ok().and_then(|mut f| f.take()) } else { dialog(what) };
        #[cfg(not(feature = "lab"))]
        let picked = dialog(what);
        OPEN.store(false, Release);
        if let Some(p) = picked {
            use_it(&core, what, &p);
        }
    };
    if std::thread::Builder::new().name("file dialog".into()).spawn(work).is_err() {
        OPEN.store(false, Release);
    }
}

fn dialog(what: What) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let save = matches!(what, What::Report | What::SaveSettings);
        let d: IFileDialog = if save {
            CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?
        } else {
            CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?
        };
        let (kind, pattern, ending, name) = match what {
            What::Report => (texts::kind_report(), "*.txt", "txt", report::file_name()),
            What::SaveSettings => (texts::kind_settings(), "*.json", "json", "why-is-this-so-loud settings.json".into()),
            What::LoadSettings => (texts::kind_settings(), "*.json", "json", String::new()),
            What::Picture(_) => (texts::kind_picture(), "*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif", "png", String::new()),
        };
        let (kind, pattern) = (HSTRING::from(kind), HSTRING::from(pattern));
        let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }]);
        let _ = d.SetDefaultExtension(&HSTRING::from(ending));
        if !name.is_empty() {
            let _ = d.SetFileName(&HSTRING::from(name));
        }
        // Only real files: no libraries, no web addresses.
        let _ = d.GetOptions().and_then(|o| d.SetOptions(o | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR));
        match d.Show(None) {
            Ok(()) => d.GetResult().and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH)).ok().map(|p| base::win::taken(p).into()),
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => None,
            Err(e) => {
                say!("app", "no file dialog: {e}");
                None
            }
        }
    }
}

fn use_it(core: &Arc<Core>, what: What, p: &Path) {
    let say = |t: String| core.think(crate::brain::In::Show(Show::Say(t)));
    let wrote = |r: std::io::Result<()>| match r {
        Ok(()) => texts::saved(),
        Err(e) => {
            say!("app", "a file couldn't be written: {e}");
            texts::not_saved()
        }
    };
    match what {
        What::Report => {
            core.look_at_yourself(true);
            say(wrote(std::fs::write(p, format!("\u{feff}{}", report::report(&core.world(), &core.app(), &base::log::recent())))));
        }
        What::SaveSettings => say(wrote(std::fs::write(p, store::to_share(&core.store.get()).to_text()))),
        What::LoadSettings => match store::from_file(p) {
            Ok(new) => {
                backup(core);
                core.store.change(&mut |s| *s = store::take_over(s, new.clone()));
                say(texts::loaded());
            }
            Err(e) => say(e),
        },
        What::Picture(address) => match keep_picture(&pictures(), address, p) {
            Some(own) => {
                core.store.change(&mut |s| s.pairs.entry(address_key(address)).or_default().picture = Some(own.clone()));
            }
            None => say(texts::not_a_picture()),
        },
    }
}
/// The settings as they were, next to the real file, before all of them are replaced.
pub fn backup(core: &Core) {
    let _ = std::fs::write(base::paths::data().join("settings.before.json"), core.store.get().to_text());
}

/// The folder for our copies of the person's pictures.
pub fn pictures() -> PathBuf {
    base::paths::data().join("pictures")
}
/// A small copy of our own, so that the original may be moved or deleted.
fn keep_picture(folder: &Path, address: u64, from: &Path) -> Option<PathBuf> {
    base::win::com();
    let i = kit::image::read(from, 512).inspect_err(|e| say!("app", "that picture can't be read: {e}")).ok()?;
    std::fs::create_dir_all(folder).ok()?;
    // A new name every time: with the old one nothing in the settings would be different, and no window would look at it again.
    let mut n = crate::state::seconds(std::time::SystemTime::now());
    let to = loop {
        let p = folder.join(format!("{}-{n}.png", address_key(address)));
        if !p.exists() {
            break p;
        }
        n += 1;
    };
    kit::image::write_png(&to, i.w, i.h, &i.px).inspect_err(|e| say!("app", "that picture can't be kept: {e}")).ok()?;
    Some(to)
}

/// Deletes copies that nobody needs any more, whoever took them out of the settings: another picture, "Back to the drawing", a script.
pub struct Copies {
    folder: PathBuf,
    all: Mutex<Known>,
}
#[derive(Default)]
struct Known {
    used: Vec<PathBuf>,
    /// Not used any more, but the file with the settings may still name them.
    old: Vec<PathBuf>,
}
impl Copies {
    pub fn new(folder: PathBuf, s: &Settings) -> Copies {
        let c = Copies { folder, all: Mutex::default() };
        c.changed(s);
        c
    }
    /// Our copies among the pictures. One that lies anywhere else, or has a name we wouldn't give it, belongs to the person.
    fn of(&self, s: &Settings) -> Vec<PathBuf> {
        let ours = |key: &str, p: &Path| p.parent() == Some(&self.folder) && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(key));
        s.pairs.iter().filter_map(|(key, pair)| pair.picture.clone().filter(|p| ours(key, p))).collect()
    }
    /// The settings are different now.
    pub fn changed(&self, s: &Settings) {
        let now = self.of(s);
        let mut k = self.all.lock().unwrap_or_else(|e| e.into_inner());
        let before = std::mem::replace(&mut k.used, now.clone());
        k.old.extend(before.into_iter().filter(|p| !now.contains(p)));
    }
    /// These settings are safely in their file.
    pub fn saved(&self, s: &Settings) {
        let named = self.of(s);
        self.all.lock().unwrap_or_else(|e| e.into_inner()).old.retain(|p| {
            let keep = named.contains(p);
            if !keep {
                let _ = std::fs::remove_file(p);
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::settings::Pair;

    #[test]
    fn whoever_has_a_picture_can_pick_another_one() {
        // No settings are asked, so none of them can close the way to the dialog again.
        assert_eq!(What::of(&AppCmd::PickPicture(5)), Some(What::Picture(5)));
        assert_eq!([AppCmd::SaveReport, AppCmd::SaveSettings, AppCmd::LoadSettings, AppCmd::ResetSettings].map(|a| What::of(&a)), [Some(What::Report), Some(What::SaveSettings), Some(What::LoadSettings), None]);
    }
    #[test]
    fn a_new_picture_takes_the_place_of_the_old_one() {
        let d = std::env::temp_dir().join(format!("wits-pictures-{}", std::process::id()));
        let (folder, from) = (d.join("pictures"), d.join("mine.png"));
        std::fs::create_dir_all(&d).unwrap();
        base::win::com();
        kit::image::write_png(&from, 4, 4, &[0xFF33_6699; 16]).unwrap();
        assert_eq!(keep_picture(&folder, 5, &d.join("none.png")), None);
        let (one, two) = (keep_picture(&folder, 5, &from).unwrap(), keep_picture(&folder, 5, &from).unwrap());
        assert!(one != two && one.exists() && two.exists(), "the windows only notice a new name");
        assert_eq!(kit::image::read(&two, 512).map(|i| (i.w, i.h, i.px[0])).unwrap(), (4, 4, 0xFF33_6699));

        let with = |p: Option<&Path>| Settings { pairs: [(address_key(5), Pair { picture: p.map(Into::into), ..Default::default() })].into(), ..Default::default() };
        let c = Copies::new(folder.clone(), &with(None));
        c.changed(&with(Some(&one)));
        c.changed(&with(Some(&two)));
        c.saved(&with(Some(&one)));
        assert!(one.exists() && two.exists(), "the file still names the first one");
        c.saved(&with(Some(&two)));
        assert!(!one.exists() && two.exists());
        // "Back to the drawing" only takes it out of the settings.
        c.changed(&with(None));
        assert!(two.exists());
        c.saved(&with(None));
        assert!(!two.exists());
        // Somebody wrote their own path into the file: we never delete that one, nor a foreign file in our folder.
        let foreign = folder.join("holiday.png");
        std::fs::copy(&from, &foreign).unwrap();
        for p in [&from, &foreign] {
            c.changed(&with(Some(p)));
            c.changed(&with(None));
            c.saved(&with(None));
            assert!(p.exists());
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
