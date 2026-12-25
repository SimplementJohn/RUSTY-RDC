//! Whole sessions against a server on 127.0.0.1.

use std::time::{Duration, Instant};

use engine::{
    CertificateReply, Desktop, DesktopMonitor, Event, Events, Failure, FailureKind, MouseButton, Request, Session,
    SignIn,
};
use rdpfile::{AudioPlayback, Authentication, Document, Settings};
use test_server::{PASSWORD, Seen, TestServer, USERNAME};

const PATIENCE: Duration = Duration::from_secs(20);

/// No sound, no device and no clipboard: a test leaves the computer alone.
fn request(server: &TestServer) -> Request {
    Request {
        settings: Settings {
            address: server.address().to_string(),
            audio_playback: AudioPlayback::Never,
            printers: false,
            clipboard: false,
            smart_cards: false,
            webauthn: false,
            ..Settings::default()
        },
        document: Document::default(),
        sign_in: Some(SignIn {
            username: USERNAME.into(),
            password: PASSWORD.to_owned().into(),
        }),
        gateway_sign_in: None,
        desktop: Desktop::Single {
            width: 800,
            height: 600,
            scale: 100,
        },
        admin: false,
        public: true,
        restricted_admin: false,
        remote_guard: false,
        udp: true,
    }
}

struct Client {
    session: Session,
    events: Events,
    runtime: tokio::runtime::Runtime,
    certificates: usize,
}

impl Client {
    fn start(request: Request) -> Self {
        let (session, events) = Session::start(request).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        Self {
            session,
            events,
            runtime,
            certificates: 0,
        }
    }

    fn connected(server: &TestServer) -> Self {
        let mut client = Self::start(request(server));
        client.wait(|event| matches!(event, Event::Connected));
        client
    }

    fn next(&mut self) -> Option<Event> {
        self.runtime
            .block_on(async { tokio::time::timeout(PATIENCE, self.events.recv()).await })
            .expect("the session says nothing")
    }

    /// Accepts the certificates met on the way.
    fn wait(&mut self, wanted: impl Fn(&Event) -> bool) -> Event {
        let start = Instant::now();
        loop {
            // Pictures keep coming.
            assert!(start.elapsed() < PATIENCE * 2, "what is waited for never comes");
            match self.next().expect("the session is over") {
                event if wanted(&event) => return event,
                Event::Certificate { reply, .. } => {
                    self.certificates += 1;
                    reply.send(CertificateReply::Accept).unwrap();
                }
                Event::Frame => self.session.take_frame_signal(),
                Event::Ended(failure) => panic!("the session ended: {failure:?}"),
                _ => {}
            }
        }
    }

    /// The whole desktop, once drawn: it may be black before the server's first picture arrives.
    fn picture(&mut self, width: u32, height: u32) -> Vec<[u8; 4]> {
        let start = Instant::now();
        loop {
            self.session.take_frame_signal();
            self.wait(|event| matches!(event, Event::Frame));
            let frame = self.session.framebuffer();
            let mut frame = frame.lock().unwrap();
            assert_eq!(frame.size(), (width, height));
            let mut pixels = Vec::new();
            frame.mark_all();
            for tile in frame.take_dirty() {
                pixels.extend_from_slice(tile.pixels.as_chunks::<4>().0);
            }
            if !pixels.contains(&[0, 0, 0, 255]) {
                return pixels;
            }
            assert!(start.elapsed() < PATIENCE, "the desktop stays black");
        }
    }

    fn end(&mut self) -> Option<Failure> {
        let Event::Ended(failure) = self.wait(|event| matches!(event, Event::Ended(_))) else {
            unreachable!();
        };
        failure
    }
}

fn wait_for(server: &TestServer, wanted: impl Fn(&Seen) -> bool) -> Vec<Seen> {
    let start = Instant::now();
    let mut seen = Vec::new();
    while !seen.iter().any(&wanted) {
        assert!(start.elapsed() < PATIENCE, "the server only saw {seen:?}");
        std::thread::sleep(Duration::from_millis(10));
        seen.extend(server.seen());
    }
    seen
}

