//! What a key sends, as `xterm` does.

use crate::Modes;

/// The keys held with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
}

impl Held {
    /// As `xterm` counts them. 1: none.
    pub(crate) fn code(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.control)
    }
}

/// `key`: its name in GPUI, such as `enter`, `f5` or `c`. `None` for a key that types a character: the text comes
/// another way, with the layout of the keyboard and its dead keys.
pub fn encode_key(key: &str, held: Held, modes: Modes) -> Option<Vec<u8>> {
    let Held { shift, alt, control } = held;
    let code = held.code();
    let with_escape = |bytes: &[u8]| {
        let mut all = if alt { vec![0x1b] } else { Vec::new() };
        all.extend_from_slice(bytes);
        Some(all)
    };
    // Arrows, Home and End.
    let cursor = |letter: char| {
        Some(if code > 1 {
            format!("\x1b[1;{code}{letter}").into_bytes()
        } else if modes.application_cursor() {
            format!("\x1bO{letter}").into_bytes()
        } else {
            format!("\x1b[{letter}").into_bytes()
        })
    };
    let numbered = |number: u8| {
        Some(if code > 1 {
            format!("\x1b[{number};{code}~").into_bytes()
        } else {
            format!("\x1b[{number}~").into_bytes()
        })
    };
    let function = |letter: char| {
        Some(if code > 1 {
            format!("\x1b[1;{code}{letter}").into_bytes()
        } else {
            format!("\x1bO{letter}").into_bytes()
        })
    };
    match key {
        "enter" => with_escape(b"\r"),
        "backspace" => with_escape(if control { b"\x08" } else { b"\x7f" }),
        "tab" if shift => Some(b"\x1b[Z".to_vec()),
        "tab" => with_escape(b"\t"),
        "escape" => with_escape(b"\x1b"),
        "up" => cursor('A'),
        "down" => cursor('B'),
        "right" => cursor('C'),
        "left" => cursor('D'),
        "home" => cursor('H'),
        "end" => cursor('F'),
        "insert" => numbered(2),
        "delete" => numbered(3),
        "pageup" => numbered(5),
        "pagedown" => numbered(6),
        "f1" => function('P'),
        "f2" => function('Q'),
        "f3" => function('R'),
        "f4" => function('S'),
        "f5" => numbered(15),
        "f6" => numbered(17),
        "f7" => numbered(18),
        "f8" => numbered(19),
        "f9" => numbered(20),
        "f10" => numbered(21),
        "f11" => numbered(23),
        "f12" => numbered(24),
        "space" if control => with_escape(b"\0"),
        _ if control => {
            let mut characters = key.chars();
            let (Some(character), None) = (characters.next(), characters.next()) else {
                return None;
            };
            let byte = match character.to_ascii_lowercase() {
                letter @ 'a'..='z' => letter as u8 - b'a' + 1,
                '@' | '2' => 0,
                '[' | '3' => 0x1b,
                '\\' | '4' => 0x1c,
                ']' | '5' => 0x1d,
                '^' | '6' => 0x1e,
                '_' | '7' | '/' => 0x1f,
                '8' | '?' => 0x7f,
                _ => return None,
            };
            with_escape(&[byte])
        }
        _ => None,
    }
}
