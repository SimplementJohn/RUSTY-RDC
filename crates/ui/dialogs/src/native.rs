//! What a dialog needs from the system: an owner window, disabled while the dialog is open.
//!
//! GPUI's own dialogs are not used: they take the active window for owner, whatever it is, and none while the app is in
//! the background.

use std::cell::RefCell;

pub use system::show_over;

#[cfg_attr(windows, path = "native_windows.rs")]
#[cfg_attr(target_os = "linux", path = "native_linux.rs")]
mod system;

thread_local! {
    /// Owner and dialog of each open dialog, oldest first. An owner may have several, the progress and a question.
    static OPEN: RefCell<Vec<(isize, isize)>> = const { RefCell::new(Vec::new()) };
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
        system::focus(target);
    }
}

/// A dialog keeps this window waiting.
#[cfg(all(test, not(windows)))]
pub fn is_waiting(owner: isize) -> bool {
    OPEN.with_borrow(|open| open.iter().any(|entry| entry.0 == owner))
}
