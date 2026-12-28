//! The app's state and the rules for changing it. No drawing code.

use std::sync::Arc;

use tob_core::{Combo, ComboOrder, Kind, LetterCounts, MAX_COMBO_LETTERS, Word, WordList};

use crate::combos::{Progress, Search, Task};
use crate::loader::{LoadFailure, LoadResult};
use crate::query::{Filters, Found, Gain, Query, Results, Row, Sort};
use crate::scan::Letter;

/// Stands for a letter that was not read for certain. Searches ignore it.
pub const UNSURE: char = '?';

enum Data {
    Loading,
    Failed(LoadFailure),
    Ready(Arc<WordList>),
}

/// What the results area should show.
#[derive(Debug, PartialEq)]
pub enum View<'a> {
    Loading,
    Failed(&'a LoadFailure),
    /// No letters have been entered.
    NoLetters,
    /// The letters spell nothing, or no word has the text that is looked up.
    NoWords,
    /// There are words, but the filters hide all of them.
    AllFiltered,
    Results,
}

/// The mods that match the selected tower or harvester, each in the game's order.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MatchingMods {
    /// The hand can spell these from the letters left after the building itself.
    pub with_building: Vec<usize>,
    /// The hand can spell these only if the building does not need its letters any more.
    pub once_built: Vec<usize>,
    /// The hand cannot spell these.
    pub others: Vec<usize>,
}

/// What is listed. All but the last are about the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Words,
    /// Sets of words that use up the hand.
    Combos,
    /// What one more letter would add.
    Letters,
    /// Any word of the game, whatever is in the hand.
    LookUp,
}

