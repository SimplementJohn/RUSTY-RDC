//! The low-level hook that takes Alt+Tab, the Windows key and the like before Windows does.
//!
//! Every key typed on the computer waits for this hook, so it has a thread of its own that a slow frame cannot block.
//! It never calls the session: it queues the keys, and the window's thread puts them back in order with its messages.

use std::{
    cell::RefCell,
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread::{self, JoinHandle},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST},
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL},
            WindowsAndMessaging::{
                CallNextHookEx, GetForegroundWindow, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN,
                LLKHF_EXTENDED, LLKHF_UP, MSG, PM_NOREMOVE, PeekMessageW, PostMessageW, PostThreadMessageW,
                SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_QUIT,
            },
        },
    },
    core::{Error, Result},
};

use super::decode::Stroke;

/// Shared by the hook's thread and the window's.
pub(super) struct Queue {
    pub hwnd: isize,
    /// Message that tells the window's thread to look here.
    pub wake: u32,
    entries: Mutex<Entries>,
}

#[derive(Default)]
struct Entries {
    /// Keys taken from Windows, with the time of the event.
    taken: VecDeque<(u32, Stroke)>,
    /// Times of the left Ctrl that Windows makes up for AltGr.
    fake_ctrl: VecDeque<u32>,
}

/// Whether `time` comes before `other`, in milliseconds that wrap around every 49 days.
fn is_before(time: u32, other: u32) -> bool {
    (time.wrapping_sub(other) as i32) < 0
}

impl Queue {
    pub fn new(hwnd: isize, wake: u32) -> Self {
        Self {
            hwnd,
            wake,
            entries: Mutex::default(),
        }
    }

    fn entries(&self) -> MutexGuard<'_, Entries> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, time: u32, stroke: Stroke) {
        self.entries().taken.push_back((time, stroke));
        // SAFETY: a plain message. It fails when the window is gone, and nobody needs the key then.
        _ = unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), self.wake, WPARAM(0), LPARAM(0)) };
    }

    /// The next key that happened before `limit`, or the next one without a limit.
    pub fn pop(&self, limit: Option<u32>) -> Option<Stroke> {
        self.entries()
            .taken
            .pop_front_if(|(time, _)| limit.is_none_or(|limit| is_before(*time, limit)))
            .map(|(_, stroke)| stroke)
    }

    pub fn mark_fake_ctrl(&self, time: u32) {
        self.entries().fake_ctrl.push_back(time);
    }

    /// Whether the left Ctrl message of this time is a made up one.
    pub fn take_fake_ctrl(&self, time: u32) -> bool {
        let times = &mut self.entries().fake_ctrl;
        while times.pop_front_if(|fake| is_before(*fake, time)).is_some() {}
        times.pop_front_if(|fake| *fake == time).is_some()
    }
}

/// Decides which keys to take. A key whose press Windows saw must keep its release, or it stays stuck.
#[derive(Default)]
struct Filter {
    /// Keys whose press was taken.
    held: Vec<VIRTUAL_KEY>,
}

impl Filter {
    /// `is_down`: Windows already saw this key go down.
    fn takes(&mut self, stroke: &Stroke, ctrl: bool, is_foreground: bool, is_down: bool) -> bool {
        let position = self.held.iter().position(|key| *key == stroke.key);
        if !stroke.pressed {
            return position.map(|position| self.held.swap_remove(position)).is_some();
        }
        match position {
            Some(_) if is_foreground => true,
            // The repeat goes to another window, and so must the release.
            Some(position) => {
                self.held.swap_remove(position);
                false
            }
            None => {
                let takes = is_foreground && !is_down && stroke.is_system_combination(ctrl);
                if takes {
                    self.held.push(stroke.key);
                }
                takes
            }
        }
    }
}

thread_local! {
    /// Set in the hook's thread only.
    static STATE: RefCell<Option<(Arc<Queue>, Filter)>> = const { RefCell::new(None) };
}

/// Installed while alive.
pub(super) struct SystemHook {
    thread: Option<JoinHandle<()>>,
    thread_id: u32,
}

impl SystemHook {
    pub fn install(queue: Arc<Queue>) -> Result<Self> {
        let (ready, installed) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("keyboard-hook".into())
            .spawn(move || run(queue, &ready))
            .map_err(|_| Error::from_thread())?;
        match installed.recv() {
            Ok(result) => Ok(Self {
                thread: Some(thread),
                thread_id: result?,
            }),
            Err(_) => Err(Error::from_thread()),
        }
    }
}

impl Drop for SystemHook {
    fn drop(&mut self) {
        // SAFETY: the thread has a message queue since it announced itself.
        let asked = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if asked.is_ok()
            && let Some(thread) = self.thread.take()
        {
            _ = thread.join();
        }
    }
}

