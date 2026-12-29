use std::{cell::RefCell, rc::Rc};

use engine::{CertificateInfo, CertificateReply};
use gpui_kit::{AnyWindowHandle, App, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use rdpfile::{
    AudioCapture, AudioPlayback, AudioQuality, Drives, Gateway, GatewayLogon, GatewayUsage, Logo, Protocol, SshSignIn,
};
#[cfg_attr(windows, path = "tests/owner_windows.rs")]
#[cfg_attr(target_os = "linux", path = "tests/owner_linux.rs")]
mod owner;

use owner::Owner;

use super::{
    AskAnswer, Asked, AskedField, AudioChoice, Done, GroupEntry, HostKeyQuestion, ImportEntry, PasswordChange,
    ResourceChoice, ask, audio, certificate, confirm, gateway, group, host_key, import, message, progress, resources,
    server, sign_in,
};

type Answers<T> = Rc<RefCell<Vec<Option<T>>>>;

/// Opens a dialog and returns its window and every answer it gives.
fn show<T: 'static>(cx: &mut TestAppContext, open: impl FnOnce(Done<T>, &mut App)) -> (Answers<T>, VisualTestContext) {
    ui_kit::i18n::set_french(true);
    let answers = Answers::default();
    let log = answers.clone();
    cx.update(|cx| open(Box::new(move |answer, _| log.borrow_mut().push(answer)), cx));
    cx.run_until_parked();
    let window = last(cx);
    (answers, VisualTestContext::from_window(window, cx))
}

fn last(cx: &TestAppContext) -> AnyWindowHandle {
    *cx.windows().last().unwrap()
}

fn audio_choice() -> AudioChoice {
    AudioChoice {
        playback: AudioPlayback::ThisComputer,
        capture: AudioCapture::Never,
        quality: AudioQuality::Medium,
    }
}

#[gpui_kit::test]
fn every_way_out_answers_once_and_frees_the_owner(cx: &mut TestAppContext) {
    type Way = fn(&mut VisualTestContext);
    let ways: [(&str, Option<()>, Way); 4] = [
        ("ok", Some(()), |cx| cx.simulate_keystrokes("enter")),
        ("escape", None, |cx| cx.simulate_keystrokes("escape")),
        ("title bar", None, |cx| {
            assert!(cx.simulate_close());
            // Windows does this part.
            cx.update(|window, _| window.remove_window());
        }),
        ("app", None, |cx| cx.update(|window, _| window.remove_window())),
    ];
    let owner = Owner::new();
    for (name, expected, close) in ways {
        let (answers, mut dialog) = show(cx, |done, cx| message(owner.hwnd(), "Titre", "Texte", done, cx));
        assert!(!owner.enabled(), "{name}");
        close(&mut dialog);
        cx.run_until_parked();
        assert_eq!(*answers.borrow(), [expected], "{name}");
        assert!(owner.enabled(), "{name}");
        assert!(cx.windows().is_empty(), "{name}");
    }
}

