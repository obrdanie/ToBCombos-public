/// How many of each letter A-Z a word or a hand contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LetterCounts(pub(crate) [u8; 26]);

impl LetterCounts {
    /// Counts the letters in `text`, ignoring case and anything outside A-Z.
    pub fn new(text: &str) -> Self {
        let mut counts = [0u8; 26];
        for byte in text.bytes().filter(u8::is_ascii_alphabetic) {
            let count = &mut counts[usize::from(byte.to_ascii_lowercase() - b'a')];
            *count = count.saturating_add(1);
        }
        Self(counts)
    }

    /// True if these letters can all be taken from `hand`, using each tile once.
    pub fn fits_in(&self, hand: &Self) -> bool {
        self.0.iter().zip(&hand.0).all(|(need, have)| need <= have)
    }

    /// Which letters appear at all, as one bit each, starting with A in the lowest.
    pub(crate) fn used(&self) -> u32 {
        let bits = self.0.iter().enumerate();
        bits.fold(0, |used, (i, &count)| used | (u32::from(count > 0) << i))
    }

    /// How many letters there are in total.
    pub fn total(&self) -> usize {
        self.0.iter().map(|&count| usize::from(count)).sum()
    }

    /// What is left of these letters once `other` is taken out.
    pub fn minus(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|i| {
            self.0[i].saturating_sub(other.0[i])
        }))
    }

    /// The letters in alphabetical order, in capitals.
    pub fn text(&self) -> String {
        let letters = (b'A'..=b'Z').zip(&self.0);
        let letters = letters.flat_map(|(letter, &count)| (0..count).map(move |_| letter));
        letters.map(char::from).collect()
    }

    /// The letters that `hand` lacks to spell this. A letter needed twice can be lacking once or
    /// twice.
    pub fn missing_from(&self, hand: &Self) -> Self {
        self.minus(hand)
    }

    /// The one letter that `hand` lacks to spell this, starting with A at 0. `None` if it lacks
    /// nothing, or more than one.
    pub(crate) fn only_missing(&self, hand: &Self) -> Option<usize> {
        let missing = self.missing_from(hand);
        let first = missing.0.iter().position(|&count| count > 0)?;
        (missing.total() == 1).then_some(first)
    }

    /// True if any letter appears more than once.
    pub fn has_repeat(&self) -> bool {
        self.0.iter().any(|&count| count > 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_case_spaces_and_non_letters() {
        assert_eq!(
            LetterCounts::new(" Re-T4a\tI\nnÉs! "),
            LetterCounts::new("retains")
        );
        assert_eq!(LetterCounts::new("12 é ?"), LetterCounts::default());
    }

    #[test]
    fn each_tile_is_used_once() {
        let hand = LetterCounts::new("abc");
        assert!(LetterCounts::new("cab").fits_in(&hand));
        assert!(!LetterCounts::new("abba").fits_in(&hand));
        assert!(!LetterCounts::new("cad").fits_in(&hand));
    }

    #[test]
    fn used_letters_are_bits() {
        assert_eq!(LetterCounts::new("caa").used(), 0b101);
        assert_eq!(LetterCounts::new("z").used(), 1 << 25);
        assert_eq!(LetterCounts::default().used(), 0);
    }

    #[test]
    fn totals_and_repeats() {
        assert_eq!(LetterCounts::new("a-b c").total(), 3);
        assert!(!LetterCounts::new("abc").has_repeat());
        assert!(LetterCounts::new("abA").has_repeat());
        assert!(!LetterCounts::default().has_repeat());
    }

    #[test]
    fn letters_are_taken_out() {
        let left = LetterCounts::new("retains").minus(&LetterCounts::new("rats"));
        assert_eq!(left.text(), "EIN");
        assert_eq!(LetterCounts::new("banana").text(), "AAABNN");
        assert_eq!(LetterCounts::default().text(), "");
    }

    #[test]
    fn missing_letters_are_counted() {
        let missing = |word, hand| {
            let hand = LetterCounts::new(hand);
            LetterCounts::new(word).missing_from(&hand).text()
        };
        assert_eq!(missing("baby", "ab"), "BY");
        assert_eq!(missing("baby", ""), "ABBY");
        assert_eq!(missing("pizzazz", "zzpa"), "IZZ");
        assert_eq!(missing("letter", "etlx"), "ERT");
        assert_eq!(missing("letter", "retletter"), "");
    }

    #[test]
    fn one_missing_letter_is_found() {
        let missing = |word, hand| LetterCounts::new(word).only_missing(&LetterCounts::new(hand));
        assert_eq!(missing("cat", "ct"), Some(0));
        assert_eq!(missing("zoo", "zo"), Some(14));
        assert_eq!(missing("cat", "tac"), None);
        assert_eq!(missing("cat", "c"), None);
        assert_eq!(missing("zoo", "z"), None);
    }

    #[test]
    fn very_long_input_does_not_overflow() {
        let hand = LetterCounts::new(&"a".repeat(1000));
        assert!(LetterCounts::new("aaa").fits_in(&hand));
    }
}
