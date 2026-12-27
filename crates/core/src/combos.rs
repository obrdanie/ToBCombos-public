//! Finds sets of words that together use up a hand.
//!
//! Words with the same letters are treated as one, because they can always replace each other.
//!
//! All combos that leave the same number of letters and have words of the same lengths are equally
//! good. Each such choice is a [`Level`]. The levels are searched from best to worst, so the search
//! can stop at the first ones that give enough combos. A level can take very long, so all of them are
//! first tried with little effort, and then again with more and more.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{LetterCounts, MAX_WORD_LEN, MIN_WORD_LEN, Word};

/// The most letters [`find_combos`] accepts. The game's rack holds 34.
pub const MAX_COMBO_LETTERS: usize = 40;

/// How many words are tried in each level the first time.
const FIRST_EFFORT: u64 = 20_000;
/// How much that grows each time.
const MORE_EFFORT: u64 = 8;
/// The least time between two reports of what was found so far.
const REPORT_PAUSE: Duration = Duration::from_millis(100);

/// What makes one combo better than another that leaves as many letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComboOrder {
    /// The fewest words. With as many words, the longest word decides, then the second longest.
    #[default]
    FewestWords,
    /// The longest word, then the second longest, and so on.
    LongestWords,
}

/// One word of a combo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComboWord {
    /// Its position in the words that were given.
    pub word: usize,
    /// How many other words could take its place, because they have the same letters.
    pub others: usize,
}

/// Words that can be spelled together, each at most once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Combo {
    /// Longest first.
    pub words: Vec<ComboWord>,
    /// The letters that are left over. None of the words can be spelled from them.
    pub left: LetterCounts,
}

/// Looks for the `limit` best combos: those that leave the fewest letters, and then by `order`.
///
/// `words` is every word, longest first, and `usable` has the positions of those that may be used.
/// `found` is called now and then with the best combos so far. The search ends early once `stop`
/// returns true.
///
/// Returns the combos, best first, and whether they are certain to be the best ones.
pub fn find_combos(
    words: &[Word],
    usable: &[usize],
    hand: LetterCounts,
    order: ComboOrder,
    limit: usize,
    stop: &dyn Fn() -> bool,
    found: &mut dyn FnMut(Vec<Combo>),
) -> (Vec<Combo>, bool) {
    let total = hand.total();
    if total > MAX_COMBO_LETTERS || limit == 0 {
        return (Vec::new(), false);
    }
    let groups = Groups::new(words, usable, &hand);
    // By how many letters are left. Filled when first needed.
    let mut levels: Vec<Vec<Level>> = Vec::new();
    let mut effort = FIRST_EFFORT;
    // The first ones are reported at once.
    let mut reported: Option<Instant> = None;
    loop {
        let mut certain = true;
        let mut count = 0;
        'levels: for left in 0..=total {
            if levels.len() == left {
                levels.push(Level::all(total - left, &groups, order));
            }
            for index in 0..levels[left].len() {
                let level = &mut levels[left][index];
                if !level.done {
                    let mut search = Search {
                        groups: &groups,
                        hand: shape(&hand),
                        limit,
                        effort,
                        stop,
                        stopped: false,
                        lengths: level.lengths,
                        picks: Vec::new(),
                        found: Vec::new(),
                    };
                    let finished = search.fill(Place::start(&hand, left));
                    level.done = finished || search.found.len() >= limit;
                    certain &= level.done;
                    let is_new = search.found.len() > level.found.len();
                    if is_new {
                        level.found = search.found;
                    }
                    if search.stopped {
                        return (collect(&levels, &groups, &hand, limit), false);
                    }
                    if is_new && reported.is_none_or(|time| time.elapsed() >= REPORT_PAUSE) {
                        found(collect(&levels, &groups, &hand, limit));
                        reported = Some(Instant::now());
                    }
                }
                count += levels[left][index].found.len();
                if count >= limit {
                    break 'levels;
                }
            }
        }
        let combos = collect(&levels, &groups, &hand, limit);
        if certain {
            return (combos, true);
        }
        found(combos);
        reported = Some(Instant::now());
        effort = effort.saturating_mul(MORE_EFFORT);
    }
}

/// The best combos of all levels searched so far.
fn collect(
    levels: &[Vec<Level>],
    groups: &Groups,
    hand: &LetterCounts,
    limit: usize,
) -> Vec<Combo> {
    let picks = levels.iter().flatten().flat_map(|level| &level.found);
    let combos = picks.take(limit).map(|picks| groups.combo(picks, hand));
    combos.collect()
}

/// Letter counts, with room to spare so that the processor can compare all of them at once.
type Shape = [u8; 32];

fn shape(letters: &LetterCounts) -> Shape {
    let mut shape = [0; 32];
    shape[..26].copy_from_slice(&letters.0);
    shape
}

