//! The window without a screen, on the local test server.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{ClipboardItem, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use ssh::{Event, Failure, FailureKind, Measure, Request, Session, SignIn, Size, Terminal};
use test_server::{
    PASSWORD, USERNAME,
    ssh::{Accepts, SshSeen, SshServer},
};

use ui_kit::bar;

use crate::{DEFAULT_SIZE, Link, Options, TerminalHandle, open};

struct Bench {
    handle: TerminalHandle,
    terminal: Terminal,
    ended: Rc<Cell<bool>>,
    reconnections: Rc<Cell<u32>>,
    switched: Rc<RefCell<Vec<usize>>>,
    paces: Rc<RefCell<Vec<Option<Duration>>>>,
}

fn bench(cx: &mut TestAppContext) -> Bench {
    ui_kit::i18n::set_french(false);
    cx.update(gpui_kit::init);
    let terminal = Terminal::new(Size::default());
    let (ended, reconnections, switched) = <(Rc<Cell<bool>>, Rc<Cell<u32>>, Rc<RefCell<Vec<usize>>>)>::default();
    let paces = Rc::<RefCell<Vec<Option<Duration>>>>::default();
    let handle = cx.update(|cx| {
        let options = Options {
            title: "srv-demo.example".into(),
            face: None,
            text_size: DEFAULT_SIZE,
            set_text_size: Rc::new(|_, _| {}),
            switch: Rc::new({
                let switched = switched.clone();
                move |tile, _| switched.borrow_mut().push(tile)
            }),
            arranged: Rc::new(|_| {}),
            show: None,
            reconnect: Rc::new({
                let reconnections = reconnections.clone();
                move |_| reconnections.set(reconnections.get() + 1)
            }),
            measure: Rc::new({
                let paces = paces.clone();
                move |pace, _| paces.borrow_mut().push(pace)
            }),
        };
        let ended = ended.clone();
        open(terminal.clone(), options, Box::new(move |_| ended.set(true)), cx)
    });
    cx.run_until_parked();
    Bench {
        handle,
        terminal,
        ended,
        reconnections,
        switched,
        paces,
    }
}

