//! Certificates Windows does not trust: refused, accepted, or shown to the user, as the settings say.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ironrdp_client::config::Destination;
use rdpfile::Authentication;
use sha2::{Digest as _, Sha256};
use tokio::sync::{mpsc, oneshot, watch};
use x509_cert::Certificate;
use x509_cert::der::Decode as _;
use x509_cert::name::Name;

use crate::link::Link;
use crate::route::Route;
use crate::{CertificateInfo, CertificateReply, Event};

type Fingerprint = [u8; 32];

/// The decisions of one session. They are forgotten with it.
pub(crate) struct Trust {
    policy: Authentication,
    server: Destination,
    gateway: Option<String>,
    events: mpsc::UnboundedSender<Event>,
    /// Closed when a certificate is refused: neither the gateway nor a new attempt is worth trying.
    link: Arc<Link>,
    /// Held while the user reads, so that a second channel with the same certificate waits for the same answer.
    prompt: Mutex<()>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The gateway's certificate says nothing about the server's, hence the flag.
    answers: Vec<(bool, Fingerprint, CertificateReply)>,
    asking: bool,
    accepted: bool,
}

impl Trust {
    pub(crate) fn new(
        policy: Authentication,
        route: &Route,
        events: mpsc::UnboundedSender<Event>,
        link: Arc<Link>,
    ) -> Self {
        Self {
            policy,
            server: route.server.clone(),
            gateway: route.gateway.as_ref().map(|gateway| gateway.endpoint.clone()),
            events,
            link,
            prompt: Mutex::default(),
            state: Mutex::default(),
        }
    }

    /// The TLS handshake waits for this answer, on its own thread.
    pub(crate) fn decide(&self, der: &[u8], endpoint: &str, reason: &str) -> bool {
        let fingerprint: Fingerprint = Sha256::digest(der).into();
        let gateway = self.gateway.as_deref() == Some(endpoint) && endpoint != self.server.to_string();
        let reply = match self.policy {
            Authentication::ConnectWithoutWarning => {
                log::warn!("connecting to a server that could not be verified: {reason}");
                CertificateReply::Accept
            }
            Authentication::DoNotConnect => CertificateReply::Reject,
            Authentication::Warn => match self.answer(gateway, &fingerprint) {
                Some(reply) => reply,
                // The runtime moves its other tasks away from this thread while the user reads.
                None => tokio::task::block_in_place(|| {
                    let _one_at_a_time = self.prompt.lock().unwrap_or_else(PoisonError::into_inner);
                    self.answer(gateway, &fingerprint)
                        .unwrap_or_else(|| self.ask(der, &fingerprint, endpoint, gateway, reason))
                }),
            },
        };
        self.remember(gateway, fingerprint, reply);
        reply == CertificateReply::Accept
    }

    pub(crate) fn rejected(&self) -> bool {
        let rejected = |answer: &(_, _, CertificateReply)| answer.2 == CertificateReply::Reject;
        self.state().answers.iter().any(rejected)
    }

    pub(crate) fn asking(&self) -> bool {
        self.state().asking
    }

    /// Whether the user was asked and said yes.
    pub(crate) fn accepted(&self) -> bool {
        self.state().accepted
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answer(&self, gateway: bool, fingerprint: &Fingerprint) -> Option<CertificateReply> {
        let state = self.state();
        let known = state
            .answers
            .iter()
            .find(|answer| answer.0 == gateway && answer.1 == *fingerprint)?;
        Some(known.2)
    }

    fn remember(&self, gateway: bool, fingerprint: Fingerprint, reply: CertificateReply) {
        if self.answer(gateway, &fingerprint).is_none() {
            self.state().answers.push((gateway, fingerprint, reply));
        }
        if reply == CertificateReply::Reject {
            self.link.close();
        }
    }

    fn ask(
        &self,
        der: &[u8],
        fingerprint: &Fingerprint,
        endpoint: &str,
        gateway: bool,
        reason: &str,
    ) -> CertificateReply {
        let Some(info) = describe(der, fingerprint, endpoint, gateway, reason) else {
            log::error!("the certificate of the server cannot be read: refused");
            return CertificateReply::Reject;
        };
        let (reply, answer) = oneshot::channel();
        self.state().asking = true;
        // A lost event drops `reply`, which refuses.
        let _ = self.events.send(Event::Certificate { info, reply });
        let reply = wait(answer, self.link.closing());

        let mut state = self.state();
        state.asking = false;
        state.accepted |= reply == CertificateReply::Accept;
        reply
    }
}

/// No answer is a refusal: a window closed without choosing, or a session closed meanwhile.
fn wait(answer: oneshot::Receiver<CertificateReply>, mut closing: watch::Receiver<bool>) -> CertificateReply {
    tokio::runtime::Handle::current().block_on(async {
        tokio::select! {
            biased;
            _ = closing.wait_for(|closing| *closing) => CertificateReply::Reject,
            reply = answer => reply.unwrap_or(CertificateReply::Reject),
        }
    })
}

fn describe(
    der: &[u8],
    fingerprint: &Fingerprint,
    endpoint: &str,
    gateway: bool,
    reason: &str,
) -> Option<CertificateInfo> {
    let certificate = Certificate::from_der(der).ok()?;
    let certificate = certificate.tbs_certificate();
    Some(CertificateInfo {
        host: endpoint.to_owned(),
        subject: display_name(certificate.subject()),
        issuer: display_name(certificate.issuer()),
        fingerprint: fingerprint.iter().map(|byte| format!("{byte:02X}")).collect(),
        reason: reason.to_owned(),
        gateway,
    })
}

fn display_name(name: &Name) -> String {
    match name.common_name() {
        Ok(Some(common_name)) => common_name.value().into_owned(),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests;
