//! `.rdp` files: a lossless document, and the typed settings the UI edits.
//!
//! No password ever goes through this crate: [`Document`] never keeps the secret keys.

mod document;
mod settings;
pub mod store;

pub use document::{Document, ParseError, Value};
pub use settings::{
    AudioCapture, AudioPlayback, AudioQuality, Authentication, ColorDepth, ConnectionSpeed, DisplaySize, Drives,
    Experience, Gateway, GatewayLogon, GatewayUsage, KeyboardHook, Settings,
};
pub use store::{Store, StoreError};
