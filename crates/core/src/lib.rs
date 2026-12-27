//! Word data and solver for *Towers of Babble*. No GUI and no Windows code.

mod data;
mod error;
mod letters;

pub use data::{Kind, MAX_WORD_LEN, MIN_WORD_LEN, Special, StatDelta, Unit, Word, WordList};
pub use error::LoadError;
pub use letters::LetterCounts;
