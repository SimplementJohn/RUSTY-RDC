use std::time::{Duration, Instant};

use russh::keys::{Algorithm, PrivateKey, ssh_key::LineEnding};
use test_server::{
    PASSWORD, USERNAME,
    ssh::{Accepts, CODE, PROMPT, SshSeen, SshServer},
};
use tokio::time::timeout;
use zeroize::Zeroizing;

use crate::*;

fn password(text: &str) -> SignIn {
    SignIn::Password(Zeroizing::new(text.into()))
}

fn request(server: &SshServer, sign_in: SignIn) -> Request {
    Request {
        host: server.address().ip().to_string(),
        port: server.address().port(),
        username: USERNAME.into(),
        sign_in,
    }
}

/// What happened until the shell was there, or the end.
#[derive(Default)]
struct Start {
    host_key: Option<HostKey>,
    questions: Vec<Questions>,
    /// `Err`: how it ended.
    result: Option<Result<(), Option<Failure>>>,
}

impl Start {
    fn kind(&self) -> Option<FailureKind> {
        match self.result.as_ref()? {
            Err(Some(failure)) => Some(failure.kind),
            _ => None,
        }
    }

    fn connected(&self) -> bool {
        matches!(self.result, Some(Ok(())))
    }
}

async fn next(events: &mut Events) -> Event {
    timeout(Duration::from_secs(20), events.recv())
        .await
        .expect("an event in time")
        .expect("the end is the last event")
}

async fn follow(events: &mut Events, trust: bool, answers: &[&str]) -> Start {
    let mut start = Start::default();
    let mut answers = answers.iter();
    loop {
        match next(events).await {
            Event::HostKey { key, reply } => {
                assert!(start.host_key.replace(key).is_none(), "asked once");
                _ = reply.send(trust);
            }
            Event::Questions { asked, reply } => {
                start.questions.push(asked);
                if let Some(answer) = answers.next() {
                    _ = reply.send(vec![Zeroizing::new((*answer).to_owned())]);
                }
            }
            Event::Connected => start.result = Some(Ok(())),
            Event::Ended(failure) => start.result = Some(Err(failure)),
            Event::Changed | Event::Measured(_) => {}
        }
        if start.result.is_some() {
            return start;
        }
    }
}

fn text(terminal: &Terminal) -> String {
    let mut screen = Screen::default();
    terminal.read(&mut screen);
    let rows = screen.rows.iter().map(|row| {
        let mut line = String::new();
        for span in &row.spans {
            line.extend(std::iter::repeat_n(
                ' ',
                span.column.saturating_sub(line.chars().count()),
            ));
            line.push_str(&span.text);
        }
        line
    });
    rows.collect::<Vec<_>>().join("\n")
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "waited for {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn a_shell_answers_and_ends() {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    let start = follow(&mut events, true, &[]).await;
    assert!(start.connected());
    let key = start.host_key.unwrap();
    assert_eq!(
        (key.algorithm.as_str(), key.fingerprint.as_str()),
        ("ssh-ed25519", server.fingerprint())
    );

    until("the prompt", || text(&terminal).contains(PROMPT.trim())).await;
    terminal.input("é ok\r");
    until("the answer", || text(&terminal).contains("you said é ok")).await;
    terminal.resize(Size {
        columns: 100,
        lines: 30,
        ..Size::default()
    });
    terminal.input("exit\r");
    let end = follow(&mut events, true, &[]).await;
    assert!(matches!(end.result, Some(Err(None))), "no failure");
    let seen = server.seen();
    let expected = SshSeen::Terminal {
        name: "xterm-256color".into(),
        columns: 80,
        lines: 24,
    };
    assert!(
        seen.contains(&expected)
            && seen.contains(&SshSeen::Resize {
                columns: 100,
                lines: 30
            })
    );
    // What was there stays.
    assert!(text(&terminal).contains("you said é ok"));
}

#[tokio::test]
async fn nothing_of_the_user_goes_to_a_server_that_is_not_trusted() {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    let start = follow(&mut events, false, &[]).await;
    assert_eq!(start.kind(), Some(FailureKind::HostKey));
    assert!(!server.seen().contains(&SshSeen::SignedIn));
    // Nobody answers: the same.
    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    while let Event::Changed = next(&mut events).await {}
    assert_eq!(follow(&mut events, true, &[]).await.kind(), Some(FailureKind::HostKey));
}

