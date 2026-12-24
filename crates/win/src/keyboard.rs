//! Keyboard capture for a session window. GPUI does not expose scan codes, so they are read from the window's
//! messages, and Windows key combinations from a low-level hook.
//!
//! GPUI handles key presses in its message loop, before the window procedure: subclassing the window would come too
//! late. A message hook on the thread sees them first.

mod decode;
mod system_hook;

use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
    sync::Arc,
};

use windows::{
    Win32::{
        Foundation::{ERROR_INVALID_WINDOW_HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetKeyState, GetKeyboardLayout, GetKeyboardLayoutNameW, VIRTUAL_KEY, VK_CAPITAL,
                VK_CONTROL, VK_MENU, VK_NUMLOCK, VK_SCROLL,
            },
            WindowsAndMessaging::{
                CallNextHookEx, GUI_INMENUMODE, GUI_INMOVESIZE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, GUITHREADINFO,
                GetGUIThreadInfo, GetWindowThreadProcessId, HC_ACTION, HHOOK, MSG, PM_NOREMOVE, PM_NOYIELD,
                PM_QS_INPUT, PM_QS_POSTMESSAGE, PM_REMOVE, PeekMessageW, RegisterWindowMessageW, SetWindowsHookExW,
                UnhookWindowsHookEx, WH_GETMESSAGE, WM_KEYDOWN, WM_KEYFIRST, WM_KEYLAST, WM_KEYUP, WM_NULL,
                WM_SYSKEYDOWN, WM_SYSKEYUP,
            },
        },
    },
    core::{Error, w},
};

use decode::Stroke;
use system_hook::{Queue, SystemHook};

/// A key as RDP sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// Set 1 scan code, without the E0/E1 prefix.
    pub scancode: u8,
    /// E0 prefix.
    pub extended: bool,
    /// E1 prefix. Pause comes as two keys, as RDP wants it: 1D with this prefix, then 45 without.
    pub extended1: bool,
    pub pressed: bool,
}

/// What the callback does with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Sent to the session; local Windows must not see it.
    Consumed,
    PassThrough,
}

/// Captures while alive. Create and drop it on the window's thread.
pub struct Capture {
    window: Rc<Window>,
    system: RefCell<Option<SystemHook>>,
}

/// A captured window.
struct Window {
    on_key: Box<dyn Fn(Key) -> Verdict>,
    is_grabbing: Cell<bool>,
    queue: Arc<Queue>,
}

/// The captures of this thread, and the message hook they share.
struct Captures {
    windows: Vec<Rc<Window>>,
    hook: HHOOK,
}

thread_local! {
    static CAPTURES: RefCell<Option<Captures>> = const { RefCell::new(None) };
}

impl Capture {
    /// `on_key` runs on the window's thread, inside its message handling: it must be quick and must not re-enter GPUI.
    pub fn install(hwnd: isize, on_key: impl Fn(Key) -> Verdict + 'static) -> Result<Self, Error> {
        // SAFETY: plain queries, and a message name registered for the whole Windows session.
        let (owner, thread, wake) = unsafe {
            (
                GetWindowThreadProcessId(HWND(hwnd as *mut _), None),
                GetCurrentThreadId(),
                RegisterWindowMessageW(w!("RustyRdc.SystemKeys")),
            )
        };
        if owner != thread {
            return Err(ERROR_INVALID_WINDOW_HANDLE.into());
        }
        if wake == 0 {
            return Err(Error::from_thread());
        }
        let window = Rc::new(Window {
            on_key: Box::new(on_key),
            is_grabbing: Cell::new(false),
            queue: Arc::new(Queue::new(hwnd, wake)),
        });
        CAPTURES.with_borrow_mut(|captures| {
            if let Some(captures) = captures {
                captures.windows.push(window.clone());
                return Ok(());
            }
            // SAFETY: the procedure is in this module; the last capture dropped removes the hook.
            let hook = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(message_procedure), None, thread) }?;
            *captures = Some(Captures {
                windows: vec![window.clone()],
                hook,
            });
            Ok::<_, Error>(())
        })?;
        Ok(Self {
            window,
            system: RefCell::new(None),
        })
    }

    /// Whether Alt+Tab, the Windows key and the like go to the session while the window is in the foreground.
    ///
    /// While on, Windows never sees them, whatever the verdict. While off, Windows acts on them and `on_key` does not
    /// get them: Alt+F4 closes this window, not one of the session.
    pub fn grab_system_keys(&self, grab: bool) {
        let mut system = self.system.borrow_mut();
        if grab && system.is_none() {
            match SystemHook::install(self.window.queue.clone()) {
                Ok(hook) => *system = Some(hook),
                Err(error) => log::warn!("cannot capture the Windows key combinations: {error}"),
            }
        } else if !grab {
            *system = None;
        }
        self.window.is_grabbing.set(system.is_some());
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // The thread is ending when this fails, and its hooks with it.
        _ = CAPTURES.try_with(|captures| {
            let mut captures = captures.borrow_mut();
            let Some(active) = captures.as_mut() else { return };
            active.windows.retain(|window| !Rc::ptr_eq(window, &self.window));
            if active.windows.is_empty() {
                // SAFETY: installed by `install`, removed once.
                _ = unsafe { UnhookWindowsHookEx(active.hook) };
                *captures = None;
            }
        });
    }
}

