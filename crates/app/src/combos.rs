//! Looks for combos on a background thread. No drawing code.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tob_core::{Combo, ComboOrder, ComboWord, LetterCounts, WordList, find_combos};

/// How many combos are listed.
pub const LIMIT: usize = 200;
/// How long a search may take. Longer rarely finds anything better.
pub const TIME_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Searching,
    /// These are the best ones.
    Certain,
    /// The time was up, so there may be better ones.
    Stopped,
}

/// What to look for.
pub struct Task {
    pub list: Arc<WordList>,
    /// The words that may be used, as positions in the list.
    pub usable: Vec<usize>,
    pub hand: LetterCounts,
    /// A word that every combo must have.
    pub with: Option<usize>,
    pub order: ComboOrder,
}

/// A search that is under way or done. Dropping it cancels it.
pub struct Search {
    shared: Arc<Shared>,
    /// `None` if the thread could not start.
    thread: Option<JoinHandle<()>>,
    started: Instant,
}

struct Shared {
    cancelled: AtomicBool,
    found: Mutex<(Arc<Vec<Combo>>, Progress)>,
}

impl Shared {
    fn set(&self, combos: Vec<Combo>, progress: Progress) {
        let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        *found = (Arc::new(combos), progress);
    }
}

impl Search {
    /// `on_change` runs on the search's thread when there is something new to show.
    pub fn start(task: Task, on_change: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            cancelled: AtomicBool::new(false),
            found: Mutex::new((Arc::default(), Progress::Searching)),
        });
        let started = Instant::now();
        let thread = thread::Builder::new().name("combos".to_owned()).spawn({
            let shared = shared.clone();
            move || run(task, started, &shared, &on_change)
        });
        Self {
            shared,
            thread: thread.ok(),
            started,
        }
    }

    /// The best combos so far, best first.
    pub fn found(&self) -> (Arc<Vec<Combo>>, Progress) {
        let ended = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        let found = self.shared.found.lock();
        let (combos, progress) = found.unwrap_or_else(PoisonError::into_inner).clone();
        // A thread that ended without saying so has failed.
        let failed = ended && progress == Progress::Searching;
        (combos, if failed { Progress::Stopped } else { progress })
    }

    pub fn age(&self) -> Duration {
        self.started.elapsed()
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

fn run(task: Task, started: Instant, shared: &Shared, on_change: &dyn Fn()) {
    let words = task.list.words();
    let mut hand = task.hand;
    let mut usable = task.usable;
    let mut first = None;
    if let Some(with) = task.with {
        let letters = &words[with].letters;
        hand = hand.minus(letters);
        // Each word is only used once.
        usable.retain(|&index| index != with);
        let same = usable.iter().filter(|&&i| words[i].letters == *letters);
        first = Some(ComboWord {
            word: with,
            others: same.count(),
        });
    }
    let complete = |mut combos: Vec<Combo>| {
        for combo in &mut combos {
            combo.words.splice(..0, first);
        }
        combos
    };
    let cancelled = || shared.cancelled.load(Ordering::Relaxed);
    let (combos, certain) = find_combos(
        words,
        &usable,
        hand,
        task.order,
        LIMIT,
        &|| cancelled() || started.elapsed() >= TIME_LIMIT,
        &mut |combos| {
            shared.set(complete(combos), Progress::Searching);
            on_change();
        },
    );
    if !cancelled() {
        let progress = if certain {
            Progress::Certain
        } else {
            Progress::Stopped
        };
        shared.set(complete(combos), progress);
        on_change();
    }
}