#[tokio::test]
async fn a_wrong_password_is_told_apart() {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (_session, mut events) = Session::start(request(&server, password("wrong")), &terminal).unwrap();
    let start = follow(&mut events, true, &[]).await;
    assert_eq!(start.kind(), Some(FailureKind::SignIn));
    let Some(Err(Some(failure))) = start.result else {
        panic!("no failure")
    };
    assert!(!failure.detail.contains("wrong"), "{}", failure.detail);
}

#[tokio::test]
async fn a_password_also_answers_a_question() {
    let server = SshServer::start(Accepts::Questions, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    let start = follow(&mut events, true, &[]).await;
    assert!(start.connected() && start.questions.is_empty());
}

#[tokio::test]
async fn a_code_is_asked_after_the_password() {
    let server = SshServer::start(Accepts::PasswordAndCode, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    let start = follow(&mut events, true, &[CODE]).await;
    assert!(start.connected());
    assert_eq!(start.questions.len(), 1);
    assert_eq!(start.questions[0].title, "Sign-in");
    assert_eq!(start.questions[0].questions[0].text, "Code:");
    assert!(start.questions[0].questions[0].visible);

    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    let start = follow(&mut events, true, &[]).await;
    assert_eq!(start.kind(), Some(FailureKind::SignIn), "the user gave up");
}

#[tokio::test]
async fn a_key_signs_in_with_its_passphrase() {
    let folder = tempfile::tempdir().unwrap();
    let key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).unwrap();
    let (plain, locked, broken) = (
        folder.path().join("plain"),
        folder.path().join("locked"),
        folder.path().join("broken"),
    );
    std::fs::write(&plain, key.to_openssh(LineEnding::LF).unwrap()).unwrap();
    let encrypted = key.encrypt(&mut russh::keys::key::safe_rng(), "not-real").unwrap();
    std::fs::write(&locked, encrypted.to_openssh(LineEnding::LF).unwrap()).unwrap();
    std::fs::write(&broken, "hello").unwrap();
    let public = key.public_key().to_openssh().unwrap();
    let server = SshServer::start(Accepts::Key, Some(&public)).unwrap();
    let terminal = Terminal::new(Size::default());

    let missing = folder.path().join("missing");
    for (file, passphrase, expected) in [
        (&plain, None, None),
        (&locked, Some("not-real"), None),
        (&locked, None, Some(FailureKind::KeyLocked)),
        (&locked, Some("wrong"), Some(FailureKind::KeyLocked)),
        (&broken, None, Some(FailureKind::KeyFile)),
        (&missing, None, Some(FailureKind::KeyFile)),
    ] {
        let sign_in = SignIn::Key {
            file: file.clone(),
            passphrase: passphrase.map(|text| Zeroizing::new(text.to_owned())),
        };
        let (_session, mut events) = Session::start(request(&server, sign_in), &terminal).unwrap();
        let start = follow(&mut events, true, &[]).await;
        assert_eq!(start.kind(), expected, "{file:?}");
        assert_eq!(start.connected(), expected.is_none(), "{file:?}");
    }

    let other = SshServer::start(Accepts::Key, None).unwrap();
    let sign_in = SignIn::Key {
        file: plain,
        passphrase: None,
    };
    let (_session, mut events) = Session::start(request(&other, sign_in), &terminal).unwrap();
    let start = follow(&mut events, true, &[]).await;
    assert_eq!(start.kind(), Some(FailureKind::KeyRefused));
}

#[tokio::test]
async fn the_keys_of_the_user_are_tried_without_being_told_which() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".ssh");
    std::fs::create_dir(&folder).unwrap();
    let [usual, named, locked] =
        std::array::from_fn(|_| PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).unwrap());
    let write = |name: &str, key: &PrivateKey| {
        std::fs::write(folder.join(name), key.to_openssh(LineEnding::LF).unwrap()).unwrap();
    };
    let own = || {
        SignIn::Own(OwnKeys {
            folder: folder.clone(),
            // Never the agent of the computer that runs the tests.
            agent: false,
        })
    };
    let server = |key: &PrivateKey| {
        let public = key.public_key().to_openssh().unwrap();
        SshServer::start(Accepts::Key, Some(&public)).unwrap()
    };
    let terminal = Terminal::new(Size::default());
    let started = async |server: &SshServer, answers: &[&str]| {
        let (_session, mut events) = Session::start(request(server, own()), &terminal).unwrap();
        follow(&mut events, true, answers).await
    };

    let known = server(&usual);
    let start = started(&known, &[]).await;
    assert_eq!(start.kind(), Some(FailureKind::NoKey));
    assert!(start.host_key.is_none(), "nothing to try: nobody is called");

    write("id_ed25519", &usual);
    assert!(started(&known, &[]).await.connected());

    let known = server(&named);
    write("special", &named);
    assert_eq!(started(&known, &[]).await.kind(), Some(FailureKind::NoKey));
    std::fs::write(folder.join("config"), "Host 127.0.0.*\n  IdentityFile ~/.ssh/special\n").unwrap();
    assert!(started(&known, &[]).await.connected());

    // A passphrase is only asked for a key that the server knows.
    let encrypted = locked.encrypt(&mut russh::keys::key::safe_rng(), "not-real").unwrap();
    write("id_ecdsa", &encrypted);
    let start = started(&server(&usual), &[]).await;
    assert!(start.connected() && start.questions.is_empty());
    let known = server(&locked);
    let start = started(&known, &["wrong", "not-real"]).await;
    assert!(start.connected());
    let asked: Vec<_> = start.questions.iter().map(|asked| asked.passphrase.clone()).collect();
    let passphrase = |again| {
        Some(Passphrase {
            key: "id_ecdsa".into(),
            again,
        })
    };
    assert_eq!(asked, [passphrase(false), passphrase(true)]);
    // Without it: another way.
    assert_eq!(started(&known, &[""]).await.kind(), Some(FailureKind::NoKey));

    // One that wants a password is not shown any key.
    let other = SshServer::start(Accepts::Password, None).unwrap();
    assert_eq!(started(&other, &[]).await.kind(), Some(FailureKind::NoKey));
}

