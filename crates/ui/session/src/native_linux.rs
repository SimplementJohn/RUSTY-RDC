//! What GPUI does not offer for this window: the pointer of the remote desktop, and placing windows by physical pixels.
//!
//! The remote pointer is one of the X server, as it is one of Windows there: drawn by us it would trail behind the mouse.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
};

use win::{cursor, foreground, window};
pub use win::{
    cursor::Cursor as CursorImage,
    window::{bring_to, minimize, place, set_visible},
};

/// The shape of the remote pointer.
#[derive(Default)]
pub enum Cursor {
    #[default]
    Default,
    Hidden,
    Image(CursorImage),
}

pub trait Handler {
    /// Physical pixels of the client area; 120 units a notch, positive up or right.
    fn wheel(&self, units: i16, horizontal: bool, x: i32, y: i32);
    /// Shows the remote pointer with `show`, unless the mouse is on something of ours.
    fn cursor(&self, show: &dyn Fn(&Cursor));
    /// The user maximized the window.
    fn maximized(&self);
}

struct Hooked {
    handler: Weak<dyn Handler>,
    /// The window has our pointer, not one of GPUI.
    shown: Cell<bool>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<isize, Hooked>> = RefCell::default();
    static HIDDEN: Option<CursorImage> = CursorImage::new(1, 1, (0, 0), &[0; 4]).ok();
}

/// For as long as the caller keeps the handler.
pub fn hook(hwnd: isize, handler: Rc<dyn Handler>) {
    let handler = Rc::downgrade(&handler);
    let was = Cell::new(false);
    window::on_state(hwnd, {
        let handler = handler.clone();
        move || {
            let is = window::is_maximized(hwnd);
            if is
                && !was.replace(is)
                && let Some(handler) = handler.upgrade()
            {
                handler.maximized();
            }
            was.set(is);
        }
    });
    WINDOWS.with_borrow_mut(|windows| {
        windows.retain(|_, window| window.handler.strong_count() > 0);
        windows.insert(
            hwnd,
            Hooked {
                handler,
                shown: Cell::default(),
            },
        );
    });
}

/// Shows the right pointer now. The X server has one for each window, which GPUI sets too.
pub fn refresh_cursor(hwnd: isize) {
    WINDOWS.with_borrow(|windows| {
        let Some(window) = windows.get(&hwnd) else { return };
        let Some(handler) = window.handler.upgrade() else {
            return;
        };
        let shown = Cell::new(false);
        handler.cursor(&|pointer| {
            match pointer {
                Cursor::Default => return,
                Cursor::Hidden => HIDDEN.with(|hidden| cursor::show(hwnd, hidden.as_ref())),
                Cursor::Image(image) => cursor::show(hwnd, Some(image)),
            }
            shown.set(true);
        });
        if window.shown.replace(shown.get()) && !shown.get() {
            cursor::show(hwnd, None);
        }
    });
}

/// Makes a window a part of another: one taskbar button, minimized and closed together.
pub fn set_owner(hwnd: isize, owner: isize) {
    window::set_owner(hwnd, owner, false);
}

/// Shows a window and gives it the keyboard.
pub fn activate(hwnd: isize) {
    window::set_visible(hwnd, true);
    foreground::bring(hwnd);
}
