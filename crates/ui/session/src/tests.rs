//! The windows of a session, without a screen. The session itself fails to connect in the background, which does not
//! matter: the events are ours.

use std::{cell::RefCell, rc::Rc, time::Duration};

use engine::{Desktop, Event, Failure, FailureKind, Request, Session, SignIn};
use gpui_kit::{Modifiers, SharedString, TestAppContext, VisualTestContext, point, px};
use rdpfile::{Document, Settings};
use win::monitors::Monitor;

use crate::{Options, SessionHandle, open};

type Ends = Rc<RefCell<Vec<Option<FailureKind>>>>;

fn start(monitors: Vec<Monitor>, cx: &mut TestAppContext) -> (SessionHandle, Ends) {
    ui_kit::i18n::set_french(false);
    // Reserved, then free again: nobody listens there.
    let address = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let settings = Settings {
        address: address.to_string(),
        clipboard: false,
        printers: false,
        smart_cards: false,
        webauthn: false,
        ..Settings::default()
    };
    let request = Request {
        settings: settings.clone(),
        document: Document::default(),
        sign_in: Some(SignIn {
            username: "demo".into(),
            password: String::new().into(),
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
    };
    let (session, _events) = Session::start(request).unwrap();
    let ends = Ends::default();
    let handle = cx.update(|cx| {
        let options = Options {
            title: SharedString::from("srv-demo.example"),
            settings,
            monitors,
            udp: true,
            set_udp: Rc::new(|_, _| {}),
        };
        let ends = ends.clone();
        let ended = move |failure: Option<Failure>, cx: &mut gpui_kit::App| {
            assert!(cx.windows().is_empty(), "called before the windows closed");
            ends.borrow_mut().push(failure.map(|failure| failure.kind));
        };
        open(Rc::new(session), options, Box::new(ended), cx)
    });
    cx.run_until_parked();
    (handle, ends)
}

fn monitors(count: i32) -> Vec<Monitor> {
    (0..count)
        .map(|index| Monitor {
            left: index * 800,
            top: 0,
            width: 800,
            height: 600,
            primary: index == 0,
            scale: 100,
        })
        .collect()
}

#[gpui_kit::test]
fn the_end_of_the_session_closes_every_window_once(cx: &mut TestAppContext) {
    let (handle, ends) = start(monitors(3), cx);
    assert_eq!(cx.windows().len(), 3);
    let failure = Failure {
        kind: FailureKind::ServerEnded,
        detail: String::new(),
    };
    cx.update(|cx| handle.handle(Event::Ended(Some(failure)), cx));
    cx.update(|cx| handle.handle(Event::Ended(None), cx));
    cx.run_until_parked();
    assert_eq!(*ends.borrow(), [Some(FailureKind::ServerEnded)]);
}

#[gpui_kit::test]
fn the_connection_bar_closes_every_window(cx: &mut TestAppContext) {
    let (handle, ends) = start(monitors(2), cx);
    let mut main = VisualTestContext::from_window(cx.windows()[0], cx);
    let width = main.update(|window, _| window.viewport_size().width);
    main.simulate_click(point(width / 2. + px(245.), px(12.)), Modifiers::default());
    cx.run_until_parked();
    cx.update(|cx| handle.handle(Event::Ended(None), cx));
    assert_eq!(*ends.borrow(), [None]);
}

#[gpui_kit::test]
fn a_window_removed_by_the_program_ends_the_session(cx: &mut TestAppContext) {
    let (_handle, ends) = start(vec![], cx);
    cx.windows()[0]
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(*ends.borrow(), [None]);
}

#[gpui_kit::test]
fn ending_before_the_window_opened_leaves_none(cx: &mut TestAppContext) {
    let (handle, ends) = start(vec![], cx);
    cx.update(|cx| handle.handle(Event::Ended(None), cx));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert_eq!(ends.borrow().len(), 1);
}

#[gpui_kit::test]
fn the_reconnection_can_be_cancelled(cx: &mut TestAppContext) {
    let (handle, ends) = start(vec![], cx);
    let reconnecting = Event::Reconnecting {
        attempt: 2,
        maximum: 20,
    };
    cx.update(|cx| handle.handle(reconnecting, cx));
    cx.run_until_parked();
    let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
    let size = window.update(|window, _| window.viewport_size());
    // "Cancel", at the bottom right of the message in the middle.
    let cancel = point(size.width / 2. + px(130.), size.height / 2. + px(25.));
    window.simulate_click(cancel, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(*ends.borrow(), [None]);
}

#[gpui_kit::test]
fn the_picture_is_scaled_when_the_server_does_not_follow(cx: &mut TestAppContext) {
    let (handle, _ends) = start(vec![], cx);
    let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
    let [width, height] = window.update(|window, _| {
        let (size, scale_factor) = (window.viewport_size(), window.scale_factor());
        [size.width, size.height].map(|side| (side.as_f32() * scale_factor) as u32)
    });
    let client = (width, height);
    let desktop = |width, height, cx: &mut TestAppContext| {
        let framebuffer = handle.remote.read_with(cx, |remote, _| remote.session.framebuffer());
        framebuffer.lock().unwrap().resize(width, height);
        cx.update(|cx| handle.handle(Event::Resized { width, height }, cx));
        cx.run_until_parked();
    };
    let scale = |cx: &mut TestAppContext| {
        handle
            .remote
            .read_with(cx, |remote, _| remote.placement(0, client).scale)
    };

    desktop(client.0 / 2, client.1 / 2, cx);
    assert_eq!(scale(cx), 1., "the server still has time");
    cx.executor().advance_clock(Duration::from_secs(4));
    cx.run_until_parked();
    assert_eq!(scale(cx), 2.);
    desktop(client.0, client.1, cx);
    assert_eq!(scale(cx), 1.);
}