pub struct State {
    data: Data,
    pub tab: Tab,
    pub combo_order: ComboOrder,
    /// The word that all combos must have.
    with: Option<usize>,
    /// The search for combos, and the word and order it is for. It is always for `answered`.
    combos: Option<(Option<usize>, ComboOrder, Search)>,
    /// For `answered`, once asked for.
    gains: Option<Vec<Gain>>,
    /// Edited directly by the UI, which then calls [`Self::refresh`].
    pub query: Query,
    /// The query that `results` belongs to.
    answered: Option<Query>,
    results: Results,
    /// The word selected among those for the hand. See [`Self::selected`].
    selected: Option<usize>,
    /// The text to look up. Edited directly by the UI.
    pub look_up: String,
    /// What looking it up gave, and the text, filters and order that is for.
    found: Found,
    found_for: Option<(String, Filters, Sort)>,
    /// The word selected among those looked up, which the hand may not be able to spell.
    selected_found: Option<usize>,
    /// The listed words that have the same letters as the selected one.
    same_letters: Vec<usize>,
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
            tab: Tab::default(),
            combo_order: ComboOrder::default(),
            with: None,
            combos: None,
            gains: None,
            query: Query::default(),
            answered: None,
            results: Results::default(),
            selected: None,
            look_up: String::new(),
            found: Found::default(),
            found_for: None,
            selected_found: None,
            same_letters: Vec::new(),
            unsure: Vec::new(),
            played: Vec::new(),
        }
    }

    /// Shows letters read from the game.
    pub fn set_hand(&mut self, hand: &[Letter]) {
        self.played.clear();
        self.unsure.clear();
        self.with = None;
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

    /// Takes the selected word's letters out of the hand, if they are all in it.
    pub fn play_selected(&mut self) {
        let Some(word) = self.selected_word() else {
            return;
        };
        if !word.letters.fits_in(&self.hand_letters()) {
            return;
        }
        let word = word.unit.word.clone();
        if self.with == self.selected() {
            self.with = None;
        }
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
        self.found = Found::default();
        self.found_for = None;
        self.selected_found = None;
        self.same_letters.clear();
        self.with = None;
        self.combos = None;
        self.gains = None;
    }

    pub fn finish_loading(&mut self, result: LoadResult) {
        self.data = match result {
            Ok(list) => Data::Ready(Arc::new(list)),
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
        let listed = |&i: &usize| self.results.rows.contains(&Row::Word(i));
        self.selected = self.selected.filter(listed);
        self.with = self.with.filter(listed);
        self.find_same_letters();
        // This also cancels a search for the old letters.
        self.combos = None;
        self.gains = None;
        true
    }

    /// Finds what the current tab shows. Call after [`Self::refresh`]. Returns whether a new search
    /// for combos began, or other words were looked up. `on_change` runs on another thread when it has found something.
    pub fn prepare(&mut self, on_change: impl Fn() + Send + 'static) -> bool {
        let Data::Ready(list) = &self.data else {
            return false;
        };
        match self.tab {
            Tab::Words => {}
            Tab::Letters => {
                self.gains.get_or_insert_with(|| self.query.gains(list));
            }
            Tab::LookUp => {
                let (filters, sort) = (&self.query.filters, self.query.sort);
                let current = self.found_for.as_ref();
                if current.is_some_and(|(text, old_filters, old_sort)| {
                    (text, old_filters, *old_sort) == (&self.look_up, filters, sort)
                }) {
                    return false;
                }
                self.found_for = Some((self.look_up.clone(), filters.clone(), sort));
                self.found = self.query.look_up(&self.look_up, list);
                let listed = |&i: &usize| self.found.results.rows.contains(&Row::Word(i));
                self.selected_found = self.selected_found.filter(listed);
                return true;
            }
            Tab::Combos => {
                let wanted = (self.with, self.combo_order);
                let current = self.combos.as_ref();
                let is_current = current.is_some_and(|(with, order, _)| (*with, *order) == wanted);
                if is_current || self.too_long_for_combos() || self.results.shown == 0 {
                    return false;
                }
                let task = Task {
                    list: list.clone(),
                    usable: listed_words(&self.results).collect(),
                    hand: self.hand_letters(),
                    with: self.with,
                    order: self.combo_order,
                };
                self.combos = Some((wanted.0, wanted.1, Search::start(task, on_change)));
                return true;
            }
        }
        false
    }

    /// Whether there are more letters than any rack has, which would take too long.
    pub fn too_long_for_combos(&self) -> bool {
        self.letter_count() > MAX_COMBO_LETTERS
    }

    /// The best combos so far, and whether that is all.
    pub fn combos(&self) -> (Arc<Vec<Combo>>, Progress) {
        match &self.combos {
            Some((_, _, search)) => search.found(),
            None => (Arc::default(), Progress::Searching),
        }
    }

    /// Whether the search is so young that it is not worth mentioning.
    pub fn combos_just_began(&self) -> bool {
        let search = self.combos.as_ref();
        search.is_none_or(|(_, _, search)| search.age().as_millis() < 150)
    }

    /// The word that all combos must have.
    pub fn combos_with(&self) -> Option<usize> {
        self.with
    }

    pub fn set_combos_with(&mut self, word: Option<usize>) {
        self.with = word;
    }

    /// Shows the combos that have the selected word.
    pub fn combine_selected(&mut self) {
        self.selected = self.selected();
        self.with = self.selected;
        self.tab = Tab::Combos;
        self.find_same_letters();
    }

    /// What was looked up last.
    pub fn found(&self) -> &Found {
        &self.found
    }

    /// The letters that would add words, best first.
    pub fn gains(&self) -> &[Gain] {
        self.gains.as_deref().unwrap_or_default()
    }

    /// The listed words that have the same letters as the selected one.
    pub fn same_letters(&self) -> &[usize] {
        &self.same_letters
    }

    fn find_same_letters(&mut self) {
        let same = match (&self.data, self.selected) {
            (Data::Ready(list), Some(selected)) => {
                let words = list.words();
                let letters = &words[selected].letters;
                listed_words(&self.results)
                    .filter(|&i| i != selected && words[i].letters == *letters)
                    .collect()
            }
            _ => Vec::new(),
        };
        self.same_letters = same;
    }

    /// Why there is or is not something to list, for the current tab.
    pub fn view(&self) -> View<'_> {
        let results = self.results();
        match &self.data {
            Data::Loading => View::Loading,
            Data::Failed(failure) => View::Failed(failure),
            Data::Ready(_) if self.tab != Tab::LookUp && self.letter_count() == 0 => {
                View::NoLetters
            }
            Data::Ready(_) if results.total == 0 => View::NoWords,
            Data::Ready(_) if results.shown == 0 => View::AllFiltered,
            Data::Ready(_) => View::Results,
        }
    }

    /// The words for the hand, or those looked up while that tab is shown.
    pub fn results(&self) -> &Results {
        match self.tab {
            Tab::LookUp => &self.found.results,
            _ => &self.results,
        }
    }

    /// Every loaded word, which [`Row::Word`](crate::query::Row::Word) indexes into.
    pub fn words(&self) -> &[Word] {
        match &self.data {
            Data::Ready(list) => list.words(),
            Data::Loading | Data::Failed(_) => &[],
        }
    }

    /// The usable letters in the hand.
    pub fn hand_letters(&self) -> LetterCounts {
        LetterCounts::new(&self.query.hand)
    }

    /// How many usable letters are in the hand.
    pub fn letter_count(&self) -> usize {
        self.hand_letters().total()
    }

    /// The selected word. The look-up tab has its own.
    pub fn selected(&self) -> Option<usize> {
        match self.tab {
            Tab::LookUp => self.selected_found,
            _ => self.selected,
        }
    }

    pub fn selected_word(&self) -> Option<&Word> {
        self.words().get(self.selected()?)
    }

    /// The mods that match the selected word. `None` if it is a mod itself.
    pub fn matching_mods(&self) -> Option<MatchingMods> {
        let (Data::Ready(list), Some(building)) = (&self.data, self.selected()) else {
            return None;
        };
        let words = list.words();
        let word = words.get(building).filter(|w| w.unit.kind != Kind::Mod)?;
        let hand = self.hand_letters();
        let can_build = word.letters.fits_in(&hand);
        let left = hand.minus(&word.letters);
        let mut found = MatchingMods::default();
        for index in list.matching_mods(building) {
            let letters = &words[index].letters;
            let group = if can_build && letters.fits_in(&left) {
                &mut found.with_building
            } else if letters.fits_in(&hand) {
                &mut found.once_built
            } else {
                &mut found.others
            };
            group.push(index);
        }
        Some(found)
    }

    /// Selects a word, or clears the selection if it is already selected.
    pub fn toggle_selected(&mut self, index: usize) {
        let selected = (self.selected() != Some(index)).then_some(index);
        if self.tab == Tab::LookUp {
            self.selected_found = selected;
            return;
        }
        self.selected = selected;
        self.find_same_letters();
    }
}

