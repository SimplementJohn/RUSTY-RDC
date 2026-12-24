use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromWindow,
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{GetCursorPos, MONITORINFOF_PRIMARY, USER_DEFAULT_SCREEN_DPI},
        },
    },
    core::BOOL,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// Physical pixels in the virtual screen.
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    /// Percent: 100, 125, 150...
    pub scale: u32,
}

impl Monitor {
    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        let inside = |value: i32, start: i32, length: u32| value >= start && value < start + length as i32;
        inside(x, self.left, self.width) && inside(y, self.top, self.height)
    }
}

/// Primary first, then left to right, top to bottom.
pub fn all() -> Vec<Monitor> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `all` passes its vector, which nothing else uses during the enumeration.
        let list = unsafe { &mut *(list.0 as *mut Vec<Monitor>) };
        list.extend(describe(monitor));
        true.into()
    }

    let mut monitors: Vec<Monitor> = Vec::new();
    // SAFETY: the callback runs during the call only, while `monitors` is alive.
    _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut monitors as isize)) };
    sort(&mut monitors);
    monitors
}

pub fn of_window(hwnd: isize) -> Option<Monitor> {
    // SAFETY: an invalid window gives a null monitor or the nearest one.
    describe(unsafe { MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST) })
}

/// Where the mouse is in the virtual screen.
pub fn mouse() -> Option<(i32, i32)> {
    let mut position = POINT::default();
    // SAFETY: the output is valid. It fails while another desktop, such as the lock screen, has the input.
    unsafe { GetCursorPos(&mut position) }.ok()?;
    Some((position.x, position.y))
}

fn sort(monitors: &mut [Monitor]) {
    monitors.sort_by_key(|monitor| (!monitor.primary, monitor.left, monitor.top));
}

fn describe(monitor: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is set; an unplugged monitor makes the call fail.
    unsafe { GetMonitorInfoW(monitor, &mut info) }.ok().ok()?;
    let (mut dpi, mut vertical) = (USER_DEFAULT_SCREEN_DPI, 0);
    // SAFETY: both outputs are valid. On failure the scale stays at 100 %.
    _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) };
    let bounds = info.rcMonitor;
    Some(Monitor {
        left: bounds.left,
        top: bounds.top,
        width: (bounds.right - bounds.left) as u32,
        height: (bounds.bottom - bounds.top) as u32,
        primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        scale: (dpi * 100).div_ceil(USER_DEFAULT_SCREEN_DPI),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_comes_first_then_left_to_right() {
        let monitor = |left, top, primary| Monitor {
            left,
            top,
            width: 1920,
            height: 1080,
            primary,
            scale: 100,
        };
        let mut monitors = [
            monitor(1920, 0, false),
            monitor(0, 0, true),
            monitor(-1920, 1080, false),
            monitor(-1920, 0, false),
        ];
        sort(&mut monitors);
        assert_eq!(
            monitors.map(|monitor| (monitor.left, monitor.top)),
            [(0, 0), (-1920, 0), (-1920, 1080), (1920, 0)]
        );
    }

    #[test]
    fn this_computer_has_one_primary_at_the_origin() {
        let monitors = all();
        assert!(!monitors.is_empty());
        assert_eq!(monitors.iter().filter(|monitor| monitor.primary).count(), 1);
        assert_eq!((monitors[0].left, monitors[0].top), (0, 0));
        assert!(monitors.iter().all(|monitor| monitor.width > 0 && monitor.scale >= 100));
    }
}
