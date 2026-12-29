//! HyperGlass is only on Windows.

/// Percents, as Rusty Files has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glass {
    pub frost: u8,
    pub tint: u8,
    pub refraction: u8,
    pub saturation: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    Starting,
    Running,
    Failed,
}

pub fn state(_: isize) -> State {
    State::Off
}

pub fn is_attached(_: isize, _: bool) -> bool {
    false
}

pub fn set_look(_: Glass) {}

pub fn attach(_: isize, _: bool, _: Glass) -> bool {
    false
}

pub fn detach(_: isize) {}

pub fn tidy() -> Option<String> {
    None
}
