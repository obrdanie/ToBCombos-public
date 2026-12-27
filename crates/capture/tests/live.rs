//! Tests against a real window on the desktop, standing in for the game.
//!
//! They open windows on the screen, so they only run when asked:
//! `cargo test -p tob-capture -- --ignored --test-threads=1 --nocapture`

mod support;

use std::sync::mpsc::{Receiver, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tob_capture::{Capturer, Event, RgbaImage, Status};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, IsWindow, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, ShowWindow, WM_CLOSE,
};

const LIMIT: Duration = Duration::from_secs(6);
const INTERVAL: Duration = Duration::from_millis(500);

struct Window(HWND);

impl Window {
    fn open(width: i32, height: i32, animated: bool) -> Self {
        let hwnd = support::open("ToBCombos test", width, height, animated);
        // Lets the opening animation finish.
        sleep(Duration::from_millis(500));
        Self(HWND(hwnd as *mut _))
    }

    fn show(&self, how: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
        let _ = unsafe { ShowWindow(self.0, how) };
    }

    fn resize(&self, width: i32, height: i32) {
        let (width, height) = support::outer_size(width, height);
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe { SetWindowPos(self.0, None, 0, 0, width, height, flags) }.unwrap();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { PostMessageW(Some(self.0), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        while unsafe { IsWindow(Some(self.0)) }.as_bool() {
            sleep(Duration::from_millis(10));
        }
    }
}

fn watch() -> (Capturer, Receiver<Event>) {
    let program = std::env::current_exe().unwrap();
    let program = program.file_name().unwrap().to_str().unwrap();
    let (sender, receiver) = channel();
    let capturer = Capturer::start(program, move |event| {
        let _ = sender.send(event);
    });
    (capturer.unwrap(), receiver)
}

/// Waits for the first event that `pick` accepts.
fn wait_for<T>(events: &Receiver<Event>, what: &str, pick: impl Fn(Event) -> Option<T>) -> T {
    let end = Instant::now() + LIMIT;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let event = events
            .recv_timeout(left)
            .unwrap_or_else(|e| panic!("no {what}: {e}"));
        if let Some(found) = pick(event) {
            return found;
        }
    }
}

fn wait_for_status(events: &Receiver<Event>, wanted: &Status) {
    wait_for(events, &format!("{wanted:?}"), |event| {
        matches!(event, Event::Status(status) if status == *wanted).then_some(())
    });
}

fn wait_for_size(events: &Receiver<Event>, size: (u32, u32)) -> RgbaImage {
    wait_for(
        events,
        &format!("picture of {size:?}"),
        |event| match event {
            Event::Picture { image, .. } if image.dimensions() == size => Some(image),
            _ => None,
        },
    )
}

fn capture(capturer: &Capturer, events: &Receiver<Event>) -> RgbaImage {
    capturer.capture_once();
    wait_for(events, "requested picture", |event| match event {
        Event::Picture {
            image,
            requested: true,
        } => Some(image),
        Event::RequestFailed(status) => panic!("{status:?}"),
        _ => None,
    })
}

/// Compares every pixel, except near the corners, which Windows 11 rounds off.
fn check(image: &RgbaImage) {
    let (width, height) = image.dimensions();
    let near_edge = |at: u32, size: u32| at < 12 || at >= size - 12;
    for (x, y, pixel) in image.enumerate_pixels() {
        if near_edge(x, width) && near_edge(y, height) {
            continue;
        }
        let [r, g, b] = support::color_at(x as i32, y as i32, width as i32, height as i32);
        assert_eq!(pixel.0, [r, g, b, 255], "at {x}, {y} of {width}x{height}");
    }
}

#[test]
#[ignore = "opens windows"]
fn single_captures_are_exact_at_any_size() {
    let window = Window::open(800, 600, false);
    let (capturer, events) = watch();
    // 801 and 1023 are not multiples of the row alignment graphics cards use.
    for (width, height) in [(800, 600), (801, 533), (1023, 700), (1500, 640)] {
        window.resize(width, height);
        sleep(Duration::from_millis(300));
        let start = Instant::now();
        let image = capture(&capturer, &events);
        println!("{width}x{height}: {:.0?}", start.elapsed());
        assert_eq!(image.dimensions(), (width as u32, height as u32));
        check(&image);
    }

    window.show(SW_MAXIMIZE);
    sleep(Duration::from_millis(600));
    let image = capture(&capturer, &events);
    println!("maximized: {:?}", image.dimensions());
    check(&image);
}

#[test]
#[ignore = "opens windows"]
fn nothing_is_captured_until_asked() {
    let _window = Window::open(640, 480, true);
    let (capturer, events) = watch();
    wait_for_status(&events, &Status::Ready);
    sleep(Duration::from_secs(1));
    assert!(events.try_recv().is_err());

    capture(&capturer, &events);
    wait_for_status(&events, &Status::Ready);
    sleep(Duration::from_secs(1));
    assert!(events.try_recv().is_err());
}

#[test]
#[ignore = "opens windows"]
fn a_covered_window_is_still_captured() {
    let _window = Window::open(640, 480, false);
    let cover = Window::open(1000, 800, false);
    let size = support::outer_size(1000, 800);
    unsafe {
        SetWindowPos(
            cover.0,
            Some(HWND_TOPMOST),
            0,
            0,
            size.0,
            size.1,
            SWP_NOACTIVATE,
        )
    }
    .unwrap();
    // The cover belongs to the same program and is larger, so it would be picked. Hide it from
    // the search by making it a different kind of window.
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, SetWindowLongPtrW, WS_EX_TOOLWINDOW,
    };
    unsafe { SetWindowLongPtrW(cover.0, GWL_EXSTYLE, WS_EX_TOOLWINDOW.0 as isize) };
    sleep(Duration::from_millis(300));

