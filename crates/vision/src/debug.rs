//! Draws what was read on top of the picture, to see why something went wrong.

use image::{Rgba, RgbaImage};

use crate::glyph::{HEIGHT, WIDTH};
use crate::layout::Rect;
use crate::reader::{Reading, SlotContent, Tile};
use crate::templates::Templates;

const CERTAIN: Rgba<u8> = Rgba([0, 140, 0, 255]);
const UNCERTAIN: Rgba<u8> = Rgba([220, 0, 0, 255]);
const EMPTY: Rgba<u8> = Rgba([0, 90, 220, 255]);
const LOCKED: Rgba<u8> = Rgba([170, 170, 170, 255]);

/// Digits 0 to 9, three points wide and five high, one row per number.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

/// Copies the picture and draws a box around each slot: green for a certain letter, red for an
/// uncertain one or an unknown slot, blue for empty and grey for locked. Each tile also shows
/// the best letter and, in percent, its score and the score of the second-best letter.
pub fn annotate(image: &RgbaImage, reading: &Reading, templates: &Templates) -> RgbaImage {
    let mut canvas = image.clone();
    let Reading::Rack { slots, typed } = reading else {
        return canvas;
    };
    for slot in slots {
        match &slot.content {
            SlotContent::Tile(tile) => draw_tile(&mut canvas, tile, templates),
            SlotContent::Empty => outline(&mut canvas, slot.rect, EMPTY),
            SlotContent::Locked => outline(&mut canvas, slot.rect, LOCKED),
            SlotContent::Unknown => outline(&mut canvas, slot.rect, UNCERTAIN),
        }
    }
    for tile in typed.iter().flatten() {
        draw_tile(&mut canvas, tile, templates);
    }
    canvas
}

fn draw_tile(canvas: &mut RgbaImage, tile: &Tile, templates: &Templates) {
    let colour = if tile.letter.is_some() {
        CERTAIN
    } else {
        UNCERTAIN
    };
    outline(canvas, tile.rect, colour);
    let (left, top) = (tile.rect.left as i32 + 4, tile.rect.top as i32 + 4);
    if let Some(shape) = templates.letter_shape(tile.best.letter) {
        for y in 0..HEIGHT / 2 {
            for x in 0..WIDTH / 2 {
                if shape.0[y * 2 * WIDTH + x * 2] > 0.5 {
                    put(canvas, left - 6 + x as i32, top + y as i32, colour);
                }
            }
        }
    }
    let size = if tile.rect.width > 60.0 { 2 } else { 1 };
    let bottom = (tile.rect.top + tile.rect.height) as i32 - 5 * size - 4;
    number(canvas, tile.best.score, left, bottom, size, colour);
    number(
        canvas,
        tile.second.score,
        left + 10 * size,
        bottom,
        size,
        colour,
    );
}

/// Writes a score as two digits of a percentage.
fn number(canvas: &mut RgbaImage, score: f32, x: i32, y: i32, size: i32, colour: Rgba<u8>) {
    let percent = (score * 100.0).clamp(0.0, 99.0) as usize;
    for (place, digit) in [percent / 10, percent % 10].into_iter().enumerate() {
        for (row, bits) in DIGITS[digit].into_iter().enumerate() {
            for column in 0..3 {
                if bits >> (2 - column) & 1 == 0 {
                    continue;
                }
                for i in 0..size * size {
                    let dx = (place as i32 * 4 + column) * size + i % size;
                    let dy = row as i32 * size + i / size;
                    put(canvas, x + dx, y + dy, colour);
                }
            }
        }
    }
}

fn outline(canvas: &mut RgbaImage, rect: Rect, colour: Rgba<u8>) {
    let (left, top) = (rect.left as i32, rect.top as i32);
    let (right, bottom) = (left + rect.width as i32, top + rect.height as i32);
    for inset in 0..2 {
        for x in left..=right {
            put(canvas, x, top + inset, colour);
            put(canvas, x, bottom - inset, colour);
        }
        for y in top..=bottom {
            put(canvas, left + inset, y, colour);
            put(canvas, right - inset, y, colour);
        }
    }
}

fn put(canvas: &mut RgbaImage, x: i32, y: i32, colour: Rgba<u8>) {
    if let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y))
        && let Some(pixel) = canvas.get_pixel_mut_checked(x, y)
    {
        *pixel = colour;
    }
}
