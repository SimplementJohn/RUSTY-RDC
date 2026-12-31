//! A window over the others that never takes the keyboard, and only exists where it has something to show.
//!
//! These functions make Windows call the window procedure at once, and GPUI cannot take that while it is updating: call
//! them from a task, outside of any `update`.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn},
    UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetCursorPos, GetWindow,
        GetWindowLongPtrW, GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST, MA_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_WINDOWPOSCHANGED, WNDPROC, WS_CAPTION,
        WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
    },
};

use crate::window;

/// Left, top, width and height, in physical pixels.
pub type Area = (i32, i32, i32, i32);

/// At an edge of the inside of another window, from its top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inside {
    pub host: isize,
    /// At its right edge, else at its left one.
    pub right: bool,
    pub width: i32,
    pub height: i32,
}

thread_local! {
    /// The original procedures.
    static WINDOWS: RefCell<HashMap<isize, isize>> = RefCell::default();
    /// Those of the windows that had one of ours in them.
    static HOSTS: RefCell<HashMap<isize, isize>> = RefCell::default();
    /// The window that goes along with another one.
    static STAYS: Cell<Option<(isize, Inside)>> = const { Cell::new(None) };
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

/// Whether [`put_on`] works here.
pub const CAN_BE_COVERED: bool = true;

/// Above every other window.
pub fn raise(hwnd: isize) {
    put_after(hwnd, HWND_TOPMOST);
}

/// Just above that window, so that what covers one covers the other. To call again when another window came to the front:
/// it may have passed between them.
pub fn put_on(hwnd: isize, below: isize) {
    // SAFETY: plain queries. They fail on an invalid window, and on the highest one.
    let is_above_all = |window: HWND| unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } & WS_EX_TOPMOST.0 as isize != 0;
    let next = unsafe { GetWindow(handle(below), GW_HWNDPREV) }.ok();
    match next.filter(|next| !next.is_invalid()) {
        Some(next) if next == handle(hwnd) && !is_above_all(next) => {}
        // Behind a window that is not above all the others, it no longer is either.
        Some(next) if !is_above_all(next) => put_after(hwnd, next),
        // Nothing covers the other window. From above all others down to them: without the first step, Windows does nothing
        // for a window that is among them already.
        _ => {
            raise(hwnd);
            put_after(hwnd, HWND_NOTOPMOST);
        }
    }
}

fn put_after(hwnd: isize, other: HWND) {
    let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOMOVE | SWP_NOSIZE;
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { SetWindowPos(handle(hwnd), Some(other), 0, 0, 0, 0, flags) };
}

/// Puts it inside of another window of this thread, where it stays until the next [`place`]: they move in one step. From a
/// task it would come later, and be seen to run behind.
pub fn stay_in(hwnd: isize, inside: Inside) {
    HOSTS.with_borrow_mut(|hosts| {
        if hosts.contains_key(&inside.host) {
            return;
        }
        // SAFETY: the new procedure forwards to the original one. No message arrives during this call. It fails harmlessly
        // on an invalid window.
        let original =
            unsafe { SetWindowLongPtrW(handle(inside.host), GWLP_WNDPROC, host_procedure as *const () as isize) };
        if original != 0 {
            hosts.insert(inside.host, original);
        }
    });
    if let Some((left, top)) = corner_in(inside) {
        place(hwnd, (left, top, inside.width, inside.height));
    }
    STAYS.set(Some((hwnd, inside)));
}

/// `None` while the other window is minimized.
fn corner_in(inside: Inside) -> Option<(i32, i32)> {
    let (left, top, width, _) = window::client_bounds(inside.host)?;
    let across = if inside.right { width as i32 - inside.width } else { 0 };
    Some((left + across, top))
}

fn go_along(host: isize) {
    let Some((hwnd, inside)) = STAYS.get().filter(|(_, inside)| inside.host == host) else {
        return;
    };
    let Some((left, top)) = corner_in(inside) else { return };
    let mut now = RECT::default();
    // SAFETY: the output is valid. Both fail harmlessly on an invalid window.
    unsafe {
        if GetWindowRect(handle(hwnd), &mut now).is_err() || (now.left, now.top) == (left, top) {
            return;
        }
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOSIZE;
        _ = SetWindowPos(handle(hwnd), None, left, top, 0, 0, flags);
    }
}

