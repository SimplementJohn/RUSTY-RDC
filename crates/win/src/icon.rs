/// Straight-alpha BGRA, top row first.
#[derive(Clone, Debug)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// The logo, from the resources of the running program. Examples and tests have none.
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
