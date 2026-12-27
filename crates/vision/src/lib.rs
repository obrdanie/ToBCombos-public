//! Reads the letters in a *Towers of Babble* hand from a picture of the game.
//!
//! [`read`] takes the inside of the game window at any size. It finds the rack, sorts each slot
//! into tile, empty or locked, and compares each letter with stored examples. Letters that have
//! been typed but not submitted sit above the panel and are reported separately.

mod debug;
mod glyph;
mod layout;
mod pixels;
mod reader;
mod templates;

pub use debug::annotate;
pub use image::RgbaImage;
pub use layout::{Rect, hand_area};
pub use reader::{Guess, Reading, Slot, SlotContent, Tile, read, read_with};
pub use templates::{TemplateError, Templates};
