//! What the user has built, as far as they noted it. The app cannot see the board in the game.

use serde::{Deserialize, Serialize};
use tob_core::Kind;

/// The buildings and mods noted, each list oldest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    /// The same word can be here twice. Those are two buildings, each with its own mods.
    pub buildings: Vec<Building>,
    /// Mods that were played without saying which building they are on.
    pub not_placed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub word: String,
    /// Otherwise it is a tower.
    #[serde(default)]
    pub harvester: bool,
    #[serde(default)]
    pub mods: Vec<String>,
}

/// Where a mod is on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModPlace {
    /// `None` if it is among those that are not placed.
    pub building: Option<usize>,
    pub index: usize,
}

impl Board {
    pub fn is_empty(&self) -> bool {
        self.buildings.is_empty() && self.not_placed.is_empty()
    }

    /// Adds a building, or a mod that is not placed yet.
    pub fn add(&mut self, word: String, kind: Kind) {
        if kind == Kind::Mod {
            self.not_placed.push(word);
        } else {
            self.buildings.push(Building {
                word,
                harvester: kind == Kind::Harvester,
                mods: Vec::new(),
            });
        }
    }

    /// The building's word in capitals, with a number if there are several with the same word.
    pub fn name(&self, building: usize) -> String {
        let word = &self.buildings[building].word;
        let same = |others: &[Building]| others.iter().filter(|b| b.word == *word).count();
        let name = word.to_uppercase();
        match same(&self.buildings) {
            1 => name,
            _ => format!("{name} ({})", same(&self.buildings[..=building])),
        }
    }

    pub fn mod_at(&self, place: ModPlace) -> Option<&str> {
        let mods = match place.building {
            Some(building) => &self.buildings.get(building)?.mods,
            None => &self.not_placed,
        };
        mods.get(place.index).map(String::as_str)
    }

    /// Takes a mod off the board.
    pub fn take_mod(&mut self, place: ModPlace) -> Option<String> {
        self.mod_at(place)?;
        let mods = match place.building {
            Some(building) => &mut self.buildings[building].mods,
            None => &mut self.not_placed,
        };
        Some(mods.remove(place.index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buildings_with_the_same_word_are_told_apart() {
        let mut board = Board::default();
        for word in ["ere", "castle", "ere"] {
            board.add(word.to_owned(), Kind::Tower);
        }
        let names: Vec<_> = (0..3).map(|index| board.name(index)).collect();
        assert_eq!(names, ["ERE (1)", "CASTLE", "ERE (2)"]);
        board.buildings.remove(0);
        assert_eq!(board.name(1), "ERE");
    }

    #[test]
    fn a_mod_that_is_not_there_cannot_be_taken() {
        let mut board = Board::default();
        board.add("ere".to_owned(), Kind::Harvester);
        for building in [None, Some(0), Some(1)] {
            assert_eq!(board.take_mod(ModPlace { building, index: 0 }), None);
        }
        assert!(board.buildings[0].harvester);
    }
}
