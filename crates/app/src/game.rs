//! Connects the game capture thread to the app and reads the letters. No drawing code.
//!
//! The game is only captured when the user asks, and each request takes a single picture.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tob_capture::{Capturer, Event, GAME_PROCESS, RgbaImage, Status};

use crate::files::write_problem;
use crate::log;
use crate::scan::{Hand, Problem, read_hand};

/// The capture thread and what it last reported.
pub struct Game {
    /// `None` if the thread could not start, and in tests.
    capturer: Option<Arc<Capturer>>,
    shared: Arc<Mutex<Shared>>,
}

struct Shared {
    status: Option<Status>,
    saving: bool,
    save_result: Option<Result<String, String>>,
    /// Where screenshots are saved.
    folder: PathBuf,
    scan: ScanState,
    /// Newly read letters that the GUI has not collected.
    hand: Option<Hand>,
}

/// What the GUI needs to know about scanning.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanState {
    pub scanning: bool,
    /// Whether any letters have been read since the app started.
    pub has_read: bool,
    /// Why the last scan gave no letters.
    pub problem: Option<Problem>,
}

impl Default for Game {
    /// Not connected to a game.
    fn default() -> Self {
        Self {
            capturer: None,
            shared: Arc::new(Mutex::new(Shared {
                status: None,
                saving: false,
                save_result: None,
                folder: PathBuf::from("captures"),
                scan: ScanState::default(),
                hand: None,
            })),
        }
    }
}

impl Game {
    /// Starts looking for the game. Captures nothing until asked. Screenshots are saved in
    /// `captures`. `on_change` runs on the capture thread when there is something new to show.
    pub fn start(captures: PathBuf, on_change: impl Fn() + Send + 'static) -> Self {
        let game = Self::start_for(GAME_PROCESS, on_change);
        game.lock().folder = captures;
        game
    }

    /// The same for any program.
    pub fn start_for(program: &str, on_change: impl Fn() + Send + 'static) -> Self {
        let mut game = Self::default();
        let shared = game.shared.clone();
        let started = Capturer::start(program, move |event| {
            receive(&shared, event);
            on_change();
        });
        match started {
            Ok(capturer) => game.capturer = Some(Arc::new(capturer)),
            Err(error) => game.lock().status = Some(Status::Failed(error.to_string())),
        }
        game
    }

    /// Takes one picture of the game and reads the letters in it.
    pub fn scan(&self) {
        scan(&self.shared, self.capturer.as_deref());
    }

    /// Something that starts a scan from anywhere, for the hotkey. It does nothing once the game
    /// connection is gone.
    pub fn scan_trigger(&self) -> impl Fn() + Send + Sync + 'static {
        let shared = self.shared.clone();
        let capturer = self.capturer.as_ref().map(Arc::downgrade);
        move || {
            if let Some(capturer) = capturer.as_ref().and_then(|capturer| capturer.upgrade()) {
                scan(&shared, Some(&capturer));
            }
        }
    }

    pub fn scan_state(&self) -> ScanState {
        self.lock().scan.clone()
    }

    /// Newly read letters, once.
    pub fn take_hand(&self) -> Option<Hand> {
        self.lock().hand.take()
    }

    /// The user changed the letters by hand, so a scan already under way must not replace them.
    pub fn letters_edited(&self) {
        let mut shared = self.lock();
        shared.scan.scanning = false;
        shared.scan.problem = None;
        shared.hand = None;
    }

    /// Captures one picture and writes it to the captures folder.
    pub fn save_screenshot(&self) {
        let mut shared = self.lock();
        shared.saving = true;
        shared.save_result = None;
        request(&mut shared, self.capturer.as_deref());
    }

    pub fn is_saving(&self) -> bool {
        self.lock().saving
    }

    /// How the last save went, as a message for the user.
    pub fn save_result(&self) -> Option<Result<String, String>> {
        self.lock().save_result.clone()
    }

    /// Whether the game's window can be scanned.
    pub fn is_found(&self) -> bool {
        matches!(self.lock().status, Some(Status::Ready | Status::Capturing))
    }

    pub fn status_text(&self) -> String {
        match &self.lock().status {
            None => "Looking for the game…".to_owned(),
            Some(Status::NotRunning) => "Game not running".to_owned(),
            Some(Status::Minimized) => "Game minimized: restore it to scan".to_owned(),
            Some(Status::Ready) => "Game found".to_owned(),
            Some(Status::Capturing) => "Taking a picture of the game".to_owned(),
            Some(Status::Failed(reason)) => format!("Capture failed: {reason}"),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }

    #[cfg(test)]
    pub fn receive(&self, event: Event) {
        receive(&self.shared, event);
    }

    /// Stands in for a picture having been read.
    #[cfg(test)]
    pub fn finish_scan(&self, result: Result<Hand, Problem>) {
        self.lock().finish_scan(result);
    }
}

