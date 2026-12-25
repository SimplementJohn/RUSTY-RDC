//! What GPUI does not offer for a window, asked of the window manager.

use std::{cell::RefCell, collections::HashSet, sync::OnceLock};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT,
    connection::Connection as _,
    protocol::{
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::{
            AtomEnum, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, PropMode, StackMode, Window, WindowClass,
        },
    },
    wrapper::ConnectionExt as _,
};

use super::{
    events, monitors,
    x11::{ByWindow, Display, on},
};

/// Of the windows and of the entry in the menu of the desktop, which brings the icon.
pub const CLASS: &str = "rusty-rdc";

/// Side of the picture, then its ARGB pixels: what `_NET_WM_ICON` holds.
static ICON: OnceLock<Vec<u32>> = OnceLock::new();

thread_local! {
    /// The user does not resize these.
    static FIXED: RefCell<HashSet<Window>> = RefCell::default();
    /// Over a window that waits for its dialog.
    static SHIELDS: RefCell<ByWindow<Window>> = RefCell::default();
    /// Where a full screen window comes from: left, top, width and height.
    static BEFORE: RefCell<ByWindow<(i32, i32, u32, u32)>> = RefCell::default();
}

/// The number of the X window behind a GPUI window, 0 when there is none (tests).
pub fn hwnd(window: &impl HasWindowHandle) -> isize {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as isize,
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as isize,
        _ => 0,
    }
}

/// The square picture that [`set_app_icon`] gives to windows, as RGBA bytes.
pub fn use_icon(side: u32, pixels: &[u8]) {
    let (pixels, _) = pixels.as_chunks::<4>();
    let pixels = pixels
        .iter()
        .map(|&[red, green, blue, alpha]| u32::from_be_bytes([alpha, red, green, blue]));
    _ = ICON.set([side, side].into_iter().chain(pixels).collect());
}

/// The desktop finds the icon by the name when the program is installed, else it takes the picture.
pub fn set_app_icon(hwnd: isize) {
    let Some((display, window)) = on(hwnd) else { return };
    let class = format!("{CLASS}\0{CLASS}\0");
    display.send(display.connection.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        class.as_bytes(),
    ));
    if let Some(icon) = ICON.get() {
        display.set_property(window, display.atoms._NET_WM_ICON, AtomEnum::CARDINAL, icon);
    }
}

/// The user can no longer resize or maximize the window.
pub fn show_disabled_maximize(hwnd: isize) {
    let Some((display, window)) = on(hwnd) else { return };
    FIXED.with_borrow_mut(|fixed| fixed.insert(window));
    if let Some((_, _, width, height)) = display.bounds(window) {
        fix(display, window, width, height);
    }
}

fn fix(display: &Display, window: Window, width: u32, height: u32) {
    change_hints(display, window, |hints| {
        const SMALLEST_AND_LARGEST: u32 = 1 << 4 | 1 << 5;
        hints[0] |= SMALLEST_AND_LARGEST;
        hints[5..9].copy_from_slice(&[width, height, width, height]);
    });
}

/// Otherwise the window manager chooses the place of a new window.
fn keep_place(display: &Display, window: Window, left: i32, top: i32) {
    change_hints(display, window, |hints| {
        const PLACE: u32 = 1 | 1 << 2;
        hints[0] |= PLACE;
        (hints[1], hints[2]) = (left as u32, top as u32);
    });
}

/// `WM_NORMAL_HINTS`: what they have, then place, size, smallest and largest size... GPUI sets some too.
fn change_hints(display: &Display, window: Window, change: impl FnOnce(&mut Vec<u32>)) {
    let name = AtomEnum::WM_NORMAL_HINTS.into();
    let mut hints = display.property(window, name, AtomEnum::WM_SIZE_HINTS);
    hints.resize(18, 0);
    change(&mut hints);
    display.set_property(window, name, AtomEnum::WM_SIZE_HINTS, &hints);
}