/// Signed in, and what the server receives.
fn connect(terminal: &Terminal) -> (SshServer, Session, ssh::Events) {
    let server = SshServer::start(Accepts::Password, None).unwrap();
    let request = Request {
        host: server.address().ip().to_string(),
        port: server.address().port(),
        username: USERNAME.into(),
        sign_in: SignIn::Password(PASSWORD.to_owned().into()),
    };
    let (session, mut events) = Session::start(request, terminal).unwrap();
    let start = Instant::now();
    loop {
        assert!(start.elapsed() < Duration::from_secs(20));
        match events.try_recv() {
            Ok(Event::HostKey { reply, .. }) => _ = reply.send(true),
            Ok(Event::Connected) => break,
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    (server, session, events)
}

/// Until as many bytes arrived.
fn received(server: &SshServer, count: usize) -> String {
    let start = Instant::now();
    let mut all = Vec::new();
    while all.len() < count {
        assert!(start.elapsed() < Duration::from_secs(20), "only {all:?}");
        for seen in server.seen() {
            if let SshSeen::Data(bytes) = seen {
                all.extend(bytes);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    String::from_utf8(all).unwrap()
}

fn main_window(cx: &mut TestAppContext) -> VisualTestContext {
    VisualTestContext::from_window(cx.windows()[0], cx)
}

#[gpui_kit::test]
fn keys_and_text_reach_the_server(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let (server, _session, _events) = connect(&bench.terminal);
    let mut window = main_window(cx);
    window.simulate_input("ls é");
    // Those GPUI has a use for too.
    window.simulate_keystrokes("tab shift-tab ctrl-c up alt-b escape enter");
    let expected = "ls é\t\x1b[Z\x03\x1b[A\x1bb\x1b\r";
    assert_eq!(received(&server, expected.len()), expected);
}

#[gpui_kit::test]
fn the_text_fills_the_window_and_follows_its_size(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let before = bench.terminal.size();
    assert!(before.columns > 40 && before.lines > 10, "{before:?}");
    let mut window = main_window(cx);
    window.simulate_keystrokes("ctrl-+");
    let after = bench.terminal.size();
    assert!(after.columns < before.columns, "larger text, fewer columns: {after:?}");
    window.simulate_keystrokes("ctrl-0");
    assert_eq!(bench.terminal.size(), before);
}

#[gpui_kit::test]
fn copy_takes_the_selection_and_else_interrupts(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let (server, _session, _events) = connect(&bench.terminal);
    bench.terminal.show("\x1b[2J\x1b[Hhello");
    let mut window = main_window(cx);
    window.simulate_keystrokes("ctrl-shift-a ctrl-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert!(copied.contains("hello"), "{copied:?}");
    window.simulate_keystrokes("ctrl-c");
    assert_eq!(received(&server, 1), "\x03");
}

#[gpui_kit::test]
fn several_lines_are_pasted_after_a_yes(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let (server, _session, _events) = connect(&bench.terminal);
    cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo".into()));
    let mut window = main_window(cx);
    let asks = |cx: &mut TestAppContext| bench.handle.view.read_with(cx, |view, _| view.is_asking());
    window.simulate_keystrokes("ctrl-v");
    assert!(asks(cx));
    window.simulate_keystrokes("x escape");
    assert!(!asks(cx));
    window.simulate_keystrokes("ctrl-v enter");
    assert_eq!(received(&server, 7), "one\rtwo");
    // One line runs nothing by itself.
    cx.write_to_clipboard(ClipboardItem::new_string("three".into()));
    window.simulate_keystrokes("ctrl-v");
    assert_eq!(received(&server, 5), "three");
}

#[gpui_kit::test]
fn a_command_is_typed_only_where_a_shell_waits(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let (server, _session, _events) = connect(&bench.terminal);
    assert!(cx.update(|cx| bench.handle.run("uptime", cx)));
    // What was on the line does not become a part of it.
    assert_eq!(received(&server, 9), "\x05\x15uptime\r");
    bench.terminal.show("\x1b[?1049h");
    assert!(!cx.update(|cx| bench.handle.run("uptime", cx)), "an editor");
    bench.terminal.show("\x1b[?1049l");
    assert!(cx.update(|cx| bench.handle.run("w", cx)));
    assert_eq!(received(&server, 4), "\x05\x15w\r");
    let lost = Failure {
        kind: FailureKind::Lost,
        detail: String::new(),
    };
    cx.update(|cx| bench.handle.set_link(Link::Lost(lost), cx));
    assert!(!cx.update(|cx| bench.handle.run("w", cx)));
}

#[gpui_kit::test]
fn a_lost_connection_keeps_the_text_and_comes_back_with_enter(cx: &mut TestAppContext) {
    let bench = bench(cx);
    bench.terminal.show("still here");
    let lost = Failure {
        kind: FailureKind::Lost,
        detail: String::new(),
    };
    cx.update(|cx| bench.handle.set_link(Link::Lost(lost), cx));
    let mut window = main_window(cx);
    window.simulate_keystrokes("a enter enter");
    assert_eq!(bench.reconnections.get(), 1, "once, however often");
    bench.handle.view.read_with(cx, |view, _| {
        assert_eq!(view.screen().rows[0].spans[0].text, "still here");
    });
    assert!(!bench.ended.get());
}

#[gpui_kit::test]
fn the_cursor_blinks_while_the_terminal_waits(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let lit = |cx: &mut TestAppContext| bench.handle.view.read_with(cx, |view, _| view.cursor_is_lit());
    let wait = |cx: &mut TestAppContext, milliseconds: u64| {
        cx.executor().advance_clock(Duration::from_millis(milliseconds));
        cx.run_until_parked();
    };
    let mut window = main_window(cx);
    window.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(lit(cx));
    wait(cx, 610);
    assert!(!lit(cx), "the dark half");
    wait(cx, 600);
    assert!(lit(cx));
    // Typing keeps it whole.
    wait(cx, 610);
    assert!(!lit(cx));
    window.simulate_input("a");
    assert!(lit(cx));
    wait(cx, 400);
    window.simulate_keystrokes("up");
    wait(cx, 400);
    assert!(lit(cx));
    // What is typed goes nowhere, or nobody looks.
    let lost = Failure {
        kind: FailureKind::Lost,
        detail: String::new(),
    };
    cx.update(|cx| bench.handle.set_link(Link::Lost(lost), cx));
    cx.run_until_parked();
    wait(cx, 610);
    assert!(lit(cx));
    cx.update(|cx| bench.handle.set_link(Link::Connected, cx));
    cx.run_until_parked();
    wait(cx, 610);
    assert!(!lit(cx));
    window.deactivate_window();
    cx.run_until_parked();
    wait(cx, 610);
    assert!(lit(cx));
}

#[gpui_kit::test]
fn the_search_shows_an_old_line(cx: &mut TestAppContext) {
    let bench = bench(cx);
    bench.terminal.show("needle\r\n");
    bench.terminal.show(&"hay\r\n".repeat(200));
    let mut window = main_window(cx);
    window.simulate_keystrokes("ctrl-shift-f");
    window.simulate_input("needle");
    cx.run_until_parked();
    bench.handle.view.read_with(cx, |view, _| {
        assert!(view.screen().scrolled > 0);
        assert_eq!(view.screen().selection.len(), 1);
    });
    window.simulate_keystrokes("escape");
    bench
        .handle
        .view
        .read_with(cx, |view, _| assert!(view.search.is_none()));
}

#[gpui_kit::test]
fn the_window_closes_once_and_tells(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let mut window = main_window(cx);
    window.simulate_keystrokes("alt-2");
    assert!(bench.switched.borrow().is_empty(), "there is no other session");
    cx.update(|cx| bench.handle.set_tiles(2, cx));
    window.simulate_keystrokes("alt-2 alt-1 alt-3");
    assert_eq!(*bench.switched.borrow(), [1, 0]);
    cx.update(|cx| bench.handle.close(cx));
    cx.run_until_parked();
    assert!(bench.ended.get() && cx.windows().is_empty());
    assert_eq!(bench.handle.hwnd(), 0);
    let _modifiers = Modifiers::default();
}

#[gpui_kit::test]
fn full_screen_has_a_bar_that_leaves_the_text_alone(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let lines = |bench: &Bench| bench.terminal.size().lines;
    let full = lines(&bench);
    bench.handle.view.update(cx, |view, cx| view.set_fullscreen(true, cx));
    cx.run_until_parked();
    let pinned = lines(&bench);
    assert!(pinned < full, "the bar has a place of its own");

    let mut window = main_window(cx);
    let width = window.update(|window, _| window.viewport_size().width.as_f32());
    let (left, right) = ((width - bar::WIDTH) / 2., (width + bar::WIDTH) / 2.);
    // Unpinned: over the text, until the mouse leaves.
    window.simulate_click(point(px(left + 24.), px(14.)), Modifiers::none());
    assert_eq!(lines(&bench), full);
    let is_there = |cx: &mut VisualTestContext| {
        bench
            .handle
            .view
            .read_with(cx, |view, _| view.bar.position(Instant::now()) > 0.)
    };
    assert!(is_there(&mut window));
    window.simulate_click(point(px(left + 24.), px(14.)), Modifiers::none());
    assert_eq!(lines(&bench), pinned);

    // The click is for the bar: nothing is selected or pasted, and the keyboard stays with the terminal.
    window.simulate_mouse_down(point(px(width / 2.), px(14.)), MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(
        point(px(width / 2. + 40.), px(14.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    window.simulate_mouse_up(
        point(px(width / 2. + 40.), px(14.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    let place = bench.handle.view.read_with(&window, |view, _| view.bar.left(width));
    assert_eq!(place.round(), (left + 40.).min(width - bar::WIDTH).round());
    assert_eq!(bench.terminal.selected(), None);

    assert!(!bench.ended.get());
    let moved = place - left;
    window.simulate_click(point(px(right + moved - 24.), px(14.)), Modifiers::none());
    window.run_until_parked();
    assert!(bench.ended.get(), "the cross");
}

#[gpui_kit::test]
fn a_maximized_window_goes_to_full_screen(cx: &mut TestAppContext) {
    // There is nothing to fill on a computer without a screen, as those of the Linux checks.
    if win::monitors::all().is_empty() {
        return;
    }
    let bench = bench(cx);
    let sized = |cx: &mut TestAppContext, maximized| {
        bench.handle.view.update(cx, |view, cx| view.sized(maximized, cx));
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        bench.handle.view.read_with(cx, |view, _| view.fullscreen)
    };
    assert!(!sized(cx, false));
    assert!(sized(cx, true));
    // The window manager may still call it maximized as it leaves full screen.
    cx.update(|cx| bench.handle.set_fullscreen(false, cx));
    assert!(!sized(cx, true));
    assert!(!sized(cx, false));
    assert!(sized(cx, true), "again");
}

#[gpui_kit::test]
fn the_connection_is_measured_while_somebody_looks(cx: &mut TestAppContext) {
    let bench = bench(cx);
    let asked = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        std::mem::take(&mut *bench.paces.borrow_mut())
    };
    let (often, rarely) = (Some(Duration::from_secs(1)), Some(Duration::from_secs(5)));
    let mut window = main_window(cx);
    assert_eq!(asked(cx), []);
    window.simulate_keystrokes("ctrl-shift-s");
    assert_eq!(asked(cx), [often]);
    let measure = Measure {
        round_trip: Some(12.),
        traffic: None,
    };
    cx.update(|cx| bench.handle.handle(Event::Measured(measure), cx));
    cx.run_until_parked();
    let round_trip = |cx: &mut TestAppContext| bench.handle.view.read_with(cx, |view, _| view.round_trip);
    assert_eq!(round_trip(cx), Some(12.));
    window.simulate_keystrokes("ctrl-shift-s");
    cx.update(|cx| bench.handle.set_fullscreen(true, cx));
    assert_eq!(asked(cx), [None, rarely]);
    cx.update(|cx| bench.handle.set_covered(true, cx));
    assert_eq!(asked(cx), [None], "nobody sees it");
    cx.update(|cx| bench.handle.set_covered(false, cx));
    cx.update(|cx| bench.handle.set_link(Link::Connecting, cx));
    assert_eq!((asked(cx), round_trip(cx)), (vec![rarely, None], None));
    cx.update(|cx| bench.handle.set_link(Link::Connected, cx));
    assert_eq!(asked(cx), [rarely], "the new connection has to be told");
}