unsafe extern "system" fn host_procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    let original = HOSTS.try_with(|hosts| hosts.borrow().get(&key).copied()).ok().flatten();
    let Some(original) = original else {
        // Only once the thread is ending.
        // SAFETY: forwards the message as received.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    // Last message: the handle may be given to another window.
    if message == WM_NCDESTROY {
        HOSTS.with_borrow_mut(|hosts| hosts.remove(&key));
        if STAYS.get().is_some_and(|(_, inside)| inside.host == key) {
            STAYS.set(None);
        }
    }
    // SAFETY: this was the window's procedure, as SetWindowLongPtrW returned it.
    let result = unsafe {
        let original = std::mem::transmute::<isize, WNDPROC>(original);
        CallWindowProcW(original, hwnd, message, wparam, lparam)
    };
    if message == WM_WINDOWPOSCHANGED {
        go_along(key);
    }
    result
}

/// To a place of its own: it no longer goes along with another window.
pub fn place(hwnd: isize, (left, top, width, height): Area) {
    if STAYS.get().is_some_and(|(stays, _)| stays == hwnd) {
        STAYS.set(None);
    }
    // The frame changed: see `prepare`.
    let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
    // Twice: on the way to a monitor of another scale, GPUI gives the window another size.
    for _ in 0..2 {
        // SAFETY: fails harmlessly on an invalid window.
        _ = unsafe { SetWindowPos(handle(hwnd), None, left, top, width, height, flags) };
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
    fn what_covers_the_window_below_covers_this_one_too() {
        let [below, other, window] = [(); 3].map(|()| TestWindow::new(WS_POPUP));
        let is_covered = |by: &TestWindow, hwnd: isize| {
            let mut next = handle(hwnd);
            // SAFETY: plain queries, up to the highest window.
            while let Ok(above) = unsafe { GetWindow(next, GW_HWNDPREV) } {
                if above == handle(by.hwnd()) {
                    return true;
                }
                next = above;
            }
            false
        };
        raise(window.hwnd());
        assert!(!is_covered(&other, window.hwnd()));
        for _ in 0..2 {
            put_on(window.hwnd(), below.hwnd());
            assert!(is_covered(&other, window.hwnd()) && is_covered(&window, below.hwnd()));
        }
        // The other goes behind. Not the one below to the front: Windows refuses that to a program in the background.
        put_after(other.hwnd(), handle(below.hwnd()));
        put_on(window.hwnd(), below.hwnd());
        assert!(is_covered(&window, below.hwnd()) && is_covered(&below, other.hwnd()));
        // The one below goes behind the other, and this one is left in front of both.
        put_after(below.hwnd(), handle(other.hwnd()));
        put_on(window.hwnd(), below.hwnd());
        assert!(is_covered(&other, window.hwnd()) && is_covered(&window, below.hwnd()));
        raise(window.hwnd());
        assert!(!is_covered(&other, window.hwnd()));
    }

    #[test]
    fn it_goes_along_with_the_window_it_is_in() {
        let [host, window] = [(); 2].map(|()| TestWindow::new(WS_POPUP));
        let rect = || {
            let mut rect = RECT::default();
            // SAFETY: the output is valid.
            unsafe { GetWindowRect(handle(window.hwnd()), &mut rect) }.unwrap();
            (rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top)
        };
        let put_host = |left, top, width, height| {
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            // SAFETY: a window of this thread.
            unsafe { SetWindowPos(handle(host.hwnd()), None, left, top, width, height, flags) }.unwrap();
        };
        put_host(100, 100, 500, 400);
        let mut inside = Inside {
            host: host.hwnd(),
            right: false,
            width: 60,
            height: 400,
        };
        stay_in(window.hwnd(), inside);
        assert_eq!(rect(), (100, 100, 60, 400));
        // No message loop runs in between.
        put_host(130, 90, 500, 400);
        assert_eq!(rect(), (130, 90, 60, 400));
        inside.right = true;
        stay_in(window.hwnd(), inside);
        put_host(130, 90, 600, 400);
        assert_eq!(rect(), (670, 90, 60, 400));
        place(window.hwnd(), (5, 6, 70, 80));
        put_host(200, 200, 500, 400);
        assert_eq!(rect(), (5, 6, 70, 80), "it has a place of its own");
        stay_in(window.hwnd(), inside);
        drop(host);
        assert!(STAYS.get().is_none() && HOSTS.with_borrow(HashMap::is_empty));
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
