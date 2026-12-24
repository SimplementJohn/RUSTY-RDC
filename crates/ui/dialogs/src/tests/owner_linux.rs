use std::sync::atomic::{AtomicIsize, Ordering};

use crate::native;

/// Only a number: the tests have no X server.
pub struct Owner(isize);

impl Owner {
    pub fn new() -> Self {
        static NEXT: AtomicIsize = AtomicIsize::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub fn hwnd(&self) -> isize {
        self.0
    }

    pub fn enabled(&self) -> bool {
        !native::is_waiting(self.0)
    }
}
