//! Small helpers for looking at colours.

use image::RgbaImage;

use crate::layout::Rect;

pub type Colour = [f32; 3];

/// The colour at a place, clamped to the picture.
pub fn at(image: &RgbaImage, x: f32, y: f32) -> Colour {
    let x = (x.max(0.0) as u32).min(image.width() - 1);
    let y = (y.max(0.0) as u32).min(image.height() - 1);
    let [r, g, b, _] = image.get_pixel(x, y).0;
    [r.into(), g.into(), b.into()]
}

pub fn brightness([r, g, b]: Colour) -> f32 {
    (r + g + b) / 3.0
}

/// Largest difference in any one channel.
pub fn difference(a: Colour, b: Colour) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}

/// Whether a colour is close to grey.
pub fn is_neutral(colour: Colour) -> bool {
    let highest = colour.into_iter().fold(f32::MIN, f32::max);
    let lowest = colour.into_iter().fold(f32::MAX, f32::min);
    highest - lowest <= 6.0
}

/// The middle value of each channel. `colours` must not be empty.
pub fn median(colours: &[Colour]) -> Colour {
    std::array::from_fn(|channel| {
        let mut values: Vec<f32> = colours.iter().map(|colour| colour[channel]).collect();
        values.sort_by(f32::total_cmp);
        values[values.len() / 2]
    })
}

/// Colours on an evenly spaced grid of `columns` by `rows` points inside `rect`.
pub fn sample(image: &RgbaImage, rect: Rect, columns: u32, rows: u32) -> Vec<Colour> {
    let place = |i: u32, count: u32| (i as f32 + 0.5) / count as f32;
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .map(|(column, row)| {
            let (x, y) = rect.point(place(column, columns), place(row, rows));
            at(image, x, y)
        })
        .collect()
}
