//! What the X server tells: keys, focus, the window in front. A thread waits for it, and [`run`] hands it on in the
//! thread of the windows.

use std::{cell::RefCell, rc::Rc, sync::OnceLock};

use tokio::sync::mpsc::{self, UnboundedSender};
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xkb::{self, ConnectionExt as _},
        xproto::{ChangeWindowAttributesAux, ConnectionExt as _, EventMask, NotifyMode, Window},
    },
};

use super::{
    overlay,
    x11::{ByWindow, Display},
};

/// About one window, or about the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Happened {
    Key {
        /// Of the X server.
        code: u8,
        pressed: bool,
    },
    Focus(bool),
    /// Another program took the keyboard for a moment, like the desktop during Alt+Tab. It gets the releases.
    Grabbed,
    /// Maximized, minimized, full screen...
    State,
    /// To another place, or to another size.
    Moved,
}

type Handler = Rc<dyn Fn(Happened)>;
type Changed = Rc<dyn Fn()>;
type Moved = Rc<dyn Fn(isize)>;

thread_local! {
    static HANDLERS: RefCell<ByWindow<Vec<Handler>>> = RefCell::default();
    pub(crate) static FRONT: RefCell<Option<Changed>> = RefCell::default();
    pub(crate) static MOVED: RefCell<Option<Moved>> = RefCell::default();
}

/// `None`: another window is in front.
type Message = (Option<Window>, Happened);

/// A connection of its own: a window can have listeners in several, and the keys of a grab go to the one that made it.
pub(crate) fn display() -> Option<&'static Display> {
    static DISPLAY: OnceLock<Option<Display>> = OnceLock::new();
    DISPLAY
        .get_or_init(|| {
            let display = Display::open()?;
            let xkb = display.connection.xkb_use_extension(1, 0).ok();
            _ = xkb.and_then(|cookie| cookie.reply().ok());
            // A held key: presses only, without a release between two.
            let flag = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
            let keyboard = u16::from(xkb::ID::USE_CORE_KBD);
            let none = xkb::BoolCtrl::default();
            let repeat = display
                .connection
                .xkb_per_client_flags(keyboard, flag, flag, none, none, none);
            _ = repeat.ok().and_then(|cookie| cookie.reply().ok());
            let root = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
            display.send(display.connection.change_window_attributes(display.root, &root));
            Some(display)
        })
        .as_ref()
}

/// `handler` runs in [`run`], until [`ignore`].
pub(crate) fn listen(window: Window, handler: impl Fn(Happened) + 'static) {
    HANDLERS.with_borrow_mut(|handlers| handlers.entry(window).or_default().push(Rc::new(handler)));
    select(window);
}

/// The X server tells about this window.
pub(crate) fn select(window: Window) {
    if let Some(display) = display() {
        let mask = EventMask::KEY_PRESS
            | EventMask::KEY_RELEASE
            | EventMask::FOCUS_CHANGE
            | EventMask::PROPERTY_CHANGE
            | EventMask::STRUCTURE_NOTIFY;
        let mask = ChangeWindowAttributesAux::new().event_mask(mask);
        display.send(display.connection.change_window_attributes(window, &mask));
    }
}

pub(crate) fn ignore(window: Window) {
    _ = HANDLERS.try_with(|handlers| handlers.borrow_mut().remove(&window));
}

/// Hands the events on for as long as the program runs. In the thread of the windows, outside of any GPUI update.
pub async fn run() {
    let Some(display) = display() else { return };
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let thread = std::thread::Builder::new().name("x11".into());
    if let Err(error) = thread.spawn(move || wait(display, &sender)) {
        return log::error!("no thread for the X server: {error}");
    }
    while let Some((window, happened)) = receiver.recv().await {
        // Cloned: a handler may add or remove one.
        let Some(window) = window else {
            if let Some(changed) = FRONT.with_borrow(Clone::clone) {
                changed();
            }
            continue;
        };
        if happened == Happened::Moved {
            if let Some(moved) = MOVED.with_borrow(Clone::clone) {
                moved(window as isize);
            }
            continue;
        }
        let handlers = HANDLERS.with_borrow(|handlers| handlers.get(&window).cloned());
        for handler in handlers.unwrap_or_default() {
            handler(happened);
        }
    }
}

fn wait(display: &Display, sender: &UnboundedSender<Message>) {
    loop {
        let event = match display.connection.wait_for_event() {
            Ok(event) => event,
            Err(error) => return log::error!("the X server is gone: {error}"),
        };
        let Some(message) = message(display, &event) else {
            continue;
        };
        if let (Some(window), Happened::Moved) = message {
            overlay::go_along(window);
        }
        if sender.send(message).is_err() {
            return;
        }
    }
}

fn message(display: &Display, event: &Event) -> Option<Message> {
    // A grab, ours or the one of the window manager, takes the focus only in appearance.
    let is_real = |mode: NotifyMode| mode == NotifyMode::NORMAL || mode == NotifyMode::WHILE_GRABBED;
    let atoms = &display.atoms;
    Some(match event {
        Event::KeyPress(key) | Event::KeyRelease(key) => {
            let pressed = matches!(event, Event::KeyPress(_));
            (
                Some(key.event),
                Happened::Key {
                    code: key.detail,
                    pressed,
                },
            )
        }
        Event::FocusIn(focus) if is_real(focus.mode) => (Some(focus.event), Happened::Focus(true)),
        Event::FocusOut(focus) if is_real(focus.mode) => (Some(focus.event), Happened::Focus(false)),
        Event::FocusOut(focus) if focus.mode == NotifyMode::GRAB => (Some(focus.event), Happened::Grabbed),
        Event::PropertyNotify(property) if property.atom == atoms._NET_ACTIVE_WINDOW => (None, Happened::State),
        Event::PropertyNotify(property) if property.atom == atoms._NET_WM_STATE => {
            (Some(property.window), Happened::State)
        }
        Event::ConfigureNotify(place) => (Some(place.window), Happened::Moved),
        _ => return None,
    })
}
