//! The app's state and the rules for changing it. No drawing code.

use tob_core::{LetterCounts, Word, WordList};

use crate::loader::{LoadFailure, LoadResult};
use crate::query::{Query, Results};
use crate::scan::Letter;

/// Stands for a letter that was not read for certain. Searches ignore it.
pub const UNSURE: char = '?';

enum Data {
    Loading,
    Failed(LoadFailure),
    Ready(WordList),
}

/// What the results area should show.
#[derive(Debug, PartialEq)]
pub enum View<'a> {
    Loading,
    Failed(&'a LoadFailure),
    /// No letters have been entered.
    NoLetters,
    /// The letters spell nothing.
    NoWords,
    /// The letters spell something, but the filters hide all of it.
    AllFiltered,
    Results,
}

pub struct State {
    data: Data,
    /// Edited directly by the UI, which then calls [`Self::refresh`].
    pub query: Query,
    /// The query that `results` belongs to.
    answered: Option<Query>,
    results: Results,
    selected: Option<usize>,
    /// The likely letters for each [`UNSURE`] in the hand, in order.
    unsure: Vec<Vec<char>>,
    /// The words taken out of the hand since it was last scanned or edited, oldest first.
    played: Vec<Played>,
}

/// A word taken out of the hand, and the hand before that.
struct Played {
    word: String,
    hand: String,
    unsure: Vec<Vec<char>>,
}

impl State {
    pub fn new() -> Self {
        Self {
            data: Data::Loading,
            query: Query::default(),
            answered: None,
            results: Results::default(),
            selected: None,
            unsure: Vec::new(),
            played: Vec::new(),
        }
    }

    /// Shows letters read from the game.
    pub fn set_hand(&mut self, hand: &[Letter]) {
        self.played.clear();
        self.unsure.clear();
        self.query.hand.clear();
        for letter in hand {
            match letter {
                Letter::Sure(letter) => self.query.hand.push(*letter),
                Letter::Unsure(guesses) => {
                    self.query.hand.push(UNSURE);
                    self.unsure.push(guesses.clone());
                }
            }
        }
    }

    /// Call after the user edits the hand.
    pub fn hand_edited(&mut self) {
        // Undoing would also throw away the edit.
        self.played.clear();
        // Once one is gone, it is not known which guesses belong to the others.
        if self.query.hand.matches(UNSURE).count() != self.unsure.len() {
            self.unsure.clear();
        }
    }

    /// The likely letters for each uncertain one, in order.
    pub fn unsure(&self) -> &[Vec<char>] {
        &self.unsure
    }

    /// Replaces one uncertain letter, counted from 0.
    pub fn settle(&mut self, index: usize, letter: char) {
        let place = self.query.hand.match_indices(UNSURE).nth(index);
        if let Some((at, mark)) = place
            && index < self.unsure.len()
        {
            let end = at + mark.len();
            self.query
                .hand
                .replace_range(at..end, letter.encode_utf8(&mut [0; 4]));
            self.unsure.remove(index);
            self.played.clear();
        }
    }

    /// Takes the selected word's letters out of the hand.
    pub fn play_selected(&mut self) {
        let Some(word) = self.selected_word() else {
            return;
        };
        let word = word.unit.word.clone();
        let hand = &self.query.hand;
        let used = letters_used(hand, &word);
        let left = hand.chars().zip(used).filter(|(_, used)| !used);
        let left = left.map(|(letter, _)| letter).collect();
        self.played.push(Played {
            word,
            hand: std::mem::replace(&mut self.query.hand, left),
            unsure: self.unsure.clone(),
        });
    }

    /// The word that [`Self::undo_play`] would put back.
    pub fn last_played(&self) -> Option<&str> {
        self.played.last().map(|played| played.word.as_str())
    }

    /// Gives back the hand from before the last word was played.
    pub fn undo_play(&mut self) {
        if let Some(played) = self.played.pop() {
            self.query.hand = played.hand;
            self.unsure = played.unsure;
        }
    }

    pub fn start_loading(&mut self) {
        self.data = Data::Loading;
        self.answered = None;
        self.results = Results::default();
        self.selected = None;
    }

    pub fn finish_loading(&mut self, result: LoadResult) {
        self.data = match result {
            Ok(list) => Data::Ready(list),
            Err(failure) => Data::Failed(failure),
        };
        self.refresh();
    }