/// Over a monitor: the window manager takes the one where the window is.
pub fn enter_fullscreen(hwnd: isize, bounds: (i32, i32, u32, u32)) {
    let Some((display, window)) = on(hwnd) else { return };
    if !display.has_state(window, display.atoms._NET_WM_STATE_FULLSCREEN)
        && let Some(before) = display.bounds(window)
    {
        BEFORE.with_borrow_mut(|all| all.insert(window, before));
    }
    let fullscreen = [display.atoms._NET_WM_STATE_FULLSCREEN, 0];
    let elsewhere = monitors::of_window(hwnd).is_none_or(|monitor| (monitor.left, monitor.top) != (bounds.0, bounds.1));
    if elsewhere {
        // Not from one screen to another while it fills the first.
        display.set_states(window, fullscreen, false);
        move_to(display, window, bounds);
    }
    display.set_states(window, fullscreen, true);
    if super::process::is_game_mode() {
        // Nobody else does it there.
        move_to(display, window, bounds);
    }
}

/// Back to the window it was. One that was maximized gets its normal size: maximizing it is what made it full screen.
pub fn leave_fullscreen(hwnd: isize) {
    let Some((display, window)) = on(hwnd) else { return };
    let atoms = &display.atoms;
    display.set_states(window, [atoms._NET_WM_STATE_FULLSCREEN, 0], false);
    let maximized = [atoms._NET_WM_STATE_MAXIMIZED_HORZ, atoms._NET_WM_STATE_MAXIMIZED_VERT];
    display.set_states(window, maximized, false);
    if let Some(before) = BEFORE.with_borrow_mut(|all| all.remove(&window)) {
        move_to(display, window, inside(display, hwnd, before));
    }
}

/// Where the frame goes, for this place of the content: a session that started in full screen has the size of the
/// monitor, and no room for a title bar.
fn inside(display: &Display, hwnd: isize, place: (i32, i32, u32, u32)) -> (i32, i32, u32, u32) {
    // Not known when the window never had one. Then a guess leaves room for it.
    const USUAL: [i32; 4] = [0, 0, 40, 0];
    let frame = on(hwnd).map(|(_, window)| display.frame(window));
    let [left, right, top, bottom] = frame.filter(|frame| *frame != [0; 4]).unwrap_or(USUAL);
    let (mut x, mut y, mut width, mut height) = (place.0 - left, place.1 - top, place.2, place.3);
    let Some(monitor) = monitors::of_window(hwnd) else {
        return (x, y, width, height);
    };
    // Without the panels of the desktop, which are at the edge of all the monitors together.
    let area = display.property(display.root, display.atoms._NET_WORKAREA, AtomEnum::CARDINAL);
    let area = area
        .first_chunk()
        .copied()
        .unwrap_or([0, 0, u32::MAX / 4, u32::MAX / 4]);
    let axis = |start: &mut i32, length: &mut u32, frame: i32, monitor: (i32, u32), area: (u32, u32)| {
        let first = monitor.0.max(area.0 as i32);
        let last = (monitor.0 + monitor.1 as i32).min((area.0 + area.1) as i32);
        *length = (*length).min((last - first - frame).max(1) as u32);
        *start = (*start).min(last - frame - *length as i32).max(first);
    };
    let across = (monitor.left, monitor.width);
    axis(&mut x, &mut width, left + right, across, (area[0], area[2]));
    let down = (monitor.top, monitor.height);
    axis(&mut y, &mut height, top + bottom, down, (area[1], area[3]));
    (x, y, width, height)
}

/// Leaves full screen with the title bar under the mouse.
pub fn pull_out(hwnd: isize, mouse: (i32, i32)) {
    let Some((display, window)) = on(hwnd) else { return };
    let before = BEFORE.with_borrow(|all| all.get(&window).copied());
    leave_fullscreen(hwnd);
    if let Some((_, _, width, height)) = before {
        let place = (mouse.0 - width as i32 / 2, mouse.1 - 10, width, height);
        move_to(display, window, place);
    }
}