#[tokio::test]
async fn a_cut_is_told_and_the_terminal_connects_again() {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    assert!(follow(&mut events, true, &[]).await.connected());
    terminal.input("before\r");
    until("the answer", || text(&terminal).contains("you said before")).await;
    server.drop_connection();
    assert_eq!(follow(&mut events, true, &[]).await.kind(), Some(FailureKind::Lost));

    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    assert!(follow(&mut events, true, &[]).await.connected());
    terminal.input("after\r");
    until("the answer", || text(&terminal).contains("you said after")).await;
    assert!(text(&terminal).contains("you said before"));
}

#[tokio::test]
async fn leaving_closes_the_connection() {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    assert!(follow(&mut events, true, &[]).await.connected());
    server.seen();
    drop(session);
    let end = follow(&mut events, true, &[]).await;
    assert!(matches!(end.result, Some(Err(None))));
    let left = std::cell::Cell::new(false);
    until("the server", || {
        left.set(left.get() || server.seen().contains(&SshSeen::Left));
        left.get()
    })
    .await;
}

#[tokio::test]
async fn nobody_there_is_told_quickly() {
    // Bound and closed again: nothing listens there.
    let address = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let terminal = Terminal::new(Size::default());
    let request = Request {
        host: "127.0.0.1".into(),
        port: address.port(),
        username: USERNAME.into(),
        sign_in: password(PASSWORD),
    };
    let (_session, mut events) = Session::start(request, &terminal).unwrap();
    assert_eq!(
        follow(&mut events, true, &[]).await.kind(),
        Some(FailureKind::Unreachable)
    );
}

#[tokio::test]
async fn a_flood_ends_and_keeps_the_last_lines() {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (_session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    assert!(follow(&mut events, true, &[]).await.connected());
    terminal.input("flood\r");
    // As a window does, sixty times a second.
    let start = Instant::now();
    let mut screen = Screen::default();
    let mut longest = Duration::ZERO;
    loop {
        let read = Instant::now();
        terminal.read(&mut screen);
        longest = longest.max(read.elapsed());
        if screen
            .rows
            .iter()
            .any(|row| row.spans.iter().any(|span| span.text == "done"))
        {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60));
        tokio::time::sleep(Duration::from_millis(16)).await;
    }
    println!("flood in {:?}, longest read {longest:?}", start.elapsed());
    assert_eq!(screen.history, 10_000);
}

