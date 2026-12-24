//! The key combinations of mstsc itself, Ctrl+Alt+Break and Ctrl+Alt+End, and ours: Ctrl+Alt+S, Ctrl+Alt+Left and Ctrl+Alt+Right.

use win::keyboard::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Send,
    /// The repetition of a combination that ran already.
    Ignore,
    ToggleFullscreen,
    CtrlAltDel,
    ToggleStats,
    /// To the next session, or the one before.
    Switch(bool),
}

const CTRL: u8 = 0x1d;
const ALT: u8 = 0x38;
/// These with the E0 prefix. Without it: Scroll Lock, and the numeric pad.
const BREAK: u8 = 0x46;
const END: u8 = 0x4f;
const LEFT: u8 = 0x4b;
const RIGHT: u8 = 0x4d;
/// Without the E0 prefix. The same place on every Latin keyboard.
const S: u8 = 0x1f;

/// Follows the keys held to recognise the combinations.
#[derive(Default)]
pub struct Shortcuts {
    /// Left, right.
    ctrl: [bool; 2],
    alt: [bool; 2],
    ran: Option<u8>,
    /// There are other sessions. Otherwise Ctrl+Alt+Left and Right are for the remote computer.
    pub can_switch: bool,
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
            LEFT | RIGHT if !self.can_switch => {}
            code @ (BREAK | END | S | LEFT | RIGHT) if key.extended == (code != S) => {
                if self.ran == Some(code) {
                    if !key.pressed {
                        self.ran = None;
                    }
                    return Action::Ignore;
                }
                if key.pressed && self.ctrl.contains(&true) && self.alt.contains(&true) {
                    self.ran = Some(code);
                    return match code {
                        BREAK => Action::ToggleFullscreen,
                        END => Action::CtrlAltDel,
                        LEFT | RIGHT => Action::Switch(code == RIGHT),
                        _ => Action::ToggleStats,
                    };
                }
            }
            _ => {}
        }
        Action::Send
    }

    /// When the window gets the keyboard: Ctrl+Alt and an arrow may be held since the session before. `is_down`: for a
    /// virtual key.
    pub fn resume(&mut self, is_down: impl Fn(u16) -> bool) {
        const LEFT_CTRL: u16 = 0xa2;
        const RIGHT_CTRL: u16 = 0xa3;
        const LEFT_ALT: u16 = 0xa4;
        const RIGHT_ALT: u16 = 0xa5;
        if !self.can_switch {
            return;
        }
        self.ctrl = [LEFT_CTRL, RIGHT_CTRL].map(&is_down);
        self.alt = [LEFT_ALT, RIGHT_ALT].map(&is_down);
        if self.ctrl.contains(&true) && self.alt.contains(&true) {
            // Until it is released.
            let arrows = [(0x25, LEFT), (0x27, RIGHT)];
            self.ran = arrows.into_iter().find(|(key, _)| is_down(*key)).map(|(_, code)| code);
        }
    }

    /// When the window loses the focus: the releases go elsewhere.
    pub fn reset(&mut self) {
        *self = Self {
            can_switch: self.can_switch,
            ..Self::default()
        };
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
    fn the_stats_have_a_combination_that_altgr_does_not_run() {
        let mut shortcuts = Shortcuts::default();
        // AltGr is the right Alt: the Ctrl that Windows adds to it never gets here.
        shortcuts.key(key(ALT, true, true));
        assert_eq!(shortcuts.key(key(S, false, true)), Action::Send);
        assert_eq!(shortcuts.key(key(S, false, false)), Action::Send);
        shortcuts.key(key(CTRL, false, true));
        assert_eq!(shortcuts.key(key(S, false, true)), Action::ToggleStats);
        assert_eq!(shortcuts.key(key(S, false, true)), Action::Ignore);
        assert_eq!(shortcuts.key(key(S, false, false)), Action::Ignore);
    }

    #[test]
    fn the_arrows_only_switch_when_there_is_another_session() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.key(key(CTRL, false, true));
        shortcuts.key(key(ALT, false, true));
        assert_eq!(shortcuts.key(key(RIGHT, true, true)), Action::Send);
        assert_eq!(shortcuts.key(key(RIGHT, true, false)), Action::Send);
        shortcuts.can_switch = true;
        // 4 on the numeric pad.
        assert_eq!(shortcuts.key(key(LEFT, false, true)), Action::Send);
        assert_eq!(shortcuts.key(key(LEFT, true, true)), Action::Switch(false));
        shortcuts.reset();
        shortcuts.key(key(CTRL, false, true));
        shortcuts.key(key(ALT, false, true));
        assert_eq!(shortcuts.key(key(RIGHT, true, true)), Action::Switch(true));
    }

    #[test]
    fn a_held_arrow_goes_through_the_sessions_one_press_at_a_time() {
        let mut next = Shortcuts {
            can_switch: true,
            ..Shortcuts::default()
        };
        // Left Ctrl, left Alt and Right are down since the session before.
        next.resume(|key| [0xa2, 0xa4, 0x27].contains(&key));
        assert_eq!(next.key(key(RIGHT, true, true)), Action::Ignore);
        assert_eq!(next.key(key(RIGHT, true, false)), Action::Ignore);
        assert_eq!(next.key(key(RIGHT, true, true)), Action::Switch(true));
        next.resume(|_| false);
        assert_eq!(next.key(key(LEFT, true, true)), Action::Send);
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