pub(crate) fn move_to(display: &Display, window: Window, (left, top, width, height): (i32, i32, u32, u32)) {
    let place = ConfigureWindowAux::new()
        .x(left)
        .y(top)
        .width(width.max(1))
        .height(height.max(1));
    display.send(display.connection.configure_window(window, &place));
}

/// Resizes the client area, in physical pixels, without moving the window. Does nothing while the window is minimized
/// or maximized.
pub fn set_client_size(hwnd: isize, width: u32, height: u32) {
    let Some((display, window)) = on(hwnd) else { return };
    let atoms = &display.atoms;
    if display.has_state(window, atoms._NET_WM_STATE_HIDDEN)
        || display.has_state(window, atoms._NET_WM_STATE_MAXIMIZED_VERT)
    {
        return;
    }
    if FIXED.with_borrow(|fixed| fixed.contains(&window)) {
        fix(display, window, width, height);
    }
    let size = ConfigureWindowAux::new().width(width.max(1)).height(height.max(1));
    display.send(display.connection.configure_window(window, &size));
}

/// What Windows 11 draws behind the transparent parts of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Mica,
    MicaAlt,
    Acrylic,
}

/// No desktop here has one: the window must not be transparent.
pub fn set_backdrop(_: isize, _: Option<Backdrop>, _: bool) -> bool {
    false
}

/// Puts a window in the middle of its monitor.
pub fn center(hwnd: isize) {
    if let Some((_, _, width, height)) = on(hwnd).and_then(|(display, window)| display.bounds(window)) {
        place(hwnd, (width, height), None);
    }
}

/// Gives a window this size in the middle of a monitor, or less when the monitor is smaller. The monitor is the one
/// with the point `at`, else the one with the mouse.
pub fn place(hwnd: isize, (width, height): (u32, u32), at: Option<(i32, i32)>) {
    let Some((display, window)) = on(hwnd) else { return };
    let monitor = at.or_else(super::overlay::mouse).and_then(monitors::at);
    let Some(monitor) = monitor else { return };
    let (width, height) = (width.min(monitor.width), height.min(monitor.height));
    let left = monitor.left + (monitor.width - width) as i32 / 2;
    let top = monitor.top + (monitor.height - height) as i32 / 2;
    keep_place(display, window, left, top);
    move_to(display, window, (left, top, width, height));
}

/// Puts a window that is on another monitor in the middle of this one, unless it is maximized.
pub fn bring_to(hwnd: isize, at: (i32, i32)) {
    let bounds = on(hwnd).and_then(|(display, window)| display.bounds(window));
    let Some((_, _, width, height)) = bounds else { return };
    if monitors::of_window(hwnd) != monitors::at(at) && !is_maximized(hwnd) {
        place(hwnd, (width, height), Some(at));
    }
}

/// Where a window is, and how much of the screen it fills. For another one that takes its place: see [`replace`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The content, outside of full screen: left, top, width and height.
    place: (i32, i32, u32, u32),
    /// What the window manager draws around it: left, right, top and bottom.
    frame: [i32; 4],
    maximized: bool,
    pub fullscreen: Option<(i32, i32, u32, u32)>,
}

/// `None` for a window that is minimized or gone.
pub fn look(hwnd: isize) -> Option<Look> {
    let (display, window) = on(hwnd)?;
    if display.has_state(window, display.atoms._NET_WM_STATE_HIDDEN) {
        return None;
    }
    let bounds = display.bounds(window)?;
    let full = display.has_state(window, display.atoms._NET_WM_STATE_FULLSCREEN);
    let before = BEFORE.with_borrow(|all| all.get(&window).copied());
    Some(Look {
        place: before.filter(|_| full).unwrap_or(bounds),
        frame: display.frame(window),
        maximized: !full && is_maximized(hwnd),
        fullscreen: full.then_some(bounds),
    })
}