impl Shared {
    /// No picture came, so whatever was waiting for one ends.
    fn request_failed(&mut self, problem: Problem) {
        if std::mem::take(&mut self.saving) {
            self.save_result = Some(Err(format!("No screenshot saved: {}", problem.text())));
        }
        self.finish_scan(Err(problem));
    }

    /// Ends a scan, unless an edit has cancelled it. A failed one keeps the last letters.
    fn finish_scan(&mut self, result: Result<Hand, Problem>) {
        if !std::mem::take(&mut self.scan.scanning) {
            return;
        }
        match result {
            Ok(hand) => {
                log::write(&format!("Scan: read {} letters.", hand.len()));
                self.hand = Some(hand);
                self.scan.has_read = true;
            }
            Err(problem) => {
                log::write(&format!("Scan: {}.", problem.text()));
                self.scan.problem = Some(problem);
            }
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn scan(shared: &Mutex<Shared>, capturer: Option<&Capturer>) {
    let mut shared = lock(shared);
    if shared.scan.scanning {
        // Another press while the letters are being read would take a picture nobody needs.
        return;
    }
    shared.scan.scanning = true;
    shared.scan.problem = None;
    request(&mut shared, capturer);
}

/// Asks for one picture. If the capture thread never started, no answer would come, so this
/// gives one.
fn request(shared: &mut Shared, capturer: Option<&Capturer>) {
    if let Some(capturer) = capturer {
        capturer.capture_once();
    } else if let Some(Status::Failed(reason)) = &shared.status {
        let problem = Problem::Failed(reason.clone());
        shared.request_failed(problem);
    }
}

/// Handles an event on the capture thread. The slow parts run without holding the lock, which
/// the GUI also needs.
fn receive(shared: &Mutex<Shared>, event: Event) {
    match event {
        Event::Status(status) => lock(shared).status = Some(status),
        Event::RequestFailed(status) => {
            lock(shared).request_failed(Problem::from(status));
        }
        // One picture answers both requests, if both were made.
        Event::Picture(image) => {
            let (saving, scanning, folder) = {
                let shared = lock(shared);
                (shared.saving, shared.scan.scanning, shared.folder.clone())
            };
            if scanning {
                let result = read_hand(&image);
                lock(shared).finish_scan(result);
            }
            if saving {
                let result = save(&folder, &image)
                    .map(|name| format!("Saved {name} in the captures folder."))
                    .map_err(|e| format!("No screenshot saved: {}", write_problem(&e)));
                match &result {
                    Ok(message) => log::write(message),
                    Err(message) => log::write(message),
                }
                let mut shared = lock(shared);
                shared.saving = false;
                shared.save_result = Some(result);
            }
        }
    }
}

/// Writes a PNG numbered after the highest one in the folder and returns its file name.
fn save(folder: &Path, image: &RgbaImage) -> io::Result<String> {
    fs::create_dir_all(folder)?;
    let (width, height) = image.dimensions();
    let mut number = 1;
    for entry in fs::read_dir(folder)? {
        number = number.max(number_of(&entry?.file_name().to_string_lossy()) + 1);
    }
    let (name, file) = loop {
        let name = format!("game-{number:03}-{width}x{height}.png");
        // `create_new` never replaces a file that is already there.
        match File::create_new(folder.join(&name)) {
            Ok(file) => break (name, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(e),
        }
    };
    let mut writer = BufWriter::new(file);
    let written = image
        .write_to(&mut writer, image::ImageFormat::Png)
        .map_err(io::Error::other)
        .and_then(|()| writer.flush());
    if let Err(error) = written {
        // Do not leave half a picture behind.
        drop(writer);
        let _ = fs::remove_file(folder.join(&name));
        return Err(error);
    }
    Ok(name)
}

/// The number in a name such as `game-012-2560x1440.png`, or 0 for any other file.
fn number_of(name: &str) -> u32 {
    name.strip_prefix("game-")
        .and_then(|rest| rest.split('-').next())
        .and_then(|digits| digits.parse().ok())
        // Leaves room to count on from a strangely named file.
        .filter(|&number| number < 1_000_000)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> RgbaImage {
        RgbaImage::from_fn(300, 200, |x, y| {
            image::Rgba([x as u8, y as u8, (x * y) as u8, 255])
        })
    }

    fn give_picture(game: &Game) {
        game.receive(Event::Picture(picture()));
    }

    #[test]
    fn a_requested_picture_is_saved_without_loss_or_overwriting() {
        let folder = std::env::temp_dir().join(format!("tob-save-test-{}", std::process::id()));
        let game = Game::default();
        game.lock().folder = folder.clone();
        for number in 1..=2 {
            game.save_screenshot();
            assert!(game.is_saving());
            give_picture(&game);
            assert!(!game.is_saving());
            let name = format!("game-{number:03}-300x200.png");
            assert!(game.save_result().unwrap().unwrap().contains(&name));
            let saved = image::open(folder.join(name)).unwrap().into_rgba8();
            assert_eq!(saved, picture());
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn numbers_continue_across_picture_sizes() {
        assert_eq!(number_of("game-012-2560x1440.png"), 12);
        assert_eq!(number_of("game-4294967295-1x1.png"), 0);
        assert_eq!(number_of("early"), 0);

        let folder = std::env::temp_dir().join(format!("tob-number-test-{}", std::process::id()));
        let small = RgbaImage::new(20, 10);
        assert_eq!(save(&folder, &picture()).unwrap(), "game-001-300x200.png");
        assert_eq!(save(&folder, &small).unwrap(), "game-002-20x10.png");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_scan_reads_without_saving_and_a_save_does_not_read() {
        let game = Game::default();
        game.lock().folder = PathBuf::from("must-not-be-created");
        game.scan();
        assert!(game.scan_state().scanning);
        give_picture(&game);
        assert_eq!(game.scan_state().problem, Some(Problem::NoRack));
        assert!(!game.scan_state().scanning && game.save_result().is_none());
        assert!(!Path::new("must-not-be-created").exists());

        let folder = std::env::temp_dir().join(format!("tob-only-save-{}", std::process::id()));
        game.letters_edited();
        game.lock().folder = folder.clone();
        game.save_screenshot();
        give_picture(&game);
        assert!(game.save_result().unwrap().is_ok());
        assert_eq!(game.scan_state().problem, None);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_edit_cancels_a_scan() {
        let game = Game::default();
        game.scan();
        game.letters_edited();
        game.finish_scan(Ok(Vec::new()));
        assert_eq!(game.take_hand(), None);
    }

    #[test]
    fn scans_and_saves_say_so_if_capturing_never_started() {
        let game = Game::default();
        game.receive(Event::Status(Status::Failed("no thread".to_owned())));
        game.scan();
        let state = game.scan_state();
        assert!(!state.scanning);
        assert_eq!(state.problem, Some(Problem::Failed("no thread".to_owned())));

        game.save_screenshot();
        assert!(!game.is_saving());
        assert!(game.save_result().unwrap().is_err());
    }
}
