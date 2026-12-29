//! The keyboard of a session, as scan codes.
//!
//! The X server numbers the keys as the kernel does, plus 8, whatever the layout. The first 88 numbers of the kernel are
//! the scan codes of the first PC keyboards, which RDP sends.

use std::{cell::Cell, fmt, rc::Rc};

use x11rb::{
    CURRENT_TIME,
    protocol::xproto::{ConnectionExt as _, GrabMode, GrabStatus, ModMask},
};

use super::{
    events::{self, Happened},
    x11::{self, display},
};
pub use crate::key::{Key, Verdict};

/// Captures while alive. Create and drop it in the thread of the windows.
pub struct Capture {
    window: u32,
    state: Rc<State>,
}

#[derive(Default)]
struct State {
    window: u32,
    /// The user wants every key in the session.
    grab: Cell<bool>,
    /// The X server gave them to us.
    grabbed: Cell<bool>,
    focused: Cell<bool>,
    ctrl: Cell<bool>,
    /// Break went down: it comes up as Break, also when Ctrl is up before it.
    broken: Cell<bool>,
}

#[derive(Debug)]
pub struct Error;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("there is no X server")
    }
}

impl std::error::Error for Error {}

impl Capture {
    /// `on_key` runs in the thread of the windows, outside of any GPUI update. `focus` tells when the window gets or
    /// loses the keyboard: GPUI takes a grab for a loss.
    pub fn install(
        hwnd: isize,
        on_key: impl Fn(Key) -> Verdict + 'static,
        focus: impl Fn(bool) + 'static,
    ) -> Result<Self, Error> {
        let window = x11::window(hwnd).ok_or(Error)?;
        events::display().ok_or(Error)?;
        let state = Rc::new(State {
            window,
            ..State::default()
        });
        events::listen(window, {
            let state = state.clone();
            move |happened| match happened {
                Happened::Key { code, pressed } => {
                    // The desktop still had the keyboard when the window got the focus.
                    if state.grab.get() && state.focused.get() && !state.grabbed.get() {
                        state.apply();
                    }
                    for key in state.keys(code, pressed).into_iter().flatten() {
                        // GPUI has the key too: the view leaves it alone.
                        on_key(key);
                    }
                }
                Happened::Focus(focused) => {
                    if state.focused.replace(focused) != focused {
                        state.release();
                        state.apply();
                        focus(focused);
                    }
                }
                // Ours is seen here too.
                Happened::Grabbed if state.focused.get() && !state.grabbed.get() => {
                    state.release();
                    focus(false);
                    focus(true);
                }
                Happened::Grabbed | Happened::State | Happened::Moved => {}
            }
        });
        Ok(Self { window, state })
    }

    /// Whether Alt+Tab, the Super key and the like go to the session while the window has the keyboard.
    ///
    /// While off, the desktop acts on them and `on_key` does not get the Super key.
    pub fn grab_system_keys(&self, grab: bool) {
        if self.state.grab.replace(grab) != grab {
            self.state.apply();
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        events::ignore(self.window);
        self.state.grab.set(false);
        if self.state.focused.get() {
            self.state.apply();
        }
    }
}

impl State {
    /// Another window can get the release of a held key.
    fn release(&self) {
        self.ctrl.set(false);
        self.broken.set(false);
    }

    fn apply(&self) {
        self.grabbed.set(false);
        let Some(display) = events::display() else { return };
        if !(self.grab.get() && self.focused.get()) {
            return display.send(display.connection.ungrab_keyboard(CURRENT_TIME));
        }
        // Under Wayland, the desktop only lets a program that asks take its shortcuts.
        display.message(self.window, display.atoms._XWAYLAND_MAY_GRAB_KEYBOARD, [1, 0, 0, 0, 0]);
        let grab = display
            .connection
            .grab_keyboard(false, self.window, CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC);
        match grab
            .map_err(|error| error.to_string())
            .and_then(|cookie| cookie.reply().map_err(|error| error.to_string()))
        {
            Ok(reply) if reply.status == GrabStatus::SUCCESS => self.grabbed.set(true),
            // The next key asks again.
            Ok(reply) => log::debug!("the keyboard is not free yet: {:?}", reply.status),
            Err(error) => log::warn!("the shortcuts of the desktop stay here: {error}"),
        }
    }

