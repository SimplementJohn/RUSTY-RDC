//! What GPUI does not offer for this window: the pointer of the remote desktop, wheel movements as the mouse reports
//! them, and placing windows by physical pixels.
//!
//! The remote pointer is a real Windows cursor. Drawn by us it would trail behind the mouse by a frame or two; Windows
//! moves its cursor without waiting for any program.
//!
//! These functions make Windows call the window procedure at once, and GPUI cannot take that while it is updating:
//! call those that say so from a task, outside of any `update`.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            CreateBitmap, DeleteObject, GetMonitorInfoW, HBITMAP, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint, MonitorFromWindow, ScreenToClient,
        },
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{GetCapture, IsWindowEnabled},
            WindowsAndMessaging::{
                CallWindowProcW, CreateIconIndirect, DefWindowProcW, DestroyCursor, GUI_INMOVESIZE, GUITHREADINFO,
                GWL_EXSTYLE, GWLP_HWNDPARENT, GWLP_WNDPROC, GetClientRect, GetCursorPos, GetForegroundWindow,
                GetGUIThreadInfo, GetWindowLongPtrW, GetWindowRect, HCURSOR, HTCLIENT, ICONINFO, IsZoomed,
                SIZE_MAXIMIZED, SW_HIDE, SW_MINIMIZE, SW_SHOW, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
                SWP_NOZORDER, SendMessageW, SetCursor, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
                ShowWindow, WM_EXITSIZEMOVE, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_SETCURSOR,
                WM_SIZE, WNDPROC, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WindowFromPoint,
            },
        },
    },
    core::Error,
};

/// Windows asks with it whether a program handles a touchpad gesture itself.
const DM_POINTERHITTEST: u32 = 0x0250;

/// The shape of the remote pointer.
#[derive(Default)]
pub enum Cursor {
    #[default]
    Default,
    Hidden,
    Image(CursorImage),
}

pub struct CursorImage(HCURSOR);

impl CursorImage {
    /// `bgra`: straight alpha, top row first.
    pub fn new(width: u32, height: u32, hotspot: (u32, u32), bgra: &[u8]) -> Result<Self, Error> {
        assert_eq!(bgra.len(), width as usize * height as usize * 4);
        // One bit per pixel, rows on two bytes. Windows ignores it when the picture has transparency.
        let mask = vec![0u8; width.div_ceil(16) as usize * 2 * height as usize];
        // SAFETY: both buffers have the size their format requires. The cursor copies the bitmaps, freed here.
        unsafe {
            let color = CreateBitmap(width as i32, height as i32, 1, 32, Some(bgra.as_ptr().cast()));
            let mask = CreateBitmap(width as i32, height as i32, 1, 1, Some(mask.as_ptr().cast()));
            let cursor = CreateIconIndirect(&ICONINFO {
                fIcon: false.into(),
                xHotspot: hotspot.0,
                yHotspot: hotspot.1,
                hbmMask: mask,
                hbmColor: color,
            });
            for bitmap in [color, mask] {
                delete(bitmap);
            }
            Ok(Self(HCURSOR(cursor?.0)))
        }
    }
}

/// # Safety
/// Nothing uses the bitmap any more.
unsafe fn delete(bitmap: HBITMAP) {
    // SAFETY: promised by the caller. A null bitmap makes it fail, harmlessly.
    _ = unsafe { DeleteObject(bitmap.into()) };
}

impl Drop for CursorImage {
    fn drop(&mut self) {
        // SAFETY: created by `new`, which is the only owner.
        _ = unsafe { DestroyCursor(self.0) };
    }
}

/// What a window does with the messages taken here. Called inside the message handling: must not use GPUI.
pub trait Handler {
    /// Physical pixels of the client area; 120 units a notch, positive up or right.
    fn wheel(&self, units: i16, horizontal: bool, x: i32, y: i32);
    /// Shows the remote pointer with `show`, unless the mouse is on something of ours.
    fn cursor(&self, show: &dyn Fn(&Cursor));
    /// The user maximized the window, with its button or by dropping it on the top of the screen.
    fn maximized(&self);
}

