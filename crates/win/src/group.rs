//! Several windows inside another, the host: they move, hide and minimize with it.
//!
//! They stay windows of their own, which the host owns: Windows gives the keyboard to one window at a time, and GPUI only
//! knows such windows. The host places them itself, inside its own messages: a program that follows it later would trail
//! behind while the user drags it.
//!
//! These functions make Windows call the window procedures at once, and GPUI cannot take that while it is updating: call
//! them from a task, outside of any `update`.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ClientToScreen,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        WindowsAndMessaging::{
            BeginDeferWindowPos, CallWindowProcW, DefWindowProcW, DeferWindowPos, EndDeferWindowPos, GW_OWNER,
            GWLP_WNDPROC, GetClientRect, GetWindow, IsIconic, IsWindowVisible, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE,
            SWP_NOOWNERZORDER, SWP_NOZORDER, SendMessageW, SetWindowLongPtrW, ShowWindow, WM_NCACTIVATE, WM_NCDESTROY,
            WM_SHOWWINDOW, WM_WINDOWPOSCHANGED, WNDPROC,
        },
    },
};

use crate::window;

/// Whether this system can do it.
pub const WORKS: bool = true;

/// Left, top, width and height, in physical pixels.
pub type Area = (i32, i32, i32, i32);

/// Each window and its place inside the host, for a host of this size.
pub type Arrange = Rc<dyn Fn((i32, i32)) -> Vec<(isize, Area)>>;

#[derive(Clone)]
struct Host {
    original: isize,
    arrange: Arrange,
    /// One of its windows has the keyboard: the title bar looks as if the host had it.
    lit: bool,
}

thread_local! {
    static HOSTS: RefCell<HashMap<isize, Host>> = RefCell::default();
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

fn host(hwnd: isize) -> Option<Host> {
    HOSTS
        .try_with(|hosts| hosts.borrow().get(&hwnd).cloned())
        .ok()
        .flatten()
}

/// From now on the host places its windows with `arrange`. See [`join`] for each of them.
pub fn set(hwnd: isize, arrange: Arrange) {
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&hwnd) {
            host.arrange = arrange;
            return;
        }
        // SAFETY: the new procedure forwards to the original one. No message arrives during this call.
        let original = unsafe { SetWindowLongPtrW(handle(hwnd), GWLP_WNDPROC, procedure as *const () as isize) };
        if original != 0 {
            let host = Host {
                original,
                arrange,
                lit: false,
            };
            hosts.insert(hwnd, host);
        }
    });
    place(hwnd);
}

/// Makes a window a part of the host: hidden until [`show`], and without a frame.
pub fn join(hwnd: isize, host: isize) {
    set_visible(hwnd, false);
    window::become_part(hwnd, host);
}

/// It joined this host.
pub fn is_in(hwnd: isize, host: isize) -> bool {
    // SAFETY: a plain query. It fails for a window without an owner.
    unsafe { GetWindow(handle(hwnd), GW_OWNER) }.is_ok_and(|owner| owner == handle(host))
}

/// The opposite of [`join`]: hidden, a window of its own again. To call before the host closes, which would end it too.
pub fn leave(hwnd: isize) {
    set_visible(hwnd, false);
    window::stop_being_part(hwnd);
}

/// Shows the windows that joined since, when the host itself shows.
pub fn show(hwnd: isize) {
    place(hwnd);
    // SAFETY: a plain query.
    if unsafe { IsWindowVisible(handle(hwnd)) }.as_bool() {
        set_all_visible(hwnd, true);
    }
}

/// One of its windows has the keyboard, or none.
pub fn light(hwnd: isize, on: bool) {
    let changed = HOSTS.with_borrow_mut(|hosts| {
        hosts
            .get_mut(&hwnd)
            .is_some_and(|host| std::mem::replace(&mut host.lit, on) != on)
    });
    if changed {
        // SAFETY: fails harmlessly on an invalid window.
        unsafe { SendMessageW(handle(hwnd), WM_NCACTIVATE, Some(WPARAM(on.into())), None) };
    }
}

/// The left button of the mouse is down: the user may be moving the host.
pub fn is_held() -> bool {
    // SAFETY: a plain query.
    unsafe { GetAsyncKeyState(VK_LBUTTON.0.into()) < 0 }
}

fn set_visible(hwnd: isize, visible: bool) {
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { ShowWindow(handle(hwnd), if visible { SW_SHOWNA } else { SW_HIDE }) };
}

fn parts(hwnd: isize) -> Vec<(isize, Area)> {
    let mut client = RECT::default();
    // SAFETY: the output is valid.
    if unsafe { IsIconic(handle(hwnd)).as_bool() || GetClientRect(handle(hwnd), &mut client).is_err() } {
        return Vec::new();
    }
    let Some(host) = host(hwnd) else { return Vec::new() };
    let mut parts = (host.arrange)((client.right, client.bottom));
    // Not one that left, or closed: Windows would refuse them all.
    parts.retain(|(part, _)| is_in(*part, hwnd));
    parts
}

