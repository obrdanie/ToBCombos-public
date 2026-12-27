//! Decides when to read the game and when to believe what was read. No threads or drawing code.
//!
//! The caller passes in the time, so every rule here can be tested without waiting.

use std::time::{Duration, Instant};

use tob_capture::Status;
use tob_vision::{Reading, SlotContent, Tile};

/// Time between pictures while following the game.
const FOLLOW_INTERVAL: Duration = Duration::from_millis(500);
/// Time between pictures during a scan, which should finish quickly.
const SCAN_INTERVAL: Duration = Duration::from_millis(150);
/// How long a scan may take.
const SCAN_LIMIT: Duration = Duration::from_secs(2);
/// How long a scan waits before believing that the game cannot be captured.
const STATUS_DELAY: Duration = Duration::from_millis(300);
/// How long an unclear reading must last. Moving tiles are unclear too, but not for long.
const UNCLEAR_TIME: Duration = Duration::from_millis(450);
/// Windows sends no picture while nothing changes, so this long without one counts as a match.
const STILL_TIME: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Reads the game only when asked.
    #[default]
    Manual,
    /// Follows the game.
    Auto,
}

/// One tile of a hand.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Letter {
    Sure(char),
    /// The likely letters, best first. Empty if the tile could not be made out at all.
    Unsure(Vec<char>),
}

impl Letter {
    fn new(tile: &Tile) -> Self {
        match tile.letter {
            Some(letter) => Self::Sure(letter),
            None => Self::Unsure(vec![tile.best.letter, tile.second.letter]),
        }
    }
}

/// The rack followed by the typed word.
pub type Hand = Vec<Letter>;

/// What one picture showed. Two are equal only if every tile is in the same place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    NoRack,
    Rack {
        /// `None` for a slot without a tile.
        slots: Vec<Option<Letter>>,
        typed: Hand,
    },
}

impl Seen {
    pub fn new(reading: &Reading) -> Self {
        let Reading::Rack { slots, typed } = reading else {
            return Self::NoRack;
        };
        let unreadable = || Letter::Unsure(Vec::new());
        Self::Rack {
            slots: slots
                .iter()
                .map(|slot| match &slot.content {
                    SlotContent::Tile(tile) => Some(Letter::new(tile)),
                    SlotContent::Unknown => Some(unreadable()),
                    SlotContent::Empty | SlotContent::Locked => None,
                })
                .collect(),
            typed: typed
                .iter()
                .map(|tile| tile.as_ref().map_or_else(unreadable, Letter::new))
                .collect(),
        }
    }

    fn hand(&self) -> Option<Hand> {
        match self {
            Self::NoRack => None,
            Self::Rack { slots, typed } => {
                Some(slots.iter().flatten().chain(typed).cloned().collect())
            }
        }
    }

    /// Whether every letter was read for certain.
    fn is_clear(&self) -> bool {
        self.hand()
            .is_some_and(|hand| hand.iter().all(|letter| matches!(letter, Letter::Sure(_))))
    }
}

/// Why there are no new letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NoRack,
    /// The tiles kept changing during a scan.
    NoMatch,
    NoPicture,
    NotRunning,
    Minimized,
    Failed(String),
}

impl Problem {
    /// The reason the game cannot be captured now, if there is one.
    fn from_status(status: Option<&Status>) -> Option<Self> {
        match status? {
            Status::NotRunning => Some(Self::NotRunning),
            Status::Minimized => Some(Self::Minimized),
            Status::Failed(reason) => Some(Self::Failed(reason.clone())),
            Status::Ready | Status::Capturing => None,
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::NoRack => "No rack on screen".to_owned(),
            Self::NoMatch => "The tiles kept moving, so scan again".to_owned(),
            Self::NoPicture => "No picture of the game arrived".to_owned(),
            Self::NotRunning => "The game is not running".to_owned(),
            Self::Minimized => "The game is minimized".to_owned(),
            Self::Failed(reason) => format!("Could not read the game: {reason}"),
        }
    }
}

/// A reading that may still be a passing state.
struct Pending {
    seen: Seen,
    first: Instant,
    last: Instant,
    /// How many readings in a row were the same.
    count: u32,
}

