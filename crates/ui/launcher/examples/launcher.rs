//! The launcher with fictional data: `launcher [collapsed|general|display|local|experience|advanced] [en] [new] [slow] [busy] [150]`.
//! `new`: no sign-in saved. `slow`: a speed other than automatic, and a window size. `150`: as on a screen at 150 %.

// No console window beside the one to look at.
#![windows_subsystem = "windows"]

use gpui_kit::*;
use launcher::{Environment, Launcher, Tab};
use rdpfile::{ConnectionSpeed, DisplaySize, Settings};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = move |name: &str| arguments.iter().any(|argument| argument == name);
    ui_kit::i18n::set_french(!has("en"));
    let tab = [
        ("general", Tab::General),
        ("display", Tab::Display),
        ("local", Tab::LocalResources),
        ("experience", Tab::Experience),
        ("advanced", Tab::Advanced),
    ]
    .into_iter()
    .find_map(|(name, tab)| has(name).then_some(tab));

    let mut settings = Settings {
        address: "srv-demo.example".into(),
        username: "DEMO\\alice".into(),
        all_monitors: true,
        ..Settings::default()
    };
    if has("slow") {
        settings.all_monitors = false;
        settings.display = DisplaySize::Fixed {
            width: 1280,
            height: 720,
        };
        settings.speed = ConnectionSpeed::HighBroadband;
        settings.experience = settings.speed.preset();
    }
    let environment = Environment {
        recent: ["srv-demo.example", "poste-12.example", "192.0.2.10"]
            .map(SharedString::from)
            .to_vec(),
        has_saved_sign_in: !has("new"),
        sizes: vec![
            (640, 480),
            (800, 600),
            (1024, 768),
            (1280, 720),
            (1280, 768),
            (1280, 800),
            (1280, 1024),
            (1366, 768),
            (1440, 900),
            (1600, 900),
            (1680, 1050),
            (1920, 1080),
            (2560, 1440),
        ],
    };
    let busy = has("busy");
    let large = has("150");

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let (width, height) = Launcher::COLLAPSED;
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(width), px(height)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("Connexion Bureau à distance".into()),
                ..Default::default()
            }),
            is_resizable: false,
            ..Default::default()
        };
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(options, cx, move |window, cx| {
            if large {
                window.set_scale_factor(1.5);
            }
            cx.new(|cx| {
                let mut launcher = Launcher::new(settings, environment, window, cx);
                launcher.show_options(tab, window, cx);
                launcher.set_busy(busy, cx);
                if large {
                    // GPUI takes the scale of the screen again after each resize.
                    cx.observe_window_bounds(window, |_, window, _| window.set_scale_factor(1.5))
                        .detach();
                }
                launcher
            })
        })
        .detach_and_log_err(cx);
    });
}
