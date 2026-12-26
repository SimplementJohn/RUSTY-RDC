//! HyperGlass is only on Windows.

/// Percents, as Rusty Files has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glass {
    pub frost: u8,
    pub tint: u8,
    pub refraction: u8,
    pub saturation: u8,
}

pub fn attach(_: isize, _: bool, _: Glass) -> bool {
    false
}

pub fn detach(_: isize) {}

pub fn tidy() -> bool {
    true
}