fn listed_words(results: &Results) -> impl Iterator<Item = usize> {
    results.rows.iter().filter_map(|row| match row {
        Row::Word(index) => Some(*index),
        Row::Header { .. } => None,
    })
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

    /// The game's real words, loaded once for all tests.
    pub static LIST: LazyLock<WordList> = LazyLock::new(|| {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game-data");
        let list = WordList::load(&folder);
        let mut list = list.expect("the repo's game-data folder should have the game's word files");
        crate::loader::set_matching_mods(&mut list);
        list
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

    /// Waits for the search to end and gives the words of each combo with the letters left over.
    pub fn all_combos(state: &mut State) -> Vec<(Vec<String>, String)> {
        state.tab = Tab::Combos;
        state.refresh();
        state.prepare(|| {});
        while state.combos().1 == Progress::Searching {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let word = |index: usize| state.words()[index].unit.word.clone();
        let combos = state.combos().0;
        let combos = combos.iter().map(|combo| {
            let words = combo.words.iter().map(|w| word(w.word)).collect();
            (words, combo.left.text())
        });
        combos.collect()
    }

    #[test]
    fn combos_follow_the_filters_and_the_order() {
        let mut state = ready("pirebsaknate");
        assert!(all_combos(&mut state)[0].1.is_empty());
        assert_eq!(state.combos().1, Progress::Certain);

        state.query.filters.kinds.harvester = false;
        state.query.filters.kinds.mods = false;
        let combos = all_combos(&mut state);
        let towers = |name: &String| {
            let word = LIST.words().iter().find(|w| w.unit.word == *name);
            word.unwrap().unit.kind == tob_core::Kind::Tower
        };
        assert!(combos.iter().flat_map(|combo| &combo.0).all(towers));

        // Nothing new is searched until something changes.
        assert!(!state.prepare(|| {}));
        state.combo_order = ComboOrder::LongestWords;
        assert!(state.prepare(|| {}));
        // The sort of the word list makes no difference.
        let longest = all_combos(&mut state);
        state.query.sort = crate::query::Sort::Damage;
        assert_eq!(all_combos(&mut state), longest);
    }

    #[test]
    fn combos_with_a_word_use_the_letters_that_remain() {
        let mut state = ready("retainscatx");
        select(&mut state, "retains");
        state.set_combos_with(state.selected());
        let with = all_combos(&mut state);
        assert!(with.iter().all(|combo| combo.0[0] == "retains"));
        // The others with the same letters are counted, but not used again.
        assert_eq!(state.combos().0[0].words[0].others, 8);
        assert!(
            with.iter()
                .any(|combo| combo.0 == ["retains", "act"] && combo.1 == "X")
        );

        // Playing it leaves the same combos, without the word.
        state.play_selected();
        let after = all_combos(&mut state);
        assert_eq!(state.combos_with(), None);
        let rest = with
            .into_iter()
            .map(|(words, left)| (words[1..].to_vec(), left));
        assert_eq!(rest.collect::<Vec<_>>(), after);

        // A word that uses the whole hand is a combo by itself.
        let mut state = ready("cat");
        select(&mut state, "cat");
        state.set_combos_with(state.selected());
        assert_eq!(
            all_combos(&mut state),
            [(vec!["cat".to_owned()], String::new())]
        );
    }

    #[test]
    fn a_word_is_no_longer_required_once_it_cannot_be_used() {
        let with_cat = || {
            let mut state = ready("catdog");
            select(&mut state, "cat");
            state.set_combos_with(state.selected());
            state
        };
        let mut state = with_cat();
        state.query.filters.min_len = 4;
        state.refresh();
        assert_eq!(state.combos_with(), None);
        let mut state = with_cat();
        state.set_hand(&"CATS".chars().map(Letter::Sure).collect::<Vec<_>>());
        assert_eq!(state.combos_with(), None);
    }

    #[test]
    fn a_new_hand_or_filter_cancels_the_search_for_combos() {
        let mut state = ready("vgneoxtrhagumtiltsojrvysotabmdqanb");
        state.tab = Tab::Combos;
        for change in [
            (|state: &mut State| state.query.filters.min_len = 4) as fn(&mut State),
            |state| state.set_hand(&[Letter::Sure('A')]),
        ] {
            // Its closure lives as long as the search does.
            let alive = Arc::new(());
            let held = alive.clone();
            assert!(state.prepare(move || {
                let _ = &held;
            }));
            assert_eq!(Arc::strong_count(&alive), 2);
            change(&mut state);
            state.refresh();
            let start = std::time::Instant::now();
            while Arc::strong_count(&alive) > 1 {
                assert!(start.elapsed().as_millis() < 1000, "it still runs");
                std::thread::yield_now();
            }
        }
        assert!(state.combos().0.is_empty());
    }

    #[test]
    fn hands_longer_than_any_rack_have_no_combos() {
        let mut state = ready(&"retains".repeat(6));
        state.tab = Tab::Combos;
        assert!(state.too_long_for_combos());
        assert!(!state.prepare(|| {}));
    }

    #[test]
    fn words_with_the_same_letters_are_found() {
        let mut state = ready("retains");
        select(&mut state, "nastier");
        assert_eq!(state.same_letters().len(), 8);
        state.query.filters.starts_with = "na".to_owned();
        state.refresh();
        assert!(state.same_letters().is_empty());
    }

    fn look_up(state: &mut State, text: &str) -> bool {
        state.tab = Tab::LookUp;
        state.look_up = text.to_owned();
        state.refresh();
        state.prepare(|| {})
    }

    #[test]
    fn looking_up_leaves_the_hand_and_its_words_alone() {
        let mut state = ready("retainsx");
        select(&mut state, "nastier");
        let (query, results, selected) = (
            state.query.clone(),
            state.results().clone(),
            state.selected(),
        );
        for text in ["zebra", "cat", "", "qqq"] {
            assert!(look_up(&mut state, text));
            // Nothing new is searched until something changes.
            assert!(!state.prepare(|| {}));
        }
        assert_eq!(state.view(), View::NoWords);
        look_up(&mut state, "zebra");
        select(&mut state, "zebra");
        assert_eq!(state.view(), View::Results);

        // It cannot be spelled, so it cannot be played.
        state.play_selected();
        assert_eq!(state.last_played(), None);
        // A new hand has no effect on the words found.
        let found = state.found().clone();
        state.query.hand = "zebra".to_owned();
        state.refresh();
        assert!(!state.prepare(|| {}));
        assert_eq!(*state.found(), found);
        state.query.hand = query.hand.clone();
        state.refresh();

        state.tab = Tab::Words;
        assert_eq!((&state.query, state.results()), (&query, &results));
        // The hand was another one for a moment, which ended its own selection.
        assert_eq!(state.selected(), None);
        select(&mut state, "nastier");
        assert_eq!(state.selected(), selected);
        look_up(&mut state, "zebra");
        assert_eq!(state.selected_word().unwrap().unit.word, "zebra");
        look_up(&mut state, "cat");
        assert_eq!(state.selected(), None);
    }

    #[test]
    fn words_can_be_looked_up_without_a_hand() {
        let mut state = ready("");
        look_up(&mut state, "");
        assert_eq!(state.view(), View::Results);
        assert_eq!(state.results().shown, LIST.words().len());
        state.query.filters.min_len = 9;
        look_up(&mut state, "cat");
        assert!(state.results().shown > 0);
        assert!(state.found().playable && !state.found().listed);
        state.query.filters.starts_with = "z".to_owned();
        look_up(&mut state, "retains");
        assert_eq!(state.view(), View::AllFiltered);
    }

    #[test]
    fn a_word_that_was_looked_up_can_be_combined_and_played() {
        let mut state = ready("retainscat");
        look_up(&mut state, "cat");
        select(&mut state, "cat");
        state.combine_selected();
        let combos = all_combos(&mut state);
        assert!(!combos.is_empty() && combos.iter().all(|combo| combo.0[0] == "cat"));

        look_up(&mut state, "cat");
        state.play_selected();
        assert_eq!(state.last_played(), Some("cat"));
        assert_eq!(state.letter_count(), 7);
    }

    /// The matching mods of a word: with the building, once it is built, and how many others.
    fn matching(hand: &str, word: &str) -> (Vec<String>, Vec<String>, usize) {
        let mut state = ready(hand);
        look_up(&mut state, word);
        select(&mut state, word);
        let found = state.matching_mods().expect("it should be a building");
        let names = |list: Vec<usize>| -> Vec<String> {
            let names = list.into_iter().map(|i| state.words()[i].unit.word.clone());
            names.collect()
        };
        (
            names(found.with_building),
            names(found.once_built),
            found.others.len(),
        )
    }

    #[test]
    fn matching_mods_are_told_apart_by_the_letters_they_would_use() {
        let none = Vec::<String>::new;
        let bouncy = || vec!["bouncy".to_owned()];
        // The game lists white, jumping, inflatable and bouncy. Both words need the C.
        assert_eq!(matching("castlebouncy", "castle"), (bouncy(), none(), 3));
        assert_eq!(matching("castlebouny", "castle"), (none(), bouncy(), 3));
        // The hand cannot spell the building, so only the whole hand counts.
        assert_eq!(matching("bouncy", "castle"), (none(), bouncy(), 3));
        assert_eq!(matching("castle", "castle"), (none(), none(), 4));
        assert_eq!(matching("", "castle"), (none(), none(), 4));
    }

    #[test]
    fn a_mod_has_no_matching_mods() {
        let mut state = ready("bouncy");
        assert_eq!(state.matching_mods(), None);
        select(&mut state, "bouncy");
        assert_eq!(state.matching_mods(), None);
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
