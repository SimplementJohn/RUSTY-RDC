//! A session that shares the screen with others is a part of their window.

use std::rc::Rc;

use gpui_kit::App;

#[derive(Clone)]
pub struct Part {
    /// The window of all is in full screen.
    pub fullscreen: bool,
    /// Full screen and back, for all of them.
    pub toggle: Rc<dyn Fn(&mut App)>,
}
