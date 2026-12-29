//! Which window the user works with.

use std::{cell::RefCell, rc::Rc, time::Duration};

use windows::Win32::{
    Foundation::{HWND, POINT},
    System::{SystemInformation::GetTickCount, Threading::GetCurrentProcessId},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{
            EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART,
            GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, OBJID_WINDOW,
            SW_RESTORE, SetForegroundWindow, ShowWindow, WINEVENT_OUTOFCONTEXT, WindowFromPoint,
        },
    },
};

type Changed = Rc<dyn Fn()>;
type Moved = Rc<dyn Fn(isize)>;

thread_local! {
    static CHANGED: RefCell<Option<Changed>> = RefCell::default();
    static MOVED: RefCell<Option<Moved>> = RefCell::default();
}

/// Calls back until it is dropped.
pub struct Watch(Vec<HWINEVENTHOOK>);

/// `changed` runs in the message loop of this thread, when another window comes to the front and when one is minimized
/// or restored. `moved` runs when a window of this program moves or changes its size. They must not use GPUI. One at a
/// time.
pub fn watch(changed: impl Fn() + 'static, moved: impl Fn(isize) + 'static) -> Option<Watch> {
    CHANGED.set(Some(Rc::new(changed)));
    MOVED.set(Some(Rc::new(moved)));
    // SAFETY: out of context: Windows calls `event` from the message loop of this thread, for as long as the hook lives.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MINIMIZEEND,
            None,
            Some(event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    // SAFETY: as above. Only for this process: every program moves things all the time.
    let places = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(moved_event),
            GetCurrentProcessId(),
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_invalid() {
        log::warn!("Windows does not tell which window is in front");
    }
    let watch = Watch([hook, places].into_iter().filter(|hook| !hook.is_invalid()).collect());
    (!hook.is_invalid()).then_some(watch)
}

/// Windows tells about every window by itself.
pub fn follow(_: isize) {}

impl Drop for Watch {
    fn drop(&mut self) {
        for hook in self.0.drain(..) {
            // SAFETY: hooked by this thread, and unhooked once.
            _ = unsafe { UnhookWinEvent(hook) };
        }
        CHANGED.set(None);
        MOVED.set(None);
    }
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, event: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if ![
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_MINIMIZESTART,
        EVENT_SYSTEM_MINIMIZEEND,
    ]
    .contains(&event)
    {
        return;
    }
    // Cloned: it may drop the watch.
    let changed = CHANGED.try_with(|changed| changed.borrow().clone()).ok().flatten();
    if let Some(changed) = changed {
        changed();
    }
}

unsafe extern "system" fn moved_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    // The mouse pointer and the parts of windows move too.
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    let moved = MOVED.try_with(|moved| moved.borrow().clone()).ok().flatten();
    if let Some(moved) = moved {
        moved(hwnd.0 as isize);
    }
}

/// How long ago the user last touched the mouse or the keyboard, in any program.
pub fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is set. Both times are milliseconds that start again from 0 after 49 days.
    let elapsed = unsafe {
        if !GetLastInputInfo(&mut last).as_bool() {
            return Duration::ZERO;
        }
        GetTickCount().wrapping_sub(last.dwTime)
    };
    Duration::from_millis(elapsed.into())
}

/// The window in front, 0 when there is none.
pub fn window() -> isize {
    // SAFETY: plain query.
    unsafe { GetForegroundWindow() }.0 as isize
}

/// The one of these windows that the mouse is on, unless another program covers it there.
pub fn under_mouse(windows: &[isize]) -> Option<isize> {
    let mut mouse = POINT::default();
    // SAFETY: the output is valid, the rest are plain queries. It fails while the lock screen is shown.
    let under = unsafe {
        GetCursorPos(&mut mouse).ok()?;
        GetAncestor(WindowFromPoint(mouse), GA_ROOT)
    };
    let under = under.0 as isize;
    windows.contains(&under).then_some(under)
}

/// The window in front is one of this program.
pub fn is_ours() -> bool {
    let mut process = 0;
    // SAFETY: the output is valid; a null window leaves it at 0.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
        process == GetCurrentProcessId()
    }
}

pub fn is_minimized(hwnd: isize) -> bool {
    // SAFETY: plain query.
    unsafe { IsIconic(HWND(hwnd as *mut _)) }.as_bool()
}

/// Brings a window to the front, restored if it was minimized. From a task: GPUI must not be updating.
pub fn bring(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: plain window calls; Windows may refuse the foreground.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            _ = ShowWindow(hwnd, SW_RESTORE);
        }
        _ = SetForegroundWindow(hwnd);
    }
}
