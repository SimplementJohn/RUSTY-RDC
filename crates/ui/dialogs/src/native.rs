//! What a dialog needs from Win32: an owner window, disabled while the dialog is open.
//!
//! GPUI's own dialogs are not used: they take the active window for owner, whatever it is, and none while the app is in
//! the background.

use std::cell::RefCell;

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::SetActiveWindow,
        WindowsAndMessaging::{
            GWL_EXSTYLE, GWLP_HWNDPARENT, GetClientRect, GetWindowLongPtrW, GetWindowRect, IsIconic, SW_SHOW,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow,
            WS_EX_APPWINDOW, WS_EX_DLGMODALFRAME,
        },
    },
};

thread_local! {
    /// Owner and dialog of each open dialog, oldest first. An owner may have several, the progress and a question.
    static OPEN: RefCell<Vec<(isize, isize)>> = const { RefCell::new(Vec::new()) };
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

/// Disables the owner for this dialog.
pub fn enter(owner: isize, dialog: isize) {
    OPEN.with_borrow_mut(|open| open.push((owner, dialog)));
    if owner != 0 {
        win::window::set_enabled(owner, false);
    }
}

/// Enables the owner again, unless another dialog still needs it disabled.
pub fn leave(owner: isize, dialog: isize) {
    let free = OPEN.with_borrow_mut(|open| {
        if let Some(index) = open.iter().position(|entry| *entry == (owner, dialog)) {
            open.remove(index);
        }
        !open.iter().any(|entry| entry.0 == owner)
    });
    if owner != 0 && free {
        win::window::set_enabled(owner, true);
    }
}

/// Gives the focus back to the owner or, if it has another dialog, to that one. Not during a GPUI update: Windows calls
/// the windows back.
pub fn return_to(owner: isize) {
    let last = OPEN.with_borrow(|open| open.iter().rfind(|entry| entry.0 == owner).map(|entry| entry.1));
    let target = last.unwrap_or(owner);
    if target != 0 {
        // SAFETY: fails harmlessly on an invalid window. It does not take the focus from another program.
        _ = unsafe { SetActiveWindow(handle(target)) };
    }
}

/// Shows a new, hidden window over the middle of `owner`, with this client size in logical pixels.
pub fn show_over(dialog: isize, owner: isize, width: f32, height: f32) {
    let hwnd = handle(dialog);
    // SAFETY: plain window calls on a window of this thread; they fail harmlessly on an invalid owner.
    unsafe {
        if owner != 0 {
            // Owned: always above its owner, hidden with it, not in the taskbar, no icon in the title bar.
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner);
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let style = style & !(WS_EX_APPWINDOW.0 as isize) | WS_EX_DLGMODALFRAME.0 as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
        }
        // Once more when the owner is on a monitor of another scale.
        for _ in 0..2 {
            let dpi = GetDpiForWindow(hwnd);
            place(hwnd, handle(owner), width, height);
            if GetDpiForWindow(hwnd) == dpi {
                break;
            }
        }
        _ = ShowWindow(hwnd, SW_SHOW);
    }
}

fn place(hwnd: HWND, owner: HWND, width: f32, height: f32) {
    let (mut outer, mut client, mut over) = (RECT::default(), RECT::default(), RECT::default());
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries with valid outputs, then a move that fails harmlessly.
    unsafe {
        let over_owner = GetWindowRect(owner, &mut over).is_ok() && !IsIconic(owner).as_bool();
        let near = if over_owner { owner } else { hwnd };
        let known = GetWindowRect(hwnd, &mut outer).is_ok()
            && GetClientRect(hwnd, &mut client).is_ok()
            && GetMonitorInfoW(MonitorFromWindow(near, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool();
        if !known {
            return;
        }
        let area = monitor.rcWork;
        let over = if over_owner { over } else { area };
        let scale = GetDpiForWindow(hwnd) as f32 / 96.;
        let size = (
            (width * scale).round() as i32 + outer.right - outer.left - client.right,
            (height * scale).round() as i32 + outer.bottom - outer.top - client.bottom,
        );
        let (left, top) = centred(over, area, size);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        _ = SetWindowPos(hwnd, None, left, top, size.0, size.1, flags);
    }
}

/// The corner of a window in the middle of `over`, kept inside `area`.
fn centred(over: RECT, area: RECT, (width, height): (i32, i32)) -> (i32, i32) {
    let left = (over.left + over.right - width) / 2;
    let top = (over.top + over.bottom - height) / 2;
    (
        left.min(area.right - width).max(area.left),
        top.min(area.bottom - height).max(area.top),
    )
}

#[cfg(test)]
mod tests {
    use super::{RECT, centred};

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn centres_over_the_owner_and_stays_on_the_screen() {
        let area = rect(0, 0, 1000, 800);
        assert_eq!(centred(rect(100, 100, 500, 300), area, (200, 100)), (200, 150));
        assert_eq!(centred(rect(900, 700, 1000, 800), area, (300, 300)), (700, 500));
        assert_eq!(centred(rect(-50, -50, 50, 50), area, (300, 300)), (0, 0));
        // Too large for the screen: the title bar stays reachable.
        assert_eq!(centred(area, area, (1200, 900)), (0, 0));
    }
}
