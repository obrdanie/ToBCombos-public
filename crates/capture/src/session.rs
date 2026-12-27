//! One run of Windows Graphics Capture on one window. It stops after one picture.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use image::RgbaImage;
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl};
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use crate::window::{GameWindow, use_real_pixels};

/// Holds the picture until it is collected.
type Slot = Arc<Mutex<Option<RgbaImage>>>;

pub struct Session {
    pub window: GameWindow,
    pub started: Instant,
    slot: Slot,
    control: CaptureControl<Handler, String>,
}

impl Session {
    /// `on_picture` runs on the capture thread once there is a picture to take.
    pub fn start(
        window: GameWindow,
        on_picture: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let slot = Slot::default();
        let flags = Flags {
            window: SendWindow(window.target()),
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
        let control = Handler::start_free_threaded(Settings::new(
            window.target(),
            cursor,
            border,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Rgba8,
            flags,
        ))
        .map_err(|e| e.to_string())?;
        Ok(Self {
            window,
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

    /// Whether capturing ended by itself: it has its picture, a closed window or an error.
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
    slot: Slot,
    on_picture: Box<dyn Fn() + Send>,
}

struct Handler(Flags);

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Flags;
    type Error = String;

    fn new(context: Context<Flags>) -> Result<Self, String> {
        // Runs on the capture thread, which also measures the window.
        use_real_pixels();
        Ok(Self(context.flags))
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), String> {
        let window = GameWindow::from_target(self.0.window.0);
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

        *self.0.slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(picture);
        control.stop();
        (self.0.on_picture)();
        Ok(())
    }
}