#[derive(Clone)]
struct Hooked {
    original: isize,
    handler: Rc<dyn Handler>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<isize, Hooked>> = RefCell::default();
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

/// Until the window ends. Not SetWindowSubclass, for the reason `win::window` gives.
pub fn hook(hwnd: isize, handler: Rc<dyn Handler>) {
    WINDOWS.with_borrow_mut(|windows| {
        // SAFETY: the new procedure forwards to the original one. No message arrives during this call.
        let original = unsafe { SetWindowLongPtrW(handle(hwnd), GWLP_WNDPROC, procedure as *const () as isize) };
        if original != 0 {
            windows.insert(hwnd, Hooked { original, handler });
        }
    });
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    // Cloned, not borrowed: the calls below may come back here.
    let window = WINDOWS
        .try_with(|windows| windows.borrow().get(&key).cloned())
        .ok()
        .flatten();
    let Some(window) = window else {
        // Only once the thread is ending.
        // SAFETY: forwards the message as received.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    match message {
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let mut position = POINT {
                x: (lparam.0 as i16).into(),
                y: ((lparam.0 >> 16) as i16).into(),
            };
            // SAFETY: the output is valid.
            _ = unsafe { ScreenToClient(hwnd, &mut position) };
            let units = (wparam.0 >> 16) as i16;
            window
                .handler
                .wheel(units, message == WM_MOUSEHWHEEL, position.x, position.y);
            return LRESULT(0);
        }
        // GPUI would turn touchpad gestures into scrolling of its own. Without it they arrive as fine wheel
        // movements, for the remote programs to use.
        // SAFETY: forwards the message as received.
        DM_POINTERHITTEST => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        WM_SETCURSOR if lparam.0 as u32 & 0xffff == HTCLIENT && is_enabled(hwnd) => {
            let shown = std::cell::Cell::new(false);
            window.handler.cursor(&|cursor| shown.set(show_cursor(cursor)));
            if shown.get() {
                return LRESULT(1);
            }
        }
        // Last message: the handle may be given to another window.
        WM_NCDESTROY => {
            WINDOWS.with_borrow_mut(|windows| windows.remove(&key));
        }
        _ => {}
    }
    // SAFETY: this was the window's procedure, as SetWindowLongPtrW returned it.
    let result = unsafe {
        let original = std::mem::transmute::<isize, WNDPROC>(window.original);
        CallWindowProcW(original, hwnd, message, wparam, lparam)
    };
    // While the user moves the window, only the end counts: Windows still holds it.
    let maximized = match message {
        WM_SIZE => wparam.0 == SIZE_MAXIMIZED as usize && !is_moving(),
        // SAFETY: plain query.
        WM_EXITSIZEMOVE => unsafe { IsZoomed(hwnd) }.as_bool(),
        _ => false,
    };
    if maximized {
        window.handler.maximized();
    }
    result
}

/// The user is moving or resizing a window of this thread.
fn is_moving() -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is set.
    unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info) }.is_ok() && info.flags.contains(GUI_INMOVESIZE)
}

/// `false` for the default pointer, which GPUI shows.
fn show_cursor(cursor: &Cursor) -> bool {
    let cursor = match cursor {
        Cursor::Default => return false,
        Cursor::Hidden => None,
        Cursor::Image(image) => Some(image.0),
    };
    // SAFETY: the cursor is alive, its owner lent it.
    unsafe { SetCursor(cursor) };
    true
}

fn is_enabled(hwnd: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { IsWindowEnabled(hwnd) }.as_bool()
}

/// Shows the right cursor now, if the mouse is over the window: Windows only asks when it moves. From a task.
pub fn refresh_cursor(hwnd: isize) {
    let hwnd = handle(hwnd);
    let mut position = POINT::default();
    // SAFETY: plain queries with valid outputs, then the message Windows sends when the mouse moves.
    unsafe {
        if GetCursorPos(&mut position).is_err() || (GetCapture() != hwnd && WindowFromPoint(position) != hwnd) {
            return;
        }
        let mut client = RECT::default();
        if !ScreenToClient(hwnd, &mut position).as_bool() || GetClientRect(hwnd, &mut client).is_err() {
            return;
        }
        if (0..client.right).contains(&position.x) && (0..client.bottom).contains(&position.y) {
            let hit = LPARAM((WM_MOUSEMOVE << 16 | HTCLIENT) as isize);
            SendMessageW(hwnd, WM_SETCURSOR, Some(WPARAM(hwnd.0 as usize)), Some(hit));
        }
    }
}

/// Puts a window that is on another monitor in the middle of this one, unless it is maximized. From a task.
pub fn bring_to(hwnd: isize, on: (i32, i32)) {
    let mut client = RECT::default();
    // SAFETY: plain queries, the output is valid.
    let elsewhere = unsafe {
        let wanted = MonitorFromPoint(POINT { x: on.0, y: on.1 }, MONITOR_DEFAULTTONEAREST);
        wanted != MonitorFromWindow(handle(hwnd), MONITOR_DEFAULTTONEAREST)
            && !IsZoomed(handle(hwnd)).as_bool()
            && GetClientRect(handle(hwnd), &mut client).is_ok()
    };
    if elsewhere {
        place(hwnd, (client.right as u32, client.bottom as u32), Some(on));
    }
}

/// Gives a window this client size in the middle of a monitor, or less when the monitor is smaller. The monitor is
/// the one with the point `on`, else the one the user is looking at. From a task.
pub fn place(hwnd: isize, client: (u32, u32), on: Option<(i32, i32)>) {
    let hwnd = handle(hwnd);
    // SAFETY: plain queries.
    let monitor = unsafe {
        match on {
            Some((x, y)) => MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST),
        }
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is set.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return;
    }
    // On a monitor of another scale the window gets another frame: the second time counts.
    for _ in 0..2 {
        let (mut outer, mut inner) = (RECT::default(), RECT::default());
        // SAFETY: valid outputs, then a plain window call.
        unsafe {
            if GetWindowRect(hwnd, &mut outer).is_err() || GetClientRect(hwnd, &mut inner).is_err() {
                return;
            }
            let frame = (
                outer.right - outer.left - inner.right,
                outer.bottom - outer.top - inner.bottom,
            );
            let (x, y, width, height) = centred(client, frame, info.rcWork);
            let flags = SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
            _ = SetWindowPos(hwnd, None, x, y, width, height, flags);
        }
    }
}

