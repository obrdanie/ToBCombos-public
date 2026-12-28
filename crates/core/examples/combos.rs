//! Lists sets of words that use up the given letters, and how long it took to find them.
//!
//! `cargo run --release -p tob-core --example combos -- pirebsaknate`
//!
//! Without letters, it measures random racks and some that cannot be used up, several at once.

use std::fmt::Write;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use tob_core::{ComboOrder, LetterCounts, WordList, find_combos};

const LIMIT: usize = 200;
const TIME: Duration = Duration::from_secs(4);

fn main() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game-data");
    let list = WordList::load(&folder).expect("the repo's game-data folder is needed");
    let hand: String = std::env::args().skip(1).collect();
    if !hand.is_empty() {
        print!("{}", search(&list, &hand, true));
        return;
    }
    // Letters in the amounts of a Scrabble set, which is a guess at what the game gives.
    let bag = "eeeeeeeeeeeeaaaaaaaaaiiiiiiiiioooooooonnnnnnrrrrrrttttttllllssssuuuuddddgggbbccmmpp\
               ffhhvvwwyykjxqz";
    let mut seed = 7u64;
    let mut random = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    let sizes = [12, 17, 25, 34, 34, 34].into_iter();
    let mut hands: Vec<String> = sizes
        .map(|size| {
            let letters = (0..size).map(|_| bag.as_bytes()[random() % bag.len()]);
            letters.map(char::from).collect()
        })
        .collect();
    // Too many consonants, too many vowels, and too many of a few rare letters.
    hands.push("bcdfghklmnprstwbcdfghlmnprsteaioue".to_owned());
    hands.push("aaaeeeeiiiooouuuaaeeiioouurstlnbcd".to_owned());
    hands.push("qqvvjjzzkkxxwwaeiouaeiounrstlnrsty".to_owned());
    // Few enough at once to leave processor cores free, so that the times stay right.
    for hands in hands.chunks(5) {
        thread::scope(|scope| {
            let searches: Vec<_> = hands
                .iter()
                .map(|hand| scope.spawn(|| search(&list, hand, false)))
                .collect();
            for search in searches {
                print!("{}", search.join().expect("the search should not fail"));
            }
        });
    }
}

fn search(list: &WordList, hand: &str, show: bool) -> String {
    let mut out = String::new();
    let usable: Vec<_> = list.matches(hand).map(|(index, _)| index).collect();
    let _ = writeln!(
        out,
        "{hand}: {} letters, {} words",
        hand.len(),
        usable.len()
    );
    for order in [ComboOrder::FewestWords, ComboOrder::LongestWords] {
        let start = Instant::now();
        let mut reports = Vec::new();
        let (combos, certain) = find_combos(
            list.words(),
            &usable,
            LetterCounts::new(hand),
            order,
            LIMIT,
            &|| start.elapsed() >= TIME,
            &mut |combos| {
                if let Some(best) = combos.first() {
                    reports.push((start.elapsed(), best.left.total(), best.words.len()));
                }
            },
        );
        let time = start.elapsed();
        let names = |combo: &tob_core::Combo| -> String {
            let words = combo.words.iter().map(|word| &list.words()[word.word].unit);
            let words: Vec<_> = words.map(|unit| unit.word.as_str()).collect();
            format!("{} | {}", words.join(" "), combo.left.text())
        };
        let _ = writeln!(
            out,
            "  {order:?}: {} in {time:.1?}, certain: {certain}. Best: {}. Last: {}",
            combos.len(),
            combos.first().map(names).unwrap_or_default(),
            combos.last().map(names).unwrap_or_default(),
        );
        if let Some((when, left, words)) = reports.first() {
            let _ = writeln!(
                out,
                "    First seen at {when:.1?}: {words} words, {left} left"
            );
        }
        if show {
            for combo in combos.iter().take(20) {
                let _ = writeln!(out, "    {}", names(combo));
            }
        }
    }
    out
}
