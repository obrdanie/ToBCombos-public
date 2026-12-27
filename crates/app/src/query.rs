//! What the user asked for, and how it turns into a list of rows. No drawing code.

use serde::{Deserialize, Serialize};
use tob_core::{
    Effect, EffectSet, Kind, LetterCounts, MIN_WORD_LEN, Resource, Unit, Word, WordList,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Length,
    /// Longest first like `Length`, but alphabetical within each length.
    Alphabetical,
    Scrabble,
    Damage,
    DamagePerSecond,
    Range,
    Health,
    HarvestRate,
}

impl Sort {
    pub const ALL: [Self; 8] = [
        Self::Length,
        Self::Alphabetical,
        Self::Scrabble,
        Self::Damage,
        Self::DamagePerSecond,
        Self::Range,
        Self::Health,
        Self::HarvestRate,
    ];

    /// Whether words of the same length stay together, under a heading.
    pub fn is_by_length(self) -> bool {
        matches!(self, Self::Length | Self::Alphabetical)
    }

    /// The number that decides the order, highest first. The orders by length show the score.
    pub fn value(self, unit: &Unit) -> Option<f64> {
        match self {
            Self::Length | Self::Alphabetical | Self::Scrabble => Some(f64::from(unit.scrabble)),
            Self::Damage => unit.damage,
            Self::DamagePerSecond => unit.damage_per_second(),
            Self::Range => unit.range.or(unit.harvest_range),
            Self::Health => unit.health,
            Self::HarvestRate => unit.harvest_rate(),
        }
    }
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

/// A level rule about a word's first or last letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetterRule {
    #[default]
    Any,
    Vowel,
    Consonant,
}

impl LetterRule {
    fn allows(self, letter: Option<u8>) -> bool {
        // The game speaks of words with "no vowels except Y", so Y is taken to be a consonant.
        let vowel = letter.is_some_and(|letter| b"aeiou".contains(&letter));
        match self {
            Self::Any => true,
            Self::Vowel => vowel,
            Self::Consonant => !vowel,
        }
    }
}

/// What some of the game's quests ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    #[default]
    Any,
    /// The same read backwards.
    Palindrome,
    /// Begins and ends with the same letter.
    SameEnds,
    /// The same letter twice in a row.
    DoubleLetter,
}

impl Pattern {
    fn allows(self, word: &str) -> bool {
        let letters = word.as_bytes();
        match self {
            Self::Any => true,
            Self::Palindrome => letters.iter().eq(letters.iter().rev()),
            Self::SameEnds => letters.first() == letters.last(),
            Self::DoubleLetter => letters.windows(2).any(|pair| pair[0] == pair[1]),
        }
    }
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
    pub fn allows(self, kind: Kind) -> bool {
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
    pub starts_with: String,
    pub ends_with: String,
    pub first_letter: LetterRule,
    pub last_letter: LetterRule,
    pub pattern: Pattern,
    /// The word must have at least one of these. See [`Self::effects_in_use`].
    pub effects: Vec<Effect>,
    /// The word must harvest all of these. See [`Self::resources_in_use`].
    pub resources: Vec<Resource>,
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
            starts_with: String::new(),
            ends_with: String::new(),
            first_letter: LetterRule::Any,
            last_letter: LetterRule::Any,
            pattern: Pattern::Any,
            effects: Vec::new(),
            resources: Vec::new(),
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
            !self.starts_with.trim().is_empty(),
            !self.ends_with.trim().is_empty(),
            self.first_letter != usual.first_letter,
            self.last_letter != usual.last_letter,
            self.pattern != usual.pattern,
            self.effects_in_use().next().is_some(),
            !self.resources_in_use().is_empty(),
        ]
        .into_iter()
        .filter(|&used| used)
        .count()
    }

    /// Whether any of the kinds shown can have this effect.
    pub fn offers(&self, effect: Effect) -> bool {
        let mut kinds = [Kind::Tower, Kind::Harvester, Kind::Mod].into_iter();
        kinds.any(|kind| self.kinds.allows(kind) && effect.is_for(kind))
    }

    /// The chosen effects. Those that no kind shown can have are not offered in the window, so
    /// they must not hide anything either.
    pub fn effects_in_use(&self) -> impl Iterator<Item = Effect> {
        let chosen = self.effects.iter().copied();
        chosen.filter(|&effect| self.offers(effect))
    }

    /// The chosen resources, which are only offered while harvesters are shown.
    pub fn resources_in_use(&self) -> &[Resource] {
        if self.kinds.harvester {
            &self.resources
        } else {
            &[]
        }
    }

    fn allow(&self, word: &Word, wanted: &Wanted) -> bool {
        let text = word.unit.word.as_str();
        let harvests = &word.unit.harvest_resources;
        self.kinds.allows(word.unit.kind)
            && text.len() >= self.min_len
            && word.unit.scrabble >= self.min_scrabble
            && !(self.hide_cursed && word.cursed)
            && (!self.only_cursed || word.cursed)
            && wanted.letters.fits_in(&word.letters)
            && text.starts_with(&wanted.start)
            && text.ends_with(&wanted.end)
            && self.first_letter.allows(text.bytes().next())
            && self.last_letter.allows(text.bytes().next_back())
            && self.pattern.allows(text)
            && (wanted.effects.is_empty() || wanted.effects.overlaps(word.effects))
            && wanted
                .resources
                .iter()
                .all(|resource| harvests.iter().any(|name| name == resource.name()))
            && match self.repeats {
                RepeatRule::Any => true,
                RepeatRule::NoRepeats => !word.letters.has_repeat(),
                RepeatRule::MustRepeat => word.letters.has_repeat(),
            }
    }
}