#[test]
fn connects_and_shows_the_desktop() {
    let server = TestServer::start(1024, 768, 30).unwrap();
    let mut client = Client::connected(&server);
    let picture = client.picture(1024, 768);
    // The server draws blue from left to right, green from top to bottom, and the same red everywhere.
    assert!(
        picture
            .iter()
            .all(|[.., red, alpha]| red.abs_diff(0x80) < 8 && *alpha == 255)
    );
    let colors: std::collections::HashSet<_> = picture.iter().collect();
    assert!(colors.len() > 1000, "only {} colors", colors.len());
    assert_eq!(client.certificates, 1);
}

#[test]
fn frames_are_announced_again_once_taken() {
    let server = TestServer::start(640, 480, 60).unwrap();
    let mut client = Client::connected(&server);
    for _ in 0..10 {
        client.wait(|event| matches!(event, Event::Frame));
        client.session.take_frame_signal();
    }
}

#[test]
fn a_wrong_password_is_a_sign_in_failure() {
    let server = TestServer::start(640, 480, 0).unwrap();
    let mut request = request(&server);
    request.sign_in.as_mut().unwrap().password = "not-the-password".to_owned().into();
    let failure = Client::start(request).end().unwrap();
    assert_eq!(failure.kind, FailureKind::SignIn, "{failure:?}");
    assert!(!failure.detail.contains("not-the-password"));
}

#[test]
fn a_rejected_certificate_ends_the_session() {
    for answer in [Some(CertificateReply::Reject), None] {
        let server = TestServer::start(640, 480, 0).unwrap();
        let mut client = Client::start(request(&server));
        let Event::Certificate { info, reply } = client.next().unwrap() else {
            panic!("the certificate was not shown");
        };
        assert_eq!(info.host, server.address().to_string());
        assert!(!info.gateway);
        match answer {
            Some(answer) => reply.send(answer).unwrap(),
            None => drop(reply),
        }
        assert_eq!(client.end().unwrap().kind, FailureKind::Certificate);
        assert!(server.seen().is_empty());
    }
}

#[test]
fn an_unverified_server_is_refused_without_asking() {
    let server = TestServer::start(640, 480, 0).unwrap();
    let mut request = request(&server);
    request.settings.authentication = Authentication::DoNotConnect;
    let mut client = Client::start(request);
    assert_eq!(client.end().unwrap().kind, FailureKind::Certificate);
    assert_eq!(client.certificates, 0);
    assert!(server.seen().is_empty());
}

#[test]
fn a_server_that_leaves_during_the_question_is_connected_again() {
    let server = TestServer::start(640, 480, 0).unwrap();
    let mut client = Client::start(request(&server));
    let Event::Certificate { reply, .. } = client.next().unwrap() else {
        panic!("the certificate was not shown");
    };
    server.drop_connection();
    std::thread::sleep(Duration::from_millis(200));
    reply.send(CertificateReply::Accept).unwrap();
    client.wait(|event| matches!(event, Event::Connected));
    assert_eq!(client.certificates, 0, "asked twice");
}

#[test]
fn keys_and_mouse_reach_the_server() {
    let server = TestServer::start(640, 480, 0).unwrap();
    let client = Client::connected(&server);
    let session = &client.session;
    session.key(0x1e, false, false, true);
    session.key(0x1e, false, false, false);
    session.key(0x4b, true, false, true);
    session.mouse_move(123, 45);
    session.mouse_button(MouseButton::Left, true, 124, 46);
    session.release_all();

    let key = |scancode, extended, pressed| Seen::Key {
        scancode,
        extended,
        pressed,
    };
    let last = key(0x4b, true, false);
    let seen = wait_for(&server, |seen| *seen == last);
    let keys: Vec<_> = seen
        .iter()
        .filter(|seen| matches!(seen, Seen::Key { .. }))
        .cloned()
        .collect();
    assert_eq!(
        keys,
        [
            key(0x1e, false, true),
            key(0x1e, false, false),
            key(0x4b, true, true),
            last
        ]
    );
    assert!(seen.contains(&Seen::MouseMove { x: 123, y: 45 }));
}