#[gpui_kit::test]
fn the_owner_waits_for_its_last_dialog(cx: &mut TestAppContext) {
    let owner = Owner::new();
    let progress = cx.update(|cx| progress(owner.hwnd(), "srv.example", Box::new(|_| panic!("not cancelled")), cx));
    cx.run_until_parked();
    let (_, mut question) = show(cx, |done, cx| confirm(owner.hwnd(), "Titre", "Texte ?", done, cx));
    question.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!owner.enabled());
    drop(progress);
    cx.run_until_parked();
    assert!(owner.enabled());
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn progress_tells_a_cancel_once(cx: &mut TestAppContext) {
    let cancels = Rc::new(RefCell::new(0));
    let count = cancels.clone();
    let progress = cx.update(|cx| progress(0, "srv.example", Box::new(move |_| *count.borrow_mut() += 1), cx));
    cx.run_until_parked();
    VisualTestContext::from_window(last(cx), cx).simulate_keystrokes("escape");
    cx.run_until_parked();
    drop(progress);
    cx.run_until_parked();
    assert_eq!(*cancels.borrow(), 1);
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn a_progress_dropped_at_once_does_not_stay(cx: &mut TestAppContext) {
    let owner = Owner::new();
    drop(cx.update(|cx| progress(owner.hwnd(), "srv.example", Box::new(|_| panic!("not cancelled")), cx)));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert!(owner.enabled());
}

#[gpui_kit::test]
fn signs_in_with_the_typed_password(cx: &mut TestAppContext) {
    let (answers, mut dialog) = show(cx, |done, cx| sign_in(0, "srv.example", "DEMO\\alice", false, done, cx));
    // The user name is known: the focus is on the password.
    dialog.simulate_input("not a real one");
    dialog.simulate_keystrokes("alt-m enter");
    let answers = answers.borrow();
    let [Some(answer)] = &answers[..] else {
        panic!("one answer expected")
    };
    assert_eq!(answer.sign_in.username, "DEMO\\alice");
    assert!(*answer.sign_in.password == "not a real one");
    assert!(answer.remember);
}

#[gpui_kit::test]
fn a_sign_in_needs_a_user_name(cx: &mut TestAppContext) {
    let (answers, mut dialog) = show(cx, |done, cx| sign_in(0, "srv.example", "", true, done, cx));
    dialog.simulate_keystrokes("enter");
    assert!(answers.borrow().is_empty());
    dialog.simulate_input("bob");
    dialog.simulate_keystrokes("enter");
    assert_eq!(answers.borrow()[0].as_ref().unwrap().sign_in.username, "bob");
}

fn certificate_info() -> CertificateInfo {
    CertificateInfo {
        host: "srv.example".into(),
        subject: "srv.example".into(),
        issuer: "Demo".into(),
        fingerprint: "AB".repeat(32),
        reason: "unknown issuer".into(),
        gateway: false,
    }
}

#[gpui_kit::test]
fn a_certificate_is_refused_by_default(cx: &mut TestAppContext) {
    // "Do not ask again" does not remember a refusal.
    let (answers, mut dialog) = show(cx, |done, cx| certificate(0, certificate_info(), done, cx));
    dialog.simulate_keystrokes("alt-r enter");
    assert_eq!(*answers.borrow(), [Some((CertificateReply::Reject, false))]);

    let (answers, mut dialog) = show(cx, |done, cx| certificate(0, certificate_info(), done, cx));
    dialog.simulate_keystrokes("escape");
    assert_eq!(*answers.borrow(), [None]);
}

#[gpui_kit::test]
fn a_certificate_is_accepted_only_on_yes(cx: &mut TestAppContext) {
    let (answers, mut dialog) = show(cx, |done, cx| certificate(0, certificate_info(), done, cx));
    dialog.simulate_keystrokes("alt-c alt-r alt-o");
    assert_eq!(*answers.borrow(), [Some((CertificateReply::Accept, true))]);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, Some("AB".repeat(32)));
}

#[gpui_kit::test]
fn audio_keeps_the_quality(cx: &mut TestAppContext) {
    let (answers, mut dialog) = show(cx, |done, cx| audio(0, audio_choice(), done, cx));
    dialog.simulate_keystrokes("alt-d alt-e enter");
    let expected = AudioChoice {
        playback: AudioPlayback::RemoteComputer,
        capture: AudioCapture::ThisComputer,
        quality: AudioQuality::Medium,
    };
    assert_eq!(*answers.borrow(), [Some(expected)]);
}

