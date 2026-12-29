//! Native window tweaks GPUI has no option for. Call them on the window's thread.

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Dwm::{
            DWM_SYSTEMBACKDROP_TYPE, DWMSBT_AUTO, DWMSBT_MAINWINDOW, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
            DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea,
            DwmSetWindowAttribute,
        },
        Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::{
            Controls::MARGINS,
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Input::KeyboardAndMouse::{EnableWindow, GetKeyState, ReleaseCapture, VK_LBUTTON},
            WindowsAndMessaging::{
                CallWindowProcW, DefWindowProcW, GWL_EXSTYLE, GWL_STYLE, GWLP_HWNDPARENT, GWLP_WNDPROC,
                GetCaretBlinkTime, GetClientRect, GetPropW, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
                HTCAPTION, HWND_BOTTOM, ICON_BIG, ICON_SMALL, IsIconic, IsZoomed, PostMessageW, RemovePropW, SC_MOVE,
                SM_CXICON, SM_CXSMICON, SM_CYCAPTION, SPI_GETCLIENTAREAANIMATION, SW_HIDE, SW_MINIMIZE, SW_RESTORE,
                SW_SHOW, SW_SHOWMAXIMIZED, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
                SendMessageW, SetForegroundWindow, SetPropW, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos,
                ShowWindow, SystemParametersInfoW, WINDOWPLACEMENT, WM_DPICHANGED, WM_NCCALCSIZE, WM_NCDESTROY,
                WM_SETICON, WM_SYSCOMMAND, WNDPROC, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME,
                WS_EX_STATICEDGE, WS_EX_WINDOWEDGE, WS_MAXIMIZE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_THICKFRAME,
                WS_VISIBLE,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR, w},
};

use crate::icons::{self, Icon};

/// The HWND behind a GPUI window, 0 when there is none (tests).
pub fn hwnd(window: &impl HasWindowHandle) -> isize {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

/// Sets the title bar and taskbar icon to the logo, when the program carries it.
pub fn set_app_icon(hwnd: isize) {
    let hwnd = handle(hwnd);
    // SAFETY: plain queries and messages; the icons are never destroyed, so the window can keep them.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            return;
        }
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            if let Some(icon) = app_icon(GetSystemMetricsForDpi(metric, dpi) as u32) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon)));
            }
        }
    }
}

/// Icons shared by every window, one per size, kept until the process ends.
fn app_icon(size: u32) -> Option<isize> {
    static ICONS: Mutex<Option<HashMap<u32, isize>>> = Mutex::new(None);
    let mut icons = ICONS.lock().unwrap_or_else(PoisonError::into_inner);
    let icons = icons.get_or_insert_default();
    if let Some(&icon) = icons.get(&size) {
        return Some(icon);
    }
    let icon = icons::load_handle(Icon::App, size)?.leak().0 as isize;
    icons.insert(size, icon);
    Some(icon)
}

/// Greys the maximize button out but keeps it, as mstsc does. The user can no longer resize the window.
pub fn show_disabled_maximize(hwnd: isize) {
    let client = client_size(handle(hwnd));
    // Windows draws both buttons as soon as the window has one of them, and greys the missing one. It greys "Maximize"
    // and "Size" in the window menu too.
    change_style(handle(hwnd), WS_MAXIMIZEBOX.0 | WS_THICKFRAME.0, WS_MINIMIZEBOX.0);
    refresh_frame(handle(hwnd));
    // The new frame is thinner.
    if let Some((width, height)) = client {
        set_client_size(hwnd, width, height);
    }
}

fn change_style(hwnd: HWND, remove: u32, add: u32) {
    // SAFETY: both calls fail harmlessly on an invalid window.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(remove as isize) | add as isize);
    }
}

/// Makes a style change visible.
fn refresh_frame(hwnd: HWND) {
    let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { SetWindowPos(hwnd, None, 0, 0, 0, 0, flags) };
}

fn client_size(hwnd: HWND) -> Option<(u32, u32)> {
    let mut client = RECT::default();
    // SAFETY: the output is valid.
    unsafe { GetClientRect(hwnd, &mut client) }.ok()?;
    Some((client.right as u32, client.bottom as u32))
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: the output is valid.
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some(rect)
}

fn move_to(hwnd: HWND, rect: RECT) {
    let flags = SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            flags,
        )
    };
}

