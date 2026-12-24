//! Every Win32 call the interface needs, behind safe functions.

pub mod dialogs;
pub mod drives;
pub mod foreground;
pub mod i18n;
pub mod icons;
pub mod install;
pub mod keyboard;
pub mod locale;
pub mod monitors;
pub mod overlay;
pub mod process;
pub mod registry;
pub mod single_instance;
pub mod window;

pub use windows::core::Result;

#[cfg(test)]
mod test_window;
