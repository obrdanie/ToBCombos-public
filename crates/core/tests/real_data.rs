//! Checks against the game's real word files, which are in the repo's `game-data` folder.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use tob_core::{Kind, WordList};

static LIST: LazyLock<WordList> = LazyLock::new(|| {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game-data");
    WordList::load(&folder).expect("the repo's game-data folder should have the game's word files")
});

fn solve(hand: &str) -> Vec<&'static str> {
    LIST.solve(hand)
        .into_iter()
        .map(|w| w.unit.word.as_str())
        .collect()
}

#[test]
fn whole_list() {
    assert_eq!(LIST.words().len(), 195_232);
    assert_eq!(LIST.words().iter().filter(|w| w.cursed).count(), 34);
}

#[test]
fn every_word_is_found_by_its_text() {
    for (at, word) in LIST.words().iter().enumerate() {
        assert_eq!(LIST.position(&word.unit.word), Some(at));
    }
    for word in ["", "ca", "castlex", "CASTLE", "aaaaaaaaaaaaaaaaaaaa"] {
        assert_eq!(LIST.position(word), None, "{word}");
    }
}

#[test]
fn quixotc() {
    let words = solve("quixotc");
    assert_eq!(words.len(), 17);
    // Equal lengths are ordered by score (16, 14, 14, 13), then alphabetically.
    assert_eq!(words[..4], ["coqui", "quoit", "toxic", "oxic"]);
}

#[test]
fn retains() {
    let words = solve("retains");
    assert_eq!(words.len(), 283);
    let longest: Vec<_> = words.iter().filter(|w| w.len() == 7).copied().collect();
    assert_eq!(
        longest,
        [
            "anestri", "antsier", "nastier", "ratines", "retains", "retinas", "retsina", "stainer",
            "stearin"
        ]
    );
    assert_eq!(words[..9], longest);
}

#[test]
fn repeated_letters() {
    let words = solve("aaabbbc");
    assert_eq!(words.len(), 9);
    assert_eq!(words[0], "abaca");
    assert_eq!(solve("zzzzzzz"), ["zzz"]);
}

#[test]
fn input_is_cleaned_up() {
    assert_eq!(solve(" Re-TA 1ins!"), solve("retains"));
}

#[test]
fn too_few_letters_match_nothing() {
    for hand in ["", "  ", "123", "at"] {
        assert!(solve(hand).is_empty(), "{hand:?} should match nothing");
    }
}

#[test]
fn words_are_found_by_a_part_of_them() {
    for text in ["", "z", "ing", "zz", "retains", "zebra", "qqq"] {
        let found: Vec<_> = LIST.containing(text).collect();
        let slow = LIST.words().iter().enumerate();
        let slow: Vec<_> = slow.filter(|(_, w)| w.unit.word.contains(text)).collect();
        assert!(found == slow, "{text:?}");
    }
}

#[test]
fn matching_mods_are_those_in_the_games_list() {
    let text = include_str!("../../../game-data/mod_matches.txt");
    let mut list = LIST.clone();
    let count = |list: &WordList| -> usize {
        let buildings = 0..list.words().len();
        buildings.map(|i| list.matching_mods(i).count()).sum()
    };
    assert_eq!(count(&list), 0);
    list.set_matching_mods(text);

    let kinds: HashMap<_, _> = LIST
        .words()
        .iter()
        .map(|w| (&*w.unit.word, w.unit.kind))
        .collect();
    let is_mod = |word: &str| kinds.get(word).map(|&kind| kind == Kind::Mod);
    let mut expected: HashMap<&str, Vec<&str>> = HashMap::new();
    for line in text.lines() {
        let mut words = line.split(['\t', ' ']);
        let building = words.next().unwrap();
        if is_mod(building) == Some(false) {
            let mods = words.filter(|word| is_mod(word) == Some(true));
            expected.insert(building, mods.collect());
        }
    }
    for (index, word) in list.words().iter().enumerate() {
        let mods = list.matching_mods(index);
        let mods: Vec<_> = mods.map(|i| &*list.words()[i].unit.word).collect();
        let wanted = expected.remove(&*word.unit.word).unwrap_or_default();
        assert_eq!(mods, wanted, "{}", word.unit.word);
    }
    assert!(expected.is_empty());
    // The whole file has 47,176. The rest are for words that cannot be played or are of another kind.
    assert!((46_000..47_176).contains(&count(&list)));
}

#[test]
fn blacklisted_word_is_removed() {
    // In both units.json and blacklist.txt.
    assert!(!solve("nancy").contains(&"nancy"));
}

#[test]
fn optional_fields_are_loaded() {
    let find = |word: &str| {
        &LIST
            .words()
            .iter()
            .find(|w| w.unit.word == word)
            .unwrap_or_else(|| panic!("{word} should be playable"))
            .unit
    };

    let the = find("the");
    assert_eq!(the.kind, Kind::Tower);
    assert_eq!(the.damage, Some(20.5));
    assert_eq!(the.attack_interval, Some(1.0));
    assert_eq!(the.harvest_amount, None);

    let you = find("you");
    assert_eq!(you.kind, Kind::Harvester);
    assert_eq!(you.damage, None);
    assert_eq!(you.harvest_resources, ["ore"]);
    assert_eq!(you.specials[0].name, "harvest_aura");
}
