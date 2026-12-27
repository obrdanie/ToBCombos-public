//! Cuts the letter and the small number out of a tile and gives them a standard size.

use image::RgbaImage;

use crate::layout::Rect;
use crate::pixels::{Colour, at, brightness, difference, median, sample};

/// Size of a normalized shape. The height is always filled; the width keeps its proportions.
pub const WIDTH: usize = 48;
pub const HEIGHT: usize = 32;
/// Numbers with fewer pixels than this from top to bottom are too blurred to tell 3 from 8.
const SMALLEST_NUMBER: usize = 6;

/// How dark each point of a letter or number is: 0 is tile, 1 is ink.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape(pub Vec<f32>);

/// How far to move a shape, as points to the right and down.
pub type Shift = (i32, i32);

const SHIFTS: [Shift; 9] = [
    (0, 0),
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// A shape cut out of a picture.
pub struct Cutout {
    pub shape: Shape,
    /// Its height in the picture, in pixels. A small one is blurred.
    pub pixels: f32,
}

impl Shape {
    /// How alike two shapes are, from 0 to 1, and the shift that fits best. Allows a shift of
    /// one point in any direction.
    pub fn similarity(&self, other: &Shape) -> (f32, Shift) {
        SHIFTS
            .into_iter()
            .map(|shift| (self.similarity_at(other, shift), shift))
            .fold(
                (0.0, (0, 0)),
                |best, next| {
                    if next.0 > best.0 { next } else { best }
                },
            )
    }

    /// Whether this shape is more like `one` or `other`, looking only at where those two differ:
    /// 1 is exactly like `one`, 0 is exactly like `other` and 0.5 is halfway.
    pub fn preference(&self, one: &Shape, other: &Shape, shift: Shift) -> f32 {
        let (mut along, mut length) = (0.0, 0.0);
        for (i, (one, other)) in one.0.iter().zip(&other.0).enumerate() {
            let (x, y) = ((i % WIDTH) as i32, (i / WIDTH) as i32);
            let apart = one - other;
            along += (self.get(x - shift.0, y - shift.1) - other) * apart;
            length += apart * apart;
        }
        if length > 0.0 { along / length } else { 0.5 }
    }

    fn get(&self, x: i32, y: i32) -> f32 {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            self.0[y as usize * WIDTH + x as usize]
        } else {
            0.0
        }
    }

    /// How a shape taken from something `from` pixels high would look at `pixels` high.
    pub fn blurred(&self, from: f32, pixels: f32) -> Shape {
        let spread = |pixels: f32| (HEIGHT as f32 / pixels).powi(2);
        let extra = (spread(pixels) - spread(from)).max(0.0).sqrt();
        if extra < 0.3 {
            return self.clone();
        }
        // Weights for points at a distance of 0, 1, 2... under a box `extra` wide.
        let weights: Vec<f32> = (0..=(extra / 2.0 + 0.5) as i32)
            .map(|i| ((extra / 2.0 + 0.5 - i as f32).min(1.0) / extra).max(0.0))
            .collect();
        let middle = 1.0 - 2.0 * weights[1..].iter().sum::<f32>();
        let blur = |from: &Shape, dx: i32, dy: i32| {
            let points = (0..(WIDTH * HEIGHT) as i32)
                .map(|i| {
                    let (x, y) = (i % WIDTH as i32, i / WIDTH as i32);
                    let sides = (1i32..).zip(&weights[1..]).map(|(i, weight)| {
                        weight
                            * (from.get(x + dx * i, y + dy * i) + from.get(x - dx * i, y - dy * i))
                    });
                    middle * from.get(x, y) + sides.sum::<f32>()
                })
                .collect();
            Shape(points)
        };
        blur(&blur(self, 1, 0), 0, 1)
    }

    fn similarity_at(&self, other: &Shape, (dx, dy): Shift) -> f32 {
        let (mut apart, mut total) = (0.0, 0.0);
        for (i, &a) in self.0.iter().enumerate() {
            let b = other.get((i % WIDTH) as i32 + dx, (i / WIDTH) as i32 + dy);
            apart += (a - b).abs();
            total += a + b;
        }
        if total > 0.0 {
            1.0 - apart / total
        } else {
            0.0
        }
    }
}

