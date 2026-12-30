//! Pictures from files, read on a thread and kept while the window is open.
use kit::image::{self, Image};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    time::SystemTime,
};

type Slot = Arc<Mutex<Option<Option<Image>>>>;

/// The person's own pictures of their headphones.
#[derive(Default)]
pub struct Pictures {
    all: HashMap<PathBuf, (Option<SystemTime>, Slot, Option<Rc<Image>>)>,
}
impl Pictures {
    /// The picture, as soon as it's there. A changed file is read again.
    pub fn get(&mut self, p: Option<&Path>) -> Option<Rc<Image>> {
        let p = p?;
        let changed = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
        let e = self.all.entry(p.to_path_buf()).or_insert_with(|| (None, Slot::default(), None));
        if e.0 != Some(changed) {
            *e = (Some(changed), Slot::default(), None);
            let (slot, p) = (e.1.clone(), p.to_path_buf());
            std::thread::spawn(move || {
                let i = image::read(&p, 512).ok();
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(i);
                kit::post(kit::window::redraw_all);
            });
        }
        if e.2.is_none() {
            if let Some(Some(i)) = e.1.lock().unwrap_or_else(|e| e.into_inner()).take() {
                e.2 = Some(Rc::new(i));
            }
        }
        e.2.clone()
    }
}
