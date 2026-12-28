use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::Path;

use serde::Deserialize;

use crate::{EffectSet, LetterCounts, LoadError};

/// The shortest word the game accepts.
pub const MIN_WORD_LEN: usize = 3;
/// The longest word the game accepts.
pub const MAX_WORD_LEN: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Kind {
    Tower,
    Harvester,
    /// The game's files split these into actions and qualities. The app does not.
    #[serde(rename = "MODIFIER_ACTION", alias = "MODIFIER_QUALITY")]
    Mod,
}

/// One word's entry in `units.json`. Which optional fields exist depends on the kind.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unit {
    pub word: String,
    pub kind: Kind,
    pub budget: f64,
    pub scrabble: u32,
    pub health: Option<f64>,
    pub damage: Option<f64>,
    pub range: Option<f64>,
    pub attack_interval: Option<f64>,
    pub armor: Option<f64>,
    pub targeting: Option<String>,
    pub harvest_amount: Option<f64>,
    pub harvest_interval: Option<f64>,
    pub harvest_types: Option<u32>,
    pub harvest_range: Option<f64>,
    #[serde(default)]
    pub harvest_resources: Vec<String>,
    #[serde(default)]
    pub specials: Vec<Special>,
    #[serde(default)]
    pub deltas: Vec<StatDelta>,
}

impl Unit {
    /// Damage divided by the attack interval. Leaves out crits and other abilities.
    pub fn damage_per_second(&self) -> Option<f64> {
        per_second(self.damage, self.attack_interval)
    }

    /// The harvest amount divided by the harvest interval.
    pub fn harvest_rate(&self) -> Option<f64> {
        per_second(self.harvest_amount, self.harvest_interval)
    }
}

fn per_second(amount: Option<f64>, interval: Option<f64>) -> Option<f64> {
    Some(amount? / interval.filter(|&seconds| seconds > 0.0)?)
}

/// A special ability of a tower or harvester.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Special {
    pub name: String,
    pub value: f64,
}

/// A stat change made by a mod.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StatDelta {
    pub stat: String,
    pub op: String,
    pub value: f64,
}

/// A playable word.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// The game's data. `unit.word` is always lowercase a-z.
    pub unit: Unit,
    /// Whether the game labels this word as cursed.
    pub cursed: bool,
    pub letters: LetterCounts,
    /// Its abilities, or what it changes. Effects that are not known are left out.
    pub effects: EffectSet,
}

/// Every playable word, in the default order: longest first, then highest Scrabble score,
/// then alphabetical.
#[derive(Debug, Clone)]
pub struct WordList {
    words: Vec<Word>,
    /// [`LetterCounts::used`] for each word. Kept apart because most words are ruled out by
    /// this alone, and reading a small list is much faster than reading every `Word`.
    used: Vec<u32>,
    matching: MatchingMods,
}

/// Which mods match which buildings. Words are numbers here, which are positions in the list.
#[derive(Debug, Clone, Default)]
struct MatchingMods {
    /// Where each building's mods are in `mods`.
    places: HashMap<u32, Range<u32>>,
    mods: Vec<u32>,
}

impl WordList {
    /// Loads `units.json`, `blacklist.txt` and `cursed_words.txt` from `folder`.
    pub fn load(folder: &Path) -> Result<Self, LoadError> {
        // The small files go first so that a missing one is reported at once.
        let blacklist = read_word_set(&folder.join("blacklist.txt"))?;
        let cursed = read_word_set(&folder.join("cursed_words.txt"))?;
        let units = read_units(&folder.join("units.json"))?;
        Ok(Self::new(units, &blacklist, &cursed))
    }

    /// Reads the text of the three files.
    pub fn from_texts(units: &str, blacklist: &str, cursed: &str) -> serde_json::Result<Self> {
        Ok(Self::new(
            parse_units(units)?,
            &word_set(blacklist),
            &word_set(cursed),
        ))
    }

    fn new(units: Vec<Unit>, blacklist: &HashSet<String>, cursed: &HashSet<String>) -> Self {
        let mut words: Vec<Word> = units
            .into_iter()
            .filter_map(|mut unit| {
                unit.word.make_ascii_lowercase();
                let playable = (MIN_WORD_LEN..=MAX_WORD_LEN).contains(&unit.word.len())
                    && unit.word.bytes().all(|b| b.is_ascii_lowercase())
                    && !blacklist.contains(&unit.word);
                playable.then(|| Word {
                    cursed: cursed.contains(&unit.word),
                    letters: LetterCounts::new(&unit.word),
                    effects: EffectSet::of(&unit),
                    unit,
                })
            })
            .collect();

        // Sorting once here means every search result is already in order.
        words.sort_unstable_by(|a, b| {
            let key = |w: &Word| (Reverse(w.unit.word.len()), Reverse(w.unit.scrabble));
            key(a)
                .cmp(&key(b))
                .then_with(|| a.unit.word.cmp(&b.unit.word))
        });
        let used = words.iter().map(|word| word.letters.used()).collect();
        Self {
            words,
            used,
            matching: MatchingMods::default(),
        }
    }