/// What was found on something that looks like a tile.
pub struct Face {
    pub letter: Cutout,
    /// Whether there is anything where the small number should be. Every tile has one, so
    /// without it part of the tile is hidden.
    pub has_number: bool,
    /// The small number, if it is large enough to read.
    pub value: Option<Cutout>,
}

/// Looks for a tile in `rect`: a plain background with one dark letter in the middle.
pub fn find_face(image: &RgbaImage, rect: Rect) -> Option<Face> {
    let background = background(image, rect)?;
    // A tile under the mouse is lifted a little, so look slightly outside.
    let ink = Ink::new(image, rect.part((-0.02, -0.08), (1.02, 1.0)), background);

    let size = rect.height;
    let letter = ink
        .parts(0.5)
        .into_iter()
        .filter(|part| {
            let (x, y) = part.middle();
            let (x, y) = (
                (x + ink.left - rect.left) / size,
                (y + ink.top - rect.top) / size,
            );
            let height = part.height() as f32 / size;
            (0.35..0.65).contains(&x)
                && (0.35..0.65).contains(&y)
                && (0.36..0.62).contains(&height)
                && part.width() as f32 / size < 0.75
        })
        .max_by_key(|part| part.area)?;

    // The number is small and thin, so it can fall apart, and 10 is always two parts.
    let number = ink
        .parts(0.3)
        .into_iter()
        .filter(|part| {
            let (x, y) = part.middle();
            let (x, y) = (
                (x + ink.left - rect.left) / size,
                (y + ink.top - rect.top) / size,
            );
            (0.68..0.95).contains(&x)
                && (0.7..0.94).contains(&y)
                && (part.height() as f32) < 0.24 * size
                && (part.width() as f32) < 0.24 * size
        })
        .reduce(Part::join);
    let has_number = number.is_some();
    let number = number.filter(|part| {
        let height = part.height() as f32 / size;
        part.height() >= SMALLEST_NUMBER && (0.08..0.24).contains(&height)
    });
    Some(Face {
        letter: ink.shape(&letter),
        has_number,
        value: number.map(|part| ink.shape(&part)),
    })
}

/// The tile's colour, if the area around the letter is plain.
fn background(image: &RgbaImage, rect: Rect) -> Option<Colour> {
    let mut points = sample(image, rect.part((0.12, 0.12), (0.88, 0.2)), 12, 2);
    points.extend(sample(image, rect.part((0.1, 0.2), (0.17, 0.85)), 2, 12));
    points.extend(sample(image, rect.part((0.83, 0.2), (0.9, 0.66)), 2, 8));
    points.extend(sample(image, rect.part((0.12, 0.8), (0.65, 0.88)), 10, 2));
    let colour = median(&points);
    let plain = points
        .iter()
        .filter(|&&point| difference(point, colour) <= 10.0)
        .count();
    (plain * 100 >= points.len() * 90).then_some(colour)
}

/// How dark each pixel of an area is, from 0 (background) to 1 (black).
struct Ink {
    left: f32,
    top: f32,
    width: usize,
    height: usize,
    dark: Vec<f32>,
}

impl Ink {
    fn new(image: &RgbaImage, area: Rect, background: Colour) -> Self {
        let (left, top) = (area.left.floor(), area.top.floor());
        let (width, height) = (area.width.ceil() as usize, area.height.ceil() as usize);
        let light = brightness(background).max(1.0);
        let dark = (0..width * height)
            .map(|i| {
                let (x, y) = (left + (i % width) as f32, top + (i / width) as f32);
                (1.0 - brightness(at(image, x, y)) / light).clamp(0.0, 1.0)
            })
            .collect();
        Self {
            left,
            top,
            width,
            height,
            dark,
        }
    }

    /// Groups of touching pixels darker than `limit`.
    fn parts(&self, limit: f32) -> Vec<Part> {
        let mut seen = vec![false; self.dark.len()];
        let mut parts = Vec::new();
        let mut open = Vec::new();
        for start in 0..self.dark.len() {
            if seen[start] || self.dark[start] < limit {
                continue;
            }
            seen[start] = true;
            open.push(start);
            let mut part = Part::at(start % self.width, start / self.width);
            while let Some(i) = open.pop() {
                let (x, y) = (i % self.width, i / self.width);
                part.add(x, y);
                for ny in y.saturating_sub(1)..(y + 2).min(self.height) {
                    for nx in x.saturating_sub(1)..(x + 2).min(self.width) {
                        let next = ny * self.width + nx;
                        if !seen[next] && self.dark[next] >= limit {
                            seen[next] = true;
                            open.push(next);
                        }
                    }
                }
            }
            parts.push(part);
        }
        parts
    }