#[test]
fn addresses_have_a_host_and_a_port() {
    for (address, expected) in [
        ("srv.example", Some(("srv.example", 22))),
        (" srv.example:2222 ", Some(("srv.example", 2222))),
        ("[2001:db8::1]:2222", Some(("2001:db8::1", 2222))),
        ("2001:db8::1", Some(("2001:db8::1", 22))),
        ("srv.example:0", None),
        ("srv.example:99999", None),
        ("srv.example:", None),
        ("", None),
        (":22", None),
        ("alice@srv.example", None),
        ("a b", None),
    ] {
        assert_eq!(split_address(address), expected, "{address}");
        if let Some((host, port)) = expected {
            assert_eq!(split_address(&join_address(host, port)), expected);
        }
    }
}

#[test]
fn keys_are_those_of_xterm() {
    let held = |shift, alt, control| Held { shift, alt, control };
    let plain = Held::default();
    let modes = Modes::default();
    let application = {
        let terminal = Terminal::new(Size::default());
        terminal.show("\x1b[?1h");
        let mut screen = Screen::default();
        terminal.read(&mut screen);
        screen.modes
    };
    for (key, held, modes, expected) in [
        ("enter", plain, modes, Some("\r")),
        ("backspace", plain, modes, Some("\x7f")),
        ("tab", held(true, false, false), modes, Some("\x1b[Z")),
        ("up", plain, modes, Some("\x1b[A")),
        ("up", plain, application, Some("\x1bOA")),
        ("right", held(false, false, true), application, Some("\x1b[1;5C")),
        ("delete", plain, modes, Some("\x1b[3~")),
        ("f1", plain, modes, Some("\x1bOP")),
        ("f12", held(true, false, false), modes, Some("\x1b[24;2~")),
        ("c", held(false, false, true), modes, Some("\x03")),
        ("d", held(false, true, true), modes, Some("\x1b\x04")),
        ("space", held(false, false, true), modes, Some("\0")),
        // Typed as text.
        ("c", plain, modes, None),
        ("é", held(false, false, true), modes, None),
        ("capslock", held(false, false, true), modes, None),
    ] {
        let bytes = encode_key(key, held, modes);
        assert_eq!(bytes.as_deref(), expected.map(str::as_bytes), "{key} {held:?}");
    }
}

#[tokio::test]
async fn the_connection_is_measured_only_when_asked() {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    assert!(follow(&mut events, true, &[]).await.connected());
    until("the prompt", || text(&terminal).contains(PROMPT.trim())).await;
    let silence = Duration::from_millis(200);
    while let Ok(Some(event)) = timeout(silence, events.recv()).await {
        assert!(!matches!(event, Event::Measured(_)), "nobody asked");
    }

    session.measure(Some(Duration::from_millis(20)));
    let mut measures = Vec::new();
    while measures.len() < 3 {
        if let Event::Measured(measure) = next(&mut events).await {
            measures.push(measure);
        }
    }
    assert!(measures.iter().all(|measure| measure.round_trip.is_some()));
    assert_eq!(measures[0].traffic, None);
    // The question and its answer count too.
    let traffic = measures[2].traffic.unwrap();
    assert!(traffic.received > 0. && traffic.sent > 0., "{traffic:?}");

    session.measure(None);
    tokio::time::sleep(silence).await;
    while events.try_recv().is_ok() {}
    assert!(timeout(silence, events.recv()).await.is_err(), "no more");
}

// Files.

async fn with_files() -> (SshServer, Session, Events, Files) {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let terminal = Terminal::new(Size::default());
    let (session, mut events) = Session::start(request(&server, password(PASSWORD)), &terminal).unwrap();
    assert!(follow(&mut events, true, &[]).await.connected());
    let files = session.files().await.unwrap();
    (server, session, events, files)
}

/// The last word of a transfer.
async fn end(mut transfer: Transfer) -> Progress {
    loop {
        let progress = timeout(Duration::from_secs(20), transfer.next()).await;
        match progress.expect("in time").expect("an end") {
            Progress::Working { done, total, .. } => assert!(done <= total),
            last => return last,
        }
    }
}

