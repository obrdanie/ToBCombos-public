//! Reads pictures and prints the letters. With `--debug <folder>` it also saves each picture
//! with the boxes, letters and scores drawn on it.
//!
//! `cargo run --release -p tob-vision --example scan -- [--debug out] picture.png...`
//! `--templates file.png` uses other letter shapes than the built-in ones.

use std::error::Error;
use std::path::PathBuf;
use std::time::Instant;

use tob_vision::{Reading, SlotContent, Templates, Tile, annotate, read_with};

fn main() -> Result<(), Box<dyn Error>> {
    let mut debug = None;
    let mut templates = Templates::embedded();
    let mut pictures = Vec::new();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--debug" => debug = arguments.next().map(PathBuf::from),
            "--templates" => {
                let path = arguments.next().ok_or("--templates needs a file")?;
                templates = Templates::from_png(&std::fs::read(path)?);
            }
            _ => pictures.push(PathBuf::from(argument)),
        }
    }
    let templates = templates?;
    if let Some(folder) = &debug {
        std::fs::create_dir_all(folder)?;
    }
    for path in pictures {
        let image = image::open(&path)?.into_rgba8();
        let start = Instant::now();
        let reading = read_with(&image, &templates);
        let time = start.elapsed().as_secs_f32() * 1000.0;
        println!("{} ({time:.1} ms)", path.display());
        describe(&reading);
        if let (Some(folder), Some(name)) = (&debug, path.file_name()) {
            annotate(&image, &reading, &templates).save(folder.join(name))?;
        }
    }
    Ok(())
}

fn describe(reading: &Reading) {
    let Reading::Rack { slots, typed } = reading else {
        println!("  no rack");
        return;
    };
    let rack: String = slots
        .iter()
        .map(|slot| match &slot.content {
            SlotContent::Tile(tile) => symbol(tile),
            SlotContent::Empty => '_',
            SlotContent::Locked => '.',
            SlotContent::Unknown => '#',
        })
        .collect();
    let word: String = typed
        .iter()
        .map(|tile| tile.as_ref().map_or('#', symbol))
        .collect();
    println!("  rack  {rack}\n  typed {word}");
    let tiles = || reading.rack_tiles().chain(reading.typed_tiles());
    if let Some(weakest) = tiles().min_by(|a, b| a.preference.total_cmp(&b.preference)) {
        let score = tiles().map(|tile| tile.best.score).fold(1.0, f32::min);
        let values = tiles().filter(|tile| tile.value.is_some()).count();
        println!(
            "  lowest score {score:.3}, closest call {:.2} ({}, next {}), {values} of {} numbers read",
            weakest.preference,
            weakest.best.letter,
            weakest.second.letter,
            tiles().count()
        );
    }
    for tile in tiles().filter(|tile| tile.letter.is_none()) {
        println!("  uncertain: {tile:?}");
    }
}

/// The letter, in lowercase if it is uncertain.
fn symbol(tile: &Tile) -> char {
    tile.letter.unwrap_or(tile.best.letter.to_ascii_lowercase())
}
