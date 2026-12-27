//! Finds the *Towers of Babble* window and captures pictures of it, even while it is covered.
//!
//! [`Capturer`] runs on its own thread and needs nothing from the GUI. Windows only.

mod capturer;
mod session;
mod window;

pub use capturer::{Capturer, Event, Status};
pub use image::RgbaImage;

/// The game's program name.
pub const GAME_PROCESS: &str = "TowersOfBabble.exe";
