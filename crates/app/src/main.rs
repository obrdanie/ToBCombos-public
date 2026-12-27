//! ToBCombos: lists every word a *Towers of Babble* hand can spell.

mod details;
mod files;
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

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 680.0])
            .with_min_inner_size([360.0, 420.0]),
        ..Default::default()
    };
    let files = files::Files::find();
    eframe::run_native(
        "ToBCombos",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, files)))),
    )
}
