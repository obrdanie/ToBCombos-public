//! From a picture to letters.

use std::sync::LazyLock;

use image::RgbaImage;

use crate::glyph::{Face, find_face};
use crate::layout::{COLUMNS, LONGEST_WORD, Layout, ROWS, Rect};
use crate::pixels::{brightness, difference, is_neutral, median, sample};
use crate::templates::{TemplateError, Templates, value_of};

/// A letter must look at least this much like its example.
const LEAST_SCORE: f32 = 0.80;
/// Where it differs from another letter, it must be at least this much like the best one, from
/// 0.5 for a tie to 1 for a perfect match.
const LEAST_PREFERENCE: f32 = 0.65;
/// The same score limit for the small number, and how far ahead of the next one it must be.
const LEAST_VALUE_SCORE: f32 = 0.75;
const LEAST_VALUE_LEAD: f32 = 0.08;

/// A possible letter and how well it fits, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guess {
    pub letter: char,
    pub score: f32,
}

/// One letter tile.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub rect: Rect,
    /// The letter, or `None` if it is uncertain. See `best` for the most likely one.
    pub letter: Option<char>,
    pub best: Guess,
    pub second: Guess,
    /// How clearly the best letter beats its closest rival in the places where they differ.
    /// 0.5 is a tie and 1 is as clear as it gets.
    pub preference: f32,
    /// The small number, if it could be read.
    pub value: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SlotContent {
    Tile(Tile),
    /// Unlocked, with no tile.
    Empty,
    Locked,
    /// Something else, such as a tile that is moving or partly covered.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub rect: Rect,
    pub content: SlotContent,
}

/// What one picture shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// The rack is not on screen, or something covers it.
    NoRack,
    Rack {
        /// All slots, left to right and then the second row. An empty rack still has slots.
        slots: Vec<Slot>,
        /// Letters typed but not submitted. `None` stands for a tile that cannot be made out.
        typed: Vec<Option<Tile>>,
    },
}

impl Reading {
    /// Tiles in the rack.
    pub fn rack_tiles(&self) -> impl Iterator<Item = &Tile> {
        let slots = match self {
            Self::NoRack => &[][..],
            Self::Rack { slots, .. } => slots,
        };
        slots.iter().filter_map(|slot| match &slot.content {
            SlotContent::Tile(tile) => Some(tile),
            _ => None,
        })
    }

    /// Tiles of the half-typed word that can be made out.
    pub fn typed_tiles(&self) -> impl Iterator<Item = &Tile> {
        let typed = match self {
            Self::NoRack => &[][..],
            Self::Rack { typed, .. } => typed,
        };
        typed.iter().flatten()
    }

    /// Whether a rack was found and every slot and letter in it is certain.
    pub fn is_certain(&self) -> bool {
        match self {
            Self::NoRack => false,
            Self::Rack { slots, typed } => {
                slots
                    .iter()
                    .all(|slot| slot.content != SlotContent::Unknown)
                    && typed.iter().all(Option::is_some)
                    && self
                        .rack_tiles()
                        .chain(self.typed_tiles())
                        .all(|tile| tile.letter.is_some())
            }
        }
    }
}

/// Reads a picture of the inside of the game window.
pub fn read(image: &RgbaImage) -> Result<Reading, TemplateError> {
    static TEMPLATES: LazyLock<Result<Templates, TemplateError>> =
        LazyLock::new(Templates::embedded);
    match &*TEMPLATES {
        Ok(templates) => Ok(read_with(image, templates)),
        Err(error) => Err(error.clone()),
    }
}

/// The same as [`read`], with other examples of the letters.
pub fn read_with(image: &RgbaImage, templates: &Templates) -> Reading {
    let Some(layout) = Layout::find(image) else {
        return Reading::NoRack;
    };
    let slots = (0..ROWS)
        .flat_map(|row| (0..COLUMNS).map(move |column| (row, column)))
        .map(|(row, column)| {
            let rect = layout.slot(row, column);
            let content = match find_face(image, rect) {
                Some(face) => SlotContent::Tile(identify(&face, rect, templates)),
                None => classify_blank(image, rect, &layout),
            };
            Slot { rect, content }
        })
        .collect::<Vec<_>>();
    if slots
        .iter()
        .all(|slot| slot.content == SlotContent::Unknown)
    {
        return Reading::NoRack;
    }
    let typed = find_typed(image, &layout)
        .into_iter()
        .map(|(rect, face)| face.map(|face| identify(&face, rect, templates)))
        .collect();
    Reading::Rack { slots, typed }
}

