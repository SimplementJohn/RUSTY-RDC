//! One terminal on another computer over SSH: the connection, and what its screen holds. No interface code, and no
//! type of the SSH and terminal libraries in the public API.

mod failure;
mod files;
mod keys;
mod measure;
mod own;
mod screen;
mod session;
mod sign_in;
mod terminal;

pub use failure::{Failure, FailureKind};
pub use files::{Entry, FileError, FileErrorKind, Files, Folder, Progress, RemotePath, Stop, Transfer};
pub use keys::{Held, encode_key};
pub use measure::{Measure, Traffic};
pub use own::OwnKeys;
pub use screen::{Color, Cursor, CursorShape, Row, Screen, Span, Style};
pub use session::{Event, Events, HostKey, Passphrase, Question, Questions, Request, Session, SignIn};
pub use terminal::{Button, Modes, Palette, Select, Size, Terminal, paste_needs_care};

/// Where servers listen unless told otherwise.
pub const PORT: u16 = 22;

/// `host`, `host:port`, `[address]:port` or an IPv6 address alone. `None` when there is no host, or no such port.
pub fn split_address(address: &str) -> Option<(&str, u16)> {
    let address = address.trim();
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        (host, rest.strip_prefix(':'))
    } else {
        match address.split_once(':') {
            // More than one colon: an IPv6 address without a port.
            Some((host, port)) if !port.contains(':') => (host, Some(port)),
            _ => (address, None),
        }
    };
    let port = match port {
        Some(port) => port.parse().ok().filter(|port| *port != 0)?,
        None => PORT,
    };
    let invalid = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '@');
    (!host.is_empty() && !host.contains(invalid)).then_some((host, port))
}

/// Always with its port.
pub fn join_address(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

#[cfg(test)]
mod tests;
