//! Connects the game capture thread to the app and reads the letters. No drawing code.
//!
//! The capture thread leaves its newest picture in [`Shared`]. The reader thread takes it from
//! there, reads it, and tells the capture thread how many more pictures are wanted. Neither
//! needs the GUI, so scanning also works while the app is minimized.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui::ColorImage;
use tob_capture::{Capturer, Event, GAME_PROCESS, RgbaImage, Status};
use tob_vision::hand_area;

use crate::scan::{Hand, Mode, Problem, Scanner, Seen};

const LIVE_INTERVAL: Duration = Duration::from_millis(500);
/// How often the reader thread looks at the clock while pictures are wanted.
const TICK: Duration = Duration::from_millis(100);
/// Largest size of the preview picture. Shrinking it first keeps the GUI thread free.
const PREVIEW_SIZE: (u32, u32) = (960, 320);

/// The background threads and what they last reported.
pub struct Game {
    inner: Arc<Inner>,
    /// `None` if the thread could not start, and in tests.
    reader: Option<JoinHandle<()>>,
}

struct Inner {
    shared: Mutex<Shared>,
    /// Wakes the reader thread after a change to `shared`.
    wake: Condvar,
}

struct Shared {
    status: Option<Status>,
    /// Size of the last picture and how many there have been.
    size: (u32, u32),
    count: u64,
    live: bool,
    /// The newest picture that has not been drawn yet.
    preview: Option<ColorImage>,
    saving: bool,
    /// A screenshot was asked for, but the capture thread has not been told.
    save_wanted: bool,
    save_result: Option<Result<String, String>>,
    folder: PathBuf,
    scanner: Scanner,
    /// The newest picture that has not been read yet. Older ones are dropped.
    unread: Option<RgbaImage>,
    quit: bool,
}

impl Default for Game {
    /// Not connected to a game.
    fn default() -> Self {
        Self {
            inner: Arc::new(Inner {
                shared: Mutex::new(Shared {
                    status: None,
                    size: (0, 0),
                    count: 0,
                    live: false,
                    preview: None,
                    saving: false,
                    save_wanted: false,
                    save_result: None,
                    folder: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures"),
                    scanner: Scanner::default(),
                    unread: None,
                    quit: false,
                }),
                wake: Condvar::new(),
            }),
            reader: None,
        }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        self.lock().quit = true;
        self.inner.wake.notify_one();
        if let Some(reader) = self.reader.take() {
            // The app is closing, so how the thread ended does not matter.
            let _ = reader.join();
        }
    }
}

impl Game {
    /// Starts looking for the game. Captures nothing until asked. `on_change` runs on the
    /// background threads when there is something new to show.
    pub fn start(on_change: impl Fn() + Clone + Send + 'static) -> Self {
        Self::start_for(GAME_PROCESS, on_change)
    }

    /// The same for any program.
    pub fn start_for(program: &str, on_change: impl Fn() + Clone + Send + 'static) -> Self {
        let mut game = Self::default();
        let (inner, changed) = (game.inner.clone(), on_change.clone());
        let started = Capturer::start(program, move |event| {
            inner.receive(event);
            changed();
        });
        let capturer = started
            .map_err(|error| game.lock().status = Some(Status::Failed(error.to_string())))
            .ok();
        let inner = game.inner.clone();
        let reader = thread::Builder::new()
            .name("letter-reader".to_owned())
            .spawn(move || inner.read_pictures(capturer.as_ref(), on_change));
        match reader {
            Ok(reader) => game.reader = Some(reader),
            Err(error) => game.lock().status = Some(Status::Failed(error.to_string())),
        }
        game
    }

    pub fn is_live(&self) -> bool {
        self.lock().live
    }

    pub fn set_live(&self, live: bool) {
        self.change(|shared| {
            shared.live = live;
            shared.preview = None;
        });
    }

    /// Captures one picture and writes it to the captures folder.
    pub fn save_screenshot(&self) {
        self.change(|shared| {
            shared.saving = true;
            shared.save_wanted = true;
            shared.save_result = None;
        });
    }

    pub fn is_saving(&self) -> bool {
        self.lock().saving
    }

    /// How the last save went, as a message for the user.
    pub fn save_result(&self) -> Option<Result<String, String>> {
        self.lock().save_result.clone()
    }

    pub fn take_preview(&self) -> Option<ColorImage> {
        self.lock().preview.take()
    }

    /// Reads the letters once.
    pub fn scan(&self) {
        self.change(|shared| shared.scanner.scan(Instant::now()));
    }