#[test]
fn a_text_reaches_the_server_whole_and_in_order() {
    let server = TestServer::start(640, 480, 0).unwrap();
    let client = Client::connected(&server);
    let text = r#"reg add "HKLM\é" /d 15"#;
    assert!(client.session.text(text));
    client.session.chord(&[(true, 0x5b), (false, 0x13)]);
    assert!(!client.session.text(&"x".repeat(2000)));
    let last = Seen::Key {
        scancode: 0x5b,
        extended: true,
        pressed: false,
    };
    let seen = wait_for(&server, |seen| *seen == last);
    let typed: Vec<u16> = seen
        .iter()
        .filter_map(|seen| match seen {
            Seen::Character(character) => Some(*character),
            _ => None,
        })
        .collect();
    assert_eq!(String::from_utf16(&typed).unwrap(), text);
}

#[test]
fn only_the_last_size_of_a_resized_window_is_asked() {
    let server = TestServer::start(800, 600, 10).unwrap();
    let mut client = Client::connected(&server);
    for width in 900..=1001 {
        client.session.resize(width, 700, 100);
    }
    client.wait(|event| {
        matches!(
            event,
            Event::Resized {
                width: 1000,
                height: 700
            }
        )
    });
    client.picture(1000, 700);
    let asked: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|seen| matches!(seen, Seen::Resize { .. }))
        .collect();
    assert_eq!(
        asked,
        [Seen::Resize {
            width: 1000,
            height: 700
        }]
    );
}

#[test]
fn a_lost_connection_comes_back_without_asking_again() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut client = Client::connected(&server);
    client.wait(|event| matches!(event, Event::Frame));
    client.session.key(0x1e, false, false, true);
    wait_for(&server, |seen| matches!(seen, Seen::Key { .. }));

    server.drop_connection();
    client.wait(|event| {
        matches!(
            event,
            Event::Reconnecting {
                attempt: 1,
                maximum: 20
            }
        )
    });
    client.wait(|event| matches!(event, Event::Reconnected));
    client.picture(640, 480);
    assert_eq!(client.certificates, 1);
    // The key held when the connection was lost is released.
    wait_for(&server, |seen| {
        matches!(
            seen,
            Seen::Key {
                scancode: 0x1e,
                pressed: false,
                ..
            }
        )
    });
}

#[test]
fn a_lost_connection_ends_the_session_without_reconnection() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut request = request(&server);
    request.settings.reconnect = false;
    let mut client = Client::start(request);
    client.wait(|event| matches!(event, Event::Connected));
    client.wait(|event| matches!(event, Event::Frame));
    server.drop_connection();
    let failure = client.end().unwrap();
    assert_eq!(failure.kind, FailureKind::Unreachable, "{failure:?}");
}

#[test]
fn an_administrator_ends_the_session() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut client = Client::connected(&server);
    client.wait(|event| matches!(event, Event::Frame));
    server.end_session();
    let failure = client.end().unwrap();
    assert_eq!(failure.kind, FailureKind::ServerEnded, "{failure:?}");
}

#[test]
fn nobody_listening_is_unreachable() {
    let server = TestServer::start(640, 480, 0).unwrap();
    let request = request(&server);
    drop(server);
    let failure = Client::start(request).end().unwrap();
    assert_eq!(failure.kind, FailureKind::Unreachable, "{failure:?}");
}

#[test]
fn disconnecting_is_not_a_failure() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut client = Client::connected(&server);
    client.session.disconnect();
    assert!(client.end().is_none());
    assert!(client.next().is_none(), "nothing comes after the end");
}

#[test]
fn dropping_the_session_ends_its_threads() {
    // Once connected, and while a certificate waits for its answer.
    for connected in [true, false] {
        let server = TestServer::start(640, 480, 60).unwrap();
        let mut client = Client::start(request(&server));
        let question = if connected {
            client.wait(|event| matches!(event, Event::Connected))
        } else {
            client.next().unwrap()
        };
        let Client {
            session,
            mut events,
            runtime,
            ..
        } = client;
        drop(session);
        // The channel closes when the last of the session's threads and tasks is gone.
        runtime
            .block_on(async { tokio::time::timeout(PATIENCE, async { while events.recv().await.is_some() {} }).await })
            .expect("a thread is still there");
        drop(question);
    }
}

