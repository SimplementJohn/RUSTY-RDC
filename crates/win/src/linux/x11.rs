//! The X server, which XWayland also is. Without one, in the tests for example, every request does nothing.

use std::{collections::HashMap, sync::OnceLock};

use x11rb::{
    connection::{Connection as _, RequestConnection as _},
    cookie::VoidCookie,
    errors::ConnectionError,
    protocol::xproto::{
        Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode, Window,
    },
    resource_manager,
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

x11rb::atom_manager! {
    pub(crate) Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_FRAME_EXTENTS,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_MODAL,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_ICON,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WORKAREA,
        _XKB_RULES_NAMES,
        _XWAYLAND_MAY_GRAB_KEYBOARD,
        WM_CHANGE_STATE,
        WM_STATE,
    }
}

pub(crate) struct Display {
    pub connection: RustConnection,
    pub root: Window,
    pub atoms: Atoms,
    /// As GPUI computes it: one for every monitor.
    pub scale: f32,
}

/// For requests. The events come on a connection of their own: see [`super::events`].
pub(crate) fn display() -> Option<&'static Display> {
    static DISPLAY: OnceLock<Option<Display>> = OnceLock::new();
    DISPLAY.get_or_init(Display::open).as_ref()
}

impl Display {
    pub fn open() -> Option<Self> {
        std::env::var_os("DISPLAY")?;
        let opened = || -> Result<Self, Box<dyn std::error::Error>> {
            let (connection, screen) = x11rb::connect(None)?;
            let root = connection.setup().roots[screen].root;
            let atoms = Atoms::new(&connection)?.reply()?;
            let scale = scale(&connection);
            Ok(Self {
                connection,
                root,
                atoms,
                scale,
            })
        };
        opened()
            .inspect_err(|error| log::warn!("the X server cannot be reached: {error}"))
            .ok()
    }

    /// Sends a request whose failure does not matter: the window may be gone.
    pub fn send(&self, request: Result<VoidCookie<'_, RustConnection>, ConnectionError>) {
        if let Ok(cookie) = request {
            cookie.ignore_error();
        }
        _ = self.connection.flush();
    }

    pub fn property(&self, window: Window, name: Atom, kind: impl Into<Atom>) -> Vec<u32> {
        let reply = self.connection.get_property(false, window, name, kind, 0, 1024);
        let reply = reply.ok().and_then(|cookie| cookie.reply().ok());
        reply
            .and_then(|reply| Some(reply.value32()?.collect()))
            .unwrap_or_default()
    }

    pub fn text(&self, window: Window, name: Atom) -> Vec<u8> {
        let reply = self
            .connection
            .get_property(false, window, name, AtomEnum::ANY, 0, 1024);
        let reply = reply.ok().and_then(|cookie| cookie.reply().ok());
        reply.map(|reply| reply.value).unwrap_or_default()
    }

    pub fn set_property(&self, window: Window, name: Atom, kind: impl Into<Atom>, values: &[u32]) {
        self.send(
            self.connection
                .change_property32(PropMode::REPLACE, window, name, kind, values),
        );
    }

    /// Asks the window manager.
    pub fn message(&self, window: Window, kind: Atom, data: [u32; 5]) {
        let event = ClientMessageEvent::new(32, window, kind, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.send(self.connection.send_event(false, self.root, mask, event));
    }

    pub fn is_mapped(&self, window: Window) -> bool {
        let reply = self.connection.get_window_attributes(window).ok();
        let reply = reply.and_then(|cookie| cookie.reply().ok());
        reply.is_some_and(|reply| reply.map_state != x11rb::protocol::xproto::MapState::UNMAPPED)
    }

    /// Only the window manager changes the state of a window that is on the screen; before that, the property is ours.
    pub fn set_states(&self, window: Window, states: [Atom; 2], on: bool) {
        if self.is_mapped(window) {
            // From a normal application.
            return self.message(
                window,
                self.atoms._NET_WM_STATE,
                [on.into(), states[0], states[1], 1, 0],
            );
        }
        let mut now = self.property(window, self.atoms._NET_WM_STATE, AtomEnum::ATOM);
        now.retain(|state| !states.contains(state));
        if on {
            now.extend(states.into_iter().filter(|state| *state != 0));
        }
        self.set_property(window, self.atoms._NET_WM_STATE, AtomEnum::ATOM, &now);
    }

    pub fn has_state(&self, window: Window, state: Atom) -> bool {
        self.property(window, self.atoms._NET_WM_STATE, AtomEnum::ATOM)
            .contains(&state)
    }

    /// Of the content, on the screens: left, top, width and height.
    pub fn bounds(&self, window: Window) -> Option<(i32, i32, u32, u32)> {
        let size = self.connection.get_geometry(window).ok()?.reply().ok()?;
        let place = self.connection.translate_coordinates(window, self.root, 0, 0);
        let place = place.ok()?.reply().ok()?;
        Some((
            place.dst_x.into(),
            place.dst_y.into(),
            size.width.into(),
            size.height.into(),
        ))
    }

    /// What the window manager draws around it: left, right, top and bottom.
    pub fn frame(&self, window: Window) -> [i32; 4] {
        let frame = self.property(window, self.atoms._NET_FRAME_EXTENTS, AtomEnum::CARDINAL);
        <[u32; 4]>::try_from(frame).map_or([0; 4], |frame| frame.map(|side| side as i32))
    }

    pub fn set_cursor(&self, window: Window, cursor: u32) {
        let cursor = ChangeWindowAttributesAux::new().cursor(cursor);
        self.send(self.connection.change_window_attributes(window, &cursor));
    }

    pub fn has_extension(&self, name: &'static str) -> bool {
        matches!(self.connection.extension_information(name), Ok(Some(_)))
    }
}

/// `Xft.dpi`, or what `/etc/environment` or a launcher gives to GPUI.
fn scale(connection: &RustConnection) -> f32 {
    let given = std::env::var("GPUI_X11_SCALE_FACTOR").ok();
    if let Some(scale) = given.and_then(|scale| scale.parse::<f32>().ok()) {
        return scale;
    }
    let database = resource_manager::new_from_default(connection).ok();
    let dpi = database.and_then(|database| database.get_value::<f32>("Xft.dpi", "Xft.dpi").ok().flatten());
    dpi.map_or(1., |dpi| dpi / 96.)
}

/// The number of a window of ours, `None` for the 0 that stands for no window.
pub(crate) fn window(hwnd: isize) -> Option<Window> {
    Window::try_from(hwnd).ok().filter(|window| *window != 0)
}

/// Both, or nothing to do.
pub(crate) fn on(hwnd: isize) -> Option<(&'static Display, Window)> {
    Some((display()?, window(hwnd)?))
}

/// The layout, by the names of the X server: `fr`, `us`...
pub(crate) fn keyboard_names() -> Option<(String, String)> {
    let display = display()?;
    let names = display.text(display.root, display.atoms._XKB_RULES_NAMES);
    let mut names = names
        .split(|byte| *byte == 0)
        .map(|name| String::from_utf8_lossy(name).into_owned());
    let first = |list: String| list.split(',').next().unwrap_or_default().to_owned();
    let (layout, variant) = (names.nth(2)?, names.next().unwrap_or_default());
    Some((first(layout), first(variant)))
}

pub(crate) type ByWindow<T> = HashMap<Window, T>;