fn fits(word: &Shape, hand: &Shape) -> bool {
    // Without leaving early, which would be slower.
    let missing = word.iter().zip(hand).map(|(need, have)| need > have);
    !missing.fold(false, |any, missing| any | missing)
}

fn minus(hand: &Shape, word: &Shape) -> Shape {
    std::array::from_fn(|i| hand[i] - word[i])
}

/// The usable words, with those that have the same letters put together. They are kept apart by their
/// rarest letter: once the rarer letters are used up, only words with the next one can use it.
struct Groups {
    /// All 26 letters, starting with the one in the fewest words.
    letters: [usize; 26],
    /// In the order of `letters`, then longest first.
    shapes: Vec<Shape>,
    /// The words of each group.
    words: Vec<Vec<usize>>,
    /// Where the groups with a certain rarest letter and length are. The rarest letter is a position
    /// in `letters`.
    ranges: Vec<[(usize, usize); MAX_WORD_LEN + 1]>,
    by_shape: HashMap<Shape, usize>,
    /// Whether any word has this length.
    lengths: [bool; MAX_WORD_LEN + 1],
}

impl Groups {
    fn new(all: &[Word], usable: &[usize], hand: &LetterCounts) -> Self {
        let mut found: Vec<(Shape, Vec<usize>)> = Vec::new();
        let mut by_shape = HashMap::new();
        for &index in usable {
            let letters = &all[index].letters;
            if !letters.fits_in(hand) {
                continue;
            }
            match by_shape.entry(shape(letters)) {
                Entry::Vacant(entry) => {
                    entry.insert(found.len());
                    found.push((shape(letters), vec![index]));
                }
                Entry::Occupied(entry) => found[*entry.get()].1.push(index),
            }
        }

        let mut amounts = [0usize; 26];
        for (shape, _) in &found {
            for (amount, &count) in amounts.iter_mut().zip(shape) {
                *amount += usize::from(count > 0);
            }
        }
        let mut letters: [usize; 26] = std::array::from_fn(|i| i);
        letters.sort_by_key(|&letter| amounts[letter]);

        let place = |(shape, words): &(Shape, Vec<usize>)| {
            let rarest = letters.iter().position(|&letter| shape[letter] > 0);
            let len = all[words[0]].unit.word.len();
            (rarest.unwrap_or(0), MAX_WORD_LEN - len)
        };
        for (_, words) in &mut found {
            words.sort_unstable();
        }
        found.sort_by_cached_key(|group| (place(group), group.1[0]));
        let mut ranges = vec![[(0, 0); MAX_WORD_LEN + 1]; 26];
        let mut lengths = [false; MAX_WORD_LEN + 1];
        for (id, group) in found.iter().enumerate() {
            let (rarest, shortness) = place(group);
            let len = MAX_WORD_LEN - shortness;
            let range = &mut ranges[rarest][len];
            if range.1 == 0 {
                range.0 = id;
            }
            range.1 = id + 1;
            lengths[len] = true;
            by_shape.insert(group.0, id);
        }
        let (shapes, words) = found.into_iter().unzip();
        Self {
            letters,
            shapes,
            words,
            ranges,
            by_shape,
            lengths,
        }
    }

    /// Whether a word that `picks` does not use yet can be spelled from `left`.
    fn any_fits(&self, left: &Shape, picks: &[usize]) -> bool {
        let total: usize = left.iter().map(|&count| usize::from(count)).sum();
        let present = (0..26).filter(|&at| left[self.letters[at]] > 0);
        present
            .flat_map(|at| &self.ranges[at][..=total.min(MAX_WORD_LEN)])
            .flat_map(|&(start, end)| start..end)
            .any(|id| fits(&self.shapes[id], left) && self.is_free(id, picks))
    }

    /// Whether the group has a word that `picks` does not use yet.
    fn is_free(&self, id: usize, picks: &[usize]) -> bool {
        picks.iter().filter(|&&pick| pick == id).count() < self.words[id].len()
    }

    fn combo(&self, picks: &[usize], hand: &LetterCounts) -> Combo {
        let mut left = shape(hand);
        let mut words = Vec::with_capacity(picks.len());
        for (at, &id) in picks.iter().enumerate() {
            left = minus(&left, &self.shapes[id]);
            let before = picks[..at].iter().filter(|&&pick| pick == id).count();
            words.push(ComboWord {
                word: self.words[id][before],
                others: self.words[id].len() - 1,
            });
        }
        // Words are in order of length already, so their positions are too.
        words.sort_unstable_by_key(|word| word.word);
        let mut letters = LetterCounts::default();
        letters.0.copy_from_slice(&left[..26]);
        Combo {
            words,
            left: letters,
        }
    }
}

/// All combos with a certain number of letters left and words of certain lengths.
struct Level {
    /// How many words there are of each length.
    lengths: [u8; MAX_WORD_LEN + 1],
    /// Whether there is nothing more to find, or more than enough was found.
    done: bool,
    /// The groups in each combo.
    found: Vec<Vec<usize>>,
}