#[gpui_kit::test]
fn resources_tick_one_drive(cx: &mut TestAppContext) {
    let current = ResourceChoice {
        smart_cards: true,
        webauthn: true,
        ports: false,
        drives: Drives::default(),
    };
    let present = vec![('C', "Windows".into()), ('D', String::new())];
    let (answers, mut dialog) = show(cx, |done, cx| resources(0, current, present, done, cx));
    // All, open the branch, then the first drive off.
    dialog.simulate_keystrokes("alt-p alt-l right tab space");
    // A click is on the release of the key.
    dialog.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    dialog.simulate_keystrokes("enter");
    let expected = ResourceChoice {
        smart_cards: true,
        webauthn: true,
        // Off elsewhere: the box does not answer.
        ports: cfg!(windows),
        drives: Drives {
            all: false,
            dynamic: true,
            letters: vec!['D'],
        },
    };
    assert_eq!(*answers.borrow(), [Some(expected)]);
}

#[gpui_kit::test]
fn a_gateway_without_a_name_is_refused(cx: &mut TestAppContext) {
    let current = Gateway {
        usage: GatewayUsage::Automatic,
        host: String::new(),
        logon: GatewayLogon::AskPassword,
        share_credentials: true,
    };
    let (answers, mut dialog) = show(cx, |done, cx| gateway(0, current, done, cx));
    dialog.simulate_keystrokes("alt-u enter");
    cx.run_until_parked();
    assert!(answers.borrow().is_empty());
    assert_eq!(cx.windows().len(), 2);

    dialog.simulate_input("gw.example");
    dialog.simulate_keystrokes("alt-m down enter");
    let answer = answers.borrow_mut().remove(0).unwrap();
    assert_eq!(answer.host, "gw.example");
    assert_eq!(answer.usage, GatewayUsage::Use { bypass_local: true });
    assert_eq!(answer.logon, GatewayLogon::SmartCard);
}

#[gpui_kit::test]
fn a_server_is_filled_in_with_the_keyboard(cx: &mut TestAppContext) {
    let new = rdpfile::Server::new(rdpfile::Document::default());
    let (answers, mut window) = show(cx, |done, cx| server(0, new, None, Some(false), done, cx));
    // Without an address there is nothing to save.
    window.simulate_input("Paie");
    window.simulate_keystrokes("enter");
    assert!(answers.borrow().is_empty());
    window.simulate_input("srv.example");
    window.simulate_keystrokes("tab tab");
    window.simulate_input("not-a-password");
    // A password needs a user name: the focus goes there.
    window.simulate_keystrokes("enter");
    assert!(answers.borrow().is_empty());
    window.simulate_input("alice");
    window.simulate_keystrokes("enter");
    let answer = answers.borrow_mut().remove(0).unwrap();
    assert_eq!(
        (answer.server.title(), answer.server.address()),
        ("Paie", "srv.example")
    );
    assert_eq!(answer.server.document.str("username"), Some("alice"));
    assert!(!answer.more && answer.picture.is_none());
    assert!(!format!("{answer:?}").contains("not-a-password"));
    assert!(matches!(answer.password, PasswordChange::Replace(password) if *password == "not-a-password"));
}

#[gpui_kit::test]
fn an_ssh_server_gets_its_port_and_its_logo(cx: &mut TestAppContext) {
    let new = rdpfile::Server::new(rdpfile::Document::default());
    let (answers, mut window) = show(cx, |done, cx| server(0, new.clone(), None, Some(false), done, cx));
    window.simulate_keystrokes("alt-h alt-d");
    // As for the program of the command line.
    window.simulate_input("alice@srv-ssh.example");
    window.simulate_keystrokes("enter");
    let answer = answers.borrow_mut().remove(0).unwrap();
    assert_eq!(answer.server.address(), "srv-ssh.example:22");
    assert_eq!(answer.server.document.str("username"), Some("alice"));
    assert_eq!(answer.server.protocol, Protocol::Ssh(SshSignIn::Password));
    assert_eq!(answer.server.logo, Logo::Drawn("terminal".into()));

    // Back to a remote desktop: as if nothing had happened.
    let (answers, mut window) = show(cx, |done, cx| server(0, new.clone(), None, Some(false), done, cx));
    window.simulate_keystrokes("alt-h alt-r alt-d");
    window.simulate_input("srv.example");
    window.simulate_keystrokes("enter");
    let answer = answers.borrow_mut().remove(0).unwrap();
    assert_eq!(answer.server.address(), "srv.example");
    assert_eq!(answer.server.logo, new.logo);
    assert_eq!(answer.server.protocol, Protocol::Rdp);

    // The logo the user chose stays.
    let mut chosen = new;
    chosen.logo = Logo::Drawn("cloud".into());
    let (answers, mut window) = show(cx, |done, cx| server(0, chosen, None, Some(false), done, cx));
    window.simulate_keystrokes("alt-h alt-d");
    window.simulate_input("[2001:db8::1]:2222");
    window.simulate_keystrokes("enter");
    let answer = answers.borrow_mut().remove(0).unwrap();
    assert_eq!(answer.server.address(), "[2001:db8::1]:2222");
    assert_eq!(answer.server.logo, Logo::Drawn("cloud".into()));
}