/// What a full screen window goes back to.
#[derive(Clone, Copy)]
struct Fullscreen {
    bounds: RECT,
    style: isize,
    extended_style: isize,
    placement: WINDOWPLACEMENT,
    /// Unlike the placement, exact for a window snapped to a side of the screen.
    rect: RECT,
    /// GPUI marks its windows with this property, which keeps them below the taskbar.
    non_rude: HANDLE,
}

impl Fullscreen {
    fn was_maximized(&self) -> bool {
        self.placement.showCmd == SW_SHOWMAXIMIZED.0 as u32
    }
}

/// A window whose procedure is replaced by [`procedure`], from its first full screen until its end.
///
/// Not SetWindowSubclass: Windows only finds it for programs whose manifest asks for the version 6 common controls,
/// and tests have no manifest.
#[derive(Clone, Copy)]
struct Subclassed {
    original: isize,
    fullscreen: Option<Fullscreen>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<isize, Subclassed>> = RefCell::default();
}

const NON_RUDE: PCWSTR = w!("NonRudeHWND");

/// Borderless over `(left, top, width, height)` in physical pixels, above the taskbar.
pub fn enter_fullscreen(hwnd: isize, bounds: (i32, i32, u32, u32)) {
    let (left, top, width, height) = bounds;
    let bounds = RECT {
        left,
        top,
        right: left + width as i32,
        bottom: top + height as i32,
    };
    let Some(state) = fullscreen_state(hwnd)
        .map(|state| Fullscreen { bounds, ..state })
        .or_else(|| current_state(handle(hwnd), bounds))
    else {
        return;
    };
    if !set_fullscreen_state(hwnd, Some(state)) {
        return;
    }
    let hwnd = handle(hwnd);
    // Not maximized any more, or Windows would keep the window inside the work area.
    change_style(
        hwnd,
        WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0 | WS_MAXIMIZE.0,
        0,
    );
    let edges = WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE;
    // SAFETY: the window exists, it gave its state. The property may be missing.
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, state.extended_style & !(edges.0 as isize));
        _ = RemovePropW(hwnd, NON_RUDE);
    }
    move_to(hwnd, bounds);
}

/// Borderless where it is, and owned by another window, with which it shares the button of the taskbar: see
/// [`crate::group`].
pub(crate) fn become_part(hwnd: isize, owner: isize) {
    let Some(rect) = window_rect(handle(hwnd)) else { return };
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    enter_fullscreen(hwnd, (rect.left, rect.top, width as u32, height as u32));
    // SAFETY: both windows belong to this thread. It fails harmlessly on an invalid one.
    unsafe {
        SetWindowLongPtrW(handle(hwnd), GWLP_HWNDPARENT, owner);
        let style = GetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE);
        SetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE, style & !(WS_EX_APPWINDOW.0 as isize));
    }
}

pub(crate) fn stop_being_part(hwnd: isize) {
    // SAFETY: fails harmlessly on an invalid window.
    unsafe { SetWindowLongPtrW(handle(hwnd), GWLP_HWNDPARENT, 0) };
    leave_fullscreen(hwnd);
}

/// Where the host is about to put it: a change of scale on the way must not move it elsewhere.
pub(crate) fn set_part_bounds(hwnd: isize, (left, top, width, height): (i32, i32, i32, i32)) {
    if let Some(state) = fullscreen_state(hwnd) {
        let bounds = RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        set_fullscreen_state(hwnd, Some(Fullscreen { bounds, ..state }));
    }
}

/// Restores what [`enter_fullscreen`] replaced. A window that was maximized gets its normal size: maximizing it is what
/// made it full screen.
pub fn leave_fullscreen(hwnd: isize) {
    let Some(state) = restore_frame(hwnd) else { return };
    let hwnd = handle(hwnd);
    if state.was_maximized() {
        refresh_frame(hwnd);
        let normal = WINDOWPLACEMENT {
            showCmd: SW_SHOWNORMAL.0 as u32,
            ..state.placement
        };
        // SAFETY: the structure is complete, Windows filled it.
        _ = unsafe { SetWindowPlacement(hwnd, &normal) };
    } else {
        move_to(hwnd, state.rect);
        // Changing to a monitor of another scale makes the window resize itself during the first move.
        move_to(hwnd, state.rect);
    }
}

