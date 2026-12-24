//! A window over the others that never takes the keyboard, and only exists where it has something to show.
//!
//! These functions make Windows call the window procedure at once, and GPUI cannot take that while it is updating: call
//! them from a task, outside of any `update`.

use std::{cell::RefCell, collections::HashMap};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn},
    UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetCursorPos, GetWindowLongPtrW,
        HWND_TOPMOST, MA_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_MOUSEACTIVATE, WM_NCDESTROY, WNDPROC, WS_CAPTION,
        WS_EX_NOACTIVATE, WS_POPUP, WS_THICKFRAME,
    },
};

/// Left, top, width and height, in physical pixels.
pub type Area = (i32, i32, i32, i32);

thread_local! {
    /// The original procedures.
    static WINDOWS: RefCell<HashMap<isize, isize>> = RefCell::default();
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

/// A bare window, without the frame Windows keeps around the others. A click on it leaves the keyboard where it is.
/// [`place`] comes next.
pub fn prepare(hwnd: isize) {
    // SAFETY: fails harmlessly on an invalid window. The new procedure forwards to the original one.
    unsafe {
        let style = GetWindowLongPtrW(handle(hwnd), GWL_STYLE);
        SetWindowLongPtrW(
            handle(hwnd),
            GWL_STYLE,
            style & !((WS_CAPTION | WS_THICKFRAME).0 as isize) | WS_POPUP.0 as isize,
        );
        let style = GetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE);
        SetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
        WINDOWS.with_borrow_mut(|windows| {
            let original = SetWindowLongPtrW(handle(hwnd), GWLP_WNDPROC, procedure as *const () as isize);
            if original != 0 {
                windows.insert(hwnd, original);
            }
        });
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    let original = WINDOWS
        .try_with(|windows| windows.borrow().get(&key).copied())
        .ok()
        .flatten();
    let Some(original) = original else {
        // Only once the thread is ending.
        // SAFETY: forwards the message as received.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // Last message: the handle may be given to another window.
        WM_NCDESTROY => _ = WINDOWS.with_borrow_mut(|windows| windows.remove(&key)),
        _ => {}
    }
    // SAFETY: this was the window's procedure, as SetWindowLongPtrW returned it.
    unsafe {
        let original = std::mem::transmute::<isize, WNDPROC>(original);
        CallWindowProcW(original, hwnd, message, wparam, lparam)
    }
}

/// Above every other window.
pub fn place(hwnd: isize, (left, top, width, height): Area) {
    // The frame changed: see `prepare`.
    let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
    // Twice: on the way to a monitor of another scale, GPUI gives the window another size.
    for _ in 0..2 {
        // SAFETY: fails harmlessly on an invalid window.
        _ = unsafe { SetWindowPos(handle(hwnd), Some(HWND_TOPMOST), left, top, width, height, flags) };
    }
}

pub fn set_visible(hwnd: isize, visible: bool) {
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { ShowWindow(handle(hwnd), if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// The window only exists there: elsewhere the mouse reaches what is behind. The places are relative to the window.
pub fn set_shape(hwnd: isize, areas: &[Area]) {
    // SAFETY: plain GDI calls. Windows owns the region once `SetWindowRgn` succeeded; the others are freed here.
    unsafe {
        let shape = CreateRectRgn(0, 0, 0, 0);
        for &(left, top, width, height) in areas {
            let area = CreateRectRgn(left, top, left + width, top + height);
            CombineRgn(Some(shape), Some(shape), Some(area), RGN_OR);
            _ = DeleteObject(area.into());
        }
        if SetWindowRgn(handle(hwnd), Some(shape), true) == 0 {
            _ = DeleteObject(shape.into());
        }
    }
}

/// Where the mouse is on the screens.
pub fn mouse() -> Option<(i32, i32)> {
    let mut position = POINT::default();
    // SAFETY: the output is valid. It fails while another desktop is shown, such as the lock screen.
    unsafe { GetCursorPos(&mut position) }.ok()?;
    Some((position.x, position.y))
}

#[cfg(test)]
mod tests {
    use windows::Win32::{
        Graphics::Gdi::{GetWindowRgn, PtInRegion},
        UI::WindowsAndMessaging::SendMessageW,
    };

    use super::*;
    use crate::test_window::TestWindow;

    #[test]
    fn a_click_leaves_the_keyboard_where_it_is() {
        let window = TestWindow::new(WS_POPUP);
        prepare(window.hwnd());
        // SAFETY: a window of this thread.
        let answer = unsafe { SendMessageW(handle(window.hwnd()), WM_MOUSEACTIVATE, None, None) };
        assert_eq!(answer.0, MA_NOACTIVATE as isize);
        drop(window);
        assert!(WINDOWS.with_borrow(HashMap::is_empty));
    }

    #[test]
    fn the_window_has_the_shape_of_its_parts() {
        let window = TestWindow::new(WS_POPUP);
        set_shape(window.hwnd(), &[(0, 10, 20, 30), (50, 60, 10, 10)]);
        // SAFETY: plain GDI calls on a region of this test.
        let inside = |x, y| unsafe {
            let copy = CreateRectRgn(0, 0, 0, 0);
            GetWindowRgn(handle(window.hwnd()), copy);
            let inside = PtInRegion(copy, x, y).as_bool();
            _ = DeleteObject(copy.into());
            inside
        };
        assert!(inside(5, 15) && inside(55, 65));
        assert!(!inside(30, 15) && !inside(5, 5));
    }
}
