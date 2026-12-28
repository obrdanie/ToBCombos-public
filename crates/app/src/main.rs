//! ToBCombos: lists every word a *Towers of Babble* hand can spell.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod board;
mod combos;
mod details;
mod files;
mod game;
mod hotkey;
#[cfg(test)]
mod live;
mod loader;
mod log;
mod query;
mod scan;
mod settings;
mod state;
mod theme;
mod ui;
mod widgets;
mod words;

use std::process::ExitCode;

use eframe::egui;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};

use settings::{Store, Window};

const TITLE: &str = concat!("ToBCombos ", env!("CARGO_PKG_VERSION"));

fn main() -> ExitCode {
    let files = files::Files::find();
    log::start(files.log.clone());
    let store = Store::open(files.settings.clone());

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([440.0, 680.0])
        .with_min_inner_size([360.0, 480.0]);
    match eframe::icon_data::from_png_bytes(include_bytes!("../icon/icon.png")) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(error) => log::write(&format!("The icon could not be used: {error}")),
    }
    if let Some(window) = store.saved().window.filter(is_on_screen) {
        viewport = viewport
            .with_position([window.x, window.y])
            .with_inner_size([window.width, window.height]);
    }
    if store.saved().always_on_top {
        viewport = viewport.with_always_on_top();
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, files, store)))),
    );
    let Err(error) = result else {
        return ExitCode::SUCCESS;
    };
    // Without a window or a console, this is the only way to say what happened.
    let text = format!("ToBCombos could not open its window: {error}");
    log::write(&text);
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(TITLE)
        .set_description(format!("{text}\n\nUpdating the graphics driver may help."))
        .show();
    ExitCode::FAILURE
}

/// Whether the window's title bar would be on a screen. The screen it was on may be gone.
fn is_on_screen(window: &Window) -> bool {
    let sizes = [window.width, window.height];
    if !sizes.iter().all(|size| (100.0..10_000.0).contains(size)) {
        return false;
    }
    // Before the window exists, Windows counts in points here too, except on a second screen with
    // another scale, where this is only roughly right.
    let title_bar = POINT {
        x: (window.x + window.width / 2.0) as i32,
        y: (window.y + 15.0) as i32,
    };
    !unsafe { MonitorFromPoint(title_bar, MONITOR_DEFAULTTONULL) }.is_invalid()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_would_be_out_of_sight_is_not_restored() {
        let window = |x, width| Window {
            x,
            y: 100.0,
            width,
            height: 600.0,
        };
        assert!(is_on_screen(&window(50.0, 440.0)));
        assert!(!is_on_screen(&window(90_000.0, 440.0)));
        assert!(!is_on_screen(&window(50.0, 0.0)));
        assert!(!is_on_screen(&window(f32::NAN, f32::NAN)));
    }
}
