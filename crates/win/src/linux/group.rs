//! Several windows inside another. Not on Linux yet: the window manager puts frames around windows and orders them.
//! With [`WORKS`] false nothing offers it, and the other functions are never called.

use std::rc::Rc;

/// Whether this system can do it.
pub const WORKS: bool = false;

/// Left, top, width and height, in physical pixels.
pub type Area = (i32, i32, i32, i32);

/// Each window and its place inside the host, for a host of this size.
pub type Arrange = Rc<dyn Fn((i32, i32)) -> Vec<(isize, Area)>>;

pub fn set(_: isize, _: Arrange) {}
pub fn join(_: isize, _: isize) {}
pub fn leave(_: isize) {}
pub fn is_in(_: isize, _: isize) -> bool {
    false
}
pub fn show(_: isize) {}
pub fn light(_: isize, _: bool) {}
pub fn is_held() -> bool {
    false
}
