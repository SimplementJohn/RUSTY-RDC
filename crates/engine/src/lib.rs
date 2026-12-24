//! One remote session over `ironrdp-client`. No interface code, and no IronRDP type in the public API.

mod certificate;
mod config;
mod connection;
mod devices;
mod failure;
mod frame;
mod input;
mod link;
mod network;
mod route;
mod session;
mod stats;
mod worker;

pub use config::{Desktop, DesktopMonitor, GatewaySignIn, Request, RequestError, SignIn};
pub use frame::{Framebuffer, Rect, TILE, Tile};
pub use session::{
    CertificateInfo, CertificateReply, Event, Events, Failure, FailureKind, MouseButton, Pointer, Session,
};
pub use stats::{Measures, Ping, Sample, Traffic, Video};
