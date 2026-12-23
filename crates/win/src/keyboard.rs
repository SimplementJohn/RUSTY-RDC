//! Keyboard capture for a session window. GPUI does not expose scan codes, so they are read from the window's
//! messages, and Windows key combinations from a low-level hook.

/// A key as RDP sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// Set 1 scan code, without the E0/E1 prefix.
    pub scancode: u8,
    /// E0 prefix.
    pub extended: bool,
    /// E1 prefix (Pause).
    pub extended1: bool,
    pub pressed: bool,
}

/// What the callback does with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Sent to the session; local Windows must not see it.
    Consumed,
    PassThrough,
}

/// Captures while alive. Create and drop it on the window's thread.
pub struct Capture {
    _private: (),
}

impl Capture {
    /// `on_key` runs on the window's thread, inside its message handling: it must be quick and must not re-enter GPUI.
    pub fn install(_hwnd: isize, _on_key: impl Fn(Key) -> Verdict + 'static) -> Result<Self, windows::core::Error> {
        todo!()
    }

    /// Whether Alt+Tab, the Windows key and the like go to the session while the window is in the foreground.
    pub fn grab_system_keys(&self, _grab: bool) {
        todo!()
    }
}

/// Lock key states: (scroll, num, caps).
pub fn lock_keys() -> (bool, bool, bool) {
    todo!()
}

/// The active keyboard layout identifier, as RDP announces it (0x040C for French).
pub fn layout() -> u32 {
    todo!()
}