#[gpui_kit::test]
fn questions_are_answered_in_their_order(cx: &mut TestAppContext) {
    let asked = Asked {
        heading: "srv-ssh.example".into(),
        fields: vec![
            AskedField {
                caption: "User".into(),
                visible: true,
                required: true,
                value: String::new(),
            },
            AskedField {
                caption: "Password".into(),
                ..AskedField::default()
            },
        ],
        ..Asked::default()
    };
    let (answers, mut window) = show(cx, |done, cx| ask(0, "SSH", asked, done, cx));
    window.simulate_keystrokes("enter");
    assert!(answers.borrow().is_empty(), "a user is needed");
    window.simulate_input("alice");
    window.simulate_keystrokes("tab");
    window.simulate_input("not-a-password");
    window.simulate_keystrokes("enter");
    let AskAnswer { answers, remember } = answers.borrow_mut().remove(0).unwrap();
    let answers: Vec<_> = answers.iter().map(|answer| answer.as_str()).collect();
    assert_eq!(answers, ["alice", "not-a-password"]);
    assert!(!remember);
}

#[gpui_kit::test]
fn the_key_of_a_server_is_accepted_only_on_yes(cx: &mut TestAppContext) {
    for known in [None, Some("SHA256:other".to_owned())] {
        let asked = HostKeyQuestion {
            host: "srv-ssh.example:22".into(),
            algorithm: "ssh-ed25519".into(),
            fingerprint: "SHA256:demo".into(),
            known,
        };
        for (keys, expected) in [("enter", None), ("escape", None), ("alt-o", Some(()))] {
            let (answers, mut window) = show(cx, |done, cx| host_key(0, asked.clone(), done, cx));
            window.simulate_keystrokes(keys);
            assert_eq!(*answers.borrow(), [expected], "{keys}");
        }
    }
}

#[gpui_kit::test]
fn an_untouched_password_is_kept(cx: &mut TestAppContext) {
    let mut known = rdpfile::Server::new(rdpfile::Document::default());
    known
        .document
        .set("full address", rdpfile::Value::Str("srv.example".into()));
    let (answers, mut window) = show(cx, |done, cx| server(0, known, None, Some(true), done, cx));
    window.simulate_keystrokes("enter");
    let answer = answers.borrow_mut().remove(0).unwrap();
    assert!(matches!(answer.password, PasswordChange::Keep));
}

#[gpui_kit::test]
fn a_server_of_a_file_has_no_password(cx: &mut TestAppContext) {
    let new = rdpfile::Server::new(rdpfile::Document::default());
    let (answers, mut window) = show(cx, |done, cx| server(0, new, None, None, done, cx));
    window.simulate_keystrokes("tab");
    window.simulate_input("srv.example");
    window.simulate_keystrokes("tab");
    window.simulate_input("alice");
    window.simulate_keystrokes("tab");
    window.simulate_input("Prod");
    window.simulate_keystrokes("enter");
    let answer = answers.borrow_mut().remove(0).unwrap();
    assert_eq!(answer.server.tags, ["Prod"]);
    assert_eq!(answer.server.document.str("username"), Some("alice"));
    assert!(matches!(answer.password, PasswordChange::Keep));
}

