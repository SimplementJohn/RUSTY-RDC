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
