//! What a scan of the game gives: a hand of letters, or a reason why there is none.

use tob_capture::{RgbaImage, Status};
use tob_vision::{Reading, SlotContent, Tile};

/// One tile of a hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Letter {
    Sure(char),
    /// The likely letters, best first. Empty if the tile could not be made out at all.
    Unsure(Vec<char>),
}

impl Letter {
    fn new(tile: &Tile) -> Self {
        match tile.letter {
            Some(letter) => Self::Sure(letter),
            None => Self::Unsure(vec![tile.best.letter, tile.second.letter]),
        }
    }
}

/// The rack followed by the typed word.
pub type Hand = Vec<Letter>;

/// Why a scan gave no letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoRack,
    NoPicture,
    NotRunning,
    Minimized,
    Failed(String),
}

impl From<Status> for Problem {
    fn from(status: Status) -> Self {
        match status {
            Status::NotRunning => Self::NotRunning,
            Status::Minimized => Self::Minimized,
            Status::Failed(reason) => Self::Failed(reason),
            Status::Ready | Status::Capturing => Self::NoPicture,
        }
    }
}

impl Problem {
    pub fn text(&self) -> String {
        match self {
            Self::NoRack => "No rack on screen".to_owned(),
            Self::NoPicture => "No picture of the game arrived".to_owned(),
            Self::NotRunning => "The game is not running".to_owned(),
            Self::Minimized => "The game is minimized".to_owned(),
            Self::Failed(reason) => format!("Could not read the game: {reason}"),
        }
    }
}

/// Reads the hand in a screenshot of the game.
pub fn read_hand(image: &RgbaImage) -> Result<Hand, Problem> {
    let reading = tob_vision::read(image).map_err(|error| Problem::Failed(error.to_string()))?;
    let Reading::Rack { slots, typed } = &reading else {
        return Err(Problem::NoRack);
    };
    let unreadable = || Letter::Unsure(Vec::new());
    let rack = slots.iter().filter_map(|slot| match &slot.content {
        SlotContent::Tile(tile) => Some(Letter::new(tile)),
        SlotContent::Unknown => Some(unreadable()),
        SlotContent::Empty | SlotContent::Locked => None,
    });
    let typed = typed
        .iter()
        .map(|tile| tile.as_ref().map_or_else(unreadable, Letter::new));
    Ok(rack.chain(typed).collect())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A hand from text, where `?` is an unclear O or Q.
    pub fn hand(letters: &str) -> Hand {
        let letter = |c| match c {
            '?' => Letter::Unsure(vec!['Q', 'O']),
            c => Letter::Sure(c),
        };
        letters.chars().map(letter).collect()
    }

    #[test]
    fn a_picture_without_a_rack_gives_no_hand() {
        for size in [(1, 1), (300, 200), (1600, 900), (900, 1600)] {
            let image = RgbaImage::new(size.0, size.1);
            assert_eq!(read_hand(&image), Err(Problem::NoRack), "{size:?}");
        }
    }
}