fn set_all_visible(hwnd: isize, visible: bool) {
    for (part, _) in parts(hwnd) {
        set_visible(part, visible);
    }
}

/// All at once: one after the other, the screen would show steps.
fn place(hwnd: isize) {
    let parts = parts(hwnd);
    let mut origin = POINT::default();
    // SAFETY: plain window calls. Each step gives the structure to the next; when one fails, Windows freed it.
    unsafe {
        if parts.is_empty() || !ClientToScreen(handle(hwnd), &mut origin).as_bool() {
            return;
        }
        let Ok(mut all) = BeginDeferWindowPos(parts.len() as i32) else {
            return;
        };
        for (part, (left, top, width, height)) in parts {
            let (left, top) = (origin.x + left, origin.y + top);
            window::set_part_bounds(part, (left, top, width, height));
            let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
            match DeferWindowPos(all, handle(part), None, left, top, width, height, flags) {
                Ok(next) => all = next,
                Err(_) => return,
            }
        }
        _ = EndDeferWindowPos(all);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    let Some(host) = host(key) else {
        // Only once the thread is ending.
        // SAFETY: forwards the message as received.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    let wparam = match message {
        WM_NCACTIVATE if host.lit => WPARAM(1),
        _ => wparam,
    };
    // Last message: the handle may be given to another window.
    if message == WM_NCDESTROY {
        HOSTS.with_borrow_mut(|hosts| hosts.remove(&key));
    }
    // SAFETY: this was the window's procedure, as SetWindowLongPtrW returned it.
    let result = unsafe {
        let original = std::mem::transmute::<isize, WNDPROC>(host.original);
        CallWindowProcW(original, hwnd, message, wparam, lparam)
    };
    match message {
        WM_WINDOWPOSCHANGED => place(key),
        // Not when it is minimized or comes back: Windows does that for the windows it owns.
        WM_SHOWWINDOW if lparam.0 == 0 => set_all_visible(key, wparam.0 != 0),
        _ => {}
    }
    result
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, GetWindowRect, SWP_NOSIZE, SetWindowPos, WS_CAPTION, WS_OVERLAPPEDWINDOW,
    };

    use super::*;
    use crate::test_window::TestWindow;

    fn rect(window: &TestWindow) -> (i32, i32, i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: the output is valid.
        unsafe { GetWindowRect(handle(window.hwnd()), &mut rect) }.unwrap();
        (rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top)
    }

    fn is_visible(window: &TestWindow) -> bool {
        // SAFETY: a plain query.
        unsafe { IsWindowVisible(handle(window.hwnd())) }.as_bool()
    }

    #[test]
    fn the_windows_follow_their_host_at_once_and_come_back_as_they_were() {
        let [host, one, other] = [(); 3].map(|()| TestWindow::new(WS_OVERLAPPEDWINDOW));
        let before = rect(&one);
        for part in [&one, &other] {
            join(part.hwnd(), host.hwnd());
        }
        let (first, second) = (one.hwnd(), other.hwnd());
        set(
            host.hwnd(),
            Rc::new(move |(width, height)| {
                let half = width / 2;
                vec![
                    (first, (0, 20, half, height - 20)),
                    (second, (half, 20, width - half, height - 20)),
                ]
            }),
        );
        assert!(!is_visible(&one));
        set_visible(host.hwnd(), true);
        assert!(is_visible(&one) && is_visible(&other));

        let was = (rect(&one), rect(&other));
        let at = rect(&host);
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: a window of this test.
        unsafe { SetWindowPos(handle(host.hwnd()), None, at.0 + 30, at.1 + 40, 0, 0, flags) }.unwrap();
        let is = (rect(&one), rect(&other));
        assert_eq!((is.0.0, is.0.1), (was.0.0 + 30, was.0.1 + 40));
        assert_eq!((is.1.0, is.1.1, is.1.2), (was.1.0 + 30, was.1.1 + 40, was.1.2));
        assert_eq!(is.0.0 + is.0.2, is.1.0, "side by side");

        set_visible(host.hwnd(), false);
        assert!(!is_visible(&one) && !is_visible(&other));

        for part in [&one, &other] {
            leave(part.hwnd());
        }
        assert_eq!(rect(&one), before);
        // The host has not been told yet, and moves.
        set_visible(host.hwnd(), true);
        assert_eq!(rect(&one), before);
        // SAFETY: a plain query.
        let style = unsafe { GetWindowLongPtrW(handle(one.hwnd()), GWL_STYLE) } as u32;
        assert_eq!(style & WS_CAPTION.0, WS_CAPTION.0);
        drop(host);
        // SAFETY: a plain query.
        assert!(unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(handle(one.hwnd()))) }.as_bool());
        assert!(HOSTS.with_borrow(HashMap::is_empty));
    }
}