#[derive(Default)]
pub struct Scanner {
    mode: Mode,
    /// Auto mode is waiting because the user edited the letters.
    paused: bool,
    /// When the scan in progress started.
    scan: Option<Instant>,
    pending: Option<Pending>,
    /// The tiles last accepted, sorted. `None` if the next hand must be shown in any case.
    accepted: Option<Hand>,
    /// An accepted hand that the GUI has not collected.
    update: Option<Hand>,
    problem: Option<Problem>,
    /// Whether any hand was accepted yet.
    has_read: bool,
}

impl Scanner {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode != mode {
            *self = Self {
                mode,
                has_read: self.has_read,
                ..Self::default()
            };
        }
    }

    /// Reads the game once, replacing the letters even if they were edited.
    pub fn scan(&mut self, now: Instant) {
        if self.scan.is_none() {
            self.scan = Some(now);
            self.pending = None;
            self.accepted = None;
            self.update = None;
            self.problem = None;
        }
    }

    /// The user changed the letters, so nothing already under way may replace them.
    pub fn edited(&mut self) {
        self.scan = None;
        self.pending = None;
        self.accepted = None;
        self.update = None;
        self.problem = None;
        self.paused = self.mode == Mode::Auto;
    }

    /// Follows the game again after an edit.
    pub fn resume(&mut self) {
        self.paused = false;
        self.pending = None;
        self.accepted = None;
    }

    pub fn is_scanning(&self) -> bool {
        self.scan.is_some()
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn has_read(&self) -> bool {
        self.has_read
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// How often to take pictures, or `None` if none are wanted.
    pub fn interval(&self) -> Option<Duration> {
        if self.is_scanning() {
            Some(SCAN_INTERVAL)
        } else {
            (self.mode == Mode::Auto && !self.paused).then_some(FOLLOW_INTERVAL)
        }
    }

    /// The newly accepted hand, once.
    pub fn take_update(&mut self) -> Option<Hand> {
        self.update.take()
    }

    /// Takes in what a picture showed.
    pub fn saw(&mut self, seen: Seen, now: Instant) {
        if self.interval().is_none() {
            return;
        }
        match &mut self.pending {
            Some(pending) if pending.seen == seen => {
                pending.count += 1;
                pending.last = now;
            }
            pending => {
                *pending = Some(Pending {
                    seen,
                    first: now,
                    last: now,
                    count: 1,
                });
            }
        }
        let believed = self.pending.as_ref().is_some_and(|pending| {
            pending.count >= 2
                && (pending.seen.is_clear() || now.duration_since(pending.first) >= UNCLEAR_TIME)
        });
        if believed {
            self.accept();
        }
    }

    /// Handles everything that depends on time alone. Call it often while pictures are wanted.
    pub fn tick(&mut self, status: Option<&Status>, now: Instant) {
        if self.interval().is_none() {
            return;
        }
        let running_for = self.scan.map(|start| now.duration_since(start));
        if let Some(problem) = Problem::from_status(status) {
            // Right after a request, the status can still be from before it.
            if running_for.is_none_or(|time| time >= STATUS_DELAY) {
                self.pending = None;
                self.fail(problem);
            }
            return;
        }
        let still = |pending: &Pending| now.duration_since(pending.last) >= STILL_TIME;
        if self.pending.as_ref().is_some_and(still) {
            self.accept();
        } else if running_for.is_some_and(|time| time >= SCAN_LIMIT) {
            self.fail(if self.pending.is_some() {
                Problem::NoMatch
            } else {
                Problem::NoPicture
            });
        }
    }

    fn accept(&mut self) {
        let Some(pending) = &self.pending else { return };
        let Some(hand) = pending.seen.hand() else {
            return self.fail(Problem::NoRack);
        };
        // Typing moves tiles between the rack and the word, which is still the same hand.
        let mut sorted = hand.clone();
        sorted.sort();
        if self.accepted.as_ref() != Some(&sorted) {
            self.accepted = Some(sorted);
            self.update = Some(hand);
        }
        self.has_read = true;
        self.problem = None;
        if self.scan.take().is_some() {
            // The edits that Auto mode was protecting have been replaced.
            self.paused = false;
        }
    }

    /// Ends the scan, if there is one, and keeps the last letters.
    fn fail(&mut self, problem: Problem) {
        self.scan = None;
        self.problem = Some(problem);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A rack from text, where `_` is an empty slot and `?` an unclear O or Q.
    pub fn rack(slots: &str, typed: &str) -> Seen {
        let letter = |c| match c {
            '_' => None,
            '?' => Some(Letter::Unsure(vec!['Q', 'O'])),
            c => Some(Letter::Sure(c)),
        };
        Seen::Rack {
            slots: slots.chars().map(letter).collect(),
            typed: typed.chars().filter_map(letter).collect(),
        }
    }

    fn text(hand: Hand) -> String {
        hand.iter()
            .map(|letter| match letter {
                Letter::Sure(c) => *c,
                Letter::Unsure(_) => '?',
            })
            .collect()
    }

    /// A scanner with a clock that only moves when told to.
    struct Bench {
        scanner: Scanner,
        now: Instant,
    }

    impl Bench {
        fn new(mode: Mode) -> Self {
            let mut scanner = Scanner::default();
            scanner.set_mode(mode);
            Self {
                scanner,
                now: Instant::now(),
            }
        }

        fn wait(&mut self, ms: u64, status: &Status) {
            self.now += Duration::from_millis(ms);
            self.scanner.tick(Some(status), self.now);
        }

        /// One more picture, after the usual interval.
        fn see(&mut self, seen: Seen) -> Option<String> {
            self.now += self.scanner.interval().unwrap_or_default();
            self.scanner.saw(seen, self.now);
            self.scanner.take_update().map(text)
        }

        fn scan(&mut self) {
            self.scanner.scan(self.now);
        }
    }

    #[test]
    fn manual_mode_wants_no_pictures_until_asked() {
        let mut bench = Bench::new(Mode::default());
        assert_eq!(bench.scanner.mode(), Mode::Manual);
        assert_eq!(bench.scanner.interval(), None);
        assert_eq!(bench.see(rack("CAT", "")), None);
        assert_eq!(bench.see(rack("CAT", "")), None);

        bench.scan();
        assert!(bench.scanner.interval().is_some());
        assert_eq!(bench.see(rack("CAT", "")), None);
        assert_eq!(bench.see(rack("CAT", "")).as_deref(), Some("CAT"));
        assert_eq!(bench.scanner.interval(), None);
    }

    #[test]
    fn readings_must_match_in_a_row() {
        let mut bench = Bench::new(Mode::Auto);
        assert_eq!(bench.see(rack("CAT", "")), None);
        assert_eq!(bench.see(rack("CA_", "")), None);
        assert_eq!(bench.see(rack("CAT", "")), None);
        assert_eq!(bench.see(rack("CAT", "")).as_deref(), Some("CAT"));
    }

    #[test]
    fn a_scan_replaces_the_letters_even_if_the_hand_is_the_same() {
        let mut bench = Bench::new(Mode::Manual);
        for _ in 0..2 {
            bench.scan();
            bench.see(rack("CAT", ""));
            assert_eq!(bench.see(rack("CAT", "")).as_deref(), Some("CAT"));
        }
    }

    #[test]
    fn typing_does_not_change_the_hand() {
        let mut bench = Bench::new(Mode::Auto);
        bench.see(rack("CATS", ""));
        assert!(bench.see(rack("CATS", "")).is_some());
        for _ in 0..3 {
            assert_eq!(bench.see(rack("C__S", "TA")), None);
        }
        bench.see(rack("CS_E", "TA"));
        assert_eq!(bench.see(rack("CS_E", "TA")).as_deref(), Some("CSETA"));
    }

    #[test]
    fn edits_pause_auto_until_resumed() {
        let mut bench = Bench::new(Mode::Auto);
        bench.see(rack("CAT", ""));
        // Accepted, but not collected before the edit.
        bench.now += FOLLOW_INTERVAL;
        bench.scanner.saw(rack("CAT", ""), bench.now);
        bench.scanner.edited();
        assert!(bench.scanner.is_paused());
        assert_eq!(bench.scanner.interval(), None);
        assert_eq!(bench.scanner.take_update(), None);
        assert_eq!(bench.see(rack("DOG", "")), None);
        assert_eq!(bench.see(rack("DOG", "")), None);

        bench.scanner.resume();
        bench.see(rack("CAT", ""));
        assert_eq!(bench.see(rack("CAT", "")).as_deref(), Some("CAT"));
    }

    #[test]
    fn a_scan_ends_a_pause_only_if_it_works() {
        let mut bench = Bench::new(Mode::Auto);
        bench.scanner.edited();
        bench.scan();
        bench.see(Seen::NoRack);
        for _ in 0..4 {
            bench.see(Seen::NoRack);
        }
        assert_eq!(bench.scanner.problem(), Some(&Problem::NoRack));
        assert!(bench.scanner.is_paused());

        bench.scan();
        bench.see(rack("CAT", ""));
        assert!(bench.see(rack("CAT", "")).is_some());
        assert!(!bench.scanner.is_paused());
    }

    #[test]
    fn an_edit_cancels_a_scan() {
        let mut bench = Bench::new(Mode::Manual);
        bench.scan();
        bench.see(rack("CAT", ""));
        bench.scanner.edited();
        assert!(!bench.scanner.is_scanning());
        assert!(!bench.scanner.is_paused());
        assert_eq!(bench.see(rack("CAT", "")), None);
    }

    #[test]
    fn a_scan_gives_up_when_nothing_matches() {
        let mut bench = Bench::new(Mode::Manual);
        bench.scan();
        for i in 0..14 {
            let seen = if i % 2 == 0 { "CAT" } else { "CA_" };
            assert_eq!(bench.see(rack(seen, "")), None);
            bench.wait(0, &Status::Capturing);
        }
        assert_eq!(bench.scanner.problem(), Some(&Problem::NoMatch));
        assert_eq!(bench.scanner.interval(), None);

        bench.scan();
        assert_eq!(bench.scanner.problem(), None);
        bench.wait(2000, &Status::Capturing);
        assert_eq!(bench.scanner.problem(), Some(&Problem::NoPicture));
    }

    #[test]
    fn a_scan_says_why_the_game_cannot_be_captured() {
        let mut bench = Bench::new(Mode::Manual);
        bench.scan();
        // The game may have been restored a moment ago.
        bench.wait(100, &Status::Minimized);
        assert!(bench.scanner.is_scanning());
        bench.wait(300, &Status::Minimized);
        assert!(!bench.scanner.is_scanning());
        assert_eq!(bench.scanner.problem(), Some(&Problem::Minimized));
    }

    #[test]
    fn auto_recovers_from_problems_by_itself() {
        let mut bench = Bench::new(Mode::Auto);
        bench.see(rack("CAT", ""));
        bench.see(rack("CAT", ""));
        for (problem, status) in [
            (Problem::Minimized, Status::Minimized),
            (Problem::NotRunning, Status::NotRunning),
        ] {
            bench.wait(100, &status);
            assert_eq!(bench.scanner.problem(), Some(&problem));
        }
        bench.see(Seen::NoRack);
        bench.see(Seen::NoRack);
        assert_eq!(bench.scanner.problem(), Some(&Problem::NoRack));
        // The same hand comes back, so the letters stay but are no longer old.
        bench.see(rack("CAT", ""));
        assert_eq!(bench.see(rack("CAT", "")), None);
        assert_eq!(bench.scanner.problem(), None);
    }

    #[test]
    fn unclear_letters_must_last_longer() {
        let mut bench = Bench::new(Mode::Manual);
        bench.scan();
        let start = bench.now;
        let hand = loop {
            if let Some(hand) = bench.see(rack("CA?", "")) {
                break hand;
            }
        };
        assert_eq!(hand, "CA?");
        assert!(bench.now - start >= UNCLEAR_TIME);
    }

    #[test]
    fn a_still_picture_counts_as_a_match() {
        let mut bench = Bench::new(Mode::Manual);
        bench.scan();
        assert_eq!(bench.see(rack("CAT", "")), None);
        bench.wait(700, &Status::Capturing);
        assert!(bench.scanner.is_scanning());
        bench.wait(100, &Status::Capturing);
        assert_eq!(bench.scanner.take_update().map(text).unwrap(), "CAT");
    }

    #[test]
    fn an_empty_rack_is_a_hand_without_letters() {
        let mut bench = Bench::new(Mode::Manual);
        bench.scan();
        bench.see(rack("___", ""));
        assert_eq!(bench.see(rack("___", "")).as_deref(), Some(""));
        assert_eq!(bench.scanner.problem(), None);
    }

    #[test]
    fn switching_modes_starts_afresh() {
        let mut bench = Bench::new(Mode::Auto);
        bench.scanner.edited();
        bench.scanner.set_mode(Mode::Manual);
        assert_eq!(bench.scanner.interval(), None);
        bench.scanner.set_mode(Mode::Auto);
        assert!(!bench.scanner.is_paused());
        assert!(bench.scanner.interval().is_some());
    }
}
