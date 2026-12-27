//! Opens a window with a test picture, to try the app without the game.
//!
//! Build it, copy it to a file named `TowersOfBabble.exe` and run that, optionally with a width
//! and height. The app then treats it as the game.

#[path = "../tests/support/mod.rs"]
#[allow(dead_code)]
mod support;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

fn main() {
    let mut sizes = std::env::args()
        .skip(1)
        .filter_map(|text| text.parse().ok());
    let width = sizes.next().unwrap_or(1280);
    let height = sizes.next().unwrap_or(720);
    let hwnd = support::open("Stand-in for the game", width, height, true);
    while unsafe { IsWindow(Some(HWND(hwnd as *mut _))) }.as_bool() {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}