    fn get(&self, x: i32, y: i32) -> f32 {
        if (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y) {
            self.dark[y as usize * self.width + x as usize]
        } else {
            0.0
        }
    }

    /// Resizes a part to the standard height, centred sideways, by averaging the area under
    /// each point.
    fn shape(&self, part: &Part) -> Cutout {
        const STEPS: usize = 4;
        let (left, right) = (part.left as i32, part.right as i32);
        let (top, bottom) = (part.top as i32, part.bottom as i32);
        let row = |y: i32| (left..=right).map(|x| self.get(x, y)).fold(0.0, f32::max);
        let column = |x: i32| (top..=bottom).map(|y| self.get(x, y)).fold(0.0, f32::max);
        // How dark the strokes usually are. In a small window the game draws them grey, with
        // only a few black pixels, so the darkest pixel says little.
        let mut strokes: Vec<f32> = (top..=bottom)
            .flat_map(|y| (left..=right).map(move |x| (x, y)))
            .map(|(x, y)| self.get(x, y))
            .collect();
        let darkest = strokes.iter().copied().fold(0.01, f32::max);
        strokes.retain(|&dark| dark > darkest * 0.5);
        strokes.sort_by(f32::total_cmp);
        let typical = strokes.get(strokes.len() / 2).copied().unwrap_or(darkest);
        // An edge usually falls inside a pixel, which is then partly dark. Adding up the last
        // two pixels gives the edge's real place.
        let edge =
            |outer: f32, inner: f32| (outer / typical).min(1.0) + (inner / typical).min(1.0) - 1.0;
        let upper = top as f32 - edge(row(top - 1), row(top));
        let lower = (bottom + 1) as f32 + edge(row(bottom + 1), row(bottom));
        let first = left as f32 - edge(column(left - 1), column(left));
        let last = (right + 1) as f32 + edge(column(right + 1), column(right));

        let height = lower - upper;
        let step = height / HEIGHT as f32;
        let start = (first + last) / 2.0 - WIDTH as f32 / 2.0 * step;
        // Anything outside the part, such as the number, must not leak in.
        let inside = |x: f32| x >= (left - 1) as f32 && x < (right + 2) as f32;
        let mut shape = Vec::with_capacity(WIDTH * HEIGHT);
        for row in 0..HEIGHT {
            for column in 0..WIDTH {
                let mut total = 0.0;
                for i in 0..STEPS * STEPS {
                    let part_of = |i: usize| (i as f32 + 0.5) / STEPS as f32;
                    let x = start + (column as f32 + part_of(i % STEPS)) * step;
                    let y = upper + (row as f32 + part_of(i / STEPS)) * step;
                    if inside(x) {
                        total += self.smooth(x, y);
                    }
                }
                shape.push((total / (STEPS * STEPS) as f32 / typical).min(1.0));
            }
        }
        Cutout {
            shape: Shape(shape),
            pixels: height,
        }
    }

    /// The darkness at a place between pixels.
    fn smooth(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x - 0.5, y - 0.5);
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        let (left, top) = (left as i32, top as i32);
        let upper = self.get(left, top) * (1.0 - fx) + self.get(left + 1, top) * fx;
        let lower = self.get(left, top + 1) * (1.0 - fx) + self.get(left + 1, top + 1) * fx;
        upper * (1.0 - fy) + lower * fy
    }
}

/// The box around a group of dark pixels.
struct Part {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    area: usize,
}

impl Part {
    fn at(x: usize, y: usize) -> Self {
        Self {
            left: x,
            right: x,
            top: y,
            bottom: y,
            area: 0,
        }
    }

    fn add(&mut self, x: usize, y: usize) {
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
        self.area += 1;
    }

    fn join(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            right: self.right.max(other.right),
            top: self.top.min(other.top),
            bottom: self.bottom.max(other.bottom),
            area: self.area + other.area,
        }
    }

    fn width(&self) -> usize {
        self.right - self.left + 1
    }

    fn height(&self) -> usize {
        self.bottom - self.top + 1
    }

    fn middle(&self) -> (f32, f32) {
        (
            (self.left + self.right + 1) as f32 / 2.0,
            (self.top + self.bottom + 1) as f32 / 2.0,
        )
    }
}