    /// Pause is two keys.
    fn keys(&self, code: u8, pressed: bool) -> [Option<Key>; 2] {
        const PAUSE: u8 = 119;
        const CTRL: [u8; 2] = [29, 97];
        const SUPER: [u8; 2] = [125, 126];
        let Some(code) = code.checked_sub(8) else {
            return [None; 2];
        };
        if CTRL.contains(&code) {
            self.ctrl.set(pressed);
        }
        if SUPER.contains(&code) && !self.grabbed.get() {
            return [None; 2];
        }
        let key = |scancode, extended, extended1| Key {
            scancode,
            extended,
            extended1,
            pressed,
        };
        if code == PAUSE {
            // With Ctrl, it is Break.
            let broken = if pressed { self.ctrl.get() } else { self.broken.get() };
            self.broken.set(pressed && broken);
            return if broken {
                [Some(key(0x46, true, false)), None]
            } else {
                [Some(key(0x1d, false, true)), Some(key(0x45, false, false))]
            };
        }
        let Some((scancode, extended)) = scancode(code) else {
            return [None; 2];
        };
        [Some(key(scancode, extended, false)), None]
    }
}

/// The scan code of a key of the kernel, and whether it has the E0 prefix.
fn scancode(code: u8) -> Option<(u8, bool)> {
    let plain = |scancode| Some((scancode, false));
    let extended = |scancode| Some((scancode, true));
    match code {
        1..=83 | 86..=88 => plain(code),
        // Japanese and Brazilian keyboards.
        89 => plain(0x73),
        92 => plain(0x79),
        93 => plain(0x70),
        94 => plain(0x7b),
        121 => plain(0x7e),
        124 => plain(0x7d),
        117 => plain(0x59),
        // F13 to F23, then F24.
        183..=193 => plain(code - 183 + 0x64),
        194 => plain(0x76),
        96 => extended(0x1c),
        97 => extended(0x1d),
        98 => extended(0x35),
        99 => extended(0x37),
        100 => extended(0x38),
        102..=104 => extended(code - 102 + 0x47),
        105 => extended(0x4b),
        106 => extended(0x4d),
        107..=111 => extended(code - 107 + 0x4f),
        113 => extended(0x20),
        114 => extended(0x2e),
        115 => extended(0x30),
        125..=127 => extended(code - 125 + 0x5b),
        140 => extended(0x21),
        155 => extended(0x6c),
        163 => extended(0x19),
        164 => extended(0x22),
        165 => extended(0x10),
        166 => extended(0x24),
        172 => extended(0x32),
        _ => None,
    }
}

/// Lock key states: (scroll, num, caps).
pub fn lock_keys() -> (bool, bool, bool) {
    let mask = display()
        .and_then(|display| display.connection.query_pointer(display.root).ok()?.reply().ok())
        .map_or(0, |state| u16::from(state.mask));
    let is_on = |bit: ModMask| mask & u16::from(bit) != 0;
    // Num Lock is the second modifier everywhere. Scroll Lock is none.
    (false, is_on(ModMask::M2), is_on(ModMask::LOCK))
}

/// Whether a key is held now, whichever window got it. `key`: a virtual key of Windows, of those the shortcuts use.
pub fn is_held(key: u16) -> bool {
    let code: u8 = match key {
        0xa2 => 29,
        0xa3 => 97,
        0xa4 => 56,
        0xa5 => 100,
        // The row of the digits.
        0x31..=0x39 => (key - 0x31) as u8 + 2,
        _ => return false,
    };
    let code = usize::from(code + 8);
    display()
        .and_then(|display| display.connection.query_keymap().ok()?.reply().ok())
        .is_some_and(|keys| keys.keys[code / 8] & 1 << (code % 8) != 0)
}

/// The active keyboard layout, with the number Windows gives it (0x040C for French), as RDP announces it.
pub fn layout() -> u32 {
    x11::keyboard_names().map_or(US, |(layout, variant)| number(&layout, &variant))
}

const US: u32 = 0x0409;

fn number(layout: &str, variant: &str) -> u32 {
    match (layout, variant) {
        ("ch", "fr") => 0x100c,
        ("us", "dvorak") => 0x0001_0409,
        ("us", "intl" | "alt-intl") => 0x0002_0409,
        ("ca", "eng" | "multix") => 0x1009,
        ("fr", "bepo") => 0x0002_040c,
        ("ara", _) => 0x0401,
        ("bg", _) => 0x0402,
        ("cz", _) => 0x0405,
        ("dk", _) => 0x0406,
        ("de" | "at", _) => 0x0407,
        ("gr", _) => 0x0408,
        ("es", _) => 0x040a,
        ("fi", _) => 0x040b,
        ("fr", _) => 0x040c,
        ("il", _) => 0x040d,
        ("hu", _) => 0x040e,
        ("it", _) => 0x0410,
        ("jp", _) => 0x0411,
        ("kr", _) => 0x0412,
        ("nl", _) => 0x0413,
        ("no", _) => 0x0414,
        ("pl", _) => 0x0415,
        ("br", _) => 0x0416,
        ("ro", _) => 0x0418,
        ("ru", _) => 0x0419,
        ("hr", _) => 0x041a,
        ("sk", _) => 0x041b,
        ("se", _) => 0x041d,
        ("tr", _) => 0x041f,
        ("ua", _) => 0x0422,
        ("ch", _) => 0x0807,
        ("gb", _) => 0x0809,
        ("latam", _) => 0x080a,
        ("be", _) => 0x080c,
        ("pt", _) => 0x0816,
        ("ca", _) => 0x0c0c,
        _ => US,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_scan_codes_of_windows() {
        for (code, expected) in [
            (30, (0x1e, false)), // A of an English keyboard
            (87, (0x57, false)), // F11
            (103, (0x48, true)), // up
            (108, (0x50, true)), // down
            (104, (0x49, true)), // page up
            (107, (0x4f, true)), // end
            (111, (0x53, true)), // delete
            (125, (0x5b, true)), // Windows
            (127, (0x5d, true)), // menu
            (100, (0x38, true)), // AltGr
        ] {
            assert_eq!(scancode(code), Some(expected), "{code}");
        }
        assert_eq!(scancode(240), None);
    }

    #[test]
    fn pause_break_and_the_super_key() {
        let state = State::default();
        let codes = |state: &State, code: u8| {
            let keys = state.keys(code + 8, true).into_iter().flatten();
            keys.map(|key| (key.scancode, key.extended, key.extended1))
                .collect::<Vec<_>>()
        };
        assert_eq!(codes(&state, 119), [(0x1d, false, true), (0x45, false, false)]);
        assert_eq!(codes(&state, 29), [(0x1d, false, false)]);
        assert_eq!(codes(&state, 119), [(0x46, true, false)]);
        _ = state.keys(29 + 8, false);
        let released = state.keys(119 + 8, false).into_iter().flatten().next();
        assert_eq!(released.map(|key| (key.scancode, key.pressed)), Some((0x46, false)));
        assert!(codes(&state, 125).is_empty(), "it is for the desktop");
        state.grabbed.set(true);
        assert_eq!(codes(&state, 125), [(0x5b, true, false)]);
    }

    #[test]
    fn layouts_have_the_numbers_of_windows() {
        assert_eq!(number("fr", ""), 0x040c);
        assert_eq!(number("ch", "fr"), 0x100c);
        assert_eq!(number("unknown", ""), US);
    }
}