/// Shows a window where another one was, then hides that one: `old`, or 0. `maximizes`: it can be maximized, else it
/// only gets the size.
pub fn replace(hwnd: isize, look: Look, maximizes: bool, old: isize) {
    let Some((display, window)) = on(hwnd) else { return };
    let atoms = &display.atoms;
    if look.fullscreen.is_none() && display.has_state(window, atoms._NET_WM_STATE_FULLSCREEN) {
        leave_fullscreen(hwnd);
    }
    let maximized = [atoms._NET_WM_STATE_MAXIMIZED_HORZ, atoms._NET_WM_STATE_MAXIMIZED_VERT];
    let maximize = look.maximized && maximizes;
    if is_maximized(hwnd) && !maximize {
        display.set_states(window, maximized, false);
    }
    let (left, top, width, height) = look.place;
    let (left, top) = (left - look.frame[0], top - look.frame[2]);
    if let Some(bounds) = look.fullscreen {
        enter_fullscreen(hwnd, bounds);
        BEFORE.with_borrow_mut(|all| all.insert(window, look.place));
    } else if maximize {
        display.set_states(window, maximized, true);
    } else {
        keep_place(display, window, left, top);
        move_to(display, window, (left, top, width, height));
    }
    super::foreground::bring(hwnd);
    if look.fullscreen.is_none() && !maximize {
        // The window manager may have chosen a place of its own when it appeared.
        move_to(display, window, (left, top, width, height));
    }
    if old != 0 && old != hwnd {
        set_visible(old, false);
    }
}

/// Shows a window behind the one in front, a little beside its place so that both can be seen.
pub fn show_beside(hwnd: isize, steps: i32) {
    const STEP: i32 = 30;
    let Some((display, window)) = on(hwnd) else { return };
    if !display.has_state(window, display.atoms._NET_WM_STATE_FULLSCREEN)
        && let Some((left, top, width, height)) = display.bounds(window)
    {
        let (left, top) = (left + steps * STEP, top + steps * STEP);
        keep_place(display, window, left, top);
        move_to(display, window, (left, top, width, height));
    }
    display.send(display.connection.map_window(window));
}

/// The inside of a window on the screens: left, top, width and height. `None` when it is minimized or gone.
pub fn client_bounds(hwnd: isize) -> Option<(i32, i32, u32, u32)> {
    let (display, window) = on(hwnd)?;
    if display.has_state(window, display.atoms._NET_WM_STATE_HIDDEN) {
        return None;
    }
    display.bounds(window)
}

/// Whether the place where text goes blinks. The desktops have no common setting for it.
pub fn caret_blinks() -> bool {
    true
}

/// Shows a window in front, or hides it from the screen and the taskbar.
pub fn set_visible(hwnd: isize, visible: bool) {
    let Some((display, window)) = on(hwnd) else { return };
    if visible {
        display.send(display.connection.map_window(window));
    } else {
        display.send(display.connection.unmap_window(window));
    }
}

/// Enables or disables a window, for modal dialogs. There is no such thing here: an invisible window above it takes the
/// mouse.
pub fn set_enabled(hwnd: isize, enabled: bool) {
    let Some(window) = super::x11::window(hwnd) else { return };
    // The clicks go to the connection of the events, which drops them.
    let Some(display) = events::display() else { return };
    let old = SHIELDS.with_borrow_mut(|shields| shields.remove(&window));
    if let Some(shield) = old {
        display.send(display.connection.destroy_window(shield));
    }
    if enabled {
        return;
    }
    let Ok(shield) = display.connection.generate_id() else {
        return;
    };
    display.send(display.connection.create_window(
        COPY_DEPTH_FROM_PARENT,
        shield,
        window,
        0,
        0,
        u16::MAX / 2,
        u16::MAX / 2,
        0,
        WindowClass::INPUT_ONLY,
        COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    ));
    let mask = XIEventMask::BUTTON_PRESS | XIEventMask::BUTTON_RELEASE | XIEventMask::MOTION;
    let every_mouse = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![mask],
    };
    display.send(display.connection.xinput_xi_select_events(shield, &[every_mouse]));
    display.send(display.connection.map_window(shield));
    let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    display.send(display.connection.configure_window(shield, &above));
    SHIELDS.with_borrow_mut(|shields| shields.insert(window, shield));
}

