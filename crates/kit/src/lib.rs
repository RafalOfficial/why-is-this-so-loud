//! A small window toolkit that draws everything itself, without the graphics card: a canvas, text, widgets, windows and what
//! screen readers need. One thread owns all windows and runs [`run`].
//!
//! Start reading at [`ui`] (widgets) and [`window`] (windows). `cargo run -p kit --example gallery` shows all widgets.
mod access;
pub mod canvas;
pub mod dots;
pub mod image;
pub mod look;
mod run;
pub mod signs;
pub mod text;
pub mod ui;
pub mod window;

pub use canvas::{Canvas, Px, Rgb, Sprite};
pub use look::{DAY, Look, NIGHT};
pub use run::{clock, post, quit, run};
pub use text::{Align, Style, Weight};
pub use ui::{Input, Key, Kind, LARGE, Node, ROUND, Rect, Role, SMALL, Touch, Ui};
pub use window::{Shape, View, Window};
