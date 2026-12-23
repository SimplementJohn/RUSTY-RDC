//! Native window tweaks GPUI has no option for.

use raw_window_handle::HasWindowHandle;

/// The HWND behind a GPUI window, 0 when there is none (tests).
pub fn hwnd(_window: &impl HasWindowHandle) -> isize {
    todo!()
}

/// Sets the title bar and taskbar icon to mstsc's, when available.
pub fn set_app_icon(_hwnd: isize) {
    todo!()
}

/// Greys the maximize button out but keeps it, as mstsc does.
pub fn show_disabled_maximize(_hwnd: isize) {
    todo!()
}

/// Borderless over `(left, top, width, height)` in physical pixels, above the taskbar.
pub fn enter_fullscreen(_hwnd: isize, _bounds: (i32, i32, u32, u32)) {
    todo!()
}

/// Restores what [`enter_fullscreen`] replaced.
pub fn leave_fullscreen(_hwnd: isize) {
    todo!()
}

/// Resizes the client area, in physical pixels, without moving the window.
pub fn set_client_size(_hwnd: isize, _width: u32, _height: u32) {
    todo!()
}

/// Enables or disables a window, for modal dialogs.
pub fn set_enabled(_hwnd: isize, _enabled: bool) {
    todo!()
}

pub fn open_url(_url: &str) {
    todo!()
}