fn run(queue: Arc<Queue>, ready: &mpsc::Sender<Result<u32>>) {
    STATE.set(Some((queue, Filter::default())));
    let mut message = MSG::default();
    // SAFETY: the hook procedure lives in this module, and is called on this thread while it waits for messages. The
    // hook is removed before the thread ends.
    unsafe {
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        // Creates the message queue, so that WM_QUIT cannot come too early.
        _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let hook = match GetModuleHandleW(None)
            .and_then(|module| SetWindowsHookExW(WH_KEYBOARD_LL, Some(procedure), Some(module.into()), 0))
        {
            Ok(hook) => hook,
            Err(error) => {
                _ = ready.send(Err(error));
                return;
            }
        };
        _ = ready.send(Ok(GetCurrentThreadId()));
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        _ = UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn procedure(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows passes this structure for this code.
        let event = unsafe { *(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // On a panic the key goes on to Windows, as if the hook were not there.
        if catch_unwind(AssertUnwindSafe(|| takes(&event))).unwrap_or(false) {
            return LRESULT(1);
        }
    }
    // SAFETY: forwards the event as received.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn takes(event: &KBDLLHOOKSTRUCT) -> bool {
    STATE.with_borrow_mut(|state| {
        let Some((queue, filter)) = state else { return false };
        let stroke = Stroke {
            key: VIRTUAL_KEY(event.vkCode as u16),
            scancode: event.scanCode as u8,
            extended: event.flags.contains(LLKHF_EXTENDED),
            alt: event.flags.contains(LLKHF_ALTDOWN),
            pressed: !event.flags.contains(LLKHF_UP),
        };
        // SAFETY: plain query.
        let is_foreground = unsafe { GetForegroundWindow() }.0 as isize == queue.hwnd;
        // Windows marks the Ctrl it makes up for AltGr with this bit.
        const FAKE: u32 = 0x200;
        if stroke.key == VK_LCONTROL && event.scanCode & FAKE != 0 {
            if is_foreground {
                queue.mark_fake_ctrl(event.time);
            }
            return false;
        }
        let takes = filter.takes(&stroke, is_down(VK_CONTROL), is_foreground, is_down(stroke.key));
        if takes {
            queue.push(event.time, stroke);
        }
        takes
    })
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: plain query. In the hook, it does not count the current event yet.
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_LWIN, VK_TAB};

    use super::*;

    fn stroke(key: VIRTUAL_KEY, alt: bool, pressed: bool) -> Stroke {
        Stroke {
            key,
            scancode: 1,
            extended: false,
            alt,
            pressed,
        }
    }

    #[test]
    fn a_taken_press_takes_its_release_even_without_alt_or_focus() {
        let mut filter = Filter::default();
        assert!(filter.takes(&stroke(VK_TAB, true, true), false, true, false));
        assert!(filter.takes(&stroke(VK_TAB, true, true), false, true, false), "repeat");
        assert!(filter.takes(&stroke(VK_TAB, false, false), false, false, false));
        assert!(
            !filter.takes(&stroke(VK_TAB, true, false), false, true, false),
            "a second release"
        );
    }

    #[test]
    fn a_key_windows_saw_pressed_keeps_its_release() {
        let mut filter = Filter::default();
        // Held since before the grab: the repeats come with the key already down.
        assert!(!filter.takes(&stroke(VK_LWIN, false, true), false, true, true));
        assert!(!filter.takes(&stroke(VK_LWIN, false, false), false, true, true));

        // Taken, then repeated in another window, which sees the press.
        assert!(filter.takes(&stroke(VK_LWIN, false, true), false, true, false));
        assert!(!filter.takes(&stroke(VK_LWIN, false, true), false, false, false));
        assert!(!filter.takes(&stroke(VK_LWIN, false, false), false, false, true));
    }

    #[test]
    fn nothing_is_taken_in_the_background_nor_ordinary_keys() {
        let mut filter = Filter::default();
        assert!(!filter.takes(&stroke(VK_LWIN, false, true), false, false, false));
        assert!(!filter.takes(&stroke(VK_A, true, true), true, true, false));
        assert!(filter.held.is_empty());
    }

    #[test]
    fn times_wrap_around() {
        assert!(is_before(1, 2));
        assert!(!is_before(2, 2));
        assert!(is_before(u32::MAX, 3));
    }

    #[test]
    fn fake_ctrl_matches_its_own_time_once() {
        let queue = Queue::new(0, 0);
        queue.entries().fake_ctrl.extend([10, 20, 30]);
        assert!(!queue.take_fake_ctrl(15));
        assert!(queue.take_fake_ctrl(20));
        assert!(!queue.take_fake_ctrl(20));
        assert!(queue.take_fake_ctrl(30));
    }

    #[test]
    fn installs_and_leaves_without_hanging() {
        for _ in 0..3 {
            let hook = SystemHook::install(Arc::new(Queue::new(0, 0))).unwrap();
            drop(hook);
        }
    }
}
