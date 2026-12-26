//! HyperGlass, the glass of Rusty Files: its own crate draws the screen behind a window, bent and frosted, below the
//! picture of the window. Only for the add-on of Rusty Files, see `docs/decisions/0024`.

use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindow};

/// Percents, as Rusty Files has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glass {
    pub frost: u8,
    pub tint: u8,
    pub refraction: u8,
    pub saturation: u8,
}

/// The windows that have it.
static WINDOWS: Mutex<BTreeSet<isize>> = Mutex::new(BTreeSet::new());

fn windows() -> std::sync::MutexGuard<'static, BTreeSet<isize>> {
    WINDOWS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `false`: this computer cannot draw it. It may also find out later: see [`tidy`].
pub fn attach(hwnd: isize, dark: bool, glass: Glass) -> bool {
    rf_glass::set_look(rf_glass::LookParams {
        frost: glass.frost.into(),
        tint: glass.tint.into(),
        refraction: glass.refraction.into(),
        saturation: glass.saturation.into(),
    });
    if !rf_glass::attach(hwnd, dark) {
        rf_glass::detach(hwnd);
        return false;
    }
    windows().insert(hwnd);
    true
}

/// Nothing for a window without glass.
pub fn detach(hwnd: isize) {
    if windows().remove(&hwnd) {
        rf_glass::detach(hwnd);
    }
}

/// Forgets the windows that closed. `false`: the glass of one stopped, and it needs another material.
pub fn tidy() -> bool {
    let known: Vec<isize> = windows().iter().copied().collect();
    let mut works = true;
    for hwnd in known {
        // SAFETY: a plain query, for any value.
        let is_open = unsafe { IsWindow(Some(HWND(hwnd as *mut _))) }.as_bool();
        if !is_open {
            detach(hwnd);
        } else if let rf_glass::GlassState::Failed(_) = rf_glass::state(hwnd) {
            works = false;
        }
    }
    works
}
