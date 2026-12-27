//! Stored examples of each letter and number.

use std::fmt;
use std::io::Cursor;

use image::{GrayImage, ImageFormat, Luma};

use crate::glyph::{Cutout, Face, HEIGHT, Shape, WIDTH};

/// The numbers seen on tiles.
const VALUES: [u8; 7] = [1, 2, 3, 4, 5, 8, 10];
const COUNT: usize = 26 + VALUES.len() + 26;

/// Letters under this height, in pixels, count as small. The game draws them differently: thinner,
/// and with details such as the tail of a Q almost gone.
const SMALL: f32 = 18.0;
/// Typical heights, in pixels, of the examples. They already have the blur of that size.
const LARGE_EXAMPLE: f32 = 30.0;
const SMALL_EXAMPLE: f32 = 15.5;
const VALUE_EXAMPLE: f32 = 7.5;

/// The number on a letter's tile.
pub fn value_of(letter: char) -> u8 {
    match letter {
        'D' | 'G' => 2,
        'B' | 'C' | 'M' | 'P' => 3,
        'F' | 'H' | 'V' | 'W' | 'Y' => 4,
        'K' => 5,
        'J' | 'X' => 8,
        'Q' | 'Z' => 10,
        _ => 1,
    }
}

/// An average example for each letter and number.
pub struct Templates {
    letters: Vec<(char, Shape)>,
    /// Extra examples for small windows. Not every letter needs one.
    small: Vec<(char, Shape)>,
    values: Vec<(u8, Shape)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateError(String);

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The stored letter shapes cannot be used: {}", self.0)
    }
}

impl std::error::Error for TemplateError {}

impl Templates {
    /// The examples built into the program.
    pub fn embedded() -> Result<Self, TemplateError> {
        Self::from_png(include_bytes!("../templates.png"))
    }

    /// Reads a picture written by [`Templates::to_png`]: one shape above the other.
    pub fn from_png(png: &[u8]) -> Result<Self, TemplateError> {
        let picture = image::load_from_memory_with_format(png, ImageFormat::Png)
            .map_err(|error| TemplateError(error.to_string()))?
            .into_luma8();
        if picture.dimensions() != (WIDTH as u32, (HEIGHT * COUNT) as u32) {
            return Err(TemplateError("wrong picture size".to_owned()));
        }
        let mut shapes = picture
            .as_raw()
            .as_chunks::<{ WIDTH * HEIGHT }>()
            .0
            .iter()
            .map(|shape| Shape(shape.iter().map(|&dark| f32::from(dark) / 255.0).collect()));
        Ok(Self {
            letters: ('A'..='Z').zip(shapes.by_ref()).collect(),
            values: VALUES.into_iter().zip(shapes.by_ref()).collect(),
            // A blank place means there is no small example of that letter.
            small: ('A'..='Z')
                .zip(shapes)
                .filter(|(_, shape)| shape.0.iter().any(|&dark| dark > 0.0))
                .collect(),
        })
    }

    pub fn to_png(&self) -> Result<Vec<u8>, TemplateError> {
        let blank = Shape(vec![0.0; WIDTH * HEIGHT]);
        let small = ('A'..='Z').map(|letter| {
            let found = self.small.iter().find(|(label, _)| *label == letter);
            found.map_or(&blank, |(_, shape)| shape)
        });
        let large = self.letters.iter().map(|(_, shape)| shape);
        let values = self.values.iter().map(|(_, shape)| shape);
        let dark: Vec<f32> = large
            .chain(values)
            .chain(small)
            .flat_map(|shape| shape.0.iter().copied())
            .collect();
        let picture = GrayImage::from_fn(WIDTH as u32, (HEIGHT * COUNT) as u32, |x, y| {
            Luma([(dark[y as usize * WIDTH + x as usize] * 255.0).round() as u8])
        });
        let mut png = Cursor::new(Vec::new());
        picture
            .write_to(&mut png, ImageFormat::Png)
            .map_err(|error| TemplateError(error.to_string()))?;
        Ok(png.into_inner())
    }