#[test]
fn every_redirection_can_be_on() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut request = request(&server);
    request.settings.clipboard = true;
    request.settings.printers = true;
    request.settings.smart_cards = true;
    request.settings.ports = true;
    request.settings.webauthn = true;
    request.settings.drives.dynamic = true;
    let mut client = Client::start(request);
    client.wait(|event| matches!(event, Event::Connected));
    client.wait(|event| matches!(event, Event::Frame));
}

#[test]
fn a_running_session_is_measured() {
    let server = TestServer::start(800, 600, 30).unwrap();
    let mut client = Client::connected(&server);
    let mut measures = client.session.measure();
    let start = Instant::now();
    loop {
        // The pictures count only when they are drawn.
        client.wait(|event| matches!(event, Event::Frame));
        client.session.take_frame_signal();
        let ready = client
            .runtime
            .block_on(async { tokio::time::timeout(Duration::from_millis(1), measures.next()).await });
        if let Ok(sample) = ready {
            let sample = sample.unwrap();
            assert!(matches!(sample.ping, engine::Ping::Answer(_)), "{sample:?}");
            // The server has no UDP.
            assert!(!sample.udp);
            if let Some(traffic) = sample.traffic
                && traffic.received > 0.
                && sample.video.pictures > 1.
            {
                assert!(sample.video.updates > 1. && sample.video.pixels > 0. && sample.video.delay.is_some());
                return;
            }
        }
        assert!(start.elapsed() < PATIENCE, "nothing is measured");
    }
}

#[test]
fn other_monitors_during_the_session() {
    let server = TestServer::start(800, 600, 30).unwrap();
    let mut client = Client::connected(&server);
    let monitor = |left, primary| DesktopMonitor {
        left,
        top: 0,
        width: 800,
        height: 600,
        primary,
        scale: 100,
    };
    let both = Desktop::Monitors(vec![monitor(0, true), monitor(-800, false)]);
    client.session.set_desktop(both);
    client.wait(|event| {
        matches!(
            event,
            Event::Resized {
                width: 1600,
                height: 600
            }
        )
    });

    // The library connects again with the first desktop.
    let resize = |seen: &Seen| matches!(seen, Seen::Resize { width: 1600, .. });
    wait_for(&server, resize);
    server.drop_connection();
    client.wait(|event| matches!(event, Event::Reconnected));
    wait_for(&server, resize);

    client.session.set_desktop(Desktop::Single {
        width: 800,
        height: 600,
        scale: 100,
    });
    client.wait(|event| {
        matches!(
            event,
            Event::Resized {
                width: 800,
                height: 600
            }
        )
    });
}

#[test]
fn a_session_that_fails_with_udp_goes_on_without_it() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut client = Client::connected(&server);
    client.wait(|event| matches!(event, Event::Frame));

    server.talk_nonsense();
    client.wait(|event| matches!(event, Event::Reconnecting { attempt: 1, maximum: 1 }));
    client.wait(|event| matches!(event, Event::Reconnected));
    client.picture(640, 480);
    assert_eq!(client.certificates, 1);

    // Once only: without UDP it has another reason.
    server.talk_nonsense();
    let failure = client.end().unwrap();
    assert_eq!(failure.kind, FailureKind::Protocol, "{failure:?}");
}

#[test]
fn a_session_that_fails_ends_when_the_user_wants_no_reconnection() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut request = request(&server);
    request.settings.reconnect = false;
    let mut client = Client::start(request);
    client.wait(|event| matches!(event, Event::Connected));
    client.wait(|event| matches!(event, Event::Frame));
    server.talk_nonsense();
    let failure = client.end().unwrap();
    assert_eq!(failure.kind, FailureKind::Protocol, "{failure:?}");
}

/// The windows never wait for the clipboard, not even to open and close it.
#[cfg(windows)]
#[test]
fn the_clipboard_has_a_thread_of_its_own() {
    let server = TestServer::start(640, 480, 10).unwrap();
    let mut request = request(&server);
    request.settings.clipboard = true;
    let mut client = Client::start(request);
    client.wait(|event| matches!(event, Event::Connected));
    client.wait(|event| matches!(event, Event::Frame));
    let start = Instant::now();
    drop(client);
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
}