    /// Searches again if the query changed. Returns whether the results were replaced.
    pub fn refresh(&mut self) -> bool {
        let Data::Ready(list) = &self.data else {
            return false;
        };
        if self.answered.as_ref() == Some(&self.query) {
            return false;
        }
        self.results = self.query.run(list);
        self.answered = Some(self.query.clone());
        // Keep the selection only while its word is still listed.
        self.selected = self
            .selected
            .filter(|&i| self.results.rows.contains(&crate::query::Row::Word(i)));
        true
    }

    pub fn view(&self) -> View<'_> {
        match &self.data {
            Data::Loading => View::Loading,
            Data::Failed(failure) => View::Failed(failure),
            Data::Ready(_) if self.letter_count() == 0 => View::NoLetters,
            Data::Ready(_) if self.results.spellable == 0 => View::NoWords,
            Data::Ready(_) if self.results.shown == 0 => View::AllFiltered,
            Data::Ready(_) => View::Results,
        }
    }

    pub fn results(&self) -> &Results {
        &self.results
    }

    /// Every loaded word, which [`Row::Word`](crate::query::Row::Word) indexes into.
    pub fn words(&self) -> &[Word] {
        match &self.data {
            Data::Ready(list) => list.words(),
            Data::Loading | Data::Failed(_) => &[],
        }
    }

    /// How many usable letters are in the hand.
    pub fn letter_count(&self) -> usize {
        LetterCounts::new(&self.query.hand).total()
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_word(&self) -> Option<&Word> {
        self.words().get(self.selected?)
    }

    /// Selects a word, or clears the selection if it is already selected.
    pub fn toggle_selected(&mut self, index: usize) {
        self.selected = (self.selected != Some(index)).then_some(index);
    }
}

/// Which letters of the hand spell `word`.
pub fn letters_used(hand: &str, word: &str) -> Vec<bool> {
    let mut wanted: Vec<char> = word.chars().map(|c| c.to_ascii_uppercase()).collect();
    hand.chars()
        .map(|letter| {
            let letter = letter.to_ascii_uppercase();
            let found = wanted.iter().position(|&c| c == letter);
            found.map(|at| wanted.swap_remove(at)).is_some()
        })
        .collect()
}

#[cfg(test)]
pub mod tests {
    use std::path::Path;
    use std::sync::LazyLock;

    use super::*;
    use crate::query::Row;

    /// The game's real words, loaded once for all tests.
    pub static LIST: LazyLock<WordList> = LazyLock::new(|| {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../words");
        WordList::load(&folder).expect("the repo's words folder should have the game's word files")
    });

    pub fn ready(hand: &str) -> State {
        let mut state = State::new();
        state.query.hand = hand.to_owned();
        state.finish_loading(Ok(LIST.clone()));
        state
    }

    #[test]
    fn letters_typed_while_loading_are_used_once_loaded() {
        let mut state = State::new();
        state.query.hand = "retains".to_owned();
        assert!(!state.refresh());
        assert_eq!(state.view(), View::Loading);

        state.finish_loading(Ok(LIST.clone()));
        assert_eq!(state.view(), View::Results);
        assert_eq!(state.results().shown, 283);
    }

    #[test]
    fn uncertain_letters_count_only_once_settled() {
        let mut state = ready("");
        let unsure = |guesses: &str| Letter::Unsure(guesses.chars().collect());
        state.set_hand(&[
            Letter::Sure('C'),
            unsure("AO"),
            Letter::Sure('T'),
            unsure("SZ"),
        ]);
        state.refresh();
        assert_eq!(state.query.hand, "C?T?");
        assert_eq!(state.letter_count(), 2);

        state.settle(1, 'S');
        assert_eq!(state.query.hand, "C?TS");
        assert_eq!(state.unsure(), [vec!['A', 'O']]);
        state.settle(0, 'A');
        assert_eq!(state.query.hand, "CATS");
        assert!(state.unsure().is_empty());
        state.settle(0, 'X');
        assert_eq!(state.query.hand, "CATS");
    }

    #[test]
    fn typing_over_an_uncertain_letter_drops_the_guesses() {
        let mut state = ready("");
        state.set_hand(&[Letter::Sure('C'), Letter::Unsure(vec!['O', 'Q'])]);
        state.query.hand.push('T');
        state.hand_edited();
        assert_eq!(state.unsure().len(), 1);
        state.query.hand = "COT".to_owned();
        state.hand_edited();
        assert!(state.unsure().is_empty());
    }

    #[test]
    fn a_failed_load_can_be_retried() {
        let mut state = State::new();
        let failure = LoadFailure::Unusable("bad file".to_owned());
        state.finish_loading(Err(failure.clone()));
        assert_eq!(state.view(), View::Failed(&failure));
        state.start_loading();
        assert_eq!(state.view(), View::Loading);
    }