#[gpui_kit::test]
fn a_group_keeps_the_ticked_computers_with_their_changes(cx: &mut TestAppContext) {
    let entry = |address: &str, chosen| {
        let mut document = rdpfile::Document::default();
        document.set("full address", rdpfile::Value::Str(address.into()));
        GroupEntry {
            server: rdpfile::Server::new(document),
            picture: None,
            file: None,
            chosen,
        }
    };
    let entries = vec![
        entry("a.example", true),
        entry("b.example", false),
        entry("c.example", true),
    ];
    let (answers, mut cx) = show(cx, |done, cx| group(0, "Paie".into(), entries, None, done, cx));
    // The name of the first computer, then down one place.
    cx.simulate_keystrokes("alt-o");
    cx.simulate_input("Un");
    cx.simulate_keystrokes("alt-s");
    // Not without an address: a new computer keeps the window open.
    cx.simulate_keystrokes("alt-a alt-c");
    assert!(answers.borrow().is_empty());
    cx.simulate_input("d.example");
    cx.simulate_keystrokes("alt-c");
    let answers = answers.borrow();
    let [Some(answer)] = &answers[..] else {
        panic!("{answers:?}");
    };
    assert!(answer.file.is_none());
    assert_eq!(answer.group.name, "Paie");
    let members = answer.group.members.iter();
    let members: Vec<_> = members
        .map(|member| (member.server.title(), member.server.address()))
        .collect();
    assert_eq!(
        members,
        [
            ("Un", "a.example"),
            ("c.example", "c.example"),
            ("d.example", "d.example")
        ]
    );
}

#[gpui_kit::test]
fn a_group_goes_back_into_its_file(cx: &mut TestAppContext) {
    let mut document = rdpfile::Document::default();
    document.set("full address", rdpfile::Value::Str("a.example".into()));
    let entries = vec![GroupEntry {
        server: rdpfile::Server::new(document),
        picture: None,
        file: None,
        chosen: true,
    }];
    let file = std::path::PathBuf::from("Paie.rrdp");
    let from = Some(file.clone());
    let (answers, mut cx) = show(cx, |done, cx| group(0, "Paie".into(), entries, from, done, cx));
    cx.simulate_keystrokes("alt-a");
    cx.simulate_input("b.example");
    cx.simulate_keystrokes("enter");
    let answers = answers.borrow();
    let answer = answers[0].as_ref().unwrap();
    assert_eq!(answer.file, Some(file));
    assert_eq!(answer.group.members.len(), 2);
}

#[gpui_kit::test]
fn an_import_leaves_out_what_is_saved_already(cx: &mut TestAppContext) {
    let entry = |address: &str, known| {
        let mut document = rdpfile::Document::default();
        document.set("full address", rdpfile::Value::Str(address.into()));
        ImportEntry {
            server: rdpfile::Server::new(document),
            known,
            chosen: !known,
        }
    };
    let entries = || vec![entry("a.example", true), entry("b.example", false)];
    let addresses = |answers: &[Option<Vec<rdpfile::Server>>]| {
        let servers = answers[0].as_ref().unwrap().iter();
        servers.map(|server| server.address().to_owned()).collect::<Vec<_>>()
    };
    let (answers, mut window) = show(cx, |done, cx| import(0, entries(), Vec::new(), done, cx));
    window.simulate_keystrokes("enter");
    assert_eq!(addresses(&answers.borrow()), ["b.example"]);
    let (answers, mut window) = show(cx, |done, cx| import(0, entries(), Vec::new(), done, cx));
    // All, then none: nothing to import keeps the window open.
    window.simulate_keystrokes("alt-t alt-t enter");
    assert!(answers.borrow().is_empty());
    window.simulate_keystrokes("alt-t enter");
    assert_eq!(addresses(&answers.borrow()), ["a.example", "b.example"]);
}