    let (capturer, events) = watch();
    let image = capture(&capturer, &events);
    assert_eq!(image.dimensions(), (640, 480));
    check(&image);
}

#[test]
#[ignore = "opens windows"]
fn continuous_capture_recovers_by_itself() {
    let (capturer, events) = watch();
    wait_for_status(&events, &Status::NotRunning);
    capturer.capture_once();
    wait_for(&events, "refusal", |event| {
        matches!(event, Event::RequestFailed(Status::NotRunning)).then_some(())
    });

    capturer.set_continuous(Some(INTERVAL));
    let window = Window::open(640, 480, false);
    check(&wait_for_size(&events, (640, 480)));

    // The window draws nothing after the resize, so this needs the restart in the worker.
    window.resize(900, 500);
    check(&wait_for_size(&events, (900, 500)));

    window.show(SW_MINIMIZE);
    wait_for_status(&events, &Status::Minimized);
    capturer.capture_once();
    wait_for(&events, "refusal", |event| {
        matches!(event, Event::RequestFailed(Status::Minimized)).then_some(())
    });
    window.show(SW_SHOWNOACTIVATE);
    wait_for_size(&events, (900, 500));

    drop(window);
    wait_for_status(&events, &Status::NotRunning);
    let _again = Window::open(700, 420, false);
    check(&wait_for_size(&events, (700, 420)));

    capturer.set_continuous(None);
    wait_for_status(&events, &Status::Ready);
}

#[test]
#[ignore = "opens windows"]
fn continuous_capture_keeps_to_its_interval() {
    let _window = Window::open(640, 480, true);
    let (capturer, events) = watch();
    capturer.set_continuous(Some(INTERVAL));
    wait_for_size(&events, (640, 480));
    sleep(Duration::from_secs(5));
    let pictures = events
        .try_iter()
        .filter(|event| matches!(event, Event::Picture { .. }))
        .count();
    println!("{pictures} pictures in 5 seconds");
    assert!((7..=12).contains(&pictures), "{pictures}");
    // A single capture works in the middle and does not end the continuous one.
    capture(&capturer, &events);
    wait_for_size(&events, (640, 480));
}