    /// Averages labelled tiles. Fails if a number, or a letter of normal size, has no example.
    pub(crate) fn average(faces: &[(char, Face)]) -> Result<Self, TemplateError> {
        let example = |letter: char, small: bool| {
            let cutouts = faces
                .iter()
                .filter(|(label, _)| *label == letter)
                .map(|(_, face)| &face.letter)
                .filter(|cutout| (cutout.pixels < SMALL) == small);
            average(cutouts.map(|cutout| &cutout.shape)).map(|shape| (letter, shape))
        };
        let small = ('A'..='Z')
            .filter_map(|letter| example(letter, true))
            .collect();
        let letters = ('A'..='Z')
            .map(|letter| {
                example(letter, false)
                    .ok_or_else(|| TemplateError(format!("no example of {letter}")))
            })
            .collect::<Result<_, _>>()?;
        let values = VALUES
            .into_iter()
            .map(|value| {
                let shapes = faces.iter().filter(|(label, _)| value_of(*label) == value);
                average(shapes.filter_map(|(_, face)| Some(&face.value.as_ref()?.shape)))
                    .map(|shape| (value, shape))
                    .ok_or_else(|| TemplateError(format!("no example of the number {value}")))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            letters,
            small,
            values,
        })
    }

    pub(crate) fn letter_shape(&self, letter: char) -> Option<&Shape> {
        let found = self.letters.iter().find(|(label, _)| *label == letter);
        found.map(|(_, shape)| shape)
    }

    /// Letters with their similarity, best first.
    pub(crate) fn match_letter(&self, cutout: &Cutout) -> Vec<Match<char>> {
        let small = self.small.iter().filter(|_| cutout.pixels < SMALL);
        let large = self
            .letters
            .iter()
            .filter(|(letter, _)| small.clone().all(|(label, _)| label != letter));
        ranked(
            large
                .map(|(letter, shape)| (*letter, shape, LARGE_EXAMPLE))
                .chain(
                    small
                        .clone()
                        .map(|(letter, shape)| (*letter, shape, SMALL_EXAMPLE)),
                ),
            cutout,
        )
    }

    /// Numbers with their similarity, best first.
    pub(crate) fn match_value(&self, cutout: &Cutout) -> Vec<Match<u8>> {
        let values = self.values.iter();
        ranked(
            values.map(|(value, shape)| (*value, shape, VALUE_EXAMPLE)),
            cutout,
        )
    }
}

/// How well one stored example fits.
pub(crate) struct Match<T> {
    pub label: T,
    pub score: f32,
    /// How clearly the best match beats this one in the places where they differ. 0.5 is a tie
    /// and 1 is as clear as it gets.
    pub beaten_by: f32,
}

/// Compares a shape with examples, each given with its height in pixels.
fn ranked<'a, T: Copy>(
    examples: impl Iterator<Item = (T, &'a Shape, f32)>,
    cutout: &Cutout,
) -> Vec<Match<T>> {
    let mut fits: Vec<_> = examples
        .map(|(label, example, pixels)| {
            let example = example.blurred(pixels, cutout.pixels);
            let (score, shift) = cutout.shape.similarity(&example);
            (label, example, score, shift)
        })
        .collect();
    fits.sort_by(|a, b| b.2.total_cmp(&a.2));
    let (best, shift) = (&fits[0].1, fits[0].3);
    fits.iter()
        .map(|(label, example, score, _)| Match {
            label: *label,
            score: *score,
            beaten_by: cutout.shape.preference(best, example, shift),
        })
        .collect()
}

fn average<'a>(shapes: impl Iterator<Item = &'a Shape>) -> Option<Shape> {
    let mut total = vec![0.0; WIDTH * HEIGHT];
    let mut count = 0.0;
    for shape in shapes {
        count += 1.0;
        for (sum, dark) in total.iter_mut().zip(&shape.0) {
            *sum += dark;
        }
    }
    (count > 0.0).then(|| Shape(total.into_iter().map(|sum| sum / count).collect()))
}
