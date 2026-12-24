use windows::{
    Win32::{
        Foundation::HWND,
        UI::{
            Input::KeyboardAndMouse::IsWindowEnabled,
            WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP},
        },
    },
    core::w,
};

/// A real, invisible window: the dialogs disable it.
pub struct Owner(HWND);

impl Owner {
    pub fn new() -> Self {
        let style = (WINDOW_EX_STYLE::default(), WS_POPUP);
        // SAFETY: a plain system class, without parameter.
        let window = unsafe {
            CreateWindowExW(
                style.0,
                w!("STATIC"),
                None,
                style.1,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        };
        Self(window.unwrap())
    }

    pub fn hwnd(&self) -> isize {
        self.0.0 as isize
    }

    pub fn enabled(&self) -> bool {
        // SAFETY: the window lives as long as `self`.
        unsafe { IsWindowEnabled(self.0) }.as_bool()
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: created by this thread, and not used any more.
        _ = unsafe { DestroyWindow(self.0) };
    }
}