/// Leaves full screen as a maximized window does when its title bar is dragged down: a window under the mouse, which
/// Windows goes on moving until the button is released. Call it outside of any message handling.
pub fn pull_out(hwnd: isize, mouse: (i32, i32)) {
    let Some(state) = restore_frame(hwnd) else { return };
    let point = POINT { x: mouse.0, y: mouse.1 };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is set. On failure the work area stays empty, and the window as large as it was.
    let caption = unsafe {
        _ = GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &mut info);
        GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(handle(hwnd)).max(96))
    };
    let normal = if state.was_maximized() {
        state.placement.rcNormalPosition
    } else {
        state.rect
    };
    let rect = under_mouse(normal, state.bounds, info.rcWork, mouse, caption);
    let hwnd = handle(hwnd);
    move_to(hwnd, rect);
    // As in `leave_fullscreen`.
    move_to(hwnd, rect);
    // SAFETY: plain calls. The message is posted: Windows moves the window in a message loop of its own.
    unsafe {
        if GetKeyState(VK_LBUTTON.0.into()) < 0 {
            _ = ReleaseCapture();
            let command = WPARAM((SC_MOVE | HTCAPTION) as usize);
            let place = LPARAM(((mouse.1 as u16 as isize) << 16) | mouse.0 as u16 as isize);
            _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, command, place);
        }
    }
}

/// The size of `normal`, but smaller than the work area, with the mouse on the title bar as far along it as it was
/// along `bounds`.
fn under_mouse(normal: RECT, bounds: RECT, work: RECT, mouse: (i32, i32), caption: i32) -> RECT {
    let side = |length: i32, room: i32| if room > 0 { length.min(room * 9 / 10) } else { length };
    let width = side(normal.right - normal.left, work.right - work.left);
    let height = side(normal.bottom - normal.top, work.bottom - work.top);
    let along = (mouse.0 - bounds.left) as f32 / (bounds.right - bounds.left).max(1) as f32;
    let left = mouse.0 - (width as f32 * along.clamp(0.1, 0.8)) as i32;
    let top = mouse.1 - caption / 2;
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

/// The first half of leaving full screen.
fn restore_frame(hwnd: isize) -> Option<Fullscreen> {
    let state = fullscreen_state(hwnd)?;
    set_fullscreen_state(hwnd, None);
    let hwnd = handle(hwnd);
    // SAFETY: plain window calls, harmless when they fail.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if !state.non_rude.is_invalid() {
            _ = SetPropW(hwnd, NON_RUDE, Some(state.non_rude));
        }
        // Full screen may have begun before the window was first shown.
        let now = GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_VISIBLE.0 as isize;
        let before = state.style & !((WS_MAXIMIZE | WS_VISIBLE).0 as isize);
        SetWindowLongPtrW(hwnd, GWL_STYLE, before | now);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, state.extended_style);
    }
    Some(state)
}

fn current_state(hwnd: HWND, bounds: RECT) -> Option<Fullscreen> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: plain window calls, checked or harmless when they fail.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            _ = ShowWindow(hwnd, SW_RESTORE);
        }
        GetWindowPlacement(hwnd, &mut placement).ok()?;
        Some(Fullscreen {
            bounds,
            style: GetWindowLongPtrW(hwnd, GWL_STYLE),
            extended_style: GetWindowLongPtrW(hwnd, GWL_EXSTYLE),
            placement,
            rect: window_rect(hwnd)?,
            non_rude: GetPropW(hwnd, NON_RUDE),
        })
    }
}

fn fullscreen_state(hwnd: isize) -> Option<Fullscreen> {
    WINDOWS.with_borrow(|windows| windows.get(&hwnd)?.fullscreen)
}