    /// Something that starts a scan from anywhere, for the hotkey. It does nothing once the game
    /// connection is gone.
    pub fn scan_trigger(&self) -> impl Fn() + Send + Sync + 'static {
        let inner = Arc::downgrade(&self.inner);
        move || {
            if let Some(inner) = inner.upgrade() {
                inner.lock().scanner.scan(Instant::now());
                inner.wake.notify_one();
            }
        }
    }

    pub fn set_mode(&self, mode: Mode) {
        self.change(|shared| shared.scanner.set_mode(mode));
    }

    /// The user changed the letters by hand.
    pub fn letters_edited(&self) {
        self.change(|shared| shared.scanner.edited());
    }

    pub fn resume(&self) {
        self.change(|shared| shared.scanner.resume());
    }

    /// Newly read letters, once.
    pub fn take_hand(&self) -> Option<Hand> {
        self.lock().scanner.take_update()
    }

    /// What to show about scanning.
    pub fn scan_state(&self) -> ScanState {
        let scanner = &self.lock().scanner;
        ScanState {
            mode: scanner.mode(),
            scanning: scanner.is_scanning(),
            paused: scanner.is_paused(),
            has_read: scanner.has_read(),
            problem: scanner.problem().cloned(),
        }
    }

    pub fn status_text(&self) -> String {
        let shared = self.lock();
        match &shared.status {
            None => "Looking for the game…".to_owned(),
            Some(Status::NotRunning) => "Game not running".to_owned(),
            Some(Status::Minimized) => "Game minimized: restore it to capture".to_owned(),
            Some(Status::Ready) => "Game found".to_owned(),
            Some(Status::Capturing) if shared.count == 0 => "Capturing the game".to_owned(),
            Some(Status::Capturing) => {
                let (width, height) = shared.size;
                format!(
                    "Capturing the game: {width}x{height}, picture {}",
                    shared.count
                )
            }
            Some(Status::Failed(reason)) => format!("Capture failed: {reason}"),
        }
    }

    /// Changes something the reader thread should know about.
    fn change(&self, change: impl FnOnce(&mut Shared)) {
        change(&mut self.lock());
        self.inner.wake.notify_one();
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.inner.lock()
    }

    #[cfg(test)]
    pub fn receive(&self, event: Event) {
        self.inner.receive(event);
    }

    /// Stands in for the reader thread having read a picture.
    #[cfg(test)]
    pub fn see(&self, seen: Seen, now: Instant) {
        self.lock().scanner.saw(seen, now);
    }
}

/// A copy of what the GUI needs to know about scanning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanState {
    pub mode: Mode,
    pub scanning: bool,
    /// Auto mode is waiting after an edit.
    pub paused: bool,
    /// Whether any letters have been read since the app started.
    pub has_read: bool,
    /// Why the letters may be out of date.
    pub problem: Option<Problem>,
}

