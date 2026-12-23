//! Icons read at run time from this computer's own `mstsc`. None is copied into the repository.

/// Straight-alpha BGRA, top row first.
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    App,
    LogonSettings,
    ConnectionFile,
    DisplayConfig,
    Colors,
    Audio,
    Keyboard,
    LocalDevices,
    Performance,
    ServerAuth,
    Gateway,
    UserAuth,
    Warning,
    Error,
}

/// The icon at the size closest to `size` physical pixels. `None` when this Windows does not have it: the caller
/// draws its own.
pub fn load(_icon: Icon, _size: u32) -> Option<Bitmap> {
    todo!()
}
