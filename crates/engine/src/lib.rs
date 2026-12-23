//! One remote session over `ironrdp-client`. No interface code, and no IronRDP type in the public API.

mod config;
mod frame;
mod session;

pub use config::{Desktop, DesktopMonitor, GatewaySignIn, Request, RequestError, SignIn};
pub use frame::{Framebuffer, Rect, TILE};
pub use session::{
    CertificateInfo, CertificateReply, Event, Events, Failure, FailureKind, MouseButton, Pointer, Session,
};
