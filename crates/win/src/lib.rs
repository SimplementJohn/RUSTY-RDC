//! Every call to the system the interface needs, behind safe functions: Win32, and on Linux the X server, which
//! XWayland also is, with the desktop's own services. Both have the same functions.

mod icon;
mod key;
mod monitor;

pub mod i18n;

#[cfg(windows)]
pub mod dialogs;
#[cfg(windows)]
pub mod drives;
#[cfg(windows)]
pub mod foreground;
#[cfg(windows)]
pub mod glass;
#[cfg(windows)]
pub mod group;
#[cfg(windows)]
pub mod icons;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
pub mod keyboard;
#[cfg(windows)]
pub mod locale;
#[cfg(windows)]
pub mod monitors;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod process;
#[cfg(windows)]
pub mod registry;
#[cfg(windows)]
pub mod single_instance;
#[cfg(windows)]
pub mod window;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "linux")]
pub use ashpd::Error;
#[cfg(target_os = "linux")]
pub type Result<T> = std::result::Result<T, Error>;
#[cfg(windows)]
pub use windows::core::Result;

#[cfg(all(test, windows))]
mod test_window;