/// `false` when the window's procedure cannot be replaced.
fn set_fullscreen_state(hwnd: isize, fullscreen: Option<Fullscreen>) -> bool {
    WINDOWS.with_borrow_mut(|windows| {
        if let Some(window) = windows.get_mut(&hwnd) {
            window.fullscreen = fullscreen;
            return true;
        }
        // SAFETY: the new procedure forwards to the original one. No message arrives during this call.
        let original = unsafe { SetWindowLongPtrW(handle(hwnd), GWLP_WNDPROC, procedure as *const () as isize) };
        if original == 0 {
            return false;
        }
        windows.insert(hwnd, Subclassed { original, fullscreen });
        true
    })
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    // Copied, not borrowed: the original procedure may come back here.
    let window = WINDOWS
        .try_with(|windows| windows.borrow().get(&key).copied())
        .ok()
        .flatten();
    let Some(window) = window else {
        // Only once the thread is ending.
        // SAFETY: forwards the message as received.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    match (message, window.fullscreen) {
        // The whole window is client area, whatever GPUI computes for its own frame.
        (WM_NCCALCSIZE, Some(_)) if wparam.0 != 0 => return LRESULT(0),
        // GPUI moves the window where this message says: keep it over the monitor.
        (WM_DPICHANGED, Some(state)) => {
            // SAFETY: this message carries a RECT.
            unsafe { *(lparam.0 as *mut RECT) = state.bounds };
        }
        // Last message: the handle may be given to another window.
        (WM_NCDESTROY, _) => {
            WINDOWS.with_borrow_mut(|windows| windows.remove(&key));
        }
        _ => {}
    }
    // SAFETY: this was the window's procedure, as SetWindowLongPtrW returned it.
    unsafe {
        let original = std::mem::transmute::<isize, WNDPROC>(window.original);
        CallWindowProcW(original, hwnd, message, wparam, lparam)
    }
}

/// Resizes the client area, in physical pixels, without moving the window. Does nothing while the window is minimized
/// or maximized.
pub fn set_client_size(hwnd: isize, width: u32, height: u32) {
    let hwnd = handle(hwnd);
    // SAFETY: plain queries.
    if unsafe { IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() } {
        return;
    }
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
    // The real frame, measured: AdjustWindowRectExForDpi does not know the frames GPUI draws itself.
    if let (Some(outer), Some(client)) = (window_rect(hwnd), client_size(hwnd)) {
        let frame = (
            outer.right - outer.left - client.0 as i32,
            outer.bottom - outer.top - client.1 as i32,
        );
        // SAFETY: the window answered the two calls above.
        _ = unsafe { SetWindowPos(hwnd, None, 0, 0, width as i32 + frame.0, height as i32 + frame.1, flags) };
    }
}

/// What Windows 11 draws behind the transparent parts of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Mica,
    MicaAlt,
    Acrylic,
}

/// Also puts it behind the content, not only behind the title bar. `false`: this Windows has none, before 11 22H2, and
/// the window must not be transparent.
pub fn set_backdrop(hwnd: isize, backdrop: Option<Backdrop>, dark: bool) -> bool {
    let kind = match backdrop {
        None => DWMSBT_AUTO,
        Some(Backdrop::Mica) => DWMSBT_MAINWINDOW,
        Some(Backdrop::MicaAlt) => DWMSBT_TABBEDWINDOW,
        Some(Backdrop::Acrylic) => DWMSBT_TRANSIENTWINDOW,
    };
    // -1: the whole window.
    let margin = if backdrop.is_some() { -1 } else { 0 };
    let margins = MARGINS {
        cxLeftWidth: margin,
        cxRightWidth: margin,
        cyTopHeight: margin,
        cyBottomHeight: margin,
    };
    let dark = BOOL::from(dark);
    // SAFETY: each value has the size given with it; an invalid window makes the calls fail.
    unsafe {
        let set = DwmSetWindowAttribute(
            handle(hwnd),
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw const kind).cast(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
        if set.is_err() {
            return false;
        }
        if backdrop.is_some() {
            _ = DwmSetWindowAttribute(
                handle(hwnd),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<BOOL>() as u32,
            );
        }
        DwmExtendFrameIntoClientArea(handle(hwnd), &margins).is_ok()
    }
}

/// The title bar, dark or light whatever Windows is.
pub fn set_dark_title(hwnd: isize, dark: bool) {
    let dark = BOOL::from(dark);
    // SAFETY: the value has the size given with it; an invalid window makes the call fail.
    _ = unsafe {
        DwmSetWindowAttribute(
            handle(hwnd),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            size_of::<BOOL>() as u32,
        )
    };
}

/// Puts a window in the middle of its monitor.
pub fn center(hwnd: isize) {
    let (Some(rect), Some(monitor)) = (window_rect(handle(hwnd)), crate::monitors::of_window(hwnd)) else {
        return;
    };
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    let left = monitor.left + (monitor.width as i32 - width) / 2;
    let top = monitor.top + (monitor.height as i32 - height) / 2;
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { SetWindowPos(handle(hwnd), None, left, top, 0, 0, flags) };
}

/// Where a window is, and how much of the screen it fills. For another one that takes its place: see [`replace`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Outside of full screen: left, top, right and bottom.
    rect: RECT,
    /// Left, top, width and height.
    pub fullscreen: Option<(i32, i32, u32, u32)>,
}