fn names(folder: &std::path::Path) -> Vec<String> {
    let inside = std::fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = inside
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// More than one piece, and different everywhere.
fn large() -> Vec<u8> {
    (0..700_001_u32).flat_map(u32::to_le_bytes).collect()
}

#[tokio::test]
async fn folders_go_there_and_back() {
    let (server, _session, _events, files) = with_files().await;
    let here = tempfile::tempdir().unwrap();
    let folder = here.path().join("été");
    std::fs::create_dir_all(folder.join("empty")).unwrap();
    std::fs::write(folder.join("large.bin"), large()).unwrap();
    std::fs::write(folder.join("nothing"), "").unwrap();

    let home = files.list(&RemotePath::home()).await.unwrap();
    assert_eq!(home.path.shown(), "/home/demo");
    assert!(home.entries.is_empty());
    let sent = end(files.send(vec![folder], home.path.clone(), false)).await;
    assert!(
        matches!(
            sent,
            Progress::Done {
                files: 2,
                skipped: 0,
                place: None
            }
        ),
        "{sent:?}"
    );
    let there = server.home().join("été");
    assert_eq!(names(&there), ["empty", "large.bin", "nothing"]);
    assert_eq!(std::fs::read(there.join("large.bin")).unwrap(), large());

    let listed = files.list(&home.path).await.unwrap();
    assert_eq!(listed.entries.len(), 1);
    assert!(listed.entries[0].is_folder && listed.entries[0].name == "été");
    let inside = files.list(&listed.entries[0].path).await.unwrap();
    let inside: Vec<_> = inside
        .entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.size))
        .collect();
    assert_eq!(inside[1..], [("large.bin", 2_800_004), ("nothing", 0)], "folders first");

    // Twice: the second one gets a number.
    let place = tempfile::tempdir().unwrap();
    for name in ["été", "été (2)"] {
        let fetched = end(files.fetch(vec![listed.entries[0].path.clone()], place.path().into())).await;
        assert!(
            matches!(
                fetched,
                Progress::Done {
                    files: 2,
                    skipped: 0,
                    ..
                }
            ),
            "{fetched:?}"
        );
        assert_eq!(names(&place.path().join(name)), ["empty", "large.bin", "nothing"]);
        assert_eq!(
            std::fs::read(place.path().join(name).join("large.bin")).unwrap(),
            large()
        );
    }
}

#[tokio::test]
async fn a_file_there_is_only_replaced_when_asked() {
    let (server, _session, _events, files) = with_files().await;
    std::fs::write(server.home().join("a.txt"), "old").unwrap();
    let here = tempfile::tempdir().unwrap();
    let paths = ["a.txt", "b.txt"].map(|name| here.path().join(name));
    for path in &paths {
        std::fs::write(path, "new").unwrap();
    }
    let sent = end(files.send(paths.to_vec(), RemotePath::home(), false)).await;
    assert!(
        matches!(&sent, Progress::Exist(names) if names == &["a.txt"]),
        "{sent:?}"
    );
    assert_eq!(names(server.home()), ["a.txt"], "nothing was sent");
    let sent = end(files.send(paths.to_vec(), RemotePath::home(), true)).await;
    assert!(matches!(sent, Progress::Done { files: 2, .. }), "{sent:?}");
    assert_eq!(names(server.home()), ["a.txt", "b.txt"], "and nothing is left beside");
    assert_eq!(std::fs::read(server.home().join("a.txt")).unwrap(), b"new");
}

#[tokio::test]
async fn a_transfer_that_stops_leaves_nothing() {
    let (server, _session, _events, files) = with_files().await;
    let here = tempfile::tempdir().unwrap();
    let huge = here.path().join("huge.bin");
    std::fs::File::create(&huge).unwrap().set_len(400 << 20).unwrap();
    let mut transfer = files.send(vec![huge.clone()], RemotePath::home(), false);
    let first = timeout(Duration::from_secs(20), transfer.next()).await.unwrap();
    assert!(matches!(first, Some(Progress::Working { .. })), "{first:?}");
    assert_eq!(names(server.home()).len(), 1);
    assert!(!server.home().join("huge.bin").exists(), "not under its name yet");
    transfer.stop().now();
    let rest = async { while transfer.next().await.is_some() {} };
    timeout(Duration::from_secs(20), rest).await.unwrap();
    assert!(names(server.home()).is_empty(), "clean once it says so");

    std::fs::rename(&huge, server.home().join("huge.bin")).unwrap();
    let place = tempfile::tempdir().unwrap();
    let path = files.list(&RemotePath::home()).await.unwrap().entries.remove(0).path;
    let mut transfer = files.fetch(vec![path], place.path().into());
    let first = timeout(Duration::from_secs(20), transfer.next()).await.unwrap();
    assert!(matches!(first, Some(Progress::Working { .. })), "{first:?}");
    drop(transfer);
    until("a clean folder here", || names(place.path()).is_empty()).await;
}

