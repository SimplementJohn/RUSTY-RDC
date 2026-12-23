//! Saved sign-ins, in the Windows Credential Manager and nowhere else.
//!
//! Ours are generic credentials named `RustyRDC/<host>`. mstsc saves `TERMSRV/<host>` domain credentials, whose
//! password Windows gives to no application: we read their user name only, and never change them.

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

#[derive(Debug, thiserror::Error)]
#[error("Credential Manager: {0}")]
pub struct Error(#[from] pub windows::core::Error);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Server,
    Gateway,
}

/// `host` may carry a port, which is ignored. Case does not matter.
pub fn load(_kind: Kind, _host: &str) -> Result<Option<Saved>, Error> {
    todo!()
}

pub fn save(_kind: Kind, _host: &str, _username: &str, _password: &str) -> Result<(), Error> {
    todo!()
}

/// Succeeds when nothing was saved.
pub fn delete(_kind: Kind, _host: &str) -> Result<(), Error> {
    todo!()
}

/// User name of the sign-in mstsc saved for this host, if any.
pub fn mstsc_username(_host: &str) -> Option<String> {
    todo!()
}
