//! Which window the user works with.

use std::{cell::RefCell, rc::Rc, time::Duration};

use windows::Win32::{
    Foundation::HWND,
    System::{SystemInformation::GetTickCount, Threading::GetCurrentProcessId},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{
            EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, GetForegroundWindow,
            GetWindowThreadProcessId, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow, WINEVENT_OUTOFCONTEXT,
        },
    },
};

type Changed = Rc<dyn Fn()>;

thread_local! {
    static CHANGED: RefCell<Option<Changed>> = RefCell::default();
}

/// Calls back until it is dropped.
pub struct Watch(HWINEVENTHOOK);

/// `changed` runs in the message loop of this thread, when another window comes to the front and when one is minimized
/// or restored. It must not use GPUI. One at a time.
pub fn watch(changed: impl Fn() + 'static) -> Option<Watch> {
    CHANGED.set(Some(Rc::new(changed)));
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
    (!hook.is_invalid()).then_some(Watch(hook))
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: hooked by this thread, and unhooked once.
        _ = unsafe { UnhookWinEvent(self.0) };
        CHANGED.set(None);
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