/// The filters that need some work first, done once for all words.
struct Wanted<'a> {
    letters: LetterCounts,
    start: String,
    end: String,
    effects: EffectSet,
    resources: &'a [Resource],
}

impl<'a> Wanted<'a> {
    fn new(filters: &'a Filters) -> Self {
        // Like the hand, these ignore case and anything that is not a letter.
        let letters = |text: &str| -> String {
            let letters = text.chars().filter(char::is_ascii_alphabetic);
            letters.map(|c| c.to_ascii_lowercase()).collect()
        };
        Self {
            letters: LetterCounts::new(&filters.must_include),
            start: letters(&filters.starts_with),
            end: letters(&filters.ends_with),
            effects: filters.effects_in_use().collect(),
            resources: filters.resources_in_use(),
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

/// What one more letter in the hand would add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gain {
    pub letter: char,
    /// How many more words there would be.
    pub words: usize,
    /// The longest of those, as a position in [`WordList::words`].
    pub longest: usize,
}

impl Query {
    /// The letters that would add words, with those that add the most first.
    pub fn gains(&self, list: &WordList) -> Vec<Gain> {
        let wanted = Wanted::new(&self.filters);
        let mut gains: [Option<Gain>; 26] = [None; 26];
        for (index, word, letter) in list.one_letter_away(&self.hand) {
            if self.filters.allow(word, &wanted) {
                // The words come longest first.
                let gain = gains[letter as usize - 'A' as usize].get_or_insert(Gain {
                    letter,
                    words: 0,
                    longest: index,
                });
                gain.words += 1;
            }
        }
        let mut gains: Vec<_> = gains.into_iter().flatten().collect();
        gains.sort_by_key(|gain| std::cmp::Reverse(gain.words));
        gains
    }

    pub fn run(&self, list: &WordList) -> Results {
        let wanted = Wanted::new(&self.filters);
        let mut spellable = 0;
        let mut found: Vec<usize> = list
            .matches(&self.hand)
            .inspect(|_| spellable += 1)
            .filter(|(_, word)| self.filters.allow(word, &wanted))
            .map(|(index, _)| index)
            .collect();

        // `found` is in the default order. The sorts are stable, so ties stay in that order.
        let words = list.words();
        match self.sort {
            Sort::Length => {}
            Sort::Alphabetical => {
                // The default order already keeps the lengths apart.
                let text = |i: usize| words[i].unit.word.as_str();
                for group in found.chunk_by_mut(|&a, &b| text(a).len() == text(b).len()) {
                    group.sort_unstable_by_key(|&i| text(i));
                }
            }
            sort => {
                let value = |i: usize| sort.value(&words[i].unit).unwrap_or(f64::NEG_INFINITY);
                found.sort_by(|&a, &b| value(b).total_cmp(&value(a)));
            }
        }

        Results {
            shown: found.len(),
            spellable,
            rows: if self.sort.is_by_length() {
                group_by_length(&found, words)
            } else {
                // The other orders mix lengths, so length headings would make no sense.
                found.into_iter().map(Row::Word).collect()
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
    use std::cmp::Reverse;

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

    /// Has every length, repeats and palindromes.
    const MIXED: &str = "letterssaio";

    #[test]
    fn effects_need_only_one_of_those_chosen() {
        let count = |hand, effects: &[Effect]| {
            let words = run(hand, |q| q.filters.effects = effects.to_vec());
            words.len()
        };
        assert_eq!(count("retains", &[Effect::Splash]), 12);
        assert_eq!(count("retains", &[Effect::Slow, Effect::Crit]), 44);
        assert_eq!(count("retains", &[Effect::Damage]), 4);
        assert_eq!(count("retains", &[Effect::HarvestAura]), 7);
        assert_eq!(count(MIXED, &[Effect::Splash]), 65);
        assert_eq!(count(MIXED, &[Effect::Slow, Effect::Crit]), 178);

        let mods = run("retains", |q| {
            q.filters.effects = vec![Effect::Splash];
            q.filters.kinds.tower = false;
        });
        assert_eq!(names(&mods), ["train", "airt"]);
    }

    #[test]
    fn harvesters_need_all_resources_chosen() {
        let count = |hand, resources: &[Resource]| {
            let words = run(hand, |q| q.filters.resources = resources.to_vec());
            assert!(words.iter().all(|w| w.unit.kind == Kind::Harvester));
            words.len()
        };
        for (hand, ore, both, crystal, all) in
            [("retains", 38, 11, 34, 7), (MIXED, 115, 33, 121, 14)]
        {
            assert_eq!(count(hand, &[Resource::Ore]), ore);
            assert_eq!(count(hand, &[Resource::Ore, Resource::Wood]), both);
            assert_eq!(count(hand, &[Resource::Crystal]), crystal);
            assert_eq!(count(hand, &Resource::ALL), all);
        }
    }

    #[test]
    fn choices_for_kinds_that_are_hidden_do_nothing() {
        let towers = |q: &mut Query| {
            q.filters.kinds.harvester = false;
            q.filters.kinds.mods = false;
        };
        let words = run("retains", |q| {
            towers(q);
            q.filters.resources = vec![Resource::Ore];
            q.filters.effects = vec![Effect::HarvestAura, Effect::Damage];
            assert_eq!(q.filters.in_use(), 0);
        });
        assert_eq!(words, run("retains", towers));
    }

    #[test]
    fn starts_and_ends_ignore_case_and_spaces() {
        let start = |text: &str| run(MIXED, |q| q.filters.starts_with = text.to_owned()).len();
        let end = |text: &str| run(MIXED, |q| q.filters.ends_with = text.to_owned()).len();
        assert_eq!(start(" S t"), 83);
        assert_eq!(end("s"), 495);
        assert_eq!(end("ES"), 169);
        assert_eq!(start("?"), 1074);
    }

    #[test]
    fn first_and_last_letter_rules() {
        let count = |first, last| {
            let words = run(MIXED, |q| {
                q.filters.first_letter = first;
                q.filters.last_letter = last;
            });
            words.len()
        };
        use LetterRule::{Any, Consonant, Vowel};
        assert_eq!(count(Vowel, Any), 250);
        assert_eq!(count(Consonant, Any), 1074 - 250);
        assert_eq!(count(Any, Vowel), 270);
        assert_eq!(count(Any, Consonant), 1074 - 270);
        assert_eq!(count(Vowel, Vowel) + count(Vowel, Consonant), 250);
        // Y is not a vowel.
        let words = run("yes", |q| q.filters.first_letter = Vowel);
        assert!(!names(&words).contains(&"yes"));
    }

    #[test]
    fn one_more_letter_adds_as_many_words_as_a_search_with_it() {
        type Change = fn(&mut Query);
        let changes: [Change; 3] = [
            |_| {},
            |q| q.filters.kinds.mods = false,
            |q| {
                q.filters.min_len = 5;
                q.filters.ends_with = "s".to_owned();
            },
        ];
        for hand in ["bdgorstu", "retains", MIXED, "zq", ""] {
            for change in changes {
                let before = run(hand, change).len();
                let gains = query(hand, change).gains(&LIST);
                assert!(gains.is_sorted_by_key(|gain| Reverse(gain.words)));
                for letter in 'A'..='Z' {
                    let after = run(&format!("{hand}{letter}"), change);
                    let gain = gains.iter().find(|gain| gain.letter == letter);
                    assert_eq!(gain.map_or(0, |gain| gain.words), after.len() - before);
                    if let Some(gain) = gain {
                        let longest = &LIST.words()[gain.longest];
                        let old = run(hand, change);
                        assert_eq!(after.iter().find(|w| !old.contains(w)), Some(&longest));
                    }
                }
            }
        }
        let gains = query("bdgorstu", |_| {}).gains(&LIST);
        assert_eq!((gains[0].letter, gains[0].words), ('E', 305));
    }

    #[test]
    fn quest_patterns() {
        let words = |pattern| run(MIXED, |q| q.filters.pattern = pattern);
        let palindromes = words(Pattern::Palindrome);
        assert_eq!(palindromes.len(), 13);
        assert_eq!(names(&palindromes[..2]), ["seres", "stats"]);
        assert_eq!(words(Pattern::SameEnds).len(), 159);
        assert_eq!(words(Pattern::DoubleLetter).len(), 139);
    }

    #[test]
    fn alphabetical_sort_keeps_the_lengths_apart() {
        let words = run("retains", |q| q.sort = Sort::Alphabetical);
        assert_eq!(
            names(&words[..11]),
            [
                "anestri", "antsier", "nastier", "ratines", "retains", "retinas", "retsina",
                "stainer", "stearin", "airest", "antres"
            ]
        );
        assert!(words.is_sorted_by_key(|w| (Reverse(w.unit.word.len()), &w.unit.word)));
        let by_length = query("retains", |_| {}).run(&LIST).rows;
        let results = query("retains", |q| q.sort = Sort::Alphabetical).run(&LIST);
        assert_eq!(results.rows[0], by_length[0]);
        assert_eq!(results.rows[10], by_length[10]);
    }

    #[test]
    fn sorts_by_a_stat_are_highest_first() {
        for (sort, with, first) in [
            (Sort::DamagePerSecond, 128, ["ratines", "retinas", "antis"]),
            (Sort::Range, 208, ["retina", "triens", "tians"]),
            (Sort::Health, 208, ["strain", "inset", "resit"]),
            (Sort::HarvestRate, 80, ["seitan", "striae", "anise"]),
        ] {
            let words = run("retains", |q| q.sort = sort);
            assert_eq!(names(&words[..3]), first, "{sort:?}");
            assert!(words[..with].iter().all(|w| sort.value(&w.unit).is_some()));
            assert!(words[with..].iter().all(|w| sort.value(&w.unit).is_none()));
        }
    }

    /// Run with `cargo test --release -p tob-app -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn search_times() {
        let time = |name: &str, change: &dyn Fn(&mut Query)| {
            // A full rack of two rows.
            let query = query("abcdefghijklmnopqrstuvwxyzaeiorstn", change);
            let mut times: Vec<_> = (0..15)
                .map(|_| {
                    let start = std::time::Instant::now();
                    std::hint::black_box(query.run(&LIST));
                    start.elapsed()
                })
                .collect();
            times.sort();
            println!("{name}: median {:.1?}, worst {:.1?}", times[7], times[14]);
        };
        let hand = "abcdefghijklmnopqrstuvwxyzaeiorstn";
        // Loads the words first.
        assert!(!LIST.words().is_empty());
        let start = std::time::Instant::now();
        std::hint::black_box(query(hand, |_| {}).gains(&LIST));
        println!("One more letter: {:.1?}", start.elapsed());
        for sort in Sort::ALL {
            time(&format!("{sort:?}"), &|q| q.sort = sort);
        }
        time("Effect", &|q| q.filters.effects = vec![Effect::Splash]);
        time("Resource", &|q| q.filters.resources = vec![Resource::Ore]);
        time("Palindrome", &|q| q.filters.pattern = Pattern::Palindrome);
        time("Starts with", &|q| q.filters.starts_with = "re".to_owned());
    }
}
