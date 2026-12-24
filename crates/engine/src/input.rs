//! Keyboard and mouse: what is held, and what waits to be sent.

use std::collections::VecDeque;

use ironrdp::input::{Database, MousePosition, Operation, Scancode, WheelRotations, synchronize_event};
use ironrdp::pdu::input::MousePdu;
use ironrdp::pdu::input::fast_path::{FastPathInputEvent, KeyboardFlags};
use ironrdp::pdu::input::mouse::PointerFlags;
use smallvec::SmallVec;

use crate::MouseButton;

/// Beyond this, the session does not follow any more: new input is lost, but never the release of what is held.
const CAPACITY: usize = 1024;

/// Events sent in one packet.
const BATCH: usize = 15;

#[derive(Default)]
pub(crate) struct Input {
    /// Input is dropped while no session receives it.
    open: bool,
    held: Database,
    /// Keys with the E1 prefix, which [`Database`] does not know.
    held_extended1: Vec<u8>,
    queue: VecDeque<FastPathInputEvent>,
}

impl Input {
    pub(crate) fn open(&mut self) {
        self.open = true;
    }

    /// Everything held is released first: the releases go out if the connection comes back.
    pub(crate) fn close(&mut self) {
        self.release_all();
        self.open = false;
    }

    /// Empty while closed.
    pub(crate) fn next_batch(&mut self) -> SmallVec<[FastPathInputEvent; 2]> {
        if !self.open {
            return SmallVec::new();
        }
        self.queue.drain(..self.queue.len().min(BATCH)).collect()
    }

    pub(crate) fn key(&mut self, scancode: u8, extended: bool, extended1: bool, pressed: bool) {
        if extended1 {
            return self.key_extended1(scancode, pressed);
        }
        let key = Scancode::from_u8(extended, scancode);
        if !pressed {
            return self.apply(Operation::KeyReleased(key));
        }
        if self.full() {
            return;
        }
        if self.held.is_key_pressed(key) {
            // Auto-repeat: more presses. `Database` would release the key in between, and Windows acts on the
            // release of Alt or of the Windows key.
            let flags = if extended {
                KeyboardFlags::EXTENDED
            } else {
                KeyboardFlags::empty()
            };
            self.queue.push_back(FastPathInputEvent::KeyboardEvent(flags, scancode));
        } else {
            self.apply(Operation::KeyPressed(key));
        }
    }

    fn key_extended1(&mut self, scancode: u8, pressed: bool) {
        let held = self.held_extended1.iter().position(|held| *held == scancode);
        let mut flags = KeyboardFlags::EXTENDED1;
        match (pressed, held) {
            (true, _) if self.full() => return,
            (true, None) => self.held_extended1.push(scancode),
            (true, Some(_)) => {}
            (false, Some(index)) => {
                self.held_extended1.swap_remove(index);
                flags |= KeyboardFlags::RELEASE;
            }
            (false, None) => return,
        }
        self.queue.push_back(FastPathInputEvent::KeyboardEvent(flags, scancode));
    }

    pub(crate) fn ctrl_alt_del(&mut self) {
        const CTRL: Scancode = Scancode::from_u8(false, 0x1d);
        const ALT: Scancode = Scancode::from_u8(false, 0x38);
        const DELETE: Scancode = Scancode::from_u8(true, 0x53);

        if self.full() {
            return;
        }
        // The user may hold some of them, for Ctrl+Alt+End: they start from released.
        self.release_all();
        for key in [CTRL, ALT, DELETE] {
            self.apply(Operation::KeyPressed(key));
        }
        for key in [DELETE, ALT, CTRL] {
            self.apply(Operation::KeyReleased(key));
        }
    }

    /// These keys down in order, then up. `(extended, scancode)`.
    pub(crate) fn chord(&mut self, keys: &[(bool, u8)]) {
        if self.full() {
            return;
        }
        self.release_all();
        for &(extended, scancode) in keys {
            self.apply(Operation::KeyPressed(Scancode::from_u8(extended, scancode)));
        }
        for &(extended, scancode) in keys.iter().rev() {
            self.apply(Operation::KeyReleased(Scancode::from_u8(extended, scancode)));
        }
    }

    /// Characters, whatever the keyboard layout. All of them or none: half a command is another command.
    pub(crate) fn text(&mut self, text: &str) -> bool {
        let events = 2 * text.encode_utf16().count();
        if !self.open || self.queue.len() + events > CAPACITY {
            return false;
        }
        self.release_all();
        for character in text.chars() {
            self.apply(Operation::UnicodeKeyPressed(character));
            self.apply(Operation::UnicodeKeyReleased(character));
        }
        true
    }

    pub(crate) fn release_all(&mut self) {
        let released = self.held.release_all();
        self.queue.extend(released);
        for scancode in std::mem::take(&mut self.held_extended1) {
            let flags = KeyboardFlags::EXTENDED1 | KeyboardFlags::RELEASE;
            self.queue.push_back(FastPathInputEvent::KeyboardEvent(flags, scancode));
        }
    }

    pub(crate) fn lock_keys(&mut self, scroll: bool, num: bool, caps: bool) {
        if !self.full() {
            self.queue.push_back(synchronize_event(scroll, num, caps, false));
        }
    }

    pub(crate) fn mouse_move(&mut self, x: u16, y: u16) {
        if !self.open {
            return;
        }
        // Only where the pointer is now matters.
        if self.queue.back().is_some_and(is_move) {
            self.queue.pop_back();
        } else if self.full() {
            return;
        }
        self.held.apply([Operation::MouseMove(MousePosition { x, y })]);
        self.queue.push_back(FastPathInputEvent::MouseEvent(MousePdu {
            flags: PointerFlags::MOVE,
            number_of_wheel_rotation_units: 0,
            x_position: x,
            y_position: y,
        }));
    }

    pub(crate) fn mouse_button(&mut self, button: MouseButton, pressed: bool, x: u16, y: u16) {
        use ironrdp::input::MouseButton as Rdp;

        let button = match button {
            MouseButton::Left => Rdp::Left,
            MouseButton::Right => Rdp::Right,
            MouseButton::Middle => Rdp::Middle,
            MouseButton::Back => Rdp::X1,
            MouseButton::Forward => Rdp::X2,
        };
        if pressed && self.full() {
            return;
        }
        // The event carries this position itself.
        self.held.apply([Operation::MouseMove(MousePosition { x, y })]);
        self.apply(if pressed {
            Operation::MouseButtonPressed(button)
        } else {
            Operation::MouseButtonReleased(button)
        });
    }

    pub(crate) fn wheel(&mut self, units: i16, horizontal: bool, x: u16, y: u16) {
        if self.full() {
            return;
        }
        self.held.apply([Operation::MouseMove(MousePosition { x, y })]);
        // One event holds less than three notches.
        let mut left = units;
        while left != 0 {
            let part = left.clamp(-240, 240);
            left -= part;
            self.apply(Operation::WheelRotations(WheelRotations {
                is_vertical: !horizontal,
                rotation_units: part,
            }));
        }
    }

    fn full(&self) -> bool {
        !self.open || self.queue.len() >= CAPACITY
    }

    fn apply(&mut self, operation: Operation) {
        let events = self.held.apply([operation]);
        self.queue.extend(events);
    }
}

fn is_move(event: &FastPathInputEvent) -> bool {
    matches!(event, FastPathInputEvent::MouseEvent(mouse) if mouse.flags == PointerFlags::MOVE)
}

#[cfg(test)]
mod tests;
