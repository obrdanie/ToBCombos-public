//! Connects the game capture thread to the app. No drawing code.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use eframe::egui::{self, ColorImage};
use tob_capture::{Capturer, Event, GAME_PROCESS, RgbaImage, Status};

const LIVE_INTERVAL: Duration = Duration::from_millis(500);
/// Largest size of the preview picture. Shrinking it first keeps the GUI thread free.
const PREVIEW_SIZE: (u32, u32) = (960, 320);

/// The capture thread and what it last reported.
pub struct Game {
    /// `None` if the thread could not start, and in tests.
    capturer: Option<Capturer>,
    shared: Arc<Mutex<Shared>>,
    live: bool,
}

struct Shared {
    status: Option<Status>,
    /// Size of the last picture and how many there have been.
    size: (u32, u32),
    count: u64,
    /// The newest picture that has not been drawn yet.
    preview: Option<ColorImage>,
    saving: bool,
    save_result: Option<Result<String, String>>,
    folder: PathBuf,
}

impl Default for Game {
    /// Not connected to a game.
    fn default() -> Self {
        Self {
            capturer: None,
            shared: Arc::new(Mutex::new(Shared {
                status: None,
                size: (0, 0),
                count: 0,
                preview: None,
                saving: false,
                save_result: None,
                folder: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures"),
            })),
            live: false,
        }
    }
}

impl Game {
    /// Starts looking for the game. Captures nothing until asked.
    pub fn start(ctx: &egui::Context) -> Self {
        let mut game = Self::default();
        let (shared, ctx) = (game.shared.clone(), ctx.clone());
        let started = Capturer::start(GAME_PROCESS, move |event| {
            receive(&shared, event);
            ctx.request_repaint();
        });
        match started {
            Ok(capturer) => game.capturer = Some(capturer),
            Err(error) => game.lock().status = Some(Status::Failed(error.to_string())),
        }
        game
    }

    pub fn is_live(&self) -> bool {
        self.live
    }

    pub fn set_live(&mut self, live: bool) {
        self.live = live;
        if !live {
            self.lock().preview = None;
        }
        if let Some(capturer) = &self.capturer {
            capturer.set_continuous(live.then_some(LIVE_INTERVAL));
        }
    }

    /// Captures one picture and writes it to the captures folder.
    pub fn save_screenshot(&self) {
        let mut shared = self.lock();
        shared.saving = true;
        shared.save_result = None;
        drop(shared);
        if let Some(capturer) = &self.capturer {
            capturer.capture_once();
        }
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

    fn lock(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }

    #[cfg(test)]
    pub fn receive(&self, event: Event) {
        receive(&self.shared, event);
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Handles an event on the capture thread. The slow parts run without holding the lock, which
/// the GUI also needs.
fn receive(shared: &Mutex<Shared>, event: Event) {
    match event {
        Event::Status(status) => lock(shared).status = Some(status),
        Event::RequestFailed(status) => {
            let reason = match status {
                Status::NotRunning => "the game is not running.".to_owned(),
                Status::Minimized => "the game is minimized.".to_owned(),
                Status::Failed(reason) => reason,
                Status::Ready | Status::Capturing => "no picture arrived.".to_owned(),
            };
            let mut shared = lock(shared);
            shared.saving = false;
            shared.save_result = Some(Err(format!("No screenshot saved: {reason}")));
        }
        Event::Picture { image, requested } => {
            let preview = shrink(&image);
            let folder = {
                let mut shared = lock(shared);
                shared.size = image.dimensions();
                shared.count += 1;
                shared.preview = Some(preview);
                shared.folder.clone()
            };
            if requested {
                let result = save(&folder, &image)
                    .map(|name| format!("Saved {name} in the captures folder."))
                    .map_err(|e| format!("No screenshot saved: {e}"));
                let mut shared = lock(shared);
                shared.saving = false;
                shared.save_result = Some(result);
            }
        }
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
