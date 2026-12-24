//! No icon of Windows here: the caller draws its own.

pub use crate::icon::{Bitmap, Icon};

pub fn load(_: Icon, _: u32) -> Option<Bitmap> {
    None
}
