use std::sync::atomic::{AtomicUsize, Ordering};

use rdpfile::Settings;
use zeroize::Zeroizing;

use super::*;
use crate::{Desktop, Request, SignIn};

const SERVER: &str = "srv.example:3389";
const GATEWAY: &str = "gateway.example";

fn certificate(name: &str) -> Vec<u8> {
    let certificate = rcgen::generate_simple_self_signed(vec![name.into()]).unwrap();
    certificate.cert.der().to_vec()
}

fn route() -> Route {
    let mut settings = Settings {
        address: "srv.example".into(),
        ..Settings::default()
    };
    settings.gateway.usage = rdpfile::GatewayUsage::Use { bypass_local: true };
    settings.gateway.host = GATEWAY.into();
    Route::new(&Request {
        settings,
        document: rdpfile::Document::default(),
        sign_in: Some(SignIn {
            username: "demo".into(),
            password: Zeroizing::new("demo-only".into()),
        }),
        gateway_sign_in: None,
        desktop: Desktop::Single {
            width: 800,
            height: 600,
            scale: 100,
        },
        admin: false,
        public: false,
        restricted_admin: false,
        remote_guard: false,
        udp: true,
    })
    .unwrap()
}

/// A user who gives the same answer to every question. `None`: closes the window without choosing.
struct Fixture {
    runtime: tokio::runtime::Runtime,
    trust: Trust,
    questions: Arc<AtomicUsize>,
    last: Arc<Mutex<Option<CertificateInfo>>>,
}

impl Fixture {
    fn new(policy: Authentication, answer: Option<CertificateReply>) -> Self {
        let (events, mut receiver) = mpsc::unbounded_channel();
        let (questions, last) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(None)));
        std::thread::spawn({
            let (questions, last) = (questions.clone(), last.clone());
            move || {
                while let Some(Event::Certificate { info, reply }) = receiver.blocking_recv() {
                    questions.fetch_add(1, Ordering::SeqCst);
                    *last.lock().unwrap() = Some(info);
                    if let Some(answer) = answer {
                        let _ = reply.send(answer);
                    }
                }
            }
        });
        Self {
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .unwrap(),
            trust: Trust::new(policy, &route(), events, Arc::new(Link::new())),
            questions,
            last,
        }
    }

    fn decide(&self, der: &[u8], endpoint: &str) -> bool {
        self.runtime
            .block_on(async { self.trust.decide(der, endpoint, "unknown issuer") })
    }

    fn questions(&self) -> usize {
        self.questions.load(Ordering::SeqCst)
    }
}

#[test]
fn an_accepted_certificate_is_not_asked_again_but_another_one_is() {
    let user = Fixture::new(Authentication::Warn, Some(CertificateReply::Accept));
    let (first, second) = (certificate("srv.example"), certificate("srv.example"));

    assert!(user.decide(&first, SERVER));
    assert!(user.decide(&first, SERVER));
    assert_eq!(user.questions(), 1);
    assert!(user.decide(&second, SERVER));
    assert_eq!(user.questions(), 2);
    assert!(!user.trust.rejected());
}

#[test]
fn accepting_the_gateway_does_not_accept_the_server() {
    let user = Fixture::new(Authentication::Warn, Some(CertificateReply::Accept));
    let der = certificate("both.example");

    assert!(user.decide(&der, GATEWAY));
    assert!(user.last.lock().unwrap().as_ref().unwrap().gateway);
    assert!(user.decide(&der, SERVER));
    assert_eq!(user.questions(), 2);
    assert!(!user.last.lock().unwrap().as_ref().unwrap().gateway);
}

#[test]
fn a_refusal_or_no_answer_closes_the_session() {
    for answer in [Some(CertificateReply::Reject), None] {
        let user = Fixture::new(Authentication::Warn, answer);
        assert!(!user.decide(&certificate("srv.example"), SERVER));
        assert!(user.trust.rejected());
        assert!(user.trust.link.is_closing());
        assert!(!user.trust.asking());
    }
}

#[test]
fn closing_the_session_ends_the_question() {
    let (events, mut receiver) = mpsc::unbounded_channel();
    let link = Arc::new(Link::new());
    let trust = Trust::new(Authentication::Warn, &route(), events, link.clone());
    let closer = std::thread::spawn(move || {
        let question = receiver.blocking_recv();
        link.close();
        // Kept until then: the answer must come from the closing.
        drop(question);
    });

    let runtime = tokio::runtime::Runtime::new().unwrap();
    assert!(!runtime.block_on(async { trust.decide(&certificate("srv.example"), SERVER, "unknown issuer") }));
    closer.join().unwrap();
}

#[test]
fn the_other_policies_never_ask() {
    let strict = Fixture::new(Authentication::DoNotConnect, Some(CertificateReply::Accept));
    assert!(!strict.decide(&certificate("srv.example"), SERVER));
    assert!(strict.trust.rejected());
    assert_eq!(strict.questions(), 0);

    let open = Fixture::new(Authentication::ConnectWithoutWarning, Some(CertificateReply::Reject));
    assert!(open.decide(&certificate("srv.example"), SERVER));
    assert_eq!(open.questions(), 0);
}

#[test]
fn what_cannot_be_shown_is_refused() {
    let user = Fixture::new(Authentication::Warn, Some(CertificateReply::Accept));
    assert!(!user.decide(b"not a certificate", SERVER));
    assert_eq!(user.questions(), 0);
}

#[test]
fn the_question_describes_the_certificate() {
    let mut parameters = rcgen::CertificateParams::new(vec!["srv.example".into()]).unwrap();
    parameters.distinguished_name = rcgen::DistinguishedName::new();
    parameters
        .distinguished_name
        .push(rcgen::DnType::OrganizationName, "Example");
    parameters
        .distinguished_name
        .push(rcgen::DnType::CommonName, "srv.example");
    let key = rcgen::KeyPair::generate().unwrap();
    let der = parameters.self_signed(&key).unwrap().der().to_vec();

    let user = Fixture::new(Authentication::Warn, Some(CertificateReply::Accept));
    assert!(user.decide(&der, SERVER));
    let info = user.last.lock().unwrap().take().unwrap();
    assert_eq!(info.host, SERVER);
    assert_eq!(info.subject, "srv.example");
    assert_eq!(info.issuer, "srv.example");
    assert_eq!(info.reason, "unknown issuer");
    assert_eq!(info.fingerprint.len(), 64);
    assert!(info.fingerprint.chars().all(|c| matches!(c, '0'..='9' | 'A'..='F')));
}