/// Runs each time this thread takes a message from its queue, before the message loop sees it.
unsafe extern "system" fn message_procedure(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wparam.0 as u32 & PM_REMOVE.0 != 0 {
        // SAFETY: Windows passes a message that hooks may change.
        let message = unsafe { &mut *(lparam.0 as *mut MSG) };
        // On a panic the message goes on as if the hook were not there.
        if catch_unwind(AssertUnwindSafe(|| handle(message))).unwrap_or(false) {
            message.message = WM_NULL;
        }
    }
    // SAFETY: forwards the call as received.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Whether the message is consumed.
fn handle(message: &MSG) -> bool {
    // Not borrowed during the callback, which may drop the capture.
    let window = CAPTURES.with_borrow(|captures| {
        let windows = &captures.as_ref()?.windows;
        windows
            .iter()
            .rfind(|window| window.queue.hwnd == message.hwnd.0 as isize)
            .cloned()
    });
    let Some(window) = window else { return false };
    if message.message == window.queue.wake {
        window.send_system_keys();
        return true;
    }
    if !matches!(message.message, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP) {
        return false;
    }
    while let Some(stroke) = window.queue.pop(Some(message.time)) {
        window.send(&stroke);
    }
    let consumed = !is_in_menu() && window.key_message(message);
    window.send_system_keys();
    consumed
}

impl Window {
    fn key_message(&self, message: &MSG) -> bool {
        let stroke = Stroke::from_message(message.wParam.0, message.lParam.0);
        if self.is_fake_ctrl(message, &stroke) {
            return true;
        }
        if stroke.pressed && !self.is_grabbing.get() && stroke.is_system_combination(is_down(VK_CONTROL)) {
            return false;
        }
        self.send(&stroke)
    }

    fn send(&self, stroke: &Stroke) -> bool {
        let verdicts: Vec<_> = stroke.keys().into_iter().map(&self.on_key).collect();
        verdicts.contains(&Verdict::Consumed)
    }

    /// Sends the keys the system hook took, except those that come after a message still in the queue.
    fn send_system_keys(&self) {
        let limit = next_key_message(self.queue.hwnd).map(|message| message.time);
        while let Some(stroke) = self.queue.pop(limit) {
            self.send(&stroke);
        }
    }

    /// On layouts with AltGr (French...), Windows makes up a left Ctrl just before the right Alt. The remote Windows
    /// makes up its own: with ours too, AltGr would be Ctrl+Alt there when its layout has no AltGr.
    fn is_fake_ctrl(&self, message: &MSG, stroke: &Stroke) -> bool {
        if stroke.key != VK_CONTROL || stroke.extended {
            return false;
        }
        self.queue.take_fake_ctrl(message.time)
            || next_key_message(self.queue.hwnd).is_some_and(|next| {
                let alt = Stroke::from_message(next.wParam.0, next.lParam.0);
                next.time == message.time && alt.key == VK_MENU && alt.extended && alt.pressed == stroke.pressed
            })
    }
}

/// The next key message in the queue, left there.
fn next_key_message(hwnd: isize) -> Option<MSG> {
    let mut message = MSG::default();
    // Only these queues: looking at sent messages would run window procedures in the middle of a hook.
    let flags = PM_NOREMOVE | PM_NOYIELD | PM_QS_INPUT | PM_QS_POSTMESSAGE;
    // SAFETY: the output is valid.
    unsafe { PeekMessageW(&mut message, Some(HWND(hwnd as *mut _)), WM_KEYFIRST, WM_KEYLAST, flags) }
        .as_bool()
        .then_some(message)
}

/// Whether the keyboard drives a menu, or a move or resize of a window.
fn is_in_menu() -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is set.
    let known = unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info) }.is_ok();
    known && info.flags.0 & (GUI_INMENUMODE | GUI_INMOVESIZE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE).0 != 0
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: plain query.
    unsafe { GetKeyState(key.0.into()) < 0 }
}

