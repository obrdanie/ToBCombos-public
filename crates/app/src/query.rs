//! What the user asked for, and how it turns into a list of rows. No drawing code.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use tob_core::{Kind, LetterCounts, MIN_WORD_LEN, Word, WordList};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Length,
    Scrabble,
    Damage,
}

/// A level rule about using the same letter twice in one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatRule {
    #[default]
    Any,
    NoRepeats,
    MustRepeat,
}

/// Which kinds of word to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kinds {
    pub tower: bool,
    pub harvester: bool,
    pub mods: bool,
}

impl Default for Kinds {
    fn default() -> Self {
        Self {
            tower: true,
            harvester: true,
            mods: true,
        }
    }
}

impl Kinds {
    fn allows(self, kind: Kind) -> bool {
        match kind {
            Kind::Tower => self.tower,
            Kind::Harvester => self.harvester,
            Kind::Mod => self.mods,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub kinds: Kinds,
    pub min_len: usize,
    pub hide_cursed: bool,
    /// The window never turns this on together with `hide_cursed`.
    pub only_cursed: bool,
    /// Letters the word must contain. A letter given twice is needed twice.
    pub must_include: String,
    pub repeats: RepeatRule,
    /// Zero means no minimum.
    pub min_scrabble: u32,
}

impl Default for Filters {
    /// Lets every word through.
    fn default() -> Self {
        Self {
            kinds: Kinds::default(),
            min_len: MIN_WORD_LEN,
            hide_cursed: false,
            only_cursed: false,
            must_include: String::new(),
            repeats: RepeatRule::Any,
            min_scrabble: 0,
        }
    }
}

impl Filters {
    /// How many are in use, apart from the kinds.
    pub fn in_use(&self) -> usize {
        let usual = Self::default();
        [
            self.min_len != usual.min_len,
            self.hide_cursed || self.only_cursed,
            !self.must_include.trim().is_empty(),
            self.repeats != usual.repeats,
            self.min_scrabble != usual.min_scrabble,
        ]
        .into_iter()
        .filter(|&used| used)
        .count()
    }

    fn allow(&self, word: &Word, must_include: &LetterCounts) -> bool {
        self.kinds.allows(word.unit.kind)
            && word.unit.word.len() >= self.min_len
            && word.unit.scrabble >= self.min_scrabble
            && !(self.hide_cursed && word.cursed)
            && (!self.only_cursed || word.cursed)
            && must_include.fits_in(&word.letters)
            && match self.repeats {
                RepeatRule::Any => true,
                RepeatRule::NoRepeats => !word.letters.has_repeat(),
                RepeatRule::MustRepeat => word.letters.has_repeat(),
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    pub hand: String,
    pub filters: Filters,
    pub sort: Sort,
}

/// One line of the results list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Starts a group of `count` words of the same length.
    Header { len: usize, count: usize },
    /// A position in [`WordList::words`].
    Word(usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Results {
    pub rows: Vec<Row>,
    /// Words that can be spelled and pass the filters.
    pub shown: usize,
    /// Words that can be spelled, before filtering.
    pub spellable: usize,
}

impl Query {
    pub fn run(&self, list: &WordList) -> Results {
        let must_include = LetterCounts::new(&self.filters.must_include);
        let mut spellable = 0;
        let mut found: Vec<usize> = list
            .matches(&self.hand)
            .inspect(|_| spellable += 1)
            .filter(|(_, word)| self.filters.allow(word, &must_include))
            .map(|(index, _)| index)
            .collect();

        // `found` is in the default order. The sorts are stable, so ties stay in that order.
        let words = list.words();
        match self.sort {
            Sort::Length => {}
            Sort::Scrabble => found.sort_by_key(|&i| Reverse(words[i].unit.scrabble)),
            Sort::Damage => {
                let damage = |i: usize| words[i].unit.damage.unwrap_or(f64::NEG_INFINITY);
                found.sort_by(|&a, &b| damage(b).total_cmp(&damage(a)));
            }
        }

        Results {
            shown: found.len(),
            spellable,
            rows: match self.sort {
                Sort::Length => group_by_length(&found, words),
                // The other orders mix lengths, so length headings would make no sense.
                Sort::Scrabble | Sort::Damage => found.into_iter().map(Row::Word).collect(),
            },
        }
    }
}

fn group_by_length(found: &[usize], words: &[Word]) -> Vec<Row> {
    let len = |i: usize| words[i].unit.word.len();
    let mut rows = Vec::with_capacity(found.len() + 16);
    for group in found.chunk_by(|&a, &b| len(a) == len(b)) {
        rows.push(Row::Header {
            len: len(group[0]),
            count: group.len(),
        });
        rows.extend(group.iter().copied().map(Row::Word));
    }
    rows
}

/// Expected numbers come from a separate Python script run over the same files.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::LIST;

    fn query(hand: &str, change: impl FnOnce(&mut Query)) -> Query {
        let mut query = Query {
            hand: hand.to_owned(),
            ..Default::default()
        };
        change(&mut query);
        query
    }

    /// The words shown, after checking that the counts agree with them.
    fn run(hand: &str, change: impl FnOnce(&mut Query)) -> Vec<&'static Word> {
        let results = query(hand, change).run(&LIST);
        let words: Vec<_> = results
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Word(i) => Some(&LIST.words()[*i]),
                Row::Header { .. } => None,
            })
            .collect();
        assert_eq!(words.len(), results.shown);
        assert_eq!(results.spellable, LIST.solve(hand).len());
        words
    }

    fn names(words: &[&'static Word]) -> Vec<&'static str> {
        words.iter().map(|w| w.unit.word.as_str()).collect()
    }

    #[test]
    fn defaults_show_everything_in_the_core_order() {
        let words = run("retains", |_| {});
        assert_eq!(words.len(), 283);
        assert_eq!(words, LIST.solve("retains"));
    }

    #[test]
    fn length_sort_has_a_heading_per_length() {
        let results = query("retains", |_| {}).run(&LIST);
        let headers: Vec<_> = results
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Header { len, count } => Some((*len, *count)),
                Row::Word(_) => None,
            })
            .collect();
        assert_eq!(headers, [(7, 9), (6, 33), (5, 81), (4, 92), (3, 68)]);
        assert_eq!(results.rows[0], Row::Header { len: 7, count: 9 });
        assert_eq!(results.rows[10], Row::Header { len: 6, count: 33 });
    }

    #[test]
    fn kinds() {
        let none = Kinds {
            tower: false,
            harvester: false,
            mods: false,
        };
        let count = |kinds| run("retains", |q| q.filters.kinds = kinds).len();
        assert_eq!(
            count(Kinds {
                tower: true,
                ..none
            }),
            128
        );
        assert_eq!(
            count(Kinds {
                harvester: true,
                ..none
            }),
            80
        );
        assert_eq!(
            count(Kinds { mods: true, ..none }),
            // 56 actions and 19 qualities in the game's files.
            75
        );
        assert_eq!(count(none), 0);
    }

    #[test]
    fn minimum_length_is_inclusive() {
        let words = run("retains", |q| q.filters.min_len = 6);
        assert_eq!(words.len(), 42);
        assert!(words.iter().any(|w| w.unit.word.len() == 6));
    }

    #[test]
    fn hide_cursed() {
        assert!(names(&run("sus", |_| {})).contains(&"sus"));
        assert!(
            run("sus", |q| q.filters.hide_cursed = true)
                .iter()
                .all(|w| !w.cursed)
        );
    }

    #[test]
    fn only_cursed() {
        let expected: Vec<_> = LIST
            .solve("goonsus")
            .into_iter()
            .filter(|w| w.cursed)
            .collect();
        let words = run("goonsus", |q| q.filters.only_cursed = true);
        assert_eq!(words, expected);
        assert!(names(&words).contains(&"goon"));
        assert!(names(&words).contains(&"sus"));
    }

    #[test]
    fn must_include_counts_repeated_letters_and_ignores_case() {
        let count =
            |hand, letters: &str| run(hand, |q| q.filters.must_include = letters.to_owned()).len();
        assert_eq!(count("retains", "R s"), 118);
        assert_eq!(count("letters", "ee"), 54);
        assert_eq!(count("letters", "tt"), 20);
        assert_eq!(count("retains", "z"), 0);
    }

    #[test]
    fn repeat_rules() {
        let count = |rule| run("letters", |q| q.filters.repeats = rule).len();
        assert_eq!(count(RepeatRule::Any), 80);
        assert_eq!(count(RepeatRule::MustRepeat), 61);
        assert_eq!(count(RepeatRule::NoRepeats), 19);
    }

    #[test]
    fn minimum_scrabble_score_is_inclusive() {
        let count = |score| run("retains", |q| q.filters.min_scrabble = score).len();
        assert_eq!(count(7), 9);
        assert_eq!(count(8), 0);
    }

    #[test]
    fn filters_combine() {
        let words = run("letters", |q| {
            q.filters.min_len = 4;
            q.filters.repeats = RepeatRule::MustRepeat;
            q.filters.must_include = "s".to_owned();
        });
        assert!(!words.is_empty());
        assert!(words.iter().all(|w| {
            w.unit.word.len() >= 4 && w.letters.has_repeat() && w.unit.word.contains('s')
        }));
    }

    #[test]
    fn scrabble_sort_is_highest_first_with_no_headings() {
        let query = query("quixotcabs", |q| q.sort = Sort::Scrabble);
        let results = query.run(&LIST);
        assert!(results.rows.iter().all(|row| matches!(row, Row::Word(_))));
        let words = run("quixotcabs", |q| q.sort = Sort::Scrabble);
        assert!(words.is_sorted_by_key(|w| Reverse((w.unit.scrabble, w.unit.word.len()))));
    }

    #[test]
    fn damage_sort_puts_words_without_damage_last() {
        let words = run("retains", |q| q.sort = Sort::Damage);
        assert_eq!(
            names(&words[..4]),
            ["retinas", "ratines", "antis", "estrin"]
        );
        assert_eq!(words.len(), 283);
        assert!(words[..128].iter().all(|w| w.unit.damage.is_some()));
        assert!(words[128..].iter().all(|w| w.unit.damage.is_none()));
        // The rest keep the default order.
        assert!(words[128..].is_sorted_by_key(|w| Reverse(w.unit.word.len())));
    }
}