/// GTK and KDE each have their own setting. This one is common to those who want none.
pub fn has_animations() -> bool {
    std::env::var("GTK_ENABLE_ANIMATIONS").as_deref() != Ok("0")
}

/// Opens an https address in the default browser. Ignores anything else.
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        super::process::open(url.as_ref());
    }
}

/// Makes a window belong to another: above it, and out of the taskbar.
pub fn set_owner(hwnd: isize, owner: isize, dialog: bool) {
    let (Some((display, window)), Some(owner)) = (on(hwnd), super::x11::window(owner)) else {
        return;
    };
    let atoms = &display.atoms;
    display.set_property(window, AtomEnum::WM_TRANSIENT_FOR.into(), AtomEnum::WINDOW, &[owner]);
    if dialog {
        let kind = [atoms._NET_WM_WINDOW_TYPE_DIALOG];
        display.set_property(window, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &kind);
        display.set_states(
            window,
            [atoms._NET_WM_STATE_MODAL, atoms._NET_WM_STATE_SKIP_TASKBAR],
            true,
        );
    } else {
        display.set_states(window, [atoms._NET_WM_STATE_SKIP_TASKBAR, 0], true);
    }
}

/// Gives a window this content size, in the middle of `over`, inside of `area`: left, top, width and height.
pub fn place_over(hwnd: isize, (width, height): (u32, u32), over: Option<isize>) {
    let Some((display, window)) = on(hwnd) else { return };
    let owner = over.and_then(on).filter(|(display, owner)| display.is_mapped(*owner));
    let middle = owner.and_then(|(display, owner)| display.bounds(owner));
    let monitor = match middle {
        Some((left, top, width, height)) => monitors::at((left + width as i32 / 2, top + height as i32 / 2)),
        None => super::overlay::mouse()
            .and_then(monitors::at)
            .or_else(|| monitors::all().first().copied()),
    };
    let Some(monitor) = monitor else { return };
    let area = (monitor.left, monitor.top, monitor.width, monitor.height);
    let over = middle.unwrap_or(area);
    let axis = |over: i32, length: u32, size: u32, start: i32, room: u32| {
        let middle = over + (length as i32 - size as i32) / 2;
        middle.min(start + room as i32 - size as i32).max(start)
    };
    let left = axis(over.0, over.2, width, area.0, area.2);
    let top = axis(over.1, over.3, height, area.1, area.3);
    if FIXED.with_borrow(|fixed| fixed.contains(&window)) {
        fix(display, window, width, height);
    }
    keep_place(display, window, left, top);
    move_to(display, window, (left, top, width, height));
}

pub fn minimize(hwnd: isize) {
    if let Some((display, window)) = on(hwnd) {
        const ICONIC: u32 = 3;
        display.message(window, display.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0]);
    }
}

pub fn is_maximized(hwnd: isize) -> bool {
    on(hwnd).is_some_and(|(display, window)| {
        let atoms = &display.atoms;
        display.has_state(window, atoms._NET_WM_STATE_MAXIMIZED_VERT)
            && display.has_state(window, atoms._NET_WM_STATE_MAXIMIZED_HORZ)
    })
}

/// `changed` runs in the thread of the windows when the window is maximized, minimized, made full screen or back.
pub fn on_state(hwnd: isize, changed: impl Fn() + 'static) {
    if let Some(window) = super::x11::window(hwnd) {
        events::listen(window, move |happened| {
            if happened == events::Happened::State {
                changed();
            }
        });
    }
}
