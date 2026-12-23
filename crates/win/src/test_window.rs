//! A window that never shows, for tests.

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
            RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_DWMNCRENDERINGCHANGED, WNDCLASSW,
        },
    },
    core::w,
};

pub struct TestWindow(HWND);

impl TestWindow {
    pub fn new(style: WINDOW_STYLE) -> Self {
        unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            // SAFETY: forwards the message as received.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }

        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("RustyRdcTest"),
            ..Default::default()
        };
        // SAFETY: the class name and procedure live as long as the process. Registering twice only fails.
        let hwnd = unsafe {
            RegisterClassW(&class);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class.lpszClassName,
                w!("RustyRDC test"),
                style,
                20,
                20,
                500,
                400,
                None,
                None,
                None,
                None,
            )
        };
        Self(hwnd.unwrap())
    }

    pub fn hwnd(&self) -> isize {
        self.0.0 as isize
    }

    /// Runs the queued messages as GPUI's loop does, and returns those it got to handle, but for the one Windows posts
    /// to every new window.
    pub fn pump(&self) -> Vec<MSG> {
        let mut seen = Vec::new();
        let mut message = MSG::default();
        // SAFETY: plain message loop on the window's thread.
        unsafe {
            while PeekMessageW(&mut message, Some(self.0), 0, 0, PM_REMOVE).as_bool() {
                if message.message != WM_DWMNCRENDERINGCHANGED {
                    seen.push(message);
                }
                _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        seen
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: created by this thread. It may be destroyed already.
        _ = unsafe { DestroyWindow(self.0) };
    }
}
