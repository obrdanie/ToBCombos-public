//! ToBCombos: lists every word a *Towers of Babble* hand can spell.

mod details;
mod game;
mod hotkey;
#[cfg(test)]
mod live;
mod loader;
mod query;
mod scan;
mod settings;
mod state;
mod ui;

use std::path::{Path, PathBuf};

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 680.0])
            .with_min_inner_size([360.0, 420.0]),
        ..Default::default()
    };
    let folder = data_folder();
    eframe::run_native(
        "ToBCombos",
        options,
        Box::new(|cc| {
            Ok(Box::new(ui::App::new(
                &cc.egui_ctx,
                folder,
                settings::Settings::file(),
            )))
        }),
    )
}

/// The folder given on the command line, or else the repo's root folder, where README.md says to
/// copy the word files.
fn data_folder() -> PathBuf {
    std::env::args_os().nth(1).map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        PathBuf::from,
    )
}
