//! One run of Windows Graphics Capture on one window.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl};
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use crate::window::{GameWindow, use_real_pixels};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Stops after one picture.
    Single,
    /// Keeps going, with at least this long between pictures.
    Continuous(Duration),
}

/// Holds the newest picture. An older one that was never collected is dropped.
type Slot = Arc<Mutex<Option<RgbaImage>>>;

pub struct Session {
    pub window: GameWindow,
    pub kind: Kind,
    pub started: Instant,
    slot: Slot,
    control: CaptureControl<Handler, String>,
}

impl Session {
    /// `on_picture` runs on the capture thread each time there is a new picture to take.
    pub fn start(
        window: GameWindow,
        kind: Kind,
        on_picture: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let slot = Slot::default();
        let flags = Flags {
            window: SendWindow(window.target()),
            kind,
            slot: slot.clone(),
            on_picture: Box::new(on_picture),
        };
        // Older versions of Windows cannot change some of these, and asking them to is an error.
        let cursor = match GraphicsCaptureApi::is_cursor_settings_supported() {
            Ok(true) => CursorCaptureSettings::WithoutCursor,
            _ => CursorCaptureSettings::Default,
        };
        let border = match GraphicsCaptureApi::is_border_settings_supported() {
            Ok(true) => DrawBorderSettings::WithoutBorder,
            _ => DrawBorderSettings::Default,
        };
        let interval = match (
            kind,
            GraphicsCaptureApi::is_minimum_update_interval_supported(),
        ) {
            (Kind::Continuous(interval), Ok(true)) => {
                MinimumUpdateIntervalSettings::Custom(interval)
            }
            _ => MinimumUpdateIntervalSettings::Default,
        };
        let control = Handler::start_free_threaded(Settings::new(
            window.target(),
            cursor,
            border,
            SecondaryWindowSettings::Default,
            interval,
            DirtyRegionSettings::Default,
            ColorFormat::Rgba8,
            flags,
        ))
        .map_err(|e| e.to_string())?;
        Ok(Self {
            window,
            kind,
            started: Instant::now(),
            slot,
            control,
        })
    }

    pub fn take_picture(&self) -> Option<RgbaImage> {
        self.slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Whether capturing ended by itself: a finished single capture, a closed window or an error.
    pub fn is_finished(&self) -> bool {
        self.control.is_finished()
    }

    /// Stops and waits for the capture thread. Reports the error that ended it, if any.
    pub fn stop(self) -> Result<(), String> {
        self.control.stop().map_err(|e| e.to_string())
    }
}

/// `Window` is `Send`, but `HWND` is not, so the handle travels in the library's form.
struct SendWindow(windows_capture::window::Window);

struct Flags {
    window: SendWindow,
    kind: Kind,
    slot: Slot,
    on_picture: Box<dyn Fn() + Send>,
}

struct Handler {
    flags: Flags,
    last: Option<Instant>,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Flags;
    type Error = String;

    fn new(context: Context<Flags>) -> Result<Self, String> {
        // Runs on the capture thread, which also measures the window for each frame.
        use_real_pixels();
        Ok(Self {
            flags: context.flags,
            last: None,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), String> {
        // Windows normally spaces frames out itself. This covers versions that cannot, and
        // leaves some slack so a frame that is slightly early is not lost.
        if let (Kind::Continuous(interval), Some(last)) = (self.flags.kind, self.last)
            && last.elapsed() < interval.mul_f32(0.8)
        {
            return Ok(());
        }
        let window = GameWindow::from_target(self.flags.window.0);
        let Some(area) = window.picture_area(frame.width(), frame.height()) else {
            return Ok(());
        };
        let buffer = frame
            .buffer_crop(area.left, area.top, area.right, area.bottom)
            .map_err(|e| e.to_string())?;
        let mut packed = Vec::new();
        let (width, height) = (buffer.width(), buffer.height());
        let mut pixels = buffer.as_nopadding_buffer(&mut packed).to_vec();
        // A game may leave anything in the alpha channel, but its window is always solid.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let picture = RgbaImage::from_raw(width, height, pixels)
            .ok_or("the captured picture has the wrong size")?;

        self.last = Some(Instant::now());
        *self
            .flags
            .slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(picture);
        if self.flags.kind == Kind::Single {
            control.stop();
        }
        (self.flags.on_picture)();
        Ok(())
    }
}
