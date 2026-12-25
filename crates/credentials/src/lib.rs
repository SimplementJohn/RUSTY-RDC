//! Saved sign-ins, in the Windows Credential Manager, or on Linux in the keyring of the desktop, and nowhere else.
//!
//! Ours are named `RustyRDC/<host>`, `RustyRDC/saved/<id>` for a saved server, or
//! `RustyRDC/key/<id>` for the passphrase of its key. mstsc saves `TERMSRV/<host>` domain
//! credentials, whose password Windows gives to no application: we read their user name only, and never change them.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod keeper;

#[cfg(target_os = "linux")]
pub use keeper::never_ask;
pub use keeper::{Error, delete, load, mstsc_username, save};
use zeroize::Zeroizing;

pub struct Saved {
    pub username: String,
    pub password: Zeroizing<String>,
}

impl std::fmt::Debug for Saved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Saved")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Server,
    Gateway,
    /// Of a saved server: its id stands for the host. Two of them can be the same computer with two accounts.
    Saved,
    /// The passphrase of the key of a saved server, by its id. It never goes to the server, so it is no password of it.
    Key,
}

fn target(kind: Kind, host: &str) -> Option<String> {
    let host = normalise(host)?;
    Some(match kind {
        Kind::Server => format!("RustyRDC/{host}"),
        Kind::Gateway => format!("RustyRDC/gateway/{host}"),
        Kind::Saved => format!("RustyRDC/saved/{host}"),
        Kind::Key => format!("RustyRDC/key/{host}"),
    })
}

/// One spelling per host: lower case, no port, no IPv6 brackets. `None` when it cannot be a host.
fn normalise(host: &str) -> Option<String> {
    let host = host.trim();
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split_once(']')?.0
    } else {
        match host.split_once(':') {
            // More than one colon: an IPv6 address without a port.
            Some((name, port)) if !port.contains(':') => name,
            _ => host,
        }
    };
    // A slash would name a sign-in of the other kind, and Windows would cut the name at a NUL.
    let invalid = |c: char| matches!(c, '/' | '\\') || c.is_whitespace() || c.is_control();
    (!name.is_empty() && !name.contains(invalid)).then(|| name.to_lowercase())
}

#[cfg(test)]
mod tests;
