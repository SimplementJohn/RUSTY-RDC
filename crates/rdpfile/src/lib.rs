//! `.rdp` files: a lossless document, and the typed settings the UI edits.
//!
//! No password ever goes through this crate: [`Document`] never keeps the secret keys.

mod document;
mod groups;
mod import;
mod servers;
mod settings;
pub mod store;

pub use document::{Document, ParseError, Value};
pub use groups::{Group, Member};
pub use import::{Import, ImportError, import};
pub use servers::{Logo, Protocol, Server, SshSignIn, tags, without_our_keys};
pub use settings::{
    AudioCapture, AudioPlayback, AudioQuality, Authentication, ColorDepth, ConnectionSpeed, DisplaySize, Drives,
    Experience, Gateway, GatewayLogon, GatewayUsage, KeyboardHook, Settings,
};
pub use store::{Store, StoreError};
