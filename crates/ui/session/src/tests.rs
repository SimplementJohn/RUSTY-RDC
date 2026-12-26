//! The windows of a session, without a screen. The session itself fails to connect in the background, which does not
//! matter: the events are ours.

use std::{cell::RefCell, rc::Rc, time::Duration};

use engine::{Desktop, Event, Failure, FailureKind, Request, Session, SignIn};
use gpui_kit::{Context, Modifiers, SharedString, TestAppContext, VisualTestContext, point, px};
use rdpfile::{Document, Settings};
use win::monitors::Monitor;

use crate::{Options, SessionHandle, open, placement::Placement, remote::Remote};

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
            all_monitors: || self::monitors(2),
            udp: true,
            set_udp: Rc::new(|_, _| {}),
            face: None,
            pins: crate::Pins::default(),
            set_pins: Rc::new(|_, _| {}),
            switch: Rc::new(|_, _| {}),
            arranged: Rc::new(|_| {}),
            show: None,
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

fn places(handle: &SessionHandle, cx: &mut TestAppContext) -> Vec<i32> {
    handle.remote.read_with(cx, |remote, _| {
        assert_eq!(remote.options.monitors.len(), remote.window_count());
        remote.options.monitors.iter().map(|monitor| monitor.left).collect()
    })
}

#[gpui_kit::test]
fn a_button_uses_every_monitor_and_back(cx: &mut TestAppContext) {
    let (handle, ends) = start(monitors(1), cx);
    let press = |cx: &mut TestAppContext| {
        let mut main = VisualTestContext::from_window(cx.windows()[0], cx);
        let width = main.update(|window, _| window.viewport_size().width);
        // After the pin. There is no signal yet.
        main.simulate_click(point(width / 2. - px(260. - 54.), px(12.)), Modifiers::default());
        cx.run_until_parked();
    };
    press(cx);
    assert_eq!(places(&handle, cx), [0, 800]);
    assert_eq!(cx.windows().len(), 2);
    press(cx);
    assert_eq!(places(&handle, cx), [0]);
    assert_eq!(cx.windows().len(), 1);
    assert!(ends.borrow().is_empty(), "closing the second window is not the end");

    // A server that keeps one monitor would leave the others black.
    press(cx);
    cx.executor().advance_clock(Duration::from_secs(26));
    cx.run_until_parked();
    assert_eq!(places(&handle, cx), [0]);
    assert!(ends.borrow().is_empty());
}

