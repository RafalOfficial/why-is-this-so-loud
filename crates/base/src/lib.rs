//! What every part of the app shares. Nothing in here makes a sound, opens a window or touches Bluetooth.
//!
//! - [`settings`]: every switch the person has, and the one file it lives in
//! - [`lab`]: the test switch. It keeps a copy of the app away from the real sound, the real AirPods and the real settings
//! - [`loud`], [`pods`], [`sound`], [`media`]: what each part shows (views), understands (commands) and reports (events)
//! - [`hub`]: what the windows see and what they can ask for
//! - [`log`]: a small log without private data
//! - [`win`]: small Windows helpers
//! - [`words`]: every text a person reads, through the macro [`t!`]
pub mod demo;
pub mod held;
pub mod hub;
pub mod lab;
pub mod log;
pub mod loud;
pub mod media;
pub mod paths;
pub mod pods;
pub mod settings;
pub mod share;
pub mod sound;
pub mod win;
pub mod words;

pub use hub::{Cmd, Hub};
pub use settings::Settings;
pub use share::{Shared, Worker};

/// Decibels.
pub type Db = f32;

/// Everything a part reports to the app. It is called from any thread and must return at once.
#[derive(Clone, Debug)]
pub enum Event {
    Loud(loud::LoudEvent),
    Pods(pods::PodsEvent),
    Sound(sound::SoundEvent),
    Media(media::MediaEvent),
}

/// How a part reports an [`Event`].
pub type Tell = std::sync::Arc<dyn Fn(Event) + Send + Sync>;

pub const APP_NAME: &str = "Why Is This So Loud?";
/// Folder names can't have a question mark.
pub const FOLDER: &str = "Why Is This So Loud";
