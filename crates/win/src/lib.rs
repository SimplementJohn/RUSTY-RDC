//! Every Win32 call the interface needs, behind safe functions.

pub mod dialogs;
pub mod drives;
pub mod icons;
pub mod keyboard;
pub mod locale;
pub mod monitors;
pub mod registry;
pub mod window;

#[cfg(test)]
mod test_window;
