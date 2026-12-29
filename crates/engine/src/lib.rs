//! One remote session over `ironrdp-client`. No interface code, and no IronRDP type in the public API.

mod certificate;
mod config;
mod connection;
#[cfg_attr(target_os = "linux", path = "devices_linux.rs")]
mod devices;
mod failure;
mod frame;
mod input;
mod link;
#[cfg_attr(target_os = "linux", path = "network_linux.rs")]
mod network;
mod route;
mod session;
mod stats;
mod worker;

pub use config::{Desktop, DesktopMonitor, GatewaySignIn, Request, RequestError, SignIn};
#[cfg(target_os = "linux")]
pub use connection::set_keyboard_layout;
pub use frame::{Framebuffer, Rect, TILE, Tile};
pub use session::{
    CertificateInfo, CertificateReply, Event, Events, Failure, FailureKind, MouseButton, Pointer, Session,
};
pub use stats::{Measures, Ping, Sample, Traffic, Video};