    #[test]
    fn empty_views_say_why() {
        assert_eq!(ready("").view(), View::NoLetters);
        assert_eq!(ready("1 2!").view(), View::NoLetters);
        assert_eq!(ready("zq").view(), View::NoWords);

        let mut state = ready("retains");
        state.query.filters.min_len = 8;
        assert!(state.refresh());
        assert_eq!(state.view(), View::AllFiltered);
    }

    #[test]
    fn refresh_only_searches_when_something_changed() {
        let mut state = ready("retains");
        assert!(!state.refresh());
        state.query.hand.push('x');
        assert!(state.refresh());
        assert!(!state.refresh());
    }

    #[test]
    fn selection_lasts_while_the_word_is_listed() {
        let mut state = ready("retains");
        let Row::Word(first) = state.results().rows[1] else {
            panic!("a word should follow the heading");
        };
        state.toggle_selected(first);
        let word = state.selected_word().unwrap().unit.word.clone();
        assert_eq!(word.len(), 7);

        state.query.hand.push('x');
        state.refresh();
        assert_eq!(state.selected(), Some(first));

        state.query.hand = "cat".to_owned();
        state.refresh();
        assert_eq!(state.selected(), None);
    }

    #[test]
    fn selecting_twice_clears() {
        let mut state = ready("cat");
        state.toggle_selected(5);
        state.toggle_selected(5);
        assert_eq!(state.selected(), None);
    }

    #[test]
    fn a_word_uses_each_letter_of_the_hand_once() {
        let used = |hand, word| -> String {
            let used = letters_used(hand, word);
            used.iter().map(|&u| if u { 'x' } else { '.' }).collect()
        };
        assert_eq!(used("RETAINS", "tar"), "x.xx...");
        assert_eq!(used("goonso", "goon"), "xxxx..");
        assert_eq!(used("C?T", "cat"), "x.x");
        assert_eq!(used("", "cat"), "");
    }

    /// Selects a word by its text, which must be listed.
    fn select(state: &mut State, word: &str) {
        let index = state.words().iter().position(|w| w.unit.word == word);
        let index = index.expect("the word should exist");
        assert!(state.results().rows.contains(&Row::Word(index)));
        state.toggle_selected(index);
    }

    #[test]
    fn playing_words_and_undoing_gives_back_the_same_hand() {
        let mut state = ready("");
        let unsure = Letter::Unsure(vec!['O', 'Q']);
        let mut hand: Vec<_> = "RETAINSCAT".chars().map(Letter::Sure).collect();
        hand.insert(3, unsure);
        state.set_hand(&hand);
        state.refresh();
        let before = state.results().clone();

        select(&mut state, "retains");
        state.play_selected();
        state.refresh();
        // The first of each letter is taken, and an uncertain one never is.
        assert_eq!(state.query.hand, "?CAT");
        assert_eq!(state.last_played(), Some("retains"));
        // The word is not listed any more.
        assert_eq!(state.selected(), None);

        select(&mut state, "cat");
        state.play_selected();
        state.refresh();
        assert_eq!(state.query.hand, "?");
        assert_eq!(state.view(), View::NoLetters);

        state.undo_play();
        assert_eq!(state.query.hand, "?CAT");
        state.undo_play();
        state.refresh();
        assert_eq!(state.query.hand, "RET?AINSCAT");
        assert_eq!(state.unsure(), [vec!['O', 'Q']]);
        assert_eq!(*state.results(), before);
        assert_eq!(state.last_played(), None);
        state.undo_play();
        assert_eq!(state.query.hand, "RET?AINSCAT");
    }

    #[test]
    fn a_typed_hand_comes_back_exactly_as_it_was() {
        let mut state = ready(" re-TaIns  x");
        select(&mut state, "retains");
        state.play_selected();
        state.refresh();
        assert_eq!(state.letter_count(), 1);
        state.undo_play();
        assert_eq!(state.query.hand, " re-TaIns  x");
    }

    #[test]
    fn a_scan_or_an_edit_ends_the_undo() {
        let play = || {
            let mut state = ready("retainscat");
            select(&mut state, "cat");
            state.play_selected();
            assert!(state.last_played().is_some());
            state
        };
        let mut state = play();
        state.set_hand(&[Letter::Sure('A')]);
        assert_eq!(state.last_played(), None);
        let mut state = play();
        state.query.hand.push('x');
        state.hand_edited();
        assert_eq!(state.last_played(), None);
    }
}