/// `None` for a window that is minimized or gone.
pub fn look(hwnd: isize) -> Option<Look> {
    // SAFETY: plain queries.
    let (minimized, maximized) = unsafe { (IsIconic(handle(hwnd)).as_bool(), IsZoomed(handle(hwnd)).as_bool()) };
    if minimized {
        return None;
    }
    if let Some(state) = fullscreen_state(hwnd) {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = state.bounds;
        let was_maximized = state.was_maximized();
        return Some(Look {
            rect: if was_maximized {
                state.placement.rcNormalPosition
            } else {
                state.rect
            },
            fullscreen: Some((left, top, (right - left) as u32, (bottom - top) as u32)),
        });
    }
    let rect = window_rect(handle(hwnd))?;
    if !maximized {
        return Some(Look { rect, fullscreen: None });
    }
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: `length` is set.
    unsafe { GetWindowPlacement(handle(hwnd), &mut placement) }.ok()?;
    Some(Look {
        rect: placement.rcNormalPosition,
        fullscreen: None,
    })
}

/// Shows a window where another one was, then hides that one: `old`, or 0. From a task.
pub fn replace(hwnd: isize, look: Look, old: isize) {
    let window = handle(hwnd);
    // SAFETY: plain window calls, harmless when they fail.
    unsafe {
        if IsIconic(window).as_bool() {
            _ = ShowWindow(window, SW_RESTORE);
        }
    }
    if look.fullscreen.is_none() {
        leave_fullscreen(hwnd);
    }
    if let Some(bounds) = look.fullscreen {
        match fullscreen_state(hwnd) {
            None => put(window, look.rect),
            // Hidden in full screen, it does not know where the window went since.
            Some(state) => {
                let placement = WINDOWPLACEMENT {
                    showCmd: SW_SHOWNORMAL.0 as u32,
                    rcNormalPosition: look.rect,
                    ..state.placement
                };
                let rect = look.rect;
                let state = Fullscreen {
                    placement,
                    rect,
                    ..state
                };
                set_fullscreen_state(hwnd, Some(state));
            }
        }
        enter_fullscreen(hwnd, bounds);
    } else {
        put(window, look.rect);
    }
    set_visible(hwnd, true);
    if old != 0 && old != hwnd {
        set_visible(old, false);
    }
}

/// Not maximized any more. The scale of another monitor changes the size during the first move.
fn put(hwnd: HWND, rect: RECT) {
    change_style(hwnd, WS_MAXIMIZE.0, 0);
    move_to(hwnd, rect);
    move_to(hwnd, rect);
}

/// Shows a window behind the one in front, a little beside its place so that both can be seen. From a task.
pub fn show_beside(hwnd: isize, steps: i32) {
    // Minimized, it has no place to move from.
    // SAFETY: fails harmlessly on an invalid window.
    unsafe {
        if IsIconic(handle(hwnd)).as_bool() {
            _ = ShowWindow(handle(hwnd), SW_SHOWNOACTIVATE);
        }
    }
    if let Some(rect) = window_rect(handle(hwnd)).filter(|_| fullscreen_state(hwnd).is_none()) {
        // SAFETY: a plain query.
        let by = steps * unsafe { GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(handle(hwnd)).max(96)) };
        let rect = RECT {
            left: rect.left + by,
            top: rect.top + by,
            right: rect.right + by,
            bottom: rect.bottom + by,
        };
        put(handle(hwnd), rect);
    }
    // SAFETY: fails harmlessly on an invalid window.
    unsafe {
        _ = ShowWindow(handle(hwnd), SW_SHOWNOACTIVATE);
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        _ = SetWindowPos(handle(hwnd), Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
    }
}

/// The inside of a window on the screens: left, top, width and height. `None` when it is minimized or gone.
pub fn client_bounds(hwnd: isize) -> Option<(i32, i32, u32, u32)> {
    let mut corner = POINT::default();
    // SAFETY: plain queries, the output is valid.
    unsafe {
        if IsIconic(handle(hwnd)).as_bool() || !ClientToScreen(handle(hwnd), &mut corner).as_bool() {
            return None;
        }
    }
    let (width, height) = client_size(handle(hwnd))?;
    Some((corner.x, corner.y, width, height))
}

