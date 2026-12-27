//! Tests the whole path from a window on the screen to letters, with a stand-in for the game.
//!
//! It opens a window and needs the pictures in `crates/vision/tests/fixtures`, so it only runs
//! when asked: `cargo test -p tob-app live -- --ignored --nocapture`

#[path = "../../capture/tests/support/mod.rs"]
#[allow(dead_code)]
mod support;

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use tob_capture::RgbaImage;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, SW_MINIMIZE, SW_SHOWNOACTIVATE, ShowWindow, WM_CLOSE,
};

use crate::game::Game;
use crate::scan::{Letter, Problem};

const LIMIT: Duration = Duration::from_secs(5);

fn fixture(name: &str) -> RgbaImage {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vision/tests/fixtures");
    let image = image::open(folder.join(name)).expect("the fixture pictures are needed");
    image.into_rgba8()
}

/// Waits until `check` gives something, and says how long that took.
fn wait<T>(what: &str, check: impl Fn() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = check() {
            println!("{what}: {:.0?}", start.elapsed());
            return found;
        }
        assert!(start.elapsed() < LIMIT, "{what} did not happen");
        sleep(Duration::from_millis(5));
    }
}

fn letters(game: &Game) -> Option<String> {
    let hand = game.take_hand()?;
    let letters = hand.iter().map(|letter| match letter {
        Letter::Sure(letter) => *letter,
        Letter::Unsure(_) => '?',
    });
    Some(letters.collect())
}

#[test]
#[ignore = "opens a window"]
fn live_scanning() {
    let first = fixture("test-small-1.png");
    let (width, height) = first.dimensions();
    let hwnd = support::open("ToBCombos live test", width as i32, height as i32, false);
    let show = |image: &RgbaImage| {
        support::show_picture(hwnd, image.width(), image.height(), image.as_raw());
    };
    show(&first);
    sleep(Duration::from_millis(500));

    let program = std::env::current_exe().unwrap();
    let program = program.file_name().unwrap().to_str().unwrap().to_owned();
    let game = Game::start_for(&program, || {});
    let problem = |wanted: Problem| {
        let state = game.scan_state();
        (state.problem == Some(wanted)).then_some(())
    };

    // Nothing is captured until asked.
    sleep(Duration::from_millis(1500));
    assert_eq!(game.status_text(), "Game found");
    assert_eq!(letters(&game), None);

    for (name, expected) in [
        ("test-small-1.png", "VGNEOXTRHAGU"),
        ("test-small-2.png", "MTILTSOJRVYS"),
    ] {
        show(&fixture(name));
        sleep(Duration::from_millis(300));
        game.scan();
        assert_eq!(wait("scan", || letters(&game)), expected);
        // Capturing stops by itself after the one picture.
        wait("capture stops", || {
            (game.status_text() == "Game found").then_some(())
        });
    }

    show(&RgbaImage::new(width, height));
    sleep(Duration::from_millis(300));
    game.scan();
    wait("scan sees no rack", || problem(Problem::NoRack));

    let window = HWND(hwnd as *mut _);
    let _ = unsafe { ShowWindow(window, SW_MINIMIZE) };
    sleep(Duration::from_millis(500));
    game.scan();
    wait("scan sees minimized", || problem(Problem::Minimized));
    show(&first);
    let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    sleep(Duration::from_millis(500));
    game.scan();
    assert_eq!(
        wait("scan after restoring", || letters(&game)),
        "VGNEOXTRHAGU"
    );

    let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    sleep(Duration::from_millis(500));
    game.scan();
    wait("scan sees no game", || problem(Problem::NotRunning));
}