/// Left, top, width and height of the window.
fn centred(client: (u32, u32), frame: (i32, i32), work: RECT) -> (i32, i32, i32, i32) {
    let axis = |client: u32, frame: i32, start: i32, end: i32| {
        let length = (client as i32 + frame).min(end - start);
        (start + (end - start - length) / 2, length)
    };
    let (x, width) = axis(client.0, frame.0, work.left, work.right);
    let (y, height) = axis(client.1, frame.1, work.top, work.bottom);
    (x, y, width, height)
}

/// Makes a window a part of another: one taskbar button, minimized and closed together. From a task.
pub fn set_owner(hwnd: isize, owner: isize) {
    // SAFETY: fails harmlessly on an invalid window. Both belong to this thread.
    unsafe {
        SetWindowLongPtrW(handle(hwnd), GWLP_HWNDPARENT, owner);
        let style = GetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE);
        let style = style & !(WS_EX_APPWINDOW.0 as isize) | WS_EX_TOOLWINDOW.0 as isize;
        SetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE, style);
    }
}

/// Shows a window and gives it the keyboard. From a task.
pub fn activate(hwnd: isize) {
    // SAFETY: plain window calls; Windows may refuse the foreground.
    unsafe {
        _ = ShowWindow(handle(hwnd), SW_SHOW);
        _ = SetForegroundWindow(handle(hwnd));
    }
}

pub fn minimize(hwnd: isize) {
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { ShowWindow(handle(hwnd), SW_MINIMIZE) };
}

/// Shows or hides a window, the keyboard stays where it is. From a task.
pub fn set_visible(hwnd: isize, visible: bool) {
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { ShowWindow(handle(hwnd), if visible { SW_SHOWNA } else { SW_HIDE }) };
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use windows::{
        Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, GetCursor, WINDOW_EX_STYLE, WINDOW_STYLE},
        core::w,
    };

    use super::*;

    #[test]
    fn a_window_is_centred_and_never_larger_than_the_work_area() {
        let work = RECT {
            left: 1920,
            top: 0,
            right: 1920 + 1600,
            bottom: 860,
        };
        assert_eq!(centred((800, 600), (16, 40), work), (1920 + 392, 110, 816, 640));
        assert_eq!(centred((1600, 900), (16, 40), work), (1920, 0, 1600, 860));
    }

    #[derive(Default)]
    struct Log {
        wheel: RefCell<Vec<(i16, bool)>>,
        cursor: Cursor,
        over: Cell<bool>,
        maximized: Cell<u32>,
    }

    impl Handler for Log {
        fn wheel(&self, units: i16, horizontal: bool, _: i32, _: i32) {
            self.wheel.borrow_mut().push((units, horizontal));
        }

        fn cursor(&self, show: &dyn Fn(&Cursor)) {
            if self.over.get() {
                show(&self.cursor);
            }
        }

        fn maximized(&self) {
            self.maximized.set(self.maximized.get() + 1);
        }
    }

    #[test]
    fn wheel_and_pointer_messages_reach_the_handler() {
        let image = CursorImage::new(32, 32, (3, 4), &[0x80; 32 * 32 * 4]).unwrap();
        let shape = image.0;
        let log = Rc::new(Log {
            cursor: Cursor::Image(image),
            ..Default::default()
        });
        // SAFETY: a hidden window of a system class, used and destroyed on this thread.
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("test"),
                WINDOW_STYLE(0),
                0,
                0,
                100,
                100,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            hook(hwnd.0 as isize, log.clone());
            let send = |message, wparam: usize, lparam: isize| {
                SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam)));
            };
            // A tenth of a notch down, then a notch right.
            send(WM_MOUSEWHEEL, (-12i16 as u16 as usize) << 16, 0);
            send(WM_MOUSEHWHEEL, 120 << 16, 0);
            assert_eq!(*log.wheel.borrow(), [(-12, false), (120, true)]);

            SetCursor(None);
            send(WM_SETCURSOR, hwnd.0 as usize, HTCLIENT as isize);
            assert_ne!(GetCursor(), shape, "shown while the mouse is not on the picture");
            log.over.set(true);
            send(WM_SETCURSOR, hwnd.0 as usize, HTCLIENT as isize);
            assert_eq!(GetCursor(), shape);
            SetCursor(None);

            send(WM_SIZE, 0, 0);
            assert_eq!(log.maximized.get(), 0);
            send(WM_SIZE, SIZE_MAXIMIZED as usize, 0);
            assert_eq!(log.maximized.get(), 1);

            DestroyWindow(hwnd).unwrap();
        }
        assert_eq!(Rc::strong_count(&log), 1, "kept after the window's end");
    }
}
