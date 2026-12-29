//! Why a session did not start, or stopped.

use std::io;

/// `getaddrinfo` found no such name: WSAHOST_NOT_FOUND, WSATRY_AGAIN, WSANO_DATA.
const NAME_NOT_FOUND: [i32; 3] = [11001, 11002, 11004];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    /// Name not found.
    Unknown,
    /// No answer, or refused.
    Unreachable,
    /// The user did not accept the key of the server.
    HostKey,
    /// Wrong user name or password. The caller asks again.
    SignIn,
    /// The server does not accept the key of the user, or those of the agent.
    KeyRefused,
    /// The file of the key cannot be read, or is no private key.
    KeyFile,
    /// The key has a passphrase, and it is missing or wrong. The caller asks for it.
    KeyLocked,
    /// No agent runs, or it holds no key.
    Agent,
    /// No key of the user signs in there, or there is none. The caller asks for something else.
    NoKey,
    /// The connection stopped after it had worked.
    Lost,
    /// Among others, a server that only knows methods too old to be safe.
    Protocol,
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub kind: FailureKind,
    /// For the details section and the log. Never a secret, nor what the terminal shows.
    pub detail: String,
}

impl Failure {
    pub(crate) fn new(kind: FailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    pub(crate) fn resolve(error: &io::Error) -> Self {
        let unknown = error.raw_os_error().is_none_or(|code| NAME_NOT_FOUND.contains(&code));
        let kind = if unknown {
            FailureKind::Unknown
        } else {
            FailureKind::Unreachable
        };
        Self::new(kind, error.to_string())
    }
}

impl From<russh::Error> for Failure {
    fn from(error: russh::Error) -> Self {
        let kind = match &error {
            russh::Error::IO(_)
            | russh::Error::HUP
            | russh::Error::Disconnect
            | russh::Error::ConnectionTimeout
            | russh::Error::KeepaliveTimeout
            | russh::Error::SendError
            | russh::Error::RecvError => FailureKind::Lost,
            russh::Error::UnknownKey => FailureKind::HostKey,
            _ => FailureKind::Protocol,
        };
        Self::new(kind, error.to_string())
    }
}