    /// Sets which mods match which buildings, from the text of `mod_matches.txt`. Each line has a
    /// word, a tab, and its mods with spaces between them. Pairs that are not a playable tower or
    /// harvester with a playable mod are left out.
    pub fn set_matching_mods(&mut self, text: &str) {
        let numbers = (0u32..).zip(&self.words);
        let numbers: HashMap<&str, (u32, Kind)> = numbers
            .map(|(number, word)| (word.unit.word.as_str(), (number, word.unit.kind)))
            .collect();
        let mut matching = MatchingMods::default();
        for (word, mods) in text.lines().filter_map(|line| line.split_once('\t')) {
            let building = numbers.get(word).filter(|(_, kind)| *kind != Kind::Mod);
            let Some(&(building, _)) = building else {
                continue;
            };
            let start = matching.mods.len() as u32;
            let mods = mods.split(' ').filter_map(|name| numbers.get(name));
            let mods = mods.filter(|(_, kind)| *kind == Kind::Mod);
            matching.mods.extend(mods.map(|&(number, _)| number));
            let place = start..matching.mods.len() as u32;
            if !place.is_empty() {
                matching.places.insert(building, place);
            }
        }
        self.matching = matching;
    }

    /// The mods that the game lists as matching a tower or harvester, in the game's order. Both
    /// are positions in [`Self::words`].
    pub fn matching_mods(&self, building: usize) -> impl Iterator<Item = usize> {
        let place = u32::try_from(building).ok();
        let place = place.and_then(|building| self.matching.places.get(&building));
        let mods = place.map_or(&[][..], |place| {
            &self.matching.mods[place.start as usize..place.end as usize]
        });
        mods.iter().map(|&number| number as usize)
    }

    /// All playable words, in the default order.
    pub fn words(&self) -> &[Word] {
        &self.words
    }

    /// Where a lowercase word is in [`Self::words`], if it is playable.
    pub fn position(&self, word: &str) -> Option<usize> {
        let of_len = |len: usize| self.words.partition_point(|w| w.unit.word.len() > len);
        let mut start = of_len(word.len());
        let end = start + self.words[start..].partition_point(|w| w.unit.word.len() == word.len());
        // Words of one length are in groups with the same score, and only those are alphabetical.
        while start < end {
            let score = self.words[start].unit.scrabble;
            let rest = &self.words[start..end];
            let group = &rest[..rest.partition_point(|w| w.unit.scrabble == score)];
            if let Ok(at) = group.binary_search_by(|w| w.unit.word.as_str().cmp(word)) {
                return Some(start + at);
            }
            start += group.len();
        }
        None
    }

    /// The words that can be spelled from `hand`, in the default order. Case, spaces and
    /// anything outside A-Z in `hand` are ignored.
    pub fn solve(&self, hand: &str) -> Vec<&Word> {
        self.matches(hand).map(|(_, word)| word).collect()
    }

    /// Like [`Self::solve`], but lazy, and with each word's position in [`Self::words`].
    pub fn matches(&self, hand: &str) -> impl Iterator<Item = (usize, &Word)> {
        let hand = LetterCounts::new(hand);
        let missing = !hand.used();
        self.used
            .iter()
            .zip(&self.words)
            .enumerate()
            .filter(move |(_, (used, word))| *used & missing == 0 && word.letters.fits_in(&hand))
            .map(|(index, (_, word))| (index, word))
    }

    /// The words with `text` anywhere in them, in the default order, with each word's position in
    /// [`Self::words`]. `text` must be lowercase a-z. If it is empty, these are all words.
    pub fn containing(&self, text: &str) -> impl Iterator<Item = (usize, &Word)> {
        let needed = LetterCounts::new(text).used();
        self.used
            .iter()
            .zip(&self.words)
            .enumerate()
            .filter(move |(_, (used, word))| {
                needed & !*used == 0 && (text.is_empty() || word.unit.word.contains(text))
            })
            .map(|(index, (_, word))| (index, word))
    }

    /// The words that lack exactly one letter of `hand`, in the default order, with each word's
    /// position in [`Self::words`] and the letter, in capitals.
    pub fn one_letter_away(&self, hand: &str) -> impl Iterator<Item = (usize, &Word, char)> {
        let hand = LetterCounts::new(hand);
        let missing = !hand.used();
        self.used
            .iter()
            .zip(&self.words)
            .enumerate()
            .filter(move |(_, (used, _))| (*used & missing).count_ones() <= 1)
            .filter_map(move |(index, (_, word))| {
                let letter = word.letters.only_missing(&hand)?;
                Some((index, word, char::from(b'A' + letter as u8)))
            })
    }
}

fn read_text(path: &Path) -> Result<String, LoadError> {
    fs::read_to_string(path).map_err(|source| LoadError::Read {
        path: path.to_owned(),
        source,
    })
}

fn read_word_set(path: &Path) -> Result<HashSet<String>, LoadError> {
    Ok(word_set(&read_text(path)?))
}

/// Turns text with one word per line into a lowercase set.
fn word_set(text: &str) -> HashSet<String> {
    text.lines()
        .map(|line| line.trim().to_ascii_lowercase())
        .filter(|word| !word.is_empty())
        .collect()
}

fn read_units(path: &Path) -> Result<Vec<Unit>, LoadError> {
    parse_units(&read_text(path)?).map_err(|source| LoadError::Parse {
        path: path.to_owned(),
        source,
    })
}

fn parse_units(text: &str) -> serde_json::Result<Vec<Unit>> {
    /// The file also has a `defaults` list, which is not needed.
    #[derive(Deserialize)]
    struct UnitsFile {
        units: Vec<Unit>,
    }

    let file: UnitsFile = serde_json::from_str(text)?;
    Ok(file.units)
}
