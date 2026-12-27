//! Finding the game's window and measuring it.

use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClientRect, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};
use windows_capture::window::Window;

/// Makes this thread see window sizes in real pixels, whatever the display scaling is.
pub fn use_real_pixels() {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// A window of the wanted program.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GameWindow {
    hwnd: HWND,
    process: u32,
}

impl GameWindow {
    /// The largest visible top-level window belonging to a program, given its file name.
    pub fn find(program: &str) -> Option<Self> {
        let mut windows: Vec<HWND> = Vec::new();
        // Fails only if the callback stops early, which it never does.
        let _ = unsafe {
            EnumWindows(
                Some(collect_window),
                LPARAM(std::ptr::from_mut(&mut windows) as isize),
            )
        };
        windows
            .into_iter()
            .filter(|&hwnd| unsafe {
                // Owned windows are dialogs, and tool windows are palettes and helpers.
                IsWindowVisible(hwnd).as_bool()
                    && GetWindow(hwnd, GW_OWNER).is_err()
                    && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize == 0
            })
            .map(|hwnd| Self {
                hwnd,
                process: process_of(hwnd),
            })
            .filter(|window| {
                program_name(window.process).is_some_and(|name| name.eq_ignore_ascii_case(program))
            })
            .max_by_key(Self::area)
    }

    /// Whether the window still exists. Windows can reuse a handle, so this checks its owner too.
    pub fn exists(&self) -> bool {
        let open = unsafe { IsWindow(Some(self.hwnd)) }.as_bool();
        open && process_of(self.hwnd) == self.process
    }

    pub fn is_minimized(&self) -> bool {
        unsafe { IsIconic(self.hwnd).as_bool() }
    }

    /// The handle in the form the capture library wants.
    pub fn target(&self) -> Window {
        Window::from_raw_hwnd(self.hwnd.0)
    }

    pub fn from_target(target: Window) -> Self {
        let hwnd = HWND(target.as_raw_hwnd());
        Self {
            hwnd,
            process: process_of(hwnd),
        }
    }

    fn area(&self) -> i64 {
        let mut rect = RECT::default();
        match unsafe { GetWindowRect(self.hwnd, &mut rect) } {
            Ok(()) => i64::from(rect.right - rect.left) * i64::from(rect.bottom - rect.top),
            Err(_) => 0,
        }
    }

    /// Where the game's picture sits inside a captured frame, leaving out the title bar and
    /// borders. `None` if there is nothing to show.
    pub fn picture_area(&self, frame_width: u32, frame_height: u32) -> Option<Area> {
        if self.is_minimized() {
            return None;
        }
        // A captured frame covers the visible frame, without the invisible resize borders.
        let mut frame = RECT::default();
        let mut client = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            DwmGetWindowAttribute(
                self.hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                std::ptr::from_mut(&mut frame).cast::<c_void>(),
                size_of::<RECT>() as u32,
            )
            .ok()?;
            GetClientRect(self.hwnd, &mut client).ok()?;
            ClientToScreen(self.hwnd, &mut origin).ok().ok()?;
        }
        Area::clamped(
            (origin.x - frame.left, origin.y - frame.top),
            (client.right, client.bottom),
            (frame_width, frame_height),
        )
    }

    /// The size of the game's picture, if it can be read.
    pub fn picture_size(&self) -> Option<(u32, u32)> {
        let mut client = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut client) }.ok()?;
        Some((
            u32::try_from(client.right).ok()?,
            u32::try_from(client.bottom).ok()?,
        ))
    }
}

/// Part of a frame. The right and bottom edges are not included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Area {
    /// Keeps only what lies inside the frame. `None` if nothing does.
    fn clamped(origin: (i32, i32), size: (i32, i32), frame: (u32, u32)) -> Option<Self> {
        let clamp = |value: i32, max: u32| u32::try_from(value.max(0)).map_or(0, |v| v.min(max));
        let area = Self {
            left: clamp(origin.0, frame.0),
            top: clamp(origin.1, frame.1),
            right: clamp(origin.0.saturating_add(size.0), frame.0),
            bottom: clamp(origin.1.saturating_add(size.1), frame.1),
        };
        (area.left < area.right && area.top < area.bottom).then_some(area)
    }
}

unsafe extern "system" fn collect_window(hwnd: HWND, list: LPARAM) -> BOOL {
    // `list` is the vector that `find` passes to `EnumWindows`, which outlives the call.
    unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(hwnd);
    true.into()
}

/// The process that owns a window, or 0 if the window is gone.
fn process_of(hwnd: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    process
}

/// The file name of a running program, such as `TowersOfBabble.exe`.
fn program_name(process: u32) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
    }
    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    Some(Path::new(&path).file_name()?.to_str()?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borders_and_title_bar_are_left_out() {
        let area = Area::clamped((1, 31), (800, 600), (802, 632)).unwrap();
        assert_eq!(
            (area.left, area.top, area.right, area.bottom),
            (1, 31, 801, 631)
        );
    }

    #[test]
    fn an_area_never_leaves_the_frame() {
        let area = Area::clamped((-8, -8), (900, 700), (800, 600)).unwrap();
        assert_eq!(
            (area.left, area.top, area.right, area.bottom),
            (0, 0, 800, 600)
        );
        assert_eq!(Area::clamped((0, 0), (0, 0), (800, 600)), None);
        assert_eq!(Area::clamped((900, 0), (10, 10), (800, 600)), None);
    }

    #[test]
    fn this_program_has_a_name_and_a_missing_one_has_no_window() {
        let name = program_name(std::process::id()).unwrap();
        assert!(name.ends_with(".exe"), "{name}");
        assert!(GameWindow::find("no-such-program.exe").is_none());
    }
}
