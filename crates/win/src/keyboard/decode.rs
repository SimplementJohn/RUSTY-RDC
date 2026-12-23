//! From Windows' key messages to the scan codes RDP sends.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, VIRTUAL_KEY, VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END, VK_ESCAPE, VK_F4, VK_HOME,
    VK_INSERT, VK_LEFT, VK_LSHIFT, VK_LWIN, VK_NEXT, VK_NUMLOCK, VK_PACKET, VK_PAUSE, VK_PRIOR, VK_RIGHT, VK_RSHIFT,
    VK_RWIN, VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP,
};

use super::Key;

/// A key as Windows describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stroke {
    pub key: VIRTUAL_KEY,
    pub scancode: u8,
    pub extended: bool,
    /// Alt is held.
    pub alt: bool,
    pub pressed: bool,
}

impl Stroke {
    /// `lparam` of WM_KEYDOWN, WM_KEYUP and their WM_SYS twins: scan code in bits 16 to 23, E0 prefix in bit 24, Alt in
    /// bit 29, release in bit 31.
    pub fn from_message(wparam: usize, lparam: isize) -> Self {
        Self {
            key: VIRTUAL_KEY(wparam as u16),
            scancode: (lparam >> 16) as u8,
            extended: lparam & 1 << 24 != 0,
            alt: lparam & 1 << 29 != 0,
            pressed: lparam & 1 << 31 == 0,
        }
    }

    /// Whether Windows itself acts on this key. Ctrl+Alt+Del is not here: no program can take it.
    pub fn is_system_combination(&self, ctrl: bool) -> bool {
        match self.key {
            VK_LWIN | VK_RWIN => true,
            VK_TAB | VK_SPACE | VK_F4 => self.alt,
            VK_ESCAPE => self.alt || ctrl,
            _ => false,
        }
    }

    /// The keys to send, usually one. None for a character typed without a key (VK_PACKET).
    pub fn keys(&self) -> Vec<Key> {
        let key = |scancode, extended, pressed| Key {
            scancode,
            extended,
            extended1: false,
            pressed,
        };
        match self.key {
            // Its scan code field holds a part of the character.
            VK_PACKET => vec![],
            // E1 1D 45 on the wire. Windows only reports 45, which is Num Lock.
            VK_PAUSE => vec![
                Key {
                    extended1: true,
                    ..key(0x1D, false, self.pressed)
                },
                key(0x45, false, self.pressed),
            ],
            // Windows adds a prefix that the keyboard did not send.
            VK_NUMLOCK => vec![key(0x45, false, self.pressed)],
            // Windows only reports the release. With Alt the keyboard sends another code: 54.
            VK_SNAPSHOT if self.pressed => vec![],
            VK_SNAPSHOT if self.scancode == 0x54 => vec![key(0x54, false, true), key(0x54, false, false)],
            VK_SNAPSHOT => vec![key(0x37, true, true), key(0x37, true, false)],
            _ => self
                .code()
                .map(|(scancode, extended)| key(scancode, extended, self.pressed))
                .into_iter()
                .collect(),
        }
    }

    fn code(&self) -> Option<(u8, bool)> {
        // Some drivers flag the right Shift, which has its own code and no prefix.
        let is_shift = matches!(self.key, VK_SHIFT | VK_LSHIFT | VK_RSHIFT);
        if self.scancode != 0 {
            return Some((self.scancode, self.extended && !is_shift));
        }
        // Programs that type for the user often leave the scan code out.
        // SAFETY: a table lookup.
        let code = unsafe { MapVirtualKeyW(self.key.0.into(), MAPVK_VK_TO_VSC_EX) };
        let [scancode, prefix, ..] = code.to_le_bytes();
        let extended = self.extended || prefix == 0xE0 || is_navigation(self.key);
        (scancode != 0).then_some((scancode, extended && !is_shift))
    }
}