/// The user wants the place where text goes to blink, as Windows does it by default.
pub fn caret_blinks() -> bool {
    // SAFETY: a plain query. It says `INFINITE` for a caret that stays.
    unsafe { GetCaretBlinkTime() != u32::MAX }
}

pub fn minimize(hwnd: isize) {
    // SAFETY: fails harmlessly on an invalid window.
    _ = unsafe { ShowWindow(handle(hwnd), SW_MINIMIZE) };
}

/// Shows a window in front, or hides it from the screen and the taskbar.
pub fn set_visible(hwnd: isize, visible: bool) {
    // SAFETY: both fail harmlessly on an invalid window.
    unsafe {
        _ = ShowWindow(handle(hwnd), if visible { SW_SHOW } else { SW_HIDE });
        if visible {
            _ = SetForegroundWindow(handle(hwnd));
        }
    }
}

/// Enables or disables a window, for modal dialogs.
pub fn set_enabled(hwnd: isize, enabled: bool) {
    // SAFETY: fails harmlessly on an invalid window; the previous state returned is not needed.
    _ = unsafe { EnableWindow(handle(hwnd), enabled) };
}

/// The user has not turned the animations of Windows off.
pub fn has_animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: the output is a BOOL, as this query asks for. On failure it stays at true.
    _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

/// Opens an https address in the default browser. Ignores anything else: the shell would run it.
pub fn open_url(url: &str) {
    if is_web_address(url) {
        drop(crate::process::shell(w!("open"), HSTRING::from(url)));
    }
}

