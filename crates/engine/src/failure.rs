//! What ended a session, from the library's errors to a [`Failure`] the interface can explain.

use std::error::Error;
use std::io;

use ironrdp::connector::sspi::ErrorKind as SspiErrorKind;
use ironrdp::connector::{ConnectorError, ConnectorErrorKind, sspi};
use ironrdp::mstsgu::GwErrorKind;
use ironrdp::pdu::rdp::server_error_info::{ErrorInfo, ProtocolIndependentCode};
use ironrdp::session::{GracefulDisconnectReason, SessionError};
use ironrdp_client::rdp::ConnectionTimeout;

use crate::{Failure, FailureKind};

/// The NTSTATUS a server answers when the account itself is the problem: asking again makes sense.
const SIGN_IN_STATUSES: &[u32] = &[
    0xC000_0064, // No such user.
    0xC000_006A, // Wrong password.
    0xC000_006D, // Logon failure.
    0xC000_006E, // Account restriction.
    0xC000_006F, // Outside the allowed hours.
    0xC000_0070, // Workstation not allowed.
    0xC000_0071, // Password expired.
    0xC000_0072, // Account disabled.
    0xC000_015B, // Logon type not granted.
    0xC000_0193, // Account expired.
    0xC000_0224, // Password must change.
    0xC000_0234, // Account locked out.
];

/// `getaddrinfo` found no such name: WSAHOST_NOT_FOUND, WSATRY_AGAIN, WSANO_DATA.
const NAME_NOT_FOUND: [i32; 3] = [11001, 11002, 11004];