/// Keys MapVirtualKeyW takes for their numeric pad twins.
fn is_navigation(key: VIRTUAL_KEY) -> bool {
    matches!(
        key,
        VK_PRIOR
            | VK_NEXT
            | VK_END
            | VK_HOME
            | VK_LEFT
            | VK_UP
            | VK_RIGHT
            | VK_DOWN
            | VK_INSERT
            | VK_DELETE
            | VK_DIVIDE
    )
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_CANCEL, VK_CONTROL, VK_F5, VK_MENU, VK_RETURN};

    use super::*;

    const EXTENDED: isize = 1 << 24;
    const ALT: isize = 1 << 29;
    const RELEASED: isize = 1 << 31 | 1 << 30;

    fn stroke(key: VIRTUAL_KEY, scancode: isize, flags: isize) -> Stroke {
        Stroke::from_message(key.0.into(), scancode << 16 | flags | 1)
    }

    /// (scan code, E0, E1, pressed)
    fn sent(key: VIRTUAL_KEY, scancode: isize, flags: isize) -> Vec<(u8, bool, bool, bool)> {
        stroke(key, scancode, flags)
            .keys()
            .into_iter()
            .map(|key| (key.scancode, key.extended, key.extended1, key.pressed))
            .collect()
    }

    #[test]
    fn plain_and_extended_keys() {
        assert_eq!(sent(VK_A, 0x10, 0), [(0x10, false, false, true)]);
        assert_eq!(sent(VK_A, 0x10, RELEASED), [(0x10, false, false, false)]);
        assert_eq!(sent(VK_RETURN, 0x1C, EXTENDED), [(0x1C, true, false, true)]);
        assert_eq!(sent(VK_CONTROL, 0x1D, EXTENDED), [(0x1D, true, false, true)]);
        assert_eq!(sent(VK_MENU, 0x38, EXTENDED | ALT), [(0x38, true, false, true)]);
        // The repeat count and the "was already down" bit change nothing.
        assert_eq!(sent(VK_A, 0x10, 1 << 30 | 7), [(0x10, false, false, true)]);
    }

    #[test]
    fn right_shift_never_has_a_prefix() {
        assert_eq!(sent(VK_SHIFT, 0x36, 0), [(0x36, false, false, true)]);
        assert_eq!(sent(VK_SHIFT, 0x36, EXTENDED), [(0x36, false, false, true)]);
    }

    #[test]
    fn pause_and_num_lock_are_not_confused() {
        assert_eq!(sent(VK_NUMLOCK, 0x45, EXTENDED), [(0x45, false, false, true)]);
        assert_eq!(
            sent(VK_PAUSE, 0x45, 0),
            [(0x1D, false, true, true), (0x45, false, false, true)]
        );
        assert_eq!(
            sent(VK_PAUSE, 0x45, RELEASED),
            [(0x1D, false, true, false), (0x45, false, false, false)]
        );
        // Ctrl+Pause is another key.
        assert_eq!(sent(VK_CANCEL, 0x46, EXTENDED), [(0x46, true, false, true)]);
    }

    #[test]
    fn print_screen_is_complete_and_sent_once() {
        assert_eq!(sent(VK_SNAPSHOT, 0x37, EXTENDED), []);
        assert_eq!(
            sent(VK_SNAPSHOT, 0x37, EXTENDED | RELEASED),
            [(0x37, true, false, true), (0x37, true, false, false)]
        );
        assert_eq!(
            sent(VK_SNAPSHOT, 0x54, ALT | RELEASED),
            [(0x54, false, false, true), (0x54, false, false, false)]
        );
    }

    #[test]
    fn injected_keys_without_scan_code_get_one() {
        assert_eq!(sent(VK_RETURN, 0, 0), [(0x1C, false, false, true)]);
        assert_eq!(sent(VK_F5, 0, 0), [(0x3F, false, false, true)]);
        assert_eq!(sent(VK_UP, 0, 0), [(0x48, true, false, true)]);
        assert_eq!(sent(VK_DELETE, 0, 0), [(0x53, true, false, true)]);
        assert_eq!(sent(VK_LWIN, 0, 0), [(0x5B, true, false, true)]);
        assert_eq!(sent(VK_SHIFT, 0, 0), [(0x2A, false, false, true)]);
        // A character, with a part of it where the scan code goes.
        assert_eq!(sent(VK_PACKET, 0x41, 0), []);
    }

    #[test]
    fn combinations_windows_acts_on() {
        let is_system = |key, flags, ctrl| stroke(key, 1, flags).is_system_combination(ctrl);
        assert!(is_system(VK_LWIN, 0, false));
        assert!(is_system(VK_TAB, ALT, false));
        assert!(is_system(VK_F4, ALT, false));
        assert!(is_system(VK_SPACE, ALT, false));
        assert!(is_system(VK_ESCAPE, ALT, false));
        assert!(is_system(VK_ESCAPE, 0, true));
        assert!(!is_system(VK_TAB, 0, true));
        assert!(!is_system(VK_ESCAPE, 0, false));
        assert!(!is_system(VK_DELETE, ALT, true));
        assert!(!is_system(VK_A, ALT, false));
    }
}
