//! HyperGlass, the glass of Rusty Files: its own crate draws the screen behind a window, bent and frosted, below the
//! picture of the window. See `docs/decisions/0025`.

use std::{
    collections::BTreeMap,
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

/// What a window shows of its glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    /// Nothing yet: a see-through window would show the desktop as it is.
    Starting,
    Running,
    Failed,
}

/// The windows that have it, and whether it is the dark one.
static WINDOWS: Mutex<BTreeMap<isize, bool>> = Mutex::new(BTreeMap::new());

fn windows() -> std::sync::MutexGuard<'static, BTreeMap<isize, bool>> {
    WINDOWS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn is_attached(hwnd: isize, dark: bool) -> bool {
    windows().get(&hwnd) == Some(&dark)
}

pub fn state(hwnd: isize) -> State {
    match rf_glass::state(hwnd) {
        rf_glass::GlassState::Off => State::Off,
        rf_glass::GlassState::Starting => State::Starting,
        rf_glass::GlassState::Running => State::Running,
        rf_glass::GlassState::Failed(_) => State::Failed,
    }
}

/// Of every window at once.
pub fn set_look(glass: Glass) {
    rf_glass::set_look(rf_glass::LookParams {
        frost: glass.frost.into(),
        tint: glass.tint.into(),
        refraction: glass.refraction.into(),
        saturation: glass.saturation.into(),
    });
}

/// `false`: this computer cannot draw it. It may also find out later: see [`tidy`].
pub fn attach(hwnd: isize, dark: bool, glass: Glass) -> bool {
    set_look(glass);
    if !rf_glass::attach(hwnd, dark) {
        rf_glass::detach(hwnd);
        return false;
    }
    windows().insert(hwnd, dark);
    true
}

/// Nothing for a window without glass.
pub fn detach(hwnd: isize) {
    if windows().remove(&hwnd).is_some() {
        rf_glass::detach(hwnd);
    }
}

/// Forgets the windows that closed. `Some`: why the glass of one stopped. It needs another material.
pub fn tidy() -> Option<String> {
    let known: Vec<isize> = windows().keys().copied().collect();
    let mut failure = None;
    for hwnd in known {
        // SAFETY: a plain query, for any value.
        let is_open = unsafe { IsWindow(Some(HWND(hwnd as *mut _))) }.as_bool();
        if !is_open {
            detach(hwnd);
        } else if let rf_glass::GlassState::Failed(why) = rf_glass::state(hwnd) {
            failure = Some(why);
        }
    }
    failure
}
