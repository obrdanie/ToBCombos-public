//! A plain window with a known picture, used in place of the game.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::thread;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateSolidBrush, DIB_RGB_COLORS,
    DeleteObject, EndPaint, FillRect, HDC, InvalidateRect, PAINTSTRUCT, SetDIBitsToDevice,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetMessageW, MSG, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, SetTimer,
    ShowWindow, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_PAINT, WM_TIMER,
    WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, w};

/// Side of the squares in the picture.
const SQUARE: i32 = 40;
/// Drawn one pixel wide along every edge, so a wrong crop is easy to notice.
const EDGE: [u8; 3] = [255, 0, 255];

static TICKS: AtomicU32 = AtomicU32::new(0);
static ANIMATED: AtomicBool = AtomicBool::new(false);
/// Shown instead of the squares, if there is one.
static PICTURE: Mutex<Option<Picture>> = Mutex::new(None);

struct Picture {
    width: i32,
    height: i32,
    /// Blue, green, red and an unused byte for each pixel.
    pixels: Vec<u8>,
}

/// Shows a picture, given as RGBA, in a window opened with [`open`].
#[allow(dead_code)]
pub fn show_picture(hwnd: isize, width: u32, height: u32, rgba: &[u8]) {
    let swap = |pixel: &[u8; 4]| [pixel[2], pixel[1], pixel[0], 0];
    *PICTURE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Picture {
        width: width as i32,
        height: height as i32,
        pixels: rgba.as_chunks::<4>().0.iter().flat_map(swap).collect(),
    });
    let _ = unsafe { InvalidateRect(Some(HWND(hwnd as *mut _)), None, false) };
}

fn draw_picture(canvas: HDC, picture: &Picture) {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: picture.width,
            // Negative means the first row is at the top.
            biHeight: -picture.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let (width, height) = (picture.width as u32, picture.height as u32);
    let pixels = picture.pixels.as_ptr().cast();
    unsafe {
        SetDIBitsToDevice(
            canvas,
            0,
            0,
            width,
            height,
            0,
            0,
            0,
            height,
            pixels,
            &info,
            DIB_RGB_COLORS,
        )
    };
}

/// The colour the window shows at a position. Every row and column of squares is different.
pub fn color_at(x: i32, y: i32, width: i32, height: i32) -> [u8; 3] {
    if x == 0 || y == 0 || x == width - 1 || y == height - 1 {
        return EDGE;
    }
    square_color(x / SQUARE, y / SQUARE)
}

fn square_color(column: i32, row: i32) -> [u8; 3] {
    let shade = |value: i32, step: i32| ((value * step) % 256) as u8;
    let blue = if (column + row) % 2 == 0 { 40 } else { 200 };
    [shade(column, 37), shade(row, 53), blue]
}

/// Opens a window whose inside has this size, and runs it on its own thread until it is closed.
/// `animated` redraws the top-left square about 60 times a second, as a game would.
pub fn open(title: &str, width: i32, height: i32, animated: bool) -> isize {
    ANIMATED.store(animated, Ordering::Relaxed);
    let (sender, receiver) = channel();
    let title = HSTRING::from(title);
    thread::spawn(move || unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(None).unwrap();
        let class = w!("TobStandIn");
        // Fails if another window registered it already, which is fine.
        RegisterClassW(&WNDCLASSW {
            // Redraw everything after a resize, or the old edge lines stay on screen.
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let (outer_width, outer_height) = outer_size(width, height);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            &title,
            WS_OVERLAPPEDWINDOW,
            60,
            60,
            outer_width,
            outer_height,
            None,
            None,
            Some(module.into()),
            None,
        )
        .unwrap();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if animated {
            SetTimer(Some(hwnd), 1, 16, None);
        }
        sender.send(hwnd.0 as isize).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    });
    receiver.recv().unwrap()
}

/// The full window size needed for an inside of this size.
pub fn outer_size(width: i32, height: i32) -> (i32, i32) {
    let mut rect = RECT {
        right: width,
        bottom: height,
        ..Default::default()
    };
    unsafe {
        AdjustWindowRectExForDpi(
            &mut rect,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE(0),
            GetDpiForSystem(),
        )
        .unwrap();
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let canvas = BeginPaint(hwnd, &mut paint);
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client).unwrap();
                draw(canvas, client.right, client.bottom, paint.rcPaint);
                let _ = EndPaint(hwnd, &paint);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_TIMER => {
                TICKS.fetch_add(1, Ordering::Relaxed);
                let square = RECT {
                    right: SQUARE,
                    bottom: SQUARE,
                    ..Default::default()
                };
                let _ = InvalidateRect(Some(hwnd), Some(&square), false);
            }
            WM_CLOSE => DestroyWindow(hwnd).unwrap(),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

fn draw(canvas: HDC, width: i32, height: i32, dirty: RECT) {
    let fill = |left, top, right, bottom, [r, g, b]: [u8; 3]| unsafe {
        let rect = RECT {
            left,
            top,
            right,
            bottom,
        };
        let color = u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16;
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(canvas, &rect, brush);
        let _ = DeleteObject(brush.into());
    };
    if let Some(picture) = &*PICTURE.lock().unwrap_or_else(PoisonError::into_inner) {
        return draw_picture(canvas, picture);
    }
    for row in dirty.top / SQUARE..=(dirty.bottom - 1) / SQUARE {
        for column in dirty.left / SQUARE..=(dirty.right - 1) / SQUARE {
            let (x, y) = (column * SQUARE, row * SQUARE);
            fill(x, y, x + SQUARE, y + SQUARE, square_color(column, row));
        }
    }
    if ANIMATED.load(Ordering::Relaxed) {
        let shade = TICKS.load(Ordering::Relaxed) as u8;
        fill(0, 0, SQUARE, SQUARE, [shade, shade, shade]);
    }
    fill(0, 0, width, 1, EDGE);
    fill(0, height - 1, width, height, EDGE);
    fill(0, 0, 1, height, EDGE);
    fill(width - 1, 0, width, height, EDGE);
}
