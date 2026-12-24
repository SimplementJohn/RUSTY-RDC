//! Keyboard, wheel and pointer of one window, from Windows straight to the session. Nothing here uses GPUI: it runs
//! inside the message handling.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use engine::{MouseButton, Session};
use tokio::sync::mpsc::UnboundedSender;
use win::keyboard::{Key, Verdict};

use crate::{
    native::{Cursor, Handler},
    placement::Placement,
    shortcuts::{Action, Shortcuts},
};

/// What a combination asks of the windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    Fullscreen,
    Stats,
    /// To the next session, or the one before.
    Switch(bool),
    /// Full screen, unless it is already.
    Maximized,
}

pub struct Input {
    session: Rc<Session>,
    /// Shared by the windows of the session.
    cursor: Rc<RefCell<Cursor>>,
    toggles: UnboundedSender<Toggle>,
    shortcuts: RefCell<Shortcuts>,
    placement: Cell<Placement>,
    /// The session is connected. Otherwise keys and mouse are for the window itself.
    live: Cell<bool>,
    /// The mouse is on the picture, not on the connection bar or beside.
    over: Cell<bool>,
    held: RefCell<Vec<MouseButton>>,
}

impl Input {
    pub fn new(session: Rc<Session>, cursor: Rc<RefCell<Cursor>>, toggles: UnboundedSender<Toggle>) -> Self {
        Self {
            session,
            cursor,
            toggles,
            shortcuts: RefCell::default(),
            placement: Cell::default(),
            live: Cell::new(true),
            over: Cell::new(false),
            held: RefCell::default(),
        }
    }

    /// Where the picture is, at each drawing.
    pub fn update(&self, placement: Placement, live: bool) {
        self.placement.set(placement);
        self.live.set(live);
    }

    pub fn set_can_switch(&self, can_switch: bool) {
        self.shortcuts.borrow_mut().can_switch = can_switch;
    }

    pub fn key(&self, key: Key) -> Verdict {
        // Followed in any case, for a combination started while the connection was lost.
        let action = self.shortcuts.borrow_mut().key(key);
        // Also while the connection is lost: a good time to go to another one.
        if let Action::Switch(next) = action {
            _ = self.toggles.send(Toggle::Switch(next));
            return Verdict::Consumed;
        }
        if !self.live.get() {
            return Verdict::PassThrough;
        }
        match action {
            Action::Send => self.session.key(key.scancode, key.extended, key.extended1, key.pressed),
            Action::Ignore => {}
            // Fails once the session is over.
            Action::ToggleFullscreen => _ = self.toggles.send(Toggle::Fullscreen),
            Action::Switch(_) => {}
            Action::ToggleStats => _ = self.toggles.send(Toggle::Stats),
            Action::CtrlAltDel => self.session.ctrl_alt_del(),
        }
        Verdict::Consumed
    }

    /// The window got the keyboard, or the connection came back.
    pub fn activated(&self) {
        self.shortcuts.borrow_mut().resume(win::keyboard::is_held);
        let (scroll, num, caps) = win::keyboard::lock_keys();
        self.session.lock_keys(scroll, num, caps);
    }

    pub fn deactivated(&self) {
        self.shortcuts.borrow_mut().reset();
        self.held.borrow_mut().clear();
        self.session.release_all();
    }

    /// `free`: nothing of ours is above the picture there. Returns whether the cursor may have to change.
    pub fn mouse_move(&self, x: f32, y: f32, free: bool) -> bool {
        let placement = self.placement.get();
        let over = self.live.get() && free && placement.contains(x, y);
        // A drag goes on outside of the picture, and of the window.
        if self.live.get() && (over || !self.held.borrow().is_empty()) {
            let (x, y) = placement.to_remote(x, y);
            self.session.mouse_move(x, y);
        }
        self.over.replace(over) != over
    }

    pub fn mouse_down(&self, button: MouseButton, x: f32, y: f32, free: bool) {
        let placement = self.placement.get();
        if !self.live.get() || !free || !placement.contains(x, y) {
            return;
        }
        let mut held = self.held.borrow_mut();
        if !held.contains(&button) {
            held.push(button);
        }
        let (x, y) = placement.to_remote(x, y);
        self.session.mouse_button(button, true, x, y);
    }

    pub fn mouse_up(&self, button: MouseButton, x: f32, y: f32) {
        let mut held = self.held.borrow_mut();
        // A press on the connection bar belongs to it, and so does the release.
        let Some(index) = held.iter().position(|held| *held == button) else {
            return;
        };
        held.swap_remove(index);
        let (x, y) = self.placement.get().to_remote(x, y);
        self.session.mouse_button(button, false, x, y);
    }

    pub fn is_dragging(&self) -> bool {
        !self.held.borrow().is_empty()
    }
}

impl Handler for Input {
    fn wheel(&self, units: i16, horizontal: bool, x: i32, y: i32) {
        if self.live.get() && self.over.get() {
            let (x, y) = self.placement.get().to_remote(x as f32, y as f32);
            self.session.wheel(units, horizontal, x, y);
        }
    }

    fn cursor(&self, show: &dyn Fn(&Cursor)) {
        if self.live.get() && self.over.get() {
            show(&self.cursor.borrow());
        }
    }

    fn maximized(&self) {
        _ = self.toggles.send(Toggle::Maximized);
    }
}