impl Level {
    /// Every way to divide `total` letters into words, best first.
    fn all(total: usize, groups: &Groups, order: ComboOrder) -> Vec<Self> {
        fn divide(total: usize, longest: usize, now: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
            if total == 0 {
                all.push(now.clone());
            }
            for len in (MIN_WORD_LEN..=longest.min(total)).rev() {
                now.push(len);
                divide(total - len, len, now, all);
                now.pop();
            }
        }
        let mut all = Vec::new();
        // This gives those with the longest words first.
        divide(total, MAX_WORD_LEN, &mut Vec::new(), &mut all);
        all.retain(|lengths| lengths.iter().all(|&len| groups.lengths[len]));
        if order == ComboOrder::FewestWords {
            all.sort_by_key(Vec::len);
        }
        let level = |lengths: Vec<usize>| {
            let mut counts = [0; MAX_WORD_LEN + 1];
            for len in lengths {
                counts[len] += 1;
            }
            Self {
                lengths: counts,
                done: false,
                found: Vec::new(),
            }
        };
        all.into_iter().map(level).collect()
    }
}

/// How far a combo has come.
#[derive(Clone, Copy)]
struct Place {
    /// The letters that are neither used nor given up.
    hand: Shape,
    /// The letter being used up, as a position in [`Groups::letters`].
    letter: usize,
    /// The first group that may come next, so that each combo is only found in one order.
    next: usize,
    /// How many more letters may be given up.
    spare: usize,
}

impl Place {
    fn start(hand: &LetterCounts, spare: usize) -> Self {
        Self {
            hand: shape(hand),
            letter: 0,
            next: 0,
            spare,
        }
    }
}

/// Finds the combos of one level.
struct Search<'a> {
    groups: &'a Groups,
    /// The whole hand.
    hand: Shape,
    limit: usize,
    /// How many more words may be tried.
    effort: u64,
    stop: &'a dyn Fn() -> bool,
    stopped: bool,
    /// How many more words of each length are needed.
    lengths: [u8; MAX_WORD_LEN + 1],
    picks: Vec<usize>,
    found: Vec<Vec<usize>>,
}

impl Search<'_> {
    /// Tries everything that can follow. Returns false if it had to give up before the end.
    ///
    /// Takes the rarest letter that is left. Either a word uses it, or all that is left of it is given
    /// up.
    fn fill(&mut self, mut place: Place) -> bool {
        let needed: u8 = self.lengths.iter().sum();
        if needed == 0 {
            return self.finish();
        }
        while place.hand[self.groups.letters[place.letter]] == 0 {
            place.letter += 1;
        }
        if needed == 1 && place.spare == 0 {
            // The last word must have exactly the letters that are left.
            let last = self.groups.by_shape.get(&place.hand);
            if let Some(&id) = last.filter(|&&id| id >= place.next) {
                self.picks.push(id);
                let finished = self.finish();
                self.picks.pop();
                return finished;
            }
            return self.spend(1);
        }
        let groups = self.groups;
        for len in (MIN_WORD_LEN..=MAX_WORD_LEN).rev() {
            if self.lengths[len] == 0 {
                continue;
            }
            let (start, end) = groups.ranges[place.letter][len];
            for id in start.max(place.next)..end {
                if !fits(&groups.shapes[id], &place.hand) {
                    continue;
                }
                self.picks.push(id);
                self.lengths[len] -= 1;
                let finished = self.fill(Place {
                    hand: minus(&place.hand, &groups.shapes[id]),
                    next: id + usize::from(!groups.is_free(id, &self.picks)),
                    ..place
                });
                self.lengths[len] += 1;
                self.picks.pop();
                if !finished {
                    return false;
                }
            }
            if !self.spend(end.saturating_sub(start.max(place.next)) as u64) {
                return false;
            }
        }
        let letter = groups.letters[place.letter];
        let count = usize::from(place.hand[letter]);
        if count > place.spare {
            return true;
        }
        place.hand[letter] = 0;
        place.spare -= count;
        self.fill(place)
    }

    /// Keeps the combo, unless another word fits in what it leaves. That one is better.
    fn finish(&mut self) -> bool {
        let groups = self.groups;
        let used = self.picks.iter().map(|&id| &groups.shapes[id]);
        let left = used.fold(self.hand, |left, word| minus(&left, word));
        let total: usize = left.iter().map(|&count| usize::from(count)).sum();
        if total < MIN_WORD_LEN || !groups.any_fits(&left, &self.picks) {
            self.found.push(self.picks.clone());
        }
        self.spend(1)
    }

    /// Returns false if the search must end.
    fn spend(&mut self, words: u64) -> bool {
        self.effort = self.effort.saturating_sub(words + 1);
        self.stopped |= (self.stop)();
        self.effort > 0 && !self.stopped && self.found.len() < self.limit
    }
}