#[tokio::test]
async fn what_fails_says_why() {
    let (server, session, _events, files) = with_files().await;
    std::fs::write(server.home().join("denied.txt"), "").unwrap();
    let home = files.list(&RemotePath::home()).await.unwrap().path;
    let place = tempfile::tempdir().unwrap();
    for (name, kind) in [("denied.txt", FileErrorKind::Denied), ("gone", FileErrorKind::Missing)] {
        let failed = end(files.fetch(vec![home.join(name.as_bytes())], place.path().into())).await;
        assert!(
            matches!(&failed, Progress::Failed { error, .. } if error.kind == kind),
            "{failed:?}"
        );
    }
    let failed = end(files.send(vec![place.path().join("gone")], home.clone(), false)).await;
    assert!(
        matches!(&failed, Progress::Failed { error, .. } if error.kind == FileErrorKind::Local),
        "{failed:?}"
    );
    server.drop_connection();
    let lost = timeout(Duration::from_secs(20), files.list(&home))
        .await
        .expect("no wait");
    assert_eq!(lost.unwrap_err().kind, FileErrorKind::Lost);
    let lost = timeout(Duration::from_secs(20), session.files())
        .await
        .expect("no wait");
    assert_eq!(lost.err().unwrap().kind, FileErrorKind::Lost);
}

/// Passes everything on, this much later. Each way.
async fn slow_line(to: std::net::SocketAddr, delay: Duration) -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (near, _) = listener.accept().await.unwrap();
        let far = tokio::net::TcpStream::connect(to).await.unwrap();
        let (near, far) = (near.into_split(), far.into_split());
        for (mut from, mut into) in [(near.0, far.1), (far.0, near.1)] {
            let (sender, mut waiting) = tokio::sync::mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
            tokio::spawn(async move {
                let mut piece = vec![0; 256 * 1024];
                while let Ok(read @ 1..) = from.read(&mut piece).await {
                    _ = sender.send((Instant::now() + delay, piece[..read].to_vec()));
                }
            });
            tokio::spawn(async move {
                while let Some((at, bytes)) = waiting.recv().await {
                    tokio::time::sleep_until(at.into()).await;
                    if into.write_all(&bytes).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    address
}

/// `cargo test -p ssh --release how_fast -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "a measure, not a check"]
async fn how_fast_files_go() {
    for delay in [0, 20] {
        let server = SshServer::start(Accepts::Password, None).unwrap();
        let mut request = request(&server, password(PASSWORD));
        if delay > 0 {
            request.port = slow_line(server.address(), Duration::from_millis(delay)).await.port();
        }
        let terminal = Terminal::new(Size::default());
        let (session, mut events) = Session::start(request, &terminal).unwrap();
        assert!(follow(&mut events, true, &[]).await.connected());
        let files = session.files().await.unwrap();
        let here = tempfile::tempdir().unwrap();
        let (large, many) = (here.path().join("large"), here.path().join("many"));
        std::fs::write(&large, vec![7; 100 << 20]).unwrap();
        std::fs::create_dir(&many).unwrap();
        for index in 0..100 {
            std::fs::write(many.join(index.to_string()), [7; 2000]).unwrap();
        }
        for (what, path) in [("100 MB", large), ("100 small files", many)] {
            let start = Instant::now();
            let sent = files.send(vec![path.clone()], RemotePath::home(), false);
            let sent = timeout(Duration::from_secs(60), end(sent)).await;
            let there = start.elapsed();
            let place = tempfile::tempdir().unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            let from = files
                .list(&RemotePath::home())
                .await
                .unwrap()
                .path
                .join(name.as_bytes());
            let start = Instant::now();
            let fetched = timeout(
                Duration::from_secs(60),
                end(files.fetch(vec![from], place.path().into())),
            )
            .await;
            println!(
                "{} ms round trip, {what}: there {there:?}, back {:?}",
                2 * delay,
                start.elapsed()
            );
            assert!(matches!(sent, Ok(Progress::Done { .. })) && matches!(fetched, Ok(Progress::Done { .. })));
        }
    }
}
