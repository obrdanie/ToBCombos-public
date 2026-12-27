//! Reads real pictures of the game. The letter shapes come only from pictures marked "train",
//! so accuracy is measured on the others.
//!
//! The pictures are not in the repo, because they show the game. Without any of them these tests
//! are skipped with a message. If only some are missing, the tests fail.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use image::{Rgba, imageops};
use tob_vision::{Reading, RgbaImage, SlotContent, Tile, hand_area, read};

struct Fixture {
    name: String,
    training: bool,
    /// One character per slot, `_` for empty, without the locked slots at the end.
    rack: String,
    typed: String,
}

impl Fixture {
    fn image(&self) -> RgbaImage {
        load(&self.name)
    }

    fn tiles(&self) -> Vec<char> {
        let slots = self.rack.chars().filter(|&slot| slot != '_');
        slots.chain(self.typed.chars()).collect()
    }
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Whether to skip a test because this copy of the repo has no pictures.
fn no_pictures() -> bool {
    let missing = fixtures()
        .iter()
        .all(|fixture| !folder().join(&fixture.name).exists());
    if missing {
        eprintln!("SKIPPED: no pictures in {}", folder().display());
    }
    missing
}

fn load(name: &str) -> RgbaImage {
    image::open(folder().join(name)).unwrap().into_rgba8()
}

fn fixtures() -> Vec<Fixture> {
    let labels = std::fs::read(folder().join("labels.json")).unwrap();
    let labels: serde_json::Value = serde_json::from_slice(&labels).unwrap();
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    labels
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, label)| Fixture {
            name: name.clone(),
            training: text(&label["use"]) == "train",
            rack: text(&label["rack"]),
            typed: text(&label["typed"]),
        })
        .collect()
}

fn symbol(tile: &Tile) -> char {
    tile.letter.unwrap_or('?')
}

fn slots(reading: &Reading) -> String {
    let Reading::Rack { slots, .. } = reading else {
        return "no rack".to_owned();
    };
    slots
        .iter()
        .map(|slot| match &slot.content {
            SlotContent::Tile(tile) => symbol(tile),
            SlotContent::Empty => '_',
            SlotContent::Locked => '.',
            SlotContent::Unknown => '#',
        })
        .collect()
}

fn typed(reading: &Reading) -> String {
    let Reading::Rack { typed, .. } = reading else {
        return String::new();
    };
    typed
        .iter()
        .map(|tile| tile.as_ref().map_or('#', symbol))
        .collect()
}