/// Sorts a slot without a letter.
fn classify_blank(image: &RgbaImage, rect: Rect, layout: &Layout) -> SlotContent {
    let points = sample(image, rect.part((0.15, 0.3), (0.85, 0.85)), 8, 8);
    let colour = median(&points);
    let plain = points.iter().all(|&point| difference(point, colour) <= 5.0);
    if !plain || !is_neutral(colour) {
        return SlotContent::Unknown;
    }
    match brightness(colour) / brightness(layout.panel) {
        0.80..0.90 => SlotContent::Empty,
        0.96..1.02 => SlotContent::Locked,
        _ => SlotContent::Unknown,
    }
}

/// Finds the typed word above the panel. It is centred, so its length decides where its tiles
/// are. The longest length whose first and last tiles are there is the right one.
fn find_typed(image: &RgbaImage, layout: &Layout) -> Vec<(Rect, Option<Face>)> {
    for count in (1..=LONGEST_WORD).rev() {
        let tiles: Vec<_> = layout
            .typed(count)
            .into_iter()
            .map(|rect| (rect, find_face(image, rect)))
            .collect();
        let found = tiles.iter().filter(|(_, face)| face.is_some()).count();
        let ends = tiles[0].1.is_some() && tiles[count - 1].1.is_some();
        if ends && found * 2 > count {
            return tiles;
        }
    }
    Vec::new()
}

/// Names a letter, unless it is a close call or the small number disagrees.
fn identify(face: &Face, rect: Rect, templates: &Templates) -> Tile {
    let ranked = templates.match_letter(&face.letter);
    let guess = |i: usize| Guess {
        letter: ranked[i].label,
        score: ranked[i].score,
    };
    let (best, second) = (guess(0), guess(1));
    let value = face.value.as_ref().and_then(|shape| {
        let ranked = templates.match_value(shape);
        let (best, next) = (&ranked[0], &ranked[1]);
        let clear = best.score >= LEAST_VALUE_SCORE && best.score - next.score >= LEAST_VALUE_LEAD;
        clear.then_some(best.label)
    });
    let rivals = ranked[1..].iter().map(|rival| rival.beaten_by);
    let preference = rivals.fold(f32::MAX, f32::min);
    let certain = best.score >= LEAST_SCORE
        && preference >= LEAST_PREFERENCE
        && face.has_number
        && value.is_none_or(|value| value == value_of(best.letter));
    Tile {
        rect,
        letter: certain.then_some(best.letter),
        best,
        second,
        preference,
        value,
    }
}

/// Builds examples from pictures whose letters are known. Each label lists the rack's tiles in
/// order and then the typed ones.
impl Templates {
    pub fn build(pictures: &[(RgbaImage, String)]) -> Result<Self, String> {
        let mut faces = Vec::new();
        for (index, (image, label)) in pictures.iter().enumerate() {
            let layout = Layout::find(image).ok_or(format!("picture {index} has no rack"))?;
            let slots = (0..ROWS).flat_map(|row| (0..COLUMNS).map(move |column| (row, column)));
            let found: Vec<Face> = slots
                .filter_map(|(row, column)| find_face(image, layout.slot(row, column)))
                .chain(
                    find_typed(image, &layout)
                        .into_iter()
                        .filter_map(|tile| tile.1),
                )
                .collect();
            let letters: Vec<char> = label.chars().collect();
            if found.len() != letters.len() {
                return Err(format!(
                    "picture {index} has {} tiles, but its label is {label}",
                    found.len()
                ));
            }
            faces.extend(letters.into_iter().zip(found));
        }
        Self::average(&faces).map_err(|error| error.to_string())
    }
}
