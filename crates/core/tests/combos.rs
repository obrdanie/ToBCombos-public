//! Checks the combo search against the game's real word files.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use tob_core::{Combo, ComboOrder, LetterCounts, MAX_COMBO_LETTERS, Word, WordList, find_combos};

static LIST: LazyLock<WordList> = LazyLock::new(|| {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game-data");
    WordList::load(&folder).expect("the repo's game-data folder should have the game's word files")
});

const ORDERS: [ComboOrder; 2] = [ComboOrder::FewestWords, ComboOrder::LongestWords];

fn usable(hand: &str, allow: impl Fn(&Word) -> bool) -> Vec<usize> {
    let words = LIST.matches(hand).filter(|(_, word)| allow(word));
    words.map(|(index, _)| index).collect()
}

fn find(hand: &str, usable: &[usize], order: ComboOrder, limit: usize) -> (Vec<Combo>, bool) {
    let letters = LetterCounts::new(hand);
    let words = LIST.words();
    find_combos(words, usable, letters, order, limit, &|| false, &mut |_| {})
}

/// Smaller is better: letters left, and then what the order asks for.
fn rank(combo: &Combo, order: ComboOrder) -> (usize, usize, Vec<isize>) {
    let len = |index: usize| LIST.words()[index].unit.word.len();
    let lengths = combo.words.iter().map(|word| -(len(word.word) as isize));
    let count = match order {
        ComboOrder::FewestWords => combo.words.len(),
        ComboOrder::LongestWords => 0,
    };
    (combo.left.total(), count, lengths.collect())
}

/// The letters of each word, which is what tells combos apart.
fn letters(combo: &Combo) -> Vec<String> {
    let words = combo.words.iter();
    let mut letters: Vec<_> = words
        .map(|word| LIST.words()[word.word].letters.text())
        .collect();
    letters.sort();
    letters
}

fn check(hand: &str, combo: &Combo) {
    let words = combo.words.iter().map(|word| word.word);
    let distinct: HashSet<_> = words.clone().collect();
    assert_eq!(distinct.len(), combo.words.len(), "a word is used twice");
    let text: String = words.map(|i| LIST.words()[i].unit.word.as_str()).collect();
    let together = LetterCounts::new(&(text + &combo.left.text()));
    assert_eq!(together, LetterCounts::new(hand), "{combo:?}");
}

/// Tries every set of words, one word at a time, without any of the search's shortcuts.
fn try_everything(hand: &str, usable: &[usize]) -> BTreeSet<Vec<String>> {
    fn go(
        left: LetterCounts,
        usable: &[usize],
        from: usize,
        picks: &mut Vec<usize>,
        all: &mut BTreeSet<Vec<String>>,
    ) {
        let word = |at: usize| &LIST.words()[usable[at]];
        let mut fitting = (0..usable.len())
            .filter(|at| !picks.contains(at))
            .filter(|&at| word(at).letters.fits_in(&left));
        if fitting.next().is_none() {
            let mut combo: Vec<_> = picks.iter().map(|&at| word(at).letters.text()).collect();
            combo.sort();
            all.insert(combo);
            return;
        }
        for at in from..usable.len() {
            if word(at).letters.fits_in(&left) {
                picks.push(at);
                go(left.minus(&word(at).letters), usable, at + 1, picks, all);
                picks.pop();
            }
        }
    }
    let mut all = BTreeSet::new();
    go(
        LetterCounts::new(hand),
        usable,
        0,
        &mut Vec::new(),
        &mut all,
    );
    all
}

#[test]
fn small_racks_match_a_search_that_tries_everything() {
    for hand in [
        "",
        "zq",
        "cat",
        "retains",
        "quixotc",
        "aaabbbc",
        "ccaatt",
        "zzzzzzz",
        "goonsus",
        "vvutsnep",
        "catdogs",
        "letterss",
        "eieiooaa",
        "jejrcesfpt",
        "tattoost",
        "lirffwaea",
    ] {
        let usable = usable(hand, |_| true);
        let expected = try_everything(hand, &usable);
        for order in ORDERS {
            let (combos, certain) = find(hand, &usable, order, usize::MAX);
            assert!(certain);
            for combo in &combos {
                check(hand, combo);
            }
            let found: BTreeSet<_> = combos.iter().map(letters).collect();
            assert_eq!(found.len(), combos.len(), "{hand}: the same combo twice");
            let differences: Vec<_> = found.symmetric_difference(&expected).take(5).collect();
            assert!(differences.is_empty(), "{hand}: {differences:?}");
            assert!(combos.is_sorted_by_key(|combo| rank(combo, order)));

            // With a limit, it stops early, but must still give the best ones.
            for limit in [1, 5, 50] {
                let (some, certain) = find(hand, &usable, order, limit);
                assert!(certain);
                let ranks = |combos: &[Combo]| -> Vec<_> {
                    combos.iter().map(|combo| rank(combo, order)).collect()
                };
                assert_eq!(ranks(&some), ranks(&combos[..limit.min(combos.len())]));
            }
        }
    }
}

