use rdpfile::{Document, Settings};
use zeroize::Zeroizing;

/// `username` may be `DOMAIN\user`, `user@domain` or a bare name.
#[derive(Clone)]
pub struct SignIn {
    pub username: String,
    pub password: Zeroizing<String>,
}

pub type GatewaySignIn = SignIn;

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIn")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

/// Physical pixels, relative to the primary monitor's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopMonitor {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    pub scale: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Desktop {
    Single {
        width: u16,
        height: u16,
        scale: u32,
    },
    /// Every monitor of a multi-monitor full screen session.
    Monitors(Vec<DesktopMonitor>),
}

/// Everything one connection needs.
#[derive(Clone, Debug)]
pub struct Request {
    pub settings: Settings,
    /// The opened file, for the keys [`Settings`] does not model (alternate shell, load balancing...).
    pub document: Document,
    /// `None` only with `restricted_admin` or `remote_guard`, which use the Windows session's sign-in.
    pub sign_in: Option<SignIn>,
    pub gateway_sign_in: Option<GatewaySignIn>,
    pub desktop: Desktop,
    /// `/admin`
    pub admin: bool,
    /// `/public`: nothing cached on disk.
    pub public: bool,
    pub restricted_admin: bool,
    pub remote_guard: bool,
    /// Offers UDP beside TCP, as mstsc does. Only without a gateway, and the session goes on over TCP where it fails.
    pub udp: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum RequestError {
    #[error("no computer name")]
    NoAddress,
    #[error("invalid computer name")]
    BadAddress,
    /// `enablerdsaadauth`: needs an Entra application registration this build does not have.
    #[error("web account sign-in is not configured")]
    WebAccountUnavailable,
    #[error("this sign-in mode is not supported: {0}")]
    Unsupported(&'static str),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}