/// Paints a rectangle given as fractions of the picture.
fn cover(image: &mut RgbaImage, from: (f32, f32), to: (f32, f32), colour: [u8; 3]) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let [r, g, b] = colour;
    for y in (from.1 * height) as u32..(to.1 * height) as u32 {
        for x in (from.0 * width) as u32..(to.0 * width) as u32 {
            image.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
}

#[test]
fn every_slot_is_found() {
    if no_pictures() {
        return;
    }
    for fixture in fixtures() {
        let reading = read(&fixture.image()).unwrap();
        let shape = |text: &str| -> String {
            let one = |slot| if "_.#".contains(slot) { slot } else { 'x' };
            text.chars().map(one).collect()
        };
        let expected = format!("{:.<34}", fixture.rack);
        assert_eq!(
            shape(&slots(&reading)),
            shape(&expected),
            "{}",
            fixture.name
        );
        assert_eq!(
            typed(&reading).len(),
            fixture.typed.len(),
            "{}",
            fixture.name
        );
    }
}

/// The app skips reading when this area has not changed, so nothing else may matter.
#[test]
fn only_the_hand_area_decides_the_reading() {
    if no_pictures() {
        return;
    }
    for fixture in fixtures() {
        let image = fixture.image();
        let area = hand_area(image.width(), image.height());
        let mut masked = image.clone();
        for (x, y, pixel) in masked.enumerate_pixels_mut() {
            let across = (area.left..area.left + area.width).contains(&(x as f32));
            let down = (area.top..area.top + area.height).contains(&(y as f32));
            if !(across && down) {
                *pixel = Rgba([255, 0, 255, 255]);
            }
        }
        assert_eq!(read(&masked), read(&image), "{}", fixture.name);
    }
}

/// Shows the numbers with `cargo test -p tob-vision held_out -- --nocapture`.
#[test]
fn held_out_letters_are_read() {
    if no_pictures() {
        return;
    }
    let mut counts: BTreeMap<char, (usize, usize)> = ('A'..='Z').map(|c| (c, (0, 0))).collect();
    let mut wrong = Vec::new();
    for fixture in fixtures().iter().filter(|fixture| !fixture.training) {
        let reading = read(&fixture.image()).unwrap();
        let found: Vec<&Tile> = reading.rack_tiles().chain(reading.typed_tiles()).collect();
        assert_eq!(found.len(), fixture.tiles().len(), "{}", fixture.name);
        for (tile, expected) in found.into_iter().zip(fixture.tiles()) {
            let (right, total) = counts.get_mut(&expected).unwrap();
            *total += 1;
            if tile.letter == Some(expected) {
                *right += 1;
            } else {
                println!("{}: {expected} was read as {tile:?}", fixture.name);
            }
            if tile.letter.is_some_and(|letter| letter != expected) {
                wrong.push((fixture.name.clone(), expected));
            }
        }
    }
    for (letter, (right, total)) in &counts {
        println!("{letter}: {right} of {total}");
    }
    let right: usize = counts.values().map(|count| count.0).sum();
    let total: usize = counts.values().map(|count| count.1).sum();
    println!("all: {right} of {total}");
    assert!(wrong.is_empty(), "wrong but confident: {wrong:?}");
    assert!(right * 100 >= total * 99, "{right} of {total}");
    assert!(counts.values().all(|count| count.1 > 0), "{counts:?}");
}

#[test]
fn pictures_without_a_rack_give_no_letters() {
    if no_pictures() {
        return;
    }
    let plain = |colour: [u8; 4]| RgbaImage::from_pixel(1280, 720, Rgba(colour));
    assert_eq!(read(&plain([0, 0, 0, 255])).unwrap(), Reading::NoRack);
    assert_eq!(read(&plain([240, 240, 240, 255])).unwrap(), Reading::NoRack);
    assert_eq!(read(&RgbaImage::new(0, 0)).unwrap(), Reading::NoRack);
    assert_eq!(read(&RgbaImage::new(3, 2)).unwrap(), Reading::NoRack);

    // The level menu. It has no letters, so it is not in labels.json.
    assert_eq!(read(&load("menu-void.png")).unwrap(), Reading::NoRack);

    for fixture in fixtures() {
        // The map alone, without the panel.
        let image = fixture.image();
        let (width, height) = image.dimensions();
        let map = imageops::crop_imm(&image, 0, 0, width, height * 3 / 4).to_image();
        assert_eq!(read(&map).unwrap(), Reading::NoRack, "{}", fixture.name);

        // A menu over the whole panel, or over just the rack.
        for colour in [
            [20, 30, 40],
            [240, 240, 240],
            [255, 255, 255],
            [245, 235, 210],
        ] {
            let mut image = image.clone();
            cover(&mut image, (0.0, 0.7), (1.0, 1.0), colour);
            assert_eq!(read(&image).unwrap(), Reading::NoRack, "{}", fixture.name);
            let mut image = fixture.image();
            cover(&mut image, (0.1, 0.5), (0.9, 1.0), colour);
            assert_eq!(read(&image).unwrap(), Reading::NoRack, "{}", fixture.name);
        }
    }
}

#[test]
fn partly_covered_tiles_are_never_misread() {
    if no_pictures() {
        return;
    }
    let clean = load("test-many.png");
    let expected: Vec<char> = "TONABMDQANBQ".chars().collect();
    let mut touched = 0;
    for colour in [[255, 255, 255], [20, 30, 40], [232, 221, 167]] {
        for step in 0..38 {
            // A box inside the rack that hides the tiles from below, from above or from the left.
            // One that crosses the panel's edge makes the whole rack unreadable instead.
            let edge = 0.8685 + step as f32 * 0.0014;
            let side = 0.32 + step as f32 * 0.0014;
            for (from, to) in [
                ((0.32, edge), (0.5, 0.95)),
                ((0.32, 0.8685), (0.5, edge)),
                ((0.32, 0.8685), (side, 0.95)),
            ] {
                let mut image = clean.clone();
                cover(&mut image, from, to, colour);
                let Reading::Rack { slots, .. } = read(&image).unwrap() else {
                    panic!("no rack at step {step}");
                };
                for (slot, expected) in slots.iter().zip(&expected) {
                    let SlotContent::Tile(tile) = &slot.content else {
                        touched += 1;
                        continue;
                    };
                    let misread = tile.letter.is_some_and(|letter| letter != *expected);
                    assert!(
                        !misread,
                        "{expected} at step {step} of {colour:?}: {tile:?}"
                    );
                }
            }
        }
    }
    assert!(touched > 100, "the box hardly hid anything");
}

#[test]
fn an_empty_rack_is_not_a_missing_rack() {
    if no_pictures() {
        return;
    }
    let mut image = load("test-small-1.png");
    let Reading::Rack { slots: before, .. } = read(&image).unwrap() else {
        panic!("no rack");
    };
    let (width, height) = (image.width() as f32, image.height() as f32);
    for slot in before.iter().take(12) {
        let from = (slot.rect.left / width, slot.rect.top / height);
        let to = (
            (slot.rect.left + slot.rect.width) / width,
            (slot.rect.top + slot.rect.height) / height,
        );
        cover(&mut image, from, to, [205, 205, 205]);
    }
    let reading = read(&image).unwrap();
    assert_eq!(
        slots(&reading),
        format!("{}{}", "_".repeat(12), ".".repeat(22))
    );
    assert!(reading.is_certain());
}

#[test]
fn the_second_row_is_read() {
    if no_pictures() {
        return;
    }
    // No picture with letters in the second row exists yet, so copy some tiles there.
    let mut image = load("test-many.png");
    let Reading::Rack { slots: found, .. } = read(&image).unwrap() else {
        panic!("no rack");
    };
    for column in 0..12 {
        let (from, to) = (found[column].rect, found[17 + column].rect);
        let tile = imageops::crop_imm(
            &image,
            from.left as u32,
            from.top as u32,
            from.width as u32,
            from.height as u32,
        )
        .to_image();
        imageops::replace(&mut image, &tile, to.left as i64, to.top as i64);
    }
    let row = "TONABMDQANBQ.....";
    assert_eq!(slots(&read(&image).unwrap()), format!("{row}{row}"));
}

#[test]
fn an_unknown_symbol_is_uncertain() {
    if no_pictures() {
        return;
    }
    let clean = load("test-many.png");
    let Reading::Rack { slots: found, .. } = read(&clean).unwrap() else {
        panic!("no rack");
    };
    // A star, a filled square, a ring and an upside-down T, drawn where the letter would be.
    let inside: [fn(f32, f32) -> bool; 4] = [
        |x, y| x.abs() + y.abs() < 1.0 && (x * y).abs() < 0.06,
        |x, y| x.abs() < 0.9 && y.abs() < 0.9,
        |x, y| (0.6..1.0).contains(&(x * x + y * y)) && (x > -0.3 || y > 0.5),
        |x, y| y.abs() < 1.0 && (x.abs() < 0.2 || y > 0.65) && x.abs() < 0.8,
    ];
    for (index, inside) in inside.into_iter().enumerate() {
        let mut image = clean.clone();
        let rect = found[0].rect;
        let middle = (rect.left + rect.width / 2.0, rect.top + rect.height / 2.0);
        for y in 0..rect.height as u32 {
            for x in 0..rect.width as u32 {
                let (x, y) = (rect.left as u32 + x, rect.top as u32 + y);
                let reach = rect.width * 0.22;
                let dx = (x as f32 - middle.0) / reach;
                let dy = (y as f32 - middle.1) / reach;
                let ink = inside(dx, dy);
                let colour = if ink {
                    [0, 0, 0, 255]
                } else {
                    [232, 221, 167, 255]
                };
                image.put_pixel(x, y, Rgba(colour));
            }
        }
        let reading = read(&image).unwrap();
        let first = slots(&reading).chars().next().unwrap();
        assert!("?#".contains(first), "symbol {index} was read as {first}");
        assert!(!reading.is_certain());
    }
}

/// `cargo test --release -p tob-vision speed -- --ignored --nocapture`
#[test]
#[ignore = "only meaningful in a release build"]
fn speed() {
    if no_pictures() {
        return;
    }
    let mut times = Vec::new();
    for fixture in fixtures() {
        let image = fixture.image();
        for _ in 0..10 {
            let start = Instant::now();
            read(&image).unwrap();
            times.push(start.elapsed().as_secs_f32() * 1000.0);
        }
    }
    times.sort_by(f32::total_cmp);
    let (median, worst) = (times[times.len() / 2], times[times.len() - 1]);
    println!("median {median:.1} ms, worst {worst:.1} ms");
    assert!(worst < 100.0);
}
