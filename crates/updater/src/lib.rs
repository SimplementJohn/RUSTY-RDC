//! Updates from the project's GitHub releases.
//!
//! Every function blocks: call them from a background thread. Nothing is installed unless it carries a signature
//! made with the release key, whose public half is compiled in. A build without that key only reports new versions.

mod install;
mod release;
mod signature;

pub use install::{Paths, clean_up, install, restart};
pub use release::{Release, check, download};

pub const REPOSITORY_URL: &str = "https://github.com/SimplementJohn/RUSTY-RDC";

/// The Buy Me a Coffee page. `None` until there is one: the GitHub tab then greys the link out.
pub const DONATION_URL: Option<&str> = None;

/// Base64 of the raw 32-byte Ed25519 public key.
const PUBLIC_KEY: Option<&str> = option_env!("RUSTY_RDC_UPDATE_PUBLIC_KEY");

/// Whether this build can install updates, or only point at them.
pub fn can_install() -> bool {
    PUBLIC_KEY.is_some_and(|key| !key.is_empty())
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("GitHub cannot be reached: {0}")]
    Network(#[from] reqwest::Error),
    #[error("GitHub answered something unexpected: {0}")]
    Feed(String),
    #[error("the update is not signed by this project")]
    Signature,
    #[error("this build has no update key")]
    NoKey,
    #[error("the program's folder cannot be changed: {0}")]
    Install(#[from] std::io::Error),
}
