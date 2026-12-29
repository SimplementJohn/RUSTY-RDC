//! A session window on the local test server:
//! `session [size=1280x720] [rate=30] [full] [multi] [halves] [drop=SECONDS] [rtt=MS] [input] [en]`.
//! `halves`: takes the two halves of the monitor for two monitors.
//! `rate`: pictures a second. `drop`: cuts the connection after a while. `rtt`: a made-up round trip, which this server
//! does not measure. `input`: prints what the server receives.

use std::{cell::RefCell, rc::Rc, time::Duration};

use engine::{CertificateReply, Desktop, DesktopMonitor, Event, Request, Session, SignIn};
use gpui_kit::*;
use rdpfile::{Authentication, Document, Settings};
use session::{Options, SessionHandle};
use test_server::{PASSWORD, TestServer, USERNAME};
use win::monitors::Monitor;

fn halves() -> Vec<Monitor> {
    let mut left = win::monitors::all()[0];
    left.width /= 2;
    let right = Monitor {
        left: left.width as i32,
        primary: false,
        ..left
    };
    vec![left, right]
}

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    let value = |name: &str| {
        arguments
            .iter()
            .find_map(|argument| argument.strip_prefix(name)?.strip_prefix('='))
    };
    ui_kit::i18n::set_french(!has("en"));
    let (width, height) = value("size")
        .and_then(|size| size.split_once('x'))
        .unwrap_or(("1280", "720"));
    let (width, height) = (width.parse()?, height.parse()?);
    let rate = value("rate").unwrap_or("30").parse()?;
    let drop_after = value("drop").map(str::parse).transpose()?.map(Duration::from_secs);
    let round_trip = value("rtt").map(str::parse).transpose()?;
    let print_input = has("input");

    let all_monitors = if has("halves") { halves } else { win::monitors::all };
    let mut monitors = all_monitors();
    if !has("multi") {
        monitors.truncate(usize::from(has("full")));
    }
    let desktop = match monitors[..] {
        [] => Desktop::Single {
            width,
            height,
            scale: 100,
        },
        [monitor] => Desktop::Single {
            width: monitor.width as u16,
            height: monitor.height as u16,
            scale: monitor.scale,
        },
        _ => session::desktop_over(&monitors),
    };

    // The test server ignores the size the client wants at first.
    let (width, height) = match &desktop {
        Desktop::Single { width, height, .. } => (*width, *height),
        Desktop::Monitors(monitors) => {
            let span = |start: fn(&DesktopMonitor) -> i32, length: fn(&DesktopMonitor) -> u32| {
                let end = monitors
                    .iter()
                    .map(|monitor| start(monitor) + length(monitor) as i32)
                    .max();
                end.zip(monitors.iter().map(start).min())
                    .map_or(0, |(end, start)| end - start) as u16
            };
            (span(|m| m.left, |m| m.width), span(|m| m.top, |m| m.height))
        }
    };
    let server = Rc::new(TestServer::start(width, height, rate)?);
    let settings = Settings {
        address: server.address().to_string(),
        authentication: Authentication::Warn,
        clipboard: false,
        printers: false,
        smart_cards: false,
        webauthn: false,
        ..Settings::default()
    };
    let (session, mut events) = Session::start(Request {
        settings: settings.clone(),
        document: Document::default(),
        sign_in: Some(SignIn {
            username: USERNAME.into(),
            password: PASSWORD.to_owned().into(),
        }),
        gateway_sign_in: None,
        desktop,
        admin: false,
        public: true,
        restricted_admin: false,
        remote_guard: false,
        udp: true,
    })?;
    let session = Rc::new(session);

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        cx.spawn(async move |cx| {
            let handle: RefCell<Option<SessionHandle>> = RefCell::default();
            while let Some(event) = events.recv().await {
                match event {
                    // Our own server, on this computer.
                    Event::Certificate { reply, .. } => _ = reply.send(CertificateReply::Accept),
                    Event::Connected => {
                        let options = Options {
                            title: "srv-demo.example".into(),
                            settings: settings.clone(),
                            monitors: monitors.clone(),
                            all_monitors,
                            udp: true,
                            set_udp: Rc::new(|_, _| {}),
                            pins: session::Pins::default(),
                            set_pins: Rc::new(|_, _| {}),
                            face: None,
                            switch: Rc::new(|_, _| {}),
                            arranged: Rc::new(|_| {}),
                            show: None,
                        };
                        let ended = |failure, cx: &mut App| {
                            println!("ended: {failure:?}");
                            cx.quit();
                        };
                        let opened = cx.update(|cx| session::open(session.clone(), options, Box::new(ended), cx));
                        if let Some(round_trip) = round_trip {
                            let bandwidth = None;
                            cx.update(|cx| opened.handle(Event::Network { round_trip, bandwidth }, cx));
                        }
                        *handle.borrow_mut() = Some(opened);
                    }
                    event => {
                        if !matches!(event, Event::Frame) {
                            println!("{event:?}");
                        }
                        match &*handle.borrow() {
                            Some(handle) => cx.update(|cx| handle.handle(event, cx)),
                            None => println!("the window is not open yet"),
                        }
                    }
                }
            }
        })
        .detach();
        if let Some(delay) = drop_after {
            let server = server.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(delay).await;
                server.drop_connection();
            })
            .detach();
        }
        cx.spawn(async move |cx| {
            // Also keeps the server running.
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let seen = server.seen();
                if print_input && !seen.is_empty() {
                    println!("{seen:?}");
                }
            }
        })
        .detach();
    });
    Ok(())
}
