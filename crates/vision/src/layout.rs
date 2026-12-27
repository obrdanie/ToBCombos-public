//! Where the rack is. The game draws its interface for 2560x1440, scales it to fit the window,
//! centres it sideways and fixes it to the bottom edge.

use image::RgbaImage;

use crate::pixels::{Colour, at, brightness, difference, is_neutral, median};

pub const COLUMNS: usize = 17;
pub const ROWS: usize = 2;
/// The game accepts words of up to 15 letters.
pub const LONGEST_WORD: usize = 15;

const DESIGN: (f32, f32) = (2560.0, 1440.0);
/// Lines on both sides of the rack, as the x of their middle.
const DIVIDERS: (f32, f32) = (684.5, 2205.5);
/// Left and top of the first slot.
const FIRST_SLOT: (f32, f32) = (725.0, 1251.0);
const SLOT_SIZE: f32 = 76.0;
const SLOT_STEP: (f32, f32) = (85.4, 86.0);
/// Middle of the typed word.
const TYPED_MIDDLE: (f32, f32) = (1325.0, 1065.5);
const TYPED_SIZE: f32 = 94.0;
const TYPED_STEP: f32 = 106.6;
/// Everything that is ever looked at, as left, top and right. It reaches down to the bottom edge.
const HAND_AREA: (f32, f32, f32) = (505.0, 990.0, 2225.0);
/// The panel is unreadably dark below this.
const DARKEST_PANEL: f32 = 60.0;

/// A square or rectangle in the picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    /// A point inside, where (0, 0) is the top left and (1, 1) the bottom right.
    pub fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x * self.width, self.top + y * self.height)
    }

    /// The part between two points given as in [`Rect::point`].
    pub fn part(&self, from: (f32, f32), to: (f32, f32)) -> Rect {
        let (left, top) = self.point(from.0, from.1);
        Rect {
            left,
            top,
            width: (to.0 - from.0) * self.width,
            height: (to.1 - from.1) * self.height,
        }
    }
}

/// The part of a picture of this size that decides the reading: the rack and the typed word.
/// Two pictures of the same size that are equal there give the same letters.
pub fn hand_area(width: u32, height: u32) -> Rect {
    let layout = Layout::expected(width as f32, height as f32);
    let (left, top) = layout.place(HAND_AREA.0, HAND_AREA.1);
    let (right, bottom) = layout.place(HAND_AREA.2, DESIGN.1);
    Rect {
        left,
        top,
        width: right - left,
        height: bottom - top,
    }
}

/// The rack's place in one picture.
pub struct Layout {
    scale: f32,
    left: f32,
    bottom: f32,
    /// The panel's colour. An overlay can darken it.
    pub panel: Colour,
}

impl Layout {
    /// Where the rack should be in a picture of this size, without looking at it.
    fn expected(width: f32, height: f32) -> Self {
        let scale = (width / DESIGN.0).min(height / DESIGN.1);
        Self {
            scale,
            left: (width - DESIGN.0 * scale) / 2.0,
            bottom: height,
            panel: [0.0; 3],
        }
    }

    /// Finds the rack panel, or gives `None` if it is not on screen or something covers it.
    pub fn find(image: &RgbaImage) -> Option<Self> {
        let (width, height) = (image.width() as f32, image.height() as f32);
        if width < 320.0 || height < 180.0 {
            return None;
        }
        let mut layout = Self::expected(width, height);

        // The strips above, between and below the slot rows are always plain panel.
        let strips: Vec<Colour> = [1241.0, 1430.0]
            .into_iter()
            .flat_map(|y| (0..60).map(move |i| (700.0 + i as f32 * 25.0, y)))
            .map(|(x, y)| layout.colour(image, x, y))
            .collect();
        let panel = median(&strips);
        if brightness(panel) < DARKEST_PANEL || !is_neutral(panel) {
            return None;
        }
        let plain = strips
            .iter()
            .filter(|&&colour| difference(colour, panel) <= 3.0)
            .count();
        if plain * 100 < strips.len() * 95 {
            return None;
        }
        layout.panel = panel;

        // Measuring the dividers proves this is the rack and corrects small errors in the sums.
        let left = layout.find_divider(image, DIVIDERS.0)?;
        let right = layout.find_divider(image, DIVIDERS.1)?;
        let measured = (right - left) / (DIVIDERS.1 - DIVIDERS.0);
        layout.scale = measured;
        layout.left = left - DIVIDERS.0 * measured;
        Some(layout)
    }

    /// Finds a thin vertical line near design position `x` that is darker than the panel, and
    /// gives its middle in the picture.
    fn find_divider(&self, image: &RgbaImage, x: f32) -> Option<f32> {
        let (expected, _) = self.place(x, 0.0);
        let reach = (8.0 * self.scale).max(4.0) as i32;
        let limit = brightness(self.panel) * 0.93;
        let (mut total, mut weight) = (0.0, 0.0);
        for offset in -reach..=reach {
            let column = expected.floor() + offset as f32 + 0.5;
            let is_line = [1215.0, 1290.0, 1345.0, 1400.0].into_iter().all(|y| {
                let (_, y) = self.place(x, y);
                brightness(at(image, column, y)) < limit
            });
            if is_line {
                let (_, y) = self.place(x, 1345.0);
                let darkness = brightness(self.panel) - brightness(at(image, column, y));
                total += column * darkness;
                weight += darkness;
            }
        }
        // A wide dark area is something else.
        let lines_wide = weight / brightness(self.panel) / 0.3;
        (weight > 0.0 && lines_wide <= (5.0 * self.scale).max(3.0)).then(|| total / weight)
    }

    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.left + x * self.scale,
            self.bottom - (DESIGN.1 - y) * self.scale,
        )
    }

    fn colour(&self, image: &RgbaImage, x: f32, y: f32) -> Colour {
        let (x, y) = self.place(x, y);
        at(image, x, y)
    }

    fn square(&self, x: f32, y: f32, size: f32) -> Rect {
        let (left, top) = self.place(x, y);
        Rect {
            left,
            top,
            width: size * self.scale,
            height: size * self.scale,
        }
    }

    pub fn slot(&self, row: usize, column: usize) -> Rect {
        self.square(
            FIRST_SLOT.0 + column as f32 * SLOT_STEP.0,
            FIRST_SLOT.1 + row as f32 * SLOT_STEP.1,
            SLOT_SIZE,
        )
    }

    /// Where the tiles are when `count` letters are typed. The word is centred.
    pub fn typed(&self, count: usize) -> Vec<Rect> {
        let first = TYPED_MIDDLE.0 - (count as f32 - 1.0) / 2.0 * TYPED_STEP;
        (0..count)
            .map(|i| {
                self.square(
                    first + i as f32 * TYPED_STEP - TYPED_SIZE / 2.0,
                    TYPED_MIDDLE.1 - TYPED_SIZE / 2.0,
                    TYPED_SIZE,
                )
            })
            .collect()
    }
}