#[test]
fn words_with_the_same_letters_are_one_combo() {
    let (combos, _) = find(
        "retains",
        &usable("retains", |_| true),
        ComboOrder::FewestWords,
        10,
    );
    assert_eq!(combos[0].left.total(), 0);
    assert_eq!(combos[0].words.len(), 1);
    assert_eq!(combos[0].words[0].others, 8);
    assert!(combos[1].words.len() > 1);

    // The same letters twice are two different words.
    let (combos, _) = find(
        "ccaatt",
        &usable("ccaatt", |word| word.unit.word.len() == 3),
        ComboOrder::FewestWords,
        10,
    );
    let words: Vec<_> = combos[0].words.iter().map(|word| word.word).collect();
    let mut names: Vec<_> = words
        .iter()
        .map(|&i| LIST.words()[i].unit.word.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["act", "cat"]);
}

/// In parts, so that they are tested at the same time.
fn full_rack(order: ComboOrder) {
    let hand = "vgneoxtrhagumtiltsojrvysotabmdqanb";
    assert_eq!(hand.len(), 34);
    let start = std::time::Instant::now();
    let mut reports = 0;
    let (combos, _) = find_combos(
        LIST.words(),
        &usable(hand, |_| true),
        LetterCounts::new(hand),
        order,
        200,
        &|| start.elapsed().as_secs() >= 3,
        &mut |combos| {
            reports += 1;
            combos.iter().for_each(|combo| check(hand, combo));
        },
    );
    assert!(reports > 0);
    assert_eq!(combos.len(), 200);
    combos.iter().for_each(|combo| check(hand, combo));
    assert!(combos.is_sorted_by_key(|combo| rank(combo, order)));
}

#[test]
fn a_full_rack_never_uses_a_letter_too_often_with_the_fewest_words() {
    full_rack(ComboOrder::FewestWords);
}

#[test]
fn a_full_rack_never_uses_a_letter_too_often_with_the_longest_words() {
    full_rack(ComboOrder::LongestWords);
}

#[test]
fn only_the_given_words_are_used() {
    let hand = "pirebsaknate";
    let usable = usable(hand, |word| word.unit.word.len() == 4);
    let (combos, _) = find(hand, &usable, ComboOrder::LongestWords, 100);
    assert_eq!(combos.len(), 100);
    let mut words = combos.iter().flat_map(|combo| &combo.words);
    assert!(words.all(|word| usable.contains(&word.word)));
}

#[test]
fn a_search_can_be_stopped_and_has_a_size_limit() {
    let hand = "vgneoxtrhagumtiltsojrvysotabmdqanb";
    let words = usable(hand, |_| true);
    let (_, certain) = find_combos(
        LIST.words(),
        &words,
        LetterCounts::new(hand),
        ComboOrder::FewestWords,
        200,
        &|| true,
        &mut |_| {},
    );
    assert!(!certain);
    let long = "a".repeat(MAX_COMBO_LETTERS + 1);
    assert_eq!(
        find(&long, &[], ComboOrder::FewestWords, 10),
        (vec![], false)
    );
}

#[test]
fn one_letter_away_matches_a_search_with_that_letter_added() {
    for hand in [
        "bdgorstu",
        "retains",
        "zq",
        "a",
        "",
        "vgneoxtrhagumtiltsojrvysotabmdqanb",
    ] {
        let before: HashSet<_> = LIST.matches(hand).map(|(index, _)| index).collect();
        for letter in 'A'..='Z' {
            let longer = format!("{hand}{letter}");
            let more = LIST.matches(&longer);
            let more: Vec<_> = more
                .map(|(index, _)| index)
                .filter(|index| !before.contains(index))
                .collect();
            let near = LIST.one_letter_away(hand).filter(|near| near.2 == letter);
            assert!(near.map(|near| near.0).eq(more), "{hand} and {letter}");
        }
    }
    // The example in the roadmap.
    assert_eq!(LIST.solve("bdgorstu").len(), 179);
    let with_e = LIST
        .one_letter_away("bdgorstu")
        .filter(|near| near.2 == 'E');
    let words: Vec<_> = with_e.map(|near| near.1.unit.word.as_str()).collect();
    assert_eq!(words.len(), 305);
    assert!(words.contains(&"redoubts"));
}
