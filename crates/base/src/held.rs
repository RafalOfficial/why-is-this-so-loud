//! What is written but wasn't seen working on real headphones yet. It's held back here, in one place, until somebody has seen it.
//! `true` = held back. When everything is `false`, this file can go.

/// The first run asks whether the person uses the headphones' microphone, and switches call mode off (5.7).
/// Seen on AirPods Pro 3 on 29 December: off in 3.4 s, on in 3.0 s, without an administrator. It stays off through reconnects.
pub const CALL_MODE_QUESTION: bool = false;
/// The speakers are muted while the sound moves over (1.11).
/// Seen on the same day, five rounds: silent for 1.4 to 2.1 s, and afterwards every speaker as before.
pub const HUSH_SPEAKERS: bool = false;
/// Windows' own connections after a start are sent back to the phone: off for new people, the switch is there.
pub const LEAVE_WITH_PHONE: bool = true;
/// What the iPhone plays, and its buttons, through Bluetooth (1.7).
pub const IPHONE: bool = true;
/// The switch "Volume keys move the limit" (`settings::Loud::volume_moves_limit`).
pub const VOLUME_MOVES_LIMIT: bool = false;
/// The animal can be anywhere on any screen, and be pulled out of the panel, with the limit above it and the batteries below it.
/// Held back, it only stands on the taskbar of the main screen. The readme says it under "Let him out": both change together
/// (its other text is in commit 1667b19).
pub const ANYWHERE: bool = false;
