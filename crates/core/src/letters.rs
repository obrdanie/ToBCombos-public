/// How many of each letter A-Z a word or a hand contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LetterCounts([u8; 26]);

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
    fn very_long_input_does_not_overflow() {
        let hand = LetterCounts::new(&"a".repeat(1000));
        assert!(LetterCounts::new("aaa").fits_in(&hand));
    }
}