fn is_web_address(url: &str) -> bool {
    url.strip_prefix("https://")
        .is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_alphanumeric()))
        && url
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b'<' | b'>' | b'\\'))
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWMINNOACTIVE, SW_SHOWNA, WM_GETICON, WS_OVERLAPPEDWINDOW};

    use super::*;
    use crate::test_window::TestWindow;

    fn style(window: &TestWindow) -> u32 {
        // SAFETY: the test window is alive.
        unsafe { GetWindowLongPtrW(handle(window.hwnd()), GWL_STYLE) as u32 }
    }

    #[test]
    fn client_size_is_exact_and_the_window_stays() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        let before = window_rect(handle(window.hwnd())).unwrap();
        set_client_size(window.hwnd(), 405, 212);
        assert_eq!(client_size(handle(window.hwnd())), Some((405, 212)));
        let after = window_rect(handle(window.hwnd())).unwrap();
        assert_eq!((after.left, after.top), (before.left, before.top));
    }

    #[test]
    fn disabled_maximize_prevents_resizing_and_keeps_the_client_size() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        set_client_size(window.hwnd(), 405, 454);
        show_disabled_maximize(window.hwnd());
        let style = style(&window);
        assert_eq!(style & (WS_MAXIMIZEBOX.0 | WS_THICKFRAME.0), 0);
        assert_ne!(style & WS_MINIMIZEBOX.0, 0);
        assert_eq!(client_size(handle(window.hwnd())), Some((405, 454)));
    }

    #[test]
    fn fullscreen_covers_the_bounds_then_everything_comes_back() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        let hwnd = handle(window.hwnd());
        // SAFETY: the test window is alive.
        unsafe { SetPropW(hwnd, NON_RUDE, Some(HANDLE(1 as _))) }.unwrap();
        let (rect, original) = (window_rect(hwnd).unwrap(), style(&window));

        enter_fullscreen(window.hwnd(), (0, 0, 800, 600));
        assert_eq!(client_size(hwnd), Some((800, 600)));
        assert_eq!(style(&window) & (WS_CAPTION.0 | WS_THICKFRAME.0), 0);
        // SAFETY: as above.
        assert!(unsafe { GetPropW(hwnd, NON_RUDE) }.is_invalid());

        // Another monitor: the state to go back to is still the first.
        enter_fullscreen(window.hwnd(), (100, 50, 640, 480));
        let moved = window_rect(hwnd).unwrap();
        assert_eq!((moved.left, moved.top, moved.right, moved.bottom), (100, 50, 740, 530));

        leave_fullscreen(window.hwnd());
        assert_eq!(window_rect(hwnd).unwrap(), rect);
        assert_eq!(style(&window), original);
        // SAFETY: as above.
        assert!(!unsafe { GetPropW(hwnd, NON_RUDE) }.is_invalid());
        assert!(fullscreen_state(window.hwnd()).is_none());
        leave_fullscreen(window.hwnd());
        assert_eq!(window_rect(hwnd).unwrap(), rect);
    }

    #[test]
    fn full_screen_before_it_is_shown_does_not_hide_it_later() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        for leave in [leave_fullscreen, |hwnd| pull_out(hwnd, (400, 60))] {
            // SAFETY: the test window is alive.
            _ = unsafe { ShowWindow(handle(window.hwnd()), SW_HIDE) };
            enter_fullscreen(window.hwnd(), (0, 0, 800, 600));
            // SAFETY: as above.
            _ = unsafe { ShowWindow(handle(window.hwnd()), SW_SHOWNA) };
            leave(window.hwnd());
            assert_ne!(style(&window) & WS_VISIBLE.0, 0);
        }
    }

    #[test]
    fn pulled_out_it_is_a_window_under_the_mouse() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        let hwnd = handle(window.hwnd());
        set_client_size(window.hwnd(), 400, 300);
        let (rect, original) = (window_rect(hwnd).unwrap(), style(&window));
        enter_fullscreen(window.hwnd(), (0, 0, 800, 600));
        pull_out(window.hwnd(), (400, 60));
        let pulled = window_rect(hwnd).unwrap();
        assert_eq!(style(&window), original);
        assert_eq!(pulled.right - pulled.left, rect.right - rect.left);
        assert_eq!(pulled.left + (pulled.right - pulled.left) / 2, 400);
        assert!((30..60).contains(&pulled.top), "{}", pulled.top);
        assert!(fullscreen_state(window.hwnd()).is_none());
    }

    #[test]
    fn a_window_as_large_as_the_screen_is_pulled_out_smaller() {
        let screen = RECT {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        let pulled = under_mouse(screen, screen, screen, (3830, 50), 30);
        assert_eq!((pulled.right - pulled.left, pulled.bottom - pulled.top), (1728, 972));
        assert_eq!(pulled.top, 35);
        assert!(pulled.left < 3830 && pulled.right > 3830);
    }

    #[test]
    fn a_maximized_window_comes_back_with_its_normal_size() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        let hwnd = handle(window.hwnd());
        let rect = window_rect(hwnd).unwrap();
        // SAFETY: the test window is alive.
        _ = unsafe { ShowWindow(hwnd, SW_SHOWMAXIMIZED) };
        enter_fullscreen(window.hwnd(), (0, 0, 800, 600));
        leave_fullscreen(window.hwnd());
        // SAFETY: as above.
        assert!(!unsafe { IsZoomed(hwnd) }.as_bool());
        assert_eq!(window_rect(hwnd).unwrap(), rect);
    }

    #[test]
    fn a_window_takes_the_place_of_another() {
        let (first, second) = (
            TestWindow::new(WS_OVERLAPPEDWINDOW),
            TestWindow::new(WS_OVERLAPPEDWINDOW),
        );
        let (old, new) = (handle(first.hwnd()), handle(second.hwnd()));
        let place = RECT {
            left: 60,
            top: 70,
            right: 700,
            bottom: 500,
        };
        put(old, place);
        set_visible(first.hwnd(), true);
        replace(second.hwnd(), look(first.hwnd()).unwrap(), first.hwnd());
        assert_eq!(window_rect(new).unwrap(), place);
        assert_ne!(style(&second) & WS_VISIBLE.0, 0);
        assert_eq!(style(&first) & WS_VISIBLE.0, 0);

        // Full screen goes along, and so does what it leads back to.
        enter_fullscreen(second.hwnd(), (0, 0, 800, 600));
        let full = look(second.hwnd()).unwrap();
        assert_eq!(full.fullscreen, Some((0, 0, 800, 600)));
        replace(first.hwnd(), full, second.hwnd());
        assert_eq!(client_size(old), Some((800, 600)));
        leave_fullscreen(first.hwnd());
        assert_eq!(window_rect(old).unwrap(), place);
        // The other one was left in full screen.
        replace(second.hwnd(), look(first.hwnd()).unwrap(), first.hwnd());
        assert!(fullscreen_state(second.hwnd()).is_none());
        assert_eq!(window_rect(new).unwrap(), place);
    }

    #[test]
    fn a_window_left_in_full_screen_goes_back_to_the_place_of_the_other() {
        let (first, second) = (
            TestWindow::new(WS_OVERLAPPEDWINDOW),
            TestWindow::new(WS_OVERLAPPEDWINDOW),
        );
        let bounds = (0, 0, 800, 600);
        let [before, now] = [(700, 500), (560, 430)].map(|(right, bottom)| RECT {
            left: 60,
            top: 70,
            right,
            bottom,
        });
        put(handle(first.hwnd()), before);
        enter_fullscreen(first.hwnd(), bounds);
        replace(second.hwnd(), look(first.hwnd()).unwrap(), first.hwnd());
        // Hidden in full screen, the first one knows nothing of the new size.
        leave_fullscreen(second.hwnd());
        put(handle(second.hwnd()), now);
        enter_fullscreen(second.hwnd(), bounds);
        replace(first.hwnd(), look(second.hwnd()).unwrap(), second.hwnd());
        assert_eq!(client_size(handle(first.hwnd())), Some((800, 600)));
        leave_fullscreen(first.hwnd());
        assert_eq!(window_rect(handle(first.hwnd())).unwrap(), now);
    }

    #[test]
    fn a_maximized_window_gives_the_place_it_had_before() {
        let (first, second) = (
            TestWindow::new(WS_OVERLAPPEDWINDOW),
            TestWindow::new(WS_OVERLAPPEDWINDOW),
        );
        let rect = window_rect(handle(first.hwnd())).unwrap();
        // SAFETY: the test window is alive.
        _ = unsafe { ShowWindow(handle(first.hwnd()), SW_SHOWMAXIMIZED) };
        replace(second.hwnd(), look(first.hwnd()).unwrap(), first.hwnd());
        // SAFETY: as above.
        assert!(!unsafe { IsZoomed(handle(second.hwnd())) }.as_bool());
        assert_eq!(window_rect(handle(second.hwnd())).unwrap(), rect);
    }

    #[test]
    fn a_minimized_window_has_no_place() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        assert!(look(window.hwnd()).is_some() && client_bounds(window.hwnd()).is_some());
        // SAFETY: the test window is alive.
        _ = unsafe { ShowWindow(handle(window.hwnd()), SW_SHOWMINNOACTIVE) };
        assert!(look(window.hwnd()).is_none() && client_bounds(window.hwnd()).is_none());
    }

    #[test]
    fn a_scale_change_does_not_move_a_fullscreen_window() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        enter_fullscreen(window.hwnd(), (0, 0, 800, 600));
        let mut suggested = RECT {
            left: 5,
            top: 5,
            right: 50,
            bottom: 50,
        };
        // SAFETY: the message carries a RECT, as Windows sends it.
        unsafe {
            SendMessageW(
                handle(window.hwnd()),
                WM_DPICHANGED,
                Some(WPARAM(144 << 16 | 144)),
                Some(LPARAM(&raw mut suggested as isize)),
            );
        }
        assert_eq!((suggested.right, suggested.bottom), (800, 600));
    }

    #[test]
    fn app_icon_is_set_when_the_program_has_one() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        set_app_icon(window.hwnd());
        // SAFETY: the test window is alive.
        let icon = unsafe { SendMessageW(handle(window.hwnd()), WM_GETICON, Some(WPARAM(ICON_BIG as usize)), None) };
        assert_eq!(icon.0 != 0, icons::load(Icon::App, 32).is_some());
    }

    #[test]
    fn an_invalid_window_is_ignored() {
        for hwnd in [0, -4] {
            set_app_icon(hwnd);
            show_disabled_maximize(hwnd);
            enter_fullscreen(hwnd, (0, 0, 10, 10));
            leave_fullscreen(hwnd);
            set_client_size(hwnd, 10, 10);
            set_enabled(hwnd, true);
        }
    }

    #[test]
    fn only_https_addresses_open() {
        assert!(is_web_address("https://example.com/a?b=c#d"));
        for refused in [
            "http://example.com",
            "HTTPS://example.com",
            "file:///C:/Windows/notepad.exe",
            "notepad.exe",
            "https://",
            "https:///x",
            "https://example.com/a b",
            "https://example.com/\"x",
            "https://example.com/\n",
            "",
        ] {
            assert!(!is_web_address(refused), "{refused:?}");
        }
    }
}
