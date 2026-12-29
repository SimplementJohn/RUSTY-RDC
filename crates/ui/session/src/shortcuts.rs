//! The key combinations of mstsc itself, Ctrl+Alt+Break and Ctrl+Alt+End, and ours: Alt+S, and Alt+1 to Alt+9.

use win::keyboard::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Send,
    /// The repetition of a combination that ran already.
    Ignore,
    ToggleFullscreen,
    CtrlAltDel,
    ToggleStats,
    /// To this tile of the dock, from 0.
    Switch(usize),
}

const CTRL: u8 = 0x1d;
const ALT: u8 = 0x38;
/// These with the E0 prefix. Without it: Scroll Lock, and the numeric pad.
const BREAK: u8 = 0x46;
const END: u8 = 0x4f;
/// Without the E0 prefix. The same places on every Latin keyboard, whatever the keys type there.
const S: u8 = 0x1f;
const FIRST_DIGIT: u8 = 0x02;
const LAST_DIGIT: u8 = 0x0a;

/// Follows the keys held to recognise the combinations.
#[derive(Default)]
pub struct Shortcuts {
    /// Left, right.
    ctrl: [bool; 2],
    /// Left, then right: AltGr, which types characters.
    alt: [bool; 2],
    ran: Option<u8>,
    /// How many the dock has. With one, the digits are for the remote computer.
    pub tiles: usize,
}

impl Shortcuts {
    pub fn key(&mut self, key: Key) -> Action {
        // The E1 prefix is a part of Pause.
        if key.extended1 {
            return Action::Send;
        }
        match (key.scancode, key.extended) {
            (CTRL, _) => self.ctrl[usize::from(key.extended)] = key.pressed,
            (ALT, _) => self.alt[usize::from(key.extended)] = key.pressed,
            (code @ (BREAK | END), true) | (code @ (S | FIRST_DIGIT..=LAST_DIGIT), false) => {
                if self.ran == Some(code) {
                    if !key.pressed {
                        self.ran = None;
                    }
                    return Action::Ignore;
                }
                if let Some(action) = self.action(code).filter(|_| key.pressed) {
                    self.ran = Some(code);
                    return action;
                }
            }
            _ => {}
        }
        Action::Send
    }

    fn action(&self, code: u8) -> Option<Action> {
        let ctrl = self.ctrl.contains(&true);
        let only_alt = self.alt == [true, false] && !ctrl;
        match code {
            BREAK if ctrl && self.alt.contains(&true) => Some(Action::ToggleFullscreen),
            END if ctrl && self.alt.contains(&true) => Some(Action::CtrlAltDel),
            S if only_alt => Some(Action::ToggleStats),
            FIRST_DIGIT..=LAST_DIGIT if only_alt => {
                let tile = usize::from(code - FIRST_DIGIT);
                (self.tiles > 1 && tile < self.tiles).then_some(Action::Switch(tile))
            }
            _ => None,
        }
    }

    /// When the window gets the keyboard: Alt and a digit may be held since the session before. `is_down`: for a
    /// virtual key.
    pub fn resume(&mut self, is_down: impl Fn(u16) -> bool) {
        const LEFT_CTRL: u16 = 0xa2;
        const RIGHT_CTRL: u16 = 0xa3;
        const LEFT_ALT: u16 = 0xa4;
        const RIGHT_ALT: u16 = 0xa5;
        const DIGIT_1: u16 = 0x31;
        if self.tiles < 2 {
            return;
        }
        self.ctrl = [LEFT_CTRL, RIGHT_CTRL].map(&is_down);
        self.alt = [LEFT_ALT, RIGHT_ALT].map(&is_down);
        if self.alt[0] {
            // Until it is released.
            let mut digits = (FIRST_DIGIT..=LAST_DIGIT).zip(DIGIT_1..);
            self.ran = digits.find(|(_, key)| is_down(*key)).map(|(code, _)| code);
        }
    }

    /// When the window loses the focus: the releases go elsewhere.
    pub fn reset(&mut self) {
        *self = Self {
            tiles: self.tiles,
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
        shortcuts.key(key(ALT, true, false));
        shortcuts.key(key(ALT, false, true));
        assert_eq!(shortcuts.key(key(S, false, true)), Action::ToggleStats);
        assert_eq!(shortcuts.key(key(S, false, true)), Action::Ignore);
        assert_eq!(shortcuts.key(key(S, false, false)), Action::Ignore);
        // Ctrl+Alt+S is for the remote computer.
        shortcuts.key(key(CTRL, false, true));
        assert_eq!(shortcuts.key(key(S, false, true)), Action::Send);
    }

    #[test]
    fn a_digit_goes_to_a_tile_that_is_there() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.key(key(ALT, false, true));
        let press = |shortcuts: &mut Shortcuts, digit: u8| {
            let action = shortcuts.key(key(digit + 1, false, true));
            shortcuts.key(key(digit + 1, false, false));
            action
        };
        assert_eq!(press(&mut shortcuts, 1), Action::Send, "one session");
        shortcuts.tiles = 3;
        assert_eq!(press(&mut shortcuts, 1), Action::Switch(0));
        assert_eq!(press(&mut shortcuts, 3), Action::Switch(2));
        assert_eq!(press(&mut shortcuts, 4), Action::Send);
        // `#`, `{` and the like on a French keyboard.
        shortcuts.reset();
        shortcuts.key(key(ALT, true, true));
        assert_eq!(press(&mut shortcuts, 3), Action::Send);
    }

    #[test]
    fn a_held_digit_does_not_run_again_in_the_next_session() {
        let mut next = Shortcuts {
            tiles: 2,
            ..Shortcuts::default()
        };
        // Left Alt and 2 are down since the session before.
        next.resume(|key| [0xa4, 0x32].contains(&key));
        assert_eq!(next.key(key(3, false, true)), Action::Ignore);
        assert_eq!(next.key(key(3, false, false)), Action::Ignore);
        assert_eq!(next.key(key(2, false, true)), Action::Switch(0));
        next.resume(|_| false);
        assert_eq!(next.key(key(3, false, true)), Action::Send);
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
