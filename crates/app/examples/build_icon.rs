//! Draws the app's icon: rows of letter tiles, longest first, like the list of words.
//!
//! `cargo run -p tob-app --example build_icon` writes `icon.ico` and `icon.png` in
//! `crates/app/icon`.

use std::error::Error;
use std::fs::File;
use std::path::Path;

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::{ExtendedColorType, Rgba, RgbaImage};

const BACKGROUND: [f32; 3] = [38.0, 43.0, 54.0];
/// The longest word, at the top.
const BEST: [f32; 3] = [245.0, 176.0, 65.0];
const TILE: [f32; 3] = [240.0, 230.0, 200.0];

/// Picture size, tile size and gap in pixels. Chosen by hand so that small sizes stay sharp.
const SIZES: [(u32, u32, u32); 8] = [
    (16, 4, 1),
    (20, 4, 2),
    (24, 6, 1),
    (32, 6, 3),
    (40, 8, 3),
    (48, 10, 3),
    (64, 14, 4),
    (256, 56, 14),
];

/// Points sampled along each side of a pixel, for smooth corners.
const SAMPLES: u32 = 8;

struct Square {
    x: f32,
    y: f32,
    side: f32,
    radius: f32,
}

impl Square {
    fn contains(&self, x: f32, y: f32) -> bool {
        let half = self.side / 2.0;
        let dx = ((x - self.x - half).abs() - half + self.radius).max(0.0);
        let dy = ((y - self.y - half).abs() - half + self.radius).max(0.0);
        dx.hypot(dy) <= self.radius && dx <= self.radius && dy <= self.radius
    }
}

fn draw(size: u32, tile: u32, gap: u32) -> RgbaImage {
    let margin = (size - 3 * tile - 2 * gap) / 2;
    let background = Square {
        x: 0.0,
        y: 0.0,
        side: size as f32,
        radius: size as f32 * 0.2,
    };
    let mut tiles = Vec::new();
    for row in 0..3 {
        for column in 0..3 - row {
            let square = Square {
                x: (margin + column * (tile + gap)) as f32,
                y: (margin + row * (tile + gap)) as f32,
                side: tile as f32,
                radius: tile as f32 * 0.18,
            };
            tiles.push((square, if row == 0 { BEST } else { TILE }));
        }
    }
    RgbaImage::from_fn(size, size, |px, py| {
        let (mut sum, mut covered) = ([0.0; 3], 0.0);
        for sample in 0..SAMPLES * SAMPLES {
            let at = |pixel: u32, step: u32| pixel as f32 + (step as f32 + 0.5) / SAMPLES as f32;
            let (x, y) = (at(px, sample % SAMPLES), at(py, sample / SAMPLES));
            if background.contains(x, y) {
                let tile = tiles.iter().find(|(square, _)| square.contains(x, y));
                let color = tile.map_or(BACKGROUND, |(_, color)| *color);
                for (total, part) in sum.iter_mut().zip(color) {
                    *total += part;
                }
                covered += 1.0;
            }
        }
        if covered == 0.0 {
            return Rgba([0; 4]);
        }
        let [r, g, b] = sum.map(|total| (total / covered).round() as u8);
        let alpha = covered / (SAMPLES * SAMPLES) as f32 * 255.0;
        Rgba([r, g, b, alpha.round() as u8])
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("icon");
    let pictures = SIZES.map(|(size, tile, gap)| draw(size, tile, gap));
    let frames = pictures
        .iter()
        .map(|p| IcoFrame::as_png(p, p.width(), p.height(), ExtendedColorType::Rgba8))
        .collect::<Result<Vec<_>, _>>()?;
    IcoEncoder::new(File::create(folder.join("icon.ico"))?).encode_images(&frames)?;
    if let Some(largest) = pictures.last() {
        largest.save(folder.join("icon.png"))?;
    }
    println!("Wrote icon.ico and icon.png in {}", folder.display());
    Ok(())
}
