//! The key combinations of mstsc itself: Ctrl+Alt+Break and Ctrl+Alt+End.

use win::keyboard::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Send,
    /// The repetition of a combination that ran already.
    Ignore,
    ToggleFullscreen,
    CtrlAltDel,
}

const CTRL: u8 = 0x1d;
const ALT: u8 = 0x38;
/// Both with the E0 prefix. Without it: Scroll Lock, and 1 on the numeric pad.
const BREAK: u8 = 0x46;
const END: u8 = 0x4f;

/// Follows the keys held to recognise the combinations.
#[derive(Default)]
pub struct Shortcuts {
    /// Left, right.
    ctrl: [bool; 2],
    alt: [bool; 2],
    ran: Option<u8>,
}

impl Shortcuts {
    pub fn key(&mut self, key: Key) -> Action {
        // The E1 prefix is a part of Pause.
        if key.extended1 {
            return Action::Send;
        }
        match key.scancode {
            CTRL => self.ctrl[usize::from(key.extended)] = key.pressed,
            ALT => self.alt[usize::from(key.extended)] = key.pressed,
            code @ (BREAK | END) if key.extended => {
                if self.ran == Some(code) {
                    if !key.pressed {
                        self.ran = None;
                    }
                    return Action::Ignore;
                }
                if key.pressed && self.ctrl.contains(&true) && self.alt.contains(&true) {
                    self.ran = Some(code);
                    return if code == BREAK {
                        Action::ToggleFullscreen
                    } else {
                        Action::CtrlAltDel
                    };
                }
            }
            _ => {}
        }
        Action::Send
    }

    /// When the window loses the focus: the releases go elsewhere.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(scancode: u8, extended: bool, pressed: bool) -> Key {
        Key {
            scancode,
            extended,
            extended1: false,
            pressed,
        }
    }

    #[test]
    fn a_held_combination_runs_once() {
        let mut shortcuts = Shortcuts::default();
        assert_eq!(shortcuts.key(key(CTRL, false, true)), Action::Send);
        assert_eq!(shortcuts.key(key(ALT, false, true)), Action::Send);
        assert_eq!(shortcuts.key(key(END, true, true)), Action::CtrlAltDel);
        assert_eq!(shortcuts.key(key(END, true, true)), Action::Ignore);
        assert_eq!(shortcuts.key(key(END, true, false)), Action::Ignore);
        assert_eq!(shortcuts.key(key(BREAK, true, true)), Action::ToggleFullscreen);
        assert_eq!(shortcuts.key(key(BREAK, true, false)), Action::Ignore);
        assert_eq!(shortcuts.key(key(END, true, true)), Action::CtrlAltDel);
    }

    #[test]
    fn other_uses_of_the_same_keys_reach_the_session() {
        let mut shortcuts = Shortcuts::default();
        assert_eq!(shortcuts.key(key(END, true, true)), Action::Send);
        shortcuts.key(key(CTRL, true, true));
        assert_eq!(shortcuts.key(key(END, true, true)), Action::Send);
        assert_eq!(shortcuts.key(key(BREAK, true, true)), Action::Send);
        shortcuts.key(key(ALT, true, true));
        // 1 on the numeric pad, and Scroll Lock.
        assert_eq!(shortcuts.key(key(END, false, true)), Action::Send);
        assert_eq!(shortcuts.key(key(BREAK, false, true)), Action::Send);
        // Alt+Tab took the focus away before the releases.
        shortcuts.reset();
        assert_eq!(shortcuts.key(key(END, true, true)), Action::Send);
    }

    #[test]
    fn pause_does_not_hold_ctrl() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.key(Key {
            extended1: true,
            ..key(CTRL, false, true)
        });
        shortcuts.key(key(ALT, false, true));
        assert_eq!(shortcuts.key(key(END, true, true)), Action::Send);
    }
}