/// Lock key states: (scroll, num, caps).
pub fn lock_keys() -> (bool, bool, bool) {
    // SAFETY: plain query. The low bit is the light.
    let is_on = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) & 1 != 0 };
    (is_on(VK_SCROLL), is_on(VK_NUMLOCK), is_on(VK_CAPITAL))
}

/// Whether a virtual key is held now, whichever window got it.
pub fn is_held(key: u16) -> bool {
    // SAFETY: plain query. The high bit is the key.
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

/// The active keyboard layout identifier, as RDP announces it (0x040C for French).
pub fn layout() -> u32 {
    let mut name = [0; 9];
    // SAFETY: the buffer has the size this function requires.
    let named = unsafe { GetKeyboardLayoutNameW(&mut name) }.is_ok();
    named
        .then(|| u32::from_str_radix(&String::from_utf16_lossy(&name[..8]), 16).ok())
        .flatten()
        // The low half of the handle is the language, right for every layout but the variants.
        // SAFETY: plain query.
        .unwrap_or_else(|| unsafe { GetKeyboardLayout(0) }.0 as u32 & 0xFFFF)
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::{
        Input::KeyboardAndMouse::{VK_A, VK_F4, VK_LWIN, VK_TAB},
        WindowsAndMessaging::{PostMessageW, WM_CHAR, WS_OVERLAPPEDWINDOW},
    };

    use super::*;
    use crate::test_window::TestWindow;

    const EXTENDED: isize = 1 << 24;
    const ALT: isize = 1 << 29;
    const RELEASED: isize = 1 << 31 | 1 << 30;

    struct Fixture {
        window: TestWindow,
        capture: Capture,
        keys: Rc<RefCell<Vec<(u8, bool)>>>,
    }

    impl Fixture {
        fn new(verdict: Verdict) -> Self {
            let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
            let keys = Rc::new(RefCell::new(Vec::new()));
            let log = keys.clone();
            let capture = Capture::install(window.hwnd(), move |key| {
                log.borrow_mut().push((key.scancode, key.pressed));
                verdict
            });
            Self {
                window,
                capture: capture.unwrap(),
                keys,
            }
        }

        fn post(&self, message: u32, key: VIRTUAL_KEY, scancode: isize, flags: isize) {
            post(&self.window, message, key, scancode, flags);
        }

        /// The messages the loop got, without the consumed ones.
        fn pump(&self) -> Vec<u32> {
            let messages = self.window.pump();
            messages
                .iter()
                .map(|message| message.message)
                .filter(|message| *message != WM_NULL)
                .collect()
        }

        fn sent(&self) -> Vec<(u8, bool)> {
            self.keys.take()
        }
    }

    fn post(window: &TestWindow, message: u32, key: VIRTUAL_KEY, scancode: isize, flags: isize) {
        let hwnd = HWND(window.hwnd() as *mut _);
        // SAFETY: a key message to the test's own window.
        unsafe {
            PostMessageW(
                Some(hwnd),
                message,
                WPARAM(key.0.into()),
                LPARAM(scancode << 16 | flags | 1),
            )
        }
        .unwrap();
    }

    #[test]
    fn consumed_keys_never_reach_the_message_loop() {
        let fixture = Fixture::new(Verdict::Consumed);
        fixture.post(WM_KEYDOWN, VK_A, 0x10, 0);
        fixture.post(WM_KEYDOWN, VK_A, 0x10, 1 << 30);
        fixture.post(WM_KEYUP, VK_A, 0x10, RELEASED);
        assert_eq!(fixture.pump(), []);
        assert_eq!(fixture.sent(), [(0x10, true), (0x10, true), (0x10, false)]);
    }

    #[test]
    fn other_keys_type_their_character() {
        let fixture = Fixture::new(Verdict::PassThrough);
        fixture.post(WM_KEYDOWN, VK_A, 0x10, 0);
        assert_eq!(fixture.pump(), [WM_KEYDOWN, WM_CHAR]);
        assert_eq!(fixture.sent(), [(0x10, true)]);
    }

    #[test]
    fn system_combinations_stay_local_without_a_grab() {
        let fixture = Fixture::new(Verdict::Consumed);
        fixture.post(WM_KEYDOWN, VK_LWIN, 0x5B, EXTENDED);
        assert_eq!(fixture.pump(), [WM_KEYDOWN]);
        assert_eq!(fixture.sent(), []);

        fixture.window.pump();
        fixture.capture.window.is_grabbing.set(true);
        fixture.post(WM_SYSKEYDOWN, VK_F4, 0x3E, ALT);
        assert_eq!(fixture.pump(), []);
        assert_eq!(fixture.sent(), [(0x3E, true)]);
    }

    #[test]
    fn altgr_does_not_send_the_ctrl_windows_makes_up() {
        let fixture = Fixture::new(Verdict::Consumed);
        // Both messages have the same time when Windows makes them; here, only when the clock does not tick between.
        let same_time = (0..1000).any(|_| {
            fixture.post(WM_KEYDOWN, VK_CONTROL, 0x1D, 0);
            fixture.post(WM_SYSKEYDOWN, VK_MENU, 0x38, EXTENDED | ALT);
            let messages = fixture.window.pump();
            messages[0].time == messages[1].time || {
                fixture.sent();
                false
            }
        });
        assert!(same_time);
        assert_eq!(fixture.sent(), [(0x38, true)]);

        // Marked by the system hook, before the Alt message exists.
        fixture.post(WM_KEYDOWN, VK_CONTROL, 0x1D, 0);
        let message = next_key_message(fixture.window.hwnd()).unwrap();
        fixture.capture.window.queue.mark_fake_ctrl(message.time);
        assert_eq!(fixture.pump(), []);
        assert_eq!(fixture.sent(), []);

        // A real one.
        fixture.post(WM_KEYDOWN, VK_CONTROL, 0x1D, 0);
        fixture.pump();
        assert_eq!(fixture.sent(), [(0x1D, true)]);
    }

    #[test]
    fn hooked_keys_keep_their_place_among_messages() {
        let fixture = Fixture::new(Verdict::Consumed);
        let tab = |pressed| Stroke {
            key: VK_TAB,
            scancode: 0x0F,
            extended: false,
            alt: true,
            pressed,
        };
        fixture.post(WM_SYSKEYDOWN, VK_MENU, 0x38, ALT);
        let time = next_key_message(fixture.window.hwnd()).unwrap().time;
        let queue = &fixture.capture.window.queue;
        // Windows gives posted messages first, so the loop hears of Tab before Alt.
        queue.push(time.wrapping_add(1), tab(true));
        queue.push(time.wrapping_add(2), tab(false));
        assert_eq!(fixture.pump(), []);
        assert_eq!(fixture.sent(), [(0x38, true), (0x0F, true), (0x0F, false)]);

        queue.push(time.wrapping_sub(5), tab(true));
        fixture.post(WM_KEYDOWN, VK_A, 0x10, 0);
        fixture.pump();
        assert_eq!(fixture.sent(), [(0x0F, true), (0x10, true)]);
    }

    #[test]
    fn a_panic_lets_the_key_through() {
        let window = TestWindow::new(WS_OVERLAPPEDWINDOW);
        let _capture = Capture::install(window.hwnd(), |_| panic!("expected by the test")).unwrap();
        post(&window, WM_KEYDOWN, VK_TAB, 0x0F, 0);
        assert_eq!(window.pump()[0].message, WM_KEYDOWN);
    }

    #[test]
    fn dropping_the_capture_gives_the_keyboard_back() {
        let fixture = Fixture::new(Verdict::Consumed);
        fixture.capture.grab_system_keys(true);
        fixture.capture.grab_system_keys(true);
        fixture.capture.grab_system_keys(false);
        fixture.capture.grab_system_keys(true);
        assert!(fixture.capture.window.is_grabbing.get());
        let Fixture { window, capture, keys } = fixture;
        drop(capture);
        assert!(CAPTURES.with_borrow(Option::is_none));
        post(&window, WM_KEYDOWN, VK_TAB, 0x0F, 0);
        assert_eq!(window.pump()[0].message, WM_KEYDOWN);
        assert!(keys.take().is_empty());
    }

    #[test]
    fn two_windows_do_not_mix_and_may_close_first() {
        let first = Fixture::new(Verdict::Consumed);
        let second = Fixture::new(Verdict::Consumed);
        first.post(WM_KEYDOWN, VK_A, 0x10, 0);
        first.pump();
        assert_eq!((first.sent().len(), second.sent().len()), (1, 0));
        let Fixture { window, capture, .. } = first;
        drop(window);
        drop(capture);
        second.post(WM_KEYDOWN, VK_A, 0x10, 0);
        second.pump();
        assert_eq!(second.sent().len(), 1);
    }

    #[test]
    fn a_window_of_nobody_is_an_error() {
        assert!(Capture::install(0, |_| Verdict::Consumed).is_err());
    }

    #[test]
    fn the_layout_has_a_language() {
        assert_ne!(layout() & 0xFFFF, 0);
    }
}