/// The server needs a moment to change its desktop: meanwhile the window must not show every monitor in one.
#[gpui_kit::test]
fn one_monitor_never_shows_the_others(cx: &mut TestAppContext) {
    let leave: [fn(&mut Remote, &mut Context<Remote>); 2] = [Remote::toggle_all_monitors, Remote::toggle_fullscreen];
    for leave in leave {
        let (handle, _ends) = start(monitors(3), cx);
        cx.update(|cx| handle.remote.update(cx, leave));
        cx.run_until_parked();
        handle.remote.update(cx, |remote, _| {
            remote.picture.set_size((2400, 600));
            let before = remote.placement(0, (400, 300));
            assert_eq!((before.origin, before.scale), ((0., 0.), 0.5));
            assert_eq!(before.to_remote(399., 299.), (798, 598));

            remote.picture.set_size((800, 600));
            assert_eq!(remote.placement(0, (800, 600)), Placement::unscaled((800, 600), (0, 0)));
        });
        cx.update(|cx| handle.handle(Event::Ended(None), cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_main_window_goes_with_the_bar_to_another_monitor(cx: &mut TestAppContext) {
    let go = |handle: &SessionHandle, x: i32, cx: &mut TestAppContext| {
        cx.update(|cx| handle.remote.update(cx, |remote, cx| remote.go_to((x, 5), cx)));
        cx.run_until_parked();
    };
    let (one, _ends) = start(monitors(1), cx);
    go(&one, 900, cx);
    assert_eq!(places(&one, cx), [800]);
    go(&one, 5000, cx);
    assert_eq!(places(&one, cx), [800], "no monitor there");

    let (both, _ends) = start(monitors(2), cx);
    go(&both, 900, cx);
    assert_eq!(places(&both, cx), [800, 0], "they change places");
}

#[gpui_kit::test]
fn the_bar_pulled_down_makes_a_window(cx: &mut TestAppContext) {
    let (handle, ends) = start(monitors(2), cx);
    let pull = |y: i32, cx: &mut TestAppContext| {
        let pulled = cx.update(|cx| handle.remote.update(cx, |remote, cx| remote.pull_to((900, y), cx)));
        cx.run_until_parked();
        (pulled, handle.remote.read_with(cx, |remote, _| remote.fullscreen))
    };
    assert_eq!(pull(30, cx), (false, true), "along the top it only slides");
    assert_eq!(pull(60, cx), (true, false));
    assert_eq!(pull(90, cx), (false, false), "once");
    assert_eq!(places(&handle, cx), [0], "a window is on one monitor");
    assert_eq!(cx.windows().len(), 1);

    // Maximized, it is full screen again, on that monitor. A second time changes nothing.
    for _ in 0..2 {
        let toggle = handle.remote.read_with(cx, |remote, _| remote.toggle.clone());
        toggle.send(crate::input::Toggle::Maximized).unwrap();
        cx.run_until_parked();
        assert!(handle.remote.read_with(cx, |remote, _| remote.fullscreen));
    }
    assert_eq!(places(&handle, cx).len(), 1);
    assert!(ends.borrow().is_empty());
}

#[gpui_kit::test]
fn a_window_has_a_desktop_of_its_own_size(cx: &mut TestAppContext) {
    let (handle, ends) = start(monitors(2), cx);
    cx.update(|cx| handle.remote.update(cx, |remote, cx| remote.toggle_fullscreen(cx)));
    cx.run_until_parked();
    handle.remote.update(cx, |remote, _| {
        assert!(!remote.fullscreen && !remote.spans());
        remote.follow_window((700, 500), 100);
        assert_eq!(remote.asked, Some((700, 500, 100)));
        remote.follow_window((640, 480), 100);
        assert_eq!(remote.asked, Some((640, 480, 100)));
    });
    assert_eq!(cx.windows().len(), 1);
    assert!(ends.borrow().is_empty(), "the session goes on");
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
    assert_eq!(scale(cx), 2., "the whole desktop is in view at once");
    desktop(client.0, client.1, cx);
    assert_eq!(scale(cx), 1.);
}

#[gpui_kit::test]
fn a_pinned_chart_goes_on_measuring_without_the_panel(cx: &mut TestAppContext) {
    let (handle, _) = start(Vec::new(), cx);
    let remote = handle.remote.clone();
    let state = |cx: &mut TestAppContext| {
        remote.read_with(cx, |remote, _| (remote.stats().is_some(), remote.pinned().is_some()))
    };
    assert_eq!(state(cx), (false, false), "nothing is measured that nothing shows");
    let pins = crate::Pins::read("lost");
    remote.update(cx, |remote, cx| {
        remote.toggle_stats(cx);
        remote.set_pins(pins, cx);
        remote.toggle_stats(cx);
    });
    assert_eq!(state(cx), (false, true));
    remote.update(cx, |remote, cx| remote.set_pins(crate::Pins::default(), cx));
    assert_eq!(state(cx), (false, false));
}

#[gpui_kit::test]
fn a_pinned_chart_is_dragged_only_while_the_panel_is_open(cx: &mut TestAppContext) {
    let (handle, _) = start(Vec::new(), cx);
    let remote = handle.remote.clone();
    remote.update(cx, |remote, cx| {
        remote.toggle_stats(cx);
        remote.set_pins(crate::Pins::read("lost@0,0"), cx);
    });
    cx.run_until_parked();
    let pins = |cx: &mut TestAppContext| remote.read_with(cx, |remote, _| remote.pinned().unwrap().1.write());
    let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
    let drag = |window: &mut VisualTestContext, from: (f32, f32), to: (f32, f32)| {
        let [from, to] = [from, to].map(|(x, y)| point(px(x), px(y)));
        window.simulate_mouse_down(from, gpui_kit::MouseButton::Left, Modifiers::default());
        window.simulate_mouse_move(to, gpui_kit::MouseButton::Left, Modifiers::default());
        window.simulate_mouse_up(to, gpui_kit::MouseButton::Left, Modifiers::default());
        // Nothing is held any more.
        window.simulate_mouse_move(point(px(300.), px(300.)), None, Modifiers::default());
    };
    drag(&mut window, (20., 10.), (120., 110.));
    let moved = pins(cx);
    assert!(moved.starts_with("lost@") && !moved.contains("@0,0"), "{moved}");

    remote.update(cx, |remote, cx| remote.toggle_stats(cx));
    cx.run_until_parked();
    drag(&mut window, (120., 110.), (300., 200.));
    assert_eq!(pins(cx), moved, "fixed once the panel is closed");
}

#[gpui_kit::test]
fn every_window_gets_the_new_title(cx: &mut TestAppContext) {
    let (handle, _ends) = start(monitors(2), cx);
    cx.update(|cx| handle.set_title("srv-demo.example - Escritorio remoto".into(), cx));
    let windows = cx.windows();
    assert_eq!(windows.len(), 2);
    for window in windows {
        let title = VisualTestContext::from_window(window, cx).window_title();
        assert_eq!(title.as_deref(), Some("srv-demo.example - Escritorio remoto"));
    }
}
