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

/// Primary first, then left to right, top to bottom.
pub fn all() -> Vec<Monitor> {
    todo!()
}

pub fn of_window(_hwnd: isize) -> Option<Monitor> {
    todo!()
}