impl Shared {
    /// How often pictures are wanted, for any reason.
    fn interval(&self) -> Option<Duration> {
        self.scanner
            .interval()
            .or(self.live.then_some(LIVE_INTERVAL))
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Handles an event on the capture thread. The slow parts run without holding the lock,
    /// which the GUI also needs.
    fn receive(&self, event: Event) {
        match event {
            Event::Status(status) => self.lock().status = Some(status),
            Event::RequestFailed(status) => {
                let reason = match status {
                    Status::NotRunning => "the game is not running.".to_owned(),
                    Status::Minimized => "the game is minimized.".to_owned(),
                    Status::Failed(reason) => reason,
                    Status::Ready | Status::Capturing => "no picture arrived.".to_owned(),
                };
                let mut shared = self.lock();
                shared.saving = false;
                shared.save_result = Some(Err(format!("No screenshot saved: {reason}")));
            }
            Event::Picture { image, requested } => {
                let (live, folder) = {
                    let shared = self.lock();
                    (shared.live, shared.folder.clone())
                };
                let preview = live.then(|| shrink(&image));
                let saved = requested.then(|| {
                    save(&folder, &image)
                        .map(|name| format!("Saved {name} in the captures folder."))
                        .map_err(|e| format!("No screenshot saved: {e}"))
                });
                let mut shared = self.lock();
                shared.size = image.dimensions();
                shared.count += 1;
                // The preview may have been turned off in the meantime.
                shared.preview = preview.filter(|_| shared.live);
                if saved.is_some() {
                    shared.saving = false;
                    shared.save_result = saved;
                }
                if shared.scanner.interval().is_some() {
                    shared.unread = Some(image);
                }
            }
        }
        self.wake.notify_one();
    }

    /// The reader thread. `capturer` is `None` if capturing could not start.
    fn read_pictures(&self, capturer: Option<&Capturer>, on_change: impl Fn()) {
        let mut reader = Reader::default();
        let mut interval = None;
        let mut shown = None;
        let mut shared = self.lock();
        while !shared.quit {
            let status = shared.status.clone();
            shared.scanner.tick(status.as_ref(), Instant::now());

            let wanted = shared.interval();
            if wanted != interval {
                interval = wanted;
                if let Some(capturer) = capturer {
                    capturer.set_continuous(wanted);
                }
            }
            if std::mem::take(&mut shared.save_wanted)
                && let Some(capturer) = capturer
            {
                capturer.capture_once();
            }

            let scanner = &shared.scanner;
            let state = Some((scanner.is_scanning(), scanner.problem().cloned()));
            if state != shown {
                shown = state;
                drop(shared);
                on_change();
                shared = self.lock();
                // Something may have changed without the lock, so look again before waiting.
                continue;
            }

            let reading = shared.scanner.interval().is_some();
            match shared.unread.take() {
                Some(image) if reading => {
                    drop(shared);
                    let seen = reader.read(&image);
                    drop(image);
                    shared = self.lock();
                    match seen {
                        Ok(seen) => shared.scanner.saw(seen, Instant::now()),
                        Err(reason) => shared.status = Some(Status::Failed(reason)),
                    }
                    drop(shared);
                    on_change();
                    shared = self.lock();
                }
                // Left over from before the last scan ended.
                Some(_) => {}
                None if reading => {
                    shared = self
                        .wake
                        .wait_timeout(shared, TICK)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                None => {
                    shared = self
                        .wake
                        .wait(shared)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
        // Dropping the capturer waits for its thread, which may be waiting for this lock.
        drop(shared);
    }
}

/// Reads pictures, unless the part that matters is the same as last time.
#[derive(Default)]
struct Reader {
    last: Option<Read>,
}

struct Read {
    size: (u32, u32),
    area: RgbaImage,
    seen: Seen,
}

impl Reader {
    fn read(&mut self, image: &RgbaImage) -> Result<Seen, String> {
        let size = image.dimensions();
        let area = hand_area(size.0, size.1);
        // One pixel more on each side, so rounding never leaves anything out.
        let (left, top) = (area.left.max(1.0) as u32 - 1, area.top.max(1.0) as u32 - 1);
        let (width, height) = (area.width as u32 + 3, area.height as u32 + 3);
        let area = image::imageops::crop_imm(image, left, top, width, height);
        let area = area.to_image();
        if let Some(last) = &self.last
            && last.size == size
            && last.area == area
        {
            return Ok(last.seen.clone());
        }
        let seen = Seen::new(&tob_vision::read(image).map_err(|error| error.to_string())?);
        self.last = Some(Read {
            size,
            area,
            seen: seen.clone(),
        });
        Ok(seen)
    }
}

fn shrink(image: &RgbaImage) -> ColorImage {
    let (width, height) = image.dimensions();
    let (max_width, max_height) = PREVIEW_SIZE;
    let scale = (f64::from(max_width) / f64::from(width))
        .min(f64::from(max_height) / f64::from(height))
        .min(1.0);
    let scaled = |size: u32| ((f64::from(size) * scale) as u32).max(1);
    let small = image::imageops::thumbnail(image, scaled(width), scaled(height));
    let size = [small.width() as usize, small.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, small.as_raw())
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

    #[test]
    fn a_requested_picture_is_saved_without_loss_or_overwriting() {
        let folder = std::env::temp_dir().join(format!("tob-save-test-{}", std::process::id()));
        let game = Game::default();
        game.lock().folder = folder.clone();
        for number in 1..=2 {
            game.save_screenshot();
            assert!(game.is_saving());
            game.receive(Event::Picture {
                image: picture(),
                requested: true,
            });
            assert!(!game.is_saving());
            let name = format!("game-{number:03}-300x200.png");
            assert!(game.save_result().unwrap().unwrap().contains(&name));
            let saved = image::open(folder.join(name)).unwrap().into_rgba8();
            assert_eq!(saved, picture());
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_picture_waits_for_the_reader_only_while_reading() {
        let game = Game::default();
        let give = || {
            game.receive(Event::Picture {
                image: picture(),
                requested: false,
            });
            game.lock().unread.is_some()
        };
        assert!(!give());
        game.scan();
        assert!(give());
        game.letters_edited();
        game.lock().unread = None;
        assert!(!give());
    }

    #[test]
    fn the_hotkey_scans_and_outlives_the_game_connection() {
        let game = Game::default();
        let trigger = game.scan_trigger();
        trigger();
        assert!(game.scan_state().scanning);
        drop(game);
        trigger();
    }

    #[test]
    fn a_picture_without_a_rack_is_read_as_such() {
        let mut reader = Reader::default();
        for size in [(1, 1), (300, 200), (1600, 900), (900, 1600)] {
            let image = RgbaImage::new(size.0, size.1);
            assert_eq!(reader.read(&image), Ok(Seen::NoRack), "{size:?}");
        }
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
    fn live_pictures_are_counted_but_not_saved() {
        let game = Game::default();
        game.lock().folder = PathBuf::from("must-not-be-created");
        game.receive(Event::Status(Status::Capturing));
        game.receive(Event::Picture {
            image: picture(),
            requested: false,
        });
        assert_eq!(game.status_text(), "Capturing the game: 300x200, picture 1");
        assert!(game.save_result().is_none());
        assert!(!Path::new("must-not-be-created").exists());
    }

    #[test]
    fn previews_keep_their_shape_and_are_never_enlarged() {
        assert_eq!(shrink(&RgbaImage::new(2560, 1440)).resolution(), [568, 320]);
        assert_eq!(shrink(&RgbaImage::new(2560, 400)).resolution(), [960, 150]);
        assert_eq!(shrink(&RgbaImage::new(100, 50)).resolution(), [100, 50]);
    }
}