impl Failure {
    pub(crate) fn new(kind: FailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

pub(crate) fn connection(error: &ConnectorError) -> Failure {
    Failure::new(connection_kind(error), error.report().to_string())
}

fn connection_kind(error: &ConnectorError) -> FailureKind {
    if causes(error).any(|cause| cause.is::<ironrdp_error::Error<GwErrorKind>>()) {
        return FailureKind::Gateway;
    }
    match error.kind() {
        ConnectorErrorKind::AccessDenied => FailureKind::SignIn,
        ConnectorErrorKind::Credssp(error) if is_sign_in(error) => FailureKind::SignIn,
        _ => transport(error).unwrap_or(FailureKind::Protocol),
    }
}

fn is_sign_in(error: &sspi::Error) -> bool {
    match error.nstatus {
        Some(status) => SIGN_IN_STATUSES.contains(&status.0),
        None => matches!(
            error.error_type,
            SspiErrorKind::LogonDenied | SspiErrorKind::NoCredentials | SspiErrorKind::UnknownCredentials
        ),
    }
}

/// The end of a session that had started. `None`: the user signed out or closed it.
pub(crate) fn termination(
    result: &Result<GracefulDisconnectReason, SessionError>,
    server: Option<ErrorInfo>,
) -> Option<Failure> {
    if let Some(info) = server {
        let kind = match info {
            ErrorInfo::ProtocolIndependentCode(
                ProtocolIndependentCode::LogoffByUser | ProtocolIndependentCode::RpcInitiatedDisconnectByuser,
            ) => return None,
            ErrorInfo::ProtocolIndependentCode(ProtocolIndependentCode::ServerFreshCredentialsRequired) => {
                FailureKind::SignIn
            }
            _ => FailureKind::ServerEnded,
        };
        return Some(Failure::new(kind, info.description()));
    }
    match result {
        Ok(GracefulDisconnectReason::UserInitiated) => None,
        Ok(reason) => Some(Failure::new(FailureKind::ServerEnded, reason.description())),
        Err(error) => Some(Failure::new(
            transport(error).unwrap_or(FailureKind::Protocol),
            error.report().to_string(),
        )),
    }
}

/// `None`: the network is not to blame.
fn transport(error: &(dyn Error + 'static)) -> Option<FailureKind> {
    causes(error).find_map(|cause| {
        if cause.is::<ConnectionTimeout>() || cause.is::<tokio::time::error::Elapsed>() {
            return Some(FailureKind::Unreachable);
        }
        let error = cause.downcast_ref::<io::Error>()?;
        if error.raw_os_error().is_some_and(|code| NAME_NOT_FOUND.contains(&code)) {
            return Some(FailureKind::Unknown);
        }
        // These two wrap errors that may not come from the network: the next cause tells.
        (!matches!(error.kind(), io::ErrorKind::InvalidData | io::ErrorKind::Other)).then_some(FailureKind::Unreachable)
    })
}

/// The error and what caused it, also inside the I/O errors, which hide what they wrap.
fn causes<'a>(error: &'a (dyn Error + 'static)) -> impl Iterator<Item = &'a (dyn Error + 'static)> {
    std::iter::successors(Some(error), |&error| {
        match error.downcast_ref::<io::Error>().and_then(io::Error::get_ref) {
            Some(inner) => Some(inner),
            None => error.source(),
        }
    })
}

#[cfg(test)]
mod tests {
    use ironrdp::connector::ConnectorErrorExt as _;
    use ironrdp::connector::sspi::credssp::NStatusCode;

    use super::*;

    fn credssp(error_type: SspiErrorKind, status: Option<u32>) -> FailureKind {
        let error = sspi::Error {
            error_type,
            description: "refused".into(),
            nstatus: status.map(NStatusCode),
        };
        connection_kind(&ConnectorError::new("CredSSP", ConnectorErrorKind::Credssp(error)))
    }

    #[test]
    fn a_refused_account_is_a_sign_in_failure() {
        assert_eq!(
            credssp(SspiErrorKind::InvalidToken, Some(0xC000_006D)),
            FailureKind::SignIn
        );
        assert_eq!(credssp(SspiErrorKind::LogonDenied, None), FailureKind::SignIn);
        assert_eq!(
            connection_kind(&ConnectorError::new("denied", ConnectorErrorKind::AccessDenied)),
            FailureKind::SignIn
        );
    }

    #[test]
    fn another_credssp_error_does_not_ask_for_the_password_again() {
        assert_eq!(credssp(SspiErrorKind::InternalError, None), FailureKind::Protocol);
        // STATUS_NO_LOGON_SERVERS
        assert_eq!(
            credssp(SspiErrorKind::InvalidToken, Some(0xC000_005E)),
            FailureKind::Protocol
        );
    }

    #[test]
    fn network_errors_tell_an_unknown_name_from_a_silent_server() {
        let kind = |error| connection_kind(&ConnectorError::custom("connect", error));
        assert_eq!(kind(io::Error::from_raw_os_error(11001)), FailureKind::Unknown);
        assert_eq!(
            kind(io::Error::from(io::ErrorKind::ConnectionRefused)),
            FailureKind::Unreachable
        );
        let wrapped = io::Error::other(io::Error::from(io::ErrorKind::ConnectionReset));
        assert_eq!(kind(wrapped), FailureKind::Unreachable);
        assert_eq!(kind(io::Error::other("bad state")), FailureKind::Protocol);
    }

    #[test]
    fn a_gateway_error_wins_over_its_cause() {
        let gateway = ironrdp_error::Error::new("connect", GwErrorKind::Connect)
            .with_source(io::Error::from(io::ErrorKind::ConnectionRefused));
        assert_eq!(
            connection_kind(&ConnectorError::custom("GW connect", gateway)),
            FailureKind::Gateway
        );
    }

    #[test]
    fn signing_out_is_not_a_failure() {
        let end = |code| {
            termination(
                &Ok(GracefulDisconnectReason::ServerInitiated),
                Some(ErrorInfo::ProtocolIndependentCode(code)),
            )
            .map(|failure| failure.kind)
        };
        assert_eq!(end(ProtocolIndependentCode::LogoffByUser), None);
        assert_eq!(
            end(ProtocolIndependentCode::DisconnectedByOtherconnection),
            Some(FailureKind::ServerEnded)
        );
        assert!(termination(&Ok(GracefulDisconnectReason::UserInitiated), None).is_none());
    }
}
